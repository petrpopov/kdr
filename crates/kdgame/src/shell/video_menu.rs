//! `VideoMenuImp` — список просмотренных роликов внутри формы `VideoMenu`.
//!
//! Разбор — `docs/audit/recon-b5-video-credits-tip.md`, спека — раунд 12, задача B.
//! Таблица роликов и фильтр по маске живут отдельно, в [`crate::logic::movies`]: этот модуль —
//! ВИД (геометрия, картинки, попадания, кнопки), а не данные.
//!
//! # `VideoMenu` — не плеер, а подложка с ДОЧЕРНИМ диалогом
//!
//! `[ДИЗ]` Конструктор формы `sub_4758F0` (`0x4758F0`) заводит имя `"VideoMenu"`, кладёт в `+22`
//! свежий `sub_4759D0(operator new(0x8C))` — это и есть `VideoMenuImp`, 140 байт — и вкладывает
//! его тем же швом `sub_45CDC0(this, child, 5)`, которым `OptionsMenu` вкладывает `OptionsScreen`.
//! Своего кода у класса `VideoMenu` нет вовсе: 43 слота, единственный override — деструктор
//! `sub_4762B0`. ⇒ порт повторяет узор B2 (`options`/`parked_options` в
//! [`crate::shell::scenes::MenuScene`]), а не изобретает новый.
//!
//! `[ДАН]` `Scripts/interface/VideoMenuImp.txt` — рамка `0,0,471,420` на `OptionsScreen/frame.tga`,
//! подложка списка `slots` (`53,77,415,365`, `save.tga`), образец строки `slot`
//! (`66,87,396,114`), подсветка `selection` (та же коробка, `selection.tga`) и пара кнопок
//! `ok` (`118,378,209,416`) / `cancel` (`265,378,357,416`) — на картинках и звуках экрана настроек.
//!
//! # Восемь строк, из них подписаны только просмотренные
//!
//! `[ДИЗ]` Цикл конструктора `sub_4759D0` крутится `while (edi < 0xC0)` шагом `0x18`
//! (`0x475C8B..0x475C94`) — **ровно восемь строк-виджетов создаются ВСЕГДА**, сколько бы записей ни
//! отобрал `sub_40C790`. Текст ставится только там, где `count > index` (`0x475BFC cmp eax,
//! [ebp-0x2c] / jbe`), и берётся из `sub_5230E0` по ключу записи. ⇒ при `game.movies == 0` на
//! экране восемь пустых строк, а не пустой прямоугольник, и это устройство оригинала.
//!
//! Геометрия строки `i` `[ДИЗ]`:
//!
//! ```text
//! 0x00475bc5  add eax, -3            ; правый край строки  = slot.right - 3
//! 0x00475bcf  add eax, 5             ; левый край строки   = slot.left  + 5
//! 0x00475bdf  call [eax + 0xbc] <- 8 ; выравнивание = 8 = Align::VCENTER
//! 0x00475c40  sub edi, [ebp - 0x58]  ; шаг = bottom - top ...
//! 0x00475c46  add edi, 5             ; ... + 5
//! ```
//!
//! ⇒ шаг между строками `27 + 5 = 32` пикселя, коробка текста `(71, 87+32i, 393, 114+32i)`.
//! Подсветка возвращает отступы назад: `sub_477510` строит её как `(row.left − 5, row.top,
//! row.right + 3, row.bottom)` `[ДИЗ 0x4763E0 call site]`, то есть ровно `(66, 87+32i, 396,
//! 114+32i)` — и шипнутая `selection.tga` имеет размер `330×27`, точно эту коробку `[ДАН]`.
//!
//! # Шрифт и цвет — литерал, который Hex-Rays показал строкой
//!
//! `[ДИЗ]` `0x00475ba7 push 0x69b1af` / `0x00475bae push 0x687dd8` / `call [eax+0xa0]` — это
//! `Text::setFont(name, color)` (`sub_487050`: `str = a2; *(this+33) = a3`). Первый аргумент —
//! `"msg_s"`, второй — **целое `0x69B1AF`**, цвет. Hex-Rays напечатал его как `"led."`, потому что
//! число случайно попадает внутрь строки `'CD3duContext::UpdateFrame - Blt failed.'` по `0x69B18C`;
//! у соседних вызовов того же слота во втором аргументе стоят обычные числа (`("oskar", 56576)`,
//! `("mila_s", 16768375)`, `("tip", 65280)`) `[ДАН: греп корпуса по `+ 160))`]`. ⇒ цвет строк
//! списка — `0x69B1AF`.
//!
//! # Что делают кнопки и клавиши
//!
//! `[ДИЗ]` `sub_476D50` (слот 41, `onWidget`):
//! * `"ok"` → если `selected < count`, играть ролик по ВТОРОЙ строке записи (`+12`), то есть по
//!   имени `.bik` из таблицы кода: `sub_46AF10(c_str(entry + 12))`. Если `selected >= count` —
//!   не делать НИЧЕГО (и это же ответ на «нажали ОК при пустом списке»);
//! * `"cancel"` → `observer->slot1()`, а `VideoMenu::VMIObserver::slot1` (`sub_476E30`) — это
//!   `form->slot7()->slot12(form)`, тот же «форма закончилась», который `sub_479E10` безусловно
//!   уводит на `MainMenu`.
//!
//! `[ДИЗ]` `sub_476E90` (слот 34, клавиатура; `Dialog` по умолчанию держит здесь `sub_45CF30`, так
//! что это СВОЙ обработчик диалога, а не унаследованный):
//!
//! | инструкция | байт | ← база `0x70DB88` | клавиша | действие |
//! |---|---|---|---|---|
//! | `0x476E96 cmp [eax+0x1C8]` | `0x70DC50` | `0xC8` | ↑ | `sel -= 1`, если `sel > 0` |
//! | `0x476EBB cmp [eax+0x1D0]` | `0x70DC58` | `0xD0` | ↓ | `sel += 1`, если `sel < 7` |
//! | `0x476EE1 cmp [eax+0x101]` | `0x70DB89` | `0x01` | Esc | закрыть через наблюдателя |
//! | `0x476EFC cmp [eax+0x11C]` | `0x70DBA4` | `0x1C` | Enter | `sub_4774C0` = играть |
//! | `0x476F05 cmp [eax+0x19C]` | `0x70DC24` | `0x9C` | Enter (цифр.) | то же |
//!
//! Три нижних адреса совпадают с уже доказанной таблицей проекта
//! байт в байт — именно они закрепляют базу `a2 + 0x100 =
//! 0x70DB88`, из которой два верхних читаются как `DIK_UP`/`DIK_DOWN`.
//!
//! ⚠️ Это НЕ противоречит записи в [`crate::shell::scenes`] о том, что на `VideoMenu` клавиатура
//! молчит: там речь о слоте 37 (покадровый тик) самой ФОРМЫ, здесь — о слоте 34 ДОЧЕРНЕГО диалога.
//! Слоты разные, и `VideoMenuImp` переопределяет свой, а `OptionsScreen` — нет.
//!
//! ⛔ **Границу `< 7` не «чинить».** Оригинал упирает выбор в СЕДЬМУЮ строку, а не в последнюю
//! заполненную (`0x476ECA cmp eax, 7 / jge`), поэтому выбор спокойно уезжает на пустые строки, и
//! `ok` там просто ничего не делает.
//!
//! # Мышь: `0x70DA78` — это ДВОЙНОЙ КЛИК ЛКМ (было UNRESOLVED, закрыто 2026-08-16)
//!
//! `[ДИЗ]` Слот 33 (`sub_476F20`, мышь) делает две вещи: по `*(a2+20)` — попасть в строку и
//! выбрать её (`sub_476F90`), по `*(a2+56)` — сыграть выбранное. При `a2 = 0x70DA40` это
//! `0x70DA54` и `0x70DA78`.
//!
//! Второй адрес разобран: `0x70DA78` — **флаг двойного клика ЛЕВОЙ кнопки**, который `CMouse`
//! считает сама (`sub_4AD130`, `case 12` = `DIMOFS_BUTTON0`; окно — `GetDoubleClickTime()` из
//! конструктора `sub_4ACF00`, допуск — 2 пикселя по каждой оси). Полный разбор снимка мыши,
//! включая соседей `0x70DA7C`/`0x70DA80` (двойной клик ПКМ/СКМ) — в [`crate::shell::double_click`].
//! Совпадает и с `sub_4654D0`: он раздаёт `0x70DA78` кодом `3`, `0x70DA58` (отпускание ЛКМ) —
//! кодом `1`, `0x70DA7C` (двойной клик ПКМ) — кодом `4` `[ДИЗ 0x4655E2/0x465603/0x465624]`, то
//! есть тройка кодов «клик / двойной клик ЛКМ / двойной клик ПКМ», а не три разные кнопки.
//!
//! ⇒ короткий путь «сыграть мышью, минуя `ОК`» в порте ЕСТЬ и реализован в
//! [`VideoMenuImpView::on_mouse_down`].

use crate::core::menu::{Screen, WidgetKind};
use crate::logic::movies::{watched, Movie, MOVIES};
use crate::logic::str_res::StringTable;
use crate::model::font::Font;
use crate::model::text::{layout_paragraph, HAlign, Paragraph, VAlign};
use crate::shell::assets::Assets;
use crate::shell::loading_screen::{draw_paragraph, load_font};
use crate::shell::scenes::{
    widget_mouse_sounds, widget_release_sound, WidgetSoundPlayer, WidgetSounds,
};
use skin_ui::raster::Canvas;
use skin_ui::widget::{Hotspot, HotspotImages, HotspotSounds, Rect};

/// Логический холст меню (`sub_46BCE0` прибивает 800×600) — тот же, что у соседнего диалога.
const SCREEN_WIDTH: i32 = 800;
const SCREEN_HEIGHT: i32 = 600;

/// Число строк-виджетов, которые конструктор заводит ВСЕГДА `[ДИЗ 0x475C94 cmp edi, 0xC0]`.
pub const ROWS: usize = 8;

/// Шрифт строк списка `[ДИЗ 0x475BAE push 0x687DD8 = 'msg_s']`.
const ROW_FONT: &str = "msg_s";

/// Цвет строк списка `[ДИЗ 0x475BA7 push 0x69B1AF]` — см. док модуля о том, почему Hex-Rays
/// показал его строкой `"led."`.
pub const ROW_COLOR: u32 = 0x0069_B1AF;

/// Что событие просит сделать хозяина диалога.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoOutcome {
    /// На экране ничего не изменилось.
    Idle,
    /// Что-то сдвинулось — перерисовать.
    Redraw,
    /// Диалог закончился ≙ `observer->slot1()` → `MenuMgr::closeForm(VideoMenu)`, а `sub_479E10`
    /// уводит это на `MainMenu`.
    Close,
    /// Играть ролик: имя `.bik` из ВТОРОЙ строки записи таблицы.
    Play(String),
}

/// Кнопка диалога вместе со своим именем из таблицы.
struct ButtonView {
    name: &'static str,
    hotspot: Hotspot<()>,
    /// W2: слоты звука кнопки ≙ `WidgetSoundMgr` (шипнутый лист несёт только
    /// `button_sound_pushed`: `options_button_ok`/`options_button_cancel`).
    sounds: WidgetSounds,
}

/// Имена кнопок `VideoMenuImp.txt` в порядке таблицы.
const BUTTON_NAMES: [&str; 2] = ["ok", "cancel"];

/// Диалог списка роликов: геометрия, картинки, выбор.
pub struct VideoMenuImpView {
    /// Левый верхний угол листа в холсте ≙ центрирование `sub_45CAF0`.
    offset: (i32, i32),
    /// Собственный размер листа (`471×420`), чтобы [`Self::layout`] мог переехать.
    sheet: (i32, i32),
    frame: Option<Canvas>,
    /// Подложка списка (`slots`, `save.tga`) и её угол в экранных координатах.
    slots: Option<(Canvas, i32, i32)>,
    selection: Option<Canvas>,
    /// Коробки текста строк, в экранных координатах: по ним же идёт попадание мыши
    /// (`sub_476F90` тестирует регион самой строки, а не подсветки).
    rows: [Rect; ROWS],
    /// Коробки подсветки: строка, расширенная назад на `−5`/`+3`.
    highlights: [Rect; ROWS],
    /// Индексы [`MOVIES`], отобранные маской, в порядке таблицы ≙ плотный вектор `+21..+22`.
    entries: Vec<usize>,
    /// Подписи отобранных строк, уже разрешённые через `str_res.txt` ≙ `sub_5230E0`.
    labels: Vec<String>,
    /// ≙ `VideoMenuImp+0x88`. Конструктор ставит `0` (`0x4759D0`: `*(this + 34) = 0`).
    selected: usize,
    buttons: Vec<ButtonView>,
    font: Option<Font>,
    /// Разложенные подписи — по одной на ЗАПОЛНЕННУЮ строку.
    paragraphs: Vec<Paragraph>,
    /// W2 ≙ `WidgetSoundMgr::Player`: звуки кнопок этого диалога.
    widget_sounds: WidgetSoundPlayer,
}

impl VideoMenuImpView {
    /// Прочитать `VideoMenuImp.txt`, отобрать записи по маске и разложить подписи.
    ///
    /// `None`, если таблицы нет или она не разбирается — тогда хозяин просто не показывает диалога,
    /// как выглядит установка без пакета данных. Так же поступает и соседний
    /// [`crate::shell::options_screen::OptionsScreenView::open`].
    ///
    /// `mask` — значение ключа `game.movies` (см. [`crate::logic::movies::MOVIES_KEY`]).
    #[must_use]
    pub fn open(assets: &Assets, strings: &StringTable, mask: i64) -> Option<VideoMenuImpView> {
        let screen = load_screen(assets, "VideoMenuImp")?;
        let sheet_width = screen.region.x1 - screen.region.x0;
        let sheet_height = screen.region.y1 - screen.region.y0;
        let offset = (
            (SCREEN_WIDTH - sheet_width) / 2,
            (SCREEN_HEIGHT - sheet_height) / 2,
        );

        let frame = screen
            .background
            .as_deref()
            .and_then(|rel| load_tga(assets, rel));

        let slots = screen
            .widgets
            .iter()
            .find(|w| w.name == "slots")
            .and_then(|w| {
                let WidgetKind::Image { image } = &w.kind else {
                    return None;
                };
                let canvas = load_tga(assets, image)?;
                Some((canvas, w.region.x0 + offset.0, w.region.y0 + offset.1))
            });

        let selection = screen
            .widgets
            .iter()
            .find(|w| w.name == "selection")
            .and_then(|w| match &w.kind {
                WidgetKind::Image { image } => load_tga(assets, image),
                _ => None,
            });

        // Образец строки: коробка `slot` из таблицы. Шаг и отступы -- из конструктора, см. док
        // модуля; ни одно из четырёх чисел не выбрано порт-ом.
        let slot = screen.widgets.iter().find(|w| w.name == "slot")?;
        let (left, top, right, bottom) = (
            slot.region.x0,
            slot.region.y0,
            slot.region.x1,
            slot.region.y1,
        );
        let step = bottom - top + 5;
        let mut rows = [Rect::new(0, 0, 0, 0); ROWS];
        let mut highlights = [Rect::new(0, 0, 0, 0); ROWS];
        for (index, (row, highlight)) in rows.iter_mut().zip(highlights.iter_mut()).enumerate() {
            let dy = step * i32::try_from(index).unwrap_or(0) + offset.1;
            *row = Rect::new(
                left + 5 + offset.0,
                top + dy,
                right - 3 + offset.0,
                bottom + dy,
            );
            *highlight = Rect::new(left + offset.0, top + dy, right + offset.0, bottom + dy);
        }

        let mut buttons = Vec::new();
        for name in BUTTON_NAMES {
            let Some(widget) = screen.widgets.iter().find(|w| w.name == name) else {
                continue;
            };
            let WidgetKind::Button { images, sounds } = &widget.kind else {
                continue;
            };
            buttons.push(ButtonView {
                name,
                hotspot: Hotspot::new(
                    Rect::new(
                        widget.region.x0 + offset.0,
                        widget.region.y0 + offset.1,
                        widget.region.x1 + offset.0,
                        widget.region.y1 + offset.1,
                    ),
                    HotspotImages {
                        normal: load_tga(assets, &images[0]),
                        selected: load_tga(assets, &images[1]),
                        pressed: load_tga(assets, &images[2]),
                        disabled: None,
                    },
                    // skin_ui's wav-path contract stays unused (W2): звуки кнопок — имена
                    // блоков .seng, их играет `WidgetSoundPlayer` через muffle.
                    HotspotSounds::default(),
                    (),
                ),
                sounds: WidgetSounds::from_columns(sounds),
            });
        }

        let entries = watched(mask);
        let labels: Vec<String> = entries
            .iter()
            .map(|&index| strings.get(MOVIES[index].key).to_owned())
            .collect();

        let mut view = VideoMenuImpView {
            offset,
            sheet: (sheet_width, sheet_height),
            frame,
            slots,
            selection,
            rows,
            highlights,
            entries,
            labels,
            selected: 0,
            buttons,
            font: load_font(assets, ROW_FONT),
            paragraphs: Vec::new(),
            widget_sounds: WidgetSoundPlayer::default(),
        };
        view.lay_out();
        Some(view)
    }

    /// Разложить подписи по коробкам строк. Выравнивание `8` = только `VCENTER`, значит по
    /// горизонтали — влево `[ДИЗ 0x475BDF push 8 -> слот 47]`.
    fn lay_out(&mut self) {
        self.paragraphs.clear();
        let Some(font) = self.font.as_ref() else {
            return;
        };
        let box_width = (self.rows[0].r - self.rows[0].l).max(0) as u32;
        let box_height = (self.rows[0].b - self.rows[0].t).max(0) as u32;
        for label in &self.labels {
            let bytes: Vec<u8> = label
                .chars()
                .filter_map(mll_core::text::encode_cp1251)
                .collect();
            self.paragraphs.push(layout_paragraph(
                font,
                &bytes,
                HAlign::Left,
                VAlign::VCenter,
                box_width,
                box_height,
                0,
            ));
        }
    }

    /// Пере-центрировать лист под новый размер холста — та же дешёвая правка прямоугольников, что
    /// у [`crate::shell::options_screen::OptionsScreenView::layout`].
    pub fn layout(&mut self, width: i32, height: i32) {
        let offset = ((width - self.sheet.0) / 2, (height - self.sheet.1) / 2);
        if offset == self.offset {
            return;
        }
        let (dx, dy) = (offset.0 - self.offset.0, offset.1 - self.offset.1);
        for button in &mut self.buttons {
            button.hotspot.rect = shift(button.hotspot.rect, dx, dy);
        }
        for row in &mut self.rows {
            *row = shift(*row, dx, dy);
        }
        for highlight in &mut self.highlights {
            *highlight = shift(*highlight, dx, dy);
        }
        if let Some((_, x, y)) = self.slots.as_mut() {
            *x += dx;
            *y += dy;
        }
        self.offset = offset;
    }

    /// Сколько строк подписано — ≙ `(this[22] − this[21]) / 24`.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Индексы [`MOVIES`], попавшие в список.
    #[must_use]
    pub fn entries(&self) -> &[usize] {
        &self.entries
    }

    /// Подписи строк в порядке экрана.
    #[must_use]
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// ≙ `VideoMenuImp+0x88`.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Запись под выбором — `None`, когда выбор стоит на пустой строке.
    #[must_use]
    pub fn selected_movie(&self) -> Option<&'static Movie> {
        self.entries.get(self.selected).map(|&index| &MOVIES[index])
    }

    /// ≙ `sub_4774C0` и ветка `"ok"` у `sub_476D50` — одна и та же проверка `selected < count`.
    fn play(&self) -> VideoOutcome {
        match self.selected_movie() {
            Some(movie) => VideoOutcome::Play(movie.file.to_owned()),
            None => VideoOutcome::Idle,
        }
    }

    /// Движение мыши: подсветка кнопок. `down` — держится ли ЛКМ прямо сейчас.
    ///
    /// ⛔ `down` здесь не для удобства: `Hotspot::on_mouse` пересчитывает состояние из
    /// `(inside, down)`, и движение, соврашее «кнопка отпущена», роняет нажатую кнопку обратно в
    /// `Hover`, после чего отпускание не срабатывает вовсе. Ровно этим весь порт однажды остался
    /// без единой рабочей кнопки меню.
    pub fn on_mouse_move(&mut self, x: i32, y: i32, down: bool) -> VideoOutcome {
        let mut redraw = false;
        for button in &mut self.buttons {
            let previous = button.hotspot.state;
            let inside = button.hotspot.rect.contains(x, y);
            redraw |= button.hotspot.on_mouse(x, y, down).redraw;
            // W2 ≙ веткам A/B `sub_4BD3E0` и уходу `sub_4BD5F0` (маппинг — у `scenes`).
            for name in widget_mouse_sounds(&button.sounds, previous, inside, down) {
                self.widget_sounds.play(name);
            }
        }
        if redraw {
            VideoOutcome::Redraw
        } else {
            VideoOutcome::Idle
        }
    }

    /// Нажатие ЛКМ ≙ слот 33 `sub_476F20` целиком — оба его `if`, в том же порядке.
    ///
    /// `[ДИЗ 0x476F20]` вся функция это:
    ///
    /// ```text
    /// if ( *(a2 + 20) != 0 )                       ; 0x70DA54 -- счётчик нажатий ЛКМ
    ///     sub_476F90();                            ; выбрать строку под курсором
    /// if ( *(a2 + 56) != 0                         ; 0x70DA78 -- ДВОЙНОЙ КЛИК ЛКМ
    ///   && *(this + 34) < (*(this + 22) - *(this + 21)) / 24 )   ; selected < count
    /// {
    ///     sub_4028F0();                            ; поднять видеоподсистему
    ///     sub_46AF10(c_str(record[selected] + 12)); ; играть
    /// }
    /// ```
    ///
    /// ⇒ `double_click` — это и есть `0x70DA78`; чем он взводится, разобрано в
    /// [`crate::shell::double_click`] (`CMouse::sub_4AD130`, `case 12`).
    ///
    /// ⛔ **Второй `if` НЕ проверяет, где курсор.** Двойной клик по кнопке, по подложке, по пустому
    /// месту листа — везде играет ВЫБРАННУЮ строку, потому что попадание тестирует только первый
    /// `if`. Это устройство оригинала, а не упрощение порта; «играть только по двойному клику в
    /// строку» было бы правдоподобной выдумкой.
    ///
    /// ⚠️ **[ВЫВОД ПОРТА]** — что строка выбирается именно НА НАЖАТИИ. `0x70DA54` — счётчик
    /// нажатий (`++` в ветке `v64 & 0x80` у `case 12` `[ДИЗ sub_4AD130]`), так что фронт тут
    /// нажатие; но снимок читается раз в кадр, и на медленном кадре в нём окажутся сразу и
    /// нажатие, и отпускание. Наблюдаемой разницы это не даёт.
    ///
    /// ⛔ Проверяются ВСЕ восемь строк, а не только подписанные: `sub_476F90` крутит цикл
    /// `while (v7 < 8)` независимо от числа записей `[ДИЗ]`, так что щелчок по пустой строке
    /// переставляет выбор туда — и `ok` после этого молчит. Двойной клик по пустой строке молчит
    /// ровно по той же причине: `selected < count` не выполнено.
    pub fn on_mouse_down(&mut self, x: i32, y: i32, double_click: bool) -> VideoOutcome {
        // ≙ первый `if`: попадание в строку.
        let mut redraw = false;
        if let Some(index) = self.hit_row(x, y) {
            self.selected = index;
            redraw = true;
        } else {
            for button in &mut self.buttons {
                let previous = button.hotspot.state;
                let inside = button.hotspot.rect.contains(x, y);
                let effects = button.hotspot.on_mouse(x, y, true);
                redraw |= effects.redraw;
                for name in widget_mouse_sounds(&button.sounds, previous, inside, true) {
                    self.widget_sounds.play(name);
                }
            }
        }
        // ≙ второй `if`: он идёт ПОСЛЕ выбора, поэтому двойной клик по строке играет ту строку,
        // на которую только что переехал выбор, а не ту, что была выбрана до него.
        if double_click {
            if let VideoOutcome::Play(file) = self.play() {
                return VideoOutcome::Play(file);
            }
        }
        if redraw {
            VideoOutcome::Redraw
        } else {
            VideoOutcome::Idle
        }
    }

    /// Отпускание: срабатывает не более одной кнопки ≙ `sub_476D50`.
    pub fn on_mouse_up(&mut self, x: i32, y: i32) -> VideoOutcome {
        let mut fired: Option<&'static str> = None;
        let mut redraw = false;
        for button in &mut self.buttons {
            let before = button.hotspot.state;
            let effects = button.hotspot.on_release(x, y);
            redraw |= button.hotspot.state != before;
            if effects.play_click {
                // W2 ≙ ветка C `sub_4BD3E0`: клик играет слот normal (у шипнутого листа
                // колонка пуста — тишина, это данные).
                if let Some(name) = widget_release_sound(&button.sounds, true) {
                    self.widget_sounds.play(name);
                }
            }
            if effects.fire {
                fired = Some(button.name);
            }
        }
        match fired {
            Some("ok") => self.play(),
            Some("cancel") => VideoOutcome::Close,
            _ if redraw => VideoOutcome::Redraw,
            _ => VideoOutcome::Idle,
        }
    }

    /// Окно потеряло фокус с зажатой кнопкой: дать кнопкам выйти из нажатой картинки.
    pub fn on_focus_lost(&mut self, x: i32, y: i32) -> VideoOutcome {
        self.on_mouse_move(x, y, false)
    }

    /// W2, диагностический шов: последние блоки `interface.seng`, запущенные кнопками
    /// диалога, в порядке запуска — тот же договор, что у `GameScene::debug_ui_log` (W1).
    #[must_use]
    pub fn debug_widget_sounds_log(&self) -> &[String] {
        self.widget_sounds.played_log()
    }

    /// ≙ `sub_476E90` (слот 34) — пять клавиш и ни одной больше. Таблица адресов — в доке модуля.
    ///
    /// Порядок ветвлений сохранён: ↑ проверяется первой, и клавиша, чьё условие сработало, гасит
    /// остальные.
    pub fn on_key(&mut self, code: winit::keyboard::KeyCode) -> VideoOutcome {
        use winit::keyboard::KeyCode;
        match code {
            KeyCode::ArrowUp => {
                if self.selected > 0 {
                    self.selected -= 1;
                    VideoOutcome::Redraw
                } else {
                    VideoOutcome::Idle
                }
            }
            // ⛔ Граница — СЕДЬМАЯ строка, а не последняя подписанная: `0x476ECA cmp eax, 7 / jge`.
            KeyCode::ArrowDown => {
                if self.selected < ROWS - 1 {
                    self.selected += 1;
                    VideoOutcome::Redraw
                } else {
                    VideoOutcome::Idle
                }
            }
            KeyCode::Escape => VideoOutcome::Close,
            KeyCode::Enter | KeyCode::NumpadEnter => self.play(),
            _ => VideoOutcome::Idle,
        }
    }

    /// Экранная коробка строки `index` — для теста [`crate::shell::scenes`], который гоняет этот
    /// диалог СНАРУЖИ, событиями `MenuScene`, и иначе не может прицелиться в строку ничем, кроме
    /// пары захардкоженных пикселей. Ровно тот же приём, что у
    /// [`crate::shell::options_screen::OptionsScreenView::control_rect`].
    #[cfg(test)]
    pub(crate) fn row_rect(&self, index: usize) -> Option<Rect> {
        self.rows.get(index).copied()
    }

    /// Какая строка под курсором.
    fn hit_row(&self, x: i32, y: i32) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| x >= row.l && x < row.r && y >= row.t && y < row.b)
    }

    /// Положить кадр: рамка, подложка списка, подсветка, подписи, кнопки.
    pub fn render(&self, canvas: &mut Canvas) {
        if let Some(frame) = &self.frame {
            canvas.blit_alpha(frame, self.offset.0, self.offset.1);
        }
        if let Some((image, x, y)) = &self.slots {
            canvas.blit_alpha(image, *x, *y);
        }
        if let Some(image) = &self.selection {
            let highlight = self.highlights[self.selected.min(ROWS - 1)];
            canvas.blit_alpha(image, highlight.l, highlight.t);
        }
        if let Some(font) = self.font.as_ref() {
            for (index, paragraph) in self.paragraphs.iter().enumerate() {
                let row = self.rows[index];
                draw_paragraph(
                    canvas,
                    font,
                    paragraph,
                    row.l,
                    row.t,
                    row.b - row.t,
                    0,
                    ROW_COLOR,
                );
            }
        }
        for button in &self.buttons {
            if let Some(image) = button.hotspot.image() {
                canvas.blit_alpha(image, button.hotspot.rect.l, button.hotspot.rect.t);
            }
        }
    }
}

fn shift(rect: Rect, dx: i32, dy: i32) -> Rect {
    Rect::new(rect.l + dx, rect.t + dy, rect.r + dx, rect.b + dy)
}

fn load_screen(assets: &Assets, name: &str) -> Option<Screen> {
    let bytes = std::fs::read(assets.screen_file(name)).ok()?;
    Screen::parse_bytes(&format!("{name}.txt"), &bytes).ok()
}

/// ⛔ `decode_picture`, а не сырой `decode`: картинки этого диалога — те же 2D-картинки движка с
/// ключом прозрачности, и без него рамка приезжает обведённой голубым.
fn load_tga(assets: &Assets, rel: &str) -> Option<Canvas> {
    skin_ui::tga::decode_picture(&std::fs::read(assets.asset(rel)).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped_game_dir() -> Option<std::path::PathBuf> {
        let base = crate::test_support::paths::game_dir();
        base.exists().then_some(base)
    }

    fn open(mask: i64) -> Option<VideoMenuImpView> {
        let base = shipped_game_dir()?;
        let assets = Assets::new(base.clone());
        let strings = std::fs::read(assets.asset("scripts/logic/str_res.txt"))
            .ok()
            .and_then(|bytes| StringTable::parse("str_res.txt", &bytes).ok())
            .expect("шипнутый str_res.txt должен читаться");
        Some(
            VideoMenuImpView::open(&assets, &strings, mask)
                .expect("шипнутый VideoMenuImp.txt должен собирать диалог"),
        )
    }

    /// Приёмка спеки, ТОЧНЫЕ индексы: при `game.movies == 0` список пуст, при `0b101` в нём
    /// ровно две записи, и это записи 0 и 2 — `pub_logo` и `intro`. Ожидаемое взято из таблицы
    /// оригинала, не из вызова фильтра.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_mask_decides_which_rows_carry_a_caption() {
        let Some(empty) = open(0) else {
            eprintln!("skip: шипнутое дерево не смонтировано");
            return;
        };
        assert_eq!(empty.len(), 0);
        assert!(empty.labels().is_empty());
        assert_eq!(empty.selected_movie(), None);

        let two = open(0b101).expect("дерево на месте");
        assert_eq!(two.entries(), &[0, 2]);
        assert_eq!(two.len(), 2);
        assert_eq!(
            two.labels(),
            &["Paradise Team Лого".to_owned(), "Интро".to_owned()]
        );
        assert_eq!(two.selected_movie().map(|m| m.file), Some("pub_logo.bik"));

        let all = open(255).expect("дерево на месте");
        assert_eq!(all.len(), 8);
        assert_eq!(all.labels()[7], "Супер Финал");
    }

    /// Восемь строк ВСЕГДА, и их коробки — ровно те, что считает конструктор оригинала:
    /// шаг 32, текст `(71, 87+32i, 393, 114+32i)`, подсветка `(66, …, 396, …)`.
    /// Числа — из шипнутой таблицы плюс дизассемблер, а не из кода порта.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_eight_row_boxes_match_the_constructors_arithmetic() {
        let Some(view) = open(0) else {
            eprintln!("skip: шипнутое дерево не смонтировано");
            return;
        };
        // Лист 471×420 в холсте 800×600.
        let (dx, dy) = ((800 - 471) / 2, (600 - 420) / 2);
        assert_eq!((dx, dy), (164, 90));
        assert_eq!(view.rows.len(), 8);
        for index in 0..ROWS {
            let top = 87 + 32 * index as i32;
            assert_eq!(
                (
                    view.rows[index].l,
                    view.rows[index].t,
                    view.rows[index].r,
                    view.rows[index].b
                ),
                (71 + dx, top + dy, 393 + dx, top + 27 + dy),
                "строка {index}"
            );
            assert_eq!(
                (view.highlights[index].l, view.highlights[index].r),
                (66 + dx, 396 + dx),
                "подсветка {index}"
            );
        }
    }

    /// Клавиатура ≙ `sub_476E90`: ↑/↓ ходят по ВОСЬМИ строкам, обе границы точные, Esc закрывает,
    /// Enter играет. Мутанту, который упрёт ↓ в число записей, тут не выжить.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_arrows_walk_all_eight_rows_and_stop_at_seven() {
        use winit::keyboard::KeyCode;
        let Some(mut view) = open(0b101) else {
            eprintln!("skip: шипнутое дерево не смонтировано");
            return;
        };
        assert_eq!(view.selected(), 0);
        // Верхняя граница: на нулевой строке ↑ не двигает ничего.
        assert_eq!(view.on_key(KeyCode::ArrowUp), VideoOutcome::Idle);
        assert_eq!(view.selected(), 0);
        // ↓ уходит ЗА пределы двух заполненных строк -- так делает оригинал.
        for expected in 1..=7 {
            assert_eq!(view.on_key(KeyCode::ArrowDown), VideoOutcome::Redraw);
            assert_eq!(view.selected(), expected);
        }
        assert_eq!(view.on_key(KeyCode::ArrowDown), VideoOutcome::Idle);
        assert_eq!(view.selected(), 7);
        // На пустой строке Enter молчит -- `selected < count` не выполнено.
        assert_eq!(view.on_key(KeyCode::Enter), VideoOutcome::Idle);
        assert_eq!(view.on_key(KeyCode::NumpadEnter), VideoOutcome::Idle);
        // Esc закрывает откуда угодно.
        assert_eq!(view.on_key(KeyCode::Escape), VideoOutcome::Close);
        // А на заполненной строке Enter играет ИМЕННО файл таблицы кода, не третью колонку
        // `str_res.txt` (там у этой записи стоит `intro.bik` тоже, поэтому берём вторую запись).
        let mut view = open(0b1000).expect("дерево на месте");
        assert_eq!(
            view.on_key(KeyCode::Enter),
            VideoOutcome::Play("episode1.bik".to_owned()),
            "играется имя из таблицы кода, а не e1_1.bik из str_res.txt"
        );
    }

    /// W2: кнопки `ok`/`cancel` списка роликов звучат на нажатии — шипнутый
    /// `VideoMenuImp.txt` несёт только `button_sound_pushed`; hover и release молчат
    /// (маппинг веток A/B/C — в `shell::scenes`, разведка R2a).
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn pressing_ok_plays_its_pushed_block_and_hover_stays_silent() {
        let Some(mut view) = open(0b101) else {
            eprintln!("skip: шипнутое дерево не смонтировано");
            return;
        };
        let ok = view
            .buttons
            .iter()
            .find(|button| button.name == "ok")
            .expect("кнопка ok")
            .hotspot
            .rect;
        let (x, y) = ((ok.l + ok.r) / 2, (ok.t + ok.b) / 2);

        view.on_mouse_move(x, y, false);
        assert!(
            view.widget_sounds.played_log().is_empty(),
            "hover без колонки selected — тишина"
        );
        view.on_mouse_down(x, y, false);
        assert_eq!(view.widget_sounds.played_log(), ["options_button_ok"]);
        view.on_mouse_up(x, y);
        assert_eq!(
            view.widget_sounds.played_log(),
            ["options_button_ok"],
            "release без колонки normal — тишина"
        );

        // `cancel` — свой блок.
        let cancel = view
            .buttons
            .iter()
            .find(|button| button.name == "cancel")
            .expect("кнопка cancel")
            .hotspot
            .rect;
        let (x, y) = ((cancel.l + cancel.r) / 2, (cancel.t + cancel.b) / 2);
        view.on_mouse_move(x, y, false);
        view.on_mouse_down(x, y, false);
        view.on_mouse_up(x, y);
        assert_eq!(
            view.widget_sounds.played_log(),
            ["options_button_ok", "options_button_cancel"]
        );
    }

    /// Клик по строке выбирает её, и это работает даже на строке без подписи.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_click_selects_the_row_under_the_cursor_even_an_empty_one() {
        let Some(mut view) = open(0b1) else {
            eprintln!("skip: шипнутое дерево не смонтировано");
            return;
        };
        let row = view.rows[3];
        let (x, y) = ((row.l + row.r) / 2, (row.t + row.b) / 2);
        assert_eq!(view.on_mouse_down(x, y, false), VideoOutcome::Redraw);
        assert_eq!(view.selected(), 3);
        assert_eq!(view.selected_movie(), None, "четвёртая строка пуста");
        // Мимо всех строк -- выбор не трогается.
        let before = view.selected();
        assert_eq!(
            view.on_mouse_down(view.offset.0 + 5, view.offset.1 + 5, false),
            VideoOutcome::Idle
        );
        assert_eq!(view.selected(), before);
    }

    /// Приёмка задачи: двойной клик по ЗАПОЛНЕННОЙ строке играет ИМЕННО её, минуя `ОК`.
    ///
    /// Порядок внутри `sub_476F20` проверяется прицельно: выбор стоит на строке 0 (`pub_logo`), а
    /// двойной клик приходит в строку 1 (`intro`) — играться обязан `intro.bik`, потому что второй
    /// `if` идёт ПОСЛЕ `sub_476F90`. Мутанту, который сыграет «то, что было выбрано до клика»,
    /// здесь не выжить.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_double_click_plays_the_row_it_landed_on_not_the_one_selected_before() {
        // Биты 0 и 2 -- `pub_logo` и `intro`, то есть строки 0 и 1 списка.
        let Some(mut view) = open(0b101) else {
            eprintln!("skip: шипнутое дерево не смонтировано");
            return;
        };
        assert_eq!(view.selected(), 0);
        let row = view.rows[1];
        let (x, y) = ((row.l + row.r) / 2, (row.t + row.b) / 2);
        assert_eq!(
            view.on_mouse_down(x, y, true),
            VideoOutcome::Play("intro.bik".to_owned())
        );
        assert_eq!(view.selected(), 1, "строка под курсором выбрана ПЕРВОЙ");
    }

    /// ⛔ Второй `if` `sub_476F20` не смотрит, где курсор: двойной клик МИМО строк играет всё
    /// равно. Ровно поэтому проверка вынесена отдельным тестом — «играть только по строке» было бы
    /// правдоподобной выдумкой, и без этого теста её было бы не отличить.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_double_click_outside_the_rows_still_plays_the_selected_film() {
        let Some(mut view) = open(0b1) else {
            eprintln!("skip: шипнутое дерево не смонтировано");
            return;
        };
        let (x, y) = (view.offset.0 + 5, view.offset.1 + 5);
        assert_eq!(view.hit_row(x, y), None, "точка заведомо мимо всех строк");
        assert_eq!(
            view.on_mouse_down(x, y, true),
            VideoOutcome::Play("pub_logo.bik".to_owned())
        );
        assert_eq!(view.selected(), 0, "...и выбор при этом не сдвинулся");
    }

    /// Двойной клик по ПУСТОЙ строке молчит — `selected < count` не выполнено, та же граница, что
    /// у `ОК` и у Enter. Обе стороны границы в одном тесте.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_double_click_on_an_unlabelled_row_plays_nothing() {
        let Some(mut view) = open(0b1) else {
            eprintln!("skip: шипнутое дерево не смонтировано");
            return;
        };
        let empty = view.rows[4];
        let (x, y) = ((empty.l + empty.r) / 2, (empty.t + empty.b) / 2);
        assert_eq!(view.on_mouse_down(x, y, true), VideoOutcome::Redraw);
        assert_eq!(view.selected(), 4);
        // ...а по заполненной, с того же места, играет.
        let filled = view.rows[0];
        let (x, y) = ((filled.l + filled.r) / 2, (filled.t + filled.b) / 2);
        assert_eq!(
            view.on_mouse_down(x, y, true),
            VideoOutcome::Play("pub_logo.bik".to_owned())
        );
    }
}
