//! Movement-point (MP) arithmetic: what one hex costs to cross, how many MP a body starts its turn
//! with, what taking a hex costs the live balance, what a whole route costs (and what happens when
//! the mover cannot afford it), and the separate turn/stance-change counters. Pure logic — nothing
//! here moves a body along a path (that is [`super::movement`]) or OWNS a balance (that is
//! `crate::level::scene::PopulationPlacement::current_mp`, one live `i32` per body, exactly like the
//! original's `stats[+0x0C]`). Every formula below is taken from [`super::unit_inv::UnitInv`]
//! (`Scripts/pol/unit_inv.txt`), never hardcoded, per this crate's own "the port must run on shipped
//! data" discipline.
//!
//! # The five `sub_*` addresses this module reproduces
//!
//! * [`mp_per_hex`] — `sub_57EA80` (disassembled instruction-by-instruction, task brief).
//! * [`turn_start_mp`] — `sub_5165F0`'s raw formula, folded together with `sub_5C39D0`'s
//!   `max(0, value)` clamp (the fill pass that is the ONLY place `sub_5165F0`'s own result is ever
//!   observed) — see [`turn_start_mp`]'s own doc for why this module does not expose the
//!   unclamped form separately.
//! * [`spend_mp`] — `sub_518DF0`, the ONE deduction seam: clamp at zero, no-op out of combat, fire
//!   an "MP changed" event (Hex-Rays only).
//! * [`route_cost`] — `sub_572470`'s core, `0x572636`–`0x572690` (disassembled).
//! * [`hex_budget`] — the whole of `sub_581A90` (`StepLimitDrv`'s own budget query, disassembled):
//!   `0` for an OVERLOADED body, otherwise `MP / mp_per_hex`, floored, `0` once MP or `mp_per_hex`
//!   cannot pay for even one hex. Callers feed it a body's LIVE balance, so it shrinks as that body
//!   walks. It has NO combat gate, unlike [`spend_mp`].
//!
//! # The MP lifecycle this module's pieces add up to
//!
//! 1. **Start of a side's turn**: [`turn_start_mp`] is ASSIGNED to every one of that side's bodies
//!    (`sub_51FCC0` via [`super::turn::mp_restore`]) — the previous turn's remainder is
//!    NOT carried over, and the refill is not gated on combat.
//! 2. **Before the FIRST step of a route**: [`hex_budget`] is asked whether the body can afford a
//!    hex at all, and a body that cannot does not move one inch — `sub_5BB8B0`'s one-shot first-step
//!    block asks `head->slot2` (StepLimitDrv) BEFORE any deduction and re-attaches the body to the
//!    hex it is standing on when the answer is `0` (`super::movement`'s own module doc).
//! 3. **Per hex entered thereafter**: [`spend_mp`] takes `mp_per_hex` (a per-route SNAPSHOT) off the
//!    balance, then [`hex_budget`] decides whether another hex is affordable — in that order
//!    (`sub_5BBA40`), so the walk stops holding `MP mod price`, which is NOT burned: it stays
//!    available for a turn or a `use`.
//! 0. **Сразу после расстановки уровня** оригинал одним махом пересчитывает ход ВСЕМ существам:
//!    `[ДИЗ 0x50DBC0…0x50DC17]` обход реестра по маске `0x700` (итератор `sub_516550` +
//!    `sub_5205F0`/`sub_5206F0`, аргументы `0xFF`, `0x3B0000`), и каждому найденному —
//!    `push [edx]` / `call 0x527570`, то есть рассылка сообщения-объекта `0x690D58` через слот
//!    `+0x10` таблицы методов существа.
//!
//!    **У порта отдельного такого шага НЕТ, и он не нужен** — сверено чтением кода 2026-08-22
//!    (задача `U9`). `[ВЫВ]` свежезагруженная карта несёт полные очки хода САМА ПО СЕБЕ: поле
//!    `current_mp` каждого тела инициализируется прямо при постройке населения —
//!    `crates/kdgame/src/level/scene.rs`, `load_population`:
//!    `current_mp: movement.as_ref().map(|movement| movement.turn_start_mp)`. То есть тело
//!    рождается ровно с тем числом, которое ему выдал бы шаг 1. `None` стоит только там, где
//!    порт очков хода не ведёт вовсе (техника `tech.txt`, торговцы, отсутствующий
//!    `unit_inv.txt`) — и там пересчитывать нечего. Задача по этому расхождению НЕ заводится.
//! 4. **There is no maximum stored anywhere.** The original's own HUD (`sub_56C440`) calls
//!    `sub_5165F0` afresh every frame as the denominator of the MP bar, so the bar's SCALE drifts
//!    with the backpack's weight mid-turn. Anything in this port that wants a "of how much" number
//!    must recompute [`turn_start_mp`] the same way rather than cache one.
//!
//! [`turn_cost`] and [`stance_change_cost`] are this crate's own reproduction of the task brief's
//! disassembled turn/pose-change facts (no single `sub_*` address was given for either in the
//! recon this module was built from); see each function's own doc for the exact evidence it rests
//! on.
//!
//! # What this module deliberately does NOT track
//!
//! * **The balance itself.** This module is arithmetic only: [`spend_mp`] takes a balance and hands
//!   back the new one. WHO owns it (one `i32` per placed body, per the original's `stats[+0x0C]`)
//!   is `crate::level::scene::PopulationPlacement::current_mp`, and who ticks it down hex by hex is
//!   [`super::movement::MovingBody`]. A body's MP is no longer a snapshot anywhere in this port.
//! * **MP spent on anything but movement.** A turn ([`turn_cost`]) and a `use` (3 MP) are real
//!   costs in the original and are NOT deducted anywhere yet — no live facing/interaction state
//!   exists to trigger them. Adding one is a single [`spend_mp`] call against the same balance,
//!   deliberately: nothing about the deduction path needs to change to support them.
//! * **Neither [`Stance`] nor [`Gait`] is in this list any more.** M5.9 gave every placed body a
//!   live stance (`crate::level::scene::PopulationPlacement::stance`, the original's
//!   `GraphHuman+48`: `1` crouching, `2` standing) written through [`set_stance`], next to M5.8's
//!   live gait (`…::gait`, `GraphHuman+44`) written through [`set_gait`]. Both setters reprice that
//!   body's [`CharacterMovement::mp_per_hex`] on the spot the way `sub_583730` does, and the stance
//!   one bills [`stance_change_cost`] through [`spend_mp`]. A body's load-time snapshot is still
//!   built at [`Stance::SimpleStand`] + [`Gait::Walk`], because that is how the original's own
//!   freshly constructed `GraphHuman` BEHAVES (`sub_545720` writes `0`/`0`/`2` and every reader
//!   tests `== 1` — [`Stance`]'s own doc), not because nothing can change it.
//! * **Strength bonus from implants/traits** (the original's `+0x54` field). [`turn_start_mp`]
//!   takes it as an explicit `strength_bonus: i32` parameter rather than hardcoding `0` inside this
//!   module — this crate has no implant/trait system yet (M5.5a's own task brief: "заложи
//!   параметр, не зашивай ноль молча"), so every CALLER passes `0` today, visibly, with its own
//!   `TODO(M5.5)` comment at the call site — not silently inside this module where a future session
//!   might miss it.
//! * **`sub_5C3800`'s combat-mode flag itself.** [`route_cost`]/[`spend_mp`] take it as a plain
//!   `mp_accounting_enabled: bool` parameter, the same convention
//!   [`super::path::PassField::accessible`]'s own `global` parameter already uses for the SAME flag
//!   — this module has no business consulting a global. M5.7's recon does now establish WHAT it is
//!   ("the player sees a hostile body", Hex-Rays only — see
//!   `crate::level::scene::GameScene::combat_mode`, which derives it from
//!   [`super::vision`]); note the inverted naming: `sub_5C3800` returns `true` when accounting is
//!   OFF.
//!
//! # A negative recon fact, recorded so a future session does not re-derive it
//!
//! **`MPLimitDrv` never participates in the user click-to-move path.** The task brief's own recon
//! checked the flag set the click-to-move code path runs with (`0x8FBB`) and found `MPLimitDrv`'s
//! own bit (`0x4`) simply absent from it — i.e. the ORIGINAL never gates a player-issued move on
//! this driver at all, only [`hex_budget`]'s own `StepLimitDrv` stops a route short. A future
//! session porting AI movement (which may well use a different flag set) should not assume
//! [`hex_budget`] alone is the whole story there; for the player path it verifiably is.
//!
//! # A deliberate divergence from `imul`
//!
//! [`route_cost`]'s `hexes * mp_per_hex` uses `i32::saturating_mul` (and clamps a `u32` hex count
//! into `i32::MAX` rather than panicking on `try_from`), not the original's plain `imul`. On every
//! reachable value (`hexes` bounded by a real grid's hex count — 8134 on the largest shipped map,
//! `cybercenter.grid` — times a single-digit `mp_per_hex`) this is unobservable: the product never
//! comes close to overflowing either representation. Recorded as a divergence anyway, since
//! "saturate instead of wrap" is not what `imul` itself does on overflow, and a future session
//! feeding this function adversarial/modded input should know the port does not reproduce
//! `imul`'s wraparound.
//!
//! # API surface exercised only by this module's own tests, not yet by a live caller
//!
//! [`turn_cost`], [`max_weight`] and [`is_overloaded`] are correct and tested against the task
//! brief's formulas, but nothing in `level::scene` calls them yet — no live turn-cost billing
//! exists before a later milestone wires it up. This is scaffolding-ahead-of-use, not dead code to
//! prune: `crate::logic::movement` is the live consumer of [`hex_budget`]/[`spend_mp`]/
//! [`mp_per_hex`] and `level::scene` of [`route_cost`]/[`set_gait`]/[`set_stance`]; the rest waits
//! for whichever milestone adds live facing state. [`Gait::Run`] LEFT this list in M5.8 (see
//! [`set_gait`]) and [`Stance::Crouch`]/[`stance_change_cost`]/[`can_crouch`] in M5.9 (see
//! [`set_stance`]). ⭐ [`Stance::GuardStand`] LEFT it in `R7`: живое поле `GraphHuman+52` у порта
//! теперь есть (`crate::level::scene::PopulationPlacement::alert`), а пишет его пересчёт боевой
//! стойки последним шагом загрузки уровня
//! (`crate::level::scene::GameScene::recompute_alert_stances`).

use serde::{Deserialize, Serialize};

use super::inventory::{self, ContainerContents, ItemInstance};
use super::item_sets::ItemSets;
use super::items::{ItemKind, ItemTables};
use super::people::PeopleTables;
use super::spawn_runtime::PlacedCharacter;
use super::unit_inv::UnitInv;
use crate::model::species::WeaponClass;

/// A body's movement posture — [`is_crouching`](Stance::is_crouching) is the only thing
/// [`mp_per_hex`] reads; [`stance_change_cost`] is the only place the `SimpleStand`/`GuardStand`
/// split (both "standing", visually distinct, per the task brief) actually matters, since crossing
/// between the two costs nothing.
///
/// **Why this is a SEPARATE type from [`crate::model::species::Stance`], not the same enum
/// reused.** `species::Stance` is the full four-way ANIMATION state machine key (`SimpleStand`,
/// `GuardStand`, `Sit`, `Suit` — one clip-selection block each); this module only needs the ONE
/// bit `mp_per_hex`'s formula actually reads, "is the body crouched" — `species::Stance::Suit`
/// (scuba gear) has no counterpart in `unit_inv.txt`'s crouch/run cost formula at all, and
/// `movepoints` has no business knowing about scuba suits. Rather than let every movement-cost call
/// site depend on the full animation enum (or `species.rs` depend on this narrower one — `model`
/// already depends on `logic`, so the reverse would cycle), the two stay separate, connected by
/// lossless [`From`] conversions in `model::species` (`species::Stance` already reaches into
/// `logic`, so that is where the bridge lives, not here): `SimpleStand`<->`SimpleStand`,
/// `GuardStand`<->`GuardStand`, `Sit`<->`Crouch`, and `Suit` -> `SimpleStand` (billed as standing —
/// the task brief's formula only ever reads a binary crouch/not-crouch flag, so a scuba body pays
/// the same per-hex cost as an ordinary standing one; the reverse direction never needs to produce
/// `Suit` at all, since nothing about a MOVEMENT cost implies scuba gear).
///
/// [`Stance::SimpleStand`] is [`Default`] because that is how the original's own `GraphHuman`
/// BEHAVES from construction — **not because the constructor writes a `2` there**. `sub_545720`
/// writes `+44 = 0` (gait), `+48 = 0` (tactical stance) and `+52 = 2` (the standing sub-mode), all
/// three disassembled at `0x545763`+ (recon note `0x545720`); every reader of `+48` in the whole
/// binary tests it strictly `== 1` (recon note `0x527930`'s exhaustive sweep of all seven), so a
/// freshly built body is "not crouching", which is what this default means. See
/// [`stance_change_cost`] for the ONE place that `0` is not equivalent to a `2` — a quirk this port
/// does not reproduce, deliberately, and whose reachability is an open recon question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Stance {
    #[default]
    SimpleStand,
    GuardStand,
    Crouch,
}

impl Stance {
    #[must_use]
    pub fn is_crouching(self) -> bool {
        matches!(self, Stance::Crouch)
    }
}

/// A body's movement speed — the original's `GraphHuman+44` (recon note `0x545F70`, decompiled),
/// where `1` is running and `2` is walking. Written only through [`set_gait`], which is what applies
/// [`can_run`]'s veto; read by [`mp_per_hex`] (the price of a hex),
/// [`super::movement::action_for`] (which clip row a moving body plays) and
/// `crate::level::scene::PopulationPlacement::run_speed`/`walk_speed` (how fast that clip carries
/// it).
///
/// [`Gait::Walk`] is [`Default`] because the original's own resting state is walking: `sub_545720`
/// initialises `+44` to `0`, not to the `2` that spells "walk", and every read of the field tests
/// it `== 1` — so anything that is not literally "running" behaves as a walk (recon notes
/// `0x545F70` and `0x545720`, the latter disassembled). Unlike the stance field, `0` and `2` are
/// interchangeable here in every respect: nothing bills a gait change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Gait {
    #[default]
    Walk,
    Run,
}

/// `armors.txt`'s `suit` cell for a scuba suit — the ONE value [`can_run`]'s armour half rejects.
///
/// **Data, not disassembly.** The original tests `armour[+100] == 6` (`sub_53BC40`, called from
/// `sub_514A70`); the table that turns the `suit` column's six shipped spellings into those small
/// integers was never read with a disassembler. `6` lands on `scuba` if that enum is 1-based over
/// the six values in the order the column first spells them, which — measured directly off
/// `Scripts/Logic/armors.txt`, not assumed — is `norm`, `suit1`, `suit2`, **`suit4`, `suit3`**,
/// `scuba`. Note the `suit4`/`suit3` inversion: the order is NOT the numeric one a reader would
/// guess, and since the whole inference rests on that order it has to be the measured one. `scuba`
/// is last either way, so it is `6` either way.
///
/// **This inference used to have a second support, and no longer does.** An earlier revision of this
/// doc corroborated it with "`species/space.txt` is the one species whose `Suit Stand` block carries
/// real clips". Re-measured over all 34 stance-matrix `species/*.txt` (overlay `kdr_scripts` above
/// `datavz`): **18 files carry an IDENTICAL-BY-CONTENT, fully populated `Suit` block of 39 clip
/// references (23 filled cells, under `Freehands` and `Cannon` only)** — `army`, `armyuser`,
/// `art_master`, `dancer1`..`dancer9`, `destroyer`, `giant`, `newarmy`, `newarmyuser`, `space`,
/// `women_army`. **17 of those 18 blocks are byte-identical**; `art_master.txt`'s differs, in
/// trailing tab padding alone (measured by hashing the 16 raw records of each block, then
/// re-hashing them with trailing whitespace stripped: 2 distinct hashes become 1). All 18 fill that
/// block's `Run` row
/// (`space_f_run`/`space_run`). So `space.txt` is not special at all, and the `Suit` block is not
/// evidence about scuba armour. The conclusion `6 == scuba` stands, but now on ONE leg (the column
/// order above) rather than two. Recorded as an inference (recon note `0x514A70` carries the same
/// correction, `status: partial`), not as a recovered constant.
pub const SCUBA_SUIT: &str = "scuba";

/// The [`PlacedCharacter::items`] slot worn armour comes from — the original's `slot[+8]` filtered by
/// `classOf(...) == 16` (`sub_514A70`). `crate::logic::hold::HANDS_SLOT`'s sibling.
pub const BODY_SLOT: &str = "body";

/// `sub_514A70`'s armour half: does this body's [`BODY_SLOT`] cell resolve to an armour whose
/// `armors.txt` `suit` column reads [`SCUBA_SUIT`]?
///
/// The cell is an `item_sets.txt` key on every shipped row ([`character_movement`]'s own doc), so it
/// is expanded through [`inventory::fill`] exactly the way [`weigh_equipment_cell`] already expands
/// it, with the same direct-[`ItemTables`] fallback for a hand-authored/modded raw `sys_name`.
/// The FIRST armour a cell resolves to decides the answer, matching `sub_514A70`'s single
/// `slot[+8]` read — no shipped `body` cell resolves to more than one armour (measured: the shipped
/// scuba cell, `armor_5`, is the single call `armor (mars_dril_m2)`).
#[must_use]
pub fn wears_scuba(character: &PlacedCharacter, items: &ItemTables, sets: &ItemSets) -> bool {
    character
        .items
        .iter()
        .filter(|(slot, _)| *slot == BODY_SLOT)
        .flat_map(|(_, names)| names)
        .any(|name| worn_armor_suit(name, items, sets) == Some(SCUBA_SUIT))
}

/// The `suit` cell of the first armour ONE equipment-cell name expands to, or `None` when it
/// expands to no armour at all — [`wears_scuba`]'s per-cell half.
fn worn_armor_suit<'a>(name: &str, items: &'a ItemTables, sets: &ItemSets) -> Option<&'a str> {
    match inventory::fill(name, sets, items) {
        ContainerContents::Filled(instantiated) => instantiated
            .items
            .iter()
            .find_map(|item| match item {
                ItemInstance::Armor(armor) => Some(armor.common.sys_name.as_str()),
                _ => None,
            })
            .and_then(|sys_name| items.armors.get(sys_name))
            .map(|armor| armor.suit.as_str()),
        // Not an `item_sets.txt` key at all: a raw `armors.txt` `sys_name` (zero shipped cells take
        // this path -- `character_movement`'s own doc -- but a modded one still has to be read).
        ContainerContents::UnknownSet(set_name) => {
            items.armors.get(&set_name).map(|armor| armor.suit.as_str())
        }
        ContainerContents::Empty | ContainerContents::UnparsedSet(_) => None,
    }
}

/// `sub_514A70`: may this body run at all? `false` forces [`set_gait`] to [`Gait::Walk`] no matter
/// what was asked for.
///
/// ```text
/// canRun(ch):
///   armour = body slot's armour, if any
///   weapon = held item
///   if armour && armour[+100] == 6:  return false   // scuba suit
///   if !weapon:                      return true
///   if weapon[+180] == 5:            return false   // rocket
///   if weapon[+180] == 4:            return false   // autocannon
///   return true
/// ```
///
/// # What each of the three terms rests on
///
/// **`wears_scuba`** — [`wears_scuba`], i.e. the `armors.txt` `suit` column. Disassembly gets as far
/// as `armour[+100] == 6`; that `6` meaning `scuba` is an inference, see [`SCUBA_SUIT`].
///
/// **`class`** — `WeaponClass::Autocannon`/`WeaponClass::Rocket`, which this port derives from the
/// item's `hold_type` cell through the FULLY disassembled three-hop chain
/// `sub_535B70` → `sub_547A50` → `sub_449850` ([`WeaponClass::from_hold_type`]'s own table). What is
/// NOT disassembled is the other end: that `weapon[+180] == 4` is `autocannon` and `== 5` is
/// `rocket`. That is the recon note's own inference (`0x514A70`, `status: partial`), corroborated
/// below but not read out of a table.
///
/// **`run_clip_count`** — how many clips the body's own `(stance, class, Run)` cell resolves
/// ([`super::movement::walking_clip_pool`]). This term is not in the original at all; it is what
/// makes the veto's PURPOSE explicit, and it is what corroborates the inference above. Measured over
/// all 35 bipedal `species/*.txt` files across both overlays (`kdr_scripts` shadowing `datavz`) --
/// 34 of which are stance matrices; the 35th, `small_rat.txt`, is a two-line `vehicle.txt`-shaped
/// row and contributes no blocks at all -- 88 stance blocks carry any `Run` clips, and of those:
///
/// * **61 blank exactly `{Autocannon, Rocket}`** relative to their own `Walk` row — precisely
///   `sub_514A70`'s own two weapon cases;
/// * 21 blank nothing at all, because their `Walk` row has no `Autocannon`/`Rocket` clip either
///   (every `Suit` block, plus `big_rat`/`mortimer`'s standing blocks);
/// * 6 differ, listed below.
///
/// The veto exists so the state machine is never asked for a clip the data does not carry.
///
/// # The six blocks where the two rules disagree, and which way
///
/// * `armyuser.txt` and `newarmyuser.txt` (`Simple Stand`, `Guard Stand`) blank the `Cannon` column
///   of `Run` as well. `sub_514A70` does not veto `cannon`, so the ORIGINAL would let such a body
///   run and then look up a blank cell; this port refuses instead. **Zero shipped bodies reach
///   this** (measured over all 31 `Scripts/Spawn/*.txt`: no `armyuser`/`newarmyuser` body carries a
///   cannon-class item).
/// * `big_rat.txt` fills `Autocannon` in `Run` (`Simple Stand`) — the clip EXISTS, so the
///   clip-count term alone would let it run, and the class term is what keeps this port and
///   `sub_514A70` agreeing. `police_dept` record 42 (`bik14`, `white_wolf_normal`) is a real
///   shipped body that exercises exactly this.
/// * `big_rat.txt`'s `Guard Stand` block blanks only `Rocket`, for the same reason. ⭐ `R7`: живая
///   поза `GuardStand` появилась (`crate::level::scene::GameScene::recompute_alert_stances`), так
///   что этот случай перестал быть недостижимым.
/// * `mortimer.txt`'s `Sit` block, whose `Run` row is filled ONLY under `Grenade` — live since
///   M5.9, and the corpus test `mortimer_can_only_run_crouched_with_a_grenade` is what pins it.
///
/// A body whose species resolves NO `Run` clip at all is likewise refused here and would not be by
/// the original. **Corrected in the M5.9 review: the `Run` ROW is present in every stance-matrix
/// file; what is empty is its CELLS.** Ten files have an all-blank `Simple Stand`/`Run` row —
/// `armchair`, `bardrinker`, `laybench`, `layground`, `personnel`, `rg`, `sleeper`, `small_rat`,
/// `stripper`, `stripper3` — and of those, `small_rat.txt` is not a stance matrix at all but a
/// single `vehicle.txt`-shaped row (2 lines total; measured), so it has no `Run` row in the sense
/// the other nine do. All nine of the rest have an equally blank `Walk` row: they are decorative
/// bodies (an armchair, a bar drinker, a sleeper, a stripper) that never walk anywhere, which is
/// why this divergence is unobservable rather than merely rare — see
/// `oracle/KNOWN_DIVERGENCES.md`.
///
/// # Measured over the whole shipped corpus (`tests/logic_movepoints.rs`)
///
/// Of the 735 `Section::People` bodies the 31 shipped spawn tables place, **682 may run**; 30 are
/// refused for carrying an autocannon or a rocket launcher, 17 because their species has no `Run`
/// clips, and 6 for wearing a scuba suit.
///
/// **Those 6 are refused twice over**: every scuba-wearing body shipped is a `spacemarine`, whose
/// species `space.txt` has no `Simple Stand` `Run` clip in ANY column. So the scuba term changes no
/// verdict on real data at all — deleting it fails only this module's own unit tests, never the
/// corpus gate (verified by mutation, M5.8). It stays because `sub_514A70` tests it FIRST and
/// because `canCrouch` (`sub_514AF0`) is nothing but that same test.
#[must_use]
pub fn can_run(wears_scuba: bool, class: WeaponClass, run_clip_count: usize) -> bool {
    !wears_scuba
        && !matches!(class, WeaponClass::Autocannon | WeaponClass::Rocket)
        && run_clip_count > 0
}

/// What one [`set_gait`] call did — the original's `sub_545F70` distinguishes exactly these cases,
/// because only a REAL change broadcasts its `0x17` ("gait changed") event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GaitChange {
    /// What the body's gait IS after the call — never what was merely asked for.
    pub gait: Gait,
    /// `true` when this call actually changed it (`sub_545F70`'s own `v3 != result`). The port's
    /// analogue of the `0x17` broadcast is invalidating whatever has to be recomputed —
    /// `mp_per_hex`, the move-range overlay — so asking for the gait a body is already in must not
    /// cost a wave flood.
    pub changed: bool,
    /// `true` when [`Gait::Run`] was requested and [`can_run`] refused it. The original REFUSES BY
    /// SUBSTITUTION, never by rejection: `result = 2` (walk), the field is written regardless, and
    /// the caller is told nothing. This flag exists only so the port can print a diagnostic.
    pub vetoed: bool,
}

/// `sub_545F70` (decompiled, recon note `0x545F70`): request a gait, get the gait the body actually
/// ends up in.
///
/// ```text
/// setGait(this, gait):
///   v3 = *(this + 44)                                  // the previous gait
///   owner = vslot20(*(this + 32))
///   if (!owner || !canRun(owner)) result = 2           // FORCED walk, not a refusal
///   else                          result = gait
///   *(this + 44) = result
///   if (owner && v3 != result) broadcast(owner, 0x17)  // only a REAL change is announced
/// ```
///
/// **A gait change is free.** Nothing in `sub_545F70` touches movement points, unlike its
/// stance-changing twin `sub_545FC0` (which bills [`stance_change_cost`], `7` MP on the shipped
/// data). A body may flip between walking and running as often as it likes inside one turn.
///
/// **Composing this with [`set_stance`] is the whole of `Switch2Run`.** The original's three
/// bottom-panel buttons are each exactly two field writes: `Switch2Run` (`sub_5731D0`) is
/// `gait = 1, stance = 2`, `Switch2Sit` (`sub_573240`) is `gait = 2, stance = 1`, `Switch2Stand`
/// (`sub_5732F0`) is `gait = 2, stance = 2`. This function is the first of that pair and
/// [`set_stance`] (M5.9) is the second; the three are assembled in
/// `crate::level::scene::GameScene::switch_to_run`/`switch_to_sit`/`switch_to_stand`. This one
/// deliberately still knows nothing about stance.
#[must_use]
pub fn set_gait(current: Gait, requested: Gait, can_run: bool) -> GaitChange {
    // `if (!canRun) result = 2 else result = a2` -- the veto substitutes a walk for WHATEVER was
    // asked, it does not skip the write and it does not report failure.
    let gait = if can_run { requested } else { Gait::Walk };
    GaitChange {
        gait,
        changed: gait != current,
        vetoed: requested == Gait::Run && !can_run,
    }
}

/// `sub_57EA80`: the movement-point cost of crossing ONE hex, disassembled instruction-by-
/// instruction (task brief). Order matters and is NOT interchangeable in general — crouch
/// multiplies FIRST, run divides SECOND, exactly this sequence, and only the final result is
/// clamped to a floor of `1.0` before truncating:
///
/// ```text
/// cost = (hex_cost_factor2 - dexterity / hex_cost_factor3) * hex_cost_factor1
/// if crouching:   cost *= hex_cost_crouch_factor    // FIRST
/// if running:     cost /= hex_cost_run_factor        // SECOND
/// if cost < 1.0:  cost = 1.0
/// mp_per_hex = (int) cost                            // cvttss2si: TRUNCATION, not rounding
/// ```
///
/// **On the shipped `hex_cost_crouch_factor` (exactly `2.0`), the crouch/run order is PROVABLY
/// unobservable from this function's return value — a mathematical fact about `2.0` specifically,
/// not an empirical one.** Multiplying by an exact power of two is lossless in IEEE 754, so
/// `(cost * 2.0) / run == (cost / run) * 2.0` bit-for-bit for ANY `cost`/`run` — verified as a
/// regression pin over every integer dexterity `0..300` (`tests::` below), but true by construction
/// for every other dexterity too, since a lossless multiply cannot introduce the extra rounding a
/// divergence would need.
///
/// **This does NOT generalize to arbitrary (non-power-of-two) crouch/run factors — divergence is
/// real there, just rare.** An earlier draft of this doc claimed a 200,000-sample randomized sweep
/// of ARBITRARY factors "never once" diverged and implied that was a property of the arithmetic;
/// an independent reviewer's larger 2,000,000-sample sweep found 4 divergent pairs — consistent
/// with the smaller sweep's zero hits being the ~1-in-2,000,000-per-sample expectation (`4 /
/// 2,000,000 ≈ 2×10⁻⁶` per trial, so `200,000` trials landing zero is unsurprising, not a
/// near-certain "never"), not proof the two orders always agree for arbitrary factors. The order
/// is still coded literally as the spec states it (crouch statement first, run statement second)
/// because the SOURCE matching the disassembly is the actual goal, not merely "some input that
/// happens to produce the documented numbers" — see
/// `hex_cost_order_is_literally_crouch_then_run_for_factors_where_it_is_observable` for a synthetic
/// (non-shipped) `UnitInv`, and `tests::derive_a_crouch_run_order_divergence` (this module, marked
/// `#[ignore]` — reproduces the search that found such a triple, rather than pointing at an
/// external, unreproducible script) for how those specific bit patterns were found.
#[must_use]
pub fn mp_per_hex(dexterity: i32, stance: Stance, gait: Gait, unit_inv: &UnitInv) -> i32 {
    let mut cost = (unit_inv.hex_cost_factor2 - dexterity as f32 / unit_inv.hex_cost_factor3)
        * unit_inv.hex_cost_factor1;
    if stance.is_crouching() {
        cost *= unit_inv.hex_cost_crouch_factor;
    }
    if gait == Gait::Run {
        cost /= unit_inv.hex_cost_run_factor;
    }
    if cost < 1.0 {
        cost = 1.0;
    }
    // `as i32` on a non-negative f32 truncates toward zero, matching `cvttss2si` -- `cost` is
    // always >= 1.0 here thanks to the clamp above, so there is no sign ambiguity to worry about.
    cost as i32
}

/// `sub_5165F0`'s raw formula, folded together with `sub_5C39D0`'s `max(0, value)` fill-pass clamp
/// — the ONLY place the original ever lets this value be observed is after that clamp runs (a
/// unit's MP field is written by the fill pass, never read straight off `sub_5165F0`'s own return),
/// so this module does not expose an unclamped variant a caller could accidentally read instead.
///
/// ```text
/// mp = (int)((strength + strength_bonus) * mps_for_turn_strength_factor
///            - carried_weight * mps_for_turn_weight_factor)
/// mp = max(0, mp)
/// ```
///
/// `strength_bonus` is implants/traits' contribution (`+0x54` in the original) — this crate has no
/// implant/trait system yet, so every caller passes `0` explicitly today; see the module doc's
/// "what this module does NOT track" section for why that `0` lives at each call site instead of
/// being hardcoded here.
#[must_use]
pub fn turn_start_mp(
    strength: i32,
    strength_bonus: i32,
    carried_weight: f32,
    unit_inv: &UnitInv,
) -> i32 {
    let raw = (strength + strength_bonus) as f32 * unit_inv.mps_for_turn_strength_factor
        - carried_weight * unit_inv.mps_for_turn_weight_factor;
    (raw as i32).max(0)
}

/// `max_weight = (strength + strength_bonus) / max_weight_factor` — the carry limit
/// [`is_overloaded`] compares against.
///
/// **`strength_bonus` was MISSING here until 2026-08-08, and the emulator oracle is what found it**
/// (`crates/kdgame/oracle/gold/max_weight.tsv`). Proved by disassembler: `sub_516B20` reads
/// `[+0x54] + [+0x2C]` before dividing —
/// ```text
/// 0x516b2d  mov ecx, [eax + 0x54]      ; the bonus term
/// 0x516b30  add ecx, [eax + 0x2c]      ; the base
/// 0x516b3a  divss xmm0, [0x703ebc]     ; / max_weight_factor
/// ```
/// — which is the SAME pair [`turn_start_mp`] already sums (`sub_5165F0`, `0x5165ff`/`0x516602`).
/// The port took the bonus in one and dropped it in the other, so a body with a strength implant
/// got a low carry limit and a FALSE overload — and an overloaded body's step budget is zero, i.e.
/// it does not move at all. Same "the getter sums two fields" shape as the implant resist bug.
#[must_use]
pub fn max_weight(strength: i32, strength_bonus: i32, unit_inv: &UnitInv) -> f32 {
    (strength + strength_bonus) as f32 / unit_inv.max_weight_factor
}

/// Whether `carried_weight` exceeds [`max_weight`] — `sub_581A90`'s own first test, kept as its
/// own predicate (as well as being an argument of [`hex_budget`], which is where it actually
/// DECIDES anything) so a caller can show the `weight_overload` hint independently of whatever the
/// budget number itself says.
#[must_use]
pub fn is_overloaded(
    carried_weight: f32,
    strength: i32,
    strength_bonus: i32,
    unit_inv: &UnitInv,
) -> bool {
    carried_weight > max_weight(strength, strength_bonus, unit_inv)
}

/// `StepLimitDrv`'s own movement-stopping budget, IN HEXES — the whole of `sub_581A90`
/// (`HumanMoveStrategy`'s vtable `0x694904` slot 3), disassembled:
///
/// ```text
/// if (carriedWeight > maxWeight) return 0;   // an OVERLOADED body does not move at all
/// return sub_5B23E0(stats) / this[+8];       // MP / mp_per_hex, integer divide
/// ```
///
/// **The overload term is an ARGUMENT, not something a caller is trusted to fold in.** An earlier
/// revision of this function documented a contract ("an overloaded body's caller passes `mp = 0`")
/// that no caller in this crate actually honoured, so an overloaded body kept its full budget
/// everywhere the number was read. `sub_581A90` tests weight itself, on every call, before it looks
/// at MP at all, and so does this — [`CharacterMovement::overloaded`] is computed next to
/// [`CharacterMovement::mp_per_hex`] precisely so it is always in hand at the call site.
///
/// **No combat gate.** Unlike the DEDUCTION side (`sub_518DF0`, [`spend_mp`], which returns early
/// out of combat), neither `sub_581A90` nor its caller `sub_5C03E0` consults `sub_5C3800` — so this
/// budget is the same number in and out of combat, and a body that cannot afford a hex is refused
/// either way. What IS gated on combat is the accessibility overlay's own `sub_530530`
/// (`sub_5C3800() || cost <= budget + 1`), which is a different function; see
/// `crate::level::scene::GameScene::overlay_anchor_budget_hexes`.
#[must_use]
pub fn hex_budget(mp: i32, mp_per_hex: i32, overloaded: bool) -> u32 {
    if overloaded || mp <= 0 || mp_per_hex <= 0 {
        return 0;
    }
    (mp / mp_per_hex) as u32
}

/// `sub_518DF0`: take `cost` MP off a body's LIVE balance, clamped at zero — the ONE deduction seam
/// in this port, and the only place a movement point is ever actually spent.
///
/// ```text
/// sub_518DF0(stats, delta):                    // delta is NEGATIVE (UpdateMPDrv passes -price)
///     if (owner_flags & 0x100000) return;      // not reproduced -- see below
///     if (sub_5C3800() != 0) return;           // out of combat: nothing is deducted at all
///     v5 = 0; if (delta + mp > 0) v5 = delta + mp;
///     mp = v5;                                 // clamped at 0, never negative
///     fire event 0x0A                          // "MP changed" -- the HUD is SUBSCRIBED, not polling
/// ```
///
/// **`mp_accounting_enabled` is `sub_5C3800`'s combat mode, inverted** (`sub_5C3800` returns `true`
/// when accounting is OFF): `false` = out of combat = this function hands the balance straight back.
/// `crate::level::scene::GameScene` derives it live from vision (its own `combat_mode` field);
/// evidence level for the flag itself is Hex-Rays only — see the recon note at `0x5C3800` and
/// [`route_cost`]'s own parameter of the same family.
///
/// **Every future MP source is one call to this function, not its own arithmetic.** Live callers
/// today: [`super::movement::MovingBody`]'s per-hex step (`UpdateMPDrv`, whose own `cost` is a
/// snapshot — see that type's doc) and, since turn26, the START-OF-TURN correction in
/// `GameScene::begin_side_turn` (`sub_530710` step 5: a non-zero `person[+0xE8]` is taken back out
/// of the balance step 1 just filled — `PopulationPlacement::mp_correction`); a turn
/// ([`turn_cost`], 1 MP per 45° on the shipped data) and a
/// `use` (3 MP) plug in by calling this with their own cost and writing the result back, with no
/// change to this function at all (`tests::spend_mp_takes_any_cost_not_just_a_per_hex_one` already
/// exercises exactly that shape).
///
/// **Not reproduced: the `owner_flags & 0x100000` early-out** (an entity-flag bit the original
/// checks BEFORE the combat gate, so a body carrying it never pays MP at all). Recon never
/// established what that bit means, and this port carries no entity-flag word to read it from —
/// recorded here rather than approximated by some invented predicate.
#[must_use]
pub fn spend_mp(current_mp: i32, cost: i32, mp_accounting_enabled: bool) -> i32 {
    if !mp_accounting_enabled {
        return current_mp;
    }
    (current_mp - cost).max(0)
}

/// `sub_572470`'s core (`0x572636`–`0x572690`): the movement-point PRICE of a route `hexes` hexes
/// long, or — when the mover cannot afford it and MP accounting is on — the NEGATIVE SHORTFALL the
/// original substitutes for the price before ever showing a number to the player (task brief §4:
/// "красное число, которое видит игрок, — это нехватка, а не цена").
///
/// ```text
/// if overloaded: price is 0, the move is refused regardless (weight_overload hint)
/// hexes = wave-search distance to the target (caller's job, not this function's)
/// cost = hexes * mp_per_hex                     // integer multiply
/// if cost > current_mp and accounting is on:
///     cost = current_mp - cost                  // NEGATIVE = shortfall
/// ```
///
/// Turns spent on facing (mid-route) and stance changes are DELIBERATELY absent from `hexes`/this
/// formula — see [`turn_cost`]/[`stance_change_cost`] for those, and the task brief §4 for why they
/// are billed separately, never folded into a route's own price.
///
/// **`0` is ambiguous between "overloaded" and "a genuinely free, zero-length route"** — a caller
/// that must tell the two apart has to check `overloaded` (or `hexes == 0`) itself; this function
/// does not return an `Option`/enum to distinguish them, since [`is_overloaded`] already exists as
/// its own predicate and every current caller ([`GameScene::cursor_route_cost`](
/// crate::level::scene::GameScene::cursor_route_cost)) already has it in hand from the same
/// [`CharacterMovement`] this function's `overloaded` argument came from.
#[must_use]
pub fn route_cost(
    hexes: u32,
    mp_per_hex: i32,
    current_mp: i32,
    mp_accounting_enabled: bool,
    overloaded: bool,
) -> i32 {
    if overloaded {
        return 0;
    }
    let hexes = i32::try_from(hexes).unwrap_or(i32::MAX);
    let cost = hexes.saturating_mul(mp_per_hex);
    if mp_accounting_enabled && cost > current_mp {
        return current_mp - cost;
    }
    cost
}

/// `sub_527830`: the movement-point PRICE of turning to face `to_angle` from `from_angle`
/// (radians), using [`UnitInv::turn_threshold_radians`] as the per-MP increment.
///
/// ```text
/// delta = fmod(|from_angle - to_angle|, 2*pi)
/// if delta > pi: delta = 2*pi - delta            // shorter side of the circle
/// cost = ceil(delta / turn_threshold_radians)
/// ```
///
/// # PROVED BY DISASSEMBLER (2026-08-08, `docs/audit/recon-rotate-billing.md` §1)
///
/// Until that recon this doc said "no single disassembled `sub_*` address was given for this one"
/// and the function was believed to be a reproduction of the task brief rather than of a specific
/// original. It is the second: `sub_527830` (`0x527830..0x5278C4`, disassembled in full) is this
/// formula instruction for instruction, and it is the ONLY producer of a rotation's price —
/// `sub_5AE170` ("turn to this angle") calls it and hands the answer straight to `sub_5ADFC0`,
/// which snapshots it into `RotateActivity+0x2C`
/// (`crate::level::scene::GameScene::advance_active_rotation`'s own doc for what the activity then
/// does with it).
///
/// ```text
/// 0x00527840  call 0x5466c0                 ; the body's CURRENT heading, returned in st0
/// 0x0052784d  subss xmm0, [ebp + 0xc]       ; cur - target
/// 0x00527852  andps xmm0, [0x682c10]        ; fabs   (mask ffffff7f x4)
/// 0x00527859  cvtss2sd xmm0, xmm0           ; WIDEN to double for the CRT call
/// 0x0052786b  call 0x63fd54                 ; fmod(|d|, [0x6849f8] = 6.2831854820251465, double)
/// 0x00527878  cvtpd2ps xmm1, xmm1           ; narrow back to f32
/// 0x0052787c  comiss xmm1, [0x684a00]       ; > pi ?          ([0x684a00] = 3.1415927f)
/// 0x00527885  movss  xmm0, [0x684a04]       ;   d = 2pi - d   ([0x684a04] = 6.2831855f)
/// 0x00527894  divss  xmm1, [0x703f64]       ; / threshold     ([0x703f64] = 1.5707962f)
/// 0x0052789f  cvtps2pd xmm0, xmm1           ; WIDEN again
/// 0x005278a7  call [0x6812b8]               ; ceil, in double
/// 0x005278b5  cvtpd2ps xmm0, xmm0           ; narrow back to f32
/// 0x005278bc  cvttss2si eax, xmm0           ; (int)
/// ```
///
/// All four constants were read as BYTES out of the image, not out of Hex-Rays (which has lied
/// about float constants in this project twice). `0x703F64` holds the built-in default
/// `0x3FC90FDA` — which is one ULP BELOW `f32` `pi/2` (`0x3FC90FDB`), so "the default is `pi/2`" is
/// true only to the eye; the shipped `unit_inv.txt` overwrites it anyway, with
/// [`UnitInv::turn_threshold_radians`]'s `pi/4` (`0x3F490FDB`, and that one IS exact).
///
/// **Both CRT calls run in DOUBLE and their results are narrowed back to `f32`, yet the port's
/// plain `f32` arithmetic agrees on every point of the golden table.** That is not luck: `fmod` is
/// exact (its result is representable in the format of its operands), and `ceil` of an `f32` is an
/// integer small enough here to survive the round trip, so widening changes nothing. The
/// EXECUTION is what says so — this is exactly the sort of claim that reading alone gets wrong.
///
/// # PROVED BY EXECUTION (2026-08-09, `oracle/gold/turn_cost.tsv`, 1248 points)
///
/// `tools/gen_gold_movepoints.py` runs the bytes of `0x527848..0x5278C0` in the emulator
/// (`tools/emu_oracle.py`) over 8 headings × 26 targets × 6 values of `turn_angle_for_1mp`, and
/// `tests/oracle_m5_movepoints.rs` diffs them bit for bit. The threshold column is produced by
/// EXECUTING the parser's own plate at `0x5313B8` (`mulss` by `0x3C0EFA35` = `f32(pi/360)`), so
/// [`UnitInv::turn_threshold_radians`] is diffed by the same rows rather than assumed.
/// The two leading calls are skipped — they are "give me the body's current heading" and nothing
/// else — and the CRT `fmod`/`ceil` are stubbed literally, infinities and NaN passed through.
///
/// Two knowing divergences, both recorded rather than papered over:
///
/// 1. This returns `u32` where the original does `cvttss2si` into a signed `int`. `ceil` of a
///    non-negative value is non-negative, so the two agree on every input this formula can produce.
/// 2. **A `turn_angle_for_1mp` of `0` prices every turn at [`i32::MIN`] in the original and at `0`
///    here.** The original has no guard at all: `divss` by zero, `ceil` passes `inf`/`NaN` through,
///    and `cvttss2si` answers with the x86 "integer indefinite" pattern `0x80000000` on every
///    input. Rust cannot reproduce that with `as u32` (which saturates), and the shipped file says
///    `90.0`, so the early return below stands — pinned by
///    `oracle_m5_movepoints::the_zero_threshold_is_the_ports_single_knowing_divergence`.
///
/// At the shipped `turn_angle_for_1mp = 90.0` (threshold = `pi/4`, 45°), a maximal single-call turn
/// (`delta == pi`, 180°) costs exactly `4` MP — matching the task brief's own "Максимум на разворот
/// 180° — 4 MP" — and a full loop costs `8` MP total across the two 180° calls it takes to
/// complete one (`tests::a_full_circle_costs_eight_mp_across_two_half_turns`), NOT from a single
/// call with `delta == 2*pi` (which reduces to `delta == 0`, cost `0`, by the fold above — turning
/// "all the way around" and "not turning at all" end up facing the same direction, so they cost the
/// same: nothing, from a single call's point of view).
#[must_use]
pub fn turn_cost(from_angle: f32, to_angle: f32, unit_inv: &UnitInv) -> u32 {
    let threshold = unit_inv.turn_threshold_radians();
    if threshold <= 0.0 {
        return 0;
    }
    let two_pi = std::f32::consts::TAU;
    let mut delta = (from_angle - to_angle).abs() % two_pi;
    if delta > std::f32::consts::PI {
        delta = two_pi - delta;
    }
    (delta / threshold).ceil() as u32
}

/// `sub_545FC0`'s `mps_for_pose_change` gate, decompiled: `Simple Stand <-> Guard Stand` costs
/// nothing (both count as "standing" — [`Stance::is_crouching`] is `false` for both), only a
/// transition that actually crosses the standing/crouching line costs
/// [`UnitInv::mps_for_pose_change`](super::unit_inv::UnitInv::mps_for_pose_change) (`7` on the
/// shipped file).
///
/// ```text
/// if (v8 == 1 && v9 == 2 || v8 == 2 && v9 == 1) {   // the REAL 1<->2 flip, nothing else
///     v16 = -dword_703EA4;                          // mps_for_pose_change = 7
///     sub_518DF0(mp, v16);                          // spend_mp
/// }
/// ```
///
/// # OPEN: the original's very first stance flip may be free, and this port always bills it
///
/// `sub_545720` constructs the mode object with `+48 = 0`, not `2` ([`Stance`]'s own doc,
/// disassembled). The billing test above is `(new == 1 && old == 2) || (new == 2 && old == 1)` and
/// `old == 0` satisfies neither, so the FIRST crouch of a body whose `+48` is still the
/// constructor's `0` costs the original nothing — the field is written, the `0x18` event fires, and
/// `sub_518DF0` is never called. This port has no `0` state at all ([`Stance`] is a three-value
/// enum), so it bills that first flip like any other.
///
/// **Not fixed, because reachability is unestablished.** Whether any live body ever reaches the
/// crouch button with `+48` still `0` depends on whether something overwrites it to `2` during
/// spawn (candidates `sub_547770`, `sub_4463A0`, `sub_633AB0` — none traced), and that has not been
/// settled by recon or by a live run (recon note `0x545720`, `UNRESOLVED`). Inventing a fourth
/// "never posed yet" stance to reproduce a possibly-unreachable 7 MP discount would be a bigger
/// invention than the discount is worth; recorded here and in `oracle/KNOWN_DIVERGENCES.md` so it
/// is not rediscovered as a bug.
#[must_use]
pub fn stance_change_cost(from: Stance, to: Stance, unit_inv: &UnitInv) -> i32 {
    if from.is_crouching() == to.is_crouching() {
        0
    } else {
        unit_inv.mps_for_pose_change
    }
}

/// `sub_514AF0` (`canCrouch`): may this body crouch at all? **The whole function is
/// [`can_run`]'s FIRST test and nothing else** — the scuba-suit check, without the two weapon-class
/// terms and without [`can_run`]'s port-only clip-count term (recon note `0x514A70`: "Близнец
/// `sub_514AF0` = `canCrouch()`, только проверка скафандра").
///
/// A separate function rather than a call into [`can_run`] with the other terms stubbed out,
/// precisely because the two vetoes are NOT the same set of tests and a reader must not be able to
/// mistake them for one predicate with a flag.
///
/// **This port does NOT add a "has a `Sit` clip" term here, unlike [`can_run`]'s `run_clip_count`.**
/// The `Sit` block is empty for whole species that nevertheless crouch fine tactically
/// (`civilian.txt`'s entire block is blank; measured), and stance is billed and priced whether or
/// not an animation exists for it — the original charges its 7 MP through `sub_545FC0` with no clip
/// lookup anywhere in the path. The port's answer to an empty `Sit` block is a RENDER fallback
/// (`crate::level::scene::StancePools`), not a veto.
#[must_use]
pub fn can_crouch(wears_scuba: bool) -> bool {
    !wears_scuba
}

/// Why [`set_stance`] refused a requested posture. `None` on [`StanceChange::refused`] means the
/// posture asked for is the posture the body is now in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StanceRefusal {
    /// `sub_527F40`'s own case: `if (mp >= dword_703EA4) return 1; if (a2) *a2 = 3; return 0;` —
    /// the body cannot afford [`stance_change_cost`], so nothing happens at all and the caller is
    /// handed reason code [`StanceRefusal::REASON_NOT_ENOUGH_MP`].
    ///
    /// **Code `3` is a MESSAGE, not a greyed-out button.** `sub_527F40`'s only caller is
    /// `sub_561630`, which on a `0` return feeds the code straight to `sub_52F380` (case `3` ->
    /// the localised string `aiu_no_mps`) and shows it with `sub_56E350` — so the player clicks a
    /// live button and is told "not enough movement points". What actually greys the two buttons
    /// out is `sub_571D00`, which calls `sub_464830(v3, 1, sub_514AF0(...))` for `game.button.sit`
    /// and `sub_464830(v3, 0, sub_514A70(...))` for `game.button.run` — the `canCrouch`/`canRun`
    /// PREDICATES ([`can_crouch`]/[`can_run`]), which never look at a balance. An earlier revision
    /// of this doc said code `3` greyed the button; it does not (recon note `0x573240`).
    NotEnoughMovePoints,
    /// [`can_crouch`] said no — the body is in a scuba suit. The original expresses this as the
    /// `game.button.sit` button's `enabled` state (`sub_571D00`, above) rather than as a refusal
    /// code, so there is no original reason number for this one.
    SuitForbidsCrouching,
}

impl StanceRefusal {
    /// `sub_527F40`'s `*a2 = 3`.
    pub const REASON_NOT_ENOUGH_MP: i32 = 3;

    /// The original's own numeric refusal code, where it has one.
    #[must_use]
    pub fn reason_code(self) -> Option<i32> {
        match self {
            StanceRefusal::NotEnoughMovePoints => Some(Self::REASON_NOT_ENOUGH_MP),
            StanceRefusal::SuitForbidsCrouching => None,
        }
    }
}

/// What one [`set_stance`] call did — [`GaitChange`]'s sibling, with the two things a stance change
/// has and a gait change does not: a PRICE, and the possibility of being refused outright.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StanceChange {
    /// What the body's stance IS after the call — never what was merely asked for.
    pub stance: Stance,
    /// `true` when this call actually changed it (`sub_545FC0`'s own `if (*(this+12) != v9)`, the
    /// test that decides whether event `0x18` is broadcast). The port's analogue of that broadcast
    /// is invalidating what has to be recomputed — `mp_per_hex`, the move-range overlay, the body's
    /// clip pools — so asking for the stance a body is already in must not cost a wave flood.
    ///
    /// A `Simple Stand -> Guard Stand` request WOULD set this (the field changes) while costing
    /// `0` — see [`Self::cost`].
    pub changed: bool,
    /// What [`stance_change_cost`] billed: `7` on the shipped data for a real standing<->crouching
    /// flip, `0` for everything else, including a refused change. The CALLER is what actually
    /// deducts it, through [`spend_mp`] — this module never owns a balance (module doc).
    pub cost: i32,
    /// Why nothing happened, when nothing happened. `Some(_)` implies `changed == false` and
    /// `cost == 0`.
    pub refused: Option<StanceRefusal>,
}

/// `sub_545FC0` (decompiled, recon note `0x545FC0`) with its `sub_527F40` pre-check in front:
/// request a stance, get back the stance the body actually ends up in and what it owes for it.
///
/// ```text
/// // sub_527F40, the gate the BUTTON HANDLER runs before either field write (sub_561630 wraps it
/// // and shows `aiu_no_mps` on a refusal -- `StanceRefusal::NotEnoughMovePoints`'s own doc):
/// if (mp >= dword_703EA4) return 1;                 // dword_703EA4 = mps_for_pose_change = 7
/// if (a2) *a2 = 3;                                  // refusal code 3, shown to the player
/// return 0;
///
/// // sub_545FC0(modeObj, a2), the setter itself:
/// if (a2 == 1) { if (sub_514AF0(body)) { *(this+12) = 1; sub_449800(body, 4); } }  // crouch: row Sit
/// else if (a2 == 2) { *(this+12) = 2; sub_449800(body, (*(this+13) != 2) + 1); }  // stand up
/// ...
/// if (v8 == 1 && v9 == 2 || v8 == 2 && v9 == 1) {   // a REAL 1<->2 flip
///     v16 = -dword_703EA4;
///     sub_518DF0(mp, v16);                          // 7 MP, immediately
/// }
/// if (*(this+12) != v9) sub_518BA0(entity, 0x18, 0);   // "the pose changed" event
/// ```
///
/// # The four facts this function's shape encodes
///
/// **The price is charged for the FLIP, not for the write.** `Simple Stand <-> Guard Stand` writes
/// the animation-matrix row and costs nothing, because `sub_545FC0`'s billing test is literally
/// `1<->2` on the TACTICAL field (`+48`), which both standing sub-modes share
/// ([`stance_change_cost`]).
///
/// **A refusal is a refusal, not a substitution.** This is the opposite of [`set_gait`], where
/// `sub_545F70` writes `2` over whatever was asked and tells the caller nothing: here the field is
/// simply not written, and `sub_527F40` hands a reason code back up
/// ([`StanceRefusal::REASON_NOT_ENOUGH_MP`]).
///
/// **The MP gate comes FIRST, the suit veto SECOND — the order matters for the reason code.**
/// `sub_527F40` runs in the button handler, before either field write; `sub_514AF0` (the scuba
/// check) lives INSIDE `sub_545FC0`'s `a2 == 1` branch, so it is only reached once the balance has
/// already cleared. A scuba-suited body that is also too poor is therefore refused by the original
/// with code `3` (`aiu_no_mps`), not silently by the suit — and this function is ordered to match.
/// An earlier revision tested the suit first, which produced the same non-change with a different
/// reason handed out.
///
/// **The pre-check is not gated on combat, deliberately.** `sub_527F40` compares the raw balance
/// against `7` with no `sub_5C3800` call anywhere in it — so a body too poor to pay cannot change
/// posture even out of combat, where [`spend_mp`] would then have deducted nothing. That is
/// reproduced rather than "fixed": out of combat this port's balances sit at
/// [`turn_start_mp`] ([`spend_mp`] hands the balance straight back when accounting is off), so the
/// only bodies it can bite THERE are ones whose turn-start MP is under `7` to begin with — a real,
/// shipped population (an overloaded or very weak body) and exactly the population the original
/// refuses too. In combat it also bites any body that has already spent itself below `7`.
///
/// **There is no transition animation to wait for.** `sub_449800` swaps the matrix row and calls
/// `vtable+116(this, rand(), a3, 0.5f)` — a 0.5 s cross-fade, nothing more. The 7 MP leave the
/// balance instantly and the body is in the new posture instantly.
///
/// `requested` being the CURRENT stance returns `changed: false, cost: 0, refused: None` — not a
/// refusal: the body is already standing/crouching as asked.
///
/// `current_mp` is an [`Option`] because this port does not keep a balance for every body it can
/// pose: `None` means "no balance exists to compare against" (a vehicle, a trader —
/// `crate::level::scene::PopulationPlacement::current_mp`), and the gate is then SKIPPED rather
/// than treated as a balance of `0`. Reading a missing balance as zero refused every such body
/// outright while [`set_gait`] happily wrote its field — an asymmetry the original does not have
/// (`sub_527F40` reads a real balance off every entity it is handed). Nothing is billed for such a
/// body either, since the caller has no field to deduct from.
#[must_use]
pub fn set_stance(
    current: Stance,
    requested: Stance,
    current_mp: Option<i32>,
    can_crouch: bool,
    unit_inv: &UnitInv,
) -> StanceChange {
    let unchanged = |refused| StanceChange {
        stance: current,
        changed: false,
        cost: 0,
        refused,
    };
    if requested == current {
        return unchanged(None);
    }
    let cost = stance_change_cost(current, requested, unit_inv);
    // `sub_527F40`, run by the caller BEFORE `sub_545FC0` is entered at all. The gate only has
    // anything to say about a change that actually costs something -- `Simple Stand <-> Guard
    // Stand` is free and is never put in front of it.
    if cost > 0 && current_mp.is_some_and(|mp| mp < cost) {
        return unchanged(Some(StanceRefusal::NotEnoughMovePoints));
    }
    // `sub_514AF0`, inside `sub_545FC0`'s crouch branch -- reached only once the gate above passed.
    if requested.is_crouching() && !can_crouch {
        return unchanged(Some(StanceRefusal::SuitForbidsCrouching));
    }
    StanceChange {
        stance: requested,
        changed: true,
        cost,
        refused: None,
    }
}

/// A [`PlacedCharacter`]'s movement facts, computed once — see [`character_movement`]'s own doc for
/// exactly when and from what. Deliberately a load-time SNAPSHOT, not a live per-turn balance: see
/// the module doc's "what this module does NOT track" section.
/// ⭐ KDR-147 P9 волна 2: serde — снимок формул движения едет в сейве внутри тела
/// (проект `2026-09-20-saves-design.md` §2.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharacterMovement {
    pub dexterity: i32,
    pub strength: i32,
    /// Sum of every carried item's `weight` column this port could resolve — see
    /// [`Self::unweighed_items`] for what is missing from this sum and why.
    pub carried_weight: f32,
    pub max_weight: f32,
    pub overloaded: bool,
    pub turn_start_mp: i32,
    pub mp_per_hex: i32,
    /// Diagnostics for the parts of [`PlacedCharacter::items`] this port could not attach a
    /// `weight` to, formatted `"<call>(<name>)"` (`"ammo(du_shell)"`, `"key(old_key)"`,
    /// `"money(500)"`) — see [`character_movement`]'s own doc for exactly which shapes land here
    /// and why. [`Self::carried_weight`] does NOT include these — reported rather than silently
    /// treated as weightless, per the task brief's "не выдумывай, посчитай, что доступно, и явно
    /// доложи, чего не хватает".
    pub unweighed_items: Vec<String>,
}

/// Bridges [`PlacedCharacter`] (a placed body) to [`CharacterMovement`] (its movement facts),
/// reading stats off `people.txt` ([`PeopleTables::people`]) and weight off the five item tables
/// ([`ItemTables`]) THROUGH [`super::inventory::fill`] — see below for why going through
/// [`ItemTables::kind_of`](super::items::ItemTables::kind_of) directly, an earlier revision of
/// this function's own approach, silently missed most of a body's carried weight.
///
/// # `PlacedCharacter::items` names ARE `item_sets.txt` keys, never bare `sys_name`s
///
/// A `Scripts/Spawn/<level>.txt` equipment cell (`hands`, `body`, `backpack`, ...) does not name an
/// item directly — it names a ROW of `item_sets.txt` (`item_sets.rs`'s own module doc: "everything
/// that hands out items refers to a set by that name: a character's `hands`/`backpack`/`body`
/// columns..."), whose `content` column is a whole [`super::things::ThingScript`] that can expand
/// to several concrete items, none of them named after the set itself (`armor_2` in
/// `item_sets.txt` expands to `armor(some_armor_sys_name)`; `eagle6_normal` expands to
/// `weapon(eagle6, standart_police_shell, 7)`). Measured on the shipped corpus (31 maps, both spawn
/// passes, every `Section::People` body): **100% of the 3,166 equipment cells are `item_sets.txt`
/// keys**, and an earlier revision of this function that ran [`ItemTables::kind_of`] on the CELL
/// NAME directly (rather than expanding it first) left **1,562 of them (49%) unweighed** — whole
/// weapons and armour pieces disappearing from [`Self`]... i.e. [`CharacterMovement`]`::carried_weight`
/// entirely, because a set's own name (`eagle6_normal`, `armor_2`) is never itself a row of
/// `weapons.txt`/`armors.txt`. [`super::inventory::fill`] is the existing, already-tested machinery
/// that performs this exact expansion (its own module doc already warns "resolution reads the
/// table the call itself names, not [`ItemTables::kind_of`]"); this function now goes through it
/// for every cell name, and falls back to a direct [`ItemTables::kind_of`] lookup ONLY when
/// [`inventory::fill`] reports the name is not an `item_sets.txt` key at all (measured: zero cells
/// in the shipped corpus take this fallback path — every one really is a set key — but a body
/// carrying a hand-authored/modded raw `sys_name` still gets SOME weight credit rather than none).
///
/// # What ends up in [`CharacterMovement::unweighed_items`] after expansion
///
/// * `"ammo(<sys_name>)"` — [`ItemInstance::Ammo`]: `ammunition.txt` has no `weight` column at all
///   (`logic::items`'s own module doc).
/// * `"key(<name>)"` — [`ItemInstance::Key`]: a door key/pass, no table backs it at all.
/// * `"money(<amount or empty>)"` — [`ItemInstance::Money`]: carried cash, not a physical object.
/// * `"info(<category>,<key>)"` — [`ItemInstance::Info`]: an encyclopedia record a script can
///   embed alongside real items; not something a body "carries" at all. Not observed in any
///   shipped equipment cell (measured), kept as a defensive category rather than an
///   `unreachable!()` in case a mod ever does.
/// * `"<call>(<name>)"` — [`super::inventory::UnresolvedItem`]: a set's OWN script named an item
///   no table carries at all (the two shipped `weapon(henric_specialist, ...)`/
///   `weapon(hustav44, ...)` authoring slips `logic::item_sets`'s own module doc already
///   documents) — vanishingly rare corpus-wide.
/// * `"unknown_set(<name>)"` / `"unparsed_set(<name>)"` — the cell name itself resolves to no
///   `item_sets.txt` row at all, or to one of the two rows the ORIGINAL itself cannot parse
///   (`set_body`/`set_knee_left`, `logic::item_sets`'s own module doc) — not observed in any
///   shipped `Scripts/Spawn/*.txt` equipment cell (measured; both belong only to the player's
///   hardcoded starting kit, never to a spawn-table cell), kept for the same defensive reason as
///   `Info` above.
///
/// A weapon carried WITH ammunition still counts the WEAPON's own weight
/// ([`ItemInstance::Weapon`]`.weapon.weight`) — only the round count/type it is loaded with has no
/// weight column, matching `weapons.txt`/`ammunition.txt`'s own column split.
///
/// `None` when `character.person` does not resolve in `people.people` — the ONLY people this
/// crate's `unit_inv.txt` formulas are shown to apply to (the task brief's own worked examples are
/// all `people.txt` stats: dexterity, strength). `tech.txt` bodies (`Section::Vehicles`) carry
/// their OWN `movepoints` column (`TechInfo::movepoints`, `logic::people`'s own module doc) — a
/// wholly different system nothing in the M5.5a task brief describes — so a vehicle's `person` name
/// never resolves here and this function correctly, structurally, returns `None` for one rather
/// than silently applying a person-shaped formula to a machine.
///
/// `stance`/`gait` are the values to compute this SNAPSHOT at, not live state this function reads:
/// every current caller ([`super::spawn_runtime`]'s own callers in `level::scene`) passes
/// [`Stance::SimpleStand`] + [`Gait::Walk`], the posture a freshly constructed `GraphHuman`
/// behaves as ([`Stance`]'s own doc on what `sub_545720` literally writes).
/// A body's gait (M5.8) and stance (M5.9) both DO change afterwards
/// (`crate::level::scene::PopulationPlacement::gait`/`stance`), and the one field of
/// [`CharacterMovement`] that depends on either — [`CharacterMovement::mp_per_hex`] — is recomputed
/// through [`mp_per_hex`] at that moment (`GameScene::set_gait`/`set_stance`, both reproducing
/// `sub_583730`) rather than by calling this whole function again: nothing else here depends on
/// posture at all.
/// `strength_bonus` is likewise a caller-
/// supplied `0` today (implants/traits do not exist in this port yet) — see [`turn_start_mp`]'s own
/// doc for why that literal lives at the CALL SITE, not inside this function.
#[must_use]
#[allow(clippy::too_many_arguments)] // one table/reference per real input this function needs;
                                     // grouping them into a struct would just move the count, not reduce it.
pub fn character_movement(
    character: &PlacedCharacter,
    people: &PeopleTables,
    items: &ItemTables,
    sets: &ItemSets,
    unit_inv: &UnitInv,
    stance: Stance,
    gait: Gait,
    strength_bonus: i32,
) -> Option<CharacterMovement> {
    let person = people.people.get(&character.person)?;

    let mut carried_weight = 0.0f32;
    let mut unweighed_items = Vec::new();
    for (_, names) in &character.items {
        for name in names {
            weigh_equipment_cell(name, items, sets, &mut carried_weight, &mut unweighed_items);
        }
    }

    let overloaded = is_overloaded(carried_weight, person.strength, strength_bonus, unit_inv);
    Some(CharacterMovement {
        dexterity: person.dexterity,
        strength: person.strength,
        carried_weight,
        max_weight: max_weight(person.strength, strength_bonus, unit_inv),
        overloaded,
        turn_start_mp: turn_start_mp(person.strength, strength_bonus, carried_weight, unit_inv),
        mp_per_hex: mp_per_hex(person.dexterity, stance, gait, unit_inv),
        unweighed_items,
    })
}

/// M9: the hex price of a VEHICLE -- `StrategyDetail::VehicleMoveStrategy`'s constructor
/// (`sub_57F2C0`), whose whole body is:
///
/// ```text
/// *(this + 1) = 4 - sub_4714C0(sub_5B23E0(entity)) / 25;   // integer divide
/// if ( *(this + 1) <= 0 ) *(this + 1) = 1;                  // clamped at ONE, not zero
/// ```
///
/// The two numbers are LITERALS in the code, not `helper.txt` factors: a vehicle does not read
/// `hex_cost_factor1/2/3` at all, which is why this is its own function rather than an argument to
/// [`mp_per_hex`]. On the shipped factors a human pays `(1.2 - dex/100) * 10`, so at the same
/// dexterity a vehicle is markedly cheaper per hex -- that difference is the engine's, not a
/// modelling choice here.
///
/// ⚠️ **`dexterity` is a REASONED reading, not a proved one.** The disassembly reads field `+100`
/// of the entity's parameter block (`sub_4714C0` is `return *(this + 25)`), and which column of
/// `tech.txt` that field holds was not established -- thirteen unrelated callers read the same
/// getter. `dexterity` is the only `tech.txt` column whose shipped range (40..70) yields sane
/// prices here, and it is the same stat the human formula divides. Anything that depends on this
/// being exact must re-read the field, not trust this note.
#[must_use]
pub fn vehicle_mp_per_hex(dexterity: i32) -> i32 {
    (4 - dexterity / 25).max(1)
}

/// M9: a vehicle's movement facts -- the `tech.txt` counterpart of [`character_movement`].
///
/// **A vehicle's move points are a CONSTANT out of the table (`tech.txt`'s own `movepoints`
/// column), not a formula.** There is no strength term, no carried weight, and therefore no
/// overload: `VehicleMoveStrategy`'s budget (`sub_581B00`) is the whole of `MP / hex price`, where
/// the human one (`sub_581A90`) additionally answers zero for an overloaded body and scales by
/// stance and gait. Neither stance nor gait reaches this.
///
/// Returns `None` for a `sys_name` that is not a `tech.txt` row -- the mirror of
/// [`character_movement`]'s `people.txt` lookup, so a caller can try one and then the other.
#[must_use]
pub fn vehicle_movement(sys_name: &str, people: &PeopleTables) -> Option<CharacterMovement> {
    let tech = people.tech.get(sys_name)?;
    Some(CharacterMovement {
        dexterity: tech.dexterity,
        // `tech.txt` has no strength column at all, and nothing in the vehicle path reads one.
        strength: 0,
        carried_weight: 0.0,
        max_weight: 0.0,
        // No weight, so nothing to be overloaded by -- `sub_581B00` has no such test.
        overloaded: false,
        turn_start_mp: tech.movepoints,
        mp_per_hex: vehicle_mp_per_hex(tech.dexterity),
        unweighed_items: Vec::new(),
    })
}

/// Expands ONE equipment-cell name (an `item_sets.txt` key — see [`character_movement`]'s own doc)
/// into concrete items via [`inventory::fill`], adding every resolved item's `weight` to
/// `carried_weight` and pushing a formatted diagnostic into `unweighed_items` for everything else.
/// Falls back to a direct [`ItemTables::kind_of`] lookup only when `name` is not an `item_sets.txt`
/// key at all (a raw `sys_name` — see this function's own doc for how rare that is on real data).
///
/// ⭐ п.24 аудита (§D-хвост): `pub` ради ЖИВОГО пересчёта веса — снаряжение меняется и
/// после загрузки (подбор, торговля, drag&drop), а таблицы предметов у сцены живут весь
/// уровень ([`CharacterMovement`]'s own stale-snapshot note).
pub fn weigh_equipment_cell(
    name: &str,
    items: &ItemTables,
    sets: &ItemSets,
    carried_weight: &mut f32,
    unweighed_items: &mut Vec<String>,
) {
    match inventory::fill(name, sets, items) {
        ContainerContents::Filled(instantiated) => {
            for item in &instantiated.items {
                match item {
                    ItemInstance::Weapon { weapon, .. } => *carried_weight += weapon.weight,
                    ItemInstance::Armor(armor) => *carried_weight += armor.weight,
                    ItemInstance::Grenade(grenade) => *carried_weight += grenade.weight,
                    ItemInstance::Implant(equipment)
                    | ItemInstance::Camera(equipment)
                    | ItemInstance::Shield(equipment)
                    | ItemInstance::Scanner(equipment) => *carried_weight += equipment.weight,
                    ItemInstance::Medikit { equipment, .. } => *carried_weight += equipment.weight,
                    // `ammunition.txt` has no `weight` column at all (`logic::items`'s own module
                    // doc) -- unweighable regardless of how it resolved.
                    ItemInstance::Ammo { ammo, .. } => {
                        unweighed_items.push(format!("ammo({})", ammo.common.sys_name));
                    }
                    ItemInstance::Key(key_name) => {
                        unweighed_items.push(format!("key({key_name})"));
                    }
                    ItemInstance::Money(amount) => {
                        let amount = amount.map_or_else(String::new, |value| value.to_string());
                        unweighed_items.push(format!("money({amount})"));
                    }
                    ItemInstance::Info { category, key } => {
                        unweighed_items.push(format!("info({category:?},{key})"));
                    }
                }
            }
            for unresolved in &instantiated.unresolved {
                unweighed_items.push(format!("{}({})", unresolved.call, unresolved.name));
            }
        }
        ContainerContents::Empty => {
            // Only reachable for an empty `name` -- `character.items`'s own per-slot loop never
            // hands one in (an empty slot resolves to an empty `Vec`, so this body never runs),
            // kept here rather than `unreachable!()` since nothing about this function's own
            // signature forbids a caller from doing so.
        }
        ContainerContents::UnknownSet(set_name) => {
            // Not an `item_sets.txt` key at all -- fall back to a direct table lookup so a
            // hand-authored/modded raw `sys_name` still gets weight credit (measured: zero shipped
            // equipment cells take this path, see `character_movement`'s own doc).
            match items.kind_of(&set_name) {
                Some(ItemKind::Weapon) => {
                    *carried_weight += items
                        .weapons
                        .get(&set_name)
                        .map_or(0.0, |weapon| weapon.weight);
                }
                Some(ItemKind::Armor) => {
                    *carried_weight += items
                        .armors
                        .get(&set_name)
                        .map_or(0.0, |armor| armor.weight);
                }
                Some(ItemKind::Equipment) => {
                    *carried_weight += items
                        .equipment
                        .get(&set_name)
                        .map_or(0.0, |equipment| equipment.weight);
                }
                Some(ItemKind::Grenade) => {
                    *carried_weight += items
                        .grenades
                        .get(&set_name)
                        .map_or(0.0, |grenade| grenade.weight);
                }
                Some(ItemKind::Ammo) | None => {
                    unweighed_items.push(format!("unknown_set({set_name})"));
                }
            }
        }
        ContainerContents::UnparsedSet(set_name) => {
            unweighed_items.push(format!("unparsed_set({set_name})"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped `Scripts/pol/unit_inv.txt` values (task brief table / `unit_inv.rs`'s own
    /// corpus gate) — every arithmetic test below uses this, not ad hoc numbers, so a change to
    /// the module's own defaults cannot silently drift these tests apart from
    /// `tests/logic_movepoints.rs`'s real-file gate.
    fn shipped() -> UnitInv {
        UnitInv {
            hex_cost_factor1: 10.0,
            hex_cost_factor2: 1.2,
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: 1.31,
            hex_cost_crouch_factor: 2.0,
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
            movepoints_for_shipment: 0,
            movepoints_for_landing: 0,
            // M6 addition (`unit_inv.rs`): the 21 combat-math fields `mp_per_hex`/`turn_start_mp`
            // never read -- shipped values only, present here so this fixture keeps compiling.
            accuracy_common_factor: 1.0,
            accuracy_unit_factor: 1.2,
            accuracy_ammo_factor: 1.0,
            accuracy_distance_factor: 1.0,
            accuracy_distance_power: 1.1,
            accuracy_weapon_value: 1.01,
            accuracy_weapon_factor: 100.0,
            accuracy_sit_factor: 0.25,
            snapshot_accuracy_factor: 2.0,
            autoshot_accuracy_factor: 2.5,
            accuracy_fall_factor: 1.0,
            accuracy_min_scatter: 0.3,
            accuracy_max_scatter: 0.6,
            grenade_max_bounce: 1,
            grenade_throw_factor1: 7.0,
            grenade_throw_factor2: 0.07,
            grenade_throw_factor3: 10.0,
            grenade_throw_factor4: 10.0,
            grenade_accuracy_factor: 90.0,
            grenade_distance_factor: 3.3,
            explosion_damage_base: 70.0,
            damage_fall_off_factor: 10.0,
            blood: 1.0,
        }
    }

    // -----------------------------------------------------------------------------------------
    // mp_per_hex -- the task brief's own worked examples
    // -----------------------------------------------------------------------------------------

    #[test]
    fn dexterity_zero_costs_twelve_mp_walking_upright() {
        assert_eq!(
            mp_per_hex(0, Stance::SimpleStand, Gait::Walk, &shipped()),
            12
        );
    }

    #[test]
    fn hacker_dexterity_seventy_five_costs_four_mp_walking_upright() {
        assert_eq!(
            mp_per_hex(75, Stance::SimpleStand, Gait::Walk, &shipped()),
            4
        );
    }

    #[test]
    fn running_at_dexterity_seventy_five_costs_three_mp() {
        assert_eq!(
            mp_per_hex(75, Stance::SimpleStand, Gait::Run, &shipped()),
            3
        );
    }

    #[test]
    fn crouching_at_dexterity_seventy_five_costs_nine_mp() {
        assert_eq!(mp_per_hex(75, Stance::Crouch, Gait::Walk, &shipped()), 9);
    }

    #[test]
    fn crouching_and_running_at_dexterity_seventy_five_costs_six_mp() {
        assert_eq!(mp_per_hex(75, Stance::Crouch, Gait::Run, &shipped()), 6);
    }

    #[test]
    fn truncation_not_rounding_dexterity_seventy_one_costs_four_not_five() {
        // (1.2 - 71/100) * 10 = 4.9 -- rounding would give 5, the original truncates to 4
        // (`cvttss2si`). This is the test a `trunc -> round` mutation must fail.
        assert_eq!(
            mp_per_hex(71, Stance::SimpleStand, Gait::Walk, &shipped()),
            4
        );
    }

    #[test]
    fn the_minimum_cost_floor_is_exactly_one_mp_never_zero() {
        // A very high dexterity would otherwise drive the raw formula negative.
        assert_eq!(
            mp_per_hex(1000, Stance::SimpleStand, Gait::Walk, &shipped()),
            1
        );
    }

    /// Reconfirms, on the shipped `hex_cost_crouch_factor = 2.0`, that the crouch/run order is
    /// mathematically unobservable from `mp_per_hex`'s own return value (an exact power-of-two
    /// multiply commutes losslessly with a division in IEEE 754) -- see [`mp_per_hex`]'s own doc.
    /// This does not mean the SOURCE order is untested: see the next test for that.
    #[test]
    fn on_the_shipped_crouch_factor_the_order_never_changes_the_truncated_result() {
        let inv = shipped();
        for dexterity in 0..300 {
            let crouch_then_run = {
                let mut cost = (inv.hex_cost_factor2 - dexterity as f32 / inv.hex_cost_factor3)
                    * inv.hex_cost_factor1;
                cost *= inv.hex_cost_crouch_factor;
                cost /= inv.hex_cost_run_factor;
                if cost < 1.0 {
                    cost = 1.0;
                }
                cost as i32
            };
            let run_then_crouch = {
                let mut cost = (inv.hex_cost_factor2 - dexterity as f32 / inv.hex_cost_factor3)
                    * inv.hex_cost_factor1;
                cost /= inv.hex_cost_run_factor;
                cost *= inv.hex_cost_crouch_factor;
                if cost < 1.0 {
                    cost = 1.0;
                }
                cost as i32
            };
            assert_eq!(
                crouch_then_run, run_then_crouch,
                "dexterity {dexterity}: shipped crouch_factor=2.0 must make order unobservable"
            );
            // And both must agree with the real function, pinning it to the crouch-first order.
            assert_eq!(
                mp_per_hex(dexterity, Stance::Crouch, Gait::Run, &inv),
                crouch_then_run
            );
        }
    }

    /// A SYNTHETIC (non-shipped) `UnitInv`, deliberately chosen (see
    /// `derive_a_crouch_run_order_divergence` below for the in-repo search that finds triples like
    /// this one from scratch) so that crouch-first-then-run and run-first-then-crouch land on
    /// OPPOSITE sides of an integer boundary in `f32` -- something the real
    /// `hex_cost_crouch_factor = 2.0` can never do (previous test). This is the one test that
    /// genuinely fails if [`mp_per_hex`]'s two statements are swapped in the SOURCE, proving the
    /// implementation really does crouch-multiply before run-divide, not merely that it produces
    /// numbers compatible with either order on real data.
    #[test]
    fn hex_cost_order_is_literally_crouch_then_run_for_factors_where_it_is_observable() {
        let inv = UnitInv {
            hex_cost_factor1: 1.0,
            // dexterity is pinned to 0 below, so only hex_cost_factor2 controls the base cost.
            hex_cost_factor2: f32::from_bits(0x4168_69e8), // 14.525856...
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: f32::from_bits(0x4078_9502), // 3.884094...
            hex_cost_crouch_factor: f32::from_bits(0x402b_2178), // 2.673917...
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
            movepoints_for_shipment: 0,
            movepoints_for_landing: 0,
            // M6 addition (`unit_inv.rs`): the 21 combat-math fields `mp_per_hex` never reads --
            // shipped values only, present here so this fixture keeps compiling.
            accuracy_common_factor: 1.0,
            accuracy_unit_factor: 1.2,
            accuracy_ammo_factor: 1.0,
            accuracy_distance_factor: 1.0,
            accuracy_distance_power: 1.1,
            accuracy_weapon_value: 1.01,
            accuracy_weapon_factor: 100.0,
            accuracy_sit_factor: 0.25,
            snapshot_accuracy_factor: 2.0,
            autoshot_accuracy_factor: 2.5,
            accuracy_fall_factor: 1.0,
            accuracy_min_scatter: 0.3,
            accuracy_max_scatter: 0.6,
            grenade_max_bounce: 1,
            grenade_throw_factor1: 7.0,
            grenade_throw_factor2: 0.07,
            grenade_throw_factor3: 10.0,
            grenade_throw_factor4: 10.0,
            grenade_accuracy_factor: 90.0,
            grenade_distance_factor: 3.3,
            explosion_damage_base: 70.0,
            damage_fall_off_factor: 10.0,
            blood: 1.0,
        };
        // Crouch-then-run (the spec's own order, and this function's): trunc(10.0) = 10.
        assert_eq!(mp_per_hex(0, Stance::Crouch, Gait::Run, &inv), 10);
        // The reverse order, computed by hand, truncates to 9 instead -- a real, reproducible
        // divergence a source-level order swap would introduce.
        let run_then_crouch = {
            let mut cost = inv.hex_cost_factor2;
            cost /= inv.hex_cost_run_factor;
            cost *= inv.hex_cost_crouch_factor;
            cost as i32
        };
        assert_eq!(run_then_crouch, 9);
    }

    /// Reproduces, IN THIS REPO (not an external, unreproducible script), the search that finds
    /// bit patterns like the ones hardcoded in the previous test: for random `(crouch, run)` factor
    /// pairs, solve for a `base` cost landing near an exact integer multiple, then perturb it by a
    /// few `f32` ULPs and check whether crouch-then-run and run-first-then-crouch round to
    /// different integers there. `#[ignore]`d because it is a slow, unindexed local search not
    /// meant to run on every `cargo test`; run explicitly with `cargo test -p kdgame --lib
    /// derive_a_crouch_run_order_divergence -- --ignored --nocapture` to watch it find one (or
    /// several) from scratch and print the winning bit patterns.
    #[test]
    #[ignore = "slow illustrative derivation, not a regression gate -- see its own doc"]
    fn derive_a_crouch_run_order_divergence() {
        use super::super::rng::Lehmer;
        let mut rng = Lehmer::new(1);
        let mut found: Option<(f32, f32, f32, i32, i32)> = None;
        'search: for _ in 0..20_000 {
            let crouch = 1.01 + rng.next_f32() * 4.0;
            let run = 1.01 + rng.next_f32() * 4.0;
            for n in 1i64..50 {
                #[allow(clippy::cast_precision_loss)] // `n` is always < 50, exact in `f64`.
                let n_f64 = n as f64;
                let base_center = (n_f64 * f64::from(run) / f64::from(crouch)) as f32;
                let bits = i64::from(base_center.to_bits());
                for delta in -4..=4i64 {
                    let candidate_bits = u32::try_from(bits + delta).unwrap_or(0);
                    let candidate = f32::from_bits(candidate_bits);
                    let crouch_then_run = {
                        let mut cost = candidate * crouch;
                        cost /= run;
                        cost as i32
                    };
                    let run_then_crouch = {
                        let mut cost = candidate / run;
                        cost *= crouch;
                        cost as i32
                    };
                    if crouch_then_run != run_then_crouch {
                        found = Some((candidate, crouch, run, crouch_then_run, run_then_crouch));
                        break 'search;
                    }
                }
            }
        }
        let (base, crouch, run, a, b) =
            found.expect("a divergent triple must exist somewhere in this search space");
        eprintln!(
            "derived divergence: base={base} (bits {:#010x}) crouch={crouch} (bits {:#010x}) \
             run={run} (bits {:#010x}) crouch-then-run={a} run-then-crouch={b}",
            base.to_bits(),
            crouch.to_bits(),
            run.to_bits(),
        );
        assert_ne!(a, b);
    }

    // -----------------------------------------------------------------------------------------
    // turn_start_mp
    // -----------------------------------------------------------------------------------------

    #[test]
    fn player_hacker_strength_forty_no_weight_starts_at_sixty_mp() {
        assert_eq!(turn_start_mp(40, 0, 0.0, &shipped()), 60);
    }

    #[test]
    fn carried_weight_reduces_turn_start_mp() {
        // 40 * 1.5 - 10 * 1.1 = 60 - 11 = 49
        assert_eq!(turn_start_mp(40, 0, 10.0, &shipped()), 49);
    }

    #[test]
    fn a_strength_bonus_is_added_before_the_multiply() {
        // (40 + 20) * 1.5 = 90
        assert_eq!(turn_start_mp(40, 20, 0.0, &shipped()), 90);
    }

    #[test]
    fn turn_start_mp_never_goes_negative() {
        assert_eq!(turn_start_mp(1, 0, 1000.0, &shipped()), 0);
    }

    // -----------------------------------------------------------------------------------------
    // M9: vehicles -- `sub_57F2C0` / `sub_581B00`

    /// `4 - dexterity / 25`, INTEGER division, clamped at ONE. The shipped `tech.txt` dexterities
    /// (`40`, `60`, `70`) are pinned by hand, and both sides of the clamp are exercised.
    #[test]
    fn a_vehicle_pays_four_minus_dexterity_over_twenty_five_per_hex() {
        assert_eq!(vehicle_mp_per_hex(0), 4);
        // Integer division truncates: `24 / 25 == 0`, so a whole band of dexterities pays `4`.
        assert_eq!(vehicle_mp_per_hex(24), 4);
        assert_eq!(vehicle_mp_per_hex(25), 3);
        // cyber_spider
        assert_eq!(vehicle_mp_per_hex(40), 3);
        // patrol_drone, guard_drone, guard_bot
        assert_eq!(vehicle_mp_per_hex(60), 2);
        // gem
        assert_eq!(vehicle_mp_per_hex(70), 2);
        // The clamp is at ONE, not zero: without it a dexterity of 100 would divide by zero in
        // `hex_budget` (or hand out an infinite range).
        assert_eq!(vehicle_mp_per_hex(100), 1);
        assert_eq!(vehicle_mp_per_hex(1000), 1);
        assert_ne!(vehicle_mp_per_hex(100), 0);
    }

    /// A vehicle's move points come from the table, and none of the human terms apply.
    #[test]
    fn a_vehicle_takes_its_move_points_from_the_table_and_is_never_overloaded() {
        use crate::logic::people::TechInfo;

        let mut people = PeopleTables::default();
        people.tech.insert(
            "patrol_drone".to_owned(),
            TechInfo {
                sys_name: "patrol_drone".to_owned(),
                movepoints: 40,
                dexterity: 60,
                ..TechInfo::default()
            },
        );

        let movement = vehicle_movement("patrol_drone", &people).expect("a tech row");
        assert_eq!(movement.turn_start_mp, 40, "straight out of `movepoints`");
        assert_eq!(movement.mp_per_hex, 2);
        assert!(!movement.overloaded, "a vehicle carries nothing");
        assert_eq!(movement.carried_weight, 0.0);
        // 40 MP at 2 per hex is twenty hexes -- the number `sub_581B00` computes.
        assert_eq!(
            hex_budget(movement.turn_start_mp, movement.mp_per_hex, false),
            20
        );

        // A `people.txt` name must NOT resolve here, or the two paths would fight over a body.
        assert!(vehicle_movement("player", &people).is_none());
    }

    /// M9: a vehicle's weapon is its `tech.txt` row. Pinned on the three shipped shapes, because
    /// each one breaks a different single-column test.
    #[test]
    fn a_vehicle_is_armed_by_its_table_row_not_by_an_inventory() {
        use crate::logic::items::DamageType;
        use crate::logic::people::{TechDamage, TechInfo};

        let row = |basic: i32, additional: i32, range: f32| TechInfo {
            basic_damage: TechDamage {
                amount: basic,
                damage_type: DamageType::Strike,
            },
            additional_damage: TechDamage {
                amount: additional,
                damage_type: DamageType::Shock,
            },
            range,
            ..TechInfo::default()
        };

        // `patrol_drone`: NO basic damage, 41 shock in the ADDITIONAL column, range 5.5. A test
        // that only read `basic_damage` would call this drone unarmed.
        assert!(row(0, 41, 5.5).is_armed());
        // `cyber_spider`: 12 strike at range 26.
        assert!(row(12, 0, 26.0).is_armed());
        // `armored_vechicle`: zeroes everywhere -- genuinely unarmed, and its `ai.txt` row says
        // `fixedtech`, so standing still is the engine's intent, not a port failure.
        assert!(!row(0, 0, 0.0).is_armed());
        // Range without a gun, and a gun without range, are both unarmed: neither column alone
        // decides it.
        assert!(!row(0, 0, 26.0).is_armed());
        assert!(!row(12, 0, 0.0).is_armed());
    }

    // -----------------------------------------------------------------------------------------
    // max_weight / is_overloaded
    // -----------------------------------------------------------------------------------------

    #[test]
    fn max_weight_divides_strength_by_the_factor() {
        assert_eq!(max_weight(40, 0, &shipped()), 16.0);
    }

    /// `sub_516B20` sums `[+0x54] + [+0x2C]` before dividing, exactly as `sub_5165F0` does for
    /// turn-start MP. The port summed only one of them until the emulator oracle caught it, so a
    /// strength implant SHRANK nothing and the body was called overloaded on weight it could
    /// actually carry. The `assert_ne!` pins the rejected reading: dropping the bonus.
    #[test]
    fn the_strength_bonus_raises_the_carry_limit_exactly_like_it_raises_turn_mp() {
        let inv = shipped();
        assert_eq!(max_weight(40, 10, &inv), 20.0);
        assert_ne!(
            max_weight(40, 10, &inv),
            max_weight(40, 0, &inv),
            "the bonus term must reach the limit, not be dropped"
        );
        // and the consequence the oracle actually measured: no false overload.
        assert!(!is_overloaded(18.0, 40, 10, &inv));
        assert!(
            is_overloaded(18.0, 40, 0, &inv),
            "without the bonus the same weight WOULD read as overloaded"
        );
    }

    #[test]
    fn overload_is_a_strict_greater_than_not_greater_or_equal() {
        let inv = shipped();
        assert!(
            !is_overloaded(16.0, 40, 0, &inv),
            "exactly at the limit is not overloaded"
        );
        assert!(is_overloaded(16.01, 40, 0, &inv));
    }

    // -----------------------------------------------------------------------------------------
    // hex_budget
    // -----------------------------------------------------------------------------------------

    #[test]
    fn hex_budget_floors_rather_than_rounds() {
        assert_eq!(hex_budget(59, 12, false), 4); // 59/12 = 4.91...
    }

    #[test]
    fn hex_budget_is_zero_at_zero_mp() {
        assert_eq!(hex_budget(0, 12, false), 0);
    }

    #[test]
    fn hex_budget_is_zero_when_mp_per_hex_is_non_positive() {
        // Defensive: a real mp_per_hex is always >= 1, but this must not divide by zero/panic.
        assert_eq!(hex_budget(50, 0, false), 0);
    }

    /// `sub_581A90` tests carried weight against `max_weight` BEFORE it divides anything, and
    /// returns `0` when it loses -- an overloaded body's move budget is zero however much MP it is
    /// holding, which is what stops it walking at all (`sub_5BB8B0`'s first-step gate,
    /// `super::super::movement::MovingBody::start`).
    #[test]
    fn hex_budget_is_zero_for_an_overloaded_body_however_much_mp_it_has() {
        assert_eq!(
            hex_budget(999, 1, false),
            999,
            "the same body, not overloaded, has a huge budget"
        );
        assert_eq!(hex_budget(999, 1, true), 0);
    }

    // -----------------------------------------------------------------------------------------
    // spend_mp -- `sub_518DF0`
    // -----------------------------------------------------------------------------------------

    #[test]
    fn spend_mp_subtracts_the_price_from_the_live_balance() {
        assert_eq!(spend_mp(14, 4, true), 10);
    }

    #[test]
    fn spend_mp_clamps_at_zero_rather_than_going_negative() {
        // `sub_518DF0`: `v5 = 0; if (delta + *(this+3) > 0) v5 = delta + *(this+3);`
        assert_eq!(spend_mp(2, 4, true), 0);
    }

    #[test]
    fn spend_mp_is_a_no_op_out_of_combat() {
        // `sub_518DF0`'s `if (sub_5C3800() != 0) return;` -- out of combat NOTHING is deducted, and
        // the balance is handed back untouched rather than clamped/zeroed.
        assert_eq!(spend_mp(14, 4, false), 14);
        assert_eq!(spend_mp(2, 4, false), 2);
    }

    #[test]
    fn spend_mp_takes_any_cost_not_just_a_per_hex_one() {
        // The single deduction seam every future MP source plugs into (this function's own doc):
        // a 45-degree turn (`turn_cost`) and a `use` both go through the SAME call.
        let after_turn = spend_mp(
            14,
            turn_cost(0.0, std::f32::consts::FRAC_PI_4, &shipped()) as i32,
            true,
        );
        assert_eq!(after_turn, 13, "one 45-degree turn costs exactly 1 MP");
        assert_eq!(spend_mp(after_turn, 3, true), 10, "a `use` costs 3 MP");
    }

    // -----------------------------------------------------------------------------------------
    // route_cost
    // -----------------------------------------------------------------------------------------

    #[test]
    fn route_cost_is_hexes_times_mp_per_hex_when_affordable() {
        assert_eq!(route_cost(3, 4, 100, true, false), 12);
    }

    #[test]
    fn route_cost_reports_a_negative_shortfall_not_a_clamped_zero() {
        // 5 hexes * 4 mp = 20, only 12 mp available -> shortfall of -8, not 0.
        let cost = route_cost(5, 4, 12, true, false);
        assert_eq!(cost, -8, "must report the exact shortfall, not clamp to 0");
        assert!(cost < 0);
    }

    #[test]
    fn route_cost_ignores_the_shortfall_rule_when_accounting_is_disabled() {
        // Same numbers as the shortfall test, but accounting off -> full price shown regardless.
        assert_eq!(route_cost(5, 4, 12, false, false), 20);
    }

    #[test]
    fn route_cost_is_zero_when_overloaded_regardless_of_hexes_or_mp() {
        assert_eq!(route_cost(5, 4, 1000, true, true), 0);
    }

    #[test]
    fn route_cost_at_exactly_the_available_mp_is_not_a_shortfall() {
        // cost == current_mp is not `cost > current_mp`, so this must be the plain price.
        assert_eq!(route_cost(3, 4, 12, true, false), 12);
    }

    // -----------------------------------------------------------------------------------------
    // turn_cost -- derived from the formula, NOT copied from unverified example numbers (see the
    // M5.5a task report for the numeric mismatch this caught in the task brief's own examples)
    // -----------------------------------------------------------------------------------------

    fn deg(degrees: f32) -> f32 {
        degrees.to_radians()
    }

    #[test]
    fn forty_five_degrees_costs_exactly_one_mp() {
        assert_eq!(turn_cost(0.0, deg(45.0), &shipped()), 1);
    }

    #[test]
    fn ninety_degrees_costs_two_mp_not_one() {
        // ceil(90 / 45) = 2 -- the task brief's own "90 -> 1" example does not match its own
        // formula at threshold pi/4; this is the derived, correct value (see module report).
        assert_eq!(turn_cost(0.0, deg(90.0), &shipped()), 2);
    }

    #[test]
    fn ninety_one_degrees_costs_three_mp() {
        assert_eq!(turn_cost(0.0, deg(91.0), &shipped()), 3);
    }

    #[test]
    fn one_hundred_eighty_degrees_costs_four_mp_the_documented_maximum() {
        assert_eq!(turn_cost(0.0, deg(180.0), &shipped()), 4);
    }

    #[test]
    fn a_full_circle_costs_eight_mp_across_two_half_turns() {
        let inv = shipped();
        let first = turn_cost(0.0, deg(180.0), &inv);
        let second = turn_cost(deg(180.0), deg(360.0), &inv);
        assert_eq!(first + second, 8);
    }

    #[test]
    fn a_single_call_spanning_a_full_circle_reduces_to_zero_not_eight() {
        // Turning "all the way around" faces the same direction as not turning at all -- a single
        // call sees delta fold to 0, not 8. The "polnyj krug 8 MP" fact is about TWO chained calls
        // (previous test), never one.
        assert_eq!(turn_cost(0.0, deg(360.0), &shipped()), 0);
    }

    #[test]
    fn turning_zero_degrees_costs_nothing() {
        assert_eq!(turn_cost(deg(10.0), deg(10.0), &shipped()), 0);
    }

    #[test]
    fn turn_cost_wraps_the_short_way_around_zero() {
        // 350 degrees to 10 degrees is a 20-degree turn the short way, not 340.
        assert_eq!(turn_cost(deg(350.0), deg(10.0), &shipped()), 1);
    }

    #[test]
    fn turn_cost_threshold_is_pi_over_four_not_pi_over_two() {
        // The mutation this catches: mixing up unit_inv's pi/360 constant for pi/180 would halve
        // the number of MP-steps per degree, turning this 90-degree turn's cost from 2 into 1.
        let mut mutated = shipped();
        // Simulate the pi/180 mistake directly: a threshold of pi/2 (90 degrees) instead of pi/4.
        mutated.turn_angle_for_1mp = 180.0; // 180 * (pi/360) = pi/2 -- the buggy pi/180 threshold
        assert_eq!(turn_cost(0.0, deg(90.0), &shipped()), 2);
        assert_eq!(
            turn_cost(0.0, deg(90.0), &mutated),
            1,
            "sanity: this alternate threshold really does give a different answer"
        );
    }

    // -----------------------------------------------------------------------------------------
    // stance_change_cost
    // -----------------------------------------------------------------------------------------

    #[test]
    fn simple_stand_to_guard_stand_is_free() {
        assert_eq!(
            stance_change_cost(Stance::SimpleStand, Stance::GuardStand, &shipped()),
            0
        );
        assert_eq!(
            stance_change_cost(Stance::GuardStand, Stance::SimpleStand, &shipped()),
            0
        );
    }

    #[test]
    fn standing_to_crouching_costs_seven_mp_either_direction() {
        assert_eq!(
            stance_change_cost(Stance::SimpleStand, Stance::Crouch, &shipped()),
            7
        );
        assert_eq!(
            stance_change_cost(Stance::Crouch, Stance::GuardStand, &shipped()),
            7
        );
    }

    #[test]
    fn the_same_stance_costs_nothing() {
        assert_eq!(
            stance_change_cost(Stance::Crouch, Stance::Crouch, &shipped()),
            0
        );
    }

    // -----------------------------------------------------------------------------------------
    // set_stance / can_crouch -- `sub_545FC0` with its `sub_527F40` pre-check
    // -----------------------------------------------------------------------------------------

    #[test]
    fn crouching_from_standing_bills_exactly_mps_for_pose_change() {
        let change = set_stance(
            Stance::SimpleStand,
            Stance::Crouch,
            Some(100),
            true,
            &shipped(),
        );
        assert_eq!(
            change,
            StanceChange {
                stance: Stance::Crouch,
                changed: true,
                cost: 7,
                refused: None,
            }
        );
    }

    #[test]
    fn standing_up_from_a_crouch_bills_the_same_seven_mp() {
        let change = set_stance(
            Stance::Crouch,
            Stance::SimpleStand,
            Some(100),
            true,
            &shipped(),
        );
        assert_eq!(change.stance, Stance::SimpleStand);
        assert!(change.changed);
        assert_eq!(change.cost, 7);
    }

    #[test]
    fn asking_for_the_stance_a_body_is_already_in_is_free_and_is_not_a_change() {
        let change = set_stance(Stance::Crouch, Stance::Crouch, Some(100), true, &shipped());
        assert_eq!(
            change,
            StanceChange {
                stance: Stance::Crouch,
                changed: false,
                cost: 0,
                // NOT a refusal: the body is already crouching, which is what was asked for.
                refused: None,
            }
        );
    }

    #[test]
    fn crossing_between_the_two_standing_sub_modes_changes_the_field_but_costs_nothing() {
        let change = set_stance(
            Stance::SimpleStand,
            Stance::GuardStand,
            // Deliberately BELOW `mps_for_pose_change`: a free change must never meet the
            // `sub_527F40` gate at all.
            Some(0),
            true,
            &shipped(),
        );
        assert_eq!(change.stance, Stance::GuardStand);
        assert!(change.changed);
        assert_eq!(change.cost, 0);
        assert_eq!(change.refused, None);
    }

    #[test]
    fn a_body_that_cannot_afford_seven_mp_does_not_change_stance_at_all() {
        for mp in 0..7 {
            let change = set_stance(
                Stance::SimpleStand,
                Stance::Crouch,
                Some(mp),
                true,
                &shipped(),
            );
            assert_eq!(
                change,
                StanceChange {
                    // The stance STAYS -- `sub_545FC0` is never entered, unlike `set_gait`'s
                    // refuse-by-substitution.
                    stance: Stance::SimpleStand,
                    changed: false,
                    cost: 0,
                    refused: Some(StanceRefusal::NotEnoughMovePoints),
                },
                "{mp} MP must not buy a 7-MP pose change"
            );
        }
        // Exactly `mps_for_pose_change` is enough: `sub_527F40` tests `mp >= 7`, not `mp > 7`.
        let change = set_stance(
            Stance::SimpleStand,
            Stance::Crouch,
            Some(7),
            true,
            &shipped(),
        );
        assert!(change.changed);
        assert_eq!(change.cost, 7);
    }

    #[test]
    fn the_refusal_carries_sub_527f40s_own_reason_code_three() {
        assert_eq!(
            StanceRefusal::NotEnoughMovePoints.reason_code(),
            Some(StanceRefusal::REASON_NOT_ENOUGH_MP)
        );
        assert_eq!(StanceRefusal::REASON_NOT_ENOUGH_MP, 3);
        // The scuba veto is the button's `enabled` state in the original, not a coded refusal.
        assert_eq!(StanceRefusal::SuitForbidsCrouching.reason_code(), None);
    }

    #[test]
    fn a_scuba_suit_forbids_crouching_but_never_standing_up() {
        assert!(!can_crouch(true));
        assert!(can_crouch(false));
        let refused = set_stance(
            Stance::SimpleStand,
            Stance::Crouch,
            Some(100),
            false,
            &shipped(),
        );
        assert_eq!(
            refused,
            StanceChange {
                stance: Stance::SimpleStand,
                changed: false,
                cost: 0,
                refused: Some(StanceRefusal::SuitForbidsCrouching),
            }
        );
        // `canCrouch` gates the CROUCH direction only -- a suited body that somehow got crouched
        // (a script, a save) must still be able to stand back up.
        let allowed = set_stance(
            Stance::Crouch,
            Stance::SimpleStand,
            Some(100),
            false,
            &shipped(),
        );
        assert!(allowed.changed);
        assert_eq!(allowed.cost, 7);
    }

    #[test]
    fn the_mp_gate_is_checked_before_the_scuba_veto() {
        // Both would refuse; the ORDER matters for which reason the caller reports. `sub_527F40`
        // runs in the BUTTON HANDLER, before `sub_545FC0` is entered at all, while `sub_514AF0`
        // sits inside `sub_545FC0`'s crouch branch -- so a suited body that is also too poor is
        // refused with code 3 (`aiu_no_mps`). An earlier revision of this file had the two the
        // other way round and asserted it.
        let change = set_stance(
            Stance::SimpleStand,
            Stance::Crouch,
            Some(0),
            false,
            &shipped(),
        );
        assert_eq!(change.refused, Some(StanceRefusal::NotEnoughMovePoints));
        // With the balance cleared, the suit is what refuses.
        let change = set_stance(
            Stance::SimpleStand,
            Stance::Crouch,
            Some(7),
            false,
            &shipped(),
        );
        assert_eq!(change.refused, Some(StanceRefusal::SuitForbidsCrouching));
    }

    #[test]
    fn a_body_this_port_keeps_no_balance_for_is_not_gated() {
        // `None` is "no balance exists to compare against" (a vehicle, a trader), not "a balance
        // of zero" -- reading it as zero refused every such body while `set_gait` wrote its field.
        let change = set_stance(Stance::SimpleStand, Stance::Crouch, None, true, &shipped());
        assert!(change.changed);
        assert_eq!(change.stance, Stance::Crouch);
        // The price is still REPORTED; the caller has no field to deduct it from.
        assert_eq!(change.cost, 7);
        assert_eq!(change.refused, None);
    }

    // -----------------------------------------------------------------------------------------
    // character_movement
    // -----------------------------------------------------------------------------------------

    fn person(sys_name: &str, strength: i32, dexterity: i32) -> super::super::people::PersonInfo {
        use super::super::people::PersonRole;
        super::super::people::PersonInfo {
            sys_name: sys_name.to_owned(),
            name: sys_name.to_owned(),
            role: PersonRole::Hero,
            health: 100,
            strength,
            dexterity,
            reaction: 0,
            accuracy: 0,
            morale: 0,
            wisdom: 0,
            mechanics: 0,
            sight_radius: 0,
            sight_angle: 0,
            experience: 0,
            flame_res: 0,
            electric_res: 0,
            shock_res: 0,
            base_levelup: 0,
            levelup_rise: 0,
            fibre: 0.0,
            force: "player".to_owned(),
            description: None,
            animations: String::new(),
            skin: String::new(),
            suits: [String::new(), String::new(), String::new(), String::new()],
            scuba: None,
            danger_points: 0,
            shot_bones: Vec::new(),
            view_bone: String::new(),
            rank: 0,
            cannot_dismiss: false,
            can_swap: false,
            can_use_scuba: false,
        }
    }

    fn placed(person: &str, items: Vec<(&'static str, Vec<String>)>) -> PlacedCharacter {
        PlacedCharacter {
            person: person.to_owned(),
            section: super::super::spawn::Section::People,
            hex: 0,
            position: [0.0; 3],
            facing_degrees: 0.0,
            team: "player".to_owned(),
            label: String::new(),
            zone: String::new(),
            record: 1,
            items,
        }
    }

    fn common(sys_name: &str) -> super::super::items::ItemCommon {
        super::super::items::ItemCommon {
            sys_name: sys_name.to_owned(),
            name: sys_name.to_owned(),
            basic_cost: 0,
            item_model: String::new(),
            item_shader: String::new(),
            item_width: 0,
            item_height: 0,
            description: String::new(),
        }
    }

    /// Standard fixture item tables: a weapon (`du`, weight `0.4`), an armour piece (`light_armor`,
    /// weight `2.5`) and an ammunition record (`du_shell`, no `weight` column at all -- matching
    /// the real `ammunition.txt` shape).
    fn fixture_items() -> ItemTables {
        use super::super::items::{AmmoInfo, ArmorInfo, DamageType, WeaponInfo};
        let mut items = ItemTables::default();
        items.weapons.insert(
            "du".to_owned(),
            WeaponInfo {
                common: common("du"),
                weight: 0.4,
                min_rank: 0,
                hold_type: String::new(),
                strength: 0,
                wisdom: 0,
                caliber: 0.0,
                qty_in_aim_shot: 0,
                qty_in_auto_shot: 0,
                mp_to_shot: 0,
                mp_to_reload: 0,
                basic_damage: 0,
                additional_damage: 0,
                basic_damage_type: DamageType::None,
                additional_damage_type: DamageType::None,
                range: 0,
                basic_quality: 0,
                basic_accuracy_percent: 0,
                shot_sound: String::new(),
                autoshot_sound: String::new(),
                ammo_load_sound: String::new(),
                hold_model: String::new(),
                flash_effect_name: String::new(),
                barrel: None,
                shell: None,
                max_scatter: 0,
            },
        );
        items.armors.insert(
            "light_armor".to_owned(),
            ArmorInfo {
                common: common("light_armor"),
                weight: 2.5,
                min_rank: 0,
                armor_type: String::new(),
                strength: 0,
                slots: 0,
                body: 1.0,
                legs: 1.0,
                hands: 1.0,
                head: 1.0,
                rear_amplify: 1.0,
                mp_to_activate: 0,
                suit: String::new(),
            },
        );
        items.ammunition.insert(
            "du_shell".to_owned(),
            AmmoInfo {
                common: common("du_shell"),
                caliber: 0.0,
                shells_effect: String::new(),
                basic_damage: 0,
                additional_damage: 0,
                basic_damage_type: DamageType::None,
                additional_damage_type: DamageType::None,
                range: 0,
                falloff_level: 0,
                damage_falloff: 0,
                basic_quality: 0,
                damage_radius: 0.0,
                trace_effect: String::new(),
                hit_effect: String::new(),
            },
        );
        items
    }

    /// Builds an [`ItemSets`] from literal `item_sets.txt` rows -- the shape a `Scripts/Spawn/`
    /// equipment cell actually names (`character_movement`'s own doc): `du_set` a weapon preloaded
    /// with ammo, `armor_set` an armour piece, `mixed_set` an ammo/key/money-only pile (nothing
    /// weighable at all), `broken_set` a row the ORIGINAL itself cannot parse either (the real
    /// shape of `set_body`/`set_knee_left`, `logic::item_sets`'s own module doc).
    fn fixture_sets() -> ItemSets {
        let table = crate::logic::table::Table::parse(
            "item_sets.txt",
            "sys_name\tcontent\tcaliber\tdescription\r\n\
             du_set\tweapon(du, du_shell, 10)\t\t\r\n\
             armor_set\tarmor(light_armor)\t\t\r\n\
             mixed_set\tammo(du_shell, 20) key(old_key) money(500)\t\t\r\n\
             broken_set\tequip(medic_toolkit)\t\t\r\n"
                .as_bytes(),
        )
        .expect("parse");
        ItemSets::from_table(&table)
    }

    #[test]
    fn character_movement_expands_equipment_cells_through_item_sets_not_bare_sys_names() {
        let mut people = PeopleTables::default();
        people
            .people
            .insert("hacker".to_owned(), person("hacker", 40, 75));
        let items = fixture_items();
        let sets = fixture_sets();

        // Every cell here is an `item_sets.txt` KEY (`du_set`, `armor_set`, `mixed_set`), matching
        // the real shape a `Scripts/Spawn/*.txt` equipment cell has -- NOT the raw `sys_name`s
        // (`du`, `light_armor`) the pre-fix version of this test (and this function) used.
        let body = placed(
            "hacker",
            vec![
                ("hands", vec!["du_set".to_owned()]),
                ("body", vec!["armor_set".to_owned()]),
                ("implants", vec!["mixed_set".to_owned()]),
            ],
        );

        let movement = character_movement(
            &body,
            &people,
            &items,
            &sets,
            &shipped(),
            Stance::SimpleStand,
            Gait::Walk,
            0,
        )
        .expect("hacker resolves against people.txt");

        // `du_set` expands to the WEAPON `du` (weight 0.4) plus its preloaded ammo (no weight);
        // `armor_set` expands to `light_armor` (weight 2.5); `mixed_set` is entirely unweighable.
        assert_eq!(movement.carried_weight, 0.4 + 2.5);
        assert_eq!(
            movement.unweighed_items,
            ["ammo(du_shell)", "key(old_key)", "money(500)"]
        );
        assert_eq!(movement.mp_per_hex, 4); // dexterity 75, walking upright
        assert_eq!(movement.dexterity, 75);
        assert_eq!(movement.strength, 40);
    }

    #[test]
    fn character_movement_falls_back_to_a_bare_sys_name_when_the_cell_is_not_a_set_key() {
        // A hand-authored/modded cell naming a raw `weapons.txt` sys_name directly, not an
        // `item_sets.txt` key -- measured to be zero shipped equipment cells (`character_movement`'s
        // own doc), but this fallback path must still weigh it, not silently drop it.
        let mut people = PeopleTables::default();
        people
            .people
            .insert("hacker".to_owned(), person("hacker", 40, 75));
        let items = fixture_items();
        let sets = fixture_sets(); // does not carry a "du" row -- only "du_set" does.

        let body = placed("hacker", vec![("hands", vec!["du".to_owned()])]);
        let movement = character_movement(
            &body,
            &people,
            &items,
            &sets,
            &shipped(),
            Stance::SimpleStand,
            Gait::Walk,
            0,
        )
        .expect("hacker resolves against people.txt");

        assert_eq!(movement.carried_weight, 0.4);
        assert!(movement.unweighed_items.is_empty());
    }

    #[test]
    fn character_movement_diagnoses_an_unparsed_set_and_an_unknown_one() {
        let mut people = PeopleTables::default();
        people
            .people
            .insert("hacker".to_owned(), person("hacker", 40, 75));
        let items = fixture_items();
        let sets = fixture_sets();

        let body = placed(
            "hacker",
            vec![(
                "implants",
                vec!["broken_set".to_owned(), "does_not_exist".to_owned()],
            )],
        );
        let movement = character_movement(
            &body,
            &people,
            &items,
            &sets,
            &shipped(),
            Stance::SimpleStand,
            Gait::Walk,
            0,
        )
        .expect("hacker resolves against people.txt");

        assert_eq!(movement.carried_weight, 0.0);
        assert_eq!(
            movement.unweighed_items,
            ["unparsed_set(broken_set)", "unknown_set(does_not_exist)"]
        );
    }

    // -----------------------------------------------------------------------------------------
    // can_run / set_gait / wears_scuba -- `sub_514A70` and `sub_545F70`
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_body_with_a_run_clip_and_no_scuba_may_run() {
        assert!(can_run(false, WeaponClass::Pistol, 1));
    }

    #[test]
    fn an_empty_run_cell_vetoes_running() {
        // The 10 shipped species with no `Run` row at all, and every `-` cell in one that has it.
        assert!(!can_run(false, WeaponClass::Pistol, 0));
    }

    #[test]
    fn scuba_vetoes_running_even_with_a_run_clip_available() {
        // `sub_514A70`'s FIRST test, and the only one `canCrouch` (`sub_514AF0`) shares.
        assert!(!can_run(true, WeaponClass::Pistol, 3));
    }

    #[test]
    fn autocannon_and_rocket_veto_running_even_where_the_clip_exists() {
        // `big_rat.txt`'s own `Simple Stand`/`Autocannon`/`Run` cell IS filled -- the class term is
        // the only thing that keeps this port agreeing with `sub_514A70` there (this function's own
        // doc). A mutation dropping the class term passes every other test in this module.
        assert!(!can_run(false, WeaponClass::Autocannon, 3));
        assert!(!can_run(false, WeaponClass::Rocket, 3));
        // ...and `Cannon` is NOT in that list: `sub_514A70` tests only 4 and 5.
        assert!(can_run(false, WeaponClass::Cannon, 3));
    }

    #[test]
    fn requesting_run_when_it_is_vetoed_yields_a_walk_not_a_refusal() {
        // `sub_545F70`: `result = 2` and the field IS written -- the caller gets a walking body,
        // never an error.
        let change = set_gait(Gait::Walk, Gait::Run, false);
        assert_eq!(change.gait, Gait::Walk);
        assert!(!change.changed, "walking body asked to run stays walking");
        assert!(change.vetoed);
    }

    #[test]
    fn a_veto_walks_a_body_that_was_already_running() {
        // The re-validation path (`sub_520290` runs this after an equipment change): whatever the
        // field held, `!canRun` forces `2`, and THAT is a real change.
        let change = set_gait(Gait::Run, Gait::Run, false);
        assert_eq!(change.gait, Gait::Walk);
        assert!(change.changed);
        assert!(change.vetoed);
    }

    #[test]
    fn switching_to_run_is_a_change_switching_to_it_twice_is_not() {
        // `sub_545F70`'s `if (v4 && v3 != result)` -- only a REAL change broadcasts `0x17`.
        let first = set_gait(Gait::Walk, Gait::Run, true);
        assert_eq!(first.gait, Gait::Run);
        assert!(first.changed);
        assert!(!first.vetoed);

        let second = set_gait(first.gait, Gait::Run, true);
        assert_eq!(second.gait, Gait::Run);
        assert!(
            !second.changed,
            "asking for the gait a body is already in is not a change"
        );
        assert!(!second.vetoed);
    }

    #[test]
    fn switching_back_to_walk_is_a_change_and_is_never_vetoed() {
        let change = set_gait(Gait::Run, Gait::Walk, false);
        assert_eq!(change.gait, Gait::Walk);
        assert!(change.changed);
        assert!(
            !change.vetoed,
            "a veto is about REFUSING a run, and nothing refuses a walk"
        );
    }

    #[test]
    fn walk_is_the_default_gait() {
        assert_eq!(Gait::default(), Gait::Walk);
    }

    /// A `body` slot naming an `item_sets.txt` row whose armour's `suit` column reads `scuba` --
    /// the shape of the shipped `armor_5` = `armor (mars_dril_m2)` cell, whose armour's own `suit`
    /// cell is `scuba`.
    #[test]
    fn wears_scuba_reads_the_suit_column_through_the_item_set_expansion() {
        let mut items = fixture_items();
        let scuba = {
            let mut armor = items.armors["light_armor"].clone();
            armor.common = common("space_armor");
            armor.suit = SCUBA_SUIT.to_owned();
            armor
        };
        items.armors.insert("space_armor".to_owned(), scuba);
        let sets = crate::logic::table::Table::parse(
            "item_sets.txt",
            "sys_name\tcontent\tcaliber\tdescription\r\n\
             armor_set\tarmor(light_armor)\t\t\r\n\
             scuba_set\tarmor(space_armor)\t\t\r\n"
                .as_bytes(),
        )
        .map(|table| ItemSets::from_table(&table))
        .expect("parse");

        let plain = placed("hacker", vec![("body", vec!["armor_set".to_owned()])]);
        assert!(!wears_scuba(&plain, &items, &sets));

        let diver = placed("hacker", vec![("body", vec!["scuba_set".to_owned()])]);
        assert!(wears_scuba(&diver, &items, &sets));

        // The SLOT matters: `sub_514A70` reads `slot[+8]`, the worn-armour slot, not the backpack.
        let carrying = placed("hacker", vec![("backpack", vec!["scuba_set".to_owned()])]);
        assert!(
            !wears_scuba(&carrying, &items, &sets),
            "a scuba suit in the backpack is not being worn"
        );
    }

    #[test]
    fn wears_scuba_also_reads_a_bare_armors_txt_sys_name() {
        let mut items = fixture_items();
        let scuba = {
            let mut armor = items.armors["light_armor"].clone();
            armor.common = common("space_armor");
            armor.suit = SCUBA_SUIT.to_owned();
            armor
        };
        items.armors.insert("space_armor".to_owned(), scuba);
        let sets = ItemSets::default();
        let diver = placed("hacker", vec![("body", vec!["space_armor".to_owned()])]);
        assert!(wears_scuba(&diver, &items, &sets));
    }

    #[test]
    fn running_reprices_a_hex_exactly_as_mp_per_hex_says_it_should() {
        // The one number a gait change is observable through: dexterity 75 walks at 4 MP/hex and
        // runs at 3 (`hex_cost_run_factor = 1.31`).
        let inv = shipped();
        let walking = mp_per_hex(75, Stance::SimpleStand, Gait::Walk, &inv);
        let running = mp_per_hex(75, Stance::SimpleStand, Gait::Run, &inv);
        assert_eq!((walking, running), (4, 3));
        assert!(running < walking);
    }

    #[test]
    fn character_movement_is_none_for_a_person_name_absent_from_people_txt() {
        let people = PeopleTables::default();
        let items = ItemTables::default();
        let sets = ItemSets::default();
        let body = placed("nobody", Vec::new());
        assert_eq!(
            character_movement(
                &body,
                &people,
                &items,
                &sets,
                &shipped(),
                Stance::SimpleStand,
                Gait::Walk,
                0
            ),
            None
        );
    }
}
