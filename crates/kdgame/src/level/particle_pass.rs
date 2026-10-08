//! GPU-сторона спрайтов частиц: один динамический вершинный буфер, один пайплайн и один draw на материал. По структуре — [`super::halo_pass`] с двумя отличиями, продиктованными данными:
//!
//! * симуляция живёт здесь: [`super::gpu::PreparedLevel`] — неизменяемый снимок, общий между кадрами, поэтому проход клонирует системы уровня при создании и владеет ими, каждый кадр зовя [`ParticleSystem::update`], затем [`ParticleSystem::sprites`]. Пропуск `update` — не мелочь: `FlySystem::sprites` вообще не принимает время, светлячки повисли бы неподвижно;
//! * единого материала нет: пять шипнутых систем называют пять материалов с тремя разными blend и (у `smoke`) alpha test, поэтому проход группирует системы по материалу и рисует группу за группой.
//!
//! Вся арифметика — в [`super::particles`], не знающем про wgpu; здесь вывод лишь превращается в билборды и кладётся в буфер.

use bytemuck::{Pod, Zeroable};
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
        | SpriteOrientation::ScreenFlare { .. }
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

/// Кладёт вершины одного спрайта в буфер: блик ([`SpriteOrientation::ScreenFlare`]) идёт через [`flare_vertices`] и пропускается без проекции кадра, остальные — через [`sprite_vertices`].
fn push_sprite(
    vertices: &mut Vec<ParticleVertex>,
    sprite: &ParticleSprite,
    right: [f32; 3],
    up: [f32; 3],
    screen: Option<&ScreenProjection>,
) {
    if let SpriteOrientation::ScreenFlare { distance } = sprite.orientation {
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
    pipeline: wgpu::RenderPipeline,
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

/// Всё для рисования частиц одного уровня.
pub struct ParticlePass {
    /// Параллельно материалам, с которыми создан проход: индекс `material` системы выбирает группу напрямую.
    groups: Vec<MaterialGroup>,
    systems: Vec<ParticleSimulation>,
    /// Спрайты СОБЫТИЙНЫХ эффектов этого кадра по индексу материала: ставит снаружи [`Self::set_event_sprites`], расходует [`Self::update`]. Не заливается сразу: тип видит `queue` только внутри `update` (контракт «вызывающий кладёт, рендер заливает» всех изменяемых проходов).
    pending_events: Vec<(usize, Vec<ParticleSprite>)>,
    /// Проекция кадра для экранных бликов ([`SpriteOrientation::ScreenFlare`]); ставит [`Self::set_screen`]. `None` — блики пропускаются: без проекции их положение не определено.
    screen: Option<ScreenProjection>,
}

/// Проекция кадра, которой строится экранный блик ([`flare_vertices`]): матрица вида-проекции камеры (глубина wgpu `0..1`) и размер кадра в физических пикселях.
#[derive(Clone, Copy, Debug)]
pub struct ScreenProjection {
    pub view_projection: glam::Mat4,
    pub width: f32,
    pub height: f32,
}

/// Высота кадра, к которой привязан пиксельный полуразмер блика `Size·SPRITE_SCALE`. {ВЫВ}: разрешение оригинала в данных не записано; блик в оригинале меряется в пикселях ЕГО кадра, поэтому на больших кадрах порт растит его пропорционально высоте. 768 — типичный кадр 2004 года (1024x768).
const FLARE_REFERENCE_HEIGHT: f32 = 768.0;

/// Четыре вершины блика `LensFlareEffect` (`sub_4E75E0`) в ЭКРАННОМ пространстве, переведённые обратно в мир, чтобы тот же вершинный шейдер прохода их спроецировал в те же пиксели.
///
/// ```text
/// head   = пиксель головы пули (проекция кадра)
/// centre = (W/2, H/2) + ((W/2, H/2) − head) · Distance        // v9, v10
/// k      = Size · dword_70ED9C (= SPRITE_SCALE)               // v24..v23
/// угол   = centre + (sr · right.xy + su · up.xy) · k           // оси = XY правой/верхней осей камеры (+0x6C, +0x78)
/// ```
///
/// {ДИЗ 0x4E75E0} Оригинал пишет предпроецированные вершины `(x, y, z)` в пикселях; порт возвращает их на плоскость почти вплотную к ближней, где они не заслоняются сценой и проходят проверку глубины. Голова за камерой (`w <= 0`) — блика нет (`None`).
#[must_use]
pub fn flare_vertices(
    sprite: &ParticleSprite,
    distance: f32,
    right: [f32; 3],
    up: [f32; 3],
    screen: &ScreenProjection,
) -> Option<[ParticleVertex; VERTICES_PER_SPRITE]> {
    if screen.width < 1.0 || screen.height < 1.0 {
        return None;
    }
    let clip = screen.view_projection
        * glam::Vec4::new(
            sprite.position[0],
            sprite.position[1],
            sprite.position[2],
            1.0,
        );
    if clip.w <= 1e-6 {
        return None;
    }
    let head = (
        (clip.x / clip.w * 0.5 + 0.5) * screen.width,
        (0.5 - clip.y / clip.w * 0.5) * screen.height,
    );
    let (half_w, half_h) = (screen.width * 0.5, screen.height * 0.5);
    let centre = (
        half_w + (half_w - head.0) * distance,
        half_h + (half_h - head.1) * distance,
    );
    let k = sprite.size * SPRITE_SCALE * screen.height / FLARE_REFERENCE_HEIGHT;
    let inverse = screen.view_projection.inverse();
    let [u0, v0, u1, v1] = sprite.uv;
    let corner = |sr: f32, su: f32, uv: [f32; 2]| {
        let x = centre.0 + (sr * right[0] + su * up[0]) * k;
        let y = centre.1 + (sr * right[1] + su * up[1]) * k;
        let ndc = glam::Vec4::new(
            x / screen.width * 2.0 - 1.0,
            1.0 - y / screen.height * 2.0,
            0.001,
            1.0,
        );
        let world = inverse * ndc;
        let w = if world.w.abs() > 1e-9 { world.w } else { 1.0 };
        ParticleVertex {
            position: [world.x / w, world.y / w, world.z / w],
            uv,
            color: sprite.color,
        }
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
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("particle shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("particles.wgsl").into()),
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
        });
        // `clampmap`, не `map`: все материалы частиц адресуют текстуру с зажимом, и здесь это существенно: текстуры спрайтов — атласы 2x2, частица сэмплирует один квадрант, а повтор подмешал бы противоположный квадрант в краевые тексели квада.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("particle sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // Трилинейный: стадия 0 оригинала ставит MIPFILTER = LINEAR ({ПСК sub_402790}).
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("particle pipeline layout"),
            bind_group_layouts: &[camera_layout, &material_layout],
            push_constant_ranges: &[],
        });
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
            systems,
            pending_events: Vec::new(),
            screen: None,
        }
    }

    /// Проекция текущего кадра для экранных бликов; ставится ДО [`Self::update`] каждый кадр.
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
            for sprite in simulation.system.sprites(now) {
                if group.vertices.len() + VERTICES_PER_SPRITE > group.capacity {
                    break;
                }
                push_sprite(
                    &mut group.vertices,
                    &sprite,
                    right,
                    up,
                    self.screen.as_ref(),
                );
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

/// Часть аргументов [`ParticlePass::create`] на материал, сгруппированная ради читаемой сигнатуры конструктора.
struct MaterialGroupSetup<'a> {
    material: &'a ParticleMaterialSetup<'a>,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    capacity: usize,
}

impl MaterialGroup {
    fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shader: &wgpu::ShaderModule,
        pipeline_layout: &wgpu::PipelineLayout,
        material_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        setup: MaterialGroupSetup<'_>,
    ) -> Self {
        let MaterialGroupSetup {
            material,
            color_format,
            depth_format,
            capacity,
        } = setup;
        let texture = material.texture;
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
            wgpu::ImageCopyTexture {
                texture: &gpu_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &texture.rgba,
            wgpu::ImageDataLayout {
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
                wgpu::ImageCopyTexture {
                    texture: &gpu_texture,
                    mip_level: index as u32 + 1,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                rgba,
                wgpu::ImageDataLayout {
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
        let view = gpu_texture.create_view(&wgpu::TextureViewDescriptor::default());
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
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(&format!("particle pipeline {}", material.name)),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ParticleVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x2,
                        2 => Float32x4,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: material.blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // У квада, обращённого к камере, нет осмысленного обхода для отсечения.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("particle vertices {}", material.name)),
            contents: bytemuck::cast_slice(&vec![ParticleVertex::default(); capacity.max(1)]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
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

    /// Вершинная структура совпадает с `array_stride` и `vertex_attr_array` пайплайна; дополненная или переставленная перекосила бы каждый квад.
    #[test]
    fn the_vertex_layout_is_tightly_packed() {
        assert_eq!(std::mem::size_of::<ParticleVertex>(), 9 * 4);
        assert_eq!(std::mem::size_of::<MaterialUniform>(), 3 * 16 + 64);
    }

    /// Проекция кадра 1536x768 (кадр-образец ровно 768 по высоте): камера смотрит вдоль +Y, мир z вверх.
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

    /// Мировая точка → пиксель кадра (тот же путь, что у вершинного шейдера).
    fn to_pixel(screen: &ScreenProjection, p: [f32; 3]) -> (f32, f32) {
        let clip = screen.view_projection * glam::Vec4::new(p[0], p[1], p[2], 1.0);
        (
            (clip.x / clip.w * 0.5 + 0.5) * screen.width,
            (0.5 - clip.y / clip.w * 0.5) * screen.height,
        )
    }

    /// `sub_4E75E0`: центр блика = `центр экрана + (центр − пиксель головы)·Distance`, полуразмер в ПИКСЕЛЯХ = `Size·SPRITE_SCALE` (а не в мировых метрах): слой `Size=10` даёт ~36 px, а не 36 м, как рисовал порт, пока блик был билбордом на голове.
    #[test]
    fn a_lens_flare_is_a_pixel_quad_mirrored_through_the_screen_centre() {
        let screen = flare_screen();
        let head_world = [3.0, 0.0, 0.0];
        let head = to_pixel(&screen, head_world);
        let mut flare = sprite();
        flare.position = head_world;
        flare.size = 10.0;
        let right = [1.0, 0.0, 0.0];
        let up = [0.0, 1.0, 0.0];
        let quad = flare_vertices(&flare, -1.1, right, up, &screen).expect("голова перед камерой");
        let pixels: Vec<(f32, f32)> = quad.iter().map(|v| to_pixel(&screen, v.position)).collect();
        let centre = (
            768.0 + (768.0 - head.0) * -1.1,
            384.0 + (384.0 - head.1) * -1.1,
        );
        let k = 10.0 * SPRITE_SCALE;
        assert!((pixels[0].0 - (centre.0 - k)).abs() < 0.2, "{pixels:?}");
        assert!((pixels[0].1 - (centre.1 + k)).abs() < 0.2);
        assert!((pixels[1].0 - (centre.0 + k)).abs() < 0.2);
        assert!((pixels[2].1 - (centre.1 - k)).abs() < 0.2);
        let world_span =
            (glam::Vec3::from(quad[1].position) - glam::Vec3::from(quad[0].position)).length();
        assert!(
            world_span < 1.0,
            "блик не раздут до мировых метров: {world_span}"
        );
    }

    /// Вне проекции (голова за камерой) блика нет, а проход без проекции кадра блики пропускает, а не рисует гигантским билбордом.
    #[test]
    fn a_lens_flare_without_a_head_in_front_is_skipped() {
        let screen = flare_screen();
        let mut flare = sprite();
        flare.orientation = SpriteOrientation::ScreenFlare { distance: 1.0 };
        flare.position = [0.0, -100.0, 5.0];
        assert!(flare_vertices(&flare, 1.0, [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], &screen).is_none());
        let mut buffer = Vec::new();
        push_sprite(&mut buffer, &flare, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], None);
        assert!(buffer.is_empty());
    }
}
