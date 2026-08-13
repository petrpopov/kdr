//! M4.6 measurement + Part-C regression: how many bodies `crate::logic::spawn_runtime::populate`
//! actually places once the level-load pass (`phase == -1`) and the campaign's current phase are
//! combined, on `h_house` and across the whole shipped corpus. Also the "population count matches
//! `populate`, on distinct hexes" gate the M4.6 task brief asks for, run against every shipped
//! level rather than just `h_house`.
//!
//! Prints its numbers (`cargo test -p kdgame --release --test logic_population -- --nocapture`)
//! so a report can quote them; the assertions themselves only check for gross regressions (a
//! level placing zero bodies, two bodies sharing a hex), not exact totals -- those are read off
//! the printed output instead of hardcoded, since the shipped spawn tables are the source of
//! truth, not a number typed into this file.
//!
//! `every_spawned_facing_is_a_clock_hour_the_original_tokenizer_can_emit` also carries the M6.1
//! `PopulationPlacement::health` corpus gate (formerly its own `tests/logic_health.rs`), folded
//! into this test's existing per-level `GameScene::load` + `scene.population_placements()` sweep
//! rather than repeating a third independent full-corpus load -- `docs/05-process-speed.md` rule 3
//! names these full corpus sweeps as the real remaining lever on fast-gate time, so a new corpus
//! measurement joins an existing sweep instead of adding one.

mod shipped_corpus;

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
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The highest campaign `phase` any shipped `Scripts/Spawn/*.txt` column ever names (measured by a
/// full corpus scan of the `phase` column across every level: values 0..=5 appear, nothing
/// higher) -- the upper bound the corpus-wide occupancy gates below sweep through, so a real
/// campaign phase can never reach a phase this test suite never checked.
const MAX_SHIPPED_PHASE: i32 = 5;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

/// Same convention as `tests/model_skin_mesh.rs`: an explicit `KDR_GAME_DIR` override that then
/// can't be found is a misconfiguration (panic), not "corpus unavailable" (quiet skip).
fn corpus_available(base: &Path) -> bool {
    if base.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!(
            "KDR_GAME_DIR was set explicitly to {base:?} but it does not look like a game install"
        );
    }
    false
}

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

/// One level's population, both spawn passes combined (module doc): counts by section, and
/// whether any two bodies -- from the SAME pass or across the two passes -- landed on the same
/// hex. The two passes share ONE [`Occupancy`] (`level::scene::load_population`'s own real
/// behavior, `logic::spawn_runtime::populate_into`), so this re-affirms the property
/// `logic_population`'s brief cares about ("different bodies, different hexes") end to end,
/// against real shipped tables, not just the synthetic fixtures `spawn_runtime.rs`'s own tests
/// use.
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

    let mut rng = Lehmer::new(0xC0FF_EE42);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let initial = populate_into(&table, &grid, &people, -1, &mut rng, &mut occupied);
    let this_phase = populate_into(&table, &grid, &people, phase, &mut rng, &mut occupied);

    // Distinct-hex check across BOTH passes combined -- sharing one `Occupancy` must make this
    // hold structurally, not by luck; a failure here would mean the shared-occupancy fix itself
    // regressed.
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    for body in initial.placed.iter().chain(this_phase.placed.iter()) {
        assert!(
            seen.insert(body.hex),
            "{level}: two bodies (of either spawn pass) share hex {}",
            body.hex
        );
    }

    let (mut people_count, mut vehicles, mut traders) = (0usize, 0usize, 0usize);
    for body in initial.placed.iter().chain(this_phase.placed.iter()) {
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
    if !corpus_available(&base) {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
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
    if !corpus_available(&base) {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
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
///
/// Since M4 phase 3 the drawn sections are `Section::People` **and** `Section::Vehicles` (the
/// `tech.txt` -> `species/vehicle.txt` join, `logic::people`'s module doc); only
/// `Section::Traders` still has no renderable identity. Both counts are compared per level rather
/// than only their sum, so a regression that drops all tech and gains an equal number of ghost
/// people cannot pass.
#[test]
fn rendered_population_matches_populate_across_every_shipped_level() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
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
        let scene = match GameScene::load(Rc::clone(&assets), level) {
            Ok(scene) => scene,
            Err(error) => {
                println!("{level}: level itself failed to load ({error}), skipping");
                continue;
            }
        };
        let rendered = scene.prepared().characters.len();
        let drawn_sections = expected.people + expected.vehicles;
        total_vehicles += expected.vehicles;
        println!(
            "{level:24} rendered={rendered:<5} populate(People)={:<5} populate(Vehicles)={:<5}",
            expected.people, expected.vehicles
        );
        if rendered != drawn_sections {
            mismatches.push(format!(
                "{level}: rendered {rendered}, populate said {} People + {} Vehicles",
                expected.people, expected.vehicles
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "every People AND Vehicles body populate() places should render on the shipped corpus \
         (skin/species data all resolves): {mismatches:?}"
    );
    // Measured across the 31 shipped spawn tables at phase 0 (`cargo run --example dump_tech`).
    // Pinned so "all vehicles silently stopped rendering again" cannot pass this gate by making
    // both sides zero.
    //
    // Was `194` before 2026-08-08: the difficulty rule (`sub_50D980`,
    // `logic::spawn_runtime::difficulty_respawner_adjust`) now scales every record's `quantity` by
    // `game.type` -- `ceil(quantity * 0.8)` at the shipped default -- so seven of those vehicles
    // were bodies the original never places.
    assert_eq!(
        total_vehicles, 187,
        "placed `Section::Vehicles` bodies across the whole shipped corpus at phase 0"
    );
}

/// FIXED (this task): `load_population` used to run its two `populate` passes -- the level-load
/// sentinel (`phase == -1`) and the caller's own campaign phase -- against INDEPENDENT hex
/// occupancy, so the second pass could claim a hex the first pass already gave to somebody else.
/// A prior review pinned this as exactly 2 known collisions, `h_house` hex 1476
/// (`patrol_drone_1`/`player`) and `lift` hex 1143 (`tom_1`/`tom`), both judged currently
/// INVISIBLE for reasons unrelated to the bug itself (one side of each pair never rendered at the
/// time: tech was believed to have no clip data, and the second `tom` is a never-resolving
/// `Traders` row) -- but that review only ever checked phase 0. The tech half of that reasoning no
/// longer holds: since M4 phase 3 a `Section::Vehicles` body renders like any other, so `h_house`
/// hex 1476 would have been visible too had the shared-`Occupancy` fix not landed first.
///
/// **Sweeping every phase a shipped table actually references (`0..=`[`MAX_SHIPPED_PHASE`]) finds
/// a THIRD collision that review missed, and this one is genuinely visible:** `h_house`'s own
/// `specops` entry (level-load, zone `mercenaries`, quantity 4) and `mercenaries` entry (phase
/// `2.3`, the SAME zone, quantity 4) claim the identical 4 hexes whenever the campaign phase
/// reaches 2 or 3 -- both `Section::People` bodies that DO resolve and DO render. This is the
/// actual "two characters fused onto one hex" bug a player can see mid-campaign, not merely a
/// data-level fact invisible on screen.
///
/// `level::scene::load_population` now shares ONE [`Occupancy`] across both passes
/// (`logic::spawn_runtime::populate_into`), so this must now hold at ZERO across every phase, not
/// just print a number -- a regression back to independent occupancy would make this fail loudly
/// instead of only being caught by luck.
#[test]
fn the_two_spawn_passes_never_collide_on_a_hex_across_every_shipped_level_and_phase() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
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
            let initial = populate_into(&table, &grid, &people, -1, &mut rng, &mut occupied);
            let this_phase = populate_into(&table, &grid, &people, phase, &mut rng, &mut occupied);
            let initial_hexes: BTreeSet<usize> =
                initial.placed.iter().map(|body| body.hex).collect();
            for body in &this_phase.placed {
                if initial_hexes.contains(&body.hex) {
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
        "phase -1 / phase N hex collisions across {checks} (level, phase) checks: {collisions:?}"
    );
    assert!(
        collisions.is_empty(),
        "the shared-occupancy fix must make this zero across every shipped level and every phase \
         a real spawn table references: {collisions:?}"
    );
}

/// RETRACTION guard for `docs/bugs/2026-07-31-shipped-data-rot.md` §11. The `.` between
/// `drinker_lazy_03` and `drinker_lazy_04` on `bardrinker.txt`'s `Lazy` cells (file lines 5 and
/// 21, columns `Freehands` and `Pistol`, i.e. 4 cells) was recorded as shipped rot that cost the
/// species 2 of its 5 clips. It is not rot: `.` is one of the five bytes the ORIGINAL's clip-cell
/// tokenizers cut on (`", .;\t"`, `sub_446FC0` for a bipedal file / `sub_447200` for a vehicle
/// row), so the original reads five clip names here and so does this port now
/// (`model::species::CLIP_CELL_DELIMITERS`). What used to merge them was the port's own comma-only
/// split.
///
/// The assertion is therefore the opposite of what it used to be: all **5** names parse, and all
/// **5** resolve to a shipped `.SKEL`. A regression back to comma-only splitting produces the old
/// 4-token / 3-resolving reading and fails here.
#[test]
fn bardrinker_lazy_cell_yields_all_five_shipped_clips_the_original_tokenizer_sees() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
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
/// 30-degree buckets across a level), which is what caught the pre-M4.8 "read the raw cell as
/// degrees" bug and would catch any future collapse to a constant.
///
/// # M6.1: also the `PopulationPlacement::health` corpus gate
///
/// This function additionally carries the health measurement the M6.1 task brief asked to be
/// pinned before any code was written, riding the SAME per-level `GameScene::load` +
/// `scene.population_placements()` sweep above rather than opening a third independent full-corpus
/// load next to this file's own `rendered_population_matches_populate_across_every_shipped_level`
/// (`docs/05-process-speed.md` rule 3: these full sweeps, not the exclusion list, are the real
/// remaining lever on fast-gate time). It checks three things, per placement:
///
/// * a freshly placed body's health snapshot always starts full -- `Health::full`'s own contract
///   (`current == max`), so a future loader change that starts a body partway spent (there is no
///   save/load yet to justify one) is caught corpus-wide, not just on whichever level a
///   hand-written test happens to touch;
/// * `None` only ever means `Section::Traders` or an unresolved `sys_name`, mirroring
///   `PopulationPlacement::sight`'s own doc exactly (same section match, same two tables) --
///   `none_unresolved` must be zero, since every shipped People/Vehicles `sys_name` is expected to
///   resolve against `people.txt`/`tech.txt`;
/// * the exact corpus-wide split, pinned against the 2026-08-05 measurement (`cargo nextest run -p
///   kdgame -E 'binary(logic_population)'`, all shipped levels with a `Scripts/Spawn` table,
///   default `KDR_GAME_DIR`): `checked` (every placed body this loop already counts once, above)
///   is `912`, of which `898` resolve a live HP pool and `14` are `Section::Traders`. Re-derive the
///   same way rather than hand-editing these numbers if a shipped table or map roster ever changes.
///
/// **The census dropped from `943`/`929` to `912`/`898` on 2026-08-08**, when the difficulty rule
/// (`logic::spawn_runtime::difficulty_respawner_adjust`, `sub_50D980`) was wired into
/// `populate_into`: the original scales every spawn record's `quantity` by `game.type` before
/// seating anything, and at the shipped default (`2`, "Сложная") that is `ceil(quantity * 0.8)`.
/// The port used to expand the raw column, i.e. it placed 31 bodies the original never places.
#[test]
fn every_spawned_facing_is_a_clock_hour_the_original_tokenizer_can_emit() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("skip: KDR corpus not mounted");
        return;
    }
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
    // Health accumulators (M6.1) -- `checked` above already counts one per placement here, so it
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
        for placement in scene.population_placements() {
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
    assert_eq!(
        checked, 912,
        "total placed bodies across the shipped corpus"
    );
    assert_eq!(
        health_some, 898,
        "placed bodies that resolve a live HP pool"
    );
    assert_eq!(
        health_none_traders, 14,
        "placed Section::Traders bodies (never have HP)"
    );
}
