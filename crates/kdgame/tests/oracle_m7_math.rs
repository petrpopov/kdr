//! Дифф-оракл арифметики M7: порт против ТОГО, ЧТО СЧИТАЕТ ОРИГИНАЛ.
//!
//! Тот же принцип, что и в `oracle_m6_math.rs`: таблицы в `crates/kdgame/oracle/gold/` сняты
//! ИСПОЛНЕНИЕМ байтов `kdgame.exe` (`tools/emu_oracle.py` + `tools/gen_gold_m7.py`), а не нашим
//! чтением дизассемблера. Сравнение бит-в-бит, без эпсилона.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_m7.py`.
//!
//! Что покрыто и чего покрыть НЕЛЬЗЯ. Из семи модулей вехи арифметику несут два:
//! [`kdgame::logic::hit_zone`] и вероятность попадания в [`kdgame::logic::attack`]. Остальные
//! пять (`ai_table`, `ai_node`, `alignment`, `panic`, `hidden_movement`) — поведение, таблицы и
//! переходы состояний; исполнять там нечего, и эмулятор к ним не прикладывается. Единственный
//! оставшийся кандидат — `sub_57FEE0` (выбор состояния паники): он читает загруженную таблицу
//! через указатель, поэтому потребует раскладки её памяти вручную; не сделано.

use kdgame::logic::attack;
use kdgame::logic::hit_zone;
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

/// `sub_584AF0`: какой код зоны даёт каждый бросок.
///
/// Сетка содержит ОБЕ стороны каждой из трёх границ, снятые с точностью до одного ulp, поэтому
/// расхождение в строгости сравнения или перепутанный порядок кодов `1, 3, 4, 2` здесь не
/// выживают.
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
///
/// Без этого предыдущий тест прошёл бы и на таблице, где все строки дают один код — ровно та
/// вырожденная таблица, которую первый заход генератора и снял, положив бросок не в тот кадр.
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
///
/// Именно от этой функции зависит короткое замыкание `attack::hits`: «100% попадает без броска»
/// верно ровно потому, что `100 * 0.01f` даёт РОВНО `1.0f`, и таблица это исполнением
/// подтверждает.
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
