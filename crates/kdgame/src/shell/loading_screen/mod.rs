//! `LoadingScreen` — полноэкранный занавес загрузки уровня: случайный фон, полоса и строка статуса.
//! Арифметика прогресса (диапазоны фаз, формула позиции, пиксельный приёмник) — в
//! [`crate::level::load_progress`]. Разбор оригинала, спека §2.B.
//!
//! # Что это в оригинале
//!
//! 100-байтовый `Dialog` (vtable `0x6873D4`, ctor `sub_474350`) в списке экранов `MenuMgr` под
//! именем `"LoadingScreen"`; `Scripts/Interface/LoadingScreen.txt` объявляет РОВНО один виджет —
//! `background widget 0,0,800,600` с `loading_00.tga`, а полосу (`progress`), заливку (`image`) и
//! строку статуса (`title`) конструктор создаёт КОДОМ (`sub_4BA200`/`sub_486C40`,
//! `0x474599`/`0x4745F9`/`0x4746E7`) `{ДИЗ}`. Порту таблицу читать незачем (картинку по умолчанию
//! ctor перезаписывает случайной, коробка `0,0,800,600` — размер холста):
//! `tests::the_shipped_sheet_carries_nothing_but_the_background_widget`.
//!
//! # Рисуется ТРИ вещи, рамки нет
//!
//! Рамка полосы вшита в картинку фона (`loading_00.tga`: на месте полосы пустой прямоугольник);
//! нарисованная рамка удвоилась бы. Строка статуса — ТОТ ЖЕ прямоугольник, что полоса (`114 391 714
//! 408`): в конце `sub_474350` берётся `rect` виджета `"progress"` и отдаётся `title` через слот
//! `+156` `{ВЫВ по псевдокоду}`; текст — ПОВЕРХ заливки.
//!
//! # Кадр не крутится
//!
//! Каждый `setProgress`/`setText` сам делает `Clear` → отрисовку интерфейса (`sub_46B3B0`) →
//! `Present` (`sub_4931C0`), цикла сообщений нет `{ДИЗ}`: загрузчик блокирующий, экран отдаёт
//! готовый [`Canvas`] ([`LoadingScreen::set_progress`] и [`LoadingScreen::set_status`] не
//! презентуют).

use crate::core::config::SystemConfig;
use crate::data::str_res::{format1, StringTable};
use crate::data::Assets;
use crate::level::load_progress::{
    fill_width, logic_position, LoadProgressError, LoadProgressRanges, LoadStage, LogicStage,
    ProgressRect,
};
use crate::level::scene::{
    DebugOptions, GameScene, LevelSource, LoadProgressSink, LoadRequest, ProgressTick,
};
use crate::logic::levels::LevelTable;
use crate::model::font::Font;
use crate::model::text::{layout_paragraph, HAlign, Paragraph, VAlign};
use skin_ui::raster::{Canvas, ClipRect};
use skin_ui::scene::{Presenter, Scene, SceneCmd, SceneCtx, SceneNode};
use std::any::Any;
use std::rc::Rc;
use std::time::Duration;

#[cfg(test)]
mod tests;

/// Холст меню — `800×600`: `sub_4BA8C0(0, 0, 800, 600)` в конструкторе `MenuMgr` `{ДИЗ}` и коробка `0,0,800,600` в `LoadingScreen.txt` `{ДАН}`; числа полосы из `Scripts/progress.txt` — в этих же координатах.
/// Растягивать холст под окно можно только ЦЕЛЫМ множителем (нецелый рвёт однопиксельные детали арта): масштаб считает `skin_ui::window::letterbox` (`k = min(sw/lw, sh/lh)`, целочисленное деление).
pub use crate::core::consts::{CANVAS_HEIGHT, CANVAS_WIDTH};

/// Каталог, который перечисляет `sub_473FE0` (`off_6F27F0 → 0x687360`) `{ДИЗ, чтение образа}`.
pub const LOADING_DIR: &str = "pictures/interface/Loading/";

/// Подстрока, по которой файл каталога идёт в список ФОНОВ (`off_6F27F4 → 0x68737C`).
pub const BACKGROUND_MARK: &str = "loading";

/// Подстрока списка ЗАЛИВОК (`off_6F27F8 → 0x682354`); проверяется, только если файл не опознан как фон.
pub const FILL_MARK: &str = "progress";

/// Заглушка «пожалуйста, подождите» — `{ВЫВОД ПОРТА}`, см. [`stand_by_frame`].
pub const HOURGLASS: &str = "pictures/interface/hourglass.tga";

/// Размер шипнутой `hourglass.tga` `{ДАН}`: заголовок TGA — `340×430`.
pub const HOURGLASS_WIDTH: i32 = 340;

pub const HOURGLASS_HEIGHT: i32 = 430;

/// Шрифт строки статуса: `vtable+160("mila_s", 0xFFDD77)` в конструкторе `{ДИЗ 0x474733/0x474740}`.
pub const TITLE_FONT: &str = "mila_s";

/// Цвет строки статуса — второй аргумент того же вызова. UNRESOLVED-3 разбора: RGB это или BGR, не проверено. Порт берёт RGB: разбор называет цвет «тёплым жёлтым», а `0xFFDD77` как RGB им и является (как BGR был бы голубоватый `0x77DDFF`). Подтверждать скриншотом оригинала.
pub const TITLE_COLOR: u32 = 0x00FF_DD77;

/// Ключ `str_res`, который шлёт шаг 3 `sub_402990` — «Старт уровня», ТЕКСТ БЕЗ ПОЛОСЫ: в строке нет `%s`, и вызова сеттера полосы рядом нет `{ДИЗ}` — последняя надпись на этом же экране ([`LoadingScreen::level_start`]).
pub const LEVEL_START_KEY: &str = "ld_levelstart";

/// Чёрный, которым чистится кадр перед отрисовкой — `Clear(..., dwColor = 0, ...)` `{ВЫВ}`.
const CLEAR_COLOR: u32 = 0xFF00_0000;

/// ≙ случайный выбор картинки в `sub_473FE0` вместе с родным багом `rand() % (n - 1)`: последний файл списка НЕ выпадает никогда (в шипнутых данных `loading_09.tga` и `progress_04.tga` не видел ни один игрок оригинала); порт баг воспроизводит.
/// `{ВЫВ}`, не `{ДИЗ}`: `n - 1` снят с ПСЕВДОКОДА `sub_473FE0`, дизассемблер блока `0x4741C0…0x474260` не снимался (не решено). `count <= 1` даёт `0` — у оригинала на этой ветке деления нет.
#[must_use]
pub fn shipped_pick(count: usize, draw: usize) -> usize {
    if count <= 1 {
        return 0;
    }
    draw % (count - 1)
}

/// Тот же выбор с настоящим розыгрышем: `sub_473FE0` зовёт CRT `rand()` через IAT `0x681248`, порт — ОБЩИЙ `rand()` ([`crate::logic::rng::crt_rand`]); деление одно, его делает [`shipped_pick`]. `None` только на пустом списке.
#[must_use]
pub fn pick_picture(files: &[String]) -> Option<usize> {
    if files.is_empty() {
        return None;
    }
    // Ветка «один файл» жребия не тратит: деления нет, зовётся ли там `rand()`, дизассемблер не снимал (не решено).
    let draw = if files.len() <= 1 {
        0
    } else {
        crate::logic::rng::crt_rand() as usize
    };
    Some(shipped_pick(files.len(), draw))
}

/// Фоны и заливки каталога `pictures/interface/Loading/` тем же предикатом, что у `sub_473FE0`: сначала «в имени есть `loading`», ИНАЧЕ «есть `progress`». Порядок лексикографический (`Assets::list_directory`, {ВЫВОД ПОРТА}) и важен: от него зависит, какой файл последний и, из-за [`shipped_pick`], не выпадет никогда.
#[must_use]
pub fn loading_pictures(assets: &Assets) -> (Vec<String>, Vec<String>) {
    let mut backgrounds = Vec::new();
    let mut fills = Vec::new();
    for path in assets.list_directory(LOADING_DIR) {
        let name = path.rsplit('/').next().unwrap_or(&path);
        if name.contains(BACKGROUND_MARK) {
            backgrounds.push(path);
        } else if name.contains(FILL_MARK) {
            fills.push(path);
        }
    }
    (backgrounds, fills)
}

/// Заглушка `[PLEASE STAND BY]`: чёрный кадр и `hourglass.tga` по центру `((ширина - 340) / 2, (высота - 430) / 2)` = `(230, 85)` на 800×600.
///
/// ОТСТУПЛЕНИЕ: в оригинале картинку кладёт `sub_492DF0` как побочный эффект ПЕРЕСОЗДАНИЯ УСТРОЙСТВА при переходе из режима меню (жёсткие 800×600) в режим игры (`system.video.width/height`) `{ДИЗ, единственный вызывающий — `sub_48E250`}`; порт живёт в одном окне и устройство не пересоздаёт — рисует ту же картинку на том же шве ПО РЕШЕНИЮ ПОРТА.
#[must_use]
pub fn stand_by_frame(assets: &Assets) -> Canvas {
    let hourglass = crate::shell::load_picture_hd(assets, HOURGLASS);
    // Холст того же множителя, что у картинки: HD-песочные часы дают HD-кадр, координаты остаются логическими.
    let mut canvas = Canvas::with_scale(
        CANVAS_WIDTH,
        CANVAS_HEIGHT,
        hourglass.as_ref().map_or(1, |picture| picture.scale),
    );
    canvas.fill(CLEAR_COLOR);
    if let Some(hourglass) = hourglass {
        let x = (CANVAS_WIDTH as i32 - HOURGLASS_WIDTH) / 2;
        let y = (CANVAS_HEIGHT as i32 - HOURGLASS_HEIGHT) / 2;
        canvas.blit_alpha(&hourglass, x, y);
    }
    canvas
}

/// ≙ `LoadingScreen` (ctor `sub_474350`, `0x474350`): ровно то, что он рисует. Поля по виджетам оригинала: `Self::background` — картинка `background`, `Self::fill` — картинка `image` внутри `progress`, `Self::rect` — прямоугольник `progress` (и `title`), `Self::value` — доля, полученная `sub_475090` последней.
pub struct LoadingScreen {
    background: Option<Canvas>,
    #[cfg_attr(not(test), expect(dead_code, reason = "читает только тест"))]
    background_logical: String,
    fill: Option<Canvas>,
    #[cfg_attr(not(test), expect(dead_code, reason = "читает только тест"))]
    fill_logical: String,
    /// Шрифт `title`; `None` — файла нет, экран рисует полосу и молчит (как `FontMgr::Get`, на промахе отвечающий `None` навсегда).
    font: Option<Font>,
    /// `Scripts/progress.txt`, он же коробка строки статуса.
    rect: ProgressRect,
    /// Диапазоны `Scripts/loadprogress.txt` — превращают `(фаза, доля)` в позицию.
    ranges: LoadProgressRanges,
    strings: StringTable,
    /// `%s` шаблонов `ld_*` — `LevelName` карты, посчитанный ОДИН раз в прологе.
    level_name: String,
    /// Последняя доля приёмника полосы; НЕ зажата (у `sub_46B7C0` зажима нет).
    value: f32,
    /// Текст виджета `title`; стартово пуст — `vtable+164(0x6820FC)` `{ДИЗ 0x474755}`.
    status: String,
    /// Фон, уже лежащий на очищенном холсте: HD-кадр (3200×2400) перерисовывается на каждый тик полосы, а фон между тиками не меняется. Строится первым [`LoadingScreen::render_into`] и пересобирается, если размер холста другой.
    base: std::cell::RefCell<Option<Canvas>>,
}

impl LoadingScreen {
    /// Собирает экран из шипнутых данных: диапазоны, прямоугольник, случайные картинки, шрифт, строки, имя уровня. Имя берётся у существующего читателя [`LevelTable`] (накладывает `levels.<level>.LevelName` из `locale2`), нового заводить нельзя (спека §1.4); фолбэк при промахе — `"# <имя карты> #"`, как у `sub_408F40` `{ДИЗ 0x408F40}`.
    ///
    /// # Errors
    /// [`LoadProgressError`], если `Scripts/loadprogress.txt` не читается или в нём нет ключа: без диапазонов полосе некуда ехать.
    pub fn open(assets: &Assets, level: &str) -> Result<LoadingScreen, LoadProgressError> {
        let ranges = LoadProgressRanges::load(assets)?;
        let rect = ProgressRect::load(assets)?;
        let (backgrounds, fills) = loading_pictures(assets);
        let choose = |files: Vec<String>| -> String {
            match pick_picture(&files) {
                Some(index) => files[index].clone(),
                None => String::new(),
            }
        };
        let background_logical = choose(backgrounds);
        let fill_logical = choose(fills);
        let strings = std::fs::read(assets.asset("Scripts/Logic/str_res.txt"))
            .ok()
            .and_then(|bytes| StringTable::parse("str_res.txt", &bytes).ok())
            .unwrap_or_default();
        let level_name = level_display_name(assets, level);
        Ok(LoadingScreen {
            background: crate::shell::load_picture_hd(assets, &background_logical),
            background_logical,
            fill: crate::shell::load_picture_hd(assets, &fill_logical),
            fill_logical,
            font: load_font(assets, TITLE_FONT),
            rect,
            ranges,
            strings,
            level_name,
            value: 0.0,
            status: String::new(),
            base: std::cell::RefCell::new(None),
        })
    }

    /// Тот же экран из готовых частей — для тестов и вызывающего, читавшего данные сам; картинок и шрифта нет, полоса и текст считаются.
    #[must_use]
    #[cfg(test)]
    pub fn from_parts(
        ranges: LoadProgressRanges,
        rect: ProgressRect,
        strings: StringTable,
        level_name: String,
    ) -> LoadingScreen {
        LoadingScreen {
            background: None,
            background_logical: String::new(),
            fill: None,
            fill_logical: String::new(),
            font: None,
            rect,
            ranges,
            strings,
            level_name,
            value: 0.0,
            status: String::new(),
            base: std::cell::RefCell::new(None),
        }
    }

    /// Подложить картинки в экран из [`LoadingScreen::from_parts`] — тестовый шов (как `UiResources::insert_picture` для проверок уровня).
    #[cfg(test)]
    pub fn set_pictures(&mut self, background: Option<Canvas>, fill: Option<Canvas>) {
        self.background = background;
        self.fill = fill;
        *self.base.borrow_mut() = None;
    }

    #[cfg(test)]
    pub fn set_font(&mut self, font: Option<Font>) {
        self.font = font;
    }

    /// Точка, в которую бьёт загрузчик уровня: один вызов на каждую эмиссию `&mut dyn FnMut(LoadStage, f32)`. Делает то, что плита `sub_41EF70` вокруг каждой фазы: ставит диапазон фазы, шлёт долю в полосу (`sub_46B7C0` → `sub_475090`), кладёт в `title` строку `str_res` с именем уровня (`sub_5230E0` + `sprintf`).
    /// Диапазон берётся [`LoadProgressRanges::range`] ВМЕСТЕ с шипнутым багом фазы эффектов: полоса на этом пути дважды едет назад — это оригинал.
    pub fn on_progress(&mut self, stage: LoadStage, fraction: f32) {
        self.set_status(self.status_for(stage));
        self.set_progress(self.ranges.position(stage, fraction));
    }

    /// Вторая половина — путь свежего уровня ([`LogicStage`]). Та же полоса, диапазон `[0.5, 1.0]` константой в коде (`{ДИЗ 0x50C595/0x50C59D}`, `sub_54F320(0.5, 1.0)`), доля локальная и remap'ится [`logic_position`]; текст — `str_res` шага, у ключей второй половины `%s` нет (`{ДАН}`), имя уровня не подставляется (как `vsprintf` оригинала молча выбрасывает имя).
    pub fn on_logic_progress(&mut self, stage: LogicStage, local: f32) {
        if let Some(key) = stage.str_res_key() {
            self.set_status(self.strings.get(key).to_owned());
        }
        self.set_progress(logic_position(local));
    }

    /// Строка статуса фазы: `str_res[ключ]` с именем уровня. Форматирование — обычный `sprintf` с одним `%s` (`sub_40F1D0`, IAT `[0x6811E8]`); у порта [`crate::data::str_res::format1`] играет обе роли и на шаблоне без конверсии возвращает его как есть, как `vsprintf`.
    #[must_use]
    pub fn status_for(&self, stage: LoadStage) -> String {
        format1(self.strings.get(stage.str_res_key()), &self.level_name)
    }

    /// ≙ `sub_475090` (`0x475090`): новая доля полосы; зажима нет ни здесь, ни у оригинала.
    pub fn set_progress(&mut self, value: f32) {
        self.value = value;
    }

    /// ≙ `sub_474D70` (`0x474D70`): новый текст виджета `title`.
    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    /// ≙ шаг 3 `sub_402990`: «Старт уровня» — ТОЛЬКО текст, полосу не трогает: ключ [`LEVEL_START_KEY`] шлётся через `sub_46B880` напрямую `{ДИЗ}`, у строки нет `%s`, второго аргумента нет.
    pub fn level_start(&mut self) {
        self.status = self.strings.get(LEVEL_START_KEY).to_owned();
    }

    #[must_use]
    #[cfg(test)]
    pub fn value(&self) -> f32 {
        self.value
    }

    #[must_use]
    #[cfg(test)]
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Имя уровня, которым форматируются шаблоны `ld_*`.
    #[must_use]
    #[cfg(test)]
    pub fn level_name(&self) -> &str {
        &self.level_name
    }

    #[must_use]
    #[cfg(test)]
    pub fn rect(&self) -> ProgressRect {
        self.rect
    }

    /// Какие картинки выпали — для логов и тестов розыгрыша.
    #[must_use]
    #[cfg(test)]
    pub fn pictures(&self) -> (&str, &str) {
        (&self.background_logical, &self.fill_logical)
    }

    /// Абсолютная X правого края заливки — [`fill_width`]: имя из спеки говорит «ширина», но это КООРДИНАТА (при доле `0.0` `rect.left`, при `1.0` `rect.right`); `left` второй раз не вычитать.
    #[must_use]
    pub fn fill_right(&self) -> i32 {
        fill_width(self.rect, self.value)
    }

    /// Пустой холст кадра: логические 800×600, множитель — у фона (HD-фон даёт HD-кадр, иначе обычный).
    #[must_use]
    pub fn new_frame(&self) -> Canvas {
        let scale = self.background.as_ref().map_or(1, |picture| picture.scale);
        Canvas::with_scale(CANVAS_WIDTH, CANVAS_HEIGHT, scale)
    }

    /// Готовый кадр 800×600 — фон, заливка, текст.
    #[must_use]
    #[cfg(test)]
    pub fn render(&self) -> Canvas {
        let mut canvas = self.new_frame();
        self.render_into(&mut canvas);
        canvas
    }

    /// То же поверх чужого холста (любого множителя; координаты логические): сначала `Clear` чёрным, как оригинал перед каждым `Present`.
    pub fn render_into(&self, canvas: &mut Canvas) {
        self.draw_base(canvas);
        if let Some(fill) = &self.fill {
            blit_bar(canvas, fill, self.rect, self.fill_right());
        }
        self.draw_status(canvas);
    }

    /// Очищенный холст с фоном: из кэша, если он того же размера и множителя, иначе строится (и кладётся в кэш).
    fn draw_base(&self, canvas: &mut Canvas) {
        {
            let base = self.base.borrow();
            if let Some(base) = base
                .as_ref()
                .filter(|base| (base.w, base.h, base.scale) == (canvas.w, canvas.h, canvas.scale))
            {
                canvas.px.copy_from_slice(&base.px);
                return;
            }
        }
        canvas.fill(CLEAR_COLOR);
        if let Some(background) = &self.background {
            // `blit_alpha`: у картинки уже стоит ключ прозрачности, `blit_opaque` протащил бы голубой (он не смотрит альфу).
            canvas.blit_alpha(background, 0, 0);
        }
        *self.base.borrow_mut() = Some(canvas.clone());
    }

    /// Строка статуса — движковой раскладкой (`sub_4C0C50` = [`layout_paragraph`]) в прямоугольнике полосы. Выравнивание `hcenter|vcenter` — {ВЫВОД ПОРТА}: UNRESOLVED-2 разбора (что кладёт в текстовый виджет слот `+188`, аргумент `12`, есть ли обрезка/перенос) дизассемблер не снимал; порт центрирует, потому что коробка высотой в одну строку (17 пикселей), и левый край упёрся бы в край заливки.
    fn draw_status(&self, canvas: &mut Canvas) {
        let Some(font) = self.font.as_ref() else {
            return;
        };
        if self.status.is_empty() {
            return;
        }
        let (width, height) = (self.rect.width(), self.rect.height());
        if width <= 0 || height <= 0 {
            return;
        }
        let bytes: Vec<u8> = self
            .status
            .chars()
            .filter_map(mll_core::text::encode_cp1251)
            .collect();
        let paragraph = layout_paragraph(
            font,
            &bytes,
            HAlign::HCenter,
            VAlign::VCenter,
            width as u32,
            height as u32,
            0,
        );
        draw_paragraph(
            canvas,
            font,
            &paragraph,
            self.rect.left,
            self.rect.top,
            height,
            0,
            TITLE_COLOR,
        );
    }
}

/// Как презентер кладёт кадр загрузки на поверхность — по ключам порта; этим же вьюпортом прибывший уровень рисует удержанный кадр ([`LoadingHold`]).
#[must_use]
pub fn loading_viewport_mode() -> skin_ui::scene::CanvasPresentation {
    crate::core::config::with_registry(loading_presentation)
}

/// Способ вывода экрана загрузки по ключам [`LOADING_NATIVE_KEY`](crate::core::config::LOADING_NATIVE_KEY) (родной размер или целый множитель), [`LOADING_BLUR_KEY`](crate::core::config::LOADING_BLUR_KEY) (размытые поля вместо чёрных) и яркости фона ([`BLUR_BRIGHTNESS_KEY`](crate::core::config::BLUR_BRIGHTNESS_KEY)). Без ключей — как до C3: родной размер, чёрные поля.
#[must_use]
pub fn loading_presentation(
    config: &crate::core::config::SystemConfig,
) -> skin_ui::scene::CanvasPresentation {
    use skin_ui::scene::CanvasPresentation as P;
    let brightness = crate::core::config::blur_brightness(config);
    match (
        config.flag(crate::core::config::LOADING_NATIVE_KEY),
        config.flag(crate::core::config::LOADING_BLUR_KEY),
    ) {
        (true, false) => P::Native,
        (true, true) => P::NativeBlurred(brightness),
        (false, false) => P::Letterbox,
        (false, true) => P::BlurredBackdrop(brightness),
    }
}

/// Не чаще одного Present за это время: поверхность с vsync всё равно показывает кадр раз в ~16 мс, остальные тики полосы стоили только ожидания.
const PRESENT_INTERVAL: std::time::Duration = std::time::Duration::from_millis(16);

/// Для HD-кадра (3200×2400) сборка, уменьшение и заливка в видеопамять стоят заметно дороже; показ реже, чтобы они не съедали саму загрузку.
const PRESENT_INTERVAL_HD: std::time::Duration = std::time::Duration::from_millis(50);

/// Кадр загрузки на экран способом [`loading_viewport_mode`].
fn present_loading(presenter: &mut (dyn Presenter + '_), canvas: &Canvas) {
    presenter.present_in(canvas, loading_viewport_mode());
}

// Собственного семени «по часам» у экрана нет: `srand` в импортах `kdgame.exe` отсутствует вовсе, `rand()` стартует с единицы и поток общий на всю игру ([`crate::logic::rng::crt_rand`]); картинка зависит от числа бросков звука и болтовни до неё, а не от часов.

/// Шов: блокирующая загрузка с ЖИВЫМ экраном. Порядок оригинала:
///
/// 1. заглушка [`stand_by_frame`] — один Present ДО начала;
/// 2. [`LoadingScreen::open`] — розыгрыш картинок, прямоугольник, шрифт, имя уровня;
/// 3. `load(...)` — ОДИН блокирующий вызов загрузчика с приёмником: эмиссия двигает полосу,
///    перерисовывает холст, Present;
/// 4. [`LoadingScreen::level_start`] — «Старт уровня» на том же экране (`sub_402990` шаг 3, спека
///    §1.7).
///
/// Загрузка НЕ режется на кадры (спека §1.9: цикла нет, каждый `setProgress`/`setText` сам делает
/// `Clear` → `sub_46B3B0` → `sub_4931C0`). Путь 1 из §2.D — ручной Present через [`Presenter`];
/// путь 2 (сцена тикает загрузчик по кускам) переписал бы поведение ради формы драйвера; путь 3
/// (фоновый поток) допустим, но здесь не нужен: загрузчик и так однопоточен (состояние `thread_local`
/// и генератор случайных чисел живут в главном потоке), а дорог не расчёт кадра, а ожидание Present.
/// Поэтому полоса и текст обновляются на КАЖДОМ шаге, а Present идёт не чаще раза за
/// [`PRESENT_INTERVAL`] (первый и последний кадры — всегда). `present == None` —
/// законный режим (тесты и примеры без поверхности): экран получает каждую эмиссию, ничего не
/// показывается.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn with_loading_screen<T>(
    assets: &Assets,
    level: &str,
    present: Option<&mut (dyn Presenter + '_)>,
    load: impl FnOnce(LoadProgressSink<'_>) -> T,
) -> T {
    with_loading_screen_held(assets, level, present, load).0
}

/// [`with_loading_screen`] плюс ПОСЛЕДНИЙ показанный кадр экрана («Старт уровня», полная полоса) —
/// его прибывшая сцена держит поверх уровня, пока экран не снят ([`LoadingHold`]). Без экрана
/// (нет диапазонов полосы) последним кадром была заглушка [`stand_by_frame`] — её и держим.
pub fn with_loading_screen_held<T>(
    assets: &Assets,
    level: &str,
    // Две НЕЗАВИСИМЫЕ элизии, `&mut (dyn Presenter + '_)`, а не `&mut dyn Presenter`: во втором оба времени жизни склеиваются, а `&mut T` инвариантен по `T` — вызывающий, переодалживающий презентер из своего `SceneCtx<'долгий>` на короткий заход, не смог бы его передать («`'1` must outlive `'2`»).
    mut present: Option<&mut (dyn Presenter + '_)>,
    load: impl FnOnce(LoadProgressSink<'_>) -> T,
) -> (T, Canvas) {
    let stand_by = stand_by_frame(assets);
    // Пока читается карта, фоновый поток заливает её текстуры на видеокарту; к первому кадру уровня пул уже там.
    let early = present
        .as_deref()
        .and_then(|presenter| presenter.gpu())
        .map(crate::level::gpu::EarlyUploader::begin);
    if let Some(presenter) = present.as_deref_mut() {
        present_loading(presenter, &stand_by);
    }
    let mut screen = match LoadingScreen::open(assets, level) {
        Ok(screen) => Some(screen),
        Err(error) => {
            // Диапазоны — единственное, без чего полосе некуда ехать; загрузку это не отменяет: игрок увидит заглушку и получит уровень, а не диагностический экран из-за картинки.
            eprintln!("kdrport loading screen: {error}; уровень грузится без полосы");
            None
        }
    };
    let mut canvas = screen.as_ref().map_or_else(
        || Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT),
        LoadingScreen::new_frame,
    );
    let interval = if canvas.scale > 1 {
        PRESENT_INTERVAL_HD
    } else {
        PRESENT_INTERVAL
    };
    // Когда показан последний кадр; `None` — ещё ни одного (первый тик показывается всегда).
    let mut last_present: Option<std::time::Instant> = None;
    let result = {
        let mut sink = |tick: ProgressTick| {
            let Some(screen) = screen.as_mut() else {
                return;
            };
            match tick {
                ProgressTick::Stage(stage, fraction) => screen.on_progress(stage, fraction),
                ProgressTick::Logic(stage, local) => screen.on_logic_progress(stage, local),
            }
            if let Some(presenter) = present.as_deref_mut() {
                let now = std::time::Instant::now();
                if last_present.is_none_or(|t| now.duration_since(t) >= interval) {
                    screen.render_into(&mut canvas);
                    present_loading(&mut *presenter, &canvas);
                    last_present = Some(now);
                }
            }
        };
        load(&mut sink)
    };
    // Остаток очереди заливки дожидается здесь: первый кадр не должен лить те же текстуры второй раз.
    if let Some(early) = early {
        early.finish();
    }
    let Some(screen) = screen.as_mut() else {
        return (result, stand_by);
    };
    screen.level_start();
    // Кадр «Старт уровня» считается всегда, и без поверхности: его держит прибывшая сцена.
    screen.render_into(&mut canvas);
    if let Some(presenter) = present.as_mut() {
        present_loading(&mut **presenter, &canvas);
    }
    (result, canvas)
}

/// ≙ `LoadingScreen` ПОСЛЕ загрузки: экран остаётся в списке `MenuMgr` и рисуется поверх уровня
/// ещё ДВА кадра. Оригинал грузит уровень изнутри машины состояний самого экрана (слот 37
/// `sub_474DD0`, поле `+0x60`), один шаг за кадр насоса форм `sub_46B900` — `{ДИЗ 0x46BA90}` `call
/// [edx+0x38]` (слот 14 `MenuMgr` → слот 37 `sub_47B3C0` → дети), РАНЬШЕ ветки игры `{ДИЗ
/// 0x46BB25}` `call 0x402cf0` / `{0x46BB35}` `call 0x5c2750` (очередь актов):
///
/// ```text
/// кадр B  экран +0x60 == 1 → 0x474E13 call [edx+0x30] (уведомить родителя)
///         → sub_47A520 {ДИЗ 0x47A56C call 0x402990}: ЗАГРУЗКА и старт уровня, мир рисуется (0x4037f0(1));
///         0x474E16 +0x60 = 2.  Потом очередь актов (такт 1), потом рендер — экран ПОВЕРХ мира.
/// кадр C  +0x60 == 2 → 0x474DE7 call 0x47b860(1); 0x474DFB уведомить → sub_47A520 {0x47A539}
///         Internal+0x10 = 1; 0x474DFE +0x60 = 3.  Очередь (такт 2), рендер — экран ещё ПОВЕРХ.
/// кадр D  sub_47B3C0 {0x47B3C8} СНАЧАЛА слот 2 реле → sub_47A8A0: Internal+0x10 == 1 →
///         {0x47A8B4} убрать "LoadingScreen" (off_6F27E0), {0x47A8C0} активировать "GameScreen".
///         Очередь (такт 3), рендер — мир ОТКРЫТ впервые.
/// ```
///
/// Следствие, которое и чинит холд: два первых такта очереди актов нового уровня идут ПОД экраном
/// загрузки. Акт стартует в одном такте, работает со следующего (`sub_5C27D0`, см.
/// [`crate::logic::pol::sched`]), поэтому `movie(...)`, поставленный триггером входа (`go_highcity
/// = context(lift_temp,0) : movie(episode2,lift)`), поднимает ролик в кадре C — ни одного кадра
/// уровня `lift_temp` игрок не видит. Порт грузит уровень в тике СТАРОЙ сцены, поэтому первый тик
/// прибывшей — остаток кадра B (шаг насоса уже был), второй — кадр C, третий — кадр D; кадр,
/// который драйвер рисует ДО первого тика (у оригинала такого нет), тоже под экраном.
///
/// `{ВЫВ}` две опоры не сняты дизассемблером: (1) триггер `context(...)` встаёт в очередь во время
/// старта уровня, до такта 1 (у порта так — `enter_level` в загрузке; место подписки
/// `ContextCondition` у оригинала не читалось); (2) экран закрывает мир целиком — по данным
/// (`LoadingScreen.txt`: фон `0,0,800,600`, холст меню 800×600), слой отрисовки форм поверх мира —
/// `sub_46B460` в хвосте `sub_4034F0`. Факт владельца: у оригинала уровень перед роликом не мелькает.
pub struct LoadingHold {
    canvas: Canvas,
    stage: HoldStage,
}

/// Где экран в своей машине состояний — см. [`LoadingHold`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HoldStage {
    /// Кадр B: загрузка сделана шагом насоса форм, остаток кадра (очередь, рендер) впереди.
    LoadFrame,
    /// `+0x60 == 2`: следующий шаг уведомит родителя и попросит снять экран.
    Started,
    /// `+0x60 == 3`, `Internal+0x10 == 1`: следующий шаг насоса снимет экран раньше всего остального.
    Closing,
}

impl LoadingHold {
    /// Экран, только что догрузивший уровень, с последним показанным кадром `canvas`.
    #[must_use]
    pub fn new(canvas: Canvas) -> LoadingHold {
        LoadingHold {
            canvas,
            stage: HoldStage::LoadFrame,
        }
    }

    /// Что рисуется поверх уровня, пока экран не снят.
    #[must_use]
    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }

    /// Шаг насоса форм в начале кадра логики. `false` — экран снят в этом шаге, сцена рисует мир.
    pub fn advance(&mut self) -> bool {
        match self.stage {
            HoldStage::LoadFrame => {
                self.stage = HoldStage::Started;
                true
            }
            HoldStage::Started => {
                self.stage = HoldStage::Closing;
                true
            }
            HoldStage::Closing => false,
        }
    }
}

/// Сцена-держатель ЕЩЁ не загруженного уровня: показывает [`stand_by_frame`], на втором тике прокручивает [`with_loading_screen`] и уступает место готовой [`GameScene`] (почему на втором — `LoadingPhase::Warmup`).
///
/// Нужна не чтобы резать загрузку на кадры (§1.9), а чтобы у загрузки БЫЛА поверхность: `shell::app::route_scene` зовётся ДО `run_scenes` (окна ещё нет), `MenuScene::act` — из `on_event`, куда драйвер поверхность не отдавал. Сцена сдвигает старт на тик вперёд, в цикл, где [`SceneCtx::present`] уже живой; загрузчик — один блокирующий вызов внутри ОДНОГО [`Scene::tick`]. Прецедент: `FilmScene::from_sources_deferred` так же откладывает подготовку уровня до конца роликов.
pub struct LoadingScene {
    assets: Rc<Assets>,
    level: String,
    options: DebugOptions,
    system_config: SystemConfig,
    /// Сейв, из которого грузит сцена (`-load`, слоты меню, F9); `None` — обычный вход. Уровень — `header.level` сейва.
    save: Option<crate::logic::saves::SaveData>,
    /// Кадр заглушки, посчитанный один раз: `render` может быть вызван драйвером до тика.
    stand_by: Canvas,
    /// Что сцена сделает на следующем тике ([`LoadingPhase`]).
    phase: LoadingPhase,
}

/// Три состояния держателя: пропустить кадр, загрузить, больше ничего не делать.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LoadingPhase {
    /// Пропуск ОДНОГО тика перед стартом загрузки — мера порта. Драйвер зовёт `tick` из `about_to_wait`, РАНЬШЕ первого `RedrawRequested`: окно создано (`resumed`), но AppKit может не вывести его на экран (`makeKeyAndOrderFront` на следующем проходе цикла); блокирующая загрузка прямо там отправила бы все Present'ы в невидимое окно, и «экран должен быть увиден» провалился бы молча при зелёном гейте. Первый тик пропускается: драйвер отрисует и покажет [`stand_by_frame`] штатно (`render` → `present`), цикл сообщений прокрутится, следующий тик блокирует загрузкой; цена — один кадр.
    /// Измерением проверить не вышло (снимок экрана в среде агента запрещён политикой macOS) — мера предосторожности, не установленный факт; убирать только с проверкой глазами.
    Warmup,
    Load,
    /// Загрузка отработала; сторожит случай, когда драйвер тикнул сцену до применения `Switch` — второй заход был бы вторым разбором карты.
    Done,
}

impl LoadingScene {
    #[must_use]
    pub fn node(
        assets: Rc<Assets>,
        level: &str,
        options: DebugOptions,
        system_config: SystemConfig,
    ) -> SceneNode {
        SceneNode::Canvas(Box::new(LoadingScene::new(
            assets,
            level,
            options,
            system_config,
        )))
    }

    /// Сцена загрузки УРОВНЯ ИЗ СЕЙВА — тот же занавес для трёх входов (`-load`, слоты главного меню, F9); тракт — [`GameScene::open`]: обычная сборка по `header.level` + перезапись кусков из сейва.
    #[must_use]
    pub fn saved_node(
        assets: Rc<Assets>,
        save: crate::logic::saves::SaveData,
        options: DebugOptions,
        system_config: SystemConfig,
    ) -> SceneNode {
        let level = save.header.level.clone();
        SceneNode::Canvas(Box::new(LoadingScene {
            stand_by: stand_by_frame(&assets),
            save: Some(save),
            level,
            assets,
            options,
            system_config,
            phase: LoadingPhase::Warmup,
        }))
    }

    #[must_use]
    pub fn new(
        assets: Rc<Assets>,
        level: &str,
        options: DebugOptions,
        system_config: SystemConfig,
    ) -> LoadingScene {
        let stand_by = stand_by_frame(&assets);
        LoadingScene {
            assets,
            level: level.to_owned(),
            options,
            system_config,
            save: None,
            stand_by,
            phase: LoadingPhase::Warmup,
        }
    }

    /// Какой уровень сцена соберётся загрузить — для тестов и логов.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn level(&self) -> &str {
        &self.level
    }
}

impl Scene for LoadingScene {
    /// Решение владельца ({ОТСТ}): экран загрузки показывается в РОДНОМ размере (800×600 пикселей картинки 1:1 по центру окна, остальное чёрное, без размытия) — мельче, но без ступенек от целого увеличения. Выключается ключом порта [`crate::core::config::LOADING_NATIVE_KEY`] (`0` — целым множителем, как до этого решения).
    fn presentation(&self) -> skin_ui::scene::CanvasPresentation {
        loading_viewport_mode()
    }

    fn tick(&mut self, _dt: Duration, ctx: &mut SceneCtx) -> SceneCmd {
        match self.phase {
            // Кадр заглушки уходит на экран штатным путём ([`LoadingPhase::Warmup`]).
            LoadingPhase::Warmup => {
                self.phase = LoadingPhase::Load;
                return SceneCmd::Redraw;
            }
            LoadingPhase::Done => return SceneCmd::Continue,
            LoadingPhase::Load => {}
        }
        self.phase = LoadingPhase::Done;
        let assets = self.assets.clone();
        let level = self.level.clone();
        let options = self.options.clone();
        let system_config = self.system_config.clone();
        let self_save = self.save.clone();
        let (opened, last_frame) = with_loading_screen_held(
            &self.assets,
            &self.level,
            ctx.present.as_deref_mut(),
            |progress| match &self_save {
                // Лоад из сейва — тот же занавес, другой загрузчик ([`GameScene::open`]).
                Some(save) => GameScene::open(
                    assets.clone(),
                    LoadRequest::new(LevelSource::Save(save))
                        .debug(&options)
                        .config(&system_config)
                        .progress(progress),
                ),
                None => GameScene::open(
                    assets.clone(),
                    LoadRequest::new(LevelSource::Name(&level))
                        .debug(&options)
                        .config(&system_config)
                        .progress(progress),
                ),
            },
        );
        // Экран загрузки снимается не сразу, а через два кадра ([`LoadingHold`]).
        let opened = opened.map(|mut scene| {
            scene.hold_loading_screen(last_frame);
            scene
        });
        SceneCmd::Switch(GameScene::node_of(assets, opened, system_config))
    }

    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        self.stand_by.clone()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// `LevelName` карты через существующий читатель, с фолбэком `sub_408F40`.
fn level_display_name(assets: &Assets, level: &str) -> String {
    LevelTable::load(assets)
        .ok()
        .and_then(|table| {
            table
                .get(level)
                .map(|entry| entry.display_name.clone())
                .filter(|name| !name.is_empty())
        })
        // `sub_408F40` при промахе лукапа собирает `"# <имя карты> #"` `{ДИЗ 0x408F40}`.
        .unwrap_or_else(|| format!("# {level} #"))
}

/// `fonts/<name>.mlf` — путь, который строит `FontMgr::Get` (`sub_4B9130`); арифметику держит [`Assets::font`].
pub(crate) fn load_font(assets: &Assets, name: &str) -> Option<Font> {
    crate::model::font_mgr::load_face(assets, name)
}

/// Заливка полосы: картинка в левом верхнем углу прямоугольника, обрезка по `right` ([`fill_width`]) и по низу: шипнутая `progress_00.tga` `601×19`, прямоугольник `600×17`, лишнее в оригинале съедает виджет-обёртка (`image` внутри `progress`).
/// Координаты логические: заливка любого множителя ложится на холст любого множителя ([`Canvas::blit_alpha_clip`]).
fn blit_bar(canvas: &mut Canvas, fill: &Canvas, rect: ProgressRect, right: i32) {
    let clip = ClipRect {
        left: rect.left,
        top: rect.top,
        right: right.min(rect.right),
        bottom: rect.bottom,
    };
    canvas.blit_alpha_clip(fill, rect.left, rect.top, clip);
}

/// ≙ `sub_4B9F50` над растром: пройти строки абзаца и положить каждый глиф. Тот же вертикальный обход, что у `UiBuilder::paragraph`, с обоими сторожами: строка, чей верх дошёл до низа коробки, ЗАКАНЧИВАЕТ абзац, строка выше верха пропускается, но `y` двигает; разделяющий пробел рисует обход.
/// `scroll` — сдвиг первой строки по вертикали, ноль кроме прокручиваемого текстбокса; у оригинала это отдельный обход (`sub_4BE270`, `0x4BE270`) с первой строкой на `y = scroll + paragraph.y_offset` и теми же сторожами {ВЫВ по псевдокоду sub_4BE270: `v8 = a3 + a6[7]`, `if (v8 >= a5) break`, `if (v8 + lh > 0)`}.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_paragraph(
    canvas: &mut Canvas,
    font: &Font,
    paragraph: &Paragraph,
    box_x: i32,
    box_y: i32,
    box_h: i32,
    scroll: i32,
    color: u32,
) {
    let line_height = font.line_height as i32;
    let mut y = paragraph.y_offset + scroll;
    for line in &paragraph.lines {
        if y >= box_h {
            break;
        }
        if y + line_height > 0 {
            let mut pen = line.x;
            let last = line.words.len().saturating_sub(1);
            for (index, word) in line.words.iter().enumerate() {
                for &byte in word {
                    pen = draw_glyph(canvas, font, byte, box_x, box_y, pen, y, color);
                }
                if index != last {
                    pen = draw_glyph(canvas, font, b' ', box_x, box_y, pen, y, color);
                }
                pen += line.extra;
            }
        }
        y += line_height;
    }
}

/// ≙ `sub_4B9580` (`0x4B9580`): положить один глиф и ответить, где начинается следующий. Перо двигается на СУММУ трёх метрик независимо от рисования. Байт атласа — покрытие: `sub_4B9B00` разворачивает его как `0x01010101 * b`, в альфу тоже, поэтому он становится альфой пикселя, а RGB — из цвета.
#[allow(clippy::too_many_arguments)]
fn draw_glyph(
    canvas: &mut Canvas,
    font: &Font,
    byte: u8,
    box_x: i32,
    box_y: i32,
    pen: i32,
    y: i32,
    color: u32,
) -> i32 {
    let Some(glyph) = font.glyphs.get(byte as usize).copied() else {
        return pen;
    };
    if glyph.width > 0 && glyph.height > 0 {
        draw_glyph_rect(
            canvas,
            font,
            glyph,
            box_x + pen + glyph.left,
            box_y + y,
            color,
        );
    }
    pen + glyph.advance()
}

/// Кладёт прямоугольник глифа в ЛОГИЧЕСКУЮ точку `(left, top)`. На холсте с множителем 1 — покрытие оригинала один к одному. На холсте с множителем больше 1 глиф рисуется в физических пикселях: из HD-атласа шрифта ([`Font::hd_atlas`]), если его множитель равен множителю холста, иначе — оригинальное покрытие «ближайшим».
fn draw_glyph_rect(
    canvas: &mut Canvas,
    font: &Font,
    glyph: crate::model::font::Glyph,
    left: i32,
    top: i32,
    color: u32,
) {
    let scale = canvas.scale.max(1) as i32;
    let hd = (scale > 1)
        .then(|| font.hd_atlas(scale as u32))
        .filter(|atlas| atlas.scale as i32 == scale);
    let (atlas, atlas_w, atlas_h, factor) = match hd {
        Some(atlas) => (
            &atlas.coverage,
            atlas.width as i32,
            atlas.height as i32,
            scale,
        ),
        None => (
            &font.atlas,
            font.atlas_width as i32,
            font.atlas_height as i32,
            1,
        ),
    };
    // Физический размер глифа и отношение приёмника к источнику (`scale / factor`, целое: 1 или scale).
    let up = scale / factor;
    let (src_x, src_y) = (glyph.x * factor, glyph.y * factor);
    let (width, height) = (glyph.width * scale, glyph.height * scale);
    let (dst_x, dst_y) = (left * scale, top * scale);
    for row in 0..height {
        let sy = src_y + row / up;
        if sy < 0 || sy >= atlas_h {
            continue;
        }
        for column in 0..width {
            let sx = src_x + column / up;
            if sx < 0 || sx >= atlas_w {
                continue;
            }
            let coverage = atlas[(sy * atlas_w + sx) as usize];
            if coverage == 0 {
                continue;
            }
            let source = (u32::from(coverage) << 24) | (color & 0x00FF_FFFF);
            canvas.over_physical(dst_x + column, dst_y + row, source);
        }
    }
}
