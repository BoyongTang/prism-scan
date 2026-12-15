use crate::ast::{Expr, Literal, Number, Op, Predicate, Query, Segment};
use memchr::memmem::Finder;
use std::collections::BTreeMap;

/// ASCII needles guaranteed to occur in a matching record whose spelling has
/// no JSON escapes. Hardware always admits an escape-containing tile, and the
/// executor unconditionally admits records that span tile boundaries.
pub fn anchors(query: &Query) -> Vec<Vec<u8>> {
    query.filter.as_ref().map(required).unwrap_or_default()
}

fn required(expr: &Expr) -> Vec<Vec<u8>> {
    match expr {
        Expr::Not(_) => Vec::new(),
        Expr::And(a, b) => {
            let mut left = required(a);
            for item in required(b) {
                add(&mut left, item);
            }
            left
        }
        Expr::Or(a, b) => {
            let right = required(b);
            let mut left = required(a);
            left.retain(|item| right.contains(item));
            left
        }
        Expr::Pred(p) => {
            let mut out = Vec::new();
            match p {
                Predicate::Raw(s) => literal_anchor(&mut out, s, false),
                Predicate::Exists(path) | Predicate::Compare(path, _, _) => {
                    for key in path {
                        if let Segment::Key(key) = key {
                            literal_anchor(&mut out, key, true);
                        }
                    }
                    if let Predicate::Compare(_, op @ (Op::Eq | Op::Contains), Literal::String(s)) =
                        p
                    {
                        literal_anchor(&mut out, s, *op == Op::Eq);
                    }
                }
            }
            out
        }
    }
}

pub(super) struct RowNeedle {
    finder: Finder<'static>,
    required_verbatim: bool,
}

/// Only descend through conjunctions. A passing record must satisfy this
/// comparison, even if the surrounding query also has raw predicates.
pub(super) struct IntegerGuard {
    key: Finder<'static>,
    op: Op,
    threshold: i64,
}

impl IntegerGuard {
    pub(super) fn compile(expr: &Expr) -> Option<Self> {
        match expr {
            Expr::And(a, b) => Self::compile(a).or_else(|| Self::compile(b)),
            Expr::Pred(Predicate::Compare(path, op, Literal::Number(Number::I64(n)))) => {
                let Segment::Key(name) = path.last()? else {
                    return None;
                };
                if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    return None;
                }
                Some(Self {
                    key: Finder::new(&format!("\"{name}\"")).into_owned(),
                    op: *op,
                    threshold: *n,
                })
            }
            _ => None,
        }
    }

    /// Reject only if no spelling of the leaf can satisfy the predicate.
    /// Repeated keys (including in other objects) and Unicode escapes are ambiguous.
    /// Whitespace, negatives, floats and large integers take the full parser.
    pub(super) fn admits(&self, line: &[u8]) -> bool {
        if let Some(pos) = self.key.find(line) {
            let rest = &line[pos + self.key.needle().len()..];
            let Some(mut token) = rest.strip_prefix(b":") else {
                return true;
            };
            let mut value = 0i64;
            let mut digits = 0;
            while let [d @ b'0'..=b'9', tail @ ..] = token {
                if digits == 18 {
                    return true;
                }
                value = value * 10 + i64::from(*d - b'0');
                digits += 1;
                token = tail;
            }
            if digits == 0
                || !matches!(token.first(), Some(b',' | b'}'))
                || self.op.accepts(value.cmp(&self.threshold))
                || self.key.find(token).is_some()
            {
                return true;
            }
        }
        // Only a Unicode escape can spell a letter, digit or underscore
        // differently. Ordinary backslashes in log messages do not hide keys.
        memchr::memchr(b'\\', line).is_some() && memchr::memmem::find(line, b"\\u").is_some()
    }
}

impl RowNeedle {
    pub(super) fn admits(&self, row: &[u8]) -> bool {
        self.finder.find(row).is_some()
            || (!self.required_verbatim && memchr::memchr(b'\\', row).is_some())
    }
}

/// For each mandatory literal, track whether its actual bytes must occur even
/// in escaped JSON. A raw predicate provides that stronger guarantee.
fn row_literals(expr: &Expr) -> BTreeMap<Vec<u8>, bool> {
    match expr {
        Expr::Pred(Predicate::Compare(_, op @ (Op::Eq | Op::Contains), Literal::String(s)))
            if !s.is_empty() && s.bytes().all(|b| b >= 32 && !matches!(b, b'\\' | b'"')) =>
        {
            let bytes = if *op == Op::Eq {
                format!("\"{s}\"").into_bytes()
            } else {
                s.as_bytes().to_vec()
            };
            BTreeMap::from([(bytes, false)])
        }
        Expr::Pred(Predicate::Raw(s)) if !s.is_empty() => {
            BTreeMap::from([(s.as_bytes().to_vec(), true)])
        }
        Expr::And(a, b) => {
            let mut left = row_literals(a);
            for (needle, verbatim) in row_literals(b) {
                *left.entry(needle).or_default() |= verbatim;
            }
            left
        }
        Expr::Or(a, b) => {
            let mut left = row_literals(a);
            let right = row_literals(b);
            left.retain(|needle, verbatim| {
                if let Some(rhs) = right.get(needle) {
                    *verbatim &= *rhs;
                    true
                } else {
                    false
                }
            });
            left
        }
        _ => BTreeMap::new(),
    }
}

/// Field names alone usually appear in every log row. Choose the longest
/// mandatory value literal and prefer a verbatim check when lengths tie.
pub(super) fn row_needle(query: &Query) -> Option<RowNeedle> {
    let (bytes, required_verbatim) = row_literals(query.filter.as_ref()?)
        .into_iter()
        .max_by_key(|(bytes, verbatim)| (bytes.len(), *verbatim))?;
    Some(RowNeedle {
        finder: Finder::new(&bytes).into_owned(),
        required_verbatim,
    })
}

fn literal_anchor(out: &mut Vec<Vec<u8>>, s: &str, quoted: bool) {
    if s.len() + 2 * usize::from(quoted) > 16
        || !s
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\'))
    {
        return;
    }
    let bytes = if quoted {
        format!("\"{s}\"").into_bytes()
    } else {
        s.as_bytes().to_vec()
    };
    if !bytes.is_empty() {
        add(out, bytes);
    }
}

fn add(out: &mut Vec<Vec<u8>>, bytes: Vec<u8>) {
    if out.len() < 4 && !out.contains(&bytes) {
        out.push(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn integer_guard_only_rejects_definite_misses() {
        let guard = |expr| IntegerGuard::compile(parse(expr).unwrap().filter.as_ref().unwrap());
        for expr in [
            "not (.n < 4)",
            ".n < 4 or .x > 1",
            ".n[0] == 0",
            ".n == 1.5",
            r#"."quoted/name" == 42"#,
        ] {
            assert!(guard(expr).is_none(), "{expr}");
        }
        let g = guard("exists(.x) and .events[0].n >= 500").unwrap();
        for row in [
            r#"{"n":200,"events":[{"n":501}]}"#,
            r#"{"events":[{"n":100,"n":500}]}"#,
            r#"{"events":[{"n":100,"\u006e":500}]}"#,
            r#"{"events":[{"\u006e":500}]}"#,
            r#"{"events":[{"n":5e2}]}"#,
            r#"{"events":[{"n":500.1}]}"#,
            r#"{"events":[{"n": 500}]}"#,
            r#"{"n":18446744073709551615}"#,
            r#"{"n":-9223372036854775808}"#,
        ] {
            assert!(g.admits(row.as_bytes()), "{row}");
        }
        for row in [
            r#"{"n":499}"#,
            r#"{"events":[{"n":0}],"s":"c:\\log"}"#,
            "{}",
        ] {
            assert!(!g.admits(row.as_bytes()), "{row}");
        }
    }

    #[test]
    fn integer_guard_agrees_with_exact_comparison_on_simple_integers() {
        for op in ["==", "!=", "<", "<=", ">", ">="] {
            for threshold in [i64::MIN, -1, 0, 1, 500, (1 << 53) + 1, i64::MAX] {
                let q = parse(&format!(".n {op} {threshold}")).unwrap();
                let guard = IntegerGuard::compile(q.filter.as_ref().unwrap()).unwrap();
                for n in [
                    0u64,
                    1,
                    499,
                    500,
                    501,
                    1 << 53,
                    (1 << 53) + 1,
                    999_999_999_999_999_999,
                ] {
                    let line = format!("{{\"n\":{n}}}");
                    assert_eq!(
                        guard.admits(line.as_bytes()),
                        crate::json_eval::evaluate(line.as_bytes(), &q).is_some(),
                        "{line}, {q:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn boolean_and_escaped_literals_only_contribute_necessary_needles() {
        let a = |s| anchors(&parse(s).unwrap());
        assert!(a(r#"not (.service == "auth")"#).is_empty());
        assert_eq!(
            a(r#".service == "auth" || .service == "billing""#),
            [br#""service""#.to_vec()]
        );
        for q in [
            r#".msg == "line1\nline2""#,
            r#".msg ~= "quote\"here""#,
            r#".msg != "no""#,
        ] {
            assert_eq!(a(q), [br#""msg""#.to_vec()]);
        }
        assert!(a(r#"raw ~= "a" or .status > 0"#).is_empty());
        assert_eq!(a(r#".status >= 500 and .service == "auth""#).len(), 3);
    }
}
