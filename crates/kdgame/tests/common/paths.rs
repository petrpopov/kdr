//! Пути к данным игры и помощники, общие для тестов `kdgame`: интеграционных
//! (`tests/common/mod.rs`) и внутри крейта (`crate::test_support::paths`, через `#[path]`), поэтому
//! только `std`. Данные — по переменным окружения (умолчание — машина владельца):
//!
//! | переменная      | что                                   | умолчание                                       |
//! |-----------------|---------------------------------------|-------------------------------------------------|
//! | `KDR_GAME_DIR`  | установка «Код Доступа: Рай»          | `/Volumes/T7/Games/ParadiseCrackedRemaster`     |
//! | `KDR_STOCK_DIR` | сток 1.64 «Власть Закона: Перехват»   | `/Volumes/T7/Games/PowerOfLawMissions`          |
//! | `KDR_MAPS`      | каталог `.mllev`                      | `<KDR_GAME_DIR>/Data_unpacked/kdr_maps/Maps`    |
//! | `KDR_MODELS`    | каталог `.grid`                       | `<KDR_GAME_DIR>/Data_unpacked/kdr_maps/Models`  |
//!
//! Тесты с данными — в слоях `scene`/`corpus`/`gpu` (features, `tests/README.md`); без данных такой
//! тест ПАДАЕТ с понятным сообщением ([`corpus_available`]), а не проходит молча.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// Где лежит установка игры у владельца, если `KDR_GAME_DIR` не задан.
const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
/// Где лежит сток 1.64, если `KDR_STOCK_DIR` не задан.
const DEFAULT_STOCK_DIR: &str = "/Volumes/T7/Games/PowerOfLawMissions";

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// Корень установки игры: `KDR_GAME_DIR` или умолчание.
///
/// Установки нет — паника с понятным сообщением ([`corpus_available`]): тест, которому нужна
/// игра, не должен «проходить» без неё. Поэтому тесты без данных `game_dir()` не зовут.
pub fn game_dir() -> PathBuf {
    let base = env_path("KDR_GAME_DIR").unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR));
    corpus_available(&base);
    base
}

/// [`game_dir`] без паники: `None`, если установки нет (для помощников, которые обязаны
/// работать и в слое без данных).
pub fn try_game_dir() -> Option<PathBuf> {
    let base = env_path("KDR_GAME_DIR").unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR));
    base.join("Data_unpacked/kdr_maps/Maps")
        .is_dir()
        .then_some(base)
}

/// Корень стока 1.64 (для сравнения с модом): `KDR_STOCK_DIR` или умолчание.
pub fn stock_dir() -> PathBuf {
    env_path("KDR_STOCK_DIR").unwrap_or_else(|| PathBuf::from(DEFAULT_STOCK_DIR))
}

/// Каталог карт `.mllev`: `KDR_MAPS` или `<игра>/Data_unpacked/kdr_maps/Maps`.
pub fn maps_dir() -> PathBuf {
    env_path("KDR_MAPS").unwrap_or_else(|| game_dir().join("Data_unpacked/kdr_maps/Maps"))
}

/// Каталог гридов `.grid`: `KDR_MODELS` или `<игра>/Data_unpacked/kdr_maps/Models`.
pub fn models_dir() -> PathBuf {
    env_path("KDR_MODELS").unwrap_or_else(|| game_dir().join("Data_unpacked/kdr_maps/Models"))
}

/// Есть ли под `base` распакованные данные игры. Всегда `true` или паника: слой тестов, которому
/// нужны данные, не имеет права «пройти» без них.
///
/// # Panics
/// Если `base` не похож на установку игры.
pub fn corpus_available(base: &Path) -> bool {
    let looks_like_install = base.join("Data_unpacked/kdr_maps/Maps").is_dir();
    assert!(
        looks_like_install,
        "нет данных игры в {base:?} (нет Data_unpacked/kdr_maps/Maps). Тесты слоёв scene/corpus/gpu \
         читают настоящую установку: задайте KDR_GAME_DIR или не включайте эти слои \
         (см. crates/kdgame/tests/README.md)"
    );
    true
}

/// То же, что [`game_dir`] (оставлено под прежним именем для мест, где оно уже звучит).
pub fn require_game_dir() -> PathBuf {
    game_dir()
}

/// Золотая таблица оракула `oracle/gold/<name>` как строки-ячейки: комментарии (`#`) и
/// пустые строки выброшены, строка заголовка пропущена.
pub fn gold(name: &str) -> Vec<Vec<String>> {
    gold_text(name)
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .skip(1) // шапка колонок
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

/// Золотая таблица как есть.
pub fn gold_text(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("oracle/gold")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("нет золотой таблицы {}: {error}", path.display()))
}

/// `f32` из шестнадцатеричного узора бит (так оракул пишет числа, чтобы не терять ни бита).
pub fn f32_from_hex(text: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(text, 16).expect("шестнадцатеричный узор f32"))
}

/// Распакованный каталог данных: `KDR_DATA_UNPACKED` или `<игра>/Data_unpacked`.
pub fn data_unpacked_dir() -> PathBuf {
    env_path("KDR_DATA_UNPACKED").unwrap_or_else(|| game_dir().join("Data_unpacked"))
}

/// Перекодированы ли ролики игры в `.h264`/`.ogg` (`tools/transcode_videos.sh`): это шаг
/// установки порта, а не часть поставки игры, — в свежей распаковке (например, 2.05) их нет.
/// `false` — печатает, почему тест пропущен.
pub fn transcoded_videos_available() -> bool {
    let base = game_dir();
    let ready = [
        "Video/episode2.h264",
        "Video/episode2.ogg",
        "binks-kdr/bink1.h264",
    ]
    .iter()
    .all(|relative| base.join(relative).is_file());
    if !ready {
        eprintln!(
            "skip: в {} нет перекодированных роликов (запустите tools/transcode_videos.sh)",
            base.display()
        );
    }
    ready
}
