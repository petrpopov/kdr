//! M7.2: a computer side's TURN -- one behaviour-tree node per body, ticked every frame.
//!
//! [`super::ai_node`] recovered the leaf: a state machine that answers "what state am I in" from a
//! set of world questions. It answers nothing about WHO asks them, whose bodies they concern, or
//! what happens to the world afterwards. This module is that half, and it is the seam between the
//! recovered arithmetic and a running scene.
//!
//! # What the original does, and what this reproduces
//!
//! `sub_557040`: a computer side's turn is exactly ONE tick of its tree root per frame, and the
//! fraction that tick returns is the numerator of the progress bar (`sub_557040`'s own quotient,
//! recon note; a leaf weighs `1.0`, a `SubteamNode` the sum of its children). This module is the
//! `SubteamNode` shape: one leaf per body of the side, all ticked, the fractions averaged.
//!
//! # What is this port's own, and is NOT recovered
//!
//! ⚠️ **The state BODIES are not recovered at all** -- recon note `0x59CCE0` reads the dispatcher
//! and the transitions, and every handler's body (0.6-2.7 KB each) is unread. So what a node in
//! [`State::Attack`] actually DOES to the world is this port's own minimum: fire the weapon the
//! same [`super::attack::resolve_shot`] the player's own key fires, and walk toward the target when
//! there is no line to it. Nothing here claims to be the original's behaviour beyond the state it
//! is done in.
//!
//! ⚠️ **One action per side per frame.** The original shows an AI turn body by body -- that is what
//! the hidden-movement camera and the progress bar are FOR -- and this port has exactly one active
//! mover ([`super::movement`] has no queue). So a frame performs the action of the first body that
//! has not played out yet, and ticks every node regardless. A side whose bodies all fire at once
//! would be both invisible and unlike the original.
//!
//! ⚠️ **Patrolling is recovered only as far as its SHAPE.** `thinkPatrol` (`sub_5A13D0`, state `0`
//! of `PatrolEnemyNode`) picks a point through `sub_596A40(list, self, 0, &out, 22.0f)` -- a walk
//! over a list of objects computing distances -- and then sets the node walking. The radius `22.0`
//! is disassembler-grade (VA `0x697C30`, bytes `00 00 B0 41`). What the LIST holds and which
//! element it picks were not read, so [`AiWorld::wander`]'s own implementation chooses; the radius
//! is the original's.
//!
//! ⚠️ **A body that can neither shoot nor walk is declared played out**, which the original has no
//! equivalent for: its handlers reach subsystems that always have SOMETHING to answer. Without it a
//! side whose bodies see a target they cannot reach would hold the turn forever.

use std::collections::{BTreeMap, BTreeSet};

use super::activity::Interrupt;
use super::ai_node::{Inputs, LeafNode, State};

/// The port's own bound on how many frames one computer side may hold the turn WITHOUT PROGRESS.
///
/// The original has no such bound. The counter resets whenever ANYTHING moves -- a body playing
/// out, or an action being performed -- so a side of twenty patrolling bodies, each walking its
/// own leg, never approaches it however long the turn takes in wall-clock terms. Fifteen seconds
/// of a side doing nothing at all is a BUG, and [`SideTick::exhausted`] says so out loud rather
/// than ending the turn quietly.
pub const MAX_FRAMES_PER_TURN: u32 = 900;

/// The same bound for a side that is waiting on an activity it can SEE playing.
///
/// M8.1 split this out of [`MAX_FRAMES_PER_TURN`]. Once an unwatched AI walk stopped being
/// fast-forwarded (`GameScene::start_ai_move`), a perfectly healthy turn started spending hundreds
/// of consecutive frames with nothing to report: one body is walking, the rest are held off by
/// `previous_action_busy`, so no body plays out and no action is performed. Those frames are not
/// the stall the fifteen-second budget exists to catch.
///
/// They are not free either -- an activity that never finishes is a genuine hang -- so the wait has
/// its own, far larger ceiling: a minute and a half at sixty frames a second, well past the longest
/// route any body's move points can pay for, and still finite.
pub const MAX_FRAMES_WHILE_ACTION_PLAYS: u32 = 5400;

// The split only means anything while the waiting ceiling is the larger of the two -- checked at
// compile time, because a test asserting it would be asserting on two constants.
const _: () = assert!(MAX_FRAMES_WHILE_ACTION_PLAYS > MAX_FRAMES_PER_TURN);

/// M7.3: what PANIC has done to a body, in the terms the AI turn acts on.
///
/// [`super::panic`] recovers the four states and what each one does (its own module doc, from the
/// `*Behaviour` vtables). This is that result as the turn sees it -- a body whose mood is anything
/// but [`Mood::Normal`] does not think at all, exactly as in the original, where panic replaces the
/// player driving the body rather than feeding its behaviour tree.
///
/// ⚠️ What is NOT reproduced, and is not guessed: how a panicking body leaves the PLAYER's control
/// (`PanicPlayerImp` has no assignment site anywhere in the recon corpus). Only computer sides act
/// on their moods here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mood {
    #[default]
    Normal,
    /// `shock` -- frozen. The original freezes for about one second of game clock; this port has no
    /// activity timer for a body, so it loses the rest of its turn instead.
    Frozen,
    /// `panic` -- flee from whatever it can see.
    Fleeing,
    /// `berserk` -- attack. Reaches the same act as a calm body here, because the recovered
    /// difference (pick the best assault weapon and switch to it) needs a weapon-swap this port has
    /// no model for.
    Berserk,
}

/// Everything the AI asks the world about ONE body.
///
/// The names are [`Inputs`]'s, because that is what they become; what is missing from them is the
/// half of [`Inputs`] this port has no subsystem for at all (remembered enemy positions, the
/// interrupt field, the dropped-weapon search).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sensed {
    /// A previous action is still playing -- the machine is not entered at all this frame.
    pub previous_action_busy: bool,
    /// Whether this body can still do anything this turn. See [`Inputs::can_act`]'s own warning:
    /// one field stands in for two of the original's, and a `false` here also declares the turn
    /// played out.
    pub can_act: bool,
    pub has_usable_weapon: bool,
    /// The body this one would attack, by the caller's own body index.
    pub target: Option<usize>,
    /// The target can be fired at right now -- line of fire clear and the shot affordable.
    pub aimed_at_target: bool,
    /// M8.3: the body is TURNED onto its target closely enough to shoot -- the engine's own
    /// `AIM_EPSILON` test (`crate::logic::activity::is_turned_onto`, 6 degrees, quirk included).
    ///
    /// Separate from [`Self::aimed_at_target`] on purpose: `thinkAttack` checks the angle FIRST and
    /// queues a `RotateActivity` instead of the shot when it fails, so a body that has a clear line
    /// but is looking the wrong way turns this frame and fires on a later one.
    pub turned_onto_target: bool,
    /// A walkable route toward the target exists.
    pub route_to_target: bool,
    /// The body is where it belongs when it has nothing to attack.
    pub at_home: bool,
    /// M7.3: what panic has made of this body -- see [`Mood`].
    pub mood: Mood,
    /// M7.7: this body patrols when it has nothing to attack -- its `ai.txt` row says `patrol` or
    /// `patroltech`.
    pub patrols: bool,
    /// M9: this body is driven by a CIVILIAN node rather than a combat leaf -- `None` for every
    /// enemy behaviour. See [`CivilianBehaviour`].
    pub civilian: Option<CivilianBehaviour>,
    /// M9: this body is a VEHICLE -- one of the tech node classes. See [`Inputs::tech`]: it has no
    /// weapon-search state, and its weapon (if any) is its `tech.txt` row rather than an inventory.
    pub tech: bool,
}

/// M9: which civilian node the `ai.txt` `type` cell asks for.
///
/// The civilian factory (`sub_5526E0`) builds ten different things; these are the two shapes the
/// shipped `h_house` roster actually needs, and both are their own class with their own `tick`, not
/// a mode of the enemy leaf:
///
/// * `randomNPC(<n>)` -> `CivilianNode` (vtable `0x6953CC`, tick `sub_59A760`) carrying a
///   `CircleCheckPoints` -- [`CivilianBehaviour::Wanders`];
/// * `indifferent` -> `IndifferentNode` (`0x6954AC`, tick `sub_59AA50`) and `fixednpc` ->
///   `FixedNPCNode` (`0x695400`, tick `sub_59A9B0`) -- [`CivilianBehaviour::Still`].
///
/// ⚠️ `CivilianNode`'s real tick is an eleven-state machine, of which only the walking is modelled
/// here; its other ten states were not read. `AlarmistNode` and the three bot nodes are not modelled
/// at all and currently come through as [`CivilianBehaviour::Still`], which is a stand-in, not a
/// finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CivilianBehaviour {
    /// Walks to points drawn in a square of `+-spread` around where it was placed --
    /// [`crate::logic::checkpoints::CirclePoints`].
    Wanders { spread: i32 },
    /// Hands the turn straight back without moving.
    Still,
}

/// What the side actually did to the world this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Fire {
        body: usize,
        target: usize,
    },
    Approach {
        body: usize,
        target: usize,
    },
    /// M7.3: a panicking body running away from what it can see.
    Flee {
        body: usize,
        from: usize,
    },
    /// M7.3: a body in shock, which loses the rest of its turn where it stands.
    Frozen {
        body: usize,
    },
    /// M8.3: a body turning on the spot to face its target before it can shoot.
    Turn {
        body: usize,
        target: usize,
    },
    /// M8.5: a body turning through one leg of its look-round sweep.
    Sweep {
        body: usize,
        leg: u32,
    },
    /// M7.7: a patrolling body walking to a point near itself, having nothing to attack.
    Patrol {
        body: usize,
    },
    /// The body had a state to act in but the world refused every action it could take, so it was
    /// declared played out -- this module's own doc on why that exists.
    GaveUp {
        body: usize,
    },
}

/// The scene, as the AI needs it. Implemented by `level::scene::GameScene`; the tests here
/// implement it on a table of numbers, which is the whole reason it is a trait.
pub trait AiWorld {
    /// `sub_5C3800`'s gate: out of combat a leaf does not think at all.
    fn in_combat(&self) -> bool;
    /// Every body of this side that is still alive, in a stable order.
    fn side_bodies(&self, side_code: i32) -> Vec<usize>;
    /// One body's world questions.
    fn sense(&self, body: usize) -> Sensed;
    /// Fire at the target. `false` when the shot did not happen (rejected outright).
    fn fire(&mut self, body: usize, target: usize) -> bool;
    /// Start walking toward the target. `false` when no step could be started.
    fn approach(&mut self, body: usize, target: usize) -> bool;
    /// M7.3: start walking AWAY from `from`. `false` when there is nowhere to run.
    fn flee(&mut self, body: usize, from: usize) -> bool;
    /// Which hex `body` stands on, so the node can tell "дошел до заданной точки" from "идем в
    /// заданную точку". `None` for a body that is not on the grid at all.
    fn body_hex(&self, body: usize) -> Option<usize>;

    /// M9: `thinkPatrol`'s "дошел до заданной точки - выбирает новую" -- draw the NEXT patrol
    /// point.
    ///
    /// The original (`sub_5A13D0`, read in full -- recon note `0x5A13D0`) builds the body's pass
    /// field through `sub_55C270` (a `PassFieldCalcer` handed to the `Drv` chain, which carries
    /// `MPLimitDrv`, so the set is bounded by the body's MOVE POINTS) and then picks a
    /// **uniformly random** element with `sub_5B54A0` -> `sub_510C20`. No comparator and no radius
    /// take part: `HexComparator` belongs to `thinkAttack`, and the `22.0` this port used to
    /// filter by is the group's ALERT range (`sub_596A40`), which has nothing to do with patrol.
    ///
    /// `None` is "мне некуда ходить!!!" -- the empty candidate set, on which the original ends the
    /// turn where the body stands.
    fn patrol_draw(&mut self, body: usize) -> Option<usize>;

    /// M9: draw a CIVILIAN's next point -- `CircleCheckPoints::draw` (`sub_523EF0`) over the square
    /// of `+-spread` around the cell this body was placed on, resolved to a hex index.
    ///
    /// `None` when the draw produced nothing usable, which ends the turn where the body stands, the
    /// same as an empty patrol set.
    fn civilian_draw(&mut self, body: usize, spread: i32) -> Option<usize>;

    /// M9: `thinkPatrol`'s "идем в заданную точку" -- route to the stored point and queue the walk.
    ///
    /// `false` is the original's empty-route case, on which it resets the stored point to where the
    /// body stands rather than ending the turn.
    fn patrol_walk(&mut self, body: usize, target: usize) -> bool;
    /// M8.3: turn `body` on the spot to face `target` -- the `RotateActivity` `thinkAttack` queues
    /// in place of a shot when the angle test fails. `false` when no turn can be started.
    fn turn_toward(&mut self, body: usize, target: usize) -> bool;
    /// M8.5: turn `body` through one LEG of the look-round sweep -- the `RotateActivity`
    /// `thinkLookRound` queues (`sub_59E110`, mask `0x187`).
    ///
    /// `leg` is the node's own counter (`+0x14`), and the three legs are the engine's own:
    /// `0` = the body's facing plus `SWEEP_FIRST_LEG` (2pi/3), `1` = its REMEMBERED starting facing
    /// plus `SWEEP_SECOND_LEG` (4pi/3), `2` = back to that remembered facing. The origin is
    /// remembered on leg `0` -- adding to the live facing on every leg would drift.
    ///
    /// `false` when no turn can be started, which the caller treats as "this body has nothing left
    /// to do this turn" rather than leaving it holding the turn forever.
    fn sweep_turn(&mut self, body: usize, leg: u32) -> bool;
}

/// What one frame of a computer side produced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideTick {
    /// The side has played out -- the flag `turn_ring` writes into its `done`.
    pub done: bool,
    /// The progress-bar numerator: the mean of the leaves' own fractions, `0.0` for a side with no
    /// bodies at all (which is also `done`).
    pub fraction: f32,
    /// The one action performed this frame, if any.
    pub acted: Option<Act>,
    /// The turn was ended by [`MAX_FRAMES_PER_TURN`] rather than by the bodies playing out.
    pub exhausted: bool,
    /// M8.3: how many bodies were still holding the turn at the END of this frame.
    ///
    /// Exists because the budget's own message says "this is a bug" without saying whose: a live
    /// run stalled a side of 21 after eleven of them had walked, and nothing in the log named the
    /// ones that never finished.
    pub holding: usize,
    /// M7.6 diagnostics, counted over the bodies ticked THIS frame (a body that has already played
    /// out is not asked again). Exists because a live run showed a side of 21 firing twice, and
    /// nothing in the log said whether the other 19 saw nobody, could not shoot, or were broken.
    pub census: Census,
}

/// Why a side's bodies did or did not act, counted for one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Census {
    /// Bodies still holding the turn at the start of this frame.
    pub asked: usize,
    /// ...of which found a target at all.
    pub with_target: usize,
    /// ...of which could fire at it right now.
    pub could_fire: usize,
    /// ...of which held no usable weapon.
    pub unarmed: usize,
    /// ...of which were out of move points.
    pub spent_points: usize,
}

/// One computer side's turn: a leaf per body, plus who has already played out.
#[derive(Debug, Clone, Default)]
pub struct AiSide {
    side: i32,
    nodes: BTreeMap<usize, LeafNode>,
    spent: BTreeSet<usize>,
    frames: u32,
}

impl AiSide {
    #[must_use]
    pub fn new(side: i32) -> Self {
        Self {
            side,
            nodes: BTreeMap::new(),
            spent: BTreeSet::new(),
            frames: 0,
        }
    }

    #[must_use]
    pub fn side(&self) -> i32 {
        self.side
    }

    /// The state one body's leaf is parked in, for a log line or a test.
    #[must_use]
    pub fn state_of(&self, body: usize) -> Option<State> {
        self.nodes.get(&body).map(|node| node.state())
    }

    /// M8.3: the bodies still holding the turn, with the state each is parked in -- what the frame
    /// budget's "this is a bug" line needs in order to name names.
    #[must_use]
    pub fn still_holding(&self) -> Vec<(usize, Option<State>)> {
        self.nodes
            .keys()
            .copied()
            .filter(|body| !self.spent.contains(body))
            .map(|body| (body, self.state_of(body)))
            .collect()
    }

    #[must_use]
    pub fn spent_count(&self) -> usize {
        self.spent.len()
    }

    /// A fresh turn: nobody has played out and the frame budget starts over.
    ///
    /// The NODES are kept. A leaf's state is what the body remembers between turns -- in the
    /// original it is a field of a tree that outlives the turn, not something rebuilt per turn.
    pub fn begin_turn(&mut self) {
        self.spent.clear();
        self.frames = 0;
    }

    /// One frame of this side -- see the module doc for the shape.
    pub fn tick(&mut self, world: &mut dyn AiWorld) -> SideTick {
        let bodies = world.side_bodies(self.side);
        if bodies.is_empty() {
            return SideTick {
                done: true,
                fraction: 0.0,
                acted: None,
                exhausted: false,
                holding: 0,
                census: Census::default(),
            };
        }
        let spent_before = self.spent.len();
        let in_combat = world.in_combat();

        // Bodies that left the side between frames (killed, removed) must not hold the turn.
        self.spent.retain(|body| bodies.contains(body));

        let mut fraction_total = 0.0_f32;
        let mut census = Census::default();
        // The first body that has not played out is the one whose action this frame performs.
        let mut actor: Option<(usize, State, Sensed)> = None;
        // M8.1: an activity playing IS progress. Before this, a frame in which an AI body was
        // simply walking counted as a frame without progress, and once a hidden move stopped being
        // fast-forwarded (`GameScene::start_ai_move`) a normal-length walk tripped
        // `MAX_FRAMES_PER_TURN` and cut the side's turn short mid-step.
        let mut any_action_playing = false;

        for &body in &bodies {
            if self.spent.contains(&body) {
                // A body that has played out weighs a full `1.0` -- it contributed its share of the
                // progress bar when it finished.
                fraction_total += 1.0;
                continue;
            }
            let sensed = world.sense(body);
            if sensed.previous_action_busy {
                any_action_playing = true;
            }
            census.asked += 1;
            if sensed.target.is_some() {
                census.with_target += 1;
            }
            if sensed.aimed_at_target {
                census.could_fire += 1;
            }
            if !sensed.has_usable_weapon {
                census.unarmed += 1;
            }
            if !sensed.can_act {
                census.spent_points += 1;
            }

            // M7.3: a panicking body does NOT think. In the original panic replaces whoever drives
            // the body (`PanicPlayerImp`) instead of feeding its tree, so the leaf is left exactly
            // as it was and the mood decides the frame.
            if sensed.mood == Mood::Frozen {
                // Shock: the rest of the turn is lost where it stands.
                self.spent.insert(body);
                fraction_total += 1.0;
                if actor.is_none() {
                    actor = Some((body, State::Base, sensed));
                }
                continue;
            }

            // M9: a CIVILIAN is a different node class, not a combat leaf with the fighting turned
            // off. `CivilianNode`/`IndifferentNode`/`FixedNPCNode` come out of their own factory
            // (`sub_5526E0`) and share no state machine with `FixedEnemyNode` -- none of them has a
            // `thinkWeaponSearch` to fall into, which is exactly where this port used to strand
            // them. So the combat leaf is never entered for these bodies at all.
            if let Some(civilian) = sensed.civilian {
                match civilian {
                    // `IndifferentNode::tick` (`sub_59AA50`) and `FixedNPCNode::tick`
                    // (`sub_59A9B0`) both just hand the turn straight back -- the latter does
                    // literally nothing else. Neither ever walks.
                    CivilianBehaviour::Still => {
                        self.spent.insert(body);
                        fraction_total += 1.0;
                        continue;
                    }
                    // `CivilianNode` walks to a point from its `CheckPoints` object. Marked in
                    // `act`, like a patrol leg, so only one body moves per frame.
                    CivilianBehaviour::Wanders { .. } => {
                        fraction_total += 1.0;
                        if sensed.can_act {
                            if actor.is_none() && !sensed.previous_action_busy {
                                actor = Some((body, State::Base, sensed));
                            }
                        } else {
                            self.spent.insert(body);
                        }
                        continue;
                    }
                }
            }

            let node = self.nodes.entry(body).or_default();
            let ticked = node.tick(&inputs_from(in_combat, &sensed));
            fraction_total += ticked.fraction;
            if ticked.turn_spent {
                // M7.7: `thinkPatrol` is state 0 of `PatrolEnemyNode` the way `thinkBase` is state
                // 0 of `FixedEnemyNode` -- a patrolling body with nothing to attack does not stand
                // still, it walks to a point near itself and THAT is its turn. This port models one
                // leaf shape for both, so the patrol leg happens here, after the node has reported
                // the turn played out.
                //
                // Such a body is deliberately NOT marked spent yet: only one body acts per frame,
                // so marking them all on the frame their nodes first报 played out would leave
                // exactly one body of a patrolling side ever walking. It is marked in `act`, once
                // it has had its leg -- or been refused one.
                if sensed.patrols && sensed.target.is_none() && sensed.can_act {
                    if actor.is_none() && !sensed.previous_action_busy {
                        actor = Some((body, State::Base, sensed));
                    }
                    continue;
                }
                self.spent.insert(body);
                continue;
            }
            if actor.is_none() && !sensed.previous_action_busy {
                actor = Some((body, node.state(), sensed));
            }
        }

        let acted = actor.and_then(|(body, state, sensed)| self.act(world, body, state, &sensed));

        // The safety net counts frames WITHOUT PROGRESS, not frames: a side of twenty patrolling
        // bodies legitimately takes a walk's worth of frames each, and a wall-clock budget would
        // cut the turn short mid-patrol. Progress is anything moving: a body playing out, or an
        // action being performed.
        if self.spent.len() != spent_before || acted.is_some() {
            self.frames = 0;
        } else {
            self.frames += 1;
        }
        // M8.1: waiting on an activity that is visibly playing is not the stall this net catches --
        // it gets its own, much larger ceiling. See `MAX_FRAMES_WHILE_ACTION_PLAYS`.
        let budget = if any_action_playing {
            MAX_FRAMES_WHILE_ACTION_PLAYS
        } else {
            MAX_FRAMES_PER_TURN
        };
        let exhausted = self.frames >= budget;
        SideTick {
            done: self.spent.len() == bodies.len() || exhausted,
            fraction: fraction_total / bodies.len() as f32,
            acted,
            exhausted,
            holding: bodies.len().saturating_sub(self.spent.len()),
            census,
        }
    }

    /// M9: one pass of `thinkPatrol`'s patrol half (`sub_5A13D0`'s tail, read in full).
    ///
    /// The engine's order, which this follows literally:
    ///
    /// ```text
    /// if (позиция == заданная точка) {            // "дошел до заданной точки - выбирает новую"
    ///     набор = pass field тела                  // bounded by move points -- MPLimitDrv
    ///     if (набор пуст) -> "мне некуда ходить!!!", +12 = 3, ход окончен НА МЕСТЕ
    ///     заданная точка = РАВНОМЕРНО СЛУЧАЙНЫЙ элемент набора
    /// }
    /// // "идем в заданную точку" -- falls through, so the freshly drawn point is walked to
    /// // in the SAME pass
    /// маршрут = путь к заданной точке
    /// if (маршрут пуст) заданная точка = позиция   // unreachable: put it back, do NOT end the turn
    /// else queue MoveActivity
    /// ```
    ///
    /// The point lives in the node across turns, which is the difference that matters: before M9
    /// this port drew a fresh random point EVERY turn, so bodies wandered the map at random instead
    /// of walking to one place and then choosing again.
    ///
    /// Returns whether a walk was actually queued.
    fn patrol_step(&mut self, body: usize, world: &mut dyn AiWorld) -> bool {
        self.walk_to_a_stored_point(body, world, None)
    }

    /// M9: one turn of a `CivilianNode` -- the same "walk to a stored point, draw a new one on
    /// arrival" shape as a patrol, with the point coming from `CircleCheckPoints` instead of the
    /// pass field.
    ///
    /// That the two share a shape is the engine's doing, not a shortcut here: both nodes keep a
    /// destination in a field of their own and route to it every turn until they arrive. What
    /// differs is only the draw, which is why that is the parameter.
    fn civilian_step(&mut self, body: usize, world: &mut dyn AiWorld, spread: i32) -> bool {
        self.walk_to_a_stored_point(body, world, Some(spread))
    }

    /// The body both of the above share. `spread` picks the draw: `None` is the patrol's pass-field
    /// draw, `Some(n)` the civilian's square of `+-n` around its spawn cell.
    fn walk_to_a_stored_point(
        &mut self,
        body: usize,
        world: &mut dyn AiWorld,
        spread: Option<i32>,
    ) -> bool {
        // A civilian body may never have been given a node by the combat path above, so this
        // creates one rather than reading through an `Option`: the node is only being used as the
        // place the destination lives (the original keeps it in the node too).
        let stored = self.nodes.entry(body).or_default().patrol_target();
        let here = world.body_hex(body);

        // `None` covers both the constructor's zeroed point and the reset below; either way the
        // body is not standing on a point it is walking to, so it draws.
        let target = match stored {
            Some(point) if Some(point) != here => point,
            // Arrived, or nothing stored yet: draw. `None` back is "мне некуда ходить!!!" -- the
            // turn ends where the body stands, and the stored point is left alone.
            _ => {
                let drawn = match spread {
                    Some(spread) => world.civilian_draw(body, spread),
                    None => world.patrol_draw(body),
                };
                let Some(drawn) = drawn else {
                    return false;
                };
                drawn
            }
        };

        let walked = world.patrol_walk(body, target);
        if let Some(node) = self.nodes.get_mut(&body) {
            // An empty route clears the point: the original writes the body's own position into
            // `+80/+84`, which is exactly "arrived", so the next pass draws again.
            node.set_patrol_target(walked.then_some(target));
        }
        walked
    }

    /// The body of the state the node is in -- this port's own minimum, see the module doc.
    fn act(
        &mut self,
        world: &mut dyn AiWorld,
        body: usize,
        state: State,
        sensed: &Sensed,
    ) -> Option<Act> {
        // M7.3: the mood comes first, because in the original it is a different driver entirely.
        match sensed.mood {
            Mood::Frozen => return Some(Act::Frozen { body }),
            Mood::Fleeing => {
                return match sensed.target {
                    Some(from) if world.flee(body, from) => Some(Act::Flee { body, from }),
                    // Nowhere to run, or nothing to run from: the body loses its turn rather than
                    // standing there being asked again every frame.
                    _ => {
                        self.spent.insert(body);
                        Some(Act::GaveUp { body })
                    }
                };
            }
            // Berserk reaches the same act as a calm body -- see `Mood`'s own doc.
            Mood::Normal | Mood::Berserk => {}
        }

        let acted = match state {
            State::Attack | State::PursueLastSeen => match sensed.target {
                // M8.3: THE ANGLE COMES FIRST. `thinkAttack` tests `fabs(wanted - facing)` against
                // `AIM_EPSILON` before anything else and, when it fails, queues a `RotateActivity`
                // rather than a shot (`sub_59CEB0`'s `sub_5B81F0(..., 0x87)` branch). Before this
                // the port fired regardless of where the body was looking.
                Some(target) if !sensed.turned_onto_target && world.turn_toward(body, target) => {
                    Some(Act::Turn { body, target })
                }
                Some(target) if sensed.aimed_at_target && world.fire(body, target) => {
                    Some(Act::Fire { body, target })
                }
                Some(target) if sensed.route_to_target && world.approach(body, target) => {
                    Some(Act::Approach { body, target })
                }
                _ => None,
            },
            // M7.7: a patrolling body walks a leg of its patrol; anything else in these states
            // ends on its own (`tick_base`'s retry branch, `tick_look_round`'s step counter).
            // M9: a civilian never reaches the state machine below -- see the `civilian` arm in
            // `tick`. Its whole turn is one walk toward the point its `CheckPoints` object drew.
            _ if matches!(sensed.civilian, Some(CivilianBehaviour::Wanders { .. })) => {
                let Some(CivilianBehaviour::Wanders { spread }) = sensed.civilian else {
                    unreachable!("guarded by the arm's own pattern")
                };
                let walked = self.civilian_step(body, world, spread);
                self.spent.insert(body);
                return walked.then_some(Act::Patrol { body });
            }
            State::Base if sensed.patrols && sensed.target.is_none() => {
                let walked = self.patrol_step(body, world);
                // Either way this body's turn is over: it either walked toward its point or has
                // nowhere to walk to, and asking it again every frame would hold the turn open.
                self.spent.insert(body);
                return walked.then_some(Act::Patrol { body });
            }
            // M8.5: the look-round sweep is THREE RotateActivity legs, not an idle counter.
            //
            // Before this, `LookRound` fell into the arm below and returned `None` without marking
            // the body spent, so a body that entered the sweep just sat there: its counter only
            // moved on frames when nobody else was walking, and a live run stalled fifteen bodies
            // in this state until the frame budget cut the turn off.
            //
            // The leg is the node's own counter AFTER this frame's tick, which lines up with the
            // engine: `thinkBase` queues the first leg on the way in, so leg `0` is the entry turn,
            // `1` and `2` are queued by the sweep itself, and reading `2` leaves for `Base`.
            State::LookRound => {
                let leg = self.nodes.get(&body).map_or(0, LeafNode::look_step);
                if world.sweep_turn(body, leg) {
                    return Some(Act::Sweep { body, leg });
                }
                // Nowhere to turn: end the turn rather than hold it.
                self.spent.insert(body);
                return Some(Act::GaveUp { body });
            }
            State::Base | State::Return2Base => return None,
            // ⚠️ These two DO NOT end on their own, and that is a real trap, not a theoretical one:
            // an unarmed body enters `WeaponSearch` from `thinkBase` and its handler leaves it
            // there while it walks to a dropped weapon -- a subsystem this port does not have, so
            // `weapon_site_known` is permanently false and the node never reports anything. Live
            // run: the civilian side (nine unarmed bodies) held the turn until the frame budget
            // cut it off. Declared played out here instead.
            State::WeaponSearch | State::WeaponTake => None,
        };
        match acted {
            Some(act) => Some(act),
            // It had a target and could act on neither -- see the module doc.
            None => {
                self.spent.insert(body);
                Some(Act::GaveUp { body })
            }
        }
    }
}

/// The half of [`Inputs`] this port can answer, and honest defaults for the half it cannot.
fn inputs_from(in_combat: bool, sensed: &Sensed) -> Inputs {
    Inputs {
        in_combat,
        previous_action_busy: sensed.previous_action_busy,
        can_act: sensed.can_act,
        has_usable_weapon: sensed.has_usable_weapon,
        target_found: sensed.target.is_some(),
        // No body in this port remembers where it last saw an enemy -- the original's own
        // `PursueLastSeen` (state `7`) is therefore unreachable, and saying so with `false` is
        // better than pretending the memory exists.
        remembered_enemy_position: false,
        aimed_at_target: sensed.aimed_at_target,
        // M8.1: the interrupt field (`+0x24`) carries the original's codes now, and exactly ONE of
        // them has a real writer here. "Закончились мувпоинты" is code `7`, and a body out of move
        // points is precisely what `can_act == false` means, so that is fed through rather than
        // left as a permanent `None`.
        //
        // The other codes stay unreachable and say why: `4`/`5` need the reaction subsystem
        // (`ReactionDrv`), `1` needs the per-turn ignore list, and neither exists in this port.
        interrupt: if sensed.can_act {
            Interrupt::None
        } else {
            Interrupt::OutOfMovePoints
        },
        at_home: sensed.at_home,
        route_available: sensed.route_to_target,
        // There are no dropped weapons to look for: `death::corpse_fate` drops loot, but no body
        // ever picks any up.
        weapon_site_known: false,
        weapon_taken: false,
        // The sub-machine of state `7` does not exist here, so it is always "finished" -- which is
        // what makes that state fall straight through instead of parking there forever.
        sub_machine_finished: true,
        // M9: which leaf class this body would be -- a patrolling one has no look-round state.
        patrols: sensed.patrols,
        // M9: ...and a tech one has no weapon-search state.
        tech: sensed.tech,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world of plain numbers: what each body senses, and a log of what was done to it.
    #[derive(Debug, Default)]
    struct FakeWorld {
        in_combat: bool,
        bodies: Vec<usize>,
        sensed: BTreeMap<usize, Sensed>,
        /// Bodies whose `fire` is refused by the world.
        refuse_fire: BTreeSet<usize>,
        /// Bodies whose `approach` is refused by the world.
        refuse_approach: BTreeSet<usize>,
        /// Bodies whose `flee` is refused by the world.
        refuse_flee: BTreeSet<usize>,
        /// Bodies whose `wander` is refused by the world.
        refuse_wander: BTreeSet<usize>,
        fired: Vec<(usize, usize)>,
        approached: Vec<(usize, usize)>,
        fled: Vec<(usize, usize)>,
        wandered: Vec<usize>,
        turned: Vec<(usize, usize)>,
        swept: Vec<(usize, u32)>,
        refuse_sweep: BTreeSet<usize>,
        /// M9 patrol: where each body stands, so "arrived at the stored point" can be staged.
        stands_on: BTreeMap<usize, usize>,
        /// The hex [`AiWorld::patrol_draw`] hands out next.
        next_draw: usize,
        /// Points [`AiWorld::patrol_walk`] refuses to route to -- the empty-route case.
        unreachable: BTreeSet<usize>,
        /// Which bodies drew a point, and which points were actually walked to.
        draws: Vec<usize>,
        walked_to: Vec<(usize, usize)>,
        /// M9: which bodies asked for a CIVILIAN point, and with what spread.
        civilian_draws: Vec<(usize, i32)>,
    }

    /// The hex a fake body stands on unless a test says otherwise.
    const HOME_HEX: usize = 100;

    impl FakeWorld {
        fn armed_and_aimed(bodies: &[usize], target: usize) -> Self {
            let mut world = FakeWorld {
                in_combat: true,
                bodies: bodies.to_vec(),
                ..Default::default()
            };
            for &body in bodies {
                world.sensed.insert(
                    body,
                    Sensed {
                        previous_action_busy: false,
                        can_act: true,
                        has_usable_weapon: true,
                        target: Some(target),
                        aimed_at_target: true,
                        // The fake bodies start already turned onto their target: these tests are
                        // about the turn machinery, not about the M8.3 angle gate, which has its
                        // own tests below.
                        turned_onto_target: true,
                        route_to_target: true,
                        at_home: true,
                        mood: Mood::Normal,
                        patrols: false,
                        civilian: None,
                        tech: false,
                    },
                );
            }
            world
        }
    }

    impl AiWorld for FakeWorld {
        fn in_combat(&self) -> bool {
            self.in_combat
        }
        fn side_bodies(&self, _side_code: i32) -> Vec<usize> {
            self.bodies.clone()
        }
        fn sense(&self, body: usize) -> Sensed {
            self.sensed.get(&body).copied().unwrap_or_default()
        }
        fn fire(&mut self, body: usize, target: usize) -> bool {
            if self.refuse_fire.contains(&body) {
                return false;
            }
            self.fired.push((body, target));
            true
        }
        fn approach(&mut self, body: usize, target: usize) -> bool {
            if self.refuse_approach.contains(&body) {
                return false;
            }
            self.approached.push((body, target));
            true
        }
        fn flee(&mut self, body: usize, from: usize) -> bool {
            if self.refuse_flee.contains(&body) {
                return false;
            }
            self.fled.push((body, from));
            true
        }
        fn turn_toward(&mut self, body: usize, target: usize) -> bool {
            self.turned.push((body, target));
            true
        }
        fn sweep_turn(&mut self, body: usize, leg: u32) -> bool {
            if self.refuse_sweep.contains(&body) {
                return false;
            }
            self.swept.push((body, leg));
            true
        }
        fn body_hex(&self, body: usize) -> Option<usize> {
            Some(self.stands_on.get(&body).copied().unwrap_or(HOME_HEX))
        }

        fn civilian_draw(&mut self, body: usize, spread: i32) -> Option<usize> {
            self.civilian_draws.push((body, spread));
            self.refuse_wander
                .contains(&body)
                .then_some(())
                .map_or(Some(self.next_draw), |()| None)
        }

        fn patrol_draw(&mut self, body: usize) -> Option<usize> {
            if self.refuse_wander.contains(&body) {
                // "мне некуда ходить!!!" -- the empty candidate set.
                return None;
            }
            self.draws.push(body);
            Some(self.next_draw)
        }

        fn patrol_walk(&mut self, body: usize, target: usize) -> bool {
            if self.unreachable.contains(&target) {
                return false;
            }
            self.wandered.push(body);
            self.walked_to.push((body, target));
            true
        }
    }

    /// Out of combat a side plays out in ONE frame and does nothing at all -- the combat gate of
    /// `sub_59CCE0`, which is what a computer side did before any tree existed.
    #[test]
    fn out_of_combat_a_side_plays_out_in_one_frame_without_acting() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2, 3], 9);
        world.in_combat = false;
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert!(tick.done);
        assert_eq!(tick.fraction, 1.0);
        assert_eq!(tick.acted, None);
        assert!(world.fired.is_empty(), "nothing may be fired out of combat");
        assert_eq!(side.spent_count(), 3);
    }

    /// A side with no bodies is done immediately, and its fraction is zero rather than a division
    /// by zero.
    #[test]
    fn an_empty_side_is_done_and_reports_zero() {
        let mut world = FakeWorld {
            in_combat: true,
            ..Default::default()
        };
        let mut side = AiSide::new(8);
        let tick = side.tick(&mut world);
        assert!(tick.done);
        assert_eq!(tick.fraction, 0.0);
        assert!(!tick.exhausted);
    }

    /// In combat exactly ONE body acts per frame, and the bodies take their turns in order.
    #[test]
    fn one_body_acts_per_frame_and_they_go_in_order() {
        let mut world = FakeWorld::armed_and_aimed(&[4, 7], 9);
        let mut side = AiSide::new(2);

        let first = side.tick(&mut world);
        assert_eq!(first.acted, Some(Act::Fire { body: 4, target: 9 }));
        assert_eq!(world.fired, vec![(4, 9)]);
        assert!(!first.done, "a body with MP left holds the turn");

        // Body 4 runs out of move points; body 7 gets the frame.
        world.sensed.entry(4).and_modify(|s| s.can_act = false);
        let second = side.tick(&mut world);
        assert_eq!(second.acted, Some(Act::Fire { body: 7, target: 9 }));
        assert_eq!(world.fired, vec![(4, 9), (7, 9)]);
        assert!(!second.done);

        // Both out of points: the side plays out and nothing else is fired.
        world.sensed.entry(7).and_modify(|s| s.can_act = false);
        let third = side.tick(&mut world);
        assert!(third.done);
        assert_eq!(third.acted, None);
        assert_eq!(world.fired.len(), 2, "a played-out side fires nothing");
    }

    /// M8.5: a body with nothing to attack sweeps -- three `RotateActivity` legs -- and THEN its
    /// turn is over. Before this it sat in `LookRound` without acting and without playing out,
    /// which is what stalled a live run's enemy side into the frame budget.
    #[test]
    fn a_body_with_no_target_sweeps_three_legs_and_then_plays_out() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.route_to_target = false;
            s.at_home = true;
        });
        let mut side = AiSide::new(2);

        // `thinkBase`'s retry counter runs over TURNS, not frames: each retry declares the turn
        // played out ("еще не время обернуться"), so the body has to be handed whole turns before
        // it gives up and looks around.
        // M9: the original increments BEFORE comparing (`++counter >= 3`), so two turns are idle
        // and the THIRD is the sweep -- `RETRY_LIMIT` turns in total, not `RETRY_LIMIT + 1`.
        for _ in 0..crate::logic::ai_node::RETRY_LIMIT {
            side.tick(&mut world);
            side.begin_turn();
        }
        assert_eq!(side.state_of(1), Some(State::LookRound));

        // Leg `0` is queued on the very frame the node ENTERS the sweep -- that frame is the last
        // one of the loop above, which is why the journal is checked rather than a fresh loop.
        assert_eq!(world.swept, vec![(1, 0)]);

        // Legs `1` and `2` follow, one per frame, and then the node leaves for `Base`.
        let mut done = false;
        for _ in 0..8 {
            let tick = side.tick(&mut world);
            if side.state_of(1) == Some(State::Base) {
                done = tick.done;
                break;
            }
        }
        assert_eq!(
            world.swept,
            vec![(1, 0), (1, 1), (1, 2)],
            "three legs, in the engine's order, once each"
        );
        assert_eq!(side.state_of(1), Some(State::Base));
        assert!(done, "the sweep finished, so the side has played out");
    }

    /// A body that cannot turn at all does not hold the turn open -- the arm that stalled the live
    /// run is closed on both sides.
    #[test]
    fn a_body_that_cannot_sweep_ends_its_turn_instead_of_holding_it() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.aimed_at_target = false;
            s.route_to_target = false;
            s.at_home = true;
        });
        world.refuse_sweep.insert(1);
        let mut side = AiSide::new(2);

        // Three turns raise the counter to `RETRY_LIMIT`; the FOURTH is the one that reads it and
        // leaves for the sweep.
        for _ in 0..=crate::logic::ai_node::RETRY_LIMIT {
            side.tick(&mut world);
            side.begin_turn();
        }
        assert_eq!(side.state_of(1), Some(State::LookRound));

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert!(tick.done, "a body that cannot sweep must not hold the turn");
        assert!(world.swept.is_empty());
    }

    /// M8.3: the angle gate. A body with a clear line of fire that is LOOKING THE WRONG WAY turns
    /// first -- `thinkAttack` queues a `RotateActivity` instead of the shot.
    #[test]
    fn a_body_not_turned_onto_its_target_turns_before_it_fires() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.turned_onto_target = false);
        let mut side = AiSide::new(2);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Turn { body: 1, target: 9 }));
        // The shot did NOT happen this frame, even though the line of fire was clear.
        assert!(world.fired.is_empty());
        assert_eq!(world.turned, vec![(1, 9)]);
    }

    /// ...and once it IS turned, the same body fires rather than turning again.
    #[test]
    fn a_turned_body_fires_and_does_not_turn_again() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        let mut side = AiSide::new(2);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
        assert_eq!(world.fired, vec![(1, 9)]);
        assert!(
            world.turned.is_empty(),
            "a body already on target must not queue a rotation"
        );
    }

    /// The gate is checked BEFORE the line of fire, not after: a body that is neither turned nor
    /// able to fire turns, rather than falling through to the approach.
    #[test]
    fn the_angle_is_checked_before_the_line_of_fire() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.turned_onto_target = false;
            s.aimed_at_target = false;
        });
        let mut side = AiSide::new(2);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Turn { body: 1, target: 9 }));
        // Not the approach -- that is the branch this one is ordered ahead of.
        assert!(world.approached.is_empty());
    }

    /// With no line of fire the body walks toward its target instead of shooting.
    #[test]
    fn a_body_without_a_line_of_fire_approaches_instead() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.aimed_at_target = false);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Approach { body: 1, target: 5 }));
        assert!(world.fired.is_empty());
        assert_eq!(world.approached, vec![(1, 5)]);
    }

    /// An UNARMED body plays out instead of parking in `WeaponSearch` forever -- the trap a live
    /// run walked into, with the whole civilian side held by the frame budget.
    #[test]
    fn an_unarmed_body_gives_up_instead_of_searching_for_a_weapon_forever() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.sensed.entry(1).and_modify(|s| {
            s.has_usable_weapon = false;
        });
        let mut side = AiSide::new(8);
        let tick = side.tick(&mut world);
        // `thinkBase` sends an unarmed body to `WeaponSearch` on its very first tick, and the act
        // that follows in the SAME frame is the one that stops it parking there.
        assert_eq!(side.state_of(1), Some(State::WeaponSearch));
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert!(tick.done);
        assert!(!tick.exhausted, "and not by the frame budget either");
    }

    /// A body the world refuses BOTH actions for is declared played out rather than holding the
    /// turn -- this module's own divergence, and the one that keeps a turn from hanging.
    #[test]
    fn a_body_that_can_neither_shoot_nor_walk_gives_up_and_the_turn_ends() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 5);
        world.refuse_fire.insert(1);
        world.refuse_approach.insert(1);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert!(tick.done, "the side must not hold the turn on a stuck body");
        assert!(!tick.exhausted, "and not by running out of frames either");
    }

    /// While a body is walking, nothing acts: the node is still ticked but the machine is not
    /// entered (`previous_action_busy`), so the frame passes without a shot.
    #[test]
    fn a_busy_body_blocks_the_frame_without_acting() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        for body in [1, 2] {
            world
                .sensed
                .entry(body)
                .and_modify(|s| s.previous_action_busy = true);
        }
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, None);
        assert!(!tick.done);
        assert!(world.fired.is_empty());
        assert!(world.approached.is_empty());
    }

    /// A body with no target at all sees its leaf ask for a retry, which reports the turn played
    /// out on the very same frame -- `tick_base`'s own retry branch.
    #[test]
    fn a_body_with_no_target_plays_out_without_acting() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.target = None);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert!(tick.done);
        assert_eq!(tick.acted, None);
        assert_eq!(side.state_of(1), Some(State::Base));
    }

    /// The frame budget ends a turn that would otherwise never end, and SAYS it did -- a silent
    /// end would read exactly like a normal one.
    #[test]
    fn the_frame_budget_ends_a_turn_that_never_plays_out() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        // Permanently busy: the machine is never entered, so nothing is ever spent.
        world
            .sensed
            .entry(1)
            .and_modify(|s| s.previous_action_busy = true);
        let mut side = AiSide::new(2);
        // M8.1: a side held off by an activity that IS playing gets the larger ceiling, so the
        // fifteen-second one must NOT fire anywhere along the way.
        for frame in 1..MAX_FRAMES_WHILE_ACTION_PLAYS {
            let tick = side.tick(&mut world);
            assert!(!tick.done, "frame {frame} must not end the turn");
            assert!(!tick.exhausted);
        }
        let last = side.tick(&mut world);
        assert!(last.done);
        assert!(last.exhausted, "the budget must announce itself");
    }

    /// M8.1's split, stated as its own fact: the two ceilings are different numbers, and the larger
    /// one is the one a waiting side gets.
    ///
    /// The opposite case -- a stall with NOTHING playing, cut at [`MAX_FRAMES_PER_TURN`] -- has no
    /// test because it is not reachable: every state whose handler declines to act either reports
    /// the turn played out on the spot (`Base`'s retry branch, `LookRound`'s step counter) or is
    /// declared played out by [`AiSide::act`]. The small ceiling is a backstop against a future
    /// state that does neither, and saying so is more honest than a test that arranges an
    /// impossible world to reach it.
    #[test]
    fn a_waiting_side_gets_the_larger_of_two_distinct_ceilings() {
        assert_eq!(MAX_FRAMES_PER_TURN, 900);
        assert_eq!(MAX_FRAMES_WHILE_ACTION_PLAYS, 5400);
    }

    /// `begin_turn` hands the turn back to bodies that played out, and KEEPS what their nodes
    /// remember -- a leaf's state outlives the turn in the original.
    #[test]
    fn begin_turn_clears_who_played_out_but_keeps_the_nodes() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        let mut side = AiSide::new(2);
        let first = side.tick(&mut world);
        assert!(first.done);
        assert_eq!(side.spent_count(), 1);
        let remembered = side.state_of(1);
        assert!(remembered.is_some());

        side.begin_turn();
        assert_eq!(side.spent_count(), 0);
        assert_eq!(
            side.state_of(1),
            remembered,
            "the node's own state must survive the turn boundary"
        );
    }

    /// The fraction is the MEAN over the side's bodies, not a sum -- a two-body side with one body
    /// finished reports exactly one half.
    #[test]
    fn the_fraction_is_the_mean_over_the_sides_bodies() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        // Body 1 plays out on the first frame, body 2 keeps going.
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.fraction, 0.5);
        assert!(!tick.done);
        assert_ne!(
            tick.fraction, 1.0,
            "one finished body is not a finished side"
        );
    }

    /// A body that leaves the side mid-turn (killed) must not keep the turn from ending, and must
    /// not count toward it either.
    #[test]
    fn a_body_that_leaves_the_side_stops_holding_the_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1, 2], 9);
        world.sensed.entry(1).and_modify(|s| s.can_act = false);
        let mut side = AiSide::new(2);
        let first = side.tick(&mut world);
        assert!(!first.done);

        // Body 2 dies: the side is now just the played-out body 1.
        world.bodies = vec![1];
        let second = side.tick(&mut world);
        assert!(second.done);
        assert_eq!(second.fraction, 1.0);
    }

    /// M7.7: a patrolling body with nothing to attack WALKS -- that is its turn. A `fixed` body in
    /// the same position stands still, which is the difference the two behaviours are named for.
    #[test]
    fn a_patrolling_body_walks_when_it_has_nothing_to_attack() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.patrols = true;
        });
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(world.wandered, vec![1]);
        assert!(tick.done, "one patrol leg is the whole turn");

        // The same body without the patrol flag stands still.
        let mut fixed = FakeWorld::armed_and_aimed(&[1], 9);
        fixed.sensed.entry(1).and_modify(|s| s.target = None);
        let mut fixed_side = AiSide::new(2);
        let fixed_tick = fixed_side.tick(&mut fixed);
        assert_eq!(fixed_tick.acted, None);
        assert!(fixed.wandered.is_empty(), "a fixed body does not patrol");
    }

    /// M9: **the patrol point survives across turns.** `thinkPatrol` keeps it in the node
    /// (`+80/+84`) and only draws a new one once the body is standing on it -- which is the whole
    /// difference between a body walking somewhere and a body wandering the map at random, the
    /// symptom the live `r3` run showed.
    #[test]
    fn the_patrol_point_is_drawn_once_and_walked_to_until_the_body_arrives() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.patrols = true;
        });
        world.next_draw = 42;
        let mut side = AiSide::new(2);

        // Turn one: nothing stored, so the body draws `42` and walks toward it.
        side.tick(&mut world);
        assert_eq!(world.draws, vec![1], "the first turn draws");
        assert_eq!(world.walked_to, vec![(1, 42)]);

        // Turns two and three: still short of `42`, so it must NOT draw again -- it walks to the
        // SAME point. A fresh draw here is exactly the pre-M9 behaviour.
        world.next_draw = 77;
        for _ in 0..2 {
            side.begin_turn();
            side.tick(&mut world);
        }
        assert_eq!(world.draws, vec![1], "a body en route must not draw again");
        assert_eq!(world.walked_to, vec![(1, 42), (1, 42), (1, 42)]);

        // Arrived: standing on the stored point is what makes it draw the next one.
        world.stands_on.insert(1, 42);
        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(world.draws, vec![1, 1], "arriving draws a new point");
        assert_eq!(world.walked_to.last(), Some(&(1, 77)));
    }

    /// M9: an unreachable point is put back rather than ending the patrol for good -- the
    /// original's empty-route case writes the body's own position into `+80/+84`.
    #[test]
    fn an_unreachable_patrol_point_is_cleared_so_the_next_turn_draws_again() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.patrols = true;
        });
        world.next_draw = 42;
        world.unreachable.insert(42);
        let mut side = AiSide::new(2);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, None, "no walk was queued");
        assert!(tick.done, "the turn still ends");

        // Nothing was stored, so the next turn draws afresh instead of retrying `42` forever.
        world.next_draw = 77;
        world.unreachable.clear();
        side.begin_turn();
        side.tick(&mut world);
        assert_eq!(world.draws, vec![1, 1]);
        assert_eq!(world.walked_to, vec![(1, 77)]);
    }

    /// M9: `randomNPC(<n>)` walks -- and it draws through the CIVILIAN draw, carrying its spread,
    /// not through the patrol one. Before M9 these bodies were handed a combat leaf, saw "no
    /// weapon", went to `thinkWeaponSearch` and never came out.
    #[test]
    fn a_random_npc_walks_its_own_square_and_never_enters_the_combat_leaf() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            // A civilian carries no weapon, which is precisely what used to strand it.
            s.has_usable_weapon = false;
            s.civilian = Some(CivilianBehaviour::Wanders { spread: 4 });
        });
        world.next_draw = 55;
        let mut side = AiSide::new(8);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Patrol { body: 1 }));
        assert_eq!(
            world.civilian_draws,
            vec![(1, 4)],
            "it must draw with its own spread, through the civilian draw"
        );
        assert!(
            world.draws.is_empty(),
            "a civilian must not use the patrol pass-field draw"
        );
        assert_eq!(world.walked_to, vec![(1, 55)]);
        assert!(tick.done);

        // And it never touched the combat machine: no leaf was left parked in `WeaponSearch`.
        assert_ne!(side.state_of(1), Some(State::WeaponSearch));
    }

    /// M9: `indifferent`/`fixednpc` hand the turn straight back -- `sub_59AA50` and `sub_59A9B0`
    /// have no walk in them at all.
    #[test]
    fn an_indifferent_body_ends_its_turn_without_moving_or_drawing() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.has_usable_weapon = false;
            s.civilian = Some(CivilianBehaviour::Still);
        });
        let mut side = AiSide::new(8);

        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, None, "it does nothing at all");
        assert!(tick.done, "and its turn is over immediately");
        assert!(world.civilian_draws.is_empty());
        assert!(world.walked_to.is_empty());
        // A body reporting a full fraction is what keeps the progress bar honest.
        assert_eq!(tick.fraction, 1.0);
    }

    /// A patrolling body that SEES somebody attacks instead of patrolling.
    #[test]
    fn a_patrolling_body_with_a_target_attacks_instead() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.patrols = true);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
        assert!(world.wandered.is_empty(), "a target beats a patrol leg");
    }

    /// Nowhere to patrol to: the body simply spends its turn standing, without asking again every
    /// frame.
    #[test]
    fn a_patrolling_body_with_nowhere_to_go_still_ends_its_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| {
            s.target = None;
            s.patrols = true;
        });
        world.refuse_wander.insert(1);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, None);
        assert!(tick.done);
        assert!(!tick.exhausted);
    }

    /// M7.3: a body in SHOCK loses the rest of its turn where it stands, and its tree is left
    /// untouched -- panic replaces the driver in the original, it does not feed the tree.
    #[test]
    fn a_body_in_shock_loses_its_turn_without_thinking() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.mood = Mood::Frozen);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Frozen { body: 1 }));
        assert!(tick.done);
        assert!(world.fired.is_empty(), "a frozen body must not shoot");
        assert_eq!(side.state_of(1), None, "its leaf must not have been ticked");
    }

    /// A PANICKING body runs from its target instead of firing at it, even with a clear shot.
    #[test]
    fn a_panicking_body_flees_instead_of_firing() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.mood = Mood::Fleeing);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Flee { body: 1, from: 9 }));
        assert_eq!(world.fled, vec![(1, 9)]);
        assert!(
            world.fired.is_empty(),
            "fleeing must beat a clear line of fire"
        );
    }

    /// Nowhere to run: the body loses the turn rather than being asked every frame forever.
    #[test]
    fn a_cornered_panicking_body_gives_up_its_turn() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.mood = Mood::Fleeing);
        world.refuse_flee.insert(1);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::GaveUp { body: 1 }));
        assert!(tick.done);
    }

    /// BERSERK is not a special case of acting: it fires exactly like a calm body. Pinned so the
    /// arm cannot be quietly folded into the fleeing one.
    #[test]
    fn a_berserk_body_attacks_like_a_calm_one() {
        let mut world = FakeWorld::armed_and_aimed(&[1], 9);
        world.sensed.entry(1).and_modify(|s| s.mood = Mood::Berserk);
        let mut side = AiSide::new(2);
        let tick = side.tick(&mut world);
        assert_eq!(tick.acted, Some(Act::Fire { body: 1, target: 9 }));
        assert!(world.fled.is_empty(), "berserk is not flight");
    }
}
