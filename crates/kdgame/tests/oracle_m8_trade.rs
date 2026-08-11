//! Дифф-оракл арифметики ТОРГОВЛИ (M8, блок 7): порт против ТОГО, ЧТО СЧИТАЕТ ОРИГИНАЛ.
//!
//! Тот же принцип, что и в `oracle_m6_math.rs`/`oracle_m7_math.rs`/`oracle_m8_math.rs`: таблицы в
//! `crates/kdgame/oracle/gold/` сняты ИСПОЛНЕНИЕМ байтов `kdgame.exe` (`tools/emu_oracle.py` +
//! `tools/gen_gold_m8_trade.py`), а не нашим чтением дизассемблера. Сравнение бит-в-бит:
//! множители лежат в TSV ШЕСТНАДЦАТЕРИЧНЫМ узором `f32`, потому что эпсилон спрятал бы ровно ту
//! ошибку (трункация `cvttss2si` против округления), ради которой таблица и снималась.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_m8_trade.py`.
//!
//! Что покрыто:
//!
//! | таблица | оригинал | что доказано |
//! |---|---|---|
//! | `ammo_cost.tsv` | `0x537A20..0x537A47` | цена стопки патронов: `trunc(cost * count / cap)` целиком, включая деление на ноль |
//! | `trade_buy_factor.tsv` | `0x57D4BF..0x57D4D3` и `0x57D4D9..0x57D4E8` | цена покупки; в ветке промаха умножения НЕТ ВОВСЕ, то есть `×1.0` |
//! | `trade_sell_factor.tsv` | `0x57D44F..0x57D463` и `0x57D469..0x57D480` | цена продажи; в ветке промаха `mulss` по `.data`, и это ИСПОЛНЕНИЕМ доказывает `0.7f` |
//!
//! Чего покрыть НЕЛЬЗЯ и почему: `sub_549F40` (ассортимент), `sub_57D830`/`sub_57D900` (чтение
//! таблицы) и `sub_548730` — это `basic_istringstream` и контейнеры STL, десятки `call` и куча;
//! `sub_57D4F0`/`sub_57D790` целиком — поиск по `std::map` через `sub_573A30`. Они проверяются
//! обычными тестами `kdgame::logic::trade` по шипнутым данным.

use kdgame::logic::trade;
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

/// Колонка множителя: либо узор `f32`, либо литерал `miss` — ветка «предмета нет в колонке
/// торговца». Порт обязан отличать эти два случая, а не подставлять «единицу по умолчанию».
fn factor(text: &str) -> Option<f32> {
    (text != "miss").then(|| f32_from_hex(text))
}

/// ⭐ `AmmoThing::GetCost` (`0x537A20`), бит-в-бит.
#[test]
fn the_ammunition_cost_matches_the_original_bit_for_bit() {
    let rows = gold("ammo_cost.tsv");
    assert!(!rows.is_empty(), "таблица цены патронов пуста");
    for row in &rows {
        let basic_cost: i32 = row[0].parse().expect("basic_cost");
        let count: i32 = row[1].parse().expect("count");
        let basic_quality: i32 = row[2].parse().expect("basic_quality");
        let expected: i32 = row[3].parse().expect("цена");
        let actual = trade::ammo_cost(basic_cost, count, basic_quality);
        assert_eq!(
            actual, expected,
            "basic_cost={basic_cost} count={count} basic_quality={basic_quality}: \
             оригинал даёт {expected}, порт {actual}"
        );
    }
}

/// Сетка обязана РЕАЛЬНО накрывать три разных исхода деления, иначе первый тест прошёл бы и на
/// вырожденной таблице — ровно та ловушка, на которой поймался `gen_gold_m7.py`.
#[test]
fn the_ammunition_table_covers_truncation_zero_and_the_integer_indefinite() {
    let rows = gold("ammo_cost.tsv");
    let value = |a: &str, b: &str, c: &str| {
        rows.iter()
            .find(|row| row[0] == a && row[1] == b && row[2] == c)
            .map(|row| row[3].parse::<i32>().expect("цена"))
    };

    // Неполная пачка стоит ДРОБЬ полной, усечённую: 25 за 30 патронов, два патрона -> 1, а не 2.
    assert_eq!(value("25", "2", "30"), Some(1), "trunc(25*2/30) == 1");
    // Один патрон стоит НОЛЬ, и только зажим max(p,1) в sub_57D790 поднимает его до единицы.
    assert_eq!(value("25", "1", "30"), Some(0));
    // Полная пачка стоит ровно свою цену.
    assert_eq!(value("25", "30", "30"), Some(25));
    // Трункация идёт К НУЛЮ, а не вниз: -125/30 = -4.16 -> -4.
    assert_eq!(value("25", "-5", "30"), Some(-4));
    // Деление на ноль -> бесконечность -> cvttss2si -> 0x80000000. Насыщающий `as` в Rust дал бы
    // i32::MAX, то есть ДРУГУЮ функцию.
    assert_eq!(value("25", "1", "0"), Some(i32::MIN));
    assert_eq!(value("25", "0", "0"), Some(i32::MIN), "0/0 -- это NaN");

    let quantized = rows
        .iter()
        .filter(|row| {
            let cost: i32 = row[0].parse().expect("basic_cost");
            let count: i32 = row[1].parse().expect("count");
            let quality: i32 = row[2].parse().expect("basic_quality");
            let price: i32 = row[3].parse().expect("цена");
            quality > 0
                && count > 0
                && (cost as i64 * count as i64) % quality as i64 != 0
                && price != 0
        })
        .count();
    assert!(
        quantized > 50,
        "сетка обязана содержать нацело неделящиеся случаи -- иначе она не отличает трункацию \
         от округления; нашлось {quantized}"
    );
}

/// ⭐ `sub_57D490` (`0x57D490`): цена ПОКУПКИ игроком, обе ветки.
#[test]
fn the_buy_factor_matches_the_original_bit_for_bit() {
    let rows = gold("trade_buy_factor.tsv");
    assert!(!rows.is_empty(), "таблица покупки пуста");
    for row in &rows {
        let base: i32 = row[0].parse().expect("базовая цена");
        let expected: i32 = row[2].parse().expect("цена");
        let actual = trade::buy_factor_apply(base, factor(&row[1]));
        assert_eq!(
            actual, expected,
            "base={base} factor={}: оригинал даёт {expected}, порт {actual}",
            row[1]
        );
    }
}

/// ⭐ `sub_57D420` (`0x57D420`): цена ПРОДАЖИ игроком, обе ветки.
#[test]
fn the_sell_factor_matches_the_original_bit_for_bit() {
    let rows = gold("trade_sell_factor.tsv");
    assert!(!rows.is_empty(), "таблица продажи пуста");
    for row in &rows {
        let base: i32 = row[0].parse().expect("базовая цена");
        let expected: i32 = row[2].parse().expect("цена");
        let actual = trade::sell_factor_apply(base, factor(&row[1]));
        assert_eq!(
            actual, expected,
            "base={base} factor={}: оригинал даёт {expected}, порт {actual}",
            row[1]
        );
    }
}

/// ⭐ Главное, ради чего снималась третья таблица: константа `0.7f` доказана ИСПОЛНЕНИЕМ ветки
/// промаха, а не чтением байтов по `0x684B14`.
///
/// И асимметрия двух промахов — тоже: у покупки инструкции умножения НЕТ ВОВСЕ (`×1.0`), у
/// продажи она есть и читает `.data`. Порт, у которого обе ветки одинаковы, здесь падает.
#[test]
fn a_missing_item_sells_at_zero_point_seven_and_buys_at_one() {
    let sell = gold("trade_sell_factor.tsv");
    let buy = gold("trade_buy_factor.tsv");
    let miss = |rows: &[Vec<String>], base: &str| {
        rows.iter()
            .find(|row| row[0] == base && row[1] == "miss")
            .map(|row| row[2].parse::<i32>().expect("цена"))
            .unwrap_or_else(|| panic!("в таблице обязана быть строка промаха для base={base}"))
    };

    assert_eq!(miss(&sell, "450"), 315, "450 * 0.7f == 315");
    assert_eq!(miss(&sell, "8000"), 5600);
    assert_eq!(
        miss(&sell, "1"),
        0,
        "trunc(1 * 0.7f) == 0, зажим лежит выше"
    );
    assert_eq!(miss(&buy, "450"), 450, "у покупки промах -- это ровно ×1.0");
    assert_eq!(miss(&buy, "8000"), 8000);

    // ...и константа, которую порт держит как литерал, — та самая.
    assert_eq!(
        trade::DEFAULT_SELL_FACTOR.to_bits(),
        0x3F33_3333,
        "0x684B14 = 33 33 33 3f"
    );
    for base in [450, 8000, 1, 0, -450] {
        assert_eq!(
            trade::sell_factor_apply(base, None),
            miss(&sell, &base.to_string()),
            "порт обязан считать промах так же, как его посчитал оригинал"
        );
    }
}

/// Ветка промаха покупки — это НЕ тождество: проход через `f32` и обратно теряет младшие биты.
///
/// Утверждение «множителя нет, значит ничего не происходит» тут ложно, и таблица это держит:
/// `2^24 + 1` возвращается как `2^24`, а `i32::MAX` — как `0x80000000`.
#[test]
fn the_buy_miss_branch_is_a_round_trip_through_f32_and_not_the_identity() {
    let rows = gold("trade_buy_factor.tsv");
    let miss = |base: &str| {
        rows.iter()
            .find(|row| row[0] == base && row[1] == "miss")
            .map(|row| row[2].parse::<i32>().expect("цена"))
            .unwrap_or_else(|| panic!("нет строки промаха для base={base}"))
    };
    assert_eq!(miss("16777215"), 16_777_215);
    assert_eq!(miss("16777216"), 16_777_216);
    assert_eq!(miss("16777217"), 16_777_216, "младший бит теряется");
    assert_eq!(miss("2147483647"), i32::MIN);
    for base in [16_777_215, 16_777_216, 16_777_217, i32::MAX] {
        assert_eq!(trade::buy_factor_apply(base, None), miss(&base.to_string()));
    }
}

/// Сетки множителей обязаны быть ШИПНУТЫМИ, а не круглыми числами: обе таблицы строятся по
/// различным полям ячеек `traders.txt`, и если генератор однажды подставит выдуманный набор,
/// это заметно здесь, а не через год.
#[test]
fn the_factor_grids_are_the_shipped_ones() {
    let distinct = |name: &str| -> BTreeSet<u32> {
        gold(name)
            .iter()
            .filter(|row| row[1] != "miss")
            .map(|row| f32_from_hex(&row[1]).to_bits())
            .collect()
    };
    let buy = distinct("trade_buy_factor.tsv");
    let sell = distinct("trade_sell_factor.tsv");
    // 21 различное поле 1 и 10 различных полей 2 -- посчитано по шипнутому traders.txt.
    // Разведка обещала девять значений поля 1; в файле их 21.
    assert_eq!(buy.len(), 21, "различных множителей покупки");
    assert_eq!(sell.len(), 10, "различных множителей продажи");
    // Ни один множитель не является степенью двойки, кроме 1.0: значит `mulss` в таблице реально
    // округляет, а не просто двигает экспоненту.
    assert!(buy.contains(&1.0_f32.to_bits()));
    assert!(sell.contains(&1.0_f32.to_bits()));
    assert!(
        sell.contains(&0.1_f32.to_bits()),
        "0.1 -- самая злая ячейка"
    );
}

/// `0.1f` — это не одна десятая, и продажа по ней это видно: `mulss` считает в одинарной
/// точности, и порт обязан делать так же, а не считать в `f64`.
#[test]
fn the_multiply_is_single_precision() {
    let rows = gold("trade_sell_factor.tsv");
    let mut differs = 0;
    for row in &rows {
        let Some(factor) = factor(&row[1]) else {
            continue;
        };
        let base: i32 = row[0].parse().expect("базовая цена");
        let expected: i32 = row[2].parse().expect("цена");
        assert_eq!(trade::sell_factor_apply(base, Some(factor)), expected);
        // Тот же расчёт в двойной точности.
        let in_f64 = (f64::from(base) * f64::from(factor)) as i64;
        if i64::from(expected) != in_f64 {
            differs += 1;
        }
    }
    assert!(
        differs > 0,
        "сетка обязана содержать входы, на которых f32 и f64 расходятся -- иначе она не \
         доказывает одинарную точность"
    );
}
