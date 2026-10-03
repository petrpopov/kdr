//! Интерфейс: журнал, новости, база данных, горячая линия.

use crate::level::scene::*;

impl GameScene {
    /// Доки нескольких методов в одном блоке (первый — `next_hero`/`prev_hero`, последний —
    /// `news_navigate`). `next_hero`/`prev_hero` — чей инвентарь на торговле: список
    /// [`Self::trade_heroes_in_radius`] (бойцы в `5.0` от торговца, `dword_710C18`), шаг
    /// [`crate::logic::trade::scroll_hero`]; выделение — через [`Self::select`] (камера/HUD/оверлей
    /// едут за ним); пустой список — молча. Навигация по квестовому логу ≙ команды листа дневника
    /// `sub_58E9A0` (`0x58E9A0`): сдвиг темы на `theme` и записи на `entry` (-1/0/+1); 0/1
    /// (up/down) → `sub_593180` = ЗАПИСЬ, 2/3 → `sub_591CE0` = ТЕМА; границы ЗАЦИКЛЕНЫ в группе
    /// (`sub_58CD00`/`sub_58CD80`; кламп — изобретение порта); смена темы сбрасывает запись
    /// (`sub_5910A0`, `0x5910A0`); пустой журнал мёртв, хранилище читается через `peek`.
    /// `news_navigate` ≙ `sub_58EAF0`: 0/1 — циклический канал (distinct-заголовки пула), 2/3 —
    /// запись внутри канала; пустой пул — молча.
    pub(in crate::level::scene) fn news_navigate(&mut self, code: u8) {
        let items: Vec<(String, bool)> = crate::logic::pol::runtime::peek(|runtime| {
            runtime
                .news()
                .items()
                .iter()
                .map(|item| (item.channel.clone(), item.shown))
                .collect()
        })
        .unwrap_or_default();
        let Some(cursor) = items.get(self.journal.news_cursor.min(items.len().saturating_sub(1)))
        else {
            return;
        };
        let current_channel = cursor.0.as_str();
        match code {
            // Соседний distinct-канал: его первый элемент.
            0 | 1 => {
                let mut channels: Vec<(String, usize)> = Vec::new();
                for (index, (channel, _)) in items.iter().enumerate() {
                    if channels.last().map_or(true, |(seen, _)| seen != channel) {
                        channels.push((channel.clone(), index));
                    }
                }
                if channels.is_empty() {
                    return;
                }
                let position = channels
                    .iter()
                    .position(|(channel, _)| channel == current_channel)
                    .unwrap_or(0);
                // Циклично: следующий = +1, предыдущий = −1 (через len-1 по модулю).
                let step = if code == 0 { 1 } else { channels.len() - 1 };
                let target = (position + step) % channels.len();
                self.journal.news_cursor = channels[target].1;
            }
            // Запись внутри канала (циклично).
            2 | 3 => {
                let same: Vec<usize> = items
                    .iter()
                    .enumerate()
                    .filter(|(_, (channel, _))| channel == current_channel)
                    .map(|(index, _)| index)
                    .collect();
                if same.len() < 2 {
                    return;
                }
                let position = same
                    .iter()
                    .position(|&index| index == self.journal.news_cursor)
                    .unwrap_or(0);
                let step = if code == 3 { 1 } else { same.len() - 1 };
                self.journal.news_cursor = same[(position + step) % same.len()];
            }
            _ => {}
        }
    }

    pub(in crate::level::scene) fn journal_navigate(&mut self, theme: isize, entry: isize) {
        let theme_pos = self.journal.theme;
        let entry_pos = self.journal.entry;
        let counts = crate::logic::pol::runtime::peek(|runtime| {
            let diary = runtime.journal().diary();
            let themes: Vec<_> = diary.themes().collect();
            let theme_count = themes.len();
            let entry_count = themes
                .get(theme_pos.min(theme_count.saturating_sub(1)))
                .map_or(0, |chosen| diary.entries_of(chosen.id).count());
            (theme_count, entry_count)
        });
        let Some((theme_count, entry_count)) = counts else {
            return;
        };
        if theme_count == 0 {
            return;
        }
        if theme != 0 {
            // Оригинал ЗАЦИКЛИВАЕТ: `next` за концом группы — seek к началу, `prev` перед началом — проход до конца (тела `sub_58CD00`/`sub_58CD80`).
            let next = ((theme_pos as isize) + theme).rem_euclid(theme_count as isize) as usize;
            if next != theme_pos {
                self.journal.theme = next;
                // Новая тема — первая запись (`sub_5910A0`).
                self.journal.entry = 0;
            }
        }
        if entry != 0 && entry_count > 0 {
            self.journal.entry =
                ((entry_pos as isize) + entry).rem_euclid(entry_count as isize) as usize;
        }
    }

    // Пользовательский дневник — контроллер `sub_58ED90`.

    /// ≙ `sub_58ED90` (слот 2 активного листа JournalSheet): команды 0–3 — кнопки `newtheme`/`deltheme`/`newentry`/`delentry` (`sub_4719E0`), 5/6 — принятие ввода (`sub_470830(..., 0)`), 7 — отмена (`sub_470830(..., 1)`).
    /// Пустой текст НЕ фильтруется: у команд 5/6 `sub_58ED90` нет гейта на `string::empty` (в отличие от `add_news`), запись с пустой строкой — поведение оригинала.
    pub(in crate::level::scene) fn journal_sheet_command(&mut self, code: u8) {
        match code {
            // 0 `newtheme`: редактор заголовка, `sub_470CF0(node, 0, "")`.
            0 => self.journal_editor_open(JournalEditorKind::Header),
            // 1 `deltheme`: тема выбрана → вопрос → удалить и выбрать следующую.
            1 => {
                let theme_selected = crate::logic::pol::runtime::peek(|runtime| {
                    runtime.journal().diary().themes().count() > 0
                });
                if theme_selected.unwrap_or(false) {
                    // Редактор темы и вопрос удаления не сосуществуют: `sub_470830(...,1)` закрывает редактор раньше, чем `sub_550A90` поднимает бокс (`sub_58ED90`/`sub_472AC0`); иначе ОК/ОТМЕНА редактора остались бы НАД вопросом Да/Нет.
                    self.journal_editor_close();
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
                    self.journal_editor_open(JournalEditorKind::Content);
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
                    self.journal_editor_close();
                    self.ask_journal_erase_question("jf_can_erase_entry", JournalEraseKind::Entry);
                }
            }
            // 5 принять заголовок: добавить тему (parent=0, flag=0) и выбрать её (`sub_593180` + `sub_5910A0`).
            5 => {
                let text = std::mem::take(&mut self.journal.editor_text);
                let new_id = crate::logic::pol::runtime::with(&self.level.assets, |runtime| {
                    runtime.journal_add_user_theme(&text)
                });
                self.journal_select_theme_by_id(new_id);
                self.journal_editor_close();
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
                    self.journal_select_entry_by_id(entry_id);
                }
                self.journal_editor_close();
            }
            // 7 отмена (`cancel` / Esc: `sub_471CC0` → `sub_470830(..., 1)`).
            7 => self.journal_editor_close(),
            _ => {}
        }
    }

    /// Открыть редактор: `sub_470CF0` прячет `theme_name`/`content`, показывает `theme_edit`/`content_edit` (один из двух) и `ok`/`cancel`. Буфер пуст: оригинал зовёт с `byte_6820FC`.
    pub(in crate::level::scene) fn journal_editor_open(&mut self, kind: JournalEditorKind) {
        self.journal.editor = Some(kind);
        self.journal.editor_text = String::new();
    }

    /// Закрыть редактор без принятия ≙ `sub_470830(..., 1)`; видимость восстановят кадровые ветки ниже, здесь только состояние.
    pub(in crate::level::scene) fn journal_editor_close(&mut self) {
        self.journal.editor = None;
        self.journal.editor_text = String::new();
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
                // `edit_length` темы = 100 (`JournalSheet.txt`); у multiedit длины нет. Сверх лимита символ отбрасывается.
                let limit = match self.journal.editor {
                    Some(JournalEditorKind::Header) => 100,
                    _ => usize::MAX,
                };
                let mut typed = false;
                for ch in text.chars() {
                    // Управляющие символы winit включает в `KeyEvent::text`, но они же идут по каналу `Key`; здесь не символы.
                    if ch.is_control() {
                        continue;
                    }
                    if self.journal.editor_text.chars().count() >= limit {
                        break;
                    }
                    self.journal.editor_text.push(ch);
                    typed = true;
                }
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
            map_left += (rect[2] - rect[0] - map.width as i32) / 2;
            map_top += (rect[3] - rect[1] - map.height as i32) / 2;
        }
        // Маркер 24×24 ([КОРПУС] Flags/*.tga) рисуется ЦЕНТРОМ в (x, y).
        self.navigation.flags.iter().position(|flag| {
            (x - map_left - flag.x).abs() <= 12 && (y - map_top - flag.y).abs() <= 12
        })
    }

    /// Поднять модальный `FlagDescScreen` — `sub_471560` (фаза 3 по Flag) → `sub_45DCF0`: лист позиционируется относительно журнала `+(238, 124)`, `sub_45EE50` заполняет `content`, картинка места (`Levels/Places/<image>.tga`) идёт в `image_place` натуральным размером по центру ([`UiBuilder::picture_centered`]). Ввод (`45F7E0`) — в [`Self::pump_flag_desc`].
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
            eprintln!("kdr interface: no FlagDescScreen.txt ({})", path.display());
            return;
        };
        let Ok(mut screen) = crate::logic::interface::Screen::parse("FlagDescScreen.txt", &bytes)
        else {
            eprintln!("kdr interface: FlagDescScreen.txt не парсится");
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

    /// Ввод модального окна — `sub_45F7E0` (клавиши) + `sub_45EA50` (ok).
    /// Видимый диалог принимает Esc/Enter/Space/NumEnter (DIK 01/1C/39/9C) и съедает их
    /// флаги; `ok` закрывает по отпусканию (фаза 3); колесо передаётся текстбоксу, когда
    /// курсор над `content` — порт колесо только съедает (скролл-смещение текстбокса
    /// нигде не рисуется). Всё остальное — Continue (съедено).
    pub(in crate::level::scene) fn pump_flag_desc(&mut self, event: &UiEvent) -> Option<SceneCmd> {
        use winit::keyboard::KeyCode;
        match event {
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat: false,
            } => match code {
                KeyCode::Escape | KeyCode::Enter | KeyCode::Space | KeyCode::NumpadEnter => {
                    self.navigation.flag_desc = None;
                    Some(SceneCmd::Redraw)
                }
                _ => Some(SceneCmd::Continue),
            },
            UiEvent::Wheel(_) => Some(SceneCmd::Continue),
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let Some(window) = self.navigation.flag_desc.as_ref() else {
                    return Some(SceneCmd::Continue);
                };
                let Some(cursor) = self.input.cursor_screen else {
                    return Some(SceneCmd::Continue);
                };
                let (x, y) = (cursor.0 as i32, cursor.1 as i32);
                let hit = window
                    .screen
                    .hit_test(x - window.offset.0, y - window.offset.1)
                    .map(|widget| widget.name.clone());
                if *state == UiElementState::Pressed {
                    // Фаза 1: вдавливание (картинку статики не меняет — как в байтах).
                    self.navigation.flag_desc_ok_pressed = hit.as_deref() == Some("ok");
                    return Some(SceneCmd::Redraw);
                }
                // Фаза 3: закрыть, если нажатие и отпускание оба по `ok` (`sub_45EA50`:
                // `a2[20] == 3` → `this+92 = 1`).
                if self.navigation.flag_desc_ok_pressed && hit.as_deref() == Some("ok") {
                    self.navigation.flag_desc = None;
                    self.navigation.flag_desc_ok_pressed = false;
                    return Some(SceneCmd::Redraw);
                }
                if hit.is_none() {
                    self.navigation.flag_desc_ok_pressed = false;
                }
                Some(SceneCmd::Continue)
            }
            _ => None,
        }
    }

    // HotLine — контекстные подсказки журнала.

    /// Таблица [`HOT_LINE_TABLE`] лениво, через [`crate::logic::hotline`] (колонка `default` — строка как есть). Пустые ячейки узлов не создают — как отсутствующие ветки дерева `sub_470080`.
    pub(in crate::level::scene) fn ensure_hot_line(&mut self) {
        if self.database.hot_line_table.is_some() {
            return;
        }
        // Модуль [`crate::logic::hotline`] парсит тот же файл той же грамматикой; сцена держит плоские ключи `<колонка>.<строка>`, как их ищет `hot_line_lookup`.
        let mut map = std::collections::BTreeMap::new();
        match crate::logic::hotline::HotLine::load(&self.level.assets) {
            Ok(hotline) => {
                for control in hotline.controls() {
                    for context in hotline.contexts() {
                        if let Some(text) = hotline.exact(control, context) {
                            let key = if context == crate::logic::hotline::DEFAULT_CONTEXT {
                                (*control).to_owned()
                            } else {
                                format!("{context}.{control}")
                            };
                            map.insert(key, text.to_owned());
                        }
                    }
                }
            }
            Err(crate::logic::tables::LogicError::Read { path, .. }) => {
                eprintln!(
                    "kdr interface: no {} ({}), журнал остаётся без подсказок",
                    HOT_LINE_TABLE,
                    path.display()
                );
            }
            Err(error) => {
                eprintln!(
                    "kdr interface: {} не парсится ({error}), журнал без подсказок",
                    HOT_LINE_TABLE
                );
            }
        }
        self.database.hot_line_table = Some(map);
    }

    /// Ключи-кандидаты виджета под курсором — реконструкция `sub_471D80` (виджет/лист) + `470610` (контекст) по непустым ячейкам шипнутой таблицы: подсказка там, где её дают данные.
    /// * виджеты JournalScreen (вкладки, стрелки, `power`, `*_update`): `<контекст>.<имя>` (`news.up`, `journal.up`, `navigation.localmap.name`); контекст меняют активный лист и режим карты (`sub_470610`);
    /// * виджеты листа: `<ИмяЛиста>.<имя>` (`NewsSheet.channel`, `DatabaseSheet.outfit` — колонка `default`);
    /// * карточка database: `<database.<юнит>>.DatabaseSheet.<имя>` — колонки `database.outfit/tech/forces/people`.
    pub(in crate::level::scene) fn hot_line_candidates(
        &self,
        widget: &str,
        sheet: Option<&str>,
    ) -> Vec<String> {
        let context = match journal_active_sheet(self.ui.screen_page) {
            Some("NewsSheet") => "news",
            Some("DatabaseSheet") => "database",
            Some("JournalSheet") => "journal",
            Some("NavigationSheet") => match self.navigation.mode {
                0 => "navigation.localmap",
                1 => "navigation.citymap",
                _ => "navigation",
            },
            _ => "",
        };
        let mut candidates = Vec::new();
        if !context.is_empty() {
            candidates.push(format!("{context}.{widget}"));
        }
        if let Some(sheet) = sheet {
            // Карточка database — с активным юнитом в контексте.
            if sheet == "DatabaseSheet" {
                let unit = crate::logic::handbook::UNITS
                    .get(self.database.page)
                    .map(|unit| unit.widget)
                    .unwrap_or("");
                candidates.push(format!("database.{unit}.DatabaseSheet.{widget}"));
            }
            candidates.push(format!("{sheet}.{widget}"));
        }
        candidates.push(widget.to_owned());
        candidates
    }

    /// Поиск по дереву ключей — `sub_470080`: точный ключ, затем спуск по контексту (кандидаты от частного к общему), промах — пустая строка.
    pub(in crate::level::scene) fn hot_line_lookup(&self, candidates: &[String]) -> String {
        let Some(table) = self.database.hot_line_table.as_ref() else {
            return String::new();
        };
        for key in candidates {
            if let Some(text) = table.get(key) {
                return text.clone();
            }
        }
        String::new()
    }

    /// Кадровый расчёт подсказки — место `sub_471D80`: порт считает раз в кадр из [`Self::sync_in_game_screens`], оригинал — на движении мыши. Текст меняется ТОЛЬКО при смене ключа (хвост `sub_470080`), промах гасит строку.
    pub(in crate::level::scene) fn sync_hot_line(&mut self) {
        self.ensure_hot_line();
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
                        let candidates = self.hot_line_candidates(&widget, sheet);
                        text = self.hot_line_lookup(&candidates);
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

    /// Выбрать тему по id (команда 5: `sub_5910A0` — тема и её первая запись).
    pub(in crate::level::scene) fn journal_select_theme_by_id(&mut self, id: i32) {
        let found = crate::logic::pol::runtime::peek(|runtime| {
            runtime
                .journal()
                .diary()
                .themes()
                .position(|theme| theme.id == id)
        })
        .flatten();
        if let Some(index) = found {
            self.journal.theme = index;
            self.journal.entry = 0;
        }
    }

    /// Выбрать запись по id внутри текущей темы (команда 6).
    pub(in crate::level::scene) fn journal_select_entry_by_id(&mut self, id: i32) {
        let found = crate::logic::pol::runtime::peek(|runtime| {
            let diary = runtime.journal().diary();
            let themes: Vec<_> = diary.themes().collect();
            let theme = themes.get(self.journal.theme.min(themes.len().saturating_sub(1)))?;
            diary.entries_of(theme.id).position(|entry| entry.id == id)
        })
        .flatten();
        if let Some(index) = found {
            self.journal.entry = index;
        }
    }

    /// «Да» вопроса удаления: команда 1 — убрать тему (`Diary::remove` уносит и записи) и выбрать следующую по индексу, снятому ДО удаления (`58CCC0`); команда 3 — убрать запись, выбрать соседнюю.
    pub(in crate::level::scene) fn journal_erase_confirm(&mut self, kind: JournalEraseKind) {
        match kind {
            JournalEraseKind::Theme => {
                let plan = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    let index = self.journal.theme.min(themes.len().saturating_sub(1));
                    themes
                        .get(index)
                        .map(|theme| (theme.id, index + 1 < themes.len(), index, themes.len()))
                })
                .flatten();
                if let Some((id, has_next, index, _count)) = plan {
                    crate::logic::pol::runtime::with(&self.level.assets, |runtime| {
                        runtime.journal_remove(id);
                    });
                    // Следующая тема — та же позиция, если есть (`58CCC0`: сосед ДО удаления); на последней — предыдущая (clamp ниже).
                    self.journal.theme = if has_next {
                        index
                    } else {
                        index.saturating_sub(1)
                    };
                    self.journal.entry = 0;
                }
            }
            JournalEraseKind::Entry => {
                let plan = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    let theme =
                        themes.get(self.journal.theme.min(themes.len().saturating_sub(1)))?;
                    let entries: Vec<_> = diary.entries_of(theme.id).collect();
                    let index = self.journal.entry.min(entries.len().saturating_sub(1));
                    entries.get(index).map(|entry| (entry.id, index))
                })
                .flatten();
                if let Some((id, index)) = plan {
                    crate::logic::pol::runtime::with(&self.level.assets, |runtime| {
                        runtime.journal_remove(id);
                    });
                    // Соседняя запись: та же позиция (сдвинулась на место удалённой), на конце — предыдущая.
                    let count = crate::logic::pol::runtime::peek(|runtime| {
                        let diary = runtime.journal().diary();
                        let themes: Vec<_> = diary.themes().collect();
                        themes
                            .get(self.journal.theme)
                            .map_or(0, |theme| diary.entries_of(theme.id).count())
                    })
                    .unwrap_or(0);
                    self.journal.entry = if index < count {
                        index
                    } else {
                        count.saturating_sub(1)
                    };
                }
            }
        }
    }

    /// Модальный вопрос удаления — `sub_550A90` ≙ [`QuestionBox::open`] поверх журнала, текст из `str_res.txt`. Нет ключа или таблицы — вопроса нет и удаление не начинается. Ресурсы коробки прогреваются сразу, как у вопроса выхода.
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

    /// Насос вопроса удаления — тот же модальный слой, что у вопроса меню ([`Self::pump_ingame_menu`]): `Y`/`N`, мышь по кнопкам, остальное съедается до ответа. Ответ читает [`Self::journal_erase_confirm`].
    /// Бокс снимается ТОЛЬКО ответом: незнакомая клавиша и отпускание мимо кнопок его оставляют — контракт `sub_477370` (sentinel −1 @ `0x4773A7` держит бокс до записи ответа в `QuestionBox+0x60`).
    pub(in crate::level::scene) fn pump_journal_question(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;
        use skin_ui::scene::UiMouseButton;
        let Some((question, _)) = self.journal.question.as_mut() else {
            return None;
        };
        let answer = match event {
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let Some(cursor) = self.input.cursor_screen else {
                    return Some(SceneCmd::Continue);
                };
                let (x, y) = (cursor.0 as i32, cursor.1 as i32);
                if *state == UiElementState::Pressed {
                    question.on_mouse_down(x, y);
                    return Some(SceneCmd::Redraw);
                }
                question.on_mouse_up(x, y)
            }
            // `Y`/`N` ≙ `sub_477370`; Esc и прочие клавиши (`Answer::Pending`) бокс не закрывают, как в насосе меню-вопроса.
            UiEvent::Key { .. } => match question.on_event(event) {
                Answer::Pending => return Some(SceneCmd::Continue),
                answered => answered,
            },
            // События окна пропускаются (Focus гасит зажатие кнопки). Курсор тоже: `Continue` не перерисовывает кадр, и квадрат курсора замирал бы до ответа; позицию пишет [`Self::place_own_cursor`].
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close => return None,
            UiEvent::CursorPosition { .. } => return None,
            _ => return Some(SceneCmd::Continue),
        };
        if matches!(answer, Answer::Pending) {
            // Отпускание мимо кнопок — ответа нет: бокс держится, кадр перерисовывается (кнопка отжимается), как `Answer::Pending => Redraw` у меню-вопроса.
            return Some(SceneCmd::Redraw);
        }
        let Some((_, kind)) = self.journal.question.take() else {
            return Some(SceneCmd::Redraw);
        };
        Some(match answer {
            Answer::Yes => {
                self.journal_erase_confirm(kind);
                SceneCmd::Redraw
            }
            // «Нет» — тема/запись остаются (`sub_58ED90` просто не зовёт слот удаления).
            _ => SceneCmd::Redraw,
        })
    }

    // Полный журнал: вкладка database (реестр знаний).

    /// Таблицы для карточек — лениво, один раз, при показе экрана, не при загрузке уровня (оригинал строит `Info`-объекты фабриками из тех же таблиц по первому спросу; как [`TradeUi::trader_table`]).
    pub(in crate::level::scene) fn ensure_handbook_catalog(&mut self) {
        if self.database.catalog.is_some() {
            return;
        }
        match crate::logic::handbook::HandbookCatalog::load(&self.level.assets) {
            Ok(catalog) => self.database.catalog = Some(catalog),
            Err(error) => eprintln!(
                "kdr level {}: справочники карточек не читаются: {error}",
                self.level.name
            ),
        }
    }

    /// Таблица точек карт ([`NAVIGATION_FLAG_TABLE`]) — лениво, как [`Self::ensure_handbook_catalog`]. Нечитаемый файл — карта без точек, как у оригинала без таблицы.
    pub(in crate::level::scene) fn ensure_navigation_flags(&mut self) {
        if self.navigation.flag_rows.is_some() {
            return;
        }
        let rows = load_navigation_flag_rows(&self.level.assets);
        self.navigation.flag_rows = Some(rows);
    }

    /// Вид вкладки database для юнита `page`: темы с записями (`unit_view`) — ОДИН список для рисования, навигации и гашения «непрочитано», чтобы не разошлись. Каталога нет — `None`: навигация мертва, виджеты пусты.
    pub(in crate::level::scene) fn database_view(
        &self,
        page: usize,
    ) -> Option<crate::logic::handbook::UnitView> {
        let catalog = self.database.catalog.as_ref()?;
        let unit = &crate::logic::handbook::UNITS.get(page)?;
        Some(crate::logic::handbook::unit_view(
            unit,
            &self.database.handbook,
            catalog,
            &self.level.item_tables,
            &self.level.strings,
        ))
    }

    /// Пуст ли ЮНИТ — по его собственному фильтру итератора (слот 2 юнита, `begin(fm=0) == end`), не по всему архиву: архив сущностей с техникой пуст для юнита `people` (фильтр 0x100) — аннотация 0x596090 в kdgame-journal.jsonl.
    pub(in crate::level::scene) fn database_unit_is_empty(&self, page: usize) -> bool {
        crate::logic::handbook::UNITS.get(page).is_none_or(|unit| {
            self.database
                .handbook
                .archive(unit.side)
                .iter(unit.filter, 0)
                .next()
                .is_none()
        })
    }

    /// ≙ `sub_5913A0`, ветка активации (`a2 == 1`): активным юнитом назначается первая НЕПУСТАЯ под-вкладка (прежний выбор не хранится), её текущая запись показывается, а показ гасит «непрочитано» (`sub_590DB0` и три брата).
    pub(in crate::level::scene) fn database_activate(&mut self) {
        self.database.page = (0..crate::logic::handbook::UNITS.len())
            .find(|page| !self.database_unit_is_empty(*page))
            .unwrap_or(0);
        self.database_mark_current_read();
    }

    /// ≙ `sub_5913A0`, ветка `a2 == 0` (повторный показ без перезапуска выбора): активный юнит опустел — сдвиг к первому непустому (`LABEL_26`); затем показ текущей записи.
    pub(in crate::level::scene) fn database_refresh(&mut self) {
        if self.database_unit_is_empty(self.database.page) {
            if let Some(first) = (0..crate::logic::handbook::UNITS.len())
                .find(|page| !self.database_unit_is_empty(*page))
            {
                self.database.page = first;
            }
        }
        self.database_mark_current_read();
    }

    /// Гасит бит 0 у записи на экране СЕЙЧАС; зовётся из активации, навигации и смены под-вкладки — там же, где оригинал зовёт `select`.
    pub(in crate::level::scene) fn database_mark_current_read(&mut self) {
        // Каталог нужен раскладке тем; при активации журнала он может быть ещё не прочитан.
        self.ensure_handbook_catalog();
        let Some(view) = self.database_view(self.database.page) else {
            return;
        };
        let unit = &crate::logic::handbook::UNITS[self.database.page];
        let Some((_, records)) = view.topics.get(self.database.cursor[self.database.page].0) else {
            return;
        };
        if let Some(node) = records.get(self.database.cursor[self.database.page].1) {
            self.database
                .handbook
                .mark_read(unit.side, node.type_mask, &node.sys_name);
        }
    }

    /// Стрелки листа database: `topic`/`record` — сдвиги (-1/0/+1). Смена темы сбрасывает запись на первую; границы зациклены в группе, как у дневника (`sub_58CD00`/`sub_58CD80` переставляют итератор на противоположный конец). Затем показывается новая запись — с гашением.
    pub(in crate::level::scene) fn database_navigate(&mut self, topic: isize, record: isize) {
        let Some(view) = self.database_view(self.database.page) else {
            return;
        };
        let page = self.database.page;
        let (topic_pos, record_pos) = self.database.cursor[page];
        let topic_count = view.topics.len();
        if topic_count == 0 {
            return;
        }
        if topic != 0 {
            let next = ((topic_pos as isize) + topic).rem_euclid(topic_count as isize) as usize;
            if next != topic_pos {
                self.database.cursor[page] = (next, 0);
            }
        }
        if record != 0 {
            let record_count = view.topics[self.database.cursor[page].0].1.len();
            if record_count > 0 {
                let next =
                    ((record_pos as isize) + record).rem_euclid(record_count as isize) as usize;
                self.database.cursor[page].1 = next;
            }
        }
        self.database_mark_current_read();
    }

    /// Клик по кнопке под-вкладки (`outfit`/`tech`/`forces`/`people`): пустой юнит кнопкой не является (`sub_470E40` его погасил), непустой становится активным и показывает свою текущую запись.
    pub(in crate::level::scene) fn database_switch(&mut self, widget: &str) {
        let Some(page) = crate::logic::handbook::UNITS
            .iter()
            .position(|unit| unit.widget == widget)
        else {
            return;
        };
        if self.database_unit_is_empty(page) {
            return;
        }
        self.database.page = page;
        self.database_mark_current_read();
    }

    /// Карточка текущей записи активного юнита — содержимое по виджетам (`sub_472150`): имя, описание, статы (`left`/`right`), баннер. Пустая тема — `None` (виджеты гасятся, `sub_472150(sheet, nullptr, ...)`).
    pub(in crate::level::scene) fn database_card(&self) -> Option<DatabaseCard> {
        let catalog = self.database.catalog.as_ref()?;
        let page = self.database.page;
        let unit = &crate::logic::handbook::UNITS[page];
        let view = self.database_view(page)?;
        let (_, records) = view.topics.get(self.database.cursor[page].0)?;
        let node = records.get(self.database.cursor[page].1)?;
        Some(DatabaseCard {
            name: catalog.display_name(unit.side, &node.sys_name, &self.level.item_tables),
            description: catalog.description(unit.side, &node.sys_name, &self.level.item_tables),
            stats: catalog.stat_rows(unit.side, &node.sys_name),
            banner: format!("{}{}.tga", unit.banner_dir, node.sys_name),
        })
    }

    /// Состояние четырёх кнопок под-вкладок: погашена (2) у пустого архива, зажата (1) у активной, норма (0) у остальных — `sub_470E40` + `sub_471260`.
    pub(in crate::level::scene) fn database_tab_states(&self) -> [usize; 4] {
        let mut states = [0usize; 4];
        for (index, state) in states.iter_mut().enumerate() {
            if self.database_unit_is_empty(index) {
                *state = 2;
            }
        }
        states[self.database.page] = if states[self.database.page] == 2 {
            2
        } else {
            1
        };
        states
    }
}

/// Три вкладки `JournalScreen` в порядке кнопок на листе: лист каждой и `static`, чей зажжённый вид отмечает текущую.
/// Страница листа новостей — без кнопки-вкладки (в `JournalScreen.txt` её нет): вход — `591A70` при непрочитанных новостях и повторный клик активной вкладки (код 4 у `4717E0`). Вне `JOURNAL_TABS`, поэтому ни одна вкладка не подсвечена.
pub(in crate::level::scene) const JOURNAL_NEWS_PAGE: usize = 3;

pub(in crate::level::scene) const JOURNAL_TABS: [(&str, &str); 3] = [
    ("database", "DatabaseSheet"),
    ("journal", "JournalSheet"),
    ("navigation", "NavigationSheet"),
];

/// Все ЧЕТЫРЕ листа-ребёнка `JournalScreen` — вкладки и лист новостей. [`GameScene::layout_in_game_screens`] их не центрирует: у оригинала все четверо — дети журнала (`sub_46ECB0` кладёт их через `sub_45CDC0`), едут с ним, и [`Self::interface_overlay`] рисует их со смещением окна журнала. Центрированный `NewsSheet` уезжал с авторского места (140,81) на центр окна.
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

/// Карточка одной записи вкладки `database` — то, что `sub_472150` раскладывает по виджетам: `name` ← имя, `text` ← описание, `left`/`right` ← подписи и значения статов (через `\n`), `banner` — путь `image_place` (`<каталог><sys_name>.tga`, каталог — `sub_45C260`).
pub(in crate::level::scene) struct DatabaseCard {
    pub(in crate::level::scene) name: String,
    pub(in crate::level::scene) description: String,
    pub(in crate::level::scene) stats: Vec<(&'static str, String)>,
    pub(in crate::level::scene) banner: String,
}

/// Таблица точек карт вкладки navigation — `Scripts/interface/Flags.txt`, колонки `level color xy hint image description` [ДАН]. ≙ `off_6F2678 = "scripts/interface/Flags.txt"` в `sub_46E790` (конструктор NavigationSheet).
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
    /// `x` в системе картинки карты [ДАН] (`xy` = «378,254»).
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
    /// Картинка места — поверх `image_place` натуральным размером по центру ([`UiBuilder::picture_centered`] ≙ `sub_45EE50`).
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
