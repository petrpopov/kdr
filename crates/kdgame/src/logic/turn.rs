//! M5.6: whose turn it is, and what happens the instant a side's turn begins -- `sub_557150` (the
//! turn-passing "crutch", **Hex-Rays pseudocode only**, faction codes confirmed by the debug
//! manager's own strings) and `sub_530710` (the start-of-turn handler). `sub_557150` has not been
//! walked instruction-by-instruction; its reading is as literal a reproduction of the decompiled
//! pseudocode as this port can manage, same evidence standard [`super::path`]'s own flood carries
//! for its own Hex-Rays-only stage. **`sub_530710` was walked with the disassembler in full for M6**
//! (recon note `0x530710`, 2026-08-05) -- its own section below is disassembler-grade, not
//! Hex-Rays pseudocode.
//!
//! # Three sides, fixed registration order (`sub_557150`)
//!
//! The level-entry code registers EXACTLY three sides, in this order, into a 7-slot container
//! (`{ current: u32; slots: [BasePlayer*; 7] }`): [`Side::Player`] (faction code `4`),
//! [`Side::Enemy`] (`2`), [`Side::Civilian`] (`8`) -- [`REGISTERED_SIDES`] is exactly this list,
//! [`TurnManager::new`] fills slots `0`/`1`/`2` from it and leaves `3..7` empty. `current == 7` (out
//! of range for a real slot) is the container's own sentinel for "no turn has begun yet" --
//! [`TurnManager::current_side`] returns `None` for it rather than modeling the sentinel as an
//! eighth [`Side`] variant.
//!
//! The per-frame "crutch" (paraphrased from `sub_557150`'s pseudocode):
//!
//! ```text
//! if current == 7: current = 0; fire {slot[0].side, phase 0}; return
//! for i != current: slot[i]->Update(NULL)          -- inactive sides still tick, once each
//! slot[current]->Update(&finished)
//! if finished:
//!     fire {slot[current].side, phase 1}            -- "this side's turn just ENDED"
//!     current = next non-empty slot, circularly, mod 7
//!     dispatch by the side that is now current: 2 -> game_new_enemy_turn
//!                                                4 -> game_new_turn
//!                                                8 -> game_new_neutral_turn
//!     fire {slot[current].side, phase 0}            -- "this side's turn just BEGAN"
//! ```
//!
//! [`TurnManager::advance_turn`] is this port's single entry point for BOTH branches: this crate has
//! no live "each side ticks every frame and reports when it is finished" simulation (no AI exists
//! yet -- `docs/roadmap.md`), so nothing here ever calls the `Update(NULL)`/`Update(&finished)` pair
//! at all; a caller (`level::scene::GameScene`, a live "end turn" keypress) simply asks to pass the
//! turn, and [`TurnManager::advance_turn`] plays whichever branch applies (self-start from the
//! sentinel, or hand off to the next filled slot) exactly as the crutch's own pseudocode would for
//! that call. The `game_new_*_turn` script dispatch is not reproduced -- no script VM exists in this
//! port at all.
//!
//! Because only slots `0..3` are ever filled, "next non-empty slot mod 7" always walks straight past
//! `3..7` and back to `0` -- the concrete, observable shape of [`Side::Player`] (slot 0) ->
//! [`Side::Enemy`] (slot 1) -> [`Side::Civilian`] (slot 2) -> [`Side::Player`] (slot 0, skipping the
//! four empty slots) -> ... [`TurnManager::next_filled_slot`] walks the array generically (any
//! number of empty slots, not "skip exactly four"), matching the container's own 7-slot shape rather
//! than hardcoding a 3-side special case.
//!
//! # The out-of-combat special case (`sub_5C3800`)
//!
//! When the game is OUT OF COMBAT and the CURRENT side is [`Side::Player`], the turn does not pass at
//! all when a hand-off is attempted -- `sub_557150`'s own branch. [`TurnManager::advance_turn`] takes
//! this as its own `mp_accounting_enabled: bool` parameter (`false` = out of combat = the flag
//! `sub_5C3800` reports SET, the same inverted-naming convention
//! [`super::movepoints::route_cost`]/[`super::movepoints::spend_mp`] and
//! [`super::path::PassField::accessible`]'s `global` already use) and returns `None` without moving
//! `current` when it applies.
//!
//! **What the flag IS** (recon note `0x5C3800`, status `partial`): `sub_5C3800` returns
//! `*(dword_7112EC + 16) == 0`, and that byte is the combat-mode flag -- `1` exactly while the
//! player can SEE a hostile body. `sub_5C3D60`/`sub_5C3A80` (the latter subscribed to a visibility
//! event) recompute `sub_5C38F0()` and, on a change, enter (`sub_5C39D0`, which also refills every
//! body's MP) or leave (`sub_5C3AE0`) combat. `crate::level::scene::GameScene` derives it live from
//! this port's own vision (`crate::logic::vision`) -- its `combat_mode` field's own doc.
//!
//! **Evidence level: Hex-Rays only.** None of those four functions has been walked
//! instruction-by-instruction, and "hostile AND visible" is an inference about `sub_576A80` from
//! context, not a recovered signature.
//!
//! # Start-of-turn (`sub_530710`) -- steps 1, 2, 3 and 5 of six are implemented
//!
//! Disassembler-grade (recon note `0x530710`, 2026-08-05, re-walked with exact per-instruction
//! addresses 2026-09-07 in `recon/annotations/kdgame-turn26.jsonl`; field indices below are
//! confirmed byte offsets, not Hex-Rays-printed decimal field numbers). The handler walks every
//! body belonging to the side whose turn just began and, per body, in order:
//!
//! 1. **restore movement points** -- `sub_51FCC0`: `stats[+12] = max(0, turn_start_mp)`, an
//!    ASSIGNMENT, so the previous turn's leftover MP is NOT carried over.
//!    [`mp_restore`] is this step; the caller (`level::scene::GameScene::begin_side_turn`) stores
//!    what it returns into each body's own live balance (`PopulationPlacement::current_mp`).
//! 2. **morale** (the task brief's "step 2a") -- `[0x530765..0x5307b3]` while `pool[+0x24] < statblock[+8]`, add
//!    `(int)(fibre * 10.0f)` through `sub_514480` -- which is the morale writer KDR-9 already
//!    identified and this port already carries (`Experience::apply_morale_delta`): the gate reads
//!    the SAME `pool[+0x24]` the writer writes, and `fibre` is `[identity+0x70]`
//!    (`sub_537F90`), read off the identity block at `*(entity+0xC)` (`sub_5B23E0`). An earlier
//!    reading of this call guessed "not HP regen" -- confirmed, and it is not damage either; the
//!    periodic damage is the NEXT step. The port runs this in `GameScene::begin_side_turn`.
//! 3. **periodic damage** (the task brief's "step 2b") -- `[0x5307B8..0x530835]`: a non-zero `person[+0xC4]`
//!    (`PopulationPlacement::periodic_damage`; the game's own damage-type table tags `6` = flame,
//!    recon note `0x52FB70`) is negated and applied through `sub_5142C0` -- the SAME single writer
//!    of live HP this module's own health type mirrors ([`super::health::Health`], recon note
//!    `0x5142C0`) -- then the wound-penalty half of the rescale pair (`sub_526B50`,
//!    [`super::treatment::StatPenalties`]) runs and a `{amount, type 6}` record is built for the
//!    broadcast below. If the HP pool is empty afterward, the handler returns immediately through
//!    `sub_518BC0` (the death/"entity drops out" trampoline, killer `0` -- recon note `0x518BC0`)
//!    -- an EARLY exit (a literal `ret 4`) that skips every later step FOR THIS BODY; the walk
//!    continues with the next body. The port: `begin_side_turn` applies
//!    [`super::health::Health::apply_delta`] + `StatPenalties::after_health_change` and calls
//!    `retire_dead_body(index, false, None)`. The proportional rescale half (`sub_526BE0`) is NOT
//!    portable -- it feeds the accuracy channels `pool[+0x28]/[+0x34]` this port does not model.
//! 4. update standing effect modifiers -- **not implemented, and not portable without inventing
//!    data**: the writers (`sub_518C80`/`sub_518CE0`) feed the accuracy channels `pool[+0x28]`
//!    (message 0xF) and `pool[+0x34]` (message 0x16), capped by `accuracy_per_turn`
//!    (`dword_703EF4`, a `unit_inv.txt` key) -- channels this port does not carry, fed from
//!    snapshots of live fields `person[+0xD0]/[+0xDC]/[+0xF4]` whose writers are UNRESOLVED
//!    (recon note `0x530710`'s own "UNRESOLVED" line, re-checked 2026-09-07).
//! 5. **the movement-point correction** (the task brief's "step 4") -- `[0x530881..0x530897]`: a non-zero `person[+0xE8]`
//!    (`PopulationPlacement::mp_correction`) is negated and applied through `sub_518DF0` -- the
//!    SAME `pool[+0x0C]` movement-point field step 1 just assigned, through the identical
//!    function [`super::movepoints::spend_mp`] already uses for per-hex deduction (combat gate
//!    and the zero clamp included). Unconditionally afterward `sub_51FED0` shifts a five-channel
//!    turn-history ring and `sub_5299B0` broadcasts an `aiu_entity_damaged`-shaped event -- both
//!    NOT ported, their only in-handler consumers being step 3's unportable channels. The port
//!    runs the correction in `begin_side_turn` through [`super::movepoints::spend_mp`]. NOBODY --
//!    in the port or, as far as recon can tell, in the original -- writes `person[+0xE8]` yet,
//!    so the mechanism sleeps at 0; the M5.6 "OVER-GRANTS movement points" divergence is closed
//!    structurally, and a future writer plugs in without touching this wiring.
//! 6. gated on `sub_515EE0` (a flag at `+0x118`) being clear: the body's own standing hex's
//!    hazard object (`cell+44`) fires through the `sub_584B60` singleton's vtable slot 2
//!    (`sub_584A50`, mask `15`), followed by a second empty-pool death check. The death check is
//!    reproduced (`begin_side_turn`); the hazard trigger is NOT, because it is DEAD CODE in the
//!    shipped game: a machine scan of the whole `.text` (recon note `0x5B54F0`, 2026-08-10) found
//!    NO writer of `cell+44` anywhere, so the field is always NULL and the branch can never fire
//!    -- and the port's grid does not carry a hazard field to fire on. Recon notes `0x584A50` /
//!    `0x584B60` document the damage path itself (amount = `source->vtable[1]` float, type 6
//!    flame) for KDR-50's benefit.
//!
//! A second pass, for the PLAYER side only, walks bodies of OTHER sides matching an internal
//! predicate recon could not resolve (a guess: player-controlled drones/vehicles) -- **not
//! implemented at all**, deliberately: guessing at an unrecovered predicate's exact shape would
//! risk restoring MP to bodies the original never touches on a player turn, silently overstating
//! what this port reproduces. The handler's LABEL_19 tail (a `sub_5142C0` call whose delta is
//! `*(*pool[+0x4C])`, meaning unresolved) is likewise not ported.
//!
//! A second pass, for the PLAYER side only, walks bodies of OTHER sides matching an internal
//! predicate recon could not resolve (a guess: player-controlled drones/vehicles) -- **not
//! implemented at all**, deliberately: guessing at an unrecovered predicate's exact shape would risk
//! restoring MP to bodies the original never touches on a player turn, silently overstating what
//! this port reproduces.
//!
//! # `team` -> [`Side`]: derived from data, not a recovered fact
//!
//! [`side_of_team`]'s three mapped strings (`"player"`, `"enemy"`, `"civilian"`) are measured
//! DIRECTLY off the shipped `Scripts/Spawn/*.txt` corpus's own `team` column (`logic::spawn`'s own
//! module doc already establishes the column's four spellings: `enemy`/`civilian`/`player`/`none`,
//! plus empty on [`super::spawn::Section::Traders`] rows) -- no recon note anywhere ties a `team`
//! STRING to one of [`Side`]'s three registered CODES; `"player"` is tied to [`Side::Player`] only
//! through [`super::squad::PLAYER_TEAM`]'s own already-established fact (`sub_549160`'s faction
//! encoding). Measured on the real corpus (725 spawn-table data rows, `people`+`vehicles` sections):
//! `enemy` 437, `civilian` 231, `none` 35 (ALL on `Section::Vehicles` rows), `player` 7, empty 15
//! (ALL [`super::spawn::Section::Traders`]). [`side_of_team`] returns `None` for `"none"` and empty
//! -- there is no fourth or fifth registered side for either to join, and nothing in the recon
//! corpus says an unteamed `tech.txt` body (a turret, an unpowered gate) should be swept into
//! [`Side::Civilian`] just because both are "not overtly hostile". A future session that recovers a
//! real mapping only has to change this one function.

use super::squad::PLAYER_TEAM;

/// The number of slots `sub_557150`'s own turn-order container holds -- see the module doc's
/// "Three sides" section. Only `0..3` are ever filled by [`TurnManager::new`].
pub const SIDE_SLOTS: usize = 7;

/// A registered turn-taking side, and its faction code (`sub_557150`'s own literals, confirmed by
/// the debug turn-manager's own strings naming each one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Player,
    Enemy,
    Civilian,
}

impl Side {
    /// The faction code `sub_557150` registers this side under.
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Side::Player => 4,
            Side::Enemy => 2,
            Side::Civilian => 8,
        }
    }

    /// The inverse of [`Self::code`]: `None` for any code the original's own `switch` does not
    /// name (its `default:` branch sends no turn message at all -- see
    /// [`super::turn_ring`]'s module doc). Signed, because that is the width the ring's own
    /// [`super::turn_ring::SidePlayer::side_code`] carries.
    #[must_use]
    pub const fn from_code(code: i32) -> Option<Side> {
        match code {
            4 => Some(Side::Player),
            2 => Some(Side::Enemy),
            8 => Some(Side::Civilian),
            _ => None,
        }
    }
}

/// The fixed registration order `sub_557150` uses at level entry -- see the module doc.
pub const REGISTERED_SIDES: [Side; 3] = [Side::Player, Side::Enemy, Side::Civilian];

/// `Scripts/Spawn/*.txt`'s `team` column -> [`Side`] -- see the module doc's own "derived from
/// data, not a recovered fact" section for exactly what is, and is not, established here.
#[must_use]
pub fn side_of_team(team: &str) -> Option<Side> {
    match team {
        PLAYER_TEAM => Some(Side::Player),
        "enemy" => Some(Side::Enemy),
        "civilian" => Some(Side::Civilian),
        _ => None,
    }
}

/// `sub_557150`'s own `{ current: u32; slots: [BasePlayer*; 7] }` container -- see the module doc
/// for the crutch this reproduces and for why this port's own single [`Self::advance_turn`] plays
/// both the self-start and hand-off branches of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnManager {
    slots: [Option<Side>; SIDE_SLOTS],
    /// `None` is the container's own `current == 7` sentinel -- "no turn has begun yet". `Some(n)`
    /// is always a valid index into `slots` whose entry is `Some`.
    current: Option<usize>,
}

impl Default for TurnManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TurnManager {
    /// Fills slots `0..3` from [`REGISTERED_SIDES`], leaves `3..7` empty, and starts at the
    /// sentinel (no turn begun yet) -- see [`Self::current_side`].
    #[must_use]
    pub fn new() -> Self {
        let mut slots = [None; SIDE_SLOTS];
        for (slot, side) in slots.iter_mut().zip(REGISTERED_SIDES) {
            *slot = Some(side);
        }
        TurnManager {
            slots,
            current: None,
        }
    }

    /// The side whose turn it currently is, or `None` before the very first [`Self::advance_turn`]
    /// call (the container's own `current == 7` sentinel -- module doc).
    #[must_use]
    pub fn current_side(&self) -> Option<Side> {
        self.current.and_then(|slot| self.slots[slot])
    }

    /// Passes the turn: from the sentinel, self-starts at slot `0` ([`Side::Player`]); otherwise
    /// hands off to the next filled slot, circularly, UNLESS `mp_accounting_enabled` is `false` and
    /// the CURRENT side is [`Side::Player`] (the `sub_5C3800` special case -- module doc), in which
    /// case the turn does not pass and this returns `None` without moving [`Self::current_side`] at
    /// all. Returns `Some(side)` for the side whose turn just began otherwise.
    pub fn advance_turn(&mut self, mp_accounting_enabled: bool) -> Option<Side> {
        match self.current {
            None => {
                self.current = Some(0);
            }
            Some(slot) => {
                if !mp_accounting_enabled && self.slots[slot] == Some(Side::Player) {
                    // `sub_557150`'s own branch. What sets and clears the flag IS established --
                    // combat mode, "the player can see a hostile body", recomputed by
                    // `sub_5C3D60`/`sub_5C3A80`; see the module doc's "the out-of-combat special
                    // case (`sub_5C3800`)" section for the whole chain and its evidence level.
                    return None;
                }
                self.current = Some(self.next_filled_slot(slot));
            }
        }
        self.current_side()
    }

    /// The next filled slot after `from`, walking circularly mod [`SIDE_SLOTS`] -- generic over how
    /// many slots happen to be empty, not hardcoded to "skip exactly four" (module doc).
    fn next_filled_slot(&self, from: usize) -> usize {
        for step in 1..=SIDE_SLOTS {
            let candidate = (from + step) % SIDE_SLOTS;
            if self.slots[candidate].is_some() {
                return candidate;
            }
        }
        // Unreachable on any real TurnManager (REGISTERED_SIDES always fills at least one slot),
        // kept as a safe fallback rather than a panic for a hypothetical caller that could construct
        // an all-empty one.
        from
    }
}

/// ⭐ `R5.5`/`R7`: пересчёт очков хода по телам, которые вызывающий отобрал САМ — **маской обхода
/// реестра**; отбора по строке команды у этого модуля больше нет вовсе.
///
/// # Вызывающий ПРИСВАИВАЕТ это значение, а не прибавляет (`sub_51FCC0`)
///
/// ```text
/// sub_51FCC0(stats, value):  v5 = 0; if (value > 0) v5 = value;
///                            *(this + 3) = v5;          // именно СТОРА, не сложение
///                            sub_50F660(..., 0xA, 0);   // событие «очки хода изменились»
/// ```
///
/// То есть остаток прошлого хода не переносится: тело, закончившее ход с `2` очками, начинает
/// следующий ровно с `turn_start_mp`. Зажим `max(0, …)` стоит и здесь, и на снятии снимка
/// ([`super::movepoints::turn_start_mp`]) — дёшево, и держит договор функции при любом вызывающем.
///
/// **Боевого сторожа у пополнения нет**, в отличие от списания
/// ([`super::movepoints::spend_mp`] с её досрочным выходом по `sub_5C3800`): заметка корпуса
/// `0x51FCC0` фиксирует отсутствие прямо.
///
/// `turn_start_mp` приходит как `None` для тела, у которого снимка движения нет вовсе
/// ([`super::movepoints::character_movement`]: техника, торговцы, неудачная загрузка
/// `unit_inv.txt`), — такое тело пропускается.
///
/// `[ДИЗ 0x5573E1..0x5573EF]` первый проход `sub_5573C0` берёт тройку
/// `(0x700, сторона игрока, 0x3B0000)` и зовёт `sub_527570(e)` каждой выданной записи; никакого
/// второго отбора внутри цикла нет. То есть «кого пополнять» решает МАСКА, а всё, что остаётся
/// на долю этой функции, — клампинг `max(0, ...)` из `sub_51FCC0` и пропуск тела без снимка
/// движения. Отбор и клампинг разведены нарочно: вызывающие отбирают по-разному
/// ([`level::scene::GameScene::begin_side_turn`] — маской стороны и
/// `GameScene::restore_mp_on_combat_flip` — маской), а присваивать обязаны одинаково.
///
/// ⛔ **`R5f`: второго имени у этой функции больше нет.** До правки рядом стояла
/// `combat_flip_mp_restore` с той же сигнатурой и телом `mp_restore(bodies)` — две публичные
/// двери, различимые только по имени, которые нельзя было перепутать заметно. Разбор `sub_5C39D0`
/// (пополнение на смене боевого режима) переехал целиком в док её единственного вызывающего,
/// `GameScene::restore_mp_on_combat_flip`: там он и нужен, потому что там же лежит отбор.
#[must_use]
pub fn mp_restore<I>(bodies: I) -> Vec<(usize, i32)>
where
    I: IntoIterator<Item = (usize, Option<i32>)>,
{
    bodies
        .into_iter()
        .filter_map(|(index, turn_start_mp)| turn_start_mp.map(|mp| (index, mp.max(0))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // -----------------------------------------------------------------------------------------
    // Side / side_of_team
    // -----------------------------------------------------------------------------------------

    #[test]
    fn side_codes_match_sub_557150s_own_literals() {
        assert_eq!(Side::Player.code(), 4);
        assert_eq!(Side::Enemy.code(), 2);
        assert_eq!(Side::Civilian.code(), 8);
    }

    #[test]
    fn side_of_team_maps_the_three_shipped_aligned_strings() {
        assert_eq!(side_of_team("player"), Some(Side::Player));
        assert_eq!(side_of_team("enemy"), Some(Side::Enemy));
        assert_eq!(side_of_team("civilian"), Some(Side::Civilian));
    }

    #[test]
    fn side_of_team_none_and_empty_and_traders_do_not_map_to_a_registered_side() {
        // "none" (35 Section::Vehicles rows) and "" (15 Section::Traders rows) are real, shipped
        // `team` values with no registered Side to join -- see the module doc's measured counts.
        assert_eq!(side_of_team("none"), None);
        assert_eq!(side_of_team(""), None);
        assert_eq!(
            side_of_team("specops"),
            None,
            "not a shipped team spelling at all"
        );
    }

    // -----------------------------------------------------------------------------------------
    // TurnManager -- order, sentinel, skip-the-empty-slots wraparound
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_fresh_manager_reports_no_turn_has_begun_yet() {
        assert_eq!(TurnManager::new().current_side(), None);
    }

    #[test]
    fn the_turn_order_is_player_then_enemy_then_civilian_then_player_again() {
        let mut turn = TurnManager::new();
        assert_eq!(turn.advance_turn(true), Some(Side::Player));
        assert_eq!(turn.advance_turn(true), Some(Side::Enemy));
        assert_eq!(turn.advance_turn(true), Some(Side::Civilian));
        assert_eq!(
            turn.advance_turn(true),
            Some(Side::Player),
            "the cycle must wrap back to Player, skipping the four unused slots"
        );
    }

    #[test]
    fn advancing_does_not_change_current_side_until_the_call_returns() {
        let mut turn = TurnManager::new();
        turn.advance_turn(true); // Player
        turn.advance_turn(true); // Enemy
        assert_eq!(turn.current_side(), Some(Side::Enemy));
    }

    #[test]
    fn mp_accounting_disabled_freezes_only_the_players_own_turn() {
        let mut turn = TurnManager::new();
        turn.advance_turn(true); // Player
        assert_eq!(
            turn.advance_turn(false),
            None,
            "sub_5C3800 set (out of combat) must stop the PLAYER's own turn from passing"
        );
        assert_eq!(
            turn.current_side(),
            Some(Side::Player),
            "the turn must not have actually moved"
        );
    }

    #[test]
    fn mp_accounting_disabled_does_not_freeze_non_player_sides() {
        let mut turn = TurnManager::new();
        turn.advance_turn(true); // Player
        turn.advance_turn(true); // Enemy
        assert_eq!(
            turn.advance_turn(false),
            Some(Side::Civilian),
            "the sub_5C3800 special case only names the PLAYER side, module doc"
        );
    }

    // -----------------------------------------------------------------------------------------
    // mp_restore на смене боевого режима -- sub_5C39D0, вызывающий GameScene::restore_mp_on_combat_flip
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_combat_flip_refills_every_side_not_just_the_one_whose_turn_it_is() {
        // `sub_5205F0(..., 1792, 255, ...)`: сторона `255` -- «любая», поэтому враг и гражданский
        // пополняются тем же проходом, что и игрок, в отличие от хода одной стороны
        // (`sub_5573C0`, маска -- код стороны).
        let bodies = vec![
            (0usize, Some(59)),
            (1, Some(40)),
            (2, Some(31)),
            (3, Some(12)),
        ];
        assert_eq!(mp_restore(bodies), vec![(0, 59), (1, 40), (2, 31), (3, 12)]);
    }

    #[test]
    fn a_body_with_no_movement_snapshot_gets_no_balance_out_of_a_combat_flip() {
        // У техники и торговца снимка нет: `sub_51FCC0` достижима только через
        // `sub_516680(person)`, а телу без пула характеристик присваивать нечего.
        let bodies = vec![(0usize, None), (1, Some(59)), (2, None)];
        assert_eq!(mp_restore(bodies), vec![(1, 59)]);
    }

    #[test]
    fn the_combat_flip_refill_is_an_assignment_clamped_at_zero_not_an_addition() {
        // `sub_51FCC0` кладёт `max(0, sub_5165F0(person))` напрямую -- тот же зажим, что и на
        // снятии снимка, по той же причине.
        let bodies = vec![(0usize, Some(-30))];
        assert_eq!(mp_restore(bodies), vec![(0, 0)]);
    }
}
