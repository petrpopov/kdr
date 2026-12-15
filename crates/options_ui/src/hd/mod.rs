//! HD-ресурсы порта (апскейл интерфейса ×4 и роликов ×2): отдельные архивы на GitHub Releases
//! репозитория `petrpopov/kdrport-hd`, по набору потребителей. На игру — индивидуальная опись
//! и нужные ей слои объектов. Также поддерживаются прежние цельные и разбитые паки.
//! Окно настроек скачивает пак, проверяет sha256 и распаковывает его
//! в `<папка игры>/kdrport_hd/` (сильный HD-слой движка), а если туда писать нельзя — в папку
//! пользователя ([`options::paths::hd_user_dir`], средний слой). Версия пака — в метке
//! [`options::paths::HD_VERSION_FILE`].
//!
//! Устройство: [`manifest`] — `packs.json`, [`net`] — HTTP (ureq + rustls) и докачка, [`archive`] —
//! sha256, распаковка `.tar.zst`, поиск и удаление, [`job`] — фоновый поток. Вкладка —
//! `app/hd_page.rs`.
pub mod archive;
pub mod job;
pub mod manifest;
pub mod net;

pub use manifest::Manifest;

/// Размер для подписи: Б, КБ, МБ, ГБ (по 1024), один знак после запятой.
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["Б", "КБ", "МБ", "ГБ"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} Б")
    } else {
        format!("{value:.1} {}", UNITS[unit]).replace('.', ",")
    }
}

#[cfg(test)]
mod tests;
