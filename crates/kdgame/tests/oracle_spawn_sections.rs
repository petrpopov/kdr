//! Дифф расстановки с ИСПОЛНЕНИЕМ байтов оригинала: порядок трёх секций.
//! Таблицу снимает `tools/gen_gold_spawn_sections.py`.

use std::path::Path;

fn gold(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("oracle/gold")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("нет таблицы {}: {error}", path.display()))
}

fn recorded_order() -> Vec<String> {
    gold("spawn_section_order.tsv")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .skip(1) // строка заголовка
        .map(|line| {
            line.split('\t')
                .nth(1)
                .unwrap_or_else(|| panic!("нет колонки section в строке {line:?}"))
                .to_owned()
        })
        .collect()
}

/// Порядок, в котором ОРИГИНАЛ обходит секции, снятый заглушками: техника, люди, торговцы.
#[test]
fn the_original_seats_vehicles_then_people_then_traders() {
    assert_eq!(recorded_order(), vec!["vehicles", "people", "traders"]);
}

/// И тот же порядок в порту.
///
/// Тело закомментировано: константы `SECTION_ORDER` в порту ещё нет, её заводит задача `U3`.
/// Когда она появится, здесь должно оказаться дословно следующее:
///
/// ```ignore
/// use kdgame::logic::spawn::Section;
/// use kdgame::logic::spawn_runtime::SECTION_ORDER;
///
/// let ours: Vec<String> = SECTION_ORDER
///     .iter()
///     .map(|section| match section {
///         Section::People => "people",
///         Section::Vehicles => "vehicles",
///         Section::Traders => "traders",
///     })
///     .map(str::to_owned)
///     .collect();
/// assert_eq!(ours, recorded_order());
/// ```
#[test]
#[ignore = "включается задачей U3, когда в порту появится SECTION_ORDER"]
fn the_port_walks_the_sections_in_the_original_order() {
    todo!("U3: константа SECTION_ORDER появится задачей U3")
}
