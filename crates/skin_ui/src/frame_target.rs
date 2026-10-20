//! Разрешение кадра GPU-сцены в полноэкранных режимах. Игрок выбирает ширину×высоту; сцена рисует
//! кадр ровно этого размера во внеэкранную цель, а окно растягивает её на поверхность билинейно, с
//! сохранением пропорций (чёрные поля). Здесь только чистая арифметика: выбор размера, прямоугольник
//! вписывания и перевод курсора из пикселей поверхности в пиксели кадра. Сами текстуры и проход
//! растягивания — в `window`.
use crate::scene::UiEvent;
use crate::window::Viewport;

/// Меньше кадр не делаем: сцене нужно место под панели интерфейса (640×480 — родной размер HUD оригинала).
pub const MIN_FRAME: (u32, u32) = (640, 480);

/// Размер кадра для запрошенного `requested` на поверхности `surface` при пределе текстуры `max_texture`.
///
/// Каждая ось зажата отдельно: не меньше [`MIN_FRAME`] (если сама поверхность меньше — не меньше поверхности) и не больше поверхности и предела текстуры: кадр крупнее экрана только тратил бы видеопамять, а увеличить его растягивание не может.
#[must_use]
pub fn choose_frame_size(
    requested: (u32, u32),
    surface: (u32, u32),
    max_texture: u32,
) -> (u32, u32) {
    let axis = |want: u32, screen: u32, floor: u32| {
        let hi = screen.min(max_texture).max(1);
        want.clamp(floor.min(hi), hi)
    };
    (
        axis(requested.0, surface.0, MIN_FRAME.0),
        axis(requested.1, surface.1, MIN_FRAME.1),
    )
}

/// Нужна ли внеэкранная цель: кадр того же размера, что поверхность, рисуется прямо в неё, без лишнего прохода.
#[must_use]
pub const fn needs_offscreen(frame: (u32, u32), surface: (u32, u32)) -> bool {
    frame.0 != surface.0 || frame.1 != surface.1
}

/// Прямоугольник на поверхности, в который вписан кадр `frame`: пропорции сохраняются, центр совпадает с центром поверхности, остальное — чёрные поля. Масштаб дробный (в отличие от холста меню, которому нужен целый).
#[must_use]
pub fn fit_rect(surface: (u32, u32), frame: (u32, u32)) -> Viewport {
    let (sw, sh) = surface;
    let (fw, fh) = frame;
    if sw == 0 || sh == 0 || fw == 0 || fh == 0 {
        return Viewport::default();
    }
    let (sw64, sh64, fw64, fh64) = (u64::from(sw), u64::from(sh), u64::from(fw), u64::from(fh));
    let round_div = |num: u64, den: u64| ((num * 2 + den) / (den * 2)) as u32;
    let (width, height) = if sw64 * fh64 <= sh64 * fw64 {
        // Упёрлись в ширину.
        (sw, round_div(sw64 * fh64, fw64).clamp(1, sh))
    } else {
        (round_div(sh64 * fw64, fh64).clamp(1, sw), sh)
    };
    Viewport {
        x: (sw - width) / 2,
        y: (sh - height) / 2,
        width,
        height,
        logical_size: frame,
    }
}

/// Курсор из пикселей поверхности в пиксели кадра (дробные, как приходят от ОС). Точка в чёрном поле зажимается к ближайшему краю кадра: указатель, ушедший за картинку, остаётся на её границе, а не пропадает и не прыгает.
#[must_use]
pub fn surface_to_frame(rect: Viewport, point: (f64, f64)) -> (f64, f64) {
    if rect.width == 0 || rect.height == 0 || !point.0.is_finite() || !point.1.is_finite() {
        return (0.0, 0.0);
    }
    let (fw, fh) = (
        f64::from(rect.logical_size.0),
        f64::from(rect.logical_size.1),
    );
    let x = (point.0 - f64::from(rect.x)) * fw / f64::from(rect.width);
    let y = (point.1 - f64::from(rect.y)) * fh / f64::from(rect.height);
    // Верхняя граница чуть меньше размера: последний пиксель кадра — fw - 1 + дробная часть.
    (
        x.clamp(0.0, fw - f64::EPSILON * fw),
        y.clamp(0.0, fh - f64::EPSILON * fh),
    )
}

/// Событие ввода для GPU-сцены, которая рисует кадр `frame` внутри поверхности `surface`: сцена видит КАДР, а не экран. Курсор переводится [`surface_to_frame`], размер заменяется размером кадра, масштаб ОС — единицей (пиксель кадра не равен физическому пикселю экрана, и интерфейс считает множитель по кадру). Остальные события идут как есть.
#[must_use]
pub fn retarget_event(event: UiEvent, surface: (u32, u32), frame: (u32, u32)) -> UiEvent {
    match event {
        UiEvent::CursorPosition { physical } => UiEvent::CursorPosition {
            physical: surface_to_frame(fit_rect(surface, frame), physical),
        },
        UiEvent::Resized { .. } => UiEvent::Resized {
            physical_size: frame,
        },
        UiEvent::ScaleFactorChanged { .. } => UiEvent::ScaleFactorChanged {
            scale_factor: 1.0,
            physical_size: frame,
        },
        other => other,
    }
}

/// Как порт выводит картинку на экран — для строки журнала при старте.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoKind {
    Windowed,
    Borderless,
    /// Режим монитора сменён: кадр равен режиму.
    Exclusive,
}

/// Одна строка журнала: режим, размер экрана, размер кадра.
#[must_use]
pub fn video_log_line(kind: VideoKind, surface: (u32, u32), frame: (u32, u32)) -> String {
    let mode = match kind {
        VideoKind::Windowed => "окно",
        VideoKind::Borderless => "полный экран без рамки",
        VideoKind::Exclusive => "полный экран эксклюзивный",
    };
    let place = if kind == VideoKind::Windowed {
        "окно"
    } else {
        "экран"
    };
    format!(
        "kdrport video: {mode}, {place} {}x{}, кадр {}x{}",
        surface.0, surface.1, frame.0, frame.1
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_requested_size_is_kept_when_it_fits() {
        assert_eq!(
            choose_frame_size((1600, 1200), (3456, 2234), 16384),
            (1600, 1200)
        );
    }

    #[test]
    fn a_size_larger_than_the_screen_is_squeezed_to_it() {
        assert_eq!(
            choose_frame_size((7680, 4320), (3456, 2234), 16384),
            (3456, 2234)
        );
        assert_eq!(
            choose_frame_size((1600, 4000), (1920, 1080), 16384),
            (1600, 1080)
        );
    }

    #[test]
    fn a_size_below_the_floor_is_raised_to_it() {
        assert_eq!(
            choose_frame_size((320, 200), (1920, 1080), 16384),
            MIN_FRAME
        );
    }

    #[test]
    fn a_surface_smaller_than_the_floor_wins_over_it() {
        assert_eq!(choose_frame_size((320, 200), (500, 400), 16384), (500, 400));
    }

    #[test]
    fn the_texture_limit_caps_the_frame() {
        assert_eq!(
            choose_frame_size((9000, 9000), (20000, 20000), 8192),
            (8192, 8192)
        );
    }

    #[test]
    fn an_equal_size_needs_no_offscreen_target() {
        assert!(!needs_offscreen((1920, 1080), (1920, 1080)));
        assert!(needs_offscreen((1600, 1200), (1920, 1080)));
    }

    #[test]
    fn a_four_by_three_frame_on_a_wide_screen_gets_side_bars() {
        let rect = fit_rect((1920, 1080), (1600, 1200));
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (240, 0, 1440, 1080)
        );
        assert_eq!(rect.logical_size, (1600, 1200));
    }

    #[test]
    fn a_wide_frame_on_a_tall_screen_gets_top_and_bottom_bars() {
        let rect = fit_rect((1000, 1000), (1600, 900));
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (0, 218, 1000, 563)
        );
    }

    #[test]
    fn the_same_aspect_fills_the_surface() {
        let rect = fit_rect((3840, 2160), (1920, 1080));
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (0, 0, 3840, 2160)
        );
    }

    #[test]
    fn a_degenerate_size_gives_an_empty_rect() {
        assert_eq!(fit_rect((0, 100), (640, 480)).width, 0);
        assert_eq!(fit_rect((100, 100), (0, 480)).width, 0);
    }

    #[test]
    fn the_corners_of_the_picture_map_to_the_corners_of_the_frame() {
        let rect = fit_rect((1920, 1080), (1600, 1200));
        assert_eq!(surface_to_frame(rect, (240.0, 0.0)), (0.0, 0.0));
        let (x, y) = surface_to_frame(rect, (1680.0, 1080.0));
        assert!((1599.99..1600.0).contains(&x) && (1199.99..1200.0).contains(&y));
    }

    #[test]
    fn the_centre_maps_to_the_centre() {
        let rect = fit_rect((1920, 1080), (1600, 1200));
        assert_eq!(surface_to_frame(rect, (960.0, 540.0)), (800.0, 600.0));
    }

    #[test]
    fn a_point_in_a_black_bar_is_pinned_to_the_nearest_frame_edge() {
        let rect = fit_rect((1920, 1080), (1600, 1200));
        let (x, y) = surface_to_frame(rect, (10.0, 540.0));
        assert_eq!((x, y), (0.0, 600.0));
        let (x, _) = surface_to_frame(rect, (1900.0, 540.0));
        assert!(x < 1600.0 && x > 1599.0);
        let (_, y) = surface_to_frame(rect, (960.0, -5.0));
        assert_eq!(y, 0.0);
    }

    #[test]
    fn a_non_finite_point_goes_to_the_origin() {
        let rect = fit_rect((1920, 1080), (1600, 1200));
        assert_eq!(surface_to_frame(rect, (f64::NAN, 3.0)), (0.0, 0.0));
    }

    #[test]
    fn the_scene_sees_the_frame_cursor_size_and_unit_scale() {
        let surface = (1920, 1080);
        let frame = (1600, 1200);
        assert_eq!(
            retarget_event(
                UiEvent::CursorPosition {
                    physical: (960.0, 540.0)
                },
                surface,
                frame
            ),
            UiEvent::CursorPosition {
                physical: (800.0, 600.0)
            }
        );
        assert_eq!(
            retarget_event(
                UiEvent::Resized {
                    physical_size: surface
                },
                surface,
                frame
            ),
            UiEvent::Resized {
                physical_size: frame
            }
        );
        assert_eq!(
            retarget_event(
                UiEvent::ScaleFactorChanged {
                    scale_factor: 2.0,
                    physical_size: surface
                },
                surface,
                frame
            ),
            UiEvent::ScaleFactorChanged {
                scale_factor: 1.0,
                physical_size: frame
            }
        );
        assert_eq!(
            retarget_event(UiEvent::Focused(true), surface, frame),
            UiEvent::Focused(true)
        );
    }

    #[test]
    fn the_log_line_names_the_mode_the_screen_and_the_frame() {
        assert_eq!(
            video_log_line(VideoKind::Borderless, (3456, 2234), (1600, 1200)),
            "kdrport video: полный экран без рамки, экран 3456x2234, кадр 1600x1200"
        );
        assert_eq!(
            video_log_line(VideoKind::Windowed, (1600, 1200), (1600, 1200)),
            "kdrport video: окно, окно 1600x1200, кадр 1600x1200"
        );
    }
}
