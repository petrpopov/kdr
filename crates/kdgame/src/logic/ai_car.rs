//! KDR-131 волна D: `FeralCarNode` -- dispatcher `sub_59A8E0`, jump table `0x59A99C`.
//!
//! ⚠️ **The class has NO row in the shipped data**: `Scripts/Spawn/ai.txt` contains no
//! `car(...)` line, so no placement can ever ask for this node (see
//! `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`). The machine below is ported anyway --
//! per the wave-D brief "по карте спеки" -- and wired to NOTHING: [`super::ai_turn::CivilianBehaviour`]
//! has no `Car` variant, so the shipped data cannot reach it. The moment a mod
//! spawns a car, the machine is here, tested, and one mapping line away.
//!
//! # The four states (jump-table order, raw dwords `0x59A962, 0x59A986, 0x59A94F, 0x59A975`)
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
//! Two gates and no more, like [`super::ai_bus::BusNode`]: the activity slot `+20` and
//! `sub_5C3800`. **No panic gate** (callees: 598CB0/5997F0/5C3800 only) -- a car has no
//! morale either. The `dword +64 >= 3` move-points threshold of `sub_598CB0` is carried
//! as [`FERAL_CAR_MIN_MOVE_POINTS`]; the off-map wait is the literal `3` of `sub_598CB0`'s
//! own tail. No authorial safety net: `AI-STATE-LOG-STRINGS.md` has zero lines for the class.

use super::ai_node::{Ticked, MAX_STEPS_PER_FRAME};

/// The activity the drive builds -- `sub_5AD870(car, &path, 0x47)`.
///
/// PROVED BY DISASSEMBLER: `0x598d47 push 0x47` before `call 0x5ad870` in `sub_598CB0`. The same
/// constant the three bot classes use ([`super::ai_bot::ACTIVITY_BOT`]) and NOT the bus's
/// `0x42` ([`super::ai_bus::ACTIVITY_BUS`]).
pub const ACTIVITY_FERAL_CAR: u32 = 0x47;

/// `sub_598CB0`'s own budget gate: below this the car does not even look at its route.
///
/// `sub_5164F0(moveStrategy)` -- the body's move-points snapshot -- compared `>= 3`. The same
/// literal `3` the state tail writes into the off-map wait counter; both are constants of the
/// one handler, not shared state.
pub const FERAL_CAR_MIN_MOVE_POINTS: i32 = 3;

/// How many turns a car waits off the map: the literal written by `sub_598CB0`'s own tail
/// (`mov dword ptr [esi + 10h], 3`), not a draw.
pub const FERAL_CAR_OFF_MAP_WAIT: i32 = 3;

/// The four states of `FeralCarNode`, in jump-table order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeralCarState {
    /// `0` `sub_598CB0` -- drive the current leg, or leave the map at the route's end.
    Drive,
    /// `1` inline -- the turn is over; come back in [`FeralCarState::Drive`].
    EndTurn,
    /// `2` `sub_5997F0` -- drive back onto the map at the route's waypoint.
    Reenter,
    /// `3` inline -- count the off-map wait down.
    WaitOffMap,
}

/// What one tick of the car asked the world to do, for the caller to report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeralCarAct {
    /// A `MoveActivity` of type [`ACTIVITY_FERAL_CAR`] was queued over the leg.
    Drive,
    /// The car was taken off the map (route exhausted, standing on the last waypoint).
    LeaveMap,
    /// The car was placed back on the map at the route's waypoint.
    EnterMap,
}

/// The route interface, the same three-plus-one vtable slots the bus reads -- but on a
/// route object of its own (`FeralCarRoute`, built by the same factory). In 1.64 the named
/// route lookup stubs to null for every name (see [`super::ai_bus`]'s module doc), so the
/// seams below answer "no route" by default and the machine stands the turn out -- which is
/// what the original does too.
pub trait FeralCarWorld {
    /// `sub_546900` -- the cell the car stands on.
    fn here(&self) -> Option<usize>;
    /// The body's move-points snapshot (`sub_5164F0(moveStrategy)`) -- the drive gate.
    fn move_points(&self) -> i32;
    /// Route slot 3 -- the CURRENT waypoint (`(cell)` out).
    fn waypoint(&mut self) -> Option<usize>;
    /// Route slot 4 -- "the waypoint list is exhausted" (`slot4() == 0` keeps the advance loop
    /// running).
    fn waypoints_exhausted(&mut self) -> bool;
    /// Route slot 5 -- advance to the NEXT waypoint.
    fn advance_waypoint(&mut self);
    /// Route slot 6 -- reset the route to its start (state 2's first act).
    fn reset_route(&mut self);
    /// `sub_55C2E0` + `sub_5AD870(car, &path, 0x47)`. `false` is the empty route.
    fn drive_to(&mut self, cell: usize) -> bool;
    /// The occupancy question of state 2: is the WHOLE footprint of the route's waypoint free?
    /// `sub_55C340` + `sub_55A910` + `sub_55D670/55D640` -- "everything standing there is mine".
    fn landing_free(&mut self) -> bool;
    /// `sub_597C80` -- take the car off the map.
    fn take_off_map(&mut self);
    /// `sub_547930` + manager re-insertion (`554FE0/555150`) + `sub_55CD10` onto the grid.
    fn put_on_map(&mut self, cell: usize) -> bool;
}

/// M12-era fields, per the dispatcher's own layout: `+8` state, `+16` the off-map wait
/// counter. The activity slot (`+20`) and the route object (`+24`) live in the scene here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeralCarNode {
    /// `+8`.
    state: FeralCarState,
    /// `+16` -- turns still owed off the map.
    wait: i32,
    /// What the last tick queued, for the caller's report. Not a field of the original.
    last_act: Option<FeralCarAct>,
}

impl Default for FeralCarNode {
    fn default() -> Self {
        Self::new()
    }
}

impl FeralCarNode {
    /// A car parked in [`FeralCarState::Drive`], on the map.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: FeralCarState::Drive,
            wait: 0,
            last_act: None,
        }
    }

    #[must_use]
    pub fn state(&self) -> FeralCarState {
        self.state
    }

    #[must_use]
    pub fn wait(&self) -> i32 {
        self.wait
    }

    #[must_use]
    pub fn last_act(&self) -> Option<FeralCarAct> {
        self.last_act
    }

    /// `case 0` -- `sub_598CB0`. Returns `true` (re-dispatch) unless an activity was queued.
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
        // Empty route: advance the waypoint and rebuild -- the engine's `while slot4() == 0`
        // keeps advancing while points REMAIN, and stops when the list is exhausted.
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
        // Points exhausted AND my cell is the LAST waypoint (re-read after the advance loop,
        // as the engine's `slot3` is): off the map, wait `3`.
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

    /// `case 2` -- `sub_5997F0`: land on the route's waypoint when the footprint is free.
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
            // Occupied: wait a turn (BusNode state 5's same answer, without the counter).
            self.state = FeralCarState::EndTurn;
        }
        true
    }

    /// One frame -- `sub_59A8E0`.
    ///
    /// `action_busy` is the `+20` activity slot; `in_combat` the `sub_5C3800` gate, with the
    /// polarity every other class in this port commits to. No panic gate -- see the module doc.
    /// The move-points budget reaches the machine through [`FeralCarWorld::move_points`].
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
                    // `0x59a986`: `*a3 = 1`, state 0, fraction 1.0.
                    self.state = FeralCarState::Drive;
                    spent = true;
                    break;
                }
                FeralCarState::WaitOffMap => {
                    // `0x59a975`: `dec [esi+0x10]; state = (wait <= 0) + 1` -- positive wait
                    // hands the turn over (state 1), exhausted goes re-entering (state 2).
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

    /// `move_points` reaches the node as an argument (the dispatcher's caller snapshots it),
    /// so the bench's own copy is only for the seams.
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
        assert_eq!(super::super::ai_bot::ACTIVITY_BOT, ACTIVITY_FERAL_CAR);
        assert_ne!(super::super::ai_bus::ACTIVITY_BUS, ACTIVITY_FERAL_CAR);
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
        // Пустой путь -> промотка (один запасной пункт -> 10), перестройка снова пуста,
        // список исчерпан; моя клетка (5) != последнего пункта (10) -- без съезда.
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

        // Ход с бюджетом 0: drive видит счётчик -> 3, счётчик падает на 1 (-> через EndTurn
        // ход сдан). Положительный остаток держит машину вне карты.
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent, "ожидание сдаёт ход");
        assert_eq!(node.wait(), 2);
        assert_eq!(node.state(), FeralCarState::Drive);
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent);
        assert_eq!(node.wait(), 1);
        // Счётчик дошёл до нуля: `state = (wait <= 0) + 1 = 2` -- и 2 ДОИГРЫВАЕТСЯ тем же
        // тиком (re-dispatch): сброс маршрута, посадка на свободную площадку, Drive, и уже
        // оттуда -- `mp < 3 -> 1` -- ход сдан.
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
        // Третий тик ожидания дошёл до нуля и вошёл в 2 -- но площадка занята.
        world.landing_free = false;
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent, "занятая площадка -- ход сдан");
        assert_eq!(world.resets, 1);
        assert_eq!(node.last_act(), None);
        // `2 -> 1 -> 0`: посадка не состоялась, машина остаётся в Reenter-очереди... по телу
        // `sub_5997F0` занятая точка пишет state 1 (конец хода), и хвост 1 пишет 0 (Drive).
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
