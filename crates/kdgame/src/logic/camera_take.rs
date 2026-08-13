//! `AIUtilsDetail::EntityTake` (`0x52AA30`) — таймер, по которому камера ЕДЕТ за действующим телом.
//!
//! Механизм оригинала, доказанный дизассемблером целиком:
//!
//! ```text
//! CameramanImp::slot3 (sub_52AB50)  ->  создаёт EntityTake{период 0.2, цель = тело}
//!    | Cameraman тикает его слотом 1 каждый кадр
//! EntityTake::Update (sub_52AA30) — раз в 0.2 с ->  EntityFocus{secs 0.2}.visit(тело)
//!    |
//! EntityFocus::visit (sub_530660) -> CameraDevice::LookAt(позиция_тела + (0,0,1.0), 0.2)
//!    |
//! sub_5500D0 -> sub_523EA0 -> sub_494300 = Cameraman::MoveTo, eye = точка − dir*11
//! ```
//!
//! # Что здесь ДОКАЗАНО ДИЗАССЕМБЛЕРОМ
//!
//! Конструктор (`0x524C70`–`0x524C94`) кладёт три поля подряд:
//!
//! ```asm
//! 0x524C86  c7470c00000000     mov dword ptr [edi + 0xc], 0            ; next_at = 0
//! 0x524C8D  c74710cdcc4c3e     mov dword ptr [edi + 0x10], 0x3e4ccccd  ; period  = 0.2f
//! 0x524C94  894f14             mov dword ptr [edi + 0x14], ecx         ; target  = entity
//! ```
//!
//! Тик (`sub_52AA30`) сравнивает поле `+0x0C` с ЧАСАМИ УРОВНЯ и переводит его строго вперёд от
//! «сейчас», а не от прошлого срока — то есть отставший кадр не порождает пачку догоняющих
//! наведений:
//!
//! ```asm
//! 0x52AA7E  movss xmm1, dword ptr [0x70d960]   ; часы уровня — те же, что у порта в clock_seconds
//! 0x52AA86  comiss xmm1, dword ptr [esi + 0xc]
//! 0x52AA8A  jbe 0x52aada                       ; ещё не срок — выйти, ничего не делая
//! 0x52AA8C  movss xmm0, dword ptr [esi + 0x10] ; период
//! 0x52AA91  addss xmm0, xmm1                   ; next = now + период
//! 0x52AA9C  mov dword ptr [ebp - 0x10], 0x3e4ccccd  ; визитор EntityFocus{secs = 0.2}
//! 0x52AAA3  movss dword ptr [esi + 0xc], xmm0
//! 0x52AAB8  call dword ptr [eax + 0x10]        ; слот 4 сущности -> EntityFocus::visit
//! ```
//!
//! Точка наведения — позиция тела ПЛЮС МЕТР ВВЕРХ (`sub_530660`):
//!
//! ```asm
//! 0x530684  movss xmm0, dword ptr [ebp - 4]        ; z позиции тела (sub_546990)
//! 0x530689  addss xmm0, dword ptr [0x68210c]       ; [0x68210C] = 00 00 80 3f = 1.0f
//! 0x53069A  movss xmm0, dword ptr [esi + 4]        ; secs визитора
//! 0x5306A9  call dword ptr [eax + 8]               ; CameraDevice::LookAt(точка, secs)
//! ```
//!
//! ⭐ **Период РАВЕН длительности твина** (0.2 с и там и там) ⇒ камера едет непрерывно: каждый
//! новый `LookAt` чистит очередь предыдущего (`sub_523EA0` перед `sub_494300`), а не копит твины.
//! У порта это воспроизводится даром — [`crate::level::camera::Camera::fly_to`] стартует полёт
//! `from: self.pose`, то есть от текущей (уже интерполированной) позы.
//!
//! # Что здесь ВЫВОД, а не находка
//!
//! * **Кто заводит `EntityTake`.** Событие, дёргающее `CameramanImp` слот 3, не разобрано (лид —
//!   `AIUtilsDetail::CameraSpectator`). Порт заводит объект там же, где уже спрашивает маску:
//!   при постройке активности, у которой `camera_follows == true`
//!   (`level::scene::GameScene::look_at_shown_activity`). Влияет на то, *когда* включается
//!   слежение, не на то, *как* оно работает.
//! * **`next_at` при рождении.** В оригинале это `0`, то есть первый `Update` срабатывает сразу.
//!   Порт выдаёт первое наведение сам, в момент постройки активности, и заводит таймер на
//!   `now + period` — наблюдаемо то же самое (`LookAt` в момент старта, следующий через 0.2 с),
//!   но без зависимости от того, что `clock_seconds` монотонно растёт от нуля.
//! * **[`EntityTake::suspend`] — РЕШЕНИЕ ПОРТА, а не воспроизведение.** См. его собственный док.

/// Тикающий таймер наведения камеры на одно тело — `AIUtilsDetail::EntityTake` (`0x52AA30`),
/// созданный `CameramanImp` слотом 3 (`sub_52AB50`).
///
/// Чистая логика времени: ни камеры, ни рендера, ни сцены здесь нет — владелец сам решает, что
/// делать, когда таймер сказал «срок» ([`EntityTake::due`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntityTake {
    target: usize,
    next_at: f32,
    period: f32,
    suspended: bool,
}

impl EntityTake {
    /// Как часто переиздаётся `LookAt`, в секундах.
    ///
    /// PROVED BY DISASSEMBLER: `0x524C8D mov dword ptr [edi + 0x10], 0x3e4ccccd`, и `0x3E4CCCCD`
    /// это `0.2f`. Ровно столько же длится и сам твин
    /// ([`crate::level::camera::Camera::LOOK_AT_SECONDS`], иммедиат `0x52AA9C`) — совпадение не
    /// случайное, оно и делает слежение непрерывным.
    pub const PERIOD_SECONDS: f32 = 0.2;

    /// На сколько выше позиции тела смотрит камера — `sub_530660`.
    ///
    /// PROVED BY DISASSEMBLER + PE: `0x530689 addss xmm0, dword ptr [0x68210c]`, и четыре байта по
    /// `0x68210C` — `00 00 80 3f` = `1.0f`. Прибавляется ТОЛЬКО к `z`; `x`/`y` берутся как есть.
    pub const FOCUS_HEIGHT: f32 = 1.0;

    /// Завести слежение за `target`, начиная отсчёт от `now` (часы уровня, `dword_70D960`).
    ///
    /// Первый срок — `now + `[`Self::PERIOD_SECONDS`]: первое наведение владелец делает сам, в
    /// момент постройки активности (см. модульный док, «что здесь вывод»).
    #[must_use]
    pub fn new(target: usize, now: f32) -> Self {
        Self::with_period(target, now, Self::PERIOD_SECONDS)
    }

    /// [`Self::new`] с явным периодом — для тестов, которым нужен срок, отличный от шипнутого.
    #[must_use]
    pub fn with_period(target: usize, now: f32, period: f32) -> Self {
        let period = if period.is_finite() && period > 0.0 {
            period
        } else {
            Self::PERIOD_SECONDS
        };
        Self {
            target,
            next_at: if now.is_finite() {
                now + period
            } else {
                period
            },
            period,
            suspended: false,
        }
    }

    /// За кем едет камера.
    #[must_use]
    pub const fn target(self) -> usize {
        self.target
    }

    /// Период повтора этого таймера.
    #[must_use]
    pub const fn period(self) -> f32 {
        self.period
    }

    /// Когда наступит следующий срок, по часам уровня.
    #[must_use]
    pub const fn next_at(self) -> f32 {
        self.next_at
    }

    /// Пора ли переиздавать `LookAt`.
    ///
    /// Сравнение СТРОГОЕ и в ту же сторону, что у оригинала: `comiss now, next` + `jbe` уходит
    /// мимо, то есть срабатывает только `now > next`. Нефинитное `now` срока не даёт — таймер, у
    /// которого часы сломались, лучше молчащего, чем стреляющего каждый кадр.
    #[must_use]
    pub fn due(self, now: f32) -> bool {
        !self.suspended && now.is_finite() && now > self.next_at
    }

    /// Отметить срок отработанным: `next = now + period` (`0x52AA91`/`0x52AAA3`).
    ///
    /// Именно от `now`, а не от прежнего `next_at`: после длинного кадра оригинал НЕ выдаёт пачку
    /// пропущенных наведений, он просто отсчитывает период заново.
    pub fn arm(&mut self, now: f32) {
        if now.is_finite() {
            self.next_at = now + self.period;
        }
    }

    /// ⚠️ **РЕШЕНИЕ ПОРТА, не воспроизведение.** Погасить таймер до конца активности — то, что
    /// делает порт, когда игрок сам взялся за камеру.
    ///
    /// Почему это вообще вопрос: любой ручной ввод камеры зовёт
    /// [`crate::level::camera::Camera::cancel_flight`], а таймер через 0.2 с выдал бы новый
    /// `LookAt` и вырвал камеру обратно — игрок физически не смог бы отвести взгляд, пока тело
    /// идёт. В оригинале ответа нет: показывать ли активность вообще, решает маска опций камеры
    /// (`sub_5284D0`), а что делает мышь ВО ВРЕМЯ показа — не разобрано.
    ///
    /// Погашенный таймер не оживает: слежение вернётся со СЛЕДУЮЩЕЙ активностью, для которой
    /// заводится новый [`EntityTake`]. Записано в `oracle/KNOWN_DIVERGENCES.md`.
    pub fn suspend(&mut self) {
        self.suspended = true;
    }

    /// Погашен ли таймер ([`Self::suspend`]).
    #[must_use]
    pub const fn is_suspended(self) -> bool {
        self.suspended
    }

    /// Куда смотреть: позиция тела плюс [`Self::FOCUS_HEIGHT`] по `z` — `sub_530660`.
    #[must_use]
    pub fn focus_point(position: [f32; 3]) -> [f32; 3] {
        [position[0], position[1], position[2] + Self::FOCUS_HEIGHT]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Шипнутые числа: период 0.2 (`0x524C8D`) и подъём точки наведения на 1.0 (`0x68210C`).
    #[test]
    fn the_camera_takes_numbers_are_the_originals() {
        assert_eq!(EntityTake::PERIOD_SECONDS, 0.2);
        assert_eq!(EntityTake::FOCUS_HEIGHT, 1.0);
        assert_eq!(
            EntityTake::focus_point([3.0, -4.0, 0.5]),
            [3.0, -4.0, 1.5],
            "метр прибавляется только к z"
        );
    }

    /// Свежий таймер молчит до конца первого периода, потом требует наведения — и после `arm`
    /// снова молчит ровно период.
    #[test]
    fn a_fresh_camera_take_fires_once_per_period() {
        let mut take = EntityTake::new(7, 10.0);
        assert_eq!(take.target(), 7);
        assert!(!take.due(10.0));
        assert!(
            !take.due(10.2),
            "сравнение строгое: ровно срок — ещё не срок"
        );
        assert!(take.due(10.201));

        take.arm(10.201);
        assert!(!take.due(10.4));
        assert!(take.due(10.402));
    }

    /// Пропущенный кадр НЕ порождает пачку догоняющих наведений: срок считается от «сейчас».
    #[test]
    fn a_long_frame_does_not_queue_up_missed_camera_focuses() {
        let mut take = EntityTake::new(0, 0.0);
        // Один кадр длиной в пять периодов.
        assert!(take.due(1.0));
        take.arm(1.0);
        assert!(!take.due(1.1), "следующий срок — 1.2, а не 0.4");
        assert!(take.due(1.21));
    }

    /// Погашенный таймер не срабатывает больше никогда — решение порта из [`EntityTake::suspend`].
    #[test]
    fn a_suspended_camera_take_never_fires_again() {
        let mut take = EntityTake::new(3, 0.0);
        take.suspend();
        assert!(take.is_suspended());
        assert!(!take.due(1.0));
        take.arm(1.0);
        assert!(!take.due(100.0));
        // ...но новый объект (= новая активность) снова живой.
        assert!(EntityTake::new(3, 0.0).due(1.0));
    }

    /// Сломанные часы таймер не сдвигают и срока не дают.
    #[test]
    fn a_camera_take_ignores_non_finite_clocks() {
        let mut take = EntityTake::new(1, 5.0);
        assert!(!take.due(f32::NAN));
        assert!(!take.due(f32::INFINITY - f32::INFINITY));
        let before = take.next_at();
        take.arm(f32::NAN);
        assert_eq!(take.next_at(), before);
        // ...и негодный период откатывается к шипнутому.
        assert_eq!(EntityTake::with_period(1, 0.0, -3.0).period(), 0.2);
        assert_eq!(EntityTake::with_period(1, 0.0, f32::NAN).period(), 0.2);
    }
}
