//! Golden `system.cfg` coverage. A representative fixture always runs; the real per-user file is
//! checked when one exists on the machine running the test.
use kdgame::core::config::{config_dir, SystemConfig};

#[test]
fn representative_video_block_matches_boot_defaults_and_overrides() {
    let config = SystemConfig::parse(
        "system.video.driver \"1\"\r\n\
         system.video.device \"2\"\r\n\
         system.video.bpp \"32\"\r\n\
         system.video.freq \"60\"\r\n\
         system.video.windowed \"1\"\r\n\
         system.video.triple \"0\"\r\n",
    );
    let video = config.video();
    assert_eq!(video.driver, 1);
    assert_eq!(video.device, 2);
    assert_eq!(video.bpp, 32);
    assert_eq!(video.freq, 60);
    assert!(video.windowed);
    assert!(!video.triple);
}

/// Without a game root (tests) `SystemConfig::load` falls back to the per-user profile file
/// ([`config_dir`]); a running game keeps its own file in `<game>/kdr_config/` instead.
#[test]
fn real_system_cfg_if_present() {
    let Ok(text) = std::fs::read_to_string(config_dir().join("system.cfg")) else {
        return;
    };
    let video = SystemConfig::parse(&text).video();
    assert!(matches!(video.bpp, 16 | 32), "unexpected bpp {}", video.bpp);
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
