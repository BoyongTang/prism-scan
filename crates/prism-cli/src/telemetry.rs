//! Wall-clock diagnostics. All fields go to a separate stderr writer.
use super::{i18n, ms, Backend, MIB};
use std::io::{self, Write};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Panel {
    pub geometry: &'static str,
    pub source: &'static str,
    pub page_size: usize,
    pub bytes: u64,
    pub physical_chunks: usize,
    pub tail: usize,
    pub backend: &'static str,
    pub reason: &'static str,
    pub adapter: Option<String>,
    pub adapter_api: Option<&'static str>,
    pub software: Option<bool>,
    pub batch_mb: Option<usize>,
    pub repeats: usize,
    pub records: u64,
    pub matched: Option<u64>,
    pub mmap: Option<Duration>,
    pub kernel: Duration,
    pub reduce: Duration,
    pub write: Duration,
    pub total: Duration,
}

impl Panel {
    pub fn route(&mut self, backend: &Backend, reason: &'static str, batch_bytes: usize) {
        self.backend = backend.name();
        self.reason = reason;
        if matches!(backend, Backend::Metal(_) | Backend::Vulkan(_)) {
            self.batch_mb = Some(batch_bytes / MIB);
        }
        if let Backend::Vulkan(engine) = backend {
            self.adapter = Some(engine.name().to_owned());
            self.adapter_api = Some(engine.adapter_backend());
            self.software = Some(engine.is_software());
        }
    }

    pub fn print(&self) -> io::Result<()> {
        self.write_to(&mut io::stderr().lock())
    }

    fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        let lang = i18n::current();
        let field = |key| lang.field(key);
        writeln!(out, "{}", lang.text("panel"))?;
        writeln!(
            out,
            "{}={} {}={} {}={} {}={} {}={} {}={}",
            field("input_source"),
            self.source,
            field("page_size"),
            self.page_size,
            field("input_bytes"),
            self.bytes,
            field("physical_chunks"),
            self.physical_chunks,
            field("tail_residue_bytes"),
            self.tail,
            field("geometry"),
            self.geometry
        )?;
        writeln!(
            out,
            "{}={} {}={} {}={} {}={}",
            field("backend"),
            self.backend,
            field("selection_reason"),
            lang.reason(self.reason),
            field("batch_mb"),
            self.batch_mb
                .map_or_else(|| lang.value("N/A").into(), |size| size.to_string()),
            field("repeat"),
            self.repeats
        )?;
        if let (Some(adapter), Some(api), Some(software)) =
            (&self.adapter, self.adapter_api, self.software)
        {
            writeln!(
                out,
                "{}={} {}={} {}={}",
                field("adapter"),
                adapter,
                field("adapter_backend"),
                api,
                field("adapter_is_software"),
                lang.value(if software { "true" } else { "false" })
            )?;
        }
        let map = self.mmap.map_or_else(|| lang.value("N/A").into(), ms);
        writeln!(
            out,
            "{}={} {}={} {}={} {}={} {}={}",
            field("mmap_ms"),
            map,
            field("sieve_or_kernel_ms"),
            ms(self.kernel),
            field("eval_reduce_ms"),
            ms(self.reduce),
            field("io_write_ms"),
            ms(self.write),
            field("total_ms"),
            ms(self.total)
        )?;
        writeln!(
            out,
            "{}={} {}={}",
            field("input_records"),
            self.records,
            field("matched_records"),
            self.matched
                .map_or_else(|| lang.value("N/A").into(), |v| v.to_string())
        )?;
        let active = (self.kernel + self.reduce).as_secs_f64();
        let rate = |n: f64| {
            if active == 0.0 {
                lang.value("N/A").into()
            } else {
                format!("{:.9}", n * self.repeats as f64 / active)
            }
        };
        writeln!(
            out,
            "GB/s={} GiB/s={} M_records/s={} {}",
            rate(self.bytes as f64 / 1e9),
            rate(self.bytes as f64 / (1u64 << 30) as f64),
            rate(self.records as f64 / 1e6),
            if lang.english() {
                "rate_scope=kernel_plus_eval_reduce"
            } else {
                lang.text("rate_scope")
            }
        )?;
        Ok(())
    }
}
