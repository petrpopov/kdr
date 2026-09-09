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
//! # The matchers, and the shipped bug they expose
//!
//! `sub_5284D0` decides whether one particular body may be shown -- KDR-144's second recon pass
//! (`docs/audit/2026-09-09-kdr144-vehicle-stop-and-camera.md` §2) read it byte-for-byte:
//!
//! * a body of type `4` is shown unconditionally -- the mask is not consulted at all;
//! * a body of SIDE `8` (civilian) splits by CLASS, not by crew: the `+0x1C` vtable slot the
//!   branch calls is the constant `AsVehicle` marker (`0x514BB0` `return this` on
//!   `VehicleEntity`, `0x4ED350` `return 0` elsewhere), so a VEHICLE of side 8 tests bit
//!   `0x4000` (`civilian_vehicles.move`) and a LIVING body of side 8 tests bit `0x10000`
//!   (`civilian_humans_traders.move`). The older "crewed vs empty vehicle" reading of those two
//!   bits is RETIRED: the crew is never consulted;
//! * anything else takes its side class and tests exactly one bit: enemy `0x100`, friend
//!   `0x400`, neutral `0x1000` (side 1 "nobody" maps to the neutral class k=0; side 4 to
//!   friend k=2; side 2 to the AI-group class, which the port pins to enemy k=1).
//!
//! Those are all `move` bits. The MOVE matcher never reads `0x200`, `0x800` or `0x2000` -- the
//! three `shoot` bits. ⭐ KDR-84: that resolved the old open question "if slot 4 is the shooting
//! path, the shoot checkboxes gate nothing" -- slot 4 is NOT the shooting path. The slot-to-factory
//! mapping is: slot 3 (`sub_52AB50`) ← the move factory `sub_5AD870`; slot 4 (`sub_52AC50`) ← the
//! ROTATE factory `sub_5ADFC0`; slot 7 (`sub_52AD60`) ← the SHOT factory `sub_5AE2E0`; slot 8
//! (`sub_52AEC0`) ← the THROW factory `sub_5AE600`. The shot/throw slots ask their OWN matcher
//! ([`CameraMask::matches_shoot`], `sub_5285A0`), which reads exactly the shoot bits -- and the
//! shipped duplicated pointer still lights `0x200` from the enemy MOVE key, so the defect this
//! module reproduces is about which KEY drives the bit, not about the bit being dead.
//!
//! # How showing actually happens
//!
//! Not by interrupting the turn tick. A match builds an `AIUtilsDetail::EntityFocus` and passes it
//! into the constructor of the activity itself (`sub_5AD870` -> `sub_5BB5D0`), so the camera is a
//! DECORATOR on the move/shoot activity. While it has not finished, the activity's handler answers
//! "not done", the leaf machine hands the frame back, and the player sees it; once it does, the
//! rest of the turn spins on in a single frame, invisibly.
//!
//! This module reproduces the MASK, the MATCHER and — since `PLAN.md` A2 — the configurator's own
//! key scan ([`checkboxes`], [`CHECKBOX_TABLE`]), duplicated pointer and all. It drives no camera:
//! there is no activity decorator chain in this port to hang one on.

/// The base the original always ORs in for a computer side's turn.
pub const BASE_MASK: u32 = 255;

/// The gate bit the move slot tests before consulting the matcher.
pub const MOVE_SLOT_GATE: u32 = 0x2;
/// The gate bit the shoot slot tests.
pub const SHOOT_SLOT_GATE: u32 = 0x10;
/// ⭐ KDR-84: the gate bit the SHOT camera (CameramanImp slot 7, `sub_52AD60`) tests. Part of
/// [`BASE_MASK`], so a computer turn always admits the question -- what the checkboxes decide is
/// only the same-team arm (see [`CameraMask::matches_shoot`]).
pub const SHOT_GATE: u32 = 0x4;
/// The gate bit the THROW camera (slot 8 of the cameraman) tests. Not consulted by this port yet:
/// the throw factory's camera question is slot 8's own, with the same shape as slot 7.
pub const THROW_GATE: u32 = 0x8;

/// The checkbox bits this module needs, named for the ROLE the matcher gives them.
///
/// ⚠️ These are NOT the config-key names. `docs/bugs/2026-08-06-hidden-movement-enemy-shoot-checkbox.md`
/// records the shipped defect: bit `0x200` is lit by the *enemy MOVE* key, not the enemy shoot one,
/// because the original's own configurator repeats a pointer. Naming a constant after the key it
/// "should" belong to would bake that defect into this port's vocabulary, so each name here says
/// which bit the MATCHER reads for which candidate.
///
/// Read by [`CameraMask::matches_shoot`] (`sub_5285A0`) -- the SHOT/THROW camera's own matcher.
pub const ENEMY_MOVE: u32 = 0x100;
/// ⭐ KDR-84: read by [`CameraMask::matches_shoot`] (slot 7/8). Lit at the shipped data by the
/// enemy MOVE key -- the duplicated pointer, see [`CHECKBOX_TABLE`].
pub const ENEMY_SHOOT: u32 = 0x200;
pub const FRIEND_MOVE: u32 = 0x400;
/// ⭐ KDR-84: read by [`CameraMask::matches_shoot`].
pub const FRIEND_SHOOT: u32 = 0x800;
pub const NEUTRAL_MOVE: u32 = 0x1000;
/// ⭐ KDR-84: read by [`CameraMask::matches_shoot`].
pub const NEUTRAL_SHOOT: u32 = 0x2000;
/// The bit the matcher reads for a VEHICLE of side 8 (civilian) -- the `civilian_vehicles.move`
/// checkbox.
///
/// ⭐ KDR-144: the branch is `cmp eax,8` on the SIDE byte (`sub_516670`), then a call through the
/// entity's own vtable slot `+0x1C` (`0x528572`) -- the constant "am I a vehicle" marker, NOT a
/// crew probe. `sub_598770`'s crew count is never read here.
pub const CIVILIAN_VEHICLE_MOVE: u32 = 0x4000;
/// The bit the matcher reads for a LIVING body of side 8 -- `civilian_humans_traders.move`.
pub const CIVILIAN_HUMAN_MOVE: u32 = 0x10000;
/// ⭐ KDR-84: the SHOOT half of the side-8 vehicle pair, read by `sub_5285A0`.
pub const CIVILIAN_VEHICLE_SHOOT: u32 = 0x8000;
/// ⭐ KDR-84: the SHOOT half of the side-8 living pair.
pub const CIVILIAN_HUMAN_SHOOT: u32 = 0x20000;

/// `sub_50DC20`'s checkbox scan, as a table: which settings key lights which bit.
///
/// The configurator does not name its keys — it walks indices `9..=18` of the pointer table
/// `off_7035F8` and asks `sub_522910` for each (`sub_522910(i)` = `sub_48F550(off_7035F8[i])`),
/// ORing in `0x100 << (i - 9)`. This array is that slice of the table, dumped out of the image at
/// `0x7035F8`, paired with the bit each index contributes.
///
/// ⛔ **Entry `1` is not a typo — it is the shipped defect.** Indices `9` and `10` hold the SAME
/// pointer (`0x6827BC`), so bit `0x200` is lit by the enemy **move** key and
/// `game.hidden_movement.enemy_related.shoot` is read by nothing in the whole image, despite being
/// registered by `sub_4908A0` and having a checkbox in the options screen. This port reproduces the
/// defect rather than fixing it; the record is
/// `docs/bugs/2026-08-06-hidden-movement-enemy-shoot-checkbox.md`.
pub const CHECKBOX_TABLE: [(&str, u32); 10] = [
    ("game.hidden_movement.enemy_related.move", 0x100),
    ("game.hidden_movement.enemy_related.move", 0x200),
    ("game.hidden_movement.friend_related.move", 0x400),
    ("game.hidden_movement.friend_related.shoot", 0x800),
    ("game.hidden_movement.neutral_related.move", 0x1000),
    ("game.hidden_movement.neutral_related.shoot", 0x2000),
    ("game.hidden_movement.civilian_vehicles.move", 0x4000),
    ("game.hidden_movement.civilian_vehicles.shoot", 0x8000),
    ("game.hidden_movement.civilian_humans_traders.move", 0x10000),
    (
        "game.hidden_movement.civilian_humans_traders.shoot",
        0x20000,
    ),
];

/// Assemble the checkbox word `sub_50DC20` ORs over [`BASE_MASK`], given a way to read a settings
/// flag by key.
///
/// Takes a lookup rather than the config type itself so this module stays free of
/// `crate::core` — `crate::core::config::SystemConfig::flag` is what the game passes.
///
/// With the shipped data every key resolves to its registered default of `1`
/// (`crate::core::config::DEFAULTS`), so this returns all ten bits and the camera shows the AI's
/// moves. That is the original's out-of-the-box behaviour.
#[must_use]
pub fn checkboxes(flag: impl Fn(&str) -> bool) -> u32 {
    CHECKBOX_TABLE
        .iter()
        .filter(|(key, _)| flag(key))
        .fold(0, |word, (_, bit)| word | bit)
}

/// Which side a candidate belongs to, from the camera's own point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Category code `0`.
    Neutral,
    /// Category code `1`.
    Enemy,
    /// Category code `2`.
    Friend,
    /// ⭐ KDR-144: side 8, class VEHICLE -- the side-8 arm of `sub_5284D0` (bit `0x4000`).
    CivilianVehicle,
    /// ⭐ KDR-144: side 8, class LIVING -- the side-8 arm of `sub_5284D0` (bit `0x10000`).
    CivilianHuman,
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
    /// Always the MOVE bit -- the MOVE matcher never reads a shoot bit. See the module doc.
    #[must_use]
    pub fn move_bit(self) -> Option<u32> {
        match self {
            Category::Neutral => Some(NEUTRAL_MOVE),
            Category::Enemy => Some(ENEMY_MOVE),
            Category::Friend => Some(FRIEND_MOVE),
            // ⭐ KDR-144: side 8 splits by CLASS -- a vehicle takes the `civilian_vehicles` bit,
            // a living body the `civilian_humans_traders` one (`sub_5284D0` @0x528565..0x52858D).
            Category::CivilianVehicle => Some(CIVILIAN_VEHICLE_MOVE),
            Category::CivilianHuman => Some(CIVILIAN_HUMAN_MOVE),
            Category::Other(_) => None,
        }
    }

    /// ⭐ KDR-84: the single SHOOT-checkbox bit this category's shot visibility is decided by --
    /// `sub_5285A0`'s own ladder, the mirror of [`Self::move_bit`]. `None` for [`Category::Other`].
    #[must_use]
    pub fn shoot_bit(self) -> Option<u32> {
        match self {
            Category::Neutral => Some(NEUTRAL_SHOOT),
            Category::Enemy => Some(ENEMY_SHOOT),
            Category::Friend => Some(FRIEND_SHOOT),
            Category::CivilianVehicle => Some(CIVILIAN_VEHICLE_SHOOT),
            Category::CivilianHuman => Some(CIVILIAN_HUMAN_SHOOT),
            Category::Other(_) => None,
        }
    }
}

/// What a candidate is, as far as the matcher is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Candidate {
    /// Body type `4` -- shown unconditionally.
    AlwaysShown,
    /// Anything else, classified by side (and, for side 8, by body class).
    ///
    /// ⭐ KDR-144: the old `Vehicle { crewed }` arm is retired -- the matcher's vehicle bit
    /// belongs to SIDE 8 only, and every other side's vehicle takes that side's class like any
    /// living body would (the `sub_576130` group class ignores body class outside side 8).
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

    /// ⭐ KDR-84 — `sub_5285A0`, the SHOOT matcher the port did not model until now: the mirror of
    /// [`Self::matches`] that reads the SHOOT checkbox bits (`0x200`/`0x800`/`0x2000`, and the
    /// side-8 pair `0x8000`/`0x20000`) instead of the move ones.
    ///
    /// This is the matcher CameramanImp slot 7 asks in the SAME-TEAM arm of the shot rule
    /// (`sub_52AD60`), about the SHOOTER. The shipped checkbox defect carries over unchanged: bit
    /// `0x200` is lit by the enemy MOVE key (`off_7035F8[10]` repeats `off_7035F8[9]`), so with the
    /// shipped data an enemy's own-team shot passes even though no key writes the enemy shoot bit.
    ///
    /// ⚠️ `Candidate::AlwaysShown` (type 4) also passes here, matching `sub_5285A0`'s own head --
    /// which, like `sub_5284D0`'s, additionally requires the body to hold a weapon. The shot
    /// factory guarantees that on this path (no weapon, no shot), so the port keeps the candidate
    /// alone; there is no second source of "armed" to consult.
    #[must_use]
    pub fn matches_shoot(self, candidate: Candidate) -> bool {
        match candidate {
            Candidate::AlwaysShown => true,
            Candidate::Body(category) => match category.shoot_bit() {
                Some(bit) => self.0 & bit != 0,
                None => false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped install has no `system.cfg` keys at all, so every checkbox falls through to its
    /// registered default of `1` and the whole word lights up. This is the case the port used to
    /// get wrong -- it hard-coded `0` and the camera followed nobody.
    #[test]
    fn the_shipped_defaults_light_every_checkbox() {
        let word = checkboxes(|key| crate::core::config::SystemConfig::parse("").flag(key));
        assert_eq!(
            word, 0x3FF00,
            "all ten bits 0x100..0x20000 must be set at the shipped defaults"
        );
        let mask = CameraMask::for_computer_turn(word);
        assert!(mask.shows(Slot::Move, Candidate::Body(Category::Enemy)));
        assert!(mask.shows(Slot::Shoot, Candidate::Body(Category::Enemy)));
    }

    /// ⛔ The shipped defect, pinned so nobody "fixes" it: clearing the enemy SHOOT key changes
    /// nothing, because `off_7035F8[10]` repeats the enemy MOVE pointer. Clearing the enemy MOVE
    /// key clears BOTH bits.
    #[test]
    fn the_enemy_shoot_checkbox_is_wired_to_nothing() {
        let shoot_off = crate::core::config::SystemConfig::parse(
            "game.hidden_movement.enemy_related.shoot \"0\"\r\n",
        );
        assert_eq!(
            checkboxes(|key| shoot_off.flag(key)),
            0x3FF00,
            "the enemy shoot key must not affect the word at all"
        );

        let move_off = crate::core::config::SystemConfig::parse(
            "game.hidden_movement.enemy_related.move \"0\"\r\n",
        );
        let word = checkboxes(|key| move_off.flag(key));
        assert_eq!(word & ENEMY_MOVE, 0);
        assert_eq!(
            word & ENEMY_SHOOT,
            0,
            "the duplicated pointer means one key clears two bits"
        );
    }

    /// Every bit the table claims is the one `sub_50DC20` ORs for that index: `0x100 << (i - 9)`.
    #[test]
    fn the_table_reproduces_the_configurators_bit_ladder() {
        for (index, (_, bit)) in CHECKBOX_TABLE.iter().enumerate() {
            assert_eq!(
                *bit,
                0x100u32 << index,
                "index {} of off_7035F8[9..]",
                index
            );
        }
    }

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

    // B2 -- side 8 splits by CLASS: vehicle vs living, each by its own bit (`0x528565..0x52858D`)

    #[test]
    fn a_side8_vehicle_matches_the_civilian_vehicles_bit() {
        assert!(CameraMask(CIVILIAN_VEHICLE_MOVE).matches(Candidate::Body(Category::CivilianVehicle)));
        assert!(!CameraMask(0).matches(Candidate::Body(Category::CivilianVehicle)));
        assert!(
            !CameraMask(CIVILIAN_HUMAN_MOVE).matches(Candidate::Body(Category::CivilianVehicle)),
            "the vehicle class must not leak onto the humans bit"
        );
    }

    #[test]
    fn a_side8_living_body_matches_the_civilian_humans_bit() {
        assert!(CameraMask(CIVILIAN_HUMAN_MOVE).matches(Candidate::Body(Category::CivilianHuman)));
        assert!(!CameraMask(0).matches(Candidate::Body(Category::CivilianHuman)));
        assert!(
            !CameraMask(CIVILIAN_VEHICLE_MOVE).matches(Candidate::Body(Category::CivilianHuman)),
            "the living class must not leak onto the vehicles bit"
        );
    }

    /// The shoot half of the side-8 pair, `sub_5285A0`'s own bits.
    #[test]
    fn side8_shoot_bits_mirror_the_move_bits() {
        assert!(
            CameraMask(CIVILIAN_VEHICLE_SHOOT).matches_shoot(Candidate::Body(Category::CivilianVehicle))
        );
        assert!(
            CameraMask(CIVILIAN_HUMAN_SHOOT).matches_shoot(Candidate::Body(Category::CivilianHuman))
        );
        assert!(
            !CameraMask(CIVILIAN_VEHICLE_MOVE).matches_shoot(Candidate::Body(Category::CivilianVehicle))
        );
    }

    /// ⭐ KDR-144 (глазной прогон 09.09, пункт 2.5): машина стороны ИГРОКА (носитель, принявший
    /// сторону севшего бойца) — это НЕ «техника с экипажем», а обычный кандидат класса friend:
    /// камера следует за ней по чекбоксу «свои», а не по «техника на уровне».
    #[test]
    fn a_player_side_vehicle_takes_the_friend_class() {
        assert!(CameraMask(FRIEND_MOVE).matches(Candidate::Body(Category::Friend)));
        assert!(!CameraMask(CIVILIAN_VEHICLE_MOVE).matches(Candidate::Body(Category::Friend)));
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
