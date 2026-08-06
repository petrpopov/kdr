//! M7.4: the behaviour tree's leaf -- a node IS a state machine, `sub_59CCE0`.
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
//! | | `PursueLastSeen` (7) | no target, but a remembered enemy position |
//! | | `LookRound` | the retry counter reached `3` |
//! | | itself | otherwise, asking for a retry |
//! | `thinkLookRound` | `Attack` | a target was found |
//! | | `Base` | the three-step sweep finished |
//! | | itself | mid-sweep |
//! | `thinkAttack` | `LookRound` / `Return2Base` | its own inner sub-state says so |
//! | | itself | still turning onto the target |
//! | `thinkReturn2Base` | `Base` | home reached, or no route left to walk |
//! | | itself | still walking |
//! | `thinkWeaponSearch` | `WeaponTake` | a weapon site is known AND a route was built |
//! | | itself | otherwise |
//! | `thinkWeaponTake` | `Return2Base` | taken, lost, or no route |
//! | | itself | still approaching |
//!
//! A separate INTERRUPT field (`+0x24`) is checked for the value `7` across most states and cleared
//! with a log line. ⚠️ It is not the state field (`+0x28`) -- the shared `7` is a coincidence, and
//! conflating them would fuse two different machines.
//!
//! # What this module is, and is not
//!
//! It reproduces the DISPATCH and the TRANSITIONS -- the shape recon recovered. The bodies of the
//! states are stubs with the recovered transition conditions expressed as inputs, because what each
//! one does to the world (route building, weapon comparison, firing) reaches into subsystems the
//! port either lacks or has not tied to the AI yet. Every stub says so in its own doc rather than
//! pretending to be the original.
