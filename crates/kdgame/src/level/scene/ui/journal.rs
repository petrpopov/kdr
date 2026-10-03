//! Интерфейс: журнал, новости, база данных, горячая линия.

use crate::level::scene::*;

impl GameScene {
    /// Блок C: `next_hero`/`prev_hero` — переключить, ЧЕЙ инвентарь показан на экране торговли.
    ///
    /// Список — [`Self::trade_heroes_in_radius`] (бойцы внутри `5.0` от торговца, `dword_710C18`),
    /// шаг — [`crate::logic::trade::scroll_hero`]. Выделение меняется через [`Self::select`], а не
    /// записью в поле: экран торговли рисует именно [`Self::selected`]
    /// ([`Self::trade_layout`]), и всё, что тянется за выделением (камера, HUD, оверлей), обязано
    /// поехать вместе с ним.
    ///
    /// Молчит на пустом списке: у прилавка никого, кроме продавца, — листать нечего. Оригинальной
    /// подсказки для этого случая в корпусе не найдено, поэтому и здесь её нет.
    /// Навигация по квестовому логу — ≙ команды листа дневника `sub_58E9A0`
    /// (`0x58E9A0`): сдвиг темы на `theme` (-1/0/+1) и записи на `entry` (-1/0/+1).
    /// (разведдок 2026-09-19 §5, J-3): коды 0/1 (up/down) роутятся в
    /// `sub_593180` = показ ЗАПИСИ, коды 2/3 (left/right) — в `sub_591CE0` = показ ТЕМЫ,
    /// т.е. up/down — записи, left/right — темы.
    ///
    /// * Границы — зацикливание в пределах группы (`sub_58CD00`/`sub_58CD80`: next за
    ///   концом — seek к началу, prev перед началом — проход до конца; кламп снят по
    ///   ревью 2026-09-05).
    /// * Смена темы сбрасывает запись на ПЕРВУЮ — ≙ `sub_5910A0` (`0x5910A0`): выбор темы
    ///   показывает и её первую запись.
    /// * Пустой журнал мёртв для навигации: позиции остаются нулевыми.
    ///
    /// Хранилище читается через `peek` — экран ничего не пишет; само чтение — то же, что
    /// [`Self::sync_in_game_screens`] делает каждый кадр.
    /// ≙ `sub_58EAF0`: коды 0/1 — циклический выбор канала из ДОСТУПНЫХ
    /// (distinct-заголовки пула, порядок пулового), 2/3 — предыдущая/следующая запись
    /// внутри текущего канала. Пустой пул — тихо ничего.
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
        let Some(cursor) = items.get(self.news_cursor.min(items.len().saturating_sub(1))) else {
            return;
        };
        let current_channel = cursor.0.as_str();
        match code {
            // Следующий/предыдущий канал: первый элемент соседнего distinct-канала.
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
                self.news_cursor = channels[target].1;
            }
            // Предыдущая/следующая запись ВНУТРИ канала (циклично).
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
                    .position(|&index| index == self.news_cursor)
                    .unwrap_or(0);
                let step = if code == 3 { 1 } else { same.len() - 1 };
                self.news_cursor = same[(position + step) % same.len()];
            }
            _ => {}
        }
    }

    pub(in crate::level::scene) fn journal_navigate(&mut self, theme: isize, entry: isize) {
        let theme_pos = self.journal_theme;
        let entry_pos = self.journal_entry;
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
            // Оригинал ЗАЦИКЛИВАЕТ навигацию: `next` за концом группы --
            // повторный seek к началу, `prev` перед началом -- проход до
            // конца группы (кеш-тела sub_58CD00/sub_58CD80; ревью 2026-09-05).
            // Кламп -- изобретение порта, снят.
            let next = ((theme_pos as isize) + theme).rem_euclid(theme_count as isize) as usize;
            if next != theme_pos {
                self.journal_theme = next;
                // Новая тема — первая запись: `sub_5910A0` у оригинала.
                self.journal_entry = 0;
            }
        }
        if entry != 0 && entry_count > 0 {
            self.journal_entry =
                ((entry_pos as isize) + entry).rem_euclid(entry_count as isize) as usize;
        }
    }

    // ───────── пользовательский дневник — контроллер `sub_58ED90` ─────────

    /// ≙ `sub_58ED90` (слот 2 активного листа JournalSheet): команды 0–3 — кнопки
    /// `newtheme`/`deltheme`/`newentry`/`delentry` (`sub_4719E0` привязывает их вместе с
    /// `ok`/`cancel`), 5/6 — принятие ввода (`sub_470830(..., 0)` шлёт их контроллеру),
    /// 7 — отмена (`cancel`, `sub_470830(..., 1)`).
    ///
    /// Пустой текст НЕ отфильтровывается: в `sub_58ED90` команды 5/6 никакого гейта на
    /// `string::empty` нет (в отличие от `add_news` у акта) — приёмка «пустой текст»
    /// создаёт запись с пустой строкой, и это поведение оригинала.
    pub(in crate::level::scene) fn journal_sheet_command(&mut self, code: u8) {
        match code {
            // 0 `newtheme`: редактор заголовка — `sub_470CF0(node, 0, "")`.
            0 => self.journal_editor_open(JournalEditorKind::Header),
            // 1 `deltheme`: тема выбрана? → вопрос → удалить и выбрать следующую.
            1 => {
                let theme_selected = crate::logic::pol::runtime::peek(|runtime| {
                    runtime.journal().diary().themes().count() > 0
                });
                if theme_selected.unwrap_or(false) {
                    // Живой баг владельца: «удаление темы — ДВА окна».
                    // ≙ `sub_58ED90`/`sub_472AC0`: у оригинала редактор темы и вопрос
                    // удаления не сосуществуют — `sub_470830(...,1)` закрывает редактор
                    // раньше, чем `sub_550A90` поднимает бокс. Без этого после `newtheme`
                    // остаются зелёные ОК/ОТМЕНА редактора НАД вопросом Да/Нет.
                    self.journal_editor_close();
                    self.ask_journal_erase_question("jf_can_erase_theme", JournalEraseKind::Theme);
                }
            }
            // 2 `newentry`: редактор содержимого — только под выбранной темой.
            2 => {
                let theme_selected = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    themes
                        .get(self.journal_theme.min(themes.len().saturating_sub(1)))
                        .map(|theme| theme.id)
                });
                if theme_selected.flatten().is_some() {
                    self.journal_editor_open(JournalEditorKind::Content);
                }
            }
            // 3 `delentry`: запись выбрана? → вопрос → удалить и показать соседнюю.
            3 => {
                let entry_selected = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    themes
                        .get(self.journal_theme.min(themes.len().saturating_sub(1)))
                        .map_or(0, |theme| diary.entries_of(theme.id).count())
                });
                if entry_selected.unwrap_or(0) > 0 {
                    // Тот же контракт, что у ветки 1: редактор и вопрос не сосуществуют.
                    self.journal_editor_close();
                    self.ask_journal_erase_question("jf_can_erase_entry", JournalEraseKind::Entry);
                }
            }
            // 5 принять заголовок: прочитать ввод, добавить тему (parent=0, flag=0),
            // выбрать её (`sub_593180` + `sub_5910A0`).
            5 => {
                let text = std::mem::take(&mut self.journal_editor_text);
                let new_id = crate::logic::pol::runtime::with(&self.assets, |runtime| {
                    runtime.journal_add_user_theme(&text)
                });
                self.journal_select_theme_by_id(new_id);
                self.journal_editor_close();
            }
            // 6 принять текст: добавить запись под ВЫБРАННОЙ темой (`**(this+5)`),
            // выбрать новую запись.
            6 => {
                let text = std::mem::take(&mut self.journal_editor_text);
                let theme_id = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    themes
                        .get(self.journal_theme.min(themes.len().saturating_sub(1)))
                        .map(|theme| theme.id)
                })
                .flatten();
                if let Some(theme_id) = theme_id {
                    let entry_id = crate::logic::pol::runtime::with(&self.assets, |runtime| {
                        runtime.journal_add_user_entry(theme_id, &text)
                    });
                    self.journal_select_entry_by_id(entry_id);
                }
                self.journal_editor_close();
            }
            // 7 отмена (`cancel` / Esc из редактора — `sub_471CC0` → `sub_470830(..., 1)`).
            7 => self.journal_editor_close(),
            _ => {}
        }
    }

    /// Открыть редактор: `sub_470CF0` прячет `theme_name`/`content`, показывает
    /// `theme_edit`/`content_edit` (один из двух) и `ok`/`cancel`. Буфер — пустой:
    /// оригинал зовёт с `byte_6820FC` (пустая C-строка).
    pub(in crate::level::scene) fn journal_editor_open(&mut self, kind: JournalEditorKind) {
        self.journal_editor = Some(kind);
        self.journal_editor_text = String::new();
    }

    /// Закрыть редактор без принятия ≙ `sub_470830(..., 1)`: показать `theme_name`/
    /// `content`, спрятать `theme_edit`/`content_edit`/`ok`/`cancel`. Видимость сами
    /// восстановит кадровые ветки ниже — здесь только состояние.
    pub(in crate::level::scene) fn journal_editor_close(&mut self) {
        self.journal_editor = None;
        self.journal_editor_text = String::new();
    }

    /// Клавиатура редактора ≙ DirectInput → тело `edit`. Пока редактор открыт,
    /// КЛАВИАТУРА идёт сюда (и «J не работает как команда при вводе текста» — буква J
    /// просто печатается, как и всякая другая); `Esc` отменяет РЕДАКТОР, не журнал
    /// (`sub_471CC0`: сначала `sub_470830(...,1)`, и только при закрытом редакторе —
    /// слот 3, закрытие журнала).
    ///
    /// Символы печатает [`UiEvent::Text`] — то, что winit отдаёт с учётом
    /// РАСКЛАДКИ (`KeyEvent::text` / `Ime::Commit`; русская раскладка печатает кириллицу),
    /// ≙ WM_CHAR оригинала. Одна физическая клавиша приходит двумя событиями (`Key`, затем
    /// `Text`), поэтому `Key` здесь больше символов не синтезирует (русская EN-таблица
    /// удалена): он отвечает только за клавиши-КОМАНДЫ буфера — Esc/Backspace/Enter —
    /// и съедает всё остальное, чтобы журнал не командовал из-под ввода. Управляющие
    /// символы внутри `Text` ("\r", "\x7f", "\x1b" от тех же Enter/Backspace/Esc) в буфер
    /// не пишутся — иначе клавиши сработали бы дважды.
    pub(in crate::level::scene) fn pump_journal_editor(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use winit::keyboard::KeyCode;
        match event {
            UiEvent::Text(text) => {
                // `edit_length` темы = 100 (`JournalSheet.txt`); multiedit длины не имеет.
                // Символ сверх лимита просто не попадает в строку.
                let limit = match self.journal_editor {
                    Some(JournalEditorKind::Header) => 100,
                    _ => usize::MAX,
                };
                let mut typed = false;
                for ch in text.chars() {
                    // Управляющие (\r Enter, \n, \x7f забой, \x1b Esc — winit включает их
                    // в `KeyEvent::text`) приходят и по каналу `Key`; здесь они не символы.
                    if ch.is_control() {
                        continue;
                    }
                    if self.journal_editor_text.chars().count() >= limit {
                        break;
                    }
                    self.journal_editor_text.push(ch);
                    typed = true;
                }
                // Печать перерисовывает буфер; съедается в любом случае: при вводе текста
                // журнал команд не исполняет.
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
                        self.journal_editor_text.pop();
                        Some(SceneCmd::Redraw)
                    }
                    // DIK 0x1C: в многострочном поле — перенос (`multiedit`), в однострочном
                    // (`edit`, `edit_length = 100`) — ничего: «принять» — только `ok`/`cancel`.
                    KeyCode::Enter if self.journal_editor == Some(JournalEditorKind::Content) => {
                        self.journal_editor_text.push('\n');
                        Some(SceneCmd::Redraw)
                    }
                    // Незнакомая клавиша съедается: при вводе текста журнал команд не
                    // исполняет. Символы этой клавиши (если есть) придут следом каналом
                    // `UiEvent::Text`.
                    _ => Some(SceneCmd::Continue),
                }
            }
            // Мышь и всё остальное идут своим ходом: `ok`/`cancel` — статики листа,
            // их трактом и принимаются.
            _ => None,
        }
    }

    /// Маркер флага под точкой устройства — индекс в [`Self::navigation_flags`],
    /// `None` мимо всех. Точка (x, y) маркера живёт в системе КАРТИНКИ карты, а картинка
    /// центрируется в `level_map` ([`Self::interface_overlay`]) — тот же пересчёт.
    pub(in crate::level::scene) fn navigation_flag_under(&self, x: i32, y: i32) -> Option<usize> {
        let sheet = self.in_game_screens.get("NavigationSheet")?;
        let (sheet_x, sheet_y) = sheet.origin();
        let (journal_x, journal_y) = self.in_game_screens.get("JournalScreen")?.origin();
        let widget = sheet.widget("level_map")?;
        let (left, top, right, bottom) = widget.region.bounds();
        let rect = [
            left + sheet_x + journal_x,
            top + sheet_y + journal_y,
            right + sheet_x + journal_x,
            bottom + sheet_y + journal_y,
        ];
        // Левый-верхний угол ЦЕНТРИРОВАННОЙ картинки карты; пока картинка не загружена,
        // считаем от угла виджета — клик по маркеру раньше первого кадра не ждём.
        let (mut map_left, mut map_top) = (rect[0], rect[1]);
        if let Some(map) = self
            .navigation_map
            .as_ref()
            .and_then(|map| self.ui_resources.picture(map))
        {
            map_left += (rect[2] - rect[0] - map.width as i32) / 2;
            map_top += (rect[3] - rect[1] - map.height as i32) / 2;
        }
        // Маркер 24×24 ([КОРПУС] Flags/*.tga) рисуется ЦЕНТРОМ в (x, y).
        self.navigation_flags.iter().position(|flag| {
            (x - map_left - flag.x).abs() <= 12 && (y - map_top - flag.y).abs() <= 12
        })
    }

    /// Поднять модальный `FlagDescScreen` — `sub_471560` (фаза 3 по Flag) →
    /// `sub_45DCF0`: лист позиционируется относительно журнала `+(238, 124)`,
    /// `sub_45EE50` заполняет `content` описанием; картинка места
    /// (`Levels/Places/<image>.tga`) ставится в `image_place` натуральным размером по
    /// центру — центрирование делает и [`UiBuilder::picture_centered`], рисование держит
    /// прямоугольник `image_place`. Прочность ввода (`45F7E0`) — в [`Self::pump_flag_desc`].
    pub(in crate::level::scene) fn flag_desc_open(&mut self, flag_index: usize) {
        let flag_owned = self
            .navigation_flags
            .get(flag_index)
            .map(|flag| (flag.description.clone(), flag.image.clone()));
        let Some((description, place_image)) = flag_owned else {
            return;
        };
        let path = self.assets.screen_file("FlagDescScreen");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("kdr interface: no FlagDescScreen.txt ({})", path.display());
            return;
        };
        let Ok(mut screen) = crate::logic::interface::Screen::parse("FlagDescScreen.txt", &bytes)
        else {
            eprintln!("kdr interface: FlagDescScreen.txt не парсится");
            return;
        };
        screen.resolve_tips(&self.strings);
        set_widget_text(&mut screen, "content", description);
        // Ресурсы листа (фон, ok, стрелки скролла, гарнитура `smallest`) — сразу, как у
        // вопроса выхода: окно должно быть нарисовано целиком в первом же кадре.
        let screen_assets = crate::level::ui::screen_assets(&screen);
        for face in screen_assets.fonts {
            self.ensure_font(&face);
        }
        for picture in screen_assets.pictures {
            self.ensure_picture(&picture);
        }
        // Позиция ≙ `sub_471560`: `(*(journal+84)+16) + 238` / `+20` + 124.
        let (journal_x, journal_y) = self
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
        self.flag_desc = Some(FlagDescWindow {
            screen,
            offset,
            image,
        });
    }

    /// Ввод модального окна — `sub_45F7E0` (клавиши) + `sub_45EA50` (ok).
    /// Видимый диалог принимает Esc/Enter/Space/NumEnter (DIK 01/1C/39/9C) и съедает их
    /// флаги; `ok` закрывает по отпусканию (фаза 3); колесо передаётся текстбоксу, когда
    /// курсор над `content` — порт колесо только съедает (скролл-смещение текстбокса
    /// нигде не рисуется, см. KNOWN_DIVERGENCES). Всё остальное — Continue (съедено).
    pub(in crate::level::scene) fn pump_flag_desc(&mut self, event: &UiEvent) -> Option<SceneCmd> {
        use winit::keyboard::KeyCode;
        match event {
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat: false,
            } => match code {
                KeyCode::Escape | KeyCode::Enter | KeyCode::Space | KeyCode::NumpadEnter => {
                    self.flag_desc = None;
                    Some(SceneCmd::Redraw)
                }
                _ => Some(SceneCmd::Continue),
            },
            UiEvent::Wheel(_) => Some(SceneCmd::Continue),
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let Some(window) = self.flag_desc.as_ref() else {
                    return Some(SceneCmd::Continue);
                };
                let Some(cursor) = self.cursor_screen else {
                    return Some(SceneCmd::Continue);
                };
                let (x, y) = (cursor.0 as i32, cursor.1 as i32);
                let hit = window
                    .screen
                    .hit_test(x - window.offset.0, y - window.offset.1)
                    .map(|widget| widget.name.clone());
                if *state == UiElementState::Pressed {
                    // Фаза 1: вдавливание (картинку статики не меняет — как в байтах).
                    self.flag_desc_ok_pressed = hit.as_deref() == Some("ok");
                    return Some(SceneCmd::Redraw);
                }
                // Фаза 3: закрыть, если нажатие и отпускание оба по `ok` (`sub_45EA50`:
                // `a2[20] == 3` → `this+92 = 1`).
                if self.flag_desc_ok_pressed && hit.as_deref() == Some("ok") {
                    self.flag_desc = None;
                    self.flag_desc_ok_pressed = false;
                    return Some(SceneCmd::Redraw);
                }
                if hit.is_none() {
                    self.flag_desc_ok_pressed = false;
                }
                Some(SceneCmd::Continue)
            }
            _ => None,
        }
    }

    // ───────── HotLine — контекстные подсказки журнала ─────────

    /// Таблица [`HOT_LINE_TABLE`] лениво, ЧЕРЕЗ модуль [`crate::logic::hotline`] (проводка
    /// волны TD-J05 изначально парсила таблицу инлайн — теперь живой читатель один: модуль)
    /// (колонка `default` — строка как есть). Пустые ячейки узлов не создают — как
    /// отсутствующие ветки дерева `sub_470080`.
    pub(in crate::level::scene) fn ensure_hot_line(&mut self) {
        if self.hot_line_table.is_some() {
            return;
        }
        // Проводка модуля: парсит [`crate::logic::hotline`] — тот же файл, та же
        // грамматика TSV; сцена держит только плоские ключи `<колонка>.<строка>`
        // (колонка `default` — строка как есть), как их ищет `hot_line_lookup`.
        let mut map = std::collections::BTreeMap::new();
        match crate::logic::hotline::HotLine::load(&self.assets) {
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
        self.hot_line_table = Some(map);
    }

    /// Ключи-кандидаты виджета под курсором — реконструкция `sub_471D80` (виджет/лист) +
    /// `470610` (контекст) по НЕПУСТЫМ ячейкам шипнутой таблицы: подсказка показывается
    /// ровно там, где данные её дают.
    ///
    /// * виджеты JournalScreen (вкладки, стрелки, `power`, `*_update`): `<контекст>.<имя>`
    ///   (`news.up`, `database.up`, `journal.up`, `navigation.localmap.name`) — контекст
    ///   меняют активный лист и режим карты (`sub_470610`);
    /// * виджеты листа: `<ИмяЛиста>.<имя>` (`NewsSheet.channel`, `JournalSheet.ok`,
    ///   `DatabaseSheet.outfit` — они живут в колонке `default`);
    /// * карточка database: `<database.<юнит>>.DatabaseSheet.<имя>` — колонки
    ///   `database.outfit/tech/forces/people`.
    pub(in crate::level::scene) fn hot_line_candidates(
        &self,
        widget: &str,
        sheet: Option<&str>,
    ) -> Vec<String> {
        let context = match journal_active_sheet(self.screen_page) {
            Some("NewsSheet") => "news",
            Some("DatabaseSheet") => "database",
            Some("JournalSheet") => "journal",
            Some("NavigationSheet") => match self.navigation_mode {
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
                    .get(self.database_page)
                    .map(|unit| unit.widget)
                    .unwrap_or("");
                candidates.push(format!("database.{unit}.DatabaseSheet.{widget}"));
            }
            candidates.push(format!("{sheet}.{widget}"));
        }
        candidates.push(widget.to_owned());
        candidates
    }

    /// Поиск по дереву ключей — `sub_470080`: точный ключ, затем спуск по контексту
    /// (кандидаты уже упорядочены от частного к общему), промах — пустая строка.
    pub(in crate::level::scene) fn hot_line_lookup(&self, candidates: &[String]) -> String {
        let Some(table) = self.hot_line_table.as_ref() else {
            return String::new();
        };
        for key in candidates {
            if let Some(text) = table.get(key) {
                return text.clone();
            }
        }
        String::new()
    }

    /// Кадровый расчёт подсказки — место [`sub_471D80`] (порт считает его раз в кадр из
    /// [`Self::sync_in_game_screens`], оригинал — на движении мыши по форме). Текст
    /// меняется ТОЛЬКО при смене ключа (`sub_470080`'s хвост), промах гасит строку.
    pub(in crate::level::scene) fn sync_hot_line(&mut self) {
        self.ensure_hot_line();
        let mut text = String::new();
        if self.screens.current_name() == Some("JournalScreen")
            && self.flag_desc.is_none()
            && self.journal_question.is_none()
        {
            if let Some((x, y)) = self.cursor_screen {
                let (x, y) = (x as i32, y as i32);
                if let Some(journal) = self.in_game_screens.get("JournalScreen") {
                    let frame_hit = journal.hit_test(x, y).map(|widget| widget.name.clone());
                    // Виджет окна журнала — контекст активного листа + имя (`sub_471D80`).
                    // Мимо виджетов окна — активный лист: его виджеты испытываются со
                    // сдвигом окна, как в [`Self::screen_click`].
                    let (widget, sheet) = if let Some(name) = frame_hit {
                        (Some(name), None)
                    } else {
                        let (journal_x, journal_y) = journal.origin();
                        let sheet = journal_active_sheet(self.screen_page)
                            .and_then(|sheet| self.in_game_screens.get(sheet));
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
        if self.hot_line_key != text {
            self.hot_line_key = text.clone();
            if let Some(screen) = self.in_game_screens.get_mut("JournalScreen") {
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
            self.journal_theme = index;
            self.journal_entry = 0;
        }
    }

    /// Выбрать запись по id внутри текущей темы (команда 6).
    pub(in crate::level::scene) fn journal_select_entry_by_id(&mut self, id: i32) {
        let found = crate::logic::pol::runtime::peek(|runtime| {
            let diary = runtime.journal().diary();
            let themes: Vec<_> = diary.themes().collect();
            let theme = themes.get(self.journal_theme.min(themes.len().saturating_sub(1)))?;
            diary.entries_of(theme.id).position(|entry| entry.id == id)
        })
        .flatten();
        if let Some(index) = found {
            self.journal_entry = index;
        }
    }

    /// «да» вопроса удаления: команда 1 — унести тему (`Diary::remove` уносит и записи),
    /// выбрать следующую тему (по индексу, снятому ДО удаления — `58CCC0`); команда 3 —
    /// унести запись, выбрать соседнюю.
    pub(in crate::level::scene) fn journal_erase_confirm(&mut self, kind: JournalEraseKind) {
        match kind {
            JournalEraseKind::Theme => {
                let plan = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    let index = self.journal_theme.min(themes.len().saturating_sub(1));
                    themes
                        .get(index)
                        .map(|theme| (theme.id, index + 1 < themes.len(), index, themes.len()))
                })
                .flatten();
                if let Some((id, has_next, index, _count)) = plan {
                    crate::logic::pol::runtime::with(&self.assets, |runtime| {
                        runtime.journal_remove(id);
                    });
                    // Следующая тема = та же позиция, если она ещё есть (`58CCC0` — сосед
                    // ДО удаления); на последней — предыдущая, как ведёт себя clamp ниже.
                    self.journal_theme = if has_next {
                        index
                    } else {
                        index.saturating_sub(1)
                    };
                    self.journal_entry = 0;
                }
            }
            JournalEraseKind::Entry => {
                let plan = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    let theme =
                        themes.get(self.journal_theme.min(themes.len().saturating_sub(1)))?;
                    let entries: Vec<_> = diary.entries_of(theme.id).collect();
                    let index = self.journal_entry.min(entries.len().saturating_sub(1));
                    entries.get(index).map(|entry| (entry.id, index))
                })
                .flatten();
                if let Some((id, index)) = plan {
                    crate::logic::pol::runtime::with(&self.assets, |runtime| {
                        runtime.journal_remove(id);
                    });
                    // Соседняя запись: та же позиция (сдвинулась на место удалённой),
                    // на конце — предыдущая.
                    let count = crate::logic::pol::runtime::peek(|runtime| {
                        let diary = runtime.journal().diary();
                        let themes: Vec<_> = diary.themes().collect();
                        themes
                            .get(self.journal_theme)
                            .map_or(0, |theme| diary.entries_of(theme.id).count())
                    })
                    .unwrap_or(0);
                    self.journal_entry = if index < count {
                        index
                    } else {
                        count.saturating_sub(1)
                    };
                }
            }
        }
    }

    /// Поднять модальный вопрос удаления — `sub_550A90` ≙ [`QuestionBox::open`] поверх
    /// журнала. Текст — из `str_res.txt` по ключу; нет ни ключа, ни таблицы — вопроса
    /// нет, удаление не начинается (звонящий `QuestionBox`'s own contract). Ресурсы
    /// коробки (шрифт, кнопки, фон) прогреваются сразу — как у вопроса выхода.
    pub(in crate::level::scene) fn ask_journal_erase_question(
        &mut self,
        key: &str,
        kind: JournalEraseKind,
    ) {
        if self.journal_question.is_some() || self.question.is_some() {
            return;
        }
        let (width, height) = self.ui_canvas_i32();
        if let Some(question) = crate::shell::question_box::QuestionBox::open(
            &self.assets,
            &self.strings,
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
            self.journal_question = Some((question, kind));
        }
        // Вопрос не построился — команда не исполняется: в оригинале отсутствие таблицы
        // убивает форму раньше, чем что-то удаляется.
    }

    /// Насос вопроса удаления — тот же модальный слой, что у вопроса меню
    /// ([`Self::pump_ingame_menu`]'s question arm): `Y`/`N` клавишами, мышью по кнопкам,
    /// всё остальное съедается до ответа. Ответ читает [`Self::journal_erase_confirm`].
    /// Бокс снимается ТОЛЬКО ответом: незнакомая клавиша и отпускание мимо кнопок
    /// оставляют его в кадре — контракт `sub_477370` (sentinel −1 @ `0x4773A7` держит
    /// бокс до записи ответа в `QuestionBox+0x60`).
    pub(in crate::level::scene) fn pump_journal_question(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;
        use skin_ui::scene::UiMouseButton;
        let Some((question, _)) = self.journal_question.as_mut() else {
            return None;
        };
        let answer = match event {
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let Some(cursor) = self.cursor_screen else {
                    return Some(SceneCmd::Continue);
                };
                let (x, y) = (cursor.0 as i32, cursor.1 as i32);
                if *state == UiElementState::Pressed {
                    question.on_mouse_down(x, y);
                    return Some(SceneCmd::Redraw);
                }
                question.on_mouse_up(x, y)
            }
            // ⌨️ `Y`/`N` ≙ `sub_477370`; Esc и всякая другая клавиша (`Answer::Pending`)
            // бокс НЕ закрывают — как в насосе меню-вопроса.
            UiEvent::Key { .. } => match question.on_event(event) {
                Answer::Pending => return Some(SceneCmd::Continue),
                answered => answered,
            },
            // События окна пропускаются (Focus гасит зажатие кнопки). Курсор — тоже:
            // `Continue` не перерисовывает кадр, и квадрат курсора замирал до ответа
            // (живой баг владельца, 2026-09-22) — образец: `UiEvent::CursorPosition`
            // меню-вопроса пропускается, позицию пишет [`Self::place_own_cursor`].
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close => return None,
            UiEvent::CursorPosition { .. } => return None,
            _ => return Some(SceneCmd::Continue),
        };
        if matches!(answer, Answer::Pending) {
            // Отпускание мимо кнопок — ответа нет: бокс держится, кадр перерисовывается
            // (кнопка отжимается) — как `Answer::Pending => Redraw` у меню-вопроса.
            return Some(SceneCmd::Redraw);
        }
        let Some((_, kind)) = self.journal_question.take() else {
            return Some(SceneCmd::Redraw);
        };
        Some(match answer {
            Answer::Yes => {
                self.journal_erase_confirm(kind);
                SceneCmd::Redraw
            }
            // «нет» — тема/запись остаются (`sub_58ED90` просто не зовёт слот удаления).
            _ => SceneCmd::Redraw,
        })
    }

    // ───────── Полный журнал: вкладка database (реестр знаний) ─────────

    /// Таблицы для карточек — лениво, один раз (та же роль, что у [`Self::trader_table`]:
    /// чтение при показе экрана, не при загрузке уровня; оригинал строит `Info`-объекты
    /// фабриками из тех же таблиц по первому спросу).
    pub(in crate::level::scene) fn ensure_handbook_catalog(&mut self) {
        if self.handbook_catalog.is_some() {
            return;
        }
        match crate::logic::handbook::HandbookCatalog::load(&self.assets) {
            Ok(catalog) => self.handbook_catalog = Some(catalog),
            Err(error) => eprintln!(
                "kdr level {}: справочники карточек не читаются: {error}",
                self.level_name
            ),
        }
    }

    /// Таблица точек карт ([`NAVIGATION_FLAG_TABLE`]) — читается один раз лениво,
    /// тем же приёмом, что [`Self::ensure_handbook_catalog`] и [`Self::ensure_trader_table`].
    /// Нечитаемый файл — не отказ: карта без точек, как в оригинале без таблицы.
    pub(in crate::level::scene) fn ensure_navigation_flags(&mut self) {
        if self.navigation_flag_rows.is_some() {
            return;
        }
        let rows = load_navigation_flag_rows(&self.assets);
        self.navigation_flag_rows = Some(rows);
    }

    /// Вид вкладки database для юнита `page`: темы с записями (`unit_view`) — ОДИН список,
    /// которым пользуются рисование, навигация и гашение «непрочитано», чтобы не разойтись.
    /// Каталога нет (таблицы не читаются) — `None`: навигация мертва, виджеты пусты.
    pub(in crate::level::scene) fn database_view(
        &self,
        page: usize,
    ) -> Option<crate::logic::handbook::UnitView> {
        let catalog = self.handbook_catalog.as_ref()?;
        let unit = &crate::logic::handbook::UNITS.get(page)?;
        Some(crate::logic::handbook::unit_view(
            unit,
            &self.handbook,
            catalog,
            &self.item_tables,
            &self.strings,
        ))
    }

    /// Пуст ли ЮНИТ — по его собственному фильтру итератора (слот 2 юнита,
    /// `begin(fm=0) == end`), а не по всему архиву: архив сущностей с техникой пуст для
    /// юнита `people` (фильтр 0x100) — аннотация 0x596090 в kdgame-journal.jsonl.
    pub(in crate::level::scene) fn database_unit_is_empty(&self, page: usize) -> bool {
        crate::logic::handbook::UNITS.get(page).is_none_or(|unit| {
            self.handbook
                .archive(unit.side)
                .iter(unit.filter, 0)
                .next()
                .is_none()
        })
    }

    /// ≙ `sub_5913A0`, ветка активации (`a2 == 1`): журналу, чей лист database открывается,
    /// активным юнитом назначается ПЕРВАЯ НЕПУСТАЯ под-вкладка (прежний выбор не хранится —
    /// поведение безусловного выбора), и её текущая запись показывается — а показ гасит
    /// «непрочитано» (`sub_590DB0` и три брата).
    pub(in crate::level::scene) fn database_activate(&mut self) {
        self.database_page = (0..crate::logic::handbook::UNITS.len())
            .find(|page| !self.database_unit_is_empty(*page))
            .unwrap_or(0);
        self.database_mark_current_read();
    }

    /// ≙ `sub_5913A0`, ветка `a2 == 0` (повторный показ без перезапуска выбора): активный
    /// юнит опустел — сдвиг к первому непустому (`LABEL_26`); затем показ текущей записи.
    pub(in crate::level::scene) fn database_refresh(&mut self) {
        if self.database_unit_is_empty(self.database_page) {
            if let Some(first) = (0..crate::logic::handbook::UNITS.len())
                .find(|page| !self.database_unit_is_empty(*page))
            {
                self.database_page = first;
            }
        }
        self.database_mark_current_read();
    }

    /// Гасить бит 0 у записи, которая стоит на экране СЕЙЧАС. Вызывается из активации, из
    /// навигации и из смены под-вкладки — тех же точек, где оригинал зовёт `select`.
    pub(in crate::level::scene) fn database_mark_current_read(&mut self) {
        // Каталог нужен самой раскладке тем; при активации журнала он может быть ещё не
        // прочитан — читаем здесь, а не только в кадровом sync.
        self.ensure_handbook_catalog();
        let Some(view) = self.database_view(self.database_page) else {
            return;
        };
        let unit = &crate::logic::handbook::UNITS[self.database_page];
        let Some((_, records)) = view.topics.get(self.database_cursor[self.database_page].0) else {
            return;
        };
        if let Some(node) = records.get(self.database_cursor[self.database_page].1) {
            self.handbook
                .mark_read(unit.side, node.type_mask, &node.sys_name);
        }
    }

    /// Стрелки листа database: `topic`/`record` — сдвиги (-1/0/+1). Смена темы сбрасывает
    /// запись на первую; границы — зацикливание в пределах группы (тот же ответ ревью
    /// Что и у листа дневника: `sub_58CD00`/`sub_58CD80` переставляют итератор на
    /// противоположный конец группы). Потом показывается новая текущая запись — с гашением.
    pub(in crate::level::scene) fn database_navigate(&mut self, topic: isize, record: isize) {
        let Some(view) = self.database_view(self.database_page) else {
            return;
        };
        let page = self.database_page;
        let (topic_pos, record_pos) = self.database_cursor[page];
        let topic_count = view.topics.len();
        if topic_count == 0 {
            return;
        }
        if topic != 0 {
            let next = ((topic_pos as isize) + topic).rem_euclid(topic_count as isize) as usize;
            if next != topic_pos {
                self.database_cursor[page] = (next, 0);
            }
        }
        if record != 0 {
            let record_count = view.topics[self.database_cursor[page].0].1.len();
            if record_count > 0 {
                let next =
                    ((record_pos as isize) + record).rem_euclid(record_count as isize) as usize;
                self.database_cursor[page].1 = next;
            }
        }
        self.database_mark_current_read();
    }

    /// Клик по кнопке под-вкладки (`outfit`/`tech`/`forces`/`people`): пустой юнит кнопкой
    /// не является (`sub_470E40` его погасил), непустой становится активным и показывает
    /// свою текущую запись.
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
        self.database_page = page;
        self.database_mark_current_read();
    }

    /// Карточка текущей записи активного юнита — разложенное по виджетам содержимое
    /// (`sub_472150`): имя, описание, статы (`left`/`right`), баннер. Пустая тема — `None`
    /// (виджеты гасятся, `sub_472150(sheet, nullptr, ...)`).
    pub(in crate::level::scene) fn database_card(&self) -> Option<DatabaseCard> {
        let catalog = self.handbook_catalog.as_ref()?;
        let page = self.database_page;
        let unit = &crate::logic::handbook::UNITS[page];
        let view = self.database_view(page)?;
        let (_, records) = view.topics.get(self.database_cursor[page].0)?;
        let node = records.get(self.database_cursor[page].1)?;
        Some(DatabaseCard {
            name: catalog.display_name(unit.side, &node.sys_name, &self.item_tables),
            description: catalog.description(unit.side, &node.sys_name, &self.item_tables),
            stats: catalog.stat_rows(unit.side, &node.sys_name),
            banner: format!("{}{}.tga", unit.banner_dir, node.sys_name),
        })
    }

    /// Состояние четырёх кнопок под-вкладок: погашена (2) у пустого архива, зажата (1) у
    /// активной, норма (0) у остальных непустых — `sub_470E40` + `sub_471260` вместе.
    pub(in crate::level::scene) fn database_tab_states(&self) -> [usize; 4] {
        let mut states = [0usize; 4];
        for (index, state) in states.iter_mut().enumerate() {
            if self.database_unit_is_empty(index) {
                *state = 2;
            }
        }
        states[self.database_page] = if states[self.database_page] == 2 {
            2
        } else {
            1
        };
        states
    }
}

/// The three tabs of `JournalScreen`, in the order their buttons sit on the sheet — the sheet each
/// one shows, and the `static` whose lit state marks it as current.
/// Страница листа новостей — без вкладки-кнопки (в `JournalScreen.txt` её
/// нет; вход — `591A70` при непрочитанных новостях и повторный клик активной вкладки,
/// код 4 у `4717E0`). За пределами `JOURNAL_TABS`, поэтому ни одна вкладка не подсвечена.
pub(in crate::level::scene) const JOURNAL_NEWS_PAGE: usize = 3;

pub(in crate::level::scene) const JOURNAL_TABS: [(&str, &str); 3] = [
    ("database", "DatabaseSheet"),
    ("journal", "JournalSheet"),
    ("navigation", "NavigationSheet"),
];

/// Все ЧЕТЫРЕ листа-ребёнка `JournalScreen` — вкладки и лист новостей без вкладки.
/// KDR-147-хвост (живой прогон владельца 2026-09-21): их раскладка не центрирует
/// [`GameScene::layout_in_game_screens`] — у оригинала все четверо дети ЖУРНАЛА
/// (`sub_46ECB0` кладёт их через `sub_45CDC0`), едут вместе с ним, и рисует их
/// [`Self::interface_overlay`] со смещением окна журнала. `NewsSheet` попал сюда
/// последним: центрированный в устройстве, он уезжал с авторского места (140,81) на
/// центр окна, и текст новости вставал справа-внизу поверх игры, а внутри рамки
/// журнала оставалась пустота.
pub(in crate::level::scene) const JOURNAL_SHEETS: [&str; 4] = [
    "JournalSheet",
    "DatabaseSheet",
    "NavigationSheet",
    "NewsSheet",
];

/// Лист журнала, показываемый на странице `page`: одна из трёх вкладок или лист новостей.
/// ЕДИНСТВЕННЫЙ источник выбора активного листа — рисование
/// ([`GameScene::interface_overlay`]) и клик-тракт ([`GameScene::screen_click`]) обязаны
/// спрашивать его одинаково, иначе лист новостей рисуется там, где не кликается (и наоборот).
#[must_use]
pub(in crate::level::scene) fn journal_active_sheet(page: usize) -> Option<&'static str> {
    if page == JOURNAL_NEWS_PAGE {
        Some("NewsSheet")
    } else {
        JOURNAL_TABS.get(page).map(|(_, sheet)| *sheet)
    }
}

/// Карточка одной записи вкладки `database` — то, что `sub_472150` раскладывает по виджетам
/// листа: `name` ← имя, `text` ← описание, `left`/`right` ← подписи и значения статов
/// (строки через `\n`, как ostream оригинала), `banner` — путь баннера `image_place`
/// (`<каталог><sys_name>.tga`, каталог — `sub_45C260`).
pub(in crate::level::scene) struct DatabaseCard {
    pub(in crate::level::scene) name: String,
    pub(in crate::level::scene) description: String,
    pub(in crate::level::scene) stats: Vec<(&'static str, String)>,
    pub(in crate::level::scene) banner: String,
}

/// Таблица точек карт вкладки navigation — `Scripts/interface/Flags.txt`, колонки
/// `level color xy hint image description` [ДАН]. ≙ `off_6F2678 = "scripts/interface/Flags.txt"`
/// в `sub_46E790` (конструктор NavigationSheet).
pub(in crate::level::scene) const NAVIGATION_FLAG_TABLE: &str = "Flags";

/// Таблица подсказок журнала ≙ `scripts/interface/HotLine.txt` (строка
/// `0x6869C8`, читается конструктором формы журнала). Колонки после `name` — КЛЮЧИ
/// контекстов (`news`, `database`, `database.outfit`, …, `default`), строки — имена
/// виджетов или точечные суффиксы (`NewsSheet.channel`); текст ячейки — подсказка.
pub(in crate::level::scene) const HOT_LINE_TABLE: &str = "HotLine";

/// Одна строка [`NAVIGATION_FLAG_TABLE`] — точка на карте уровня.
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct NavigationFlagRow {
    /// `level` — sys_name карты (`h_house`, `china_town`, …).
    pub level: String,
    /// `color` — цвет маркера: картинка `Levels/Flags/<color>_n.tga`.
    pub color: String,
    /// `x` в системе картинки карты [ДАН] (`xy` = «378,254»).
    pub x: i32,
    /// `y` там же.
    pub y: i32,
    /// `description` — текст `FlagDescScreen` (`sub_46E790` кладёт её в `Flag+17`,
    /// `sub_471560` передаёт в `sub_45DCF0` → `sub_45EE50` показывает в `content`).
    pub description: String,
    /// `image` — базовое имя картинки места `Levels/Places/<image>.tga`
    /// (тот же `sub_46E790`: `+23`, картинка центрируется в `image_place`).
    pub image: String,
}

/// Точка, отобранная для ТЕКУЩЕГО уровня, — то, что рисует кадр.
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct NavigationFlag {
    /// Путь маркера `pictures/interface/JournalScreen/Levels/Flags/<color>_n.tga`.
    pub picture: String,
    /// `x` относительно левого края картинки карты.
    pub x: i32,
    /// `y` относительно верхнего края.
    pub y: i32,
    /// Описание флага для `FlagDescScreen` (см. [`NavigationFlagRow`]).
    pub description: String,
    /// Картинка места `Levels/Places/<image>.tga` для того же окна.
    pub image: String,
}

/// Какой из двух `edit`-виджетов JournalSheet открыт — аргумент `sub_470CF0`
/// (0 = заголовок темы, 1 = содержимое записи). Назван словами, чтобы код читался:
/// `JournalEditorKind::Header` ≙ `sub_470CF0(node, 0, …)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum JournalEditorKind {
    /// `newtheme` → команда 5: заголовок новой темы (`theme_edit`).
    Header,
    /// `newentry` → команда 6: текст новой записи под выбранной темой (`content_edit`).
    Content,
}

/// Чьё удаление сейчас спрашивают — команды 1/3 `sub_58ED90` с их текстами
/// вопросов `str_res.txt` (`jf_can_erase_theme` — «Удаление темы приведет к удалению всех
/// записей темы…», `jf_can_erase_entry` — «После удаления запись нельзя будет
/// восстановить!»).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum JournalEraseKind {
    /// Команда 1 (`deltheme`): унести тему вместе с записями (`Diary::remove`).
    Theme,
    /// Команда 3 (`delentry`): убрать одну запись.
    Entry,
}

/// Поднятый `FlagDescScreen` — контент и картинка флага (`sub_45EE50`), позиция
/// относительно журнала (`sub_471560`: `journal + (238, 124)`). Пока висит, ест весь ввод
/// (`45F7E0`); колесо над окном съедается — «прокрутка текстбокса» в порту не рисуется
/// нигде.
pub(in crate::level::scene) struct FlagDescWindow {
    /// Лист `FlagDescScreen.txt`, разобранный на окно (ok/content/image_place).
    pub(in crate::level::scene) screen: crate::logic::interface::Screen,
    /// Сдвиг листа в устройственных координатах ≙ `(journal.left + 238, journal.top + 124)`.
    pub(in crate::level::scene) offset: (i32, i32),
    /// Картинка места `Levels/Places/<image>.tga` — рисуется поверх `image_place`
    /// натуральным размером по центру ([`UiBuilder::picture_centered`] ≙ `sub_45EE50`).
    pub(in crate::level::scene) image: Option<String>,
}

/// Карта эпизода — runtime-диалог `MapEpisode<эпизод+1>` (`sub_471FB0`):
/// фон `map.tga` и по статик-метке на каждый уровень эпизода с картинками `_n`/`_s`
/// (текущий уровень подсвечивается `_s` — `sub_4728C0`).
pub(in crate::level::scene) struct EpisodeMap {
    /// Фон ≙ виджет `background` таблицы: картинка и регион.
    pub(in crate::level::scene) background: String,
    pub(in crate::level::scene) background_region: crate::logic::interface::Region,
    /// Метки уровней: имя виджета ≙ sys_name уровня (`h_house`, `china_town`, …).
    pub(in crate::level::scene) markers:
        Vec<(String, crate::logic::interface::Region, String, String)>,
}

impl EpisodeMap {
    /// Разобрать `MapEpisode<N>.txt` (N = эпизод + 1, `sprintf "%s%d"` у `sub_471FB0`).
    /// Нечитаемая таблица — `None`: городская карта молча не показывается, как в оригинале
    /// без файла (`sub_45C8F0` бросает, и форму убивает — порт тише, но живее).
    pub(in crate::level::scene) fn load(
        assets: &crate::shell::Assets,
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
