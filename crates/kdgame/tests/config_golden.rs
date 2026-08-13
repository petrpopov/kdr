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

/// `SystemConfig::load` reads `%APPDATA%\KDRemaster\system.cfg` (or its per-platform translation,
/// [`config_dir`]) -- never the game's install directory. On a machine that happens to have that
/// per-user file already (e.g. one that has actually run `kdgame.exe`/`Options.exe`), it must parse
/// to a sane `bpp`; on every other machine (CI, a fresh checkout) this is a no-op.
#[test]
fn real_system_cfg_if_present() {
    let Ok(text) = std::fs::read_to_string(config_dir().join("system.cfg")) else {
        return;
    };
    let video = SystemConfig::parse(&text).video();
    assert!(matches!(video.bpp, 16 | 32), "unexpected bpp {}", video.bpp);
}
