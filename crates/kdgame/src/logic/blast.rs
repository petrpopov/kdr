//! M7.0c: a thrown grenade and the blast it delivers TO LIVING BODIES.
//!
//! Каркас. Тело реализации пишется по спецификации `/tmp/m7impl/spec-blast.md`.
//!
//! The arithmetic already exists and is not re-implemented here; this module is the wiring, the
//! same way [`super::attack`] is the wiring for a shot:
//!
//! ```text
//! grenade::max_throw_distance   -- may this body reach that far at all?
//! grenade::throw_accuracy_percent -- did the throw land where it was aimed?
//! explosion::body_falloff       -- how much of the blast survives the gap to each body
//! damage::route                 -- what each surviving damage entry is worth
//! health::Health::apply_delta   -- where it lands
//! damage::tears_the_body_apart  -- and whether the body comes apart
//! ```
//!
//! ⚠️ **Two different falloff curves exist and they are NOT interchangeable.**
//! [`super::explosion::falloff`] is the OBJECT curve (a fixed one-metre plateau) and is what
//! [`super::explosion::Blast::breaks_body`] uses when deciding whether scenery gives way.
//! [`super::explosion::body_falloff`] is the LIVING-BODY curve (a plateau of one third of the
//! blast radius, then an inverse cube) and is the only one this module may use. Both were
//! disassembled separately -- see `explosion`'s own notes.
