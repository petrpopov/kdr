use skin_ui::raster::Canvas;
use skin_ui::scene::{
    CanvasPresentation, CursorMode, GpuFrame, GpuScene, Scene, SceneCmd, SceneCtx, SceneDriver,
    SceneNode, UiElementState, UiEvent, UiMouseButton, UiWheelDelta,
};
use skin_ui::window::{
    canvas_viewport, letterbox, native_viewport, route_canvas_button, route_cursor,
    surface_error_action, surface_to_logical, InputRouter, InputTarget, SurfaceErrorAction,
    SurfaceState, Viewport,
};
use std::any::Any;
use std::time::Duration;
use winit::keyboard::KeyCode;

struct CanvasScene;
impl Scene for CanvasScene {
    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        Canvas::new(800, 600)
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

struct DirectGpuScene;
impl GpuScene for DirectGpuScene {
    fn tick(&mut self, _dt: Duration, _ctx: &mut SceneCtx) -> SceneCmd {
        SceneCmd::Continue
    }
    fn on_event(&mut self, _event: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        SceneCmd::Continue
    }
    fn render(&mut self, _ctx: &mut SceneCtx, _frame: &mut GpuFrame<'_>) {}
    fn cursor_mode(&self) -> CursorMode {
        CursorMode::Captured
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[test]
fn letterbox_uses_the_whole_surface_at_native_canvas_size() {
    assert_eq!(
        letterbox((800, 600), (800, 600)),
        Viewport::new(0, 0, 800, 600)
    );
}

/// The scale is snapped to a whole number. 1280×720 fits ×1.2 of the Canvas, but presenting at
/// ×1.2 through the `Nearest` sampler duplicates some source columns and not others, which is what
/// made the options sliders' 1 px separators come out `1,2,1,1,1,1` on screen
///. So it presents ×1 and pads with black bars.
#[test]
fn letterbox_snaps_widescreen_and_ultrawide_surfaces_to_a_whole_scale() {
    assert_eq!(
        letterbox((1280, 720), (800, 600)),
        Viewport::with_logical(240, 60, 800, 600, (800, 600))
    );
    // 3440/800 = 4, 1440/600 = 2 -> the height is the binding dimension, so ×2.
    assert_eq!(
        letterbox((3440, 1440), (800, 600)),
        Viewport::with_logical(920, 120, 1600, 1200, (800, 600))
    );
    // The port's default window is exactly ×2 and has no bars at all.
    assert_eq!(
        letterbox((1600, 1200), (800, 600)),
        Viewport::with_logical(0, 0, 1600, 1200, (800, 600))
    );
    // 1920×1080 is ×2 across but only ×1 down (1080 / 600 = 1), so it presents ×1 with bars on all
    // four sides rather than the old 1440×1080 ×1.8 stretch.
    assert_eq!(
        letterbox((1920, 1080), (800, 600)),
        Viewport::with_logical(560, 240, 800, 600, (800, 600))
    );
}

#[test]
fn letterbox_centres_portrait_and_uses_physical_hidpi_dimensions() {
    assert_eq!(
        letterbox((800, 1200), (800, 600)),
        Viewport::with_logical(0, 300, 800, 600, (800, 600))
    );
    // 1280×720 is the physical drawable size for a 640×360 logical-points window at 2×.
    assert_eq!(
        letterbox((1280, 720), (800, 600)),
        Viewport::with_logical(240, 60, 800, 600, (800, 600))
    );
}

/// A window SMALLER than the Canvas has no whole scale to snap to (`k` would be `0`). It must not
/// produce an empty viewport, and it must not produce an oversized one either: a viewport wider
/// than the render target is a wgpu validation error inside the present path. It falls back to the
/// fractional aspect-preserving fit.
#[test]
fn letterbox_below_the_canvas_falls_back_to_a_fitting_viewport_instead_of_zero() {
    for surface in [(640u32, 480u32), (700, 400), (400, 700), (1, 1), (799, 599)] {
        let viewport = letterbox(surface, (800, 600));
        assert!(
            viewport.x + viewport.width <= surface.0 && viewport.y + viewport.height <= surface.1,
            "{surface:?} produced a viewport outside the surface: {viewport:?}"
        );
        // A degenerate 1×1 surface still rounds to a zero-height viewport (it always did, and the
        // present path skips an empty viewport); anything a user can actually see must be drawable.
        if surface.0 >= 100 && surface.1 >= 100 {
            assert!(
                viewport.width > 0 && viewport.height > 0,
                "{surface:?} produced an empty viewport"
            );
        }
    }
    assert_eq!(
        letterbox((640, 480), (800, 600)),
        Viewport::with_logical(0, 0, 640, 480, (800, 600))
    );
    assert_eq!(
        letterbox((700, 400), (800, 600)),
        Viewport::with_logical(83, 0, 533, 400, (800, 600))
    );
}

#[test]
fn letterbox_is_defensive_for_zero_dimensions() {
    assert_eq!(letterbox((0, 600), (800, 600)), Viewport::new(0, 0, 0, 0));
    assert_eq!(letterbox((800, 0), (800, 600)), Viewport::new(0, 0, 0, 0));
    assert_eq!(letterbox((800, 600), (0, 600)), Viewport::new(0, 0, 0, 0));
    assert_eq!(letterbox((800, 600), (800, 0)), Viewport::new(0, 0, 0, 0));
}

#[test]
fn surface_positions_are_inverse_mapped_and_black_bars_are_exclusive() {
    // ×1 in a 1280×720 window: the sheet sits at (240, 60) and the bars are everything else.
    let viewport = letterbox((1280, 720), (800, 600));
    assert_eq!(surface_to_logical(viewport, (240.0, 60.0)), Some((0, 0)));
    assert_eq!(
        surface_to_logical(viewport, (640.0, 360.0)),
        Some((400, 300))
    );
    assert_eq!(
        surface_to_logical(viewport, (1039.999, 659.999)),
        Some((799, 599))
    );
    assert_eq!(surface_to_logical(viewport, (239.999, 60.0)), None);
    assert_eq!(surface_to_logical(viewport, (1040.0, 60.0)), None);
    assert_eq!(surface_to_logical(viewport, (240.0, 660.0)), None);
    assert_eq!(surface_to_logical(viewport, (240.0, 59.999)), None);

    // ×2 in the default window: two physical pixels per Canvas pixel, no bars.
    let doubled = letterbox((1600, 1200), (800, 600));
    assert_eq!(surface_to_logical(doubled, (0.0, 0.0)), Some((0, 0)));
    assert_eq!(surface_to_logical(doubled, (1.0, 1.0)), Some((0, 0)));
    assert_eq!(surface_to_logical(doubled, (2.0, 2.0)), Some((1, 1)));
    assert_eq!(
        surface_to_logical(doubled, (1599.0, 1199.0)),
        Some((799, 599))
    );
    assert_eq!(surface_to_logical(doubled, (1600.0, 0.0)), None);
}

#[test]
fn zero_viewport_never_maps_cursor_positions() {
    assert_eq!(
        surface_to_logical(Viewport::new(0, 0, 0, 0), (0.0, 0.0)),
        None
    );
}

#[test]
fn canvas_gpu_canvas_switches_keep_the_same_graphics_generation() {
    let mut driver = SceneDriver::new(SceneNode::Canvas(Box::new(CanvasScene)));
    let generation = driver.graphics_generation();
    driver.apply(SceneCmd::Switch(SceneNode::Gpu(Box::new(DirectGpuScene))));
    assert_eq!(driver.graphics_generation(), generation);
    driver.apply(SceneCmd::Switch(SceneNode::Canvas(Box::new(CanvasScene))));
    assert_eq!(driver.graphics_generation(), generation);
}

/// Мышь переводится в точки холста тем же вьюпортом, каким холст нарисован: в родном размере 100% на окне 1600×1200 холст лежит 400..1200 × 300..900, а не ×2 на всё окно.
#[test]
fn the_pointer_follows_the_native_viewport_when_the_scene_is_shown_at_100_percent() {
    let mut input = InputRouter::new((1600, 1200), (800, 600));
    input.set_canvas_mode(CanvasPresentation::NativeBlurred(60));
    assert_eq!(
        input.cursor(InputTarget::Canvas, (800.0, 600.0)),
        Some(UiEvent::MouseMove { x: 400, y: 300 })
    );
    assert_eq!(input.cursor(InputTarget::Canvas, (100.0, 100.0)), None);
    input.set_canvas_mode(CanvasPresentation::BlurredBackdrop(60));
    assert_eq!(
        input.cursor(InputTarget::Canvas, (800.0, 600.0)),
        Some(UiEvent::MouseMove { x: 400, y: 300 })
    );
    assert_eq!(
        input.cursor(InputTarget::Canvas, (100.0, 100.0)),
        Some(UiEvent::MouseMove { x: 50, y: 50 })
    );
}

#[test]
fn cursor_routing_letterboxes_canvas_but_keeps_gpu_coordinates_physical() {
    assert_eq!(
        route_cursor(false, (1280, 720), (800, 600), (640.0, 360.0)),
        Some(UiEvent::MouseMove { x: 400, y: 300 })
    );
    assert_eq!(
        route_cursor(false, (1280, 720), (800, 600), (10.0, 10.0)),
        None
    );
    assert_eq!(
        route_cursor(true, (1280, 720), (800, 600), (640.0, 360.0)),
        Some(UiEvent::CursorPosition {
            physical: (640.0, 360.0)
        })
    );
}

#[test]
fn canvas_black_bars_cannot_reuse_a_previous_cursor_position_for_clicks() {
    assert_eq!(
        route_canvas_button(false, UiMouseButton::Left, UiElementState::Pressed),
        None
    );
    assert_eq!(
        route_canvas_button(true, UiMouseButton::Left, UiElementState::Pressed),
        Some(UiEvent::MouseDown)
    );
}

#[test]
fn input_router_translates_live_input_and_resets_canvas_hit_state_on_switch() {
    let mut input = InputRouter::new((1280, 720), (800, 600));
    assert_eq!(
        input.cursor(InputTarget::Canvas, (640.0, 360.0)),
        Some(UiEvent::MouseMove { x: 400, y: 300 })
    );
    assert_eq!(
        input.mouse_button(
            InputTarget::Canvas,
            winit::event::MouseButton::Left,
            winit::event::ElementState::Pressed,
        ),
        Some(UiEvent::MouseDown)
    );

    input.on_scene_switch(); // Canvas → GPU → Canvas must discard the old hit.
    assert_eq!(
        input.mouse_button(
            InputTarget::Canvas,
            winit::event::MouseButton::Left,
            winit::event::ElementState::Pressed,
        ),
        None
    );
    assert_eq!(
        input.key(KeyCode::KeyW, winit::event::ElementState::Pressed, false),
        UiEvent::Key {
            code: KeyCode::KeyW,
            state: UiElementState::Pressed,
            repeat: false
        }
    );
    assert_eq!(
        input.key(KeyCode::KeyW, winit::event::ElementState::Pressed, true),
        UiEvent::Key {
            code: KeyCode::KeyW,
            state: UiElementState::Pressed,
            repeat: true
        }
    );
    assert_eq!(
        input.key(KeyCode::KeyW, winit::event::ElementState::Released, false),
        UiEvent::Key {
            code: KeyCode::KeyW,
            state: UiElementState::Released,
            repeat: false
        }
    );
    assert_eq!(
        input.wheel(winit::event::MouseScrollDelta::LineDelta(1.0, -2.0)),
        UiEvent::Wheel(UiWheelDelta::Lines(1.0, -2.0))
    );
    assert_eq!(
        input.cursor(InputTarget::Gpu(CursorMode::Captured), (1119.0, 719.0)),
        Some(UiEvent::CursorPosition {
            physical: (1119.0, 719.0)
        })
    );
    assert_eq!(
        input.mouse_button(
            InputTarget::Gpu(CursorMode::Captured),
            winit::event::MouseButton::Right,
            winit::event::ElementState::Released,
        ),
        Some(UiEvent::MouseButton {
            button: UiMouseButton::Right,
            state: UiElementState::Released
        })
    );
    assert_eq!(
        input.resize((1920, 1080)),
        UiEvent::Resized {
            physical_size: (1920, 1080)
        }
    );
    assert_eq!(input.focus(false), UiEvent::Focused(false));
    assert_eq!(
        input.relative(InputTarget::Gpu(CursorMode::Captured), (12.5, -3.25)),
        None,
        "focus loss must stop device relative motion"
    );
    input.focus(true);
    // ⛔ GPU-сцена получает сырое движение устройства в ОБОИХ режимах курсора. Раньше тест утверждал
    // `None` для `Released`, и этот гейт оставлял обычную (незахваченную) камеру без источника
    // движения, кроме разности двух позиций ОС-курсора — величины после кривой ускорения указателя,
    // из-за чего камера порта казалась медленной и инерционной рядом с счётчиками DirectInput
    // оригинала (`CMouse::poll`, `0x4AD1AA`). Значить ли движение что-то — решение сцены, доставка
    // — окна.
    for mode in [CursorMode::Released, CursorMode::Captured] {
        assert_eq!(
            input.relative(InputTarget::Gpu(mode), (12.5, -3.25)),
            Some(UiEvent::RelativeMouseMotion {
                delta: (12.5, -3.25)
            }),
            "{mode:?}"
        );
    }
    // A canvas scene still gets none — its widgets work in absolute coordinates.
    assert_eq!(input.relative(InputTarget::Canvas, (12.5, -3.25)), None);
}

#[test]
fn close_scale_and_focus_loss_are_translated_by_the_runtime_router() {
    let mut input = InputRouter::new((1280, 720), (800, 600));
    assert_eq!(input.close(), UiEvent::Close);
    assert_eq!(
        input.scale_factor(2.0, (1920, 1080)),
        UiEvent::ScaleFactorChanged {
            scale_factor: 2.0,
            physical_size: (1920, 1080)
        }
    );
    // After the resize the surface is 1920×1080. ×2 needs 1200 rows, so it snaps to ×1: an 800×600
    // sheet centred at (560, 240), whose centre is still the window's centre.
    assert_eq!(
        input.cursor(InputTarget::Canvas, (960.0, 540.0)),
        Some(UiEvent::MouseMove { x: 400, y: 300 })
    );
    input.focus(false);
    input.focus(true);
    assert_eq!(
        input.mouse_button(
            InputTarget::Canvas,
            winit::event::MouseButton::Left,
            winit::event::ElementState::Pressed,
        ),
        None,
        "focus loss clears the Canvas hit state until a new cursor position arrives"
    );
}

#[test]
fn surface_state_suspends_on_zero_size_and_classifies_surface_errors() {
    let mut surface = SurfaceState::new((1280, 720));
    assert!(surface.drawable());
    surface.resize((0, 720));
    assert!(
        !surface.drawable(),
        "zero physical dimensions block acquire and redraw"
    );
    surface.resize((1920, 1080));
    assert!(surface.drawable());
    assert_eq!(surface.physical_size(), (1920, 1080));
    assert_eq!(
        surface_error_action(wgpu::SurfaceError::Lost),
        SurfaceErrorAction::Reconfigure
    );
    assert_eq!(
        surface_error_action(wgpu::SurfaceError::Outdated),
        SurfaceErrorAction::Reconfigure
    );
    assert_eq!(
        surface_error_action(wgpu::SurfaceError::Timeout),
        SurfaceErrorAction::Skip
    );
    assert_eq!(
        surface_error_action(wgpu::SurfaceError::OutOfMemory),
        SurfaceErrorAction::Exit
    );
}

/// Родной размер (решение владельца): холст 1:1 пикселей по центру, множитель не выше 1 — на 2К и 4К картинка не растягивается целым ×2/×3.
#[test]
fn native_viewport_never_scales_the_canvas_up() {
    assert_eq!(
        native_viewport((2560, 1440), (800, 600)),
        Viewport::with_logical(880, 420, 800, 600, (800, 600))
    );
    assert_eq!(
        native_viewport((3840, 2160), (800, 600)),
        Viewport::with_logical(1520, 780, 800, 600, (800, 600))
    );
    assert_eq!(
        native_viewport((800, 600), (800, 600)),
        Viewport::with_logical(0, 0, 800, 600, (800, 600))
    );
}

/// Окно меньше холста: родной размер вписывается ВНИЗ с сохранением пропорций (билинейно, см. `present_canvas`), а не обрезается.
#[test]
fn native_viewport_fits_down_into_a_smaller_window() {
    let viewport = native_viewport((640, 600), (800, 600));
    assert_eq!((viewport.width, viewport.height), (640, 480));
    assert_eq!((viewport.x, viewport.y), (0, 60));
}

/// Способ вывода выбирает вьюпорт: меню и фильмы — целый множитель, загрузка — родной размер.
#[test]
fn the_presentation_mode_picks_the_viewport() {
    let surface = (2560, 1440);
    let whole = letterbox(surface, (800, 600));
    assert_eq!((whole.width, whole.height), (1600, 1200));
    assert_eq!(
        canvas_viewport(CanvasPresentation::Letterbox, surface, (800, 600)),
        whole
    );
    assert_eq!(
        canvas_viewport(CanvasPresentation::BlurredBackdrop(60), surface, (800, 600)),
        whole,
        "размытый фон не меняет сам холст, только заполняет поля вокруг него"
    );
    assert_eq!(
        canvas_viewport(CanvasPresentation::Native, surface, (800, 600)),
        native_viewport(surface, (800, 600))
    );
    assert_eq!(
        canvas_viewport(CanvasPresentation::NativeBlurred(60), surface, (800, 600)),
        native_viewport(surface, (800, 600)),
        "размытые поля не меняют размер самого холста: родной 100%"
    );
}

/// Сцена по умолчанию выводится с чёрными полями, как и раньше.
#[test]
fn a_scene_presents_letterboxed_unless_it_says_otherwise() {
    assert_eq!(CanvasScene.presentation(), CanvasPresentation::Letterbox);
}
