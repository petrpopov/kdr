//! Узел гражданского (`CivilianNode`): мир, состояния и тик.

use super::*;

// CivilianNode -- the machine behind `randomNPC(<n>)`, and it is neither leaf

/// M12 (P1-12): the states of `CivilianNode::tick` (`sub_59A760`, vtable `0x6953CC` slot 2).
///
/// PROVED BY DISASSEMBLER. The dispatcher is a real `switch` over the node's `+8`:
///
/// ```asm
/// 0x0059a7d9  cmp eax, 0xA
/// 0x0059a7dc  ja  0x59a7ef                    ; the default arm -- see the trap below
/// 0x0059a7de  jmp dword ptr [eax*4 + 0x59a8ac]
/// ```
///
/// and the eleven dwords at `0x59A8AC`, read out of the image, are the eleven targets below.
///
/// # ⚠️ The trap this port deliberately does NOT reproduce
///
/// The `default` arm jumps to the same `test bl, bl / jne` the handlers land on, and `bl` was
/// initialised to `1`. **Any state above `10` therefore spins inside `tick` forever** -- and
/// `sub_59ADE0` (vtable slot 8, "switch this node off") writes exactly `11`. That is a contract on
/// the OWNER: stop ticking a node the moment `sub_59AE40` (slot 7) answers "finished". The owner
/// here is [`super::ai_turn::AiSide`], which asks the same question before it enters the machine,
/// so [`CivilianState::Finished`] leaves the loop instead of hanging the game.
///
/// # What is NOT a state, and what is
///
/// * **`0` is not walking.** It is the per-tick decision handler; the walking lives in `3`, `4`
///   and `8`. The port's earlier note had this backwards.
/// * **Case `10` IS represented, since M12 wave 2.** An earlier revision of this doc left it out
///   on the reading that its only entry was a pickup off the ground; it is not. The branch that
///   writes `10` iterates the body's OWN container (`sub_520630(sub_538050(body), .., 8, 2)`),
///   which is a RELOAD, and this port has one. See [`CivilianNode::tick_ammo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CivilianState {
    /// `0` `sub_598EB0` -- the root decision. Alarm -> `6`/`4`, pending pause -> `2`, an idle
    /// budget over `3` -> `8`/`6`, otherwise `1`.
    Root,
    /// `1` -- inline in the dispatcher: `*a2 = 1`, state back to `0`, fraction `1.0`. The turn is
    /// played out.
    Done,
    /// `2` `sub_599AF0` -- count the pause down.
    Wait,
    /// `3` `sub_599020` -- take the point out of `CheckPoints` and walk to it.
    GoToPoint,
    /// `4` `sub_5993A0` -- **run away** along the vector stored when the body was shot.
    Flee,
    /// `5` `sub_598A00` -- arrival: turn onto the point's facing, and arm the pause if the point
    /// asked for one.
    Arrived,
    /// `6` `sub_598550` -- an ARMED civilian shoots back at a faction in its own hostile mask.
    Engage,
    /// `7` `sub_599CB0` -- say something about the objects within `1.0` of the body.
    Comment,
    /// `8` `sub_599B30` -- 40% to walk to the nearest "point of interest" instead of a route point.
    GoToInterest,
    /// `9` `sub_599EA0` -- weapon and ammunition.
    Ammo,
    /// `10` -- inline in the dispatcher: the cooldown gate `9` leaves behind after a reload.
    ///
    /// PROVED BY DISASSEMBLER (`0x0059a85b movss xmm0, [0x70D960] / comiss xmm0, [esi+0x18] /
    /// jbe`): while the clock has not passed the node's `+24`, the tick ends here (and, uniquely
    /// among the eleven arms, `*a2` is not written at all); once it has, the state goes back to
    /// `9` and the switch is re-entered in the SAME tick.
    ReloadCooldown,
    /// `11` -- `sub_59ADE0` wrote it: the node is switched off. NOT a case of the switch; see the
    /// type doc's trap.
    Finished,
}

/// What `CivilianNode::tick` asked the world to do this frame, for the caller to report.
///
/// The node performs its actions THROUGH [`CivilianWorld`] rather than returning them, because
/// several of its states branch on whether the action succeeded (state `3` retries up to six times
/// with a freshly drawn point each time). This is only the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CivilianAct {
    /// A `MoveActivity` (`sub_5AD870`, mask `0x27`) was queued -- states `3`, `4` and `8`.
    Walk,
    /// A `RotateActivity` (`sub_5AE170`, mask `3`) was queued -- state `5`.
    Turn,
    /// An attack activity (`sub_5AE2E0`) was queued at that body -- state `6`.
    Shoot(usize),
    /// Лежащий ствол взят в руки — охота state `9` (`sub_599EA0`, else).
    TakeWeapon,
}

/// The seams `CivilianNode` needs from a running level, already bound to ONE body.
///
/// This is deliberately not [`super::ai_turn::Sensed`]: the civilian machine asks its questions
/// **in the middle of** its handlers and branches on the answers (state `3` builds up to six
/// routes in one tick, state `4` up to seven cells), so a snapshot taken before the tick could not
/// express it. [`super::ai_turn::AiSide`] adapts a `dyn AiWorld` plus a body index onto this.
pub trait CivilianWorld {
    /// `sub_510C20(n)` -- a uniform integer over `[0, n - 1]`.
    fn roll_int(&mut self, n: u32) -> u32;
    /// `sub_510BE0()` -- a uniform real over `[0, 1]`, closed at the top (see
    /// [`super::rng::Lehmer::next_f32`]).
    fn roll_real(&mut self) -> f32;
    /// `sub_5B5370` -- the cell this body stands on.
    fn here(&self) -> Option<usize>;
    /// `CheckPoints` slot 3 -- the point the body is currently walking to.
    fn point(&mut self) -> Option<crate::logic::checkpoints::CheckPoint>;
    /// `CheckPoints` slot 5 (plus slots 4 and 6, which a circle never needs) -- move on to the next
    /// point. For `CircleCheckPoints` that is a fresh draw, `sub_523EF0`.
    fn next_point(&mut self);
    /// `sub_55C2E0` + `sub_5AD870(..., 0x27)` -- route to `cell` and queue the walk. `false` is the
    /// engine's empty route, which is what makes every retry loop in this machine turn over.
    ///
    /// All three walking states (`3`, `4`, `8`) pass the same mask `0x27`, which is NOT the enemy
    /// classes' `0x3A7` ([`super::activity::MASK_MOVE`]): a civilian's walk lacks the
    /// `0x200`/`0x100`/`0x80` decorators. What those switch on has not been read, and this port's
    /// mover reads no move mask at all, so the difference is recorded here rather than carried as a
    /// constant nothing consumes.
    fn walk_to(&mut self, cell: usize) -> bool;
    /// `sub_5AE170(body, facing, 3)` -- queue the turn onto a route point's own heading.
    fn turn_to(&mut self, facing: f32) -> bool;
    /// `sub_5993A0`'s `(*(vtbl + 12))(character)` -- the scalar it tests `>= 2` and then uses as a
    /// distance IN CELLS. See [`CivilianNode::tick_flee`] for why this port feeds it move points.
    fn range(&self) -> i32;
    /// `sub_5B23E0(sub_516680(character))` -- the scalar `sub_598EB0` tests `> 3`.
    fn wander_budget(&self) -> i32;
    /// `sub_597BA0` -- "is there a type-8 (mode 1) item to be had". Decides `6` against `4` on the
    /// alarm path and whether being shot raises the alarm flag at all.
    fn weapon_nearby(&self) -> bool;
    /// `sub_516A10(character, 1) != 0 && sub_538050(it) != 0` -- a category-`1` item with a
    /// non-empty stack, i.e. a loaded weapon in hand.
    fn loaded_weapon(&self) -> bool;
    /// `sub_516A10(character, 1) != 0` alone -- a weapon in the hands, EMPTY OR NOT.
    ///
    /// The two questions are one `if`/`else` in `sub_599EA0` and they select different branches:
    /// a weapon with rounds sends the node home (`0`), a weapon without them makes it reload, and
    /// no weapon at all sends it hunting. Answering this with [`Self::loaded_weapon`] collapses
    /// the middle branch out of existence, which is what the port did before M12 wave 2.
    fn has_weapon(&self) -> bool;
    /// `sub_599EA0`'s middle branch -- **reload the weapon in the hands from the body's own
    /// stacks**, and the state `10` cooldown afterwards is what makes it cost a turn.
    ///
    /// This is NOT a pickup off the ground, which is the reading that kept it unported: the
    /// iterator is `sub_520630(sub_538050(body), .., 8, 2)`, opened on the body's OWN container,
    /// and the item it accepts is the one whose type matches the weapon's ammunition type
    /// (`sub_537860(weapon) == sub_537850(item)`). Either the whole stack goes in
    /// (`sub_538050(item) <= sub_537F70(weapon)`, i.e. it does not overfill the magazine) or a
    /// magazine's worth is split off it. `false` when nothing matched, which drops the node into
    /// the same tail the "no weapon at all" branch ends on.
    fn reload(&mut self) -> bool;
    /// `sub_545F70(entity->graphHuman(), 1 | 2)` -- **the frightened civilian RUNS**.
    ///
    /// PROVED BY DISASSEMBLER, and it corrects a reading this file carried until M12 wave 2. The
    /// call was recorded as "a pose whose argument has not been shown to mean anything this port
    /// models"; it is [`super::movepoints::set_gait`], which the port has had since
    ///
    /// ```asm
    /// 0x00598ae7  push 1                 ; sub_598AB0, "somebody hit me"
    /// 0x00598aeb  call dword ptr [edx + 0x10]
    /// 0x00598af0  call 0x545f70          ;   -> gait = 1 = RUN
    /// 0x00598f39  push 2                 ; sub_598EB0, +40 has counted down to zero
    /// 0x00598f3d  call dword ptr [edx + 0x10]
    /// 0x00598f42  call 0x545f70          ;   -> gait = 2 = WALK
    /// ```
    ///
    /// (The `push` belongs to `sub_545F70`, which is `ret 4`; the vtable call between them takes
    /// no argument and only fetches the `GraphHuman`. Hex-Rays agrees -- `sub_545F70(v7, 1)`.)
    /// The same `sub_545F70` is what the engine's three posture buttons (`sub_5731D0`,
    /// `sub_573240`, `sub_5732F0`) call, and `1` is running there too.
    ///
    /// ⇒ being shot does not put a civilian into a special animation. It makes it **run for ten
    /// ticks and then go back to walking**, at the port's own [`super::movepoints::mp_per_hex`]
    /// price for a run.
    fn set_gait(&mut self, gait: Gait);
    /// The body scan of `sub_598550`: the first entity whose faction byte (`sub_516670`) intersects
    /// `factions` and which `sub_528330` says can be shot at from here.
    fn hostile_in_sight(&self, factions: u32) -> Option<usize>;
    /// `sub_5AE2E0(..., 0x17087, ...)` -- queue the shot.
    fn shoot(&mut self, target: usize) -> bool;
    /// `my position - his position`, the vector state `4` runs along.
    fn away_from(&self, target: usize) -> Option<[f32; 3]>;
    /// `sub_5993A0`'s projection: this body's own cell in world XY, plus `range * direction`, back
    /// through `sub_40E9F0`. `None` when the result leaves the map or lands on a blocked cell.
    fn flee_cell(&self, away: [f32; 3], range: i32) -> Option<usize>;
    /// The same test for the fallback's `(dx, dy)` offset FROM THE CURRENT CELL.
    fn cell_offset(&self, dx: i32, dy: i32) -> Option<usize>;
    /// `sub_5B59A0` -- the cell of the nearest object of type `7`, the "point of interest" state `8`
    /// walks to.
    fn interest_cell(&mut self) -> Option<usize>;
    /// Взять ПЕРВЫЙ ДОСТИЖИМЫЙ лежащий ствол В РУКИ — охота за оружием
    /// ветки «оружия нет вовсе» (`sub_599EA0`, else): скан тип-8/режим-1, проверка
    /// достижимости `sub_527F80(1, entity, item, 3, ...)` и `sub_516F50(container, 3, item)`.
    /// Цены MP у тела `sub_599EA0` нет. `false` — оружия в пределах досягаемости нет.
    fn take_ground_weapon(&mut self) -> bool;
}

/// How many ticks the frightened pose is held after a hit -- `0x00598ad9 mov [edi+0x28], 0xA`.
pub const CIVILIAN_SCARED_TICKS: i32 = 10;

/// `sub_5993A0`'s own budget gate: below this the state gives the turn straight back.
///
/// `0x005993e1 cmp eax, 2 / jl`. ⚠️ That the scalar is MOVE POINTS is a **conclusion, not a
/// proof**: the very same number is used ten instructions later as a distance in cells, which
/// reads just as well as a speed. See [`CivilianWorld::range`].
pub const CIVILIAN_FLEE_MIN_RANGE: i32 = 2;

/// `sub_598EB0`'s own gate on doing anything at all this tick: `sub_5B23E0(...) > 3`.
pub const CIVILIAN_IDLE_MIN_BUDGET: i32 = 3;

/// The chance state `8` takes the walk to a point of interest.
///
/// PROVED BY DISASSEMBLER: `0x00599bce comiss xmm0, dword ptr [0x6849d8] / ja`, and the four bytes
/// at `0x6849D8` are `cd cc cc 3e` = `0x3ECCCCCD`. A draw strictly ABOVE it refuses, so the branch
/// is taken 40% of the time. Written as the bit pattern rather than as `0.4` because the two are
/// not the same `f32` and the comparison is `<=`.
pub const CIVILIAN_INTEREST_CHANCE: f32 = f32::from_bits(0x3ECC_CCCD);

/// M12 (P1-12): `CivilianNode` -- `sub_59A760` and the nine handlers it dispatches to.
///
/// The field names are the serialiser's (`sub_597F40` writes `+60, +40, +56, +36, +32, +20, +8,
/// +12, +16` and then the `CheckPoints` object, which is what proves which fields are state and
/// which are scratch).
///
/// # What this port leaves out, and why -- all of it recorded rather than invented
///
/// * **The reply fields `+12`/`+16`/`+20`/`+24` and the epilogue `sub_59A0E0` that pumps them.**
///   Re-checked in M12 wave 2 by reading every access to those four offsets across all sixteen
///   functions of the class: `+12`, `+16` and `+20` are written by states `0`, `1`, `2` and `5`,
///   by `sub_598AB0` (`+12 = 1`, `+20 = 3`) and by `sub_599750` (the same pair), and they are read
///   by **`sub_59A0E0` and nothing else**. `sub_59A0E0` in turn does one thing: count `+20` down
///   and re-arm `+24` from `(*(vtbl + 24))(bodyData->+16, 6 | 9)`. So the whole subsystem exists
///   to time SPEECH (`sub_544D00`), and two separate things are missing before it could be ported
///   -- an utterance sink, and the meaning of that accessor, which is **UNRESOLVED** (it returns
///   an absolute time; `FixedNPCNode`'s `sub_59A9B0` uses index `9` of it the same way). Porting
///   the counters without either would add node state nothing reads, which is the exact defect
///   `docs/06-spec-driven-porting.md` exists to stop.
/// * **State `7`'s body, `sub_599CB0`** -- for the same reason, plus a second one: it needs the
///   set of level objects within `1.0` of the body, and this port has no index of the engine's
///   typed objects at all (the same gap that makes [`CivilianWorld::interest_cell`] answer `None`
///   in the live game). The transition it performs (back to `0`) IS ported.
/// * **The noise event, `sub_599750`** -- observer id `6`. Its radius was re-measured this wave
///   and is now proved rather than paraphrased: `0x005997cc movss xmm0, [0x682ac4] / comiss xmm0,
///   xmm2 / jbe`, and the four bytes at `0x682AC4` are `00 00 c8 42` = `100.0`. That is compared
///   against a SQUARED distance, so the radius is **10.0 world units**. It is not ported because
///   the handler's entire body is `+20 = 3; +12 = 1` -- the reply fields above. A civilian that
///   hears a shot next to it does not flee, does not change state and does not even look round;
///   it starts talking. With no utterance sink the handler would be a no-op with a caller.
/// * **The "no weapon at all" branch of state `9`** (`sub_516A10(character, 2047)` and the
///   type-8/mode-1 scan `sub_527F80` accepts). That one IS a hunt for something lying about, and
///   this port has no ground-item subsystem; the engine's own "found nothing" outcome (state `8`)
///   is what runs. The recon report also flags its "stay in `9`" tail as a possible in-tick loop
///   that must be checked on live data before it is copied, which this port therefore does not
///   copy.
/// * **The length of the state `10` cooldown.** The gate itself is ported; the value it waits for
///   comes from the same unidentified accessor, index `8`. See [`CivilianNode::tick_reload_wait`].
///
/// # What M12 wave 2 ADDED, having disproved the reason it was missing
///
/// * **The frightened gait** -- `sub_545F70(.., 1)` on a hit and `(.., 2)` ten ticks later. This
///   was recorded as an unmodelled "pose"; it is [`super::movepoints::set_gait`], which the port
///   has had since M5.8. See [`CivilianWorld::set_gait`] for the instruction stream.
/// * **The reload half of state `9` and the state `10` that follows it** -- recorded as a pickup
///   off the ground, which is the OTHER branch. See [`CivilianWorld::reload`].
///
/// # ⚠️ There is no authorial safety net on this class
///
/// The engine prints a Russian log line at every state change of its nine COMBAT nodes
/// (`crates/kdgame/recon/AI-STATE-LOG-STRINGS.md`) and **not one** for the civilian ones. Every
/// transition below was read off the instruction stream with nothing to check it against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CivilianNode {
    /// `+8`.
    pub(super) state: CivilianState,
    /// `+36` -- how many more ticks of pause are owed. Armed only by state `5`, and only when the
    /// route point asked for it ([`super::checkpoints::CheckPoint::wait`]).
    pub(super) wait_counter: i32,
    /// `+40` -- ticks of frightened pose left. See the type doc: counted, not shown.
    pub(super) scared_ticks: i32,
    /// `+32` -- "something hit me since my last tick".
    pub(super) alarmed: bool,
    /// `+56` -- the FACTION CODES this body has fallen out with, or-ed together
    /// (`super::turn::Side::code`: player `4`, enemy `2`, civilian `8`). Empty until something
    /// shoots this body: a civilian has no other sense at all.
    pub(super) hostile_factions: u32,
    /// `+44/+48/+52` -- the direction AWAY from whatever last hit the body. Scratch in the
    /// original too: `sub_597F40` does not serialise it.
    pub(super) away: [f32; 3],
    /// What the last tick queued, for the caller's report. Not a field of the original.
    pub(super) last_act: Option<CivilianAct>,
}

impl Default for CivilianNode {
    fn default() -> Self {
        Self::new()
    }
}

impl CivilianNode {
    /// A node parked in [`CivilianState::Root`], with nothing to be angry about.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: CivilianState::Root,
            wait_counter: 0,
            scared_ticks: 0,
            alarmed: false,
            hostile_factions: 0,
            away: [0.0; 3],
            last_act: None,
        }
    }

    #[must_use]
    pub fn state(&self) -> CivilianState {
        self.state
    }

    /// `+56` -- see the field's own doc.
    #[must_use]
    pub fn hostile_factions(&self) -> u32 {
        self.hostile_factions
    }

    /// `+40`.
    #[must_use]
    pub fn scared_ticks(&self) -> i32 {
        self.scared_ticks
    }

    /// `+36`.
    #[must_use]
    pub fn wait_counter(&self) -> i32 {
        self.wait_counter
    }

    /// What the last [`Self::tick`] queued on the world.
    #[must_use]
    pub fn last_act(&self) -> Option<CivilianAct> {
        self.last_act
    }

    /// Place the node in a given state. For tests and for a caller restoring a saved node -- the
    /// original's own serialiser (`sub_597F40`) reads `+8` straight out of the stream.
    pub fn set_state(&mut self, state: CivilianState) {
        self.state = state;
    }

    /// `sub_59ADE0` -- vtable slot 8: `*(this + 8) = 11`, then ask slot 7.
    pub fn stop(&mut self) {
        self.state = CivilianState::Finished;
    }

    /// `sub_59AE40` -- vtable slot 7: `*(this + 8) == 11 && *(this + 64) == 0`. The second term is
    /// the activity slot, which lives in the scene here, so the caller passes it in.
    #[must_use]
    pub fn is_stopped(&self, action_busy: bool) -> bool {
        self.state == CivilianState::Finished && !action_busy
    }

    /// `sub_598AB0` -- event `5` of the observer `sub_59AD60`: **something hit ME**.
    ///
    /// PROVED BY DISASSEMBLER (`0x598abf..0x598b2e`), and it is the ONLY sense this class has.
    /// There is no handler for a neighbour dying, for seeing an enemy, or for anybody else's
    /// alarm; an enemy enters a civilian's world exclusively by shooting it. The caller must not
    /// invent the other three.
    ///
    /// `attacker` is `None` when the engine's `a2` is null -- then the pose and the counter still
    /// run and nothing else does.
    ///
    /// The engine's first act is to check that the victim is this body (`sub_59C750(a3)` against
    /// `+60`) and return otherwise; here the caller has already resolved the node, so the check is
    /// its job.
    pub fn on_hit(&mut self, world: &mut dyn CivilianWorld, attacker: Option<CivilianAttacker>) {
        self.scared_ticks = CIVILIAN_SCARED_TICKS;
        // `0x00598ad9 mov [edi+0x28], 0xA` and then `sub_545F70(graphHuman, 1)` -- and note the
        // order the engine writes them in: the counter is armed and the gait is set BEFORE the
        // attacker is even looked at, so a hit from nobody (`a2 == nullptr`, an explosion with no
        // owner) still makes the body run.
        world.set_gait(Gait::Run);
        // The reply fields `+12 = 1` / `+20 = 3` are the only other writes here -- see the type
        // doc for why they are not carried.
        let Some(attacker) = attacker else {
            return;
        };
        self.hostile_factions |= attacker.faction;
        // `if (!sub_597BA0(this)) *(this+32) = 1` -- the alarm is raised only when there is NO
        // weapon to be had, which is what sends the body to state `4` (run) rather than `6`
        // (shoot back) on the next tick.
        if !attacker.weapon_nearby {
            self.alarmed = true;
        }
        self.away = attacker.away;
    }

    /// `case 0` -- `sub_598EB0`, the per-tick decision. NOT the walking state.
    pub(super) fn tick_root(&mut self, world: &mut dyn CivilianWorld) -> bool {
        // `*(this+16) = *(this+12); *(this+12) = 0` -- parking the reply mode. Not ported.
        if self.alarmed {
            // `2 * sub_597BA0(this) + 4`: a weapon within reach means shoot back, otherwise run.
            let armed = world.weapon_nearby();
            self.alarmed = false;
            self.state = if armed {
                CivilianState::Engage
            } else {
                CivilianState::Flee
            };
            return true;
        }
        if self.wait_counter > 0 {
            self.state = CivilianState::Wait;
            return true;
        }
        // `0x00598f24 test ecx, ecx / je` -- the counter is only touched when it is non-zero, and
        // the walk is restored on the tick it REACHES zero, not on every tick after it.
        if self.scared_ticks != 0 {
            self.scared_ticks -= 1;
            if self.scared_ticks <= 0 {
                world.set_gait(Gait::Walk);
            }
        }
        if world.wander_budget() > CIVILIAN_IDLE_MIN_BUDGET {
            // `2 * (*(this+56) == 0) + 6`: nobody to be angry at means go for a walk.
            self.state = if self.hostile_factions == 0 {
                CivilianState::GoToInterest
            } else {
                CivilianState::Engage
            };
            return true;
        }
        self.state = CivilianState::Done;
        false
    }

    /// `case 2` -- `sub_599AF0`. Always re-dispatches.
    pub(super) fn tick_wait(&mut self) -> bool {
        self.wait_counter -= 1;
        self.state = if self.wait_counter > 0 {
            CivilianState::Done
        } else {
            // ...and `*(this+16) = 0`, the parked reply mode, which this port does not carry.
            CivilianState::Root
        };
        true
    }

    /// `case 3` -- `sub_599020`: walk to the current route point, retrying with fresh points.
    ///
    /// The retry structure is the engine's and is worth spelling out, because it is where
    /// `randomNPC(<n>)`'s wandering actually happens:
    ///
    /// ```text
    /// attempts = sub_510C20(6) + 1                 -- 1..6
    /// repeat attempts times:
    ///     point = CheckPoints slot 3               -- the CURRENT point, not a new one
    ///     route = sub_55C2E0(body, point)
    ///     if route non-empty and the cell is not blocked: state = 5, queue the walk, done
    ///     repeat sub_510C20(11) times:             -- 0..10 times, so a retry may re-use the
    ///         CheckPoints slot 5                   --   same point
    /// state = 1
    /// ```
    ///
    /// Always answers "do not re-dispatch" (`return 0`), whichever way it went.
    pub(super) fn tick_go_to_point(&mut self, world: &mut dyn CivilianWorld) -> bool {
        let attempts = world.roll_int(6) + 1;
        for _ in 0..attempts {
            if let Some(point) = world.point() {
                if world.walk_to(point.cell) {
                    self.last_act = Some(CivilianAct::Walk);
                    self.state = CivilianState::Arrived;
                    return false;
                }
            }
            let redraws = world.roll_int(11);
            for _ in 0..redraws {
                world.next_point();
            }
        }
        self.state = CivilianState::Done;
        false
    }

    /// `case 4` -- `sub_5993A0`: **run away**, and the ONLY numeric budget test in the class.
    ///
    /// ⚠️ This is NOT [`super::ai_turn::Mood::Fleeing`] and must never be merged with it.
    /// `sub_5834E0` (`StrategyDetail::UsualPanicSelector`) forces `normal` when
    /// `sub_516670(body) == 8`, and `super::turn::Side::Civilian.code()` IS `8`, so **a civilian
    /// never enters the panic table at all** -- no morale roll, no endurance counter, no driver
    /// swap. Running away is this state, and its direction is the vector stored when the body was
    /// shot, not "away from whatever I can see".
    ///
    /// The order of the random draws in the fallback is the engine's, `int, int, real, real`, and
    /// the offset is measured from the CURRENT cell -- unlike
    /// [`super::checkpoints::CirclePoints::draw`], which looks almost identical and measures from
    /// the spawn cell and draws a fifth value for the facing. Two look-alike idioms, two
    /// generators; sharing one implementation between them would desynchronise both.
    pub(super) fn tick_flee(&mut self, world: &mut dyn CivilianWorld) -> bool {
        let range = world.range();
        if range < CIVILIAN_FLEE_MIN_RANGE {
            self.state = CivilianState::Done;
            return true;
        }
        // `1.0 / sqrt(x*x + y*y + z*z)`, written back into the node's own field.
        let length = (self.away[0] * self.away[0]
            + self.away[1] * self.away[1]
            + self.away[2] * self.away[2])
            .sqrt();
        if length > 0.0 {
            for axis in &mut self.away {
                *axis /= length;
            }
            if let Some(cell) = world.flee_cell(self.away, range) {
                if world.walk_to(cell) {
                    self.last_act = Some(CivilianAct::Walk);
                    self.state = CivilianState::Done;
                    return false;
                }
            }
        }
        // A zero-length vector divides by zero in the original and reaches the same fallback with
        // NaNs, which no cell test can accept. Skipping the projection is this port's guard, not a
        // behaviour of its own.
        let attempts = world.roll_int(6) + 1;
        for _ in 0..attempts {
            let dx = i32::try_from(world.roll_int(11)).unwrap_or(0) + range;
            let dy = i32::try_from(world.roll_int(11)).unwrap_or(0) + range;
            let dx = if world.roll_real() > 0.5 { -dx } else { dx };
            let dy = if world.roll_real() > 0.5 { -dy } else { dy };
            if let Some(cell) = world.cell_offset(dx, dy) {
                if world.walk_to(cell) {
                    self.last_act = Some(CivilianAct::Walk);
                    self.state = CivilianState::Done;
                    return false;
                }
            }
        }
        self.state = CivilianState::Done;
        true
    }

    /// `case 5` -- `sub_598A00`: arrival, and the one place a pause is ever armed.
    pub(super) fn tick_arrived(&mut self, world: &mut dyn CivilianWorld) -> bool {
        let Some(point) = world.point() else {
            self.state = CivilianState::Root;
            return true;
        };
        if world.here() != Some(point.cell) {
            self.state = CivilianState::Root;
            return true;
        }
        if world.turn_to(point.facing_radians) {
            self.last_act = Some(CivilianAct::Turn);
        }
        self.state = CivilianState::Done;
        if point.wait {
            // `sub_510C20(5) + 1` -- ONE draw written to both `+36` and `+20`, plus `+16 = 2`.
            // Only the pause counter survives into this port; see the type doc.
            self.wait_counter = i32::try_from(world.roll_int(5)).unwrap_or(0) + 1;
        }
        false
    }

    /// `case 6` -- `sub_598550`: an armed civilian shoots, and then runs.
    ///
    /// Note the destination: on a successful shot the state becomes `4`, not `6` again. The engine
    /// makes an armed civilian fire ONE activity and then leave along the same away-vector an
    /// unarmed one would have used, which is why this state feeds `+44/+48/+52` too.
    pub(super) fn tick_engage(&mut self, world: &mut dyn CivilianWorld) -> bool {
        if !world.loaded_weapon() {
            self.state = CivilianState::Ammo;
            return true;
        }
        if let Some(target) = world.hostile_in_sight(self.hostile_factions) {
            self.state = CivilianState::Flee;
            if let Some(away) = world.away_from(target) {
                self.away = away;
            }
            if world.shoot(target) {
                self.last_act = Some(CivilianAct::Shoot(target));
            }
            return false;
        }
        self.state = CivilianState::GoToInterest;
        false
    }

    /// `case 8` -- `sub_599B30`: 40% to walk to the nearest point of interest, otherwise back to
    /// the route.
    ///
    /// The two calls are in this order and the `&&` short-circuits, so the draw is only made when
    /// there IS somewhere to go. That matters for the random stream and is kept.
    pub(super) fn tick_go_to_interest(&mut self, world: &mut dyn CivilianWorld) -> bool {
        if let Some(cell) = world.interest_cell() {
            if world.roll_real() <= CIVILIAN_INTEREST_CHANCE && world.walk_to(cell) {
                self.last_act = Some(CivilianAct::Walk);
                self.state = CivilianState::Comment;
                return false;
            }
        }
        self.state = CivilianState::GoToPoint;
        true
    }

    /// `case 9` -- `sub_599EA0`: the weapon check, **the reload**, and the tail.
    ///
    /// The engine's three outcomes, in its own order:
    ///
    /// ```text
    /// weapon = sub_516A10(character, 1)            -- category 1, i.e. "in the hands"
    /// if weapon and sub_538050(weapon) != 0:   state = 0,  return 1   -- loaded, nothing to do
    /// if weapon:                                                     -- present but EMPTY
    ///     for item in container(character, type 8, mode 2):          -- MY OWN stacks
    ///         if sub_537860(weapon) == sub_537850(item):
    ///             load it whole, or split a magazine's worth off it
    ///             state = 10, +24 = cooldown,  return 0              -- the turn ends here
    /// else:                                                          -- no weapon at all
    ///     stow ANY active item into the backpack (sub_516A10(.., 2047) + 51F670/516F50(.., 7))
    ///     first REACHABLE ground weapon -> into the HANDS, state stays 9, return 1
    ///     ... nothing found: state = 8,  return 1
    /// state = 8,  return 1
    /// ```
    ///
    /// **The middle branch is a RELOAD**, which is why it is here now and was not before: the
    /// iterator is opened on `sub_538050(body)` -- the body's own container -- not on the level,
    /// and this port has had [`super::carried::reload`] since M11. The branch that really does
    /// search the ground is the `else`, ported at KDR-131 волна D on the wave-A ground scan.
    ///
    /// The reload branch returns `0`: it does NOT re-dispatch, so a civilian that reloads spends
    /// the rest of its frame doing nothing. The hunt branch returns `1` and STAYS in state `9` --
    /// the same-tick re-dispatch the engine does; the taken weapon makes the next pass read
    /// "armed", so the loop terminates (and [`MAX_STEPS_PER_FRAME`] guards the rest).
    pub(super) fn tick_ammo(&mut self, world: &mut dyn CivilianWorld) -> bool {
        if world.loaded_weapon() {
            self.state = CivilianState::Root;
            return true;
        }
        if world.has_weapon() {
            if world.reload() {
                self.state = CivilianState::ReloadCooldown;
                return false;
            }
            self.state = CivilianState::GoToInterest;
            return true;
        }
        // Ветки «оружия нет вовсе»: любой активный предмет — в рюкзак (в порту пустые руки
        // и так не мешают; активного не-оружия машина не носит), затем первый достижимый
        // лежащий ствол — В РУКИ, состояние `9` сохраняется до следующего прохода.
        if world.take_ground_weapon() {
            self.last_act = Some(CivilianAct::TakeWeapon);
            self.state = CivilianState::Ammo;
            return true;
        }
        self.state = CivilianState::GoToInterest;
        true
    }

    /// `case 10` -- inline in `sub_59A760`: the cooldown a reload leaves behind.
    ///
    /// ```asm
    /// 0x0059a85b  movss  xmm0, dword ptr [0x70d960]   ; the game clock
    /// 0x0059a862  comiss xmm0, dword ptr [esi + 0x18] ; the node's +24
    /// 0x0059a866  jbe    <epilogue>                   ; not yet -- end the tick
    ///             mov    dword ptr [esi + 8], 9       ; expired -- back to 9, same tick
    /// ```
    ///
    /// ⚠️ **This port does not wait, and that is a divergence, not a reading.** `+24` is written
    /// only from `(*(vtbl + 24))(bodyData->+16, 8)`, an accessor whose meaning is UNRESOLVED (see
    /// the type doc); with no value for it there is no honest deadline to compare a clock against,
    /// so the gate is left permanently open and the wait costs the single tick the transition
    /// itself costs. That is the engine's own FLOOR -- `sub_599EA0` ends its tick before this
    /// state is ever entered -- and never more. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    pub(super) fn tick_reload_wait(&mut self) -> bool {
        self.state = CivilianState::Ammo;
        true
    }

    /// One frame -- `sub_59A760`.
    ///
    /// `action_busy` is the engine's `+64` (its own activity slot): non-zero and the switch is not
    /// entered at all, `*a2 = 0`, `0.0`. `in_combat` is the `sub_5C3800` gate, which this class
    /// asks in exactly the same place the two combat leaves do -- and with the same UNRESOLVED
    /// polarity (54 callers, `*(dword_7112EC + 16) == 0`, no runtime capture). The port commits to
    /// one reading everywhere rather than letting two classes disagree.
    pub fn tick(
        &mut self,
        world: &mut dyn CivilianWorld,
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
                CivilianState::Root => self.tick_root(world),
                CivilianState::Done => {
                    // Inline in the dispatcher: `*a2 = 1`, `+12 = +16`, `+8 = 0`, fraction `1.0`.
                    self.state = CivilianState::Root;
                    spent = true;
                    break;
                }
                CivilianState::Wait => self.tick_wait(),
                CivilianState::GoToPoint => self.tick_go_to_point(world),
                CivilianState::Flee => self.tick_flee(world),
                CivilianState::Arrived => self.tick_arrived(world),
                CivilianState::Engage => self.tick_engage(world),
                // `sub_599CB0` says something and returns to `0`. The utterance is not ported (see
                // the type doc); the transition is the whole of the rest of it.
                CivilianState::Comment => {
                    self.state = CivilianState::Root;
                    true
                }
                CivilianState::GoToInterest => self.tick_go_to_interest(world),
                CivilianState::Ammo => self.tick_ammo(world),
                CivilianState::ReloadCooldown => self.tick_reload_wait(),
                // The engine's `default` arm spins here forever. See [`CivilianState`].
                CivilianState::Finished => break,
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

/// Who shot this civilian, in the terms [`CivilianNode::on_hit`] stores.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CivilianAttacker {
    /// `sub_516670(attacker)` -- the faction byte, or-ed into the node's `+56`.
    pub faction: u32,
    /// `my position - his position`.
    pub away: [f32; 3],
    /// `sub_597BA0(this)` evaluated at the moment of the hit -- see
    /// [`CivilianWorld::weapon_nearby`].
    pub weapon_nearby: bool,
}
