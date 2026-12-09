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
