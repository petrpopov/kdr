//! Где лежат данные игр для тестов, примеров и харнесса — ЕДИНСТВЕННОЕ место, где названы
//! переменные окружения. Умолчаний нет: путей машины разработчика в репозитории быть не должно.
//! Значения задаёт разработчик — в окружении или в `.cargo/config.toml` секцией `[env]` вне
//! репозитория (у владельца — в родительском каталоге, см. `docs/DEVELOPMENT.md`).
//!
//! Основная установка — `KDR_GAME_DIR`, если он задан ЯВНО, иначе `KDR_REMASTER_DIR`. Сам
//! `KDR_GAME_DIR` в `[env]` класть нельзя: cargo подставил бы его и в `cargo run` игры и окна
//! настроек, и он перебил бы установку, выбранную в окне. Поэтому в файле — `KDR_REMASTER_DIR`.
//!
//! | переменная            | что                                                   |
//! |-----------------------|-------------------------------------------------------|
//! | `KDR_GAME_DIR`        | основная установка, если задана явно (как у игры)     |
//! | `KDR_REMASTER_DIR`    | «Код Доступа: Рай» ремастер — основная по умолчанию   |
//! | `KDR_REMASTER205_DIR` | ремастер 2.05                                         |
//! | `KDR_REMASTER21_DIR`  | ремастер 2.1 (движок пересобран)                      |
//! | `KDR_STOCK_DIR`       | «Власть Закона: Полицейские истории» 1.64 (сток)      |
//! | `KDR_PC18_DIR`        | «Код Доступа: Рай» 1.8.0 до ремастера                 |
//! | `KDR_PC_ORIGINAL_DIR` | «Код Доступа: Рай» первого издания (2002)             |
//! | `KDR_RECON_DIR`       | корпус декомпиляции (приватный репозиторий kdr-recon) |
//!
//! Нет переменной или папки — помощники `*_dir()` печатают, почему тест пропущен, и отдают
//! `None`.

#![forbid(unsafe_code)]

use std::path::PathBuf;

/// Основная установка, заданная явно (та же переменная, что читает игра). Через [`var`] и
/// остальные помощники имя `GAME_DIR` означает «`KDR_GAME_DIR`, иначе `KDR_REMASTER_DIR`».
pub const GAME_DIR: &str = "KDR_GAME_DIR";
/// «Код Доступа: Рай» ремастер — основная установка, если `KDR_GAME_DIR` не задан.
pub const REMASTER_DIR: &str = "KDR_REMASTER_DIR";
/// Ремастер 2.05.
pub const REMASTER205_DIR: &str = "KDR_REMASTER205_DIR";
/// Ремастер 2.1.
pub const REMASTER21_DIR: &str = "KDR_REMASTER21_DIR";
/// «Власть Закона: Полицейские истории» 1.64 (сток).
pub const STOCK_DIR: &str = "KDR_STOCK_DIR";
/// «Код Доступа: Рай» 1.8.0 до ремастера.
pub const PC18_DIR: &str = "KDR_PC18_DIR";
/// «Код Доступа: Рай» первого издания (2002): только проверка ключей паков, в [`INSTALLS`] не
/// входит (порт эту версию не запускает).
pub const PC_ORIGINAL_DIR: &str = "KDR_PC_ORIGINAL_DIR";
/// Корпус декомпиляции (kdr-recon).
pub const RECON_DIR: &str = "KDR_RECON_DIR";

/// Все установки игр: имя переменной и что в ней.
pub const INSTALLS: [(&str, &str); 5] = [
    (GAME_DIR, "«Код Доступа: Рай» ремастер"),
    (REMASTER205_DIR, "ремастер 2.05"),
    (REMASTER21_DIR, "ремастер 2.1"),
    (STOCK_DIR, "«Власть Закона» 1.64"),
    (PC18_DIR, "«Код Доступа: Рай» 1.8.0"),
];

fn raw(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Значение переменной как путь; пустое считается незаданным. Без проверки папки и без печати.
/// Для [`GAME_DIR`] — `KDR_GAME_DIR`, иначе `KDR_REMASTER_DIR`.
#[must_use]
pub fn var(name: &str) -> Option<PathBuf> {
    if name == GAME_DIR {
        return raw(GAME_DIR).or_else(|| raw(REMASTER_DIR));
    }
    raw(name)
}

/// Как назвать переменную в сообщении о пропуске.
fn shown(name: &str) -> String {
    if name == GAME_DIR {
        format!("{GAME_DIR} (или {REMASTER_DIR})")
    } else {
        name.to_owned()
    }
}

/// Основная установка для примеров и утилит: [`var`]`(GAME_DIR)`.
///
/// # Panics
/// Если не заданы ни `KDR_GAME_DIR`, ни `KDR_REMASTER_DIR`.
#[must_use]
pub fn require_game_dir() -> PathBuf {
    var(GAME_DIR).unwrap_or_else(|| {
        panic!("задайте {GAME_DIR} или {REMASTER_DIR} — папка игры (см. docs/DEVELOPMENT.md)")
    })
}

/// Папка из переменной `name`, если переменная задана и папка есть. Иначе печатает причину
/// пропуска (`skip: ...`) и отдаёт `None`.
#[must_use]
pub fn dir(name: &str) -> Option<PathBuf> {
    match var(name) {
        None => {
            let name = shown(name);
            eprintln!("skip: переменная {name} не задана (путь к данным, см. docs/DEVELOPMENT.md)");
            None
        }
        Some(path) if !path.is_dir() => {
            eprintln!("skip: {name}={} — папки нет", path.display());
            None
        }
        Some(path) => Some(path),
    }
}

/// Подкаталог основной установки: переменная `override_var` (если задана), иначе
/// `<основная установка>/<sub>`. Ни того, ни другого — печатает причину пропуска и отдаёт `None`.
/// Существование каталога не проверяется: тест сам решает, чего ему не хватает.
#[must_use]
pub fn game_subdir(override_var: &str, sub: &str) -> Option<PathBuf> {
    let found = var(override_var).or_else(|| var(GAME_DIR).map(|game| game.join(sub)));
    if found.is_none() {
        eprintln!(
            "skip: не заданы ни {override_var}, ни {GAME_DIR}/{REMASTER_DIR} (путь к данным, см. docs/DEVELOPMENT.md)"
        );
    }
    found
}

/// Основная установка КДР (`KDR_GAME_DIR`).
#[must_use]
pub fn game_dir() -> Option<PathBuf> {
    dir(GAME_DIR)
}

/// Ремастер 2.05 (`KDR_REMASTER205_DIR`).
#[must_use]
pub fn remaster205_dir() -> Option<PathBuf> {
    dir(REMASTER205_DIR)
}

/// Ремастер 2.1 (`KDR_REMASTER21_DIR`).
#[must_use]
pub fn remaster21_dir() -> Option<PathBuf> {
    dir(REMASTER21_DIR)
}

/// Сток «Власти Закона» 1.64 (`KDR_STOCK_DIR`).
#[must_use]
pub fn stock_dir() -> Option<PathBuf> {
    dir(STOCK_DIR)
}

/// КДР 1.8.0 до ремастера (`KDR_PC18_DIR`).
#[must_use]
pub fn pc18_dir() -> Option<PathBuf> {
    dir(PC18_DIR)
}

/// Корпус декомпиляции (`KDR_RECON_DIR`).
#[must_use]
pub fn recon_dir() -> Option<PathBuf> {
    dir(RECON_DIR)
}

/// Все заданные и существующие установки игр (без повторов), с именем переменной. Незаданные
/// молча пропускаются: перебор «что есть на машине».
#[must_use]
pub fn installs() -> Vec<(&'static str, PathBuf)> {
    let mut out: Vec<(&'static str, PathBuf)> = Vec::new();
    for (name, _) in INSTALLS {
        if let Some(path) = var(name).filter(|path| path.is_dir()) {
            if !out.iter().any(|(_, seen)| *seen == path) {
                out.push((name, path));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_distinct_and_prefixed() {
        let mut names: Vec<&str> = INSTALLS.iter().map(|(name, _)| *name).collect();
        names.push(RECON_DIR);
        names.push(REMASTER_DIR);
        names.push(PC_ORIGINAL_DIR);
        for name in &names {
            assert!(name.starts_with("KDR_") && name.ends_with("_DIR"), "{name}");
        }
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    #[test]
    fn an_unset_variable_is_none() {
        assert_eq!(var("KDR_TEST_PATHS_SURELY_UNSET_VARIABLE"), None);
        assert_eq!(dir("KDR_TEST_PATHS_SURELY_UNSET_VARIABLE"), None);
    }
}
