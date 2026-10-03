//! GPU-сторона спрайтов ореолов: один динамический вершинный буфер, один конвейер, один draw-вызов.
//!
//! Намеренно отделена от `gpu.rs`, а не свёрнута в его машинерию по материалам. Ореолы — единственная геометрия этого рендерера, которая **перестраивается каждый кадр**: их квады повёрнуты к камере, а размер и цвет следуют расстоянию до камеры и затуханию по окклюзии, — тогда как пакеты draw'ов `gpu.rs` — неизменные снимки, загружаемые один раз при создании. Динамический случай в собственном модуле оставляет этот инвариант нетронутым. Вся математика — в [`super::halo`], который о wgpu не знает; этот модуль лишь переносит её выход в буфер.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt;

use super::assets::DecodedTexture;
use super::halo::{quad_corners, HaloInstance, HaloVisibility, QUAD_UVS};
use crate::logic::world_trace::WorldTrace;

/// Вершин на ореол: два треугольника без индексов, ровно как строит оригинал.
const VERTICES_PER_HALO: usize = 6;

/// Одна вершина квада ореола. Позиция уже в мире.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct HaloVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Всё нужное, чтобы нарисовать ореолы одного уровня.
pub struct HaloPass {
    pipeline: wgpu::RenderPipeline,
    texture_bind_group: wgpu::BindGroup,
    vertex: wgpu::Buffer,
    /// Промежуточное хранилище на CPU, переиспользуемое между кадрами, чтобы кадр ничего не аллоцировал.
    vertices: Vec<HaloVertex>,
    instances: Vec<HaloInstance>,
    visibility: Vec<HaloVisibility>,
    /// Твёрдая геометрия уровня для проверки окклюзии камера->ореол.
    geometry: WorldTrace,
    /// Сколько вершин дал последний [`Self::update`]; полностью погасший уровень не рисует ничего.
    live_vertices: usize,
}

/// Настройки стороны GPU, с которыми строится [`HaloPass`], сгруппированные так, чтобы конструктор брал собственные данные уровня (экземпляры и окклюдеры) единственными свободными аргументами.
pub struct HaloPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
    /// Текстура спрайта, уже декодированная в RGBA8.
    pub texture: &'a DecodedTexture,
    /// Из собственного `blendfunc` материала; см. [`HaloPass::create`].
    pub blend: Option<wgpu::BlendState>,
}

impl HaloPass {
    /// Строит проход для ореолов уровня.
    ///
    /// `blend` берётся из собственного `blendfunc` материала `halo`, а не зашит как аддитивный: материал — поставочные данные, и если он когда-нибудь скажет иное, порт ему следует. Глубина тестируется, но не пишется: аддитивный спрайт с записью глубины пробил бы дыру во всём нарисованном после него.
    pub fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: HaloPassSetup<'_>,
        instances: Vec<HaloInstance>,
        geometry: WorldTrace,
    ) -> Self {
        let HaloPassSetup {
            camera_layout,
            color_format,
            depth_format,
            texture,
            blend,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("halo shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("halo.wgsl").into()),
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("halo texture layout"),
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
        });
        let (gpu_texture, view) = upload_sprite_texture(device, queue, texture);
        // `clampmap`, а не `map`: спрайт — радиальный градиент, и повтор завернул бы противоположный край в углы квада.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("halo sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let texture_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("halo texture"),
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
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("halo pipeline layout"),
            bind_group_layouts: &[camera_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let pipeline = create_halo_pipeline(
            device,
            &shader,
            &pipeline_layout,
            color_format,
            depth_format,
            blend,
        );
        let capacity = instances.len() * VERTICES_PER_HALO;
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("halo vertices"),
            contents: bytemuck::cast_slice(&vec![HaloVertex::default(); capacity.max(1)]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let visibility = vec![HaloVisibility::new(); instances.len()];
        Self {
            pipeline,
            texture_bind_group,
            vertex,
            vertices: Vec::with_capacity(capacity),
            instances,
            visibility,
            geometry,
            live_vertices: 0,
        }
    }

    /// Сколько ореолов расставил этот уровень.
    #[must_use]
    pub fn len(&self) -> usize {
        self.instances.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// Сколько ореолов вошло в последний [`Self::update`] — то есть не закрыто и не погасло полностью. Диагностика: по ней тест видит, что трасса окклюзии не погасила молча весь уровень.
    #[must_use]
    pub fn visible_count(&self) -> usize {
        self.live_vertices / VERTICES_PER_HALO
    }

    /// Треугольников в иерархии окклюзии, для сводки загрузки.
    #[must_use]
    pub fn occluder_triangles(&self) -> usize {
        self.geometry.triangle_count()
    }

    /// Перестраивает каждый квад ореола под текущую камеру и загружает их.
    ///
    /// Ореол трассируется против твёрдой геометрии уровня, только когда пора по его собственному ограничению частоты ([`HaloVisibility::wants_trace`], 5 Гц у оригинала), что и держит несколько сотен ореолов уровня на горсти трасс в кадр.
    pub fn update(
        &mut self,
        queue: &wgpu::Queue,
        camera_position: Vec3,
        camera_right: Vec3,
        camera_up: Vec3,
        now: f32,
    ) {
        self.vertices.clear();
        for (index, instance) in self.instances.iter().enumerate() {
            let visibility = &mut self.visibility[index];
            let _ = index;
            if visibility.wants_trace(now) {
                let reachable = !self
                    .geometry
                    .occluded(camera_position.into(), instance.position);
                visibility.observe(now, reachable);
            }
            let brightness = visibility.brightness(now);
            if brightness <= 0.0 {
                continue;
            }
            let offset = Vec3::from(instance.position) - camera_position;
            let sample = instance.response.evaluate(offset.length());
            let corners = quad_corners(
                instance.position,
                camera_right.into(),
                camera_up.into(),
                sample.size,
            );
            let tint = sample.color_factor * brightness;
            let color = [
                instance.color[0] * tint,
                instance.color[1] * tint,
                instance.color[2] * tint,
                1.0,
            ];
            for (corner, uv) in corners.into_iter().zip(QUAD_UVS) {
                self.vertices.push(HaloVertex {
                    position: corner,
                    uv,
                    color,
                });
            }
        }
        self.live_vertices = self.vertices.len();
        if self.live_vertices > 0 {
            queue.write_buffer(&self.vertex, 0, bytemuck::cast_slice(&self.vertices));
        }
    }

    /// Рисует то, что дал последний [`Self::update`]. Ничего не рисуется, когда все ореолы закрыты или уровень их не расставил.
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        if self.live_vertices == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, camera_bind_group, &[]);
        pass.set_bind_group(1, &self.texture_bind_group, &[]);
        let bytes = (self.live_vertices * std::mem::size_of::<HaloVertex>()) as wgpu::BufferAddress;
        pass.set_vertex_buffer(0, self.vertex.slice(..bytes));
        pass.draw(0..self.live_vertices as u32, 0..1);
    }
}

/// Текстура спрайта ореола и её вид.
fn upload_sprite_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &DecodedTexture,
) -> (wgpu::Texture, wgpu::TextureView) {
    let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("halo sprite"),
        size: wgpu::Extent3d {
            width: texture.width,
            height: texture.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        // Гамма-кодированные байты сырыми, как у любой другой текстуры этого рендерера.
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
    let view = gpu_texture.create_view(&wgpu::TextureViewDescriptor::default());
    (gpu_texture, view)
}

/// Конвейер ореолов: аддитивная смесь, глубина тестируется, но не пишется.
fn create_halo_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("halo pipeline"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<HaloVertex>() as wgpu::BufferAddress,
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
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            // У квада, повёрнутого к камере, нет осмысленной навивки для отсечения.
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
    })
}
