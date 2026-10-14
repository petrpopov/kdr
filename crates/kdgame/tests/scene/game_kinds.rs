//! VFS узнаёт игру по данным и берёт карту в формате этой игры (`.bsp` у 1.8, `.mllev` у
//! остальных). Установки — по переменным окружения (`kdr_test_paths`); нет переменной или каталога —
//! установка пропускается.
use kdgame::core::game_dir::GameKind;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
use std::path::PathBuf;

/// Переменная, игры, которыми установка может оказаться (под ремастером — любая его версия), и карта.
const INSTALLS: &[(&str, &[GameKind], &str)] = &[
    (
        kdr_test_paths::GAME_DIR,
        &[GameKind::KdrRemaster, GameKind::KdrRemaster21],
        "h_house",
    ),
    (
        kdr_test_paths::STOCK_DIR,
        &[GameKind::PowerOfLaw],
        "pd_5floor",
    ),
    (
        kdr_test_paths::PC18_DIR,
        &[GameKind::PreRemaster18],
        "h_house",
    ),
];

#[test]
fn each_install_reports_its_game_and_finds_maps_in_its_format() {
    for (var, kinds, level) in INSTALLS {
        let Some(root) = kdr_test_paths::dir(var) else {
            continue;
        };
        let dir = root.display().to_string();
        let assets = Assets::with_mod(root, "");
        let kind = assets.game();
        assert!(kinds.contains(&kind), "{dir}: {kind:?}");
        assert!(assets.has_level(level), "{dir}: {level}");
        let bytes = assets.level_bytes(level).expect("карта читается");
        let magic = &bytes[..4];
        if kind == GameKind::PreRemaster18 {
            assert_eq!(magic, b"MSAV", "{dir}: у 1.8 карта .bsp");
        } else {
            assert_ne!(magic, b"MSAV", "{dir}: карта .mllev");
        }
    }
}

/// 1.8 + `kdrport_update/pc18/` из репозитория: таблицы ремастера, которых у 1.8 нет, видны
/// (стартовый уровень `h_house`, как зашито в `game.exe` `sub_4D4000`); правки КДР из `kdr/` — нет.
#[test]
fn preremaster_gets_the_pc18_data_layer_only() {
    let Some(root) = crate::common::pc18_dir() else {
        return;
    };
    let update = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../kdrport_update");
    let plain = Assets::with_mod(root.clone(), "");
    let assets = Assets::with_update_dirs(root, "", &[update]);
    assert!(
        plain.read_bytes("scripts/pol/unit_inv.txt").is_none(),
        "у 1.8 своего нет"
    );
    for logical in [
        "scripts/pol/unit_inv.txt",
        "scripts/camera.txt",
        "scripts/grenade.txt",
        "scripts/loadprogress.txt",
        "scripts/progress.txt",
    ] {
        assert!(assets.read_bytes(logical).is_some(), "{logical}");
    }
    assert_eq!(assets.start_level().unwrap(), "h_house");
    assert!(assets.read_bytes("scripts/acts/__sys.act").is_none());
    assert!(assets
        .read_bytes("scripts/acts/zzz_kdr_patches.act")
        .is_none());
}

/// 1.8: файл, который есть и в основном паке, и в обновлении, берётся из обновления —
/// `scripts/effects/3deffects.txt` из `upd1_08`, `scripts/logic/armors.txt` из `upd1_04`.
#[test]
fn preremaster_updates_win_over_the_base_paks() {
    let Some(root) = crate::common::pc18_dir() else {
        return;
    };
    let assets = Assets::with_mod(root.clone(), "");
    for (pak, logical) in [
        ("upd1_08.pak", "scripts/effects/3deffects.txt"),
        ("upd1_04.pak", "scripts/logic/armors.txt"),
    ] {
        let path = root.join("data").join(pak);
        let reader = mll_fs::PakReader::open_file_known(path.to_str().unwrap()).unwrap();
        let name = reader
            .entries()
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(logical))
            .map(|e| e.name.clone())
            .expect("запись в обновлении");
        let expected = reader.read(&name).unwrap();
        assert_eq!(
            assets.read_bytes(logical).as_deref(),
            Some(expected.as_slice()),
            "{logical} должен идти из {pak}"
        );
    }
}
