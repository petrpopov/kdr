//! Общее для частиц: генератор случайных, спрайт, ориентация, параметры огня/дыма/мухи/выбора.

use super::*;

/// Множитель линейного конгруэнтного `rand()` MSVC (`seed = seed * 214013 + 2531011`): библиотечный
/// генератор, которым пользуется оригинал; порт повторяет его формулу (см. [`Rng`]).
const MSVC_RAND_MULTIPLIER: u32 = 214_013;

/// Приращение того же генератора MSVC `rand()`.
const MSVC_RAND_INCREMENT: u32 = 2_531_011;

/// `RAND_MAX` MSVC: выход `rand()` — 15 бит.
const MSVC_RAND_MAX: u32 = 0x7FFF;

/// `1/32768` записью оригинала (`rand() * 0.000030517578`): перевод `rand()` в `[0, 1)`.
const RAND_TO_UNIT: f32 = 0.000_030_517_578;

/// `2/32768` записью оригинала (`1.0 - rand() * 0.000061035156`): перевод `rand()` в `(-1, 1]`.
const RAND_TO_SIGNED_UNIT: f32 = 0.000_061_035_156;

/// Число квадрантов атласа 2×2: `switch ((int)(rand01 * 4.0))` в `start()` систем с атласом
/// (`FireEffect`, `SmokeEffect`, `HeavySmokeEffect`, `TailEffect`); тем же жребием выбирается кадр
/// капли `MeatEffect`.
pub(super) const ATLAS_QUADRANTS: f32 = 4.0;

/// Потолок числа частиц одной системы. Порт: защита от битых данных, чтобы строка таблицы не могла
/// запросить неограниченную аллокацию (наибольший поставочный `MaxPartNum` — 1500, `small_fountain`).
pub(super) const MAX_SYSTEM_PARTICLES: usize = 4096;

/// Порог «нулевой» длины направления или отрезка. Порт: защита от деления на ноль при совпавших
/// точках, у оригинала такой проверки не найдено.
pub(super) const DIRECTION_EPSILON: f32 = 1e-6;

/// Нижняя граница жребия `0.4 + 0.6·rand01` (диапазон `[0.4, 1.0)`): размер и жизнь искр
/// `SpangleEffect` и шаров `LineBallEffect` (слот 10 их классов, `spots.rs`), тяга `DirectExplosion`
/// ({ВЫВ}, `beams.rs`).
pub(super) const ROLL_FLOOR: f32 = 0.4;

/// Ширина того же жребия: `0.4 + 0.6·rand01`, см. [`ROLL_FLOOR`].
pub(super) const ROLL_SPAN: f32 = 0.6;

/// Сишный `rand()` оригинала, воспроизведённый, чтобы захват порта был детерминирован, а тест мог назвать точное ожидаемое значение. Генератор MSVC: 32-битный LCG, выход — биты 16..30.
///
/// Воспроизводить настоящий ПОТОК оригинала бессмысленно (он зависит от того, сколько раз игра звала `rand()` раньше), так что это не претензия на точность: тот же дешёвый генератор с явным зерном на систему, чтобы каждый тест и захват были стабильны.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng(pub(super) u32);

impl Rng {
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// `rand()`: целое в `0..=32767`.
    pub(super) fn next_u15(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(MSVC_RAND_MULTIPLIER)
            .wrapping_add(MSVC_RAND_INCREMENT);
        (self.0 >> 16) & MSVC_RAND_MAX
    }

    /// `rand() * 0.000030517578` — собственная запись оригинала для `rand()/32768`, в `[0,1)`.
    pub(super) fn unit(&mut self) -> f32 {
        self.next_u15() as f32 * RAND_TO_UNIT
    }

    /// `1.0 - rand() * 0.000061035156` — собственная запись оригинала для знакового единичного, в `(-1,1]`.
    pub(super) fn signed_unit(&mut self) -> f32 {
        1.0 - self.next_u15() as f32 * RAND_TO_SIGNED_UNIT
    }

    /// Полный оборот фазы. Декомпилятор потерял множитель в вызовах `cosf`/`sinf` у помощников спавна, но `start()` у `FireEffect` (`sub_4D75B0`) пишет его явно как `rand01 * 2*pi`, и все четыре спавнера делят эту форму.
    pub(super) fn angle(&mut self) -> f32 {
        self.unit() * std::f32::consts::TAU
    }
}

/// Как квад частицы ориентирован в мире.
///
/// У всего, что рисовали четыре старых класса, квад билбордный — right/up камеры (`0x4D7860` и соседи). `MarkEffect` (id 31) — декаль, лежащая НА ЗЕМЛЕ: квад строится из базиса плоскости земли (`right = +X`, `up = +Y`), а не из камеры.
///
/// Тело рендера `LineEffect` прочитано (`sub_4DE0F0`, слот 2 vtable `0x68B41C`): квад трассера — цилиндрический билборд: поперечина = `cross(направление, взгляд камеры)` без нормировки, UV: U поперёк, V вдоль. Колонки `LineEffect` — `Length WidthFirst WidthSecond VelFactor` (`sub_4DCBD0`), все ширины — ПОЛУширины концов. См. [`SpriteOrientation::Segment`].
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum SpriteOrientation {
    /// Квад к камере — единственная ориентация, которая есть у проходов частиц оригинала.
    #[default]
    Billboard,
    /// Плашмя на плоскости земли (XY), как нужно декалям `MarkEffect`.
    GroundFlat,
    /// Плашмя на земле, повёрнутый на 45°: четыре вершины стоят в сторонах света `(+R,0) (0,+R) (-R,0) (0,-R)` от центра, `size` = `R` (полудиагональ), БЕЗ камерного множителя. Так строит кольцо `ExplosionSmokeRing` ({ПСК sub_4D90A0}: вершины пишутся прямо в мировые `x±R`, `y±R`).
    GroundDiamond,
    /// Вытянутый вдоль линии летящий штрих (`LineEffect`): `axis` — нормированный `to − from`, `length` — ТЕКУЩАЯ длина штриха вдоль линии, `width_first`/`width_second` — ПОЛУширины концов (колонки `WidthFirst`/`WidthSecond`: полная ширина = 2W; `WidthFirst` у ГОЛОВЫ штриха, `WidthSecond` у хвоста — трапеция `sub_4DE0F0`). Поперечина строится по взгляду камеры (`particle_pass::sprite_vertices`), поэтому рендер `ParticleSprite::size` у таких спрайтов не читает.
    Segment {
        axis: [f32; 3],
        length: f32,
        width_first: f32,
        width_second: f32,
    },
    /// Плоский диск ⟂ `axis` (`TailCircleEffect`, слот 11 `sub_4E58D0`): базис — `cross(axis, X)` (запасной `cross(axis, мировой up)`) и его ортогональ, размер — СЫРОЙ размер пыха, БЕЗ камерного `SPRITE_SCALE`. {ВЫВ}: оригинал строит шесть вершин поворотами `side` — гексаграмму из двух треугольников; порт приближает плоским квадом ⟂ траектории (текстуры `flash_circle` круглые).
    Disc { axis: [f32; 3] },
    /// Вертикальный квад, стоящий на кольце лицом по радиусу (`RotateSpotEffect2`, слот 1 `sub_4E18A0`): каждая из четырёх вершин — вектор `(0,0,1)`, повёрнутый вокруг горизонтального радиального направления на `3π/4`, `5π/4`, `7π/4` (и `π/4`) и умноженный на `Size`, то есть квад лежит в плоскости (касательная, вертикаль), его полудиагональ = `Size`, стороны выровнены по касательной и по вертикали (`Size/√2` в каждую сторону), БЕЗ камерного множителя. `tangent` — единичная касательная кольца в точке спрайта. {ДИЗ sub_4E18A0, sub_4B0950 (кватернион с половинным углом), sub_4B07C0}
    Upright { tangent: [f32; 3] },
    /// Блик `LensFlareEffect` (`sub_4E75E0`): МИРОВОЙ квад. `position` — голова пули в мире, `size` — сырая колонка `Size`, `distance` — колонка `Distance`. Центр = `C + (C − голова)·distance` по X/Y при `C` = половине размера кадра в пикселях, подставленной как метры (дефект оригинала), `z` центра = 0; полуоси `Size·SPRITE_SCALE` вдоль мировых осей камеры. Строит `particle_pass::flare_vertices`, которому нужен размер кадра.
    LensFlare { distance: f32 },
    /// Один треугольник декали, спроецированной на геометрию уровня (`sub_424360`/`sub_424780`): вершины мировые — `position` и `p1`, `p2`; UV первой — `(uv[0], uv[1])` спрайта, второй — `(uv[2], uv[3])`, третьей — `uv2`. `size` не читается. Проход пишет три вершины и вырожденный второй треугольник (шесть вершин на спрайт, как у квадов).
    Triangle {
        p1: [f32; 3],
        p2: [f32; 3],
        uv2: [f32; 2],
    },
}

/// Одна готовая к рисованию частица: спрайт к камере. `color` — прямой RGBA в `0..=1`; материалы читают его как `rgbGen vertex`/`alphaGen vertex`, и здесь это настоящий цвет по вершине (в отличие от геометрии уровня, где порт рисует эти директивы как тождество).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSprite {
    pub position: [f32; 3],
    /// Вход — полуребро: рендер умножает его на общий масштаб спрайта, как проход ореолов. См. [`SPRITE_SCALE`].
    pub size: f32,
    pub color: [f32; 4],
    /// `(u0, v0, u1, v1)` — один квадрант атласа 2×2 материала, выбранный один раз при создании частицы и намеренно НЕ перебрасываемый при перерождении.
    pub uv: [f32; 4],
    /// Базис квада, см. [`SpriteOrientation`]. Билборд по умолчанию — все четыре старых класса и новые спрайтовые системы.
    pub orientation: SpriteOrientation,
}

/// `1600 / (tan(pi/3) * 420)` — множитель полуразмера, который применяет каждый спрайтовый эффект.
///
/// Восстановлена независимо в работе над ореолами и снова во всех четырёх проходах частиц: `FireEffect`, `SmokeEffect`, `HeavySmokeEffect`, `FlyEffect` и `HaloEffect` читают ОДИН глобал (`dword_70EDA0`), заводимый в единственном месте `sub_67B2C0`. Значит, это свойство спрайтового пути движка, а не ореолов; а `pi/3` внутри — зашитый угол обзора 60°, зацепка для открытого вопроса о FOV оригинала.
///
/// `tan` несёт нагрузку и в псевдокоде невидим: см. `super::halo::SIZE_SCALE`, где док хранит дизассемблер. Чтение `sub_67B2C0` с Hex-Rays даёт 3.63783 и делало каждый спрайт порта в 1.654 раза шире.
pub const SPRITE_SCALE: f32 = crate::level::halo::SIZE_SCALE;

/// Кадр на всю текстуру: так строят вершины все классы, кроме трёх с атласом 2×2 (`FireEffect`, `SmokeEffect`, `HeavySmokeEffect`, `TailEffect`).
pub(super) const FULL_UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// Выбирает один квадрант атласа 2×2: `switch ((int)(rand01 * 4.0))` в `start()` каждой системы.
pub(super) fn atlas_quadrant(rng: &mut Rng) -> [f32; 4] {
    let (u, v) = match (rng.unit() * ATLAS_QUADRANTS) as u32 {
        0 => (0.0, 0.0),
        1 => (0.5, 0.0),
        2 => (0.0, 0.5),
        _ => (0.5, 0.5),
    };
    [u, v, u + 0.5, v + 0.5]
}

/// Сколько частиц получает система. Числа в таблице нет: каждый ctor считает `MaxPartNum * density + base`, где `density` — один глобальный множитель качества эффектов на все системы (поле `+24` у `sub_49B820`).
pub(super) fn particle_count(max_part_num: f32, density: f32, base: f32) -> usize {
    let count = max_part_num.mul_add(density, base);
    if count.is_finite() && count >= 1.0 {
        // Зажато, чтобы битые поставочные данные не могли запросить неограниченную аллокацию; наибольший поставочный `MaxPartNum` — 1500 (`small_fountain`), так что граница далеко выше настоящих данных.
        (count as usize).min(MAX_SYSTEM_PARTICLES)
    } else {
        0
    }
}

/// `FireEffect` — `small_flame`. Колонки (`sub_4D6D30`): `VelXY VelZ SizeBegin SizeRnd SizeRange LifeTime TurnsNum ReduceTime`. `MaxPartNum` нет; число частиц — `density * 50 + 10`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireParams {
    pub vel_xy: f32,
    pub vel_z: f32,
    pub size_begin: f32,
    pub size_rnd: f32,
    pub size_range: f32,
    pub life_time: f32,
    /// `TurnsNum` — собственный счётчик оборотов эффекта, поле `this[21]`. `None`, когда в строке не хватает колонки. См. [`ParticleSystem::turns_num`].
    pub turns_num: Option<i32>,
    /// `ReduceTime` — поле `this[24]`, секунды. См. [`ParticleSystem::reduce_time`].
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
            // Позиционно и необязательно: строка, обрывающаяся на `LifeTime`, оставляет оба не заданными — это состояние «счётчика оборотов нет, не гаснет никогда».
            turns_num: def.param(6).map(|value| value as i32),
            reduce_time: def.param(7),
        })
    }
}

/// `SelectionEffect` — кольцо оранжевых огней вокруг ВЫБРАННОГО тела.
///
/// Параметры позиционные; поставляемая строка (`3DEffects.txt`, `small_selection`) — два слоя над
/// одним центром:
///
/// | material | `Radius` | `PartNum` | `SmallSize` | `LargeSize` | `AngVel` | `AngDelta` |
/// |---|---|---|---|---|---|---|
/// | `selection_1` | 0.5 | 12 | 0.007 | 0.007 | 0.6 | 0.1 |
/// | `selection` | 0.5 | 6 | 0.012 | *(absent)* | 0.6 | 1.0 |
///
/// Вторая строка называет `SmallSize` дважды и ни разу `LargeSize` (особенность данных):
/// `large_size` откатывается на `small_size`. {ДАН} таблица из поставляемого файла; {ДИЗ} движение
/// (`SelectionEffect`, vtable `0x68B898`): угол `fmod((sinf(phase) * 0.37 + t) * AngVel, 2*pi)`,
/// единичный вектор вращается вокруг оси объекта и масштабируется `Radius`, цвет
/// `(int)(sinf(phase)*55.0+200.0)` во все три канала: точки ПУЛЬСИРУЮТ между `200/255` и `255/255`,
/// оранжевый из текстуры (`rgbGen vertex` над оранжевым спрайтом). {ВЫВ} Не снято с бинаря: как
/// `PartNum` точек делят круг; принят шаг `4*pi/N`, нечётные смещены на `AngDelta`, `N` точек =
/// `N/2` ПАР (подходит обеим строкам и придаёт смысл `AngDelta`); если захват покажет равномерные
/// точки, менять эту строку.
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
            // Поставочная строка `selection` её опускает; равные размеры — то, чего другая строка просит явно, так что откат ничего не меняет там, где колонка ЕСТЬ.
            large_size: def.param(3).unwrap_or(small_size),
            ang_vel: def.param(4)?,
            ang_delta: def.param(5)?,
        })
    }
}

/// `SmokeEffect` / `HeavySmokeEffect` — `vapour_1`, `vapour_2`, `heavy_smoke_1`.
///
/// `HeavySmokeEffect` — тот же код без счётчика оборотов, затухания `ReduceTime` и флага кубического роста, то есть этот тип с `cubic_growth` ложным (`0x4D4910`: две процедуры рисования байт в байт одинаковы после нормализации смещений полей).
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
    /// `bExp`: размер растёт как `age^3`, а не `age`.
    pub cubic_growth: bool,
    /// `TurnsNum` — поле `this[21]`, как у [`FireParams`]. `HeavySmokeEffect` делит эту структуру, и его строки короче колонки, поэтому тут `None` — согласно разведке, что тяжёлый вариант есть этот класс без счётчика оборотов.
    pub turns_num: Option<i32>,
    /// `ReduceTime` — поле `this[24]`, секунды.
    pub reduce_time: Option<f32>,
}

impl SmokeParams {
    /// Колонки: `BirthRange Vel Accel SizeBegin SizeRnd SizeRange LifeTime MaxPartNum [TurnsNum ReduceTime bExp]`. Хвостовые три в поставочных данных необязательны: у `vapour_1`/`vapour_2` колонки `ReduceTime` нет вовсе, и их `bExp=0` сдвигается в этот слот. Оба нули, так что ничего не меняется, но разбор не должен их требовать.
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
            // Позиционно и осмысленно, только когда в строке есть все три хвостовые колонки; короткая оставляет ложь, что и нужно поставочным строкам vapour.
            cubic_growth: def.param(10).is_some_and(|value| value != 0.0),
            turns_num: def.param(8).map(|value| value as i32),
            // Читается позиционно, как у оригинала, — отчего короткие строки `vapour` кладут сюда свой `bExp=0`. Безвредно: их `TurnsNum` равен `-1`, и затухание, которое отмеряет это число, не взводится вовсе.
            reduce_time: def.param(9),
        })
    }
}

/// `FlyEffect` — `firefly`. Колонки: `Size SizeRnd MaxPartNum MinRadius RadiusRange MinVel`.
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

/// Читает трёхкомпонентный параметр. Таблица хранит вектор в ОДНОЙ табличной ячейке с тремя числами через запятую (`Vel=0.05, 0.05, 0.1`), а конструктор потребляет три подряд идущих float-слота, поэтому ячейку надо разрезать здесь.
pub(super) fn vector_param(def: &EffectDef, index: usize) -> Option<[f32; 3]> {
    let cell = def.params.get(index)?;
    let mut values = cell.split(',').map(|part| part.trim().parse::<f32>());
    let x = values.next()?.ok()?;
    let y = values.next()?.ok()?;
    let z = values.next()?.ok()?;
    (x.is_finite() && y.is_finite() && z.is_finite()).then_some([x, y, z])
}

/// Одна живая частица порождающей системы (огонь и дым). У светлячков своё состояние.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Particle {
    pub(super) birth: f32,
    pub(super) life: f32,
    pub(super) velocity: [f32; 3],
    pub(super) size_at_birth: f32,
    pub(super) uv: [f32; 4],
}
