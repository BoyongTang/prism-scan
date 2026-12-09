use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn gpu_scan_and_query_reuse_devices_across_distinct_mappings() {
    let dir = tempfile::tempdir().unwrap();
    let files = [dir.path().join("first"), dir.path().join("second")];
    for (i, file) in files.iter().enumerate() {
        // Several complete GPU tiles and different unterminated EOF records.
        let mut data = format!("{{\"n\":{i}}}\n").repeat(5000);
        data.push_str(&format!("{{\"n\":{}}}", i + 3));
        std::fs::write(file, data).unwrap();
    }

    for engine in ["metal", "vulkan"] {
        if engine == "metal" && !cfg!(target_os = "macos") {
            continue;
        }
        let run = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_prism"))
                .env("PRISM_LANG", "en")
                .args(args)
                .args(["--engine", engine, "--batch-mb", "1"])
                .args(&files)
                .output()
                .unwrap()
        };
        let scan = run(&["scan", "--verify-oracle", "--json"]);
        let (required, unavailable) = if engine == "metal" {
            (
                "PRISM_REQUIRE_METAL",
                "no suitable unified-memory Metal device",
            )
        } else {
            ("PRISM_REQUIRE_WGPU", "no suitable wgpu compute adapter")
        };
        let err = String::from_utf8_lossy(&scan.stderr);
        if !scan.status.success()
            && err.contains(unavailable)
            && std::env::var(required).as_deref() != Ok("1")
        {
            continue;
        }
        assert!(scan.status.success(), "{err}");
        let json = std::str::from_utf8(&scan.stdout).unwrap();
        assert_eq!(json.lines().count(), 2);
        for line in json.lines() {
            assert!(
                line.contains(r#""oracle_verified":true"#) && line.contains(r#""records":5001,"#),
                "{line}"
            );
        }
        let filtered = run(&["query", ".n >= 3"]);
        assert!(
            filtered.status.success(),
            "{}",
            String::from_utf8_lossy(&filtered.stderr)
        );
        assert_eq!(filtered.stdout, b"{\"n\":3}\n{\"n\":4}");
    }
}

#[test]
fn query_diagnostics_count_all_logical_records_and_leave_rows_on_stdout() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_prism-cli"))
        .env("PRISM_LANG", "en")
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
        .env("PRISM_LANG", "en")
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
fn wgpu_cli_scan_and_query_share_actual_adapter_and_keep_stdout_clean() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    let row = b"{\"n\":7}\n";
    let count = 280_000; // Force three one-MiB ring batches, plus an EOF record.
    file.write_all(&row.repeat(count)).unwrap();
    file.write_all(b"{\"n\":8}").unwrap();
    let bin = env!("CARGO_BIN_EXE_prism-cli");
    let scan = Command::new(bin)
        .env("PRISM_LANG", "en")
        .arg("scan")
        .arg(file.path())
        .args(["--engine", "vulkan", "--verify-oracle", "--stats", "--json"])
        .output()
        .unwrap();
    let err = String::from_utf8(scan.stderr).unwrap();
    if !scan.status.success()
        && err.contains("no suitable wgpu compute adapter")
        && std::env::var("PRISM_REQUIRE_WGPU").as_deref() != Ok("1")
    {
        eprintln!("skipping unavailable wgpu CLI adapter: {err}");
        return;
    }
    assert!(scan.status.success(), "{err}");
    let api = if cfg!(target_os = "macos") {
        "metal"
    } else {
        "vulkan"
    };
    let backend = format!("wgpu-{api}");
    let json = String::from_utf8(scan.stdout).unwrap();
    assert_eq!(json.lines().count(), 1);
    assert!(json.contains(r#""oracle_verified":true"#), "{json}");
    assert!(
        json.contains(&format!(r#""backend":"{backend}""#)),
        "{json}"
    );
    assert!(json.contains(r#""batch_mb":32"#));
    assert!(err.contains(&format!("adapter_backend={api}")));
    assert!(err.contains("adapter_is_software="));
    assert!(err.contains("input_records=280001"));
    assert!(err.contains("geometry=scan_plan"));

    if api == "vulkan" && err.contains("adapter_is_software=true") {
        let auto = Command::new(bin)
            .env("PRISM_LANG", "en")
            .arg("scan")
            .arg(file.path())
            .args(["--gpu-threshold-mb", "0", "--verify-oracle", "--json"])
            .output()
            .unwrap();
        assert!(
            auto.status.success(),
            "{}",
            String::from_utf8_lossy(&auto.stderr)
        );
        let json = String::from_utf8(auto.stdout).unwrap();
        assert!(json.contains(r#""backend":"simd-"#), "{json}");
        assert!(
            json.contains("no suitable hardware Vulkan adapter"),
            "{json}"
        );
        assert!(json.contains(r#""oracle_verified":true"#), "{json}");
    }

    let query = Command::new(bin)
        .env("PRISM_LANG", "en")
        .args(["query", ".n == 7 | count"])
        .arg(file.path())
        .args(["--engine", "vulkan", "--batch-mb", "1", "--stats"])
        .output()
        .unwrap();
    let err = String::from_utf8(query.stderr).unwrap();
    assert!(query.status.success(), "{err}");
    assert_eq!(query.stdout, b"280000\n");
    assert!(err.contains(&format!("backend={backend}")));
    assert!(err.contains(&format!("adapter_backend={api}")));
    assert!(err.contains("input_records=280001 matched_records=280000"));
    assert!(err.contains("batch_mb=1"));
    assert!(err.contains("geometry=default_scan_grid"));
}

#[test]
fn explicit_gpu_requires_a_file_on_both_commands() {
    for engine in ["metal", "vulkan"] {
        for args in [vec!["scan", "-"], vec!["query", "| count", "-"]] {
            let result = Command::new(env!("CARGO_BIN_EXE_prism-cli"))
                .env("PRISM_LANG", "en")
                .args(args)
                .args(["--engine", engine, "--stats"])
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert!(!result.status.success());
            assert!(result.stdout.is_empty());
            let err = String::from_utf8(result.stderr).unwrap();
            assert!(err.contains("require a mapped file"), "{err}");
        }
    }
}
