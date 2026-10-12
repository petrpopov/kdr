//! Таблица [`mll_fs::pak_keys::KNOWN_KEYS`] открывает паки КАЖДОЙ версии игры без пароля: доремастер,
//! Власть Закона 1.64, ремастер, ремастер 2.1 (и промежуточные 1.8.0 / 2.05), включая паки модов.
//! Корень с версиями — `KDR_GAMES_ROOT` (по умолчанию том T7); нет тома — тест молча пропускается.
use mll_fs::pak::PakReader;
use std::path::{Path, PathBuf};

fn paks_under(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("._") {
            continue; // служебные файлы macOS рядом с настоящими
        }
        if path.is_dir() && depth > 0 {
            paks_under(&path, depth - 1, out);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pak"))
        {
            out.push(path);
        }
    }
}

#[test]
fn known_keys_open_every_game_version() {
    let root = PathBuf::from(
        std::env::var("KDR_GAMES_ROOT").unwrap_or_else(|_| "/Volumes/T7/Games".to_owned()),
    );
    if !root.is_dir() {
        eprintln!("skip: no game versions at {}", root.display());
        return;
    }
    let mut paks = Vec::new();
    paks_under(&root, 3, &mut paks);
    paks.sort();
    assert!(!paks.is_empty(), "no paks under {}", root.display());
    let mut failed = Vec::new();
    for pak in &paks {
        let shown = pak.strip_prefix(&root).unwrap_or(pak).display().to_string();
        match PakReader::open_lazy_known(pak.to_str().unwrap()) {
            Ok(_) => {}
            Err(error) => failed.push(format!("{shown}: {error}")),
        }
    }
    assert!(
        failed.is_empty(),
        "paks without a known key:\n{}",
        failed.join("\n")
    );
}
