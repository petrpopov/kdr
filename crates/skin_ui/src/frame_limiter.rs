//! Ограничитель кадров оригинала: в конце каждого кадра приложения спит, если средняя частота выше 100 кадров/с.
//!
//! {ПСК sub_4AF4A0} {ДИЗ 0x4AF4F0..0x4AF5C7}: кольцо из 25 последних периодов кадра (`ecx+0x0C..`, индекс `+0x70`, счёт до `0x19`).
//! Сумма кольца `S`; если `25 / S > 100.0` (`[0x682AC4]`), зовётся `Sleep(int((0.015 - S/25) * 1000))` (`[0x68A154] = 0.015`, `[0x684BC0] = 1000.0`);
//! нулевой остаток не спит. Затем в кольцо кладётся период `часы − прошлые часы`. Часы обновляются в начале логики кадра (`sub_4921E0`), поэтому период включает и сон, и отрисовку прошлого кадра.
//!
//! Зачем порту: у оригинала под занавесом хода компьютера кадр почти пустой (мир не рисуется), и сам ход считается КАДРАМИ (одно тело за кадр, мгновенная ходьба) — длительность заставки задаёт именно этот ограничитель: ≈ 100 кадров/с, а не сотни.

use std::time::Duration;

/// Размер кольца периодов кадра `{ДИЗ 0x4AF5BE cmp eax, 0x19}`.
const RING: usize = 25;
/// Порог частоты: быстрее — спим `{ДИЗ [0x682AC4] = 100.0}`.
const FPS_CEILING: f32 = 100.0;
/// Целевой период кадра, секунды `{ДИЗ [0x68A154] = 0.015}`.
const TARGET_PERIOD: f32 = 0.015;

/// Кольцо периодов кадра и решение «сколько спать».
#[derive(Debug, Clone)]
pub struct FrameLimiter {
    ring: [f32; RING],
    next: usize,
    last_stamp: Option<f64>,
}

impl Default for FrameLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameLimiter {
    /// Пустое кольцо (нули, как у оригинала в BSS).
    #[must_use]
    pub fn new() -> Self {
        Self {
            ring: [0.0; RING],
            next: 0,
            last_stamp: None,
        }
    }

    /// Конец кадра: `logic_stamp` — часы (секунды) начала логики ЭТОГО кадра. Возвращает, сколько спать; период кадра уходит в кольцо.
    ///
    /// Сон решается по кольцу ДО записи текущего периода `{ДИЗ 0x4AF4F0..0x4AF57C раньше 0x4AF5B2}`.
    pub fn end_frame(&mut self, logic_stamp: f64) -> Duration {
        let sleep = self.sleep_from_ring();
        if let Some(last) = self.last_stamp {
            self.ring[self.next] = (logic_stamp - last) as f32;
            self.next = (self.next + 1) % RING;
        }
        self.last_stamp = Some(logic_stamp);
        sleep
    }

    /// Сон по текущему кольцу: целые миллисекунды, ноль — не спать.
    fn sleep_from_ring(&self) -> Duration {
        let sum: f32 = self.ring.iter().sum();
        // `25 / 0 = +inf > 100` — пустое кольцо спит полный период; ниже `1 / (25 / S)` для `S = 0` даёт ноль, как у оригинала.
        let fps = RING as f32 / sum;
        if fps.partial_cmp(&FPS_CEILING) != Some(std::cmp::Ordering::Greater) {
            return Duration::ZERO;
        }
        let average = if sum == 0.0 {
            0.0
        } else {
            1.0 / (RING as f32 / sum)
        };
        let milliseconds = ((TARGET_PERIOD - average) * 1000.0) as i64;
        u64::try_from(milliseconds).map_or(Duration::ZERO, Duration::from_millis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Кадр с нулевой работой: период = сон прошлого кадра (идеальный `Sleep`).
    fn run_idle_frames(frames: usize) -> (f64, Vec<Duration>) {
        let mut limiter = FrameLimiter::new();
        let mut now = 0.0_f64;
        let mut sleeps = Vec::new();
        for _ in 0..frames {
            let sleep = limiter.end_frame(now);
            sleeps.push(sleep);
            now += sleep.as_secs_f64();
        }
        (now, sleeps)
    }

    /// Кадр без работы: ограничитель не даёт уйти в сотни кадров/с. Ровно «100» он не держит — порог проверяется по среднему за 25 кадров, а `Sleep` усекается до миллисекунд — у самого алгоритма оригинала выходит около 140.
    #[test]
    fn an_idle_frame_loop_is_held_to_roughly_one_hundred_and_forty_frames_a_second() {
        let (seconds, _) = run_idle_frames(1000);
        let fps = 1000.0 / seconds;
        assert!(
            (120.0..=160.0).contains(&fps),
            "ожидалось 120..160 кадров/с, получено {fps:.1}"
        );
    }

    /// Первый кадр спит полные 15 мс: кольцо пусто, `25 / 0` — бесконечность.
    #[test]
    fn the_first_frame_sleeps_the_whole_period() {
        let (_, sleeps) = run_idle_frames(1);
        assert_eq!(sleeps[0], Duration::from_millis(15));
    }

    /// Медленные кадры (30 кадров/с) не спят: средняя частота ниже порога.
    #[test]
    fn a_slow_frame_loop_never_sleeps() {
        let mut limiter = FrameLimiter::new();
        let mut now = 0.0;
        let mut slept = Duration::ZERO;
        for frame in 0..200 {
            let sleep = limiter.end_frame(now);
            if frame > RING {
                slept += sleep;
            }
            now += 1.0 / 30.0;
        }
        assert_eq!(slept, Duration::ZERO);
    }
}
