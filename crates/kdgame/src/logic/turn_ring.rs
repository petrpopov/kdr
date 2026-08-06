//! M7.1: the turn driver in the original's own shape -- a SEVEN-slot ring of side players ticked
//! EVERY FRAME, `sub_557150`.
//!
//! [`super::turn`]'s [`super::turn::TurnManager`] models turn passing as a discrete request ("pass
//! the turn now"), because when it was written this port had no AI and nothing to tick. The
//! original has no such call at all: `sub_510280` (slot 3 of `UsualLogicFrame`'s vtable) drives
//! `sub_557150` once per frame, and a side ends its turn by REPORTING that it is done from inside
//! its own tick. M7 needs that shape, because an AI turn is computed and shown in the same frame.
//!
//! # `sub_557150`, read off the decompilation
//!
//! The container is `{ current: u32; slots: [BasePlayer*; 7] }`. `current == 7` is its own sentinel
//! for "no turn has begun yet" ([`NO_TURN`]). A side player is ticked through vtable slot 2 (byte
//! offset `+8`) with a single `int*` argument: `NULL` for a side that is not the current one, and a
//! pointer to a zeroed local for the current one. `*arg == 1` on return means "my side has finished
//! its turn".
//!
//! ```text
//! if slots[0] == NULL: return                        -- the whole driver is gated on SLOT 0
//! if current == 7:
//!     current = 0
//!     fire {slots[0].side_code, phase 0}             -- "began"
//!     return                                         -- nothing is ticked on this frame
//! for i in 0..7: if slots[i] && i != current: slots[i]->tick(NULL)
//! done = 0; slots[current]->tick(&done)
//! if done == 1:
//!     fire {slots[current].side_code, phase 1}       -- "ended"
//!     if sub_5C3800() != 0 && slots[current].side_code == 4:
//!         goto FIRE_BEGAN                            -- out of combat the PLAYER keeps the turn
//!     do { current = (current + 1) % 7 } while slots[current] == NULL
//!     switch slots[current].side_code:               -- 2/4/8 only; any other code sends nothing
//!         2 -> "game_new_enemy_turn"   4 -> "game_new_turn"   8 -> "game_new_neutral_turn"
//!     FIRE_BEGAN: fire {slots[current].side_code, phase 0}
//! ```
//!
//! Three details of that listing are easy to lose and each is reproduced deliberately:
//!
//! * the driver's opening guard tests **slot 0 specifically**, not "any occupied slot" -- a ring
//!   whose slot 0 is empty does nothing at all, however many later slots are filled;
//! * the ring advance is a `do`/`while`, so it always moves at least one slot and then skips empty
//!   ones -- it can never sit still on a `done` report;
//! * on the out-of-combat player branch the "ended" event still fires and is immediately followed
//!   by a fresh "began" event for the SAME side, with `current` unmoved and no `game_new_*`
//!   message in between.
//!
//! `sub_5C3800` is the combat-mode flag this port already carries (see [`super::turn`]'s own
//! "out-of-combat special case" section): it returns non-zero exactly when the game is OUT of
//! combat, which is why the parameter here is named for what the branch DOES.
//!
//! # What this module is not
//!
//! It does not schedule, drive or contain any AI, and it is not wired to the scene or to any key --
//! that is the next task. [`super::turn`] keeps [`super::turn::Side`] and
//! [`super::turn::begin_turn_mp_restore`]; this ring is the thing that will eventually call them.
