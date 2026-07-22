//! `mll::io` text-serialization primitives: quoted-string write/read + literal-token verify.
//! Escapes match the original table exactly: `"`,`\`,LF,CR,TAB.
//!
//! Robustness note: the original operates on raw bytes (STL `std::string` / istream), and so
//! do we. `escape`/`unescape` build their output byte-by-byte in a `Vec<u8>` rather than
//! casting individual bytes to `char` — a naive `byte as char` cast would silently mangle
//! multi-byte UTF-8 sequences (e.g. Cyrillic) by reinterpreting each UTF-8 continuation byte
//! as its own Latin-1 codepoint. Since none of the 5 escape targets (`"`, `\`, LF, CR, TAB) can
//! ever appear as a byte within a multi-byte UTF-8 sequence (those bytes are always >= 0x80),
//! non-ASCII bytes always take the pass-through path, so the resulting byte buffer is always
//! valid UTF-8 and `String::from_utf8` cannot fail in practice; `unwrap_or_default()` is kept
//! as a defensive, panic-free fallback anyway.

/// Apply the original's escape table to a raw string.
pub fn escape(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    for &c in s.as_bytes() {
        match c {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            _ => out.push(c),
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Reverse the escape table.
pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            let e = match b[i + 1] {
                b'"' => b'"',
                b'\\' => b'\\',
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                other => other,
            };
            out.push(e);
            i += 2;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Write `s` as a quoted, escaped token: `"` + escape(s) + `"`.
pub fn write_quoted(out: &mut String, s: &str) {
    out.push('"');
    out.push_str(&escape(s));
    out.push('"');
}

/// A minimal forward reader over a byte string (stands in for the STL istream).
pub struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(s: &'a str) -> Self {
        Reader {
            b: s.as_bytes(),
            pos: 0,
        }
    }
    pub fn rest(&self) -> &'a str {
        // `pos` can end up past `len` (e.g. `read_quoted` bumps it by 2 on a trailing, unpaired
        // `\` right at end-of-input); index with `get` instead of a direct range slice so that
        // case returns "" instead of panicking.
        self.b
            .get(self.pos..)
            .map_or("", |s| std::str::from_utf8(s).unwrap_or(""))
    }
    pub fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }
    /// Skip ASCII whitespace (matches the istream `>>` skipws / `_M_skip_whitespace`).
    pub fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }
    /// `_text_manipulator::do_it`: skip ws, then require the literal `lit`.
    pub fn expect_literal(&mut self, lit: &str) -> Result<(), String> {
        self.skip_ws();
        if self.rest().starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("expected literal {lit:?}"))
        }
    }
}

/// `_exact_string_manipulator::load`: skip ws, require `"`, read until an unescaped `"`, unescape.
pub fn read_quoted(r: &mut Reader) -> Result<String, String> {
    r.skip_ws();
    if r.peek() != Some(b'"') {
        return Err("expected opening quote".into());
    }
    r.pos += 1;
    let start = r.pos;
    while let Some(c) = r.peek() {
        if c == b'\\' {
            r.pos += 2; // skip the escaped pair
        } else if c == b'"' {
            let raw = std::str::from_utf8(&r.b[start..r.pos]).unwrap_or("");
            r.pos += 1;
            return Ok(unescape(raw));
        } else {
            r.pos += 1;
        }
    }
    Err("unterminated quoted string".into())
}
