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
    /// Ленивый поиск первого определения по имени ([`ShaderFile::definition`]); в сравнении и копиях не участвует.
    pub(super) index: NameIndex,
}

/// Хеш-индекс «имя в нижнем регистре ASCII → номер ПЕРВОГО определения» плюс число определений на момент построения: поле `definitions` публично, и если вектор после построения вырос или усох, индекс не используется (поиск откатывается на перебор).
#[derive(Default)]
pub(super) struct NameIndex(
    pub(super) std::sync::OnceLock<(usize, std::collections::HashMap<String, usize>)>,
);

impl Clone for NameIndex {
    /// Копия файла строит индекс заново: определения могут разойтись.
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for NameIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NameIndex")
    }
}

impl PartialEq for NameIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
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

/// Аргумент `rgbGen` (recon Q1/Q2): шипнутый корпус использует только `wave`/`vertex` (`SHADER-CORPUS-CENSUS.md` §8); `identity`/`entity`/`lightingDiffuse` имеют токены грамматики, но ни одного вхождения и не моделируются — нераспознанный аргумент (или его отсутствие) даёт [`Self::None`], то есть «собственный цвет текстуры без умножения», как у любой стадии прежнего пути.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum RgbGen {
    /// Нет директивы или аргумент нераспознан: у оригинала `COLOROP=SELECTARG1` (recon Q1, `sub_4B4CF0`) — собственный сэмплированный цвет текстуры без умножения.
    #[default]
    None,
    /// Режим 2: равномерный по-draw'овый серый оттенок, пересчитываемый от игровых часов каждый кадр (recon Q1); НЕ вершинный цвет.
    Wave(WaveSpec),
    /// Режим 4: собственный хранимый цвет вершины (recon Q2). Почему канал `general/basis` к нему НЕ подключён (замер, не допущение) — `ANIMATION-AND-COLOR.md` Q2; рисуется как [`Self::None`], пока не добавлен канал вершинного цвета.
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

/// Одна запись цепочки `tcMod` стадии (recon Q3, `docs/render-tcmod-and-uv-sets.md`).
///
/// {ДИЗ sub_4FA280 / sub_4B3C80} Разбор кладёт КАЖДЫЙ `tcMod` стадии в один массив записей по порядку файла (токен `T_SCALE`=84 → тип 2, `T_ROTATE` → 1, `T_SCROLL` → 3), а `sub_4B3C80` собирает из них одну матрицу текстуры: накопитель с единичной, каждая запись домножается справа (`sub_4B64C0(acc, acc, entry)`), так что первая запись файла действует на UV первой. Масштаб — такая же запись цепочки, а не множитель вершинных UV: прежнее чтение «scale запекается в UV» было ошибкой разведки.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TcModEntry {
    /// `tcMod rotate <speed>`: градусов в секунду, интегрируется по прошедшему игровому времени и переводится в радианы при вычислении (`angle = speed * time * pi/180`), вращение вокруг центра UV `(0.5, 0.5)` (recon Q3).
    Rotate { degrees_per_second: f32 },
    /// `tcMod scale <su> <sv>`: масштаб вокруг центра UV, `u' = su·u + 0.5·(1 − su)` (то же для `v`). {ДИЗ sub_4B3C80 `0x4B3E9A`: диагональ `su, sv, 1`, перенос `0.5 − 0.5·s`; 0.5 — константа `0x682AB4`}. От времени не зависит.
    Scale { scale_uv: [f32; 2] },
    /// `tcMod scroll <u> <v>`: единиц UV в секунду (`offset = speed * time`, recon Q3).
    Scroll { speed_uv: [f32; 2] },
}

impl TcModEntry {
    /// Зависит ли запись от игровых часов (`rotate`/`scroll`); `scale` постоянен.
    #[must_use]
    pub fn is_dynamic(&self) -> bool {
        !matches!(self, Self::Scale { .. })
    }
}

/// Какой набор UV вершины читает стадия.
///
/// {ДИЗ sub_4B4A90 `0x4B4AAC`} Движок 1.64 ставит слою с картой `D3DTSS_TEXCOORDINDEX = номер текстурной стадии устройства`: слой, сложенный на вторую стадию (`sub_4B36B0` → `sub_4B4980`), читает ВТОРОЙ набор UV — UV лайтмапа. У доремастера 1.8 то же (`game.exe` `sub_480040`). Ремастер 2.1 ставит всегда 0 (`sub_55B1F0`, `0x55B24B push 0`). Стадия `$lightmap` всегда читает второй набор независимо от этого (`sub_4B4BC0`: `TEXCOORDINDEX = 1`) и сюда не относится.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum StageUvSet {
    /// Первый набор (UV поверхности).
    #[default]
    Surface,
    /// Второй набор так, как он лежит в файле уровня: `uv = lm_uv · scale + offset`. У `.mllev` второй набор вершины порта и есть файловый (`scale = 1`, `offset = 0`); у `.bsp` доремастера порт пересчитал его в свой атлас, и `scale`/`offset` возвращают исходные координаты материала.
    Second { scale: [f32; 2], offset: [f32; 2] },
}

impl StageUvSet {
    /// Второй набор без пересчёта (`.mllev`).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const SECOND_AS_IS: Self = Self::Second {
        scale: [1.0, 1.0],
        offset: [0.0, 0.0],
    };
}

/// Правила, по которым сложение слоёв на вторую текстурную стадию решает, какие слои её получают ([`StageList::second_unit_stages`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SecondUnitRules {
    /// Материалу привязан атлас лайтмапа (`+1836 >= 0`). Драйверы мешей (`sub_4B3900`/`sub_4B40D0`) ставят `-1` и пропускают стадии `$lightmap`; `general/basis` (`sub_4B4020`) рисует все стадии.
    pub lightmap_bound: bool,
    /// `system.video.reflection = 0` (`byte_70E799`): перебор `sub_4B4CA0` перешагивает стадии `tcGen reflection`.
    pub skip_reflection: bool,
    /// Доремастер 1.8 (`game.exe` `sub_4806D0`): у стадии на первой стадии устройства есть `tcGen` — ничего не складывается. У 1.64 такой проверки нет.
    pub base_tcgen_blocks: bool,
}

/// Операция второй текстурной стадии устройства (`D3DTSS_COLOROP` стадии 1), которую `sub_4B4980` ставит сложенному слою по его `blendFunc`.
///
/// {ДИЗ sub_4B4980 `0x4B4980..0x4B4A89`} Для любого сложенного слоя: `COLOROP` — по таблице ниже, `COLORARG1 = TEXTURE`, `COLORARG2 = CURRENT`, `ALPHAOP = MODULATE` (`sub_491CE0(1, 4, 4)`; аргументы альфы — умолчания устройства `TEXTURE`/`CURRENT`). Значит альфа прохода — произведение альф обеих стадий, а проверка альфы и смешивание с кадром — состояния ПЕРВОЙ стадии (`sub_4B36B0` ставит `ALPHABLENDENABLE`/`SRCBLEND`/`DESTBLEND`/`ALPHATESTENABLE`/`ALPHAREF`/`ALPHAFUNC` только от неё).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SecondUnitOp {
    /// `(DESTBLEND, SRCBLEND) = (ONE, ONE)` → `D3DTOP_ADD` (7).
    Add,
    /// `(SRCCOLOR, DESTCOLOR)` → `D3DTOP_MODULATE2X` (5).
    Modulate2x,
    /// `(INVSRCALPHA, SRCALPHA)` → `D3DTOP_BLENDTEXTUREALPHA` (13).
    BlendTextureAlpha,
    /// `(ZERO, DESTCOLOR)` или `(SRCCOLOR, ZERO)` → `D3DTOP_MODULATE` (4).
    Modulate,
}

impl SecondUnitOp {
    /// Операция по `blendFunc` слоя; `None` — пары нет в таблице `sub_4B4980` (такой слой не складывается).
    #[must_use]
    pub fn for_stage(stage: &RenderStage) -> Option<Self> {
        let (_, source, destination) = stage.d3d_blend();
        match (destination, source) {
            (2, 2) => Some(Self::Add),
            (3, 9) => Some(Self::Modulate2x),
            (6, 5) => Some(Self::BlendTextureAlpha),
            (1, 9) | (3, 1) => Some(Self::Modulate),
            _ => None,
        }
    }
}

/// Одна упорядоченная рисуемая текстурная стадия [`ShaderDef`]: всё, чем её рисует многопроходный рендерер. Несёт то, чего одностадийному материалу не требовалось: `blendfunc`/alpha-test/depth КАЖДОЙ стадии (не только выбранной [`ShaderDef::base_material`]), адресацию `clampmap` (clamp) или `map` (repeat) и аргумент `tcGen`.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderStage {
    pub texture: StageTexture,
    pub blend: BlendMode,
    /// Произведение всех `tcMod scale` стадии — сводка для диагностики и корпусных проверок. Рисуется НЕ оно, а цепочка [`Self::tcmod`], где каждый масштаб стоит на своём месте и действует вокруг центра.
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
    /// Вся цепочка `tcMod` стадии (`scale`/`rotate`/`scroll`) по порядку файла (см. [`TcModEntry`]). Пусто, когда `tcMod` нет. Порядок важен: `scale` после `scroll` масштабирует и сдвиг.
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
            || self.tcmod.iter().any(TcModEntry::is_dynamic)
            || self.zbias.is_some()
    }

    /// Пара полей, по которой `sub_4B4980` решает сложение: `(SRCBLEND, DESTBLEND)` в нумерации `D3DBLEND` и включено ли смешивание (`ALPHABLENDENABLE`). Стадия без `blendFunc` или с `ONE ZERO` — выключено. {ДИЗ sub_4B2E00: `ALPHABLENDENABLE` = 0 ровно у пар «нет директивы» и `ONE ZERO`}.
    fn d3d_blend(&self) -> (bool, u32, u32) {
        match self.blend {
            BlendMode::Opaque => (false, 2, 1),
            BlendMode::ModulateOpaqueFallback {
                source,
                destination,
            }
            | BlendMode::Blend {
                source,
                destination,
            } => (true, source.d3d_blend(), destination.d3d_blend()),
        }
    }
}

impl BlendFactor {
    /// Номер `D3DBLEND` (`ZERO=1, ONE=2, SRCCOLOR=3, INVSRCCOLOR=4, SRCALPHA=5, INVSRCALPHA=6, DESTCOLOR=9, INVDESTCOLOR=10`). Для правил сложения важны лишь `ONE`/`ZERO`/`SRCCOLOR`/`SRCALPHA`/`INVSRCALPHA`/`DESTCOLOR`; пара `INV_*_COLOR` в них не входит.
    fn d3d_blend(self) -> u32 {
        match self {
            Self::Zero => 1,
            Self::One => 2,
            Self::SrcColor => 3,
            Self::InvSrcColor => 4,
            Self::SrcAlpha => 5,
            Self::InvSrcAlpha => 6,
            Self::DstColor => 9,
            Self::InvDstColor => 10,
        }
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
    /// Предикат берёт СЫРОЙ нефильтрованный список стадий. Прежде стадия `tcGen reflection` отбрасывалась до проверки, и шаблон «отражение, затем лайтмап» (382 определения в переписи и родня) схлопывался в ту же двухстадийную форму и шёл через fold, молча теряя слой отражения; теперь слой рисуется (`gpu.rs` `ShaderKind::Reflection`), и настоящий трёхстадийный материал база+отражение+лайтмап сворачиваться НЕ должен — иначе отражение всё равно пропадёт. Материал с отражением в любом месте уже не имеет ровно двух стадий и идёт общим путём.5, часть 1, исправлено).
    ///
    /// То же для любой стадии с динамическим состоянием ([`RenderStage::has_dynamic_state`]): у сложенной `super::gpu::PreparedStage` нет места для волны/tcMod/zbias, поэтому пара база+лайтмап с таким состоянием идёт общим путём — рисуется и анимируется по-настоящему, а не молча приближается fold'ом. Исключена и любая стадия с [`TcGen::Reflection`]: сложенный пайплайн — фиксированный двухтекстурный `MODULATE2X` без вывода UV отражения, по той же структурной причине, что `clamp`. Раньше это держалось лишь как факт корпуса, не как условие предиката; теперь двухстадийный `[map + tcGen reflection] -> [$lightmap dst_color src_color]` (в шипнутом корпусе нет) не может свернуться в пайплайн, молча теряющий слой отражения.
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

    /// Какие стадии оригинал рисует на ВТОРОЙ текстурной стадии устройства — сложенными с предыдущей в один проход. `true` по индексу стадии этого списка.
    ///
    /// {ДИЗ sub_4B3AB0/sub_4B3900 + sub_4B36B0 + sub_4B4980} Цикл проходов: `i = 0`; стадия `v3 = skip(i)` рисуется на первой стадии устройства; кандидат `v8 = skip(v3 + 1)` складывается, если (а) он не `$lightmap` при непривязанном атласе, (б) `sub_4B4980(v8)` согласен; тогда `i += 2`, иначе `i += 1`. Драйвер мешей (`sub_4B3900`, атлас не привязан) стадию `$lightmap` по номеру `i` пропускает целиком. `sub_4B4980(a)`: `a <= 4`; у кандидата нет `tcGen`; если у стадии `a − 1` включено смешивание, то `DESTBLEND[a−1] = INVSRCALPHA && SRCBLEND[a] = SRCALPHA` или `DESTBLEND[a−1] = SRCBLEND[a−1] = ONE`; у кандидата нет `rgbGen`/`alphaGen` `wave`/`vertex`; пара `(DESTBLEND, SRCBLEND)` кандидата — `(ONE, ONE)` → ADD, `(SRCCOLOR, DESTCOLOR)` → MODULATE2X, `(INVSRCALPHA, SRCALPHA)` → BLENDTEXTUREALPHA, `(ZERO, DESTCOLOR)` или `(SRCCOLOR, ZERO)` → MODULATE. Индексы — номера стадий материала, как в блоке материала движка (`a − 1` — предыдущая по номеру, даже если перебор её перешагнул).
    ///
    /// Стадия без текстуры в [`StageList`] не попадает; в блоке движка она есть. В поставке таких стадий у материалов с несколькими слоями нет.
    #[must_use]
    pub fn second_unit_stages(&self, rules: SecondUnitRules) -> Vec<bool> {
        let stages = &self.stages;
        let count = stages.len();
        let mut folded = vec![false; count];
        // `sub_4B4CA0`: перешагнуть стадии, которые перебор не рисует.
        let skip = |mut index: usize| {
            while index < count && rules.skip_reflection && stages[index].tcgen == TcGen::Reflection
            {
                index += 1;
            }
            index
        };
        let eligible = |candidate: usize| -> bool {
            if candidate > 4 || candidate == 0 {
                return false;
            }
            let stage = &stages[candidate];
            if stage.tcgen != TcGen::None {
                return false;
            }
            let (_, source, _) = stage.d3d_blend();
            let (previous_enabled, previous_source, previous_destination) =
                stages[candidate - 1].d3d_blend();
            if previous_enabled
                && !((previous_destination == 6 && source == 5)
                    || (previous_destination == 2 && previous_source == 2))
            {
                return false;
            }
            if matches!(stage.rgb_gen, RgbGen::Wave(_) | RgbGen::Vertex)
                || matches!(stage.alpha_gen, AlphaGen::Wave(_) | AlphaGen::Vertex)
            {
                return false;
            }
            SecondUnitOp::for_stage(stage).is_some()
        };
        let mut index = 0;
        while index < count {
            if !rules.lightmap_bound && matches!(stages[index].texture, StageTexture::Lightmap) {
                index += 1;
                continue;
            }
            let base = skip(index);
            if base >= count {
                break;
            }
            let candidate = skip(base + 1);
            let folds = candidate < count
                && !(matches!(stages[candidate].texture, StageTexture::Lightmap)
                    && !rules.lightmap_bound)
                && !(rules.base_tcgen_blocks && stages[base].tcgen != TcGen::None)
                && eligible(candidate);
            if folds {
                folded[candidate] = true;
                index += 2;
            } else {
                index += 1;
            }
        }
        folded
    }
}

/// Один D3D7-нативный множитель альфа-смешивания, названный по `D3DBLEND`, который движок ставит устройству. С ключевыми словами `.shader` имена совпадают, кроме двух: `INV_SRC_COLOR` даёт [`Self::InvDstColor`], `INV_DST_COLOR` — [`Self::InvSrcColor`] (движок путает их сам, док `parse_blend_factor`). Recon `SHADER-RENDER-STATE.md` §2: движок использует стоковую непереотображённую нумерацию `D3DBLEND`, а в грамматике этого диалекта нет токенов `dst_alpha`/`inv_dst_alpha` (`T_DST_ALPHA` отсутствует в таблице токенов), поэтому эти два здесь намеренно не моделируются.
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

/// Состояние смешивания выбранной стадии: наблюдаемая пара из двух множителей проносится верно (§2), кроме одного сознательного исключения (откат семейства modulate).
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
