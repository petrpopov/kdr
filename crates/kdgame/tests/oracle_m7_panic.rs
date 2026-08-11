//! Дифф-оракл ПАНИКИ: порт против того, что считает оригинал.
//!
//! Таблицы в `crates/kdgame/oracle/gold/` сняты ИСПОЛНЕНИЕМ байтов `kdgame.exe`
//! (`tools/emu_oracle.py` + `tools/gen_gold_panic.py`), а не нашим чтением дизассемблера.
//! Сравнение бит-в-бит, без эпсилона.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_panic.py`.
//!
//! # Что снято исполнением, а что нет
//!
//! **Снято.** Арифметическая плита парсера `sub_57EC90` (`0x57EF14..0x57EF85`): четыре
//! процента строки превращаются в накопительное распределение (`* 0.01f`, константа
//! `0x6822EC`), а сумма сверяется с потолком из `0x694AEC` — оба числа прочитаны
//! ИСПОЛНЕНИЕМ, а не выписаны сюда руками. И `sub_57FEE0` целиком: выбор строки по морали
//! и выбор состояния по ОДНОМУ броску против границ.
//!
//! **Не снято, и почему.** Остальной `sub_57EC90` — STL-строки, `std::vector` и вызовы через
//! IAT; импортов в образе нет, эмулировать нечем. Это ограничение харнесса, а не пробел
//! доказательства: вся арифметика строки собрана в одну плиту без единого `call`, и она
//! исполняется.
//!
//! `sub_5834E0`/`sub_583590` (ветки «принудительный шок», «принудительная норма», счётчик
//! стойкости) эмулировать не вышло: они ходят по живому телу через виртуальные вызовы
//! (`sub_516670`, флаг `+36`, битовая маска `0x20000`) и ничего не считают — исполнять там
//! нечего, а подделать объект достаточно точно, чтобы результат что-то значил, нельзя.
//! Эти ветки остаются на юнит-тестах `logic::panic`.
//!
//! # Расхождение, которое эти таблицы нашли
//!
//! Оригинал, не найдя в строке НИ ОДНОЙ границы `>= броска`, переходит к СЛЕДУЮЩЕЙ
//! подходящей строке и бросает заново; исчерпав строки, возвращает `0` (норма). Порт в этом
//! случае отдаёт `Berserk` (последний `return` в `PanicRow::state_of_roll`).
//!
//! ⚠️ Считалось, что ветка недостижима: «последняя граница каждой строки ровно `1.0`».
//! `panic_cumulative_bounds.tsv` это ОПРОВЕРГАЕТ — накопление в single не доводит до
//! единицы строки с порогами `40`, `20` и `10`: у них последняя граница `0x3F7FFFFF`, на
//! один ulp ниже. А бросок замкнут сверху (`rng::Lehmer::next_f32`: 62 старших состояния
//! дают РОВНО `1.0f`), так что провал сквозь строку случается — примерно раз на `3·10⁷`
//! бросков.
//!
//! Наблюдаемого различия при этом НЕТ, и это тоже снято исполнением: на броске `1.0`
//! оригинал доходит до последней подходящей строки (порог `0`), которая заканчивается ровно
//! единицей, и отдаёт берсерка — тот же ответ, что порт даёт своим запасным `return`. Все
//! 805 точек `panic_state_of_roll.tsv` сходятся. Совпадение держится на шипнутых данных, а
//! не на устройстве порта.

use kdgame::logic::panic::{overshoots, PanicError, PanicState, PanicTable, CUMULATIVE_CEILING};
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

/// Шипнутый `Scripts/Logic/panic.txt`, дословно (проверен против файла на диске).
const SHIPPED_PANIC_TXT: &str = "morale\tnormal\tshock\tpanic\tberserk\r\n\
    60\t100\t0\t0\t0\r\n\
    50\t90\t0\t10\t0\r\n\
    40\t70\t10\t20\t0\r\n\
    30\t40\t20\t30\t10\r\n\
    20\t30\t20\t30\t20\r\n\
    10\t10\t30\t40\t20\r\n\
    0\t0\t25\t50\t25\r\n";

fn state_index(state: PanicState) -> i32 {
    match state {
        PanicState::Normal => 0,
        PanicState::Shock => 1,
        PanicState::Panic => 2,
        PanicState::Berserk => 3,
    }
}

/// Границы накопительного распределения обязаны совпасть с оригиналом БИТ-В-БИТ.
///
/// Сетка содержит шипнутые семь строк, нули, отрицательный процент и обе стороны потолка
/// `1.0 + 1 ulp` — то есть порядок сложений, множитель `0.01f` и строгость сравнения с
/// потолком здесь не выживают, если разойдутся.
#[test]
fn the_cumulative_bounds_match_the_original_bit_for_bit() {
    let rows = gold("panic_cumulative_bounds.tsv");
    assert!(!rows.is_empty(), "таблица границ пуста");
    for row in &rows {
        let percents = &row[0..4];
        let overflows = row[12] == "1";

        // Десятичная запись обязана давать РОВНО тот `f32`, который исполнялся: иначе порт
        // сверялся бы не с теми входами, что оригинал.
        for (index, text) in percents.iter().enumerate() {
            let parsed: f32 = text.parse().expect("процент разбирается как f32");
            assert_eq!(
                parsed.to_bits(),
                f32_from_hex(&row[4 + index]).to_bits(),
                "процент {text:?} разобрался не в тот f32, что исполнялся"
            );
        }

        let text = format!(
            "morale\tnormal\tshock\tpanic\tberserk\r\n0\t{}\t{}\t{}\t{}\r\n",
            percents[0], percents[1], percents[2], percents[3]
        );
        let parsed = PanicTable::parse(text.as_bytes());

        if overflows {
            match parsed {
                Err(PanicError::CumulativeOverflow { record, .. }) => assert_eq!(record, 1),
                other => {
                    panic!("оригинал уронил бы игру на строке {percents:?}, порт вернул {other:?}")
                }
            }
            continue;
        }

        let table = parsed.unwrap_or_else(|error| {
            panic!("оригинал принял строку {percents:?}, порт отказался: {error}")
        });
        let row_parsed = table.rows().next().expect("одна строка");
        for slot in 0..4 {
            let expected = f32_from_hex(&row[8 + slot]);
            let actual = row_parsed.bounds[slot];
            assert_eq!(
                actual.to_bits(),
                expected.to_bits(),
                "проценты {percents:?}, граница {slot}: оригинал {expected:?} ({}), \
                 порт {actual:?} ({:08x})",
                row[8 + slot],
                actual.to_bits()
            );
        }
    }
}

/// Сетка границ обязана накрывать ОБЕ стороны потолка, иначе предыдущий тест не отличает
/// `1.0 + 1 ulp` от простой единицы.
#[test]
fn the_bounds_table_straddles_the_original_ceiling() {
    let rows = gold("panic_cumulative_bounds.tsv");
    let accepted_above_one = rows.iter().any(|row| {
        row[12] == "0" && f32_from_hex(&row[11]).to_bits() == CUMULATIVE_CEILING.to_bits()
    });
    let rejected = rows
        .iter()
        .any(|row| row[12] == "1" && f32_from_hex(&row[11]) > CUMULATIVE_CEILING);
    assert!(
        accepted_above_one,
        "в таблице обязана быть строка, где оригинал ПРИНЯЛ сумму ровно `1.0 + 1 ulp`"
    );
    assert!(
        rejected,
        "и строка, где он отверг следующий представимый шаг"
    );
    // Потолок порта — то самое число, что исполнилось.
    assert_eq!(CUMULATIVE_CEILING.to_bits(), 0x3F80_0001);
    assert!(!overshoots(CUMULATIVE_CEILING));
}

/// `sub_57FEE0`: какое состояние даёт пара «мораль + бросок», на ШИПНУТОЙ таблице.
///
/// Один тест накрывает сразу три решения оригинала: выбор строки по морали (`morale >=
/// threshold`), сравнение `граница >= бросок` (нестрогое, и именно в эту сторону) и порядок
/// колонок `normal, shock, panic, berserk`.
#[test]
fn the_panic_state_matches_the_original_on_the_shipped_table() {
    let table = PanicTable::parse(SHIPPED_PANIC_TXT.as_bytes()).expect("шипнутая таблица");
    let rows = gold("panic_state_of_roll.tsv");
    assert!(!rows.is_empty(), "таблица состояний пуста");
    for row in &rows {
        let morale: i32 = row[0].parse().expect("мораль");
        let roll = f32_from_hex(&row[1]);
        let expected: i32 = row[2].parse().expect("индекс состояния");

        // Ни одна строка не подошла — оригинал возвращает `0`, порт остаётся в норме.
        let actual = match table.row_for(morale) {
            Some(row) => state_index(row.state_of_roll(roll)),
            None => state_index(PanicState::Normal),
        };
        assert_eq!(
            actual, expected,
            "мораль {morale}, бросок {roll} ({}): оригинал даёт {expected}, порт {actual}",
            row[1]
        );
    }
}

/// Сетка обязана накрыть все четыре состояния и обе стороны каждого порога морали.
///
/// Без этого предыдущий тест прошёл бы и на вырожденной таблице — ровно та ловушка, на
/// которой поймался первый заход `gen_gold_m7.py` (см. `EMULATOR-ORACLE.md`).
#[test]
fn the_state_table_covers_all_four_states_and_both_sides_of_every_threshold() {
    let rows = gold("panic_state_of_roll.tsv");
    let mut seen: Vec<i32> = rows
        .iter()
        .map(|row| row[2].parse().expect("индекс состояния"))
        .collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(
        seen,
        vec![0, 1, 2, 3],
        "сетка обязана накрыть все четыре состояния"
    );

    let morales: Vec<i32> = {
        let mut all: Vec<i32> = rows
            .iter()
            .map(|row| row[0].parse().expect("мораль"))
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    };
    for threshold in [0, 10, 20, 30, 40, 50, 60] {
        assert!(
            morales.contains(&threshold) && morales.contains(&(threshold - 1)),
            "обе стороны порога {threshold} обязаны быть в сетке"
        );
    }
    assert!(
        morales.iter().any(|&morale| morale < 0),
        "мораль ниже последнего порога обязана быть в сетке: там оригинал не выбирает строку вовсе"
    );
}

/// Бросок ЗА замкнутым диапазоном: оригинал уходит к следующей строке и в итоге отдаёт `0`.
///
/// ⚠️ Порт в этом месте отдаёт `Berserk`. Расхождение ЗАПИСАНО, а не замаскировано: на
/// шипнутых данных ветка недостижима (последняя граница каждой строки ровно `1.0`, а
/// `sub_510BE0` строго меньше единицы), поэтому порт по этой таблице не проверяется —
/// проверяется только то, что оригинал ведёт себя именно так, и что недостижимость реальна.
#[test]
fn beyond_the_closed_roll_range_the_original_falls_through_to_normal() {
    let rows = gold("panic_state_beyond_roll.tsv");
    assert!(!rows.is_empty(), "таблица брошенной области пуста");
    for row in &rows {
        let roll = f32_from_hex(&row[1]);
        assert!(roll > 1.0, "строка обязана быть ЗА замкнутым диапазоном");
        assert_eq!(
            row[2], "0",
            "оригинал, исчерпав строки, возвращает 0 (норма), а не последнее состояние"
        );
    }

    // ⚠️ А вот «недостижимо» — НЕВЕРНО, и это выяснила золотая таблица границ. Три из семи
    // шипнутых строк заканчиваются не на `1.0`, а на один ulp НИЖЕ (`0x3F7FFFFF`): накопление
    // в single не доходит до единицы. Бросок же замкнут сверху (`rng::Lehmer::next_f32`: 62
    // старших состояния дают РОВНО `1.0f`), поэтому провал сквозь строку случается.
    let table = PanicTable::parse(SHIPPED_PANIC_TXT.as_bytes()).expect("шипнутая таблица");
    let short: Vec<i32> = table
        .rows()
        .filter(|row| row.bounds[3].to_bits() != 1.0_f32.to_bits())
        .map(|row| row.morale_threshold)
        .collect();
    assert_eq!(
        short,
        vec![40, 20, 10],
        "накопление в single не доводит до единицы ровно эти строки"
    );

    // Почему расхождение всё-таки не наблюдается в игре: на броске `1.0` оригинал доходит до
    // ПОСЛЕДНЕЙ подходящей строки (порог `0`), а она заканчивается ровно единицей и её
    // последний индекс — берсерк; порт же отдаёт берсерка сразу своим запасным `return`.
    // Ответы совпадают СЛУЧАЙНО, и `panic_state_of_roll.tsv` это подтверждает исполнением:
    // ниже — те самые строки, где бросок равен единице.
    let unity = gold("panic_state_of_roll.tsv")
        .into_iter()
        .filter(|row| f32_from_hex(&row[1]).to_bits() == 1.0_f32.to_bits())
        .count();
    assert!(
        unity > 0,
        "бросок РОВНО `1.0` обязан быть в сетке: он достижим и он же вскрывает ветку"
    );
    let last = table.rows().last().expect("последняя строка");
    assert_eq!(last.morale_threshold, 0);
    assert_eq!(last.bounds[3].to_bits(), 1.0_f32.to_bits());
}
