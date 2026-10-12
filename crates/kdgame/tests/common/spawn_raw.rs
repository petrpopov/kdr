//! Независимый от читателя порта счёт таблиц спавна `Scripts/Spawn/<уровень>.txt` — прямо по
//! тексту, без `logic::spawn`. Нужен, чтобы корпусные тесты сверяли читатель с ДАННЫМИ, а не с
//! зашитыми итогами одной версии игры: 2.05 добавил одну строку техники, и тесты с числом 725
//! покраснели при правильном читателе.
//!
//! Правила разбора нарочно простые: строка, у которой первая ячейка — `people`/`vehicles`/`traders`,
//! открывает раздел и несёт его шапку; строка из одних пустых ячеек — разделитель; всякая другая —
//! запись текущего раздела.

use std::collections::BTreeMap;

/// Раздел таблицы спавна.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RawSection {
    People,
    Vehicles,
    Traders,
}

/// Счёт по корпусу.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RawSpawnShape {
    pub by_section: BTreeMap<RawSection, usize>,
    /// Записи с пустой ячейкой `phase` и сумма их `quantity`.
    pub empty_phase: usize,
    pub empty_phase_quantity: u32,
    /// Записи с `yes` в колонке `dont.spawn.if.no_space`.
    pub dont_spawn: usize,
    /// Ячейки предметов людей вида `(~ …)` и `(+ …)`.
    pub tilde_cells: usize,
    pub plus_cells: usize,
    /// Наибольшее количество и наибольшая фаза среди записей.
    pub max_quantity: u32,
    pub max_phase: u32,
}

impl RawSpawnShape {
    pub fn total(&self) -> usize {
        self.by_section.values().sum()
    }

    pub fn count(&self, section: RawSection) -> usize {
        self.by_section.get(&section).copied().unwrap_or(0)
    }
}

/// Колонки предметов людей (как в шапке `people`).
const ITEM_COLUMNS: [&str; 7] = [
    "hands",
    "implants",
    "backpack",
    "body",
    "head",
    "knee_left",
    "knee_right",
];

/// Добавляет к `shape` счёт одной таблицы.
pub fn count_table(shape: &mut RawSpawnShape, bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let mut section: Option<RawSection> = None;
    let mut header: Vec<String> = Vec::new();
    // Шапка `vehicles` короче строк: `dont.spawn.if.no_space` у техники стоит на месте колонки
    // шапки `people` (h_house `armored_vechicle`), поэтому имя ищется и там.
    let mut people_header: Vec<String> = Vec::new();
    for line in text.lines() {
        let cells: Vec<&str> = line.split('\t').map(str::trim).collect();
        let first = cells.first().copied().unwrap_or("").to_ascii_lowercase();
        let opened = match first.as_str() {
            "people" => Some(RawSection::People),
            "vehicles" => Some(RawSection::Vehicles),
            "traders" => Some(RawSection::Traders),
            _ => None,
        };
        if opened.is_some() {
            section = opened;
            header = cells.iter().map(|cell| cell.to_ascii_lowercase()).collect();
            if opened == Some(RawSection::People) {
                people_header.clone_from(&header);
            }
            continue;
        }
        if cells.iter().all(|cell| cell.is_empty()) {
            continue;
        }
        let Some(current) = section else { continue };
        *shape.by_section.entry(current).or_insert(0) += 1;
        let column = |name: &str| {
            header
                .iter()
                .position(|column| column == name)
                .or_else(|| people_header.iter().position(|column| column == name))
                .and_then(|at| cells.get(at).copied())
                .unwrap_or("")
        };
        let phase = column("phase");
        if phase.is_empty() {
            shape.empty_phase += 1;
        }
        for part in phase.split('.') {
            if let Ok(value) = part.trim().parse::<u32>() {
                shape.max_phase = shape.max_phase.max(value);
            }
        }
        if let Ok(quantity) = column("quantity").parse::<u32>() {
            shape.max_quantity = shape.max_quantity.max(quantity);
            if phase.is_empty() {
                shape.empty_phase_quantity += quantity;
            }
        }
        if column("dont.spawn.if.no_space").eq_ignore_ascii_case("yes") {
            shape.dont_spawn += 1;
        }
        if current == RawSection::People {
            for name in ITEM_COLUMNS {
                let cell = column(name);
                if cell.starts_with("(~") {
                    shape.tilde_cells += 1;
                } else if cell.starts_with("(+") {
                    shape.plus_cells += 1;
                }
            }
        }
    }
}

/// Счёт по всем таблицам `levels` (байты читает `read`).
pub fn count_levels(levels: &[String], mut read: impl FnMut(&str) -> Vec<u8>) -> RawSpawnShape {
    let mut shape = RawSpawnShape::default();
    for level in levels {
        count_table(&mut shape, &read(level));
    }
    shape
}

/// Строки данных `ai.txt` (без шапки и пустых): столько меток должен дать `AiTable`.
pub fn ai_rows(bytes: &[u8]) -> usize {
    String::from_utf8_lossy(bytes)
        .lines()
        .skip(1)
        .filter(|line| {
            line.split('\t')
                .next()
                .is_some_and(|cell| !cell.trim().is_empty())
        })
        .count()
}
