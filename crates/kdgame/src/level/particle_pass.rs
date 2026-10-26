//! GPU-сторона спрайтов частиц: один динамический вершинный буфер, один пайплайн и один draw на материал. По структуре — [`super::halo_pass`] с двумя отличиями, продиктованными данными:
//!
//! * симуляция живёт здесь: [`super::gpu::PreparedLevel`] — неизменяемый снимок, общий между кадрами, поэтому проход клонирует системы уровня при создании и владеет ими, каждый кадр зовя [`ParticleSystem::update`], затем [`ParticleSystem::sprites`]. Пропуск `update` — не мелочь: `FlySystem::sprites` вообще не принимает время, светлячки повисли бы неподвижно;
//! * единого материала нет: пять шипнутых систем называют пять материалов с тремя разными blend и (у `smoke`) alpha test, поэтому проход группирует системы по материалу и рисует группу за группой.
//!
//! Вся арифметика — в [`super::particles`], не знающем про wgpu; здесь вывод лишь превращается в билборды и кладётся в буфер.

use crate::level::gpu::shared;
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::sync::Arc;
use wgpu::util::DeviceExt;

use super::assets::DecodedTexture;
use super::gpu::ParticleStage;
use super::particles::{ParticleSprite, ParticleSystem, SpriteOrientation, SPRITE_SCALE};

/// Вершин на частицу: два неиндексированных треугольника, как строит оригинал.
const VERTICES_PER_SPRITE: usize = 6;

/// Вершина квада частицы; позиция уже мировая.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ParticleVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Соответствует `MaterialUniform` из `particles.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct MaterialUniform {
    /// `x` — порог alpha-test.
    alpha_ref: [f32; 4],
    /// `x`/`y` — брать цвет вершины в RGB / в альфу (`rgbGen`/`alphaGen vertex`).
    vertex_flags: [f32; 4],
    color_multiplier: [f32; 4],
    tex_transform: [f32; 16],
}

impl MaterialUniform {
    fn new(alpha_test: Option<f32>, stage: &ParticleStage, clock_seconds: f32) -> Self {
        let frame = stage.frame(clock_seconds);
        Self {
            // `-1.0` выключает тест (как в `base_texture.wgsl`).
            alpha_ref: [alpha_test.unwrap_or(-1.0), 0.0, 0.0, 0.0],
            vertex_flags: frame.vertex_flags,
            color_multiplier: frame.color_multiplier,
            tex_transform: frame.tex_transform,
        }
    }
}

/// Шесть вершин квада одного спрайта в порядке оригинала: все четыре класса (`0x4D7860`
/// `FireEffect`, `0x4D6690` `SmokeEffect`, `0x4D6240` `HeavySmokeEffect`, `0x4D5F40` `FlyEffect`)
/// берут правую и верхнюю оси камеры, масштабируют на размер частицы и [`SPRITE_SCALE`], пишут два
/// треугольника без индексов. Декали `MarkEffect`: [`SpriteOrientation::GroundFlat`] — базис
/// ПЛОСКОСТИ ЗЕМЛИ (`right = +X`, `up = +Y`), не билборд.
///
/// `LineEffect` (`sub_4DE0F0`, слот 2 vtable `0x68B41C`): [`SpriteOrientation::Segment`] —
/// трапеция: длинная сторона ВДОЛЬ оси штриха, поперечина `axis × взгляд камеры` БЕЗ нормировки
/// (`[obj+0x60..0x68]` — третья строка базиса, чьи строки `+0x6C`/`+0x78` те же объекты отдают
/// спрайтам как right/up) с ПОЛУширинами (`width_first` у ГОЛОВЫ, `width_second` у хвоста).
/// Лента — цилиндрический билборд. UV (`sub_4DEB20`): U ПОПЕРЁК, V ВДОЛЬ (голова 0, хвост 1).
/// [`SPRITE_SCALE`] к ширине не применяется (`Width*` — мировые колонки `sub_4DCBD0`). Цвет во
/// все шесть вершин: `rgbGen vertex` / `alphaGen vertex` — настоящий вершинный цвет (у геометрии
/// уровня порт рисует их тождеством).
#[must_use]
pub fn sprite_vertices(
    sprite: &ParticleSprite,
    right: [f32; 3],
    up: [f32; 3],
) -> [ParticleVertex; VERTICES_PER_SPRITE] {
    let center = sprite.position;
    let [u0, v0, u1, v1] = sprite.uv;
    let vertex = |position, uv| ParticleVertex {
        position,
        uv,
        color: sprite.color,
    };
    // Треугольник декали на геометрии уровня: три мировые вершины + вырожденный хвост до шести (`sub_424780`).
    if let SpriteOrientation::Triangle { p1, p2, uv2 } = sprite.orientation {
        let a = vertex(center, [u0, v0]);
        let b = vertex(p1, [u1, v1]);
        let c = vertex(p2, uv2);
        return [a, b, c, c, c, c];
    }
    // Две оси квада УЖЕ в полуразмерах: длинная `r` и поперечная `u` в мировых единицах.
    let (r, u) = match sprite.orientation {
        // ДЕКАЛЬ (GroundFlat) не умножается на камерный множитель: её `Radius` из данных — уже мировые единицы (blackmark Radius=1.0 ≈ гекс); умножение раздувало след взрыва до 4+ клеток «чёрными ромбами».
        SpriteOrientation::GroundFlat => (
            scaled([1.0, 0.0, 0.0], sprite.size),
            scaled([0.0, 1.0, 0.0], sprite.size),
        ),
        // Ромб на земле: вершины `(+R,0) (0,+R) (-R,0) (0,-R)` с UV углов 0,0 / 1,0 / 1,1 / 0,1 (`sub_4D90A0`, `sub_4D9B80`), без камерного множителя; половинные оси квада — `r = (-R/2, R/2)`, `u = (R/2, R/2)`.
        SpriteOrientation::GroundDiamond => (
            [-0.5 * sprite.size, 0.5 * sprite.size, 0.0],
            [0.5 * sprite.size, 0.5 * sprite.size, 0.0],
        ),
        // Стоящий квад кольца `RotateSpotEffect2`: плоскость (касательная, вертикаль), полудиагональ = `size`, без камерного множителя (`sub_4E18A0`): ось квада — `size / √2` вдоль касательной и вдоль мировой вертикали (ось Z, высота).
        SpriteOrientation::Upright { tangent } => {
            let half = sprite.size * std::f32::consts::FRAC_1_SQRT_2;
            (
                scaled(normalized(tangent), half),
                scaled([0.0, 0.0, 1.0], half),
            )
        }
        // Штрих трассера: трапеция поперёк взгляда камеры (см. доку функции); отдельная ветвь, потому что у неё ПОЛУширины РАЗНЫЕ на концах, общий парный базис (r, u) не подходит.
        SpriteOrientation::Segment {
            axis,
            length,
            width_first,
            width_second,
        } => {
            let axis = normalized(axis);
            // {ПСК sub_4DE0F0} поперечина = axis x [obj+0x60..0x68], БЕЗ нормировки: третий вектор базиса камеры (строки +0x6C и +0x78 тот же объект отдаёт спрайтам как right/up, `sub_4D7860`), то есть направление взгляда. Лента — цилиндрический билборд, к камере лицом; её ширина растёт с sin угла между осью и взглядом, вдоль взгляда схлопывается в линию (честное вырождение оригинала).
            let view = normalized(cross(right, up));
            let side = cross(axis, view);
            let long = scaled(axis, 0.5 * length);
            let corner = |end: f32, across: f32| {
                // ПОЛУширина конца: у головы width_first, у хвоста width_second.
                let half = if end > 0.0 { width_first } else { width_second };
                [
                    center[0] + long[0] * end + side[0] * across * half,
                    center[1] + long[1] * end + side[1] * across * half,
                    center[2] + long[2] * end + side[2] * across * half,
                ]
            };
            // {ПСК sub_4DEB20} UV: U ПОПЕРЁК ленты (сторона -side = 1, +side = 0), V ВДОЛЬ (голова 0, хвост 1). `gray_line.tga` и родня — узкая полоса по U; перепутанные оси давали луч шириной с полуширину.
            let uv_of = |end: f32, across: f32| {
                [
                    u0 + (u1 - u0) * (1.0 - across) * 0.5,
                    v0 + (v1 - v0) * (1.0 - end) * 0.5,
                ]
            };
            return [
                vertex(corner(-1.0, 1.0), uv_of(-1.0, 1.0)),
                vertex(corner(1.0, 1.0), uv_of(1.0, 1.0)),
                vertex(corner(1.0, -1.0), uv_of(1.0, -1.0)),
                vertex(corner(-1.0, 1.0), uv_of(-1.0, 1.0)),
                vertex(corner(1.0, -1.0), uv_of(1.0, -1.0)),
                vertex(corner(-1.0, -1.0), uv_of(-1.0, -1.0)),
            ];
        }
        // Блик без проекции кадра ([`flare_vertices`] недоступен) — запасной билборд; живой проход блики сюда не пускает ([`push_sprite`]).
        SpriteOrientation::Billboard
        | SpriteOrientation::LensFlare { .. }
        | SpriteOrientation::Triangle { .. } => {
            let extent = sprite.size * SPRITE_SCALE;
            (scaled(right, extent), scaled(up, extent))
        }
        // Плоский диск ⟂ траектории (`TailCircleEffect`, слот 11 `sub_4E58D0`): базис мировой `cross(axis, X)` (запасной `cross(axis, мировой up)` при вырождении) и его ортогональ; размер — СЫРОЙ размер пыха БЕЗ камерного множителя (как у декалей): оригинал множит `side` только на размер затяжки.
        SpriteOrientation::Disc { axis } => {
            let axis = normalized(axis);
            let mut side = cross(axis, [1.0, 0.0, 0.0]);
            if side[0] * side[0] + side[1] * side[1] + side[2] * side[2] <= 1e-6 {
                side = cross(axis, WORLD_UP);
            }
            let side = normalized(side);
            let other = normalized(cross(axis, side));
            (scaled(side, sprite.size), scaled(other, sprite.size))
        }
    };
    let corner = |sr: f32, su: f32| {
        [
            center[0] + r[0] * sr + u[0] * su,
            center[1] + r[1] * sr + u[1] * su,
            center[2] + r[2] * sr + u[2] * su,
        ]
    };
    [
        vertex(corner(-1.0, 1.0), [u0, v0]),
        vertex(corner(1.0, 1.0), [u1, v0]),
        vertex(corner(1.0, -1.0), [u1, v1]),
        vertex(corner(-1.0, 1.0), [u0, v0]),
        vertex(corner(1.0, -1.0), [u1, v1]),
        vertex(corner(-1.0, -1.0), [u0, v1]),
    ]
}

/// Кладёт вершины одного спрайта в буфер: блик ([`SpriteOrientation::LensFlare`]) идёт через [`flare_vertices`] и пропускается без проекции кадра, остальные — через [`sprite_vertices`].
fn push_sprite(
    vertices: &mut Vec<ParticleVertex>,
    sprite: &ParticleSprite,
    right: [f32; 3],
    up: [f32; 3],
    screen: Option<&ScreenProjection>,
) {
    if let SpriteOrientation::LensFlare { distance } = sprite.orientation {
        if let Some(quad) =
            screen.and_then(|screen| flare_vertices(sprite, distance, right, up, screen))
        {
            vertices.extend(quad);
        }
        return;
    }
    vertices.extend(sprite_vertices(sprite, right, up));
}

/// Мировой вертикальный up — запасная ось диска `Disc` при вырождении.
const WORLD_UP: [f32; 3] = [0.0, 1.0, 0.0];

/// Векторное произведение — локальный хелпер: у прохода частиц векторной математики не было, тянуть зависимость ради одного произведения излишне.
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn scaled(v: [f32; 3], k: f32) -> [f32; 3] {
    [v[0] * k, v[1] * k, v[2] * k]
}

/// Нормировка с запасным вариантом: нулевой (или вырожденный) вектор даёт `+X`, а не NaN — проход не должен паниковать и рисовать вырожденные вершины.
fn normalized(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// Одна расставленная система в том виде, как ею управляет проход: собственный изменяемый клон системы из подготовленного уровня и индекс её материала.
#[derive(Clone, Debug)]
pub struct ParticleSimulation {
    pub system: ParticleSystem,
    pub material: usize,
}

/// Один материал, под который проход строит пайплайн, уже приведённый вызывающим к терминам GPU, чтобы модуль не знал, как `blendfunc` пишется в `.shader`.
pub struct ParticleMaterialSetup<'a> {
    /// Только для подписей объектов GPU — по ним сообщение валидации называет материал, который человек найдёт.
    pub name: &'a str,
    /// Атлас спрайтов, уже декодированный в RGBA8.
    pub texture: &'a DecodedTexture,
    /// Из `blendfunc` материала через тот же `blend_state`, что у пайплайнов стадий уровня: `fire` — `src_alpha one`, `fire_fly` — `add`, дымы — обычный `blend`.
    pub blend: Option<wgpu::BlendState>,
    /// Порог `alphaFunc` в форме «оставить при `alpha > threshold`»; шипнут только у `smoke`.
    pub alpha_test: Option<f32>,
    /// Сочетание цвета текстуры с цветом вершины и `tcMod`.
    pub stage: &'a ParticleStage,
}

/// GPU-настройки, с которыми строится [`ParticlePass`].
pub struct ParticlePassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
    pub materials: &'a [ParticleMaterialSetup<'a>],
    /// Спрайтов на материал, под которые проход резервирует место ПОВЕРХ фиксированных счётов своих систем — пул, из которого рисуются СОБЫТИЙНЫЕ эффекты (`level/effects.rs`). Это весь ответ на «статический проход не может рисовать динамический эффект»: выстрел или взрыв — система, рождённая и убитая внутри кадра, а каждый буфер здесь размерен один раз в [`ParticlePass::create`]; вместо роста буфера посреди кадра проход резервирует фиксированный кусок на материал, который заполняет [`ParticlePass::set_event_sprites`]. Живой список на стороне производителя НЕ ограничен (как и дерево оригинала), поэтому полный пул обрезает спрайты НОВИЧКА только в этом кадре — логическое время попаданий и огня от графики не зависит. `0` оставляет проход статичным.
    pub dynamic_reserve: usize,
}

/// Всё, что нужно для рисования систем одного материала.
struct MaterialGroup {
    pipeline: Arc<wgpu::RenderPipeline>,
    /// Uniform материала: перезаписывается каждый кадр, если стадия анимирована.
    uniform: wgpu::Buffer,
    alpha_test: Option<f32>,
    stage: ParticleStage,
    bind_group: wgpu::BindGroup,
    vertex: wgpu::Buffer,
    /// Буфер на CPU, переиспользуется между кадрами (кадр ничего не аллоцирует).
    vertices: Vec<ParticleVertex>,
    /// Вершин, под которые размерен буфер: число частиц фиксировано на всю жизнь системы (мёртвая возрождается на месте), поэтому на практике не превышается; запись всё равно клампится, а не доверяет этому.
    capacity: usize,
    /// Сколько вершин дал этому материалу последний [`ParticlePass::update`].
    live_vertices: usize,
    /// ...и сколько из них — от событийных эффектов, а не расставленных систем.
    event_vertices: usize,
}

/// Конвейеры прохода по ключу `(смешивание, формат цвета, формат глубины)`: материалы с одним смешиванием делят конвейер, а не строят сорок одинаковых (создание конвейера — основная цена прохода).
struct PipelineCache {
    pipelines:
        HashMap<(String, wgpu::TextureFormat, wgpu::TextureFormat), Arc<wgpu::RenderPipeline>>,
}

impl PipelineCache {
    fn new() -> Self {
        Self {
            pipelines: HashMap::new(),
        }
    }

    fn get_or_create(
        &mut self,
        key: (String, wgpu::TextureFormat, wgpu::TextureFormat),
        create: impl FnOnce() -> Arc<wgpu::RenderPipeline>,
    ) -> Arc<wgpu::RenderPipeline> {
        Arc::clone(self.pipelines.entry(key).or_insert_with(create))
    }
}

/// Буфер YOLO-прохода «современных взрывов» (`port.yolo.modern_explosions`), в который рисуется материал.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FxRoute {
    /// Аддитивные слои (`blendfunc add`, `src_alpha one`): огонь, искры, вспышки — HDR-буфер без обрезки по каналам.
    Fire,
    /// Дым `blendfunc inv_dst_color one`: из-за перепутанных движком имён это `SRCBLEND = INVSRCCOLOR` ([`crate::level::shader`], `parse_blend_factor`) — каждый спрайт прибавляет `src·(1 − src)`; в YOLO-буфере облако копится СУММОЙ без обрезки, а на кадр ложится с мягким потолком (`fx_composite.wgsl`, `fs_smoke`).
    Smoke,
}

impl FxRoute {
    /// Маршрут материала по его смешиванию; `None` — материал остаётся в обычном проходе (альфа-смешивание, непрозрачные).
    #[must_use]
    pub fn of(blend: Option<wgpu::BlendState>) -> Option<Self> {
        let color = blend?.color;
        if color.operation != wgpu::BlendOperation::Add {
            return None;
        }
        match (color.src_factor, color.dst_factor) {
            (wgpu::BlendFactor::One | wgpu::BlendFactor::SrcAlpha, wgpu::BlendFactor::One) => {
                Some(Self::Fire)
            }
            (wgpu::BlendFactor::OneMinusSrc, wgpu::BlendFactor::One) => Some(Self::Smoke),
            _ => None,
        }
    }

    /// Формат буфера маршрута: оба копят сумму без обрезки по каналам.
    #[must_use]
    pub const fn format(self) -> wgpu::TextureFormat {
        wgpu::TextureFormat::Rgba16Float
    }

    /// Смешивание внутри буфера: огонь — как у материала, дым — простая сумма `src` (множитель `1 − src` оригинала применяет сборка).
    fn blend(self, material: Option<wgpu::BlendState>) -> Option<wgpu::BlendState> {
        match self {
            Self::Fire => material,
            Self::Smoke => Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
            }),
        }
    }
}

/// Настройки YOLO-прохода «современных взрывов»: материалы с маршрутом, третья группа привязок — глубина сцены и параметры мягкого края (`particles_modern.wgsl`).
pub struct ModernParticleSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub soft_layout: &'a wgpu::BindGroupLayout,
    pub depth_format: wgpu::TextureFormat,
    pub materials: &'a [(ParticleMaterialSetup<'a>, FxRoute)],
    pub dynamic_reserve: usize,
}

/// Всё для рисования частиц одного уровня.
pub struct ParticlePass {
    /// Параллельно материалам, с которыми создан проход: индекс `material` системы выбирает группу напрямую.
    groups: Vec<MaterialGroup>,
    /// Маршрут каждой группы в YOLO-проходе ([`Self::create_modern`]); у обычного прохода пуст.
    routes: Vec<FxRoute>,
    systems: Vec<ParticleSimulation>,
    /// Спрайты СОБЫТИЙНЫХ эффектов этого кадра по индексу материала: ставит снаружи [`Self::set_event_sprites`], расходует [`Self::update`]. Не заливается сразу: тип видит `queue` только внутри `update` (контракт «вызывающий кладёт, рендер заливает» всех изменяемых проходов).
    pending_events: Vec<(usize, Vec<ParticleSprite>)>,
    /// Спрайты одной системы на время сборки её вершин: один буфер на все системы и все кадры вместо вектора на систему на кадр.
    scratch: Vec<ParticleSprite>,
    /// Проекция и размер кадра для бликов ([`SpriteOrientation::LensFlare`]); ставит [`Self::set_screen`]. `None` — блики пропускаются: без размера кадра их положение не определено.
    screen: Option<ScreenProjection>,
}

/// Кадр, по которому строится блик ([`flare_vertices`]): матрица вида-проекции камеры (глубина wgpu `0..1`, для отсечения по ящику головы) и размер кадра в физических пикселях (центр `C`).
#[derive(Clone, Copy, Debug)]
pub struct ScreenProjection {
    pub view_projection: glam::Mat4,
    pub width: f32,
    pub height: f32,
}

/// Не лежит ли ящик `low..high` целиком за одной из шести граней пирамиды вида (глубина wgpu `0..1`) — отсечение эффекта по его ящику (`sub_4AF970(ящик) == 1`).
fn box_outside_view(view_projection: glam::Mat4, low: glam::Vec3, high: glam::Vec3) -> bool {
    let corners: Vec<glam::Vec4> = (0..8)
        .map(|i| {
            let pick = |bit: usize, lo: f32, hi: f32| if i & bit == 0 { lo } else { hi };
            view_projection
                * glam::Vec4::new(
                    pick(1, low.x, high.x),
                    pick(2, low.y, high.y),
                    pick(4, low.z, high.z),
                    1.0,
                )
        })
        .collect();
    let planes: [fn(&glam::Vec4) -> f32; 6] = [
        |c| c.w + c.x,
        |c| c.w - c.x,
        |c| c.w + c.y,
        |c| c.w - c.y,
        |c| c.z,
        |c| c.w - c.z,
    ];
    planes
        .iter()
        .any(|plane| corners.iter().all(|corner| plane(corner) < 0.0))
}

/// Шесть вершин блика `LensFlareEffect` — МИРОВОЙ квад, как у любого эффекта.
///
/// ```text
/// head   = мировая голова пули                                 // sub_497AD0 = memcpy, НЕ проекция
/// C      = ((int)W · 0.5, (int)H · 0.5, 0)                     // W, H — размер кадра в пикселях
/// centre = C + (C − head) · Distance,  centre.z = Distance · 0 // x, y; z всегда 0
/// k      = Size · dword_70ED9C (= SPRITE_SCALE)
/// угол   = centre + (sr · right + su · up) · k                 // мировые оси камеры (+0x6C, +0x78)
/// ```
///
/// {ДИЗ 0x4E7A60} голова `+0x7C` копируется в `+0x24`, `sub_497AD0(1, +0x24, +0x28)` — `memcpy` 12 байт ({ДИЗ 0x497AD0}), и `sub_4E75E0` читает из `+0x28` мировые `x, y`.
/// {ДИЗ 0x4E75F4..0x4E767A} `C` — `cvttss2si` полей `+0x34`/`+0x38` объекта `dword_70BC90` (ширина и высота кадра: их кладёт `sub_497000` из `sub_493130`/`sub_493140`) × 0.5 (`qword_68A168`), `z` центра — `Distance · dword_682C0C` (= 0.0).
/// {ДИЗ 0x4A1DE8..0x4A1E76, 0x49698E} Менеджер эффектов ставит мешу флаг 4, `sub_496860` с этим флагом включает `sub_4978E0(2)` — вид и проекцию 3D-камеры: вершины блика — мировые, как у прочих эффектов (44-байтная вершина `XYZ`).
/// {ВЫВ} Смешанные единицы — дефект оригинала: пиксельный центр кадра подставлен как метры. Итог в игре: слой `Distance = −1` встаёт под голову на высоте 0, а остальные слои уезжают на десятки и сотни метров от ракеты; у кадров от 640 пикселей в ширину они вне карты. Порт берёт размер СВОЕГО кадра — то, что у оригинала вернул бы `sub_493130`.
/// {ДИЗ 0x4E74B0, 0x4A1D9C} Эффект отсекается по ящику `голова ± 1` (`sub_4AF970 == 1` — целиком вне пирамиды): такой блик не рисуется, где бы ни лёг его центр (`None`).
#[must_use]
pub fn flare_vertices(
    sprite: &ParticleSprite,
    distance: f32,
    right: [f32; 3],
    up: [f32; 3],
    screen: &ScreenProjection,
) -> Option<[ParticleVertex; VERTICES_PER_SPRITE]> {
    let head = glam::Vec3::from(sprite.position);
    if box_outside_view(
        screen.view_projection,
        head - glam::Vec3::ONE,
        head + glam::Vec3::ONE,
    ) {
        return None;
    }
    let half = |extent: f32| (extent.trunc() as f64 * 0.5) as f32;
    let (half_w, half_h) = (half(screen.width), half(screen.height));
    let centre = [
        half_w + (half_w - head.x) * distance,
        half_h + (half_h - head.y) * distance,
        distance * 0.0,
    ];
    let k = sprite.size * SPRITE_SCALE;
    let [u0, v0, u1, v1] = sprite.uv;
    let corner = |sr: f32, su: f32, uv: [f32; 2]| ParticleVertex {
        position: [
            centre[0] + (sr * right[0] + su * up[0]) * k,
            centre[1] + (sr * right[1] + su * up[1]) * k,
            centre[2] + (sr * right[2] + su * up[2]) * k,
        ],
        uv,
        color: sprite.color,
    };
    Some([
        corner(-1.0, 1.0, [u0, v0]),
        corner(1.0, 1.0, [u1, v0]),
        corner(1.0, -1.0, [u1, v1]),
        corner(-1.0, 1.0, [u0, v0]),
        corner(1.0, -1.0, [u1, v1]),
        corner(-1.0, -1.0, [u0, v1]),
    ])
}

impl ParticlePass {
    /// Строит проход для систем частиц уровня. Глубина тестируется, но не пишется: смешиваемые спрайты, а пишущий глубину пробил бы дыру во всём, что рисуется после (так же у прохода ореолов).
    pub fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: ParticlePassSetup<'_>,
        systems: Vec<ParticleSimulation>,
    ) -> Self {
        let ParticlePassSetup {
            camera_layout,
            color_format,
            depth_format,
            materials,
            dynamic_reserve,
        } = setup;
        let shader = shared(device, "particle:shader", || {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("particle shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("particles.wgsl").into()),
            })
        });
        let material_layout = material_layout(device);
        let sampler = particle_sampler(device);
        let pipeline_layout = shared(device, "particle:pipeline_layout", || {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("particle pipeline layout"),
                bind_group_layouts: &[Some(camera_layout), Some(&material_layout)],
                immediate_size: 0,
            })
        });
        // Конвейеры материалов отличаются только смешиванием: материалы с одинаковым делят один.
        let mut pipeline_cache = PipelineCache::new();
        let groups = materials
            .iter()
            .enumerate()
            .map(|(index, material)| {
                let capacity = systems
                    .iter()
                    .filter(|simulation| simulation.material == index)
                    .map(|simulation| simulation.system.particle_count() * VERTICES_PER_SPRITE)
                    .sum::<usize>()
                    + dynamic_reserve * VERTICES_PER_SPRITE;
                MaterialGroup::create(
                    device,
                    queue,
                    &shader,
                    &pipeline_layout,
                    &material_layout,
                    &sampler,
                    &mut pipeline_cache,
                    MaterialGroupSetup {
                        material,
                        color_format,
                        depth_format,
                        capacity,
                    },
                )
            })
            .collect();
        Self {
            groups,
            routes: Vec::new(),
            systems,
            pending_events: Vec::new(),
            scratch: Vec::new(),
            screen: None,
        }
    }

    /// YOLO-проход «современных взрывов»: только событийные спрайты, каждый материал рисуется в буфер своего маршрута ([`FxRoute`]) шейдером `particles_modern.wgsl` (мягкий край по глубине сцены). Глубина подключается только на чтение.
    pub fn create_modern(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: ModernParticleSetup<'_>,
    ) -> Self {
        let shader = shared(device, "particle:shader:modern", || {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("modern particle shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("particles_modern.wgsl").into()),
            })
        });
        let material_layout = material_layout(device);
        let sampler = particle_sampler(device);
        let pipeline_layout = shared(device, "particle:pipeline_layout:modern", || {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("modern particle pipeline layout"),
                bind_group_layouts: &[
                    Some(setup.camera_layout),
                    Some(&material_layout),
                    Some(setup.soft_layout),
                ],
                immediate_size: 0,
            })
        });
        let mut pipeline_cache = PipelineCache::new();
        let groups = setup
            .materials
            .iter()
            .map(|(material, route)| {
                let routed = ParticleMaterialSetup {
                    name: material.name,
                    texture: material.texture,
                    blend: route.blend(material.blend),
                    alpha_test: material.alpha_test,
                    stage: material.stage,
                };
                MaterialGroup::create(
                    device,
                    queue,
                    &shader,
                    &pipeline_layout,
                    &material_layout,
                    &sampler,
                    &mut pipeline_cache,
                    MaterialGroupSetup {
                        material: &routed,
                        color_format: route.format(),
                        depth_format: setup.depth_format,
                        capacity: setup.dynamic_reserve * VERTICES_PER_SPRITE,
                    },
                )
            })
            .collect();
        Self {
            groups,
            routes: setup.materials.iter().map(|(_, route)| *route).collect(),
            systems: Vec::new(),
            pending_events: Vec::new(),
            scratch: Vec::new(),
            screen: None,
        }
    }

    /// Есть ли в последнем [`Self::update`] спрайты маршрута `route`.
    #[must_use]
    pub fn has_route(&self, route: FxRoute) -> bool {
        self.groups
            .iter()
            .zip(&self.routes)
            .any(|(group, own)| *own == route && group.live_vertices > 0)
    }

    /// Рисует группы маршрута `route` YOLO-прохода; `soft_bind_group` — глубина сцены и мягкий край.
    pub fn draw_route<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
        soft_bind_group: &'pass wgpu::BindGroup,
        route: FxRoute,
    ) {
        for (group, own) in self.groups.iter().zip(&self.routes) {
            if *own != route || group.live_vertices == 0 {
                continue;
            }
            pass.set_pipeline(&group.pipeline);
            pass.set_bind_group(0, camera_bind_group, &[]);
            pass.set_bind_group(1, &group.bind_group, &[]);
            pass.set_bind_group(2, soft_bind_group, &[]);
            let bytes = (group.live_vertices * std::mem::size_of::<ParticleVertex>())
                as wgpu::BufferAddress;
            pass.set_vertex_buffer(0, group.vertex.slice(..bytes));
            pass.draw(0..group.live_vertices as u32, 0..1);
        }
    }

    /// Проекция и размер текущего кадра для бликов; ставится ДО [`Self::update`] каждый кадр.
    pub fn set_screen(&mut self, screen: ScreenProjection) {
        self.screen = Some(screen);
    }

    /// Записывает спрайты СОБЫТИЙНЫХ эффектов этого кадра (`level::effects::EffectManager::sprites_by_material`), уже сгруппированные по ИНДЕКСУ материала списка, с которым создан проход. Заменяет оставленное прошлым вызовом: событийный эффект, который прекратился, просто перестаёт сюда приходить — менеджер владеет временем жизни, проход владеет буферами, и никто не держит чужое состояние. Индекс группы, которого в проходе нет, [`Self::update`] отбрасывает, а не паникует (как вне диапазона статическую систему).
    pub fn set_event_sprites(&mut self, sprites: Vec<(usize, Vec<ParticleSprite>)>) {
        self.pending_events = sprites;
    }

    /// Сколько спрайтов последнего [`Self::update`] пришло от событийных эффектов, а не от размещений уровня; шов тестов: это число говорит, что выстрел или взрыв дошёл до экрана.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn event_sprites(&self) -> usize {
        self.groups
            .iter()
            .map(|group| group.event_vertices)
            .sum::<usize>()
            / VERTICES_PER_SPRITE
    }

    /// Сколько систем расставил уровень.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.systems.len()
    }

    /// Сколько спрайтов записал последний [`Self::update`]; тест видит, что симуляции всё ещё рождают частицы, а не тихо опустели.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn drawn_sprites(&self) -> usize {
        self.groups
            .iter()
            .map(|group| group.live_vertices / VERTICES_PER_SPRITE)
            .sum()
    }

    /// Продвигает каждую систему до `now`, пересобирает её билборды под текущую камеру и загружает.
    ///
    /// Ничего не сортируется, и это нарочно: оригинал заполняет вершинный буфер в порядке индекса частицы (`0x4D7860` пишет по `index * 6`) и рисует системы в порядке размещения уровня; ни внутри системы, ни между системами глубинной сортировки нет. У `fire` и `fire_fly` blend аддитивный, коммутативный — порядок не может влиять; у дымов — обычный alpha blend, оригинал порядок не заботит. Сортировка выглядела бы иначе, чем в игре.
    ///
    /// Единственное отличие порядка — группировка, не сортировка: системы одного материала рисуются вместе, а не строго вперемешку в порядке размещения. Порядок размещения сохраняется ВНУТРИ материала, поэтому разница видна лишь там, где на экране перекрываются системы РАЗНЫХ материалов и хотя бы одна alpha-смешиваемая — вокруг пяти размещений корпуса `heavy_smoke`/`vapour`/`smoke` (из 11). Принято: альтернатива — переключение пайплайна и draw на каждое размещение ради порядка, которого и оригинал не выбирал нарочно.
    pub fn update(&mut self, queue: &wgpu::Queue, right: [f32; 3], up: [f32; 3], now: f32) {
        for group in &mut self.groups {
            group.vertices.clear();
        }
        for simulation in &mut self.systems {
            // `update`, затем `sprites`: две половины раздельны и в оригинале; пропуск первой заморозил бы `FlySystem` целиком — его `sprites` не принимает время, вся анимация в update.
            simulation.system.update(now);
            let Some(group) = self.groups.get_mut(simulation.material) else {
                // Недостижимо для проверенного уровня (`PreparedLevel::validate` отвергает индекс материала вне диапазона); пропускаем, а не паникуем: крейт на путях данных без паник.
                continue;
            };
            self.scratch.clear();
            simulation.system.sprites_into(now, &mut self.scratch);
            for sprite in &self.scratch {
                if group.vertices.len() + VERTICES_PER_SPRITE > group.capacity {
                    break;
                }
                push_sprite(&mut group.vertices, sprite, right, up, self.screen.as_ref());
            }
        }
        for group in &mut self.groups {
            group.event_vertices = 0;
        }
        // Событийные эффекты идут ПОСЛЕ систем самого уровня: полный буфер обрезает новичка, а не размещение, уже бывшее на экране; внутри материала сохраняется порядок менеджера (порядок рождения).
        for (material, sprites) in &self.pending_events {
            let Some(group) = self.groups.get_mut(*material) else {
                continue;
            };
            for sprite in sprites {
                if group.vertices.len() + VERTICES_PER_SPRITE > group.capacity {
                    break;
                }
                let before = group.vertices.len();
                push_sprite(&mut group.vertices, sprite, right, up, self.screen.as_ref());
                group.event_vertices += group.vertices.len() - before;
            }
        }
        for group in &mut self.groups {
            // Анимированная стадия (`tcMod`, `rgbGen wave`) пересчитывается от часов каждый кадр; статическую не трогаем.
            if group.stage.is_animated() {
                queue.write_buffer(
                    &group.uniform,
                    0,
                    bytemuck::bytes_of(&MaterialUniform::new(group.alpha_test, &group.stage, now)),
                );
            }
            group.live_vertices = group.vertices.len();
            if group.live_vertices > 0 {
                queue.write_buffer(&group.vertex, 0, bytemuck::cast_slice(&group.vertices));
            }
        }
    }

    /// Рисует результат последнего [`Self::update`], один draw на материал.
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        for group in &self.groups {
            if group.live_vertices == 0 {
                continue;
            }
            pass.set_pipeline(&group.pipeline);
            pass.set_bind_group(0, camera_bind_group, &[]);
            pass.set_bind_group(1, &group.bind_group, &[]);
            let bytes = (group.live_vertices * std::mem::size_of::<ParticleVertex>())
                as wgpu::BufferAddress;
            pass.set_vertex_buffer(0, group.vertex.slice(..bytes));
            pass.draw(0..group.live_vertices as u32, 0..1);
        }
    }
}

/// Раскладка группы материала: текстура, сэмплер, uniform стадии.
fn material_layout(device: &wgpu::Device) -> Arc<wgpu::BindGroupLayout> {
    shared(device, "particle:layout:material", || {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particle material layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        })
    })
}

/// Сэмплер спрайтов.
fn particle_sampler(device: &wgpu::Device) -> Arc<wgpu::Sampler> {
    // `clampmap`, не `map`: все материалы частиц адресуют текстуру с зажимом, и здесь это существенно: текстуры спрайтов — атласы 2x2, частица сэмплирует один квадрант, а повтор подмешал бы противоположный квадрант в краевые тексели квада.
    shared(device, "particle:sampler", || {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("particle sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // Трилинейный: стадия 0 оригинала ставит MIPFILTER = LINEAR ({ПСК sub_402790}).
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        })
    })
}

/// Часть аргументов [`ParticlePass::create`] на материал, сгруппированная ради читаемой сигнатуры конструктора.
struct MaterialGroupSetup<'a> {
    material: &'a ParticleMaterialSetup<'a>,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    capacity: usize,
}

impl MaterialGroup {
    #[allow(clippy::too_many_arguments)]
    fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shader: &wgpu::ShaderModule,
        pipeline_layout: &wgpu::PipelineLayout,
        material_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        pipeline_cache: &mut PipelineCache,
        setup: MaterialGroupSetup<'_>,
    ) -> Self {
        let MaterialGroupSetup {
            material,
            color_format,
            depth_format,
            capacity,
        } = setup;
        let texture = material.texture;
        // Спрайт уже на видеокарте (предзагрузка на время чтения карты, прошлая карта) — берём из кеша; иначе заливаем сами.
        let view = match super::gpu::find_cached_texture(device, texture, true) {
            Some(shared) => shared
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default()),
            None => {
                let extra_mips = super::gpu::texture_extra_mips(texture);
                let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(&format!("particle sprite {}", material.name)),
                    size: wgpu::Extent3d {
                        width: texture.width,
                        height: texture.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1 + extra_mips.len() as u32,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &gpu_texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &texture.rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(texture.width * 4),
                        rows_per_image: Some(texture.height),
                    },
                    wgpu::Extent3d {
                        width: texture.width,
                        height: texture.height,
                        depth_or_array_layers: 1,
                    },
                );
                for (index, (width, height, rgba)) in extra_mips.iter().enumerate() {
                    queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &gpu_texture,
                            mip_level: index as u32 + 1,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        rgba,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(width * 4),
                            rows_per_image: Some(*height),
                        },
                        wgpu::Extent3d {
                            width: *width,
                            height: *height,
                            depth_or_array_layers: 1,
                        },
                    );
                }
                gpu_texture.create_view(&wgpu::TextureViewDescriptor::default())
            }
        };
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("particle material {}", material.name)),
            contents: bytemuck::bytes_of(&MaterialUniform::new(
                material.alpha_test,
                material.stage,
                0.0,
            )),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("particle bindings {}", material.name)),
            layout: material_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        let pipeline = pipeline_cache.get_or_create(
            (format!("{:?}", material.blend), color_format, depth_format),
            || {
                crate::level::gpu::overlay_pipeline(
                    device,
                    "particle pipeline",
                    shader,
                    pipeline_layout,
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<ParticleVertex>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3,
                            1 => Float32x2,
                            2 => Float32x4,
                        ],
                    },
                    color_format,
                    depth_format,
                    material.blend,
                    false,
                )
            },
        );
        // Без нулевого `Vec` и `create_buffer_init`: wgpu сам обнуляет новый буфер, а рисуются только заполненные `update` вершины (`live_vertices`).
        let vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(&format!("particle vertices {}", material.name)),
            size: (capacity.max(1) * std::mem::size_of::<ParticleVertex>()) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            uniform,
            alpha_test: material.alpha_test,
            stage: material.stage.clone(),
            bind_group,
            vertex,
            vertices: Vec::with_capacity(capacity),
            capacity,
            live_vertices: 0,
            event_vertices: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Маршруты YOLO «современных взрывов» по смешиванию материала: аддитивные (`add`, `src_alpha one`) — огонь; дым `inv_dst_color one` — это `SRCBLEND INVSRCCOLOR` (`1 − src`, имена движок путает) — дым; альфа-смешивание и настоящий «экран» (`1 − dst`) остаются в обычном проходе.
    #[test]
    fn modern_routes_follow_the_material_blend() {
        let blend = |src, dst| {
            let component = wgpu::BlendComponent {
                src_factor: src,
                dst_factor: dst,
                operation: wgpu::BlendOperation::Add,
            };
            Some(wgpu::BlendState {
                color: component,
                alpha: component,
            })
        };
        use wgpu::BlendFactor as F;
        assert_eq!(FxRoute::of(blend(F::One, F::One)), Some(FxRoute::Fire));
        assert_eq!(FxRoute::of(blend(F::SrcAlpha, F::One)), Some(FxRoute::Fire));
        assert_eq!(
            FxRoute::of(blend(F::OneMinusSrc, F::One)),
            Some(FxRoute::Smoke)
        );
        assert_eq!(FxRoute::of(blend(F::OneMinusDst, F::One)), None);
        assert_eq!(FxRoute::of(blend(F::SrcAlpha, F::OneMinusSrcAlpha)), None);
        assert_eq!(FxRoute::of(None), None);
    }

    fn sprite() -> ParticleSprite {
        ParticleSprite {
            position: [10.0, 20.0, 30.0],
            size: 0.5,
            color: [0.25, 0.5, 0.75, 0.125],
            uv: [0.0, 0.5, 0.5, 1.0],
            orientation: SpriteOrientation::Billboard,
        }
    }

    /// Треугольник декали, спроецированной на геометрию: три настоящие вершины с собственными UV и вырожденный хвост до шести (капасити считается по шесть вершин на спрайт).
    #[test]
    fn a_decal_triangle_writes_its_three_vertices_and_a_degenerate_tail() {
        let mut triangle = sprite();
        triangle.uv = [0.1, 0.2, 0.3, 0.4];
        triangle.orientation = SpriteOrientation::Triangle {
            p1: [11.0, 20.0, 30.0],
            p2: [10.0, 22.0, 31.0],
            uv2: [0.5, 0.6],
        };
        let vertices = sprite_vertices(&triangle, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        assert_eq!(vertices[0].position, [10.0, 20.0, 30.0]);
        assert_eq!(vertices[1].position, [11.0, 20.0, 30.0]);
        assert_eq!(vertices[2].position, [10.0, 22.0, 31.0]);
        assert_eq!(vertices[0].uv, [0.1, 0.2]);
        assert_eq!(vertices[1].uv, [0.3, 0.4]);
        assert_eq!(vertices[2].uv, [0.5, 0.6]);
        for tail in &vertices[3..] {
            assert_eq!(tail.position, vertices[2].position, "хвост вырожден");
        }
        assert!(vertices.iter().all(|vertex| vertex.color == triangle.color));
    }

    /// Стоящий квад кольца `RotateSpotEffect2` (`sub_4E18A0`): лежит в плоскости (касательная, вертикаль), полудиагональ = `size` (вершины на `size` от центра), БЕЗ камерного множителя; плоскость вертикальна — на всех вершинах отличается только вдоль касательной и Z.
    #[test]
    fn an_upright_ring_quad_stands_vertically_with_a_half_diagonal_of_size() {
        let mut upright = sprite();
        upright.size = 0.3;
        upright.orientation = SpriteOrientation::Upright {
            tangent: [0.0, -1.0, 0.0],
        };
        let vertices = sprite_vertices(&upright, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        for vertex in &vertices {
            // Плоскость: x фиксирован (нормаль квада — радиальное направление +X).
            assert!((vertex.position[0] - 10.0).abs() < 1e-6);
            let dy = vertex.position[1] - 20.0;
            let dz = vertex.position[2] - 30.0;
            assert!(
                ((dy * dy + dz * dz).sqrt() - 0.3).abs() < 1e-5,
                "вершины на Size от центра: {dy} {dz}"
            );
            assert!(dz.abs() > 0.2 && dy.abs() > 0.2, "углы по диагоналям");
        }
    }

    /// Квад — два треугольника по осям камеры с полурёбрами, которые оригинал масштабирует: `size * SPRITE_SCALE` вдоль каждого.
    #[test]
    fn a_sprite_becomes_six_vertices_on_the_camera_axes() {
        let vertices = sprite_vertices(&sprite(), [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let extent = 0.5 * SPRITE_SCALE;

        assert_eq!(vertices.len(), 6);
        // 0 левый-верх, 1 правый-верх, 2 правый-низ, 5 левый-низ; 3 и 4 повторяют 0 и 2, замыкая второй треугольник — это и делает его triangle LIST без индексов.
        assert_eq!(vertices[0].position, [10.0 - extent, 20.0, 30.0 + extent]);
        assert_eq!(vertices[1].position, [10.0 + extent, 20.0, 30.0 + extent]);
        assert_eq!(vertices[2].position, [10.0 + extent, 20.0, 30.0 - extent]);
        assert_eq!(vertices[3].position, vertices[0].position);
        assert_eq!(vertices[4].position, vertices[2].position);
        assert_eq!(vertices[5].position, [10.0 - extent, 20.0, 30.0 - extent]);

        // Квад центрирован на частице: шесть углов в среднем дают её позицию.
        let mean = vertices.iter().fold([0.0f32; 3], |acc, vertex| {
            [
                acc[0] + vertex.position[0] / 6.0,
                acc[1] + vertex.position[1] / 6.0,
                acc[2] + vertex.position[2] / 6.0,
            ]
        });
        for (value, expected) in mean.iter().zip(sprite().position.iter()) {
            assert!((value - expected).abs() < 1e-3, "{mean:?}");
        }
    }

    /// Билборд следует переданным осям: наклонённая камера наклоняет квад — ради этого его и пересобирают каждый кадр.
    #[test]
    fn the_quad_lies_in_the_plane_of_the_axes_it_is_given() {
        let right = [0.0, 1.0, 0.0];
        let up = [0.0, 0.0, 1.0];
        let vertices = sprite_vertices(&sprite(), right, up);
        let extent = 0.5 * SPRITE_SCALE;
        // При right = +Y квад вообще не покрывает X, а покрывает Y.
        assert_eq!(vertices[1].position, [10.0, 20.0 + extent, 30.0 + extent]);
        assert_eq!(vertices[5].position, [10.0, 20.0 - extent, 30.0 - extent]);
    }

    /// Декаль (`MarkEffect`) игнорирует камеру и лежит на ЗЕМЛЕ: базис квада (+X, +Y), z всех вершин равен z центра.
    #[test]
    fn a_ground_flat_sprite_ignores_the_camera_and_lies_on_the_ground_plane() {
        let mut sprite = sprite();
        sprite.orientation = SpriteOrientation::GroundFlat;
        // Декаль НЕ умножается на камерный SPRITE_SCALE: её Radius из данных — уже мировые единицы (blackmark Radius=1.0 ≈ гекс).
        let extent = 0.5;
        // Камера «повёрнута» — билборд лёг бы по ней, декаль нет.
        let vertices = sprite_vertices(&sprite, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        for vertex in &vertices {
            assert_eq!(vertex.position[2], 30.0, "z не меняется: {vertex:?}");
            assert!(
                (vertex.position[0] - 10.0).abs() <= extent * 1.001,
                "квад расползается по X: {vertex:?}"
            );
            assert!(
                (vertex.position[1] - 20.0).abs() <= extent * 1.001,
                "квад расползается по Y: {vertex:?}"
            );
        }
        // Углы доходят ровно до extent по обеим осям земли (right-top / left-bottom).
        assert_eq!(vertices[1].position, [10.0 + extent, 20.0 + extent, 30.0]);
        assert_eq!(vertices[5].position, [10.0 - extent, 20.0 - extent, 30.0]);
    }

    /// {ПСК sub_4DE0F0} квад `Segment` — трапеция вдоль оси, поперечина = `axis × взгляд камеры` (взгляд = `right × up`), ПОЛУширины концов: голова `width_first`, хвост `width_second` (полная ширина = 2W). {ПСК sub_4DEB20} UV: U поперёк, V вдоль (голова 0, хвост 1).
    #[test]
    fn a_segment_sprite_is_a_trapezoid_across_the_view_direction() {
        let mut sprite = sprite();
        sprite.orientation = SpriteOrientation::Segment {
            axis: [1.0, 0.0, 0.0],
            length: 2.0,
            width_first: 0.05,
            width_second: 0.08,
        };
        // right = +X, up = +Z: взгляд = right × up = (0, -1, 0); поперечина = (1,0,0) × (0,-1,0) = (0,0,-1).
        let vertices = sprite_vertices(&sprite, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);

        let heads: Vec<_> = vertices.iter().filter(|v| v.position[0] > 10.5).collect();
        let tails: Vec<_> = vertices.iter().filter(|v| v.position[0] < 9.5).collect();
        assert_eq!(heads.len(), 3, "три вершины головного конца");
        assert_eq!(tails.len(), 3, "три вершины хвостового конца");
        // Голова на x = 11 = 10 + length/2, полуширина 0.05; хвост на x = 9, полуширина 0.08; y-смещений нет.
        for vertex in &heads {
            assert_eq!(vertex.position[1], 20.0, "{vertex:?}");
            assert!((vertex.position[0] - 11.0).abs() < 1e-6, "{vertex:?}");
            assert!(
                ((vertex.position[2] - 30.0).abs() - 0.05).abs() < 1e-6,
                "полуширина головы: {vertex:?}"
            );
            assert_eq!(vertex.uv[1], sprite.uv[1], "голова v=0: {vertex:?}");
        }
        for vertex in &tails {
            assert_eq!(vertex.position[1], 20.0, "{vertex:?}");
            assert!((vertex.position[0] - 9.0).abs() < 1e-6, "{vertex:?}");
            assert!(
                ((vertex.position[2] - 30.0).abs() - 0.08).abs() < 1e-6,
                "полуширина хвоста: {vertex:?}"
            );
            assert_eq!(vertex.uv[1], sprite.uv[3], "хвост v=1: {vertex:?}");
        }
        // Оба знака поперечины на каждом конце — квад, а не линия; U поперёк: -side даёт u=1, +side даёт u=0.
        for end in [&heads, &tails] {
            assert!(end.iter().any(|v| v.position[2] > 30.0));
            assert!(end.iter().any(|v| v.position[2] < 30.0));
            for vertex in end {
                let expected = if vertex.position[2] > 30.0 {
                    sprite.uv[2]
                } else {
                    sprite.uv[0]
                };
                assert_eq!(vertex.uv[0], expected, "u поперёк ленты: {vertex:?}");
            }
        }
    }

    /// Ширина растёт с sin угла между осью и взглядом (поперечина не нормируется, `sub_4DE0F0`): под 30° к взгляду лента вдвое уже, вдоль взгляда схлопывается в линию без NaN.
    #[test]
    fn a_segment_narrows_with_the_angle_to_the_view_and_collapses_along_it() {
        let make = |axis: [f32; 3]| {
            let mut sprite = sprite();
            sprite.orientation = SpriteOrientation::Segment {
                axis,
                length: 2.0,
                width_first: 0.1,
                width_second: 0.1,
            };
            // right = +X, up = +Z, взгляд = (0, -1, 0).
            let vertices = sprite_vertices(&sprite, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            for vertex in &vertices {
                for component in vertex.position {
                    assert!(component.is_finite(), "без NaN: {vertex:?}");
                }
            }
            let span = |index: usize| {
                let (min, max) = vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
                    (lo.min(v.position[index]), hi.max(v.position[index]))
                });
                max - min
            };
            (span(0), span(2))
        };
        let (_, across_full) = make([1.0, 0.0, 0.0]);
        assert!((across_full - 0.2).abs() < 1e-5, "{across_full}");
        let (_, across_half) = make([0.5, -(0.75_f32.sqrt()), 0.0]);
        assert!(
            (across_half - 0.1).abs() < 1e-5,
            "под 30 градусов к взгляду ширина вдвое меньше: {across_half}"
        );
        let (_, across_zero) = make([0.0, 1.0, 0.0]);
        assert!(
            across_zero.abs() < 1e-6,
            "вдоль взгляда лента — линия: {across_zero}"
        );
    }

    /// `rgbGen vertex` / `alphaGen vertex` читают цвет с вершины, и оригинал пишет ОДИН упакованный цвет во все шесть: цвет только на первой вершине интерполировался бы градиентом по спрайту.
    #[test]
    fn every_vertex_of_a_quad_carries_the_particles_colour() {
        let sprite = sprite();
        let vertices = sprite_vertices(&sprite, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        for vertex in &vertices {
            assert_eq!(vertex.color, sprite.color);
        }
    }

    /// UV парны углам: `(u0,v0)` в левом-верхнем и далее по кругу, 3 и 4 повторяют 0 и 2 как позиции.
    #[test]
    fn the_uv_rectangle_maps_onto_the_corners_in_the_originals_order() {
        let sprite = sprite();
        let vertices = sprite_vertices(&sprite, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let [u0, v0, u1, v1] = sprite.uv;
        let uvs: Vec<[f32; 2]> = vertices.iter().map(|vertex| vertex.uv).collect();
        assert_eq!(
            uvs,
            vec![[u0, v0], [u1, v0], [u1, v1], [u0, v0], [u1, v1], [u0, v1],]
        );
    }

    /// Частица нулевого размера всё равно даёт шесть вершин в своей позиции: проход не должен её особо обрабатывать — число вершин определяет draw.
    #[test]
    fn a_zero_size_particle_degenerates_rather_than_disappearing() {
        let mut sprite = sprite();
        sprite.size = 0.0;
        let vertices = sprite_vertices(&sprite, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        for vertex in &vertices {
            assert_eq!(vertex.position, sprite.position);
        }
    }

    /// Проекция кадра 1536x768: камера смотрит вдоль +Y, мир z вверх.
    fn flare_screen() -> ScreenProjection {
        let view = glam::Mat4::look_at_rh(
            glam::Vec3::new(0.0, -20.0, 5.0),
            glam::Vec3::new(0.0, 0.0, 0.0),
            glam::Vec3::Z,
        );
        let projection = glam::Mat4::perspective_rh(std::f32::consts::FRAC_PI_3, 2.0, 0.5, 200.0);
        ScreenProjection {
            view_projection: projection * view,
            width: 1536.0,
            height: 768.0,
        }
    }

    /// Центр квада блика (среднее четырёх углов: вершины 0, 1, 2, 5).
    fn flare_centre(quad: &[ParticleVertex; VERTICES_PER_SPRITE]) -> glam::Vec3 {
        [0, 1, 2, 5]
            .iter()
            .map(|&i| glam::Vec3::from(quad[i].position))
            .sum::<glam::Vec3>()
            * 0.25
    }

    /// {ДИЗ 0x4E7A60, 0x497AD0, 0x4E75E0} Голова блика — МИРОВАЯ точка (`sub_497AD0` — `memcpy`, не проекция), квад рисуется в мире (`sub_4A1D20` ставит мешу флаг 4 → `sub_4978E0(2)`, вид и проекция камеры). Слой `Distance = −1` встаёт ровно над головой по X/Y, на высоте `D·0 = 0`, с полуосями `Size·SPRITE_SCALE` вдоль мировых осей камеры.
    #[test]
    fn a_lens_flare_at_distance_minus_one_sits_under_the_head_at_height_zero() {
        let screen = flare_screen();
        let mut flare = sprite();
        flare.position = [3.0, 1.0, 1.8];
        flare.size = 1.0;
        let right = [0.6, 0.0, 0.8];
        let up = [0.0, 1.0, 0.0];
        let quad = flare_vertices(&flare, -1.0, right, up, &screen).expect("голова в кадре");
        let centre = flare_centre(&quad);
        assert!(
            (centre - glam::Vec3::new(3.0, 1.0, 0.0)).length() < 1e-4,
            "{centre:?}"
        );
        let k = SPRITE_SCALE;
        let expected0 = glam::Vec3::new(3.0 - 0.6 * k, 1.0 + k, -0.8 * k);
        assert!(
            (glam::Vec3::from(quad[0].position) - expected0).length() < 1e-4,
            "угол (−right, +up) мировой: {:?}",
            quad[0].position
        );
    }

    /// {ДИЗ 0x4E75F4..0x4E767A} Центр = `C + (C − голова.xy)·D`, где `C = (int)ширина·0.5, (int)высота·0.5` — размер кадра в пикселях (`GraphPipe+0x34/+0x38`, `sub_497000` кладёт туда `sub_493130`/`sub_493140`), подставленный как МИРОВЫЕ координаты. Слой `D = 1` у кадра 1536x768 уходит в `(1536 − x, 768 − y)` — за сотни метров от головы, а не зеркально через центр экрана.
    #[test]
    fn a_lens_flare_with_a_positive_distance_lands_far_off_in_the_world() {
        let mut screen = flare_screen();
        screen.width = 1535.7;
        let mut flare = sprite();
        flare.position = [3.0, 1.0, 1.8];
        let quad = flare_vertices(&flare, 1.0, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], &screen)
            .expect("голова в кадре");
        let centre = flare_centre(&quad);
        let expected = glam::Vec3::new(2.0 * 767.5 - 3.0, 2.0 * 384.0 - 1.0, 0.0);
        assert!((centre - expected).length() < 1e-2, "{centre:?}");
    }

    /// {ДИЗ 0x4E74B0, 0x4A1D9C} Эффект рисуется, только если ящик `голова ± 1` не целиком вне пирамиды камеры (`sub_4AF970 != 1`): голова за спиной камеры — блика нет, где бы ни лёг его центр.
    #[test]
    fn a_lens_flare_whose_head_is_out_of_view_is_skipped() {
        let screen = flare_screen();
        let mut flare = sprite();
        flare.position = [0.0, -100.0, 5.0];
        assert!(flare_vertices(&flare, -1.0, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], &screen).is_none());
        flare.position = [400.0, 0.0, 0.0];
        assert!(flare_vertices(&flare, -1.0, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], &screen).is_none());
    }

    /// Проход без проекции кадра блики пропускает, а не рисует гигантским билбордом.
    #[test]
    fn a_lens_flare_without_a_screen_projection_is_skipped() {
        let mut flare = sprite();
        flare.orientation = SpriteOrientation::LensFlare { distance: 1.0 };
        flare.position = [0.0, 10.0, 5.0];
        let mut buffer = Vec::new();
        push_sprite(&mut buffer, &flare, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], None);
        assert!(buffer.is_empty());
    }
}
