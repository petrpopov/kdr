//! Входные описания прохода кожи: вершина, материал, виды, экземпляры, пулы стоек, ресурсы.

use super::*;

/// Перекрёстное затухание при СМЕНЕ СТОЙКИ, в секундах клипа — собственный литерал `0x3F000000` (`0.5f`), четвёртый аргумент `setAnimation` в `sub_449800`, считан с декомпиляции (`0x545FC0`). Это НЕ таблица [`idle::requested_blend_seconds`] по действиям: оригинал прошивает одну константу на любую смену стойки любого действия, и никакого переходного КЛИПА нет — вся анимация это полусекундное смешивание.
pub const STANCE_BLEND_SECONDS: f32 = 0.5;

/// Вершина деформированной сетки скин-тела. Позиция уже в мире (`Instance::update` применяет поворот и место тела); атрибута цвета нет (раздел «нет освещения» в доке модуля).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SkinVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
}

/// Соответствует `MaterialUniform` из `skin.wgsl`: `x` — порог альфа-теста, остальное добивка до минимума uniform в 16 байт (как `MaterialUniform` в `particles.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(super) struct MaterialUniform {
    pub(super) alpha_ref: [f32; 4],
}

/// Материал одного куска `.SKIN`, уже сведённый вызывающим к терминам GPU: модулю не нужно знать, как `blendfunc`/`alphaFunc` пишутся в `.shader`.
pub struct SkinMaterialSetup<'a> {
    /// Только для подписей GPU-объектов, чтобы сообщение валидации называло кусок, который человек найдёт в `Shaders.sys/units.shader`.
    pub name: &'a str,
    /// Базовая текстура куска, уже декодированная в RGBA8.
    pub texture: &'a DecodedTexture,
    /// Из `blendfunc` материала в ТОМ ЖЕ неразрешённом виде, по которому ключуются конвейеры стадий уровня (`crate::level::gpu::pipeline_blend`/`blend_state`). Не готовый `wgpu::BlendState`: [`SkinPass::create`] использует его как ключ дедупликации конвейеров (`BlendMode` — `Hash`/`Eq`, `wgpu::BlendState` — нет).
    pub blend: BlendMode,
    /// Порог `alphaFunc` в форме «оставить, когда `alpha > порог`».
    pub alpha_test: Option<f32>,
}

/// Один `super::gpu::CharacterKind`, сведённый к терминам GPU.
pub struct SkinKindSetup<'a> {
    pub mesh: Arc<SkinMesh>,
    /// Параллельно `mesh.pieces()`.
    pub materials: Vec<SkinMaterialSetup<'a>>,
}

/// Один `super::gpu::PlacedCharacterInstance`, сведённый к терминам GPU. Форма заморожена: тестовые фикстуры теней и мутаций собирают её литералом по полям, и добавление или переименование поля их ломает. `clip_pool` — пул действия по умолчанию (`Action::Stay` для всего, что строится через [`SkinPass::create_with_idle_pools`]; для простого [`SkinPass::create`] это «единственный пул» — док модуля).
pub struct SkinInstanceSetup {
    /// Индекс в срез `kinds`, переданный в [`SkinPass::create`].
    pub kind: usize,
    pub clip_pool: Arc<[Arc<Clip>]>,
    pub position: [f32; 3],
    pub facing_degrees: f32,
    pub rng_seed: u32,
}

/// [`SkinInstanceSetup`] плюс ОДИН дополнительный вход диспетчера простоя, которого там нет (док модуля): отдельный пул `Action::Lazy`. Отдельная аддитивная структура, а не новое поле [`SkinInstanceSetup`], именно чтобы та осталась замороженной.
pub struct IdleInstanceSetup {
    pub base: SkinInstanceSetup,
    /// Может быть пустым (док модуля): вид, у которого ячейка `Lazy` в данных пуста, в `Lazy` не входит и падает в `Stay`, а не выбирает из пустоты.
    pub lazy_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(SimpleStand, класс, Walk)` — в неё `Instance::request_action` переключается, пока единственный ходок `crate::level::scene::GameScene` (`ActiveMovement`) в [`crate::logic::movement::Progress::Walking`]. Может быть пустым; тело с пустым пулом падает в [`Action::Stay`] так же, как пустой `lazy_pool` для `Action::Lazy` (`Self::resolved_next_action`). На деле у ходящего тела пул не пуст: `crate::level::scene::start_move_to_cursor` не пускает идти тело, у которого `PopulationPlacement::walk_speed` равен `None`, а он выводится из непустоты ЭТОГО же пула (`crate::level::scene::load_population`).
    pub walk_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(SimpleStand, класс, Run)` — то же, что `walk_pool`, строкой ниже в матрице вида; входит, когда `crate::level::scene::PopulationPlacement::gait` ходока — `crate::logic::movepoints::Gait::Run` (таблица `crate::logic::movement::action_for`; оригинал выбирает строку маской, `8` для `Walk` и `0x100` для `Run`, `0x5476B0`). Может быть пустым и часто БЫВАЕТ: у 10 из 37 поставочных видов клипов `Run` нет вовсе, но тело с пустым пулом бегать и не может — такой случай отсекает `crate::logic::movepoints::can_run` при загрузке, так что откат в `Stay` ниже — страховка, не достижимый путь.
    pub run_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(SimpleStand, класс, Turn)` — в неё `Instance::request_action` переключается, пока ходок поворачивается на месте перед первым шагом ([`crate::logic::movement::Progress::Turning`]). Может быть пустым, откат в `Stay` как у `walk_pool`. В отличие от него на месте вызова ничем не ограничен, так что пустая ячейка `Turn` (на поставочном корпусе не встречалась, но структурно возможна) — реальный, а не страховочный путь.
    pub turn_pool: Arc<[Arc<Clip>]>,
    /// Ячейка `(SimpleStand, класс, Shoot)` — строка, которую играет `ShootActivity` при вскидывании оружия (код анимации `12`, дизассемблированная таблица `crate::logic::shoot_activity::anim_action`). Может быть пустой; тело с пустой ячейкой падает в `Stay`, как все пулы здесь.
    pub shoot_pool: Arc<[Arc<Clip>]>,
    /// Ячейка `(SimpleStand, класс, Shoot Recoil)` — САМ выстрел, код анимации `13`, играется один раз на пулю очереди.
    ///
    /// Отсутствие этого пула было видимым дефектом: порт его не запрашивал, стрелявшее тело стояло неподвижно, и игрок не видел, кто выстрелил.
    pub shoot_recoil_pool: Arc<[Arc<Clip>]>,
    /// Ранение (код анимации `4`, `crate::logic::shoot_activity::anim_action`): строка `Hurt` матрицы (`st_hurt_f/r/a_01..06` в данных). Клип, который повреждатель (`sub_584D60`) заказывает жертве ПОВЕРХ текущего движения, — «фигурка качается» (`GameScene::apply_bullet_arrival`). Может быть пустым: приседные блоки шипнутых видов несут `-`; пустой пул падает в `Stay`, как соседние.
    pub hurt_pool: Arc<[Arc<Clip>]>,
    /// Тяжёлое ранение (код анимации `7` → строка `Fall`, `f_st_fall`): тот же повреждатель при сумме физических слотов урона более 40 (`damage::hit_reaction`). Может быть пустым, как сосед.
    pub fall_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(стойка, класс, Death)` — строка, которую стратегия смерти играет ПОСЛЕДНИМ заказом анимации (`crate::level::scene::GameScene::lay_corpse`). Может быть пустой: в данных ячейки смерти у некоторых блоков стойки пусты (весь блок `Suit` несёт пустую строку, замерено); пустой пул падает в `Stay` как все здесь — записанная деградация, а не выдуманная строка.
    pub death_pool: Arc<[Arc<Clip>]>,
    /// Индекс в тот же срез `kinds`, что индексирует [`SkinInstanceSetup::kind`]: предмет, который тело держит в правой руке (раздел «Предмет в руке» дока модуля). `None` — пустые руки, неразрешимый предмет и каждое тело `tech.txt`.
    ///
    /// Предмет — обычный вид: тот же читатель `.SKIN`, тот же путь материала `units.shader`, тот же bind group и индексный буфер на `(вид, кусок)`; два тела с одним оружием и тело, чей скин оружия — чей-то скин тела, делят одну запись.
    pub held_kind: Option<usize>,
}

/// Пять пулов клипов ОДНОГО блока стойки `species/*.txt` — ровно пять из [`IdleInstanceSetup`], выделенные, чтобы живая смена стойки (`crate::level::scene::GameScene::set_stance`, `sub_545FC0` -> `sub_449800` оригинала) могла отдать телу целую другую СТРОКУ матрицы без перестройки тела.
///
/// Это и делает `sub_449800`: стойка лежит в `Person+336` и есть лишь индекс в матрицу клипов (`count[136*stance + 8*action + class]`, `clips[1360*stance + ...]`, `0x449800`); смена меняет, в какие клипы разрешается каждое действие, и ничего больше. У порта нет единой плоской матрицы — пул каждой ячейки разрешается и грузится при загрузке уровня, — поэтому «сменить индекс стойки» значит «подменить разрешённые пулы»: та же операция над теми же данными.
///
/// `stay` не пуст: это откат любого другого действия (`Instance::pool_for`), инвариант проверяет при сборке `crate::level::gpu::GpuError::EmptyClipPool`. Резолвер приседа в `crate::level::scene` держит его, падая на СТОЯЧИЙ пул `Stay` тела, когда вид оставляет весь блок `Sit` пустым (`civilian.txt`, замерено).
#[derive(Clone)]
pub struct StancePools {
    pub stay: Arc<[Arc<Clip>]>,
    pub lazy: Arc<[Arc<Clip>]>,
    pub walk: Arc<[Arc<Clip>]>,
    pub run: Arc<[Arc<Clip>]>,
    pub turn: Arc<[Arc<Clip>]>,
    /// Строка `Shoot` — см. [`IdleInstanceSetup::shoot_pool`].
    pub shoot: Arc<[Arc<Clip>]>,
    /// Строка `Shoot Recoil` — см. [`IdleInstanceSetup::shoot_recoil_pool`].
    pub shoot_recoil: Arc<[Arc<Clip>]>,
    /// Строка `Death` — см. [`IdleInstanceSetup::death_pool`]. Ячейка, из которой играет последний заказ стратегии смерти; в отличие от `stay` МОЖЕТ быть пустой (целые блоки стойки несут пустую `Death`), и пустая падает в `Stay` — записанная деградация, а не поведение оригинала (`Instance::resolved_next_action`).
    pub death: Arc<[Arc<Clip>]>,
    /// Ранения: строка `Hurt` ([`IdleInstanceSetup::hurt_pool`]). Может быть пустой (приседные блоки шипнутых видов несут `-`), откат в `Stay` — записанная деградация.
    pub hurt: Arc<[Arc<Clip>]>,
    /// Тяжёлое ранение: строка `Fall` ([`IdleInstanceSetup::fall_pool`]). Может быть пустой, как сосед.
    pub fall: Arc<[Arc<Clip>]>,
}

impl StancePools {
    /// ЯЧЕЙКА `[стойка][действие][класс]` этой строки — срез клипов, из которого `sub_44A000` берёт `аргумент % счёт` ([ДИЗ 0x44A107: mov edi, [ebx + eax*4 + 0x2b8]], счёт из таблицы по `this+0x2B8`). Читается стороной ЛОГИКИ (писатель [`PlayingAction`](crate::level::scene::PlayingAction) в `crate::level::scene::GameScene::note_action_played`), чтобы выбрать вариант ДО пуша кадра и нести его на записи: у оригинала `+0x160` пишет та же половина сущности, что заказала действие (`sub_448B40` → слот 29).
    ///
    /// Действиям без собственной ячейки порта (`Use`/`Knockout`/`Reload`/`AimShoot`/`AimShootRecoil` и самому `Stay`) отдаётся срез `Stay` — ЗЕРКАЛО защитного плеча `Instance::pool_for`, чтобы читатели с двух сторон не разошлись: выбранный здесь вариант обязан лежать в том же срезе, из которого его играет экземпляр. Ранения (`Hurt`/`Fall`) ячейку ИМЕЮТ.
    #[must_use]
    pub fn cell(&self, action: Action) -> &[Arc<Clip>] {
        match action {
            Action::Lazy => &self.lazy,
            Action::Walk => &self.walk,
            Action::Run => &self.run,
            Action::Turn => &self.turn,
            Action::Shoot => &self.shoot,
            Action::ShootRecoil => &self.shoot_recoil,
            Action::Death => &self.death,
            Action::Hurt => &self.hurt,
            Action::Fall => &self.fall,
            _ => &self.stay,
        }
    }
}

/// Настройки стороны GPU, с которыми строится [`SkinPass`].
pub struct SkinPassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
}

/// Всё нужное для постройки НОВОГО вида лежащего предмета уже ПОСЛЕ `create`. Скины предметов заводятся лениво, во время игры (дроп с трупа рождает `ScatteredItem`, `{ДИЗ 0x40F350}` — там скин грузится при создании), поэтому конвейер обязан пережить собственный конструктор.
pub(super) struct SkinResources {
    /// Ресурсы скиннинга на видеокарте; `None` при `KDR_CPU_SKIN=1` на сборке.
    pub(super) gpu: Option<GpuSkinResources>,
    pub(super) shader: Arc<wgpu::ShaderModule>,
    pub(super) pipeline_layout: Arc<wgpu::PipelineLayout>,
    pub(super) material_layout: Arc<wgpu::BindGroupLayout>,
    pub(super) sampler: Arc<wgpu::Sampler>,
    pub(super) color_format: wgpu::TextureFormat,
    pub(super) depth_format: wgpu::TextureFormat,
}

/// Сводка одного тела прохода для снимка сцены ([`SkinPass::character_snapshot`]).
#[derive(Clone, Debug)]
pub struct CharacterSnapshot {
    /// Индекс вида в [`SkinPass::kinds`] (облик).
    pub kind: usize,
    pub action: Action,
    /// Номер клипа внутри строки действия.
    pub clip: usize,
    /// Время играющего клипа в его собственном домене (уже умножено на `anispeed`).
    pub clip_time: f32,
    /// Длина клипа в том же домене; `None` — клипа нет.
    pub clip_duration: Option<f32>,
    pub position: Vec3,
    pub facing_degrees: f32,
    /// Мировой ящик деформированной позы; `None` до первого `update`.
    pub aabb: Option<(Vec3, Vec3)>,
    pub held_visible: bool,
}
