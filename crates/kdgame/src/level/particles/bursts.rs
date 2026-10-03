//! Системы частиц: кольцо дыма взрыва, пятна, вспышка, прямые искры, дым выстрела, мясо.

use super::*;

/// `ExplosionSmokeRing` (id 13) -- расширяющееся кольцо взрыва. Колонки (`sub_4D7FE0`):
/// `SizeBegin SizeRange LifeTime`.
///
/// Глазная доводка 26.09, раунд 2 (тик `sub_4D90A0` прочитан): ЧЕТЫРЕ частицы стоят
/// в ЧЕТЫРЁХ СТОРОНАХ СВЕТА от центра -- (+R,0), (0,+R), (−R,0), (0,−R) -- и разлетаются
/// наружу с радиусом `R(t) = SizeBegin + SizeRange·√t` ([ДИЗ] `fsqrt(v4)·this[29] +
/// this[28]`, позиция буфера +0/+44/+88/+132); цвет -- серый фейд `0.7·(1 − t/LifeTime)`
/// во все четыре канала. Текстура `grenade_ring.tga` -- ОДНОКАДРОВОЕ кольцо на весь кадр
/// ([ДАН] bbox 20..114 из 128), четвертование атласа было ошибкой 10.09 и читалось
/// «квадратами». Точка у оригинала -- точечный конвейер; размер квада порта -- [ВЫВ]:
/// половина радиуса (соседние сегменты 1.41·R -- перекрываются в толстое кольцо).
#[derive(Clone, Debug, PartialEq)]
pub struct ExplosionSmokeRingSystem {
    pub(super) size_begin: f32,
    pub(super) size_range: f32,
    /// Колонка `LifeTime` -- длительность эффекта.
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    /// Литерал `4` из `sub_4D7FE0` (кардинальные сегменты).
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
            count: 4,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        // Глазная доводка 26.09, раунд 2 (тик `sub_4E2680` + bbox-слот `sub_4E09E0`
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
            count: 4,
            uv,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let now = now.min(self.life_time);
        let half_square = 0.5 * now * now;
        // Глазная доводка 10.09: затухание `1 - progress` и один квадрант атласа --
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
            count: 6,
        }
    }

    pub fn update(&mut self, _now: f32) {}

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        // Глазная доводка 26.09, раунд 2 (тик `sub_4EAFC0` прочитан): (1) размер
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
    pub(super) direction: [f32; 3],
    pub(super) seq_num: u32,
    pub(super) vel_disp: [f32; 3],
    /// ⚠️ [ВЫВ] колонки `LifeTime` у класса нет; искры живут секунду (жизнь частицы).
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    pub(super) particles: Vec<Ballistic>,
    pub(super) rng: Rng,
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

    pub(super) fn spawn(&mut self, now: f32) -> Ballistic {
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
    pub(super) direction: [f32; 2],
    pub(super) acceleration: [f32; 3],
    pub(super) slow_vel: [f32; 3],
    pub(super) fast_vel: [f32; 3],
    pub(super) slow_size_vel: f32,
    pub(super) fast_size_vel: f32,
    pub(super) start_size: f32,
    /// Колонка `LifeTime` (`this+36` у `sub_4EB700`) -- ею живут и снимаются частицы.
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    pub(super) particles: Vec<Ballistic>,
    pub(super) rng: Rng,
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
    pub(super) size_begin: f32,
    pub(super) size_end: f32,
    pub(super) life_time: f32,
    pub(super) frequency: f32,
    pub(super) origin: [f32; 3],
    /// Начало отсчёта эффекта: первый тик (`this[37]`, «одноразовый `start`» §5 п.1).
    pub(super) started_at: Option<f32>,
    /// Сколько капель уже рождено -- `N = (t - start) * Frequency` считается накоплением.
    pub(super) born: usize,
    pub(super) drops: Vec<Ballistic>,
    pub(super) rng: Rng,
}

/// Константы ctor `sub_4EFBC0` -- разброс начальной скорости капли и гравитация.
pub(super) const MEAT_DROP_SPEED: f32 = 10.0;

pub(super) const MEAT_GRAVITY: f32 = 6.0;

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
