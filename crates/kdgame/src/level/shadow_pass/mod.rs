//! Тени персонажей — ветка `ComplexShadow` иерархии `Shadows::BaseShadow`.
//!
//! Адреса: `sub_4516E0`/`sub_451270` выбирают `NullShadow`/`SimpleShadow`/`ComplexShadow` по
//! `system.video.shadowquality`; `sub_43DE80`/`sub_43E140` — конструкторы `ComplexShadow`;
//! `sub_43F230` — перестроение; `sub_43EA80` проецирует меш владельца в пространство текселей и
//! помечает рёбра силуэта; `sub_43EA30` + `sub_451500` растеризуют рёбра в буфер покрытия;
//! `sub_451F10` меряет силуэт; `sub_43D2E0` — базис, перпендикулярный свету; `sub_451990` —
//! направление света; `sub_451BB0` — непрозрачность; `sub_43D260` — частота перестроений.
//!
//! # Почему не круглое пятно
//!
//! Оригинал меряет ДЕФОРМИРОВАННЫЙ меш владельца (`sub_451F10` для `SimpleShadow`, `sub_43EA80` для
//! `ComplexShadow`): вершины в мировую матрицу, min/max на двух осях, перпендикулярных свету, и
//! минимум вдоль света; констант радиуса, таблиц размеров по видам и масштаба от роста нет.
//! `ComplexShadow` растеризует КОНТУР проекции в динамическую текстуру, тень повторяет позу, а не
//! эллипс.
//!
//! # Направление света — всегда константа (`sub_451990`)
//!
//! `sub_451990` обходит глобальный список света (`dword_70C560`), при пустом берёт зашитое
//! направление. На всех 32 картах список пуст (`light(...)` в `.mllev` — мёртвые остатки редактора;
//! тот же пустой список у `sub_451BB0`). [`LIGHT_DIR`] и [`SHADOW_ALPHA`] — с ДИЗАССЕМБЛЕРА, не
//! Hex-Rays (он трижды путал float-immediate):
//!
//! ```text
//! sub_451990, empty-light-list fallback:
//!   v19 = _mm_sqrt_pd((__m128d)0x3FFFAE1471EB8520uLL).m128d_f64[0];   ; 0x3FFFAE1471EB8520 = 1.98
//!   *a1    = (1.0 / v19) * 0.69999999;   ; 0.69999999 == 0.7f (Hex-Rays's usual off-by-a-ulp print)
//!   a1[1]  = (1.0 / v19) * 0.69999999;
//!   a1[2]  = v19 * -1.0;                 (read: (1.0 / v19) * -1.0)
//! ```
//!
//! Базис `sub_43D2E0` строится из него; `1.98 == 0.7² + 0.7² + 1.0²`: `normalize(0.7, 0.7, -1.0)`
//! (`the_light_dir_fallback_is_the_normalized_0_7_0_7_neg_1_vector`). Запасная непрозрачность
//! `sub_451BB0` — `0.94999999` (`0.95` в `f32`, `shadow_alpha_matches_the_f32_rounding_of_0_95`);
//! `sub_4233D0` кладёт её в альфу цвета вершины.
//!
//! # Текстура силуэта
//!
//! `sub_43F230` перерисовывает контур в 4 шага (порт — один в один):
//!
//! 1. Размер: оба ctor (`sub_43DE80` @ `0x43DE80`, `sub_43E140` @ `0x43E140`): `width = height = 1
//!   << system.video.shadowquality`, выше `8` — `CasusImprovisus`; по умолчанию `6`: 64x64
//!    ([`SILHOUETTE_EDGE`]).
//! 2. Проекция (`sub_43EA80`): вершины в базис света ([`light_basis`], столбцы `u`, `v`, `d`),
//!    границы `(u, v)` на текстуру без полей: `tx = (int)((pu - min_u) * (w - 1) / (max_u -
//!   min_u))`, `ty = (int)((h - 1) - (pv - min_v) * (h - 1) / (max_v - min_v))`; `+v` ВВЕРХ,
//!    поэтому `SHADOW_TRIANGLE_UVS` переворачивает `V`.
//! 3. Контур (`sub_43EA80` + `sub_43EA30` + `sub_451500`): оригинал держит таблицу смежности рёбер
//!    и оценивает (`0` у внутренних, `+-2` у силуэтных), рисуя ненулевые в `i16`-буфер ПОКРЫТИЯ по
//!    одному пикселю на строку (`sub_451500` — Брезенхем сверху вниз на `|dy|` строк, нижняя
//!    полуоткрыта). `SilhouetteRaster::add_triangle` — тот же буфер без таблицы: треугольник в
//!    положительную площадь, ребро `+1`/`-1` по направлению вниз/вверх; внутреннее проходят два
//!    треугольника навстречу, дельты гасятся ТОЧНО, силуэтное — `+-2`
//!    (`interior_edges_cancel_and_silhouette_edges_double`).
//! 4. Заливка (хвост `sub_43F230`): линейный проход с бегущей `i16`-суммой: нулевая — `0x00000000`,
//!    иначе `0xAF000000` (`v22 ^= 0xAF000000` на переходе, затравка `-1358954496 == 0xAF000000`,
//!    первый участок вне контура прозрачный): ненулевая намотка, не «залить габарит»; RGB = 0, альфа
//!    [`SILHOUETTE_ALPHA`] = `0xAF`; буфер обнуляется.
//!
//! Материал `person_complex_shadow` (`this + 8` ctor): `map _absent_ / blendfunc blend / alphagen
//! vertex / alphafunc gt0`, как у `person_simple_shadow`.
//!
//! # Качество 1: `SimpleShadow`
//!
//! `sub_4516E0` по `system.video.shadowquality`: `0` — `NullShadow`, `1` — `SimpleShadow`
//! (`sub_451D30`, материал `person_simple_shadow`, текстура `textures.sys/simpleshadow.tga` через
//! `vt+36`), иначе `ComplexShadow`. `SimpleShadow::Update` (`sub_4522E0`) — тот же частотный
//! гейт и базис света (`sub_43D2E0`), но вместо `sub_43F230` зовёт `sub_451F10`: габарит
//! деформированного меша в БАЗИСЕ СВЕТА (матрица `this + 28` из `sub_43D2E0`) и самая низкая точка вдоль света, без растеризации. Порт:
//! [`ShadowPass::set_simple_texture`] кладёт пятно во все слои, четырёхугольник строит тот же [`quad_corners`], что у силуэта (габарит в базисе света); пятно 128x128, чёрное с мягкой альфой (центр 86 из 255).
//! {ВЫВ} превращение габарита в декаль (`mgr->vt[17]`) не прочитано — как у `ComplexShadow`, один плоский четырёхугольник.
//!
//! # Геометрия
//!
//! Мировые вершины тени оригинал берёт из неразрешённого косвенного вызова (`sub_450F50`,
//! `mgr->vt[17]`, слот без RTTI-имени), вероятно декаль, обрезанная по полигонам земли.
//! ОТСТУПЛЕНИЕ: порт строит ОДИН плоский четырёхугольник: углы `(u, v)`-габарита `sub_43EA80`
//! (полтексела, `SHADOW_TRIANGLE_UVS`) проецируются ВДОЛЬ [`LIGHT_DIR`] на плоскость на высоте
//! ног ([`project_along_light`]): на ровной гекс-земле то же, что декаль, на склоне и лестнице —
//! нет.
//!
//! # Частота перестроений
//!
//! `sub_43D260`: основа — `system.video.shadowrate` (`0.1` с,
//! [`crate::core::config::VideoConfig::shadow_rate`]), умноженная на [`rebuild_multiplier`]: флаги
//! владельца (`entity+344` = маска строки матрицы клипов `+0x158`, номер бита = [`Action`]):
//! `Lazy`/`Stay` (`& 3`) — `10`; `Death` (`0x80`) — при первом взгляде на мёртвого запоминается
//! время (`this+136`, до этого `-1`), через `10` с после него множитель `1000` и больше не
//! возвращается к прежнему. Гейт `sub_4522E0`/`sub_43F080`: `now - last > множитель * rate` либо
//! тень ещё ни разу не строилась. {ДИЗ 0x43D260, 0x4522E0, 0x43CE20: `+132 = 0`, `+136 = -1.0`,
//! `+172/+173 = 0/1`}. Между перестроениями рисуются кэшированные углы
//! (`ShadowState::last_update`), позиция и базис света не обновляются.

use super::skin_pass::SkinPass;
use crate::level::gpu::shared;
use crate::logic::shadow_cast;
use crate::model::species::Action;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use std::sync::Arc;

#[cfg(test)]
mod tests;

/// Предел вершин одной тени, спроецированной на геометрию уровня ([`shadow_cast::MAX_TRIANGLES`] треугольников): под него выделяется буфер вершин на тело.
const MAX_VERTICES_PER_SHADOW: usize = shadow_cast::MAX_TRIANGLES * 3;

/// Запасная непрозрачность `sub_451BB0` при пустом списке света (`0.94999999` в дизассемблере); запечена
/// в альфу вершин (`sub_4233D0`: `(int)(mag*255.0) << 24`), не uniform.
pub const SHADOW_ALPHA: f32 = 0.95;

/// Запасное направление света `sub_451990`, уже нормализованное. `Vec3::new` в `const` не может
/// `.normalize()`, поэтому компоненты записаны литералами, а
/// `the_light_dir_fallback_is_the_normalized_0_7_0_7_neg_1_vector` сверяет их с рантайм-расчётом.
pub const LIGHT_DIR: Vec3 = Vec3::new(0.497_468_35, 0.497_468_35, -0.710_669_04);

/// Ниже этой сырой длины векторного произведения `d` считается параллельной `+X`, и [`light_basis`]
/// берёт произведение с `+Y` (литерал `0.0099999998` в `sub_43D2E0`). [`LIGHT_DIR`] сюда не попадает.
const DEGENERATE_CROSS_THRESHOLD: f32 = 0.01;

/// Дефолт `system.video.shadowquality`. Конструкторы `ComplexShadow` (`sub_43DE80` @ `0x43DE80`,
/// `sub_43E140` @ `0x43E140`) читают ключ трижды (`width = 1 << quality`, `height`, `row_shift`), выше `8`
/// бросают `CasusImprovisus`. Порт читает ключ при создании прохода (`level/gpu/create.rs`, [`silhouette_edge_for_quality`]); эта константа — умолчание `6`, оно же сторона силуэта для тестов.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
const SHADOW_QUALITY: u32 = 6;

/// Ребро текстуры силуэта в текселях: `1 << SHADOW_QUALITY` = 64; квадрат, как у оригинала.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub const SILHOUETTE_EDGE: u32 = 1 << SHADOW_QUALITY;

/// Альфа внутри контура: константа, которой `sub_43F230` XOR-ит цвет участка (`v22 ^= 0xAF000000`,
/// затравка `-1358954496 == 0xAF000000`). Остальные каналы 0: тень затемняет на `0xAF / 255` = 0.686,
/// далее умножается на альфу вершины [`SHADOW_ALPHA`].
pub const SILHOUETTE_ALPHA: u8 = 0xAF;

/// Байт на тексель (`Rgba8Unorm`; оригинал: `sub_4B4EC0(width, height, 32)`, пишет `DWORD` через `memset32`).
const SILHOUETTE_BYTES_PER_TEXEL: usize = 4;

/// `sub_43D2E0`: две оси, перпендикулярные свету `d`, на которые `sub_451F10` проецирует меш.
/// Построчная конвенция (`v' = v*M`), записана векторной математикой. `direction` считается
/// нормализованным (как у [`LIGHT_DIR`]), повторно не нормализуется (`sub_43D2E0` читает `d` из поля, уже нормализованного вызывающим).
#[must_use]
pub fn light_basis(direction: Vec3) -> (Vec3, Vec3) {
    let mut u = direction.cross(Vec3::X);
    if u.length() < DEGENERATE_CROSS_THRESHOLD {
        u = direction.cross(Vec3::Y);
    }
    let u = u.normalize();
    let v = direction.cross(u).normalize();
    (u, v)
}

/// Проецирует `point` вдоль [`LIGHT_DIR`] на плоскость `z == ground_z` — замена наземной декали
/// оригинала. Любой представитель светового луча даёт тот же ответ (модуль кормит `a * u + b * v`).
/// Свет, параллельный земле, пересечения не имеет: точка просто роняется вниз (для [`LIGHT_DIR`] не бывает).
#[must_use]
pub fn project_along_light(point: Vec3, ground_z: f32) -> Vec3 {
    if LIGHT_DIR.z.abs() < DEGENERATE_CROSS_THRESHOLD {
        return Vec3::new(point.x, point.y, ground_z);
    }
    point + LIGHT_DIR * ((ground_z - point.z) / LIGHT_DIR.z)
}

/// Габариты силуэта владельца в базисе света: `(min_u, max_u, min_v, max_v)` по `dot(vertex, u)` /
/// `dot(vertex, v)` для мировых вершин ([`SkinPass::character_world_vertices`]). Это измерение
/// `sub_451F10` и первая половина `sub_43EA80`. `None` для пустого итератора (нет мешей или
/// [`SkinPass::update`] ещё не шёл).
#[derive(Clone, Copy, Debug, PartialEq)]
struct SilhouetteBounds {
    min_u: f32,
    max_u: f32,
    min_v: f32,
    max_v: f32,
}

impl SilhouetteBounds {
    fn measure(vertices: impl Iterator<Item = Vec3>, u: Vec3, v: Vec3) -> Option<Self> {
        let mut bounds: Option<Self> = None;
        for vertex in vertices {
            let projected_u = vertex.dot(u);
            let projected_v = vertex.dot(v);
            bounds = Some(match bounds {
                None => Self {
                    min_u: projected_u,
                    max_u: projected_u,
                    min_v: projected_v,
                    max_v: projected_v,
                },
                Some(previous) => Self {
                    min_u: previous.min_u.min(projected_u),
                    max_u: previous.max_u.max(projected_u),
                    min_v: previous.min_v.min(projected_v),
                    max_v: previous.max_v.max(projected_v),
                },
            });
        }
        bounds
    }

    /// Половины размахов `u`/`v` — диагностика размера тени ([`ShadowPass::quad_half_extents`]).
    const fn half_extents(&self) -> (f32, f32) {
        (
            (self.max_u - self.min_u) * 0.5,
            (self.max_v - self.min_v) * 0.5,
        )
    }
}

/// Буфер покрытия `i16` на тексель, куда `ComplexShadow` копит контур (`sub_43DE80`:
/// `sub_63FA50(2 * width * height)` в `this + 216`, `memset` в ноль при создании и после каждой
/// заливки), вместе с растеризатором (`sub_451500` @ `0x451500`) и заливкой (хвост `sub_43F230`).
/// ОДИН на всё население ([`ShadowPass::raster`]): буфер не живёт дольше одной перестройки.
struct SilhouetteRaster {
    edge: u32,
    coverage: Vec<i16>,
}

impl SilhouetteRaster {
    fn new(edge: u32) -> Self {
        let texels = (edge as usize) * (edge as usize);
        Self {
            edge,
            coverage: vec![0; texels],
        }
    }

    /// `sub_451500`: добавляет `delta` ровно в ОДИН тексель на строку сегмента, от ВЕРХНЕГО конца
    /// вниз на `|dy|` строк: нижняя исключена (полуоткрыто), два ребра в общей вершине не считают
    /// её дважды; горизонтальный сегмент — ничего (`y0 == y1`). Канонизация по `y` делает гашение
    /// внутренних рёбер в [`Self::add_triangle`] точным. Четыре ветки оригинала (`dx == 0`, `|dx|
    /// == |dy|`, `|dx| > |dy|`, `|dx| < |dy|`) здесь две (первые — частные случаи четвёртой):
    /// `the_scanline_walker_matches_the_originals_special_cased_branches`.
    fn add_edge(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, delta: i16) {
        // Зажим заранее: оригиналу он не нужен (координаты из того же габарита), но `NaN`-поза насыщает
        // `silhouette_texel` до `i32::MIN/MAX`, их разница переполняет `i32` и крутила бы цикл ~2^32 строк.
        let last = self.edge as i32 - 1;
        let (x0, y0) = (x0.clamp(0, last), y0.clamp(0, last));
        let (x1, y1) = (x1.clamp(0, last), y1.clamp(0, last));
        if y0 == y1 {
            return;
        }
        let (mut x, mut y, x_end, rows) = if y1 > y0 {
            (x0, y0, x1, y1 - y0)
        } else {
            (x1, y1, x0, y0 - y1)
        };
        let run = (x_end - x).abs();
        let step_x = if x_end >= x { 1 } else { -1 };
        if run > rows {
            // Ветка `sub_451500` x-major: несколько столбцов на строку, одна запись на строку.
            let mut error = 0i64;
            let mut remaining = rows;
            loop {
                if error >= 0 {
                    self.add(x, y, delta);
                    y += 1;
                    error -= 2 * i64::from(run);
                    remaining -= 1;
                    if remaining == 0 {
                        return;
                    }
                }
                error += 2 * i64::from(rows);
                x += step_x;
            }
        } else {
            // Ветка `sub_451500` y-major (и вырожденно вертикальная и диагональная).
            let mut error = -i64::from(rows);
            for _ in 0..rows {
                self.add(x, y, delta);
                y += 1;
                error += 2 * i64::from(run);
                if error >= 0 {
                    error -= 2 * i64::from(rows);
                    x += step_x;
                }
            }
        }
    }

    /// Добавляет три направленных ребра проецированного треугольника, предварительно развернув его в
    /// положительную площадь (иначе намотка на замкнутом меше гасится «лицо против изнанки»; разворот
    /// превращает её в оценку силуэтных рёбер). Нулевая площадь вклада не даёт — как у оригинала
    /// (`if ( v54 != 0 )`).
    fn add_triangle(&mut self, triangle: [(i32, i32); 3]) {
        let [a, b, c] = triangle;
        let area = i64::from(b.0 - a.0) * i64::from(c.1 - a.1)
            - i64::from(b.1 - a.1) * i64::from(c.0 - a.0);
        if area == 0 {
            return;
        }
        let ordered = if area > 0 { [a, b, c] } else { [a, c, b] };
        for slot in 0..3 {
            let (x0, y0) = ordered[slot];
            let (x1, y1) = ordered[(slot + 1) % 3];
            let delta: i16 = if y1 > y0 {
                1
            } else if y1 < y0 {
                -1
            } else {
                continue;
            };
            self.add_edge(x0, y0, x1, y1, delta);
        }
    }

    /// Записывает один тексель с зажимом. Оригиналу зажим не нужен; здесь — защита от паники на `NaN`-позе
    /// или артефакте округления в покадровом пути.
    fn add(&mut self, x: i32, y: i32, delta: i16) {
        let last = self.edge as i32 - 1;
        let x = x.clamp(0, last) as usize;
        let y = y.clamp(0, last) as usize;
        let index = y * self.edge as usize + x;
        self.coverage[index] = self.coverage[index].wrapping_add(delta);
    }

    /// Хвост `sub_43F230`: линейный проход по ВСЕМУ буферу (цикл оригинала от `-2 * width * height` до `0`
    /// без сброса суммы на границе строки — безопасно, замкнутые контуры гасятся к концу строки): `RGB = 0`
    /// и альфа [`SILHOUETTE_ALPHA`] при ненулевой бегущей сумме, прозрачный тексель при нулевой. Оставляет
    /// буфер обнулённым (как завершающий `memset`). `out` — `edge * edge * 4` байт.
    fn fill(&mut self, out: &mut [u8]) {
        let mut winding: i16 = 0;
        for (texel, coverage) in out
            .chunks_exact_mut(SILHOUETTE_BYTES_PER_TEXEL)
            .zip(self.coverage.iter())
        {
            winding = winding.wrapping_add(*coverage);
            let alpha = if winding == 0 { 0 } else { SILHOUETTE_ALPHA };
            texel.copy_from_slice(&[0, 0, 0, alpha]);
        }
        self.coverage.fill(0);
    }
}

/// Тексельное отображение `sub_43EA80`: свет-габарит растягивается на текстуру точно, `+u` вправо,
/// `+v` ВВЕРХ (`ty = (h - 1) - (pv - min_v) * scale`). Нулевая ширина/высота даёт масштаб `0.0`, не деление на ноль.
fn silhouette_texel(
    point: Vec3,
    u: Vec3,
    v: Vec3,
    bounds: SilhouetteBounds,
    edge: u32,
) -> (i32, i32) {
    let last = (edge - 1) as f32;
    let span_u = bounds.max_u - bounds.min_u;
    let span_v = bounds.max_v - bounds.min_v;
    let scale_u = if span_u > 0.0 { last / span_u } else { 0.0 };
    let scale_v = if span_v > 0.0 { last / span_v } else { 0.0 };
    // `as` по float — усечение к нулю, как `(int)` оригинала, но с насыщением на `NaN`/выходе за диапазон.
    let x = ((point.dot(u) - bounds.min_u) * scale_u) as i32;
    let y = (last - (point.dot(v) - bounds.min_v) * scale_v) as i32;
    (x, y)
}

/// Подъём тени над гексом владельца ([`super::gpu::PlacedCharacterInstance::position`], `z`). Запись
/// глубины в проходе выключена; подъём лишь не даёт четырёхугольнику быть копланарным земле, что
/// некоторые бэкенды решают нестабильно. Фиксированный мировой сдвиг, а не `wgpu::DepthBiasState`:
/// единицы bias зависят от формата глубины и бэкенда.
const GROUND_LIFT: f32 = 0.01;

/// Четыре угла четырёхугольника тени: углы световой рамки (`min_u,min_v` / `max_u,min_v` /
/// `max_u,max_v` / `min_u,max_v`), каждый спроецирован вдоль [`LIGHT_DIR`] на землю `ground_z`.
/// Получается параллелограмм: проекции `u` и `v` на землю в общем случае не перпендикулярны.
fn quad_corners(bounds: SilhouetteBounds, u: Vec3, v: Vec3, ground_z: f32) -> [Vec3; 4] {
    // Годится любой представитель луча; `a * u + b * v` — тот, у кого координата вдоль света нулевая.
    let corner = |a: f32, b: f32| project_along_light(u * a + v * b, ground_z);
    [
        corner(bounds.min_u, bounds.min_v),
        corner(bounds.max_u, bounds.min_v),
        corner(bounds.max_u, bounds.max_v),
        corner(bounds.min_u, bounds.max_v),
    ]
}

/// Где угол четырёхугольника выбирает силуэт: ЦЕНТР первого текселя (`0.5 / edge`), а не край
/// `0.0`.
///
/// `sub_43EA80` отображает габарит на ИНДЕКСЫ `0 ..= edge - 1` (`min_u` — центр текселя `0`,
/// `max_u` — центр `edge - 1`): угол на полтексела ВНУТРИ границы. `0.0`/`1.0` растянули бы силуэт
/// в `edge / (edge - 1)` (+1.6 % на 64) и сдвинули на полтексела — спор порта с самим собой
/// (четырёхугольник оригинала из `sub_450F50` -> `vt[17]` не сравнить); держит
/// `tests::the_quads_uvs_sample_the_texel_each_corner_was_rasterized_into`.
#[cfg(test)]
const UV_FIRST_TEXEL_CENTRE: f32 = 0.5 / SILHOUETTE_EDGE as f32;

/// Выборка угла в центре ПОСЛЕДНЕГО текселя; см. [`UV_FIRST_TEXEL_CENTRE`].
#[cfg(test)]
const UV_LAST_TEXEL_CENTRE: f32 = (SILHOUETTE_EDGE as f32 - 0.5) / SILHOUETTE_EDGE as f32;

/// UV для четырёх углов [`quad_corners`], развёрнутые в шесть вершин. `V` ПЕРЕВЕРНУТ против порядка
/// углов (угол 0 `(min_u, min_v)` получает `v` ПОСЛЕДНЕЙ строки): `sub_43EA80` пишет силуэт с `+v` ВВЕРХ
/// (`ty = (h - 1) - (pv - min_v) * scale`), а в `wgpu` `v` вниз; ошибка зеркалит тень вокруг оси `u`
/// света. Крайние значения — центры текселей ([`UV_FIRST_TEXEL_CENTRE`]).
#[cfg(test)]
const SHADOW_TRIANGLE_UVS: [[f32; 2]; 6] = [
    [UV_FIRST_TEXEL_CENTRE, UV_LAST_TEXEL_CENTRE],
    [UV_LAST_TEXEL_CENTRE, UV_LAST_TEXEL_CENTRE],
    [UV_LAST_TEXEL_CENTRE, UV_FIRST_TEXEL_CENTRE],
    [UV_FIRST_TEXEL_CENTRE, UV_LAST_TEXEL_CENTRE],
    [UV_LAST_TEXEL_CENTRE, UV_FIRST_TEXEL_CENTRE],
    [UV_FIRST_TEXEL_CENTRE, UV_FIRST_TEXEL_CENTRE],
];

/// [`SHADOW_TRIANGLE_UVS`] для текстуры силуэта со стороной `edge` (качество теней порта не всегда 6): углы в центрах крайних текселей.
fn triangle_uvs_for(edge: u32) -> [[f32; 2]; 6] {
    let first = 0.5 / edge as f32;
    let last = (edge as f32 - 0.5) / edge as f32;
    [
        [first, last],
        [last, last],
        [last, first],
        [first, last],
        [last, first],
        [first, first],
    ]
}

/// Сторона текстуры силуэта для `system.video.shadowquality` ({ДИЗ `sub_43DE80`/`sub_43E140`}: `1 << quality`, выше `8` — исключение оригинала). `0` — теней нет (`NullShadow`, `sub_4516E0`), `None`. `1` у оригинала — `SimpleShadow` (шипнутое пятно `textures.sys/simpleshadow.tga`, `ShadowPass::set_simple_texture`); здесь возвращается запасная сторона [`MIN_SILHOUETTE_EDGE`] для случая, когда пятно не разрешилось из данных (проход остаётся силуэтным); `2..=8` — как у оригинала.
#[must_use]
pub fn silhouette_edge_for_quality(quality: i64) -> Option<u32> {
    match quality {
        i64::MIN..=0 => None,
        1 => Some(MIN_SILHOUETTE_EDGE),
        2..=8 => Some(1u32 << quality),
        _ => Some(1 << 8),
    }
}

/// Самая грубая сторона силуэта порта: `1 << 3` = 8 (у оригинала на качестве `1` вместо силуэта пятно, на `2` — `4×4`, что не читается как тень).
pub const MIN_SILHOUETTE_EDGE: u32 = 8;
/// Вершина четырёхугольника тени: позиция мировая, цвет несёт [`SHADOW_ALPHA`] в альфе (запекается на
/// CPU, как у `halo_pass`/`particle_pass`); `layer` — слой своего силуэта в массиве текстур
/// (`ShadowPass::silhouettes`), одинаков у шести вершин.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ShadowVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub layer: u32,
}

/// Кэш геометрии тени персонажа; перестраивается не чаще `shadow_rate` ([`ShadowPass`]).
#[derive(Clone, Debug)]
struct ShadowState {
    /// `None` до первого [`ShadowPass::update`] персонажа: сразу пора, как «нет прошлой трассы» у `halo`.
    last_update: Option<f32>,
    /// `this+136` оригинала (`-1.0` до первого взгляда на мёртвое тело): когда [`rebuild_multiplier`] впервые увидел `Death`. Не сбрасывается.
    death_seen_at: Option<f32>,
    corners: [Vec3; 4],
    /// Тень, лёгшая на геометрию уровня (`vt[17]` оригинала: призма в базисе света, [`shadow_cast`]): вершины `(позиция, UV)` в готовом для буфера виде. `None` — геометрии нет (плоский [`Self::corners`]), `Some` пустое — под телом ничего нет, рисовать нечего.
    projected: Option<Vec<([f32; 3], [f32; 2])>>,
    /// Последние [`SilhouetteBounds::half_extents`], отдельно от `corners` — чтобы тест читал размер без пересчёта.
    half_extents: (f32, f32),
}

impl ShadowState {
    const fn new(ground_position: Vec3) -> Self {
        Self {
            last_update: None,
            death_seen_at: None,
            corners: [ground_position; 4],
            projected: None,
            half_extents: (0.0, 0.0),
        }
    }
}

/// Секунд от первого взгляда на мёртвое тело до множителя [`DEAD_REBUILD_MULTIPLIER`] (`sub_43D260`: `a2 - this+136 > 10.0`).
const DEATH_GRACE_SECONDS: f32 = 10.0;
/// Множитель периода для тела, давно лежащего мёртвым (`sub_43D260`: `return 1000.0`).
const DEAD_REBUILD_MULTIPLIER: f32 = 1000.0;
/// Множитель периода для тела в `Lazy`/`Stay` (маска `& 3`, `sub_43D260`: `v5 = 10.0`).
const IDLE_REBUILD_MULTIPLIER: f32 = 10.0;

/// `sub_43D260`: во сколько раз период перестроения тени `shadowrate` длиннее для тела в состоянии `action` (маска `entity+344`: бит `Lazy` 0x1, `Stay` 0x2, `Death` 0x80). `death_seen_at` — `this+136` тени ([`ShadowState::death_seen_at`]): первый взгляд на мёртвое тело ПИШЕТ время и отвечает основной частью (`10` у `Lazy`/`Stay`, иначе `1`; у `Death` бит `& 3` не взведён — `1`), позже `now - seen > 10` даёт `1000`. `None` у `action` (тела нет в проходе) — `1`.
#[must_use]
fn rebuild_multiplier(action: Option<Action>, death_seen_at: &mut Option<f32>, now: f32) -> f32 {
    let base = match action {
        Some(Action::Lazy | Action::Stay) => IDLE_REBUILD_MULTIPLIER,
        _ => 1.0,
    };
    if action == Some(Action::Death) {
        match *death_seen_at {
            None => *death_seen_at = Some(now),
            Some(seen) if now - seen > DEATH_GRACE_SECONDS => return DEAD_REBUILD_MULTIPLIER,
            Some(_) => {}
        }
    }
    base
}

/// GPU-настройки [`ShadowPass`] (по образцу [`super::halo_pass::HaloPassSetup`]).
pub struct ShadowPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
    /// Из `blendfunc blend` материала `person_complex_shadow` (`Shaders.sys/shaders.shader`,
    /// [`ShadowPass::create`]). Текстуры нет: стадия `map _absent_`, `ComplexShadow` растеризует свою.
    pub blend: Option<wgpu::BlendState>,
}

/// Всё для рисования теней всего населения уровня.
pub struct ShadowPass {
    pipeline: Arc<wgpu::RenderPipeline>,
    /// По группе привязки на кусок массива силуэтов ([`Self::silhouettes`]).
    texture_bind_groups: Vec<wgpu::BindGroup>,
    vertex: wgpu::Buffer,
    /// CPU-буфер, переиспользуется между кадрами (кадр ничего не аллоцирует).
    vertices: Vec<ShadowVertex>,
    /// Один `Rgba8Unorm`-слой [`SILHOUETTE_EDGE`]² на персонажа — МАССИВ, а не атлас: линейная выборка на
    /// краю не подмешает соседний силуэт (контур оригинала идёт вплотную к краям, атласу нужны были бы поля).
    /// 16 КиБ на персонажа. Слоёв в одном массиве не больше предела устройства
    /// (`max_texture_array_layers`, у `wgpu` по умолчанию 256), поэтому массивов несколько: тело `i` —
    /// слой `i % chunk_layers` куска `i / chunk_layers`. Скриптовые спавны (`plaza_1` ВЗ) и трупы
    /// копят тела за предел: один массив на 275 слоёв ронял игру при пересборке уровня.
    silhouettes: Vec<wgpu::Texture>,
    /// Слоёв в одном куске [`Self::silhouettes`].
    chunk_layers: u32,
    /// Начало вершин каждого куска в [`Self::vertices`] (заполняет [`Self::update`]: тела идут по порядку, куски — подряд).
    chunk_starts: Vec<u32>,
    /// CPU-буфер ОДНОГО слоя (16 КиБ), общий для всех перестроений: тексели заливаются в слой массива сразу
    /// после растеризации ([`Self::update`]).
    silhouette_layer: Vec<u8>,
    /// Только диагностика/тесты ([`Self::capture_silhouettes`]): копия последнего слоя каждого тела,
    /// `character_count * edge * edge * 4` байт. ПУСТА, пока не попросят: это второй полный экземпляр массива GPU в памяти хоста.
    captured_silhouettes: Vec<u8>,
    /// FNV-1a байт текущего слоя каждого персонажа, `None` — слой не писан. По нему [`Self::upload_layer`] отбрасывает перестроение с тем же силуэтом.
    uploaded_hashes: Vec<Option<u64>>,
    /// Счётчики загрузки в GPU: сколько однослойных `write_texture`, сколько байт, сколько перестроений
    /// дали неизменный силуэт и ничего не отправили ([`Self::silhouette_uploads`]).
    uploaded_layers: u64,
    uploaded_bytes: u64,
    skipped_layers: u64,
    /// Буфер покрытия, общий для перестроений всех персонажей.
    raster: SilhouetteRaster,
    /// По записи на персонажа, параллельно [`super::gpu::PreparedLevel::characters`]/списку [`SkinPass`].
    /// Слепок земли (`x, y`, высота гекса `z`) на момент [`Self::create`]. В проекции больше не участвует:
    /// запасной вариант для тела, которого в проходе анимации ещё нет ([`Self::rebuild`] спрашивает живое
    /// положение у [`SkinPass::character_position`]). Пока тень шла на высоту клетки, где тело заспавнилось,
    /// бегущий по ступеням терял тень из-под ног (~1.4 единицы горизонтали на единицу подъёма, `LIGHT_DIR.z`).
    ground_positions: Vec<Vec3>,
    states: Vec<ShadowState>,
    /// База `system.video.shadowrate` ([`crate::core::config::VideoConfig::shadow_rate`]).
    shadow_rate: f32,
    /// Индексы тел ([`SkinPass`]), чья тень вырождена (туман войны); ставит [`GpuLevel::render`](crate::level::gpu::GpuLevel::render) через
    /// [`Self::set_unseen`] перед [`Self::update`].
    unseen: std::collections::HashSet<usize>,
    /// Сторона текстуры силуэта ([`silhouette_edge_for_quality`]; по умолчанию [`SILHOUETTE_EDGE`]).
    edge: u32,
    /// Оси проекции `sub_43D2E0` (`light_basis(LIGHT_DIR)`), считаются один раз: свет — константа.
    light_u: Vec3,
    light_v: Vec3,
    /// `system.video.shadowquality == 1`: `SimpleShadow` (`sub_451D30`), а не `ComplexShadow`. Вместо растеризации силуэта слой каждого тела — ОДНА и та же шипнутая текстура `textures.sys/simpleshadow.tga` ([`Self::set_simple_texture`]), четырёхугольник — габарит меша в базисе света ([`quad_corners`], как у силуэта; `sub_451F10`).
    simple: bool,
    /// Статичная геометрия уровня под проекцию тени ([`Self::set_geometry`]): та же, что у декалей (`decal_trace_geometry`; октодерево уровня без створок). `None` — тень остаётся плоским четырёхугольником на высоте земли.
    geometry: Option<std::sync::Arc<crate::logic::world_trace::WorldTrace>>,
}

impl ShadowPass {
    /// Строит проход для теней всего населения уровня. Глубина тестируется, но не пишется (см.
    /// `GROUND_LIFT`): тень — смешиваемая декаль, не должна закрывать последующие непрозрачные draw'ы.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: ShadowPassSetup<'_>,
        ground_positions: Vec<[f32; 3]>,
        shadow_rate: f32,
    ) -> Self {
        Self::create_with_edge(
            device,
            queue,
            setup,
            ground_positions,
            shadow_rate,
            SILHOUETTE_EDGE,
        )
    }

    /// [`Self::create`] с заданной стороной текстуры силуэта (`system.video.shadowquality`, [`silhouette_edge_for_quality`]).
    pub fn create_with_edge(
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        setup: ShadowPassSetup<'_>,
        ground_positions: Vec<[f32; 3]>,
        shadow_rate: f32,
        edge: u32,
    ) -> Self {
        let ShadowPassSetup {
            camera_layout,
            color_format,
            depth_format,
            blend,
        } = setup;
        let shader = shared(device, "shadow:shader", || {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("shadow shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("../shadow.wgsl").into()),
            })
        });
        let texture_layout = shared(device, "shadow:layout:texture", || {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("shadow texture layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            })
        });
        // Слой на персонажа, но не ноль: `wgpu` отвергает нулевую текстуру; пустой проход не рисуется (`Self::draw`).
        let layers = ground_positions.len().max(1) as u32;
        let chunk_layers = device.limits().max_texture_array_layers.max(1);
        let sampler = create_silhouette_sampler(device);
        let mut silhouettes = Vec::new();
        let mut texture_bind_groups = Vec::new();
        for first in (0..layers).step_by(chunk_layers as usize) {
            let (gpu_texture, view) =
                create_silhouette_texture(device, chunk_layers.min(layers - first), edge);
            texture_bind_groups.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shadow texture"),
                layout: &texture_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            }));
            silhouettes.push(gpu_texture);
        }
        let pipeline_layout = shared(device, "shadow:pipeline_layout", || {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shadow pipeline layout"),
                bind_group_layouts: &[camera_layout, &texture_layout],
                push_constant_ranges: &[],
            })
        });
        let pipeline = create_shadow_pipeline(
            device,
            &shader,
            &pipeline_layout,
            color_format,
            depth_format,
            blend,
        );
        let capacity = ground_positions.len() * MAX_VERTICES_PER_SHADOW;
        // Новый буфер wgpu обнуляет сам: нулевой `Vec` и `create_buffer_init` не нужны.
        let vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow vertices"),
            size: (capacity.max(1) * std::mem::size_of::<ShadowVertex>()) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (light_u, light_v) = light_basis(LIGHT_DIR);
        let ground_positions: Vec<Vec3> = ground_positions.into_iter().map(Vec3::from).collect();
        let states = ground_positions
            .iter()
            .map(|&position| ShadowState::new(position))
            .collect();
        Self {
            pipeline,
            texture_bind_groups,
            vertex,
            vertices: Vec::with_capacity(capacity),
            silhouettes,
            chunk_layers,
            chunk_starts: Vec::new(),
            // Массив GPU стартует нулевым (все слои прозрачны): тень видна лишь после первой перестройки.
            silhouette_layer: vec![0; layer_bytes_for(edge)],
            captured_silhouettes: Vec::new(),
            uploaded_hashes: vec![None; layers as usize],
            uploaded_layers: 0,
            uploaded_bytes: 0,
            skipped_layers: 0,
            raster: SilhouetteRaster::new(edge),
            edge,
            ground_positions,
            states,
            shadow_rate,
            light_u,
            light_v,
            simple: false,
            geometry: None,
            // Пусто, пока кадр не сказал, кого прятать ([`Self::set_unseen`]).
            unseen: std::collections::HashSet::new(),
        }
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.states.len()
    }

    /// Половины размахов по осям `u`/`v` света, последние измеренные [`Self::update`] для персонажа `index`
    /// (шов для тестов и диагностики).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn quad_half_extents(&self, index: usize) -> (f32, f32) {
        self.states[index].half_extents
    }

    /// Вершины, которые [`Self::update`] подготовил к загрузке (шов для тестов: например, альфа вершин [`SHADOW_ALPHA`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn vertices(&self) -> &[ShadowVertex] {
        &self.vertices
    }

    /// Включает или выключает хранение CPU-копии силуэтов для [`Self::silhouette`]. По умолчанию ВЫКЛ:
    /// кадр не читает эти байты после загрузки, а копия — второй полный экземпляр массива в памяти хоста
    /// (16 КиБ на тело, `+0.83 МиБ` на `china_town` из 53). Захватываются только силуэты, перестроенные
    /// ПОСЛЕ вызова.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn capture_silhouettes(&mut self, enabled: bool) {
        if enabled {
            self.captured_silhouettes
                .resize(self.states.len() * layer_bytes_for(self.edge), 0);
        } else {
            self.captured_silhouettes = Vec::new();
        }
    }

    /// Тексели силуэта, которые [`Self::update`] последним растеризовал для персонажа `index`:
    /// `SILHOUETTE_EDGE`² `RGBA8`, построчно с ВЕРХНЕЙ строки (`+v` вверх); шов для тестов, байты
    /// слоя текстуры.
    ///
    /// # Panics
    /// Если перед нужным [`Self::update`] не было [`Self::capture_silhouettes`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn silhouette(&self, index: usize) -> &[u8] {
        assert!(
            !self.captured_silhouettes.is_empty(),
            "ShadowPass::silhouette needs capture_silhouettes(true) before the update that \
             rasterized it"
        );
        let bytes = layer_bytes_for(self.edge);
        &self.captured_silhouettes[index * bytes..(index + 1) * bytes]
    }

    /// Массив текстур GPU, куда [`Self::update`] грузит слои силуэтов (шов для тестов: считать слой обратно).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn silhouette_texture(&self) -> &wgpu::Texture {
        &self.silhouettes[0]
    }

    /// `(однослойных загрузок, байт, перестроений с неизменным силуэтом)` с создания прохода — шов для
    /// контракта «на GPU едут только изменившиеся слои» ([`Self::update`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn silhouette_uploads(&self) -> (u64, u64, u64) {
        (
            self.uploaded_layers,
            self.uploaded_bytes,
            self.skipped_layers,
        )
    }

    /// Перестраивает четырёхугольник и текстуру силуэта персонажей с наступившим
    /// `ShadowState::last_update`, загружает буфер вершин (всегда) и по одному СЛОЮ на
    /// перестроенного.
    ///
    /// Загрузка мала (замеры, [`Self::silhouette_uploads`]): по слою, не массиву
    /// (`character_count*16 КиБ` = `71*16 КиБ = 1.11 МиБ` на `china_town`, 10 раз в секунду при
    /// `shadowrate`; терпимо лишь пока все перестраиваются в один кадр, а `sub_43D260` с множителем
    /// на владельца это сломал бы) и только если силуэт изменился (`Self::upload_layer`): 12 %
    /// перестроений `china_town` (9 % `h_house`) за секунду дают тот же образ. `characters` — тот
    /// же [`SkinPass`], с которым строились `ground_positions`
    /// ([`super::gpu::PreparedLevel::characters`]); `characters.character_count() ==
    /// self.states.len()` не перепроверяется (идентичность снимка — `GpuLevel::render`).
    pub fn update(&mut self, queue: &wgpu::Queue, characters: &SkinPass, now: f32) {
        self.vertices.clear();
        self.chunk_starts.clear();
        for index in 0..self.states.len() {
            let (_, layer) = self.slot(index);
            if layer == 0 {
                self.chunk_starts.push(self.vertices.len() as u32);
            }
            // Тень невидимого врага (туман войны) вырождается в точку: нулевая площадь при том же одиночном
            // draw ([`Self::draw`] рисует весь буфер одним диапазоном). Силуэт скрытому не пересобираем:
            // увидели — ближайший срок (`shadow_rate`) вернёт всё.
            if self.unseen.contains(&index) {
                let ground = self.states[index].corners[0];
                self.states[index].corners = [ground; 4];
                self.states[index].projected = None;
                self.states[index].half_extents = (0.0, 0.0);
                for (_triangle_corner, uv) in SHADOW_TRIANGLE_CORNERS
                    .iter()
                    .zip(triangle_uvs_for(self.edge))
                {
                    self.vertices.push(ShadowVertex {
                        position: ground.to_array(),
                        uv,
                        color: [1.0, 1.0, 1.0, SHADOW_ALPHA],
                        layer,
                    });
                }
                continue;
            }
            // `sub_4522E0`: `now - last > множитель * rate` (строго) либо ещё не строилась.
            let multiplier = rebuild_multiplier(
                characters.character_action(index).map(|(action, _)| action),
                &mut self.states[index].death_seen_at,
                now,
            );
            let due = self.states[index]
                .last_update
                .is_none_or(|last| now - last > multiplier * self.shadow_rate);
            if due {
                self.rebuild(queue, characters, index, now);
            }
            if let Some(projected) = &self.states[index].projected {
                // Тень, лёгшая на геометрию: меш под телом ({ДИЗ vt[17]}); пустой — под ним ничего нет.
                for &(position, uv) in projected {
                    self.vertices.push(ShadowVertex {
                        position,
                        uv,
                        color: [1.0, 1.0, 1.0, SHADOW_ALPHA],
                        layer,
                    });
                }
                continue;
            }
            let corners = self.states[index].corners;
            for (&triangle_corner, uv) in SHADOW_TRIANGLE_CORNERS
                .iter()
                .zip(triangle_uvs_for(self.edge))
            {
                self.vertices.push(ShadowVertex {
                    position: corners[triangle_corner].to_array(),
                    uv,
                    color: [1.0, 1.0, 1.0, SHADOW_ALPHA],
                    layer,
                });
            }
        }
        if !self.vertices.is_empty() {
            queue.write_buffer(&self.vertex, 0, bytemuck::cast_slice(&self.vertices));
        }
    }

    /// Переводит проход в режим `SimpleShadow` (`shadowquality == 1`): во все слои кладётся одна текстура `simpleshadow.tga` (`rgba` — `edge`×`edge`, квадрат: проход создан с `edge` = её сторона), силуэты больше не строятся. `false`, если размер не сходится (проход остаётся силуэтным).
    pub fn set_simple_texture(&mut self, queue: &wgpu::Queue, rgba: &[u8]) -> bool {
        if rgba.len() != layer_bytes_for(self.edge) {
            return false;
        }
        self.simple = true;
        for index in 0..self.uploaded_hashes.len() {
            let (chunk, layer) = self.slot(index);
            queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &self.silhouettes[chunk],
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                rgba,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(self.edge * SILHOUETTE_BYTES_PER_TEXEL as u32),
                    rows_per_image: Some(self.edge),
                },
                wgpu::Extent3d {
                    width: self.edge,
                    height: self.edge,
                    depth_or_array_layers: 1,
                },
            );
        }
        true
    }

    /// Режим `SimpleShadow` ([`Self::set_simple_texture`])?
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_simple(&self) -> bool {
        self.simple
    }

    /// Тела, чью тень НЕ рисуем (туман войны) — тот же набор, что прячет
    /// [`super::skin_pass::SkinPass::draw_with_hidden`]. Вызывающий кладёт, [`Self::update`] заливает.
    pub fn set_unseen(&mut self, unseen: &std::collections::HashSet<usize>) {
        self.unseen.clone_from(unseen);
    }

    /// Перестроение одного созревшего персонажа (`sub_43F230`): измерить габарит, растеризовать силуэт в
    /// общий слой, загрузить ЭТОТ слой, перепроецировать четырёхугольник.
    fn rebuild(&mut self, queue: &wgpu::Queue, characters: &SkinPass, index: usize, now: f32) {
        // Копия до вызовов, которые заимствуют `self.raster` как изменяемый.
        let (light_u, light_v, edge) = (self.light_u, self.light_v, self.raster.edge);
        self.states[index].last_update = Some(now);
        // Земля под телом — из ЖИВОГО положения инстанса, не слепка расстановки
        // ([`Self::ground_positions`] — запасной вариант). `{ДИЗ}` Так же в оригинале: `sub_43F230`
        // на каждой пересборке спрашивает высоту ландшафта под ТЕКУЩЕЙ точкой владельца
        // (`sub_40E580`). Иначе тень на ступенях уезжала бы из-под ног (~1.4 горизонтали на единицу
        // подъёма, `LIGHT_DIR.z`).
        let ground_position = characters
            .character_position(index)
            .unwrap_or(self.ground_positions[index]);
        if self.simple {
            // `SimpleShadow::Update` (`sub_4522E0`) после того же ограничения частоты и базиса света (`sub_43D2E0` пишет в `this + 28` матрицу из осей `u`, `v` и направления света `d`) зовёт `sub_451F10` вместо `sub_43F230`: та умножает вершины меша на ЭТУ матрицу (`x' = v·u`, `y' = v·v`, `z' = v·d`) и берёт `min/max` по `x'` и `y'` (+ самую низкую `z'` вдоль света) — то есть габарит в БАЗИСЕ СВЕТА, тот же прямоугольник, что у силуэта, но без растеризации. Раньше порт читал это как мировые `x`/`y` (ошибка: пятно выходило маленьким осевым квадратом под ногами и почти не было видно). Четырёхугольник — [`quad_corners`], как у силуэта; текстура — одно и то же пятно.
            let ground = ground_position.z + GROUND_LIFT;
            match SilhouetteBounds::measure(
                characters.character_world_vertices(index),
                light_u,
                light_v,
            ) {
                Some(bounds) => {
                    self.states[index].corners = quad_corners(bounds, light_u, light_v, ground);
                    self.states[index].half_extents = bounds.half_extents();
                    self.states[index].projected = self.cast_onto_geometry(bounds, ground_position);
                }
                None => {
                    self.states[index].corners = [ground_position; 4];
                    self.states[index].projected = None;
                    self.states[index].half_extents = (0.0, 0.0);
                }
            }
            return;
        }
        // `sub_43EA80` меряет габарит и отображает меш в тексели за один проход; здесь два — порт читает
        // деформированные вершины из прохода скина, а не владеет ими.
        let bounds =
            SilhouetteBounds::measure(characters.character_world_vertices(index), light_u, light_v);
        let Some(bounds) = bounds else {
            // Тело без деформированных вершин (`SkinPass::update` ещё не шёл): габарита нет, грузим прозрачный слой
            // и оставляем вырожденный четырёхугольник.
            self.silhouette_layer.fill(0);
            self.upload_layer(queue, index);
            self.states[index].corners = [ground_position; 4];
            self.states[index].projected = None;
            self.states[index].half_extents = (0.0, 0.0);
            return;
        };
        for triangle in characters.character_world_triangles(index) {
            let projected =
                triangle.map(|corner| silhouette_texel(corner, light_u, light_v, bounds, edge));
            self.raster.add_triangle(projected);
        }
        self.raster.fill(&mut self.silhouette_layer);
        self.upload_layer(queue, index);
        let ground = ground_position.z + GROUND_LIFT;
        self.states[index].corners = quad_corners(bounds, light_u, light_v, ground);
        self.states[index].half_extents = bounds.half_extents();
        self.states[index].projected = self.cast_onto_geometry(bounds, ground_position);
    }

    /// Кладёт тень на геометрию уровня ({ДИЗ `vt[17]`: `sub_41E010` → `sub_4242F0` → `sub_4233D0` + `sub_425220`}, [`shadow_cast`]): призма в базисе света от плоскости владельца на `10` вдоль света; её треугольники берутся у статичной геометрии, отсекаются и получают UV по габариту. `None` — геометрии нет или габарит вырожден (остаётся плоский четырёхугольник).
    fn cast_onto_geometry(
        &self,
        bounds: SilhouetteBounds,
        owner: Vec3,
    ) -> Option<Vec<([f32; 3], [f32; 2])>> {
        let geometry = self.geometry.as_ref()?;
        if geometry.is_empty() {
            return None;
        }
        let prism = shadow_cast::Prism::new(
            self.light_u.to_array(),
            self.light_v.to_array(),
            LIGHT_DIR.to_array(),
            (bounds.min_u, bounds.max_u, bounds.min_v, bounds.max_v),
            owner.to_array(),
        )?;
        let (low, high) = prism.query_box();
        let mut candidates = Vec::new();
        geometry.triangles_in_box(low, high, &mut candidates);
        // UV на ЦЕНТРЫ крайних текселей силуэта, как у плоского четырёхугольника ({ОТСТ}, см. [`triangle_uvs_for`]).
        let first = 0.5 / self.edge as f32;
        let last = (self.edge as f32 - 0.5) / self.edge as f32;
        let map = |t: f32| first + t * (last - first);
        let mut out = Vec::new();
        for triangle in prism.project(&candidates) {
            for (position, uv) in triangle.vertices.into_iter().zip(triangle.uv) {
                out.push((position, [map(uv[0]), map(uv[1])]));
            }
        }
        Some(out)
    }

    /// Геометрия уровня, на которую ложатся тени ([`shadow_cast`]); без неё тень — плоский четырёхугольник. Сбрасывает кэш: следующий [`Self::update`] перестроит все тени.
    pub fn set_geometry(
        &mut self,
        geometry: Option<std::sync::Arc<crate::logic::world_trace::WorldTrace>>,
    ) {
        self.geometry = geometry;
        for state in &mut self.states {
            state.last_update = None;
        }
    }

    /// Копирует подготовленный слой в СВОЙ слой массива персонажа `index` (`origin.z` — слой,
    /// `depth_or_array_layers` — их число, ровно 16 КиБ). Пропускается, если слой байт-в-байт равен
    /// загруженному (~десятая часть перестроений, [`Self::update`]). Сравнение — 64-битный FNV-1a
    /// по байтам (хранение прошлого образа вернуло бы CPU-копию `n * 16 КиБ`); коллизия оставит
    /// одно тело со старым силуэтом на одно перестроение.
    fn upload_layer(&mut self, queue: &wgpu::Queue, index: usize) {
        if !self.captured_silhouettes.is_empty() {
            let bytes = layer_bytes_for(self.edge);
            self.captured_silhouettes[index * bytes..(index + 1) * bytes]
                .copy_from_slice(&self.silhouette_layer);
        }
        let digest = fnv1a64(&self.silhouette_layer);
        if self.uploaded_hashes[index] == Some(digest) {
            self.skipped_layers += 1;
            return;
        }
        self.uploaded_hashes[index] = Some(digest);
        let (chunk, layer) = self.slot(index);
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.silhouettes[chunk],
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &self.silhouette_layer,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(self.edge * SILHOUETTE_BYTES_PER_TEXEL as u32),
                rows_per_image: Some(self.edge),
            },
            wgpu::Extent3d {
                width: self.edge,
                height: self.edge,
                depth_or_array_layers: 1,
            },
        );
        self.uploaded_layers += 1;
        self.uploaded_bytes += layer_bytes_for(self.edge) as u64;
    }

    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        if self.states.is_empty() {
            return;
        }
        let live_vertices = self.vertices.len();
        if live_vertices == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, camera_bind_group, &[]);
        let bytes = (live_vertices * std::mem::size_of::<ShadowVertex>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, self.vertex.slice(..bytes));
        // По вызову на кусок массива силуэтов: вершины тел лежат по порядку, кусок — непрерывный диапазон.
        for (chunk, &start) in self.chunk_starts.iter().enumerate() {
            let end = self
                .chunk_starts
                .get(chunk + 1)
                .copied()
                .unwrap_or(live_vertices as u32);
            if start < end {
                pass.set_bind_group(1, &self.texture_bind_groups[chunk], &[]);
                pass.draw(start..end, 0..1);
            }
        }
    }

    /// Кусок массива силуэтов и слой в нём для тела `index` ([`Self::silhouettes`]).
    fn slot(&self, index: usize) -> (usize, u32) {
        let chunk_layers = self.chunk_layers as usize;
        (index / chunk_layers, (index % chunk_layers) as u32)
    }
}

/// Массив силуэтов: слой на персонажа.
fn create_silhouette_texture(
    device: &wgpu::Device,
    layers: u32,
    edge: u32,
) -> (wgpu::Texture, wgpu::TextureView) {
    let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow silhouettes"),
        size: wgpu::Extent3d {
            width: edge,
            height: edge,
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Гамма-байты как есть, как у всех текстур рендера; в силуэте только `0x00` или `SILHOUETTE_ALPHA`,
        // важно, чтобы альфа дошла до смешивания неизменной.
        format: wgpu::TextureFormat::Rgba8Unorm,
        // `COPY_SRC` нужен тесту, чтобы считать слой с устройства и доказать, что `Self::upload_layer` кладёт
        // тексели тела в его слой (`tests/level_shadows.rs`); при рисовании ничего не стоит.
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = gpu_texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some("shadow silhouettes"),
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    (gpu_texture, view)
}

/// Сэмплер силуэтов.
fn create_silhouette_sampler(device: &wgpu::Device) -> Arc<wgpu::Sampler> {
    // Адресация `clampmap`, как у [`super::halo_pass::HaloPass`]: силуэт занимает весь слой,
    // заворачивание подмешало бы противоположный край. ОТСТУПЛЕНИЕ: `Linear` — выбор порта
    // (сэмплер D3D7 для `ComplexShadow` не восстановлен, в стадии нет директивы фильтра): альфа
    // силуэта жёсткая (`0x00` или `SILHOUETTE_ALPHA`), линейная выборка на контуре даёт
    // промежуточные альфы, `alphafunc gt0` (`shadow.wgsl`) пропускает: мягкий край ~1/64
    // четырёхугольника.
    shared(device, "shadow:sampler", || {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        })
    })
}

/// Конвейер теней: смешиваемая декаль, глубина тестируется, но не пишется.
fn create_shadow_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> Arc<wgpu::RenderPipeline> {
    crate::level::gpu::overlay_pipeline(
        device,
        "shadow pipeline",
        shader,
        pipeline_layout,
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ShadowVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3,
                1 => Float32x2,
                2 => Float32x4,
                3 => Uint32,
            ],
        },
        color_format,
        depth_format,
        blend,
        false,
    )
}

/// Байт в слое силуэта: `SILHOUETTE_EDGE`² `RGBA8` (16 КиБ при `shadowquality == 6`), плюс ОДИН такой же
/// на CPU ([`ShadowPass::silhouette_layer`]), если не включён [`ShadowPass::capture_silhouettes`].
const fn layer_bytes_for(edge: u32) -> usize {
    (edge as usize) * (edge as usize) * SILHOUETTE_BYTES_PER_TEXEL
}

/// [`layer_bytes_for`] при стороне по умолчанию [`SILHOUETTE_EDGE`] (шов тестов).
#[cfg(test)]
const fn silhouette_layer_bytes() -> usize {
    layer_bytes_for(SILHOUETTE_EDGE)
}

/// 64-битный FNV-1a слоя силуэта — проверка «изменился ли силуэт» для [`ShadowPass::upload_layer`];
/// оригинал такого не считает.
fn fnv1a64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// Четыре угла [`quad_corners`] в порядке шести вершин [`SHADOW_TRIANGLE_UVS`] (0,1,2 и 0,2,3).
const SHADOW_TRIANGLE_CORNERS: [usize; 6] = [0, 1, 2, 0, 2, 3];
