//! M7.0b: ONE shot, end to end -- from "may this body fire at all" to "the target's HP pool after".
//!
//! Каркас. Тело реализации пишется по спецификации `/tmp/m7impl/spec-attack.md`.
//!
//! Every step of the arithmetic already existed and is NOT re-implemented here. This module is the
//! ORDER those steps run in, and the branch points between them:
//!
//! ```text
//! shot::mp_cost        -- can this weapon fire in this mode, and what does it cost?
//! shot::line_of_fire   -- does anything stand in the way?
//! accuracy::shot_accuracy -- what are the odds, after the cone gate?
//! rng::Lehmer          -- the draw
//! damage::amount_after_armour_and_range / route -- what the hit is worth
//! health::Health::apply_delta -- where it lands
//! ```
//!
//! Deliberately free of `level::scene`: the inputs are small owned/borrowed structs, so the whole
//! path is testable without a level, a GPU or a running game -- the same discipline
//! [`super::pick`] applies to [`super::pick::BodyCandidate`].
//!
//! ⚠️ **This module decides nothing about WHO fires at WHOM.** Target choice belongs to the AI
//! (M7.2) and to the player's cursor; this is the resolver both of them call.
