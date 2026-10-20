use super::*;

/// `sub_581FA0` сравнивает `sys_name` цели целиком с `stripper`/`high_stripper` {ДИЗ 0x581FA8, 0x581FF0}.
#[test]
fn pretty_girl_matches_only_exact_stripper_sys_names() {
    assert!(is_pretty_girl_scheme("stripper"));
    assert!(is_pretty_girl_scheme("high_stripper"));
    assert!(!is_pretty_girl_scheme("stripper2"));
    assert!(!is_pretty_girl_scheme("prostitute"));
    assert!(!is_pretty_girl_scheme("Stripper"));
}

/// YOLO: ползунок 100 % оставляет процент клетки как был (`guard` 30 %, `prostitute` 70 %), 0 — никогда, середина — пропорционально.
#[test]
fn background_voice_scale_is_identity_at_100_and_silent_at_0() {
    for percent in [0, 1, 30, 70, 100] {
        assert_eq!(scale_percent(percent, 100), percent);
        assert_eq!(scale_percent(percent, 0), 0);
    }
    assert_eq!(scale_percent(70, 50), 35);
    assert_eq!(scale_percent(30, 500), 30, "выше 100 не разгоняет");
    assert_eq!(scale_percent(30, -5), 0);
}

/// YOLO: lazy делится на тела игрока и прочих, команды и промах — по одному ползунку, остальные строки не фоновые.
#[test]
fn background_voice_rows_map_to_their_sliders() {
    use crate::core::config::*;
    assert_eq!(
        background_voice_key(EVENT_LAZY, true),
        Some(VOICE_LAZY_PLAYER_CHANCE_KEY)
    );
    assert_eq!(
        background_voice_key(EVENT_LAZY, false),
        Some(VOICE_LAZY_NPC_CHANCE_KEY)
    );
    assert_eq!(
        background_voice_key(EVENT_MOVE_COMMAND, true),
        Some(VOICE_COMMAND_CHANCE_KEY)
    );
    assert_eq!(
        background_voice_key(EVENT_ATTACK_COMMAND, true),
        Some(VOICE_COMMAND_CHANCE_KEY)
    );
    assert_eq!(
        background_voice_key(EVENT_CRITICAL_MISS, true),
        Some(VOICE_MISS_CHANCE_KEY)
    );
    assert_eq!(background_voice_key(EVENT_DEATH, true), None);
    assert_eq!(background_voice_key(EVENT_SELECTION, true), None);
}

/// YOLO: ключи фоновых реплик зарегистрированы «как в оригинале» (ползунки 100, галка выкл.).
#[test]
fn background_voice_keys_default_to_original_behaviour() {
    use crate::core::config::*;
    for key in [
        VOICE_COMMAND_CHANCE_KEY,
        VOICE_LAZY_NPC_CHANCE_KEY,
        VOICE_LAZY_PLAYER_CHANCE_KEY,
        VOICE_MISS_CHANCE_KEY,
    ] {
        assert_eq!(registered_default(key), Some(Setting::Int(100)), "{key}");
    }
    assert_eq!(
        registered_default(VOICE_ONE_AT_A_TIME_KEY),
        Some(Setting::Int(0))
    );
}

/// Разрыв — ключ банка `24` (`sub_546540(19)`), строка `enemy exploded`, позиционная `3d:`.
#[test]
fn enemy_exploded_is_the_positional_exploded_row() {
    let line = enemy_exploded_voice();
    assert_eq!(line.row, "enemy exploded");
    assert_eq!(line.subkey, "3d:");
    assert!(!line.flat);
}

/// ≙ sub_558650.
#[test]
fn variant_path_is_the_originals_verbatim() {
    // `weapons.txt` пишет `shot_sound` с заглавными, оригинал понижает регистр.
    assert_eq!(variant_path("weapons/Amc4_s"), "sounds/weapons/amc4_s.wav");
    // ...и суффикс добавляется, только когда `rfind(".wav")` промахнулся.
    assert_eq!(variant_path("a.wav"), "sounds/a.wav");
    // `rfind` ищет по ВСЕЙ строке, поэтому `.wav` в середине тоже убирает суффикс (чтение «должно
    // кончаться на .wav» дало бы `sounds/a.wav/b.wav`).
    assert_eq!(variant_path("a.wav/b"), "sounds/a.wav/b");
    assert_ne!(variant_path("a.wav/b"), "sounds/a.wav/b.wav");
    // Понижение регистра идёт ДО теста: заглавное расширение узнаётся.
    assert_eq!(variant_path("A.WAV"), "sounds/a.wav");
    assert_ne!(variant_path("A.WAV"), "sounds/a.wav.wav");
    // Пустое имя всё равно получает оба фиксчера: раннего выхода у оригинала нет.
    assert_eq!(variant_path(""), "sounds/.wav");
}

#[test]
fn the_object_and_unit_builders_are_not_the_variant_builder() {
    // `sub_410060` не понижает регистр и не проверяет расширение; слоты `sounds=` из данных пишут
    // ОБРАТНЫЙ слеш, который движок пропускает без изменений.
    assert_eq!(
        plain_variant_path("doors\\wood_door_03"),
        "sounds/doors\\wood_door_03.wav"
    );
    assert_eq!(plain_variant_path("A.wav"), "sounds/A.wav.wav");
    assert_ne!(plain_variant_path("A.wav"), variant_path("A.wav"));
    // `sub_448240` ставит префикс `sounds/units/` и убирает каждый пробел, а не только внешние.
    assert_eq!(
        unit_variant_path(" guard/death_01 "),
        "sounds/units/guard/death_01.wav"
    );
    assert_eq!(strip_whitespace("a b\tc"), "abc");
}

/// ≙ sub_410060.
#[test]
fn object_slots_pick_the_group_the_original_picks() {
    // Обе стороны обеих веток и недостижимый слот 0.
    assert_eq!(object_slot_group(0), None);
    assert_eq!(object_slot_group(1), Some(GROUP_LODINAMIC));
    assert_eq!(object_slot_group(2), Some(GROUP_LODINAMIC));
    assert_eq!(object_slot_group(3), Some(GROUP_LODINAMIC_CYCLED));
    assert_eq!(object_slot_group(4), Some(GROUP_LODINAMIC_CYCLED));
    assert_eq!(object_slot_group(5), None);
    // Деление «зацикленный/одиночный» — суть: слоты 1/2 НЕ должны быть cycled-группой.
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
    // `sounds=` двери в данных — `none;<door>;<door>;none;none`: два именованных слота — ровно
    // слоты ДВИЖЕНИЯ, два конечных молчат.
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

/// UI-cue эмитируется и ЖУРНАЛИРУЕТСЯ независимо от аудио-устройства; проверяется журнал, а не
/// `bool` (звуковую систему может поднять другой тест).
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
    // У `player` строка `lucky strike` дважды перечисляет `hacker/ls_01`; дедупликация вдвое
    // срезала бы шанс клипа против оригинала.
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
    // С пустым ключом разбор идёт с 0 и маркер входит в первый токен — так делает `sub_448240`, а
    // не баг порта.
    let from_start = parse_cue(cell, "").unwrap();
    assert_eq!(from_start.names[0], "2d:hacker/rs_01");
    // Ключ, которого нет, не даёт ничего.
    assert_eq!(parse_cue("guard/death_01=100%", "2d:"), None);
    // Ячейка, не доходящая до `=`, не даёт ничего (так пишется «нет звука»).
    assert_eq!(parse_cue("", ""), None);
    assert_eq!(parse_cue("guard/death_01", ""), None);
}

#[test]
fn parse_cue_stops_the_percentage_at_either_terminator() {
    assert_eq!(parse_cue("a=40%", "").unwrap().percent, 40);
    assert_eq!(parse_cue("a=40;b", "").unwrap().percent, 40);
    assert_eq!(parse_cue("a=40", "").unwrap().percent, 40);
    // Отсутствие числа читается как 0, а не как «всегда».
    assert_eq!(parse_cue("a=%", "").unwrap().percent, 0);
}

/// Таблица `event_voice` — ровно `switch` `sub_583800` и ровно те строки/подключи/флаг «плоская»,
/// что прочитаны из образа (таблица `0x683E68`, шаг `0x48`); ошибка перепутала бы реплики, поэтому
/// приколота построчно.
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

/// Приоритеты колонки `Priority` из данных — те, с которыми `sub_444510` сравнивает заявки; берутся
/// из данных, а не зашиваются.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_priority_column_feeds_the_arbitration() {
    let root = crate::test_support::paths::game_dir();
    let bytes = match crate::data::Assets::new(std::path::PathBuf::from(&root))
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
    // Строки, которой в колонке нет, — ноль, как atoi пустой клетки.
    assert_eq!(schemes.priority("no such row"), 0);
    // Каждая строка ЗАГЛУШКИ существует и в таблице данных — заглушка не выдумана (проверка идёт по
    // колонке Priority: у части схем клетка строки пуста).
    for (row, subkey, _flat, _bank, _sender) in UNWIRED_VOICE_LINES {
        // «walk/run termoscanner» — сводная метка заглушки: в таблице это две строки `walk` и `run`
        // (termoscanner-запись живёт в коде `sub_447440`, а не в файле).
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

/// Четыре ветки `sub_5805B0` и их биты.
/// Калибры берутся ИЗ ТАБЛИЦЫ ДАННЫХ той же строкой, что разбор колонки: разойдись `1.8` в файле и
/// константа `0x694AF4` в образе хоть на бит — `ucomiss` не совпал бы и оригинал молчал бы тоже.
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
    // Любой другой калибр таблицы фразы не рождает: `ucomiss` — точное равенство.
    for other in ["0.4", "0.6", "1.2", "1.6", "2.1", "2.3", "2.4", "5.0"] {
        assert_eq!(weapon_voice(other.parse().unwrap()), None, "{other}");
    }
}

/// Строки есть в таблице данных, и у Джоба не пустые — замер владельца («Джоб один раз говорит
/// фразу, когда даёшь ему дробовик»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_table_has_the_four_got_weapon_rows() {
    let root = crate::test_support::paths::game_dir();
    let bytes = match crate::data::Assets::new(std::path::PathBuf::from(&root))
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
    // Порядок поиска — столбец-затем-строка: транспонированная пара не должна разрешаться.
    assert_eq!(schemes.cell("death", "guard"), None);
    assert_eq!(schemes.cue("nobody", "death"), None);
    assert_eq!(schemes.cue("guard", "no such event"), None);
    // `Priority` — столбец 1 и читается как обычная схема, как `sub_448F40`: оба цикла начинаются с
    // 1 и не пропускают его.
    assert_eq!(schemes.cell("priority", "death"), Some("100"));
}

/// Сама таблица данных: 112 столбцов схем, и cue `death` у `guard` называет три файла, существующих
/// на диске; не зависит от фикстур выше.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_sounds_table_parses() {
    let root = crate::test_support::paths::game_dir();
    let bytes = match crate::data::Assets::new(std::path::PathBuf::from(&root))
        .read_bytes("scripts/species/sounds.txt")
    {
        Some(bytes) => bytes,
        None => return,
    };
    let text: String = bytes.iter().map(|&b| b as char).collect(); // CP1251 -> latin1 is
                                                                   // Достаточно: имена столбцов и строк —
                                                                   // ASCII.
    let schemes = SoundSchemes::parse(&text);
    assert_eq!(schemes.len(), 112, "scheme columns in the shipped table");
    let death = schemes.cue("guard", EVENT_DEATH).expect("guard/death");
    assert_eq!(
        death.names,
        ["guard/death_01", "guard/death_02", "guard/death_03"]
    );
    assert_eq!(death.percent, 100);
    let assets = crate::data::Assets::new(std::path::PathBuf::from(&root));
    for index in 0..death.names.len() {
        let variant = death.path(index).unwrap();
        assert!(
            assets.read_bytes(&variant).is_some(),
            "{variant} missing from the VFS"
        );
    }
    // Схема `player` — героя, и клипы НЕ те же, что у `guard`.
    let player = schemes.cue("player", EVENT_DEATH).expect("player/death");
    assert_ne!(player.names, death.names);
}

/// Озвучка реплики несёт множитель `rec+36` = `2.0f` (`sub_45EBF0` → `sub_48CAC0` → `Sample+0x14` →
/// `IEmitter::vt+28` в `sub_48CE90`).
/// Блок рига несёт `volume 0.3`, чтобы множитель НЕ упирался в потолок 0 dB кривой
/// (`ds_volume_curve`):
/// контроль играет 0.3, реплика 0.6, отношение на лог-шкале = √2.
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
    // `volume 0.3` в блоке — чтобы множитель НЕ упирался в потолок 0 dB (`ds_volume_curve` честно
    // режет всё ≥ 1.0 в 1.0, как DSBVOLUME).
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

    // Кривая — лог-шкала С ШАГОМ trunc (`ds_volume_curve`: 10^(trunc(1000·ln v)/2000)), поэтому
    // точное отношение кусочно: ctrl 0.3 → 0.250, 0.6 → 0.556, отношение 2.22.
    assert!(
        speech > plain * 1.8 && speech < plain * 2.6,
        "множитель 2.0 доезжает до голоса: ctrl 0.3→0.6 на кривой даёт ~2.22, \
             got plain={plain}, speech={speech}"
    );
}

/// Вся цепочка одним тестом: `muffle::Sound` — синглтон процесса, и первая половина утверждает, что
/// он НЕ поднят. Фаза 1: без аудио-движка (CI, безголовый захват) каждая точка входа отвечает
/// `false`, ничего не паркует и не паникует. Фаза 2: с движком на capture-бэкенде, группами `.seng`
/// и `.wav` на диске звук выстрела у слушателя даёт слышимые сэмплы — единственный тест,
/// доказывающий, что игровое событие доходит до микшера (остальные доказывают строку).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shot_sound_travels_from_the_shipped_data_to_the_mixer() {
    // Несколько тестов крейта поднимают аудио-синглтон — весь тест под общим замком
    // (`crate::test_support::audio_singleton`).
    let _lock = crate::test_support::audio_singleton();
    let mut bridge = SoundBridge::default();
    assert!(
        !muffle::Sound::is_initialized(),
        "no other test in this binary may initialise the audio singleton"
    );
    assert!(!bridge.emit_at(GROUP_ONETIME, "sounds/weapons/amc4_s.wav", [1.0, 2.0, 3.0]));
    assert!(!bridge.speak(GROUP_LOGIC_2D, "sounds/interface/pickup.wav"));
    // Дескриптор заводится ДАЖЕ без звуковой системы: `sub_48CAC0` строит `Reference` безусловно,
    // голос в `+8` появляется только в `sub_48CE90` под проверкой `ISound::instance()`.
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
    let assets = crate::data::Assets::new(base);
    // В паках каталоги пишутся `Sounds/...`, вариант — `sounds/...`; `Assets::file_source` как раз
    // сворачивает регистр. Пропуск, а не падение, если корпус вообще не смонтирован.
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

    // Слушатель на самом источнике: `effect onetime` — `distance 20.0 100.0`, звук в 200 единицах
    // затух бы в тишину и тест ничего не доказал.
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

    // Группа, которой нет ни в одном скрипте, не разрешается, а существующая группа с
    // непоставленным файлом ничего не декодирует — обе no-op, а не паника или молчаливый успех.
    assert!(!bridge.emit_at("no_such_group", &variant, [0.0, 0.0, 0.0]));
    assert!(!bridge.emit_at(GROUP_ONETIME, "sounds/none.wav", [0.0, 0.0, 0.0]));
    assert_eq!(bridge.parked(), 1);

    muffle::Sound::shutdown();
}

/// `sub_448930`/`sub_448890` выбирают банк парой флагов (2D, CYCLED) — все четыре угла таблицы, по
/// именам `character.seng` из данных (`repeat` только у cycled-пар).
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

/// Жребий `sub_44A570`: из пула в ДВА имени за несколько тиков звучат ОБА, одно имя не звучит
/// дважды подряд (переброс `while (i != last)` при размере 2 вырождается в строгое чередование).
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
    // Тот же поток тиков, что у живой сцены: каждый кадр зовут насос с текущим временем.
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

/// Детерминизм: один сеяный генератор — одинаковая последовательность (у оригинала общий `rand()`,
/// порт держит СВОЙ LCG на пул, как частицы на систему).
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

/// Пул без имён и не заведённый молчат; интервал отодвигает следующий жребий (пул ждёт срока, как
/// `sub_44A570` с дедлайном `*(this+17)`).
#[test]
fn cycled_chatter_waits_for_its_deadline() {
    let mut bridge = SoundBridge::default();
    // Не заведён — тишина.
    bridge.pump_cycled_chatter(100.0);
    assert!(bridge.voice_log().is_empty());

    bridge.set_cycled_chatter(&["a/x_01"], 60.0, false, [0.0; 3], 1);
    bridge.pump_cycled_chatter(0.0);
    assert_eq!(bridge.voice_log().len(), 1, "the first deadline is now");
    // Интервал 60 секунд: до его истечения новых запусков нет.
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

#[cfg(test)]
mod vfs_resolution_tests {
    use crate::data::Assets;
    use std::path::PathBuf;

    fn game_dir() -> Option<PathBuf> {
        let base = crate::test_support::paths::game_dir();
        base.join("Data/kdr_sounds.pak").is_file().then_some(base)
    }

    /// Строка варианта, которую строит `sub_558650`, в НИЖНЕМ регистре, а запакованный файл — нет (`Sounds/weapons/Amc4_s.wav`, заглавная A): аудио-движок не разрешит её соединением путей, а только через VFS со сворачиванием регистра; тест падает, если оно прекратится.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_audio_file_source_resolves_a_lower_cased_variant_to_a_packed_file() {
        let Some(base) = game_dir() else {
            return;
        };
        let assets = Assets::new(base);
        let files = assets.file_source();
        let variant = crate::logic::sound::variant_path("weapons/Amc4_s");
        assert_eq!(variant, "sounds/weapons/amc4_s.wav");
        let bytes = files
            .read(&variant)
            .expect("shot sound resolves out of the pak");
        assert_eq!(&bytes[..4], b"RIFF", "and it really is the WAV file");
        // Голос персонажа и слот объекта идут через один источник, слот объекта приходит с ОБРАТНЫМ СЛЭШЕМ прямо из строки свойства `.mllev`.
        assert!(files
            .read(&crate::logic::sound::unit_variant_path("guard/death_01"))
            .is_some());
        assert!(files
            .read(&crate::logic::sound::plain_variant_path(
                "doors\\wood_door_03"
            ))
            .is_some());
        // ...и имя, которого данные не шипят, отвечает `None`, а не паникует.
        assert!(files.read("sounds/none.wav").is_none());
    }

    /// Движок берёт скрипты звука по расширению, а не по имени (`sub_4F21C0`); воспроизведено на шипнутом наборе и на именах групп, с которыми порт эмитит: каждое обязано быть блоком, который определяет какой-то шипнутый скрипт, иначе эмиссия ничего не разрешила бы.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn every_group_the_port_names_is_defined_by_a_shipped_seng_script() {
        use crate::logic::sound as snd;
        let Some(base) = game_dir() else {
            return;
        };
        let scripts = Assets::new(base).sound_scripts();
        let names: Vec<&str> = scripts.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            names,
            [
                "scripts/sound/character.seng",
                "scripts/sound/debug.seng",
                "scripts/sound/effects.seng",
                "scripts/sound/gamelevel.seng",
                "scripts/sound/interface.seng",
                "scripts/sound/logic.seng",
                "scripts/sound/music.seng",
                "scripts/sound/sound.seng",
            ]
        );
        let mut defined: Vec<String> = Vec::new();
        for (path, text) in &scripts {
            for def in muffle::parse_str(text).unwrap_or_else(|e| panic!("{path}: {e:?}")) {
                defined.push(def.name);
            }
        }
        for group in [
            snd::GROUP_ONETIME,
            snd::GROUP_LOGIC_2D,
            snd::GROUP_AMB_ONETIME,
            snd::GROUP_LOOPING,
            snd::GROUP_LODINAMIC,
            snd::GROUP_LODINAMIC_CYCLED,
            snd::GROUP_LOAMBIENT,
            snd::GROUP_CHARACTER,
            snd::GROUP_CHARACTER_2D,
        ] {
            assert!(
                defined.iter().any(|name| name == group),
                "group `{group}` is named by the port but by no shipped .seng script"
            );
        }
        // Имя, НЕ являющееся группой, не должно оказаться ею случайно — так вышло бы, если бы порт передал ФАЙЛ там, где нужна группа.
        assert!(!defined.iter().any(|name| name == "weapons/amc4_s"));
    }
}

/// Тик `random sound` схемы (`sub_44A570`/`sub_44A820`): не нарисованное тело только переносит дедлайн; нарисованное после дедлайна говорит и ставит следующий через период; прошлая запись пула не повторяется.
#[test]
fn scheme_chatter_postpones_while_undrawn_and_then_speaks_once_per_period() {
    let mut bridge = SoundBridge::default();
    let names = vec!["a/x_01".to_owned(), "b/y_02".to_owned()];
    let mut turn = 0;
    let mut roll = || {
        turn += 1;
        if turn % 2 == 0 {
            0.9
        } else {
            0.1
        }
    };
    let mut tick = |bridge: &mut SoundBridge, drawn: bool, now: f32| {
        let pool = ChatterPool {
            body: 1,
            scheme: "Hero",
            names: &names,
            period: 10.0,
            flat: true,
            position: [0.0; 3],
            priority: 1,
            hold: false,
        };
        bridge.tick_scheme_chatter(&pool, drawn, now, &mut roll)
    };
    // Без тела на карте звука нет, сколько бы ни прошло, а дедлайн уезжает вперёд.
    for step in 0..50 {
        assert!(!tick(&mut bridge, false, step as f32));
    }
    assert!(bridge.voice_log().is_empty());
    // Тело появилось: ждёт дедлайн, затем говорит.
    let mut spoke_at = Vec::new();
    for step in 0..400 {
        let now = 50.0 + step as f32 * 0.5;
        if tick(&mut bridge, true, now) {
            spoke_at.push(now);
        }
    }
    assert!(
        spoke_at.len() >= 10,
        "за 200 с при периоде 10 с: {spoke_at:?}"
    );
    assert!(
        spoke_at.windows(2).all(|pair| pair[1] - pair[0] >= 8.0),
        "не чаще 0,9 периода: {spoke_at:?}"
    );
    let log = bridge.voice_log();
    assert!(
        log.windows(2).all(|pair| pair[0] != pair[1]),
        "одна и та же запись пула подряд не звучит: {log:?}"
    );
}

/// Пока идёт очередь реплик отряда, плоская болтовня молчит (`this+6 != 0` в `sub_44A820`).
#[test]
fn scheme_chatter_stays_silent_while_the_squad_queue_is_busy() {
    let mut bridge = SoundBridge::default();
    bridge.enqueue_teammate_cue(&SoundCue {
        names: vec!["a/team".to_owned()],
        percent: 100,
    });
    let names = vec!["a/x_01".to_owned()];
    let pool = ChatterPool {
        body: 1,
        scheme: "hero",
        names: &names,
        period: 10.0,
        flat: true,
        position: [0.0; 3],
        priority: 1,
        hold: false,
    };
    let mut roll = || 0.5;
    for step in 0..100 {
        let now = step as f32 * 100.0;
        assert!(
            !bridge.tick_scheme_chatter(&pool, true, now, &mut roll),
            "очередь не пуста — болтовня переносится"
        );
    }
}

/// Звучащая болтовня становится «текущей» репликой банка схемы (`sub_44A820`): приказная реплика приоритета выше перебивает её, а не накладывается.
#[test]
fn scheme_chatter_becomes_the_current_voice_and_a_higher_priority_cue_replaces_it() {
    let mut bridge = SoundBridge::default();
    let names = vec!["hacker/rs_01".to_owned()];
    let pool = ChatterPool {
        body: 1,
        scheme: "Player",
        names: &names,
        period: 10.0,
        flat: true,
        position: [0.0; 3],
        priority: 1,
        hold: false,
    };
    let mut roll = || 0.0;
    // Первый тик только назначает дедлайн (болтовни при входе нет).
    assert!(!bridge.tick_scheme_chatter(&pool, true, 90.0, &mut roll));
    assert!(bridge.tick_scheme_chatter(&pool, true, 100.0, &mut roll));
    assert_eq!(
        bridge.voice_current(1),
        Some(("sounds/units/hacker/rs_01.wav", 1))
    );
    let cue = SoundCue {
        names: vec!["hacker/sel_01".to_owned()],
        percent: 100,
    };
    assert!(bridge.play_body_cue(1, "player", &cue, 5, [0.0; 3], true, false));
    assert_eq!(
        bridge.voice_current(1),
        Some(("sounds/units/hacker/sel_01.wav", 5))
    );
}

/// {ВЫВ} замер владельца: при входе на карту болтовни нет — первый тик назначает дедлайн «не раньше полупериода», даже при самом щедром жребии; потом фраза звучит.
#[test]
fn scheme_chatter_is_silent_right_after_level_entry_then_speaks_at_idle() {
    let mut bridge = SoundBridge::default();
    let names = vec!["hacker/rs_01".to_owned(), "hacker/rs_02".to_owned()];
    let pool = ChatterPool {
        body: 1,
        scheme: "hacker",
        names: &names,
        period: 600.0,
        flat: true,
        position: [0.0; 3],
        priority: 1,
        hold: false,
    };
    let mut roll = || 0.0;
    // Часы мира уже далеко от нуля, как в живой игре.
    let entered = 4000.0;
    let mut spoke = Vec::new();
    for step in 0..(1200 * 4) {
        let now = entered + step as f32 * 0.25;
        if bridge.tick_scheme_chatter(&pool, true, now, &mut roll) {
            spoke.push(now - entered);
        }
    }
    assert!(!spoke.is_empty(), "при долгом простое фраза звучит");
    assert!(spoke[0] > 299.0, "первые полпериода тихо: {spoke:?}");
    assert!(
        spoke.windows(2).all(|pair| pair[1] - pair[0] >= 540.0),
        "одна фраза за период: {spoke:?}"
    );
}

/// {ВЫВ} замер владельца: поверх `say`/сценки болтовня не звучит и откладывается.
#[test]
fn scheme_chatter_is_held_back_by_say_window_or_scene() {
    let mut bridge = SoundBridge::default();
    let names = vec!["job/rs_01".to_owned()];
    let mut pool = ChatterPool {
        body: 1,
        scheme: "job",
        names: &names,
        period: 10.0,
        flat: true,
        position: [0.0; 3],
        priority: 1,
        hold: false,
    };
    let mut roll = || 0.0;
    assert!(!bridge.tick_scheme_chatter(&pool, true, 0.0, &mut roll));
    pool.hold = true;
    for step in 0..1000 {
        assert!(
            !bridge.tick_scheme_chatter(&pool, true, step as f32, &mut roll),
            "во время сценки тихо"
        );
    }
    // Сценка кончилась: дедлайн перенесён, сразу после неё тоже тихо.
    pool.hold = false;
    assert!(!bridge.tick_scheme_chatter(&pool, true, 1000.5, &mut roll));
}

/// {ВЫВ} замер владельца: фразы разных героев не накладываются — два героя с наступившим дедлайном в один тик: говорит один, второй откладывается.
#[test]
fn two_due_heroes_in_one_tick_speak_one_at_a_time() {
    let mut bridge = SoundBridge::default();
    let names_a = vec!["hacker/rs_01".to_owned()];
    let names_b = vec!["job/rs_01".to_owned()];
    let make = |body, scheme, names| ChatterPool {
        body,
        scheme,
        names,
        period: 10.0,
        flat: true,
        position: [0.0; 3],
        priority: 1,
        hold: false,
    };
    let (a, b) = (make(1, "hacker", &names_a), make(2, "job", &names_b));
    let mut roll = || 0.0;
    assert!(!bridge.tick_scheme_chatter(&a, true, 0.0, &mut roll));
    assert!(!bridge.tick_scheme_chatter(&b, true, 0.0, &mut roll));
    let spoke = [
        bridge.tick_scheme_chatter(&a, true, 100.0, &mut roll),
        bridge.tick_scheme_chatter(&b, true, 100.0, &mut roll),
    ];
    assert_eq!(spoke, [true, false], "второй в тот же тик откладывается");
    assert_eq!(bridge.voice_log().len(), 1);
}

/// Длина WAV по заголовку: 16-битное моно на 22050 Гц, 11025 отсчётов — полсекунды. Чужой файл и обрубок без `data` — `None`.
#[test]
fn wav_seconds_reads_the_header_length() {
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&0u32.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&22_050u32.to_le_bytes());
    wav.extend_from_slice(&44_100u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    assert_eq!(wav_seconds(&wav), None, "нет блока data");
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&22_050u32.to_le_bytes());
    wav.extend_from_slice(&[0; 22_050]);
    assert_eq!(wav_seconds(&wav), Some(0.5));
    assert_eq!(wav_seconds(b"not a wav at all"), None);
}

/// Голосовой банк у каждого ТЕЛА свой (`Person+48`, `sub_445BF0`): два тела одной схемы говорят независимо, реплика одного не блокирует и не перебивает другого.
#[test]
fn two_bodies_of_one_scheme_speak_independently() {
    let cue = parse_cue("merc/hurt_01=100%", "").unwrap();
    let mut bridge = SoundBridge::default();
    assert!(bridge.play_body_cue(10, "mercenary", &cue, 90, [0.0; 3], false, false));
    assert!(
        bridge.play_body_cue(11, "mercenary", &cue, 90, [0.0; 3], false, false),
        "равный приоритет у ДРУГОГО тела не заблокирован"
    );
    assert_eq!(bridge.voice_current(10).map(|(_, p)| p), Some(90));
    assert_eq!(bridge.voice_current(11).map(|(_, p)| p), Some(90));
    assert!(
        !bridge.play_body_cue(10, "mercenary", &cue, 90, [0.0; 3], false, false),
        "у того же тела равный по-прежнему молчит"
    );
}

/// Строка журнала `kdr voice:` для реплики тела несёт номер тела, расстояние до слушателя (позиционная) и число звучащих реплик других тел — по ней видно наложение и дальность «фоновых» фраз без замера на слух.
#[test]
fn body_voice_log_line_names_the_body_the_distance_and_the_overlap() {
    let line = body_voice_log_line(
        "guard",
        12,
        "lazy",
        "sounds/units/guard/lazy_03.wav",
        Some(34.4),
        2,
    );
    assert_eq!(
        line,
        "kdrport voice: guard event lazy -> sounds/units/guard/lazy_03.wav [тело #12, до слушателя 34 м, звучат ещё 2]"
    );
    let flat = body_voice_log_line("player", 3, "selection", "x.wav", None, 0);
    assert!(flat.ends_with("[тело #3, плоская, звучат ещё 0]"), "{flat}");
}
