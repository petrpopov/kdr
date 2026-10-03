//! Логическая трасса прогресса, общая для загрузчика и его оракула по оригинальному бинарнику.
//!
//! Трасса намеренно описывает коллбэки прогресса ОРИГИНАЛЬНОГО загрузчика, а не внутренние шаги реализации порта. Отложенные секции всё равно эмитят свои коллбэки, чтобы позднейшая рантайм-реализация не могла случайно стереть границу совместимости.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

/// Ключи прогресса, которые эмитит `kdgame.exe:sub_41EF70`, в порядке вызовов.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const LEVEL_LOAD_STAGES: [&str; 8] = [
    "ld_loadlevel",
    "ld_loadlevelgeom",
    "ld_loadlevelpass",
    "ld_loadlevelobj",
    "ld_loadlevellght",
    "ld_loadleveleff",
    "ld_loadlevelsound",
    "ld_loadlevelend",
];

/// Проверенная трасса прогресса одного уровня.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LevelTrace {
    level: Option<String>,
    stages: Vec<String>,
    seen_stages: BTreeSet<String>,
    leave_ok: Option<bool>,
}

/// Неверное или контекстно невозможное событие трассы.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelTraceError {
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    Io(String),
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    MalformedJson {
        line: usize,
        message: String,
    },
    EmptyLevel,
    NestedLevel {
        level: String,
    },
    StageOutsideLevel {
        stage: String,
    },
    DuplicateStage {
        stage: String,
    },
    LeaveOutsideLevel,
    DuplicateLeave,
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    MissingLeave,
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    UnexpectedEvent {
        line: usize,
        event: String,
    },
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    MissingField {
        line: usize,
        field: &'static str,
    },
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    InvalidField {
        line: usize,
        field: &'static str,
    },
}

impl fmt::Display for LevelTraceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "cannot read trace: {error}"),
            Self::MalformedJson { line, message } => {
                write!(formatter, "JSONL line {line} is malformed: {message}")
            }
            Self::EmptyLevel => write!(formatter, "level_enter requires a non-empty level"),
            Self::NestedLevel { level } => write!(formatter, "level_enter {level:?} is nested"),
            Self::StageOutsideLevel { stage } => {
                write!(formatter, "stage {stage:?} is outside a level")
            }
            Self::DuplicateStage { stage } => write!(formatter, "stage {stage:?} is duplicated"),
            Self::LeaveOutsideLevel => write!(formatter, "level_leave is outside a level"),
            Self::DuplicateLeave => write!(formatter, "level_leave is duplicated"),
            Self::MissingLeave => write!(formatter, "trace ended before level_leave"),
            Self::UnexpectedEvent { line, event } => {
                write!(
                    formatter,
                    "JSONL line {line} has unexpected event {event:?}"
                )
            }
            Self::MissingField { line, field } => {
                write!(formatter, "JSONL line {line} lacks {field:?}")
            }
            Self::InvalidField { line, field } => {
                write!(formatter, "JSONL line {line} has invalid {field:?}")
            }
        }
    }
}

impl std::error::Error for LevelTraceError {}

impl LevelTrace {
    pub fn level_enter(&mut self, level: &str) -> Result<(), LevelTraceError> {
        if level.is_empty() {
            return Err(LevelTraceError::EmptyLevel);
        }
        if self.level.is_some() {
            return Err(LevelTraceError::NestedLevel {
                level: level.to_owned(),
            });
        }
        self.level = Some(level.to_owned());
        Ok(())
    }

    pub fn stage(&mut self, stage: &str) -> Result<(), LevelTraceError> {
        if self.level.is_none() || self.leave_ok.is_some() {
            return Err(LevelTraceError::StageOutsideLevel {
                stage: stage.to_owned(),
            });
        }
        if !self.seen_stages.insert(stage.to_owned()) {
            return Err(LevelTraceError::DuplicateStage {
                stage: stage.to_owned(),
            });
        }
        self.stages.push(stage.to_owned());
        Ok(())
    }

    pub fn level_leave(&mut self, ok: bool) -> Result<(), LevelTraceError> {
        if self.level.is_none() {
            return Err(LevelTraceError::LeaveOutsideLevel);
        }
        if self.leave_ok.is_some() {
            return Err(LevelTraceError::DuplicateLeave);
        }
        self.leave_ok = Some(ok);
        Ok(())
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn level_name(&self) -> Option<&str> {
        self.level.as_deref()
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn stage_names(&self) -> impl Iterator<Item = &str> {
        self.stages.iter().map(String::as_str)
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn leave_ok(&self) -> Option<bool> {
        self.leave_ok
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn read_json_lines(path: impl AsRef<Path>) -> Result<Self, LevelTraceError> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| LevelTraceError::Io(error.to_string()))?;
        Self::parse_json_lines(&text)
    }

    /// Разбирает намеренно крошечную схему JSONL, которую эмитит `capture_level.js`.
    ///
    /// Произвольный JSON не принимается: неизвестные поля/события и повторяющиеся ключи объекта отвергаются, чтобы случайно изменённый скрипт-хук не стал молчаливым входом оракула.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn parse_json_lines(text: &str) -> Result<Self, LevelTraceError> {
        let mut trace = Self::default();
        for (offset, raw) in text.lines().enumerate() {
            let line = offset + 1;
            if raw.trim().is_empty() {
                continue;
            }
            let fields = parse_object(raw)
                .map_err(|message| LevelTraceError::MalformedJson { line, message })?;
            let event = string_field(&fields, line, "event")?;
            match event.as_str() {
                "level_enter" => {
                    reject_unknown(&fields, line, &["event", "level"])?;
                    trace.level_enter(&string_field(&fields, line, "level")?)?;
                }
                "stage" => {
                    reject_unknown(&fields, line, &["event", "name"])?;
                    trace.stage(&string_field(&fields, line, "name")?)?;
                }
                "level_leave" => {
                    reject_unknown(&fields, line, &["event", "ok"])?;
                    trace.level_leave(bool_field(&fields, line, "ok")?)?;
                }
                _ => return Err(LevelTraceError::UnexpectedEvent { line, event }),
            }
        }
        if trace.level.is_none() || trace.leave_ok.is_none() {
            return Err(LevelTraceError::MissingLeave);
        }
        Ok(trace)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
enum JsonValue {
    String(String),
    Bool(bool),
}

#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
fn string_field(
    fields: &BTreeMap<String, JsonValue>,
    line: usize,
    field: &'static str,
) -> Result<String, LevelTraceError> {
    match fields.get(field) {
        Some(JsonValue::String(value)) => Ok(value.clone()),
        Some(_) => Err(LevelTraceError::InvalidField { line, field }),
        None => Err(LevelTraceError::MissingField { line, field }),
    }
}

#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
fn bool_field(
    fields: &BTreeMap<String, JsonValue>,
    line: usize,
    field: &'static str,
) -> Result<bool, LevelTraceError> {
    match fields.get(field) {
        Some(JsonValue::Bool(value)) => Ok(*value),
        Some(_) => Err(LevelTraceError::InvalidField { line, field }),
        None => Err(LevelTraceError::MissingField { line, field }),
    }
}

#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
fn reject_unknown(
    fields: &BTreeMap<String, JsonValue>,
    line: usize,
    allowed: &[&str],
) -> Result<(), LevelTraceError> {
    for field in fields.keys() {
        if !allowed.contains(&field.as_str()) {
            return Err(LevelTraceError::InvalidField {
                line,
                field: "unknown field",
            });
        }
    }
    Ok(())
}

#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
fn parse_object(input: &str) -> Result<BTreeMap<String, JsonValue>, String> {
    let mut parser = JsonObjectParser::new(input);
    parser.object()
}

#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
struct JsonObjectParser<'a> {
    input: &'a [u8],
    at: usize,
}

impl<'a> JsonObjectParser<'a> {
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn new(input: &'a str) -> Self {
        Self {
            input: input.as_bytes(),
            at: 0,
        }
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn object(&mut self) -> Result<BTreeMap<String, JsonValue>, String> {
        self.ws();
        self.byte(b'{')?;
        let mut fields = BTreeMap::new();
        self.ws();
        if self.try_byte(b'}') {
            return Ok(fields);
        }
        loop {
            self.ws();
            let key = self.string()?;
            self.ws();
            self.byte(b':')?;
            self.ws();
            let value = match self.peek() {
                Some(b'"') => JsonValue::String(self.string()?),
                Some(b't') => {
                    self.literal(b"true")?;
                    JsonValue::Bool(true)
                }
                Some(b'f') => {
                    self.literal(b"false")?;
                    JsonValue::Bool(false)
                }
                _ => return Err("value must be a JSON string or boolean".to_owned()),
            };
            if fields.insert(key.clone(), value).is_some() {
                return Err(format!("duplicate object field {key:?}"));
            }
            self.ws();
            if self.try_byte(b'}') {
                self.ws();
                if self.at != self.input.len() {
                    return Err("characters after object".to_owned());
                }
                return Ok(fields);
            }
            self.byte(b',')?;
        }
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn string(&mut self) -> Result<String, String> {
        self.byte(b'"')?;
        let mut output = String::new();
        loop {
            let byte = self
                .next()
                .ok_or_else(|| "unterminated JSON string".to_owned())?;
            match byte {
                b'"' => return Ok(output),
                b'\\' => match self
                    .next()
                    .ok_or_else(|| "unfinished JSON escape".to_owned())?
                {
                    b'"' => output.push('"'),
                    b'\\' => output.push('\\'),
                    b'/' => output.push('/'),
                    b'b' => output.push('\u{0008}'),
                    b'f' => output.push('\u{000C}'),
                    b'n' => output.push('\n'),
                    b'r' => output.push('\r'),
                    b't' => output.push('\t'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.take(4)?)
                            .map_err(|_| "non-UTF8 unicode escape".to_owned())?;
                        let value = u16::from_str_radix(hex, 16)
                            .map_err(|_| "invalid unicode escape".to_owned())?;
                        output.push(
                            char::from_u32(u32::from(value))
                                .ok_or_else(|| "invalid unicode scalar".to_owned())?,
                        );
                    }
                    _ => return Err("unknown JSON escape".to_owned()),
                },
                0..=0x1F => return Err("control byte in JSON string".to_owned()),
                byte if byte.is_ascii() => output.push(char::from(byte)),
                byte => {
                    let start = self.at - 1;
                    let width =
                        utf8_width(byte).ok_or_else(|| "invalid UTF-8 in string".to_owned())?;
                    let bytes = self
                        .input
                        .get(start..start + width)
                        .ok_or_else(|| "truncated UTF-8 in string".to_owned())?;
                    output.push_str(
                        std::str::from_utf8(bytes)
                            .map_err(|_| "invalid UTF-8 in string".to_owned())?,
                    );
                    self.at = start + width;
                }
            }
        }
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn literal(&mut self, literal: &[u8]) -> Result<(), String> {
        if self.input.get(self.at..self.at + literal.len()) == Some(literal) {
            self.at += literal.len();
            Ok(())
        } else {
            Err("invalid JSON literal".to_owned())
        }
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn byte(&mut self, expected: u8) -> Result<(), String> {
        if self.try_byte(expected) {
            Ok(())
        } else {
            Err(format!("expected {:?}", char::from(expected)))
        }
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn try_byte(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn peek(&self) -> Option<u8> {
        self.input.get(self.at).copied()
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn next(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.at += 1;
        Some(byte)
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let bytes = self
            .input
            .get(self.at..self.at + count)
            .ok_or_else(|| "truncated JSON escape".to_owned())?;
        self.at += count;
        Ok(bytes)
    }
}

#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
fn utf8_width(first: u8) -> Option<usize> {
    match first {
        0xC2..=0xDF => Some(2),
        0xE0..=0xEF => Some(3),
        0xF0..=0xF4 => Some(4),
        _ => None,
    }
}
