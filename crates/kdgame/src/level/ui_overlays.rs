//! Рисование экранов `logic`, которым нужен `UiBuilder` (слой `level`): штора скрытого движения, чёрные планки сцены скрипта.
//!
//! Сами экраны (состояние, раскладка, адреса оригинала) живут в `logic::hidden_movement_screen` и `logic::script_scene`; логика не знает рендерера, поэтому методы `draw`/`assets` — расширяющие трейты здесь, а имена прежние.
use super::ui::{intersect, screen_assets, Rect, ScreenAssets, UiBuilder};
use crate::logic::hidden_movement_screen::{FormMgr, HiddenMovementScreen};
use crate::logic::screens::Screens;
use crate::logic::script_scene::{
    ScriptSceneMode, ScriptSceneScreen, CURTAIN_BOTTOM, CURTAIN_COLOR, CURTAIN_TOP,
};

/// Картинки и отрисовка шторы скрытого движения ([`HiddenMovementScreen`]).
pub trait HiddenMovementDraw {
    /// Все картинки экрана для загрузчика: тринадцать колонок фона и полоса.
    fn assets(&self) -> ScreenAssets;

    /// Рисует штору: фон и полоса; `bar_only` — режим `hm 0`.
    fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect, bar_only: bool);
}

impl HiddenMovementDraw for HiddenMovementScreen {
    /// Все картинки экрана для загрузчика: тринадцать колонок фона и полоса.
    fn assets(&self) -> ScreenAssets {
        let mut assets = screen_assets(self.sheet());
        if let Some(image) = self.bar_image() {
            assets.pictures.insert(image.to_owned());
        }
        assets
    }

    /// ≙ слот 15 (`sub_474CC0`, `0x474CC0`) без `Clear`, который вызов УСТРОЙСТВА и принадлежит рендереру ([`crate::level::gpu::GpuLevel::set_curtain`]).
    /// `bar_only` — `byte_70D3CA`, переключатель консольной команды `hm`: при нём фон и `Clear` пропускаются, поверх живого мира рисуется только полоса. Полоса рисуется на ОБЕИХ дорожках: оригинал проваливается в `.only_bar`.
    fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect, bar_only: bool) {
        if !self.is_visible() {
            return;
        }
        if !bar_only {
            builder.screen(self.sheet(), clip);
        }
        let Some(image) = self.bar_image() else {
            return;
        };
        let (offset_x, offset_y) = self.background_origin();
        let (cl, ct, cr, cb) = self.bar_clip();
        let wrapper = intersect(
            clip,
            [cl + offset_x, ct + offset_y, cr + offset_x, cb + offset_y],
        );
        let (bar_x, bar_y, _, _) = self.bar_bounds();
        builder.picture(image, bar_x + offset_x, bar_y + offset_y, wrapper);
    }
}

/// Отрисовка занавеса менеджера форм ([`FormMgr`]).
pub trait FormMgrDraw {
    /// Рисует занавес, когда он поднят.
    fn draw(&self, screens: Screens, builder: &mut UiBuilder<'_>, clip: Rect);
}

impl FormMgrDraw for FormMgr {
    /// ≙ слот 15 (`sub_474CC0`), когда её `Clear` поднят в рендерер.
    fn draw(&self, screens: Screens, builder: &mut UiBuilder<'_>, clip: Rect) {
        if !self.curtain_up(screens) {
            return;
        }
        if let Some(screen) = self.screen() {
            screen.draw(builder, clip, self.bar_only());
        }
    }
}

/// Отрисовка чёрных планок сцены скрипта ([`ScriptSceneScreen`], [`ScriptSceneMode`]).
pub trait ScriptSceneDraw {
    /// Две чёрные планки (если экран виден / сцена идёт).
    fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect);
}

impl ScriptSceneDraw for ScriptSceneScreen {
    /// ≙ `Dialog::render` (слот 15, `sub_4BB4A0`) над двумя детьми: каждая `Curtain` — обычный
    /// `Widget`, поверхность которого `sub_474BF0` залил нулём, так что в кадр попадают два
    /// непрозрачных чёрных прямоугольника и больше ничего.
    fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        if !self.is_visible() {
            return;
        }
        for name in [CURTAIN_TOP, CURTAIN_BOTTOM] {
            let Some((left, top, right, bottom)) = self.curtain(name) else {
                continue;
            };
            builder.fill(CURTAIN_COLOR, [left, top, right, bottom], clip);
        }
    }
}

impl ScriptSceneDraw for ScriptSceneMode {
    /// Две чёрные планки, если сцена идёт.
    fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        if let Some(screen) = self.screen() {
            screen.draw(builder, clip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::assets::DecodedTexture;
    use crate::level::ui::{UiResources, PLAIN};
    use crate::logic::hidden_movement_screen::BACKGROUND;
    use crate::logic::interface::Screen;

    /// Поставляемый лист шторы в миниатюре: те же две строки, регионы, `link` и фон из шести картинок.
    const SHEET: &str = "name\ttype\tregion\tlink\tstatic_states\tstatic_image0\tstatic_image1\t\
static_image2\tstatic_image3\tstatic_image4\tstatic_image5\r\n\
\t\t0,0,640,480\t\t\t\t\t\t\t\t\r\n\
background\tstatic\t0,0,640,480\tcenter\t6\tc0.tga\tc1.tga\tc2.tga\te0.tga\te1.tga\te2.tga\r\n\
progress\tstatic\t172,437,625,452\t\t1\tbar.tga\t\t\t\t\t\r\n";

    fn curtain() -> HiddenMovementScreen {
        HiddenMovementScreen::new(
            Screen::parse("HiddenMovementScreen.txt", SHEET.as_bytes()).expect("parse"),
        )
    }

    #[test]
    fn the_bar_travels_with_the_centred_backdrop() {
        let mut screen = curtain();
        screen.layout(1280, 720);
        // `link=center`: (1280 - 640) / 2, (720 - 480) / 2.
        assert_eq!(
            screen
                .sheet()
                .widget(BACKGROUND)
                .expect("bg")
                .region
                .bounds(),
            (320, 120, 960, 600)
        );
        let resources = UiResources::new();
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        // Ничего не загружено и не нарисовано, но обе картинки были ЗАПРОШЕНЫ в местах, куда их ставит вложение.
        assert_eq!(builder.missing(), ["bar.tga", "c0.tga"]);
    }

    #[test]
    fn the_curtain_draws_the_backdrop_then_the_bar_clipped_to_the_fraction() {
        let mut screen = curtain();
        screen.layout(1280, 720);
        screen.set_progress(0.5);
        let mut resources = UiResources::new();
        resources.insert_picture("c0.tga", picture(640, 480));
        resources.insert_picture("bar.tga", picture(453, 15));
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        let frame = builder.finish();
        assert_eq!(frame.counts(), (2, 0));
        // Фон по центру.
        assert_eq!(frame.quads[0].dst, [320, 120, 960, 600]);
        assert_eq!(frame.quads[0].color, PLAIN);
        // Полоса: на 320+172, 120+437, ОБРЕЗАНА до trunc(453 * 0.5) = 226 пикселей ширины...
        assert_eq!(frame.quads[1].dst, [492, 557, 492 + 226, 572]);
        // ...и источник двигается вместе с обрезкой: картинка не сжата в обрубок.
        assert_eq!(frame.quads[1].src, [0, 0, 226, 15]);

        // Пустая полоса не рисует квада вовсе: обёртка — пустой прямоугольник.
        screen.set_progress(0.0);
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        assert_eq!(builder.finish().counts(), (1, 0));
    }

    #[test]
    fn an_invisible_curtain_draws_nothing_and_bar_only_skips_the_backdrop() {
        let mut screen = curtain();
        screen.layout(1280, 720);
        screen.set_progress(1.0);
        let mut resources = UiResources::new();
        resources.insert_picture("c0.tga", picture(640, 480));
        resources.insert_picture("bar.tga", picture(453, 15));

        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], true);
        assert_eq!(
            builder.finish().counts(),
            (1, 0),
            "`hm 0` leaves the world visible and draws the bar alone"
        );

        screen.set_visible(false);
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        assert!(
            builder.finish().is_empty(),
            "slot 15 returns before anything is drawn when the +20 byte is clear"
        );
    }

    fn picture(width: u32, height: u32) -> DecodedTexture {
        DecodedTexture::new(width, height, vec![0x80; (width * height * 4) as usize])
            .expect("texture")
    }

    #[test]
    fn the_curtains_draw_two_opaque_black_bars_and_nothing_else() {
        let screen = ScriptSceneScreen::new(800, 600);
        let resources = UiResources::new();
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 800, 600]);
        let frame = builder.finish();
        assert_eq!(frame.counts(), (2, 0));
        assert_eq!(frame.quads[0].dst, [0, 0, 800, 90]);
        assert_eq!(frame.quads[1].dst, [0, 510, 800, 600]);
        for quad in &frame.quads {
            assert_eq!(quad.color, CURTAIN_COLOR);
        }
        // Одна общая текстура: у заливки картинки нет.
        assert_eq!(frame.textures.len(), 1);

        // ...а невидимый экран не рисует ничего, как слот 15 возвращается по байту `+20`.
        let mut screen = screen;
        screen.set_visible(false);
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 800, 600]);
        assert!(builder.finish().is_empty());
    }
}
