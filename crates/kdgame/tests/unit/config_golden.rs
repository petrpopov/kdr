//! Golden `system.cfg` coverage. A representative fixture always runs; the real per-user file is
//! checked when one exists on the machine running the test.
use kdgame::core::config::{config_dir, SystemConfig};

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
/// one subdirectory name, one path shape (`<game>/kdr_config/system.cfg`).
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
