use crate::ast::{AggSpec, Expr, FieldPath, Literal, Number, Op, Predicate, Query, Segment};
use prism_core::PrismError;

type Result<T> = std::result::Result<T, PrismError>;

/// Parse a filter, aggregation, or both. Error columns count Unicode characters.
pub fn parse(text: &str) -> Result<Query> {
    let mut p = Parser {
        text,
        pos: 0,
        atoms: 0,
    };
    p.space();
    if p.rest().is_empty() {
        return Err(p.error("empty query"));
    }
    let direct = ["group_by", "project", "select"].iter().any(|&name| {
        p.rest()
            .strip_prefix(name)
            .is_some_and(|r| r.trim_start().starts_with('('))
    });
    let filter = if direct || p.rest().starts_with('|') {
        None
    } else {
        Some(p.or(0)?)
    };
    let agg = if direct || p.take("|") {
        if p.keyword("count") {
            Some(AggSpec::Count)
        } else if p.keyword("stats") {
            p.expect("(")?;
            let path = p.path()?;
            p.expect(")")?;
            Some(AggSpec::Stats(path))
        } else if p.keyword("group_by") {
            p.expect("(")?;
            let path = p.path()?;
            p.expect(")")?;
            p.expect("|")?;
            if !p.keyword("count") {
                return Err(p.error("expected count"));
            }
            Some(AggSpec::GroupCount(path))
        } else if p.keyword("project") || p.keyword("select") {
            p.expect("(")?;
            let mut paths = Vec::new();
            let mut names = std::collections::BTreeSet::new();
            loop {
                let path = p.path()?;
                let name = match path.last().unwrap() {
                    Segment::Key(k) => k.clone(),
                    Segment::Index(i) => i.to_string(),
                };
                if !names.insert(name) {
                    return Err(p.error("duplicate projection field"));
                }
                paths.push(path);
                if !p.take(",") {
                    break;
                }
            }
            p.expect(")")?;
            Some(AggSpec::Project(paths))
        } else {
            return Err(p.error(
                "expected count, stats(.path), project(.path, ...) or group_by(.path) | count",
            ));
        }
    } else {
        None
    };
    p.space();
    if !p.rest().is_empty() {
        return Err(p.error("unexpected trailing input"));
    }
    Ok(Query { filter, agg })
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
    atoms: usize,
}

fn ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.text[self.pos..]
    }
    fn error(&self, message: &str) -> PrismError {
        self.error_at(self.pos, message)
    }
    fn error_at(&self, pos: usize, message: &str) -> PrismError {
        PrismError::QueryParse {
            column: self.text[..pos].chars().count() + 1,
            message: message.into(),
        }
    }
    fn space(&mut self) {
        self.pos += self
            .rest()
            .as_bytes()
            .iter()
            .take_while(|b| b.is_ascii_whitespace())
            .count();
    }
    fn take(&mut self, token: &str) -> bool {
        self.space();
        if self.rest().starts_with(token) {
            self.pos += token.len();
            true
        } else {
            false
        }
    }
    fn keyword(&mut self, word: &str) -> bool {
        self.space();
        if let Some(after) = self.rest().strip_prefix(word) {
            if !after.bytes().next().is_some_and(ident) {
                self.pos += word.len();
                return true;
            }
        }
        false
    }
    fn expect(&mut self, token: &str) -> Result<()> {
        if self.take(token) {
            Ok(())
        } else {
            Err(self.error(&format!("expected {token}")))
        }
    }
    fn or(&mut self, depth: usize) -> Result<Expr> {
        let mut out = self.and(depth)?;
        while self.keyword("or") || self.take("||") {
            out = Expr::Or(Box::new(out), Box::new(self.and(depth)?));
        }
        Ok(out)
    }
    fn and(&mut self, depth: usize) -> Result<Expr> {
        let mut out = self.atom(depth)?;
        while self.keyword("and") || self.take("&&") {
            out = Expr::And(Box::new(out), Box::new(self.atom(depth)?));
        }
        Ok(out)
    }
    fn atom(&mut self, depth: usize) -> Result<Expr> {
        self.space();
        if depth >= 128 || self.atoms >= 1024 {
            return Err(self.error("query complexity limit exceeded"));
        }
        self.atoms += 1;
        if self.keyword("not") || self.take("!") {
            return Ok(Expr::Not(Box::new(self.atom(depth + 1)?)));
        }
        if self.take("(") {
            let expr = self.or(depth + 1)?;
            self.expect(")")?;
            return Ok(expr);
        }
        let pred = if self.keyword("exists") {
            self.expect("(")?;
            let path = self.path()?;
            self.expect(")")?;
            Predicate::Exists(path)
        } else if self.keyword("raw") {
            self.expect("~=")?;
            Predicate::Raw(self.string()?)
        } else {
            let path = self.path()?;
            let operator_start = self.pos;
            let op = [
                ("==", Op::Eq),
                ("!=", Op::Ne),
                (">=", Op::Ge),
                ("<=", Op::Le),
                (">", Op::Gt),
                ("<", Op::Lt),
                ("~=", Op::Contains),
            ]
            .into_iter()
            .find(|(s, _)| self.take(s))
            .map(|(_, op)| op)
            .ok_or_else(|| self.error("expected comparison operator"))?;
            self.space();
            let lit = if self.rest().starts_with('"') {
                Literal::String(self.string()?)
            } else if self.keyword("true") {
                Literal::Bool(true)
            } else if self.keyword("false") {
                Literal::Bool(false)
            } else if self.keyword("null") {
                Literal::Null
            } else {
                Literal::Number(self.number()?)
            };
            let valid = match lit {
                Literal::String(_) => matches!(op, Op::Eq | Op::Ne | Op::Contains),
                Literal::Number(_) => op != Op::Contains,
                Literal::Null => matches!(op, Op::Eq | Op::Ne),
                Literal::Bool(_) => op == Op::Eq,
            };
            if !valid {
                return Err(
                    self.error_at(operator_start, "operator does not accept this literal type")
                );
            }
            Predicate::Compare(path, op, lit)
        };
        Ok(Expr::Pred(pred))
    }
    fn path(&mut self) -> Result<FieldPath> {
        self.expect(".")?;
        let mut keys = Vec::new();
        loop {
            self.space();
            if self.rest().starts_with('"') {
                keys.push(Segment::Key(self.string()?));
            } else if !(keys.is_empty() && self.rest().starts_with('[')) {
                let n = self.rest().bytes().take_while(|&b| ident(b)).count();
                if n == 0 {
                    return Err(self.error("expected a field name"));
                }
                keys.push(Segment::Key(self.rest()[..n].to_owned()));
                self.pos += n;
            }
            while self.take("[") {
                self.space();
                let start = self.pos;
                self.required_digits()?;
                let index = self.text[start..self.pos]
                    .parse()
                    .map_err(|_| self.error_at(start, "number out of range"))?;
                self.expect("]")?;
                keys.push(Segment::Index(index));
            }
            if !self.take(".") {
                break;
            }
        }
        Ok(keys)
    }
    fn number(&mut self) -> Result<Number> {
        let start = self.pos;
        let bytes = self.text.as_bytes();
        if bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        if bytes.get(self.pos) == Some(&b'0') {
            self.pos += 1;
            if bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                return Err(self.error("leading zero in number"));
            }
        } else {
            self.required_digits()?;
        }
        if bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            self.required_digits()?;
        }
        if matches!(bytes.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(bytes.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            self.required_digits()?;
        }
        let token = &self.text[start..self.pos];
        Number::from_token(token).ok_or_else(|| self.error_at(start, "number out of range"))
    }
    fn digits(&mut self) {
        self.pos += self.rest().bytes().take_while(u8::is_ascii_digit).count();
    }
    fn required_digits(&mut self) -> Result<()> {
        let start = self.pos;
        self.digits();
        if self.pos == start {
            Err(self.error("expected digit"))
        } else {
            Ok(())
        }
    }
    fn hex4(&mut self) -> Result<u32> {
        let mut value = 0;
        for _ in 0..4 {
            let ch = self
                .rest()
                .chars()
                .next()
                .and_then(|c| c.to_digit(16))
                .ok_or_else(|| self.error("expected four hexadecimal digits"))?;
            value = (value << 4) | ch;
            self.pos += 1;
        }
        Ok(value)
    }
    fn string(&mut self) -> Result<String> {
        self.expect("\"")?;
        let mut out = String::new();
        loop {
            let char_start = self.pos;
            let ch = self
                .rest()
                .chars()
                .next()
                .ok_or_else(|| self.error("unterminated string"))?;
            self.pos += ch.len_utf8();
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let escape_start = self.pos;
                    let esc = self
                        .rest()
                        .chars()
                        .next()
                        .ok_or_else(|| self.error("missing escape"))?;
                    self.pos += esc.len_utf8();
                    let decoded = match esc {
                        '"' | '\\' | '/' => esc,
                        'b' => '\x08',
                        'f' => '\x0c',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        'u' => {
                            let mut n = self.hex4()?;
                            if (0xd800..=0xdbff).contains(&n) {
                                if !self.rest().starts_with("\\u") {
                                    return Err(self.error("missing low surrogate"));
                                }
                                let low_start = self.pos;
                                self.pos += 2;
                                let low = self.hex4()?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return Err(self.error_at(low_start, "invalid low surrogate"));
                                }
                                n = 0x10000 + ((n - 0xd800) << 10) + (low - 0xdc00);
                            }
                            char::from_u32(n).ok_or_else(|| {
                                self.error_at(escape_start, "invalid unicode escape")
                            })?
                        }
                        _ => return Err(self.error_at(escape_start, "invalid string escape")),
                    };
                    out.push(decoded);
                }
                '\0'..='\x1f' => {
                    return Err(self.error_at(char_start, "control character in string"))
                }
                _ => out.push(ch),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precedence_and_quoted_keys() {
        let q=parse(r#"not exists(."🚀") or .http."sta\u0074us" >= -1.5e2 && raw ~= "\uD83D\uDE80" | stats(.latency_ms)"#).unwrap();
        assert!(
            matches!(q.filter,Some(Expr::Or(a,b)) if matches!(*a,Expr::Not(_)) && matches!(*b,Expr::And(_,_)))
        );
        assert_eq!(q.agg, Some(AggSpec::Stats(vec!["latency_ms".into()])));
        assert_eq!(parse("| count").unwrap().filter, None);
        assert_eq!(
            parse(r#"raw ~= "\uD83D\uDE80""#).unwrap().filter,
            Some(Expr::Pred(Predicate::Raw("🚀".into())))
        );
    }
    #[test]
    fn syntax_errors_carry_character_columns() {
        for s in [
            "",
            " \t",
            ".x = 1",
            ".x == 01",
            ".x == 1.",
            ".x == 1e9999",
            ".x ~= 0",
            "| stats()",
            ".x == true extra",
            "not",
            r#".x == "\uD800""#,
        ] {
            assert!(parse(s).is_err(), "{s}");
        }
        assert!(matches!(
            parse(r#"."中" = 1"#),
            Err(PrismError::QueryParse { column: 6, .. })
        ));
        for (query, expected) in [
            (r#"."中" == "bad\q""#, 14),
            (".n == 010", 8),
            (".n == 1e999", 7),
            (".n > true", 4),
        ] {
            assert!(
                matches!(parse(query), Err(PrismError::QueryParse { column, .. }) if column == expected),
                "{query}: expected column {expected}"
            );
        }
    }
}
