//! Счётчики цикла окна для разработчика: тиков логики и показанных кадров в секунду. Включаются `KDR_LOOP_STATS=1`, раз в секунду строка в stderr.

use std::time::{Duration, Instant};

/// Имя переменной окружения.
pub const ENV_VAR: &str = "KDR_LOOP_STATS";

/// Счётчик за текущую секунду.
#[derive(Debug)]
pub struct LoopStats {
    started: Instant,
    ticks: u32,
    presents: u32,
}

impl LoopStats {
    /// `Some`, если счётчики запрошены окружением.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        std::env::var_os(ENV_VAR).map(|_| Self {
            started: Instant::now(),
            ticks: 0,
            presents: 0,
        })
    }

    /// Тик логики.
    pub fn tick(&mut self) {
        self.ticks += 1;
        self.flush();
    }

    /// Кадр подготовлен и показан.
    pub fn present(&mut self) {
        self.presents += 1;
    }

    fn flush(&mut self) {
        let elapsed = self.started.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let secs = elapsed.as_secs_f64();
            eprintln!(
                "kdrport loop: тиков/с {:.1}, показов/с {:.1}",
                f64::from(self.ticks) / secs,
                f64::from(self.presents) / secs
            );
            self.started = Instant::now();
            self.ticks = 0;
            self.presents = 0;
        }
    }
}
