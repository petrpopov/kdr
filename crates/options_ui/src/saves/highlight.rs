//! Подсветка JSON: разбивка текста на куски по виду (ключ, строка, число, слово, знак) без egui.
//! Разбивка терпима к ошибкам: недописанный текст тоже делится на куски, окно просто красит что может.

/// Вид куска текста.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Ключ объекта (строка перед двоеточием).
    Key,
    /// Строка-значение.
    Text,
    Number,
    /// `true`, `false`, `null`.
    Word,
    /// `{ } [ ] , :`.
    Punct,
    /// Всё остальное (пробелы, ошибочные знаки).
    Other,
}

/// Куски текста подряд: `(от, до, вид)` в байтах; склейка кусков даёт исходный текст.
#[must_use]
pub fn tokens(text: &str) -> Vec<(usize, usize, Kind)> {
    let bytes = text.as_bytes();
    let mut out: Vec<(usize, usize, Kind)> = Vec::new();
    let mut push = |from: usize, to: usize, kind: Kind| {
        if from < to {
            out.push((from, to, kind));
        }
    };
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' && bytes[i] != b'\n' {
                    i += if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1] != b'\n' {
                        2
                    } else {
                        1
                    };
                }
                if i < bytes.len() && bytes[i] == b'"' {
                    i += 1;
                }
                let mut after = i;
                while after < bytes.len() && matches!(bytes[after], b' ' | b'\t') {
                    after += 1;
                }
                let key = bytes.get(after) == Some(&b':');
                push(start, i, if key { Kind::Key } else { Kind::Text });
            }
            b'{' | b'}' | b'[' | b']' | b',' | b':' => {
                i += 1;
                push(start, i, Kind::Punct);
            }
            b'-' | b'0'..=b'9' => {
                while i < bytes.len()
                    && matches!(bytes[i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    i += 1;
                }
                push(start, i, Kind::Number);
            }
            b'a'..=b'z' | b'A'..=b'Z' => {
                while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let word = &text[start..i];
                let kind = if matches!(word, "true" | "false" | "null") {
                    Kind::Word
                } else {
                    Kind::Other
                };
                push(start, i, kind);
            }
            _ => {
                // Пробелы и прочее: до следующего значимого знака, по границе символа.
                i += 1;
                while i < bytes.len()
                    && !matches!(
                        bytes[i],
                        b'"' | b'{' | b'}' | b'[' | b']' | b',' | b':' | b'-' | b'0'..=b'9'
                    )
                    && !bytes[i].is_ascii_alphabetic()
                {
                    i += 1;
                }
                while !text.is_char_boundary(i) {
                    i += 1;
                }
                push(start, i, Kind::Other);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(&str, Kind)> {
        tokens(text)
            .into_iter()
            .map(|(from, to, kind)| (&text[from..to], kind))
            .filter(|(piece, _)| !piece.trim().is_empty())
            .collect()
    }

    #[test]
    fn keys_values_numbers_and_words_get_their_own_kinds() {
        assert_eq!(
            kinds(r#"{"a": "b", "n": -1.5e2, "t": true, "z": null}"#),
            [
                ("{", Kind::Punct),
                ("\"a\"", Kind::Key),
                (":", Kind::Punct),
                ("\"b\"", Kind::Text),
                (",", Kind::Punct),
                ("\"n\"", Kind::Key),
                (":", Kind::Punct),
                ("-1.5e2", Kind::Number),
                (",", Kind::Punct),
                ("\"t\"", Kind::Key),
                (":", Kind::Punct),
                ("true", Kind::Word),
                (",", Kind::Punct),
                ("\"z\"", Kind::Key),
                (":", Kind::Punct),
                ("null", Kind::Word),
                ("}", Kind::Punct),
            ]
        );
    }

    #[test]
    fn pieces_always_add_up_to_the_text_even_when_it_is_broken() {
        for text in [
            "{\"a\": \"недописано",
            "{ ?? \"ключ\" : 1 }\n  [\u{0}]",
            "Хакер \"x\\\"y\" tru",
            "",
        ] {
            let joined: String = tokens(text)
                .into_iter()
                .map(|(from, to, _)| &text[from..to])
                .collect();
            assert_eq!(joined, text);
        }
    }

    #[test]
    fn an_escaped_quote_does_not_end_a_string() {
        assert_eq!(kinds(r#""a\"b""#), [(r#""a\"b""#, Kind::Text)]);
    }
}
