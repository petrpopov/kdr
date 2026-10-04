//! Tokenizer for `.seng`. Whitespace-insensitive, CRLF-tolerant, `//` line
//! comments; bytes >= 0x80 (CP1251) are accepted as identifier characters.

use super::ParseError;

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Ident(String),
    Number(f64),
    Str(String),
    LBrace,
    RBrace,
    Semi,
}

/// Tokenize the whole source; each token carries its 1-based line.
pub fn tokenize(src: &str) -> Result<Vec<(Token, u32)>, ParseError> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut line: u32 = 1;
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b' ' | b'\t' | b'\r' => i += 1,
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'{' => {
                out.push((Token::LBrace, line));
                i += 1;
            }
            b'}' => {
                out.push((Token::RBrace, line));
                i += 1;
            }
            b';' => {
                out.push((Token::Semi, line));
                i += 1;
            }
            b'"' => {
                i += 1;
                let start = i;
                while i < b.len() && b[i] != b'"' && b[i] != b'\n' {
                    i += 1;
                }
                if i >= b.len() || b[i] != b'"' {
                    return Err(ParseError::new(line, "unterminated string"));
                }
                let s = String::from_utf8_lossy(&b[start..i]).into_owned();
                out.push((Token::Str(s), line));
                i += 1;
            }
            c if c == b'-' || c.is_ascii_digit() => {
                let start = i;
                i += 1;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                let s = std::str::from_utf8(&b[start..i]).expect("ASCII digits are valid UTF-8");
                let n: f64 = s
                    .parse()
                    .map_err(|_| ParseError::new(line, format!("bad number `{s}`")))?;
                out.push((Token::Number(n), line));
            }
            c if c.is_ascii_alphabetic() || c == b'_' || c >= 0x80 => {
                let start = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] >= 0x80)
                {
                    i += 1;
                }
                let s = String::from_utf8_lossy(&b[start..i]).into_owned();
                out.push((Token::Ident(s), line));
            }
            other => {
                return Err(ParseError::new(
                    line,
                    format!("unexpected byte 0x{other:02x}"),
                ))
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> Vec<Token> {
        tokenize(src).unwrap().into_iter().map(|(t, _)| t).collect()
    }

    #[test]
    fn basic_block_tokens() {
        assert_eq!(
            toks("effect bullet { file \"a/b.wav\"; }"),
            vec![
                Token::Ident("effect".into()),
                Token::Ident("bullet".into()),
                Token::LBrace,
                Token::Ident("file".into()),
                Token::Str("a/b.wav".into()),
                Token::Semi,
                Token::RBrace,
            ]
        );
    }

    #[test]
    fn numbers_including_negative_and_int() {
        assert_eq!(
            toks("distance 20.0 100.0; repeat 0; volume -3.5;"),
            vec![
                Token::Ident("distance".into()),
                Token::Number(20.0),
                Token::Number(100.0),
                Token::Semi,
                Token::Ident("repeat".into()),
                Token::Number(0.0),
                Token::Semi,
                Token::Ident("volume".into()),
                Token::Number(-3.5),
                Token::Semi,
            ]
        );
    }

    #[test]
    fn comments_crlf_tabs_and_banners() {
        let src = "//**** banner ****\r\n\teffect x // trailing\r\n{\r\n}\r\n";
        assert_eq!(
            toks(src),
            vec![
                Token::Ident("effect".into()),
                Token::Ident("x".into()),
                Token::LBrace,
                Token::RBrace,
            ]
        );
    }

    #[test]
    fn line_numbers_are_tracked() {
        let t = tokenize("effect a\n{\n}\n").unwrap();
        assert_eq!(t[0].1, 1);
        assert_eq!(t[2].1, 2);
        assert_eq!(t[3].1, 3);
    }

    #[test]
    fn unterminated_string_is_an_error() {
        let e = tokenize("file \"oops;\n").unwrap_err();
        assert_eq!(e.line, 1);
    }

    #[test]
    fn cp1251_bytes_allowed_in_idents() {
        // 0xC0.. bytes (CP1251 letters) must lex as one ident, not error.
        let src_bytes: Vec<u8> = b"effect \xC0\xC1 {}".to_vec();
        let src = String::from_utf8_lossy(&src_bytes).into_owned();
        let t = toks(&src);
        assert_eq!(t.len(), 4);
        assert!(matches!(&t[1], Token::Ident(_)));
    }
}
