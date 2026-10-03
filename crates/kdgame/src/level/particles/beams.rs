//! Системы частиц: летящий цилиндр, молния, плазменный луч, прямой взрыв, трассер модели, метки.

use super::*;

/// W3.11: `FlyCylinderEffect` (id 44) -- «летающий цилиндр» энергетического щита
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
    pub(super) radius: f32,
    /// `Height` (ctor +6C).
    pub(super) height: f32,
    /// `TailPartNum` -- точек хвоста на эмиттер (ctor +80).
    pub(super) tail: usize,
    /// `PartSize` (ctor +78).
    pub(super) part_size: f32,
    /// `PartDeltat` -- шаг записи хвоста (ctor +74).
    pub(super) part_deltat: f32,
    /// `Color` (ctor +C0..+C8), альфа -- 1.
    pub(super) color: [f32; 4],
    pub(super) origin: [f32; 3],
    pub(super) emitters: Vec<FlyEmitter>,
    /// Живая точка каждого хвоста (кольцевой буфер последних позиций).
    pub(super) trails: Vec<Vec<[f32; 3]>>,
    /// Старт -- слот 10 ПЕРВЫМ тиком: до него ни эмиттеров, ни хвостов не видно.
    pub(super) started: bool,
    pub(super) rng: Rng,
}

/// Один эмиттер «летающего цилиндра»: летает по стенке, отражаясь от дна и крышки.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FlyEmitter {
    pub(super) angle: f32,
    pub(super) height: f32,
    /// `±(VelH·(1+rand01·0.2))` (слот 10).
    pub(super) vertical: f32,
    /// `±(VelAlpha·(1+rand01·0.3))`, рад/с.
    pub(super) angular: f32,
    /// Часы последней записи хвоста.
    pub(super) last_sample: f32,
    pub(super) position: [f32; 3],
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

/// W3.11: `LightningEffect` (id 37) -- «молния» электровинтовки (система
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
    pub(super) branches: usize,
    /// Счёт сегментов `(int)(dist/SegmentLength)` (ctor +A0).
    pub(super) segments: usize,
    /// `Width` -- полуширина сегмента (ctor +98).
    pub(super) width: f32,
    /// `LifeTime` (ctor +90).
    pub(super) life_time: f32,
    pub(super) from: [f32; 3],
    /// `dir = normalize(to − from)` (слот 10 → +A8).
    pub(super) dir: [f32; 3],
    /// `SegmentLength` -- шаг точек вдоль прямой (слот 10).
    pub(super) step: f32,
    /// Текущие точки ветвей (джиттер тика поверх прямой базы слота 10).
    pub(super) points: Vec<[f32; 3]>,
    /// Старт-часы (слот 10, первым тиком). `None` -- ветви не построены.
    pub(super) started_at: Option<f32>,
    pub(super) rng: Rng,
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

/// W3.11: `PlasmaBeamEffect` (id 36) -- «плазменный луч» (система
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
    pub(super) width_source: f32,
    /// `WidthTarget` -- полуширина у цели (ctor +90).
    pub(super) width_target: f32,
    /// `LifeTime` (ctor +88).
    pub(super) life_time: f32,
    pub(super) from: [f32; 3],
    pub(super) to: [f32; 3],
    /// `normalize(to − from)` (слот 10 → +152).
    pub(super) dir: [f32; 3],
    /// Старт-часы (слот 10, первым тиком). `None` -- ленты ещё нет.
    pub(super) started_at: Option<f32>,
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

/// W3.11: `DirectExplosion` (id 35) -- «направленный взрыв» (система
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
    pub(super) particles: Vec<ExplosionPuff>,
    /// `Accel` -- вектор одной ячейки.
    pub(super) acceleration: [f32; 3],
    /// `LifeTime`.
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
}

/// Один клуб `DirectExplosion`: баллистика общего искрового закона.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ExplosionPuff {
    pub(super) birth: f32,
    pub(super) life: f32,
    pub(super) velocity: [f32; 3],
    pub(super) size: f32,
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

/// W3.5/W3.6: `TracerLineModel` (id 38) / `TracerParabolaModel` (id 39) --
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
    pub(super) skeleton: String,
    /// Соседняя колонка: СКИН модели (`what_is.skin`).
    pub(super) skin: String,
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт` (слот 1, x/y; z у дуги -- с поправкой ½·g·t²).
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor`.
    pub(super) flight_time: f32,
    /// `Gravitation` (только id 39; 0 у линейного 38).
    pub(super) gravity: f32,
    /// Старт-часы (слот 10 `sub_4E6910` -- только записывает время).
    pub(super) started_at: Option<f32>,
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
    pub(super) fn parse(value: &str) -> Option<Self> {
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
    pub(super) radius: f32,
    pub(super) kind: MarkKind,
    pub(super) color: [f32; 3],
    /// Колонка `LifeTime`; `None` -- декаль вечна ([ДАН] `hit_small_sparks`:
    /// `Radius=0.05    dmark` -- жизни нет).
    pub(super) life_time: Option<f32>,
    pub(super) origin: [f32; 3],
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

    /// Кадр под жребий: `frames[roll % count]` по списку ячейки. Симптом владельца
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
