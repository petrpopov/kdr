//! Путь ключа под текстовым курсором в JSON секции: по нему правая половина вкладки показывает
//! описание. Разбор терпимый — текст может быть недописан, путь берётся по тому, что уже прочитано.

/// Уровень вложенности при разборе: путь контейнера и где в нём курсор разбора.
enum Frame {
    Object {
        path: String,
        key: Option<String>,
        expecting_key: bool,
    },
    Array {
        path: String,
        index: usize,
    },
}

impl Frame {
    fn path(&self) -> &str {
        match self {
            Frame::Object { path, .. } | Frame::Array { path, .. } => path,
        }
    }
}

/// Кусок JSON-указателя: `~` и `/` экранируются по RFC 6901.
fn escape(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

/// Путь значения, которое сейчас читается на верхнем уровне стека (`""` — корень).
fn value_path(stack: &[Frame]) -> String {
    match stack.last() {
        None => String::new(),
        Some(Frame::Object { path, key, .. }) => {
            format!("{path}/{}", escape(key.as_deref().unwrap_or_default()))
        }
        Some(Frame::Array { path, index }) => format!("{path}/{index}"),
    }
}

/// Конец строки JSON, начатой кавычкой в `start` (байт после закрывающей кавычки).
fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    bytes.len()
}

/// Байт, на котором искать: пробелы до конца строки пропускаются вперёд (курсор в отступе — это
/// ключ строки), пустой хвост строки — назад, к последнему знаку.
fn anchor(text: &str, offset: usize) -> usize {
    let bytes = text.as_bytes();
    let offset = offset.min(bytes.len());
    let mut forward = offset;
    while forward < bytes.len() && matches!(bytes[forward], b' ' | b'\t' | b'\r') {
        forward += 1;
    }
    if forward < bytes.len() && bytes[forward] != b'\n' {
        return forward;
    }
    let mut back = offset;
    while back > 0 && bytes[back - 1].is_ascii_whitespace() {
        back -= 1;
    }
    back.saturating_sub(1)
}

/// JSON-указатель ключа или значения под байтом `offset` текста; `None` — текст пуст.
#[must_use]
pub fn pointer_at(text: &str, offset: usize) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    let target = anchor(text, offset);
    let bytes = text.as_bytes();
    let mut stack: Vec<Frame> = Vec::new();
    // Путь последнего прочитанного значения: для запятой после него.
    let mut last_value = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        match bytes[i] {
            b'{' | b'[' => {
                let path = value_path(&stack);
                if target == start {
                    return Some(path);
                }
                stack.push(if bytes[i] == b'{' {
                    Frame::Object {
                        path,
                        key: None,
                        expecting_key: true,
                    }
                } else {
                    Frame::Array { path, index: 0 }
                });
                i += 1;
            }
            b'}' | b']' => {
                let path = stack
                    .pop()
                    .map_or_else(String::new, |frame| frame.path().to_owned());
                if target == start {
                    return Some(path);
                }
                last_value = path;
                i += 1;
            }
            b'"' => {
                let end = string_end(bytes, start);
                let is_key = matches!(
                    stack.last(),
                    Some(Frame::Object {
                        expecting_key: true,
                        ..
                    })
                );
                if is_key {
                    let closed = end > start + 1 && bytes[end - 1] == b'"';
                    let raw = &text[start + 1..if closed { end - 1 } else { end }];
                    let key = serde_json::from_str::<String>(&format!("\"{raw}\""))
                        .unwrap_or_else(|_| raw.to_owned());
                    if let Some(Frame::Object {
                        key: slot,
                        expecting_key,
                        ..
                    }) = stack.last_mut()
                    {
                        *slot = Some(key);
                        *expecting_key = false;
                    }
                    if (start..end).contains(&target) {
                        return Some(value_path(&stack));
                    }
                } else {
                    let path = value_path(&stack);
                    if (start..end).contains(&target) {
                        return Some(path);
                    }
                    last_value = path;
                }
                i = end;
            }
            b':' => {
                if target == start {
                    return Some(value_path(&stack));
                }
                i += 1;
            }
            b',' => {
                if target == start {
                    return Some(last_value);
                }
                match stack.last_mut() {
                    Some(Frame::Object { expecting_key, .. }) => *expecting_key = true,
                    Some(Frame::Array { index, .. }) => *index += 1,
                    None => {}
                }
                i += 1;
            }
            byte if byte.is_ascii_whitespace() => i += 1,
            _ => {
                // Число или слово (true/false/null): до разделителя.
                let mut end = i;
                while end < bytes.len()
                    && !matches!(bytes[end], b',' | b'}' | b']' | b':' | b'"')
                    && !bytes[end].is_ascii_whitespace()
                {
                    end += 1;
                }
                let end = end.max(i + 1);
                let path = value_path(&stack);
                if (start..end).contains(&target) {
                    return Some(path);
                }
                last_value = path;
                i = end;
            }
        }
    }
    Some(value_path(&stack))
}

/// Байт текста по номеру знака (курсор поля ввода считает знаки, не байты).
#[must_use]
pub fn byte_of_char(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(byte, _)| byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "{\n  \"squad\": [\n    {\n      \"name\": \"Лиза\",\n      \"hp\": 40\n    },\n    {\n      \"name\": \"a/b\"\n    }\n  ],\n  \"phase\": 3\n}";

    fn at(needle: &str) -> Option<String> {
        pointer_at(TEXT, TEXT.find(needle).expect(needle))
    }

    #[test]
    fn keys_values_and_indent_resolve_to_the_same_path() {
        assert_eq!(at("\"squad\"").as_deref(), Some("/squad"));
        assert_eq!(at("\"name\"").as_deref(), Some("/squad/0/name"));
        assert_eq!(at("Лиза").as_deref(), Some("/squad/0/name"));
        assert_eq!(at("40").as_deref(), Some("/squad/0/hp"));
        assert_eq!(at("3\n}").as_deref(), Some("/phase"));
        // Курсор в отступе строки — ключ этой строки.
        let indent = TEXT.find("      \"hp\"").unwrap();
        assert_eq!(pointer_at(TEXT, indent).as_deref(), Some("/squad/0/hp"));
    }

    #[test]
    fn second_element_and_brackets() {
        assert_eq!(at("a/b").as_deref(), Some("/squad/1/name"));
        assert_eq!(at("[\n").as_deref(), Some("/squad"));
        assert_eq!(pointer_at(TEXT, 0).as_deref(), Some(""));
        // Хвост строки после запятой — то же значение.
        let comma = TEXT.find("40\n").unwrap() + 2;
        assert_eq!(pointer_at(TEXT, comma).as_deref(), Some("/squad/0/hp"));
    }

    #[test]
    fn unfinished_text_still_gives_a_path() {
        let text = "{\"squad\": [{\"name\": \"Ли";
        assert_eq!(
            pointer_at(text, text.len()).as_deref(),
            Some("/squad/0/name")
        );
        assert_eq!(pointer_at("   ", 1), None);
    }

    #[test]
    fn char_index_maps_to_byte() {
        assert_eq!(byte_of_char("аб", 1), 2);
        assert_eq!(byte_of_char("аб", 9), 4);
    }
}
