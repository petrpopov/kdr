//! Дифф-оракл СУММЫ РЕЗИСТА: порт против того, что считает оригинал.
//!
//! Тот же принцип, что в `oracle_m6_math.rs` и `oracle_m7_math.rs`: таблицы в
//! `crates/kdgame/oracle/gold/` сняты ИСПОЛНЕНИЕМ байтов `kdgame.exe`
//! (`tools/emu_oracle.py` + `tools/gen_gold_implants.py`), а не нашим чтением дизассемблера.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_implants.py`.
//!
//! # Что здесь доказывается исполнением
//!
//! Три геттера резиста оригинала — `sub_5166E0` (шок), `sub_516480` (пламя), `sub_516410`
//! (электричество) — по три инструкции каждый:
//!
//! ```text
//! sub_5166E0:  mov eax, [ecx+0x5C] ; add eax, [ecx+0x3C] ; ret
//! sub_516480:  mov eax, [ecx+0x60] ; add eax, [ecx+0x40] ; ret
//! sub_516410:  mov eax, [ecx+0x64] ; add eax, [ecx+0x44] ; ret
//! ```
//!
//! Ни зажима сверху, ни зажима снизу, ни насыщения — обычное 32-битное сложение со знаком.
//! Это ровно то, на чём стоит сценарий «электрический удар ЛЕЧИТ»: у `motty` база `100`
//! плюс `electric_implant` `+90` даёт `190`, а `damage::resisted` зажима тоже не имеет,
//! и множитель уходит в `-0.90`. Таблица накрывает всю область ЗА `100`, поэтому появление
//! зажима в порте здесь не выживет.
//!
//! [`kdgame::logic::implants::Bonuses::resistances`] — единственное место порта, где эта
//! сумма считается.

use kdgame::logic::implants::Bonuses;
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

/// Собрать `Bonuses` с единственным ненулевым вкусом — так, как их собрал бы
/// [`Bonuses::from_worn`] из одной надетой вещи.
fn bonuses_for(flavour: &str, bonus: i32) -> Bonuses {
    let mut bonuses = Bonuses::default();
    match flavour {
        "shock" => bonuses.shock = bonus,
        "flame" => bonuses.flame = bonus,
        "electric" => bonuses.electric = bonus,
        other => panic!("неизвестный вкус резиста {other:?}"),
    }
    bonuses
}

/// Сумма «база + снаряжение» в порте обязана совпасть с суммой оригинала на каждой точке.
#[test]
fn the_resistance_sum_matches_the_original_exactly() {
    let rows = gold("implant_resistance_sum.tsv");
    assert!(!rows.is_empty(), "таблица сумм резиста пуста");
    for row in &rows {
        let flavour = row[0].as_str();
        let base: i32 = row[1].parse().expect("база");
        let bonus: i32 = row[2].parse().expect("бонус");
        let expected: i32 = row[3].parse().expect("сумма");

        let bonuses = bonuses_for(flavour, bonus);
        let resistances = match flavour {
            "shock" => bonuses.resistances(base, 0, 0).shock,
            "flame" => bonuses.resistances(0, 0, base).flame,
            "electric" => bonuses.resistances(0, base, 0).electric,
            other => panic!("неизвестный вкус резиста {other:?}"),
        };
        assert_eq!(
            resistances, expected,
            "{flavour}: база {base} + бонус {bonus}: оригинал даёт {expected}, порт {resistances}"
        );
    }
}

/// Сетка обязана РЕАЛЬНО заходить за `100` — иначе предыдущий тест прошёл бы и на порте
/// с зажимом, ради отсутствия которого всё и снималось.
#[test]
fn the_grid_actually_reaches_past_full_immunity() {
    let rows = gold("implant_resistance_sum.tsv");
    let past_hundred = rows
        .iter()
        .filter(|row| row[3].parse::<i32>().expect("сумма") > 100)
        .count();
    assert!(
        past_hundred >= 20,
        "за 100 должно уходить много точек, а ушло {past_hundred}"
    );
    // И конкретно тот случай, из-за которого модуль существует: `motty` с имплантом.
    let motty = rows
        .iter()
        .find(|row| row[0] == "electric" && row[1] == "100" && row[2] == "90")
        .expect("в таблице обязана быть строка 100 + 90");
    assert_eq!(motty[3], "190", "оригинал не зажимает сумму сотней");
}

/// И отрицательная сторона тоже: сумма уходит ниже нуля, оригинал её не поднимает.
#[test]
fn the_original_does_not_clamp_from_below_either() {
    let rows = gold("implant_resistance_sum.tsv");
    let negative = rows
        .iter()
        .find(|row| row[1] == "0" && row[2] == "-100")
        .expect("в таблице обязана быть строка 0 + (-100)");
    assert_eq!(negative[3], "-100");
}

/// Переполнение `i32`: оригинал молча ЗАВОРАЧИВАЕТ (обычный `add`).
///
/// ⚠️ Порт этого не воспроизводит: `Bonuses::resistances` складывает обычным `+`, и в
/// отладочной сборке (а `cargo test` собирает именно её) такая сумма ПАНИКУЕТ вместо
/// заворачивания. Это расхождение записано, а не замаскировано: в игре оно недостижимо
/// (`people.txt` даёт `0..100`, `equipment.txt` — не больше `+90`), но если порт когда-нибудь
/// начнёт складывать резисты из внешних данных, разница станет наблюдаемой.
///
/// Сам тест проверяет ровно то, что снято исполнением: арифметика оригинала —
/// заворачивающая, а не насыщающая.
#[test]
fn the_original_wraps_on_i32_overflow_where_the_port_would_panic() {
    let rows = gold("implant_resistance_wrap.tsv");
    assert!(!rows.is_empty(), "таблица переполнения пуста");
    for row in &rows {
        let base: i32 = row[1].parse().expect("база");
        let bonus: i32 = row[2].parse().expect("бонус");
        let expected: i32 = row[3].parse().expect("сумма");
        assert_eq!(
            base.wrapping_add(bonus),
            expected,
            "оригинал заворачивает, а не насыщает: {base} + {bonus}"
        );
        assert_ne!(
            base.saturating_add(bonus),
            expected,
            "строка обязана быть той, где насыщение и заворачивание РАСХОДЯТСЯ, \
             иначе она ничего не доказывает"
        );
    }
}
