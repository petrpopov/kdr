//! Метка времени строк лога: секунды с запуска процесса.
//!
//! Владелец присылает лог целиком, а по строкам без времени не отличить зависание от паузы
//! игрока. Метку ставит макрос `eprintln!` крейта (`lib.rs`), который перекрывает стандартный:
//! тысячи мест вывода остаются как были.

use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();

/// Секунды реального времени с первого вызова (его делает `run` при старте).
#[must_use]
pub fn seconds_since_start() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// Метка строки лога: `[  123.45]`; широкие значения просто растут.
#[must_use]
pub fn stamp() -> String {
    format!("[{:>8.2}]", seconds_since_start())
}
