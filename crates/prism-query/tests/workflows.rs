use prism_query::executor::{execute_stream, QuerySession};
use prism_query::parse;
use serde_json::{json, Value};
use std::io::{self, Cursor, Read};

fn execute(query: &str, sources: &[&[u8]], limit: Option<u64>) -> Vec<u8> {
    let query = parse(query).unwrap();
    let mut session = QuerySession::new(&query, limit, true);
    let mut out = Vec::new();
    for &source in sources {
        session.stream(source, true, None, &mut out).unwrap();
    }
    session.finish(&mut out).unwrap();
    out
}

#[test]
fn raw_files_keep_eof_and_restart_quote_state() {
    let out = execute(
        r#"raw ~= "hit""#,
        &[b"hit1", b"x\n", b"hit2\n", b"hit3\""],
        None,
    );
    assert_eq!(out, b"hit1\nhit2\nhit3\"");
    let out = execute(r#"raw ~= "hit""#, &[b"hit\"\nhit", b"hit2\nhit3"], Some(2));
    assert_eq!(out, b"hit\"\nhit\nhit2\n");
    assert_eq!(execute("| count", &[b"{}\n{}\n", b"{}\n"], Some(2)), b"2\n");
}

#[test]
fn projection_traverses_indexed_paths_and_duplicate_parents_replace_children() {
    let data = br#"{"x":[{"s":7}],"x":[{"s":8}],"y":"a\tb"}
{"x":[{"s":1}],"x":null}
{"x":[{"s":1}],"x":[{}]}
"#;
    let out = execute("project(.x[0].s, .y)", &[data], None);
    let parsed: Vec<Value> = serde_json::Deserializer::from_slice(&out)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        parsed,
        [
            json!({"s":8,"y":"a\tb"}),
            json!({"s":null,"y":null}),
            json!({"s":null,"y":null})
        ]
    );
    assert!(parse("project(.x.n,.y.n)").is_err());
    assert!(parse("project(.x[-1])").is_err());
    let qs = r#".[0].n == 2 | select(.[1]."e\\k")"#;
    let row = br#"[{"n":2},{"e\\k":"text"}]"#;
    assert_eq!(execute(qs, &[row], None), b"{\"e\\\\k\":\"text\"}\n");
}

#[test]
fn escaped_spellings_do_not_alias_literal_backslashes() {
    let rows = br#"{"msg":"\n","\u0061":1}
{"msg":"\\n","\\u0061":2}
"#;
    for expr in [r#".msg == "\\n""#, r#"exists(."\\u0061")"#] {
        assert_eq!(
            execute(expr, &[rows], None),
            &rows[rows.iter().position(|&b| b == b'\n').unwrap() + 1..]
        );
    }
    assert_eq!(execute(r#"."\\u0061" == 2 | count"#, &[rows], None), b"1\n");
    assert_eq!(execute(r#".msg == "\n" | count"#, &[rows], None), b"1\n");
}

#[test]
fn raw_projection_never_reuses_previous_or_partially_valid_fields() {
    let rows = b"{\"x\":1,\"id\":0}\n{\"x\":3,\"id\":}\n{\"id\":2,\"x\":\"\xff\"}\n{\"id\":4}\n";
    let result = execute(r#"raw ~= "id" | select(.x,.id)"#, &[rows], None);
    assert_eq!(result,
        b"{\"x\":1,\"id\":0}\n{\"x\":null,\"id\":null}\n{\"x\":null,\"id\":null}\n{\"x\":null,\"id\":4}\n");
}

#[test]
fn groups_resolve_escaped_keys_and_preserve_types_across_sources() {
    let a = br#"{"k":"auth"}
{"k":"a\u0075th"}
{"k":1}
{"k":1.0}
{"k":"1"}
{"k":null}"#;
    let b = br#"{"k":true}
{}
{"k":[0]}
{"k":false}
"#;
    let out = execute("group_by(.k) | count", &[a, b], Some(9));
    let entries: Vec<Value> = serde_json::Deserializer::from_slice(&out)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        entries,
        [
            json!({"key":"1","count":1}),
            json!({"key":"auth","count":2}),
            json!({"key":1,"count":2}),
            json!({"key":null,"count":3}),
            json!({"key":true,"count":1})
        ]
    );
}

#[test]
fn stats_preserve_low_order_terms_across_tiles_and_files() {
    let mut data = b"{\"x\":10000000000000000}\n".to_vec();
    for _ in 0..4001 {
        data.extend(b"{\"x\":1}\n");
    }
    let out = execute("| stats(.x)", &[&data, b"{\"x\":-10000000000000000}"], None);
    let stats: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(stats["sum"], 4001);
    assert_eq!(stats["numeric_count"], 4003);
}

#[test]
fn limit_never_reads_again_after_a_complete_match() {
    struct OneRead(bool);
    impl Read for OneRead {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            assert!(!self.0, "read past matching record");
            self.0 = true;
            let data = b"{}\n{}\n";
            b[..data.len()].copy_from_slice(data);
            Ok(data.len())
        }
    }
    for limit in [0, 1] {
        let q = parse("| count").unwrap();
        let mut session = QuerySession::new(&q, Some(limit), false);
        let mut out = Vec::new();
        session
            .stream(OneRead(limit == 0), false, None, &mut out)
            .unwrap();
        assert!(session.is_full());
        session.finish(&mut out).unwrap();
        assert_eq!(out, format!("{limit}\n").as_bytes());
    }
}

#[test]
fn many_paths_cross_inline_storage_and_restore_the_last_duplicate() {
    let query = (0..20)
        .map(|n| format!("exists(.x[{n}])"))
        .collect::<Vec<_>>()
        .join(" and ");
    let q = parse(&format!("{query} | count")).unwrap();
    let array = (0..20).map(|_| "null").collect::<Vec<_>>().join(",");
    let data = format!("{{\"x\":[{array}]}}\n{{\"x\":[{array}],\"x\":[]}}\n");
    let mut out = Vec::new();
    execute_stream(Cursor::new(data), &q, true, None, &mut out).unwrap();
    assert_eq!(out, b"1\n");
}

#[test]
fn numeric_groups_use_query_number_semantics_beyond_u64() {
    let data=b"{\"v\":18446744073709551615}\n{\"v\":18446744073709551616}\n{\"v\":1.8446744073709552e19}\n{\"v\":-0.0}\n{\"v\":0}\n{\"v\":1}\n{\"v\":1e0}\n";
    let out = execute("group_by(.v) | count", &[data], None);
    assert_eq!(out,b"{\"key\":0,\"count\":2}\n{\"key\":1,\"count\":2}\n{\"key\":18446744073709551615,\"count\":1}\n{\"key\":18446744073709551616,\"count\":2}\n");
}

#[test]
fn projected_containers_emit_one_compact_json_line_and_preserve_string_contents() {
    let data = b"{\"payload\": [\r { \"message\" : \"a b\\\"c\\n\\\\d\" }\t, 3.00e+2 ]}\n";
    let out = execute("select(.payload)", &[data], None);
    assert_eq!(
        out,
        b"{\"payload\":[{\"message\":\"a b\\\"c\\n\\\\d\"},3.00e+2]}\n"
    );
    let invalid = b"{\"n\":9,\"token\":\"BAD\nignored";
    assert_eq!(execute(r#"raw ~= "BAD""#, &[invalid], None), invalid);
    assert_eq!(
        execute(
            r#"raw ~= "BAD" or exists(.n) | select(.n)"#,
            &[invalid],
            None
        ),
        b"{\"n\":null}\n"
    );
    assert!(execute(
        r#"raw ~= "BAD" and exists(.n) | select(.n)"#,
        &[invalid],
        None
    )
    .is_empty());
}

#[test]
fn parallel_limits_commit_only_the_ordered_prefix_across_sources_and_tiles() {
    // Four tiles of 64-byte rows. The first tile has two matches and the
    // second has four, so the global limit can land on either side of a tile.
    let make_row = |n: usize, hit| {
        let text = format!(r#"{{"n":{n},"hit":{hit},"group":{}}}"#, n % 3);
        format!("{text:<63}\n")
    };
    let first = make_row(0, true) + &make_row(1, true);
    let mut second = String::new();
    let mut selected = vec![0, 1];
    for i in 0..1024 {
        let n = i + 2;
        let hit = [100, 250, 257, 260, 270, 300, 513].contains(&i);
        second += &make_row(n, hit);
        if hit {
            selected.push(n);
        }
    }
    for workers in [1, 4] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        for limit in [1, 2, 3, 4, 5, 6, 9, 12] {
            let prefix = &selected[..limit.min(selected.len())];
            let expected_rows = prefix
                .iter()
                .map(|&n| make_row(n, true))
                .collect::<String>();
            for expr in [
                r#"raw ~= "true""#,
                ".hit == true | select(.n)",
                ".hit == true | count",
                ".hit == true | group_by(.group) | count",
                ".hit == true | stats(.n)",
            ] {
                // The reference sees only the first N known matches and has no limit.
                let expected = execute(expr, &[expected_rows.as_bytes()], None);
                let query = parse(expr).unwrap();
                let mut session = QuerySession::new(&query, Some(limit as u64), false);
                let mut out = Vec::new();
                for source in [&first, &second] {
                    session
                        .stream(source.as_bytes(), false, Some(&pool), &mut out)
                        .unwrap();
                }
                let stats = session.finish(&mut out).unwrap();
                assert_eq!(stats.matched_records, prefix.len() as u64);
                assert_eq!(out, expected, "{expr}, limit={limit}, workers={workers}");
            }
        }
    }
}

#[test]
fn finite_limited_stream_uses_background_windows_and_bounds_read_ahead() {
    use prism_query::executor::WINDOW_BYTES;
    use std::thread::{self, ThreadId};

    struct FileReader {
        caller: ThreadId,
        bytes_read: usize,
        largest_request: usize,
        hit_offset: usize,
    }

    impl Read for FileReader {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            assert_ne!(thread::current().id(), self.caller, "decoder ran inline");
            // Infinite input after the hit. At most one following buffer may
            // be filled while the consumer evaluates the window with the hit.
            assert!(self.bytes_read <= self.hit_offset + WINDOW_BYTES);
            self.largest_request = self.largest_request.max(out.len());
            let start = self.bytes_read;
            self.bytes_read += out.len();
            out.fill(b'x');
            // Delimit each large non-matching row without allocating a fixture.
            for n in (start.next_multiple_of(1024)..self.bytes_read).step_by(1024) {
                out[n - start] = b'\n';
            }
            if (start..self.bytes_read).contains(&self.hit_offset) {
                let i = self.hit_offset - start;
                out[i..i + 5].copy_from_slice(b"\nhit\n");
            }
            Ok(out.len())
        }
    }

    let q = parse(r#"raw ~= "hit""#).unwrap();
    // Check a first-window hit and a rare hit after multiple decompression windows.
    for (offset, max_read) in [
        (8, 64 * 1024 + 128 * 1024),
        (WINDOW_BYTES + 65544, 3 * WINDOW_BYTES - 64 * 1024),
    ] {
        let mut f = FileReader {
            caller: thread::current().id(),
            bytes_read: 0,
            largest_request: 0,
            hit_offset: offset,
        };
        let mut query = QuerySession::new(&q, Some(2), false);
        let mut out = Vec::new();
        query
            .stream(&b"hit-first"[..], true, None, &mut out)
            .unwrap();
        query.file_stream(&mut f, false, None, &mut out).unwrap();
        assert!(query.is_full());
        query.finish(&mut out).unwrap();
        assert_eq!(out, b"hit-first\nhit\n");
        assert!(f.bytes_read <= max_read);
        if offset > WINDOW_BYTES {
            assert_eq!(f.largest_request, WINDOW_BYTES);
        }
    }
}
