//! YOLO «современные взрывы» (`port.yolo.modern_explosions`, {ОТСТ решение владельца}): событийные эффекты с аддитивными и «экранными» материалами рисуются не прямо в кадр, а в два буфера эффектов, и ложатся на кадр одной сборкой.
//!
//! * огонь, искры, вспышки ([`FxRoute::Fire`]) — сумма в `Rgba16Float` без обрезки по каналам; сборка сжимает яркость по максимальному каналу с сохранением оттенка (`fx_composite.wgsl`), центр огня остаётся оранжевым;
//! * дым ([`FxRoute::Smoke`], `blendfunc inv_dst_color one` = `SRCBLEND INVSRCCOLOR` из-за перепутанных движком имён) — у оригинала каждый спрайт прибавляет `src·(1 − src)` (до `0.25`), пять спрайтов взрыва и четыре взрыва очереди дают белое пятно; здесь облако копится суммой и прибавляется к кадру ОДИН раз с мягким потолком (`fx_composite.wgsl`): один спрайт даёт столько же, сколько у оригинала, стопка упирается в серо-розовую дымку, а не в белое;
//! * мягкие частицы — спрайт гаснет у пересечения с геометрией по глубине сцены (`particles_modern.wgsl`): у облака нет жёстких краёв о пол.
//!
//! В YOLO-проход идут только билборды и ленты (`Billboard`, `Segment`); плоские пятна, кольца и декали на земле мягкий край стёр бы — они остаются в обычном проходе, как и материалы с альфа-смешиванием. Выключенная галка не строит ничего из этого модуля.

use super::*;
use crate::level::gpu::shared;
use crate::level::particle_pass::{FxRoute, ModernParticleSetup};
use crate::level::particles::SpriteOrientation;

/// Толщина мягкого края, метры: на этом расстоянии от геометрии спрайт гаснет до нуля.
const SOFT_EDGE_METRES: f32 = 0.6;

/// Uniform мягкого края (`SoftUniform` в `particles_modern.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SoftUniform {
    planes: [f32; 4],
}

/// Буферы, зависящие от размера кадра и от текущей глубины уровня.
struct FxTargets {
    size: (u32, u32),
    depth_generation: u64,
    fire: wgpu::TextureView,
    smoke: wgpu::TextureView,
    soft_bind_group: wgpu::BindGroup,
    composite_bind_group: wgpu::BindGroup,
}

/// Проход и сборка YOLO-взрывов уровня; строится лениво при первом кадре с включённой галкой.
pub(super) struct ModernFx {
    pass: ParticlePass,
    /// Имя событийного материала → группа [`Self::pass`].
    index: BTreeMap<String, usize>,
    soft_layout: Arc<wgpu::BindGroupLayout>,
    soft_uniform: wgpu::Buffer,
    composite_layout: Arc<wgpu::BindGroupLayout>,
    fire_pipeline: Arc<wgpu::RenderPipeline>,
    smoke_pipeline: Arc<wgpu::RenderPipeline>,
    targets: Option<FxTargets>,
}

/// Идёт ли спрайт в YOLO-проход: мягкий край годится только тому, что стоит в воздухе.
fn floats(sprite: &ParticleSprite) -> bool {
    matches!(
        sprite.orientation,
        SpriteOrientation::Billboard | SpriteOrientation::Segment { .. }
    )
}

impl ModernFx {
    pub(super) fn create(
        frame: &GpuFrame<'_>,
        prepared: &PreparedLevel,
        camera_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let device = frame.device;
        let routed: Vec<(ParticleMaterialSetup<'_>, FxRoute)> = prepared
            .event_particle_materials
            .iter()
            .filter_map(|material| {
                let blend = blend_state(pipeline_blend(material.blend));
                FxRoute::of(blend).map(|route| {
                    (
                        ParticleMaterialSetup {
                            name: &material.name,
                            texture: &material.texture,
                            blend,
                            alpha_test: material.alpha_test,
                            stage: &material.stage,
                        },
                        route,
                    )
                })
            })
            .collect();
        let index = routed
            .iter()
            .enumerate()
            .map(|(group, (material, _))| (material.name.to_owned(), group))
            .collect();
        let soft_layout = shared(device, "modern_fx:layout:soft", || {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("modern fx soft layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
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
        });
        let pass = ParticlePass::create_modern(
            device,
            frame.queue,
            ModernParticleSetup {
                camera_layout,
                soft_layout: &soft_layout,
                depth_format: wgpu::TextureFormat::Depth32Float,
                materials: &routed,
                dynamic_reserve: EVENT_SPRITE_RESERVE,
            },
        );
        let soft_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("modern fx soft uniform"),
            size: std::mem::size_of::<SoftUniform>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let buffer_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let composite_layout = shared(device, "modern_fx:layout:composite", || {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("modern fx composite layout"),
                entries: &[buffer_entry(0), buffer_entry(1)],
            })
        });
        let shader = shared(device, "modern_fx:shader", || {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("modern fx composite"),
                source: wgpu::ShaderSource::Wgsl(include_str!("../fx_composite.wgsl").into()),
            })
        });
        let layout = shared(device, "modern_fx:pipeline_layout", || {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("modern fx composite pipeline layout"),
                bind_group_layouts: &[Some(&composite_layout)],
                immediate_size: 0,
            })
        });
        let composite = |entry: &str, src: wgpu::BlendFactor| {
            let component = wgpu::BlendComponent {
                src_factor: src,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
            shared(
                device,
                &format!("modern_fx:pipeline:{entry}:{src:?}"),
                || {
                    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                        label: Some(entry),
                        layout: Some(&layout),
                        vertex: wgpu::VertexState {
                            module: &shader,
                            entry_point: Some("vs_main"),
                            buffers: &[],
                            compilation_options: wgpu::PipelineCompilationOptions::default(),
                        },
                        fragment: Some(wgpu::FragmentState {
                            module: &shader,
                            entry_point: Some(entry),
                            targets: &[Some(wgpu::ColorTargetState {
                                format: LEVEL_COLOR_FORMAT,
                                blend: Some(wgpu::BlendState {
                                    color: component,
                                    alpha: wgpu::BlendComponent {
                                        src_factor: wgpu::BlendFactor::Zero,
                                        dst_factor: wgpu::BlendFactor::One,
                                        operation: wgpu::BlendOperation::Add,
                                    },
                                }),
                                write_mask: wgpu::ColorWrites::ALL,
                            })],
                            compilation_options: wgpu::PipelineCompilationOptions::default(),
                        }),
                        primitive: wgpu::PrimitiveState::default(),
                        depth_stencil: None,
                        multisample: wgpu::MultisampleState::default(),
                        multiview_mask: None,
                        cache: pipeline_cache(device).as_deref(),
                    })
                },
            )
        };
        // Оба — сумма к кадру: огонь после сжатия яркости, дым — после мягкого потолка.
        let fire_pipeline = composite("fs_fire", wgpu::BlendFactor::One);
        let smoke_pipeline = composite("fs_smoke", wgpu::BlendFactor::One);
        Self {
            pass,
            index,
            soft_layout,
            soft_uniform,
            composite_layout,
            fire_pipeline,
            smoke_pipeline,
            targets: None,
        }
    }

    /// Делит спрайты кадра: стоящие в воздухе спрайты материалов с маршрутом идут сюда, остальное возвращается обычному проходу.
    pub(super) fn take_sprites(
        &mut self,
        groups: Vec<(String, Vec<ParticleSprite>)>,
    ) -> Vec<(String, Vec<ParticleSprite>)> {
        let mut classic = Vec::new();
        let mut modern = Vec::new();
        for (material, sprites) in groups {
            let Some(&group) = self.index.get(&material) else {
                classic.push((material, sprites));
                continue;
            };
            let (floating, flat): (Vec<_>, Vec<_>) = sprites.into_iter().partition(floats);
            if !floating.is_empty() {
                modern.push((group, floating));
            }
            if !flat.is_empty() {
                classic.push((material, flat));
            }
        }
        self.pass.set_event_sprites(modern);
        classic
    }

    /// Гасит YOLO-спрайты (галка снята): проход ничего не нарисует.
    pub(super) fn clear(&mut self) {
        self.pass.set_event_sprites(Vec::new());
    }

    pub(super) fn update(
        &mut self,
        queue: &wgpu::Queue,
        screen: crate::level::particle_pass::ScreenProjection,
        right: [f32; 3],
        up: [f32; 3],
        now: f32,
    ) {
        self.pass.set_screen(screen);
        self.pass.update(queue, right, up, now);
    }

    fn ensure_targets(
        &mut self,
        frame: &GpuFrame<'_>,
        depth: &wgpu::TextureView,
        size: (u32, u32),
        generation: u64,
    ) {
        if self
            .targets
            .as_ref()
            .is_some_and(|targets| targets.size == size && targets.depth_generation == generation)
        {
            return;
        }
        let device = frame.device;
        let buffer = |label, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let fire = buffer("modern fx fire", FxRoute::Fire.format());
        let smoke = buffer("modern fx smoke", FxRoute::Smoke.format());
        let soft_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("modern fx soft"),
            layout: &self.soft_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.soft_uniform.as_entire_binding(),
                },
            ],
        });
        let composite_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("modern fx composite"),
            layout: &self.composite_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&fire),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&smoke),
                },
            ],
        });
        self.targets = Some(FxTargets {
            size,
            depth_generation: generation,
            fire,
            smoke,
            soft_bind_group,
            composite_bind_group,
        });
    }

    /// Рисует буферы эффектов и собирает их на `color` (кадр уровня). Кадр без YOLO-спрайтов ничего не кодирует.
    pub(super) fn encode(
        &mut self,
        frame: &mut GpuFrame<'_>,
        camera: &Camera,
        camera_bind_group: &wgpu::BindGroup,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        (size, depth_generation): ((u32, u32), u64),
    ) {
        let fire = self.pass.has_route(FxRoute::Fire);
        let smoke = self.pass.has_route(FxRoute::Smoke);
        if !fire && !smoke {
            return;
        }
        self.ensure_targets(frame, depth, size, depth_generation);
        frame.queue.write_buffer(
            &self.soft_uniform,
            0,
            bytemuck::bytes_of(&SoftUniform {
                planes: [
                    camera.near_plane(),
                    camera.far_plane(),
                    SOFT_EDGE_METRES,
                    0.0,
                ],
            }),
        );
        let Some(targets) = self.targets.as_ref() else {
            return;
        };
        for (route, view, label) in [
            (FxRoute::Fire, &targets.fire, "modern fx fire pass"),
            (FxRoute::Smoke, &targets.smoke, "modern fx smoke pass"),
        ] {
            let mut pass = frame
                .encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    // Глубина сцены только на чтение: тест глубины как у обычного прохода, и та же текстура семплируется для мягкого края.
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth,
                        depth_ops: None,
                        stencil_ops: None,
                    }),
                    occlusion_query_set: None,
                    multiview_mask: None,
                    timestamp_writes: None,
                });
            self.pass.draw_route(
                &mut pass,
                camera_bind_group,
                &targets.soft_bind_group,
                route,
            );
        }
        let mut pass = frame
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("modern fx composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                multiview_mask: None,
                timestamp_writes: None,
            });
        pass.set_bind_group(0, &targets.composite_bind_group, &[]);
        if fire {
            pass.set_pipeline(&self.fire_pipeline);
            pass.draw(0..3, 0..1);
        }
        if smoke {
            pass.set_pipeline(&self.smoke_pipeline);
            pass.draw(0..3, 0..1);
        }
    }
}
