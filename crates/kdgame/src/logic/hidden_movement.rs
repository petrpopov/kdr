//! M7.7: hidden movement -- which of the AI's actions the camera is allowed to show.
//!
//! The game menu carries ten checkboxes, `game.hidden_movement.<category>.<move|shoot>` over five
//! categories, and they light bits `8..17` of a mask the `Cameraman` singleton holds. **Base `255`
//! is always present** -- and since the two slot gates this module does model live inside that
//! base, no combination of checkboxes can switch the camera off wholesale. What bits `0..7` mean
//! individually is NOT known (the bug document says so explicitly), so nothing here reads them
//! beyond the two gates.
//!
//! `HiddenMovementConfigurator` (`sub_5104A0`) sets the mask when a turn starts: a computer side's
//! turn installs `sub_50DC20`'s computed value, the player's own turn installs `0`.
//!
//! # The matcher, and the shipped bug it exposes
//!
//! `sub_5284D0` decides whether one particular body may be shown:
//!
//! * a body of type `4` is shown unconditionally -- the mask is not consulted at all;
//! * a body of type `8` (vehicles) tests bit `0x4000` when its `+28` slot is occupied, or bit
//!   `0x10000` when it is empty;
//! * anything else takes its side category and tests exactly one bit: enemy `0x100`, friend
//!   `0x400`, neutral `0x1000`.
//!
//! Those are all `move` bits. The matcher never reads `0x200`, `0x800` or `0x2000` -- the
//! three `shoot` bits -- no matter which caller reached it, and both callers (`CameramanImp` slots
//! 3 and 4) run the same body. If slot 4 is indeed the shooting path, then the "shoot" checkboxes
//! of all three categories gate nothing and shooting follows the "move" ones. That is WIDER than
//! `docs/bugs/2026-08-06-hidden-movement-enemy-shoot-checkbox.md`, which records only a duplicated
//! pointer for the enemy category, and it is an INFERENCE until someone identifies slot 4's caller.
//!
//! # How showing actually happens
//!
//! Not by interrupting the turn tick. A match builds an `AIUtilsDetail::EntityFocus` and passes it
//! into the constructor of the activity itself (`sub_5AD870` -> `sub_5BB5D0`), so the camera is a
//! DECORATOR on the move/shoot activity. While it has not finished, the activity's handler answers
//! "not done", the leaf machine hands the frame back, and the player sees it; once it does, the
//! rest of the turn spins on in a single frame, invisibly.
//!
//! This module reproduces the MASK and the MATCHER. It drives no camera -- there is no activity
//! decorator chain in this port to hang one on. It also does NOT reproduce the configurator
//! (`sub_50DC20`), which is where the shipped checkbox defect actually lives: [`CameraMask::for_computer_turn`]
//! takes an already-assembled checkbox word, so the duplicated pointer has no place to show itself
//! here.

/// The base the original always ORs in for a computer side's turn.
pub const BASE_MASK: u32 = 255;

/// The gate bit the move slot tests before consulting the matcher.
pub const MOVE_SLOT_GATE: u32 = 0x2;
/// The gate bit the shoot slot tests.
pub const SHOOT_SLOT_GATE: u32 = 0x10;

/// The checkbox bits this module needs, named for the ROLE the matcher gives them.
///
/// ⚠️ These are NOT the config-key names. `docs/bugs/2026-08-06-hidden-movement-enemy-shoot-checkbox.md`
/// records the shipped defect: bit `0x200` is lit by the *enemy MOVE* key, not the enemy shoot one,
/// because the original's own configurator repeats a pointer. Naming a constant after the key it
/// "should" belong to would bake that defect into this port's vocabulary, so each name here says
/// which bit the MATCHER reads for which candidate.
///
/// Two of the ten checkbox bits (`0x8000` and `0x20000`) have no constant because nothing in this
/// module reads them -- the matcher consults neither.
pub const ENEMY_MOVE: u32 = 0x100;
/// Present so the tests can assert it is NEVER read. See the module doc.
pub const ENEMY_SHOOT: u32 = 0x200;
pub const FRIEND_MOVE: u32 = 0x400;
/// Present so the tests can assert it is NEVER read.
pub const FRIEND_SHOOT: u32 = 0x800;
pub const NEUTRAL_MOVE: u32 = 0x1000;
/// Present so the tests can assert it is NEVER read.
pub const NEUTRAL_SHOOT: u32 = 0x2000;
/// The bit the matcher reads for a vehicle that carries somebody.
pub const TECH_CREWED: u32 = 0x4000;
/// The bit the matcher reads for a vehicle that does not.
pub const TECH_EMPTY: u32 = 0x10000;

/// Which side a candidate belongs to, from the camera's own point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Category code `0`.
    Neutral,
    /// Category code `1`.
    Enemy,
    /// Category code `2`.
    Friend,
    /// Any other code -- never shown.
    Other(i32),
}

impl Category {
    /// Classify the original's own category code.
    #[must_use]
    pub fn from_code(code: i32) -> Category {
        match code {
            0 => Category::Neutral,
            1 => Category::Enemy,
            2 => Category::Friend,
            other => Category::Other(other),
        }
    }

    /// The single mask bit this category's visibility is decided by. `None` for [`Category::Other`].
    ///
    /// Always the MOVE bit -- the matcher never reads a shoot bit. See the module doc.
    #[must_use]
    pub fn move_bit(self) -> Option<u32> {
        match self {
            Category::Neutral => Some(NEUTRAL_MOVE),
            Category::Enemy => Some(ENEMY_MOVE),
            Category::Friend => Some(FRIEND_MOVE),
            Category::Other(_) => None,
        }
    }
}

/// What a candidate is, as far as the matcher is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Candidate {
    /// Body type `4` -- shown unconditionally.
    AlwaysShown,
    /// Body type `8`: a vehicle, and whether it is crewed.
    Vehicle { crewed: bool },
    /// Anything else, classified by side.
    Body(Category),
}

/// Which slot is asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Move,
    Shoot,
}

impl Slot {
    /// The gate bit this slot tests before the matcher runs.
    #[must_use]
    pub const fn gate_bit(self) -> u32 {
        match self {
            Slot::Move => MOVE_SLOT_GATE,
            Slot::Shoot => SHOOT_SLOT_GATE,
        }
    }
}

/// The camera's own mask for the turn in progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CameraMask(pub u32);

impl CameraMask {
    /// The mask a computer side's turn installs: the base, plus whichever checkbox bits are set.
    #[must_use]
    pub fn for_computer_turn(checkboxes: u32) -> Self {
        CameraMask(BASE_MASK | checkboxes)
    }

    /// The mask the player's own turn installs -- empty.
    #[must_use]
    pub fn for_player_turn() -> Self {
        CameraMask(0)
    }

    /// `sub_5284D0`: may this candidate be shown at all? Does NOT consult the slot gate.
    #[must_use]
    pub fn matches(self, candidate: Candidate) -> bool {
        match candidate {
            Candidate::AlwaysShown => true,
            Candidate::Vehicle { crewed } => {
                if crewed {
                    self.0 & TECH_CREWED != 0
                } else {
                    self.0 & TECH_EMPTY != 0
                }
            }
            Candidate::Body(category) => match category.move_bit() {
                Some(bit) => self.0 & bit != 0,
                None => false,
            },
        }
    }

    /// The whole decision: the slot's gate bit, then the matcher.
    #[must_use]
    pub fn shows(self, slot: Slot, candidate: Candidate) -> bool {
        self.0 & slot.gate_bit() != 0 && self.matches(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two slot gates are DIFFERENT bits, and the tests must be able to tell them apart:
    /// with only `0x2` set, the move slot passes its gate and the shoot slot does not, and with
    /// only `0x10` set it is the other way round. Without this, swapping the two constants would
    /// leave every other test in this file green.
    #[test]
    fn the_two_slot_gates_are_not_interchangeable() {
        let move_only = CameraMask(MOVE_SLOT_GATE | ENEMY_MOVE);
        assert!(move_only.shows(Slot::Move, Candidate::Body(Category::Enemy)));
        assert!(!move_only.shows(Slot::Shoot, Candidate::Body(Category::Enemy)));

        let shoot_only = CameraMask(SHOOT_SLOT_GATE | ENEMY_MOVE);
        assert!(!shoot_only.shows(Slot::Move, Candidate::Body(Category::Enemy)));
        assert!(shoot_only.shows(Slot::Shoot, Candidate::Body(Category::Enemy)));

        assert_ne!(Slot::Move.gate_bit(), Slot::Shoot.gate_bit());
    }

    // B1 -- type 4 shown unconditionally, even with empty mask

    #[test]
    fn always_shown_passes_with_empty_mask() {
        assert!(
            CameraMask(0).matches(Candidate::AlwaysShown),
            "type 4 is shown unconditionally, mask is not consulted"
        );
    }

    // B2 -- vehicle, four combinations + cross checks

    #[test]
    fn vehicle_crewed_with_crewed_bit() {
        assert!(CameraMask(TECH_CREWED).matches(Candidate::Vehicle { crewed: true }));
    }

    #[test]
    fn vehicle_crewed_without_crewed_bit() {
        assert!(!CameraMask(0).matches(Candidate::Vehicle { crewed: true }));
    }

    #[test]
    fn vehicle_empty_with_empty_bit() {
        assert!(CameraMask(TECH_EMPTY).matches(Candidate::Vehicle { crewed: false }));
    }

    #[test]
    fn vehicle_empty_without_empty_bit() {
        assert!(!CameraMask(0).matches(Candidate::Vehicle { crewed: false }));
    }

    #[test]
    fn vehicle_crewed_with_only_empty_bit() {
        assert!(
            !CameraMask(TECH_EMPTY).matches(Candidate::Vehicle { crewed: true }),
            "crewed vehicle must not match on TECH_EMPTY"
        );
    }

    #[test]
    fn vehicle_empty_with_only_crewed_bit() {
        assert!(
            !CameraMask(TECH_CREWED).matches(Candidate::Vehicle { crewed: false }),
            "empty vehicle must not match on TECH_CREWED"
        );
    }

    // B3 -- three categories, each by its own move bit

    #[test]
    fn enemy_matches_on_enemy_move() {
        assert!(CameraMask(ENEMY_MOVE).matches(Candidate::Body(Category::Enemy)));
        assert!(!CameraMask(0).matches(Candidate::Body(Category::Enemy)));
    }

    #[test]
    fn friend_matches_on_friend_move() {
        assert!(CameraMask(FRIEND_MOVE).matches(Candidate::Body(Category::Friend)));
        assert!(!CameraMask(0).matches(Candidate::Body(Category::Friend)));
    }

    #[test]
    fn neutral_matches_on_neutral_move() {
        assert!(CameraMask(NEUTRAL_MOVE).matches(Candidate::Body(Category::Neutral)));
        assert!(!CameraMask(0).matches(Candidate::Body(Category::Neutral)));
    }

    // B4 -- shoot bits are never read

    #[test]
    fn shoot_bits_do_not_show_any_category() {
        let mask = CameraMask(ENEMY_SHOOT | FRIEND_SHOOT | NEUTRAL_SHOOT);
        assert!(
            !mask.matches(Candidate::Body(Category::Enemy)),
            "shoot bits are never read -- enemy must not show"
        );
        assert!(
            !mask.matches(Candidate::Body(Category::Friend)),
            "shoot bits are never read -- friend must not show"
        );
        assert!(
            !mask.matches(Candidate::Body(Category::Neutral)),
            "shoot bits are never read -- neutral must not show"
        );
    }

    #[test]
    fn move_bits_show_all_categories_even_without_shoot_bits() {
        let mask = CameraMask(ENEMY_MOVE | FRIEND_MOVE | NEUTRAL_MOVE);
        assert!(mask.matches(Candidate::Body(Category::Enemy)));
        assert!(mask.matches(Candidate::Body(Category::Friend)));
        assert!(mask.matches(Candidate::Body(Category::Neutral)));
    }

    // B5 -- Slot::Shoot goes through the same matcher

    #[test]
    fn shoot_slot_uses_enemy_move_bit() {
        let mask = CameraMask(BASE_MASK | ENEMY_MOVE);
        assert!(
            mask.shows(Slot::Shoot, Candidate::Body(Category::Enemy)),
            "shoot slot reads move bits -- this is the original's bug"
        );
        let mask_only_shoot = CameraMask(BASE_MASK | ENEMY_SHOOT);
        assert!(
            !mask_only_shoot.shows(Slot::Shoot, Candidate::Body(Category::Enemy)),
            "shoot slot does NOT read shoot bits -- this is the original's bug"
        );
    }

    // B6 -- slot gates

    #[test]
    fn move_slot_requires_move_gate_bit() {
        let mask_with_move = CameraMask(BASE_MASK | ENEMY_MOVE);
        assert!(mask_with_move.shows(Slot::Move, Candidate::Body(Category::Enemy)));
        let mask_no_base = CameraMask(ENEMY_MOVE);
        assert!(
            !mask_no_base.shows(Slot::Move, Candidate::Body(Category::Enemy)),
            "move slot requires MOVE_SLOT_GATE (0x2), which is in BASE_MASK"
        );
    }

    #[test]
    fn shoot_slot_requires_shoot_gate_bit() {
        let mask_with_base = CameraMask(BASE_MASK | ENEMY_MOVE);
        assert!(mask_with_base.shows(Slot::Shoot, Candidate::Body(Category::Enemy)));
        let mask_no_base = CameraMask(ENEMY_MOVE);
        assert!(
            !mask_no_base.shows(Slot::Shoot, Candidate::Body(Category::Enemy)),
            "shoot slot requires SHOOT_SLOT_GATE (0x10), which is in BASE_MASK"
        );
    }

    // B7 -- player turn: matches(AlwaysShown) is true but shows is false

    #[test]
    fn player_turn_shows_nothing() {
        let mask = CameraMask::for_player_turn();
        assert_eq!(mask.0, 0);
        // AlwaysShown matches the matcher...
        assert!(
            mask.matches(Candidate::AlwaysShown),
            "type 4 passes the matcher even on an empty mask"
        );
        // ...but does not pass any slot gate.
        assert!(
            !mask.shows(Slot::Move, Candidate::AlwaysShown),
            "player turn gate blocks everything, including AlwaysShown"
        );
        assert!(
            !mask.shows(Slot::Shoot, Candidate::AlwaysShown),
            "player turn gate blocks everything, including AlwaysShown"
        );
    }

    // B8 -- computer turn mask always has base

    #[test]
    fn computer_turn_always_includes_base() {
        assert_eq!(
            CameraMask::for_computer_turn(0).0,
            BASE_MASK,
            "computer turn with no checkboxes still has base"
        );
        assert_eq!(
            CameraMask::for_computer_turn(ENEMY_MOVE).0,
            BASE_MASK | ENEMY_MOVE
        );
    }

    // B9 -- unknown category

    #[test]
    fn unknown_category_never_matches() {
        let cat = Category::from_code(7);
        assert_eq!(cat, Category::Other(7));
        assert!(cat.move_bit().is_none());
        assert!(
            !CameraMask(u32::MAX).matches(Candidate::Body(cat)),
            "Other category has no move bit, so no mask can show it"
        );
    }

    // B10 -- from_code for the three known codes

    #[test]
    fn from_code_known() {
        assert_eq!(Category::from_code(0), Category::Neutral);
        assert_eq!(Category::from_code(1), Category::Enemy);
        assert_eq!(Category::from_code(2), Category::Friend);
        assert_ne!(Category::from_code(1), Category::Neutral);
    }
}
