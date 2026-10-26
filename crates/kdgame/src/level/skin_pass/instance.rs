//! Живые экземпляры прохода кожи: `Kind`, `KindPiece`, `Instance`, смена клипа и стойки.

use super::*;

/// Нарисованная модель лежащего предмета: буферы под rest-геометрию вида (`Kind::rest`), переведённую в мир матрицей предмета (`position` × поворот вокруг вертикали × масштаб, `{ДИЗ 0x40F350..0x40F632}`: поля `+0x08..+0x18`).
pub(super) struct ScatterInstance {
    pub(super) kind_key: String,
    pub(super) pieces: Vec<InstancePiece>,
}

/// Общие GPU-ресурсы одной пары `(вид, кусок)`: bind group (текстура + сэмплер + uniform alpha-test) и индексный буфер, которые используют все тела вида, и запись [`SkinPass::pipelines`]. `vertex_count` — СТАТИЧЕСКОЕ число вершин куска (`crate::model::skin_mesh::SkinMesh::vertex_count`) для статистики, осмысленное и до первого [`SkinPass::update`].
pub(super) struct KindPiece {
    pub(super) pipeline_key: BlendMode,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) index: wgpu::Buffer,
    pub(super) index_count: u32,
    pub(super) vertex_count: usize,
    /// Адрес декодированной текстуры, из которой залит кусок, и порог альфа-теста: по ним пересборка прохода ([`super::SkinPass::create_with_idle_pools_reusing`]) узнаёт, что кусок уже на видеокарте. Адрес сравнивается, только пока жив прежний снимок уровня, держащий ту же текстуру, поэтому совпасть с чужой текстурой он не может.
    pub(super) texture_identity: usize,
    pub(super) alpha_test: Option<f32>,
    /// Статические вершины куска для скиннинга на видеокарте ([`GpuSkinVertex`]); `None` — проход собран без ресурсов видеокарты и у лежащих предметов.
    pub(super) skin_vertices: Option<wgpu::Buffer>,
}

impl KindPiece {
    /// Тот ли это кусок, что построил бы [`Self::create`] из `material`.
    pub(super) fn matches(&self, material: &SkinMaterialSetup<'_>) -> bool {
        self.pipeline_key == material.blend
            && self.alpha_test == material.alpha_test
            && self.texture_identity == std::ptr::from_ref(material.texture) as usize
    }
}

impl Kind {
    /// Тот ли это вид, что построил бы проход из `kind`: та же сетка (`Arc`) и те же материалы кусков.
    pub(super) fn matches(&self, kind: &SkinKindSetup<'_>) -> bool {
        Arc::ptr_eq(&self.mesh, &kind.mesh)
            && self.pieces.len() == kind.materials.len()
            && self
                .pieces
                .iter()
                .zip(kind.materials.iter())
                .all(|(piece, material)| piece.matches(material))
    }
}

/// GPU-ресурсы одного [`SkinKindSetup`], общие для всех [`Instance`] вида.
pub(super) struct Kind {
    pub(super) mesh: Arc<SkinMesh>,
    pub(super) pieces: Vec<KindPiece>,
    /// Непозированные локальные вершины кости (позиция + uv по кускам), строятся один раз и общие для всех тел, ДЕРЖАЩИХ этот вид как предмет («Held item» в модуле); `None`, если вид никто не держит.
    pub(super) rest: Option<Vec<Vec<SkinVertex>>>,
    /// Верхняя граница `Σ вес·|смещение|` по вершинам меша: насколько вершина может уйти от своей кости. Вместе с запасом на положение кости ([`BONE_REACH_MARGIN`]) даёт радиус шара, вне кадра которого тело не деформируется ([`SkinPass::set_view`]).
    pub(super) reach: f32,
}

/// Запас (м) к границе охвата тела ([`Instance::world_radius`]) на погрешность float и ненормированные кватернионы быстрого пути `slerp`.
pub(super) const REACH_SLACK: f32 = 0.5;

/// Что нужно, чтобы по требованию получить мировые вершины тела, которое в последнем `update` не заливалось ([`Instance::lazy`]): привязка, место и поворот ТОГО update (поза — `Instance::last_pose`). Деформация детерминирована, поэтому результат побитно равен тому, что дал бы `update` для видимого тела.
pub(super) struct LazyWorld {
    binding: Arc<BoneBinding>,
    position: Vec3,
    rotation: Quat,
}

/// Вершины куска ПО ТЕЛУ — единственное, что не делится между телами вида: деформируются независимо. На видеокарте это диапазон общего [`VertexArena`] прохода.
pub(super) struct InstancePiece {
    pub(super) range: ArenaRange,
    /// Переиспользуется каждый кадр (кадр ничего не аллоцирует, как `super::particle_pass::MaterialGroup`).
    pub(super) vertices: Vec<SkinVertex>,
}

/// Удерживаемый предмет тела («Held item» в модуле): его [`Kind`] и покадровые мировые буферы, куда пишется жёсткий трансформ.
pub(super) struct HeldProp {
    /// Индекс в [`SkinPass::kinds`] — вид самого предмета, не держателя.
    pub(super) kind: usize,
    pub(super) pieces: Vec<InstancePiece>,
    /// Нашёл ли последний [`Instance::update`] `Bip01 R Hand` в текущей позе тела; `false` оставляет буферы нетронутыми и пропускает рисование (не рисует устаревший или схлопнутый в origin предмет) — случай `mor_*`.
    pub(super) visible: bool,
    /// Мировая матрица предмета последнего `update` (`objWorld ∘ boneMatrix`); верна, пока `visible`.
    pub(super) world: Mat4,
    /// Строки кадра предмета для скиннинга на видеокарте ([`HeldProp::fill_gpu_rows`]); пусты, если предмет не рисуется.
    pub(super) gpu_rows: Vec<[f32; 4]>,
    /// Начало данных предмета в буфере кадра последнего `update`.
    pub(super) gpu_base: Option<u32>,
}

/// Состояние одного размещённого анимированного тела: какой клип играет, свой поток RNG для кросс-фейда/перевыбора, буферы вершин по кускам («Per-body clip re-pick and cross-fade» и «Idle dispatch» в модуле).
pub(super) struct Instance {
    pub(super) kind: usize,
    /// Пул `Action::Stay` ([`SkinInstanceSetup::clip_pool`]; возможно, единственный пул тела, [`Self::pool_for`]).
    pub(super) stay_pool: Arc<[Arc<Clip>]>,
    /// Пул `Action::Lazy`; может быть пуст ([`IdleInstanceSetup::lazy_pool`]).
    pub(super) lazy_pool: Arc<[Arc<Clip>]>,
    /// Пул `Action::Walk`; может быть пуст ([`IdleInstanceSetup::walk_pool`]).
    pub(super) walk_pool: Arc<[Arc<Clip>]>,
    /// Пул `Action::Run`; может быть пуст ([`IdleInstanceSetup::run_pool`]).
    pub(super) run_pool: Arc<[Arc<Clip>]>,
    /// Пул `Action::Turn`; может быть пуст ([`IdleInstanceSetup::turn_pool`]).
    pub(super) turn_pool: Arc<[Arc<Clip>]>,
    /// Пул `Action::Shoot`; может быть пуст.
    pub(super) shoot_pool: Arc<[Arc<Clip>]>,
    /// Пул `Action::ShootRecoil`; может быть пуст.
    pub(super) shoot_recoil_pool: Arc<[Arc<Clip>]>,
    /// Пул `Action::Hurt`; может быть пуст ([`IdleInstanceSetup::hurt_pool`]).
    pub(super) hurt_pool: Arc<[Arc<Clip>]>,
    /// Пул `Action::Fall` (тяжёлое ранение); может быть пуст ([`IdleInstanceSetup::fall_pool`]).
    pub(super) fall_pool: Arc<[Arc<Clip>]>,
    /// Пул `Action::Death`; может быть пуст ([`IdleInstanceSetup::death_pool`]); на нём замирает мёртвое тело.
    pub(super) death_pool: Arc<[Arc<Clip>]>,
    pub(super) rng: Lehmer,
    /// Пул какого действия индексирует [`Self::current_clip`]; для тела из обычного [`SkinPass::create`] всегда `Action::Stay` (непустого `lazy_pool` у такого нет, жребий `Stay -> Lazy` у [`crate::logic::idle::dispatch`] всегда падает обратно).
    pub(super) current_action: Action,
    /// Индекс в `Self::pool_for(current_action)` играющего (или стартующего) клипа.
    pub(super) current_clip: usize,
    /// `clock_seconds`, на которых начался `current_clip`; аргумент времени `Clip::sample` — `(clock_seconds - clip_start_clock) * anispeed` ([`SkinPass::anispeed`], живая `game.anispeed`), не сырые `clock_seconds`.
    pub(super) clip_start_clock: f32,
    /// `clock_seconds`, на которых проверке «клип КОНЧИЛСЯ» («Idle dispatch» в модуле) последний раз разрешили идти: `update` перепроверяет конец клипа, лишь когда `clock_seconds - last_dispatch_clock >= idle::UPDATE_THROTTLE_SECONDS`; сэмплирование ТЕКУЩЕЙ позы для рисования идёт на каждом вызове.
    pub(super) last_dispatch_clock: f32,
    /// Тело перешло `Stay -> Lazy` с прошлого [`SkinPass::take_lazy_entries`]: драйвер состояния `sub_448B40` на этом переходе играет строку `lazy` ключа банка `2` ({ПСК sub_448B40} бит `1`), а переход живёт здесь, в рендер-инстансе.
    pub(super) entered_lazy: bool,
    /// Разрешено против `pool_for(current_action)[current_clip]`, пересобирается при смене `current_clip`/`current_action` (привязка верна только для клипа, против которого разрешена).
    /// `Arc`: отложенный пересчёт мировых вершин ([`LazyWorld`]) держит привязку ТОГО кадра, в котором тело не заливалось, дёшево и без копирования.
    pub(super) binding: Arc<BoneBinding>,
    pub(super) deformed: DeformedMesh,
    /// Поза уходящего клипа, замороженная в момент последнего переключения и смешиваемая со свежесэмплированной позой нового. `None` только у тела на самом первом клипе. НЕ сбрасывается в `None` по окончании кросс-фейда: защита `update` (`raw_time < self.blend_duration`) не даёт его читать, а поле перезаписывается при следующем переключении.
    pub(super) previous_pose: Option<Pose>,
    /// Длина кросс-фейда этого переключения в РЕАЛЬНЫХ секундах ([`real_blend_seconds`]); `0.0` у самого первого клипа (мгновенный разрез).
    pub(super) blend_duration: f32,
    pub(super) position: Vec3,
    pub(super) rotation: Quat,
    /// `this+404` из `sub_444CB0` для этого тела: то же размещение, что `position`/`rotation` на вершину, одной матрицей — предмет и держащая рука не разойдутся из-за двух записей одного трансформа. Строится [`crate::model::attachment::object_world`] из тех же `rotation`/`position`; равенство держит `tests/model_attachment.rs::object_world_matches_the_skin_pass_placement_formula`.
    pub(super) object_world: Mat4,
    pub(super) pieces: Vec<InstancePiece>,
    /// Строки кадра тела для скиннинга на видеокарте ([`Instance::fill_gpu_rows`]); пусты, если тело в последнем `update` не рисовалось (или считает процессор).
    pub(super) gpu_rows: Vec<[f32; 4]>,
    /// Начало данных тела в буфере кадра последнего `update`; `None` — тело видеокартой не рисуется.
    pub(super) gpu_base: Option<u32>,
    /// Что тело держит в правой руке («Held item» в модуле).
    pub(super) held: Option<HeldProp>,
    /// Поза, которой последний [`Self::update`] деформировал (кросс-фейд уже применён); `None` до первого update. Читает [`SkinPass::character_bone_world`] для камеры «из глаз бойца»; перевыбирать клип ради своей копии нельзя.
    pub(super) last_pose: Option<Pose>,
    /// Буфер сэмпла клипа до смешивания: переиспользуется между кадрами ([`Pose::default`] — пустой).
    pub(super) pose_scratch: Pose,
    /// `Some`: последний `update` НЕ деформировал тело (оно не рисуется: туман, камера в нём, вне кадра), `pieces[].vertices` устарели, а мировые вершины считаются по требованию из `last_pose` ([`Self::world_pieces`]).
    pub(super) lazy: Option<LazyWorld>,
    /// Результат отложенного пересчёта на этот кадр; сбрасывается каждым `update`, `Sync` — читают с `&self`.
    pub(super) lazy_cache: std::sync::OnceLock<Vec<Vec<SkinVertex>>>,
    /// Треугольники и ящик позы этого кадра, собранные один раз для всех читателей (пули, курсор, взрывы); сбрасывается каждым `update`.
    pub(super) posed_cache: std::sync::OnceLock<Option<PosedWorld>>,
    /// Осевой ящик ВСЕХ мировых вершин этого кадра (грубый отсев курсора и пуль); сбрасывается каждым `update`.
    pub(super) bounds_cache: std::sync::OnceLock<Option<([f32; 3], [f32; 3])>>,
}

/// Поза тела в мире для трассы пули и курсора: мировые треугольники и осевой ящик по их углам (то же, что строили читатели из `character_world_triangles` на каждый вопрос).
#[derive(Debug)]
pub struct PosedWorld {
    pub triangles: Arc<[[Vec3; 3]]>,
    pub low: [f32; 3],
    pub high: [f32; 3],
}

/// Максимум переключений клипа тела за один [`SkinPass::update`], после чего оно сдаётся и рисует, как есть: защита от вырожденного (модового, в поставке нет) клипа нулевой длительности, превращающего update в бесконечный цикл; все шипнутые клипы идут больше секунды.
pub(super) const MAX_CLIP_SWITCHES_PER_UPDATE: u32 = 64;

/// Насколько клип может «просрочить» конец, прежде чем `update` сочтёт это пропущенным временем, а не обычным запаздыванием дросселя (`0.333` с + джиттер): с такой просрочкой клип перезапускается от «сейчас» без жребия.
pub(super) const MAX_DISPATCH_LAG_SECONDS: f32 = 1.0;

impl KindPiece {
    pub(super) fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        indices: Vec<u16>,
        vertex_count: usize,
        material: &SkinMaterialSetup<'_>,
    ) -> Self {
        let texture = material.texture;
        // Та же текстура уже на видеокарте (пул уровня, другой вид, прошлая карта): берём её, вид режется до нулевого mip-уровня, как у одноуровневой. Нет в кеше — заливаем сами, как раньше.
        let view = match crate::level::gpu::find_cached_texture(device, texture, false) {
            Some(shared) => crate::level::gpu::skin_view(&shared.texture),
            None => {
                let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(&format!("skin piece {}", material.name)),
                    size: wgpu::Extent3d {
                        width: texture.width,
                        height: texture.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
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
                gpu_texture.create_view(&wgpu::TextureViewDescriptor::default())
            }
        };
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("skin material {}", material.name)),
            contents: bytemuck::bytes_of(&MaterialUniform {
                // `-1.0` выключает тест (как в `base_texture.wgsl`/`particles.wgsl`).
                alpha_ref: [material.alpha_test.unwrap_or(-1.0), 0.0, 0.0, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("skin bindings {}", material.name)),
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
        let index_count = indices.len() as u32;
        let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("skin indices {}", material.name)),
            contents: bytemuck::cast_slice(if indices.is_empty() {
                &[0u16]
            } else {
                &indices
            }),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self {
            pipeline_key: material.blend,
            bind_group,
            index,
            index_count,
            vertex_count,
            texture_identity: std::ptr::from_ref(material.texture) as usize,
            alpha_test: material.alpha_test,
            skin_vertices: None,
        }
    }
}

impl Instance {
    /// Из какого пула играет `action` («Idle dispatch» в модуле): `Lazy`/`Walk`/`Run`/`Turn`/`Death` при пустом своём пуле падают в [`Self::stay_pool`] (для НОВО выбранного действия это обеспечивает `Self::resolved_next_action`, здесь согласие для уже текущего); остальные [`Action`] защитно тоже в [`Self::stay_pool`].
    pub(super) fn pool_for(&self, action: Action) -> &Arc<[Arc<Clip>]> {
        match action {
            Action::Lazy if !self.lazy_pool.is_empty() => &self.lazy_pool,
            Action::Walk if !self.walk_pool.is_empty() => &self.walk_pool,
            Action::Run if !self.run_pool.is_empty() => &self.run_pool,
            Action::Turn if !self.turn_pool.is_empty() => &self.turn_pool,
            Action::Shoot if !self.shoot_pool.is_empty() => &self.shoot_pool,
            Action::ShootRecoil if !self.shoot_recoil_pool.is_empty() => &self.shoot_recoil_pool,
            // Ранения: строка `Hurt`/`Fall` — тот же закон «своя ячейка прежде защитного `Stay`».
            Action::Hurt if !self.hurt_pool.is_empty() => &self.hurt_pool,
            Action::Fall if !self.fall_pool.is_empty() => &self.fall_pool,
            // `Death` — действие 7 матрицы клипов, одна из 17 позиционных строк токенайзера ячеек (`sub_446FC0`), бит `0x80` маски действий. Мёртвое тело ИГРАЕТ свою строку смерти, на `Stay` падает только пустая ячейка (записанное вырождение, `Self::resolved_next_action`).
            Action::Death if !self.death_pool.is_empty() => &self.death_pool,
            _ => &self.stay_pool,
        }
    }

    /// Применяет к вновь запрошенному/[`idle::dispatch`]ed действию запасной вариант «пустая ячейка `Lazy`» (общий с `Walk`/`Turn`): действие с пустым СВОИМ пулом становится `Stay`, чтобы `current_action`/`current_clip` разрешались против пула, где клип есть. `Stay` у настоящего тела не пуст ([`crate::level::gpu::GpuError::EmptyClipPool`]), поэтому всегда один шаг.
    ///
    /// `Death` — в списке «своя ячейка прежде», а не в защитной ветке `_ => false`: тело с разрешённой ячейкой смерти играет её клипы. Пустая ячейка смерти (пустая строка `Death` блока `Suit`) разрешается в `Stay` — запасной вариант порта для пустой ячейки оригинала (`sub_44A000` выходит со счётчиком клипов ноль и ничего не играет). ОТСТУПЛЕНИЕ: порт замирает на стоячем покое, оригинал — на позе, в которой тело застигнуто.
    pub(super) fn resolved_next_action(&self, action: Action) -> Action {
        let empty = match action {
            Action::Lazy => self.lazy_pool.is_empty(),
            Action::Walk => self.walk_pool.is_empty(),
            Action::Run => self.run_pool.is_empty(),
            Action::Turn => self.turn_pool.is_empty(),
            Action::Shoot => self.shoot_pool.is_empty(),
            Action::ShootRecoil => self.shoot_recoil_pool.is_empty(),
            // Ранения: свой пул прежде защитного `Stay` ([`Self::pool_for`]).
            Action::Hurt => self.hurt_pool.is_empty(),
            Action::Fall => self.fall_pool.is_empty(),
            Action::Death => self.death_pool.is_empty(),
            _ => false,
        };
        if empty {
            Action::Stay
        } else {
            action
        }
    }

    /// `sub_448B40`: ВНЕШНЯЯ смена действия (в отличие от диспетчеризации `sub_443880` в
    /// [`Self::update`], когда ТЕКУЩИЙ клип кончился, `request_action` может прервать клип
    /// посреди). Ею (`sub_448B40`) [`crate::level::scene::GameScene`] ставит тело в
    /// `Action::Walk`/`Run`/`Turn` при начале движения/поворота и возвращает в `Action::Stay`
    /// (`crate::logic::movement::action_for`): первый живой потребитель веток `Walk`/`Run`/`Turn`
    /// [`idle::should_restart`]/[`idle::requested_blend_seconds`]; какое из `Walk`/`Run` — живая
    /// походка (`crate::level::scene::PopulationPlacement::gait`).
    ///
    /// No-op (ранний выход `sub_448B40`, [`idle::should_restart`]), когда `requested` (после
    /// запасного варианта пустого пула [`Self::resolved_next_action`]) уже `current_action` и не в
    /// `idle::RETRIGGERABLE_MASK`: `Action::Walk` каждый кадр не перезапускает клип. Уходящая
    /// половина кросс-фейда — поза на экране В ЭТОТ МОМЕНТ (`clock_seconds`), не последний кадр
    /// уходящего клипа: клип может не кончиться вовсе (идти начали посреди `Stay`); это обобщение
    /// заморозки `update` (`raw_time == duration`). `fixed_clip` — вариант клипа, выбранный
    /// ВЫЗЫВАЮЩИМ, чтобы повторный запрос того же действия (или пересборка) переиграл ТОТ ЖЕ;
    /// `None` — выбор оригинала `rand() % count` (`sub_44A000`); индекс вне диапазона (из ДРУГОГО
    /// пула — запасной варианта пустой ячейки смерти) игнорируется в пользу случайного.
    pub(super) fn request_action(
        &mut self,
        kind: &Kind,
        requested: Action,
        clock_seconds: f32,
        anispeed: f32,
        fixed_clip: Option<usize>,
    ) {
        let resolved = self.resolved_next_action(requested);
        if !idle::should_restart(self.current_action, resolved) {
            return;
        }
        let current_pool = self.pool_for(self.current_action);
        let current_duration = current_pool[self.current_clip].duration();
        let raw_time = (clock_seconds - self.clip_start_clock) * anispeed;
        let time = raw_time.clamp(0.0, current_duration.max(0.0));
        let outgoing_pose = current_pool[self.current_clip].sample(time);

        self.current_action = resolved;
        let next_pool = Arc::clone(self.pool_for(resolved));
        let clip_count = u32::try_from(next_pool.len()).unwrap_or(u32::MAX);
        self.current_clip = fixed_clip
            .filter(|&clip| clip < next_pool.len())
            .unwrap_or_else(|| self.rng.next_below(clip_count) as usize);
        self.clip_start_clock = clock_seconds;
        self.previous_pose = Some(outgoing_pose);
        self.blend_duration = real_blend_seconds(
            &next_pool[self.current_clip],
            idle::requested_blend_seconds(resolved),
            anispeed,
        );
        // Привязка верна только для клипа, против которого разрешена (как у перепривязки автодиспетчеризации `Self::update`).
        let rebind_pose = next_pool[self.current_clip].sample(0.0);
        self.binding = Arc::new(kind.mesh.bind_to(&rebind_pose));
    }

    /// Ставит тело на движение, которое оно УЖЕ играет, начатое `since_clock`: восстановление
    /// проекции после пересборки уровня (не событие мира, не заказ [`Self::request_action`]).
    /// Отличия:
    ///
    /// 1. Гейта раннего выхода ([`idle::should_restart`]) нет: у свежего инстанса состояние из
    ///    слепка загрузки, совпадение строк ничего не значит, фазу надо вернуть.
    /// 2. Кросс-фейда нет (`previous_pose = None`, `blend_duration = 0.0`).
    /// 3. Отсчёт клипа снаружи: «клип продолжается, а не начинается заново».
    ///
    /// Вариант клипа внутри строки перевыбирается здесь: у оригинала он на сущности (`+0x160`,
    /// `{ДИЗ 0x44A107..0x44A10E}`), катается в коде сущности (`sub_44A000`), у порта — инстанс из
    /// своего потока ([`Instance::rng`]): расхождение. Исключение: `fixed_clip` приносит вариант
    /// снаружи (тот `+0x160`, но носит его ЛОГИКА; у трупа — дом показа
    /// `crate::level::scene::GameScene::CorpseDisplay`): смерть выбирает клип раз (`rand() %
    /// счёт`, `sub_44A000`), труп обязан застывать на нём через любое число пересборок (иначе поза
    /// менялась бы при каждом переезде автобуса); вне диапазона — защитный случайный выбор, как у
    /// [`Self::request_action`]. Для ЖИВЫХ `None`: перевыбор при пересборке — долг порта.
    pub(super) fn restore_action(
        &mut self,
        kind: &Kind,
        action: Action,
        since_clock: f32,
        fixed_clip: Option<usize>,
    ) {
        let resolved = self.resolved_next_action(action);
        self.current_action = resolved;
        let pool = Arc::clone(self.pool_for(resolved));
        let clip_count = u32::try_from(pool.len()).unwrap_or(u32::MAX);
        self.current_clip = fixed_clip
            .filter(|&clip| clip < pool.len())
            .unwrap_or_else(|| self.rng.next_below(clip_count) as usize);
        self.clip_start_clock = since_clock;
        self.previous_pose = None;
        self.blend_duration = 0.0;
        let rebind_pose = pool[self.current_clip].sample(0.0);
        self.binding = Arc::new(kind.mesh.bind_to(&rebind_pose));
    }

    /// `sub_449800`: меняет всю СТРОКУ матрицы клипов тела (блок стойки) и перевыбирает играемое
    /// действие из новой строки, кросс-фейдя от позы на экране СЕЙЧАС за [`STANCE_BLEND_SECONDS`].
    ///
    /// ```text
    /// sub_449800(person, mask, a3):
    ///     person[336] = BitScanForward(mask)          // the stance index -- i.e. the matrix row
    ///     vtable+116(this, rand(), a3, 0x3F000000)    // = setAnimation(rand(), a3, 0.5f)
    /// ```
    ///
    /// * клип ПЕРЕВЫБИРАЕТСЯ: `sub_44A000` берёт случайное вызывающего и `rand() % count` по счёту
    ///   НОВОЙ строки (`0x44A000`); присевшее посреди `Stay` тело клип 2 старой строки не
    ///   сохраняет;
    /// * смешивание — плоские `0.5 f` (константа `sub_449800`), не
    ///   [`idle::requested_blend_seconds`]; режется длительностью входящего клипа
    ///   ([`crate::model::pose::Clip::blend_duration`]);
    /// * ДЕЙСТВИЕ не меняется: присевшее идущее тело идёт по ячейке `Walk` блока `Sit` (`Person+86`
    ///   оригинал не трогает). [`Self::resolved_next_action`] всё равно применяется: ячейка новой
    ///   строки может быть пуста там, где старая нет (весь блок `Sit` у `civilian.txt`, замер);
    ///   инвариант — `current_clip` индексирует пул, где он есть.
    pub(super) fn set_stance_pools(
        &mut self,
        kind: &Kind,
        pools: StancePools,
        clock_seconds: f32,
        anispeed: f32,
    ) {
        // Сэмплируем то, что на экране в этот момент, ДО смены пулов — как `Self::request_action` для прерванного клипа: уходящая половина — текущая поза, а не последний кадр уходящего клипа.
        let current_pool = self.pool_for(self.current_action);
        let current_duration = current_pool[self.current_clip].duration();
        let raw_time = (clock_seconds - self.clip_start_clock) * anispeed;
        let time = raw_time.clamp(0.0, current_duration.max(0.0));
        let outgoing_pose = current_pool[self.current_clip].sample(time);

        let StancePools {
            stay,
            lazy,
            walk,
            run,
            turn,
            shoot,
            shoot_recoil,
            death,
            hurt,
            fall,
        } = pools;
        self.stay_pool = stay;
        self.lazy_pool = lazy;
        self.walk_pool = walk;
        self.run_pool = run;
        self.turn_pool = turn;
        self.shoot_pool = shoot;
        self.shoot_recoil_pool = shoot_recoil;
        self.death_pool = death;
        self.hurt_pool = hurt;
        self.fall_pool = fall;

        self.current_action = self.resolved_next_action(self.current_action);
        let next_pool = Arc::clone(self.pool_for(self.current_action));
        let clip_count = u32::try_from(next_pool.len()).unwrap_or(u32::MAX);
        self.current_clip = self.rng.next_below(clip_count) as usize;
        self.clip_start_clock = clock_seconds;
        self.previous_pose = Some(outgoing_pose);
        self.blend_duration = real_blend_seconds(
            &next_pool[self.current_clip],
            STANCE_BLEND_SECONDS,
            anispeed,
        );
        // Привязка верна только для клипа, против которого разрешена.
        let rebind_pose = next_pool[self.current_clip].sample(0.0);
        self.binding = Arc::new(kind.mesh.bind_to(&rebind_pose));
    }

    /// Выбирает самый первый клип тела (равномерно из своего потока с зерном) всегда из [`Action::Stay`] (действие покоя по умолчанию) и выделяет покусковые вершинные буферы. Первый клип не смешивается: смешивать не с чем (`blend_duration: 0.0`, `previous_pose: None`).
    pub(super) fn create(
        device: &wgpu::Device,
        arena: &mut VertexArena,
        kind: &Kind,
        held_kind: Option<(usize, &Kind)>,
        setup: IdleInstanceSetup,
    ) -> Self {
        let IdleInstanceSetup {
            base,
            lazy_pool,
            walk_pool,
            run_pool,
            turn_pool,
            shoot_pool,
            shoot_recoil_pool,
            hurt_pool,
            fall_pool,
            death_pool,
            held_kind: _,
        } = setup;
        let mut rng = Lehmer::new(base.rng_seed);
        let clip_count = u32::try_from(base.clip_pool.len()).unwrap_or(u32::MAX);
        let current_clip = rng.next_below(clip_count) as usize;
        // `time_seconds = 0.0`: для привязки важны лишь ИМЕНА костей, любая поза клипа даёт ту же привязку.
        let initial_pose = base.clip_pool[current_clip].sample(0.0);
        let binding = Arc::new(kind.mesh.bind_to(&initial_pose));
        let deformed = DeformedMesh::for_mesh(&kind.mesh);

        let pieces = staging_pieces(device, arena, &kind.mesh);
        // Предмет получает только вид, чья `rest`-геометрия построена (`create_with_idle_pools` строит её ровно для видов, которые кто-то держит): `None` здесь — расхождение двух циклов, безопасное прочтение — ничего не рисовать.
        let held = held_kind.and_then(|(index, prop)| {
            prop.rest.as_ref()?;
            Some(HeldProp {
                kind: index,
                pieces: staging_pieces(device, arena, &prop.mesh),
                visible: false,
                world: Mat4::IDENTITY,
                gpu_rows: Vec::new(),
                gpu_base: None,
            })
        });

        Self {
            kind: base.kind,
            stay_pool: base.clip_pool,
            lazy_pool,
            walk_pool,
            run_pool,
            turn_pool,
            shoot_pool,
            shoot_recoil_pool,
            hurt_pool,
            fall_pool,
            death_pool,
            rng,
            current_action: Action::Stay,
            current_clip,
            clip_start_clock: 0.0,
            last_dispatch_clock: 0.0,
            entered_lazy: false,
            binding,
            deformed,
            previous_pose: None,
            blend_duration: 0.0,
            position: Vec3::from(base.position),
            rotation: Quat::from_rotation_z(base.facing_degrees.to_radians()),
            object_world: attachment::object_world(Vec3::from(base.position), base.facing_degrees),
            pieces,
            gpu_rows: Vec::new(),
            gpu_base: None,
            held,
            last_pose: None,
            pose_scratch: Pose::default(),
            lazy: None,
            lazy_cache: std::sync::OnceLock::new(),
            posed_cache: std::sync::OnceLock::new(),
            bounds_cache: std::sync::OnceLock::new(),
        }
    }

    /// Продвигает состояние переключения клипов/кросс-фейда тела до `clock_seconds`, затем заново деформирует и загружает. Две половины («Idle dispatch» в модуле): дросселируемая решает, кончился ли текущий клип и что играть дальше (не чаще [`idle::UPDATE_THROTTLE_SECONDS`], с джиттером на тело); недросселируемая сэмплирует/смешивает/загружает ТЕКУЩУЮ позу на каждом вызове, чтобы играющий клип анимировался плавно между проверками.
    ///
    /// `visible = false`: тело в кадре не рисуется. Вершины не деформируются и не готовятся к заливке, а всё состояние игры (автомат клипов, rng, поза) продвигается как у рисуемого. Заливку делает [`Self::upload`] отдельно: эта половина трогает только состояние тела и годна для параллельного обхода.
    #[expect(
        clippy::too_many_arguments,
        reason = "шаг тела: часы, режимы кадра и вид одним вызовом из параллельного обхода"
    )]
    pub(super) fn advance(
        &mut self,
        kind: &Kind,
        held_kind: Option<&Kind>,
        clock_seconds: f32,
        anispeed: f32,
        unthrottled: bool,
        visible: bool,
        gpu_skinning: bool,
    ) {
        // {ДИЗ sub_44AF50/sub_443880} оригинал зовёт диспетчер ОДИН раз за проверку и ставит клип «от сейчас», долга времени у него нет. Пропущенное время (пересборка уровня рождает инстанс с началом клипа `0` посреди хода, зависание кадра) нельзя догонять жребиями: каждый пропущенный конец клипа бросал бы `Stay -> Lazy`, и всё население разом говорило бы `lazy`.
        let current = &self.pool_for(self.current_action)[self.current_clip];
        let clip_end_clock = self.clip_start_clock + current.duration() / anispeed;
        // Замирающие клипы (смерть, `Group::Freezing`) держат последнюю позу — перезапуск крутил бы падение трупа по кругу.
        if current.duration() > 0.0
            && clock_seconds - clip_end_clock > MAX_DISPATCH_LAG_SECONDS
            && idle::dispatch_group(self.current_action) != idle::Group::Freezing
        {
            self.clip_start_clock = clock_seconds;
            self.last_dispatch_clock = clock_seconds;
            self.previous_pose = None;
            self.blend_duration = 0.0;
        }
        // {ДИЗ 0x44B02F..0x44B06A} `sub_44AF50`: тело нарисовано (`+0x249`) и в кадре (`+0x248`) — дроссель не действует вовсе; иначе порог `0.333` с ставится только когда у тела нет маршрута (`this+44 == 0`), идущее по маршруту (Walk/Run/Turn) проверяет конец клипа на каждом кадре, иначе поза замирает на последнем кадре, а тело едет («коньки»).
        let on_route = idle::dispatch_group(self.current_action) == idle::Group::Looping;
        if unthrottled
            || on_route
            || clock_seconds - self.last_dispatch_clock >= idle::UPDATE_THROTTLE_SECONDS
        {
            self.last_dispatch_clock = clock_seconds + idle::throttle_jitter_seconds(&mut self.rng);
            // `sub_44A000`/`sub_443880`: когда текущий клип кончился — заморозить его последнюю позу и спросить `crate::logic::idle::dispatch`, что дальше. Ограничено, чтобы вырожденный (не шипнутый) клип нулевой длительности или не стабилизирующийся цикл не крутил update бесконечно.
            for _ in 0..MAX_CLIP_SWITCHES_PER_UPDATE {
                let pool = Arc::clone(self.pool_for(self.current_action));
                let duration = pool[self.current_clip].duration();
                let raw_time = (clock_seconds - self.clip_start_clock) * anispeed;
                if duration <= 0.0 || raw_time < duration {
                    break;
                }
                let finished_pose = pool[self.current_clip].sample(duration);
                let outcome = idle::dispatch(self.current_action, &mut self.rng);
                let (next_action, blend_seconds) = match outcome {
                    DispatchOutcome::Switch { action } => {
                        let action = self.resolved_next_action(action);
                        (action, idle::requested_blend_seconds(action))
                    }
                    DispatchOutcome::Reroll => {
                        (self.current_action, idle::LOOP_REROLL_BLEND_SECONDS)
                    }
                    // Недостижимо через таблицу диспетчера порта (действия боя никто не ставит), но оставлено настоящей веткой по `crate::logic::idle::DispatchOutcome::Freeze`, а не допущением недостижимости.
                    DispatchOutcome::Freeze => break,
                };
                if self.current_action == Action::Stay && next_action == Action::Lazy {
                    self.entered_lazy = true;
                }
                self.current_action = next_action;
                let next_pool = Arc::clone(self.pool_for(next_action));
                let clip_count = u32::try_from(next_pool.len()).unwrap_or(u32::MAX);
                self.current_clip = self.rng.next_below(clip_count) as usize;
                // Точка отсчёта сдвигается на длительность закончившегося клипа (уже масштабированную), переведённую в немасштабированные секунды часов, чтобы `raw_time` выше на следующем витке считался от старта НОВОГО клипа.
                self.clip_start_clock += duration / anispeed;
                self.previous_pose = Some(finished_pose);
                self.blend_duration =
                    real_blend_seconds(&next_pool[self.current_clip], blend_seconds, anispeed);
                // Привязка верна только для клипа, против которого разрешена: новый клип может не делить список/порядок костей уходящего.
                let rebind_pose = next_pool[self.current_clip].sample(0.0);
                self.binding = Arc::new(kind.mesh.bind_to(&rebind_pose));
            }
        }
        // Буферы поз переиспользуются: кадр не выделяет память под позу.
        let mut pose = std::mem::take(&mut self.pose_scratch);
        let mut final_pose = self.last_pose.take().unwrap_or_default();
        let pool = self.pool_for(self.current_action);
        let duration = pool[self.current_clip].duration();
        let raw_time = (clock_seconds - self.clip_start_clock) * anispeed;
        let real_elapsed = (clock_seconds - self.clip_start_clock).max(0.0);
        let time = raw_time.clamp(0.0, duration.max(0.0));
        pool[self.current_clip].sample_into(time, &mut pose);
        match &self.previous_pose {
            // {ПСК sub_455510} вес = РЕАЛЬНОЕ время с начала клипа / длина смешивания (`v11 = i - rec[0]`, без `anispeed`); `anispeed` умножает только время сэмпла ключей.
            Some(previous) if self.blend_duration > 0.0 && real_elapsed < self.blend_duration => {
                let weight = (real_elapsed / self.blend_duration).clamp(0.0, 1.0);
                pose.blend_from_into(previous, weight, &mut final_pose);
            }
            _ => std::mem::swap(&mut pose, &mut final_pose),
        }
        self.pose_scratch = pose;
        if visible && !gpu_skinning {
            self.lazy = None;
            self.deform_world(kind, &final_pose);
            self.gpu_rows.clear();
        } else {
            // Тело не рисуется (или его скинит видеокарта): деформацию и заливку пропускаем, мировые вершины — по требованию из этой же позы ([`Self::world_pieces`]).
            self.lazy = Some(LazyWorld {
                binding: Arc::clone(&self.binding),
                position: self.position,
                rotation: self.rotation,
            });
            if visible {
                // Видеокарта: на неё уходят только матрицы этой же позы.
                self.fill_gpu_rows(kind, &final_pose);
            } else {
                self.gpu_rows.clear();
            }
        }
        self.lazy_cache = std::sync::OnceLock::new();
        self.posed_cache = std::sync::OnceLock::new();
        self.bounds_cache = std::sync::OnceLock::new();
        self.pose_held(held_kind, &final_pose, visible, gpu_skinning);
        // ТА ЖЕ смешанная поза, которой деформированы вершины, сохраняется для [`SkinPass::character_bone_world`]: камера «из глаз бойца» (`PersonBoneCameraStrategy`) едет на кости живой позы тела, пересэмплирование клипа увело бы её на кросс-фейд от головы, внутри которой она должна быть (по той же причине `pose_held` берёт позу аргументом).
        self.last_pose = Some(final_pose);
    }

    /// Радиус шара вокруг [`Self::position`], в котором лежат ВСЕ мировые вершины тела и его предмета при любой позе любого из его клипов: вершина `= Σ вес · (R · смещение + положение кости)`, значит `|вершина| <= охват смещений вида + положение кости`; положение кости не больше [`Clip::bone_reach`] ни у одного клипа ни одного пула (смесь клипов выпукла), поворот вокруг `Z` длину не меняет. Верхняя граница по построению, а не измеренный габарит: по ней тело вне кадра можно не деформировать.
    pub(super) fn world_radius(&self, kind: &Kind, held_kind: Option<&Kind>) -> f32 {
        let pools = [
            &self.stay_pool,
            &self.lazy_pool,
            &self.walk_pool,
            &self.run_pool,
            &self.turn_pool,
            &self.shoot_pool,
            &self.shoot_recoil_pool,
            &self.hurt_pool,
            &self.fall_pool,
            &self.death_pool,
        ];
        let bones = pools
            .iter()
            .flat_map(|pool| pool.iter())
            .map(|clip| clip.bone_reach())
            .fold(0.0_f32, f32::max);
        let offsets = held_kind.map_or(kind.reach, |held| kind.reach.max(held.reach));
        bones + offsets + REACH_SLACK
    }

    /// Мировые треугольники позы и ящик по их углам, собранные ОДИН раз на кадр ([`Self::posed_cache`]); `None` — треугольников нет (тело ещё не позировано). Порядок и состав те же, что у `SkinPass::character_world_triangles`: куски по порядку, индексы тройками, тройка с вершиной за пределом куска пропускается.
    pub(super) fn posed(&self, kind: &Kind) -> Option<&PosedWorld> {
        self.posed_cache
            .get_or_init(|| {
                let pieces = self.world_pieces(kind);
                let capacity = pieces
                    .iter()
                    .zip(kind.mesh.pieces())
                    .map(|(_, piece)| piece.indices.len() / 3)
                    .sum();
                let mut triangles: Vec<[Vec3; 3]> = Vec::with_capacity(capacity);
                for (vertices, piece) in pieces.into_iter().zip(kind.mesh.pieces()) {
                    for triangle in piece.indices.chunks_exact(3) {
                        let corner = |slot: usize| {
                            vertices
                                .get(triangle[slot] as usize)
                                .map(|vertex| Vec3::from(vertex.position))
                        };
                        if let (Some(a), Some(b), Some(c)) = (corner(0), corner(1), corner(2)) {
                            triangles.push([a, b, c]);
                        }
                    }
                }
                let mut points = triangles.iter().flatten();
                let first = *points.next()?;
                let (low, high) = points.fold((first, first), |(low, high), &point| {
                    (low.min(point), high.max(point))
                });
                Some(PosedWorld {
                    triangles: Arc::from(triangles),
                    low: low.to_array(),
                    high: high.to_array(),
                })
            })
            .as_ref()
    }

    /// Осевой ящик всех мировых вершин позы, собранный один раз на кадр ([`Self::bounds_cache`]); `None` — вершин нет.
    pub(super) fn vertex_bounds(&self, kind: &Kind) -> Option<([f32; 3], [f32; 3])> {
        *self.bounds_cache.get_or_init(|| {
            let mut low = Vec3::splat(f32::INFINITY);
            let mut high = Vec3::splat(f32::NEG_INFINITY);
            let mut any = false;
            for piece in self.world_pieces(kind) {
                for vertex in piece {
                    let point = Vec3::from(vertex.position);
                    low = low.min(point);
                    high = high.max(point);
                    any = true;
                }
            }
            any.then(|| (low.to_array(), high.to_array()))
        })
    }

    /// Деформирует меш позой `pose` и кладёт мировые вершины в `pieces[].vertices` (`world = rotation * deformed + position`). Чистая работа над СВОИМ состоянием тела и общим только-для-чтения видом: годна для параллельного прохода.
    fn deform_world(&mut self, kind: &Kind, pose: &Pose) {
        kind.mesh.deform(pose, &self.binding, &mut self.deformed);
        for (piece_index, (kind_piece, instance_piece)) in
            kind.pieces.iter().zip(self.pieces.iter_mut()).enumerate()
        {
            let positions = self.deformed.piece(piece_index);
            let uvs = &kind.mesh.pieces()[piece_index].uvs;
            instance_piece.vertices.clear();
            for (position, uv) in positions.iter().zip(uvs) {
                let world = self.rotation * *position + self.position;
                instance_piece.vertices.push(SkinVertex {
                    position: world.to_array(),
                    uv: *uv,
                });
            }
            debug_assert_eq!(kind_piece.vertex_count, instance_piece.vertices.len());
        }
    }

    /// Заливает в общий буфер то, что [`Self::advance`] насчитал для РИСУЕМОГО тела: куски тела, затем предмета в руке. Зовётся в порядке тел, после параллельной части.
    pub(super) fn upload(&self, arena: &mut VertexArena) {
        if self.lazy.is_some() {
            return;
        }
        for piece in &self.pieces {
            arena.store(&piece.range, &piece.vertices);
        }
        if let Some(held) = self.held.as_ref().filter(|held| held.visible) {
            for piece in &held.pieces {
                arena.store(&piece.range, &piece.vertices);
            }
        }
    }

    /// Мировые вершины текущей позы по кускам тела: либо залитые `update`, либо (тело не рисовалось) посчитанные по требованию из `last_pose` ровно той же формулой и кэшированные до следующего `update`. До первого `update` — пустые куски, как раньше.
    pub(super) fn world_pieces<'a>(&'a self, kind: &Kind) -> Vec<&'a [SkinVertex]> {
        let (Some(lazy), Some(pose)) = (self.lazy.as_ref(), self.last_pose.as_ref()) else {
            return self
                .pieces
                .iter()
                .map(|piece| piece.vertices.as_slice())
                .collect();
        };
        let computed = self.lazy_cache.get_or_init(|| {
            let mut deformed = DeformedMesh::for_mesh(&kind.mesh);
            kind.mesh.deform(pose, &lazy.binding, &mut deformed);
            kind.pieces
                .iter()
                .enumerate()
                .map(|(piece_index, _)| {
                    let uvs = &kind.mesh.pieces()[piece_index].uvs;
                    deformed
                        .piece(piece_index)
                        .iter()
                        .zip(uvs)
                        .map(|(position, uv)| SkinVertex {
                            position: (lazy.rotation * *position + lazy.position).to_array(),
                            uv: *uv,
                        })
                        .collect()
                })
                .collect()
        });
        computed.iter().map(Vec::as_slice).collect()
    }

    /// Ставит удерживаемый предмет тела в кадр, для которого `update` его только что позировал («Held item» в модуле): `world = objWorld ∘ boneMatrix ∘ localPoint` из `sub_444CB0`, матрица кости — из ТОЙ ЖЕ смешанной позы, которой деформированы вершины тела. `pose` приходит аргументом, а не пересэмплируется: предмет по второй независимой позе отставал бы от руки или опережал её на кросс-фейд.
    ///
    /// `fill = false` (тело не рисуется): только решает `visible`, вершины предмета не пишутся и не заливаются. `gpu_skinning`: вместо вершин на процессоре готовятся строки кадра для видеокарты ([`HeldProp::fill_gpu_rows`]).
    pub(super) fn pose_held(
        &mut self,
        held_kind: Option<&Kind>,
        pose: &Pose,
        fill: bool,
        gpu_skinning: bool,
    ) {
        let (Some(held), Some(prop)) = (self.held.as_mut(), held_kind) else {
            return;
        };
        let Some(rest) = prop.rest.as_ref() else {
            return;
        };
        held.gpu_rows.clear();
        // `None` — у текущего клипа тела нет трека `Bip01 R Hand` (случай `mor_*`): в этом кадре ничего не рисуем, а не сваливаем предмет в origin.
        let Some(world) = attachment::held_item_world(self.object_world, pose) else {
            held.visible = false;
            return;
        };
        held.visible = true;
        held.world = world;
        if !fill {
            return;
        }
        if gpu_skinning {
            held.fill_gpu_rows(&world, prop.mesh.bone_count());
            return;
        }
        for (piece, local) in held.pieces.iter_mut().zip(rest) {
            piece.vertices.clear();
            for vertex in local {
                piece.vertices.push(SkinVertex {
                    position: world
                        .transform_point3(Vec3::from(vertex.position))
                        .to_array(),
                    uv: vertex.uv,
                });
            }
        }
    }
}

/// Длина смешивания в реальных секундах: `min(запрошенное, 0.9 * (end - start))`, где `end - start = длина клипа / anispeed` {ПСК sub_4566E0}: `a3 = (v7 - v6) * 0.9`, `v7 = start + clip[+76] / anispeed`. Домен ключей клипа (`Clip::blend_duration`) тут не годится: он не делится на `anispeed`.
fn real_blend_seconds(clip: &Clip, requested: f32, anispeed: f32) -> f32 {
    requested.min(crate::model::pose::BLEND_DURATION_CAP_FRACTION * clip.duration() / anispeed)
}
