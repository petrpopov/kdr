//! Дифф-оракл ДВИЖКА СЛОТОВ (M8, блок 3): порт против ТОГО, ЧТО СЧИТАЕТ ОРИГИНАЛ.
//!
//! Тот же принцип, что и в `oracle_m8_trade.rs`/`oracle_m8_math.rs`: таблицы в
//! `crates/kdgame/oracle/gold/` сняты ИСПОЛНЕНИЕМ байтов `kdgame.exe`
//! (`tools/emu_oracle.py` + `tools/gen_gold_m8_slots.py`), а не нашим чтением дизассемблера.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_m8_slots.py`.
//!
//! | таблица | оригинал | что доказано |
//! |---|---|---|
//! | `slots_group_kind.tsv` | `sub_52D0E0` целиком | таблица переходов «тип против группы», включая отказ деньгам и группам > 8 |
//! | `slots_group_worn.tsv` | `sub_52E620` целиком | «надеваемый ли слот» — те же множества типов, урезанные до групп 1, 2, 3, 6 |
//! | `slots_requirements.tsv` | `sub_52CC90` + `sub_52CC20` целиком | какой геттер отвечает за какой тип и что сравнение это `>=` |
//! | `slots_pickup_mp.tsv` | `sub_5275C0` целиком | цена операции: ветка «надеть» + `max(1, ceil(вес))` + `extra` |
//! | `slots_merge.tsv` | `sub_5B2F50` целиком | слипание стопок, включая ЧАСТИЧНОЕ, которое возвращает 0 |
//!
//! Веса лежат в TSV ШЕСТНАДЦАТЕРИЧНЫМ узором `f32`: эпсилон спрятал бы ровно ту ошибку
//! (`ceil` в двойной точности против одинарной, `cvttss2si` против округления), ради которой
//! таблица и снималась.
//!
//! Чего покрыть НЕЛЬЗЯ и почему: `sub_527F80` (главный предикат) уходит в девять вызовов, из
//! которых `sub_520630` — контейнер STL, а `sub_5C3800` читает глобал, которого в образе нет
//! (`.bss`); подделать девять заглушек значило бы доказывать своё чтение, а не байты. Его
//! ПОРЯДОК проверяется обычными тестами `kdgame::logic::slots`, а вся арифметика, на которой он
//! ветвится, — таблицами выше. Разбор `InventorySlots.txt`/`TradeSlots.txt` (`sub_484E50`) — это
//! чтение текста, а не арифметика; его держит `tests/logic_slots.rs` на шипнутых файлах.

use kdgame::logic::slots::{self, EquipCosts, Merge, Source, StrengthGetters, WisdomGetters};
use std::collections::BTreeSet;
use std::path::Path;

fn gold(name: &str) -> Vec<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("oracle/gold")
        .join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .skip(1) // строка заголовка
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

fn f32_from_hex(text: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(text, 16).expect("шестнадцатеричный узор f32"))
}

/// Группа приходит из таблицы знаковой, а оригинал сравнивает её `ja`, то есть БЕЗ знака:
/// `-1` становится `0xFFFFFFFF` и отваливается вместе со всем, что больше восьми.
fn group_of(text: &str) -> usize {
    text.parse::<i32>().expect("группа") as u32 as usize
}

/// ⭐ `sub_52D0E0` (`0x52D0E0`): тип предмета против группы хранилища.
#[test]
fn the_group_predicate_matches_the_original_row_for_row() {
    let rows = gold("slots_group_kind.tsv");
    assert!(!rows.is_empty(), "таблица «тип против группы» пуста");
    for row in &rows {
        let kind: i32 = row[0].parse().expect("kind");
        let group = group_of(&row[1]);
        let helmet = row[2] == "1";
        let expected = row[3] == "1";
        let actual = slots::group_accepts_kind(kind, group, helmet);
        assert_eq!(
            actual, expected,
            "kind={kind} group={} helmet={helmet}: оригинал даёт {expected}, порт {actual}",
            row[1]
        );
    }
}

/// ⭐ `sub_52E620` (`0x52E620`): надеваемый ли слот.
#[test]
fn the_worn_predicate_matches_the_original_row_for_row() {
    let rows = gold("slots_group_worn.tsv");
    assert!(!rows.is_empty(), "таблица «надеваемый ли слот» пуста");
    for row in &rows {
        let kind: i32 = row[0].parse().expect("kind");
        let group = group_of(&row[1]);
        let helmet = row[2] == "1";
        let expected = row[3] == "1";
        let actual = slots::group_is_worn(kind, group, helmet);
        assert_eq!(
            actual, expected,
            "kind={kind} group={} helmet={helmet}",
            row[1]
        );
    }
}

/// Сетка обязана РЕАЛЬНО накрывать все три исхода, иначе первый тест прошёл бы и на
/// вырожденной таблице — ловушка, на которой поймался `gen_gold_m7.py`.
#[test]
fn the_group_table_covers_the_money_the_helmet_and_the_overflow() {
    let rows = gold("slots_group_kind.tsv");
    let value = |kind: &str, group: &str, helmet: &str| {
        rows.iter()
            .find(|row| row[0] == kind && row[1] == group && row[2] == helmet)
            .map(|row| row[3] == "1")
            .unwrap_or_else(|| panic!("нет строки kind={kind} group={group} helmet={helmet}"))
    };
    // Деньги нельзя положить НИКУДА, даже в карман.
    for group in ["4", "5", "7"] {
        assert!(!value("64", group, "0"), "деньги в группу {group}");
    }
    // Шлем и корпус делит один-единственный предикат, и он взаимно исключающий.
    assert!(value("16", "1", "1") && !value("16", "1", "0"));
    assert!(value("16", "2", "0") && !value("16", "2", "1"));
    // Псевдогруппа 8 и всё, что за девяткой, отвергается.
    assert!(!value("16", "8", "1") && !value("16", "9", "1") && !value("16", "-1", "1"));
    // ...и есть хоть что-то принятое, иначе таблица тривиально «всё false».
    let accepted = rows.iter().filter(|row| row[3] == "1").count();
    assert!(accepted > 60, "принятых сочетаний всего {accepted}");
}

/// ⭐ `sub_52CC90` / `sub_52CC20` (`0x52CC90`, `0x52CC20`): требования предмета.
#[test]
fn the_requirements_match_the_original_row_for_row() {
    let rows = gold("slots_requirements.tsv");
    assert!(!rows.is_empty(), "таблица требований пуста");
    for row in &rows {
        let kind: i32 = row[0].parse().expect("kind");
        let wisdom = WisdomGetters {
            common: row[1].parse().expect("sub_53BB60"),
            equipment: row[2].parse().expect("sub_537F40"),
            weapon: row[3].parse().expect("sub_4714D0"),
        };
        let strength = StrengthGetters {
            firearm: row[4].parse().expect("sub_4607D0"),
            grenade: row[5].parse().expect("sub_537B50"),
            armor: row[6].parse().expect("sub_537F70"),
        };
        let stat: i32 = row[7].parse().expect("стат");
        let expect_wisdom = row[8] == "1";
        let expect_strength = row[9] == "1";
        assert_eq!(
            slots::meets_wisdom(stat, kind, wisdom),
            expect_wisdom,
            "интеллект: kind={kind} stat={stat} getters={wisdom:?}"
        );
        assert_eq!(
            slots::meets_strength(stat, kind, strength),
            expect_strength,
            "сила: kind={kind} stat={stat} getters={strength:?}"
        );
    }
}

/// Какой геттер отвечает за какой тип — то, что легче всего перепутать: `1` и `4` берут
/// интеллект из ОДНОГО поля, `32` и `1024` из другого, а `8`, `256`, `512` из третьего.
#[test]
fn each_type_reads_its_own_getter() {
    let rows = gold("slots_requirements.tsv");
    // Строка, где геттеры различаются, а стата хватает ровно на один из них.
    let probe = |kind: &str, stat: &str| -> Option<(bool, bool)> {
        rows.iter()
            .find(|row| {
                row[0] == kind
                    && row[7] == stat
                    && row[1] == "10"
                    && row[2] == "20"
                    && row[3] == "30"
            })
            .map(|row| (row[8] == "1", row[9] == "1"))
    };
    // стат 15: хватает на 10 (`sub_53BB60`), не хватает на 20 и 30.
    assert_eq!(
        probe("1", "15").map(|p| p.0),
        Some(true),
        "огнестрел -> 53BB60"
    );
    assert_eq!(
        probe("4", "15").map(|p| p.0),
        Some(true),
        "граната -> 53BB60"
    );
    assert_eq!(
        probe("8", "15").map(|p| p.0),
        Some(false),
        "имплант -> 537F40"
    );
    assert_eq!(probe("256", "15").map(|p| p.0), Some(false));
    assert_eq!(probe("512", "15").map(|p| p.0), Some(false));
    assert_eq!(probe("32", "15").map(|p| p.0), Some(false), "32 -> 4714D0");
    assert_eq!(probe("1024", "15").map(|p| p.0), Some(false));
    // Тип, которого нет ни в одном переключателе, не требует НИЧЕГО.
    assert_eq!(
        probe("2", "15"),
        Some((true, true)),
        "патроны ничего не требуют"
    );
    assert_eq!(probe("64", "15"), Some((true, true)), "деньги тоже");
}

/// ⭐ `sub_5275C0` (`0x5275C0`): цена операции в очках хода, бит-в-бит.
#[test]
fn the_move_point_cost_matches_the_original_row_for_row() {
    let rows = gold("slots_pickup_mp.tsv");
    assert!(!rows.is_empty(), "таблица цены пуста");
    for row in &rows {
        let source = match row[0].as_str() {
            "0" => Source::Ground,
            "1" => Source::Held,
            "2" => Source::SkipMovePoints,
            other => panic!("неизвестный источник {other}"),
        };
        let group: usize = row[1].parse().expect("группа");
        let kind: i32 = row[2].parse().expect("kind");
        let equip: i32 = row[3].parse().expect("цена надевания");
        let weight = f32_from_hex(&row[4]);
        let extra = row[5] == "1";
        let expected: i32 = row[6].parse().expect("цена");
        let costs = EquipCosts {
            wear_armor: equip,
            take_in_hands: equip,
            implant: equip,
        };
        let actual = slots::mp_cost(source, group, kind, weight, costs, extra);
        assert_eq!(
            actual, expected,
            "source={} group={group} kind={kind} equip={equip} weight={weight} extra={extra}: \
             оригинал даёт {expected}, порт {actual}",
            row[0]
        );
    }
}

/// ⚠️ `Source::SkipMovePoints` — это ТРОЙКА первого аргумента, и в цене она ведёт себя как
/// «не с земли»: вес не добавляется. Ветку `a1 == 2` пропускает только `sub_527F80`, и только
/// проверку баланса, а не расчёт.
#[test]
fn only_the_ground_adds_the_weight_and_it_never_costs_less_than_one() {
    let rows = gold("slots_pickup_mp.tsv");
    let value = |source: &str, group: &str, kind: &str, equip: &str, weight: f32, extra: &str| {
        let pattern = format!("{:08x}", weight.to_bits());
        rows.iter()
            .find(|row| {
                row[0] == source
                    && row[1] == group
                    && row[2] == kind
                    && row[3] == equip
                    && row[4] == pattern
                    && row[5] == extra
            })
            .map(|row| row[6].parse::<i32>().expect("цена"))
            .unwrap_or_else(|| panic!("нет строки {source}/{group}/{kind}/{equip}/{weight}"))
    };
    // Невесомый предмет с земли стоит РОВНО ОДНО очко: ноль поднимается до единицы.
    assert_eq!(value("0", "7", "2", "0", 0.0, "0"), 1);
    // Не с земли -- ноль, и ветка «пропустить проверку» тоже ноль.
    assert_eq!(value("1", "7", "2", "0", 28.0, "0"), 0);
    assert_eq!(value("2", "7", "2", "0", 28.0, "0"), 0);
    // Вес округляется ВВЕРХ, а не усекается: 4.999 -> 5, но 5.0 -> 5.
    assert_eq!(value("0", "7", "2", "0", 4.999, "0"), 5);
    assert_eq!(value("0", "7", "2", "0", 5.0, "0"), 5);
    assert_eq!(value("0", "7", "2", "0", 5.001, "0"), 6);
    // Отрицательный вес НЕ даёт минимума в единицу: `cmovne` спасает только точный ноль.
    assert_eq!(value("0", "7", "2", "0", -3.0, "0"), -3);
    assert_eq!(
        value("0", "7", "2", "0", -0.5, "0"),
        1,
        "ceil(-0.5) == -0 -> cvttss2si 0 -> подъём до единицы"
    );
    // `extra` -- ровно +2, ПОСЛЕ всего остального.
    assert_eq!(value("0", "7", "2", "0", 5.0, "1"), 7);
    // Надевание брони: своя цена плюс вес, если она лежала на земле.
    assert_eq!(value("1", "2", "16", "40", 14.0, "0"), 40);
    assert_eq!(value("0", "2", "16", "40", 14.0, "0"), 54);
    // Пара (группа, тип) должна совпасть целиком: та же цена в кармане не берётся.
    assert_eq!(value("1", "7", "16", "40", 14.0, "0"), 0);
}

/// Вес, не влезающий в `i32`, даёт «целую неопределённость», а не насыщение: `cvttss2si`.
#[test]
fn an_impossible_weight_truncates_the_way_the_hardware_does() {
    let rows = gold("slots_pickup_mp.tsv");
    let huge = rows
        .iter()
        .find(|row| {
            row[0] == "0"
                && row[1] == "7"
                && row[2] == "2"
                && row[3] == "0"
                && row[4] == format!("{:08x}", 1e20_f32.to_bits())
                && row[5] == "0"
        })
        .map(|row| row[6].parse::<i32>().expect("цена"))
        .expect("строка с весом 1e20");
    assert_eq!(huge, i32::MIN, "насыщающий `as` в Rust дал бы i32::MAX");
    assert_eq!(
        slots::mp_cost(Source::Ground, 7, 2, 1e20, EquipCosts::default(), false),
        huge
    );
}

/// ⭐ `sub_5B2F50` (`0x5B2F50`): слипание стопок, включая частичное.
#[test]
fn the_stack_merge_matches_the_original_row_for_row() {
    let rows = gold("slots_merge.tsv");
    assert!(!rows.is_empty(), "таблица слипания пуста");
    for row in &rows {
        let source_kind: i32 = row[0].parse().expect("тип источника");
        let dest_kind: i32 = row[1].parse().expect("тип приёмника");
        let same_name = row[2] == "1";
        let cap: i32 = row[3].parse().expect("ёмкость");
        let source_count: i32 = row[4].parse().expect("счётчик источника");
        let dest_count: i32 = row[5].parse().expect("счётчик приёмника");
        let returned = row[6] == "1";
        let new_source: i32 = row[7].parse().expect("новый источник");
        let new_dest: i32 = row[8].parse().expect("новый приёмник");
        let merge: Merge = slots::merge_stacks(
            source_kind,
            dest_kind,
            same_name,
            cap,
            source_count,
            dest_count,
        );
        assert_eq!(
            merge.consumed, returned,
            "возврат: {source_kind}/{dest_kind} same={same_name} cap={cap} \
             {source_count}->{dest_count}"
        );
        assert_eq!(
            (merge.source, merge.dest),
            (new_source, new_dest),
            "счётчики: {source_kind}/{dest_kind} same={same_name} cap={cap} \
             {source_count}->{dest_count}"
        );
    }
}

/// ⚠️ ГЛАВНОЕ, ради чего снималась эта таблица: **частичное слияние возвращает 0, уже изменив
/// оба предмета**. Порт, который принял бы возврат за «ничего не произошло», здесь падает.
#[test]
fn a_partial_merge_returns_zero_and_still_writes_both_counts() {
    let rows = gold("slots_merge.tsv");
    let row = rows
        .iter()
        .find(|row| {
            row[0] == "2" && row[1] == "2" && row[2] == "1" && row[3] == "30" && row[4] == "25"
        })
        .expect("строка частичного слияния");
    assert_eq!(row[6], "0", "оригинал возвращает НОЛЬ");
    assert_eq!(row[7], "15", "источнику осталось 25 - (30 - 20)");
    assert_eq!(row[8], "30", "приёмник дозаполнен до ёмкости");
    assert_eq!(row[9], "2", "и записей счётчика было ДВЕ, а не ноль");

    // Полное слияние возвращает 1 и пишет один раз.
    let full = rows
        .iter()
        .find(|row| {
            row[0] == "2"
                && row[1] == "2"
                && row[2] == "1"
                && row[3] == "30"
                && row[4] == "10"
                && row[5] == "5"
        })
        .expect("строка полного слияния");
    assert_eq!((full[6].as_str(), full[9].as_str()), ("1", "1"));

    // Отказ не пишет ничего.
    let refused = rows
        .iter()
        .find(|row| row[0] == "1" && row[1] == "2" && row[2] == "1" && row[4] == "10")
        .expect("строка отказа по типу");
    assert_eq!((refused[6].as_str(), refused[9].as_str()), ("0", "0"));
}

/// Ровно на границе (`free == count`) слияние ещё ПОЛНОЕ: сравнение `jl`, то есть `free >= n`.
#[test]
fn the_merge_grid_really_contains_all_three_outcomes() {
    let rows = gold("slots_merge.tsv");
    let outcomes: BTreeSet<(&str, &str)> = rows
        .iter()
        .filter(|row| row[0] == "2" && row[1] == "2" && row[2] == "1")
        .map(|row| (row[6].as_str(), row[9].as_str()))
        .collect();
    assert!(outcomes.contains(&("1", "1")), "полное слияние");
    assert!(outcomes.contains(&("0", "2")), "частичное слияние");
    assert!(outcomes.contains(&("0", "0")), "отказ");

    let exact = rows
        .iter()
        .find(|row| {
            row[0] == "2"
                && row[1] == "2"
                && row[2] == "1"
                && row[3] == "30"
                && row[4] == "10"
                && row[5] == "20"
        })
        .expect("строка «ровно впритык»");
    assert_eq!(exact[6], "1", "free == count -- это ещё полное слияние");
    assert_eq!(exact[8], "30");
}

/// Слипаются только ПАТРОНЫ и только одноимённые — обе половины предиката покрыты сеткой.
#[test]
fn nothing_but_matching_ammunition_ever_merges() {
    let rows = gold("slots_merge.tsv");
    for row in &rows {
        let ammo_pair = row[0] == "2" && row[1] == "2";
        let same_name = row[2] == "1";
        if !(ammo_pair && same_name) {
            assert_eq!(row[9], "0", "записей быть не должно: {row:?}");
            assert_eq!(row[6], "0");
        }
    }
    let merged = rows.iter().filter(|row| row[9] != "0").count();
    assert!(
        merged > 8,
        "сетка обязана содержать удачные слияния: {merged}"
    );
}
