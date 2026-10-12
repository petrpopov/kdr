//! Этап 5: `Scripts/pol/locale2.txt` из колонок таблиц 1.8 (раздел 2 спецификации).
//!
//! `{ДАН}` `game.exe` берёт имена прямо из колонок таблиц; у порта колонка таблицы мертва, имя
//! берётся только из `locale2.txt` (`data/locale2.rs`, ключ `<таблица>.<sys_name>.<колонка>`).
//! Переводчик пишет колонки 1.8 под ключами порта — результат совпадает с 1.8 по построению.

use super::text::{Sheet, TsvWriter};
use super::{Log, Reader};

/// Таблица 1.8 → (логический путь, префикс ключа, колонка ключа строки, колонки текста).
const TABLES: &[(&str, &str, &str, &[&str])] = &[
    (
        "scripts/logic/people.txt",
        "people",
        "sys_name",
        &["name", "description"],
    ),
    (
        "scripts/logic/weapons.txt",
        "weapons",
        "sys_name",
        &["name", "initials", "description"],
    ),
    (
        "scripts/logic/ammunition.txt",
        "ammunition",
        "sys_name",
        &["name", "initials", "description"],
    ),
    (
        "scripts/logic/equipment.txt",
        "equipment",
        "sys_name",
        &["name", "initials", "description"],
    ),
    (
        "scripts/logic/armors.txt",
        "armors",
        "sys_name",
        &["name", "initials", "description"],
    ),
    (
        "scripts/logic/grenades.txt",
        "grenades",
        "sys_name",
        &["name", "initials", "description"],
    ),
    (
        "scripts/logic/tech.txt",
        "tech",
        "sys_name",
        &["name", "description", "ammo_info"],
    ),
    (
        "scripts/logic/forces.txt",
        "forces",
        "sys_name",
        &["name", "description"],
    ),
    ("scripts/logic/news.txt", "news", "sys_name", &["news"]),
    (
        "scripts/logic/alignment.txt",
        "alignment",
        "subteam",
        &["name"],
    ),
    (
        "scripts/logic/traits_desc.txt",
        "traits_desc",
        "sys_name",
        &["desc"],
    ),
    ("scripts/levels.txt", "levels", "level", &["LevelName"]),
];

/// `traders.txt` повёрнут: строки — свойства, колонки — торговцы; ключ — заголовок колонки.
const TRADERS: &str = "scripts/logic/traders.txt";
const TRADER_ROWS: &[&str] = &["name", "description"];

/// Логические пути всех входов этапа.
pub(super) fn inputs() -> Vec<&'static str> {
    TABLES
        .iter()
        .map(|(path, ..)| *path)
        .chain(std::iter::once(TRADERS))
        .collect()
}

/// Записи `locale2.txt`: `sys_id`, `text`. Пустые ячейки не пишутся (промах `locale2` у порта —
/// та же пустая строка).
pub(super) fn locale2(read: &Reader<'_>, log: &mut Log) -> Vec<u8> {
    let mut out = TsvWriter::default();
    out.record(&["sys_id", "text"]);
    for (path, prefix, key_column, columns) in TABLES {
        let Some(sheet) = super::sheet(read, path, log) else {
            continue;
        };
        let Some(key_at) = sheet.col(key_column) else {
            log.note(
                path,
                format!("нет колонки {key_column}, имена не переведены"),
            );
            continue;
        };
        let text_at: Vec<(&str, usize)> = columns
            .iter()
            .filter_map(|column| match sheet.col(column) {
                Some(at) => Some((*column, at)),
                None => {
                    log.note(path, format!("нет колонки {column}"));
                    None
                }
            })
            .collect();
        for row in &sheet.rows {
            let key = Sheet::cell(row, key_at).trim();
            if key.is_empty() {
                // Строки `people.txt` без `sys_name` пропускаются (правка совместимости этапа 0).
                continue;
            }
            for (column, at) in &text_at {
                let text = Sheet::cell(row, *at);
                if text.trim().is_empty() {
                    continue;
                }
                out.record(&[&format!("{prefix}.{key}.{column}"), text]);
            }
        }
    }
    if let Some(sheet) = super::sheet(read, TRADERS, log) {
        // Первая колонка — имена свойств, каждая следующая — торговец (заголовок — его имя).
        for (trader_at, trader) in sheet.header.iter().enumerate().skip(1) {
            let trader = trader.trim();
            if trader.is_empty() {
                continue;
            }
            for property in TRADER_ROWS {
                let Some(row) = sheet
                    .rows
                    .iter()
                    .find(|row| Sheet::cell(row, 0).trim() == *property)
                else {
                    continue;
                };
                let text = Sheet::cell(row, trader_at);
                if text.trim().is_empty() {
                    continue;
                }
                out.record(&[&format!("traders.{trader}.{property}"), text]);
            }
        }
    }
    out.into_bytes()
}
