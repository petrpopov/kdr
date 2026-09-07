//! M4 phase A: what a body holds, and the `species/*.txt` column that puts it in.
//!
//! Three layers, each of which a different mutation breaks:
//!
//! * the `hold_type` -> column table itself (pure, no corpus);
//! * the shipped corpus — every `weapons.txt`/`grenades.txt`/`equipment.txt` row resolves to a
//!   class and to a prop `.SKIN` that exists AND parses;
//! * end to end — a body holding a rifle on `freezone` actually plays `newarmy.txt`'s **Rifle**
//!   `Stay` clip (`rf_st_stay_01`), not its `Freehands` one (`f_st_stay_01`).
//!
//! These live here rather than in a `#[cfg(test)] mod tests` inside `logic/hold.rs` only because
//! the lib's unit-test target was being edited concurrently while this was written.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use kdgame::level::scene::GameScene;
use kdgame::logic::grid::Grid;
use kdgame::logic::hold;
use kdgame::logic::item_sets::ItemSets;
use kdgame::logic::items::{
    AmmoInfo, ArmorInfo, DamageType, EquipmentInfo, GrenadeInfo, ItemCommon, ItemKind, ItemTables,
    WeaponInfo,
};
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy, PlacedCharacter};
use kdgame::model::pose::Clip;
use kdgame::model::skel::Skel;
use kdgame::model::skin_mesh::{clip_logical_path, SkinMesh};
use kdgame::model::skn2::Skin;
use kdgame::model::species::{Action, Species, Stance, WeaponClass};
use kdgame::shell::Assets;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

/// Same convention as `tests/logic_population.rs`: an explicit `KDR_GAME_DIR` that then cannot be
/// found is a misconfiguration (panic), not "corpus unavailable" (quiet skip).
fn corpus_available(base: &Path) -> bool {
    if base.is_dir() {
        return true;
    }
    assert!(
        std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR was set explicitly to {base:?} but it does not look like a game install"
    );
    false
}

// ---------------------------------------------------------------------------------------------
// 1. The `hold_type` -> species column table (no corpus needed)
// ---------------------------------------------------------------------------------------------

/// Every shipped spelling, paired with the column the original's `_BitScanForward(mask)` lands
/// on. Written out per spelling rather than derived, so that reading the enum's own order
/// (`sub_535B70`: rifle=1, pistol=2, cannon=3, …) instead of the mask's bit number cannot pass.
const HOLD_TYPE_TABLE: [(&str, WeaponClass); 8] = [
    ("freehands", WeaponClass::Freehands),
    ("pistol", WeaponClass::Pistol),
    ("rifle", WeaponClass::Rifle),
    ("autocannon", WeaponClass::Autocannon),
    ("rocket", WeaponClass::Rocket),
    ("special", WeaponClass::Special),
    ("grenade", WeaponClass::Grenade),
    ("cannon", WeaponClass::Cannon),
];

#[test]
fn hold_type_selects_the_bit_number_column_not_the_enum_value() {
    for (spelling, expected) in HOLD_TYPE_TABLE {
        assert_eq!(
            WeaponClass::from_hold_type(spelling),
            Some(expected),
            "hold_type {spelling:?}"
        );
    }
    // The two entries the mask deliberately reorders relative to `sub_535B70`'s enum: `rifle` is
    // enum 1 but column 2, and `cannon` is enum 3 but the LAST column.
    assert_eq!(
        WeaponClass::from_hold_type("rifle"),
        Some(WeaponClass::ALL[2])
    );
    assert_eq!(
        WeaponClass::from_hold_type("cannon"),
        Some(WeaponClass::ALL[7])
    );
    // And the bit number IS the index into the shipped column order.
    for (index, (spelling, _)) in HOLD_TYPE_TABLE.iter().enumerate() {
        let mask = 1u8 << index;
        assert_eq!(
            WeaponClass::from_hold_type(spelling),
            WeaponClass::ALL
                .get(mask.trailing_zeros() as usize)
                .copied()
        );
    }
}

#[test]
fn none_blank_and_garbage_leave_the_class_unchanged() {
    // `sub_547A50`'s switch has no `case 0`, so `sub_449850` is never called and the holder keeps
    // whatever class it already had -- which is NOT the same as "Freehands".
    for spelling in [
        "none", "", "   ", "-", "bazooka", "rifles", "0x04", "Cannon ",
    ] {
        let resolved = WeaponClass::from_hold_type(spelling);
        if spelling.trim().eq_ignore_ascii_case("cannon") {
            assert_eq!(resolved, Some(WeaponClass::Cannon));
        } else {
            assert_eq!(
                resolved, None,
                "hold_type {spelling:?} must select no column"
            );
        }
    }
}

#[test]
fn hold_type_matching_ignores_case_and_surrounding_space() {
    assert_eq!(
        WeaponClass::from_hold_type(" Rifle "),
        Some(WeaponClass::Rifle)
    );
    assert_eq!(
        WeaponClass::from_hold_type("AUTOCANNON"),
        Some(WeaponClass::Autocannon)
    );
}

// ---------------------------------------------------------------------------------------------
// 2. Resolution over synthetic tables (no corpus needed)
// ---------------------------------------------------------------------------------------------

fn common(sys_name: &str) -> ItemCommon {
    ItemCommon {
        sys_name: sys_name.to_owned(),
        name: String::new(),
        basic_cost: 0,
        // The trap `hold_model` exists to avoid: the inventory icon is already prefixed.
        item_model: format!("weapons/{sys_name}"),
        item_shader: String::new(),
        item_width: 0,
        item_height: 0,
        description: String::new(),
    }
}

fn weapon(sys_name: &str, hold_type: &str, hold_model: &str) -> WeaponInfo {
    WeaponInfo {
        common: common(sys_name),
        weight: 0.0,
        min_rank: 0,
        hold_type: hold_type.to_owned(),
        strength: 0,
        wisdom: 0,
        caliber: 0.0,
        qty_in_aim_shot: 0,
        qty_in_auto_shot: 0,
        mp_to_shot: 0,
        mp_to_reload: 0,
        basic_damage: 0,
        additional_damage: 0,
        basic_damage_type: DamageType::None,
        additional_damage_type: DamageType::None,
        range: 0,
        basic_quality: 0,
        basic_accuracy_percent: 0,
        shot_sound: String::new(),
        autoshot_sound: String::new(),
        ammo_load_sound: String::new(),
        hold_model: hold_model.to_owned(),
        flash_effect_name: String::new(),
        barrel: None,
        shell: None,
        max_scatter: 0,
    }
}

fn tables_with_weapons(rows: &[(&str, &str, &str)]) -> ItemTables {
    let mut tables = ItemTables::default();
    for (sys_name, hold_type, hold_model) in rows {
        tables.weapons.insert(
            (*sys_name).to_owned(),
            weapon(sys_name, hold_type, hold_model),
        );
    }
    tables
}

fn body_holding(item: Option<&str>) -> PlacedCharacter {
    PlacedCharacter {
        person: "someone".to_owned(),
        section: Section::People,
        hex: 0,
        position: [0.0; 3],
        facing_degrees: 0.0,
        team: String::new(),
        label: String::new(),
        zone: String::new(),
        record: 1,
        items: vec![
            (
                "hands",
                item.map(|name| vec![name.to_owned()]).unwrap_or_default(),
            ),
            ("implants", Vec::new()),
        ],
    }
}

#[test]
fn a_weapon_resolves_to_its_hold_model_skin_not_its_inventory_icon() {
    let tables = tables_with_weapons(&[("maca", "rifle", "maca")]);
    let held = hold::resolve(&tables, "maca").expect("weapon resolves");
    assert_eq!(held.class, Some(WeaponClass::Rifle));
    assert_eq!(held.hold_model, "maca");
    assert_eq!(
        held.skin_logical.as_deref(),
        Some("animations/skins/items/weapons/maca.skin")
    );
    // Building the path from `item_model` (`weapons/maca`) would double the `weapons/` component.
    assert_ne!(
        held.skin_logical.as_deref(),
        Some("animations/skins/items/weapons/weapons/maca.skin")
    );
}

#[test]
fn a_body_with_a_rifle_stands_in_the_rifle_column_and_empty_hands_in_freehands() {
    let tables = tables_with_weapons(&[("maca", "rifle", "maca")]);
    let sets = ItemSets::default();
    assert_eq!(
        hold::weapon_class_of(&sets, &tables, &body_holding(Some("maca"))),
        WeaponClass::Rifle
    );
    assert_eq!(
        hold::weapon_class_of(&sets, &tables, &body_holding(None)),
        WeaponClass::Freehands
    );
    // `hustav44` is one of the two shipped authoring slips no item table carries.
    assert_eq!(
        hold::weapon_class_of(&sets, &tables, &body_holding(Some("hustav44"))),
        WeaponClass::Freehands
    );
    assert!(hold::held_item(&sets, &tables, &body_holding(Some("hustav44"))).is_none());
}

#[test]
fn a_weapon_whose_hold_type_is_none_leaves_the_class_alone_but_still_has_a_prop() {
    let tables = tables_with_weapons(&[("oddity", "none", "oddity")]);
    let held = hold::resolve(&tables, "oddity").expect("weapon resolves");
    assert_eq!(held.class, None, "class unchanged, not Freehands");
    // `hold_model` and `hold_type` are independent columns: the prop still resolves.
    assert_eq!(
        held.skin_logical.as_deref(),
        Some("animations/skins/items/weapons/oddity.skin")
    );
    // A freshly created body has no earlier class to keep, so the caller's own default applies.
    assert_eq!(
        hold::weapon_class_of(&ItemSets::default(), &tables, &body_holding(Some("oddity"))),
        WeaponClass::Freehands
    );
}

#[test]
fn non_weapon_tables_use_their_own_prefix_and_their_own_rule() {
    let mut tables = ItemTables::default();
    tables.grenades.insert(
        "handy".to_owned(),
        GrenadeInfo {
            common: common("handy"),
            weight: 0.0,
            min_rank: 0,
            strength: 0,
            wisdom: 0,
            mp_to_activate: 0,
            range: 0,
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: DamageType::None,
            additional_damage_type: DamageType::None,
            hold_model: "shells_new/grenade".to_owned(),
            trace_effect: String::new(),
            hit_effect: String::new(),
        },
    );
    tables.equipment.insert(
        "medikit".to_owned(),
        EquipmentInfo {
            common: common("medikit"),
            weight: 0.0,
            min_rank: 0,
            equipment_type: "medic".to_owned(),
            hold_type: "freehands".to_owned(),
            wisdom: None,
            status: String::new(),
            mp_to_activate: None,
            basic_effect: None,
            charge: None,
            range: None,
            basic_effect_type: String::new(),
            hold_model: "equipment/standart_medikit".to_owned(),
            effects_visuals: String::new(),
        },
    );

    // `sub_548020`'s item-kind branch: a grenade is `Grenade` whatever else it says.
    let grenade = hold::resolve(&tables, "handy").expect("grenade resolves");
    assert_eq!(grenade.class, Some(WeaponClass::Grenade));
    assert_eq!(
        grenade.skin_logical.as_deref(),
        Some("animations/skins/items/shells_new/grenade.skin"),
        "a non-weapon prop does NOT go under weapons/"
    );

    let equipment = hold::resolve(&tables, "medikit").expect("equipment resolves");
    assert_eq!(equipment.class, Some(WeaponClass::Freehands));
    assert_eq!(
        equipment.skin_logical.as_deref(),
        Some("animations/skins/items/equipment/standart_medikit.skin")
    );
}

#[test]
fn worn_and_loose_items_hold_nothing_and_change_no_class() {
    let mut tables = ItemTables::default();
    tables.armors.insert(
        "vest".to_owned(),
        ArmorInfo {
            common: common("vest"),
            weight: 0.0,
            min_rank: 0,
            armor_type: "strike".to_owned(),
            strength: 0,
            slots: 0,
            body: 1.0,
            legs: 1.0,
            hands: 1.0,
            head: 1.0,
            rear_amplify: 1.0,
            mp_to_activate: 0,
            suit: "norm".to_owned(),
        },
    );
    tables.ammunition.insert(
        "round".to_owned(),
        AmmoInfo {
            common: common("round"),
            caliber: 0.0,
            shells_effect: String::new(),
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: DamageType::None,
            additional_damage_type: DamageType::None,
            range: 0,
            falloff_level: 0,
            damage_falloff: 0,
            basic_quality: 0,
            damage_radius: 0.0,
            trace_effect: String::new(),
            hit_effect: String::new(),
        },
    );
    for name in ["vest", "round"] {
        let held = hold::resolve(&tables, name).expect("record exists");
        assert_eq!(held.class, None, "{name} must not select a column");
        assert_eq!(held.skin_logical, None, "{name} has no hold_model column");
    }
}

// ---------------------------------------------------------------------------------------------
// 3. The shipped corpus
// ---------------------------------------------------------------------------------------------

/// Rows whose prop `.SKIN` is known-missing or known-unreadable in the shipped data. Empty, and
/// deliberately so: the corpus gate below asserts it stays empty rather than quietly growing, so
/// a future data drop that loses a prop is reported instead of absorbed. Any entry added here
/// must also be written up in `docs/bugs/2026-07-31-shipped-data-rot.md`.
const KNOWN_PROP_SKIN_ROT: [&str; 0] = [];

#[test]
fn every_shipped_item_row_resolves_to_a_class_and_a_prop_skin_that_ships() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    let assets = Assets::new(base);
    let tables = ItemTables::load(&assets).expect("Scripts/Logic item tables");

    // The measured spread of `weapons.txt`'s `hold_type` column (49 rows) -- if a data drop ever
    // changes it, this test says so instead of silently re-histogramming.
    let mut classes: Vec<(WeaponClass, usize)> = Vec::new();
    let mut checked = 0usize;
    let mut rot: Vec<String> = Vec::new();

    let mut check = |sys_name: &str, kind: ItemKind, expect_class: bool| {
        // The kind is given, not guessed: `fiery_grenade` is in `ammunition.txt` AND
        // `grenades.txt`, and `ItemTables::kind_of` reports the ammo row (`hold::resolve`'s doc).
        let held = hold::resolve_as(&tables, sys_name, kind)
            .unwrap_or_else(|| panic!("{sys_name} must resolve in its own table"));
        if expect_class {
            let class = held
                .class
                .unwrap_or_else(|| panic!("{sys_name}: hold_type selected no column"));
            match classes.iter_mut().find(|(existing, _)| *existing == class) {
                Some((_, count)) => *count += 1,
                None => classes.push((class, 1)),
            }
        }
        if let Some(logical) = &held.skin_logical {
            checked += 1;
            if assets.asset_bytes(logical).is_err() {
                rot.push(format!("{sys_name}: {logical}"));
            }
        }
    };

    {
        for sys_name in tables.weapons.keys() {
            check(sys_name, ItemKind::Weapon, true);
        }
        for sys_name in tables.grenades.keys() {
            check(sys_name, ItemKind::Grenade, true);
        }
        // `equipment.txt` legitimately spells `none`/`-` on 42 of its 50 rows, so no class is
        // required there -- but every row's prop still has to exist.
        for sys_name in tables.equipment.keys() {
            check(sys_name, ItemKind::Equipment, false);
        }
    }

    assert_eq!(
        tables.weapons.len(),
        49,
        "weapons.txt row count changed; re-measure the histogram below"
    );
    assert_eq!(
        checked,
        49 + 9 + 50,
        "every weapons/grenades/equipment row should carry a hold_model"
    );
    classes.sort();
    println!("shipped hold_type histogram (weapons + grenades): {classes:?}");
    assert_eq!(
        rot.len(),
        KNOWN_PROP_SKIN_ROT.len(),
        "prop .SKIN files that do not ship: {rot:?}"
    );
}

#[test]
fn a_name_that_lives_in_two_tables_resolves_in_the_one_the_script_named() {
    // `fiery_grenade` ships in BOTH `ammunition.txt` and `grenades.txt` (`ItemTables::kind_of`'s
    // own doc). Guessing picks the ammo row, which has no `hold_model` and no `hold_type` at all;
    // the grenade row has both.
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    let assets = Assets::new(base);
    let tables = ItemTables::load(&assets).expect("Scripts/Logic item tables");
    assert!(tables.ammunition.contains_key("fiery_grenade"));
    assert!(tables.grenades.contains_key("fiery_grenade"));

    let guessed = hold::resolve(&tables, "fiery_grenade").expect("resolves somewhere");
    assert_eq!(guessed.kind, ItemKind::Ammo);
    assert_eq!(guessed.class, None);
    assert_eq!(guessed.skin_logical, None);

    let told = hold::resolve_as(&tables, "fiery_grenade", ItemKind::Grenade)
        .expect("resolves as a grenade");
    assert_eq!(told.class, Some(WeaponClass::Grenade));
    let logical = told.skin_logical.expect("grenade has a hold_model");
    assert!(assets.asset_bytes(&logical).is_ok(), "{logical} must ship");
}

#[test]
fn every_shipped_prop_skin_parses_into_a_mesh() {
    // Phase B draws these; if a shipped prop `.SKIN` does not survive `Skin::parse` +
    // `SkinMesh::build`, that is a phase-A finding, not a surprise for the renderer.
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    let assets = Assets::new(base);
    let tables = ItemTables::load(&assets).expect("Scripts/Logic item tables");
    let mut built = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for sys_name in tables.weapons.keys() {
        let held = hold::resolve(&tables, sys_name).expect("weapon resolves");
        let logical = held.skin_logical.expect("weapon has a hold_model");
        let bytes = assets
            .asset_bytes(&logical)
            .unwrap_or_else(|error| panic!("{logical}: {error}"));
        match Skin::parse(&logical, &bytes).and_then(|skin| {
            SkinMesh::build(&skin).map_err(|error| panic!("{logical}: mesh: {error}"))
        }) {
            Ok(mesh) => {
                assert!(!mesh.pieces().is_empty(), "{logical}: no pieces");
                built += 1;
            }
            Err(error) => failures.push(format!("{logical}: {error}")),
        }
    }
    println!(
        "{built} weapon prop meshes built, {} failed",
        failures.len()
    );
    assert!(
        failures.is_empty(),
        "prop .SKIN files that do not parse: {failures:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// 4. End to end: the class actually reaches clip selection
// ---------------------------------------------------------------------------------------------

/// `freezone` places `lor` (`people.txt`: `scripts/species/newarmy.txt`) holding
/// `brooklin_normal`, whose `weapon (brooklin, …)` row spells `hold_type = rifle` — and the row's
/// phase (`0.1.2.3`) is seated by an ordinary level load, so the column choice is observable in
/// the loaded scene.
///
/// ⚠️ **Перезаякорено (KDR-129), диагноз прежней привязки стал точным.** Раньше уровень был
/// `h_house`: там все стрелки (`specops_*` с `k16/mg32`) стоят в строках с ПУСТОЙ фазой — их
/// сажает только скрипт (`load_population`'s own doc), и при загрузке уровня rifle-тело не
/// садилось вовсе, так что тест не мог позеленеть ни при каком правильном классе. `lor` —
/// ряд с непустой фазой: тело, чья колонка выбирается тем самым путём, который грузится.
const RIFLE_LEVEL: &str = "freezone";
const RIFLE_SPECIES: &str = "scripts/species/newarmy.txt";

fn load_clips(assets: &Assets, references: &[String]) -> Vec<Clip> {
    references
        .iter()
        .map(|reference| {
            let logical = clip_logical_path(reference);
            let bytes = assets
                .asset_bytes(&logical)
                .unwrap_or_else(|error| panic!("{logical}: {error}"));
            Clip::from_skel(Skel::parse(&logical, &bytes).expect("clip parses"))
        })
        .collect()
}

#[test]
fn a_rifle_body_plays_the_rifle_column_clip_not_the_freehands_one() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    let assets = Rc::new(Assets::new(base));

    // Data preconditions, asserted rather than assumed -- if a data drop makes the two columns
    // identical this test would silently stop proving anything.
    let species_bytes = assets
        .asset_bytes(RIFLE_SPECIES)
        .expect("newarmy.txt species file");
    let species = Species::parse(RIFLE_SPECIES, &species_bytes).expect("species parses");
    let freehands_refs = species.clips(Stance::SimpleStand, WeaponClass::Freehands, Action::Stay);
    let rifle_refs = species.clips(Stance::SimpleStand, WeaponClass::Rifle, Action::Stay);
    assert!(!rifle_refs.is_empty() && !freehands_refs.is_empty());
    assert_ne!(
        rifle_refs, freehands_refs,
        "newarmy.txt's Rifle and Freehands Stay cells must differ or this proves nothing"
    );

    // ... and the level really does place rifle-carrying bodies.
    let people = PeopleTables::load(&assets).expect("people.txt");
    let tables = ItemTables::load(&assets).expect("item tables");
    let sets = ItemSets::load(&assets).expect("item_sets.txt");
    let grid_bytes = assets.grid_bytes(RIFLE_LEVEL).expect("grid");
    let grid = Grid::parse(RIFLE_LEVEL, &grid_bytes).expect("grid parses");
    let table = load_spawn_table(&assets, RIFLE_LEVEL).expect("spawn table");
    let mut rng = Lehmer::new(1);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let initial = populate_into(&table, &grid, &people, -1, &mut rng, &mut occupied);
    let phase = populate_into(&table, &grid, &people, 0, &mut rng, &mut occupied);
    // The set `freezone` actually spawns, resolved end to end: set name ->
    // `weapon (brooklin, standart_shot, 5)` -> `hold_type = rifle` -> column 2. Anchors the column
    // to a REAL shipped row, so a mapping that merely shifts every class by one (e.g. reading the
    // enum order) cannot slip through by landing some other weapon in the Rifle column.
    let brooklin = hold::resolve_hands(&sets, &tables, "brooklin_normal").expect("resolves");
    assert_eq!(brooklin.class, Some(WeaponClass::Rifle));
    assert_eq!(brooklin.hold_model, "Brooklin");
    let riflemen = initial
        .placed
        .iter()
        .chain(phase.placed.iter())
        .filter(|body| body.section == Section::People)
        .filter(|body| hold::weapon_class_of(&sets, &tables, body) == WeaponClass::Rifle)
        .count();
    assert!(
        riflemen > 0,
        "{RIFLE_LEVEL} must place at least one rifle-carrying body"
    );

    // The claim: the loaded scene contains a body whose idle pool IS the Rifle column's.
    let scene = GameScene::load(Rc::clone(&assets), RIFLE_LEVEL).expect("h_house loads");
    let rifle_pool = load_clips(&assets, rifle_refs);
    let freehands_pool = load_clips(&assets, freehands_refs);
    let pools: BTreeSet<Vec<String>> = scene
        .prepared()
        .characters
        .iter()
        .map(|character| {
            character
                .clip_pool
                .iter()
                .map(|clip| format!("{:?}", clip.bone_names().collect::<Vec<_>>()))
                .collect()
        })
        .collect();
    // Compare by value, not by identity: `Clip` is `PartialEq`, so an independently loaded clip
    // equals the one the scene resolved.
    let plays_rifle = scene.prepared().characters.iter().any(|character| {
        character.clip_pool.len() == rifle_pool.len()
            && character
                .clip_pool
                .iter()
                .zip(&rifle_pool)
                .all(|(loaded, expected)| loaded.as_ref() == expected)
    });
    assert!(
        plays_rifle,
        "no body on {RIFLE_LEVEL} plays newarmy.txt's Rifle Stay pool ({rifle_refs:?}); \
         distinct pools present: {}",
        pools.len()
    );
    // And `Freehands` has NOT simply been replaced everywhere: the level also places empty-handed
    // bodies, which must still use the Freehands column.
    let plays_freehands = scene.prepared().characters.iter().any(|character| {
        character.clip_pool.len() == freehands_pool.len()
            && character
                .clip_pool
                .iter()
                .zip(&freehands_pool)
                .all(|(loaded, expected)| loaded.as_ref() == expected)
    });
    assert!(
        plays_freehands,
        "no body on {RIFLE_LEVEL} plays newarmy.txt's Freehands Stay pool -- empty-handed bodies \
         must still resolve to column 0"
    );
}
