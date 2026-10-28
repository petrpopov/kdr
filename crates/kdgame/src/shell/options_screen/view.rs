//! Экран настроек `OptionsScreenView`: открытие, раскладка, кнопки и доступы.

use super::*;
use crate::level::assets::LevelAssets;
use crate::shell::{load_picture_hd, load_screen};

/// Всё, что `open` берёт из таблицы `SaveLoad`.
struct SaveLoadParts {
    origin: (i32, i32),
    backdrop_logical: String,
    selection_logical: String,
    resources: UiResources,
    face: String,
    color: u32,
    panel: SaveLoadPanel,
}

impl OptionsScreenView {
    /// Читает пять таблиц и их арт и ставит текущую позицию каждой записи.
    ///
    /// Возвращает `None`, когда `OptionsScreen.txt` нет или он не разбирается — вызывающий тогда просто не показывает диалог, как выглядит стоковая установка без пака данных.
    ///
    /// {ВЫВОД ПОРТА} центрирование. `sub_45CAF0` центрирует дочерний диалог внутри родителя; порт считает `(800 - 471) / 2` и `(600 - 420) / 2` целочисленным делением, то есть нечётный остаток смещает вверх/влево. Округление этого остатка у оригинала не прочитано.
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
            .and_then(|rel| load_picture_hd(assets, rel));

        let buttons = Self::build_buttons(assets, &screen, offset);
        let (panels, controls) = Self::build_panels_and_controls(assets, offset);
        let SaveLoadParts {
            origin: save_load_origin,
            backdrop_logical,
            selection_logical,
            resources: save_load_resources,
            face: save_load_face,
            color: save_load_color,
            panel: save_load,
        } = Self::build_save_load_panel(assets, offset);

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
            active: opening_panel(mode),
            dragging: None,
            save_load,
            save_load_origin,
            save_load_backdrop_logical: backdrop_logical,
            save_load_selection_logical: selection_logical,
            save_load_resources,
            save_load_face,
            save_load_color: text_color(save_load_color),
            widget_sounds: WidgetSoundPlayer::default(),
            double_click: crate::shell::double_click::DoubleClick::default(),
        };
        view.resync(config);
        Some(view)
    }

    /// ≙ ПОВТОРНЫЙ `sub_4807E0` (`setMode`) над уже существующим диалогом — то, что оригинал делает
    /// при КАЖДОМ открытии внутриигрового меню. {ДИЗ} `M`/`Esc`/кнопка HUD → `sub_56B350` →
    /// `sub_550AC0(mgr, 0)` → `sub_54FBC0`, и его хвост — `push 1; call sub_4827C0; call sub_4807E0`
    /// (`0x54FCB5`/`0x54FD02`/`0x54FD09`) без всяких условий; ветка режима 1 `sub_4807E0` прячет
    /// прежнюю панель `+0xA4` и ставит открытой подсказку `+0x64` (`0x480907..0x480925`), затем
    /// `SaveLoad::setStrategy(2)` (`0x480928..0x48092D`). Поэтому меню ВСЕГДА открывается на подсказке
    /// с `НАЗАД`/`ВЫХОД`, где бы его ни закрыли (на панели сейвов, на вкладке). Режим 2 так же:
    /// панель сейвов и стратегия загрузки (`0x480890..0x4808B8`). Режим 0 (главное меню) стратегию не
    /// трогает и открывается на `Video` (`0x48098D`).
    /// Ползунки и флажки НЕ перечитываются: `setMode` их не касается.
    pub fn reenter_mode(&mut self) {
        self.active = opening_panel(self.mode);
        self.dragging = None;
        // Поле правки уходит вместе со спрятанной панелью сейвов: набранное пропадает.
        self.save_load.close_edit();
        if self.mode != OptionsMode::Options {
            self.save_load.error = None;
            self.save_load.set_strategy(SaveLoadStrategy::Load);
        }
    }

    /// Кнопки диалога по листу `OptionsScreen`: прямоугольник со сдвигом центрирования и три картинки.
    fn build_buttons(assets: &Assets, screen: &Screen, offset: (i32, i32)) -> Vec<ButtonView> {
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
                        normal: load_picture_hd(assets, &images[0]),
                        selected: load_picture_hd(assets, &images[1]),
                        pressed: load_picture_hd(assets, &images[2]),
                        disabled: None,
                    },
                    // Контракт wav-путей `skin_ui` здесь не используется: звуки виджетов меню — ИМЕНА БЛОКОВ `.seng`, играемые через muffle (`WidgetSoundPlayer`), что таблица и называет на самом деле.
                    HotspotSounds::default(),
                    (),
                ),
                logicals: images.clone(),
                sounds: WidgetSounds::from_columns(sounds),
            });
        }
        buttons
    }

    /// Вкладки и их органы управления: подложка каждой вкладки и по виджету на каждую запись `SETTINGS`.
    fn build_panels_and_controls(
        assets: &Assets,
        offset: (i32, i32),
    ) -> (Vec<PanelView>, Vec<ControlView>) {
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
                    .and_then(|rel| load_picture_hd(assets, rel)),
                background_logical: page.background.clone().unwrap_or_default(),
                origin: (page.region.x0 + offset.0, page.region.y0 + offset.1),
            });
            for spec in SETTINGS.iter().filter(|spec| spec.tab == tab) {
                let Some(widget) = page.widget(spec.widget) else {
                    continue;
                };
                let (art, logicals) = match spec.control {
                    // Картинки состояний берутся с модели ДВИЖКА, а не с проекции: проекция отфильтровывает пустые пути, а пустое `static_image0` — ровно тот факт, из-за которого невыбранный флажок ничего не рисует.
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
                                            load_picture_hd(assets, rel)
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
                                    load_picture_hd(assets, &track)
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
        (panels, controls)
    }

    /// Панель сейвов: таблица `SaveLoad`, строки списка, картинки и гарнитура подписей.
    fn build_save_load_panel(assets: &Assets, offset: (i32, i32)) -> SaveLoadParts {
        // Панель сейвов (`Scripts/interface/SaveLoad.txt`). Таблица объявляет подложку `save.tga` (лист 53,77,415,365 — в той же системе координат, что вкладки: их виджеты лежат в координатах диалога без сдвига на угол листа, см. [`ControlView`]), ОДНУ строку-шаблон `slot` и `selection`-маркер того же размера. Список рисуется кодом оригинала (`sub_47D1A0`: восемь строк, шаг «высота + 5px» через [`SAVE_LOAD_ROW_GAP`]); все строки влезают в панель, прокрутки в оригинале нет.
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
        // Гарнитура/цвет подписей — из тела поля правки (`edit_font msg_b`, `edit_color 16768375` = тёплый жёлтый `0xFFD777`, тот же, что у строки статуса экрана загрузки). Нет таблицы/поля — подписи рисуются умолчанием.
        let (save_load_face, save_load_color) = save_load_table
            .as_ref()
            .and_then(|table| table.model.widget("edit"))
            .and_then(|widget| match &widget.body {
                Body::Edit(edit) | Body::MultiEdit(edit) => {
                    Some((edit.style.font.clone(), edit.style.color))
                }
                _ => None,
            })
            .map_or((String::from("msg_b"), 0x00FF_D777), |(font, color)| {
                (font, color)
            });
        // Ресурсы CPU-пути: картинки панели и гарнитура подписей. Всё промахом — панель просто рисует меньше, как и при «нет таблицы».
        let mut save_load_resources = UiResources::new();
        for logical in [&backdrop_logical, &selection_logical] {
            if logical.is_empty() {
                continue;
            }
            if let Ok(image) = assets.texture_rgba(logical) {
                save_load_resources.insert_picture(logical, image);
            }
        }
        // Две гарнитуры: поле правки (`edit_font`) и строки (`msg_s`, {ДИЗ} `0x47D361`).
        for face in [save_load_face.as_str(), SAVE_LOAD_ROW_FACE] {
            if face.is_empty() {
                continue;
            }
            if let Some(font) = crate::model::font_mgr::load_face(assets, face) {
                save_load_resources.insert_font(face, font);
            }
        }
        crate::shell::ui_composite::load_hd_pictures(
            assets,
            &mut save_load_resources,
            [backdrop_logical.as_str(), selection_logical.as_str()],
        );
        // Размер листа (куда доходит мышь) и ширина поля правки (предел набора по ширине).
        let sheet_size = save_load_table.as_ref().map_or((0, 0), |table| {
            (
                table.region.x1 - table.region.x0,
                table.region.y1 - table.region.y0,
            )
        });
        let edit_width = save_load_table
            .as_ref()
            .and_then(|table| table.widget("edit"))
            .map_or(i32::MAX, |widget| widget.region.x1 - widget.region.x0);
        // ≙ `sub_4809B0(1)`: `sub_479AC0("os_quicksave")` — подпись быстрых строк в стратегии записи.
        let quick_label = std::fs::read(assets.asset("scripts/logic/str_res.txt"))
            .ok()
            .and_then(|bytes| crate::data::str_res::StringTable::parse("str_res.txt", &bytes).ok())
            .map(|strings| strings.get("os_quicksave").trim().to_owned())
            .unwrap_or_default();
        // Подписи строк панель получает от хоста ([`Self::refresh_save_slots`]); при открытии каталог ещё не читался — пустой список, панель рисует подложку и всё.
        let save_load = SaveLoadPanel::new(
            // Режимы 1 и 2 ставят стратегию ЗАГРУЗКИ ({ДИЗ} `setMode` → `sub_4809B0(2)`, `0x48092D`/`0x4808B8`); режим 2 открывается сразу на панели, режим 1 приходит на неё кнопкой `save`/`load`, которая ставит свою стратегию. Режим 0 панель не показывает.
            SaveLoadStrategy::Load,
            row_rects,
            sheet_size,
            quick_label,
            edit_width,
        );
        SaveLoadParts {
            origin: save_load_origin,
            backdrop_logical,
            selection_logical,
            resources: save_load_resources,
            face: save_load_face,
            color: save_load_color,
            panel: save_load,
        }
    }

    /// Заново центрирует диалог для холста `(width, height)`.
    ///
    /// {ВЫВОД ПОРТА}, и другой, нежели округление в [`Self::open`]. `sub_45CAF0` центрирует дочерний диалог в РОДИТЕЛЕ — 800×600 для `OptionsMenu`, но лист HUD `GameScreen.txt` — `0,0,640,480`, так что экземпляр уровня центрировался бы в коробке 640×480. У порта вообще нет фиксированного разрешения интерфейса: `apply_anchors` и `Hud::layout` растягивают каждый внутриигровой лист на ЖИВОЕ окно, а каждый внутриигровой hit-test идёт в пикселях окна. Центрирование в окне согласованно; иначе диалог оказался бы в левом верхнем квадранте окна 1280×720.
    ///
    /// Дёшево звать каждый кадр: сравнение и самое большее один сдвиг на прямоугольник.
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

    /// Множитель арта диалога (рамка): больше 1, если у рамки нашлась HD-версия; по нему хозяин выбирает множитель холста.
    #[must_use]
    pub fn art_scale(&self) -> u32 {
        self.frame.as_ref().map_or(1, |frame| frame.scale)
    }

    /// Шов headless-прогона: вшитый при [`Self::open`] режим диалога ([`GameScene::debug_options_mode`](crate::level::scene::GameScene::debug_options_mode) различает окно игрока и окно конца игры).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn mode(&self) -> OptionsMode {
        self.mode
    }

    /// Кнопка `index` видна и ловит мышь: её пускает режим и панель ([`button_visible`]), и её не накрывает открытая панель сейвов. {ВЫВ ПОРТА} панель — ребёнок диалога, добавленный после виджетов листа `OptionsScreen`, и рисуется поверх них; у «Власти Закона» с `PoLmis` лист `SaveLoad.txt` (`9,23,364,324`) накрывает вкладки (`y 62..86`), а подложка `save.tga` непрозрачная — вкладок под ней не видно и щелчок до них не доходит. У ремастера и стока лист вкладок не задевает.
    pub(super) fn button_live(&self, index: usize) -> bool {
        let button = &self.buttons[index];
        if !button_visible(self.mode, self.active, button.name) {
            return false;
        }
        if self.active != Panel::SaveLoad {
            return true;
        }
        let (left, top) = self.save_load_origin;
        let (width, height) = self.save_load.sheet_size;
        let rect = button.hotspot.rect;
        let covered =
            rect.l < left + width && rect.r > left && rect.t < top + height && rect.b > top;
        !covered
    }

    /// Шов headless-прогона: прямоугольник ВИДИМОЙ кнопки по имени, в пикселях кадра (после [`Self::layout`]). `None` — такой кнопки нет или она невидима в текущем режиме и на текущей панели (`button_visible`): клик по спрятанной кнопке — то же «никуда», что у оригинала, где спрятанный виджет не получает событий. От `Self::button_rect` отличается дважды: тот не фильтрует по видимости и не перекладывает диалог.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn visible_button_rect(&mut self, name: &str, width: i32, height: i32) -> Option<[i32; 4]> {
        self.layout(width, height);
        let index = (0..self.buttons.len())
            .find(|&index| self.buttons[index].name == name && self.button_live(index))?;
        let button = &self.buttons[index];
        let rect = button.hotspot.rect;
        Some([rect.l, rect.t, rect.r, rect.b])
    }

    /// Шов headless-прогона: ВСЕ живые кнопки диалога в текущем режиме/панели, в пикселях кадра — то, что [`crate::shell::scenes::MenuScene::buttons`] добавляет к хотспотам формы: диалог модален НАД формой, его кнопки — единственный путь из `OptionsMenu`, и без этого шва `click ui cancel` снаружи не видит цели.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn visible_buttons(&mut self, width: i32, height: i32) -> Vec<(String, [i32; 4])> {
        BUTTON_NAMES
            .iter()
            .filter_map(|name| {
                self.visible_button_rect(name, width, height)
                    .map(|rect| ((*name).to_owned(), rect))
            })
            .collect()
    }

    /// Пересинхронизация четырёх конструкторов вкладок (`sub_47FFE0` Video, `sub_47FCD0` Audio, `sub_47FED0` System, `sub_47FDB0` Camera): перечитывает каждую рисуемую позицию из реестра. Запускается раз при открытии и снова после `cancel`.
    pub(super) fn resync(&mut self, config: &SystemConfig) {
        for rec in 0..self.values.len() {
            self.values[rec] = options::from_config(rec, config);
        }
    }

    /// Экранный прямоугольник виджета одной записи или `None`, если на поставочной странице такого виджета нет.
    ///
    /// Нужна собственному тесту [`crate::shell::scenes`], который ведёт этот диалог СНАРУЖИ (через `MenuScene`, как игрок) и иного способа прицелить клик в флажок не имеет — альтернатива, зашитая пара пикселей, молча перестаёт что-либо значить в день, когда таблица изменится.
    #[cfg(test)]
    pub(crate) fn control_rect(&self, rec: usize) -> Option<Rect> {
        self.controls
            .iter()
            .find(|control| control.rec == rec)
            .map(|control| control.rect)
    }

    /// РИСУЕМАЯ позиция одной записи в единицах ползунка — то, что держит [`Self::values`]. Для тестов, которым надо доказать, что поставленная, но не применённая правка пережила что-то, чего из реестра не видно по построению (сеттер его не пишет).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn staged_value(&self, rec: usize) -> f32 {
        self.values[rec]
    }

    /// Экранный прямоугольник одной именованной кнопки — для тех же тестов снаружи внутрь, что у [`Self::control_rect`].
    #[cfg(test)]
    pub(crate) fn button_rect(&self, name: &str) -> Option<Rect> {
        self.buttons
            .iter()
            .find(|button| button.name == name)
            .map(|button| button.hotspot.rect)
    }

    /// Открытая страница и нарисована ли какая-нибудь кнопка УДЕРЖИВАЕМОЙ.
    ///
    /// Обе нужны кликовым тестам, которые хосты ([`crate::shell::scenes`], [`crate::level::scene`]) ведут снаружи, как игрок: оттуда не видно ни исхода клика по вкладке, ни кнопки, оставшейся в нажатой картинке после Alt-Tab.
    #[cfg(test)]
    pub(crate) fn panel(&self) -> Panel {
        self.active
    }
}

/// Панель, на которой `sub_4807E0` открывает диалог: режим 0 — `Video` (`+0x54`, {ДИЗ} `0x48098D`), режим 1 — подсказка (`+0x64`, `0x480918`), режим 2 — сейвы (`+0x68`, `0x480890`).
fn opening_panel(mode: OptionsMode) -> Panel {
    match mode {
        OptionsMode::Options => Panel::Video,
        OptionsMode::InGame => Panel::Tip,
        OptionsMode::LoadOnly => Panel::SaveLoad,
    }
}
