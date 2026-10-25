//! Системы частиц: выбор, огонь, дым, светлячки, баллистика, искры.

use super::*;
use crate::core::consts::BYTE_CHANNEL_MAX;

/// Вклад синуса фазы в угол кольца выбора: `fmod((sinf(phase) * 0.37 + t) * AngVel, 2*pi)`
/// ({ДИЗ} `SelectionEffect`, vtable `0x68B898`); не даёт точкам вращаться жёстким колесом.
const SELECTION_PHASE_WOBBLE: f32 = 0.37;

/// Размах пульсации яркости кольца выбора: `(int)(sinf(phase) * 55.0 + 200.0)` ({ДИЗ}
/// `SelectionEffect`, vtable `0x68B898`).
const SELECTION_PULSE_AMPLITUDE: f32 = 55.0;

/// Средняя яркость кольца выбора (байт канала): `... + 200.0`, см. [`SELECTION_PULSE_AMPLITUDE`].
const SELECTION_PULSE_BASE: f32 = 200.0;

/// Число частиц огня на единицу `density`: `density * 50 + 10` (`FireEffect`, ctor `sub_4D6D30`,
/// колонки `MaxPartNum` у класса нет). Источник формулы в доке [`FireParams`].
const FIRE_PARTS_PER_DENSITY: f32 = 50.0;

/// Прибавка к числу частиц огня: `density * 50 + 10`, см. [`FIRE_PARTS_PER_DENSITY`].
const FIRE_COUNT_BASE: f32 = 10.0;

/// Прибавка к числу частиц дыма: `MaxPartNum * density + 10` (`SmokeEffect`/`HeavySmokeEffect`,
/// тип `0x4D4910`); источник числа не выяснен.
const SMOKE_COUNT_BASE: f32 = 10.0;

/// Прибавка к числу светлячков: `MaxPartNum * density + 2` (`FlyEffect`); источник числа не выяснен.
const FLY_COUNT_BASE: f32 = 2.0;

/// Разброс `k` при `start()`: время жизни и скорость вверх `k*rand01 + (1-k)` берут почти весь
/// диапазон (`0.01..1`), чтобы система не пульсировала синхронно (`FireEffect` `sub_4D75B0`,
/// `SmokeEffect`).
const START_SPREAD: f32 = 0.99;

/// Разброс `k` при перерождении частицы (`0.3..1`): `sub_4D71E0` огня и обновление дыма.
const RESPAWN_SPREAD: f32 = 0.7;

/// Доля зелёного в цвете огня: `R = a, G = 0.7a, B = 0.5a` (`FireEffect`, `R:G:B = 1 : 0.7 : 0.5`).
const FIRE_GREEN_SHARE: f32 = 0.7;

/// Доля синего в цвете огня, см. [`FIRE_GREEN_SHARE`].
const FIRE_BLUE_SHARE: f32 = 0.5;

/// Ширина жребия радиальной скорости дыма: `0.8..1.0` от `Vel.x` (`sub_4D4EA0` / `sub_4D4CA0`).
const SMOKE_RADIAL_SPAN: f32 = 0.2;

/// Нижняя граница того же жребия, см. [`SMOKE_RADIAL_SPAN`].
const SMOKE_RADIAL_FLOOR: f32 = 0.8;

/// Порог `rand()` для знака скорости светлячка: `rand() > 0x4000` — примерно половина случаев
/// (`FlyEffect`); источник числа не выяснен.
const FLY_SIGN_THRESHOLD: u32 = 0x4000;

/// Множитель G/B (и A у гранаты) в цвете `GrenadeEffect`/`ExplosionSmokeEffect`: R = v, G = B = 0.7v
/// ({ПСК sub_4D9270}, {ПСК sub_4D8F00}).
const SPARKLE_TINT: f32 = 0.7;

/// Один слой кольца выбора. Кроме параметров и центра состояния нет: всё кольцо — функция `(centre, now)`, поэтому по-частичного хранилища, как у огня и дыма, ему не нужно.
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

    /// Переопределяет радиус кольца. `SetEffect` оригинала (слот 24, `sub_449A90`) задаёт размер кольца по СУЩНОСТИ — `max(0.5, 0.4·extent)`, а не по строке таблицы, так что кольцо техники заметно больше, чем у человека, и обходит корпус. `Radius=0.5` таблицы — пол для размера человека; вызывающий, знающий габарит владельца, зовёт это после `from_def`.
    pub const fn set_radius(&mut self, radius: f32) {
        self.params.radius = radius;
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
        // `4*pi/N`: точки обходят круг ДВАЖДЫ, так что индекс `i` и индекс `i + N/2` ложатся на один базовый угол и различаются только `AngDelta`. См. док типа — это {ВЫВ}.
        let step = 2.0 * std::f32::consts::TAU / (count as f32);
        (0..count)
            .map(|index| {
                let phase = (index as f32) * step;
                let delta = if index % 2 == 1 {
                    self.params.ang_delta
                } else {
                    0.0
                };
                // `fmod((sinf(phase) * 0.37 + t) * AngVel, 2*pi)` — слагаемое `sin` не даёт точкам вращаться как одному жёсткому колесу.
                let angle = (phase
                    + delta
                    + ((phase.sin() * SELECTION_PHASE_WOBBLE + now) * self.params.ang_vel))
                    .rem_euclid(std::f32::consts::TAU);
                // `(int)(sinf(phase) * 55.0 + 200.0)` во все три канала — серый, а оранжевый берётся из текстуры.
                let level = ((angle.sin() * SELECTION_PULSE_AMPLITUDE + SELECTION_PULSE_BASE)
                    as u32)
                    .min(255) as f32
                    / BYTE_CHANNEL_MAX;
                ParticleSprite {
                    position: [
                        self.origin[0] + angle.cos() * self.params.radius,
                        self.origin[1] + angle.sin() * self.params.radius,
                        // Кольцо ГОРИЗОНТАЛЬНО: ось вращения `(0, 0, 1)`, а центр стоит на полметра выше собственной точки тела.
                        self.origin[2] + 0.5,
                    ],
                    size: self.params.small_size.max(self.params.large_size),
                    color: [level, level, level, 1.0],
                    // Один спрайт, а не атлас 2×2: поставочные текстуры 16×16 с одной точкой ({ДАН} `ReadyEffects/Selection/selection.tga`).
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::Billboard,
                }
            })
            .collect()
    }
}

/// `FireEffect` — единственный тёплый эффект в поставке.
#[derive(Clone, Debug, PartialEq)]
pub struct FireSystem {
    pub(super) params: FireParams,
    pub(super) origin: [f32; 3],
    pub(super) particles: Vec<Particle>,
    pub(super) rng: Rng,
}

impl FireSystem {
    /// Создаёт систему и сразу её наполняет, как `start()` оригинала: без этого у частиц вообще нет прямоугольника UV.
    ///
    /// `density` — глобальный множитель качества эффектов движка; `now` — часы уровня.
    #[must_use]
    pub fn new(params: FireParams, origin: [f32; 3], density: f32, seed: u32, now: f32) -> Self {
        let count = particle_count(FIRE_PARTS_PER_DENSITY, density, FIRE_COUNT_BASE);
        let mut system = Self {
            params,
            origin,
            particles: Vec::with_capacity(count),
            rng: Rng::new(seed),
        };
        for _ in 0..count {
            // `start()` разбрасывает начальные времена жизни почти по всему диапазону (множитель 0.01..1), чтобы система не пульсировала синхронно; перерождение берёт 0.3..1.
            let uv = atlas_quadrant(&mut system.rng);
            let particle = system.spawn(now, START_SPREAD, uv);
            system.particles.push(particle);
        }
        system
    }

    /// `sub_4D7420`. `spread` — `k` оригинала: время жизни и скорость вверх получаются как `k*rand01 + (1-k)` от своего параметра.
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

    /// `sub_4D71E0`. Продвигает каждую частицу до `now`, перерождая на месте, когда жизнь вышла.
    pub fn update(&mut self, now: f32) {
        for index in 0..self.particles.len() {
            let mut age = now - self.particles[index].birth;
            if age > self.particles[index].life {
                let uv = self.particles[index].uv;
                self.particles[index] = self.spawn(now, RESPAWN_SPREAD, uv);
                age = 0.0;
            }
            let _ = age;
        }
    }

    /// Спрайты для рисования в порядке буфера: оригинал не сортирует, а его аддитивное смешивание делает порядок безразличным.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let mut out = Vec::new();
        self.sprites_into(now, &mut out);
        out
    }

    /// Дописывает спрайты в `out`, не заводя свой вектор (проход частиц гоняет один буфер на все системы).
    pub fn sprites_into(&self, now: f32, out: &mut Vec<ParticleSprite>) {
        out.extend(self.particles.iter().map(|particle| {
            let age = (now - particle.birth).max(0.0);
            // Позиция: origin + v*age. Ускорения у огня нет вовсе.
            let position = [
                particle.velocity[0].mul_add(age, self.origin[0]),
                particle.velocity[1].mul_add(age, self.origin[1]),
                particle.velocity[2].mul_add(age, self.origin[2]),
            ];
            // Яркость линейно падает от полной до нуля за собственную жизнь частицы.
            let fade = if particle.life > 0.0 {
                ((particle.life - age) / particle.life).clamp(0.0, 1.0)
            } else {
                0.0
            };
            ParticleSprite {
                position,
                // Обновление переписывает размер из полей эффекта каждый кадр, так что случайный размер при рождении живёт лишь один кадр — воспроизведено, не исправлено.
                size: self.params.size_range.mul_add(age, self.params.size_begin),
                // Единственный тёплый цвет: R = a, G = 0.7a, B = 0.5a, alpha = a. Материал `src_alpha one`, так что гаснет дважды и читается как горячее ядро.
                color: [fade, fade * FIRE_GREEN_SHARE, fade * FIRE_BLUE_SHARE, fade],
                uv: particle.uv,
                orientation: SpriteOrientation::Billboard,
            }
        }));
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }
}

/// `SmokeEffect` и `HeavySmokeEffect`.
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
        let count = particle_count(params.max_part_num, density, SMOKE_COUNT_BASE);
        let mut system = Self {
            params,
            origin,
            particles: Vec::with_capacity(count),
            rng: Rng::new(seed),
        };
        for _ in 0..count {
            let uv = atlas_quadrant(&mut system.rng);
            let particle = system.spawn(now, START_SPREAD, uv);
            system.particles.push(particle);
        }
        system
    }

    /// `sub_4D4EA0` / `sub_4D4CA0`. Разброс при рождении считается и сохраняется точно как у оригинала, а затем перезаписывается первым обновлением — см. заголовок модуля.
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
        // 0.8..1.0 от `Vel.x` — а `Vel.y` действительно не читается никогда.
        let radial = self
            .rng
            .unit()
            .mul_add(SMOKE_RADIAL_SPAN, SMOKE_RADIAL_FLOOR)
            * self.params.velocity[0];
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
                self.particles[index] = self.spawn(now, RESPAWN_SPREAD, uv);
            }
        }
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let mut out = Vec::new();
        self.sprites_into(now, &mut out);
        out
    }

    /// Дописывает спрайты в `out`, не заводя свой вектор (проход частиц гоняет один буфер на все системы).
    pub fn sprites_into(&self, now: f32, out: &mut Vec<ParticleSprite>) {
        out.extend(self.particles.iter().map(|particle| {
            let age = (now - particle.birth).max(0.0);
            let half_square = 0.5 * age * age;
            // Аналитическая баллистика: p0 + v*t + a*t^2/2, считается от НАЧАЛА каждый кадр, поэтому разброс при рождении не виден.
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
                // Ровный серый: каждый канал и альфа несут одно значение.
                color: [fade, fade, fade, fade],
                uv: particle.uv,
                orientation: SpriteOrientation::Billboard,
            }
        }));
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }
}

/// Один светлячок: три угла, вращающиеся с тремя скоростями, и общий радиус.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Firefly {
    pub(super) angles: [f32; 3],
    pub(super) rates: [f32; 3],
    pub(super) radius: f32,
    pub(super) size: f32,
}

/// `FlyEffect` — `firefly`. Ни рождений, ни смертей, ни смены цвета.
#[derive(Clone, Debug, PartialEq)]
pub struct FlySystem {
    pub(super) origin: [f32; 3],
    pub(super) flies: Vec<Firefly>,
    pub(super) last_update: f32,
}

impl FlySystem {
    #[must_use]
    pub fn new(params: FlyParams, origin: [f32; 3], density: f32, seed: u32, now: f32) -> Self {
        let count = particle_count(params.max_part_num, density, FLY_COUNT_BASE);
        let mut rng = Rng::new(seed);
        let flies = (0..count)
            .map(|_| {
                let size = params.size_rnd.mul_add(rng.unit(), params.size);
                let radius = params.radius_range.mul_add(rng.unit(), params.min_radius);
                let angles = [rng.angle(), rng.angle(), rng.angle()];
                // Каждая скорость — её пол плюс до 2 рад/с, затем примерно в половине случаев случайный знак — рой вращается в обе стороны.
                let rate = |floor: f32, rng: &mut Rng| {
                    let magnitude = (rng.unit() * 2.0) + floor;
                    if rng.next_u15() > FLY_SIGN_THRESHOLD {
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

    /// `sub_4D4740`. Интегрирует три угла по дельте кадра и заворачивает, как `fmodf(angle + rate*dt, 2*pi)` оригинала.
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

    /// Рой. Радиус — `R * sin(az)`, он ЗНАКОВЫЙ: проходит через ноль и уходит в минус, так что светлячок пересекает центр, а не облетает его. Вместе с аддитивным материалом это и есть всё «мерцание»: цвет оригинал не меняет никогда.
    #[must_use]
    pub fn sprites(&self) -> Vec<ParticleSprite> {
        let mut out = Vec::new();
        self.sprites_into(&mut out);
        out
    }

    /// Дописывает спрайты в `out`, не заводя свой вектор (проход частиц гоняет один буфер на все системы).
    pub fn sprites_into(&self, out: &mut Vec<ParticleSprite>) {
        out.extend(self.flies.iter().map(|fly| {
            let radius = fly.radius * fly.angles[2].sin();
            ParticleSprite {
                position: [
                    radius.mul_add(fly.angles[1].cos(), self.origin[0]),
                    radius.mul_add(fly.angles[1].sin(), self.origin[1]),
                    radius.mul_add(fly.angles[0].sin(), self.origin[2]),
                ],
                size: fly.size,
                color: [1.0, 1.0, 1.0, 1.0],
                // Светлячки используют всю текстуру, а не квадрант атласа.
                uv: [0.0, 0.0, 1.0, 1.0],
                orientation: SpriteOrientation::Billboard,
            }
        }));
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.flies.len()
    }
}

// Классы боевых эффектов: восемь законов движения + трассер-линия + декаль; все РАЗОВЫЕ, в отличие от четырёх статических классов выше: у каждого есть `duration` (колонка `LifeTime`), по исчерпании которой [`super::effects::ParticleEffect`] объявляет эффект законченным. Разбираются позиционно, как старые классы: параметры таблицы ложатся на фиксированные слоты ctor'а (слот `k` таблицы = поле `a5[7+k]` парсера `sub_4CAFC0`; строка материала занимает первые семь dword'ов).

/// Одна баллистическая частица: `p(t) = origin + v*t + a*t²/2`, размер растёт линейно. В отличие от [`Particle`] выше несёт ускорение и не перерождается.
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

/// Сколько частиц заводит класс. `SparkleEffect`/`BombSparkles` называют точное `PartNum` ({ДИЗ} `sub_4D8520`/`sub_4DA210`: `v7 = a5[17]`, массив частиц ровно `v7` штук, density НЕ множит); у `GrenadeEffect` и `ExplosionSmokeEffect` колонки `PartNum` нет, и они считают из глобального density: `a2*8.0 + 1.0` (`sub_4D8240`) и `a2*4.0 + 1.0` (`sub_4D7D00`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SparkleCount {
    Fixed(f32),
    PerDensity { per: f32, base: f32 },
}

/// Закон роста и окраски одного из классов искрового семейства — у них РАЗНЫЕ update'ы.
///
/// {ПСК sub_4D9400} `SparkleEffect`: размер `SizeBegin + SizeRange*age`, серое затухание на ВСЮ `LifeTime` эффекта (отдельной жизни у частицы нет).
/// {ПСК sub_4D9270} `GrenadeEffect`: размер `SizeBegin + SizeRange*sqrt(age)`, цвет R=v, G=B=A=0.7v.
/// {ПСК sub_4D8F00} `ExplosionSmokeEffect`: размер `SizeBegin + SizeRange*sqrt(age)`, цвет R=A=v, G=B=0.7v.
/// `BombSparkles` (`sub_4DA790`, шлейф из десяти квадов) порт всё ещё считает по закону `SparkleEffect`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SparkleKind {
    Sparkle,
    Grenade,
    ExplosionSmoke,
}

/// Параметры искрового класса. Колонки (`sub_4D8520`): `Vel Accel SizeBegin SizeRnd SizeRange LifeTime [PartNum] [bFull]` — один набор у `SparkleEffect` (4), `BombSparkles` (3), `GrenadeEffect` (2) и `ExplosionSmokeEffect` (12); четыре ctor'а различаются лишь тем, откуда берётся число частиц (см. [`SparkleCount`]), и z-сдвигом фабрики (+0.2 у `GrenadeEffect`, +0.8 у `ExplosionSmokeEffect` — сдвиг делает [`super::effects::EffectManager`](crate::level::effects::EffectManager)).
///
/// {ВЫВ} Закон движения. Тела update'ов этих классов не прочитаны по байтам; порт следует СТРУКТУРЕ данных — векторные `Vel`/`Accel` (`Vel=60, 60, 60` при `Accel=-8, -8, -10` в `hit_huge_g_explosion` — амплитуды разлёта и торможение, а не направления) — и аналитической баллистике, общей для семейства. `bFull` не читается вовсе: не решено.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SparkleParams {
    pub velocity: [f32; 3],
    pub acceleration: [f32; 3],
    pub size_begin: f32,
    pub size_rnd: f32,
    pub size_range: f32,
    pub life_time: f32,
    pub count: SparkleCount,
    pub kind: SparkleKind,
}

impl SparkleParams {
    pub(super) fn from_def(
        def: &EffectDef,
        count: SparkleCount,
        kind: SparkleKind,
    ) -> Option<Self> {
        Some(Self {
            velocity: vector_param(def, 0)?,
            acceleration: vector_param(def, 1)?,
            size_begin: def.param(2)?,
            size_rnd: def.param(3)?,
            size_range: def.param(4)?,
            life_time: def.param(5)?,
            count,
            kind,
        })
    }
}

/// Искры, осколки и дымовой шар взрыва — один закон для четырёх id (см. [`SparkleParams`]).
#[derive(Clone, Debug, PartialEq)]
pub struct SparkleSystem {
    pub(super) params: SparkleParams,
    pub(super) origin: [f32; 3],
    pub(super) particles: Vec<Ballistic>,
    pub(super) rng: Rng,
    /// Длительность эффекта = колонка `LifeTime`; по её исчерпании эффект закончен.
    pub(super) duration: f32,
}

impl SparkleSystem {
    #[must_use]
    pub fn new(params: SparkleParams, origin: [f32; 3], density: f32, seed: u32, now: f32) -> Self {
        let count = match params.count {
            SparkleCount::Fixed(part_num) => (part_num.max(0.0) as usize).min(MAX_SYSTEM_PARTICLES),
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
            // {ПСК sub_4D9D70} кадр на всю текстуру (шесть вершин пишут 0/1), без квадранта атласа; жизнь частицы = вся `LifeTime` эффекта (`age < LifeTime` в update'ах семейства).
            let particle = system.spawn(now, 0.0, FULL_UV);
            system.particles.push(particle);
        }
        system
    }

    /// {ВЫВ} разлёт: скорость каждой оси — знаковый рандом на амплитуде колонки, ускорение — точно колонка, жизнь — доля `LifeTime` (тот же разброс `k`, что у огня/дыма).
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
                // Затухание идёт по `LifeTime` ЭФФЕКТА, не по частице: `(LifeTime - age) * 255 / LifeTime` в каждом update'е семейства.
                let fade = if self.params.life_time > 0.0 {
                    ((self.params.life_time - age) / self.params.life_time).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (size, color) = match self.params.kind {
                    SparkleKind::Sparkle => (
                        self.params.size_begin + self.params.size_range * age,
                        [fade; 4],
                    ),
                    SparkleKind::Grenade => (
                        self.params.size_begin + self.params.size_range * age.sqrt(),
                        [
                            fade,
                            SPARKLE_TINT * fade,
                            SPARKLE_TINT * fade,
                            SPARKLE_TINT * fade,
                        ],
                    ),
                    SparkleKind::ExplosionSmoke => (
                        self.params.size_begin + self.params.size_range * age.sqrt(),
                        [fade, SPARKLE_TINT * fade, SPARKLE_TINT * fade, fade],
                    ),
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
                    size,
                    color,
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
