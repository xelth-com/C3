//! A strict JSON reader (RFC 8259) for the two JSON texts this layer reads - the request
//! envelope (hub side) and a `200` answer (client side) - and a string writer for the answers
//! the hub builds. No `serde`: the council's decision 2 (F17-5).
//!
//! What "JSON" means here, and where the text decides it:
//! - The text must be UTF-8 (RFC 8259, 8.1); anything else is not JSON.
//! - Insignificant white space is RFC 8259's four bytes: space, tab, line feed, carriage
//!   return. The wider White_Space set of (E11) is the set of the canonical text's trimming
//!   (section 8), not JSON's: U+0085 or U+00A0 between tokens makes the text not JSON.
//! - A byte-order mark is not white space ((E11): "A byte-order mark is not white space; only
//!   the first line of a key file drops one"): a text that starts with U+FEFF is not JSON here.
//! - Strings: every escape of RFC 8259; a raw control character (below U+0020) is refused.
//!   Ruling R1: a `\u` escape of a lone surrogate (`\ud800`) gives no character, so the string
//!   has no decoded value and the text is not the object asked for - a `400` at the envelope,
//!   an answer not confirmed; the same in a member name.
//! - Member names are compared after decoding ((E11)).
//!
//! The reader is iterative (an explicit stack) so no input can exhaust the call stack, and it
//! never indexes past the input: every function is total.

/// Why a byte string is not the JSON this reader accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JsonError {
    /// The bytes are not UTF-8.
    NotUtf8,
    /// The text does not follow the JSON grammar at this byte offset.
    Syntax(usize),
    /// A string holds a raw control character at this byte offset.
    ControlCharacter(usize),
    /// A string holds a bad escape at this byte offset (unknown letter, bad `\u`, a lone
    /// surrogate).
    BadEscape(usize),
    /// The top-level value is not an object.
    NotAnObject,
}

/// A top-level member's value, as far as this layer reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    /// A string, decoded.
    Str(String),
    /// A number, as its raw (grammar-checked) text.
    Num(String),
    True,
    False,
    Null,
    /// An object or an array; checked for grammar and skipped.
    Composite,
}

/// Reads a JSON text whose top-level value is an object; answers its members in text order,
/// names decoded. Repeated names are kept (the caller decides what a repeat means).
pub(crate) fn object_members(input: &[u8]) -> Result<Vec<(String, Value)>, JsonError> {
    if std::str::from_utf8(input).is_err() {
        return Err(JsonError::NotUtf8);
    }
    let mut r = Reader { s: input, i: 0 };
    r.ws();
    match r.peek() {
        Some(b'{') => r.i += 1,
        Some(_) => {
            // Any other value: still a grammar check, so "not an object" is only said of JSON.
            r.skip_value()?;
            r.ws();
            if r.i != r.s.len() {
                return Err(JsonError::Syntax(r.i));
            }
            return Err(JsonError::NotAnObject);
        }
        None => return Err(JsonError::Syntax(r.i)),
    }
    let mut members = Vec::new();
    r.ws();
    if r.peek() == Some(b'}') {
        r.i += 1;
    } else {
        loop {
            r.ws();
            let name = r.string()?;
            r.ws();
            r.expect(b':')?;
            r.ws();
            let value = match r.peek() {
                Some(b'"') => Value::Str(r.string()?),
                Some(b'{') | Some(b'[') => {
                    r.skip_value()?;
                    Value::Composite
                }
                Some(b't') => {
                    r.literal(b"true")?;
                    Value::True
                }
                Some(b'f') => {
                    r.literal(b"false")?;
                    Value::False
                }
                Some(b'n') => {
                    r.literal(b"null")?;
                    Value::Null
                }
                Some(b'-') | Some(b'0'..=b'9') => {
                    let start = r.i;
                    r.number()?;
                    let raw = r.s.get(start..r.i).ok_or(JsonError::Syntax(start))?;
                    Value::Num(String::from_utf8_lossy(raw).into_owned())
                }
                _ => return Err(JsonError::Syntax(r.i)),
            };
            members.push((name, value));
            r.ws();
            match r.peek() {
                Some(b',') => r.i += 1,
                Some(b'}') => {
                    r.i += 1;
                    break;
                }
                _ => return Err(JsonError::Syntax(r.i)),
            }
        }
    }
    r.ws();
    if r.i != r.s.len() {
        return Err(JsonError::Syntax(r.i));
    }
    Ok(members)
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn ws(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.peek() {
            self.i += 1;
        }
    }

    fn expect(&mut self, c: u8) -> Result<(), JsonError> {
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(JsonError::Syntax(self.i))
        }
    }

    fn literal(&mut self, word: &[u8]) -> Result<(), JsonError> {
        let end = self.i.saturating_add(word.len());
        if self.s.get(self.i..end) == Some(word) {
            self.i = end;
            Ok(())
        } else {
            Err(JsonError::Syntax(self.i))
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.i;
        while let Some(b'0'..=b'9') = self.peek() {
            self.i += 1;
        }
        self.i - start
    }

    /// `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`
    fn number(&mut self) -> Result<(), JsonError> {
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        match self.peek() {
            Some(b'0') => self.i += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return Err(JsonError::Syntax(self.i)),
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            if self.digits() == 0 {
                return Err(JsonError::Syntax(self.i));
            }
        }
        if let Some(b'e' | b'E') = self.peek() {
            self.i += 1;
            if let Some(b'+' | b'-') = self.peek() {
                self.i += 1;
            }
            if self.digits() == 0 {
                return Err(JsonError::Syntax(self.i));
            }
        }
        Ok(())
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let at = self.i;
        let mut v: u32 = 0;
        for _ in 0..4 {
            let d = match self.peek() {
                Some(c @ b'0'..=b'9') => c - b'0',
                Some(c @ b'a'..=b'f') => c - b'a' + 10,
                Some(c @ b'A'..=b'F') => c - b'A' + 10,
                _ => return Err(JsonError::BadEscape(at)),
            };
            v = (v << 4) | u32::from(d);
            self.i += 1;
        }
        Ok(v)
    }

    /// A string at the cursor (which must be at `"`), decoded.
    fn string(&mut self) -> Result<String, JsonError> {
        self.expect(b'"')?;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let at = self.i;
            let c = self.peek().ok_or(JsonError::Syntax(at))?;
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = self.peek().ok_or(JsonError::BadEscape(at))?;
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let hi = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&hi) {
                                // A high surrogate must be followed by `\u` and a low one.
                                if self.peek() != Some(b'\\') {
                                    return Err(JsonError::BadEscape(at));
                                }
                                self.i += 1;
                                if self.peek() != Some(b'u') {
                                    return Err(JsonError::BadEscape(at));
                                }
                                self.i += 1;
                                let lo = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return Err(JsonError::BadEscape(at));
                                }
                                0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                            } else if (0xDC00..0xE000).contains(&hi) {
                                return Err(JsonError::BadEscape(at));
                            } else {
                                hi
                            };
                            char::from_u32(code).ok_or(JsonError::BadEscape(at))?
                        }
                        _ => return Err(JsonError::BadEscape(at)),
                    };
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                }
                0x00..=0x1f => return Err(JsonError::ControlCharacter(at)),
                _ => out.push(c),
            }
        }
        // The input was checked as UTF-8 and every escape adds a whole scalar value.
        String::from_utf8(out).map_err(|_| JsonError::NotUtf8)
    }

    /// Checks and skips one value of any kind, without recursion.
    fn skip_value(&mut self) -> Result<(), JsonError> {
        // The open containers: `b'{'` or `b'['`.
        let mut stack: Vec<u8> = Vec::new();
        loop {
            // A value starts here.
            self.ws();
            match self.peek() {
                Some(b'{') => {
                    self.i += 1;
                    self.ws();
                    if self.peek() == Some(b'}') {
                        self.i += 1;
                    } else {
                        stack.push(b'{');
                        self.string()?;
                        self.ws();
                        self.expect(b':')?;
                        continue;
                    }
                }
                Some(b'[') => {
                    self.i += 1;
                    self.ws();
                    if self.peek() == Some(b']') {
                        self.i += 1;
                    } else {
                        stack.push(b'[');
                        continue;
                    }
                }
                Some(b'"') => {
                    self.string()?;
                }
                Some(b't') => self.literal(b"true")?,
                Some(b'f') => self.literal(b"false")?,
                Some(b'n') => self.literal(b"null")?,
                Some(b'-' | b'0'..=b'9') => self.number()?,
                _ => return Err(JsonError::Syntax(self.i)),
            }
            // A value ended: close containers until one needs another element.
            loop {
                let Some(&open) = stack.last() else {
                    return Ok(());
                };
                self.ws();
                match (open, self.peek()) {
                    (_, Some(b',')) => {
                        self.i += 1;
                        if open == b'{' {
                            self.ws();
                            self.string()?;
                            self.ws();
                            self.expect(b':')?;
                        }
                        break;
                    }
                    (b'[', Some(b']')) | (b'{', Some(b'}')) => {
                        self.i += 1;
                        stack.pop();
                    }
                    _ => return Err(JsonError::Syntax(self.i)),
                }
            }
        }
    }
}

/// Writes `text` as a JSON string: `"` and `\` escaped, control characters as `\u00XX`,
/// everything else as it is.
pub(crate) fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => {
                out.push_str("\\u00");
                let v = u32::from(c);
                let hex = crate::hex::encode(&[u8::try_from(v).unwrap_or(0)]);
                out.push_str(&hex);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(input: &str) -> Vec<String> {
        object_members(input.as_bytes())
            .unwrap()
            .into_iter()
            .map(|(n, _)| n)
            .collect()
    }

    #[test]
    fn reads_members_in_any_spelling() {
        assert_eq!(
            names(" {\"a\" : 1 , \"k\\u0065y\":\"x\", \"z\":[1,{\"q\":[]}]}\r\n"),
            ["a", "key", "z"]
        );
        let m = object_members(br#"{"s":"\"\\\/\b\f\n\r\t\u00e9\ud83d\ude00"}"#).unwrap();
        assert_eq!(
            m[0].1,
            Value::Str("\"\\/\u{8}\u{c}\n\r\t\u{e9}\u{1F600}".into())
        );
        assert_eq!(object_members(b"{}").unwrap(), vec![]);
    }

    #[test]
    fn refuses_what_is_not_json() {
        for bad in [
            &b""[..],
            b"{",
            b"{\"a\":1,}",
            b"{\"a\" 1}",
            b"{'a':1}",
            b"{\"a\":01}",
            b"{\"a\":1.}",
            b"{\"a\":-}",
            b"{\"a\":1e}",
            b"{\"a\":tru}",
            b"{\"a\":\"\\x\"}",
            b"{\"a\":\"\\ud800\"}",
            b"{\"a\":\"\\udc00\"}",
            b"{\"a\":\"\\ud800\\u0041\"}",
            b"{\"a\":\"\x01\"}",
            b"{\"a\":[1,]}",
            b"{\"a\":[1 2]}",
            b"{\"a\":{\"b\"}}",
            b"{\"a\":1}x",
            b"{\"a\":1}{}",
            b"\xef\xbb\xbf{}",
            b"{\xc2\x85\"a\":1}",
            b"{\xc2\xa0\"a\":1}",
            b"{\"a\":\"\xff\"}",
            b"[1]",
            b"\"s\"",
        ] {
            assert!(
                object_members(bad).is_err(),
                "{:?}",
                String::from_utf8_lossy(bad)
            );
        }
        assert_eq!(object_members(b"[1]"), Err(JsonError::NotAnObject));
    }

    #[test]
    fn deep_nesting_does_not_exhaust_the_stack() {
        let mut s = String::from("{\"a\":");
        s.push_str(&"[".repeat(200_000));
        s.push_str(&"]".repeat(200_000));
        s.push('}');
        assert_eq!(names(&s), ["a"]);
        let mut bad = String::from("{\"a\":");
        bad.push_str(&"[".repeat(200_000));
        bad.push('}');
        assert!(object_members(bad.as_bytes()).is_err());
    }

    #[test]
    fn writes_strings_that_read_back() {
        let text = "a\"b\\c\u{1}\n\u{1f}\u{e9}/";
        let mut out = String::from("{\"x\":");
        write_string(&mut out, text);
        out.push('}');
        assert_eq!(
            object_members(out.as_bytes()).unwrap()[0].1,
            Value::Str(text.into())
        );
    }
}
