//! Дифф-оракл общего списка сущностей: порт против того, что оригинал РЕАЛЬНО делает.
//!
//! Четыре таблицы `crates/kdgame/oracle/gold/registry_*.tsv` сняты ИСПОЛНЕНИЕМ байтов
//! `kdgame.exe` (`tools/gen_gold_registry.py`, задача `R3a`), а не нашим чтением дизассемблера —
//! разбор в `crates/kdgame/oracle/EMULATOR-ORACLE.md`, раздел от 2026-08-23. Реестр там —
//! настоящий глобал `0x70F648` в отображённом образе, а `sub_5205F0` / `sub_513AF0` /
//! `sub_5206F0` / `sub_516E90` / `sub_50DD10` / `sub_51F590` исполняются целиком, со своих
//! прологов; единственная заглушка — деструктор сущности.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_registry.py`.
//!
//! ⛔ **Таблицы не трогать.** Если порт с ними разошёлся, прав оригинал.
//!
//! # Что здесь диффится и почему именно это
//!
//! Арифметику отбора по трём группам битов чтением подтвердить нельзя: три маски, побитовое
//! пересечение, средняя сравнивается ОДНИМ БАЙТОМ, два предела зашиты в шаг, а не приходят
//! аргументом. Каждая из этих четырёх особенностей ломает «очевидную» реализацию молча, и
//! каждая держится здесь строкой таблицы, а не комментарием:
//!
//! * маска команды `0xFFFFFFFB` против отряда (`0x10104`) — по байту отказ, по слову приём;
//! * маска вида `0xFFFFFFFF` против слова без вида (`0x10004`) — предел `0x700`;
//! * маска состояния `0xFFFFFFFF` против бита 18 (`0x40104`) — предел `0x3B0000`;
//! * маска команды `0x04` против слова `0x10101` — нужны ВСЕ ТРИ пересечения сразу.
//!
//! ⚠️ Раскладки `synthetic` и `edges` держат слова вида, каких в игре не бывает (два бита группы
//! `0x700` сразу, ни одного бита вида, занятый слот `0`). Это нарочно: без них вопрос
//! «пересечение или равенство» неразрешим. В порт как данные они не переносятся — только сюда.

use kdgame::logic::registry::{selects, EntityWord, Registry, ANY_PLACE, ANY_TEAM, SLOTS};
use std::path::Path;

/// Раскладка занятости: `слот -> слово вида`, в порядке возрастания слота.
type Layout = Vec<(usize, u32)>;

/// Читает таблицу: выкидывает комментарии и пустые строки, сверяет шапку, отдаёт строки уже
/// разрезанными по табуляции.
///
/// ⚠️ Шапка сверяется, а не пропускается вслепую: переставленные колонки выглядели бы как
/// расхождение ПОРТА с оригиналом, и следующая сессия ушла бы искать несуществующий дефект.
///
/// ⛔ **Имя `gold` — не вкус, а договорённость всего пакета** (так же названы читалки в
/// `oracle_m6_math.rs`, `oracle_cursor.rs` и ещё пятнадцати файлах). По нему `tools/portmap_gen.py`
/// отличает «доказано ИСПОЛНЕНИЕМ байтов оригинала» от «доказано нашим чтением»: всё, что
/// названо внутри проверки, зовущей `gold(...)`, попадает в класс `verified: gold`. Переименуешь
/// — реестр соответствий молча занизит класс доказательства четырёх функций реестра.
fn gold(name: &str, columns: &[&str], minimum_rows: usize) -> Vec<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("oracle/gold")
        .join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut lines = text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty());
    let header: Vec<&str> = lines.next().expect("таблица пуста").split('\t').collect();
    assert_eq!(header, columns, "{name}: шапка таблицы не та");
    let rows: Vec<Vec<String>> = lines
        .map(|line| {
            let cells: Vec<String> = line.split('\t').map(str::to_owned).collect();
            assert_eq!(
                cells.len(),
                columns.len(),
                "{name}: колонок в строке {line:?}"
            );
            cells
        })
        .collect();
    assert!(
        rows.len() >= minimum_rows,
        "{name}: таблица усохла -- {} строк, ждали не меньше {minimum_rows}",
        rows.len()
    );
    rows
}

/// `0x1f` или `31` — генератор пишет маски и слова в hex, номера слотов десятичными.
fn number(cell: &str) -> u32 {
    match cell.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).expect("шестнадцатеричное число"),
        None => cell.parse().expect("десятичное число"),
    }
}

/// Колонка `slots`: `2:0x10101,3:0x10102,...`, либо `none`.
fn layout(cell: &str) -> Layout {
    if cell == "none" {
        return Vec::new();
    }
    cell.split(',')
        .map(|pair| {
            let (slot, word) = pair.split_once(':').expect("пара слот:слово");
            (slot.parse::<usize>().expect("номер слота"), number(word))
        })
        .collect()
}

/// Колонка `yielded` / `baseline`: номера слотов через запятую, либо `none`.
fn slots(cell: &str) -> Vec<usize> {
    if cell == "none" {
        return Vec::new();
    }
    cell.split(',')
        .map(|value| value.parse().expect("номер слота"))
        .collect()
}

/// Колонка `occupied` таблицы добавления: диапазоны `1-3,7,9,200,255`, либо `none`.
fn ranges(cell: &str) -> Vec<usize> {
    if cell == "none" {
        return Vec::new();
    }
    let mut out = Vec::new();
    for part in cell.split(',') {
        match part.split_once('-') {
            Some((from, to)) => {
                let from: usize = from.parse().expect("начало диапазона");
                let to: usize = to.parse().expect("конец диапазона");
                out.extend(from..=to);
            }
            None => out.push(part.parse().expect("номер слота")),
        }
    }
    out
}

/// Реестр, засеянный раскладкой строки. Нагрузка — сам номер слота: она в этих таблицах не
/// участвует, но должна пережить обход и удаление, иначе «удалили не ту запись» будет незаметно.
fn seeded(layout: &Layout) -> Registry<usize> {
    let mut registry = Registry::new();
    for &(slot, word) in layout {
        registry.seed_for_tests(slot, EntityWord::from_raw(word), slot);
    }
    registry
}

/// Где две последовательности разошлись впервые. Печатать два списка целиком бесполезно.
fn first_difference(port: &[usize], gold: &[usize]) -> String {
    match port.iter().zip(gold).position(|(a, b)| a != b) {
        Some(index) => format!(
            "позиция {index}: у порта {}, у оригинала {}",
            port[index], gold[index]
        ),
        None => format!("длина: у порта {}, у оригинала {}", port.len(), gold.len()),
    }
}

// ---------------------------------------------------------------------------------------------
// 1. Обход: begin -> ++ -> end
// ---------------------------------------------------------------------------------------------

const WALK_COLUMNS: [&str; 7] = [
    "layout",
    "slots",
    "kind_mask",
    "team_mask",
    "state_mask",
    "yielded",
    "n",
];

/// ⭐ Главный дифф: при каждой тройке масок порт выдаёт ТЕ ЖЕ слоты в том же порядке.
#[test]
fn the_port_walks_the_same_slots_in_the_same_order_as_the_original() {
    for row in gold("registry_iter_walk.tsv", &WALK_COLUMNS, 256) {
        let registry = seeded(&layout(&row[1]));
        let yielded: Vec<usize> = registry
            .walk(number(&row[2]), number(&row[3]), number(&row[4]))
            .map(|(slot, entry)| {
                // Обход отдаёт номер вместе с ЗАПИСЬЮ, и она обязана быть той самой: нагрузка
                // засеянной раскладки — сам номер слота.
                assert_eq!(
                    *entry.payload(),
                    slot,
                    "{}: обход выдал чужую запись",
                    row[0]
                );
                slot
            })
            .collect();
        let expected = slots(&row[5]);
        assert_eq!(
            yielded,
            expected,
            "{} kind={} team={} state={} -- {}",
            row[0],
            row[2],
            row[3],
            row[4],
            first_difference(&yielded, &expected)
        );
        assert_eq!(
            yielded.len(),
            row[6].parse::<usize>().expect("счётчик"),
            "{}: колонка n не сходится со списком выдачи",
            row[0]
        );
    }
}

/// ⭐ Четыре различающие строки, названные поимённо: без них таблица приняла бы наивную
/// реализацию, и молчаливое вырождение сетки прошло бы незамеченным.
///
/// Каждая проверяется вместе со СПУТНИКОМ («а вот эта запись выдаётся»), иначе «не выдана»
/// объяснялось бы тем, что обход не выдаёт вообще ничего.
#[test]
fn the_four_discriminating_rows_are_present_and_still_discriminate() {
    let rows = gold("registry_iter_walk.tsv", &WALK_COLUMNS, 256);
    let find = |kind: &str, team: &str, state: &str| -> Vec<usize> {
        let row = rows
            .iter()
            .find(|row| row[0] == "mixed" && row[2] == kind && row[3] == team && row[4] == state)
            .unwrap_or_else(|| {
                panic!("в таблице нет различающей строки mixed {kind}/{team}/{state}")
            });
        slots(&row[5])
    };

    // 1. Маска команды сравнивается БАЙТОМ: 0xFB & 0x04 == 0.
    let map_entry = find("0x700", "0xfffffffb", "0x3b0000");
    assert!(!map_entry.contains(&4), "отряд снесён заходом на карту");
    assert!(map_entry.contains(&2), "спутник: слот 2 обязан быть выдан");

    // 2. Предел 0x700 зашит в шаг.
    let widest_kind = find("0xffffffff", "0xff", "0x3b0000");
    assert!(!widest_kind.contains(&12), "слово без вида стало видимым");
    assert!(
        widest_kind.contains(&2),
        "спутник: слот 2 обязан быть выдан"
    );

    // 3. Предел 0x3B0000 зашит в шаг: бит 18 обход не видит.
    let widest_state = find("0x700", "0xff", "0xffffffff");
    assert!(!widest_state.contains(&10), "бит 18 стал видимым");
    assert!(
        widest_state.contains(&2),
        "спутник: слот 2 обязан быть выдан"
    );

    // 4. Нужны все три пересечения сразу.
    let squad_only = find("0x700", "0x4", "0x3b0000");
    assert!(!squad_only.contains(&2), "отбор стал «любое из трёх»");
    assert!(squad_only.contains(&4), "спутник: отряд обязан быть выдан");
}

/// ⭐ Сам ОТБОР одной записи, а не только порядок обхода: `selects` сверяется с исполненной
/// таблицей поштучно.
///
/// Обход выше проверяет `selects` только косвенно — «выдал те же слоты» верно и у реализации,
/// которая ошибается сразу на двух записях подряд и тем себя маскирует. Здесь для КАЖДОЙ записи
/// каждой раскладки решение порта сверяется с тем, попала ли эта запись в выдачу оригинала.
#[test]
fn the_selection_of_a_single_entry_matches_the_original_entry_by_entry() {
    let mut decisions = 0;
    for row in gold("registry_iter_walk.tsv", &WALK_COLUMNS, 256) {
        let yielded = slots(&row[5]);
        let (kind_mask, team_mask, place_mask) =
            (number(&row[2]), number(&row[3]), number(&row[4]));
        for (slot, word) in layout(&row[1]) {
            let ours = selects(EntityWord::from_raw(word), kind_mask, team_mask, place_mask);
            assert_eq!(
                ours,
                yielded.contains(&slot),
                "{} kind={} team={} state={}: слот {slot} (слово {word:#x}) -- порт говорит \
                 {ours}, оригинал {}",
                row[0],
                row[2],
                row[3],
                row[4],
                yielded.contains(&slot)
            );
            decisions += 1;
        }
    }
    // Обе стороны решения встречаются: иначе «сошлось» объяснялось бы тем, что отбор всегда
    // отвечает одинаково.
    assert!(
        decisions > 1000,
        "решений отбора всего {decisions} -- таблица усохла"
    );
}

/// Занятый слот `0` ВЫДАЁТСЯ, хотя добавление его никогда не занимает: два края одного массива
/// расходятся, и обе половины сняты одним прогоном.
#[test]
fn the_walk_starts_at_slot_zero_while_the_numbering_starts_at_one() {
    let rows = gold("registry_iter_walk.tsv", &WALK_COLUMNS, 256);
    let edges: Vec<&Vec<String>> = rows.iter().filter(|row| row[0] == "edges").collect();
    assert!(
        edges.len() >= 16,
        "строк раскладки edges всего {}",
        edges.len()
    );
    let with_zero = edges
        .iter()
        .filter(|row| slots(&row[5]).contains(&0))
        .count();
    assert!(
        with_zero > 0,
        "ни одна строка edges не выдаёт слот 0 -- таблица потеряла край массива"
    );
}

// ---------------------------------------------------------------------------------------------
// 2. Добавление: номер = первая дырка с индекса 1
// ---------------------------------------------------------------------------------------------

const ADD_COLUMNS: [&str; 6] = [
    "layout",
    "occupied",
    "kind_word",
    "returned",
    "assigned",
    "slot_holds_entity",
];

/// ⭐ Номер сущности — первый свободный слот НАЧИНАЯ С ЕДИНИЦЫ, и он переиспользуется.
///
/// Монотонный счётчик прошёл бы `empty` и `contiguous_1_3` и упал бы на `hole_at_3`/`hole_at_1`;
/// поиск с нуля упал бы на `zero_taken`.
#[test]
fn the_number_handed_out_is_the_first_hole_from_one() {
    for row in gold("registry_add_slot.tsv", &ADD_COLUMNS, 9) {
        let mut registry = Registry::new();
        for slot in ranges(&row[1]) {
            registry.seed_for_tests(slot, EntityWord::from_raw(0x1_0101), slot);
        }
        let payload = 0xBEEF_usize;
        let assigned = registry.add(EntityWord::from_raw(number(&row[2])), payload);
        let expected: usize = row[4].parse().expect("номер");
        assert_eq!(assigned, expected, "{}: выданный номер", row[0]);
        assert_eq!(
            row[3], row[4],
            "{}: у оригинала возвращённое и записанное в сущность совпадают",
            row[0]
        );
        assert_eq!(
            registry.entry(assigned).map(|entry| *entry.payload()),
            (row[5] == "1").then_some(payload),
            "{}: реестр[номер] не указывает на добавленную сущность",
            row[0]
        );
        assert_eq!(
            registry.entry(assigned).map(|entry| entry.word().raw()),
            Some(number(&row[2])),
            "{}: слово вида изменилось при добавлении",
            row[0]
        );
    }
}

/// Раскладка `zero_taken` есть в таблице и говорит `1`: занятый слот 0 на выдачу не влияет.
#[test]
fn an_occupied_slot_zero_does_not_change_the_number_handed_out() {
    let rows = gold("registry_add_slot.tsv", &ADD_COLUMNS, 9);
    let row = rows
        .iter()
        .find(|row| row[0] == "zero_taken")
        .expect("в таблице нет раскладки zero_taken");
    assert_eq!(row[1], "0");
    assert_eq!(row[4], "1", "поиск дырки идёт с индекса 1, а не с нуля");
}

// ---------------------------------------------------------------------------------------------
// 3. Счёт: это проход, а не счётчик
// ---------------------------------------------------------------------------------------------

const COUNT_COLUMNS: [&str; 4] = ["layout", "slots", "kind_mask", "n"];

/// ⭐ `sub_50DD10` — проход с двумя зашитыми «не сужать»; порт считает тем же обходом.
#[test]
fn counting_is_the_same_walk_with_both_other_masks_wide_open() {
    for row in gold("registry_count.tsv", &COUNT_COLUMNS, 20) {
        let registry = seeded(&layout(&row[1]));
        let counted = registry.walk(number(&row[2]), ANY_TEAM, ANY_PLACE).count();
        assert_eq!(
            counted,
            row[3].parse::<usize>().expect("счётчик"),
            "{} kind={}: счёт",
            row[0],
            row[2]
        );
    }
}

/// `0x700` не равен сумме `0x100 + 0x200 + 0x400`, если в группе вида не ровно один бит:
/// на `synthetic` равенство ломается в обе стороны, и это ловит реализацию, где вид считается
/// перечислением, а не набором битов.
#[test]
fn the_kind_group_is_a_bit_set_and_not_an_enumeration() {
    let rows = gold("registry_count.tsv", &COUNT_COLUMNS, 20);
    let of = |layout_name: &str, mask: &str| -> usize {
        rows.iter()
            .find(|row| row[0] == layout_name && row[2] == mask)
            .unwrap_or_else(|| panic!("нет строки {layout_name} kind={mask}"))[3]
            .parse()
            .expect("счётчик")
    };
    let sum = of("synthetic", "0x100") + of("synthetic", "0x200") + of("synthetic", "0x400");
    assert_ne!(
        sum,
        of("synthetic", "0x700"),
        "на synthetic сумма трёх видов обязана разойтись с 0x700"
    );
    assert_eq!(
        of("mixed", "0x100") + of("mixed", "0x200") + of("mixed", "0x400"),
        of("mixed", "0x700"),
        "на mixed, где у каждого слова ровно один бит вида, они обязаны совпасть"
    );
}

// ---------------------------------------------------------------------------------------------
// 4. Удаление посреди обхода
// ---------------------------------------------------------------------------------------------

const ERASE_COLUMNS: [&str; 12] = [
    "layout",
    "slots",
    "kind_mask",
    "team_mask",
    "state_mask",
    "erase_at_step",
    "erase_target",
    "erased_slot",
    "yielded",
    "baseline",
    "slot_after",
    "dtor_called",
];

/// ⭐ Ограничение №1 спеки, снятое ИСПОЛНЕНИЕМ: удалять во время обхода законно, потому что слот
/// обнуляется, а массив НЕ уплотняется.
///
/// Вектор с уплотнением дал бы здесь другую последовательность: удаление текущего слота сдвинуло
/// бы ещё не выданные записи, и следующая выпала бы из выдачи.
#[test]
fn erasing_mid_walk_matches_the_original_slot_for_slot() {
    for row in gold("registry_erase_during_walk.tsv", &ERASE_COLUMNS, 32) {
        let victim: usize = row[7].parse().expect("удаляемый слот");
        let baseline = slots(&row[9]);
        let step_at: usize = row[5].parse().expect("номер шага");
        // Таблица проверяется и сама: `erased_slot` обязан следовать из `erase_target` и
        // `baseline`, иначе строка испорчена и дифф проверял бы не то, что заявлено.
        let expected_victim = match row[6].as_str() {
            "current" => baseline[step_at],
            "ahead" => baseline[step_at + 1],
            "ahead_two" => baseline[step_at + 2],
            "behind" => baseline[step_at - 1],
            other => panic!("неизвестная цель удаления {other:?}"),
        };
        assert_eq!(
            victim, expected_victim,
            "строка {row:?}: erased_slot не следует из erase_target"
        );

        let mut registry = seeded(&layout(&row[1]));
        let mut cursor = registry.begin(number(&row[2]), number(&row[3]), number(&row[4]));
        let mut yielded = Vec::new();
        let mut index = 0;
        let mut erased_payload = None;
        while let Some(slot) = cursor.slot() {
            yielded.push(slot);
            if index == step_at {
                // Деструктор оригинала (`0x51F5CD`) здесь — обычное владение: нагрузка уходит
                // вызывающему. Колонка `dtor_called` держит именно ветку успеха.
                erased_payload = Some(registry.erase(victim));
            }
            cursor.step(&registry);
            index += 1;
        }
        let expected = slots(&row[8]);
        assert_eq!(
            yielded,
            expected,
            "{} шаг {step_at} {} слот {victim} -- {}",
            row[0],
            row[6],
            first_difference(&yielded, &expected)
        );
        assert_eq!(
            erased_payload,
            Some(victim),
            "удалена не та запись: нагрузка не совпала с номером слота"
        );
        assert_eq!(row[10], "0", "колонка slot_after: слот обязан быть обнулён");
        assert_eq!(row[11], "1", "колонка dtor_called: ветка успеха");
        assert!(
            !registry.is_occupied(victim),
            "слот {victim} не обнулён после удаления"
        );
        // Соседи не сдвинулись: всё, что было в раскладке и не удалено, лежит на своём месте.
        for &(slot, word) in &layout(&row[1]) {
            if slot == victim {
                continue;
            }
            assert_eq!(
                registry.entry(slot).map(|entry| entry.word().raw()),
                Some(word),
                "{}: слот {slot} сдвинулся -- массив уплотнили",
                row[0]
            );
        }
    }
}

/// Строки «слот впереди» обязаны показывать ПРОПУСК удалённого, иначе таблица ничего не
/// доказывает: без них «удаление ничего не меняет» объяснялось бы тем, что удаления не было.
#[test]
fn the_table_itself_shows_the_erased_slot_ahead_dropping_out() {
    let rows = gold("registry_erase_during_walk.tsv", &ERASE_COLUMNS, 32);
    let mut ahead = 0;
    for row in &rows {
        if !row[6].starts_with("ahead") {
            continue;
        }
        ahead += 1;
        let yielded = slots(&row[8]);
        let baseline = slots(&row[9]);
        let victim: usize = row[7].parse().expect("удаляемый слот");
        assert!(baseline.contains(&victim) && !yielded.contains(&victim));
        assert_eq!(yielded.len() + 1, baseline.len());
    }
    assert!(ahead >= 8, "строк «слот впереди» всего {ahead}");
    let unchanged = rows
        .iter()
        .filter(|row| row[6] == "current" || row[6] == "behind")
        .filter(|row| slots(&row[8]) == slots(&row[9]))
        .count();
    assert!(
        unchanged >= 8,
        "строк, где удаление ничего не изменило, всего {unchanged}"
    );
}

/// Все четыре таблицы описывают ОДИН массив на 256 слотов: номер слота нигде не выходит за
/// границу, и раскладки занимают её край.
#[test]
fn every_table_stays_inside_one_array_of_256_slots() {
    let mut saw_last = false;
    for row in gold("registry_iter_walk.tsv", &WALK_COLUMNS, 256) {
        for (slot, _) in layout(&row[1]) {
            assert!(slot < SLOTS, "слот {slot} вне массива");
            saw_last |= slot == SLOTS - 1;
        }
    }
    for row in gold("registry_add_slot.tsv", &ADD_COLUMNS, 9) {
        for slot in ranges(&row[1]) {
            assert!(slot < SLOTS, "слот {slot} вне массива");
            saw_last |= slot == SLOTS - 1;
        }
        assert!(row[4].parse::<usize>().expect("номер") < SLOTS);
    }
    assert!(saw_last, "ни одна раскладка не занимает последний слот");
}
