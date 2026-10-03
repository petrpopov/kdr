use super::*;
use crate::core::config::SystemConfig;

/// ≙ sub_558650.
#[test]
fn variant_path_is_the_originals_verbatim() {
    // The shipped `weapons.txt` spells `shot_sound` with capitals; the original lower-cases.
    assert_eq!(variant_path("weapons/Amc4_s"), "sounds/weapons/amc4_s.wav");
    // ...and the suffix is added only when `rfind(".wav")` misses.
    assert_eq!(variant_path("a.wav"), "sounds/a.wav");
    // `rfind` searches the WHOLE string, so a `.wav` in the middle suppresses the suffix too.
    // A "must end with .wav" reading would have produced `sounds/a.wav/b.wav`.
    assert_eq!(variant_path("a.wav/b"), "sounds/a.wav/b");
    assert_ne!(variant_path("a.wav/b"), "sounds/a.wav/b.wav");
    // Lower-casing happens BEFORE the test, so an upper-case extension is recognised.
    assert_eq!(variant_path("A.WAV"), "sounds/a.wav");
    assert_ne!(variant_path("A.WAV"), "sounds/a.wav.wav");
    // The empty name still gets both fixtures — the original has no early-out.
    assert_eq!(variant_path(""), "sounds/.wav");
}

#[test]
fn the_object_and_unit_builders_are_not_the_variant_builder() {
    // `sub_410060` neither lower-cases nor checks for an existing extension, and the shipped
    // `sounds=` slots use a BACKSLASH the engine passes through untouched.
    assert_eq!(
        plain_variant_path("doors\\wood_door_03"),
        "sounds/doors\\wood_door_03.wav"
    );
    assert_eq!(plain_variant_path("A.wav"), "sounds/A.wav.wav");
    assert_ne!(plain_variant_path("A.wav"), variant_path("A.wav"));
    // `sub_448240` prefixes `sounds/units/` and drops every space, not just the outer ones.
    assert_eq!(
        unit_variant_path(" guard/death_01 "),
        "sounds/units/guard/death_01.wav"
    );
    assert_eq!(strip_whitespace("a b\tc"), "abc");
}

/// ≙ sub_410060.
#[test]
fn object_slots_pick_the_group_the_original_picks() {
    // Both sides of both branches, and the unreachable slot 0.
    assert_eq!(object_slot_group(0), None);
    assert_eq!(object_slot_group(1), Some(GROUP_LODINAMIC));
    assert_eq!(object_slot_group(2), Some(GROUP_LODINAMIC));
    assert_eq!(object_slot_group(3), Some(GROUP_LODINAMIC_CYCLED));
    assert_eq!(object_slot_group(4), Some(GROUP_LODINAMIC_CYCLED));
    assert_eq!(object_slot_group(5), None);
    // The looping/one-shot split is the whole point: slots 1/2 must NOT be the cycled group.
    assert_ne!(object_slot_group(2), object_slot_group(3));
}

/// ≙ sub_426bd0, sub_427ee0.
#[test]
fn object_state_transitions_choose_the_slots_the_original_chooses() {
    assert_eq!(object_motion_slot(0.0), 2);
    assert_eq!(object_motion_slot(1.0), 1);
    assert_eq!(object_motion_slot(0.25), 1);
    assert_eq!(object_settled_slot(0.0), 4);
    assert_eq!(object_settled_slot(1.0), 3);
    // A door's shipped `sounds=` is `none;<door>;<door>;none;none`: the two named slots are
    // exactly the two MOTION slots, and the two settled slots are silent.
    let slots = [
        "none",
        "doors\\wood_door_03",
        "doors\\wood_door_03",
        "none",
        "none",
    ];
    assert_eq!(slots[object_motion_slot(0.0)], "doors\\wood_door_03");
    assert_eq!(slots[object_motion_slot(1.0)], "doors\\wood_door_03");
    assert_eq!(slots[object_settled_slot(1.0)], "none");
    assert_eq!(slots[object_settled_slot(0.0)], "none");
}

/// W1: UI-cue эмитируется — и ЖУРНАЛИРУЕТСЯ — независимо от наличия аудио-устройства.
/// Проверяется журнал, а не `bool`: звуковая система может быть поднята другим тестом.
#[test]
fn ui_oneshot_records_the_cue_even_without_audio() {
    let mut bridge = SoundBridge::default();
    let _ = bridge.play_ui_oneshot(GROUP_LOGIC_2D, "sounds/interface/pickup.wav");
    let _ = bridge.play_ui_oneshot(GROUP_LOGIC_2D, "sounds/interface/levelup.wav");
    assert_eq!(
        bridge.ui_log(),
        [
            "sounds/interface/pickup.wav",
            "sounds/interface/levelup.wav"
        ],
        "порядок запуска — порядок журнала"
    );
}

#[test]
fn parse_cue_reads_a_shipped_death_cell() {
    let cue = parse_cue("guard/death_01, guard/death_02, guard/death_03=100%", "").unwrap();
    assert_eq!(
        cue.names,
        ["guard/death_01", "guard/death_02", "guard/death_03"]
    );
    assert_eq!(cue.percent, 100);
    assert_eq!(
        cue.path(1).as_deref(),
        Some("sounds/units/guard/death_02.wav")
    );
    assert_eq!(cue.path(3), None);
}

#[test]
fn parse_cue_keeps_the_duplicate_the_shipped_file_has() {
    // `player`'s `lucky strike` row lists `hacker/ls_01` twice. Deduplicating it would halve
    // that clip's odds against the original's.
    let cue = parse_cue(
        "hacker/ls_01, hacker/ls_01, hacker/ls_02, hacker/ls_03=100%",
        "",
    )
    .unwrap();
    assert_eq!(cue.names.len(), 4);
    assert_eq!(cue.names[0], cue.names[1]);
}

#[test]
fn parse_cue_honours_the_sub_key_and_refuses_a_cell_without_one() {
    let cell = "2d: hacker/rs_01, hacker/rs_02 =600";
    let two_d = parse_cue(cell, "2d:").unwrap();
    assert_eq!(two_d.names, ["hacker/rs_01", "hacker/rs_02"]);
    assert_eq!(two_d.percent, 600);
    // With the empty key the parse starts at 0 and the marker becomes part of the first
    // token -- that is what `sub_448240` does, not a bug this port fixes.
    let from_start = parse_cue(cell, "").unwrap();
    assert_eq!(from_start.names[0], "2d:hacker/rs_01");
    // A key that is not present yields nothing at all.
    assert_eq!(parse_cue("guard/death_01=100%", "2d:"), None);
    // A cell that never reaches `=` yields nothing (this is how "no sound" is spelled).
    assert_eq!(parse_cue("", ""), None);
    assert_eq!(parse_cue("guard/death_01", ""), None);
}

#[test]
fn parse_cue_stops_the_percentage_at_either_terminator() {
    assert_eq!(parse_cue("a=40%", "").unwrap().percent, 40);
    assert_eq!(parse_cue("a=40;b", "").unwrap().percent, 40);
    assert_eq!(parse_cue("a=40", "").unwrap().percent, 40);
    // No number at all reads as 0, not as "always".
    assert_eq!(parse_cue("a=%", "").unwrap().percent, 0);
}

/// Таблица `event_voice` — ровно тот `switch`, что в `sub_583800`, и ровно те
/// строки/подключи/флаг «плоская», что прочитаны из образа (таблица `0x683E68`, шаг `0x48`).
/// Ошибка здесь перепутала бы реплики местами, поэтому приколота построчно.
#[test]
fn event_voice_matches_the_switch_and_the_pe_table() {
    // (код, строка, подключ, плоская) — аргументы sub_547660 → sub_546540 → банк.
    let expected: [(u16, &str, &str, bool); 15] = [
        (19, EVENT_NO_LINE_OF_FIRE, "", true),
        (38, EVENT_LUCKY_STRIKE, "", true),
        (39, EVENT_CRITICAL_HURT, "", false),
        (40, EVENT_MOVE_COMMAND, "", true),
        (41, EVENT_SELECTION, "", true),
        (42, EVENT_ATTACK_COMMAND, "", true),
        (44, EVENT_TEAMMATE, TEAMMATE_DISMISS, true),
        (45, EVENT_TEAMMATE, TEAMMATE_LEAVE, true),
        (46, EVENT_TEAMMATE, TEAMMATE_COME, true),
        (47, EVENT_TEAMMATE, TEAMMATE_NEW, true),
        (48, EVENT_OPEN_FAILED, "", true),
        (49, EVENT_OPEN_SUCCEED, "", true),
        (50, EVENT_LEVELUP, "", true),
        (51, EVENT_CAR_DRIVE_FAILED, "", true),
        (52, EVENT_USING_PLASMA_GRENADE, "", true),
    ];
    for (code, row, subkey, flat) in expected {
        let line = event_voice(code).unwrap_or_else(|| panic!("код {code} потерялся"));
        assert_eq!(line.row, row, "код {code}");
        assert_eq!(line.subkey, subkey, "код {code}");
        assert_eq!(line.flat, flat, "код {code}");
    }
    // Код 36 — звук оружия предмета, НЕ реплика; код 43 — подписки нет; вне списка — тоже.
    assert_eq!(event_voice(36), None);
    assert_eq!(event_voice(43), None);
    assert_eq!(event_voice(0), None);
}

/// Шипнутая таблица: приоритеты колонки `Priority` — те самые, с которыми `sub_444510`
/// сравнивает заявки. Значения снимаются данными, а не зашиваются.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_priority_column_feeds_the_arbitration() {
    let root = crate::test_support::paths::game_dir();
    let bytes = match crate::shell::Assets::new(std::path::PathBuf::from(&root))
        .read_bytes("scripts/species/sounds.txt")
    {
        Some(bytes) => bytes,
        None => return,
    };
    let text: String = bytes.iter().map(|&b| b as char).collect();
    let schemes = SoundSchemes::parse(&text);
    assert_eq!(schemes.priority(EVENT_DEATH), 100);
    assert_eq!(schemes.priority(EVENT_CRITICAL_HURT), 90);
    assert_eq!(schemes.priority(EVENT_HURT), 50);
    assert_eq!(schemes.priority(EVENT_TEAMMATE), 40);
    assert_eq!(schemes.priority(EVENT_GOT_SHOTGUN), 30);
    assert_eq!(schemes.priority(EVENT_LUCKY_STRIKE), 10);
    assert_eq!(schemes.priority(EVENT_LEVELUP), 10);
    assert_eq!(schemes.priority(EVENT_MOVE_COMMAND), 5);
    assert_eq!(schemes.priority(EVENT_NO_LINE_OF_FIRE), 5);
    // Строка, которой в колонке нет, — ноль, как даёт atoi пустой клетки.
    assert_eq!(schemes.priority("no such row"), 0);
    // Каждая строка ЗАГЛУШКИ тоже существует в шипнутой таблице — заглушка не выдумана.
    // (Колонка Priority есть у КАЖДОЙ строки, так что проверка идёт по ней: у части схем
    // клетка строки пуста и через неё строку не достать.)
    for (row, subkey, _flat, _bank, _sender) in UNWIRED_VOICE_LINES {
        // «walk/run termoscanner» — сводная метка заглушки: в таблице это две строки,
        // `walk` и `run` (termoscanner-запись живёт в коде `sub_447440`, а не в файле).
        let table_rows: &[&str] = if row.starts_with("walk/run") {
            &["walk", "run"]
        } else {
            &[row]
        };
        for table_row in table_rows {
            assert!(
                schemes.cell("priority", table_row).is_some(),
                "строки {table_row} нет в шипнутой таблице"
            );
        }
        let _ = subkey;
    }
}

/// Четыре ветки `sub_5805B0` и их биты. Значения калибров берутся ИЗ ШИПНУТОЙ ТАБЛИЦЫ той же
/// строкой, что и разбор колонки, — если бы `1.8` в файле и константа `0x694AF4` в образе
/// разошлись хоть на бит, `ucomiss` не совпал бы и оригинал молчал бы тоже.
#[test]
fn the_caliber_fork_names_four_rows_and_four_bits() {
    let shotgun = weapon_voice("1.8".parse().unwrap()).expect("1.8");
    assert_eq!(shotgun.event, EVENT_GOT_SHOTGUN);
    assert_eq!(shotgun.bit, 0);
    let autocannon = weapon_voice("1.1".parse().unwrap()).expect("1.1");
    assert_eq!(autocannon.event, EVENT_GOT_AUTOCANNON);
    assert_eq!(autocannon.bit, 1);
    let energy = weapon_voice("2.0".parse().unwrap()).expect("2.0");
    assert_eq!(energy.event, EVENT_GOT_ENERGY_GUN);
    assert_eq!(energy.bit, 2);
    let rocket = weapon_voice("3.1".parse().unwrap()).expect("3.1");
    assert_eq!(rocket.event, EVENT_GOT_ROCKET_LAUNCHER);
    assert_eq!(rocket.bit, 3);
    // Все четыре бита разные — иначе «сказал один раз» гасило бы чужую фразу.
    let bits: std::collections::BTreeSet<u8> =
        [shotgun.bit, autocannon.bit, energy.bit, rocket.bit].into();
    assert_eq!(bits.len(), 4);
    // Любой другой калибр шипнутой таблицы фразы не рождает: `ucomiss` — точное равенство.
    for other in ["0.4", "0.6", "1.2", "1.6", "2.1", "2.3", "2.4", "5.0"] {
        assert_eq!(weapon_voice(other.parse().unwrap()), None, "{other}");
    }
}

/// Строки существуют в шипнутой таблице, и у Джоба они не пустые — тот самый замер владельца
/// («Джоб один раз говорит фразу, когда даёшь ему дробовик»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_table_has_the_four_got_weapon_rows() {
    let root = crate::test_support::paths::game_dir();
    let bytes = match crate::shell::Assets::new(std::path::PathBuf::from(&root))
        .read_bytes("scripts/species/sounds.txt")
    {
        Some(bytes) => bytes,
        None => return,
    };
    let text: String = bytes.iter().map(|&b| b as char).collect();
    let schemes = SoundSchemes::parse(&text);
    let job = schemes.cue("job", EVENT_GOT_SHOTGUN).expect("job/shotgun");
    assert_eq!(job.names, ["job/shotgun_01", "job/shotgun_02"]);
    assert_eq!(job.percent, 100);
    for event in [
        EVENT_GOT_ROCKET_LAUNCHER,
        EVENT_GOT_AUTOCANNON,
        EVENT_GOT_SHOTGUN,
        EVENT_GOT_ENERGY_GUN,
    ] {
        assert!(schemes.cue("job", event).is_some(), "job/{event}");
        assert!(schemes.cue("player", event).is_some(), "player/{event}");
    }
}

#[test]
fn schemes_are_keyed_by_column_then_row() {
    let text = "sound scheme name\tPriority\tplayer\tguard\n\
                    hurt\t50\thacker/hurt_01=40%\tguard/hurt_01, guard/hurt_02=40%\n\
                    death\t100\thacker/death_01=100%\tguard/death_01=100%\n";
    let schemes = SoundSchemes::parse(text);
    assert_eq!(schemes.cell("guard", "death"), Some("guard/death_01=100%"));
    assert_eq!(schemes.cue("player", "hurt").unwrap().percent, 40);
    assert_eq!(
        schemes.cue("guard", "hurt").unwrap().names,
        ["guard/hurt_01", "guard/hurt_02"]
    );
    // The lookup order is column-then-row, so the transposed pair must NOT resolve.
    assert_eq!(schemes.cell("death", "guard"), None);
    assert_eq!(schemes.cue("nobody", "death"), None);
    assert_eq!(schemes.cue("guard", "no such event"), None);
    // `Priority` is column 1 and is read as an ordinary scheme, exactly as `sub_448F40`
    // reads it -- both loops start at 1, and neither skips it.
    assert_eq!(schemes.cell("priority", "death"), Some("100"));
}

/// The shipped table itself: 112 scheme columns, and `guard`'s death cue naming three files
/// that exist on disk. Independent of every fixture above.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_sounds_table_parses() {
    let root = crate::test_support::paths::game_dir();
    let bytes = match crate::shell::Assets::new(std::path::PathBuf::from(&root))
        .read_bytes("scripts/species/sounds.txt")
    {
        Some(bytes) => bytes,
        None => return,
    };
    let text: String = bytes.iter().map(|&b| b as char).collect(); // CP1251 -> latin1 is
                                                                   // enough: every column and
                                                                   // row name is ASCII.
    let schemes = SoundSchemes::parse(&text);
    assert_eq!(schemes.len(), 112, "scheme columns in the shipped table");
    let death = schemes.cue("guard", EVENT_DEATH).expect("guard/death");
    assert_eq!(
        death.names,
        ["guard/death_01", "guard/death_02", "guard/death_03"]
    );
    assert_eq!(death.percent, 100);
    let assets = crate::shell::Assets::new(std::path::PathBuf::from(&root));
    for index in 0..death.names.len() {
        let variant = death.path(index).unwrap();
        assert!(
            assets.read_bytes(&variant).is_some(),
            "{variant} missing from the VFS"
        );
    }
    // `player`'s scheme is the hero's, and it is NOT the same clips as the guard's.
    let player = schemes.cue("player", EVENT_DEATH).expect("player/death");
    assert_ne!(player.names, death.names);
}

/// Аудит §A8: озвучка реплики несёт множитель `rec+36` = `2.0f`
/// (`sub_45EBF0` → `sub_48CAC0` → `Sample+0x14` → `sub_48CE90`'s `IEmitter::vt+28`).
/// Блок рига несёт `volume 0.3`, чтобы множитель НЕ упирался в потолок 0 dB кривой
/// (`ds_volume_curve` — модель DSBVOLUME): контроль играет ctrl=0.3, реплика — 0.6,
/// отношение на лог-шкале = √2.
#[test]
fn speech_plays_at_its_doubled_volume() {
    let _lock = crate::test_support::audio_singleton();
    let dir = std::env::temp_dir().join(format!(
        "kdgame-speech-volume-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos()
    ));
    std::fs::create_dir_all(dir.join("sounds")).unwrap();
    std::fs::write(
        dir.join("sounds").join("tone.wav"),
        muffle::testutil::wav_i16(44100, 2, &vec![9000i16; 44100 * 2]),
    )
    .unwrap();
    let format = muffle::pcm::AudioFormat {
        rate: 44100,
        channels: 2,
    };
    let (backend, capture) = muffle::CaptureBackend::new(format);
    muffle::Sound::init(
        Box::new(backend),
        std::sync::Arc::new(muffle::DirSource::new(&dir)),
    )
    .expect("audio engine starts");
    // `volume 0.3` в блоке — чтобы множитель НЕ упирался в потолок 0 dB кривой
    // (`ds_volume_curve` честно режет всё ≥ 1.0 в 1.0, как DSBVOLUME): контроль играет
    // ctrl=0.3, реплика — ctrl=0.6, и на лог-шкале кривой это слышимое отношение √2.
    muffle::Sound::with(|s| {
        s.load_script("effect COMMON { volume 0.3; file \"sounds/tone.wav\"; }")
            .unwrap()
    });
    let peak = |capture: &muffle::CaptureHandle| {
        capture
            .render_block(2048)
            .iter()
            .fold(0.0f32, |acc, &s| acc.max(s.abs()))
    };
    let drain_to_peak = |capture: &muffle::CaptureHandle| -> f32 {
        let mut loudest = 0.0f32;
        for _ in 0..64 {
            loudest = loudest.max(peak(capture));
        }
        loudest
    };

    // Контроль: обычный one-shot cue той же группы — громкость 1.0.
    let mut bridge = SoundBridge::default();
    assert!(bridge.play_ui_oneshot("COMMON", "sounds/tone.wav"));
    let plain = drain_to_peak(&capture);
    assert!(plain > 0.05, "контрольный cue слышен: {plain}");
    for _ in 0..64 {
        capture.render_block(2048);
    }

    // Реплика: тот же блок через `speak` — множитель `SPEECH_VOLUME` = 2.0.
    assert!(bridge.speak("COMMON", "sounds/tone.wav"));
    let speech = drain_to_peak(&capture);
    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(&dir);

    // Кривая — лог-шкала С ШАГОМ trunc (`ds_volume_curve`: 10^(trunc(1000·ln v)/2000)),
    // поэтому точное отношение кусочно: ctrl 0.3 → 0.250, 0.6 → 0.556, отношение 2.22.
    assert!(
        speech > plain * 1.8 && speech < plain * 2.6,
        "множитель 2.0 доезжает до голоса: ctrl 0.3→0.6 на кривой даёт ~2.22, \
             got plain={plain}, speech={speech}"
    );
}

/// `apply_registry_volumes` (≙ хвост `sub_402650`) гонит громкости реестра
/// в группы muffle до всякого ползунка. `musicvol 0` — тема замолкает, `100` — играет
/// в полную силу (группа 1, `vol*0.01`).
#[test]
fn the_registry_volumes_land_in_the_mixer_at_level_start() {
    let _lock = crate::test_support::audio_singleton();
    let dir = std::env::temp_dir().join(format!(
        "kdgame-sound-volumes-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos()
    ));
    std::fs::create_dir_all(dir.join("sounds")).unwrap();
    std::fs::write(
        dir.join("sounds").join("tone.wav"),
        muffle::testutil::wav_i16(44100, 2, &vec![9000i16; 44100 * 2]),
    )
    .unwrap();
    let format = muffle::pcm::AudioFormat {
        rate: 44100,
        channels: 2,
    };
    let (backend, capture) = muffle::CaptureBackend::new(format);
    muffle::Sound::init(
        Box::new(backend),
        std::sync::Arc::new(muffle::DirSource::new(&dir)),
    )
    .expect("audio engine starts");
    muffle::Sound::with(|s| {
        s.load_script("theme MAINMENU { repeat; file \"sounds/tone.wav\"; }")
            .unwrap()
    });
    muffle::Sound::with(|s| {
        assert!(s.play_theme("MAINMENU"));
    });
    let applied_group_gain =
        |group: usize| muffle::Sound::with(|s| s.group_volume(group)).unwrap_or(f32::NAN);
    let peak = |capture: &muffle::CaptureHandle| {
        capture
            .render_block(2048)
            .iter()
            .fold(0.0f32, |acc, &s| acc.max(s.abs()))
    };
    let mut audible = 0.0f32;
    for _ in 0..400 {
        audible = peak(&capture);
        if audible > 0.05 {
            break;
        }
    }
    assert!(audible > 0.05, "тема обязана зазвучать");

    // Реестр говорит «музыка 0» — `apply_registry_volumes` обязана замолчать тему.
    let mut cfg = SystemConfig::default();
    cfg.set_int("game.sound.musicvol", 0);
    apply_registry_volumes(&cfg);
    assert_eq!(
        applied_group_gain(1),
        0.0,
        "musicvol 0 обязан доехать до группы 1"
    );
    for _ in 0..8 {
        assert!(peak(&capture) < 1e-4, "musicvol 0 глушит группу 1");
    }

    // И обратно: «100» — полная громкость (ползунок не нужен).
    cfg.set_int("game.sound.musicvol", 100);
    apply_registry_volumes(&cfg);
    assert_eq!(
        applied_group_gain(1),
        1.0,
        "musicvol 100 = полный gain группы 1"
    );
    // Остальные три группы получают умолчание реестра (50 → 0.5).
    assert_eq!(applied_group_gain(3), 0.5, "effects");
    assert_eq!(applied_group_gain(5), 0.5, "ambient");
    assert_eq!(applied_group_gain(2), 0.5, "voices");

    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The whole chain, once, in one test — it has to be one test because `muffle::Sound` is a
/// process-wide singleton and the first half of this asserts that it is NOT initialised.
///
/// Phase 1: with no audio engine (a CI runner, a headless capture, a machine with no output
/// device) every entry point answers `false`, parks nothing and does not panic.
///
/// Phase 2: with the engine up on a capture backend, the shipped `.seng` groups loaded and the
/// shipped `.wav` files on disk, a shot sound emitted at the listener produces audible
/// samples. This is the only test in the port that proves a game event reaches the mixer:
/// everything else proves a string.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shot_sound_travels_from_the_shipped_data_to_the_mixer() {
    // В крейте теперь несколько тестов поднимают аудио-синглтон — весь
    // тест идёт под общим замком (`crate::test_support::audio_singleton`).
    let _lock = crate::test_support::audio_singleton();
    let mut bridge = SoundBridge::default();
    assert!(
        !muffle::Sound::is_initialized(),
        "no other test in this binary may initialise the audio singleton"
    );
    assert!(!bridge.emit_at(GROUP_ONETIME, "sounds/weapons/amc4_s.wav", [1.0, 2.0, 3.0]));
    assert!(!bridge.speak(GROUP_LOGIC_2D, "sounds/interface/pickup.wav"));
    // L2б: дескриптор заводится ДАЖЕ без звуковой системы -- ровно так же, как
    // `sub_48CAC0` безусловно строит `Reference`, а голос в его поле `+8` появляется только
    // внутри `sub_48CE90` под проверкой `ISound::instance()`.
    assert_eq!(
        bridge.speech_held(),
        Some("sounds/interface/pickup.wav"),
        "без устройства голоса нет, а дескриптор есть"
    );
    assert!(!bridge.speaking());
    bridge.stop_speech();
    assert_eq!(bridge.speech_held(), None);
    bridge.reap();
    assert_eq!(bridge.parked(), 0);

    let base = crate::test_support::paths::game_dir();
    let assets = crate::shell::Assets::new(base);
    // The shipped paks spell the directories `Sounds/...`; the variant spells them
    // `sounds/...`. The whole point of `Assets::file_source` is that the game resolves that
    // case fold. Skip rather than fail when the corpus is not mounted at all.
    if assets.read_bytes("sounds/weapons/Amc4_s.wav").is_none() {
        eprintln!("SKIPPED phase 2: no shipped corpus in the VFS");
        return;
    }
    let format = muffle::pcm::AudioFormat {
        rate: 44100,
        channels: 2,
    };
    let (backend, capture) = muffle::CaptureBackend::new(format);
    muffle::Sound::init(
        Box::new(backend),
        assets.file_source() as std::sync::Arc<dyn muffle::FileSource>,
    )
    .expect("audio engine starts");
    let effects = String::from_utf8_lossy(
        &assets
            .read_bytes("scripts/sound/effects.seng")
            .expect("effects.seng"),
    )
    .into_owned();
    assert_eq!(
        muffle::Sound::with(|s| s.load_script(&effects)).unwrap(),
        Ok(3),
        "effects.seng defines amb_onetime, onetime and looping"
    );

    // The listener sits on top of the source: `effect onetime` is `distance 20.0 100.0`, so a
    // sound 200 units away would be attenuated to silence and this test would prove nothing.
    muffle::Sound::with(|s| s.set_listener(muffle::Listener::default()));
    let variant = variant_path("weapons/Amc4_s");
    assert!(
        bridge.emit_at(GROUP_ONETIME, &variant, [0.0, 0.0, 0.0]),
        "the shipped shot sound resolves and starts"
    );
    assert_eq!(
        bridge.parked(),
        1,
        "the emitter is held until its voice ends"
    );
    let block = capture.render_block(4096);
    assert!(
        block.iter().any(|sample| sample.abs() > 0.01),
        "the shot is audible in the mixer's output"
    );

    // A group no script defines resolves nothing, and an existing group with a file that is
    // not shipped decodes nothing -- both are no-ops rather than panics or silent successes.
    assert!(!bridge.emit_at("no_such_group", &variant, [0.0, 0.0, 0.0]));
    assert!(!bridge.emit_at(GROUP_ONETIME, "sounds/none.wav", [0.0, 0.0, 0.0]));
    assert_eq!(bridge.parked(), 1);

    muffle::Sound::shutdown();
}

// W4a: charactercycled / charactercycled2d — банк 2×2 и пул болтовни

/// W4a: `sub_448930`/`sub_448890` выбирают банк парой флагов (2D, CYCLED) — все четыре
/// угла таблицы, именами шипнутого `character.seng` (у всех четырёх блоков есть `repeat`
/// только у cycled-пар).
#[test]
fn character_bank_flags_pick_the_four_shipped_banks() {
    assert_eq!(character_bank(false, false), GROUP_CHARACTER);
    assert_eq!(character_bank(false, true), GROUP_CHARACTER_CYCLED);
    assert_eq!(character_bank(true, false), GROUP_CHARACTER_2D);
    assert_eq!(character_bank(true, true), GROUP_CHARACTER_CYCLED_2D);
    // Плоская ветка — ДРУГОЙ банк, и cycled — тоже: все четыре различны.
    let all = [
        character_bank(false, false),
        character_bank(false, true),
        character_bank(true, false),
        character_bank(true, true),
    ];
    for i in 0..all.len() {
        for j in (i + 1)..all.len() {
            assert_ne!(all[i], all[j]);
        }
    }
}

/// W4a: жребий `sub_44A570` — из пула в ДВА имени за несколько тиков звучат ОБА, и одно
/// и то же имя не звучит дважды подряд (переброс `while (i != last)` оригинала при
/// размере пула 2 вырождается в строгое чередование).
#[test]
fn cycled_chatter_covers_the_whole_pool_and_never_repeats() {
    let mut bridge = SoundBridge::default();
    bridge.set_cycled_chatter(
        &["hacker/rs_01", "hacker/rs_02"],
        1.0,
        false,
        [3.0, 0.0, 5.0],
        7,
    );
    // Тот же поток тиков, что и живая сцена: каждый кадр зовут насос с текущим временем.
    for step in 0..12 {
        bridge.pump_cycled_chatter(step as f32 * 2.0);
    }
    let log: Vec<&str> = bridge.voice_log().iter().map(String::as_str).collect();
    assert!(log.contains(&"sounds/units/hacker/rs_01.wav"));
    assert!(log.contains(&"sounds/units/hacker/rs_02.wav"));
    // Строгое чередование пула из двух: никакая реплика не идёт за самой собой.
    for pair in log.windows(2) {
        assert_ne!(pair[0], pair[1], "the pool must re-roll a repeat");
    }
}

/// W4a: детерминизм — один и тот же сеянный генератор даёт одинаковую последовательность
/// (жребий оригинала — общий `rand()`; порт держит СВОЙ LCG на пул, как частицы на систему).
#[test]
fn cycled_chatter_is_seed_deterministic() {
    let run = |seed: u32| -> Vec<String> {
        let mut bridge = SoundBridge::default();
        bridge.set_cycled_chatter(&["a/x_01", "b/y_02", "c/z_03"], 1.0, true, [0.0; 3], seed);
        for step in 0..8 {
            bridge.pump_cycled_chatter(step as f32 * 2.0);
        }
        bridge.voice_log().to_vec()
    };
    assert_eq!(run(1234), run(1234));
    assert_ne!(run(1234), run(4321));
}

/// Пул без имён и не заведённый пул молчат; интервал отодвигает следующий жребий (пул не
/// строчит очередью, а ждёт своего срока, как `sub_44A570` с его `*(this+17)` дедлайном).
#[test]
fn cycled_chatter_waits_for_its_deadline() {
    let mut bridge = SoundBridge::default();
    // Не заведён — тишина.
    bridge.pump_cycled_chatter(100.0);
    assert!(bridge.voice_log().is_empty());

    bridge.set_cycled_chatter(&["a/x_01"], 60.0, false, [0.0; 3], 1);
    bridge.pump_cycled_chatter(0.0);
    assert_eq!(bridge.voice_log().len(), 1, "the first deadline is now");
    // Интервал 60 секунд: до его истечения — ни одного нового запуска.
    for t in [1.0_f32, 10.0, 30.0, 59.0] {
        bridge.pump_cycled_chatter(t);
    }
    assert_eq!(
        bridge.voice_log().len(),
        1,
        "a 60-second pool stays silent before its deadline"
    );
    // Пул из ОДНОГО имени перебрасывать нечего: играется то же имя (ветка `if (v4 == 1) break`).
    bridge.pump_cycled_chatter(61.0);
    assert_eq!(bridge.voice_log().len(), 2);
    assert_eq!(bridge.voice_log()[0], bridge.voice_log()[1]);
}
