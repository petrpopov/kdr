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
        // Placement never reads the animation join -- `person_is_known` only checks
        // `people`/`tech` -- so these unit tests need no `vehicle.txt` rows.
        vehicles: BTreeMap::new(),
        // A trader column only matters to the assortment roll; the tests that need one build
        // their own (`a_seated_trader_gets_its_column_rolled_into_stock`).
        traders: crate::logic::trade::TraderTable::default(),
    }
}

/// A minimal 3-hex, 1-region grid: 3 hexes in a row, all in zone `"loris1"`, at distinct
/// positions so a placement test can tell hexes apart.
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

/// M10: a rectangular `width * height` grid, every hex in zone `"loris1"` -- the 3-hex row
/// [`grid_with_zone_of`] builds is one hex tall, so a footprint's rings all fall off it.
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

// phase_matches -- mutation (a): must NOT accept an empty phase at every phase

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

// resolve_direction -- mutation (b): an empty cell must give exactly 0.0 and roll no die

/// The "no direction in the data" sentinel, in FINISHED units. `sub_54B1D0` returns a literal
/// `0.0` for a cell that tokenized to no arc, and by then `sub_54A140` has already converted
/// everything it read, so that `0.0` is a stored facing (looking along `-Y`) and not an hour.
///
/// Reproducing it here only works because [`parse_direction_arcs`] converts too. Move the
/// conversion downstream of this function again and the `0.0` becomes a clock hour of zero,
/// which [`facing_degrees_from_clock_hour`]'s own `hour == 0 -> 12` guard turns into twelve
/// o'clock -- a body facing `+Y`, 180 degrees from what the original does.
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
    // (f(a), 0) -- the float draw always multiplies by a 0 span, so the result is always
    // exactly `f(a)` regardless of which f32 comes back.
    let mut rng = Lehmer::new(1);
    assert_eq!(
        resolve_direction("12", &mut rng),
        facing_degrees_from_clock_hour(12.0)
    );
}

#[test]
fn a_two_number_cell_stays_within_its_own_arc() {
    // Hours 4..6 convert to DESCENDING degrees (-300 down to -360), so the arc's own bounds
    // are the converted endpoints, not the raw ones.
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

/// Converting each endpoint at parse time (what the original does) and converting the rolled
/// result afterwards (what this port briefly did) must agree exactly, for the same RNG stream
/// -- the mapping `f(h) = -30h - 180` is affine, so interpolating then converting equals
/// converting then interpolating, and the roll consumes the same two draws either way.
///
/// This is the regression that makes the B1 fix free: it is the ONLY reason the old order
/// looked harmless, and it is why the fix could be made without re-deriving any shipped angle.
#[test]
fn converting_before_the_roll_matches_converting_after_it() {
    /// The old order: raw-hour arcs, roll, then convert.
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
    // `f(12) = -540`, `f(1) = -210`, `f(4) = -300`, `f(6) = -360`, `f(9) = -450`: the arcs are
    // already stored degrees, and the spans are differences of converted endpoints.
    assert_eq!(
        parse_direction_arcs("12-1, 4-6"),
        [(-540.0, 330.0), (-300.0, -60.0)]
    );
    assert_eq!(parse_direction_arcs("9"), [(-450.0, 0.0)]);
    assert!(parse_direction_arcs("").is_empty());
}

// The difficulty rule (`sub_50D980`)

#[test]
fn game_type_maps_onto_the_four_branches_of_the_compare_chain() {
    assert_eq!(Difficulty::from_config_int(0), Difficulty::Easy);
    assert_eq!(Difficulty::from_config_int(1), Difficulty::Normal);
    assert_eq!(Difficulty::from_config_int(2), Difficulty::Hard);
    assert_eq!(Difficulty::from_config_int(3), Difficulty::Full);
    assert_eq!(
        Difficulty::from_config_int(99),
        Difficulty::Full,
        "the original's chain falls through for every integer past 2"
    );
    assert_eq!(
        Difficulty::from_config_int(-1),
        Difficulty::Full,
        "`sub eax, 0` / `dec` / `dec` sends a negative game.type down the same fall-through"
    );
    assert_eq!(
        Difficulty::from_config_int(DEFAULT_GAME_TYPE),
        Difficulty::Hard,
        "`sub_48FC80(\"game.type\", 2)` -- an untouched install plays at 2"
    );
    assert_eq!(
        Difficulty::default(),
        Difficulty::from_config_int(DEFAULT_GAME_TYPE),
        "the derived Default must agree with the registered config default"
    );
}

/// The six constants, straight off the image (`0x6849D8`, `0x683710`, `0x689F04`, `0x68210C`,
/// `0x685650`, `0x682AB4`). Guards against a transcription slip that a formula test would only
/// catch indirectly.
#[test]
fn the_scale_and_floor_pairs_are_the_constants_the_image_loads() {
    assert_eq!(Difficulty::Easy.spawn_scale_and_floor(), (0.4, 0.0));
    assert_eq!(Difficulty::Normal.spawn_scale_and_floor(), (0.6, 0.3));
    assert_eq!(Difficulty::Hard.spawn_scale_and_floor(), (0.8, 0.5));
    assert_eq!(Difficulty::Full.spawn_scale_and_floor(), (1.0, 1.0));
}

/// Slice 1's whole observable effect: with nobody dead yet the rule is `ceil(quantity * scale)`.
/// The table is the `f32` product's ceiling for every difficulty, computed the way
/// `0x50D9EC..0x50D9F8` computes it.
#[test]
fn with_nobody_dead_the_rule_is_the_ceiling_of_the_scaled_column() {
    // (quantity, [easy, normal, hard, full])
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
        Difficulty::Easy,
        Difficulty::Normal,
        Difficulty::Hard,
        Difficulty::Full,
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

/// A body is never scaled out of existence: the ceiling means a record asking for one body
/// still gets one, at every difficulty. (This is why the shipped maps keep their unique
/// characters even on "Лёгкая".)
#[test]
fn a_single_body_survives_every_difficulty() {
    for level in [
        Difficulty::Easy,
        Difficulty::Normal,
        Difficulty::Hard,
        Difficulty::Full,
    ] {
        assert_eq!(difficulty_respawner_adjust(level, 0, 1), 1, "{level:?}");
    }
}

/// **The `f32`-then-`f64` split, pinned.** `mulss` rounds the product to `f32` BEFORE
/// `cvtps2pd`/`ceil` sees it, and the two orders genuinely disagree in both directions:
///
/// * `5 * 0.8f` is exactly `4.0` in `f32` but `4.0000000596…` in `f64` -- an all-`f64` port
///   would place a fifth body;
/// * `100 * 0.6f` is `60.0000038…` in `f32` (the stored `0.6f` is above `0.6`) but exactly
///   `60.0` if the constant is taken as a `f64` literal -- an all-`f64` port would place 60.
///
/// So neither "just use doubles" nor "just use the decimal constants" reproduces the original.
#[test]
fn the_multiply_rounds_to_f32_before_the_ceiling() {
    assert_eq!(difficulty_respawner_adjust(Difficulty::Hard, 0, 5), 4);
    assert_ne!(
        (5.0_f64 * f64::from(0.8_f32)).ceil() as u32,
        4,
        "the all-f64 route must actually differ here, or this test proves nothing"
    );

    assert_eq!(difficulty_respawner_adjust(Difficulty::Normal, 0, 100), 61);
    assert_eq!(
        (100.0_f64 * 0.6_f64).ceil() as u32,
        60,
        "the decimal-constant route must actually differ here too"
    );
}

/// The half of the formula slice 1 cannot reach from the game (no `RespawnerDeadList` exists in
/// the port yet) but which is implemented and must stay correct: the count never falls below
/// `floor(total * frac)`, however many died.
#[test]
fn the_floor_bounds_how_far_deaths_can_thin_a_record() {
    // Hard: total = ceil(10*0.8f) = 8, floor = floor(8*0.5) = 4.
    assert_eq!(difficulty_respawner_adjust(Difficulty::Hard, 0, 10), 8);
    assert_eq!(difficulty_respawner_adjust(Difficulty::Hard, 2, 10), 6);
    assert_eq!(difficulty_respawner_adjust(Difficulty::Hard, 4, 10), 4);
    assert_eq!(
        difficulty_respawner_adjust(Difficulty::Hard, 8, 10),
        4,
        "the floor holds even when every body of the record is dead"
    );
    assert_eq!(
        difficulty_respawner_adjust(Difficulty::Hard, 99, 10),
        4,
        "more deaths than bodies must not underflow the unsigned result"
    );

    // Easy: frac is 0.0, so deaths are permanent -- the map really does empty out.
    assert_eq!(difficulty_respawner_adjust(Difficulty::Easy, 0, 10), 4);
    assert_eq!(difficulty_respawner_adjust(Difficulty::Easy, 4, 10), 0);

    // Full (game.type >= 3): frac is 1.0, so the floor equals the total -- a permanently full
    // map. This is the branch the shipped options screen cannot reach.
    assert_eq!(difficulty_respawner_adjust(Difficulty::Full, 7, 10), 10);
}

// The difficulty rule, as wired: `populate_into` must place the ADJUSTED count

/// The regression this whole task exists for: the port used to expand `quantity` verbatim.
/// A record asking for 10 bodies must place 4/6/8/10 by difficulty, not 10 always -- and this
/// goes through [`populate_into_with_difficulty`], so it fails if the rule is merely *defined*
/// next to the placement loop instead of being called by it.
#[test]
fn populate_places_the_difficulty_adjusted_count_and_not_the_raw_column() {
    let grid = grid_with_zone_of(40);
    let table = table_of(vec![entry(|entry| entry.quantity = 10)]);
    for (level, expected) in [
        (Difficulty::Easy, 4),
        (Difficulty::Normal, 6),
        (Difficulty::Hard, 8),
        (Difficulty::Full, 10),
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

/// The default path -- the one `level::scene::load_population` takes today, with no `game.type`
/// plumbed through -- must already be the original's behaviour at the shipped default (2), NOT
/// the raw column. If this ever equals 10 again, the wiring has been undone.
#[test]
fn the_default_populate_path_already_applies_the_hard_difficulty_scale() {
    let grid = grid_with_zone_of(40);
    let table = table_of(vec![entry(|entry| entry.quantity = 10)]);
    let mut rng = Lehmer::new(11);
    let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
    assert_eq!(
        population.placed.len(),
        8,
        "`populate` must default to Difficulty::Hard (game.type 2), not to the raw quantity"
    );
}

/// The shortfall diagnostic must be measured against the ADJUSTED count: a `quantity 10` record
/// on an "Лёгкая" run wants 4 bodies, so a zone with 4 free hexes is NOT short.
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
        Difficulty::Easy,
        &[],
        &mut crate::logic::kills::Kills::new(),
    );
    assert_eq!(easy.placed.len(), 4);
    assert!(
        easy.problems.is_empty(),
        "4 free hexes fully satisfy a 10-column record on Easy: {:?}",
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
        Difficulty::Hard,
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

// populate: hex occupancy -- mutation (c): two bodies must not land on the same hex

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

// M10: the seat search (`sub_515B80`) -- a draw, not grid order

/// The regression this replaced: taking `zone_hexes` in grid order made the FIRST body of an
/// uncontested zone land on the zone's first hex every single time, whatever the RNG said.
/// That is what put `h_house`'s two `armored_vechicle`s on hexes `1048`/`1049` -- adjacent
/// because the algorithm handed out adjacent indices, not because a draw happened to.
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

/// One [`Lehmer::next_below`] per attempt, and the attempt stops at the first free hex --
/// `sub_515B80`'s loop shape. A caller that later resolves a direction or an item cell reads
/// the stream AFTER these draws, so getting the count wrong desynchronises every body behind
/// this one.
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

/// `sub_515B80` gives up after exactly `n` random attempts and then scans from index `0` --
/// so a zone whose only free hex is the LAST one is still filled, deterministically, however
/// unlucky the draws were.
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
/// (`crates/kdgame/tests/oracle_spawn_cell.rs`) сверяет с таблицей шов
/// [`probe_order_for_tests`], а не [`draw_free_hex`]: шов лежит в этом же файле, но это
/// ВТОРАЯ реализация того же алгоритма. Без этого теста порча самой [`draw_free_hex`]
/// (скажем, `0..count` на `0..count - 1`) прошла бы молча — соседние проверки пиннят либо
/// итоговую клетку, либо попадание с первой попытки, а точных клеток по фиксированному зерну
/// не сверяет ни одна. Здесь обе реализации сводятся к одной строке таблицы: зона `0..count`,
/// занято всё, кроме годной клетки, и сверяются И итог, И конечное состояние генератора.
///
/// Живёт в модуле, а не рядом с диффом, потому что [`draw_free_hex`] не выходит за пакет
/// (`pub(crate)`, и второй её вызывающий — [`crate::logic::squad::land`]): делать её публичной
/// ради проверки — расширять поверхность пакета без нужды.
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

/// M10: a `large` vehicle takes nineteen cells, not one (`TechSize::occupied_rings`), so
/// nothing else can be seated anywhere inside its two rings -- the shape `sub_55B580` stamps
/// into the cell table at link time, mirrored here at seat time.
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
    // Not `== 19`: where the draw seats the vehicle is a seed's business, and a corner seat
    // legitimately loses the cells that fall off the grid. What must hold is that the
    // footprint is a REGION and that nothing else got seated inside it.
    assert!(
        footprint.len() > 1,
        "a large vehicle covers more than its own cell"
    );
    assert!(
        !footprint.contains(&person),
        "the person landed on hex {person}, inside the vehicle's footprint {footprint:?}"
    );
}

/// Проверка «клетка свободна» у ТЕХНИКИ смотрит весь след, а не центр: `sub_54E3B0` передаёт
/// слоту 8 код размера из `tech.txt`, и `sub_55CB70` при любом коде, кроме сентинела `4`, зовёт
/// `sub_55B250` по кольцам. Один и тот же центр с одной и той же занятостью: при `rings = 0`
/// он годится, при `rings = 2` — нет, потому что занята его СОСЕДКА.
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

/// Дефект вступительной сцены `h_house`, замер владельца: два бронеавтобуса никогда не
/// стоят рядом. Со следом в проверке второй `large` либо садится так, что его 19 клеток не
/// пересекаются с чужими, либо не садится вовсе — «рядом» стать нечем.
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

// populate_into: shared occupancy across two calls -- mutation (e): a second call sharing the
// same Occupancy as a first must not repeat a hex the first call already claimed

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
    // The single-call convenience wrapper must NOT persist occupancy across two independent
    // `populate` calls -- only `populate_into` shares state, and only when the CALLER shares
    // one `Occupancy` across both calls explicitly.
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

// dont_spawn_if_no_space -- mutation (d): must silence NoSpace/UnknownZone, not the shortfall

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

// Section-specific identity resolution, and the Traders exemption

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
    // No table backs a trader's identity here (see the module doc) -- this must not surface as
    // a false-positive UnknownPerson just because it is absent from both `people` and `tech`.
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

// Item resolution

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

// Determinism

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

// M8 block 7 -- the two trade facts that are wired into placement

/// A `PeopleTables` whose trader table carries one column with one certain-to-stock row.
fn people_tables_with_a_trader() -> PeopleTables {
    let traders = crate::logic::trade::TraderTable::parse(
        "traders.txt",
        &crate::logic::table::encode_cp1251(concat!(
            "sys_name\tdoshi\r\n",
            "weapons\t\r\n",
            "amc4\t2;0.6;1;2-3\r\n",
        )),
        &crate::logic::locale2::Locale2::default(),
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

/// `TraderXlsSpawner` (`sub_54D270`) rolls `TraderThingFactory` as the body is seated, so a
/// seated trader arrives WITH its stock and everyone else arrives without one.
#[test]
fn a_seated_trader_gets_its_column_rolled_into_stock() {
    let grid = grid_with_zone_of(2);
    let table = table_of(vec![entry(|_| {}), trader_entry()]);
    let mut rng = Lehmer::new(1);
    let population = populate(&table, &grid, &people_tables_with_a_trader(), -1, &mut rng);
    assert_eq!(population.placed.len(), 2);
    assert_eq!(population.placed[1].section, Section::Traders);
    // Body 0 is a `people.txt` body: no stock entry at all, not an empty one.
    assert!(!population.trader_stock.contains_key(&0));
    let stock = population.trader_stock.get(&1).expect("the trader's stock");
    assert_eq!(stock.len(), 1);
    assert_eq!(stock[0].sys_name, "amc4");
    // "2-3" can only ever be 2 -- the draw is [0, max-min-1].
    assert_eq!(stock[0].count, 2);
}

/// A trader whose column `traders.txt` does not carry throws `CasusImprovisus` in the original
/// (`sub_54A260`); this port seats the body with no stock rather than dropping the level.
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

/// `DoNotSpawnKilledEntityRule` (`sub_50E6C0`): the veto is real and it is confined to the
/// `traders` section by the kind test. The call site passes an EMPTY list for now -- same
/// reason `difficulty_respawner_adjust` is passed `killed = 0` -- so this exercises the
/// predicate directly, which is exactly what the empty argument leaves untested.
#[test]
fn the_dead_list_vetoes_a_trader_record_and_nothing_else() {
    let mut dead = DeadTraders::new();
    dead.record_death("doshi");
    assert!(dead.blocks(&trader_entry()));
    // The same name in the `people` section is a different rule's business (mask 256).
    assert!(!dead.blocks(&entry(|entry| {
        entry.section = Section::People;
        entry.people = "doshi".to_owned();
    })));
    // ...and an unknown trader is not blocked.
    assert!(!dead.blocks(&entry(|entry| {
        entry.section = Section::Traders;
        entry.people = "toru".to_owned();
    })));
}

// The kill counters and the two named vetoes, as wired through the level load

/// A death between two loads must shrink the placed count: OnDeath bumped the record the
/// first load created (Count is find-or-create, `[ДИЗ 0x579199]`), and the second load's
/// Count reads 1 back. The keys -- `people`/`label`/`zone` (без имени карты и поколений:
/// список глобальный на процесс, поколение — константа спящего события 4 [ВЕЩ]) -- are
/// exactly the entry's columns, which is the point of [`PlacedCharacter::zone`] and
/// `PopulationPlacement`'s `label`/`spawn_zone` snapshots.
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
        Difficulty::Hard,
        &[],
        &mut kills,
    );
    assert_eq!(first.placed.len(), 2, "total = ceil(2 * 0.8)");

    // One body dies on this map.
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
        Difficulty::Hard,
        &[],
        &mut kills,
    );
    assert_eq!(
        second.placed.len(),
        1,
        "alive = total - killed = 2 - 1, and the floor of 1 does not move it"
    );
}

/// The heroes veto (rule 2, mask 256): a name in `dead_heroes` claims the `people` record, and
/// the trader veto (rule 3, mask 1024) does NOT touch it -- different rules, different lists.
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
        Difficulty::Hard,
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

/// The traders veto (rule 3, mask 1024) claims the WHOLE record -- and this is the one place
/// a test can TELL it from the kill counter: with `quantity = 2` and both bodies dead, the
/// counter alone would give the guaranteed tail back (`floor(2 * 0.5) = 1`), while a name in
/// `dead_traders` places nothing at all. On the shipped `china_town` the named traders carry
/// `quantity = 1`, where veto and counter answer the same 0 -- which is why
/// `a_dead_named_trader_stays_dead_and_his_neighbours_stand` is behaviour, not this test.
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

    // The counter path: both bodies died, and the tail returns ONE.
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
        Difficulty::Hard,
        &[],
        &mut counter_only,
    );
    assert_eq!(tailed.placed.len(), 1, "the tail returns exactly one body");

    // The veto path: the NAME is dead, and the record places nothing.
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
        Difficulty::Hard,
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

// C2: `spawn_by_sys_id` -- the scripted spawn, vtable slot 12

/// The two filters of `spawnz(X)`, each one able to fail on its own: the row must carry an
/// EMPTY phase cell AND its `sys_id` must be the one asked for. Three rows, one answer.
#[test]
fn spawn_by_sys_id_takes_the_named_empty_phase_rows_and_nothing_else() {
    let grid = grid_with_zone_of(20);
    let table = table_of(vec![
        // asked for, empty phase -> seated
        entry(|entry| {
            entry.people = "loris".to_owned();
            entry.record = 1;
        }),
        // asked for, but the row carries a phase -> unreachable from a script
        entry(|entry| {
            entry.people = "loris".to_owned();
            entry.phase = vec![0, 1, 2];
            entry.record = 2;
        }),
        // empty phase, but a different `sys_id` -> vetoed by `SpawnOnlyWithSysId`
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

/// **The scripted spawn is NOT scaled by difficulty**, because the five standing rules are
/// not in `PoL::SpawnAct`'s one-element list at all. A `quantity 10` row seats 10 bodies here,
/// where a level load at the shipped default (`Hard`) would seat 8.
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

    // The level-load entry through the SAME table must still scale, or this test proves
    // nothing about which rule list ran.
    let mut rng = Lehmer::new(11);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let loaded = populate_into(&table, &grid, &people_tables(), -1, &mut rng, &mut occupied);
    assert_eq!(loaded.placed.len(), 8);
}

/// A `sys_id` nobody's row names places nothing, raises no problem and burns no draw: the
/// original's `spawnz` of a name the table does not carry is silent (`docs/audit/
/// recon-script-09-spawn-phase-and-scripted-spawn.md` §4.3).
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

/// The occupancy handed in is the LIVE map's: a scripted body cannot sit where somebody is
/// already standing, and the hexes it takes are marked for whoever spawns next.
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
