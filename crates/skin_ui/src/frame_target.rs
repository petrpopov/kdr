//! Разрешение 3D-мира GPU-сцены в полном экране без рамки. Игрок выбирает ширину×высоту; кадр и
//! интерфейс всегда рисуются в разрешении экрана, а мир — в цели не больше выбранного размера, и
//! сцена растягивает его на кадр сама (`GpuScene::set_world_resolution`). Растягивать весь кадр
//! вместе с интерфейсом нельзя: замер показал −20 % резкости текста и картинок. Здесь только
//! арифметика размера и строка журнала.
/// Меньше мир не делаем: 640×480 — родной размер оригинала.
pub const MIN_FRAME: (u32, u32) = (640, 480);

/// Разрешение мира для запрошенного `requested` на поверхности `surface` при пределе текстуры `max_texture`.
///
/// Каждая ось зажата отдельно: не меньше [`MIN_FRAME`] (если сама поверхность меньше — не меньше поверхности) и не больше поверхности и предела текстуры: мир крупнее экрана только тратил бы видеопамять.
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

/// Как порт выводит картинку на экран — для строки журнала при старте.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoKind {
    Windowed,
    Borderless,
    /// Режим монитора сменён: кадр равен режиму.
    Exclusive,
}

/// Одна строка журнала: режим, размер экрана, разрешение мира.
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
        "kdrport video: {mode}, {place} {}x{}, мир {}x{}",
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
}
