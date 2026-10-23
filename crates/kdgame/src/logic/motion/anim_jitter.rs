//! `game.animaquality` — разброс метки времени обновления тела (`Person+380`).
//!
//! # Что делает ключ в оригинале {ДИЗ}
//!
//! Ключ читает конструктор каждого `Person` (`sub_441F00+0xEF`, `0x441FEF`) и `Vehicle` (`sub_4423B0`) в поле `+592`. Единственный читатель поля — `Person::update` (`sub_44AF50`, `0x44AF50..0x44B2xx`):
//!
//! ```text
//! now = a4                                         // абсолютное время кадра
//! if (visible && drawn) || (0.333333 if no mover else 0) <= now - stamp:   // +380 = stamp
//!     mover.update(now)                            // sub_4507D0: ABSOLUTE time, без разброса
//!     if flags & 0x108 && mover == 0: sub_443C20(…, now - stamp)   // рулёжка/доворот, dt
//!     if flags & 0x10:                sub_443A50(…, now - stamp)   // поворот на месте, dt
//!     …
//!     stamp = ((rand() * (1/32768)) - 0.5) * (1 / ((q * 31) * 2)) + now     // 0x44B1xx
//! ```
//!
//! То есть метка «когда обновляли в прошлый раз» нарочно СДВИГАЕТСЯ на случайную величину
//! `(r − 0.5) / (62·q)` секунд, `r ∈ [0, 1)` — равномерно, `rand()` Visual C (`0..32767`), и следующий кадр
//! получает для доворота `dt = now − stamp = (кадр) − j`. При `q = 1` это ±8,1 мс (при кадре 16,7 мс), чем выше
//! качество `q`, тем меньше разброс. Назначение — расфазировать обновления тел (невидимое тело обновляется
//! раз в `1/3` с, и без разброса все они выстраивались бы в один кадр). Рендер (`sub_44A820`) получает
//! ИСТИННОЕ время, мувер — тоже: разброс касается ТОЛЬКО `dt` поворота на месте.
//!
//! # Как это у порта {ОТСТ}
//!
//! Оригинал берёт `rand()` из общего потока CRT. У порта разброс детерминирован: у каждого тела свой
//! генератор (зерно — номер тела), чтобы прогон сцены и снимки кадров не мерцали. Распределение и
//! амплитуда те же. `q <= 0` или не число — разброс выключен (у оригинала `1/(0·31·2)` = `inf`, это не режим,
//! а ошибка данных).

use std::collections::HashMap;

/// `1 / 32768` — `0x…` константа `0.000030517578` у `sub_44AF50`: приводит `rand()` Visual C (`0..=32767`) к `[0, 1)`.
const RAND_SCALE: f32 = 1.0 / 32768.0;

/// `31.0 * 2.0` из `sub_44AF50`: знаменатель `1 / ((q * 31) * 2)`.
const SPREAD_DENOMINATOR: f32 = 31.0 * 2.0;

/// Разброс, секунды: `(r − 0.5) · 1 / ((q · 31) · 2)` для `r = raw / 32768`, `raw ∈ 0..=32767`.
/// `0` при `q <= 0` или нечисле (разброс выключен).
#[must_use]
pub fn spread_seconds(raw: u16, quality: f32) -> f32 {
    if !(quality.is_finite() && quality > 0.0) {
        return 0.0;
    }
    let r = f32::from(raw & 0x7FFF) * RAND_SCALE;
    (r - 0.5) * (1.0 / (quality * SPREAD_DENOMINATOR))
}

/// Состояние одного тела: генератор и разброс, записанный в метку после прошлого обновления.
#[derive(Clone, Copy, Debug)]
struct BodyJitter {
    state: u32,
    pending: f32,
}

/// Разброс `dt` поворота на месте для всех тел сцены ([`crate::level::scene`]`::GameScene::turn_step`).
#[derive(Clone, Debug)]
pub struct AnimJitter {
    quality: f32,
    bodies: HashMap<usize, BodyJitter>,
}

impl AnimJitter {
    /// `quality` — `game.animaquality`, прочитанный при создании сцены (как ctor `Person`).
    #[must_use]
    pub fn new(quality: f32) -> Self {
        Self {
            quality,
            bodies: HashMap::new(),
        }
    }

    /// Качество, с которым создана сцена.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn quality(&self) -> f32 {
        self.quality
    }

    /// `dt` для поворота тела `body`: кадровый `dt` минус разброс, записанный в метку прошлым обновлением
    /// (`now − stamp`, `stamp = prev + j`); затем тело тянет следующий разброс. Не уходит ниже нуля.
    pub fn adjust(&mut self, body: usize, dt: f32) -> f32 {
        if !(self.quality.is_finite() && self.quality > 0.0) {
            return dt;
        }
        let entry = self.bodies.entry(body).or_insert_with(|| BodyJitter {
            // Зерно от номера тела: у разных тел разные потоки, у одного тела тот же поток при любом прогоне.
            state: seed(body),
            pending: 0.0,
        });
        let adjusted = (dt - entry.pending).max(0.0);
        entry.state = next_state(entry.state);
        // Старшие 15 бит xorshift-состояния — как `rand()` Visual C (`0..=32767`).
        let raw = u16::try_from((entry.state >> 17) & 0x7FFF).unwrap_or(0);
        entry.pending = spread_seconds(raw, self.quality);
        adjusted
    }
}

/// Ненулевое зерно из номера тела (`xorshift32` не терпит нуля).
fn seed(body: usize) -> u32 {
    let mixed = (u32::try_from(body & 0xFFFF_FFFF).unwrap_or(0))
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(0x85EB_CA6B);
    if mixed == 0 {
        0x1234_5678
    } else {
        mixed
    }
}

fn next_state(mut x: u32) -> u32 {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spread_is_plus_minus_one_over_124_q_seconds() {
        // r = 0 → −0.5/(62·q); r → 1 → +0.5/(62·q); r = 0.5 → 0.
        let q = 1.0;
        assert!((spread_seconds(0, q) + 0.5 / 62.0).abs() < 1e-7);
        assert!(spread_seconds(16384, q).abs() < 1e-7);
        assert!((spread_seconds(32767, q) - 0.5 / 62.0).abs() < 1e-4);
        // Вдвое выше качество — вдвое меньше разброс.
        assert!((spread_seconds(0, 2.0) * 2.0 - spread_seconds(0, 1.0)).abs() < 1e-7);
    }

    #[test]
    fn a_zero_or_broken_quality_switches_the_spread_off() {
        for quality in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(spread_seconds(0, quality), 0.0);
            let mut jitter = AnimJitter::new(quality);
            assert_eq!(jitter.adjust(3, 0.0167), 0.0167);
        }
    }

    #[test]
    fn the_first_update_is_exact_and_the_next_ones_are_shifted_inside_the_band() {
        let mut jitter = AnimJitter::new(1.0);
        // Первый кадр: метки ещё нет, dt без поправки.
        assert_eq!(jitter.adjust(7, 0.02), 0.02);
        // Дальше dt сдвинут разбросом прошлого обновления, но не дальше ±1/(124·q) и не ниже нуля.
        let band = 0.5 / 62.0 + 1e-6;
        let later: Vec<f32> = (0..50).map(|_| jitter.adjust(7, 0.02)).collect();
        assert!(later
            .iter()
            .all(|dt| (dt - 0.02).abs() <= band && *dt >= 0.0));
        assert!(later.iter().any(|dt| (dt - 0.02).abs() > 1e-4));
        // Кадр короче разброса не уходит в минус.
        let mut tiny = AnimJitter::new(1.0);
        tiny.adjust(3, 0.0);
        assert!((0..50).all(|_| tiny.adjust(3, 0.0) >= 0.0));
    }

    #[test]
    fn the_spread_stays_inside_its_band_and_is_deterministic_per_body() {
        let run = |body: usize| {
            let mut jitter = AnimJitter::new(1.0);
            (0..200)
                .map(|_| jitter.adjust(body, 0.0167))
                .collect::<Vec<_>>()
        };
        let a = run(11);
        assert_eq!(a, run(11), "тот же номер тела — тот же поток");
        assert_ne!(a, run(12), "у соседнего тела поток свой");
        let band = 0.5 / 62.0 + 1e-6;
        for dt in &a {
            assert!((dt - 0.0167).abs() <= band, "dt {dt} вне ±1/(124·q)");
        }
        assert!(
            a.iter().any(|dt| (dt - 0.0167).abs() > 1e-4),
            "разброс не нулевой"
        );
    }

    #[test]
    fn a_lower_quality_widens_the_band() {
        let mut jitter = AnimJitter::new(0.25);
        let widest = (0..400)
            .map(|_| (jitter.adjust(5, 0.05) - 0.05).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            widest > 0.5 / 62.0,
            "при q = 0.25 полоса вчетверо шире q = 1: {widest}"
        );
    }
}
