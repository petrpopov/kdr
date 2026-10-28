//! Интерфейс: журнал, новости, база данных, горячая линия.

use crate::level::scene::*;

impl GameScene {
    // Пользовательский дневник — контроллер `sub_58ED90`.

    /// ≙ `sub_58ED90` (слот 2 активного листа JournalSheet): команды 0–3 — кнопки `newtheme`/`deltheme`/`newentry`/`delentry` (`sub_4719E0`), 5/6 — принятие ввода (`sub_470830(..., 0)`), 7 — отмена (`sub_470830(..., 1)`).
    /// Пустой текст НЕ фильтруется: у команд 5/6 `sub_58ED90` нет гейта на `string::empty` (в отличие от `add_news`), запись с пустой строкой — поведение оригинала.
    pub(in crate::level::scene) fn journal_sheet_command(&mut self, code: u8) {
        match code {
            // 0 `newtheme`: редактор заголовка, `sub_470CF0(node, 0, "")`.
            0 => self.journal.editor_open(JournalEditorKind::Header),
            // 1 `deltheme`: тема выбрана → вопрос → удалить и выбрать следующую.
            1 => {
                let theme_selected = crate::logic::pol::runtime::peek(|runtime| {
                    runtime.journal().diary().themes().count() > 0
                });
                if theme_selected.unwrap_or(false) {
                    // Редактор темы и вопрос удаления не сосуществуют: `sub_470830(...,1)` закрывает редактор раньше, чем `sub_550A90` поднимает бокс (`sub_58ED90`/`sub_472AC0`); иначе ОК/ОТМЕНА редактора остались бы НАД вопросом Да/Нет.
                    self.journal.editor_close();
                    self.ask_journal_erase_question("jf_can_erase_theme", JournalEraseKind::Theme);
                }
            }
            // 2 `newentry`: редактор содержимого, только под выбранной темой.
            2 => {
                let theme_selected = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    themes
                        .get(self.journal.theme.min(themes.len().saturating_sub(1)))
                        .map(|theme| theme.id)
                });
                if theme_selected.flatten().is_some() {
                    self.journal.editor_open(JournalEditorKind::Content);
                }
            }
            // 3 `delentry`: запись выбрана → вопрос → удалить и показать соседнюю.
            3 => {
                let entry_selected = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    themes
                        .get(self.journal.theme.min(themes.len().saturating_sub(1)))
                        .map_or(0, |theme| diary.entries_of(theme.id).count())
                });
                if entry_selected.unwrap_or(0) > 0 {
                    // Как в ветке 1: редактор и вопрос не сосуществуют.
                    self.journal.editor_close();
                    self.ask_journal_erase_question("jf_can_erase_entry", JournalEraseKind::Entry);
                }
            }
            // 5 принять заголовок: добавить тему (parent=0, flag=0) и выбрать её (`sub_593180` + `sub_5910A0`).
            5 => {
                let text = std::mem::take(&mut self.journal.editor_text);
                let new_id = crate::logic::pol::runtime::with(&self.level.assets, |runtime| {
                    runtime.journal_add_user_theme(&text)
                });
                self.journal.select_theme_by_id(new_id);
                self.journal.editor_close();
            }
            // 6 принять текст: запись под ВЫБРАННОЙ темой (`**(this+5)`), выбрать новую.
            6 => {
                let text = std::mem::take(&mut self.journal.editor_text);
                let theme_id = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    themes
                        .get(self.journal.theme.min(themes.len().saturating_sub(1)))
                        .map(|theme| theme.id)
                })
                .flatten();
                if let Some(theme_id) = theme_id {
                    let entry_id =
                        crate::logic::pol::runtime::with(&self.level.assets, |runtime| {
                            runtime.journal_add_user_entry(theme_id, &text)
                        });
                    self.journal.select_entry_by_id(entry_id);
                }
                self.journal.editor_close();
            }
            // 7 отмена (`cancel` / Esc: `sub_471CC0` → `sub_470830(..., 1)`).
            7 => self.journal.editor_close(),
            _ => {}
        }
    }

    /// Клавиатура редактора ≙ DirectInput → тело `edit`. Пока редактор открыт, клавиатура идёт сюда (J просто печатается); `Esc` отменяет РЕДАКТОР, не журнал (`sub_471CC0`: сначала `sub_470830(...,1)`, закрытие журнала — слот 3 — только при закрытом редакторе).
    /// Символы печатает [`UiEvent::Text`] (winit с учётом раскладки, ≙ WM_CHAR). Физическая клавиша приходит двумя событиями (`Key`, затем `Text`), поэтому `Key` отвечает только за команды буфера (Esc/Backspace/Enter) и съедает остальное. Управляющие символы внутри `Text` ("\r", "\x7f", "\x1b") в буфер не пишутся, иначе Enter/Backspace/Esc сработали бы дважды.
    pub(in crate::level::scene) fn pump_journal_editor(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use winit::keyboard::KeyCode;
        match event {
            UiEvent::Text(text) => {
                let typed = self.journal.type_text(text);
                // Печать перерисовывает буфер; клавиша съедается всегда: при вводе журнал команд не исполняет.
                Some(if typed {
                    SceneCmd::Redraw
                } else {
                    SceneCmd::Continue
                })
            }
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat,
            } => {
                if *repeat {
                    return Some(SceneCmd::Continue);
                }
                match code {
                    // DIK 0x01 — отмена редактора (`sub_471CC0` → `sub_470830(..., 1)`).
                    KeyCode::Escape => {
                        self.journal_sheet_command(7);
                        Some(SceneCmd::Redraw)
                    }
                    // DIK 0x0E — забой.
                    KeyCode::Backspace => {
                        self.journal.editor_text.pop();
                        Some(SceneCmd::Redraw)
                    }
                    // DIK 0x1C: в многострочном поле перенос (`multiedit`), в однострочном (`edit_length = 100`) ничего: «принять» — только `ok`/`cancel`.
                    KeyCode::Enter if self.journal.editor == Some(JournalEditorKind::Content) => {
                        self.journal.editor_text.push('\n');
                        Some(SceneCmd::Redraw)
                    }
                    // Незнакомая клавиша съедается; её символы придут следом через `UiEvent::Text`.
                    _ => Some(SceneCmd::Continue),
                }
            }
            // Мышь и прочее идёт своим ходом: `ok`/`cancel` — статики листа.
            _ => None,
        }
    }

    /// Маркер флага под точкой — индекс в [`Navigation::flags`], `None` мимо всех. Точка маркера живёт в системе КАРТИНКИ карты, а она центрируется в `level_map` ([`Self::interface_overlay`]) — тот же пересчёт.
    pub(in crate::level::scene) fn navigation_flag_under(&self, x: i32, y: i32) -> Option<usize> {
        let sheet = self.ui.in_game_screens.get("NavigationSheet")?;
        let (sheet_x, sheet_y) = sheet.origin();
        let (journal_x, journal_y) = self.ui.in_game_screens.get("JournalScreen")?.origin();
        let widget = sheet.widget("level_map")?;
        let (left, top, right, bottom) = widget.region.bounds();
        let rect = [
            left + sheet_x + journal_x,
            top + sheet_y + journal_y,
            right + sheet_x + journal_x,
            bottom + sheet_y + journal_y,
        ];
        // Левый-верхний угол центрированной картинки; пока она не загружена — от угла виджета (клик раньше первого кадра не ждём).
        let (mut map_left, mut map_top) = (rect[0], rect[1]);
        if let Some(map) = self
            .navigation
            .map
            .as_ref()
            .and_then(|map| self.ui.resources.picture(map))
        {
            map_left += (rect[2] - rect[0] - map.logical_width() as i32) / 2;
            map_top += (rect[3] - rect[1] - map.logical_height() as i32) / 2;
        }
        // Маркер 24×24 ([КОРПУС] Flags/*.tga) рисуется ЦЕНТРОМ в (x, y).
        self.navigation.flags.iter().position(|flag| {
            (x - map_left - flag.x).abs() <= 12 && (y - map_top - flag.y).abs() <= 12
        })
    }

    /// Поднять модальный `FlagDescScreen` — `sub_471560` (фаза 3 по Flag) → `sub_45DCF0`: лист позиционируется относительно журнала `+(238, 124)`, `sub_45EE50` заполняет `content`, картинка места (`Levels/Places/<image>.tga`) идёт в `image_place` натуральным размером по центру ([`UiBuilder::picture_centered`](crate::level::ui::UiBuilder::picture_centered)). Ввод (`45F7E0`) — в [`Self::pump_flag_desc`].
    pub(in crate::level::scene) fn flag_desc_open(&mut self, flag_index: usize) {
        let flag_owned = self
            .navigation
            .flags
            .get(flag_index)
            .map(|flag| (flag.description.clone(), flag.image.clone()));
        let Some((description, place_image)) = flag_owned else {
            return;
        };
        let path = self.level.assets.screen_file("FlagDescScreen");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!(
                "kdrport interface: no FlagDescScreen.txt ({})",
                path.display()
            );
            return;
        };
        let Ok(mut screen) = crate::logic::interface::Screen::parse("FlagDescScreen.txt", &bytes)
        else {
            eprintln!("kdrport interface: FlagDescScreen.txt не парсится");
            return;
        };
        screen.resolve_tips(&self.level.strings);
        set_widget_text(&mut screen, "content", description);
        // Ресурсы листа берутся сразу: окно должно быть нарисовано целиком в первом же кадре.
        let screen_assets = crate::level::ui::screen_assets(&screen);
        for face in screen_assets.fonts {
            self.ensure_font(&face);
        }
        for picture in screen_assets.pictures {
            self.ensure_picture(&picture);
        }
        // Позиция ≙ `sub_471560`: `(*(journal+84)+16) + 238` / `+20` + 124.
        let (journal_x, journal_y) = self
            .ui
            .in_game_screens
            .get("JournalScreen")
            .map(crate::logic::interface::Screen::origin)
            .unwrap_or((0, 0));
        let offset = (journal_x + 238, journal_y + 124);
        let image = if place_image.is_empty() {
            None
        } else {
            let picture = format!(
                "pictures/interface/JournalScreen/Levels/Places/{}.tga",
                place_image
            );
            self.ensure_picture(&picture);
            Some(picture)
        };
        self.navigation.flag_desc = Some(FlagDescWindow {
            screen,
            offset,
            image,
        });
    }

    /// Ввод модального окна флага ([`Navigation::pump_flag_desc`]).
    pub(in crate::level::scene) fn pump_flag_desc(&mut self, event: &UiEvent) -> Option<SceneCmd> {
        self.navigation
            .pump_flag_desc(event, self.input.cursor_screen)
    }

    // HotLine — контекстные подсказки журнала.

    /// Кадровый расчёт подсказки — место `sub_471D80`: порт считает раз в кадр из [`Self::sync_in_game_screens`], оригинал — на движении мыши. Текст меняется ТОЛЬКО при смене ключа (хвост `sub_470080`), промах гасит строку.
    pub(in crate::level::scene) fn sync_hot_line(&mut self) {
        self.database.ensure_hot_line(&self.level);
        let mut text = String::new();
        if self.ui.screens.current_name() == Some("JournalScreen")
            && self.navigation.flag_desc.is_none()
            && self.journal.question.is_none()
        {
            if let Some((x, y)) = self.input.cursor_screen {
                let (x, y) = (x as i32, y as i32);
                if let Some(journal) = self.ui.in_game_screens.get("JournalScreen") {
                    let frame_hit = journal.hit_test(x, y).map(|widget| widget.name.clone());
                    // Виджет окна журнала — контекст активного листа + имя (`sub_471D80`). Мимо виджетов окна — активный лист со сдвигом окна, как в [`Self::screen_click`].
                    let (widget, sheet) = if let Some(name) = frame_hit {
                        (Some(name), None)
                    } else {
                        let (journal_x, journal_y) = journal.origin();
                        let sheet = journal_active_sheet(self.ui.screen_page)
                            .and_then(|sheet| self.ui.in_game_screens.get(sheet));
                        match sheet {
                            Some(sheet) => (
                                sheet
                                    .hit_test(x - journal_x, y - journal_y)
                                    .map(|widget| widget.name.clone()),
                                Some(sheet.name.as_str()),
                            ),
                            None => (None, None),
                        }
                    };
                    if let Some(widget) = widget {
                        let candidates = self.database.hot_line_candidates(
                            journal_active_sheet(self.ui.screen_page),
                            self.navigation.mode,
                            &widget,
                            sheet,
                        );
                        text = self.database.hot_line_lookup(&candidates);
                    }
                }
            }
        }
        if self.database.hot_line_key != text {
            self.database.hot_line_key = text.clone();
            if let Some(screen) = self.ui.in_game_screens.get_mut("JournalScreen") {
                set_widget_text(screen, "hot_line", text);
            }
        }
    }

    /// Модальный вопрос удаления — `sub_550A90` ≙ [`QuestionBox::open`](crate::shell::question_box::QuestionBox::open) поверх журнала, текст из `str_res.txt`. Нет ключа или таблицы — вопроса нет и удаление не начинается. Ресурсы коробки прогреваются сразу, как у вопроса выхода.
    pub(in crate::level::scene) fn ask_journal_erase_question(
        &mut self,
        key: &str,
        kind: JournalEraseKind,
    ) {
        if self.journal.question.is_some() || self.questions.menu.is_some() {
            return;
        }
        let (width, height) = self.ui_canvas_i32();
        if let Some(question) = crate::shell::question_box::QuestionBox::open(
            &self.level.assets,
            &self.level.strings,
            key,
            (width, height),
        ) {
            let assets = question.assets();
            for face in assets.fonts {
                self.ensure_font(&face);
            }
            for picture in assets.pictures {
                self.ensure_picture(&picture);
            }
            self.journal.question = Some((question, kind));
        }
        // Вопрос не построился — команда не исполняется: без таблицы оригинал убивает форму раньше, чем что-то удалится.
    }

    /// Насос вопроса удаления журнала ([`JournalUi::pump_question`]).
    pub(in crate::level::scene) fn pump_journal_question(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        self.journal
            .pump_question(event, self.input.cursor_screen, &self.level)
    }

    // Полный журнал: вкладка database (реестр знаний).
}

/// Три вкладки `JournalScreen` в порядке кнопок на листе: лист каждой и `static`, чей зажжённый вид отмечает текущую.
/// Страница листа новостей — без кнопки-вкладки (в `JournalScreen.txt` её нет): вход — `591A70` при непрочитанных новостях и повторный клик активной вкладки (код 4 у `4717E0`). Вне `JOURNAL_TABS`, поэтому ни одна вкладка не подсвечена.
pub(in crate::level::scene) const JOURNAL_NEWS_PAGE: usize = 3;

pub(in crate::level::scene) const JOURNAL_TABS: [(&str, &str); 3] = [
    ("database", "DatabaseSheet"),
    ("journal", "JournalSheet"),
    ("navigation", "NavigationSheet"),
];

/// Все ЧЕТЫРЕ листа-ребёнка `JournalScreen` — вкладки и лист новостей. [`GameScene::layout_in_game_screens`] их не центрирует: у оригинала все четверо — дети журнала (`sub_46ECB0` кладёт их через `sub_45CDC0`), едут с ним, и `Self::interface_overlay` рисует их со смещением окна журнала. Центрированный `NewsSheet` уезжал с авторского места (140,81) на центр окна.
pub(in crate::level::scene) const JOURNAL_SHEETS: [&str; 4] = [
    "JournalSheet",
    "DatabaseSheet",
    "NavigationSheet",
    "NewsSheet",
];

/// Лист журнала на странице `page`: одна из трёх вкладок или лист новостей. ЕДИНСТВЕННЫЙ источник выбора листа: рисование ([`GameScene::interface_overlay`]) и клик ([`GameScene::screen_click`]) спрашивают его одинаково, иначе новости рисуются там, где не кликаются.
#[must_use]
pub(in crate::level::scene) fn journal_active_sheet(page: usize) -> Option<&'static str> {
    if page == JOURNAL_NEWS_PAGE {
        Some("NewsSheet")
    } else {
        JOURNAL_TABS.get(page).map(|(_, sheet)| *sheet)
    }
}

/// Карточка одной записи вкладки `database` — то, что `sub_472150` раскладывает по виджетам: `name` ← имя, `text` ← описание, `left`/`right` ← подписи и значения статов (через `\n`), `banner` — путь `image_place` (`<каталог><имя>.tga`, каталог — `sub_45C260`, имя — [`crate::logic::handbook::HandbookCatalog::picture_stem`]: у вещей `item_shader`, у прочих `sys_name`).
pub(in crate::level::scene) struct DatabaseCard {
    pub(in crate::level::scene) name: String,
    pub(in crate::level::scene) description: String,
    pub(in crate::level::scene) stats: Vec<(String, String)>,
    pub(in crate::level::scene) banner: String,
}

/// Таблица точек карт вкладки navigation — `Scripts/interface/Flags.txt`, колонки `level color xy hint image description` {ДАН}. ≙ `off_6F2678 = "scripts/interface/Flags.txt"` в `sub_46E790` (конструктор NavigationSheet).
pub(in crate::level::scene) const NAVIGATION_FLAG_TABLE: &str = "Flags";

/// Таблица подсказок журнала ≙ `scripts/interface/HotLine.txt` (строка `0x6869C8`, читается конструктором формы журнала). Колонки после `name` — ключи контекстов (`news`, `database`, `database.outfit`, …, `default`), строки — имена виджетов или суффиксы (`NewsSheet.channel`); ячейка — подсказка.
pub(in crate::level::scene) const HOT_LINE_TABLE: &str = "HotLine";

/// Строка [`NAVIGATION_FLAG_TABLE`] — точка на карте уровня.
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct NavigationFlagRow {
    /// `level` — sys_name карты.
    pub level: String,
    /// Цвет маркера: картинка `Levels/Flags/<color>_n.tga`.
    pub color: String,
    /// `x` в системе картинки карты {ДАН} (`xy` = «378,254»).
    pub x: i32,
    /// `y` там же.
    pub y: i32,
    /// Текст `FlagDescScreen` (`sub_46E790` кладёт в `Flag+17`, `sub_471560` передаёт в `sub_45DCF0` → `sub_45EE50` → `content`).
    pub description: String,
    /// Базовое имя картинки места `Levels/Places/<image>.tga` (`sub_46E790`: `+23`, центрируется в `image_place`).
    pub image: String,
}

/// Точка, отобранная для ТЕКУЩЕГО уровня, — то, что рисует кадр.
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct NavigationFlag {
    /// Путь маркера `pictures/interface/JournalScreen/Levels/Flags/<color>_n.tga`.
    pub picture: String,
    /// `x` от левого края картинки карты.
    pub x: i32,
    /// `y` от верхнего края.
    pub y: i32,
    /// Описание флага для `FlagDescScreen` ([`NavigationFlagRow`]).
    pub description: String,
    /// Картинка места для того же окна.
    pub image: String,
}

/// Какой из двух `edit`-виджетов JournalSheet открыт — аргумент `sub_470CF0` (0 = заголовок темы, 1 = содержимое записи); `Header` ≙ `sub_470CF0(node, 0, …)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum JournalEditorKind {
    /// `newtheme` → команда 5: заголовок новой темы (`theme_edit`).
    Header,
    /// `newentry` → команда 6: текст записи под выбранной темой (`content_edit`).
    Content,
}

/// Чьё удаление спрашивают — команды 1/3 `sub_58ED90`, тексты вопросов в `str_res.txt` (`jf_can_erase_theme`, `jf_can_erase_entry`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum JournalEraseKind {
    /// Команда 1 (`deltheme`): убрать тему вместе с записями (`Diary::remove`).
    Theme,
    /// Команда 3 (`delentry`): убрать одну запись.
    Entry,
}

/// Поднятый `FlagDescScreen` — контент и картинка флага (`sub_45EE50`), позиция относительно журнала (`sub_471560`: `journal + (238, 124)`). Пока висит, ест весь ввод (`45F7E0`); колесо над окном съедается — прокрутки текстбокса в порту нет.
pub(in crate::level::scene) struct FlagDescWindow {
    /// Лист `FlagDescScreen.txt`, разобранный на окно (ok/content/image_place).
    pub(in crate::level::scene) screen: crate::logic::interface::Screen,
    /// Сдвиг листа ≙ `(journal.left + 238, journal.top + 124)`.
    pub(in crate::level::scene) offset: (i32, i32),
    /// Картинка места — поверх `image_place` натуральным размером по центру ([`UiBuilder::picture_centered`](crate::level::ui::UiBuilder::picture_centered) ≙ `sub_45EE50`).
    pub(in crate::level::scene) image: Option<String>,
}

/// Карта эпизода — runtime-диалог `MapEpisode<эпизод+1>` (`sub_471FB0`): фон `map.tga` и статик-метка на каждый уровень эпизода с картинками `_n`/`_s` (текущий подсвечен `_s`, `sub_4728C0`).
pub(in crate::level::scene) struct EpisodeMap {
    /// Фон ≙ виджет `background`: картинка и регион.
    pub(in crate::level::scene) background: String,
    pub(in crate::level::scene) background_region: crate::logic::interface::Region,
    /// Метки уровней: имя виджета ≙ sys_name уровня.
    pub(in crate::level::scene) markers:
        Vec<(String, crate::logic::interface::Region, String, String)>,
}

impl EpisodeMap {
    /// Разобрать `MapEpisode<N>.txt` (N = эпизод + 1, `sprintf "%s%d"` в `sub_471FB0`). Нечитаемая таблица — `None`: карта молча не показывается, как у оригинала без файла (`sub_45C8F0` бросает и убивает форму — порт тише, но живее).
    pub(in crate::level::scene) fn load(
        assets: &crate::data::Assets,
        episode: i32,
    ) -> Option<EpisodeMap> {
        let path = assets.screen_file(&format!("MapEpisode{}", episode + 1));
        let bytes = std::fs::read(path).ok()?;
        let screen = crate::logic::interface::Screen::parse("MapEpisode.txt", &bytes).ok()?;
        let background = screen.widget("background")?;
        let background_region = background.region.clone();
        let background_image = background.image.clone().unwrap_or_default();
        let markers = screen
            .widgets
            .iter()
            .filter(|widget| widget.name != "background")
            .map(|widget| {
                (
                    widget.name.clone(),
                    widget.region.clone(),
                    widget.image.clone().unwrap_or_default(),
                    // `_s`-картинка — state 1 статики (`static_image1`), подсветка текущего.
                    match &widget.body {
                        crate::logic::interface::Body::Static(art) => {
                            art.images.get(1).cloned().unwrap_or_default()
                        }
                        _ => String::new(),
                    },
                )
            })
            .collect();
        Some(EpisodeMap {
            background: background_image,
            background_region,
            markers,
        })
    }
}
