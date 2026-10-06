//! `AIUtilsDetail::EntityTake` (`0x52AA30`): таймер, по которому камера ЕДЕТ за действующим телом.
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
//! Конструктор (`0x524C70`–`0x524C94`):
//!
//! ```asm
//! 0x524C86  c7470c00000000     mov dword ptr [edi + 0xc], 0            ; next_at = 0
//! 0x524C8D  c74710cdcc4c3e     mov dword ptr [edi + 0x10], 0x3e4ccccd  ; period  = 0.2f
//! 0x524C94  894f14             mov dword ptr [edi + 0x14], ecx         ; target  = entity
//! ```
//!
//! Тик (`sub_52AA30`) сравнивает `+0x0C` с ЧАСАМИ УРОВНЯ и переводит строго вперёд от «сейчас»
//! (отставший кадр не порождает пачку догоняющих наведений):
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
//! **Период РАВЕН длительности твина** (0.2 с): камера едет непрерывно, каждый `LookAt` чистит
//! очередь предыдущего (`sub_523EA0` перед `sub_494300`). У порта это даром:
//! [`crate::level::camera::Camera::fly_to`] стартует от текущей интерполированной позы.
//!
//! # Кадр слежения целиком (`sub_52AA30`, `{ДИЗ 0x52AA30..0x52AB4B}`)
//!
//! ```text
//! if (running && body && нарисовано(body)) {          // 0x52AA5F..0x52AA7C
//!     if (now > next_at) { next_at = now + 0.2; LookAt(тело + 1 м, 0.2); CameraDevice.slot3(1) }   // 0x52AA86..0x52AAD7
//!     return alive                                     // 0x52AADA
//! }
//! if (running && body) next_at = 0                     // 0x52AAEF: НЕ нарисовано — ничего
//! if (next_at > now) return alive                      // 0x52AB05: удержание 0,2 с после конца
//! if (next_at != 0) { next_at = 0; CameraDevice.slot3(0) }   // 0x52AB10..0x52AB25
//! return running                                       // 0x52AB28..0x52AB37 (внутреннего take нет)
//! ```
//!
//! [`EntityTake::update`] — эта лестница как чистая функция: что сказать камере и занавесу, и жив ли take. Конструктор (`0x524C86`) кладёт `next_at = 0`: первый `Update` срабатывает сразу, ручного первого `LookAt` при постройке НЕТ. Невидимое (не нарисованное) тело камеру не трогает вовсе.
//!
//! # Выводы, не находки
//!
//! * кто заводит `EntityTake` — слоты 3/4/7/8 `CameramanImp` при ПОСТРОЕНИИ активности (`level::scene::GameScene::build_camera_take`);
//! * [`EntityTake::suspend`] — РЕШЕНИЕ ПОРТА (его док).

/// Тикающий таймер наведения камеры на одно тело: `AIUtilsDetail::EntityTake` (`0x52AA30`), созданный `CameramanImp` слотами 3/4/7/8 (`sub_52AB50`, `sub_52AC50`, `sub_52AD60`, `sub_52AEC0`).
///
/// Чистая логика времени и видимости: ни камеры, ни рендера, ни сцены; владелец сам исполняет то, что сказал [`EntityTake::update`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntityTake {
    target: usize,
    owner: usize,
    next_at: f32,
    period: f32,
    suspended: bool,
}

/// Что решил один [`EntityTake::update`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TakeUpdate {
    /// Выдать `LookAt(тело + 1 м, 0.2)` (`EntityFocus`, `0x52AAB8`).
    pub focus: bool,
    /// Вызвать слот 3 `CameraDevice` (`sub_54F3C0`): `Some(true)` — занавес вниз (`0x52AAD7`), `Some(false)` — занавес вернуть (`0x52AB25`).
    pub curtain: Option<bool>,
    /// Ответ `Update`: активность жива (`0x52AADA`/`0x52AB37`).
    pub alive: bool,
}

impl EntityTake {
    /// Как часто переиздаётся `LookAt`, секунды.
    ///
    /// ДОКАЗАНО ДИЗАССЕМБЛЕРОМ: `0x524C8D mov dword ptr [edi + 0x10], 0x3e4ccccd`, `0x3E4CCCCD` = `0.2f`. Столько же длится сам твин ([`crate::level::camera::Camera::LOOK_AT_SECONDS`], иммедиат `0x52AA9C`): совпадение не случайное, оно и делает слежение непрерывным.
    pub const PERIOD_SECONDS: f32 = 0.2;

    /// На сколько выше позиции тела смотрит камера, `sub_530660`.
    ///
    /// ДОКАЗАНО ДИЗАССЕМБЛЕРОМ + PE: `0x530689 addss xmm0, dword ptr [0x68210c]`, четыре байта по `0x68210C` — `00 00 80 3f` = `1.0f`. Прибавляется ТОЛЬКО к `z`; `x`/`y` как есть.
    pub const FOCUS_HEIGHT: f32 = 1.0;

    /// Завести слежение за `target` для активности тела `owner`: `next_at = 0` (`0x524C86`), первый [`Self::update`] срабатывает сразу.
    #[must_use]
    pub fn new(target: usize, owner: usize) -> Self {
        Self::with_period(target, owner, Self::PERIOD_SECONDS)
    }

    /// [`Self::new`] с явным периодом: для тестов, которым нужен срок, отличный от поставляемого.
    #[must_use]
    pub fn with_period(target: usize, owner: usize, period: f32) -> Self {
        let period = if period.is_finite() && period > 0.0 {
            period
        } else {
            Self::PERIOD_SECONDS
        };
        Self {
            target,
            owner,
            next_at: 0.0,
            period,
            suspended: false,
        }
    }

    /// За кем едет камера.
    #[must_use]
    pub const fn target(self) -> usize {
        self.target
    }

    /// Чья активность держит этот take: пока она идёт (и 0,2 с после неё), активность тела «занята».
    #[must_use]
    pub const fn owner(self) -> usize {
        self.owner
    }

    /// Период повтора этого таймера.
    #[must_use]
    #[cfg(test)]
    pub const fn period(self) -> f32 {
        self.period
    }

    /// Когда наступит следующий срок, по часам уровня (`0` — «ничего не взведено»).
    #[must_use]
    #[cfg(any(test, feature = "internals"))]
    pub const fn next_at(self) -> f32 {
        self.next_at
    }

    /// Один `EntityTake::Update` (`sub_52AA30`): `running` — активность ещё идёт, `body` — `Some(нарисовано)`, если целевое тело существует, иначе `None`.
    ///
    /// Сравнения строгие и в ту же сторону, что у оригинала (`comiss now, next_at` + `jbe`: срок только при `now > next_at`); срок отсчитывается от «сейчас», отставший кадр не порождает пачку догоняющих наведений. Нефинитные часы срока не дают.
    pub fn update(&mut self, now: f32, running: bool, body: Option<bool>) -> TakeUpdate {
        if !now.is_finite() {
            return TakeUpdate {
                focus: false,
                curtain: None,
                alive: true,
            };
        }
        if running {
            if let Some(drawn) = body {
                if drawn {
                    // {ДИЗ 0x52AA86..0x52AAD7}: наведение и «занавес вниз» — вместе, раз в период.
                    // Погашенный (игрок взял камеру) не взводится вовсе: ни наведения, ни занавеса, `next_at` стоит.
                    let focus = now > self.next_at && !self.suspended;
                    if focus {
                        self.next_at = now + self.period;
                    }
                    return TakeUpdate {
                        focus,
                        curtain: focus.then_some(true),
                        alive: true,
                    };
                }
                // {ДИЗ 0x52AAEF}: тело не нарисовано — таймер гасится, этот take занавес больше не отпустит.
                self.next_at = 0.0;
            }
        }
        // {ДИЗ 0x52AB05}: удержание после конца активности — она и весь ход ИИ ждут.
        if self.next_at > now {
            return TakeUpdate {
                focus: false,
                curtain: None,
                alive: true,
            };
        }
        // {ДИЗ 0x52AB10..0x52AB25}: отпускание только если что-то было взведено.
        let release = self.next_at != 0.0;
        if release {
            self.next_at = 0.0;
        }
        TakeUpdate {
            focus: false,
            curtain: release.then_some(false),
            alive: running,
        }
    }

    /// ⚠️ **РЕШЕНИЕ ПОРТА, не воспроизведение.** Погасить наведение до конца активности: то, что делает порт, когда игрок сам взялся за камеру.
    ///
    /// Почему это вопрос: любой ручной ввод камеры зовёт [`crate::level::camera::Camera::cancel_flight`], а таймер через 0.2 с выдал бы новый `LookAt` и вырвал камеру обратно: игрок не смог бы отвести взгляд, пока тело идёт. В оригинале ответа нет: показывать ли активность решает маска опций камеры (`sub_5284D0`),
    /// а что делает мышь ВО ВРЕМЯ показа, не разобрано. Погашенный не оживает: слежение вернётся со СЛЕДУЮЩЕЙ активностью, для которой заводится новый [`EntityTake`]. Ни наведения, ни просьбы занавесу, таймер стоит. Записано в `oracle/KNOWN_DIVERGENCES.md`.
    pub fn suspend(&mut self) {
        self.suspended = true;
    }

    /// Погашен ли таймер ([`Self::suspend`]).
    #[must_use]
    #[cfg(any(test, feature = "internals"))]
    pub const fn is_suspended(self) -> bool {
        self.suspended
    }

    /// Куда смотреть: позиция тела плюс [`Self::FOCUS_HEIGHT`] по `z` (`sub_530660`).
    #[must_use]
    pub fn focus_point(position: [f32; 3]) -> [f32; 3] {
        [position[0], position[1], position[2] + Self::FOCUS_HEIGHT]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Поставляемые числа: период 0.2 (`0x524C8D`) и подъём точки наведения на 1.0 (`0x68210C`).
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

    /// Свежий take (`next_at = 0`, `0x524C86`) наводит камеру на первом же `Update` видимого тела и просит занавес вниз; следующее наведение — через период, строго `now > next_at`.
    #[test]
    fn a_fresh_take_focuses_at_once_on_a_drawn_body_and_then_once_per_period() {
        let mut take = EntityTake::new(7, 7);
        assert_eq!(take.target(), 7);
        let first = take.update(10.0, true, Some(true));
        assert_eq!(
            first,
            TakeUpdate {
                focus: true,
                curtain: Some(true),
                alive: true
            }
        );
        assert!(
            !take.update(10.2, true, Some(true)).focus,
            "ровно срок — ещё не срок"
        );
        assert!(take.update(10.201, true, Some(true)).focus);
        assert!(!take.update(10.3, true, Some(true)).focus);
    }

    /// Невидимое тело камеру не трогает: ни наведения, ни занавеса, ни удержания — и активность не ждёт (`0x52AAEF`).
    #[test]
    fn an_undrawn_body_never_moves_the_camera_or_holds_the_activity() {
        let mut take = EntityTake::new(3, 3);
        for step in 0..20 {
            let update = take.update(1.0 + step as f32 * 0.1, true, Some(false));
            assert_eq!(
                update,
                TakeUpdate {
                    focus: false,
                    curtain: None,
                    alive: true
                }
            );
        }
        let ended = take.update(4.0, false, Some(false));
        assert_eq!(
            ended,
            TakeUpdate {
                focus: false,
                curtain: None,
                alive: false
            },
            "активность кончилась — take умер сразу, без удержания и без отпускания занавеса"
        );
    }

    /// Хвост: после конца активности take держит её 0,2 с от последнего наведения, затем один раз отпускает занавес (`0x52AB05`, `0x52AB25`) и умирает.
    #[test]
    fn a_drawn_take_holds_the_ended_activity_for_the_period_then_releases_the_curtain() {
        let mut take = EntityTake::new(1, 1);
        assert!(take.update(5.0, true, Some(true)).focus);
        // Активность кончилась на 5.1: удержание до 5.2.
        assert_eq!(
            take.update(5.1, false, Some(true)),
            TakeUpdate {
                focus: false,
                curtain: None,
                alive: true
            }
        );
        assert_eq!(
            take.update(5.2, false, Some(true)),
            TakeUpdate {
                focus: false,
                curtain: Some(false),
                alive: false
            },
            "ровно срок — не больше next_at, значит отпускание и конец"
        );
    }

    /// Поставляемая особенность: тело было нарисовано (занавес попрошен), но посреди активности пропало из вида — `next_at` обнулён, и `slot3(0)` этот take не позовёт никогда (`0x52AAEF`).
    #[test]
    fn a_body_that_leaves_the_view_mid_activity_is_never_released() {
        let mut take = EntityTake::new(2, 2);
        assert_eq!(take.update(1.0, true, Some(true)).curtain, Some(true));
        let gone = take.update(1.1, true, Some(false));
        assert_eq!(gone.curtain, None);
        assert!(gone.alive);
        let ended = take.update(1.2, false, Some(false));
        assert_eq!(
            ended,
            TakeUpdate {
                focus: false,
                curtain: None,
                alive: false
            },
            "set_camera_take(false) не зовётся: флаг формы остаётся «мир показан»"
        );
    }

    /// Нет тела (`body == None`): ветка `running && body` не взводит и не гасит ничего.
    #[test]
    fn a_missing_body_is_neither_focused_nor_blanked() {
        let mut take = EntityTake::new(2, 2);
        assert!(take.update(1.0, true, Some(true)).focus);
        let armed = take.next_at();
        let update = take.update(1.05, true, None);
        assert!(update.alive);
        assert_eq!(
            take.next_at(),
            armed,
            "ветка `running && body` не сработала"
        );
    }

    /// Погашенный take не наводит камеру, не просит занавес и не взводит таймер (решение порта).
    #[test]
    fn a_suspended_take_never_focuses_or_re_arms() {
        let mut take = EntityTake::new(3, 3);
        take.suspend();
        assert!(take.is_suspended());
        let update = take.update(1.0, true, Some(true));
        assert!(!update.focus);
        assert_eq!(update.curtain, None);
        assert_eq!(take.next_at(), 0.0);
        // ...но новый объект (новая активность) снова живой.
        assert!(EntityTake::new(3, 3).update(1.0, true, Some(true)).focus);
    }

    /// Сломанные часы таймер не сдвигают и срока не дают.
    #[test]
    fn a_take_ignores_non_finite_clocks() {
        let mut take = EntityTake::new(1, 1);
        assert!(take.update(5.0, true, Some(true)).focus);
        let before = take.next_at();
        assert!(!take.update(f32::NAN, true, Some(true)).focus);
        assert_eq!(take.next_at(), before);
        // ...и негодный период откатывается к поставляемому.
        assert_eq!(EntityTake::with_period(1, 1, -3.0).period(), 0.2);
        assert_eq!(EntityTake::with_period(1, 1, f32::NAN).period(), 0.2);
    }
}
