//! Роутер ввода: события winit → события сцены (кнопки, колесо, курсор).

use super::*;

/// Pure translation/state reducer used by `SceneRuntime` for every winit input path.
/// It owns only physical surface dimensions, focus and the Canvas letterbox hit state.
#[derive(Clone, Debug)]
pub struct InputRouter {
    pub(super) surface: (u32, u32),
    pub(super) logical_canvas: (u32, u32),
    pub(super) focused: bool,
    pub(super) canvas_pointer_inside: bool,
    /// Способ вывода холста активной сцены: от него зависит вьюпорт, по которому мышь переводится в точки холста.
    pub(super) canvas_mode: crate::scene::CanvasPresentation,
    /// Множитель последнего показанного холста сцены (1 — обычный, больше — HD): вписывание HD нецелое, мышь должна идти тем же вьюпортом.
    pub(super) canvas_scale: u32,
}

impl InputRouter {
    pub fn new(surface: (u32, u32), logical_canvas: (u32, u32)) -> Self {
        Self {
            surface,
            logical_canvas,
            focused: true,
            canvas_pointer_inside: false,
            canvas_mode: crate::scene::CanvasPresentation::Letterbox,
            canvas_scale: 1,
        }
    }

    /// Сообщить, как сейчас выводится холст сцены ([`Scene::presentation`](crate::scene::Scene::presentation)): курсор переводится в точки холста тем же вьюпортом, каким холст нарисован (родной размер 100% — не тем, что целый множитель).
    pub fn set_canvas_mode(&mut self, mode: crate::scene::CanvasPresentation) {
        self.canvas_mode = mode;
    }

    /// Сообщить множитель холста, который драйвер только что вывел ([`crate::raster::Canvas::scale`]).
    pub fn set_canvas_scale(&mut self, scale: u32) {
        self.canvas_scale = scale.max(1);
    }

    pub fn focused(&self) -> bool {
        self.focused
    }

    pub(super) fn reset_canvas_pointer(&mut self) {
        self.canvas_pointer_inside = false;
    }

    /// Called by the scene reducer for every Canvas↔GPU or Canvas↔Canvas replacement.
    pub fn on_scene_switch(&mut self) {
        self.reset_canvas_pointer();
    }

    pub fn cursor(&mut self, target: InputTarget, physical: (f64, f64)) -> Option<UiEvent> {
        match target {
            InputTarget::Canvas => {
                let event = route_canvas_cursor_scaled(
                    self.canvas_mode,
                    self.surface,
                    self.logical_canvas,
                    self.canvas_scale,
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

pub(super) fn map_state(state: ElementState) -> UiElementState {
    if state == ElementState::Pressed {
        UiElementState::Pressed
    } else {
        UiElementState::Released
    }
}

pub(super) fn map_button(button: MouseButton) -> UiMouseButton {
    match button {
        MouseButton::Left => UiMouseButton::Left,
        MouseButton::Right => UiMouseButton::Right,
        MouseButton::Middle => UiMouseButton::Middle,
        MouseButton::Back => UiMouseButton::Back,
        MouseButton::Forward => UiMouseButton::Forward,
        MouseButton::Other(value) => UiMouseButton::Other(value),
    }
}

pub(super) fn map_wheel(delta: MouseScrollDelta) -> UiWheelDelta {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => UiWheelDelta::Lines(x, y),
        MouseScrollDelta::PixelDelta(position) => UiWheelDelta::Pixels(position.x, position.y),
    }
}
