//! Дифф-оракл ГЕОМЕТРИИ СЕТКИ СЛОТОВ (M8, блок 3): порт против ТОГО, ЧТО СЧИТАЕТ ОРИГИНАЛ.
//!
//! Тот же принцип, что и в `oracle_m8_slots.rs`: таблицы в `crates/kdgame/oracle/gold/` сняты
//! ИСПОЛНЕНИЕМ байтов `kdgame.exe` (`tools/emu_oracle.py` + `tools/gen_gold_m8_grid.py`), а не
//! нашим чтением дизассемблера.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_m8_grid.py`.
//!
//! | таблица | оригинал | что доказано |
//! |---|---|---|
//! | `grid_pixel_to_cell.tsv` | `sub_485EE0` целиком | деление на 10 с трункацией К НУЛЮ, а не вниз, и что вычитаются ДВЕ пары полей, а не одна |
//! | `grid_cell_is_open.tsv` | `sub_485470` целиком (внутри — настоящий `call sub_485EE0`) | границы + сравнение ТОЛЬКО с двойкой: ячейка под предметом остаётся «открытой» |
//! | `grid_fill_rect.tsv` | `sub_486080` целиком, без заглушек | полуинтервал `[x0,x1) × [y0,y1)` и отсутствие проверки границ |
//! | `grid_ctor_region.tsv` | `sub_4860E0` до начала работы с вектором | раскладка полей и регион `(x, y, x + 10w, y + 10h)` |
//!
//! ⚠️ Аргументы `sub_485470` — ПИКСЕЛЬНЫЕ. Порт разделил функцию на [`Grid::pixel_to_cell`] и
//! [`Grid::cell_is_open`], поэтому тест их СОСТАВЛЯЕТ: это диффит и границы, и деление разом.
//!
//! На каждый дифф стоит второй тест «сетка входов не вырождена»: таблица, снятая неверно,
//! выглядит как зелёный оракл (ловушка `gen_gold_m7.py`), и проверять надо её саму.
//!
//! Чего покрыть НЕЛЬЗЯ: хвост `sub_4860E0` (`0x486148..`) — создание самого
//! `vector<vector<int>>` через `operator new` STLport; в эмулятор он не идёт (подробности и
//! следующий лид — в докстринге генератора). Размеры, которые этот хвост раскладывает, всё
//! равно доказаны: `grid_ctor_region.tsv` держит поля, а `grid_cell_is_open.tsv` снят на
//! РАЗЛОЖЕННОМ векторе тех же размеров.

use kdgame::logic::slots::{CellRect, Grid};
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

fn number(row: &[String], column: usize) -> i32 {
    row[column]
        .parse()
        .unwrap_or_else(|error| panic!("колонка {column} = {:?}: {error}", row[column]))
}

/// Сетка рюкзака, на которой снималась `grid_cell_is_open.tsv`, — те же заливки, что в
/// `BACKPACK_FILLS` генератора. Первая строка — шипнутая колонка `always_busy` `S_BACKPACK`.
const BACKPACK_FILLS: [(i32, i32, i32, i32, i32); 5] = [
    (0, 0, 21, 6, 2),
    (23, 0, 26, 3, 1),
    (26, 3, 29, 6, 0),
    (5, 7, 9, 9, 2),
    (10, 7, 14, 9, 1),
];

const BACKPACK_LEFT: i32 = 420;
const BACKPACK_TOP: i32 = 309;
const BACKPACK_COLUMNS: i32 = 29;
const BACKPACK_ROWS: i32 = 10;

fn backpack() -> Grid {
    let mut grid = Grid::new(BACKPACK_LEFT, BACKPACK_TOP, BACKPACK_COLUMNS, BACKPACK_ROWS);
    for (x0, y0, x1, y1, value) in BACKPACK_FILLS {
        grid.fill_rect(CellRect { x0, y0, x1, y1 }, value);
    }
    grid
}

/// Та же плоская строка, что пишет `_dump_grid` генератора: `rows[y][x]`, y снаружи.
fn dump(grid: &Grid) -> String {
    let mut out = String::new();
    for y in 0..BACKPACK_ROWS {
        for x in 0..BACKPACK_COLUMNS {
            let value = grid.cell(x, y).expect("ячейка внутри сетки");
            if (0..=9).contains(&value) {
                out.push_str(&value.to_string());
            } else {
                out.push_str(&format!("[{value}]"));
            }
        }
    }
    out
}

/// ⭐ `sub_485EE0` (`0x485EE0`): пиксель в координаты ячейки, строка за строкой.
#[test]
fn the_pixel_to_cell_matches_the_original_row_for_row() {
    let rows = gold("grid_pixel_to_cell.tsv");
    assert!(!rows.is_empty(), "таблица «пиксель -> ячейка» пуста");
    for row in &rows {
        let (mouse_x, mouse_y) = (number(row, 0), number(row, 1));
        let (left, top) = (number(row, 2), number(row, 3));
        let abs = (number(row, 4), number(row, 5));
        let expected = (number(row, 6), number(row, 7));
        let actual = Grid::pixel_to_cell(mouse_x, mouse_y, left, top, abs);
        assert_eq!(
            actual, expected,
            "мышь ({mouse_x}, {mouse_y}) слот ({left}, {top}) сдвиг {abs:?}: \
             оригинал даёт {expected:?}, порт {actual:?}"
        );
    }
}

/// ⚠️ ГЛАВНОЕ, ради чего снималась таблица: деление ЗНАКОВОЕ и усекается К НУЛЮ. Сетка обязана
/// содержать строки, где это отличается от округления вниз, иначе первый тест прошёл бы и на
/// порте с `div_euclid`.
#[test]
fn the_pixel_grid_really_separates_truncation_from_flooring() {
    let rows = gold("grid_pixel_to_cell.tsv");
    let mut discriminating = 0;
    for row in &rows {
        for axis in [(0usize, 2usize, 4usize, 6usize), (1, 3, 5, 7)] {
            let (mouse, origin, shift, cell) = axis;
            let numerator = number(row, mouse) - number(row, origin) - number(row, shift);
            let value = number(row, cell);
            if numerator < 0 && numerator % 10 != 0 {
                discriminating += 1;
                assert_eq!(
                    value,
                    numerator / 10,
                    "усечение к нулю: {numerator} -> {value}"
                );
                assert_ne!(
                    value,
                    numerator.div_euclid(10),
                    "строка обязана РАЗЛИЧАТЬ усечение и округление вниз"
                );
            }
        }
    }
    assert!(
        discriminating > 2000,
        "строк, различающих усечение и округление вниз, всего {discriminating}"
    );

    // И оба вычитаемых обязаны реально шевелиться: таблица со сдвигом только по одной оси
    // приняла бы порт, забывший про второе поле геттера.
    let shifts: BTreeSet<&str> = rows.iter().map(|row| row[4].as_str()).collect();
    assert!(shifts.len() >= 5, "сдвиги виджета: {shifts:?}");
    let origins: BTreeSet<(&str, &str)> = rows
        .iter()
        .map(|row| (row[2].as_str(), row[3].as_str()))
        .collect();
    assert_eq!(origins.len(), 9, "девять шипнутых слотов: {origins:?}");
}

/// ⭐ `sub_485470` (`0x485470`): пиксель -> ячейка -> «пригодна ли», строка за строкой.
#[test]
fn the_cell_predicate_matches_the_original_row_for_row() {
    let rows = gold("grid_cell_is_open.tsv");
    assert!(!rows.is_empty(), "таблица «пригодна ли ячейка» пуста");
    let grid = backpack();
    for row in &rows {
        let (mouse_x, mouse_y) = (number(row, 0), number(row, 1));
        let expected = row[2] == "1";
        let (cell_x, cell_y) =
            Grid::pixel_to_cell(mouse_x, mouse_y, BACKPACK_LEFT, BACKPACK_TOP, (0, 0));
        let actual = grid.cell_is_open(cell_x, cell_y);
        assert_eq!(
            actual, expected,
            "мышь ({mouse_x}, {mouse_y}) -> ячейка ({cell_x}, {cell_y}): \
             оригинал даёт {expected}, порт {actual}"
        );
    }
}

/// Сетка обязана накрывать все четыре отказа по границе, обе стороны сравнения с двойкой и ту
/// самую ячейку, где усечение к нулю ВИДНО в ответе предиката.
#[test]
fn the_cell_grid_covers_both_sides_of_every_boundary() {
    let rows = gold("grid_cell_is_open.tsv");
    let value = |mouse_x: i32, mouse_y: i32| -> bool {
        rows.iter()
            .find(|row| number(row, 0) == mouse_x && number(row, 1) == mouse_y)
            .map(|row| row[2] == "1")
            .unwrap_or_else(|| panic!("нет строки ({mouse_x}, {mouse_y})"))
    };
    let (opened, closed) = rows.iter().fold((0, 0), |(yes, no), row| {
        if row[2] == "1" {
            (yes + 1, no)
        } else {
            (yes, no + 1)
        }
    });
    assert!(
        opened > 100 && closed > 100,
        "открытых {opened}, закрытых {closed}"
    );

    // Ячейка (0, 6) свободна, (0, 0) залита двойкой, (23, 0) занята предметом (единица).
    assert!(value(BACKPACK_LEFT, BACKPACK_TOP + 60), "(0, 6) свободна");
    assert!(
        !value(BACKPACK_LEFT, BACKPACK_TOP),
        "(0, 0) занята навсегда"
    );
    assert!(
        value(BACKPACK_LEFT + 230, BACKPACK_TOP),
        "ячейка ПОД ПРЕДМЕТОМ (значение 1) считается открытой: сравнение идёт только с двойкой"
    );

    // Пиксель левее сетки на ОДИН даёт ячейку 0, а не -1: усечение к нулю видно в предикате.
    assert!(
        value(BACKPACK_LEFT - 1, BACKPACK_TOP + 69),
        "419 -> ячейка 0 (усечение к нулю), а не -1"
    );
    // А целая ячейка левее — уже отказ по нижней границе.
    assert!(!value(BACKPACK_LEFT - 10, BACKPACK_TOP + 60));
    // Правый и нижний края: последняя ячейка внутри, следующая снаружи.
    assert!(value(BACKPACK_LEFT + 280, BACKPACK_TOP + 90), "(28, 9)");
    assert!(!value(BACKPACK_LEFT + 290, BACKPACK_TOP + 90), "(29, 9)");
    assert!(!value(BACKPACK_LEFT + 280, BACKPACK_TOP + 100), "(28, 10)");
}

/// ⭐ `sub_486080` (`0x486080`): заливка прямоугольника, вся сетка целиком.
#[test]
fn the_fill_rect_matches_the_original_cell_for_cell() {
    let rows = gold("grid_fill_rect.tsv");
    assert!(!rows.is_empty(), "таблица заливки пуста");
    for row in &rows {
        let rect = CellRect {
            x0: number(row, 0),
            y0: number(row, 1),
            x1: number(row, 2),
            y1: number(row, 3),
        };
        let value = number(row, 4);
        let mut grid = Grid::new(BACKPACK_LEFT, BACKPACK_TOP, BACKPACK_COLUMNS, BACKPACK_ROWS);
        grid.fill_rect(
            CellRect {
                x0: 0,
                y0: 0,
                x1: 21,
                y1: 6,
            },
            2,
        );
        grid.fill_rect(rect, value);
        assert_eq!(
            dump(&grid),
            row[5],
            "заливка {rect:?} значением {value}: сетка разошлась"
        );
    }
}

/// Сетка прямоугольников обязана содержать вырожденные, инвертированные и вылезающие за край —
/// иначе первый тест прошёл бы и на порте, который зажимает `x1` вместо полуинтервала.
#[test]
fn the_fill_grid_contains_the_degenerate_the_inverted_and_the_overflowing() {
    let rows = gold("grid_fill_rect.tsv");
    let probe = |x0: i32, y0: i32, x1: i32, y1: i32, value: i32| -> &str {
        rows.iter()
            .find(|row| {
                number(row, 0) == x0
                    && number(row, 1) == y0
                    && number(row, 2) == x1
                    && number(row, 3) == y1
                    && number(row, 4) == value
            })
            .map(|row| row[5].as_str())
            .unwrap_or_else(|| panic!("нет строки ({x0}, {y0}, {x1}, {y1}) = {value}"))
    };
    let untouched = probe(7, 7, 7, 7, 1);
    // Вырожденные по любой из осей не меняют НИЧЕГО, и все три дают одну и ту же сетку.
    assert_eq!(probe(5, 5, 5, 8, 1), untouched, "вырожденный по x");
    assert_eq!(probe(5, 5, 8, 5, 1), untouched, "вырожденный по y");
    // Инвертированные тоже: сравнение строгое, а не «нормализовать и залить».
    assert_eq!(probe(10, 2, 4, 5, 1), untouched, "инвертированный по x");
    assert_eq!(probe(2, 7, 6, 3, 1), untouched, "инвертированный по y");
    assert_eq!(probe(10, 6, 4, 2, 1), untouched, "инвертированный по обоим");

    // Полуинтервал: `[28, 29)` красит РОВНО последнюю ячейку.
    let corner = probe(28, 9, 29, 10, 1);
    assert_eq!(corner.as_bytes()[9 * 29 + 28], b'1');
    assert_eq!(corner.as_bytes()[9 * 29 + 27], b'0');

    // Вылезающий за край красит пересечение и не портит остального.
    let over = probe(25, 9, 32, 10, 1);
    assert_eq!(&over[9 * 29 + 25..], "1111");
    assert!(
        rows.iter().any(|row| number(row, 0) < 0),
        "нет отрицательных x0"
    );
    assert!(
        rows.iter()
            .map(|row| row[5].as_str())
            .collect::<BTreeSet<_>>()
            .len()
            > 5,
        "сетка вырождена: заливки не меняют результата"
    );
}

/// ⭐ `sub_4860E0` (`0x4860E0`): раскладка полей и пиксельный регион.
///
/// Строки с ОТРИЦАТЕЛЬНЫМ размером сюда не попадают — это известное расхождение, оно проверяется
/// отдельным тестом ниже.
#[test]
fn the_constructor_region_matches_the_original_row_for_row() {
    let rows = gold("grid_ctor_region.tsv");
    assert!(!rows.is_empty(), "таблица конструктора пуста");
    let mut checked = 0;
    for row in &rows {
        let (x, y) = (number(row, 0), number(row, 1));
        let (width, height) = (number(row, 2), number(row, 3));
        if width < 0 || height < 0 {
            continue;
        }
        checked += 1;
        // Поля объекта: x в +4, y в +8, ширина в +0xC, высота в +0x10 — и ни одно не осталось
        // со сторожевым значением, которым генератор забивает их перед прогоном.
        assert_eq!((number(row, 4), number(row, 5)), (x, y), "поля +4/+8");
        assert_eq!(
            (number(row, 6), number(row, 7)),
            (width, height),
            "поля +0xC/+0x10"
        );
        let grid = Grid::new(x, y, width, height);
        assert_eq!(grid.width(), width, "ширина в ЯЧЕЙКАХ");
        assert_eq!(grid.height(), height, "высота в ЯЧЕЙКАХ");
        let expected = [
            number(row, 8),
            number(row, 9),
            number(row, 10),
            number(row, 11),
        ];
        assert_eq!(
            grid.region(),
            expected,
            "регион ({x}, {y}, {width}, {height})"
        );
    }
    assert!(checked >= 12, "проверено всего {checked} строк");
}

/// Сетка размеров обязана быть шипнутой, а не выдуманной: девять строк
/// `InventorySlots.txt`/`TradeSlots.txt` целиком, включая `S_TRADE` из торговой таблицы.
#[test]
fn the_constructor_grid_is_the_shipped_one_plus_the_degenerate() {
    let rows = gold("grid_ctor_region.tsv");
    let shipped = [
        (111, 245, 22, 14),
        (410, 430, 27, 13),
        (420, 309, 29, 10),
        (430, 265, 4, 4),
        (500, 265, 4, 4),
        (430, 220, 16, 4),
        (450, 122, 6, 7),
        (405, 120, 2, 16),
        (462, 91, 4, 3),
    ];
    for (x, y, width, height) in shipped {
        let row = rows
            .iter()
            .find(|row| {
                number(row, 0) == x
                    && number(row, 1) == y
                    && number(row, 2) == width
                    && number(row, 3) == height
            })
            .unwrap_or_else(|| panic!("нет шипнутого слота ({x}, {y}, {width}, {height})"));
        // «Десять» — это множитель РАЗМЕРА в ячейках, а не «ширина уже в пикселях».
        assert_eq!(number(row, 10), x + 10 * width, "правый край");
        assert_eq!(number(row, 11), y + 10 * height, "нижний край");
    }
    // Вырожденные размеры дают ПУСТОЙ регион, а не «хотя бы одну ячейку».
    let empty = rows
        .iter()
        .find(|row| number(row, 2) == 0 && number(row, 3) == 0)
        .expect("нет строки с нулевым размером");
    assert_eq!(number(empty, 8), number(empty, 10));
    assert_eq!(number(empty, 9), number(empty, 11));
}

/// ⚠️ РАСХОЖДЕНИЕ ПОРТА, зафиксированное таблицей, а не починенное здесь.
///
/// Оригинал кладёт размер в поля КАК ЕСТЬ и считает регион по нему: `Grid::new(100, 100, -3, 5)`
/// даёт у него правый край `70`, то есть ЛЕВЕЕ левого. Порт (`Grid::new`) зажимает размер
/// нулём (`width.max(0)`) и отдаёт `100`. На шипнутых данных отрицательных размеров нет
/// (`atoi` пустой ячейки — это `0`), поэтому в игре разница не видна; решать, приводить ли порт
/// к букве оригинала, — не дело оракла.
#[test]
fn a_negative_size_is_a_known_divergence_recorded_by_the_table() {
    let rows = gold("grid_ctor_region.tsv");
    let negative: Vec<&Vec<String>> = rows
        .iter()
        .filter(|row| number(row, 2) < 0 || number(row, 3) < 0)
        .collect();
    assert!(
        negative.len() >= 4,
        "сетка обязана содержать отрицательные размеры: {}",
        negative.len()
    );
    for row in negative {
        let (x, y) = (number(row, 0), number(row, 1));
        let (width, height) = (number(row, 2), number(row, 3));
        // Оригинал: размер сохраняется знаковым и регион считается по нему.
        assert_eq!((number(row, 6), number(row, 7)), (width, height));
        assert_eq!(number(row, 10), x + 10 * width);
        assert_eq!(number(row, 11), y + 10 * height);
        // Порт: зажат нулём. Тест держит РАСХОЖДЕНИЕ, чтобы оно не исчезло молча.
        let grid = Grid::new(x, y, width, height);
        assert_eq!(grid.width(), width.max(0));
        assert_eq!(grid.height(), height.max(0));
        assert_eq!(
            grid.region(),
            [x, y, x + 10 * width.max(0), y + 10 * height.max(0)]
        );
    }
}
