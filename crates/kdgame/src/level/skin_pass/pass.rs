//! Проход кожи `SkinPass`: создание, конвейер, обновление и рисование.

use super::*;

/// Everything needed to draw the level's whole population.
pub struct SkinPass {
    /// One [`wgpu::RenderPipeline`] per distinct [`BlendMode`] any kind's any piece resolved to --
    /// see the module doc's "Kind-level GPU resource sharing" section. Never empty when
    /// `instances` is not (every piece has a material, every material has a `BlendMode`).
    pub(super) pipelines: HashMap<BlendMode, wgpu::RenderPipeline>,
    /// Parallel to the `kinds` slice [`Self::create`] was given.
    pub(super) kinds: Vec<Kind>,
    /// Parallel to the `instances` slice [`Self::create`] was given.
    pub(super) instances: Vec<Instance>,
    /// Виды лежащих предметов, уже построенные на GPU, по ключу скина. Отдельный
    /// список (не `kinds`): индексы `kinds` — нумерация ТЕЛ, на неё опирается вся логика
    /// (`drawn_body` и пуши), и сдвигать её появлением предмета нельзя.
    pub(super) scatter_kinds: HashMap<String, (Arc<ScatteredItemKind>, Kind)>,
    /// Модели лежащих предметов текущего списка ([`Self::scatter_signature`]).
    pub(super) scatter_items: Vec<ScatterInstance>,
    /// Список позиций прошлого `set_scattered_items` — кадр с тем же списком
    /// (неподвижный дроп) буферов не перестаивает.
    pub(super) scatter_signature: Vec<ScatteredItemDraw>,
    /// Конвейер для постройки новых видов после `create` ([`SkinResources`]).
    pub(super) resources: SkinResources,
    /// `game.anispeed` — the live playback multiplier every clip time in this pass is scaled by
    /// ([`Instance::update`]'s `raw_time`), i.e. this port's field-shaped stand-in for the
    /// original's `[0x6F1EAC]` global.
    ///
    /// In `kdgame.exe` this is not a per-pass value at all: every `Person`/`Vehicle` ctor
    /// (`0x441FE4`, `0x4423B0`) re-reads `game.anispeed` into `dword_70C378` and copies it into
    /// `dword_6F1EAC`, which is what the sampler (`sub_455920`) and the clip-end computation
    /// (`sub_4566E0`, `endTime = startTime + clipLen/anispeed`) both read. Every body in a level
    /// therefore runs at ONE value, so one field on the pass reproduces it exactly.
    ///
    /// Starts at [`DEFAULT_ANISPEED`] (the registry default a fixture with no config gets) and is
    /// overwritten by [`Self::set_anispeed`] — `crate::level::gpu::GpuLevel::set_anispeed`, driven
    /// by `crate::level::scene::GameScene`'s own config read.
    pub(super) anispeed: f32,
}

impl SkinPass {
    /// Builds the pass for the level's whole population, with every body's `Lazy` pool empty
    /// (module doc: `crate::logic::idle::dispatch`'s `Stay -> Lazy` roll then always falls back to
    /// `Stay`, so a body built through this constructor just spins its one pool, unchanged from
    /// M4.6's shape). Kept at exactly this signature for this crate's shadow/mutation test
    /// fixtures, which call it directly; the real population path is
    /// [`Self::create_with_idle_pools`].
    pub fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: SkinPassSetup<'_>,
        kinds: Vec<SkinKindSetup<'_>>,
        instances: Vec<SkinInstanceSetup>,
    ) -> Self {
        let empty_lazy_pool: Arc<[Arc<Clip>]> = Arc::from(Vec::new());
        let instances = instances
            .into_iter()
            .map(|base| IdleInstanceSetup {
                base,
                lazy_pool: Arc::clone(&empty_lazy_pool),
                // c: `Self::create`'s own fixtures never walk (this crate's shadow/mutation
                // test fixtures, module doc) -- same empty-pool-shared-across-every-body shortcut
                // `lazy_pool` already took here.
                walk_pool: Arc::clone(&empty_lazy_pool),
                run_pool: Arc::clone(&empty_lazy_pool),
                turn_pool: Arc::clone(&empty_lazy_pool),
                shoot_pool: Arc::clone(&empty_lazy_pool),
                shoot_recoil_pool: Arc::clone(&empty_lazy_pool),
                hurt_pool: Arc::clone(&empty_lazy_pool),
                fall_pool: Arc::clone(&empty_lazy_pool),
                death_pool: Arc::clone(&empty_lazy_pool),
                held_kind: None,
            })
            .collect();
        Self::create_with_idle_pools(device, queue, setup, kinds, instances)
    }

    /// Builds the pass for the level's whole population (module doc's "Idle dispatch" section):
    /// each [`IdleInstanceSetup`] carries both idle pools a body needs.
    ///
    /// Depth is tested AND written: unlike halos/particles this is ordinary opaque geometry (see
    /// the module doc), so later opaque draws must be occluded by it and it must be occluded by
    /// them, in whichever order the level main pass submits them.
    pub fn create_with_idle_pools(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: SkinPassSetup<'_>,
        kinds: Vec<SkinKindSetup<'_>>,
        instances: Vec<IdleInstanceSetup>,
    ) -> Self {
        let SkinPassSetup {
            camera_layout,
            color_format,
            depth_format,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("skin shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../skin.wgsl").into()),
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("skin material layout"),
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
        // Repeat addressing, matching the level's own base-texture convention
        // (`base_texture.wgsl`'s sampler): a `.SKIN` piece samples its whole own texture, not a
        // shared atlas patch, so there is no cross-patch bleed risk that would call for clamping
        // (unlike the particle/halo sprite atlases, which clamp for exactly that reason). Built
        // ONCE per pass (module doc), not once per kind or per body.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("skin sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("skin pipeline layout"),
            bind_group_layouts: &[camera_layout, &material_layout],
            push_constant_ranges: &[],
        });

        let mut pipelines: HashMap<BlendMode, wgpu::RenderPipeline> = HashMap::new();
        let mut gpu_kinds = Vec::with_capacity(kinds.len());
        for kind in kinds {
            let mut pieces = Vec::with_capacity(kind.materials.len());
            for (piece, material) in kind.mesh.pieces().iter().zip(kind.materials.iter()) {
                pipelines.entry(material.blend).or_insert_with(|| {
                    build_pipeline(
                        device,
                        &shader,
                        &pipeline_layout,
                        color_format,
                        depth_format,
                        blend_state(pipeline_blend(material.blend)),
                    )
                });
                pieces.push(KindPiece::create(
                    device,
                    queue,
                    &material_layout,
                    &sampler,
                    piece.indices.clone(),
                    piece.uvs.len(),
                    material,
                ));
            }
            gpu_kinds.push(Kind {
                mesh: kind.mesh,
                pieces,
                rest: None,
            });
        }

        // Every kind somebody HOLDS gets its unposed, bone-local geometry built once, here, rather
        // than once per body (module doc's "Held item" section). A kind nobody holds keeps `None`
        // and pays nothing.
        for instance in &instances {
            if let Some(held) = instance.held_kind {
                if gpu_kinds[held].rest.is_none() {
                    gpu_kinds[held].rest = Some(rest_vertices(&gpu_kinds[held].mesh));
                }
            }
        }

        let gpu_instances = instances
            .into_iter()
            .map(|instance| {
                Instance::create(
                    device,
                    &gpu_kinds[instance.base.kind],
                    instance.held_kind.map(|held| (held, &gpu_kinds[held])),
                    instance,
                )
            })
            .collect();

        let resources = SkinResources {
            shader,
            pipeline_layout,
            material_layout,
            sampler,
            color_format,
            depth_format,
        };

        Self {
            pipelines,
            kinds: gpu_kinds,
            instances: gpu_instances,
            scatter_kinds: HashMap::new(),
            scatter_items: Vec::new(),
            scatter_signature: Vec::new(),
            resources,
            anispeed: DEFAULT_ANISPEED,
        }
    }

    /// Sets the live `game.anispeed` every clip time in this pass is scaled by
    /// ([`Self::anispeed`]'s own field doc for why one value covers the whole population).
    ///
    /// A non-finite or non-positive value is ignored rather than stored: `raw_time` would stop
    /// advancing (or run backwards) and every body would freeze mid-clip. The original has no such
    /// guard because its value comes from a slider clamped to `0.5..=5.0` (`sub_409D70`,
    /// `x*4.5 + 0.5`); this one exists only so a hand-edited `system.cfg` cannot stop the animation.
    pub fn set_anispeed(&mut self, anispeed: f32) {
        if anispeed.is_finite() && anispeed > 0.0 {
            self.anispeed = anispeed;
        }
    }

    /// Advances every body's clip-switch/cross-fade state to `clock_seconds`, re-deforms it, and
    /// uploads the result.
    pub fn update(&mut self, queue: &wgpu::Queue, clock_seconds: f32) {
        for instance in &mut self.instances {
            let kind = &self.kinds[instance.kind];
            let held_kind = instance.held.as_ref().map(|held| &self.kinds[held.kind]);
            instance.update(queue, kind, held_kind, clock_seconds, self.anispeed);
        }
    }

    /// Draws every body's every piece, one indexed draw call each.
    ///
    /// `hidden` is M8 (A): the body the camera is INSIDE, which the original refuses to draw.
    /// `sub_445B70` is one line — `camera mode == 2 && this mesh == dword_70E844` — and
    /// `dword_70E844` is set in exactly one place, `sub_4B7C10`, to the mesh whose bone the camera
    /// was just attached to. Its held prop goes with it: the prop hangs off the same hand, and half
    /// a body filling the screen is worse than none.
    ///
    /// `unseen` (п.32 аудита, туман войны): тела, которые сторона игрока ещё ни разу не видела
    /// на этой карте. У оригинала рендер каждого `RealEntity` стоит за флагом видимости
    /// (`sub_443EA0` гейтит слот 1 на `+584`/`+585`), и значок «замечен» держит только ВИДЕВШИХСЯ;
    /// порт прячет таких врагов ЦЕЛИКОМ — тело, предмет в руке (он висит на том же теле) и, снаружи
    /// этого прохода, тень. «Чёрных клеток» тумана НЕТ — только гейт сущностей, как у оригинала.
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
        hidden: Option<usize>,
    ) {
        self.draw_with_hidden(pass, camera_bind_group, hidden, &Default::default());
    }

    /// [`Self::draw`] с набором невидимых тел: та же обёртка «старая сигнатура остаётся, новая
    /// несёт фог» — единственный потребитель обеих это `GpuLevel::render`.
    pub fn draw_with_hidden<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
        hidden: Option<usize>,
        unseen: &std::collections::HashSet<usize>,
    ) {
        pass.set_bind_group(0, camera_bind_group, &[]);
        for (index, instance) in self.instances.iter().enumerate() {
            if hidden == Some(index) || unseen.contains(&index) {
                continue;
            }
            let kind = &self.kinds[instance.kind];
            self.draw_pieces(pass, kind, &instance.pieces);
            // Immediately after its holder (module doc's "Held item" section) -- same pipelines,
            // same depth state, so the ordering is only a matter of locality.
            if let Some(held) = instance.held.as_ref().filter(|held| held.visible) {
                self.draw_pieces(pass, &self.kinds[held.kind], &held.pieces);
            }
        }
        // Модели лежащих предметов — после всех тел, в том же проходе и с теми же
        // pipeline'ами (у оригинала скин ScatteredItem грузится тем же `sub_43BF40`, что и проп).
        // Обычная непрозрачная глубино-пишущая геометрия: соседний порядок с телами значения
        // не имеет, глубина всё разрулит.
        for scatter in &self.scatter_items {
            let Some((_, kind)) = self.scatter_kinds.get(&scatter.kind_key) else {
                continue;
            };
            self.draw_pieces(pass, kind, &scatter.pieces);
        }
    }

    /// One kind's pieces drawn against one set of already-uploaded per-body vertex buffers -- the
    /// body's own or its held prop's; nothing below this point can tell the two apart.
    pub(super) fn draw_pieces<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        kind: &'pass Kind,
        pieces: &'pass [InstancePiece],
    ) {
        for (kind_piece, instance_piece) in kind.pieces.iter().zip(pieces.iter()) {
            let Some(pipeline) = self.pipelines.get(&kind_piece.pipeline_key) else {
                // Every `BlendMode` a kind's piece carries was inserted into `pipelines` at
                // `create` time (the same loop that built `kind_piece` itself); unreachable in
                // practice, but this stays panic-free on data paths rather than `.expect`ing.
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, &kind_piece.bind_group, &[]);
            pass.set_vertex_buffer(0, instance_piece.vertex.slice(..));
            pass.set_index_buffer(kind_piece.index.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..kind_piece.index_count, 0, 0..1);
        }
    }
}

/// One empty, GPU-resident staging vertex buffer per piece of `mesh`, sized to that piece's vertex
/// count. Shared by a body's own deformed pieces and by its held prop's rigidly-placed ones -- both
/// upload the same [`SkinVertex`] layout every frame, only the transform differs.
pub(super) fn staging_pieces(
    device: &wgpu::Device,
    mesh: &SkinMesh,
    label: &str,
) -> Vec<InstancePiece> {
    mesh.pieces()
        .iter()
        .map(|piece| {
            let vertex_count = piece.uvs.len();
            let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(&vec![SkinVertex::default(); vertex_count.max(1)]),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            InstancePiece {
                vertex,
                vertices: Vec::with_capacity(vertex_count),
            }
        })
        .collect()
}

/// One kind's unposed, bone-local vertices, per piece -- [`Kind::rest`]'s content.
///
/// Position comes from [`SkinMesh::rest_positions`] (every bone taken as identity), uv straight
/// off the piece. Held props are the only consumer: their vertices are already authored in the
/// wielder's hand-bone space, so this plus one matrix is the whole placement (module doc).
pub(super) fn rest_vertices(mesh: &SkinMesh) -> Vec<Vec<SkinVertex>> {
    let mut deformed = DeformedMesh::for_mesh(mesh);
    mesh.rest_positions(&mut deformed);
    mesh.pieces()
        .iter()
        .enumerate()
        .map(|(index, piece)| {
            deformed
                .piece(index)
                .iter()
                .zip(&piece.uvs)
                .map(|(position, uv)| SkinVertex {
                    position: position.to_array(),
                    uv: *uv,
                })
                .collect()
        })
        .collect()
}

pub(super) fn build_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("skin pipeline"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<SkinVertex>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3,
                    1 => Float32x2,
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
            // scope: see the module doc's "cull_mode: None" section.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}
