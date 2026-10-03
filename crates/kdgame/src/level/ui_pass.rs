//! GPU-сторона интерфейса: один конвейер, один динамический вершинный буфер, один draw-вызов на серию квадов с общей текстурой. Этот проход выводит движок виджетов на экран; вся арифметика — в [`super::ui`], который о wgpu не знает, а здесь обрезанные блиты превращаются в квады и ведётся кэш текстур (то же разделение, что у [`super::halo`]/[`super::halo_pass`]).
//! Порядок рисования не обсуждается, поэтому квады никогда не сортируются: оригинал обходит детей `Widget` с ГОЛОВЫ двусвязного списка, так что ПОСЛЕДНЯЯ строка `Scripts/interface/<Screen>.txt` лежит сверху («raise», слот 5 `sub_4BA6F0` — перенос в ХВОСТ). Группировка по текстуре нарушила бы порядок; вместо этого список квадов обходится по порядку и новый draw начинается при смене текстуры: HUD стоит горсть draw'ов, а абзац любой длины — ровно один, потому что все глифы делят атлас шрифта.
//! Намеренно `FilterMode::Nearest`: оригинал блитит `RECT` в `RECT` 1:1, шрифты — битмапы (`smallest.mlf` высотой 11 пикселей), а цветовой ключ в `ui.wgsl` требует, чтобы тексель приходил бит в бит.

use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use wgpu::util::DeviceExt;

use super::assets::DecodedTexture;
use super::ui::{UiBlend, UiFrame};

/// Вершин на квад: два треугольника без индексов, как у любого другого квада этого рендерера.
const VERTICES_PER_QUAD: usize = 6;

/// Префикс ключей, которые [`UiPass::set_frame`] перезаливает КАЖДЫЙ кадр вместо кэша «один раз навсегда». Единственный потребитель — кадр сюжетного ролика, который [`GameScene`](super::scene::GameScene) кладёт в слой интерфейса, пока фильм играет поверх уровня: содержимое у него каждый кадр своё, а слот в кэше один и тот же.
pub const EPHEMERAL_KEY_PREFIX: &str = "kdr:ephemeral:";

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct UiVertex {
    /// Абсолютные пиксели устройства, y вниз.
    position: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
    /// [`UiBlend`] своим дискриминантом.
    blend: u32,
    /// Добивка до кратного 16 байтам, чтобы шагу не требовалось неявного округления.
    _pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Viewport {
    scale: [f32; 4],
}

/// Один непрерывный отрезок квадов с общей текстурой.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    slot: usize,
    first_vertex: u32,
    vertices: u32,
}

/// Всё нужное, чтобы нарисовать интерфейс поверх готового кадра.
pub struct UiPass {
    pipeline: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    viewport_bind_group: wgpu::BindGroup,
    /// Bind group'ы текстур по слотам; `slots` отображает ключ кадра в слот.
    bind_groups: Vec<wgpu::BindGroup>,
    slots: HashMap<String, usize>,
    vertex: wgpu::Buffer,
    capacity: usize,
    vertices: Vec<UiVertex>,
    runs: Vec<Run>,
    pictures: usize,
    glyphs: usize,
    viewport: (u32, u32),
    /// Кодирует ли цветовое вложение, под которое построен проход, sRGB при записи.
    ///
    /// Замеренный дефект: проход заливал каждую картинку интерфейса как [`wgpu::TextureFormat::Rgba8Unorm`] («байты в гамма-кодировке, сохранённые сырыми»), а `GameScene::render` отдаёт ему `frame.format` — формат ПОВЕРХНОСТИ, а она sRGB. Байты объявлялись линейными, сэмплировались без изменений и кодировались второй раз на выходе. Те же пиксели `GameScreen/metal.tga` под `weapon_icon` до правки:
    ///
    /// | source byte | on screen | `1.055·c^(1/2.4) − 0.055` of the source |
    /// |---|---|---|
    /// | `(26,11,18)` | `(88,59,75)` | `(90,60,76)` |
    /// | `(99,41,70)` | `(168,112,144)` | `(167,111,143)` |
    ///
    /// Правка — один круг туда и обратно, а не подкрутка шейдера: объявить текстуры [`wgpu::TextureFormat::Rgba8UnormSrgb`], чтобы сэмплер ДЕКОДИРОВАЛ их, а sRGB-цель кодировала заново. Цветовой ключ это переживает точно: голубой — `0x00`/`0xFF` на канал, и оба конца кривой передачи неподвижны (`0 → 0.0`, `255 → 1.0`).
    ///
    /// Цвет на квад требует того же по обратной причине: глиф пишет `text_color` прямо наружу, поэтому на входе он должен быть линейным, чтобы вернуться тем байтом, который задала таблица. `ui.wgsl` делает это под этим флагом.
    ///
    /// `false` для линейного вложения (офскрин-захват в `Rgba8Unorm`): там «байты насквозь» оригинального конвейера уже и происходит.
    srgb_target: bool,
}

impl UiPass {
    /// Строит конвейер. Текстур пока нет — они приходят с первым [`Self::set_frame`] и дальше кэшируются по ключу, как `SurfaceMgr` кэширует загруженный `.tga` по имени файла (`sub_4BCAF0`).
    pub fn create(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> UiPass {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ui.wgsl").into()),
        });
        let viewport_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui viewport layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                // И FRAGMENT тоже: флаг sRGB в `scale.z` читает фрагментная стадия (`UiPass::srgb_target`).
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
            ],
        });
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui viewport"),
            contents: bytemuck::bytes_of(&Viewport {
                scale: [1.0, 1.0, 0.0, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let viewport_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui viewport"),
            layout: &viewport_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            // См. док модуля: блит 1:1 и точный цветовой ключ требуют именно этого.
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui pipeline layout"),
            bind_group_layouts: &[&viewport_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<UiVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2,
                        1 => Float32x2,
                        2 => Float32x4,
                        3 => Uint32,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            // Глубины нет: проход идёт после того, как уровень уже блитнут в кадр.
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let srgb_target = color_format.is_srgb();
        let capacity = 512 * VERTICES_PER_QUAD;
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui vertices"),
            contents: bytemuck::cast_slice(&vec![UiVertex::default(); capacity]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        UiPass {
            pipeline,
            texture_layout,
            sampler,
            uniform,
            viewport_bind_group,
            bind_groups: Vec::new(),
            slots: HashMap::new(),
            vertex,
            capacity,
            vertices: Vec::with_capacity(capacity),
            runs: Vec::new(),
            pictures: 0,
            glyphs: 0,
            viewport: (0, 0),
            srgb_target,
        }
    }

    /// Декодирует ли проход свои текстуры при сэмплировании — см. [`UiPass::srgb_target`].
    #[must_use]
    pub fn is_srgb_target(&self) -> bool {
        self.srgb_target
    }

    /// Сколько квадов картинок дал последний [`Self::set_frame`].
    #[must_use]
    pub fn pictures_drawn(&self) -> usize {
        self.pictures
    }

    /// Сколько квадов глифов он дал. Диагностика: по ней тест видит, что строка действительно стала геометрией, а не пропала из-за отсутствующего шрифта.
    #[must_use]
    pub fn glyphs_drawn(&self) -> usize {
        self.glyphs
    }

    /// И то и другое вместе.
    #[must_use]
    pub fn quads_drawn(&self) -> usize {
        self.pictures + self.glyphs
    }

    /// Сколько различных текстур держит кэш. HUD нужно пара дюжин, и они грузятся один раз на жизнь прохода.
    #[must_use]
    pub fn textures_cached(&self) -> usize {
        self.bind_groups.len()
    }

    /// Загружает текстуры, которые приносит кадр, и перестраивает все квады.
    ///
    /// `width`/`height` — размеры фреймбуфера (ФИЗИЧЕСКИЕ пиксели), и вместе с построенной из них ортогональной проекцией они — ВСЯ система координат прохода.
    ///
    /// HiDPI: `ui_scale` (ЦЕЛЫЙ множитель, `skin_ui::scene::GpuFrame::whole_ui_scale`) — единственная ручка всей истории. Движок виджетов (`super::ui`, HUD, внутриигровые экраны) раскладывает в ЛОГИЧЕСКИХ пикселях — `frame.width / ui_scale × frame.height / ui_scale`, потому что HUD 640×480, брошенный в ретина-фреймбуфер 2560×1600 один к одному, — дефект «HUD ужасно мал», замеренный владельцем. Каждое место назначения квада умножается обратно на `ui_scale` ЗДЕСЬ — единственный шов между двумя пространствами, — так что раскладка сцены ложится на физические пиксели ровно в `ui_scale` раз крупнее, пока ортогональная остаётся физической. Целый множитель держит умножение точным (целое × целое), так что пиксель-арт не плывёт — те же соображения, по которым `skin_ui::window::letterbox` округляет свой масштаб. `ui_scale == 1` умножает на `1.0` — тождество, квады байт в байт прежние.
    ///
    /// Ключи с префиксом [`EPHEMERAL_KEY_PREFIX`] — кадр фильма — НЕ кэшируются: каждый такой ключ перезаливается заново в свой же слот. Обычный кэш «загрузил один раз навсегда» держал бы первый кадр ролика до конца показа; эфемерный ключ и держит размер кэша постоянным, и доводит каждый кадр до GPU.
    pub fn set_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &UiFrame,
        width: u32,
        height: u32,
        ui_scale: u32,
    ) {
        // Индекс текстуры кадра -> слот кэша.
        let mut mapping: Vec<usize> = Vec::with_capacity(frame.textures.len());
        for texture in &frame.textures {
            let ephemeral = texture.key.starts_with(EPHEMERAL_KEY_PREFIX);
            let slot = match self.slots.get(&texture.key) {
                Some(slot) if !ephemeral => *slot,
                Some(slot) => {
                    self.bind_groups[*slot] = upload(
                        device,
                        queue,
                        &self.texture_layout,
                        &self.sampler,
                        &texture.key,
                        &texture.image,
                        self.srgb_target,
                    );
                    *slot
                }
                None => {
                    let slot = self.bind_groups.len();
                    let bind_group = upload(
                        device,
                        queue,
                        &self.texture_layout,
                        &self.sampler,
                        &texture.key,
                        &texture.image,
                        self.srgb_target,
                    );
                    self.bind_groups.push(bind_group);
                    self.slots.insert(texture.key.clone(), slot);
                    slot
                }
            };
            mapping.push(slot);
        }

        self.vertices.clear();
        self.runs.clear();
        self.pictures = 0;
        self.glyphs = 0;
        for quad in &frame.quads {
            let Some(&slot) = mapping.get(quad.texture) else {
                continue;
            };
            let Some(texture) = frame.textures.get(quad.texture) else {
                continue;
            };
            let (atlas_width, atlas_height) = (
                texture.image.width.max(1) as f32,
                texture.image.height.max(1) as f32,
            );
            // HiDPI: логические пиксели раскладки → физические пиксели фреймбуфера. См. док метода; при `k == 1.0` умножение — тождество, хосты с масштабом 1 не затронуты.
            let k = ui_scale.max(1) as f32;
            let (x0, y0) = (quad.dst[0] as f32 * k, quad.dst[1] as f32 * k);
            let (x1, y1) = (quad.dst[2] as f32 * k, quad.dst[3] as f32 * k);
            let u0 = quad.src[0] as f32 / atlas_width;
            let v0 = quad.src[1] as f32 / atlas_height;
            let u1 = quad.src[2] as f32 / atlas_width;
            let v1 = quad.src[3] as f32 / atlas_height;
            let blend = quad.blend as u32;
            match quad.blend {
                UiBlend::Picture => self.pictures += 1,
                UiBlend::Glyph => self.glyphs += 1,
            }
            let first_vertex = self.vertices.len() as u32;
            match self.runs.last_mut() {
                Some(run) if run.slot == slot => run.vertices += VERTICES_PER_QUAD as u32,
                _ => self.runs.push(Run {
                    slot,
                    first_vertex,
                    vertices: VERTICES_PER_QUAD as u32,
                }),
            }
            for (position, uv) in [
                ([x0, y0], [u0, v0]),
                ([x1, y0], [u1, v0]),
                ([x0, y1], [u0, v1]),
                ([x1, y0], [u1, v0]),
                ([x1, y1], [u1, v1]),
                ([x0, y1], [u0, v1]),
            ] {
                self.vertices.push(UiVertex {
                    position,
                    uv,
                    color: quad.color,
                    blend,
                    _pad: [0; 3],
                });
            }
        }

        if self.vertices.len() > self.capacity {
            self.capacity = self.vertices.len().next_power_of_two();
            self.vertex = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ui vertices"),
                size: (self.capacity * std::mem::size_of::<UiVertex>()) as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            // Bind group'ы вершинный буфер не держат, поэтому его замена перестройки не требует.
        }
        if !self.vertices.is_empty() {
            queue.write_buffer(&self.vertex, 0, bytemuck::cast_slice(&self.vertices));
        }
        if self.viewport != (width, height) {
            self.viewport = (width, height);
            queue.write_buffer(
                &self.uniform,
                0,
                bytemuck::bytes_of(&Viewport {
                    scale: [
                        1.0 / width.max(1) as f32,
                        1.0 / height.max(1) as f32,
                        // z несёт флаг sRGB — см. `UiPass::srgb_target`.
                        f32::from(u8::from(self.srgb_target)),
                        0.0,
                    ],
                }),
            );
        }
    }

    /// Рисует то, что дал последний [`Self::set_frame`], в проход, уже держащий готовый кадр.
    pub fn draw<'pass>(&'pass self, pass: &mut wgpu::RenderPass<'pass>) {
        if self.vertices.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.viewport_bind_group, &[]);
        let bytes = (self.vertices.len() * std::mem::size_of::<UiVertex>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, self.vertex.slice(..bytes));
        for run in &self.runs {
            let Some(bind_group) = self.bind_groups.get(run.slot) else {
                continue;
            };
            pass.set_bind_group(1, bind_group, &[]);
            pass.draw(run.first_vertex..run.first_vertex + run.vertices, 0..1);
        }
    }
}

/// Одна текстура в кэш. Свободная функция, а не метод, чтобы вызывающий мог положить результат прямо в [`UiPass::bind_groups`], не удерживая `&self` через `&mut`.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    key: &str,
    image: &DecodedTexture,
    srgb_target: bool,
) -> wgpu::BindGroup {
    let size = wgpu::Extent3d {
        width: image.width.max(1),
        height: image.height.max(1),
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(key),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Байты интерфейса УЖЕ гамма-кодированы (они из `.tga`, нарисованного для поверхности DirectDraw, не слышавшей про sRGB), поэтому против sRGB-вложения их надо ДЕКОДИРОВАТЬ при сэмплировании и перекодировать при записи — круг, возвращающий исходный байт. Объявление их линейными было замеренным двойным кодированием (числа — `UiPass::srgb_target`). Против линейного вложения с ними не должно происходить ничего, что и делает `Rgba8Unorm`.
        //
        // Альфа в ОБОИХ форматах освобождена от функции передачи, так что атлас глифов `.mlf` — чей байт покрытие, а не цвет, и читается только через `.a`, — не затронут в любом случае.
        format: if srgb_target {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    if !image.rgba.is_empty() {
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &image.rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(image.width.max(1) * 4),
                rows_per_image: Some(image.height.max(1)),
            },
            size,
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(key),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}
