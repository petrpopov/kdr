//! Типы шейдерного файла: определения, стадии, режимы смешивания, состояние материала, ошибки.

use super::*;

pub(super) const MAX_TOKENS: usize = 262_144;

pub(super) const MAX_TOKEN_BYTES: usize = 16_384;

pub(super) const MAX_SOURCE_BYTES: usize = 64 * 1024 * 1024;

pub(super) const MAX_DEFINITIONS: usize = 32_768;

pub(super) const MAX_STAGES_PER_DEFINITION: usize = 4_096;

pub(super) const MAX_DIRECTIVES_PER_BLOCK: usize = 65_536;

/// Разобранный файл шейдеров: определения в порядке источника, включая повторы имён без учёта регистра ASCII.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShaderFile {
    pub definitions: Vec<ShaderDef>,
    /// Нефатальные детерминированные исправления битых данных источника.
    pub diagnostics: Vec<ShaderDiagnostic>,
}

/// Одно именованное определение материала шейдера.
#[derive(Clone, Debug, PartialEq)]
pub struct ShaderDef {
    /// Написание из файла источника.
    pub name: String,
    /// Директивы вне текстурной стадии, как есть.
    pub directives: Vec<Directive>,
    pub stages: Vec<ShaderStage>,
}

/// Одна стадия текстуры в фигурных скобках внутри [`ShaderDef`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShaderStage {
    pub directives: Vec<Directive>,
}

/// Директива с исходным ключевым словом и разобранными значениями аргументов.
#[derive(Clone, Debug, PartialEq)]
pub struct Directive {
    pub name: String,
    pub arguments: Vec<String>,
}

/// Подмножество выбранного материала шейдера, нужное рендереру сейчас.
#[derive(Clone, Debug, PartialEq)]
pub struct BaseMaterial {
    pub texture: String,
    pub uv_scale: [f32; 2],
    /// `nomipmap`: грузить один уровень mip вместо полной цепочки (учитывает загрузка текстур `gpu.rs`).
    pub no_mipmap: bool,
    /// `nopicmip`: настройка снижения детализации текстуры; читается из той же директивы стадии, но у порта такой ручки нет — разбирается и намеренно инертна, `gpu.rs` её не читает.
    pub no_picmip: bool,
}

/// Что сэмплирует [`RenderStage`]: именованную текстуру или запечённый атлас лайтмапов уровня (`$lightmap` — обычная стадия, не особый пайплайн).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StageTexture {
    Map(String),
    Lightmap,
}

/// Аргумент `tcGen` стадии (recon `SHADER-RENDER-STATE.md` §1: в шипнутом корпусе встречается только `reflection`, `SHADER-CORPUS-CENSUS.md` §5). [`TcGen::Reflection`] извлекается как любое поле стадии и рисуется view-space UV отражения (recon `MULTIPASS-AND-SKY.md` Q2, `gpu.rs` `ShaderKind::Reflection`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TcGen {
    #[default]
    None,
    Reflection,
}

/// Хвостовые четыре числа `rgbGen`/`alphaGen wave <func> <base> <amp> <phase> <freq>` вместе с формой (recon `ANIMATION-AND-COLOR.md` Q1); считает [`crate::level::wave::evaluate`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveSpec {
    pub func: WaveFunc,
    pub params: WaveParams,
}

/// Аргумент `rgbGen` (recon Q1/Q2): шипнутый корпус использует только `wave`/`vertex` (`SHADER-CORPUS-CENSUS.md` §8); `identity`/`entity`/`lightingDiffuse` имеют токены грамматики, но ни одного вхождения и не моделируются — нераспознанный аргумент (или его отсутствие) даёт [`Self::None`], то есть «собственный цвет текстуры без умножения», как у любой стадии до M2.6.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RgbGen {
    /// Нет директивы или аргумент нераспознан: у оригинала `COLOROP=SELECTARG1` (recon Q1, `sub_4B4CF0`) — собственный сэмплированный цвет текстуры без умножения.
    #[default]
    None,
    /// Режим 2: равномерный по-draw'овый серый оттенок, пересчитываемый от игровых часов каждый кадр (recon Q1); НЕ вершинный цвет.
    Wave(WaveSpec),
    /// Режим 4: собственный хранимый цвет вершины (recon Q2). Почему канал `general/basis` к нему НЕ подключён (замер, не допущение) — `ANIMATION-AND-COLOR.md` Q2, `oracle/KNOWN_DIVERGENCES.md`; рисуется как [`Self::None`], пока не добавлен канал вершинного цвета.
    Vertex,
}

/// Аргумент `alphaGen`. Структурно идентичен [`RgbGen`] (recon Q1/Q2: общий код и форма blob-поля), но отдельный тип: стадия сочетает любой `rgbGen` с любым `alphaGen` независимо, а `alphaGen` шипнутого корпуса — ВСЕГДА `vertex`, никогда `wave` (`SHADER-CORPUS-CENSUS.md` §8).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AlphaGen {
    /// Нет директивы или аргумент нераспознан: `ALPHAOP=SELECTARG1` — собственная сэмплированная альфа текстуры без умножения.
    #[default]
    None,
    /// Равномерный по-draw'овый альфа-оттенок от того же вычислителя волны, что [`RgbGen::Wave`]; в шипнутых данных ноль вхождений (разбирается для полноты/будущих данных).
    Wave(WaveSpec),
    /// Собственная хранимая альфа вершины (recon Q2); см. [`RgbGen::Vertex`].
    Vertex,
}

/// Одна динамическая запись `tcMod` (recon Q3). У `tcMod scale` динамического случая в оригинале НЕТ: он запекается в [`RenderStage::uv_scale`]/[`BaseMaterial::uv_scale`] при загрузке и здесь намеренно не представлен.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TcModEntry {
    /// `tcMod rotate <speed>`: градусов в секунду, интегрируется по прошедшему игровому времени и переводится в радианы при вычислении (`angle = speed * time * pi/180`), вращение вокруг центра UV `(0.5, 0.5)` (recon Q3).
    Rotate { degrees_per_second: f32 },
    /// `tcMod scroll <u> <v>`: единиц UV в секунду (`offset = speed * time`, recon Q3).
    Scroll { speed_uv: [f32; 2] },
}

/// Одна упорядоченная рисуемая текстурная стадия [`ShaderDef`]: всё, чем её рисует многопроходный рендерер. Несёт то, чего одностадийному материалу не требовалось: `blendfunc`/alpha-test/depth КАЖДОЙ стадии (не только выбранной [`ShaderDef::base_material`]), адресацию `clampmap` (clamp) или `map` (repeat) и аргумент `tcGen`.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderStage {
    pub texture: StageTexture,
    pub blend: BlendMode,
    pub uv_scale: [f32; 2],
    pub alpha_test: Option<f32>,
    /// Собственное разрешение `depthwrite` стадии (правило §5 по стадиям); многопроходный рендерер дополнительно выключает его у каждой стадии после первой независимо от записанного (этому правилу нужна позиция стадии в списке, которой тип не несёт).
    pub depth_write: bool,
    pub depth_equal: bool,
    /// `clampmap` (clamp-to-edge) вместо `map` (repeat); в шипнутом корпусе не бывает вместе с [`TcGen::Reflection`] (`SHADER-CORPUS-CENSUS.md` §4).
    pub clamp: bool,
    pub tcgen: TcGen,
    /// `nomipmap`: см. [`BaseMaterial::no_mipmap`].
    pub no_mipmap: bool,
    /// `nopicmip`: см. [`BaseMaterial::no_picmip`]; разбирается, намеренно инертно.
    pub no_picmip: bool,
    /// `rgbGen` (recon Q1/Q2).
    pub rgb_gen: RgbGen,
    /// `alphaGen` (recon Q1/Q2).
    pub alpha_gen: AlphaGen,
    /// Динамические `tcMod rotate`/`scroll` по порядку источника (recon Q3). Накладываются на единичный накопитель левым умножением в этом порядке — повторяя цепочку «наложить на накопитель» движка (`sub_4B3C80`) — покадровым вычислением [`crate::level::gpu`]. Пусто, когда динамического `tcMod` нет (подавляющий случай: `rotate` и `scroll` сочетают лишь 29 из 3603 шипнутых стадий, и порядок не всегда `rotate`, затем `scroll` — по настоящему корпусу).
    pub tcmod: Vec<TcModEntry>,
    /// Целочисленный аргумент `zbias` как есть, без переотображения (recon Q4): все 38 шипнутых вхождений — `-1`. `None`, когда директивы нет.
    pub zbias: Option<i32>,
}

impl RenderStage {
    /// Несёт ли стадия ЛЮБУЮ директиву, которую унаследованная одностадийная модель [`MaterialState`] вообще не может представить: `rgbGen`/`alphaGen` не по умолчанию «собственный цвет текстуры», динамический `tcMod` или `zbias`. Разбор планов материалов в `scene.rs` ведёт такую стадию через общий многопроходный путь, даже когда она единственная у материала: быстрому унаследованному пути некуда это положить (то же рассуждение, что для `tcGen reflection`).
    #[must_use]
    pub fn has_dynamic_state(&self) -> bool {
        !matches!(self.rgb_gen, RgbGen::None)
            || !matches!(self.alpha_gen, AlphaGen::None)
            || !self.tcmod.is_empty()
            || self.zbias.is_some()
    }
}

/// Полный упорядоченный список рисуемых стадий материала. Стадии без текстурной директивы (`map`/`clampmap`/`animmap`) опущены — рендереру нечего рисовать, то же правило, что [`ShaderDef::base_material`] для единственной выбранной.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StageList {
    pub stages: Vec<RenderStage>,
}

impl StageList {
    /// Является ли материал быстрым сложенным путём: последовательность РОВНО непрозрачная `map`-стадия с повторяющейся адресацией, затем стадия `$lightmap` со смешиванием `dst_color src_color` — двухстадийный multitexture-fold `MODULATE2X` D3D7, который нативно делает `sub_4B4980` (recon `MULTIPASS-AND-SKY.md` Q1). Существующий однопроходный `lightmap.wgsl` и есть этот fold; подходящий материал идёт через него, а не двумя draw'ами. Требование `!clamp` у базовой стадии — сознательное ограничение: у сложенного пайплайна нет выбора сэмплера по стадиям, `clampmap` падает на общий многопроходный путь, где clamp учитывается.
    ///
    /// Предикат берёт СЫРОЙ нефильтрованный список стадий. Прежде стадия `tcGen reflection` отбрасывалась до проверки, и шаблон «отражение, затем лайтмап» (382 определения в переписи и родня) схлопывался в ту же двухстадийную форму и шёл через fold, молча теряя слой отражения; теперь слой рисуется (`gpu.rs` `ShaderKind::Reflection`), и настоящий трёхстадийный материал база+отражение+лайтмап сворачиваться НЕ должен — иначе отражение всё равно пропадёт. Материал с отражением в любом месте уже не имеет ровно двух стадий и идёт общим путём. См. `oracle/KNOWN_DIVERGENCES.md` (M2.5, часть 1, исправлено).
    ///
    /// То же для любой стадии с динамическим состоянием ([`RenderStage::has_dynamic_state`]): у сложенной [`super::gpu::PreparedStage`] нет места для волны/tcMod/zbias, поэтому пара база+лайтмап с таким состоянием идёт общим путём — рисуется и анимируется по-настоящему, а не молча приближается fold'ом. Исключена и любая стадия с [`TcGen::Reflection`]: сложенный пайплайн — фиксированный двухтекстурный `MODULATE2X` без вывода UV отражения, по той же структурной причине, что `clamp`. Раньше это держалось лишь как факт корпуса, не как условие предиката; теперь двухстадийный `[map + tcGen reflection] -> [$lightmap dst_color src_color]` (в шипнутом корпусе нет) не может свернуться в пайплайн, молча теряющий слой отражения.
    #[must_use]
    pub fn folds_to_lightmap_pair(&self) -> bool {
        let [first, second] = self.stages.as_slice() else {
            return false;
        };
        matches!(first.texture, StageTexture::Map(_))
            && matches!(first.blend, BlendMode::Opaque)
            && !first.clamp
            && first.tcgen == TcGen::None
            && !first.has_dynamic_state()
            && matches!(second.texture, StageTexture::Lightmap)
            && matches!(
                second.blend,
                BlendMode::Blend {
                    source: BlendFactor::DstColor,
                    destination: BlendFactor::SrcColor,
                }
            )
            && second.tcgen == TcGen::None
            && !second.has_dynamic_state()
    }
}

/// Один D3D7-нативный множитель альфа-смешивания, названный по шипнутым ключевым словам `.shader`, а не по enum графического API. Recon `SHADER-RENDER-STATE.md` §2: движок использует стоковую непереотображённую нумерацию `D3DBLEND`, а в грамматике этого диалекта нет токенов `dst_alpha`/`inv_dst_alpha` (`T_DST_ALPHA` отсутствует в таблице токенов), поэтому эти два здесь намеренно не моделируются.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlendFactor {
    One,
    Zero,
    SrcColor,
    InvSrcColor,
    SrcAlpha,
    InvSrcAlpha,
    DstColor,
    InvDstColor,
}

/// Состояние смешивания выбранной стадии: наблюдаемая пара из двух множителей проносится верно (§2), кроме одного сознательного исключения M2.2.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlendMode {
    /// Нет директивы `blendfunc` или литеральная пара `one zero`: заменить framebuffer.
    #[default]
    Opaque,
    /// Источник-множитель семейства `dst_color` (модуляция), выбранный потому, что у материала нет стадии `one zero` для рисования вместо него — многопроходный материал, ранние стадии которого этот этап не рисует. Смешивание такого с голым фоном было бы неверным, поэтому он рисуется НЕПРОЗРАЧНО (как [`Self::Opaque`]), а вариант существует, чтобы гистограмма корпуса считала, как часто приближение применяется. Настоящая многопроходная отрисовка отложена (§2, «сознательное исключение»).
    ModulateOpaqueFallback {
        source: BlendFactor,
        destination: BlendFactor,
    },
    /// Любое другое явное смешивание из двух множителей, без изменений.
    Blend {
        source: BlendFactor,
        destination: BlendFactor,
    },
}

/// Отсечение граней на уровне материала: умолчание D3D7 (`D3DCULL_NONE`), если шейдер не говорит иное (recon `SHADER-RENDER-STATE.md` §3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CullMode {
    #[default]
    None,
    Back,
    Front,
}

/// Состояние рендера материала сверх базовой текстуры: из той же выбранной стадии, что берёт [`ShaderDef::base_material`], плюс директивы материала `cull`/`surfaceparam`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialState {
    /// Из `blendfunc` выбранной стадии.
    pub blend: BlendMode,
    /// Уровень материала; умолчание [`CullMode::None`].
    pub cull: CullMode,
    /// Порог alpha-test отбрасывания в `[0, 1]`: оставить фрагмент при `alpha > alpha_test`. `gt0` → `Some(0.0)`; `ge128` → `Some(127.5 / 255.0)` (`>= 128` на 8-битных значениях ровно `> 127.5`); нет `alphaFunc` или не моделируемое написание → `None`.
    pub alpha_test: Option<f32>,
    /// Пишет ли выбранная стадия глубину. По умолчанию ВКЛ у непрозрачной (`one zero` / нет / откат модуляции) выбранной стадии и ВЫКЛ при любом другом смешивании; явный `depthwrite` включает независимо (§5; истинное умолчание движка не восстановлено — документированное допущение, а не факт).
    pub depth_write: bool,
    /// `depthfunc equal` у выбранной стадии.
    pub depth_equal: bool,
    /// `!surfaceparam nolightmap`, уровень материала.
    pub lightmapped: bool,
    /// `surfaceparam trans`, уровень материала; для корзин сортировки; recon не установил, рендер-флаг это у оригинала или коллизионный (§6).
    pub trans: bool,
    /// `surfaceparam nonsolid`, уровень материала: флаг трассировки, не рендера (§7); записан лишь потому, что читается из тех же директив уровня материала.
    pub nonsolid: bool,
    /// `nomipmap` у выбранной базовой стадии: один уровень mip вместо цепочки ([`BaseMaterial::no_mipmap`]); зеркало для унаследованного одностадийного/сложенного пути, где текстура разрешается из `MaterialState`, а не из [`RenderStage`].
    pub no_mipmap: bool,
    /// `nopicmip` у выбранной базовой стадии: разбирается, намеренно инертно ([`BaseMaterial::no_picmip`]).
    pub no_picmip: bool,
    /// `clampmap` (clamp-to-edge) вместо `map` (repeat) у выбранной базовой стадии; зеркало [`RenderStage::clamp`] для унаследованного одностадийного/сложенного пути. Раньше поля не было, и `prepare_draw` в `gpu.rs` жёстко ставил повтор для каждого материала унаследованного пути — включая каждый одностадийный `clampmap` (все 48 шипнутых граней skybox), которые не сворачиваются в двухстадийную пару лайтмапа и до [`StageList::folds_to_lightmap_pair`] с её исключением `clampmap` не доходили.
    pub clamp: bool,
    /// Какие из полей выше откатились к консервативному умолчанию, потому что директива была, но этап не смог классифицировать аргумент(ы) — в отличие от отката из-за отсутствия директивы или настоящего умолчания движка (явный `blendfunc one zero`, `cull none`). По гистограмме корпуса видно, где «действительно непрозрачно/не тестируется/двусторонне», а где «шипнутую директиву не поняли»: прежде несколько случаев молча сливались с настоящим умолчанием.
    pub unmodeled: UnmodeledDirectives,
}

/// По каждому полю [`MaterialState`]: присутствовала ли директива, но синтаксически не распознана (неизвестный аргумент, неверное число аргументов, …) и потому заменена консервативным умолчанием поля вместо значения, которое этап понимал. Все `false` у определения/стадии только с распознанными написаниями или без директивы.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UnmodeledDirectives {
    /// `blendfunc` с нераспознанной парой множителей, немоделируемым сокращением (`filter`/`modulate2x`) или числом аргументов не 1 и не 2.
    pub blend: bool,
    /// `cull` с аргументом не `back`/`front`/`none` или без него.
    pub cull: bool,
    /// `alphaFunc` с аргументом не `gt0`/`ge128` (например `lt128`).
    pub alpha_test: bool,
    /// `depthfunc` с аргументом не `equal` (например `always`).
    pub depth_compare: bool,
}

impl Default for MaterialState {
    /// Состояние куска, материал которого не разрешился вовсе (нет определения шейдера под его имя). Намеренно идентично тому, что дало бы определение без директив (`absent_directives_produce_the_conservative_default_state` в `tests/shader_parser.rs`), а не сплошной `Default` по полям: голый `bool::default()` перепутал бы `depth_write`/`lightmapped`.
    fn default() -> Self {
        Self {
            blend: BlendMode::default(),
            cull: CullMode::default(),
            alpha_test: None,
            depth_write: true,
            depth_equal: false,
            lightmapped: true,
            trans: false,
            nonsolid: false,
            no_mipmap: false,
            no_picmip: false,
            clamp: false,
            unmodeled: UnmodeledDirectives::default(),
        }
    }
}

/// Ошибка разбора шейдера с позицией в источнике.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

/// Нефатальная диагностика с позицией, выдаваемая при восстановлении известного битого шаблона скобок в шипнутых шейдерах.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderDiagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for ShaderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}: {}", self.line, self.column, self.message)
    }
}
