//! VFS узнаёт игру по данным и берёт карту в формате этой игры (`.bsp` у 1.8, `.mllev` у
//! остальных). Установки — диск T7 машины разработчика; нет каталога — он пропускается.
use kdgame::core::game_dir::GameKind;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
use std::path::PathBuf;

const INSTALLS: &[(&str, GameKind, &str)] = &[
    (
        "/Volumes/T7/Games/ParadiseCrackedRemaster",
        GameKind::KdrRemaster,
        "h_house",
    ),
    (
        "/Volumes/T7/Games/ParadiseCrackedRemaster_2.1",
        GameKind::KdrRemaster21,
        "h_house",
    ),
    (
        "/Volumes/T7/Games/PowerOfLawMissions",
        GameKind::PowerOfLaw,
        "pd_5floor",
    ),
    (
        "/Volumes/T7/Games/ParadiseCracked_1.8.0",
        GameKind::PreRemaster18,
        "h_house",
    ),
];

#[test]
fn each_install_reports_its_game_and_finds_maps_in_its_format() {
    for (dir, kind, level) in INSTALLS {
        let root = PathBuf::from(dir);
        if !root.is_dir() {
            eprintln!("нет {dir} — пропуск");
            continue;
        }
        let assets = Assets::with_mod(root, "");
        assert_eq!(assets.game(), *kind, "{dir}");
        assert!(assets.has_level(level), "{dir}: {level}");
        let bytes = assets.level_bytes(level).expect("карта читается");
        let magic = &bytes[..4];
        if *kind == GameKind::PreRemaster18 {
            assert_eq!(magic, b"MSAV", "{dir}: у 1.8 карта .bsp");
        } else {
            assert_ne!(magic, b"MSAV", "{dir}: карта .mllev");
        }
    }
}
