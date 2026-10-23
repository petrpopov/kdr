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

    /// Сколько держит активность видимая смерть цели: `{ДИЗ 0x52FFBA}` `addss [0x682AB8]`, `3.0f`.
    pub const DEATH_HOLD_SECONDS: f32 = 3.0;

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

    /// Наблюдатель смерти тела, за которым следят (вторая vtable `EntityTake`, `sub_52FF50`, `{ДИЗ 0x52FF76..0x52FFF8}`): `next_at = 0`; если тело нарисовано — наведение на место смерти и `next_at = now + 3.0` (`[0x682AB8]`): активность и ход ИИ держатся 3 с, потом `Update` отпустит занавес;
    /// затем слот 3 `CameraDevice` с «нарисовано» — невидимая смерть возвращает занавес сразу. Подписка одноразовая у оригинала (отписка в `0x52FFDD`); повторный вызов у порта — пустой ход.
    pub fn on_target_death(&mut self, now: f32, drawn: bool) -> TakeUpdate {
        self.next_at = 0.0;
        if drawn {
            self.next_at = now + Self::DEATH_HOLD_SECONDS;
        }
        TakeUpdate {
            focus: drawn,
            curtain: Some(drawn),
            alive: true,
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

/// Что сделал один [`DamageTake::update`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageUpdate {
    /// Первое наведение (`LookAt(точка, 0.2)`, `{ДИЗ 0x52A9B5..0x52A9C3}`) — точка уже с подъёмом на метр.
    pub focus: Option<[f32; 3]>,
    /// Слот 3 `CameraDevice` с `1` (`{ДИЗ 0x52A9C6..0x52A9D3}`): занавес вниз.
    pub request_world: bool,
    /// Слот 3 с `0` (`{ДИЗ 0x52A9FB..0x52AA0F}`): занавес вернуть.
    pub release_world: bool,
    /// Ответ `Update`: активность жива (`{ДИЗ 0x52A9E8}` держит, дальше — `running`).
    pub alive: bool,
}

/// `AIUtilsDetail::DamageTake` (ctor `sub_524A40`, `Update` `sub_52A970`, обработчик `sub_52FE20`): обёртка активности, которую `CameramanImp` надевает при бите маски `0x80` (на ходу ИИ — всегда; слоты 3, 4, 8, не выстрела).
/// Слушает шину игры: урон (событие `5`) нарисованному телу в пирамиде камеры — точка `тело + 1 м`, `until = now + 0.2`; смерть (событие `3`) нарисованного — `until = now + 0.3`. Наведение ([`Self::update`]) срабатывает ОДИН раз (`handled`) и только если событие пришло до первого `Update`; позднее событие даёт лишь удержание и отпускание занавеса.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageTake {
    owner: usize,
    handled: bool,
    point: Option<[f32; 3]>,
    until: f32,
}

impl DamageTake {
    /// Удержание после урона, секунды (`{ДИЗ 0x52FEC5}` `[0x6833C0] = 0.2f`).
    pub const DAMAGE_HOLD_SECONDS: f32 = 0.2;
    /// Удержание после смерти, секунды (`{ДИЗ 0x52FF2C}` `[0x685650] = 0.3f`).
    pub const DEATH_HOLD_SECONDS: f32 = 0.3;

    /// Обёртка активности тела `owner`: `handled = 0`, точка пуста, `until = 0` (`sub_524A40`).
    #[must_use]
    pub fn new(owner: usize) -> Self {
        Self {
            owner,
            handled: false,
            point: None,
            until: 0.0,
        }
    }

    /// Чья активность обёрнута.
    #[must_use]
    pub const fn owner(self) -> usize {
        self.owner
    }

    /// Событие `5` (урон): `point` — `Some(тело + 1 м)`, если жертва нарисована И точка в пирамиде камеры (`{ДИЗ 0x52FE4B..0x52FEA1}`); иначе обработчик молчит.
    pub fn damage(&mut self, now: f32, point: Option<[f32; 3]>) {
        if let Some(point) = point {
            self.point = Some(point);
            self.until = now + Self::DAMAGE_HOLD_SECONDS;
        }
    }

    /// Событие `3` (смерть): `point` — `Some(тело + 1 м)`, если жертва нарисована (без проверки кадра, `{ДИЗ 0x52FEE9..0x52FF3C}`).
    pub fn death(&mut self, now: f32, point: Option<[f32; 3]>) {
        if let Some(point) = point {
            self.point = Some(point);
            self.until = now + Self::DEATH_HOLD_SECONDS;
        }
    }

    /// Один `Update` (`sub_52A970`): единственное наведение, удержание, отпускание; внутреннего take у этого объекта нет (его `Update` — у [`EntityTake`]), ответ — `running`.
    pub fn update(&mut self, now: f32, running: bool) -> DamageUpdate {
        let mut out = DamageUpdate {
            focus: None,
            request_world: false,
            release_world: false,
            alive: running,
        };
        if !self.handled {
            if let Some(point) = self.point {
                out.focus = Some(point);
                out.request_world = true;
            }
            self.handled = true;
        }
        if self.until > now {
            out.alive = true;
            return out;
        }
        if self.until != 0.0 {
            self.until = 0.0;
            out.release_world = true;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Точка наведения поднята на метр над местом тела; x и y не трогаются.
    #[test]
    fn the_focus_point_is_a_metre_above_the_body() {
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

    /// Нет тела (`body == None`): ветка `running && body` не взводит и не гасит ничего — срок
    /// остаётся от прошлого наведения.
    #[test]
    fn a_missing_body_is_neither_focused_nor_blanked() {
        let mut take = EntityTake::new(2, 2);
        assert!(take.update(1.0, true, Some(true)).focus);
        let update = take.update(1.05, true, None);
        assert_eq!(
            update,
            TakeUpdate {
                focus: false,
                curtain: None,
                alive: true
            }
        );
        // Срок остался прежним: на 1.2 ещё рано, сразу после — наведение.
        assert!(!take.update(1.2, true, Some(true)).focus);
        assert!(take.update(1.201, true, Some(true)).focus);
    }

    /// Погашенный take не наводит камеру, не просит занавес и не взводит таймер (решение порта).
    #[test]
    fn a_suspended_take_never_focuses_or_re_arms() {
        let mut take = EntityTake::new(3, 3);
        take.suspend();
        for step in 0..10 {
            let update = take.update(1.0 + step as f32 * 0.3, true, Some(true));
            assert!(!update.focus);
            assert_eq!(update.curtain, None);
        }
        // Конец активности: удержания нет, занавес не отпускается — он и не опускался.
        assert_eq!(
            take.update(5.0, false, Some(true)),
            TakeUpdate {
                focus: false,
                curtain: None,
                alive: false
            }
        );
        // ...но новый объект (новая активность) снова живой.
        assert!(EntityTake::new(3, 3).update(1.0, true, Some(true)).focus);
    }

    /// Сломанные часы таймер не сдвигают и срока не дают; негодный период откатывается к 0,2 с.
    #[test]
    fn a_take_ignores_non_finite_clocks() {
        let mut take = EntityTake::new(1, 1);
        assert!(take.update(5.0, true, Some(true)).focus);
        assert!(!take.update(f32::NAN, true, Some(true)).focus);
        assert!(!take.update(5.2, true, Some(true)).focus);
        assert!(
            take.update(5.201, true, Some(true)).focus,
            "срок не сдвинут NaN"
        );
        for broken in [-3.0, f32::NAN] {
            let mut take = EntityTake::with_period(1, 1, broken);
            assert!(take.update(1.0, true, Some(true)).focus);
            assert!(!take.update(1.2, true, Some(true)).focus, "период {broken}");
            assert!(
                take.update(1.201, true, Some(true)).focus,
                "период {broken}"
            );
        }
    }

    /// Видимая смерть цели держит активность 3 с и просит мир; невидимая — отпускает занавес сразу и ничего не держит (`sub_52FF50`).
    #[test]
    fn a_visible_death_holds_the_activity_for_three_seconds_an_invisible_one_does_not() {
        let mut take = EntityTake::new(4, 9);
        assert!(take.update(1.0, true, Some(true)).focus);
        let seen = take.on_target_death(1.1, true);
        assert_eq!(
            seen,
            TakeUpdate {
                focus: true,
                curtain: Some(true),
                alive: true
            }
        );
        // Цели больше нет, активность кончилась: take держит ещё 3 с.
        assert!(take.update(3.0, false, None).alive, "до 1.1 + 3.0 жив");
        let late = take.update(4.2, false, None);
        assert_eq!(
            late,
            TakeUpdate {
                focus: false,
                curtain: Some(false),
                alive: false
            },
            "на границе 3 с занавес возвращается и take умирает"
        );

        let mut take = EntityTake::new(4, 9);
        assert!(take.update(1.0, true, Some(true)).focus);
        let unseen = take.on_target_death(1.1, false);
        assert_eq!(unseen.curtain, Some(false));
        assert!(!unseen.focus);
        assert!(
            !take.update(1.2, false, None).alive,
            "невидимая смерть активность не держит"
        );
    }

    /// `DamageTake`: наведение один раз и только если событие пришло до первого `Update`; позднее — лишь удержание 0,2 / 0,3 с и отпускание.
    #[test]
    fn a_damage_take_focuses_once_and_only_for_an_event_before_its_first_update() {
        let mut early = DamageTake::new(5);
        early.damage(1.0, Some([1.0, 2.0, 1.0]));
        let first = early.update(1.0, true);
        assert_eq!(first.focus, Some([1.0, 2.0, 1.0]));
        assert!(first.request_world);
        assert!(first.alive);
        let second = early.update(1.05, true);
        assert_eq!(second.focus, None, "один раз (`handled`)");
        // Удержание до 1.2, затем отпускание.
        assert!(early.update(1.1, false).alive);
        let released = early.update(1.21, false);
        assert!(released.release_world);
        assert!(!released.alive);

        let mut late = DamageTake::new(5);
        assert_eq!(late.update(1.0, true).focus, None);
        late.death(1.5, Some([0.0, 0.0, 1.0]));
        let after = late.update(1.6, false);
        assert_eq!(after.focus, None, "урон после первого Update только держит");
        assert!(after.alive, "смерть держит 0,3 с");
        assert!(late.update(1.81, false).release_world);
    }

    /// События о невидимой жертве (или о точке вне кадра) обработчик не регистрирует.
    #[test]
    fn a_damage_take_ignores_events_the_handler_filters_out() {
        let mut take = DamageTake::new(1);
        take.damage(1.0, None);
        take.death(1.0, None);
        let update = take.update(1.0, false);
        assert_eq!(update.focus, None);
        assert!(!update.alive);
        assert!(!update.release_world);
    }
}
