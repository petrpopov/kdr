//! Панель сохранения и загрузки внутри экрана настроек: слоты, стратегия, отрисовка рядов.

use super::*;
use crate::logic::saves::DESCRIPTION_MAX_CHARS;

/// `SaveLoad::setStrategy` (`sub_4809B0`): к какому краю панель готовит выбранный слот — ЗАПИСЬ (кнопка `save`, код 1) или ЗАГРУЗКА (кнопка `load`, код 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveLoadStrategy {
    /// `setStrategy(1)`: `ok` запишет сейв в выбранный слот.
    Save,
    /// `setStrategy(2)`: `ok` загрузит выбранный слот.
    Load,
}

/// Шаг строк списка. Снят с оригинала (`sub_47D1A0`): панель строит **восемь** пар виджетов и между строками зовёт `sub_4773C0` — сдвиг региона на `dy = (низ − верх) + 5`, то есть «высота строки 27px (лист `slot` 66,87,396,114) + 5px зазор» = **32px**.
pub(super) const SAVE_LOAD_ROW_GAP: i32 = 5;

/// Цвет строки-отказа и подписи НЕчитаемого занятого слота. Снят с оригинала (`sub_47DEA0`): у нечитаемого сейва имя уровня в строке рисуется цветом `13039326` = `0xC6F6DE` (бледно-розовый), читаемый — своим цветом по умолчанию. Отказ «слот не выбран» у оригинала молчит (`sub_47FA60` при отказе `sub_47E850` просто ничего не делает); порт оставляет сообщение на панели **{ВЫВ ПОРТА}**, но красит его оригинальным цветом.
pub(super) const SAVE_LOAD_ERROR_COLOR: u32 = 0x00C6_F6DE;

/// Состояние панели `SaveLoad` (`+104`, `sub_47D1A0`) — стратегия, строки слотов, выбор и отказ последней операции. Строки хост кладёт готовыми ([`OptionsScreenView::refresh_save_slots`]); выбор и клики по строкам — здесь.
///
/// Отказ последней операции загрузки/выбора показывается на панели. Текст свой: тексты отказов оригинала (`sub_47E850` пустое имя → молчаливый отказ, экран `off_6F28A4` = возврат в `GameMenu`) порт дословно не воспроизводит; он пишет текст ошибки как есть.
pub(super) struct SaveLoadPanel {
    /// Запись или загрузка — чьё `ok` сейчас на панели.
    pub(super) strategy: SaveLoadStrategy,
    /// Строки слотов, перечитанные хостом при открытии панели и после записи.
    pub(super) rows: Vec<SlotRow>,
    /// Выбранная строка; `None` — пока не выбрана (`ok` тогда отказывает, ≙ `sub_47E850` «пустое имя → отказ»).
    pub(super) selected: Option<SaveSlot>,
    /// Отказ последней операции (нечитаемый файл, слот не выбран). Снимается выбором строки.
    pub(super) error: Option<String>,
    /// Имя слота, которое игрок правит на выбранной строке в стратегии ЗАПИСИ (виджет `edit` листа `SaveLoad.txt`, `edit_length 18`). `None` — править нечего: нет выбора или панель загружает.
    pub(super) edit: Option<String>,
    /// Прямоугольники строк в координатах ДИАЛОГА (лист `OptionsScreen.txt` 471×420) — те же координаты, в которых живут кнопки и вкладки.
    pub(super) row_rects: Vec<Rect>,
}

impl SaveLoadPanel {
    pub(super) fn new(strategy: SaveLoadStrategy, row_rects: Vec<Rect>) -> Self {
        Self {
            strategy,
            rows: Vec::new(),
            selected: None,
            error: None,
            edit: None,
            row_rects,
        }
    }

    /// Выбранная строка становится полем правки (стратегия записи) с именем, что в слоте уже стоит: `sub_47E850` берёт текст строки как `description`; у загрузки правки нет.
    pub(super) fn start_edit(&mut self, index: usize) {
        self.edit = (self.strategy == SaveLoadStrategy::Save).then(|| {
            self.rows
                .get(index)
                .filter(|row| row.occupied && row.readable)
                .map(|row| row.caption.clone())
                .unwrap_or_default()
        });
    }

    /// Строка под точкой, если она попадает в список.
    pub(super) fn hit_row(&self, x: i32, y: i32) -> Option<usize> {
        self.row_rects
            .iter()
            .position(|rect| rect.contains(x, y))
            .filter(|index| *index < self.rows.len())
    }
}

impl OptionsScreenView {
    /// Шов headless-прогона: переложить в панель строки слотов, перечитанные хостом из каталога сейвов. Порядок — [`SAVE_SLOTS`] (save0…save7, быстрого в списке нет — см. [`SaveSlot`]); лишние/недостающие строки хоста — его ошибка, панель рисует что дали.
    #[doc(hidden)]
    pub fn refresh_save_slots(&mut self, rows: Vec<SlotRow>) {
        self.save_load.rows = rows;
    }

    /// Шов headless-прогона: отказ последней операции на панели (`None` — панель чиста). То самое «сообщение об ошибке», которое обязан оставить нечитаемый файл.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn saveload_error(&self) -> Option<&str> {
        self.save_load.error.as_deref()
    }

    /// Шов headless-прогона: показать на панели отказ (нечитаемый файл и т.п.). Хост зовёт при отказе загрузки; клик по любой строке снимает.
    #[doc(hidden)]
    pub fn set_saveload_error(&mut self, error: impl Into<String>) {
        self.save_load.error = Some(error.into());
    }

    /// Имя слота, набранное на выбранной строке ({ПСК sub_47E850}: `ok` берёт текст строки как `description` сейва). `None` — панель не в стратегии записи или строка не выбрана.
    #[must_use]
    pub fn save_name(&self) -> Option<&str> {
        self.save_load.edit.as_deref()
    }

    /// Набор знаков в имя слота (`UiEvent::Text`): управляющие знаки отбрасываются, длина — не больше [`DESCRIPTION_MAX_CHARS`] (`edit_length` виджета `edit`). `true` — текст изменился.
    pub fn type_save_name(&mut self, text: &str) -> bool {
        let Some(edit) = self.save_load.edit.as_mut() else {
            return false;
        };
        let mut changed = false;
        for symbol in text.chars().filter(|symbol| !symbol.is_control()) {
            if edit.chars().count() >= DESCRIPTION_MAX_CHARS {
                break;
            }
            edit.push(symbol);
            changed = true;
        }
        if changed {
            self.save_load.error = None;
        }
        changed
    }

    /// Забой последнего знака имени слота (DIK `0x0E`). `true` — текст изменился.
    pub fn erase_save_name(&mut self) -> bool {
        let Some(edit) = self.save_load.edit.as_mut() else {
            return false;
        };
        let changed = edit.pop().is_some();
        if changed {
            self.save_load.error = None;
        }
        changed
    }

    /// Шов headless-прогона: абсолютный прямоугольник строки слота при окне `width × height` — куда рисуется `selection` и куда кликает игрок.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn slot_row_rect(&mut self, index: usize, width: i32, height: i32) -> Option<[i32; 4]> {
        self.layout(width, height);
        let rect = *self.save_load.row_rects.get(index)?;
        Some([rect.l, rect.t, rect.r, rect.b])
    }

    /// Панель `SaveLoad` как интерфейсные квады — общая эмиссия обеих дорог рисования. Подложка, маркер выбора на выбранной строке, подписи слотов и отказ последней операции.
    pub(super) fn render_save_load(&self, builder: &mut UiBuilder<'_>, clip: [i32; 4]) {
        let (x, y) = self.save_load_origin;
        builder.picture(&self.save_load_backdrop_logical, x, y, clip);
        if let Some(slot) = self.save_load.selected {
            if let Some(index) = SAVE_SLOTS.iter().position(|candidate| *candidate == slot) {
                if let Some(rect) = self.save_load.row_rects.get(index) {
                    builder.picture(&self.save_load_selection_logical, rect.l, rect.t, clip);
                }
            }
        }
        for (index, row) in self.save_load.rows.iter().enumerate() {
            let Some(rect) = self.save_load.row_rects.get(index) else {
                continue;
            };
            // Подпись — гарнитурой поля правки (`msg_b`): имя слота слева, время записи справа (две колонки `sub_47DEA0`: строка `i` — имя, строка `100+i` — штамп). Нечитаемый занятый слот — цветом отказа (`sub_47DEA0`: `0xC6F6DE`, читаемый — своим)
            let color = if row.occupied && !row.readable {
                text_color(SAVE_LOAD_ERROR_COLOR)
            } else {
                self.save_load_color
            };
            let editing =
                self.save_load.selected == Some(row.slot) && self.save_load.edit.is_some();
            let name = match (&self.save_load.edit, editing) {
                // Правка: набранное имя и каретка (`edit_caret`) в конце.
                (Some(edit), true) => format!("{edit}_"),
                _ => row.caption.clone(),
            };
            let (left, top, right, bottom) = (rect.l + 6, rect.t, rect.r - 6, rect.b);
            builder.text_in_box(
                &self.save_load_face,
                &name,
                [left, top, right, bottom],
                crate::model::text::HAlign::Left,
                crate::model::text::VAlign::VCenter,
                color,
                clip,
            );
            if !row.stamp.is_empty() {
                builder.text_in_box(
                    &self.save_load_face,
                    &row.stamp,
                    [left, top, right, bottom],
                    crate::model::text::HAlign::Right,
                    crate::model::text::VAlign::VCenter,
                    color,
                    clip,
                );
            }
        }
        // Отказ последней операции — под списком. У оригинала отказ `sub_47E850` молчит (**{ВЫВ ПОРТА}** — сообщение порт своё), цвет — оригинальный `sub_47DEA0` (`0xC6F6DE`, см. [`SAVE_LOAD_ERROR_COLOR`]).
        if let Some(error) = &self.save_load.error {
            if let Some(last) = self.save_load.row_rects.last() {
                builder.line(
                    &self.save_load_face,
                    error,
                    last.l + 6,
                    last.b + 8,
                    text_color(SAVE_LOAD_ERROR_COLOR),
                    clip,
                );
            }
        }
    }

    /// Та же эмиссия на CPU-хосте: кадр [`UiBuilder`] блитится в холст — тем же ходом, каким вопрос выхода собирает свой кадр (`QuestionBox::composite`; тот приватный, дубликат ~30 строк повторён намеренно).
    pub(super) fn render_save_load_cpu(&self, canvas: &mut Canvas) {
        let clip = [0, 0, canvas.w as i32, canvas.h as i32];
        let mut builder = UiBuilder::new(&self.save_load_resources);
        self.render_save_load(&mut builder, clip);
        let frame = builder.finish();
        for quad in frame.quads {
            let Some(texture) = frame.textures.get(quad.texture) else {
                continue;
            };
            let (source_w, source_h) = (texture.image.width as i32, texture.image.height as i32);
            let rgba = texture.image.rgba.as_slice();
            let [left, top, right, bottom] = quad.dst;
            for y in top.max(0)..bottom.min(canvas.h as i32) {
                for x in left.max(0)..right.min(canvas.w as i32) {
                    let (sx, sy) = (quad.src[0] + (x - left), quad.src[1] + (y - top));
                    if sx < 0 || sy < 0 || sx >= source_w || sy >= source_h {
                        continue;
                    }
                    let offset = ((sy * source_w + sx) * 4) as usize;
                    let source = match quad.blend {
                        UiBlend::Picture => {
                            let (b, g, r, a) = (
                                rgba[offset] as u32,
                                rgba[offset + 1] as u32,
                                rgba[offset + 2] as u32,
                                rgba[offset + 3] as u32,
                            );
                            (a << 24) | (r << 16) | (g << 8) | b
                        }
                        UiBlend::Glyph => {
                            let coverage = rgba[offset] as f32 / 255.0;
                            let channel = |value: f32| ((value * coverage) * 255.0 + 0.5) as u32;
                            (channel(quad.color[3]) << 24)
                                | (channel(quad.color[0]) << 16)
                                | (channel(quad.color[1]) << 8)
                                | channel(quad.color[2])
                        }
                    };
                    let index = (y as u32 * canvas.w + x as u32) as usize;
                    canvas.px[index] = skin_ui::raster::over(source, canvas.px[index]);
                }
            }
        }
    }
}
