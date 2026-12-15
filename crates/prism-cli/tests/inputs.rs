//! Public CLI behavior on rotated and compressed logs.
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_prism-cli"));
    cmd.env("PRISM_LANG", "en");
    cmd
}

fn ok(cmd: &mut Command) -> Output {
    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn gzip(data: &[u8]) -> Vec<u8> {
    use flate2::{write::GzEncoder, Compression};
    let mut writer = GzEncoder::new(Vec::new(), Compression::fast());
    writer.write_all(data).unwrap();
    writer.finish().unwrap()
}

fn zstd(data: &[u8]) -> Vec<u8> {
    zstd::stream::encode_all(data, 1).unwrap()
}

#[test]
fn multi_source_query_preserves_order_and_combines_all_aggregates() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.gz");
    let b = dir.path().join("b.ndjson");
    let c = dir.path().join("c.zst");
    let absent = dir.path().join("missing");
    fs::write(
        &a,
        [
            gzip(b"{\"n\":1,\"s\":\"a\"}"),
            gzip(b"\r\n{\"n\":2,\"s\":\"b\"}"),
        ]
        .concat(),
    )
    .unwrap();
    fs::write(&b, b"{\"n\":3,\"s\":\"b\"}").unwrap();
    fs::write(&c, [zstd(b"{\"n\":4,\"s\":\""), zstd(b"a\"}\n")].concat()).unwrap();
    let query = |q: &str| {
        let mut cmd = cli();
        cmd.args(["query", q, "--threads", "1"])
            .arg(&a)
            .arg(&b)
            .arg(&c);
        cmd
    };
    let out = ok(query("exists(.n)").arg("--stats"));
    assert_eq!(out.stdout, b"{\"n\":1,\"s\":\"a\"}\r\n{\"n\":2,\"s\":\"b\"}\n{\"n\":3,\"s\":\"b\"}\n{\"n\":4,\"s\":\"a\"}\n");
    let err = String::from_utf8(out.stderr).unwrap();
    for text in [
        "input_records=4 matched_records=4",
        "input_source=gzip",
        "input_source=zstd",
        "input_source=mmap",
    ] {
        assert!(err.contains(text), "{err}");
    }
    assert_eq!(
        ok(query("| count").args(["--limit", "3"]).arg(absent)).stdout,
        b"3\n"
    );
    assert_eq!(ok(&mut query("| stats(.n)")).stdout,b"{\"matched_records\":4,\"numeric_count\":4,\"sum\":10,\"min\":1,\"max\":4,\"mean\":2.5}\n");
    assert_eq!(
        ok(&mut query("| group_by(.s) | count")).stdout,
        b"{\"key\":\"a\",\"count\":2}\n{\"key\":\"b\",\"count\":2}\n"
    );
}

#[test]
fn scans_report_one_source_per_line_and_keep_single_input_json_schema() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.gz");
    let b = dir.path().join("b.zst");
    fs::write(&a, gzip(b"{}\n{}\n")).unwrap();
    fs::write(&b, zstd(b"{\"x\":\"line\nline\"}")).unwrap();
    let multi = ok(cli()
        .args(["scan", "--threads", "1", "--verify-oracle", "--json"])
        .arg(dir.path().join("*")));
    let text = std::str::from_utf8(&multi.stdout).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    for ((line, name), n) in lines.iter().zip(["a.gz", "b.zst"]).zip([2, 1]) {
        assert!(line.starts_with("{\"path\":"), "{line}");
        assert!(
            line.contains(name)
                && line.contains(&format!("\"records\":{n},"))
                && line.contains("\"oracle_verified\":true"),
            "{line}"
        );
    }
    let single = ok(cli().args(["scan", "--threads", "1", "--json"]).arg(a));
    assert!(!std::str::from_utf8(&single.stdout)
        .unwrap()
        .contains("\"path\":"));
}

fn piped(args: &[&str], data: &[u8]) -> Output {
    let mut child = cli()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn rotated_stream_buffers_preserve_boundaries_across_frames_and_window_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.gz");
    let b = dir.path().join("b.zst");
    let c = dir.path().join("c.gz");
    let mut data = b"{\"id\":1,\"s\":\"".to_vec();
    // The last slash of the first decoded window escapes the next quote.
    data.resize(prism_query::executor::WINDOW_BYTES - 1, b'x');
    data.extend_from_slice(b"\\\"end\"}\n{\"id\":2}");
    fs::write(&a, gzip(&data)).unwrap();
    fs::write(&b, zstd(b"{\"id\":3}\n")).unwrap();
    fs::write(&c, gzip(b"{\"id\":4}")).unwrap();
    let files = [&a, &b, &c];
    let scan = ok(cli()
        .args([
            "scan",
            "--verify-oracle",
            "--json",
            "--repeat",
            "2",
            "--threads",
            "3",
        ])
        .args(files));
    let reports = std::str::from_utf8(&scan.stdout)
        .unwrap()
        .lines()
        .collect::<Vec<_>>();
    assert_eq!(reports.len(), files.len());
    for (report, records) in reports.iter().zip([2, 1, 1]) {
        assert!(
            report.contains(&format!("\"records\":{records},")),
            "{report}"
        );
        assert!(report.contains("\"oracle_verified\":true"), "{report}");
    }
    let query = ok(cli()
        .args(["query", "select(.id)", "--stats", "--threads", "3"])
        .args(files));
    assert_eq!(
        query.stdout,
        b"{\"id\":1}\n{\"id\":2}\n{\"id\":3}\n{\"id\":4}\n"
    );
    assert!(String::from_utf8_lossy(&query.stderr).contains("input_records=4 matched_records=4"));
}

#[test]
fn detect_compression_by_magic_and_propagate_damaged_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("unnamed");
    for encode in [gzip as fn(&[u8]) -> Vec<u8>, zstd] {
        let mut bytes = encode(b"{\"n\":4}\n");
        fs::write(&input, &bytes).unwrap();
        assert_eq!(
            ok(cli().args(["query", "| count"]).arg(&input)).stdout,
            b"1\n"
        );
        let pipe = piped(&["query", ".n == 4 | count", "--threads", "1"], &bytes);
        assert!(
            pipe.status.success(),
            "{}",
            String::from_utf8_lossy(&pipe.stderr)
        );
        assert_eq!(pipe.stdout, b"1\n");
        bytes.truncate(bytes.len() - 3);
        fs::write(&input, &bytes).unwrap();
        for args in [vec!["query", "| count"], vec!["scan", "--json"]] {
            let out = cli().args(args).arg(&input).output().unwrap();
            assert!(!out.status.success() && out.stdout.is_empty());
            assert!(String::from_utf8_lossy(&out.stderr).contains("unnamed"));
        }
    }
    let bad = dir.path().join("bad.gz");
    fs::write(&bad, b"plaintext in a mislabeled compressed file").unwrap();
    assert!(!cli()
        .args(["query", "| count"])
        .arg(bad)
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn zero_limit_accepts_missing_inputs_while_a_positive_limit_opens_them() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["missing.ndjson", "absent*.ndjson"] {
        let path = dir.path().join(name);
        let empty = ok(cli()
            .args(["query", "| count", "--limit", "0", "--stats"])
            .arg(&path));
        assert_eq!(empty.stdout, b"0\n");
        let positive = cli()
            .args(["query", "| count", "--limit", "1"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(!positive.status.success());
    }
}

#[test]
fn limit_can_return_before_a_stdin_producer_closes_the_pipe() {
    for sample in [
        b"{\"n\":1}\n".to_vec(),
        gzip(b"{\"n\":1}\n"),
        zstd(b"{\"n\":1}\n"),
    ] {
        let mut child = cli()
            .args(["query", ".n >= 1", "--limit", "1", "--threads", "1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = child.stdin.take().unwrap();
        pipe.write_all(&sample).unwrap();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(10));
        }
        let ended = child.try_wait().unwrap().is_some();
        if !ended {
            child.kill().unwrap();
        }
        drop(pipe);
        let out = child.wait_with_output().unwrap();
        assert!(
            ended && out.status.success(),
            "live --limit blocked or failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.stdout, b"{\"n\":1}\n");
    }
}

#[cfg(unix)]
#[test]
fn scan_json_escapes_control_characters_in_paths() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a\n\"test\\");
    fs::write(&a, b"{}").unwrap();
    let out = ok(cli().args(["scan", "--json"]).arg(&a).arg(&a));
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), 2);
    assert!(text.contains(r#"a\u000a\"test\\""#), "{text}");
}

#[cfg(windows)]
#[test]
fn windows_glob_accepts_rotated_extension_case_and_escapes_separators() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Service.NDJSON"), b"{}").unwrap();
    let pattern = dir.path().join("*.ndjson");
    let out = ok(cli().args(["scan", "--json"]).arg(pattern));
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), 1);
    assert!(text.starts_with("{\"path\":"), "{text}");
    assert!(text.contains(r#"\\Service.NDJSON""#), "{text}");
    assert!(text.contains("\"records\":1,"), "{text}");
}

#[test]
fn compressed_file_delivers_complete_rows_before_a_later_frame_error() {
    let dir = tempfile::tempdir().unwrap();
    // Use both an explicit suffix and magic-only detection.
    for (name, encode) in [
        ("rotated.gz", gzip as fn(&[u8]) -> Vec<u8>),
        ("rotation", zstd),
    ] {
        let file = dir.path().join(name);
        let mut trailing = encode(b"{\"n\":2}\n");
        trailing.truncate(trailing.len() / 2);
        fs::write(&file, [encode(b"{\"n\":1}\n"), trailing].concat()).unwrap();
        assert_eq!(
            ok(cli()
                .args(["query", ".n == 1 | count", "--limit", "1"])
                .arg(&file))
            .stdout,
            b"1\n"
        );
        let failed = cli()
            .args(["query", ".n == 9 | count", "--limit", "1"])
            .arg(&file)
            .output()
            .unwrap();
        assert!(!failed.status.success() && failed.stdout.is_empty());
        assert!(String::from_utf8_lossy(&failed.stderr).contains(name));
    }
}

#[cfg(unix)]
#[test]
fn limited_query_on_a_compressed_fifo_returns_with_the_writer_open() {
    let dir = tempfile::tempdir().unwrap();
    for (name, data) in [
        ("rotation.gz", gzip(b"{}\n")),
        ("rotation.zst", zstd(b"{}\n")),
        ("no-extension", gzip(b"{}\n")),
    ] {
        let path = dir.path().join(name);
        assert!(Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success());
        // Keeping both ends locally open avoids blocking the test harness
        // during open even if the child fails before it reaches the FIFO.
        let mut writer = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        let mut child = cli()
            .args(["query", "| count", "--limit", "1", "--threads", "1"])
            .arg(&path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writer.write_all(&data).unwrap();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(10));
        }
        let ended = child.try_wait().unwrap().is_some();
        if !ended {
            child.kill().unwrap();
        }
        drop(writer);
        let result = child.wait_with_output().unwrap();
        assert!(
            ended && result.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(result.stdout, b"1\n");
    }
}
