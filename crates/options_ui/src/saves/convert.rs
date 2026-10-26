//! Конвертер «`.sav` ремастера -> JSON порта» (вкладка «Сейвы»): выбрать сейв оригинала из
//! `<каталог игры>/saves`, сконвертировать тем же конвертером, каким игра грузит `.sav` из слота
//! (`kdgame::level::scene::import_original_save`), записать `saveN.json`. Если такой JSON уже
//! есть, рядом ложится копия `<имя>.bak`. Саму конвертацию делает игра (`kdrport --save-tool
//! convert`, [`super::service`]). Окна здесь нет: рисует его [`crate::app`].
use super::saves_dir;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Сейвы оригинала (`*.sav`) каталога `saves`, по имени. Служебные файлы macOS (`._*`)
/// пропускаются.
#[must_use]
pub fn list_originals(game_root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(saves_dir(game_root)) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("sav"))
        })
        .filter(|path| {
            !path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("._"))
        })
        .collect();
    files.sort();
    files
}

/// Куда ляжет результат конвертации: слоты оригинала (`save0`…`save7`, `os_quicksave`) занимают те же слоты
/// порта (`saveN.json`, `quicksave.json`), остальные имена сохраняются как есть (`имя.json`).
#[must_use]
pub fn target_for(source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    source.with_file_name(format!("{}.json", port_stem(&stem)))
}

/// Имя слота порта по имени оригинала (зеркало `kdgame::logic::saves::slot_by_name` и
/// `SaveSlot::file_name`; тест сверяет): `save0`…`save7` как есть, быстрый — `quicksave`.
fn port_stem(stem: &str) -> &str {
    match stem {
        "os_quicksave" => "quicksave",
        other => other,
    }
}

/// Что сделала конвертация.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertReport {
    /// Откуда.
    pub source: PathBuf,
    /// Куда записан JSON.
    pub target: PathBuf,
    /// Копия прежнего JSON (если он был).
    pub backup: Option<PathBuf>,
    /// Имя слота, как его набрал игрок.
    pub description: String,
    /// Карта сейва.
    pub level: String,
    /// Сколько кусков оригинала сконвертировано.
    pub imported: usize,
    /// Куски, которые не сконвертированы: имя и причина.
    pub skipped: Vec<(String, String)>,
    /// Замечания конвертера.
    pub notes: Vec<String>,
}

/// Сконвертировать `.sav` в JSON.
///
/// # Errors
/// Текст по-русски: файл не читается, это не сейв оригинала, конвертация не сошлась, JSON не записался
/// или не прочёлся обратно. При ошибке до записи JSON на диске не тронут; если проверка после
/// записи не прошла, прежний JSON возвращается из копии.
pub fn convert(game_root: &Path, source: &Path) -> Result<ConvertReport, String> {
    convert_into(game_root, source, &target_for(source))
}

/// То же с явной целью (шов тестов: данные берутся из настоящей установки, а JSON пишется в чужой
/// каталог).
///
/// # Errors
/// Как у [`convert`].
pub fn convert_into(
    game_root: &Path,
    source: &Path,
    target: &Path,
) -> Result<ConvertReport, String> {
    let args = [
        "convert",
        &game_root.to_string_lossy(),
        &source.to_string_lossy(),
        &target.to_string_lossy(),
    ]
    .map(|arg| arg.to_owned());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = super::service::call(game_root, &args, b"")?;
    let report: Value = serde_json::from_slice(&output)
        .map_err(|error| format!("ответ игры не разобран: {error}"))?;
    let text = |key: &str| report[key].as_str().unwrap_or_default().to_owned();
    Ok(ConvertReport {
        source: source.to_path_buf(),
        target: PathBuf::from(text("target")),
        backup: report["backup"].as_str().map(PathBuf::from),
        description: text("description"),
        level: text("level"),
        imported: report["imported"]
            .as_u64()
            .and_then(|count| usize::try_from(count).ok())
            .unwrap_or(0),
        skipped: report["skipped"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|pair| {
                let part = |index: usize| pair[index].as_str().unwrap_or_default().to_owned();
                (part(0), part(1))
            })
            .collect(),
        notes: report["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|note| note.as_str().map(str::to_owned))
            .collect(),
    })
}
