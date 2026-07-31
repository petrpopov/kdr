//! Corpus gate for `kdgame::logic::people` — `Logic/people.txt` (166 records) and `Logic/tech.txt`
//! (59 records), typed end to end, plus the cross-reference checks that give the module its
//! value: every `animations`/`skin`/`shot_bone`/`view_bone`/`description` a row names must resolve
//! to a real shipped asset (with a measured, named list of the shipped data's real gaps).
//!
//! All existence/name checks compare **case-insensitively**, matching `tests/model_species.rs`'s
//! own convention and the reasoning behind it: the original runs on a case-insensitive filesystem,
//! and the shipped tree really does mix casing (`.SKIN`/`.skin`, `MechanicBot_lazy_01.SKEL`).

use kdgame::logic::items::DamageType;
use kdgame::logic::people::{PeopleTables, PersonRole, TechKind, TechSize};
use kdgame::logic::tables::load_logic_table;
use kdgame::model::skn2::Skin;
use kdgame::shell::Assets;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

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

// -------------------------------------------------------------------------------------------
// Filesystem helpers shared by the cross-reference checks below. These walk the shipped tree
// directly rather than through `shell::Assets`, matching `tests/model_species.rs` and
// `tests/model_skn2.rs`: `Assets`'s overlay list does not include `kdr_animations` at all (see
// `shell/assets.rs::overlay_roots`), which is where 72 of the 614 shipped `.SKIN` files and part
// of the `species/` corpus actually live.
// -------------------------------------------------------------------------------------------

/// Every `Scripts/species/*.txt` file across both overlays (mirrors `tests/model_species.rs`).
fn species_basenames(root: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for overlay in ["kdr_scripts", "datavz"] {
        let dir = root.join(overlay).join("Scripts/species");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("txt"))
            {
                if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                    names.insert(name.to_lowercase());
                }
            }
        }
    }
    names
}

/// Recursively collects every `.SKIN`-suffixed file (mirrors `tests/model_skn2.rs`'s
/// `find_skin_files`).
fn find_skin_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            find_skin_files(&path, out);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("skin"))
        {
            out.push(path);
        }
    }
}

/// Maps a lower-cased `.SKIN` basename to every shipped path sharing it. 78 basenames collide
/// across the whole tree (measured), but only 3 collide with a name `people.txt` actually
/// references — see [`resolve_skin`].
fn skin_index(root: &Path) -> BTreeMap<String, Vec<PathBuf>> {
    let mut files = Vec::new();
    find_skin_files(root, &mut files);
    let mut index: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for path in files {
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            index.entry(stem.to_lowercase()).or_default().push(path);
        }
    }
    index
}

/// Resolves a `people.txt`/`tech.txt` skin name to one shipped path. When a basename is
/// ambiguous, prefers a path under a `Characters/` directory: `beyker`, `jack` and `stream` are
/// each both a person's own portrait skin (which lives there) AND an unrelated weapon prop
/// sharing the same `sys_name` (which does not) — see `src/logic/people.rs`'s module doc.
fn resolve_skin<'a>(index: &'a BTreeMap<String, Vec<PathBuf>>, name: &str) -> Option<&'a PathBuf> {
    let candidates = index.get(&name.to_lowercase())?;
    if candidates.len() == 1 {
        return candidates.first();
    }
    candidates
        .iter()
        .find(|path| {
            path.to_string_lossy()
                .to_lowercase()
                .contains("/characters/")
        })
        .or_else(|| candidates.first())
}

/// Parses a `.SKIN` file and returns its bone names, or `None` for a magic this reader does not
/// parse geometry for (`SKIN\0`/legacy `"Skin "` — irrelevant here since every skin this gate
/// resolves is a person/tech model, never one of those).
fn bone_names_of(path: &Path) -> Option<BTreeSet<String>> {
    let bytes = std::fs::read(path).ok()?;
    let skin = Skin::parse(&path.to_string_lossy(), &bytes).ok()?;
    Some(skin.bone_names().into_iter().map(str::to_owned).collect())
}

// -------------------------------------------------------------------------------------------
// Gate 1: both tables read to their full, measured shape with no `TableError`.
// -------------------------------------------------------------------------------------------

#[test]
fn people_and_tech_read_to_their_measured_record_counts() {
    let Some(assets) = assets() else { return };
    let tables = PeopleTables::load(&assets).expect("people.txt and tech.txt must type-check");
    // Matches `tests/logic_tables.rs`'s own `SHIPPED_SHAPES` entries for these two tables
    // (`("people", 36, 166)`, `("tech", 46, 59)`) exactly — measured independently here rather
    // than copied, since a task brief describing an earlier build of the data quoted 171/62.
    assert_eq!(tables.people.len(), 166, "people.txt data records");
    assert_eq!(tables.tech.len(), 59, "tech.txt data records");
    assert_eq!(tables.len(), 166 + 59);
    assert!(!tables.is_empty());
}

#[test]
fn people_role_and_tech_size_kind_cover_the_whole_corpus_with_the_measured_spellings() {
    let Some(assets) = assets() else { return };
    let tables = PeopleTables::load(&assets).expect("load");

    let mut roles: BTreeMap<&str, usize> = BTreeMap::new();
    for person in tables.people.values() {
        let key = match person.role {
            PersonRole::Hero => "hero",
            PersonRole::Antihero => "antihero",
            PersonRole::Civilian => "civilian",
            PersonRole::Enemy => "enemy",
            PersonRole::Unknown => "unknown",
        };
        *roles.entry(key).or_default() += 1;
    }
    assert_eq!(roles.get("unknown"), None, "every role must be recognized");
    assert_eq!(roles.values().sum::<usize>(), 166);

    let mut sizes: BTreeMap<&str, usize> = BTreeMap::new();
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for tech in tables.tech.values() {
        let size_key = match tech.size {
            TechSize::Tiny => "tiny",
            TechSize::Small => "small",
            TechSize::Large => "large",
            TechSize::Huge => "huge",
            TechSize::Unknown => "unknown",
        };
        *sizes.entry(size_key).or_default() += 1;
        let kind_key = match tech.kind {
            TechKind::Robot => "robot",
            TechKind::Tech => "tech",
            TechKind::Unknown => "unknown",
        };
        *kinds.entry(kind_key).or_default() += 1;
    }
    assert_eq!(sizes.get("unknown"), None, "every size must be recognized");
    assert_eq!(
        kinds.get("unknown"),
        None,
        "every tech type must be recognized"
    );
    assert_eq!(sizes.values().sum::<usize>(), 59);
    assert_eq!(kinds.values().sum::<usize>(), 59);
}

// -------------------------------------------------------------------------------------------
// Gate 2: `animations` (people.txt only) resolves to a shipped `species/*.txt` file.
// -------------------------------------------------------------------------------------------

#[test]
fn every_people_animations_reference_resolves_to_a_shipped_species_file() {
    let Some(assets) = assets() else { return };
    let root = game_dir().join("Data_unpacked");
    let tables = PeopleTables::load(&assets).expect("load");
    let species = species_basenames(&root);
    assert_eq!(species.len(), 37, "expected 37 shipped species/*.txt files");

    let mut missing: Vec<String> = Vec::new();
    let mut distinct: BTreeSet<&str> = BTreeSet::new();
    for person in tables.people.values() {
        distinct.insert(person.animations.as_str());
        let basename = person
            .animations
            .rsplit('/')
            .next()
            .unwrap_or(&person.animations)
            .to_lowercase();
        if !species.contains(&basename) {
            missing.push(format!(
                "{}: animations({})",
                person.sys_name, person.animations
            ));
        }
    }
    assert_eq!(
        distinct.len(),
        30,
        "distinct species files people.txt names"
    );
    assert!(
        missing.is_empty(),
        "people.txt animations reference(s) with no shipped species file: {missing:?}"
    );
}

// -------------------------------------------------------------------------------------------
// Gate 3: `skin`/`Suit1..4`/`Scuba` (people.txt) and `skin` (tech.txt) resolve to a shipped
// `.SKIN` file — except tech.txt's measured, named gaps.
// -------------------------------------------------------------------------------------------

#[test]
fn every_people_skin_reference_resolves_to_a_shipped_skin_file() {
    let Some(assets) = assets() else { return };
    let root = game_dir().join("Data_unpacked");
    let tables = PeopleTables::load(&assets).expect("load");
    let index = skin_index(&root);

    let mut missing: Vec<String> = Vec::new();
    let mut distinct: BTreeSet<String> = BTreeSet::new();
    for person in tables.people.values() {
        let mut names: Vec<&str> = vec![person.skin.as_str()];
        names.extend(person.suits.iter().map(String::as_str));
        if let Some(scuba) = &person.scuba {
            names.push(scuba.as_str());
        }
        for name in names {
            distinct.insert(name.to_lowercase());
            if resolve_skin(&index, name).is_none() {
                missing.push(format!("{}: skin({name})", person.sys_name));
            }
        }
    }
    assert_eq!(
        distinct.len(),
        186,
        "distinct skin/Suit1..4/Scuba names people.txt references"
    );
    assert!(
        missing.is_empty(),
        "people.txt skin reference(s) with no shipped .SKIN file: {missing:?}"
    );
}

#[test]
fn tech_skin_references_resolve_except_the_measured_shipped_gaps() {
    let Some(assets) = assets() else { return };
    let root = game_dir().join("Data_unpacked");
    let tables = PeopleTables::load(&assets).expect("load");
    let index = skin_index(&root);

    let mut missing: Vec<String> = Vec::new();
    for tech in tables.tech.values() {
        if resolve_skin(&index, &tech.skin).is_none() {
            missing.push(format!("{}: skin({})", tech.sys_name, tech.skin));
        }
    }
    missing.sort();
    // Real shipped data rot, reproduced rather than fixed: 8 distinct skin names tech.txt asks
    // for do not exist under any casing, across 16 of the 59 rows. The asymmetry is exact:
    // `city_bus_01` resolves to the shipped `bus2.SKIN`, but every `city_bus_02*` row asks for
    // `city_bus_2`, which was never shipped.
    assert_eq!(
        missing,
        [
            "car_01: skin(city_car_1)",
            "car_02: skin(city_car_2)",
            "car_03: skin(city_car_3)",
            "car_04: skin(city_car_4)",
            "city_bus_02: skin(city_bus_2)",
            "city_bus_02_2: skin(city_bus_2)",
            "city_bus_02_2a: skin(city_bus_2)",
            "city_bus_02_2b: skin(city_bus_2)",
            "city_bus_02a: skin(city_bus_2)",
            "city_bus_02b: skin(city_bus_2)",
            "gate_1: skin(gate)",
            "gate_2: skin(gate)",
            "gate_3: skin(gate)",
            "spaceship_01: skin(spaceship)",
            "walking_death: skin(walking_death)",
            "walking_death_w: skin(walking_death)",
        ]
    );
}

// -------------------------------------------------------------------------------------------
// Gate 4: `description` resolves to a `str_res.txt` key. Both tables ship it empty/`-`
// everywhere (measured), so this is a corpus-truth assertion as much as a cross-reference check:
// a reader regression that starts inventing non-empty descriptions would show up here.
// -------------------------------------------------------------------------------------------

#[test]
fn no_shipped_people_or_tech_row_actually_authors_a_description() {
    let Some(assets) = assets() else { return };
    let tables = PeopleTables::load(&assets).expect("load");
    let strings: BTreeSet<String> = load_logic_table(&assets, "str_res")
        .expect("str_res")
        .rows()
        .filter_map(|row| row.get("sys_name").map(str::to_owned))
        .collect();

    let mut authored: Vec<String> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for person in tables.people.values() {
        if let Some(key) = &person.description {
            authored.push(format!("people:{}", person.sys_name));
            if !strings.contains(key) {
                missing.push(format!("people:{}: description({key})", person.sys_name));
            }
        }
    }
    for tech in tables.tech.values() {
        if let Some(key) = &tech.description {
            authored.push(format!("tech:{}", tech.sys_name));
            if !strings.contains(key) {
                missing.push(format!("tech:{}: description({key})", tech.sys_name));
            }
        }
    }
    assert!(
        authored.is_empty(),
        "description column is `-`/blank on every shipped people.txt and tech.txt row; a \
         non-empty value here means the `-`/blank convention broke: {authored:?}"
    );
    assert!(missing.is_empty(), "unreachable: nothing was authored");
}

// -------------------------------------------------------------------------------------------
// Gate 5: `shot_bone`/`view_bone` name bones that exist on that character's OWN skin — the
// reason this module cross-references `model::skn2` at all. Measured exceptions are named, not
// swallowed: see `src/logic/people.rs`'s module doc for what each one is.
// -------------------------------------------------------------------------------------------

#[test]
fn shot_and_view_bones_are_found_on_the_characters_own_skin_except_the_measured_exceptions() {
    let Some(assets) = assets() else { return };
    let root = game_dir().join("Data_unpacked");
    let tables = PeopleTables::load(&assets).expect("load");
    let index = skin_index(&root);

    let mut total_refs = 0usize;
    let mut own_skin_failures: Vec<String> = Vec::new();
    for person in &tables.people {
        let (sys_name, info) = person;
        let own_bones = resolve_skin(&index, &info.skin).and_then(|path| bone_names_of(path));
        let mut bones: Vec<&str> = info.shot_bones.iter().map(String::as_str).collect();
        bones.push(info.view_bone.as_str());
        for bone in bones {
            total_refs += 1;
            let found = own_bones.as_ref().is_some_and(|set| set.contains(bone));
            if !found {
                own_skin_failures.push(format!("{sys_name}: {bone} (skin={})", info.skin));
            }
        }
    }
    assert_eq!(
        total_refs, 499,
        "shot_bone + view_bone references across all 166 people.txt rows"
    );
    own_skin_failures.sort();
    // Real per-model naming mismatches, not typos (Gate 6 below confirms every one of these
    // bone names exists SOMEWHERE in the shipped .SKIN corpus): `space_marine.SKIN` names its
    // torso bone `Bip01 Spine3` rather than the `Bip01 Spine2` the row asks for, and
    // `speaker.SKIN` (shared by `speaker` and `roby_soul`, a health-1 loudspeaker prop that
    // never fires) is a 2-bone stub mesh never given the humanoid bones its row still names.
    assert_eq!(
        own_skin_failures,
        [
            "roby_soul: Bip01 Head (skin=speaker)",
            "roby_soul: Bip01 Head (skin=speaker)",
            "roby_soul: Bip01 Spine2 (skin=speaker)",
            "spacemarine: Bip01 Spine2 (skin=space_marine)",
            "speaker: Bip01 Head (skin=speaker)",
            "speaker: Bip01 Head (skin=speaker)",
            "speaker: Bip01 Spine2 (skin=speaker)",
        ]
    );
}

#[test]
fn tech_shot_and_view_bones_are_found_on_their_own_skin_except_the_measured_exceptions() {
    let Some(assets) = assets() else { return };
    let root = game_dir().join("Data_unpacked");
    let tables = PeopleTables::load(&assets).expect("load");
    let index = skin_index(&root);

    let mut total_refs = 0usize;
    let mut own_skin_failures: Vec<String> = Vec::new();
    for (sys_name, info) in &tables.tech {
        let own_bones = resolve_skin(&index, &info.skin).and_then(|path| bone_names_of(path));
        let mut bones: Vec<&str> = info.shot_bones.iter().map(String::as_str).collect();
        if let Some(view_bone) = &info.view_bone {
            bones.push(view_bone.as_str());
        }
        for bone in bones {
            total_refs += 1;
            let found = own_bones.as_ref().is_some_and(|set| set.contains(bone));
            if !found {
                own_skin_failures.push(format!("{sys_name}: {bone} (skin={})", info.skin));
            }
        }
    }
    assert_eq!(
        total_refs, 106,
        "shot_bone + view_bone references across all 59 tech.txt rows"
    );
    // 22 references fail the own-skin check: 17 of them belong to rows whose `skin` itself is
    // one of Gate 3's 8 measured missing names (car_01..04, city_bus_02*, spaceship_01,
    // walking_death/_w — the "own skin" is simply unresolvable), and 5 more belong to rows whose
    // skin DOES exist but genuinely lacks the named bone (`guard_bot`'s `drone_observer.SKIN`
    // has no `Drone_head`; `mini_bus`/`armored_vechicle`/`armored_vechicle_2`'s skins have no
    // `Bone01`). Gate 6 below confirms every one is a real bone name elsewhere in the corpus.
    assert_eq!(own_skin_failures.len(), 22);
}

// -------------------------------------------------------------------------------------------
// Gate 6: the fallback the task asked for — every bone name that failed its OWN skin's check
// (Gates 5 and 5b) is still a real bone somewhere in the whole shipped `.SKIN` corpus, proving
// the reference is a per-model naming mismatch, not a typo invented by this reader.
// -------------------------------------------------------------------------------------------

#[test]
fn every_bone_reference_that_fails_its_own_skin_still_exists_somewhere_in_the_skin_corpus() {
    let Some(assets) = assets() else { return };
    let root = game_dir().join("Data_unpacked");
    let tables = PeopleTables::load(&assets).expect("load");
    let index = skin_index(&root);

    let mut whole_corpus_bones: BTreeSet<String> = BTreeSet::new();
    for paths in index.values() {
        for path in paths {
            if let Some(bones) = bone_names_of(path) {
                whole_corpus_bones.extend(bones);
            }
        }
    }
    assert_eq!(
        whole_corpus_bones.len(),
        570,
        "distinct bone names across the whole shipped .SKIN corpus"
    );

    let mut unresolved_anywhere: Vec<String> = Vec::new();
    for (sys_name, info) in &tables.people {
        let own_bones = resolve_skin(&index, &info.skin).and_then(|path| bone_names_of(path));
        let mut bones: Vec<&str> = info.shot_bones.iter().map(String::as_str).collect();
        bones.push(info.view_bone.as_str());
        for bone in bones {
            let on_own_skin = own_bones.as_ref().is_some_and(|set| set.contains(bone));
            if !on_own_skin && !whole_corpus_bones.contains(bone) {
                unresolved_anywhere.push(format!("people:{sys_name}: {bone}"));
            }
        }
    }
    for (sys_name, info) in &tables.tech {
        let own_bones = resolve_skin(&index, &info.skin).and_then(|path| bone_names_of(path));
        let mut bones: Vec<&str> = info.shot_bones.iter().map(String::as_str).collect();
        if let Some(view_bone) = &info.view_bone {
            bones.push(view_bone.as_str());
        }
        for bone in bones {
            let on_own_skin = own_bones.as_ref().is_some_and(|set| set.contains(bone));
            if !on_own_skin && !whole_corpus_bones.contains(bone) {
                unresolved_anywhere.push(format!("tech:{sys_name}: {bone}"));
            }
        }
    }
    assert!(
        unresolved_anywhere.is_empty(),
        "bone reference(s) that are not on their own skin AND do not exist anywhere in the \
         shipped .SKIN corpus (these WOULD be genuine typos, unlike the measured exceptions in \
         the own-skin gates): {unresolved_anywhere:?}"
    );
}

// -------------------------------------------------------------------------------------------
// A worked example, read by hand from the real table — matches `tests/model_species.rs`'s
// `dwarf_txt_reads_a_few_cells...` convention.
// -------------------------------------------------------------------------------------------

#[test]
fn player_reads_a_few_fields_matching_a_manual_read_of_the_file() {
    let Some(assets) = assets() else { return };
    let tables = PeopleTables::load(&assets).expect("load");
    let player = tables.people.get("player").expect("player row");
    assert_eq!(player.role, PersonRole::Hero);
    assert_eq!(player.description, None, "player's description cell is '-'");
    assert_eq!(player.animations, "scripts/species/armyuser.txt");
    assert_eq!(player.skin, "hacker_base");
    assert_eq!(
        player.suits,
        [
            "hacker_commando",
            "hacker_police",
            "hacker_sapper",
            "hacker_storm"
        ]
    );
    assert_eq!(player.scuba, Some("hacker_space".to_owned()));
    assert_eq!(player.shot_bones, ["Bip01 Spine2", "Bip01 Head"]);
    assert_eq!(player.view_bone, "Bip01 Head");
    assert!(player.cannot_dismiss);

    let guard_drone = tables.tech.get("guard_drone").expect("guard_drone row");
    assert_eq!(guard_drone.basic_damage.damage_type, DamageType::Strike);
    assert_eq!(guard_drone.additional_damage.amount, 0);
}
