//! Читатель полей куска `MSAV`: слова, числа с плавающей точкой и строки с нулём (CP1251), как
//! пишут сериализаторы оригинала. Каждый разбор обязан дойти ровно до конца куска
//! ([`Fields::finish`]): остаток означает, что раскладка угадана неверно.

use super::super::SaveError;
use mll_core::text::decode_cp1251;

pub(super) fn format_error(message: impl Into<String>) -> SaveError {
    SaveError::Format(message.into())
}

/// Курсор по байтам одного куска; `chunk` — имя для сообщений об ошибках.
pub struct Fields<'a> {
    bytes: &'a [u8],
    at: usize,
    chunk: &'static str,
    /// Версия архива `MSAV`, из которого взят кусок (читатели оригинала ветвятся по ней).
    version: u32,
}

/// Версия формата, которую пишет ремастер 1.64 (`dword_6F1520`).
pub const CURRENT_VERSION: u32 = 22;

/// Версия формата игры 2002 года (`ParadiseCracked/game.exe`): раскладки некоторых кусков у неё
/// другие, и читатель 1.64 их по версии не различает (`docs/saves-original-format.md` §10).
pub const GAME_2002_VERSION: u32 = 4;

impl<'a> Fields<'a> {
    #[must_use]
    pub fn new(bytes: &'a [u8], chunk: &'static str) -> Self {
        Self {
            bytes,
            at: 0,
            chunk,
            version: CURRENT_VERSION,
        }
    }

    /// Читать по раскладке версии `version` архива (по умолчанию [`CURRENT_VERSION`]).
    #[must_use]
    pub fn with_version(mut self, version: u32) -> Self {
        self.version = version;
        self
    }

    /// Версия архива, к которой относится читаемый кусок.
    #[must_use]
    pub fn version(&self) -> u32 {
        self.version
    }

    fn overrun(&self, want: usize) -> SaveError {
        format_error(format!(
            "{}: обрыв на {:#x} (нужно {want} байт, осталось {})",
            self.chunk,
            self.at,
            self.bytes.len().saturating_sub(self.at)
        ))
    }

    /// Позиция курсора (для сообщений).
    #[must_use]
    pub fn position(&self) -> usize {
        self.at
    }

    /// Сколько байт осталось.
    #[must_use]
    pub fn left(&self) -> usize {
        self.bytes.len().saturating_sub(self.at)
    }

    /// Следующие `count` байт без чтения.
    #[must_use]
    pub fn peek(&self, count: usize) -> &'a [u8] {
        let end = (self.at + count).min(self.bytes.len());
        &self.bytes[self.at.min(end)..end]
    }

    /// Следующее слово без чтения.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn peek_u32(&self) -> Option<u32> {
        self.bytes
            .get(self.at..self.at + 4)
            .and_then(|raw| raw.try_into().ok())
            .map(u32::from_le_bytes)
    }

    /// # Errors
    /// Обрыв куска.
    pub fn take(&mut self, count: usize) -> Result<&'a [u8], SaveError> {
        let raw = self
            .bytes
            .get(self.at..self.at + count)
            .ok_or_else(|| self.overrun(count))?;
        self.at += count;
        Ok(raw)
    }

    /// # Errors
    /// Обрыв куска.
    pub fn u32(&mut self) -> Result<u32, SaveError> {
        let raw = self.take(4)?;
        Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
    }

    /// # Errors
    /// Обрыв куска.
    pub fn i32(&mut self) -> Result<i32, SaveError> {
        self.u32().map(|value| value as i32)
    }

    /// # Errors
    /// Обрыв куска.
    pub fn f32(&mut self) -> Result<f32, SaveError> {
        self.u32().map(f32::from_bits)
    }

    /// # Errors
    /// Обрыв куска.
    pub fn u8(&mut self) -> Result<u8, SaveError> {
        Ok(self.take(1)?[0])
    }

    /// Булев байт.
    ///
    /// # Errors
    /// Обрыв куска.
    pub fn flag(&mut self) -> Result<bool, SaveError> {
        Ok(self.u8()? != 0)
    }

    /// Строка с нулём (CP1251).
    ///
    /// # Errors
    /// Обрыв куска или строка без нуля.
    pub fn string(&mut self) -> Result<String, SaveError> {
        let rest = self.bytes.get(self.at..).unwrap_or_default();
        let len = rest.iter().position(|&byte| byte == 0).ok_or_else(|| {
            format_error(format!("{}: строка без нуля на {:#x}", self.chunk, self.at))
        })?;
        let text = decode_cp1251(&rest[..len]);
        self.at += len + 1;
        Ok(text)
    }

    /// Три числа подряд.
    ///
    /// # Errors
    /// Обрыв куска.
    pub fn vec3(&mut self) -> Result<[f32; 3], SaveError> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }

    /// Кусок кончился ровно здесь?
    ///
    /// # Errors
    /// Остались непрочитанные байты.
    pub fn finish(&self) -> Result<(), SaveError> {
        if self.left() == 0 {
            return Ok(());
        }
        Err(format_error(format!(
            "{}: прочитано {:#x} из {:#x}, дальше {:02x?}",
            self.chunk,
            self.at,
            self.bytes.len(),
            self.peek(24)
        )))
    }
}
