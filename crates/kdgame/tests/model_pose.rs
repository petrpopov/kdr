//! Headless real-data gate for `crates/kdgame/src/model/pose.rs`: every shipped `.SKEL` animation
//! clip samples cleanly across its whole time range (before the first key, several points inside,
//! at and past the last key) with no `NaN`/`inf` anywhere in the resulting poses, and reports a
//! non-negative, finite duration.
//!
//! Shares the corpus-discovery approach with `tests/model_skel.rs` (case-insensitive `*.SKEL`
//! walk, split across `datavz/Animations/Anims` + `kdr_animations/Animations/anims`) rather than
//! duplicating a second copy of that walk's edge cases.
//!
//! Duration is checked as `>= 0.0`, not `> 0.0`: 28 of the 2461 shipped files (e.g.
//! `items/Bone.SKEL`, `vehicles/train_stay_01.SKEL`) carry exactly one rotation key and one
//! position key per track, all timestamped `0.0` — genuinely static single-pose "clips" (idle
//! props, parked vehicles), not truncated or corrupt data. `Clip::duration` reports `0.0` for
//! these, which is correct, not a bug to work around. The sweep below pins that count at exactly
//! `28`, not just `>= 0`, so a regression that made *more* clips report zero duration (e.g. a
//! `track_max_time` that stopped reading one of the two key arrays) wouldn't quietly slip by.

use kdgame::model::pose::Clip;
use kdgame::model::skel::Skel;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const DEFAULT_DATA_UNPACKED: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked";

/// Same measured total as `tests/model_skel.rs`: `datavz/Animations/Anims` (1167) +
/// `kdr_animations/Animations/anims` (1294).
const SHIPPED_SKEL_FILES: usize = 2461;

/// Measured while pinning `Clip::duration`'s "genuinely static single-pose clip" behavior — see
/// this file's module doc.
const SHIPPED_ZERO_DURATION_CLIPS: usize = 28;

fn data_unpacked_dir() -> PathBuf {
    std::env::var_os("KDR_DATA_UNPACKED")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_DATA_UNPACKED))
}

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

fn skel_files() -> Vec<PathBuf> {
    let root = data_unpacked_dir();
    if !root.is_dir() {
        eprintln!("skip: KDR .SKEL corpus unavailable ({})", root.display());
        return Vec::new();
    }
    let mut files = Vec::new();
    find_skel_files(&root, &mut files);
    files.sort();
    files
}

#[test]
fn every_shipped_clip_samples_finitely_across_its_whole_time_range() {
    let files = skel_files();
    if files.is_empty() {
        return;
    }
    assert_eq!(files.len(), SHIPPED_SKEL_FILES);

    let mut failures: Vec<String> = Vec::new();
    let mut zero_duration_clips = 0usize;
    for path in &files {
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        let bytes = std::fs::read(path).unwrap_or_else(|error| {
            panic!("read {}: {error}", path.display());
        });
        let skel = match Skel::parse(name, &bytes) {
            Ok(skel) => skel,
            Err(error) => {
                failures.push(format!("{}: parse failed: {error}", path.display()));
                continue;
            }
        };
        let clip = Clip::from_skel(skel);
        let duration = clip.duration();
        if !(duration.is_finite() && duration >= 0.0) {
            failures.push(format!(
                "{}: expected a non-negative finite duration, got {duration}",
                path.display()
            ));
            continue;
        }
        if duration == 0.0 {
            zero_duration_clips += 1;
        }

        // Before the first key, several points spanning the clip, exactly at the end, and past
        // it -- exercising both clamps and the interpolated interior in one sweep.
        let sample_times = [
            -1.0,
            0.0,
            duration * 0.25,
            duration * 0.5,
            duration * 0.75,
            duration,
            duration + 1.0,
        ];

        for &time in &sample_times {
            let root_offset = clip.root_offset(time);
            if !root_offset.is_finite() {
                failures.push(format!(
                    "{}: root_offset({time}) is not finite: {root_offset:?}",
                    path.display()
                ));
            }

            let pose = clip.sample(time);
            for (index, bone_name) in clip.bone_names().enumerate() {
                let bone = pose.bone(index);
                if !bone.position.is_finite() || !bone.rotation.is_finite() {
                    failures.push(format!(
                        "{}: bone {bone_name:?} at t={time} is not finite (position {:?}, rotation {:?})",
                        path.display(),
                        bone.position,
                        bone.rotation
                    ));
                }
                let transformed = bone.transform_point(glam::Vec3::new(1.0, 2.0, 3.0));
                if !transformed.is_finite() {
                    failures.push(format!(
                        "{}: bone {bone_name:?} at t={time} transforms a point to a non-finite result: {transformed:?}",
                        path.display()
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "{} sampling failures out of {} .SKEL files:\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
    assert_eq!(
        zero_duration_clips, SHIPPED_ZERO_DURATION_CLIPS,
        "expected exactly {SHIPPED_ZERO_DURATION_CLIPS} genuinely static single-pose clips \
         (see this file's module doc), found {zero_duration_clips}"
    );
}

#[test]
fn bone_names_round_trip_through_pose_index_of() {
    // A small, focused real-data check (not the full corpus sweep above): every bone name a clip
    // reports must be findable in its own freshly sampled pose, confirming `Clip::bone_names`'
    // order and `Pose::index_of`'s case-insensitive lookup agree for real shipped data, not just
    // the synthetic fixtures in `pose.rs`'s own unit tests.
    //
    // 21 of the 2461 shipped files repeat a bone name (case-insensitively) across two bones --
    // see `Pose::index_of`'s doc. This picks whichever file happens to sort first, so it must
    // tolerate landing on one of those 21: the expected index for each name is computed as its
    // *first* case-insensitive occurrence (matching `index_of`'s documented behavior), not
    // blindly as that name's own position in `Clip::bone_names`' order.
    let files = skel_files();
    let Some(path) = files.into_iter().find(|path| {
        let bytes = std::fs::read(path).unwrap_or_default();
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        Skel::parse(name, &bytes).is_ok_and(|skel| !skel.bones.is_empty())
    }) else {
        eprintln!("skip: no shipped .SKEL with at least one bone was found");
        return;
    };

    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    let bytes = std::fs::read(&path).expect("read .SKEL");
    let skel = Skel::parse(name, &bytes).expect("parse .SKEL");
    let clip = Clip::from_skel(skel);
    let pose = clip.sample(0.0);

    let mut first_index_by_lowercase_name: HashMap<String, usize> = HashMap::new();
    for (index, bone_name) in clip.bone_names().enumerate() {
        first_index_by_lowercase_name
            .entry(bone_name.to_ascii_lowercase())
            .or_insert(index);
    }

    for bone_name in clip.bone_names() {
        let expected_index = first_index_by_lowercase_name[&bone_name.to_ascii_lowercase()];
        assert_eq!(
            pose.index_of(bone_name),
            Some(expected_index),
            "bone {bone_name:?} did not round-trip through Pose::index_of to its first \
             case-insensitive occurrence"
        );
    }
}

/// `game.anispeed`'s compile-time default, pinned as a value rather than left to whatever the
/// constant happens to say -- it is the single multiplier that sets both how fast every animation
/// plays and how fast every body walks and turns, so a silent drift here changes the whole game's
/// tempo (`docs/bugs/2026-08-04-walk-speed-too-fast.md`).
///
/// `1.5` is what `sub_4908A0`'s config-default list passes to `sub_48FFC0("game.anispeed", ...)`,
/// read as INSTRUCTION BYTES at `0x4909d4`: `C7 04 24 00 00 C0 3F` (`mov dword [esp],
/// 3FC00000h` = `1.5f`) immediately before the `push offset "game.anispeed"` of the string at
/// `0x682790`. The `2.0` (`0x40000000`) that sits in `.data` at `0x6F1EAC` is NOT this value: it
/// is a static initializer `Person`'s ctor (`sub_441F00`) overwrites with the config lookup's
/// result before anything ever reads it. An earlier reading of the port took that initializer for
/// the live value and ran the whole game 33% too fast.
#[test]
fn the_shipped_anispeed_default_is_the_one_the_config_default_list_passes() {
    assert_eq!(kdgame::model::pose::DEFAULT_ANISPEED, 1.5);
}
