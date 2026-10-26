//! Служебные команды сейвов для окна настроек (`kdrport --save-tool <команда> …`).
//!
//! Окно настроек (`kdrport-options`) не собирает движок: проверка сейва загрузчиком игры, запись
//! со сверкой, конвертация `.sav` ремастера и каталог предметов из данных игры делаются здесь, в
//! дочернем процессе `kdrport`. Обмен — байтами: JSON на входе (stdin) и на выходе (stdout),
//! причина отказа — текст по-русски (stderr, код выхода 1). Окно в своих тестах зовёт [`run`]
//! напрямую, так что протокол проверяется без собранного бинарника.
//!
//! Команды:
//! * `check` — вход: JSON сейва; выход: тот же сейв, как его записала бы игра (каноничный JSON).
//! * `write <файл>` — вход: JSON сейва; записывает тем же писателем, что игра, читает обратно и
//!   сверяет. Выход пуст.
//! * `convert <каталог игры> <.sav> <цель.json>` — конвертация `.sav` ремастера; прежняя цель
//!   уходит в копию `<цель>.bak`. Выход: отчёт JSON.
//! * `items <каталог игры>` — названия предметов из пяти таблиц `Scripts/Logic/`. Выход: JSON.
use crate::data::Assets;
use crate::logic::items::{ItemCommon, ItemTables};
use crate::logic::saves::{self, msav, SaveData};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// Флаг командной строки `kdrport`, за которым идут команда и её аргументы.
pub const FLAG: &str = "--save-tool";

/// Вход процесса: аргументы после [`FLAG`] и stdin; печатает итог и возвращает код выхода.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    // Вход нужен только командам с сейвом на входе: остальные не ждут stdin (из терминала он не закрывается).
    let mut input = Vec::new();
    if matches!(args.first().map(String::as_str), Some("check" | "write")) {
        if let Err(error) = std::io::stdin().read_to_end(&mut input) {
            std::eprintln!("вход не читается: {error}");
            return 1;
        }
    }
    match run(args, &input) {
        Ok(output) => {
            use std::io::Write as _;
            let mut stdout = std::io::stdout();
            if stdout
                .write_all(&output)
                .and_then(|()| stdout.flush())
                .is_err()
            {
                return 1;
            }
            0
        }
        Err(reason) => {
            std::eprintln!("{reason}");
            1
        }
    }
}

/// Выполнить команду: `args` — команда и её аргументы, `input` — вход (stdin).
///
/// # Errors
/// Текст по-русски: неверные аргументы или отказ самой команды.
pub fn run(args: &[String], input: &[u8]) -> Result<Vec<u8>, String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["check"] => {
            let data = parse(input)?;
            saves::to_json(&data).map_err(|error| error.to_string())
        }
        ["write", path] => {
            let data = parse(input)?;
            write_verified(Path::new(path), &data)?;
            Ok(Vec::new())
        }
        ["convert", game_root, source, target] => {
            let assets = Assets::new(PathBuf::from(game_root));
            let report = convert(&assets, Path::new(source), Path::new(target))?;
            serde_json::to_vec(&report).map_err(|error| error.to_string())
        }
        ["items", game_root] => {
            let catalog = item_catalog(Path::new(game_root))?;
            serde_json::to_vec(&catalog).map_err(|error| error.to_string())
        }
        _ => Err(format!(
            "использование: kdrport {FLAG} check | write <файл> | convert <каталог игры> <.sav> <цель.json> | items <каталог игры>"
        )),
    }
}

/// Разобрать JSON сейва загрузчиком игры.
fn parse(input: &[u8]) -> Result<SaveData, String> {
    saves::from_bytes(input).map_err(|error| error.to_string())
}

/// Записать тем же писателем, что игра, прочесть обратно и сверить с записанным.
fn write_verified(path: &Path, data: &SaveData) -> Result<(), String> {
    saves::save_to_file(path, data).map_err(|error| error.to_string())?;
    let again = saves::load_from_file(path).map_err(|error| error.to_string())?;
    let expected = saves::to_json(data).map_err(|error| error.to_string())?;
    let actual = saves::to_json(&again).map_err(|error| error.to_string())?;
    if expected == actual {
        Ok(())
    } else {
        Err("прочитанное не равно записанному".to_owned())
    }
}

/// Путь копии: `save0.json` → `save0.json.bak`.
fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    PathBuf::from(name)
}

/// Конвертировать `.sav` ремастера в JSON порта тем же конвертером, каким игра грузит `.sav` из
/// слота ([`crate::level::scene::import_original_save`]). При отказе после записи прежнее состояние
/// цели возвращается.
fn convert(assets: &Assets, source: &Path, target: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(source).map_err(|error| format!("файл не читается: {error}"))?;
    if !msav::looks_like_msav(&bytes) {
        return Err("это не сейв оригинала (.sav): в начале файла нет подписи MSAV".to_owned());
    }
    let imported = crate::level::scene::import_original_save(&bytes, assets)
        .map_err(|error| format!("сейв не конвертируется: {error}"))?;
    let (mut data, report) = (imported.data, imported.report);
    // Время записи — время изменения файла оригинала.
    data.header.unix_time = std::fs::metadata(source)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|moment| moment.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_secs());
    let backup = target.is_file().then(|| backup_path(target));
    if let Some(backup) = &backup {
        std::fs::copy(target, backup)
            .map_err(|error| format!("не удалось сделать копию прежнего JSON: {error}"))?;
    }
    if let Err(error) = write_verified(target, &data) {
        match &backup {
            Some(backup) => {
                let _ = std::fs::copy(backup, target);
            }
            None => {
                let _ = std::fs::remove_file(target);
            }
        }
        return Err(format!(
            "JSON не записался или не прочёлся как записанный ({error}); прежнее состояние возвращено"
        ));
    }
    Ok(json!({
        "target": target,
        "backup": backup,
        "description": data.header.description,
        "level": data.header.level,
        "imported": report.imported.len(),
        "skipped": report
            .skipped
            .iter()
            .map(|(name, _, reason)| [name.clone(), (*reason).to_owned()])
            .collect::<Vec<_>>(),
        "notes": report.notes,
    }))
}

/// Каталог предметов: пять таблиц, у каждой записи `name` (пишет сейв), `title` (текст игры), у
/// снаряжения ещё `kind`, `status`, `charge`. Мод не учитывается нарочно: так не берётся замок
/// реестра настроек.
fn item_catalog(game_root: &Path) -> Result<Value, String> {
    let assets = Assets::with_mod(game_root.to_path_buf(), "");
    let tables = ItemTables::load(&assets)
        .map_err(|error| format!("таблицы предметов не читаются: {error}"))?;
    fn plain<T>(map: &BTreeMap<String, T>, common: impl Fn(&T) -> &ItemCommon) -> Vec<Value> {
        map.iter()
            .map(|(name, row)| json!({ "name": name, "title": common(row).name }))
            .collect()
    }
    let equipment: Vec<Value> = tables
        .equipment
        .iter()
        .map(|(name, row)| {
            json!({
                "name": name,
                "title": row.common.name,
                "kind": row.equipment_type,
                "status": row.status,
                "charge": row.charge,
            })
        })
        .collect();
    Ok(json!({
        "weapons": plain(&tables.weapons, |row| &row.common),
        "ammunition": plain(&tables.ammunition, |row| &row.common),
        "armors": plain(&tables.armors, |row| &row.common),
        "equipment": equipment,
        "grenades": plain(&tables.grenades, |row| &row.common),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn unknown_command_explains_usage() {
        let error = run(&args(&["frobnicate"]), b"").unwrap_err();
        assert!(error.contains("использование"), "{error}");
    }

    #[test]
    fn check_rejects_garbage_with_a_reason() {
        let error = run(&args(&["check"]), b"{not json").unwrap_err();
        assert!(!error.is_empty());
    }
}
