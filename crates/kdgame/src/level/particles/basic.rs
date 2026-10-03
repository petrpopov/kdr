//! Системы частиц: выбор, огонь, дым, светлячки, баллистика, искры.

use super::*;

/// One layer of the selection ring. Stateless beyond its parameters and its centre: the whole ring
/// is a function of `(centre, now)`, which is why it needs no per-particle storage the way fire and
/// smoke do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectionSystem {
    pub(super) params: SelectionParams,
    pub(super) origin: [f32; 3],
}

impl SelectionSystem {
    #[must_use]
    pub const fn new(params: SelectionParams, origin: [f32; 3]) -> Self {
        Self { params, origin }
    }

    /// Override the ring's radius. The original's `SetEffect` (slot 24, `sub_449A90`)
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

/// `FireEffect`, the only warm effect in the shipped set.
#[derive(Clone, Debug, PartialEq)]
pub struct FireSystem {
    pub(super) params: FireParams,
    pub(super) origin: [f32; 3],
    pub(super) particles: Vec<Particle>,
    pub(super) rng: Rng,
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
    pub(super) fn spawn(&mut self, now: f32, spread: f32, uv: [f32; 4]) -> Particle {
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
    pub(super) params: SmokeParams,
    pub(super) origin: [f32; 3],
    pub(super) particles: Vec<Particle>,
    pub(super) rng: Rng,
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
    pub(super) fn spawn(&mut self, now: f32, spread: f32, uv: [f32; 4]) -> Particle {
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
pub(super) struct Firefly {
    pub(super) angles: [f32; 3],
    pub(super) rates: [f32; 3],
    pub(super) radius: f32,
    pub(super) size: f32,
}

/// `FlyEffect` -- `firefly`. No births, no deaths, no colour change.
#[derive(Clone, Debug, PartialEq)]
pub struct FlySystem {
    pub(super) origin: [f32; 3],
    pub(super) flies: Vec<Firefly>,
    pub(super) last_update: f32,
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
// KDR-48, шаг 3: классы боевых эффектов (`docs/audit/2026-09-09-kdr48-effect-classes-and-tech-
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
pub(super) struct Ballistic {
    pub(super) birth: f32,
    pub(super) life: f32,
    pub(super) velocity: [f32; 3],
    pub(super) acceleration: [f32; 3],
    pub(super) size_at_birth: f32,
    /// Скорость роста размера, единиц размера в секунду (`SlowSizeVel/FastSizeVel` фонтана).
    pub(super) size_vel: f32,
    pub(super) uv: [f32; 4],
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
    pub(super) fn from_def(def: &EffectDef, count: SparkleCount) -> Option<Self> {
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
    pub(super) params: SparkleParams,
    pub(super) origin: [f32; 3],
    pub(super) particles: Vec<Ballistic>,
    pub(super) rng: Rng,
    /// Длительность эффекта = колонка `LifeTime` -- по её исчерпании эффект закончился.
    pub(super) duration: f32,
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
    pub(super) fn spawn(&mut self, now: f32, spread: f32, uv: [f32; 4]) -> Ballistic {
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
