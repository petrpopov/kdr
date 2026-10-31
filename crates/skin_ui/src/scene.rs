//! Generic scene driver + a codec-agnostic frame source. skin_ui knows nothing about H.264/Bink;
//! a decoder crate (e.g. `video`) implements `FrameSource`.
use crate::raster::Canvas;
use crate::text::TextRenderer;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// A source of decoded RGBA video frames. `next_rgba` returns the current frame's pixels
/// (tightly packed RGBA8, `w*h*4` bytes) after advancing playback by `dt`, or `None` if no new
/// frame is due this tick. `finished()` is true once the clip ends (non-looping sources).
/// Пиксели кадра ролика.
#[derive(Clone, Copy)]
pub enum FramePixels<'a> {
    /// Байты R, G, B, A подряд.
    Rgba(&'a [u8]),
    /// Слова `0xAARRGGBB`, как у [`Canvas`]: ложатся в холст копированием.
    Argb(&'a [u32]),
}

pub trait FrameSource {
    fn next_rgba(&mut self, dt: Duration) -> Option<(&[u8], u32, u32)>;
    fn finished(&self) -> bool;
    /// Во сколько раз кадр больше родного размера ролика (у HD-ролика 2 или 4, у обычного 1): по нему виджет понимает, сколько логических пикселей занимает кадр.
    fn scale(&self) -> u32 {
        1
    }
    /// [`Self::next_rgba`], но пиксели могут быть готовыми словами холста, и вместе с плотностью именно этого кадра (последнее число): у источника, который меняет плотность на ходу ([`Self::set_output_scale`]), соседние кадры могут её различать. По умолчанию — RGBA-кадр [`Self::next_rgba`] с плотностью [`Self::scale`].
    fn next_pixels(&mut self, dt: Duration) -> Option<(FramePixels<'_>, u32, u32, u32)> {
        let scale = self.scale();
        self.next_rgba(dt)
            .map(|(rgba, w, h)| (FramePixels::Rgba(rgba), w, h, scale))
    }
    /// Просьба отдавать кадры в этой плотности (1, 2, 4 — как множитель холста получателя). Источник вправе не уважить; кадры, уже стоявшие в очереди, приходят в прежней плотности, и каждый несёт свою через [`Self::scale`]. По умолчанию ничего не делает.
    fn set_output_scale(&mut self, _scale: u32) {}
}

/// A renderer-neutral key state.  It deliberately mirrors winit without exposing a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiElementState {
    Pressed,
    Released,
}

/// Mouse buttons expressed without a platform window handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiMouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u16),
}

/// Wheel motion in physical window coordinates. Lines retain their native units; pixels are
/// physical pixels and are never Canvas-scaled for GPU scenes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UiWheelDelta {
    Lines(f32, f32),
    Pixels(f64, f64),
}

/// Input events delivered to a scene. Canvas pointer coordinates are logical pixels; GPU
/// coordinates, resize values and relative deltas are physical surface pixels. The owned `Text`
/// variant makes the enum [`Clone`] but not `Copy`.
#[derive(Clone, Debug, PartialEq)]
pub enum UiEvent {
    MouseMove {
        x: i32,
        y: i32,
    },
    MouseDown,
    MouseUp,
    MouseButton {
        button: UiMouseButton,
        state: UiElementState,
    },
    Key {
        code: KeyCode,
        state: UiElementState,
        repeat: bool,
    },
    /// The text a key press PRODUCED, not which key was pressed — what an edit field wants.
    Text(String),
    Wheel(UiWheelDelta),
    CursorPosition {
        physical: (f64, f64),
    },
    RelativeMouseMotion {
        delta: (f64, f64),
    },
    Resized {
        physical_size: (u32, u32),
    },
    ScaleFactorChanged {
        scale_factor: f64,
        physical_size: (u32, u32),
    },
    Focused(bool),
    /// The OS pointer entered (`true`) or left (`false`) the window's content area. On macOS a
    /// borderless-fullscreen window loses the pointer to the revealed menu bar, the Dock or a
    /// second display; the OS arrow is visible there, so a scene drawing its own cursor should
    /// stop drawing it until the pointer is back.
    PointerInside(bool),
    /// The CURRENT state of the modifier keys, as the platform knows it — not an edge.
    ///
    /// winit reports this whenever the modifier set changes, including when a window regains the
    /// focus with a modifier already held, so it is the one source that cannot go stale.
    Modifiers {
        shift: bool,
        ctrl: bool,
        alt: bool,
        /// Cmd on macOS, the Windows key elsewhere. Carried for completeness; no scene reads it
        /// yet.
        logo: bool,
    },
    Close,
}

/// Cursor ownership requested by the active scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorMode {
    /// The OS pointer is visible and free. The default, and what every menu scene wants.
    #[default]
    Released,
    /// The pointer is grabbed AND hidden — first-person free-look. `set_cursor_grab` means the
    /// pointer stops producing absolute positions, so this is not usable by a scene that needs to
    /// know where the mouse is.
    Captured,
    /// Hidden, but **not grabbed** — the scene draws a cursor picture of its own
    /// and the OS arrow would double it. Added for `kdgame`'s tactical cursor, which blits
    /// `Cursors.txt`'s own `.tga` at the pointer position (`kdgame::level::cursor_draw`, the port
    /// of `sub_47AB80`) and therefore needs absolute cursor events to keep arriving. `Captured`
    /// could not serve: it takes the pointer away.
    Hidden,
}

/// What a scene asks the driver to do next.
pub enum SceneCmd {
    Continue,
    Redraw,
    Switch(SceneNode),
    Quit,
}

/// Either legacy CPU Canvas presentation or direct rendering into the shared wgpu surface.
pub enum SceneNode {
    Canvas(Box<dyn Scene>),
    Gpu(Box<dyn GpuScene>),
}

/// Ручной Present: положить готовый холст на экран ПРЯМО СЕЙЧАС, не возвращая управление драйверу.
/// У `kdgame.exe` Present во время загрузки уровня — прыжок через глобальный указатель
/// (`sub_4931C0` = `jmp dword_70D994`): каждый `setProgress`/`setText` экрана загрузки делает
/// `Clear` → отрисовку интерфейса (`sub_46B3B0`) → этот прыжок, цикла сообщений внутри загрузки
/// нет. Порт устроен наоборот (сцена отдаёт [`Canvas`], презентует драйвер), поэтому трейт отдаёт
/// сцене только эту способность и только на время вызова. ⛔ Живой презентер приходит ТОЛЬКО в
/// [`Scene::tick`]/[`Scene::on_event`] (и GPU-близнецы); в `render` он `None` намеренно:
/// презентовать изнутри отрисовки — войти в презентацию повторно, пока драйвер держит кадр.
pub trait Presenter {
    /// Устройство и очередь живой поверхности (общие владельцы): загрузка уровня заливает в видеопамять текстуры в фоновом потоке, пока читает карту. `None` там, где видеокарты нет (тесты, примеры). По умолчанию — `None`.
    fn gpu(&self) -> Option<GpuHandle> {
        None
    }
    /// Загрузить холст в презентационную текстуру и показать его. Холст обязан быть логического
    /// размера окна (`WindowPolicy::logical_canvas`) — текстура создаётся ровно под него.
    fn present(&mut self, canvas: &Canvas);
    /// Показать в заданном способе вывода ([`CanvasPresentation`]); по умолчанию — обычный [`Self::present`]. Нужен экрану загрузки с размытыми полями: его показывает презентер чужой сцены.
    fn present_in(&mut self, canvas: &Canvas, _mode: CanvasPresentation) {
        self.present(canvas);
    }
    /// То же в родном размере ([`CanvasPresentation::Native`]): для экранов-картинок (загрузка), которые показывает не их собственная сцена (переход уровня из игровой сцены). По умолчанию — обычный [`Self::present`].
    fn present_native(&mut self, canvas: &Canvas) {
        self.present(canvas);
    }
}

static ADAPTER_INFO: std::sync::OnceLock<wgpu::AdapterInfo> = std::sync::OnceLock::new();

/// Запоминает описание адаптера окна: по нему хозяин кеша конвейеров строит ключ файла кеша (устройство само описания адаптера не отдаёт). Вызывает только создание устройства окна.
pub(crate) fn publish_adapter_info(info: wgpu::AdapterInfo) {
    let _ = ADAPTER_INFO.set(info);
}

/// Описание адаптера, на котором создано устройство окна; `None` — окна ещё не было (тесты, примеры).
#[must_use]
pub fn adapter_info() -> Option<&'static wgpu::AdapterInfo> {
    ADAPTER_INFO.get()
}

/// Кеш конвейеров драйвера из сохранённых данных `data` (вывод прошлого [`wgpu::PipelineCache::get_data`]); чужие или битые данные wgpu заменяет пустым кешем. Устройство без `Features::PIPELINE_CACHE` — `None`.
#[must_use]
#[allow(unsafe_code)]
pub fn open_pipeline_cache(
    device: &wgpu::Device,
    data: Option<&[u8]>,
) -> Option<wgpu::PipelineCache> {
    if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
        return None;
    }
    // SAFETY: контракт wgpu требует, чтобы `data` были выводом `PipelineCache::get_data`; вызывающий читает только файл, который пишет сам из этого вывода, а при несовпадении драйвера или порче `fallback: true` отбрасывает данные.
    Some(unsafe {
        device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
            label: Some("kdr pipelines"),
            data,
            fallback: true,
        })
    })
}

/// Общие владельцы устройства и очереди wgpu: можно отдать фоновому потоку.
#[derive(Clone)]
pub struct GpuHandle {
    pub device: std::sync::Arc<wgpu::Device>,
    pub queue: std::sync::Arc<wgpu::Queue>,
}

/// Per-call context handed to scenes (side-effect capabilities without owning them).
pub struct SceneCtx<'a> {
    pub sound: &'a dyn crate::audio::SoundPlayer,
    pub text: &'a TextRenderer,
    /// Ручной Present — см. [`Presenter`]. `None` там, где поверхности нет: в тестах, в примерах и
    /// внутри самой отрисовки.
    pub present: Option<&'a mut dyn Presenter>,
}

/// Borrowed state of a single acquired surface frame. GPU scenes encode into `encoder`; the
/// driver remains the sole owner of submission and presentation.
pub struct GpuFrame<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub color: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    /// Physical surface pixels — see [`Self::scale_factor`].
    pub width: u32,
    /// Physical surface pixels — see [`Self::scale_factor`].
    pub height: u32,
    /// HiDPI: масштаб ОС (`window.scale_factor()`) окна этого кадра; `1.0` там, где окна нет
    /// (снимки, тесты). Целый масштаб интерфейса — [`Self::ui_scale`].
    pub scale_factor: f32,
}

impl GpuFrame<'_> {
    /// HiDPI-фактор интерфейсного слоя, ЦЕЛОЧИСЛЕННЫЙ: [`Self::whole_ui_scale`].
    ///
    /// `1.0` (и вообще всё ниже `0.5`) даёт множитель 1 — ни одного другого поведения хост без
    /// HiDPI не видит.
    #[must_use]
    pub fn ui_scale(&self) -> u32 {
        Self::whole_ui_scale(self.scale_factor)
    }

    /// Целый масштаб интерфейса из дробного фактора ОС: `max(1, round(f))`.
    ///
    /// Дробные факторы (1.25 Windows, 1.5 Linux) округляются до целого: целый множитель сохраняет
    /// пиксель-точность, дробный рассыпал бы её так же, как дробный letterbox
    /// ([`crate::window::letterbox`]). `max(1)` — страховка от деления на ноль.
    #[must_use]
    pub fn whole_ui_scale(scale_factor: f32) -> u32 {
        if !scale_factor.is_finite() {
            return 1;
        }
        (scale_factor.round() as u32).max(1)
    }
}

/// Способ вывода фиксированного холста сцены в окно произвольного размера (решение владельца, {ОТСТ}: у оригинала окно всегда 800×600 и этого вопроса нет).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanvasPresentation {
    /// Целый множитель (`k = min(sw/lw, sh/lh)`), остаток окна — чёрный.
    #[default]
    Letterbox,
    /// То же, но остаток окна заполняет сильно размытая и затемнённая копия самого холста, растянутая на всё окно («размытый фон» интерфейсов Apple): меню. Число — яркость фона в процентах (`100` — без затемнения).
    BlurredBackdrop(u8),
    /// Родной размер: холст 1:1 пикселей по центру, остаток чёрный, без увеличения. Окно меньше холста — холст вписывается вниз с билинейной фильтрацией. Экраны-картинки (загрузка).
    Native,
    /// Родной размер, как [`Self::Native`], но поля заполняет размытая копия холста (яркость в процентах, как у [`Self::BlurredBackdrop`]): главное меню и экраны-картинки с включённым размытием.
    NativeBlurred(u8),
}

impl CanvasPresentation {
    /// Яркость размытого фона в процентах, если способ вывода его рисует.
    #[must_use]
    pub fn backdrop_percent(self) -> Option<u8> {
        match self {
            Self::BlurredBackdrop(percent) | Self::NativeBlurred(percent) => Some(percent),
            Self::Letterbox | Self::Native => None,
        }
    }
}

/// A full-window unit of the UI. Each scene renders an owned `Canvas` (window-sized); the driver
/// presents it through the existing wgpu path. Scenes own their own sub-state (e.g. the menu's
/// screen stack), so the driver stays a thin pump.
pub trait Scene {
    fn tick(&mut self, _dt: Duration, _ctx: &mut SceneCtx) -> SceneCmd {
        SceneCmd::Continue
    }
    fn on_event(&mut self, _ev: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        SceneCmd::Continue
    }
    fn render(&mut self, ctx: &mut SceneCtx) -> Canvas;
    /// Пересобрать холст, только если с прошлого вызова изменилось что-то видимое; `None` — «кадр тот же, что вернул предыдущий вызов этого метода» (драйвер показывает свой сохранённый холст, растеризация не нужна).
    ///
    /// По умолчанию — всегда `Some(self.render(..))`: сцена, которая не умеет уверенно отслеживать изменения, остаётся «всегда грязной». Контракт для переопределяющих: первый вызов обязан вернуть `Some`; `None` допустим, только если побайтно тот же холст получился бы и из [`Self::render`].
    fn render_if_changed(&mut self, ctx: &mut SceneCtx) -> Option<Canvas> {
        Some(self.render(ctx))
    }
    /// Как драйвер выводит холст сцены в окно: см. [`CanvasPresentation`]. По умолчанию — целый множитель с чёрными полями (как было).
    fn presentation(&self) -> CanvasPresentation {
        CanvasPresentation::Letterbox
    }
    /// Даункаст-шов для хостов без окна (`kdr-harness`): получив [`SceneNode`] обратно из
    /// [`SceneCmd::Switch`], такой хост не знает конкретный тип сцены, а спросить у неё
    /// «какая сейчас форма меню» без типа нельзя. Живой оконный драйвер шва не трогает.
    fn as_any(&self) -> &dyn std::any::Any;
    /// То же на запись — отладочные швы сцены принимают `&mut self`.
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
}

/// A direct wgpu scene. It shares the driver's device, queue, surface and frame lifecycle.
pub trait GpuScene {
    fn tick(&mut self, dt: Duration, ctx: &mut SceneCtx) -> SceneCmd;
    fn on_event(&mut self, event: UiEvent, ctx: &mut SceneCtx) -> SceneCmd;
    fn render(&mut self, ctx: &mut SceneCtx, frame: &mut GpuFrame<'_>);
    /// Кадр, который никто не увидит (окно свёрнуто или закрыто другими окнами): сцена делает всё, что сделал бы [`Self::render`] со своим состоянием (клипы тел, частицы, очереди), но не кодирует проходы отрисовки. `frame.color` — заглушка, писать в неё нельзя; командный буфер кадра не отправляется. По умолчанию ничего не делает.
    fn render_unseen(&mut self, _ctx: &mut SceneCtx, _frame: &mut GpuFrame<'_>) {}
    /// Просит ли сцена промотку: пока `true`, цикл окна добавляет к расписанию лишние полные тики (тот же шаг, [`Self::tick`] + [`Self::render_unseen`]) в пределах бюджета времени прохода, показывая лишь последний. Расчёт тот же, что при обычном ходе часов, — меняется только, сколько тиков приходится на кадр. По умолчанию `false`.
    fn fast_forward(&self) -> bool {
        false
    }
    /// Разрешение 3D-мира, выбранное игроком в полном экране без рамки, если оно меньше экрана; `None` — по кадру. Окно зовёт перед каждым [`Self::render`]: кадр и интерфейс остаются в разрешении экрана, сцена сама рисует мир в уменьшенную цель и растягивает его. По умолчанию ничего не делает.
    fn set_world_resolution(&mut self, _resolution: Option<(u32, u32)>) {}
    fn cursor_mode(&self) -> CursorMode;
    /// Даункаст-шов для хостов без окна — см. [`Scene::as_any`].
    fn as_any(&self) -> &dyn std::any::Any;
    /// То же на запись — см. [`Scene::as_any_mut`].
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
}

/// Small headless reducer used by the live window driver and tests. Scene switching never owns or
/// recreates graphics resources; `graphics_generation` only changes when the window driver says a
/// surface/device was actually recreated.
pub struct SceneDriver {
    scene: SceneNode,
    graphics_generation: u64,
}

impl SceneDriver {
    pub fn new(scene: SceneNode) -> Self {
        Self {
            scene,
            graphics_generation: 0,
        }
    }
    pub fn graphics_generation(&self) -> u64 {
        self.graphics_generation
    }
    pub fn scene(&self) -> &SceneNode {
        &self.scene
    }
    pub fn scene_mut(&mut self) -> &mut SceneNode {
        &mut self.scene
    }
    pub fn apply(&mut self, cmd: SceneCmd) -> bool {
        match cmd {
            SceneCmd::Switch(scene) => {
                self.scene = scene;
                true
            }
            SceneCmd::Redraw => true,
            SceneCmd::Continue | SceneCmd::Quit => false,
        }
    }
    pub fn note_graphics_recreated(&mut self) {
        self.graphics_generation = self.graphics_generation.saturating_add(1);
    }
    pub fn cursor_mode(&self) -> CursorMode {
        match &self.scene {
            SceneNode::Canvas(_) => CursorMode::Released,
            SceneNode::Gpu(scene) => scene.cursor_mode(),
        }
    }
}

/// A looping/one-shot video bound to a region: holds a `FrameSource`, keeps the latest frame in an
/// ARGB scratch `Canvas`, composites it into a target. Both modes show the frame 1:1 without
/// stretching: films ([`VideoWidget::new_letterboxed`]) centred on the canvas with black margins,
/// menu decorations ([`VideoWidget::new`]) at native size centred in the region.
pub struct VideoWidget {
    source: Box<dyn FrameSource>,
    region: (i32, i32, i32, i32), // x0,y0,x1,y1
    scratch: Canvas,
    layout: VideoLayout,
    /// Декорация: где лежит кадр (скретч ровно кадрового размера) относительно начала
    /// региона. `None` до первого декодированного кадра — рисовать ещё нечего.
    frame_pos: Option<(i32, i32)>,
    /// Фильм получил HD-кадр: скретч — холст 4:3 ([`VideoWidget::film_canvas`]).
    hd_film: bool,
}

/// Как виджет кладёт кадр в прямоугольник. Общая математика — [`VideoWidget::centered`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum VideoLayout {
    /// Полноэкранный фильм: кадр 1:1 по центру ХОЛСТА, остаток — непрозрачный чёрный.
    /// {ДИЗ `sub_4BD1C0`: `destx=(surfW−frameW)>>1`, `desty=(surfH−frameH)>>1` —
    /// центрирование БЕЗ масштабирования}
    Film,
    /// Декорация меню: кадр нативного размера по центру региона, вокруг — нетронутый фон.
    /// {ДИЗ `sub_4F1D00`: поверхность ровно нативного размера клипа, копия в (0,0);
    /// таблицы интерфейса задают регионам нативные же размеры — `bink1..3`: 95×52 = регион
    /// `38,250,133,302`, ДАН}
    Decoration,
}
impl FramePixels<'_> {
    /// Пиксель `i` (по порядку строк) как `0xAARRGGBB`.
    fn at(&self, i: usize) -> u32 {
        match self {
            Self::Rgba(bytes) => {
                let p = &bytes[i * 4..i * 4 + 4];
                u32::from(p[3]) << 24
                    | u32::from(p[0]) << 16
                    | u32::from(p[1]) << 8
                    | u32::from(p[2])
            }
            Self::Argb(words) => words[i],
        }
    }
}

/// RGBA-байты в слова `0xAARRGGBB`: `dst.len() * 4 == src.len()`.
fn argb_from_rgba(src: &[u8], dst: &mut [u32]) {
    for (px, rgba) in dst.iter_mut().zip(src.chunks_exact(4)) {
        let v = u32::from_le_bytes([rgba[0], rgba[1], rgba[2], rgba[3]]);
        // Байты r,g,b,a в младших позициях → a,r,g,b.
        *px = (v & 0xFF00_FF00) | ((v & 0xFF) << 16) | ((v >> 16) & 0xFF);
    }
}

/// Прямоугольник `size` кадра `pixels` (строка кадра — `src_w` пикселей) с угла `from` кладётся в `dst` (строка — `dst_w`) на угол `to`. Строки идут параллельно: кадр 3200×2400 — 7,7 млн пикселей на каждый новый кадр ролика. Готовые слова копируются, RGBA-байты переводятся.
fn blit_rows(
    pixels: FramePixels<'_>,
    src_w: usize,
    (sx, sy): (usize, usize),
    (w, h): (usize, usize),
    dst: &mut [u32],
    dst_w: usize,
    (dx, dy): (usize, usize),
) {
    use rayon::prelude::*;
    dst.par_chunks_mut(dst_w)
        .enumerate()
        .skip(dy)
        .take(h)
        .for_each(|(row, line)| {
            let start = (sy + row - dy) * src_w + sx;
            let out = &mut line[dx..dx + w];
            match pixels {
                FramePixels::Argb(words) => out.copy_from_slice(&words[start..start + w]),
                FramePixels::Rgba(bytes) => argb_from_rgba(&bytes[start * 4..(start + w) * 4], out),
            }
        });
}

impl VideoWidget {
    /// Декоративный клип меню: кадр **нативного размера** **по центру региона**, без растяжения в
    /// прямоугольник таблицы. {ДИЗ `sub_4F1D00`}: оригинал заводит поверхность ровно нативного
    /// размера клипа и копирует в `(0,0)`, размер прямоугольника таблицы не использует; таблицы
    /// дают регионам нативные размеры (`bink1..3` 95×52 = регион 95×52 {ДАН}), пиксельное
    /// расхождение гасится центрированием; перекодированные клипы несут паддинг до чётного (95→96),
    /// и растяжение разнесло бы его на весь регион.
    pub fn new(source: Box<dyn FrameSource>, region: (i32, i32, i32, i32)) -> Self {
        Self::build(source, region, VideoLayout::Decoration)
    }

    /// Полноэкранный ролик: кадр **1:1 по центру холста, БЕЗ масштабирования**. {ДИЗ `sub_4BD1C0`}:
    /// `BinkCopyToBuffer` с `destx = (surfW − frameW) >> 1`, `desty = (surfH − frameH) >> 1` —
    /// чистое центрирование: клип `640×320` (`episode1..4`, `add_final`) на `800×600` идёт
    /// пиксель-в-пиксель с полями `80/140`, остаток холста — непрозрачный чёрный. Окно вписывает
    /// хост ([`crate::window::letterbox`], `VideoWidget::fit`), внутри канваса кадр не
    /// растягивается; больший канваса обрезается по центру, как DDraw-поверхность
    /// ([`VideoWidget::centered`]).
    pub fn new_letterboxed(source: Box<dyn FrameSource>, region: (i32, i32, i32, i32)) -> Self {
        Self::build(source, region, VideoLayout::Film)
    }

    fn build(
        source: Box<dyn FrameSource>,
        region: (i32, i32, i32, i32),
        layout: VideoLayout,
    ) -> Self {
        let (w, h) = (
            (region.2 - region.0).max(1) as u32,
            (region.3 - region.1).max(1) as u32,
        );
        Self {
            source,
            region,
            // Фильм живёт в регионе-размерном скретче (поля); декорация пересоздаст под кадр.
            scratch: Canvas::new(w, h),
            layout,
            frame_pos: None,
            hd_film: false,
        }
    }

    /// Куда лёг бы кадр `fw × fh` внутри прямоугольника `rw × rh` при ВПИСЫВАНИИ с сохранением
    /// пропорций: `(x, y, w, h)`.
    ///
    /// ⚠️ Это НЕ раскладка ни роликов (1:1 по центру — [`VideoWidget::centered`], {ДИЗ
    /// `sub_4BD1C0`}), ни декораций (нативный размер — {ДИЗ `sub_4F1D00`}).
    #[must_use]
    pub fn fit(letterbox: bool, rw: u32, rh: u32, fw: u32, fh: u32) -> (u32, u32, u32, u32) {
        if !letterbox || fw == 0 || fh == 0 {
            return (0, 0, rw, rh);
        }
        // Ширина, при которой высота ровно `rh`, и наоборот. Берём ту, что влезает.
        let w = (rh as u64 * fw as u64 / fh as u64).min(rw as u64) as u32;
        let h = (rw as u64 * fh as u64 / fw as u64).min(rh as u64) as u32;
        let (w, h) = (w.max(1), h.max(1));
        ((rw - w) / 2, (rh - h) / 2, w, h)
    }

    /// Куда лёг бы кадр `fw × fh` при показе **1:1 без масштабирования** в прямоугольнике `rw ×
    /// rh`: `(ox, oy, fw, fh)` — смещение угла и СОБСТВЕННЫЕ размеры кадра. Формула оригинала [ДИЗ
    /// `sub_4BD1C0`]: `destx = (surfW − frameW) >> 1`, `desty = (surfH − frameH) >> 1`
    /// (арифметический сдвиг, у отрицательных — вниз).
    #[must_use]
    pub fn centered(rw: u32, rh: u32, fw: u32, fh: u32) -> (i32, i32, u32, u32) {
        if fw == 0 || fh == 0 {
            return (0, 0, 0, 0);
        }
        let ox = ((rw as i64 - fw as i64) >> 1) as i32;
        let oy = ((rh as i64 - fh as i64) >> 1) as i32;
        (ox, oy, fw, fh)
    }

    /// Взять следующий кадр (если пора) и уложить в скретч-холст 1:1, без пересэмплирования: каждый
    /// экранный пиксель — ровно один пиксель кадра. Фильм — по центру холста с чёрными полями
    /// ([`VideoWidget::centered`], {ДИЗ `sub_4BD1C0`}); декорация — нативным размером в скретч
    /// кадрового размера ({ДИЗ `sub_4F1D00`}).
    ///
    /// HD-кадр (плотность [`FrameSource::scale`] больше 1) раскладывается в ЛОГИЧЕСКИХ пикселях
    /// оригинала: декорация занимает те же логические `кадр / плотность`, фильм получает холст 4:3
    /// ([`VideoWidget::film_canvas`]) с кадром по центру и чёрными полями — как оригинал в
    /// 800×600, но с пикселями HD.
    pub fn tick(&mut self, dt: Duration) -> bool {
        let Some((pixels, fw, fh, density)) = self.source.next_pixels(dt) else {
            return false;
        };
        let density = density.max(1);
        match self.layout {
            VideoLayout::Film if density > 1 => {
                // Холст 4:3, содержащий кадр целиком; кадр лежит по центру в собственном разрешении.
                let (cw, ch) = if u64::from(fw) * 3 >= u64::from(fh) * 4 {
                    (fw, (fw * 3).div_ceil(4))
                } else {
                    ((fh * 4).div_ceil(3), fh)
                };
                if self.scratch.w != cw || self.scratch.h != ch || self.scratch.scale != density {
                    self.scratch = Canvas {
                        w: cw,
                        h: ch,
                        px: vec![0xFF00_0000; cw as usize * ch as usize],
                        scale: density,
                    };
                }
                let (ox, oy) = ((cw - fw) / 2, (ch - fh) / 2);
                blit_rows(
                    pixels,
                    fw as usize,
                    (0, 0),
                    (fw as usize, fh as usize),
                    &mut self.scratch.px,
                    cw as usize,
                    (ox as usize, oy as usize),
                );
                self.hd_film = true;
            }
            VideoLayout::Film => {
                self.hd_film = false;
                let (rw, rh) = (self.scratch.w, self.scratch.h);
                let (ox, oy, dw, dh) = Self::centered(rw, rh, fw, fh);
                if dw != rw || dh != rh {
                    // Поля — чёрные и НЕПРОЗРАЧНЫЕ: кадр кладётся `blit_opaque`, и прозрачная
                    // альфа здесь протащила бы в кадр то, что лежало под роликом.
                    self.scratch.px.fill(0xFF00_0000);
                }
                // Обход ПО ПИКСЕЛЯМ ХОЛСТА: смещение может быть отрицательным (кадр больше
                // холста — центральная обрезка), и тогда отсчёт ведётся от источника.
                for y in 0..rh {
                    for x in 0..rw {
                        let (sx, sy) = (x as i32 - ox, y as i32 - oy);
                        if sx < 0 || sy < 0 || sx >= fw as i32 || sy >= fh as i32 {
                            continue;
                        }
                        let i = (sy as u32 * fw + sx as u32) as usize;
                        self.scratch.px[(y * rw + x) as usize] = pixels.at(i);
                    }
                }
            }
            VideoLayout::Decoration => {
                let (rw, rh) = (
                    (self.region.2 - self.region.0).max(1) as u32,
                    (self.region.3 - self.region.1).max(1) as u32,
                );
                // Кадр в логических пикселях оригинала (у обычного ролика плотность 1 — это сам кадр).
                let (lw, lh) = (fw / density, fh / density);
                let (ox, oy, dw, dh) = Self::centered(rw, rh, lw, lh);
                // Видимая часть = регион ∩ кадр: кадр меньше региона лежит целиком по центру,
                // больше — центрально обрезается ПО ГРАНИЦАМ РЕГИОНА (за регион ничего не
                // рисуется, под клипом у оригинала виден фон меню).
                let (vx, vy) = (ox.max(0) as u32, oy.max(0) as u32);
                let (sx0, sy0) = ((vx as i32 - ox) as u32, (vy as i32 - oy) as u32);
                let (cw, ch) = (dw.min(rw.saturating_sub(vx)), dh.min(rh.saturating_sub(vy)));
                if cw == 0 || ch == 0 {
                    // Вырожденный кадр: рисовать нечего, но кадр «лёг» — см. TD-V02 выше.
                    self.frame_pos = None;
                    return true;
                }
                if self.scratch.w != cw * density
                    || self.scratch.h != ch * density
                    || self.scratch.scale != density
                {
                    self.scratch = Canvas::with_scale(cw, ch, density);
                }
                // Скретч — размера видимой части: копия 1:1; смещение запоминает composite.
                let (pw, ph) = ((cw * density) as usize, (ch * density) as usize);
                blit_rows(
                    pixels,
                    fw as usize,
                    ((sx0 * density) as usize, (sy0 * density) as usize),
                    (pw, ph),
                    &mut self.scratch.px,
                    pw,
                    (0, 0),
                );
                self.frame_pos = Some((vx as i32, vy as i32));
            }
        }
        true
    }

    /// Просьба источнику отдавать кадры в плотности холста получателя ([`FrameSource::set_output_scale`]): меню в HD — 4, без HD — 1. Для фильма не нужна: он идёт в плотности файла.
    pub fn set_output_scale(&mut self, scale: u32) {
        self.source.set_output_scale(scale);
    }

    /// Холст HD-фильма: 4:3, кадр по центру в собственном разрешении, остальное чёрное; `None`, пока кадр не пришёл или ролик не HD. Холст выводится в окно вписыванием по [`Canvas::scale`] больше 1 (`window::canvas_viewport_scaled`); `scale` тут — плотность кадра, холст не обязан быть кратным 800×600.
    #[must_use]
    pub fn film_canvas(&self) -> Option<&Canvas> {
        self.hd_film.then_some(&self.scratch)
    }
    pub fn finished(&self) -> bool {
        self.source.finished()
    }
    /// Blit the current frame into `dst` (opaque). Фильм кладёт весь региона-размерный скретч
    /// (кадр + чёрные поля) в начало региона; декорация — только кадр, смещённый на центр
    /// региона. До первого декодированного кадра декорация НЕ трогает `dst` вовсе: у
    /// оригинала поверхности под клип нет, под ним виден фон меню.
    pub fn composite(&self, dst: &mut Canvas) {
        match self.layout {
            VideoLayout::Film => dst.blit_opaque(&self.scratch, self.region.0, self.region.1),
            VideoLayout::Decoration => {
                if let Some((ox, oy)) = self.frame_pos {
                    dst.blit_opaque(&self.scratch, self.region.0 + ox, self.region.1 + oy);
                }
            }
        }
    }
}

#[cfg(test)]
mod widget_tests {
    use super::*;
    use crate::raster::Canvas;
    /// Настоящие числа шипнутых роликов, а не выдуманные: `episode1..4` и `add_final` —
    /// `640×320`, холст — `800×600` {ДАН, `ffprobe` по `Video/*.bik`}. Оригинал центрирует кадр
    /// БЕЗ масштабирования {ДИЗ `sub_4BD1C0`: `destx=(surfW−frameW)>>1`}: поля `80/140`,
    /// размер кадра не меняется.
    #[test]
    fn a_fullscreen_film_is_laid_out_one_to_one_centered() {
        // 640×320 в 800×600: смещение (80,140), размер — СВОЙ, 640×320.
        assert_eq!(
            VideoWidget::centered(800, 600, 640, 320),
            (80, 140, 640, 320)
        );
        // Бут-кадр 800×600 закрывает холст целиком -- без полей, без пересчёта.
        assert_eq!(VideoWidget::centered(800, 600, 800, 600), (0, 0, 800, 600));
        // Кадр БОЛЬШЕ холста: отрицательное смещение = центральная обрезка (SAR, как у DDraw).
        assert_eq!(
            VideoWidget::centered(800, 600, 900, 700),
            (-50, -50, 900, 700)
        );
        assert_eq!(
            VideoWidget::centered(4, 4, 6, 4),
            (-1, 0, 6, 4),
            "нечётная разница делится сдвигом вниз, как (surfW−frameW)>>1 в оригинале"
        );
        // Вырожденный источник не рисуется вовсе.
        assert_eq!(VideoWidget::centered(800, 600, 0, 0), (0, 0, 0, 0));
    }

    /// `fit` больше не раскладка роликов (те — 1:1, см. тест выше), а вписывающий показ ЦЕЛОГО
    /// канваса в окно (хост `kdgame::movie_frame_ui`). Числа прежние — сторожат хост-контракт.
    #[test]
    fn fit_still_letterboxes_a_whole_canvas_into_a_window() {
        assert_eq!(
            VideoWidget::fit(true, 800, 600, 640, 320),
            (0, 100, 800, 400)
        );
        assert_eq!(VideoWidget::fit(true, 800, 600, 800, 600), (0, 0, 800, 600));
        assert_eq!(
            VideoWidget::fit(true, 800, 600, 300, 600),
            (250, 0, 300, 600)
        );
        // ⛔ Без флага поведение прежнее -- растянуть. Это путь декораций.
        assert_eq!(
            VideoWidget::fit(false, 800, 600, 640, 320),
            (0, 0, 800, 600)
        );
        assert_eq!(VideoWidget::fit(true, 800, 600, 0, 0), (0, 0, 800, 600));
    }

    /// R1 сквозной: ролик 640×320 на холсте 800×600 идёт пиксель-в-пиксель с полями 80/140 —
    /// ни один пиксель кадра не пересчитан, поля чёрные и непрозрачные.
    #[test]
    fn a_two_to_one_film_plays_pixel_per_pixel_with_80_140_bars() {
        struct Film640x320 {
            px: Vec<u8>,
        }
        impl FrameSource for Film640x320 {
            fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
                Some((&self.px, 640, 320))
            }
            fn finished(&self) -> bool {
                false
            }
        }
        let film = Film640x320 {
            px: [255, 0, 0, 255].repeat(640 * 320),
        };
        let mut vw = VideoWidget::new_letterboxed(Box::new(film), (0, 0, 800, 600));
        vw.tick(Duration::from_millis(16));
        let mut c = Canvas::new(800, 600);
        c.fill(0xFF00_00FF); // синяя «подложка»: поля обязаны её перекрыть
        vw.composite(&mut c);
        assert_eq!(c.get(0, 0), 0xFF00_0000, "угол -- поле, чёрное");
        assert_eq!(c.get(79, 140), 0xFF00_0000, "левое поле шириной 80");
        assert_eq!(c.get(80, 140), 0xFFFF_0000, "первый пиксель кадра");
        assert_eq!(c.get(719, 459), 0xFFFF_0000, "последний пиксель кадра");
        assert_eq!(c.get(720, 140), 0xFF00_0000, "правое поле шириной 80");
        assert_eq!(c.get(400, 139), 0xFF00_0000, "верхнее поле высотой 140");
        assert_eq!(c.get(400, 460), 0xFF00_0000, "нижнее поле: 140+320=460");
    }

    /// Кадр больше холста: центральная обрезка, поля не остаются (кадр покрыл всё).
    #[test]
    fn an_oversized_film_is_center_cropped_without_bars() {
        // 6×4, у которого крайние столбцы -- синий и зелёный: обрезка обязана съесть их оба.
        struct Big {
            px: Vec<u8>,
        }
        impl FrameSource for Big {
            fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
                Some((&self.px, 6, 4))
            }
            fn finished(&self) -> bool {
                false
            }
        }
        let mut px = [255, 0, 0, 255].repeat(6 * 4);
        for y in 0..4 {
            px[(y * 6) * 4..(y * 6) * 4 + 4].copy_from_slice(&[0, 0, 255, 255]);
            px[(y * 6 + 5) * 4..(y * 6 + 5) * 4 + 4].copy_from_slice(&[0, 255, 0, 255]);
        }
        let big = Big { px };
        let mut vw = VideoWidget::new_letterboxed(Box::new(big), (0, 0, 4, 4));
        vw.tick(Duration::from_millis(16));
        let mut c = Canvas::new(4, 4);
        vw.composite(&mut c);
        assert!(
            c.px.iter().all(|&p| p == 0xFFFF_0000),
            "холст целиком -- красный кадр"
        );
    }

    /// Источник готовых слов холста с заданной плотностью (как HD-ролик).
    struct Words {
        px: Vec<u32>,
        w: u32,
        h: u32,
        density: u32,
    }
    impl FrameSource for Words {
        fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
            None
        }
        fn next_pixels(&mut self, _dt: Duration) -> Option<(FramePixels<'_>, u32, u32, u32)> {
            Some((FramePixels::Argb(&self.px), self.w, self.h, self.density))
        }
        fn finished(&self) -> bool {
            false
        }
    }

    /// HD-петля меню: кадр в 2 раза плотнее оригинала занимает те же ЛОГИЧЕСКИЕ пиксели, что
    /// оригинал (95×52 → 190×104), по центру региона; холст получателя той же плотности принимает
    /// его копированием, реже — усреднением блоков.
    #[test]
    fn an_hd_decoration_keeps_its_logical_place_and_size() {
        // Левая половина кадра красная, правая синяя.
        let mut px = vec![0xFFFF_0000; 190 * 104];
        for row in px.chunks_mut(190) {
            row[95..].fill(0xFF00_00FF);
        }
        let source = Words {
            px,
            w: 190,
            h: 104,
            density: 2,
        };
        // Регион 133×302 (как у bink1 меню): кадр 95×52 логических лёг по центру.
        let mut vw = VideoWidget::new(Box::new(source), (38, 250, 171, 552));
        assert!(vw.tick(Duration::ZERO));
        let (lx, ly) = (38 + (133 - 95) / 2, 250 + (302 - 52) / 2);

        let mut hd = Canvas::with_scale(800, 600, 2);
        vw.composite(&mut hd);
        assert_eq!(
            hd.get(lx as u32 * 2, ly as u32 * 2),
            0xFFFF_0000,
            "угол кадра"
        );
        assert_eq!(
            hd.get((lx as u32 + 95) * 2 - 1, (ly as u32 + 52) * 2 - 1),
            0xFF00_00FF
        );
        assert_eq!(
            hd.get(lx as u32 * 2 - 1, ly as u32 * 2),
            0,
            "вне кадра не тронуто"
        );

        let mut plain = Canvas::new(800, 600);
        vw.composite(&mut plain);
        assert_eq!(plain.get(lx as u32, ly as u32), 0xFFFF_0000);
        assert_eq!(plain.get(lx as u32 + 94, ly as u32 + 51), 0xFF00_00FF);
        assert_eq!(
            plain.get(lx as u32 + 95, ly as u32),
            0,
            "кадр занимает 95 логических"
        );
    }

    /// RGBA-источник и источник готовых слов дают один и тот же холст.
    #[test]
    fn rgba_and_argb_sources_lay_out_identically() {
        struct Rgba(Vec<u8>);
        impl FrameSource for Rgba {
            fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
                Some((&self.0, 3, 2))
            }
            fn finished(&self) -> bool {
                false
            }
        }
        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, //
            10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255,
        ];
        let words = vec![
            0xFFFF_0000,
            0xFF00_FF00,
            0xFF00_00FF,
            0xFF0A_141E,
            0xFF28_323C,
            0xFF46_505A,
        ];
        let mut a = VideoWidget::new(Box::new(Rgba(rgba)), (0, 0, 3, 2));
        let mut b = VideoWidget::new(
            Box::new(Words {
                px: words,
                w: 3,
                h: 2,
                density: 1,
            }),
            (0, 0, 3, 2),
        );
        a.tick(Duration::ZERO);
        b.tick(Duration::ZERO);
        let (mut ca, mut cb) = (Canvas::new(3, 2), Canvas::new(3, 2));
        a.composite(&mut ca);
        b.composite(&mut cb);
        assert_eq!(ca.px, cb.px);
        assert_eq!(ca.get(2, 1), 0xFF46_505A);
    }

    /// HD-фильм 640×320 в 2 раза плотнее: холст 4:3 в разрешении кадра, кадр по центру,
    /// поля чёрные и непрозрачные; обычный фильм холста HD не даёт.
    #[test]
    fn an_hd_film_gets_a_four_to_three_canvas_at_its_own_resolution() {
        let source = Words {
            px: vec![0xFFFF_0000; 1280 * 640],
            w: 1280,
            h: 640,
            density: 2,
        };
        let mut vw = VideoWidget::new_letterboxed(Box::new(source), (0, 0, 800, 600));
        assert!(vw.film_canvas().is_none(), "до первого кадра холста нет");
        assert!(vw.tick(Duration::ZERO));
        let canvas = vw.film_canvas().expect("HD-холст");
        assert_eq!((canvas.w, canvas.h, canvas.scale), (1280, 960, 2));
        assert_eq!(canvas.get(0, 0), 0xFF00_0000, "верхнее поле");
        assert_eq!(canvas.get(640, 159), 0xFF00_0000);
        assert_eq!(canvas.get(0, 160), 0xFFFF_0000, "первый ряд кадра");
        assert_eq!(canvas.get(1279, 799), 0xFFFF_0000, "последний ряд кадра");
        assert_eq!(canvas.get(640, 800), 0xFF00_0000, "нижнее поле");

        let plain = Words {
            px: vec![0xFFFF_0000; 640 * 320],
            w: 640,
            h: 320,
            density: 1,
        };
        let mut vw = VideoWidget::new_letterboxed(Box::new(plain), (0, 0, 800, 600));
        assert!(vw.tick(Duration::ZERO));
        assert!(vw.film_canvas().is_none());
    }

    /// Поля обязаны быть ЧЁРНЫМИ и непрозрачными: кадр кладётся `blit_opaque`, и прозрачная
    /// альфа протащила бы в кадр то, что лежало под роликом.
    #[test]
    fn the_letterbox_bars_are_opaque_black_not_leftover_pixels() {
        // Источник 2×1 в прямоугольник 4×4 -> кадр 1:1 в (1,1), всё вокруг -- поле.
        struct Wide;
        impl FrameSource for Wide {
            fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
                Some((&[255, 0, 0, 255, 255, 0, 0, 255], 2, 1))
            }
            fn finished(&self) -> bool {
                false
            }
        }
        let mut vw = VideoWidget::new_letterboxed(Box::new(Wide), (0, 0, 4, 4));
        vw.tick(Duration::from_millis(16));
        let mut c = Canvas::new(4, 4);
        vw.composite(&mut c);
        assert_eq!(VideoWidget::centered(4, 4, 2, 1), (1, 1, 2, 1));
        assert_eq!(c.px[0], 0xFF00_0000, "верхнее поле обязано быть чёрным");
        assert_eq!(
            c.px[5], 0xFFFF_0000,
            "первый пиксель кадра (1,1) -- красный"
        );
        assert_eq!(
            c.px[6], 0xFFFF_0000,
            "второй пиксель кадра (2,1) -- красный"
        );
        assert_eq!(c.px[7], 0xFF00_0000, "правое поле обязано быть чёрным");
        assert_eq!(c.px[12], 0xFF00_0000, "нижнее поле обязано быть чёрным");
    }

    /// Настоящие числа шипнутых данных: `bink1..3` нативно `95×52` {ДАН, заголовок
    /// `binks-kdr/bink1.bik`}, и ТАКОЙ ЖЕ регион даёт таблица интерфейса (`38,250,133,302`) {ДАН}.
    #[test]
    fn a_native_decoration_fills_its_table_region_exactly() {
        struct Bink1 {
            px: Vec<u8>,
        }
        impl FrameSource for Bink1 {
            fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
                Some((&self.px, 95, 52))
            }
            fn finished(&self) -> bool {
                false
            }
        }
        let clip = Bink1 {
            px: [255, 0, 0, 255].repeat(95 * 52),
        };
        // Регион таблицы: 38,250 → 133,302 = ровно 95×52.
        let mut vw = VideoWidget::new(Box::new(clip), (38, 250, 133, 302));
        let mut c = Canvas::new(200, 350);
        c.fill(0xFF00_00FF); // синий «фон меню»: за пределами кадра обязан остаться
        vw.composite(&mut c);
        assert_eq!(c.get(38, 250), 0xFF00_00FF, "до первого кадра фон нетронут");
        assert!(vw.tick(Duration::from_millis(16)));
        vw.composite(&mut c);
        assert_eq!(c.get(38, 250), 0xFFFF_0000, "левый верхний угол кадра");
        assert_eq!(
            c.get(132, 301),
            0xFFFF_0000,
            "правый нижний угол кадра (1:1)"
        );
        assert_eq!(
            c.get(133, 250),
            0xFF00_00FF,
            "за кадром -- фон, не растянуто"
        );
        assert_eq!(c.get(37, 250), 0xFF00_00FF, "слева от региона -- фон");
        assert_eq!(c.get(38, 302), 0xFF00_00FF, "под регионом -- фон");
    }

    /// Регион шире кадра: клип остаётся нативным и стоит по центру региона — базовая
    /// точка (регион таблицы) сохранена, растяжения нет.
    #[test]
    fn a_decoration_stays_native_and_centered_inside_a_wider_region() {
        struct Odd {
            px: Vec<u8>,
        }
        impl FrameSource for Odd {
            fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
                Some((&self.px, 3, 2))
            }
            fn finished(&self) -> bool {
                false
            }
        }
        let clip = Odd {
            px: [255, 0, 0, 255].repeat(3 * 2),
        };
        // Регион 7×2, кадр 3×2 -> центрирование даёт ox = (7-3)/2 = 2.
        let mut vw = VideoWidget::new(Box::new(clip), (10, 20, 17, 22));
        vw.tick(Duration::from_millis(16));
        let mut c = Canvas::new(30, 30);
        c.fill(0xFF00_00FF);
        vw.composite(&mut c);
        assert_eq!(VideoWidget::centered(7, 2, 3, 2), (2, 0, 3, 2));
        assert_eq!(c.get(11, 20), 0xFF00_00FF, "12-10=1 < 2 -- ещё поле-фон");
        assert_eq!(
            c.get(12, 20),
            0xFFFF_0000,
            "12-10=2 -- первый пиксель кадра"
        );
        assert_eq!(c.get(14, 21), 0xFFFF_0000, "последний пиксель кадра");
        assert_eq!(c.get(15, 20), 0xFF00_00FF, "15-10=5 >= 2+3 -- снова фон");
    }

    /// Кадр больше региона (декодер отдал больше таблицы) — центральная обрезка, как у
    /// полноэкранного пути; фон за регионом не трогается.
    #[test]
    fn an_oversized_decoration_is_center_cropped_to_the_region() {
        struct Padded {
            px: Vec<u8>,
        }
        impl FrameSource for Padded {
            fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
                Some((&self.px, 4, 2))
            }
            fn finished(&self) -> bool {
                false
            }
        }
        // 4×2: первый столбец синий (реальный пиксель), последний зелёный (паддинг).
        let mut px = [255, 0, 0, 255].repeat(4 * 2);
        for y in 0..2 {
            px[(y * 4) * 4..(y * 4) * 4 + 4].copy_from_slice(&[0, 0, 255, 255]);
            px[(y * 4 + 3) * 4..(y * 4 + 3) * 4 + 4].copy_from_slice(&[0, 255, 0, 255]);
        }
        let mut vw = VideoWidget::new(Box::new(Padded { px }), (0, 0, 2, 2));
        vw.tick(Duration::from_millis(16));
        let mut c = Canvas::new(4, 4);
        c.fill(0xFF00_00FF);
        vw.composite(&mut c);
        // centered(2,2,4,2) = (-1,0): остаются столбцы 1..2 -- оба красные.
        assert_eq!(VideoWidget::centered(2, 2, 4, 2), (-1, 0, 4, 2));
        for y in 0..2 {
            for x in 0..2 {
                assert_eq!(
                    c.get(x, y),
                    0xFFFF_0000,
                    "({x},{y}) -- кадр без крайних столбцов"
                );
            }
        }
        assert_eq!(c.get(2, 0), 0xFF00_00FF, "за регионом -- фон");
    }
}
