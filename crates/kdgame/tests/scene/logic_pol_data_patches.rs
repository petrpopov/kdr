//! Исправления данных КДР во внешнем слое `kdrport_update/kdr/Scripts/acts/` на НАСТОЯЩИХ паках:
//! `__sys.act` (полная замена) и добавочный `zzz_kdr_patches.act`. Итоговые байты сверены с
//! золотом (хеш FNV-1a 64), снятым с прежних вшитых правок до их удаления; кампания грузится без
//! висячих ссылок, а старые сейвы читаются (форма реестра без добавочного файла прежняя).

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::logic::pol::runtime::PolRuntime;
use std::path::PathBuf;

const SYS_ACT: &str = "Scripts/acts/__sys.act";
const APPENDED_ACT: &str = "Scripts/acts/zzz_kdr_patches.act";
/// FNV-1a 64 итогового `__sys.act` (оригинал из `kdr_scripts.pak` + 13 замен) и добавочного файла.
const SYS_ACT_GOLDEN: u64 = 0xc282_3485_35b3_bf81;
const APPENDED_GOLDEN: u64 = 0xcc6c_5327_b0a8_c3f9;

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn repo_update_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../kdrport_update")
}

/// Игра без `kdrport_update` (оригинал из паков) и с ним (как у игрока).
fn assets_pair() -> (Assets, Assets) {
    let base = game_dir();
    let without = Assets::with_mod(base.clone(), "");
    let with = Assets::with_update_dirs(base, "", &[repo_update_dir()]);
    (without, with)
}

#[test]
fn external_layer_gives_the_golden_bytes_of_the_old_embedded_patches() {
    if game_dir().join("kdrport_update").is_dir() {
        kdgame::testkit::skip::no_data("в каталоге игры стоит свой kdrport_update");
        return;
    }
    let (without, with) = assets_pair();
    let original = without.read_bytes(SYS_ACT).expect("__sys.act в паках");
    let patched = with
        .read_bytes(SYS_ACT)
        .expect("__sys.act через kdrport_update");
    assert_ne!(original, patched);
    let text = String::from_utf8_lossy(&patched);
    for hero in ["jerom", "tony", "job"] {
        for part in ["a", "b"] {
            assert!(
                text.contains(&format!(
                    ": inc(prison_scene_played) & prison_{hero}_act_{part} & inc(prison_storm_started)"
                )),
                "{hero}/{part}"
            );
        }
    }
    assert_eq!(text.matches("prison_scene_played = 0").count(), 6);
    assert!(!String::from_utf8_lossy(&original).contains("prison_scene_played"));
    let appended = with.read_bytes(APPENDED_ACT).expect("добавочный файл");
    assert_eq!(fnv(&patched), SYS_ACT_GOLDEN, "__sys.act");
    assert_eq!(fnv(&appended), APPENDED_GOLDEN, "zzz_kdr_patches.act");
    assert!(without.read_bytes(APPENDED_ACT).is_none());
}

#[test]
fn campaign_loads_with_the_external_patches_and_without_them() {
    if game_dir().join("kdrport_update").is_dir() {
        kdgame::testkit::skip::no_data("в каталоге игры стоит свой kdrport_update");
        return;
    }
    let (without, with) = assets_pair();
    let runtime = PolRuntime::load(&with);
    assert_eq!(runtime.counter("prison_scene_played"), Some(0));
    assert_eq!(runtime.stats().unresolved, 0, "{:?}", runtime.stats());
    for trigger in [
        "prison_door_entr_01_reopen",
        "prison_door_entrance02_reopen",
        "prison_door_enterbig_reopen",
    ] {
        assert!(
            runtime.registry().trigger_by_name(trigger).is_some(),
            "добавочный триггер {trigger} собран"
        );
    }
    // Без слоя игра работает на исходных данных: правок нет, ничего не падает.
    let plain = PolRuntime::load(&without);
    assert_eq!(plain.counter("prison_scene_played"), None);
    assert!(plain
        .registry()
        .trigger_by_name("prison_door_entr_01_reopen")
        .is_none());
    // Счёт файлов — про поставку, добавочный в нём не участвует.
    assert_eq!(runtime.stats().files_found, plain.stats().files_found);
}
