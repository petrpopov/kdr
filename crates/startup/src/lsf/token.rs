//! Tokenizer for the profile.lsf brace-DSL. Handles // comments and "quoted strings".
#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Ident(String),
    Str(String),
    Num(i64),
    LBrace,
    RBrace,
    Eq,
    Comma,
    Pipe,
}

pub fn tokenize(src: &str) -> Vec<Token> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        match c {
            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                // line comment
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'{' => {
                out.push(Token::LBrace);
                i += 1;
            }
            b'}' => {
                out.push(Token::RBrace);
                i += 1;
            }
            b'=' => {
                out.push(Token::Eq);
                i += 1;
            }
            b',' => {
                out.push(Token::Comma);
                i += 1;
            }
            b'|' => {
                out.push(Token::Pipe);
                i += 1;
            }
            b'"' => {
                i += 1;
                let start = i;
                while i < b.len() && b[i] != b'"' {
                    i += 1;
                }
                out.push(Token::Str(src[start..i].to_string()));
                i += 1; // closing quote
            }
            _ if c.is_ascii_whitespace() => {
                i += 1;
            }
            _ => {
                let start = i;
                while i < b.len() {
                    let d = b[i];
                    if d.is_ascii_whitespace()
                        || matches!(d, b'{' | b'}' | b'=' | b',' | b'|' | b'"')
                    {
                        break;
                    }
                    if d == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
                        break;
                    }
                    i += 1;
                }
                let word = &src[start..i];
                // negative/positive integers (region coords, rgb like 0x0c9e4)
                if let Some(hex) = word.strip_prefix("0x").or_else(|| word.strip_prefix("0X")) {
                    if let Ok(n) = i64::from_str_radix(hex, 16) {
                        out.push(Token::Num(n));
                        continue;
                    }
                }
                if let Ok(n) = word.parse::<i64>() {
                    out.push(Token::Num(n));
                } else {
                    out.push(Token::Ident(word.to_string()));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_comments_and_reads_kv() {
        let t = tokenize("// hi\n image = images/main.tga");
        assert_eq!(
            t,
            vec![
                Token::Ident("image".into()),
                Token::Eq,
                Token::Ident("images/main.tga".into())
            ]
        );
    }
    #[test]
    fn quoted_string_with_spaces() {
        let t = tokenize(r#"path = "http://www.reality413.ru""#);
        assert_eq!(t[2], Token::Str("http://www.reality413.ru".into()));
    }
    #[test]
    fn numbers_and_hex_and_pipe() {
        let t = tokenize("action = close|execute\n rgb = 0x0c9e4\n n = -12");
        assert!(t.contains(&Token::Ident("close".into())));
        assert!(t.contains(&Token::Pipe));
        assert!(t.contains(&Token::Num(0x0c9e4)));
        assert!(t.contains(&Token::Num(-12)));
    }
}
