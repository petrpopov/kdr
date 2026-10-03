//! Системы частиц: блёстки, блик объектива, второе вращающееся пятно, щит, линия-шар.

use super::*;

/// W3.8: `SpangleEffect` (id 8) -- «искры» взрывных трассеров (`trace_*_explosive`/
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
    pub(super) sparks: Vec<Spangle>,
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт`.
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +152).
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10, первым тиком). `None` -- искры ещё не созданы.
    pub(super) started_at: Option<f32>,
    pub(super) rng: Rng,
}

/// Одна искра `SpangleEffect`: позиция рождена в `birth_pos` в момент `birth`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spangle {
    pub(super) birth_pos: [f32; 3],
    pub(super) birth: f32,
    /// `(0.4 + 0.6·rand01)·LifeTime` (слот 10).
    pub(super) life: f32,
    /// `(0.4 + 0.6·rand01)·Size`.
    pub(super) size: f32,
    /// `0.8·dir + W` (слот 10).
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

/// W3.10: `LensFlareEffect` (id 17) -- «блик» трассера: ОДИН квад, зеркальный голове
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
#[derive(Clone, Debug, PartialEq)]
pub struct LensFlareSystem {
    /// `Size` (ctor +112).
    pub(super) size: f32,
    pub(super) from: [f32; 3],
    /// `(to − from) / полёт` (ctor +140).
    pub(super) velocity: [f32; 3],
    /// `|to − from| / VelFactor` (ctor +136).
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10, первым тиком). `None` -- квад ещё не построен.
    pub(super) started_at: Option<f32>,
    /// Голова (тик, +124).
    pub(super) head: [f32; 3],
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

/// W3.11: `RotateSpotEffect2` (id 33) -- «вращающееся пятно» ТОЧЕЧНОГО декора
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
    pub(super) size: f32,
    /// `Number` -- счёт квартик в кольце (ctor +80).
    pub(super) ring: usize,
    /// `Radiuses` -- пара `start, end` из ОДНОЙ ячейки (ctor +74/+78).
    pub(super) radius_start: f32,
    pub(super) radius_end: f32,
    /// `AngVel`, рад/с (ctor +88).
    pub(super) ang_vel: f32,
    /// `Velocity` -- ПОСТОЯННАЯ скорость дрейфа точки (ctor +A8).
    pub(super) velocity: [f32; 3],
    /// `LifeTime` (ctor +84).
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    /// Старт-часы (слот 10, первым тиком). `None` -- квады ещё не построены.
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

/// W3.11: `ShieldEffect` (id 40) -- «щит-вспышка» попадания по щиту (система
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
    pub(super) points: usize,
    /// `CirclesNum` -- колец (ctor +58).
    pub(super) circles: usize,
    /// `DX` -- радиальный шаг кольца (ctor +5C).
    pub(super) dx: f32,
    /// `ParabolaFactor` -- кривизна купола, высота = PF·r² (ctor +60).
    pub(super) parabola: f32,
    /// `LifeTime` (ctor +64).
    pub(super) life_time: f32,
    pub(super) origin: [f32; 3],
    /// Ось купола = normalize(to − origin) (ctor +80).
    pub(super) axis: [f32; 3],
    /// Базис кольца: `u = cross(ось, Z)` (вырождение при оси ‖ Z -- фолбэк +X).
    pub(super) u: [f32; 3],
    /// `w = cross(ось, u)`.
    pub(super) w: [f32; 3],
    /// Старт-часы (слот 10, первым тиком). `None` -- сетки ещё нет.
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
    pub(super) fn flash_factor(&self, elapsed: f32) -> f32 {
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

/// W3.11: `LineBallEffect` (id 27) -- «шары электрической линии» (системы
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
    pub(super) balls: Vec<LineBall>,
    pub(super) from: [f32; 3],
    pub(super) to: [f32; 3],
    /// `(to − from) / полёт` (ctor +B0).
    pub(super) velocity: [f32; 3],
    /// `normalize(to − from)` (ctor +78).
    pub(super) dir: [f32; 3],
    /// `Length` -- длина сегмента за головой (ctor +54).
    pub(super) length: f32,
    /// `|to − from| / VelFactor` (ctor +A8).
    pub(super) flight_time: f32,
    /// Старт-часы (слот 10, первым тиком). `None` -- частицы ещё не созданы.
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
