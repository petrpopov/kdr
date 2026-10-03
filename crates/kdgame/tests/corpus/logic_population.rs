//! Measurement + Part-C regression: how many bodies `crate::logic::spawn_runtime::populate`
//! actually places at a level load, on `h_house` and across the whole shipped corpus.
//!
//! It is not: it is the literal the script action `spawnz(X)` passes (`sub_54B490`, vtable slot
//! 12), and it selects rows whose `phase` column is EMPTY. 118 - 6 = 112.
//! Второй проход при `phase == -1` ставил ВСЮ таблицу (на `h_house` 21 враг вместо 7): «фаза N» и
//! «пустая фаза» не пересекаются и вместе покрывают таблицу. Итог корпуса 912 -> 800: 118 тел в
//! строках с пустой фазой, шесть новых сели без конкуренции за гексы. Числа печатаются, а не
//! зашиты: источник истины — шипнутые таблицы, утверждения ловят лишь грубые регрессии.

use crate::common::game_dir;
use crate::common::shipped_corpus;
use kdgame::level::scene::GameScene;
use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy};
use kdgame::model::skin_mesh::clip_logical_path;
use kdgame::model::species::{Action, Species, Stance, WeaponClass};
use kdgame::shell::Assets;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;

/// The highest campaign `phase` any shipped `Scripts/Spawn/*.txt` column ever names (measured by a
/// full corpus scan of the `phase` column across every level: values 0..=5 appear, nothing
/// higher) -- the upper bound the corpus-wide occupancy gates below sweep through, so a real
/// campaign phase can never reach a phase this test suite never checked.
const MAX_SHIPPED_PHASE: i32 = 5;

/// Известное зерно, которым этот файл сравнивает «что посадил `populate`» с «что нарисовала
/// сцена». Число само по себе ничего не значит — важно, что обе половины берут ОДНО.
const POPULATION_PROBE_SEED: u32 = 0xC0FF_EE42;

/// Every level name with a `Scripts/Spawn/<level>.txt` table, across both overlays -- the same
/// enumeration `examples/dump_spawn.rs` uses for its own "every shipped level" pass.
///
/// Пропущено через `shipped_corpus`: золотое «912 тел на всём корпусе» меряет ШИПНУТУЮ поставку,
/// а в каталоге лежат ещё и `Spawn/h_sandbox.txt` (песочница разработчика, которую он завёл
/// копией `h_house` для ручного теста и убирать не будет — её 11 строк `people` давали 923) и
/// AppleDouble-двойники macOS `._*.txt`, которые вообще не файлы игры.
fn shipped_levels(base: &Path) -> Vec<String> {
    let unpacked = base.join("Data_unpacked");
    let mut levels: Vec<String> = Vec::new();
    for overlay in ["kdr_scripts", "datavz"] {
        for stem in
            shipped_corpus::shipped_stems(&unpacked.join(overlay).join("Scripts/Spawn"), "txt")
        {
            if stem != "ai" {
                levels.push(stem);
            }
        }
    }
    levels.sort();
    levels.dedup();
    levels
}

/// One level's population as a level LOAD resolves it — the single spawn pass at the campaign
/// phase, exactly what `level::scene::load_population` runs (module doc): counts by section, and
/// whether any two bodies landed on the same hex.
struct LevelPopulation {
    people: usize,
    vehicles: usize,
    traders: usize,
}

fn population_for(assets: &Assets, level: &str, phase: i32) -> Option<LevelPopulation> {
    let grid_bytes = assets.grid_bytes(level).ok()?;
    let grid = Grid::parse(level, &grid_bytes).ok()?;
    let people = PeopleTables::load(assets).ok()?;
    let table = load_spawn_table(assets, level).ok()?;

    let mut rng = Lehmer::new(POPULATION_PROBE_SEED);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let this_phase = populate_into(&table, &grid, &people, phase, &mut rng, &mut occupied);

    let mut seen: BTreeSet<usize> = BTreeSet::new();
    for body in &this_phase.placed {
        assert!(
            seen.insert(body.hex),
            "{level}: two bodies share hex {}",
            body.hex
        );
    }

    let (mut people_count, mut vehicles, mut traders) = (0usize, 0usize, 0usize);
    for body in &this_phase.placed {
        match body.section {
            Section::People => people_count += 1,
            Section::Vehicles => vehicles += 1,
            Section::Traders => traders += 1,
        }
    }
    Some(LevelPopulation {
        people: people_count,
        vehicles,
        traders,
    })
}

#[test]
fn h_house_population_at_phase_zero() {
    let base = game_dir();
    let assets = Assets::new(base);
    let Some(population) = population_for(&assets, "h_house", 0) else {
        eprintln!("skip: h_house data unavailable");
        return;
    };
    println!(
        "h_house @ phase 0: {} people, {} vehicles (tech), {} traders",
        population.people, population.vehicles, population.traders
    );
    assert!(
        population.people > 0,
        "h_house must place at least one Section::People body at phase 0"
    );
}

#[test]
fn population_across_every_shipped_level() {
    let base = game_dir();
    let assets = Assets::new(base.clone());
    let levels = shipped_levels(&base);
    if levels.is_empty() {
        eprintln!("skip: no Scripts/Spawn tables found");
        return;
    }

    let (mut people_total, mut vehicles_total, mut traders_total) = (0usize, 0usize, 0usize);
    let mut levels_with_bodies = 0usize;
    for level in &levels {
        let Some(population) = population_for(&assets, level, 0) else {
            println!("{level}: population unavailable (no grid/people/spawn table)");
            continue;
        };
        println!(
            "{level:24} people={:<5} vehicles={:<4} traders={:<4}",
            population.people, population.vehicles, population.traders
        );
        people_total += population.people;
        vehicles_total += population.vehicles;
        traders_total += population.traders;
        if population.people + population.vehicles + population.traders > 0 {
            levels_with_bodies += 1;
        }
    }
    println!(
        "== {} levels, phase 0: {people_total} people, {vehicles_total} vehicles (tech, never \
         rendered -- tech.txt has no animations column), {traders_total} traders (never \
         rendered -- no skin/species table backs a trader identity) ==",
        levels.len()
    );
    assert!(
        levels.len() >= 30,
        "expected the full shipped level roster, got {levels:?}"
    );
    assert!(
        levels_with_bodies > 0,
        "at least one shipped level must place somebody"
    );
    assert!(
        people_total > 0,
        "the corpus as a whole must place at least one Section::People body"
    );
}

/// The Part-C brief's own gate, run across every shipped level rather than only `h_house`:
/// `GameScene`'s actually-rendered body count (`PreparedLevel::characters`) must equal how many
/// DRAWN-section bodies `populate` placed for that level, UNLESS a body's own skin/species/clip
/// data failed to resolve (never observed on the shipped corpus, per this test's own assertion) --
/// printed per level so a real loss would be visible, not silently averaged away.
/// Все три счётчика сравниваются по уровню, а не только их сумма: регрессия, потерявшая всю технику
/// и набравшая равное число людей-призраков, не пройдёт. У торговца есть рисуемая личность, и он
/// стоит в `PreparedLevel::characters` наравне со всеми.
#[test]
fn rendered_population_matches_populate_across_every_shipped_level() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base.clone()));
    let levels = shipped_levels(&base);
    if levels.is_empty() {
        eprintln!("skip: no Scripts/Spawn tables found");
        return;
    }

    let mut mismatches: Vec<String> = Vec::new();
    let mut total_vehicles = 0usize;
    for level in &levels {
        let Some(expected) = population_for(&Assets::new(base.clone()), level, 0) else {
            continue;
        };
        // Обе половины сравнения должны тянуть числа из ОДНОГО потока.
        // Живая загрузка сеет генератор часами, как движок, а `population_for` берёт известное
        // зерно — закрепляем его же, иначе тесные зоны раздают клетки по-разному и счётчики
        // расходятся не по существу.
        kdgame::logic::rng::pin_seed(Some(POPULATION_PROBE_SEED));
        let scene = match GameScene::load(Rc::clone(&assets), level) {
            Ok(scene) => scene,
            Err(error) => {
                println!("{level}: level itself failed to load ({error}), skipping");
                continue;
            }
        };
        let rendered = scene.prepared().characters.len();
        // Нарисованных секций ТРИ.
        let drawn_sections = expected.people + expected.vehicles + expected.traders;
        total_vehicles += expected.vehicles;
        println!(
            "{level:24} rendered={rendered:<5} populate(People)={:<5} populate(Vehicles)={:<5} \
             populate(Traders)={:<5}",
            expected.people, expected.vehicles, expected.traders
        );
        if rendered != drawn_sections {
            mismatches.push(format!(
                "{level}: rendered {rendered}, populate said {} People + {} Vehicles + {} Traders",
                expected.people, expected.vehicles, expected.traders
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "every People, Vehicles AND Traders body populate() places should render on the shipped \
         corpus (skin/species data all resolves): {mismatches:?}"
    );
    // Measured across the 31 shipped spawn tables at phase 0 (`cargo run --example dump_tech`).
    //
    // The difficulty rule (`sub_50D980`,
    // `logic::spawn_runtime::difficulty_respawner_adjust`) now scales every record's `quantity` by
    // `game.type` -- `ceil(quantity * 0.8)` at the shipped default -- so seven of those vehicles
    // were bodies the original never places.
    assert_eq!(
        // 187 -> 156, разница ровно 31 -- столько тел в строках `vehicles` с ПУСТОЙ колонкой фазы
        // во всех 33 таблицах.
        // Техника сошлась БЕЗ ОСТАТКА (187 -> 156, ровно 31 тело): ни одна машина не терялась на
        // конкуренции за клетки.
        total_vehicles,
        156,
        "placed `Section::Vehicles` bodies across the whole shipped corpus at phase 0"
    );
}

/// A SCRIPTED spawn (`phase == -1`, the selector `spawnz(X)` uses) must never seat a body on a hex
/// the level's own load pass already gave to somebody else.
///
/// The order here is the order the game will run them in: the load pass at the campaign phase
/// first, then the `-1` selection on top of the SAME [`Occupancy`] -- which is what the original
/// does too, since `PoL::SpawnAct` spawns into the live map rather than into a fresh one
/// Both passes here are still
/// `populate_into` calls, so this stays a pure `logic::spawn_runtime` property; the scripted
/// entry point itself does not exist yet.
///
/// **Why it is worth a corpus sweep.** When the two passes ran against INDEPENDENT occupancy, a
/// prior review pinned exactly 2 collisions at phase 0 -- `h_house` hex 1476
/// (`patrol_drone_1`/`player`) and `lift` hex 1143 (`tom_1`/`tom`) -- and judged both invisible.
/// Sweeping every phase a shipped table references (`0..=`[`MAX_SHIPPED_PHASE`]) finds a third that
/// review missed and that is genuinely visible: `h_house`'s `specops` row (empty phase, zone
/// `mercenaries`, quantity 4) and its `mercenaries` row (phase `2.3`, the SAME zone, quantity 4)
/// claim the identical 4 hexes once the campaign reaches phase 2 or 3 -- both `Section::People`
/// bodies that DO resolve and DO render. That is a real "two characters fused onto one hex" a
/// player could see, and it is exactly the case `spawnz(specops)` will hit mid-campaign.
#[test]
fn a_scripted_spawn_never_lands_on_a_hex_the_load_pass_already_claimed() {
    let base = game_dir();
    let assets = Assets::new(base.clone());
    let levels = shipped_levels(&base);
    if levels.is_empty() {
        eprintln!("skip: no Scripts/Spawn tables found");
        return;
    }

    let mut collisions: Vec<String> = Vec::new();
    let mut checks = 0usize;
    for level in &levels {
        let Ok(grid_bytes) = assets.grid_bytes(level) else {
            continue;
        };
        let Ok(grid) = Grid::parse(level, &grid_bytes) else {
            continue;
        };
        let Ok(people) = PeopleTables::load(&assets) else {
            continue;
        };
        let Ok(table) = load_spawn_table(&assets, level) else {
            continue;
        };

        for phase in 0..=MAX_SHIPPED_PHASE {
            checks += 1;
            let mut rng = Lehmer::new(0xC0FF_EE42);
            let mut occupied = Occupancy::new(grid.hexes.len());
            let at_load = populate_into(&table, &grid, &people, phase, &mut rng, &mut occupied);
            let scripted = populate_into(&table, &grid, &people, -1, &mut rng, &mut occupied);
            let load_hexes: BTreeSet<usize> = at_load.placed.iter().map(|body| body.hex).collect();
            for body in &scripted.placed {
                if load_hexes.contains(&body.hex) {
                    collisions.push(format!("{level} phase={phase}: hex {}", body.hex));
                }
            }
        }
    }
    assert!(
        checks > 0,
        "expected at least one level with a readable grid/people/spawn table"
    );
    println!(
        "load-pass / scripted-spawn hex collisions across {checks} (level, phase) checks: \
         {collisions:?}"
    );
    assert!(
        collisions.is_empty(),
        "a shared `Occupancy` must make this zero across every shipped level and every phase a \
         real spawn table references: {collisions:?}"
    );
}

/// The `.` between `drinker_lazy_03` and `drinker_lazy_04` on `bardrinker.txt`'s `Lazy` cells (file
/// lines 5 and 21, columns `Freehands` and `Pistol`, i.e. 4 cells) was recorded as shipped rot that
/// cost the species 2 of its 5 clips. It is not rot: `.` is one of the five bytes the ORIGINAL's
/// clip-cell tokenizers cut on (`", .;\t"`, `sub_446FC0` for a bipedal file / `sub_447200` for a
/// vehicle row), so the original reads five clip names here and so does this port now
/// (`model::species::CLIP_CELL_DELIMITERS`).
#[test]
fn bardrinker_lazy_cell_yields_all_five_shipped_clips_the_original_tokenizer_sees() {
    let base = game_dir();
    let assets = Assets::new(base);
    let Ok(species_bytes) = assets.asset_bytes("scripts/species/bardrinker.txt") else {
        eprintln!("skip: scripts/species/bardrinker.txt unavailable");
        return;
    };
    let species = Species::parse("scripts/species/bardrinker.txt", &species_bytes)
        .expect("bardrinker.txt must parse as a species table");
    // All four affected cells: the `Lazy` row's `Freehands`/`Pistol` columns under both
    // `Simple Stand:` and `Guard Stand:` (the only 4 cells in the whole 37-file corpus whose
    // tokenization differs between the two splits -- measured).
    for (stance, class) in [
        (Stance::SimpleStand, WeaponClass::Freehands),
        (Stance::SimpleStand, WeaponClass::Pistol),
        (Stance::GuardStand, WeaponClass::Freehands),
        (Stance::GuardStand, WeaponClass::Pistol),
    ] {
        let references: Vec<&str> = species
            .clips(stance, class, Action::Lazy)
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(
            references,
            [
                "drinker_lazy_01",
                "drinker_lazy_02",
                "drinker_lazy_03",
                "drinker_lazy_04",
                "drinker_lazy_05",
            ],
            "{stance:?}/{class:?}: the shipped `.` must CUT (as `\", .;\\t\"` says), not merge \
             `drinker_lazy_03` and `drinker_lazy_04` into one name"
        );

        let resolved: Vec<&str> = references
            .iter()
            .copied()
            .filter(|reference| {
                let logical = clip_logical_path(reference);
                assets.asset_bytes(&logical).is_ok()
            })
            .collect();
        assert_eq!(
            resolved.len(),
            5,
            "{stance:?}/{class:?}: all five names are shipped `.SKEL` files, so all five must \
             resolve -- the two that used to vanish (`drinker_lazy_03`, `drinker_lazy_04`) were \
             lost to the port's tokenizer, not to the data"
        );
    }
}

/// Every spawned body's `facing_degrees`, on every shipped level, must be a value
/// `sub_54A140`'s own `-(h + 6) * 30` can actually produce -- i.e. inside `[-540, -210]`, the
/// closed range hours `1..=12` map onto (`logic::facing::facing_degrees_from_clock_hour`, the one
/// place that conversion lives).
///
/// This is the corpus-level guard on the WIRING, not on the formula (`logic::facing`'s own unit
/// tests pin the arithmetic): a spawn site that went back to open-coding `hour * 30` would emit
/// `[30, 360]` instead and fail here on the first body of the first level, and a spawn site that
/// forgot to convert AT ALL would emit `[1, 12]`. Every body here comes from a shipped
/// `direction` cell — `GameScene::load` carries no incoming squad, so the "no direction data"
/// sentinel (stored `0.0`, itself outside this range on purpose) is not among them; that branch is
/// pinned in `logic::squad`'s own tests instead. The range is checked
/// UNNORMALIZED on purpose -- the original never wraps this value either (`sub_449660`'s `fmod`
/// happens later, at the setter), and normalizing first would let the old positive readings
/// masquerade as valid ones since the two ranges overlap mod 360.
///
/// It also pins that the population's facings genuinely SPREAD (more than a couple of distinct
/// 30-degree buckets across a level), which is what caught the earlier "read the raw cell as
/// degrees" bug and would catch any future collapse to a constant.
///
/// **The census is `912`/`898`**, because the difficulty rule
/// Проверяется на каждом теле: свежепоставленное тело имеет полное здоровье; `None` бывает только у
/// `Section::Traders` или нерезолвленного `sys_name`; точное разбиение корпуса — `912` тел, из них
/// `898` с живым пулом HP и `14` торговцев (пересчитывать тем же прогоном, а не править руками).
/// (`logic::spawn_runtime::difficulty_respawner_adjust`, `sub_50D980`) was wired into
/// `populate_into`: the original scales every spawn record's `quantity` by `game.type` before
/// seating anything, and at the shipped default (`2`, "Сложная") that is `ceil(quantity * 0.8)`.
#[test]
fn every_spawned_facing_is_a_clock_hour_the_original_tokenizer_can_emit() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base.clone()));
    let levels = shipped_levels(&base);
    if levels.is_empty() {
        eprintln!("skip: no Scripts/Spawn tables found");
        return;
    }

    // `-(12 + 6) * 30` and `-(1 + 6) * 30`: the two ends of the shipped `1..=12` hour range.
    let lowest = kdgame::logic::facing::facing_degrees_from_clock_hour(12.0);
    let highest = kdgame::logic::facing::facing_degrees_from_clock_hour(1.0);
    assert!(
        (lowest - -540.0).abs() < 1.0e-4 && (highest - -210.0).abs() < 1.0e-4,
        "sanity: this test's own bounds ({lowest}, {highest})"
    );

    let mut checked = 0usize;
    let mut buckets: BTreeSet<i32> = BTreeSet::new();
    let mut any_level = false;
    // Health accumulators -- `checked` above already counts one per placement here, so it
    // doubles as the health measurement's own "total placed bodies" without a second counter.
    let (mut health_some, mut health_none_traders, mut health_none_unresolved) =
        (0usize, 0usize, 0usize);
    let mut min_max = i32::MAX;
    let mut max_max = i32::MIN;
    for level in &levels {
        let scene = match GameScene::load(Rc::clone(&assets), level) {
            Ok(scene) => scene,
            Err(error) => {
                println!("{level}: level itself failed to load ({error}), skipping");
                continue;
            }
        };
        any_level = true;
        for (_, placement) in scene.bodies() {
            let degrees = placement.facing_degrees;
            assert!(
                (lowest..=highest).contains(&degrees),
                "{level}: body {:?} (record {}) has facing_degrees {degrees}, outside the \
                 [{lowest}, {highest}] a clock hour can produce",
                placement.sys_name,
                placement.record
            );
            checked += 1;
            buckets.insert((degrees / 30.0).round() as i32);

            match placement.health {
                Some(health) => {
                    health_some += 1;
                    assert_eq!(
                        health.current, health.max,
                        "{level}: a freshly placed body ({}) must start with current == max, got \
                         {health:?}",
                        placement.sys_name
                    );
                    min_max = min_max.min(health.max);
                    max_max = max_max.max(health.max);
                }
                None => {
                    if placement.section == Section::Traders {
                        health_none_traders += 1;
                    } else {
                        health_none_unresolved += 1;
                    }
                }
            }
        }
    }
    assert!(any_level, "expected at least one shipped level to load");
    assert!(checked > 0, "expected at least one placed body to check");
    println!(
        "facings checked: {checked} bodies, {} distinct 30-degree buckets",
        buckets.len()
    );
    assert!(
        buckets.len() > 2,
        "the shipped population's facings must actually spread around the dial, got {} distinct \
         buckets -- a collapse to one or two means the conversion stopped reading the hour",
        buckets.len()
    );

    assert_eq!(
        health_none_unresolved, 0,
        "every shipped People/Vehicles sys_name is expected to resolve against \
         people.txt/tech.txt -- a nonzero count here means a placed body's species is missing \
         from the table, not a trader"
    );
    eprintln!(
        "health over {} shipped maps: {health_some} of {checked} placed bodies get a live HP \
         pool ({health_none_traders} None for Section::Traders, {health_none_unresolved} None \
         for an unresolved sys_name); max HP ranges {min_max}..={max_max} across the resolved \
         bodies",
        levels.len()
    );
    // Числа пересняты, когда загрузка уровня перестала делать второй проход с
    // `phase == -1`. Арифметика, сошедшаяся полностью (замер координатора, не рапорт агента):
    assert_eq!(
        checked, 800,
        "total placed bodies across the shipped corpus"
    );
    // Прежние золотые «785 + 15 без пула» пересняты: все 800 посаженных тел, включая 15 торговцев,
    // теперь разрешают живой пул, и ветка `None` пуста по ОБЕИМ причинам.
    assert_eq!(
        health_some, 800,
        "placed bodies that resolve a live HP pool -- с KDR-138 это и торговцы тоже"
    );
    assert_eq!(
        health_none_traders, 0,
        "торговец несёт пул TRADER_HEALTH (KDR-138), а не None -- ненулевое число значит, что \
         кто-то из торговцев снова выпал из пула"
    );
}

/// Every level name this file sweeps for a PROPERTY (as opposed to a golden count): the shipped
/// roster plus the developer's `h_sandbox` sandbox, which `shipped_corpus` deliberately keeps out
/// of the counted corpus but which the engine must still load correctly (`shipped_corpus`'s own
/// module doc).
fn levels_including_sandbox(base: &Path) -> Vec<String> {
    let mut levels = shipped_levels(base);
    let assets = Assets::new(base.to_path_buf());
    for extra in ["h_sandbox"] {
        if !levels.iter().any(|level| level == extra)
            && load_spawn_table(&assets, extra).is_ok()
            && assets.grid_bytes(extra).is_ok()
        {
            levels.push(extra.to_owned());
        }
    }
    levels
}

/// The owner's own live-run bug, pinned: entering `h_house` must show **7** hostile bodies, not 21.
#[test]
fn h_house_places_seven_hostiles_at_phase_zero_and_nobody_a_script_owes() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base));
    let scene = match GameScene::load(Rc::clone(&assets), "h_house") {
        Ok(scene) => scene,
        Err(error) => {
            eprintln!("skip: h_house failed to load ({error})");
            return;
        }
    };
    let hostiles: Vec<&str> = scene
        .bodies()
        .filter(|(_, placement)| placement.team == "enemy")
        .map(|(_, placement)| placement.sys_name.as_str())
        .collect();
    println!("h_house @ phase 0 hostiles: {hostiles:?}");
    assert_eq!(
        hostiles.len(),
        7,
        "h_house at phase 0 must hold 5 controllers + 2 patrol drones and nothing else: {hostiles:?}"
    );
    for scripted in [
        "specops",
        "specops_1",
        "specops_2",
        "specops_3",
        "armored_vechicle",
        "loris",
    ] {
        assert!(
            !hostiles.contains(&scripted),
            "{scripted:?} sits on an empty-phase row: only `spawnz` may place it, never a level \
             load -- got {hostiles:?}"
        );
    }
}

/// The corpus-wide form of the same rule: **no body from an empty-`phase` row may appear at a level
/// load, on any map.**
///
/// `sub_54AA10` accepts an empty phase cell only for the argument `-1`, and `-1` is passed by the
/// script entry (`sub_54B490`, vtable slot 12 = `PoL::SpawnAct`) alone; the level loader takes slot
/// 11 (`sub_54DD60`) with the campaign-phase global.
/// Тест идёт через настоящий [`GameScene::load`] и сверяет размещения загрузчика запись за записью,
/// а не пересчитывает через `phase_matches` (у него свои тесты, и он согласился бы с собой).
///
/// [ДАН] 94 rows across the shipped tables carry an empty `phase`, worth 117 bodies at the shipped
/// default difficulty (118 raw, minus one on `cityhall` where `ceil(5 * 0.8) == 4`), 99 of them
/// hostile.
#[test]
fn no_empty_phase_row_is_ever_placed_by_a_level_load() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base.clone()));
    let levels = levels_including_sandbox(&base);
    assert!(!levels.is_empty(), "expected at least one shipped level");

    let mut offenders: Vec<String> = Vec::new();
    let mut checked_levels = 0usize;
    let mut script_only_rows = 0usize;
    for level in &levels {
        let Ok(table) = load_spawn_table(&assets, level) else {
            continue;
        };
        let script_only: BTreeSet<usize> = table
            .entries
            .iter()
            .filter(|entry| entry.phase.is_empty())
            .map(|entry| entry.record)
            .collect();
        script_only_rows += script_only.len();
        let scene = match GameScene::load(Rc::clone(&assets), level) {
            Ok(scene) => scene,
            Err(error) => {
                println!("{level}: level itself failed to load ({error}), skipping");
                continue;
            }
        };
        checked_levels += 1;
        for (_, placement) in scene.bodies() {
            if script_only.contains(&placement.record) {
                offenders.push(format!(
                    "{level}: record {} ({}) has an EMPTY phase column but was placed at load",
                    placement.record, placement.sys_name
                ));
            }
        }
    }
    println!(
        "{checked_levels} levels checked, {script_only_rows} script-only (empty-phase) rows in \
         their tables"
    );
    assert!(
        checked_levels >= 30,
        "expected the full shipped roster to load, got {checked_levels} levels"
    );
    assert!(
        script_only_rows >= 90,
        "the shipped tables carry 94 empty-phase rows; finding {script_only_rows} means the phase \
         column stopped parsing, and this gate would then pass vacuously"
    );
    assert!(
        offenders.is_empty(),
        "an empty `phase` cell means `spawnz` and only `spawnz` may place that row: {offenders:?}"
    );
}

/// **The player is not lost on any map** — the one risk in dropping the `phase == -1` pass.
///
/// [ДАН] the shipped split, re-derived here from the tables rather than hardcoded, and pinned
/// against the recon's own census: `h_house` and `h_sandbox` carry `player` at phase `0` (campaign
/// start maps, where there is no squad to carry in yet, so the loader must seat him), `cybercenter`
/// carries `player` with an EMPTY phase — that row belongs to the scene `cybr_tony_act_a/b`, which
/// does `disappear(player) & spawnz(player)` to move the squad into different zones.
#[test]
fn the_player_is_placed_on_every_map_whose_player_row_the_load_phase_accepts() {
    let base = game_dir();
    let assets = Rc::new(Assets::new(base.clone()));
    let levels = levels_including_sandbox(&base);
    assert!(!levels.is_empty(), "expected at least one shipped level");

    let mut with_player_row: Vec<String> = Vec::new();
    let mut placed_at_load: Vec<String> = Vec::new();
    let mut script_only: Vec<String> = Vec::new();
    for level in &levels {
        let Ok(table) = load_spawn_table(&assets, level) else {
            continue;
        };
        let player_rows: Vec<&kdgame::logic::spawn::SpawnEntry> = table
            .entries
            .iter()
            .filter(|entry| entry.section == Section::People && entry.people == "player")
            .collect();
        if player_rows.is_empty() {
            continue;
        }
        with_player_row.push(level.clone());
        let expected_at_load = player_rows
            .iter()
            .any(|entry| kdgame::logic::spawn_runtime::phase_matches(&entry.phase, 0));
        let scene = match GameScene::load(Rc::clone(&assets), level) {
            Ok(scene) => scene,
            Err(error) => panic!("{level} carries a `player` row but failed to load: {error}"),
        };
        let seated = scene
            .bodies()
            .filter(|(_, placement)| placement.sys_name == "player")
            .count();
        if expected_at_load {
            assert!(
                seated >= 1,
                "{level}: a `player` row passes the load's phase filter, so the loader must seat \
                 him -- seated {seated}"
            );
            placed_at_load.push(level.clone());
        } else {
            assert_eq!(
                seated, 0,
                "{level}: the only `player` row is script-only (empty phase), so a level load must \
                 NOT seat him -- that body belongs to `spawnz(player)`"
            );
            script_only.push(level.clone());
        }
    }
    println!(
        "maps with a `player` row: {with_player_row:?}; seated at load: {placed_at_load:?}; \
         script-only: {script_only:?}"
    );
    assert_eq!(
        placed_at_load,
        ["h_house", "h_sandbox"],
        "the two campaign-start maps must still seat the player themselves"
    );
    assert_eq!(
        script_only,
        ["cybercenter"],
        "`cybercenter`'s `player` row is the one with an empty phase cell (the `cybr_tony_act` \
         squad reshuffle), and it is the only one"
    );
}
