//! Дифф-оракл ВЫБОРА КЛЕТКИ в зоне расстановки: порт против того, что оригинал РЕАЛЬНО делает.
//!
//! Таблица `crates/kdgame/oracle/gold/spawn_cell_draw.tsv` снята ИСПОЛНЕНИЕМ байтов
//! `kdgame.exe` (`tools/emu_oracle.py` + `tools/gen_gold_spawn_cell.py`), а не нашим чтением
//! дизассемблера — `crates/kdgame/oracle/EMULATOR-ORACLE.md`. `sub_515B80` там исполняется
//! целиком, вместе с настоящим жребием `0x515BA1 call 0x510C20`; подменён только предикат
//! «клетка годится» (слот 9), и ровно так же устроен порт-зонд
//! [`kdgame::logic::spawn_runtime::probe_order_for_tests`].
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_spawn_cell.py`.
//!
//! Что здесь диффится и почему именно это. `draw_free_hex` отдаёт только ИТОГ — одну клетку, — а
//! разойтись с оригиналом он может двумя способами, которых итог не показывает: ПОРЯДКОМ опроса
//! (первый цикл случайный, второй сплошной) и ЧИСЛОМ потраченных жребиев (всё, что тянет
//! случайные числа после расстановки, зависит от него). Поэтому диффится последовательность
//! опрошенных клеток целиком, а расход потока проверяется отдельным тестом по колонке
//! `rng_after`.
//!
//! Целочисленные состояния согласованы так: генератор сеет глобал `0x702B44` числом `seed`,
//! порт — `Lehmer::with_states(seed, seed)`, чей первый аргумент и есть то же состояние
//! (`crates/kdgame/src/logic/rng.rs`, раскладка `.data` по `0x702B40`). Вещественный поток в
//! этой функции не участвует.

use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn_runtime::probe_order_for_tests;
use std::path::Path;

/// Строка таблицы, разобранная по колонкам её шапки.
struct Row {
    set: String,
    seed: u32,
    count: usize,
    /// `none` в таблице — «годных клеток нет»; в порт это уходит номером вне зоны.
    free: usize,
    result: u8,
    probes: Vec<usize>,
    probe_via: Vec<String>,
    out_cell: i64,
    rng_after: u32,
}

impl Row {
    fn label(&self) -> String {
        format!(
            "{} seed={} count={} free={}",
            self.set,
            self.seed,
            self.count,
            if self.free > self.count {
                "none".to_owned()
            } else {
                self.free.to_string()
            }
        )
    }
}

/// «Годных клеток нет»: любой номер за пределами зоны, ровно как `NO_FREE` у генератора.
const NO_FREE: usize = usize::MAX;

fn gold() -> Vec<Row> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("oracle/gold/spawn_cell_draw.tsv");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .skip(1) // строка заголовка
        .map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            assert_eq!(cells.len(), 9, "колонок в строке {line:?}");
            let parse = |index: usize| -> u64 {
                cells[index]
                    .parse()
                    .unwrap_or_else(|error| panic!("колонка {index} = {:?}: {error}", cells[index]))
            };
            Row {
                set: cells[0].to_owned(),
                seed: parse(1) as u32,
                count: parse(2) as usize,
                free: if cells[3] == "none" {
                    NO_FREE
                } else {
                    parse(3) as usize
                },
                result: parse(4) as u8,
                probes: cells[5]
                    .split(',')
                    .map(|value| value.parse().expect("номер клетки"))
                    .collect(),
                probe_via: cells[6].split(',').map(str::to_owned).collect(),
                out_cell: cells[7].parse().expect("клетка в приёмнике"),
                rng_after: parse(8) as u32,
            }
        })
        .collect()
}

/// ⭐ Главный дифф: порт опрашивает КЛЕТКИ В ТОМ ЖЕ ПОРЯДКЕ, что и оригинал, на каждой строке
/// таблицы. Каждый номер первого цикла — это ответ настоящего `sub_510C20`, так что совпадение
/// последовательности пиннит и сам жребий, и число попыток, и момент раннего выхода.
#[test]
fn the_port_probes_the_same_cells_in_the_same_order_as_the_original() {
    let rows = gold();
    assert!(rows.len() >= 39, "таблица усохла: {} строк", rows.len());
    for row in &rows {
        let mut rng = Lehmer::with_states(row.seed, row.seed);
        let probed = probe_order_for_tests(row.count, row.free, &mut rng);
        assert_eq!(probed, row.probes, "{}", row.label());
    }
}

/// Итог функции и то, что осталось в приёмнике, — производные того же прохода: нашлась клетка
/// ровно тогда, когда последний опрошенный номер и есть годный, и именно он лежит в приёмнике.
/// ⚠️ В ветке «не нашлось» приёмник всё равно НЕ пуст: первый цикл пишет кандидата ДО проверки
/// (`0x515BB0 mov [esi],ecx`), поэтому там остаётся последний случайный номер.
#[test]
fn the_result_and_the_receiver_follow_from_the_same_pass() {
    for row in gold() {
        let found = row.probes.last().copied() == Some(row.free);
        assert_eq!(
            u8::from(found),
            row.result,
            "{}: итог функции против последнего опроса",
            row.label()
        );
        let expected_receiver = if found {
            row.free
        } else {
            // Последний кандидат ПЕРВОГО цикла: второй цикл в приёмник ничего не пишет,
            // пока предикат не согласился.
            row.probes[row.count - 1]
        };
        assert_eq!(
            row.out_cell,
            expected_receiver as i64,
            "{}: что осталось в приёмнике",
            row.label()
        );
    }
}

/// ⭐ Расход потока. Колонка `rng_after` — состояние `0x702B44` ПОСЛЕ прогона оригинала: если оно
/// равно зерну, жребий не тратился вовсе. Порт обязан вести себя так же, иначе всё, что тянет
/// случайные числа следом за расстановкой, поедет.
///
/// Именно этим и ценна зона из ОДНОЙ клетки: `sub_50B750` при `span == 0` возвращает `min`, не
/// коснувшись генератора ([ДИЗ] `0x50B760`), и таблица это подтверждает исполнением.
#[test]
fn a_single_cell_zone_costs_no_draw_and_every_other_zone_does() {
    let mut single_cell_rows = 0;
    for row in gold() {
        let before = Lehmer::with_states(row.seed, row.seed);
        let mut rng = before;
        let _ = probe_order_for_tests(row.count, row.free, &mut rng);
        let original_moved = row.rng_after != row.seed;
        assert_eq!(
            rng != before,
            original_moved,
            "{}: поток сдвинулся у порта {:?}, у оригинала {original_moved}",
            row.label(),
            rng != before
        );
        if row.count == 1 {
            single_cell_rows += 1;
            assert!(
                !original_moved,
                "{}: зона из одной клетки не должна тратить жребий",
                row.label()
            );
        }
    }
    assert!(
        single_cell_rows >= 6,
        "строк с зоной из одной клетки всего {single_cell_rows}"
    );
}

/// Таблица, снятая неверно, выглядит как зелёный оракл (ловушка `gen_gold_m7.py`), поэтому
/// проверяется и она сама: набор «все заняты» обязан давать РОВНО `2 × count` опросов, из них
/// первые `count` — из приёмника (первый цикл), вторые — прямо из вектора и строго по
/// возрастанию, а среди случайных попыток обязаны быть повторы (иначе это не жребий, а перебор).
#[test]
fn the_table_itself_shows_two_loops_and_a_real_draw() {
    let mut repeats_seen = false;
    let mut checked = 0;
    for row in gold() {
        if row.set != "all_occupied" {
            continue;
        }
        checked += 1;
        assert_eq!(row.probes.len(), 2 * row.count, "{}", row.label());
        assert_eq!(row.probe_via.len(), row.probes.len(), "{}", row.label());
        assert!(
            row.probe_via[..row.count].iter().all(|via| via == "out"),
            "{}: первый цикл берёт кандидата из приёмника",
            row.label()
        );
        assert!(
            row.probe_via[row.count..].iter().all(|via| via == "zone"),
            "{}: второй цикл берёт кандидата прямо из вектора",
            row.label()
        );
        assert_eq!(
            row.probes[row.count..].to_vec(),
            (0..row.count).collect::<Vec<_>>(),
            "{}: второй цикл идёт подряд от нуля",
            row.label()
        );
        let random = &row.probes[..row.count];
        let mut sorted = random.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.len() < random.len() {
            repeats_seen = true;
        }
    }
    assert!(checked >= 9, "строк набора all_occupied всего {checked}");
    assert!(
        repeats_seen,
        "ни в одной строке нет повторов -- первый цикл не похож на жребий"
    );
}
