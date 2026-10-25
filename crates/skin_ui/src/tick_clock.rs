//! Часы тиков: логика идёт ровным фиксированным шагом независимо от монитора и стоимости кадра, показ — не чаще экрана.
//!
//! У оригинала частоту кадров задавал ограничитель ([`crate::frame_limiter`]): порог `100.0` кадров/с (`[0x682AC4]`) и сон до `0.015` с.
//! Сам по себе он ровной частоты не даёт (среднее за 25 кадров, сон усекается до миллисекунд — на пустом цикле ≈140/с, у порта ≈120/с), а единственная
//! ЧАСТОТНАЯ константа оригинала — `100.0`: её порт и берёт шагом тика ([`TICK_RATE`]). Тик = полный расчёт кадра (логика + состояние тел и частиц).
//!
//! Часы чистые (время им передают), чтобы расписание проверялось тестами без окна.

use std::time::{Duration, Instant};

/// Тиков логики в секунду `{ДИЗ [0x682AC4] = 100.0}` — порог ограничителя кадров оригинала.
pub const TICK_RATE: u32 = 100;

/// Предел догоняющих тиков за один проход: после долгой паузы (перетаскивание окна, отладчик) отставание отбрасывается, а не проигрывается.
pub const MAX_CATCH_UP: u32 = 10;

/// Шаг тика.
#[must_use]
pub fn tick_period() -> Duration {
    Duration::from_secs(1) / TICK_RATE
}

/// Что делать в этом проходе цикла.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickPlan {
    /// Сколько тиков выполнить (все полные, как `render_unseen`/`render`).
    pub ticks: u32,
    /// Показать кадр ПОСЛЕДНЕГО из них (остальные — без показа).
    pub show: bool,
}

/// Расписание тиков и показов.
#[derive(Debug, Clone)]
pub struct TickClock {
    period: Duration,
    next_tick: Instant,
    present_period: Duration,
    next_present: Instant,
}

impl TickClock {
    /// `refresh_hz` — частота экрана (или потолок показа).
    #[must_use]
    pub fn new(now: Instant, refresh_hz: f64) -> Self {
        let hz = if refresh_hz.is_finite() && refresh_hz >= 1.0 {
            refresh_hz
        } else {
            60.0
        };
        Self {
            period: tick_period(),
            next_tick: now,
            present_period: Duration::from_secs_f64(1.0 / hz),
            next_present: now,
        }
    }

    /// Когда наступит ближайший тик.
    #[must_use]
    pub fn next_tick(&self) -> Instant {
        self.next_tick
    }

    /// Сколько тиков пора выполнить к моменту `now` и показывать ли последний.
    ///
    /// Показ — когда СЛЕДУЮЩИЙ тик придётся уже после ближайшего вертикального импульса: этот тик последний перед ним и несёт самое свежее состояние.
    /// Сетка импульсов ведётся по частоте экрана, поэтому показов не больше `refresh_hz` в секунду; показ идёт только на тике, поэтому и не больше тиков.
    pub fn poll(&mut self, now: Instant) -> TickPlan {
        if now < self.next_tick {
            return TickPlan {
                ticks: 0,
                show: false,
            };
        }
        let behind = now.duration_since(self.next_tick);
        let due = (behind.as_nanos() / self.period.as_nanos().max(1)) as u64 + 1;
        let ticks = if due > u64::from(MAX_CATCH_UP) {
            // Отставание слишком велико: выполняем предел и начинаем счёт заново.
            self.next_tick = now;
            MAX_CATCH_UP
        } else {
            due as u32
        };
        self.next_tick += self.period * ticks;
        let show = self.next_tick > self.next_present;
        if show {
            self.next_present = (self.next_present + self.present_period).max(now);
        }
        TickPlan { ticks, show }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Прогон идеальным циклом: просыпается ровно к тику. Возвращает (тиков, показов) за `seconds`.
    fn run(refresh_hz: f64, seconds: u32) -> (u32, u32) {
        let start = Instant::now();
        let mut clock = TickClock::new(start, refresh_hz);
        let (mut ticks, mut shows) = (0, 0);
        let end = start + Duration::from_secs(u64::from(seconds));
        let mut now = start;
        while now < end {
            let plan = clock.poll(now);
            ticks += plan.ticks;
            shows += u32::from(plan.show);
            now = clock.next_tick();
        }
        (ticks, shows)
    }

    #[test]
    fn ticks_are_exactly_the_tick_rate_on_any_screen() {
        for hz in [30.0, 60.0, 120.0, 144.0, 240.0] {
            let (ticks, _) = run(hz, 10);
            assert_eq!(ticks, 10 * TICK_RATE, "{hz} Гц");
        }
    }

    #[test]
    fn presents_never_exceed_the_screen_or_the_ticks() {
        for hz in [30.0, 60.0, 120.0, 144.0] {
            let (ticks, shows) = run(hz, 10);
            assert!(shows <= ticks, "{hz} Гц: показов {shows} > тиков {ticks}");
            assert!(
                f64::from(shows) <= 10.0 * hz + 2.0,
                "{hz} Гц: показов {shows}"
            );
        }
        let (_, shows) = run(60.0, 10);
        assert!((595..=605).contains(&shows), "60 Гц: {shows}");
        let (ticks, shows) = run(120.0, 10);
        assert_eq!(shows, ticks, "быстрый экран: показ на каждом тике");
    }

    /// Долгий кадр не теряет тики (догоняем), а чрезмерное отставание отбрасывается.
    #[test]
    fn a_slow_frame_is_caught_up_with_a_cap() {
        let start = Instant::now();
        let mut clock = TickClock::new(start, 60.0);
        let plan = clock.poll(start + Duration::from_millis(35));
        assert_eq!(plan.ticks, 4);
        let plan = clock.poll(start + Duration::from_secs(5));
        assert_eq!(plan.ticks, MAX_CATCH_UP);
        assert_eq!(clock.poll(start + Duration::from_secs(5)).ticks, 0);
    }
}
