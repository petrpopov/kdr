//! `mll::io` text-serialization primitives: quoted-string write/read + literal-token verify,
//! plus the CP1251 decoding every shipped text file needs.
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

/// Decode CP1251 bytes to a `String` (Windows-1251 → Unicode).
///
/// The original never converts anything: it runs on a Russian-locale Windows where CP1251 *is*
/// the byte encoding of `char`. Every shipped script, table and locale file is therefore CP1251,
/// and a port that wants `str` has to decode explicitly. The mapping is total — all 256 byte
/// values have a codepoint — so this cannot fail.
#[must_use]
pub fn decode_cp1251(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| CP1251[b as usize]).collect()
}

/// The inverse of [`decode_cp1251`], one character at a time: the CP1251 byte that would decode
/// to `c`, or `None` for a codepoint the encoding cannot represent.
///
/// Needed because the engine's own indices are BYTES, not codepoints — a bitmap font's glyph
/// table has exactly 256 entries and is addressed by the CP1251 byte
/// (`crate::…`/`kdgame::model::font`). Decoding to `String` and never being able to get back is
/// what would force a caller to keep raw bytes around instead.
///
/// Linear over 256 entries: the table has no useful ordering above `0x7F`, and every call site so
/// far walks a handful of characters per frame at most.
#[must_use]
pub fn encode_cp1251(c: char) -> Option<u8> {
    if (c as u32) < 0x80 {
        return Some(c as u8);
    }
    CP1251
        .iter()
        .position(|&candidate| candidate == c)
        .map(|index| index as u8)
}

// 0x00..0x7F identity; 0x80..0xFF Windows-1251.
const CP1251: [char; 256] = build_cp1251();
const fn build_cp1251() -> [char; 256] {
    let mut table = ['\u{0}'; 256];
    let mut i = 0;
    while i < 128 {
        table[i] = i as u8 as char;
        i += 1;
    }
    #[rustfmt::skip]
    let high: [char; 128] = [
        // 0x80
        '\u{0402}', '\u{0403}', '\u{201A}', '\u{0453}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
        '\u{20AC}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040A}', '\u{040C}', '\u{040B}', '\u{040F}',
        // 0x90
        '\u{0452}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
        '\u{0098}', '\u{2122}', '\u{0459}', '\u{203A}', '\u{045A}', '\u{045C}', '\u{045B}', '\u{045F}',
        // 0xA0
        '\u{00A0}', '\u{040E}', '\u{045E}', '\u{0408}', '\u{00A4}', '\u{0490}', '\u{00A6}', '\u{00A7}',
        '\u{0401}', '\u{00A9}', '\u{0404}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{0407}',
        // 0xB0
        '\u{00B0}', '\u{00B1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
        '\u{0451}', '\u{2116}', '\u{0454}', '\u{00BB}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
        // 0xC0  А..П
        '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}', '\u{0416}', '\u{0417}',
        '\u{0418}', '\u{0419}', '\u{041A}', '\u{041B}', '\u{041C}', '\u{041D}', '\u{041E}', '\u{041F}',
        // 0xD0  Р..Я
        '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}',
        '\u{0428}', '\u{0429}', '\u{042A}', '\u{042B}', '\u{042C}', '\u{042D}', '\u{042E}', '\u{042F}',
        // 0xE0  а..п
        '\u{0430}', '\u{0431}', '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}',
        '\u{0438}', '\u{0439}', '\u{043A}', '\u{043B}', '\u{043C}', '\u{043D}', '\u{043E}', '\u{043F}',
        // 0xF0  р..я
        '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}', '\u{0447}',
        '\u{0448}', '\u{0449}', '\u{044A}', '\u{044B}', '\u{044C}', '\u{044D}', '\u{044E}', '\u{044F}',
    ];
    let mut j = 0;
    while j < 128 {
        table[128 + j] = high[j];
        j += 1;
    }
    table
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cp1251_ascii_is_identity() {
        assert_eq!(decode_cp1251(b"sys_name\tweapon"), "sys_name\tweapon");
    }

    #[test]
    fn cp1251_decodes_cyrillic() {
        // 0xCF → 'П', 0xA8 → 'Ё', 0xB8 → 'ё', 0xC0/0xFF → 'А'/'я'.
        assert_eq!(decode_cp1251(&[0xCF]), "П");
        assert_eq!(decode_cp1251(&[0xA8]), "Ё");
        assert_eq!(decode_cp1251(&[0xB8]), "ё");
        assert_eq!(decode_cp1251(&[0xC0, 0xFF]), "Ая");
    }

    #[test]
    fn cp1251_decodes_the_number_sign_and_nbsp_the_tables_use() {
        assert_eq!(decode_cp1251(&[0xB9]), "№");
        assert_eq!(decode_cp1251(&[0xA0]), "\u{00A0}");
    }
}
