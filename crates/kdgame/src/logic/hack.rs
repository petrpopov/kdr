//! M8 / block 8: **hacking a robot** — the heroine's own signature action, from the sticky mode
//! bit to the line in the message pane.
//!
//! Recon: `docs/audit/m8/recon-hack.md`. Two classes carry the whole mechanic:
//! `GameFormDetail::HackCursorMgr` (vtable `0x694160`) tests the cursor and computes the chance,
//! `GameFormDetail::EntityHackManager` (vtable `0x693C60`) executes it. `GameScreen::HackVehicleMgr`
//! is NOT logic — measured, it is 3080 of its 3320 bytes of generic widget, the panel row listing
//! "my hacked bots", and it belongs to the widget engine rather than here.
//!
//! # The chain, end to end
//!
//! ```text
//! H (sticky bit GameForm+40 bit 2, sub_56B700: *(this+10) ^= 4)
//!   -> cursor manager 3 = HackCursorMgr, OVER the whole sub_56ED30 chain
//!      test  (sub_562040): six gates, then chance = sub_527440(actor, target)
//!      click (sub_568FB0): clears the bit, fills the EntityHackManager singleton with
//!                          {hacker, robot, chance}, GameForm::runManager
//!   -> EntityHackManager
//!      slot 4 (sub_56DA70): approach first when the two are in different cells AND the
//!                           target's cell count is not 1
//!      slot 6 (sub_56FBF0): roll = sub_510BE0(); `chance <= roll` is the FAILURE test
//!         always:  event 0x30/0x31, **-10 MP**, one str_res line (sub_567AD0)
//!         success: force := 4 (Side::Player) FOREVER, hacker += tech.txt::expirience_for_hack,
//!                  the robot becomes the selected unit
//! ```
//!
//! # Three constants that decide whether this plays right, each read off instructions
//!
//! * **The wisdom gate is NOT strict.** `0x562769`: `cmp esi, eax; jge` — equal wisdom passes.
//!   The neighbouring door mechanic ([`super::doors`]) uses `sub_566F50`'s STRICT `wisdom >
//!   usewisdom`; the two are different operators on adjacent features and must not be shared.
//!   A consequence worth stating: since the gate admits only `wisdom_eff >= intelligence`, the
//!   chance can never come out below `30 %`, so [`success_chance`] needs no low clamp — the gate
//!   IS the clamp.
//! * **Success is the STRICT `roll < chance`.** `sub_56FBF0` compares `chance <= roll` and takes
//!   that as the failure branch, so a `1.0` chance still fails on a `1.0` roll — which
//!   [`super::rng::Lehmer::next_f32`] can genuinely draw (its own doc: the top of the range is
//!   closed).
//! * **The price is a flat 10 MP, paid on FAILURE too.** `sub_567AD0` calls
//!   `sub_518DF0(stats, -10)` on the common tail of both outcomes. The bigger number the cursor
//!   shows (`(cells - 1) * mp_per_hex + 10`, `0x5625DD`) is the cost of walking there plus this;
//!   only the ten is ever deducted by the hack itself.

use super::people::TechKind;
use super::turn::Side;

/// `sub_567AD0` (`0x567AD0` → `sub_518DF0(stats, -10)`): what one hack attempt costs, win or lose.
pub const MP_COST: i32 = 10;

/// `[0x6822EC]` = `0.009999999776482582` — the same `0.01f` multiplier `sub_52E700` uses for
/// accuracy. **A multiplication, not a division by `100.0f`**: `100 * 0.01f` is exactly `1.0f`,
/// but `99 * 0.01f` is not `0.99`, and the golden table `hack_chance.tsv` holds the port to the
/// bit pattern rather than to the decimal.
pub const PERCENT: f32 = f32::from_bits(0x3C23_D70A);

/// `[0x682300]` = `2.0f`: how many percent one point of wisdom advantage is worth.
pub const PER_WISDOM_POINT: f32 = 2.0;

/// `[0x68B6E0]` = `30.0f`: the chance at equal wisdom, and (because the gate below is `jge`) the
/// lowest chance the game can ever offer.
pub const BASE_PERCENT: f32 = 30.0;

/// Event id `sub_518BA0` is given on a successful hack (`sub_567AD0`'s caller). ⚠️ `0x31` is also
/// [`super::doors`]' "the lock opened" cue — the collision is real, both go through the same entity
/// event dispatcher.
pub const EVENT_SUCCESS: u32 = 0x31;

/// Event id for a failed hack.
pub const EVENT_FAILURE: u32 = 0x30;

/// `str_res.txt` key for the success line — `%s: робот %s взломан` (actor, then target).
pub const SUCCESS_KEY: &str = "gf_hack_succeed";

/// `str_res.txt` key for the failure line — `%s: не могу взломать %s`.
pub const FAILURE_KEY: &str = "gf_hack_failed";

/// `sub_516C50`: a body's EFFECTIVE wisdom — disassembled as `mov eax, [ecx+0x48]; add eax,
/// [ecx+0x20]`, i.e. the table base (`people.txt::wisdom`, dword 8 of the stat pool) PLUS the
/// live equipment modifier (dword 18, [`super::implants::Bonuses::wisdom`]).
///
/// `wrapping_add` because the original's `add` wraps; nothing shipped comes near the edge, but the
/// golden table `hack_wisdom_eff.tsv` executes the original on a pair that does, so the port is
/// held to the same answer instead of to a debug-build panic.
///
/// `tech.txt` calls the same stat `intelligence` and the interface calls it «Интеллект»
/// (`str_res.txt::tip_wisdom`) — one parameter, three spellings.
#[must_use]
pub fn wisdom_eff(base: i32, bonus: i32) -> i32 {
    base.wrapping_add(bonus)
}

/// `sub_517300`: is this `tech.txt` row a ROBOT (`cmp dword ptr [ecx+0x34], 1; sete al`, i.e. the
/// `type` column's own code) — gate 2 of [`test`].
///
/// The 37 `type = tech` rows (cars, buses, tanks, gates) are refused here and never reach the
/// arithmetic; measured, all of them carry `intelligence = 0` and `expirience_for_hack = 0`, so
/// nothing is lost by the refusal. Independently confirmed from another subsystem: the
/// "this thing needs a driver" branch (`gf_no_driver`) refuses a robot outright and demands
/// [`is_tech`] — the two predicates read the same `type` code and exclude each other. ⚠️ That
/// branch belongs to the MOVE order, not to a click; its own doc is
/// `GameScene::warn_if_the_move_order_has_no_driver`.
#[must_use]
pub fn is_robot(kind: TechKind) -> bool {
    kind == TechKind::Robot
}

/// ⭐ **`N2.5`: `sub_517340` — «это ТЕХНИКА», парная к [`is_robot`] по тому же полю.**
///
/// ```text
/// 0x517300  xor eax, eax; cmp dword ptr [ecx + 0x34], 1;   sete al; ret   ; sub_517300 «робот»
/// 0x517340  xor eax, eax; cmp dword ptr [ecx + 0x34], eax; sete al; ret   ; sub_517340 «техника»
/// ```
///
/// Один и тот же `прототип+0x34` — код колонки `type`, — сравниваемый с `1` и с `0`.
/// ⇒ `robot` даёт код `1`, `tech` — код `0`.
///
/// Читают её три места, и все три этой вехи: четвёртый проход выхода с уровня
/// (`[ДИЗ 0x566920]`), щелчок по машине без водителя (`[ДИЗ 0x56BB99]`, `[ДИЗ 0x56BBD5]`) и
/// курсор (`CarrierTarget::is_shipment`). До `N2` порт называл предикат нерасшифрованным и по этой
/// ссылке исключал технику отряда из проверки выхода.
#[must_use]
pub fn is_tech(kind: TechKind) -> bool {
    kind == TechKind::Tech
}

/// `0x562769` (`cmp esi, eax; jge 0x5628A3`): gate 6 of [`test`] — may this actor attempt this
/// robot at all? **Not strict**, unlike [`super::doors::use_permission`]'s wisdom test.
#[must_use]
pub fn wisdom_gate(wisdom_eff: i32, intelligence: i32) -> bool {
    wisdom_eff >= intelligence
}

/// ⭐ `sub_527440`: the probability a hack succeeds, `0.0..=1.0`.
///
/// ```text
/// 0x52746C  sub  esi, eax                  ; INTEGER difference, wisdom_eff - intelligence
/// 0x52746E  movd xmm0, esi / cvtdq2ps      ; ...then converted to float
/// 0x527476  mulss xmm0, [0x682300]         ; * 2.0f
/// 0x52747E  addss xmm0, [0x68B6E0]         ; + 30.0f
/// 0x527486  cvttss2si eax, xmm0            ; TRUNCATION toward zero, not rounding
/// 0x52748A  cmp  eax, 0x64 / jle           ; > 100 -> exactly 1.0f
/// 0x5274A4  mulss xmm0, [0x6822EC]         ; else percent * 0.01f
/// ```
///
/// ⚠️ Hex-Rays declares this `double`; the return is `fld dword ptr [ebp-4]` — it is an **f32**,
/// trap #4 of the recon brief.
///
/// The `cvttss2si` is reproduced literally, including its out-of-range answer (`0x80000000`),
/// which Rust's own saturating `as i32` would have hidden. Only a synthetic input can reach it
/// (`|wisdom_eff - intelligence|` past ~1e9); the golden table carries such a row anyway, because
/// "the port and the original disagree only where nobody looks" is exactly the class of claim the
/// oracle exists to settle.
#[must_use]
pub fn success_chance(wisdom_eff: i32, intelligence: i32) -> f32 {
    let advantage = wisdom_eff.wrapping_sub(intelligence);
    let percent = truncate_to_i32(advantage as f32 * PER_WISDOM_POINT + BASE_PERCENT);
    if percent > 100 {
        1.0
    } else {
        percent as f32 * PERCENT
    }
}

/// `cvttss2si`: truncate toward zero, and answer the "integer indefinite" `i32::MIN` for anything
/// the destination cannot hold (including NaN) — Rust's `as` saturates instead, which is a
/// different function on exactly the inputs [`success_chance`]'s golden table probes.
#[must_use]
fn truncate_to_i32(value: f32) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}

/// Why `HackCursorMgr::test` (`sub_562040`) refused, in the original's own gate order — each
/// carries the `str_res` key that function posts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HackRefusal {
    /// Gate 1: nothing is selected (`GameForm+48`).
    NobodySelected,
    /// Gate 2: no entity under the cursor, or `sub_517300` says it is not a robot.
    NotHackable,
    /// Gate 3: the target is already on the actor's own side — in practice, already hacked.
    SameForce,
    /// Gate 4: `sub_52CBC0` (`AIUtilsDetail::AccessibilityCalcer`) cannot reach it.
    OutOfRange,
    /// Gate 5: fewer than [`MP_COST`] movement points, while MP accounting is on.
    NotEnoughMovePoints,
    /// Gate 6: `wisdom_eff < intelligence` (`0x562769`).
    NotEnoughWisdom,
}

impl HackRefusal {
    /// The `str_res.txt` key `sub_562040` posts for this refusal — measured against the shipped
    /// table, all six exist.
    #[must_use]
    pub fn str_res_key(self) -> &'static str {
        match self {
            HackRefusal::NobodySelected => "gf_no_hum",
            HackRefusal::NotHackable => "gf_no_ent_4_hack",
            // «Уже взломан.» — and the text is not a mistranslation: gate 3 stands BEFORE the
            // range and wisdom gates, so the only way to see one's own side under a hack cursor is
            // a bot that has already been taken.
            HackRefusal::SameForce => "gf_can_not_hack_teammate",
            HackRefusal::OutOfRange => "gf_out_of_rng",
            HackRefusal::NotEnoughMovePoints => "gf_no_mps",
            HackRefusal::NotEnoughWisdom => "gf_no_wisdom_4_hack",
        }
    }
}

/// Everything `sub_562040` branches on, already resolved by the caller — the same shape
/// [`super::doors::use_permission`] takes, and for the same reason: the gates are the mechanic,
/// and they must be testable without a window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HackAttempt {
    /// Gate 1: `GameForm+48`, is anybody selected to act.
    pub has_actor: bool,
    /// Gate 2: `sub_517300(target->data)`.
    pub target_is_robot: bool,
    /// Gate 3: `sub_516670(target) == sub_516670(actor)`.
    pub same_force: bool,
    /// Gate 4: `sub_52CBC0(actor, target)`.
    pub reachable: bool,
    /// Gate 5: the actor's LIVE balance. `None` — this port tracks no MP for that body — is read
    /// as zero, which is what the original's own `stats[+0x0C]` would hold for a body with no pool.
    pub current_mp: Option<i32>,
    /// Gate 5's escape hatch: `sub_5C3800() != 0` skips the MP test entirely. This is the port's
    /// `combat_mode`, i.e. **MP accounting is ON** — see [`super::movepoints::spend_mp`] for the
    /// same inversion.
    pub mp_accounting: bool,
    /// `sub_516C50(actor)` — see [`wisdom_eff`].
    pub wisdom_eff: i32,
    /// `tech.txt::intelligence` of the target (`sub_516C60`).
    pub intelligence: i32,
}

/// `HackCursorMgr::test` (`sub_562040`), reduced to its verdict: the six gates in the original's
/// own order, then the chance it writes into `this+4` and hands the manager on the click.
///
/// The chance is computed AT HOVER TIME and stored (`sub_568FB0`: `sub_56BA40(mgr, actor, target,
/// this+4)`), so the roll is made against the very number the player was shown. This port keeps
/// that property by returning it here and carrying it to [`resolve`].
///
/// # Errors
/// The first gate that refuses, as [`HackRefusal`].
pub fn test(attempt: &HackAttempt) -> Result<f32, HackRefusal> {
    if !attempt.has_actor {
        return Err(HackRefusal::NobodySelected);
    }
    if !attempt.target_is_robot {
        return Err(HackRefusal::NotHackable);
    }
    if attempt.same_force {
        return Err(HackRefusal::SameForce);
    }
    if !attempt.reachable {
        return Err(HackRefusal::OutOfRange);
    }
    if attempt.mp_accounting && attempt.current_mp.unwrap_or(0) < MP_COST {
        return Err(HackRefusal::NotEnoughMovePoints);
    }
    if !wisdom_gate(attempt.wisdom_eff, attempt.intelligence) {
        return Err(HackRefusal::NotEnoughWisdom);
    }
    Ok(success_chance(attempt.wisdom_eff, attempt.intelligence))
}

/// `EntityHackManager` slot 4 (`sub_56DA70`): must the actor walk to the robot before the roll?
///
/// `[ДИЗ 0x56DA70]`, instruction for instruction:
///
/// ```asm
/// 0x0056da74  mov  ebx, [edi+0Ch]      ; the actor
/// 0x0056da7b  mov  ecx, [edi+14h]      ; the target; either null -> `false`
/// 0x0056da83  call sub_59C750          ; …their REGISTRY NUMBERS
/// 0x0056da91  cmp  eax, esi
/// 0x0056da94  jz   short loc_56DABA    ; same entity -> `false`
/// 0x0056da96  push 3 / push 0 / push 0 / push [edi+0Ch]
/// 0x0056da9f  call sub_55C270          ; flood the actor's PASS FIELD
/// 0x0056daa4  push [edi+14h]
/// 0x0056daa7  call sub_55CAA0          ; &dword_70FFD0[3 * number(target)]
/// 0x0056dab1  cmp  dword ptr [eax], 1
/// 0x0056dab5  setnz al                 ; NOT one hop away -> walk there first
/// ```
///
/// ⛔ **This replaces a wrong reading, and the wrongness was the interesting part.** The table was
/// taken for "how many cells the target's body occupies" (`1 / 7 / 19`), so 18 of the 22 shipped
/// robots — every `tiny` one, which is every drone — came out hackable from across the map. It is
/// nothing of the sort: `sub_55C270` is `PathUtilsDetail::PassFieldCalcer`, `dword_70FFD0` is its
/// output table (`0x70FFD0`…`0x710BD0` = 3 dwords × **256**, the registry's own slot count), and
/// the three dwords are `{cost, x, y}` — exactly [`super::path::Blocker`]. `sub_55CC20` reads the
/// same first dword against `-1` for "did the wave meet this entity at all", and slot 1
/// (`sub_5683A0`) feeds `[1]`/`[2]` to `sub_55C2E0` as the hex to WALK TO. ⇒ the size of the body
/// never enters into it: the approach is skipped only when the target is already one hop away.
///
/// `blocker_cost` is [`super::path::Blocker::cost`] for the target, from a field flooded at the
/// actor's own hex — `None` when the wave never reached it, which the original spells `-1` and
/// which is likewise "not one hop away".
#[must_use]
pub fn needs_approach(actor: usize, target: usize, blocker_cost: Option<u32>) -> bool {
    actor != target && blocker_cost != Some(1)
}

/// What one attempt did — [`resolve`]'s whole answer, so the caller applies it rather than
/// re-deciding it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HackOutcome {
    pub success: bool,
    /// The chance the roll was made against, carried from [`test`].
    pub chance: f32,
    /// `sub_510BE0`'s draw.
    pub roll: f32,
    /// `str_res.txt` key of the line `sub_56E350` posts — [`SUCCESS_KEY`]/[`FAILURE_KEY`].
    pub message_key: &'static str,
    /// The entity event `sub_518BA0` raises — [`EVENT_SUCCESS`]/[`EVENT_FAILURE`].
    pub event: u32,
    /// Always [`MP_COST`]: `sub_567AD0` runs on the common tail of both branches.
    pub mp_cost: i32,
    /// `tech.txt::expirience_for_hack` on success, `0` otherwise (`sub_537FB0` → `sub_526650`).
    /// The original's own column spelling carries the typo; the port already keeps it
    /// (`people.rs`'s `expirience_for_hack`), and it is not "fixed" here either.
    pub experience: i32,
    /// The side the robot joins on success. `sub_5287F0(target, 4)` and
    /// [`super::turn::Side::Player`]`.code() == 4` are the same number.
    ///
    /// **Irreversible**: `sub_5287F0` has only three callers in the whole image, none of them a
    /// timer or an end-of-turn hook, and nothing anywhere restores the previous force.
    pub joins: Option<Side>,
    /// `sub_56B0E0(GameForm(), target, 0)` — a hacked robot becomes the SELECTED unit at once.
    pub select_target: bool,
}

/// `sub_56FBF0`'s own comparison: the original tests `chance <= roll` and calls that a FAILURE, so
/// success is the strict `roll < chance`.
///
/// Kept as its own predicate because getting it backwards is invisible in play (a hack that
/// succeeds slightly too often) and because a `1.0` chance genuinely can fail here — see the
/// module doc.
#[must_use]
pub fn succeeds(chance: f32, roll: f32) -> bool {
    roll < chance
}

/// `EntityHackManager` slot 6 (`sub_56FBF0`) plus its logging tail (`sub_567AD0`): what one hack
/// attempt does, given the chance [`test`] computed and one draw of
/// [`super::rng::Lehmer::next_f32`] (`sub_510BE0`, already covered bit-for-bit by
/// `oracle/gold/rng_real_draw.tsv`).
#[must_use]
pub fn resolve(chance: f32, roll: f32, experience_for_hack: i32) -> HackOutcome {
    let success = succeeds(chance, roll);
    HackOutcome {
        success,
        chance,
        roll,
        message_key: if success { SUCCESS_KEY } else { FAILURE_KEY },
        event: if success {
            EVENT_SUCCESS
        } else {
            EVENT_FAILURE
        },
        // Both branches fall into `sub_567AD0`, and it deducts unconditionally: a FAILED hack
        // costs the full ten points.
        mp_cost: MP_COST,
        experience: if success { experience_for_hack } else { 0 },
        joins: success.then_some(Side::Player),
        select_target: success,
    }
}

/// `sub_56B700`: the sticky mode bit, `*(GameForm + 40) ^= 4`.
///
/// An XOR, not a set: the key toggles, and `HackCursorMgr::onClick` (`sub_568FB0`) calls the same
/// function to CLEAR the mode after a click — which is why one keypress arms exactly one hack.
#[must_use]
pub fn toggle_hack_mode(mode: bool) -> bool {
    !mode
}

#[cfg(test)]
mod tests {

    /// ⭐ `N2.5`: `sub_517300` и `sub_517340` читают ОДНО поле `прототип+0x34` (`== 1` против
    /// `== 0`) и потому исключают друг друга. Робот не «техника», техника не робот, а неизвестное
    /// слово колонки `type` — ни то ни другое.
    #[test]
    fn the_robot_and_the_tech_predicates_read_one_field_and_exclude_each_other() {
        for kind in [TechKind::Robot, TechKind::Tech, TechKind::Unknown] {
            assert!(
                !(is_robot(kind) && is_tech(kind)),
                "{kind:?} прошёл оба предиката сразу"
            );
        }
        assert!(is_robot(TechKind::Robot) && !is_tech(TechKind::Robot));
        assert!(is_tech(TechKind::Tech) && !is_robot(TechKind::Tech));
        assert!(!is_robot(TechKind::Unknown) && !is_tech(TechKind::Unknown));
    }
    use super::*;

    /// The shipped pair the mechanic is balanced around: `people.txt::player` has `wisdom 70`,
    /// `tech.txt::patrol_drone` has `intelligence 60`.
    const PLAYER_WISDOM: i32 = 70;
    const DRONE_INTELLIGENCE: i32 = 60;

    fn attempt() -> HackAttempt {
        HackAttempt {
            has_actor: true,
            target_is_robot: true,
            same_force: false,
            reachable: true,
            current_mp: Some(30),
            mp_accounting: true,
            wisdom_eff: PLAYER_WISDOM,
            intelligence: DRONE_INTELLIGENCE,
        }
    }

    #[test]
    fn the_chance_is_two_percent_a_point_over_thirty() {
        // (70 - 60) * 2 + 30 = 50
        assert_eq!(success_chance(70, 60), 50.0 * PERCENT);
        // Equal wisdom is the floor the gate leaves reachable: exactly 30 %.
        assert_eq!(success_chance(60, 60), 30.0 * PERCENT);
        // 35 points of advantage is exactly 100, and `100 * 0.01f` is exactly 1.0f...
        assert_eq!(success_chance(95, 60).to_bits(), 1.0_f32.to_bits());
        // ...while 36 crosses `cmp eax, 0x64` and takes the literal-`1.0f` branch. Same value,
        // different instruction — the table proves both.
        assert_eq!(success_chance(96, 60).to_bits(), 1.0_f32.to_bits());
        // 99 percent is NOT 0.99: the original multiplies by 0.01f.
        assert_ne!(success_chance(94, 60), 0.99);
    }

    #[test]
    fn the_wisdom_gate_is_not_strict_unlike_the_door_one() {
        assert!(wisdom_gate(60, 60), "0x56276B is `jge`, not `jg`");
        assert!(!wisdom_gate(59, 60));
        // ...and because of that gate the chance can never be offered below 30 %.
        for intelligence in 0..300 {
            for advantage in 0..80 {
                let chance = success_chance(intelligence + advantage, intelligence);
                assert!(chance >= 30.0 * PERCENT, "{chance} at +{advantage}");
            }
        }
    }

    #[test]
    fn the_gates_refuse_in_the_originals_own_order() {
        assert_eq!(test(&attempt()), Ok(success_chance(70, 60)));

        // Gate 1 wins over everything else that is also wrong.
        let mut broken = attempt();
        broken.has_actor = false;
        broken.target_is_robot = false;
        broken.same_force = true;
        assert_eq!(test(&broken), Err(HackRefusal::NobodySelected));

        let mut not_a_robot = attempt();
        not_a_robot.target_is_robot = false;
        not_a_robot.same_force = true;
        assert_eq!(test(&not_a_robot), Err(HackRefusal::NotHackable));

        // Gate 3 stands BEFORE range and wisdom — an already-hacked bot says «Уже взломан.»
        // rather than «Вне пределов досягаемости».
        let mut ours = attempt();
        ours.same_force = true;
        ours.reachable = false;
        ours.wisdom_eff = 0;
        assert_eq!(test(&ours), Err(HackRefusal::SameForce));

        let mut far = attempt();
        far.reachable = false;
        far.current_mp = Some(0);
        assert_eq!(test(&far), Err(HackRefusal::OutOfRange));

        let mut broke = attempt();
        broke.current_mp = Some(MP_COST - 1);
        broke.wisdom_eff = 0;
        assert_eq!(test(&broke), Err(HackRefusal::NotEnoughMovePoints));

        let mut dim = attempt();
        dim.wisdom_eff = DRONE_INTELLIGENCE - 1;
        assert_eq!(test(&dim), Err(HackRefusal::NotEnoughWisdom));
    }

    #[test]
    fn out_of_combat_the_move_points_are_not_checked_at_all() {
        let mut broke = attempt();
        broke.current_mp = Some(0);
        broke.mp_accounting = false;
        assert!(test(&broke).is_ok(), "sub_5C3800 skips gate 5 entirely");
        broke.mp_accounting = true;
        assert_eq!(test(&broke), Err(HackRefusal::NotEnoughMovePoints));
        // A body this port tracks no MP for reads as zero rather than as "unlimited".
        let mut untracked = attempt();
        untracked.current_mp = None;
        assert_eq!(test(&untracked), Err(HackRefusal::NotEnoughMovePoints));
    }

    #[test]
    fn every_refusal_names_a_key_the_shipped_table_carries() {
        let keys: Vec<&str> = [
            HackRefusal::NobodySelected,
            HackRefusal::NotHackable,
            HackRefusal::SameForce,
            HackRefusal::OutOfRange,
            HackRefusal::NotEnoughMovePoints,
            HackRefusal::NotEnoughWisdom,
        ]
        .into_iter()
        .map(HackRefusal::str_res_key)
        .collect();
        assert_eq!(
            keys,
            vec![
                "gf_no_hum",
                "gf_no_ent_4_hack",
                "gf_can_not_hack_teammate",
                "gf_out_of_rng",
                "gf_no_mps",
                "gf_no_wisdom_4_hack",
            ]
        );
    }

    #[test]
    fn success_is_the_strict_comparison_and_a_full_chance_can_still_fail() {
        assert!(succeeds(0.5, 0.499_999_97));
        // `chance <= roll` IS the original's failure branch: equality fails.
        assert!(!succeeds(0.5, 0.5));
        assert!(!succeeds(0.5, 0.5000001));
        // The quirk this has to keep: `Lehmer::next_f32` really can return 1.0.
        assert!(!succeeds(1.0, 1.0));
        assert!(succeeds(1.0, 0.999_999_9));
        // ...and a zero chance never succeeds, since the draw is never negative.
        assert!(!succeeds(0.0, 0.0));
    }

    #[test]
    fn a_failed_hack_still_costs_the_full_ten_points_and_gives_nothing() {
        let failed = resolve(0.5, 0.75, 300);
        assert!(!failed.success);
        assert_eq!(failed.mp_cost, MP_COST);
        assert_eq!(failed.experience, 0);
        assert_eq!(failed.joins, None);
        assert!(!failed.select_target);
        assert_eq!(failed.message_key, FAILURE_KEY);
        assert_eq!(failed.event, EVENT_FAILURE);
    }

    #[test]
    fn a_successful_hack_moves_the_robot_to_side_four_and_pays_the_experience() {
        let won = resolve(0.5, 0.25, 300);
        assert!(won.success);
        assert_eq!(won.mp_cost, MP_COST, "the ten is paid on BOTH branches");
        assert_eq!(won.experience, 300);
        assert_eq!(won.joins, Some(Side::Player));
        assert_eq!(won.joins.map(Side::code), Some(4), "sub_5287F0(target, 4)");
        assert!(won.select_target, "sub_56B0E0 selects the hacked robot");
        assert_eq!(won.message_key, SUCCESS_KEY);
        assert_eq!(won.event, EVENT_SUCCESS);
    }

    #[test]
    fn only_a_robot_row_is_hackable() {
        assert!(is_robot(TechKind::Robot));
        assert!(!is_robot(TechKind::Tech));
        assert!(!is_robot(TechKind::Unknown));
    }

    #[test]
    fn the_effective_wisdom_is_the_base_plus_the_worn_bonus() {
        assert_eq!(wisdom_eff(70, 0), 70);
        assert_eq!(wisdom_eff(70, 15), 85);
        // ...and the original's `add` wraps rather than trapping.
        assert_eq!(wisdom_eff(i32::MAX, 1), i32::MIN);
    }

    #[test]
    fn an_approach_is_skipped_only_when_the_target_is_one_hop_away() {
        // `cmp dword [eax], 1; setnz al` -- and the body's size is not in it anywhere.
        assert!(!needs_approach(3, 40, Some(1)), "already next to the robot");
        assert!(needs_approach(3, 40, Some(2)), "two hops: walk there first");
        assert!(needs_approach(3, 40, Some(9)), "nine hops: same answer");
        assert!(
            needs_approach(3, 40, None),
            "the wave never met it -- the original's own `-1`"
        );
        assert!(
            !needs_approach(7, 7, None),
            "same entity: `cmp eax, esi; jz` answers before the field is ever flooded"
        );
    }

    #[test]
    fn the_mode_bit_toggles_rather_than_setting() {
        assert!(toggle_hack_mode(false));
        assert!(!toggle_hack_mode(true), "sub_56B700 is an XOR");
    }
}
