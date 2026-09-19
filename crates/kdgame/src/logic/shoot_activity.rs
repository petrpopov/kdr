//! M13 (P1-16): `ShootActivity` -- the shot spread over FRAMES, which is what makes a body visibly
//! shoot.
//!
//! The symptom this module exists for is the user's own, from the 2026-08-09 run: *"хакера на
//! каком-то ходу застрелили, но непонятно кто, потому что анимации стрельбы нету"*. The animation
//! was never lost -- nothing ever asked for it. The port resolved a whole trigger pull inside one
//! call of `level::scene::GameScene::fire_between`, in one frame, so there was no object left alive
//! across frames to drive a body's clips or to hold a bullet in the air.
//!
//! The original does the opposite. `sub_5AE2E0` is a FACTORY: it builds a `ShootManager` and a
//! `ShootActivity` (constructor `sub_5BBA80`, vtable `0x697ED4`) and hands the activity to the body.
//! From then on the activity is ticked every frame (`sub_5BBE30`, slot 1) and answers, itself,
//! whether it is still playing -- the contract [`super::activity::Activity`] already carries.
//!
//! # The machine -- `sub_5BC260`, the pedestrian visitor (vtable `0x697EF0` slot 1)
//!
//! Five live states, dispatched off a byte table. PROVED BY DISASSEMBLER at `0x5BC287..0x5BC2AF`:
//!
//! ```text
//! 0x5bc289  movss xmm0, [esi+0x58]     ; the deadline
//! 0x5bc28e  comiss xmm0, [0x70d960]    ; ...against the global clock
//! 0x5bc295  ja 0x5bc45d                ; deadline > clock -> do nothing this frame
//! 0x5bc29b  mov eax, [esi+0x6c]        ; the state
//! 0x5bc29e  dec eax
//! 0x5bc29f  cmp eax, 0xc
//! 0x5bc2a2  ja 0x5bc45d                ; outside 1..13 -> out
//! 0x5bc2a8  movzx eax, [eax+0x5bc488]  ; index table: 00 01 05 05 02 05 05 05 05 05 05 03 04
//! 0x5bc2af  jmp [eax*4+0x5bc470]
//! ```
//!
//! ⚠️ The `comiss deadline, clock; ja` order means **"act when the deadline has passed"**, not the
//! mirrored reading. It was checked on the bytes rather than assumed, because the same instruction
//! pair appears both ways round elsewhere in this image.
//!
//! ```text
//! 5  -> not turned onto the target yet? keep turning. Turned -> state 12 (NO deadline written)
//! 12 -> play anim 12, deadline = its end, state 13
//! 13 -> queue empty (or interrupted)? play anim 1, walk back to the firing cell, state 1
//!       else fire ONE bullet, play anim 13, deadline = its end, state STAYS 13
//! 1  -> back on the remembered cell (within 0.2)? play anim 2, deadline = its end, state 2
//! 2  -> terminal
//! ```
//!
//! # The deadline is an ABSOLUTE TIME the ANIMATION hands back
//!
//! ⚠️ **Hex-Rays lied here, and this is the third time it has lied to this project.** Its prototype
//! reads `void sub_5BC260(int a1, double a2, int **a3)` and it writes `*(float *)(a1 + 88) = a2`.
//! There is no `a2`. At `0x5BC45A` the instruction is `d95e58  fstp dword ptr [esi+0x58]` -- the
//! deadline is popped off the **FPU stack**, i.e. it is the RETURN VALUE of the call just made, and
//! every exit is `ret 4` (one stack argument, the `EntityRef`).
//!
//! That call is always `call [edx+0x18]`, slot 6 of the graphics handle -- `GraphHuman::sub_545F00`
//! -> `GraphEntity::sub_545CF0` -> `RealEntity` slot 4 (`sub_449280` -> `sub_448B40`). `sub_448B40`
//! returns its own `a3` -- the clock it was handed -- whenever the action does not actually change,
//! and the clip's end otherwise. A value that is compared against absolute clock and that equals the
//! clock when nothing plays is an **absolute end time**, not a duration.
//!
//! # Damage is NOT applied at the shot
//!
//! `sub_5BA800` (fire one) traces, rolls, fills a 92-byte record, asks `EffectPlayer` slot 3 for the
//! bullet's TIME OF ARRIVAL and pushes the record onto the manager's list. `sub_5BA6B0`, pumped from
//! the activity's tick every frame, walks that list and only calls `sub_5BA080` (the damage) for a
//! record whose arrival time the clock has passed. **The outcome is fixed when the trigger is
//! pulled; only its application is delayed.** [`ShootManager::pump`] is that walk.
//!
//! # The shot at a POINT -- `sub_5B71F0`, and what it turns out to be
//!
//! P1-18. The engine has one shot factory (`sub_5AE2E0`) and four callers; what tells them apart is
//! the TARGET DESCRIPTOR and the mask, not any code of their own. `sub_5B7360` and `sub_5B71F0` are
//! the same 400 bytes twice over -- the same refusals (`"bad entity"`, `"bad vehicle"`,
//! `"no weapon or ammo"`, `"not safe shoot"`), the same `sub_52E700` accuracy, the same tail.
//! **Their whole difference is one `push`:**
//!
//! ```text
//! 0x5b748d  53          push ebx     ; sub_5B7360: EBX = [ebp+0xC], the TARGET's entity id
//! 0x5b748e  call 0x5ad550
//! 0x5b7499  push 0x17087
//!
//! 0x5b72f0  56          push esi     ; sub_5B71F0: ESI = [ebp+8],  the SHOOTER's OWN entity id
//! 0x5b72f1  call 0x5ad550
//! 0x5b72fc  push 0x10085
//! ```
//!
//! ⚠️ **So "shoot at a point" does not aim at the point.** `esi` is loaded once, at
//! `0x5B7217 mov esi, [ebp + 8]`, and is the very value the function resolves the shooter from
//! (`sub_515C40`) and checks the line of fire for (`sub_5B5D60`). The float triple the caller hands
//! in (`[ebp+0xC]`) reaches exactly two calls -- `sub_5283B0` (can the shooter reach it?) and
//! `sub_5B5D60(shooter, nullptr, point)` (is the line of fire safe?) -- and is stored nowhere. The
//! descriptor `sub_5AD550` builds names the shooter, kind `3`, and that is the descriptor the whole
//! `ShootManager` is built on.
//!
//! Two independent confirmations that this is a reading and not a mis-trace of a register:
//!
//! * the mask. `0x10085` lacks bits `0x2000` and `0x4000`, the two that make `sub_5AE2E0` build the
//!   target-side objects out of the descriptor (`sub_5B9460`, `sub_5BAE00`). A shot at an entity
//!   (`0x17087`) and the player's own (`0x1F083`) both set them. There is no target side here to
//!   build.
//! * the only caller. `sub_59B200` is `RepairBotNode::thinkAttack` -- named by its own log lines,
//!   `"|RBOT|thinkAttack:  будем стрелять"` at `0x695AC4` and `"|RBOT|thinkAttack:  выстрел
//!   пошел!!!"` at `0x695AE8` -- and the point it passes is its OWN position plus `(1, 1, 1)`.
//!
//! ⇒ **the repair bot does not repair anything, and does not shoot at anything either.** It runs a
//! whole trigger pull whose target descriptor is itself: it turns onto a degenerate heading (so, not
//! at all), raises the weapon, plays `Shoot Recoil` once per round of the burst, spends the rounds,
//! and puts records in the air that name no target entity. What a player sees is a robot standing
//! over a machine firing its `hcyber` into its own feet -- which is exactly what "repairing" looks
//! like in this game, and it is why nothing in the port's damage chain was ever going to produce it.
//!
//! [`ShootTarget`] is that difference, and it is the only thing about a point shot this module
//! treats differently: the machine, the animations, the deadlines and the counter are shared.
//!
//! # What this module is NOT
//!
//! It computes no damage and no accuracy -- [`super::attack::resolve_pull`] still owns all of that,
//! and the scene calls it once per bullet at the moment [`ShootOrder::FireOne`] comes out. This is
//! the ORDER things happen in and the frames they happen on.

use super::activity::{Activity, Kind};
use super::attack::BulletResolved;
use crate::model::species::Action;

/// The anim code -> `species/*.txt` ROW map, `sub_545CF0` (`GraphEntity` slot 6).
///
/// **PROVED BY DISASSEMBLER, not by the decompiler.** `0x545D0E..0x545D17` is
/// `cmp eax, 0xf; ja default; jmp [eax*4 + 0x545eb8]`, and each arm pushes a one-bit MASK to
/// `RealEntity` slot 4 (`call dword ptr [eax + 0x10]`). The bit number of that mask is the row index
/// into [`Action::ALL`] -- the same `_BitScanForward` indexing `crate::model::species::WeaponClass`
/// already documents for the columns:
///
/// | code | arm | mask | bit | row |
/// |---|---|---|---|---|
/// | 0 | `0x545E20` | `0x400` | 10 | `Use` |
/// | 1 | `0x545D39` | `0x8` | 3 | `Walk` |
/// | 2 | `0x545D54` | `0x2` | 1 | `Stay` |
/// | 3 | `0x545D6F` | `0x80` | 7 | `Death` |
/// | 4 | `0x545D8D` | `0x4` | 2 | `Hurt` |
/// | 5 | `0x545D1E` | `0x10` | 4 | `Turn` |
/// | 6 | `0x545DC6` | `0x8000` | 15 | -- (no such row; see below) |
/// | 7 | `0x545DA8` | `0x200` | 9 | `Fall` |
/// | 8 | `0x545DE4` | `0x1000` | 12 | `Reload` |
/// | 9 | `0x545E02` | `0x10000` | 16 | -- (no such row) |
/// | 10, 11 | `0x545EB0` | -- | -- | `fldz`: nothing plays, `0.0` returned |
/// | **12** | `0x545E3E` | `0x20` | 5 | **`Shoot`** |
/// | **13** | `0x545E59` | `0x40` | 6 | **`ShootRecoil`** |
/// | 14 | `0x545E74` | `0x2000` | 13 | `AimShoot` |
/// | 15 | `0x545E8F` | `0x4000` | 14 | `AimShootRecoil` |
///
/// Codes `6` and `9` name bits past the fifteen rows this port's [`Action`] has, and `10`/`11` fall
/// into the `fldz` default. All four answer `None` rather than being guessed at.
///
/// This map is what makes the whole module visible on screen: it is the single place where a state
/// number out of `sub_5BC260` becomes a clip pool of the shipped `species/*.txt`.
#[must_use]
pub const fn anim_action(code: u32) -> Option<Action> {
    match code {
        0 => Some(Action::Use),
        1 => Some(Action::Walk),
        2 => Some(Action::Stay),
        3 => Some(Action::Death),
        4 => Some(Action::Hurt),
        5 => Some(Action::Turn),
        7 => Some(Action::Fall),
        8 => Some(Action::Reload),
        12 => Some(Action::Shoot),
        13 => Some(Action::ShootRecoil),
        14 => Some(Action::AimShoot),
        15 => Some(Action::AimShootRecoil),
        // 6 and 9 are masks 0x8000/0x10000 -- rows this port's `Action` does not have; 10 and 11
        // are the `fldz` default. Reported as "nothing to play" rather than invented.
        _ => None,
    }
}

/// ⭐ `R4d`: движение №3 — строка `Death`. `[ДИЗ 0x5823B0..0x5823B9]` стратегия гибели человека
/// (`sub_582180`) последним делом перед ответом `1` играет именно его: `push 3` в тот же
/// переводчик кодов, чью таблицу разбирает [`anim_action`]. Зовёт
/// `crate::level::scene::GameScene::lay_corpse`.
pub const ANIM_DEATH: u32 = 3;
/// `push 0xc` at `0x5BC330` -- "raise the weapon", the row `Shoot` of the species matrix.
pub const ANIM_READY: u32 = 12;
/// `push 0xd` at `0x5BC40D` -- **the shot itself**, one pass per bullet, the row `Shoot Recoil`.
pub const ANIM_FIRE: u32 = 13;
/// `push 1` at `0x5BC394` -- the walk back onto the firing cell (row `Walk`). ⚠️ Its returned end
/// time is thrown away (`ddd8 fstp st(0)` right after the call), so this one does NOT move the
/// deadline.
pub const ANIM_RETURN: u32 = 1;
/// `push 2` at `0x5BC44F` -- the pose the shot ends on (row `Stay`).
pub const ANIM_SETTLE: u32 = 2;

/// How close to the remembered firing cell counts as "back where I shot from".
///
/// **Bytes, not the decompiler:** `0x5BC41A` is
/// `c70424cdcc4c3e  mov dword ptr [esp], 0x3e4ccccd` = `0.2f`, the third argument of
/// `sub_546BE0(sub_546990(entity), this+4, 0.2f)`. `sub_546BE0` itself compares SQUARED planar
/// distance against the square of this, so it is a radius in world units and the height is ignored.
pub const RETURN_TOLERANCE: f32 = 0.2;

/// `sub_5B7360`'s mask: shoot at an ENTITY, the path every combat AI class takes.
///
/// PROVED BY DISASSEMBLER: `0x5b7499  6887700100  push 0x17087`, the third argument of
/// `sub_5AE2E0`, pushed right after the descriptor `sub_5AD550` built from `ebx` -- the TARGET's
/// entity id.
pub const MASK_SHOOT_ENTITY: u32 = 0x1_7087;

/// `sub_5B71F0`'s mask: shoot at a POINT -- see the module doc for what that turns out to mean.
///
/// PROVED BY DISASSEMBLER: `0x5b72fc  6885000100  push 0x10085`.
///
/// It differs from [`MASK_SHOOT_ENTITY`] in exactly four bits, and two of them are the load-bearing
/// ones: `0x2000` builds `sub_5B9460(descriptor, 0)` into `mgr+80` and `0x4000` builds
/// `sub_5BAE00(descriptor)` into `mgr+88` -- both read the descriptor as a TARGET, and a point shot
/// sets neither. The other two are minor: `0x1000` picks the manager's flag word `59` over `25`,
/// and `0x2` adds a `sub_5C0B00` decorator (`UpdateVisMapDrv`, named by its own constructor) that a
/// point shot does without.
pub const MASK_SHOOT_POINT: u32 = 0x1_0085;

/// What a pull is aimed at -- `sub_5AE2E0`'s fourth argument, the target descriptor.
///
/// The two variants are the two `push`es quoted in the module doc, and nothing else in the engine
/// distinguishes a shot at a body from a shot at a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShootTarget {
    /// `sub_5B7360` + [`MASK_SHOOT_ENTITY`]: `sub_5AD550(descriptor, targetEntityId)`. A placement
    /// index in this port.
    Body(usize),
    /// `sub_5B71F0` + [`MASK_SHOOT_POINT`]: `sub_5AD550(descriptor, MY OWN entityId)`.
    ///
    /// The point carried here is the one the two gates were run against (`sub_5283B0`,
    /// `sub_5B5D60`) and is kept for the log and for the muzzle line only. **It is not an aim
    /// point**: the descriptor names the shooter, so state `5` turns onto itself (a degenerate
    /// `atan2`, i.e. no turn at all) and the bullets name no target entity.
    Point([f32; 3]),
}

impl ShootTarget {
    /// The body this pull can damage, or `None` for a point shot -- `*(descriptor + 28)` being the
    /// shooter's own `EntityRef` rather than somebody else's.
    #[must_use]
    pub const fn body(self) -> Option<usize> {
        match self {
            Self::Body(index) => Some(index),
            Self::Point(_) => None,
        }
    }

    /// Which mask `sub_5AE2E0` was handed for this kind of pull.
    #[must_use]
    pub const fn mask(self) -> u32 {
        match self {
            Self::Body(_) => MASK_SHOOT_ENTITY,
            Self::Point(_) => MASK_SHOOT_POINT,
        }
    }
}

/// The state field, `activity+0x84` -- the values `0x5BC488`'s byte table selects on.
///
/// The numbers are the original's own and are kept as the discriminants, because the whole dispatch
/// is `state - 1` indexed into that table and any renumbering would silently be a different machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ShootState {
    /// `1` -- walking back onto the cell the shot was fired from (`0x5BC413`).
    Returning = 1,
    /// `2` -- terminal (`0x5BC474`). The tick reports "not playing" once nothing is in the air.
    Done = 2,
    /// `5` -- turning onto the target (`0x5BC2B6`). The constructor starts here.
    Aiming = 5,
    /// `12` -- the weapon comes up (`0x5BC321`).
    Ready = 12,
    /// `13` -- firing, one bullet per pass (`0x5BC340`).
    Firing = 13,
}

/// One bullet in the air -- the 92-byte record `sub_5BA230` pushes onto the manager's list.
///
/// Only the fields this port has a use for are kept: the outcome (already rolled, `rec+80` and the
/// damage block), who it is aimed at, and `rec+76`, the arrival time `sub_5BA6B0` compares against
/// the clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingHit {
    /// `rec+76`: the ABSOLUTE clock reading at which this bullet lands. `sub_5BA6B0`'s test is
    /// `if (clock <= arrive_at) it is still flying`, so a bullet whose arrival equals the clock of
    /// the frame it was fired on lands on the NEXT frame, never the same one.
    pub arrive_at: f32,
    /// The body this bullet was resolved against, by the scene's own entity number.
    ///
    /// **`None` for a point shot** (`sub_5B71F0`), and that is the record's own shape rather than a
    /// port convenience: the descriptor `sub_5AD550` built names the SHOOTER, so `sub_5BA080`'s
    /// `switch (*(rec + 80))` has no other entity to hand its outcome to. Which of the six codes
    /// such a record carries is UNRESOLVED -- see `oracle/KNOWN_DIVERGENCES.md` -- so this port
    /// lands the bullet and applies nothing, rather than inventing an outcome.
    pub target: Option<usize>,
    /// ⭐ KDR-145: точка, куда пуля летит, — мировые координаты прилёта. У выстрела в точку
    /// это сама точка прицела (`sub_5BA230` трассирует до неё), у выстрела по телу — точка
    /// прицела тела на момент спуска. Читает только прилёт без цели
    /// ([`crate::level::scene::GameScene::apply_bullet_arrival`]): у оригинала исход
    /// трассировки «4» (именуемый объект) решается мешем объекта, у порта объект ищется
    /// габаритом вокруг точки прилёта — записанное расхождение (объектные меши в
    /// `WorldTrace` порта не входят).
    pub point: [f32; 3],
    /// What the roll already decided -- fixed at the pull, applied here.
    pub outcome: BulletResolved,
}

/// `ShootManager` (`sub_5B9990`), reduced to the two fields the machine actually reads.
///
/// The bullet COUNTER lives here rather than on the activity, and that is the original's own layout
/// (`mgr+68`, filled by `ShootManagerDetails::Initializer` out of `sub_537FF0(weapon, mode)` --
/// [`super::shot::rounds_per_pull`] in this port). It is what makes **one activity serve a whole
/// burst**: N bullets are N passes of state 13, not N activities.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShootManager {
    /// `mgr+68`. `sub_5BA800` refuses at zero and decrements otherwise; `sub_5BA040` reports
    /// "the queue is spent" by testing it against zero.
    pub bullets_left: i32,
    /// `mgr+76`: somebody outside asked for the burst to stop. `sub_5BA040` zeroes the counter when
    /// it sees this, which is how a shot is cut short without destroying the activity.
    pub interrupted: bool,
    /// `mgr+96`: the doubly linked list of records in flight.
    pub in_flight: Vec<PendingHit>,
    /// ⭐ P7 (KDR-147) ≙ счётчик записей, который `sub_5BA230` увеличивает на каждой пуле и чей
    /// тест `== 1` (`[ДИЗ 0x5BA342 cmp [edi+0x38], 1]`) разводит ветви ПЕРВОЙ и последующих пуль
    /// очереди. «Устойчивый» — в отличие от `in_flight.is_empty()`, которым порт ошибочно мерил
    /// «первую»: насос (`pump`) удаляет прилетевшие записи, и после прилёта первой пули очередь
    /// снова выглядела пустой — следующая пуля заново проходила first-ветку подбора отклонения
    /// (KDR-28), повторяя случайный подбор направления и расход RNG. Клиренс — при завершении
    /// очереди ([`ShootActivity::step`]'s `Firing` → `Returning`), плюс свежий менеджер каждой
    /// новой очереди начинается с нуля по построению.
    pub bullets_fired: u32,
}

impl ShootManager {
    /// `sub_5BA040`: is the burst over? Also applies the interrupt, exactly where the original does.
    fn queue_spent(&mut self) -> bool {
        if self.interrupted {
            self.bullets_left = 0;
        }
        self.bullets_left <= 0
    }

    /// `sub_5BA800`'s opening `cmp dword ptr [edi+0x44], 0` and its `dec`: take one bullet off the
    /// counter, or answer `false` when there is none.
    fn take_bullet(&mut self) -> bool {
        if self.bullets_left <= 0 {
            return false;
        }
        self.bullets_left -= 1;
        true
    }

    /// ⭐ P7 (KDR-147): `sub_5BA230`'s own counter increment — the ordinal of the bullet being
    /// recorded, `1` for the first of the queue. This is the test `[ДИЗ 0x5BA342]` makes against
    /// `1` to split the first-bullet branch off, and it counts RECORDS, not records still in the
    /// air: a burst whose first bullet has already landed keeps counting up instead of starting
    /// over.
    pub fn take_bullet_ordinal(&mut self) -> u32 {
        self.bullets_fired += 1;
        self.bullets_fired
    }

    /// `sub_5BA6B0`: walk the in-flight list, hand back everything the clock has caught up with, and
    /// report whether anything is still flying.
    ///
    /// The comparison is the original's, `clock <= arrive_at` means STILL FLYING, so the boundary
    /// belongs to the bullet and not to the damage -- a record whose arrival is exactly now waits one
    /// more frame. Arrivals come out in list order.
    fn pump(&mut self, clock: f32, arrivals: &mut Vec<PendingHit>) -> bool {
        let mut index = 0;
        while index < self.in_flight.len() {
            if clock <= self.in_flight[index].arrive_at {
                index += 1;
                continue;
            }
            arrivals.push(self.in_flight.remove(index));
        }
        !self.in_flight.is_empty()
    }
}

/// What the tick read out of the world this frame.
///
/// The original's visitor asks the entity these three questions directly; this port has no entity
/// object, so the scene answers them just before ticking. Keeping them in a struct rather than as
/// tick arguments is what lets [`Activity::tick`] stay the engine's own one-method contract.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ShootFrame {
    /// `dword_70D960` -- monotone game seconds. This port's `GameScene::clock_seconds`.
    pub clock: f32,
    /// Seconds since the previous tick, for the turn in state `5`.
    pub dt: f32,
    /// The heading the body must be on to shoot, or `None` when none can be derived (the two bodies
    /// standing on one spot). `None` is treated as "already turned", so a degenerate pair cannot
    /// deadlock the machine.
    pub heading_to_target: Option<f32>,
    /// `sub_547630` -> `RealEntity` slot 23 (`sub_446EC0`): is the body ALREADY turned far enough
    /// onto the target?
    ///
    /// ✅ **The threshold is no longer UNRESOLVED, and it was never a field.** `0x6849E0` = π/60 =
    /// **3 degrees**, a `double` literal in `.rdata` that Hex-Rays dropped from the `cos` call — the
    /// missing operand is what the project had been reading as "a field with no writer". Answered by
    /// [`super::activity::is_shot_aligned`]. This used to be answered with the AI's own SIX-degree
    /// gate, and with a difference of angles instead of a dot product, which imported a wraparound
    /// quirk the engine does not have here.
    pub turned_onto_target: bool,
    /// `sub_546BE0(current, remembered_cell, 0.2f)`: is the body back on the cell it fired from?
    pub at_home: bool,
}

/// One thing the tick decided the world must do this frame -- the calls `sub_5BC260` makes through
/// the entity, turned into values so this module needs no scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShootOrder {
    /// State `5`'s `sub_547870(entity, atan2(...))`: keep swinging the body onto `facing`.
    Turn { facing: f32 },
    /// Slot 6 with this anim code. `sets_deadline` is `false` for exactly one call --
    /// [`ANIM_RETURN`], whose result the original throws away with `fstp st(0)`.
    Play { code: u32, sets_deadline: bool },
    /// State `13`: `sub_5BA800` -- resolve ONE bullet and put it in the air. The counter has already
    /// been decremented when this comes out, exactly as `sub_5BA800`'s own `dec` does it before the
    /// trace.
    FireOne,
    /// State `13`'s spent branch: `sub_5475E0(entity, remembered_cell)` -- head back to the cell the
    /// shot was fired from.
    GoHome,
}

/// The activity itself: `sub_5BBA80`'s object, with the fields the machine reads.
///
/// Field names carry the original's offsets in their docs; the layout is this port's.
#[derive(Debug, Clone)]
pub struct ShootActivity {
    /// `+120/124`: the `EntityRef` to the shooter. A entity number here.
    pub shooter: usize,
    /// `sub_5AE2E0`'s fourth argument -- the target descriptor, in the only shape that matters
    /// here: a body ([`ShootTarget::Body`], `sub_5B7360`) or a point ([`ShootTarget::Point`],
    /// `sub_5B71F0`).
    pub target: ShootTarget,
    /// `+132`: the state. The constructor sets `5`.
    state: ShootState,
    /// `+112`: the deadline, in the clock's own absolute seconds. **The constructor sets `0`**, so
    /// the very first tick acts immediately.
    deadline: f32,
    /// `+108`: bit `1` set on entering state 13, bit `2` on giving up the burst, bit `4` the first
    /// time a bullet actually leaves the barrel. Only bit `4` is read by anything else -- the base
    /// activity points the camera at the shot only when it is set.
    flags: u32,
    /// `+128`: the manager, counter and in-flight list both.
    pub manager: ShootManager,
    frame: ShootFrame,
    orders: Vec<ShootOrder>,
    arrivals: Vec<PendingHit>,
}

/// `+108` bit `1`: state 13 has been entered at least once.
pub const FLAG_ENTERED_FIRING: u32 = 1;
/// `+108` bit `2`: the burst is over and the body is heading home.
pub const FLAG_GAVE_UP: u32 = 2;
/// `+108` bit `4`: at least one bullet actually left the barrel. The base activity (`sub_5BBDF0`)
/// only touches the camera focus when this is set.
pub const FLAG_FIRED: u32 = 4;

impl ShootActivity {
    /// `sub_5BBA80`: a fresh activity, in state `5` with a zero deadline and `rounds` bullets loaded
    /// into the manager.
    ///
    /// `rounds` is `sub_537FF0(weapon, mode)`'s answer -- [`super::shot::rounds_per_pull`] here --
    /// and it is the ONLY thing that decides how many bullets the burst sends.
    #[must_use]
    pub fn new(shooter: usize, target: usize, rounds: i32) -> Self {
        Self::at(shooter, ShootTarget::Body(target), rounds)
    }

    /// `sub_5B71F0` -> `sub_5AE2E0(shooter, accuracy, 0x10085, descriptor)`: the same activity,
    /// aimed at a point.
    ///
    /// Identical to [`Self::new`] in every field, because the constructor `sub_5BBA80` is the same
    /// call in both paths and reads the descriptor only for `+96..104` (the "target minus shooter"
    /// vector, which for this path is the zero vector) and for the camera focus.
    #[must_use]
    pub fn new_at_point(shooter: usize, point: [f32; 3], rounds: i32) -> Self {
        Self::at(shooter, ShootTarget::Point(point), rounds)
    }

    /// `sub_5BBA80` proper -- the one constructor both paths share.
    #[must_use]
    pub fn at(shooter: usize, target: ShootTarget, rounds: i32) -> Self {
        Self {
            shooter,
            target,
            state: ShootState::Aiming,
            // `+112 = 0`: the first tick is never gated.
            deadline: 0.0,
            flags: 0,
            manager: ShootManager {
                bullets_left: rounds.max(0),
                interrupted: false,
                in_flight: Vec::new(),
                bullets_fired: 0,
            },
            frame: ShootFrame::default(),
            orders: Vec::new(),
            arrivals: Vec::new(),
        }
    }

    /// What the world looks like this frame. The scene calls this immediately before [`Activity::tick`].
    pub fn set_frame(&mut self, frame: ShootFrame) {
        self.frame = frame;
    }

    /// `fstp dword ptr [esi+0x58]` at `0x5BC45A`: the animation just requested ends at `clock`.
    ///
    /// Called by the scene after it has handed a [`ShootOrder::Play`] with `sets_deadline` to the
    /// renderer, because the end time is the ANIMATION's answer and only the renderer knows the clip.
    pub fn set_deadline(&mut self, clock: f32) {
        self.deadline = clock;
    }

    /// `sub_5BA230`'s tail: the resolved record joins the in-flight list.
    pub fn push_bullet(&mut self, hit: PendingHit) {
        self.flags |= FLAG_FIRED;
        self.manager.in_flight.push(hit);
    }

    /// Everything the last tick decided, in the order the original makes the calls.
    pub fn take_orders(&mut self) -> Vec<ShootOrder> {
        core::mem::take(&mut self.orders)
    }

    /// Every bullet the last tick's [`ShootManager::pump`] landed.
    pub fn take_arrivals(&mut self) -> Vec<PendingHit> {
        core::mem::take(&mut self.arrivals)
    }

    /// `sub_5AEB10(activity, 1, 0)`'s effect: stop the burst at the next pass of state 13.
    pub fn interrupt(&mut self) {
        self.manager.interrupted = true;
    }

    #[must_use]
    pub const fn state(&self) -> ShootState {
        self.state
    }

    #[must_use]
    pub const fn deadline(&self) -> f32 {
        self.deadline
    }

    #[must_use]
    pub const fn flags(&self) -> u32 {
        self.flags
    }

    /// `+108 & 4`: has anything actually been fired? The camera focus hangs off this.
    #[must_use]
    pub const fn has_fired(&self) -> bool {
        self.flags & FLAG_FIRED != 0
    }

    /// `sub_5BC260`'s switch, with the deadline gate in front of it.
    fn step(&mut self) {
        if self.deadline > self.frame.clock {
            // `comiss deadline, clock; ja out` -- the animation is still running.
            return;
        }
        match self.state {
            ShootState::Aiming => {
                // The original keeps calling `sub_547870` (and re-writing the deadline from its
                // result) until slot 23 answers "turned". The transition itself writes NO deadline,
                // so the frame the body finishes turning is the frame the weapon starts coming up.
                if self.frame.turned_onto_target || self.frame.heading_to_target.is_none() {
                    self.state = ShootState::Ready;
                } else if let Some(facing) = self.frame.heading_to_target {
                    self.orders.push(ShootOrder::Turn { facing });
                }
            }
            ShootState::Ready => {
                self.orders.push(ShootOrder::Play {
                    code: ANIM_READY,
                    sets_deadline: true,
                });
                self.state = ShootState::Firing;
            }
            ShootState::Firing => {
                self.flags |= FLAG_ENTERED_FIRING;
                if self.manager.queue_spent() {
                    self.state = ShootState::Returning;
                    // ⭐ P7 (KDR-147): клиренс счётчика записей при завершении очереди — новая
                    // очередь начинается с чистым `[edi+0x38]` (и так происходит по построению:
                    // `sub_5AE2E0` строит свежий менеджер на каждое нажатие).
                    self.manager.bullets_fired = 0;
                    // ⚠️ `sets_deadline: false` -- `0x5BC394`'s `fstp st(0)` discards this one's
                    // answer, which is why state 1 gets to test the distance on the very next frame
                    // instead of waiting out a walk clip.
                    self.orders.push(ShootOrder::Play {
                        code: ANIM_RETURN,
                        sets_deadline: false,
                    });
                    self.orders.push(ShootOrder::GoHome);
                    self.flags |= FLAG_GAVE_UP;
                } else if self.manager.take_bullet() {
                    self.orders.push(ShootOrder::FireOne);
                    self.orders.push(ShootOrder::Play {
                        code: ANIM_FIRE,
                        sets_deadline: true,
                    });
                    // The state deliberately STAYS `Firing`: the next bullet is the next pass.
                }
            }
            ShootState::Returning => {
                if self.frame.at_home {
                    self.orders.push(ShootOrder::Play {
                        code: ANIM_SETTLE,
                        sets_deadline: true,
                    });
                    self.state = ShootState::Done;
                }
            }
            ShootState::Done => {}
        }
    }
}

impl Activity for ShootActivity {
    /// `sub_5BBE30`, slot 1 of vtable `0x697ED4`: the visitor's machine, then the bullet pump, then
    /// the answer.
    ///
    /// The tail is the original's, verbatim in shape:
    ///
    /// ```text
    /// busy = sub_5BA6B0(manager, ...)             // anything still in the air?
    ///        || (shooter && state != 2)
    /// ```
    ///
    /// ⚠️ **The pump runs even after the machine has reached `Done`.** A burst whose last bullet is
    /// still flying keeps the activity alive, and that is the only reason the damage of the last
    /// round of a burst is ever applied.
    fn tick(&mut self) -> bool {
        self.step();
        let mut arrivals = core::mem::take(&mut self.arrivals);
        let flying = self.manager.pump(self.frame.clock, &mut arrivals);
        self.arrivals = arrivals;
        flying || self.state != ShootState::Done
    }

    fn kind(&self) -> Kind {
        Kind::Shoot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::damage::HitZone;

    fn frame(clock: f32) -> ShootFrame {
        ShootFrame {
            clock,
            dt: 1.0 / 30.0,
            heading_to_target: Some(1.0),
            turned_onto_target: true,
            at_home: true,
        }
    }

    fn bullet() -> BulletResolved {
        BulletResolved {
            roll: Some(0.5),
            accuracy_percent: 100,
            distance: 1.0,
            hit: true,
            zone: Some(HitZone::Body),
            damage: None,
            reaction: None,
        }
    }

    /// One tick with the given frame, returning what it ordered.
    fn tick_with(activity: &mut ShootActivity, frame: ShootFrame) -> (bool, Vec<ShootOrder>) {
        activity.set_frame(frame);
        let busy = activity.tick();
        (busy, activity.take_orders())
    }

    #[test]
    fn shoot_anim_codes_are_the_disassembled_table() {
        // The two the machine actually plays.
        assert_eq!(anim_action(12), Some(Action::Shoot));
        assert_eq!(anim_action(13), Some(Action::ShootRecoil));
        // ...and the two that close the activity out.
        assert_eq!(anim_action(1), Some(Action::Walk));
        assert_eq!(anim_action(2), Some(Action::Stay));
        // The vehicle visitor's pair (`sub_5BBFA0` picks 14/15 instead of 12/13).
        assert_eq!(anim_action(14), Some(Action::AimShoot));
        assert_eq!(anim_action(15), Some(Action::AimShootRecoil));
        // The rest of the shipped table, so a mistyped arm dies here.
        assert_eq!(anim_action(0), Some(Action::Use));
        assert_eq!(anim_action(3), Some(Action::Death));
        assert_eq!(anim_action(4), Some(Action::Hurt));
        assert_eq!(anim_action(5), Some(Action::Turn));
        assert_eq!(anim_action(7), Some(Action::Fall));
        assert_eq!(anim_action(8), Some(Action::Reload));
        // Masks past the fifteen rows, and the `fldz` default -- named, not guessed.
        assert_eq!(anim_action(6), None);
        assert_eq!(anim_action(9), None);
        assert_eq!(anim_action(10), None);
        assert_eq!(anim_action(11), None);
        assert_eq!(anim_action(16), None);
    }

    #[test]
    fn shoot_the_constructor_starts_aiming_with_a_zero_deadline() {
        let activity = ShootActivity::new(3, 7, 5);
        assert_eq!(activity.state(), ShootState::Aiming);
        assert_eq!(activity.deadline(), 0.0);
        assert_eq!(activity.manager.bullets_left, 5);
        assert!(!activity.has_fired());
        // The numbers are the engine's own, so a renumbering is a different machine.
        assert_eq!(ShootState::Returning as i32, 1);
        assert_eq!(ShootState::Done as i32, 2);
        assert_eq!(ShootState::Aiming as i32, 5);
        assert_eq!(ShootState::Ready as i32, 12);
        assert_eq!(ShootState::Firing as i32, 13);
    }

    #[test]
    fn shoot_a_body_that_is_not_turned_keeps_turning_and_does_not_fire() {
        let mut activity = ShootActivity::new(0, 1, 3);
        let mut f = frame(0.0);
        f.turned_onto_target = false;
        let (busy, orders) = tick_with(&mut activity, f);
        assert!(busy);
        assert_eq!(orders, vec![ShootOrder::Turn { facing: 1.0 }]);
        assert_eq!(activity.state(), ShootState::Aiming);
        assert_eq!(activity.manager.bullets_left, 3);
    }

    #[test]
    fn shoot_turning_onto_the_target_costs_no_frame_of_its_own() {
        let mut activity = ShootActivity::new(0, 1, 1);
        // Turned already: the state moves on and NOTHING is ordered, because the transition writes
        // no deadline -- so the next tick is free to raise the weapon.
        let (busy, orders) = tick_with(&mut activity, frame(0.0));
        assert!(busy);
        assert!(orders.is_empty());
        assert_eq!(activity.state(), ShootState::Ready);
    }

    #[test]
    fn shoot_the_deadline_gates_every_state() {
        let mut activity = ShootActivity::new(0, 1, 1);
        tick_with(&mut activity, frame(0.0));
        // Raise the weapon and let the scene report a one-second clip.
        let (_, orders) = tick_with(&mut activity, frame(0.0));
        assert_eq!(
            orders,
            vec![ShootOrder::Play {
                code: ANIM_READY,
                sets_deadline: true
            }]
        );
        activity.set_deadline(1.0);
        assert_eq!(activity.state(), ShootState::Firing);

        // Every frame before the deadline does nothing at all...
        let (busy, orders) = tick_with(&mut activity, frame(0.5));
        assert!(busy);
        assert!(orders.is_empty());
        assert_eq!(activity.manager.bullets_left, 1);
        // ...including the frame the clock EQUALS it, because the test is `deadline > clock`.
        let (_, orders) = tick_with(&mut activity, frame(1.0));
        assert_eq!(
            orders,
            vec![
                ShootOrder::FireOne,
                ShootOrder::Play {
                    code: ANIM_FIRE,
                    sets_deadline: true
                }
            ]
        );
    }

    #[test]
    fn shoot_a_burst_is_one_activity_and_one_pass_of_state_13_per_bullet() {
        let mut activity = ShootActivity::new(0, 1, 3);
        // 5 -> 12
        tick_with(&mut activity, frame(0.0));
        // 12: raise
        tick_with(&mut activity, frame(0.0));
        activity.set_deadline(0.0);

        let mut fired = 0;
        let mut clock = 0.0;
        for _ in 0..3 {
            let (busy, orders) = tick_with(&mut activity, frame(clock));
            assert!(busy);
            assert!(orders.contains(&ShootOrder::FireOne));
            assert_eq!(activity.state(), ShootState::Firing, "state stays 13");
            fired += 1;
            clock += 1.0;
            activity.set_deadline(clock);
        }
        assert_eq!(fired, 3);
        assert_eq!(activity.manager.bullets_left, 0);

        // The fourth pass finds the queue spent: walk home, no deadline written.
        let (_, orders) = tick_with(&mut activity, frame(clock));
        assert_eq!(
            orders,
            vec![
                ShootOrder::Play {
                    code: ANIM_RETURN,
                    sets_deadline: false
                },
                ShootOrder::GoHome
            ]
        );
        assert_eq!(activity.state(), ShootState::Returning);
        assert_eq!(activity.flags() & FLAG_GAVE_UP, FLAG_GAVE_UP);
    }

    #[test]
    fn shoot_ends_by_settling_and_then_reports_finished() {
        let mut activity = ShootActivity::new(0, 1, 0);
        tick_with(&mut activity, frame(0.0)); // 5 -> 12
        tick_with(&mut activity, frame(0.0)); // 12: raise
        activity.set_deadline(0.0);
        tick_with(&mut activity, frame(0.0)); // 13: nothing loaded -> home
        let (busy, orders) = tick_with(&mut activity, frame(0.0)); // 1: already home
        assert_eq!(
            orders,
            vec![ShootOrder::Play {
                code: ANIM_SETTLE,
                sets_deadline: true
            }]
        );
        assert_eq!(activity.state(), ShootState::Done);
        // ...and the SAME frame already reports finished. `sub_5BBE30` computes its answer AFTER
        // the visitor has run (`pump(...) || (shooter && state != 2)`), so the frame that reaches
        // state 2 is the frame the owner deletes the activity on -- the settle clip goes on playing
        // in the renderer without anything left to drive it, which is exactly why its own end time
        // is the last thing the machine ever asks for.
        assert!(
            !busy,
            "reaching state 2 ends the activity in that same frame"
        );
    }

    #[test]
    fn shoot_a_body_not_yet_home_waits_in_state_1() {
        let mut activity = ShootActivity::new(0, 1, 0);
        tick_with(&mut activity, frame(0.0));
        tick_with(&mut activity, frame(0.0));
        activity.set_deadline(0.0);
        tick_with(&mut activity, frame(0.0));
        assert_eq!(activity.state(), ShootState::Returning);

        let mut f = frame(0.1);
        f.at_home = false;
        let (busy, orders) = tick_with(&mut activity, f);
        assert!(busy);
        assert!(orders.is_empty());
        assert_eq!(activity.state(), ShootState::Returning);
    }

    #[test]
    fn shoot_bullets_land_only_once_the_clock_passes_their_arrival() {
        let mut activity = ShootActivity::new(0, 1, 1);
        activity.push_bullet(PendingHit {
            arrive_at: 1.0,
            target: Some(1),
            point: [1.0, 2.0, 3.0],
            outcome: bullet(),
        });
        assert!(activity.has_fired());

        // Before, and exactly AT, the arrival: still flying (`clock <= arrive_at`).
        activity.set_frame(frame(0.5));
        activity.tick();
        assert!(activity.take_arrivals().is_empty());
        activity.set_frame(frame(1.0));
        activity.tick();
        assert!(activity.take_arrivals().is_empty());
        // The first frame past it: it lands.
        activity.set_frame(frame(1.001));
        activity.tick();
        assert_eq!(activity.take_arrivals().len(), 1);
        assert!(activity.manager.in_flight.is_empty());
    }

    #[test]
    fn shoot_keeps_playing_while_a_bullet_is_in_the_air_after_the_machine_is_done() {
        let mut activity = ShootActivity::new(0, 1, 0);
        // Drive it to `Done`.
        for _ in 0..4 {
            activity.set_frame(frame(0.0));
            activity.tick();
            activity.set_deadline(0.0);
        }
        assert_eq!(activity.state(), ShootState::Done);
        // A bullet still in the air keeps it alive -- `sub_5BBE30`'s `pump(...) || state != 2`.
        activity.push_bullet(PendingHit {
            arrive_at: 10.0,
            target: Some(1),
            point: [1.0, 2.0, 3.0],
            outcome: bullet(),
        });
        activity.set_frame(frame(1.0));
        assert!(
            activity.tick(),
            "a bullet in flight holds the activity open"
        );
        // Once it lands, nothing is left and the activity reports finished.
        activity.set_frame(frame(11.0));
        assert!(!activity.tick());
        assert_eq!(activity.take_arrivals().len(), 1);
    }

    #[test]
    fn shoot_an_interrupt_cuts_the_burst_at_the_next_pass() {
        let mut activity = ShootActivity::new(0, 1, 5);
        tick_with(&mut activity, frame(0.0));
        tick_with(&mut activity, frame(0.0));
        activity.set_deadline(0.0);
        // One bullet leaves...
        let (_, orders) = tick_with(&mut activity, frame(0.0));
        assert!(orders.contains(&ShootOrder::FireOne));
        assert_eq!(activity.manager.bullets_left, 4);
        activity.set_deadline(0.0);
        // ...then the burst is cut. `sub_5BA040` zeroes the counter rather than letting it run down.
        activity.interrupt();
        let (_, orders) = tick_with(&mut activity, frame(0.0));
        assert!(!orders.contains(&ShootOrder::FireOne));
        assert_eq!(activity.manager.bullets_left, 0);
        assert_eq!(activity.state(), ShootState::Returning);
    }

    #[test]
    fn shoot_reports_its_own_class() {
        let activity = ShootActivity::new(0, 1, 1);
        assert_eq!(activity.kind(), Kind::Shoot);
        assert_eq!(activity.kind().class_name(), "ShootActivity");
    }

    #[test]
    fn shoot_the_two_masks_are_the_two_pushed_immediates() {
        // `0x5b7499 push 0x17087` and `0x5b72fc push 0x10085`.
        assert_eq!(MASK_SHOOT_ENTITY, 0x1_7087);
        assert_eq!(MASK_SHOOT_POINT, 0x1_0085);
        // The bits that make `sub_5AE2E0` build the TARGET-side objects out of the descriptor are
        // the ones a point shot does not set -- which is the second, independent reason to read
        // `sub_5B71F0` as having no target at all.
        assert_eq!(MASK_SHOOT_ENTITY & 0x2000, 0x2000, "sub_5B9460 -> mgr+80");
        assert_eq!(MASK_SHOOT_ENTITY & 0x4000, 0x4000, "sub_5BAE00 -> mgr+88");
        assert_eq!(MASK_SHOOT_POINT & 0x6000, 0, "a point shot builds neither");
        // ...and the two masks differ in FOUR bits and no others: those two, plus `0x1000` (the
        // manager's flag word `59` instead of `25`) and `0x2` (`sub_5C0B00` -- `UpdateVisMapDrv`,
        // named by its own constructor). Everything else about the two calls is identical.
        assert_eq!(
            MASK_SHOOT_ENTITY ^ MASK_SHOOT_POINT,
            0x2 | 0x1000 | 0x2000 | 0x4000
        );
    }

    #[test]
    fn shoot_at_a_point_names_no_body_and_carries_the_point_mask() {
        let activity = ShootActivity::new_at_point(3, [1.0, 2.0, 3.0], 2);
        assert_eq!(activity.target, ShootTarget::Point([1.0, 2.0, 3.0]));
        assert_eq!(activity.target.body(), None, "nothing to damage");
        assert_eq!(activity.target.mask(), MASK_SHOOT_POINT);
        // The constructor is `sub_5BBA80` either way: state 5, deadline 0, the burst loaded.
        assert_eq!(activity.state(), ShootState::Aiming);
        assert_eq!(activity.deadline(), 0.0);
        assert_eq!(activity.manager.bullets_left, 2);

        let at_body = ShootActivity::new(3, 7, 2);
        assert_eq!(at_body.target, ShootTarget::Body(7));
        assert_eq!(at_body.target.body(), Some(7));
        assert_eq!(at_body.target.mask(), MASK_SHOOT_ENTITY);
    }

    #[test]
    fn shoot_at_a_point_runs_the_same_machine_and_spends_the_same_burst() {
        // The whole point of `ShootTarget`: nothing else about the pull changes. Three rounds, three
        // passes of state 13, then home and settle -- the same script
        // `shoot_a_burst_is_one_activity_and_one_pass_of_state_13_per_bullet` runs at a body.
        let mut activity = ShootActivity::new_at_point(0, [5.0, 5.0, 5.0], 3);
        // ⚠️ `heading_to_target: None` is the FAITHFUL frame for this path, not a stand-in: the
        // descriptor names the shooter, so `atan2` of the shooter minus himself has no answer.
        let mut f = frame(0.0);
        f.heading_to_target = None;
        f.turned_onto_target = false;
        let (_, orders) = tick_with(&mut activity, f);
        assert!(orders.is_empty(), "turning onto yourself orders no turn");
        assert_eq!(activity.state(), ShootState::Ready);

        tick_with(&mut activity, f);
        activity.set_deadline(0.0);
        for _ in 0..3 {
            let (_, orders) = tick_with(&mut activity, f);
            assert!(orders.contains(&ShootOrder::FireOne));
            activity.set_deadline(0.0);
        }
        assert_eq!(activity.manager.bullets_left, 0);

        // A record with no target still holds the activity open and still lands.
        activity.push_bullet(PendingHit {
            arrive_at: 0.5,
            target: None,
            point: [5.0, 5.0, 5.0],
            outcome: bullet(),
        });
        assert!(activity.has_fired());
        let mut late = frame(1.0);
        late.heading_to_target = None;
        activity.set_frame(late);
        activity.tick();
        let landed = activity.take_arrivals();
        assert_eq!(landed.len(), 1);
        assert_eq!(landed[0].target, None, "no entity to apply an outcome to");
    }

    #[test]
    fn shoot_the_return_tolerance_is_the_byte_at_0x5bc41a() {
        // `c70424 cdcc4c3e` -> 0x3E4CCCCD
        assert_eq!(RETURN_TOLERANCE.to_bits(), 0x3E4C_CCCD);
    }

    /// ⭐ P7 (KDR-147), приёмка «(а)» на уровне состояния: счётчик записей (`sub_5BA230`'s
    /// `[edi+0x38]`) переживает удаление прилетевших пуль и чистится при завершении очереди.
    /// Прежний `in_flight.is_empty()` после прилёта первой пули снова называл вторую «первой».
    #[test]
    fn shoot_the_bullet_ordinal_survives_arrivals_and_clears_when_the_queue_ends() {
        let mut activity = ShootActivity::new(0, 1, 3);
        assert_eq!(activity.manager.bullets_fired, 0);

        // Три пули очереди: ординалы идут 1, 2, 3 — независимо от того, сколько записей
        // успело прилететь между выстрелами.
        assert_eq!(activity.manager.take_bullet_ordinal(), 1, "первая");
        activity.push_bullet(PendingHit {
            arrive_at: 0.5,
            target: Some(1),
            point: [1.0, 2.0, 3.0],
            outcome: bullet(),
        });
        // Пуля прилетает и ПОКИДАЕТ список — прежний «детектор первой пули» именно тут
        // объявлял бы следующую пулю первой.
        activity.set_frame(frame(1.0));
        activity.tick();
        assert_eq!(activity.take_arrivals().len(), 1);
        assert!(activity.manager.in_flight.is_empty());

        assert_eq!(
            activity.manager.take_bullet_ordinal(),
            2,
            "вторая пуля очереди — не «первая»"
        );
        assert_eq!(activity.manager.take_bullet_ordinal(), 3, "и третья — нет");

        // Клиренс при завершении очереди: последняя пуля долетает, машина уходит из 13.
        activity.set_frame(frame(2.0));
        activity.tick();
        let mut f = frame(3.0);
        f.turned_onto_target = true;
        for clock in [3.0f32, 4.0, 5.0, 6.0] {
            f.clock = clock;
            activity.set_frame(f);
            activity.tick();
            activity.set_deadline(clock);
        }
        assert_eq!(activity.state(), ShootState::Returning, "очередь иссякла");
        assert_eq!(
            activity.manager.bullets_fired, 0,
            "счётчик чистится вместе с очередью"
        );
    }
}
