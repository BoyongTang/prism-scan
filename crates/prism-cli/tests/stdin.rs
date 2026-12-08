use prism_scalar::scan_contiguous_oracle;
use std::io::Write;
use std::process::{Command, Stdio};

const WINDOW: usize = 8 * 1024 * 1024;

fn pipe(args: &[&str], input: &[u8]) -> Vec<u8> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_prism-cli"))
        .env("PRISM_LANG", "en")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let result = std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(input).unwrap());
        child.wait_with_output().unwrap()
    });
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}

#[test]
fn pipe_scan_preserves_escape_and_string_state_on_every_repetition() {
    let mut input = vec![b'x'; WINDOW - 1];
    input[0] = b'"';
    input.extend_from_slice(b"\\\"\n,[]\"\n{}");
    let expected = scan_contiguous_oracle(&input);
    let bytes = pipe(
        &["scan", "--threads", "2", "--repeat", "2", "--verify-oracle"],
        &input,
    );
    let report = std::str::from_utf8(&bytes).unwrap();
    for (name, val) in [
        ("bytes_scanned", expected.bytes_scanned),
        ("record_newlines", expected.record_newlines),
        ("structural_chars", expected.structural_chars),
        ("records", expected.records),
        ("repeat", 2),
        ("threads_used", 2),
        ("physical_chunks", 0),
    ] {
        assert!(
            report.lines().any(|line| line == format!("{name}={val}")),
            "{report}"
        );
    }
    assert!(report.contains("oracle_verified=true"));
}

#[test]
fn pipe_query_stitches_a_multiwindow_record_and_keeps_final_line_bytes() {
    let mut input = b"{\"padding\":\"".to_vec();
    input.resize(WINDOW + 1024, b'x');
    input.extend_from_slice(br#"","\u0074ag":true,"n":2.5}"#);
    input.extend_from_slice(b"\n{\"tag\":true,\"n\":3.5}");
    let got = pipe(
        &["query", "exists(.tag) | stats(.n)", "-", "--threads", "2"],
        &input,
    );
    assert_eq!(got,b"{\"matched_records\":2,\"numeric_count\":2,\"sum\":6,\"min\":2.5,\"max\":3.5,\"mean\":3}\n");
    assert_eq!(
        pipe(
            &["query", ".n >= 3", "--threads", "2"],
            b"{\"n\":3}\r\n{}\n{\"n\":4}"
        ),
        b"{\"n\":3}\r\n{\"n\":4}"
    );
}

#[test]
fn early_stdout_close_does_not_wait_for_an_idle_stdin_writer() {
    check_downstream_close(false);
}

#[test]
fn early_stdout_close_with_stats_reports_cancelled_query() {
    check_downstream_close(true);
}

fn check_downstream_close(stats: bool) {
    use std::{
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_prism-cli"));
    cmd.env("PRISM_LANG", "en")
        .args(["query", r#"raw ~= "{""#, "--threads", "2"]);
    if stats {
        cmd.arg("--stats");
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take()); // downstream exits as soon as it starts
    let mut upstream = child.stdin.take().unwrap();
    let (release, hold) = mpsc::channel::<()>();
    let writer = thread::spawn(move || {
        let mut row = b"{\"data\":\"".to_vec();
        row.resize(1021, b'a');
        row.extend_from_slice(b"\"}\n");
        let block = row.repeat(1024);
        // Two full read windows, then a partial window with an open pipe.
        for _ in 0..17 {
            if upstream.write_all(&block).is_err() {
                return;
            }
        }
        let _ = hold.recv_timeout(Duration::from_secs(25));
        drop(upstream);
    });
    let start = Instant::now();
    let completed = loop {
        if child.try_wait().unwrap().is_some() {
            break true;
        }
        if start.elapsed() > Duration::from_secs(20) {
            child.kill().unwrap();
            break false;
        }
        thread::sleep(Duration::from_millis(20));
    };
    drop(release);
    let result = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert!(
        completed,
        "CLI blocked waiting for another stdin read after EPIPE"
    );
    assert!(result.status.success());
    let stderr = String::from_utf8(result.stderr).unwrap();
    if stats {
        assert!(stderr.contains("status=downstream_closed"), "{stderr}");
    } else {
        assert!(stderr.is_empty(), "{stderr}");
    }
}
