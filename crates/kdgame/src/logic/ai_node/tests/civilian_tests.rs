use super::*;
use crate::logic::checkpoints::CheckPoint;

/// One civilian's world, staged as plain numbers. The two draw queues are consumed in order and
/// fall back to `0` / `1.0` once exhausted, so a test only has to spell out the draws it cares
/// about.
#[derive(Debug)]
struct FakeWorld {
    ints: Vec<u32>,
    int_at: usize,
    reals: Vec<f32>,
    real_at: usize,
    here: Option<usize>,
    point: Option<CheckPoint>,
    redraws: u32,
    walks: Vec<usize>,
    unreachable: Vec<usize>,
    turns: Vec<f32>,
    range: i32,
    wander_budget: i32,
    weapon_nearby: bool,
    loaded_weapon: bool,
    hostile: Option<usize>,
    shots: Vec<usize>,
    away: [f32; 3],
    flee_cell: Option<usize>,
    offset_cell: Option<usize>,
    interest: Option<usize>,
    /// Ответ охоты state `9` — лежащий ствол взят в руки.
    take_ground_weapon: bool,
    /// `sub_516A10(character, 1) != 0` -- a weapon in the hands, loaded or not.
    has_weapon: bool,
    /// Whether `sub_599EA0`'s own-container scan finds matching ammunition.
    reloadable: bool,
    /// Every `sub_545F70` this tick made, in order.
    gaits: Vec<Gait>,
    reloads: u32,
}

impl Default for FakeWorld {
    fn default() -> Self {
        Self {
            ints: Vec::new(),
            int_at: 0,
            reals: Vec::new(),
            real_at: 0,
            here: Some(10),
            point: Some(CheckPoint {
                cell: 42,
                facing_radians: 2.5,
                wait: false,
            }),
            redraws: 0,
            walks: Vec::new(),
            unreachable: Vec::new(),
            turns: Vec::new(),
            // Comfortably over both thresholds, so a default civilian has something to do.
            range: 6,
            wander_budget: 6,
            weapon_nearby: false,
            loaded_weapon: false,
            hostile: None,
            shots: Vec::new(),
            away: [1.0, 0.0, 0.0],
            flee_cell: Some(77),
            offset_cell: Some(88),
            interest: None,
            take_ground_weapon: false,
            has_weapon: false,
            reloadable: false,
            gaits: Vec::new(),
            reloads: 0,
        }
    }
}

impl CivilianWorld for FakeWorld {
    fn roll_int(&mut self, _n: u32) -> u32 {
        let drawn = self.ints.get(self.int_at).copied().unwrap_or(0);
        self.int_at += 1;
        drawn
    }
    fn roll_real(&mut self) -> f32 {
        let drawn = self.reals.get(self.real_at).copied().unwrap_or(1.0);
        self.real_at += 1;
        drawn
    }
    fn here(&self) -> Option<usize> {
        self.here
    }
    fn point(&mut self) -> Option<CheckPoint> {
        self.point
    }
    fn next_point(&mut self) {
        self.redraws += 1;
    }
    fn walk_to(&mut self, cell: usize) -> bool {
        if self.unreachable.contains(&cell) {
            return false;
        }
        self.walks.push(cell);
        true
    }
    fn turn_to(&mut self, facing: f32) -> bool {
        self.turns.push(facing);
        true
    }
    fn range(&self) -> i32 {
        self.range
    }
    fn wander_budget(&self) -> i32 {
        self.wander_budget
    }
    fn weapon_nearby(&self) -> bool {
        self.weapon_nearby
    }
    fn loaded_weapon(&self) -> bool {
        self.loaded_weapon
    }
    fn has_weapon(&self) -> bool {
        self.has_weapon || self.loaded_weapon
    }
    fn reload(&mut self) -> bool {
        self.reloads += 1;
        self.reloadable
    }
    fn set_gait(&mut self, gait: Gait) {
        self.gaits.push(gait);
    }
    fn hostile_in_sight(&self, factions: u32) -> Option<usize> {
        (factions != 0).then_some(self.hostile).flatten()
    }
    fn shoot(&mut self, target: usize) -> bool {
        self.shots.push(target);
        true
    }
    fn away_from(&self, _target: usize) -> Option<[f32; 3]> {
        Some(self.away)
    }
    fn flee_cell(&self, _away: [f32; 3], _range: i32) -> Option<usize> {
        self.flee_cell
    }
    fn cell_offset(&self, _dx: i32, _dy: i32) -> Option<usize> {
        self.offset_cell
    }
    fn interest_cell(&mut self) -> Option<usize> {
        self.interest
    }
    fn take_ground_weapon(&mut self) -> bool {
        // Взятый ствол появляется в руках: следующий проход state `9` читает «вооружён».
        if self.take_ground_weapon {
            self.has_weapon = true;
        }
        self.take_ground_weapon
    }
}

/// A hit from the player's faction, with nothing to pick up.
fn shot_by_player() -> CivilianAttacker {
    CivilianAttacker {
        faction: 4,
        away: [0.0, -1.0, 0.0],
        weapon_nearby: false,
    }
}

/// The default path of an idle civilian, all of it in ONE tick: the root decides, `8` loses its
/// 40% roll (there is nothing to walk to anyway), `3` takes the point out of `CheckPoints` and
/// walks, and the node parks in `5` waiting to arrive.
#[test]
fn an_idle_civilian_goes_root_interest_route_and_parks_in_arrived() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    let ticked = node.tick(&mut world, false, true);

    assert_eq!(world.walks, vec![42]);
    assert_eq!(node.state(), CivilianState::Arrived);
    assert_eq!(node.last_act(), Some(CivilianAct::Walk));
    assert!(
        !ticked.turn_spent,
        "`sub_599020` returns 0 and never reaches case 1"
    );
    assert_eq!(ticked.fraction, 0.0);
}

/// `sub_598EB0`'s own budget gate: at or below `3` the node goes to case `1`, and case `1` is
/// the ONLY place `*a2 = 1` is written -- so ending the turn costs a second frame.
#[test]
fn a_civilian_with_no_budget_left_spends_its_turn_on_the_frame_after() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld {
        wander_budget: CIVILIAN_IDLE_MIN_BUDGET,
        ..FakeWorld::default()
    };

    let first = node.tick(&mut world, false, true);
    assert_eq!(node.state(), CivilianState::Done);
    assert!(!first.turn_spent, "state 1 has not been dispatched yet");
    assert!(world.walks.is_empty());

    let second = node.tick(&mut world, false, true);
    assert!(second.turn_spent);
    assert_eq!(second.fraction, 1.0);
    assert_eq!(node.state(), CivilianState::Root, "case 1 rewinds to 0");
}

/// The headline of the class: **a civilian learns that a fight is happening only by being
/// shot**, and what it then does is RUN -- its own state `4`, not the panic table (which
/// `sub_5834E0` forces to `normal` for faction `8`) and not `Mood::Fleeing`.
#[test]
fn being_shot_makes_a_civilian_run_along_the_stored_vector() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    node.on_hit(&mut world, Some(shot_by_player()));

    assert_eq!(node.hostile_factions(), 4, "the shooter's faction is kept");
    assert_eq!(node.scared_ticks(), CIVILIAN_SCARED_TICKS);
    assert_eq!(
        world.gaits,
        vec![Gait::Run],
        "`sub_545F70(.., 1)` -- being shot makes the body RUN"
    );

    node.tick(&mut world, false, true);
    assert_eq!(
        world.walks,
        vec![77],
        "the projection off the stored vector is what it runs to"
    );
    assert_eq!(node.state(), CivilianState::Done);
}

/// The same hit with a weapon within reach takes the OTHER half of `2 * sub_597BA0(this) + 4`:
/// the alarm is never raised at all, so the root reaches its grudge test and goes to `6`.
#[test]
fn a_civilian_that_can_reach_a_weapon_shoots_back_instead_of_running() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld {
        weapon_nearby: true,
        loaded_weapon: true,
        hostile: Some(9),
        ..FakeWorld::default()
    };
    node.on_hit(
        &mut world,
        Some(CivilianAttacker {
            weapon_nearby: true,
            ..shot_by_player()
        }),
    );

    node.tick(&mut world, false, true);
    assert_eq!(world.shots, vec![9], "state 6 queues the attack");
    assert_eq!(
        node.state(),
        CivilianState::Flee,
        "and `sub_598550` leaves for state 4, not for itself"
    );
}

/// An unarmed civilian with a grudge falls `6 -> 9 -> 8` and ends up walking its route, which
/// is the whole of what this port reproduces of the ammunition state.
#[test]
fn an_unarmed_civilian_with_a_grudge_falls_through_ammo_to_the_route() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    // A grudge without an alarm: the root's second decision, `2 * (mask == 0) + 6`.
    node.on_hit(
        &mut world,
        Some(CivilianAttacker {
            weapon_nearby: true,
            ..shot_by_player()
        }),
    );
    node.tick(&mut world, false, true);

    assert_eq!(world.walks, vec![42], "it walked its route point after all");
    assert_eq!(node.state(), CivilianState::Arrived);
}

/// `+40` counts ten ticks of running down and the tenth puts the body back on a walk --
/// `0x00598ad9 mov [edi+0x28], 0xA` against `0x00598f28 dec ecx / jg`.
///
/// The hit is delivered with no attacker on purpose: that is the branch where the engine
/// writes the counter and the gait and then returns, so the alarm is never raised and the root
/// reaches its counter every tick instead of diverting into state `4`.
#[test]
fn a_civilian_stops_running_exactly_ten_ticks_after_it_was_shot() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld {
        // At the threshold, so every tick ends in case `1` and the root is re-entered.
        wander_budget: CIVILIAN_IDLE_MIN_BUDGET,
        ..FakeWorld::default()
    };
    node.on_hit(&mut world, None);
    assert_eq!(world.gaits, vec![Gait::Run]);
    assert_eq!(node.scared_ticks(), CIVILIAN_SCARED_TICKS);

    // Two frames per decrement: the root ends in case `1`, and case `1` is a frame of its own.
    for _ in 0..(2 * (CIVILIAN_SCARED_TICKS - 1)) {
        node.tick(&mut world, false, true);
    }
    assert_eq!(node.scared_ticks(), 1);
    assert_eq!(world.gaits, vec![Gait::Run], "still running on the ninth");

    node.tick(&mut world, false, true);
    assert_eq!(node.scared_ticks(), 0);
    assert_eq!(
        world.gaits,
        vec![Gait::Run, Gait::Walk],
        "`sub_545F70(.., 2)` on the tick the counter reaches zero"
    );

    node.tick(&mut world, false, true);
    node.tick(&mut world, false, true);
    assert_eq!(
        world.gaits,
        vec![Gait::Run, Gait::Walk],
        "and never again -- the engine's `test ecx, ecx / je` skips a zero counter"
    );
}

/// State `9`'s middle branch: an EMPTY weapon in the hands is reloaded out of the body's own
/// stacks, and the node parks in `10` without re-dispatching.
#[test]
fn a_civilian_with_an_empty_weapon_reloads_and_ends_its_frame() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Ammo);
    let mut world = FakeWorld {
        has_weapon: true,
        loaded_weapon: false,
        reloadable: true,
        ..FakeWorld::default()
    };

    let first = node.tick(&mut world, false, true);
    assert_eq!(world.reloads, 1);
    assert_eq!(node.state(), CivilianState::ReloadCooldown);
    assert!(
        !first.turn_spent,
        "`sub_599EA0`'s reload branch returns 0 -- the frame ends without case 1"
    );
    assert!(world.walks.is_empty(), "reloading queues no activity");

    // The magazine is full now, so `10 -> 9 -> 0` runs through in one frame and the root gets
    // on with the body's day.
    world.loaded_weapon = true;
    node.tick(&mut world, false, true);
    assert_eq!(
        world.reloads, 1,
        "the cooldown does not reload a second time"
    );
    assert_eq!(node.state(), CivilianState::Arrived);
}

/// The same state with nothing to load falls out on the engine's own tail, state `8`.
#[test]
fn a_civilian_with_nothing_to_load_falls_out_of_the_ammo_state() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Ammo);
    let mut world = FakeWorld {
        has_weapon: true,
        reloadable: false,
        ..FakeWorld::default()
    };

    node.tick(&mut world, false, true);
    assert_eq!(world.reloads, 1);
    assert_eq!(
        world.walks,
        vec![42],
        "8 loses its roll, 3 walks the route point"
    );
    assert_eq!(node.state(), CivilianState::Arrived);
}

/// Ветка «оружия нет вовсе» (`sub_599EA0`, else) — достижимый лежащий
/// ствол берётся В РУКИ, ветка отвечает 1 и машина ПЕРЕЗАХОДИТ в state `9` тем же тиком;
/// следующий проход уже читает «вооружён, но пуст» и пытается перезарядить взятое.
#[test]
fn an_unarmed_civilian_hunts_a_reachable_ground_weapon() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Ammo);
    let mut world = FakeWorld {
        take_ground_weapon: true,
        reloadable: true,
        ..FakeWorld::default()
    };
    let ticked = node.tick(&mut world, false, true);
    assert_eq!(
        node.last_act(),
        Some(CivilianAct::TakeWeapon),
        "охота отметила взятый ствол"
    );
    assert_eq!(
        world.reloads, 1,
        "взятым стволом машина занялась тем же тиком"
    );
    assert_eq!(
        node.state(),
        CivilianState::ReloadCooldown,
        "перезарядка взятого ствола оставляет узел в 10"
    );
    assert!(!ticked.turn_spent, "ветка перезарядки кадр не сдаёт");
    assert!(world.walks.is_empty(), "охота не строит маршрута");
}

/// ...а когда на земле ничего нет — машина проваливается в state `8` тем же тиком
/// (поиск вещи -> маршрут), как у оригинала.
#[test]
fn an_unarmed_civilian_with_no_ground_weapon_goes_to_the_interest_state() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Ammo);
    let mut world = FakeWorld::default();
    node.tick(&mut world, false, true);
    assert_eq!(node.state(), CivilianState::Arrived, "8 -> 3 -> маршрут");
    assert_ne!(node.last_act(), Some(CivilianAct::TakeWeapon));
}

/// Two hits from two factions OR into one mask -- `*(this+56) |= sub_516670(a2)`.
#[test]
fn grudges_accumulate_rather_than_replace() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    node.on_hit(&mut world, Some(shot_by_player()));
    node.on_hit(
        &mut world,
        Some(CivilianAttacker {
            faction: 2,
            ..shot_by_player()
        }),
    );
    assert_eq!(node.hostile_factions(), 4 | 2);
}

/// `sub_599020`'s retry structure: one attempt per `sub_510C20(6) + 1`, and between attempts
/// `sub_510C20(11)` fresh points. Staged with an unreachable point so every attempt fails.
#[test]
fn an_unreachable_route_point_is_retried_and_redrawn_the_engines_number_of_times() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld {
        // `sub_510C20(6)` -> 2, so three attempts; then `sub_510C20(11)` -> 4 redraws each.
        ints: vec![2, 4, 4, 4],
        unreachable: vec![42],
        ..FakeWorld::default()
    };

    node.tick(&mut world, false, true);
    assert!(world.walks.is_empty());
    assert_eq!(world.redraws, 12, "three attempts, four redraws each");
    assert_eq!(node.state(), CivilianState::Done);
}

/// State `5` arms the pause ONLY when the point asked for one, and state `2` counts it down.
/// `CircleCheckPoints` never asks, which is why the shipped `randomNPC` civilians never pause
/// -- the code is live, the DATA is what withholds it.
#[test]
fn the_pause_is_armed_by_the_points_own_flag_and_counted_down_by_state_two() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Arrived);
    let mut world = FakeWorld {
        here: Some(42),
        // `sub_510C20(5)` -> 2, so the pause is 3 ticks.
        ints: vec![2],
        point: Some(CheckPoint {
            cell: 42,
            facing_radians: 2.5,
            wait: true,
        }),
        ..FakeWorld::default()
    };

    node.tick(&mut world, false, true);
    assert_eq!(world.turns, vec![2.5], "it turns onto the point's heading");
    assert_eq!(node.wait_counter(), 3);

    // 1 (spend the turn) -> 0 -> 2 -> 1: the counter drops by one per turn.
    node.tick(&mut world, false, true);
    node.tick(&mut world, false, true);
    assert_eq!(node.wait_counter(), 2);
}

/// ...and the same arrival with the flag clear arms nothing at all.
#[test]
fn a_circle_point_arms_no_pause() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Arrived);
    let mut world = FakeWorld {
        here: Some(42),
        ints: vec![2],
        ..FakeWorld::default()
    };
    node.tick(&mut world, false, true);
    assert_eq!(node.wait_counter(), 0);
}

/// `sub_5993A0`'s only numeric budget test in the whole class. Below `2` the state hands the
/// turn back IN THE SAME TICK -- it returns `1`, so case `1` runs immediately.
#[test]
fn a_civilian_too_poor_to_run_gives_the_turn_back_in_the_same_tick() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Flee);
    let mut world = FakeWorld {
        range: CIVILIAN_FLEE_MIN_RANGE - 1,
        ..FakeWorld::default()
    };

    let ticked = node.tick(&mut world, false, true);
    assert!(world.walks.is_empty());
    assert!(
        ticked.turn_spent,
        "`return 1` re-dispatches straight into case 1"
    );
}

/// The flee fallback: with the projection refused, the random offset is tried up to
/// `sub_510C20(6) + 1` times, and the draw order is `int, int, real, real` per attempt.
#[test]
fn a_refused_projection_falls_back_to_the_random_offset() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Flee);
    let mut world = FakeWorld {
        flee_cell: None,
        ..FakeWorld::default()
    };
    node.on_hit(&mut world, Some(shot_by_player()));

    node.tick(&mut world, false, true);
    assert_eq!(world.walks, vec![88], "the offset cell, not the projection");
}

/// The 40% gate of state `8`, both ways, against the constant read out of the image.
#[test]
fn the_interest_walk_is_taken_below_the_threshold_and_refused_above_it() {
    let mut lucky = CivilianNode::new();
    let mut world = FakeWorld {
        interest: Some(64),
        reals: vec![CIVILIAN_INTEREST_CHANCE],
        ..FakeWorld::default()
    };
    lucky.tick(&mut world, false, true);
    assert_eq!(world.walks, vec![64]);
    assert_eq!(lucky.state(), CivilianState::Comment);

    let mut unlucky = CivilianNode::new();
    let mut world = FakeWorld {
        interest: Some(64),
        // One ulp above the threshold: `ja` is taken and the branch is refused.
        reals: vec![f32::from_bits(CIVILIAN_INTEREST_CHANCE.to_bits() + 1)],
        ..FakeWorld::default()
    };
    unlucky.tick(&mut world, false, true);
    assert_eq!(world.walks, vec![42], "it walks its route point instead");
}

/// The combat gate, in the same place and with the same answer the two combat leaves give.
#[test]
fn out_of_combat_the_switch_is_not_entered_at_all() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    let ticked = node.tick(&mut world, false, false);
    assert_eq!(ticked.fraction, 1.0);
    assert!(ticked.turn_spent);
    assert_eq!(ticked.steps, 0);
    assert!(world.walks.is_empty());
    assert_eq!(
        node.state(),
        CivilianState::Root,
        "not one field was touched"
    );
}

/// An activity still playing means no switch either -- the dispatcher's preamble.
#[test]
fn a_playing_activity_stops_the_dispatcher_before_the_switch() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    let ticked = node.tick(&mut world, true, true);
    assert_eq!(ticked.fraction, 0.0);
    assert!(!ticked.turn_spent);
    assert!(world.walks.is_empty());
}

/// ⚠️ The trap. `sub_59ADE0` writes `11`, and the engine's own `default` arm then spins inside
/// `tick` forever because `bl` is still `1`. This port leaves the loop instead, and the caller
/// stops asking (`sub_59AE40`).
#[test]
fn a_finished_node_leaves_the_loop_instead_of_hanging_the_way_the_engine_would() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    node.stop();
    assert_eq!(node.state(), CivilianState::Finished);
    assert!(node.is_stopped(false));
    assert!(
        !node.is_stopped(true),
        "an activity still playing is not idle"
    );

    let ticked = node.tick(&mut world, false, true);
    assert_eq!(ticked.steps, 1, "one dispatch, then out");
    assert!(world.walks.is_empty());
}
