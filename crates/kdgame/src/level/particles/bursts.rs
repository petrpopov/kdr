//! Системы частиц: кольцо дыма взрыва, пятна, вспышка, прямые искры, дым выстрела, мясо.

use super::*;

/// Начальная серость кольца дыма взрыва: фейд `0.7·(1 − t/LifeTime)` во все каналы
/// ({ДИЗ sub_4D90A0}).
const SMOKE_RING_GRAY: f32 = 0.7;

/// Доля жизни пятна-волны, которую оно остаётся белым: первые 40 % ({ПСК sub_4E2680}).
const WAVE_WHITE_SHARE: f32 = 0.4;

/// Крутизна серого фейда пятна-волны после белой фазы: `(1 − t/life)·1.667` ({ПСК sub_4E2680}).
const WAVE_FADE_GAIN: f32 = 1.666_667;

/// Число квадов растущего пятна: ctor заводит 4 частицы (`this+8 = 4`, `sub_4DF850`).
const UPSIZING_PARTICLES: usize = 4;

/// Вертикальный разнос квадов растущего пятна на индекс. {ВЫВ} порт: чтобы четыре квада струи
/// не сливались в один.
const UPSIZING_STACK_STEP: f32 = 0.01;

/// Число частиц вспышки: литерал ctor'а `this+8 = 6` (`sub_4EA0B0`).
const FLASH_PARTICLES: usize = 6;

/// Потолок длины хвоста искры `DirectSparkles`. Порт: защита от битой колонки `PartNum`.
const DIRECT_SPARKS_MAX_TRAIL: u32 = 256;

/// Шаг квадов хвоста искры во времени: `age/PartNum · 0.3 · j` ({ПСК sub_4DBD20}).
const DIRECT_SPARKS_TRAIL_STEP: f32 = 0.3;

/// Скорость усыхания квада хвоста: размер `(LifeTime − 0.8·t_j) · масштаб` ({ПСК sub_4DBD20}).
const DIRECT_SPARKS_SHRINK: f32 = 0.8;

/// Зерно жребия кадров капель `MeatEffect`. Порт: детерминированное зерно, у оригинала общий `rand()`.
const MEAT_RNG_SEED: u32 = 0x5EED_0001;

/// `ExplosionSmokeRing` (id 13) — расширяющееся кольцо взрыва. Колонки (`sub_4D7FE0`): `SizeBegin SizeRange LifeTime`.
///
/// Тик `sub_4D90A0` прочитан: ОДИН плоский ромб на земле, вершины в сторонах света — (+R,0), (0,+R), (−R,0), (0,−R) от центра, радиус `R(t) = SizeBegin + SizeRange·√t` ({ДИЗ} `fsqrt(v4)·this[29] + this[28]`); UV углов квада пишет `sub_4D9B80`; цвет — серый фейд `0.7·(1 − t/LifeTime)` во все четыре канала. `grenade_ring.tga` — ОДНОКАДРОВОЕ кольцо на весь кадр. Мировые единицы, камерного множителя нет.
#[derive(Clone, Debug, PartialEq)]
pub struct ExplosionSmokeRingSystem {
    pub(super) size_begin: f32,
    pub(super) size_range: f32,
    /// Колонка `LifeTime` — длительность эффекта.
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    /// Спрайтов в кадре: один ромб (четыре ВЕРШИНЫ `sub_4D7FE0`, не четыре частицы).
    pub(super) count: usize,
}

impl ExplosionSmokeRingSystem {
    #[must_use]
    pub fn new(size_begin: f32, size_range: f32, life_time: f32, origin: [f32; 3]) -> Self {
        Self {
            size_begin,
            size_range,
            life_time,
            origin,
            count: 1,
        }
    }

    /// Радиус кольца `SizeBegin + SizeRange·√t` — тестовый шов.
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
        let gray = SMOKE_RING_GRAY * (1.0 - t / self.life_time.max(f32::EPSILON));
        // {ПСК sub_4D90A0, sub_4D9B80} ОДИН плоский ромб на земле: четыре вершины в сторонах света на расстоянии `R` от центра, UV углов квада; прежние четыре билборда по половине радиуса были другой формой.
        vec![ParticleSprite {
            position: self.origin,
            size: radius,
            color: [gray; 4],
            uv: [0.0, 0.0, 1.0, 1.0],
            orientation: SpriteOrientation::GroundDiamond,
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.count
    }
}

/// `WaveSpot` (6) / `WaveSpot2` (42) — расширяющееся «пятно-волна». Колонки (`sub_4DFE00`: `this+25 = a5[7]`, `this+29 = a5[9]`): `StartSize SizeVel LifeTime`.
///
/// {ПСК sub_4E17A0} один квад плашмя на земле: шесть вершин в `(x±s, y±s)` на высоте центра, `s` = `StartSize + SizeVel·t` ({ПСК sub_4E2680}) в мировых единицах, без камерного множителя.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveSpotSystem {
    pub(super) start_size: f32,
    pub(super) size_vel: f32,
    /// Колонка `LifeTime`.
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    pub(super) count: usize,
}

impl WaveSpotSystem {
    #[must_use]
    pub fn new(start_size: f32, size_vel: f32, life_time: f32, origin: [f32; 3]) -> Self {
        Self {
            start_size,
            size_vel,
            life_time,
            origin,
            count: 1,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        // Тик `sub_4E2680` и bbox-слот `sub_4E09E0` прочитаны: ЧЕТЫРЕ частицы стоят по СТОРОНАМ СВЕТА (±R,0)/(0,±R) и разлетаются наружу, радиус `R = StartSize + SizeVel·t` (ЛИНЕЙНО, не по прогрессу); цвет — БЕЛЫЙ первые 40% жизни, затем серый фейд `(1 − t/life)·1.667·255/255` до нуля к концу. Текстура однокадровая на весь кадр ({ДАН}; четвертование было ошибкой). Размер квада — {ВЫВ}: половина радиуса.
        let t = now.min(self.life_time).max(0.0);
        let radius = self.size_vel.mul_add(t, self.start_size);
        let gray = if t < self.life_time * WAVE_WHITE_SHARE {
            1.0
        } else {
            ((self.life_time - t) * WAVE_FADE_GAIN / self.life_time.max(f32::EPSILON))
                .clamp(0.0, 1.0)
        };
        // {ПСК sub_4E17A0} ОДИН квад: шесть вершин в `(x±s, y±s)` вокруг центра на высоте центра (плашмя на земле), `s` = `+0x68` = размер `StartSize + SizeVel*t` БЕЗ камерного множителя. Прежние четыре билборда по половине радиуса были другой формой.
        vec![ParticleSprite {
            position: self.origin,
            size: radius,
            color: [gray; 4],
            uv: [0.0, 0.0, 1.0, 1.0],
            orientation: SpriteOrientation::GroundFlat,
        }]
    }

    pub fn particle_count(&self) -> usize {
        self.count
    }
}

/// `OneUpsizingSpot` (18) / `TwoUpsizingSpot` (19) — растущее пятно, один ctor `sub_4DF850` на оба пресета (различаются только vtable). Колонки (`this+33 = a5[7]`, `this+34 = a5[8]`, `this+32 = a5[12]`): `StartVel Accel WidthFirst WidthSecond WidthVel LifeTime`.
///
/// {ВЫВ} Данные (`flash_gasjet`, `flash_*_flame`) читаются как вертикальная струя: скалярная скорость `StartVel` против торможения `Accel` по z, ширина растёт на `WidthVel` в секунду. ctor заводит 4 частицы (`this+8 = 4`); чем `Two` отличается от `One`, кроме vtable, — не решено, порт рисует их одинаково.
#[derive(Clone, Debug, PartialEq)]
pub struct UpsizingSpotSystem {
    pub(super) start_vel: f32,
    pub(super) accel: f32,
    pub(super) width_first: f32,
    pub(super) width_vel: f32,
    /// Колонка `LifeTime`.
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    pub(super) count: usize,
    /// Квадрант атласа (жребий `start()`).
    pub(super) uv: [f32; 4],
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
            count: UPSIZING_PARTICLES,
            uv,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let now = now.min(self.life_time);
        let half_square = 0.5 * now * now;
        // Затухание `1 - progress` и один квадрант атласа: полная текстура показывала все четыре тайла разом.
        let progress = if self.life_time > 0.0 {
            (now / self.life_time).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let brightness = 1.0 - progress;
        (0..self.count)
            .map(|index| ParticleSprite {
                // {ВЫВ} четыре квада разнесены по вертикали на пройденный путь, чтобы струя читалась.
                position: [
                    self.origin[0],
                    self.origin[1],
                    self.start_vel.mul_add(now, self.origin[2])
                        + self.accel * half_square
                        + index as f32 * UPSIZING_STACK_STEP,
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

/// `FlashEffect` (29) / `MultiTexFlashEffect` (32) — вспышка взрыва. Один ctor `sub_4EA0B0` (мультитекс — перезапись vtable + байт `this+41`). Колонки (`this+25 = a3[7]`, `this+26 = a3[8]`, `this+23 = a3[9]`, `this+22 = a3[10]`): `SizeBegin SizeEnd SwitchTime LifeTime`. Число частиц — литерал `6` ctor'а (`this+8 = 6`).
///
/// {ВЫВ} Закон размера (`SizeBegin` до `SwitchTime`, затем `SizeEnd`) и затухание яркости за `LifeTime` прочитаны по именам колонок и поставочным значениям (`SizeBegin=6.4, SizeEnd=0.1, SwitchTime=0.6, LifeTime=1.9` у `hit_large_g_explosion`), не по телу update'а. Мультитекс-флаг в порте означает полный квад текстуры вместо одного квадранта атласа.
#[derive(Clone, Debug, PartialEq)]
pub struct FlashSystem {
    pub(super) size_begin: f32,
    pub(super) size_end: f32,
    pub(super) switch_time: f32,
    /// Колонка `LifeTime` (`this+22` у `sub_4EA0B0`).
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    pub(super) multi_tex: bool,
    pub(super) count: usize,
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
            count: FLASH_PARTICLES,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        // Тик `sub_4EAFC0` прочитан: (1) размер ЛИНЕЙНО сжимается `SizeBegin → SizeEnd` за `SwitchTime` и остаётся SizeEnd (`(SizeEnd−SizeBegin)·t/SwitchTime + SizeBegin`), с компенсацией камерного множителя прохода; (2) цвет БЕЛЫЙ до `SwitchTime`, затем фейд `1 − (t−switch)/(life−switch)`; (3) текстура ОДНОКАДРОВАЯ на весь кадр ({ДАН} `flash.tga` bbox 41..86 — центральная вспышка; четвертование и цикл кадров были ошибкой), мультитекс — тоже полный кадр.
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

/// `DirectSparkles` (id 20) — искры с хвостом по направлению. ctor `sub_4DB560(from, dir)`; направление считает ФАБРИКА (`sub_49CE60` case 20): `(to - from) / |to - from|`, нормализованная разность двух точек.
///
/// Колонки (ячейки таблицы, {ПСК sub_4DB560}): `SeqNum PartNum VelDisp VelFactor Accel SizeBegin SizeRnd LifeTime`. ⚠️ Имена обманывают: `SeqNum` — ЧИСЛО ИСКР (`this+39`), `PartNum` — число квадов в хвосте каждой искры (`this+38`); кадров текстуры у класса нет — каждый квад рисует ВСЮ текстуру (`sub_4DC170` пишет UV 0/1). Прежняя полоска `1/SeqNum` шириной давала прямоугольники с яркими краями.
///
/// Искра ({ПСК sub_4DBF50}): скорость `dir * VelFactor + VelDisp * (1 - 2*rand)` по осям, ускорение `Accel`, масштаб размера `SizeBegin + rand*SizeRnd`. Кадр ({ПСК sub_4DBD20}, пока `age < LifeTime`): квад хвоста `j` стоит в `t_j = max(0, age - age/PartNum * 0.3 * j)` (`p0 + v*t_j + a*t_j^2/2`), его размер `(LifeTime - 0.8*t_j) * масштаб`; голова (`j = 0`) белая, остальные серые `(LifeTime - age)/LifeTime` во все четыре канала.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectSparklesSystem {
    pub(super) trail: u32,
    pub(super) acceleration: [f32; 3],
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    pub(super) birth: f32,
    pub(super) sparks: Vec<Spark>,
}

/// Одна искра `DirectSparkles`: скорость и масштаб размера, брошенные при рождении.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spark {
    velocity: [f32; 3],
    size_scale: f32,
}

/// Колонки `DirectSparkles`, разобранные из строки таблицы.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectSparklesParams {
    pub sparks: u32,
    pub trail: u32,
    pub vel_disp: [f32; 3],
    pub vel_factor: f32,
    pub acceleration: [f32; 3],
    pub size_begin: f32,
    pub size_rnd: f32,
    pub life_time: f32,
}

impl DirectSparklesSystem {
    #[must_use]
    pub fn new(
        direction: [f32; 3],
        params: DirectSparklesParams,
        origin: [f32; 3],
        seed: u32,
        now: f32,
    ) -> Self {
        let mut rng = Rng::new(seed);
        let count = (params.sparks as usize).min(MAX_SYSTEM_PARTICLES);
        let sparks = (0..count)
            .map(|_| {
                let r = [rng.signed_unit(), rng.signed_unit(), rng.signed_unit()];
                Spark {
                    velocity: [
                        direction[0].mul_add(params.vel_factor, params.vel_disp[0] * r[0]),
                        direction[1].mul_add(params.vel_factor, params.vel_disp[1] * r[1]),
                        direction[2].mul_add(params.vel_factor, params.vel_disp[2] * r[2]),
                    ],
                    size_scale: rng.unit().mul_add(params.size_rnd, params.size_begin),
                }
            })
            .collect();
        Self {
            trail: params.trail.clamp(1, DIRECT_SPARKS_MAX_TRAIL),
            acceleration: params.acceleration,
            life_time: params.life_time,
            origin,
            birth: now,
            sparks,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let age = (now - self.birth).max(0.0);
        if age >= self.life_time {
            return Vec::new();
        }
        let grey = ((self.life_time - age) / self.life_time).clamp(0.0, 1.0);
        let step = age / self.trail as f32 * DIRECT_SPARKS_TRAIL_STEP;
        let mut sprites = Vec::with_capacity(self.sparks.len() * self.trail as usize);
        for spark in &self.sparks {
            for j in 0..self.trail {
                let t = (age - step * j as f32).max(0.0);
                let half_square = 0.5 * t * t;
                sprites.push(ParticleSprite {
                    position: [
                        self.acceleration[0]
                            .mul_add(half_square, spark.velocity[0].mul_add(t, self.origin[0])),
                        self.acceleration[1]
                            .mul_add(half_square, spark.velocity[1].mul_add(t, self.origin[1])),
                        self.acceleration[2]
                            .mul_add(half_square, spark.velocity[2].mul_add(t, self.origin[2])),
                    ],
                    size: (self.life_time - DIRECT_SPARKS_SHRINK * t) * spark.size_scale,
                    color: if j == 0 { [1.0; 4] } else { [grey; 4] },
                    uv: FULL_UV,
                    orientation: SpriteOrientation::Billboard,
                });
            }
        }
        sprites
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.sparks.len() * self.trail as usize
    }
}

/// `ShootSmokeEffect` (id 26) — фонтан в точке попадания (кровь = материал `hit_blood2`). ctor
/// `sub_4EB700(from, to, params)`:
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
/// Колонки: `PartNum StartSize SlowSizeVel FastSizeVel SlowVel FastVel Accel LifeTime`. {ДАН}
/// `hit_small_blood`: `PartNum=8 StartSize=0.01 ... SlowVel=0.4, 0.4, 0.3 FastVel=3.0, 3.0, 0.8
/// Accel=-0.8, -0.8, -2.0 LifeTime=0.4`. Нулевая проекция (`to == from`, как у одноточечных вызовов
/// порта) даёт вертикальный фонтан (защита от деления на ноль, которой у оригинала нет).
#[derive(Clone, Debug, PartialEq)]
pub struct ShootSmokeSystem {
    /// Горизонтальная проекция направления, нормализованная (`this+27..29` ctor'а).
    pub(super) direction: [f32; 2],
    pub(super) acceleration: [f32; 3],
    pub(super) slow_vel: [f32; 3],
    pub(super) fast_vel: [f32; 3],
    pub(super) slow_size_vel: f32,
    pub(super) fast_size_vel: f32,
    pub(super) start_size: f32,
    /// Колонка `LifeTime` (`this+36` у `sub_4EB700`) — ею живут и снимаются частицы.
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    pub(super) particles: Vec<Ballistic>,
    pub(super) rng: Rng,
}

impl ShootSmokeSystem {
    // Восемь скаляров ctor'а `sub_4EB700` — позиционные слоты таблицы; группировать их значило бы переизобретать раскладку, снятую с присваиваний.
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
        // Горизонтальная проекция направления, нормализованная; нулевая — вертикальный фонтан.
        let horizontal = [direction[0], direction[1]];
        let length = (horizontal[0] * horizontal[0] + horizontal[1] * horizontal[1]).sqrt();
        let direction = if length > DIRECTION_EPSILON {
            [horizontal[0] / length, horizontal[1] / length]
        } else {
            [0.0, 0.0]
        };
        let count = (part_num as usize).min(MAX_SYSTEM_PARTICLES);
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
            // {ПСК sub_4EC2F0} кадр на ВСЮ текстуру (шесть вершин пишут 0/1), без случайного квадранта: у `hit_blood.tga` четверть кадра давала бы прямоугольники с непрозрачными краями.
            let particle = system.spawn(now, FULL_UV);
            system.particles.push(particle);
        }
        system
    }

    pub(super) fn spawn(&mut self, now: f32, uv: [f32; 4]) -> Ballistic {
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
        // Жизнь частиц ctor не рандомит — их снимает общий `LifeTime` эффекта (см. `sprites`), поэтому частица хранит бесконечную собственную.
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
                    // {ПСК sub_4EC190} серый `(1 - age/LifeTime) * 255` во все четыре канала, альфу тоже: капля гаснет вместе с жизнью эффекта.
                    color: [fade_of(age, life_time); 4],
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

/// Серое затухание `1 - age/life`, зажатое в `0..=1`; нулевая жизнь даёт 0.
fn fade_of(age: f32, life: f32) -> f32 {
    if life > 0.0 {
        (1.0 - age / life).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Путь одного из кусков `MeatEffect`: полилиния «время → позиция», которую оригинал считает
/// гранатным полётом `sub_40DA40` от жертвы вдоль случайного луча ({ДИЗ 0x4EFBC0}: трейсер
/// `sub_4ECE50`, переоформленный в `_GrenadeTracer`, потолок времени `2.0`). Считает сцена
/// (ей нужна геометрия уровня), эффект только читает.
#[derive(Clone, Debug, PartialEq)]
pub struct MeatTrack {
    /// `(время, позиция)` узлов; `nodes[0]` — точка вылета.
    pub nodes: Vec<(f32, [f32; 3])>,
}

impl MeatTrack {
    /// Время последнего узла — то, что `sub_4EFBC0` кладёт в `+60` пути ({ДИЗ}: больший из последних времён двух списков узлов).
    #[must_use]
    pub fn duration(&self) -> f32 {
        self.nodes.last().map_or(0.0, |&(time, _)| time)
    }

    /// `sub_440100`: линейная выборка полилинии; за концом — последний узел.
    #[must_use]
    pub fn position_at(&self, time: f32) -> [f32; 3] {
        let Some(&(first_time, first)) = self.nodes.first() else {
            return [0.0; 3];
        };
        if time <= first_time {
            return first;
        }
        for pair in self.nodes.windows(2) {
            let (t0, p0) = pair[0];
            let (t1, p1) = pair[1];
            if time <= t1 {
                let span = t1 - t0;
                let k = if span > 0.0 { (time - t0) / span } else { 1.0 };
                return [
                    (p1[0] - p0[0]).mul_add(k, p0[0]),
                    (p1[1] - p0[1]).mul_add(k, p0[1]),
                    (p1[2] - p0[2]).mul_add(k, p0[2]),
                ];
            }
        }
        self.nodes.last().map_or([0.0; 3], |&(_, point)| point)
    }
}

/// Скорость падения капли `MeatEffect`: вектор `(0, 0, -1.5)` у каждой частицы ({ДИЗ 0x4F0930}: `v44 = -1077936128` = `-1.5f`, остальное нули). Ни разброса, ни ускорения у капли нет — разлёт даёт путь куска.
pub(super) const MEAT_DROP_FALL_SPEED: f32 = 1.5;

/// Раскладка кадра `fresh_meat.tga` 2x2 ({ДИЗ 0x4F0D00}: `switch (частица+64)` пишет углы `0/0.5/1`): кадр 0 — верхняя левая четверть, 1 — верхняя правая, 2 — нижняя левая, 3 — нижняя правая.
fn meat_frame_uv(frame: u32) -> [f32; 4] {
    let (u0, v0) = match frame % 4 {
        0 => (0.0, 0.0),
        1 => (0.5, 0.0),
        2 => (0.0, 0.5),
        _ => (0.5, 0.5),
    };
    [u0, v0, u0 + 0.5, v0 + 0.5]
}

/// `MeatEffect` (id 43) — летящие куски тела с кровавым следом; ctor `sub_4EFBC0(ent, from, to, params, 10.0f, 6.0f)`.
///
/// У оригинала ПЯТНАДЦАТЬ кусков (слоты по 64 байта, `head`, `hand`, `hand`, `meat01..`): каждый летит по своему пути ([`MeatTrack`], гранатная парабола от жертвы вдоль луча, длина `(rand + 0.5) * 6`) и вращается моделью `.skin`. Порт рисует ТОЛЬКО след капель; модели кусков не нарисованы (ОТСТУПЛЕНИЕ: эффектам порта нет доступа к скин-пассу).
///
/// Тик (`sub_4F0930`): пока идёт время эффекта (`this+38` = самый длинный путь), на каждый живой путь рождается `floor((t - last) * Frequency)` капель в ТЕКУЩЕЙ точке пути, рождения размазаны равномерно между прошлым тиком и этим. Размер капли линейно от `SizeBegin` к `SizeEnd` ЗА ЖИЗНЬ (ctor берёт ПОЛОВИНЫ колонок: `this+25 = a5[7] * 0.5`), падение `(0, 0, -1.5)`, цвет — серая яркость `(1 - age/life)` на четырёх каналах, случайный кадр из четырёх (`(int)(rand01 * 4.0)`).
#[derive(Clone, Debug, PartialEq)]
pub struct MeatSystem {
    pub(super) size_begin: f32,
    pub(super) size_end: f32,
    /// Колонка `LifeTime` — жизнь КАПЛИ (`this+27`), а не эффекта.
    pub(super) life_time: f32,
    /// Колонка `Frequency` — целая (`(float)*(int*)(this+28)`).
    pub(super) frequency: f32,
    pub(super) tracks: Vec<MeatTrack>,
    /// Начало эффекта: первый тик (`this+37`).
    pub(super) started_at: Option<f32>,
    /// Время прошлого рождения капель (`this+29`).
    pub(super) last_spawn: f32,
    pub(super) drops: Vec<MeatDrop>,
    pub(super) rng: Rng,
}

/// Капля `BloodParticle`: точка рождения, момент и кадр.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MeatDrop {
    pub(super) birth: f32,
    pub(super) origin: [f32; 3],
    pub(super) frame: u32,
}

impl MeatSystem {
    #[must_use]
    pub fn new(size_begin: f32, size_end: f32, life_time: f32, frequency: f32) -> Self {
        Self {
            // ctor берёт ПОЛОВИНЫ обеих колонок (`this+25 = a5[7] * 0.5`).
            size_begin: size_begin * 0.5,
            size_end: size_end * 0.5,
            life_time,
            frequency: frequency.trunc(),
            tracks: Vec::new(),
            started_at: None,
            last_spawn: 0.0,
            drops: Vec::new(),
            rng: Rng::new(MEAT_RNG_SEED),
        }
    }

    /// Пути кусков; без них эффект пуст и кончается сразу.
    pub fn set_tracks(&mut self, tracks: Vec<MeatTrack>) {
        self.tracks = tracks;
    }

    /// Длительность эффекта: самый длинный путь (`this+38`).
    #[must_use]
    pub fn duration(&self) -> f32 {
        self.tracks
            .iter()
            .map(MeatTrack::duration)
            .fold(0.0, f32::max)
    }

    /// Закончился, когда время вышло И список капель пуст (`this+184`).
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        self.started_at
            .is_some_and(|start| now - start > self.duration())
            && self.drops.is_empty()
    }

    pub fn update(&mut self, now: f32) {
        let start = *self.started_at.get_or_insert_with(|| {
            self.last_spawn = now;
            now
        });
        // Просроченные капли удаляются в том же тике (`sub_4F0930`, второй цикл).
        let life = self.life_time;
        self.drops.retain(|drop| now - drop.birth < life);
        let elapsed = now - start;
        if elapsed >= self.duration() {
            return;
        }
        let due = ((now - self.last_spawn) * self.frequency).floor().max(0.0) as usize;
        if due == 0 {
            return;
        }
        let step = (now - self.last_spawn) / due as f32;
        for index in 0..self.tracks.len() {
            // Путь, чьё время вышло, больше капель не даёт (`byte +56`).
            if elapsed > self.tracks[index].duration() {
                continue;
            }
            let origin = self.tracks[index].position_at(elapsed);
            for k in 1..=due {
                let frame = (self.rng.unit() * ATLAS_QUADRANTS) as u32;
                self.drops.push(MeatDrop {
                    birth: (k as f32).mul_add(step, self.last_spawn),
                    origin,
                    frame,
                });
            }
        }
        self.last_spawn = now;
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        self.drops
            .iter()
            .filter(|drop| now - drop.birth < self.life_time)
            .map(|drop| {
                let age = (now - drop.birth).max(0.0);
                let progress = if self.life_time > 0.0 {
                    (age / self.life_time).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                ParticleSprite {
                    position: [
                        drop.origin[0],
                        drop.origin[1],
                        (-MEAT_DROP_FALL_SPEED).mul_add(age, drop.origin[2]),
                    ],
                    // `(end - begin) * age / life + begin`: размер доходит до SizeEnd к концу жизни капли.
                    size: (self.size_end - self.size_begin).mul_add(progress, self.size_begin),
                    // Серая яркость `(1 - age/life) * 255` во все четыре канала.
                    color: [1.0 - progress; 4],
                    uv: meat_frame_uv(drop.frame),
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
