//! Headless real-data gate for `logic::unit_inv` / `logic::movepoints`: the shipped
//! `Scripts/pol/unit_inv.txt` and the movement-point arithmetic built on it. Mirrors
//! `logic_tables.rs`'s own style (same env override, same silent skip when the data volume is
//! unavailable).

use kdgame::logic::movepoints::{self, Gait, Stance};
use kdgame::logic::people::PeopleTables;
use kdgame::logic::unit_inv;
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

/// The file's OTHER 28 rows (accuracy/grenade/stat-cap constants, out of this milestone's scope) --
/// pinned by name and count so a future session growing `UnitInv` sees exactly what shrinks out of
/// this list, and a future data change to the file is visible here rather than silently absorbed.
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
            "accuracy_distance_factor",
            "accuracy_common_factor",
            "accuracy_unit_factor",
            "accuracy_ammo_factor",
            "accuracy_distance_power",
            "accuracy_weapon_value",
            "accuracy_weapon_factor",
            "accuracy_sit_factor",
            "snapshot_accuracy_factor",
            "autoshot_accuracy_factor",
            "accuracy_fall_factor",
            "grenade_max_bounce",
            "grenade_throw_factor1",
            "grenade_throw_factor2",
            "grenade_throw_factor3",
            "grenade_throw_factor4",
            "grenade_accuracy_factor",
            "grenade_distance_factor",
            "accuracy_min_scatter",
            "accuracy_max_scatter",
            "explosion_damage_base",
            "blood",
            "all_visible_when_moves_unlimited",
        ],
        "unit_inv.txt's non-movement rows changed shape -- update UnitInv's scope or this pin"
    );
    // 11 known + 28 unrecognized = 39 non-blank rows total (the file's own 40th line is blank).
    assert_eq!(load.unrecognized.len(), 28);
}

/// Every `people.txt` row's [`movepoints::mp_per_hex`]/[`movepoints::turn_start_mp`] must fall in a
/// sane range -- not a byte-exact oracle (no capture of the original's own MP arithmetic exists
/// yet), but a corpus-wide regression net: a formula that starts producing negative `mp_per_hex`, a
/// zero for every dexterity, or an unbounded `turn_start_mp` would still pass every synthetic unit
/// test in `movepoints.rs` while being obviously broken against the shipped roster.
#[test]
fn every_people_txt_row_gets_a_sane_mp_per_hex_and_turn_start_mp() {
    let Some(assets) = assets() else { return };
    let load = unit_inv::load(&assets).expect("unit_inv.txt must parse");
    let people = PeopleTables::load(&assets).expect("people.txt must parse");

    let mut mp_per_hex_histogram: BTreeMap<i32, usize> = BTreeMap::new();
    let mut turn_start_mp_min = i32::MAX;
    let mut turn_start_mp_max = i32::MIN;

    for person in people.people.values() {
        let per_hex =
            movepoints::mp_per_hex(person.dexterity, Stance::SimpleStand, Gait::Walk, &load.inv);
        // The formula's own floor: never less than 1 MP to cross a hex, and -- since no shipped
        // dexterity is wildly outside 0..=200 -- never more than the walking dex=0 ceiling (12).
        assert!(
            (1..=12).contains(&per_hex),
            "{}: mp_per_hex {per_hex} outside the sane [1, 12] range (dexterity {})",
            person.sys_name,
            person.dexterity
        );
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
    eprintln!("turn_start_mp range (strength-only, no carried weight): {turn_start_mp_min}..={turn_start_mp_max}");
}
