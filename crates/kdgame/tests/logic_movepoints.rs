//! Headless real-data gate for `logic::unit_inv` / `logic::movepoints`: the shipped
//! `Scripts/pol/unit_inv.txt` and the movement-point arithmetic built on it. Mirrors
//! `logic_tables.rs`'s own style (same env override, same silent skip when the data volume is
//! unavailable).

mod shipped_corpus;

use kdgame::logic::grid::Grid;
use kdgame::logic::hold;
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::items::ItemTables;
use kdgame::logic::movepoints::{self, Gait, Stance};
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy};
use kdgame::logic::unit_inv;
use kdgame::model::skel::Skel;
use kdgame::model::skin_mesh::clip_logical_path;
use kdgame::model::species::{Action, Species, Stance as SpeciesStance, WeaponClass};
use kdgame::shell::Assets;
use std::collections::BTreeMap;
use std::path::PathBuf;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn assets() -> Option<Assets> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(Assets::new(base))
}

/// The task brief's own table, read straight off the shipped file's bytes independently of this
/// port's own parser (`unit_inv.rs`'s own unit tests already exercise the parser against a
/// synthetic fixture -- this test is the OTHER half: does the port's typed struct agree with the
/// literal shipped file).
#[test]
fn the_eleven_known_keys_match_the_shipped_file_exactly() {
    let Some(assets) = assets() else { return };
    let load = unit_inv::load(&assets).expect("unit_inv.txt must parse");
    let inv = load.inv;
    assert_eq!(inv.hex_cost_factor1, 10.0);
    assert_eq!(inv.hex_cost_factor2, 1.2);
    assert_eq!(inv.hex_cost_factor3, 100.0);
    assert_eq!(inv.hex_cost_run_factor, 1.31);
    assert_eq!(inv.hex_cost_crouch_factor, 2.0);
    assert_eq!(inv.turn_angle_for_1mp, 90.0);
    assert_eq!(inv.mps_for_pose_change, 7);
    assert_eq!(inv.max_weight_factor, 2.5);
    assert_eq!(inv.mps_for_turn_strength_factor, 1.5);
    assert_eq!(inv.mps_for_turn_weight_factor, 1.1);
    assert_eq!(inv.movepoints_for_use, 3);
}

/// The file's OTHER 7 rows (5 character-creation stat caps this crate does not model, plus two gore
/// flags -- `blood`/`all_visible_when_moves_unlimited` -- neither of which is combat math) -- pinned
/// by name and count so a future session growing `UnitInv` sees exactly what shrinks out of this
/// list, and a future data change to the file is visible here rather than silently absorbed.
///
/// M6 update: this list shrank from 28 to 7 when `UnitInv` grew the 21 `accuracy_*`/`grenade_*`/
/// `explosion_damage_base` combat-math keys (M6.3/M6.4/M6.6) -- see `unit_inv.rs`'s own module doc
/// for the disassembly proof that every one of those 21 keys is stored raw, with no transform.
#[test]
fn the_remaining_rows_are_diagnosed_as_unrecognized_not_silently_dropped() {
    let Some(assets) = assets() else { return };
    let load = unit_inv::load(&assets).expect("unit_inv.txt must parse");
    assert_eq!(
        load.unrecognized,
        [
            "dexterity_max",
            "strength+dexterity_max",
            "strength+wisdom_max",
            "strength+accuracy_max",
            "accuracy+drive_max",
            "blood",
            "all_visible_when_moves_unlimited",
        ],
        "unit_inv.txt's non-combat rows changed shape -- update UnitInv's scope or this pin"
    );
    // 32 known + 7 unrecognized = 39 non-blank rows total (the file's own 40th line is blank).
    assert_eq!(load.unrecognized.len(), 7);
}

/// The 21 `accuracy_*`/`grenade_*`/`explosion_damage_base` combat-math keys M6 added to `UnitInv`,
/// read straight off the shipped file's bytes -- the corpus-side twin of
/// `unit_inv.rs`'s own `all_twenty_one_combat_math_keys_read_the_documented_values` synthetic-fixture
/// test, proving the real file agrees with that fixture's values, not just the parser's own logic.
#[test]
fn the_twenty_one_combat_math_keys_match_the_shipped_file_exactly() {
    let Some(assets) = assets() else { return };
    let load = unit_inv::load(&assets).expect("unit_inv.txt must parse");
    let inv = load.inv;
    assert_eq!(inv.accuracy_common_factor, 1.0);
    assert_eq!(inv.accuracy_unit_factor, 1.2);
    assert_eq!(inv.accuracy_ammo_factor, 1.0);
    assert_eq!(inv.accuracy_distance_factor, 1.0);
    assert_eq!(inv.accuracy_distance_power, 1.1);
    assert_eq!(inv.accuracy_weapon_value, 1.01);
    assert_eq!(inv.accuracy_weapon_factor, 100.0);
    assert_eq!(inv.accuracy_sit_factor, 0.25);
    assert_eq!(inv.snapshot_accuracy_factor, 2.0);
    assert_eq!(inv.autoshot_accuracy_factor, 2.5);
    assert_eq!(inv.accuracy_fall_factor, 1.0);
    assert_eq!(inv.accuracy_min_scatter, 0.3);
    assert_eq!(inv.accuracy_max_scatter, 0.6);
    assert_eq!(inv.grenade_max_bounce, 1);
    assert_eq!(inv.grenade_throw_factor1, 7.0);
    assert_eq!(inv.grenade_throw_factor2, 0.07);
    assert_eq!(inv.grenade_throw_factor3, 10.0);
    assert_eq!(inv.grenade_throw_factor4, 10.0);
    assert_eq!(inv.grenade_accuracy_factor, 90.0);
    assert_eq!(inv.grenade_distance_factor, 3.3);
    assert_eq!(inv.explosion_damage_base, 70.0);
}

/// Every `people.txt` row's [`movepoints::mp_per_hex`]/[`movepoints::turn_start_mp`] (STATS only --
/// `strength`/`dexterity`, no carried weight at all, see
/// [`every_placed_bodys_weight_and_mp_after_expanding_item_sets`] below for the corpus check that
/// actually exercises weight) matches an EXACT, pinned distribution -- not just a sane range. An
/// earlier revision of this test only checked `1..=12`/`>= 0`, which a genuine formula regression
/// staying inside those bounds (e.g. an off-by-one in `hex_cost_factor2`) would have passed
/// silently; a review flagged this as a real gap and independently re-derived the numbers below
/// with its own `people.txt` parser before this test pinned them.
#[test]
fn every_people_txt_row_gets_the_exact_pinned_mp_per_hex_and_turn_start_mp() {
    let Some(assets) = assets() else { return };
    let load = unit_inv::load(&assets).expect("unit_inv.txt must parse");
    let people = PeopleTables::load(&assets).expect("people.txt must parse");

    let mut mp_per_hex_histogram: BTreeMap<i32, usize> = BTreeMap::new();
    let mut turn_start_mp_min = i32::MAX;
    let mut turn_start_mp_max = i32::MIN;

    for person in people.people.values() {
        let per_hex =
            movepoints::mp_per_hex(person.dexterity, Stance::SimpleStand, Gait::Walk, &load.inv);
        *mp_per_hex_histogram.entry(per_hex).or_default() += 1;

        let turn_mp = movepoints::turn_start_mp(person.strength, 0, 0.0, &load.inv);
        assert!(
            turn_mp >= 0,
            "{}: turn_start_mp must never be negative, got {turn_mp}",
            person.sys_name
        );
        turn_start_mp_min = turn_start_mp_min.min(turn_mp);
        turn_start_mp_max = turn_start_mp_max.max(turn_mp);
    }

    assert_eq!(people.people.len(), 166);
    eprintln!(
        "mp_per_hex histogram over {} people.txt rows: {mp_per_hex_histogram:?}",
        people.people.len()
    );
    eprintln!(
        "turn_start_mp range (strength-only, no carried weight): {turn_start_mp_min}..={turn_start_mp_max}"
    );

    // Measured directly off the shipped file by this test AND independently re-derived by a
    // reviewer's own separate `people.txt` parser -- both agree to the digit.
    let expected: BTreeMap<i32, usize> = BTreeMap::from([
        (2, 87),
        (3, 5),
        (4, 15),
        (5, 6),
        (6, 28),
        (7, 8),
        (8, 11),
        (9, 1),
        (10, 2),
        (12, 3),
    ]);
    assert_eq!(
        mp_per_hex_histogram, expected,
        "mp_per_hex distribution over people.txt drifted from the pinned corpus measurement"
    );
    assert_eq!(turn_start_mp_min, 0);
    assert_eq!(turn_start_mp_max, 180);
}

/// Every `Section::People` body [`kdgame::logic::spawn_runtime::populate_into`] places across the
/// whole shipped corpus (31 maps, BOTH spawn passes a level load actually runs --
/// `level::scene::load_population`'s own "sentinel pass (`phase == -1`) then the caller's own
/// phase (`0` by default)" shape, mirrored here rather than invented), run through
/// [`movepoints::character_movement`] with REAL carried weight -- the corpus gate a review found
/// missing entirely: the pre-fix version of this file only ever called `turn_start_mp` with
/// `carried_weight = 0.0`, so a regression in the weight-expansion path
/// (`character_movement`'s own doc: equipment cells are `item_sets.txt` KEYS, not bare `sys_name`s)
/// could not have been caught here even in principle.
///
/// Also pins [`movepoints::CharacterMovement::unweighed_items`]'s categories corpus-wide: after
/// going through [`kdgame::logic::inventory::fill`] instead of a direct
/// [`ItemTables::kind_of`] lookup, only `ammo(...)` (no `weight` column on `ammunition.txt` at
/// all), `key(...)` and `money(...)` should remain -- a `weapon(...)`/`armor(...)`/... category
/// reappearing here would mean the expansion regressed back to losing real items.
#[test]
fn every_placed_bodys_weight_and_mp_after_expanding_item_sets() {
    let Some(assets) = assets() else { return };
    let unit_inv = unit_inv::load(&assets)
        .expect("unit_inv.txt must parse")
        .inv;
    let people = PeopleTables::load(&assets).expect("people.txt must parse");
    let item_tables = ItemTables::load(&assets).expect("item tables must parse");
    let item_sets = ItemSets::load(&assets).expect("item_sets.txt must parse");

    let levels = shipped_levels(&assets);
    assert_eq!(levels.len(), SHIPPED_LEVELS);

    let mut mp_per_hex_histogram: BTreeMap<i32, usize> = BTreeMap::new();
    let mut turn_start_mp_min = i32::MAX;
    let mut turn_start_mp_max = i32::MIN;
    let mut overloaded_count = 0usize;
    let mut overloaded_bodies: Vec<String> = Vec::new();
    let mut bodies_with_unweighed_items = 0usize;
    let mut unweighed_category_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut total_bodies = 0usize;
    let mut worst_weight: (f32, String) = (0.0, String::new());

    for level in &levels {
        let table = load_spawn_table(&assets, level)
            .unwrap_or_else(|error| panic!("{level}: spawn table must parse: {error}"));
        let grid_bytes = assets
            .grid_bytes(level)
            .unwrap_or_else(|error| panic!("{level}.grid must be readable: {error}"));
        let grid = Grid::parse(level, &grid_bytes)
            .unwrap_or_else(|error| panic!("{level}.grid must parse: {error}"));

        // Same shared-`Occupancy`, two-pass shape `level::scene::load_population` runs by default
        // (sentinel `-1` pass, then the caller's own phase -- `0` with no `-phase` flag).
        let seed = level.bytes().fold(0x9E37_79B9u32, |accumulator, byte| {
            accumulator.wrapping_mul(31).wrapping_add(u32::from(byte))
        });
        let mut rng = Lehmer::new(seed);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let initial = populate_into(&table, &grid, &people, -1, &mut rng, &mut occupied);
        let phase0 = populate_into(&table, &grid, &people, 0, &mut rng, &mut occupied);

        for body in initial.placed.iter().chain(phase0.placed.iter()) {
            if body.section != Section::People {
                continue;
            }
            total_bodies += 1;
            let movement = movepoints::character_movement(
                body,
                &people,
                &item_tables,
                &item_sets,
                &unit_inv,
                Stance::SimpleStand,
                Gait::Walk,
                0,
            )
            .unwrap_or_else(|| {
                panic!(
                    "{level}: {:?} is a Section::People body but does not resolve against \
                     people.txt -- populate_into's own person_is_known check should have refused it",
                    body.person
                )
            });

            *mp_per_hex_histogram.entry(movement.mp_per_hex).or_default() += 1;
            turn_start_mp_min = turn_start_mp_min.min(movement.turn_start_mp);
            turn_start_mp_max = turn_start_mp_max.max(movement.turn_start_mp);
            if movement.overloaded {
                overloaded_count += 1;
                overloaded_bodies.push(format!(
                    "{level}/{} ({:.1} of {:.1})",
                    body.person, movement.carried_weight, movement.max_weight
                ));
            }
            if !movement.unweighed_items.is_empty() {
                bodies_with_unweighed_items += 1;
            }
            for item in &movement.unweighed_items {
                let category = item.split('(').next().unwrap_or(item).to_owned();
                *unweighed_category_counts.entry(category).or_default() += 1;
            }
            if movement.carried_weight > worst_weight.0 {
                worst_weight = (movement.carried_weight, format!("{level}/{}", body.person));
            }
        }
    }

    eprintln!(
        "corpus (both spawn passes, {} maps): {total_bodies} Section::People bodies, \
         mp_per_hex={mp_per_hex_histogram:?}, turn_start_mp range \
         {turn_start_mp_min}..={turn_start_mp_max}, overloaded={overloaded_count}, \
         bodies_with_unweighed_items={bodies_with_unweighed_items}, \
         unweighed_categories={unweighed_category_counts:?}, heaviest={worst_weight:?}",
        levels.len()
    );

    // Every category left in `unweighed_items` after going through `inventory::fill` must be one
    // this port cannot possibly attach a weight to (no `weight` column, or not a physical object at
    // all) -- NOT a weapon/armor/equipment/grenade name that the expansion failed to reach.
    for category in unweighed_category_counts.keys() {
        assert!(
            ["ammo", "key", "money"].contains(&category.as_str()),
            "unexpected unweighed category {category:?} -- a real item table entry may be \
             leaking through unweighed again"
        );
    }

    // Measured directly by this test after the `inventory::fill` fix -- pinned so a regression
    // back to the pre-fix `ItemTables::kind_of`-on-the-cell-name-directly approach (which left
    // whole weapons/armour pieces unweighed) fails loudly here, not just in a code review.
    //
    // 2026-08-08: `735` -> `711`. The difficulty rule is now wired into the spawn factory
    // (`logic::spawn_runtime::difficulty_respawner_adjust`, `sub_50D980`): the original scales
    // every record's `quantity` by `game.type` before seating anybody, and at the shipped default
    // (`2`, "Сложная") that is `ceil(quantity * 0.8)`. The 24 bodies that vanished were never
    // placed by the original at all.
    assert_eq!(total_bodies, 711);
    assert_eq!(
        overloaded_count, 1,
        "exactly one shipped body is over its own max_weight, and it is {overloaded_bodies:?}"
    );
    // M5.7-followup: named, not just counted -- `movepoints::hex_budget` returns `0` for an
    // overloaded body (`sub_581A90`'s own first test), so this is the only real-data case
    // `tests/logic_movement.rs`'s own OVERLOAD test can be written against. It is NOT the only body
    // the first-step gate (`sub_5BB8B0`) refuses -- an earlier revision of this comment said it was,
    // and three more bodies with a `turn_start_mp` of `0` disprove it; see
    // `the_bodies_the_first_step_gate_refuses_in_both_modes` below, which measures that list whole.
    assert_eq!(
        overloaded_bodies,
        vec!["police_dept/bik14 (20.4 of 15.2)".to_owned()],
        "the one overloaded shipped body must stay identifiable"
    );
    // M10 moved these three by a handful each (`ammo` 1405 -> 1389, `money` 137 -> 143, `key`
    // unchanged) and that is expected, not a regression: the spawn seat search is now the
    // original's own draw-with-retries (`sub_515B80`, `spawn_runtime::draw_free_hex`) instead of
    // "first free hex in grid order", so it consumes RNG, and every `~(a|b|c)` item cell resolved
    // after it reads a different point of the same stream. What did NOT move is what this test is
    // really about: `total_bodies`, the one overloaded body, and the fact that only these three
    // categories are ever left unweighed.
    // `ammo` moved again on 2026-08-08 (1389 -> 1321) for the same class of reason: 24 fewer bodies
    // are placed at all once the difficulty rule scales the columns, so 24 fewer loadouts are rolled.
    // ⭐ 2026-08-21 — тот же класс причины в третий раз (`ammo` 1321 -> 1325, `money` 143 -> 133):
    // проверка «клетка свободна» у ТЕХНИКИ стала смотреть весь её след (`sub_54E3B0` передаёт слоту
    // 8 код размера, см. `spawn_runtime::draw_free_hex`), значит попыток посадки у крупных машин
    // больше, значит каждая ячейка `(~ a b c)` после них читает другую точку того же потока.
    // Не сдвинулось ровно то, ради чего проверка и написана: число тел, единственное перегруженное
    // и сам список категорий.
    assert_eq!(
        unweighed_category_counts,
        BTreeMap::from([
            ("ammo".to_owned(), 1325),
            ("key".to_owned(), 12),
            ("money".to_owned(), 133),
        ])
    );
    assert_eq!(turn_start_mp_min, 0);
    assert_eq!(turn_start_mp_max, 150);
    let expected_mp_per_hex: BTreeMap<i32, usize> = BTreeMap::from([
        (2, 290),
        (3, 7),
        (4, 115),
        (5, 7),
        (6, 219),
        (7, 41),
        (8, 25),
        (9, 1),
        (10, 3),
        (12, 3),
    ]);
    assert_eq!(mp_per_hex_histogram, expected_mp_per_hex);
    // `energy/spacemarine`: the review's own worked worst case (weight 0.00 under the pre-fix
    // bug, 43.20 with real item weight) -- pinned by name AND value so both the WHICH body and
    // the WEIGHT itself are regression-checked.
    assert_eq!(worst_weight.1, "energy/spacemarine");
    assert!(
        (worst_weight.0 - 43.2).abs() < 1e-3,
        "expected energy/spacemarine's carried_weight to be 43.2, got {}",
        worst_weight.0
    );
}

/// **Exactly which shipped bodies `sub_5BB8B0`'s first-step gate refuses before combat is even
/// asked about** -- `movepoints::hex_budget(turn_start_mp, mp_per_hex, overloaded) == 0`, evaluated
/// on every `Section::People` body the corpus places, in the state a body is actually loaded in
/// (`Stance::SimpleStand`/`Gait::Walk`, and a fresh turn's balance -- `PopulationPlacement`'s own
/// `current_mp` starts on `turn_start_mp`).
///
/// The gate has no combat term at all (neither `sub_581A90` nor `sub_5C03E0` consults `sub_5C3800`;
/// only the DEDUCTION `sub_518DF0` does), so a body on this list cannot be walked in EITHER mode.
/// The point of naming them: a doc claiming the un-gating "changes nothing on shipped data except
/// the overloaded body" was three bodies short, and only a measurement can keep such a sentence
/// honest. Overload is one of the two ways onto this list; **the other, larger one is simply
/// `turn_start_mp < mp_per_hex`** -- a body whose whole turn does not buy one hex.
#[test]
fn the_bodies_the_first_step_gate_refuses_in_both_modes() {
    let Some(assets) = assets() else { return };
    let unit_inv = unit_inv::load(&assets)
        .expect("unit_inv.txt must parse")
        .inv;
    let people = PeopleTables::load(&assets).expect("people.txt must parse");
    let item_tables = ItemTables::load(&assets).expect("item tables must parse");
    let item_sets = ItemSets::load(&assets).expect("item_sets.txt must parse");

    let levels = shipped_levels(&assets);
    assert_eq!(levels.len(), SHIPPED_LEVELS);

    let mut refused: Vec<String> = Vec::new();
    let mut refused_crouched = 0usize;
    let mut total_bodies = 0usize;

    for level in &levels {
        let table = load_spawn_table(&assets, level)
            .unwrap_or_else(|error| panic!("{level}: spawn table must parse: {error}"));
        let grid_bytes = assets
            .grid_bytes(level)
            .unwrap_or_else(|error| panic!("{level}.grid must be readable: {error}"));
        let grid = Grid::parse(level, &grid_bytes)
            .unwrap_or_else(|error| panic!("{level}.grid must parse: {error}"));
        let seed = level.bytes().fold(0x9E37_79B9u32, |accumulator, byte| {
            accumulator.wrapping_mul(31).wrapping_add(u32::from(byte))
        });
        let mut rng = Lehmer::new(seed);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let initial = populate_into(&table, &grid, &people, -1, &mut rng, &mut occupied);
        let phase0 = populate_into(&table, &grid, &people, 0, &mut rng, &mut occupied);

        for body in initial.placed.iter().chain(phase0.placed.iter()) {
            if body.section != Section::People {
                continue;
            }
            total_bodies += 1;
            let movement = movepoints::character_movement(
                body,
                &people,
                &item_tables,
                &item_sets,
                &unit_inv,
                Stance::SimpleStand,
                Gait::Walk,
                0,
            )
            .expect("a Section::People body must resolve against people.txt");
            if movepoints::hex_budget(
                movement.turn_start_mp,
                movement.mp_per_hex,
                movement.overloaded,
            ) == 0
            {
                refused.push(format!(
                    "{level}/{} (turn_start_mp={} mp_per_hex={} overloaded={})",
                    body.person, movement.turn_start_mp, movement.mp_per_hex, movement.overloaded
                ));
            }
            // The SAME bodies, crouched (`sub_583730` multiplies the hex by
            // `hex_cost_crouch_factor`) -- reachable in this port through `GameScene::switch_to_sit`,
            // so this is not a hypothetical state.
            let crouched = movepoints::character_movement(
                body,
                &people,
                &item_tables,
                &item_sets,
                &unit_inv,
                Stance::Crouch,
                Gait::Walk,
                0,
            )
            .expect("a Section::People body must resolve against people.txt");
            if movepoints::hex_budget(
                crouched.turn_start_mp,
                crouched.mp_per_hex,
                crouched.overloaded,
            ) == 0
            {
                refused_crouched += 1;
            }
        }
    }
    refused.sort();

    eprintln!(
        "corpus (both spawn passes, {} maps, {total_bodies} Section::People bodies): the \
         first-step gate refuses {} of them standing, {refused_crouched} crouched: {refused:#?}",
        levels.len(),
        refused.len()
    );

    assert_eq!(
        refused,
        vec![
            "cybercenter/mortimer (turn_start_mp=0 mp_per_hex=12 overloaded=false)".to_owned(),
            "police_dept/bik14 (turn_start_mp=34 mp_per_hex=7 overloaded=true)".to_owned(),
            "prison/speaker (turn_start_mp=0 mp_per_hex=12 overloaded=false)".to_owned(),
            "reactor/roby_soul (turn_start_mp=0 mp_per_hex=12 overloaded=false)".to_owned(),
        ],
        "the bodies `MovingBody::start` refuses in BOTH modes must stay named, not just counted"
    );
    // Crouching DOUBLES the hex price (`hex_cost_crouch_factor`), so the natural worry is that a
    // crouched body joins this list -- a state `GameScene::switch_to_sit` really can put a body in.
    // Measured: it does not, the list is the same 4. The three `turn_start_mp = 0` bodies are
    // refused at any price at all, and no other shipped body's turn-start balance is small enough
    // to be refused at double price either.
    assert_eq!(
        refused_crouched,
        refused.len(),
        "crouching prices a hex at double and must not, on shipped data, refuse anybody new"
    );
}

/// M5.8 corpus gate for `sub_514A70`: run [`movepoints::can_run`] over every `Section::People` body
/// the whole shipped corpus places, with all three of its terms resolved off real data -- worn
/// armour (`armors.txt`'s `suit` column through `item_sets.txt`), the species-matrix column the
/// `hands` cell puts the body in (`hold::weapon_class_of`), and whether that column's `Run` cell
/// resolves any clip name at all.
///
/// Pins the exact veto counts per REASON, so that (a) the "bodies that cannot run" population is a
/// measured number rather than a claim, and (b) a regression that quietly drops one of the three
/// terms shows up as a changed count instead of as a still-plausible total.
#[test]
fn every_placed_bodys_can_run_verdict_over_the_whole_corpus() {
    let Some(assets) = assets() else { return };
    let people = PeopleTables::load(&assets).expect("people.txt must parse");
    let item_tables = ItemTables::load(&assets).expect("item tables must parse");
    let item_sets = ItemSets::load(&assets).expect("item_sets.txt must parse");

    let levels = shipped_levels(&assets);
    assert_eq!(levels.len(), SHIPPED_LEVELS);

    let mut species_cache: BTreeMap<String, Option<Species>> = BTreeMap::new();
    // Normalized clip path -> whether its `.SKEL` actually reads and parses, so the whole corpus
    // pass opens each shipped clip at most once.
    let mut clip_cache: BTreeMap<String, bool> = BTreeMap::new();
    let mut total = 0usize;
    let mut can_run = 0usize;
    let mut scuba = 0usize;
    let mut heavy_class = 0usize;
    let mut no_run_clip = 0usize;
    let mut vetoed_species: BTreeMap<String, usize> = BTreeMap::new();

    for level in &levels {
        let table = load_spawn_table(&assets, level)
            .unwrap_or_else(|error| panic!("{level}: spawn table must parse: {error}"));
        let grid_bytes = assets
            .grid_bytes(level)
            .unwrap_or_else(|error| panic!("{level}.grid must be readable: {error}"));
        let grid = Grid::parse(level, &grid_bytes)
            .unwrap_or_else(|error| panic!("{level}.grid must parse: {error}"));
        let seed = level.bytes().fold(0x9E37_79B9u32, |accumulator, byte| {
            accumulator.wrapping_mul(31).wrapping_add(u32::from(byte))
        });
        let mut rng = Lehmer::new(seed);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let initial = populate_into(&table, &grid, &people, -1, &mut rng, &mut occupied);
        let phase0 = populate_into(&table, &grid, &people, 0, &mut rng, &mut occupied);

        for body in initial.placed.iter().chain(phase0.placed.iter()) {
            if body.section != Section::People {
                continue;
            }
            let Some(person) = people.people.get(&body.person) else {
                continue;
            };
            total += 1;
            let class = hold::weapon_class_of(&item_sets, &item_tables, body);
            let species = species_cache
                .entry(person.animations.clone())
                .or_insert_with(|| {
                    assets
                        .asset_bytes(&person.animations)
                        .ok()
                        .and_then(|bytes| Species::parse(&person.animations, &bytes).ok())
                });
            // M5.9 review fix: count the clips that RESOLVE, not the names the cell spells.
            // The live loader's third `can_run` term is `IdlePools::run.len()`, and
            // `level::scene::resolve_clip_pool` silently drops (diagnosed, not fatal) every name
            // whose `.SKEL` does not read or parse -- so counting names here was measuring a
            // different predicate from the one the game runs, and would have missed a cell that
            // names only clips the tree never shipped. Same `clip_logical_path` prefix, same
            // `Skel::parse`, same nine-LOADED-clips bound (`MAX_CLIPS_PER_CELL`).
            let run_clips = species.as_ref().map_or(0, |species| {
                resolved_clip_count(
                    &assets,
                    species.clips(SpeciesStance::SimpleStand, class, Action::Run),
                    &mut clip_cache,
                )
            });
            let wears_scuba = movepoints::wears_scuba(body, &item_tables, &item_sets);

            if wears_scuba {
                // Recorded finding (M5.8 mutation testing): on the shipped corpus the scuba term is
                // UNOBSERVABLE -- every body wearing a `suit = scuba` armour is a `spacemarine`, and
                // `space.txt`'s `Simple Stand` block has no `Run` clip in any column, so the
                // clip-count term already refuses it. Deleting `!wears_scuba` from `can_run` changes
                // no verdict anywhere in this corpus; only `movepoints`' own unit tests catch it.
                // Asserted rather than merely noted, so a future data/species change that makes the
                // two terms diverge shows up HERE as a failure that has to be re-measured.
                assert_eq!(
                    run_clips, 0,
                    "{level}: {:?} wears scuba AND has run clips -- the two veto terms have stopped \
                     coinciding on shipped data, which is a finding worth re-measuring",
                    body.person
                );
            }
            if movepoints::can_run(wears_scuba, class, run_clips) {
                can_run += 1;
                continue;
            }
            // Reason breakdown, in `sub_514A70`'s own test order -- a body can trip more than one.
            if wears_scuba {
                scuba += 1;
            } else if matches!(class, WeaponClass::Autocannon | WeaponClass::Rocket) {
                heavy_class += 1;
            } else {
                no_run_clip += 1;
            }
            *vetoed_species
                .entry(format!("{}/{class:?}", person.animations))
                .or_default() += 1;
        }
    }

    eprintln!(
        "can_run over {total} placed Section::People bodies ({} maps, both spawn passes): \
         may run {can_run}, vetoed by scuba {scuba}, by autocannon/rocket {heavy_class}, \
         by a blank Run cell {no_run_clip}; vetoed species/class: {vetoed_species:?}",
        levels.len()
    );

    assert_eq!(
        total, 711,
        "same body population the weight gate above counts"
    );
    assert_eq!(can_run + scuba + heavy_class + no_run_clip, total);
    // Measured by this test, not predicted. `scuba` is the `armor_5` (= `armor (mars_dril_m2)`,
    // `suit = scuba`) rows on `crossroad`/`energy`, every one of them a `spacemarine` -- whose
    // species `space.txt` has no `Simple Stand` Run clips either, so both halves fire and the scuba
    // half is the one reported, because `sub_514A70` tests it first.
    assert_eq!(scuba, 6);
    assert_eq!(heavy_class, 30);
    assert_eq!(no_run_clip, 17);
    // 682 -> 658 on 2026-08-08: the three VETO counts are unchanged, only the population shrank
    // (the difficulty rule, `sub_50D980` -- see the weight gate's own note above).
    assert_eq!(can_run, 658);
    // The one shipped body where the CLASS term is doing work the clip-count term cannot:
    // `big_rat.txt`'s `Simple Stand`/`Autocannon`/`Run` cell is FILLED, so only `sub_514A70`'s own
    // `weapon[+180] == 4` keeps this port agreeing with the original here. Drop the class term from
    // `can_run` and this entry disappears while every other count survives.
    assert_eq!(
        vetoed_species
            .get("scripts/species/big_rat.txt/Autocannon")
            .copied(),
        Some(1),
        "police_dept's `bik14` (an autocannon-carrying big_rat) must be vetoed by the CLASS term"
    );
    // ...and the mirror image: nothing shipped hits the two species whose `Cannon` column has a
    // `Walk` clip but no `Run` one, which is the one place this port's clip-count term REFUSES a
    // body the original would have let run (`movepoints::can_run`'s own doc).
    for species in ["armyuser.txt", "newarmyuser.txt"] {
        assert_eq!(
            vetoed_species
                .get(&format!("scripts/species/{species}/Cannon"))
                .copied(),
            None,
            "no shipped body reaches the {species} Cannon divergence"
        );
    }
}

/// How many of `references`' clip names actually RESOLVE to a parseable `.SKEL` -- the same count
/// `level::scene::resolve_clip_pool` arrives at for the same cell, reproduced here (an integration
/// test binary cannot reach that private function) so this file's `can_run` gate runs the same
/// third term the live loader does. `MAX_CLIPS_PER_CELL` (9 LOADED clips) is reproduced too: the
/// original's own tokenizer loop stops there.
fn resolved_clip_count(
    assets: &Assets,
    references: &[String],
    cache: &mut BTreeMap<String, bool>,
) -> usize {
    const MAX_CLIPS_PER_CELL: usize = 9;
    let mut resolved = 0usize;
    for reference in references {
        if resolved == MAX_CLIPS_PER_CELL {
            break;
        }
        let logical = clip_logical_path(reference);
        let loads = *cache.entry(logical.to_lowercase()).or_insert_with(|| {
            assets
                .asset_bytes(&logical)
                .ok()
                .is_some_and(|bytes| Skel::parse(&logical, &bytes).is_ok())
        });
        if loads {
            resolved += 1;
        }
    }
    resolved
}

const SHIPPED_LEVELS: usize = 31;

/// Every level a `Scripts/Spawn/<name>.txt` ships for -- mirrors `tests/logic_spawn_runtime.rs`'s
/// own `shipped_levels`, duplicated here (each corpus test file keeps its own copy, matching this
/// crate's own convention of not sharing helpers across integration test binaries) rather than
/// imported, since integration test binaries cannot import from one another.
fn shipped_levels(assets: &Assets) -> Vec<String> {
    let models = assets.base.join("Data_unpacked/kdr_maps/Models");
    // Через `shipped_corpus`: голое перечисление каталога считает `h_sandbox.grid` (песочница
    // разработчика — она остаётся на месте) и AppleDouble-двойники macOS `._*.grid` частью
    // ПОСТАВКИ, и золотые 31 таблица/31 грид разъезжаются при неизменной поставке.
    shipped_corpus::shipped_stems(&models, "grid")
}
