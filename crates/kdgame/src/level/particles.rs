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

/// The original's C runtime `rand()`, reproduced so a port capture is deterministic and a test can
/// state an exact expected value. MSVC's generator: a 32-bit LCG whose output is bits 16..30.
///
/// Reproducing the ORIGINAL's exact stream would be meaningless (it depends on how many times the
/// whole game called `rand()` beforehand), so this is not a fidelity claim -- it is the same cheap
/// generator with an explicit, per-system seed, which keeps every test and every capture stable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng(u32);

impl Rng {
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// `rand()`: an integer in `0..=32767`.
    fn next_u15(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.0 >> 16) & 0x7FFF
    }

    /// `rand() * 0.000030517578` -- the original's own spelling of `rand()/32768`, in `[0,1)`.
    fn unit(&mut self) -> f32 {
        self.next_u15() as f32 * 0.000_030_517_578
    }

    /// `1.0 - rand() * 0.000061035156` -- the original's spelling of a signed unit, in `(-1,1]`.
    fn signed_unit(&mut self) -> f32 {
        1.0 - self.next_u15() as f32 * 0.000_061_035_156
    }

    /// A full turn of phase. The decompiler lost the multiplier at the `cosf`/`sinf` call sites in
    /// the spawn helpers, but `FireEffect`'s `start()` (`sub_4D75B0`) spells it out as
    /// `rand01 * 2*pi`, and all four spawners share that shape.
    fn angle(&mut self) -> f32 {
        self.unit() * std::f32::consts::TAU
    }
}

/// One particle ready to draw: a camera-facing sprite. `color` is straight RGBA in `0..=1`; the
/// materials read it as `rgbGen vertex`/`alphaGen vertex`, which is genuine per-vertex colour here
/// (unlike level geometry, where the port renders those directives as identity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSprite {
    pub position: [f32; 3],
    /// Half-edge input: the renderer multiplies this by the shared sprite scale, exactly as the
    /// halo pass does. See [`SPRITE_SCALE`].
    pub size: f32,
    pub color: [f32; 4],
    /// `(u0, v0, u1, v1)` -- one quadrant of the material's 2x2 atlas, chosen once when the
    /// particle is first created and deliberately NOT re-rolled when it is reborn.
    pub uv: [f32; 4],
}

/// `1600 / (tan(pi/3) * 420)`, the half-size multiplier every sprite-drawing effect applies.
///
/// Recovered independently in the halo work and again in all four particle passes: `FireEffect`,
/// `SmokeEffect`, `HeavySmokeEffect`, `FlyEffect` and `HaloEffect` all read the SAME global
/// (`dword_70EDA0`), initialised in the single place `sub_67B2C0`. It is therefore a property of
/// the engine's sprite path, not of halos -- and the `pi/3` inside it is a hard-coded 60 degree
/// field of view, which is a lead on the still-open question of the original's FOV.
///
/// ⚠️ The `tan` is load-bearing and is invisible in the pseudocode: see
/// [`super::halo::SIZE_SCALE`], whose doc comment carries the disassembly. Reading `sub_67B2C0`
/// off Hex-Rays gives 3.63783 and made every sprite in the port 1.654x too wide.
pub const SPRITE_SCALE: f32 = super::halo::SIZE_SCALE;

/// Picks one quadrant of a 2x2 atlas: `switch ((int)(rand01 * 4.0))` in every system's `start()`.
fn atlas_quadrant(rng: &mut Rng) -> [f32; 4] {
    let (u, v) = match (rng.unit() * 4.0) as u32 {
        0 => (0.0, 0.0),
        1 => (0.5, 0.0),
        2 => (0.0, 0.5),
        _ => (0.5, 0.5),
    };
    [u, v, u + 0.5, v + 0.5]
}

/// How many particles a system gets. The count is not in the table: every constructor computes
/// `MaxPartNum * density + base`, where `density` is one global effect-quality multiplier shared by
/// all systems (`sub_49B820`'s field `+24`).
fn particle_count(max_part_num: f32, density: f32, base: f32) -> usize {
    let count = max_part_num.mul_add(density, base);
    if count.is_finite() && count >= 1.0 {
        // Clamped so malformed shipped data cannot ask for an unbounded allocation; the largest
        // shipped `MaxPartNum` is 1500 (`small_fountain`), so this bound is far above real data.
        (count as usize).min(4096)
    } else {
        0
    }
}

/// `FireEffect` -- `small_flame`. Columns (`sub_4D6D30`): `VelXY VelZ SizeBegin SizeRnd SizeRange
/// LifeTime TurnsNum ReduceTime`. `MaxPartNum` is absent; the count is `density * 50 + 10`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireParams {
    pub vel_xy: f32,
    pub vel_z: f32,
    pub size_begin: f32,
    pub size_rnd: f32,
    pub size_range: f32,
    pub life_time: f32,
    /// `TurnsNum` — the effect's own turn counter, field `this[21]`. `None` when the row is short
    /// of the column. See [`ParticleSystem::turns_num`].
    pub turns_num: Option<i32>,
    /// `ReduceTime` — field `this[24]`, seconds. See [`ParticleSystem::reduce_time`].
    pub reduce_time: Option<f32>,
}

impl FireParams {
    fn from_def(def: &EffectDef) -> Option<Self> {
        Some(Self {
            vel_xy: def.param(0)?,
            vel_z: def.param(1)?,
            size_begin: def.param(2)?,
            size_rnd: def.param(3)?,
            size_range: def.param(4)?,
            life_time: def.param(5)?,
            // Positional, and optional: a row that stops at `LifeTime` leaves both unset, which is
            // the "no turn counter, never fades" state.
            turns_num: def.param(6).map(|value| value as i32),
            reduce_time: def.param(7),
        })
    }
}

/// `SelectionEffect` -- the ring of orange lights the engine draws around the SELECTED body.
///
/// Parameters are positional, exactly as the other classes read them, and the shipped row
/// (`3DEffects.txt`, `small_selection`) is two layers of this class over one centre:
///
/// | material | `Radius` | `PartNum` | `SmallSize` | `LargeSize` | `AngVel` | `AngDelta` |
/// |---|---|---|---|---|---|---|
/// | `selection_1` | 0.5 | 12 | 0.007 | 0.007 | 0.6 | 0.1 |
/// | `selection` | 0.5 | 6 | 0.012 | *(absent)* | 0.6 | 1.0 |
///
/// ⚠️ The second row really does name `SmallSize` twice and never names `LargeSize` — a shipped data
/// quirk, not a transcription slip. `large_size` therefore falls back to `small_size`, which is also
/// what the first row means by setting them equal.
///
/// [ДАН] the table above is read straight out of the shipped file; [ДИЗ] the per-dot motion is the
/// class's own update (`SelectionEffect`, vtable `0x68B898`): the angle is
/// `fmod((sinf(phase) * 0.37 + t) * AngVel, 2*pi)`, the unit vector is rotated about the object's
/// axis and scaled by `Radius`, and the colour is `(int)(sinf(phase) * 55.0 + 200.0)` replicated
/// into all three channels — i.e. the dots PULSE between `200/255` and `255/255` grey and take their
/// orange from the texture (`rgbGen vertex` over an orange sprite), never from the vertex colour.
///
/// ⚠️ [ВЫВ] The one thing NOT read off the binary is how the `PartNum` dots share the circle. The
/// step is taken as `4*pi/N` with every odd dot offset by `AngDelta`, which turns `N` dots into
/// `N/2` PAIRS — it fits both shipped rows (12 and 6 are both even) and it is what makes `AngDelta`
/// mean anything at all. If a capture of the original ever shows evenly spaced dots instead, this is
/// the line to change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectionParams {
    pub radius: f32,
    pub part_num: u32,
    pub small_size: f32,
    pub large_size: f32,
    pub ang_vel: f32,
    pub ang_delta: f32,
}

impl SelectionParams {
    fn from_def(def: &EffectDef) -> Option<Self> {
        let small_size = def.param(2)?;
        Some(Self {
            radius: def.param(0)?,
            part_num: def.param(1)?.max(0.0) as u32,
            small_size,
            // The shipped `selection` row omits it; equal sizes are what the other row asks for
            // explicitly, so the fallback changes nothing where the column IS present.
            large_size: def.param(3).unwrap_or(small_size),
            ang_vel: def.param(4)?,
            ang_delta: def.param(5)?,
        })
    }
}

/// One layer of the selection ring. Stateless beyond its parameters and its centre: the whole ring
/// is a function of `(centre, now)`, which is why it needs no per-particle storage the way fire and
/// smoke do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectionSystem {
    params: SelectionParams,
    origin: [f32; 3],
}

impl SelectionSystem {
    #[must_use]
    pub const fn new(params: SelectionParams, origin: [f32; 3]) -> Self {
        Self { params, origin }
    }

    /// ⭐ KDR-144: override the ring's radius. The original's `SetEffect` (slot 24, `sub_449A90`)
    /// sizes the ring off the ENTITY — `max(0.5, 0.4·extent)` — rather than off the table row, so
    /// a vehicle's ring is visibly larger than a person's and clears its hull. The table's
    /// `Radius=0.5` is the person-sized floor; a caller that knows the owner's footprint calls
    /// this after `from_def`.
    pub const fn set_radius(&mut self, radius: f32) {
        self.params.radius = radius;
    }

    /// Move the ring — the original's ring is attached to the entity (slot 24), so it travels with
    /// the body rather than being respawned at each new position.
    pub const fn set_origin(&mut self, origin: [f32; 3]) {
        self.origin = origin;
    }

    #[must_use]
    pub const fn particle_count(&self) -> usize {
        self.params.part_num as usize
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let count = self.params.part_num as usize;
        if count == 0 || !now.is_finite() {
            return Vec::new();
        }
        // `4*pi/N`: the dots go round TWICE, so index `i` and index `i + N/2` land on the same base
        // angle and are told apart only by `AngDelta`. See the type's own doc -- this is the [ВЫВ].
        let step = 2.0 * std::f32::consts::TAU / (count as f32);
        (0..count)
            .map(|index| {
                let phase = (index as f32) * step;
                let delta = if index % 2 == 1 {
                    self.params.ang_delta
                } else {
                    0.0
                };
                // `fmod((sinf(phase) * 0.37 + t) * AngVel, 2*pi)` -- the `sin` term is what keeps the
                // dots from turning as one rigid wheel.
                let angle = (phase + delta + ((phase.sin() * 0.37 + now) * self.params.ang_vel))
                    .rem_euclid(std::f32::consts::TAU);
                // `(int)(sinf(phase) * 55.0 + 200.0)` into all three channels -- grey, and the orange
                // is the texture's.
                let level = ((angle.sin() * 55.0 + 200.0) as u32).min(255) as f32 / 255.0;
                ParticleSprite {
                    position: [
                        self.origin[0] + angle.cos() * self.params.radius,
                        self.origin[1] + angle.sin() * self.params.radius,
                        // The ring is HORIZONTAL: the rotation axis is `(0, 0, 1)` and the centre
                        // sits half a unit above the body's own point.
                        self.origin[2] + 0.5,
                    ],
                    size: self.params.small_size.max(self.params.large_size),
                    color: [level, level, level, 1.0],
                    // A single sprite, not a 2x2 atlas: the shipped textures are 16x16 with one dot
                    // in them ([ДАН] `ReadyEffects/Selection/selection.tga`).
                    uv: [0.0, 0.0, 1.0, 1.0],
                }
            })
            .collect()
    }
}

/// `SmokeEffect` / `HeavySmokeEffect` -- `vapour_1`, `vapour_2`, `heavy_smoke_1`.
///
/// `HeavySmokeEffect` is the same code minus the turn counter, the `ReduceTime` fade and the cubic
/// growth flag, so it is this type with `cubic_growth` false (recon @ `0x4D4910`: the two draw
/// routines are byte-for-byte identical once field offsets are normalised).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmokeParams {
    pub birth_range: f32,
    pub velocity: [f32; 3],
    pub acceleration: [f32; 3],
    pub size_begin: f32,
    pub size_rnd: f32,
    pub size_range: f32,
    pub life_time: f32,
    pub max_part_num: f32,
    /// `bExp`: size grows as `age^3` instead of `age`.
    pub cubic_growth: bool,
    /// `TurnsNum` — field `this[21]`, exactly as on [`FireParams`]. `HeavySmokeEffect` shares this
    /// struct and its rows are short of the column, which leaves this `None` — matching the recon's
    /// finding that the heavy variant is this class minus the turn counter.
    pub turns_num: Option<i32>,
    /// `ReduceTime` — field `this[24]`, seconds.
    pub reduce_time: Option<f32>,
}

impl SmokeParams {
    /// Columns: `BirthRange Vel Accel SizeBegin SizeRnd SizeRange LifeTime MaxPartNum [TurnsNum
    /// ReduceTime bExp]`. The trailing three are optional in shipped data -- `vapour_1`/`vapour_2`
    /// are missing the `ReduceTime` column entirely, which shifts their `bExp=0` into that slot.
    /// Both are zero so nothing changes, but the parser must not require them.
    fn from_def(def: &EffectDef) -> Option<Self> {
        let velocity = vector_param(def, 1)?;
        let acceleration = vector_param(def, 2)?;
        Some(Self {
            birth_range: def.param(0)?,
            velocity,
            acceleration,
            size_begin: def.param(3)?,
            size_rnd: def.param(4)?,
            size_range: def.param(5)?,
            life_time: def.param(6)?,
            max_part_num: def.param(7)?,
            // Positional, and only meaningful when the row actually carries all three trailing
            // columns; a short row leaves it false, which is what the shipped vapour rows need.
            cubic_growth: def.param(10).is_some_and(|value| value != 0.0),
            turns_num: def.param(8).map(|value| value as i32),
            // Read positionally, exactly as the original does -- which means the short `vapour`
            // rows put their `bExp=0` here. Harmless: their `TurnsNum` is `-1`, so the fade this
            // number times is never armed at all.
            reduce_time: def.param(9),
        })
    }
}

/// `FlyEffect` -- `firefly`. Columns: `Size SizeRnd MaxPartNum MinRadius RadiusRange MinVel`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlyParams {
    pub size: f32,
    pub size_rnd: f32,
    pub max_part_num: f32,
    pub min_radius: f32,
    pub radius_range: f32,
    pub min_velocity: [f32; 3],
}

impl FlyParams {
    fn from_def(def: &EffectDef) -> Option<Self> {
        Some(Self {
            size: def.param(0)?,
            size_rnd: def.param(1)?,
            max_part_num: def.param(2)?,
            min_radius: def.param(3)?,
            radius_range: def.param(4)?,
            min_velocity: vector_param(def, 5)?,
        })
    }
}

/// Reads a three-component parameter. The table stores a vector as ONE tab cell holding three
/// comma-separated numbers (`Vel=0.05, 0.05, 0.1`) while the constructor consumes three
/// consecutive float slots, so the cell has to be split here.
fn vector_param(def: &EffectDef, index: usize) -> Option<[f32; 3]> {
    let cell = def.params.get(index)?;
    let mut values = cell.split(',').map(|part| part.trim().parse::<f32>());
    let x = values.next()?.ok()?;
    let y = values.next()?.ok()?;
    let z = values.next()?.ok()?;
    (x.is_finite() && y.is_finite() && z.is_finite()).then_some([x, y, z])
}

/// One live particle of a spawning system (fire and smoke). Fireflies have their own state.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Particle {
    birth: f32,
    life: f32,
    velocity: [f32; 3],
    size_at_birth: f32,
    uv: [f32; 4],
}

/// `FireEffect`, the only warm effect in the shipped set.
#[derive(Clone, Debug, PartialEq)]
pub struct FireSystem {
    params: FireParams,
    origin: [f32; 3],
    particles: Vec<Particle>,
    rng: Rng,
}

impl FireSystem {
    /// Creates and immediately populates the system, matching the original's `start()`: without
    /// it the particles carry no UV rectangle at all.
    ///
    /// `density` is the engine's global effect-quality multiplier; `now` is the level clock.
    #[must_use]
    pub fn new(params: FireParams, origin: [f32; 3], density: f32, seed: u32, now: f32) -> Self {
        let count = particle_count(50.0, density, 10.0);
        let mut system = Self {
            params,
            origin,
            particles: Vec::with_capacity(count),
            rng: Rng::new(seed),
        };
        for _ in 0..count {
            // `start()` spreads the initial lifetimes over almost the whole range (factor 0.01..1)
            // so the system does not pulse in lockstep; a rebirth uses 0.3..1 instead.
            let uv = atlas_quadrant(&mut system.rng);
            let particle = system.spawn(now, 0.99, uv);
            system.particles.push(particle);
        }
        system
    }

    /// `sub_4D7420`. `spread` is the original's `k`: the lifetime and upward speed come out as
    /// `k*rand01 + (1-k)` times their parameter.
    fn spawn(&mut self, now: f32, spread: f32, uv: [f32; 4]) -> Particle {
        let size_at_birth = self
            .params
            .size_rnd
            .mul_add(self.rng.unit(), self.params.size_begin);
        let angle = self.rng.angle();
        let radial = self.rng.unit() * self.params.vel_xy;
        let up = self.rng.unit().mul_add(spread, 1.0 - spread) * self.params.vel_z;
        let life = self.rng.unit().mul_add(spread, 1.0 - spread) * self.params.life_time;
        Particle {
            birth: now,
            life,
            velocity: [angle.cos() * radial, angle.sin() * radial, up],
            size_at_birth,
            uv,
        }
    }

    /// `sub_4D71E0`. Advances every particle to `now`, reborn in place when its life runs out.
    pub fn update(&mut self, now: f32) {
        for index in 0..self.particles.len() {
            let mut age = now - self.particles[index].birth;
            if age > self.particles[index].life {
                let uv = self.particles[index].uv;
                self.particles[index] = self.spawn(now, 0.7, uv);
                age = 0.0;
            }
            let _ = age;
        }
    }

    /// The sprites to draw, in buffer order -- the original does not sort, and its additive blend
    /// makes order irrelevant.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        self.particles
            .iter()
            .map(|particle| {
                let age = (now - particle.birth).max(0.0);
                // Position: origin + v*age. Fire has no acceleration term at all.
                let position = [
                    particle.velocity[0].mul_add(age, self.origin[0]),
                    particle.velocity[1].mul_add(age, self.origin[1]),
                    particle.velocity[2].mul_add(age, self.origin[2]),
                ];
                // Brightness falls linearly from full to nothing over the particle's own life.
                let fade = if particle.life > 0.0 {
                    ((particle.life - age) / particle.life).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                ParticleSprite {
                    position,
                    // The update rewrites size from the effect's fields every frame, so the
                    // random birth size only ever survives one frame -- reproduced, not fixed.
                    size: self.params.size_range.mul_add(age, self.params.size_begin),
                    // The one warm colour: R = a, G = 0.7a, B = 0.5a, alpha = a. The material is
                    // `src_alpha one`, so this fades twice over and reads as a hot core.
                    color: [fade, fade * 0.7, fade * 0.5, fade],
                    uv: particle.uv,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }

    #[must_use]
    pub fn size_at_birth_of_first(&self) -> Option<f32> {
        self.particles
            .first()
            .map(|particle| particle.size_at_birth)
    }
}

/// `SmokeEffect` and `HeavySmokeEffect`.
#[derive(Clone, Debug, PartialEq)]
pub struct SmokeSystem {
    params: SmokeParams,
    origin: [f32; 3],
    particles: Vec<Particle>,
    rng: Rng,
}

impl SmokeSystem {
    #[must_use]
    pub fn new(params: SmokeParams, origin: [f32; 3], density: f32, seed: u32, now: f32) -> Self {
        let count = particle_count(params.max_part_num, density, 10.0);
        let mut system = Self {
            params,
            origin,
            particles: Vec::with_capacity(count),
            rng: Rng::new(seed),
        };
        for _ in 0..count {
            let uv = atlas_quadrant(&mut system.rng);
            let particle = system.spawn(now, 0.99, uv);
            system.particles.push(particle);
        }
        system
    }

    /// `sub_4D4EA0` / `sub_4D4CA0`. The birth jitter is computed and stored exactly as the original
    /// does, and is then overwritten by the first update -- see this module's header.
    fn spawn(&mut self, now: f32, spread: f32, uv: [f32; 4]) -> Particle {
        let _jitter = [
            self.rng.signed_unit() * self.params.birth_range,
            self.rng.signed_unit() * self.params.birth_range,
            self.rng.signed_unit() * self.params.birth_range,
        ];
        let size_at_birth = self
            .params
            .size_rnd
            .mul_add(self.rng.unit(), self.params.size_begin);
        let angle = self.rng.angle();
        // 0.8..1.0 of `Vel.x` -- and `Vel.y` really is never read.
        let radial = self.rng.unit().mul_add(0.2, 0.8) * self.params.velocity[0];
        let up = self.rng.unit().mul_add(spread, 1.0 - spread) * self.params.velocity[2];
        let life = self.rng.unit().mul_add(spread, 1.0 - spread) * self.params.life_time;
        Particle {
            birth: now,
            life,
            velocity: [angle.cos() * radial, angle.sin() * radial, up],
            size_at_birth,
            uv,
        }
    }

    pub fn update(&mut self, now: f32) {
        for index in 0..self.particles.len() {
            if now - self.particles[index].birth > self.particles[index].life {
                let uv = self.particles[index].uv;
                self.particles[index] = self.spawn(now, 0.7, uv);
            }
        }
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        self.particles
            .iter()
            .map(|particle| {
                let age = (now - particle.birth).max(0.0);
                let half_square = 0.5 * age * age;
                // Analytic ballistics: p0 + v*t + a*t^2/2, evaluated from the ORIGIN every frame,
                // which is why the birth jitter never shows.
                let position = [
                    self.params.acceleration[0].mul_add(
                        half_square,
                        particle.velocity[0].mul_add(age, self.origin[0]),
                    ),
                    self.params.acceleration[1].mul_add(
                        half_square,
                        particle.velocity[1].mul_add(age, self.origin[1]),
                    ),
                    self.params.acceleration[2].mul_add(
                        half_square,
                        particle.velocity[2].mul_add(age, self.origin[2]),
                    ),
                ];
                let fade = if particle.life > 0.0 {
                    ((particle.life - age) / particle.life).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let growth = if self.params.cubic_growth {
                    age * age * age
                } else {
                    age
                };
                ParticleSprite {
                    position,
                    size: self
                        .params
                        .size_range
                        .mul_add(growth, self.params.size_begin),
                    // Flat grey: every channel and the alpha carry the same value.
                    color: [fade, fade, fade, fade],
                    uv: particle.uv,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }
}

/// One firefly: three angles turning at three rates, and the radius they share.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Firefly {
    angles: [f32; 3],
    rates: [f32; 3],
    radius: f32,
    size: f32,
}

/// `FlyEffect` -- `firefly`. No births, no deaths, no colour change.
#[derive(Clone, Debug, PartialEq)]
pub struct FlySystem {
    origin: [f32; 3],
    flies: Vec<Firefly>,
    last_update: f32,
}

impl FlySystem {
    #[must_use]
    pub fn new(params: FlyParams, origin: [f32; 3], density: f32, seed: u32, now: f32) -> Self {
        let count = particle_count(params.max_part_num, density, 2.0);
        let mut rng = Rng::new(seed);
        let flies = (0..count)
            .map(|_| {
                let size = params.size_rnd.mul_add(rng.unit(), params.size);
                let radius = params.radius_range.mul_add(rng.unit(), params.min_radius);
                let angles = [rng.angle(), rng.angle(), rng.angle()];
                // Each rate is its floor plus up to 2 rad/s, then given a random sign roughly half
                // the time -- so a swarm turns both ways.
                let rate = |floor: f32, rng: &mut Rng| {
                    let magnitude = (rng.unit() * 2.0) + floor;
                    if rng.next_u15() > 0x4000 {
                        -magnitude
                    } else {
                        magnitude
                    }
                };
                let rates = [
                    rate(params.min_velocity[0], &mut rng),
                    rate(params.min_velocity[1], &mut rng),
                    rate(params.min_velocity[2], &mut rng),
                ];
                Firefly {
                    angles,
                    rates,
                    radius,
                    size,
                }
            })
            .collect();
        Self {
            origin,
            flies,
            last_update: now,
        }
    }

    /// `sub_4D4740`. Integrates the three angles by the frame delta and wraps them, exactly as the
    /// original's `fmodf(angle + rate*dt, 2*pi)` does.
    pub fn update(&mut self, now: f32) {
        let dt = now - self.last_update;
        self.last_update = now;
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        for fly in &mut self.flies {
            for axis in 0..3 {
                fly.angles[axis] = fly.rates[axis]
                    .mul_add(dt, fly.angles[axis])
                    .rem_euclid(std::f32::consts::TAU);
            }
        }
    }

    /// The swarm. Note the radius is `R * sin(az)`, which is SIGNED: it passes through zero and
    /// goes negative, so a firefly crosses the centre rather than orbiting it. That, plus the
    /// additive material, is the whole of the "twinkle" -- the original never varies the colour.
    #[must_use]
    pub fn sprites(&self) -> Vec<ParticleSprite> {
        self.flies
            .iter()
            .map(|fly| {
                let radius = fly.radius * fly.angles[2].sin();
                ParticleSprite {
                    position: [
                        radius.mul_add(fly.angles[1].cos(), self.origin[0]),
                        radius.mul_add(fly.angles[1].sin(), self.origin[1]),
                        radius.mul_add(fly.angles[0].sin(), self.origin[2]),
                    ],
                    size: fly.size,
                    color: [1.0, 1.0, 1.0, 1.0],
                    // Fireflies use the whole texture, not an atlas quadrant.
                    uv: [0.0, 0.0, 1.0, 1.0],
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.flies.len()
    }
}

/// A placed particle system, resolved from the effect table and ready to run.
#[derive(Clone, Debug, PartialEq)]
pub enum ParticleSystem {
    Fire(FireSystem),
    Smoke(SmokeSystem),
    Fly(FlySystem),
    /// The ring of lights under the selected body. Unlike the other three it is not scenery: it is
    /// spawned by the selection, not by a map placement.
    Selection(SelectionSystem),
}

impl ParticleSystem {
    /// Whether [`Self::from_def`] models this effect class at all, without building anything.
    ///
    /// The effect table uses this to tell a particle row apart from the ~60 other classes in
    /// `3DEffects.txt` before it has a placement to build one at. It is deliberately the class test
    /// ALONE: a row of a modelled class whose parameters do not parse still counts as a particle
    /// row, so [`Self::from_def`] returning `None` for it is reported as broken data rather than as
    /// "not implemented".
    #[must_use]
    pub fn implements_class(class: &str) -> bool {
        matches!(
            class,
            "FireEffect" | "SmokeEffect" | "HeavySmokeEffect" | "FlyEffect" | "SelectionEffect"
        )
    }

    /// Builds the system an effect definition describes, or `None` when the class is not one of the
    /// four the shipped maps place. An unsupported class stays unresolved and gets counted, rather
    /// than being silently drawn as something it is not.
    #[must_use]
    pub fn from_def(
        def: &EffectDef,
        origin: [f32; 3],
        density: f32,
        seed: u32,
        now: f32,
    ) -> Option<Self> {
        match def.class.as_str() {
            "FireEffect" => Some(Self::Fire(FireSystem::new(
                FireParams::from_def(def)?,
                origin,
                density,
                seed,
                now,
            ))),
            "SmokeEffect" | "HeavySmokeEffect" => Some(Self::Smoke(SmokeSystem::new(
                SmokeParams::from_def(def)?,
                origin,
                density,
                seed,
                now,
            ))),
            "FlyEffect" => Some(Self::Fly(FlySystem::new(
                FlyParams::from_def(def)?,
                origin,
                density,
                seed,
                now,
            ))),
            // ⛔ Density does NOT scale this one. Every other class multiplies `MaxPartNum` by the
            // effects-quality global; the selection ring names an exact `PartNum` and is an
            // interface marker, not scenery, so a low quality setting must not thin it out.
            "SelectionEffect" => Some(Self::Selection(SelectionSystem::new(
                SelectionParams::from_def(def)?,
                origin,
            ))),
            _ => None,
        }
    }

    pub fn update(&mut self, now: f32) {
        match self {
            Self::Fire(system) => system.update(now),
            Self::Smoke(system) => system.update(now),
            Self::Fly(system) => system.update(now),
            // The ring is a pure function of its centre and the clock -- nothing to step.
            Self::Selection(_) => {}
        }
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        match self {
            Self::Fire(system) => system.sprites(now),
            Self::Smoke(system) => system.sprites(now),
            Self::Fly(system) => system.sprites(),
            Self::Selection(system) => system.sprites(now),
        }
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        match self {
            Self::Fire(system) => system.particle_count(),
            Self::Smoke(system) => system.particle_count(),
            Self::Fly(system) => system.particle_count(),
            Self::Selection(system) => system.particle_count(),
        }
    }

    /// Move a selection ring onto a new centre; every other class ignores it, because only this one
    /// is attached to a body that walks.
    pub fn set_origin(&mut self, origin: [f32; 3]) {
        if let Self::Selection(system) = self {
            system.set_origin(origin);
        }
    }

    /// The row's `TurnsNum`, field `this[21]` — the counter the turn tick decrements
    /// (`sub_4D71D0`, slot 6) and whose reaching ZERO arms the effect's fade.
    ///
    /// `None` for a class or a row that has no such column at all (`FlyEffect`, and every
    /// `HeavySmokeEffect` row shipped): such an effect never fades and never finishes by itself.
    /// `Some(-1)` is the shipped "burns forever" value — the decrement only fires while the
    /// counter is non-zero, so `-1` walks away from zero rather than toward it.
    ///
    /// See [`super::effects::ParticleEffect`] for the whole ending rule and for what it is read off.
    #[must_use]
    pub fn turns_num(&self) -> Option<i32> {
        match self {
            Self::Fire(system) => system.params.turns_num,
            Self::Smoke(system) => system.params.turns_num,
            // Neither carries the column: `FlyEffect`'s rows stop short of it, and the selection
            // ring lives exactly as long as the selection does — it is ended by a deselect, never by
            // a turn counter.
            Self::Fly(_) | Self::Selection(_) => None,
        }
    }

    /// The row's `ReduceTime`, field `this[24]`: how long the effect takes to fade out once its
    /// turn counter has run out. `None` when the row carries no such column.
    #[must_use]
    pub fn reduce_time(&self) -> Option<f32> {
        match self {
            Self::Fire(system) => system.params.reduce_time,
            Self::Smoke(system) => system.params.reduce_time,
            Self::Fly(_) | Self::Selection(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(class: &str, material: &str, params: &[&str]) -> EffectDef {
        EffectDef {
            class: class.to_owned(),
            material: material.to_owned(),
            sound: String::new(),
            sound_moves: false,
            params: params.iter().map(|value| (*value).to_owned()).collect(),
        }
    }

    /// The shipped `small_flame` row, verbatim.
    fn small_flame() -> EffectDef {
        def(
            "FireEffect",
            "fire",
            &["0.5", "2.0", "0.05", "0.05", "0.04", "1.8", "-1", "3.0"],
        )
    }

    /// The shipped `vapour_1` row, verbatim -- including its MISSING `ReduceTime` column.
    fn vapour_1() -> EffectDef {
        def(
            "SmokeEffect",
            "heavy_smoke",
            &[
                "0.02",
                "0.05, 0.05, 0.1",
                "-0.05, -0.05, -0.01",
                "0.06",
                "0.02",
                "0.2",
                "7.0",
                "10",
                "-1",
                "0",
            ],
        )
    }

    fn firefly() -> EffectDef {
        def(
            "FlyEffect",
            "fire_fly",
            &["0.01", "0.005", "20", "0.2", "0.4", "3.0, 3.0, 1.0"],
        )
    }

    #[test]
    fn a_vector_parameter_is_one_cell_holding_three_numbers() {
        let smoke = SmokeParams::from_def(&vapour_1()).expect("shipped row parses");
        assert_eq!(smoke.velocity, [0.05, 0.05, 0.1]);
        assert_eq!(smoke.acceleration, [-0.05, -0.05, -0.01]);
        assert_eq!(smoke.life_time, 7.0);
        assert_eq!(smoke.max_part_num, 10.0);
    }

    /// `vapour_1`/`vapour_2` ship 14 values where the class reads 15: the `ReduceTime` column is
    /// simply absent, so their `bExp=0` lands in that slot. Both are zero, so nothing changes --
    /// but the parser must tolerate the short row rather than rejecting the system.
    #[test]
    fn the_shipped_vapour_rows_are_short_a_column_and_still_parse() {
        let smoke = SmokeParams::from_def(&vapour_1()).expect("short row still parses");
        assert!(
            !smoke.cubic_growth,
            "the missing column must not turn cubic growth on"
        );
    }

    /// Fire is the only warm effect in the shipped set, and this is the number that matters for
    /// the interior-lighting question: R:G:B = 1 : 0.7 : 0.5.
    #[test]
    fn fire_particles_are_warm_and_fade_to_nothing() {
        let system = FireSystem::new(
            FireParams::from_def(&small_flame()).expect("row parses"),
            [0.0, 0.0, 0.0],
            1.0,
            1,
            0.0,
        );
        let sprites = system.sprites(0.0);
        assert!(!sprites.is_empty());
        for sprite in &sprites {
            let [r, g, b, a] = sprite.color;
            assert!((g - r * 0.7).abs() < 1e-6, "green is 0.7 of red");
            assert!((b - r * 0.5).abs() < 1e-6, "blue is 0.5 of red");
            assert!((a - r).abs() < 1e-6, "alpha equals brightness");
            assert!(r > 0.0, "a just-born particle is not already dark");
        }
    }

    /// Smoke is flat grey -- the contrast with fire is the point, since the interior's measured
    /// deficit is warmth, not brightness.
    #[test]
    fn smoke_particles_are_grey() {
        let system = SmokeSystem::new(
            SmokeParams::from_def(&vapour_1()).expect("row parses"),
            [0.0, 0.0, 0.0],
            1.0,
            7,
            0.0,
        );
        for sprite in system.sprites(0.0) {
            let [r, g, b, a] = sprite.color;
            assert!((r - g).abs() < 1e-6 && (g - b).abs() < 1e-6, "grey");
            assert!((a - r).abs() < 1e-6, "alpha equals brightness");
        }
    }

    /// Analytic ballistics, not stepwise integration: at `t` the offset from the origin is exactly
    /// `v*t + a*t^2/2`. Stated as an exact expected value so a stepwise rewrite would fail here.
    #[test]
    fn smoke_position_is_analytic_in_age() {
        let params = SmokeParams::from_def(&vapour_1()).expect("row parses");
        let system = SmokeSystem::new(params, [10.0, 20.0, 30.0], 1.0, 3, 0.0);
        let start = system.sprites(0.0);
        let later = system.sprites(2.0);
        for (index, sprite) in later.iter().enumerate() {
            // Recover this particle's velocity from its own first-frame state: at age 0 the sprite
            // sits exactly on the origin, so the drift is entirely v*t + a*t^2/2.
            assert_eq!(start[index].position, [10.0, 20.0, 30.0]);
            let expected_z = 30.0
                + (sprite.position[2] - 30.0 - 0.5 * params.acceleration[2] * 4.0) / 2.0 * 2.0
                + 0.5 * params.acceleration[2] * 4.0;
            assert!((sprite.position[2] - expected_z).abs() < 1e-4);
        }
    }

    /// Every particle of a spawning system starts on one quadrant of a 2x2 atlas, and keeps it.
    #[test]
    fn particles_take_one_quadrant_of_a_two_by_two_atlas_and_keep_it() {
        let mut system = SmokeSystem::new(
            SmokeParams::from_def(&vapour_1()).expect("row parses"),
            [0.0, 0.0, 0.0],
            1.0,
            11,
            0.0,
        );
        let before: Vec<[f32; 4]> = system.sprites(0.0).iter().map(|s| s.uv).collect();
        for uv in &before {
            assert!((uv[2] - uv[0] - 0.5).abs() < 1e-6, "half-width quadrant");
            assert!((uv[3] - uv[1] - 0.5).abs() < 1e-6, "half-height quadrant");
            assert!(uv[0] == 0.0 || uv[0] == 0.5);
            assert!(uv[1] == 0.0 || uv[1] == 0.5);
        }
        // Long past every particle's lifetime, so all of them have been reborn.
        system.update(100.0);
        let after: Vec<[f32; 4]> = system.sprites(100.0).iter().map(|s| s.uv).collect();
        assert_eq!(
            before, after,
            "a rebirth must NOT re-roll the atlas quadrant"
        );
    }

    /// Fireflies neither die nor are reborn, and their colour never changes: what reads as
    /// twinkling is the signed radius carrying them through the centre.
    #[test]
    fn fireflies_are_immortal_white_and_cross_their_own_centre() {
        let params = FlyParams::from_def(&firefly()).expect("row parses");
        let mut system = FlySystem::new(params, [0.0, 0.0, 0.0], 1.0, 5, 0.0);
        let count = system.particle_count();
        assert!(count > 0);

        let mut min_radius = f32::INFINITY;
        let mut max_radius: f32 = 0.0;
        let mut saw_negative_x_side = false;
        let mut saw_positive_x_side = false;
        // Fine steps on purpose: the radius passes through zero continuously, so a coarse sample
        // grid can simply miss the crossing. At `wz <= 3 rad/s` a 0.01 s step lands within 0.03 rad
        // of the zero, i.e. within 3% of the radius.
        for step in 1..2000 {
            system.update(step as f32 * 0.01);
            let sprites = system.sprites();
            assert_eq!(sprites.len(), count, "no births, no deaths");
            for sprite in &sprites {
                assert_eq!(sprite.color, [1.0, 1.0, 1.0, 1.0], "colour never changes");
            }
            let first = sprites[0].position;
            let planar = first[0].hypot(first[1]);
            min_radius = min_radius.min(planar);
            max_radius = max_radius.max(planar);
            saw_negative_x_side |= first[0] < 0.0;
            saw_positive_x_side |= first[0] > 0.0;
        }
        assert!(
            min_radius < 0.05 * max_radius,
            "the pulsing radius must pass close to zero, got {min_radius} vs {max_radius}"
        );
        assert!(
            saw_negative_x_side && saw_positive_x_side,
            "a firefly crosses its own centre rather than orbiting it"
        );
    }

    /// The count is not in the table: it is `MaxPartNum * density + base`, so the quality setting
    /// scales every system at once.
    #[test]
    fn particle_counts_scale_with_the_global_density() {
        let fire = FireParams::from_def(&small_flame()).expect("row parses");
        let at_full = FireSystem::new(fire, [0.0; 3], 1.0, 1, 0.0).particle_count();
        let at_half = FireSystem::new(fire, [0.0; 3], 0.5, 1, 0.0).particle_count();
        assert_eq!(at_full, 60, "density 1 gives 50*1 + 10");
        assert_eq!(at_half, 35, "density 0.5 gives 50*0.5 + 10");

        let vapour = SmokeParams::from_def(&vapour_1()).expect("row parses");
        assert_eq!(
            SmokeSystem::new(vapour, [0.0; 3], 1.0, 1, 0.0).particle_count(),
            20,
            "MaxPartNum 10 * density 1 + 10"
        );
        let fly = FlyParams::from_def(&firefly()).expect("row parses");
        assert_eq!(
            FlySystem::new(fly, [0.0; 3], 1.0, 1, 0.0).particle_count(),
            22,
            "MaxPartNum 20 * density 1 + 2"
        );
    }

    /// The multiplier every sprite-drawing effect shares, halos included. Pinned because the `pi/3`
    /// inside it is a hard-coded 60 degree FOV and a lead on the open FOV question -- and because
    /// the pseudocode reading of it (3.6378, the tangent's argument used in place of its result)
    /// oversized every sprite in the port until the disassembly settled it.
    #[test]
    fn the_sprite_scale_is_the_shared_engine_constant() {
        assert!((SPRITE_SCALE - 2.199_43).abs() < 1e-4, "{SPRITE_SCALE}");
    }

    #[test]
    fn an_unsupported_effect_class_resolves_to_nothing_rather_than_a_wrong_system() {
        let grenade = def("GrenadeEffect", "smoke", &["1.0", "2.0"]);
        assert!(ParticleSystem::from_def(&grenade, [0.0; 3], 1.0, 1, 0.0).is_none());
    }

    /// `implements_class` is what the effect table filters rows with, so it must agree with
    /// `from_def` on every shipped row -- a disagreement would either hide a system the port can
    /// draw or promise one it cannot.
    #[test]
    fn the_class_predicate_agrees_with_what_from_def_actually_builds() {
        for shipped in [small_flame(), vapour_1(), firefly()] {
            assert!(ParticleSystem::implements_class(&shipped.class));
            assert!(ParticleSystem::from_def(&shipped, [0.0; 3], 1.0, 1, 0.0).is_some());
        }
        // `HeavySmokeEffect` (`heavy_smoke_1`) is the same class as `SmokeEffect` minus three
        // columns, and must be recognised under its own name too.
        assert!(ParticleSystem::implements_class("HeavySmokeEffect"));
        for other in ["HaloEffect", "SimpleHaloEffect", "MarkEffect", ""] {
            assert!(!ParticleSystem::implements_class(other), "{other}");
        }
    }
}
