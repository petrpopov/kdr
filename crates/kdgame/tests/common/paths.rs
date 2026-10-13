//! Пути к данным игры и помощники, общие для тестов `kdgame`: интеграционных
//! (`tests/common/mod.rs`) и внутри крейта (`crate::test_support::paths`, через `#[path]`).
//! Данные — ТОЛЬКО по переменным окружения, имена определены в одном месте — крейт
//! `kdr_test_paths` (`crates/test_paths`); умолчаний-путей машины нет (`docs/DEVELOPMENT.md`):
//!
//! | переменная            | что                                                   |
//! |-----------------------|-------------------------------------------------------|
//! | `KDR_GAME_DIR`        | установка «Код Доступа: Рай», если задана явно        |
//! | `KDR_REMASTER_DIR`    | то же, если `KDR_GAME_DIR` не задан (так — в `[env]`) |
//! | `KDR_REMASTER205_DIR` | ремастер 2.05                                         |
//! | `KDR_REMASTER21_DIR`  | ремастер 2.1                                          |
//! | `KDR_STOCK_DIR`       | сток 1.64 «Власть Закона: Полицейские истории»        |
//! | `KDR_PC18_DIR`        | «Код Доступа: Рай» 1.8.0 до ремастера                 |
//! | `KDR_MAPS`            | каталог `.mllev` (умолч. `<KDR_GAME_DIR>/Data_unpacked/kdr_maps/Maps`)   |
//! | `KDR_MODELS`          | каталог `.grid` (умолч. `<KDR_GAME_DIR>/Data_unpacked/kdr_maps/Models`)  |
//!
//! Тесты с данными — в слоях `scene`/`corpus`/`gpu` (features, `tests/README.md`); без
//! `KDR_GAME_DIR`/`KDR_REMASTER_DIR` такой тест ПАДАЕТ с понятным сообщением ([`corpus_available`]), а не проходит
//! молча. Другие установки (2.05, 2.1, ВЗ, 1.8) — по желанию: нет — тест пропускается с
//! сообщением.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

fn env_path(name: &str) -> Option<PathBuf> {
    kdr_test_paths::var(name)
}

/// Корень установки игры: `KDR_GAME_DIR`, иначе `KDR_REMASTER_DIR`.
///
/// Переменной или установки нет — паника с понятным сообщением ([`corpus_available`]): тест,
/// которому нужна игра, не должен «проходить» без неё. Поэтому тесты без данных `game_dir()` не
/// зовут.
pub fn game_dir() -> PathBuf {
    let Some(base) = env_path(kdr_test_paths::GAME_DIR) else {
        panic!(
            "не заданы ни KDR_GAME_DIR, ни KDR_REMASTER_DIR. Тесты слоёв scene/corpus/gpu читают \
             настоящую установку игры: задайте KDR_REMASTER_DIR в .cargo/config.toml вне \
             репозитория (или KDR_GAME_DIR в окружении, см. docs/DEVELOPMENT.md) или не \
             включайте эти слои"
        );
    };
    corpus_available(&base);
    base
}

/// [`game_dir`] без паники: `None`, если переменной или установки нет (для помощников, которые
/// обязаны работать и в слое без данных).
pub fn try_game_dir() -> Option<PathBuf> {
    env_path(kdr_test_paths::GAME_DIR)
        .filter(|base| base.join("Data_unpacked/kdr_maps/Maps").is_dir())
}

/// Сток 1.64 «Власти Закона» (`KDR_STOCK_DIR`); нет — `None` и строка «skip» в лог.
pub fn stock_dir() -> Option<PathBuf> {
    kdr_test_paths::stock_dir()
}

/// КДР 1.8.0 до ремастера (`KDR_PC18_DIR`); нет — `None` и строка «skip» в лог.
pub fn pc18_dir() -> Option<PathBuf> {
    kdr_test_paths::pc18_dir()
}

/// Ремастер 2.05 (`KDR_REMASTER205_DIR`); нет — `None` и строка «skip» в лог.
pub fn remaster205_dir() -> Option<PathBuf> {
    kdr_test_paths::remaster205_dir()
}

/// Ремастер 2.1 (`KDR_REMASTER21_DIR`); нет — `None` и строка «skip» в лог.
pub fn remaster21_dir() -> Option<PathBuf> {
    kdr_test_paths::remaster21_dir()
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

/// Есть ли в каталоге игры её ролики `.bik` (сюжетный `episode2` и петля меню `bink1`). Порт
/// играет их напрямую (крейт `bink`), перекодировка больше не нужна; ролики есть в любой
/// установке КДР, `false` — только у неполного каталога (печатает, почему тест пропущен).
pub fn films_available() -> bool {
    let base = game_dir();
    let ready = ["Video/episode2.bik", "binks-kdr/bink1.bik"]
        .iter()
        .all(|relative| base.join(relative).is_file());
    if !ready {
        eprintln!("skip: в {} нет роликов .bik игры", base.display());
    }
    ready
}
