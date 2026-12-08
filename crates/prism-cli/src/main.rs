mod datagen;

use clap::{Parser, Subcommand};
use prism_core::{ChunkKernel, ChunkPlan, MmapFile, ScanStats, DEFAULT_MACRO_CHUNK_BYTES};
use prism_scalar::{scan_contiguous_oracle, ScalarEngine};
use std::error::Error;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const MIB: usize = 1024 * 1024;

#[derive(Parser)]
#[command(version, about = "Page-aligned scalar scanning of NDJSON byte streams")]
struct Cli {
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
    Scan {
        path: PathBuf,
        /// Target size of each physical chunk in MiB.
        #[arg(long, default_value_t = DEFAULT_MACRO_CHUNK_BYTES / MIB)]
        chunk_mb: usize,
        #[arg(long)]
        verify_oracle: bool,
        #[arg(long)]
        json: bool,
    },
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

fn verify(actual: &ScanStats, expected: &ScanStats, err: &mut impl Write) -> io::Result<u8> {
    if actual.semantically_eq(expected) {
        return Ok(0);
    }
    writeln!(err, "oracle mismatch")?;
    macro_rules! differences {
        ($($field:ident),+) => {
            $(if actual.$field != expected.$field {
                writeln!(err, "{}: scalar={}, oracle={}", stringify!($field), actual.$field, expected.$field)?;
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

struct Report {
    page_size: usize,
    file_bytes: usize,
    physical_chunks: usize,
    scan: Duration,
    total: Duration,
    oracle: Option<Duration>,
    stats: ScanStats,
}

impl Report {
    fn write(&self, out: &mut impl Write, json: bool) -> io::Result<()> {
        let ms = |d: Duration| format!("{:.6}", d.as_secs_f64() * 1e3);
        let rate = |unit: f64| {
            if self.file_bytes == 0 {
                String::from("0.000000000")
            } else if self.scan.is_zero() {
                String::from("null")
            } else {
                format!(
                    "{:.9}",
                    self.file_bytes as f64 / unit / self.scan.as_secs_f64()
                )
            }
        };
        let s = self.stats;
        // All values are JSON numbers, booleans or null. The same fields appear in text mode.
        let fields = [
            ("page_size", self.page_size.to_string()),
            ("file_bytes", self.file_bytes.to_string()),
            ("physical_chunks", self.physical_chunks.to_string()),
            ("scan_ms", ms(self.scan)),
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
        ];
        if json {
            write!(out, "{{")?;
            for (i, (name, value)) in fields.iter().enumerate() {
                if i != 0 {
                    write!(out, ",")?;
                }
                write!(out, "\"{name}\":{value}")?;
            }
            writeln!(out, "}}")
        } else {
            for (name, value) in fields {
                writeln!(out, "{name}={value}")?;
            }
            Ok(())
        }
    }
}

fn scan_file(
    path: &Path,
    chunk_mb: usize,
    verify_oracle: bool,
    json: bool,
) -> Result<ExitCode, Box<dyn Error>> {
    let chunk_bytes = chunk_mb
        .checked_mul(MIB)
        .ok_or("chunk size exceeds address space")?;
    let start = Instant::now();
    let mmap = MmapFile::open(path)?;
    mmap.advise_sequential();
    let buf = mmap.as_slice();
    let plan = ChunkPlan::build(buf, mmap.page_size(), chunk_bytes)?;
    let scan_start = Instant::now();
    let stats = ScalarEngine.scan_plan(&mmap, &plan)?;
    let scan_end = Instant::now();
    let oracle = if verify_oracle {
        let begin = Instant::now();
        let expected = scan_contiguous_oracle(buf);
        let elapsed = begin.elapsed();
        let status = verify(&stats, &expected, &mut io::stderr().lock())?;
        if status != 0 {
            return Ok(ExitCode::from(status));
        }
        Some(elapsed)
    } else {
        None
    };
    Report {
        page_size: mmap.page_size(),
        file_bytes: buf.len(),
        physical_chunks: plan.chunks.len(),
        scan: scan_end - scan_start,
        total: scan_end - start,
        oracle,
        stats,
    }
    .write(&mut io::stdout().lock(), json)?;
    Ok(ExitCode::SUCCESS)
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    match Cli::parse().command {
        Command::Scan {
            path,
            chunk_mb,
            verify_oracle,
            json,
        } => scan_file(&path, chunk_mb, verify_oracle, json),
        Command::Datagen {
            output,
            target_bytes,
            seed,
            dirty_ratio,
        } => {
            datagen::generate(&output, target_bytes, seed, dirty_ratio)?;
            writeln!(
                io::stdout().lock(),
                "output={} bytes={target_bytes} seed={seed:#018x} dirty_ratio={dirty_ratio}",
                output.display()
            )?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        eprintln!("prism-cli: {error}");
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
            verify(&ScanStats::default(), &expected, &mut errors).unwrap(),
            2
        );
        assert_eq!(errors, b"oracle mismatch\nrecords: scalar=0, oracle=1\n");
        errors.clear();
        let same = ScanStats {
            chunks_processed: 3,
            tail_residue_bytes: 17,
            ..expected
        };
        assert_eq!(verify(&same, &expected, &mut errors).unwrap(), 0);
        assert!(errors.is_empty());
    }

    #[test]
    fn json_metrics_preserve_units_stats_and_verification_state() {
        let report = Report {
            page_size: 4096,
            file_bytes: 1 << 30,
            physical_chunks: 64,
            scan: Duration::from_secs(1),
            total: Duration::from_millis(1005),
            oracle: Some(Duration::from_millis(2)),
            stats: ScanStats::default(),
        };
        let mut output = Vec::new();
        report.write(&mut output, true).unwrap();
        assert_eq!(
            std::str::from_utf8(&output).unwrap().trim_end(),
            r#"{"page_size":4096,"file_bytes":1073741824,"physical_chunks":64,"scan_ms":1000.000000,"total_ms":1005.000000,"GB/s":1.073741824,"GiB/s":1.000000000,"oracle_verified":true,"oracle_ms":2.000000,"bytes_scanned":0,"chunks_processed":0,"tail_residue_bytes":0,"clean_quotes":0,"structural_chars":0,"record_newlines":0,"records":0,"unclosed_string_at_eof":false,"trailing_backslash_carry_at_eof":false}"#
        );
    }
}
