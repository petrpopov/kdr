//! Headless корпусный гейт `crates/kdgame/src/model/pose.rs`: каждый шипнутый `.SKEL` семплируется
//! чисто на всём диапазоне времени (до первого ключа, несколько точек внутри, на последнем ключе и
//! после) без `NaN`/`inf` в позах и даёт неотрицательную конечную длительность. Обход корпуса — как
//! `tests/model_skel.rs` (регистронезависимый `*.SKEL`, `datavz/Animations/Anims` +
//! `kdr_animations/Animations/anims`). Длительность — `>= 0.0`, не `> 0.0`: 28 из 2461 шипнутых
//! файлов (`items/Bone.SKEL`, `vehicles/train_stay_01.SKEL`) несут по одному ключу вращения и
//! позиции на дорожку с временем `0.0` — настоящие статичные «клипы» (реквизит, припаркованные
//! машины), не повреждённые данные; `Clip::duration` даёт `0.0` верно. Счёт закреплён ровно `28`,
//! не «≥ 0»: регресс, давший нулевую длительность большему числу клипов (напр. `track_max_time`,
//! перестав читать один из двух массивов ключей), не проскочит.

use crate::common::data_unpacked_dir;
use kdgame::model::pose::Clip;
use kdgame::model::skel::Skel;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Same measured total as `tests/model_skel.rs`: `datavz/Animations/Anims` (1167) +
/// `kdr_animations/Animations/anims` (1294).
const SHIPPED_SKEL_FILES: usize = 2461;

/// Measured while pinning `Clip::duration`'s "genuinely static single-pose clip" behavior — see
/// this file's module doc.
const SHIPPED_ZERO_DURATION_CLIPS: usize = 28;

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

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn bone_names_round_trip_through_pose_index_of() {
    // Малая проверка на реальных данных: каждое имя кости, которое клип сообщает, находится в его
    // же свежем семпле — порядок `Clip::bone_names` и регистронезависимый `Pose::index_of` согласны
    // на шипнутых данных, не только на синтетике `pose.rs`.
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

/// Компиляторный дефолт `game.anispeed` закреплён значением: единственный множитель, задающий и
/// скорость анимаций, и скорость ходьбы и поворотов — тихий дрейф меняет темп всей игры. `1.5` —
/// то, что список дефолтов `sub_4908A0` передаёт в `sub_48FFC0("game.anispeed", ...)`, по БАЙТАМ
/// ИНСТРУКЦИИ `0x4909d4`: `C7 04 24 00 00 C0 3F` (`mov dword [esp], 3FC00000h` = `1.5f`) перед
/// `push offset "game.anispeed"` строки `0x682790`. `2.0` (`0x40000000`) в `.data` на `0x6F1EAC` —
/// НЕ оно: статический инициализатор, который ctor `Person` (`sub_441F00`) затирает результатом
/// чтения конфига до первого чтения.
#[test]
fn the_shipped_anispeed_default_is_the_one_the_config_default_list_passes() {
    assert_eq!(kdgame::model::pose::DEFAULT_ANISPEED, 1.5);
}
