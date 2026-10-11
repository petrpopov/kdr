//! Конвертер «`.sav` ремастера -> JSON порта» (вкладка «Сейвы»): выбрать сейв оригинала из
//! `<каталог игры>/saves`, перевести тем же переводчиком, каким игра грузит `.sav` из слота
//! ([`kdgame::level::scene::import_original_save`]), записать `saveN.json`. Если такой JSON уже
//! есть, рядом ложится копия `<имя>.bak`. Окна здесь нет: рисует его [`crate::app`].
use super::{backup_path, saves_dir};
use kdgame::data::Assets;
use kdgame::logic::saves::{self, msav};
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

/// Куда ляжет перевод: слоты оригинала (`save0`…`save7`, `os_quicksave`) занимают те же слоты
/// порта (`saveN.json`, `quicksave.json`), остальные имена сохраняются как есть (`имя.json`).
#[must_use]
pub fn target_for(source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name =
        saves::slot_by_name(&stem).map_or_else(|| format!("{stem}.json"), |slot| slot.file_name());
    source.with_file_name(name)
}

/// Что сделал перевод.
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
    /// Сколько кусков оригинала переведено.
    pub imported: usize,
    /// Куски, которые не переведены: имя и причина.
    pub skipped: Vec<(String, String)>,
    /// Замечания переводчика.
    pub notes: Vec<String>,
}

/// Перевести `.sav` в JSON.
///
/// # Errors
/// Текст по-русски: файл не читается, это не сейв оригинала, перевод не сошёлся, JSON не записался
/// или не прочёлся обратно. При ошибке до записи JSON на диске не тронут; если проверка после
/// записи не прошла, прежний JSON возвращается из копии.
pub fn convert(game_root: &Path, source: &Path) -> Result<ConvertReport, String> {
    convert_into(
        &Assets::new(game_root.to_path_buf()),
        source,
        &target_for(source),
    )
}

/// То же с явным каталогом данных игры и явной целью (шов тестов: данные берутся из настоящей
/// установки, а JSON пишется в чужой каталог).
///
/// # Errors
/// Как у [`convert`].
pub fn convert_into(
    assets: &Assets,
    source: &Path,
    target: &Path,
) -> Result<ConvertReport, String> {
    let bytes = std::fs::read(source).map_err(|error| format!("файл не читается: {error}"))?;
    if !msav::looks_like_msav(&bytes) {
        return Err("это не сейв оригинала (.sav): в начале файла нет подписи MSAV".to_owned());
    }
    let imported = kdgame::level::scene::import_original_save(&bytes, assets)
        .map_err(|error| format!("сейв не переводится: {error}"))?;
    let (mut data, report) = (imported.data, imported.report);
    // Время записи — время изменения файла оригинала.
    data.header.unix_time = std::fs::metadata(source)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|moment| moment.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_secs());
    let target = target.to_path_buf();
    let backup = target.is_file().then(|| backup_path(&target));
    if let Some(backup) = &backup {
        std::fs::copy(&target, backup)
            .map_err(|error| format!("не удалось сделать копию прежнего JSON: {error}"))?;
    }
    saves::save_to_file(&target, &data).map_err(|error| format!("JSON не записался: {error}"))?;
    if let Err(error) = super::verify_written(&target, &data) {
        match &backup {
            Some(backup) => {
                let _ = std::fs::copy(backup, &target);
            }
            None => {
                let _ = std::fs::remove_file(&target);
            }
        }
        return Err(format!(
            "после записи файл не прочёлся как записанный ({error}); прежнее состояние возвращено"
        ));
    }
    Ok(ConvertReport {
        source: source.to_path_buf(),
        target,
        backup,
        description: data.header.description.clone(),
        level: data.header.level.clone(),
        imported: report.imported.len(),
        skipped: report
            .skipped
            .iter()
            .map(|(name, _, reason)| (name.clone(), (*reason).to_owned()))
            .collect(),
        notes: report.notes,
    })
}
