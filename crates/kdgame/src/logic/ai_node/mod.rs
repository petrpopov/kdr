//! The behaviour tree's leaf -- a node IS a state machine, `sub_59CCE0`.
//!
//! An AI side's turn is one tick of its tree root (`sub_557040`, root in `ComputerPlayer+12`), and
//! the tick returns a completion fraction the progress bar divides by the tree's own weight (a leaf
//! weighs `1.0`, a `SubteamNode` the sum of its children).
//!
//! # The driver's contract
//!
//! ```text
//! done = 0.0
//! if previous action is still playing (sub_5B8750): return done      -- no switch at all
//! if NOT in combat (sub_5C3800 != 0): report the turn played out, return 1.0
//! loop:
//!     match state:                                   -- the node's own field, +0x28
//!         0..=5 -> keep = handler()                  -- handler returns a bool
//!         7     -> if the sub-machine finished, state = 3; leave the loop IMMEDIATELY,
//!                  without consulting `keep`
//!         _     -> leave the loop, `keep` unchanged
//!     if keep { continue }                           -- a true answer re-dispatches THIS FRAME
//! finish: sub_5B8160 decides the fraction, return it
//! ```
//!
//! Two things in there are load-bearing and easy to lose:
//!
//! * **The fraction is binary.** `sub_5B8160` returns `1.0` when the node's phase is `3` or its
//!   list source is exhausted, and `0.0` otherwise -- never anything between.
//! * **Only `thinkAttack` ever returns true**, which is what lets an attack resolve and then keep
//!   the machine running in the same frame. The other five always report false.
//!
//! **The whole machine sits behind the combat gate**: out of combat a leaf does not think at all,
//! it declares the turn spent and returns `1.0`.
//!
//! # The six states and where they go
//!
//! Names are the engine's own -- it prints them (`|F|thinkBase:` and so on).
//!
//! | state | goes to | when |
//! |---|---|---|
//! | `thinkBase` | `WeaponSearch` | no usable weapon |
//! | | `Attack` | a target was found |
//! | | `KitTake` (7) | an item cell is parked on the node (the case used to be read as "PursueLastSeen", but its handler's own strings, `sub_5B8230`, name a medkit) |
//! | | itself | otherwise, asking for a retry |
//! | `thinkLookRound` | `Attack` | a target was found |
//! | | `Base` | the three-step sweep finished |
//! | | itself | mid-sweep |
//! | `thinkAttack` | `WeaponSearch` | the weapon stopped being usable |
//! | | `Return2Base` | the target is gone ("врагов нет - на базу") -- and NOTHING else |
//! | | itself | an interrupt fired; the code decides the phase, not the state |
//! | | itself | still turning onto the target -- the ONLY handler that re-dispatches |
//! | `thinkReturn2Base` | `Base` | home reached, or no route left to walk |
//! | | itself | still walking |
//! | `thinkWeaponSearch` | `WeaponTake` | a weapon site is known AND a route was built |
//! | | itself | otherwise |
//! | `thinkWeaponTake` | `Return2Base` | taken, lost, or no route |
//! | | itself | still approaching |
//!
//! A separate INTERRUPT field (`+0x24`) carries a CODE, not a flag, and `thinkAttack` switches on
//! it: `7` ends the turn where the body stands, `4`/`5` retake the turn from the top, `1` puts the
//! target in an ignore list and re-decides in the same frame. See
//! [`crate::logic::activity::Interrupt`] and `tick_attack`'s own doc -- M8.1 read `sub_59CEB0` in
//! full and corrected a revision that sent all three to `Return2Base`.
//!
//! ⚠️ It is not the state field (`+0x28`) -- the shared `7` is a coincidence, and conflating them
//! would fuse two different machines.
//!
//! # What this module is, and is not
//!
//! It reproduces the DISPATCH and the TRANSITIONS -- the shape recon recovered. The bodies of the
//! states are stubs with the recovered transition conditions expressed as inputs, because what each
//! one does to the world (route building, weapon comparison, firing) reaches into subsystems the
//! port either lacks or has not tied to the AI yet.
//!
//! ⚠️ **Evidence level: decompiler pseudocode, not disassembly.** Recon note `0x59CCE0` carries
//! status `partial` and says so about ITSELF -- the six state bodies were read, but nothing in
//! them was checked against the instruction stream, and the sweep angles were not either. Who
//! writes the state field's own value `7` was not found in any of the six. So the dispatcher's
//! SHAPE is recovered and this table's conditions are a faithful transcription of that reading --
//! neither is disassembler-grade the way `hit_zone` or `attack::hits` are.

use super::activity::{Interrupt, TurnPhase};
use super::movepoints::Gait;
use serde::{Deserialize, Serialize};

mod assault;
mod civilian;
#[cfg(test)]
#[path = "tests/civilian_tests.rs"]
mod civilian_tests;
mod hex_comparator;
mod inputs;
mod leaf;
mod patrol;
#[cfg(test)]
mod tests;

pub use self::assault::*;
pub use self::civilian::*;
pub use self::hex_comparator::*;
pub use self::inputs::*;
pub use self::leaf::*;
pub use self::patrol::*;

/// The interrupt value the original checks its own interrupt field against.
pub const INTERRUPT_VALUE: i32 = 7;

/// How many times `Base` retries before it gives up and looks around.
///
/// PROVED BY DISASSEMBLER, `FixedEnemyNode::thinkBase` (`sub_59D950`):
///
/// ```asm
/// 0x0059df68  inc  dword ptr [edi + 0x38]
/// 0x0059df6b  mov  eax, dword ptr [edi + 0x38]
/// 0x0059df71  cmp  eax, dword ptr [0x697c28]
/// 0x0059df77  jge  0x59dfcb
/// ```
///
/// and the dword at `0x697c28` is `03 00 00 00`. It is a memory operand, not the immediate
/// Hex-Rays prints -- see [`ASSAULT_RETRY_LIMIT`], which is a DIFFERENT dword with a DIFFERENT
/// value.
pub const RETRY_LIMIT: u32 = 3;

/// The same counter for `AssaultEnemyNode::thinkFixed`, and it is **not the same number**.
///
/// PROVED BY DISASSEMBLER (`sub_5A6650`):
///
/// ```asm
/// 0x005a6931  inc  dword ptr [esi + 0x2c]
/// 0x005a6934  mov  eax, dword ptr [esi + 0x2c]
/// 0x005a693a  cmp  eax, dword ptr [0x697c40]
/// 0x005a6940  jge  0x5a6990
/// ```
///
/// and the dword at `0x697c40` is `02 00 00 00`. Both handlers increment FIRST and compare the new
/// value, so a `fixed` body stands still for two turns and sweeps on the third, while an `assault`
/// body stands still for ONE and sweeps on the second.
///
/// ⚠️ Hex-Rays prints both thresholds as immediates (`>= 3`, `>= 2`) and hides that each is a
/// separate `.rdata` dword. The values happen to be right; the reading is not.
pub const ASSAULT_RETRY_LIMIT: u32 = 2;

/// The step value at which the look-round sweep is over.
///
/// The sweep runs its field through `0 -> 1 -> 2` and leaves for `Base` when it reads `2`, so this
/// is `2` and the sweep costs three ticks, not four.
pub const LOOK_STEPS: u32 = 2;

/// The port's OWN bound on how many times one frame may re-dispatch. The original has no such
/// bound.
pub const MAX_STEPS_PER_FRAME: u32 = 32;

/// How many cells the ignore list of one node may hold.
///
/// The original's list is a `std::set` (`this+88` on `FixedEnemyNode`, `this+120` on
/// `AssaultEnemyNode`) with no bound at all; a side can never see more enemies than the
/// level spawned, so this is a memory bound, not a behaviour one.
pub const IGNORED_TARGETS_CAP: usize = 16;

/// Дальность «слуха» группы в `sub_596A40(group, self, 0, &enemy, range)` —
/// на сколько юнитов расходится «я увидел врага!». У КАЖДОГО класса своя константа в своём
/// обработчике, и это не один общий параметр:
///
/// * `34.0` — `FixedEnemyNode::thinkBase`, `[ДИЗ 0x697c20: movss xmm0, [0x697c20]]`, байты
///   `00 00 08 42` = `34.0f` (кэш-аннотация 5A13D0, обе константы сверены байтами образа);
/// * [`AI_ALERT_RANGE_ASSAULT`] (`22.0`) — штурмовик и патруль.
pub const AI_ALERT_RANGE_FIXED: f32 = 34.0;

/// `22.0` у штурмового класса (`0x697c3c`, `00 00 b0 41` — думаюFixed/
/// thinkLookRound/thinkPursuit) и у патрульного (`0x697c30` — thinkPatrol, а также ветки
/// «я увидел врага!» thinkThingTake/thinkCure/thinkPursuit). Гвардия слышит дальше всех —
/// стоит на посту и потому держит большую связь.
pub const AI_ALERT_RANGE_ASSAULT: f32 = 22.0;
