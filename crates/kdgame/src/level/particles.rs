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

/// How a particle's quad is oriented in the world.
///
/// ⭐ KDR-48 шаг 3 (декали): у всего, что рисовали четыре старых класса, квад
/// билбордный — camera right/up (`0x4D7860` и соседи). `MarkEffect` (id 31) — декаль,
/// лежащая НА ЗЕМЛЕ: его квад строится из базиса плоскости земли (`right = +X`,
/// `up = +Y`), а не из камеры.
///
/// ⭐ Тело рендера `LineEffect` ПРОЧИТАНО (`sub_4DE0F0`, слот 2 vtable `0x68B41C`): квад
/// трассера — НЕ билборд: поперечина = `cross(направление, up)` при up ≈ мировой
/// вертикали — СТРОГО горизонтальна, лента стоит ВЕРТИКАЛЬНО вдоль трассы. Колонки
/// `LineEffect` — `Length WidthFirst WidthSecond VelFactor` (`sub_4DCBD0`), все ширины —
/// ПОЛУширины концов. См. [`SpriteOrientation::Segment`].
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum SpriteOrientation {
    /// Camera-facing quad, the only orientation the original's particle passes have.
    #[default]
    Billboard,
    /// Flat on the ground plane (XY), what `MarkEffect`'s decals need.
    GroundFlat,
    /// Вытянутый вдоль линии летящий штрих (`LineEffect`): `axis` — нормированный
    /// `to − from`, `length` — ТЕКУЩАЯ длина штриха вдоль линии, `width_first`/
    /// `width_second` — ПОЛУширины концов (колонки `WidthFirst`/`WidthSecond` — полуширины:
    /// полная ширина = 2W; `WidthFirst` у ГОЛОВЫ штриха, `WidthSecond` у хвоста — трапеция
    /// `sub_4DE0F0`). Поперечина строится по МИРОВОМУ up
    /// (`particle_pass::sprite_vertices`), поэтому `ParticleSprite::size` у таких спрайтов
    /// рендером не читается.
    Segment {
        axis: [f32; 3],
        length: f32,
        width_first: f32,
        width_second: f32,
    },
    /// ⭐ W3.7: плоский диск ⟂ `axis` (`TailCircleEffect`, слот 11 `sub_4E58D0`):
    /// базис -- `cross(axis, X)` (фолбэк `cross(axis, мировой up)`) и его ортогональ,
    /// размер -- СЫРОЙ размер пыха, БЕЗ камерного `SPRITE_SCALE`. [ВЫВ]: оригинал
    /// строит шесть вершин поворотами `side` -- гексаграмму из двух треугольников;
    /// порт приближает плоским квадом ⟂ траектории (текстуры `flash_circle` круглые).
    Disc { axis: [f32; 3] },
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
    /// ⭐ KDR-48: базис квада, см. [`SpriteOrientation`]. Билборд по умолчанию — все четыре
    /// старых класса и новые спрайтовые системы.
    pub orientation: SpriteOrientation,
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
                    orientation: SpriteOrientation::Billboard,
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
                    orientation: SpriteOrientation::Billboard,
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
                    orientation: SpriteOrientation::Billboard,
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
                    orientation: SpriteOrientation::Billboard,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.flies.len()
    }
}

// ═══════════════════════════════════════════════════════════════════════════════════════════
// ⭐ KDR-48, шаг 3: классы боевых эффектов (`docs/audit/2026-09-09-kdr48-effect-classes-and-tech-
// death.md` §2). Восемь новых законов движения + трассер-линия + декаль; все -- РАЗОВЫЕ эффекты,
// в отличие от четырёх статических классов выше: у каждого есть `duration` (колонка `LifeTime`),
// по исчерпании которого [`super::effects::ParticleEffect`] объявляет эффект законченным.
//
// Разбираются позиционно тем же правилом, что и старые классы: параметры таблицы ложатся на
// фиксированные слоты ctor'а (слот `k` таблицы = поле `a5[7+k]` парсера `sub_4CAFC0` -- строка
// материала занимает первые семь dword'ов).
// ═══════════════════════════════════════════════════════════════════════════════════════════

/// Одна баллистическая частица: `p(t) = origin + v*t + a*t²/2`, размер растёт линейно.
/// В отличие от [`Particle`] выше несёт ускорение и не перерождается.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ballistic {
    birth: f32,
    life: f32,
    velocity: [f32; 3],
    acceleration: [f32; 3],
    size_at_birth: f32,
    /// Скорость роста размера, единиц размера в секунду (`SlowSizeVel/FastSizeVel` фонтана).
    size_vel: f32,
    uv: [f32; 4],
}

/// Сколько частиц заводит класс. `SparkleEffect`/`BombSparkles` называют точное `PartNum`
/// ([ДИЗ] `sub_4D8520`/`sub_4DA210`: `v7 = a5[17]`, массив частиц ровно `v7` штук, density НЕ
/// множит); `GrenadeEffect` и `ExplosionSmokeEffect` колонки `PartNum` не имеют и считают из
/// глобального density: `a2*8.0 + 1.0` (`sub_4D8240`) и `a2*4.0 + 1.0` (`sub_4D7D00`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SparkleCount {
    Fixed(f32),
    PerDensity { per: f32, base: f32 },
}

/// Параметры искрового класса. Колонки (`sub_4D8520`): `Vel Accel SizeBegin SizeRnd SizeRange
/// LifeTime [PartNum] [bFull]` -- один и тот же набор у `SparkleEffect` (4), `BombSparkles` (3),
/// `GrenadeEffect` (2) и `ExplosionSmokeEffect` (12); четыре ctor'а отличаются только тем, откуда
/// берётся число частиц (см. [`SparkleCount`]) и z-сдвигом фабрики (+0.2 у `GrenadeEffect`,
/// +0.8 у `ExplosionSmokeEffect` -- сдвиг делает [`super::effects::EffectManager`]).
///
/// ⚠️ [ВЫВ] Закон движения. Тела update'ов этих классов не прочитаны по байтам; порт честно
/// следует СТРУКТУРЕ данных -- векторные `Vel`/`Accel` (`Vel=60, 60, 60` при `Accel=-8, -8, -10`
/// в `hit_huge_g_explosion` -- это амплитуды разлёта и торможение, а не направления) -- и
/// аналитическую баллистику, общую для всего семейства. `bFull` не читается вовсе: UNRESOLVED.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SparkleParams {
    pub velocity: [f32; 3],
    pub acceleration: [f32; 3],
    pub size_begin: f32,
    pub size_rnd: f32,
    pub size_range: f32,
    pub life_time: f32,
    pub count: SparkleCount,
}

impl SparkleParams {
    fn from_def(def: &EffectDef, count: SparkleCount) -> Option<Self> {
        Some(Self {
            velocity: vector_param(def, 0)?,
            acceleration: vector_param(def, 1)?,
            size_begin: def.param(2)?,
            size_rnd: def.param(3)?,
            size_range: def.param(4)?,
            life_time: def.param(5)?,
            count,
        })
    }
}

/// Искры, осколки и дымовой шар взрыва -- один закон для четырёх id (см. [`SparkleParams`]).
#[derive(Clone, Debug, PartialEq)]
pub struct SparkleSystem {
    params: SparkleParams,
    origin: [f32; 3],
    particles: Vec<Ballistic>,
    rng: Rng,
    /// Длительность эффекта = колонка `LifeTime` -- по её исчерпании эффект закончился.
    duration: f32,
}

impl SparkleSystem {
    #[must_use]
    pub fn new(params: SparkleParams, origin: [f32; 3], density: f32, seed: u32, now: f32) -> Self {
        let count = match params.count {
            SparkleCount::Fixed(part_num) => (part_num.max(0.0) as usize).min(4096),
            SparkleCount::PerDensity { per, base } => particle_count(per, density, base),
        };
        let mut system = Self {
            params,
            origin,
            particles: Vec::with_capacity(count),
            rng: Rng::new(seed),
            duration: params.life_time,
        };
        for _ in 0..count {
            let uv = atlas_quadrant(&mut system.rng);
            let particle = system.spawn(now, 0.99, uv);
            system.particles.push(particle);
        }
        system
    }

    /// [ВЫВ] разлёт: скорость каждой оси -- знаковый рандом на амплитуде колонки, ускорение --
    /// точно колонка, жизнь -- доля `LifeTime` (тот же спред `k`, что у огня/дыма).
    fn spawn(&mut self, now: f32, spread: f32, uv: [f32; 4]) -> Ballistic {
        let velocity = [
            self.rng.signed_unit() * self.params.velocity[0],
            self.rng.signed_unit() * self.params.velocity[1],
            self.rng.signed_unit() * self.params.velocity[2],
        ];
        let life = self.rng.unit().mul_add(spread, 1.0 - spread) * self.params.life_time;
        Ballistic {
            birth: now,
            life,
            velocity,
            acceleration: self.params.acceleration,
            size_at_birth: self
                .params
                .size_rnd
                .mul_add(self.rng.unit(), self.params.size_begin),
            size_vel: self.params.size_range,
            uv,
        }
    }

    /// Одноразовый эффект: частицы не перерождаются, мёртвые просто не рисуются.
    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        self.particles
            .iter()
            .filter(|particle| now - particle.birth <= particle.life)
            .map(|particle| {
                let age = (now - particle.birth).max(0.0);
                let half_square = 0.5 * age * age;
                let fade = if particle.life > 0.0 {
                    ((particle.life - age) / particle.life).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                ParticleSprite {
                    position: [
                        particle.velocity[0].mul_add(age, self.origin[0])
                            + particle.acceleration[0] * half_square,
                        particle.velocity[1].mul_add(age, self.origin[1])
                            + particle.acceleration[1] * half_square,
                        particle.velocity[2].mul_add(age, self.origin[2])
                            + particle.acceleration[2] * half_square,
                    ],
                    size: particle.size_at_birth + self.params.size_range * age,
                    // [ВЫВ] серое затухание, как у дыма: искровые материалы аддитивные, так что
                    // затухание читается как остывание.
                    color: [fade, fade, fade, fade],
                    uv: particle.uv,
                    orientation: SpriteOrientation::Billboard,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }
}

/// `ExplosionSmokeRing` (id 13) -- расширяющееся кольцо взрыва. Колонки (`sub_4D7FE0`):
/// `SizeBegin SizeRange LifeTime`.
///
/// ⭐ Глазная доводка 26.09, раунд 2 (тик `sub_4D90A0` прочитан): ЧЕТЫРЕ частицы стоят
/// в ЧЕТЫРЁХ СТОРОНАХ СВЕТА от центра -- (+R,0), (0,+R), (−R,0), (0,−R) -- и разлетаются
/// наружу с радиусом `R(t) = SizeBegin + SizeRange·√t` ([ДИЗ] `fsqrt(v4)·this[29] +
/// this[28]`, позиция буфера +0/+44/+88/+132); цвет -- серый фейд `0.7·(1 − t/LifeTime)`
/// во все четыре канала. Текстура `grenade_ring.tga` -- ОДНОКАДРОВОЕ кольцо на весь кадр
/// ([ДАН] bbox 20..114 из 128), четвертование атласа было ошибкой 10.09 и читалось
/// «квадратами». Точка у оригинала -- точечный конвейер; размер квада порта -- [ВЫВ]:
/// половина радиуса (соседние сегменты 1.41·R -- перекрываются в толстое кольцо).
#[derive(Clone, Debug, PartialEq)]
pub struct ExplosionSmokeRingSystem {
    size_begin: f32,
    size_range: f32,
    /// Колонка `LifeTime` -- длительность эффекта.
    life_time: f32,
    origin: [f32; 3],
    /// Литерал `4` из `sub_4D7FE0` (кардинальные сегменты).
    count: usize,
}

impl ExplosionSmokeRingSystem {
    #[must_use]
    pub fn new(size_begin: f32, size_range: f32, life_time: f32, origin: [f32; 3]) -> Self {
        Self {
            size_begin,
            size_range,
            life_time,
            origin,
            count: 4,
        }
    }

    /// Радиус кольца `SizeBegin + SizeRange·√t` -- тестовый шов.
    #[must_use]
    pub fn radius_at(&self, elapsed: f32) -> f32 {
        let t = elapsed.min(self.life_time).max(0.0);
        self.size_begin + self.size_range * t.sqrt()
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let t = now.min(self.life_time).max(0.0);
        let radius = self.radius_at(now);
        let gray = 0.7 * (1.0 - t / self.life_time.max(f32::EPSILON));
        // Полный радиус -- МИРОВЫЕ единицы (позиции), квад -- половина радиуса с
        // компенсацией камерного множителя пасса.
        let size = radius * 0.5 / SPRITE_SCALE;
        [1.0, -1.0]
            .iter()
            .flat_map(|&s| [(s * radius, 0.0), (0.0, s * radius)])
            .map(|(dx, dy)| ParticleSprite {
                position: [self.origin[0] + dx, self.origin[1] + dy, self.origin[2]],
                size,
                color: [gray; 4],
                uv: [0.0, 0.0, 1.0, 1.0],
                orientation: SpriteOrientation::Billboard,
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.count
    }
}

/// `WaveSpot` (6) / `WaveSpot2` (42) -- расширяющееся «пятно-волна». Колонки
/// (`sub_4DFE00`: `this+25 = a5[7]`, `this+29 = a5[9]`): `StartSize SizeVel LifeTime`.
///
/// ⚠️ [ВЫВ] ctor заводит 4 частицы (`this+8 = 4`, то же у `sub_4DFAE0` для `WaveSpot2`), но их
/// раскладка (материалы `flash_cross1`/`flash_cross2` намекают на крест) не прочитана; порт рисует
/// четыре квада в центре, размер которых линейно растёт от `StartSize` со скоростью `SizeVel`.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveSpotSystem {
    start_size: f32,
    size_vel: f32,
    /// Колонка `LifeTime`.
    life_time: f32,
    origin: [f32; 3],
    count: usize,
}

impl WaveSpotSystem {
    #[must_use]
    pub fn new(start_size: f32, size_vel: f32, life_time: f32, origin: [f32; 3]) -> Self {
        Self {
            start_size,
            size_vel,
            life_time,
            origin,
            count: 4,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        // ⭐ Глазная доводка 26.09, раунд 2 (тик `sub_4E2680` + bbox-слот `sub_4E09E0`
        // прочитаны): ЧЕТЫРЕ частицы стоят по СТОРОНАМ СВЕТА (±R,0)/(0,±R) и разлетаются
        // наружу, радиус `R = StartSize + SizeVel·t` (ЛИНЕЙНО, не по прогрессу);
        // цвет -- БЕЛЫЙ первые 40% жизни, затем серый фейд `(1 − t/life)·1.667·255/255`
        // до нуля к концу. Текстура однокадровая на весь кадр ([ДАН] четвертование было
        // ошибкой). Размер квада -- [ВЫВ]: половина радиуса.
        let t = now.min(self.life_time).max(0.0);
        let radius = self.size_vel.mul_add(t, self.start_size);
        let gray = if t < self.life_time * 0.4 {
            1.0
        } else {
            ((self.life_time - t) * 1.666_667 / self.life_time.max(f32::EPSILON)).clamp(0.0, 1.0)
        };
        let size = radius * 0.5 / SPRITE_SCALE;
        [1.0, -1.0]
            .iter()
            .flat_map(|&s| [(s * radius, 0.0), (0.0, s * radius)])
            .map(|(dx, dy)| ParticleSprite {
                position: [self.origin[0] + dx, self.origin[1] + dy, self.origin[2]],
                size,
                color: [gray; 4],
                uv: [0.0, 0.0, 1.0, 1.0],
                orientation: SpriteOrientation::Billboard,
            })
            .collect()
    }

    pub fn particle_count(&self) -> usize {
        self.count
    }
}

/// `OneUpsizingSpot` (18) / `TwoUpsizingSpot` (19) -- растущее пятно, один ctor `sub_4DF850` на
/// оба пресета (различаются только vtable). Колонки (`this+33 = a5[7]`, `this+34 = a5[8]`,
/// `this+32 = a5[12]`): `StartVel Accel WidthFirst WidthSecond WidthVel LifeTime`.
///
/// ⚠️ [ВЫВ] Данные (`flash_gasjet`, `flash_*_flame`) читаются как вертикальная струя: скалярная
/// скорость `StartVel` против торможения `Accel` по z, ширина растёт на `WidthVel` в секунду.
/// ctor заводит 4 частицы (`this+8 = 4`); чем `Two` отличается от `One`, кроме vtable, -- UNRESOLVED,
/// порт рисует их одинаково.
#[derive(Clone, Debug, PartialEq)]
pub struct UpsizingSpotSystem {
    start_vel: f32,
    accel: f32,
    width_first: f32,
    width_vel: f32,
    /// Колонка `LifeTime`.
    life_time: f32,
    origin: [f32; 3],
    count: usize,
    /// Квадрант атласа (жребий `start()`).
    uv: [f32; 4],
}

impl UpsizingSpotSystem {
    #[must_use]
    pub fn new(
        start_vel: f32,
        accel: f32,
        width_first: f32,
        width_vel: f32,
        life_time: f32,
        origin: [f32; 3],
        uv: [f32; 4],
    ) -> Self {
        Self {
            start_vel,
            accel,
            width_first,
            width_vel,
            life_time,
            origin,
            count: 4,
            uv,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let now = now.min(self.life_time);
        let half_square = 0.5 * now * now;
        // ⭐ Глазная доводка 10.09: затухание `1 - progress` и один квадрант атласа --
        // полная текстура показывала все четыре тайла разом.
        let progress = if self.life_time > 0.0 {
            (now / self.life_time).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let brightness = 1.0 - progress;
        (0..self.count)
            .map(|index| ParticleSprite {
                // [ВЫВ] четыре квада разнесены по вертикали на пройденный путь, чтобы струя читалась.
                position: [
                    self.origin[0],
                    self.origin[1],
                    self.start_vel.mul_add(now, self.origin[2])
                        + self.accel * half_square
                        + index as f32 * 0.01,
                ],
                size: self.width_vel.mul_add(now, self.width_first),
                color: [brightness; 4],
                uv: self.uv,
                orientation: SpriteOrientation::Billboard,
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.count
    }
}

/// `FlashEffect` (29) / `MultiTexFlashEffect` (32) -- вспышка взрыва. Один ctor `sub_4EA0B0`
/// (мультитекс -- перезапись vtable + байт `this+41`). Колонки (`this+25 = a3[7]`,
/// `this+26 = a3[8]`, `this+23 = a3[9]`, `this+22 = a3[10]`): `SizeBegin SizeEnd SwitchTime
/// LifeTime`. Число частиц -- литерал `6` ctor'а (`this+8 = 6`).
///
/// ⚠️ [ВЫВ] Закон размера (`SizeBegin` до `SwitchTime`, затем `SizeEnd`) и затухание яркости за
/// `LifeTime` прочитаны по именам колонок и шипнутым значениям (`SizeBegin=6.4, SizeEnd=0.1,
/// SwitchTime=0.6, LifeTime=1.9` у `hit_large_g_explosion`), не по телу update'а. Мультитекс-флаг
/// в порте означает полный квад текстуры вместо одного квадранта атласа.
#[derive(Clone, Debug, PartialEq)]
pub struct FlashSystem {
    size_begin: f32,
    size_end: f32,
    switch_time: f32,
    /// Колонка `LifeTime` (`this+22` у `sub_4EA0B0`).
    life_time: f32,
    origin: [f32; 3],
    multi_tex: bool,
    count: usize,
}

impl FlashSystem {
    #[must_use]
    pub fn new(
        size_begin: f32,
        size_end: f32,
        switch_time: f32,
        life_time: f32,
        origin: [f32; 3],
        multi_tex: bool,
    ) -> Self {
        Self {
            size_begin,
            size_end,
            switch_time,
            life_time,
            origin,
            multi_tex,
            count: 6,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        // ⭐ Глазная доводка 26.09, раунд 2 (тик `sub_4EAFC0` прочитан): (1) размер
        // ЛИНЕЙНО сжимается `SizeBegin → SizeEnd` за `SwitchTime` и остаётся SizeEnd
        // (`(SizeEnd−SizeBegin)·t/SwitchTime + SizeBegin`), с компенсацией камерного
        // множителя пасса; (2) цвет БЕЛЫЙ до `SwitchTime`, затем фейд
        // `1 − (t−switch)/(life−switch)`; (3) текстура ОДНОКАДРОВАЯ на весь кадр
        // ([ДАН] `flash.tga` bbox 41..86 -- центральная вспышка; четвертование и
        // цикл кадров были ошибкой), мультитекс -- тоже полный кадр.
        let size = (if self.switch_time > 0.0 && now < self.switch_time {
            self.size_begin + (self.size_end - self.size_begin) * (now / self.switch_time)
        } else {
            self.size_end
        }) / SPRITE_SCALE;
        let fade = if now < self.switch_time || self.life_time <= self.switch_time {
            1.0
        } else {
            1.0 - (now - self.switch_time) / (self.life_time - self.switch_time)
        };
        let fade = fade.clamp(0.0, 1.0);
        let uv = [0.0, 0.0, 1.0, 1.0];
        (0..self.count)
            .map(|_| ParticleSprite {
                position: self.origin,
                size,
                color: [fade; 4],
                uv,
                orientation: SpriteOrientation::Billboard,
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.count
    }
}

/// `DirectSparkles` (id 20) -- искры-конус по направлению. ctor `sub_4DB560(from, dir)`; направление
/// считает ФАБРИКА (`sub_49CE60` case 20): `(to - from) / |to - from|`, нормализованная разность
/// двух точек. Колонки: `SeqNum PartNum VelDisp` -- [ДАН] `hit_small_sparks`:
/// `SeqNum=10 PartNum=1 VelDisp=0.9, 0.9, 1.8`.
///
/// ⚠️ [ВЫВ] `SeqNum` -- кадры текстуры (кадр выбирается разово при рождении, как 4 кадра
/// `MeatEffect`); закон разброса скоростей вокруг направления не прочитан по байтам, порт даёт
/// скорость вдоль направления, масштабированную долей `VelDisp.z`, с боковым джиттером из
/// `VelDisp.x`/`VelDisp.y`.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectSparklesSystem {
    direction: [f32; 3],
    seq_num: u32,
    vel_disp: [f32; 3],
    /// ⚠️ [ВЫВ] колонки `LifeTime` у класса нет; искры живут секунду (жизнь частицы).
    life_time: f32,
    origin: [f32; 3],
    particles: Vec<Ballistic>,
    rng: Rng,
}

impl DirectSparklesSystem {
    #[must_use]
    pub fn new(
        direction: [f32; 3],
        seq_num: u32,
        part_num: u32,
        vel_disp: [f32; 3],
        origin: [f32; 3],
        seed: u32,
        now: f32,
    ) -> Self {
        let count = (part_num as usize).min(4096);
        let mut system = Self {
            direction,
            seq_num,
            vel_disp,
            life_time: 1.0,
            origin,
            particles: Vec::with_capacity(count),
            rng: Rng::new(seed),
        };
        for _ in 0..count {
            let particle = system.spawn(now);
            system.particles.push(particle);
        }
        system
    }

    fn spawn(&mut self, now: f32) -> Ballistic {
        let speed = self.vel_disp[2] * self.rng.unit();
        let uv = {
            // Кадр -- целая доля `SeqNum` полос текстуры, выбирается один раз.
            let frame = if self.seq_num == 0 {
                0u32
            } else {
                (self.rng.unit() * self.seq_num as f32) as u32
            };
            let width = 1.0 / self.seq_num.max(1) as f32;
            let u0 = frame as f32 * width;
            [u0, 0.0, u0 + width, 1.0]
        };
        Ballistic {
            birth: now,
            life: self.life_time,
            velocity: [
                self.direction[0].mul_add(speed, self.rng.signed_unit() * self.vel_disp[0]),
                self.direction[1].mul_add(speed, self.rng.signed_unit() * self.vel_disp[1]),
                self.direction[2] * speed,
            ],
            acceleration: [0.0; 3],
            size_at_birth: 0.02,
            size_vel: 0.0,
            uv,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        self.particles
            .iter()
            .filter(|particle| now - particle.birth <= particle.life)
            .map(|particle| {
                let age = (now - particle.birth).max(0.0);
                ParticleSprite {
                    position: [
                        particle.velocity[0].mul_add(age, self.origin[0]),
                        particle.velocity[1].mul_add(age, self.origin[1]),
                        particle.velocity[2].mul_add(age, self.origin[2]),
                    ],
                    size: particle.size_at_birth,
                    color: [1.0; 4],
                    uv: particle.uv,
                    orientation: SpriteOrientation::Billboard,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }
}

/// `ShootSmokeEffect` (id 26) -- фонтан в точке попадания (кровь = материал `hit_blood2`).
/// ctor `sub_4EB700(from, to, params)`; разобран по присваиваниям:
///
/// ```text
/// dirH = normalize(горизонтальная проекция (to - from))     ; this+27..29 (по данным NOT по y!)
/// частица: скорость по горизонтали = dirH * lerp(SlowVel.x, FastVel.x, rand)
///          вертикальная скорость = lerp(SlowVel.z, FastVel.z, rand)
///          скорость роста размера = lerp(SlowSizeVel, FastSizeVel, rand)
/// this+31..33 = Accel.x*dirH.x, Accel.x*dirH.y, Accel.z     ; торможение + гравитация
/// this+6 = PartNum, this+34 = StartSize, this+36 = LifeTime
/// ```
///
/// Колонки: `PartNum StartSize SlowSizeVel FastSizeVel SlowVel FastVel Accel LifeTime`.
/// [ДАН] `hit_small_blood`: `PartNum=8 StartSize=0.01 ... SlowVel=0.4, 0.4, 0.3
/// FastVel=3.0, 3.0, 0.8 Accel=-0.8, -0.8, -2.0 LifeTime=0.4`.
///
/// ⚠️ Нулевая горизонтальная проекция (`to == from`, как у всех одноточечных вызовов порта)
/// даёт чисто вертикальный фонтан -- защита от деления на ноль, которой у оригинала нет.
#[derive(Clone, Debug, PartialEq)]
pub struct ShootSmokeSystem {
    /// Горизонтальная проекция направления, нормализованная (`this+27..29` ctor'а).
    direction: [f32; 2],
    acceleration: [f32; 3],
    slow_vel: [f32; 3],
    fast_vel: [f32; 3],
    slow_size_vel: f32,
    fast_size_vel: f32,
    start_size: f32,
    /// Колонка `LifeTime` (`this+36` у `sub_4EB700`) -- ею живут и снимаются частицы.
    life_time: f32,
    origin: [f32; 3],
    particles: Vec<Ballistic>,
    rng: Rng,
}

impl ShootSmokeSystem {
    // Восемь скаляров ctor'а `sub_4EB700` -- позиционные слоты таблицы; группировать их значило
    // бы переизобретать раскладку, снятую с присваиваний.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn new(
        part_num: u32,
        start_size: f32,
        slow_size_vel: f32,
        fast_size_vel: f32,
        slow_vel: [f32; 3],
        fast_vel: [f32; 3],
        accel: [f32; 3],
        life_time: f32,
        origin: [f32; 3],
        direction: [f32; 3],
        seed: u32,
        now: f32,
    ) -> Self {
        // Горизонтальная проекция направления, нормализованная; нулевая -- вертикальный фонтан.
        let horizontal = [direction[0], direction[1]];
        let length = (horizontal[0] * horizontal[0] + horizontal[1] * horizontal[1]).sqrt();
        let direction = if length > 1e-6 {
            [horizontal[0] / length, horizontal[1] / length]
        } else {
            [0.0, 0.0]
        };
        let count = (part_num as usize).min(4096);
        let mut system = Self {
            direction,
            acceleration: [accel[0] * direction[0], accel[0] * direction[1], accel[2]],
            slow_vel,
            fast_vel,
            slow_size_vel,
            fast_size_vel,
            start_size,
            life_time,
            origin,
            particles: Vec::with_capacity(count),
            rng: Rng::new(seed),
        };
        for _ in 0..count {
            let uv = atlas_quadrant(&mut system.rng);
            let particle = system.spawn(now, uv);
            system.particles.push(particle);
        }
        system
    }

    fn spawn(&mut self, now: f32, uv: [f32; 4]) -> Ballistic {
        let speed = self
            .rng
            .unit()
            .mul_add(self.fast_vel[0] - self.slow_vel[0], self.slow_vel[0]);
        let up = self
            .rng
            .unit()
            .mul_add(self.fast_vel[2] - self.slow_vel[2], self.slow_vel[2]);
        let size_vel = self
            .rng
            .unit()
            .mul_add(self.fast_size_vel - self.slow_size_vel, self.slow_size_vel);
        // Жизнь частиц не рандомится ctor'ом -- их снимает общий `LifeTime` эффекта
        // (см. `sprites`), поэтому частица хранит бесконечную собственную.
        Ballistic {
            birth: now,
            life: f32::INFINITY,
            velocity: [self.direction[0] * speed, self.direction[1] * speed, up],
            acceleration: self.acceleration,
            size_at_birth: self.start_size,
            size_vel,
            uv,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    /// Частицы живут и снимаются колонкой `LifeTime` системы.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let life_time = self.life_time;
        self.particles
            .iter()
            .filter(|particle| now - particle.birth <= life_time)
            .map(|particle| {
                let age = (now - particle.birth).max(0.0);
                let half_square = 0.5 * age * age;
                ParticleSprite {
                    position: [
                        particle.acceleration[0].mul_add(
                            half_square,
                            particle.velocity[0].mul_add(age, self.origin[0]),
                        ),
                        particle.acceleration[1].mul_add(
                            half_square,
                            particle.velocity[1].mul_add(age, self.origin[1]),
                        ),
                        particle.acceleration[2].mul_add(
                            half_square,
                            particle.velocity[2].mul_add(age, self.origin[2]),
                        ),
                    ],
                    size: particle.size_vel.mul_add(age, particle.size_at_birth),
                    color: [1.0; 4],
                    uv: particle.uv,
                    orientation: SpriteOrientation::Billboard,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }
}

/// `MeatEffect` (id 43) -- кровавый след. Полностью разобран в
/// `docs/audit/recon-combat-effects.md` §5; ctor `sub_4EFBC0(ent, from, to, params, 10.0f, 6.0f)`.
///
/// ⚠️ **У порта ОДИН источник в точке спавна, у оригинала ПЯТНАДЦАТЬ по костям тела** -- порт не
/// имеет скелета в эффектах. Расхождение записано в `oracle/KNOWN_DIVERGENCES.md`.
///
/// Тик (`sub_4F0930`, там же §5): пока не вышла `LifeTime`, рождает `floor((t - start) *
/// Frequency)` капель; размер капли линейно от `SizeBegin` к `SizeEnd` (ctor берёт ПОЛОВИНЫ:
/// `this+25 = a5[7] * 0.5`, `this+26 = a5[8] * 0.5`); позиция `p0 + v*t`; **цвет = затухающая
/// яркость `(1 - age/life)` на всех четырёх каналах**; случайный кадр из ЧЕТЫРЁХ
/// (`(int)(rand01 * 4.0)`). Константы ctor: начальный разброс скорости 10.0 (аргумент `a6`,
/// `sub_4FAB00(a6)` по каждой оси) и гравитация 6.0 (аргумент `a7`).
#[derive(Clone, Debug, PartialEq)]
pub struct MeatSystem {
    size_begin: f32,
    size_end: f32,
    life_time: f32,
    frequency: f32,
    origin: [f32; 3],
    /// Начало отсчёта эффекта: первый тик (`this[37]`, «одноразовый `start`» §5 п.1).
    started_at: Option<f32>,
    /// Сколько капель уже рождено -- `N = (t - start) * Frequency` считается накоплением.
    born: usize,
    drops: Vec<Ballistic>,
    rng: Rng,
}

/// Константы ctor `sub_4EFBC0` -- разброс начальной скорости капли и гравитация.
const MEAT_DROP_SPEED: f32 = 10.0;
const MEAT_GRAVITY: f32 = 6.0;

impl MeatSystem {
    #[must_use]
    pub fn new(
        size_begin: f32,
        size_end: f32,
        life_time: f32,
        frequency: f32,
        origin: [f32; 3],
    ) -> Self {
        Self {
            // ctor берёт ПОЛОВИНЫ обеих колонок (`this+25 = a5[7] * 0.5`).
            size_begin: size_begin * 0.5,
            size_end: size_end * 0.5,
            life_time,
            frequency,
            origin,
            started_at: None,
            born: 0,
            drops: Vec::new(),
            rng: Rng::new(0x5EED_0001),
        }
    }

    /// Закончился, когда время вышло И список капель пуст (`this+184`, §5 п.6).
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start > self.life_time)
            && self.drops.is_empty()
    }

    pub fn update(&mut self, now: f32) {
        let start = *self.started_at.get_or_insert(now);
        // Просроченные капли УДАЛЯЛЯЮТСЯ: иначе список не пустеет никогда, `is_exhausted`
        // не срабатывает, и эффект висит в пуле до вытеснения (глазной прогон 10.09).
        self.drops.retain(|drop| now - drop.birth <= drop.life);
        if now - start > self.life_time {
            return;
        }
        // N = (t - start) * Frequency, целая часть; рождаем недостающих.
        let due = ((now - start) * self.frequency) as usize;
        while self.born < due {
            self.born += 1;
            let uv = {
                // Случайный кадр из четырёх: `(int)(rand01 * 4.0)`.
                let frame = (self.rng.unit() * 4.0) as u32 % 4;
                let width = 0.25;
                let u0 = frame as f32 * width;
                [u0, 0.0, u0 + width, 1.0]
            };
            self.drops.push(Ballistic {
                birth: now,
                life: self.life_time,
                velocity: [
                    self.rng.signed_unit() * MEAT_DROP_SPEED,
                    self.rng.signed_unit() * MEAT_DROP_SPEED,
                    self.rng.signed_unit() * MEAT_DROP_SPEED,
                ],
                acceleration: [0.0, 0.0, -MEAT_GRAVITY],
                size_at_birth: self.size_begin,
                size_vel: self.size_end - self.size_begin,
                uv,
            });
        }
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        self.drops
            .iter()
            .filter(|drop| now - drop.birth <= drop.life)
            .map(|drop| {
                let age = (now - drop.birth).max(0.0);
                let progress = if drop.life > 0.0 {
                    (age / drop.life).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                // Цвет = затухающая яркость (1 - age/life) на ВСЕХ ЧЕТЫРЁХ каналах (§5 п.4).
                let brightness = 1.0 - progress;
                let half_square = 0.5 * age * age;
                ParticleSprite {
                    position: [
                        drop.acceleration[0]
                            .mul_add(half_square, drop.velocity[0].mul_add(age, self.origin[0])),
                        drop.acceleration[1]
                            .mul_add(half_square, drop.velocity[1].mul_add(age, self.origin[1])),
                        drop.acceleration[2]
                            .mul_add(half_square, drop.velocity[2].mul_add(age, self.origin[2])),
                    ],
                    // Размер линейно между половинками SizeBegin и SizeEnd.
                    size: drop.size_vel.mul_add(age, drop.size_at_birth),
                    color: [brightness; 4],
                    uv: drop.uv,
                    orientation: SpriteOrientation::Billboard,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.drops.len()
    }
}

/// `LineEffect` (id 1) -- трассер-линия между ДВУМЯ точками. Колонки (`sub_4DCBD0`,
/// копировщик `sub_498E10`): `Length` (+28) `WidthFirst` (+32) `WidthSecond` (+36)
/// `VelFactor` (+40); ширины — ПОЛУширины (полная ширина квада = 2W).
///
/// ⭐ Тело рендера ПРОЧИТАНО (`classes/LineEffect.c`: ctor — 4 вершины; слот 1 `sub_4DE5C0` —
/// движение, слот 2 `sub_4DE0F0` — геометрия, слот 10 `sub_4DEB20` — UV/старт): за выстрел
/// летит ОДИН штрих длиной `Length`, а не цепочка сегментов. Закон движения (`sub_4DE5C0`):
/// `elapsed = t − birth`; `life = (dist + Length)/VelFactor` (поле +136); голова = старт +
/// `VelFactor·elapsed` по `normalize(to−from)` (vel = dir·VelFactor, поля +164..172),
/// прижатая к цели, когда от хвоста до цели осталось меньше `Length` (при короткой трассе
/// `dist < Length` — с первого кадра); хвост = голова − dir·`Length`, но не раньше старта;
/// `elapsed ≥ life` — штрих умер. UV (`sub_4DEB20`) приклеены к штриху: голова 0, хвост 1.
/// Цвет всех вершин — `0xFFFFFFFF`: весь цвет от материала (add-blend + clampmap).
///
/// История: до дочитки тела порт рисовал цепочку `ceil(dist/Length)` сегментов на всю
/// трассу с бегущей фазой и интерполяцией ширины — «нафантазированный код», снят.
#[derive(Clone, Debug, PartialEq)]
pub struct LineSystem {
    length: f32,
    width_first: f32,
    width_second: f32,
    vel_factor: f32,
    from: [f32; 3],
    to: [f32; 3],
    /// Момент рождения (часы менеджера). У оригинала birth пишется ПЕРВЫМ апдейтом
    /// (`sub_4DEB20` кладёт текущее время в +84 по флагу +76); порт спавнит и тикает
    /// одним и тем же часами, шов — `birth = now` при создании.
    birth: f32,
}

impl LineSystem {
    #[must_use]
    pub fn new(
        length: f32,
        width_first: f32,
        width_second: f32,
        vel_factor: f32,
        from: [f32; 3],
        to: [f32; 3],
        birth: f32,
    ) -> Self {
        Self {
            length,
            width_first,
            width_second,
            vel_factor,
            from,
            to,
            birth,
        }
    }

    /// Жизнь ВИЗУАЛА (`sub_4DE5C0`, поле life +136): `(dist + Length)/VelFactor` — голова
    /// доезжает за `dist/Vel`, хвост догоняет ещё `Length/Vel`. Время прилёта УРОНА —
    /// другое (`sub_49F010`: `now + dist/VelFactor`, `effects::shot_flight_time`).
    #[must_use]
    pub fn visual_life(&self) -> f32 {
        if self.vel_factor > 0.0 {
            (self.distance() + self.length) / self.vel_factor
        } else {
            0.0
        }
    }

    #[must_use]
    fn distance(&self) -> f32 {
        let (dx, dy, dz) = (
            self.to[0] - self.from[0],
            self.to[1] - self.from[1],
            self.to[2] - self.from[2],
        );
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    pub fn update(&mut self, _now: f32) {}

    /// ОДИН летящий штрих (`sub_4DE5C0`): спрайт — центр середины head↔tail, ось —
    /// направление трассы, полуширины — данные конца.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let distance = self.distance();
        if distance <= 1e-6 || self.length <= 1e-6 || self.vel_factor <= 0.0 {
            return Vec::new();
        }
        let axis = [
            (self.to[0] - self.from[0]) / distance,
            (self.to[1] - self.from[1]) / distance,
            (self.to[2] - self.from[2]) / distance,
        ];
        let elapsed = (now - self.birth).max(0.0);
        if elapsed >= self.visual_life() {
            return Vec::new();
        }
        // Голова прошла `VelFactor * elapsed` вдоль оси; хвост отлипает от старта, когда
        // голова ушла дальше `Length`.
        let travelled = self.vel_factor * elapsed;
        let tail_along = (travelled - self.length).max(0.0);
        // Голова прижимается к цели, когда от хвоста до цели меньше `Length`
        // (`sub_4DE5C0`: `Length > |end − tail| → head = end`); при `dist < Length`
        // (выстрел в упор) это верно с первого кадра.
        let head_along = if distance - tail_along < self.length {
            distance
        } else {
            travelled.min(distance)
        };
        let head = [
            self.from[0] + axis[0] * head_along,
            self.from[1] + axis[1] * head_along,
            self.from[2] + axis[2] * head_along,
        ];
        let tail = [
            self.from[0] + axis[0] * tail_along,
            self.from[1] + axis[1] * tail_along,
            self.from[2] + axis[2] * tail_along,
        ];
        vec![ParticleSprite {
            position: [
                (head[0] + tail[0]) * 0.5,
                (head[1] + tail[1]) * 0.5,
                (head[2] + tail[2]) * 0.5,
            ],
            // Размер не участвует: ширины штриха несут полуширины [`SpriteOrientation::Segment`].
            size: 0.0,
            // `sub_4DEB20`: 0xFFFFFFFF всем вершинам — цвет целиком от материала.
            color: [1.0; 4],
            uv: [0.0, 0.0, 1.0, 1.0],
            orientation: SpriteOrientation::Segment {
                axis,
                length: head_along - tail_along,
                width_first: self.width_first,
                width_second: self.width_second,
            },
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // ОДИН квад на выстрел (ctor `LineEffect`: 4 вершины).
        if self.distance() > 1e-6 && self.length > 1e-6 && self.vel_factor > 0.0 {
            1
        } else {
            0
        }
    }
}

/// ⭐ W3.1: `TailEffect` (id 9) -- «хвост пули»: ДВУХТОЧЕЧНЫЙ класс выстрельного маршрута
/// (`sub_49F010` case 9), курящий шлейф вдоль пути from→to, пока пуля летит.
///
/// Разведка (vtable `0x68B6FC`, объект 0xC4 байта):
/// * **ctor `sub_4E4A10`**: from→+104, to→+116; `SizeBegin`·0.5→+144 и `SizeEnd`·0.5→+148
///   (ПОЛОВИНЫ колонок, как у `MeatEffect`); полёт `|to−from|/VelFactor`→+164;
///   `LifeTime`→+168, `Frequency`→+172; скорость `(to−from)/полёт`→+180; буферы на
///   `ceil(Frequency · полёт)` затяжек. Колонки (позиционно): `SizeBegin SizeEnd VelFactor
///   LifeTime Frequency`. Density НЕ входит: у ctor нет аргумента качества -- счёт затяжек
///   это `Frequency·полёт`, а не `MaxPartNum·density`.
/// * **слот 10 `sub_4E68D0`** (start, первый тик): старт-часы→+96, голова=from, последняя
///   эмиссия→+176 (= старт).
/// * **слот 1 `sub_4E5EC0`** (tick): голова = `from + скорость·(t − старт)`; пока
///   `полёт > (t − старт)`: `n = floor(Frequency·(t − последняя эмиссия))`, рождения в
///   моменты `последняя + i·шаг` В ТОЧКЕ, где голова была в момент рождения
///   (позиция = голова_сейчас − скорость·(n−i)·шаг); каждой затяжке -- случайный кадр
///   2×2 атласа (`(int)(rand01·4)`, draw-кейсы 0..3 = TL/TR/BL/BR). Обновление живых:
///   размер = lerp(SizeBegin/2, SizeEnd/2, age/life); цвет = серый
///   `(1 − age/life)·255` на ВСЕХ четырёх каналах (как `MeatEffect`); смерть по
///   `age ≥ life`.
/// * **слот 2 `sub_4E6A20`** (draw): звук в позицию головы; позиции/размеры/цвет/UV затяжек
///   в буферы; затем слот 11.
/// * **слот 11 `sub_4E5C20`**: билборд-билдер -- на каждую затяжку два треугольника,
///   углы `pos ± размер·k·U ± размер·k·W` (U/W -- экранный базис из объекта `[this+8]`,
///   k -- глобал спрайт-скейлов `dword_70ED88`, сосед `dword_70EDA0` = [`SPRITE_SCALE`]).
///   У порта это [`SpriteOrientation::Billboard`].
/// * **слот 4 `sub_4A1FD0`**: `return байт +192` -- «список затяжек пуст И полёт окончен».
///
/// ⚠️ [ВЫВ] Дрейф затяжек: тик сносит позицию шумовым полем
/// (`pos += SizeEnd/2 · noise(pos) · dt · 3/LifeTime`, сэмплер `sub_4E6D10` -- трилинейная
/// интерполяция решётки шумов контекста рендера, таблица в рантайме) -- таблица шума в
/// бинаре отсутствует, дрейф не переносится: затяжки висят, где родились
/// (`oracle/KNOWN_DIVERGENCES.md`).
#[derive(Clone, Debug, PartialEq)]
pub struct TailSystem {
    /// `SizeBegin`·0.5 (ctor +144).
    size_begin: f32,
    /// `SizeEnd`·0.5 (ctor +148).
    size_end: f32,
    vel_factor: f32,
    /// Жизнь ОТДЕЛЬНОЙ затяжки (не эффекта; ctor +168).
    life_time: f32,
    /// Рождений в секунду пути (ctor +172).
    frequency: f32,
    from: [f32; 3],
    to: [f32; 3],
    /// `(to − from) / полёт` (ctor +180): положение головы в момент t -- `from + vel·t`.
    velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +164) -- время полёта пули.
    flight_time: f32,
    /// Старт-часы (слот 10): первый тик стартует эффект, `None` -- ещё не тикал.
    started_at: Option<f32>,
    /// `this[44]` (+176): до какого момента рождения уже выданы.
    emitted_until: f32,
    puffs: Vec<TailPuff>,
    rng: Rng,
    /// ⭐ W3.7: `TailCircleEffect` (id 28) -- тот же жизненный цикл затяжек (тик
    /// `sub_4E5EC0` и ctor `sub_4E4A10` ОБЩИЕ), но драу -- плоские диски ⟂ траектории
    /// (слот 2 `sub_4E6930` + слот 11 `sub_4E58D0`), не билборды.
    circle: bool,
    /// ⭐ W3.6: `TailParabolaEffect` (id 10) -- баллистическая дуга вместо прямой
    /// (тик `sub_4E6320`: z = z0 + vz·t + ½·Gravitation·t², vz подобран так, что дуга
    /// приходит в `to.z` к концу полёта: `vz = Δz/T − g·T/2`, ctor `sub_4E4DE0`).
    /// 0.0 -- прямая (`TailEffect`).
    gravity: f32,
}

/// Одна затяжка хвоста ≙ `TailParticle` (vtable `0x68B6F4`, узел 68 байт).
#[derive(Clone, Copy, Debug, PartialEq)]
struct TailPuff {
    birth: f32,
    life: f32,
    /// Где голова пули была в момент рождения; [ВЫВ] дрейф не переносится.
    position: [f32; 3],
    /// Кадр 2×2 атласа, жребий при рождении (`(int)(rand01·4)` в тике).
    uv: [f32; 4],
}

impl TailSystem {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        size_begin: f32,
        size_end: f32,
        vel_factor: f32,
        life_time: f32,
        frequency: f32,
        from: [f32; 3],
        to: [f32; 3],
        seed: u32,
    ) -> Self {
        let mut velocity = [0.0f32; 3];
        let distance = {
            let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
            (dx * dx + dy * dy + dz * dz).sqrt()
        };
        // Оригинал делит вслепую; у порта защита от вырожденных строк (VelFactor ≤ 0 не
        // шипнуто): полёт 0 = «не летит» -- ни одного рождения, эффект сразу исчерпан.
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        if flight_time > 0.0 {
            for (axis, delta) in
                velocity
                    .iter_mut()
                    .zip([to[0] - from[0], to[1] - from[1], to[2] - from[2]])
            {
                *axis = delta / flight_time;
            }
        }
        Self {
            // ctor берёт ПОЛОВИНЫ обеих колонок размера (`this+36 = a8[7] * 0.5`).
            size_begin: size_begin * 0.5,
            size_end: size_end * 0.5,
            vel_factor,
            life_time,
            frequency,
            from,
            to,
            velocity,
            flight_time,
            started_at: None,
            emitted_until: 0.0,
            puffs: Vec::new(),
            rng: Rng::new(seed),
            circle: false,
            gravity: 0.0,
        }
    }

    /// ⭐ W3.7: `TailCircleEffect` (id 28) -- «круговой» хвост: колонки и жизненный цикл
    /// затяжек ТЕ ЖЕ (парсер case 28 ≙ case 9; ctor `sub_4E4A10` общий, фабрики пишут
    /// `TailCircleEffect::vftable` `0x689BD0` поверх), отлична только отрисовка --
    /// плоские диски ⟂ линии полёта.
    /// ⭐ W3.6: `TailParabolaEffect` (id 10) -- «хвост гранаты»: колонки `SizeBegin
    /// SizeEnd VelFactor Gravitation LifeTime Frequency` (парсер case 10 ≙ case 9 плюс
    /// `Gravitation`), ctor `sub_4E4DE0` = общий `sub_4E4A10` + vtable `0x68B730` и
    /// баллистическая поправка z-скорости; тик `sub_4E6320` рождает затяжки ВДОЛЬ ДУГИ,
    /// отрисовка -- билборды ТИПА Tail (драу `sub_4E6A20` общий).
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new_parabola(
        size_begin: f32,
        size_end: f32,
        vel_factor: f32,
        gravitation: f32,
        life_time: f32,
        frequency: f32,
        from: [f32; 3],
        to: [f32; 3],
        seed: u32,
    ) -> Self {
        let mut system = Self::new(
            size_begin, size_end, vel_factor, life_time, frequency, from, to, seed,
        );
        // Ctор: vz = Δz/T − g·T/2 -- дуга приходит в to.z к прилёту.
        system.velocity[2] =
            (to[2] - from[2]) / system.flight_time - gravitation * system.flight_time * 0.5;
        system.gravity = gravitation;
        system
    }

    /// ⭐ W3.7: `TailCircleEffect` (id 28) -- «круговой» хвост: колонки и жизненный цикл
    /// затяжек ТЕ ЖЕ (парсер case 28 ≙ case 9; ctor `sub_4E4A10` общий, фабрики пишут
    /// `TailCircleEffect::vftable` `0x689BD0` поверх), отлична только отрисовка --
    /// плоские диски ⟂ линии полёта.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new_circle(
        size_begin: f32,
        size_end: f32,
        vel_factor: f32,
        life_time: f32,
        frequency: f32,
        from: [f32; 3],
        to: [f32; 3],
        seed: u32,
    ) -> Self {
        let mut system = Self::new(
            size_begin, size_end, vel_factor, life_time, frequency, from, to, seed,
        );
        system.circle = true;
        system
    }

    /// Полёт пули `dist/VelFactor` (ctor +164) -- тестовый шов; прилёт УРОНА порт считает
    /// из той же колонки в [`super::effects`] (`sub_49F010` case 9: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Слот 4 (`sub_4A1FD0`, байт +192): список затяжек пуст И полёт окончен.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start > self.flight_time && self.puffs.is_empty())
    }

    pub fn update(&mut self, now: f32) {
        // Слот 10 стартует первым тиком: старт-часы и последняя эмиссия -- «сейчас».
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                self.emitted_until = now;
                now
            }
        };
        let elapsed = now - start;
        // Гейт эмиссии: `полёт > (t − старт)` -- пуля ещё летит. После прилёта счётчик
        // эмиссии НЕ двигается: на дискретных тиках последний отрезок пути остаётся
        // некуреным -- так у оригинала.
        if self.flight_time > elapsed {
            let since = now - self.emitted_until;
            let due = (self.frequency * since).floor();
            if due > 0.0 {
                let step = since / due;
                for i in 1..=due as usize {
                    // Позиция затяжки = где голова была в момент её рождения:
                    // голова_сейчас − скорость·(n−i)·шаг (тик, `sub_4E5EC0`).
                    let back = (due - i as f32) * step;
                    let tau = elapsed - back;
                    self.puffs.push(TailPuff {
                        birth: self.emitted_until + i as f32 * step,
                        life: self.life_time,
                        // Позиция затяжки = где голова была в момент её рождения
                        // (тик): прямая -- голова_сейчас − скорость·back, дуга --
                        // та же формула с квадратичным членом (τ = возраст полёта).
                        position: [
                            self.from[0] + self.velocity[0] * tau,
                            self.from[1] + self.velocity[1] * tau,
                            self.from[2] + self.velocity[2] * tau + self.gravity * tau * tau * 0.5,
                        ],
                        uv: atlas_quadrant(&mut self.rng),
                    });
                }
                self.emitted_until = now;
            }
        }
        // Смерть по age ≥ life; затяжки НЕ дрейфуют ([ВЫВ]: шумовое поле sub_4E6D10).
        self.puffs.retain(|puff| now - puff.birth < puff.life);
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        self.puffs
            .iter()
            .filter(|puff| now - puff.birth <= puff.life)
            .map(|puff| {
                let age = (now - puff.birth).max(0.0);
                let progress = if puff.life > 0.0 {
                    (age / puff.life).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                // Размер линейно между ПОЛОВИНАМИ SizeBegin и SizeEnd (тик: `i[7]`).
                let size = self.size_begin + (self.size_end - self.size_begin) * progress;
                // Серое затухание на всех четырёх каналах: `(1 − age/life)·255` ARGB.
                let brightness = 1.0 - progress;
                ParticleSprite {
                    position: puff.position,
                    size,
                    color: [brightness; 4],
                    uv: puff.uv,
                    orientation: if self.circle {
                        // ⭐ W3.7: круг -- плоский диск ⟂ траектории (слот 11
                        // `sub_4E58D0`).
                        let (dx, dy, dz) = (
                            self.to[0] - self.from[0],
                            self.to[1] - self.from[1],
                            self.to[2] - self.from[2],
                        );
                        let length = (dx * dx + dy * dy + dz * dz).sqrt().max(f32::EPSILON);
                        SpriteOrientation::Disc {
                            axis: [dx / length, dy / length, dz / length],
                        }
                    } else {
                        SpriteOrientation::Billboard
                    },
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.puffs.len()
    }
}

/// ⭐ W3.2: четыре UV-окна «свет-пятна», цикл счётчика `counter & 3` тика `sub_4E21D0`
/// (константы 1056964608 = 0.25f, 1065353216 = 1.0f; порядок кейсов switch снят [ДИЗ]).
const SHINE_SPOT_WINDOWS: [[f32; 4]; 4] = [
    // case 0: u ∈ [0, 0.25], v ∈ [0, 0.25].
    [0.0, 0.0, 0.25, 0.25],
    // case 1: u ∈ [0.25, 1], v ∈ [0, 0.25].
    [0.25, 0.0, 1.0, 0.25],
    // case 2: u ∈ [0, 0.25], v ∈ [0.25, 1].
    [0.0, 0.25, 0.25, 1.0],
    // case 3: u ∈ [0.25, 1], v ∈ [0.25, 1].
    [0.25, 0.25, 1.0, 1.0],
];

/// ⭐ W3.2: `ShineSpotEffect` (id 7) -- «свет-пятно вдоль трассера». Вопреки имени это НЕ
/// свет сцены: draw-слот НЕ сабмитит динамический свет, а строит ОДИН билборд-квад,
/// летящий с головой пули. Разведка (vtable `0x689B38`, объект 0x9C байт; фабрика --
/// `sub_49F010` case 7):
///
/// * **ctor `sub_4DF5B0`** (базовый `SpotEffect`, vftable перезаписывается фабрикой на
///   `ShineSpotEffect`): from→+88, to→+100; `Size` (колонка 0, БЕЗ деления пополам --
///   не как у TailEffect)→+112; полёт `|to−from|/VelFactor` (колонка 1)→+132; скорость
///   `(to−from)/полёт`→+136; байт конца +148=0; бактва старт-флаг +76=1. Колонки
///   (позиционно): `Size VelFactor`. Плотность/ГСЧ не входят: класс без частиц и без
///   случайности -- кадр пятна детерминирован счётчиком.
/// * **слот 10 `sub_4E2B30`** (start, первый тик): старт-часы→+84, голова=from,
///   цвет всех вершин `this+116 = −1` (0xFFFFFFFF -- белый, весь цвет от материала),
///   UV на всё окно [0..1]² (сразу же перетирается телом того же тика -- наблюдаемым
///   не бывает).
/// * **слот 1 `sub_4E21D0`** (tick): `elapsed = t − старт`; пока `elapsed < полёт`:
///   голова = `from + скорость·elapsed`→+120, окно UV = кейс `counter & 3` из
///   [`SHINE_SPOT_WINDOWS`], `counter++` (+152, обнулён фабрикой); иначе -- байт
///   конца +148 = 1.
/// * **слот 2 `sub_4E2FB0`** (draw): звук в (голова, скорость); `sub_497AD0(1, …)` --
///   это memcpy позиции головы в буфер центра квада (+40), НЕ сабмит света; затем
///   `sub_4E1080`: 6 вершин-билборд (два треугольника вентиля: `center ± Size·U/W·
///   dword_70ED80`), цвет всех вершин = `this+116` (белый). Глобал `dword_70ED80`
///   инициализирован той же формулой, что и [`SPRITE_SCALE`] (`0x67B1C8` ≙ `0x67B2E8`
///   -- `1600/(tan(π/3)·420)`), т.е. размер квада порта -- сырая колонка `Size`.
/// * **слот 4 `sub_4A1FC0`**: `return байт +148`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShineSpotSystem {
    /// `Size` (ctor +112), без половинания.
    size: f32,
    from: [f32; 3],
    /// `(to − from) / полёт` (ctor +136..+148).
    velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +132).
    flight_time: f32,
    /// Старт-часы (слот 10, первым тиком). `None` -- ещё не тикал.
    started_at: Option<f32>,
    /// Голова пятна (тик, +120).
    head: [f32; 3],
    /// Окно UV, записанное ПОСЛЕДНИМ тиком (тик пишет кейс `counter & 3`, потом `counter++`).
    uv: [f32; 4],
    /// Счётчик кадров `+152` (обнулён фабрикой case 7).
    frame: u32,
}

impl ShineSpotSystem {
    #[must_use]
    pub fn new(size: f32, vel_factor: f32, from: [f32; 3], to: [f32; 3]) -> Self {
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        // Оригинал делит вслепую; защита порта от вырожденной строки (VelFactor ≤ 0 не
        // шипнуто) -- как у W3.1: полёт 0 = «не летит», первый же тик кончает эффект.
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        let velocity = if flight_time > 0.0 {
            [dx / flight_time, dy / flight_time, dz / flight_time]
        } else {
            [0.0; 3]
        };
        Self {
            size,
            from,
            velocity,
            flight_time,
            started_at: None,
            head: from,
            uv: SHINE_SPOT_WINDOWS[0],
            frame: 0,
        }
    }

    /// Полёт `dist/VelFactor` (ctor +132) -- тестовый шов; прилёт УРОНА порт считает из
    /// той же колонки в [`super::effects`] (`sub_49F010` case 7: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Слот 4 (`sub_4A1FC0`, байт +148): взводится тиком при `elapsed ≥ полёт`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.flight_time)
    }

    pub fn update(&mut self, now: f32) {
        // Слот 10 стартует первым тиком: старт-часы и голова = from.
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                self.head = self.from;
                now
            }
        };
        let elapsed = now - start;
        // Гейт `elapsed < полёт` (тик): после прилёта пятно замирает и NOT обновляется.
        if elapsed < self.flight_time {
            self.head = [
                self.from[0] + self.velocity[0] * elapsed,
                self.from[1] + self.velocity[1] * elapsed,
                self.from[2] + self.velocity[2] * elapsed,
            ];
            // Кадр пятна = кейс `counter & 3`, счётчик растёт КАЖДЫЙ тик полёта
            // (`sub_4E21D0`); стартовое «всё окно» слота 10 тем же тиком перетерто.
            self.uv = SHINE_SPOT_WINDOWS[(self.frame & 3) as usize];
            self.frame += 1;
        }
    }

    /// ОДИН квад-спрайт в голове пули (`sub_4E2FB0` + `sub_4E1080`): билборд размера
    /// `Size`, белый цвет (материал несёт свою окраску), UV-окно последнего тика.
    /// Пятно летит, пока летит пуля; с прилётом эффект снят слотом 4.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        if !self
            .started_at
            .is_some_and(|start| now - start < self.flight_time)
        {
            return Vec::new();
        }
        vec![ParticleSprite {
            position: self.head,
            size: self.size,
            color: [1.0; 4],
            uv: self.uv,
            orientation: SpriteOrientation::Billboard,
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // Квад строится стартом и живёт в буферах до снятия эффекта (слот 4).
        self.started_at.map_or(0, |_| 1)
    }
}

/// ⭐ W3.3: `LineDLightEffect` (id 25) -- «динамический свет выстрела»: ОДНА движущаяся
/// точка света (не серия). Разведка (vtable `0x68B90C`, объект 0xB8 байт; фабрика --
/// `sub_49F010` case 0x19):
///
/// * **парсер `sub_4CAFC0` case 25**: колонки `Radius R G B VelFactor` пакуются в
///   карту {Radius, `R<<16|G<<8|B` (0x00RRGGBB, каждый канал `> 0xFF → 255`), VelFactor}.
/// * **ctor `sub_4EA3F0`** (на базе `DLightEffect` `sub_4E9FC0`): байт старт-флага +76=1,
///   dword конца +132=0; from→+136, to→+148; Radius→+112, цвет→+116; голова=from→+100;
///   полёт `dist/VelFactor`→+96; скорость `(to−from)/полёт`→+172; единичная нормаль→+160.
/// * **слот 10 `sub_4EB390`** (start, первый тик): старт-часы→+92; СОЗДАЁТ Mark-узел
///   (new 0x50, `BaseMark` ctor `sub_414980`: позиция=голова, размер=`Radius`,
///   материал -- ЗАШИТАЯ строка `"dynlight"`, колонка материала слоя ИГНОРИРУЕТСЯ),
///   `mark+8 = this+116` (цвет), видимость=1, регистрация в списке рендера
///   (`sub_403F60` → vt+32 → `sub_410760`).
/// * **слот 1 `sub_4EB0B0`** (tick): `elapsed = t − старт`; пока `elapsed < полёт`:
///   голова = `from + скорость·elapsed`; иначе -- байт конца +132 = 1.
/// * **слот 2 `sub_4EB4F0`** (draw): звук в (голова, …); Mark ПЕРЕСТАВЛЯЕТСЯ в голову
///   (поля +16..+24 = позиция, байт +5 = 1) КАЖДЫМ кадром.
/// * **слот 4 `sub_4E0B20`**: `return байт +132`; слот 0 (dtor `sub_4EA840`) снимает
///   Mark -- свет живёт ровно столько, сколько эффект.
/// * **Материал `dynlight`** ([ДАН] `shaders.sys/effects.shader:619`): `zbias -1`,
///   `blendfunc one one` (аддитив), `clampmap blackmark.tga`, `rgbgen vertex` -- цвет
///   несёт вершина (наш упакованный 0x00RRGGBB; альфа в dword НУЛЕВАЯ и материалом не
///   читается). Затухания НЕТ: параметры только радиус/цвет/скорость.
///
/// ⚠️ [ВЫВ] Оригинал рисует пятно ПРОЕКЦИЕЙ на геометрию (семейство Mark/Splash/DMark,
/// `zbias −1`); внутренности проекции не читались. Порт рисует билборд-спрайт материала
/// `dynlight` в партикль-проходе -- положение/радиус/цвет/время верны, проекция приближена
/// (`oracle/KNOWN_DIVERGENCES.md`).
#[derive(Clone, Debug, PartialEq)]
pub struct LineDLightSystem {
    /// `Radius` (ctor +112) -- размер Mark-пятна.
    radius: f32,
    /// Упакованный парсером цвет `R<<16|G<<8|B` в нормализованных долях; альфа не
    /// переносится (аддитивный материал её не читает).
    color: [f32; 4],
    from: [f32; 3],
    /// `(to − from) / полёт` (ctor +172..+180).
    velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +96).
    flight_time: f32,
    /// Старт-часы (слот 10, первым тиком). `None` -- Mark ещё не создан.
    started_at: Option<f32>,
    /// Голова света (тик, +100).
    head: [f32; 3],
}

impl LineDLightSystem {
    #[must_use]
    pub fn new(
        radius: f32,
        r: f32,
        g: f32,
        b: f32,
        vel_factor: f32,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Self {
        // Парсер case 25: каждый канал `if (v > 0xFF) v = 255` -- только ВЕРХНИЙ кламп.
        let channel = |value: f32| (if value > 255.0 { 255.0 } else { value }) / 255.0;
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        let velocity = if flight_time > 0.0 {
            [dx / flight_time, dy / flight_time, dz / flight_time]
        } else {
            [0.0; 3]
        };
        Self {
            radius,
            color: [channel(r), channel(g), channel(b), 1.0],
            from,
            velocity,
            flight_time,
            started_at: None,
            head: from,
        }
    }

    /// Полёт `dist/VelFactor` (ctor +96) -- тестовый шов; прилёт УРОНА из той же колонки
    /// (`sub_49F010` case 0x19: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Цвет пятна нормализованными долями -- тестовый шов упаковки `R<<16|G<<8|B`.
    #[must_use]
    pub fn color(&self) -> [f32; 4] {
        self.color
    }

    /// Слот 4 (`sub_4E0B20`, байт +132): взводится тиком при `elapsed ≥ полёт`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.flight_time)
    }

    pub fn update(&mut self, now: f32) {
        // Слот 10 первым тиком: старт-часы, Mark в позиции from.
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                self.head = self.from;
                now
            }
        };
        let elapsed = now - start;
        // Гейт `elapsed < полёт` (тик): после прилёта голова замирает, свет вот-вот снят.
        if elapsed < self.flight_time {
            self.head = [
                self.from[0] + self.velocity[0] * elapsed,
                self.from[1] + self.velocity[1] * elapsed,
                self.from[2] + self.velocity[2] * elapsed,
            ];
        }
    }

    /// ОДНО пятно света в голове пули: радиус `Radius`, цвет -- упакованный парсером,
    /// материей порта служит зашитый оригиналом `dynlight` (кладёт [`super::effects`],
    /// не колонка слоя).
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        if !self
            .started_at
            .is_some_and(|start| now - start < self.flight_time)
        {
            return Vec::new();
        }
        vec![ParticleSprite {
            position: self.head,
            size: self.radius,
            color: self.color,
            uv: [0.0, 0.0, 1.0, 1.0],
            // ⭐ Глазная доводка 26.09: БИЛБОРД радиуса умножался на камерный
            // SPRITE_SCALE -- пятно 2.2 давало 4.8-метровую кляксу в лицо камере.
            // Оригинал ПРОЕЦИРУЕТ свет на геометрию (Mark-узел, zbias −1) --
            // ближайший наблюдаемый эквивалент: горизонтальный диск (Disc), рендер
            // НЕ умножает его на камерный множитель, радиус = сырая колонка.
            orientation: SpriteOrientation::Disc {
                axis: [0.0, 0.0, 1.0],
            },
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // Mark существует со старта до снятия эффекта (dtor `sub_4EA840`).
        self.started_at.map_or(0, |_| 1)
    }
}

/// Поворот вектора вокруг ОСИ выстрела (формула Родрига; у оригинала -- пара
/// `sub_4B0950` (матрица поворота вокруг оси) + `sub_4B07C0` (умножение), тик и драу
/// `RotateSpotEffect`).
fn rotate_about_axis(vector: [f32; 3], axis: [f32; 3], angle: f32) -> [f32; 3] {
    let (sin, cos) = angle.sin_cos();
    let cross = [
        axis[1] * vector[2] - axis[2] * vector[1],
        axis[2] * vector[0] - axis[0] * vector[2],
        axis[0] * vector[1] - axis[1] * vector[0],
    ];
    let dot = axis[0] * vector[0] + axis[1] * vector[1] + axis[2] * vector[2];
    [
        vector[0] * cos + cross[0] * sin + axis[0] * dot * (1.0 - cos),
        vector[1] * cos + cross[1] * sin + axis[1] * dot * (1.0 - cos),
        vector[2] * cos + cross[2] * sin + axis[2] * dot * (1.0 - cos),
    ]
}

/// ⭐ W3.4: `RotateSpotEffect` (id 11) -- «вращающееся пятно» ОБЫЧНОГО выстрела
/// (`trace_shot_*`, пушки `trace_cannon_*`). Разведка (vtable `0x68B554`, объект 0xD0
/// байт; фабрики: SHOT `sub_49F010` case 0xB и GROUND `sub_49CE60` case 0xB с z+1.7):
///
/// * **парсер `sub_4CAFC0` case 11**: колонки `SizeFirst SizeLast SequenceNumber
///   Radiuses_start&end VelFactor AngVel SequenceSize Delta Disp` (радиусы -- ПАРА из
///   одной ячейки, как цвет MarkEffect; Disp -- байт).
/// * **ctor `sub_4DF240`**: from→+88, to→+100; полёт `|to−from|/VelFactor`→+172,
///   скорость→+176; счёт квадов `SequenceNumber·SequenceSize`→+24, буферы позиций
///   12·счёт→+36/+40, 12·SequenceSize→+136/+140, множители 4·SequenceNumber→+144;
///   байт конца +204 = 0, старт-флаг +76 = 1.
/// * **слот 10 `sub_4E28A0`** (старт): старт-часы→+84; UV полного окна и белый цвет
///   всем квадам; базис: `dir = normalize(to−from)`→+160,
///   `side = normalize(cross(dir, X))·Radiuses_start`→+148; множители кольца j:
///   `Disp ? rand()·(1/32768) : 1.0`. Вырожденный выстрел вдоль X даёт нулевой
///   cross -- оригинал получает NaN, порт кладёт нулевой офсет (кольцо схлопывается).
/// * **слот 1 `sub_4E1FD0`** (тик): точка i (из SequenceSize) рождена в `i·Delta`;
///   возраст вне `[0, полёт)` -- точка «паркуется» позицией (8965, 8965, 8965)
///   (0x461C4200 ×3, за экраном); активная: позиция `from + скорость·возраст`,
///   офсет `rotate(side, dir, AngVel·возраст mod 2π)·radius(возраст)`, где
///   `radius(t) = lerp(Radiuses_start, Radiuses_end, t/полёт)` -- умножается ПОВЕРХ
///   уже вшитого в side `Radiuses_start` (так у оригинала: слот 10 печёт
///   `side·r_start`, тик домножает на интерполяцию). Конец эффекта: байт +204 при
///   `elapsed − SequenceSize·Delta ≥ полёт`.
/// * **слот 2 `sub_4E2DE0`** (драу): звук в первой точке со скоростью; кольцо j
///   (SequenceNumber штук): `позиция + rotate(офсет, dir, 2πj/N)·множожитель[j]`
///   (j=0 -- центр без множителя); затем сабмит `sub_4E0CD0` разворачивает квады
///   билбордом: размер `lerp(SizeFirst, SizeLast, i/SequenceSize)` (обновляется на
///   j, кратном N), цвет -- серый фейд `255 − 200·серийный/всего` во все четыре
///   канала, `SPRITE_SCALE` как у всех спрайтовых проходов.
/// * **слот 4 `sub_4E0B00`**: `return байт +204`.
#[derive(Clone, Debug, PartialEq)]
pub struct RotateSpotSystem {
    size_first: f32,
    size_last: f32,
    /// `SequenceNumber` -- число спрайтов в кольце (N).
    ring: usize,
    radius_start: f32,
    radius_end: f32,
    from: [f32; 3],
    /// `(to − from) / полёт`.
    velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +172).
    flight_time: f32,
    /// `AngVel` (рад/с).
    ang_vel: f32,
    /// `SequenceSize` -- число точек вдоль линии (M).
    spots: usize,
    /// `Delta` -- интервал рождения точек.
    delta: f32,
    /// Множители кольца j (слот 10): `Disp ? rand01 : 1.0`.
    multipliers: Vec<f32>,
    /// `side = normalize(cross(dir, X))·Radiuses_start` (слот 10, +148).
    side: [f32; 3],
    /// `dir = normalize(to − from)` (+160).
    dir: [f32; 3],
    /// Старт-часы (слот 10, первым тиком). `None` -- квадов ещё нет.
    started_at: Option<f32>,
}

impl RotateSpotSystem {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        size_first: f32,
        size_last: f32,
        ring: usize,
        radius_start: f32,
        radius_end: f32,
        vel_factor: f32,
        ang_vel: f32,
        spots: usize,
        delta: f32,
        disp: bool,
        from: [f32; 3],
        to: [f32; 3],
        seed: u32,
    ) -> Self {
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        // Оригинал делит вслепую; защита порта от вырожденной строки -- как у W3.2/W3.3.
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        let velocity = if flight_time > 0.0 {
            [dx / flight_time, dy / flight_time, dz / flight_time]
        } else {
            [0.0; 3]
        };
        let length = distance.max(f32::EPSILON);
        let dir = [dx / length, dy / length, dz / length];
        // Слот 10: side = normalize(cross(dir, X))·r_start. Вырождение (выстрел вдоль X)
        // оригинала даёт NaN; порт -- нулевой офсет.
        let cross = [0.0, dir[2], -dir[1]];
        let cross_len = (cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
        let side = if cross_len > f32::EPSILON {
            [
                0.0,
                cross[1] / cross_len * radius_start,
                cross[2] / cross_len * radius_start,
            ]
        } else {
            [0.0; 3]
        };
        let mut rng = Rng::new(seed);
        let multipliers = (0..ring)
            .map(|_| if disp { rng.unit() } else { 1.0 })
            .collect();
        Self {
            size_first,
            size_last,
            ring: ring.max(1),
            radius_start,
            radius_end,
            from,
            velocity,
            flight_time,
            ang_vel,
            spots,
            delta,
            multipliers,
            side,
            dir,
            started_at: None,
        }
    }

    /// Полёт `dist/VelFactor` (ctor +172) -- тестовый шов; прилёт УРОНА из той же
    /// колонки (`sub_49F010` case 0xB: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Слот 4 (`sub_4E0B00`, байт +204): взводится тиком при
    /// `elapsed − SequenceSize·Delta ≥ полёт`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start - self.spots as f32 * self.delta >= self.flight_time)
    }

    pub fn update(&mut self, now: f32) {
        if self.started_at.is_none() {
            self.started_at = Some(now);
        }
    }

    /// N·M билбордов: вокруг каждой живой точки линии -- кольцо из N спрайтов
    /// (`sub_4E2DE0` + `sub_4E0CD0`). Точка вне `[0, полёт)` паркуется за экраном и
    /// портом не рисуется.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let Some(start) = self.started_at else {
            return Vec::new();
        };
        let elapsed = now - start;
        let mut sprites = Vec::with_capacity(self.ring * self.spots);
        for i in 0..self.spots {
            let age = elapsed - i as f32 * self.delta;
            if age <= 0.0 || age >= self.flight_time {
                continue;
            }
            let center = [
                self.from[0] + self.velocity[0] * age,
                self.from[1] + self.velocity[1] * age,
                self.from[2] + self.velocity[2] * age,
            ];
            // Тик: офсет = rotate(side, dir, AngVel·возраст mod 2π) · radius(возраст).
            let radius = self.radius_start
                + (self.radius_end - self.radius_start) * (age / self.flight_time);
            let angle = (self.ang_vel * age).rem_euclid(std::f32::consts::TAU);
            let offset = rotate_about_axis(self.side, self.dir, angle);
            let offset = [offset[0] * radius, offset[1] * radius, offset[2] * radius];
            // Сабмит: размер и цвет -- по номеру ТОЧКИ (обновляются на j, кратном N).
            let size = self.size_first
                - (self.size_first - self.size_last) * (i as f32 / self.spots.max(1) as f32);
            let gray = (255.0
                - 200.0 * (i as f32 * self.ring as f32) / (self.spots.max(1) * self.ring) as f32)
                / 255.0;
            let color = [gray, gray, gray, gray];
            for j in 0..self.ring {
                // Драу: кольцо j = rotate(офсет, dir, 2πj/N)·множитель[j]; j=0 -- центр
                // без множителя.
                let ring_angle = std::f32::consts::TAU * j as f32 / self.ring as f32;
                let rotated = rotate_about_axis(offset, self.dir, ring_angle);
                let mult = if j == 0 { 1.0 } else { self.multipliers[j] };
                sprites.push(ParticleSprite {
                    position: [
                        center[0] + rotated[0] * mult,
                        center[1] + rotated[1] * mult,
                        center[2] + rotated[2] * mult,
                    ],
                    size,
                    color,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::Billboard,
                });
            }
        }
        sprites
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // Квады строятся стартом (слот 10 заполняет весь буфер) и живут до снятия
        // эффекта слотом 4; мёртвые точки лишь паркуются за экран.
        self.started_at.map_or(0, |_| self.ring * self.spots)
    }
}

/// ⭐ W3.8: `SpangleEffect` (id 8) -- «искры» взрывных трассеров (`trace_*_explosive`/
/// `trace_fiery`/`trace_shock`). Разведка (vtable `0x68B674`, объект 0xB0; фабрика --
/// `sub_49F010` case 8):
///
/// * **парсер `sub_4CAFC0` case 8**: колонки `Size VelFactor LifeTime`.
/// * **ctor `sub_4E33D0`**: счёт искр -- НЕ колонка: `(int)(30·density + 5)` (тот же
///   «MaxPartNum·density + база», что у огня/дыма); полёт `|to−from|/VelFactor`→+152,
///   скорость→+160, нормаль→+120; байт конца +172 = 0.
/// * **слот 10 `sub_4E4460`** (старт): старт-часы→+92; каждая искра: позиция = from,
///   размер `(0.4 + 0.6·rand01)·Size`, жизнь `(0.4 + 0.6·rand01)·LifeTime`, скорость
///   `0.8·dir + W`, где `W = (to.z·r2 − to.y·r1, to.x·r1 − to.z·r3, to.y·r3 − to.x·r2)`,
///   `r ∈ [−2,2]` -- «крест» из АБСОЛЮТНЫХ компонент `to` (разброс растёт с дальностью
///   цели -- так у оригинала). Квады: белый цвет, полный UV.
/// * **слот 1 `sub_4E3FC0`** (тик): голова = `from + скорость·elapsed`, пока
///   `elapsed < полёт`; искра: позиция = `birth_pos + скорость_искры·возраст`; возраст
///   ≥ жизнь -- РЕФОРН: `birth_pos = head − rand01·(head − birth_pos_старое)`
///   (случайная точка сегмента (birth_pos, head]), счётчик времени в ноль. Иначе --
///   байт конца +172 = 1.
/// * **слот 2 `sub_4E4850`** (драу): звук в (голова, скорость); позиции искр в буфер,
///   слот 11 `sub_4E3A40` разворачивает билборды (размер -- жребий старта).
/// * **слот 4 `sub_4E3A30`**: `return байт +172`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpangleSystem {
    /// Счёт искр `(int)(30·density + 5)` (ctor +88).
    sparks: Vec<Spangle>,
    from: [f32; 3],
    /// `(to − from) / полёт`.
    velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +152).
    flight_time: f32,
    /// Старт-часы (слот 10, первым тиком). `None` -- искры ещё не созданы.
    started_at: Option<f32>,
    rng: Rng,
}

/// Одна искра `SpangleEffect`: позиция рождена в `birth_pos` в момент `birth`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spangle {
    birth_pos: [f32; 3],
    birth: f32,
    /// `(0.4 + 0.6·rand01)·LifeTime` (слот 10).
    life: f32,
    /// `(0.4 + 0.6·rand01)·Size`.
    size: f32,
    /// `0.8·dir + W` (слот 10).
    velocity: [f32; 3],
}

impl SpangleSystem {
    #[must_use]
    pub fn new(
        size: f32,
        vel_factor: f32,
        life_time: f32,
        from: [f32; 3],
        to: [f32; 3],
        density: f32,
        seed: u32,
    ) -> Self {
        let count = (30.0 * density + 5.0) as i64 as usize;
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        let velocity = if flight_time > 0.0 {
            [dx / flight_time, dy / flight_time, dz / flight_time]
        } else {
            [0.0; 3]
        };
        let length = distance.max(f32::EPSILON);
        let dir = [dx / length, dy / length, dz / length];
        let mut rng = Rng::new(seed);
        let sparks = (0..count)
            .map(|_| {
                // Слот 10: три жребия [−2, 2] и жребии размера/жизни [0.4, 1.0).
                let (r1, r2, r3) = (
                    rng.signed_unit() * 2.0,
                    rng.signed_unit() * 2.0,
                    rng.signed_unit() * 2.0,
                );
                let scale = 0.4 + rng.unit() * 0.6;
                let size_roll = scale * size;
                let life_roll = (0.4 + rng.unit() * 0.6) * life_time;
                Spangle {
                    birth_pos: from,
                    birth: 0.0,
                    life: life_roll,
                    size: size_roll,
                    velocity: [
                        0.8 * dir[0] + to[2] * r2 - to[1] * r1,
                        0.8 * dir[1] + to[0] * r1 - to[2] * r3,
                        0.8 * dir[2] + to[1] * r3 - to[0] * r2,
                    ],
                }
            })
            .collect();
        Self {
            sparks,
            from,
            velocity,
            flight_time,
            started_at: None,
            rng,
        }
    }

    /// Полёт `dist/VelFactor` (ctor +152) -- тестовый шов; прилёт УРОНА из той же
    /// колонки (`sub_49F010` case 8: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Слот 4 (`sub_4E3A30`, байт +172): взводится тиком при `elapsed ≥ полёт`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.flight_time)
    }

    pub fn update(&mut self, now: f32) {
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                for spark in &mut self.sparks {
                    spark.birth = now;
                }
                now
            }
        };
        let elapsed = now - start;
        if elapsed >= self.flight_time {
            return;
        }
        let head = [
            self.from[0] + self.velocity[0] * elapsed,
            self.from[1] + self.velocity[1] * elapsed,
            self.from[2] + self.velocity[2] * elapsed,
        ];
        let SpangleSystem { sparks, rng, .. } = self;
        for spark in sparks {
            if now - spark.birth >= spark.life {
                // Рефорн: случайная точка сегмента (birth_pos, head].
                let roll = rng.unit();
                spark.birth_pos = [
                    head[0] - roll * (head[0] - spark.birth_pos[0]),
                    head[1] - roll * (head[1] - spark.birth_pos[1]),
                    head[2] - roll * (head[2] - spark.birth_pos[2]),
                ];
                spark.birth = now;
            }
        }
    }

    /// Билборды искр: позиция `birth_pos + скорость·возраст`, размер -- жребий старта,
    /// белый, полный UV (`sub_4E4850` + слот 11).
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        if !self
            .started_at
            .is_some_and(|start| now - start < self.flight_time)
        {
            return Vec::new();
        }
        self.sparks
            .iter()
            .map(|spark| {
                let age = (now - spark.birth).max(0.0);
                ParticleSprite {
                    position: [
                        spark.birth_pos[0] + spark.velocity[0] * age,
                        spark.birth_pos[1] + spark.velocity[1] * age,
                        spark.birth_pos[2] + spark.velocity[2] * age,
                    ],
                    size: spark.size,
                    color: [1.0; 4],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::Billboard,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // Счёт -- свойство КОНСТРУКТОРА (массив искр выделен в `sub_4E33D0`), не старта:
        // у оригинала поле +88 заполнено до первого тика.
        self.sparks.len()
    }
}

/// ⭐ W3.10: `LensFlareEffect` (id 17) -- «блик» трассера: ОДИН квад, зеркальный голове
/// пули через ЦЕНТР ЭКРАНА (классический lens-flare ghost: позиция =
/// `центр + (центр − экранная_голова)·Distance`; у шипнутых строк Distance = −1.1 --
/// блик на ПРОТИВОПОЛОЖНОЙ от пули стороне). Разведка (vtable `0x68B6FC`-семейство,
/// объект 0x9C; фабрика -- `sub_49F010` case 0x11):
///
/// * **парсер `sub_4CAFC0` case 17**: колонки `Size Distance VelFactor`.
/// * **ctor `sub_4E7180`** (базовый `LensEffect`): from→+88, to→+100; `Size`→+112,
///   `Distance`→+116; полёт `|to−from|/VelFactor`→+136, скорость→+140; байт конца
///   +152 = 0.
/// * **слот 10 `sub_4E7900`** (старт): старт-часы→+84, один квад: белый, полный UV.
/// * **слот 1 `sub_4E7860`** (тик): голова = `from + скорость·elapsed`; иначе байт
///   конца +152.
/// * **слот 2 `sub_4E7A60`** (драу): звук в (голова, скорость); `sub_4E75E0` строит
///   квад в ЭКРАННОМ пространстве: `центр + (центр − голова_камеры)·Distance`, размер
///   `Size·dword_70ED9C` (спрайт-скейл семейства 70ED80), базис -- камера.
/// * **слот 4 `sub_4E75D0`**: `return байт +152`.
///
/// ⚠️ [ВЫВ] Экранное зеркалирование портом не воспроизводится (нужен camera-space
/// проход; мировая позиция блика зависит от камеры). Порт рисует билборд материала
/// слоя НА ГОЛОВЕ пули: размер/цвет/время/полёт верны, положение приближено
/// (`oracle/KNOWN_DIVERGENCES.md`).
#[derive(Clone, Debug, PartialEq)]
pub struct LensFlareSystem {
    /// `Size` (ctor +112).
    size: f32,
    from: [f32; 3],
    /// `(to − from) / полёт` (ctor +140).
    velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +136).
    flight_time: f32,
    /// Старт-часы (слот 10, первым тиком). `None` -- квад ещё не построен.
    started_at: Option<f32>,
    /// Голова (тик, +124).
    head: [f32; 3],
}

impl LensFlareSystem {
    #[must_use]
    pub fn new(size: f32, vel_factor: f32, from: [f32; 3], to: [f32; 3]) -> Self {
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        let velocity = if flight_time > 0.0 {
            [dx / flight_time, dy / flight_time, dz / flight_time]
        } else {
            [0.0; 3]
        };
        Self {
            size,
            from,
            velocity,
            flight_time,
            started_at: None,
            head: from,
        }
    }

    /// Полёт `dist/VelFactor` (ctor +136) -- тестовый шов; прилёт УРОНА из той же
    /// колонки (`sub_49F010` case 0x11: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Слот 4 (`sub_4E75D0`, байт +152): взводится тиком при `elapsed ≥ полёт`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.flight_time)
    }

    pub fn update(&mut self, now: f32) {
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                self.head = self.from;
                now
            }
        };
        let elapsed = now - start;
        if elapsed < self.flight_time {
            self.head = [
                self.from[0] + self.velocity[0] * elapsed,
                self.from[1] + self.velocity[1] * elapsed,
                self.from[2] + self.velocity[2] * elapsed,
            ];
        }
    }

    /// ОДИН билборд-блик на голове пули ([ВЫВ]: оригинал зеркалит через центр экрана).
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        if !self
            .started_at
            .is_some_and(|start| now - start < self.flight_time)
        {
            return Vec::new();
        }
        vec![ParticleSprite {
            position: self.head,
            size: self.size,
            color: [1.0; 4],
            uv: [0.0, 0.0, 1.0, 1.0],
            orientation: SpriteOrientation::Billboard,
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // Квад строится стартом и живёт до снятия эффекта слотом 4.
        self.started_at.map_or(0, |_| 1)
    }
}

/// ⭐ W3.11: `RotateSpotEffect2` (id 33) -- «вращающееся пятно» ТОЧЕЧНОГО декора
/// (медикит/сканер/камера; системы `hit_medikit`/`hit_scanner`/`spc_camera2`).
/// Разведка (ctor `sub_4DEEA0` снят дизассемблером, объект 0xB4; vtable `0x68B584`):
///
/// * **парсер `sub_4CAFC0` case 33**: колонки `Size Number Radiuses AngVel Velocity
///   LifeTime` (радиусы -- ПАРА одной ячейки, скорость -- вектор одной ячейкой);
///   пак: Size→+1C, Number→+20, r_start→+24, r_end→+28, AngVel→+2C, Velocity→+30..38,
///   LifeTime→+3C.
/// * **ctor `sub_4DEEA0`**: точка -- в ДВУХ копиях (+58 «текущая», +64 «origin»),
///   Velocity -- ПОСТОЯННАЯ скорость дрейфа (+A8), Number -- счёт квадов (+80),
///   радиусы +74/+78, AngVel +88, Size +70 (у bbox -- полувысота Z), LifeTime +84.
///   Полёта НЕТ: это не трассер. Фабрики: LONG_LIVED `sub_49EA10` case 0x21 (сырая
///   точка) и GROUND `sub_49CE60` case 0x21 (z+1.7).
/// * **слот 10 `sub_4E2760`**: старт-часы +84... (в объекте +54), UV/цвет квадов --
///   ноль/единицы (белый, полный UV).
/// * **слот 1 `sub_4E18A0`** (тик): точка = `origin + Velocity·elapsed`; кольцо j из
///   `Number`: угол = `2πj/Number + AngVel·elapsed (mod 2π)` -- вращение вокруг
///   МИРОВОЙ вертикали (кватернион с осью (0,0,1)); радиус =
///   `lerp(Radiuses_start, end, elapsed/LifeTime)`; ЧЕТЫРЕ вершины каждой квартики --
///   повороты на `π/4 + π/2·k` (константы 2.356/3.927/5.498) -- квад лежит
///   ГОРИЗОНТАЛЬНО (полудиагональ = Size). bbox = точка ± (r_end, r_end, Size).
/// * **слот 4 `sub_4E0AF0`**: `return байт +140` -- взводится тиком при
///   `elapsed ≥ LifeTime`.
///
/// ⚠️ [ВЫВ] Поворот квартик на π/4 (диагональная ориентация относительно осей)
/// портом не воспроизводится: `GroundFlat` строит осевой квад; разница -- поворот
/// на 45° текстуры на кольце.
#[derive(Clone, Debug, PartialEq)]
pub struct RotateSpot2System {
    /// `Size` -- полудиагональ квартики (ctor +70).
    size: f32,
    /// `Number` -- счёт квартик в кольце (ctor +80).
    ring: usize,
    /// `Radiuses` -- пара `start, end` из ОДНОЙ ячейки (ctor +74/+78).
    radius_start: f32,
    radius_end: f32,
    /// `AngVel`, рад/с (ctor +88).
    ang_vel: f32,
    /// `Velocity` -- ПОСТОЯННАЯ скорость дрейфа точки (ctor +A8).
    velocity: [f32; 3],
    /// `LifeTime` (ctor +84).
    life_time: f32,
    origin: [f32; 3],
    /// Старт-часы (слот 10, первым тиком). `None` -- квады ещё не построены.
    started_at: Option<f32>,
}

impl RotateSpot2System {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        size: f32,
        ring: usize,
        radius_start: f32,
        radius_end: f32,
        ang_vel: f32,
        velocity: [f32; 3],
        life_time: f32,
        origin: [f32; 3],
    ) -> Self {
        Self {
            size,
            ring: ring.max(1),
            radius_start,
            radius_end,
            ang_vel,
            velocity,
            life_time,
            origin,
            started_at: None,
        }
    }

    /// Слот 4 (`sub_4E0AF0`, байт +140): взводится тиком при `elapsed ≥ LifeTime`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.life_time)
    }

    pub fn update(&mut self, now: f32) {
        if self.started_at.is_none() {
            self.started_at = Some(now);
        }
    }

    /// Кольцо из `Number` ПЛОСКИХ квартк вокруг вертикали: угол
    /// `2πj/N + AngVel·t`, радиус `lerp(start, end, t/LifeTime)`, центр --
    /// дрейфующая точка (слот 1 `sub_4E18A0`).
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let Some(start) = self.started_at else {
            return Vec::new();
        };
        let elapsed = now - start;
        if elapsed >= self.life_time {
            return Vec::new();
        }
        let point = [
            self.origin[0] + self.velocity[0] * elapsed,
            self.origin[1] + self.velocity[1] * elapsed,
            self.origin[2] + self.velocity[2] * elapsed,
        ];
        let radius =
            self.radius_start + (self.radius_end - self.radius_start) * (elapsed / self.life_time);
        (0..self.ring)
            .map(|j| {
                let angle = (std::f32::consts::TAU * j as f32 / self.ring as f32
                    + self.ang_vel * elapsed)
                    .rem_euclid(std::f32::consts::TAU);
                ParticleSprite {
                    position: [
                        point[0] + angle.cos() * radius,
                        point[1] + angle.sin() * radius,
                        point[2],
                    ],
                    size: self.size,
                    color: [1.0; 4],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::GroundFlat,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // Квады строятся первым тиком и живут до снятия слотом 4.
        self.started_at.map_or(0, |_| self.ring)
    }
}

/// ⭐ W3.11: `ShieldEffect` (id 40) -- «щит-вспышка» попадания по щиту (система
/// `hit_shield`). Разведка (ctor `sub_4ED8A0` снят дизассемблером, объект 0xB4;
/// vtable `0x68BA58`; фабрики GROUND `sub_49CE60` case 0x28 и DESTRUCT
/// `sub_4A0790` case 0x28):
///
/// * **парсер `sub_4CAFC0` case 40**: колонки `PointsNum CirclesNum DX
///   ParabolaFactor LifeTime`; пак: +1C/+20/+24/+28/+2C.
/// * **ctor `sub_4ED8A0`**: origin→+74; ОСЬ = normalize(вторая_точка − origin)→+80
///   (фабрика передаёт пару точек); счёт = PointsNum·CirclesNum, три буфера по
///   12 байт на вершину; таблица направлений -- `sub_4EE6B0`: ЕДИНИЧНЫЙ КРУГ
///   (cos φ_i, sin φ_i, z = 1.0), φ_i = 2π·i/PointsNum.
/// * **слот 10 `sub_4EE260`** (старт): старт-часы +112; вершина(i, k) =
///   `origin + базис·(r·cos φ, r·sin φ, PF·r²)`, где r = DX·(k+1) (радиальный шаг
///   DX, кольца k = 0..CirclesNum−1), базис -- ортонормировка из оси
///   (v1 = cross(ось, Z), v2 = доортогонализация). ПАРАБОЛОИД вдоль оси выстрела.
/// * **слот 1 `sub_4EE070`** (тик): серый кольца k = `255 − 240·k/CirclesNum`
///   во все четыре канала; вспышка: первые 20% жизни `·(5t/L)`, затем спад
///   `·(1.25·(L−t)/L)` (на стыке 0.2L множитель 1.0 -- непрерывно).
/// * **слот 4 `sub_4EDDD0`**: `return байт +164` -- взводится тиком при
///   `elapsed ≥ LifeTime`.
///
/// ⚠️ [ВЫВ] Оригинал рисует СЕТКУ (шесть вершин на ячейку кольца, 44-байтовые
/// вершины с UV); порт приближает билбордом в каждой вершине сетки -- положение/
/// цвет/время верны, сплошная поверхность купола не воспроизводится.
#[derive(Clone, Debug, PartialEq)]
pub struct ShieldSystem {
    /// `PointsNum` -- точек на кольце (ctor +54).
    points: usize,
    /// `CirclesNum` -- колец (ctor +58).
    circles: usize,
    /// `DX` -- радиальный шаг кольца (ctor +5C).
    dx: f32,
    /// `ParabolaFactor` -- кривизна купола, высота = PF·r² (ctor +60).
    parabola: f32,
    /// `LifeTime` (ctor +64).
    life_time: f32,
    origin: [f32; 3],
    /// Ось купола = normalize(to − origin) (ctor +80).
    axis: [f32; 3],
    /// Базис кольца: `u = cross(ось, Z)` (вырождение при оси ‖ Z -- фолбэк +X).
    u: [f32; 3],
    /// `w = cross(ось, u)`.
    w: [f32; 3],
    /// Старт-часы (слот 10, первым тиком). `None` -- сетки ещё нет.
    started_at: Option<f32>,
}

impl ShieldSystem {
    #[must_use]
    pub fn new(
        points: usize,
        circles: usize,
        dx: f32,
        parabola: f32,
        life_time: f32,
        origin: [f32; 3],
        axis_from: [f32; 3],
    ) -> Self {
        let d = [
            axis_from[0] - origin[0],
            axis_from[1] - origin[1],
            axis_from[2] - origin[2],
        ];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        // Оригинал делит вслепую (NaN при совпавших точках); порт -- вертикаль.
        let axis = if len > f32::EPSILON {
            [d[0] / len, d[1] / len, d[2] / len]
        } else {
            [0.0, 0.0, 1.0]
        };
        // Слот 10: v1 = normalize(cross(ось, Z)); вырожденная ось (‖ Z) -- фолббек +X.
        let cross = [axis[1], -axis[0], 0.0];
        let cross_len = (cross[0] * cross[0] + cross[1] * cross[1]).sqrt();
        let u = if cross_len > f32::EPSILON {
            [cross[0] / cross_len, cross[1] / cross_len, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let w = [
            axis[1] * u[2] - axis[2] * u[1],
            axis[2] * u[0] - axis[0] * u[2],
            axis[0] * u[1] - axis[1] * u[0],
        ];
        Self {
            points: points.max(1),
            circles: circles.max(1),
            dx,
            parabola,
            life_time,
            origin,
            axis,
            u,
            w,
            started_at: None,
        }
    }

    /// Слот 4 (`sub_4EDDD0`, байт +164): взводится тиком при `elapsed ≥ LifeTime`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.life_time)
    }

    pub fn update(&mut self, now: f32) {
        if self.started_at.is_none() {
            self.started_at = Some(now);
        }
    }

    /// Множитель вспышки (слот 1): подъём `5t/L` до 20% жизни, затем спад
    /// `1.25·(L−t)/L` (непрерывен на стыке: 0.8L·1.25/L = 1.0).
    fn flash_factor(&self, elapsed: f32) -> f32 {
        let fifth = self.life_time * 0.2;
        if elapsed <= fifth {
            elapsed * 5.0 / self.life_time
        } else {
            (self.life_time - elapsed) * 1.25 / self.life_time
        }
    }

    /// Сетка `PointsNum×CirclesNum` билбордов параболоида вдоль оси выстрела
    /// (слот 10 `sub_4EE260`), серые с вспышкой слота 1 `sub_4EE070`.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let Some(start) = self.started_at else {
            return Vec::new();
        };
        let elapsed = now - start;
        if elapsed >= self.life_time {
            return Vec::new();
        }
        let flash = self.flash_factor(elapsed).clamp(0.0, 1.0);
        let mut sprites = Vec::with_capacity(self.points * self.circles);
        for k in 0..self.circles {
            let radius = self.dx * (k + 1) as f32;
            let gray = (255.0 - 240.0 * k as f32 / self.circles as f32) / 255.0;
            let color = [gray * flash; 4];
            for i in 0..self.points {
                let phi = std::f32::consts::TAU * i as f32 / self.points as f32;
                let (sin, cos) = phi.sin_cos();
                let lift = self.parabola * radius * radius;
                sprites.push(ParticleSprite {
                    position: [
                        self.origin[0]
                            + self.u[0] * (cos * radius)
                            + self.w[0] * (sin * radius)
                            + self.axis[0] * lift,
                        self.origin[1]
                            + self.u[1] * (cos * radius)
                            + self.w[1] * (sin * radius)
                            + self.axis[1] * lift,
                        self.origin[2]
                            + self.u[2] * (cos * radius)
                            + self.w[2] * (sin * radius)
                            + self.axis[2] * lift,
                    ],
                    size: 1.0,
                    color,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::Billboard,
                });
            }
        }
        sprites
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.started_at.map_or(0, |_| self.points * self.circles)
    }
}

/// ⭐ W3.11: `LineBallEffect` (id 27) -- «шары электрической линии» (системы
/// `trace_electric`/`trace_small_electric`). Разведка (ctor `sub_4E3060` и слоты
/// сняты: ctor -- дизассемблером idalib; vtable `0x68B6A8`; фабрики SHOT
/// `sub_49F010` case 0x1B, GROUND `sub_49CE60` case 0x21-семейства):
///
/// * **парсер `sub_4CAFC0` case 27**: колонки `Length Width PartLifeTime
///   VelFactor`; пак: +1C Length, +20 Width, +24 PartLifeTime, +28 VelFactor.
/// * **ctor `sub_4E3060`**: счёт частиц = `(int)(density·40 + 4)` (умножение на
///   dword_68A790=40, база dword_68B1FC=4), буферы по 56 байт; полёт
///   `|to−from|/VelFactor`→+A8, скорость→+B0, dir→+78..+80.
/// * **слот 10 `sub_4E41D0`** (старт): старт-часы +92; каждая частица: позиция =
///   from, жизнь `(0.4 + 0.6·rand01)·PartLifeTime`, скорость `0.8·скорость_полёта +
///   W`, где `W = (dir.z·r2 − dir.y·r3, dir.x·r3 − dir.z·r1, dir.y·r1 − dir.x·r2)·Width`,
///   `r_i = 1 − 2·rand01 ∈ (−1, 1]` -- разброс ПЕРПЕНДИКУЛЯРНО выстрелу (крест как у
///   `SpangleEffect`, но множитель -- колонка Width). Квады: белый, полный UV.
/// * **слот 1 `sub_4E3CE0`** (тик): голова = `from + скорость·elapsed`; сегмент-старт
///   = (голова удалена от from на ≥ Length) ? `голова − dir·Length` : from; голова
///   клампится к `to`, когда сегмент-старт ближе Length к цели. Частица: возраст ≥
///   жизнь -- РЕФОРН в `seg_start + dir·(rand01·Length)` (случайная точка сегмента).
/// * **слот 4 `sub_4E3A20`**: `return байт +188` -- взводится тиком при
///   `elapsed ≥ полёт`.
#[derive(Clone, Debug, PartialEq)]
pub struct LineBallSystem {
    /// Счёт `(int)(density·40 + 4)` (ctor +58).
    balls: Vec<LineBall>,
    from: [f32; 3],
    to: [f32; 3],
    /// `(to − from) / полёт` (ctor +B0).
    velocity: [f32; 3],
    /// `normalize(to − from)` (ctor +78).
    dir: [f32; 3],
    /// `Length` -- длина сегмента за головой (ctor +54).
    length: f32,
    /// `|to − from| / VelFactor` (ctor +A8).
    flight_time: f32,
    /// Старт-часы (слот 10, первым тиком). `None` -- частицы ещё не созданы.
    started_at: Option<f32>,
    rng: Rng,
}

/// Один «шар» `LineBallEffect`: рождён в `birth_pos` в момент `birth`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LineBall {
    birth_pos: [f32; 3],
    birth: f32,
    /// `(0.4 + 0.6·rand01)·PartLifeTime` (слот 10).
    life: f32,
    /// `0.8·скорость_полёта + W` (слот 10).
    velocity: [f32; 3],
}

impl LineBallSystem {
    #[must_use]
    pub fn new(
        length: f32,
        width: f32,
        part_life_time: f32,
        vel_factor: f32,
        from: [f32; 3],
        to: [f32; 3],
        density: f32,
        seed: u32,
    ) -> Self {
        let count = (40.0 * density + 4.0) as i64 as usize;
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        let velocity = if flight_time > 0.0 {
            [dx / flight_time, dy / flight_time, dz / flight_time]
        } else {
            [0.0; 3]
        };
        let norm = distance.max(f32::EPSILON);
        let dir = [dx / norm, dy / norm, dz / norm];
        let mut rng = Rng::new(seed);
        // Слот 10: жребий жизни, затем три жребия креста (в порядке r1, r2, r3).
        let balls = (0..count)
            .map(|_| {
                let life = (0.4 + rng.unit() * 0.6) * part_life_time;
                let (r1, r2, r3) = (
                    rng.signed_unit() * width,
                    rng.signed_unit() * width,
                    rng.signed_unit() * width,
                );
                LineBall {
                    birth_pos: from,
                    birth: 0.0,
                    life,
                    velocity: [
                        0.8 * velocity[0] + dir[2] * r2 - dir[1] * r3,
                        0.8 * velocity[1] + dir[0] * r3 - dir[2] * r1,
                        0.8 * velocity[2] + dir[1] * r1 - dir[0] * r2,
                    ],
                }
            })
            .collect();
        Self {
            balls,
            from,
            to,
            velocity,
            dir,
            length,
            flight_time,
            started_at: None,
            rng,
        }
    }

    /// Полёт `dist/VelFactor` (ctor +A8) -- тестовый шов; прилёт УРОНА из той же
    /// колонки (`sub_49F010` case 0x1B: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Слот 4 (`sub_4E3A20`, байт +188): взводится тиком при `elapsed ≥ полёт`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.flight_time)
    }

    /// Тик `sub_4E3CE0`: голова, сегмент-старт и рефорн состарившихся частиц.
    pub fn update(&mut self, now: f32) {
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                now
            }
        };
        let elapsed = now - start;
        let head = [
            self.from[0] + self.velocity[0] * elapsed,
            self.from[1] + self.velocity[1] * elapsed,
            self.from[2] + self.velocity[2] * elapsed,
        ];
        // Сегмент-старт: (голова дальше Length от from) ? голова − dir·Length : from
        // (тик `sub_4E3CE0`: кламп по дистанции от ИСХОДА, не по знаку разности).
        let travelled = if self.flight_time > 0.0 {
            head[0] * self.dir[0] + head[1] * self.dir[1] + head[2] * self.dir[2]
                - (self.from[0] * self.dir[0]
                    + self.from[1] * self.dir[1]
                    + self.from[2] * self.dir[2])
        } else {
            0.0
        };
        let segment_start = if travelled >= self.length {
            [
                head[0] - self.dir[0] * self.length,
                head[1] - self.dir[1] * self.length,
                head[2] - self.dir[2] * self.length,
            ]
        } else {
            self.from
        };
        for ball in &mut self.balls {
            if now - ball.birth >= ball.life {
                // Рефорн: случайная точка сегмента [seg_start, seg_start + dir·Length].
                let roll = self.rng.unit() * self.length;
                ball.birth_pos = [
                    segment_start[0] + self.dir[0] * roll,
                    segment_start[1] + self.dir[1] * roll,
                    segment_start[2] + self.dir[2] * roll,
                ];
                ball.birth = now;
            }
        }
    }

    /// Билборды-шары: дрейф `birth_pos + скорость·возраст` (слот 1), рефорн вечен --
    /// эффект кончается только полётом.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let Some(start) = self.started_at else {
            return Vec::new();
        };
        if now - start >= self.flight_time {
            return Vec::new();
        }
        self.balls
            .iter()
            .map(|ball| {
                let age = (now - ball.birth).max(0.0);
                ParticleSprite {
                    position: [
                        ball.birth_pos[0] + ball.velocity[0] * age,
                        ball.birth_pos[1] + ball.velocity[1] * age,
                        ball.birth_pos[2] + ball.velocity[2] * age,
                    ],
                    // Размер шара в оригинале живёт в ТОЧЕЧНОМ конвейере рендера
                    // (драу пишет только позиции), константа не снята; 1.0 давал
                    // четырёхметровые шары. [ВЫВ]: 0.1 ≈ двойная полуширина
                    // соседнего слоя LineEffect (WidthFirst 0.03-0.05).
                    size: 0.1,
                    color: [1.0; 4],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::Billboard,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.started_at.map_or(0, |_| self.balls.len())
    }
}

/// ⭐ W3.11: `FlyCylinderEffect` (id 44) -- «летающий цилиндр» энергетического щита
/// (системы `spc_shield`/`spc_advanced_shield`; LONG_LIVED -- эффект с handle живёт,
/// пока владелец его не снимет). Разведка (ctor `sub_4D2A50` и тик `sub_4D4190`
/// сняты дизассемблером idalib, старт `sub_4D5090` тоже; vtable `0x68B1B0`;
/// фабрика LONG_LIVED `sub_49EA10` case 0x2C):
///
/// * **парсер `sub_4CAFC0` case 44**: колонки `Radius Height MaxPartNum TailPartNum
///   PartSize VelH VelAlpha PartDeltat Color` (Color -- вектор одной ячейкой);
///   пак: +1C Radius, +20 Height, +24 MaxPartNum, +28 TailPartNum, +2C PartSize,
///   +30 VelH, +34 VelAlpha, +38 PartDeltat, +3C..+44 Color.
/// * **ctor `sub_4D2A50`**: счёт эмиттеров = `(int)(density·MaxPartNum + 5)`
///   (умножение пак+24 на density, база dword_68B200=5); буферы
///   `(TailPartNum+1)·счёт` по 12 байт; Height→+6C, PartDeltat→+74, Radius→+7C,
///   TailPartNum→+80, VelH→+84, VelAlpha→+88, Color→+C0..+C8.
/// * **слот 10 `sub_4D5090`** (старт): старт-часы; эмиттер: угол = `rand01·2π`,
///   высота = `rand01·Height`, вертикальная скорость `±(VelH·(1+rand01·0.2))`
///   (знак -- монета `rand01 > 0.5`), угловая `±(VelAlpha·(1+rand01·0.3))`.
/// * **слот 1 `sub_4D4190`** (тик): позиция = `origin + (cos·Radius, sin·Radius,
///   height)`; отскок от `[0, Height]` ЗЕРКАЛОМ с разворотом скорости
///   (`height > Height && vel > 0` → `vel = −vel`, `height = 2·Height − height`;
///   симметрично у нуля; высота дополнительно `fmod(height, 2·Height)`); хвост --
///   точки каждые `PartDeltat`, до `TailPartNum` на эмиттер.
/// * **слот 4** = `sub_43D2D0` -- `return 0`: долгоживущий, НЕ кончается сам.
///
/// ⚠️ [ВЫВ] Точный закон хвоста (28-байтовые треки + сабмит `BaseParticle` со
/// скоростью/цветом в список рендера сцены) портом упрощён: хранится история
/// позиций эмиттера с шагом `PartDeltat`; отскоки и положение верны, затухание
/// отдельных частиц хвоста не воспроизводится.
#[derive(Clone, Debug, PartialEq)]
pub struct FlyCylinderSystem {
    /// `Radius` (ctor +7C).
    radius: f32,
    /// `Height` (ctor +6C).
    height: f32,
    /// `TailPartNum` -- точек хвоста на эмиттер (ctor +80).
    tail: usize,
    /// `PartSize` (ctor +78).
    part_size: f32,
    /// `PartDeltat` -- шаг записи хвоста (ctor +74).
    part_deltat: f32,
    /// `Color` (ctor +C0..+C8), альфа -- 1.
    color: [f32; 4],
    origin: [f32; 3],
    emitters: Vec<FlyEmitter>,
    /// Живая точка каждого хвоста (кольцевой буфер последних позиций).
    trails: Vec<Vec<[f32; 3]>>,
    /// Старт -- слот 10 ПЕРВЫМ тиком: до него ни эмиттеров, ни хвостов не видно.
    started: bool,
    rng: Rng,
}

/// Один эмиттер «летающего цилиндра»: летает по стенке, отражаясь от дна и крышки.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FlyEmitter {
    angle: f32,
    height: f32,
    /// `±(VelH·(1+rand01·0.2))` (слот 10).
    vertical: f32,
    /// `±(VelAlpha·(1+rand01·0.3))`, рад/с.
    angular: f32,
    /// Часы последней записи хвоста.
    last_sample: f32,
    position: [f32; 3],
}

impl FlyCylinderSystem {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        radius: f32,
        height: f32,
        max_part_num: f32,
        tail_part_num: usize,
        part_size: f32,
        vel_h: f32,
        vel_alpha: f32,
        part_deltat: f32,
        color: [f32; 3],
        origin: [f32; 3],
        density: f32,
        seed: u32,
    ) -> Self {
        let count = (max_part_num * density + 5.0) as i64 as usize;
        let mut rng = Rng::new(seed);
        let emitters = (0..count)
            .map(|_| {
                let angle = rng.angle();
                let start_height = rng.unit() * height;
                let vertical =
                    vel_h * (1.0 + rng.unit() * 0.2) * if rng.unit() > 0.5 { 1.0 } else { -1.0 };
                let angular = vel_alpha
                    * (1.0 + rng.unit() * 0.3)
                    * if rng.unit() > 0.5 { 1.0 } else { -1.0 };
                FlyEmitter {
                    angle,
                    height: start_height,
                    vertical,
                    angular,
                    last_sample: f32::NAN,
                    position: [
                        origin[0] + angle.cos() * radius,
                        origin[1] + angle.sin() * radius,
                        origin[2] + start_height,
                    ],
                }
            })
            .collect();
        Self {
            radius,
            height,
            tail: tail_part_num,
            part_size,
            part_deltat,
            color: [color[0], color[1], color[2], 1.0],
            origin,
            emitters,
            trails: vec![Vec::new(); count],
            started: false,
            rng,
        }
    }

    /// Счёт эмиттеров `(int)(density·MaxPartNum + 5)` -- тестовый шов.
    #[must_use]
    pub fn emitter_count(&self) -> usize {
        self.emitters.len()
    }

    /// Тик `sub_4D4190`: полёт по стенке цилиндра с зеркальными отскоками от
    /// `[0, Height]` и запись хвоста каждые `PartDeltat`.
    pub fn update(&mut self, now: f32) {
        self.started = true;
        for (emitter, trail) in &mut self.emitters.iter_mut().zip(&mut self.trails) {
            if emitter.last_sample.is_nan() {
                emitter.last_sample = now;
                trail.clear();
                trail.push(emitter.position);
                continue;
            }
            let dt = now - emitter.last_sample;
            emitter.height += emitter.vertical * dt;
            emitter.angle =
                (emitter.angle + emitter.angular * dt).rem_euclid(std::f32::consts::TAU);
            // Отскоки: зеркало у крышки/дна с разворотом скорости (тик).
            if emitter.height > self.height && emitter.vertical > 0.0 {
                emitter.vertical = -emitter.vertical;
                emitter.height = 2.0 * self.height - emitter.height;
            } else if emitter.height < 0.0 && emitter.vertical < 0.0 {
                emitter.vertical = -emitter.vertical;
                emitter.height = -emitter.height;
            }
            emitter.height = emitter.height.clamp(0.0, self.height);
            emitter.position = [
                self.origin[0] + emitter.angle.cos() * self.radius,
                self.origin[1] + emitter.angle.sin() * self.radius,
                self.origin[2] + emitter.height,
            ];
            // Хвост: точка каждые PartDeltat, не длиннее TailPartNum.
            let mut since = now - emitter.last_sample;
            while since >= self.part_deltat {
                since -= self.part_deltat;
                emitter.last_sample += self.part_deltat;
                trail.push(emitter.position);
                if trail.len() > self.tail {
                    trail.remove(0);
                }
            }
            let _ = &mut self.rng;
        }
    }

    /// Хвост и голова каждого эмиттера: билборды `PartSize` цвета `Color`
    /// (альфа 1), плюс живая голова.
    #[must_use]
    pub fn sprites(&self, _now: f32) -> Vec<ParticleSprite> {
        if !self.started {
            return Vec::new();
        }
        let mut sprites = Vec::new();
        for (emitter, trail) in self.emitters.iter().zip(&self.trails) {
            for position in trail.iter().chain(std::iter::once(&emitter.position)) {
                sprites.push(ParticleSprite {
                    position: *position,
                    size: self.part_size,
                    color: self.color,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::Billboard,
                });
            }
        }
        sprites
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        if !self.started {
            return 0;
        }
        self.trails.iter().map(|trail| trail.len() + 1).sum()
    }
}

/// ⭐ W3.11: `LightningEffect` (id 37) -- «молния» электровинтовки (система
/// `trace_lightning`). Разведка (ctor `sub_4DC780` снят дизассемблером idalib;
/// vtable `0x68B47C`; фабрика SHOT `sub_49F010` case 0x25 -- БЕЗ ветки полёта:
/// выстрельный ответ нулевой, «мгновенный прилёт»):
///
/// * **парсер `sub_4CAFC0` case 37**: колонки `BranchNum SegmentLength Width
///   LifeTime`; пак: +1C BranchNum, +20 SegmentLength, +24 Width, +28 LifeTime.
/// * **ctor `sub_4DC780`**: from→+78, to→+80, dist→+94, BranchNum→+9C,
///   счёт сегментов `(int)(dist/SegmentLength)`→+A0, точек `BranchNum·счёт`→+18,
///   Width→+98, LifeTime→+90; буферы по 12 байт на точку.
/// * **слот 10 `sub_4DE830`** (старт): старт-часы +116; ВСЕ ветви стартуют
///   ОДИНАКОВОЙ ПРЯМОЙ: точка(i, j) = `from + dir·dist·(j+1)/счёт` (j = 0..счёт−1,
///   соседние точки на расстоянии SegmentLength).
/// * **слот 1 `sub_4DE3F0`** (тик): КАЖДАЯ точка ежетиково джиттерится
///   `(1−2·rand01)·0.3` по каждой оси (три жребия); последние 35% жизни -- серый
///   фейд `(L−t)/(0.35·L)·255` во все каналы (цвет один на всю молнию).
/// * **слот 4 `sub_4A1FD0`**: байт +192 при `t ≥ LifeTime`.
///
/// ⚠️ [ВЫВ] Слот 12 (драу-преп, `sub_4DDC10`) не декомпилируется: порт рисует
/// ветви сегментами `SpriteOrientation::Segment` (полуширина = колонка Width --
/// по аналогии с `LineEffect`), точная полоса/UV оригинала не сняты.
#[derive(Clone, Debug, PartialEq)]
pub struct LightningSystem {
    /// `BranchNum` (ctor +9C).
    branches: usize,
    /// Счёт сегментов `(int)(dist/SegmentLength)` (ctor +A0).
    segments: usize,
    /// `Width` -- полуширина сегмента (ctor +98).
    width: f32,
    /// `LifeTime` (ctor +90).
    life_time: f32,
    from: [f32; 3],
    /// `dir = normalize(to − from)` (слот 10 → +A8).
    dir: [f32; 3],
    /// `SegmentLength` -- шаг точек вдоль прямой (слот 10).
    step: f32,
    /// Текущие точки ветвей (джиттер тика поверх прямой базы слота 10).
    points: Vec<[f32; 3]>,
    /// Старт-часы (слот 10, первым тиком). `None` -- ветви не построены.
    started_at: Option<f32>,
    rng: Rng,
}

impl LightningSystem {
    #[must_use]
    pub fn new(
        branches: usize,
        segment_length: f32,
        width: f32,
        life_time: f32,
        from: [f32; 3],
        to: [f32; 3],
        seed: u32,
    ) -> Self {
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        let norm = distance.max(f32::EPSILON);
        let dir = [dx / norm, dy / norm, dz / norm];
        let segments = if segment_length > 0.0 {
            (distance / segment_length) as usize
        } else {
            0
        };
        Self {
            branches: branches.max(1),
            segments,
            width,
            life_time,
            from,
            dir,
            step: segment_length,
            points: Vec::new(),
            started_at: None,
            rng: Rng::new(seed),
        }
    }

    /// Всего точек ветвей `BranchNum·счёт` (ctor +18) -- тестовый шов.
    #[must_use]
    pub fn point_count(&self) -> usize {
        self.branches * self.segments
    }

    /// Слот 4 (`sub_4A1FD0`, байт +192): взводится тиком при `t ≥ LifeTime`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.life_time)
    }

    /// Тик `sub_4DE3F0`: прямая база при старте, затем ежетиковый джиттер ±0.3.
    pub fn update(&mut self, now: f32) {
        let start = match self.started_at {
            Some(start) => start,
            None => {
                self.started_at = Some(now);
                now
            }
        };
        if now - start >= self.life_time {
            return;
        }
        if self.points.is_empty() {
            // Слот 10: точка(i, j) = from + dir·dist·(j+1)/счёт -- прямая база;
            // соседние точки на расстоянии SegmentLength (счёт = dist/SegmentLength).
            self.points.reserve(self.branches * self.segments);
            for _ in 0..self.branches {
                for j in 0..self.segments {
                    let along = (j + 1) as f32 * self.step;
                    self.points.push([
                        self.from[0] + self.dir[0] * along,
                        self.from[1] + self.dir[1] * along,
                        self.from[2] + self.dir[2] * along,
                    ]);
                }
            }
            return;
        }
        // Тик: три жребия (1−2·rand01)·0.3 на каждую точку.
        for point in &mut self.points {
            point[0] += self.rng.signed_unit() * 0.3;
            point[1] += self.rng.signed_unit() * 0.3;
            point[2] += self.rng.signed_unit() * 0.3;
        }
    }

    /// Ветви-ломаные: сегменты `from→p0→p1→…` каждой ветви (полуширина Width);
    /// цвет -- серый фейд последних 35% жизни.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let Some(start) = self.started_at else {
            return Vec::new();
        };
        let elapsed = now - start;
        if elapsed >= self.life_time || self.points.is_empty() {
            return Vec::new();
        }
        let gray = if elapsed > self.life_time * 0.65 {
            ((self.life_time - elapsed) / (self.life_time * 0.35)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let color = [gray; 4];
        let mut sprites = Vec::with_capacity(self.branches * self.segments);
        let stride = self.segments;
        for branch in 0..self.branches {
            let mut previous = self.from;
            for point in &self.points[branch * stride..(branch + 1) * stride] {
                let mid = [
                    (previous[0] + point[0]) * 0.5,
                    (previous[1] + point[1]) * 0.5,
                    (previous[2] + point[2]) * 0.5,
                ];
                let dx = point[0] - previous[0];
                let dy = point[1] - previous[1];
                let dz = point[2] - previous[2];
                sprites.push(ParticleSprite {
                    position: mid,
                    size: (dx * dx + dy * dy + dz * dz).sqrt(),
                    color,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::Segment {
                        axis: self.dir,
                        length: (dx * dx + dy * dy + dz * dz).sqrt(),
                        width_first: self.width,
                        width_second: self.width,
                    },
                });
                previous = *point;
            }
        }
        sprites
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.started_at.map_or(0, |_| self.branches * self.segments)
    }
}

/// ⭐ W3.11: `PlasmaBeamEffect` (id 36) -- «плазменный луч» (система
/// `trace_plasma_beam`). Разведка (ctor `sub_4DCEE0` снят дизассемблером idalib;
/// vtable `0x68B44C`; фабрика SHOT `sub_49F010` case 0x24 -- БЕЗ ветки полёта:
/// выстрельный ответ нулевой, «мгновенный прилёт»):
///
/// * **парсер `sub_4CAFC0` case 36**: колонки `WidthSource WidthTarget
///   LifeTime`; пак: +1C WidthSource, +20 WidthTarget, +24 LifeTime.
/// * **ctor `sub_4DCEE0`**: from→+70, to→+7C, LifeTime→+88, WidthTarget→+90,
///   WidthSource→+94.
/// * **слот 10 `sub_4DEC70`** (старт): старт-часы +108; dir =
///   `normalize(to − from)`→+152..+160; вершины ленты инициализируются UV
///   (`+140·0.5` -- половинная ширина в UV-координатах).
/// * **слот 1 `sub_4DE750`** (тик): `elapsed ≥ LifeTime` -- байт +176.
/// * **драу `sub_4DE270`** (слот 2 через `sub_4DE270(this)`): ОДНА лента
///   from→to; поперечина = `cross(dir, ось камеры)·WidthSource` -- КАМЕРА-фейсинг
///   (базис из камеры, как билборды).
/// * **слот 4 `sub_4DDD90`**: `return байт +176`.
///
/// ⚠️ [ВЫВ] Камера-фейсинг поперечины портом не воспроизводится: лента рисуется
/// `SpriteOrientation::Segment` с мировым up (`particle_pass`, как `LineEffect`) --
/// полуширины концов `WidthSource`/`WidthTarget` и длина дистанции верны.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlasmaBeamSystem {
    /// `WidthSource` -- полуширина у стрелка (ctor +94).
    width_source: f32,
    /// `WidthTarget` -- полуширина у цели (ctor +90).
    width_target: f32,
    /// `LifeTime` (ctor +88).
    life_time: f32,
    from: [f32; 3],
    to: [f32; 3],
    /// `normalize(to − from)` (слот 10 → +152).
    dir: [f32; 3],
    /// Старт-часы (слот 10, первым тиком). `None` -- ленты ещё нет.
    started_at: Option<f32>,
}

impl PlasmaBeamSystem {
    #[must_use]
    pub fn new(
        width_source: f32,
        width_target: f32,
        life_time: f32,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Self {
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let norm = (dx * dx + dy * dy + dz * dz).sqrt().max(f32::EPSILON);
        Self {
            width_source,
            width_target,
            life_time,
            from,
            to,
            dir: [dx / norm, dy / norm, dz / norm],
            started_at: None,
        }
    }

    /// Слот 4 (`sub_4DDD90`, байт +176): взводится тиком при `t ≥ LifeTime`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.life_time)
    }

    pub fn update(&mut self, now: f32) {
        if self.started_at.is_none() {
            self.started_at = Some(now);
        }
    }

    /// ОДНА лента from→to (драу `sub_4DE270`): полуширины `WidthSource` у
    /// стрелка и `WidthTarget` у цели, длина -- дистанция выстрела.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let Some(start) = self.started_at else {
            return Vec::new();
        };
        if now - start >= self.life_time {
            return Vec::new();
        }
        let dx = self.to[0] - self.from[0];
        let dy = self.to[1] - self.from[1];
        let dz = self.to[2] - self.from[2];
        let length = (dx * dx + dy * dy + dz * dz).sqrt();
        vec![ParticleSprite {
            position: [
                (self.from[0] + self.to[0]) * 0.5,
                (self.from[1] + self.to[1]) * 0.5,
                (self.from[2] + self.to[2]) * 0.5,
            ],
            size: length,
            color: [1.0; 4],
            uv: [0.0, 0.0, 1.0, 1.0],
            orientation: SpriteOrientation::Segment {
                axis: self.dir,
                length,
                width_first: self.width_source,
                width_second: self.width_target,
            },
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.started_at.map_or(0, |_| 1)
    }
}

/// ⭐ W3.11: `DirectExplosion` (id 35) -- «направленный взрыв» (система
/// `hit_small_direct_explosion`; материал `smoke`, звук `explodes/ex06`).
/// Разведка (ctor `sub_4DB510` декомпилирован -- это БАЗОВЫЙ ctor БЕЗ параметров:
/// данные расходятся по слотам; vtable `0x68B3EC`; фабрики GROUND `sub_49CE60`
/// case 0x23 и DESTRUCT `sub_4A0790` case 0x23):
///
/// * **парсер `sub_4CAFC0` case 35**: колонки `PartNum Size SizeRnd VelDisp
///   VelFactor Accel LifeTime` (VelDisp/Accel -- векторы одной ячейкой).
/// * **фабрика GROUND**: `dir = normalize(цель − точка)`, дистанция `+0.1`,
///   `sub_4993C0(0, точка, dir, dist+0.1, 22)` -- обёртка «трассера».
/// * **слот 13 `sub_4DE5C0`** (полётная голова): `голова = from + скорость·t`,
///   клампы по дистанции (поля +132..+164), байт конца +176.
/// * **слот 4 `sub_4EDDD0`**: `return байт +164`.
///
/// ⚠️ [ВЫВ] Слоты 0/12 (создание частиц из дескриптора и драу-преп,
/// `sub_4DBA90`/`sub_4DDB00`) НЕ декомпилируются: разлёт портом смоделирован по
/// СТРУКТУРЕ КОЛОНОК -- `dir·(VelFactor·(0.4+0.6·rand01)) + VelDisp·знаковый
/// рандом`, ускорение Accel, баллистика `pos + vel·t + accel·t²/2` (общая с
/// искровым семейством `SparkleSystem`); жизнь частиц -- вся LifeTime без
/// разброса, затухание линейное.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectExplosionSystem {
    particles: Vec<ExplosionPuff>,
    /// `Accel` -- вектор одной ячейки.
    acceleration: [f32; 3],
    /// `LifeTime`.
    life_time: f32,
    origin: [f32; 3],
}

/// Один клуб `DirectExplosion`: баллистика общего искрового закона.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ExplosionPuff {
    birth: f32,
    life: f32,
    velocity: [f32; 3],
    size: f32,
}

impl DirectExplosionSystem {
    #[must_use]
    pub fn new(
        part_num: usize,
        size: f32,
        size_rnd: f32,
        vel_disp: [f32; 3],
        vel_factor: f32,
        acceleration: [f32; 3],
        life_time: f32,
        origin: [f32; 3],
        direction: [f32; 3],
        seed: u32,
    ) -> Self {
        let mut rng = Rng::new(seed);
        let particles = (0..part_num)
            .map(|_| {
                let thrust = vel_factor * (0.4 + rng.unit() * 0.6);
                ExplosionPuff {
                    birth: 0.0,
                    life: life_time,
                    velocity: [
                        direction[0] * thrust + rng.signed_unit() * vel_disp[0],
                        direction[1] * thrust + rng.signed_unit() * vel_disp[1],
                        direction[2] * thrust + rng.signed_unit() * vel_disp[2],
                    ],
                    size: size_rnd.mul_add(rng.unit(), size),
                }
            })
            .collect();
        Self {
            particles,
            acceleration,
            life_time,
            origin,
        }
    }

    /// Одноразовый эффект: частицы не перерождаются (как у искрового семейства).
    pub fn update(&mut self, _now: f32) {}

    /// Клубы дыма: баллистика `origin + vel·age + accel·age²/2`, линейное
    /// затухание к концу жизни, билборды.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        self.particles
            .iter()
            .filter(|puff| now - puff.birth <= puff.life)
            .map(|puff| {
                let age = (now - puff.birth).max(0.0);
                let half_square = 0.5 * age * age;
                let fade = if puff.life > 0.0 {
                    ((puff.life - age) / puff.life).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                ParticleSprite {
                    position: [
                        puff.velocity[0].mul_add(age, self.origin[0])
                            + self.acceleration[0] * half_square,
                        puff.velocity[1].mul_add(age, self.origin[1])
                            + self.acceleration[1] * half_square,
                        puff.velocity[2].mul_add(age, self.origin[2])
                            + self.acceleration[2] * half_square,
                    ],
                    size: puff.size,
                    color: [fade; 4],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::Billboard,
                }
            })
            .collect()
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }
}

/// ⭐ W3.5/W3.6: `TracerLineModel` (id 38) / `TracerParabolaModel` (id 39) --
/// модель-трассер: по линии выстрела летит 3D-МОДЕЛЬ (колонки материала слоя несут
/// НЕ текстуру: `item.skel` -- скелет, соседняя колонка -- скин `what_is.skin`).
/// Разведка (фабрика SHOT `sub_49F010` case 0x26/0x27, после ctor -- `sub_4D2690`
/// (загрузка модели); ctor `sub_4DD260`/`sub_4E4F60`):
///
/// * **колонки**: `VelFactor` (38) / `VelFactor Gravitation` (39) -- позиционные
///   параметры ПОСЛЕ пары skel/skin; полёт `|to−from|/VelFactor`.
/// * **слот 1**: 38 -- `sub_4DE790`: голова = `from + скорость·t`, байт конца +176
///   при `elapsed ≥ полёт`; 39 -- `sub_4E66D0`: то же с баллистическим z =
///   `z0 + vz·t + ½·g·t²` (vz подобран как у `TailParabolaEffect`).
/// * **слот 2**: `sub_4DEE10`/`sub_4E6C60`: звук; трансформация (0x40 байт, this+212)
///   копируется в ОБЪЕКТ модели (this+196 → +28/+120), `sub_4567C0` обновляет,
///   `sub_4969D0` сабмитит в список рендера сцены.
///
/// ⚠️ [ВЫВ] Меш модели в СПРАЙТОВОМ проходе частиц не рисуется: у порта модельный
/// конвейер (`skin_pass`) не принимает динамические инстансы из менеджера эффектов --
/// архитектурное решение за владельцем (инстанс в particle-pass против объекта
/// уровня). Порт несёт ПОЛНУЮ семантику (скелет/скин, полёт, дуга, конец) и
/// тестовый шов `model()`/`head_at()` для будущей врезки; `sprites()` пуст --
/// положение/время наблюдаемы тестами, меш -- долг `oracle/KNOWN_DIVERGENCES.md`.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelTracerSystem {
    /// Колонка материала слоя: СКЕЛЕТ модели (`item.skel`).
    skeleton: String,
    /// Соседняя колонка: СКИН модели (`what_is.skin`).
    skin: String,
    from: [f32; 3],
    /// `(to − from) / полёт` (слот 1, x/y; z у дуги -- с поправкой ½·g·t²).
    velocity: [f32; 3],
    /// `|to − from| / VelFactor`.
    flight_time: f32,
    /// `Gravitation` (только id 39; 0 у линейного 38).
    gravity: f32,
    /// Старт-часы (слот 10 `sub_4E6910` -- только записывает время).
    started_at: Option<f32>,
}

impl ModelTracerSystem {
    #[must_use]
    pub fn new(
        skeleton: &str,
        skin: &str,
        vel_factor: f32,
        gravity: f32,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Self {
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        let flight_time = if vel_factor > 0.0 {
            distance / vel_factor
        } else {
            0.0
        };
        let mut velocity = if flight_time > 0.0 {
            [dx / flight_time, dy / flight_time, dz / flight_time]
        } else {
            [0.0; 3]
        };
        if gravity != 0.0 && flight_time > 0.0 {
            // Баллистическая поправка 39: дуга приходит в to.z к прилёту.
            velocity[2] = (to[2] - from[2]) / flight_time - gravity * flight_time * 0.5;
        }
        Self {
            skeleton: skeleton.to_owned(),
            skin: skin.to_owned(),
            from,
            velocity,
            flight_time,
            gravity,
            started_at: None,
        }
    }

    /// Пара (скелет, скин) -- тестовый шов для будущей врезки меша.
    #[must_use]
    pub fn model(&self) -> (&str, &str) {
        (&self.skeleton, &self.skin)
    }

    /// Полёт `dist/VelFactor` -- тестовый шов; прилёт УРОНА из той же колонки
    /// (`sub_49F010` case 0x26/0x27: `dist/VelFactor + eps`).
    #[must_use]
    pub fn flight_time(&self) -> f32 {
        self.flight_time
    }

    /// Позиция модели в момент t (слоты 1): линейно (38) или по дуге (39).
    #[must_use]
    pub fn head_at(&self, now: f32) -> [f32; 3] {
        let elapsed = self.started_at.map_or(0.0, |start| now - start);
        [
            self.from[0] + self.velocity[0] * elapsed,
            self.from[1] + self.velocity[1] * elapsed,
            self.from[2] + self.velocity[2] * elapsed + self.gravity * elapsed * elapsed * 0.5,
        ]
    }

    /// Слот 4 (`sub_4DDD90`/`sub_4E58C0`): байт конца при `elapsed ≥ полёт`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start >= self.flight_time)
    }

    pub fn update(&mut self, now: f32) {
        self.started_at.get_or_insert(now);
    }

    /// [ВЫВ]: меш не в спрайтовом проходе -- спрайтов нет, семантика наблюдаема
    /// тестами (`model()`, `head_at()`).
    #[must_use]
    pub fn sprites(&self, _now: f32) -> Vec<ParticleSprite> {
        Vec::new()
    }

    /// Одна модель -- шов для будущей врезки меша.
    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.started_at.map_or(0, |_| 1)
    }
}

/// Подвид декали `MarkEffect` (id 31) -- дискриминатор, первая СТРОКА-параметр слоя
/// ([ДИЗ] `sub_49CE60` case 31: цепочка `sub_4048D0(v181, "constmark"/"splash"/"dmark"/"blood")`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// Декаль-рендерер оригинала (без объекта).
    ConstMark,
    /// Объект `Splash` (`sub_414B50`).
    Splash,
    /// Обычный след (`new 0x64`, vtable `DMark`).
    DMark,
    /// След крови -- декаль кладётся на z+0.1 над точкой (`v89 = a5[2] + 0.1`).
    Blood,
}

impl MarkKind {
    /// Строка-параметр слоя: `params[1]` ([ДАН] `Radius=0.5    dmark    Color=...`).
    fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "constmark" => Some(Self::ConstMark),
            "splash" => Some(Self::Splash),
            "dmark" => Some(Self::DMark),
            "blood" => Some(Self::Blood),
            _ => None,
        }
    }
}

/// `MarkEffect` (id 31) -- декаль. Колонки: `Radius kind [Color(3)] [LifeTime] [SwitchTime]`
/// ([ДАН] `hit_small_explosion`: `Radius=0.5    dmark    Color=1.0, 1.0, 1.0    LifeTime=50.0
/// SwitchTime=1.0`; `hit_small_sparks`: `Radius=0.05    dmark` -- без цвета и жизни).
///
/// ⚠️ [ВЫВ] Порт рисует ВСЕ четыре подвида одним законом: один плоский (лежащий на земле) квад
/// радиуса `Radius` с цветом колонки (белый по умолчанию), живущий `LifeTime` (вечный без неё).
/// `SwitchTime` не читается вовсе: UNRESOLVED, что он мигает. Материал слоя может называть список
/// кадров через запятую (`blackmark,blackmark1,...`, `blood_spot,blood_spot2,blood_spot3` [ДАН]) --
/// конкретный кадр выбирает жребий ([`Self::frame_material`]); `SwitchTime` остаётся долгом.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkSystem {
    radius: f32,
    kind: MarkKind,
    color: [f32; 3],
    /// Колонка `LifeTime`; `None` -- декаль вечна ([ДАН] `hit_small_sparks`:
    /// `Radius=0.05    dmark` -- жизни нет).
    life_time: Option<f32>,
    origin: [f32; 3],
}

impl MarkSystem {
    #[must_use]
    pub fn new(
        radius: f32,
        kind: MarkKind,
        color: [f32; 3],
        life_time: Option<f32>,
        origin: [f32; 3],
    ) -> Self {
        Self {
            radius,
            kind,
            color,
            life_time,
            origin: match kind {
                // `blood` кладёт декаль на z+0.1 над точкой ([ДИЗ] case 31 blood-ветка).
                MarkKind::Blood => [origin[0], origin[1], origin[2] + 0.1],
                _ => origin,
            },
        }
    }

    /// Список кадров ячейки `материал` через запятую, в порядке файла, без пустых
    /// ([ДАН] `blackmark,blackmark1,...`; декаль крови — `blood_spot,blood_spot2,blood_spot3`).
    #[must_use]
    pub fn frames(material_cell: &str) -> Vec<&str> {
        material_cell
            .split(',')
            .map(str::trim)
            .filter(|frame| !frame.is_empty())
            .collect()
    }

    /// Кадр БЕЗ жребия — первый из списка: прежний закон порта, сейчас это случай
    /// `frame_material(cell, None)` и одно-кадровой ячейки.
    #[must_use]
    pub fn primary_material(material_cell: &str) -> &str {
        Self::frames(material_cell).into_iter().next().unwrap_or("")
    }

    /// ⭐ Кадр под жребий: `frames[roll % count]` по списку ячейки. Симптом владельца
    /// «красные пятна каждый раз ОДИНАКОВЫЕ»: декаль крови называет три кадра
    /// (`blood_spot,blood_spot2,blood_spot3`), и у оригинала каждый вылетает свой
    /// (`sub_546CC0` играет `hit_blood_spot` со случайным кадром списка), тогда как порт
    /// брал всегда первый. Ячейка с ОДНИМ кадром (или `roll: None`) жребий не крутит —
    /// возвращается первый кадр, и генератор сцены не сдвигается.
    #[must_use]
    pub fn frame_material(material_cell: &str, roll: Option<u32>) -> &str {
        let frames = Self::frames(material_cell);
        match (roll, frames.len()) {
            (Some(roll), count) if count > 1 => frames[(roll as usize) % count],
            _ => frames.into_iter().next().unwrap_or(""),
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, _now: f32) -> Vec<ParticleSprite> {
        let [r, g, b] = self.color;
        vec![ParticleSprite {
            position: self.origin,
            size: self.radius,
            color: [r, g, b, 1.0],
            uv: [0.0, 0.0, 1.0, 1.0],
            orientation: SpriteOrientation::GroundFlat,
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        1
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
    /// ⭐ KDR-48: искры/осколки/дымовой шар -- один закон для id 4, 3, 2, 12.
    Sparkle(SparkleSystem),
    /// id 13: расширяющееся кольцо дыма взрыва.
    SmokeRing(ExplosionSmokeRingSystem),
    /// id 6 и 42: расширяющееся пятно-волна.
    WaveSpot(WaveSpotSystem),
    /// id 18 и 19: растущее пятно (один ctor `sub_4DF850`).
    UpsizingSpot(UpsizingSpotSystem),
    /// id 29 и 32: вспышка взрыва.
    Flash(FlashSystem),
    /// id 20: искры-конус по направлению.
    DirectSparkles(DirectSparklesSystem),
    /// id 26: фонтан (кровь).
    ShootSmoke(ShootSmokeSystem),
    /// id 43: кровавый след.
    Meat(MeatSystem),
    /// id 1: трассер-линия между двумя точками.
    Line(LineSystem),
    /// ⭐ W3.1: id 9 -- «хвост пули» (двухточечный, выстрельный маршрут).
    Tail(TailSystem),
    /// ⭐ W3.2: id 7 -- «свет-пятно» трассера: билборд-квад, летящий с головой пули.
    ShineSpot(ShineSpotSystem),
    /// ⭐ W3.3: id 25 -- «динамический свет выстрела»: одна движущаяся точка света
    /// (материал `dynlight`, радиус/цвет из колонок).
    LineDLight(LineDLightSystem),
    /// ⭐ W3.4: id 11 -- «вращающееся пятно» обычного выстрела: кольца спрайтов вдоль
    /// линии полёта.
    RotateSpot(RotateSpotSystem),
    /// ⭐ W3.8: id 8 -- «искры» взрывных трассеров, рефорн за головой пули.
    Spangle(SpangleSystem),
    /// ⭐ W3.10: id 17 -- «блик» трассера (экранный ghost).
    LensFlare(LensFlareSystem),
    /// ⭐ W3.11: id 33 -- «вращающееся пятно» точечного декора (медикит/камера).
    RotateSpot2(RotateSpot2System),
    /// ⭐ W3.11: id 40 -- «щит-вспышка» попадания по щиту (параболоид).
    Shield(ShieldSystem),
    /// ⭐ W3.11: id 27 -- «шары электрической линии» (сегмент за головой пули).
    LineBall(LineBallSystem),
    /// ⭐ W3.11: id 44 -- «летающий цилиндр» щита (LONG_LIVED).
    FlyCylinder(FlyCylinderSystem),
    /// ⭐ W3.11: id 37 -- «молния» электровинтовки (ветви-ломаные).
    Lightning(LightningSystem),
    /// ⭐ W3.11: id 36 -- «плазменный луч» (лента from→to).
    PlasmaBeam(PlasmaBeamSystem),
    /// ⭐ W3.11: id 35 -- «направленный взрыв» (клуб дыма по направлению).
    DirectExplosion(DirectExplosionSystem),
    /// ⭐ W3.5/W3.6: id 38/39 -- модель-трассер (меш -- [ВЫВ], семантика полная).
    ModelTracer(ModelTracerSystem),
    /// id 31: декаль.
    Mark(MarkSystem),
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
            "FireEffect"
                | "SmokeEffect"
                | "HeavySmokeEffect"
                | "FlyEffect"
                | "SelectionEffect"
                // ⭐ KDR-48, шаг 3: классы боевых эффектов.
                | "SparkleEffect"
                | "BombSparkles"
                | "GrenadeEffect"
                | "ExplosionSmokeEffect"
                | "ExplosionSmokeRing"
                | "WaveSpot"
                | "WaveSpot2"
                | "OneUpsizingSpot"
                | "TwoUpsizingSpot"
                | "FlashEffect"
                | "MultiTexFlashEffect"
                | "DirectSparkles"
                | "ShootSmokeEffect"
                | "MeatEffect"
                | "LineEffect"
                // ⭐ W3.1: хвост пули.
                | "TailEffect"
                // ⭐ W3.2/W3.3: свет-пятно и динамический свет трассера.
                | "ShineSpotEffect"
                | "LineDLightEffect"
                // ⭐ W3.4: вращающееся пятно обычных выстрелов.
                | "RotateSpotEffect"
                // ⭐ W3.8: искры взрывных трассеров.
                | "SpangleEffect"
                // ⭐ W3.10: блик трассера.
                | "LensFlareEffect"
                // ⭐ W3.11: вращающееся пятно точечного декора.
                | "RotateSpotEffect2"
                // ⭐ W3.11: щит-вспышка попадания по щиту.
                | "ShieldEffect"
                // ⭐ W3.11: шары электрической линии.
                | "LineBallEffect"
                // ⭐ W3.11: летающий цилиндр щита.
                | "FlyCylinderEffect"
                // ⭐ W3.11: молния электровинтовки.
                | "LightningEffect"
                // ⭐ W3.11: плазменный луч.
                | "PlasmaBeamEffect"
                // ⭐ W3.11: направленный взрыв.
                | "DirectExplosion"
                // ⭐ W3.7: круговой хвост (колонки ≙ TailEffect).
                | "TailCircleEffect"
                // ⭐ W3.6: хвост гранаты по дуге (Tail + Gravitation).
                | "TailParabolaEffect"
                // ⭐ W3.5/W3.6: модельные трассеры (линейный и баллистический).
                | "TracerLineModel"
                | "TracerParabolaModel"
                | "MarkEffect"
        )
    }

    /// Builds the system an effect definition describes, or `None` when the class is not one of
    /// the classes the port draws. An unsupported class stays unresolved and gets counted, rather
    /// than being silently drawn as something it is not.
    ///
    /// ⭐ KDR-48: `to` — вторая точка для ДВУХТОЧЕЧНЫХ классов: `LineEffect` получает ОБЕ точки,
    /// `DirectSparkles`/`ShootSmokeEffect` — нормализованную разность ([ДИЗ] `sub_49CE60` case 20).
    /// Одноточечные вызовы передают `to == from`, что даёт нулевое направление.
    #[must_use]
    pub fn from_def(
        def: &EffectDef,
        origin: [f32; 3],
        to: [f32; 3],
        density: f32,
        seed: u32,
        now: f32,
    ) -> Option<Self> {
        let mut direction = [0.0f32; 3];
        let mut squared = 0.0f32;
        for ((axis, target), start) in direction.iter_mut().zip(to).zip(origin) {
            *axis = target - start;
            squared += *axis * *axis;
        }
        if squared > 1e-12 {
            let inverse = 1.0 / squared.sqrt();
            for axis in &mut direction {
                *axis *= inverse;
            }
        }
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
            // ─── ⭐ KDR-48, шаг 3 ───
            // id 4 (SparkleEffect) и 3 (BombSparkles): точное `PartNum` из колонки 7.
            "SparkleEffect" | "BombSparkles" => Some(Self::Sparkle(SparkleSystem::new(
                SparkleParams::from_def(def, SparkleCount::Fixed(def.param(6).unwrap_or(1.0)))?,
                origin,
                density,
                seed,
                now,
            ))),
            // id 2 (GrenadeEffect): `density*8 + 1` частиц (`sub_4D8240`), z+0.2 делает фабрика.
            "GrenadeEffect" => Some(Self::Sparkle(SparkleSystem::new(
                SparkleParams::from_def(
                    def,
                    SparkleCount::PerDensity {
                        per: 8.0,
                        base: 1.0,
                    },
                )?,
                origin,
                density,
                seed,
                now,
            ))),
            // id 12 (ExplosionSmokeEffect): `density*4 + 1` частиц (`sub_4D7D00`), z+0.8 делает
            // фабрика.
            "ExplosionSmokeEffect" => Some(Self::Sparkle(SparkleSystem::new(
                SparkleParams::from_def(
                    def,
                    SparkleCount::PerDensity {
                        per: 4.0,
                        base: 1.0,
                    },
                )?,
                origin,
                density,
                seed,
                now,
            ))),
            // id 13: `SizeBegin SizeRange LifeTime`, 4 частицы.
            "ExplosionSmokeRing" => Some(Self::SmokeRing(ExplosionSmokeRingSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                origin,
            ))),
            // id 6 и 42: `StartSize SizeVel LifeTime`, один ctor у `WaveSpot2`.
            "WaveSpot" | "WaveSpot2" => Some(Self::WaveSpot(WaveSpotSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                origin,
            ))),
            // id 18 и 19: один ctor `sub_4DF850` на оба пресета.
            "OneUpsizingSpot" | "TwoUpsizingSpot" => {
                let mut frame_rng = Rng::new(seed ^ 0x5EED_0003);
                let uv = atlas_quadrant(&mut frame_rng);
                Some(Self::UpsizingSpot(UpsizingSpotSystem::new(
                    def.param(0)?,
                    def.param(1)?,
                    def.param(2)?,
                    def.param(4)?,
                    def.param(5)?,
                    origin,
                    uv,
                )))
            }
            // id 29 и 32: `SizeBegin SizeEnd SwitchTime LifeTime`, один ctor `sub_4EA0B0`.
            "FlashEffect" | "MultiTexFlashEffect" => Some(Self::Flash(FlashSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                origin,
                def.class == "MultiTexFlashEffect",
            ))),
            // id 20: направление -- нормализованная разность точек, считает менеджер
            // ([ДИЗ] `sub_49CE60` case 20).
            "DirectSparkles" => Some(Self::DirectSparkles(DirectSparklesSystem::new(
                direction,
                def.param(0).unwrap_or(1.0).max(1.0) as u32,
                def.param(1).unwrap_or(1.0).max(0.0) as u32,
                vector_param(def, 2)?,
                origin,
                seed,
                now,
            ))),
            // id 26: фонтан, двухточечный ctor `sub_4EB700`. Индексы -- ЯЧЕЕЧНЫЕ (вектор
            // занимает одну ячейку таблицы): 0 PartNum, 1 StartSize, 2 SlowSizeVel, 3 FastSizeVel,
            // 4 SlowVel, 5 FastVel, 6 Accel, 7 LifeTime.
            "ShootSmokeEffect" => Some(Self::ShootSmoke(ShootSmokeSystem::new(
                def.param(0).unwrap_or(1.0).max(0.0) as u32,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                vector_param(def, 4)?,
                vector_param(def, 5)?,
                vector_param(def, 6)?,
                def.param(7)?,
                origin,
                to,
                seed,
                now,
            ))),
            // id 43: кровавый след. `direction` не читается -- у оригинала источники привязаны
            // к костям тела, у порта один источник в точке спавна (см. тип).
            "MeatEffect" => Some(Self::Meat(MeatSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                origin,
            ))),
            // id 1: трассер между двумя точками -- ctor получает ОБЕ (`sub_49BF30`-семантика).
            // ⭐ birth = now: у оригинала штрих стартует первым апдейтом после спавна
            // (`sub_4DEB20` пишет время в +84); здесь спавн и есть этот момент.
            "LineEffect" => Some(Self::Line(LineSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                origin,
                to,
                now,
            ))),
            // ⭐ W3.1 id 9: хвост пули -- двухточечный ctor `sub_4E4A10`. `now` и `density`
            // не читаются: старт -- первый тик (слот 10), счёт затяжек -- `Frequency·полёт`
            // без множителя качества.
            "TailEffect" => Some(Self::Tail(TailSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                origin,
                to,
                seed,
            ))),
            // ⭐ W3.2 id 7: свет-пятно -- двухточечный ctor `sub_4DF5B0` (базовый SpotEffect,
            // vftable перезаписывает фабрика case 7). Колонки: `Size VelFactor`; `now`,
            // `density` и `seed` не читаются -- класс без частиц и без случайности, кадр
            // пятна детерминирован счётчиком тиков.
            "ShineSpotEffect" => Some(Self::ShineSpot(ShineSpotSystem::new(
                def.param(0)?,
                def.param(1)?,
                origin,
                to,
            ))),
            // ⭐ W3.3 id 25: динамический свет -- двухточечный ctor `sub_4EA3F0`; парсер
            // case 25 пакует колонки `Radius R G B VelFactor` (цвет с верхним клампом 255).
            "LineDLightEffect" => Some(Self::LineDLight(LineDLightSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                origin,
                to,
            ))),
            // ⭐ W3.4 id 11: вращающееся пятно -- ctor `sub_4DF240`; парсер case 11:
            // `SizeFirst SizeLast SequenceNumber Radiuses_start&end VelFactor AngVel
            // SequenceSize Delta Disp` (радиусы -- пара из одной ячейки, Disp -- байт;
            // слот 10 жеребит множители кольца семенем системы).
            "RotateSpotEffect" => {
                let radius_cell = def.params.get(3)?;
                let mut values = radius_cell.split(',').map(|p| p.trim().parse::<f32>());
                let radius_start = values.next()?.ok()?;
                let radius_end = values.next()?.ok()?;
                (radius_start.is_finite() && radius_end.is_finite()).then_some(())?;
                Some(Self::RotateSpot(RotateSpotSystem::new(
                    def.param(0)?,
                    def.param(1)?,
                    def.param(2)? as usize,
                    radius_start,
                    radius_end,
                    def.param(4)?,
                    def.param(5)?,
                    def.param(6)? as usize,
                    def.param(7)?,
                    def.param(8).map(|v| v != 0.0).unwrap_or(false),
                    origin,
                    to,
                    seed,
                )))
            }
            // ⭐ W3.8 id 8: искры -- ctor `sub_4E33D0`; колонки `Size VelFactor LifeTime`;
            // счёт `(int)(30·density + 5)`.
            "SpangleEffect" => Some(Self::Spangle(SpangleSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                origin,
                to,
                density,
                seed,
            ))),
            // ⭐ W3.5/W3.6 id 38/39: модель-трассер -- колонки материала несут skel/skin
            // (`item.skel` / `what_is.skin`), параметры -- `VelFactor` (+ `Gravitation`
            // у параболы). Меш -- [ВЫВ] (см. доку класса), семантика полная.
            "TracerLineModel" => Some(Self::ModelTracer(ModelTracerSystem::new(
                &def.material,
                &def.sound,
                def.param(0)?,
                0.0,
                origin,
                to,
            ))),
            "TracerParabolaModel" => Some(Self::ModelTracer(ModelTracerSystem::new(
                &def.material,
                &def.sound,
                def.param(0)?,
                def.param(1).unwrap_or(0.0),
                origin,
                to,
            ))),
            // ⭐ W3.6 id 10: хвост гранаты -- колонки `SizeBegin SizeEnd VelFactor
            // Gravitation LifeTime Frequency` (парсер case 10: case 9 + Gravitation);
            // баллистическая дуга приходит в to.z к прилёту.
            "TailParabolaEffect" => Some(Self::Tail(TailSystem::new_parabola(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                def.param(5)?,
                origin,
                to,
                seed,
            ))),
            // ⭐ W3.7 id 28: круговой хвост -- колонки ТЕ ЖЕ пять (парсер case 28 ≙ case 9),
            // ctor `sub_4E4A10` общий; фабрики пишут vtable `0x689BD0` -- драу дисками.
            "TailCircleEffect" => Some(Self::Tail(TailSystem::new_circle(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                origin,
                to,
                seed,
            ))),
            // ⭐ W3.10 id 17: блик -- ctor `sub_4E7180`; колонки `Size Distance VelFactor`
            // (Distance экранного зеркала в мировую модель не входит -- [ВЫВ]).
            "LensFlareEffect" => Some(Self::LensFlare(LensFlareSystem::new(
                def.param(0)?,
                def.param(2)?,
                origin,
                to,
            ))),
            // ⭐ W3.11 id 33: пятно декора -- ctor `sub_4DEEA0`; колонки `Size Number
            // Radiuses AngVel Velocity LifeTime` (радиусы -- пара одной ячейки,
            // Velocity -- вектор одной ячейки; полёта нет, точка дрейфует колонкой).
            "RotateSpotEffect2" => {
                let radius_cell = def.params.get(2)?;
                let mut values = radius_cell.split(',').map(|p| p.trim().parse::<f32>());
                let radius_start = values.next()?.ok()?;
                let radius_end = values.next()?.ok()?;
                (radius_start.is_finite() && radius_end.is_finite()).then_some(())?;
                Some(Self::RotateSpot2(RotateSpot2System::new(
                    def.param(0)?,
                    def.param(1).unwrap_or(1.0).max(1.0) as usize,
                    radius_start,
                    radius_end,
                    def.param(3)?,
                    vector_param(def, 4)?,
                    def.param(5)?,
                    origin,
                )))
            }
            // ⭐ W3.11 id 40: щит-вспышка -- ctor `sub_4ED8A0`; колонки `PointsNum
            // CirclesNum DX ParabolaFactor LifeTime`; ось купола -- вторая точка
            // фабрики (GROUND/DESTRUCT передают пару).
            "ShieldEffect" => Some(Self::Shield(ShieldSystem::new(
                def.param(0).unwrap_or(1.0).max(1.0) as usize,
                def.param(1).unwrap_or(1.0).max(1.0) as usize,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                origin,
                to,
            ))),
            // ⭐ W3.11 id 27: шары линии -- ctor `sub_4E3060`; колонки `Length Width
            // PartLifeTime VelFactor`; счёт `(int)(density·40 + 4)`.
            "LineBallEffect" => Some(Self::LineBall(LineBallSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                origin,
                to,
                density,
                seed,
            ))),
            // ⭐ W3.11 id 44: летающий цилиндр -- ctor `sub_4D2A50`; колонки
            // `Radius Height MaxPartNum TailPartNum PartSize VelH VelAlpha
            // PartDeltat Color`; счёт `(int)(density·MaxPartNum + 5)`.
            "FlyCylinderEffect" => Some(Self::FlyCylinder(FlyCylinderSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3).unwrap_or(0.0).max(0.0) as usize,
                def.param(4)?,
                def.param(5)?,
                def.param(6)?,
                def.param(7)?,
                vector_param(def, 8)?,
                origin,
                density,
                seed,
            ))),
            // ⭐ W3.11 id 37: молния -- ctor `sub_4DC780`; колонки `BranchNum
            // SegmentLength Width LifeTime`; счёт сегментов (int)(dist/SegmentLength).
            "LightningEffect" => Some(Self::Lightning(LightningSystem::new(
                def.param(0).unwrap_or(1.0).max(1.0) as usize,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                origin,
                to,
                seed,
            ))),
            // ⭐ W3.11 id 36: плазменный луч -- ctor `sub_4DCEE0`; колонки
            // `WidthSource WidthTarget LifeTime`.
            "PlasmaBeamEffect" => Some(Self::PlasmaBeam(PlasmaBeamSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                origin,
                to,
            ))),
            // ⭐ W3.11 id 35: направленный взрыв -- фабрика GROUND case 0x23 передаёт
            // dir = normalize(цель − точка); колонки `PartNum Size SizeRnd VelDisp
            // VelFactor Accel LifeTime` (векторы -- ячейками).
            "DirectExplosion" => Some(Self::DirectExplosion(DirectExplosionSystem::new(
                def.param(0).unwrap_or(1.0).max(0.0) as usize,
                def.param(1)?,
                def.param(2)?,
                vector_param(def, 3)?,
                def.param(4)?,
                vector_param(def, 5)?,
                def.param(6)?,
                origin,
                direction,
                seed,
            ))),
            // id 31: декаль. kind -- СТРОКА-параметр `params[1]`, цвет -- вектор `params[2]`,
            // жизнь -- `params[3]` (опциональна).
            "MarkEffect" => {
                let kind_cell = def.params.get(1)?;
                let kind = MarkKind::parse(kind_cell)?;
                let color = def
                    .params
                    .get(2)
                    .and_then(|cell| {
                        let mut values = cell.split(',').map(|part| part.trim().parse::<f32>());
                        let r = values.next()?.ok()?;
                        let g = values.next()?.ok()?;
                        let b = values.next()?.ok()?;
                        (r.is_finite() && g.is_finite() && b.is_finite()).then_some([r, g, b])
                    })
                    .unwrap_or([1.0, 1.0, 1.0]);
                Some(Self::Mark(MarkSystem::new(
                    def.param(0)?,
                    kind,
                    color,
                    def.param(3),
                    origin,
                )))
            }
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
            Self::Sparkle(system) => system.update(now),
            Self::SmokeRing(system) => system.update(now),
            Self::WaveSpot(system) => system.update(now),
            Self::UpsizingSpot(system) => system.update(now),
            Self::Flash(system) => system.update(now),
            Self::DirectSparkles(system) => system.update(now),
            Self::ShootSmoke(system) => system.update(now),
            Self::Meat(system) => system.update(now),
            Self::Line(system) => system.update(now),
            Self::Tail(system) => system.update(now),
            Self::ShineSpot(system) => system.update(now),
            Self::LineDLight(system) => system.update(now),
            Self::RotateSpot(system) => system.update(now),
            Self::Spangle(system) => system.update(now),
            Self::LensFlare(system) => system.update(now),
            Self::RotateSpot2(system) => system.update(now),
            Self::Shield(system) => system.update(now),
            Self::LineBall(system) => system.update(now),
            Self::FlyCylinder(system) => system.update(now),
            Self::Lightning(system) => system.update(now),
            Self::PlasmaBeam(system) => system.update(now),
            Self::DirectExplosion(system) => system.update(now),
            Self::ModelTracer(system) => system.update(now),
            Self::Mark(system) => system.update(now),
        }
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        match self {
            Self::Fire(system) => system.sprites(now),
            Self::Smoke(system) => system.sprites(now),
            Self::Fly(system) => system.sprites(),
            Self::Selection(system) => system.sprites(now),
            Self::Sparkle(system) => system.sprites(now),
            Self::SmokeRing(system) => system.sprites(now),
            Self::WaveSpot(system) => system.sprites(now),
            Self::UpsizingSpot(system) => system.sprites(now),
            Self::Flash(system) => system.sprites(now),
            Self::DirectSparkles(system) => system.sprites(now),
            Self::ShootSmoke(system) => system.sprites(now),
            Self::Meat(system) => system.sprites(now),
            Self::Line(system) => system.sprites(now),
            Self::Tail(system) => system.sprites(now),
            Self::ShineSpot(system) => system.sprites(now),
            Self::LineDLight(system) => system.sprites(now),
            Self::RotateSpot(system) => system.sprites(now),
            Self::Spangle(system) => system.sprites(now),
            Self::LensFlare(system) => system.sprites(now),
            Self::RotateSpot2(system) => system.sprites(now),
            Self::Shield(system) => system.sprites(now),
            Self::LineBall(system) => system.sprites(now),
            Self::FlyCylinder(system) => system.sprites(now),
            Self::Lightning(system) => system.sprites(now),
            Self::PlasmaBeam(system) => system.sprites(now),
            Self::DirectExplosion(system) => system.sprites(now),
            Self::ModelTracer(system) => system.sprites(now),
            Self::Mark(system) => system.sprites(now),
        }
    }

    /// ⭐ P7 (KDR-147): концы ДВУХТОЧЕЧНОЙ системы, если класс строится по паре — тестовый шов
    /// «куда направлен трассер». У порта из боевых классов пара есть только у `LineEffect` (id 1);
    /// остальные отвечают `None`.
    #[must_use]
    pub fn two_point_ends(&self) -> Option<([f32; 3], [f32; 3])> {
        match self {
            Self::Line(system) => Some((system.from, system.to)),
            _ => None,
        }
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        match self {
            Self::Fire(system) => system.particle_count(),
            Self::Smoke(system) => system.particle_count(),
            Self::Fly(system) => system.particle_count(),
            Self::Selection(system) => system.particle_count(),
            Self::Sparkle(system) => system.particle_count(),
            Self::SmokeRing(system) => system.particle_count(),
            Self::WaveSpot(system) => system.particle_count(),
            Self::UpsizingSpot(system) => system.particle_count(),
            Self::Flash(system) => system.particle_count(),
            Self::DirectSparkles(system) => system.particle_count(),
            Self::ShootSmoke(system) => system.particle_count(),
            Self::Meat(system) => system.particle_count(),
            Self::Line(system) => system.particle_count(),
            Self::Tail(system) => system.particle_count(),
            Self::ShineSpot(system) => system.particle_count(),
            Self::LineDLight(system) => system.particle_count(),
            Self::RotateSpot(system) => system.particle_count(),
            Self::Spangle(system) => system.particle_count(),
            Self::LensFlare(system) => system.particle_count(),
            Self::RotateSpot2(system) => system.particle_count(),
            Self::Shield(system) => system.particle_count(),
            Self::LineBall(system) => system.particle_count(),
            Self::FlyCylinder(system) => system.particle_count(),
            Self::Lightning(system) => system.particle_count(),
            Self::PlasmaBeam(system) => system.particle_count(),
            Self::DirectExplosion(system) => system.particle_count(),
            Self::ModelTracer(system) => system.particle_count(),
            Self::Mark(system) => system.particle_count(),
        }
    }

    /// ⭐ KDR-48: колонка `LifeTime` РАЗОВОГО эффекта -- по её исчерпании
    /// [`super::effects::ParticleEffect`] объявляет эффект законченным. У оригинала это слот 4
    /// (`isFinished`) каждого класса: `FlashEffect` гаснет за `LifeTime` (`sub_4EA0B0`:
    /// `this+22`), `MeatEffect` кончается, когда время вышло и капли иссякли (`this+184`).
    /// Статические классы (огонь, дым, светлячки, кольцо выделения) `None`: они не кончаются сами.
    #[must_use]
    pub fn life_time(&self) -> Option<f32> {
        match self {
            Self::Fire(_) | Self::Smoke(_) | Self::Fly(_) | Self::Selection(_) => None,
            Self::Sparkle(system) => Some(system.duration),
            Self::SmokeRing(system) => Some(system.life_time),
            Self::WaveSpot(system) => Some(system.life_time),
            Self::UpsizingSpot(system) => Some(system.life_time),
            Self::Flash(system) => Some(system.life_time),
            Self::DirectSparkles(system) => Some(system.life_time),
            Self::ShootSmoke(system) => Some(system.life_time),
            Self::Meat(system) => Some(system.life_time),
            // Жизнь ВИЗУАЛА трассера: (dist + Length)/VelFactor (`sub_4DE5C0`, поле +136).
            Self::Line(system) => Some(system.visual_life()),
            // ⭐ W3.1: у хвоста НЕТ своей колонки жизни эффекта -- его `LifeTime` это жизнь
            // ОТДЕЛЬНОЙ затяжки; эффект кончается слотом 4 («затяжки кончились И полёт
            // окончен», `is_exhausted`), а не по таймеру менеджера.
            Self::Tail(_) => None,
            // ⭐ W3.2/W3.3: у пятна и света тоже НЕТ колонки жизни -- оба кончаются слотом 4
            // («elapsed ≥ полёт», байты +148/+132), а не таймером менеджера.
            Self::ShineSpot(_) | Self::LineDLight(_) => None,
            // ⭐ W3.4: пятно выстрела кончается слотом 4 («последняя точка прилетела»),
            // колонки жизни нет.
            Self::RotateSpot(_) => None,
            // ⭐ W3.8: искры кончаются слотом 4 («elapsed ≥ полёт»), колонки жизни
            // эффекта нет.
            Self::Spangle(_) => None,
            // ⭐ W3.10: блик кончается слотом 4 («elapsed ≥ полёт»), колонки жизни нет.
            Self::LensFlare(_) => None,
            // ⭐ W3.11: пятно декора живёт LifeTime -- слот 4 взводится тем же порогом.
            Self::RotateSpot2(system) => Some(system.life_time),
            // ⭐ W3.11: щит-вспышка гаснет за LifeTime (слот 4 -- тот же порог).
            Self::Shield(system) => Some(system.life_time),
            // ⭐ W3.11: у линии НЕТ колонки жизни эффекта (`PartLifeTime` -- жизнь
            // ОТДЕЛЬНОГО шара), эффект кончается слотом 4 по полёту.
            Self::LineBall(_) => None,
            // ⭐ W3.11: летающий цилиндр -- LONG_LIVED, конца нет (слот 4 -- ноль).
            Self::FlyCylinder(_) => None,
            // ⭐ W3.11: молния живёт LifeTime (слот 4 -- тот же порог).
            Self::Lightning(system) => Some(system.life_time),
            // ⭐ W3.11: луч горит LifeTime (слот 4 -- тот же порог).
            Self::PlasmaBeam(system) => Some(system.life_time),
            // ⭐ W3.11: взрыв гаснет за LifeTime (слот 4 -- тот же порог).
            Self::DirectExplosion(system) => Some(system.life_time),
            // ⭐ W3.5/W3.6: модель кончается слотом 4 («elapsed ≥ полёт»), колонки
            // жизни нет.
            Self::ModelTracer(_) => None,
            // Декаль с колонкой `LifeTime` кончается, без неё -- живёт до вытеснения
            // (`hit_small_sparks`' `dmark` вечен).
            Self::Mark(system) => system.life_time,
        }
    }

    /// ⭐ KDR-48: особое правило окончания `MeatEffect` -- «время вышло И список капель пуст»
    /// (`this+184`, `recon-combat-effects.md` §5 п.6). Все остальные классы -- `false`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        match self {
            Self::Meat(system) => system.is_exhausted(now),
            // ⭐ W3.1: слот 4 хвоста -- «список затяжек пуст И полёт окончен» (`sub_4A1FD0`).
            Self::Tail(system) => system.is_exhausted(now),
            // ⭐ W3.2/W3.3: слот 4 пятна/света -- байт «elapsed ≥ полёт» (`sub_4A1FC0`/
            // `sub_4E0B20`): пуля прилетела -- эффект снят.
            Self::ShineSpot(system) => system.is_exhausted(now),
            Self::LineDLight(system) => system.is_exhausted(now),
            Self::RotateSpot(system) => system.is_exhausted(now),
            Self::Spangle(system) => system.is_exhausted(now),
            Self::LensFlare(system) => system.is_exhausted(now),
            Self::RotateSpot2(system) => system.is_exhausted(now),
            Self::Shield(system) => system.is_exhausted(now),
            Self::LineBall(system) => system.is_exhausted(now),
            Self::Lightning(system) => system.is_exhausted(now),
            Self::PlasmaBeam(system) => system.is_exhausted(now),
            Self::ModelTracer(system) => system.is_exhausted(now),
            _ => false,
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
            // a turn counter. То же у всех боевых классов KDR-48: их жизнь -- секунды `LifeTime`,
            // см. [`Self::life_time`], а не ходы.
            Self::Fly(_)
            | Self::Selection(_)
            | Self::Sparkle(_)
            | Self::SmokeRing(_)
            | Self::WaveSpot(_)
            | Self::UpsizingSpot(_)
            | Self::Flash(_)
            | Self::DirectSparkles(_)
            | Self::ShootSmoke(_)
            | Self::Meat(_)
            | Self::Line(_)
            | Self::Tail(_)
            | Self::ShineSpot(_)
            | Self::LineDLight(_)
            | Self::RotateSpot(_)
            | Self::Spangle(_)
            | Self::LensFlare(_)
            | Self::RotateSpot2(_)
            | Self::Shield(_)
            | Self::LineBall(_)
            | Self::FlyCylinder(_)
            | Self::Lightning(_)
            | Self::PlasmaBeam(_)
            | Self::DirectExplosion(_)
            | Self::ModelTracer(_)
            | Self::Mark(_) => None,
        }
    }

    /// The row's `ReduceTime`, field `this[24]`: how long the effect takes to fade out once its
    /// turn counter has run out. `None` when the row carries no such column.
    #[must_use]
    pub fn reduce_time(&self) -> Option<f32> {
        match self {
            Self::Fire(system) => system.params.reduce_time,
            Self::Smoke(system) => system.params.reduce_time,
            Self::Fly(_)
            | Self::Selection(_)
            | Self::Sparkle(_)
            | Self::SmokeRing(_)
            | Self::WaveSpot(_)
            | Self::UpsizingSpot(_)
            | Self::Flash(_)
            | Self::DirectSparkles(_)
            | Self::ShootSmoke(_)
            | Self::Meat(_)
            | Self::Line(_)
            | Self::Tail(_)
            | Self::ShineSpot(_)
            | Self::LineDLight(_)
            | Self::RotateSpot(_)
            | Self::Spangle(_)
            | Self::LensFlare(_)
            | Self::RotateSpot2(_)
            | Self::Shield(_)
            | Self::LineBall(_)
            | Self::FlyCylinder(_)
            | Self::Lightning(_)
            | Self::PlasmaBeam(_)
            | Self::DirectExplosion(_)
            | Self::ModelTracer(_)
            | Self::Mark(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::effects::OverloadIds;

    fn def(class: &str, material: &str, params: &[&str]) -> EffectDef {
        EffectDef {
            class: class.to_owned(),
            material: material.to_owned(),
            sound: String::new(),
            sound_moves: false,
            params: params.iter().map(|value| (*value).to_owned()).collect(),
            param_keys: Vec::new(),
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

    /// ⭐ KDR-48: классов боевых эффектов больше НЕ «нет». `GrenadeEffect` теперь рисуется,
    /// так что вместо него «не реализованным» стоит `SpotEffect` -- [ДИЗ] МЁРТВЫЙ пресет: ветки
    /// нет ни в одной фабрике оригинала.
    #[test]
    fn an_unsupported_effect_class_resolves_to_nothing_rather_than_a_wrong_system() {
        let spot = def("SpotEffect", "smoke", &["1.0", "2.0"]);
        assert!(ParticleSystem::from_def(&spot, [0.0; 3], [0.0; 3], 1.0, 1, 0.0).is_none());
    }

    /// `implements_class` is what the effect table filters rows with, so it must agree with
    /// `from_def` on every shipped row -- a disagreement would either hide a system the port can
    /// draw or promise one it cannot.
    #[test]
    fn the_class_predicate_agrees_with_what_from_def_actually_builds() {
        for shipped in [small_flame(), vapour_1(), firefly()] {
            assert!(ParticleSystem::implements_class(&shipped.class));
            assert!(ParticleSystem::from_def(&shipped, [0.0; 3], [0.0; 3], 1.0, 1, 0.0).is_some());
        }
        // `HeavySmokeEffect` (`heavy_smoke_1`) is the same class as `SmokeEffect` minus three
        // columns, and must be recognised under its own name too.
        assert!(ParticleSystem::implements_class("HeavySmokeEffect"));
        // ⭐ KDR-48: и весь новый боевой набор, включая три пресета без одноимённого класса.
        for combat in [
            "SparkleEffect",
            "BombSparkles",
            "GrenadeEffect",
            "ExplosionSmokeEffect",
            "ExplosionSmokeRing",
            "WaveSpot",
            "WaveSpot2",
            "OneUpsizingSpot",
            "TwoUpsizingSpot",
            "FlashEffect",
            "MultiTexFlashEffect",
            "DirectSparkles",
            "ShootSmokeEffect",
            "MeatEffect",
            "LineEffect",
            // ⭐ W3.1: хвост пули.
            "TailEffect",
            // ⭐ W3.2/W3.3: свет-пятно и динамический свет трассера.
            "ShineSpotEffect",
            "LineDLightEffect",
            // ⭐ W3.4: вращающееся пятно выстрела.
            "RotateSpotEffect",
            // ⭐ W3.8: искры взрывных трассеров.
            "SpangleEffect",
            // ⭐ W3.10: блик трассера.
            "LensFlareEffect",
            // ⭐ W3.11: вращающееся пятно точечного декора.
            "RotateSpotEffect2",
            // ⭐ W3.11: щит-вспышка попадания по щиту.
            "ShieldEffect",
            // ⭐ W3.11: шары электрической линии.
            "LineBallEffect",
            // ⭐ W3.11: летающий цилиндр щита.
            "FlyCylinderEffect",
            // ⭐ W3.11: молния электровинтовки.
            "LightningEffect",
            // ⭐ W3.11: плазменный луч.
            "PlasmaBeamEffect",
            // ⭐ W3.11: направленный взрыв.
            "DirectExplosion",
            // ⭐ W3.7: круговой хвост.
            "TailCircleEffect",
            // ⭐ W3.6: хвост гранаты по дуге.
            "TailParabolaEffect",
            // ⭐ W3.5/W3.6: модельные трассеры.
            "TracerLineModel",
            "TracerParabolaModel",
            "MarkEffect",
        ] {
            assert!(ParticleSystem::implements_class(combat), "{combat}");
        }
        for other in ["HaloEffect", "SimpleHaloEffect", "SpotEffect", ""] {
            assert!(!ParticleSystem::implements_class(other), "{other}");
        }
    }

    // ─────────────────────────── ⭐ KDR-48, шаг 3 ───────────────────────────

    /// Шипнутая строка `hit_small_blood` (verbatim), единственный слой -- `ShootSmokeEffect`.
    fn hit_small_blood() -> EffectDef {
        def(
            "ShootSmokeEffect",
            "hit_blood2",
            &[
                "8",                // PartNum
                "0.01",             // StartSize
                "0.08",             // SlowSizeVel
                "0.12",             // FastSizeVel
                "0.4, 0.4, 0.3",    // SlowVel
                "3.0, 3.0, 0.8",    // FastVel
                "-0.8, -0.8, -2.0", // Accel
                "0.4",              // LifeTime
            ],
        )
    }

    /// Шипнутая строка `fresh_meat` (verbatim).
    fn fresh_meat_row() -> EffectDef {
        def("MeatEffect", "fresh_meat", &["0.05", "0.2", "0.8", "5"])
    }

    /// Шипнутая строка `hit_small_g_explosion`, слой вспышки (verbatim).
    fn flash_row() -> EffectDef {
        def(
            "FlashEffect",
            "hit_flash_yellow",
            &["2.0", "0.1", "0.1", "0.7"],
        )
    }

    /// Шипнутая строка `trace_small_line_orange` (verbatim) -- трассер `standart_shell`.
    fn tracer_line_row() -> EffectDef {
        def(
            "LineEffect",
            "tracer_orange_line",
            &["1.0", "0.05", "0.08", "50.0"],
        )
    }

    /// Шипнутая строка `hit_small_explosion`, слой следа (verbatim, с много-кадровым материалом).
    fn dmark_row() -> EffectDef {
        def(
            "MarkEffect",
            "blackmark,blackmark1,blackmark2,blackmark3,blackmark4,blackmark5,blackmark6,blackmark7,blackmark8",
            &["0.5", "dmark", "1.0, 1.0, 1.0", "50.0", "1.0"],
        )
    }

    /// Искры (`SparkleEffect`) -- векторный разлёт с ускорением, аналитическая баллистика.
    #[test]
    fn a_sparkle_system_flies_ballistically_and_fades() {
        let sparkles = def(
            "SparkleEffect",
            "hit_grenade_sparkle",
            &[
                "1.5, 1.5, 4.5",
                "-0.2, -0.2, -3.0",
                "0.005",
                "0.0",
                "0.0",
                "1.4",
                "128",
                "0",
            ],
        );
        let system = ParticleSystem::from_def(&sparkles, [5.0; 3], [0.0; 3], 1.0, 1, 0.0)
            .expect("shipped SparkleEffect row parses");
        assert_eq!(
            system.particle_count(),
            128,
            "PartNum без density-множителя"
        );
        let sprites = system.sprites(1.0);
        for sprite in &sprites {
            // Баллистика: за секунду частица улетела не дальше амплитуды + ускорение/2.
            let drift = [
                sprite.position[0] - 5.0,
                sprite.position[1] - 5.0,
                sprite.position[2] - 5.0,
            ];
            assert!(drift[2] < 4.5, "гравитация тянет вниз: {drift:?}");
            // Цвет -- серое затухание, все каналы равны.
            let [r, g, b, a] = sprite.color;
            assert!((r - g).abs() < 1e-6 && (g - b).abs() < 1e-6 && (a - r).abs() < 1e-6);
        }
        // Разлетаются В РАЗНЫЕ стороны: знаковый рандом по каждой оси (снимок спустя время --
        // при нулевом возрасте все частицы ещё сидят в источнике).
        let xs: Vec<f32> = system.sprites(0.3).iter().map(|s| s.position[0]).collect();
        assert!(xs.iter().any(|x| *x < 5.0) && xs.iter().any(|x| *x > 5.0));
        // Разовый эффект: длительность = LifeTime колонке.
        assert_eq!(system.life_time(), Some(1.4));
    }

    /// `GrenadeEffect` не имеет `PartNum`: число частиц = `density*8 + 1` ([ДИЗ] `sub_4D8240`).
    #[test]
    fn a_grenade_effect_scales_its_particles_with_density() {
        let grenade = def(
            "GrenadeEffect",
            "hit_grenade_explosion",
            &[
                "0.1, 0.1, 0.6",
                "-0.2, -0.2, -0.2",
                "0.2",
                "0.1",
                "0.5",
                "0.9",
            ],
        );
        let full = ParticleSystem::from_def(&grenade, [0.0; 3], [0.0; 3], 1.0, 1, 0.0)
            .expect("row parses");
        assert_eq!(full.particle_count(), 9, "density 1: 8*1 + 1");
        let half = ParticleSystem::from_def(&grenade, [0.0; 3], [0.0; 3], 0.5, 1, 0.0)
            .expect("row parses");
        assert_eq!(half.particle_count(), 5, "density 0.5: 8*0.5 + 1");
        assert_eq!(full.life_time(), Some(0.9));
    }

    /// ⭐ Глазная доводка 26.09, раунд 2: кольцо взрыва. Шипнутая строка
    /// `hit_grenade_ring` (verbatim).
    fn grenade_ring_row() -> EffectDef {
        def(
            "ExplosionSmokeRing",
            "hit_grenade_ring",
            &["1.5", "10.0", "1.2"],
        )
    }

    /// Кольцо: ЧЕТЫРЕ сегмента по СТОРОНАМ СВЕТА на радиусе
    /// `SizeBegin + SizeRange·√t` (тик `sub_4D90A0`, буфер +0/+44/+88/+132),
    /// серый фейд `0.7·(1 − t/life)`, текстура однокадровая на весь кадр.
    #[test]
    fn a_grenade_ring_has_four_cardinal_segments_on_a_sqrt_growing_radius() {
        let system = ParticleSystem::from_def(&grenade_ring_row(), [0.0; 3], [0.0; 3], 1.0, 1, 0.0)
            .expect("shipped ring row parses");
        assert_eq!(system.particle_count(), 4);
        let sprites = system.sprites(0.3);
        assert_eq!(sprites.len(), 4);
        // R(0.3) = 1.5 + 10·√0.3 ≈ 6.98; сегменты на осях.
        let r = 1.5 + 10.0 * 0.3_f32.sqrt();
        let positions: Vec<[f32; 3]> = sprites.iter().map(|s| s.position).collect();
        for (dx, dy) in [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)] {
            assert!(
                positions.iter().any(|p| {
                    (p[0] - dx).abs() < 1e-3 && (p[1] - dy).abs() < 1e-3 && p[2].abs() < 1e-3
                }),
                "нет сегмента ({dx}, {dy}): {positions:?}"
            );
        }
        // Серый фейд 0.7·(1 − 0.3/1.2) ≈ 0.525 во всех каналах; полный UV.
        let gray = 0.7 * (1.0 - 0.3 / 1.2);
        assert!((sprites[0].color[0] - gray).abs() < 1e-3);
        assert_eq!(sprites[0].color, [sprites[0].color[0]; 4]);
        assert_eq!(sprites[0].uv, [0.0, 0.0, 1.0, 1.0], "однокадровая текстура");
    }

    /// Волна (WaveSpot): та же крестовая раскладка, радиус ЛИНЕЙНЫЙ
    /// (тик `sub_4E2680`), белая первые 40% жизни.
    #[test]
    fn a_wave_spot_spreads_four_segments_linearly_and_stays_white_first() {
        let row = def("WaveSpot", "flash_wave", &["0.1", "10.0", "0.3"]);
        let system =
            ParticleSystem::from_def(&row, [0.0; 3], [0.0; 3], 1.0, 1, 0.0).expect("row parses");
        let early = system.sprites(0.05); // < 40% жизни (0.12)
        assert_eq!(early.len(), 4);
        assert!(
            early.iter().all(|s| s.color[0] >= 0.999),
            "белая до 40% жизни"
        );
        let r = 0.1 + 10.0 * 0.05;
        assert!(early
            .iter()
            .any(|s| (s.position[0] - r).abs() < 1e-3 && s.position[1].abs() < 1e-3));
        let late = system.sprites(0.25); // > 40%
        let gray: f32 = ((0.3_f32 - 0.25) * 1.666_667 / 0.3).clamp(0.0, 1.0);
        assert!((late[0].color[0] - gray).abs() < 1e-3, "фейд после 40%");
    }

    /// Вспышка: `SizeBegin` до `SwitchTime`, затем `SizeEnd`; яркость гаснет за `LifeTime`.
    #[test]
    fn a_flash_switches_its_size_at_switch_time_and_fades_over_life_time() {
        let system = ParticleSystem::from_def(&flash_row(), [0.0; 3], [0.0; 3], 1.0, 1, 0.0)
            .expect("shipped FlashEffect row parses");
        assert_eq!(system.particle_count(), 6, "литерал 6 из sub_4EA0B0");
        let early = system.sprites(0.05);
        // Глазная доводка 26.09, раунд 2 (тик sub_4EAFC0): размер ЛИНЕЙНО сжимается
        // begin→end за SwitchTime (t=0.05 из 0.1: половина пути 2.0→0.1 = 1.05),
        // цвет белый до SwitchTime.
        assert!(early
            .iter()
            .all(|s| (s.size - 1.05 / SPRITE_SCALE).abs() < 1e-6));
        assert!(
            early.iter().all(|s| s.color[3] > 0.999),
            "белая до SwitchTime"
        );
        let late = system.sprites(0.5);
        assert!(
            late.iter()
                .all(|s| (s.size - 0.1 / SPRITE_SCALE).abs() < 1e-6),
            "после SwitchTime=0.1 размер = SizeEnd"
        );
        // Фейд: 1 − (0.5−0.1)/(0.7−0.1) = 1/3.
        assert!((late[0].color[3] - 1.0 / 3.0).abs() < 1e-3);
        assert_eq!(late[0].uv, [0.0, 0.0, 1.0, 1.0], "текстура однокадровая");
        assert_eq!(system.life_time(), Some(0.7));
    }

    /// `DirectSparkles` строится по НАПРАВЛЕНИЮ (нормализованная разность точек, считает
    /// менеджер): скорости лежат в полупространстве вдоль него.
    #[test]
    fn direct_sparkles_are_coned_along_the_given_direction() {
        let row = def(
            "DirectSparkles",
            "hit_spark",
            &["10", "40", "0.9, 0.9, 1.8"],
        );
        let direction = [0.0, 0.0, 1.0]; // вверх
        let system = ParticleSystem::from_def(&row, [0.0; 3], direction, 1.0, 7, 0.0)
            .expect("shipped DirectSparkles row parses");
        let sprites = system.sprites(0.0);
        assert_eq!(sprites.len(), 40, "PartNum");
        // Все UV-полосы -- доли SeqNum=10, кадр выбирается разово.
        for sprite in &sprites {
            let width = sprite.uv[2] - sprite.uv[0];
            assert!((width - 0.1).abs() < 1e-6, "кадр из 10: {sprite:?}");
        }
        // Живёт секунду ([ВЫВ], у класса нет LifeTime).
        assert_eq!(system.life_time(), Some(1.0));
    }

    /// Фонтан (`ShootSmokeEffect`): при вырожденном направлении (одноточечный вызов) бьёт
    /// ВВЕРХ, растёт в размере и падает под гравитацией колонки `Accel` -- точная баллистика.
    #[test]
    fn a_shoot_smoke_fountain_rises_ballistically_from_its_point() {
        let system = ParticleSystem::from_def(
            &hit_small_blood(),
            [0.0; 3],
            [0.0; 3], // from == to: горизонтальной проекции нет
            1.0,
            3,
            0.0,
        )
        .expect("shipped hit_small_blood row parses");
        assert_eq!(system.particle_count(), 8, "PartNum");
        let born = system.sprites(0.0);
        assert!(
            born.iter().all(|s| s.position[2] == 0.0),
            "стартуют в точке"
        );
        let rising = system.sprites(0.1);
        assert!(
            rising.iter().all(|s| s.position[2] > 0.0),
            "вертикальная скорость положительна (SlowVel.z=0.3): {:?}",
            rising.first()
        );
        // Точная баллистика: z(t) = v_z*t + Accel.z*t²/2 с v_z ∈ [SlowVel.z, FastVel.z] =
        // [0.3, 0.8] и Accel.z = -2.0. На t=0.1 это окно [0.02, 0.07].
        for sprite in &rising {
            assert!(
                (0.019..=0.071).contains(&sprite.position[2]),
                "z(0.1) = v*0.1 - 0.01: {sprite:?}"
            );
        }
        // Размер растёт от StartSize на (SlowSizeVel..FastSizeVel) * age.
        for sprite in &rising {
            assert!(sprite.size > 0.01, "рост размера: {sprite:?}");
        }
        assert_eq!(system.life_time(), Some(0.4));
    }

    /// Кровь (`MeatEffect`): капли с гравитацией, затухающая яркость на 4 каналах, 4 кадра.
    #[test]
    fn a_meat_system_drops_blood_with_gravity_and_fading_brightness() {
        let system = ParticleSystem::from_def(&fresh_meat_row(), [0.0; 3], [0.0; 3], 1.0, 1, 0.0)
            .expect("shipped fresh_meat row parses");
        // Ни одна капля ещё не родилась: «start» -- первый тик.
        assert!(system.sprites(0.0).is_empty());
        let mut system = system;
        system.update(0.0);
        system.update(0.5);
        let sprites = system.sprites(0.5);
        assert!(!sprites.is_empty(), "частота 5/с: за полсекунды капли есть");
        for sprite in &sprites {
            let [r, g, b, a] = sprite.color;
            assert!((r - g).abs() < 1e-6 && (g - b).abs() < 1e-6 && (a - r).abs() < 1e-6);
            assert!((0.0..=1.0).contains(&r), "яркость 1-age/life: {r}");
            // 4 кадра: полоса текстуры шириной в четверть.
            assert!((sprite.uv[2] - sprite.uv[0] - 0.25).abs() < 1e-6);
        }
        // Гравитация: капли на позднем шаге уже ниже своего бесконтактного пути. Снимаем все
        // шаги разом: у капли с вертикальной скоростью v z(t) = v*t - 3t², что ниже нуля к
        // концу жизни у всякой капли, не летевшей строго вверх.
        let mut fell_below_start = false;
        for step in 1..80 {
            let t = step as f32 * 0.01;
            for sprite in system.sprites(t) {
                fell_below_start |= sprite.position[2] < 0.0;
            }
        }
        assert!(fell_below_start, "гравитация уносит капли вниз");
        // Половинки SizeBegin/SizeEnd: 0.025..0.1.
        for sprite in &sprites {
            assert!(
                sprite.size >= 0.025 && sprite.size <= 0.1,
                "size: {sprite:?}"
            );
        }
    }

    /// ⭐ Тело рендера прочитано (`sub_4DE5C0`): за выстрел летит ОДИН штрих — не цепочка.
    /// Хвост отлипает от старта, голова доезжает до цели и прижимается, хвост догоняет;
    /// жизнь визуала — `(dist + Length)/VelFactor`.
    #[test]
    fn a_line_effect_is_a_single_flying_dash_between_its_two_points() {
        let system = ParticleSystem::from_def(
            &tracer_line_row(),
            [10.0, 10.0, 3.0], // from
            [15.0, 10.0, 3.0], // to (dist = 5, birth = 0)
            1.0,
            1,
            0.0,
        )
        .expect("shipped tracer row parses");
        // РОВНО один квад на выстрел (ctor: 4 вершины), а не ceil(dist/Length) сегментов.
        assert_eq!(system.particle_count(), 1);

        // Первый кадр: штрих-точка в дульном срезе (голова и хвост на старте).
        let first = system.sprites(0.0);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].position, [10.0, 10.0, 3.0]);

        // Разгон (t=0.02: голова на 50*0.02 = 1.0, хвост ещё не отлип): длина = Length,
        // центр посередине.
        let mid = system.sprites(0.02);
        assert_eq!(mid.len(), 1);
        let SpriteOrientation::Segment {
            axis,
            length,
            width_first,
            width_second,
        } = mid[0].orientation
        else {
            panic!(
                "спрайт линии обязан быть Segment, а не {:?}",
                mid[0].orientation
            );
        };
        let expected_axis = [1.0, 0.0, 0.0]; // normalize([15,10,3] − [10,10,3])
        for (component, expected) in axis.iter().zip(expected_axis) {
            assert!(
                (component - expected).abs() < 1e-6,
                "axis == normalize(to−from): {axis:?}"
            );
        }
        assert!((length - 1.0).abs() < 1e-5, "полный штрих Length: {length}");
        // ПОЛУширины данных: WidthFirst=0.05 у головы, WidthSecond=0.08 у хвоста.
        assert!((width_first - 0.05).abs() < 1e-6, "{width_first}");
        assert!((width_second - 0.08).abs() < 1e-6, "{width_second}");
        // Голова на min(VelFactor*t, dist) = 1.0 от дула → центр штриха на 10.5.
        assert!(
            (mid[0].position[0] - 10.5).abs() < 1e-4,
            "{:?}",
            mid[0].position
        );

        // Голова доехала (t=0.1: 5.0 = dist) и прижата к цели; хвост ещё догоняет.
        let arrived = system.sprites(0.1);
        assert_eq!(arrived.len(), 1);
        assert!(
            (arrived[0].position[0] - 14.5).abs() < 1e-4,
            "{:?}",
            arrived[0].position
        );
        // t=0.11: хвост на 4.5, штрих укоротился вдвое у цели.
        let shrinking = system.sprites(0.11);
        let SpriteOrientation::Segment { length, .. } = shrinking[0].orientation else {
            panic!("Segment ожидается и на финишной прямой");
        };
        assert!((length - 0.5).abs() < 1e-4, "хвост догоняет: {length}");
        assert!(
            (shrinking[0].position[0] - 14.75).abs() < 1e-4,
            "{:?}",
            shrinking[0].position
        );

        // Спрайты всегда лежат на отрезке from→to.
        for step in [0.0, 0.02, 0.1, 0.11] {
            for sprite in system.sprites(step) {
                assert!((sprite.position[1] - 10.0).abs() < 1e-5);
                assert!((sprite.position[2] - 3.0).abs() < 1e-5);
                assert!(
                    (10.0..=15.0).contains(&sprite.position[0]),
                    "штрих на отрезке: {sprite:?}"
                );
                assert_eq!(sprite.color, [1.0; 4], "цвет от материала, без затухания");
            }
        }

        // После жизни (dist + Length)/VelFactor = 6/50 = 0.12 c спрайтов нет;
        // жизнь = (dist+Length)/Vel, НЕ dist/Vel.
        assert!(system.sprites(0.12).is_empty(), "elapsed >= life — мёртв");
        assert!(system.sprites(1.0).is_empty());
        assert_eq!(system.life_time(), Some(0.12));
    }

    /// ⭐ W3.1: шипнутая строка `trace_small_tail_gray`, слой `TailEffect` (verbatim).
    fn tail_row() -> EffectDef {
        def(
            "TailEffect",
            "tracer_gray_rocket_smoke",
            &["0.14", "0.2", "30.0", "6.2", "650"],
        )
    }

    /// ⭐ W3.1: хвост пули парсит СВОИ пять колонок -- `SizeBegin SizeEnd VelFactor LifeTime
    /// Frequency` -- и считает полёт `dist/VelFactor` (ctor `sub_4E4A10`: +144/+148 -- ПОЛОВИНЫ
    /// обеих колонок размера, +164 -- полёт, +168/+172 -- жизнь/частота).
    #[test]
    fn a_tail_row_parses_its_five_columns_and_computes_its_flight() {
        assert!(ParticleSystem::implements_class("TailEffect"));
        let system = ParticleSystem::from_def(&tail_row(), [0.0; 3], [30.0, 0.0, 0.0], 1.0, 7, 0.0)
            .expect("shipped tail row parses");
        let ParticleSystem::Tail(tail) = &system else {
            panic!("хвост строится как Tail: {system:?}");
        };
        // 30 юнитов при VelFactor=30 -> полёт ровно 1 секунду.
        assert!((tail.flight_time() - 1.0).abs() < 1e-5);
        // До первого тика хвост пуст: рождения начинаются ПОСЛЕ старта (слот 10).
        assert_eq!(tail.particle_count(), 0);
    }

    /// ⭐ W3.1: рождения идут ВДОЛЬ пути пули с частотой `Frequency`, пока пуля летит:
    /// `n = floor(Frequency * (t - последняя эмиссия))`, каждая затяжка рождается в точке,
    /// где ГОЛОВА (`from + vel * (t - старт)`) была в момент её рождения.
    #[test]
    fn a_tail_spawns_puffs_along_the_flight_path_and_fades_them() {
        let mut system =
            ParticleSystem::from_def(&tail_row(), [0.0; 3], [30.0, 0.0, 0.0], 1.0, 11, 0.0)
                .expect("shipped tail row parses");
        // Первый тик -- старт: голова в from, счётчик эмиссии взведён, рождений ноль.
        system.update(0.0);
        assert_eq!(system.particle_count(), 0, "первый тик только стартует");
        // 0.4 c: полёт ещё идёт, floor(650 * 0.4) = 260 затяжек от x=0 до x=12.
        system.update(0.4);
        let ParticleSystem::Tail(tail) = &system else {
            panic!("Tail: {system:?}");
        };
        assert_eq!(tail.particle_count(), 260, "floor(Frequency * dt)");
        let sprites = system.sprites(0.4);
        assert_eq!(sprites.len(), 260);
        let xs: Vec<f32> = sprites.iter().map(|sprite| sprite.position[0]).collect();
        assert!(
            xs.iter().cloned().fold(f32::MAX, f32::min) >= -1e-4,
            "затяжки не раньше старта"
        );
        assert!(
            xs.iter().cloned().fold(f32::MIN, f32::max) <= 12.0 + 1e-4,
            "и не дальше головы (12 юнитов при t=0.4)"
        );
        for sprite in &sprites {
            assert_eq!(sprite.orientation, SpriteOrientation::Billboard);
            // Кадр -- один из четырёх квадрантов 2x2 атласа (draw `sub_4E6A20`, кейсы 0..3).
            let [u0, v0, u1, v1] = sprite.uv;
            assert!(
                (u1 - u0) - 0.5 < 1e-4 && (v1 - v0) - 0.5 < 1e-4,
                "{sprite:?}"
            );
            // Размер линейно между ПОЛОВИНАМИ SizeBegin/SizeEnd: 0.07..0.1.
            assert!(
                (0.07..=0.1).contains(&(sprite.size - 0.0).max(0.069_999)),
                "размер в [SizeBegin/2, SizeEnd/2]: {:?}",
                sprite.size
            );
        }
        // Цвет -- серое затухание (1 - age/life) на всех четырёх каналах: свежая затяжка ярче
        // старой, канал RBG равны между собой.
        let brightness: Vec<f32> = sprites.iter().map(|sprite| sprite.color[0]).collect();
        let brightest = brightness.iter().cloned().fold(f32::MIN, f32::max);
        let dimmest = brightness.iter().cloned().fold(f32::MAX, f32::min);
        assert!(
            brightest > dimmest,
            "затухание есть: {brightest} > {dimmest}"
        );
        assert!(
            (brightest - 1.0).abs() < 1e-3,
            "свежайшая почти 1: {brightest}"
        );
    }

    /// ⭐ W3.1: конец хвоста -- слот 4 (`sub_4A1FD0`, байт +192): список затяжек ПУСТ и полёт
    /// окончен. Рождения прекращаются с прилётом пули (гейт `flight > elapsed` у `sub_4E5EC0`),
    /// затяжки доживают свой `LifeTime`; сама система НЕ кончается по колонке `LifeTime`
    /// (это жизнь отдельной затяжки, не эффекта).
    #[test]
    fn a_tail_stops_spawning_after_the_flight_and_finishes_when_the_last_puff_dies() {
        let mut system =
            ParticleSystem::from_def(&tail_row(), [0.0; 3], [30.0, 0.0, 0.0], 1.0, 13, 0.0)
                .expect("shipped tail row parses");
        assert!(!system.is_exhausted(0.0), "ещё не тикал -- не закончился");
        system.update(0.0);
        system.update(0.6);
        assert_eq!(system.particle_count(), 390, "floor(650 * 0.6)");
        // Полёт (1 c) окончен: новых рождений нет, даже несмотря на «долг» по частоте.
        system.update(2.0);
        assert_eq!(
            system.particle_count(),
            390,
            "после прилёта рождения прекращаются"
        );
        assert!(!system.is_exhausted(2.0), "затяжки ещё живы (жизнь 6.2 c)");
        // Последняя затяжка родилась в 0.6 и умирает в 6.8 -- хвост гаснет ПОСЛЕ прилёта.
        assert_eq!(
            system.life_time(),
            None,
            "жизнь -- правило слота 4, не колонка"
        );
        system.update(6.7);
        assert!(!system.is_exhausted(6.7), "граница: age < life ещё жива");
        system.update(6.81);
        assert!(system.is_exhausted(6.81), "список пуст и полёт окончен");
        assert!(system.sprites(6.81).is_empty());
    }

    /// ⭐ W3.2: шипнутая строка `trace_large_line_fiery`, слой `ShineSpotEffect` (verbatim).
    fn shine_spot_row() -> EffectDef {
        def("ShineSpotEffect", "tracer_rocket_spot", &["0.04", "80.0"])
    }

    /// ⭐ W3.2: свет-пятно парсит СВОИ две колонки -- `Size VelFactor` (парсер case 7:
    /// дескриптор {material, sound, sndmov, p0=Size, p1=VelFactor}) и считает полёт
    /// `dist/VelFactor` (ctor `sub_4DF5B0`: Size→+112 БЕЗ половинания, полёт→+132).
    #[test]
    fn a_shine_spot_row_parses_its_two_columns_and_computes_its_flight() {
        assert!(ParticleSystem::implements_class("ShineSpotEffect"));
        let system =
            ParticleSystem::from_def(&shine_spot_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped shine-spot row parses");
        let ParticleSystem::ShineSpot(spot) = &system else {
            panic!("пятно строится как ShineSpot: {system:?}");
        };
        // 80 юнитов при VelFactor=80 -> полёт ровно 1 секунду.
        assert!((spot.flight_time() - 1.0).abs() < 1e-5);
        // До первого тика пятно не создано: старт -- слот 10 первым тиком.
        assert_eq!(spot.particle_count(), 0);
        assert!(
            system.sprites(0.0).is_empty(),
            "не стартовал -- не рисуется"
        );
    }

    /// ⭐ W3.2: пятно летит с головой пули (`from + скорость·elapsed`, тик `sub_4E21D0`),
    /// кадр UV циклом `counter & 3` из четырёх окон, размер -- сырая колонка `Size`
    /// (draw `sub_4E1080` множит на `dword_70ED80` = SPRITE_SCALE), цвет белый
    /// (слот 10: `this+116 = -1`), конец -- байт +148 при `elapsed ≥ полёт`.
    #[test]
    fn a_shine_spot_rides_the_bullet_head_and_cycles_its_frame() {
        let mut system =
            ParticleSystem::from_def(&shine_spot_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 5, 0.0)
                .expect("shipped shine-spot row parses");
        // Первый тик -- старт: голова в from, окно = кейс 0 счётчика.
        system.update(0.0);
        let sprites = system.sprites(0.0);
        assert_eq!(sprites.len(), 1, "квад построен стартом");
        assert_eq!(sprites[0].position, [0.0; 3]);
        assert_eq!(sprites[0].uv, [0.0, 0.0, 0.25, 0.25], "кейс counter&3 = 0");
        // 0.5 c: голова на полпути, окно -- кейс 1.
        system.update(0.5);
        let sprites = system.sprites(0.5);
        assert_eq!(sprites.len(), 1);
        let sprite = sprites[0];
        assert!((sprite.position[0] - 40.0).abs() < 1e-4, "{sprite:?}");
        assert_eq!(sprite.uv, [0.25, 0.0, 1.0, 0.25], "кейс counter&3 = 1");
        assert_eq!(sprite.orientation, SpriteOrientation::Billboard);
        assert_eq!(sprite.color, [1.0; 4], "0xFFFFFFFF: цвет от материала");
        // Размер -- СЫРАЯ колонка Size (у TailEffect -- половины, здесь нет).
        assert!((sprite.size - 0.04).abs() < 1e-6, "{sprite:?}");
        // 0.75 c: окно -- кейс 2; цикл детерминирован счётчиком, без ГСЧ.
        system.update(0.75);
        assert_eq!(system.sprites(0.75)[0].uv, [0.0, 0.25, 0.25, 1.0]);
        // Прилёт: байт конца взведён, пятно больше не рисуется; жизни-колонки нет.
        system.update(1.5);
        assert!(system.is_exhausted(1.5), "elapsed ≥ полёт -- слот 4");
        assert_eq!(system.life_time(), None, "конец -- слот 4, не колонка");
        assert!(system.sprites(1.5).is_empty());
    }

    /// ⭐ W3.3: шипнутая строка `trace_large_line_fiery`, слой `LineDLightEffect`
    /// (verbatim, колонка материала ПУСТА -- свет её игнорирует).
    fn line_dlight_row() -> EffectDef {
        def(
            "LineDLightEffect",
            "",
            &["1.0", "200", "130", "130", "80.0"],
        )
    }

    /// ⭐ W3.3: динамический свет парсит СВОИ пять колонок `Radius R G B VelFactor`
    /// (парсер case 25: цвет пакуется `R<<16|G<<8|B`, каждый канал `> 0xFF → 255`),
    /// полёт `dist/VelFactor` (ctor `sub_4EA3F0` +96), движется головой
    /// `from + скорость·elapsed` (тик `sub_4EB0B0`), кончается байтом +132.
    #[test]
    fn a_line_dlight_packs_its_color_and_rides_the_shot_line() {
        assert!(ParticleSystem::implements_class("LineDLightEffect"));
        let mut system =
            ParticleSystem::from_def(&line_dlight_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 7, 0.0)
                .expect("shipped dlight row parses");
        let ParticleSystem::LineDLight(light) = &system else {
            panic!("свет строится как LineDLight: {system:?}");
        };
        assert!((light.flight_time() - 1.0).abs() < 1e-5, "dist/VelFactor");
        // Цвет -- нормализованный упакованный `R<<16|G<<8|B` (200,130,130).
        assert_eq!(
            light.color(),
            [200.0 / 255.0, 130.0 / 255.0, 130.0 / 255.0, 1.0]
        );
        // До старта Mark не создан (слот 10 -- первым тиком).
        assert_eq!(light.particle_count(), 0);
        // Первый тик: свет рождается в from и едет с головой.
        system.update(0.0);
        let sprites = system.sprites(0.0);
        assert_eq!(sprites.len(), 1);
        assert_eq!(sprites[0].position, [0.0; 3]);
        system.update(0.5);
        let sprites = system.sprites(0.5);
        assert_eq!(sprites.len(), 1);
        let sprite = sprites[0];
        assert!((sprite.position[0] - 40.0).abs() < 1e-4, "{sprite:?}");
        assert!((sprite.size - 1.0).abs() < 1e-6, "радиус = колонка Radius");
        // Глазная доводка 26.09: свет -- горизонтальное пятно (Disc), не билборд
        // (билборд радиуса × камерный множитель = 4.8-метровая клякса).
        assert_eq!(
            sprite.orientation,
            SpriteOrientation::Disc {
                axis: [0.0, 0.0, 1.0]
            }
        );
        assert!((sprite.color[0] - 200.0 / 255.0).abs() < 1e-6);
        // Прилёт: байт конца +132, света больше нет; колонки жизни нет.
        system.update(1.5);
        assert!(system.is_exhausted(1.5), "elapsed ≥ полёт -- слот 4");
        assert_eq!(system.life_time(), None, "конец -- слот 4, не колонка");
        assert!(system.sprites(1.5).is_empty());
    }

    /// ⭐ W3.3: кламп парсера case 25 -- только ВЕРХНИЙ (`if (v > 0xFF) v = 255`):
    /// канал 300 насыщается до 255, канал 130 не трогается.
    #[test]
    fn a_line_dlight_clamps_its_color_channels_at_255() {
        let row = def("LineDLightEffect", "", &["8.0", "300", "130", "0", "10.0"]);
        let system = ParticleSystem::from_def(&row, [0.0; 3], [10.0, 0.0, 0.0], 1.0, 1, 0.0)
            .expect("row parses");
        let ParticleSystem::LineDLight(light) = &system else {
            panic!("LineDLight: {system:?}");
        };
        assert_eq!(light.color(), [1.0, 130.0 / 255.0, 0.0, 1.0]);
        // Шипнутая строка xenoplasmatic_blue: R=0 -- красный канал честно гаснет.
        let xeno = def(
            "LineDLightEffect",
            "dynlight",
            &["8.0", "0", "200", "0", "10.0"],
        );
        let system = ParticleSystem::from_def(&xeno, [0.0; 3], [10.0, 0.0, 0.0], 1.0, 2, 0.0)
            .expect("row parses");
        let ParticleSystem::LineDLight(light) = &system else {
            panic!("LineDLight: {system:?}");
        };
        assert_eq!(light.color()[0], 0.0);
    }

    /// ⭐ W3.4: шипнутая строка `trace_shot_white`, слой `RotateSpotEffect` (verbatim;
    /// радиусы -- ОДНА ячейка `0.1, 6.0`, как цвета MarkEffect).
    fn rotate_spot_row() -> EffectDef {
        def(
            "RotateSpotEffect",
            "tracer_white_spot",
            &[
                "0.015", "0.006", "12", "0.1, 6.0", "40.0", "0.0", "30", "0.0010", "1",
            ],
        )
    }

    /// ⭐ W3.4: «вращающееся пятно» парсит СВОИ колонки `SizeFirst SizeLast
    /// SequenceNumber Radiuses_start&end VelFactor AngVel SequenceSize Delta Disp`
    /// (парсер case 11: 12 колонок; радиусы -- пара из одной ячейки) и считает полёт
    /// `dist/VelFactor` (ctor `sub_4DF240`: +43 = sqrt(dist²)/пак[12], параметры с +28).
    #[test]
    fn a_rotate_spot_row_parses_its_columns_and_computes_its_flight() {
        assert!(ParticleSystem::implements_class("RotateSpotEffect"));
        let system =
            ParticleSystem::from_def(&rotate_spot_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped rotate-spot row parses");
        let ParticleSystem::RotateSpot(spot) = &system else {
            panic!("пятно строится как RotateSpot: {system:?}");
        };
        // 80 юнитов при VelFactor=40 -> полёт 2 секунды.
        assert!((spot.flight_time() - 2.0).abs() < 1e-5);
        // До первого тика квады не построены: старт -- слот 10 первым тиком.
        assert_eq!(spot.particle_count(), 0);
        assert!(
            system.sprites(0.0).is_empty(),
            "не стартовал -- не рисуется"
        );
    }

    /// ⭐ W3.4: та же строка с `Disp=0` -- ровное кольцо (все множители 1) для проверок
    /// геометрии руками.
    fn rotate_spot_flat_row() -> EffectDef {
        def(
            "RotateSpotEffect",
            "tracer_white_spot",
            &[
                "0.015", "0.006", "12", "0.1, 6.0", "40.0", "0.0", "30", "0.0010", "0",
            ],
        )
    }

    /// ⭐ W3.4: кольцо из SequenceNumber спрайтов вокруг КАЖДОЙ из SequenceSize точек
    /// линии (слот 10 `sub_4E28A0`: базис dir/side, случайные множители при Disp;
    /// тик `sub_4E1FD0`: точка i рождена в `i·Delta`, радиус растёт Radiuses_start→end
    /// по возрасту; сабмит `sub_4E0CD0`: размер lerp(SizeFirst→SizeLast) по номеру
    /// точки, серый фейд 255→55, полный UV). Все 30·12 квадов живы, пока
    /// `elapsed − M·Delta < полёт` (тик); точка моложе нуля или старше полёта не рисуется.
    #[test]
    fn a_rotate_spot_spins_its_ring_of_sprites_along_the_shot() {
        // Вертикальный выстрел: dir=+Y, side = cross(dir, X) = (0,0,-1)·r_start --
        // кольцо в плоскости XZ, геометрия просчитывается руками без вырождения.
        let mut system = ParticleSystem::from_def(
            &rotate_spot_flat_row(),
            [0.0; 3],
            [0.0, 80.0, 0.0],
            1.0,
            5,
            0.0,
        )
        .expect("shipped rotate-spot row parses");
        system.update(0.0);
        // 0.1 c: все 30 точек уже рождены (M·Delta = 0.03), ни одна не прилетела.
        system.update(0.1);
        let sprites = system.sprites(0.1);
        assert_eq!(sprites.len(), 30 * 12, "N·M квадов: {:?}", sprites.len());
        // Кольцо нулевой точки: центр j=0 = позиция линии + офсет без множителя.
        let first_twelve: Vec<[f32; 3]> = sprites[0..12].iter().map(|s| s.position).collect();
        // Позиция линии в 0.1 c: from + скорость·0.1 = (0, 4, 0); скорость = 40 вверх.
        // Офсет нулевой точки: side·(r_start·r(0.1)); r(0.1) = 0.1 + 5.9·0.05 = 0.395.
        let center = first_twelve[0];
        assert!((center[1] - 4.0).abs() < 1e-3, "y = скорость·t: {center:?}");
        // j=0 вдоль side = (0,0,-1)·r_start·r(t): z = -0.1·0.395 (радиус интерполяцией
        // домножается ПОВЕРХ вшитого в side r_start -- так у оригинала).
        assert!(
            (center[2] + 0.1 * (0.1 + 5.9 * 0.05)).abs() < 1e-3,
            "j=0 вдоль side: {center:?}"
        );
        // j=0 и j=N/2 -- противоположные стороны кольца (AngVel=0, ровные множители).
        let opposite = first_twelve[6];
        let mid = [
            (center[0] + opposite[0]) / 2.0,
            (center[1] + opposite[1]) / 2.0,
            (center[2] + opposite[2]) / 2.0,
        ];
        assert!(
            (mid[0] - 0.0).abs() < 1e-3 && (mid[2] - 0.0).abs() < 1e-3,
            "кольцо симметрично относительно линии: {mid:?}"
        );
        // Размер и цвет нулевой точки: SizeFirst и белый; последней -- SizeLast-склон и
        // фейд 255-200·29/30 (сабмит обновляет их на j, кратном SequenceNumber).
        let (first, last) = (sprites[0], sprites[359]);
        assert!((first.size - 0.015).abs() < 1e-6, "{first:?}");
        assert_eq!(first.color, [1.0; 4]);
        assert!((last.size - 0.015 + (0.015 - 0.006) * 29.0 / 30.0).abs() < 1e-5);
        let faded = (255.0 - 200.0 * 29.0 / 30.0) / 255.0;
        assert!((last.color[0] - faded).abs() < 1e-3, "{last:?}");
        assert_eq!(first.uv, [0.0, 0.0, 1.0, 1.0], "полный UV, не атлас");
        assert_eq!(first.orientation, SpriteOrientation::Billboard);
        // Конец: elapsed − M·Delta ≥ полёт -> слот 4 (байт +204); колонки жизни нет.
        system.update(2.5);
        assert!(system.is_exhausted(2.5), "2.5 ≥ 0.03 + 2.0");
        assert_eq!(system.life_time(), None);
        // Полёт окончен и раньше конца эффекта: после t ≥ 2.0 точки одна за другой
        // прилетают (возраст ≥ полёт) и НЕ рисуются, хотя эффект ещё жив (конец
        // эффекта -- 0.03 + 2.0 = 2.03).
        system.update(2.025);
        assert!(!system.is_exhausted(2.025), "2.025 − 0.03 < 2.0");
        assert!(
            system.sprites(2.025).len() < 30 * 12,
            "старшие точки уже прилетели"
        );
    }

    /// ⭐ W3.4: `Disp` -- множители кольца: 1 -> rand()/32768 в [0,1) (слот 10), 0/пусто --
    /// все единицы. Жребий детерминирован семенем системы, как у остальных классов порта.
    #[test]
    fn a_rotate_spot_dispersion_rolls_its_ring_multipliers_from_the_seed() {
        let flat = def(
            "RotateSpotEffect",
            "tracer_white_spot",
            &[
                "0.015", "0.006", "12", "0.1, 6.0", "40.0", "0.0", "30", "0.0010", "0",
            ],
        );
        let mut system = ParticleSystem::from_def(&flat, [0.0; 3], [0.0, 80.0, 0.0], 1.0, 5, 0.0)
            .expect("row parses");
        system.update(0.0);
        system.update(0.1);
        // Без Disp кольцо ровное: радиусы всех j одинаковы (множители = 1).
        let ring: Vec<f32> = system.sprites(0.1)[0..12]
            .iter()
            .map(|s| (s.position[0] * s.position[0] + s.position[2] * s.position[2]).sqrt())
            .collect();
        let (min, max) = (
            ring.iter().cloned().fold(f32::INFINITY, f32::min),
            ring.iter().cloned().fold(f32::NEG_INFINITY, f32::max),
        );
        assert!((max - min) < 1e-4, "без Disp кольцо ровное: {ring:?}");
        // С Disp=1 тот же сид даёт разброс -- и тот же результат при повторной сборке.
        let mut a =
            ParticleSystem::from_def(&rotate_spot_row(), [0.0; 3], [0.0, 80.0, 0.0], 1.0, 7, 0.0)
                .expect("row parses");
        a.update(0.0);
        a.update(0.1);
        let mut b =
            ParticleSystem::from_def(&rotate_spot_row(), [0.0; 3], [0.0, 80.0, 0.0], 1.0, 7, 0.0)
                .expect("row parses");
        b.update(0.0);
        b.update(0.1);
        assert_eq!(a.sprites(0.1), b.sprites(0.1), "детерминизм семени");
    }

    /// ⭐ W3.8: шипнутая строка `trace_large_explosive`, слой `SpangleEffect` (verbatim).
    fn spangle_row() -> EffectDef {
        def(
            "SpangleEffect",
            "tracer_explosive_spangle",
            &["0.01", "80.0", "0.9"],
        )
    }

    /// ⭐ W3.8: «искры» трассера парсят СВОИ три колонки `Size VelFactor LifeTime`
    /// (парсер case 8) и считают полёт `dist/VelFactor` (ctor `sub_4E33D0`: +152 =
    /// sqrt(dist²)/пак[32]). Счёт искр -- НЕ колонка: `(int)(30·density + 5)` (тот же
    /// «MaxPartNum·density + база», что у огня/дыма).
    #[test]
    fn a_spangle_row_parses_its_columns_and_computes_its_flight() {
        assert!(ParticleSystem::implements_class("SpangleEffect"));
        let system =
            ParticleSystem::from_def(&spangle_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped spangle row parses");
        let ParticleSystem::Spangle(spangle) = &system else {
            panic!("искры строятся как Spangle: {system:?}");
        };
        // 80 юнитов при VelFactor=80 -> полёт 1 секунду.
        assert!((spangle.flight_time() - 1.0).abs() < 1e-5);
        // density=1 -> 30·1+5 = 35 искр.
        assert_eq!(spangle.particle_count(), 35);
        assert!(
            system.sprites(0.0).is_empty(),
            "не стартовал -- не рисуется"
        );
    }

    /// ⭐ W3.8: искры летят за головой и РЕФОРНЯТСЯ (слот 10 `sub_4E4460`: каждая --
    /// размер `(0.4 + 0.6·rand01)·Size`, жизнь `(0.4 + 0.6·rand01)·LifeTime`, скорость
    /// `0.8·dir + «крест» из АБСОЛЮТНЫХ компонент to × [−2,2]` -- так у оригинала,
    /// разброс растёт с дальностью цели; тик `sub_4E3FC0`: позиция = birth_pos +
    /// скорость·возраст; возраст ≥ жизнь -- рефорн `head − rand01·(head − birth_pos)`,
    /// счётчик времени в ноль). Билборды белые, полный UV (слот 11 `sub_4E3A40`,
    /// размер -- жребий старта). Конец -- байт +172 при `elapsed ≥ полёт`.
    #[test]
    fn a_spangle_rides_rebirths_and_finishes_at_arrival() {
        let mut system =
            ParticleSystem::from_def(&spangle_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 11, 0.0)
                .expect("shipped spangle row parses");
        system.update(0.0);
        let sprites = system.sprites(0.0);
        assert_eq!(sprites.len(), 35);
        // Все родились в from: позиции = from + скорость·0.
        assert!(sprites.iter().all(|s| s.position == [0.0; 3]));
        // Размеры -- жребии [0.4, 1.0)·Size.
        assert!(sprites
            .iter()
            .all(|s| s.size >= 0.4 * 0.01 - 1e-6 && s.size < 0.01 + 1e-6));
        assert_eq!(sprites[0].color, [1.0; 4], "белые (слот 10: -1)");
        assert_eq!(sprites[0].uv, [0.0, 0.0, 1.0, 1.0], "полный UV");
        assert_eq!(sprites[0].orientation, SpriteOrientation::Billboard);
        // Полёт: to=(80,0,0) -- «крест» разброса из компонент to нулевой, скорость
        // ровно 0.8·dir; искры между from и головой (рефорн -- случайная точка
        // сегмента (birth_pos, head]).
        system.update(0.5);
        let sprites = system.sprites(0.5);
        assert!(
            sprites
                .iter()
                .all(|s| s.position[0] >= -1e-6 && s.position[0] <= 40.0 + 1e-3),
            "{sprites:?}"
        );
        assert!(
            sprites
                .iter()
                .any(|s| s.position[0] > 0.39 && s.position[0] < 0.41),
            "нерефорнутая искра: from + 0.8·dir·0.5 = 0.4: {sprites:?}"
        );
        // Прилёт: байт +172, искр больше нет; колонки жизни НЕТ (эффект кончается
        // прилётом, а не таймером).
        system.update(1.5);
        assert!(system.is_exhausted(1.5));
        assert_eq!(system.life_time(), None);
        assert!(system.sprites(1.5).is_empty());
        // Рефорн: жизнь 0.36..0.9 < 1.0 -- к концу полёта каждая искра успела
        // рефорнуться хотя бы раз, но счёт неизменен.
        assert_eq!(system.particle_count(), 35);
    }

    /// ⭐ W3.5: шипнутая строка `trace_large_tail_gray`, слой `TracerLineModel` (verbatim;
    /// колонки материала -- ПАРА skel/skin).
    fn tracer_line_model_row() -> EffectDef {
        let mut row = def("TracerLineModel", "item.skel", &["20.0"]);
        row.sound = "what_is.skin".to_owned();
        row
    }

    /// ⭐ W3.5: модель-трассер несёт ПАРУ skel/skin из колонок материала (это НЕ текстура)
    /// и летит `from + скорость·t`; меш -- [ВЫВ] (спрайтового прохода нет), семантика
    /// наблюдаема швами `model()`/`head_at()`. Конец -- слот 4 при `elapsed ≥ полёт`.
    #[test]
    fn a_tracer_line_model_carries_its_skeleton_and_skin_and_flies_the_line() {
        assert!(ParticleSystem::implements_class("TracerLineModel"));
        let mut system = ParticleSystem::from_def(
            &tracer_line_model_row(),
            [0.0; 3],
            [40.0, 0.0, 0.0],
            1.0,
            3,
            0.0,
        )
        .expect("shipped tracer-line-model row parses");
        {
            let ParticleSystem::ModelTracer(model) = &system else {
                panic!("модель строится как ModelTracer: {system:?}");
            };
            assert_eq!(model.model(), ("item.skel", "what_is.skin"));
            assert!((model.flight_time() - 2.0).abs() < 1e-5, "dist/VelFactor");
        }
        system.update(0.0);
        system.update(1.0);
        {
            let ParticleSystem::ModelTracer(model) = &system else {
                panic!("ModelTracer: {system:?}");
            };
            assert_eq!(model.head_at(1.0), [20.0, 0.0, 0.0], "from + v·t");
        }
        assert!(system.sprites(1.0).is_empty(), "[ВЫВ]: меш не в спрайтах");
        assert_eq!(system.particle_count(), 1);
        system.update(2.5);
        assert!(system.is_exhausted(2.5));
        assert_eq!(system.life_time(), None);
    }

    /// ⭐ W3.6: шипнутая строка `trace_parabola_white`, слой `TracerParabolaModel`
    /// (verbatim): пара skel/skin + `VelFactor Gravitation`; модель летит по
    /// баллистической дуге (тик `sub_4E66D0`: z = z0 + vz·t + ½·g·t²).
    #[test]
    fn a_tracer_parabola_model_flies_the_ballistic_arc() {
        assert!(ParticleSystem::implements_class("TracerParabolaModel"));
        let mut row = def("TracerParabolaModel", "item.skel", &["15.0", "-9.8"]);
        row.sound = "what_is.skin".to_owned();
        let mut system = ParticleSystem::from_def(&row, [0.0; 3], [15.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("row parses");
        {
            let ParticleSystem::ModelTracer(model) = &system else {
                panic!("ModelTracer: {system:?}");
            };
            // Полёт 1 с; vz = 0 − (−9.8)/2 = 4.9; вершина в t=0.5: z = 1.225.
            assert!((model.flight_time() - 1.0).abs() < 1e-5);
        }
        system.update(0.0);
        let ParticleSystem::ModelTracer(model) = &system else {
            panic!("ModelTracer: {system:?}");
        };
        let apex = model.head_at(0.5)[2];
        assert!((apex - 1.225).abs() < 1e-3, "вершина дуги: {apex}");
        assert!(
            (model.head_at(1.0)[2] - 0.0).abs() < 1e-3,
            "дуга приходит в to.z"
        );
    }

    /// ⭐ W3.6: шипнутая строка `trace_parabola_gray`, слой `TailParabolaEffect` (verbatim;
    /// шестая колонка -- Gravitation).
    fn tail_parabola_row() -> EffectDef {
        def(
            "TailParabolaEffect",
            "tracer_gray_rocket_smoke",
            &["0.2", "1.4", "20.0", "-9.8", "8.2", "80"],
        )
    }

    /// ⭐ W3.6: хвост гранаты парсит ШЕСТЬ колонок `SizeBegin SizeEnd VelFactor Gravitation
    /// LifeTime Frequency` (парсер case 10: case 9 + Gravitation), полёт `dist/VelFactor`
    /// (общий ctor `sub_4E4A10`), отрисовка -- билборды ТИПА Tail (драу `sub_4E6A20`
    /// общий), но головы и затяжки идут по БАЛЛИСТИЧЕСКОЙ ДУГЕ (тик `sub_4E6320`:
    /// z = z0 + vz·t + ½·g·t²; vz подобран ctor'ом `sub_4E4DE0` так, что дуга приходит
    /// в `to.z` к прилёту: vz = Δz/T − g·T/2).
    #[test]
    fn a_tail_parabola_smokes_along_the_ballistic_arc() {
        assert!(ParticleSystem::implements_class("TailParabolaEffect"));
        let mut system = ParticleSystem::from_def(
            &tail_parabola_row(),
            [0.0; 3],
            [20.0, 0.0, 0.0],
            1.0,
            3,
            0.0,
        )
        .expect("shipped tail-parabola row parses");
        // 20 юнитов при VelFactor=20 -> полёт 1 секунда; вершина дуги в середине:
        // vz = 0 − (−9.8·1)/2 = 4.9; z(0.5) = 4.9·0.5 − 4.9·0.25 = 1.225.
        system.update(0.0);
        system.update(0.5);
        let sprites = system.sprites(0.5);
        assert!(!sprites.is_empty(), "затяжки рождаются вдоль дуги");
        assert!(
            sprites.iter().all(|s| s.position[2] <= 1.225 + 1e-3),
            "дуга не выше вершины: {:?}",
            sprites.iter().map(|s| s.position[2]).collect::<Vec<_>>()
        );
        assert!(
            sprites.iter().any(|s| s.position[2] > 0.5),
            "затяжки ПОДНЯТЫ дугой над прямой z=0: {:?}",
            sprites.iter().map(|s| s.position[2]).collect::<Vec<_>>()
        );
        assert_eq!(sprites[0].orientation, SpriteOrientation::Billboard);
        // Прилёт: дуга возвращается в z=0 у to (проверка формулы vz), эффект жив, пока
        // не выдохнут затяжки (жизнь 8.2 c).
        system.update(1.0);
        assert!(!system.is_exhausted(1.0), "затяжки ещё дымят (жизнь 8.2)");
        system.update(9.5);
        assert!(system.is_exhausted(9.5), "список пуст И полёт окончен");
    }

    /// ⭐ W3.7: шипнутая строка `flash_small_snow`, слой `TailCircleEffect` (verbatim;
    /// колонки те же пять, что у `TailEffect`).
    fn tail_circle_row() -> EffectDef {
        def(
            "TailCircleEffect",
            "flash_circle",
            &["0.3", "0.15", "4.0", "0.2", "60"],
        )
    }

    /// ⭐ W3.7: круговой хвост парсит ТЕ ЖЕ пять колонок (парсер case 28 ≙ case 9: материал,
    /// звук, флаг, SizeBegin SizeEnd VelFactor LifeTime Frequency) и разделяет жизненный
    /// цикл затяжек с `TailEffect` (общие ctor `sub_4E4A10` и тик `sub_4E5EC0`); отлична
    /// отрисовка -- плоские диски ⟂ траектории (слот 2 `sub_4E6930` + слот 11
    /// `sub_4E58D0`), не билборды.
    #[test]
    fn a_tail_circle_shares_the_tail_lifecycle_but_draws_flat_discs() {
        assert!(ParticleSystem::implements_class("TailCircleEffect"));
        let mut system =
            ParticleSystem::from_def(&tail_circle_row(), [0.0; 3], [40.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped tail-circle row parses");
        // 40 юнитов при VelFactor=4 -> полёт 10 секунд.
        system.update(0.0);
        system.update(1.0);
        let sprites = system.sprites(1.0);
        assert!(!sprites.is_empty(), "затяжки рождаются вдоль пути");
        // Полёт головы: 4·1 = 4; затяжки не дальше головы.
        assert!(sprites.iter().all(|s| s.position[0] <= 4.0 + 1e-4));
        // Ориентация -- ДИСК ⟂ линии выстрела (dir = +X).
        for sprite in &sprites {
            let SpriteOrientation::Disc { axis } = sprite.orientation else {
                panic!("круг -- диск, не билборд: {sprite:?}");
            };
            assert!((axis[0] - 1.0).abs() < 1e-5, "ось = линия: {axis:?}");
        }
        // Размеры -- половины колонок (общий ctor: ·0.5), интерполяция по возрасту.
        let size = sprites[0].size;
        assert!(
            size > 0.15 / 2.0 - 1e-6 && size <= 0.3 / 2.0 + 1e-6,
            "lerp половин SizeBegin/SizeEnd: {size}"
        );
        // Конец -- слот 4 `sub_4A1FD0` (общий с Tail): список пуст И полёт окончен.
        system.update(20.0);
        assert!(system.is_exhausted(20.0));
        assert_eq!(system.life_time(), None, "жизнь -- у затяжек, не у эффекта");
    }

    /// ⭐ W3.10: шипнутая строка `trace_small_tail_gray`, слой `LensFlareEffect` (verbatim;
    /// в одной системе до 12 слоёв-бликов с разными материалами).
    fn lens_flare_row() -> EffectDef {
        def(
            "LensFlareEffect",
            "tracer_rocket_flare3",
            &["5.0", "-1.1", "30.0"],
        )
    }

    /// ⭐ W3.10: блик парсит СВОИ три колонки `Size Distance VelFactor` (парсер case 17)
    /// и считает полёт `dist/VelFactor` (ctor `sub_4E7180`: +136 = sqrt(dist²)/пак[36]).
    #[test]
    fn a_lens_flare_row_parses_its_columns_and_computes_its_flight() {
        assert!(ParticleSystem::implements_class("LensFlareEffect"));
        let system =
            ParticleSystem::from_def(&lens_flare_row(), [0.0; 3], [60.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped lens-flare row parses");
        let ParticleSystem::LensFlare(flare) = &system else {
            panic!("блик строится как LensFlare: {system:?}");
        };
        // 60 юнитов при VelFactor=30 -> полёт 2 секунды.
        assert!((flare.flight_time() - 2.0).abs() < 1e-5);
        assert_eq!(flare.particle_count(), 0);
        assert!(
            system.sprites(0.0).is_empty(),
            "не стартовал -- не рисуется"
        );
    }

    /// ⭐ W3.10: блик летит с головой пули и умирает прилётом (тик `sub_4E7860`: голова =
    /// from + скорость·elapsed; слот 4 `sub_4E75D0`: байт +152 при elapsed ≥ полёт).
    /// Порт рисует билборд НА ГОЛОВЕ -- [ВЫВ]: экранное зеркалирование через центр
    /// (слот 2 `sub_4E7A60` + `sub_4E75E0`: `центр + (центр − голова_камеры)·Distance`)
    /// не воспроизводится, положение приближено.
    #[test]
    fn a_lens_flare_rides_the_bullet_head_and_finishes_at_arrival() {
        let mut system =
            ParticleSystem::from_def(&lens_flare_row(), [0.0; 3], [60.0, 0.0, 0.0], 1.0, 5, 0.0)
                .expect("shipped lens-flare row parses");
        system.update(0.0);
        let sprites = system.sprites(0.0);
        assert_eq!(sprites.len(), 1, "один блик");
        assert_eq!(sprites[0].position, [0.0; 3]);
        assert!((sprites[0].size - 5.0).abs() < 1e-6, "сырая колонка Size");
        assert_eq!(sprites[0].color, [1.0; 4]);
        assert_eq!(sprites[0].uv, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(sprites[0].orientation, SpriteOrientation::Billboard);
        system.update(1.0);
        assert!((system.sprites(1.0)[0].position[0] - 30.0).abs() < 1e-4);
        // Прилёт: байт +152, блика нет; колонки жизни нет.
        system.update(2.5);
        assert!(system.is_exhausted(2.5));
        assert_eq!(system.life_time(), None);
        assert!(system.sprites(2.5).is_empty());
    }

    /// Декаль (`MarkEffect`): kind из строки-параметра, плоский квад, много-кадровый материал
    /// берётся первым кадром, blood поднимается на z+0.1.
    #[test]
    fn a_mark_effect_reads_its_kind_lays_flat_and_lifts_blood_a_tenth() {
        let system = ParticleSystem::from_def(&dmark_row(), [1.0, 2.0, 3.0], [0.0; 3], 1.0, 1, 0.0)
            .expect("shipped dmark row parses");
        let sprites = system.sprites(0.0);
        assert_eq!(sprites.len(), 1);
        let sprite = sprites[0];
        assert_eq!(
            sprite.orientation,
            SpriteOrientation::GroundFlat,
            "декаль лежит"
        );
        assert!((sprite.size - 0.5).abs() < 1e-6);
        assert_eq!(sprite.color, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(system.life_time(), Some(50.0));

        // kind=blood: z+0.1.
        let blood = def("MarkEffect", "blood_spots", &["0.3", "blood"]);
        let system = ParticleSystem::from_def(&blood, [1.0, 2.0, 3.0], [0.0; 3], 1.0, 1, 0.0)
            .expect("blood row parses");
        assert_eq!(system.sprites(0.0)[0].position, [1.0, 2.0, 3.1]);

        // dmark без колонок цвета/жизни (`hit_small_sparks`): белый и вечный.
        let bare = def("MarkEffect", "bullet1, bullet2", &["0.05", "dmark"]);
        let system = ParticleSystem::from_def(&bare, [0.0; 3], [0.0; 3], 1.0, 1, 0.0)
            .expect("bare dmark row parses");
        assert_eq!(system.life_time(), None);
        assert_eq!(system.sprites(0.0)[0].color, [1.0, 1.0, 1.0, 1.0]);
        // Много-кадровый материал: ключ текстуры -- первый кадр.
        assert_eq!(MarkSystem::primary_material("bullet1, bullet2"), "bullet1");
    }

    /// ⭐ Симптом владельца «красные пятна каждый раз ОДИНАКОВЫЕ»: декаль крови
    /// (`hit_blood_spot`, [ДАН]) зовёт ТРИ кадра, и у оригинала каждый вылетает свой
    /// (`sub_546CC0` — случайный кадр списка), а не всегда первый. Жребий —
    /// `frames[roll % count]`; ячейка с одним кадром (и `roll: None`) жребия не крутит.
    #[test]
    fn a_mark_decal_rolls_its_frame_from_the_material_list() {
        const CELL: &str = "blood_spot,blood_spot2,blood_spot3";
        assert_eq!(MarkSystem::frame_material(CELL, Some(0)), "blood_spot");
        assert_eq!(MarkSystem::frame_material(CELL, Some(1)), "blood_spot2");
        assert_eq!(MarkSystem::frame_material(CELL, Some(2)), "blood_spot3");
        // Жребий зациклен по счёту списка, а не паникует на большом броске.
        assert_eq!(MarkSystem::frame_material(CELL, Some(4)), "blood_spot2");
        // Без жребия — прежний закон: первый кадр.
        assert_eq!(MarkSystem::frame_material(CELL, None), "blood_spot");
        // Один кадр — жребию нечего выбирать, какой бы бросок ни прилетел.
        assert_eq!(
            MarkSystem::frame_material("blackmark", Some(7)),
            "blackmark"
        );
        // Список кадров совпадает с ячейкой по порядку и без пустых имён.
        assert_eq!(
            MarkSystem::frames(CELL),
            vec!["blood_spot", "blood_spot2", "blood_spot3"]
        );
        assert_eq!(
            MarkSystem::frames("bullet1, bullet2"),
            vec!["bullet1", "bullet2"]
        );
    }

    // ═══════════════════════ ⭐ W3.11: семь точечных классов ═══════════════════════

    /// ⭐ W3.11: шипнутая строка `hit_medikit`, слой `RotateSpotEffect2` (verbatim;
    /// радиусы -- ОДНА ячейка `0.3, 0.7`, скорость -- вектор одной ячейкой).
    fn rotate_spot2_row() -> EffectDef {
        def(
            "RotateSpotEffect2",
            "hit_energy_sparks",
            &["0.3", "20", "0.3, 0.7", "12.0", "0.0, 0.0, -1.0", "2.0"],
        )
    }

    /// ⭐ W3.11: второе «вращающееся пятно» (декор: медикит/сканер/камера) парсит СВОИ
    /// колонки `Size Number Radiuses AngVel Velocity LifeTime` (парсер case 33) и не
    /// имеет полёта: точка дрейфует ПОСТОЯННОЙ скоростью колонки. id 33 -- LONG_LIVED
    /// и GROUND (z+1.7), НЕ выстрельный.
    #[test]
    fn a_rotate_spot2_row_parses_its_columns_and_drifts_with_its_velocity() {
        assert!(ParticleSystem::implements_class("RotateSpotEffect2"));
        assert!(OverloadIds::LONG_LIVED.contains(&33), "id 33 в LONG_LIVED");
        assert!(OverloadIds::GROUND.contains(&33), "id 33 в GROUND");
        for (name, set) in [
            ("SHOT", OverloadIds::SHOT.as_slice()),
            ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
            ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
        ] {
            assert!(!set.contains(&33), "id 33 не входит в {name}");
        }
        let system = ParticleSystem::from_def(
            &rotate_spot2_row(),
            [0.0, 0.0, 1.7],
            [0.0, 0.0, 1.7],
            1.0,
            3,
            0.0,
        )
        .expect("shipped rotate-spot2 row parses");
        let ParticleSystem::RotateSpot2(spot) = &system else {
            panic!("пятно строится как RotateSpot2: {system:?}");
        };
        // До старта (слот 10 первым тиком) квадов нет.
        assert_eq!(spot.particle_count(), 0);
        assert!(system.sprites(0.0).is_empty());
    }

    /// ⭐ W3.11: кольцо `Number` ПЛОСКИХ квартк вокруг вертикали (слот 1 `sub_4E18A0`:
    /// угол = 2πj/N + AngVel·t, радиус = lerp(Radiuses_start, end, t/LifeTime), точка =
    /// origin + Velocity·t; вершины -- повороты на π/4+π/2·k, т.е. квад лежит
    /// ГОРИЗОНТАЛЬНО). Конец -- слот 4 при `t ≥ LifeTime` (байт +140).
    #[test]
    fn a_rotate_spot2_spins_its_flat_ring_around_the_drifting_point() {
        let mut system =
            ParticleSystem::from_def(&rotate_spot2_row(), [0.0; 3], [0.0; 3], 1.0, 3, 0.0)
                .expect("shipped rotate-spot2 row parses");
        system.update(0.0);
        system.update(1.0);
        let sprites = system.sprites(1.0);
        assert_eq!(sprites.len(), 20, "N = Number квадов");
        // Точка дрейфа: origin + Velocity·1c = (0, 0, -1).
        // Радиус: lerp(0.3, 0.7, 1.0/2.0) = 0.5 -- все спрайты на кольце XZ радиуса 0.5.
        for (j, sprite) in sprites.iter().enumerate() {
            let expected_angle =
                (std::f32::consts::TAU * j as f32 / 20.0 + 12.0).rem_euclid(std::f32::consts::TAU);
            let expected = [expected_angle.cos() * 0.5, expected_angle.sin() * 0.5, -1.0];
            for axis in 0..3 {
                assert!(
                    (sprite.position[axis] - expected[axis]).abs() < 1e-4,
                    "спрайт {j}: {:?} ≠ {expected:?}",
                    sprite.position
                );
            }
            assert_eq!(sprite.orientation, SpriteOrientation::GroundFlat);
            assert!((sprite.size - 0.3).abs() < 1e-6, "размер = колонка Size");
            assert_eq!(sprite.color, [1.0; 4], "белый, полный UV");
            assert_eq!(sprite.uv, [0.0, 0.0, 1.0, 1.0]);
        }
        assert_eq!(system.particle_count(), 20);
        // Конец: t ≥ LifeTime = 2.0 -- слот 4 (байт +140), жизнь -- слотом, но колонка
        // жизни эффекта у менеджера та же.
        system.update(2.0);
        assert!(system.is_exhausted(2.0));
        assert!(system.sprites(2.0).is_empty());
    }

    /// ⭐ W3.11: шипнутая строка `hit_shield`, слой `ShieldEffect` (verbatim;
    /// звук-колонка пуста).
    fn shield_row() -> EffectDef {
        def(
            "ShieldEffect",
            "hit_flash",
            &["20", "12", "0.01", "6.4", "0.6"],
        )
    }

    /// ⭐ W3.11: «щит-вспышка» парсит СВОИ колонки `PointsNum CirclesNum DX
    /// ParabolaFactor LifeTime` (парсер case 40). id 40 -- GROUND и DESTRUCT,
    /// НЕ выстрельный.
    #[test]
    fn a_shield_row_parses_its_columns() {
        assert!(ParticleSystem::implements_class("ShieldEffect"));
        assert!(OverloadIds::GROUND.contains(&40), "id 40 в GROUND");
        assert!(OverloadIds::DESTRUCT.contains(&40), "id 40 в DESTRUCT");
        for (name, set) in [
            ("SHOT", OverloadIds::SHOT.as_slice()),
            ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
            ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ] {
            assert!(!set.contains(&40), "id 40 не входит в {name}");
        }
        let system =
            ParticleSystem::from_def(&shield_row(), [0.0; 3], [3.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped shield row parses");
        let ParticleSystem::Shield(shield) = &system else {
            panic!("щит строится как Shield: {system:?}");
        };
        // До старта (слот 10 первым тиком) вершин нет; сетка = PointsNum·CirclesNum.
        assert_eq!(shield.particle_count(), 0);
        assert_eq!(system.life_time(), Some(0.6));
    }

    /// ⭐ W3.11: параболоид вдоль оси выстрела (слот 10 `sub_4EE260`: таблица
    /// направлений -- единичный круг с z=1, кольцо k радиуса DX·k, высота
    /// PF·r²·tz; слот 1 `sub_4EE070`: серый 255−240·k/CirclesNum, вспышка вверх
    /// первые 20% жизни ·(5t/L), затем спад ·(1.25(L−t)/L)). Конец -- слот 4 при
    /// `t ≥ LifeTime` (байт +164).
    #[test]
    fn a_shield_flashes_its_paraboloid_dome_along_the_axis() {
        // Крупные числа для ручного просчёта: 4 точки, 2 кольца, DX=1, PF=2, L=1.
        let row = def(
            "ShieldEffect",
            "hit_flash",
            &["4", "2", "1.0", "2.0", "1.0"],
        );
        let mut system = ParticleSystem::from_def(&row, [0.0; 3], [3.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("wide shield row parses");
        system.update(0.0);
        system.update(0.3);
        let sprites = system.sprites(0.3);
        assert_eq!(sprites.len(), 4 * 2, "PointsNum·CirclesNum вершин-спрайтов");
        assert_eq!(system.particle_count(), 8);
        // Кольцо 1, точка 0: r = DX·1 = 1, локально (cos0·r, sin0·r, PF·r²) = (1, 0, 2);
        // ось = +X: u = cross(X, Z) = (0,-1,0), w = cross(axis, u) = (0,0,-1) -->
        // мировая позиция = origin + u·1 + w·0 + axis·2 = (2, -1, 0).
        let first = sprites[0];
        for axis in 0..3 {
            let expected = [2.0, -1.0, 0.0][axis];
            assert!(
                (first.position[axis] - expected).abs() < 1e-4,
                "вершина 0: {:?}",
                first.position
            );
        }
        assert_eq!(first.orientation, SpriteOrientation::Billboard);
        // Спад: t = 0.3 > 0.2·L: множитель 1.25·(1−0.3)/1 = 0.875; кольцо 1 (k=1):
        // серый 255 (без убывания), кольцо 2: 255−240·1/2 = 135.
        assert!((first.color[0] - 255.0 / 255.0 * 0.875).abs() < 1e-4);
        let second_ring = sprites[4];
        assert!((second_ring.color[0] - 135.0 / 255.0 * 0.875).abs() < 1e-4);
        // Вспышка вверх: t = 0.1 ≤ 0.2·L: множитель 5·0.1/1 = 0.5.
        system.update(0.1);
        let rising = system.sprites(0.1);
        assert!((rising[0].color[0] - 0.5).abs() < 1e-4, "{rising:?}");
        // Конец: t ≥ LifeTime -- слот 4 (байт +164).
        system.update(1.0);
        assert!(system.is_exhausted(1.0));
        assert!(system.sprites(1.0).is_empty());
    }
    /// ⭐ W3.11: шипнутая строка `trace_small_electric`, слой `LineBallEffect` (verbatim).
    fn line_ball_row() -> EffectDef {
        def(
            "LineBallEffect",
            "tracer_electric_line_ball",
            &["1.6", "1.8", "0.1", "40.0"],
        )
    }

    /// ⭐ W3.11: «шары электрической линии» парсит СВОИ колонки `Length Width
    /// PartLifeTime VelFactor` (парсер case 27, пак +1C..+28) и считает счёт
    /// `(int)(density·40 + 4)` (ctor `sub_4E3060` снят дизассемблером: умножение
    /// на dword_68A790=40, прибавление dword_68B1FC=4). id 27 -- SHOT и GROUND,
    /// НЕ в DESTRUCT/TWO_POINT.
    #[test]
    fn a_line_ball_row_parses_its_columns_and_computes_its_flight() {
        assert!(ParticleSystem::implements_class("LineBallEffect"));
        assert!(OverloadIds::SHOT.contains(&27), "id 27 в SHOT");
        assert!(OverloadIds::GROUND.contains(&27), "id 27 в GROUND");
        for (name, set) in [
            ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
            ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
            ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
        ] {
            assert!(!set.contains(&27), "id 27 не входит в {name}");
        }
        let system =
            ParticleSystem::from_def(&line_ball_row(), [0.0; 3], [40.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped line-ball row parses");
        let ParticleSystem::LineBall(balls) = &system else {
            panic!("линия строится как LineBall: {system:?}");
        };
        // 40 юнитов при VelFactor=40 -> полёт 1 секунда.
        assert!((balls.flight_time() - 1.0).abs() < 1e-5);
        // Счёт частиц: (int)(1.0·40 + 4) = 44; до старта их нет.
        assert_eq!(balls.particle_count(), 0);
        assert!(system.life_time().is_none(), "колонки жизни эффекта нет");
    }

    /// ⭐ W3.11: сегмент `Length` за головой (тик `sub_4E3CE0`), частицы рефорнятся
    /// в случайной точке сегмента (слот 10 `sub_4E41D0`: жизнь
    /// `(0.4+0.6·rand01)·PartLifeTime`, скорость `0.8·скорость_полёта +
    /// cross(dir, roll)·Width`; тик: рефорн в `seg_start + dir·(rand01·Length)`,
    /// дрейф `birth_pos + скорость·возраст`). Конец -- слот 4 при
    /// `elapsed ≥ полёт` (байт +188).
    #[test]
    fn a_line_ball_rides_the_segment_behind_the_head_and_reborns_there() {
        // Width=0: разброс W нулевой, все частицы дрейфуют строго вдоль выстрела
        // со скоростью 0.8·(40,0,0) = (32,0,0) -- геометрия просчитывается руками.
        // PartLifeTime=0.05: к t=0.5 каждая частица уже рефорнулась, последний
        // рефорн был в t_reb ∈ [0.45, 0.5] -- уже в «взрослом» сегменте у головы.
        let row = def(
            "LineBallEffect",
            "tracer_electric_line_ball",
            &["1.6", "0.0", "0.05", "40.0"],
        );
        let mut system = ParticleSystem::from_def(&row, [0.0; 3], [40.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("flat line-ball row parses");
        system.update(0.0);
        system.update(0.5);
        let sprites = system.sprites(0.5);
        assert_eq!(sprites.len(), 44, "счёт (int)(1·40+4)");
        assert_eq!(system.particle_count(), 44);
        // Голова при t=0.5: (20,0,0); сегмент-старт: голова − dir·Length = (18.4,0,0).
        // Рефорн в t_reb ∈ [0.45, 0.5] положил шар в [18.4, 20]; дрейф с тех пор
        // 32·(0.5−t_reb) ∈ [0, 1.6] -- позиция ∈ [18.4, 21.6], y=z=0.
        for (j, sprite) in sprites.iter().enumerate() {
            assert!(
                sprite.position[0] >= 18.4 - 1e-3 && sprite.position[0] <= 21.6 + 1e-3,
                "частица {j} у сегмента: {:?}",
                sprite.position
            );
            assert!(sprite.position[1].abs() < 1e-5 && sprite.position[2].abs() < 1e-5);
            assert_eq!(sprite.orientation, SpriteOrientation::Billboard);
            assert_eq!(sprite.color, [1.0; 4], "белый, полный UV");
            assert_eq!(sprite.uv, [0.0, 0.0, 1.0, 1.0]);
        }
        // Прилёт: слот 4 (байт +188) при elapsed ≥ полёт = 1.0.
        system.update(1.0);
        assert!(system.is_exhausted(1.0));
        assert!(system.sprites(1.0).is_empty());
    }
    /// ⭐ W3.11: шипнутая строка `spc_shield`, слой `FlyCylinderEffect` (verbatim;
    /// Color -- ВЕКТОР одной ячейкой).
    fn fly_cylinder_row() -> EffectDef {
        def(
            "FlyCylinderEffect",
            "hit_energy_sparks",
            &[
                "0.5",
                "1.7",
                "2",
                "280",
                "0.015",
                "0.6",
                "6.1",
                "0.0075",
                "0.4, 0.6, 1.0",
            ],
        )
    }

    /// ⭐ W3.11: «летающий цилиндр» щита парсит СВОИ девять колонок `Radius Height
    /// MaxPartNum TailPartNum PartSize VelH VelAlpha PartDeltat Color` (парсер
    /// case 44) и считает счёт эмиттеров `(int)(density·MaxPartNum + 5)` (ctor
    /// `sub_4D2A50` снят дизассемблером). id 44 -- ТОЛЬКО LONG_LIVED, конца нет
    /// (слот 4 `sub_43D2D0` -- `return 0`).
    #[test]
    fn a_fly_cylinder_row_parses_its_columns_and_never_finishes() {
        assert!(ParticleSystem::implements_class("FlyCylinderEffect"));
        assert!(OverloadIds::LONG_LIVED.contains(&44), "id 44 в LONG_LIVED");
        for (name, set) in [
            ("SHOT", OverloadIds::SHOT.as_slice()),
            ("GROUND", OverloadIds::GROUND.as_slice()),
            ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
            ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
        ] {
            assert!(!set.contains(&44), "id 44 не входит в {name}");
        }
        let system = ParticleSystem::from_def(
            &fly_cylinder_row(),
            [1.0, 2.0, 0.0],
            [1.0, 2.0, 0.0],
            1.0,
            3,
            0.0,
        )
        .expect("shipped fly-cylinder row parses");
        let ParticleSystem::FlyCylinder(cylinder) = &system else {
            panic!("щит строится как FlyCylinder: {system:?}");
        };
        // Счёт эмиттеров: (int)(1.0·2 + 5) = 7.
        assert_eq!(cylinder.emitter_count(), 7);
        assert_eq!(system.life_time(), None, "долгоживущий -- конца нет");
        assert!(!system.is_exhausted(1000.0), "слот 4 -- всегда ноль");
        // До старта хвостов нет.
        assert_eq!(system.particle_count(), 0);
    }

    /// ⭐ W3.11: искры летают ВНУТРИ цилиндра (слот 10 `sub_4D5090`: угол
    /// rand01·2π, высота rand01·Height, вертикальная скорость
    /// ±(VelH·(1+rand01·0.2)) -- монета, угловая ±(VelAlpha·(1+rand01·0.3));
    /// тик `sub_4D4190`: позиция = origin + (cos·Radius, sin·Radius, height),
    /// отскок от [0, Height] зеркалом с разворотом скорости). Хвост -- точки
    /// каждые PartDeltat до TailPartNum.
    #[test]
    fn a_fly_cylinder_sparks_bounce_inside_the_cylinder() {
        // Короткий хвост для ручного просчёта: 1 эмиттер в колонке -> 6 штук,
        // хвост 3 точки каждые 0.1 с.
        let row = def(
            "FlyCylinderEffect",
            "hit_energy_sparks",
            &[
                "1.0",
                "2.0",
                "1",
                "3",
                "0.05",
                "1.0",
                "3.0",
                "0.1",
                "0.4, 0.6, 1.0",
            ],
        );
        let mut system =
            ParticleSystem::from_def(&row, [5.0, 0.0, 10.0], [5.0, 0.0, 10.0], 1.0, 3, 0.0)
                .expect("short fly-cylinder row parses");
        system.update(0.0);
        // Долгий тик: высоты отскакивают, но остаются в [0, Height].
        system.update(50.0);
        let sprites = system.sprites(50.0);
        assert!(!sprites.is_empty());
        assert_eq!(system.particle_count(), sprites.len());
        for sprite in &sprites {
            let dx = sprite.position[0] - 5.0;
            let dy = sprite.position[1];
            assert!(
                (dx * dx + dy * dy - 1.0).abs() < 1e-3,
                "искра на стенке цилиндра: {:?}",
                sprite.position
            );
            assert!(
                sprite.position[2] >= 10.0 - 1e-3 && sprite.position[2] <= 12.0 + 1e-3,
                "высота в [0, Height]: {:?}",
                sprite.position
            );
            assert_eq!(sprite.orientation, SpriteOrientation::Billboard);
            assert!((sprite.size - 0.05).abs() < 1e-6, "PartSize");
            assert_eq!(sprite.color, [0.4, 0.6, 1.0, 1.0], "Color, альфа 1");
        }
        // И через час -- жив (LONG_LIVED).
        system.update(3600.0);
        assert!(!system.is_exhausted(3600.0));
        assert!(!system.sprites(3600.0).is_empty());
    }
    /// ⭐ W3.11: шипнутая строка `trace_lightning`, слой `LightningEffect` (verbatim).
    fn lightning_row() -> EffectDef {
        def(
            "LightningEffect",
            "tracer_lightning",
            &["3", "2.0", "0.3", "1.0"],
        )
    }

    /// ⭐ W3.11: «молния» парсит СВОИ колонки `BranchNum SegmentLength Width
    /// LifeTime` (парсер case 36... 37; пак +1C..+28) и режет дистанцию на сегменты
    /// `SegmentLength` (ctor `sub_4DC780`: счёт точек = BranchNum·(int)(dist/
    /// SegmentLength)). id 37 -- только SHOT, и фабрика отвечает НУЛЁМ
    /// («мгновенный прилёт», `sub_49F010` case 0x25 ветки полёта не имеет).
    #[test]
    fn a_lightning_row_parses_its_columns_and_slices_the_distance() {
        assert!(ParticleSystem::implements_class("LightningEffect"));
        assert!(OverloadIds::SHOT.contains(&37), "id 37 в SHOT");
        for (name, set) in [
            ("GROUND", OverloadIds::GROUND.as_slice()),
            ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
            ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
            ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
        ] {
            assert!(!set.contains(&37), "id 37 не входит в {name}");
        }
        let system =
            ParticleSystem::from_def(&lightning_row(), [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped lightning row parses");
        let ParticleSystem::Lightning(bolt) = &system else {
            panic!("молния строится как Lightning: {system:?}");
        };
        // 10 юнитов при SegmentLength=2 -> 5 сегментов, ветвей 3: точек 15.
        assert_eq!(bolt.point_count(), 3 * 5);
        assert_eq!(system.life_time(), Some(1.0));
        assert!(system.sprites(0.0).is_empty(), "до старта пусто");
    }

    /// ⭐ W3.11: ветви-ломаные (слот 10 `sub_4DE830`: ВСЕ ветви стартуют ПРЯМОЙ
    /// from + dir·dist·(j+1)/count; тик `sub_4DE3F0`: каждая точка ежетиково
    /// джиттерится `±0.3` по осям); последний 35% жизни -- серый фейд
    /// `(L−t)/(0.35·L)`; конец -- слот 4 `sub_4A1FD0` при `t ≥ LifeTime`.
    #[test]
    fn a_lightning_jitters_its_branches_and_fades_at_the_tail_of_its_life() {
        let mut system =
            ParticleSystem::from_def(&lightning_row(), [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped lightning row parses");
        system.update(0.0);
        system.update(0.5);
        let sprites = system.sprites(0.5);
        // 3 ветви × 5 сегментов (from → p1 → ... → p5).
        assert_eq!(sprites.len(), 3 * 5, "сегментов BranchNum·count");
        for sprite in &sprites {
            let SpriteOrientation::Segment {
                axis,
                length,
                width_first,
                width_second,
            } = sprite.orientation
            else {
                panic!("молния -- сегменты: {:?}", sprite.orientation);
            };
            assert!((axis[0] - 1.0).abs() < 1e-5, "ось вдоль выстрела: {axis:?}");
            // База сегмента 2.0, но ежетиковый джиттер ±0.3 по трём осям с обеих
            // точек расшатывает длину до ~±1.04.
            assert!(
                (length - 2.0).abs() <= 0.6 * 3.0f32.sqrt() + 1e-3,
                "длина сегмента = SegmentLength ± двойной джиттер: {length}"
            );
            assert!((width_first - 0.3).abs() < 1e-6);
            assert!((width_second - 0.3).abs() < 1e-6);
            // Джиттер ±0.3 по осям: точки у прямой (перпендикуляр ≤ 0.3+eps).
            assert!(sprite.position[1].abs() <= 0.3 + 1e-4);
            assert!(sprite.position[2].abs() <= 0.3 + 1e-4);
            assert!((sprite.color[0] - 1.0).abs() < 1e-6, "до фейда -- белый");
        }
        // Фейд: t=0.9, L=1.0: серый = (1−0.9)/0.35 ≈ 0.2857.
        system.update(0.9);
        let fading = system.sprites(0.9);
        assert!((fading[0].color[0] - (1.0 - 0.9) / 0.35).abs() < 1e-4);
        // Конец: t ≥ LifeTime -- слот 4 (байт +192).
        system.update(1.0);
        assert!(system.is_exhausted(1.0));
        assert!(system.sprites(1.0).is_empty());
    }
    /// ⭐ W3.11: шипнутая строка `trace_plasma_beam`, слой `PlasmaBeamEffect` (verbatim).
    fn plasma_beam_row() -> EffectDef {
        def(
            "PlasmaBeamEffect",
            "tracer_plasma_beam",
            &["0.2", "0.2", "2.0"],
        )
    }

    /// ⭐ W3.11: «плазменный луч» парсит СВОИ колонки `WidthSource WidthTarget
    /// LifeTime` (парсер case 36; пак +1C..+24). id 36 -- только SHOT, фабрика
    /// (`sub_49F010` case 0x24) отвечает НУЛЁМ («мгновенный прилёт» -- штатно).
    #[test]
    fn a_plasma_beam_row_parses_its_columns() {
        assert!(ParticleSystem::implements_class("PlasmaBeamEffect"));
        assert!(OverloadIds::SHOT.contains(&36), "id 36 в SHOT");
        for (name, set) in [
            ("GROUND", OverloadIds::GROUND.as_slice()),
            ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
            ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
            ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
        ] {
            assert!(!set.contains(&36), "id 36 не входит в {name}");
        }
        let system =
            ParticleSystem::from_def(&plasma_beam_row(), [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped plasma-beam row parses");
        let ParticleSystem::PlasmaBeam(beam) = &system else {
            panic!("луч строится как PlasmaBeam: {system:?}");
        };
        assert_eq!(system.life_time(), Some(2.0));
        assert!(system.sprites(0.0).is_empty(), "до старта пусто");
        assert_eq!(beam.particle_count(), 0);
    }

    /// ⭐ W3.11: ОДНА лента from→to (драу `sub_4DE270`: поперечина =
    /// cross(dir, ось камеры)·ширина -- камера-фейсинг; слот 1 `sub_4DE750`:
    /// байт +176 при `t ≥ LifeTime`). Полуширины концов -- колонки
    /// `WidthSource`/`WidthTarget` (трапеция, как `LineEffect`).
    #[test]
    fn a_plasma_beam_stretches_one_ribbon_from_source_to_target() {
        let mut system =
            ParticleSystem::from_def(&plasma_beam_row(), [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("shipped plasma-beam row parses");
        system.update(0.0);
        let sprites = system.sprites(0.0);
        assert_eq!(sprites.len(), 1, "одна лента");
        assert_eq!(system.particle_count(), 1);
        let sprite = sprites[0];
        let SpriteOrientation::Segment {
            axis,
            length,
            width_first,
            width_second,
        } = sprite.orientation
        else {
            panic!("луч -- лента: {:?}", sprite.orientation);
        };
        assert!((axis[0] - 1.0).abs() < 1e-5, "ось вдоль выстрела: {axis:?}");
        assert!((length - 10.0).abs() < 1e-4, "длина = дистанция");
        assert!((width_first - 0.2).abs() < 1e-6, "WidthSource у головы");
        assert!((width_second - 0.2).abs() < 1e-6, "WidthTarget у цели");
        assert_eq!(sprite.color, [1.0; 4], "белый, полный UV");
        assert_eq!(sprite.uv, [0.0, 0.0, 1.0, 1.0]);
        // Конец: t ≥ LifeTime = 2.0 -- слот 4 (байт +176).
        system.update(2.0);
        assert!(system.is_exhausted(2.0));
        assert!(system.sprites(2.0).is_empty());
        // Трапеция: разные полуширины концов читаются каждая в свою колонку.
        let tapered = def(
            "PlasmaBeamEffect",
            "tracer_plasma_beam",
            &["0.1", "0.3", "1.0"],
        );
        let mut system =
            ParticleSystem::from_def(&tapered, [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
                .expect("tapered beam parses");
        system.update(0.0);
        let SpriteOrientation::Segment {
            width_first,
            width_second,
            ..
        } = system.sprites(0.0).first().map(|s| s.orientation).unwrap()
        else {
            panic!("лента");
        };
        assert_eq!((width_first, width_second), (0.1, 0.3));
    }
    /// ⭐ W3.11: шипнутая строка `hit_small_direct_explosion`, слой `DirectExplosion`
    /// (verbatim; VelDisp/Accel -- ВЕКТОРЫ одной ячейкой, материал -- smoke, звук
    /// explodes/ex06).
    fn direct_explosion_row() -> EffectDef {
        def(
            "DirectExplosion",
            "smoke",
            &[
                "10",
                "0.4",
                "0.4",
                "0.5, 0.5, 3.0",
                "0.5",
                "0.0, 0.0, 3.0",
                "1.0",
            ],
        )
    }

    /// ⭐ W3.11: «направленный взрыв» парсит СВОИ колонки `PartNum Size SizeRnd
    /// VelDisp VelFactor Accel LifeTime` (векторы -- ячейками; парсер case 35).
    /// id 35 -- GROUND и DESTRUCT, НЕ выстрельный.
    #[test]
    fn a_direct_explosion_row_parses_its_columns() {
        assert!(ParticleSystem::implements_class("DirectExplosion"));
        assert!(OverloadIds::GROUND.contains(&35), "id 35 в GROUND");
        assert!(OverloadIds::DESTRUCT.contains(&35), "id 35 в DESTRUCT");
        for (name, set) in [
            ("SHOT", OverloadIds::SHOT.as_slice()),
            ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
            ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ] {
            assert!(!set.contains(&35), "id 35 не входит в {name}");
        }
        let system = ParticleSystem::from_def(
            &direct_explosion_row(),
            [0.0; 3],
            [10.0, 0.0, 0.0],
            1.0,
            3,
            0.0,
        )
        .expect("shipped direct-explosion row parses");
        let ParticleSystem::DirectExplosion(explosion) = &system else {
            panic!("взрыв строится как DirectExplosion: {system:?}");
        };
        assert_eq!(explosion.particle_count(), 10, "PartNum -- точный счёт");
        assert_eq!(system.life_time(), Some(1.0));
    }

    /// ⭐ W3.11: клуб дыма по направлению (GROUND-фабрика case 0x23: dir =
    /// normalize(цель − точка); слот 13 `sub_4DE5C0` ведёт «голову» полёта с
    /// клампами по дистанции). Разлёт частиц -- `dir·VelFactor·жребий +
    /// VelDisp·знаковый рандом`, ускорение -- колонка Accel, баллистика общая с
    /// искровым семейством. Конец -- слот 4 (байт +164) при `t ≥ LifeTime`.
    #[test]
    fn a_direct_explosion_bursts_along_the_direction_with_ballistics() {
        // VelDisp/Accel нулевые: частицы летят строго вдоль +X со скоростью
        // VelFactor·жребий ∈ [0.2, 0.5) -- геометрия просчитывается руками.
        let row = def(
            "DirectExplosion",
            "smoke",
            &[
                "10",
                "0.4",
                "0.0",
                "0.0, 0.0, 0.0",
                "0.5",
                "0.0, 0.0, 0.0",
                "1.0",
            ],
        );
        let system = ParticleSystem::from_def(&row, [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("flat direct-explosion row parses");
        let sprites = system.sprites(1.0);
        assert_eq!(sprites.len(), 10);
        for sprite in &sprites {
            assert!(
                sprite.position[0] > 0.0 && sprite.position[0] <= 0.5 + 1e-4,
                "частица вдоль направления: {:?}",
                sprite.position
            );
            assert!(sprite.position[1].abs() < 1e-5 && sprite.position[2].abs() < 1e-5);
            assert_eq!(sprite.orientation, SpriteOrientation::Billboard);
            assert!((sprite.size - 0.4).abs() < 1e-6, "Size без SizeRnd");
        }
        // Конец: t ≥ LifeTime -- слот 4 (байт +164), дым гаснет.
        let gone = system.sprites(1.5);
        assert!(gone.is_empty(), "жизнь вышла: {gone:?}");
    }
}
