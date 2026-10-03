//! Переходы между уровнями: какие гексы — точки перехода и в какую точку попадает партия, пришедшая
//! с данного уровня.
//! Механизм нигде не записан в строках движка и восстановлен по шипнутым данным после рассказа
//! владельца о поведении в игре: входишь на уровень и сразу можешь пойти назад, потому что участок
//! прибытия и участок выхода — один и тот же кусок земли.
//! Замер по 31 сетке и 87 шипнутым переходам:
//! * **Поле `Joint` в `.grid` — номер точки перехода битовой маской**: `0x1` — точка 1, `0x20` —
//!   точка 6. На 30 из 31 сеток набор битов равен набору ЗАНЯТЫХ номеров слотов в `levels.txt`
//!   (`exit_N` и `entry_N` вместе), включая пропуски: `hall` использует слоты 3,4,5, `reactor` —
//!   `exit_2` + `entry_1`, и обе сетки несут ровно эти биты. Исключение — сам `hall`: его сетка
//!   байт в байт раскладка `hall_temp` (то же поле 47×52), поэтому несёт пять битов `hall_temp`.
//! * **`entry_N` называет уровень, ИЗ КОТОРОГО приходишь**, `exit_N` — уровень, КУДА ведёт переход.
//!   У 70 из 80 переходов, чей пункт назначения объявляет `entry`, слоты совпадают: участок, на
//!   который попадаешь, возвращает назад. Остальные намеренно односторонние (`reactor` → `final`,
//!   всё через заглушки `*_temp` — лифт и холл): назначение объявляет `entry`, но не парный `exit`.
//! * **Точка перехода — от 6 до 72 гексов** (медиана 27), наименьшая ровно с полную партию: шесть
//!   персонажей, шесть гексов.
//! Чего это НЕ утверждает: какой гекс участка занимает каждый персонаж. Владелец помнит это как
//! случайное; модуль отдаёт участок в порядке сетки и оставляет выбор вызывающему, не выдумывая
//! распределения.

use super::grid::Grid;
use super::levels::{LevelTable, SLOTS};
use std::collections::BTreeMap;

/// Точки перехода одного уровня: номер точки (1..=8) → индексы гексов в [`Grid::hexes`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrossingPoints {
    points: BTreeMap<u8, Vec<usize>>,
}

impl CrossingPoints {
    /// Собрать гексы каждой точки перехода по битовым маскам `Joint` сетки.
    /// Гекс принадлежит точке `N`, когда у его блока свойств взведён бит `N-1`. Ни один шипнутый
    /// блок не взводит больше одного бита, но маска с несколькими учитывается, а не отбрасывается.
    #[must_use]
    pub fn from_grid(grid: &Grid) -> Self {
        let mut points: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
        for (at, hex) in grid.hexes.iter().enumerate() {
            let Some(property) = grid.property_of(hex) else {
                continue;
            };
            if property.joint == 0 {
                continue;
            }
            for slot in 1..=SLOTS as u8 {
                if property.joint & (1 << (slot - 1)) != 0 {
                    points.entry(slot).or_default().push(at);
                }
            }
        }
        CrossingPoints { points }
    }

    /// Гексы одной точки перехода в порядке сетки.
    #[must_use]
    pub fn hexes(&self, point: u8) -> &[usize] {
        self.points.get(&point).map_or(&[], Vec::as_slice)
    }

    /// Номера точек, которые у уровня действительно есть.
    pub fn numbers(&self) -> impl Iterator<Item = u8> + '_ {
        self.points.keys().copied()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.points.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
}

/// Куда попадает партия, пришедшая из `from`, и куда она может уйти.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crossing {
    /// Номер слота с 1 — он же бит `Joint`, которым помечены его гексы.
    pub point: u8,
    /// Ведёт ли эта же точка обратно, откуда пришла партия. `false` у шипнутых односторонних переходов.
    pub leads_back: bool,
}

/// Слот, на который должна встать партия, пришедшая на `level` из `from`.
/// `None` — пункт назначения не объявляет `entry_N` для этого источника (так у семи переходов из
/// заглушек `*_temp`).
#[must_use]
pub fn arrival(table: &LevelTable, level: &str, from: &str) -> Option<Crossing> {
    let destination = table.get(level)?;
    let point = destination
        .entries
        .iter()
        .position(|entry| entry.as_deref().is_some_and(|name| name == from))?;
    let leads_back = destination.exits[point]
        .as_deref()
        .is_some_and(|name| name == from);
    Some(Crossing {
        point: point as u8 + 1,
        leads_back,
    })
}

/// Слот на `level`, который ведёт в `to`.
#[must_use]
pub fn departure(table: &LevelTable, level: &str, to: &str) -> Option<u8> {
    let source = table.get(level)?;
    source
        .exits
        .iter()
        .position(|exit| exit.as_deref().is_some_and(|name| name == to))
        .map(|index| index as u8 + 1)
}

/// Итог выхода с `level` через слот `exit` `slot` (1..=8) — чистая логика решения без сцены и GPU:
/// вызывающему (по факту обработчику клавиш `GameScene`) остаётся перевести вариант в действие, а
/// не выводить правила заново.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitOutcome {
    /// Слот не называет назначения: в `levels.txt` для него `none`, номер вне `1..=8` или у `level`
    /// вовсе нет строки в таблице.
    /// Не ошибка: большинство уровней используют лишь часть из восьми слотов.
    NoExit,
    /// `exit_N` называет настоящую строку `levels.txt`, но у её карты нет `.mllev`.
    /// Замер корпуса (`logic_transitions.rs`): это мёртвая кампания *Power of Law: Missions* (27 из
    /// 58 строк таблицы), и НИ ОДИН из 87 выходов из шипнутого играбельного уровня до неё не
    /// доходит — каждый выход мёртвой кампании исходит из другой мёртвой строки. Вариант нужен для
    /// устойчивости к будущим/модовым данным, а не к тому, что упражняет корпус; вызывающий не
    /// должен ронять уровень: ничего не загружается, игра остаётся на `level`.
    UnshippedDestination(String),
    /// Выход ведёт на уровень с `.mllev`.
    /// `crossing` — `None` у шипнутых односторонних переходов: назначение не объявляет `entry_N` с
    /// именем `level` (7 из 87 выходов шипнутый→шипнутый, все из заглушек `*_temp`/`reactor`) —
    /// назначение всё равно грузится, камера остаётся в позе по умолчанию `GameScene`
    /// (`Camera::from_bounds`).
    Arrives {
        destination: String,
        crossing: Option<Crossing>,
    },
}

/// Превращает «я на `level`, беру выход `slot`» в то, куда это реально ведёт, складывая
/// [`LevelEntry::exits`] с [`arrival`], как вызывающему иначе пришлось бы вручную в каждом месте.
/// `is_shipped` решает, есть ли у названного назначения играбельные данные. Боевой вызывающий
/// передаёт что-то вроде `|name| assets.level_bytes(name).is_ok()`, тест — замыкание над малым
/// набором. Предикат, а не готовый список (в отличие от `available: &[String]` у
/// [`LevelTable::playable`]): разрешение одного выхода не платит за скан каталога ради одного
/// вопроса о членстве.
#[must_use]
pub fn resolve_exit(
    table: &LevelTable,
    level: &str,
    slot: u8,
    is_shipped: impl Fn(&str) -> bool,
) -> ExitOutcome {
    let Some(source) = table.get(level) else {
        return ExitOutcome::NoExit;
    };
    let in_range = slot.checked_sub(1).map(usize::from).filter(|&i| i < SLOTS);
    let Some(destination) = in_range.and_then(|index| source.exits[index].as_deref()) else {
        return ExitOutcome::NoExit;
    };
    if !is_shipped(destination) {
        return ExitOutcome::UnshippedDestination(destination.to_owned());
    }
    ExitOutcome::Arrives {
        destination: destination.to_owned(),
        crossing: arrival(table, destination, level),
    }
}

/// Биты `Joint`, на которых стоит ВСЯ партия, — собственная проверка оригинала в конце хода «может
/// ли отряд уйти с карты», бит в бит.
/// **[ДИЗ]** `sub_566740` (`0x566740`), единственный xref `gf_can_exit_level`:
///
/// ```text
/// 0x566824  or  edi, 0xffffffff        ; the accumulator starts ALL ONES
/// 0x5668a9  and edi, [eax + ecx*8 + 0xc] ; ... &= this body's hex's Joint  (property +12)
/// 0x566965  and edi, [eax + ecx*8 + 0xc] ; ... and again, for the second set it walks
/// 0x566977  test edi, edi   / je fail   ; a mask of 0 -> no exit
/// 0x56697b  cmp  edi, -1    / je fail   ; still all ones (nobody walked) -> no exit
/// ```
///
/// Это И, а не ИЛИ: **каждый** член должен стоять на одном участке перехода, а пустая партия не
/// уйдёт никогда. Отказ по `-1` — отдельная инструкция от отказа по `0`, обе воспроизведены
/// буквально: партия, каждый член которой почему-то стоит на гексе со всеми взведёнными битами, всё
/// равно получит отказ, как у оригинала.
/// Арифметика адресов в этих строках закрепляет `+12`: `lea ecx,[edx*8]; sub ecx,edx` и `[... +
/// ecx*8 + 0x10]` — **56**-байтная ячейка, поле `+16` — индекс свойства; `lea ecx,[eax+eax*2]; add
/// ecx,ecx` и `[... + ecx*8 + 0xc]` — **48**-байтная запись свойств, читается поле `+12` — тот же
/// шаг 48 байт, который `sub_532750` выделяет при разборе `RegionName:` / `Joint:` / `DynHeight:` /
/// `HeightObjName:` из `.grid`.
#[must_use]
pub fn shared_joint_mask(masks: impl IntoIterator<Item = u32>) -> Option<u32> {
    let mut mask = u32::MAX;
    for member in masks {
        mask &= member;
    }
    if mask == 0 || mask == u32::MAX {
        return None;
    }
    Some(mask)
}

/// Слоты точек перехода, названные маской `Joint`, от младшего бита, ограниченные `1..=SLOTS` —
/// столько колонок в таблице.
/// Оригинал отдаёт всю маску одному виртуальному вызову (`dword_70FD74` слот `9`, `[vtbl+0x24]`) и
/// позволяет менеджеру уровней ответить; `sub_526E50` — построитель подсветки выхода на карте —
/// показывает, как ответ складывается: он спрашивает ТОТ ЖЕ слот по одному биту (`v1 = 1`, затем
/// `__ROL4__(v1, 1)`, восемь раз). Поэтому вызывающий идёт по битам и берёт первый, который куда-то
/// ведёт. Шипнутые блоки больше одного бита не взводят ([`CrossingPoints::from_grid`]), так что
/// порядок важен лишь для модовых данных.
pub fn slots_of_mask(mask: u32) -> impl Iterator<Item = u8> {
    (1..=SLOTS as u8).filter(move |slot| mask & (1 << (slot - 1)) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::Grid;

    const HEADER: &str = "level\tepisode\texit_1\tentry_1\texit_2\tentry_2\texit_3\tentry_3\t\
exit_4\tentry_4\texit_5\tentry_5\texit_6\tentry_6\texit_7\tentry_7\texit_8\tentry_8\t\
Longshot\tleft\ttop\tstep sounds\tLevelName";

    /// `slots` — `[(exit, entry); 3]`.
    fn level_row(name: &str, slots: [(&str, &str); 3]) -> String {
        format!(
            "{name}\t0\t{}\t{}\t{}\t{}\t{}\t{}\tnone\tnone\tnone\tnone\tnone\tnone\tnone\tnone\t\
none\tnone\tsky\t0\t0\t\"\"\tName",
            slots[0].0, slots[0].1, slots[1].0, slots[1].1, slots[2].0, slots[2].1
        )
    }

    fn table(rows: &[String]) -> LevelTable {
        let text = format!("{HEADER}\r\n{}\r\n", rows.join("\r\n"));
        LevelTable::parse(text.as_bytes()).expect("parse")
    }

    fn grid_with_joints(joints: &[u32]) -> Grid {
        let hexes: String = (0..joints.len())
            .map(|index| format!("{{({index} 0 0) (1 1 1 1 1 1) {index}}}\r\n"))
            .collect();
        let blocks: String = joints
            .iter()
            .map(|joint| {
                format!(
                    "---\r\nRegionName:\r\nJoint:{joint:#x}\r\nDynHeight:0\r\nHeightObjName:\r\n\
DynamicManeuverability:0\r\nManObjName:\r\nDynamicManeuverability:0\r\nPlaceInfo:0x0\r\n\
SideName:\r\nBirthFlags:0x0\r\nSubjName:\r\nSubjName:\r\nSubjName:\r\nSubjName:\r\nSubjName:\r\n"
                )
            })
            .collect();
        let text = format!(
            "Size:{} 1\r\nHexSize:1.0\r\n{hexes}PropsNum={}\r\n{blocks}",
            joints.len(),
            joints.len()
        );
        Grid::parse("test", text.as_bytes()).expect("parse grid")
    }

    #[test]
    fn a_joint_bit_marks_the_hexes_of_one_crossing_point() {
        let grid = grid_with_joints(&[0x1, 0x1, 0x4, 0x0]);
        let points = CrossingPoints::from_grid(&grid);
        assert_eq!(points.hexes(1), [0, 1]);
        assert_eq!(points.hexes(3), [2], "0x4 is point 3, not point 4");
        assert_eq!(points.hexes(2), [] as [usize; 0]);
        assert_eq!(points.numbers().collect::<Vec<_>>(), [1, 3]);
    }

    #[test]
    fn a_hex_with_several_bits_belongs_to_every_point_it_names() {
        // Ни один шипнутый блок так не делает; учесть лучше, чем молча выбрать один.
        let points = CrossingPoints::from_grid(&grid_with_joints(&[0x1 | 0x8]));
        assert_eq!(points.hexes(1), [0]);
        assert_eq!(points.hexes(4), [0]);
    }

    #[test]
    fn arriving_lands_on_the_slot_whose_entry_names_the_source() {
        // Форма `h_house`: три симметричных соседа.
        let table = table(&[
            level_row(
                "h_house",
                [
                    ("china_town", "china_town"),
                    ("freezone", "freezone"),
                    ("redhot", "redhot"),
                ],
            ),
            level_row(
                "china_town",
                [
                    ("freezone", "freezone"),
                    ("h_house", "h_house"),
                    ("none", "none"),
                ],
            ),
        ]);
        let crossing = arrival(&table, "china_town", "h_house").expect("arrival");
        assert_eq!(crossing.point, 2);
        assert!(crossing.leads_back, "the patch you land on takes you back");
        assert_eq!(departure(&table, "china_town", "h_house"), Some(2));
    }

    #[test]
    fn a_one_way_crossing_still_has_an_arrival_point() {
        // `reactor` → `final`: у `final` `entry_1=reactor`, но обратного выхода нет.
        let table = table(&[
            level_row(
                "reactor",
                [("none", "service"), ("final", "none"), ("none", "none")],
            ),
            level_row(
                "final",
                [("none", "reactor"), ("none", "none"), ("none", "none")],
            ),
        ]);
        let crossing = arrival(&table, "final", "reactor").expect("arrival");
        assert_eq!(crossing.point, 1);
        assert!(!crossing.leads_back);
        assert_eq!(departure(&table, "final", "reactor"), None);
    }

    #[test]
    fn a_destination_that_declares_no_entry_for_the_source_has_no_arrival_point() {
        // Заглушки `*_temp`: `lift_temp` выходит в `bar`, но `bar` не называет `lift_temp`.
        let table = table(&[
            level_row(
                "lift_temp",
                [("bar", "none"), ("none", "none"), ("none", "none")],
            ),
            level_row(
                "bar",
                [("none", "none"), ("none", "none"), ("none", "none")],
            ),
        ]);
        assert_eq!(arrival(&table, "bar", "lift_temp"), None);
        assert_eq!(departure(&table, "lift_temp", "bar"), Some(1));
    }

    #[test]
    fn slots_are_matched_by_position_not_by_name_order() {
        // `hall_temp` действительно выходит через слот 1 в `hall`, а приходит через слот 1 из
        // `police_dept`; два поиска нельзя смешивать.
        let table = table(&[level_row(
            "hall_temp",
            [
                ("hall", "police_dept"),
                ("hall", "gigamarket"),
                ("none", "none"),
            ],
        )]);
        assert_eq!(
            arrival(&table, "hall_temp", "police_dept").map(|crossing| crossing.point),
            Some(1)
        );
        assert!(
            !arrival(&table, "hall_temp", "police_dept")
                .expect("arrival")
                .leads_back
        );
        assert_eq!(departure(&table, "hall_temp", "hall"), Some(1));
    }

    /// Замыкания `is_shipped` в `resolve_exit` ниже всегда принимают `china_town`/`h_house` и
    /// отвергают `mutant_city`: так в корпусе у `LevelTable::playable` неотгруженные строки Power
    /// of Law названы, но отсутствуют.
    fn only_ships(names: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |name| names.contains(&name)
    }

    #[test]
    fn a_none_slot_resolves_to_no_exit() {
        let table = table(&[level_row(
            "h_house",
            [
                ("china_town", "china_town"),
                ("none", "none"),
                ("none", "none"),
            ],
        )]);
        assert_eq!(
            resolve_exit(&table, "h_house", 2, only_ships(&["china_town"])),
            ExitOutcome::NoExit
        );
    }

    #[test]
    fn an_out_of_range_slot_resolves_to_no_exit() {
        let table = table(&[level_row(
            "h_house",
            [
                ("china_town", "china_town"),
                ("none", "none"),
                ("none", "none"),
            ],
        )]);
        // Слоты 1..=8; 0 и 9 вне диапазона, а не оборачиваются в слот 1.
        assert_eq!(
            resolve_exit(&table, "h_house", 0, only_ships(&["china_town"])),
            ExitOutcome::NoExit
        );
        assert_eq!(
            resolve_exit(&table, "h_house", 9, only_ships(&["china_town"])),
            ExitOutcome::NoExit
        );
    }

    #[test]
    fn a_level_absent_from_the_table_resolves_to_no_exit() {
        let table = table(&[level_row(
            "h_house",
            [
                ("china_town", "china_town"),
                ("none", "none"),
                ("none", "none"),
            ],
        )]);
        assert_eq!(
            resolve_exit(&table, "not_a_level", 1, only_ships(&["china_town"])),
            ExitOutcome::NoExit
        );
    }

    #[test]
    fn an_exit_into_unshipped_data_is_reported_and_not_an_arrival() {
        let table = table(&[level_row(
            "h_house",
            [("mutant_city", "none"), ("none", "none"), ("none", "none")],
        )]);
        assert_eq!(
            resolve_exit(&table, "h_house", 1, only_ships(&["h_house"])),
            ExitOutcome::UnshippedDestination("mutant_city".to_owned())
        );
    }

    #[test]
    fn a_two_way_exit_arrives_with_a_crossing_that_leads_back() {
        let table = table(&[
            level_row(
                "h_house",
                [
                    ("china_town", "china_town"),
                    ("none", "none"),
                    ("none", "none"),
                ],
            ),
            level_row(
                "china_town",
                [
                    ("freezone", "freezone"),
                    ("h_house", "h_house"),
                    ("none", "none"),
                ],
            ),
        ]);
        let outcome = resolve_exit(&table, "h_house", 1, only_ships(&["h_house", "china_town"]));
        assert_eq!(
            outcome,
            ExitOutcome::Arrives {
                destination: "china_town".to_owned(),
                crossing: Some(Crossing {
                    point: 2,
                    leads_back: true,
                }),
            }
        );
    }

    #[test]
    fn an_exit_whose_destination_declares_no_entry_arrives_with_no_crossing() {
        // `lift_temp` -> `bar`: `bar` не называет `lift_temp` ни в одном `entry_N` (шаблон шипнутых
        // заглушек `*_temp`), так что на `bar` камере не на что целиться, хотя карта грузится.
        let table = table(&[
            level_row(
                "lift_temp",
                [("bar", "none"), ("none", "none"), ("none", "none")],
            ),
            level_row(
                "bar",
                [("none", "none"), ("none", "none"), ("none", "none")],
            ),
        ]);
        let outcome = resolve_exit(&table, "lift_temp", 1, only_ships(&["lift_temp", "bar"]));
        assert_eq!(
            outcome,
            ExitOutcome::Arrives {
                destination: "bar".to_owned(),
                crossing: None,
            }
        );
    }

    // `shared_joint_mask` — накопитель `sub_566740`, оба отказа и само И. Мутант с `|=` вместо `&=`
    // обязан здесь умереть: различающая пара `[0x1, 0x2]` (И даёт `0`, ИЛИ `0x3`) и `[0x1, 0x0]` (И
    // `0`, ИЛИ `0x1`).

    #[test]
    fn one_body_on_a_crossing_hex_names_that_crossing() {
        assert_eq!(shared_joint_mask([0x4]), Some(0x4));
    }

    #[test]
    fn the_whole_party_has_to_share_one_crossing() {
        assert_eq!(shared_joint_mask([0x2, 0x2, 0x2]), Some(0x2));
        // Один член на ДРУГОМ переходе: И даёт 0, а ИЛИ сказало бы `0x3`.
        assert_eq!(shared_joint_mask([0x1, 0x2]), None);
        // Один член вовсе вне участка (`Joint:0x0`) — тот же отказ; именно про этот случай отчёт
        // живого прогона («довёл ОДНОГО бойца до стыка»).
        assert_eq!(shared_joint_mask([0x1, 0x0]), None);
        assert_eq!(shared_joint_mask([0x0]), None);
    }

    #[test]
    fn an_empty_party_can_never_leave() {
        // `edi` ни с чем не объединяется через И и остаётся `-1`: `0x56697b cmp edi, -1 / je`.
        assert_eq!(shared_joint_mask(std::iter::empty()), None);
        // ...и собственный часовой накопителя отвергается, даже если маска правда вся из единиц.
        assert_eq!(shared_joint_mask([u32::MAX, u32::MAX]), None);
    }

    // `slots_of_mask`: бит N-1 — слот N, и всё выше SLOTS слотом не является.

    #[test]
    fn a_bit_maps_to_its_one_based_slot() {
        assert_eq!(slots_of_mask(0x1).collect::<Vec<_>>(), [1]);
        assert_eq!(slots_of_mask(0x20).collect::<Vec<_>>(), [6]);
        assert_eq!(slots_of_mask(0x80).collect::<Vec<_>>(), [8]);
    }

    #[test]
    fn several_bits_come_out_lowest_first_and_bits_past_the_table_are_dropped() {
        assert_eq!(slots_of_mask(0x1 | 0x8).collect::<Vec<_>>(), [1, 4]);
        // `SLOTS` = 8, поэтому бит 8 (`0x100`) не называет колонки `levels.txt`.
        assert_eq!(slots_of_mask(0x100).count(), 0);
        assert_eq!(slots_of_mask(0x100 | 0x2).collect::<Vec<_>>(), [2]);
        assert_eq!(slots_of_mask(0).count(), 0);
    }
}
