use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

const WRITER_BYTES: usize = 8 * 1024 * 1024;
const MIN_LONG: usize = 32 * 1024;
const MAX_LONG: usize = 128 * 1024;

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn fraction(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }
}

#[derive(Clone, Copy)]
enum Template {
    Nested,
    Escapes,
    Punctuation,
    Unicode,
    Dirty,
    Long,
}

fn sample(rng: &mut SplitMix64, dirty_ratio: f64) -> Template {
    if rng.fraction() < dirty_ratio {
        return Template::Dirty;
    }
    // A uniform choice of templates would let long records dominate by bytes.
    let draw = rng.next() % 1024;
    match draw {
        0 => Template::Long,
        1..=256 => Template::Nested,
        257..=512 => Template::Escapes,
        513..=768 => Template::Punctuation,
        _ => Template::Unicode,
    }
}

fn record(line: &mut Vec<u8>, kind: Template, rng: &mut SplitMix64) -> io::Result<()> {
    line.clear();
    write!(line, "{{\"id\":{}", rng.next())?;
    match kind {
        Template::Nested => line.extend_from_slice(
            br#","service":"api","request":{"method":"GET","status":200,"tags":["edge","ok"]}}"#,
        ),
        Template::Escapes => line.extend_from_slice(
            br#","one":"quote:\"","three":"quote:\\\"","two":"path:\\","four":"path:\\\\"}"#,
        ),
        Template::Punctuation => {
            line.extend_from_slice(br#","payload":"{[a:b,c]} ,{} []::: [{},{},{}]"}"#)
        }
        Template::Unicode => line.extend_from_slice(
            r#","msg":"网关收到请求🚀，路径 C:\\日志；节点 \"甲\""}"#.as_bytes(),
        ),
        Template::Dirty => {
            line.extend_from_slice(b",\"message\":\"upstream timeout\nretrying request\"}")
        }
        Template::Long => {
            let size = MIN_LONG + (rng.next() % (MAX_LONG - MIN_LONG + 1) as u64) as usize;
            line.extend_from_slice(b",\"trace\":\"");
            let payload = b"event={worker:2,queue:[ready,active]}, ";
            let end = size - 3; // Leave room for the closing quote, brace and LF.
            while end - line.len() >= payload.len() {
                line.extend_from_slice(payload);
            }
            line.extend_from_slice(&payload[..end - line.len()]);
            line.extend_from_slice(b"\"}");
        }
    }
    line.push(b'\n');
    Ok(())
}

// The size limit can fall partway into a template, including into a UTF-8
// codepoint. Close the stream with one complete, exactly sized JSON value.
fn finish_record(line: &mut Vec<u8>, size: usize) {
    line.clear();
    if size == 1 {
        line.push(b'0');
    } else if size == 2 {
        line.extend_from_slice(b"0\n");
    } else {
        line.push(b'{');
        line.resize(size - 2, b' ');
        line.extend_from_slice(b"}\n");
    }
}

fn write_stream(
    out: &mut impl Write,
    mut remaining: u64,
    seed: u64,
    dirty_ratio: f64,
) -> io::Result<()> {
    let mut rng = SplitMix64(seed);
    let mut line = Vec::with_capacity(MAX_LONG);
    while remaining != 0 {
        let kind = sample(&mut rng, dirty_ratio);
        record(&mut line, kind, &mut rng)?;
        if line.len() as u64 > remaining {
            // Avoid filling a long space-only object when a long row doesn't fit.
            if matches!(kind, Template::Long) {
                record(&mut line, Template::Nested, &mut rng)?;
            }
            if line.len() as u64 > remaining {
                finish_record(&mut line, remaining as usize);
            }
        }
        out.write_all(&line)?;
        remaining -= line.len() as u64;
    }
    out.flush()
}

pub fn generate(output: &Path, bytes: u64, seed: u64, dirty_ratio: f64) -> io::Result<()> {
    // Publish by rename so another scan of the old file keeps a stable mapping.
    // Create the temporary file in the same directory for an atomic rename.
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    let pid = std::process::id();
    let mut attempt = 0_u64;
    let (path, file) = loop {
        let path = parent.join(format!(".prism-datagen-{pid}-{attempt}.tmp"));
        if path.file_name() == output.file_name() {
            attempt += 1;
            continue;
        }
        match File::create_new(&path) {
            Ok(file) => break (path, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => attempt += 1,
            Err(error) => return Err(error),
        }
    };
    let result = write_stream(
        &mut BufWriter::with_capacity(WRITER_BYTES, file),
        bytes,
        seed,
        dirty_ratio,
    )
    .and_then(|()| fs::rename(&path, output));
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_scalar::scan_contiguous_oracle;

    #[test]
    fn splitmix64_reference_sequence() {
        let mut rng = SplitMix64(0);
        assert_eq!(rng.next(), 0xe220_a839_7b1d_cdaf);
        assert_eq!(rng.next(), 0x6e78_9e6a_a1b9_65f4);
    }

    #[test]
    fn templates_keep_strings_balanced_and_only_dirty_injects_lf() {
        use Template::*;
        for kind in [Nested, Escapes, Punctuation, Unicode, Dirty, Long] {
            let mut line = Vec::new();
            record(&mut line, kind, &mut SplitMix64(7)).unwrap();
            std::str::from_utf8(&line).unwrap();
            let stats = scan_contiguous_oracle(&line);
            assert!(!stats.unclosed_string_at_eof);
            assert_eq!(stats.record_newlines, 1);
            assert_eq!(stats.records, 1);
            assert_eq!(
                line.iter().filter(|&&b| b == b'\n').count(),
                1 + usize::from(matches!(kind, Dirty)),
            );
            if matches!(kind, Long) {
                assert!((MIN_LONG..=MAX_LONG).contains(&line.len()));
            }
        }
    }

    #[test]
    fn exact_sizes_seed_replay_and_dirty_ratio_endpoints() {
        for size in [0, 1, 2, 3, 43, 80, 1234, 100_003] {
            let mut clean = Vec::new();
            write_stream(&mut clean, size, 123, 0.).unwrap();
            assert_eq!(clean.len() as u64, size);
            let stats = scan_contiguous_oracle(&clean);
            assert!(!stats.unclosed_string_at_eof);
            assert_eq!(
                stats.record_newlines,
                clean.iter().filter(|&&b| b == b'\n').count() as u64
            );
            let mut replay = Vec::new();
            write_stream(&mut replay, size, 123, 0.).unwrap();
            assert_eq!(clean, replay);
        }
        let mut dirty = Vec::new();
        write_stream(&mut dirty, 100_003, 123, 1.).unwrap();
        let real = scan_contiguous_oracle(&dirty).record_newlines;
        let all = dirty.iter().filter(|&&b| b == b'\n').count() as u64;
        // Every full template has an interior LF. The size-fitting last row may lack one.
        assert!(all == 2 * real || all == 2 * real - 1);
    }

    #[test]
    fn replacing_output_preserves_an_existing_mapping() {
        use prism_core::MmapFile;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stream");
        fs::write(&path, b"original").unwrap();
        let original = MmapFile::open(&path).unwrap();
        generate(&path, 128, 1, 0.15).unwrap();
        assert_eq!(original.as_slice(), b"original");
        assert_eq!(fs::metadata(path).unwrap().len(), 128);
    }
}
