use skin_ui::raster::Canvas;
use skin_ui::scene::{
    CursorMode, GpuFrame, GpuScene, Scene, SceneCmd, SceneCtx, SceneDriver, SceneNode,
    UiElementState, UiEvent, UiMouseButton, UiWheelDelta,
};
use skin_ui::window::{
    letterbox, route_canvas_button, route_cursor, surface_error_action, surface_to_logical,
    InputRouter, InputTarget, SurfaceErrorAction, SurfaceState, Viewport,
};
use std::time::Duration;
use winit::keyboard::KeyCode;

struct CanvasScene;
impl Scene for CanvasScene {
    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        Canvas::new(800, 600)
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
}

#[test]
fn letterbox_uses_the_whole_surface_at_native_canvas_size() {
    assert_eq!(
        letterbox((800, 600), (800, 600)),
        Viewport::new(0, 0, 800, 600)
    );
}

#[test]
fn letterbox_centres_widescreen_and_ultrawide_surfaces() {
    assert_eq!(
        letterbox((1280, 720), (800, 600)),
        Viewport::with_logical(160, 0, 960, 720, (800, 600))
    );
    assert_eq!(
        letterbox((3440, 1440), (800, 600)),
        Viewport::with_logical(760, 0, 1920, 1440, (800, 600))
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
        Viewport::with_logical(160, 0, 960, 720, (800, 600))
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
    let viewport = letterbox((1280, 720), (800, 600));
    assert_eq!(surface_to_logical(viewport, (160.0, 0.0)), Some((0, 0)));
    assert_eq!(
        surface_to_logical(viewport, (640.0, 360.0)),
        Some((400, 300))
    );
    assert_eq!(
        surface_to_logical(viewport, (1119.999, 719.999)),
        Some((799, 599))
    );
    assert_eq!(surface_to_logical(viewport, (159.999, 0.0)), None);
    assert_eq!(surface_to_logical(viewport, (1120.0, 0.0)), None);
    assert_eq!(surface_to_logical(viewport, (160.0, 720.0)), None);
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
    assert_eq!(
        input.relative(InputTarget::Gpu(CursorMode::Released), (12.5, -3.25)),
        None
    );
    assert_eq!(
        input.relative(InputTarget::Gpu(CursorMode::Captured), (12.5, -3.25)),
        Some(UiEvent::RelativeMouseMotion {
            delta: (12.5, -3.25)
        })
    );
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
