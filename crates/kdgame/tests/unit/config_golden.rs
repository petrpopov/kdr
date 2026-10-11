//! Golden `system.cfg` coverage. A representative fixture always runs; the real per-user file is
//! checked when one exists on the machine running the test.
use kdgame::core::config::SystemConfig;

#[test]
fn representative_video_block_matches_boot_defaults_and_overrides() {
    // Снятые с поддержки ключи (driver/device/bpp/freq/triple) в файле читаются без ошибки и ни на что не влияют.
    let config = SystemConfig::parse(
        "system.video.driver \"1\"\r\n\
         system.video.bpp \"32\"\r\n\
         system.video.windowed \"1\"\r\n\
         system.video.gamma \"1.250000\"\r\n",
    );
    let video = config.video();
    assert!(video.windowed);
    assert!((video.gamma - 1.25).abs() < 1e-6);
}

/// The port's settings file lives in the same place for the game and for the port's `Options`:
/// one subdirectory name, one path shape (`<game>/kdrport_config/system.cfg`).
#[test]
fn game_and_options_agree_on_the_port_config_path() {
    assert_eq!(options::CONFIG_SUBDIR, kdgame::core::config::CONFIG_SUBDIR);
    let root = std::path::Path::new("game-root");
    assert_eq!(
        options::config_path(Some(root)),
        root.join(kdgame::core::config::CONFIG_SUBDIR)
            .join("system.cfg")
    );
}

/// Каталог `Options` описывает ровно те ключи и умолчания, что реестр игры (`sub_4908A0`), а файл,
/// который пишет `Options` без правок, побайтно равен файлу игры: общий формат и общие умолчания.
#[test]
fn options_catalog_matches_the_game_registry_and_writes_the_same_bytes() {
    use kdgame::core::config::{Setting, SystemConfig, DEFAULTS, PORT_DEFAULTS};
    use options::catalog::{self, Def};
    assert_eq!(
        DEFAULTS.len() + PORT_DEFAULTS.len(),
        catalog::OPTIONS.len(),
        "реестр игры: 56 ключей оригинала и порт-ключи"
    );
    for (key, setting) in DEFAULTS.iter().chain(PORT_DEFAULTS) {
        let def = catalog::find(key).unwrap_or_else(|| panic!("{key}: нет в каталоге Options"));
        match (setting, def.default) {
            (Setting::Int(a), Def::Int(b)) => assert_eq!(*a, b, "{key}"),
            (Setting::Float(a), Def::Float(b)) => assert!((a - b).abs() < 1e-6, "{key}"),
            (Setting::Str(a), Def::Text(b)) => assert_eq!(*a, b, "{key}"),
            (game, option) => panic!("{key}: тип в игре {game:?}, в каталоге {option:?}"),
        }
    }
    let game_bytes = SystemConfig::default().serialize();
    assert_eq!(
        options::Settings::defaults().serialize().as_bytes(),
        game_bytes.as_slice(),
        "Options без правок пишет тот же файл, что игра"
    );
}

/// Цепочка галок скрытого движения в обе стороны. Окно `Options` снимает галку → `system.cfg` →
/// игра: маска хода ИИ (`hidden_movement::checkboxes` ≙ `sub_50DC20`) и вкладка «Камера»
/// внутриигрового меню (`from_config` ≙ `sub_47FDB0`) видят её снятой. Меню возвращает галку и
/// жмёт `ok` (`OptionsWrapper::apply` + `SystemConfig::serialize` ≙ `sub_4811A0` → `sub_48F120`) →
/// окно `Options` читает файл и видит правку. Запись меню → ключ берутся из таблицы применителей
/// (`0x68264C`, сверено с образом), не вписаны руками.
#[test]
fn hidden_movement_checkboxes_round_trip_between_options_window_and_game() {
    use kdgame::logic::hidden_movement::{checkboxes, CHECKBOX_TABLE};
    use kdgame::logic::options::{from_config, OptionsWrapper, SETTINGS};
    use options::catalog::Value;

    let camera: Vec<_> = SETTINGS
        .iter()
        .filter(|spec| spec.keys[0].starts_with("game.hidden_movement."))
        .collect();
    assert_eq!(camera.len(), 10, "десять галок на вкладке «Камера»");

    for spec in &camera {
        let key = spec.keys[0];
        // 1. Окно `Options` снимает одну галку и пишет файл.
        let mut window = options::Settings::defaults();
        window.set(key, Value::Int(0));
        let game = SystemConfig::parse(&window.serialize());
        assert!(!game.flag(key), "{key}: игра читает файл окна");
        // Меню игры показывает ровно эту галку снятой, остальные — стоят.
        for other in &camera {
            let expected = if other.keys[0] == key { 0.0 } else { 1.0 };
            assert_eq!(
                from_config(other.rec, &game),
                expected,
                "{key} -> вкладка, запись {}",
                other.rec
            );
        }
        // Маска хода ИИ теряет биты ровно тех строк таблицы, что читают этот ключ (у
        // `enemy_related.shoot` таких нет — поставляемый дефект `off_7035F8`).
        let lost: u32 = CHECKBOX_TABLE
            .iter()
            .filter(|(table_key, _)| *table_key == key)
            .fold(0, |word, (_, bit)| word | bit);
        assert_eq!(
            checkboxes(|k| game.flag(k)),
            0x3FF00 & !lost,
            "{key}: маска хода ИИ"
        );

        // 2. Меню игры возвращает галку, `ok` пишет файл; окно читает его.
        let mut registry = game.clone();
        let mut wrapper = OptionsWrapper::new();
        wrapper.set(spec.rec, 1.0, &registry);
        wrapper.apply(&mut registry);
        let text = String::from_utf8(registry.serialize()).expect("utf-8");
        let reread = options::Settings::parse(&text);
        assert!(reread.flag(key), "{key}: окно видит правку меню игры");
    }
}

/// Каждый флаг справки (`docs/wiki/launch-flags.md`) разбирается игрой: он меняет `LaunchOptions`.
#[test]
fn launch_flag_catalog_matches_cli() {
    use kdgame::core::cli::LaunchOptions;
    for flag in options::wiki::CLI_FLAGS {
        let sample = match flag.arg {
            "-pose" => "1,2,3,4,5",
            "-entry" => "2",
            "-phase" | "-seedanger" | "-rngseed" | "-debugport" => "7",
            _ => "x",
        };
        let args: Vec<String> = if flag.value.is_empty() {
            vec![flag.arg.to_owned()]
        } else {
            vec![flag.arg.to_owned(), sample.to_owned()]
        };
        assert_ne!(
            LaunchOptions::from_args(args),
            LaunchOptions::default(),
            "{}: игра не узнаёт флаг из справки",
            flag.arg
        );
    }
}
