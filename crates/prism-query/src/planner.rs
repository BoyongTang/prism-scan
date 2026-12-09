use crate::ast::{Expr, Literal, Op, Predicate, Query, Segment};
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
