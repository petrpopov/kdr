//! Дифф-оракл ЗАГРУЗОЧНОЙ ПОЛОСЫ: порт против того, что оригинал РЕАЛЬНО считает.
//!
//! Таблицы в `crates/kdgame/oracle/gold/` сняты ИСПОЛНЕНИЕМ байтов `kdgame.exe`
//! (`tools/emu_oracle.py` + `tools/gen_gold_load_progress.py`), а не нашим чтением
//! дизассемблера — `crates/kdgame/oracle/EMULATOR-ORACLE.md`.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_load_progress.py`.
//!
//! | таблица | оригинал | что доказано |
//! |---|---|---|
//! | `load_progress_stores.tsv` | плиты записи `sub_41C210` | одно число ложится в ДВА слота: `to` предыдущей пары и `from` следующей |
//! | `load_progress_phase_range.tsv` | восемь плит `sub_41EF70` + тело `sub_46B860` | какую пару берёт каждая фаза, включая shipped-баг эффектов |
//! | `load_progress_position.tsv` | тело `sub_46B7C0` | `from + f·(to−from)`, БЕЗ зажима, и та же формула для половины `0.5→1.0` |
//! | `load_progress_fill.tsv` | арифметика `sub_475090` | пиксель правого края: одинарная точность и `cvttss2si` |
//! | `spawn_bar_step.tsv` | `sub_510530`, события 4 и 3 | шаг спавн-бара и накопление доли |
//!
//! Сравнение — БИТ В БИТ (`to_bits`), как во всех соседних ораклах: эпсилон спрятал бы ровно ту
//! ошибку, ради которой всё и делается. На каждый дифф стоит второй тест «сетка не вырождена»:
//! таблица, снятая неверно, выглядит как зелёный оракл (ловушка `gen_gold_m7.py`).

use kdgame::level::load_progress::{
    fill_width, logic_position, position_in, LoadProgressRanges, LoadStage, ProgressRect, SpawnBar,
    LOADPROGRESS_KEYS,
};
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

fn integer(row: &[String], column: usize) -> i32 {
    row[column]
        .parse()
        .unwrap_or_else(|error| panic!("колонка {column} = {:?}: {error}", row[column]))
}

/// В TSV `f32` лежит как СЫРЫЕ БАЙТЫ little-endian (`struct.pack('<f').hex()`), поэтому слово
/// переворачивается.
fn float(row: &[String], column: usize) -> f32 {
    let bits = u32::from_str_radix(&row[column], 16)
        .unwrap_or_else(|error| panic!("колонка {column} = {:?}: {error}", row[column]));
    f32::from_bits(bits.swap_bytes())
}

/// Шипнутый `Scripts/loadprogress.txt` `[ДАН]` — те же девять чисел, что кладёт генератор.
const SHIPPED: [f32; 9] = [0.0, 0.1, 0.2, 0.22, 0.27, 0.37, 0.385, 0.4, 0.5];

/// Пробный набор генератора: у каждого ключа СВОЁ значение, поэтому «какую пару взяла фаза»
/// нельзя перепутать ни с одной другой.
const PROBE: [f32; 9] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0];

/// Собрать файл из девяти чисел и прогнать его через настоящий читатель порта.
fn ranges_of(values: [f32; 9]) -> LoadProgressRanges {
    let text: String = LOADPROGRESS_KEYS
        .iter()
        .zip(values)
        .map(|(key, value)| format!("{key}\t{value:?}\r\n"))
        .collect();
    LoadProgressRanges::parse("loadprogress.txt", text.as_bytes()).expect("parse")
}

#[test]
fn the_tables_hex_is_little_endian_bytes() {
    let row = ["0000803f".to_owned()];
    assert_eq!(float(&row, 0), 1.0);
    let row = ["000080bf".to_owned()];
    assert_eq!(float(&row, 0), -1.0);
}

/// ⭐ Ради чего таблица: `sub_41C210` пишет КАЖДОЕ прочитанное число в ДВА слота. Проверено
/// отравлением глобала и прогоном плиты — изменившиеся слоты и лежат в колонке `slots`.
#[test]
fn each_middle_key_lands_in_two_overlapping_slots() {
    let rows = gold("load_progress_stores.tsv");
    let ranges = ranges_of(SHIPPED);
    let table = ranges.table();
    let mut executed = 0usize;
    for row in &rows {
        let key = row[0].as_str();
        let index = LOADPROGRESS_KEYS
            .iter()
            .position(|name| *name == key)
            .unwrap_or_else(|| panic!("оригинал спрашивает ключ {key:?}, которого нет у порта"));
        let value = float(row, 3);
        assert_eq!(
            value.to_bits(),
            SHIPPED[index].to_bits(),
            "{key}: генератор снимался не на шипнутом числе"
        );
        assert_eq!(
            float(row, 4).to_bits(),
            value.to_bits(),
            "{key}: плита положила не то, что ей дали"
        );
        let slots: Vec<usize> = row[5]
            .split(',')
            .map(|slot| usize::from_str_radix(slot.trim_start_matches("0x"), 16).expect("смещение"))
            .map(|offset| offset / 4)
            .collect();
        if row[2] == "executed" {
            executed += 1;
            assert_eq!(slots.len(), 2, "{key}: средний ключ обязан писаться ДВАЖДЫ");
            assert_eq!(
                slots,
                [2 * index - 1, 2 * index],
                "{key}: слоты `to` предыдущей пары и `from` следующей"
            );
        } else {
            assert_eq!(slots.len(), 1, "{key}: крайний ключ пишется один раз");
        }
        for slot in slots {
            assert_eq!(
                table[slot].to_bits(),
                value.to_bits(),
                "{key}: порт положил в слот {slot} не то число"
            );
        }
    }
    assert_eq!(
        executed, 7,
        "исполнены обязаны быть все семь средних ключей -- иначе таблица вырождена"
    );
    assert_eq!(rows.len(), 9, "ключей в файле девять");
}

/// ⛔ Shipped-баг: фаза эффектов берёт диапазон КЭША. Держится ИСПОЛНЕНИЕМ восьми плит
/// `sub_41EF70`, а не нашим чтением `0x41FB3F`.
#[test]
fn every_phase_takes_the_range_the_original_gives_it() {
    let rows = gold("load_progress_phase_range.tsv");
    assert_eq!(rows.len(), 16, "два набора по восемь фаз");
    let mut effects_saw_cache = 0usize;
    for row in &rows {
        let ranges = match row[0].as_str() {
            "shipped" => ranges_of(SHIPPED),
            "probe" => ranges_of(PROBE),
            other => panic!("неизвестный набор {other:?}"),
        };
        let stage = *LoadStage::ALL
            .iter()
            .find(|stage| stage.str_res_key() == row[1])
            .unwrap_or_else(|| panic!("порт не знает фазу {:?}", row[1]));
        assert_eq!(
            format!("{:#x}", stage.range_slab_va()),
            row[2],
            "{}: адрес плиты",
            row[1]
        );
        let expected = (float(row, 3), float(row, 4));
        let actual = ranges.range(stage);
        assert_eq!(
            (actual.0.to_bits(), actual.1.to_bits()),
            (expected.0.to_bits(), expected.1.to_bits()),
            "{} ({}): порт {actual:?}, оригинал {expected:?}",
            row[1],
            row[0]
        );
        if stage == LoadStage::Effects {
            let cache = ranges.range(LoadStage::Cache);
            assert_eq!(
                (actual.0.to_bits(), actual.1.to_bits()),
                (cache.0.to_bits(), cache.1.to_bits()),
                "эффекты обязаны брать пару КЭША -- это shipped-баг, а не опечатка"
            );
            assert_ne!(
                (actual.0.to_bits(), actual.1.to_bits()),
                (ranges.pair(5).0.to_bits(), ranges.pair(5).1.to_bits()),
                "своя пара (0.37, 0.385) не используется нигде"
            );
            effects_saw_cache += 1;
        }
    }
    assert_eq!(effects_saw_cache, 2, "баг проверен на ОБОИХ наборах");
}

/// ⚠️ Проверка САМОЙ таблицы: на пробном наборе все девять чисел различны, поэтому пара
/// эффектов не может совпасть с парой кэша «по совпадению значений».
#[test]
fn the_probe_set_makes_the_borrowed_range_unambiguous() {
    let rows = gold("load_progress_phase_range.tsv");
    let probe: Vec<&Vec<String>> = rows.iter().filter(|row| row[0] == "probe").collect();
    assert_eq!(probe.len(), 8);
    let pairs: Vec<(u32, u32)> = probe
        .iter()
        .map(|row| (float(row, 3).to_bits(), float(row, 4).to_bits()))
        .collect();
    // Восемь фаз, но РАЗНЫХ пар только семь: эффекты и кэш делят одну.
    let mut distinct = pairs.clone();
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(
        distinct.len(),
        7,
        "на различимых числах у восьми фаз обязано быть семь разных пар"
    );
    assert_eq!(pairs[5], pairs[7], "эффекты == кэш");
    assert_eq!(
        pairs[5],
        (8.0_f32.to_bits(), 9.0_f32.to_bits()),
        "пара кэша на пробном наборе -- (cache, end)"
    );
    assert_ne!(
        pairs[5],
        (6.0_f32.to_bits(), 7.0_f32.to_bits()),
        "своей парой (effects, sounds) фаза эффектов не пользуется"
    );
}

/// `позиция = from + f·(to − from)`, бит в бит, на всех восьми фазах и на половине `0.5→1.0`.
#[test]
fn the_position_is_the_originals_lerp_bit_for_bit() {
    let rows = gold("load_progress_position.tsv");
    assert!(!rows.is_empty());
    let ranges = ranges_of(SHIPPED);
    let mut logic_rows = 0usize;
    for row in &rows {
        let (from, to, step) = (float(row, 1), float(row, 2), float(row, 3));
        let expected = float(row, 4);
        let actual = position_in(from, to, step);
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "{}: from {from}, to {to}, доля {step} -> порт {actual}, оригинал {expected}",
            row[0]
        );
        if row[0] == "logic_half" {
            logic_rows += 1;
            assert_eq!(
                (from.to_bits(), to.to_bits()),
                (0.5_f32.to_bits(), 1.0_f32.to_bits()),
                "половина логики -- константа sub_54F320(0.5, 1.0)"
            );
            let half = logic_position(step);
            assert_eq!(half.to_bits(), expected.to_bits(), "logic_position({step})");
        } else {
            let stage = *LoadStage::ALL
                .iter()
                .find(|stage| stage.str_res_key() == row[0])
                .unwrap_or_else(|| panic!("порт не знает фазу {:?}", row[0]));
            let through_reader = ranges.position(stage, step);
            assert_eq!(
                through_reader.to_bits(),
                expected.to_bits(),
                "{} через читателя файла",
                row[0]
            );
        }
    }
    assert_eq!(logic_rows, 7, "вторая половина обязана быть в сетке");
}

/// ⚠️ Проверка САМОЙ сетки: без строк ЗА пределами `[0, 1]` таблица приняла бы порт с зажимом.
#[test]
fn the_position_grid_leaves_the_unit_interval_on_both_sides() {
    let rows = gold("load_progress_position.tsv");
    let below = rows.iter().filter(|row| float(row, 4) < 0.0).count();
    let above = rows
        .iter()
        .filter(|row| {
            let (from, to) = (float(row, 1), float(row, 2));
            float(row, 4) > to.max(from)
        })
        .count();
    assert!(
        below > 0,
        "нет ни одной отрицательной позиции -- зажим не проверяется"
    );
    assert!(above > 0, "нет ни одной позиции выше верха диапазона");
}

fn rect_of(left: i32, width: i32) -> ProgressRect {
    ProgressRect {
        left,
        top: 0,
        right: left + width,
        bottom: 0,
    }
}

/// Пиксель правого края заливки — `cvttss2si((float)ширина · доля + (float)left)`.
#[test]
fn the_fill_pixel_is_the_originals_bit_for_bit() {
    let rows = gold("load_progress_fill.tsv");
    assert!(!rows.is_empty());
    for row in &rows {
        let (left, width) = (integer(row, 0), integer(row, 1));
        let value = float(row, 2);
        let expected = integer(row, 3);
        let rect = rect_of(left, width);
        assert_eq!(rect.width(), width);
        assert_eq!(
            fill_width(rect, value),
            expected,
            "left {left}, ширина {width}, доля {value}"
        );
    }
}

/// ⚠️ Три проверки САМОЙ сетки: без них таблица приняла бы порт на `f64`, порт с округлением
/// вниз и порт с насыщающим `as i32`.
#[test]
fn the_fill_grid_separates_single_precision_truncation_and_overflow() {
    let rows = gold("load_progress_fill.tsv");
    let mut negative = 0usize;
    let mut indefinite = 0usize;
    let mut wide_disagrees = 0usize;
    let mut fractional_negative = 0usize;
    for row in &rows {
        let (left, width) = (integer(row, 0), integer(row, 1));
        let value = float(row, 2);
        let expected = integer(row, 3);
        if expected < 0 {
            negative += 1;
        }
        if expected == i32::MIN {
            indefinite += 1;
        }
        let exact = f64::from(width) * f64::from(value) + f64::from(left);
        if exact.fract() != 0.0 && exact < 0.0 {
            // Усечение к нулю против округления вниз: они здесь дают РАЗНЫЕ пиксели.
            assert_ne!(expected, exact.floor() as i32, "округление вниз прошло бы");
            fractional_negative += 1;
        }
        if (-2_147_483_648.0..2_147_483_648.0).contains(&exact) && exact as i32 != expected {
            wide_disagrees += 1;
        }
    }
    assert!(
        negative > 0,
        "нет отрицательных результатов -- а они достижимы"
    );
    assert!(
        indefinite > 0,
        "нет строк переполнения -- насыщающий `as i32` прошёл бы"
    );
    assert!(
        fractional_negative > 0,
        "нет отрицательного дробного результата -- усечение к нулю не проверяется"
    );
    assert!(
        wide_disagrees > 0,
        "нет строк, где f64 даёт другой пиксель -- одинарная точность не проверяется"
    );
}

/// Вторая половина, путь свежего уровня: шаг спавн-бара и накопление доли.
#[test]
fn the_spawn_bar_step_is_the_originals_bit_for_bit() {
    let rows = gold("spawn_bar_step.tsv");
    assert!(!rows.is_empty());
    let mut infinite = 0usize;
    let mut negative = 0usize;
    for row in &rows {
        let (start, end) = (float(row, 0), float(row, 1));
        let total = integer(row, 2)
            .wrapping_add(integer(row, 3))
            .wrapping_add(integer(row, 4))
            .wrapping_add(integer(row, 5));
        let mut bar = SpawnBar::new(start, end);
        bar.set_total(total);
        assert_eq!(
            bar.step().to_bits(),
            float(row, 6).to_bits(),
            "шаг: {start}..{end}, всего {total}"
        );
        assert_eq!(
            bar.spawned().to_bits(),
            float(row, 7).to_bits(),
            "первое существо"
        );
        assert_eq!(
            bar.spawned().to_bits(),
            float(row, 8).to_bits(),
            "второе существо"
        );
        if bar.step().is_infinite() {
            infinite += 1;
        }
        if bar.step() < 0.0 {
            negative += 1;
        }
    }
    // ⚠️ Проверка сетки: и деление на ноль, и отрицательный итог обязаны быть в таблице —
    // проверок у оригинала нет ни одной, и порт не смеет их добавить.
    assert!(infinite > 0, "нет строки с нулевым итогом");
    assert!(negative > 0, "нет строки с отрицательным итогом");
    assert_eq!(
        SpawnBar::RANGE,
        (0.1, 0.9),
        "шипнутый диапазон спавн-бара из sub_50C4C0"
    );
    assert_eq!(logic_position(SpawnBar::RANGE.0), 0.55);
    assert_eq!(logic_position(SpawnBar::RANGE.1), 0.95);
}
