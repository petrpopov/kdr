//! Golden `system.cfg` coverage. A representative fixture always runs; the real file is checked
//! when one has been generated in the mounted game directory.
use kdgame::core::config::SystemConfig;
use std::path::PathBuf;

#[test]
fn representative_video_block_matches_boot_defaults_and_overrides() {
    let config = SystemConfig::parse(
        "system.video.driver 1\n\
         system.video.device 2\n\
         system.video.bpp 32\n\
         system.video.freq 60\n\
         system.video.windowed 1\n\
         system.video.triple 0\n",
    );
    let video = config.video();
    assert_eq!(video.driver, 1);
    assert_eq!(video.device, 2);
    assert_eq!(video.bpp, 32);
    assert_eq!(video.freq, 60);
    assert!(video.windowed);
    assert!(!video.triple);
}

#[test]
fn real_system_cfg_if_present() {
    let base = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    let Ok(text) = std::fs::read_to_string(base.join("system.cfg")) else {
        return;
    };
    let video = SystemConfig::parse(&text).video();
    assert!(matches!(video.bpp, 16 | 32), "unexpected bpp {}", video.bpp);
}
