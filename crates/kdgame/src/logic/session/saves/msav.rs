//! Импорт сейвов оригинала `.sav` (архив `MSAV`, `docs/saves-original-format.md` §2).
//!
//! Пока здесь только узнавание файла; разбор появится отдельным этапом.

use super::{SaveData, SaveError};

/// Подпись архива `MSAV` (`"MSAV\0"`, `[ДАН 0x6899C8]`).
pub const MSAV_MAGIC: [u8; 5] = *b"MSAV\0";

/// Похож ли файл на `.sav` оригинала.
#[must_use]
pub fn looks_like_msav(bytes: &[u8]) -> bool {
    bytes.starts_with(&MSAV_MAGIC)
}

/// Перевести `.sav` оригинала в модель порта.
///
/// # Errors
/// [`SaveError::Format`] — разбор ещё не сделан.
pub fn import(_bytes: &[u8]) -> Result<SaveData, SaveError> {
    Err(SaveError::Format(
        "сейвы оригинала (.sav, MSAV) пока не читаются".to_owned(),
    ))
}
