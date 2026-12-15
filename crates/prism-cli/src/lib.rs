mod datagen;
mod i18n;
mod input;
mod routing;
mod streaming;
mod telemetry;

use clap::{Args, Parser, Subcommand, ValueEnum};
use prism_core::{
    ChunkKernel, ChunkPlan, MmapFile, PlanExecutor, PrismError, ScanStats,
    DEFAULT_MACRO_CHUNK_BYTES,
};
use prism_hal_metal::MetalEngine;
use prism_hal_simd::SimdEngine;
use prism_hal_vulkan::VulkanEngine;
use prism_query::executor::{QueryBackend, QuerySession, WINDOW_BYTES};
use prism_scalar::{scan_contiguous_oracle, ScalarEngine};
use rayon::{ThreadPool, ThreadPoolBuilder};
use routing::FileBackends;
use std::error::Error;
use std::io::{self, BufWriter, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};
use telemetry::Panel;

const MIB: usize = 1024 * 1024;

#[derive(Parser)]
#[command(
    name = "prism-cli",
    bin_name = "prism-cli",
    version,
    about = "Page-aligned scanning of NDJSON byte streams"
)]
struct Cli {
    /// Language for help and diagnostics.
    #[arg(long, global = true, value_name = "LANG")]
    lang: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Generate an exactly sized, deterministic mixture of clean and dirty records.
    Datagen {
        #[arg(long)]
        output: PathBuf,
        /// Bytes, or a size in binary multiples of 1024 (e.g. 64K, 4MiB, 1GiB).
        #[arg(long, value_parser = parse_size)]
        target_bytes: u64,
        /// SplitMix64 seed in decimal or hexadecimal.
        #[arg(long, default_value = "0x505249534D5F5031", value_parser = parse_seed)]
        seed: u64,
        /// Probability of generating a record with a bare LF inside a quoted string.
        #[arg(long, default_value = "0.15", value_parser = parse_ratio)]
        dirty_ratio: f64,
    },
    /// Scan a finalized file. Keep its contents and length stable while mapped.
    Scan(ScanArgs),
    /// Filter original NDJSON records or aggregate them. Omit PATH or use - for stdin.
    Query(QueryArgs),
}

#[derive(Args)]
struct ScanArgs {
    /// Finalized file, or "-" (default) for a stream of bytes on stdin.
    #[arg(default_value = "-", value_name = "PATH")]
    path: Vec<PathBuf>,
    /// Override the file size at which auto tries a hardware GPU, in MiB (0 always tries).
    /// Default: 64 MiB. Apple Silicon with four or more available workers prefers SIMD through 4 GiB.
    #[arg(long)]
    gpu_threshold_mb: Option<usize>,
    /// Target size of each physical chunk in MiB.
    #[arg(long, default_value_t = DEFAULT_MACRO_CHUNK_BYTES / MIB)]
    chunk_mb: usize,
    /// Auto uses CPU SIMD for stdin and tries a hardware GPU above the file threshold.
    #[arg(long, value_enum, default_value = "auto")]
    engine: Engine,
    /// GPU batch limit in MiB (Metal default 256, wgpu default 32).
    #[arg(long)]
    batch_mb: Option<NonZeroUsize>,
    /// Write timing, input geometry and backend diagnostics to stderr.
    #[arg(long)]
    stats: bool,
    /// CPU worker threads. Zero selects available cores. GPU scans use one host submission thread.
    #[arg(long, default_value_t = 0)]
    threads: usize,
    /// Number of timed scans over one mapping.
    #[arg(long, default_value = "1")]
    repeat: NonZeroUsize,
    #[arg(long)]
    verify_oracle: bool,
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
struct QueryArgs {
    query: String,
    /// Stop after this many matches across all inputs, before aggregation.
    #[arg(long)]
    limit: Option<u64>,
    /// GPU batch limit in MiB (Metal default 256, wgpu default 32).
    #[arg(long)]
    batch_mb: Option<NonZeroUsize>,
    /// Write timing, input geometry and backend diagnostics to stderr.
    #[arg(long)]
    stats: bool,
    #[arg(default_value = "-", value_name = "PATH")]
    path: Vec<PathBuf>,
    #[arg(long, value_enum, default_value = "auto")]
    engine: Engine,
    /// Override the file size at which auto tries a hardware GPU, in MiB (0 always tries).
    /// Default: 64 MiB. Apple Silicon with four or more available workers prefers SIMD through 4 GiB.
    #[arg(long)]
    gpu_threshold_mb: Option<usize>,
    /// CPU workers for sieving and ordered exact evaluation. Zero selects available cores.
    #[arg(long, default_value_t = 0)]
    threads: usize,
}

#[derive(Copy, Clone, ValueEnum)]
enum Engine {
    Auto,
    Metal,
    Vulkan,
    Simd,
    Scalar,
}

impl Engine {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Metal => "metal",
            Self::Vulkan => "vulkan",
            Self::Simd => "simd",
            Self::Scalar => "scalar",
        }
    }
}

enum Backend {
    Cpu(Box<dyn ChunkKernel>, PlanExecutor),
    Metal(MetalEngine),
    Vulkan(Box<VulkanEngine>),
}

impl Backend {
    fn cpu(kernel: Box<dyn ChunkKernel>, threads: usize) -> Self {
        Self::Cpu(kernel, PlanExecutor::new(threads))
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Cpu(kernel, _) => kernel.name(),
            Self::Metal(_) => "metal",
            Self::Vulkan(engine) => match engine.adapter_backend() {
                "metal" => "wgpu-metal",
                "vulkan" => "wgpu-vulkan",
                _ => "wgpu",
            },
        }
    }

    fn host_threads(&self, plan: &ChunkPlan) -> Result<usize, PrismError> {
        match self {
            Self::Cpu(_, executor) => executor.thread_count(plan),
            Self::Metal(_) | Self::Vulkan(_) => Ok(1),
        }
    }

    fn scan(
        &self,
        mmap: &MmapFile,
        plan: &ChunkPlan,
        batch_bytes: usize,
    ) -> Result<ScanStats, PrismError> {
        match self {
            Self::Cpu(kernel, executor) => executor.execute(kernel.as_ref(), mmap, plan),
            Self::Metal(engine) => engine.scan(mmap, plan, batch_bytes),
            Self::Vulkan(engine) => engine.scan(mmap, plan),
        }
    }
    fn scan_profiled(
        &self,
        mmap: &MmapFile,
        plan: &ChunkPlan,
        batch_bytes: usize,
    ) -> Result<(ScanStats, Duration), PrismError> {
        match self {
            Self::Cpu(kernel, executor) => executor.execute_profiled(kernel.as_ref(), mmap, plan),
            Self::Metal(engine) => engine.scan_profiled(mmap, plan, batch_bytes),
            Self::Vulkan(engine) => engine.scan_profiled(mmap, plan),
        }
    }

    fn batch_bytes(&self, requested: Option<NonZeroUsize>) -> Result<usize, PrismError> {
        batch_bytes(requested, matches!(self, Self::Vulkan(_)))
    }
}

fn batch_bytes(requested: Option<NonZeroUsize>, vulkan: bool) -> Result<usize, PrismError> {
    match requested {
        Some(mib) => mib
            .get()
            .checked_mul(MIB)
            .ok_or(PrismError::InvalidChunkSize),
        None if vulkan => Ok(prism_hal_vulkan::DEFAULT_BATCH_BYTES),
        None => Ok(prism_hal_metal::DEFAULT_BATCH_BYTES),
    }
}

fn open_gpu(
    engine: Engine,
    auto: bool,
    requested: Option<NonZeroUsize>,
) -> Result<Backend, PrismError> {
    match engine {
        Engine::Metal => Ok(Backend::Metal(MetalEngine::new()?)),
        Engine::Vulkan => {
            let batch = batch_bytes(requested, true)?;
            let device = if auto {
                VulkanEngine::for_auto(batch)?
            } else {
                VulkanEngine::new(batch)?
            };
            Ok(Backend::Vulkan(Box::new(device)))
        }
        _ => Err(PrismError::Invariant(
            "GPU selection requires a GPU backend",
        )),
    }
}

fn parse_size(value: &str) -> Result<u64, String> {
    let end = value
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(value.len());
    let number: u64 = value[..end]
        .parse()
        .map_err(|_| "expected a nonnegative integer size")?;
    let scale = match value[end..].to_ascii_lowercase().as_str() {
        "" => 1,
        "k" | "kb" | "kib" => 1_u64 << 10,
        "m" | "mb" | "mib" => 1 << 20,
        "g" | "gb" | "gib" => 1 << 30,
        _ => return Err("expected bytes or a K/KB/KiB, M/MB/MiB, G/GB/GiB suffix".into()),
    };
    number
        .checked_mul(scale)
        .ok_or_else(|| "size exceeds u64".into())
}

fn parse_seed(value: &str) -> Result<u64, String> {
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16)
    } else {
        value.parse()
    }
    .map_err(|_| "expected a decimal or 0x-prefixed u64 seed".into())
}

fn parse_ratio(value: &str) -> Result<f64, String> {
    let ratio: f64 = value
        .parse()
        .map_err(|_| "expected a numeric dirty ratio")?;
    if (0.0..=1.0).contains(&ratio) {
        Ok(ratio)
    } else {
        Err("dirty ratio must be finite and in [0,1]".into())
    }
}

fn verify(
    backend: &str,
    actual: &ScanStats,
    expected: &ScanStats,
    err: &mut impl Write,
) -> io::Result<u8> {
    if actual.semantically_eq(expected) {
        return Ok(0);
    }
    let lang = i18n::current();
    writeln!(err, "{}", lang.text("oracle_mismatch"))?;
    macro_rules! differences {
        ($($field:ident),+) => {
            $(if actual.$field != expected.$field {
                let reference = if lang.english() { "oracle" } else { lang.text("reference") };
                writeln!(err, "{}: {backend}={}, {reference}={}", lang.field(stringify!($field)), lang.value(&actual.$field.to_string()), lang.value(&expected.$field.to_string()))?;
            })+
        };
    }
    differences!(
        bytes_scanned,
        clean_quotes,
        structural_chars,
        record_newlines,
        records,
        unclosed_string_at_eof,
        trailing_backslash_carry_at_eof
    );
    Ok(2)
}

struct Report<'a> {
    path: Option<&'a Path>,
    page_size: usize,
    file_bytes: usize,
    physical_chunks: usize,
    total: Duration,
    oracle: Option<Duration>,
    engine: Engine,
    backend: &'static str,
    selection_reason: &'static str,
    batch_mb: usize,
    threads: usize,
    workers: usize,
    runs: &'a [(Duration, ScanStats)],
}

fn ms(d: Duration) -> String {
    format!("{:.6}", d.as_secs_f64() * 1e3)
}

impl Report<'_> {
    fn write(&self, out: &mut impl Write, json: bool) -> io::Result<()> {
        let (minimum, scan_seconds, maximum) = timing_range(self.runs);
        let rate = |unit: f64| {
            if self.file_bytes == 0 {
                String::from("0.000000000")
            } else if scan_seconds == 0.0 {
                String::from("null")
            } else {
                format!("{:.9}", self.file_bytes as f64 / unit / scan_seconds)
            }
        };
        let s = self.runs[0].1;
        // Two middle nanosecond readings can have a half-nanosecond median.
        let mut scan_ms = format!("{:.7}", scan_seconds * 1e3);
        if scan_ms.ends_with('0') {
            scan_ms.pop();
        }
        // Backend names, engine options and routing reasons are fixed ASCII literals.
        let name = |s: &str| {
            if json {
                format!("\"{s}\"")
            } else {
                s.to_owned()
            }
        };
        let times: Vec<_> = self.runs.iter().map(|(time, _)| ms(*time)).collect();
        let fields = [
            ("page_size", self.page_size.to_string()),
            ("file_bytes", self.file_bytes.to_string()),
            ("physical_chunks", self.physical_chunks.to_string()),
            ("scan_ms", scan_ms.clone()),
            ("total_ms", ms(self.total)),
            ("GB/s", rate(1e9)),
            ("GiB/s", rate((1_u64 << 30) as f64)),
            (
                "oracle_verified",
                if self.oracle.is_some() {
                    "true"
                } else {
                    "null"
                }
                .into(),
            ),
            ("oracle_ms", self.oracle.map_or_else(|| "null".into(), ms)),
            ("bytes_scanned", s.bytes_scanned.to_string()),
            ("chunks_processed", s.chunks_processed.to_string()),
            ("tail_residue_bytes", s.tail_residue_bytes.to_string()),
            ("clean_quotes", s.clean_quotes.to_string()),
            ("structural_chars", s.structural_chars.to_string()),
            ("record_newlines", s.record_newlines.to_string()),
            ("records", s.records.to_string()),
            (
                "unclosed_string_at_eof",
                s.unclosed_string_at_eof.to_string(),
            ),
            (
                "trailing_backslash_carry_at_eof",
                s.trailing_backslash_carry_at_eof.to_string(),
            ),
            ("engine", name(self.engine.as_str())),
            ("backend", name(self.backend)),
            ("threads", self.threads.to_string()),
            ("threads_used", self.workers.to_string()),
            ("repeat", times.len().to_string()),
            ("scan_ms_runs", format!("[{}]", times.join(","))),
            ("scan_ms_min", ms(minimum)),
            ("scan_ms_median", scan_ms),
            ("scan_ms_max", ms(maximum)),
            ("selection_reason", name(self.selection_reason)),
            ("batch_mb", self.batch_mb.to_string()),
        ];
        if json {
            write!(out, "{{")?;
            if let Some(path) = self.path {
                write!(out, "\"path\":")?;
                write_json_path(out, path)?;
                write!(out, ",")?;
            }
            for (i, (name, value)) in fields.iter().enumerate() {
                if i != 0 {
                    write!(out, ",")?;
                }
                write!(out, "\"{name}\":{value}")?;
            }
            writeln!(out, "}}")
        } else {
            let lang = i18n::current();
            if let Some(path) = self.path {
                writeln!(out, "{path:?}")?;
            }
            for (name, value) in fields {
                let value = if name == "selection_reason" {
                    lang.reason(self.selection_reason)
                } else {
                    lang.value(&value).into()
                };
                writeln!(out, "{}={value}", lang.field(name))?;
            }
            Ok(())
        }
    }
}

// Paths can contain quotes, newlines, or ASCII controls; multi-input --json
// still emits one parseable JSON object per input.
fn write_json_path(out: &mut impl Write, path: &Path) -> io::Result<()> {
    write!(out, "\"")?;
    for c in path.to_string_lossy().chars() {
        match c {
            '"' => write!(out, "\\\"")?,
            '\\' => write!(out, "\\\\")?,
            '\u{0}'..='\u{1f}' => write!(out, "\\u{:04x}", c as u32)?,
            _ => write!(out, "{c}")?,
        }
    }
    write!(out, "\"")
}

/// The input contains at least one timed scan, in execution order.
fn timing_range(runs: &[(Duration, ScanStats)]) -> (Duration, f64, Duration) {
    let mut times: Vec<_> = runs.iter().map(|(d, _)| *d).collect();
    times.sort_unstable();
    let n = times.len();
    let lower = times[(n - 1) / 2];
    let upper = times[n / 2];
    let median_seconds = (lower.as_secs_f64() + upper.as_secs_f64()) / 2.0;
    (times[0], median_seconds, times[n - 1])
}

fn open_input(path: &Path, engine: Engine) -> Result<input::Input, Box<dyn Error>> {
    if path == Path::new("-") {
        require_cpu_stream(engine)?;
    }
    Ok(input::Input::open(path).map_err(|e| i18n::FileError::new(path, e))?)
}

fn require_cpu_stream(engine: Engine) -> Result<(), Box<dyn Error>> {
    if matches!(engine, Engine::Metal | Engine::Vulkan) {
        return Err(
            "GPU engines require a mapped file; use auto or simd for streamed input".into(),
        );
    }
    Ok(())
}

fn scan_file(args: &ScanArgs) -> Result<ExitCode, Box<dyn Error>> {
    let mut streams = streaming::Scanner::default();
    let mut backends = FileBackends::new(
        args.engine,
        args.threads,
        args.gpu_threshold_mb,
        args.batch_mb,
    );
    let multiple = args.path.len() > 1 || args.path.first().is_some_and(|p| input::is_pattern(p));
    for entry in input::paths(&args.path) {
        let path = entry?;
        let begin = Instant::now();
        let label = multiple.then_some(path.as_path());
        let status = match open_input(&path, args.engine)? {
            input::Input::Plain(file) => {
                let input = file.map(&path, &mut backends, begin)?;
                scan_mapped(args, input, begin, label)?
            }
            input::Input::Stream { reader, source, .. } => {
                require_cpu_stream(args.engine)?;
                streams.scan(args, reader, source, label, &path)?
            }
        };
        if status != 0 {
            return Ok(ExitCode::from(status));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn scan_mapped(
    args: &ScanArgs,
    input: input::MappedInput<'_>,
    start: Instant,
    label: Option<&Path>,
) -> Result<u8, Box<dyn Error>> {
    let input::MappedInput {
        ref mmap,
        backend,
        reason: selection_reason,
        map_time,
    } = input;
    let chunk_bytes = args
        .chunk_mb
        .checked_mul(MIB)
        .ok_or("chunk size exceeds address space")?;
    let buf = mmap.as_slice();
    let plan = ChunkPlan::build(buf, mmap.page_size(), chunk_bytes)?;
    let batch_bytes = backend.batch_bytes(args.batch_mb)?;
    let workers = backend.host_threads(&plan)?;
    let mut panel = Panel::default();
    let mut runs = Vec::new();
    runs.try_reserve_exact(args.repeat.get())?;
    for _ in 0..args.repeat.get() {
        let begin = Instant::now();
        let (stats, reduce) = if args.stats {
            backend.scan_profiled(mmap, &plan, batch_bytes)?
        } else {
            (backend.scan(mmap, &plan, batch_bytes)?, Duration::ZERO)
        };
        let elapsed = begin.elapsed();
        panel.reduce += reduce;
        panel.kernel += elapsed.saturating_sub(reduce);
        runs.push((elapsed, stats));
    }
    let total = start.elapsed();
    let oracle = if args.verify_oracle {
        let begin = Instant::now();
        let expected = scan_contiguous_oracle(buf);
        let elapsed = begin.elapsed();
        let mut err = io::stderr().lock();
        for (index, (_, actual)) in runs.iter().enumerate() {
            let status = verify(backend.name(), actual, &expected, &mut err)?;
            if status != 0 {
                let lang = i18n::current();
                writeln!(
                    err,
                    "{}={} {}={}",
                    lang.field("backend"),
                    backend.name(),
                    lang.field("run"),
                    index + 1
                )?;
                return Ok(status);
            }
        }
        Some(elapsed)
    } else {
        None
    };
    let output_start = Instant::now();
    let mut stdout = io::stdout().lock();
    Report {
        path: label,
        page_size: mmap.page_size(),
        file_bytes: buf.len(),
        physical_chunks: plan.chunks.len(),
        total,
        oracle,
        engine: args.engine,
        backend: backend.name(),
        selection_reason,
        batch_mb: batch_bytes / MIB,
        threads: args.threads,
        workers,
        runs: &runs,
    }
    .write(&mut stdout, args.json)?;
    stdout.flush()?;
    if args.stats {
        panel.write = output_start.elapsed();
        panel.total = start.elapsed();
        panel.source = "mmap";
        panel.page_size = mmap.page_size();
        panel.bytes = buf.len() as u64;
        panel.physical_chunks = plan.chunks.len();
        panel.tail = plan.tail_residue.map_or(0, |t| t.len);
        panel.repeats = args.repeat.get();
        panel.records = runs[0].1.records;
        panel.mmap = Some(map_time);
        panel.geometry = "scan_plan";
        panel.route(backend, selection_reason, batch_bytes);
        panel.print()?;
    }
    Ok(0)
}

fn worker_count(threads: usize) -> Result<usize, PrismError> {
    let count = if threads == 0 {
        std::thread::available_parallelism()?.get()
    } else {
        threads
    };
    if count > rayon::max_num_threads() {
        return Err(PrismError::ThreadPool("thread limit exceeded".into()));
    }
    Ok(count)
}

fn worker_pool(threads: usize) -> Result<ThreadPool, PrismError> {
    ThreadPoolBuilder::new()
        .num_threads(worker_count(threads)?)
        .build()
        .map_err(|e| PrismError::ThreadPool(e.to_string()))
}

fn run_query(args: &QueryArgs) -> Result<ExitCode, Box<dyn Error>> {
    let start = Instant::now();
    let query = prism_query::parse(&args.query)?;
    let pool = worker_pool(args.threads)?;
    let mut out = BufWriter::with_capacity(WINDOW_BYTES, io::stdout().lock());
    let mut panel = Panel {
        page_size: prism_core::detect_page_size()?,
        source: "none",
        backend: "none",
        reason: "--limit 0",
        geometry: "none",
        repeats: 1,
        ..Panel::default()
    };
    let mut session = QuerySession::new(&query, args.limit, args.stats);
    let mut backends = FileBackends::new(
        args.engine,
        args.threads,
        args.gpu_threshold_mb,
        args.batch_mb,
    );
    let multiple = !session.is_full()
        && (args.path.len() > 1 || args.path.first().is_some_and(|p| input::is_pattern(p)));
    let mut paths = input::paths(&args.path);
    let mut opened = 0;
    while !session.is_full() {
        let Some(entry) = paths.next() else { break };
        let path = entry?;
        let begin = Instant::now();
        match open_input(&path, args.engine)? {
            input::Input::Plain(plain) => {
                let input::MappedInput {
                    mmap: file,
                    backend: selected,
                    reason,
                    map_time,
                } = plain.map(&path, &mut backends, begin)?;
                *panel.mmap.get_or_insert(Duration::ZERO) += map_time;
                let len = file.as_slice().len();
                let batch = selected.batch_bytes(args.batch_mb)?;
                panel.source = "mmap";
                panel.geometry = "default_scan_grid";
                panel.route(selected, reason, batch);
                let tail = len % file.page_size();
                panel.tail += tail;
                panel.physical_chunks += (len - tail).div_ceil(DEFAULT_MACRO_CHUNK_BYTES);
                let backend = match selected {
                    Backend::Metal(device) => QueryBackend::Metal(device),
                    Backend::Vulkan(device) => QueryBackend::Vulkan(device),
                    Backend::Cpu(_, _) if matches!(args.engine, Engine::Scalar) => {
                        QueryBackend::Scalar
                    }
                    Backend::Cpu(_, _) => QueryBackend::Simd,
                };
                session
                    .mmap(&file, backend, Some(&pool), &mut out, batch)
                    .map_err(|e| i18n::FileError::new(&path, e))?;
            }
            input::Input::Stream {
                reader,
                source,
                regular_file,
            } => {
                require_cpu_stream(args.engine)?;
                let scalar = matches!(args.engine, Engine::Scalar);
                panel.source = source;
                panel.geometry = "stream";
                panel.backend = if scalar {
                    ScalarEngine.name()
                } else {
                    SimdEngine::detect().name()
                };
                panel.reason = input::stream_reason(source);
                if regular_file {
                    session.file_stream(reader, scalar, Some(&pool), &mut out)
                } else {
                    session.owned_stream(reader, scalar, Some(&pool), &mut out)
                }
                .map_err(|e| i18n::FileError::new(&path, e))?;
            }
        }
        opened += 1;
        if args.stats && multiple {
            let lang = i18n::current();
            writeln!(
                io::stderr().lock(),
                "{path:?}: {}={} {}={} {}={}",
                lang.field("input_source"),
                panel.source,
                lang.field("backend"),
                panel.backend,
                lang.field("selection_reason"),
                lang.reason(panel.reason)
            )?;
        }
    }
    if opened > 1 {
        panel.source = "multiple";
        panel.geometry = "per_input";
        panel.backend = "per_input";
        panel.reason = "multiple inputs with per-source backend selection";
        panel.adapter = None;
        panel.adapter_api = None;
        panel.software = None;
        panel.batch_mb = None;
    }
    let result = session.finish(&mut out)?;
    let flush_start = Instant::now();
    out.flush()?;
    if let Some(profile) = result.profile {
        panel.write = profile.write + flush_start.elapsed();
        panel.total = start.elapsed();
        panel.bytes = profile.input_bytes;
        panel.records = profile.input_records;
        panel.matched = Some(result.matched_records);
        panel.kernel = profile.sieve;
        panel.reduce = profile.eval_reduce;
        panel.print()?;
    }
    Ok(ExitCode::SUCCESS)
}

fn broken_pipe(err: &(dyn Error + 'static)) -> bool {
    let mut cause = Some(err);
    while let Some(error) = cause {
        if error
            .downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
        {
            return true;
        }
        cause = error.source();
    }
    false
}

fn run(name: &'static str) -> Result<ExitCode, Box<dyn Error>> {
    let cli = match i18n::parse(name)? {
        i18n::Parsed::Invoke(cli) => cli,
        i18n::Parsed::Exit(code) => return Ok(code),
    };
    match cli.command {
        Command::Scan(args) => scan_file(&args),
        Command::Query(args) => match run_query(&args) {
            Err(e) if args.stats && broken_pipe(e.as_ref()) => {
                let lang = i18n::current();
                if lang.english() {
                    eprintln!("prism stats\nstatus=downstream_closed");
                } else {
                    eprintln!("{}\n{}", lang.text("panel"), lang.text("downstream_closed"));
                }
                Ok(ExitCode::SUCCESS)
            }
            result => result,
        },
        Command::Datagen {
            output,
            target_bytes,
            seed,
            dirty_ratio,
        } => {
            datagen::generate(&output, target_bytes, seed, dirty_ratio)
                .map_err(|e| i18n::FileError::new(&output, e))?;
            let lang = i18n::current();
            if lang.english() {
                writeln!(
                    io::stdout().lock(),
                    "output={} bytes={target_bytes} seed={seed:#018x} dirty_ratio={dirty_ratio}",
                    output.display()
                )?;
            } else {
                writeln!(
                    io::stdout().lock(),
                    "{}",
                    lang.format(
                        "generated",
                        &[
                            ("path", &output.display().to_string()),
                            ("bytes", &target_bytes.to_string()),
                            ("seed", &format!("{seed:#018x}")),
                            ("ratio", &dirty_ratio.to_string()),
                        ]
                    )
                )?;
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// Run the shared CLI using the invoked binary name in help and diagnostics.
pub fn run_cli(name: &'static str) -> ExitCode {
    run(name).unwrap_or_else(|error| {
        if broken_pipe(error.as_ref()) {
            return ExitCode::SUCCESS;
        }
        eprintln!("{name}: {}", i18n::operational(error.as_ref()));
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_seeds_and_probabilities() {
        for (power, suffixes) in [
            (10, ["k", "KB", "kIb"]),
            (20, ["M", "mb", "MiB"]),
            (30, ["G", "Gb", "gIB"]),
        ] {
            for s in suffixes {
                assert_eq!(parse_size(&format!("2{s}")).unwrap(), 2 << power);
            }
        }
        assert_eq!(parse_size("123").unwrap(), 123);
        for s in [
            "-1",
            "1.5GiB",
            "1TiB",
            "",
            "18446744073709551616",
            "18446744073709551615G",
        ] {
            assert!(parse_size(s).is_err());
        }
        assert_eq!(parse_seed("0Xff"), parse_seed("255"));
        assert!(parse_seed("0x").is_err());
        for s in ["-0.1", "1.1", "nan", "inf"] {
            assert!(parse_ratio(s).is_err());
        }
    }

    #[test]
    fn mismatch_reports_field_values_and_status_two() {
        let expected = ScanStats {
            records: 1,
            ..ScanStats::default()
        };
        let mut errors = Vec::new();
        assert_eq!(
            verify("scalar", &ScanStats::default(), &expected, &mut errors).unwrap(),
            2
        );
        assert_eq!(errors, b"oracle mismatch\nrecords: scalar=0, oracle=1\n");
        errors.clear();
        let same = ScanStats {
            chunks_processed: 3,
            tail_residue_bytes: 17,
            ..expected
        };
        assert_eq!(verify("scalar", &same, &expected, &mut errors).unwrap(), 0);
        assert!(errors.is_empty());
    }

    #[test]
    fn repeated_scan_flags_and_defaults() {
        let Command::Scan(defaults) = Cli::try_parse_from(["prism-cli", "scan", "data"])
            .unwrap()
            .command
        else {
            unreachable!()
        };
        assert_eq!(defaults.engine.as_str(), "auto");
        assert_eq!(defaults.threads, 0);
        assert_eq!(defaults.repeat.get(), 1);
        assert!(defaults.batch_mb.is_none());
        assert_eq!(batch_bytes(None, false).unwrap() / MIB, 256);
        assert_eq!(batch_bytes(None, true).unwrap() / MIB, 32);
        for (flag, value) in [
            ("--repeat", "0"),
            ("--engine", "avx2"),
            ("--threads", "-1"),
            ("--batch-mb", "0"),
        ] {
            assert!(Cli::try_parse_from(["prism-cli", "scan", "data", flag, value]).is_err());
        }
    }

    #[test]
    fn auto_policy_and_headless_routing() {
        let spec = routing::AdaptiveDispatcher::resolve(None, || false).unwrap();
        let threshold = 64 * MIB;
        for engine in [Engine::Scalar, Engine::Simd] {
            spec.select(engine, threshold, 1, |_, _| {
                panic!("CPU selection probed Metal")
            })
            .unwrap();
        }
        let (small, reason) = spec
            .select(Engine::Auto, threshold - 1, 1, |_, _| {
                panic!("small file probed Metal")
            })
            .unwrap();
        assert_eq!(small.name(), SimdEngine::detect().name());
        assert_eq!(reason, spec.simd_reason);
        let (headless, reason) = spec
            .select(Engine::Auto, threshold, 1, |_, _| {
                Err(PrismError::MetalUnavailable)
            })
            .unwrap();
        assert_eq!(headless.name(), SimdEngine::detect().name());
        assert_eq!(reason, "no suitable unified-memory Metal device");
        assert!(matches!(
            spec.select(Engine::Metal, 0, 1, |_, _| Err(
                PrismError::MetalUnavailable
            )),
            Err(PrismError::MetalUnavailable)
        ));
        // A broken GPU kernel on an available device is a real scan failure.
        assert!(matches!(
            spec.select(Engine::Auto, threshold, 1, |_, _| Err(PrismError::Metal(
                "shader".into()
            ))),
            Err(PrismError::Metal(_))
        ));
    }

    #[test]
    fn repeated_report_preserves_sample_order_and_half_nanosecond_median() {
        let runs = [10, 4, 7, 6].map(|ns| (Duration::from_nanos(ns), ScanStats::default()));
        let (minimum, scan_seconds, maximum) = timing_range(&runs);
        assert_eq!(minimum.as_nanos(), 4);
        assert_eq!(maximum.as_nanos(), 10);
        assert!((scan_seconds * 1e9 - 6.5).abs() < 1e-12);
        let report = Report {
            path: None,
            page_size: 64,
            file_bytes: 13,
            physical_chunks: 0,
            total: Duration::from_nanos(40),
            oracle: None,
            engine: Engine::Scalar,
            backend: "scalar",
            selection_reason: "explicit scalar request",
            batch_mb: 256,
            threads: 0,
            workers: 1,
            runs: &runs,
        };
        let mut out = Vec::new();
        report.write(&mut out, true).unwrap();
        let json = String::from_utf8(out).unwrap();
        for fragment in [
            r#""scan_ms":0.0000065"#,
            r#""GB/s":2.000000000"#,
            r#""oracle_verified":null"#,
            r#""engine":"scalar""#,
            r#""backend":"scalar""#,
            r#""threads":0,"threads_used":1,"repeat":4"#,
            r#""scan_ms_runs":[0.000010,0.000004,0.000007,0.000006]"#,
            r#""scan_ms_min":0.000004,"scan_ms_median":0.0000065,"scan_ms_max":0.000010"#,
        ] {
            assert!(json.contains(fragment), "{json}: missing {fragment}");
        }
        let (_, odd, _) = timing_range(&runs[..3]);
        assert!((odd * 1e9 - 7.0).abs() < 1e-12);
    }

    #[test]
    fn json_metrics_preserve_units_stats_and_verification_state() {
        let report = Report {
            path: None,
            page_size: 4096,
            file_bytes: 1 << 30,
            physical_chunks: 64,
            total: Duration::from_millis(1005),
            oracle: Some(Duration::from_millis(2)),
            engine: Engine::Scalar,
            backend: "scalar",
            selection_reason: "explicit scalar request",
            batch_mb: 256,
            threads: 1,
            workers: 1,
            runs: &[(Duration::from_secs(1), ScanStats::default())],
        };
        let mut output = Vec::new();
        report.write(&mut output, true).unwrap();
        assert_eq!(
            std::str::from_utf8(&output).unwrap().trim_end(),
            r#"{"page_size":4096,"file_bytes":1073741824,"physical_chunks":64,"scan_ms":1000.000000,"total_ms":1005.000000,"GB/s":1.073741824,"GiB/s":1.000000000,"oracle_verified":true,"oracle_ms":2.000000,"bytes_scanned":0,"chunks_processed":0,"tail_residue_bytes":0,"clean_quotes":0,"structural_chars":0,"record_newlines":0,"records":0,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false,"engine":"scalar","backend":"scalar","threads":1,"threads_used":1,"repeat":1,"scan_ms_runs":[1000.000000],"scan_ms_min":1000.000000,"scan_ms_median":1000.000000,"scan_ms_max":1000.000000,"selection_reason":"explicit scalar request","batch_mb":256}"#
        );
    }
}
