//! Очередь по времени: пули, клип отдачи и звук должны идти в ногу.

use super::*;

/// Длина WAV в секундах по заголовку.
fn wav_seconds(path: &std::path::Path) -> f32 {
    let bytes = std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let (mut at, mut rate, mut block, mut data) = (12usize, 0u32, 0u32, 0u32);
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap());
        match &bytes[at..at + 4] {
            b"fmt " => {
                rate = u32::from_le_bytes(bytes[at + 12..at + 16].try_into().unwrap());
                block = u32::from(u16::from_le_bytes(
                    bytes[at + 20..at + 22].try_into().unwrap(),
                ));
            }
            b"data" => data = size,
            _ => {}
        }
        at += 8 + size as usize + (size as usize & 1);
    }
    data as f32 / block as f32 / rate as f32
}

/// Запись одной очереди.
struct Burst {
    bullets: Vec<f32>,
    sounds: Vec<f32>,
    sound_len: f32,
    spent: i32,
    clips: Vec<(f32, String)>,
}

fn loaded_of(scene: &GameScene, shooter: usize) -> i32 {
    carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
        .and_then(|(_, loaded)| loaded)
        .unwrap_or(0)
}

fn record_burst(scene: &mut GameScene, shooter: usize, target: usize) -> Burst {
    let weapon = GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        .map(|(weapon, _)| weapon.clone())
        .expect("оружие");
    let (slot, _) =
        carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables).unwrap();
    assert!(carried::set_rounds(
        &mut scene.body_mut(shooter).inventory,
        slot,
        100
    ));
    scene.body_mut(shooter).current_mp = Some(500);
    scene.body_mut(shooter).fire_mode = accuracy::FireMode::Autoshot;
    let sound_len = wav_seconds(
        &game_dir()
            .join("Data_unpacked/kdr_sounds/Sounds")
            .join(format!("{}.wav", weapon.autoshot_sound)),
    );
    // Живой случай: стрелок нарисован, в кадре, мир рисуется — клипы идут по-настоящему.
    scene.sighting.drawn_marks.insert(shooter);
    scene.world.anispeed = 2.2325;
    let start = scene.world.clock_seconds;
    assert!(scene.fire_between(shooter, target));
    let (mut bullets, mut sounds, mut clips) = (Vec::new(), Vec::new(), Vec::new());
    let mut last_left = loaded_of(scene, shooter);
    let mut emits = scene.audio.sound.emit_requests();
    let dt = 1.0 / 60.0;
    for _ in 0..6000 {
        if scene.inflight.shot.is_none() {
            break;
        }
        scene.world.clock_seconds += dt;
        scene.advance_active_shot(dt);
        let now = scene.world.clock_seconds - start;
        let left = loaded_of(scene, shooter);
        for _ in left..last_left {
            bullets.push(now);
        }
        last_left = left;
        if let Some((_, action, clip)) = scene.take_shot_action() {
            clips.push((now, format!("{action:?}#{clip:?}")));
        }
        let now_emits = scene.audio.sound.emit_requests();
        for _ in emits..now_emits {
            sounds.push(now);
        }
        emits = now_emits;
    }
    let left = loaded_of(scene, shooter);
    Burst {
        bullets,
        sounds,
        sound_len,
        spent: 100 - left,
        clips,
    }
}

/// Очереди оружия `donor`, снятые с h_house: стрелок получает у `donor` число пуль очереди, звук очереди и тип руки.
fn burst_of(donor: &str) -> Burst {
    let mut scene = real_h_house();
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let donor_record = scene
        .level
        .item_tables
        .weapons
        .get(donor)
        .cloned()
        .unwrap_or_else(|| panic!("{donor} в weapons.txt"));
    let (shooter, target) = numbers
        .iter()
        .copied()
        .filter(|&number| {
            carried::armed_slot(&scene.body(number).inventory, &scene.level.item_tables).is_some()
                && GameScene::body_weapon(scene.body(number), &scene.level.item_tables).is_some()
        })
        .find_map(|shooter| {
            numbers
                .iter()
                .copied()
                .find(|&other| {
                    other != shooter
                        && scene
                            .try_body(other)
                            .is_some_and(|placement| placement.health.is_some())
                        && r6_line(&scene, shooter, other).is_clear()
                })
                .map(|other| (shooter, other))
        })
        .expect("h_house обязана предложить стрелка с чистой линией огня");
    let name = GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        .map(|(weapon, _)| weapon.common.sys_name.clone())
        .expect("оружие стрелка");
    if let Some(record) = scene.level.item_tables.weapons.get_mut(name.as_str()) {
        record.qty_in_auto_shot = donor_record.qty_in_auto_shot;
        record.autoshot_sound = donor_record.autoshot_sound.clone();
        record.hold_type = donor_record.hold_type.clone();
    }
    record_burst(&mut scene, shooter, target)
}

/// Диагностика: таблица очередей по времени — пули, смена клипа отдачи, старт и длина звука, списанные патроны.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn burst_timing_table() {
    for donor in ["mag31", "penta2", "mark8", "wolf2"] {
        let burst = burst_of(donor);
        eprintln!(
            "TABLE {donor}: bullets={:.3?} sound_starts={:.3?} sound_len={:.3} spent={} clips={:.3?}",
            burst.bullets, burst.sounds, burst.sound_len, burst.spent, burst.clips
        );
    }
}

/// Звук, отдача, трассеры и патроны очереди идут вместе: звук один (`SingleShotEffectPlayer`, `sub_5BA650`), патронов списано ровно столько, сколько вылетело пуль, а последняя пуля вылетает не позже конца звука очереди.
/// {ДАН} `*_as.wav` записан на всю очередь (Mark8: 12 пуль за 1.17 с).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_burst_ends_with_its_sound() {
    for donor in ["mag31", "penta2", "mark8", "wolf2"] {
        let burst = burst_of(donor);
        let rounds = i32::try_from(burst.bullets.len()).unwrap();
        assert!(
            rounds >= 3,
            "{donor}: очередь из нескольких пуль, а не {rounds}"
        );
        assert_eq!(
            burst.spent, rounds,
            "{donor}: патронов списано по числу пуль"
        );
        assert!(!burst.sounds.is_empty(), "{donor}: звук очереди запущен");
        let sound_end = burst.sounds[0] + burst.sound_len;
        let last = *burst.bullets.last().unwrap();
        assert!(
            last <= sound_end + 0.05,
            "{donor}: последняя пуля в {last:.3} с, звук кончился в {sound_end:.3} с ({} пуль)",
            burst.bullets.len()
        );
    }
}
