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
pub mod ui_composite;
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
pub const HD_SCALE: u32 = 4;

/// [`load_picture`] с HD-слоем: если опция [`crate::core::config::HD_ART_KEY`] включена и в `kdrport_hd/` ([`crate::data::vfs::Assets::hd_picture`]) есть файл с тем же именем, отдаёт его холстом с множителем [`HD_SCALE`] (логический размер = размер оригинала). Нет файла, опция выключена или размер не ровно в [`HD_SCALE`] раз больше оригинала (в журнал — предупреждение) — молча или с предупреждением отдаётся оригинал. Альфа HD-файла настоящая: голубой ключ к нему не применяется.
/// Отдельная функция, а не поведение [`load_picture`]: экраны, которые ещё не умеют холст с множителем (меню), продолжают получать оригинал.
pub(crate) fn load_picture_hd(
    assets: &crate::data::vfs::Assets,
    logical: &str,
) -> Option<skin_ui::raster::Canvas> {
    load_picture_hd_with(assets, logical, hd_art_enabled())
}

/// Включена ли опция HD-картинок ([`crate::core::config::HD_ART_KEY`]).
pub(crate) fn hd_art_enabled() -> bool {
    if let Some(forced) = HD_ART_FORCED.with(std::cell::Cell::get) {
        return forced;
    }
    crate::core::config::registry_flag(crate::core::config::HD_ART_KEY)
}

thread_local! {
    static HD_ART_FORCED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Только для тестов: на время жизни стража опция HD-картинок в ЭТОМ потоке принудительно `enabled` (тесты по настоящим данным не должны зависеть от того, лежит ли у машины `kdrport_hd/`).
#[doc(hidden)]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn force_hd_art(enabled: bool) -> impl Drop {
    struct Restore(Option<bool>);
    impl Drop for Restore {
        fn drop(&mut self) {
            HD_ART_FORCED.with(|cell| cell.set(self.0));
        }
    }
    Restore(HD_ART_FORCED.with(|cell| cell.replace(Some(enabled))))
}

/// [`load_picture_hd`] с явным значением опции: чтение реестра — отдельный шаг, чтобы проверка не зависела от настроек машины.
pub(crate) fn load_picture_hd_with(
    assets: &crate::data::vfs::Assets,
    logical: &str,
    enabled: bool,
) -> Option<skin_ui::raster::Canvas> {
    if enabled {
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
    let crc = crc32fast::hash(&original);
    if assets.hd_source_crc(logical) != Some(crc) {
        eprintln!(
            "kdrport hd: {} сделан не из того оригинала, который открывает игра (нет в описи {} или другая сумма); берётся оригинал",
            path.display(),
            crate::data::vfs::HD_MANIFEST_NAME
        );
        return None;
    }
    let expected = skin_ui::tga::header_size(&original)?;
    let mut canvas = match std::fs::read(&path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| skin_ui::tga::decode(&bytes).map_err(|error| error.to_string()))
    {
        Ok(canvas) => canvas,
        Err(error) => {
            eprintln!(
                "kdrport hd: {} не читается ({error}); берётся оригинал",
                path.display()
            );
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

#[cfg(test)]
mod hd_picture_tests {
    use super::*;
    use crate::data::vfs::Assets;

    /// Несжатый 32-битный TGA (верхний левый угол, настоящая альфа), весь одним цветом.
    fn tga(width: u16, height: u16, argb: u32) -> Vec<u8> {
        let mut bytes = vec![0u8; 18];
        bytes[2] = 2;
        bytes[12..14].copy_from_slice(&width.to_le_bytes());
        bytes[14..16].copy_from_slice(&height.to_le_bytes());
        bytes[16] = 32;
        bytes[17] = 0x28;
        for _ in 0..u32::from(width) * u32::from(height) {
            bytes.extend_from_slice(&argb.to_le_bytes());
        }
        bytes
    }

    struct Root(std::path::PathBuf);
    impl Root {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!("kdr-hd-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(path.join("Data")).unwrap();
            std::fs::create_dir_all(path.join("Maps")).unwrap();
            std::fs::write(path.join("Maps/h_house.mllev"), b"L").unwrap();
            Self(path)
        }
        fn file(&self, rel: &str, bytes: &[u8]) {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const NAME: &str = "Pictures/Interface/Loading/loading_03.tga";
    const HD_NAME: &str = "kdrport_hd/kdr/pictures/interface/loading/loading_03.tga";
    const MANIFEST: &str = "kdrport_hd/kdr/hd_manifest.txt";

    /// Опись HD-слоя: HD-файл `NAME` сделан из оригинала `original`.
    fn note(root: &Root, original: &[u8]) {
        let line = format!("{:08x}\t{NAME}\n", crc32fast::hash(original));
        root.file(MANIFEST, line.as_bytes());
    }

    /// HD-файл ровно в 4 раза больше оригинала приходит холстом с множителем 4 и настоящей альфой (голубой ключ к нему не применяется); оригинал остаётся как был.
    #[test]
    fn an_exact_four_times_file_comes_back_as_an_hd_canvas() {
        let root = Root::new("ok");
        root.file(NAME, &tga(8, 6, 0xFF11_2233));
        note(&root, &tga(8, 6, 0xFF11_2233));
        // Голубой пиксель в HD-файле остаётся голубым и непрозрачным; полупрозрачный пиксель сохраняет альфу.
        let mut hd = tga(32, 24, 0x80AA_BBCC);
        hd[18..22].copy_from_slice(&0xFF00_FFFFu32.to_le_bytes());
        root.file(HD_NAME, &hd);
        let assets = Assets::with_mod(root.0.clone(), "");
        let canvas = load_picture_hd_with(&assets, NAME, true).expect("картинка");
        assert_eq!((canvas.w, canvas.h, canvas.scale), (32, 24, 4));
        assert_eq!((canvas.logical_w(), canvas.logical_h()), (8, 6));
        assert_eq!(canvas.px[0], 0xFF00_FFFF, "ключа в HD нет");
        assert_eq!(canvas.px[1], 0x80AA_BBCC, "альфа настоящая");
        let original = load_picture(&assets, NAME).expect("оригинал");
        assert_eq!((original.w, original.h, original.scale), (8, 6, 1));
    }

    /// Опция выключена, файла нет или размер не ровно 4× — молча (с предупреждением в журнале) оригинал.
    #[test]
    fn a_missing_wrong_sized_or_disabled_hd_file_falls_back_to_the_original() {
        let root = Root::new("fallback");
        root.file(NAME, &tga(8, 6, 0xFF11_2233));
        note(&root, &tga(8, 6, 0xFF11_2233));
        let assets = Assets::with_mod(root.0.clone(), "");
        assert_eq!(load_picture_hd_with(&assets, NAME, true).unwrap().scale, 1);
        root.file(HD_NAME, &tga(16, 12, 0xFF44_5566));
        let assets = Assets::with_mod(root.0.clone(), "");
        let canvas = load_picture_hd_with(&assets, NAME, true).unwrap();
        assert_eq!((canvas.w, canvas.scale), (8, 1), "2x вместо 4x: оригинал");
        root.file(HD_NAME, &tga(32, 24, 0xFF44_5566));
        let assets = Assets::with_mod(root.0.clone(), "");
        let canvas = load_picture_hd_with(&assets, NAME, false).unwrap();
        assert_eq!((canvas.w, canvas.scale), (8, 1), "опция выключена");
        assert_eq!(load_picture_hd_with(&assets, NAME, true).unwrap().scale, 4);
    }

    /// Размер ровно 4×, но HD-файл сделан из ДРУГОГО оригинала (нет в описи или другая сумма) — оригинал: рамка меню ремастера (`kdr_scripts`) того же размера, что рамка ВЗ, и проверка размера её не отличала.
    #[test]
    fn an_hd_file_made_from_another_original_is_ignored() {
        let root = Root::new("crc");
        root.file(NAME, &tga(8, 6, 0xFF11_2233));
        root.file(HD_NAME, &tga(32, 24, 0xFF44_5566));
        let assets = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            load_picture_hd_with(&assets, NAME, true).unwrap().scale,
            1,
            "нет описи"
        );
        note(&root, &tga(8, 6, 0xFF99_9999));
        let assets = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            load_picture_hd_with(&assets, NAME, true).unwrap().scale,
            1,
            "чужая сумма"
        );
        note(&root, &tga(8, 6, 0xFF11_2233));
        let assets = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            load_picture_hd_with(&assets, NAME, true).unwrap().scale,
            4,
            "сумма совпала"
        );
    }
}
