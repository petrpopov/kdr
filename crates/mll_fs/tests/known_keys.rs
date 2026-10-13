//! Таблица [`mll_fs::pak_keys::KNOWN_KEYS`] открывает паки КАЖДОЙ версии игры без пароля: доремастер,
//! Власть Закона 1.64, ремастер, ремастер 2.1 (и промежуточные 1.8.0 / 2.05), включая паки модов.
//! Установки — все заданные переменные `kdr_test_paths` (`KDR_GAME_DIR`, `KDR_REMASTER205_DIR`,
//! `KDR_REMASTER21_DIR`, `KDR_STOCK_DIR`, `KDR_PC18_DIR`) и первое издание `KDR_PC_ORIGINAL_DIR`; ни одной — тест пропускается с
//! сообщением.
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
    let mut installs = kdr_test_paths::installs();
    if let Some(original) =
        kdr_test_paths::var(kdr_test_paths::PC_ORIGINAL_DIR).filter(|path| path.is_dir())
    {
        installs.push((kdr_test_paths::PC_ORIGINAL_DIR, original));
    }
    if installs.is_empty() {
        eprintln!("skip: не задана ни одна установка игры (см. docs/DEVELOPMENT.md)");
        return;
    }
    let mut failed = Vec::new();
    for (name, root) in &installs {
        let mut paks = Vec::new();
        paks_under(root, 2, &mut paks);
        paks.sort();
        assert!(!paks.is_empty(), "no paks under {name}={}", root.display());
        for pak in &paks {
            let shown = pak.strip_prefix(root).unwrap_or(pak).display().to_string();
            match PakReader::open_lazy_known(pak.to_str().unwrap()) {
                Ok(_) => {}
                Err(error) => failed.push(format!("{name}: {shown}: {error}")),
            }
        }
    }
    assert!(
        failed.is_empty(),
        "paks without a known key:\n{}",
        failed.join("\n")
    );
}
