//! Минимальный писатель JSON для отчётов прогона (`report.json`, `trace.jsonl`).
//! В workspace нет serde; тащить его ради двух файлов незачем — экран ожиданий тут
//! ровно один: строки без управляющих символов, числа, логические, null.
use std::fmt::Write as _;

/// Экранировать строку по JSON (RFC 8259): кавычки, обратная косая, управляющие символы.
#[must_use]
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", control as u32);
            }
            other => out.push(other),
        }
    }
    out
}

/// Кавычки вокруг экранированной строки.
#[must_use]
pub fn string(text: &str) -> String {
    format!("\"{}\"", escape(text))
}

/// JSON-объект из пар «ключ → уже готовый JSON». Порядок пар сохраняется.
#[must_use]
pub fn object(fields: &[(&str, String)]) -> String {
    let inner: Vec<String> = fields
        .iter()
        .map(|(key, value)| format!("{}: {}", string(key), value))
        .collect();
    format!("{{{}}}", inner.join(", "))
}

/// JSON-массив из готовых элементов.
#[must_use]
pub fn array(items: &[String]) -> String {
    format!("[{}]", items.join(", "))
}

/// Число без дробной части.
#[must_use]
pub fn number(value: i64) -> String {
    value.to_string()
}

/// Число с плавающей точкой; NaN/бесконечность — `null` (JSON их не несёт).
#[must_use]
pub fn float(value: f32) -> String {
    if value.is_finite() {
        format!("{value}")
    } else {
        "null".to_owned()
    }
}

/// Логическое значение.
#[must_use]
pub fn boolean(value: bool) -> String {
    if value { "true" } else { "false" }.to_owned()
}

/// `null`.
#[must_use]
pub fn null() -> String {
    "null".to_owned()
}

/// `Option<T>` через готовый JSON.
#[must_use]
pub fn optional(value: Option<String>) -> String {
    value.unwrap_or_else(null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping() {
        assert_eq!(escape("привет \"мир\""), "привет \\\"мир\\\"");
        assert_eq!(escape("строка\n2"), "строка\\n2");
        assert_eq!(escape("таб\there"), "таб\\there");
    }

    #[test]
    fn object_and_array() {
        let object = object(&[
            ("name", string("menu_start")),
            ("ok", boolean(true)),
            ("steps", array(&[object(&[("n", number(1))])])),
            ("seconds", float(1.5)),
            ("hex", optional(None)),
        ]);
        assert_eq!(
            object,
            "{\"name\": \"menu_start\", \"ok\": true, \"steps\": [{\"n\": 1}], \
             \"seconds\": 1.5, \"hex\": null}"
        );
    }

    #[test]
    fn non_finite_float_is_null() {
        assert_eq!(float(f32::NAN), "null");
        assert_eq!(float(f32::INFINITY), "null");
    }
}
