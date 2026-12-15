//! Single-pass JSON validation and extraction of borrowed field spans.
use crate::ast::{AggSpec, Expr, FieldPath, Literal, Number, Op, Predicate, Query, Segment};
use smallvec::SmallVec;
use std::cmp::Ordering;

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
        let integer_end = self.pos;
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
        if self.pos == integer_end && self.pos - start <= 18 {
            Some(())
        } else {
            number(&self.src[start..self.pos]).map(|_| ())
        }
    }

    fn quoted(&mut self) -> Option<(&'a [u8], bool)> {
        if !self.eat(b'"') {
            return None;
        }
        let start = self.pos;
        let mut escaped = false;
        loop {
            let byte = self.peek()?;
            self.pos += 1;
            match byte {
                b'"' => return Some((&self.src[start..self.pos - 1], escaped)),
                b'\\' => {
                    escaped = true;
                    escape(self.src, &mut self.pos)?;
                }
                0..=31 => return None,
                _ => {}
            }
        }
    }

    #[inline]
    fn value(&mut self, depth: usize) -> Option<()> {
        match self.peek()? {
            b'"' => self.quoted().map(|_| ()),
            b'-' | b'0'..=b'9' => self.numeric(),
            b'{' | b'[' => self.container(depth),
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

    fn container(&mut self, depth: usize) -> Option<()> {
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
    memchr::memmem::find(bytes, needle).is_some()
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

// The trie is shared by all records of a query. Every visited node receives a
// borrowed slice of the validated row, including ancestors of selected fields.
struct Node<'q> {
    edge: Option<&'q Segment>,
    child: Option<usize>,
    next: Option<usize>,
}

#[derive(Default)]
struct Paths<'q> {
    nodes: SmallVec<[Node<'q>; 8]>,
}

pub(crate) type Spans<'a> = SmallVec<[Option<&'a [u8]>; 8]>;

impl<'q> Paths<'q> {
    fn child(&self, parent: usize, mut matches: impl FnMut(&Segment) -> bool) -> Option<usize> {
        let mut id = self.nodes[parent].child;
        while let Some(i) = id {
            if matches(self.nodes[i].edge.unwrap()) {
                return Some(i);
            }
            id = self.nodes[i].next;
        }
        None
    }

    fn insert(&mut self, path: &'q FieldPath) {
        let mut node = 0;
        for edge in path {
            node = if let Some(i) = self.child(node, |e| e == edge) {
                i
            } else {
                let next = self.nodes[node].child;
                let id = self.nodes.len();
                self.nodes.push(Node {
                    edge: Some(edge),
                    child: None,
                    next,
                });
                self.nodes[node].child = Some(id);
                id
            };
        }
    }

    fn expr(&mut self, e: &'q Expr) {
        match e {
            Expr::And(l, r) | Expr::Or(l, r) => {
                self.expr(l);
                self.expr(r);
            }
            Expr::Not(e) => self.expr(e),
            Expr::Pred(Predicate::Compare(p, _, _) | Predicate::Exists(p)) => self.insert(p),
            Expr::Pred(Predicate::Raw(_)) => {}
        }
    }

    fn new(query: &'q Query) -> Self {
        let mut s = Self::default();
        s.nodes.push(Node {
            edge: None,
            child: None,
            next: None,
        });
        if let Some(e) = &query.filter {
            s.expr(e);
        }
        match &query.agg {
            Some(AggSpec::Stats(p) | AggSpec::GroupCount(p)) => s.insert(p),
            Some(AggSpec::Project(paths)) => {
                for p in paths {
                    s.insert(p)
                }
            }
            _ => {}
        }
        s
    }

    fn slot(&self, path: &FieldPath) -> usize {
        path.iter().fold(0, |id, edge| {
            self.child(id, |e| e == edge).expect("registered path")
        })
    }

    fn clear(&self, id: usize, spans: &mut Spans<'_>) {
        // Duplicate object keys replace the entire previous subtree, even if
        // the new value is null or omits a descendant from the previous one.
        if spans[id].take().is_some() {
            let mut child = self.nodes[id].child;
            while let Some(i) = child {
                self.clear(i, spans);
                child = self.nodes[i].next;
            }
        }
    }

    fn capture<'a>(
        &self,
        c: &mut Cursor<'a>,
        depth: usize,
        id: usize,
        spans: &mut Spans<'a>,
    ) -> Option<()> {
        let start = c.pos;
        if spans[id].is_some() {
            self.clear(id, spans);
        }
        if self.nodes[id].child.is_none() || !matches!(c.peek(), Some(b'{' | b'[')) {
            c.value(depth)?;
        } else {
            if depth >= 127 {
                return None;
            }
            let object = c.eat(b'{');
            let closing = if object {
                b'}'
            } else {
                c.pos += 1;
                b']'
            };
            let mut index = 0;
            c.ws();
            if !c.eat(closing) {
                loop {
                    let child = if object {
                        let (key, escaped) = c.quoted()?;
                        c.ws();
                        if !c.eat(b':') {
                            return None;
                        }
                        c.ws();
                        self.child(id, |edge| match edge {
                            Segment::Key(k) if escaped => Decoded::new(key).eq(k.bytes()),
                            Segment::Key(k) => key == k.as_bytes(),
                            Segment::Index(_) => false,
                        })
                    } else {
                        self.child(id, |edge| matches!(edge,Segment::Index(i) if *i==index))
                    };
                    if let Some(i) = child.filter(|&i| self.nodes[i].child.is_some()) {
                        self.capture(c, depth + 1, i, spans)?;
                    } else {
                        // A leaf replaces its previous value directly. Only
                        // nodes with descendants need recursive invalidation.
                        let begin = c.pos;
                        c.value(depth + 1)?;
                        if let Some(i) = child {
                            spans[i] = Some(&c.src[begin..c.pos]);
                        }
                    }
                    index += 1;
                    c.ws();
                    if c.eat(closing) {
                        break;
                    }
                    if !c.eat(b',') {
                        return None;
                    }
                    c.ws();
                }
            }
        }
        spans[id] = Some(&c.src[start..c.pos]);
        Some(())
    }

    fn document<'a>(&self, line: &'a [u8], spans: &mut Spans<'a>) -> Option<()> {
        #[cfg(test)]
        DOCUMENTS.with(|n| n.set(n.get() + 1));
        if !line.is_ascii() {
            std::str::from_utf8(line).ok()?;
        }
        if spans.len() == self.nodes.len() {
            spans.fill(None);
        } else {
            spans.clear();
            spans.resize(self.nodes.len(), None);
        }
        let mut c = Cursor::new(line);
        c.ws();
        self.capture(&mut c, 0, 0, spans)?;
        c.ws();
        (c.pos == line.len()).then_some(())
    }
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
            op.accepts(order)
        }
    }
}

// On a malformed document field predicates have unknown truth values. Only a
// determinate true expression (for example raw-match OR unknown) selects it.
fn truth<'a>(
    expr: &Expr,
    line: &[u8],
    field: &mut impl FnMut(&FieldPath) -> Option<Option<&'a [u8]>>,
) -> Option<bool> {
    match expr {
        Expr::Pred(Predicate::Raw(text)) => Some(bytes_contain(line, text.as_bytes())),
        Expr::Pred(Predicate::Exists(path)) => Some(field(path)?.is_some()),
        Expr::Pred(Predicate::Compare(path, op, value)) => {
            Some(field(path)?.is_some_and(|raw| compare(raw, op, value)))
        }
        Expr::Not(e) => truth(e, line, field).map(|b| !b),
        Expr::And(a, b) => match truth(a, line, field) {
            Some(false) => Some(false),
            Some(true) => truth(b, line, field),
            None => truth(b, line, field).filter(|&v| !v),
        },
        Expr::Or(a, b) => match truth(a, line, field) {
            Some(true) => Some(true),
            Some(false) => truth(b, line, field),
            None => truth(b, line, field).filter(|&v| v),
        },
    }
}

pub(crate) enum Selected<'a> {
    Row,
    Count,
    Number(Option<f64>),
    Group(Option<&'a [u8]>),
    Project { valid: bool },
}

pub(super) struct Projection {
    pub prefix: Vec<u8>,
    pub slot: usize,
}

pub(crate) struct Prepared<'q> {
    pub query: &'q Query,
    pub anchors: Vec<Vec<u8>>,
    paths: Paths<'q>,
    needle: Option<crate::planner::RowNeedle>,
    pub(super) integer: Option<crate::planner::IntegerGuard>,
    pub projection: Vec<Projection>,
}

impl<'q> Prepared<'q> {
    pub fn new(query: &'q Query) -> Self {
        let needle = crate::planner::row_needle(query);
        let paths = Paths::new(query);
        let projection = if let Some(AggSpec::Project(ps)) = &query.agg {
            ps.iter()
                .enumerate()
                .map(|(i, p)| {
                    let mut prefix = vec![if i == 0 { b'{' } else { b',' }];
                    prefix.extend(match p.last().unwrap() {
                        Segment::Key(s) => json_string(s.as_bytes()),
                        Segment::Index(i) => json_string(i.to_string().as_bytes()),
                    });
                    prefix.push(b':');
                    Projection {
                        prefix,
                        slot: paths.slot(p),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        Self {
            query,
            anchors: crate::planner::anchors(query),
            paths,
            needle,
            integer: query
                .filter
                .as_ref()
                .and_then(crate::planner::IntegerGuard::compile),
            projection,
        }
    }

    pub fn select<'a>(&self, line: &'a [u8], scratch: &mut Spans<'a>) -> Option<Selected<'a>> {
        if self
            .needle
            .as_ref()
            .is_some_and(|needle| !needle.admits(line))
        {
            return None;
        }
        if matches!(self.query.filter, Some(Expr::Pred(Predicate::Raw(_)))) {
            // A nonempty raw predicate is exactly the verbatim row needle.
            // The empty one admits every record, including malformed JSON.
            match self.query.agg {
                None => return Some(Selected::Row),
                Some(AggSpec::Count) => return Some(Selected::Count),
                _ => {}
            }
        }
        select(line, self.query, &self.paths, scratch)
    }
}

fn select<'a>(
    line: &'a [u8],
    query: &Query,
    paths: &Paths<'_>,
    scratch: &mut Spans<'a>,
) -> Option<Selected<'a>> {
    // Raw predicates can settle a malformed line without ever asking for a field.
    // A scratch buffer belongs to its tile worker, so wide plans reuse capacity.
    let mut valid = if query.filter.is_none() {
        Some(paths.document(line, scratch).is_some())
    } else {
        None
    };
    let no_filter = valid;
    let mut field = |path: &FieldPath| {
        if *valid.get_or_insert_with(|| paths.document(line, scratch).is_some()) {
            Some(scratch[paths.slot(path)])
        } else {
            None
        }
    };
    let selected = if let Some(expr) = &query.filter {
        truth(expr, line, &mut field)
    } else {
        no_filter
    };
    if selected != Some(true) {
        return None;
    }
    Some(match &query.agg {
        None => Selected::Row,
        Some(AggSpec::Count) => Selected::Count,
        Some(AggSpec::Stats(p)) => {
            Selected::Number(field(p).flatten().and_then(number).map(|n| as_float(&n)))
        }
        Some(AggSpec::GroupCount(p)) => Selected::Group(field(p).flatten()),
        Some(AggSpec::Project(_)) => Selected::Project {
            // Raw matches on malformed input still project all-null columns.
            // Do not let any partially captured (or previous) row escape.
            valid: valid.unwrap_or_else(|| paths.document(line, scratch).is_some()),
        },
    })
}

/// Evaluate a single record. The executor prepares the shared field trie once;
/// small standalone queries use the same traversal with inline trie storage.
pub fn evaluate(line: &[u8], query: &Query) -> Option<Option<f64>> {
    match select(line, query, &Paths::new(query), &mut Spans::new())? {
        Selected::Number(n) => Some(n),
        _ => Some(None),
    }
}

fn json_string(bytes: &[u8]) -> Vec<u8> {
    let mut result = Vec::with_capacity(bytes.len() + 2);
    result.push(b'"');
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for &b in bytes {
        match b {
            b'"' | b'\\' => {
                result.push(b'\\');
                result.push(b);
            }
            0..=31 => result.extend_from_slice(&[
                b'\\',
                b'u',
                b'0',
                b'0',
                HEX[usize::from(b >> 4)],
                HEX[usize::from(b & 15)],
            ]),
            _ => result.push(b),
        }
    }
    result.push(b'"');
    result
}

/// Canonical JSON spelling for a scalar group. Missing or composite keys
/// join the null group. Unescaped strings borrow their original spelling.
pub(crate) fn group_key(raw: Option<&[u8]>) -> std::borrow::Cow<'_, [u8]> {
    use std::borrow::Cow;
    let raw = raw.unwrap_or(b"null");
    match raw[0] {
        b'"' if raw.contains(&b'\\') => Cow::Owned(json_string(
            &Decoded::new(&raw[1..raw.len() - 1]).collect::<Vec<_>>(),
        )),
        b'{' | b'[' => Cow::Borrowed(b"null"),
        b'-' | b'0'..=b'9' => {
            match number(raw).expect("validated number") {
                Number::I64(_) | Number::U64(_) => Cow::Borrowed(raw),
                Number::F64(n) => {
                    // Render exactly integral floats (including -0.0) as
                    // integers so that 1, 1.0 and 1e0 share the same group.
                    let text =
                        if n.fract() == 0.0 && n >= i128::MIN as f64 && n < -(i128::MIN as f64) {
                            (n as i128).to_string()
                        } else {
                            n.to_string()
                        };
                    Cow::Owned(text.into_bytes())
                }
            }
        }
        _ => Cow::Borrowed(raw),
    }
}
#[cfg(test)]
thread_local! { pub(super) static DOCUMENTS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }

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
    fn row_anchor_skips_unrelated_json_and_fields_share_one_validating_parse() {
        let query =
            crate::parse(r#".status >= 500 and .service == "auth" | stats(.events[0].n)"#).unwrap();
        let plan = Prepared::new(&query);
        DOCUMENTS.set(0);
        assert!(plan
            .select(br#"{"status":504,"service":"other"}"#, &mut Spans::new())
            .is_none());
        assert_eq!(DOCUMENTS.get(), 0);
        let row = br#"{"status":504,"service":"a\u0075th","events":[{"n":3}],"ignored":[{}]}"#;
        assert!(matches!(
            plan.select(row, &mut Spans::new()),
            Some(Selected::Number(Some(3.0)))
        ));
        assert_eq!(DOCUMENTS.get(), 1);
        let malformed = br#"{"status":504,"service":"auth","events":[{"n":3}],"bad":[,]}"#;
        assert!(plan.select(malformed, &mut Spans::new()).is_none());
        assert_eq!(DOCUMENTS.get(), 2);
    }

    #[test]
    fn raw_row_needles_on_escaped_rows_follow_boolean_requirements() {
        let row = br#"{"k":"a\u0075th"}"#;
        for (expr, matched, parses) in [
            (r#"exists(.k) and raw ~= "auth""#, false, 0),
            (r#".k ~= "auth" and raw ~= "auth""#, false, 0),
            (r#".k ~= "auth" or raw ~= "auth""#, true, 1),
            (r#"raw ~= "auth" or .k ~= "auth""#, true, 1),
            (
                r#"raw ~= "auth" or (exists(.k) and raw ~= "auth")"#,
                false,
                0,
            ),
            (r#"not (raw ~= "auth") and exists(.k)"#, true, 1),
        ] {
            let query = crate::parse(expr).unwrap();
            let plan = Prepared::new(&query);
            DOCUMENTS.set(0);
            assert_eq!(
                plan.select(row, &mut Spans::new()).is_some(),
                matched,
                "{expr}"
            );
            assert_eq!(DOCUMENTS.get(), parses, "{expr}");
        }
    }

    #[test]
    fn raw_short_circuit_does_not_request_a_parsed_document() {
        for (query, expected) in [
            (r#"raw ~= "BAD" or exists(.n)"#, true),
            (r#"raw ~= "OK" and exists(.n)"#, false),
        ] {
            let q = crate::parse(query).unwrap();
            let actual = truth(q.filter.as_ref().unwrap(), b"BAD", &mut |_| {
                panic!("unexpected JSON parse")
            });
            assert_eq!(actual, Some(expected));
        }
    }

    #[test]
    fn wide_compiled_plans_reuse_field_storage_across_records() {
        let predicates = (0..20)
            .map(|i| format!("exists(.field{i})"))
            .collect::<Vec<_>>()
            .join(" or ");
        let query = crate::parse(&predicates).unwrap();
        let plan = Prepared::new(&query);
        let row = br#"{"field19":true}"#;
        let mut scratch = Spans::new();
        assert!(plan.select(row, &mut scratch).is_some());
        ALLOCATIONS.set(Some(0));
        let hit = plan
            .select(std::hint::black_box(row), &mut scratch)
            .is_some();
        let count = ALLOCATIONS.replace(None);
        assert!(hit);
        assert_eq!(count, Some(0));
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
