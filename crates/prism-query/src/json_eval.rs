//! Validate the complete JSON record on first field access, then walk its
//! borrowed spans for each requested path. Raw predicates use the original
//! bytes directly. Each string decoder buffers at most four UTF-8 bytes.

use crate::ast::{AggSpec, Expr, Literal, Number, Op, Predicate, Query};
use std::{cell::OnceCell, cmp::Ordering};

struct Cursor<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(src: &'a [u8]) -> Self {
        Self { src, pos: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }

    fn eat(&mut self, byte: u8) -> bool {
        let hit = self.peek() == Some(byte);
        self.pos += usize::from(hit);
        hit
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn digit_run(&mut self) -> Option<()> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        (self.pos > start).then_some(())
    }

    fn numeric(&mut self) -> Option<()> {
        let start = self.pos;
        self.eat(b'-');
        if !self.eat(b'0') {
            self.digit_run()?;
        }
        if self.eat(b'.') {
            self.digit_run()?;
        }
        if self.eat(b'e') || self.eat(b'E') {
            if !self.eat(b'+') {
                self.eat(b'-');
            }
            self.digit_run()?;
        }
        // The grammar alone admits overflowing exponents like 1e999.
        number(&self.src[start..self.pos]).map(|_| ())
    }

    fn quoted(&mut self) -> Option<&'a [u8]> {
        if !self.eat(b'"') {
            return None;
        }
        let start = self.pos;
        loop {
            let byte = self.peek()?;
            self.pos += 1;
            match byte {
                b'"' => return Some(&self.src[start..self.pos - 1]),
                b'\\' => {
                    escape(self.src, &mut self.pos)?;
                }
                0..=31 => return None,
                _ => {}
            }
        }
    }

    fn value(&mut self, depth: usize) -> Option<()> {
        match self.peek()? {
            b'"' => self.quoted().map(|_| ()),
            b'-' | b'0'..=b'9' => self.numeric(),
            b'{' | b'[' => {
                // serde_json's default recursion budget admits 127 containers.
                if depth >= 127 {
                    return None;
                }
                let object = self.eat(b'{');
                let closing = if object {
                    b'}'
                } else {
                    self.pos += 1;
                    b']'
                };
                self.ws();
                if self.eat(closing) {
                    return Some(());
                }
                loop {
                    if object {
                        self.quoted()?;
                        self.ws();
                        if !self.eat(b':') {
                            return None;
                        }
                        self.ws();
                    }
                    self.value(depth + 1)?;
                    self.ws();
                    if self.eat(closing) {
                        return Some(());
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                    self.ws();
                }
            }
            first => {
                let word: &[u8] = match first {
                    b't' => b"true",
                    b'f' => b"false",
                    b'n' => b"null",
                    _ => return None,
                };
                if !self.src[self.pos..].starts_with(word) {
                    return None;
                }
                self.pos += word.len();
                Some(())
            }
        }
    }
}

fn hex4(src: &[u8], pos: &mut usize) -> Option<u32> {
    let mut value = 0;
    for &ch in src.get(*pos..*pos + 4)? {
        value = value * 16
            + match ch {
                b'0'..=b'9' => u32::from(ch - b'0'),
                b'A'..=b'F' => u32::from(ch - b'A' + 10),
                b'a'..=b'f' => u32::from(ch - b'a' + 10),
                _ => return None,
            };
    }
    *pos += 4;
    Some(value)
}

// pos points immediately after the introducing backslash.
fn escape(src: &[u8], pos: &mut usize) -> Option<char> {
    let ch = *src.get(*pos)?;
    *pos += 1;
    Some(match ch {
        b'"' | b'/' | b'\\' => char::from(ch),
        b'b' => '\u{8}',
        b'f' => '\u{c}',
        b'n' => '\n',
        b'r' => '\r',
        b't' => '\t',
        b'u' => {
            let high = hex4(src, pos)?;
            let code = if (0xd800..=0xdbff).contains(&high) {
                if !src.get(*pos..)?.starts_with(b"\\u") {
                    return None;
                }
                *pos += 2;
                let low = hex4(src, pos)?;
                if !(0xdc00..=0xdfff).contains(&low) {
                    return None;
                }
                0x10000 + (high - 0xd800) * 1024 + low - 0xdc00
            } else {
                high
            };
            char::from_u32(code)?
        }
        _ => return None,
    })
}

#[derive(Clone)]
struct Decoded<'a> {
    src: &'a [u8],
    pos: usize,
    pending: [u8; 4],
    next_byte: usize,
    end: usize,
}

impl<'a> Decoded<'a> {
    fn new(src: &'a [u8]) -> Self {
        Self {
            src,
            pos: 0,
            pending: [0; 4],
            next_byte: 0,
            end: 0,
        }
    }
}

impl Iterator for Decoded<'_> {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        if self.next_byte != self.end {
            let byte = self.pending[self.next_byte];
            self.next_byte += 1;
            return Some(byte);
        }
        let byte = *self.src.get(self.pos)?;
        self.pos += 1;
        if byte != b'\\' {
            return Some(byte);
        }
        let ch = escape(self.src, &mut self.pos)?;
        self.end = ch.encode_utf8(&mut self.pending).len();
        self.next_byte = 1;
        Some(self.pending[0])
    }
}

fn string_eq(raw: &[u8], text: &str) -> bool {
    if raw.contains(&b'\\') {
        Decoded::new(raw).eq(text.bytes())
    } else {
        raw == text.as_bytes()
    }
}

fn bytes_contain(bytes: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || bytes.windows(needle.len()).any(|part| part == needle)
}

fn string_contains(raw: &[u8], needle: &str) -> bool {
    if !raw.contains(&b'\\') {
        return bytes_contain(raw, needle.as_bytes());
    }
    let Some((&first, rest)) = needle.as_bytes().split_first() else {
        return true;
    };
    let mut stream = Decoded::new(raw);
    while let Some(byte) = stream.next() {
        if byte == first {
            // Clone only the cursor, not the string. Candidate matches may
            // overlap and may cross any number of escapes or surrogate pairs.
            let mut check = stream.clone();
            if rest.iter().all(|&wanted| check.next() == Some(wanted)) {
                return true;
            }
        }
    }
    false
}

fn document(line: &[u8]) -> Option<&[u8]> {
    std::str::from_utf8(line).ok()?;
    let mut c = Cursor::new(line);
    c.ws();
    let start = c.pos;
    c.value(0)?;
    let end = c.pos;
    c.ws();
    (c.pos == line.len()).then_some(&line[start..end])
}

fn field<'a>(mut span: &'a [u8], path: &[String]) -> Option<&'a [u8]> {
    for key in path {
        let mut c = Cursor::new(span);
        if !c.eat(b'{') {
            return None;
        }
        c.ws();
        let mut last = None;
        while !c.eat(b'}') {
            let name = c.quoted()?;
            c.ws();
            if !c.eat(b':') {
                return None;
            }
            c.ws();
            let start = c.pos;
            c.value(0)?;
            // Keep the last matching key, including escaped spellings.
            if string_eq(name, key) {
                last = Some(&span[start..c.pos]);
            }
            c.ws();
            if !c.eat(b',') {
                break;
            }
            c.ws();
        }
        span = last?;
    }
    Some(span)
}

fn number(raw: &[u8]) -> Option<Number> {
    if !matches!(raw.first(), Some(b'-' | b'0'..=b'9')) {
        return None;
    }
    Number::from_token(std::str::from_utf8(raw).ok()?)
}

fn integer(value: &Number) -> Option<i128> {
    match *value {
        Number::I64(x) => Some(i128::from(x)),
        Number::U64(x) => Some(i128::from(x)),
        Number::F64(_) => None,
    }
}

fn as_float(value: &Number) -> f64 {
    match *value {
        Number::I64(x) => x as f64,
        Number::U64(x) => x as f64,
        Number::F64(x) => x,
    }
}

// Avoid rounding an integer to f64 before comparison (2^53+1 and u64::MAX
// are common counterexamples). Only the equal truncated value needs a
// fractional comparison. If f is outside i128, the integer cannot equal it.
fn int_float(i: i128, f: f64) -> Option<Ordering> {
    if !f.is_finite() {
        return None;
    }
    match i.cmp(&(f as i128)) {
        Ordering::Equal => (i as f64).partial_cmp(&f),
        order => Some(order),
    }
}

fn compare_numbers(left: &Number, right: &Number) -> Option<Ordering> {
    match (integer(left), integer(right)) {
        (Some(a), Some(b)) => Some(a.cmp(&b)),
        (Some(a), None) => int_float(a, as_float(right)),
        (None, Some(b)) => int_float(b, as_float(left)).map(Ordering::reverse),
        (None, None) => as_float(left).partial_cmp(&as_float(right)),
    }
}

fn eq_op(op: &Op, equal: bool) -> bool {
    matches!((op, equal), (Op::Eq, true) | (Op::Ne, false))
}

fn compare(raw: &[u8], op: &Op, literal: &Literal) -> bool {
    match literal {
        Literal::Null => eq_op(op, raw == b"null"),
        Literal::Bool(value) => match raw {
            b"true" => eq_op(op, *value),
            b"false" => eq_op(op, !value),
            _ => false,
        },
        Literal::String(value) => {
            if raw.first() != Some(&b'"') {
                return false;
            }
            let contents = &raw[1..raw.len() - 1];
            if matches!(op, Op::Contains) {
                string_contains(contents, value)
            } else {
                eq_op(op, string_eq(contents, value))
            }
        }
        Literal::Number(value) => {
            let Some(order) = number(raw).and_then(|n| compare_numbers(&n, value)) else {
                return false;
            };
            match op {
                Op::Eq => order.is_eq(),
                Op::Ne => !order.is_eq(),
                Op::Lt => order.is_lt(),
                Op::Le => order.is_le(),
                Op::Gt => order.is_gt(),
                Op::Ge => order.is_ge(),
                Op::Contains => false,
            }
        }
    }
}

// On a malformed document field predicates have unknown truth values. Only a
// determinate true expression (for example raw-match OR unknown) selects it.
fn truth<'a>(expr: &Expr, line: &[u8], root: &impl Fn() -> Option<&'a [u8]>) -> Option<bool> {
    match expr {
        Expr::Pred(Predicate::Raw(text)) => Some(bytes_contain(line, text.as_bytes())),
        Expr::Pred(Predicate::Exists(path)) => Some(field(root()?, path).is_some()),
        Expr::Pred(Predicate::Compare(path, op, value)) => {
            Some(field(root()?, path).is_some_and(|raw| compare(raw, op, value)))
        }
        Expr::Not(e) => truth(e, line, root).map(|b| !b),
        Expr::And(a, b) => match truth(a, line, root) {
            Some(false) => Some(false),
            Some(true) => truth(b, line, root),
            None => truth(b, line, root).filter(|&v| !v),
        },
        Expr::Or(a, b) => match truth(a, line, root) {
            Some(true) => Some(true),
            Some(false) => truth(b, line, root),
            None => truth(b, line, root).filter(|&v| v),
        },
    }
}

/// Returns selected rows and their optional numeric contribution to stats.
pub fn evaluate(line: &[u8], query: &Query) -> Option<Option<f64>> {
    // Raw predicates can settle an expression without parsing even malformed
    // input. Cache the complete validation on the stack when a field is used.
    let validated = OnceCell::new();
    let root = || *validated.get_or_init(|| document(line));
    let selected = match &query.filter {
        Some(expr) => truth(expr, line, &root),
        None => Some(root().is_some()),
    };
    if selected != Some(true) {
        return None;
    }
    let value = match &query.agg {
        Some(AggSpec::Stats(path)) => root()
            .and_then(|r| field(r, path))
            .and_then(number)
            .map(|n| as_float(&n)),
        _ => None,
    };
    Some(value)
}

#[cfg(test)]
mod allocation_tests {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    struct CountingAllocator;
    thread_local! {
        static ALLOCATIONS: Cell<Option<usize>> = const { Cell::new(None) };
    }
    #[global_allocator]
    static ALLOCATOR: CountingAllocator = CountingAllocator;

    // SAFETY: All allocations/deallocations are forwarded to the same System
    // allocator. Observation uses only a thread-local, constant-initialized Cell.
    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let _ = ALLOCATIONS.try_with(|count| {
                if let Some(n) = count.get() {
                    count.set(Some(n + 1));
                }
            });
            // SAFETY: The caller supplied a valid allocation layout.
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            // SAFETY: The pointer was allocated by System with this layout.
            unsafe {
                System.dealloc(ptr, layout);
            }
        }
    }

    #[test]
    fn raw_short_circuit_does_not_request_a_parsed_document() {
        for (query, expected) in [
            (r#"raw ~= "BAD" or exists(.n)"#, true),
            (r#"raw ~= "OK" and exists(.n)"#, false),
        ] {
            let q = crate::parse(query).unwrap();
            let actual = truth(q.filter.as_ref().unwrap(), b"BAD", &|| {
                panic!("unexpected JSON parse")
            });
            assert_eq!(actual, Some(expected));
        }
    }

    #[test]
    fn nested_projection_and_streaming_surrogates_do_not_allocate_per_record() {
        let query = crate::parse(r#".nested.msg ~= "ab🦀" and .nested.n >= -1 | stats(.nested.n)"#)
            .unwrap();
        let row = br#"{"nested":null,"nest\u0065d":{"msg":"aa\u0061b\ud83e\udd80", "n":-0.03125}}"#;
        ALLOCATIONS.set(Some(0));
        let actual = evaluate(std::hint::black_box(row), std::hint::black_box(&query));
        let allocations = ALLOCATIONS.replace(None);
        assert_eq!(actual, Some(Some(-0.03125)));
        assert_eq!(allocations, Some(0));
    }
}
