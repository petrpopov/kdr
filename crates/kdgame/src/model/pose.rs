//! Сэмплирование клипа `.SKEL` ([`crate::model::skel::Skel`]) в позу скелета.
//!
//! `.SKEL` — клип, не скелет: каждый трек (корень + по одному на кость) хранит трансформ кости в
//! абсолютном (модельном) пространстве, движок не накапливает родителя (`sub_455510` обходит кости
//! плоско, зовя `KeyAnimation::getTranslation`/ `getRotation`). Иерархии и bind-позы здесь нет
//! намеренно.
//!
//! # Порядок компонент кватерниона
//!
//! [`crate::model::skel::RotationKey`] — дисковый `(x, y, z, w)`; `sub_440200` переупорядочивает в
//! `(w, x, y, z)` после чтения. [`glam::Quat::from_xyzw`] берёт `(x, y, z, w)` независимо от
//! раскладки движка: дисковые поля идут напрямую (`Quat::from_xyzw(key.x, key.y, key.z, key.w)`);
//! ошибка — перепутать, какое поле `w`.
//!
//! # Сэмплирование ключей (`sub_440100`/`sub_440010` + `sub_4B0B70`)
//!
//! Ручной `upper_bound` по возрастающим временам; позиция LERP; поворот SLERP (`sub_4B0B70`) по
//! кратчайшей дуге (знак при отрицательном скалярном), а при почти параллельных ключах (в пределах
//! `1e-3`, `sin(omega)` взорвётся) — покомпонентный LERP **без нормализации** (оригинал её не
//! делает; «починка» дала бы иные позы почти одинаковых соседних ключей: у многих треков длинные
//! серии почти статичных). Вне диапазона — кламп к первому/последнему ключу, цикла нет. Трек без
//! ключей вида даёт тождественный поворот / нулевую позицию, не панику ([`crate::model::skel`]).
//! Ключи поворота и позиции сэмплируются НЕЗАВИСИМО (у 4.9 % треков корпуса их числа различаются).
//!
//! # Корневое движение
//!
//! Безымянный корневой трек — не 25-я кость: `sub_455920` читает только его *позицию* (поворот
//! корня нигде не читается), [`Pose`] его не включает; корневое движение — [`Clip::root_offset`].
//!
//! # Скорость воспроизведения (`game.anispeed`)
//!
//! Игровое время умножается на множитель ([`DEFAULT_ANISPEED`], `1.5` — байты списка умолчаний
//! `sub_4908A0`, НЕ перезаписанный инициализатор `2.0` из `.data`) до [`Clip::sample`]; слайдер
//! отображает `0.0..=1.0` в `0.5..=5.0` как `x*4.5+0.5`. Модуль не умножает: `time_seconds` уже
//! масштабировано (как на вызове `sub_440100`/`sub_440010`). [`Clip::duration`] — сырой максимум
//! времени ключей по трекам (с корнем) в том же домене; в секунды — делением на действующий
//! `anispeed` (так же предел смешивания `sub_455510`).
//!
//! # Смешивание (`sub_455510` + `sub_4566E0`)
//!
//! Кросс-фейда двух ИГРАЮЩИХ клипов нет: поза уходящего замораживается при переключении и
//! смешивается со свежей позой нового: `weight = elapsed / blend_duration` (вес НОВОЙ позы; поворот
//! SLERP, позиция LERP тем же `sub_4B0B70`: второй процедуры интерполяции, по-видимому, нет).
//! `blend_duration = min(requested, 0.9 * clip_length)` ([`Clip::blend_duration`],
//! [`BLEND_DURATION_CAP_FRACTION`] = `0.9`); обычно `0.5` с, инициализация персонажа — `0`
//! (мгновенный разрез). [`Pose::blend_from`] принимает вес `self` (новой позы) вторым аргументом:
//! перепутать порядок — персонаж щёлкнет к СТАРОЙ анимации. Кости новой позы, которых нет в
//! замороженной (имя без учёта регистра — в корпусе случайные заглавные), смешиваются с полным
//! весом новой.
//!
//! # Конвенция матрицы кости — НЕ «чинить»
//!
//! `sub_4B0EA0` собирает 3×3 **в столбцовой конвенции** (кватернион `(w, x, y, z)`):
//!
//! ```text
//! row0 = [1-2(y²+z²),  2xy-2wz,     2xz+2wy   ]
//! row1 = [2xy+2wz,     1-2(x²+z²),  2yz-2wx   ]
//! row2 = [2xz-2wy,     2yz+2wx,     1-2(x²+y²)]
//! ```
//!
//! но потребитель `sub_4567C0` применяет её к точке как **вектор-строку**: `out[c] = Σ_r point[r] *
//! row_r[c] + translation[c]`. Итог (замер): применяется ТРАНСПОНИРОВАННЫЙ наивный поворот, точка
//! вращается СОПРЯЖЁННЫМ кватернионом кости (на `hacker_base.SKIN` средняя длина ребра 0.0269,
//! максимум 0.16 при строчном чтении; 0.0315/0.51 — разорванный меш — при столбцовом). Скининг
//! обязан повторять эту арифметику. [`BonePose::matrix`] хранит её транспонированной для `glam`
//! (`glam::Mat4 * Vec4` столбцовый: строки движка — `glam`-СТОЛБЦАМИ, как у
//! [`crate::level::camera::engine_matrix3_to_glam`]); `matrix * point.extend(1.0)` даёт `Σ_r
//! point[r] * row_r[c] + translation[c]`, [`BonePose::transform_point`] — буквальная форма.

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};

use super::skel::{PositionKey, RotationKey, Skel, Track};

/// Умолчание `game.anispeed`: множитель времени анимации, скорости ходьбы
/// ([`crate::logic::movement::walking_speed`]) и поворота на месте
/// ([`crate::logic::movement::step_turn`]): темп всей игры.
///
/// Байты инструкций, не Hex-Rays: `sub_4908A0` — список умолчаний конфига, запись на `0x4909d4`:
/// `C7 04 24 00 00 C0 3F` (`mov dword [esp], 3FC00000h` = `1.5f`), `push offset "game.anispeed"`
/// (`0x682790`), `sub_48FFC0(key, default)`. В поставляемом `system.cfg` (47 байт:
/// `system.video.gamma`, `system.video.windowed`) ключа нет. Слайдер (`gameplay.anispeed.track`,
/// `sub_409D70`) зажимает позицию в `[0,1]` и отображает в `x*4.5 + 0.5` (`0.5..=5.0`, `1.5` на
/// `(1.5 - 0.5) * 0.222222 ≈ 0.222`; обратное — `sub_47FED0`).
///
/// НЕ `2.0` (`0x40000000`) из `.data` по `0x6F1EAC`: статический инициализатор, ctor `Person`
/// (`sub_441F00`) перезаписывает его до чтения: `*(float *)&dword_70C378 =
/// cfg_get_float("game.anispeed"); dword_6F1EAC = dword_70C378;` (два глобала — копии ОДНОГО
/// значения); чтение инициализатора гнало всех на 33 % быстрее (3.60 u/s вместо 2.70 u/s у
/// `p_st_walk`, `docs/bugs/2026-08-04-walk-speed-too-fast.md`). Запасное значение:
/// `crate::level::scene::GameScene::anispeed` читает ключ раз при загрузке уровня и кормит логику
/// (`crate::logic::movement::walking_speed`/`step_turn`, `GameScene::anim_seconds`) и рендер
/// (`crate::level::skin_pass::SkinPass::set_anispeed` через
/// `crate::level::gpu::GpuLevel::set_anispeed`); константа — то, что получает потребитель без
/// конфига: умолчание реестра `crate::core::config`.
pub const DEFAULT_ANISPEED: f32 = crate::core::config::DEFAULT_ANISPEED;

/// Предел смешивания `sub_4566E0` как доля длины НОВОГО клипа ([`Clip::blend_duration`]).
pub const BLEND_DURATION_CAP_FRACTION: f32 = 0.9;

/// Трансформ одной кости: перенос, поворот и матрица кости из них в конвенции строка/транспонирование из модуля.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BonePose {
    pub position: Vec3,
    pub rotation: Quat,
    matrix: Mat4,
}

impl BonePose {
    fn new(position: Vec3, rotation: Quat) -> Self {
        Self {
            position,
            rotation,
            matrix: bone_matrix(position, rotation),
        }
    }

    /// Матрица кости уже в конвенции, на которую должен умножать скининг; открыта для загрузки палитры матриц по костям.
    #[must_use]
    pub const fn matrix(&self) -> Mat4 {
        self.matrix
    }

    /// Применяет трансформ кости к точке в её локальном пространстве, буквально по формуле `sub_4567C0` (`out[c] = Σ_r local[r] * row_r[c] + position[c]`,
    /// `row_r` из сборки `sub_4B0EA0`, «Конвенция матрицы кости» в модуле), не полагаясь на столбцовое умножение `glam` на месте вызова.
    ///
    /// Для ЕДИНИЧНОГО `rotation` это равно `rotation.conjugate() * local + position`, но `rotation` не всегда единичный: запасной вариант `slerp` для почти
    /// параллельных ключей нарочно возвращает ненормализованный (модуль), и тождество расходится с формулой (до ~0.19 при величине 0.97). Тождество вместо формулы не подставлять.
    #[must_use]
    pub fn transform_point(&self, local: Vec3) -> Vec3 {
        self.matrix.transform_point3(local)
    }
}

/// Строит матрицу кости в столбцовой конвенции `glam` так, что `matrix * point.extend(1.0)` повторяет строчную арифметику `sub_4567C0`; строки движка становятся `glam`-СТОЛБЦАМИ.
fn bone_matrix(position: Vec3, rotation: Quat) -> Mat4 {
    // Компоненты `Quat` в SIMD-бэкендах лежат за `Deref`, не простыми именованными полями — читаем через него.
    let (x, y, z, w) = (rotation.x, rotation.y, rotation.z, rotation.w);
    let row0 = Vec3::new(
        1.0 - 2.0 * (y * y + z * z),
        2.0 * x * y - 2.0 * w * z,
        2.0 * x * z + 2.0 * w * y,
    );
    let row1 = Vec3::new(
        2.0 * x * y + 2.0 * w * z,
        1.0 - 2.0 * (x * x + z * z),
        2.0 * y * z - 2.0 * w * x,
    );
    let row2 = Vec3::new(
        2.0 * x * z - 2.0 * w * y,
        2.0 * y * z + 2.0 * w * x,
        1.0 - 2.0 * (x * x + y * y),
    );
    Mat4::from_cols(
        row0.extend(0.0),
        row1.extend(0.0),
        row2.extend(0.0),
        position.extend(1.0),
    )
}

/// Полная поза скелета: [`BonePose`] на кость в порядке костей [`Clip`]; корневой трек не включает (корневое движение в модуле).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pose {
    /// Делится с [`Clip`], породившим позу (и смешанными из неё), чтобы сэмплирование и смешивание не клонировали имена каждый кадр.
    names: Arc<[String]>,
    bones: Vec<BonePose>,
}

impl Pose {
    /// Кость `index` в порядке костей [`Clip`] (как [`Clip::bone_names`]).
    ///
    /// # Panics
    ///
    /// При `index >= ` числа костей, как индексация среза.
    #[must_use]
    pub fn bone(&self, index: usize) -> &BonePose {
        &self.bones[index]
    }

    /// Находит кость по имени без учёта регистра (в корпусе случайные заглавные у парных файлов). Имена не уникальны: 21 из 2461 `.SKEL` повторяют имя
    /// (без учёта регистра) на двух костях (два `Bip01 Tail1` в `datavz/Animations/Anims/Vehicles/bb_*.SKEL`). Возвращается индекс ПЕРВОЙ в порядке файла;
    /// последующий дубль достижим только числовым [`Pose::bone`].
    #[must_use]
    pub fn index_of(&self, bone_name: &str) -> Option<usize> {
        self.names
            .iter()
            .position(|name| name.eq_ignore_ascii_case(bone_name))
    }

    /// Смешивает эту («новую») позу с замороженным снимком `previous` ([`Pose`] «Смешивание» в модуле): `weight_of_self` — вес этой позы (поворот SLERP,
    /// позиция LERP). Кости, которых нет в `previous` (по имени без учёта регистра), смешиваются с полным весом к `self`.
    #[must_use]
    pub fn blend_from(&self, previous: &Pose, weight_of_self: f32) -> Pose {
        let mut out = Pose::default();
        self.blend_from_into(previous, weight_of_self, &mut out);
        out
    }

    /// [`Self::blend_from`] в готовый `out`: буфер костей переиспользуется (покадровый путь тел не выделяет память); результат тот же.
    pub fn blend_from_into(&self, previous: &Pose, weight_of_self: f32, out: &mut Pose) {
        out.names = Arc::clone(&self.names);
        out.bones.clear();
        out.bones
            .extend(
                self.names
                    .iter()
                    .zip(&self.bones)
                    .map(|(name, new_bone)| match previous.index_of(name) {
                        Some(previous_index) => {
                            blend_bone_pose(previous.bone(previous_index), new_bone, weight_of_self)
                        }
                        None => *new_bone,
                    }),
            );
    }
}

fn blend_bone_pose(previous: &BonePose, new: &BonePose, weight_of_new: f32) -> BonePose {
    let weight_of_previous = 1.0 - weight_of_new;
    let position = previous.position * weight_of_previous + new.position * weight_of_new;
    let rotation = slerp(previous.rotation, new.rotation, weight_of_new);
    BonePose::new(position, rotation)
}

/// Один разобранный `.SKEL` для сэмплирования (что такое клип — в модуле: нет иерархии и bind-позы).
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    skel: Skel,
    /// Максимум времени последнего ключа по всем трекам (с корнем); домен — «Скорость воспроизведения» в модуле.
    duration: f32,
    /// Имя на запись `skel.bones` в том же порядке; делится в каждую [`Pose`], чтобы смешивание не лезло в `Clip`.
    names: Arc<[String]>,
    /// Наибольшая длина вектора положения кости по всем ключам: поза любой кости лежит в шаре этого радиуса вокруг начала тела (смешивание и интерполяция выпуклые). Граница охвата для отсечения тел вне кадра ([`Self::bone_reach`]).
    bone_reach: f32,
}

impl Clip {
    /// Оборачивает разобранный `.SKEL`, один раз считая длительность и список имён костей.
    #[must_use]
    pub fn from_skel(skel: Skel) -> Self {
        let mut duration = track_max_time(&skel.root);
        for bone in &skel.bones {
            duration = duration.max(track_max_time(&bone.track));
        }
        let names = skel.bones.iter().map(|bone| bone.name.clone()).collect();
        let bone_reach = skel
            .bones
            .iter()
            .flat_map(|bone| bone.track.position.iter())
            .map(|key| vec3_from_disk(key).length())
            .fold(0.0_f32, f32::max);
        Self {
            skel,
            duration,
            names,
            bone_reach,
        }
    }

    /// Дальше этого от начала тела кость в позе этого клипа (и любой смеси с ним) не уходит: наибольшая длина вектора положения по всем ключам. Верхняя граница, а не измеренный габарит.
    #[must_use]
    pub const fn bone_reach(&self) -> f32 {
        self.bone_reach
    }

    /// Максимум времени последнего ключа по всем трекам (с корнем); домен как у аргумента [`Self::sample`] («Скорость воспроизведения» в модуле).
    #[must_use]
    pub const fn duration(&self) -> f32 {
        self.duration
    }

    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn bone_names(&self) -> impl Iterator<Item = &str> {
        self.skel.bones.iter().map(|bone| bone.name.as_str())
    }

    /// Сэмплирует трек каждой именованной кости в `time_seconds` (уже масштабированном на `anispeed`). Корневой трек НЕ включает — [`Self::root_offset`].
    #[must_use]
    pub fn sample(&self, time_seconds: f32) -> Pose {
        let mut out = Pose::default();
        self.sample_into(time_seconds, &mut out);
        out
    }

    /// [`Self::sample`] в готовый `out`: буфер костей переиспользуется, результат тот же.
    pub fn sample_into(&self, time_seconds: f32, out: &mut Pose) {
        out.names = Arc::clone(&self.names);
        out.bones.clear();
        out.bones.extend(self.skel.bones.iter().map(|bone| {
            let position = sample_position(&bone.track.position, time_seconds);
            let rotation = sample_rotation(&bone.track.rotation, time_seconds);
            BonePose::new(position, rotation)
        }));
    }

    /// Срезает запрошенную длительность смешивания до `0.9 * self.duration()` (`sub_4566E0`, «Смешивание» в модуле); не превышающее предел (и обычное `0.0` «мгновенный разрез») возвращается как есть.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn blend_duration(&self, requested: f32) -> f32 {
        requested.min(BLEND_DURATION_CAP_FRACTION * self.duration())
    }

    /// Сэмплирует только ПОЗИЦИЮ корневого трека в `time_seconds` — корневое движение. Поворот корня в декомпилированном образе не читается, поэтому `root_rotation` нет.
    #[must_use]
    pub fn root_offset(&self, time_seconds: f32) -> Vec3 {
        sample_position(&self.skel.root.position, time_seconds)
    }
}

fn track_max_time(track: &Track) -> f32 {
    let rotation_max = track.rotation.last().map_or(0.0, |key| key.time);
    let position_max = track.position.last().map_or(0.0, |key| key.time);
    rotation_max.max(position_max)
}

fn vec3_from_disk(key: &PositionKey) -> Vec3 {
    Vec3::new(key.x, key.y, key.z)
}

fn quat_from_disk(key: &RotationKey) -> Quat {
    // «Порядок компонент» в модуле: не перестановка байт, а прямая подача дисковых полей в `from_xyzw` `(x, y, z, w)`.
    Quat::from_xyzw(key.x, key.y, key.z, key.w)
}

/// Находит два ключа, окружающие внутреннее `time`, и долю между ними, для среза `keys`, о котором оба вызывающих уже знают, что он содержит минимум два ключа и `first.time < time < last.time`.
///
/// `span` (`keys[next].time - keys[prev].time`) строго `> 0.0`, запасной вариант нулевого интервала не нужен: `next` — первый индекс `partition_point`, чьё время `> time`
/// (по предикату `key.time <= time`), `prev = next - 1` — последний с временем `<= time`; равенство `keys[prev].time == keys[next].time` по транзитивности дало бы
/// `keys[next].time <= time`, вопреки `keys[next].time > time` — независимо от того, делит ли отметку времени какая-то ДРУГАЯ пара ключей трека.
fn straddle<T>(keys: &[T], time: f32, time_of: impl Fn(&T) -> f32) -> (usize, usize, f32) {
    let next = keys.partition_point(|key| time_of(key) <= time);
    let prev = next - 1;
    let fraction = (time - time_of(&keys[prev])) / (time_of(&keys[next]) - time_of(&keys[prev]));
    (prev, next, fraction)
}

/// `sub_440100`/`KeyAnimation::getTranslation`: ручной `upper_bound` + LERP, кламп с обоих концов, цикла нет. Пустой трек даёт ноль, а не панику; `NaN` во `time` (достижимо, если у вызывающего `anispeed` делит на ноль выше) клампится к первому ключу вместо недотока индекса в [`straddle`]: `NaN <= x` и `NaN >= x` оба `false`, концевые клампы его не поймали бы. `+-inf` не требует: `+inf >= last.time` и `-inf <= first.time` истинны, клампы справляются.
fn sample_position(keys: &[PositionKey], time: f32) -> Vec3 {
    let Some(first) = keys.first() else {
        return Vec3::ZERO;
    };
    if keys.len() == 1 || time.is_nan() || time <= first.time {
        return vec3_from_disk(first);
    }
    let last = keys.last().expect("checked non-empty above");
    if time >= last.time {
        return vec3_from_disk(last);
    }

    let (prev, next, f) = straddle(keys, time, |key| key.time);
    vec3_from_disk(&keys[prev]) * (1.0 - f) + vec3_from_disk(&keys[next]) * f
}

/// `sub_440010`/`KeyAnimation::getRotation`: ручной `upper_bound` + SLERP через [`slerp`], кламп с обоих концов, цикла нет. Пустой трек — [`Quat::IDENTITY`], а не паника; `NaN` во `time` клампится к первому ключу ([`sample_position`]).
fn sample_rotation(keys: &[RotationKey], time: f32) -> Quat {
    let Some(first) = keys.first() else {
        return Quat::IDENTITY;
    };
    if keys.len() == 1 || time.is_nan() || time <= first.time {
        return quat_from_disk(first);
    }
    let last = keys.last().expect("checked non-empty above");
    if time >= last.time {
        return quat_from_disk(last);
    }

    let (prev, next, f) = straddle(keys, time, |key| key.time);
    slerp(quat_from_disk(&keys[prev]), quat_from_disk(&keys[next]), f)
}

/// `sub_4B0B70`: примитив SLERP, общий для сэмплирования поворота ключей и смешивания клипов («Сэмплирование ключей» и «Смешивание» в модуле); `weight` — вес `q1`. Три случая по порядку:
/// 1. дальше прямого угла (`dot < 0`) — `q1` сперва отрицается, чтобы идти кратчайшей дугой (`q` и `-q` — один поворот; иначе трек со сменой знака на соседних ключах крутился бы длинным путём);
/// 2. в пределах `1e-3` от параллельных `sin(omega)` слишком мал для деления — запасной покомпонентный LERP, **нарочно НЕ нормализован**, как у оригинала (модуль);
/// 3. иначе обычный SLERP: веса `sin(omega*(1-t))/sin(omega)` и `sin(omega*t)/sin(omega)`.
fn slerp(q0: Quat, q1: Quat, weight: f32) -> Quat {
    let mut q1 = q1;
    let mut dot = q0.dot(q1);
    if dot < 0.0 {
        q1 = -q1;
        dot = -dot;
    }
    if 1.0 - dot <= 0.001 {
        return q0 * (1.0 - weight) + q1 * weight;
    }
    let omega = dot.acos();
    let sin_omega = omega.sin();
    let w0 = (omega * (1.0 - weight)).sin() / sin_omega;
    let w1 = (omega * weight).sin() / sin_omega;
    q0 * w0 + q1 * w1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::skel::Bone;

    fn key_pos(time: f32, x: f32, y: f32, z: f32) -> PositionKey {
        PositionKey { time, x, y, z }
    }

    fn key_rot(time: f32, q: Quat) -> RotationKey {
        RotationKey {
            time,
            x: q.x,
            y: q.y,
            z: q.z,
            w: q.w,
        }
    }

    fn one_bone_skel(name: &str, track: Track) -> Skel {
        Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![Bone {
                name: name.to_owned(),
                track,
            }],
        }
    }

    #[test]
    fn rotation_key_fields_are_read_as_x_y_z_w_not_reordered() {
        // Поворот на 90° вокруг Z: (x=0, y=0, z=sin45, w=cos45). Чтение дисковых полей с `w` первым дало бы поворот вокруг X и двигало бы совсем другую точку.
        let half = std::f32::consts::FRAC_PI_4;
        let z_rotation = Quat::from_xyzw(0.0, 0.0, half.sin(), half.cos());
        let track = Track {
            rotation: vec![key_rot(0.0, z_rotation)],
            position: vec![],
        };
        let skel = one_bone_skel("bone", track);
        let clip = Clip::from_skel(skel);

        let pose = clip.sample(0.0);
        let rotated = pose.bone(0).rotation * Vec3::X;
        // Поворот на +90° вокруг Z переводит +X в +Y; неверно разобранный поворот вокруг X оставил бы +X.
        assert!(
            rotated.distance(Vec3::Y) < 1.0e-5,
            "expected +X rotated to +Y, got {rotated:?}"
        );
    }

    /// Независимая транскрипция строчной формулы `sub_4B0EA0` («Конвенция матрицы кости» в модуле), набранная заново, а не вызовом боевой `bone_matrix`: эталон для [`bone_matrix_applies_the_row_vector_formula_from_the_disassembly`], а не тождество с сопряжённым кватернионом (оно совпадает только для ЕДИНИЧНОГО кватерниона, [`BonePose::transform_point`]).
    fn disassembly_rows(q: Quat) -> (Vec3, Vec3, Vec3) {
        let (x, y, z, w) = (q.x, q.y, q.z, q.w);
        (
            Vec3::new(
                1.0 - 2.0 * (y * y + z * z),
                2.0 * x * y - 2.0 * w * z,
                2.0 * x * z + 2.0 * w * y,
            ),
            Vec3::new(
                2.0 * x * y + 2.0 * w * z,
                1.0 - 2.0 * (x * x + z * z),
                2.0 * y * z - 2.0 * w * x,
            ),
            Vec3::new(
                2.0 * x * z - 2.0 * w * y,
                2.0 * y * z + 2.0 * w * x,
                1.0 - 2.0 * (x * x + y * y),
            ),
        )
    }

    #[test]
    fn bone_matrix_applies_the_row_vector_formula_from_the_disassembly() {
        // Поворот по общей оси (не вдоль осей) и точка с тремя различными ненулевыми компонентами: каждая из `row0`/`row1`/`row2` вносит различимый вклад, перестановка строк или перевёрнутый знак меняет ответ (поворот вокруг Z на `(1, 0, 0)` задействует только `row0`).
        let rotation = Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0).normalize(), 1.1);
        let position = Vec3::new(1.0, 2.0, 3.0);
        let bone = BonePose::new(position, rotation);
        let local = Vec3::new(2.0, -3.0, 5.0);

        let (row0, row1, row2) = disassembly_rows(rotation);
        let expected = local.x * row0 + local.y * row1 + local.z * row2 + position;

        let got = bone.transform_point(local);
        assert!(
            got.distance(expected) < 1.0e-4,
            "expected the disassembled row-vector formula's result {expected:?}, got {got:?}"
        );

        // Проверка, что фикстура поймала бы наивное (нетранспонированное) чтение, иначе прохождение выше ничего не значит.
        let wrong_naive = position + rotation * local;
        assert!(expected.distance(wrong_naive) > 0.5);
    }

    #[test]
    fn position_before_the_first_key_clamps_to_it() {
        let track = Track {
            rotation: vec![],
            position: vec![key_pos(1.0, 10.0, 0.0, 0.0), key_pos(2.0, 20.0, 0.0, 0.0)],
        };
        assert_eq!(
            sample_position(&track.position, -5.0),
            Vec3::new(10.0, 0.0, 0.0)
        );
    }

    #[test]
    fn position_after_the_last_key_clamps_to_it() {
        let track = Track {
            rotation: vec![],
            position: vec![key_pos(1.0, 10.0, 0.0, 0.0), key_pos(2.0, 20.0, 0.0, 0.0)],
        };
        assert_eq!(
            sample_position(&track.position, 50.0),
            Vec3::new(20.0, 0.0, 0.0)
        );
    }

    #[test]
    fn position_between_two_keys_lerps() {
        let keys = vec![key_pos(0.0, 0.0, 0.0, 0.0), key_pos(2.0, 10.0, 20.0, 30.0)];
        let got = sample_position(&keys, 0.5);
        assert_eq!(got, Vec3::new(2.5, 5.0, 7.5));
    }

    #[test]
    fn an_empty_position_track_samples_to_zero_without_panicking() {
        assert_eq!(sample_position(&[], 0.0), Vec3::ZERO);
    }

    #[test]
    fn a_nan_position_time_clamps_to_the_first_key_without_panicking() {
        // `NaN` проваливает и `time <= first.time`, и `time >= last.time`, поэтому без явной защиты попал бы в `straddle` и недотёк `next - 1` (`partition_point` даёт `0`, когда предикат нигде не выполнен). `+-inf` защиты не требуют: концевые клампы их ловят.
        let keys = vec![key_pos(1.0, 10.0, 0.0, 0.0), key_pos(2.0, 20.0, 0.0, 0.0)];
        assert_eq!(sample_position(&keys, f32::NAN), Vec3::new(10.0, 0.0, 0.0));
        assert_eq!(
            sample_position(&keys, f32::NEG_INFINITY),
            Vec3::new(10.0, 0.0, 0.0)
        );
        assert_eq!(
            sample_position(&keys, f32::INFINITY),
            Vec3::new(20.0, 0.0, 0.0)
        );
    }

    #[test]
    fn rotation_slerp_takes_the_shortest_arc_between_a_key_and_its_negation() {
        // `q` и `-q` — один поворот; на полпути между ними должен выйти он же (конечный, не NaN): без переворота `dot < 0` идёт `acos(-1)` и деление на `sin(pi) == 0`.
        let q = Quat::IDENTITY;
        let keys = vec![key_rot(0.0, q), key_rot(1.0, -q)];
        let got = sample_rotation(&keys, 0.5);
        assert!(got.is_finite(), "expected a finite quaternion, got {got:?}");
        let rotated = got * Vec3::X;
        assert!(
            rotated.distance(Vec3::X) < 1.0e-4,
            "expected the identity rotation, got {got:?} (rotates +X to {rotated:?})"
        );
    }

    #[test]
    fn rotation_near_parallel_keys_fall_back_to_un_normalized_lerp() {
        // Два нарочно неединичных «ключа» достаточно близко (dot > 1 - 1e-3) для запасной ветки: оригинал её не нормализует, покомпонентный результат обязан сохранить эту величину, а не вернуться к единичной.
        let q0 = Quat::from_xyzw(0.0, 0.0, 0.0, 1.0);
        let q1 = Quat::from_xyzw(0.0, 0.0, 0.0, 1.1);
        let got = slerp(q0, q1, 0.5);
        assert!(
            (got.length() - 1.05).abs() < 1.0e-5,
            "expected an un-normalized lerp of length 1.05, got length {}",
            got.length()
        );
    }

    #[test]
    fn slerp_threshold_switches_between_unnormalized_fallback_and_true_slerp() {
        // Прямой LERP единичных кватернионов — хорда строго внутри единичной сферы для любых двух РАЗНЫХ поворотов, настоящий SLERP остаётся на ней: длина, а не формула веса, различает ветки при `dot` рядом с `1.0`.
        let identity = Quat::IDENTITY;

        // dot = cos(angle / 2); `angle` ставит `dot` чуть внутрь отсечки `1e-3` (`1.0 - dot == 5e-4`).
        let inside = Quat::from_axis_angle(Vec3::Z, 2.0 * 0.9995_f32.acos());
        assert!(
            (identity.dot(inside) - 0.9995).abs() < 1.0e-4,
            "fixture drifted: dot = {}",
            identity.dot(inside)
        );
        let inside_result = slerp(identity, inside, 0.5);
        assert!(
            (inside_result.length() - 1.0).abs() > 5.0e-5,
            "expected the un-normalized fallback (measurably non-unit length), got length {}",
            inside_result.length()
        );

        // dot = 0.998, чуть вне отсечки (`1.0 - dot == 2e-3`).
        let outside = Quat::from_axis_angle(Vec3::Z, 2.0 * 0.998_f32.acos());
        assert!(
            (identity.dot(outside) - 0.998).abs() < 1.0e-4,
            "fixture drifted: dot = {}",
            identity.dot(outside)
        );
        let outside_result = slerp(identity, outside, 0.5);
        assert!(
            (outside_result.length() - 1.0).abs() < 1.0e-5,
            "expected the true SLERP (unit length), got length {}",
            outside_result.length()
        );
    }

    #[test]
    fn rotation_between_two_keys_slerps() {
        let q0 = Quat::IDENTITY;
        let q1 = Quat::from_axis_angle(Vec3::Z, std::f32::consts::FRAC_PI_2);
        let keys = vec![key_rot(0.0, q0), key_rot(1.0, q1)];
        let got = sample_rotation(&keys, 0.5);
        let expected = Quat::from_axis_angle(Vec3::Z, std::f32::consts::FRAC_PI_4);
        assert!(
            got.angle_between(expected) < 1.0e-4,
            "expected the halfway rotation, got {got:?}"
        );
    }

    #[test]
    fn an_empty_rotation_track_samples_to_identity_without_panicking() {
        assert_eq!(sample_rotation(&[], 0.0), Quat::IDENTITY);
    }

    #[test]
    fn a_nan_rotation_time_clamps_to_the_first_key_without_panicking() {
        let q0 = Quat::from_axis_angle(Vec3::Z, 0.4);
        let q1 = Quat::from_axis_angle(Vec3::Z, 1.2);
        let keys = vec![key_rot(1.0, q0), key_rot(2.0, q1)];
        assert_eq!(sample_rotation(&keys, f32::NAN), q0);
    }

    #[test]
    fn rotation_and_position_sample_independently_when_key_counts_differ() {
        let track = Track {
            rotation: vec![key_rot(0.0, Quat::IDENTITY)],
            position: vec![key_pos(0.0, 0.0, 0.0, 0.0), key_pos(4.0, 8.0, 0.0, 0.0)],
        };
        let skel = one_bone_skel("bone", track);
        let clip = Clip::from_skel(skel);
        let pose = clip.sample(2.0);
        assert_eq!(pose.bone(0).position, Vec3::new(4.0, 0.0, 0.0));
        assert_eq!(pose.bone(0).rotation, Quat::IDENTITY);
    }

    #[test]
    fn duration_is_the_maximum_last_key_time_across_every_track() {
        // Корневой трек нарочно несёт общий максимум (20.0, заметно больше 9.0 кости): если `Clip::from_skel` перестанет сворачивать корень в максимум, фикстура только из костей всё равно (ошибочно) прошла бы, поэтому она устроена так, чтобы включение корня было существенным.
        let skel = Skel {
            version: 0x8001,
            root: Track {
                rotation: vec![],
                position: vec![key_pos(20.0, 0.0, 0.0, 0.0)],
            },
            bones: vec![Bone {
                name: "bone".to_owned(),
                track: Track {
                    rotation: vec![key_rot(9.0, Quat::IDENTITY)],
                    position: vec![key_pos(1.0, 0.0, 0.0, 0.0)],
                },
            }],
        };
        let clip = Clip::from_skel(skel);
        assert_eq!(clip.duration(), 20.0);
    }

    #[test]
    fn blend_duration_returns_the_request_unchanged_when_already_under_the_cap() {
        let skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(10.0, Quat::IDENTITY)],
                position: vec![],
            },
        );
        let clip = Clip::from_skel(skel);
        assert_eq!(clip.duration(), 10.0);
        // 0.5 с заметно меньше 0.9 * 10.0 == 9.0.
        assert_eq!(clip.blend_duration(0.5), 0.5);
        // Случай «мгновенный разрез» инициализации персонажа.
        assert_eq!(clip.blend_duration(0.0), 0.0);
    }

    #[test]
    fn blend_duration_caps_at_ninety_percent_of_the_clip_length() {
        let skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(10.0, Quat::IDENTITY)],
                position: vec![],
            },
        );
        let clip = Clip::from_skel(skel);
        assert_eq!(clip.blend_duration(20.0), 9.0);
    }

    #[test]
    fn root_offset_samples_only_the_root_tracks_position() {
        let skel = Skel {
            version: 0x8001,
            root: Track {
                rotation: vec![key_rot(0.0, Quat::from_axis_angle(Vec3::Z, 1.0))],
                position: vec![key_pos(0.0, 1.0, 2.0, 3.0)],
            },
            bones: vec![],
        };
        let clip = Clip::from_skel(skel);
        assert_eq!(clip.root_offset(0.0), Vec3::new(1.0, 2.0, 3.0));
        // У корневого трека своих костей нет.
        assert_eq!(clip.bone_names().count(), 0);
    }

    #[test]
    fn the_root_track_never_becomes_an_extra_bone_in_the_sampled_pose() {
        // Корневой трек со значениями, заведомо неверными при утечке в список костей, рядом с одной настоящей костью: мутация «корень становится костью N+1» меняет и число костей, и то, что лежит в индексе 0.
        let skel = Skel {
            version: 0x8001,
            root: Track {
                rotation: vec![key_rot(0.0, Quat::from_axis_angle(Vec3::Z, 1.0))],
                position: vec![key_pos(0.0, 100.0, 200.0, 300.0)],
            },
            bones: vec![Bone {
                name: "only_named_bone".to_owned(),
                track: Track {
                    rotation: vec![key_rot(0.0, Quat::IDENTITY)],
                    position: vec![key_pos(0.0, 1.0, 2.0, 3.0)],
                },
            }],
        };
        let clip = Clip::from_skel(skel);
        assert_eq!(clip.bone_names().count(), 1);
        let pose = clip.sample(0.0);
        assert_eq!(pose.bone(0).position, Vec3::new(1.0, 2.0, 3.0));
    }

    #[test]
    fn bone_names_are_looked_up_case_insensitively() {
        let skel = one_bone_skel("Bip01 Head", Track::default());
        let clip = Clip::from_skel(skel);
        let pose = clip.sample(0.0);
        assert_eq!(pose.index_of("bip01 head"), Some(0));
        assert_eq!(pose.index_of("BIP01 HEAD"), Some(0));
        assert_eq!(pose.index_of("nonexistent"), None);
    }

    #[test]
    fn index_of_a_duplicate_name_returns_the_first_matching_bone() {
        // 21 из 2461 `.SKEL` повторяют имя кости (без учёта регистра), см. `Pose::index_of`; `Skel` этого не запрещает, поэтому дубль строится напрямую, настоящий файл не нужен.
        let skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![
                Bone {
                    name: "Bip01 Tail1".to_owned(),
                    track: Track::default(),
                },
                Bone {
                    name: "bip01 tail1".to_owned(),
                    track: Track::default(),
                },
            ],
        };
        let clip = Clip::from_skel(skel);
        let pose = clip.sample(0.0);
        assert_eq!(pose.index_of("BIP01 TAIL1"), Some(0));
    }

    #[test]
    fn blend_from_weights_self_as_the_new_pose() {
        let previous_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(0.0, Quat::IDENTITY)],
                position: vec![key_pos(0.0, 0.0, 0.0, 0.0)],
            },
        );
        let new_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(0.0, Quat::IDENTITY)],
                position: vec![key_pos(0.0, 10.0, 0.0, 0.0)],
            },
        );
        let previous_pose = Clip::from_skel(previous_skel).sample(0.0);
        let new_clip = Clip::from_skel(new_skel);
        let new_pose = new_clip.sample(0.0);

        let blended = new_pose.blend_from(&previous_pose, 0.25);
        assert!(
            (blended.bone(0).position.x - 2.5).abs() < 1.0e-5,
            "expected 25% toward the new pose, got {:?}",
            blended.bone(0).position
        );
    }

    #[test]
    fn blend_from_at_weight_one_is_exactly_the_new_pose() {
        let previous_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![],
                position: vec![key_pos(0.0, 99.0, 0.0, 0.0)],
            },
        );
        let new_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![],
                position: vec![key_pos(0.0, 10.0, 0.0, 0.0)],
            },
        );
        let previous_pose = Clip::from_skel(previous_skel).sample(0.0);
        let new_pose = Clip::from_skel(new_skel).sample(0.0);

        let blended = new_pose.blend_from(&previous_pose, 1.0);
        assert_eq!(blended.bone(0).position, new_pose.bone(0).position);
    }

    #[test]
    fn blend_from_uses_the_new_pose_fully_for_a_bone_the_previous_pose_lacks() {
        let previous_skel = Skel {
            version: 0x8001,
            root: Track::default(),
            bones: vec![],
        };
        let new_skel = one_bone_skel(
            "only_in_new",
            Track {
                rotation: vec![],
                position: vec![key_pos(0.0, 5.0, 0.0, 0.0)],
            },
        );
        let previous_pose = Clip::from_skel(previous_skel).sample(0.0);
        let new_pose = Clip::from_skel(new_skel).sample(0.0);

        let blended = new_pose.blend_from(&previous_pose, 0.0);
        assert_eq!(blended.bone(0).position, new_pose.bone(0).position);
    }

    #[test]
    fn blend_from_slerps_between_two_distinct_nontrivial_rotations() {
        // Два поворота вокруг РАЗНЫХ осей и вес вне `0.0`/`1.0`/`0.5`: `Quat::IDENTITY` или пустой трек (у всех прочих тестов смешивания) пережили бы перестановку аргументов slerp, подмену `weight`/`1.0 - weight` или «просто вернуть новый поворот» — эта фикстура нет.
        let q_previous = Quat::from_axis_angle(Vec3::Z, 0.2);
        let q_new = Quat::from_axis_angle(Vec3::Y, 1.3);
        let previous_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(0.0, q_previous)],
                position: vec![],
            },
        );
        let new_skel = one_bone_skel(
            "bone",
            Track {
                rotation: vec![key_rot(0.0, q_new)],
                position: vec![],
            },
        );
        let previous_pose = Clip::from_skel(previous_skel).sample(0.0);
        let new_pose = Clip::from_skel(new_skel).sample(0.0);

        let weight_of_new = 0.3;
        let blended = new_pose.blend_from(&previous_pose, weight_of_new);

        let expected = slerp(q_previous, q_new, weight_of_new);
        // Фикстура обязана быть асимметричной, иначе перестановка аргументов совпала бы случайно.
        let swapped_arguments = slerp(q_new, q_previous, weight_of_new);
        assert!(
            expected.angle_between(swapped_arguments) > 0.05,
            "fixture isn't discriminating: swapped-argument slerp agrees with the expected one"
        );

        assert!(
            blended.bone(0).rotation.angle_between(expected) < 1.0e-4,
            "expected slerp(previous, new, weight_of_new) == {expected:?}, got {:?}",
            blended.bone(0).rotation
        );
    }
}
