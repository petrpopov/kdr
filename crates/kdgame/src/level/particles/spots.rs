//! Системы частиц: блёстки, блик объектива, второе вращающееся пятно, щит, линия-шар.

use super::*;
use crate::core::consts::BYTE_CHANNEL_MAX;

/// Число искр `SpangleEffect` на единицу `density`: `(int)(30·density + 5)` (ctor `sub_4E33D0`).
const SPANGLE_PARTS_PER_DENSITY: f32 = 30.0;

/// Прибавка к числу искр `SpangleEffect`: `(int)(30·density + 5)` (ctor `sub_4E33D0`).
const SPANGLE_COUNT_BASE: f32 = 5.0;

/// Доля скорости полёта, которую частица несёт при рождении: `0.8·скорость_полёта + W` у искр
/// `SpangleEffect` и у шаров `LineBallEffect` (слот 10 обоих классов).
const VELOCITY_CARRY: f32 = 0.8;

/// Доля жизни щита-вспышки на подъём яркости: до 20 % (слот 1 `sub_4EE070`).
const SHIELD_RISE_SHARE: f32 = 0.2;

/// Крутизна подъёма вспышки щита: `5t/L` (слот 1 `sub_4EE070`).
const SHIELD_RISE_GAIN: f32 = 5.0;

/// Крутизна спада вспышки щита: `1.25·(L−t)/L` (слот 1 `sub_4EE070`; на стыке `0.8L·1.25/L = 1.0`).
const SHIELD_FALL_GAIN: f32 = 1.25;

/// Насколько темнеет последнее кольцо щита: серый `(255 − 240·k/CirclesNum)/255` (слот 10
/// `sub_4EE260`).
const SHIELD_CIRCLE_GRAY_DROP: f32 = 240.0;

/// Число шаров `LineBallEffect` на единицу `density`: `(int)(density·40 + 4)` (ctor `sub_4E3060`).
const LINE_BALL_PARTS_PER_DENSITY: f32 = 40.0;

/// Прибавка к числу шаров `LineBallEffect`: `(int)(density·40 + 4)` (ctor `sub_4E3060`).
const LINE_BALL_COUNT_BASE: f32 = 4.0;

/// `SpangleEffect` (id 8) — «искры» взрывных трассеров
/// (`trace_*_explosive`/`trace_fiery`/`trace_shock`). Разведка (vtable `0x68B674`, объект 0xB0;
/// фабрика `sub_49F010` case 8):
///
/// * `sub_4CAFC0` case 8: `Size VelFactor LifeTime`; ctor `sub_4E33D0`: счёт искр `(int)(30·density
///   + 5)` (не колонка); полёт `|to−from|/VelFactor`;
/// * ctor: `+96..+104` = from, `+108..+116` = to, `+120..+128` = НОРМИРОВАННОЕ направление
///   `(to−from)/|to−from|`, `+152` = полёт, `+160..+168` = скорость полёта `(to−from)/полёт`
///   ({ДИЗ sub_4E33D0}: `this[30..32] = v31·(to−from)`, `v31 = 1/|to−from|`; `this[40..42] =
///   (to−from)/this[38]`);
/// * слот 10 `sub_4E4460`: искра: позиция = from, размер `(0.4 + 0.6·rand01)·Size`, жизнь `(0.4 +
///   0.6·rand01)·LifeTime`, затем три жребия `a, b, c ∈ (−2, 2]` в этом порядке; скорость
///   `0.8·скорость_полёта + W`, `W = (dir.z·b − dir.y·c, dir.x·c − dir.z·a, dir.y·a − dir.x·b)` —
///   поперечный разброс из ЕДИНИЧНОГО направления (не больше `2√3` ед/с). Раньше порт брал
///   абсолютные мировые координаты `to` и единичный `dir` в переносе: искры трассера танка
///   разлетались «крестом» поперёк очереди со скоростью до ~180 ед/с;
/// * слот 1 `sub_4E3FC0`: голова `from + скорость·elapsed`; искра `birth_pos +
///   скорость_искры·возраст`; возраст ≥ жизнь — РЕФОРН: `birth_pos = head − rand01·(head −
///   birth_pos_старое)`, счётчик в ноль; иначе +172 = 1;
/// * слот 2 `sub_4E4850` (draw), слот 11 `sub_4E3A40` (билборды, размер — жребий старта); слот 4
///   `sub_4E3A30`: `return +172`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpangleSystem {
    /// Счёт искр `(int)(30·density + 5)` (ctor +88).
    pub(super) sparks: Vec<Spangle>,
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт`.
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +152).
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10, первым тиком); `None` — искры ещё не созданы.
    pub(super) started_at: Option<f32>,
    pub(super) rng: Rng,
}

/// Одна искра `SpangleEffect`: рождена в `birth_pos` в момент `birth`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spangle {
    pub(super) birth_pos: [f32; 3],
    pub(super) birth: f32,
    /// `(0.4 + 0.6·rand01)·LifeTime` (слот 10).
    pub(super) life: f32,
    /// `(0.4 + 0.6·rand01)·Size`.
    pub(super) size: f32,
    /// `0.8·скорость_полёта + W` (слот 10).
    pub(super) velocity: [f32; 3],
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
        let count = (SPANGLE_PARTS_PER_DENSITY * density + SPANGLE_COUNT_BASE) as i64 as usize;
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
                // Слот 10 ({ДИЗ sub_4E4460}): жребии размера и жизни [0.4, 1.0), затем три жребия (−2, 2] — `v37`, `v36`, `v34`.
                let size_roll = (ROLL_FLOOR + rng.unit() * ROLL_SPAN) * size;
                let life_roll = (ROLL_FLOOR + rng.unit() * ROLL_SPAN) * life_time;
                let (a, b, c) = (
                    rng.signed_unit() * 2.0,
                    rng.signed_unit() * 2.0,
                    rng.signed_unit() * 2.0,
                );
                Spangle {
                    birth_pos: from,
                    birth: 0.0,
                    life: life_roll,
                    size: size_roll,
                    // `+160..+168` (скорость полёта) × 0.8 плюс `dir × (a, b, c)` по `+120..+128`.
                    velocity: [
                        VELOCITY_CARRY * velocity[0] + dir[2] * b - dir[1] * c,
                        VELOCITY_CARRY * velocity[1] + dir[0] * c - dir[2] * a,
                        VELOCITY_CARRY * velocity[2] + dir[1] * a - dir[0] * b,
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

    /// Полёт `dist/VelFactor` (ctor +152) — шов тестов; прилёт УРОНА — из той же колонки (`sub_49F010` case 8: `dist/VelFactor + eps`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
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

    /// Билборды искр: позиция `birth_pos + скорость·возраст`, размер — жребий старта, белый, полный UV (`sub_4E4850` + слот 11).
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
        // Счёт — свойство КОНСТРУКТОРА (массив искр выделен в `sub_4E33D0`), не старта: у оригинала поле +88 заполнено до первого тика.
        self.sparks.len()
    }
}

/// `LensFlareEffect` (id 17) — «блик» трассера: ОДИН мировой квад. Разведка (vtable `0x68B794`,
/// объект 0x9C; фабрика `sub_49F010` case 0x11):
///
/// * `sub_4CAFC0` case 17: `Size Distance VelFactor`; ctor `sub_4E7180` (базовый `LensEffect`):
///   полёт `|to−from|/VelFactor`;
/// * слот 10 `sub_4E7900`: один квад (белый, полный UV); слот 1 `sub_4E7860`: `from +
///   скорость·elapsed`; слот 4 `sub_4E75D0`: `return +152`;
/// * слот 2 `sub_4E7A60`: голова копируется `sub_497AD0` — это `memcpy`, НЕ проекция {ДИЗ 0x497AD0};
///   `sub_4E75E0` ставит центр `C + (C − голова.xy)·Distance`, `C` = половина размера кадра в
///   пикселях, `z` = 0; размер `Size·dword_70ED9C`, базис — мировые оси камеры.
///
/// Спрайт несёт [`SpriteOrientation::LensFlare`] (голова в мире, `Size`, `Distance`), квад строит
/// проход частиц (`particle_pass::flare_vertices`). {ВЫВ} Пиксели как метры — дефект оригинала: на
/// ракете остаётся только слой `Distance = −1`, остальные уезжают далеко от неё.
#[derive(Clone, Debug, PartialEq)]
pub struct LensFlareSystem {
    /// `Size` (ctor +112).
    pub(super) size: f32,
    /// `Distance` (ctor +116): множитель смещения от `C` (половины размера кадра); в поставляемых строках от −1.1 до 1.3.
    pub(super) distance: f32,
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт` (ctor +140).
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +136).
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10, первым тиком); `None` — квад ещё не построен.
    pub(super) started_at: Option<f32>,
    /// Голова (тик, +124).
    pub(super) head: [f32; 3],
}

impl LensFlareSystem {
    #[must_use]
    pub fn new(size: f32, distance: f32, vel_factor: f32, from: [f32; 3], to: [f32; 3]) -> Self {
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let path_length = (dx * dx + dy * dy + dz * dz).sqrt();
        let flight_time = if vel_factor > 0.0 {
            path_length / vel_factor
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
            distance,
            from,
            velocity,
            flight_time,
            started_at: None,
            head: from,
        }
    }

    /// Полёт `dist/VelFactor` (ctor +136) — шов тестов; прилёт УРОНА — из той же колонки (`sub_49F010` case 0x11: `dist/VelFactor + eps`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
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

    /// ОДИН блик: голова пули в мире + `Size` + `Distance`, мировой квад строит проход частиц.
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
            orientation: SpriteOrientation::LensFlare {
                distance: self.distance,
            },
        }]
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        // Квад строится стартом и живёт до снятия эффекта слотом 4.
        self.started_at.map_or(0, |_| 1)
    }
}

/// `RotateSpotEffect2` (id 33) — «вращающееся пятно» ТОЧЕЧНОГО декора
/// (`hit_medikit`/`hit_scanner`/`spc_camera2`). Разведка (ctor `sub_4DEEA0`, объект 0xB4; vtable
/// `0x68B584`):
///
/// * `sub_4CAFC0` case 33: `Size Number Radiuses AngVel Velocity LifeTime` (радиусы — пара,
///   скорость — вектор);
/// * ctor `sub_4DEEA0`: точка в ДВУХ копиях (+58 «текущая», +64 «origin»), Velocity — ПОСТОЯННЫЙ
///   дрейф, Number — счёт квадов, Size (у bbox — полувысота Z). Полёта НЕТ. Фабрики: LONG_LIVED
///   `sub_49EA10` case 0x21 (сырая точка) и GROUND `sub_49CE60` case 0x21 (z+1.7);
/// * слот 10 `sub_4E2760`; слот 1 `sub_4E18A0`: точка `origin + Velocity·elapsed`; кольцо j из
///   `Number`: угол `2πj/Number + AngVel·elapsed (mod 2π)` вокруг МИРОВОЙ вертикали; радиус
///   `lerp(Radiuses_start, end, elapsed/LifeTime)`; вершины квартики — повороты на `π/4 + π/2·k`
///   (2.356/3.927/5.498): квад СТОИТ вертикально (см. ниже; полудиагональ = Size); bbox = точка ± (r_end, r_end,
///   Size); слот 4 `sub_4E0AF0`: `return +140` при `elapsed ≥ LifeTime`.
///
/// {ДИЗ sub_4E18A0 + sub_4B0950 + sub_4B07C0} Квад НЕ горизонтален: вершины — вектор `(0,0,1)`,
/// повёрнутый вокруг ГОРИЗОНТАЛЬНОГО радиального направления кольца на `π/4 + π/2·k` (кватернион
/// `sub_4B0950` берёт половинный угол, `mulss dword_682AB4`) и умноженный на `Size`: квад стоит
/// вертикально в плоскости (касательная, вертикаль), полудиагональ = `Size`
/// ([`SpriteOrientation::Upright`]). Прежнее «горизонтален» было выводом из текста комментария, не
/// из разбора оси.
#[derive(Clone, Debug, PartialEq)]
pub struct RotateSpot2System {
    /// `Size` — полудиагональ квартики (ctor +70).
    pub(super) size: f32,
    /// `Number` — счёт квартик в кольце (ctor +80).
    pub(super) ring: usize,
    /// `Radiuses` — пара `start, end` из ОДНОЙ ячейки (ctor +74/+78).
    pub(super) radius_start: f32,
    pub(super) radius_end: f32,
    /// `AngVel`, рад/с (ctor +88).
    pub(super) ang_vel: f32,
    /// `Velocity` — ПОСТОЯННАЯ скорость дрейфа точки (ctor +A8).
    pub(super) velocity: [f32; 3],
    /// `LifeTime` (ctor +84).
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    /// Старт-часы (слот 10, первым тиком); `None` — квады ещё не построены.
    pub(super) started_at: Option<f32>,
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

    /// Кольцо из `Number` ПЛОСКИХ квартик вокруг вертикали: угол `2πj/N + AngVel·t`, радиус `lerp(start, end, t/LifeTime)`, центр — дрейфующая точка (слот 1 `sub_4E18A0`).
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
                    // Квад СТОИТ на кольце лицом по радиусу (слот 1 `sub_4E18A0`: вершины — `(0,0,1)`, повёрнутый вокруг радиального направления), касательная = радиальное направление, повёрнутое на -90° вокруг вертикали.
                    orientation: SpriteOrientation::Upright {
                        tangent: [angle.sin(), -angle.cos(), 0.0],
                    },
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

/// Полуразмер билборда ячейки `ShieldEffect`: ctor `sub_4ED8A0` кладёт в `this+104` литерал `0x3CA3D70A` = 0.02; `sub_4EDDE0` множит им оси камеры (и общий масштаб спрайта). {ПСК sub_4ED8A0}
const SHIELD_CELL_HALF_SIZE: f32 = 0.02;

/// `ShieldEffect` (id 40) — «щит-вспышка» попадания по щиту (`hit_shield`). Разведка (ctor
/// `sub_4ED8A0`, объект 0xB4; vtable `0x68BA58`; фабрики GROUND `sub_49CE60` и DESTRUCT
/// `sub_4A0790`, case 0x28):
///
/// * `sub_4CAFC0` case 40: `PointsNum CirclesNum DX ParabolaFactor LifeTime`; ctor `sub_4ED8A0`:
///   ОСЬ = normalize(вторая_точка − origin), счёт `PointsNum·CirclesNum`, таблица направлений
///   `sub_4EE6B0` — ЕДИНИЧНЫЙ КРУГ `(cos φ_i, sin φ_i, 1.0)`, `φ_i = 2π·i/PointsNum`;
/// * слот 10 `sub_4EE260`: вершина(i, k) = `origin + базис·(r·cos φ, r·sin φ, PF·r²)`, `r =
///   DX·(k+1)`, базис — ортонормировка от оси (`v1 = cross(ось, Z)`): ПАРАБОЛОИД вдоль оси
///   выстрела;
/// * слот 1 `sub_4EE070`: серый кольца k = `255 − 240·k/CirclesNum`; вспышка: 20 % жизни `·(5t/L)`,
///   затем `·(1.25·(L−t)/L)`; слот 4 `sub_4EDDD0`: `return +164` при `elapsed ≥ LifeTime`.
///
/// Отрисовка (слот 2 `sub_4EE670` → `sub_4EDDE0`): по билборду на точку сетки, полуразмер `0.02 ·
/// SPRITE_SCALE` (`this+104`), UV на всю текстуру. Купол мелкий: кольца `DX·(k+1)`, до ~0.12 м.
#[derive(Clone, Debug, PartialEq)]
pub struct ShieldSystem {
    /// `PointsNum` — точек на кольце (ctor +54).
    pub(super) points: usize,
    /// `CirclesNum` — колец (ctor +58).
    pub(super) circles: usize,
    /// `DX` — радиальный шаг кольца (ctor +5C).
    pub(super) dx: f32,
    /// `ParabolaFactor` — кривизна купола, высота = PF·r² (ctor +60).
    pub(super) parabola: f32,
    /// `LifeTime` (ctor +64).
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    /// Ось купола = normalize(to − origin) (ctor +80).
    pub(super) axis: [f32; 3],
    /// Базис кольца: `u = cross(ось, Z)` (при оси ‖ Z вырождение — запасной +X).
    pub(super) u: [f32; 3],
    /// `w = cross(ось, u)`.
    pub(super) w: [f32; 3],
    /// Старт-часы (слот 10, первым тиком); `None` — сетки ещё нет.
    pub(super) started_at: Option<f32>,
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
        // Оригинал делит вслепую (NaN при совпавших точках); порт берёт вертикаль.
        let axis = if len > f32::EPSILON {
            [d[0] / len, d[1] / len, d[2] / len]
        } else {
            [0.0, 0.0, 1.0]
        };
        // Слот 10: v1 = normalize(cross(ось, Z)); вырожденная ось (‖ Z) — запасной +X.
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

    /// Множитель вспышки (слот 1): подъём `5t/L` до 20 % жизни, затем спад `1.25·(L−t)/L` (на стыке непрерывен: 0.8L·1.25/L = 1.0).
    pub(super) fn flash_factor(&self, elapsed: f32) -> f32 {
        let fifth = self.life_time * SHIELD_RISE_SHARE;
        if elapsed <= fifth {
            elapsed * SHIELD_RISE_GAIN / self.life_time
        } else {
            (self.life_time - elapsed) * SHIELD_FALL_GAIN / self.life_time
        }
    }

    /// Сетка `PointsNum×CirclesNum` билбордов параболоида вдоль оси выстрела (слот 10 `sub_4EE260`), серые с вспышкой слота 1 `sub_4EE070`.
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
            let gray = (BYTE_CHANNEL_MAX
                - SHIELD_CIRCLE_GRAY_DROP * k as f32 / self.circles as f32)
                / BYTE_CHANNEL_MAX;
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
                    size: SHIELD_CELL_HALF_SIZE,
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

/// Полуразмер спрайта-шара `LineBallEffect`: искра в 1–2 пикселя, см. [`LineBallSystem::sprites`].
const LINE_BALL_SIZE: f32 = 0.012;

/// `LineBallEffect` (id 27) — «шары электрической линии» (`trace_electric`/`trace_small_electric`).
/// Разведка (ctor `sub_4E3060`; vtable `0x68B6A8`; фабрики SHOT `sub_49F010` case 0x1B, GROUND
/// `sub_49CE60` case 0x21-семейства):
///
/// * `sub_4CAFC0` case 27: `Length Width PartLifeTime VelFactor`; ctor `sub_4E3060`: частиц
///   `(int)(density·40 + 4)` (dword_68A790=40, dword_68B1FC=4), буферы по 56 байт, полёт
///   `|to−from|/VelFactor`;
/// * слот 10 `sub_4E41D0`: позиция = from, жизнь `(0.4 + 0.6·rand01)·PartLifeTime`, скорость
///   `0.8·скорость_полёта + W`, `W = (dir.z·r2 − dir.y·r3, dir.x·r3 − dir.z·r1, dir.y·r1 −
///   dir.x·r2)·Width`, `r_i = 1 − 2·rand01` — разброс ПЕРПЕНДИКУЛЯРНО выстрелу (крест
///   `SpangleEffect`, множитель — Width);
/// * слот 1 `sub_4E3CE0`: голова `from + скорость·elapsed`; сегмент-старт = (голова ≥ Length от
///   from) ? `голова − dir·Length` : from; голова клампится к `to`; возраст ≥ жизнь — РЕФОРН в
///   `seg_start + dir·(rand01·Length)`; слот 4 `sub_4E3A20`: `return +188` при `elapsed ≥ полёт`.
#[derive(Clone, Debug, PartialEq)]
pub struct LineBallSystem {
    /// Счёт `(int)(density·40 + 4)` (ctor +58).
    pub(super) balls: Vec<LineBall>,
    pub(super) from: [f32; 3],
    pub(super) to: [f32; 3],
    /// `(to − from) / полёт` (ctor +B0).
    pub(super) velocity: [f32; 3],
    /// `normalize(to − from)` (ctor +78).
    pub(super) dir: [f32; 3],
    /// `Length` — длина сегмента за головой (ctor +54).
    pub(super) length: f32,
    /// `|to − from| / VelFactor` (ctor +A8).
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10, первым тиком); `None` — частицы ещё не созданы.
    pub(super) started_at: Option<f32>,
    pub(super) rng: Rng,
}

/// Один «шар» `LineBallEffect`: рождён в `birth_pos` в момент `birth`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LineBall {
    pub(super) birth_pos: [f32; 3],
    pub(super) birth: f32,
    /// `(0.4 + 0.6·rand01)·PartLifeTime` (слот 10).
    pub(super) life: f32,
    /// `0.8·скорость_полёта + W` (слот 10).
    pub(super) velocity: [f32; 3],
}

impl LineBallSystem {
    #[must_use]
    #[allow(
        clippy::too_many_arguments,
        reason = "параметры строки эффекта идут поштучно, как у конструктора оригинала"
    )]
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
        let count = (LINE_BALL_PARTS_PER_DENSITY * density + LINE_BALL_COUNT_BASE) as i64 as usize;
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
                let life = (ROLL_FLOOR + rng.unit() * ROLL_SPAN) * part_life_time;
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
                        VELOCITY_CARRY * velocity[0] + dir[2] * r2 - dir[1] * r3,
                        VELOCITY_CARRY * velocity[1] + dir[0] * r3 - dir[2] * r1,
                        VELOCITY_CARRY * velocity[2] + dir[1] * r1 - dir[0] * r2,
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

    /// Полёт `dist/VelFactor` (ctor +A8) — шов тестов; прилёт УРОНА — из той же колонки (`sub_49F010` case 0x1B: `dist/VelFactor + eps`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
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
        // Сегмент-старт: (голова дальше Length от from) ? голова − dir·Length : from (тик `sub_4E3CE0`: кламп по дистанции от ИСХОДА, не по знаку разности).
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

    /// Билборды-шары: дрейф `birth_pos + скорость·возраст` (слот 1); рефорн вечен — эффект кончается только полётом.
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
                    // Шар — точка конвейера: слот 2 `sub_4E47E0` пишет в 44-байтную вершину только позицию, а слот 11 (квады с размером, как у `SpangleEffect`) — пустышка; D3D7 рисует такие точки в пиксель. {ВЫВ} Размер ~1.5 px: при 0.1 44 шара склеивались в сплошную голубую «колбасу» шириной ~20 px вместо искр вдоль линии.
                    size: LINE_BALL_SIZE,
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
