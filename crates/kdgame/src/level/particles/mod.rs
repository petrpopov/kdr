//! The four particle systems the shipped maps actually place, reconstructed from the original
//! (`recon/annotations/kdgame.jsonl` @ `0x4D71E0`, `0x4D7860`, `0x4D4AA0`, `0x4D4910`, `0x4D4740`).
//!
//! This module is pure arithmetic: it owns spawning, integration, colour, size and the sprite
//! rectangle each particle occupies, and nothing about the GPU. The renderer turns
//! [`ParticleSprite`]s into billboards exactly as it already does for halos.
//!
//! **Four classes, four genuinely different laws.** They are NOT variations of one particle:
//! * [`SelectionSystem`] (`SelectionEffect`, `small_selection`) — the odd one out: not scenery at
//!   all but the interface's own ring of lights under the SELECTED body, spawned by a selection
//!   rather than by a map placement, and a pure function of `(centre, clock)` with no per-particle
//!   state. See its own doc for what is measured and what is inferred.
//! * [`FireSystem`] (`FireEffect`, `small_flame`) — radial XY speed plus an upward speed, no
//!   acceleration at all, and the only WARM colour in the set (`R:G:B = 1 : 0.7 : 0.5`).
//! * [`SmokeSystem`] (`SmokeEffect` = `vapour_1`/`vapour_2`, `HeavySmokeEffect` = `heavy_smoke_1`)
//!   — analytic ballistics `p0 + v*t + a*t^2/2`, flat grey colour. `HeavySmokeEffect` is the same
//!   class minus three options, so both are this one type (recon @ `0x4D4910`).
//! * [`FlySystem`] (`FlyEffect`, `firefly`) — no birth and no death at all: three unsynchronised
//!   sines whose radius pulses through zero, and a colour that never changes.
//!
//! **Deliberately faithful oddities**, each measured rather than assumed — do not "fix" them:
//! * `BirthRange` has no visible effect on smoke: the update rewrites the position analytically
//!   from the effect's origin in the same frame the particle is born, so the jitter never shows.
//! * `SizeRnd` likewise survives exactly one frame, because the update rewrites size from the
//!   effect's fields.
//! * `Vel.y` is never read: the radial XY speed comes from `Vel.x` for both axes.
//! * No system sorts its particles. For fire and fireflies the blend is additive and commutative,
//!   so it cannot matter; for smoke it is an ordinary alpha blend and the original simply does not
//!   care. Reproducing that is the point.

use super::effect_table::EffectDef;

mod basic;
mod beams;
mod bursts;
mod common;
mod factory;
mod lines;
mod spots;
mod system;
#[cfg(test)]
mod tests;

pub use self::basic::*;
pub use self::beams::*;
pub use self::bursts::*;
pub use self::common::*;
pub use self::lines::*;
pub use self::spots::*;
pub use self::system::*;
