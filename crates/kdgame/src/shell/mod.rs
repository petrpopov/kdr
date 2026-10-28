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

/// Во сколько раз HD-картинка больше оригинала (решение владельца: AI-увеличение в 4 раза).
pub(crate) const HD_SCALE: u32 = 4;

/// [`load_picture`] с HD-слоем: если опция [`crate::core::config::HD_ART_KEY`] включена и в `kdrport_hd/` ([`crate::data::vfs::Assets::hd_picture`]) есть файл с тем же именем, отдаёт его холстом с множителем [`HD_SCALE`] (логический размер = размер оригинала). Нет файла, опция выключена или размер не ровно в [`HD_SCALE`] раз больше оригинала (в журнал — предупреждение) — молча или с предупреждением отдаётся оригинал. Альфа HD-файла настоящая: голубой ключ к нему не применяется.
/// Отдельная функция, а не поведение [`load_picture`]: экраны, которые ещё не умеют холст с множителем (меню), продолжают получать оригинал.
pub(crate) fn load_picture_hd(
    assets: &crate::data::vfs::Assets,
    logical: &str,
) -> Option<skin_ui::raster::Canvas> {
    if crate::core::config::registry_flag(crate::core::config::HD_ART_KEY) {
        if let Some(hd) = load_hd_checked(assets, logical) {
            return Some(hd);
        }
    }
    load_picture(assets, logical)
}

fn load_hd_checked(
    assets: &crate::data::vfs::Assets,
    logical: &str,
) -> Option<skin_ui::raster::Canvas> {
    let path = assets.hd_picture(logical)?;
    let original = std::fs::read(assets.asset(logical)).ok()?;
    let expected = skin_ui::tga::header_size(&original)?;
    let mut canvas = match std::fs::read(&path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| skin_ui::tga::decode(&bytes).map_err(|error| error.to_string()))
    {
        Ok(canvas) => canvas,
        Err(error) => {
            eprintln!("kdrport hd: {} не читается ({error}); берётся оригинал", path.display());
            return None;
        }
    };
    if (canvas.w, canvas.h) != (expected.0 * HD_SCALE, expected.1 * HD_SCALE) {
        eprintln!(
            "kdrport hd: {} {}x{}, ожидалось {}x{} (оригинал {}x{} в {HD_SCALE} раза больше); берётся оригинал",
            path.display(),
            canvas.w,
            canvas.h,
            expected.0 * HD_SCALE,
            expected.1 * HD_SCALE,
            expected.0,
            expected.1,
        );
        return None;
    }
    canvas.scale = HD_SCALE;
    Some(canvas)
}

/// Лист `Scripts/interface/<name>.txt`. Таблицы в CP1251; чтение их как UTF-8 падает целиком на
/// каждом экране с кириллицей.
pub(crate) fn load_screen(assets: &crate::data::vfs::Assets, name: &str) -> Option<menu::Screen> {
    let bytes = std::fs::read(assets.screen_file(name)).ok()?;
    menu::Screen::parse_bytes(&format!("{name}.txt"), &bytes).ok()
}
