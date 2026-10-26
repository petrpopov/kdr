//! Проход кожи `SkinPass`: создание, конвейер, обновление и рисование.

use super::*;
use crate::level::gpu::shared;
use glam::Vec4;

/// Всё нужное, чтобы нарисовать всё население уровня.
pub struct SkinPass {
    /// Общий вершинный буфер всех тел, их предметов в руках и лежащих предметов ([`VertexArena`]): за кадр одна заливка вместо `write_buffer` на кусок.
    pub(super) arena: VertexArena,
    /// Один [`wgpu::RenderPipeline`] на каждый различный [`BlendMode`], к которому свёлся любой кусок любого вида (раздел дока модуля об общих на вид ресурсах). Не пуст, когда не пуст `instances`: у каждого куска есть материал, у каждого материала — `BlendMode`.
    pub(super) pipelines: HashMap<BlendMode, Arc<wgpu::RenderPipeline>>,
    /// То же для тел со скиннингом на видеокарте ([`gpu_skin`]); пусто, если проход собран без неё.
    pub(super) gpu_pipelines: HashMap<BlendMode, Arc<wgpu::RenderPipeline>>,
    /// Рисуются ли тела скиннингом на видеокарте сейчас ([`Self::set_gpu_skinning`]).
    pub(super) skinning_on_gpu: bool,
    /// Общий буфер матриц кадра; `None`, если проход собран без ресурсов видеокарты.
    pub(super) frame: Option<FrameBuffer>,
    /// Параллельно срезу `kinds`, переданному в [`Self::create`].
    pub(super) kinds: Vec<Kind>,
    /// Параллельно срезу `instances`, переданному в [`Self::create`].
    pub(super) instances: Vec<Instance>,
    /// Виды лежащих предметов, уже построенные на GPU, по ключу скина. Отдельный список, а не `kinds`: индексы `kinds` — нумерация ТЕЛ, на неё опирается вся логика (`drawn_body` и пуши), и сдвигать её появлением предмета нельзя.
    pub(super) scatter_kinds: HashMap<String, (Arc<ScatteredItemKind>, Kind)>,
    /// Модели лежащих предметов текущего списка ([`Self::scatter_signature`]).
    pub(super) scatter_items: Vec<ScatterInstance>,
    /// Список позиций прошлого `set_scattered_items`: кадр с тем же списком (неподвижный дроп) буферов не перестраивает.
    pub(super) scatter_signature: Vec<ScatteredItemDraw>,
    /// Конвейер для постройки новых видов после `create` ([`SkinResources`]).
    pub(super) resources: SkinResources,
    /// `game.anispeed` — живой множитель воспроизведения, на который масштабируется время каждого клипа в этом проходе ([`Instance::update`], `raw_time`); полевая замена глобала `[0x6F1EAC]` оригинала.
    ///
    /// В `kdgame.exe` это вообще не значение прохода: каждый ctor `Person`/`Vehicle` (`0x441FE4`, `0x4423B0`) перечитывает `game.anispeed` в `dword_70C378` и копирует в `dword_6F1EAC`, который читают и сэмплер (`sub_455920`), и расчёт конца клипа (`sub_4566E0`, `endTime = startTime + clipLen/anispeed`). Все тела уровня идут на ОДНОМ значении, поэтому одно поле прохода воспроизводит это точно.
    ///
    /// Стартует с [`DEFAULT_ANISPEED`] (умолчание реестра для фикстуры без конфига) и перезаписывается [`Self::set_anispeed`] — `crate::level::gpu::GpuLevel::set_anispeed`, по собственному чтению конфига `crate::level::scene::GameScene`.
    pub(super) anispeed: f32,
    /// Тела, которым дроссель `Person::update` (`0.333` с) не действует: нарисованные И в кадре камеры (`+0x249 && +0x248`, `sub_44AF50` `0x44B035..0x44B040`: `je`/`jne` минуют сравнение времени). Ставится каждый кадр ([`Self::set_unthrottled`]), по номерам рисуемых тел.
    pub(super) unthrottled: std::collections::HashSet<usize>,
    /// Что кадр рисует ([`Self::set_view`]): по этому `update` решает, каким телам считать вершины. До первого `set_view` рисуются все.
    pub(super) view: ViewState,
}

/// Кого рисует кадр: спрятанное тело камеры «из глаз», тела под туманом войны и пирамида вида камеры ([`SkinPass::set_view`]).
#[derive(Default)]
pub(super) struct ViewState {
    hidden: Option<usize>,
    unseen: std::collections::HashSet<usize>,
    /// Плоскости пирамиды вида `(нормаль, смещение)`, нормаль единичная, внутри — `dot(n, p) + d >= 0`; `None` — отсечения по кадру нет.
    planes: Option<Vec<Vec4>>,
}

impl ViewState {
    /// Пирамида из матрицы вид-проекция в `wgpu`-конвенции глубины `0 <= z <= w` (те же неравенства клип-пространства, что у `GameScene::point_in_camera_view`).
    fn frustum(view_projection: Mat4) -> Vec<Vec4> {
        let (x, y, z, w) = (
            view_projection.row(0),
            view_projection.row(1),
            view_projection.row(2),
            view_projection.row(3),
        );
        [w + x, w - x, w + y, w - y, z, w - z]
            .into_iter()
            .filter_map(|plane| {
                let length = plane.truncate().length();
                (length > 0.0 && length.is_finite()).then(|| plane / length)
            })
            .collect()
    }

    /// Рисуется ли тело `index` с центром `center` и радиусом охвата `radius`. Консервативно: сомнительное считается рисуемым.
    fn draws(&self, index: usize, center: Vec3, radius: f32) -> bool {
        if self.hidden == Some(index) || self.unseen.contains(&index) {
            return false;
        }
        let Some(planes) = self.planes.as_ref() else {
            return true;
        };
        planes
            .iter()
            .all(|plane| plane.truncate().dot(center) + plane.w >= -radius)
    }
}

impl SkinPass {
    /// Строит проход для всего населения уровня с ПУСТЫМ пулом `Lazy` у каждого тела (док модуля: бросок `Stay -> Lazy` из `crate::logic::idle::dispatch` тогда всегда падает в `Stay`, и тело, построенное этим конструктором, крутит свой единственный пул). Сигнатура сохранена для фикстур теней и мутаций крейта, которые зовут его напрямую; настоящий путь населения — [`Self::create_with_idle_pools`].
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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
                // Фикстуры `Self::create` (теневые и мутационные тесты крейта, док модуля) никогда не ходят — тот же общий на все тела пустой пул, что уже взял `lazy_pool`.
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

    /// Строит проход для всего населения уровня (раздел дока модуля о диспетчере простоя): каждый [`IdleInstanceSetup`] несёт оба пула простоя, нужных телу.
    ///
    /// Глубина и тестируется, И пишется: в отличие от ореолов/частиц, это обычная непрозрачная геометрия (док модуля), так что поздние непрозрачные draw'ы обязаны перекрываться ею, а она ими — в каком бы порядке основной проход уровня их ни отправлял.
    pub fn create_with_idle_pools(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: SkinPassSetup<'_>,
        kinds: Vec<SkinKindSetup<'_>>,
        instances: Vec<IdleInstanceSetup>,
    ) -> Self {
        Self::create_with_idle_pools_reusing(device, queue, setup, kinds, instances, None)
    }

    /// [`Self::create_with_idle_pools`], которому отдан прежний проход того же уровня: шейдер, раскладки, сэмплер, конвейеры, виды лежащих предметов и каждый вид тела, который не изменился ([`Kind::matches`]), переходят в новый проход без повторной заливки текстур. Тела строятся заново из `instances`, как при первой сборке.
    ///
    /// `previous` обязан быть собран на том же устройстве с тем же `setup.camera_layout` (так его зовёт пересборка уровня, `crate::level::gpu::GpuLevel::rebuild`), а адреса текстур его видов — принадлежать снимку уровня, который ещё жив.
    pub fn create_with_idle_pools_reusing(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: SkinPassSetup<'_>,
        kinds: Vec<SkinKindSetup<'_>>,
        instances: Vec<IdleInstanceSetup>,
        previous: Option<Self>,
    ) -> Self {
        let SkinPassSetup {
            camera_layout,
            color_format,
            depth_format,
        } = setup;
        if let Some(previous) = previous.filter(|previous| {
            previous.resources.color_format == color_format
                && previous.resources.depth_format == depth_format
                && previous.resources.gpu.is_some() == gpu_skinning_requested()
        }) {
            return Self::assemble(device, queue, kinds, instances, previous);
        }
        let shader = shared(device, "skin:shader", || {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("skin shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("../skin.wgsl").into()),
            })
        });
        let material_layout = shared(device, "skin:layout:material", || {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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
            })
        });
        // Адресация repeat, как у конвенции базовой текстуры уровня (сэмплер `base_texture.wgsl`): кусок `.SKIN` сэмплирует всю свою текстуру, а не заплатку общего атласа, так что риска перетекания между заплатками, требующего clamp, нет (в отличие от атласов спрайтов частиц/ореолов, которые clamp'ятся именно из-за этого). Строится ОДИН раз на проход (док модуля), а не на вид или тело.
        let sampler = shared(device, "skin:sampler", || {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("skin sampler"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                address_mode_w: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                ..Default::default()
            })
        });
        let pipeline_layout = shared(device, "skin:pipeline_layout", || {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("skin pipeline layout"),
                bind_group_layouts: &[Some(camera_layout), Some(&material_layout)],
                immediate_size: 0,
            })
        });

        let gpu = gpu_skinning_requested().then(|| {
            let gpu_shader = shared(device, "skin:gpu_shader", || {
                device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("skin gpu shader"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("../skin_gpu.wgsl").into()),
                })
            });
            let frame_layout = shared(device, "skin:layout:frame", || {
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("skin frame layout"),
                    entries: &[wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    }],
                })
            });
            let gpu_pipeline_layout = shared(device, "skin:gpu_pipeline_layout", || {
                device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("skin gpu pipeline layout"),
                    bind_group_layouts: &[
                        Some(camera_layout),
                        Some(&material_layout),
                        Some(&frame_layout),
                    ],
                    immediate_size: 0,
                })
            });
            GpuSkinResources {
                shader: gpu_shader,
                frame_layout,
                pipeline_layout: gpu_pipeline_layout,
            }
        });
        let frame = gpu
            .as_ref()
            .map(|gpu| FrameBuffer::new(device, &gpu.frame_layout));
        let skinning_on_gpu = gpu.is_some();
        let resources = SkinResources {
            gpu,
            shader,
            pipeline_layout,
            material_layout,
            sampler,
            color_format,
            depth_format,
        };
        let empty = Self {
            arena: VertexArena::new(device),
            pipelines: HashMap::new(),
            gpu_pipelines: HashMap::new(),
            skinning_on_gpu,
            frame,
            kinds: Vec::new(),
            instances: Vec::new(),
            scatter_kinds: HashMap::new(),
            scatter_items: Vec::new(),
            scatter_signature: Vec::new(),
            resources,
            anispeed: DEFAULT_ANISPEED,
            unthrottled: std::collections::HashSet::new(),
            view: ViewState::default(),
        };
        Self::assemble(device, queue, kinds, instances, empty)
    }

    /// Виды и тела поверх ресурсов `base`: его конвейеры и виды, совпавшие с `kinds` по номеру ([`Kind::matches`]), берутся как есть, недостающее строится. Тела, лежащие предметы, `anispeed` и дроссель — как у нового прохода.
    fn assemble(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        kinds: Vec<SkinKindSetup<'_>>,
        instances: Vec<IdleInstanceSetup>,
        base: Self,
    ) -> Self {
        let Self {
            mut arena,
            mut pipelines,
            mut gpu_pipelines,
            kinds: previous_kinds,
            instances: previous_instances,
            scatter_kinds,
            scatter_items: previous_scatter,
            resources,
            ..
        } = base;
        // Диапазоны прежних тел и лежащих предметов освобождаются ДО выдачи новых: пересборка берёт те же места, а не растит буфер.
        drop(previous_instances);
        drop(previous_scatter);
        let mut previous_kinds: Vec<Option<Kind>> = previous_kinds.into_iter().map(Some).collect();
        let mut gpu_kinds = Vec::with_capacity(kinds.len());
        for (kind_index, kind) in kinds.into_iter().enumerate() {
            if let Some(slot) = previous_kinds.get_mut(kind_index) {
                if slot
                    .as_ref()
                    .is_some_and(|previous| previous.matches(&kind))
                {
                    gpu_kinds.push(slot.take().expect("проверено выше"));
                    continue;
                }
            }
            let mut pieces = Vec::with_capacity(kind.materials.len());
            for (piece_index, (piece, material)) in kind
                .mesh
                .pieces()
                .iter()
                .zip(kind.materials.iter())
                .enumerate()
            {
                pipelines.entry(material.blend).or_insert_with(|| {
                    build_pipeline(
                        device,
                        &resources.shader,
                        &resources.pipeline_layout,
                        resources.color_format,
                        resources.depth_format,
                        blend_state(pipeline_blend(material.blend)),
                    )
                });
                if let Some(gpu) = resources.gpu.as_ref() {
                    gpu_pipelines.entry(material.blend).or_insert_with(|| {
                        build_gpu_pipeline(
                            device,
                            gpu,
                            resources.color_format,
                            resources.depth_format,
                            blend_state(pipeline_blend(material.blend)),
                        )
                    });
                }
                let mut kind_piece = KindPiece::create(
                    device,
                    queue,
                    &resources.material_layout,
                    &resources.sampler,
                    piece.indices.clone(),
                    piece.uvs.len(),
                    material,
                );
                if resources.gpu.is_some() {
                    kind_piece.attach_skin_vertices(device, &kind.mesh, piece_index);
                }
                pieces.push(kind_piece);
            }
            let reach = mesh_reach(&kind.mesh);
            gpu_kinds.push(Kind {
                mesh: kind.mesh,
                reach,
                pieces,
                rest: None,
            });
        }

        // Каждый вид, который кто-то ДЕРЖИТ, получает свою бес-позную геометрию в пространстве кости один раз здесь, а не на каждое тело (раздел дока модуля «Предмет в руке»). Вид, который никто не держит, остаётся `None` и ничего не стоит.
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
                    &mut arena,
                    &gpu_kinds[instance.base.kind],
                    instance.held_kind.map(|held| (held, &gpu_kinds[held])),
                    instance,
                )
            })
            .collect();

        let frame = resources
            .gpu
            .as_ref()
            .map(|gpu| FrameBuffer::new(device, &gpu.frame_layout));
        let skinning_on_gpu = resources.gpu.is_some();
        let mut pass = Self {
            arena,
            pipelines,
            gpu_pipelines,
            skinning_on_gpu,
            frame,
            kinds: gpu_kinds,
            instances: gpu_instances,
            scatter_kinds,
            scatter_items: Vec::new(),
            scatter_signature: Vec::new(),
            resources,
            anispeed: DEFAULT_ANISPEED,
            unthrottled: std::collections::HashSet::new(),
            view: ViewState::default(),
        };
        pass.reserve_frame(device);
        pass
    }

    /// Задаёт живой `game.anispeed`, на который масштабируется время каждого клипа в проходе (`Self::anispeed`: почему одно значение покрывает всё население).
    ///
    /// Нечисловое или неположительное значение игнорируется, а не сохраняется: `raw_time` перестал бы идти (или пошёл назад), и каждое тело замерло бы посреди клипа. У оригинала такой охраны нет, потому что значение идёт от ползунка, зажатого в `0.5..=5.0` (`sub_409D70`, `x*4.5 + 0.5`); здесь она нужна лишь затем, чтобы вручную правленый `system.cfg` не остановил анимацию.
    pub fn set_anispeed(&mut self, anispeed: f32) {
        if anispeed.is_finite() && anispeed > 0.0 {
            self.anispeed = anispeed;
        }
    }

    /// Какие тела дроссель `Person::update` не держит ([`Self::unthrottled`]): нарисованные и в кадре. Остальные проверяют конец клипа раз в `0.333` с (идущие по маршруту — каждый кадр).
    pub fn set_unthrottled(&mut self, drawn: &[usize]) {
        self.unthrottled = drawn.iter().copied().collect();
    }

    /// Номера тел, перешедших `Stay -> Lazy` с прошлого вызова (один раз на переход): сцена играет им строку `lazy` ({ПСК sub_448B40} бит `1`).
    pub fn take_lazy_entries(&mut self) -> Vec<usize> {
        self.instances
            .iter_mut()
            .enumerate()
            .filter_map(|(index, instance)| {
                std::mem::take(&mut instance.entered_lazy).then_some(index)
            })
            .collect()
    }

    /// Кого рисует этот кадр: спрятанное тело камеры «из глаз» (`hidden`), тела под туманом войны (`unseen`, [`Self::draw_with_hidden`]) и пирамида вида `view_projection` (`None` — отсечения по кадру нет). Телам, которых кадр не рисует, [`Self::update`] не деформирует вершины и не заливает их: тени, выбор курсором и пули получают те же вершины по требованию ([`Self::character_world_triangles`]). Ставится каждый кадр до `update`.
    pub fn set_view(
        &mut self,
        hidden: Option<usize>,
        unseen: &std::collections::HashSet<usize>,
        view_projection: Option<Mat4>,
    ) {
        self.view.hidden = hidden;
        self.view.unseen.clone_from(unseen);
        self.view.planes = view_projection.map(ViewState::frustum);
    }

    /// Продвигает состояние смены клипа/перекрёстного затухания каждого тела до `clock_seconds`, заново деформирует его и загружает результат.
    ///
    /// Два прохода. Первый ведёт каждое тело само по себе (клипы, свой rng, поза, вершины рисуемых тел): состояния тел не пересекаются, а общие виды читаются без записи, поэтому он идёт параллельно, и порядок потоков не виден в результате. Второй, по порядку тел, заливает вершины в общий буфер. Тело, которого кадр не рисует ([`Self::set_view`]), состояние продвигает так же, но вершин не считает.
    pub fn update(&mut self, queue: &wgpu::Queue, clock_seconds: f32) {
        let started = update_timing::enabled().then(std::time::Instant::now);
        self.update_bodies(queue, clock_seconds);
        if let Some(started) = started {
            update_timing::record(
                started.elapsed(),
                self.skinning_on_gpu,
                self.instances.len(),
            );
        }
    }

    fn update_bodies(&mut self, queue: &wgpu::Queue, clock_seconds: f32) {
        use rayon::prelude::*;
        let kinds = &self.kinds;
        let view = &self.view;
        let unthrottled = &self.unthrottled;
        let anispeed = self.anispeed;
        let gpu_skinning = self.skinning_on_gpu;
        let step = |(index, instance): (usize, &mut Instance)| {
            let kind = &kinds[instance.kind];
            let held_kind = instance.held.as_ref().map(|held| &kinds[held.kind]);
            let visible = view.draws(
                index,
                instance.position,
                instance.world_radius(kind, held_kind),
            );
            instance.advance(
                kind,
                held_kind,
                clock_seconds,
                anispeed,
                unthrottled.contains(&index),
                visible,
                gpu_skinning,
            );
        };
        match body_pool() {
            Some(pool) if self.instances.len() >= PARALLEL_MIN_BODIES => {
                // Свой малый пул, а не общий: общий раскидывает работу в десятки микросекунд на все ядра, и раздача с ожиданием стоила больше самой работы (процессор окна: 54% против 17% на карте to_mars01).
                pool.install(|| {
                    self.instances
                        .par_iter_mut()
                        .enumerate()
                        .with_min_len(PARALLEL_CHUNK)
                        .for_each(step);
                });
            }
            _ => self.instances.iter_mut().enumerate().for_each(step),
        }
        if gpu_skinning {
            // Видеокарта: в общий буфер уходят матрицы рисуемых тел, вершины на процессоре не нужны.
            if let Some(frame) = self.frame.as_mut() {
                frame.data.clear();
                for instance in &mut self.instances {
                    instance.append_gpu_rows(&mut frame.data, &self.kinds);
                }
                frame.flush(queue);
            }
            return;
        }
        for instance in &self.instances {
            instance.upload(&mut self.arena);
        }
        // Одна заливка вершин всего населения за кадр.
        self.arena.flush(queue);
    }

    /// Рисует каждый кусок каждого тела одним индексированным draw-вызовом.
    ///
    /// `hidden` — тело, ИЗНУТРИ которого смотрит камера, и оригинал отказывается его рисовать. `sub_445B70` — одна строка: `camera mode == 2 && this mesh == dword_70E844`, а `dword_70E844` ставится ровно в одном месте, `sub_4B7C10`, в сетку, к чьей кости только что прикрепили камеру. Предмет в его руке уходит вместе с ним: он висит на той же руке, а половина тела, заполняющая экран, хуже его отсутствия.
    ///
    /// `unseen` (туман войны): тела, которых сторона игрока на этой карте ещё ни разу не видела. У оригинала рендер каждого `RealEntity` стоит за флагом видимости (`sub_443EA0` гейтит слот 1 на `+584`/`+585`), а значок «замечен» держит только ВИДЕВШИХСЯ; порт прячет таких врагов ЦЕЛИКОМ — тело, предмет в руке (он висит на том же теле) и, снаружи этого прохода, тень. «Чёрных клеток» тумана НЕТ — только гейт сущностей, как у оригинала.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
        hidden: Option<usize>,
    ) {
        self.draw_with_hidden(pass, camera_bind_group, hidden, &Default::default());
    }

    /// [`Self::draw`] с набором невидимых тел: та же обёртка «старая сигнатура остаётся, новая несёт туман» — единственный потребитель обеих `GpuLevel::render`.
    pub fn draw_with_hidden<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
        hidden: Option<usize>,
        unseen: &std::collections::HashSet<usize>,
    ) {
        if self.skinning_on_gpu && self.frame.is_some() {
            self.draw_skinned(pass, camera_bind_group, hidden, unseen);
            return;
        }
        pass.set_bind_group(0, camera_bind_group, &[]);
        for (index, instance) in self.instances.iter().enumerate() {
            if hidden == Some(index) || unseen.contains(&index) {
                continue;
            }
            let kind = &self.kinds[instance.kind];
            self.draw_pieces(pass, kind, &instance.pieces);
            // Сразу за держащим телом (раздел дока модуля «Предмет в руке») — те же конвейеры, то же состояние глубины, так что порядок — лишь вопрос локальности.
            if let Some(held) = instance.held.as_ref().filter(|held| held.visible) {
                self.draw_pieces(pass, &self.kinds[held.kind], &held.pieces);
            }
        }
        self.draw_scattered(pass);
    }

    /// Модели лежащих предметов — после всех тел, в том же проходе и теми же конвейерами (у оригинала скин ScatteredItem грузится тем же `sub_43BF40`, что и проп). Обычная непрозрачная геометрия с записью глубины: порядок относительно тел значения не имеет, глубина всё разрулит.
    pub(super) fn draw_scattered<'pass>(&'pass self, pass: &mut wgpu::RenderPass<'pass>) {
        for scatter in &self.scatter_items {
            let Some((_, kind)) = self.scatter_kinds.get(&scatter.kind_key) else {
                continue;
            };
            self.draw_pieces(pass, kind, &scatter.pieces);
        }
    }

    /// Куски одного вида, нарисованные по одному набору уже загруженных по-телесных вершинных буферов — самого тела или его предмета в руке; ниже этой точки их не отличить.
    pub(super) fn draw_pieces<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        kind: &'pass Kind,
        pieces: &'pass [InstancePiece],
    ) {
        for (kind_piece, instance_piece) in kind.pieces.iter().zip(pieces.iter()) {
            let Some(pipeline) = self.pipelines.get(&kind_piece.pipeline_key) else {
                // Каждый `BlendMode` куска вида вставлялся в `pipelines` при `create` (тем же циклом, что строил сам `kind_piece`); на практике недостижимо, но на путях данных обходимся без паники вместо `.expect`.
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, &kind_piece.bind_group, &[]);
            pass.set_vertex_buffer(0, self.arena.slice(&instance_piece.range));
            pass.set_index_buffer(kind_piece.index.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..kind_piece.index_count, 0, 0..1);
        }
    }
}

/// Один диапазон общего вершинного буфера на кусок `mesh`, размером под число вершин куска. Общий для деформированных кусков тела и жёстко размещённых кусков его предмета: оба каждый кадр кладут одну раскладку [`SkinVertex`], различается лишь преобразование.
pub(super) fn staging_pieces(
    device: &wgpu::Device,
    arena: &mut VertexArena,
    mesh: &SkinMesh,
) -> Vec<InstancePiece> {
    mesh.pieces()
        .iter()
        .map(|piece| {
            let vertex_count = piece.uvs.len();
            InstancePiece {
                range: arena.alloc(device, vertex_count),
                vertices: Vec::with_capacity(vertex_count),
            }
        })
        .collect()
}

/// Потоков пула обхода тел ([`body_pool`]).
const BODY_POOL_THREADS: usize = 2;

/// Малый пул потоков для [`SkinPass::update`]; `None` — ядер мало или пул не поднялся, обход идёт в вызывающем потоке. Результат от числа потоков не зависит: состояния тел не пересекаются.
pub(crate) fn body_pool() -> Option<&'static rayon::ThreadPool> {
    static POOL: std::sync::OnceLock<Option<rayon::ThreadPool>> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        if cores <= BODY_POOL_THREADS {
            return None;
        }
        rayon::ThreadPoolBuilder::new()
            .num_threads(BODY_POOL_THREADS)
            .thread_name(|index| format!("kdr-bodies-{index}"))
            .build()
            .ok()
    })
    .as_ref()
}

/// Меньше стольких тел параллельный обход не окупает раздачу работы.
const PARALLEL_MIN_BODIES: usize = 16;
/// Тел на кусок работы потока: деформация одного тела — десятки микросекунд.
const PARALLEL_CHUNK: usize = 4;

/// [`Kind::reach`]: наибольшая по вершинам сумма `вес * |смещение|` (так далеко вершина уходит от своих костей при любой позе).
pub(super) fn mesh_reach(mesh: &SkinMesh) -> f32 {
    let mut reach = 0.0f32;
    for (piece_index, piece) in mesh.pieces().iter().enumerate() {
        for vertex in 0..piece.uvs.len() {
            let sum: f32 = mesh
                .influences(piece_index, vertex)
                .iter()
                .map(|influence| influence.weight.abs() * influence.offset.length())
                .sum();
            reach = reach.max(sum);
        }
    }
    reach
}

/// Бес-позные вершины одного вида в пространстве кости, по кускам — содержимое [`Kind::rest`].
///
/// Позиция — из [`SkinMesh::rest_positions`] (каждая кость — единичная), uv прямо с куска. Единственный потребитель — предметы в руке: их вершины уже заданы в пространстве кости руки владельца, так что это плюс одна матрица и есть всё размещение (док модуля).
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
) -> Arc<wgpu::RenderPipeline> {
    crate::level::gpu::overlay_pipeline(
        device,
        "skin pipeline",
        shader,
        pipeline_layout,
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SkinVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3,
                1 => Float32x2,
            ],
        },
        color_format,
        depth_format,
        blend,
        true,
    )
}

/// Замер времени [`SkinPass::update`] для разработчика: при `KDR_LOOP_STATS` раз в секунду строка в stderr (среднее и наибольшее время вызова, режим скиннинга, число тел).
mod update_timing {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    pub(super) fn enabled() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("KDR_LOOP_STATS").is_some())
    }

    struct Window {
        started: Instant,
        calls: u64,
        total: Duration,
        worst: Duration,
    }

    pub(super) fn record(elapsed: Duration, gpu: bool, bodies: usize) {
        static WINDOW: Mutex<Option<Window>> = Mutex::new(None);
        let Ok(mut guard) = WINDOW.lock() else {
            return;
        };
        let window = guard.get_or_insert_with(|| Window {
            started: Instant::now(),
            calls: 0,
            total: Duration::ZERO,
            worst: Duration::ZERO,
        });
        window.calls += 1;
        window.total += elapsed;
        window.worst = window.worst.max(elapsed);
        if window.started.elapsed() >= Duration::from_secs(1) {
            eprintln!(
                "kdrport skin: update тел {bodies} ({}): вызовов/с {}, среднее {:.0} мкс, наибольшее {:.0} мкс",
                if gpu { "видеокарта" } else { "процессор" },
                window.calls,
                window.total.as_secs_f64() * 1e6 / window.calls as f64,
                window.worst.as_secs_f64() * 1e6
            );
            *guard = None;
        }
    }
}
