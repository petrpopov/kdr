//! Материалы подготовленного уровня: гало, сетка, тени, частицы, кожа, расставленные предметы, виды персонажей.

use super::*;

/// Шипнутый материал `halo`, сведённый к нужному проходу ореолов.
#[derive(Debug, Clone, PartialEq)]
pub struct HaloMaterial {
    pub texture: Arc<DecodedTexture>,
    pub blend: BlendMode,
}

/// Один из четырёх материалов тактической гекс-накладки: `joint_grid`/`path_grid`/`land_grid`/`front_grid`, все в ТОМ ЖЕ `Shaders.sys/effects.shader`, что [`HaloMaterial`] и [`ParticleMaterial`] (`level/grid_pass.rs`). Все шипнутые — `blendfunc blend` без `rgbGen`, поэтому остаётся одно поле `blend`.
#[derive(Debug, Clone, PartialEq)]
pub struct GridLayerMaterial {
    pub texture: DecodedTexture,
    pub blend: BlendMode,
}

/// Весь набор материалов гекс-накладки уровня — слот на слой, `None`, когда материал или текстура слоя не разрешились (уровень рисуется без этого слоя — терпимый контракт, как у [`HaloMaterial`]/[`ParticleMaterial`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GridMaterials {
    pub path: Option<GridLayerMaterial>,
    pub front: Option<GridLayerMaterial>,
    pub joint: Option<GridLayerMaterial>,
    pub land: Option<GridLayerMaterial>,
    /// `purewhite` (`shaders.sys/shaders.shader`, НЕ effects.shader) — белые контуры зон видимости `sub_443FA0`; отдельный слот того же прохода меток.
    pub contour: Option<GridLayerMaterial>,
}

impl GridMaterials {
    #[must_use]
    pub(super) fn is_empty(&self) -> bool {
        self.path.is_none()
            && self.front.is_none()
            && self.joint.is_none()
            && self.land.is_none()
            && self.contour.is_none()
    }

    /// Четыре слоя в порядке СЛОТОВ `super::grid_pass` (`SLOT_PATH`, `SLOT_FRONT`, `SLOT_JOINT`, `SLOT_LAND`) с шейдерным именем слоя — ЕДИНСТВЕННОЕ место, где соответствие индекс слота <-> поле записано для стороны МАТЕРИАЛОВ, зеркало [`GridOverlayLayers::slots`] у содержимого. `GpuLevel::create` идёт через него, а не пишет `layers[SLOT_PATH] = ...; layers[SLOT_FRONT] = ...` четырежды: ревью нашло три НЕЗАЩИЩЁННЫЕ копии одного соответствия (этот метод, прежнее тело `GpuLevel::create` и литерал массива `GridPass::update`), где перестановка двух строк в любой молча рисовала бы текстуру `front` на гексах `path` без падения теста.
    pub(super) fn slots(&self) -> [(&Option<GridLayerMaterial>, &'static str); 4] {
        let mut slots: [(&Option<GridLayerMaterial>, &'static str); 4] = [
            (&self.path, "path_grid"),
            (&self.path, "path_grid"),
            (&self.path, "path_grid"),
            (&self.path, "path_grid"),
        ];
        slots[SLOT_PATH] = (&self.path, "path_grid");
        slots[SLOT_FRONT] = (&self.front, "front_grid");
        slots[SLOT_JOINT] = (&self.joint, "joint_grid");
        slots[SLOT_LAND] = (&self.land, "land_grid");
        slots
    }
}

/// Шипнутый материал `person_complex_shadow` (`level/shadow_pass.rs`), сведённый к нужному [`super::shadow_pass::ShadowPass`](crate::level::shadow_pass::ShadowPass) — только его blend: шипнутая стадия называет заглушку `_absent_`, а `ComplexShadow` сам растеризует силуэт тела при каждой перестройке, а не сэмплирует шипнутый спрайт.
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowMaterial {
    pub blend: BlendMode,
    /// `system.video.shadowrate` ([`crate::core::config::VideoConfig::shadow_rate`]) — здесь, а не отдельным полем [`PreparedLevel`]: потребляется только вместе с этим материалом, тем единственным проходом, ради которого материал существует.
    pub shadow_rate: f32,
    /// `textures.sys/simpleshadow.tga` — пятно `SimpleShadow` (`sub_4516E0`: `system.video.shadowquality == 1`). Читается только при качестве `1`, иначе `None`; квадрат ([`ShadowPass::set_simple_texture`](crate::level::shadow_pass::ShadowPass::set_simple_texture)).
    pub simple_texture: Option<DecodedTexture>,
}

/// Одна расставленная система частиц и материал, которым рисуются её спрайты.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedParticles {
    /// Имя системы в `3DEffects.txt` (`small_flame`, `firefly`, ...) — для диагностики и вывода капчура; симуляции не нужно.
    pub system_name: String,
    pub system: ParticleSystem,
    /// Индекс в [`PreparedLevel::particle_materials`], проверяется [`PreparedLevel::validate`].
    pub material: usize,
}

/// Один материал частиц из `Shaders.sys/effects.shader`, сведённый к нужному спрайтовому проходу. Пять шипнутых различаются по всем трём полям, ни одно допущение недопустимо: `fire` — `src_alpha one` над `rgbGen vertex`, `fire_fly` — `add`, `heavy_smoke`/`vapour` — обычный `blend` с `alphaGen vertex`, `smoke` добавляет сверху `alphafunc gt0`.
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleMaterial {
    /// Имя материала в файле шейдеров — чтобы рендерер ключевал пайплайны чем-то стабильным, а диагностика называла материал.
    pub name: String,
    pub texture: Arc<DecodedTexture>,
    pub blend: BlendMode,
    /// Порог отбрасывания `alphaFunc` в той же форме «оставить при `alpha > threshold`», что [`MaterialState::alpha_test`]; шипнут только у `smoke`.
    pub alpha_test: Option<f32>,
    /// Как текстурная стадия сочетает цвет текстуры с цветом вершины и во что преобразует UV.
    pub stage: ParticleStage,
}

/// Текстурная стадия материала частицы: что оригинал ставит в D3D-стадию 0 (`sub_4B4CF0`, `sub_4B3C80`).
///
/// `COLOROP` = MODULATE (текстура × DIFFUSE вершины) только при `rgbGen`, иначе SELECTARG1 (один цвет текстуры, цвет вершины ИГНОРИРУЕТСЯ); `ALPHAOP` — так же от `alphaGen`. {ПСК sub_4B4CF0}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParticleStage {
    pub rgb_gen: RgbGen,
    pub alpha_gen: AlphaGen,
    /// Цепочка `tcMod` по порядку источника (`scale`/`rotate`/`scroll`).
    pub tcmod: Vec<TcModEntry>,
}

/// Что стадия частицы отдаёт шейдеру на кадре `clock_seconds`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleStageFrame {
    /// `[использовать цвет вершины в RGB, ... в альфе, 0, 0]`.
    pub vertex_flags: [f32; 4],
    /// Постоянный множитель цвета: серый `rgbGen wave` и альфа `alphaGen wave`.
    pub color_multiplier: [f32; 4],
    /// Матрица преобразования UV (`tcMod`).
    pub tex_transform: [f32; 16],
}

impl ParticleStage {
    /// Зависит ли результат [`Self::frame`] от времени.
    #[must_use]
    pub fn is_animated(&self) -> bool {
        matches!(self.rgb_gen, RgbGen::Wave(_))
            || matches!(self.alpha_gen, AlphaGen::Wave(_))
            || self.tcmod.iter().any(TcModEntry::is_dynamic)
    }

    /// Вычисляет покадровые величины стадии.
    #[must_use]
    pub fn frame(&self, clock_seconds: f32) -> ParticleStageFrame {
        let mut color_multiplier = [1.0_f32; 4];
        let mut vertex_flags = [0.0_f32; 4];
        match self.rgb_gen {
            RgbGen::Vertex => vertex_flags[0] = 1.0,
            RgbGen::Wave(spec) => {
                let grey =
                    quantize_wave_byte(wave::evaluate(spec.func, spec.params, clock_seconds));
                color_multiplier[..3].fill(grey);
            }
            RgbGen::None => {}
        }
        match self.alpha_gen {
            AlphaGen::Vertex => vertex_flags[1] = 1.0,
            AlphaGen::Wave(spec) => {
                color_multiplier[3] =
                    quantize_wave_byte(wave::evaluate(spec.func, spec.params, clock_seconds));
            }
            AlphaGen::None => {}
        }
        ParticleStageFrame {
            vertex_flags,
            color_multiplier,
            tex_transform: tex_transform_matrix(&self.tcmod, clock_seconds),
        }
    }
}

/// Материал одного куска `.SKIN`, сведённый к нужному `super::skin_pass::SkinPass`: только базовая стадия (`ShaderDef::base_material`/`material_state`, разрешается по `Shaders.sys/units.shader`); этап намеренно не рисует стадию `$lightmap` для персонажа (UV лайтмапа нет, и атлас уровня был бы не тем светом) и стадию `tcGen reflection` (стеклянная панель `hacker_glass_shad`).
#[derive(Debug, Clone, PartialEq)]
pub struct SkinPieceMaterial {
    /// Индекс в [`PreparedLevel::textures`] — тот же дедуплицированный пул, в который индексируют draw'ы уровня ([`PreparedLevel::with_characters`]), а не собственная копия: несколько тел с одним [`CharacterKind`] или скин, чьи куски делят один файл текстуры, держат не более одной копии байт текстуры **на CPU**.
    ///
    /// Это про память хоста. На GPU `super::skin_pass::KindPiece::create` зовёт `create_texture` + `write_texture` по разу на пару `(kind, piece)`, поэтому два куска с ОДНИМ индексом всё равно грузят две копии. Сегодня это бесплатно (на всех 31 шипнутом уровне пары `(kind, piece)` держимых предметов дают столько РАЗЛИЧНЫХ индексов текстур, сколько пар: 149 пар по корпусу, повторов нет), но это свойство данных, а не дизайна: скин, чьи куски делили бы текстуру, заплатил бы дважды.
    pub texture: usize,
    pub blend: BlendMode,
    /// Порог отбрасывания `alphaFunc`, та же конвенция, что [`ParticleMaterial::alpha_test`].
    pub alpha_test: Option<f32>,
}

/// Один различный набор skin+материал, нужный населению уровня. Несколько [`PlacedCharacterInstance`] индексируют ОДИН [`CharacterKind`], если делят скин (`crate::level::scene::load_population` дедуплицирует по нормализованному пути скина) — отсюда [`GpuLevel`] строит один пайплайн/bind-group/индексный буфер на ВИД, а не на тело. В отличие от [`PreparedDraw`] это не предтесселированная геометрия: позиции вершин [`Self::mesh`] — аккумулятор ([`SkinMesh`]), перестраиваемый каждый кадр `super::skin_pass::SkinPass` по клипу, который играет данный экземпляр; структура несёт ВХОДЫ покадровой деформации, не её выход.
#[derive(Clone, Debug, PartialEq)]
pub struct CharacterKind {
    pub mesh: Arc<SkinMesh>,
    /// Параллельно `mesh.pieces()`, тот же порядок и длина ([`PreparedLevel::validate`] проверяет).
    pub materials: Vec<SkinPieceMaterial>,
}

/// Материал куска скина ЛЕЖАЩЕГО ПРЕДМЕТА — как [`SkinPieceMaterial`], но текстура несёт СВОИ байты (`Arc`), а не индекс в пуле уровня: скины предметов заводятся лениво во время игры (дроп с трупа), в неизменяемый слепок [`PreparedLevel`] их не положить.
#[derive(Clone, Debug)]
pub struct ScatteredItemMaterial {
    /// Имя материала куска — только для подписи GPU-объектов и диагностики.
    pub name: String,
    pub texture: Arc<DecodedTexture>,
    pub blend: BlendMode,
    pub alpha_test: Option<f32>,
}

/// Один вид лежащего предмета — скин `Animations/skins/items/<item_model>.skin` (`{ДИЗ 0x40F350}`: ScatteredItem::ctor грузит его тем же загрузчиком `sub_43BF40`, что проп в руке; скелет `Animations/anims/items/item.skel` общий, промах — запасной `What_is.skin`). Предметы на шипнутых скинах однотонные, геометрия — rest-позиции меша под одной матрицей, как у пропа в руке; отдельного скининга нет.
#[derive(Clone)]
pub struct ScatteredItemKind {
    /// Ключ дедупликации — разрешённый логический путь скина в нижнем регистре.
    pub key: String,
    pub mesh: Arc<SkinMesh>,
    /// Параллельно `mesh.pieces()`, тот же порядок и длина.
    pub materials: Vec<ScatteredItemMaterial>,
}

impl PartialEq for ScatteredItemKind {
    /// По ключу: одна и та же цель — не перестраивать GPU-ресурсы дважды.
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl std::fmt::Debug for ScatteredItemKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScatteredItemKind")
            .field("key", &self.key)
            .field("pieces", &self.mesh.pieces().len())
            .finish_non_exhaustive()
    }
}

/// ОДНА нарисованная модель лежащего предмета этого кадра — копия оригинального `ScatteredItem` (`+0x08..+0x18`, `{ДИЗ 0x40F350..0x40F632}`): позиция (z посажен на «пол + 0.1»), случайный поворот `rand01()*100` и случайный масштаб `1.0 + rand01()` (оба броска — ГПСЧ сцены при первом рисовании предмета; у оригинала те же формулы на CRT `rand()`, значения расходятся бросок в бросок). Смысл полей `+0x14`/`+0x18` («поворот», «масштаб») — {ВЫВ} разведки: формулы сняты дизассемблером, потребитель полей не найден (UNRESOLVED аудита); других float-полей у `ScatteredItem` нет.
#[derive(Clone, Debug, PartialEq)]
pub struct ScatteredItemDraw {
    /// Ключ вида ([`ScatteredItemKind::key`]); вид, которого в кадре нет, рисуется первым появившимся (сцена разрешает ключи в виды до пуша).
    pub kind: String,
    pub position: [f32; 3],
    pub rotation_degrees: f32,
    /// Наклон летящего обломка вокруг мировой Y (тангаж) и мировой X (крен), градусы, как [`Self::rotation_degrees`]. Лежащие несут нули и рисуются прежней матрицей `T·Rz·S`; обломок в полёте кувыркается по всем трём осям (`T·Rz·Ry·Rx·S`, [`super::skin_pass::SkinPass::set_scattered_items`](crate::level::skin_pass::SkinPass::set_scattered_items)).
    pub tilt_y_degrees: f32,
    pub tilt_x_degrees: f32,
    pub scale: f32,
    /// Готовый базис модели — столбцы образов локальных X, Y, Z в мире; задан — заменяет поворот из
    /// углов (`T·B·S`). Нужен летящей модели-трассеру: её матрицу оригинал строит из направления
    /// полёта, а не из углов (`ModelTracerSystem`, {ДИЗ 0x4DD7B8..0x4DD94C}). У предметов и обломков `None`.
    pub basis: Option<[[f32; 3]; 3]>,
}

/// Одно расставленное анимированное тело: запись результата `crate::logic::spawn_runtime::populate`, разрешённая в рисуемый скин/пул клипов `crate::level::scene::load_population`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedCharacterInstance {
    /// Индекс в [`PreparedLevel::character_kinds`].
    pub kind: usize,
    /// Ячейка тела `(SimpleStand, Freehands, Stay)` — действие покоя по умолчанию («Idle dispatch» в `crate::level::skin_pass`). Один клип выбирается равномерно случайно при создании тела и снова при каждом окончании играющего (`sub_44A000`); не пуст: [`PreparedLevel::validate`] отвергает экземпляр без чего играть (`crate::level::scene::load_population` при пустой ячейке `Stay` вида сперва падает в [`Self::lazy_clip_pool`]).
    pub clip_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(SimpleStand, Freehands, Lazy)` — редкое топтание, в которое переключает жребий `Stay -> Lazy` у `crate::logic::idle::dispatch`. Может быть пуста (у вида пустая ячейка `Lazy`); в отличие от [`Self::clip_pool`] непустота не проверяется: тело, не топчущееся никогда, вполне играбельно.
    pub lazy_clip_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(SimpleStand, class, Walk)` — в неё переключается живой ходок (`ActiveMovement` в `crate::level::scene::GameScene`), пока тело идёт по маршруту (`crate::level::skin_pass::Instance::request_action`). Может быть пуста — контракт «не выдумывается, просто не входим» как у [`Self::lazy_clip_pool`]: пустой пул до идущего тела на практике не доходит (`crate::level::scene::load_population` не начинает ходьбу без непустого, `crate::level::skin_pass::IdleInstanceSetup::walk_pool`).
    pub walk_clip_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(SimpleStand, class, Run)` — строка, которую ходок играет вместо [`Self::walk_clip_pool`], пока `crate::level::scene::PopulationPlacement::gait` — `crate::logic::movepoints::Gait::Run`. Часто пуста (у 10 из 37 шипнутых видов нет клипов `Run` вовсе, колонки `Autocannon`/`Rocket` пусты почти у всех, у кого они есть); тело с пустым пулом вообще не может перейти в `Gait::Run` (`crate::logic::movepoints::can_run`): пустой пул и бег взаимоисключающи по построению, а не по случайности.
    pub run_clip_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(SimpleStand, class, Turn)` — в неё переключается тот же ходок, поворачиваясь на месте до первого шага; может быть пуста, запасной вариант `Stay`, как [`Self::walk_clip_pool`].
    pub turn_clip_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(SimpleStand, class, Shoot)` — строка, которую `ShootActivity` играет, когда оружие поднимается (анимкод `12`); запасной вариант `Stay`, как [`Self::walk_clip_pool`].
    pub shoot_clip_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(SimpleStand, class, Shoot Recoil)` — САМ ВЫСТРЕЛ, анимкод `13`, раз на пулю. Раньше порт его не просил, поэтому стреляющее тело на экране не двигалось.
    pub shoot_recoil_clip_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(stance, class, Hurt)` — строка, которую повредитель (`sub_584D60`) заказывает ПОВЕРХ текущего движения, когда пуля попала и тело выжило (анимкод `4`, клип «фигурка качается»). Может быть пуста, запасной вариант `Stay`, как у всех пулов выше; у присевших блоков шипнутых видов `-`.
    pub hurt_clip_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(stance, class, Fall)` — анимкод `7`, ответ того же повредителя при суммарном физическом уроне больше 40 (`damage::hit_reaction`); может быть пуста, как соседка.
    pub fall_clip_pool: Arc<[Arc<Clip>]>,
    /// Ячейка тела `(stance, class, Death)` — строка, которую стратегия смерти играет последним приказом анимации тела (анимкод `3`, `crate::logic::shoot_activity::ANIM_DEATH`). Может быть пуста, запасной вариант `Stay`, как у всех пулов выше; что значит запасной вариант для трупа.
    pub death_clip_pool: Arc<[Arc<Clip>]>,
    /// Мировое размещение, копия `Grid::hexes[hex].center`.
    pub position: [f32; 3],
    /// Поворот вокруг мировой `+Z` в ГРАДУСАХ — ХРАНИМЫЙ курс тела (инвариант [`crate::logic::facing`], `sub_449660`: мировая матрица буквально `RotZ(stored)`, её и питает это поле), копия `crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`: «час» шипнутой ячейки `direction` переведён обратно при ТОКЕНИЗАЦИИ, где это делает оригинал (`sub_54A140`, `-(h + 6) * 30`, дизассемблер — НЕ «час на 30», как считал порт раньше). Куда тело СМОТРИТ — [`crate::logic::facing::forward`] этого угла, четверть оборота от него; ничто, выводящее направление из поля, не должно писать эту четверть оборота вручную.
    pub facing_degrees: f32,
    /// Детерминированное зерно тела для перевыборов [`Self::clip_pool`] (`crate::logic::rng::Lehmer`): берётся один раз при расстановке из ТОГО ЖЕ потока, что поместил тело, чтобы капчур/тест воспроизводили, какой клип играет, без переигрывания всей последовательности ГСЧ спавна.
    pub rng_seed: u32,
    /// Индекс в [`PreparedLevel::character_kinds`], называющий проп в правой руке тела: `skin_logical` из `crate::logic::hold::held_item`, разрешённый тем же путём `resolve_character_kind` (и той же дедупликацией), что скин тела, — потому индексирует тот же список и требует того же смещения в [`PreparedLevel::with_characters`]/[`PreparedLevel::merge`].
    ///
    /// `None` для пустых рук, для ячейки `hands`, которую ничто не разрешило, и для каждого тела `tech.txt`. Последнее — РЕШЕНИЕ `crate::level::scene::resolve_vehicle_body`, а не свойство данных: `PlacedCharacter` несёт все семь слотов снаряжения при любой секции, и строка спавна может вооружить технику, хотя в `tech.txt` нет колонок `hold_type`/`hold_model`, откуда нарисовать. Ни одна шипнутая строка не вооружает (замер: 0 из 194 тел техники по 31 таблице несёт что-то в любом слоте); такая теперь диагностируется, а не молча игнорируется (`scene::ignored_vehicle_item_slots`).
    pub held_kind: Option<usize>,
}

/// Материал одного куска [`CharacterKind`] до дедупликации текстур — вход вызывающего, который [`PreparedLevel::with_characters`] сворачивает в общий пул текстур; форма `(texture_key, DecodedTexture, ..)`, которую принимает [`PreparedLevel::from_pieces`] для геометрии уровня.
#[derive(Clone)]
pub struct CharacterKindMaterialInput {
    /// Сырой (ещё не нормализованный) логический путь текстуры, как прочитан из `Shaders.sys/units.shader`.
    pub texture_key: String,
    /// Общий `Arc` из кеша запуска: куски разных видов и разные загрузки делят одни пиксели.
    pub texture: Arc<DecodedTexture>,
    pub blend: BlendMode,
    pub alpha_test: Option<f32>,
}

/// [`CharacterKind`] до дедупликации текстур ([`PreparedLevel::with_characters`]).
pub struct CharacterKindInput {
    pub mesh: Arc<SkinMesh>,
    /// Параллельно `mesh.pieces()`.
    pub materials: Vec<CharacterKindMaterialInput>,
}
