//! Отрисовка экрана настроек: кадр, интерфейс, ресурсы, элементы и состояния.

use super::*;

impl OptionsScreenView {
    /// Paint the frame, the active page and every button the mode keeps visible.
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
            // Панель сейвов — единственная панель, которую CPU-путь
            // рисует (модуль-док): главное меню — CPU-хост, подписи слотов обязаны быть
            // читаемы и там.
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

    /// The SAME dialog, emitted as interface quads instead of raster blits — the path the level
    /// draws through (`crate::level::ui::UiBuilder`), where every picture is addressed by its
    /// logical path out of `UiResources` rather than decoded here.
    ///
    /// Two drawing paths exist because the two hosts are different machines: the menu is a CPU
    /// [`Canvas`] scene and the level is a GPU quad pipeline. The GEOMETRY and the state are shared
    /// — both read the same rectangles and the same [`Self::values`] — so only the emit differs.
    ///
    /// The slider fill is the one place the two are not literally the same call: here the bar is
    /// clipped by shrinking the CLIP rectangle to `trunc(width * value)` columns, which is the
    /// quad pipeline's own way of saying what [`blit_clipped`] says with a column loop.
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
            // Mode 1 starts here: the tip panel, one `text` widget laid out by the very
            // machinery every other in-game screen's text goes through (`UiBuilder::screen_at` ->
            // `styled_text` -> `layout_paragraph` -> `sub_4B9F50`).
            None => {
                if self.active == Panel::Tip {
                    if let Some(tip) = &self.tip {
                        builder.screen_at(tip, self.offset.0, self.offset.1, clip);
                    }
                } else if self.active == Panel::SaveLoad {
                    // Панель сейвов — та же эмиссия, что у CPU-пути
                    // ([`Self::render_save_load_cpu`]).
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

    /// Every logical picture path this dialog can draw, plus every face its tip panel names — a
    /// host that preloads its interface art (the level does) needs both before the first frame, or
    /// `UiBuilder` records them as missing and draws nothing.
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
        // Арт панели сейвов + гарнитура подписей — хост, предзагружающий интерфейс,
        // обязан знать и их.
        add(&self.save_load_backdrop_logical);
        add(&self.save_load_selection_logical);
        if !self.save_load_face.is_empty() {
            assets.fonts.insert(self.save_load_face.clone());
        }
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
                // `sub_4BC060` stores a plain int state index; for `static_states = 2` the record's
                // float is only ever 0.0 or 1.0, so the index is the flag.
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

    /// Which of the three button pictures a button draws with.
    ///
    /// The active tab draws with the **pushed** picture. That is what the data forces: a tab's
    /// `button_image_normal` and `button_image_selected` name the SAME file (`*_n.tga`) and only
    /// `button_image_pushed` differs (`*_s.tga`), so "pushed" is the only art that can mark the
    /// open page.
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

/// Blit only the leftmost `width` columns of `src` — the progress bar's fill.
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
