//! Слой ОС и вывода на экран — строится поверх skin_ui.
pub mod app;
pub mod credits_roll;
pub mod double_click;
pub mod instance;
pub mod live_settings;
pub mod loading_screen;
pub mod menu;
pub mod options_screen;
pub mod question_box;
pub mod scenes;
pub mod video_menu;

/// Ширина холста меню в знаковых пикселях раскладки: [`crate::core::consts::CANVAS_WIDTH`].
pub(crate) const SCREEN_WIDTH: i32 = crate::core::consts::CANVAS_WIDTH as i32;
/// Высота холста меню в знаковых пикселях раскладки: [`crate::core::consts::CANVAS_HEIGHT`].
pub(crate) const SCREEN_HEIGHT: i32 = crate::core::consts::CANVAS_HEIGHT as i32;

/// Картинка интерфейса — 2D-картинка движка, грузится С КЛЮЧОМ ПРОЗРАЧНОСТИ
/// ([`skin_ui::tga::decode_picture`], ключ [`skin_ui::tga::SOURCE_COLOR_KEY`]). {ДИЗ} ключ —
/// `RGB(0,255,255)`, и оригинал ставит его на ПОВЕРХНОСТЬ (`0x4BCA70`: `GetPixelFormat` →
/// `dwGBitMask | dwBBitMask` → `SetColorKey(DDCKEY_SRCBLT)`), так что он действует на всё, что
/// читает 2D-блит. Один загрузчик на всю оболочку: у экранов, заводивших свой без ключа, рамки и
/// кнопки приезжали обведёнными голубым (`frame.tga` несёт 1298 ключевых пикселей).
pub(crate) fn load_picture(
    assets: &crate::data::vfs::Assets,
    logical: &str,
) -> Option<skin_ui::raster::Canvas> {
    skin_ui::tga::decode_picture(&std::fs::read(assets.asset(logical)).ok()?).ok()
}

/// Лист `Scripts/interface/<name>.txt`. Таблицы в CP1251; чтение их как UTF-8 падает целиком на
/// каждом экране с кириллицей.
pub(crate) fn load_screen(assets: &crate::data::vfs::Assets, name: &str) -> Option<menu::Screen> {
    let bytes = std::fs::read(assets.screen_file(name)).ok()?;
    menu::Screen::parse_bytes(&format!("{name}.txt"), &bytes).ok()
}
