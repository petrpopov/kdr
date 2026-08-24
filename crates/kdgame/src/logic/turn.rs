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
//! # Start-of-turn (`sub_530710`) -- ONLY step 1 is implemented
//!
//! Disassembler-grade (recon note `0x530710`, 2026-08-05; field indices below are confirmed byte
//! offsets, not Hex-Rays-printed decimal field numbers). The handler walks every body belonging to
//! the side whose turn just began and, per body, in order:
//!
//! 1. **restore movement points** -- `sub_51FCC0`: `stats[+12] = max(0, turn_start_mp)`, an
//!    ASSIGNMENT, so the previous turn's leftover MP is NOT carried over.
//!    [`begin_turn_mp_restore`] is this step, and the ONLY one this module implements; the caller
//!    (`level::scene::GameScene::begin_next_turn`) stores what it returns into each body's own live
//!    balance (`PopulationPlacement::current_mp`). The `max(0, ...)` clamp is applied here as well
//!    as at snapshot time ([`super::movepoints::turn_start_mp`] already clamps its own result), so
//!    this function's own contract holds whatever a future caller feeds it. Unlike the deduction
//!    side ([`super::movepoints::spend_mp`]), the refill is NOT gated on combat mode -- recon note
//!    `0x51FCC0` records that absence explicitly.
//! 2. a conditional call to `sub_514480`, gated on `sub_516740(...) < sub_4BB400(...)`, passing
//!    `sub_537F90(sub_5B23E0(a1)) * 10.0f` -- **not implemented, TODO**: recon walked this call but
//!    could not resolve what field `sub_514480` writes to, so there is nothing established here to
//!    port. This is **not** HP regeneration: an earlier reading of this step guessed "regenerate HP
//!    toward `maxHp`" from the pre-disassembly pseudocode, but the disassembly does not say that,
//!    and it would also contradict this game's own established fact that HP regeneration does not
//!    exist at all (healing is `TreatmentManager`/`MedikitThing`-only, M6.7). What `sub_514480`'s
//!    target field actually is remains unresolved.
//! 3. **periodic damage**: a non-zero `person[+0xC4]` (the field the game's own damage-type table
//!    tags `6` = flame, recon note `0x52FB70`) is negated and applied through `sub_5142C0` -- the
//!    SAME single writer of live HP this module's own health type mirrors
//!    ([`super::health::Health`], recon note `0x5142C0`) -- then two rescale calls
//!    (`sub_526BE0`/`sub_526B50`) run and a `{amount, type}` record is built for step 5's own
//!    broadcast, below. If the HP pool is empty afterward, the handler returns immediately through
//!    `sub_518BC0` (the death/"entity drops out" trampoline, recon note `0x518BC0`) -- an EARLY
//!    exit that skips every later step for this body. **Not implemented, TODO**: this module has no
//!    per-turn damage source to read yet, and `sub_518BC0`'s early-exit death path is not wired.
//! 4. update standing effect modifiers -- **not implemented, TODO**: same gap as step 3.
//! 5. a non-zero `person[+0xE8]` is negated and applied through `sub_518DF0` -- **the SAME
//!    `pool[+0x0C]` movement-point field step 1 just assigned**, through the identical function
//!    [`super::movepoints::spend_mp`] already uses for per-hex deduction (recon note `0x518DF0`,
//!    already established by M5.7). Unconditionally afterward, `sub_51FED0` shifts a five-channel
//!    turn-history ring buffer and `sub_5299B0` broadcasts an `aiu_entity_damaged`-shaped event over
//!    up to three `{amount, type}` pairs whenever any is non-zero (step 3's periodic-damage record
//!    is one of those pairs). **Not implemented, TODO**: nothing in this port writes `person[+0xE8]`
//!    or reads it, so step 1's MP assignment stands uncorrected -- recorded as a live divergence in
//!    `oracle/KNOWN_DIVERGENCES.md`'s M5.6 section (this port currently OVER-GRANTS movement points
//!    to any body whose `+0xE8` is non-zero at turn start), with who writes that field UNRESOLVED.
//! 6. gated on `sub_515EE0` (a flag at `+0x118`) being clear: the body's own standing hex's trigger
//!    cell fires through the `sub_584B60` singleton's vtable slot 8 with code `15` (a hex
//!    fire/acid trigger), followed by a second empty-pool death check -- **not implemented, TODO**:
//!    [`super::grid::HexProperty`] carries no trigger field this module could read yet, and this
//!    port has no live HP field for the death check to test.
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

/// `sub_530710`'s step 1, and the only one this module implements -- see the module doc. `bodies`
/// is `(index, team, turn_start_mp)` triples; a caller (`level::scene::GameScene`) supplies its own
/// per-body identifier as `index` (an opaque key from this module's own point of view -- typically
/// an index into `PopulationPlacement`) and `turn_start_mp` as `None` for a body this port has no
/// movement snapshot for at all ([`super::movepoints::character_movement`]'s own `None` cases:
/// [`super::spawn::Section::Vehicles`]/[`super::spawn::Section::Traders`], or `unit_inv.txt` failing
/// to load). Returns `(index, restored_mp)` for exactly the bodies whose [`side_of_team`] equals
/// `side` and that DO carry a movement snapshot -- in `bodies`' own iteration order.
///
/// # The caller ASSIGNS this, it never adds it (`sub_51FCC0`)
///
/// ```text
/// sub_51FCC0(stats, value):  v5 = 0; if (value > 0) v5 = value;
///                            *(this + 3) = v5;          // an outright STORE
///                            sub_50F660(..., 0xA, 0);   // "MP changed" event
/// ```
///
/// So **the previous turn's leftover MP is not carried over**: a body that ended its turn holding
/// `2` MP starts the next one on exactly `turn_start_mp`, not `turn_start_mp + 2`. The `max(0, ...)`
/// clamp is applied here as well as at snapshot time
/// ([`super::movepoints::turn_start_mp`] already clamps its own result) -- cheap, and it keeps this
/// function's contract true no matter what a future caller feeds it.
///
/// **The refill has no combat gate**, unlike the deduction side ([`super::movepoints::spend_mp`]'s
/// own `sub_5C3800` early-out): recon note `0x51FCC0` records the absence explicitly, so MP are
/// handed out at the start of a turn even with no enemy in sight.
#[must_use]
pub fn begin_turn_mp_restore<'a, I>(side: Side, bodies: I) -> Vec<(usize, i32)>
where
    I: IntoIterator<Item = (usize, &'a str, Option<i32>)>,
{
    mp_restore(
        bodies
            .into_iter()
            .filter(|&(_, team, _)| side_of_team(team) == Some(side))
            .map(|(index, _, turn_start_mp)| (index, turn_start_mp)),
    )
}

/// ⭐ `R5.5`: тот же пересчёт, но по телам, которые вызывающий отобрал САМ — маской обхода
/// реестра, а не строкой команды.
///
/// `[ДИЗ 0x5573E1..0x5573EF]` первый проход `sub_5573C0` берёт тройку
/// `(0x700, сторона игрока, 0x3B0000)` и зовёт `sub_527570(e)` каждой выданной записи; никакого
/// второго отбора внутри цикла нет. То есть «кого пополнять» решает МАСКА, а всё, что остаётся
/// на долю этой функции, — клампинг `max(0, ...)` из `sub_51FCC0` и пропуск тела без снимка
/// движения. Отбор и клампинг разведены нарочно: два вызывающих отбирают по-разному
/// ([`begin_turn_mp_restore`] — строкой команды, [`level::scene::GameScene::begin_side_turn`] —
/// маской), а присваивать обязаны одинаково.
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

/// `sub_5C39D0` — пополнение очков движения, которое оригинал делает на КАЖДОЙ смене боевого
/// режима, и которого у порта не было.
///
/// `sub_5C3A80` (наблюдатель видимости) сравнивает свежий `sub_5C38F0()` с сохранённым байтом
/// `+16` и, если тот изменился, зовёт `sub_5C39D0` (бой ВКЛючился) либо `sub_5C3AE0` (бой
/// ВЫКлючился). Обе ветки обходят все тела (`sub_5205F0(entities, mask=1792, side=255)`) и делают
/// одно и то же с MP:
///
/// ```text
/// sub_51FCC0(stats, sub_5165F0(person))     // stats[+12] = max(0, полный запас на ход)
/// ```
///
/// — то есть ПРИСВАИВАНИЕ полного запаса, ровно то же, что делает [`begin_turn_mp_restore`] на
/// старте хода, только без фильтра по стороне: пополняются ВСЕ тела сразу. `sub_5C3AE0` вдобавок
/// восстанавливает здоровье/выносливость и чистит слоты — это не MP, и сюда не входит.
///
/// **Зачем это существенно.** Вне боя `sub_518DF0` не списывает ничего
/// ([`super::movepoints::spend_mp`]), а ход у игрока не меняется (`sub_557150` отдаёт ход обратно),
/// значит [`begin_turn_mp_restore`] вне боя не срабатывает НИ РАЗУ. Единственное, что возвращает
/// бойцу очки после боя, — эта функция. Без неё боец выходит из боя с остатком (замер на `h_house`:
/// `2` MP из `59`), бегает с ним по всей карте, а в следующем бою не может сделать ни шага.
///
/// **Стоп на мёртвом теле не воспроизведён.** В оригинале обход прерывается целиком на первом же
/// теле с нулевым HP (`0x5C3A3B call 0x516340` / `test eax,eax` / `je 0x5C3A6B` — прыжок на
/// `pop esi/pop edi/ret`, а не на следующую итерацию). Порядок обхода сущностей у порта не тот же
/// самый, так что «оборвать на первом мёртвом» дало бы не оригинальное поведение, а случайное;
/// мёртвые просто пропускаются вызывающим, как это уже делает
/// `level::scene::GameScene::begin_side_turn` с M7.6. Записано в `oracle/KNOWN_DIVERGENCES.md`.
///
/// Возвращает `(index, mp)` для тел, у которых вообще есть запас (`Some(turn_start_mp)`); тело без
/// снимка движения (машина, торговец) не получает баланса из воздуха.
#[must_use]
pub fn combat_flip_mp_restore<I>(bodies: I) -> Vec<(usize, i32)>
where
    I: IntoIterator<Item = (usize, Option<i32>)>,
{
    mp_restore(bodies)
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
    // begin_turn_mp_restore
    // -----------------------------------------------------------------------------------------

    #[test]
    fn restores_mp_only_for_bodies_of_the_given_side() {
        let bodies = vec![
            (0usize, "player", Some(60)),
            (1, "enemy", Some(40)),
            (2, "player", Some(10)),
            (3, "civilian", Some(5)),
            (4, "none", Some(999)), // an unteamed tech.txt body -- no registered side at all
        ];
        assert_eq!(
            begin_turn_mp_restore(Side::Player, bodies),
            vec![(0, 60), (2, 10)]
        );
    }

    #[test]
    fn bodies_of_a_different_side_are_left_alone() {
        let bodies = vec![(0usize, "player", Some(60)), (1, "enemy", Some(40))];
        assert_eq!(begin_turn_mp_restore(Side::Civilian, bodies), Vec::new());
    }

    #[test]
    fn bodies_without_a_movement_snapshot_are_skipped_not_defaulted_to_zero() {
        let bodies = vec![(0usize, "player", None), (1, "player", Some(30))];
        assert_eq!(begin_turn_mp_restore(Side::Player, bodies), vec![(1, 30)]);
    }

    #[test]
    fn a_negative_snapshot_is_clamped_to_zero_not_handed_through() {
        // `sub_51FCC0`'s own `v5 = 0; if (value > 0) v5 = value;` -- a caller that ever computes a
        // negative turn-start value (an overloaded body under some future formula) must not be able
        // to ASSIGN a negative live balance through this.
        let bodies = vec![(0usize, "player", Some(-30))];
        assert_eq!(begin_turn_mp_restore(Side::Player, bodies), vec![(0, 0)]);
    }

    #[test]
    fn iteration_order_is_preserved_in_the_returned_list() {
        let bodies = vec![
            (5usize, "player", Some(1)),
            (2, "player", Some(2)),
            (9, "player", Some(3)),
        ];
        assert_eq!(
            begin_turn_mp_restore(Side::Player, bodies),
            vec![(5, 1), (2, 2), (9, 3)]
        );
    }

    // -----------------------------------------------------------------------------------------
    // combat_flip_mp_restore -- sub_5C39D0
    // -----------------------------------------------------------------------------------------

    #[test]
    fn a_combat_flip_refills_every_side_not_just_the_one_whose_turn_it_is() {
        // `sub_5205F0(..., 1792, 255, ...)`: side `255` is "any", so the enemy and the civilian are
        // refilled by the same pass that refills the player -- unlike `begin_turn_mp_restore`.
        let bodies = vec![
            (0usize, Some(59)),
            (1, Some(40)),
            (2, Some(31)),
            (3, Some(12)),
        ];
        assert_eq!(
            combat_flip_mp_restore(bodies),
            vec![(0, 59), (1, 40), (2, 31), (3, 12)]
        );
    }

    #[test]
    fn a_body_with_no_movement_snapshot_gets_no_balance_out_of_a_combat_flip() {
        // A vehicle/trader carries `None`, exactly as in `begin_turn_mp_restore`: `sub_51FCC0` is
        // only reached through `sub_516680(person)`, and a body that has no stats pool has nothing
        // to assign into.
        let bodies = vec![(0usize, None), (1, Some(59)), (2, None)];
        assert_eq!(combat_flip_mp_restore(bodies), vec![(1, 59)]);
    }

    #[test]
    fn the_combat_flip_refill_is_an_assignment_clamped_at_zero_not_an_addition() {
        // `sub_51FCC0` stores `max(0, sub_5165F0(person))` outright -- the same clamp
        // `begin_turn_mp_restore` carries, for the same reason.
        let bodies = vec![(0usize, Some(-30))];
        assert_eq!(combat_flip_mp_restore(bodies), vec![(0, 0)]);
    }
}
