//! Вьюпорт окна: вписывание холста (letterbox), перевод координат курсора и кнопок в холст.

use super::*;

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

/// HD-холст ([`crate::raster::Canvas::scale`] больше 1): логические 4:3 вписываются в окно НЕцелым множителем — наибольшим, что влезает. Целый множитель тут не нужен: картинка приходит в большем разрешении и уменьшается усреднением ([`crate::raster::downscale_area`]), пиксельных деталей, которые рвёт дробный масштаб, в ней нет.
pub fn fit_fractional(surface: (u32, u32), logical: (u32, u32)) -> Viewport {
    let (sw, sh) = surface;
    let (lw, lh) = logical;
    if sw == 0 || sh == 0 || lw == 0 || lh == 0 {
        return Viewport::default();
    }
    let (width, height) = if u64::from(sw) * u64::from(lh) <= u64::from(sh) * u64::from(lw) {
        (
            sw,
            ((u64::from(sw) * u64::from(lh)) / u64::from(lw)).max(1) as u32,
        )
    } else {
        (
            ((u64::from(sh) * u64::from(lw)) / u64::from(lh)).max(1) as u32,
            sh,
        )
    };
    Viewport {
        x: (sw - width) / 2,
        y: (sh - height) / 2,
        width,
        height,
        logical_size: (lw, lh),
    }
}

/// [`canvas_viewport`] для холста с множителем `canvas_scale`: при `1` — ровно он, при большем — [`fit_fractional`] (способ вывода при этом значения не имеет: «родной размер» у HD-картинки смысла не имеет, вписывается во всё окно; размытые поля задаёт сам способ). `logical` — ЛОГИЧЕСКИЙ размер холста (800×600), `logical_size` вьюпорта остаётся им же: координаты мыши идут через [`surface_to_logical`] в логических пикселях.
pub fn canvas_viewport_scaled(
    mode: crate::scene::CanvasPresentation,
    surface: (u32, u32),
    logical: (u32, u32),
    canvas_scale: u32,
) -> Viewport {
    if canvas_scale > 1 {
        fit_fractional(surface, logical)
    } else {
        canvas_viewport(mode, surface, logical)
    }
}

pub(super) fn fit_canvas(surface: (u32, u32), logical: (u32, u32), max_scale: u32) -> Viewport {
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
    route_canvas_cursor_scaled(mode, surface, logical_canvas, 1, physical)
}

/// [`route_canvas_cursor`] для холста с множителем `canvas_scale` ([`canvas_viewport_scaled`]): HD-холст вписан нецелым множителем, и мышь обязана переводиться тем же вьюпортом. Точка остаётся в ЛОГИЧЕСКИХ координатах (800×600).
pub fn route_canvas_cursor_scaled(
    mode: crate::scene::CanvasPresentation,
    surface: (u32, u32),
    logical_canvas: (u32, u32),
    canvas_scale: u32,
    physical: (f64, f64),
) -> Option<crate::scene::UiEvent> {
    surface_to_logical(
        canvas_viewport_scaled(mode, surface, logical_canvas, canvas_scale),
        physical,
    )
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

#[cfg(test)]
mod hd_viewport_tests {
    use super::*;
    use crate::scene::CanvasPresentation as P;

    /// HD-холст вписывается наибольшим нецелым множителем, 4:3 по центру; «родной размер» ему не нужен.
    #[test]
    fn an_hd_canvas_is_fitted_by_a_fractional_factor_whatever_the_mode() {
        for mode in [
            P::Letterbox,
            P::Native,
            P::BlurredBackdrop(60),
            P::NativeBlurred(60),
        ] {
            let v = canvas_viewport_scaled(mode, (1920, 1080), (800, 600), 4);
            assert_eq!(
                (v.x, v.y, v.width, v.height),
                (240, 0, 1440, 1080),
                "{mode:?}"
            );
            assert_eq!(v.logical_size, (800, 600));
        }
        // Окно уже, чем 4:3: ограничивает ширина.
        let v = canvas_viewport_scaled(P::Letterbox, (1000, 1000), (800, 600), 4);
        assert_eq!((v.x, v.y, v.width, v.height), (0, 125, 1000, 750));
        // Множитель 1 — прежнее поведение, целым множителем.
        let v = canvas_viewport_scaled(P::Letterbox, (1920, 1080), (800, 600), 1);
        assert_eq!((v.width, v.height), (800, 600));
        assert_eq!(v, canvas_viewport(P::Letterbox, (1920, 1080), (800, 600)));
    }

    /// Мышь по HD-вьюпорту остаётся в логических 800×600.
    #[test]
    fn the_mouse_stays_in_logical_800_by_600_on_an_hd_canvas() {
        let at =
            |point| route_canvas_cursor_scaled(P::Letterbox, (1920, 1080), (800, 600), 4, point);
        assert_eq!(
            at((240.5, 0.5)),
            Some(crate::scene::UiEvent::MouseMove { x: 0, y: 0 })
        );
        assert_eq!(
            at((1679.5, 1079.5)),
            Some(crate::scene::UiEvent::MouseMove { x: 799, y: 599 })
        );
        assert_eq!(at((100.0, 500.0)), None, "поле слева");
        // Центр окна — центр холста.
        assert_eq!(
            at((960.0, 540.0)),
            Some(crate::scene::UiEvent::MouseMove { x: 400, y: 300 })
        );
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
