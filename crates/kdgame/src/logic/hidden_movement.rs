//! M7.7: hidden movement -- which of the AI's actions the camera is allowed to show.
//!
//! The game menu carries ten checkboxes, `game.hidden_movement.<category>.<move|shoot>` over five
//! categories, and they light bits `8..17` of a mask the `Cameraman` singleton holds. **Base `255`
//! is always present**, so no combination of checkboxes produces an uninterrupted progress bar.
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
//! ⚠️ **Those are all `move` bits.** The matcher never reads `0x200`, `0x800` or `0x2000` -- the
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
//! decorator chain in this port to hang one on.
