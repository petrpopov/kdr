//! Дифф-оракл арифметики взлома (M8, блок 8): порт против ТОГО, ЧТО СЧИТАЕТ ОРИГИНАЛ.
//!
//! Тот же принцип, что и в `oracle_m6_math.rs`/`oracle_m7_math.rs`: таблицы в
//! `crates/kdgame/oracle/gold/` сняты ИСПОЛНЕНИЕМ байтов `kdgame.exe` (`tools/emu_oracle.py` +
//! `tools/gen_gold_m8.py`), а не нашим чтением дизассемблера. Сравнение бит-в-бит, без эпсилона —
//! эпсилон спрятал бы ровно ту ошибку («умножение на `0.01f`» против «деления на `100.0f`»), ради
//! которой таблица и снималась.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_m8.py`.
//!
//! Что покрыто и чего покрыть НЕЛЬЗЯ. Из шести функций блока арифметику несут две:
//! `sub_527440` (шанс) и `sub_516C50` (эффективный интеллект). `sub_562040` (2795 байт STL-строк
//! и синглтонов), `sub_56FBF0`, `sub_567AD0` и `sub_5287F0` дёргают vtable и глобальные
//! менеджеры — исполнять там нечего, они проверяются тестами `kdgame::logic::hack`. Сам бросок
//! (`sub_510BE0`) уже покрыт `rng_real_draw.tsv` и новой таблицы не требует.

use kdgame::logic::hack;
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

/// Порог «это ещё игровые данные, а не синтетика»: самый большой шипнутый `intelligence` —
/// `999` (`gem`, `belly2`), самый большой `wisdom` — `110` (`jenny`).
const SANE: i32 = 1_000_000;

fn f32_from_hex(text: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(text, 16).expect("шестнадцатеричный узор f32"))
}

/// ⭐ `sub_527440`: шанс успеха взлома, бит-в-бит.
#[test]
fn the_hack_chance_matches_the_original_bit_for_bit() {
    let rows = gold("hack_chance.tsv");
    assert!(!rows.is_empty(), "таблица шансов пуста");
    for row in &rows {
        let wisdom_eff: i32 = row[0].parse().expect("эффективный интеллект");
        let intelligence: i32 = row[1].parse().expect("сложность робота");
        let expected = f32_from_hex(&row[2]);
        let actual = hack::success_chance(wisdom_eff, intelligence);
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "wisdom_eff={wisdom_eff} intelligence={intelligence}: оригинал даёт {expected:?} \
             ({}), порт {actual:?} ({:08x})",
            row[2],
            actual.to_bits()
        );
    }
}

/// Таблица обязана РЕАЛЬНО накрывать обе ветки `cmp eax, 0x64`.
///
/// Без этой проверки предыдущий тест прошёл бы и на вырожденной сетке, где все строки лежат по
/// одну сторону зажима, — ровно та ловушка, на которой поймался первый заход `gen_gold_m7.py`.
#[test]
fn the_chance_table_covers_both_branches_of_the_clamp() {
    let rows = gold("hack_chance.tsv");
    let ones = rows
        .iter()
        .filter(|row| f32_from_hex(&row[2]).to_bits() == 1.0_f32.to_bits())
        .count();
    let below = rows
        .iter()
        .filter(|row| {
            let value = f32_from_hex(&row[2]);
            value > 0.0 && value < 1.0
        })
        .count();
    assert!(ones > 0, "ни одной строки на ветке `> 100 -> 1.0f`");
    assert!(below > 0, "ни одной строки на обычной ветке `* 0.01f`");

    // Точка перелома снята с ОБЕИХ сторон: `p == 100` (обычная ветка, результат ровно 1.0f)
    // и `p == 102` (литеральный 1.0f). Одно и то же число двумя разными инструкциями.
    let hundred = rows
        .iter()
        .find(|row| row[0] == "95" && row[1] == "60")
        .expect("в таблице обязана быть пара 95/60 -- ровно p == 100");
    let over = rows
        .iter()
        .find(|row| row[0] == "96" && row[1] == "60")
        .expect("в таблице обязана быть пара 96/60 -- p == 102");
    assert_eq!(f32_from_hex(&hundred[2]).to_bits(), 1.0_f32.to_bits());
    assert_eq!(f32_from_hex(&over[2]).to_bits(), 1.0_f32.to_bits());
}

/// `p * 0.01f` — это НЕ `p / 100.0`, и таблица держит порт за битовый узор.
///
/// ⚠️ Строки `p == 99`, которую просила разведка, не существует и существовать не может:
/// `p = 2 * (w - i) + 30` всегда ЧЁТНОЕ. Ту же роль играет `p == 98`.
#[test]
fn ninety_eight_percent_is_not_the_decimal_zero_ninety_eight() {
    let rows = gold("hack_chance.tsv");
    let row = rows
        .iter()
        .find(|row| row[0] == "94" && row[1] == "60")
        .expect("в таблице обязана быть пара 94/60 -- ровно p == 98");
    let original = f32_from_hex(&row[2]);
    assert_eq!(
        original.to_bits(),
        hack::success_chance(94, 60).to_bits(),
        "порт обязан считать так же"
    );
    assert_ne!(
        original.to_bits(),
        0.98_f32.to_bits(),
        "98 * 0.01f и f32(0.98) отличаются на один ulp -- ровно это и доказывает, что \
         оригинал УМНОЖАЕТ"
    );
}

/// Нижняя граница механики: при равном интеллекте оригинал отдаёт `30 * 0.01f`, и ниже этого
/// шанса игрок никогда не увидит — ворота `0x56276B` (`jge`) не пускают.
///
/// ⚠️ Утверждение верно ровно до переполнения. Синтетические строки таблицы (разности порядка
/// `1e9`, на которых заворачивает сам `sub esi, eax` и/или `cvttss2si` отдаёт `0x80000000`)
/// оригинал считает ОТРИЦАТЕЛЬНЫМИ, хотя ворота такой вход пропускают. Достижимо это только
/// синтетикой — шипнутые `wisdom` не выходят за `999`, — поэтому строки за пределами
/// [`SANE`] исключены здесь явно, а не выброшены из таблицы: пусть «30 % — не абсолютная
/// нижняя граница, а следствие масштаба данных» останется записанным.
#[test]
fn equal_wisdom_is_the_thirty_percent_floor() {
    let rows = gold("hack_chance.tsv");
    let equal = rows
        .iter()
        .find(|row| row[0] == "60" && row[1] == "60")
        .expect("в таблице обязана быть пара 60/60");
    let floor = f32_from_hex(&equal[2]);
    assert_eq!(floor.to_bits(), hack::success_chance(60, 60).to_bits());
    for row in &rows {
        let wisdom_eff: i32 = row[0].parse().expect("эффективный интеллект");
        let intelligence: i32 = row[1].parse().expect("сложность робота");
        if !hack::wisdom_gate(wisdom_eff, intelligence) {
            continue;
        }
        if wisdom_eff.abs() > SANE || intelligence.abs() > SANE {
            continue;
        }
        let chance = f32_from_hex(&row[2]);
        assert!(
            chance >= floor,
            "оригинал отдал {chance} при wisdom_eff={wisdom_eff} intelligence={intelligence}, \
             а ворота такой вход пропускают"
        );
    }
}

/// `sub_516C50`: база `people.txt::wisdom` плюс бонус имплантов, включая заворот `add`.
#[test]
fn the_effective_wisdom_matches_the_original_bit_for_bit() {
    let rows = gold("hack_wisdom_eff.tsv");
    assert!(!rows.is_empty(), "таблица эффективного интеллекта пуста");
    let mut wrapped = 0;
    for row in &rows {
        let base: i32 = row[0].parse().expect("база");
        let bonus: i32 = row[1].parse().expect("бонус");
        let expected: i32 = row[2].parse().expect("сумма");
        let actual = hack::wisdom_eff(base, bonus);
        assert_eq!(
            actual, expected,
            "base={base} bonus={bonus}: оригинал даёт {expected}, порт {actual}"
        );
        if base.checked_add(bonus).is_none() {
            wrapped += 1;
        }
    }
    assert!(
        wrapped > 0,
        "сетка обязана содержать переполнение -- иначе она не отличает `wrapping_add` от \
         паникующего `+` в отладочной сборке"
    );
}
