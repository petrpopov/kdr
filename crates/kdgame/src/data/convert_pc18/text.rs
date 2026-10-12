//! Общие мелочи переводчика: чтение таблиц 1.8 «как есть», запись таблиц формата ремастера,
//! разметка голоса `$(…)`, `atoi`, проверка имён для `.act`.

use crate::data::table::{split_records, TableError};

/// Таблица 1.8 без преобразований: заголовок и записи (записи из одних пустых полей —
/// разделители, их нет). Свой тип, а не [`crate::data::table::Table`]: тот дописывает колонки
/// ремастера и отвергает записи длиннее заголовка, а переводчику нужны ячейки ровно как в файле.
pub(super) struct Sheet {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Sheet {
    pub(super) fn parse(name: &str, bytes: &[u8]) -> Result<Sheet, TableError> {
        let mut records = split_records(name, bytes)?.into_iter();
        let header = records.next().unwrap_or_default();
        let rows = records
            .filter(|fields| fields.iter().any(|field| !field.trim().is_empty()))
            .collect();
        Ok(Sheet { header, rows })
    }

    /// Номер колонки по точному имени заголовка (первое совпадение).
    pub(super) fn col(&self, name: &str) -> Option<usize> {
        self.header.iter().position(|column| column.trim() == name)
    }

    /// Ячейка `row` в колонке `col`; нет такой ячейки — пусто.
    pub(super) fn cell<'a>(row: &'a [String], col: usize) -> &'a str {
        row.get(col).map_or("", String::as_str)
    }
}

/// Пишет таблицу формата ремастера: TAB между полями, CRLF после каждой записи. Поле с TAB, CR, LF
/// или ведущей кавычкой берётся в кавычки, внутренняя кавычка удваивается — обратное
/// [`split_records`] (`data::table`).
#[derive(Default)]
pub(super) struct TsvWriter {
    text: String,
}

impl TsvWriter {
    pub(super) fn record(&mut self, fields: &[&str]) {
        for (index, field) in fields.iter().enumerate() {
            if index > 0 {
                self.text.push('\t');
            }
            if field.contains(['\t', '\r', '\n']) || field.starts_with('"') {
                self.text.push('"');
                self.text.push_str(&field.replace('"', "\"\""));
                self.text.push('"');
            } else {
                self.text.push_str(field);
            }
        }
        self.text.push_str("\r\n");
    }

    pub(super) fn into_bytes(self) -> Vec<u8> {
        encode(&self.text)
    }
}

/// UTF-8 → CP1251. Знак вне кодировки становится `?` (входы сами CP1251, так что не бывает).
pub(super) fn encode(text: &str) -> Vec<u8> {
    text.chars()
        .map(|character| mll_core::text::encode_cp1251(character).unwrap_or(b'?'))
        .collect()
}

/// Сообщение задания: текст до `$(`, голос — путь между `$(` и `)` {ПСК sub_5827A0}. Текст после
/// голоса пропадает, как у `game.exe`. Хвостовые пробелы текста обрезаются (невидимы).
pub(super) fn cut_voice(cell: &str) -> (String, Option<String>) {
    match cell.find("$(") {
        Some(at) => {
            let rest = &cell[at + 2..];
            let path = rest.find(')').map_or(rest, |end| &rest[..end]);
            (
                cell[..at].trim_end().to_owned(),
                Some(path.trim().to_owned()),
            )
        }
        None => (cell.trim_end().to_owned(), None),
    }
}

/// Фраза болтовни: голос `$(…)` в начале или в конце, остальное — текст {ПСК sub_4FCD00}.
pub(super) fn strip_voice(phrase: &str) -> (String, Option<String>) {
    match phrase.find("$(") {
        Some(at) => {
            let rest = &phrase[at + 2..];
            let (path, tail) = match rest.find(')') {
                Some(end) => (&rest[..end], &rest[end + 1..]),
                None => (rest, ""),
            };
            let text = format!("{}{}", &phrase[..at], tail);
            (text.trim().to_owned(), Some(path.trim().to_owned()))
        }
        None => (phrase.trim().to_owned(), None),
    }
}

/// Звук в колонке `sound` у `locale.txt`: путь без `sounds/`, с `.wav` (порт сам приписывает
/// `sounds/`, `data::locale`).
pub(super) fn wav(path: &str) -> String {
    format!("{path}.wav")
}

/// `atoi` CRT: пробелы, знак, цифры; без цифр — 0.
pub(super) fn atoi(text: &str) -> i64 {
    let text = text.trim_start();
    let (sign, digits) = match text.as_bytes().first() {
        Some(b'-') => (-1, &text[1..]),
        Some(b'+') => (1, &text[1..]),
        _ => (1, text),
    };
    let end = digits
        .bytes()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(digits.len());
    sign * digits[..end].parse::<i64>().unwrap_or(0)
}

/// Удалить все пробелы и табы {ПСК sub_49AB30} — так `game.exe` готовит ячейки задач, условий и
/// наград перед поиском подстрок. Переводы строк тоже пробельные — убираются.
pub(super) fn squeeze(cell: &str) -> String {
    cell.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Все вхождения `<word>(` … `)` в `text`: (начало, конец за `)`, аргумент). Незакрытая скобка —
/// аргумент до конца строки.
pub(super) fn calls(text: &str, word: &str) -> Vec<(usize, usize, String)> {
    let needle = format!("{word}(");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = text[from..].find(&needle) {
        let start = from + found;
        let arg_start = start + needle.len();
        let (arg, end) = match text[arg_start..].find(')') {
            Some(close) => (&text[arg_start..arg_start + close], arg_start + close + 1),
            None => (&text[arg_start..], text.len()),
        };
        out.push((start, end, arg.to_owned()));
        from = arg_start;
    }
    out
}

/// Что осталось от ячейки после вырезания распознанных кусков (без разделителей `,;.`) — для
/// журнала выброшенного.
pub(super) fn leftover(text: &str, spans: &[(usize, usize)]) -> String {
    let mut keep = vec![true; text.len()];
    for (start, end) in spans {
        for flag in &mut keep[*start..*end] {
            *flag = false;
        }
    }
    text.char_indices()
        .filter(|(at, _)| keep[*at])
        .map(|(_, c)| c)
        .filter(|c| !matches!(c, ',' | ';' | '.'))
        .collect()
}

/// Годится ли строка в идентификатор `.act`: `(буква|_)(буква|_|цифра)*`, только ASCII
/// (`lex.rs`).
pub(super) fn is_ident(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Имя задания 1.8 в имя `.act`: начинающееся с цифры получает `q_` (раздел 1 спецификации).
pub(super) fn quest_ident(name: &str) -> String {
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        format!("q_{name}")
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_voice_cuts_the_message_and_keeps_the_path() {
        let (text, voice) = cut_voice("Пять сотен. Очень сильно. $(quests/samlee/sm_01) хвост");
        assert_eq!(text, "Пять сотен. Очень сильно.");
        assert_eq!(voice.as_deref(), Some("quests/samlee/sm_01"));
        assert_eq!(cut_voice("без голоса "), ("без голоса".to_owned(), None));
    }

    #[test]
    fn a_chatter_voice_may_lead_or_trail() {
        assert_eq!(
            strip_voice("$(units/a/lazy_01) Хот доги"),
            ("Хот доги".to_owned(), Some("units/a/lazy_01".to_owned()))
        );
        assert_eq!(
            strip_voice(" Хот доги $(units/a/lazy_01)"),
            ("Хот доги".to_owned(), Some("units/a/lazy_01".to_owned()))
        );
    }

    #[test]
    fn atoi_is_the_crt_one() {
        assert_eq!(atoi(""), 0);
        assert_eq!(atoi(" 12abc"), 12);
        assert_eq!(atoi("-100"), -100);
        assert_eq!(atoi("x1"), 0);
    }

    #[test]
    fn calls_find_every_substring_and_the_rest_is_reported() {
        let cell = squeeze("experience(300), give_items(penta2_normal) expirirnece(100)");
        let found = calls(&cell, "experience");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].2, "300");
        let mut spans: Vec<(usize, usize)> = found.iter().map(|(s, e, _)| (*s, *e)).collect();
        spans.extend(calls(&cell, "give_items").iter().map(|(s, e, _)| (*s, *e)));
        assert_eq!(leftover(&cell, &spans), "expirirnece(100)");
    }

    #[test]
    fn written_fields_read_back_through_the_engine_grammar() {
        let mut writer = TsvWriter::default();
        writer.record(&["a", "две\nстроки", "\"кавычка", "в\tтаб"]);
        let bytes = writer.into_bytes();
        let records = split_records("t", &bytes).expect("parse");
        assert_eq!(
            records,
            vec![vec!["a", "две\nстроки", "\"кавычка", "в\tтаб"]]
        );
    }

    #[test]
    fn a_digit_first_quest_name_gets_a_prefix() {
        assert_eq!(quest_ident("1_06_quest"), "q_1_06_quest");
        assert_eq!(quest_ident("samlee_00"), "samlee_00");
        assert!(is_ident("q_1_06_quest"));
        assert!(!is_ident("1_06_quest"));
        assert!(!is_ident("a-b"));
    }
}
