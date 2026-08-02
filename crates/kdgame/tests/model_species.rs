//! Corpus gate for `kdgame::model::species` — every shipped `Scripts/species/*.txt` file across
//! both overlays (`kdr_scripts`, `datavz`), parsed exactly (see the module doc for why the corpus
//! is three different shapes), with every animation-clip reference cross-checked against the
//! shipped `.SKEL` corpus.
//!
//! Numbers below are measured, not copied from the module doc: a Python byte-follower mirroring
//! this exact algorithm (tokenizer, stance-block detection, cell splitting, `.SKEL` basename
//! matching) was run over the real corpus before this reader was written, to know what to expect.

use kdgame::logic::table::Table;
use kdgame::model::species::{Action, Species, Stance, VehicleAnim, WeaponClass};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

/// Every `Scripts/species/*.txt` file across both overlays, sorted. Both overlay `species/`
/// directories are flat (measured: neither has a subdirectory), so this does not recurse.
fn species_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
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
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// Recursively collects every `.SKEL`-suffixed file (case-insensitive: the shipped tree mixes
/// `.SKEL` and `.skel`, measured 2410 vs 51) under `root`. Mirrors `model_skn2.rs`'s
/// `find_skin_files` exactly — same reasoning (614/2461 files, no `WalkDir` dependency needed).
fn find_skel_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            find_skel_files(&path, out);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("skel"))
        {
            out.push(path);
        }
    }
}

/// A clip reference's basename: the task's own framing ("В именах клипов встречается слэш ... это
/// путь, а не имя") — `dwarf/rl_st_lazy_01` on disk really is `.../characters/dwarf/rl_st_lazy_01.SKEL`
/// (measured: that exact subdirectory exists under `datavz/Animations/Anims/characters/dwarf/`),
/// so the meaningful "name" for an existence check is the text after the last `/`, exactly like
/// `Path::file_stem` on the resolved file.
fn basename_of(clip: &str) -> &str {
    clip.rsplit('/').next().unwrap_or(clip)
}

/// One shipped `species/*.txt` file, parsed as whichever of the three corpus shapes it is (see
/// the module doc for `kdgame::model::species`).
enum ParsedFile {
    /// `sounds.txt` — a character × sound-category grid, not animation clips.
    Sounds(Table),
    /// `vehicle.txt` / `small_rat.txt` — flat action → clip-list, one row per vehicle.
    Vehicle(Vec<VehicleAnim>),
    /// One of the 34 bipedal files — the actual stance × class × action matrix.
    Species(Species),
}

fn parse_species_file(path: &Path) -> ParsedFile {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned();
    let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    match file_name {
        "sounds.txt" => ParsedFile::Sounds(
            Table::parse(&name, &bytes)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display())),
        ),
        "vehicle.txt" | "small_rat.txt" => {
            let table = Table::parse(&name, &bytes)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            ParsedFile::Vehicle(VehicleAnim::from_table(&table))
        }
        _ => ParsedFile::Species(
            Species::parse(&name, &bytes)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display())),
        ),
    }
}

/// Gate 1 and 4: all 37 files parse without a single unparsed record or dropped cell, and the
/// corpus is measured exactly — species covered, vehicle rows, total cells scanned, `-` cells,
/// clip references (with and without duplicates).
#[test]
fn all_37_species_files_parse_with_measured_coverage() {
    let root = game_dir().join("Data_unpacked");
    if !root.is_dir() {
        eprintln!("skip: KDR species corpus unavailable ({})", root.display());
        return;
    }
    let files = species_files(&root);
    assert_eq!(files.len(), 37, "expected 37 shipped species/*.txt files");

    let mut species_count = 0usize;
    let mut vehicle_row_count = 0usize;
    let mut sound_scheme_seen = false;
    let mut total_cells = 0usize;
    let mut dash_cells = 0usize;
    let mut references: Vec<String> = Vec::new();

    for path in &files {
        match parse_species_file(path) {
            ParsedFile::Sounds(table) => {
                // A wholly different domain (audio, not animation clips) — see the module doc.
                // Parsing it here still proves it is one of the 37 files this gate covers.
                assert_eq!(table.columns().len(), 114, "sounds.txt column count");
                assert_eq!(table.len(), 30, "sounds.txt data row count");
                sound_scheme_seen = true;
            }
            ParsedFile::Vehicle(vehicles) => {
                vehicle_row_count += vehicles.len();
                for vehicle in &vehicles {
                    for clips in [
                        &vehicle.lazy,
                        &vehicle.stay,
                        &vehicle.hurt,
                        &vehicle.walk,
                        &vehicle.turn,
                        &vehicle.shoot,
                        &vehicle.shoot_recoil,
                    ] {
                        total_cells += 1;
                        if clips.is_empty() {
                            dash_cells += 1;
                        }
                    }
                    references.extend(vehicle.clip_references().map(str::to_owned));
                }
            }
            ParsedFile::Species(species) => {
                species_count += 1;
                for stance in Stance::ALL {
                    for class in WeaponClass::ALL {
                        for action in Action::ALL {
                            total_cells += 1;
                            if species.clips(stance, class, action).is_empty() {
                                dash_cells += 1;
                            }
                        }
                    }
                }
                total_cells += 2; // special_clip + fear_clip
                if species.special_clip().is_empty() {
                    dash_cells += 1;
                }
                if species.fear_clip().is_empty() {
                    dash_cells += 1;
                }
                references.extend(species.clip_references().map(str::to_owned));
            }
        }
    }

    assert!(sound_scheme_seen, "sounds.txt must be among the 37 files");
    assert_eq!(species_count, 34, "bipedal species/*.txt files");
    assert_eq!(
        vehicle_row_count, 56,
        "vehicle/robot rows across vehicle.txt (55) + small_rat.txt (1)"
    );
    assert_eq!(
        total_cells, 16_780,
        "34 files * (4 stances * 8 classes * 15 actions + special + fear) + 56 vehicle rows * 7 actions"
    );
    assert_eq!(
        dash_cells, 8_657,
        "cells reading '-' (no animation) or blank"
    );
    // 14_803, not the 14_799 this gate carried until the M4 review: the reader now cuts a cell on
    // all five bytes the original's own tokenizers cut on (`", .;\t"`), which turns
    // `bardrinker.txt`'s four `drinker_lazy_03.drinker_lazy_04` cells into five references each
    // instead of four -- `+4` references, `+1` unique string (`drinker_lazy_03.drinker_lazy_04`
    // disappears, `drinker_lazy_03`/`drinker_lazy_04` appear). See
    // `docs/bugs/2026-07-31-shipped-data-rot.md` §11 (retracted).
    assert_eq!(
        references.len(),
        14_803,
        "non-dash clip references, duplicates included (a cell may list up to 8 variants)"
    );

    let unique: BTreeSet<&str> = references.iter().map(String::as_str).collect();
    assert_eq!(unique.len(), 1_833, "unique clip strings referenced");
    let unique_basenames: BTreeSet<&str> = unique.iter().copied().map(basename_of).collect();
    assert_eq!(
        unique_basenames.len(),
        1_632,
        "unique clip basenames referenced"
    );
}

/// Gate 2: every clip name a species/vehicle file references exists among the shipped `.SKEL`
/// files, EXCEPT a measured, named set of 28 broken references — real gaps in the shipped data
/// (see `docs/bugs/2026-07-31-shipped-data-rot.md`), not a bug in this reader. `sounds.txt` is
/// excluded: its cells name sounds, not animation clips (see the module doc).
#[test]
fn every_referenced_clip_exists_among_shipped_skel_files_except_the_measured_broken_ones() {
    let root = game_dir().join("Data_unpacked");
    if !root.is_dir() {
        eprintln!("skip: KDR species corpus unavailable ({})", root.display());
        return;
    }

    let mut skel_files = Vec::new();
    find_skel_files(&root, &mut skel_files);
    assert_eq!(skel_files.len(), 2_461, "expected 2461 shipped .SKEL files");
    // Lower-cased, because the original runs on a case-insensitive filesystem and this port's own
    // asset layer already matches that: `shell::assets::normalize_logical` lower-cases every index
    // key AND every lookup. Four references only look broken under a literal compare -- the files
    // ship as `giant_rf_sT_shoot.SKEL` and `MechanicBot_lazy_0{1,2,3}.SKEL`, stray capitals in the
    // filenames that Windows resolves and a case-sensitive gate would report as missing clips the
    // game plainly plays. 2058 basenames collapse to 2054 this way.
    let skel_basenames: BTreeSet<String> = skel_files
        .iter()
        .filter_map(|path| path.file_stem().and_then(|stem| stem.to_str()))
        .map(str::to_lowercase)
        .collect();
    assert_eq!(
        skel_basenames.len(),
        2_054,
        "unique .SKEL basenames, compared the way the game's filesystem compares them"
    );

    let mut missing: BTreeSet<String> = BTreeSet::new();
    for path in species_files(&root) {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if file_name == "sounds.txt" {
            continue;
        }
        let references: Vec<String> = match parse_species_file(&path) {
            ParsedFile::Sounds(_) => unreachable!("sounds.txt is skipped above"),
            ParsedFile::Vehicle(vehicles) => vehicles
                .iter()
                .flat_map(|vehicle| {
                    vehicle
                        .clip_references()
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                })
                .collect(),
            ParsedFile::Species(species) => species.clip_references().map(str::to_owned).collect(),
        };
        for clip in references {
            let basename = basename_of(&clip).to_lowercase();
            if !skel_basenames.contains(&basename) {
                missing.insert(basename);
            }
        }
    }

    let missing: Vec<String> = missing.into_iter().collect();
    // Shipped data rot, reproduced rather than fixed (`docs/bugs/2026-07-31-shipped-data-rot.md`):
    // 23 clip names no `.SKEL` file backs under any casing, so the original cannot play them
    // either. The number is asserted by name so a reader regression shows up as a longer list
    // rather than as a plausible-looking one.
    //
    // 23, not the 24 this list carried until the M4 review: `drinker_lazy_03.drinker_lazy_04` was
    // never a shipped-data gap at all. The `.` is one of the five bytes the original's own cell
    // tokenizers cut on, so it names two real, shipped clips; only the port's comma-only split
    // fused them. Registry §11 is retracted accordingly.
    assert_eq!(
        missing,
        [
            "avderbot_hurt_01",
            "avderbot_hurt_02",
            "avderbot_hurt_03",
            "bigrat_ist_death01",
            "bigrat_p_sit_crash",
            "bigrat_r_sit_crash",
            "bigrat_r_sit_death01",
            "bigrat_r_sit_death02",
            "bigrat_r_st_death01",
            "bigrat_r_st_death02",
            "bigrat_rl_sit_crash",
            "bigrat_rl_sit_death01",
            "bigrat_rl_st_death01",
            "bigrat_sit_crash",
            "d_ac_st_hurt_03",
            "home_cyber_attack_recoil",
            "prost_smoke",
            "si_run_f",
            "si_walk_f",
            "w_st_hurt_f_01",
            "w_st_hurt_f_02",
            "w_st_hurt_f_03",
            "w_st_hurt_f_04",
        ]
    );
}

/// A worked cross-check, read straight from `dwarf.txt` by hand: `Lazy`/`Freehands` lists 6
/// variants, and the first is `dwarf_f_st_lazy_01`; `Lazy`/`Rocket` uses the path-shaped
/// `dwarf/rl_st_lazy_01` form (see the module doc on why that is a path, not a bare name).
#[test]
fn dwarf_txt_reads_a_few_cells_matching_a_manual_read_of_the_file() {
    let root = game_dir().join("Data_unpacked");
    let path = root.join("kdr_scripts/Scripts/species/dwarf.txt");
    if !path.is_file() {
        eprintln!("skip: dwarf.txt unavailable ({})", path.display());
        return;
    }
    let bytes = std::fs::read(&path).expect("read dwarf.txt");
    let dwarf = Species::parse("dwarf", &bytes).expect("parse dwarf.txt");

    assert_eq!(dwarf.description(), "Animations for dwarf.");
    assert_eq!(
        dwarf.clips(Stance::SimpleStand, WeaponClass::Freehands, Action::Lazy),
        [
            "dwarf_f_st_lazy_01",
            "dwarf_f_st_lazy_02",
            "dwarf_fp_st_lazy_01",
            "dwarf_fp_st_lazy_02",
            "dwarf_fp_st_lazy_03",
            "dwarf_fp_st_lazy_04",
        ]
    );
    assert_eq!(
        dwarf.clips(Stance::SimpleStand, WeaponClass::Rocket, Action::Lazy),
        [
            "dwarf/rl_st_lazy_01",
            "dwarf/rl_st_lazy_02",
            "dwarf/rl_st_lazy_03"
        ]
    );
    assert_eq!(
        dwarf.clips(Stance::SimpleStand, WeaponClass::Grenade, Action::Lazy),
        ["dwarf_f_st_lazy_01", "dwarf_f_st_lazy_02"]
    );
    assert!(dwarf
        .clips(Stance::SimpleStand, WeaponClass::Cannon, Action::Lazy)
        .is_empty());
    assert_eq!(dwarf.fear_clip(), ["dwarf_fear"]);
    assert!(
        dwarf.special_clip().is_empty(),
        "dwarf's Special: cell reads '-'"
    );
}
