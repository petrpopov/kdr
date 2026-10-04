//! Headless real-data gate for `logic::unit_inv` / `logic::movepoints`: the shipped
//! `Scripts/pol/unit_inv.txt` and the movement-point arithmetic built on it. Mirrors
//! `logic_tables.rs`'s own style (same env override, same silent skip when the data volume is
//! unavailable).

use crate::common::game_dir;
use crate::common::shipped_corpus;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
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
use std::collections::BTreeMap;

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

/// ДРУГИЕ 6 строк файла (5 потолков создания персонажа, не моделируемых крейтом, и gore-флаг
/// `all_visible_when_moves_unlimited`) — по имени и числу, чтобы рост `UnitInv` показал, что уходит
/// из списка, а смена данных не растворилась тихо. Сжалось до 6, когда типизирован `blood` (гейт
/// декалей смерти, `sub_546CC0`, док `unit_inv.rs`).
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
            "all_visible_when_moves_unlimited",
        ],
        "unit_inv.txt's non-combat rows changed shape -- update UnitInv's scope or this pin"
    );
    // 33 known + 6 unrecognized = 39 non-blank rows total (the file's own 40th line is blank).
    assert_eq!(load.unrecognized.len(), 6);
}

/// The 21 `accuracy_*`/`grenade_*`/`explosion_damage_base` combat-math keys of `UnitInv`,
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

/// [`movepoints::mp_per_hex`]/[`movepoints::turn_start_mp`] каждой строки `people.txt` (только
/// `strength`/`dexterity`, без веса — вес гоняет
/// [`every_placed_bodys_weight_and_mp_after_expanding_item_sets`]) совпадает с ТОЧНЫМ закреплённым
/// распределением, не диапазоном: проверка `1..=12` пропустила бы регресс формулы внутри границ
/// (напр. off-by-one в `hex_cost_factor2`); числа независимо пересчитаны отдельным парсером
/// `people.txt`.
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

/// Каждое тело `Section::People`, которое [`kdgame::logic::spawn_runtime::populate_into`] ставит на
/// всём корпусе (31 карта, ОБА прохода загрузки: сентинел `phase == -1`, затем фаза вызывающего,
/// `0` по умолчанию — как `level::scene::load_population`), через
/// [`movepoints::character_movement`] с РЕАЛЬНЫМ весом — корпусной гейт, которого не было: старая
/// версия звала `turn_start_mp` только с `carried_weight = 0.0` и регресс разворота веса (ячейки
/// снаряжения — КЛЮЧИ `item_sets.txt`, не голые `sys_name`) не поймала бы в принципе. Закреплены и
/// категории [`movepoints::CharacterMovement::unweighed_items`]: после
/// [`kdgame::logic::inventory::fill`] остаются только `ammo(...)` (в `ammunition.txt` нет
/// `weight`), `key(...)` и `money(...)`; `weapon(...)`/`armor(...)` значили бы, что разворот снова
/// теряет настоящие предметы.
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

    // Снято тестом после починки `inventory::fill`; закреплено, чтобы возврат к
    // `ItemTables::kind_of` по имени ячейки (оставлявший целые оружие и броню без веса) падал
    // громко. Правило сложности проведено в спавн-фабрику
    // (`logic::spawn_runtime::difficulty_respawner_adjust`, `sub_50D980`): `quantity`
    // масштабируется по `game.type` до посадки (по умолчанию `2`, «Сложная»: `ceil(quantity *
    // 0.8)`).
    // 710, не 711: коммит 2b24d393 (расстановка тремя проходами — техника, люди, торговцы, как
    // хвост `sub_549BC0`, порядок снят исполнением) заставил технику занимать клетки раньше людей;
    // в china_town один `stormtrooper_3` теперь не находит свободного места (50 -> 49, остальные
    // карты тело в тело те же). Пин 711 остался от прежнего порядка «по строкам файла».
    assert_eq!(total_bodies, 710);
    assert_eq!(
        overloaded_count, 1,
        "exactly one shipped body is over its own max_weight, and it is {overloaded_bodies:?}"
    );
    // Назван, не только посчитан: `movepoints::hex_budget` для перегруженного тела `0` (первый тест
    // `sub_581A90`) — единственный реальный случай для OVERLOAD-теста `tests/logic_movement.rs`. НЕ
    // единственное тело, которому отказывает гейт первого шага (`sub_5BB8B0`): ещё три с
    // `turn_start_mp` `0` — полный список меряет
    // `the_bodies_the_first_step_gate_refuses_in_both_modes`.
    assert_eq!(
        overloaded_bodies,
        vec!["police_dept/bik14 (20.4 of 15.2)".to_owned()],
        "the one overloaded shipped body must stay identifiable"
    );
    // Поиск места посадки — розыгрыш с повторами оригинала (`sub_515B80`,
    // `spawn_runtime::draw_free_hex`): потребляет RNG, и каждая ячейка `(~ a b c)` после читает
    // другую точку потока; проверка «клетка свободна» у машины смотрит весь габарит (`sub_54E3B0`
    // передаёт слоту 8 код размера), крупные ретраят чаще. Итоги двигаются на несколько единиц при
    // смене посадки: ожидаемо, не регресс.
    assert_eq!(
        unweighed_category_counts,
        BTreeMap::from([
            ("ammo".to_owned(), 1327),
            ("key".to_owned(), 12),
            ("money".to_owned(), 138),
        ])
    );
    assert_eq!(turn_start_mp_min, 0);
    assert_eq!(turn_start_mp_max, 150);
    let expected_mp_per_hex: BTreeMap<i32, usize> = BTreeMap::from([
        (2, 290),
        (3, 7),
        (4, 115),
        (5, 7),
        (6, 218),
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

/// **Какие шипнутые тела отвергает гейт первого шага `sub_5BB8B0` ещё до вопроса о бое** —
/// `movepoints::hex_budget(turn_start_mp, mp_per_hex, overloaded) == 0` на каждом теле
/// `Section::People` корпуса в состоянии загрузки (`Stance::SimpleStand`/`Gait::Walk`, свежий
/// баланс: `current_mp` стартует с `turn_start_mp`). Боевого члена у гейта нет (ни `sub_581A90`, ни
/// `sub_5C03E0` не спрашивают `sub_5C3800`; только СПИСАНИЕ `sub_518DF0`): такое тело не пойдёт В
/// ОБОИХ режимах.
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
    assert_eq!(
        refused_crouched,
        refused.len(),
        "crouching prices a hex at double and must not, on shipped data, refuse anybody new"
    );
}

/// Корпусный гейт `sub_514A70`: [`movepoints::can_run`] на каждом теле `Section::People` корпуса,
/// все три члена — по реальным данным: надетая броня (`armors.txt` `suit` через `item_sets.txt`),
/// колонка матрицы видов по ячейке `hands` (`hold::weapon_class_of`), разрешает ли ячейка `Run`
/// хоть один клип. Точные счётчики отказов по ПРИЧИНАМ: регресс, молча роняющий один из трёх
/// членов, виден сменой счётчика, не правдоподобным итогом.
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
            // Считаем клипы, которые РАЗРЕШАЮТСЯ, не имена в ячейке (тот же `clip_logical_path`,
            // `Skel::parse`, предел девяти загруженных клипов `MAX_CLIPS_PER_CELL`): третий член
            // `can_run` — `IdlePools::run.len()`, а `resolve_clip_pool` молча отбрасывает имена с
            // нечитаемым `.SKEL`; счёт по именам мерил бы другой предикат и пропустил ячейку из
            // несуществующих клипов.
            let run_clips = species.as_ref().map_or(0, |species| {
                resolved_clip_count(
                    &assets,
                    species.clips(SpeciesStance::SimpleStand, class, Action::Run),
                    &mut clip_cache,
                )
            });
            let wears_scuba = movepoints::wears_scuba(body, &item_tables, &item_sets);

            if wears_scuba {
                // НЕНАБЛЮДАЕМО на корпусе (мутационная находка): каждый носитель `suit = scuba` —
                // `spacemarine`, а `Simple Stand` у `space.txt` не имеет клипа `Run`, член по числу
                // клипов уже отказывает; удаление `!wears_scuba` из `can_run` вердиктов не меняет,
                // ловят только юнит-тесты `movepoints`. Закреплено утверждением, чтобы расхождение
                // членов после смены данных проявилось ЗДЕСЬ.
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
        total, 710,
        "same body population the weight gate above counts"
    );
    assert_eq!(can_run + scuba + heavy_class + no_run_clip, total);
    // Снято тестом. `scuba` — строки `armor_5` (= `armor (mars_dril_m2)`, `suit = scuba`) на
    // `crossroad`/`energy`, все `spacemarine`, у чьего вида `space.txt` нет и `Simple Stand` Run:
    // срабатывают обе половины, отчитывается scuba, потому что `sub_514A70` проверяет её первой.
    assert_eq!(scuba, 6);
    assert_eq!(heavy_class, 29);
    assert_eq!(no_run_clip, 17);
    // The three VETO counts are unchanged, only the population shrank
    // (the difficulty rule, `sub_50D980` -- see the weight gate's own note above).
    assert_eq!(can_run, 658);
    // The one shipped body where the CLASS term is doing work the clip-count term cannot:
    // `big_rat.txt`'s `Simple Stand`/`Autocannon`/`Run` cell is FILLED, so only `sub_514A70`'s own
    // `weapon[+180] == 4` keeps this port agreeing with the original here.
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
/// third term the live loader does.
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
