//! Двойной клик оригинал считает САМ, в `CMouse`, а не берёт у Windows.
//!
//! `{ДИЗ}` Снимок мыши по `0x70DA40`, РОВНО 68 байт: `sub_4A8D90` (`0x4A8DB4..0x4A8DBD`) чистит
//! `memset(0x70DA40, 0, 0x44)`, `sub_4A8EF0` (`0x4A8EF0..0x4A8EFB`) раз в кадр копирует состояние
//! устройства (`sub_4AD020`: `qmemcpy(a2, this + 16, 0x44)` под `EnterCriticalSection`). `{ДИЗ}`
//! Раскладка — из того же `sub_4AD020`: после чтения гасятся поля-фронты, поля-уровни нет
//! (обнуляются `this+6,7,8`, `this+9,10`, `this+12,13`, `this+15,16`, `this+18,19,20`; уцелевают
//! `this+11`, `this+14`, `this+17`). В байтах снимка (`this+4` ≙ `0x70DA40`):
//!
//! | VA | поле | гасится при чтении |
//! |---|---|---|
//! | `0x70DA40` / `0x70DA44` | курсор `x` / `y`, float | нет |
//! | `0x70DA48` / `0x70DA4C` / `0x70DA50` | накопленные `dx` / `dy` / колесо | да |
//! | `0x70DA54` / `0x70DA58` / `0x70DA5C` | ЛКМ: нажатий / отпусканий / **удерживается** | да / да / **нет** |
//! | `0x70DA60` / `0x70DA64` / `0x70DA68` | ПКМ: нажатий / отпусканий / **удерживается** | да / да / **нет** |
//! | `0x70DA6C` / `0x70DA70` / `0x70DA74` | СКМ: — / отпусканий / **удерживается** | да / да / **нет** |
//! | `0x70DA78` / `0x70DA7C` / `0x70DA80` | **ДВОЙНОЙ КЛИК** ЛКМ / ПКМ / СКМ | да |
//!
//! Три «удерживается» совпадают с разметкой корпуса проекта (независимое подтверждение): шаг записи
//! 12 байт, четвёртой кнопки нет, последняя тройка — по флагу двойного клика на кнопку.
//!
//! Как решает оригинал. `{ДИЗ}` `sub_4AD130` — насос буферизованных событий DirectInput
//! (`GetDeviceData`, запись 16 байт: `dwOfs` → `v63`, `dwData` → `v64`, `dwTimeStamp` → `v65`);
//! `case 12/13/14` — `DIMOFS_BUTTON0/1/2`. Нажатие `case 12` (ЛКМ):
//!
//! ```text
//! *(this + 44) = v64 & 0x80;                       ; 0x70DA5C -- «удерживается»
//! ++*(this + 36);                                  ; 0x70DA54 -- счётчик нажатий
//! if ( (unsigned)(ts - *(this + 112)) < *(this + 104)   ; окно = GetDoubleClickTime()
//!   && fabs(*(this + 116) - x) <= 2.0                   ; сдвиг по X с прошлого нажатия
//!   && fabs(*(this + 120) - y) <= 2.0                   ; ...и по Y
//!   && *(this + 108) != 0 )                             ; прошлое нажатие было ПЕРВЫМ в паре
//! {
//!     *(this + 72) = 1;                            ; 0x70DA78 -- ДВОЙНОЙ КЛИК
//!     *(this + 108) = 0;
//! } else {
//!     *(this + 108) = 1;
//! }
//! *(this + 112) = ts; *(this + 116) = x; *(this + 120) = y;   ; в ОБЕИХ ветках
//! ```
//!
//! `this + 104` заполняет ctor `sub_4ACF00`: `*((_DWORD *)this + 26) = GetDoubleClickTime()`
//! `{ДИЗ}` (окно у системы); «взводы» `this+108,109,110` обнулены: первое нажатие двойным быть не
//! может. Повторено: (1) окно СТРОГО (`<`), допуск по координатам ВКЛЮЧИТЕЛЬНО (`<= 2.0`); (2)
//! допуск ПОосный (`(3, 0)` — не двойной, `(2, 2)` — двойной); (3) взвод гасится двойным: клики
//! ПАРАМИ (третий — снова «первый», двойным станет четвёртый); (4) время и позиция обновляются в
//! ОБЕИХ ветках («медленный» клик посреди серии начинает отсчёт заново).
//!
//! ОТСТУПЛЕНИЕ: `GetDoubleClickTime()` — Win32; порт берёт [`DEFAULT_INTERVAL`] = 500 мс (заводское
//! значение Windows, `HKCU\Control Panel\Mouse\DoubleClickSpeed`); число в поле
//! [`DoubleClick::interval`] (платформенный источник — одной строкой). Зовётся из
//! `crate::shell::scenes::MenuScene::on_event`: защёлкивает фронт нажатия там же, где
//! `mouse_down`, и раздаёт результат дочерним диалогам (оригинал считает ОДИН раз в `CMouse` на
//! всех потребителей снимка).

use std::time::{Duration, Instant};

/// Окно двойного клика по умолчанию ≙ заводское значение Windows, которое вернул бы `GetDoubleClickTime()`. См. «ОТСТУПЛЕНИЕ» в доке модуля. Умолчание параметра порта `ui.double_click_ms` ([`crate::core::tuning`]); новый экземпляр берёт `tuning()`.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub const DEFAULT_INTERVAL: Duration =
    Duration::from_millis(crate::core::tuning::Tuning::DEFAULT.ui.double_click_ms as u64);

/// Допуск по КАЖДОЙ оси, в пикселях, включительно `{ДИЗ sub_4AD130: fabs(...) <= 2.0 дважды}`.
pub const SLOP: i32 = 2;

/// ≙ поля `CMouse+104/108/112/116/120` для ЛКМ: окно, взвод, время и место прошлого нажатия.
///
/// Одна кнопка на экземпляр. Оригинал держит три таких набора (`+112..`, `+124..`, `+136..`) — по одному на ЛКМ/ПКМ/СКМ; порту пока нужна только левая, и заводить остальные без потребителя значило бы писать код, который никто не зовёт.
#[derive(Clone, Debug)]
pub struct DoubleClick {
    /// ≙ `CMouse+104`. Поле, а не константа: см. «ОТСТУПЛЕНИЕ».
    pub interval: Duration,
    /// ≙ `CMouse+112/116/120`: когда и где было прошлое нажатие. `None` ≙ обнулённое состояние сразу после конструктора.
    last: Option<(Instant, i32, i32)>,
    /// ≙ `CMouse+108`: прошлое нажатие было ПЕРВЫМ в паре. Конструктор оригинала ставит `0`.
    armed: bool,
}

impl Default for DoubleClick {
    fn default() -> Self {
        DoubleClick {
            interval: Duration::from_millis(u64::from(
                crate::core::tuning::tuning().ui.double_click_ms,
            )),
            last: None,
            armed: false,
        }
    }
}

impl DoubleClick {
    /// Одно нажатие ЛКМ. `true` ≙ движок взвёл бы `0x70DA78`.
    ///
    /// `now` передаётся, а не берётся здесь: оригинал считает по `dwTimeStamp` события DirectInput, то есть по времени САМОГО нажатия, а не обработки. Заодно это единственный способ проверить окно тестом, не засыпая на полсекунды.
    pub fn press(&mut self, x: i32, y: i32, now: Instant) -> bool {
        let doubled = match self.last {
            // Порядок конъюнктов сохранён формально, но не важен: все четыре обязаны выполниться. Окно — строго меньше, допуск — включительно и ПОосно.
            Some((when, last_x, last_y)) => {
                self.armed
                    && now.saturating_duration_since(when) < self.interval
                    && (last_x - x).abs() <= SLOP
                    && (last_y - y).abs() <= SLOP
            }
            None => false,
        };
        // В ОБЕИХ ветках, как в оригинале: и время, и позиция, и взвод.
        self.last = Some((now, x, y));
        self.armed = !doubled;
        doubled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, ms: u64) -> Instant {
        base + Duration::from_millis(ms)
    }

    /// Приёмка: два нажатия в окне и в допуске — двойной клик, и ТОЛЬКО второе из них.
    #[test]
    fn two_presses_inside_the_window_and_the_slop_make_exactly_one_double_click() {
        let base = Instant::now();
        let mut dc = DoubleClick::default();
        assert!(
            !dc.press(100, 100, at(base, 0)),
            "первое нажатие двойным быть не может -- взвод обнулён конструктором"
        );
        assert!(dc.press(100, 100, at(base, 100)));
    }

    /// Обе стороны окна: 499 мс — двойной, 500 мс — уже нет (сравнение СТРОГОЕ).
    #[test]
    fn the_window_is_a_strict_comparison_at_five_hundred_milliseconds() {
        let base = Instant::now();
        let mut dc = DoubleClick::default();
        dc.press(10, 10, at(base, 0));
        assert!(dc.press(10, 10, at(base, 499)), "499 мс -- внутри окна");

        let mut dc = DoubleClick::default();
        dc.press(10, 10, at(base, 0));
        assert!(
            !dc.press(10, 10, at(base, 500)),
            "ровно 500 мс -- уже НЕ двойной клик: `<`, а не `<=`"
        );
    }

    /// Обе стороны допуска, ПОосно: `(2, 2)` — ещё двойной, `(3, 0)` и `(0, 3)` — уже нет. Мутанту с евклидовым расстоянием здесь не выжить: у `(2, 2)` оно 2.83.
    #[test]
    fn the_slop_is_two_pixels_per_axis_inclusive_and_not_a_distance() {
        let base = Instant::now();
        for (dx, dy, expected) in [
            (0, 0, true),
            (2, 0, true),
            (0, 2, true),
            (2, 2, true),
            (-2, -2, true),
            (3, 0, false),
            (0, 3, false),
            (-3, 2, false),
        ] {
            let mut dc = DoubleClick::default();
            dc.press(100, 100, at(base, 0));
            assert_eq!(
                dc.press(100 + dx, 100 + dy, at(base, 50)),
                expected,
                "сдвиг ({dx}, {dy})"
            );
        }
    }

    /// Клики пакуются ПАРАМИ: третий подряд снова «первый», двойным становится четвёртый — прямое следствие `*(this + 108) = 0` в ветке сработавшего двойного клика.
    #[test]
    fn a_triple_click_is_one_double_click_and_not_two() {
        let base = Instant::now();
        let mut dc = DoubleClick::default();
        let fired: Vec<bool> = (0..4)
            .map(|i| dc.press(50, 50, at(base, i * 100)))
            .collect();
        assert_eq!(fired, vec![false, true, false, true]);
    }

    /// Промах по окну не «съедает» серию: он сам становится новым первым нажатием, и следующий клик рядом — двойной. Обновление времени в ОБЕИХ ветках проверяется именно этим.
    #[test]
    fn a_press_outside_the_window_becomes_the_new_first_click() {
        let base = Instant::now();
        let mut dc = DoubleClick::default();
        assert!(!dc.press(7, 7, at(base, 0)));
        assert!(!dc.press(7, 7, at(base, 900)), "окно пропущено");
        assert!(dc.press(7, 7, at(base, 950)), "но отсчёт начат заново");
    }

    /// ...и промах по ДОПУСКУ ведёт себя так же: позиция тоже обновляется в обеих ветках, поэтому уехавший клик становится опорным для следующего.
    #[test]
    fn a_press_outside_the_slop_becomes_the_new_first_click() {
        let base = Instant::now();
        let mut dc = DoubleClick::default();
        assert!(!dc.press(0, 0, at(base, 0)));
        assert!(!dc.press(40, 0, at(base, 50)), "уехал на 40 пикселей");
        assert!(dc.press(41, 1, at(base, 100)), "опора теперь в (40, 0)");
    }
}
