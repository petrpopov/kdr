//! Этап 5 (болтовня): `scripts/logic/phrases_1..4.txt` → `Scripts/pol/random_phrases.txt` +
//! тексты в `locale.txt` (раздел 4 спецификации).
//!
//! `{ПСК sub_4FD0F0}` файл по эпизоду (`phrases_<эпизод+1>.txt`), первая строка, где колонка 0
//! точно равна `sys_name`; `sub_4FCD00` режет ячейку по `##` (`{ДИЗ}` строка `0x650C60`) и берёт
//! случайную; колонка — фаза + 1, «первая фраза» — колонка 5 (`FirstPhraseManagerImp`).
//!
//! Выход — по строке на (имя, фаза) с колонкой `episode` (номер эпизода порта, с нуля) и колонкой
//! `first` (ключи «первой фразы» этого имени в этом эпизоде). Решение координатора 2026-10-13:
//! эпизод и первая фраза — как у `game.exe`; читатель порта выбирает корзину по (эпизод, фаза),
//! если колонка `episode` есть (`logic::ui::random_phrases`).

use super::text::{strip_voice, wav, Sheet, TsvWriter};
use super::{LocaleRows, Log, Reader};

/// Число файлов (эпизодов) у 1.8.
const EPISODES: usize = 4;
/// Колонки фаз в порядке номеров.
const PHASE_COLUMNS: [&str; 4] = ["phase0", "phase1", "phase2", "phase3"];
const FIRST_COLUMN: &str = "first phrase";
/// Ячейка «первой фразы нет» (`0x655D6C`, строка `"-"`).
const NO_FIRST_PHRASE: &str = "-";
/// Вторая строка файла — повтор заголовка с этим именем.
const HEADER_REPEAT: &str = "entity_type";
/// Разделитель фраз в ячейке.
const PHRASE_SEPARATOR: &str = "##";

pub(super) fn path(file_no: usize) -> String {
    format!("scripts/logic/phrases_{file_no}.txt")
}

pub(super) fn inputs() -> Vec<String> {
    (1..=EPISODES).map(path).collect()
}

/// Фразы одной ячейки: ключи `locale.txt`, которые она дала.
fn bucket(
    cell: &str,
    key_prefix: &str,
    locale: &mut LocaleRows,
    log: &mut Log,
    file: &str,
) -> Vec<String> {
    let mut keys = Vec::new();
    for phrase in cell.split(PHRASE_SEPARATOR) {
        let (text, voice) = strip_voice(phrase);
        if text.is_empty() && voice.is_none() {
            continue;
        }
        let key = format!("{key_prefix}_{}", keys.len());
        locale.add(&key, &text, voice.as_deref().map(wav).as_deref(), log, file);
        keys.push(key);
    }
    keys
}

pub(super) fn random_phrases(read: &Reader<'_>, locale: &mut LocaleRows, log: &mut Log) -> Vec<u8> {
    let mut out = TsvWriter::default();
    out.record(&["sys_name", "phases", "phrases", "episode", "first"]);
    for file_no in 1..=EPISODES {
        let file = path(file_no);
        let Some(sheet) = super::sheet(read, &file, log) else {
            continue;
        };
        let Some(name_at) = sheet.col("sys_name") else {
            log.note(&file, "нет колонки sys_name, файл не переведён".to_owned());
            continue;
        };
        let phase_at: Vec<Option<usize>> = PHASE_COLUMNS.iter().map(|c| sheet.col(c)).collect();
        let first_at = sheet.col(FIRST_COLUMN);
        let episode = (file_no - 1).to_string();
        let mut seen = std::collections::HashSet::new();
        for row in &sheet.rows {
            let name = Sheet::cell(row, name_at).trim();
            if name.is_empty() || name == HEADER_REPEAT {
                continue;
            }
            if !seen.insert(name.to_owned()) {
                log.note(
                    &file,
                    format!("строка {name} повторяется — берётся первая (как sub_4FD0F0)"),
                );
                continue;
            }
            if name.contains(['.', '\t']) {
                log.note(
                    &file,
                    format!("имя {name:?} не годится в ключ, строка выброшена"),
                );
                continue;
            }
            // `{ДИЗ sub_4FD4B0 0x4FD87A..0x4FD8BF}`: «первая фраза есть» = строка найдена И ячейка
            // колонки 5 не равна `"-"` (точное сравнение `std::string::compare`). Прочерк — не
            // фраза: ключа нет, у порта это и значит «фразы нет».
            let first = first_at
                .filter(|&at| Sheet::cell(row, at) != NO_FIRST_PHRASE)
                .map_or_else(Vec::new, |at| {
                    bucket(
                        Sheet::cell(row, at),
                        &format!("pc18_phr_{file_no}_{name}_first"),
                        locale,
                        log,
                        &file,
                    )
                });
            let first = first.join(".");
            let mut wrote = false;
            for (phase, at) in phase_at.iter().enumerate() {
                let Some(at) = at else { continue };
                let keys = bucket(
                    Sheet::cell(row, *at),
                    &format!("pc18_phr_{file_no}_{name}_{phase}"),
                    locale,
                    log,
                    &file,
                );
                if keys.is_empty() {
                    continue;
                }
                out.record(&[name, &phase.to_string(), &keys.join("."), &episode, &first]);
                wrote = true;
            }
            if !wrote && !first.is_empty() {
                out.record(&[name, "", "", &episode, &first]);
            }
        }
    }
    out.into_bytes()
}
