use prism_core::{MmapFile, PrismError};
use prism_hal_metal::MetalEngine;
use prism_hal_vulkan::VulkanEngine;
use prism_query::ast::{AggSpec, Expr, Literal, Number, Op, Predicate, Query, Segment};
use prism_query::executor::{execute_mmap, QueryBackend};
use prism_query::{json_eval::evaluate, parse};
use proptest::prelude::*;
use proptest::test_runner::{Config, FileFailurePersistence, TestRunner};
use serde_json::Value;
use std::{cmp::Ordering, fs};
use tempfile::tempdir;

fn lookup<'a>(mut value: &'a Value, path: &[Segment]) -> Option<&'a Value> {
    for part in path {
        value = match part {
            Segment::Key(key) => value.get(key)?,
            Segment::Index(i) => value.get(*i)?,
        };
    }
    Some(value)
}

fn numeric_cmp(value: &serde_json::Number, literal: &Number) -> Ordering {
    let vi = value
        .as_i64()
        .map(i128::from)
        .or_else(|| value.as_u64().map(i128::from));
    let (li, lf) = match *literal {
        Number::I64(n) => (Some(i128::from(n)), n as f64),
        Number::U64(n) => (Some(i128::from(n)), n as f64),
        Number::F64(n) => (None, n),
    };
    let vf = value.as_f64().unwrap();
    // First compare like representations. For mixed inputs only equal rounded
    // doubles can hide a difference, and that happens only at integral values.
    if let (Some(a), Some(b)) = (vi, li) {
        return a.cmp(&b);
    }
    let order = vf.partial_cmp(&lf).unwrap();
    if order != Ordering::Equal {
        return order;
    }
    match (vi, li) {
        (Some(a), None) => a.cmp(&(lf as i128)),
        (None, Some(b)) => (vf as i128).cmp(&b),
        _ => order,
    }
}

fn compare(value: &Value, op: &Op, literal: &Literal) -> bool {
    if let Literal::Number(n) = literal {
        let Value::Number(json) = value else {
            return false;
        };
        let order = numeric_cmp(json, n);
        return match op {
            Op::Eq => order.is_eq(),
            Op::Ne => !order.is_eq(),
            Op::Gt => order.is_gt(),
            Op::Ge => order.is_ge(),
            Op::Lt => order.is_lt(),
            Op::Le => order.is_le(),
            Op::Contains => false,
        };
    }
    let eq = match (value, literal) {
        (Value::String(s), Literal::String(want)) if *op == Op::Contains => {
            return s.contains(want)
        }
        (Value::String(s), Literal::String(want)) => s == want,
        (Value::Bool(x), Literal::Bool(y)) => x == y,
        (_, Literal::Null) => value.is_null(),
        _ => return false,
    };
    (*op == Op::Eq && eq) || (*op == Op::Ne && !eq)
}

fn oracle_expr(expr: &Expr, json: Option<&Value>, line: &[u8]) -> Option<bool> {
    let sub = |e| oracle_expr(e, json, line);
    match expr {
        Expr::Pred(Predicate::Raw(s)) => {
            Some(s.is_empty() || line.windows(s.len()).any(|w| w == s.as_bytes()))
        }
        Expr::Pred(Predicate::Exists(p)) => Some(lookup(json?, p).is_some()),
        Expr::Pred(Predicate::Compare(p, op, lit)) => {
            Some(lookup(json?, p).is_some_and(|v| compare(v, op, lit)))
        }
        Expr::Not(a) => sub(a).map(|x| !x),
        Expr::And(a, b) => match (sub(a), sub(b)) {
            (Some(false), _) | (_, Some(false)) => Some(false),
            (Some(true), Some(true)) => Some(true),
            _ => None,
        },
        Expr::Or(a, b) => match (sub(a), sub(b)) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        },
    }
}

#[derive(Default)]
struct Expected {
    lines: Vec<u8>,
    matched: u64,
    numbers: Vec<f64>,
}

fn oracle(rows: &[Vec<u8>], final_lf: bool, query: &Query) -> Expected {
    let mut result = Expected::default();
    for (i, row) in rows.iter().enumerate() {
        let value = serde_json::from_slice::<Value>(row).ok();
        let selected = query.filter.as_ref().map_or(Some(value.is_some()), |e| {
            oracle_expr(e, value.as_ref(), row)
        });
        if selected == Some(true) {
            result.lines.extend_from_slice(row);
            if i + 1 < rows.len() || final_lf {
                result.lines.push(b'\n');
            }
            result.matched += 1;
            if let Some(x) = value
                .as_ref()
                .and_then(|v| v.get("n"))
                .and_then(Value::as_f64)
            {
                result.numbers.push(x);
            }
        }
    }
    result
}

fn close(actual: f64, wanted: f64) {
    assert!(
        (actual - wanted).abs() <= 1e-9 * wanted.abs().max(1.0),
        "{actual} vs {wanted}"
    );
}

fn check_query(mmap: &MmapFile, query: &Query, backend: QueryBackend<'_>, expected: &Expected) {
    let mut output = Vec::new();
    let stats = execute_mmap(mmap, query, backend, &mut output).unwrap();
    assert_eq!(stats.matched_records, expected.matched);
    match &query.agg {
        Some(AggSpec::GroupCount(_) | AggSpec::Project(_)) => {
            unreachable!("checked in workflow tests")
        }
        None => assert_eq!(output, expected.lines),
        Some(AggSpec::Count) => assert_eq!(output, format!("{}\n", expected.matched).as_bytes()),
        Some(AggSpec::Stats(_)) => {
            let json: Value = serde_json::from_slice(&output).unwrap();
            assert_eq!(json["matched_records"].as_u64(), Some(expected.matched));
            assert_eq!(
                json["numeric_count"].as_u64(),
                Some(expected.numbers.len() as u64)
            );
            assert_eq!(stats.numeric_count, expected.numbers.len() as u64);
            let sum: f64 = expected.numbers.iter().sum();
            close(stats.sum, sum);
            close(json["sum"].as_f64().unwrap(), sum);
            let bounds = [
                ("min", expected.numbers.iter().copied().reduce(f64::min)),
                ("max", expected.numbers.iter().copied().reduce(f64::max)),
                (
                    "mean",
                    (!expected.numbers.is_empty()).then(|| sum / expected.numbers.len() as f64),
                ),
            ];
            for (name, want) in bounds {
                if let Some(n) = want {
                    close(json[name].as_f64().unwrap(), n);
                } else {
                    assert_eq!(json.get(name), Some(&Value::Null));
                }
            }
        }
    }
}

fn write_rows(path: &std::path::Path, rows: &[Vec<u8>], final_lf: bool) -> MmapFile {
    let mut data = rows.join(&b'\n');
    if final_lf {
        data.push(b'\n');
    }
    fs::write(path, data).unwrap();
    MmapFile::open(path).unwrap()
}

fn hardware() -> Option<MetalEngine> {
    let available = MetalEngine::is_available();
    assert!(
        available || std::env::var("PRISM_REQUIRE_METAL").as_deref() != Ok("1"),
        "the required Metal backend is unavailable"
    );
    available.then(|| MetalEngine::new().unwrap())
}

fn wgsl_device() -> Option<VulkanEngine> {
    wgsl_with_capacity(prism_hal_metal::TILE_BYTES)
}

fn wgsl_with_capacity(capacity: usize) -> Option<VulkanEngine> {
    match VulkanEngine::for_tests(capacity) {
        Ok(engine) => Some(engine),
        Err(PrismError::VulkanUnavailable)
            if std::env::var("PRISM_REQUIRE_WGPU").as_deref() != Ok("1") =>
        {
            None
        }
        Err(error) => panic!("WGSL query device: {error}"),
    }
}

fn each_backend(
    mmap: &MmapFile,
    query: &Query,
    metal: Option<&MetalEngine>,
    wgsl: Option<&VulkanEngine>,
    expected: &Expected,
) {
    check_query(mmap, query, QueryBackend::Scalar, expected);
    check_query(mmap, query, QueryBackend::Simd, expected);
    if let Some(m) = metal {
        check_query(mmap, query, QueryBackend::Metal(m), expected);
    }
    if let Some(device) = wgsl {
        check_query(mmap, query, QueryBackend::Vulkan(device), expected);
    }
}

#[test]
fn split_anchor_survives_all_hardware_sieves() {
    const TILE: usize = 16384;
    let dir = tempdir().unwrap();
    let path = dir.path().join("boundary");
    let mut pad = b"null".to_vec();
    pad.resize(TILE - 4 - b"{\"x\":".len() - 1, b' ');
    let rows = vec![pad, br#"{"x":"payment_error"}"#.to_vec(), vec![b' '; TILE]];
    let mmap = write_rows(&path, &rows, true);
    assert!(mmap.as_slice()[16380..].starts_with(b"\"payment_error\""));
    let q = parse(".x == \"payment_error\"").unwrap();
    let expected = oracle(&rows, true, &q);
    assert_eq!(expected.matched, 1);
    each_backend(
        &mmap,
        &q,
        hardware().as_ref(),
        wgsl_device().as_ref(),
        &expected,
    );
}

#[test]
fn decoded_strings_duplicate_keys_and_precise_numeric_relations() {
    let row = br#"{"v":null,"\u0076":"aa\u0061b\ud83e\udd80", "x":1,"\u0078":{"n":9007199254740993},"m":18446744073709551615,"f":-0.25, "q\"k":"\b\f\r\t\/\\\""}"#;
    for (query, matched) in [
        (".v ~= \"aab🦀\"", true),
        (".v == \"aaab🦀\"", true),
        (".v ~= \"\"", true),
        (".v != null", true),
        (".missing != null", false),
        (".v != 1", false),
        (".x.n > 9007199254740992.0", true),
        (".x.n == 9007199254740992", false),
        (".m < 18446744073709551616.0", true),
        (".m == 18446744073709551615", true),
        (".f < 0", true),
        (".f >= 0", false),
        (r#"."q\"k" == "\b\f\r\t\/\\\"""#, true),
    ] {
        let q = parse(query).unwrap();
        assert_eq!(evaluate(row, &q).is_some(), matched, "{query}");
        assert_eq!(
            oracle(&[row.to_vec()], false, &q).matched,
            u64::from(matched),
            "{query}"
        );
    }
}

#[test]
fn reject_bad_whole_records_and_match_raw_three_valued_logic() {
    let valid_count = parse("| count").unwrap();
    for v in [
        b"{\"a\":1} trailing" as &[u8],
        br#"{"x":"\ud800"}"#,
        br#"{"x":"\udc00"}"#,
        br#"{"x":"\ud800\u0041"}"#,
        br#"{"a":[true,]}"#,
        br#"{"a":1e999}"#,
        br#"{"a":01}"#,
        b"{\"a\":\"\xff\"}",
        b"{\"a\":\"x\ny\"}",
        b"  ",
        b"{\"a\":.5}",
    ] {
        assert!(serde_json::from_slice::<Value>(v).is_err());
        assert_eq!(evaluate(v, &valid_count), None);
        assert_eq!(evaluate(v, &parse("not exists(.missing)").unwrap()), None);
    }
    for (q, selected) in [
        ("raw ~= \"BAD\"", true),
        ("not (raw ~= \"absent\")", true),
        ("exists(.n) or raw ~= \"BAD\"", true),
        ("exists(.n) and raw ~= \"BAD\"", false),
        ("not (exists(.n) and raw ~= \"absent\")", true),
        ("not exists(.n)", false),
    ] {
        assert_eq!(evaluate(b"BAD\xff", &parse(q).unwrap()).is_some(), selected);
    }
    for depth in [126, 127, 128, 129] {
        let mut row = vec![b'['; depth];
        row.extend(std::iter::repeat(b']').take(depth));
        let serde_valid = serde_json::from_slice::<Value>(&row).is_ok();
        assert_eq!(
            evaluate(&row, &valid_count).is_some(),
            serde_valid,
            "depth={depth}"
        );
    }
}

fn make_row(args: [u8; 5]) -> Vec<u8> {
    let [shape, s, n, f, id] = args;
    let services = [
        r#""auth""#,
        r#""billing""#,
        r#""\u0061uth""#,
        r#""line1\nline2""#,
        r#""quote\"here""#,
        r#""\ud83e\udd80""#,
        r#""\u4e2d\u6587""#,
    ];
    let nums = [
        "0", "-0", "1", "-42", "1.25", "-7.75", "5e2", "null", "\"17\"", "true",
    ];
    let field = if f % 2 == 0 {
        "service"
    } else {
        r"\u0073ervice"
    };
    let service = services[s as usize % services.len()];
    let number = nums[n as usize % nums.len()];
    let flag = if f % 3 == 0 {
        "null"
    } else if f % 3 == 1 {
        "true"
    } else {
        "false"
    };
    let suffix =
        format!(r#""n":{number},"http":{{"t":{id}}},"errors":[{{"code":{number}}}],"flag":{flag}"#);
    match shape % 12 {
        0 => b"BAD\xff!".to_vec(),
        1 => br#"{"service":"auth","n":3,}"#.to_vec(),
        2 => b"{\"n\":3,\"service\":\"bare\nLF\"}".to_vec(),
        3 => format!(r#"{{{suffix}}}"#).into_bytes(),
        4 => format!(r#"{{"service":"auth","{field}":{service},{suffix}}}"#).into_bytes(),
        5 => format!(r#"{{"service":{service},"n":null}}"#).into_bytes(),
        _ => format!(r#"{{"{field}":{service},{suffix}}}"#).into_bytes(),
    }
}

fn expression(code: [u8; 4]) -> String {
    let atoms = [
        r#".service == "auth""#,
        r#".service != "billing""#,
        r#".service ~= "文""#,
        r#".service ~= "quote\"""#,
        r#".service ~= "\n""#,
        r#".service == "🦀""#,
        "exists(.flag)",
        ".n >= 0",
        ".n < -3.5",
        ".flag == true",
        ".flag == null",
        ".flag != null",
        "exists(.http.t)",
        "exists(.errors[1].code)",
        ".errors[0].code > -1",
        ".http.t >= 100",
        r#"raw ~= "BAD""#,
        r#"raw ~= "auth""#,
    ];
    let a = atoms[code[0] as usize % atoms.len()];
    let b = atoms[code[1] as usize % atoms.len()];
    let c = atoms[code[2] as usize % atoms.len()];
    match code[3] % 6 {
        0 => a.into(),
        1 => format!("not ({a} or {b})"),
        2 => format!("({a} or {b}) and {c}"),
        3 => format!("{a} or (not {b} and {c})"),
        4 => format!("{a} and {b}"),
        _ => format!("{a} or {b}"),
    }
}

#[test]
fn ten_thousand_corpora_and_compound_queries_match_serde_across_backends() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("cases");
    let metal = hardware();
    let wgsl = wgsl_device();
    let strategy = (
        prop::collection::vec(any::<[u8; 5]>(), 2..=10),
        any::<[u8; 4]>(),
        any::<bool>(),
    );
    let mut runner = TestRunner::new(Config {
        cases: 10_000,
        source_file: Some(file!()),
        failure_persistence: Some(Box::new(FileFailurePersistence::WithSource("regressions"))),
        ..Config::default()
    });
    runner
        .run(&strategy, |(seeds, code, final_lf)| {
            let mut rows: Vec<_> = seeds.into_iter().map(make_row).collect();
            // A complete tile enters each available GPU sieve for every generated
            // case. Surround the boundary with ordinary and escaped small rows.
            let mut pad = b"null".to_vec();
            let half = rows.len() / 2;
            let prefix_len: usize = rows[..half].iter().map(|r| r.len() + 1).sum();
            pad.resize(16384 - prefix_len - 3, b' ');
            rows.insert(half, pad);
            let mmap = write_rows(&path, &rows, final_lf);
            assert!(mmap.as_slice().len() >= 16384);
            let mut q = parse(&expression(code)).unwrap();
            let expected = oracle(&rows, final_lf, &q);
            each_backend(&mmap, &q, metal.as_ref(), wgsl.as_ref(), &expected);
            q.agg = Some(AggSpec::Stats(vec!["n".into()]));
            each_backend(&mmap, &q, metal.as_ref(), wgsl.as_ref(), &expected);
            if code[3] % 16 == 0 {
                q.agg = Some(AggSpec::Count);
                each_backend(&mmap, &q, metal.as_ref(), wgsl.as_ref(), &expected);
            }
            Ok(())
        })
        .unwrap();
}

proptest! {
    #![proptest_config(Config::with_cases(2048))]
    #[test]
    fn integer_prefilter_preserves_the_last_matching_path(
        first in 0u64..1000,
        last in prop_oneof![0u64..1000, any::<u64>()],
        threshold in -1i64..1000,
        op in prop::sample::select(vec!["==", "!=", "<", "<=", ">", ">="]),
        key in prop::sample::select(vec!["n", r"\u006e"]),
        code in 0..6u8
    ) {
        let value = match code {
            0 => format!("-{last}"),
            1 => format!("{last}e-1"),
            2 => format!("{last}.125"),
            _ => last.to_string(),
        };
        let rows = vec![
            b"{}".to_vec(),
            format!(r#"{{"x":{{"n":{first},"{key}":{value}}}}}"#).into_bytes(),
            format!(r#"{{"n":{first},"x":{{"{key}":{value}}}}}"#).into_bytes(),
            format!(r#"{{"x":{{"n":{first}}},"x":{{"{key}":{value}}}}}"#).into_bytes(),
            format!(r#"{{"path":"C:\\tmp","x":{{"n":{value}}}}}"#).into_bytes(),
            format!(r#"{{"x":{{"n":{value}}},"bad":[,]}}"#).into_bytes(),
        ];
        let query = parse(&format!(".x.n {op} {threshold}")).unwrap();
        let expected = oracle(&rows, true, &query);
        let mut data = rows.join(&b'\n');
        data.push(b'\n');
        let mut actual = Vec::new();
        let mut session = prism_query::executor::QuerySession::new(&query, Some(u64::MAX), false);
        session.stream(data.as_slice(), false, None, &mut actual).unwrap();
        session.finish(&mut actual).unwrap();
        prop_assert_eq!(actual, expected.lines);
    }
}

#[test]
fn valid_number_tokens_match_serde_including_ranged_and_subnormal_values() {
    let stats = parse("| stats(.n)").unwrap();
    let long_fraction = format!("0.{}1e1025", "0".repeat(1024));
    let long_integer = format!("1{}e-1024", "0".repeat(1024));
    for value in [
        "-0",
        "-0.0",
        "0e9999999999999999999",
        "-1e-9999999999999999999",
        "18446744073709551615",
        "18446744073709551616",
        "-9223372036854775809",
        "9007199254740992.5",
        "2.4703282292062327e-324",
        "4.9406564584124654e-324",
        "2.2250738585072014e-308",
        "1.7976931348623157e308",
        "1.7976931348623159e308",
        "1e9999999999999999999",
        &long_fraction,
        &long_integer,
    ] {
        let row = format!(r#"{{"n":{value}}}"#);
        let reference = serde_json::from_slice::<Value>(row.as_bytes())
            .ok()
            .and_then(|v| v["n"].as_f64())
            .map(f64::to_bits);
        let actual = evaluate(row.as_bytes(), &stats).flatten().map(f64::to_bits);
        assert_eq!(actual, reference, "{value}");
    }
}

#[test]
fn prefetched_gpu_windows_keep_row_order_and_drain_after_output_error() {
    use prism_query::executor::{execute_mmap_profiled, WINDOW_BYTES};
    use std::io::{self, Write};
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let dir = tempdir().unwrap();
    let path = dir.path().join("prefetch");
    let mut data = b"{\"id\":0}\n".to_vec();
    for i in 1..=3 {
        data.extend(format!("{{\"id\":{i},\"s\":\"").as_bytes());
        data.resize(i * WINDOW_BYTES - 1, b'x');
        data.extend_from_slice(b"\\\"end\"}\n");
    }
    data.extend_from_slice(b"{\"id\":4}");
    fs::write(&path, &data).unwrap();
    let mmap = MmapFile::open(&path).unwrap();
    let query = parse("select(.id)").unwrap();
    let metal = hardware();
    let wgsl = wgsl_with_capacity(WINDOW_BYTES);
    let mut devices = vec![QueryBackend::Simd];
    devices.extend(metal.as_ref().map(QueryBackend::Metal));
    devices.extend(wgsl.as_ref().map(QueryBackend::Vulkan));
    for backend in devices {
        let error = execute_mmap(&mmap, &query, backend, &mut Closed).unwrap_err();
        assert!(matches!(error, PrismError::Io(ref e) if e.kind() == io::ErrorKind::BrokenPipe));
        let mut out = Vec::new();
        let stats =
            execute_mmap_profiled(&mmap, &query, backend, None, &mut out, true, WINDOW_BYTES)
                .unwrap();
        let profile = stats.profile.unwrap();
        assert_eq!(profile.input_bytes, data.len() as u64);
        assert_eq!((profile.input_records, stats.matched_records), (5, 5));
        assert_eq!(
            out,
            b"{\"id\":0}\n{\"id\":1}\n{\"id\":2}\n{\"id\":3}\n{\"id\":4}\n"
        );
    }
}

#[test]
fn shrinking_gpu_windows_replace_all_bitmaps_and_reinitialize_carries() {
    use prism_hal_simd::sieve::{sieve_tile, TILE_BYTES};
    let metal = hardware();
    let wgsl = wgsl_device();
    let dir = tempdir().unwrap();
    let path = dir.path().join("varying-tiles");
    let mut bytes = vec![b'\\'; 9 * TILE_BYTES];
    for (i, tile) in bytes.chunks_exact_mut(TILE_BYTES).enumerate().step_by(2) {
        tile.fill(b'x');
        tile[..6].copy_from_slice(b"\"\ny\"\n,");
        tile[TILE_BYTES - 1 - i..].fill(b'\\');
    }
    fs::write(&path, &bytes).unwrap();
    let mmap = MmapFile::open(&path).unwrap();
    let mut session = metal.as_ref().map(MetalEngine::sieve_session);
    let mut actual = Vec::with_capacity(9);
    let allocated = actual.as_ptr();
    for (start, count, incoming) in [
        (0, 9, true),
        (1, 1, false),
        (1, 3, true),
        (0, 0, false),
        (2, 6, false),
    ] {
        let range = start * TILE_BYTES..(start + count) * TILE_BYTES;
        let data = &bytes[range.clone()];
        let needles = [if incoming {
            b"absent".to_vec()
        } else {
            b"y".to_vec()
        }];
        let mut carry = incoming;
        let expected: Vec<_> = data
            .chunks_exact(TILE_BYTES)
            .map(|b| {
                let tile = sieve_tile(b, carry, &needles, true);
                carry = tile.outgoing_escape;
                tile
            })
            .collect();
        if let Some(device) = &mut session {
            device
                .sieve_into(&mmap, range, incoming, &needles, &mut actual)
                .unwrap();
            assert_eq!(actual, expected);
            assert_eq!(actual.as_ptr(), allocated);
        }
        if let Some(device) = &wgsl {
            device
                .sieve_into(data, incoming, &needles, &mut actual)
                .unwrap();
            assert_eq!(actual, expected);
            assert_eq!(actual.as_ptr(), allocated);
        }
    }
}

#[test]
fn complete_tiles_are_rejected_retained_and_escape_protected_on_each_backend() {
    use prism_hal_simd::sieve::{sieve_tile, TILE_BYTES};

    // Put the hit between two ordinary records, away from both passthrough
    // edges. A mistaken sieve rejection would remove it from the output.
    let mut rows = Vec::new();
    let others = br#"{"service":"billing"}"#;
    for middle in [
        others.as_slice(),
        br#"{"service":"auth"}"#,
        br#"{"\u0073ervice":"\u0061uth"}"#,
    ] {
        let mut last = others.to_vec();
        last.resize(TILE_BYTES - (others.len() + middle.len() + 3), b' ');
        rows.extend([others.to_vec(), middle.to_vec(), last]);
    }
    let dir = tempdir().unwrap();
    let mmap = write_rows(&dir.path().join("three-tiles"), &rows, true);
    assert_eq!(mmap.as_slice().len(), 3 * TILE_BYTES);
    let q = parse(r#".service == "auth""#).unwrap();
    let needles = prism_query::planner::anchors(&q);
    let want = [false, true, true];
    for scalar in [true, false] {
        let actual: Vec<_> = mmap
            .as_slice()
            .chunks_exact(TILE_BYTES)
            .map(|b| sieve_tile(b, false, &needles, scalar).candidate)
            .collect();
        assert_eq!(actual, want);
    }
    let metal = hardware();
    let wgsl = wgsl_device();
    if let Some(m) = &metal {
        let tiles = m
            .sieve(&mmap, 0..mmap.as_slice().len(), false, &needles)
            .unwrap();
        assert_eq!(tiles.iter().map(|t| t.candidate).collect::<Vec<_>>(), want);
    }
    if let Some(device) = &wgsl {
        let tiles = device.sieve(mmap.as_slice(), false, &needles).unwrap();
        assert_eq!(tiles.iter().map(|t| t.candidate).collect::<Vec<_>>(), want);
    }
    let expected = oracle(&rows, true, &q);
    assert_eq!(expected.matched, 2);
    each_backend(&mmap, &q, metal.as_ref(), wgsl.as_ref(), &expected);
}

#[test]
fn projection_and_group_limits_match_reference_on_real_hardware_tiles() {
    use prism_query::executor::QuerySession;
    let dir = tempdir().unwrap();
    let rows: Vec<_> = (0..4000)
        .map(|i| {
            let key = if i % 3 == 0 {
                r#""a\u0075th""#
            } else {
                r#""db""#
            };
            format!(r#"{{"errors":[{{"code":{}}}],"service":{key}}}"#, i % 9).into_bytes()
        })
        .collect();
    let mmap = write_rows(&dir.path().join("array-rows"), &rows, false);
    let values: Vec<Value> = rows
        .iter()
        .map(|row| serde_json::from_slice(row).unwrap())
        .filter(|v: &Value| v["errors"][0]["code"].as_u64().unwrap() >= 4)
        .take(1200)
        .collect();
    let projections:Vec<_>=values.iter().map(|v|serde_json::json!({"service":v["service"],"code":v["errors"][0]["code"],"unused":null})).collect();
    let auth = values.iter().filter(|v| v["service"] == "auth").count();
    let groups = vec![
        serde_json::json!({"key":"auth","count":auth}),
        serde_json::json!({"key":"db","count":values.len()-auth}),
    ];
    let metal = hardware();
    let wgsl = wgsl_device();
    let mut backends = vec![QueryBackend::Scalar, QueryBackend::Simd];
    if let Some(m) = &metal {
        backends.push(QueryBackend::Metal(m));
    }
    if let Some(g) = &wgsl {
        backends.push(QueryBackend::Vulkan(g));
    }
    for (op, expected) in [
        ("project(.service,.errors[0].code,.unused)", projections),
        ("group_by(.service) | count", groups),
    ] {
        let query = parse(&format!(".errors[0].code >= 4 | {op}")).unwrap();
        for &backend in &backends {
            let mut session = QuerySession::new(&query, Some(1200), false);
            let mut out = Vec::new();
            session.mmap(&mmap, backend, None, &mut out, 16384).unwrap();
            assert_eq!(session.finish(&mut out).unwrap().matched_records, 1200);
            let actual: Vec<Value> = serde_json::Deserializer::from_slice(&out)
                .into_iter()
                .map(Result::unwrap)
                .collect();
            assert_eq!(actual, expected);
        }
    }
}
