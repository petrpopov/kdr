//! Успокоение «вход/выход указателя» (`CursorEntered`/`CursorLeft`) от оконной системы.
//!
//! На macOS winit держит стрелку спрятанной «зоной курсора» окна, и любая смена видимости пересобирает зону; пересборка заставляет AppKit заново слать `mouseExited`/`mouseEntered`. Если на каждый вход снова пересобирать зону, получается самораскачивание: в журнале владельца ~20 пар «вышел/вернулся» за 0,1 с, после чего системная стрелка оставалась поверх курсора игры. Поэтому события копятся, а сцене и окну достаётся один итог, когда поток утих; стрелку прячут заново не чаще, чем раз в [`ECHO`].

use std::time::{Duration, Instant};

/// Сколько тишины нужно, чтобы считать поток входов и выходов законченным.
pub const SETTLE: Duration = Duration::from_millis(60);
/// После нашего повторного сокрытия события в этот срок — эхо пересборки зоны, а не новое движение указателя: новой пересборки они не вызывают.
pub const ECHO: Duration = Duration::from_millis(400);

/// Итог утихшего потока событий.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Settled {
    /// Указатель в окне.
    pub inside: bool,
    /// Итог отличается от того, что уже знает сцена: слать ей `PointerInside`.
    pub changed: bool,
    /// Указатель в окне и нужно заново спрятать стрелку ОС (один раз на поток).
    pub reassert: bool,
}

/// Накопитель событий входа и выхода указателя.
#[derive(Debug)]
pub struct PointerEdges {
    /// Последнее состояние, которое увидела сцена.
    reported: bool,
    /// Последнее состояние по событиям.
    inside: bool,
    last_event: Option<Instant>,
    /// Среди накопленных событий есть настоящие (не эхо нашего сокрытия).
    genuine: bool,
    echo_until: Option<Instant>,
}

impl Default for PointerEdges {
    fn default() -> Self {
        Self::new()
    }
}

impl PointerEdges {
    /// Новый накопитель: указатель считается внутри окна.
    pub fn new() -> Self {
        Self {
            reported: true,
            inside: true,
            last_event: None,
            genuine: false,
            echo_until: None,
        }
    }

    /// Пришло событие платформы.
    pub fn event(&mut self, inside: bool, now: Instant) {
        self.inside = inside;
        self.last_event = Some(now);
        if self.echo_until.is_none_or(|until| now >= until) {
            self.genuine = true;
        }
    }

    /// Отдать итог, если поток утих.
    pub fn poll(&mut self, now: Instant) -> Option<Settled> {
        let last = self.last_event?;
        if now.saturating_duration_since(last) < SETTLE {
            return None;
        }
        self.last_event = None;
        let changed = self.inside != self.reported;
        self.reported = self.inside;
        let reassert = self.inside && self.genuine;
        self.genuine = false;
        if reassert {
            self.echo_until = Some(now + ECHO);
        }
        (changed || reassert).then_some(Settled {
            inside: self.inside,
            changed,
            reassert,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, ms: u64) -> Instant {
        base + Duration::from_millis(ms)
    }

    #[test]
    fn storm_collapses_to_one_result() {
        let t0 = Instant::now();
        let mut e = PointerEdges::new();
        for i in 0..20 {
            e.event(i % 2 == 1, at(t0, i * 5));
            assert_eq!(e.poll(at(t0, i * 5)), None, "посреди потока итога нет");
        }
        // Последним было «вернулся» (i = 19).
        let s = e.poll(at(t0, 95 + 60)).expect("итог");
        assert!(s.inside && s.reassert && !s.changed);
        assert_eq!(e.poll(at(t0, 1000)), None);
    }

    #[test]
    fn ends_outside_reports_once() {
        let t0 = Instant::now();
        let mut e = PointerEdges::new();
        e.event(false, t0);
        e.event(true, at(t0, 5));
        e.event(false, at(t0, 10));
        let s = e.poll(at(t0, 100)).unwrap();
        assert_eq!(
            s,
            Settled {
                inside: false,
                changed: true,
                reassert: false
            }
        );
    }

    #[test]
    fn own_reassert_echo_does_not_rearm() {
        let t0 = Instant::now();
        let mut e = PointerEdges::new();
        e.event(false, t0);
        e.event(true, at(t0, 5));
        assert!(e.poll(at(t0, 100)).unwrap().reassert);
        // Пересборка зоны вызвала эхо — второго сокрытия не будет: цикл разорван.
        e.event(false, at(t0, 110));
        e.event(true, at(t0, 115));
        assert_eq!(e.poll(at(t0, 200)), None);
        // Настоящее движение после срока — снова один раз.
        e.event(false, at(t0, 800));
        e.event(true, at(t0, 810));
        assert!(e.poll(at(t0, 900)).unwrap().reassert);
    }

    #[test]
    fn outside_then_back_after_echo_is_reported() {
        let t0 = Instant::now();
        let mut e = PointerEdges::new();
        e.event(false, t0);
        assert!(e.poll(at(t0, 100)).unwrap().changed);
        e.event(true, at(t0, 500));
        let s = e.poll(at(t0, 600)).unwrap();
        assert!(s.changed && s.inside && s.reassert);
    }
}
