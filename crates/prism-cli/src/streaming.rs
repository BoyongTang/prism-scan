use super::*;
use prism_core::{detect_page_size, SummaryReducer};
use prism_query::executor::{escape_inputs, stream_windows};
use prism_scalar::OracleState;
use rayon::prelude::*;

pub(super) fn scan(args: &ScanArgs) -> Result<ExitCode, Box<dyn Error>> {
    if args.chunk_mb == 0 {
        return Err(PrismError::InvalidChunkSize.into());
    }
    if matches!(args.engine, Engine::Metal | Engine::Vulkan) {
        return Err("GPU engines require a mapped file; use auto or simd for stdin".into());
    }
    let start = Instant::now();
    let pool = worker_pool(args.threads)?;
    let kernel: Box<dyn ChunkKernel> = if matches!(args.engine, Engine::Scalar) {
        Box::new(ScalarEngine)
    } else {
        Box::new(SimdEngine::detect())
    };
    // An 8 MiB read is split into 32 independent jobs, even with the
    // default 16 MiB macro size for physical, file-backed chunks.
    let mut passes = Vec::new();
    passes.try_reserve_exact(args.repeat.get())?;
    passes.resize(
        args.repeat.get(),
        (Duration::ZERO, SummaryReducer::default()),
    );
    let batch_mb = batch_bytes(args.batch_mb, false)? / MIB;
    let mut panel = Panel {
        source: "stdin",
        reason: "stdin stream with CPU workers",
        geometry: "stream",
        repeats: args.repeat.get(),
        backend: kernel.name(),
        page_size: detect_page_size()?,
        ..Panel::default()
    };
    let mut oracle = args.verify_oracle.then(OracleState::default);
    let mut oracle_time = Duration::ZERO;
    let mut carry = false;
    let mut chunks = 0;
    let mut size = 0;
    stream_windows(io::stdin(), |data| {
        const JOB: usize = 256 * 1024;
        let setup = args.stats.then(Instant::now);
        let incoming = escape_inputs(data, JOB, carry);
        if let Some(begin) = setup {
            panel.kernel += begin.elapsed();
        }
        for (elapsed, state) in &mut passes {
            let begin = Instant::now();
            let summaries: Vec<_> = pool.install(|| {
                data.par_chunks(JOB)
                    .zip(&incoming)
                    .map(|(b, &c)| kernel.scan_slice(b, c))
                    .collect()
            });
            let reduce_begin = args.stats.then(Instant::now);
            for (&c, raw) in incoming.iter().zip(&summaries) {
                state.push(c, *raw)?;
            }
            carry = summaries.last().unwrap().outgoing_escape_carry;
            let end = Instant::now();
            let time = end - begin;
            *elapsed += time;
            if let Some(t) = reduce_begin {
                let reduce = end - t;
                panel.reduce += reduce;
                panel.kernel += time.saturating_sub(reduce);
            }
        }
        if let Some(reference) = &mut oracle {
            let begin = Instant::now();
            reference.update(data);
            oracle_time += begin.elapsed();
        }
        chunks += incoming.len();
        size += data.len();
        Ok(())
    })?;
    let total = start.elapsed().saturating_sub(oracle_time);
    let runs: Vec<_> = passes
        .into_iter()
        .map(|(time, state)| (time, state.finish(chunks, 0)))
        .collect();
    if let Some(reference) = oracle {
        let expected = reference.finish();
        for (_, s) in &runs {
            let status = verify(kernel.name(), s, &expected, &mut io::stderr().lock())?;
            if status != 0 {
                return Ok(ExitCode::from(status));
            }
        }
    }
    let output_start = Instant::now();
    let mut stdout = io::stdout().lock();
    Report {
        page_size: panel.page_size,
        file_bytes: size,
        physical_chunks: 0,
        total,
        oracle: args.verify_oracle.then_some(oracle_time),
        engine: args.engine,
        backend: kernel.name(),
        selection_reason: "stdin stream with CPU workers",
        batch_mb,
        threads: args.threads,
        workers: pool.current_num_threads(),
        runs: &runs,
    }
    .write(&mut stdout, args.json)?;
    stdout.flush()?;
    if args.stats {
        panel.write = output_start.elapsed();
        panel.total = start.elapsed();
        panel.bytes = size as u64;
        panel.records = runs[0].1.records;
        panel.print()?;
    }
    Ok(ExitCode::SUCCESS)
}
