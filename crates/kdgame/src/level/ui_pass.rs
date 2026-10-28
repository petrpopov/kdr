//! GPU-сторона интерфейса: один конвейер, один динамический вершинный буфер, один draw-вызов на серию квадов с общей текстурой. Этот проход выводит движок виджетов на экран; вся арифметика — в [`super::ui`], который о wgpu не знает, а здесь обрезанные блиты превращаются в квады и ведётся кэш текстур (то же разделение, что у [`super::halo`]/[`super::halo_pass`]).
//! Порядок рисования не обсуждается, поэтому квады никогда не сортируются: оригинал обходит детей `Widget` с ГОЛОВЫ двусвязного списка, так что ПОСЛЕДНЯЯ строка `Scripts/interface/<Screen>.txt` лежит сверху («raise», слот 5 `sub_4BA6F0` — перенос в ХВОСТ). Группировка по текстуре нарушила бы порядок; вместо этого список квадов обходится по порядку и новый draw начинается при смене текстуры: HUD стоит горсть draw'ов, а абзац любой длины — ровно один, потому что все глифы делят атлас шрифта.
//! Текстуры оригинала (`DecodedTexture::scale == 1`) выбираются `FilterMode::Nearest`: оригинал блитит `RECT` в `RECT` 1:1, шрифты — битмапы (`smallest.mlf` высотой 11 пикселей), а цветовой ключ в `ui.wgsl` требует, чтобы тексель приходил бит в бит.
//! HD-текстуры (`scale > 1`: картинки и атласы шрифтов из `kdrport_hd/`) — полная mip-цепочка ([`super::ui_mips`]) и трилинейная выборка: раскладка идёт в логических пикселях с дробным множителем, и каждая HD-картинка рисуется уменьшенной. Цветового ключа у них нет (настоящая альфа), поэтому квады таких текстур уходят в шейдер с отдельным кодом [`BLEND_HD_PICTURE`].

use crate::level::gpu::shared;
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::sync::Arc;
use wgpu::util::DeviceExt;

use super::assets::DecodedTexture;
use super::ui::{UiBlend, UiFrame, UiQuad};

/// Вершин на квад: два треугольника без индексов, как у любого другого квада этого рендерера.
const VERTICES_PER_QUAD: usize = 6;

/// Код смешивания для картинки HD-текстуры в вершине: как [`UiBlend::Picture`], но без отбраковки по голубому ключу (у HD-арта прозрачность — альфа). Значения 0 и 1 — [`UiBlend`].
const BLEND_HD_PICTURE: u32 = 2;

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

/// Текстура слота кэша.
struct SlotTexture {
    texture: wgpu::Texture,
    size: (u32, u32),
    /// Только у эфемерных слотов ([`EPHEMERAL_KEY_PREFIX`]): чьё содержимое сейчас в `texture`. `Arc` держится, а не сравнивается по адресу, чтобы освобождённый и занятый заново адрес не выдал чужую картинку за прежнюю.
    source: Option<Arc<DecodedTexture>>,
}

/// Входы, из которых собраны `vertices` и `runs`.
#[derive(Default)]
struct BuiltKey {
    quads: Vec<UiQuad>,
    mapping: Vec<usize>,
    ui_scale: f32,
    /// Пусто, пока ничего не собрано: первый кадр обязан собраться, даже если он пустой.
    valid: bool,
}

/// Всё нужное, чтобы нарисовать интерфейс поверх готового кадра.
pub struct UiPass {
    pipeline: Arc<wgpu::RenderPipeline>,
    texture_layout: Arc<wgpu::BindGroupLayout>,
    sampler: Arc<wgpu::Sampler>,
    /// Трилинейная выборка для HD-текстур.
    smooth_sampler: Arc<wgpu::Sampler>,
    uniform: wgpu::Buffer,
    viewport_bind_group: wgpu::BindGroup,
    /// Bind group'ы текстур по слотам; `slots` отображает ключ кадра в слот.
    bind_groups: Vec<wgpu::BindGroup>,
    /// Текстура и источник каждого слота (параллельно `bind_groups`): эфемерному слоту нужно знать, что в нём лежит, чтобы не заливать то же самое снова.
    slot_textures: Vec<SlotTexture>,
    slots: HashMap<String, usize>,
    /// Индекс текстуры кадра -> слот; буфер живёт между кадрами, чтобы не аллоцировать каждый раз.
    mapping: Vec<usize>,
    /// Что лежит в `vertices`: по этому сравнивается следующий кадр, и совпавший не пересобирается и не заливается.
    built: BuiltKey,
    vertex: wgpu::Buffer,
    capacity: usize,
    vertices: Vec<UiVertex>,
    runs: Vec<Run>,
    pictures: usize,
    glyphs: usize,
    viewport: (u32, u32),
    /// Кодирует ли цветовое вложение прохода sRGB при записи.
    ///
    /// Замеренный дефект: проход заливал картинки как [`wgpu::TextureFormat::Rgba8Unorm`] («байты в
    /// гамма-кодировке, сырыми»), а `GameScene::render` отдаёт `frame.format` — sRGB поверхности:
    /// байты объявлялись линейными, сэмплировались без изменений и кодировались второй раз. Пиксели
    /// `GameScreen/metal.tga` под `weapon_icon` до правки:
    ///
    /// | source byte | on screen | `1.055·c^(1/2.4) − 0.055` of the source |
    /// |---|---|---|
    /// | `(26,11,18)` | `(88,59,75)` | `(90,60,76)` |
    /// | `(99,41,70)` | `(168,112,144)` | `(167,111,143)` |
    ///
    /// Правка — круг туда-обратно: текстуры [`wgpu::TextureFormat::Rgba8UnormSrgb`] (сэмплер
    /// ДЕКОДИРУЕТ, sRGB-цель кодирует заново). Цветовой ключ переживает точно: голубой —
    /// `0x00`/`0xFF` на канал, концы кривой неподвижны. Цвет на квад — по обратной причине: глиф
    /// пишет `text_color` наружу, на входе он линеен (`ui.wgsl` под этим флагом). `false` для
    /// линейного вложения (офскрин-захват `Rgba8Unorm`).
    srgb_target: bool,
}

impl UiPass {
    /// Строит конвейер. Текстур пока нет — они приходят с первым [`Self::set_frame`] и дальше кэшируются по ключу, как `SurfaceMgr` кэширует загруженный `.tga` по имени файла (`sub_4BCAF0`).
    pub fn create(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> UiPass {
        let shader = shared(device, "ui:shader", || {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("ui shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("ui.wgsl").into()),
            })
        });
        let viewport_layout = shared(device, "ui:layout:viewport", || {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
            })
        });
        let texture_layout = shared(device, "ui:layout:texture", || {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("ui texture layout"),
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
                ],
            })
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
        let sampler = shared(device, "ui:sampler", || {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("ui sampler"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                // См. док модуля: блит 1:1 и точный цветовой ключ требуют именно этого.
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                ..Default::default()
            })
        });
        let smooth_sampler = shared(device, "ui:sampler:trilinear", || {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("ui sampler trilinear"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            })
        });
        let pipeline_layout = shared(device, "ui:pipeline_layout", || {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("ui pipeline layout"),
                bind_group_layouts: &[Some(&viewport_layout), Some(&texture_layout)],
                immediate_size: 0,
            })
        });
        let pipeline = shared(device, &format!("ui:pipeline:{color_format:?}"), || {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("ui pipeline"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<UiVertex>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x2,
                            1 => Float32x2,
                            2 => Float32x4,
                            3 => Uint32,
                        ],
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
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
                multiview_mask: None,
                cache: crate::level::gpu::pipeline_cache(device).as_deref(),
            })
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
            smooth_sampler,
            uniform,
            viewport_bind_group,
            bind_groups: Vec::new(),
            slot_textures: Vec::new(),
            slots: HashMap::new(),
            mapping: Vec::new(),
            built: BuiltKey::default(),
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

    /// Сколько квадов картинок дал последний [`Self::set_frame`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn pictures_drawn(&self) -> usize {
        self.pictures
    }

    /// Сколько квадов глифов он дал. Диагностика: по ней тест видит, что строка действительно стала геометрией, а не пропала из-за отсутствующего шрифта.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn textures_cached(&self) -> usize {
        self.bind_groups.len()
    }

    /// Загружает текстуры кадра и перестраивает все квады.
    ///
    /// `width`/`height` — ФИЗИЧЕСКИЕ пиксели, с ортогональной проекцией — ВСЯ система координат
    /// прохода. HiDPI: `ui_scale` (целый или, с HD-картинками, кратный 1/16: `crate::logic::ui_scale`) —
    /// единственная ручка: виджеты (`super::ui`, HUD, экраны) раскладываются в ЛОГИЧЕСКИХ пикселях
    /// (`frame.width / ui_scale × frame.height / ui_scale`; HUD 640×480 в ретина 2560×1600 один к
    /// одному — дефект «HUD ужасно мал»), каждое место назначения квада здесь умножается обратно на
    /// `ui_scale` (единственный шов), а ортогональная остаётся физической. Целый множитель точен
    /// (пиксель-арт не плывёт, как `skin_ui::window::letterbox`); `ui_scale == 1` — тождество; при
    /// дробном края квадов округляются до физических пикселей, а HD-текстуры сглаживаются.
    /// `src` квада — в логических пикселях картинки, у HD-текстуры проход умножает его на её `scale`.
    /// Ключи с [`EPHEMERAL_KEY_PREFIX`] (кадр фильма) НЕ кэшируются: перезаливаются в свой слот
    /// (обычный кэш держал бы первый кадр ролика); кэш постоянного размера, каждый кадр доходит до
    /// GPU.
    pub fn set_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &UiFrame,
        width: u32,
        height: u32,
        ui_scale: f32,
    ) {
        // Индекс текстуры кадра -> слот кэша.
        let mut mapping = std::mem::take(&mut self.mapping);
        mapping.clear();
        // Эфемерная текстура сменила содержимое: UV зависят от размера атласа, поэтому кадр надо собрать заново.
        let mut refreshed = false;
        for texture in &frame.textures {
            let ephemeral = texture.key.starts_with(EPHEMERAL_KEY_PREFIX);
            let slot = match self.slots.get(&texture.key) {
                Some(slot) if !ephemeral => *slot,
                Some(slot) => {
                    let held = &mut self.slot_textures[*slot];
                    let same = held
                        .source
                        .as_ref()
                        .is_some_and(|source| Arc::ptr_eq(source, &texture.image));
                    if !same {
                        refreshed = true;
                        let size = (texture.image.width.max(1), texture.image.height.max(1));
                        if held.size == size {
                            // Тот же размер (кадр ролика): перезаливаем в готовую текстуру, bind group остаётся.
                            write_image(queue, &held.texture, &texture.image);
                            held.source = Some(Arc::clone(&texture.image));
                        } else {
                            let (new_texture, bind_group) = upload(
                                device,
                                queue,
                                &self.texture_layout,
                                &self.sampler,
                                &self.smooth_sampler,
                                &texture.key,
                                &texture.image,
                                self.srgb_target,
                            );
                            *held = SlotTexture {
                                texture: new_texture,
                                size,
                                source: Some(Arc::clone(&texture.image)),
                            };
                            self.bind_groups[*slot] = bind_group;
                        }
                    }
                    *slot
                }
                None => {
                    let slot = self.bind_groups.len();
                    let (new_texture, bind_group) = upload(
                        device,
                        queue,
                        &self.texture_layout,
                        &self.sampler,
                        &self.smooth_sampler,
                        &texture.key,
                        &texture.image,
                        self.srgb_target,
                    );
                    self.bind_groups.push(bind_group);
                    self.slot_textures.push(SlotTexture {
                        texture: new_texture,
                        size: (texture.image.width.max(1), texture.image.height.max(1)),
                        source: ephemeral.then(|| Arc::clone(&texture.image)),
                    });
                    self.slots.insert(texture.key.clone(), slot);
                    refreshed |= ephemeral;
                    slot
                }
            };
            mapping.push(slot);
        }

        // Те же квады на тех же слотах при том же множителе: вершины и `runs` уже верны, сборку и заливку пропускаем (меню и HUD стоят неподвижно большую часть времени).
        let ui_scale = if ui_scale.is_finite() {
            ui_scale.max(1.0)
        } else {
            1.0
        };
        let unchanged = self.built.valid
            && !refreshed
            && self.built.ui_scale == ui_scale
            && self.built.mapping == mapping
            && self.built.quads == frame.quads;
        if unchanged {
            self.mapping = mapping;
            self.set_viewport(queue, width, height);
            return;
        }
        self.built.quads.clear();
        self.built.quads.extend_from_slice(&frame.quads);
        self.built.mapping.clone_from(&mapping);
        self.built.ui_scale = ui_scale;
        self.built.valid = true;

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
            // `src` квада — в логических пикселях картинки; у HD-текстуры тексель в `scale` раз мельче.
            let texel = texture.image.scale.max(1) as f32;
            // HiDPI: логические пиксели раскладки → физические пиксели фреймбуфера. См. док метода; при целом `k` умножение точно и `round` — тождество (хосты с целым масштабом не затронуты), при дробном края квадов ложатся на границы физических пикселей: соседние квады сходятся без щелей.
            let k = ui_scale;
            let (x0, y0) = (
                (quad.dst[0] as f32 * k).round(),
                (quad.dst[1] as f32 * k).round(),
            );
            let (x1, y1) = (
                (quad.dst[2] as f32 * k).round(),
                (quad.dst[3] as f32 * k).round(),
            );
            let u0 = quad.src[0] as f32 * texel / atlas_width;
            let v0 = quad.src[1] as f32 * texel / atlas_height;
            let u1 = quad.src[2] as f32 * texel / atlas_width;
            let v1 = quad.src[3] as f32 * texel / atlas_height;
            let blend = match quad.blend {
                UiBlend::Picture if texture.image.scale > 1 => BLEND_HD_PICTURE,
                other => other as u32,
            };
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
        self.mapping = mapping;
        self.set_viewport(queue, width, height);
    }

    /// Единый вьюпорт интерфейса в uniform; пишется только при смене размера кадра.
    fn set_viewport(&mut self, queue: &wgpu::Queue, width: u32, height: u32) {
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
#[allow(clippy::too_many_arguments)]
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    smooth_sampler: &wgpu::Sampler,
    key: &str,
    image: &DecodedTexture,
    srgb_target: bool,
) -> (wgpu::Texture, wgpu::BindGroup) {
    let size = wgpu::Extent3d {
        width: image.width.max(1),
        height: image.height.max(1),
        depth_or_array_layers: 1,
    };
    // HD-текстура: полная mip-цепочка и трилинейная выборка; остальные — один уровень и «ближайший».
    let hd = image.scale > 1;
    let mips = if hd { image.generated_mips() } else { &[] };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(key),
        size,
        mip_level_count: 1 + mips.len() as u32,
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
    write_image(queue, &texture, image);
    for (index, mip) in mips.iter().enumerate() {
        write_level(
            queue,
            &texture,
            index as u32 + 1,
            (mip.width, mip.height),
            &mip.rgba,
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(key),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(if hd { smooth_sampler } else { sampler }),
            },
        ],
    });
    (texture, bind_group)
}

/// Заливает пиксели картинки в готовую текстуру такого же размера (уровень 0; mip-уровни HD-текстуры — только при создании, [`upload`]).
fn write_image(queue: &wgpu::Queue, texture: &wgpu::Texture, image: &DecodedTexture) {
    write_level(
        queue,
        texture,
        0,
        (image.width.max(1), image.height.max(1)),
        &image.rgba,
    );
}

/// Заливает один mip-уровень.
fn write_level(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    level: u32,
    (width, height): (u32, u32),
    rgba: &[u8],
) {
    if rgba.is_empty() {
        return;
    }
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: level,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}
