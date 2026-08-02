//! M5.4: which of the original's thirteen cursor managers a given cursor/selection state resolves
//! to (`sub_56ED30`), reduced to a pure, table-driven function so it can be unit-tested without a
//! window, a picked ray, or a GPU frame anywhere near it -- the task brief's own requirement
//! ("вынеси её в тестируемую функцию, не хороня в обработчике событий").
//!
//! # The thirteen managers, and which ones this port models
//!
//! Original order (this IS the encoding of the original's own index, per the task brief): `0 Null
//! · 1 Use · 2 Menu · 3 Hack · 4 Move · 5 Select · 6 Rotate · 7 Attack · 8 Landing · 9 Shipment ·
//! 10 Treatment · 11 Swap · 12 Debug`. This port's tactical slice only needs the six that
//! `sub_56ED30`'s own selection chain (below) can actually reach with the state this crate tracks
//! today (no rotate mode, no landing/shipment/treatment/swap/debug/hack workflow exists yet) --
//! [`CursorManager`] carries exactly those six, not all thirteen.
//!
//! # The selection chain (`sub_56ED30`), literally
//!
//! ```text
//! over UI                                -> Menu   (2)
//! nothing selected                        -> Select (5)
//! [rotate mode -> Rotate (6), not modeled by this port]
//! target == the selected entity itself    -> Null   (0)
//! target is an enemy                      -> Attack (7)
//! target is any other entity              -> idx = 4*(team(target)==PLAYER) + 1
//!                                             -> Select (5) for the player's own team,
//!                                                Use (1) for anyone else
//! no entity, but a hex under the cursor    -> Move   (4)
//! [named object with bit 0x20 -> Move/Use, not modeled: this port has no named-object registry]
//! ```
//!
//! [`choose_cursor_manager`] is exactly this chain, with the "nothing hit at all" case (no entity,
//! no hex either -- the trace's own kind-1 MISS outcome) falling through to `Null`, since there is
//! nothing here for any manager to act on.
//!
//! # `TargetSide::Enemy` is currently unreachable from this crate's own data
//!
//! [`TargetSide`] keeps all three sides (`Player`/`Enemy`/`Other`) because the CHAIN's shape
//! genuinely depends on all three -- collapsing `Enemy`/`Other` into one would silently drop the
//! `Attack` branch from a function whose whole job is representing the chain faithfully, and this
//! module's own tests exercise `Enemy` directly. What this crate cannot do YET is *resolve* a
//! real placed body's [`TargetSide`]: `crate::level::scene::PopulationPlacement::team` is a raw
//! spawn-table string (`"specops"`, `"mercenaries"`, `"player"`, ...), and no side-encoding table
//! (`sub_549160`'s `player`/`p` -> `4` mapping, generalised to every OTHER team string) has been
//! recovered anywhere in this crate's corpus. The one mapping that IS a corpus fact --
//! `team == "player"` -> [`crate::logic::squad::PLAYER_TEAM`] -- is exactly what
//! [`crate::level::scene::GameScene`] uses to resolve `TargetSide::Player`; every other team
//! currently resolves to `TargetSide::Other`, never `TargetSide::Enemy` (see
//! `oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry). `Attack` is therefore reachable from this
//! function's tests but not yet from a live session -- a future session that recovers the side
//! table only has to change ONE call site (`GameScene`'s own resolver), not this chain.

/// Which of the original's cursor managers this port can currently reach, encoding the same index
/// the disassembly does (`impl` note on each variant) purely for cross-reference -- nothing in
/// this crate reads the numeric value back out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorManager {
    /// `0`: the hovered entity IS the one already selected -- nothing to do.
    Null,
    /// `1`: hovering a non-enemy, non-player-team entity (or, per the task brief, a named object
    /// this port does not model).
    Use,
    /// `2`: the cursor is over the UI/a modal -- the tactical trace does not even run.
    Menu,
    /// `4`: no entity under the cursor, but a hex is -- the move-preview manager
    /// (`MoveCursorMgr::test`, `sub_563700`) that also computes and colours the route.
    Move,
    /// `5`: either nothing is selected yet, or the hovered entity is on the player's own team.
    Select,
    /// `7`: the hovered entity is an enemy.
    Attack,
}

/// The three-way classification [`choose_cursor_manager`]'s entity branch needs -- see the module
/// doc's note on why `Enemy` is real in this TYPE even though nothing in this crate can produce it
/// from live data yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetSide {
    Player,
    Enemy,
    Other,
}

/// What the cursor's trace found this frame, reduced to exactly what
/// [`choose_cursor_manager`]'s chain branches on. `Entity::is_selected` is `target == selected`
/// (`sub_56ED30`'s own identity check, not a team/side comparison).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorTarget {
    Nothing,
    Entity { is_selected: bool, side: TargetSide },
    Hex,
}

/// `sub_56ED30`, reproduced as a pure function over already-resolved inputs -- see the module doc
/// for the exact chain this implements and for which branches this port's data cannot reach yet.
#[must_use]
pub fn choose_cursor_manager(
    over_ui: bool,
    has_selection: bool,
    target: CursorTarget,
) -> CursorManager {
    if over_ui {
        return CursorManager::Menu;
    }
    if !has_selection {
        return CursorManager::Select;
    }
    match target {
        CursorTarget::Entity {
            is_selected: true, ..
        } => CursorManager::Null,
        CursorTarget::Entity {
            side: TargetSide::Enemy,
            ..
        } => CursorManager::Attack,
        CursorTarget::Entity {
            side: TargetSide::Player,
            ..
        } => CursorManager::Select,
        CursorTarget::Entity {
            side: TargetSide::Other,
            ..
        } => CursorManager::Use,
        CursorTarget::Hex => CursorManager::Move,
        CursorTarget::Nothing => CursorManager::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELF: CursorTarget = CursorTarget::Entity {
        is_selected: true,
        side: TargetSide::Player,
    };
    const ENEMY: CursorTarget = CursorTarget::Entity {
        is_selected: false,
        side: TargetSide::Enemy,
    };
    const FRIENDLY: CursorTarget = CursorTarget::Entity {
        is_selected: false,
        side: TargetSide::Player,
    };
    const OTHER: CursorTarget = CursorTarget::Entity {
        is_selected: false,
        side: TargetSide::Other,
    };

    #[test]
    fn over_ui_always_wins_menu_regardless_of_everything_else() {
        for (has_selection, target) in [
            (false, CursorTarget::Nothing),
            (true, SELF),
            (true, ENEMY),
            (true, CursorTarget::Hex),
        ] {
            assert_eq!(
                choose_cursor_manager(true, has_selection, target),
                CursorManager::Menu
            );
        }
    }

    #[test]
    fn nothing_selected_is_always_select_unless_over_ui() {
        for target in [
            CursorTarget::Nothing,
            ENEMY,
            FRIENDLY,
            OTHER,
            CursorTarget::Hex,
        ] {
            assert_eq!(
                choose_cursor_manager(false, false, target),
                CursorManager::Select
            );
        }
    }

    #[test]
    fn hovering_the_selected_entity_itself_is_null() {
        assert_eq!(
            choose_cursor_manager(false, true, SELF),
            CursorManager::Null
        );
    }

    #[test]
    fn hovering_an_enemy_is_attack() {
        assert_eq!(
            choose_cursor_manager(false, true, ENEMY),
            CursorManager::Attack
        );
    }

    #[test]
    fn hovering_a_player_team_entity_that_is_not_the_selection_is_select() {
        assert_eq!(
            choose_cursor_manager(false, true, FRIENDLY),
            CursorManager::Select
        );
    }

    #[test]
    fn hovering_any_other_entity_is_use() {
        assert_eq!(
            choose_cursor_manager(false, true, OTHER),
            CursorManager::Use
        );
    }

    #[test]
    fn hovering_a_bare_hex_with_no_entity_is_move() {
        assert_eq!(
            choose_cursor_manager(false, true, CursorTarget::Hex),
            CursorManager::Move
        );
    }

    #[test]
    fn hovering_nothing_at_all_with_a_selection_falls_back_to_null() {
        assert_eq!(
            choose_cursor_manager(false, true, CursorTarget::Nothing),
            CursorManager::Null
        );
    }
}
