//! Типы подготовленного уровня: цвета, вершина, этажи, стадии, `PreparedDraw`, `PreparedLevel`.

use super::*;

/// Сколько спрайтов на КАЖДЫЙ материал резервирует проход событийных эффектов. Крупнейшая шипнутая система взрыва — `MaxPartNum=50 * density + 10` = 60 частиц; 2048 спрайтов = 12288 вершин по 36 байт = 442 КБ на материал (в `3DEffects.txt` ровно 7 материалов). Живых эффектов менеджер НЕ ограничивает (как оригинал), поэтому при насыщенной сцене пул — единственный ресурсный предел, переполнение обрезает ТОЛЬКО спрайты кадра (`ParticlePass::update`), не трогая логическое время попадания/огня.
pub(super) const EVENT_SPRITE_RESERVE: usize = 8192;

/// Тёмно-синий фон очистки. Раньше основной проход писал в `Rgba8UnormSrgb`, и компоненты `wgpu::LoadOp::Clear` читались как ЛИНЕЙНЫЕ и кодировались в гамму при записи: `7/11/19` давали байты гаммы ~`46/59/77`. Теперь проход пишет сразу в гамма-кодированные байты ([`LEVEL_COLOR_FORMAT`] не sRGB, решение о пространстве смешивания), значение очистки — и есть сохранённый байт; здесь та же ранее неявная тройка, чтобы фон не сдвинулся побочным эффектом смены формата.
pub(super) const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 46.0 / 255.0,
    g: 59.0 / 255.0,
    b: 77.0 / 255.0,
    a: 1.0,
};

/// Цвет очистки устройства слотом 15 `HiddenMovementScreen`: `dwColor = 0` (`sub_474CC0`, `crate::logic::hidden_movement_screen`). Чёрный одинаков в обеих кодировках (в отличие от [`CLEAR_COLOR`]); альфа `1.0` — порт показывает кадр уровня НЕПРОЗРАЧНЫМ.
pub(super) const CURTAIN_COLOR: wgpu::Color = wgpu::Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// Формат промежуточной цели уровня: не sRGB, гамма-кодированный цвет, как 8-битное смешивание D3D7 оригинала. Все пайплайны основного прохода целят в него независимо от `frame.format`; разницу снимает финальный blit [`GpuLevel::render`].
pub(super) const LEVEL_COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Чередующаяся геометрия непрозрачного пайплайна базовой текстуры.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GpuVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// Набор UV лайтмапы; нули, если у куска его нет.
    pub lm_uv: [f32; 2],
    /// Объектная нормаль вершины; нужна только `tcGen reflection` (`reflection.wgsl`). И `general/basis` (`basis.rs` `BasisVertex::normal`), и каждый кусок `MASCEV04` несут её для 100 % вершин (замер по 32 картам: 5750/5750 shared-mesh, 1574/1574 static-mesh), запасное `[0, 0, 1]` — защитное.
    pub normal: [f32; 3],
}

/// К какому этажу относится геометрия draw'а. `general/basis` метит грани индексом этажа в поле `+12` (`basis.rs` `BasisFace::flags`; реально `{1, 2}` на 32 картах). Расставленные статические объекты и shared-mesh экземпляры метки не несут (оригинал грузит их из отдельного поэтажного поддерева, номер этажа для рисования не читает), поэтому `Unassigned`, а не молчаливый этаж по умолчанию: рисуются всегда, независимо от [`FloorVisibility`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Floor {
    /// Сырое `+12` грани `general/basis`, как есть. Не замкнутый `{1, 2}`: моды могут нести иное, оно получает свою корзину и свой переключаемый draw.
    Numbered(u32),
    /// Нет метки этажа (расставленные объекты, shared-mesh экземпляры и запасной путь `transient/floors` при уровне без секции `general/basis`).
    Unassigned,
    /// Skybox-куб уровня (`level/skybox.rs`): как [`Self::Unassigned`] рисуется всегда, но [`GpuLevel`] каждый кадр пере-центрирует его на ТЕКУЩУЮ камеру (а не берёт [`PreparedDraw::model`], запечённую при подготовке) и не даёт писать глубину ([`GpuLevel::render`], `pipeline_key_for_stage`). Recon (`recon/MULTIPASS-AND-SKY.md` Q4): шесть граней — не данные файла уровня: `kdgame.exe` безусловно конструирует `LongShot` (`env/front|back|left|right|up|down`) внутри каждого `PoLGameLevel`. ОТСТУПЛЕНИЕ: следование за камерой — реконструкция порта по «классической» конвенции дальнего фона, не восстановленный путь оригинала (точное центрирование/протяжённость/глубина не выяснены).
    Sky,
}

/// Видимость этажей во время работы: какие [`Floor::Numbered`] отправляет [`GpuLevel::render`] в кадр ([`Floor::Unassigned`] рисуются всегда). Переключается клавишей в сцене (`crates/kdgame/src/level/scene.rs`); показ крыши по зуму у оригинала порт не воспроизводит (решение по продукту).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FloorVisibility {
    /// Рисуются все этажи — то, на что переключает `Home`.
    All,
    /// Рисуется только наименьший этаж уровня плюс все [`Floor::Unassigned`] — «крыша снята» оригинала.
    ///
    /// Это умолчание, уровень и правда так открывается: состояние — глобальный байт `byte_70C048` в BSS-хвосте `.data`, обнуляемый загрузчиком PE; хвост загрузчика уровня (`sub_41EF70` на `0x41FD44`) только ЧИТАЕТ: `floor_limit = (byte != 0) + 1`. Инициализатора нет: скан образа по литералу даёт шесть ссылок, прямой писатель — `sub_420A40` (слот 76 `PoLGameLevel`): с клавиши `Home` и из `PoL::CamSplineAct` (`sub_631F90`/`sub_632150`, вызов через таблицу методов — граф вызовов его не видит). Ноль — стартовое состояние, ноль = только нижний этаж.
    ///
    /// ОТСТУПЛЕНИЕ: у оригинала байт — на ПРОЦЕСС и переживает смену уровня, порт пересобирает сцену на уровень и сбрасывает к умолчанию.
    #[default]
    GroundOnly,
}

/// Что сэмплирует один [`PreparedStage`]: именованную текстуру (индекс [`PreparedLevel::textures`]) или общий запечённый атлас лайтмапов (`$lightmap` — обычная стадия, не особый пайплайн). Bind group каждой текстуры несёт view/sampler атласа независимо от текстуры, поэтому стадия [`Self::Lightmap`] берёт любой валидный индекс (`GpuLevel` берёт первичную текстуру draw'а).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageSource {
    Texture(usize),
    Lightmap,
}

/// Одна разрешённая рисуемая стадия [`PreparedDraw`]: всё, что нужно [`GpuLevel`] для ключа пайплайна и покадрового uniform. Отражает [`crate::level::shader::RenderStage`] с текстурой, разрешённой в [`StageSource`], и для каждой стадии после первой с уже выключенным `depth_write` (правило многопроходности: нужна позиция стадии в списке, фиксированная один раз, а не покадровое решение GPU).
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedStage {
    pub source: StageSource,
    pub blend: BlendMode,
    pub uv_scale: [f32; 2],
    pub alpha_test: Option<f32>,
    pub depth_write: bool,
    pub depth_equal: bool,
    /// `clampmap` (clamp-to-edge) вместо `map` (repeat); для стадии [`StageSource::Lightmap`] не значима (всегда `false`: у атласа свой clamp-сэмплер).
    pub clamp: bool,
    /// `tcGen reflection`: стадия сэмплирует view-space UV отражения (`reflection.wgsl`) вместо вершинного. В шипнутом корпусе не бывает вместе с [`StageSource::Lightmap`] (`SHADER-CORPUS-CENSUS.md` §4/§5) или `clamp`.
    pub reflection: bool,
    /// `nomipmap`: грузить один уровень mip вместо цепочки для текстуры [`Self::source`]; для [`StageSource::Lightmap`] не значима (атлас всегда один уровень). Если две стадии уровня расходятся по этому полю для ОДНОЙ текстуры, `GpuLevel::create` решает «любой потребитель говорит `nomipmap`» (код загрузки текстур).
    pub no_mipmap: bool,
    /// `rgbGen` (recon `ANIMATION-AND-COLOR.md` Q1/Q2). [`RgbGen::Wave`] считается на CPU раз на draw на кадр ([`GpuLevel::render`]) в `DrawUniform::color_multiplier`; [`RgbGen::Vertex`] рисуется как [`RgbGen::None`] (замер поля `+24` `general/basis` не подтвердил подключение к настоящему вершинному цвету).
    pub rgb_gen: RgbGen,
    /// `alphaGen`; см. [`Self::rgb_gen`].
    pub alpha_gen: AlphaGen,
    /// Вся цепочка `tcMod` по порядку источника ([`TcModEntry`]); на CPU собирается в матрицу преобразования текстуры — один раз, если в ней только `scale`, иначе раз на draw на кадр. Пусто (тождество) у стадии без `tcMod`. [`Self::uv_scale`] рисованием не читается.
    pub tcmod: Vec<TcModEntry>,
    /// Литерал `zbias` как есть (recon Q4); входит в `PipelineKey` как состояние depth-bias; отображение порта — `depth_bias_for`.
    pub zbias: Option<i32>,
    /// Какой набор UV вершины читает стадия ([`StageUvSet`]): второй — у слоя с картой, который оригинал складывает на вторую стадию устройства. Для `$lightmap` и отражения не значимо (свои шейдеры).
    pub uv_set: StageUvSet,
    /// Слой, который рисуется В ТОМ ЖЕ проходе на второй текстурной стадии устройства ([`SecondLayer`]); `None` — проход одной текстуры.
    pub second: Option<SecondLayer>,
    /// YOLO «современное стекло» ([`super::modern_glass`]): `> 0` — стадия `tcGen reflection` умножает цвет на коэффициент Френеля (слабо в лоб, сильно по краю), величина — усиление; `0.0` (все данные оригинала) — шейдер отражения не меняется ни на бит.
    pub reflection_fresnel: f32,
}

/// Слой, сложенный с предыдущей стадией в один проход (`sub_4B36B0` → `sub_4B4980`): его цвет смешивается с цветом первой стадии операцией [`SecondUnitOp`], альфы перемножаются, а проверку альфы, смешивание с кадром и глубину проход берёт у первой стадии ({ДИЗ} док [`SecondUnitOp`]).
///
/// Порт складывает в один проход не каждый такой слой, а только те, где отдельный проход дал бы другой кадр: первая стадия смешивается с кадром или проверяет альфу. {ВЫВ} При непрозрачной первой стадии без проверки альфы отдельный проход слоя со своим `blendFunc` даёт то же, что операция второй стадии: `ONE ONE` = `ADD`, `DST_COLOR SRC_COLOR` = `2·t·b` = `MODULATE2X`, `DST_COLOR ZERO` = `MODULATE`, `SRC_ALPHA INV_SRC_ALPHA` = `BLENDTEXTUREALPHA`. Так у порта уже рисуются почти все сложенные слои, и кадр у них не меняется.
#[derive(Clone, Debug, PartialEq)]
pub struct SecondLayer {
    /// Текстура слоя или атлас лайтмапа.
    pub source: StageSource,
    pub op: SecondUnitOp,
    /// `blendFunc` слоя как в файле: смешиванием прохода не служит, нужен трассерам ([`super::state::trace_blocks`]) — чтобы сложение в один проход не меняло, что луч считает сплошным.
    pub blend: BlendMode,
    /// `clampmap` слоя.
    pub clamp: bool,
    /// Набор UV слоя-текстуры; у атласа — всегда второй набор вершины как есть.
    pub uv_set: StageUvSet,
    /// Цепочка `tcMod` слоя (у атласа матрицы нет: `sub_4B4BC0`, тип 3).
    pub tcmod: Vec<TcModEntry>,
    /// `nomipmap` слоя ([`PreparedStage::no_mipmap`]).
    pub no_mipmap: bool,
}

impl PreparedStage {
    /// Нужен ли [`DrawUniform`] стадии покадровый пересчёт от игровых часов: волновой `rgbGen`/`alphaGen` или любой динамический `tcMod` — свой или слоя на второй стадии. [`RgbGen::Vertex`]/[`AlphaGen::Vertex`] и `zbias` покадровой записи НЕ требуют (вершинный цвет статичен в GPU-данных, `zbias` — состояние depth-bias пайплайна).
    pub(super) fn has_per_frame_animation(&self) -> bool {
        matches!(self.rgb_gen, RgbGen::Wave(_))
            || matches!(self.alpha_gen, AlphaGen::Wave(_))
            || self.tcmod.iter().any(TcModEntry::is_dynamic)
            || self
                .second
                .as_ref()
                .is_some_and(|second| second.tcmod.iter().any(TcModEntry::is_dynamic))
    }

    /// Все текстуры пула, которые сэмплирует проход стадии: своя и слоя на второй стадии.
    pub(super) fn sampled_textures(&self) -> impl Iterator<Item = usize> + '_ {
        let own = match self.source {
            StageSource::Texture(index) => Some(index),
            StageSource::Lightmap => None,
        };
        let second = self.second.as_ref().and_then(|second| match second.source {
            StageSource::Texture(index) => Some(index),
            StageSource::Lightmap => None,
        });
        own.into_iter().chain(second)
    }
}

/// Один разрешённый вход многопроходной стадии для [`PreparedLevel::from_multistage_pieces`]; разрешение текстуры ([`StageTexture::Map`](crate::level::shader::StageTexture::Map) → [`DecodedTexture`]) — дело вызывающего, как у [`PreparedLevel::from_pieces`].
pub struct StageInput<S: AsRef<str>, T = DecodedTexture> {
    pub texture: StageTextureInput<S, T>,
    pub blend: BlendMode,
    pub uv_scale: [f32; 2],
    pub alpha_test: Option<f32>,
    pub depth_write: bool,
    pub depth_equal: bool,
    pub clamp: bool,
    /// `tcGen reflection`: [`PreparedStage::reflection`].
    pub reflection: bool,
    /// `nomipmap`: [`PreparedStage::no_mipmap`].
    pub no_mipmap: bool,
    /// `rgbGen`: [`PreparedStage::rgb_gen`].
    pub rgb_gen: RgbGen,
    /// `alphaGen`: [`PreparedStage::alpha_gen`].
    pub alpha_gen: AlphaGen,
    /// Цепочка `tcMod`: [`PreparedStage::tcmod`].
    pub tcmod: Vec<TcModEntry>,
    /// `zbias`: [`PreparedStage::zbias`].
    pub zbias: Option<i32>,
    /// Набор UV: [`PreparedStage::uv_set`].
    pub uv_set: StageUvSet,
    /// `Some(op)` — стадия рисуется не своим проходом, а на второй стадии устройства в проходе предыдущей ([`PreparedStage::second`]).
    pub fold: Option<SecondUnitOp>,
}

/// Текстурная половина [`StageInput`].
/// `T` — как хранится текстура: по значению или общей через `Arc` (одна декодированная текстура на все куски).
pub enum StageTextureInput<S: AsRef<str>, T = DecodedTexture> {
    Map { key: S, texture: T },
    Lightmap,
}

/// Пакет draw'а только для CPU: геометрия одного материала, рисуется по разу на каждую запись [`Self::stages`] (многопроходность: геометрию не дублировать).
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedDraw {
    pub name: String,
    pub vertices: Vec<GpuVertex>,
    /// `u32`: `general/basis` `pd_5floor` несёт 74272 вершины, `u16`-индекс такие карты не адресует; буфер индексов и `IndexFormat::Uint32` в рендере согласованы.
    pub indices: Vec<u32>,
    /// Унаследованный доступ для одной стадии: текстура [`Self::stages`]`[0]`, если она сэмплирует именованную текстуру, иначе произвольный валидный индекс. Для вызывающих, выпускающих одну стадию ([`PreparedLevel::from_pieces`]), и для диагностики [`GpuError`]; [`GpuLevel::render`] рисует из [`Self::stages`].
    pub texture: usize,
    /// Построчная матрица движка, численно преобразованная в столбцовый массив glam.
    pub model: [f32; 16],
    /// Унаследованный доступ: `uv_scale` стадии [`Self::stages`]`[0]`.
    pub uv_scale: [f32; 2],
    /// Состояние уровня материала: флаги `cull`/`surfaceparam` для каждой стадии draw'а (`MaterialState` не дублируется по стадиям). Поля `blend`/`alpha_test`/`depth_*` у одностадийного материала зеркалят [`Self::stages`]`[0]`; фактическое покадровое blend/alpha/depth многостадийного draw'а — в [`Self::stages`].
    pub state: MaterialState,
    /// Среднее локальных (до `model`) позиций вершин куска, считается один раз; [`GpuLevel::render`] переводит его `model` каждый кадр, чтобы сортировать прозрачную корзину от дальнего к ближнему относительно камеры.
    pub centroid: [f32; 3],
    /// Этаж draw'а — для фильтра [`FloorVisibility`] в [`GpuLevel::render`].
    pub floor: Floor,
    /// Все стадии draw'а по порядку источника над ОДНИМИ [`Self::vertices`]/[`Self::indices`]; всегда минимум одна: [`PreparedLevel::from_pieces`] синтезирует одну из своего `(texture, uv_scale, MaterialState)`, [`PreparedLevel::from_multistage_pieces`] строит полный список из [`crate::level::shader::ShaderDef::stage_list`].
    pub stages: Vec<PreparedStage>,
    /// Является ли [`Self::stages`] (при `true` ровно одна запись) быстрым путём со сложенными база+лайтмап: `true` для каждого draw'а [`PreparedLevel::from_pieces`] (унаследованная одностадийная модель, при атласе рисуется через двухстадийный multitexture-fold `lightmap.wgsl`), `false` для [`PreparedLevel::from_multistage_pieces`] (общий поэтапный путь: стадия `$lightmap` — отдельный обычный смешиваемый проход). По нему [`GpuLevel`] выбирает скомпилированный шейдер.
    pub folds_lightmap: bool,
    /// [`FrontFacePolarity`] этого draw'а, один раз выбранная большинством по ЛОКАЛЬНЫМ (до `model`) треугольникам куска (`prepare_geometry`; то же пространство, что замер обхода `SHADER-RENDER-STATE.md`). Значима только для [`Floor::Unassigned`]: `effective_cull`/`effective_front_face` игнорируют её для [`Floor::Numbered`]/[`Floor::Sky`] (у них свои установленные/безразличные конвенции). Считается при подготовке, не покадрово; для shared-mesh заново на каждое размещение, без кэша между ними: геометрия в локальном пространстве у всех размещений байт-в-байт одна (`scene.rs` `project_placed_objects` переписывает только `piece.world`), голосование идемпотентно, а весь шипнутый корпус (134774 треугольника объектов) дёшев.
    pub polarity: FrontFacePolarity,
    /// Ответ трассеров «сплошной ли draw» ([`state::trace_blocks`]), если стадии draw'а переписаны после его снятия: YOLO «современное стекло» убирает проход лайтмапа, а он и решал, что стекло сплошное для лучей. `None` — судить по стадиям, как всегда.
    pub trace_blocks_override: Option<bool>,
}

/// Не зависящие от GPU данные уровня; безопасно готовить до появления устройства.
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedLevel {
    /// Неизменяемые пакеты draw'ов: `Arc::make_mut` создаёт новое тождество и инвалидирует существующий [`GpuLevel`], а не даёт рисовать устаревшие буферы.
    pub draws: Arc<[PreparedDraw]>,
    /// Неизменяемые декодированные текстуры для ленивого создания на GPU.
    pub textures: Arc<[Arc<DecodedTexture>]>,
    pub bounds: Obb3,
    /// Нормализованные ключи текстур параллельно `textures` — детерминированная дедупликация.
    pub texture_keys: Arc<[String]>,
    /// Запечённый атлас лайтмапов уровня. `None` — пайплайн только с базой, байт в байт как раньше: карта без атласа, выключенный `system.video.lightmaps` или геометрия без второго набора UV.
    pub lightmap: Option<Arc<DecodedTexture>>,
    /// Расставленные ореолы уровня (`recon/HALO-EFFECTS.md`); пусто, если карта их не ставит или таблицу эффектов не прочитать. Не пакеты draw'ов: ореолы пересобирает каждый кадр [`super::halo_pass::HaloPass`](crate::level::halo_pass::HaloPass), хранятся данные размещения.
    pub halos: Arc<[HaloInstance]>,
    /// Материал `halo` из `Shaders.sys/effects.shader`: текстура спрайта и blend из его `blendfunc`; `None`, когда [`Self::halos`] пуст.
    pub halo_material: Option<Arc<HaloMaterial>>,
    /// Расставленные системы частиц (`crate::level::particles`); пусто, если карта их не ставит. Как [`Self::halos`], не пакеты draw'ов, а живые симуляции: рендер продвигает каждую и пересобирает спрайты каждый кадр. В отличие от ореолов материалы у них разные (пять шипнутых систем называют пять), у каждой индекс в [`Self::particle_materials`].
    pub particles: Arc<[PlacedParticles]>,
    /// Материалы, на которые индексирует [`Self::particles`], без дублей по имени; пусто, когда пуст [`Self::particles`].
    pub particle_materials: Arc<[ParticleMaterial]>,
    /// Все различные наборы skin+материал, нужные населению уровня, без дублей: несколько тел с одним `.SKIN` (или `.SKIN`, чьи куски делят текстуру — `hacker_head_shad`/`hacker_eye_shad` на `head.tga`) делят ОДИН набор меш/материал, а не копию на тело. Индексирует [`Self::characters`]; пусто, если уровень никого не ставит или данные не разрешились (терпимо, как нехватка ореола или системы частиц).
    pub character_kinds: Arc<[CharacterKind]>,
    /// Все расставленные анимированные тела населения (`crate::logic::spawn_runtime::populate`, `crate::level::scene::load_population`); пусто при тех же условиях, что [`Self::character_kinds`].
    pub characters: Arc<[PlacedCharacterInstance]>,
    /// Материал `person_simple_shadow` (`Shaders.sys/shaders.shader`), которым рисуются тени всех персонажей (`level/shadow_pass.rs`). Как [`Self::halo_material`], `None`, если крепить не к чему (пустой [`Self::characters`]) или материал/текстура не разрешились: население рисуется без теней, а не не грузится.
    pub shadow_material: Option<Arc<ShadowMaterial>>,
    /// Четыре материала тактической гекс-накладки (`level/grid_pass.rs`): движковое содержимое (`Shaders.sys/effects.shader`), а не расставленное, поэтому у загруженного уровня не пусто; отдельный слой может быть `None`, если его материал или текстура не разрешились.
    pub grid_materials: Arc<GridMaterials>,
    /// Материалы СОБЫТИЙНЫХ эффектов (`level/effects.rs`): выстрел, попадание, взрыв, горящая земля. Отдельный список, а не часть [`Self::particle_materials`]: там материалы того, что уровень РАЗМЕСТИЛ (корпусный тест проверяет «что разместила карта»), а эти — движковое содержимое, разрешается один раз по всей `3DEffects.txt` (в шипнутом файле их 7 на 25 систем) независимо от карты. Пусто, когда таблицы эффектов нет.
    pub event_particle_materials: Arc<[ParticleMaterial]>,
}
