//! Экран настроек `OptionsScreenView`: открытие, раскладка, кнопки и доступы.

use super::*;

impl OptionsScreenView {
    /// Read the five tables and their art, and stage every record's current position.
    ///
    /// Returns `None` when `OptionsScreen.txt` is not there or does not parse — the caller then
    /// simply shows no dialog, which is what a stock install without the data pack looks like.
    ///
    /// ⚠️ **[ВЫВОД ПОРТА]** the centring. `sub_45CAF0` centres the child dialog inside its parent;
    /// this port computes `(800 - 471) / 2` and `(600 - 420) / 2` with integer division, i.e. an odd
    /// remainder biases up/left. The original's rounding of that remainder was not read.
    #[must_use]
    pub fn open(assets: &Assets, mode: OptionsMode, config: &SystemConfig) -> Option<Self> {
        let screen = load_screen(assets, "OptionsScreen")?;
        let sheet_width = screen.region.x1 - screen.region.x0;
        let sheet_height = screen.region.y1 - screen.region.y0;
        let offset = (
            (SCREEN_WIDTH - sheet_width) / 2,
            (SCREEN_HEIGHT - sheet_height) / 2,
        );

        let frame_logical = screen.background.clone().unwrap_or_default();
        let frame = screen
            .background
            .as_deref()
            .and_then(|rel| load_tga(assets, rel));

        let mut buttons = Vec::new();
        for name in BUTTON_NAMES {
            let Some(widget) = screen.widget(name) else {
                continue;
            };
            let WidgetKind::Button { images, sounds } = &widget.kind else {
                continue;
            };
            let rect = Rect::new(
                widget.region.x0 + offset.0,
                widget.region.y0 + offset.1,
                widget.region.x1 + offset.0,
                widget.region.y1 + offset.1,
            );
            buttons.push(ButtonView {
                name,
                hotspot: Hotspot::new(
                    rect,
                    HotspotImages {
                        normal: load_tga(assets, &images[0]),
                        selected: load_tga(assets, &images[1]),
                        pressed: load_tga(assets, &images[2]),
                        disabled: None,
                    },
                    // skin_ui's wav-path contract stays unused here: the menu's widget sounds
                    // are .seng BLOCK NAMES played through muffle (W2, `WidgetSoundPlayer`),
                    // which is what the table actually names.
                    HotspotSounds::default(),
                    (),
                ),
                logicals: images.clone(),
                sounds: WidgetSounds::from_columns(sounds),
            });
        }

        let mut panels = Vec::new();
        let mut controls = Vec::new();
        for (tab, table) in TAB_TABLES {
            let Some(page) = load_screen(assets, table) else {
                continue;
            };
            panels.push(PanelView {
                tab,
                background: page
                    .background
                    .as_deref()
                    .and_then(|rel| load_tga(assets, rel)),
                background_logical: page.background.clone().unwrap_or_default(),
                origin: (page.region.x0 + offset.0, page.region.y0 + offset.1),
            });
            for spec in SETTINGS.iter().filter(|spec| spec.tab == tab) {
                let Some(widget) = page.widget(spec.widget) else {
                    continue;
                };
                let (art, logicals) = match spec.control {
                    // The state pictures come off the ENGINE model, not off the projection: the
                    // projection filters empty paths out, and `static_image0` being empty is
                    // exactly the fact that makes an unchecked box draw nothing.
                    Control::Check => {
                        let images = match page.model.widget(spec.widget).map(|w| &w.body) {
                            Some(Body::Static(art)) => art.images.clone(),
                            _ => Vec::new(),
                        };
                        (
                            ControlArt::Check {
                                states: images
                                    .iter()
                                    .map(|rel| {
                                        if rel.is_empty() {
                                            None
                                        } else {
                                            load_tga(assets, rel)
                                        }
                                    })
                                    .collect(),
                            },
                            images,
                        )
                    }
                    Control::Slider { .. } => {
                        let track = match &widget.kind {
                            WidgetKind::Slider { track, .. } => track.clone(),
                            _ => String::new(),
                        };
                        (
                            ControlArt::Slider {
                                bar: if track.is_empty() {
                                    None
                                } else {
                                    load_tga(assets, &track)
                                },
                            },
                            vec![track],
                        )
                    }
                };
                controls.push(ControlView {
                    rec: spec.rec,
                    rect: Rect::new(
                        widget.region.x0 + offset.0,
                        widget.region.y0 + offset.1,
                        widget.region.x1 + offset.0,
                        widget.region.y1 + offset.1,
                    ),
                    art,
                    logicals,
                });
            }
        }

        // Панель сейвов (`Scripts/interface/SaveLoad.txt`). Таблица
        // объявляет подложку `save.tga` (лист 53,77,415,365 — в той же системе координат, что
        // вкладки: их виджеты лежат в координатах диалога без сдвига на угол листа, см.
        // [`ControlView`]), ОДНУ строку-шаблон `slot` и `selection`-маркер того же размера.
        // Список рисуется кодом оригинала (`sub_47D1A0`: восемь строк, шаг «высота + 5px»
        // через [`SAVE_LOAD_ROW_GAP`] — снято хвостами KDR-147); все строки влезают в
        // панель, прокрутки в оригинале нет.
        let save_load_table = load_screen(assets, "SaveLoad");
        let save_load_origin = save_load_table
            .as_ref()
            .map(|table| (table.region.x0 + offset.0, table.region.y0 + offset.1))
            .unwrap_or((offset.0, offset.1));
        let slot_region = save_load_table.as_ref().and_then(|table| {
            table.widget("slot").map(|widget| {
                (
                    widget.region.x0,
                    widget.region.y0,
                    widget.region.x1,
                    widget.region.y1,
                )
            })
        });
        let row_rects = match slot_region {
            Some((l, t, r, b)) => SAVE_SLOTS
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    let shift = (b - t + SAVE_LOAD_ROW_GAP) * index as i32;
                    Rect::new(
                        l + offset.0,
                        t + offset.1 + shift,
                        r + offset.0,
                        b + offset.1 + shift,
                    )
                })
                .collect(),
            None => Vec::new(),
        };
        let backdrop_logical = save_load_table
            .as_ref()
            .and_then(|table| table.background.clone())
            .unwrap_or_default();
        let selection_logical = save_load_table
            .as_ref()
            .and_then(|table| table.widget("selection"))
            .map(|widget| match &widget.kind {
                WidgetKind::Image { image } => image.clone(),
                _ => String::new(),
            })
            .unwrap_or_default();
        // Гарнитура/цвет подписей — из тела поля правки (`edit_font msg_b`,
        // `edit_color 16768375` = тёплый жёлтый `0xFFD777`, тот же, что у строки статуса
        // экрана загрузки). Нет таблицы/поля — подписи рисуются умолчанием.
        let (save_load_face, save_load_color) = save_load_table
            .as_ref()
            .and_then(|table| table.model.widget("edit"))
            .and_then(|widget| match &widget.body {
                Body::Edit(edit) | Body::MultiEdit(edit) => {
                    Some((edit.style.font.clone(), edit.style.color))
                }
                _ => None,
            })
            .map_or((String::from("msg_b"), 0xFFD7_77), |(font, color)| {
                (font, color)
            });
        // Ресурсы CPU-пути: картинки панели и гарнитура подписей. Всё промахом —
        // панель просто рисует меньше, как и у «нет таблицы».
        let mut save_load_resources = UiResources::new();
        for logical in [&backdrop_logical, &selection_logical] {
            if logical.is_empty() {
                continue;
            }
            if let Ok(image) = assets.texture_rgba(logical) {
                save_load_resources.insert_picture(logical, image);
            }
        }
        if !save_load_face.is_empty() {
            let path = assets.font(&save_load_face);
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(font) = crate::model::font::Font::parse(&save_load_face, &bytes) {
                    save_load_resources.insert_font(&save_load_face, font);
                }
            }
        }
        // Подписи строк панель получает от хоста ([`Self::refresh_save_slots`]); при открытии
        // каталог ещё не читался — пустой список, панель рисует подложку и всё.
        let save_load = SaveLoadPanel::new(
            // Режим 2 («загрузись или уходи») открывается СРАЗУ на панели в стратегии
            // загрузки; режим 1 приходит на неё кнопкой `save`/`load`.
            if mode == OptionsMode::LoadOnly {
                SaveLoadStrategy::Load
            } else {
                SaveLoadStrategy::Save
            },
            row_rects,
        );

        let mut view = Self {
            mode,
            offset,
            sheet: (sheet_width, sheet_height),
            frame,
            frame_logical,
            tip: load_tip_panel(assets),
            panels,
            buttons,
            controls,
            values: [0.0; 25],
            wrapper: OptionsWrapper::new(),
            active: match mode {
                OptionsMode::Options => Panel::Video,
                OptionsMode::InGame => Panel::Tip,
                OptionsMode::LoadOnly => Panel::SaveLoad,
            },
            dragging: None,
            save_load,
            save_load_origin,
            save_load_backdrop_logical: backdrop_logical,
            save_load_selection_logical: selection_logical,
            save_load_resources,
            save_load_face,
            save_load_color: text_color(save_load_color),
            widget_sounds: WidgetSoundPlayer::default(),
        };
        view.resync(config);
        Some(view)
    }

    /// Re-centre the dialog for a canvas of `(width, height)`.
    ///
    /// ⚠️ **[ВЫВОД ПОРТА]**, and a different one from [`Self::open`]'s rounding. `sub_45CAF0`
    /// centres the child dialog in its PARENT — 800×600 for `OptionsMenu`, but the HUD's own
    /// `GameScreen.txt` sheet is `0,0,640,480`, so the level's instance would be centred in a
    /// 640×480 box. This port has no fixed interface resolution at all: `apply_anchors` and
    /// `Hud::layout` stretch every in-game sheet to the LIVE window, and every in-game hit test is
    /// in window pixels. Centring in the window is the consistent choice — the alternative would
    /// put the dialog in the top-left quadrant of a 1280×720 window.
    ///
    /// Cheap enough to call every frame: it is a compare and, at most, one shift per rectangle.
    pub fn layout(&mut self, width: i32, height: i32) {
        let offset = ((width - self.sheet.0) / 2, (height - self.sheet.1) / 2);
        if offset == self.offset {
            return;
        }
        let (dx, dy) = (offset.0 - self.offset.0, offset.1 - self.offset.1);
        for button in &mut self.buttons {
            button.hotspot.rect = Rect::new(
                button.hotspot.rect.l + dx,
                button.hotspot.rect.t + dy,
                button.hotspot.rect.r + dx,
                button.hotspot.rect.b + dy,
            );
        }
        for control in &mut self.controls {
            control.rect = Rect::new(
                control.rect.l + dx,
                control.rect.t + dy,
                control.rect.r + dx,
                control.rect.b + dy,
            );
        }
        for panel in &mut self.panels {
            panel.origin = (panel.origin.0 + dx, panel.origin.1 + dy);
        }
        // Панель сейвов переезжает вместе со всеми.
        self.save_load_origin = (self.save_load_origin.0 + dx, self.save_load_origin.1 + dy);
        for rect in &mut self.save_load.row_rects {
            *rect = Rect::new(rect.l + dx, rect.t + dy, rect.r + dx, rect.b + dy);
        }
        self.offset = offset;
    }

    /// Шов headless-прогона: вшитый при [`Self::open`] режим диалога
    /// ([`GameScene::debug_options_mode`] различает окно игрока и окно конца игры).
    #[must_use]
    pub fn mode(&self) -> OptionsMode {
        self.mode
    }

    /// Шов headless-прогона: прямоугольник ВИДИМОЙ кнопки по имени, в пикселях кадра
    /// (после [`Self::layout`]). `None` — такой кнопки нет или она невидима в текущем режиме и
    /// на текущей панели ([`button_visible`]): клик по спрятанной кнопке — то же «никуда», что у
    /// оригинала, где спрятанный виджет не получает событий. От существующего
    /// [`Self::button_rect`] отличается дважды: тот не фильтрует по видимости и не перекладывает
    /// диалог.
    pub fn visible_button_rect(&mut self, name: &str, width: i32, height: i32) -> Option<[i32; 4]> {
        self.layout(width, height);
        let button = self.buttons.iter().find(|button| {
            button.name == name && button_visible(self.mode, self.active, button.name)
        })?;
        let rect = button.hotspot.rect;
        Some([rect.l, rect.t, rect.r, rect.b])
    }

    /// Сток-волна, шов headless-прогона: ВСЕ живые кнопки диалога в текущем режиме/панели,
    /// в пикселях кадра — то, что [`crate::shell::scenes::MenuScene::buttons`] добавляет к
    /// хотспотам формы: диалог модален НАД формой, его кнопки — единственный путь из
    /// `OptionsMenu`, и без этого шва `click ui cancel` снаружи не видит цели.
    #[doc(hidden)]
    pub fn visible_buttons(&mut self, width: i32, height: i32) -> Vec<(String, [i32; 4])> {
        BUTTON_NAMES
            .iter()
            .filter_map(|name| {
                self.visible_button_rect(name, width, height)
                    .map(|rect| ((*name).to_owned(), rect))
            })
            .collect()
    }

    /// The four tab constructors' resynchronization (`sub_47FFE0` Video, `sub_47FCD0` Audio,
    /// `sub_47FED0` System, `sub_47FDB0` Camera): re-read every drawn position out of the registry.
    /// Run once on open, and again after `cancel`.
    pub(super) fn resync(&mut self, config: &SystemConfig) {
        for rec in 0..self.values.len() {
            self.values[rec] = options::from_config(rec, config);
        }
    }

    /// The screen rectangle one record's widget occupies, or `None` if the shipped page carries no
    /// such widget.
    ///
    /// Exists for [`crate::shell::scenes`]'s own test, which drives this dialog from the OUTSIDE
    /// (through `MenuScene`, as a player does) and therefore has no other way to aim a click at a
    /// checkbox — the alternative is a hard-coded pair of pixels that silently stops meaning
    /// anything the day the table changes.
    #[cfg(test)]
    pub(crate) fn control_rect(&self, rec: usize) -> Option<Rect> {
        self.controls
            .iter()
            .find(|control| control.rec == rec)
            .map(|control| control.rect)
    }

    /// One record's DRAWN position, in slider units — what [`Self::values`] holds. For the tests
    /// that need to prove a staged-but-unapplied edit survived something, which is invisible from
    /// the registry by construction (a setter never writes it).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn staged_value(&self, rec: usize) -> f32 {
        self.values[rec]
    }

    /// The screen rectangle of one named button, for the same outside-in tests as
    /// [`Self::control_rect`].
    #[cfg(test)]
    pub(crate) fn button_rect(&self, name: &str) -> Option<Rect> {
        self.buttons
            .iter()
            .find(|button| button.name == name)
            .map(|button| button.hotspot.rect)
    }

    /// The page currently open, and whether any button is drawn HELD.
    ///
    /// Both exist for the click tests the hosts ([`crate::shell::scenes`],
    /// [`crate::level::scene`]) drive from the outside, as a player does: from there the outcome of
    /// a tab click is invisible, and so is a button left stuck in its pressed picture after an
    /// Alt-Tab.
    #[cfg(test)]
    pub(crate) fn panel(&self) -> Panel {
        self.active
    }
}
