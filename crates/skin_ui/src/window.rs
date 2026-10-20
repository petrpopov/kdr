//! Live winit + wgpu surface + event loop. Thin glue: translates winit input into `Hotspot`
//! transitions, runs the `SoundPlayer` on the effects, calls `on_action` when a hotspot fires and
//! presents `SkinnedWindow::render()`.
//!
//! Presentation goes through wgpu, not softbuffer: softbuffer's macOS backend hardcodes
//! `NoneSkipFirst` and ignores per-pixel alpha (outside-mask `0x00000000` pixels would paint opaque
//! black), while a wgpu surface with a composite `alpha_mode` lets the compositor honour canvas
//! alpha. `create_surface` takes an owned `Arc<Window>`, so the module needs no `unsafe`.
use crate::app::{Flow, SkinnedWindow};
use crate::audio::SoundPlayer;
use crate::text::TextRenderer;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wgpu::util::DeviceExt;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

/// A physical-pixel rectangle used to present a fixed-size Canvas inside a resizable surface.
/// Its right and bottom edges are exclusive, matching wgpu's viewport and cursor hit testing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// Canvas dimensions used by [`surface_to_logical`].
    pub logical_size: (u32, u32),
}
impl Default for Viewport {
    fn default() -> Self {
        Self::new(0, 0, 0, 0)
    }
}

impl Viewport {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
            logical_size: (width, height),
        }
    }

    pub const fn with_logical(
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        logical_size: (u32, u32),
    ) -> Self {
        Self {
            x,
            y,
            width,
            height,
            logical_size,
        }
    }
}

/// Физический вьюпорт фиксированного Canvas по центру `surface`; нулевая логическая или
/// поверхностная размерность — рисовать нечего. **Масштаб округлён до целого** (`k = min(sw/lw,
/// sh/lh)`, целочисленное деление): Canvas — пиксельный лист (арт меню 800×600), растянутый
/// `FilterMode::Nearest`, и при дробном масштабе одни колонки дублируются, другие нет (слайдеры
/// экрана настроек: при 1280×720 по умолчанию ×1.2, вьюпорт 960×720, шесть 3-px полос
/// `progress.tga` вышли `3,3,4,4,4,3`); при целом `k` каждый пиксель ровно `k×k`, остаток — чёрные
/// полосы, как у оригинала. ⚠️ **Поверхность меньше Canvas целого масштаба не имеет** (`k` был бы
/// `0`): откат на дробное вписывание с сохранением пропорций; вьюпорт больше цели рендера — ошибка
/// валидации wgpu, роняющая процесс, а обрезка потребовала бы шейдера с под-прямоугольником.
pub fn letterbox(surface: (u32, u32), logical: (u32, u32)) -> Viewport {
    fit_canvas(surface, logical, u32::MAX)
}

/// Родной размер (решение владельца, {ОТСТ}): как [`letterbox`], но множитель не выше `1` — холст 1:1 пикселей по центру окна, остаток чёрный. Окно меньше холста — тот же откат на дробное вписывание вниз (его рисует билинейный фильтр, см. [`present_canvas`]).
pub fn native_viewport(surface: (u32, u32), logical: (u32, u32)) -> Viewport {
    fit_canvas(surface, logical, 1)
}

/// Вьюпорт холста по способу вывода сцены ([`crate::scene::CanvasPresentation`]); один шов и для рисования, и для попадания мыши.
pub fn canvas_viewport(
    mode: crate::scene::CanvasPresentation,
    surface: (u32, u32),
    logical: (u32, u32),
) -> Viewport {
    match mode {
        crate::scene::CanvasPresentation::Native
        | crate::scene::CanvasPresentation::NativeBlurred(_) => native_viewport(surface, logical),
        crate::scene::CanvasPresentation::Letterbox
        | crate::scene::CanvasPresentation::BlurredBackdrop(_) => letterbox(surface, logical),
    }
}

fn fit_canvas(surface: (u32, u32), logical: (u32, u32), max_scale: u32) -> Viewport {
    let (sw, sh) = surface;
    let (lw, lh) = logical;
    if sw == 0 || sh == 0 || lw == 0 || lh == 0 {
        return Viewport::default();
    }
    let scale = (sw / lw).min(sh / lh).min(max_scale);
    let (width, height) = if scale >= 1 {
        (lw * scale, lh * scale)
    } else if (sw as u64) * (lh as u64) <= (sh as u64) * (lw as u64) {
        (sw, ((sw as u64) * (lh as u64) / (lw as u64)) as u32)
    } else {
        (((sh as u64) * (lw as u64) / (lh as u64)) as u32, sh)
    };
    Viewport {
        x: (sw - width) / 2,
        y: (sh - height) / 2,
        width,
        height,
        logical_size: (lw, lh),
    }
}

/// Map a physical surface point into a logical Canvas point.  Black bars and the exclusive
/// right/bottom viewport edges return `None`; valid points are floored and clamped by construction
/// to the Canvas's last pixel.
pub fn surface_to_logical(viewport: Viewport, point: (f64, f64)) -> Option<(i32, i32)> {
    if viewport.width == 0 || viewport.height == 0 || !point.0.is_finite() || !point.1.is_finite() {
        return None;
    }
    let x = point.0 - f64::from(viewport.x);
    let y = point.1 - f64::from(viewport.y);
    if x < 0.0 || y < 0.0 || x >= f64::from(viewport.width) || y >= f64::from(viewport.height) {
        return None;
    }
    Some((
        (x * f64::from(viewport.logical_size.0) / f64::from(viewport.width)).floor() as i32,
        (y * f64::from(viewport.logical_size.1) / f64::from(viewport.height)).floor() as i32,
    ))
}

/// Route an absolute cursor position without a live window. Canvas scenes receive logical
/// coordinates only inside their letterboxed viewport; direct GPU scenes keep physical pixels.
pub fn route_cursor(
    gpu_scene: bool,
    surface: (u32, u32),
    logical_canvas: (u32, u32),
    physical: (f64, f64),
) -> Option<crate::scene::UiEvent> {
    if gpu_scene {
        Some(crate::scene::UiEvent::CursorPosition { physical })
    } else {
        surface_to_logical(letterbox(surface, logical_canvas), physical)
            .map(|(x, y)| crate::scene::UiEvent::MouseMove { x, y })
    }
}

/// Как [`route_cursor`] для холста, выведенного способом `mode` ([`canvas_viewport`]).
pub fn route_canvas_cursor(
    mode: crate::scene::CanvasPresentation,
    surface: (u32, u32),
    logical_canvas: (u32, u32),
    physical: (f64, f64),
) -> Option<crate::scene::UiEvent> {
    surface_to_logical(canvas_viewport(mode, surface, logical_canvas), physical)
        .map(|(x, y)| crate::scene::UiEvent::MouseMove { x, y })
}

/// Convert a physical Canvas click only after its cursor position passed the letterbox hit test.
/// This prevents a click in a black bar from reusing the last in-Canvas pointer position.
pub fn route_canvas_button(
    pointer_inside: bool,
    button: crate::scene::UiMouseButton,
    state: crate::scene::UiElementState,
) -> Option<crate::scene::UiEvent> {
    use crate::scene::{UiElementState, UiEvent, UiMouseButton};
    if !pointer_inside {
        return None;
    }
    match (button, state) {
        (UiMouseButton::Left, UiElementState::Pressed) => Some(UiEvent::MouseDown),
        (UiMouseButton::Left, UiElementState::Released) => Some(UiEvent::MouseUp),
        _ => Some(UiEvent::MouseButton { button, state }),
    }
}

/// Active scene input contract; no window/display handle is retained so it can be tested headless.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputTarget {
    Canvas,
    Gpu(CursorMode),
}

/// Whether the surface currently has a nonzero physical extent and may be acquired/drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceState {
    physical_size: (u32, u32),
}

impl SurfaceState {
    pub const fn new(physical_size: (u32, u32)) -> Self {
        Self { physical_size }
    }
    pub const fn physical_size(&self) -> (u32, u32) {
        self.physical_size
    }
    pub const fn drawable(&self) -> bool {
        self.physical_size.0 != 0 && self.physical_size.1 != 0
    }
    pub fn resize(&mut self, physical_size: (u32, u32)) {
        self.physical_size = physical_size;
    }
}

/// A surface is a texture, so its size must stay inside the device's texture-dimension limit.
/// Exceeding it makes `Surface::configure` fail validation, and because that happens inside a
/// non-unwinding platform callback the process aborts rather than returning an error. Clamping
/// keeps an oversized or HiDPI window renderable (letterboxed at the limit) instead of fatal.
fn clamp_surface_size(device: &wgpu::Device, width: u32, height: u32) -> (u32, u32) {
    let max = device.limits().max_texture_dimension_2d.max(1);
    (width.clamp(1, max), height.clamp(1, max))
}

/// Режим composite alpha поверхности окна и нужна ли для него премультипликация холста.
/// **Прозрачному** (shaped) окну нужен блендящий режим; `PostMultiplied` предпочтителен — холст
/// хранит straight alpha. **Непрозрачное** обязано просить `Opaque`: блендовые стадии уровня
/// (стекло, дым, декали) оставляют альфу < 1, present-blit пробрасывает её, и неопаковый режим
/// пропускал РАБОЧИЙ СТОЛ в эти пиксели (`h_house`: 11.9% кадра с alpha < 255, стекло 191/255), а
/// живые кадры расходились с offscreen-съёмкой.
#[must_use]
pub fn choose_alpha_mode(
    transparent: bool,
    available: &[wgpu::CompositeAlphaMode],
) -> (wgpu::CompositeAlphaMode, bool) {
    let has = |mode| available.contains(&mode);
    if !transparent && has(wgpu::CompositeAlphaMode::Opaque) {
        return (wgpu::CompositeAlphaMode::Opaque, false);
    }
    if has(wgpu::CompositeAlphaMode::PostMultiplied) {
        // Straight alpha: the canvas needs no pre-multiplication.
        return (wgpu::CompositeAlphaMode::PostMultiplied, false);
    }
    if has(wgpu::CompositeAlphaMode::PreMultiplied) {
        return (wgpu::CompositeAlphaMode::PreMultiplied, true);
    }
    // Whatever the platform offers; transparency simply will not engage.
    (
        available
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto),
        false,
    )
}

/// The explicit recovery policy for a failed wgpu surface acquire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceErrorAction {
    Reconfigure,
    Skip,
    Exit,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "публичная сигнатура; SurfaceError приходит по значению из wgpu"
)]
pub fn surface_error_action(error: wgpu::SurfaceError) -> SurfaceErrorAction {
    match error {
        wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated => SurfaceErrorAction::Reconfigure,
        wgpu::SurfaceError::Timeout => SurfaceErrorAction::Skip,
        wgpu::SurfaceError::OutOfMemory => SurfaceErrorAction::Exit,
    }
}

/// Pure translation/state reducer used by `SceneRuntime` for every winit input path.
/// It owns only physical surface dimensions, focus and the Canvas letterbox hit state.
#[derive(Clone, Debug)]
pub struct InputRouter {
    surface: (u32, u32),
    logical_canvas: (u32, u32),
    focused: bool,
    canvas_pointer_inside: bool,
    /// Способ вывода холста активной сцены: от него зависит вьюпорт, по которому мышь переводится в точки холста.
    canvas_mode: crate::scene::CanvasPresentation,
}

impl InputRouter {
    pub fn new(surface: (u32, u32), logical_canvas: (u32, u32)) -> Self {
        Self {
            surface,
            logical_canvas,
            focused: true,
            canvas_pointer_inside: false,
            canvas_mode: crate::scene::CanvasPresentation::Letterbox,
        }
    }

    /// Сообщить, как сейчас выводится холст сцены ([`Scene::presentation`](crate::scene::Scene::presentation)): курсор переводится в точки холста тем же вьюпортом, каким холст нарисован (родной размер 100% — не тем, что целый множитель).
    pub fn set_canvas_mode(&mut self, mode: crate::scene::CanvasPresentation) {
        self.canvas_mode = mode;
    }

    pub fn focused(&self) -> bool {
        self.focused
    }

    fn reset_canvas_pointer(&mut self) {
        self.canvas_pointer_inside = false;
    }

    /// Called by the scene reducer for every Canvas↔GPU or Canvas↔Canvas replacement.
    pub fn on_scene_switch(&mut self) {
        self.reset_canvas_pointer();
    }

    pub fn cursor(&mut self, target: InputTarget, physical: (f64, f64)) -> Option<UiEvent> {
        match target {
            InputTarget::Canvas => {
                let event = route_canvas_cursor(
                    self.canvas_mode,
                    self.surface,
                    self.logical_canvas,
                    physical,
                );
                self.canvas_pointer_inside = event.is_some();
                event
            }
            InputTarget::Gpu(_) => route_cursor(true, self.surface, self.logical_canvas, physical),
        }
    }

    pub fn mouse_button(
        &self,
        target: InputTarget,
        button: MouseButton,
        state: ElementState,
    ) -> Option<UiEvent> {
        let button = map_button(button);
        let state = map_state(state);
        match target {
            InputTarget::Canvas => route_canvas_button(self.canvas_pointer_inside, button, state),
            InputTarget::Gpu(_) => Some(UiEvent::MouseButton { button, state }),
        }
    }

    pub fn key(
        &self,
        code: winit::keyboard::KeyCode,
        state: ElementState,
        repeat: bool,
    ) -> UiEvent {
        UiEvent::Key {
            code,
            state: map_state(state),
            repeat,
        }
    }

    /// Text a key press (or an IME commit) PRODUCED — see [`UiEvent::Text`]. Feeds the same
    /// `UiEvent` stream as every other input, so scenes consume both channels uniformly.
    pub fn text(&self, text: String) -> UiEvent {
        UiEvent::Text(text)
    }

    pub fn wheel(&self, delta: MouseScrollDelta) -> UiEvent {
        UiEvent::Wheel(map_wheel(delta))
    }

    pub fn resize(&mut self, physical_size: (u32, u32)) -> UiEvent {
        self.surface = physical_size;
        self.reset_canvas_pointer();
        UiEvent::Resized { physical_size }
    }

    pub fn scale_factor(&mut self, scale_factor: f64, physical_size: (u32, u32)) -> UiEvent {
        self.surface = physical_size;
        self.reset_canvas_pointer();
        UiEvent::ScaleFactorChanged {
            scale_factor,
            physical_size,
        }
    }

    pub fn focus(&mut self, focused: bool) -> UiEvent {
        self.focused = focused;
        if !focused {
            self.reset_canvas_pointer();
        }
        UiEvent::Focused(focused)
    }

    pub fn close(&self) -> UiEvent {
        UiEvent::Close
    }

    /// The platform's own view of which modifiers are down right now — see
    /// [`UiEvent::Modifiers`] for why an edge-rebuilt copy is not good enough.
    pub fn modifiers(&self, state: &winit::event::Modifiers) -> UiEvent {
        let state = state.state();
        UiEvent::Modifiers {
            shift: state.shift_key(),
            ctrl: state.control_key(),
            alt: state.alt_key(),
            logo: state.super_key(),
        }
    }

    /// Сырое движение устройства для любой GPU-сцены — **не только захваченной.** ⛔ Разность двух
    /// позиций ОС-курсора — другая величина: ОС уже прогнала указатель через кривую ускорения;
    /// оригинал читает относительные счётчики DirectInput (`CMouse::poll`, `0x4AD1AA`) и умножает
    /// на `system.input.sensitivity`. ДЕЙСТВОВАТЬ ли на движение — решение сцены, окно только
    /// доставляет; канвас-сцена по-прежнему не получает (абсолютные координаты).
    pub fn relative(&self, target: InputTarget, delta: (f64, f64)) -> Option<UiEvent> {
        matches!(target, InputTarget::Gpu(_))
            .then_some(())
            .filter(|_| self.focused)
            .map(|()| UiEvent::RelativeMouseMotion { delta })
    }
}

/// The screen-wide tone curve this presenter applies to every canvas it blits, ≙ the hardware gamma
/// ramp a DirectDraw app uploads with `IDirectDrawGammaControl::SetGammaRamp`.
static PRESENT_GAMMA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);

/// Set the screen-wide tone curve exponent — see `PRESENT_GAMMA`. Values are used as `1/gamma`,
/// so `1.0` is the identity and larger values brighten.
pub fn set_present_gamma(gamma: f32) {
    PRESENT_GAMMA.store(gamma.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Хук «раз в кадр» хоста: зовётся из главного цикла перед тиком сцены (меню, загрузка и уровень — одно
/// место). Хост сам ограничивает частоту работы (проверка `system.cfg` раз в секунду).
static FRAME_HOOK: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// Поставить хук кадра (повторный вызов ничего не меняет).
pub fn install_frame_hook(hook: fn()) {
    let _ = FRAME_HOOK.set(hook);
}

/// The current screen-wide tone curve exponent.
#[must_use]
pub fn present_gamma() -> f32 {
    f32::from_bits(PRESENT_GAMMA.load(std::sync::atomic::Ordering::Relaxed))
}

/// Blit полноэкранного треугольника. Альфа-бленд делает композитор ОС (через `alpha_mode`
/// поверхности), поэтому бленд в проходе — REPLACE; `premultiply` лишь премультиплицирует цвет
/// холста для `PreMultiplied`. `blit.x` — этот флаг (float, чтобы uniform был одним `vec4<f32>`),
/// `blit.y` — экспонента [`PRESENT_GAMMA`], `blit.z` — sRGB ли текстура холста. ⛔ `blit.z` важен:
/// на sRGB-поверхности `textureSample` возвращает уже ДЕКОДИРОВАННОЕ в линейное, а рампа оригинала
/// действует на 8-битный гамма-кодированный байт — значение кодируется обратно, пропускается через
/// рампу и декодируется снова.
const SHADER: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> blit: vec4<f32>;
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex
fn vs(@builtin(vertex_index) vi: u32) -> VsOut {
    var p = array<vec2<f32>,3>(vec2<f32>(-1.0,-1.0), vec2<f32>(3.0,-1.0), vec2<f32>(-1.0,3.0));
    let xy = p[vi];
    var o: VsOut;
    o.pos = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>((xy.x + 1.0) * 0.5, (1.0 - xy.y) * 0.5); // texture origin top-left
    return o;
}
fn gamma_to_linear(c: vec3<f32>) -> vec3<f32> {
    let cutoff = c < vec3<f32>(0.04045);
    let low = c / 12.92;
    let high = pow((max(c, vec3<f32>(0.0)) + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, cutoff);
}
fn linear_to_gamma(c: vec3<f32>) -> vec3<f32> {
    let cutoff = c < vec3<f32>(0.0031308);
    let low = c * 12.92;
    let high = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(high, low, cutoff);
}
@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, in.uv);
    var rgb = c.rgb;
    // ⛔ `gamma == 1.0` returns EXACTLY the sampled value -- not "almost". A host that never sets a
    // gamma must be bit-identical to this presenter before the ramp existed, and the sRGB round trip
    // below is only identity to float precision.
    if (blit.y != 1.0) {
        var encoded = rgb;
        if (blit.z > 0.5) { encoded = linear_to_gamma(rgb); }
        let ramped = clamp(pow(clamp(encoded, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / blit.y)), vec3<f32>(0.0), vec3<f32>(1.0));
        rgb = ramped;
        if (blit.z > 0.5) { rgb = gamma_to_linear(ramped); }
    }
    // Alpha is not part of a colour ramp and passes through untouched.
    if (blit.x > 0.5) { return vec4<f32>(rgb * c.a, c.a); }
    return vec4<f32>(rgb, c.a);
}
"#;

/// Левый верхний угол, центрирующий окно `window_size` на экране `monitor_size`. Оригинальный
/// StartUp.exe центрирует лаунчер при создании {ДИЗ sub_41CEF0}: `x =
/// (GetSystemMetrics(SM_CXFULLSCREEN=16) − w) >> 1`, `y = (SM_CYFULLSCREEN=17 − h) >> 1`, прямо в
/// `CreateWindowExA`. ОТСТУПЛЕНИЕ: окно больше экрана прижимается к (0,0), у оригинала координаты
/// отрицательные.
#[must_use]
pub fn centered_position(monitor_size: (u32, u32), window_size: (u32, u32)) -> (i32, i32) {
    let x = monitor_size.0.saturating_sub(window_size.0) / 2;
    let y = monitor_size.1.saturating_sub(window_size.1) / 2;
    (x as i32, y as i32)
}

/// Position `window` at the center of its current monitor; fallback: the primary one (the
/// original's `GetSystemMetrics` is primary-screen by definition). No-op without a monitor.
fn center_on_monitor(window: &Window, el: &ActiveEventLoop) {
    let Some(monitor) = window.current_monitor().or_else(|| el.primary_monitor()) else {
        return;
    };
    let size = window.inner_size();
    let (x, y) = centered_position(
        (monitor.size().width, monitor.size().height),
        (size.width, size.height),
    );
    window.set_outer_position(winit::dpi::Position::Physical(
        winit::dpi::PhysicalPosition::new(x, y),
    ));
}

/// Open the skinned window and run the event loop until a fired action returns `Flow::Close`
/// (or the OS requests close). Blocks the calling thread. Ошибка открытия окна/графики
/// возвращается, а не роняет процесс.
pub fn run<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow>(
    win: SkinnedWindow<A>,
    text: TextRenderer,
    sound: S,
    on_action: F,
) -> Result<(), WindowError> {
    let event_loop = EventLoop::new()?;
    let mut app = Driver {
        win,
        text,
        sound,
        on_action,
        mouse: (0, 0),
        down: false,
        gfx: None,
        started: false,
        anim_last: Instant::now(),
        error: None,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

/// All persistent wgpu state for the presentation path. The `texture` is `w×h` (the skin
/// size); every frame we upload the composited canvas into it and blit it fullscreen.
struct Gfx {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    texture: wgpu::Texture,
    /// Тот же холст с билинейным фильтром: родной размер при окне меньше холста вписывается вниз, а не Nearest-ом.
    linear_bind_group: wgpu::BindGroup,
    /// Размытый фон за холстом меню и его текстура/группа привязок (пересоздаются при смене размера окна).
    backdrop: Option<BackdropGpu>,
    /// Билинейный сэмплер фона (общий с [`Self::linear_bind_group`]).
    linear_sampler: wgpu::Sampler,
    // Kept alive for the lifetime of the surface; the bind group already refers to them
    // internally, so they're not read again after setup.
    #[allow(dead_code)]
    sampler: wgpu::Sampler,
    /// Rewritten every present, because its gamma half tracks [`PRESENT_GAMMA`] and the player can
    /// move that with a slider mid-frame.
    uniform_buffer: wgpu::Buffer,
    /// The premultiply flag the chosen `alpha_mode` settled on, kept so the uniform can be rebuilt
    /// without re-deriving it.
    premultiply: u32,
    /// Whether the presentation texture is an sRGB format, i.e. whether `textureSample` hands the
    /// shader a linear value. See [`SHADER`]'s own doc for why the ramp needs to know.
    srgb_source: bool,
    /// Снимки показанных кадров для разработчика (`KDR_FRAME_SHOTS`, [`crate::frame_shots`]).
    shots: Option<crate::frame_shots::FrameShots>,
}

/// Текстура размытого фона и её привязки; размер — [`crate::backdrop::backdrop_size`] окна.
struct BackdropGpu {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    size: (u32, u32),
}

struct Driver<A, S, F> {
    win: SkinnedWindow<A>,
    text: TextRenderer,
    sound: S,
    on_action: F,
    mouse: (i32, i32),
    down: bool,
    gfx: Option<Gfx>,
    started: bool,
    anim_last: Instant,
    /// Ошибка, на которой `resumed` остановил цикл; `run` вернёт её вызывающему.
    error: Option<WindowError>,
}

impl<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow> ApplicationHandler for Driver<A, S, F> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let (w, h) = (self.win.background.w, self.win.background.h);
        // Decode the app icon (if any) and hand it to winit BEFORE creating the window: this
        // covers the Windows taskbar/window icon and the Linux/X11 window icon. macOS ignores
        // `with_window_icon` (its icon lives in the Dock), so we set that separately below.
        let icon = self.win.icon_png.as_deref().and_then(decode_icon);
        // HiDPI: LOGICAL points, not physical pixels — the same decision the scene window made (see
        // `SceneRuntime::resumed`). A physical request on a factor-2 display opened the launcher at
        // half its intended on-screen size.
        let attrs = Window::default_attributes()
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_title(self.win.title.clone())
            .with_window_icon(icon)
            .with_inner_size(winit::dpi::LogicalSize::new(w, h));
        let window = match el.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.error = Some(e.into());
                el.exit();
                return;
            }
        };
        // The original centers the launcher at creation {ДИЗ sub_41CEF0}; winit otherwise
        // leaves the placement to the OS. HiDPI note: `inner_size` is PHYSICAL, matching the
        // monitor's physical size, so the arithmetic is scale-independent.
        center_on_monitor(&window, el);

        // macOS Dock icon: winit's window icon is a no-op here, so drive AppKit directly.
        #[cfg(target_os = "macos")]
        if let Some(png) = self.win.icon_png.as_deref() {
            set_macos_dock_icon(png);
        }

        // The legacy shaped-window path is the launcher: always transparent.
        match create_gfx(window, w, h, true) {
            Ok(gfx) => self.gfx = Some(gfx),
            Err(e) => {
                self.error = Some(e);
                el.exit();
                return;
            }
        }
        if !self.started {
            self.started = true;
            if let Some(p) = &self.win.start_sound {
                self.sound.play_oneshot(p);
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(size) => {
                if let Some(g) = &mut self.gfx {
                    let (width, height) = clamp_surface_size(&g.device, size.width, size.height);
                    g.config.width = width;
                    g.config.height = height;
                    g.surface.configure(&g.device, &g.config);
                    g.window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = self.canvas_mouse(position);
                self.dispatch_move();
                self.request_redraw();
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                self.down = state == ElementState::Pressed;
                if self.down {
                    // window drag if pressed outside all hotspots but inside the window
                    let (x, y) = self.mouse;
                    let on_hotspot = self.win.hotspots.iter().any(|h| h.rect.contains(x, y));
                    if !on_hotspot {
                        if let Some(g) = &self.gfx {
                            let _ = g.window.drag_window();
                        }
                    }
                    self.dispatch_move();
                } else {
                    self.dispatch_release(el);
                }
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => self.present(),
            _ => {}
        }
    }

    /// Drive the slideshow's `delay`-second auto-advance (the profile's `animation { delay = N }`).
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(ss) = &mut self.win.slideshow {
            if ss.images.len() > 1 {
                let delay = Duration::from_secs(ss.delay_secs.max(1));
                if self.anim_last.elapsed() >= delay {
                    ss.advance();
                    self.anim_last = Instant::now();
                    if let Some(g) = &self.gfx {
                        g.window.request_redraw();
                    }
                }
                el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(
                    self.anim_last + delay,
                ));
            }
        }
    }
}

/// Ошибка открытия окна и графики: вместо паники в `resumed`/`run`.
#[derive(Debug, thiserror::Error)]
pub enum WindowError {
    #[error("event loop: {0}")]
    EventLoop(#[from] winit::error::EventLoopError),
    #[error("window: {0}")]
    CreateWindow(#[from] winit::error::OsError),
    #[error("create_surface: {0}")]
    CreateSurface(#[from] wgpu::CreateSurfaceError),
    #[error("no wgpu adapter")]
    NoAdapter,
    #[error("no wgpu device: {0}")]
    NoDevice(#[from] wgpu::RequestDeviceError),
    #[error("surface reports no texture formats")]
    NoSurfaceFormat,
}

/// Поверхность, адаптер, устройство и очередь wgpu для окна.
struct GpuContext {
    surface: wgpu::Surface<'static>,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// Build all persistent wgpu state for a window whose presentation texture is `tex_w × tex_h`.
/// (Extracted verbatim from the original `Driver::resumed`; the only change is that the skin
/// dimensions become the `tex_w`/`tex_h` parameters and it returns the `Gfx` instead of storing it.)
fn create_gfx(
    window: Arc<Window>,
    tex_w: u32,
    tex_h: u32,
    transparent: bool,
) -> Result<Gfx, WindowError> {
    let GpuContext {
        surface,
        adapter,
        device,
        queue,
    } = init_wgpu(&window)?;
    let (config, premultiply) =
        configure_surface(&window, &surface, &adapter, &device, transparent)?;

    // ---- Skin texture (w×h), sampler, uniform, bind group, pipeline ----
    let tex_format = if config.format.is_srgb() {
        wgpu::TextureFormat::Bgra8UnormSrgb
    } else {
        wgpu::TextureFormat::Bgra8Unorm
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("skin"),
        size: wgpu::Extent3d {
            width: tex_w.max(1),
            height: tex_h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: tex_format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let tex_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("skin"),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        mipmap_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    // One `vec4<f32>`: the premultiply flag, the present gamma, two words of padding.
    // `COPY_DST` because the gamma half moves at runtime -- the player drags a slider.
    let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("blit"),
        contents: &blit_uniform(premultiply, tex_format.is_srgb()),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let (pipeline, bind_group) =
        create_blit_pipeline(&device, config.format, &tex_view, &sampler, &uniform_buffer);
    let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("skin linear"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::FilterMode::Nearest,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });
    let linear_bind_group = blit_bind_group(
        &device,
        &pipeline,
        &tex_view,
        &linear_sampler,
        &uniform_buffer,
    );

    let shots = crate::frame_shots::FrameShots::from_env()
        .filter(|_| config.usage.contains(wgpu::TextureUsages::COPY_SRC));
    Ok(Gfx {
        window,
        surface,
        device,
        queue,
        config,
        pipeline,
        bind_group,
        texture,
        linear_bind_group,
        backdrop: None,
        linear_sampler,
        sampler,
        uniform_buffer,
        premultiply,
        shots,
        srgb_source: tex_format.is_srgb(),
    })
}

/// wgpu init (block on the async adapter/device requests).
fn init_wgpu(window: &Arc<Window>) -> Result<GpuContext, WindowError> {
    let instance = wgpu::Instance::default();
    let surface = instance.create_surface(window.clone())?;
    let (adapter, device, queue) = pollster::block_on(async {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                force_fallback_adapter: false,
                compatible_surface: Some(&surface),
            })
            .await
            .ok_or(WindowError::NoAdapter)?;
        // Лог игрока (`kdgame::core::logging`) должен называть видеокарту: без неё разбор «не запускается/артефакты» слеп.
        let info = adapter.get_info();
        eprintln!(
            "kdrport: GPU adapter: {} ({:?}, {:?}), driver \"{}\" {}",
            info.name, info.backend, info.device_type, info.driver, info.driver_info
        );
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("skin_ui"),
                    required_features: wgpu::Features::empty(),
                    // Нижний downlevel-пол ради переносимости, но реальный потолок размера текстуры
                    // адаптера: поверхность — текстура, а downlevel-лимит 2048 меньше обычного окна
                    // рабочего стола на HiDPI и ронял валидацию `Surface::configure` (процесс падал
                    // при ресайзе).
                    required_limits: wgpu::Limits::downlevel_defaults()
                        .using_resolution(adapter.limits()),
                    memory_hints: wgpu::MemoryHints::default(),
                },
                None,
            )
            .await?;
        Ok::<_, WindowError>((adapter, device, queue))
    })?;
    Ok(GpuContext {
        surface,
        adapter,
        device,
        queue,
    })
}

/// Surface config: size = actual physical inner size (matches the window on any DPI).
/// Возвращает конфигурацию и флаг premultiply выбранного `alpha_mode`.
fn configure_surface(
    window: &Window,
    surface: &wgpu::Surface<'static>,
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    transparent: bool,
) -> Result<(wgpu::SurfaceConfiguration, u32), WindowError> {
    let size = window.inner_size();
    let (sw, sh) = (size.width.max(1), size.height.max(1));
    let caps = surface.get_capabilities(adapter);
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| *f == wgpu::TextureFormat::Bgra8UnormSrgb)
        .or_else(|| caps.formats.first().copied())
        .ok_or(WindowError::NoSurfaceFormat)?;
    // A transparent (shaped) window needs the compositor to honour per-pixel alpha; an opaque one
    // must NOT be composited by alpha at all. See `choose_alpha_mode`.
    let (alpha_mode, premultiply) = {
        let (mode, premultiply) = choose_alpha_mode(transparent, &caps.alpha_modes);
        (mode, u32::from(premultiply))
    };
    eprintln!(
        "skin_ui/wgpu: alpha_mode={alpha_mode:?} format={format:?} premultiply={premultiply} \
             (available alpha_modes={:?})",
        caps.alpha_modes
    );
    let (sw, sh) = clamp_surface_size(device, sw, sh);
    // Снимки кадров (`KDR_FRAME_SHOTS`) читают поверхность обратно: только по просьбе разработчика и если ОС это позволяет.
    let usage = if std::env::var_os(crate::frame_shots::DIR_VAR).is_some()
        && caps.usages.contains(wgpu::TextureUsages::COPY_SRC)
    {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    };
    let config = wgpu::SurfaceConfiguration {
        usage,
        format,
        width: sw,
        height: sh,
        present_mode: wgpu::PresentMode::Fifo,
        desired_maximum_frame_latency: 2,
        alpha_mode,
        view_formats: vec![],
    };
    surface.configure(device, &config);
    Ok((config, premultiply))
}

/// Раскладка привязок, bind group и конвейер fullscreen-блита текстуры скина.
/// Привязки блита (текстура, сэмплер, uniform) к уже созданному конвейеру: раскладка берётся у него.
fn blit_bind_group(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    tex_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform_buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("skin extra"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform_buffer.as_entire_binding(),
            },
        ],
    })
}

fn create_blit_pipeline(
    device: &wgpu::Device,
    target_format: wgpu::TextureFormat,
    tex_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform_buffer: &wgpu::Buffer,
) -> (wgpu::RenderPipeline, wgpu::BindGroup) {
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("skin"),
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
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("skin"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform_buffer.as_entire_binding(),
            },
        ],
    });

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("skin"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("skin"),
        bind_group_layouts: &[&bgl],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("skin"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs",
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs",
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });
    (pipeline, bind_group)
}

impl<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow> Driver<A, S, F> {
    fn request_redraw(&self) {
        if let Some(g) = &self.gfx {
            g.window.request_redraw();
        }
    }

    /// A physical cursor position in HOTSPOT (canvas) pixels: physical ÷ live scale factor.
    /// Hotspot rects are authored in the background canvas's own pixels, so on a factor-2 display
    /// the raw physical position would only ever reach the top-left quadrant of the skin.
    fn canvas_mouse(&self, position: winit::dpi::PhysicalPosition<f64>) -> (i32, i32) {
        let scale = self
            .gfx
            .as_ref()
            .map(|g| g.window.scale_factor())
            .unwrap_or(1.0);
        ((position.x / scale) as i32, (position.y / scale) as i32)
    }

    fn dispatch_move(&mut self) {
        let (x, y) = self.mouse;
        let down = self.down;
        for h in &mut self.win.hotspots {
            let fx = h.on_mouse(x, y, down);
            if fx.play_over {
                if let Some(p) = &h.sounds.mouse_over {
                    self.sound.play_hover(p);
                }
            }
        }
    }

    fn dispatch_release(&mut self, el: &ActiveEventLoop) {
        let (x, y) = self.mouse;
        let mut fired: Option<A> = None;
        let mut click_snd: Option<std::path::PathBuf> = None;
        for h in &mut self.win.hotspots {
            let fx = h.on_release(x, y);
            if fx.play_click {
                click_snd = h.sounds.mouse_click.clone();
            }
            if fx.fire {
                fired = Some(h.action.clone());
            }
        }
        if let Some(p) = click_snd {
            self.sound.play_oneshot(&p);
        }
        if let Some(a) = fired {
            if (self.on_action)(a) == Flow::Close {
                el.exit();
            }
        }
    }

    fn present(&mut self) {
        let frame = self.win.render(&self.text);
        let _ = present_canvas(
            self.gfx.as_mut(),
            &frame,
            None,
            crate::scene::CanvasPresentation::Letterbox,
            true,
        );
    }
}

/// The 16 bytes behind the shader's `blit` uniform: premultiply flag, present gamma, whether the
/// canvas texture is sRGB, padding.
fn blit_uniform(premultiply: u32, srgb_source: bool) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    bytes[0..4].copy_from_slice(&(premultiply as f32).to_le_bytes());
    bytes[4..8].copy_from_slice(&present_gamma().to_le_bytes());
    bytes[8..12].copy_from_slice(&f32::from(u8::from(srgb_source)).to_le_bytes());
    bytes
}

/// Upload a composited canvas into the presentation texture and blit it. Shared by both drivers.
fn present_canvas(
    gfx: Option<&mut Gfx>,
    frame: &crate::raster::Canvas,
    viewport: Option<Viewport>,
    mode: crate::scene::CanvasPresentation,
    drawable: bool,
) -> Option<SurfaceErrorAction> {
    let g = gfx?;
    // The tone curve can have moved since the last frame (the player is dragging the gamma slider),
    // so the uniform is refreshed here rather than only at setup.
    g.queue.write_buffer(
        &g.uniform_buffer,
        0,
        &blit_uniform(g.premultiply, g.srgb_source),
    );
    // Canvas.px is 0xAARRGGBB little-endian == B,G,R,A bytes in memory, matching the
    // Bgra8 texture. No unsafe: expand each u32 to its 4 LE bytes.
    let bytes: Vec<u8> = frame.px.iter().flat_map(|p| p.to_le_bytes()).collect();
    g.queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &g.texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &bytes,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(frame.w * 4),
            rows_per_image: Some(frame.h),
        },
        wgpu::Extent3d {
            width: frame.w,
            height: frame.h,
            depth_or_array_layers: 1,
        },
    );

    // Размытый фон нужен, только когда у холста меню есть поля: на кратном холсту окне (1600×1200) он не строится вовсе.
    let surface_size = (g.config.width, g.config.height);
    let backdrop_percent = mode.backdrop_percent();
    let wants_backdrop = backdrop_percent.is_some()
        && viewport.is_some_and(|v| {
            v.width != 0 && v.height != 0 && (v.width < surface_size.0 || v.height < surface_size.1)
        });
    if wants_backdrop {
        upload_backdrop(g, frame, surface_size, backdrop_percent.unwrap_or(100));
    }
    let output = match g.surface.get_current_texture() {
        Ok(o) => o,
        Err(error) => {
            let action = surface_error_action(error);
            match action {
                SurfaceErrorAction::Reconfigure if drawable => {
                    g.surface.configure(&g.device, &g.config)
                }
                SurfaceErrorAction::Exit => eprintln!("skin_ui/wgpu: out of memory"),
                SurfaceErrorAction::Reconfigure | SurfaceErrorAction::Skip => {}
            }
            return Some(action);
        }
    };
    let view = output
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = g
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("skin"),
        });
    {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("skin"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                ops: wgpu::Operations {
                    // Legacy shaped windows retain transparent clearing; letterboxed Canvas scenes
                    // explicitly clear their complete surface black before drawing the viewport.
                    load: wgpu::LoadOp::Clear(if viewport.is_some() {
                        wgpu::Color::BLACK
                    } else {
                        wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        let drawable = viewport.is_none_or(|viewport| viewport.width != 0 && viewport.height != 0);
        if let Some(viewport) =
            viewport.filter(|viewport| viewport.width != 0 && viewport.height != 0)
        {
            rpass.set_viewport(
                viewport.x as f32,
                viewport.y as f32,
                viewport.width as f32,
                viewport.height as f32,
                0.0,
                1.0,
            );
        }
        if drawable {
            rpass.set_pipeline(&g.pipeline);
            if let (true, Some(backdrop)) = (wants_backdrop, g.backdrop.as_ref()) {
                // Сначала фон на всё окно (билинейно растянутая маленькая картинка), затем чёткий холст поверх.
                rpass.set_viewport(
                    0.0,
                    0.0,
                    surface_size.0 as f32,
                    surface_size.1 as f32,
                    0.0,
                    1.0,
                );
                rpass.set_bind_group(0, &backdrop.bind_group, &[]);
                rpass.draw(0..3, 0..1);
                if let Some(viewport) = viewport {
                    rpass.set_viewport(
                        viewport.x as f32,
                        viewport.y as f32,
                        viewport.width as f32,
                        viewport.height as f32,
                        0.0,
                        1.0,
                    );
                }
            }
            // Родной размер вписывается ВНИЗ билинейно (окно меньше холста); во всех прочих случаях целый множитель — Nearest.
            let downscaled = matches!(
                mode,
                crate::scene::CanvasPresentation::Native
                    | crate::scene::CanvasPresentation::NativeBlurred(_)
            ) && viewport.is_some_and(|v| v.width < frame.w || v.height < frame.h);
            rpass.set_bind_group(
                0,
                if downscaled {
                    &g.linear_bind_group
                } else {
                    &g.bind_group
                },
                &[],
            );
            rpass.draw(0..3, 0..1);
        }
    }
    let shot = g
        .shots
        .as_mut()
        .and_then(crate::frame_shots::FrameShots::due)
        .and_then(|path| {
            crate::frame_shots::copy_frame(&g.device, &mut encoder, &output.texture, path)
        });
    g.queue.submit(std::iter::once(encoder.finish()));
    if let Some(shot) = shot {
        shot.finish(&g.device);
    }
    output.present();
    None
}

/// Строит размытый фон из `frame` для окна `surface_size` и кладёт в текстуру [`BackdropGpu`] (создаёт заново при смене размера).
fn upload_backdrop(
    g: &mut Gfx,
    frame: &crate::raster::Canvas,
    surface_size: (u32, u32),
    percent: u8,
) {
    let small = crate::backdrop::blurred_backdrop(frame, surface_size, percent);
    if g.backdrop
        .as_ref()
        .is_none_or(|b| b.size != (small.w, small.h))
    {
        let texture = g.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("skin backdrop"),
            size: wgpu::Extent3d {
                width: small.w,
                height: small.h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: g.texture.format(),
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = blit_bind_group(
            &g.device,
            &g.pipeline,
            &view,
            &g.linear_sampler,
            &g.uniform_buffer,
        );
        g.backdrop = Some(BackdropGpu {
            texture,
            bind_group,
            size: (small.w, small.h),
        });
    }
    if let Some(backdrop) = g.backdrop.as_ref() {
        let bytes: Vec<u8> = small.px.iter().flat_map(|p| p.to_le_bytes()).collect();
        g.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &backdrop.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &bytes,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(small.w * 4),
                rows_per_image: Some(small.h),
            },
            wgpu::Extent3d {
                width: small.w,
                height: small.h,
                depth_or_array_layers: 1,
            },
        );
    }
}

// Scene driver: Canvas and direct-GPU scenes share one winit window and one wgpu device.
use crate::scene::{
    CursorMode, GpuFrame, SceneCmd, SceneCtx, SceneDriver, SceneNode, UiElementState, UiEvent,
    UiMouseButton, UiWheelDelta,
};

/// Window creation policy for a swappable scene application. `initial_size` is in LOGICAL points
/// (the window is created from it through `LogicalSize`, so a HiDPI display gets a window of the
/// intended ON-SCREEN size); `logical_canvas` is the fixed Canvas the menu scenes render at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowPolicy {
    /// Оконный режим: размер окна в логических точках. Полноэкранный: РАЗРЕШЕНИЕ КАДРА GPU-сцены ([`crate::frame_target`]); кадр рисуется в этом размере и растягивается на экран, режим монитора не меняется.
    pub initial_size: (u32, u32),
    /// Размер «по экрану»: `initial_size` — только запасной (монитор не найден); настоящий размер берётся у монитора при создании окна ([`screen_fit_size`]).
    pub fit_screen: bool,
    pub logical_canvas: (u32, u32),
    pub resizable: bool,
    pub transparent: bool,
    pub fullscreen: bool,
    /// Эксклюзивный полный экран (только при `fullscreen`): монитор переключается, только если у него есть режим ТОЧНО `initial_size` (физические пиксели; кадр равен режиму). Иначе в журнал идёт строка о причине, и игра выводится как «без рамки»: кадр `initial_size` растягивается на экран.
    pub exclusive: bool,
    /// Открыть оконное приложение развёрнутым (не при `fullscreen`).
    pub maximized: bool,
    /// PNG иконки окна: заголовок/панель задач (Windows, Linux) и Dock (macOS). `None` — иконка платформы по умолчанию.
    pub icon_png: Option<&'static [u8]>,
}

impl Default for WindowPolicy {
    fn default() -> Self {
        Self {
            initial_size: (800, 600),
            fit_screen: false,
            logical_canvas: (800, 600),
            resizable: false,
            transparent: true,
            fullscreen: false,
            exclusive: false,
            maximized: false,
            icon_png: None,
        }
    }
}

/// Запуск сменяемого приложения CPU-Canvas/прямых wgpu-сцен: смена сцены переиспользует то же окно,
/// поверхность, device и queue; прямая GPU-ветка жизненного цикла презентации не владеет, лишь
/// кодирует в единственный command encoder драйвера. `on_shutdown` — `Shell::~Shell` порта
/// (`sub_4AE740`), по которому оригинал безусловно перезаписывает `system.cfg` на выходе;
/// вызывается ровно раз из [`ApplicationHandler::exiting`], не после возврата `run_app`: на macOS
/// `Cmd+Q`/Dock Quit завершают процесс в AppKit после `exiting()`, и `run_app` не возвращается, а
/// кооперативные пути `ActiveEventLoop::exit()` (заголовок окна, `SceneCmd::Quit`) тоже сначала
/// стреляют `exiting()` — один вызов покрывает все выходы.
pub fn run_scenes<S: SoundPlayer>(
    initial: SceneNode,
    text: TextRenderer,
    sound: S,
    policy: WindowPolicy,
    on_shutdown: impl FnOnce() + 'static,
) -> Result<(), WindowError> {
    let event_loop = EventLoop::new()?;
    let mut app = SceneRuntime {
        driver: SceneDriver::new(initial),
        text,
        sound,
        policy,
        gfx: None,
        last: Instant::now(),
        limiter: crate::frame_limiter::FrameLimiter::new(),
        epoch: Instant::now(),
        logic_stamp: None,
        input: InputRouter::new(policy.initial_size, policy.logical_canvas),
        surface_state: SurfaceState::new(policy.initial_size),
        on_shutdown: Some(Box::new(on_shutdown)),
        cursor_grabbed: false,
        error: None,
        requested_frame: None,
        offscreen: None,
        video_kind: crate::frame_target::VideoKind::Windowed,
        last_video_log: None,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

/// Реализация [`crate::scene::Presenter`] поверх живой поверхности — ≙ `sub_4931C0` (`jmp
/// dword_70D994`), ручной Present оригинала: живёт один заход в сцену ([`SceneRuntime::with_scene`]
/// собирает из `&mut Gfx`), делает то же, что обычный путь драйвера ([`SceneRuntime::present`],
/// ветка `Canvas`), по требованию сцены. ⚠️ Ошибку поверхности глотает (`Reconfigure` в
/// [`present_canvas`] уже отработает); `ActiveEventLoop` не передан намеренно: ближайший штатный
/// present сам сообщит об ошибке и вправе вызвать `el.exit()`.
struct LivePresenter<'a> {
    gfx: &'a mut Gfx,
    logical_canvas: (u32, u32),
    mode: crate::scene::CanvasPresentation,
    drawable: bool,
}

impl LivePresenter<'_> {
    fn present_as(
        &mut self,
        canvas: &crate::raster::Canvas,
        mode: crate::scene::CanvasPresentation,
    ) {
        if !self.drawable {
            return;
        }
        let viewport = canvas_viewport(
            mode,
            (self.gfx.config.width, self.gfx.config.height),
            self.logical_canvas,
        );
        let _ = present_canvas(Some(&mut *self.gfx), canvas, Some(viewport), mode, true);
    }
}

impl crate::scene::Presenter for LivePresenter<'_> {
    fn present(&mut self, canvas: &crate::raster::Canvas) {
        self.present_as(canvas, self.mode);
    }
    fn present_native(&mut self, canvas: &crate::raster::Canvas) {
        self.present_as(canvas, crate::scene::CanvasPresentation::Native);
    }
    fn present_in(
        &mut self,
        canvas: &crate::raster::Canvas,
        mode: crate::scene::CanvasPresentation,
    ) {
        self.present_as(canvas, mode);
    }
}

/// Внеэкранный кадр GPU-сцены и всё для его растягивания на поверхность. Проход растягивания — тот же шейдер, что у холста, но с единичной гаммой и без премультипликации: сцена уже вывела пиксели в окончательном виде, повторять рампу нельзя.
struct Offscreen {
    size: (u32, u32),
    format: wgpu::TextureFormat,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    // Привязки ссылаются на текстуру и буфер внутри; держим их живыми.
    _texture: wgpu::Texture,
    _uniform: wgpu::Buffer,
}

impl Offscreen {
    fn new(gfx: &Gfx, size: (u32, u32)) -> Self {
        let format = gfx.config.format;
        let texture = gfx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kdrport frame"),
            size: wgpu::Extent3d {
                width: size.0.max(1),
                height: size.1.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        // premultiply = 0, гамма = 1 (точное тождество в шейдере), sRGB ли источник.
        let mut bytes = [0u8; 16];
        bytes[4..8].copy_from_slice(&1.0f32.to_le_bytes());
        bytes[8..12].copy_from_slice(&f32::from(u8::from(format.is_srgb())).to_le_bytes());
        let uniform = gfx
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("kdrport frame blit"),
                contents: &bytes,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bind_group = blit_bind_group(
            &gfx.device,
            &gfx.pipeline,
            &view,
            &gfx.linear_sampler,
            &uniform,
        );
        Self {
            size,
            format,
            view,
            bind_group,
            _texture: texture,
            _uniform: uniform,
        }
    }
}

struct SceneRuntime<S> {
    driver: SceneDriver,
    text: TextRenderer,
    sound: S,
    policy: WindowPolicy,
    gfx: Option<Gfx>,
    last: Instant,
    /// Ограничитель кадров оригинала (`sub_4AF4A0`): спит в конце кадра, если частота выше 100 кадров/с.
    limiter: crate::frame_limiter::FrameLimiter,
    /// Начало отсчёта часов логики для `limiter`.
    epoch: Instant,
    /// Часы начала логики прошлого кадра (секунды от `epoch`); `None` до первого кадра.
    logic_stamp: Option<f64>,
    input: InputRouter,
    surface_state: SurfaceState,
    /// Taken (and run) exactly once from [`ApplicationHandler::exiting`]. See [`run_scenes`].
    on_shutdown: Option<Box<dyn FnOnce()>>,
    /// Whether the pointer is currently grabbed — the edge [`Self::apply_cursor`] needs to place
    /// the OS pointer inside the window exactly once, and not on every frame. See there.
    cursor_grabbed: bool,
    /// Ошибка, на которой `resumed` остановил цикл; `run_scenes` вернёт её вызывающему.
    error: Option<WindowError>,
    /// Разрешение кадра, выбранное игроком, если GPU-сцена рисует не прямо в поверхность (полный экран без смены режима монитора); `None` — кадр равен поверхности.
    requested_frame: Option<(u32, u32)>,
    /// Внеэкранная цель кадра GPU-сцены и растягивание её на поверхность; живёт, пока `requested_frame` даёт размер, отличный от поверхности.
    offscreen: Option<Offscreen>,
    /// Как порт выводит картинку: для строки журнала.
    video_kind: crate::frame_target::VideoKind,
    /// Последняя записанная строка о видеорежиме (повторять её при каждом событии не нужно).
    last_video_log: Option<String>,
}

impl<S: SoundPlayer> SceneRuntime<S> {
    fn request_redraw(&self) {
        if self.surface_state.drawable() {
            if let Some(g) = &self.gfx {
                g.window.request_redraw();
            }
        }
    }

    fn apply(&mut self, cmd: SceneCmd, el: &ActiveEventLoop) {
        if matches!(cmd, SceneCmd::Quit) {
            el.exit();
            return;
        }
        let switched = matches!(&cmd, SceneCmd::Switch(_));
        if self.driver.apply(cmd) {
            if switched {
                self.input.on_scene_switch();
            }
            self.request_redraw();
        }
        self.apply_cursor();
    }

    fn apply_cursor(&mut self) {
        let Some(gfx) = &self.gfx else { return };
        let mode = self.driver.cursor_mode();
        let focused = self.input.focused();
        let captured = focused && mode == CursorMode::Captured;
        if captured {
            // Locked is best for FPS controls; some Wayland/X11 backends only offer Confined.
            // (winit 0.30: macOS/Wayland/X11 implement `Locked`, Windows only `Confined`.)
            if gfx.window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                let _ = gfx.window.set_cursor_grab(CursorGrabMode::Confined);
            }
            gfx.window.set_cursor_visible(false);
            // ⛔ Варпа указателя в центр окна НЕТ намеренно: захват совпадает с жестом камеры
            // (`GameScene::cursor_mode`) — начинается нажатием кнопки в нашем окне, указатель
            // заведомо внутри; варп развёл бы замороженную позицию `Locked` и замороженный курсор
            // сцены, и первое `CursorPosition` после отпускания телепортировало бы курсор в
            // середину экрана.
            self.cursor_grabbed = true;
        } else {
            self.cursor_grabbed = false;
            let _ = gfx.window.set_cursor_grab(CursorGrabMode::None);
            // [`CursorMode::Hidden`] hides the OS arrow WITHOUT grabbing, so a scene that blits its
            // own cursor picture is not drawn on top of the system one.
            gfx.window
                .set_cursor_visible(!(focused && mode == CursorMode::Hidden));
        }
    }

    /// Живой [`Presenter`](crate::scene::Presenter) на время ОДНОГО захода в сцену ([`LivePresenter`]). Поля разбираются
    /// вручную: `gfx` и `driver` — соседние поля, а сцена и презентер держат `&mut` одновременно.
    fn with_scene<R>(&mut self, body: impl FnOnce(&mut SceneNode, &mut SceneCtx<'_>) -> R) -> R {
        let SceneRuntime {
            driver,
            text,
            sound,
            policy,
            gfx,
            surface_state,
            ..
        } = self;
        let drawable = surface_state.drawable();
        let logical_canvas = policy.logical_canvas;
        let mode = match driver.scene() {
            SceneNode::Canvas(scene) => scene.presentation(),
            SceneNode::Gpu(_) => crate::scene::CanvasPresentation::Letterbox,
        };
        let mut live = gfx.as_mut().map(|gfx| LivePresenter {
            gfx,
            logical_canvas,
            mode,
            drawable,
        });
        let mut ctx = SceneCtx {
            sound: &*sound,
            text: &*text,
            present: live
                .as_mut()
                .map(|presenter| presenter as &mut dyn crate::scene::Presenter),
        };
        body(driver.scene_mut(), &mut ctx)
    }

    /// Размер кадра GPU-сцены, если она рисует во внеэкранную цель: выбранное разрешение, зажатое по поверхности и пределу текстуры ([`crate::frame_target::choose_frame_size`]). `None` — кадр равен поверхности, обычный путь без лишнего прохода.
    fn offscreen_frame_size(&self) -> Option<(u32, u32)> {
        let requested = self.requested_frame?;
        let gfx = self.gfx.as_ref()?;
        let surface = (gfx.config.width, gfx.config.height);
        let max = gfx.device.limits().max_texture_dimension_2d;
        let frame = crate::frame_target::choose_frame_size(requested, surface, max);
        crate::frame_target::needs_offscreen(frame, surface).then_some(frame)
    }

    /// Строка журнала о видеорежиме: режим, размер экрана, размер кадра. Пишется при старте и когда размеры поменялись (окно в оконном режиме не в счёт: его тянет рука).
    /// Размер «по экрану»: монитор, на котором откроется окно (главный, иначе первый), и
    /// [`screen_fit_size`]. Монитора нет — остаётся запасной `initial_size`. Один раз: дальше
    /// окно ведёт ОС (пересоздание после `suspended` берёт уже найденный размер).
    fn fit_policy_to_screen(&mut self, el: &ActiveEventLoop) {
        self.policy.fit_screen = false;
        let Some(monitor) = el
            .primary_monitor()
            .or_else(|| el.available_monitors().next())
        else {
            eprintln!(
                "kdrport video: размер по экрану — монитор не найден, {}x{}",
                self.policy.initial_size.0, self.policy.initial_size.1
            );
            return;
        };
        let size = monitor.size();
        let fitted = screen_fit_size(
            self.policy.fullscreen,
            (size.width, size.height),
            monitor.scale_factor(),
            self.policy.logical_canvas,
        );
        eprintln!(
            "kdrport video: размер по экрану — монитор {}x{} (масштаб {}), {} {}x{}",
            size.width,
            size.height,
            monitor.scale_factor(),
            if self.policy.fullscreen {
                "кадр"
            } else {
                "окно"
            },
            fitted.0,
            fitted.1
        );
        self.policy.initial_size = fitted;
    }

    fn log_video(&mut self) {
        if self.video_kind == crate::frame_target::VideoKind::Windowed {
            return;
        }
        let Some(gfx) = &self.gfx else { return };
        let surface = (gfx.config.width, gfx.config.height);
        if surface.0 == 0 || surface.1 == 0 {
            return;
        }
        let frame = self.offscreen_frame_size().unwrap_or(surface);
        let line = crate::frame_target::video_log_line(self.video_kind, surface, frame);
        if self.last_video_log.as_deref() != Some(line.as_str()) {
            eprintln!("{line}");
            self.last_video_log = Some(line);
        }
    }

    /// Событие глазами активной сцены: GPU-сцене при внеэкранном кадре курсор и размеры отдаются в пикселях КАДРА ([`crate::frame_target::retarget_event`]); холст-сцены масштабируются своим путём и видят событие как есть.
    fn scene_event(&self, event: UiEvent) -> UiEvent {
        match (self.driver.scene(), self.offscreen_frame_size(), &self.gfx) {
            (SceneNode::Gpu(_), Some(frame), Some(gfx)) => crate::frame_target::retarget_event(
                event,
                (gfx.config.width, gfx.config.height),
                frame,
            ),
            _ => event,
        }
    }

    fn dispatch(&mut self, event: UiEvent, el: &ActiveEventLoop) {
        let event = self.scene_event(event);
        let cmd = self.with_scene(|scene, ctx| match scene {
            SceneNode::Canvas(scene) => scene.on_event(event, ctx),
            SceneNode::Gpu(scene) => scene.on_event(event, ctx),
        });
        self.apply(cmd, el);
    }

    fn tick(&mut self, dt: Duration, el: &ActiveEventLoop) {
        let cmd = self.with_scene(|scene, ctx| match scene {
            SceneNode::Canvas(scene) => scene.tick(dt, ctx),
            SceneNode::Gpu(scene) => scene.tick(dt, ctx),
        });
        self.apply(cmd, el);
    }

    fn input_target(&self) -> InputTarget {
        match self.driver.scene() {
            SceneNode::Canvas(_) => InputTarget::Canvas,
            SceneNode::Gpu(scene) => InputTarget::Gpu(scene.cursor_mode()),
        }
    }

    fn sync_surface_size(&mut self, physical_size: (u32, u32)) {
        self.surface_state.resize(physical_size);
        if !self.surface_state.drawable() {
            return;
        }
        if let Some(gfx) = &mut self.gfx {
            let (width, height) = clamp_surface_size(&gfx.device, physical_size.0, physical_size.1);
            gfx.config.width = width;
            gfx.config.height = height;
            gfx.surface.configure(&gfx.device, &gfx.config);
        }
        self.log_video();
    }

    fn present(&mut self, el: &ActiveEventLoop) {
        if !self.surface_state.drawable() {
            return;
        }
        let frame_size = if matches!(self.driver.scene(), SceneNode::Gpu(_)) {
            self.offscreen_frame_size()
        } else {
            None
        };
        let Some(gfx) = self.gfx.as_mut() else { return };
        // Внеэкранная цель по размеру кадра; пересоздаётся при смене размера или формата, не нужна — освобождается.
        match frame_size {
            Some(size) => {
                if self
                    .offscreen
                    .as_ref()
                    .is_none_or(|o| o.size != size || o.format != gfx.config.format)
                {
                    self.offscreen = Some(Offscreen::new(gfx, size));
                }
            }
            None => self.offscreen = None,
        }
        let offscreen = self.offscreen.as_ref();
        match self.driver.scene_mut() {
            SceneNode::Canvas(scene) => {
                let frame = {
                    let mut ctx = SceneCtx {
                        sound: &self.sound,
                        text: &self.text,
                        present: None,
                    };
                    scene.render(&mut ctx)
                };
                let mode = scene.presentation();
                let viewport = canvas_viewport(
                    mode,
                    (gfx.config.width, gfx.config.height),
                    self.policy.logical_canvas,
                );
                if matches!(
                    present_canvas(
                        Some(gfx),
                        &frame,
                        Some(viewport),
                        mode,
                        self.surface_state.drawable(),
                    ),
                    Some(SurfaceErrorAction::Exit)
                ) {
                    el.exit();
                }
            }
            SceneNode::Gpu(scene) => {
                let output = match gfx.surface.get_current_texture() {
                    Ok(output) => output,
                    Err(error) => match surface_error_action(error) {
                        SurfaceErrorAction::Reconfigure => {
                            if self.surface_state.drawable() {
                                gfx.surface.configure(&gfx.device, &gfx.config);
                            }
                            return;
                        }
                        SurfaceErrorAction::Skip => return,
                        SurfaceErrorAction::Exit => {
                            eprintln!("skin_ui/wgpu: out of memory");
                            el.exit();
                            return;
                        }
                    },
                };
                let surface_view = output
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                // Сцена рисует либо прямо в поверхность, либо в внеэкранный кадр выбранного размера.
                let color = offscreen.map_or(&surface_view, |o| &o.view);
                let (frame_width, frame_height) =
                    offscreen.map_or((gfx.config.width, gfx.config.height), |o| o.size);
                let mut encoder =
                    gfx.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("skin_ui gpu scene"),
                        });
                {
                    let mut ctx = SceneCtx {
                        sound: &self.sound,
                        text: &self.text,
                        present: None,
                    };
                    let mut frame = GpuFrame {
                        device: &gfx.device,
                        queue: &gfx.queue,
                        encoder: &mut encoder,
                        color,
                        format: gfx.config.format,
                        // Physical surface pixels; `scale_factor` is what tells a HiDPI scene how
                        // these relate to the window's logical points. Внеэкранный кадр — пиксели
                        // кадра, не экрана: масштаб ОС к ним не относится (1.0).
                        width: frame_width,
                        height: frame_height,
                        scale_factor: if offscreen.is_some() {
                            1.0
                        } else {
                            gfx.window.scale_factor() as f32
                        },
                    };
                    scene.render(&mut ctx, &mut frame);
                }
                if let Some(offscreen) = offscreen {
                    stretch_frame(&mut encoder, &surface_view, gfx, offscreen);
                }
                let shot = gfx
                    .shots
                    .as_mut()
                    .and_then(crate::frame_shots::FrameShots::due)
                    .and_then(|path| {
                        crate::frame_shots::copy_frame(
                            &gfx.device,
                            &mut encoder,
                            &output.texture,
                            path,
                        )
                    });
                gfx.queue.submit(std::iter::once(encoder.finish()));
                if let Some(shot) = shot {
                    shot.finish(&gfx.device);
                }
                output.present();
            }
        }
    }
}

/// Растягивает внеэкранный кадр на поверхность: чёрный фон, затем билинейно в прямоугольник с сохранением пропорций ([`crate::frame_target::fit_rect`]).
fn stretch_frame(
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    gfx: &Gfx,
    offscreen: &Offscreen,
) {
    let rect = crate::frame_target::fit_rect((gfx.config.width, gfx.config.height), offscreen.size);
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("kdrport frame stretch"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: surface_view,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    });
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    pass.set_viewport(
        rect.x as f32,
        rect.y as f32,
        rect.width as f32,
        rect.height as f32,
        0.0,
        1.0,
    );
    pass.set_pipeline(&gfx.pipeline);
    pass.set_bind_group(0, &offscreen.bind_group, &[]);
    pass.draw(0..3, 0..1);
}

/// Доля экрана под окно «по экрану» в оконном режиме: 4/5 по каждой стороне. Окно в пропорциях
/// монитора (переход в полный экран не меняет форму картинки), с запасом под строку меню, Dock или
/// панель задач и рамку окна, чтобы оно открылось целиком и не выглядело развёрнутым.
pub const SCREEN_FIT_WINDOW_SHARE: (u32, u32) = (4, 5);

/// Размер «по экрану» ({ДИЗ ПОРТА} решение владельца 2026-10-13). `monitor` — монитор в ФИЗИЧЕСКИХ
/// пикселях, `scale` — его масштаб ОС.
///
/// * полный экран (без рамки и эксклюзивный): родное разрешение монитора, физические пиксели —
///   кадр равен экрану, полос нет (эксклюзивный режим найдёт ровно этот режим монитора);
/// * окно: [`SCREEN_FIT_WINDOW_SHARE`] от логического размера монитора, в его пропорциях, не меньше
///   `min` (холст меню) и не больше самого экрана; логические точки, как `initial_size` окна.
#[must_use]
pub fn screen_fit_size(
    fullscreen: bool,
    monitor: (u32, u32),
    scale: f64,
    min: (u32, u32),
) -> (u32, u32) {
    if fullscreen {
        return monitor;
    }
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let logical = |px: u32| (f64::from(px) / scale).round() as u32;
    let (sw, sh) = (logical(monitor.0), logical(monitor.1));
    let (num, den) = SCREEN_FIT_WINDOW_SHARE;
    let side = |screen: u32, floor: u32| (screen * num / den).max(floor.min(screen));
    (side(sw, min.0), side(sh, min.1))
}

/// Какой полноэкранный режим просить у ОС. Режим монитора порт меняет только эксклюзивным режимом и только при ТОЧНОМ совпадении `initial_size` с режимом монитора (лучшая частота обновления): тогда кадр равен режиму. Нет такого режима — окно без рамки на весь рабочий стол, `initial_size` становится разрешением кадра, а причина идёт в журнал.
fn fullscreen_for(
    el: &ActiveEventLoop,
    policy: &WindowPolicy,
) -> (Fullscreen, crate::frame_target::VideoKind) {
    use crate::frame_target::VideoKind;
    if !policy.exclusive {
        return (Fullscreen::Borderless(None), VideoKind::Borderless);
    }
    let monitor = el
        .primary_monitor()
        .or_else(|| el.available_monitors().next());
    let wanted = policy.initial_size;
    let mode = monitor.and_then(|monitor| {
        monitor
            .video_modes()
            .filter(|mode| {
                let size = mode.size();
                (size.width, size.height) == wanted
            })
            .max_by_key(|mode| (mode.bit_depth(), mode.refresh_rate_millihertz()))
    });
    if let Some(mode) = mode {
        (Fullscreen::Exclusive(mode), VideoKind::Exclusive)
    } else {
        eprintln!(
            "kdrport video: у монитора нет режима {}x{}; без смены режима монитора игра выводится на весь экран без рамки",
            wanted.0, wanted.1
        );
        (Fullscreen::Borderless(None), VideoKind::Borderless)
    }
}

/// Последнее известное состояние оконного режима: логический размер и признак «развёрнуто». Обновляется событиями окна, читается при выходе ([`last_window_state`]), чтобы порт мог запомнить размер, который игрок задал рукой.
static LAST_WINDOW_STATE: Mutex<Option<WindowState>> = Mutex::new(None);

/// Состояние оконного (не полноэкранного) окна на момент последнего события.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowState {
    /// Размер клиентской области в ЛОГИЧЕСКИХ точках.
    pub logical_size: (u32, u32),
    pub maximized: bool,
}

/// Состояние оконного окна сразу после создания: с ним сравнивается состояние при выходе, чтобы
/// запоминать только размер, который игрок поменял сам.
static OPENED_WINDOW_STATE: Mutex<Option<WindowState>> = Mutex::new(None);

/// Состояние окна при создании ([`OPENED_WINDOW_STATE`]); `None` — окна не было или оно полноэкранное.
#[must_use]
pub fn opened_window_state() -> Option<WindowState> {
    *OPENED_WINDOW_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Состояние окна, пока оно было оконным; `None` — окна ещё не было или оно в полноэкранном режиме.
#[must_use]
pub fn last_window_state() -> Option<WindowState> {
    *LAST_WINDOW_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn note_window_state(window: &Window) {
    let state = if window.fullscreen().is_some() {
        None
    } else {
        let size: winit::dpi::LogicalSize<f64> =
            window.inner_size().to_logical(window.scale_factor());
        Some(WindowState {
            logical_size: (size.width.round() as u32, size.height.round() as u32),
            maximized: window.is_maximized(),
        })
    };
    *LAST_WINDOW_STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = state;
}

impl<S: SoundPlayer> ApplicationHandler for SceneRuntime<S> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.policy.fit_screen {
            self.fit_policy_to_screen(el);
        }
        let (w, h) = self.policy.initial_size;
        // Оконной игре нужен настоящий заголовок: единственный путь к `WindowEvent::CloseRequested`
        // (в канвасе нет закрытия), нужен `Cmd+W`/кнопке светофора; полноэкранное
        // (`Fullscreen::Borderless`) остаётся без декораций. HiDPI: размер просится в ЛОГИЧЕСКИХ
        // точках, не физических пикселях — `with_inner_size` хранит значение как есть, и физические
        // пиксели на дисплее с фактором 2 открывали окно вдвое меньше задуманного.
        let (fullscreen, kind) = if self.policy.fullscreen {
            let (fullscreen, kind) = fullscreen_for(el, &self.policy);
            (Some(fullscreen), kind)
        } else {
            (None, crate::frame_target::VideoKind::Windowed)
        };
        self.video_kind = kind;
        // Размер ширина×высота в полноэкранном режиме без смены режима монитора — разрешение кадра.
        self.requested_frame = (kind == crate::frame_target::VideoKind::Borderless)
            .then_some(self.policy.initial_size);
        let attrs = Window::default_attributes()
            .with_decorations(!self.policy.fullscreen)
            .with_transparent(self.policy.transparent)
            .with_resizable(self.policy.resizable)
            .with_maximized(self.policy.maximized && !self.policy.fullscreen)
            .with_fullscreen(fullscreen)
            // Отладочная сборка грузит уровни в 2–3 раза дольше release — подписать, чтобы не путать с регрессией.
            .with_title(if cfg!(debug_assertions) {
                "KDRPort [DEBUG]"
            } else {
                "KDRPort"
            })
            .with_window_icon(self.policy.icon_png.and_then(decode_icon))
            .with_inner_size(winit::dpi::LogicalSize::new(w, h))
            // Окно меньше холста меню (800×600) не растягивают: ниже него целого масштаба нет.
            .with_min_inner_size(winit::dpi::LogicalSize::new(
                self.policy.logical_canvas.0.min(w),
                self.policy.logical_canvas.1.min(h),
            ));
        let window = match el.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.error = Some(e.into());
                el.exit();
                return;
            }
        };
        // macOS: иконка окна у winit не действует, Dock задаётся через AppKit.
        #[cfg(target_os = "macos")]
        if let Some(png) = self.policy.icon_png {
            set_macos_dock_icon(png);
        }
        match create_gfx(
            window,
            self.policy.logical_canvas.0,
            self.policy.logical_canvas.1,
            self.policy.transparent,
        ) {
            Ok(gfx) => self.gfx = Some(gfx),
            Err(e) => {
                self.error = Some(e);
                el.exit();
                return;
            }
        }
        self.driver.note_graphics_recreated();
        if let Some(gfx) = &self.gfx {
            note_window_state(&gfx.window);
            *OPENED_WINDOW_STATE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = last_window_state();
            let physical_size = gfx.window.inner_size();
            let physical_size = (physical_size.width, physical_size.height);
            self.surface_state.resize(physical_size);
            self.input.resize(physical_size);
        }
        self.log_video();
        self.apply_cursor();
        el.set_control_flow(winit::event_loop::ControlFlow::Poll);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                let event = self.input.close();
                self.dispatch(event, el);
                el.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(gfx) = &self.gfx {
                    note_window_state(&gfx.window);
                }
                self.sync_surface_size((size.width, size.height));
                let event = self.input.resize((size.width, size.height));
                self.dispatch(event, el);
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let size = self
                    .gfx
                    .as_ref()
                    .map(|gfx| gfx.window.inner_size())
                    .unwrap_or_default();
                let physical_size = (size.width, size.height);
                self.sync_surface_size(physical_size);
                let event = self.input.scale_factor(scale_factor, physical_size);
                self.dispatch(event, el);
                self.request_redraw();
            }
            WindowEvent::Focused(focused) => {
                let event = self.input.focus(focused);
                self.dispatch(event, el);
                self.apply_cursor();
            }
            // Состояние модификаторов приходит от платформы целиком, а не рёбрами: это то же
            // самое, что для оригинала делает DirectInput своим массивом «клавиша нажата».
            WindowEvent::ModifiersChanged(state) => {
                let event = self.input.modifiers(&state);
                self.dispatch(event, el);
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let SceneNode::Canvas(scene) = self.driver.scene() {
                    self.input.set_canvas_mode(scene.presentation());
                }
                let target = self.input_target();
                if let Some(event) = self.input.cursor(target, (position.x, position.y)) {
                    self.dispatch(event, el);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let target = self.input_target();
                if let Some(event) = self.input.mouse_button(target, button, state) {
                    self.dispatch(event, el);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let event = self.input.wheel(delta);
                self.dispatch(event, el)
            }
            // Одно физическое нажатие доходит до сцены ДВУМЯ событиями — как пара DirectInput
            // (WM_KEYDOWN) + WM_CHAR оригинала: `Key` с кейкодом, затем, если платформа дала
            // символы, `Text` с учётом раскладки (`KeyEvent::text`; кириллица на русской раскладке
            // остаётся кириллицей).
            WindowEvent::KeyboardInput { event, .. } => {
                if let winit::keyboard::PhysicalKey::Code(code) = event.physical_key {
                    let translated = self.input.key(code, event.state, event.repeat);
                    self.dispatch(translated, el);
                }
                if event.state == ElementState::Pressed {
                    if let Some(text) = event.text.as_ref() {
                        let translated = self.input.text(text.to_string());
                        self.dispatch(translated, el);
                    }
                }
            }
            WindowEvent::Ime(winit::event::Ime::Commit(text)) => {
                let translated = self.input.text(text);
                self.dispatch(translated, el);
            }
            WindowEvent::RedrawRequested => self.present(el),
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        el: &ActiveEventLoop,
        _id: winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta } = event {
            let target = self.input_target();
            if let Some(event) = self.input.relative(target, delta) {
                self.dispatch(event, el);
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        // Конец прошлого кадра оригинала: отрисовка уже была, теперь `Sleep` ограничителя (`sub_4AF4A0`, {ДИЗ 0x4AF4F0..0x4AF57C}).
        // Под занавесом хода компьютера кадр пуст, и без него ход (считаемый кадрами) пролетал бы за доли секунды.
        if let Some(stamp) = self.logic_stamp {
            let sleep = self.limiter.end_frame(stamp);
            if !sleep.is_zero() {
                std::thread::sleep(sleep);
            }
        }
        let dt = self.last.elapsed();
        self.last = Instant::now();
        self.logic_stamp = Some(self.epoch.elapsed().as_secs_f64());
        if let Some(hook) = FRAME_HOOK.get() {
            hook();
        }
        self.tick(dt, el);
        self.request_redraw();
    }

    /// Fires for every way the loop stops, including OS-initiated termination (`Cmd+Q` on
    /// macOS) where `run_app` never returns to its caller. See [`run_scenes`]'s doc comment.
    fn exiting(&mut self, _el: &ActiveEventLoop) {
        if let Some(on_shutdown) = self.on_shutdown.take() {
            on_shutdown();
        }
    }
}

fn map_state(state: ElementState) -> UiElementState {
    if state == ElementState::Pressed {
        UiElementState::Pressed
    } else {
        UiElementState::Released
    }
}

fn map_button(button: MouseButton) -> UiMouseButton {
    match button {
        MouseButton::Left => UiMouseButton::Left,
        MouseButton::Right => UiMouseButton::Right,
        MouseButton::Middle => UiMouseButton::Middle,
        MouseButton::Back => UiMouseButton::Back,
        MouseButton::Forward => UiMouseButton::Forward,
        MouseButton::Other(value) => UiMouseButton::Other(value),
    }
}

fn map_wheel(delta: MouseScrollDelta) -> UiWheelDelta {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => UiWheelDelta::Lines(x, y),
        MouseScrollDelta::PixelDelta(position) => UiWheelDelta::Pixels(position.x, position.y),
    }
}

/// Decode raw PNG bytes into a winit `Icon` (RGBA8). Best-effort: any decode error or an
/// unsupported colour type yields `None`, so a bad icon never breaks window creation.
fn decode_icon(png_bytes: &[u8]) -> Option<winit::window::Icon> {
    let decoder = png::Decoder::new(png_bytes);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.bit_depth != png::BitDepth::Eight {
        return None; // winit wants 8-bit RGBA; our shipped icon is exactly that.
    }
    let frame = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => frame.to_vec(),
        // Expand opaque RGB to RGBA so odd source formats still work.
        png::ColorType::Rgb => frame
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 0xFF])
            .collect(),
        _ => return None,
    };
    winit::window::Icon::from_rgba(rgba, info.width, info.height).ok()
}

/// Set the macOS Dock / application icon from raw PNG bytes via AppKit.
///
/// Best-effort and silent on failure. Must run on the AppKit main thread — winit's event loop
/// (and therefore `resumed`) already does, and `MainThreadMarker::new()` re-checks it.
#[cfg(target_os = "macos")]
fn set_macos_dock_icon(png: &[u8]) {
    use objc2::ClassType;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(png);
    if let Some(img) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: `setApplicationIconImage:` updates the shared app's Dock icon. We hold a
        // `MainThreadMarker` proving we're on the AppKit main thread (its precondition), and
        // `img` is a valid, retained `NSImage` we just constructed from the PNG data.
        unsafe {
            NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&img));
        }
    }
}

#[cfg(test)]
mod centering_tests {
    use super::centered_position;

    /// The original's arithmetic {ДИЗ sub_41CEF0}: (screen − window) >> 1 per axis.
    #[test]
    fn centers_a_window_on_the_screen() {
        assert_eq!(centered_position((1920, 1080), (800, 600)), (560, 240));
        // the actual launcher skin (556×487) on a common laptop panel
        assert_eq!(centered_position((1440, 900), (556, 487)), (442, 206));
    }

    /// Odd differences floor (the original's `>> 1`), and an oversized window clamps to the
    /// origin instead of the original's negative coordinates.
    #[test]
    fn odd_differences_floor_and_oversized_clamps_to_origin() {
        assert_eq!(centered_position((100, 90), (41, 40)), (29, 25));
        assert_eq!(centered_position((600, 400), (800, 300)), (0, 50));
        assert_eq!(centered_position((0, 0), (800, 600)), (0, 0));
    }
}

#[cfg(test)]
mod blit_uniform_tests {
    use super::{blit_uniform, present_gamma, set_present_gamma};

    /// The uniform the presenter hands the shader is `vec4<f32>`: premultiply flag, present gamma,
    /// padding. A layout slip here is invisible in a test that only checks pixels on a machine with
    /// a GPU, and this crate's suite has none.
    #[test]
    fn the_blit_uniform_carries_the_flag_and_the_live_gamma() {
        // Default is the identity curve, so a host that never mentions gamma pays nothing.
        assert_eq!(present_gamma(), 1.0);
        let bytes = blit_uniform(0, false);
        assert_eq!(f32::from_le_bytes(bytes[0..4].try_into().unwrap()), 0.0);
        assert_eq!(f32::from_le_bytes(bytes[4..8].try_into().unwrap()), 1.0);
        assert_eq!(f32::from_le_bytes(bytes[8..12].try_into().unwrap()), 0.0);
        assert_eq!(&bytes[12..16], &[0u8; 4], "the padding stays zero");

        // ...and all three move independently.
        set_present_gamma(2.5);
        let bytes = blit_uniform(1, true);
        assert_eq!(f32::from_le_bytes(bytes[0..4].try_into().unwrap()), 1.0);
        assert_eq!(f32::from_le_bytes(bytes[4..8].try_into().unwrap()), 2.5);
        assert_eq!(f32::from_le_bytes(bytes[8..12].try_into().unwrap()), 1.0);
        set_present_gamma(1.0);
    }
}

#[cfg(test)]
mod alpha_mode_tests {
    use super::choose_alpha_mode;
    use wgpu::CompositeAlphaMode::{Auto, Opaque, PostMultiplied, PreMultiplied};

    /// The regression this exists for: the game window is opaque, and composing it by alpha let the
    /// desktop through every blended pixel of the level (glass at alpha 191/255 on `h_house`).
    #[test]
    fn an_opaque_window_is_never_composited_by_alpha() {
        for available in [
            vec![Opaque, PostMultiplied],
            vec![PostMultiplied, Opaque],
            vec![Opaque, PreMultiplied, PostMultiplied],
            vec![Opaque],
        ] {
            assert_eq!(
                choose_alpha_mode(false, &available),
                (Opaque, false),
                "{available:?}"
            );
        }
    }

    #[test]
    fn a_transparent_window_prefers_straight_alpha() {
        assert_eq!(
            choose_alpha_mode(true, &[Opaque, PreMultiplied, PostMultiplied]),
            (PostMultiplied, false)
        );
    }

    /// Pre-multiplied is the fallback for a shaped window, and it is the only mode that asks the
    /// canvas to be pre-multiplied.
    #[test]
    fn a_transparent_window_falls_back_to_premultiplied() {
        assert_eq!(
            choose_alpha_mode(true, &[Opaque, PreMultiplied]),
            (PreMultiplied, true)
        );
    }

    /// An opaque window on a platform that does not offer `Opaque` still has to configure
    /// something, and a shaped window on a platform with no blending mode simply will not be
    /// transparent — neither case may panic.
    #[test]
    fn falls_back_to_whatever_the_platform_offers() {
        assert_eq!(
            choose_alpha_mode(false, &[PostMultiplied]),
            (PostMultiplied, false)
        );
        assert_eq!(choose_alpha_mode(true, &[Opaque]), (Opaque, false));
        assert_eq!(choose_alpha_mode(false, &[]), (Auto, false));
    }
}

#[cfg(test)]
mod supported_size_tests {
    use super::{letterbox, native_viewport, surface_to_logical};

    /// Размеры окна, на которых игра обязана работать ({ОТСТ решение владельца}).
    const SIZES: &[(u32, u32)] = &[
        (800, 600),
        (1024, 768),
        (1280, 720),
        (1366, 768),
        (1600, 1200),
        (1920, 1080),
        (2560, 1080),
        (2560, 1440),
        (3440, 1440),
        (3840, 2160),
        (5120, 1440),
        (7680, 4320),
    ];

    /// Холст меню целым множителем лежит внутри окна по центру, не пустой, а клик в его углы попадает в углы холста; родной размер не превышает ×1.
    #[test]
    fn the_menu_canvas_fits_every_supported_window_size() {
        for &(width, height) in SIZES {
            let surface = (width, height);
            let fitted = letterbox(surface, (800, 600));
            assert!(fitted.width >= 1 && fitted.height >= 1, "{surface:?}");
            assert!(
                fitted.x + fitted.width <= width,
                "{surface:?}: выходит вправо"
            );
            assert!(
                fitted.y + fitted.height <= height,
                "{surface:?}: выходит вниз"
            );
            assert_eq!(
                fitted.x,
                (width - fitted.width) / 2,
                "{surface:?}: не по центру"
            );
            assert_eq!(
                fitted.width * 600,
                fitted.height * 800,
                "{surface:?}: пропорции 4:3"
            );
            let k = fitted.width / 800;
            if width >= 800 && height >= 600 {
                assert_eq!(fitted.width, 800 * k, "{surface:?}: масштаб не целый");
            }
            let corner = (f64::from(fitted.x) + 0.5, f64::from(fitted.y) + 0.5);
            assert_eq!(
                surface_to_logical(fitted, corner),
                Some((0, 0)),
                "{surface:?}"
            );
            let far = (
                f64::from(fitted.x + fitted.width) - 0.5,
                f64::from(fitted.y + fitted.height) - 0.5,
            );
            assert_eq!(
                surface_to_logical(fitted, far),
                Some((799, 599)),
                "{surface:?}"
            );
            let native = native_viewport(surface, (800, 600));
            assert!(
                native.width <= 800.max(fitted.width.min(width)),
                "{surface:?}"
            );
            if width >= 800 && height >= 600 {
                assert_eq!((native.width, native.height), (800, 600), "{surface:?}");
            }
        }
    }
}

#[cfg(test)]
mod screen_fit_tests {
    use super::screen_fit_size;

    /// Полный экран «по экрану» — родное разрешение монитора: кадр равен экрану, без полос.
    #[test]
    fn fullscreen_takes_the_native_resolution() {
        assert_eq!(
            screen_fit_size(true, (2560, 1440), 1.0, (800, 600)),
            (2560, 1440)
        );
        assert_eq!(
            screen_fit_size(true, (3456, 2234), 2.0, (800, 600)),
            (3456, 2234),
            "масштаб ОС на кадр не влияет: кадр в физических пикселях"
        );
    }

    /// Окно «по экрану» — 4/5 логического экрана в его пропорциях, не меньше холста меню.
    #[test]
    fn a_window_is_four_fifths_of_the_screen_in_its_proportions() {
        assert_eq!(
            screen_fit_size(false, (2560, 1440), 1.0, (800, 600)),
            (2048, 1152)
        );
        // HiDPI: логический экран 1728×1117.
        assert_eq!(
            screen_fit_size(false, (3456, 2234), 2.0, (800, 600)),
            (1382, 893)
        );
        // Маленький экран: не меньше холста, но и не больше экрана.
        assert_eq!(
            screen_fit_size(false, (1024, 700), 1.0, (800, 600)),
            (819, 600)
        );
        assert_eq!(
            screen_fit_size(false, (700, 500), 1.0, (800, 600)),
            (700, 500)
        );
        // Битый масштаб — как 1.0.
        assert_eq!(
            screen_fit_size(false, (1920, 1080), 0.0, (800, 600)),
            (1536, 864)
        );
    }
}
