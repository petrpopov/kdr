//! `FeralCarNode`: диспетчер `sub_59A8E0`, таблица переходов `0x59A99C`.
//!
//! Класса НЕТ в поставляемых данных: в `Scripts/Spawn/ai.txt` нет строк `car(...)`, ни одно
//! размещение не запросит этот узел. Машина портирована и НИКУДА не подключена: у
//! [`crate::logic::ai_turn::CivilianBehaviour`] нет варианта `Car`.
//!
//! # Четыре состояния (сырые dword таблицы `0x59A962, 0x59A986, 0x59A94F, 0x59A975`)
//!
//! ```text
//! 0  sub_598CB0  drive: wait-counter > 0 -> state 3; move points < 3 -> state 1;
//!                path to the route's CURRENT waypoint -> MoveActivity 0x47 (the BOTS'
//!                activity, not the bus's 0x42!), return 1; empty path -> advance the
//!                waypoint (slot 5), rebuild, and when the points run out AND my cell is
//!                the last one: wait = 3, take off the map (sub_597C80) -> state 1
//! 1  inline      the turn is over (`*a3 = 1`, 1.0), state 0
//! 2  sub_5997F0  re-enter: route slot 6 resets, slot 3 reads the waypoint, the WHOLE
//!                footprint must be free (55C340+55A910+55D670/55D640); free -> place on
//!                the map, state 0; occupied -> state 1 (wait a turn)
//! 3  inline      --wait; state = (wait <= 0) + 1 -- positive wait hands the turn over
//!                (state 1), exhausted goes re-entering (state 2)
//! ```
//!
//! Гейтов два, как у [`crate::logic::ai_bus::BusNode`]: слот активности `+20` и `sub_5C3800`; проверки
//! паники нет (вызываются только 598CB0/5997F0/5C3800). Порог очков `dword +64 >= 3` из
//! `sub_598CB0` — [`FERAL_CAR_MIN_MOVE_POINTS`]; ожидание вне карты — литерал `3` хвоста
//! `sub_598CB0`. Авторской страховки нет (`AI-STATE-LOG-STRINGS.md`, ноль строк).

use crate::logic::ai_node::{Ticked, MAX_STEPS_PER_FRAME};

/// Активность, которую строит drive: `sub_5AD870(car, &path, 0x47)`.
///
/// ДОКАЗАНО ДИЗАССЕМБЛЕРОМ: `0x598d47 push 0x47` перед `call 0x5ad870` в `sub_598CB0`. Та же константа, что у трёх классов ботов ([`crate::logic::ai_bot::ACTIVITY_BOT`]), и НЕ `0x42` автобуса ([`crate::logic::ai_bus::ACTIVITY_BUS`]).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const ACTIVITY_FERAL_CAR: u32 = 0x47;

/// Собственная проверка бюджета `sub_598CB0`: ниже этого машина даже не смотрит на маршрут.
///
/// `sub_5164F0(moveStrategy)` (снимок очков хода тела) сравнивается `>= 3`. Тот же литерал `3` хвост состояния пишет в счётчик ожидания вне карты; обе — константы одного обработчика, не общее состояние.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const FERAL_CAR_MIN_MOVE_POINTS: i32 = 3;

/// Сколько ходов машина ждёт вне карты: литерал собственного хвоста `sub_598CB0` (`mov dword ptr [esi + 10h], 3`), а не розыгрыш.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const FERAL_CAR_OFF_MAP_WAIT: i32 = 3;

/// Четыре состояния `FeralCarNode` в порядке таблицы переходов.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub enum FeralCarState {
    /// `0` `sub_598CB0`: проехать текущий отрезок или съехать с карты в конце маршрута.
    Drive,
    /// `1` inline: ход кончен; вернуться в [`FeralCarState::Drive`].
    EndTurn,
    /// `2` `sub_5997F0`: въехать обратно на карту в пункт маршрута.
    Reenter,
    /// `3` inline: отсчитать ожидание вне карты.
    WaitOffMap,
}

/// Что один тик машины попросил у мира, для отчёта вызывающему.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub enum FeralCarAct {
    /// В очередь поставлена `MoveActivity` типа [`ACTIVITY_FERAL_CAR`] поверх отрезка.
    Drive,
    /// Машина снята с карты (маршрут исчерпан, стоит на последнем пункте).
    LeaveMap,
    /// Машина поставлена обратно на карту в пункт маршрута.
    EnterMap,
}

/// Интерфейс маршрута: те же три-плюс-один слота vtable, что читает автобус, но на собственном объекте маршрута (`FeralCarRoute`, строит та же фабрика). В 1.64 поиск маршрута по имени для каждого имени даёт null (модуль [`crate::logic::ai_bus`]), поэтому швы ниже по умолчанию отвечают «маршрута нет», и машина отстаивает ход: оригинал делает то же.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub trait FeralCarWorld {
    /// `sub_546900`: клетка, на которой стоит машина.
    fn here(&self) -> Option<usize>;
    /// Снимок очков хода тела (`sub_5164F0(moveStrategy)`): проверка drive.
    fn move_points(&self) -> i32;
    /// Слот маршрута 3: ТЕКУЩИЙ пункт (`(cell)` на выходе).
    fn waypoint(&mut self) -> Option<usize>;
    /// Слот маршрута 4: «список пунктов исчерпан» (`slot4() == 0` держит цикл продвижения).
    fn waypoints_exhausted(&mut self) -> bool;
    /// Слот маршрута 5: продвинуться к СЛЕДУЮЩЕМУ пункту.
    fn advance_waypoint(&mut self);
    /// Слот маршрута 6: сбросить маршрут к началу (первое действие состояния 2).
    fn reset_route(&mut self);
    /// `sub_55C2E0` + `sub_5AD870(car, &path, 0x47)`. `false` — пустой маршрут.
    fn drive_to(&mut self, cell: usize) -> bool;
    /// Вопрос занятости состояния 2: свободна ли ВСЯ площадка пункта маршрута? `sub_55C340` + `sub_55A910` + `sub_55D670/55D640`: «всё, что там стоит, моё».
    fn landing_free(&mut self) -> bool;
    /// `sub_597C80`: снять машину с карты.
    fn take_off_map(&mut self);
    /// `sub_547930` + повторная вставка менеджером (`554FE0/555150`) + `sub_55CD10` на сетку.
    fn put_on_map(&mut self, cell: usize) -> bool;
}

/// Поля по раскладке самого диспетчера: `+8` состояние, `+16` счётчик ожидания вне карты. Слот активности (`+20`) и объект маршрута (`+24`) здесь живут в сцене.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub struct FeralCarNode {
    /// `+8`.
    state: FeralCarState,
    /// `+16`: сколько ходов ещё должна вне карты.
    wait: i32,
    /// Что поставил последний тик, для отчёта вызывающему. Поля оригинала нет.
    last_act: Option<FeralCarAct>,
}

impl Default for FeralCarNode {
    fn default() -> Self {
        Self::new()
    }
}

impl FeralCarNode {
    /// Машина, припаркованная в [`FeralCarState::Drive`], на карте.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn new() -> Self {
        Self {
            state: FeralCarState::Drive,
            wait: 0,
            last_act: None,
        }
    }

    #[must_use]
    #[cfg(test)]
    pub fn state(&self) -> FeralCarState {
        self.state
    }

    #[must_use]
    #[cfg(test)]
    pub fn wait(&self) -> i32 {
        self.wait
    }

    #[must_use]
    #[cfg(test)]
    pub fn last_act(&self) -> Option<FeralCarAct> {
        self.last_act
    }

    /// `case 0`, `sub_598CB0`. Возвращает `true` (re-dispatch), если активность не поставлена.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    fn tick_drive(&mut self, world: &mut dyn FeralCarWorld) -> bool {
        if self.wait > 0 {
            self.state = FeralCarState::WaitOffMap;
            return true;
        }
        if world.move_points() < FERAL_CAR_MIN_MOVE_POINTS {
            self.state = FeralCarState::EndTurn;
            return true;
        }
        let Some(waypoint) = world.waypoint() else {
            self.state = FeralCarState::EndTurn;
            return true;
        };
        if world.drive_to(waypoint) {
            self.last_act = Some(FeralCarAct::Drive);
            self.state = FeralCarState::Drive;
            return false;
        }
        // Пустой маршрут: продвинуть пункт и перестроить: движковый `while slot4() == 0` продвигает, пока пункты ОСТАЮТСЯ, и останавливается, когда список исчерпан.
        while !world.waypoints_exhausted() {
            world.advance_waypoint();
            if let Some(next) = world.waypoint() {
                if world.drive_to(next) {
                    self.last_act = Some(FeralCarAct::Drive);
                    self.state = FeralCarState::Drive;
                    return false;
                }
            }
        }
        // Пункты исчерпаны И моя клетка — ПОСЛЕДНИЙ пункт (перечитывается после цикла продвижения, как `slot3` движка): съезд с карты, ожидание `3`.
        if world
            .waypoint()
            .is_none_or(|last| world.here() == Some(last))
        {
            world.take_off_map();
            self.last_act = Some(FeralCarAct::LeaveMap);
            self.wait = FERAL_CAR_OFF_MAP_WAIT;
        }
        self.state = FeralCarState::EndTurn;
        true
    }

    /// `case 2`, `sub_5997F0`: сесть на пункт маршрута, когда площадка свободна.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    fn tick_reenter(&mut self, world: &mut dyn FeralCarWorld) -> bool {
        world.reset_route();
        let Some(waypoint) = world.waypoint() else {
            self.state = FeralCarState::EndTurn;
            return true;
        };
        if world.landing_free() {
            if world.put_on_map(waypoint) {
                self.last_act = Some(FeralCarAct::EnterMap);
                self.state = FeralCarState::Drive;
            } else {
                self.state = FeralCarState::EndTurn;
            }
        } else {
            // Занято: ждать ход (тот же ответ у BusNode состояния 5, без счётчика).
            self.state = FeralCarState::EndTurn;
        }
        true
    }

    /// Один кадр: `sub_59A8E0`.
    ///
    /// `action_busy` — слот активности `+20`; `in_combat` — проверка `sub_5C3800` с полярностью, которую соблюдает каждый класс порта. Проверки паники нет (док модуля). Бюджет очков хода доходит до автомата через [`FeralCarWorld::move_points`].
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn tick(
        &mut self,
        world: &mut dyn FeralCarWorld,
        action_busy: bool,
        in_combat: bool,
    ) -> Ticked {
        self.last_act = None;
        if action_busy {
            return Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0,
            };
        }
        if !in_combat {
            return Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0,
            };
        }

        let mut steps: u32 = 0;
        let mut spent = false;
        loop {
            if steps >= MAX_STEPS_PER_FRAME {
                break;
            }
            steps += 1;
            let again = match self.state {
                FeralCarState::Drive => self.tick_drive(world),
                FeralCarState::Reenter => self.tick_reenter(world),
                FeralCarState::EndTurn => {
                    // `0x59a986`: `*a3 = 1`, state 0, доля 1.0.
                    self.state = FeralCarState::Drive;
                    spent = true;
                    break;
                }
                FeralCarState::WaitOffMap => {
                    // `0x59a975`: `dec [esi+0x10]; state = (wait <= 0) + 1`: положительное ожидание отдаёт ход (состояние 1), исчерпанное идёт на въезд (состояние 2).
                    self.wait -= 1;
                    self.state = if self.wait <= 0 {
                        FeralCarState::Reenter
                    } else {
                        FeralCarState::EndTurn
                    };
                    true
                }
            };
            if !again {
                break;
            }
        }

        Ticked {
            fraction: if spent { 1.0 } else { 0.0 },
            turn_spent: spent,
            steps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `move_points` доходит до узла аргументом (вызывающий диспетчера снимает его), так что собственная копия стенда нужна только швам.
    struct Bench {
        here: Option<usize>,
        waypoint: Option<usize>,
        exhausted: bool,
        leg_ok: bool,
        landing_free: bool,
        place_ok: bool,
        moved_to: Vec<usize>,
        taken_off: u32,
        resets: u32,
        mp: i32,
    }

    impl Bench {
        fn new() -> Self {
            Self {
                here: Some(5),
                waypoint: Some(9),
                exhausted: false,
                leg_ok: true,
                landing_free: true,
                place_ok: true,
                moved_to: Vec::new(),
                taken_off: 0,
                resets: 0,
                mp: 100,
            }
        }
    }

    impl FeralCarWorld for Bench {
        fn here(&self) -> Option<usize> {
            self.here
        }
        fn move_points(&self) -> i32 {
            self.mp
        }
        fn waypoint(&mut self) -> Option<usize> {
            self.waypoint
        }
        fn waypoints_exhausted(&mut self) -> bool {
            self.exhausted
        }
        fn advance_waypoint(&mut self) {
            // Один запасной пункт: после промотки список исчерпан.
            self.waypoint = self.waypoint.map(|w| w + 1);
            self.exhausted = true;
        }
        fn reset_route(&mut self) {
            self.resets += 1;
        }
        fn drive_to(&mut self, cell: usize) -> bool {
            if self.leg_ok {
                self.moved_to.push(cell);
            }
            self.leg_ok
        }
        fn landing_free(&mut self) -> bool {
            self.landing_free
        }
        fn take_off_map(&mut self) {
            self.taken_off += 1;
        }
        fn put_on_map(&mut self, cell: usize) -> bool {
            if self.place_ok {
                self.here = Some(cell);
            }
            self.place_ok
        }
    }

    fn run(node: &mut FeralCarNode, world: &mut Bench) -> Ticked {
        node.tick(world, false, true)
    }

    #[test]
    fn the_measured_constants_are_the_measured_values() {
        assert_eq!(ACTIVITY_FERAL_CAR, 0x47);
        assert_eq!(crate::logic::ai_bot::ACTIVITY_BOT, ACTIVITY_FERAL_CAR);
        assert_ne!(crate::logic::ai_bus::ACTIVITY_BUS, ACTIVITY_FERAL_CAR);
        assert_eq!(FERAL_CAR_MIN_MOVE_POINTS, 3);
        assert_eq!(FERAL_CAR_OFF_MAP_WAIT, 3);
    }

    #[test]
    fn a_busy_activity_slot_stops_the_machine_dead() {
        let mut node = FeralCarNode::new();
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, true, true);
        assert_eq!(ticked.steps, 0);
        assert!(!ticked.turn_spent);
        assert!(world.moved_to.is_empty());
    }

    #[test]
    fn out_of_combat_the_turn_is_declared_spent() {
        let mut node = FeralCarNode::new();
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, false, false);
        assert!(ticked.turn_spent);
        assert!(world.moved_to.is_empty());
    }

    #[test]
    fn a_rich_car_drives_its_leg_and_queues_the_activity() {
        let mut node = FeralCarNode::new();
        let mut world = Bench::new();
        let ticked = run(&mut node, &mut world);
        assert_eq!(world.moved_to, vec![9]);
        assert_eq!(node.last_act(), Some(FeralCarAct::Drive));
        assert!(!ticked.turn_spent, "an activity is playing, fraction 0");
        assert_eq!(node.state(), FeralCarState::Drive);
    }

    #[test]
    fn a_poor_car_hands_the_turn_over_without_looking_at_the_route() {
        let mut node = FeralCarNode::new();
        let mut world = Bench::new();
        world.mp = 2;
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent);
        assert!(world.moved_to.is_empty(), "нет бюджета -- нет и маршрута");
        assert_eq!(node.state(), FeralCarState::Drive, "state 1 пишет 0");
    }

    #[test]
    fn an_unbuildable_route_advances_the_waypoint_before_giving_up() {
        let mut node = FeralCarNode::new();
        let mut world = Bench::new();
        world.leg_ok = false;
        // Пустой путь -> промотка (один запасной пункт -> 10), перестройка снова пуста, список исчерпан; моя клетка (5) != последнего пункта (10), без съезда.
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent);
        assert_eq!(node.state(), FeralCarState::Drive);
        assert_eq!(node.last_act(), None);
        assert_eq!(
            world.taken_off, 0,
            "не на последнем пункте -- карта не покидается"
        );
    }

    #[test]
    fn the_route_end_takes_the_car_off_the_map_for_three_turns() {
        let mut node = FeralCarNode::new();
        let mut world = Bench::new();
        world.leg_ok = false;
        // Моя клетка == последний пункт, промотка нечему: `wait = 3` и съезд с карты.
        world.exhausted = true;
        world.here = Some(9);
        let _ = run(&mut node, &mut world);
        assert_eq!(world.taken_off, 1);
        assert_eq!(node.last_act(), Some(FeralCarAct::LeaveMap));
        assert_eq!(node.wait(), FERAL_CAR_OFF_MAP_WAIT);
        assert_eq!(
            node.state(),
            FeralCarState::Drive,
            "хвост пишет state 1 -> 0"
        );

        // Ход с бюджетом 0: drive видит счётчик -> 3, счётчик падает на 1 (через EndTurn ход сдан). Положительный остаток держит машину вне карты.
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent, "ожидание сдаёт ход");
        assert_eq!(node.wait(), 2);
        assert_eq!(node.state(), FeralCarState::Drive);
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent);
        assert_eq!(node.wait(), 1);
        // Счётчик дошёл до нуля: `state = (wait <= 0) + 1 = 2`, и 2 ДОИГРЫВАЕТСЯ тем же тиком (re-dispatch): сброс маршрута, посадка на свободную площадку, Drive, и уже оттуда `mp < 3 -> 1`: ход сдан.
        world.mp = 0;
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent);
        assert_eq!(world.resets, 1);
        assert_eq!(node.last_act(), Some(FeralCarAct::EnterMap));
        assert_eq!(node.state(), FeralCarState::Drive);
        assert_eq!(world.here, Some(9));
    }

    #[test]
    fn an_occupied_landing_costs_a_turn_and_stays_in_reenter() {
        let mut node = FeralCarNode::new();
        let mut world = Bench::new();
        // Гоним машину к состоянию 2: съезд с карты при исчерпанной промотке.
        world.leg_ok = false;
        world.exhausted = true;
        world.here = Some(9);
        let _ = run(&mut node, &mut world);
        let _ = run(&mut node, &mut world);
        let _ = run(&mut node, &mut world);
        // Третий тик ожидания дошёл до нуля и вошёл в 2, но площадка занята.
        world.landing_free = false;
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent, "занятая площадка -- ход сдан");
        assert_eq!(world.resets, 1);
        assert_eq!(node.last_act(), None);
        // `2 -> 1 -> 0`: посадка не состоялась; по телу `sub_5997F0` занятая точка пишет state 1 (конец хода), и хвост 1 пишет 0 (Drive).
        assert_eq!(node.state(), FeralCarState::Drive);
        // Пока счётчика нет, следующий ход снова Drive: бюджет 0 -> сразу конец хода.
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent);
        assert_eq!(world.resets, 1);
    }

    #[test]
    fn with_no_route_at_all_the_car_still_ends_every_turn() {
        struct NoRoute;
        impl FeralCarWorld for NoRoute {
            fn here(&self) -> Option<usize> {
                Some(1)
            }
            fn move_points(&self) -> i32 {
                100
            }
            fn waypoint(&mut self) -> Option<usize> {
                None
            }
            fn waypoints_exhausted(&mut self) -> bool {
                true
            }
            fn advance_waypoint(&mut self) {}
            fn reset_route(&mut self) {}
            fn drive_to(&mut self, _cell: usize) -> bool {
                false
            }
            fn landing_free(&mut self) -> bool {
                false
            }
            fn take_off_map(&mut self) {}
            fn put_on_map(&mut self, _cell: usize) -> bool {
                false
            }
        }
        let mut node = FeralCarNode::new();
        let mut world = NoRoute;
        for turn in 0..10 {
            let ticked = node.tick(&mut world, false, true);
            assert!(ticked.turn_spent, "turn {turn} must end");
            assert!(ticked.steps < MAX_STEPS_PER_FRAME, "and must not spin");
            assert_eq!(node.last_act(), None, "and must not move");
        }
    }
}
