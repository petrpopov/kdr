//! Отрисовка экрана настроек: кадр, интерфейс, ресурсы, элементы и состояния.

use super::*;

impl OptionsScreenView {
    /// Рисует кадр, активную страницу и каждую кнопку, которую режим оставляет видимой.
    pub fn render(&self, canvas: &mut Canvas) {
        if let Some(frame) = &self.frame {
            canvas.blit_alpha(frame, self.offset.0, self.offset.1);
        }
        if let Some(tab) = self.active.tab() {
            if let Some(panel) = self.panels.iter().find(|panel| panel.tab == tab) {
                if let Some(background) = &panel.background {
                    canvas.blit_alpha(background, panel.origin.0, panel.origin.1);
                }
            }
            for control in self.controls.iter().filter(|c| SETTINGS[c.rec].tab == tab) {
                self.draw_control(canvas, control);
            }
        } else if self.active == Panel::SaveLoad {
            // Панель сейвов — единственная панель, которую рисует CPU-путь (док модуля): главное меню — CPU-хост, и подписи слотов обязаны быть читаемы и там.
            self.render_save_load_cpu(canvas);
        }
        for index in 0..self.buttons.len() {
            let button = &self.buttons[index];
            if !button_visible(self.mode, self.active, button.name) {
                continue;
            }
            if let Some(image) = pick(&button.hotspot.images, self.draw_state(index)) {
                canvas.blit_alpha(image, button.hotspot.rect.l, button.hotspot.rect.t);
            }
        }
    }

    /// ТОТ ЖЕ диалог, но как интерфейсные квады, а не растровые блиты, — путь, которым рисует уровень (`crate::level::ui::UiBuilder`): каждая картинка адресуется своим логическим путём из `UiResources`, а не декодируется здесь.
    ///
    /// Путей рисования два, потому что хосты — разные машины: меню — CPU-сцена на [`Canvas`], уровень — GPU-конвейер квадов. ГЕОМЕТРИЯ и состояние общие (оба читают те же прямоугольники и те же `Self::values`), отличается лишь эмиссия.
    ///
    /// Заливка ползунка — единственное место, где два пути не буквально один вызов: здесь полоса обрезается сужением прямоугольника CLIP до `trunc(width * value)` столбцов — собственный способ квадового конвейера сказать то, что `blit_clipped` говорит циклом по столбцам.
    pub fn render_ui(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        clip: crate::level::ui::Rect,
    ) {
        use crate::level::ui::intersect;
        builder.picture(&self.frame_logical, self.offset.0, self.offset.1, clip);
        match self.active.tab() {
            Some(tab) => {
                if let Some(panel) = self.panels.iter().find(|panel| panel.tab == tab) {
                    builder.picture(
                        &panel.background_logical,
                        panel.origin.0,
                        panel.origin.1,
                        clip,
                    );
                }
                for control in self.controls.iter().filter(|c| SETTINGS[c.rec].tab == tab) {
                    let value = self.values[control.rec];
                    let rect = control.rect;
                    match &control.art {
                        ControlArt::Check { .. } => {
                            let state = usize::from(value != 0.0);
                            if let Some(logical) = control.logicals.get(state) {
                                builder.picture(logical, rect.l, rect.t, clip);
                            }
                        }
                        ControlArt::Slider { .. } => {
                            let filled = (rect.w() as f32 * value) as i32;
                            if filled <= 0 {
                                continue;
                            }
                            let fill_clip =
                                intersect(clip, [rect.l, rect.t, rect.l + filled, rect.b + 1]);
                            if let Some(logical) = control.logicals.first() {
                                builder.picture(logical, rect.l, rect.t, fill_clip);
                            }
                        }
                    }
                }
            }
            // Режим 1 начинается здесь: панель подсказки, один виджет `text`, разложенный той же машинерией, через которую идёт текст каждого внутриигрового экрана (`UiBuilder::screen_at` -> `styled_text` -> `layout_paragraph` -> `sub_4B9F50`).
            None => {
                if self.active == Panel::Tip {
                    if let Some(tip) = &self.tip {
                        builder.screen_at(tip, self.offset.0, self.offset.1, clip);
                    }
                } else if self.active == Panel::SaveLoad {
                    // Панель сейвов — та же эмиссия, что у CPU-пути ([`Self::render_save_load_cpu`]).
                    self.render_save_load(builder, clip);
                }
            }
        }
        for index in 0..self.buttons.len() {
            let button = &self.buttons[index];
            if !button_visible(self.mode, self.active, button.name) {
                continue;
            }
            let slot = match self.draw_state(index) {
                HotspotState::Normal => 0,
                HotspotState::Hover | HotspotState::Disabled => 1,
                HotspotState::Pressed => 2,
            };
            builder.picture(
                &button.logicals[slot],
                button.hotspot.rect.l,
                button.hotspot.rect.t,
                clip,
            );
        }
    }

    /// Каждый логический путь картинки, который может нарисовать этот диалог, плюс каждая гарнитура, которую называет его панель подсказки: хост, предзагружающий интерфейсный арт (уровень), нуждается в обоих до первого кадра, иначе `UiBuilder` запишет их как отсутствующие и ничего не нарисует.
    #[must_use]
    pub fn assets(&self) -> crate::level::ui::ScreenAssets {
        let mut assets = crate::level::ui::ScreenAssets::default();
        let mut add = |logical: &str| {
            if !logical.is_empty() {
                assets.pictures.insert(logical.to_owned());
            }
        };
        add(&self.frame_logical);
        for panel in &self.panels {
            add(&panel.background_logical);
        }
        // Арт панели сейвов + гарнитура подписей — хост, предзагружающий интерфейс, обязан знать и их.
        add(&self.save_load_backdrop_logical);
        add(&self.save_load_selection_logical);
        if !self.save_load_face.is_empty() {
            assets.fonts.insert(self.save_load_face.clone());
        }
        assets.fonts.insert(SAVE_LOAD_ROW_FACE.to_owned());
        for control in &self.controls {
            for logical in &control.logicals {
                add(logical);
            }
        }
        for button in &self.buttons {
            for logical in &button.logicals {
                add(logical);
            }
        }
        if let Some(tip) = &self.tip {
            let more = crate::level::ui::screen_assets(tip);
            assets.pictures.extend(more.pictures);
            assets.fonts.extend(more.fonts);
        }
        assets
    }

    pub(super) fn draw_control(&self, canvas: &mut Canvas, control: &ControlView) {
        let value = self.values[control.rec];
        match &control.art {
            ControlArt::Check { states } => {
                // `sub_4BC060` хранит простой целый индекс состояния; для `static_states = 2` float записи бывает только 0.0 или 1.0, так что индекс и есть флаг.
                let state = usize::from(value != 0.0);
                if let Some(Some(image)) = states.get(state) {
                    canvas.blit_alpha(image, control.rect.l, control.rect.t);
                }
            }
            ControlArt::Slider { bar: Some(bar) } => {
                let filled = (control.rect.w() as f32 * value) as i32;
                blit_clipped(canvas, bar, control.rect.l, control.rect.t, filled);
            }
            ControlArt::Slider { bar: None } => {}
        }
    }

    /// С какой из трёх картинок кнопки рисуется кнопка.
    ///
    /// Активная вкладка рисуется **нажатой** картинкой — этого требуют данные: `button_image_normal` и `button_image_selected` вкладки называют ОДИН файл (`*_n.tga`), и различается только `button_image_pushed` (`*_s.tga`), так что «нажатая» — единственный арт, который может отметить открытую страницу.
    pub(super) fn draw_state(&self, index: usize) -> HotspotState {
        let button = &self.buttons[index];
        let is_active_tab = matches!(
            (button.name, self.active),
            ("video", Panel::Video)
                | ("audio", Panel::Audio)
                | ("system", Panel::System)
                | ("camera", Panel::Camera)
        );
        if is_active_tab {
            HotspotState::Pressed
        } else {
            button.hotspot.state
        }
    }
}

/// Блитит только левые `width` столбцов `src` — заливку полосы прогресса.
pub(super) fn blit_clipped(canvas: &mut Canvas, src: &Canvas, x: i32, y: i32, width: i32) {
    if width <= 0 {
        return;
    }
    let width = (width as u32).min(src.w);
    for row in 0..src.h {
        let ty = y + row as i32;
        if ty < 0 || ty >= canvas.h as i32 {
            continue;
        }
        for column in 0..width {
            let tx = x + column as i32;
            if tx < 0 || tx >= canvas.w as i32 {
                continue;
            }
            let source = src.get(column, row);
            let blended = skin_ui::raster::over(source, canvas.get(tx as u32, ty as u32));
            canvas.px[(ty as u32 * canvas.w + tx as u32) as usize] = blended;
        }
    }
}
