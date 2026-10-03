//! `LoadingScreen` — полноэкранный занавес загрузки уровня: случайный фон, полоса и строка
//! статуса поверх неё.
//!
//! Арифметика прогресса сюда НЕ переезжает: диапазоны фаз, формула позиции и пиксельный приёмник
//! живут в [`crate::level::load_progress`] (задача A раунда 10) и здесь только вызываются.
//! Разбор оригинала — `docs/audit/recon-loading-screen.md`, спека —
//! `docs/superpowers/specs/2026-08-15-loading-screen.md` §2.B.
//!
//! # Что этот экран есть в оригинале
//!
//! `LoadingScreen` — 100-байтовый `Dialog` (vtable `0x6873D4`, ctor `sub_474350`), который живёт в
//! общем списке экранов `MenuMgr` под именем `"LoadingScreen"`. Его таблица
//! `Scripts/Interface/LoadingScreen.txt` объявляет РОВНО один виджет — `background widget
//! 0,0,800,600` с картинкой `loading_00.tga`, — а полосу (`progress`), её заливку (`image`) и
//! строку статуса (`title`) конструктор создаёт КОДОМ (`sub_4BA200`/`sub_486C40`,
//! `0x474599`/`0x4745F9`/`0x4746E7`) `[ДИЗ]`.
//!
//! ⇒ читать саму таблицу порту не за чем: единственное, что она добавляет, — картинка по
//! умолчанию, которую конструктор тут же перезаписывает случайной, и коробка `0,0,800,600`,
//! которая у порта есть как размер холста. Тест
//! [`tests::the_shipped_sheet_carries_nothing_but_the_background_widget`] держит это утверждение
//! против шипнутых данных, чтобы «не читаем» не превратилось в «не заметили, что данные другие».
//!
//! # Рисуется ТРИ вещи, и рамки среди них нет
//!
//! **Рамка полосы вшита в саму картинку фона** — проверено координатором открытием
//! `loading_00.tga`: на месте полосы лежит пустой прямоугольник. Код оригинала кладёт только
//! заливку и текст, и порт обязан вести себя так же: нарисованная рамка удвоится с шипнутой.
//!
//! ⚠️ **Строка статуса занимает ТОТ ЖЕ прямоугольник, что и полоса** (`114 391 714 408`): в конце
//! `sub_474350` берётся `rect` виджета `"progress"` и отдаётся `title` через слот `+156`
//! `[ВЫВ по псевдокоду]`. Текст ложится ПОВЕРХ заливки, отдельной строкой ниже он не живёт.
//!
//! # Кадр не крутится
//!
//! Каждый `setProgress`/`setText` оригинала сам делает `Clear` → отрисовку интерфейса
//! (`sub_46B3B0`) → `Present` (`sub_4931C0`), а цикла сообщений в загрузке нет `[ДИЗ]`. ⇒ порт не
//! обязан резать загрузку на кадры: загрузчик остаётся блокирующим, а этот экран отдаёт готовый
//! [`Canvas`], который вызывающий кладёт на экран сам. Отсюда же и форма API — [`LoadingScreen::
//! set_progress`] и [`LoadingScreen::set_status`] ничего не презентуют.

use crate::core::config::SystemConfig;
use crate::level::load_progress::{
    fill_width, logic_position, LoadProgressError, LoadProgressRanges, LoadStage, LogicStage,
    ProgressRect,
};
use crate::level::scene::{DebugOptions, GameScene, LoadProgressSink, ProgressTick};
use crate::logic::levels::LevelTable;
use crate::logic::str_res::{format1, StringTable};
use crate::model::font::Font;
use crate::model::text::{layout_paragraph, HAlign, Paragraph, VAlign};
use crate::shell::Assets;
use skin_ui::raster::Canvas;
use skin_ui::scene::{Presenter, Scene, SceneCmd, SceneCtx, SceneNode};
use std::any::Any;
use std::rc::Rc;
use std::time::Duration;

#[cfg(test)]
mod tests;

/// Холст меню — `800×600`.
///
/// Подтверждено и кодом, и данными: `sub_4BA8C0(0, 0, 800, 600)` в конструкторе `MenuMgr` `[ДИЗ]`
/// и коробка `0,0,800,600` в `LoadingScreen.txt` `[ДАН]`. Числа полосы из `Scripts/progress.txt`
/// живут в этой же системе координат.
///
/// ⚠️ Растягивать этот холст под окно НЕЛЬЗЯ иначе как ЦЕЛЫМ множителем — нецелый рвёт
/// однопиксельные детали шипнутого арта (доказано раундом 4, память
/// `kdr-interface-color-key-and-menu-canvas`). Порт этим и не занимается: масштаб считает
/// `skin_ui::window::letterbox` (`k = min(sw/lw, sh/lh)`, ЦЕЛОЧИСЛЕННОЕ деление) над готовым
/// холстом ровно этого размера.
pub const CANVAS_WIDTH: u32 = 800;

/// См. [`CANVAS_WIDTH`].
pub const CANVAS_HEIGHT: u32 = 600;

/// Каталог, который перечисляет `sub_473FE0` (`off_6F27F0 → 0x687360`) `[ДИЗ, чтение образа]`.
pub const LOADING_DIR: &str = "pictures/interface/Loading/";

/// Подстрока, по которой файл каталога попадает в список ФОНОВ (`off_6F27F4 → 0x68737C`).
pub const BACKGROUND_MARK: &str = "loading";

/// Подстрока для списка ЗАЛИВОК (`off_6F27F8 → 0x682354`). Проверяется только если файл не
/// опознан как фон.
pub const FILL_MARK: &str = "progress";

/// Заглушка «пожалуйста, подождите» — `[ВЫВОД ПОРТА]`, см. [`stand_by_frame`].
pub const HOURGLASS: &str = "pictures/interface/hourglass.tga";

/// Размер шипнутой `hourglass.tga` `[ДАН]`: заголовок TGA говорит `340×430`.
pub const HOURGLASS_WIDTH: i32 = 340;

/// См. [`HOURGLASS_WIDTH`].
pub const HOURGLASS_HEIGHT: i32 = 430;

/// Шрифт строки статуса: `vtable+160("mila_s", 0xFFDD77)` в конструкторе `[ДИЗ 0x474733/0x474740]`.
pub const TITLE_FONT: &str = "mila_s";

/// Цвет строки статуса — второй аргумент того же вызова.
///
/// ⚠️ **UNRESOLVED-3 разбора: RGB это или BGR, не проверено.** Порт берёт RGB, потому что разбор
/// называет цвет «тёплым жёлтым», а `0xFFDD77` как RGB и есть тёплый жёлтый (как BGR это был бы
/// голубоватый `0x77DDFF`). Подтверждать нужно скриншотом оригинала, а не рассуждением.
pub const TITLE_COLOR: u32 = 0x00FF_DD77;

/// Ключ `str_res`, который шлёт шаг 3 `sub_402990` — «Старт уровня», ТЕКСТ БЕЗ ПОЛОСЫ.
///
/// В строке нет `%s`, и ни одного вызова сеттера полосы рядом с ней нет `[ДИЗ]`: это не отдельный
/// экран, а последняя надпись на этом же. См. [`LoadingScreen::level_start`].
pub const LEVEL_START_KEY: &str = "ld_levelstart";

/// Чёрный, которым чистится кадр перед отрисовкой — `Clear(..., dwColor = 0, ...)` `[ВЫВ]`.
const CLEAR_COLOR: u32 = 0xFF00_0000;

/// ≙ случайный выбор картинки в `sub_473FE0` — **вместе с родным багом `rand() % (n - 1)`**.
///
/// ⛔ **`n - 1`, а не `n`: последний файл списка не выпадает НИКОГДА.** При шипнутых данных это
/// значит, что `loading_09.tga` и `progress_04.tga` не видел ни один игрок оригинала. Порт
/// воспроизводит баг, а не чинит его.
///
/// ⚠️ Помечено `[ВЫВ]`, а не `[ДИЗ]`: разбор снял `n - 1` с ПСЕВДОКОДА `sub_473FE0`, дизассемблер
/// блока `0x4741C0…0x474260` не снимался (UNRESOLVED-4 отчёта `recon-loading-screen.md`).
///
/// `count <= 1` даёт `0` — у оригинала на этой ветке деления нет вовсе.
#[must_use]
pub fn shipped_pick(count: usize, draw: usize) -> usize {
    if count <= 1 {
        return 0;
    }
    draw % (count - 1)
}

/// Тот же выбор, но с настоящим розыгрышем.
///
/// **Жребий тот же, что у оригинала.** `sub_473FE0` зовёт CRT'шный `rand()` через
/// IAT `0x681248`, и порт теперь зовёт ОБЩИЙ `rand()` ([`crate::logic::rng::crt_rand`]) вместо
/// собственного потока с посевом по часам. Деление одно и делает его [`shipped_pick`].
///
/// `None` только на пустом списке: рисовать нечего.
#[must_use]
pub fn pick_picture(files: &[String]) -> Option<usize> {
    if files.is_empty() {
        return None;
    }
    // Ветка «один файл» жребия не тратит: у оригинала на ней деления нет вовсе, а зовётся ли там
    // `rand()`, дизассемблер не снимал (UNRESOLVED-4 отчёта `recon-loading-screen.md`).
    let draw = if files.len() <= 1 {
        0
    } else {
        crate::logic::rng::crt_rand() as usize
    };
    Some(shipped_pick(files.len(), draw))
}

/// Фоны и заливки каталога `pictures/interface/Loading/`, разложенные тем же предикатом, что у
/// `sub_473FE0`: сначала «в имени есть `loading`», ИНАЧЕ «в имени есть `progress`».
///
/// Порядок — лексикографический (`Assets::list_directory`), см. его док про то, почему это
/// [ВЫВОД ПОРТА] и почему он важен именно здесь: от порядка зависит, КАКОЙ файл окажется
/// последним и, из-за [`shipped_pick`], не выпадет никогда.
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

/// Картинки интерфейса грузятся ТЕМ ЖЕ вызовом, что у [`crate::shell::scenes`] — с ключом
/// прозрачности.
///
/// ⛔ Голубой (`skin_ui::tga::SOURCE_COLOR_KEY`) — это прозрачность, а не цвет: оригинал вешает на
/// каждую 2D-поверхность `DDCKEY_SRCBLT` с голубым, собранным из масок формата экрана
/// (`0x4BCA70`). Раунд 4 поймал этот дефект СЛИЯНИЕМ, а не тестом: у `OptionsScreenView` был свой
/// загрузчик, он остался без ключа, и тест упал `left: 1465, right: 0` только когда обе ветки
/// легли в одно дерево. Отдельного загрузчика здесь поэтому нет и быть не должно.
fn load_picture(assets: &Assets, logical: &str) -> Option<Canvas> {
    skin_ui::tga::decode_picture(&std::fs::read(assets.asset(logical)).ok()?).ok()
}

/// Заглушка `[PLEASE STAND BY]`: чёрный кадр и `hourglass.tga` по центру.
///
/// ⛔ **ПРИЧИНА в порте ДРУГАЯ, и это записано в `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.** В
/// оригинале картинку кладёт `sub_492DF0` как побочный эффект ПЕРЕСОЗДАНИЯ УСТРОЙСТВА при переходе
/// из режима меню (жёсткие 800×600) в режим игры (`system.video.width/height`) `[ДИЗ, единственный
/// вызывающий — `sub_48E250`]`. Порт живёт в одном окне и устройство не пересоздаёт ⇒ он рисует ту
/// же картинку на том же шве ПО РЕШЕНИЮ ПОРТА, а не потому, что воспроизвёл механизм.
///
/// Центрирование — `((ширина - 340) / 2, (высота - 430) / 2)` по кадру, то есть `(230, 85)` на
/// холсте 800×600.
#[must_use]
pub fn stand_by_frame(assets: &Assets) -> Canvas {
    let mut canvas = Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT);
    canvas.fill(CLEAR_COLOR);
    if let Some(hourglass) = load_picture(assets, HOURGLASS) {
        let x = (CANVAS_WIDTH as i32 - HOURGLASS_WIDTH) / 2;
        let y = (CANVAS_HEIGHT as i32 - HOURGLASS_HEIGHT) / 2;
        canvas.blit_alpha(&hourglass, x, y);
    }
    canvas
}

/// ≙ `LoadingScreen` (ctor `sub_474350`, `0x474350`) — ровно то, что он рисует, и ничего больше.
///
/// Поля названы по виджетам оригинала: [`Self::background`] — картинка виджета `background`,
/// [`Self::fill`] — картинка виджета `image` внутри `progress`, [`Self::rect`] — прямоугольник
/// самого `progress` (и `title`), [`Self::value`] — доля, которую последний раз получил
/// `sub_475090`.
pub struct LoadingScreen {
    background: Option<Canvas>,
    background_logical: String,
    fill: Option<Canvas>,
    fill_logical: String,
    /// Шрифт `title`. `None` — файла нет; тогда экран рисует полосу и молчит, ровно как
    /// `FontMgr::Get`, который на промахе отвечает `None` навсегда.
    font: Option<Font>,
    /// `Scripts/progress.txt`, он же коробка строки статуса.
    rect: ProgressRect,
    /// Диапазоны `Scripts/loadprogress.txt` — нужны, чтобы превратить `(фаза, доля)` в позицию.
    ranges: LoadProgressRanges,
    /// `Scripts/Logic/str_res.txt`: ключи `ld_*` резолвятся через него.
    strings: StringTable,
    /// `%s` шаблонов `ld_*` — `LevelName` карты, посчитанный ОДИН раз в прологе.
    level_name: String,
    /// Последняя доля, которую получил приёмник полосы. НЕ зажата: у `sub_46B7C0` зажима нет.
    value: f32,
    /// Текст виджета `title`. Стартово пуст — `vtable+164(0x6820FC)` `[ДИЗ 0x474755]`.
    status: String,
}

impl LoadingScreen {
    /// Собрать экран из шипнутых данных: диапазоны, прямоугольник, случайные картинки, шрифт,
    /// строки и имя уровня.
    ///
    /// Имя уровня берётся у УЖЕ СУЩЕСТВУЮЩЕГО читателя — [`LevelTable`], который сам накладывает
    /// `levels.<level>.LevelName` из `locale2`. Нового читателя здесь заводить нельзя (спека
    /// §1.4). Фолбэк при промахе — `"# <имя карты> #"`, как у `sub_408F40` `[ДИЗ 0x408F40]`.
    ///
    /// # Errors
    /// [`LoadProgressError`], если `Scripts/loadprogress.txt` не читается или в нём нет ключа:
    /// диапазоны — единственное, без чего полосе некуда ехать.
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
            background: load_picture(assets, &background_logical),
            background_logical,
            fill: load_picture(assets, &fill_logical),
            fill_logical,
            font: load_font(assets, TITLE_FONT),
            rect,
            ranges,
            strings,
            level_name,
            value: 0.0,
            status: String::new(),
        })
    }

    /// Тот же экран, собранный из уже готовых частей — для тестов и для вызывающего, который читал
    /// данные сам. Картинок и шрифта у него нет; полоса и текст считаются всё равно.
    #[must_use]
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
        }
    }

    /// Подложить картинки в собранный [`LoadingScreen::from_parts`] экран — тестовый шов, тот же,
    /// каким `UiResources::insert_picture` кормит проверки уровня.
    pub fn set_pictures(&mut self, background: Option<Canvas>, fill: Option<Canvas>) {
        self.background = background;
        self.fill = fill;
    }

    /// Подложить шрифт строки статуса.
    pub fn set_font(&mut self, font: Option<Font>) {
        self.font = font;
    }

    /// **Точка, в которую бьёт загрузчик уровня** — один вызов на каждую эмиссию
    /// `&mut dyn FnMut(LoadStage, f32)`.
    ///
    /// Делает ровно то, что делает плита `sub_41EF70` вокруг каждой фазы: ставит диапазон фазы,
    /// шлёт долю в полосу (`sub_46B7C0` → `sub_475090`) и кладёт в `title` строку `str_res`,
    /// отформатированную именем уровня (`sub_5230E0` + `sprintf`).
    ///
    /// ⛔ Диапазон берётся [`LoadProgressRanges::range`], то есть ВМЕСТЕ с shipped-багом фазы
    /// эффектов: полоса на этом пути дважды едет назад, и это оригинал.
    pub fn on_progress(&mut self, stage: LoadStage, fraction: f32) {
        self.set_status(self.status_for(stage));
        self.set_progress(self.ranges.position(stage, fraction));
    }

    /// U7: вторая половина — путь свежего уровня ([`LogicStage`]). Та же полоса, диапазон
    /// `[0.5, 1.0]` константой в коде (`[ДИЗ 0x50C595/0x50C59D]`, `sub_54F320(0.5, 1.0)`),
    /// доля локальная и remap'ится [`logic_position`]; текст — `str_res` шага, и у ключей
    /// второй половины `%s` нет (`[ДАН]`), так что имя уровня сюда не подставляется — ровно
    /// как `vsprintf` оригинала молча выбрасывает имя существа.
    pub fn on_logic_progress(&mut self, stage: LogicStage, local: f32) {
        if let Some(key) = stage.str_res_key() {
            self.set_status(self.strings.get(key).to_owned());
        }
        self.set_progress(logic_position(local));
    }

    /// Строка статуса фазы: `str_res[ключ]` с подставленным именем уровня.
    ///
    /// Форматирование — обычный `sprintf` с одним `%s` (`sub_40F1D0`, IAT `[0x6811E8]`), не
    /// `format1`-подобная машинка оригинала; у порта обе роли играет
    /// [`crate::logic::str_res::format1`], который на шаблоне без конверсии возвращает его как
    /// есть — ровно как `vsprintf`.
    #[must_use]
    pub fn status_for(&self, stage: LoadStage) -> String {
        format1(self.strings.get(stage.str_res_key()), &self.level_name)
    }

    /// ≙ `sub_475090` (`0x475090`): новая доля полосы. Зажима нет ни здесь, ни у оригинала.
    pub fn set_progress(&mut self, value: f32) {
        self.value = value;
    }

    /// ≙ `sub_474D70` (`0x474D70`): новый текст виджета `title`.
    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    /// ≙ шаг 3 `sub_402990`: «Старт уровня» — ТОЛЬКО текст, полосу не трогает.
    ///
    /// Ключ [`LEVEL_START_KEY`] шлётся через `sub_46B880` напрямую, ни одного вызова сеттера
    /// полосы рядом нет `[ДИЗ]`. Отсюда и отсутствие второго аргумента: у строки нет `%s`.
    pub fn level_start(&mut self) {
        self.status = self.strings.get(LEVEL_START_KEY).to_owned();
    }

    /// Текущая доля полосы.
    #[must_use]
    pub fn value(&self) -> f32 {
        self.value
    }

    /// Текущий текст `title`.
    #[must_use]
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Имя уровня, которым форматируются шаблоны `ld_*`.
    #[must_use]
    pub fn level_name(&self) -> &str {
        &self.level_name
    }

    /// Прямоугольник полосы (он же коробка строки статуса).
    #[must_use]
    pub fn rect(&self) -> ProgressRect {
        self.rect
    }

    /// Какие именно картинки выпали — для логов и тестов розыгрыша.
    #[must_use]
    pub fn pictures(&self) -> (&str, &str) {
        (&self.background_logical, &self.fill_logical)
    }

    /// Абсолютная X правого края заливки — [`fill_width`].
    ///
    /// ⚠️ Имя из спеки говорит «ширина», а функция возвращает КООРДИНАТУ: при доле `0.0` ответ
    /// равен `rect.left`, при `1.0` — `rect.right`. Вычитать `left` второй раз нельзя.
    #[must_use]
    pub fn fill_right(&self) -> i32 {
        fill_width(self.rect, self.value)
    }

    /// Готовый кадр 800×600 — фон, заливка, текст.
    #[must_use]
    pub fn render(&self) -> Canvas {
        let mut canvas = Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT);
        self.render_into(&mut canvas);
        canvas
    }

    /// То же самое поверх чужого холста — сначала `Clear` чёрным, как делает сам оригинал перед
    /// каждым `Present`.
    pub fn render_into(&self, canvas: &mut Canvas) {
        canvas.fill(CLEAR_COLOR);
        if let Some(background) = &self.background {
            // ⛔ Именно `blit_alpha`: у картинки уже проставлен ключ прозрачности, и `blit_opaque`
            // протащил бы голубой в кадр -- он не смотрит альфу.
            canvas.blit_alpha(background, 0, 0);
        }
        if let Some(fill) = &self.fill {
            blit_bar(canvas, fill, self.rect, self.fill_right());
        }
        self.draw_status(canvas);
    }

    /// Строка статуса — движковой машинкой раскладки (`sub_4C0C50` = [`layout_paragraph`]) внутри
    /// прямоугольника полосы.
    ///
    /// ⚠️ **Выравнивание `hcenter|vcenter` — [ВЫВОД ПОРТА].** UNRESOLVED-2 разбора: что кладёт в
    /// текстовый виджет слот `+188` (аргумент `12`) и есть ли у него обрезка/перенос, дизассемблер
    /// не снимал. Порт центрирует, потому что коробка у строки ровно одна строка высотой (17
    /// пикселей) и левый край упёрся бы в край заливки.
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

// ⛔ Собственного семени «по часам» у экрана больше НЕТ. Оно стояло на записи
// «откуда оригинал зовёт `srand`, не снято»; проверка образа показала, что `srand` в импортах
// `kdgame.exe` отсутствует вовсе, то есть `rand()` стартует с единицы и его поток общий на всю
// игру — [`crate::logic::rng::crt_rand`]. Картинка на экране загрузки поэтому зависит от того,
// сколько бросков сделали до неё звук и болтовня, а не от часов.

/// **Шов, ради которого раунд и заводился: блокирующая загрузка с ЖИВЫМ экраном.**
///
/// Порядок ровно тот, что у оригинала, и он весь здесь:
///
/// 1. заглушка [`stand_by_frame`] — один Present ДО начала работы;
/// 2. [`LoadingScreen::open`] — розыгрыш картинок, прямоугольник, шрифт, имя уровня;
/// 3. `load(...)` — ОДИН блокирующий вызов загрузчика, которому отдаётся приёмник: каждая эмиссия
///    двигает полосу, перерисовывает холст и делает Present сама;
/// 4. [`LoadingScreen::level_start`] — последняя надпись «Старт уровня» на том же экране
///    (`sub_402990` шаг 3, спека §1.7: только текст, полосу не трогает).
///
/// ⛔ **Загрузка НЕ режется на кадры, и это доказанный факт, а не экономия.** У оригинала цикла
/// сообщений внутри загрузки нет вовсе: каждый `setProgress`/`setText` сам делает `Clear` →
/// `sub_46B3B0` → `sub_4931C0` (Present), спека §1.9. Поэтому порт берёт путь 1 из §2.D — ручной
/// Present через [`Presenter`], — а не путь 2 (сцена, тикающая загрузчик по кускам): путь 2
/// потребовал бы разрезать загрузчик, то есть переписать поведение ради формы драйвера, а §1.9
/// доказывает, что резать не нужно. Путь 3 (фоновый поток) запрещён отдельно: в загрузчике порта
/// нет ни одного `std::thread` вне тестов.
///
/// `present == None` — законный режим: экран всё равно собирается и всё так же получает каждую
/// эмиссию (так его состояние видно тесту), просто ничего не показывается. Так эта же функция
/// работает в тестах и в примерах, где поверхности нет.
pub fn with_loading_screen<T>(
    assets: &Assets,
    level: &str,
    // ⚠️ Две НЕЗАВИСИМЫЕ элизии, `&mut (dyn Presenter + '_)`, а не `&mut dyn Presenter`. Во втором
    // случае оба времени жизни склеиваются в одно, а `&mut T` инвариантен по `T`: вызывающий,
    // который переодалживает презентер из своего `SceneCtx<'долгий>` на короткий заход, не смог бы
    // сюда его передать вовсе. Ошибка вылезает у КАЖДОГО вызывающего сразу и звучит как «`'1` must
    // outlive `'2`».
    mut present: Option<&mut (dyn Presenter + '_)>,
    load: impl FnOnce(LoadProgressSink<'_>) -> T,
) -> T {
    if let Some(presenter) = present.as_deref_mut() {
        presenter.present(&stand_by_frame(assets));
    }
    let mut screen = match LoadingScreen::open(assets, level) {
        Ok(screen) => Some(screen),
        Err(error) => {
            // Диапазоны -- единственное, без чего полосе некуда ехать. Загрузку это не отменяет:
            // игрок увидит заглушку и получит уровень, а не диагностический экран из-за картинки.
            eprintln!("kdr loading screen: {error}; уровень грузится без полосы");
            None
        }
    };
    let mut canvas = Canvas::new(CANVAS_WIDTH, CANVAS_HEIGHT);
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
                screen.render_into(&mut canvas);
                presenter.present(&canvas);
            }
        };
        load(&mut sink)
    };
    if let Some(screen) = screen.as_mut() {
        screen.level_start();
        if let Some(presenter) = present.as_mut() {
            screen.render_into(&mut canvas);
            presenter.present(&canvas);
        }
    }
    result
}

/// Сцена-держатель уровня, который ЕЩЁ не загружен: показывает [`stand_by_frame`], на втором тике
/// прокручивает [`with_loading_screen`] и уступает место готовой [`GameScene`]. Почему на втором,
/// а не на первом — [`LoadingPhase::Warmup`].
///
/// # Зачем она нужна, если загрузка всё равно блокирующая
///
/// Не затем, чтобы резать загрузку на кадры (§1.9 доказывает, что этого не требуется), а затем,
/// чтобы у загрузки БЫЛА поверхность. Оба пути входа порта запускали загрузчик там, где показывать
/// нечего и некуда:
///
/// * `shell::app::route_scene` зовётся ДО `run_scenes`, то есть до того, как окно вообще создано;
/// * `MenuScene::act` зовётся из `on_event`, куда драйвер поверхность не отдавал.
///
/// Эта сцена сдвигает старт загрузки на один тик вперёд — внутрь цикла, где [`SceneCtx::present`]
/// уже живой. Сам загрузчик как был одним блокирующим вызовом, так и остался: он целиком
/// укладывается в ОДИН [`Scene::tick`].
///
/// Прецедент в порте уже был: `FilmScene::from_sources_deferred` ровно так же откладывает
/// дорогую подготовку уровня до конца роликов.
pub struct LoadingScene {
    assets: Rc<Assets>,
    level: String,
    options: DebugOptions,
    system_config: SystemConfig,
    /// Сейв, из которого грузит эта сцена (`-load`, список слотов
    /// меню, F9). `None` — обычный вход в уровень. Уровень — `header.level` сейва.
    save: Option<crate::logic::saves::SaveData>,
    /// Кадр заглушки, посчитанный один раз: `render` может быть вызван драйвером и до тика.
    stand_by: Canvas,
    /// Что эта сцена сделает на следующем тике — см. [`LoadingPhase`].
    phase: LoadingPhase,
}

/// Три состояния держателя: пропустить кадр, загрузить, больше ничего не делать.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LoadingPhase {
    /// ⚠️ **Пропуск ОДНОГО тика перед стартом загрузки — мера порта, и вот её цена и причина.**
    ///
    /// Драйвер зовёт `tick` из `about_to_wait`, то есть РАНЬШЕ первого `RedrawRequested`. Окно к
    /// этому моменту создано (`resumed`), но AppKit ещё не обязательно вывел его на экран:
    /// `makeKeyAndOrderFront` отрабатывает на следующем проходе цикла. Если начать блокирующую
    /// загрузку прямо там, все Present'ы уйдут в окно, которого игрок ещё не видит, — и задача
    /// «экран должен быть увиден» провалится молча, при полностью зелёном гейте.
    ///
    /// Поэтому первый тик держатель пропускает: драйвер успевает отрисовать и показать
    /// [`stand_by_frame`] штатным путём (`render` → `present`), цикл сообщений один раз
    /// прокручивается, и только следующий тик блокирует процесс загрузкой. Цена — один кадр.
    ///
    /// ⚠️ Проверить это утверждение измерением у координатора не вышло (снимок экрана в среде
    /// агента запрещён политикой macOS), поэтому оно помечено как мера предосторожности, а не как
    /// установленный факт. Убирать её стоит только вместе с живой проверкой глазами.
    Warmup,
    /// Следующий тик прокручивает загрузку целиком.
    Load,
    /// Загрузка отработала. Сторожит тот случай, когда драйвер успел тикнуть сцену ещё раз до
    /// применения `Switch`: второй заход был бы не лишним кадром, а вторым разбором карты.
    Done,
}

impl LoadingScene {
    /// Готовая к постановке в драйвер сцена.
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

    /// Сцена загрузки УРОВНЯ ИЗ СЕЙВА — один и тот же занавес для
    /// всех трёх входов лоада (`-load` на старте, список слотов главного меню, F9).
    /// Тракт загрузки — [`GameScene::load_saved_debug_with_progress`]: обычная сборка
    /// уровня по `header.level` + перезапись кусков из сейва.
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

    /// Какой уровень эта сцена собирается загрузить — для тестов и логов.
    #[must_use]
    pub fn level(&self) -> &str {
        &self.level
    }
}

impl Scene for LoadingScene {
    fn tick(&mut self, _dt: Duration, ctx: &mut SceneCtx) -> SceneCmd {
        match self.phase {
            // Кадр заглушки уходит на экран штатным путём -- см. [`LoadingPhase::Warmup`].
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
        let node = with_loading_screen(
            &self.assets,
            &self.level,
            ctx.present.as_deref_mut(),
            |progress| match &self_save {
                // Лоад из сейва — тот же занавес, другой загрузчик
                // ([`GameScene::load_saved_debug_with_progress`]).
                Some(save) => GameScene::load_saved_node_debug_with_progress(
                    assets,
                    save,
                    &options,
                    &system_config,
                    progress,
                ),
                None => GameScene::load_node_debug_with_progress(
                    assets,
                    &level,
                    &options,
                    &system_config,
                    progress,
                ),
            },
        );
        SceneCmd::Switch(node)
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

/// `LevelName` карты через уже существующий читатель, с фолбэком `sub_408F40`.
fn level_display_name(assets: &Assets, level: &str) -> String {
    LevelTable::load(assets)
        .ok()
        .and_then(|table| {
            table
                .get(level)
                .map(|entry| entry.display_name.clone())
                .filter(|name| !name.is_empty())
        })
        // `sub_408F40` при промахе лукапа собирает `"# <имя карты> #"` `[ДИЗ 0x408F40]`.
        .unwrap_or_else(|| format!("# {level} #"))
}

/// `fonts/<name>.mlf` — тот же путь, что строит `FontMgr::Get` (`sub_4B9130`); арифметику держит
/// [`Assets::font`], а кэшем на одну грань здесь заведовать не за чем.
pub(crate) fn load_font(assets: &Assets, name: &str) -> Option<Font> {
    let path = assets.font(name);
    let bytes = std::fs::read(&path).ok()?;
    Font::parse(&path.display().to_string(), &bytes).ok()
}

/// Заливка полосы: картинка кладётся в левый верхний угол прямоугольника и обрезается по
/// `right` — правому краю, который посчитал [`fill_width`].
///
/// Обрезается и по низу: шипнутая `progress_00.tga` это `601×19`, а прямоугольник — `600×17`, и в
/// оригинале лишнее съедает виджет-обёртка (`image` внутри `progress`).
fn blit_bar(canvas: &mut Canvas, fill: &Canvas, rect: ProgressRect, right: i32) {
    for row in 0..fill.h {
        let y = rect.top + row as i32;
        if y < rect.top || y >= rect.bottom || y < 0 || y >= canvas.h as i32 {
            continue;
        }
        for column in 0..fill.w {
            let x = rect.left + column as i32;
            if x >= right || x >= rect.right || x < 0 || x >= canvas.w as i32 {
                continue;
            }
            let source = fill.get(column, row);
            let blended = skin_ui::raster::over(source, canvas.get(x as u32, y as u32));
            canvas.px[(y as u32 * canvas.w + x as u32) as usize] = blended;
        }
    }
}

/// ≙ `sub_4B9F50` над растром: пройти строки абзаца и положить каждый глиф.
///
/// Тот же вертикальный обход, что у `UiBuilder::paragraph`, вместе с обоими сторожами оригинала:
/// строка, чей верх дошёл до низа коробки, ЗАКАНЧИВАЕТ абзац, а строка выше верха пропускается, но
/// `y` всё равно двигает. Разделяющий пробел рисует сам обход — в словах строки его нет.
///
/// `scroll` — сдвиг первой строки по вертикали, ноль для всех, кроме прокручиваемого текстбокса.
/// В оригинале это отдельная функция обхода (`sub_4BE270`, `0x4BE270`), у которой первая строка
/// начинается с `y = scroll + paragraph.y_offset`, а оба сторожа — те же самые `[ВЫВ по
/// псевдокоду sub_4BE270: `v8 = a3 + a6[7]`, `if (v8 >= a5) break`, `if (v8 + lh > 0)`]`.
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

/// ≙ `sub_4B9580` (`0x4B9580`): положить один глиф и ответить, где начинается следующий.
///
/// Перо двигается на СУММУ трёх метрик независимо от того, нарисовалось ли что-нибудь.
/// Байт атласа — это покрытие: `sub_4B9B00` разворачивает его как `0x01010101 * b`, то есть в
/// альфу тоже, поэтому здесь он и становится альфой пикселя, а RGB берётся из цвета.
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
        let left = box_x + pen + glyph.left;
        let top = box_y + y;
        for row in 0..glyph.height {
            let ty = top + row;
            if ty < 0 || ty >= canvas.h as i32 {
                continue;
            }
            for column in 0..glyph.width {
                let tx = left + column;
                if tx < 0 || tx >= canvas.w as i32 {
                    continue;
                }
                let (sx, sy) = (glyph.x + column, glyph.y + row);
                if sx < 0
                    || sy < 0
                    || sx >= font.atlas_width as i32
                    || sy >= font.atlas_height as i32
                {
                    continue;
                }
                let coverage = font.atlas[(sy as u32 * font.atlas_width + sx as u32) as usize];
                if coverage == 0 {
                    continue;
                }
                let source = (u32::from(coverage) << 24) | (color & 0x00FF_FFFF);
                let blended = skin_ui::raster::over(source, canvas.get(tx as u32, ty as u32));
                canvas.px[(ty as u32 * canvas.w + tx as u32) as usize] = blended;
            }
        }
    }
    pen + glyph.advance()
}
