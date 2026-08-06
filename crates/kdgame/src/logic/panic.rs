//! M7.6: panic -- `Scripts/Logic/panic.txt`, and the one roll that picks a body's mental state.
//!
//! # The table
//!
//! Seven rows, five columns: a `morale` THRESHOLD followed by four percentages in the fixed order
//! `normal`, `shock`, `panic`, `berserk`. `sub_57EC90` turns each row into a 20-byte record --
//! `int threshold` plus four floats of a CUMULATIVE distribution over `[0, 1]` (`* 0.01f`,
//! constant `0x3C23D70A` read byte for byte). A row whose percentages sum past `1.0 + 1 ulp`
//! (`0x3F800001`) drops the game with `CasusImprovisus`; all seven shipped rows come to exactly
//! 100.
//!
//! # Choosing a state (`sub_5834E0`, slot 3 of `StrategyDetail::UsualPanicSelector`)
//!
//! In this order, and the first three branches never touch the generator:
//!
//! 1. a set flag on the body (`+36`) forces `shock` outright;
//! 2. `sub_516670(body) == 8`, or bit `0x20000`, forces `normal` outright;
//! 3. a non-zero endurance counter is DECREMENTED and the previously chosen state is reused;
//! 4. otherwise the body's own `morale` is read and `sub_57FEE0` rolls.
//!
//! `sub_57FEE0` picks the first row whose threshold is `<= morale` (the thresholds descend `60..0`)
//! and then draws ONCE, returning the index of the first cumulative bound that is `>= roll`.
//!
//! # Panic is sticky, the other three are not
//!
//! `sub_583590` applies the result: it stores the state, and **sets the endurance counter to `4`
//! only for `panic`** -- for `normal`, `shock` and `berserk` the counter is cleared, so those are
//! re-rolled at every evaluation. That asymmetry is disassembler-grade and was not known before.
//!
//! # What each state does to the body
//!
//! Recovered from the four `*Behaviour` vtables; `BerserkBehaviour` inherits everything from
//! `UsualPanicBehaviour` except its final action slot.
//!
//! * `shock` -- freeze, roughly one second of game clock (`sub_5B8B80` compares elapsed against
//!   `1.0` and keeps reporting "still busy" until it passes).
//! * `panic` -- flee: with ammunition, build a candidate list and queue a move activity; with less
//!   than one round, drop the intent and do nothing at all (`sub_5B8C20`).
//! * `berserk` -- attack: pick the best assault weapon, switch to it if needed, check ammunition,
//!   act (`sub_5B8A40`).
//! * `normal` -- no behaviour object exists for it at all.
//!
//! ⚠️ **Not reproduced, and not guessed:** how a panicking body leaves the player's control.
//! `PanicPlayerDetails::PanicPlayerImp` is a single global singleton (`sub_5AD200`), which fits the
//! seven-slot turn ring, but no code assigning a body to it was found. Until it is, this module
//! decides a STATE and nothing more.
