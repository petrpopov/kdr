//! Системы частиц: летящий цилиндр, молния, плазменный луч, прямой взрыв, трассер модели, метки.

use super::*;

/// Прибавка к числу эмиттеров «летающего цилиндра»: `(int)(density·MaxPartNum + 5)`
/// ({ДИЗ sub_4D2A50}, база `dword_68B200` = 5).
const FLY_CYLINDER_COUNT_BASE: f32 = 5.0;

/// Разброс вертикальной скорости эмиттера цилиндра: `±(VelH·(1+rand01·0.2))` ({ДИЗ sub_4D5090}).
const FLY_CYLINDER_VERTICAL_SPREAD: f32 = 0.2;

/// Разброс угловой скорости эмиттера цилиндра: `±(VelAlpha·(1+rand01·0.3))` ({ДИЗ sub_4D5090}).
const FLY_CYLINDER_ANGULAR_SPREAD: f32 = 0.3;

/// Амплитуда ежетикового дрожания точек молнии: `база + (1−2·rand01)·0.3` по каждой оси
/// ({ДИЗ sub_4DE3F0}).
const LIGHTNING_JITTER: f32 = 0.3;

/// Доля жизни молнии до начала затухания: серый фейд идёт последние 35 % ({ДИЗ sub_4DE3F0}).
const LIGHTNING_FADE_START: f32 = 0.65;

/// Доля жизни молнии, за которую серый спадает до нуля: `(L−t)/(0.35·L)` ({ДИЗ sub_4DE3F0}).
const LIGHTNING_FADE_SHARE: f32 = 0.35;

/// Подъём декали `blood` над точкой: `z + 0.1` ({ДИЗ sub_49CE60} case 31, ветка `blood`).
const BLOOD_MARK_LIFT: f32 = 0.1;

/// `FlyCylinderEffect` (id 44) — «летающий цилиндр» щита (`spc_shield`/`spc_advanced_shield`;
/// LONG_LIVED). Разведка (ctor `sub_4D2A50`, тик `sub_4D4190`, старт `sub_4D5090`; vtable
/// `0x68B1B0`; фабрика `sub_49EA10` case 0x2C):
///
/// * `sub_4CAFC0` case 44: `Radius Height MaxPartNum TailPartNum PartSize VelH VelAlpha PartDeltat
///   Color`;
/// * `sub_4D2A50`: эмиттеров `(int)(density·MaxPartNum + 5)` (база dword_68B200=5), буферы
///   `(TailPartNum+1)·счёт` по 12 байт;
/// * слот 10 `sub_4D5090`: угол `rand01·2π`, высота `rand01·Height`, вертикальная скорость
///   `±(VelH·(1+rand01·0.2))`, угловая `±(VelAlpha·(1+rand01·0.3))`;
/// * слот 1 `sub_4D4190`: позиция `origin + (cos·Radius, sin·Radius, height)`; отскок от `[0,
///   Height]` ЗЕРКАЛОМ (`height > Height && vel > 0` → `vel = −vel`, `height = 2·Height − height`;
///   `fmod(height, 2·Height)`); хвост — точки каждые `PartDeltat`, до `TailPartNum`; слот 4 =
///   `sub_43D2D0` — `return 0`.
///
/// {ВЫВ} Закон хвоста упрощён: история позиций с шагом `PartDeltat`; отскоки и положение верны,
/// затухание частиц хвоста нет.
#[derive(Clone, Debug, PartialEq)]
pub struct FlyCylinderSystem {
    pub(super) radius: f32,
    pub(super) height: f32,
    /// `TailPartNum` — точек хвоста на эмиттер (ctor +80).
    pub(super) tail: usize,
    pub(super) part_size: f32,
    /// `PartDeltat` — шаг записи хвоста (ctor +74).
    pub(super) part_deltat: f32,
    pub(super) color: [f32; 4],
    pub(super) origin: [f32; 3],
    pub(super) emitters: Vec<FlyEmitter>,
    /// Живая точка каждого хвоста (кольцевой буфер последних позиций).
    pub(super) trails: Vec<std::collections::VecDeque<[f32; 3]>>,
    /// Старт — слот 10 ПЕРВЫМ тиком: до него ни эмиттеров, ни хвостов не видно.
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
        let count = (max_part_num * density + FLY_CYLINDER_COUNT_BASE) as i64 as usize;
        let mut rng = Rng::new(seed);
        let emitters = (0..count)
            .map(|_| {
                let angle = rng.angle();
                let start_height = rng.unit() * height;
                let vertical = vel_h
                    * (1.0 + rng.unit() * FLY_CYLINDER_VERTICAL_SPREAD)
                    * if rng.unit() > 0.5 { 1.0 } else { -1.0 };
                let angular = vel_alpha
                    * (1.0 + rng.unit() * FLY_CYLINDER_ANGULAR_SPREAD)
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
            trails: vec![std::collections::VecDeque::new(); count],
            started: false,
            rng,
        }
    }

    /// Счёт эмиттеров `(int)(density·MaxPartNum + 5)` — шов тестов.
    #[must_use]
    #[cfg(test)]
    pub fn emitter_count(&self) -> usize {
        self.emitters.len()
    }

    /// Тик `sub_4D4190`: полёт по стенке цилиндра с зеркальными отскоками от `[0, Height]` и запись хвоста каждые `PartDeltat`.
    pub fn update(&mut self, now: f32) {
        self.started = true;
        for (emitter, trail) in &mut self.emitters.iter_mut().zip(&mut self.trails) {
            if emitter.last_sample.is_nan() {
                emitter.last_sample = now;
                trail.clear();
                trail.push_back(emitter.position);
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
                trail.push_back(emitter.position);
                if trail.len() > self.tail {
                    trail.pop_front();
                }
            }
            let _ = &mut self.rng;
        }
    }

    /// Хвост и голова каждого эмиттера: билборды `PartSize` цвета `Color` (альфа 1), плюс живая голова.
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

/// `LightningEffect` (id 37) — «молния» электровинтовки (`trace_lightning`). Разведка (ctor
/// `sub_4DC780`, `sub_4DC780` снят дизассемблером; vtable `0x68B47C`; фабрика SHOT `sub_49F010`
/// case 0x25 — БЕЗ ветки полёта: «мгновенный прилёт»):
///
/// * `sub_4CAFC0` case 37: `BranchNum SegmentLength Width LifeTime`; ctor: счёт сегментов
///   `(int)(dist/SegmentLength)`, точек `BranchNum·счёт`, буферы по 12 байт;
/// * слот 10 `sub_4DE830`: ВСЕ ветви стартуют ОДИНАКОВОЙ ПРЯМОЙ `from + dir·dist·(j+1)/счёт`;
/// * слот 1 `sub_4DE3F0`: КАЖДАЯ точка ежетиково джиттерится `(1−2·rand01)·0.3` по каждой оси;
///   последние 35 % жизни — серый фейд `(L−t)/(0.35·L)·255` во все каналы; слот 4 `sub_4A1FD0`:
///   байт +192 при `t ≥ LifeTime`.
///
/// {ВЫВ} Слот 12 (`sub_4DDC10`) не декомпилируется: ветви рисуются `SpriteOrientation::Segment`
/// (полуширина = Width, как `LineEffect`); полоса/UV оригинала не сняты.
#[derive(Clone, Debug, PartialEq)]
pub struct LightningSystem {
    pub(super) branches: usize,
    pub(super) segments: usize,
    /// `Width` — полуширина сегмента (ctor +98).
    pub(super) width: f32,
    pub(super) life_time: f32,
    pub(super) from: [f32; 3],
    /// `dir = normalize(to − from)` (слот 10 → +A8).
    pub(super) dir: [f32; 3],
    /// Шаг точек вдоль прямой = `dist / счёт` (слот 10: `dir·dist·(j+1)/счёт`), последняя точка ложится на цель.
    pub(super) step: f32,
    /// Прямая база ветвей (буфер `+58` оригинала, слот 10): тик её не меняет.
    pub(super) base: Vec<[f32; 3]>,
    /// Текущие точки ветвей = база + джиттер этого тика (буфер `+54`, из него строится лента).
    pub(super) points: Vec<[f32; 3]>,
    /// Старт-часы (слот 10, первым тиком); `None` — ветви не построены.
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
            step: distance / segments.max(1) as f32,
            base: Vec::new(),
            points: Vec::new(),
            started_at: None,
            rng: Rng::new(seed),
        }
    }

    /// Всего точек ветвей `BranchNum·счёт` (ctor +18) — шов тестов.
    #[must_use]
    #[cfg(test)]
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
        if self.base.is_empty() {
            // Слот 10: точка(i, j) = from + dir·dist·(j+1)/счёт — прямая база; последняя точка = цель.
            self.base.reserve(self.branches * self.segments);
            for _ in 0..self.branches {
                for j in 0..self.segments {
                    let along = (j + 1) as f32 * self.step;
                    self.base.push([
                        self.from[0] + self.dir[0] * along,
                        self.from[1] + self.dir[1] * along,
                        self.from[2] + self.dir[2] * along,
                    ]);
                }
            }
            self.points.clone_from(&self.base);
        }
        // Тик `sub_4DE3F0`: ПЕРЕЗАПИСЬ `точка = база + (1−2·rand01)·0.3` по трём осям (читает `+58`, пишет `+54`): шум не копится, ломаная остаётся вокруг прямой.
        for (point, base) in self.points.iter_mut().zip(&self.base) {
            point[0] = base[0] + self.rng.signed_unit() * LIGHTNING_JITTER;
            point[1] = base[1] + self.rng.signed_unit() * LIGHTNING_JITTER;
            point[2] = base[2] + self.rng.signed_unit() * LIGHTNING_JITTER;
        }
    }

    /// Ветви-ломаные: сегменты `from→p0→p1→…` каждой ветви (полуширина Width); цвет — серый фейд последних 35 % жизни.
    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let Some(start) = self.started_at else {
            return Vec::new();
        };
        let elapsed = now - start;
        if elapsed >= self.life_time || self.points.is_empty() {
            return Vec::new();
        }
        let gray = if elapsed > self.life_time * LIGHTNING_FADE_START {
            ((self.life_time - elapsed) / (self.life_time * LIGHTNING_FADE_SHARE)).clamp(0.0, 1.0)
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
                let chord = (dx * dx + dy * dy + dz * dz).sqrt();
                // Лента идёт ВДОЛЬ своего звена, а не вдоль общей прямой: иначе излом рассыпается на параллельные обрубки.
                let axis = if chord > f32::EPSILON {
                    [dx / chord, dy / chord, dz / chord]
                } else {
                    self.dir
                };
                sprites.push(ParticleSprite {
                    position: mid,
                    size: (dx * dx + dy * dy + dz * dz).sqrt(),
                    color,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    orientation: SpriteOrientation::Segment {
                        axis,
                        length: chord,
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

/// `PlasmaBeamEffect` (id 36) — «плазменный луч» (`trace_plasma_beam`). Разведка (ctor
/// `sub_4DCEE0`, `sub_4DCEE0` снят дизассемблером; vtable `0x68B44C`; фабрика SHOT `sub_49F010`
/// case 0x24 — БЕЗ ветки полёта):
///
/// * `sub_4CAFC0` case 36: `WidthSource WidthTarget LifeTime`; слот 10 `sub_4DEC70`: `dir =
///   normalize(to − from)`, вершины ленты с UV (`+140·0.5`); слот 1 `sub_4DE750`: `elapsed ≥
///   LifeTime` — байт +176; слот 4 `sub_4DDD90`: `return байт +176`;
/// * draw `sub_4DE270` (слот 2 через `sub_4DE270(this)`): ОДНА лента from→to, поперечина
///   `cross(dir, ось камеры)·WidthSource` — камера-фейсинг.
///
/// {ВЫВ} Камера-фейсинг не воспроизводится: `SpriteOrientation::Segment` с мировым up
/// (`particle_pass`, как `LineEffect`); полуширины `WidthSource`/`WidthTarget` и длина верны.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlasmaBeamSystem {
    /// `WidthSource` — полуширина у стрелка (ctor +94).
    pub(super) width_source: f32,
    /// `WidthTarget` — полуширина у цели (ctor +90).
    pub(super) width_target: f32,
    pub(super) life_time: f32,
    pub(super) from: [f32; 3],
    pub(super) to: [f32; 3],
    /// `normalize(to − from)` (слот 10 → +152).
    pub(super) dir: [f32; 3],
    /// Старт-часы (слот 10, первым тиком); `None` — ленты ещё нет.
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

    /// ОДНА лента from→to (draw `sub_4DE270`): полуширины `WidthSource` у стрелка и `WidthTarget` у цели, длина — дистанция выстрела.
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

/// `DirectExplosion` (id 35) — «направленный взрыв» (`hit_small_direct_explosion`; материал
/// `smoke`, звук `explodes/ex06`). Разведка (БАЗОВЫЙ ctor `sub_4DB510` без параметров, данные по
/// слотам; vtable `0x68B3EC`; фабрики GROUND `sub_49CE60` и DESTRUCT `sub_4A0790`, case 0x23):
///
/// * `sub_4CAFC0` case 35: `PartNum Size SizeRnd VelDisp VelFactor Accel LifeTime` (VelDisp/Accel —
///   векторы);
/// * фабрика GROUND: `dir = normalize(цель − точка)`, `sub_4993C0(0, точка, dir, dist+0.1, 22)`
///   («трассер»);
/// * слот 13 `sub_4DE5C0` (голова): `from + скорость·t`, клампы по дистанции, байт конца +176; слот
///   4 `sub_4EDDD0`: `return +164`.
///
/// {ВЫВ} Слоты 0/12 (`sub_4DBA90`/`sub_4DDB00`) не декомпилируются: разлёт по СТРУКТУРЕ КОЛОНОК:
/// `dir·(VelFactor·(0.4+0.6·rand01)) + VelDisp·знаковый рандом`, баллистика `pos + vel·t +
/// accel·t²/2` (как `SparkleSystem`), жизнь — вся LifeTime, затухание линейное.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectExplosionSystem {
    pub(super) particles: Vec<ExplosionPuff>,
    /// `Accel` — вектор одной ячейки.
    pub(super) acceleration: [f32; 3],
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
    #[allow(
        clippy::too_many_arguments,
        reason = "параметры строки эффекта идут поштучно, как у конструктора оригинала"
    )]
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
                let thrust = vel_factor * (ROLL_FLOOR + rng.unit() * ROLL_SPAN);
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

    /// Клубы дыма: баллистика `origin + vel·age + accel·age²/2`, линейное затухание к концу жизни, билборды.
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

/// `TracerLineModel` (id 38) / `TracerParabolaModel` (id 39) — модель-трассер: по линии выстрела
/// летит 3D-МОДЕЛЬ (колонки материала — `item.skel` и скин `what_is.skin`, не текстура). Разведка
/// (фабрика SHOT `sub_49F010` case 0x26/0x27; ctor `sub_4DD260`/`sub_4E4F60`):
///
/// * колонки `VelFactor` (38) / `VelFactor Gravitation` (39) ПОСЛЕ skel/skin; полёт
///   `|to−from|/VelFactor`;
/// * модель: скелет `Animations/anims/items/<колонка материала>` (`sub_43BB80`), скин
///   `Animations/skins/items/<соседняя колонка>` (`sub_43BF40`); нет скина — исключение
///   «illegal skin» ({ДИЗ 0x4DD55C..0x4DD6E4});
/// * слот 1: 38 — `sub_4DE790`: `from + скорость·t`, байт конца +176 при `elapsed ≥ полёт`; 39 —
///   `sub_4E66D0`: баллистический `z = z0 + vz·t + ½·g·t²`;
/// * слот 2 `sub_4DEE10`/`sub_4E6C60`: матрица объекта (0x40 байт, this+212 / this+220) с переносом
///   = голова копируется ПОВЕРХ матриц костей позы (`+0x1C` записи 0 и, у 38, `+0x78` записи 1;
///   запись кости — 0x5C байт, {ДИЗ 0x4DD954..0x4DD980}, {ДИЗ 0x45683D `imul eax, 5Ch`}), `sub_4567C0`
///   скиннит, `sub_4969D0` сабмитит в список рендера сцены. Поза клипа (`sub_4566E0`) затёрта: вершина =
///   матрица объекта × смещение влияния — то же, что [`crate::model::skin_mesh::SkinMesh::rest_positions`].
/// * базис 38 строится в ctor из направления полёта `d` ({ДИЗ 0x4DD7B8..0x4DD94C}): строка 2 = `d`,
///   строка 1 = `normalize(d × Z)`, строка 0 = `normalize(r × d)`; у 39 — тождество
///   ({ДИЗ 0x4E5505..0x4E5597}). Масштаба нет.
///
/// Рисуется проходом скинов вместе с лежащими предметами ([`Self::model_draw`] →
/// `GameScene::scattered_item_frame`).
#[derive(Clone, Debug, PartialEq)]
pub struct ModelTracerSystem {
    /// Колонка материала слоя: СКЕЛЕТ модели (`item.skel`).
    pub(super) skeleton: String,
    /// Соседняя колонка: СКИН модели (`what_is.skin`).
    pub(super) skin: String,
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт` (слот 1, x/y; z у дуги — с поправкой ½·g·t²).
    pub(super) velocity: [f32; 3],
    pub(super) flight_time: f32,
    /// `Gravitation` (только id 39; 0 у линейного 38).
    pub(super) gravity: f32,
    /// Старт-часы (слот 10 `sub_4E6910` — только записывает время): у параболы 39 — момент спавна
    /// (см. [`Self::new`]), у прямого 38 — первый тик (см. [`Self::new_line`]).
    pub(super) started_at: Option<f32>,
    /// Базис модели — столбцы локальных X, Y, Z в мире: у 38 из направления полёта, у 39 тождество.
    /// `None` — полёт строго вертикален: у оригинала `normalize(d × Z)` делит на ноль, матрица из
    /// NaN, модель не видна {ВЫВ}.
    pub(super) basis: Option<[[f32; 3]; 3]>,
}

/// Одна летящая модель-трассер на кадр: пара скелет/скин из колонок слоя и мировая матрица
/// (столбцы `glam`), которую оригинал кладёт поверх костей позы (`sub_4DEE10`/`sub_4E6C60`).
#[derive(Clone, Debug, PartialEq)]
pub struct ModelTracerDraw {
    /// Колонка материала слоя: скелет (`Animations/anims/items/…`).
    pub skeleton: String,
    /// Соседняя колонка: скин (`Animations/skins/items/…`).
    pub skin: String,
    /// Мировая матрица модели, столбцовая конвенция `glam` (`Mat4::from_cols_array`).
    pub matrix: [f32; 16],
}

impl ModelTracerSystem {
    /// Класс 39 (`TracerParabolaModel`): дуга `from → to` с баллистической поправкой z.
    ///
    /// `started_at` — старт-часы: вызывающий передаёт `Some(now)` спавна. Парабола стартует в момент
    /// спавна, потому что прилёт урона отсчитан от того же `now` (`effects::shot_flight_time` =
    /// `now + dist/VelFactor`): голова приходит в `to` ровно к попаданию. С первым тиком дуга
    /// отставала бы на кадр. `None` — старт первым тиком, так строит прямой 38.
    #[must_use]
    pub fn new(
        skeleton: &str,
        skin: &str,
        vel_factor: f32,
        gravity: f32,
        from: [f32; 3],
        to: [f32; 3],
        started_at: Option<f32>,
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
            started_at,
            basis: Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
        }
    }

    /// Класс 38 (`TracerLineModel`): та же арифметика полёта, базис — из направления
    /// ({ДИЗ 0x4DD7B8..0x4DD94C}, см. доку класса); класс 39 строится [`Self::new`] с тождеством.
    /// Старт — первым тиком (`started_at: None`), как у оригинала.
    #[must_use]
    pub fn new_line(
        skeleton: &str,
        skin: &str,
        vel_factor: f32,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Self {
        let mut system = Self::new(skeleton, skin, vel_factor, 0.0, from, to, None);
        system.basis = line_basis(from, to);
        system
    }

    /// Пара (скелет, скин) — шов для будущей врезки меша.
    #[must_use]
    #[cfg(test)]
    pub fn model(&self) -> (&str, &str) {
        (&self.skeleton, &self.skin)
    }

    /// Полёт `dist/VelFactor` — шов тестов; прилёт УРОНА — из той же колонки (`sub_49F010` case 0x26/0x27: `dist/VelFactor + eps`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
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

    /// Модель — не спрайт: её рисует проход скинов ([`Self::model_draw`]), спрайтов у слоя нет.
    #[must_use]
    pub fn sprites(&self, _now: f32) -> Vec<ParticleSprite> {
        Vec::new()
    }

    /// Одна модель.
    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.started_at.map_or(0, |_| 1)
    }

    /// Слот 2 (`sub_4DEE10`/`sub_4E6C60`): модель на кадр — базис ctor, перенос = голова полёта.
    /// `None` у прямого 38 до первого тика (головы ещё нет: слот 1 пишет её первым; парабола 39
    /// нарисована уже с момента спавна) и у вырожденного базиса.
    #[must_use]
    pub fn model_draw(&self, now: f32) -> Option<ModelTracerDraw> {
        self.started_at?;
        let [x, y, z] = self.basis?;
        let head = self.head_at(now);
        let matrix = glam::Mat4::from_cols(
            glam::Vec3::from(x).extend(0.0),
            glam::Vec3::from(y).extend(0.0),
            glam::Vec3::from(z).extend(0.0),
            glam::Vec3::from(head).extend(1.0),
        );
        Some(ModelTracerDraw {
            skeleton: self.skeleton.clone(),
            skin: self.skin.clone(),
            matrix: matrix.to_cols_array(),
        })
    }
}

/// Базис ctor `sub_4DD260` ({ДИЗ 0x4DD7B8..0x4DD94C}): `d = normalize(to − from)`,
/// `r = normalize(d × Z) = normalize((d.y, −d.x, 0))`, `u = normalize(r × d)`; строки матрицы движка
/// (`u`, `r`, `d`) — образы локальных X, Y, Z. `None` — `d` вертикально или нулевое (`r` из NaN).
fn line_basis(from: [f32; 3], to: [f32; 3]) -> Option<[[f32; 3]; 3]> {
    let d = (glam::Vec3::from(to) - glam::Vec3::from(from)).normalize_or_zero();
    let r = glam::Vec3::new(d.y, -d.x, 0.0);
    if r.length_squared() == 0.0 {
        return None;
    }
    let r = r.normalize();
    let u = r.cross(d).normalize();
    Some([u.to_array(), r.to_array(), d.to_array()])
}

/// Подвид декали `MarkEffect` (id 31) — дискриминатор, первая СТРОКА-параметр слоя ({ДИЗ} `sub_49CE60` case 31: цепочка `sub_4048D0(v181, "constmark"/"splash"/"dmark"/"blood")`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// Декаль-рендерер оригинала (без объекта).
    ConstMark,
    /// Объект `Splash` (`sub_414B50`).
    Splash,
    /// Обычный след (`new 0x64`, vtable `DMark`).
    DMark,
    /// След крови — декаль на z+0.1 над точкой (`v89 = a5[2] + 0.1`).
    Blood,
}

impl MarkKind {
    /// Строка-параметр слоя: `params[1]` ({ДАН} `Radius=0.5    dmark    Color=...`).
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

/// `MarkEffect` (id 31) — декаль. Колонки: `Radius kind [Color(3)] [LifeTime] [SwitchTime]` ({ДАН} `hit_small_explosion`: `Radius=0.5    dmark    Color=1.0, 1.0, 1.0    LifeTime=50.0    SwitchTime=1.0`; `hit_small_sparks`: `Radius=0.05    dmark` — без цвета и жизни).
///
/// {ВЫВ} Все четыре подвида рисуются одним законом: один плоский (лежащий на земле) квад радиуса `Radius` с цветом колонки (белый по умолчанию), живущий `LifeTime` (вечный без неё). `SwitchTime` не читается: UNRESOLVED, что он мигает. Материал слоя может называть список кадров через запятую (`blackmark,blackmark1,...`, `blood_spot,blood_spot2,blood_spot3` {ДАН}) — кадр выбирает жребий ([`Self::frame_material`]); `SwitchTime` остаётся долгом.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkSystem {
    pub(super) radius: f32,
    pub(super) kind: MarkKind,
    pub(super) color: [f32; 3],
    /// Колонка `LifeTime`; `None` — декаль вечна ({ДАН} `hit_small_sparks`: `Radius=0.05    dmark`).
    pub(super) life_time: Option<f32>,
    pub(super) origin: [f32; 3],
    /// Колонка `SwitchTime` — время нарастания и спада `dmark`/`blood` ({ДИЗ} `sub_49CE60`: пятый параметр кладётся в `DMark+96`, читает `sub_414E50`).
    pub(super) fade_time: Option<f32>,
    /// `game.dynamic_lights` на момент спавна ({ДИЗ} `sub_414F30` — см. [`MarkSystem::intensity`]).
    pub(super) dynamic_lights: bool,
    /// Время первого `update` — отсчёт возраста декали (`Mark+76`, `dword_70D960` при создании).
    pub(super) started_at: Option<f32>,
    /// Меш декали, спроецированный на геометрию уровня ({ДИЗ sub_41DA60 → sub_424360}); `None` — проекции не было (нет геометрии), декаль рисуется плоским квадом на земле.
    pub(super) projection: Option<Vec<crate::logic::decal::DecalTriangle>>,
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
                // `blood` кладёт декаль на z+0.1 над точкой ({ДИЗ} case 31 blood-ветка).
                MarkKind::Blood => [origin[0], origin[1], origin[2] + BLOOD_MARK_LIFT],
                _ => origin,
            },
            fade_time: None,
            dynamic_lights: true,
            started_at: None,
            projection: None,
        }
    }

    /// Проецирует декаль на геометрию уровня ({ДИЗ sub_41DA60}: при создании метки `sub_424360` собирает меш из треугольников под центром). Один раз: геометрия статична, перепроекция `sub_414F30` дала бы тот же меш. Геометрия без треугольников оставляет плоский квад (нечем проецировать); непустая геометрия без треугольников под декалью даёт пустой меш — как у оригинала, декаль в воздухе не рисуется.
    pub fn project_onto(&mut self, geometry: &crate::logic::world_trace::WorldTrace) {
        if geometry.is_empty() {
            return;
        }
        let (low, high) = crate::logic::decal::query_box(self.origin, self.radius);
        let mut candidates = Vec::new();
        geometry.triangles_in_box(low, high, &mut candidates);
        self.projection = Some(crate::logic::decal::project(
            &candidates,
            self.origin,
            self.radius,
        ));
    }

    /// Нарастание и спад `dmark`/`blood` (колонка `SwitchTime`) и значение `game.dynamic_lights` на момент создания.
    #[must_use]
    pub fn with_fade(mut self, fade_time: Option<f32>, dynamic_lights: bool) -> Self {
        self.fade_time = fade_time.filter(|fade| fade.is_finite() && *fade > 0.0);
        self.dynamic_lights = dynamic_lights;
        self
    }

    /// Яркость декали в `[0, 1]` и белая ли она без учёта `Color` — ЕДИНЫЙ закон `sub_414F30` + обновлений декалей (`sub_415170`, `sub_414E50`).
    ///
    /// * `splash` — `sub_415170`: линейный спад `1 − возраст/LifeTime`, цвет `Color·v`, альфа `v`; обновление всегда идёт веткой «только перекрасить» (`+5 == 0`), флаг `game.dynamic_lights` его не гасит.
    /// * `dmark`/`blood` — `sub_414E50` ставит `+5 = 1`, а `sub_414F30` для таких декалей перепроецирует и перекрашивает вершины ТОЛЬКО при `game.dynamic_lights != 0` (`call [level+8](0)` — слот `sub_420650`, читает байт `level+2268`): нарастание за `SwitchTime`, спад за `SwitchTime` до конца `LifeTime`. При `game.dynamic_lights == 0` перекраски нет — вершины остаются с цветом создания `+8 = -1`: белая, непрозрачная, без спада ({ДИЗ} `0x41EF70`: флаг читается при загрузке уровня).
    /// * `constmark` — декаль-рендерер, без обновления яркости.
    ///
    /// {ВЫВ} Что «динамический свет» оригинала — это именно эти затухающие декали-пятна (материалы `dynlight`/`flash_dynlight` у `splash`), а не D3D-лампы: `SetLight` в `kdgame.exe` не вызывается.
    fn intensity(&self, now: f32) -> (f32, bool) {
        // До первого `update` перекраски ещё не было: у только что созданной декали цвет вершин — цвет создания.
        let Some(start) = self.started_at else {
            return (1.0, false);
        };
        let age = (now - start).max(0.0);
        match self.kind {
            MarkKind::ConstMark => (1.0, false),
            MarkKind::Splash => match self.life_time {
                Some(life) if life > 0.0 => ((1.0 - age / life).clamp(0.0, 1.0), false),
                _ => (1.0, false),
            },
            MarkKind::DMark | MarkKind::Blood => {
                if !self.dynamic_lights {
                    return (1.0, true);
                }
                let (Some(life), Some(fade)) = (self.life_time, self.fade_time) else {
                    return (1.0, false);
                };
                let mut v = 1.0;
                if age < fade {
                    v = age / fade;
                }
                if age > life - fade {
                    v = (life - age) / fade;
                }
                (v.clamp(0.0, 1.0), false)
            }
        }
    }

    /// Список кадров ячейки `материал` через запятую, в порядке файла, без пустых ({ДАН} `blackmark,blackmark1,...`; кровь — `blood_spot,blood_spot2,blood_spot3`).
    #[must_use]
    pub fn frames(material_cell: &str) -> Vec<&str> {
        material_cell
            .split(',')
            .map(str::trim)
            .filter(|frame| !frame.is_empty())
            .collect()
    }

    /// Кадр БЕЗ жребия — первый из списка: случай `frame_material(cell, None)` и одно-кадровой ячейки.
    #[must_use]
    #[cfg(test)]
    pub fn primary_material(material_cell: &str) -> &str {
        Self::frames(material_cell).into_iter().next().unwrap_or("")
    }

    /// Кадр под жребий: `frames[roll % count]`. Декаль крови называет три кадра (`blood_spot,blood_spot2,blood_spot3`), и у оригинала вылетает каждый свой (`sub_546CC0` играет `hit_blood_spot` со случайным кадром списка), а не всегда первый. Ячейка с ОДНИМ кадром (или `roll: None`) жребий не крутит — первый кадр, генератор сцены не сдвигается.
    #[must_use]
    pub fn frame_material(material_cell: &str, roll: Option<u32>) -> &str {
        let frames = Self::frames(material_cell);
        match (roll, frames.len()) {
            (Some(roll), count) if count > 1 => frames[(roll as usize) % count],
            _ => frames.into_iter().next().unwrap_or(""),
        }
    }

    pub fn update(&mut self, now: f32) {
        self.started_at.get_or_insert(now);
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let (v, white) = self.intensity(now);
        let [r, g, b] = if white { [1.0; 3] } else { self.color };
        if let Some(triangles) = &self.projection {
            // {ДИЗ sub_414F30} перекраска ВСЕХ вершин в цвет метки каждый кадр; `dmark`/`blood` БЕЗ `game.dynamic_lights` её пропускают и остаются с цветом создания — белым, умноженным на `1 − |d|/R` плоскости каждого треугольника (`sub_424780`).
            let keeps_creation_fade =
                !self.dynamic_lights && matches!(self.kind, MarkKind::DMark | MarkKind::Blood);
            return triangles
                .iter()
                .map(|triangle| {
                    let [fr, fg, fb, fa] = if keeps_creation_fade {
                        [triangle.fade; 4]
                    } else {
                        [r * v, g * v, b * v, v]
                    };
                    ParticleSprite {
                        position: triangle.vertices[0],
                        size: 0.0,
                        color: [fr, fg, fb, fa],
                        uv: [
                            triangle.uv[0][0],
                            triangle.uv[0][1],
                            triangle.uv[1][0],
                            triangle.uv[1][1],
                        ],
                        orientation: SpriteOrientation::Triangle {
                            p1: triangle.vertices[1],
                            p2: triangle.vertices[2],
                            uv2: triangle.uv[2],
                        },
                    }
                })
                .collect();
        }
        vec![ParticleSprite {
            position: self.origin,
            size: self.radius,
            color: [r * v, g * v, b * v, v],
            uv: [0.0, 0.0, 1.0, 1.0],
            orientation: SpriteOrientation::GroundFlat,
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        self.projection.as_ref().map_or(1, Vec::len)
    }
}
