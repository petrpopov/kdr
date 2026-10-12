//! Слой `kdrport_update/kdr/` из репозитория: картинки «Помощника» лежат в исходном дереве, копируются рядом с игрой и читаются обычным VFS (приоритет — `docs/data-priority.md`). Корень игры здесь — временный каталог с копией настоящего `kdrport_update/` из репозитория, а не каталог владельца.

use kdgame::data::Assets;
use std::path::{Path, PathBuf};

fn repo_update_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../kdrport_update")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn the_helper_pictures_shipped_in_kdr_update_resolve_through_the_vfs() {
    let root = std::env::temp_dir().join(format!("kdr-update-pics-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Data")).unwrap();
    // Распакованный КДР: игра узнаётся по карте, ей подключается `kdrport_update/kdr/`.
    std::fs::create_dir_all(root.join("Maps")).unwrap();
    std::fs::write(root.join("Maps/h_house.mllev"), b"").unwrap();
    copy_dir(&repo_update_dir(), &root.join("kdrport_update"));
    let assets = Assets::with_mod(root.clone(), "");
    assert_eq!(assets.game(), kdgame::core::game_dir::GameKind::KdrRemaster);
    let mut wanted: Vec<String> = (0..=6)
        .map(|n| format!("Pictures/Interface/HelperScreen/Images/help_{n}.tga"))
        .collect();
    wanted.push("Pictures/Interface/HelperScreen/help_ok_n.tga".to_owned());
    wanted.push("Pictures/Interface/HelperScreen/help_ok_p.tga".to_owned());
    for logical in &wanted {
        let bytes = assets
            .read_bytes(logical)
            .unwrap_or_else(|| panic!("{logical} не найден через VFS"));
        // Заголовок TGA: тип 2 (несжатый truecolor) или 10 (RLE); размер больше заголовка.
        assert!(bytes.len() > 18, "{logical}: слишком короткий");
        assert!(
            matches!(bytes[2], 2 | 10),
            "{logical}: не TGA ({})",
            bytes[2]
        );
        // Путь работает и в регистре, которым пользуется сцена (`Images` / `images`).
        assert!(assets.read_bytes(&logical.to_lowercase()).is_some());
    }
    let _ = std::fs::remove_dir_all(&root);
}
