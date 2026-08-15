//! Дифф-оракл СОБСТВЕННОГО КУРСОРА: порт против того, что оригинал РЕАЛЬНО считает.
//!
//! Таблицы в `crates/kdgame/oracle/gold/` сняты ИСПОЛНЕНИЕМ байтов `kdgame.exe`
//! (`tools/emu_oracle.py` + `tools/gen_gold_cursor.py`), а не нашим чтением дизассемблера —
//! ровно тот случай, ради которого эмулятор-оракл и заводился
//! (`crates/kdgame/oracle/EMULATOR-ORACLE.md`).
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_cursor.py`.
//!
//! | таблица | оригинал | что доказано |
//! |---|---|---|
//! | `cursor_bounds.tsv` | `sub_4AD600`, тело | порядок аргументов: `(minX, minY, maxX, maxY)`, то есть `0x46AE56` даёт `[-1, W] × [-1, H]` |
//! | `cursor_center.tsv` | `sub_4AD640`, тело | стартовая позиция — целое в `float`, половина кадра |
//! | `cursor_clamp_x.tsv` | `0x4AD1A1..0x4AD262` целиком | `x += счётчик * чувствительность`, зажим ОБЕИХ осей, накопление кадровой дельты |
//! | `cursor_clamp_y.tsv` | `0x4AD267..0x4AD329` целиком | то же по вертикали, снятое отдельно, а не «наверное симметрично» |
//!
//! Сравнение — БИТ В БИТ (`to_bits`), как во всех соседних ораклах: эпсилон спрятал бы ровно ту
//! ошибку, ради которой всё и делается.
//!
//! На каждый дифф стоит второй тест «сетка входов не вырождена»: таблица, снятая неверно,
//! выглядит как зелёный оракл (ловушка `gen_gold_m7.py`), и проверять надо её саму.

use kdgame::logic::cursor;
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

fn integer(row: &[String], column: usize) -> i32 {
    row[column]
        .parse()
        .unwrap_or_else(|error| panic!("колонка {column} = {:?}: {error}", row[column]))
}

fn float(row: &[String], column: usize) -> f32 {
    let bits = u32::from_str_radix(&row[column], 16)
        .unwrap_or_else(|error| panic!("колонка {column} = {:?}: {error}", row[column]));
    f32::from_bits(bits.swap_bytes())
}

/// В TSV `f32` лежит как СЫРЫЕ БАЙТЫ little-endian (`struct.pack('<f').hex()`), поэтому
/// [`float`] переворачивает слово. Проверяется здесь же, чтобы разбор не молчал.
#[test]
fn the_tables_hex_is_little_endian_bytes() {
    let row = ["0000803f".to_owned()];
    assert_eq!(float(&row, 0), 1.0);
    let row = ["000080bf".to_owned()];
    assert_eq!(float(&row, 0), -1.0);
}

/// `sub_4AD600(a1, a2, a3, a4)` кладёт аргументы в `+0x54/+0x58/+0x5C/+0x60` именно в этом
/// порядке — значит вызов `0x46AE56` (`-1, -1, width, height`) даёт минимумы `-1` и максимумы
/// РАЗМЕРОМ КАДРА, а не `размер - 1`.
#[test]
fn the_bounds_are_minus_one_and_the_frame_size() {
    let rows = gold("cursor_bounds.tsv");
    assert!(!rows.is_empty());
    let mut distinct = false;
    for row in &rows {
        let (a1, a2, a3, a4) = (
            integer(row, 0),
            integer(row, 1),
            integer(row, 2),
            integer(row, 3),
        );
        assert_eq!(
            (
                integer(row, 4),
                integer(row, 5),
                integer(row, 6),
                integer(row, 7)
            ),
            (a1, a2, a3, a4),
            "порядок аргументов sub_4AD600"
        );
        if a1 != a2 && a3 != a4 {
            distinct = true;
        }
    }
    assert!(
        distinct,
        "сетка вырождена: без попарно различной четвёрки любая перестановка прошла бы зелёной"
    );

    // ...и это ровно то, что строит порт для кадра 800×600.
    let first = &rows[0];
    let (width, height) = (integer(first, 2) as f32, integer(first, 3) as f32);
    assert_eq!(
        cursor::bounds((width, height)),
        (
            integer(first, 4) as f32,
            integer(first, 5) as f32,
            integer(first, 6) as f32,
            integer(first, 7) as f32
        ),
        "первая строка -- настоящий вызов оригинала (0x46AE56)"
    );
}

/// Стартовая позиция: `cvtdq2ps` над целой половиной кадра.
#[test]
fn the_start_position_is_the_middle_of_the_frame() {
    let rows = gold("cursor_center.tsv");
    assert!(!rows.is_empty());
    for row in &rows {
        let (width, height) = (integer(row, 0) as u32, integer(row, 1) as u32);
        let expected = (float(row, 4), float(row, 5));
        let actual = cursor::center((width, height));
        assert_eq!(
            (actual.0.to_bits(), actual.1.to_bits()),
            (expected.0.to_bits(), expected.1.to_bits()),
            "{width}×{height}"
        );
    }
    // Нечётный размер обязан быть в сетке -- иначе «>> 1» не отличить от «/ 2.0».
    assert!(
        rows.iter().any(|row| integer(row, 0) % 2 == 1),
        "сетка вырождена: без нечётной ширины целочисленная половина не проверяется"
    );
}

/// Одна строка обеих таблиц зажима. `moved` — какая ось получила счётчик.
fn check_clamp(name: &str, moved_axis: usize) {
    let rows = gold(name);
    assert!(!rows.is_empty(), "{name} пуста");
    let mut saturated_low = 0usize;
    let mut saturated_high = 0usize;
    let mut inside = 0usize;
    for row in &rows {
        let position = (float(row, 0), float(row, 1));
        let size = (integer(row, 4) as f32, integer(row, 5) as f32);
        assert_eq!(
            (integer(row, 2), integer(row, 3)),
            (-1, -1),
            "{name}: сетка снималась не на границах оригинала"
        );
        let sensitivity = float(row, 6);
        let raw = integer(row, 7);
        // ⭐ ровно `xmm1` оригинала: `cvtdq2ps` над счётчиком, затем `mulss` на CMouse+0xC.
        let scaled = raw as f32 * sensitivity;
        let scaled = if moved_axis == 0 {
            (scaled, 0.0)
        } else {
            (0.0, scaled)
        };
        let expected = (float(row, 8), float(row, 9));
        let actual = cursor::advance(position, scaled, size);
        assert_eq!(
            (actual.0.to_bits(), actual.1.to_bits()),
            (expected.0.to_bits(), expected.1.to_bits()),
            "{name}: позиция {position:?}, размер {size:?}, чувствительность {sensitivity}, \
             счётчик {raw} -> порт {actual:?}, оригинал {expected:?}"
        );
        // Кадровая дельта камеры -- то же самое произведение, и вызывающий копит именно его.
        let accum = (float(row, 10), float(row, 11));
        let expected_accum = if moved_axis == 0 { scaled.0 } else { scaled.1 };
        assert_eq!(
            if moved_axis == 0 { accum.0 } else { accum.1 }.to_bits(),
            expected_accum.to_bits(),
            "{name}: накопитель CMouse+0x18/+0x1C -- то же произведение, что и позиция"
        );

        let value = if moved_axis == 0 {
            expected.0
        } else {
            expected.1
        };
        let high = if moved_axis == 0 { size.0 } else { size.1 };
        if value == cursor::CURSOR_MIN {
            saturated_low += 1;
        } else if value == high {
            saturated_high += 1;
        } else {
            inside += 1;
        }
    }
    // ⚠️ Проверка САМОЙ таблицы: вырожденная сетка (всё упёрлось или ничто не упёрлось)
    // выглядела бы зелёным ораклом.
    assert!(
        saturated_low > 100 && saturated_high > 100 && inside > 100,
        "{name}: сетка вырождена -- низ {saturated_low}, верх {saturated_high}, внутри {inside}"
    );
}

#[test]
fn the_horizontal_counter_accumulates_and_clamps_exactly_as_the_original() {
    check_clamp("cursor_clamp_x.tsv", 0);
}

#[test]
fn the_vertical_counter_accumulates_and_clamps_exactly_as_the_original() {
    check_clamp("cursor_clamp_y.tsv", 1);
}

/// ⭐ Ради чего всё: точки насыщения оригинала лежат ВНУТРИ полосы краевого скролла, поэтому
/// «увести курсор мимо полосы» физически нельзя. Считается по строкам таблицы, а не по нашей
/// формуле: берутся только те строки, где оригинал сам вернул границу.
#[test]
fn every_saturation_point_the_original_produces_is_inside_the_edge_scroll_margin() {
    use kdgame::logic::camera_input::{EDGE_SCROLL_FAR_MARGIN, EDGE_SCROLL_NEAR_MARGIN};

    let mut widths = BTreeSet::new();
    let mut low = 0usize;
    let mut high = 0usize;
    for row in gold("cursor_clamp_x.tsv") {
        let width = integer(&row, 4) as f32;
        widths.insert(integer(&row, 4));
        let x = float(&row, 8);
        if x == -1.0 {
            assert!(x < EDGE_SCROLL_NEAR_MARGIN, "левое насыщение вне полосы");
            low += 1;
        }
        if x == width {
            assert!(
                x > width - EDGE_SCROLL_FAR_MARGIN,
                "правое насыщение вне полосы при ширине {width}"
            );
            high += 1;
        }
    }
    assert!(low > 0 && high > 0, "насыщения в таблице нет вовсе");
    assert!(
        widths.len() > 1,
        "полоса обязана проверяться больше чем на одном разрешении"
    );
}
