use super::*;
use crate::logic::grid::{Hex, HexProperty};
use crate::logic::items::DamageType;
use crate::logic::people::{PersonInfo, PersonRole, TechDamage, TechInfo, TechKind, TechSize};
use std::collections::BTreeMap;

fn person(name: &str) -> PersonInfo {
    PersonInfo {
        sys_name: name.to_owned(),
        name: name.to_owned(),
        role: PersonRole::Unknown,
        health: 0,
        strength: 0,
        dexterity: 0,
        reaction: 0,
        accuracy: 0,
        morale: 0,
        wisdom: 0,
        mechanics: 0,
        sight_radius: 0,
        sight_angle: 0,
        experience: 0,
        flame_res: 0,
        electric_res: 0,
        shock_res: 0,
        base_levelup: 0,
        levelup_rise: 0,
        fibre: 0.0,
        force: String::new(),
        description: None,
        animations: String::new(),
        skin: String::new(),
        suits: [String::new(), String::new(), String::new(), String::new()],
        scuba: None,
        danger_points: 0,
        shot_bones: Vec::new(),
        view_bone: String::new(),
        rank: 0,
        cannot_dismiss: false,
        can_swap: false,
        can_use_scuba: false,
        ai_min_damage: 0.5,
        ai_min_accuracy: 70,
    }
}

fn tech(name: &str) -> TechInfo {
    TechInfo {
        sys_name: name.to_owned(),
        name: name.to_owned(),
        size: TechSize::Unknown,
        kind: TechKind::Unknown,
        movepoints: 0,
        basic_damage: TechDamage {
            amount: 0,
            damage_type: DamageType::None,
        },
        additional_damage: TechDamage {
            amount: 0,
            damage_type: DamageType::None,
        },
        death_damage: TechDamage {
            amount: 0,
            damage_type: DamageType::None,
        },
        death_radius: 0.0,
        death_effect: String::new(),
        range: 0.0,
        radius: 0.0,
        accuracy: 0,
        shots: 0,
        quality: 0,
        mp_shot: 0,
        shells_effect: String::new(),
        fall_off: 0,
        weapon_icon: String::new(),
        ammo_info: String::new(),
        skin: String::new(),
        flash_effect: String::new(),
        trace_effect: String::new(),
        hit_effect: String::new(),
        shell: String::new(),
        capacity: 0,
        dexterity: 0,
        reaction: 0,
        sight_radius: 0,
        sight_angle: 0,
        drive: 0,
        intelligence: 0,
        armor: DamageType::None,
        health: 0,
        experience_for_kill: 0,
        experience_for_hack: 0,
        shot_sound: String::new(),
        move_sound: String::new(),
        lazy_sound: String::new(),
        damage_sound: String::new(),
        explode_sound: String::new(),
        engine_sound: String::new(),
        description: None,
        danger_points: 0,
        shot_bones: Vec::new(),
        view_bone: None,
    }
}

fn people_tables() -> PeopleTables {
    PeopleTables {
        people: BTreeMap::from([("loris".to_owned(), person("loris"))]),
        tech: BTreeMap::from([("patrol_drone".to_owned(), tech("patrol_drone"))]),
        // Размещение анимационного соединения не читает (`person_is_known` смотрит только
        // `people`/`tech`), строки `vehicle.txt` юнит-тестам не нужны.
        vehicles: BTreeMap::new(),
        // Колонка торговца важна только для жребия ассортимента; тесты, которым она нужна, строят
        // свою (`a_seated_trader_gets_its_column_rolled_into_stock`).
        traders: crate::logic::trade::TraderTable::default(),
    }
}

/// Минимальная сетка в 3 гекса, 1 регион: три гекса в ряд, все в зоне `"loris1"`, в разных позициях.
fn grid_with_zone_of(count: usize) -> Grid {
    let hexes: Vec<Hex> = (0..count)
        .map(|index| Hex {
            center: [index as f32, 0.0, 0.0],
            costs: [100; 6],
            property: Some(0),
        })
        .collect();
    Grid {
        level: "test".to_owned(),
        width: count,
        height: 1,
        hex_size: 1.0,
        hexes,
        properties: vec![HexProperty {
            region_name: "loris1".to_owned(),
            ..HexProperty::default()
        }],
    }
}

/// Прямоугольная сетка `width * height`, все гексы в зоне `"loris1"` (ряд из 3 гексов
/// [`grid_with_zone_of`] — одна клетка в высоту, и кольца следа целиком уходят за неё).
fn grid_of(width: usize, height: usize) -> Grid {
    let hexes: Vec<Hex> = (0..width * height)
        .map(|index| Hex {
            center: [index as f32, 0.0, 0.0],
            costs: [100; 6],
            property: Some(0),
        })
        .collect();
    Grid {
        level: "test".to_owned(),
        width,
        height,
        hex_size: 1.0,
        hexes,
        properties: vec![HexProperty {
            region_name: "loris1".to_owned(),
            ..HexProperty::default()
        }],
    }
}

fn entry(overrides: impl FnOnce(&mut SpawnEntry)) -> SpawnEntry {
    let mut entry = SpawnEntry {
        section: Section::People,
        people: "loris".to_owned(),
        phase: Vec::new(),
        zone: "loris1".to_owned(),
        quantity: 1,
        label: "ss_p".to_owned(),
        direction: String::new(),
        team: "enemy".to_owned(),
        hands: ItemCell::Empty,
        implants: ItemCell::Empty,
        backpack: ItemCell::Empty,
        body: ItemCell::Empty,
        head: ItemCell::Empty,
        knee_left: ItemCell::Empty,
        knee_right: ItemCell::Empty,
        dont_spawn_if_no_space: false,
        record: 1,
    };
    overrides(&mut entry);
    entry
}

fn table_of(entries: Vec<SpawnEntry>) -> SpawnTable {
    SpawnTable {
        level: "test".to_owned(),
        entries,
    }
}

#[test]
fn empty_phase_is_accepted_only_by_the_scripted_spawn_selector() {
    assert!(
        phase_matches(&[], -1),
        "empty phase must match -1, the literal `spawnz` passes"
    );
    assert!(!phase_matches(&[], 0), "empty phase must NOT match phase 0");
    assert!(
        !phase_matches(&[], 3),
        "empty phase must NOT match any other phase"
    );
}

#[test]
fn a_nonempty_phase_list_only_matches_its_own_members() {
    assert!(phase_matches(&[0, 1, 2], 1));
    assert!(!phase_matches(&[0, 1, 2], 3));
    assert!(
        !phase_matches(&[0, 1, 2], -1),
        "a real phase list never matches the scripted-spawn selector"
    );
}

/// Сентинел «направления в данных нет» в ГОТОВЫХ единицах: `sub_54B1D0` возвращает `0.0` для ячейки
/// без дуг, а `sub_54A140` к тому времени всё прочитанное уже перевёл, так что `0.0` — хранимый
/// курс (взгляд вдоль `-Y`), не час. Воспроизводится, только пока [`parse_direction_arcs`] тоже
/// переводит: вынеси перевод ниже по потоку — `0.0` станет часом ноль, который `hour == 0 -> 12`
/// [`facing_degrees_from_clock_hour`] превратит в двенадцать (тело на `+Y`, на 180° от оригинала).
#[test]
fn an_empty_direction_cell_is_the_stored_zero_facing_and_consumes_no_draw() {
    let mut rng = Lehmer::new(99);
    let before = rng;
    let facing_degrees = resolve_direction("", &mut rng);
    assert_eq!(
        facing_degrees, 0.0,
        "an empty cell must yield the stored facing 0.0, not a clock hour"
    );
    let looking = crate::logic::facing::forward(facing_degrees.to_radians());
    assert!(
        (looking - glam::Vec2::new(0.0, -1.0)).length() < 1.0e-5,
        "the empty-cell body must look along -Y, got {looking:?}"
    );
    assert_eq!(
        rng, before,
        "an empty cell must not advance the generator at all"
    );
}

#[test]
fn a_single_number_cell_is_a_zero_span_arc() {
    // (f(a), 0): вещественный жребий всегда умножает нулевой разброс, результат всегда ровно
    // `f(a)`, какой бы f32 ни вернулся.
    let mut rng = Lehmer::new(1);
    assert_eq!(
        resolve_direction("12", &mut rng),
        facing_degrees_from_clock_hour(12.0)
    );
}

#[test]
fn a_two_number_cell_stays_within_its_own_arc() {
    // Часы 4..6 переводятся в УБЫВАЮЩИЕ градусы (-300 до -360): границы дуги — переведённые концы, не сырые.
    let low = facing_degrees_from_clock_hour(6.0);
    let high = facing_degrees_from_clock_hour(4.0);
    for seed in 1..200u32 {
        let mut rng = Lehmer::new(seed);
        let value = resolve_direction("4-6", &mut rng);
        assert!(
            (low..=high).contains(&value),
            "{value} outside [{low}, {high}]"
        );
    }
}

/// Перевод каждого конца при разборе (как оригинал) и перевод результата после жребия (как порт
/// недолго делал) обязаны совпасть для одного потока ГСЧ: отображение `f(h) = -30h - 180` аффинно,
/// интерполяция-затем-перевод равна переводу-затем-интерполяции,
/// жребий тратит те же два числа. Единственная причина, по которой старый порядок казался
/// безвредным, и почему исправление не потребовало перевывода углов данных.
#[test]
fn converting_before_the_roll_matches_converting_after_it() {
    /// Старый порядок: дуги в сырых часах, жребий, затем перевод.
    fn resolve_in_raw_hours(cell: &str, rng: &mut Lehmer) -> f32 {
        let arcs: Vec<(f32, f32)> = cell
            .split(',')
            .filter_map(|group| {
                let numbers: Vec<f32> = group
                    .split(|character: char| !(character.is_ascii_digit() || character == '.'))
                    .filter(|token| !token.is_empty())
                    .filter_map(|token| token.parse::<f32>().ok())
                    .collect();
                match numbers[..] {
                    [a] => Some((a, 0.0)),
                    [a, b] => Some((a, b - a)),
                    _ => None,
                }
            })
            .collect();
        if arcs.is_empty() {
            return facing_degrees_from_clock_hour(0.0);
        }
        let index = rng.next_below(arcs.len() as u32) as usize;
        let (base, span) = arcs[index];
        facing_degrees_from_clock_hour(base + rng.next_f32() * span)
    }

    for cell in ["12-1", "4-6", "1-12", "9", "12-1, 4-6", "3-3"] {
        for seed in 1..200u32 {
            let mut new_order = Lehmer::new(seed);
            let mut old_order = Lehmer::new(seed);
            let converted_first = resolve_direction(cell, &mut new_order);
            let converted_last = resolve_in_raw_hours(cell, &mut old_order);
            assert!(
                (converted_first - converted_last).abs() < 1.0e-3,
                "{cell:?} seed {seed}: converting first gave {converted_first}, converting \
                     last gave {converted_last}"
            );
            assert_eq!(
                new_order, old_order,
                "{cell:?} seed {seed}: the two orders must consume the same draws"
            );
        }
    }
}

#[test]
fn parse_direction_arcs_reads_the_shipped_clock_face_shape() {
    // `f(12) = -540`, `f(1) = -210`, `f(4) = -300`, `f(6) = -360`, `f(9) = -450`: дуги уже в
    // хранимых градусах, разбросы — разности переведённых концов.
    assert_eq!(
        parse_direction_arcs("12-1, 4-6"),
        [(-540.0, 330.0), (-300.0, -60.0)]
    );
    assert_eq!(parse_direction_arcs("9"), [(-450.0, 0.0)]);
    assert!(parse_direction_arcs("").is_empty());
}

// Правило сложности (`sub_50D980`).

#[test]
fn game_type_maps_onto_the_four_branches_of_the_compare_chain() {
    assert_eq!(Difficulty::from_config_int(0), Difficulty::Pink);
    assert_eq!(Difficulty::from_config_int(1), Difficulty::Paradise);
    assert_eq!(Difficulty::from_config_int(2), Difficulty::Reality);
    assert_eq!(Difficulty::from_config_int(3), Difficulty::HeroesFirst);
    assert_eq!(
        Difficulty::from_config_int(99),
        Difficulty::HeroesFirst,
        "the original's chain falls through for every integer past 2"
    );
    assert_eq!(
        Difficulty::from_config_int(-1),
        Difficulty::HeroesFirst,
        "`sub eax, 0` / `dec` / `dec` sends a negative game.type down the same fall-through"
    );
    assert_eq!(
        Difficulty::from_config_int(DEFAULT_GAME_TYPE),
        Difficulty::Reality,
        "`sub_48FC80(\"game.type\", 2)` -- an untouched install plays at 2"
    );
    assert_eq!(
        Difficulty::default(),
        Difficulty::from_config_int(DEFAULT_GAME_TYPE),
        "the derived Default must agree with the registered config default"
    );
}

/// Шесть констант прямо из образа (`0x6849D8`, `0x683710`, `0x689F04`, `0x68210C`, `0x685650`,
/// `0x682AB4`) — защита от описки, которую тест формулы поймал бы лишь косвенно.
#[test]
fn the_scale_and_floor_pairs_are_the_constants_the_image_loads() {
    assert_eq!(Difficulty::Pink.spawn_scale_and_floor(), (0.4, 0.0));
    assert_eq!(Difficulty::Paradise.spawn_scale_and_floor(), (0.6, 0.3));
    assert_eq!(Difficulty::Reality.spawn_scale_and_floor(), (0.8, 0.5));
    assert_eq!(Difficulty::HeroesFirst.spawn_scale_and_floor(), (1.0, 1.0));
}

/// Весь наблюдаемый эффект среза 1: пока никто не убит, правило — `ceil(quantity * scale)`; таблица
/// — потолок `f32`-произведения для каждой сложности, как считает `0x50D9EC..0x50D9F8`.
#[test]
fn with_nobody_dead_the_rule_is_the_ceiling_of_the_scaled_column() {
    // `(quantity, [easy, normal, hard, full])`
    let table: [(u32, [u32; 4]); 9] = [
        (0, [0, 0, 0, 0]),
        (1, [1, 1, 1, 1]),
        (2, [1, 2, 2, 2]),
        (3, [2, 2, 3, 3]),
        (4, [2, 3, 4, 4]),
        (5, [2, 3, 4, 5]),
        (7, [3, 5, 6, 7]),
        (10, [4, 6, 8, 10]),
        (13, [6, 8, 11, 13]),
    ];
    let levels = [
        Difficulty::Pink,
        Difficulty::Paradise,
        Difficulty::Reality,
        Difficulty::HeroesFirst,
    ];
    for (quantity, expected) in table {
        for (level, want) in levels.into_iter().zip(expected) {
            assert_eq!(
                difficulty_respawner_adjust(level, 0, quantity),
                want,
                "quantity {quantity} at {level:?}"
            );
        }
    }
}

/// Тело не масштабируется в небытие: потолок оставляет записи на одно тело одно тело при любой
/// сложности (поэтому уникальные персонажи остаются и на «Лёгкой»).
#[test]
fn a_single_body_survives_every_difficulty() {
    for level in [
        Difficulty::Pink,
        Difficulty::Paradise,
        Difficulty::Reality,
        Difficulty::HeroesFirst,
    ] {
        assert_eq!(difficulty_respawner_adjust(level, 0, 1), 1, "{level:?}");
    }
}

/// **Разделение `f32`-затем-`f64`, зафиксировано.** `mulss` округляет произведение до `f32` ДО
/// `cvtps2pd`/`ceil`, и два порядка расходятся в обе стороны:
/// * `5 * 0.8f` — ровно `4.0` в `f32`, но `4.0000000596…` в `f64`: порт целиком в `f64` поставил бы
///   пятое тело;
/// * `100 * 0.6f` — `60.0000038…` в `f32` (хранимая `0.6f` выше `0.6`), но ровно `60.0` при
///   десятичной константе `f64`: порт целиком в `f64` поставил бы 60. Ни «просто double», ни
///   «просто десятичные константы» оригинал не воспроизводят.
#[test]
fn the_multiply_rounds_to_f32_before_the_ceiling() {
    assert_eq!(difficulty_respawner_adjust(Difficulty::Reality, 0, 5), 4);
    assert_ne!(
        (5.0_f64 * f64::from(0.8_f32)).ceil() as u32,
        4,
        "the all-f64 route must actually differ here, or this test proves nothing"
    );

    assert_eq!(
        difficulty_respawner_adjust(Difficulty::Paradise, 0, 100),
        61
    );
    assert_eq!(
        (100.0_f64 * 0.6_f64).ceil() as u32,
        60,
        "the decimal-constant route must actually differ here too"
    );
}

/// Половина формулы, до которой из игры не достать (списка убитых в порту тогда не было), но она
/// реализована и должна оставаться верной: счёт не падает ниже `floor(total * frac)`, сколько бы ни
/// погибло.
#[test]
fn the_floor_bounds_how_far_deaths_can_thin_a_record() {
    // Reality: total = ceil(10*0.8f) = 8, floor = floor(8*0.5) = 4.
    assert_eq!(difficulty_respawner_adjust(Difficulty::Reality, 0, 10), 8);
    assert_eq!(difficulty_respawner_adjust(Difficulty::Reality, 2, 10), 6);
    assert_eq!(difficulty_respawner_adjust(Difficulty::Reality, 4, 10), 4);
    assert_eq!(
        difficulty_respawner_adjust(Difficulty::Reality, 8, 10),
        4,
        "the floor holds even when every body of the record is dead"
    );
    assert_eq!(
        difficulty_respawner_adjust(Difficulty::Reality, 99, 10),
        4,
        "more deaths than bodies must not underflow the unsigned result"
    );

    // Pink: frac 0.0, смерти постоянны — карта действительно пустеет.
    assert_eq!(difficulty_respawner_adjust(Difficulty::Pink, 0, 10), 4);
    assert_eq!(difficulty_respawner_adjust(Difficulty::Pink, 4, 10), 0);

    // HeroesFirst (game.type >= 3): frac 1.0, нижняя граница = итогу — вечно полная карта (ветка,
    // недостижимая из экрана настроек).
    assert_eq!(
        difficulty_respawner_adjust(Difficulty::HeroesFirst, 7, 10),
        10
    );
}

/// Регрессия, ради которой задача: порт раскрывал `quantity` дословно.
/// Запись на 10 тел обязана ставить 4/6/8/10 по сложности, не всегда 10; идёт через
/// [`populate_into_with_difficulty`] и падает, если правило лишь ОПРЕДЕЛЕНО рядом с циклом, а не
/// вызывается им.
#[test]
fn populate_places_the_difficulty_adjusted_count_and_not_the_raw_column() {
    let grid = grid_with_zone_of(40);
    let table = table_of(vec![entry(|entry| entry.quantity = 10)]);
    for (level, expected) in [
        (Difficulty::Pink, 4),
        (Difficulty::Paradise, 6),
        (Difficulty::Reality, 8),
        (Difficulty::HeroesFirst, 10),
    ] {
        let mut rng = Lehmer::new(11);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let population = populate_into_with_difficulty(
            &table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
            level,
            &[],
            &mut crate::logic::kills::Kills::new(),
        );
        assert!(population.problems.is_empty(), "{:?}", population.problems);
        assert_eq!(
            population.placed.len(),
            expected,
            "a `quantity 10` record at {level:?}"
        );
    }
}

/// Путь по умолчанию (то, что `level::scene::load_population` делает сегодня без `game.type`)
/// обязан давать поведение оригинала при умолчании (2), а НЕ сырую колонку; снова 10 — значит,
/// проводка отменена.
#[test]
fn the_default_populate_path_already_applies_the_hard_difficulty_scale() {
    let grid = grid_with_zone_of(40);
    let table = table_of(vec![entry(|entry| entry.quantity = 10)]);
    let mut rng = Lehmer::new(11);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert_eq!(
        population.placed.len(),
        8,
        "`populate` must default to Difficulty::Reality (game.type 2), not to the raw quantity"
    );
}

/// Диагностика недобора мерится по СКОРРЕКТИРОВАННОМУ числу: запись `quantity 10` на «Лёгкой» хочет
/// 4 тела, и зона с 4 свободными гексами НЕ в недоборе.
#[test]
fn the_no_space_diagnostic_counts_against_the_adjusted_quantity() {
    let grid = grid_with_zone_of(4);
    let table = table_of(vec![entry(|entry| entry.quantity = 10)]);
    let mut rng = Lehmer::new(3);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let easy = populate_into_with_difficulty(
        &table,
        &grid,
        &people_tables(),
        -1,
        &mut rng,
        &mut occupied,
        Difficulty::Pink,
        &[],
        &mut crate::logic::kills::Kills::new(),
    );
    assert_eq!(easy.placed.len(), 4);
    assert!(
        easy.problems.is_empty(),
        "4 free hexes fully satisfy a 10-column record on Pink: {:?}",
        easy.problems
    );

    let mut rng = Lehmer::new(3);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let hard = populate_into_with_difficulty(
        &table,
        &grid,
        &people_tables(),
        -1,
        &mut rng,
        &mut occupied,
        Difficulty::Reality,
        &[],
        &mut crate::logic::kills::Kills::new(),
    );
    assert_eq!(
        hard.problems,
        [SpawnProblem::NoSpace {
            record: 1,
            zone: "loris1".to_owned(),
            wanted: 8,
            placed: 4
        }],
        "the report states the 8 the rule asked for, not the 10 in the column"
    );
}

#[test]
fn two_bodies_from_one_entry_take_two_distinct_hexes() {
    let grid = grid_with_zone_of(3);
    let table = table_of(vec![entry(|entry| entry.quantity = 2)]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert!(population.problems.is_empty());
    assert_eq!(population.placed.len(), 2);
    let hexes: std::collections::BTreeSet<usize> =
        population.placed.iter().map(|body| body.hex).collect();
    assert_eq!(hexes.len(), 2, "two bodies must occupy two different hexes");
}

// Жребий места — `sub_515B80`, а не порядок сетки.

/// Регрессия, которую это заменило: гексы зоны по порядку сетки давали ПЕРВОМУ телу незанятой зоны
/// её первый гекс всегда, что бы ни говорил ГСЧ; так два `armored_vechicle` на `h_house` встали на
/// `1048`/`1049` — рядом, потому что алгоритм выдал соседние индексы, а не потому что так выпал
/// жребий.
#[test]
fn a_body_is_seated_by_a_draw_and_not_by_grid_order() {
    let grid = grid_of(16, 1);
    let zone: Vec<usize> = (0..16).collect();
    let occupied = Occupancy::new(16);
    let seats: std::collections::BTreeSet<usize> = (1u32..40)
        .map(|seed| {
            let mut rng = Lehmer::new(seed);
            draw_free_hex(&zone, &occupied, &mut rng, &grid, 0)
                .expect("an empty zone seats everybody")
        })
        .collect();
    assert!(
        seats.len() > 1,
        "grid order would answer {:?} for every seed; the draw must not",
        zone.first()
    );
}

/// Один [`Lehmer::next_below`] на попытку, попытки кончаются на первом свободном гексе — форма
/// цикла `sub_515B80`.
/// Дальнейший разбор направления или ячейки читает поток ПОСЛЕ этих жребиев, так что неверный счёт
/// рассинхронизирует все тела за ним.
#[test]
fn the_seat_draw_costs_exactly_one_draw_when_the_first_attempt_lands() {
    let grid = grid_of(8, 1);
    let zone: Vec<usize> = (0..8).collect();
    let occupied = Occupancy::new(8);
    let mut drawn = Lehmer::new(7);
    let seat = draw_free_hex(&zone, &occupied, &mut drawn, &grid, 0).expect("free zone");
    let mut expected = Lehmer::new(7);
    assert_eq!(seat, zone[expected.next_below(8) as usize]);
    assert_eq!(
        drawn, expected,
        "an immediately-successful seat search burns exactly one draw"
    );
}

/// `sub_515B80` сдаётся после ровно `n` случайных попыток и сканирует с индекса `0`: зона, чей
/// единственный свободный гекс ПОСЛЕДНИЙ, всё равно заполняется детерминированно, как бы ни не
/// повезло жребию.
#[test]
fn an_exhausted_draw_falls_back_to_a_linear_scan() {
    let grid = grid_of(4, 1);
    let zone: Vec<usize> = (0..4).collect();
    let mut occupied = Occupancy::new(4);
    for hex in 0..3 {
        occupied.claim(hex);
    }
    for seed in 1u32..20 {
        let mut rng = Lehmer::new(seed);
        assert_eq!(
            draw_free_hex(&zone, &occupied, &mut rng, &grid, 0),
            Some(3),
            "the one free hex must be found whatever the draws did (seed {seed})"
        );
    }
}

/// **Связывает золотую таблицу с РАБОЧЕЙ функцией.** Дифф-оракл
/// (`crates/kdgame/tests/oracle_spawn_cell.rs`) сверяет с таблицей шов [`probe_order_for_tests`], а
/// не [`draw_free_hex`] — ВТОРУЮ реализацию алгоритма. Без этого теста порча [`draw_free_hex`]
/// (скажем, `0..count` на `0..count - 1`) прошла бы молча: соседние проверки пиннят итоговую клетку
/// или попадание с первой попытки, точных клеток по зерну не сверяет ни одна. Здесь обе реализации
/// сводятся к одной строке таблицы (зона `0..count`, занято всё, кроме годной клетки), сверяются И
/// итог, И конечное состояние генератора. Живёт в модуле, потому что [`draw_free_hex`] —
/// `pub(crate)` (второй вызывающий — [`crate::logic::squad::land`]); публичной её делать ради
/// проверки незачем.
#[test]
fn the_gold_table_binds_draw_free_hex_itself_and_not_only_the_probe() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("oracle/gold/spawn_cell_draw.tsv");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let rows: Vec<Vec<String>> = text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .skip(1) // шапку сверяет разборщик дифф-теста
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect();
    assert!(rows.len() >= 39, "таблица усохла: {} строк", rows.len());
    for row in rows {
        let seed: u32 = row[1].parse().expect("зерно");
        let count: usize = row[2].parse().expect("размер зоны");
        let free: Option<usize> = (row[3] != "none").then(|| row[3].parse().expect("клетка"));
        let last_probe: usize = row[5].rsplit(',').next().expect("опросы").parse().unwrap();
        let rng_after: u32 = row[8].parse().expect("состояние потока");
        let label = format!("{} seed={seed} count={count} free={:?}", row[0], free);

        let grid = grid_of(count, 1);
        let zone: Vec<usize> = (0..count).collect();
        let mut occupied = Occupancy::new(count);
        for hex in zone.iter().copied().filter(|hex| Some(*hex) != free) {
            occupied.claim(hex);
        }
        let mut rng = Lehmer::with_states(seed, seed);
        let seat = draw_free_hex(&zone, &occupied, &mut rng, &grid, 0);

        assert_eq!(seat, free, "{label}: итог рабочей функции");
        assert_eq!(
            seat,
            seat.map(|_| last_probe),
            "{label}: итог обязан быть ПОСЛЕДНЕЙ опрошенной клеткой"
        );
        assert_eq!(
            rng,
            Lehmer::with_states(rng_after, seed),
            "{label}: состояние генератора после рабочей функции"
        );
    }
}

/// `large`-техника занимает девятнадцать клеток, не одну (`TechSize::occupied_rings`), так что
/// внутри её двух колец больше ничего не посадить — форма, которую `sub_55B580` штампует в таблицу
/// клеток при связывании, здесь отражена при посадке.
#[test]
fn a_large_vehicle_claims_two_rings_so_nobody_sits_inside_them() {
    let grid = grid_of(7, 7);
    let mut people = people_tables();
    people.tech.insert("tank".to_owned(), {
        let mut tech = tech("tank");
        tech.size = TechSize::Large;
        tech
    });
    let table = table_of(vec![
        entry(|entry| {
            entry.section = Section::Vehicles;
            entry.people = "tank".to_owned();
            entry.record = 1;
        }),
        entry(|entry| entry.record = 2),
    ]);
    let mut rng = Lehmer::new(3);
    let population = populate(&table, &grid, &people, -1, &mut rng);
    assert_eq!(population.placed.len(), 2, "{:?}", population.problems);

    let vehicle = population.placed[0].hex;
    let person = population.placed[1].hex;
    let (vx, vy) = grid.coords(vehicle).expect("vehicle coords");
    let footprint: Vec<usize> = hex::footprint(vx, vy, 2)
        .into_iter()
        .filter_map(|(x, y)| grid.index(x, y))
        .collect();
    // Не `== 19`: где жребий посадит технику, дело зерна, угловое место законно теряет клетки за
    // сеткой. Должно держаться: след — РЕГИОН, и внутри него больше никто не посажен.
    assert!(
        footprint.len() > 1,
        "a large vehicle covers more than its own cell"
    );
    assert!(
        !footprint.contains(&person),
        "the person landed on hex {person}, inside the vehicle's footprint {footprint:?}"
    );
}

/// Проверка «клетка свободна» у ТЕХНИКИ смотрит весь след, а не центр: `sub_54E3B0` передаёт слоту
/// 8 код размера из `tech.txt`, а `sub_55CB70` при любом коде, кроме сентинела `4`, зовёт
/// `sub_55B250` по кольцам.
/// Один центр при одной занятости: при `rings = 0` годится, при `rings = 2` — нет, занята его СОСЕДКА.
#[test]
fn a_vehicle_seat_test_rejects_a_hex_whose_ring_is_taken() {
    let grid = grid_of(9, 9);
    let centre = grid.index(4, 4).expect("centre");
    let neighbour = hex::footprint(4, 4, 1)
        .into_iter()
        .filter_map(|(x, y)| grid.index(x, y))
        .find(|&hex| hex != centre)
        .expect("a neighbour on the grid");
    let zone = vec![centre];
    let mut occupied = Occupancy::new(grid.hexes.len());
    occupied.claim(neighbour);
    let mut rng = Lehmer::new(11);
    assert_eq!(
        draw_free_hex(&zone, &occupied, &mut rng, &grid, 0),
        Some(centre),
        "у человека (сентинел 4) проверяется только своя клетка"
    );
    let mut rng = Lehmer::new(11);
    assert_eq!(
        draw_free_hex(&zone, &occupied, &mut rng, &grid, 2),
        None,
        "у large-техники занятая соседка отменяет посадку"
    );
}

/// Дефект вступительной сцены `h_house` (замер владельца): два бронеавтобуса не стоят рядом.
/// Со следом в проверке второй `large` либо садится так, что его 19 клеток не пересекаются с
/// чужими, либо не садится вовсе.
#[test]
fn two_large_vehicles_never_share_a_footprint() {
    let grid = grid_of(11, 11);
    let mut people = people_tables();
    people.tech.insert("bus".to_owned(), {
        let mut tech = tech("bus");
        tech.size = TechSize::Large;
        tech
    });
    let table = table_of(vec![entry(|entry| {
        entry.section = Section::Vehicles;
        entry.people = "bus".to_owned();
        entry.quantity = 2;
    })]);
    for seed in 1u32..60 {
        let mut rng = Lehmer::new(seed);
        let population = populate(&table, &grid, &people, -1, &mut rng);
        if population.placed.len() < 2 {
            continue;
        }
        let prints: Vec<Vec<usize>> = population
            .placed
            .iter()
            .map(|body| {
                let (x, y) = grid.coords(body.hex).expect("coords");
                hex::footprint(x, y, 2)
                    .into_iter()
                    .filter_map(|(cx, cy)| grid.index(cx, cy))
                    .collect()
            })
            .collect();
        assert!(
            prints[0].iter().all(|cell| !prints[1].contains(cell)),
            "зерно {seed}: следы автобусов пересеклись, {:?} и {:?}",
            population.placed[0].hex,
            population.placed[1].hex
        );
    }
}

#[test]
fn a_fully_occupied_zone_seats_nobody() {
    let grid = grid_of(3, 1);
    let zone: Vec<usize> = (0..3).collect();
    let mut occupied = Occupancy::new(3);
    for hex in 0..3 {
        occupied.claim(hex);
    }
    let mut rng = Lehmer::new(5);
    assert_eq!(draw_free_hex(&zone, &occupied, &mut rng, &grid, 0), None);
}

#[test]
fn two_entries_sharing_a_zone_do_not_double_book_a_hex() {
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![
        entry(|entry| entry.record = 1),
        entry(|entry| entry.record = 2),
    ]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert_eq!(population.placed.len(), 1, "only one hex exists");
    assert_eq!(
        population.problems,
        [SpawnProblem::NoSpace {
            record: 2,
            zone: "loris1".to_owned(),
            wanted: 1,
            placed: 0
        }]
    );
}

#[test]
fn two_populate_into_calls_sharing_one_occupancy_never_repeat_a_hex() {
    let grid = grid_with_zone_of(2);
    let first_table = table_of(vec![entry(|entry| entry.record = 1)]);
    let second_table = table_of(vec![entry(|entry| entry.record = 2)]);
    let mut rng = Lehmer::new(1);
    let mut occupied = Occupancy::new(grid.hexes.len());

    let first = populate_into(
        &first_table,
        &grid,
        &people_tables(),
        -1,
        &mut rng,
        &mut occupied,
    );
    let second = populate_into(
        &second_table,
        &grid,
        &people_tables(),
        -1,
        &mut rng,
        &mut occupied,
    );

    assert_eq!(first.placed.len(), 1);
    assert_eq!(
        second.placed.len(),
        1,
        "the zone's second hex is still free"
    );
    assert_ne!(
        first.placed[0].hex, second.placed[0].hex,
        "two populate_into calls sharing one Occupancy must not both claim the same hex"
    );
}

#[test]
fn a_second_populate_into_call_reports_no_space_once_the_shared_occupancy_is_exhausted() {
    let grid = grid_with_zone_of(1);
    let first_table = table_of(vec![entry(|entry| entry.record = 1)]);
    let second_table = table_of(vec![entry(|entry| entry.record = 2)]);
    let mut rng = Lehmer::new(1);
    let mut occupied = Occupancy::new(grid.hexes.len());

    let first = populate_into(
        &first_table,
        &grid,
        &people_tables(),
        -1,
        &mut rng,
        &mut occupied,
    );
    let second = populate_into(
        &second_table,
        &grid,
        &people_tables(),
        -1,
        &mut rng,
        &mut occupied,
    );

    assert_eq!(first.placed.len(), 1);
    assert!(second.placed.is_empty(), "the only hex is already claimed");
    assert_eq!(
        second.problems,
        [SpawnProblem::NoSpace {
            record: 2,
            zone: "loris1".to_owned(),
            wanted: 1,
            placed: 0
        }]
    );
}

#[test]
fn populate_starts_from_its_own_fresh_occupancy_each_call() {
    // Однозвонковая обёртка НЕ должна переносить занятость между двумя независимыми `populate`:
    // состояние делит только `populate_into`, и только когда ВЫЗЫВАЮЩИЙ явно делит одну
    // `Occupancy`.
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|_| {})]);
    let mut rng_a = Lehmer::new(1);
    let first = populate(&table, &grid, &people_tables(), -1, &mut rng_a);
    let mut rng_b = Lehmer::new(1);
    let second = populate(&table, &grid, &people_tables(), -1, &mut rng_b);
    assert_eq!(first.placed.len(), 1);
    assert_eq!(
        second.placed.len(),
        1,
        "a fresh `populate` call must see hex 0 as free again"
    );
}

#[test]
fn dont_spawn_if_no_space_silences_the_no_space_diagnostic_but_not_the_shortfall() {
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|entry| {
        entry.quantity = 3;
        entry.dont_spawn_if_no_space = true;
    })]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert_eq!(
        population.placed.len(),
        1,
        "the shortfall itself is unaffected by the flag"
    );
    assert!(
        population.problems.is_empty(),
        "the flag must suppress the NoSpace diagnostic"
    );
}

#[test]
fn dont_spawn_if_no_space_silences_unknown_zone_too() {
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|entry| {
        entry.zone = "does_not_exist".to_owned();
        entry.dont_spawn_if_no_space = true;
    })]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert!(population.placed.is_empty());
    assert!(population.problems.is_empty());
}

#[test]
fn without_the_flag_an_unknown_zone_is_reported() {
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|entry| {
        entry.zone = "does_not_exist".to_owned()
    })]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert_eq!(
        population.problems,
        [SpawnProblem::UnknownZone {
            record: 1,
            zone: "does_not_exist".to_owned()
        }]
    );
}

#[test]
fn an_unknown_people_name_is_reported_and_places_nothing() {
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|entry| entry.people = "nobody".to_owned())]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert!(population.placed.is_empty());
    assert_eq!(
        population.problems,
        [SpawnProblem::UnknownPerson {
            record: 1,
            person: "nobody".to_owned()
        }]
    );
}

#[test]
fn a_vehicles_entry_resolves_against_tech_not_people() {
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|entry| {
        entry.section = Section::Vehicles;
        entry.people = "patrol_drone".to_owned();
    })]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert_eq!(population.placed.len(), 1);
    assert!(population.problems.is_empty());
}

#[test]
fn a_traders_entry_is_never_reported_as_an_unknown_person() {
    // Таблицы, подтверждающей личность торговца, здесь нет (см. док модуля): это не должно давать
    // ложный `UnknownPerson` из-за отсутствия и в `people`, и в `tech`.
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|entry| {
        entry.section = Section::Traders;
        entry.people = "samlee".to_owned();
        entry.team = String::new();
    })]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert_eq!(population.placed.len(), 1);
    assert!(population.problems.is_empty());
}

#[test]
fn every_item_slot_is_reported_even_when_empty() {
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|entry| {
        entry.hands = ItemCell::Fixed("mag31_normal".to_owned());
    })]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    let body = &population.placed[0];
    assert_eq!(body.items.len(), 7);
    let hands = body
        .items
        .iter()
        .find(|(slot, _)| *slot == "hands")
        .expect("hands slot present");
    assert_eq!(hands.1, ["mag31_normal"]);
    let implants = body
        .items
        .iter()
        .find(|(slot, _)| *slot == "implants")
        .expect("implants slot present");
    assert!(implants.1.is_empty());
}

#[test]
fn a_choice_item_cell_resolves_through_the_injected_rng() {
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|entry| {
        entry.hands = ItemCell::Choice(vec![
            Some("a".to_owned()),
            Some("b".to_owned()),
            Some("c".to_owned()),
        ]);
    })]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    let hands = &population.placed[0]
        .items
        .iter()
        .find(|(slot, _)| *slot == "hands")
        .unwrap()
        .1;
    assert_eq!(
        hands.len(),
        1,
        "a Choice cell always resolves to exactly one name"
    );
    assert!(["a", "b", "c"].contains(&hands[0].as_str()));
}

#[test]
fn the_same_seed_reproduces_the_same_population_byte_for_byte() {
    let grid = grid_with_zone_of(5);
    let table = table_of(vec![entry(|entry| {
        entry.quantity = 3;
        entry.direction = "12-1, 4-6".to_owned();
        entry.hands = ItemCell::Choice(vec![
            Some("a".to_owned()),
            Some("b".to_owned()),
            Some("c".to_owned()),
        ]);
    })]);
    let people = people_tables();

    let mut rng_a = Lehmer::new(20260801);
    let population_a = populate(&table, &grid, &people, -1, &mut rng_a);
    let mut rng_b = Lehmer::new(20260801);
    let population_b = populate(&table, &grid, &people, -1, &mut rng_b);

    assert_eq!(population_a, population_b);
}

#[test]
fn position_is_copied_verbatim_from_the_hex_center() {
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|_| {})]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert_eq!(population.placed[0].position, grid.hexes[0].center);
}

/// [`PeopleTables`], чья таблица торговцев несёт одну колонку с одной гарантированно присутствующей строкой.
fn people_tables_with_a_trader() -> PeopleTables {
    let traders = crate::logic::trade::TraderTable::parse(
        "traders.txt",
        &crate::data::table::encode_cp1251(concat!(
            "sys_name\tdoshi\r\n",
            "weapons\t\r\n",
            "amc4\t2;0.6;1;2-3\r\n",
        )),
        &crate::data::locale2::Locale2::default(),
    )
    .expect("trader table");
    PeopleTables {
        traders,
        ..people_tables()
    }
}

fn trader_entry() -> SpawnEntry {
    entry(|entry| {
        entry.section = Section::Traders;
        entry.people = "doshi".to_owned();
        entry.team = String::new();
    })
}

/// `TraderXlsSpawner` (`sub_54D270`) катает `TraderThingFactory` при посадке тела: посаженный
/// торговец приходит СО складом, остальные без.
#[test]
fn a_seated_trader_gets_its_column_rolled_into_stock() {
    let grid = grid_with_zone_of(2);
    let table = table_of(vec![entry(|_| {}), trader_entry()]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables_with_a_trader(), -1, &mut rng);
    assert_eq!(population.placed.len(), 2);
    assert_eq!(population.placed[1].section, Section::Traders);
    // Тело 0 — из `people.txt`: записи склада нет вовсе, а не пустой.
    assert!(!population.trader_stock.contains_key(&0));
    let stock = population.trader_stock.get(&1).expect("the trader's stock");
    assert_eq!(stock.len(), 1);
    assert_eq!(stock[0].sys_name, "amc4");
    // "2-3" может быть только 2 — жребий в [0, max-min-1].
    assert_eq!(stock[0].count, 2);
}

/// Торговец, чьей колонки в `traders.txt` нет, у оригинала бросает `CasusImprovisus`
/// (`sub_54A260`); порт сажает тело без склада, а не роняет уровень.
#[test]
fn an_unknown_trader_column_seats_the_body_without_stock() {
    let grid = grid_with_zone_of(1);
    let table = table_of(vec![entry(|entry| {
        entry.section = Section::Traders;
        entry.people = "nobody".to_owned();
    })]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables_with_a_trader(), -1, &mut rng);
    assert_eq!(population.placed.len(), 1);
    assert!(population.trader_stock.is_empty());
}

/// `DoNotSpawnKilledEntityRule` (`sub_50E6C0`): вето настоящее и ограничено секцией `traders` проверкой kind.
/// Место вызова пока передаёт ПУСТОЙ список (как `difficulty_respawner_adjust` — `killed = 0`),
/// поэтому тест гоняет предикат напрямую — ровно то, что пустой аргумент оставляет непроверенным.
#[test]
fn the_dead_list_vetoes_a_trader_record_and_nothing_else() {
    let mut dead = DeadTraders::new();
    dead.record_death("doshi");
    assert!(dead.blocks(&trader_entry()));
    // То же имя в секции `people` — дело другого правила (маска 256).
    assert!(!dead.blocks(&entry(|entry| {
        entry.section = Section::People;
        entry.people = "doshi".to_owned();
    })));
    // ...и неизвестный торговец не блокируется.
    assert!(!dead.blocks(&entry(|entry| {
        entry.section = Section::Traders;
        entry.people = "toru".to_owned();
    })));
}

/// Смерть между двумя загрузками сокращает число поставленных: OnDeath поднял запись, созданную
/// первой загрузкой (Count — find-or-create, `{ДИЗ 0x579199}`), и Count второй загрузки читает 1.
/// Ключи — `people`/`label`/`zone` (без имени карты и поколений: список глобален на процесс,
/// поколение — константа спящего события 4 {ВЕЩ}) — колонки записи (смысл [`PlacedCharacter::zone`]
/// и снимков `label`/`spawn_zone` у `PopulationPlacement`).
#[test]
fn a_death_between_loads_is_subtracted_by_the_formula() {
    let grid = grid_with_zone_of(40);
    let table = table_of(vec![entry(|entry| {
        entry.quantity = 2;
        entry.phase = vec![0];
    })]);
    let mut kills = crate::logic::kills::Kills::new();

    let mut rng = Lehmer::new(11);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let first = populate_into_with_difficulty(
        &table,
        &grid,
        &people_tables(),
        0,
        &mut rng,
        &mut occupied,
        Difficulty::Reality,
        &[],
        &mut kills,
    );
    assert_eq!(first.placed.len(), 2, "total = ceil(2 * 0.8)");

    // На этой карте гибнет одно тело.
    kills.counters.on_death("loris", "ss_p", "loris1");

    let mut rng = Lehmer::new(11);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let second = populate_into_with_difficulty(
        &table,
        &grid,
        &people_tables(),
        0,
        &mut rng,
        &mut occupied,
        Difficulty::Reality,
        &[],
        &mut kills,
    );
    assert_eq!(
        second.placed.len(),
        1,
        "alive = total - killed = 2 - 1, and the floor of 1 does not move it"
    );
}

/// Вето героев (правило 2, маска 256): имя в `dead_heroes` берёт запись `people`, а вето торговцев
/// (правило 3, маска 1024) её НЕ трогает — разные правила, разные списки.
#[test]
fn the_dead_heroes_veto_claims_a_people_record() {
    let grid = grid_with_zone_of(8);
    let table = table_of(vec![entry(|entry| entry.phase = vec![0])]);
    let mut kills = crate::logic::kills::Kills::new();
    kills.dead_heroes.record_death("loris");

    let mut rng = Lehmer::new(11);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let population = populate_into_with_difficulty(
        &table,
        &grid,
        &people_tables(),
        0,
        &mut rng,
        &mut occupied,
        Difficulty::Reality,
        &[],
        &mut kills,
    );
    assert_eq!(
        population.placed.len(),
        0,
        "a dead hero's record must place nothing at all"
    );
    assert!(
        population.problems.is_empty(),
        "a veto is not a failure: {:?}",
        population.problems
    );
}

/// Вето торговцев (правило 3, маска 1024) берёт ВСЮ запись — единственное место, где тест ОТЛИЧАЕТ
/// его от счётчика убитых: при `quantity = 2` и двух мёртвых счётчик вернул бы гарантированный
/// хвост (`floor(2 * 0.5) = 1`), а имя в `dead_traders` не ставит ничего. На `china_town`
/// именованные торговцы несут `quantity = 1`, где вето и счётчик дают один и тот же 0, поэтому
/// `a_dead_named_trader_stays_dead_and_his_neighbours_stand` — поведение, а не этот тест.
#[test]
fn the_dead_traders_veto_claims_the_whole_record_even_where_the_tail_would_give_one_back() {
    let grid = grid_with_zone_of(8);
    let table = table_of(vec![{
        let mut entry = trader_entry();
        entry.quantity = 2;
        entry.phase = vec![0];
        entry
    }]);
    let people = people_tables_with_a_trader();

    // Путь счётчика: погибли оба, хвост возвращает ОДНО тело.
    let mut counter_only = crate::logic::kills::Kills::new();
    counter_only.counters.count(
        crate::logic::kills::TRADERS_SPAWN_KIND,
        "doshi",
        "ss_p",
        "loris1",
    );
    counter_only.counters.on_death("doshi", "ss_p", "loris1");
    counter_only.counters.on_death("doshi", "ss_p", "loris1");
    let mut rng = Lehmer::new(11);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let tailed = populate_into_with_difficulty(
        &table,
        &grid,
        &people,
        0,
        &mut rng,
        &mut occupied,
        Difficulty::Reality,
        &[],
        &mut counter_only,
    );
    assert_eq!(tailed.placed.len(), 1, "the tail returns exactly one body");

    // Путь вето: мёртво ИМЯ, запись не ставит ничего.
    let mut vetoed = crate::logic::kills::Kills::new();
    vetoed.dead_traders.record_death("doshi");
    let mut rng = Lehmer::new(11);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let dead = populate_into_with_difficulty(
        &table,
        &grid,
        &people,
        0,
        &mut rng,
        &mut occupied,
        Difficulty::Reality,
        &[],
        &mut vetoed,
    );
    assert_eq!(
        dead.placed.len(),
        0,
        "a dead named trader's record places nothing"
    );
    assert!(
        dead.problems.is_empty(),
        "a veto is not a failure: {:?}",
        dead.problems
    );
}

/// Два фильтра `spawnz(X)`, каждый способен провалиться сам: строка обязана нести ПУСТУЮ фазу И
/// нужный `sys_id`.
/// Три строки — один ответ.
#[test]
fn spawn_by_sys_id_takes_the_named_empty_phase_rows_and_nothing_else() {
    let grid = grid_with_zone_of(20);
    let table = table_of(vec![
        // запрошено, фаза пуста → посажено
        entry(|entry| {
            entry.people = "loris".to_owned();
            entry.record = 1;
        }),
        // запрошено, но у строки есть фаза → из скрипта недостижима
        entry(|entry| {
            entry.people = "loris".to_owned();
            entry.phase = vec![0, 1, 2];
            entry.record = 2;
        }),
        // фаза пуста, но другой `sys_id` → вето `SpawnOnlyWithSysId`
        entry(|entry| {
            entry.people = "patrol_drone".to_owned();
            entry.section = Section::Vehicles;
            entry.record = 3;
        }),
    ]);
    let mut rng = Lehmer::new(5);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let population = spawn_by_sys_id(
        &table,
        &grid,
        &people_tables(),
        "loris",
        &mut rng,
        &mut occupied,
    );
    assert_eq!(population.placed.len(), 1);
    assert_eq!(population.placed[0].record, 1);
    assert!(
        population.problems.is_empty(),
        "a vetoed record must not be diagnosed as a failure: {:?}",
        population.problems
    );
}

/// **Скриптовый спавн НЕ масштабируется сложностью**: пяти постоянных правил в однозначном списке
/// `PoL::SpawnAct` нет.
/// Строка `quantity 10` даёт здесь 10 тел, а загрузка уровня при умолчании (`Reality`) дала бы 8.
#[test]
fn spawn_by_sys_id_uses_the_column_verbatim_and_never_the_difficulty() {
    let grid = grid_with_zone_of(40);
    let table = table_of(vec![entry(|entry| entry.quantity = 10)]);

    let mut rng = Lehmer::new(11);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let scripted = spawn_by_sys_id(
        &table,
        &grid,
        &people_tables(),
        "loris",
        &mut rng,
        &mut occupied,
    );
    assert_eq!(scripted.placed.len(), 10);

    // Уровневый вход через ту же таблицу обязан масштабировать, иначе тест ничего не доказывает про
    // то, какой список правил отработал.
    let mut rng = Lehmer::new(11);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let loaded = populate_into(&table, &grid, &people_tables(), -1, &mut rng, &mut occupied);
    assert_eq!(loaded.placed.len(), 8);
}

/// `sys_id`, которого не называет ничья строка, ничего не ставит, не поднимает проблем и не жжёт
/// жребий: `spawnz` неизвестного имени у оригинала молчит.
#[test]
fn spawn_by_sys_id_of_an_unknown_name_is_silent_and_costs_nothing() {
    let grid = grid_with_zone_of(4);
    let table = table_of(vec![entry(|_| {})]);
    let mut rng = Lehmer::new(3);
    let before = rng;
    let mut occupied = Occupancy::new(grid.hexes.len());
    let population = spawn_by_sys_id(
        &table,
        &grid,
        &people_tables(),
        "nobody_here",
        &mut rng,
        &mut occupied,
    );
    assert!(population.placed.is_empty());
    assert!(population.problems.is_empty());
    assert_eq!(rng, before, "a vetoed record must not roll a die");
}

/// Занятость — ЖИВОЙ карты: скриптовое тело не сядет, где уже стоят, а занятые им гексы помечены
/// для следующего спавна.
#[test]
fn spawn_by_sys_id_seats_into_the_live_occupancy() {
    let grid = grid_with_zone_of(3);
    let table = table_of(vec![entry(|entry| entry.quantity = 3)]);
    let mut occupied = Occupancy::new(grid.hexes.len());
    occupied.claim(0);
    occupied.claim(1);
    let mut rng = Lehmer::new(7);
    let population = spawn_by_sys_id(
        &table,
        &grid,
        &people_tables(),
        "loris",
        &mut rng,
        &mut occupied,
    );
    assert_eq!(
        population.placed.len(),
        1,
        "only one hex of the zone was free"
    );
    assert_eq!(population.placed[0].hex, 2);
    assert!(!occupied.is_free(2), "the scripted body must claim its hex");
}
