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
mod viewport;
pub use viewport::*;
mod input;
pub use input::*;
mod gpu;
pub use gpu::*;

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
        if let Some(g) = self.gfx.as_mut() {
            g.force_present = true;
        }
        let _ = present_canvas(
            self.gfx.as_mut(),
            &frame,
            None,
            crate::scene::CanvasPresentation::Letterbox,
            true,
            None,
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
    crate::boot::mark("  run_scenes");
    let event_loop = EventLoop::new()?;
    crate::boot::mark("  event loop created");
    let occlusion_override = occlusion_override_from_env();
    let mut app = SceneRuntime {
        driver: SceneDriver::new(initial),
        text,
        sound,
        policy,
        gfx: None,
        clock: None,
        show_pending: std::cell::Cell::new(false),
        input: InputRouter::new(policy.initial_size, policy.logical_canvas),
        surface_state: SurfaceState::new(policy.initial_size),
        on_shutdown: Some(Box::new(on_shutdown)),
        cursor_grabbed: false,
        error: None,
        requested_frame: None,
        offscreen: None,
        scene_canvas: None,
        scene_canvas_serial: None,
        video_kind: crate::frame_target::VideoKind::Windowed,
        last_video_log: None,
        redraw_ours: std::cell::Cell::new(false),
        stats: crate::loop_stats::LoopStats::from_env(),
        occluded: occlusion_override == Some(true),
        occlusion_override,
        cursor_applied: None,
        pointer_edges: crate::pointer_edge::PointerEdges::new(),
        unseen_target: None,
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
        let viewport = canvas_viewport_scaled(
            mode,
            (self.gfx.config.width, self.gfx.config.height),
            self.logical_canvas,
            canvas.scale,
        );
        let _ = present_canvas(
            Some(&mut *self.gfx),
            canvas,
            Some(viewport),
            mode,
            true,
            None,
        );
    }
}

impl crate::scene::Presenter for LivePresenter<'_> {
    fn gpu(&self) -> Option<crate::scene::GpuHandle> {
        Some(crate::scene::GpuHandle {
            device: Arc::clone(&self.gfx.device),
            queue: Arc::clone(&self.gfx.queue),
        })
    }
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
    /// Часы тиков: логика идёт фиксированным шагом ограничителя оригинала (100/с), показ — не чаще экрана. Создаются вместе с окном (частота экрана известна только ему).
    clock: Option<crate::tick_clock::TickClock>,
    /// Кадр GPU-сцены нужно показать на ближайшем тике вне очереди (размер, возврат окна, событие сцены): отдельной перерисовки для GPU-сцены нет, иначе она продвинула бы состояние тел лишний раз.
    show_pending: std::cell::Cell<bool>,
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
    /// Последний холст, который вернула сцена: сцена, ответившая `None` на [`crate::scene::Scene::render_if_changed`], не пересобирала холст, и показывается он. Пересоздаётся каждой новой сценой (первый её ответ — всегда `Some`).
    scene_canvas: Option<crate::raster::Canvas>,
    /// [`Gfx::canvas_serial`] после последнего показа [`Self::scene_canvas`]; `None` — холст новый, ещё не показан.
    scene_canvas_serial: Option<u64>,
    /// Как порт выводит картинку: для строки журнала.
    video_kind: crate::frame_target::VideoKind,
    /// Последняя записанная строка о видеорежиме (повторять её при каждом событии не нужно).
    last_video_log: Option<String>,
    /// Перерисовку запросили мы сами (тик, событие сцены): `RedrawRequested` без этой метки пришёл от системы (окно открылось из-под другого, expose), и поверхность надо показать, даже если холст не менялся.
    redraw_ours: std::cell::Cell<bool>,
    /// Счётчики тиков и показов для разработчика (`KDR_LOOP_STATS`).
    stats: Option<crate::loop_stats::LoopStats>,
    /// Окно целиком закрыто другими окнами, свёрнуто или на неактивном рабочем столе (`WindowEvent::Occluded`): кадр не готовится и не показывается, тики идут как всегда.
    occluded: bool,
    /// Разработчик зафиксировал видимость на весь запуск ([`OCCLUSION_VAR`]): `Some(true)` — окно всегда закрыто, `Some(false)` — всегда видно; события `Occluded` ничего не меняют.
    occlusion_override: Option<bool>,
    /// Что [`Self::apply_cursor`] выставил ОС в последний раз: (захвачен, виден). Совпавшее состояние ОС не повторяют: `set_cursor_grab` на macOS — обмен сообщениями с оконным сервером на каждый тик. Сбрасывается там, где ОС могла сама сменить состояние (фокус, вход и выход указателя, возврат окна).
    cursor_applied: Option<(bool, bool)>,
    /// Накопитель входов и выходов указателя ([`crate::pointer_edge`]).
    pointer_edges: crate::pointer_edge::PointerEdges,
    /// Заглушка цели для кадров без зрителя ([`Self::advance_unseen`]): сцена получает `GpuFrame`, но писать в него нельзя.
    unseen_target: Option<UnseenTarget>,
}

/// `KDR_OCCLUSION=hidden|visible` — для замеров и отладки: окно считается закрытым (кадры не готовятся) или видимым (кадры готовятся, что бы ни говорила ОС) весь запуск. Без переменной видимость ведут события `Occluded`.
pub const OCCLUSION_VAR: &str = "KDR_OCCLUSION";

/// Значение [`OCCLUSION_VAR`]: `Some(true)` — закрыто, `Some(false)` — видно.
fn occlusion_override_from_env() -> Option<bool> {
    match std::env::var(OCCLUSION_VAR).ok()?.as_str() {
        "hidden" => Some(true),
        "visible" => Some(false),
        _ => None,
    }
}

/// Крошечная цель-заглушка кадра без зрителя.
struct UnseenTarget {
    format: wgpu::TextureFormat,
    view: wgpu::TextureView,
    _texture: wgpu::Texture,
}

/// Сколько времени за проход цикла можно тратить на тики промотки ([`GpuScene::fast_forward`]). Остаток кадра 60 Гц уходит на показ и ввод.
const FAST_FORWARD_BUDGET: Duration = Duration::from_millis(12);

impl<S: SoundPlayer> SceneRuntime<S> {
    fn request_redraw(&self) {
        if matches!(self.driver.scene(), SceneNode::Gpu(_)) {
            self.show_pending.set(true);
            return;
        }
        self.redraw_now();
    }

    /// Перерисовка сразу (холст: событие; любая сцена: показ по расписанию тиков).
    fn redraw_now(&self) {
        if self.surface_state.drawable() && !self.occluded {
            if let Some(g) = &self.gfx {
                self.redraw_ours.set(true);
                g.window.request_redraw();
            }
        }
    }

    /// Поверхность нужно показать заново, даже если холст не менялся (размер, масштаб, возврат окна, expose).
    fn force_present(&mut self) {
        if let Some(g) = self.gfx.as_mut() {
            g.force_present = true;
        }
    }

    /// `from_tick` — команда пришла от тика: перерисовку решает расписание ([`crate::tick_clock::TickClock`]), а не каждый тик; смена сцены просит показ на ближайшем тике. Команда от события: холст перерисовывается сразу (меню отзывчиво), GPU-сцена ждёт расписания (отдельный кадр продвинул бы состояние тел лишний раз).
    fn apply(&mut self, cmd: SceneCmd, el: &ActiveEventLoop, from_tick: bool) {
        if matches!(cmd, SceneCmd::Quit) {
            el.exit();
            return;
        }
        let switched = matches!(&cmd, SceneCmd::Switch(_));
        if self.driver.apply(cmd) {
            if switched {
                self.input.on_scene_switch();
            }
            if from_tick {
                if switched {
                    self.show_pending.set(true);
                }
            } else if matches!(self.driver.scene(), SceneNode::Canvas(_)) {
                self.redraw_now();
            }
        }
        self.apply_cursor();
    }

    /// Снова спрятать стрелку ОС, если сцена рисует свой курсор. На macOS winit прячет стрелку прозрачной «зоной курсора» окна (`resetCursorRects`) и пересобирает зону, только когда видимость МЕНЯЕТСЯ; вернувшийся указатель (строка меню, Dock, Cmd-Tab) иногда остаётся системной стрелкой поверх курсора игры. Переключение видимости туда-обратно заставляет AppKit пересобрать зону.
    fn reassert_hidden_cursor(&mut self) {
        let Some(gfx) = &self.gfx else { return };
        if self.driver.cursor_mode() != CursorMode::Released {
            gfx.window.set_cursor_visible(true);
            gfx.window.set_cursor_visible(false);
        }
    }

    /// Отдать сцене и окну итог утихшего потока «указатель вышел/вернулся»: одно событие и одно повторное сокрытие стрелки на весь поток ([`crate::pointer_edge`]).
    fn settle_pointer(&mut self, el: &ActiveEventLoop) {
        let Some(done) = self.pointer_edges.poll(Instant::now()) else {
            return;
        };
        self.cursor_applied = None;
        if done.changed {
            self.dispatch(UiEvent::PointerInside(done.inside), el);
        }
        eprintln!(
            "kdrport window: указатель успокоился: в окне={}, сообщено сцене={}, спрятано заново={}",
            done.inside, done.changed, done.reassert
        );
        if done.reassert {
            self.reassert_hidden_cursor();
        }
        self.apply_cursor();
    }

    fn apply_cursor(&mut self) {
        if self.gfx.is_none() {
            return;
        }
        let mode = self.driver.cursor_mode();
        let focused = self.input.focused();
        let captured = focused && mode == CursorMode::Captured;
        let visible = !captured && !(focused && mode == CursorMode::Hidden);
        let wanted = (captured, visible);
        if self.cursor_applied == Some(wanted) {
            return;
        }
        self.cursor_applied = Some(wanted);
        eprintln!(
            "kdrport window: курсор ОС: захват={captured}, виден={visible} (режим сцены {mode:?}, фокус={focused})"
        );
        let Some(gfx) = &self.gfx else { return };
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
            gfx.window.set_cursor_visible(visible);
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
        self.apply(cmd, el, false);
    }

    fn tick(&mut self, dt: Duration, el: &ActiveEventLoop) {
        let cmd = self.with_scene(|scene, ctx| match scene {
            SceneNode::Canvas(scene) => scene.tick(dt, ctx),
            SceneNode::Gpu(scene) => scene.tick(dt, ctx),
        });
        self.apply(cmd, el, true);
    }

    fn input_target(&self) -> InputTarget {
        match self.driver.scene() {
            SceneNode::Canvas(_) => InputTarget::Canvas,
            SceneNode::Gpu(scene) => InputTarget::Gpu(scene.cursor_mode()),
        }
    }

    fn sync_surface_size(&mut self, physical_size: (u32, u32)) {
        self.force_present();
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

    /// Промотка: пока GPU-сцена просит её ([`GpuScene::fast_forward`]), гонять полные тики без показа, но не дольше [`FAST_FORWARD_BUDGET`] за проход — окно остаётся отзывчивым, а ввод доходит между проходами.
    fn fast_forward_burst(&mut self, el: &ActiveEventLoop) {
        let started = Instant::now();
        while self.scene_fast_forward() && started.elapsed() < FAST_FORWARD_BUDGET {
            if let Some(hook) = FRAME_HOOK.get() {
                hook();
            }
            self.tick(crate::tick_clock::tick_period(), el);
            if let Some(stats) = self.stats.as_mut() {
                stats.tick();
            }
            self.advance_unseen();
        }
    }

    fn scene_fast_forward(&self) -> bool {
        match self.driver.scene() {
            SceneNode::Gpu(scene) => scene.fast_forward(),
            SceneNode::Canvas(_) => false,
        }
    }

    /// Кадр GPU-сцены, пока окна не видно: сцена продвигает своё состояние (клипы и жребии тел, частицы, очереди) ровно как при показе, но проходы не кодируются, поверхность не берётся и ничего не показывается. Холст-сцены (меню) состояния в отрисовке не держат: для них кадра нет вовсе.
    fn advance_unseen(&mut self) {
        if !matches!(self.driver.scene(), SceneNode::Gpu(_)) || !self.surface_state.drawable() {
            return;
        }
        let frame_size = self.offscreen_frame_size();
        let Some(gfx) = self.gfx.as_ref() else { return };
        if self
            .unseen_target
            .as_ref()
            .is_none_or(|target| target.format != gfx.config.format)
        {
            let texture = gfx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("kdrport unseen frame"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: gfx.config.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.unseen_target = Some(UnseenTarget {
                format: gfx.config.format,
                view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
                _texture: texture,
            });
        }
        let Some(target) = self.unseen_target.as_ref() else {
            return;
        };
        let (width, height) = frame_size.unwrap_or((gfx.config.width, gfx.config.height));
        let mut encoder = gfx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("skin_ui gpu scene unseen"),
            });
        if let SceneNode::Gpu(scene) = self.driver.scene_mut() {
            let mut ctx = SceneCtx {
                sound: &self.sound,
                text: &self.text,
                present: None,
            };
            let mut frame = GpuFrame {
                device: &gfx.device,
                queue: &gfx.queue,
                encoder: &mut encoder,
                color: &target.view,
                format: gfx.config.format,
                width,
                height,
                scale_factor: if frame_size.is_some() {
                    1.0
                } else {
                    gfx.window.scale_factor() as f32
                },
            };
            scene.render_unseen(&mut ctx, &mut frame);
        }
        // Отправка (пусть пустая) сливает записи в буферы за этот кадр: иначе они копились бы в очереди все часы, что окно закрыто.
        gfx.queue.submit(std::iter::once(encoder.finish()));
    }

    fn present(&mut self, el: &ActiveEventLoop) {
        if !self.surface_state.drawable() || self.occluded {
            return;
        }
        if let Some(stats) = self.stats.as_mut() {
            stats.present();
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
                {
                    let mut ctx = SceneCtx {
                        sound: &self.sound,
                        text: &self.text,
                        present: None,
                    };
                    match scene.render_if_changed(&mut ctx) {
                        Some(canvas) => {
                            self.scene_canvas = Some(canvas);
                            self.scene_canvas_serial = None;
                        }
                        // Сцена холст не пересобирала; своего сохранённого нет (не должно быть) — собираем целиком.
                        None if self.scene_canvas.is_none() => {
                            self.scene_canvas = Some(scene.render(&mut ctx));
                            self.scene_canvas_serial = None;
                        }
                        None => {}
                    }
                }
                let Some(frame) = self.scene_canvas.as_ref() else {
                    return;
                };
                let mode = scene.presentation();
                self.input.set_canvas_scale(frame.scale);
                let viewport = canvas_viewport_scaled(
                    mode,
                    (gfx.config.width, gfx.config.height),
                    self.policy.logical_canvas,
                    frame.scale,
                );
                let action = present_canvas(
                    Some(&mut *gfx),
                    frame,
                    Some(viewport),
                    mode,
                    self.surface_state.drawable(),
                    self.scene_canvas_serial,
                );
                // Холст сцены теперь на поверхности под этим номером: пока сцена его не пересоберёт, пиксели не сравниваются.
                self.scene_canvas_serial = gfx.last_canvas.is_some().then_some(gfx.canvas_serial);
                if matches!(action, Some(SurfaceErrorAction::Exit)) {
                    el.exit();
                }
            }
            SceneNode::Gpu(scene) => {
                // Поверхность теперь показывает кадр GPU-сцены, не холста.
                gfx.last_canvas = None;
                gfx.canvas_serial += 1;
                self.scene_canvas = None;
                let output = match surface_texture_or_action(gfx.surface.get_current_texture()) {
                    Ok(output) => output,
                    Err(action) => match action {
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
                gfx.queue.present(output);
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
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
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

/// Потолок показа, Гц: `KDR_PRESENT_HZ` (для замеров), иначе частота текущего монитора, иначе 60.
fn present_rate_hz(window: Option<&Window>) -> f64 {
    if let Some(hz) = std::env::var("KDR_PRESENT_HZ")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|hz| *hz >= 1.0)
    {
        return hz;
    }
    window
        .and_then(Window::current_monitor)
        .and_then(|m| m.refresh_rate_millihertz())
        .map_or(60.0, |mhz| f64::from(mhz) / 1000.0)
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
        crate::boot::mark("  window: resumed");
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
        crate::boot::mark("  window: attributes ready");
        let window = match el.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.error = Some(e.into());
                el.exit();
                return;
            }
        };
        crate::boot::mark("  window created");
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
        self.cursor_applied = None;
        self.apply_cursor();
        let refresh_hz = present_rate_hz(self.gfx.as_ref().map(|g| &*g.window));
        eprintln!(
            "kdrport loop: тик {}/с, потолок показа {refresh_hz:.1} Гц",
            crate::tick_clock::TICK_RATE
        );
        self.clock = Some(crate::tick_clock::TickClock::new(
            Instant::now(),
            refresh_hz,
        ));
        crate::boot::mark("  window: graphics ready");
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
            // Окно снова видно (развёрнуто из Dock, вышло из-под другого): поверхность могла потерять содержимое.
            WindowEvent::Occluded(false) => {
                self.occluded = self.occlusion_override == Some(true);
                self.cursor_applied = None;
                self.force_present();
                self.request_redraw();
            }
            // Окна не видно: кадр не готовится, пока оно не вернётся ([`Self::advance_unseen`]).
            WindowEvent::Occluded(true) => {
                self.occluded = self.occlusion_override.unwrap_or(true);
            }
            WindowEvent::Focused(focused) => {
                self.cursor_applied = None;
                if focused {
                    self.force_present();
                }
                let event = self.input.focus(focused);
                self.dispatch(event, el);
                if focused {
                    self.reassert_hidden_cursor();
                }
                self.apply_cursor();
            }
            // Указатель ушёл из окна (выехала строка меню или Dock полноэкранного окна, второй монитор) и вернулся: сцена со своим курсором его не рисует, пока ОС показывает стрелку.
            // События не доходят до сцены по одному: на macOS пересборка зоны курсора сама рождает новые выходы и входы (дребезг ~20 пар за 0,1 с), поэтому итог отдаёт [`Self::settle_pointer`] из `about_to_wait`, когда поток утих.
            WindowEvent::CursorLeft { .. } => {
                self.pointer_edges.event(false, Instant::now());
            }
            WindowEvent::CursorEntered { .. } => {
                self.pointer_edges.event(true, Instant::now());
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
            WindowEvent::RedrawRequested => {
                if !self.redraw_ours.replace(false) {
                    self.force_present();
                    // GPU-сцене системная перерисовка (expose) кадр не строит: показ на ближайшем тике.
                    if matches!(self.driver.scene(), SceneNode::Gpu(_)) {
                        self.show_pending.set(true);
                        return;
                    }
                }
                self.present(el);
            }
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
        self.settle_pointer(el);
        // Расписание тиков: фиксированный шаг ограничителя оригинала (`sub_4AF4A0`, порог 100/с), не зависящий от монитора и стоимости кадра.
        // Под занавесом хода компьютера кадр пуст, и без ровного шага ход (считаемый кадрами) шёл бы с частотой экрана.
        let Some(clock) = self.clock.as_mut() else {
            return;
        };
        let plan = clock.poll(Instant::now());
        if plan.ticks == 0 {
            el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(clock.next_tick()));
            return;
        }
        let show = plan.show | self.show_pending.replace(false);
        for index in 0..plan.ticks {
            let last = index + 1 == plan.ticks;
            if last {
                // Промотка сцены ([`GpuScene::fast_forward`]): лишние тики без показа — перед последним, чтобы показанный кадр был самым свежим.
                self.fast_forward_burst(el);
            }
            if let Some(hook) = FRAME_HOOK.get() {
                hook();
            }
            self.tick(crate::tick_clock::tick_period(), el);
            if let Some(stats) = self.stats.as_mut() {
                stats.tick();
            }
            if last && show && !self.occluded {
                // Кадр последнего тика показывается: сцена строит его в `RedrawRequested`.
                self.redraw_now();
            } else {
                // Тик без показа — тот же расчёт кадра, но без проходов и поверхности.
                self.advance_unseen();
            }
        }
        if let Some(clock) = self.clock.as_ref() {
            el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(clock.next_tick()));
        }
    }

    /// Fires for every way the loop stops, including OS-initiated termination (`Cmd+Q` on
    /// macOS) where `run_app` never returns to its caller. See [`run_scenes`]'s doc comment.
    fn exiting(&mut self, _el: &ActiveEventLoop) {
        if let Some(on_shutdown) = self.on_shutdown.take() {
            on_shutdown();
        }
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
