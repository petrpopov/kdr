//! Редактор сейвов порта (вкладка «Сейвы»): всё, что не рисует окно.
//!
//! Сейв порта — JSON (`kdgame::logic::saves`). Редактор держит его целиком как дерево JSON
//! ([`SaveDoc::root`]); секции ([`sections`]) показывают и правят части дерева, подсказки
//! ([`hints`]) описывают ключи, каталог предметов ([`items`]) берёт названия из данных игры.
//!
//! Правило записи: сохранять можно только то, что игра читает своим загрузчиком
//! ([`check`]); перед записью рядом ложится копия `<имя>.bak`, после записи файл читается обратно
//! и сверяется с тем, что записали ([`SaveDoc::save`]). Загрузчик и писатель — игры: окно зовёт их
//! служебными командами `kdrport` ([`service`]), движок в окно не собирается.
pub mod convert;
pub mod cursor_path;
pub mod editor;
pub mod highlight;
pub mod hints;
pub mod items;
pub mod sections;
pub mod service;

use serde_json::Value;
use std::path::{Path, PathBuf};

/// Каталог сейвов под корнем игры.
#[must_use]
pub fn saves_dir(game_root: &Path) -> PathBuf {
    game_root.join("saves")
}

/// Сейвы порта (`*.json`) каталога `saves`, по имени. `.sav` оригинала и копии `.bak`
/// не редактируются; служебные файлы macOS (`._*`) пропускаются.
#[must_use]
pub fn list_saves(game_root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(saves_dir(game_root)) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter(|path| {
            !path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("._"))
        })
        .collect();
    files.sort();
    files
}

/// Путь копии: `save0.json` → `save0.json.bak`.
#[must_use]
pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    PathBuf::from(name)
}

/// Открытый сейв: исходный файл и дерево JSON, которое правит редактор.
#[derive(Debug, Clone)]
pub struct SaveDoc {
    /// Файл, из которого открыт и в который пишется.
    pub path: PathBuf,
    /// Рабочее дерево.
    pub root: Value,
    /// Дерево в момент открытия или последней записи: по нему видно, есть ли что сохранять.
    saved: Value,
}

/// Что сделала запись.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveReport {
    /// Куда записан сейв.
    pub path: PathBuf,
    /// Где лежит копия прежнего файла.
    pub backup: PathBuf,
}

impl SaveDoc {
    /// Открыть сейв порта. Файл должен быть JSON-сейвом, который игра читает: иначе правка
    /// началась бы с заведомо негодного.
    ///
    /// # Errors
    /// Текст по-русски: файл не читается, это не JSON или игра такой сейв не прочтёт.
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|error| format!("файл не читается: {error}"))?;
        let root: Value = serde_json::from_slice(&bytes)
            .map_err(|error| format!("это не JSON сейва порта: {error}"))?;
        check(&root, &game_root_of(path))
            .map_err(|error| format!("игра не читает этот сейв: {error}"))?;
        Ok(Self {
            path: path.to_path_buf(),
            saved: root.clone(),
            root,
        })
    }

    /// Дерево отличается от записанного на диск.
    #[must_use]
    pub fn dirty(&self) -> bool {
        self.root != self.saved
    }

    /// Вернуть дерево к виду на диске.
    pub fn revert(&mut self) {
        self.root = self.saved.clone();
    }

    /// Записать: проверка загрузчиком игры → копия `.bak` → запись тем же писателем, что у игры →
    /// чтение обратно и сверка. Если после записи файл не совпал с записанным, прежний файл
    /// возвращается из копии.
    ///
    /// # Errors
    /// Текст по-русски; при любой ошибке до записи файл на диске не тронут.
    pub fn save(&mut self) -> Result<SaveReport, String> {
        let game_root = game_root_of(&self.path);
        check(&self.root, &game_root)?;
        let backup = backup_path(&self.path);
        let had_file = self.path.exists();
        if had_file {
            std::fs::copy(&self.path, &backup).map_err(|error| {
                format!("не удалось сделать копию {}: {error}", backup.display())
            })?;
        }
        let bytes = serde_json::to_vec(&self.root).map_err(|error| error.to_string())?;
        let path = self.path.to_string_lossy().into_owned();
        if let Err(error) = service::call(&game_root, &["write", &path], &bytes) {
            if had_file {
                let _ = std::fs::copy(&backup, &self.path);
            }
            return Err(format!(
                "запись не прошла или файл не прочёлся как записанный ({error}); прежний файл возвращён"
            ));
        }
        self.saved = self.root.clone();
        Ok(SaveReport {
            path: self.path.clone(),
            backup,
        })
    }
}

/// Каталог игры по файлу сейва (`<игра>/saves/<сейв>.json`): там тоже ищется `kdrport`.
fn game_root_of(path: &Path) -> PathBuf {
    path.parent()
        .and_then(Path::parent)
        .map_or_else(PathBuf::new, Path::to_path_buf)
}

/// Проверка: дерево читается загрузчиком игры и в нём нет ключей, которые игра молча выбросила бы.
/// Возвращает сейв таким, каким его записала бы игра.
///
/// # Errors
/// Текст по-русски с причиной.
pub fn check(root: &Value, game_root: &Path) -> Result<Value, String> {
    let bytes = serde_json::to_vec(root).map_err(|error| error.to_string())?;
    let canonical = service::call(game_root, &["check"], &bytes)?;
    let canonical: Value = serde_json::from_slice(&canonical).map_err(|error| error.to_string())?;
    let mut unknown = Vec::new();
    unknown_keys(root, &canonical, "", &mut unknown);
    if unknown.is_empty() {
        Ok(canonical)
    } else {
        unknown.truncate(5);
        Err(format!(
            "игра не знает ключей и выбросила бы их при записи: {}",
            unknown.join(", ")
        ))
    }
}

/// Ключи объектов, которые есть в `edited`, но которых нет в `canonical` (то, что прошёл через
/// загрузчик игры); пустые значения `null` не в счёт.
fn unknown_keys(edited: &Value, canonical: &Value, path: &str, out: &mut Vec<String>) {
    match (edited, canonical) {
        (Value::Object(left), Value::Object(right)) => {
            for (key, value) in left {
                let here = format!("{path}/{key}");
                match right.get(key) {
                    Some(other) => unknown_keys(value, other, &here, out),
                    None if value.is_null() => {}
                    None => out.push(here),
                }
            }
        }
        (Value::Array(left), Value::Array(right)) => {
            for (index, (value, other)) in left.iter().zip(right).enumerate() {
                unknown_keys(value, other, &format!("{path}/{index}"), out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests;
