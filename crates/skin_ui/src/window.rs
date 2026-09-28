//! Live winit + wgpu surface + event loop. Thin glue: it translates winit input
//! into `Hotspot` state transitions, runs the `SoundPlayer` on the resulting effects,
//! invokes `on_action` when a hotspot fires, and presents `SkinnedWindow::render()`.
//!
//! We present through wgpu (not softbuffer) so the shaped skin gets a *true transparent
//! surface*: softbuffer's macOS backend hardcodes `NoneSkipFirst` and ignores per-pixel
//! alpha, painting our outside-mask `0x00000000` pixels as opaque black. wgpu instead
//! configures the surface with a composite `alpha_mode`, so the OS compositor honours the
//! canvas alpha and the window reads as a real cut-out shape. wgpu's `create_surface` takes
//! an owned `Arc<Window>` (a `'static` window handle via `raw-window-handle` blanket impls)
//! and returns a `Result`, so this module still needs no `unsafe`.
use crate::app::{Flow, SkinnedWindow};
use crate::audio::SoundPlayer;
use crate::text::TextRenderer;
use std::sync::Arc;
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

/// Compute the physical viewport a fixed-size Canvas is presented in, centred in `surface`.
/// A zero logical or surface dimension has no drawable viewport.
///
/// ⭐ **The scale is snapped to a whole number** (`k = min(sw/lw, sh/lh)`, integer division), and
/// that is a bug fix, not a preference. The Canvas is a *pixel* sheet: the menu is shipped art at
/// 800×600, and it is presented by stretching one texture over this viewport through a
/// `FilterMode::Nearest` sampler. At a fractional scale nearest-resampling has to duplicate some
/// source columns and not others, so a row of pixels that is uniform in the art comes out uneven on
/// screen. Measured on the options-screen sliders (`docs/bugs/2026-08-14-slider-measurement.md`):
/// the 1280×720 default gave a ×1.2 viewport of 960×720, and the six leading bars of `progress.tga`
/// — all exactly 3 px wide in the file — were drawn `3,3,4,4,4,3` with their 1 px separators
/// scattered as `1,2,1,1,1,1`. The owner saw that as "the progress bars are drawn unevenly", and it
/// is an artefact of the port's presentation, not of the art. At a whole `k` every source pixel
/// becomes exactly `k×k` screen pixels, so no such artefact can exist. The leftover of the surface
/// stays black bars — which is also what the original did, since its menu was a fixed-size sheet.
///
/// ⚠️ **A surface smaller than the Canvas cannot have a whole scale**, and there `k` would be `0`.
/// That case falls back to the old aspect-preserving fractional fit (the whole sheet shrunk to fit,
/// still centred). It has to: a viewport larger than the render target is a wgpu validation error
/// (`wgpu-core` `set_viewport` rejects `x + w > extent.width`), which in the present path aborts the
/// process, and cropping instead of shrinking would need the presentation shader to sample a
/// sub-rectangle of the texture — a different change. So a below-800×600 window keeps today's
/// slightly-blurred-by-duplication behaviour, and every window at or above it is pixel-exact.
pub fn letterbox(surface: (u32, u32), logical: (u32, u32)) -> Viewport {
    let (sw, sh) = surface;
    let (lw, lh) = logical;
    if sw == 0 || sh == 0 || lw == 0 || lh == 0 {
        return Viewport::default();
    }
    let scale = (sw / lw).min(sh / lh);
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

/// Which composite alpha mode a window's surface should use, and whether the canvas must be
/// pre-multiplied for it.
///
/// A **transparent** (shaped) window is the launcher's whole point: the compositor has to honour
/// per-pixel alpha, so a blending mode is required and straight-alpha `PostMultiplied` is preferred
/// because the canvas already stores straight alpha.
///
/// An **opaque** window must ask for `Opaque`, and getting this wrong is not cosmetic. The game
/// window is opaque, but it used to be configured `PostMultiplied` anyway; the level renderer's
/// blended stages (glass, smoke, decals) leave alpha below 1 in the framebuffer and the present
/// blit forwards it, so the compositor mixed the DESKTOP into every such pixel. Measured on
/// `h_house`: 11.9% of the frame carried alpha < 255 and the window glass sat at alpha 191/255 —
/// on screen the panes washed out to flat light grey, while the identical frame captured offscreen
/// (no compositor) was correct. That divergence made every live-vs-offscreen comparison lie.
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
}

impl InputRouter {
    pub fn new(surface: (u32, u32), logical_canvas: (u32, u32)) -> Self {
        Self {
            surface,
            logical_canvas,
            focused: true,
            canvas_pointer_inside: false,
        }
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
                let event = route_cursor(false, self.surface, self.logical_canvas, physical);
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

    /// Raw device motion, for any GPU scene — **not only a captured one.**
    ///
    /// ⛔ This used to be gated on [`CursorMode::Captured`], which left the ordinary (uncaptured)
    /// camera with no source of motion but the difference between two OS cursor POSITIONS. That is
    /// a different quantity: the OS has already run the pointer through its acceleration curve, so
    /// a fast flick travelled further per device count than a slow one, and the camera read as
    /// though it had inertia. The original never sees it — it reads DirectInput's own relative
    /// counters (`CMouse::poll`, `0x4AD1AA`) and multiplies them by `system.input.sensitivity`.
    ///
    /// Whether to ACT on the motion is the scene's decision (it knows which button is held); the
    /// window's job is only to deliver it. A canvas scene still gets none — its widgets work in
    /// absolute coordinates.
    pub fn relative(&self, target: InputTarget, delta: (f64, f64)) -> Option<UiEvent> {
        matches!(target, InputTarget::Gpu(_))
            .then_some(())
            .filter(|_| self.focused)
            .map(|()| UiEvent::RelativeMouseMotion { delta })
    }
}

/// The screen-wide tone curve this presenter applies to every canvas it blits, ≙ the hardware gamma
/// ramp a DirectDraw app uploads with `IDirectDrawGammaControl::SetGammaRamp`.
///
/// A process global rather than a parameter because that is what it is in the original: the ramp
/// sits in the DISPLAY, not in a scene, so it covers the menu, the settings dialog and the films
/// alike, and a caller that never mentions gamma still gets it. Default `1.0` — the identity curve,
/// i.e. exactly the pixels the canvas already holds — so a host that never sets it sees no change at
/// all.
///
/// `kdgame` drives this from `core::config::set_engine_gamma`; this crate knows nothing about
/// settings files.
static PRESENT_GAMMA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);

/// Set the screen-wide tone curve exponent — see [`PRESENT_GAMMA`]. Values are used as `1/gamma`,
/// so `1.0` is the identity and larger values brighten.
pub fn set_present_gamma(gamma: f32) {
    PRESENT_GAMMA.store(gamma.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// The current screen-wide tone curve exponent.
#[must_use]
pub fn present_gamma() -> f32 {
    f32::from_bits(PRESENT_GAMMA.load(std::sync::atomic::Ordering::Relaxed))
}

/// Fullscreen-triangle blit. The OS compositor does the alpha blend (via the surface
/// `alpha_mode`), so the in-pass blend is REPLACE; `premultiply` only pre-multiplies the
/// canvas colour by alpha when the chosen `alpha_mode` is `PreMultiplied`.
///
/// `blit.x` is that premultiply flag (as a float, so the whole uniform is one `vec4<f32>` and needs
/// no struct-padding arithmetic), `blit.y` the [`PRESENT_GAMMA`] exponent, `blit.z` whether the
/// canvas texture is an sRGB format.
///
/// ⛔ `blit.z` is not a nicety. The presentation texture takes the SURFACE's format, so on an sRGB
/// surface `textureSample` hands back a value the hardware has already DECODED to linear — while
/// the ramp the original uploads acts on the 8-bit gamma-encoded byte. Ramping the linear value
/// would apply the right exponent to the wrong quantity and give a visibly different curve, so on
/// that path the value is encoded back, ramped, and decoded again (the hardware's own encode-on-
/// store then restores it).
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

/// Top-left position that centers a `window_size` window on a `monitor_size` screen.
///
/// The original StartUp.exe centers the launcher at creation [ДИЗ sub_41CEF0]:
/// `x = (GetSystemMetrics(SM_CXFULLSCREEN=16) − w) >> 1`, `y = (SM_CYFULLSCREEN=17 − h) >> 1`,
/// handed straight to `CreateWindowExA`. Sizes are the window's physical pixels and the
/// monitor's full size. A window larger than the screen clamps to (0,0) instead of the
/// original's negative coordinates — a port convenience for degenerate tiling cases.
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
/// (or the OS requests close). Blocks the calling thread.
pub fn run<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow>(
    win: SkinnedWindow<A>,
    text: TextRenderer,
    sound: S,
    on_action: F,
) {
    let event_loop = EventLoop::new().expect("event loop");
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
    };
    event_loop.run_app(&mut app).expect("run");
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
}

impl<A: Clone, S: SoundPlayer, F: FnMut(A) -> Flow> ApplicationHandler for Driver<A, S, F> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let (w, h) = (self.win.background.w, self.win.background.h);
        // Decode the app icon (if any) and hand it to winit BEFORE creating the window: this
        // covers the Windows taskbar/window icon and the Linux/X11 window icon. macOS ignores
        // `with_window_icon` (its icon lives in the Dock), so we set that separately below.
        let icon = self.win.icon_png.as_deref().and_then(decode_icon);
        // ⭐ HiDPI: LOGICAL points, not physical pixels — the same decision the scene window made
        // (see `SceneRuntime::resumed`). A physical request on a factor-2 display opened the
        // launcher at half its intended on-screen size. `canvas_mouse` below divides incoming
        // cursor positions by the live factor, so hotspot hit-testing keeps working in canvas
        // pixels on either kind of display.
        let attrs = Window::default_attributes()
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_title(self.win.title.clone())
            .with_window_icon(icon)
            .with_inner_size(winit::dpi::LogicalSize::new(w, h));
        let window = Arc::new(el.create_window(attrs).expect("window"));
        // The original centers the launcher at creation [ДИЗ sub_41CEF0]; winit otherwise
        // leaves the placement to the OS. HiDPI note: `inner_size` is PHYSICAL, matching the
        // monitor's physical size, so the arithmetic is scale-independent.
        center_on_monitor(&window, el);

        // macOS Dock icon: winit's window icon is a no-op here, so drive AppKit directly.
        #[cfg(target_os = "macos")]
        if let Some(png) = self.win.icon_png.as_deref() {
            set_macos_dock_icon(png);
        }

        // The legacy shaped-window path is the launcher: always transparent.
        self.gfx = Some(create_gfx(window, w, h, true));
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

/// Build all persistent wgpu state for a window whose presentation texture is `tex_w × tex_h`.
/// (Extracted verbatim from the original `Driver::resumed`; the only change is that the skin
/// dimensions become the `tex_w`/`tex_h` parameters and it returns the `Gfx` instead of storing it.)
fn create_gfx(window: Arc<Window>, tex_w: u32, tex_h: u32, transparent: bool) -> Gfx {
    // ---- wgpu init (block on the async adapter/device requests) ----
    let instance = wgpu::Instance::default();
    let surface = instance
        .create_surface(window.clone())
        .expect("create_surface");
    let (adapter, device, queue) = pollster::block_on(async {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::default(),
                force_fallback_adapter: false,
                compatible_surface: Some(&surface),
            })
            .await
            .expect("no wgpu adapter");
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("skin_ui"),
                    required_features: wgpu::Features::empty(),
                    // Keep the downlevel floor for portability but take the adapter's real
                    // texture-dimension ceiling: the surface is a texture, and downlevel's 2048
                    // limit is smaller than an ordinary desktop window on a HiDPI display, which
                    // made `Surface::configure` fail validation and abort the process on resize.
                    required_limits: wgpu::Limits::downlevel_defaults()
                        .using_resolution(adapter.limits()),
                    memory_hints: wgpu::MemoryHints::default(),
                },
                None,
            )
            .await
            .expect("no wgpu device");
        (adapter, device, queue)
    });

    // Surface config: size = actual physical inner size (matches the window on any DPI).
    let size = window.inner_size();
    let (sw, sh) = (size.width.max(1), size.height.max(1));
    let caps = surface.get_capabilities(&adapter);
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| *f == wgpu::TextureFormat::Bgra8UnormSrgb)
        .unwrap_or(caps.formats[0]);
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
    let (sw, sh) = clamp_surface_size(&device, sw, sh);
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: sw,
        height: sh,
        present_mode: wgpu::PresentMode::Fifo,
        desired_maximum_frame_latency: 2,
        alpha_mode,
        view_formats: vec![],
    };
    surface.configure(&device, &config);

    // ---- Skin texture (w×h), sampler, uniform, bind group, pipeline ----
    let tex_format = if format.is_srgb() {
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
                resource: wgpu::BindingResource::TextureView(&tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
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
                format: config.format,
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

    Gfx {
        window,
        surface,
        device,
        queue,
        config,
        pipeline,
        bind_group,
        texture,
        sampler,
        uniform_buffer,
        premultiply,
        srgb_source: tex_format.is_srgb(),
    }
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
        let _ = present_canvas(self.gfx.as_mut(), &frame, None, true);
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
            rpass.set_bind_group(0, &g.bind_group, &[]);
            rpass.draw(0..3, 0..1);
        }
    }
    g.queue.submit(std::iter::once(encoder.finish()));
    output.present();
    None
}

// ---------------------------------------------------------------------------
// Scene driver: Canvas and direct-GPU scenes share one winit window and one wgpu device.
// ---------------------------------------------------------------------------
use crate::scene::{
    CursorMode, GpuFrame, SceneCmd, SceneCtx, SceneDriver, SceneNode, UiElementState, UiEvent,
    UiMouseButton, UiWheelDelta,
};

/// Window creation policy for a swappable scene application. `initial_size` is in LOGICAL points
/// (the window is created from it through `LogicalSize`, so a HiDPI display gets a window of the
/// intended ON-SCREEN size); `logical_canvas` is the fixed Canvas the menu scenes render at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowPolicy {
    pub initial_size: (u32, u32),
    pub logical_canvas: (u32, u32),
    pub resizable: bool,
    pub transparent: bool,
    pub fullscreen: bool,
}

impl Default for WindowPolicy {
    fn default() -> Self {
        Self {
            initial_size: (800, 600),
            logical_canvas: (800, 600),
            resizable: false,
            transparent: true,
            fullscreen: false,
        }
    }
}

/// Run a swappable CPU Canvas/direct-wgpu scene application. Scene switches reuse the same
/// window, surface, device and queue. The direct-GPU branch owns no presentation lifecycle: it
/// only encodes into the driver's single command encoder.
///
/// `on_shutdown` is the port's `Shell::~Shell` (`sub_4AE740`), which the original rewrites
/// `system.cfg` from unconditionally on the way out. It runs exactly once, from
/// [`ApplicationHandler::exiting`] rather than after this function returns, because on macOS a
/// `Cmd+Q` (or Dock "Quit") terminates the process through AppKit's own
/// `applicationShouldTerminate:`/`applicationWillTerminate:` machinery: winit still calls
/// `exiting()` for that path (measured live, see `crates/kdgame/src/shell/app.rs`), but
/// `EventLoop::run_app` never returns control to its caller afterwards — the OS tears the process
/// down right there. `WindowEvent::CloseRequested` (closing the window's own title-bar button)
/// and an in-app `SceneCmd::Quit` both go through the cooperative `ActiveEventLoop::exit()` path,
/// which *does* return from `run_app`, but `exiting()` still fires first in that case too — so
/// running the callback from `exiting()` alone (and not also after `run_app`) covers every exit
/// path with exactly one call.
pub fn run_scenes<S: SoundPlayer>(
    initial: SceneNode,
    text: TextRenderer,
    sound: S,
    policy: WindowPolicy,
    on_shutdown: impl FnOnce() + 'static,
) {
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = SceneRuntime {
        driver: SceneDriver::new(initial),
        text,
        sound,
        policy,
        gfx: None,
        last: Instant::now(),
        input: InputRouter::new(policy.initial_size, policy.logical_canvas),
        surface_state: SurfaceState::new(policy.initial_size),
        on_shutdown: Some(Box::new(on_shutdown)),
        cursor_grabbed: false,
    };
    event_loop.run_app(&mut app).expect("run");
}

/// Реализация [`crate::scene::Presenter`] поверх живой поверхности — ≙ `sub_4931C0`
/// (`jmp dword_70D994`), ручной Present оригинала.
///
/// Живёт ровно один заход в сцену: [`SceneRuntime::with_scene`] собирает её из `&mut Gfx` перед
/// вызовом и роняет сразу после. Отдельного кадра она не заводит и очередь событий не крутит —
/// делает ТО ЖЕ, что обычный презентационный путь драйвера ([`SceneRuntime::present`] в ветке
/// `Canvas`), только по требованию сцены, а не по `RedrawRequested`.
///
/// ⚠️ Ошибку поверхности она глотает (`Reconfigure` внутри [`present_canvas`] уже отработает).
/// Выйти из приложения она не может — `ActiveEventLoop` сюда не передан намеренно: обработчик,
/// который её позвал, вернётся к драйверу, и ближайший штатный present сообщит о той же ошибке
/// сам, уже имея право на `el.exit()`.
struct LivePresenter<'a> {
    gfx: &'a mut Gfx,
    logical_canvas: (u32, u32),
    drawable: bool,
}

impl crate::scene::Presenter for LivePresenter<'_> {
    fn present(&mut self, canvas: &crate::raster::Canvas) {
        if !self.drawable {
            return;
        }
        let viewport = letterbox(
            (self.gfx.config.width, self.gfx.config.height),
            self.logical_canvas,
        );
        let _ = present_canvas(Some(&mut *self.gfx), canvas, Some(viewport), true);
    }
}

struct SceneRuntime<S> {
    driver: SceneDriver,
    text: TextRenderer,
    sound: S,
    policy: WindowPolicy,
    gfx: Option<Gfx>,
    last: Instant,
    input: InputRouter,
    surface_state: SurfaceState,
    /// Taken (and run) exactly once from [`ApplicationHandler::exiting`]. See [`run_scenes`].
    on_shutdown: Option<Box<dyn FnOnce()>>,
    /// Whether the pointer is currently grabbed — the edge [`Self::apply_cursor`] needs to place
    /// the OS pointer inside the window exactly once, and not on every frame. See there.
    cursor_grabbed: bool,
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
            // ⛔ **Варпа в центр окна здесь БОЛЬШЕ НЕТ, и это правка по живому прогону.** Он стоял
            // тут, пока замок держался всё время уровня: указатель мог оказаться заперт над чужим
            // окном, и клики уходили бы туда. Теперь захват совпадает по времени с жестом камеры
            // (`GameScene::cursor_mode`), то есть начинается С НАЖАТИЯ КНОПКИ В НАШЕМ ОКНЕ —
            // указатель заведомо внутри, переставлять нечего.
            //
            // А вред от него был бы прямой: `Locked` замораживает указатель там, где застал, и
            // сцена морозит СВОЙ курсор там же. Варп в центр развёл бы эти две точки, и первое же
            // `CursorPosition` после отпускания кнопки телепортировало бы курсор игрока в середину
            // экрана — ровно тот класс расхождения, которым 2026-08-15 была сломана ходьба.
            self.cursor_grabbed = true;
        } else {
            self.cursor_grabbed = false;
            let _ = gfx.window.set_cursor_grab(CursorGrabMode::None);
            // ⭐ 2026-08-13: [`CursorMode::Hidden`] hides the OS arrow WITHOUT grabbing, so a
            // scene that blits its own cursor picture is not drawn on top of the system one.
            // Gated on focus for the same reason `Captured` is: an unfocused window whose
            // pointer vanished would leave the player with no cursor and nothing drawing one.
            gfx.window
                .set_cursor_visible(!(focused && mode == CursorMode::Hidden));
        }
    }

    /// Живой [`Presenter`] на время ОДНОГО захода в сцену — см. [`LivePresenter`].
    ///
    /// Поля разбираются вручную именно здесь: `gfx` и `driver` — соседние поля одной структуры, и
    /// без разбора заимствовать их одновременно нельзя, а нужно ровно это (сцена держит `&mut`, и
    /// презентер тоже).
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
        let mut live = gfx.as_mut().map(|gfx| LivePresenter {
            gfx,
            logical_canvas,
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

    fn dispatch(&mut self, event: UiEvent, el: &ActiveEventLoop) {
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
    }

    fn present(&mut self, el: &ActiveEventLoop) {
        if !self.surface_state.drawable() {
            return;
        }
        let Some(gfx) = self.gfx.as_mut() else { return };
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
                let viewport = letterbox(
                    (gfx.config.width, gfx.config.height),
                    self.policy.logical_canvas,
                );
                if matches!(
                    present_canvas(
                        Some(gfx),
                        &frame,
                        Some(viewport),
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
                let color = output
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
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
                        color: &color,
                        format: gfx.config.format,
                        // Physical surface pixels; `scale_factor` is what tells a HiDPI scene how
                        // these relate to the window's logical points.
                        width: gfx.config.width,
                        height: gfx.config.height,
                        scale_factor: gfx.window.scale_factor() as f32,
                    };
                    scene.render(&mut ctx, &mut frame);
                }
                gfx.queue.submit(std::iter::once(encoder.finish()));
                output.present();
            }
        }
    }
}

impl<S: SoundPlayer> ApplicationHandler for SceneRuntime<S> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let (w, h) = self.policy.initial_size;
        // Windowed play needs a real title bar: it is the only way to reach
        // `WindowEvent::CloseRequested` (there is no in-canvas close control), and without it
        // `Cmd+W`/the traffic-light button have nothing to act on. Fullscreen
        // (`Fullscreen::Borderless`) stays undecorated -- a title bar there is both pointless and
        // visually wrong.
        //
        // ⭐ HiDPI: the request goes out as LOGICAL points, not physical pixels. `with_inner_size`
        // stores what it is given verbatim as the window's initial size; handed physical pixels on
        // a retina display (factor 2) the window opens at half the intended ON-SCREEN size — the
        // owner's launch of the port opened a 1600×1200-pixels window as 800×600 points. Points
        // survive every display: factor 1 keeps today's exact pixel count, factor 2 doubles the
        // surface (and the real size is re-synced from `window.inner_size()` just below anyway).
        let attrs = Window::default_attributes()
            .with_decorations(!self.policy.fullscreen)
            .with_transparent(self.policy.transparent)
            .with_resizable(self.policy.resizable)
            .with_fullscreen(
                self.policy
                    .fullscreen
                    .then_some(Fullscreen::Borderless(None)),
            )
            .with_title("kdr")
            .with_inner_size(winit::dpi::LogicalSize::new(w, h));
        let window = Arc::new(el.create_window(attrs).expect("window"));
        self.gfx = Some(create_gfx(
            window,
            self.policy.logical_canvas.0,
            self.policy.logical_canvas.1,
            self.policy.transparent,
        ));
        self.driver.note_graphics_recreated();
        if let Some(gfx) = &self.gfx {
            let physical_size = gfx.window.inner_size();
            let physical_size = (physical_size.width, physical_size.height);
            self.surface_state.resize(physical_size);
            self.input.resize(physical_size);
        }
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
            // ⭐ Состояние модификаторов приходит от платформы целиком, а не рёбрами: это то же
            // самое, что для оригинала делает DirectInput своим массивом «клавиша нажата».
            WindowEvent::ModifiersChanged(state) => {
                let event = self.input.modifiers(&state);
                self.dispatch(event, el);
            }
            WindowEvent::CursorMoved { position, .. } => {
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
            // ⭐ KDR-147: one physical press reaches a scene as TWO events, mirroring the
            // original's DirectInput (WM_KEYDOWN) + WM_CHAR pair: the `Key` with the keycode
            // first, then — when the platform produced characters for the press — the
            // layout-aware `Text` (`KeyEvent::text`; Cyrillic on a Russian layout comes out
            // Cyrillic). `Ime::Commit` (dead keys, IME, and some Wayland keystrokes) takes the
            // same `Text` channel. Control characters in `text` ("\r" Enter, "\x7f" Backspace,
            // "\x1b" Escape) are passed through: their semantics stay with `Key`, consumers
            // filter them.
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
        let dt = self.last.elapsed();
        self.last = Instant::now();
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

    /// The original's arithmetic [ДИЗ sub_41CEF0]: (screen − window) >> 1 per axis.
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
