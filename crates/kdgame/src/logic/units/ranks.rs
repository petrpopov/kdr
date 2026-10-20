//! Звания: таблица `scripts/ranks.txt` и повышение `add_rank`. Разбор оригинала —
//! `docs/power-of-law-ranks.md`.
//!
//! # Устройство оригинала
//!
//! * **Таблица** — синглтон `sub_5842D0` (ленивый, `dword_711018`), читатель `sub_583EE0`:
//!   столбцы `sys_name` и `loc_name` ищутся ПО ИМЕНИ (`sub_5CC950`), `sys_name` каждой записи
//!   переводится в число (`sub_4060B0` = `boost::lexical_cast<int>`), вектор строк растёт до
//!   `номер + 1` (`sub_40A6C0`, дыры — пустые строки) и `[номер] = loc_name`. {ПСК sub_583EE0}
//! * **Звание тела** — слово `[блок A + 0]` (`sub_5166A0`: `**(this + 19)`, `+76` контекста — блок
//!   A). Конструктор блока `sub_511DF0` кладёт туда колонку `rank` строки `people.txt`
//!   (`{ДИЗ 0x511E0F: mov eax, [edi+0x2C]; mov [esi], eax}`), у героя с записью — слово `+0x44`
//!   записи (`{ДИЗ 0x511EA6: mov eax, [edx+0x44]; mov [esi], eax}`, [`crate::logic::hero_records`]).
//! * **Повышение** — `sub_514510` (`{ДИЗ 0x514540..0x514585}`): новое = `min(старое + 1, число
//!   строк таблицы − 1)` ([`RankTable::promote`]); изменилось — событие `0x35` по шине тела
//!   (`{ДИЗ 0x514597: push 0x35}`, подписчик — форма инвентаря `sub_58A140`, перерисовка) и строка
//!   ленты `pol_add_rank` с именем (`{ДИЗ 0x5145AF: push 0x690894}` → `sub_56E350(строка, 0)`).
//! * **Показ** — `loc_name[звание]` без проверки границ: `InventoryScreen.hero_rank`
//!   (`sub_58AD60` → `sub_46D580`), `TradeScreen.hero_rank` (`sub_587CC0`/`sub_587FB0` →
//!   `sub_48A330(экран, 3, …)`).

use crate::data::table::{Table, TableError};
use crate::data::Assets;

/// Логический путь таблицы ≙ строка `{ДАН 0x694AF8}` `"scripts/ranks.txt"` (`sub_583EE0`).
pub const RANKS_PATH: &str = "scripts/ranks.txt";

/// Ключ `str_res.txt` строки ленты при повышении ≙ `{ДАН 0x690894}` `"pol_add_rank"`.
pub const ADD_RANK_MESSAGE_KEY: &str = "pol_add_rank";

/// Таблица званий: показываемое имя по номеру звания.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RankTable {
    names: Vec<String>,
}

impl RankTable {
    /// ≙ `sub_583EE0`. Номер — `sys_name` записи, имя — `loc_name`; номер, записанный дважды,
    /// перезаписывается последним. ⚠️ `sub_4060B0` у нечислового `sys_name` бросает
    /// `bad_lexical_cast`, и чтение таблицы рушится; порт отвечает той же неудачей — ошибкой
    /// разбора всей таблицы. Отрицательный номер у оригинала пишет мимо вектора; у порта — тоже
    /// ошибка {ВЫВ ПОРТА}.
    pub fn parse(bytes: &[u8]) -> Result<Self, TableError> {
        let table = Table::parse("ranks.txt", bytes)?;
        let mut names: Vec<String> = Vec::new();
        for row in table.rows() {
            let number = row.i32("sys_name")?;
            let name = row.required("loc_name")?;
            let Ok(index) = usize::try_from(number) else {
                return Err(TableError {
                    table: "ranks.txt".to_owned(),
                    record: Some(row.number()),
                    kind: crate::data::table::TableErrorKind::NotANumber {
                        column: "sys_name".to_owned(),
                        value: number.to_string(),
                    },
                });
            };
            if names.len() <= index {
                names.resize(index + 1, String::new());
            }
            names[index] = name.to_owned();
        }
        Ok(Self { names })
    }

    /// Прочитать [`RANKS_PATH`] через оверлеи игры. Файла нет (данные доремастера) — `None`.
    pub fn load(assets: &Assets) -> Option<Result<Self, TableError>> {
        assets
            .read_bytes(RANKS_PATH)
            .map(|bytes| Self::parse(&bytes))
    }

    /// Сколько строк в векторе оригинала (`(end − begin) / 12`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Пуста ли таблица.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Показываемое имя звания ≙ `*sub_5842D0() + 12 * rank`. Оригинал границ не проверяет (за
    /// пределами — чужая память); порт отвечает пустой строкой {ВЫВ ПОРТА}. На данных
    /// «Кода Доступа: Рай» все одиннадцать имён пусты {ДАН}, поэтому там показ пуст.
    #[must_use]
    pub fn name(&self, rank: i32) -> &str {
        usize::try_from(rank)
            .ok()
            .and_then(|index| self.names.get(index))
            .map_or("", String::as_str)
    }

    /// ≙ арифметика `sub_514510`, `{ДИЗ}`:
    ///
    /// ```text
    /// 0x51454a  mov  edx, [eax+4] ; sub edx, [eax]   ; байты вектора
    /// 0x514552  mov  eax, 0x2aaaaaab ; imul edx ; sar edx, 1 ; ... ; dec eax ; add edx, eax
    ///                                                ; edx = байты/12 − 1 = последний номер
    /// 0x514565  inc  ecx                              ; ecx = звание + 1
    /// 0x514566  cmp  edx, ecx
    /// 0x51457a  cmovge eax, ecx                       ; последний >= звание+1 ? звание+1 : последний
    /// 0x514585  mov  [esi], eax
    /// ```
    ///
    /// Знаковое сравнение: на пустой таблице «последний» равен `−1`, и звание становится `−1`
    /// (у оригинала файл есть всегда; у порта на данных без таблицы глагол не доходит сюда).
    #[must_use]
    pub fn promote(&self, rank: i32) -> i32 {
        let last = i32::try_from(self.names.len()).unwrap_or(i32::MAX) - 1;
        let next = rank.saturating_add(1);
        if last >= next {
            next
        } else {
            last
        }
    }
}

/// Строка ленты при повышении: текст ключа [`ADD_RANK_MESSAGE_KEY`] с именем вместо первого `%s`
/// ≙ `sub_5230E0` → `sub_407820` (формат) → `sub_511180(формат, имя)`. Пустой шаблон (ключа нет) —
/// пустая строка: лента её не покажет, как у оригинала пустое сообщение.
#[must_use]
pub fn add_rank_line(template: &str, shown_name: &str) -> String {
    if template.is_empty() {
        return String::new();
    }
    template.replacen("%s", shown_name, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Таблица движка: записи через `\r\n` (`split_records`), байты CP1251.
    fn cp1251(text: &str) -> Vec<u8> {
        crate::data::table::encode_cp1251(&text.replace('\n', "\r\n"))
    }

    #[test]
    fn names_are_indexed_by_the_numeric_sys_name() {
        let table = RankTable::parse(&cp1251("sys_name\tloc_name\n0\tнет\n2\tрядовой\n")).unwrap();
        assert_eq!(table.len(), 3, "вектор растёт до номер + 1");
        assert_eq!(table.name(0), "нет");
        assert_eq!(table.name(1), "", "дыра — пустая строка");
        assert_eq!(table.name(2), "рядовой");
        assert_eq!(table.name(3), "", "за границей — пусто у порта");
        assert_eq!(table.name(-1), "");
    }

    #[test]
    fn columns_are_found_by_name_not_position() {
        let table = RankTable::parse(&cp1251("loc_name\tsys_name\nмайор\t1\n")).unwrap();
        assert_eq!(table.name(1), "майор");
        assert_eq!(table.name(0), "");
    }

    #[test]
    fn a_non_numeric_sys_name_fails_the_whole_table() {
        assert!(RankTable::parse(&cp1251("sys_name\tloc_name\nx\ty\n")).is_err());
        assert!(RankTable::parse(&cp1251("sys_name\tloc_name\n-1\ty\n")).is_err());
    }

    #[test]
    fn promote_stops_at_the_last_row() {
        let table = RankTable::parse(&cp1251("sys_name\tloc_name\n0\t\n1\t\n2\t\n")).unwrap();
        assert_eq!(table.promote(0), 1);
        assert_eq!(table.promote(1), 2);
        assert_eq!(table.promote(2), 2, "последнее звание не растёт");
        assert_eq!(
            table.promote(7),
            2,
            "звание выше таблицы СПУСКАЕТСЯ к последнему: cmovge берёт меньшее"
        );
        assert_eq!(
            RankTable::default().promote(3),
            -1,
            "пустая таблица: последний = −1"
        );
    }

    #[test]
    fn the_feed_line_puts_the_name_into_the_first_placeholder() {
        assert_eq!(
            add_rank_line("%s: Получил(а) новое звание!", "Катрин"),
            "Катрин: Получил(а) новое звание!"
        );
        assert_eq!(add_rank_line("", "Катрин"), "");
    }
}
