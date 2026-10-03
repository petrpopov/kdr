//! Общее для частиц: генератор случайных, спрайт, ориентация, параметры огня/дыма/мухи/выбора.

use super::*;

/// The original's C runtime `rand()`, reproduced so a port capture is deterministic and a test can
/// state an exact expected value. MSVC's generator: a 32-bit LCG whose output is bits 16..30.
///
/// Reproducing the ORIGINAL's exact stream would be meaningless (it depends on how many times the
/// whole game called `rand()` beforehand), so this is not a fidelity claim -- it is the same cheap
/// generator with an explicit, per-system seed, which keeps every test and every capture stable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng(pub(super) u32);

impl Rng {
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// `rand()`: an integer in `0..=32767`.
    pub(super) fn next_u15(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.0 >> 16) & 0x7FFF
    }

    /// `rand() * 0.000030517578` -- the original's own spelling of `rand()/32768`, in `[0,1)`.
    pub(super) fn unit(&mut self) -> f32 {
        self.next_u15() as f32 * 0.000_030_517_578
    }

    /// `1.0 - rand() * 0.000061035156` -- the original's spelling of a signed unit, in `(-1,1]`.
    pub(super) fn signed_unit(&mut self) -> f32 {
        1.0 - self.next_u15() as f32 * 0.000_061_035_156
    }

    /// A full turn of phase. The decompiler lost the multiplier at the `cosf`/`sinf` call sites in
    /// the spawn helpers, but `FireEffect`'s `start()` (`sub_4D75B0`) spells it out as
    /// `rand01 * 2*pi`, and all four spawners share that shape.
    pub(super) fn angle(&mut self) -> f32 {
        self.unit() * std::f32::consts::TAU
    }
}

/// How a particle's quad is oriented in the world.
///
/// Шаг 3 (декали): у всего, что рисовали четыре старых класса, квад
/// билбордный — camera right/up (`0x4D7860` и соседи). `MarkEffect` (id 31) — декаль,
/// лежащая НА ЗЕМЛЕ: его квад строится из базиса плоскости земли (`right = +X`,
/// `up = +Y`), а не из камеры.
///
/// Тело рендера `LineEffect` ПРОЧИТАНО (`sub_4DE0F0`, слот 2 vtable `0x68B41C`): квад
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
    /// W3.7: плоский диск ⟂ `axis` (`TailCircleEffect`, слот 11 `sub_4E58D0`):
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
    /// Базис квада, см. [`SpriteOrientation`]. Билборд по умолчанию — все четыре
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
pub const SPRITE_SCALE: f32 = crate::level::halo::SIZE_SCALE;

/// Picks one quadrant of a 2x2 atlas: `switch ((int)(rand01 * 4.0))` in every system's `start()`.
pub(super) fn atlas_quadrant(rng: &mut Rng) -> [f32; 4] {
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
pub(super) fn particle_count(max_part_num: f32, density: f32, base: f32) -> usize {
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
    pub(super) fn from_def(def: &EffectDef) -> Option<Self> {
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
    pub(super) fn from_def(def: &EffectDef) -> Option<Self> {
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
    pub(super) fn from_def(def: &EffectDef) -> Option<Self> {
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
    pub(super) fn from_def(def: &EffectDef) -> Option<Self> {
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
pub(super) fn vector_param(def: &EffectDef, index: usize) -> Option<[f32; 3]> {
    let cell = def.params.get(index)?;
    let mut values = cell.split(',').map(|part| part.trim().parse::<f32>());
    let x = values.next()?.ok()?;
    let y = values.next()?.ok()?;
    let z = values.next()?.ok()?;
    (x.is_finite() && y.is_finite() && z.is_finite()).then_some([x, y, z])
}

/// One live particle of a spawning system (fire and smoke). Fireflies have their own state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Particle {
    pub(super) birth: f32,
    pub(super) life: f32,
    pub(super) velocity: [f32; 3],
    pub(super) size_at_birth: f32,
    pub(super) uv: [f32; 4],
}
