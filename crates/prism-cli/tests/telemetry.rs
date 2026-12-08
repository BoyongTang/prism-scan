use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn query_diagnostics_count_all_logical_records_and_leave_rows_on_stdout() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_prism-cli"))
        .args(["query", ".n == 1", "-", "--stats", "--threads", "2"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"{\"n\":1}\n{\"n\":2,\"bad\":\"broken\nrow\"}\n{}")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"{\"n\":1}\n");
    let err = std::str::from_utf8(&output.stderr).unwrap();
    for required in [
        "input_source=stdin",
        "mmap_ms=N/A",
        "input_records=3 matched_records=1",
        "sieve_or_kernel_ms=",
        "eval_reduce_ms=",
        "io_write_ms=",
        "total_ms=",
        "M_records/s=",
        "GB/s=",
        "GiB/s=",
    ] {
        assert!(err.contains(required), "missing {required} in {err}");
    }
}

#[test]
fn scan_diagnostics_include_repeat_scope_and_preserve_json() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(b"{}\n{}\n{}").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_prism-cli"))
        .arg("scan")
        .arg(file.path())
        .args([
            "--stats",
            "--engine",
            "scalar",
            "--repeat",
            "2",
            "--verify-oracle",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = std::str::from_utf8(&output.stdout).unwrap();
    assert!(stdout.starts_with('{') && stdout.ends_with("}\n"));
    assert!(stdout.contains(r#""oracle_verified":true"#));
    assert!(!stdout.contains("prism stats"));
    let err = std::str::from_utf8(&output.stderr).unwrap();
    assert!(err.contains("input_bytes=8 physical_chunks=0 tail_residue_bytes=8"));
    assert!(err.contains("repeat=2"));
    assert!(err.contains("input_records=3 matched_records=N/A"));
}

#[test]
fn early_stdout_close_does_not_wait_for_an_idle_stdin_writer() {
    use std::{
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_prism-cli"))
        .args(["query", r#"raw ~= "{""#, "--stats", "--threads", "2"])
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
    assert!(String::from_utf8(result.stderr)
        .unwrap()
        .contains("status=downstream_closed"));
}
