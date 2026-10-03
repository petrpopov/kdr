//! Дифф-оракл арифметики: порт против ТОГО, ЧТО СЧИТАЕТ ОРИГИНАЛ.
//!
//! Тот же принцип, что и в `oracle_m6_math.rs`: таблицы в `crates/kdgame/oracle/gold/` сняты
//! ИСПОЛНЕНИЕМ байтов `kdgame.exe` (`tools/emu_oracle.py` + `tools/gen_gold_m7.py`), а не нашим
//! чтением дизассемблера. Сравнение бит-в-бит, без эпсилона.
//!
//! Что покрыто и чего покрыть НЕЛЬЗЯ. Единственный оставшийся кандидат — `sub_57FEE0` (выбор
//! состояния паники): он читает загруженную таблицу через указатель, поэтому потребует раскладки её
//! памяти вручную; не сделано.
//! Что покрыто и чего покрыть НЕЛЬЗЯ: арифметику несут два модуля ([`kdgame::logic::hit_zone`] и
//! вероятность попадания в [`kdgame::logic::attack`]); остальные пять (`ai_table`, `ai_node`,
//! `alignment`, `panic`, `hidden_movement`) — поведение, таблицы и переходы состояний, исполнять
//! там нечего. Единственный кандидат — выбор состояния паники: он читает таблицу через указатель,
//! поэтому потребует ручной раскладки её памяти.

use crate::common::{f32_from_hex, gold};
use kdgame::logic::attack;
use kdgame::logic::hit_zone;

/// `sub_584AF0`: какой код зоны даёт каждый бросок.
/// Сетка содержит ОБЕ стороны каждой из трёх границ с точностью до одного ulp, поэтому расхождение
/// в строгости сравнения или перепутанный порядок кодов `1, 3, 4, 2` не выживают.
#[test]
fn the_hit_zone_code_matches_the_original_bit_for_bit() {
    let rows = gold("hit_zone_of_roll.tsv");
    assert!(!rows.is_empty(), "таблица зон пуста");
    for row in &rows {
        let roll = f32_from_hex(&row[0]);
        let expected: i32 = row[1].parse().expect("код зоны");
        let actual = hit_zone::zone_code(hit_zone::zone_of_roll(roll));
        assert_eq!(
            actual, expected,
            "бросок {roll} ({}): оригинал даёт зону {expected}, порт {actual}",
            row[0]
        );
    }
}

/// Границы из таблицы обязаны РЕАЛЬНО делить сетку на четыре полосы.
#[test]
fn the_zone_table_covers_all_four_codes() {
    let rows = gold("hit_zone_of_roll.tsv");
    let mut seen: Vec<i32> = rows
        .iter()
        .map(|row| row[1].parse().expect("код зоны"))
        .collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(
        seen,
        vec![1, 2, 3, 4],
        "сетка обязана накрыть все четыре зоны"
    );
}

/// `sub_52E700`: процент точности в вероятность.
/// От этой функции зависит короткое замыкание `attack::hits`: «100% попадает без броска» верно
/// ровно потому, что `100 * 0.01f` даёт РОВНО `1.0f`, и таблица это исполнением подтверждает.
#[test]
fn the_hit_probability_matches_the_original_bit_for_bit() {
    let rows = gold("hit_probability.tsv");
    assert!(!rows.is_empty(), "таблица вероятностей пуста");
    for row in &rows {
        let percent: i32 = row[0].parse().expect("процент");
        let expected = f32_from_hex(&row[1]);
        let actual = attack::hit_probability(percent);
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "процент {percent}: оригинал даёт {expected:?} ({}), порт {actual:?} ({:08x})",
            row[1],
            actual.to_bits()
        );
    }
}

/// Сто процентов — это РОВНО единица, снятая с оригинала, а не наше округление.
#[test]
fn a_hundred_percent_is_exactly_one_in_the_original_too() {
    let rows = gold("hit_probability.tsv");
    let hundred = rows
        .iter()
        .find(|row| row[0] == "100")
        .expect("в таблице обязана быть строка на 100%");
    assert_eq!(
        f32_from_hex(&hundred[1]).to_bits(),
        1.0_f32.to_bits(),
        "короткое замыкание attack::hits стоит на этом равенстве"
    );
    // И обратная сторона: 99% РОВНО единицей не является, иначе замыкание срабатывало бы шире,
    // чем в оригинале.
    let ninety_nine = rows
        .iter()
        .find(|row| row[0] == "99")
        .expect("в таблице обязана быть строка на 99%");
    assert_ne!(f32_from_hex(&ninety_nine[1]).to_bits(), 1.0_f32.to_bits());
}
