//! `ThrowActivity` — бросок гранаты, размазанный по кадрам. Брат
//! [`crate::logic::shoot_activity::ShootActivity`] с тем же контрактом [`crate::logic::activity::Activity`]:
//! объект фабрики (`sub_5AE600` строит `GrenadeThrowManager` + `ThrowActivity`, ctor `sub_5BC4A0`)
//! тикается каждый кадр и сам отвечает, жив ли ещё.
//!
//! # Машина — `sub_5BC750`, три живых состояния
//!
//! Гейт тот же, что у выстрела: «ждать, пока время `+40` > глобальных часов `dword_70D960`»
//! (`comiss` в обратную сторону, [`crate::logic::shoot_activity`], «deadline has passed»):
//!
//! ```text
//! 5  -> повернуться на цель: atan2 -> sub_547870; НИКАКОГО дедлайна не пишется
//! 12 -> проиграть движение 12 (row Shoot — «замах»), дедлайн = его конец; -> 13
//! 13 -> САМ БРОСОК (manager vtbl[2] = sub_5BE6C0: полёт-парабола + отложенная детонация),
//!       затем движение 13 (row Shoot Recoil — «раскрытие руки»), дедлайн = его конец; -> 2
//! 2  -> терминальное; активность держится, пока детонация не прошла (см. ниже)
//! ```
//!
//! # Коды 12/13 — НЕ гипотеза спеки
//!
//! Спека §2 помечала «12 = reload, 13 = AimShoot» ГИПОТЕЗОЙ; её опровергает карта
//! [`crate::logic::shoot_activity::anim_action`] (jump-table `sub_545CF0`, `0x545D0E..0x545D17`, доказано
//! дизассемблером; тест `shoot_anim_codes_are_the_disassembled_table`): **12 = `Shoot`, 13 =
//! `ShootRecoil`** — те же две строки матрицы `[стойка][движение][класс оружия]`, что стрельба.
//! Класс колонки при гранате в руках — `Grenade6` (`species/*.txt`); пустая ячейка выпадает в
//! `Stay` тем же правилом, что у Death (`skin_pass`).
//!
//! # Детонация и завершение
//!
//! `sub_5BC8F0` (слот 1 активности) каждый кадр зовёт `sub_5BE9C0` — предикат детонации
//! `GrenadeThrowManager`: взрыв, когда `dword_70D960 > this+52`, где `+52` — длительность
//! проигранного эффекта полёта, записанная в `sub_5BE6C0` (`:135/:142`; если эффект НЕ играется —
//! `+52 = dword_70D960`, детонация ближайшим тиком). Ответ тика: `busy = детонация ещё не прошла ||
//! state != 2` — активность живёт до взрыва, даже когда машина уже в `2`.

use crate::logic::activity::{Activity, Kind};

/// Код движения «замаха» — строка `Shoot` матрицы species.
/// Тот же литерал, что [`crate::logic::shoot_activity::ANIM_READY`] (`push 0xc`), но здесь его зовёт
/// бросок (`sub_5BC750` case 0xC), поэтому константа своя: чужая правка не должна молча менять
/// гранату.
pub const ANIM_WINDUP: u32 = 12;

/// Код движения «раскрытия руки» — строка `Shoot Recoil`.
/// Бросок ПОСТРОЕН в начале этого кадра: `sub_5BE6C0` вызывается ДО `vtbl[+24](13)` (порядок
/// декомпила `sub_5BC750`).
pub const ANIM_RELEASE: u32 = 13;

/// Состояние поля `+52`. Номера оригинальные: весь диспетчер `sub_5BC750` — switch по ним.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ThrowState {
    /// `2` — терминальное (машина закончила; активность ещё держит детонацию).
    Done = 2,
    /// `5` — поворот на цель; ctor `sub_5BC4A0` ставит именно его.
    Aiming = 5,
    /// `12` — замах (движение 12).
    Windup = 12,
    /// `13` — кадр броска: полёт заказывается в его НАЧАЛЕ, затем играет движение 13.
    Release = 13,
}

/// Что тик прочитал из мира — ответ сцены на вопросы оригинального посетителя.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ThrowFrame {
    /// `dword_70D960` — часы уровня (сцена держит их в `clock_seconds`).
    pub clock: f32,
    /// `atan2` от тела к цели, или `None`, когда направление выродилось (та же позиция) — «уже повёрнут».
    pub heading_to_target: Option<f32>,
    /// Слот 23 у оригинала: тело уже смотрит на цель?
    pub turned_onto_target: bool,
}

/// Одна команда тика миру.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ThrowOrder {
    /// `sub_547870(entity, atan2)` — доворот на цель.
    Turn { facing: f32 },
    /// Слот 6 с этим кодом движения. `sets_deadline` — берётся ли ответ как новый дедлайн.
    Play { code: u32, sets_deadline: bool },
    /// Момент броска: manager vtbl\[2\] (`sub_5BE6C0`).
    /// Приходит РОВНО один раз, строго перед [`ThrowOrder::Play`] с [`ANIM_RELEASE`].
    ThrowNow,
}

/// Сама активность (`sub_5BC4A0`), с полями, которые читает машина.
#[derive(Debug, Clone)]
pub struct ThrowActivity {
    /// `+44`: сущность-бросающий, номером тела этого порта.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub thrower: usize,
    /// `+24..32`: точка прицела.
    pub aim: [f32; 3],
    /// `+36`: точность броска долей единицы (`sub_5AE600` пишет `accuracy * 0.01f`); машина её не
    /// читает, но она едет в расчёт разброса при [`ThrowOrder::ThrowNow`].
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub accuracy_probability: f32,
    /// `+40`: дедлайн, абсолютные секунды. Ctor ставит `0` — первый тик действует сразу.
    deadline: f32,
    /// `+52`: состояние.
    state: ThrowState,
    /// `+20`: биты `1` (поворот) и `2` (бросок) — оригинал ставит их в состояниях 5 и 13.
    flags: u32,
    frame: ThrowFrame,
    orders: Vec<ThrowOrder>,
}

impl ThrowActivity {
    /// `sub_5BC4A0`: свежая активность — состояние `5`, нулевой дедлайн, флаги пусты.
    #[must_use]
    pub fn new(thrower: usize, aim: [f32; 3], accuracy_probability: f32) -> Self {
        Self {
            thrower,
            aim,
            accuracy_probability,
            deadline: 0.0,
            state: ThrowState::Aiming,
            flags: 0,
            frame: ThrowFrame::default(),
            orders: Vec::new(),
        }
    }

    /// Кадр мира перед тиком.
    pub fn set_frame(&mut self, frame: ThrowFrame) {
        self.frame = frame;
    }

    /// Ответ анимации: заказанное движение кончается в `clock`.
    pub fn set_deadline(&mut self, clock: f32) {
        self.deadline = clock;
    }

    #[must_use]
    #[cfg(test)]
    pub const fn state(&self) -> ThrowState {
        self.state
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const fn deadline(&self) -> f32 {
        self.deadline
    }

    #[must_use]
    #[cfg(test)]
    pub const fn flags(&self) -> u32 {
        self.flags
    }

    /// Диспетчер `sub_5BC750` с гейтом дедлайна.
    fn step(&mut self) {
        if self.deadline > self.frame.clock {
            return;
        }
        match self.state {
            ThrowState::Aiming => {
                // `+20 |= 1`; дедлайн НЕ пишется — кадр, на котором доворот закончился, тут же
                // переходит к замаху.
                self.flags |= 1;
                if self.frame.turned_onto_target || self.frame.heading_to_target.is_none() {
                    self.state = ThrowState::Windup;
                } else if let Some(facing) = self.frame.heading_to_target {
                    self.orders.push(ThrowOrder::Turn { facing });
                }
            }
            ThrowState::Windup => {
                self.flags |= 1;
                self.orders.push(ThrowOrder::Play {
                    code: ANIM_WINDUP,
                    sets_deadline: true,
                });
                self.state = ThrowState::Release;
            }
            ThrowState::Release => {
                // `+20 |= 3` — оба бита; порядок декомпила: БРОСОК, потом движение 13.
                self.flags |= 3;
                self.orders.push(ThrowOrder::ThrowNow);
                self.orders.push(ThrowOrder::Play {
                    code: ANIM_RELEASE,
                    sets_deadline: true,
                });
                self.state = ThrowState::Done;
            }
            ThrowState::Done => {}
        }
    }
}

impl Activity for ThrowActivity {
    /// `sub_5BC8F0`: машина, затем предикат детонации.
    /// «Ещё занята» = детонация не прошла (`sub_5BE9C0`: `manager+60 != 0`) или машина не в `2`.
    /// Порог детонации — `pending`, его держит сцена; здесь только состояние машины.
    fn tick(&mut self) -> bool {
        self.step();
        self.state != ThrowState::Done
    }

    fn kind(&self) -> Kind {
        Kind::Throw
    }
}

/// Всё, что тик заказал, в порядке оригинальных вызовов.
pub fn take_orders(activity: &mut ThrowActivity) -> Vec<ThrowOrder> {
    core::mem::take(&mut activity.orders)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::shoot_activity::anim_action;

    fn frame(clock: f32) -> ThrowFrame {
        ThrowFrame {
            clock,
            heading_to_target: Some(1.0),
            turned_onto_target: true,
        }
    }

    fn tick_with(activity: &mut ThrowActivity, frame: ThrowFrame) -> (bool, Vec<ThrowOrder>) {
        activity.set_frame(frame);
        let busy = activity.tick();
        (busy, take_orders(activity))
    }

    /// Коды 12/13 — строки `Shoot`/`Shoot Recoil`, НЕ «reload/AimShoot» из гипотезы спеки §2: карта
    /// `sub_545CF0` снята дизассемблером и проверена у выстрела.
    #[test]
    fn throw_anim_codes_are_the_disassembled_rows() {
        assert_eq!(
            anim_action(ANIM_WINDUP),
            Some(crate::model::species::Action::Shoot)
        );
        assert_eq!(
            anim_action(ANIM_RELEASE),
            Some(crate::model::species::Action::ShootRecoil)
        );
    }

    /// Ctor: состояние 5, нулевой дедлайн.
    #[test]
    fn the_ctor_starts_aiming_with_a_zero_deadline() {
        let activity = ThrowActivity::new(3, [1.0, 2.0, 0.0], 0.5);
        assert_eq!(activity.state(), ThrowState::Aiming);
        assert_eq!(activity.deadline(), 0.0);
        assert_eq!(activity.flags(), 0);
        assert_eq!(ThrowState::Done as i32, 2);
        assert_eq!(ThrowState::Aiming as i32, 5);
        assert_eq!(ThrowState::Windup as i32, 12);
        assert_eq!(ThrowState::Release as i32, 13);
    }

    /// Порядок состояний: 5 -> 12 -> 13, бросок — в кадре 13, ДО движения 13.
    #[test]
    fn the_machine_walks_turn_windup_release_in_order() {
        let mut activity = ThrowActivity::new(0, [5.0, 0.0, 0.0], 0.25);

        // 5: ещё не повёрнут — доворот, состояние стоит.
        let mut f = frame(0.0);
        f.turned_onto_target = false;
        let (busy, orders) = tick_with(&mut activity, f);
        assert!(busy);
        assert_eq!(orders, vec![ThrowOrder::Turn { facing: 1.0 }]);
        assert_eq!(activity.state(), ThrowState::Aiming);
        assert_eq!(activity.flags() & 1, 1);

        // 5: повёрнут — без заказов, -> 12 (дедлайн не пишется, как у выстрела).
        let (busy, orders) = tick_with(&mut activity, frame(0.0));
        assert!(busy);
        assert!(orders.is_empty());
        assert_eq!(activity.state(), ThrowState::Windup);

        // 12: замах, дедлайн = конец клипа.
        let (_, orders) = tick_with(&mut activity, frame(0.0));
        assert_eq!(
            orders,
            vec![ThrowOrder::Play {
                code: ANIM_WINDUP,
                sets_deadline: true
            }]
        );
        assert_eq!(activity.state(), ThrowState::Release);
        activity.set_deadline(1.0);

        // До дедлайна замаха — ничего.
        let (busy, orders) = tick_with(&mut activity, frame(0.5));
        assert!(busy);
        assert!(orders.is_empty());

        // 13: бросок и ТОЛЬКО потом движение 13; состояние -> 2.
        let (_, orders) = tick_with(&mut activity, frame(1.0));
        assert_eq!(activity.state(), ThrowState::Done);
        assert_eq!(activity.flags() & 3, 3);
        assert_eq!(
            orders,
            vec![
                ThrowOrder::ThrowNow,
                ThrowOrder::Play {
                    code: ANIM_RELEASE,
                    sets_deadline: true
                }
            ]
        );

        // 2: машина молчит; busy=false — держать её может только детонация (сцена).
        let (busy, orders) = tick_with(&mut activity, frame(9.0));
        assert!(!busy);
        assert!(orders.is_empty());
    }

    /// Вырожденное направление (та же точка) не блокирует машину — «уже повёрнут».
    #[test]
    fn a_degenerate_heading_does_not_deadlock() {
        let mut activity = ThrowActivity::new(0, [1.0, 1.0, 0.0], 0.5);
        let mut f = frame(0.0);
        f.heading_to_target = None;
        f.turned_onto_target = false;
        let (busy, orders) = tick_with(&mut activity, f);
        assert!(busy);
        assert!(orders.is_empty(), "no turn is ordered without a heading");
        assert_eq!(activity.state(), ThrowState::Windup);
    }

    /// Гейт дедлайна: до конца замаха состояние 13 не наступает.
    #[test]
    fn the_deadline_gates_every_state() {
        let mut activity = ThrowActivity::new(0, [5.0, 0.0, 0.0], 0.25);
        tick_with(&mut activity, frame(0.0)); // 5 -> 12
        tick_with(&mut activity, frame(0.0)); // 12: замах
        activity.set_deadline(2.0);
        let (busy, orders) = tick_with(&mut activity, frame(1.9));
        assert!(busy);
        assert!(orders.is_empty());
        assert_eq!(activity.state(), ThrowState::Release);
    }

    /// Бросок заказывается РОВНО один раз за жизнь активности.
    #[test]
    fn the_throw_is_ordered_exactly_once() {
        let mut activity = ThrowActivity::new(0, [5.0, 0.0, 0.0], 0.25);
        tick_with(&mut activity, frame(0.0));
        tick_with(&mut activity, frame(0.0));
        let mut throws = 0;
        for clock in 0..5 {
            let (_, orders) = tick_with(&mut activity, frame(clock as f32));
            throws += orders
                .iter()
                .filter(|order| matches!(order, ThrowOrder::ThrowNow))
                .count();
            activity.set_deadline(0.0);
        }
        assert_eq!(throws, 1);
    }
}
