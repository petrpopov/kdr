use super::testing::{lock_env, unique_scratch_dir};
use super::*;
const SAMPLE: &str = "\
system.video.driver \"0\"\r
system.video.device \"0\"\r
system.video.bpp \"32\"\r
system.video.freq \"60\"\r
system.video.windowed \"1\"\r
system.video.triple \"0\"\r
system.sound.volume \"100\"\r
";
#[test]
fn parses_dotted_keys() {
    let c = SystemConfig::parse(SAMPLE);
    assert_eq!(c.get_int("system.video.bpp"), Some(32));
    assert_eq!(c.get_int("system.video.freq"), Some(60));
    assert_eq!(c.get_bool("system.video.windowed"), Some(true));
    assert_eq!(c.get_bool("system.video.triple"), Some(false));
}
#[test]
fn lightmaps_default_on_and_are_config_gated() {
    // `sub_4908A0` ставит `system.video.lightmaps` в 1.
    assert!(SystemConfig::parse(SAMPLE).video().lightmaps);
    assert!(
        !SystemConfig::parse("system.video.lightmaps \"0\"\r\n")
            .video()
            .lightmaps
    );
    assert!(
        SystemConfig::parse("system.video.lightmaps \"1\"\r\n")
            .video()
            .lightmaps
    );
}

/// Множитель числа частиц. Умолчание `1.0` — то, на чём оригинал работает на практике (экран опций не
/// возвращает значение в поле): `small_flame` даёт `50*1 + 10 = 60` частиц.
#[test]
fn effects_quality_defaults_to_one_and_is_clamped_to_the_slider_range() {
    assert_eq!(SystemConfig::parse("").video().effects_quality, 1.0);
    assert_eq!(
        SystemConfig::parse("system.video.effectsquality \"0.5\"\r\n")
            .video()
            .effects_quality,
        0.5
    );
    assert_eq!(
        SystemConfig::parse("system.video.effectsquality \"9\"\r\n")
            .video()
            .effects_quality,
        EFFECTS_QUALITY_MAX
    );
    assert_eq!(
        SystemConfig::parse("system.video.effectsquality \"-3\"\r\n")
            .video()
            .effects_quality,
        EFFECTS_QUALITY_MIN
    );
}

#[test]
fn typed_video_view() {
    let v = SystemConfig::parse(SAMPLE).video();
    assert!(v.windowed);
    assert!(v.lightmaps);
}
#[test]
fn missing_keys_use_defaults() {
    let v = SystemConfig::parse("").video();
    assert!(v.windowed); // default windowed
    assert_eq!(v.gamma, 0.8); // sub_48FFC0("system.video.gamma", 1061997773 /* 0.8f */)
}
#[test]
fn gamma_default_and_clamp() {
    // `sub_4ACDA0` @ `0x4acda0`: `dword_6F3640 = a3 < 0.5 ? 0.5 : (a3 > 6.0 ? 6.0 : a3)`.
    assert_eq!(SystemConfig::parse(SAMPLE).video().gamma, 0.8);
    assert_eq!(
        SystemConfig::parse("system.video.gamma \"0.1\"\r\n")
            .video()
            .gamma,
        0.5
    );
    assert_eq!(
        SystemConfig::parse("system.video.gamma \"12.0\"\r\n")
            .video()
            .gamma,
        6.0
    );
    assert_eq!(
        SystemConfig::parse("system.video.gamma \"2.0\"\r\n")
            .video()
            .gamma,
        2.0
    );
}
/// Период перестроения тени. `0.1` — умолчание (без `system.cfg`); отрицательное значение
/// зажимается в `0.0`, иначе проверка «пора ли» в `ShadowPass::update` теряет смысл.
#[test]
fn shadow_rate_defaults_to_a_tenth_of_a_second_and_floors_negative_overrides() {
    assert_eq!(SystemConfig::parse("").video().shadow_rate, 0.1);
    assert_eq!(
        SystemConfig::parse("system.video.shadowrate \"0.5\"\r\n")
            .video()
            .shadow_rate,
        0.5
    );
    assert_eq!(
        SystemConfig::parse("system.video.shadowrate \"-3\"\r\n")
            .video()
            .shadow_rate,
        SHADOW_RATE_MIN
    );
}

/// `sub_4908A0` регистрирует 56 ключей без повторов — счёт по потоку инструкций: 46 скалярных и
/// десять `game.hidden_movement.*` (`0x490B2A..0x490BA0`).
#[test]
fn the_config_registry_holds_every_registered_key_exactly_once() {
    assert_eq!(
        DEFAULTS.len(),
        56 - RETIRED_KEYS.len(),
        "56 регистраций оригинала без снятых с поддержки"
    );
    let mut seen: Vec<&str> = DEFAULTS.iter().map(|(key, _)| *key).collect();
    seen.sort_unstable();
    let before = seen.len();
    seen.dedup();
    assert_eq!(before, seen.len(), "a key is registered twice");
}

/// Все десять чекбоксов hidden-movement по умолчанию ВКЛЮЧЕНЫ, поэтому установка без `system.cfg`
/// видит движение ИИ; жёсткий `0` в порте и не давал камере следовать за кем-либо.
///
/// Дизассемблер, не псевдокод: `0x490B2A`, `0x490B36`, `0x490B42`, `0x490B4E`, `0x490B5D`, `0x490B69`,
/// `0x490B75`, `0x490B81`, `0x490B8D`, `0x490B99` — десять `push 1`, каждый с `call 0x48fc80` и своим указателем ключа.
#[test]
fn every_hidden_movement_checkbox_defaults_to_on() {
    let empty = SystemConfig::parse("");
    let keys: Vec<&str> = DEFAULTS
        .iter()
        .map(|(key, _)| *key)
        .filter(|key| key.starts_with("game.hidden_movement."))
        .collect();
    assert_eq!(keys.len(), 10, "ten checkboxes are registered");
    for key in keys {
        assert!(empty.flag(key), "{key} must default to 1, not 0");
    }
}

/// Настройки уровня перенимают только то, что реестр поменял: снятая в меню галка уезжает на
/// следующую карту, а закреплённое снимком (тест, съёмка) и не тронутое игроком остаётся.
#[test]
fn a_level_snapshot_adopts_only_what_the_registry_changed() {
    let mut level = SystemConfig::parse("game.anispeed \"2.000000\"\r\n");
    let seen = SystemConfig::parse("game.anispeed \"1.500000\"\r\n");
    let mut now = seen.clone();
    now.set_int("game.hidden_movement.neutral_related.move", 0);
    level.adopt_changes(&seen, &now);
    assert!(!level.flag("game.hidden_movement.neutral_related.move"));
    assert_eq!(
        level.float("game.anispeed"),
        2.0,
        "не тронутое игроком не затирается"
    );
    // Возврат галки — тоже изменение.
    let back = {
        let mut back = now.clone();
        back.set_int("game.hidden_movement.neutral_related.move", 1);
        back
    };
    level.adopt_changes(&now, &back);
    assert!(level.flag("game.hidden_movement.neutral_related.move"));
}

/// Значение файла важнее умолчания; пропущенный ключ берёт умолчание.
#[test]
fn the_file_is_an_overlay_on_the_registry_not_a_replacement() {
    let cfg = SystemConfig::parse("game.type \"0\"\r\n");
    assert_eq!(cfg.int("game.type"), 0, "the file's value wins");
    assert_eq!(
        cfg.float("game.anispeed"),
        1.5,
        "an omitted key keeps sub_4908A0's default"
    );
    assert_eq!(cfg.text("game.mod"), "");
    assert_eq!(cfg.int("system.video.lightmaps"), 1);
    assert_eq!(cfg.int("system.video.shadowquality"), 6);
}

/// Float-умолчания, прочитанные как операнды `mov dword ptr [esp], <bits>`, а не по Hex-Rays; значения закреплены от ошибки транскрипции.
#[test]
fn the_float_defaults_are_the_literal_instruction_operands() {
    let cfg = SystemConfig::parse("");
    assert_eq!(cfg.float("system.input.sensitivity"), 1.7); // 0x3fd9999a
    assert_eq!(cfg.float("system.video.gamma"), 0.8); // 0x3f4ccccd
    assert_eq!(cfg.float("game.anispeed"), 1.5); // 0x3fc00000
    assert_eq!(cfg.float("game.camera_speed"), 1.5); // 0x3fc00000
    assert_eq!(cfg.float("system.video.shadowrate"), 0.1); // 0x3dcccccd
}

/// `VideoConfig` — типизированный вид реестра, поля не должны расходиться с ним; `windowed` теперь выводится из режима окна порта.
#[test]
fn the_typed_video_view_agrees_with_the_registry() {
    let d = VideoConfig::default();
    assert_eq!(
        registered_default("system.video.gamma"),
        Some(Setting::Float(d.gamma))
    );
    assert_eq!(
        registered_default("system.video.shadowrate"),
        Some(Setting::Float(d.shadow_rate))
    );
    // Оригинал грузится на весь экран (`system.video.windowed` = 0); порт заменил ключ режимом окна, умолчание которого — окно.
    assert_eq!(registered_default("system.video.windowed"), None);
    assert_eq!(registered_default(WINDOW_MODE_KEY), Some(Setting::Int(0)));
    assert!(VideoConfig::default().windowed);
}

/// Пустые строки между записями — просто пробел для `sub_48EFE0`. Синтаксиса комментариев в настоящем
/// токенайзере нет: строка с `;`/`#` — это запись без кавычек, и она ловит тот же разрушительный скан
/// ([`an_entirely_unquoted_file_parses_to_nothing`]).
#[test]
fn blank_lines_between_entries_are_just_skipped_whitespace() {
    let c = SystemConfig::parse("\r\n\r\nsystem.video.bpp \"16\"\r\n\r\n");
    assert_eq!(c.get_int("system.video.bpp"), Some(16));
}

/// `sub_48EFE0` @ `0x48F03D`: токен ключа, упёршийся в конец буфера без завершающего пробела, не восстанавливается.
/// Это особенность КЛЮЧА, не значения: запись `key "value"` без `\r\n` после закрывающей кавычки
/// разбирается; теряется файл, чья последняя строка обрезана до голого ключа.
#[test]
fn loses_the_last_key_when_the_file_has_no_trailing_newline() {
    let cfg = SystemConfig::parse("game.type \"0\"\r\ngame.mod \"Neo\"");
    assert_eq!(
        cfg.int("game.type"),
        0,
        "a well-formed entry survives even with no trailing separator after it"
    );
    assert_eq!(
            cfg.text("game.mod"),
            "Neo",
            "the KEY had a trailing space before its quote, so sub_48EFE0 terminated it fine, and \
             the value's closing quote is found even sitting in the buffer's very last byte -- only \
             the OPENING-quote scan has the len-1 boundary quirk"
        );

    // Обрезаем файл: последняя строка — голый ключ без продолжения.
    let truncated = SystemConfig::parse("game.type \"0\"\r\ngame.mod");
    assert_eq!(
        truncated.int("game.type"),
        0,
        "the earlier, complete entry must still have parsed"
    );
    assert_eq!(
        truncated.text("game.mod"),
        "",
        "sub_48EFE0 never returns a token that ran off the end of the buffer without a \
             terminator, so this key is lost outright and falls through to its registered default"
    );
}

/// `sub_48F080` @ `0x48F0A3`: граница поиска открывающей кавычки `len - 1`, последний байт буфера не проверяется.
#[test]
fn never_finds_an_opening_quote_sitting_in_the_buffers_last_byte() {
    let mut pos = 0usize;
    // Единственная `"` в буфере — последний байт.
    let buf = b"xx\"";
    assert_eq!(
        read_value(buf, &mut pos),
        None,
        "the boundary check bails at len-1 without ever looking at buf[len-1]"
    );
    assert_eq!(pos, buf.len() - 1, "the cursor is left at the boundary");
}

/// Та же особенность на байт раньше: не последняя кавычка находится нормально.
#[test]
fn finds_an_opening_quote_one_byte_before_the_last() {
    let mut pos = 0usize;
    let buf = b"x\"a\"";
    assert_eq!(read_value(buf, &mut pos), Some("a".to_owned()));
}

/// Скан `sub_48F080` разрушителен: неудачное чтение всё равно двигает `*pos`.
#[test]
fn a_failed_value_read_still_advances_the_cursor() {
    let mut pos = 0usize;
    let buf = b"no quotes here at all";
    assert_eq!(read_value(buf, &mut pos), None);
    assert_eq!(
        pos,
        buf.len() - 1,
        "the scan consumed the whole buffer up to the len-1 boundary even though it failed"
    );
}

/// Следствие разрушительного курсора: файл вообще без кавычек разбирается в ничто (так рукотворный
/// 47-байтовый файл `system.video.gamma 1.0` / `system.video.windowed 1` стал пустым конфигом: скан
/// первого значения упирается в конец буфера, следующий `read_key` тоже падает).
#[test]
fn an_entirely_unquoted_file_parses_to_nothing() {
    let cfg = SystemConfig::parse("system.video.gamma 1.0\nsystem.video.windowed 1\n");
    assert!(cfg.get_float("system.video.gamma").is_none());
    assert!(cfg.get_bool("system.video.windowed").is_none());
    assert_eq!(
        cfg.float("system.video.gamma"),
        0.8,
        "falls through to the registered default, same as no file at all"
    );
}

/// Строка без кавычек ВОРУЕТ пару кавычек из следующей: `"0"` от `game.type` несколькими строками ниже
/// уходит ключу `system.video.gamma`, а до `game.type` дело не доходит.
#[test]
fn an_unquoted_line_can_steal_a_later_keys_quoted_value() {
    let cfg =
        SystemConfig::parse("system.video.gamma 1.0\nsystem.video.windowed 1\ngame.type \"0\"\r\n");
    assert!(
        cfg.get_int("game.type").is_none(),
        "game.type's own quoted pair was consumed by system.video.gamma's scan first"
    );
    assert_eq!(
        cfg.get_str("system.video.gamma"),
        Some("0"),
        "the scan reached across two newlines and grabbed game.type's \"0\" instead"
    );
}

// Два писателя реестра (`sub_48FC80` / `sub_48FFC0`).

/// `set_float` без потерь: реестр держит настоящий `float` (узел `Options::XVar`; хранит `sub_48FFC0`), `sub_48F3F0`
/// вернёт его побитно. `0.19999999` не представимо шестью знаками: запись `{:.6}` вернула бы `0.2`.
#[test]
fn set_float_round_trips_exactly_through_get_float() {
    let mut cfg = SystemConfig::default();
    let awkward = 0.19999999_f32;
    cfg.set_float("system.input.sensitivity", awkward);
    assert_eq!(cfg.get_float("system.input.sensitivity"), Some(awkward));
    assert_eq!(cfg.float("system.input.sensitivity"), awkward);
    assert_ne!(
        cfg.get_str("system.input.sensitivity"),
        Some("0.200000"),
        "six-digit rendering is the file format, not the registry"
    );

    // То же для точно представимого значения и для длинного хвоста.
    cfg.set_float("system.video.gamma", 0.26666668);
    assert_eq!(cfg.get_float("system.video.gamma"), Some(0.26666668));
    cfg.set_float("game.anispeed", 5.0);
    assert_eq!(cfg.get_str("game.anispeed"), Some("5"));
    assert_eq!(cfg.float("game.anispeed"), 5.0);
}

/// `sub_48FC80`: int ложится в реестр десятичным, читается любым аксессором и с этого момента ПЕРЕКРЫВАЕТ умолчание.
#[test]
fn set_int_overrides_the_registered_default() {
    let mut cfg = SystemConfig::default();
    assert_eq!(cfg.int("game.marks_on_walls"), 1, "registered default");
    cfg.set_int("game.marks_on_walls", 0);
    assert_eq!(cfg.get_str("game.marks_on_walls"), Some("0"));
    assert_eq!(cfg.int("game.marks_on_walls"), 0);
    assert!(!cfg.flag("game.marks_on_walls"));
    cfg.set_int("system.video.mipmap", -1);
    assert_eq!(cfg.get_int("system.video.mipmap"), Some(-1));
}

/// Писатель пишет ВСЕ ключи, читатель обязан вернуть каждое не-умолчальное значение (по одному ключу
/// каждого типа `Setting`, чтобы откат к умолчанию не прошёл незаметно).
#[test]
fn round_trip_through_serialize_and_parse_preserves_every_registered_key() {
    let original = SystemConfig::parse(
        "game.type \"0\"\r\nsystem.video.gamma \"2.250000\"\r\ngame.mod \"Neo\"\r\n",
    );
    let text = String::from_utf8(original.serialize()).expect("writer output is valid utf8");
    assert!(
        text.ends_with("\r\n"),
        "every line, including the last, ends CRLF"
    );
    let round_tripped = SystemConfig::parse(&text);
    for (key, setting) in DEFAULTS {
        match setting {
            Setting::Int(_) => assert_eq!(
                original.int(key),
                round_tripped.int(key),
                "{key} did not round-trip"
            ),
            Setting::Float(_) => assert!(
                (original.float(key) - round_tripped.float(key)).abs() < 1e-6,
                "{key} did not round-trip: {} vs {}",
                original.float(key),
                round_tripped.float(key)
            ),
            Setting::Str(_) => assert_eq!(
                original.text(key),
                round_tripped.text(key),
                "{key} did not round-trip"
            ),
        }
    }
    assert_eq!(round_tripped.int("game.type"), 0);
    assert_eq!(round_tripped.text("game.mod"), "Neo");
    assert!((round_tripped.float("system.video.gamma") - 2.25).abs() < 1e-6);
}

/// Лексикографический порядок писателя и шесть знаков `%f`.
#[test]
fn serialize_orders_keys_lexicographically_and_formats_floats_to_six_digits() {
    let cfg = SystemConfig::default();
    let text = String::from_utf8(cfg.serialize()).unwrap();
    let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert_eq!(
        lines.len(),
        DEFAULTS.len() + PORT_DEFAULTS.len(),
        "every registered key (the original's and the port's) is written, once each"
    );
    let mut sorted = lines.clone();
    sorted.sort_unstable();
    assert_eq!(
        lines, sorted,
        "the stream is lexicographically ordered by key"
    );
    assert!(
        lines.contains(&"game.anispeed \"1.500000\""),
        "floats format to exactly six digits after the point"
    );
}

/// Запись заблокирована (тесты): [`SystemConfig::save`] оседает в памяти, [`SystemConfig::load`]
/// читает «записанное» оттуда же, диск не тронут.
#[test]
fn save_then_load_round_trips_in_memory_while_writes_are_blocked() {
    let scratch = super::testing::ScratchConfigDir::new("save-load");
    assert!(!writes_enabled(), "тесты не пишут на диск");

    let config = SystemConfig::parse("game.type \"1\"\r\ngame.mod \"Tester\"\r\n");
    config
        .save()
        .expect("blocked save is a no-op that succeeds");
    assert!(scratch
        .saved()
        .is_some_and(|text| text.contains("game.type \"1\"")));

    let loaded = SystemConfig::load();
    assert_eq!(loaded.int("game.type"), 1);
    assert_eq!(loaded.text("game.mod"), "Tester");
    // Писатель пишет все зарегистрированные ключи, не только те, что нёс конфиг сессии.
    assert_eq!(
        loaded.int("system.video.lightmaps"),
        1,
        "an untouched key keeps its default"
    );
}

/// Каталог игры известен — `system.cfg` порта в `<игра>/kdrport_config/`, а настройки ремастера из
/// профиля при первом чтении копируются туда один раз (старый файл остаётся).
#[test]
fn the_port_keeps_its_config_in_the_game_dir_and_migrates_the_profile_once() {
    let _env = lock_env();
    let root = unique_scratch_dir("game-root");
    let profile = unique_scratch_dir("fake-profile");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(profile.join("system.cfg"), "game.type \"5\"\r\n").unwrap();
    // Подмена профиля: `HOME`/`APPDATA`/`XDG_CONFIG_HOME` на временный каталог ради `platform_config_dir`.
    let saved: Vec<_> = ["HOME", "APPDATA", "XDG_CONFIG_HOME"]
        .iter()
        .map(|key| (*key, std::env::var_os(key)))
        .collect();
    let fake_home = unique_scratch_dir("fake-home");
    let profile_dir = {
        std::env::set_var("HOME", &fake_home);
        std::env::set_var("APPDATA", &fake_home);
        std::env::set_var("XDG_CONFIG_HOME", &fake_home);
        profile_config_dir()
    };
    std::fs::create_dir_all(&profile_dir).unwrap();
    std::fs::write(profile_dir.join("system.cfg"), "game.type \"5\"\r\n").unwrap();
    std::fs::create_dir_all(&root).unwrap();

    set_game_root(&root);
    assert_eq!(config_dir(), root.join(CONFIG_SUBDIR));
    // Миграция — запись на диск: включаем её только на время теста (под `lock_env`).
    super::testing::with_writes(|| {
        let first = SystemConfig::load();
        assert_eq!(first.int("game.type"), 5, "настройки ремастера подхвачены");
        assert!(root.join(CONFIG_SUBDIR).join("system.cfg").is_file());
        assert!(
            profile_dir.join("system.cfg").is_file(),
            "старый файл не удалён"
        );
        // Второй запуск: файл порта уже есть — профиль больше не копируется поверх.
        std::fs::write(
            root.join(CONFIG_SUBDIR).join("system.cfg"),
            "game.type \"9\"\r\n",
        )
        .unwrap();
        assert_eq!(SystemConfig::load().int("game.type"), 9);
    });

    *GAME_ROOT.lock().unwrap() = None;
    for (key, value) in saved {
        match value {
            Some(value) => std::env::set_var(key, value),
            None => std::env::remove_var(key),
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&profile);
    let _ = std::fs::remove_dir_all(&fake_home);
}

/// Каталог игры недоступен (нет и создать нельзя) — запасной профильный путь.
#[test]
fn an_unusable_game_dir_falls_back_to_the_profile() {
    let _env = lock_env();
    let blocker = unique_scratch_dir("blocker");
    std::fs::write(&blocker, b"file, not a dir").unwrap();
    set_game_root(&blocker);
    assert_eq!(config_dir(), profile_config_dir());
    *GAME_ROOT.lock().unwrap() = None;
    let _ = std::fs::remove_file(&blocker);
}

/// Нет файла настроек — не отказ: [`SystemConfig::load`] даёт `Self::default()`, как свежая установка.
#[test]
fn load_with_no_file_present_yields_registry_defaults() {
    let _env = lock_env();
    forget_last_saved();
    let root = unique_scratch_dir("no-file-yet");
    std::fs::create_dir_all(&root).unwrap();
    set_game_root(&root);
    let loaded = SystemConfig::load();
    assert_eq!(
        loaded.int("game.type"),
        2,
        "DEFAULT_GAME_TYPE, sub_4908A0's registered value"
    );
    assert_eq!(loaded.float("system.video.gamma"), 0.8);
    *GAME_ROOT.lock().unwrap() = None;
    let _ = std::fs::remove_dir_all(&root);
}

/// Реестр — ОДИН объект на процесс, запись через него видна следующему читателю. [`init_registry`]
/// изолирует тест от профиля разработчика; блокировка [`lock_env`] общая с тестами путей (иначе
/// `registry()` между `set_var`/`remove_var` загрузил бы файл из не того каталога).
#[test]
fn the_settings_registry_is_one_object_that_survives_across_readers() {
    let _env = lock_env();
    init_registry(SystemConfig::parse("game.type \"7\"\r\n"));
    assert_eq!(registry_snapshot().int("game.type"), 7);

    // Писатель берёт блокировку, меняет, отпускает...
    registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_int("game.marks_on_walls", 0);
    // ...и СЛЕДУЮЩИЙ читатель видит запись, а не устаревший клон.
    assert_eq!(
        registry_snapshot().get_str("game.marks_on_walls"),
        Some("0")
    );
    assert_eq!(
        registry_snapshot().int("system.video.lightmaps"),
        1,
        "an untouched key still falls through to sub_4908A0's default"
    );

    // Второй `init_registry` ЗАМЕНЯЕТ содержимое (`OnceLock::set` срабатывает только первый раз).
    init_registry(SystemConfig::parse("game.type \"1\"\r\n"));
    assert_eq!(registry_snapshot().int("game.type"), 1);
    assert_eq!(
        registry_snapshot().get_str("game.marks_on_walls"),
        None,
        "the previous contents were replaced, not merged"
    );
}

/// Настоящий `system.cfg`, снятый с оригинала (`crates/options/tests/data/reference_system.cfg`),
/// разбирается чисто — эталон формата, не самодельная фикстура.
#[test]
fn parses_a_reference_system_cfg_captured_off_the_original() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../options/tests/data/reference_system.cfg");
    let Ok(text) = std::fs::read_to_string(&path) else {
        panic!("{} not present", path.display());
    };
    let cfg = SystemConfig::parse(&text);
    assert_eq!(cfg.int("system.video.width"), 1024);
    assert_eq!(cfg.int("system.video.height"), 768);
    assert_eq!(cfg.int("game.type"), 2);
    assert_eq!(cfg.text("game.mod"), "");
    assert!((cfg.float("game.anispeed") - 3.0).abs() < 1e-6);
    assert!((cfg.float("system.video.gamma") - 1.0).abs() < 1e-6);
}
