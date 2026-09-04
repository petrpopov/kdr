//! ⭐ KDR-68: детектор ДВОЙНОГО КЛИКА ≙ `CMouse` оригинала.
//!
//! У оригинала двойной клик считает САМ движок, а не Windows: приёмник DirectInput
//! `sub_4AD130` (case 12/13/14 -- DIMOFS_BUTTON0/1/2) на каждом нажатии проверяет
//!
//! ```text
//! [ДИЗ 0x4AD408..0x4AD47E, кнопка 0; идентичные блоки 0x4AD4A9/0x4AD539 для кнопок 1/2]
//! (unsigned)(ts - last_ts) < CMouse+0x68      ; окно = GetDoubleClickTime() из ctor sub_4ACF00
//! && |last_x - x| <= 2.0 && |last_y - y| <= 2.0   ; допуск ПОосный и включительный
//! && armed != 0                               ; предыдущий клик не был вторым в паре
//!     -> флаг двойного (CMouse+0x48/0x4C/0x50 = 0x70DA78/7C/80) := 1, armed := 0
//!     ; в ОБОИХ ветках last_ts/last_x/last_y := текущие
//! ```
//!
//! Флаг читает снимок мыши (`sub_4AD020`, 0x70DA40): смещение `+0x38` -- двойной ЛКМ,
//! `+0x3c` -- двойной ПКМ. Код события виджета 8/9 (`sub_4BBF40`, спека
//! `docs/superpowers/specs/2026-09-04-kdr68-icon-click-single-vs-double.md`) -- это ровно
//! эти два флага; клики пакуются ПАРАМИ (третий подряд -- снова первый в новой паре).
//!
//! ⚠️ **Окно -- решение порта, а не находка.** Оригинал читает системную настройку
//! `GetDoubleClickTime()`; кроссплатформенный порт не может её прочитать и берёт дефолт
//! Windows -- `0.5` с. Время подаёт [`crate::level::scene::GameScene::clock_seconds`] --
//! часы уровня, а не реальное время: пока открыто меню, они стоят, но и клики туда в это
//! время не доходят (тактическая ветка ввода съедается оверлеем), так что расхождения
//! с оригиналом на этом пути не видно.
//!
//! Близнец — [`crate::shell::double_click`]: та же модель `CMouse` для меню/списка роликов.
//! Отдельная копия, а не общий код, потому что у меню время реальное ([`std::time::Instant`]),
//! а здесь — часы уровня (`f32`); при правке семантики пары править ОБЕ.

/// Окно двойного клика в секундах -- Windows-дефолт `GetDoubleClickTime()` (500 мс).
/// Сравнение СТРОГОЕ `<`, как `(unsigned)(ts - last_ts) < CMouse+0x68` у оригинала.
pub const WINDOW_SECONDS: f32 = 0.5;

/// Допуск по каждой оси в пикселях кадра: `|dx| <= 2.0 && |dy| <= 2.0` -- включительно,
/// константа `2.0` живёт в `0x682300` оригинала.
pub const TOLERANCE_PX: f32 = 2.0;

/// Состояние детектора ≙ `CMouse+0x6C` (armed) и `+0x70/0x74/0x78` (last ts/x/y).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Armed {
    at_seconds: f32,
    x: f32,
    y: f32,
}

/// Детектор двойного клика левой кнопки. Один на сцену ≙ один `CMouse` на процесс.
#[derive(Debug, Clone, Copy, Default)]
pub struct DoubleClick {
    armed: Option<Armed>,
}

impl DoubleClick {
    /// Ответить на НАЖАТИЕ левой кнопки: `true` -- это ВТОРОЙ клик пары (≈ флаг `0x70DA78`
    /// этого кадра), `false` -- первый клик новой пары.
    ///
    /// Время и позиция запоминаются ровно как у CMouse: спарившийся клик разоружает детектор
    /// (пары, а не цепочки), но last_ts/last_x/last_y обновляются в обеих ветках.
    pub fn on_left_press(&mut self, now_seconds: f32, x: f32, y: f32) -> bool {
        let is_double = match self.armed {
            Some(armed) => {
                (now_seconds - armed.at_seconds) < WINDOW_SECONDS
                    && (x - armed.x).abs() <= TOLERANCE_PX
                    && (y - armed.y).abs() <= TOLERANCE_PX
            }
            None => false,
        };
        self.armed = if is_double {
            None
        } else {
            Some(Armed {
                at_seconds: now_seconds,
                x,
                y,
            })
        };
        is_double
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Окно строгое: клики в пределах 0.5 с -- пара, ровно на границе и позже -- нет
    /// (`(unsigned)(ts - last_ts) < window` у оригинала).
    #[test]
    fn the_window_is_strict() {
        let mut detector = DoubleClick::default();
        assert!(!detector.on_left_press(10.0, 100.0, 100.0), "первый клик");
        assert!(detector.on_left_press(10.4, 100.0, 100.0), "в окне -- пара");
        assert!(
            !detector.on_left_press(20.9, 100.0, 100.0),
            "парой разоружились, это первый клик новой пары"
        );
        assert!(
            !detector.on_left_press(21.4, 100.0, 100.0),
            "ровно WINDOW_SECONDS -- уже за окном"
        );
    }

    /// Допуск включительный по обеим осям: сдвиг ровно на 2 px ещё пара, на 3 -- нет.
    #[test]
    fn the_tolerance_is_two_pixels_inclusive() {
        let mut detector = DoubleClick::default();
        assert!(!detector.on_left_press(0.0, 100.0, 100.0));
        assert!(
            detector.on_left_press(0.1, 102.0, 98.0),
            "|dx| = 2 и |dy| = 2 -- включительно"
        );
        assert!(!detector.on_left_press(5.0, 100.0, 100.0));
        assert!(
            !detector.on_left_press(5.1, 103.0, 100.0),
            "|dx| = 3 -- мимо"
        );
    }

    /// Клики пакуются ПАРАМИ: третий подряд -- снова первый, четвёртый -- двойной.
    #[test]
    fn clicks_pair_up() {
        let mut detector = DoubleClick::default();
        assert!(!detector.on_left_press(0.0, 10.0, 10.0));
        assert!(detector.on_left_press(0.1, 10.0, 10.0));
        assert!(!detector.on_left_press(0.2, 10.0, 10.0), "третий -- первый");
        assert!(
            detector.on_left_press(0.3, 10.0, 10.0),
            "четвёртый -- двойной"
        );
    }
}
