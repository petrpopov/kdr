//! Метки времени подъёма игры: сколько прошло от начала `run()` до этапа. Печатаются в stderr
//! только при `KDR_BOOT_TIMES=1` (замеры скорости старта); без переменной не делают ничего.
use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();

/// Включены ли метки (переменная читается один раз).
fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("KDR_BOOT_TIMES").is_some_and(|v| v == "1"))
}

/// Запоминает момент начала подъёма (повторный вызов ничего не меняет).
pub fn start() {
    START.get_or_init(Instant::now);
}

/// Печатает `[секунды] метка`.
pub fn mark(label: &str) {
    if !enabled() {
        return;
    }
    let started = START.get_or_init(Instant::now);
    eprintln!(
        "kdrport: [boot {:.3}] {label}",
        started.elapsed().as_secs_f64()
    );
}
