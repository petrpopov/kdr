//! Старые сейвы порта `.kdr` (bincode, версия 8) читаются новой сборкой и без потерь переводятся в
//! JSON: модель после «`.kdr` → JSON → разбор» совпадает с моделью из `.kdr`.
//!
//! Файлы — настоящие сейвы владельца из `<игра>/saves/*.kdr`; читаются только байты, сами файлы не
//! трогаются. Каталог можно переопределить `KDR_LEGACY_SAVES`.

use crate::common::game_dir;
use kdgame::logic::saves;
use std::path::PathBuf;

/// Каталог со старыми сейвами: `KDR_LEGACY_SAVES` или `<игра>/saves`.
fn legacy_dir() -> PathBuf {
    std::env::var_os("KDR_LEGACY_SAVES")
        .map(PathBuf::from)
        .unwrap_or_else(|| game_dir().join("saves"))
}

/// Все `.kdr` каталога, по имени.
pub(crate) fn legacy_saves() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(legacy_dir())
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "kdr"))
                // `._имя` — служебные AppleDouble-файлы macOS на внешнем диске, не сейвы.
                .filter(|path| {
                    !path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with("._"))
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

#[test]
fn every_legacy_kdr_save_reads_and_survives_conversion_to_json() {
    let files = legacy_saves();
    if files.is_empty() {
        // Старых сейвов на этой машине нет — проверять нечего; сказать вслух, а не молча пройти.
        eprintln!(
            "нет ни одного .kdr в {} — проверка перевода пропущена",
            legacy_dir().display()
        );
        return;
    }
    for path in files {
        let bytes = std::fs::read(&path).expect("читается");
        let model = saves::from_bytes(&bytes)
            .unwrap_or_else(|error| panic!("{}: старый сейв не читается: {error}", path.display()));
        assert!(
            model
                .entities
                .as_ref()
                .is_some_and(|bodies| !bodies.is_empty()),
            "{}: в сейве нет тел",
            path.display()
        );
        assert!(
            model
                .squad
                .as_ref()
                .is_some_and(|squad| !squad.members.is_empty()),
            "{}: в сейве нет отряда",
            path.display()
        );
        let json = saves::to_json(&model).expect("модель пишется в JSON");
        // `KDR_JSON_OUT=<каталог>` — положить переводы рядом для глаз (ручной перевод старых сейвов).
        if let Some(out) = std::env::var_os("KDR_JSON_OUT") {
            let out = PathBuf::from(out);
            std::fs::create_dir_all(&out).expect("каталог перевода");
            let name = path.with_extension("json");
            let name = name.file_name().expect("имя файла");
            std::fs::write(out.join(name), &json).expect("перевод пишется");
        }
        let back = saves::from_bytes(&json)
            .unwrap_or_else(|error| panic!("{}: JSON не читается: {error}", path.display()));
        assert_eq!(
            back,
            model,
            "{}: перевод в JSON потерял данные",
            path.display()
        );
    }
}
