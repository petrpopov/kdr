//! Масштаб интерфейса УРОВНЯ (HUD, панели, окна внутри игровой сцены): ключ порта
//! [`crate::core::config::UI_SCALE_KEY`] ({ОТСТ} решение владельца; у оригинала масштаба нет — экран
//! 800×600/640×480 в ДirectDraw).
//!
//! Значение ключа (номер пункта в `Options`):
//!
//! | значение | режим |
//! |---|---|
//! | `0` | [`UiScaleMode::Auto`] — по размеру окна и масштабу ОС |
//! | `1`..`4` | [`UiScaleMode::Fixed`] — ровно ×1..×4 |
//! | `5` | [`UiScaleMode::Os`] — только масштаб ОС (прежнее поведение до ключа) |
//!
//! # Формула `Auto`
//!
//! `max(масштаб ОС, ⌊min(ширина / 1920, высота / 1080)⌋)`, не меньше 1; окно — ФИЗИЧЕСКИЕ пиксели
//! поверхности. Опорный размер 1920×1080: HUD 640×480 в нём × 1 — ровно тот вид, которым владелец
//! доволен на 2K (2560×1440 → ⌊1.33⌋ = ×1); на 4K (3840×2160) без масштаба ОС выходит ×2 (интерфейс не
//! остаётся крошечным); ретина с масштабом ОС 2 даёт ×2 через первый член (физические 2560×1600 по
//! размеру дали бы ×1). Целое число, как и у ОС-варианта: пиксель-арт не плывёт.
//! Обоснование «целое по размеру окна, не по ОС» — отдельное от DPI: 4K-монитор без масштаба ОС.

/// Режим масштаба интерфейса уровня.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiScaleMode {
    /// По размеру окна и масштабу ОС (формула в шапке модуля).
    Auto,
    /// Ровно этот множитель (`1..=4`).
    Fixed(u32),
    /// Только масштаб ОС, как до появления ключа.
    Os,
}

impl UiScaleMode {
    /// Из значения ключа; всё неизвестное — [`UiScaleMode::Auto`] (рукотворный файл не ломает интерфейс).
    #[must_use]
    pub fn from_setting(value: i64) -> Self {
        match value {
            1..=4 => UiScaleMode::Fixed(value as u32),
            5 => UiScaleMode::Os,
            _ => UiScaleMode::Auto,
        }
    }
}

/// Опорное окно «×1 как задумано» ([`UiScaleMode::Auto`]).
const REFERENCE_SIZE: (u32, u32) = (1920, 1080);

/// Итоговый ЦЕЛЫЙ множитель интерфейса уровня для режима, масштаба ОС `os_factor` и физического размера
/// поверхности `(width, height)`.
#[must_use]
pub fn effective_ui_scale(mode: UiScaleMode, os_factor: f32, size: (u32, u32)) -> u32 {
    let os_whole = if os_factor.is_finite() {
        (os_factor.round() as u32).max(1)
    } else {
        1
    };
    match mode {
        UiScaleMode::Os => os_whole,
        UiScaleMode::Fixed(k) => k.max(1),
        UiScaleMode::Auto => {
            let by_width = size.0 / REFERENCE_SIZE.0;
            let by_height = size.1 / REFERENCE_SIZE.1;
            os_whole.max(by_width.min(by_height)).max(1)
        }
    }
}

/// Шаг дробного множителя: 1/16 представим в `f32` точно, поэтому размер логического холста (физика ÷ множитель) не зависит от ошибки округления.
const FRACTIONAL_STEP: f32 = 16.0;

/// Множитель интерфейса уровня с учётом HD-картинок. Без HD (`hd == false`) и в режимах `Fixed`/`Os` — ровно прежний целый [`effective_ui_scale`]. С HD в режиме [`UiScaleMode::Auto`] множитель не округляется до целого: `max(масштаб ОС, min(ширина / 1920, высота / 1080))`, вниз до кратного 1/16, не меньше 1. Интерфейс тогда занимает в окне одну и ту же долю при любом разрешении (в 2560×1440 это ×1.3125, а не ×1), как меню, которое вписывается в окно нецелым множителем; HD-арт при этом остаётся чётким (трилинейная выборка, [`crate::level::ui_pass`]).
#[must_use]
pub fn effective_ui_scale_f32(
    mode: UiScaleMode,
    os_factor: f32,
    size: (u32, u32),
    hd: bool,
) -> f32 {
    let whole = effective_ui_scale(mode, os_factor, size) as f32;
    if !hd || mode != UiScaleMode::Auto {
        return whole;
    }
    let by_size =
        (size.0 as f32 / REFERENCE_SIZE.0 as f32).min(size.1 as f32 / REFERENCE_SIZE.1 as f32);
    let stepped = (by_size * FRACTIONAL_STEP).floor() / FRACTIONAL_STEP;
    whole.max(stepped).max(1.0)
}

/// Режим из реестра процесса.
#[must_use]
pub fn configured_mode() -> UiScaleMode {
    let value = crate::core::config::registry_int(crate::core::config::UI_SCALE_KEY);
    UiScaleMode::from_setting(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_never_goes_below_the_os_scale() {
        assert_eq!(effective_ui_scale(UiScaleMode::Auto, 3.0, (1280, 720)), 3);
        assert_eq!(
            effective_ui_scale(UiScaleMode::Auto, f32::NAN, (1280, 720)),
            1
        );
    }

    #[test]
    fn fixed_and_os_modes_ignore_the_window_size() {
        assert_eq!(
            effective_ui_scale(UiScaleMode::Fixed(3), 1.0, (800, 600)),
            3
        );
        assert_eq!(effective_ui_scale(UiScaleMode::Os, 2.0, (7680, 4320)), 2);
        assert_eq!(effective_ui_scale(UiScaleMode::Os, 1.4, (3840, 2160)), 1);
    }

    #[test]
    fn the_setting_values_map_to_modes_and_unknown_ones_to_auto() {
        assert_eq!(UiScaleMode::from_setting(0), UiScaleMode::Auto);
        assert_eq!(UiScaleMode::from_setting(1), UiScaleMode::Fixed(1));
        assert_eq!(UiScaleMode::from_setting(4), UiScaleMode::Fixed(4));
        assert_eq!(UiScaleMode::from_setting(5), UiScaleMode::Os);
        assert_eq!(UiScaleMode::from_setting(-3), UiScaleMode::Auto);
        assert_eq!(UiScaleMode::from_setting(99), UiScaleMode::Auto);
    }

    /// Без HD и в явных режимах — ровно прежнее целое; с HD в «авто» — дробное по размеру окна, кратное 1/16, не меньше 1 и не меньше масштаба ОС.
    #[test]
    fn the_hd_auto_scale_is_fractional_and_everything_else_stays_whole() {
        for (mode, os, size) in [
            (UiScaleMode::Auto, 1.0, (2560, 1440)),
            (UiScaleMode::Auto, 2.0, (2560, 1600)),
            (UiScaleMode::Fixed(3), 1.0, (2560, 1440)),
            (UiScaleMode::Os, 1.5, (2560, 1440)),
        ] {
            assert_eq!(
                effective_ui_scale_f32(mode, os, size, false),
                effective_ui_scale(mode, os, size) as f32,
                "без HD {mode:?} {size:?}"
            );
        }
        for (mode, os, size) in [
            (UiScaleMode::Fixed(3), 1.0, (2560, 1440)),
            (UiScaleMode::Os, 2.0, (2560, 1440)),
        ] {
            assert_eq!(
                effective_ui_scale_f32(mode, os, size, true),
                effective_ui_scale(mode, os, size) as f32,
                "явный режим остаётся целым и с HD: {mode:?}"
            );
        }
        let auto = |os, size| effective_ui_scale_f32(UiScaleMode::Auto, os, size, true);
        assert_eq!(auto(1.0, (2560, 1440)), 1.3125);
        assert_eq!(auto(1.0, (1920, 1080)), 1.0);
        assert_eq!(
            auto(1.0, (1280, 720)),
            1.0,
            "меньше опорного окна — не мельче ×1"
        );
        assert_eq!(auto(1.0, (3840, 2160)), 2.0);
        assert_eq!(auto(2.0, (2560, 1600)), 2.0, "масштаб ОС не опускается");
        assert_eq!(auto(f32::NAN, (0, 0)), 1.0);
        // Шаг 1/16 представим в f32 точно: логический холст не зависит от ошибки округления.
        let scale = auto(1.0, (3440, 1440));
        assert_eq!(scale * 16.0, (scale * 16.0).floor());
    }

    /// Автомасштаб: ×1 до 2K (как у владельца на 2560×1440), ×2 на 4K, ×4 на 8K; ультраширокие и
    /// узкие окна меряются по меньшей стороне, масштаб ОС поднимает, но не опускает.
    #[test]
    fn the_auto_scale_follows_the_smaller_side_and_the_os_scale() {
        for (size, os, expected) in [
            ((0, 0), 1.0, 1),
            ((800, 600), 1.0, 1),
            ((1280, 720), 1.0, 1),
            ((1366, 768), 1.0, 1),
            ((1600, 1200), 1.0, 1),
            ((1920, 1080), 1.0, 1),
            ((2560, 1080), 1.0, 1),
            ((2560, 1440), 1.0, 1),
            ((3440, 1440), 1.0, 1),
            ((5120, 1440), 1.0, 1),
            ((3840, 2160), 1.0, 2),
            ((7680, 4320), 1.0, 4),
            ((2560, 1440), 2.0, 2),
            ((2560, 1600), 2.0, 2),
            ((3840, 2160), 2.0, 2),
        ] {
            assert_eq!(
                effective_ui_scale(UiScaleMode::Auto, os, size),
                expected,
                "{size:?} при масштабе ОС {os}"
            );
        }
    }
}
