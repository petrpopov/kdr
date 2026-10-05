use crate::level::scene::*;

/// Дневник: страница, запись, лента новостей, редактор, вопрос о стирании и отметки опроса.
pub(in crate::level::scene) struct JournalUi {
    /// Тема дневника и запись в ней, показанные вкладкой `journal` (0-based в [`crate::logic::pol::journal::Diary::themes`] и [`crate::logic::pol::journal::Diary::entries_of`]).
    /// ≙ пара `JF_DiarySheet` в `+28`/`+32`, которую лист СЕРИАЛИЗУЕТ (`sub_58E3C0`; `sub_593180` пишет тему, `sub_591CE0` запись):
    /// выбор переживает закрытие журнала, `screen_page = 0` в [`GameScene::open_screen`] их не трогает.
    pub(in crate::level::scene) theme: usize,
    /// См. [`JournalUi::theme`].
    pub(in crate::level::scene) entry: usize,
    /// Курсор листа новостей — индекс в [`crate::logic::pol::journal::NewsPool`].
    /// Канал берётся из записи (`NewsInfo::channel`); up/down (`58EAF0` коды 0/1) циклично меняют канал, left/right (2/3) — запись внутри канала.
    pub(in crate::level::scene) news_cursor: usize,
    /// Открытый редактор дневника (`sub_470CF0`): `Some(Header)` — заголовок новой темы (`theme_edit`), `Some(Content)` — текст записи (`content_edit`).
    /// Закрывают `ok` (команды 5/6) и `cancel`/`Esc` (`sub_470830(...,1)`, `sub_471CC0`).
    pub(in crate::level::scene) editor: Option<JournalEditorKind>,
    /// Буфер ввода: оригинал читает его из виджета `edit` слотом `sub_471210(0|1)`; у порта ввод приходит клавишами (`UiEvent::Key`).
    pub(in crate::level::scene) editor_text: String,
    /// Вопрос об удалении, ждущий ответа: команды 1/3 `sub_58ED90` показывают `jf_can_erase_theme`/`jf_can_erase_entry` (`sub_550A90` → модальный `QuestionBox`), удаляют ТОЛЬКО на «да».
    /// У вопроса журнала свой насос [`GameScene::pump_journal_question`]: общий [`Questions::menu`] живёт под оверлеем меню, а дневник спрашивает при закрытом меню.
    pub(in crate::level::scene) question:
        Option<(crate::shell::question_box::QuestionBox, JournalEraseKind)>,
    /// ≙ `dword_710F20`: снимок формы счётчика изменений дневника ([`crate::logic::pol::runtime::PolRuntime::journal_stamp`], ≙ `dword_710F24`).
    /// Берётся, когда [`GameScene::poll_journal`] решает, что панели нужно сказать; счётчик принадлежит дневнику, снимок — `GameFormImp` (`sub_57CC60`).
    pub(in crate::level::scene) stamp: u64,
    /// ≙ `GameFormImp+84`: показание часов уровня, когда должен идти следующий опрос дневника; перевзводится на `clock + ``JOURNAL_POLL_PERIOD` (`sub_569F30`: `this+84 = this+85 + dword_70D960`).
    pub(in crate::level::scene) poll_due: f32,
}

/// Строка дневника на экране: тексты виджетов `JournalSheet` и пара «тема, запись» для гашения «непрочитано».
pub(in crate::level::scene) struct DiaryLine {
    /// Заголовок темы → `theme_name`.
    pub(in crate::level::scene) theme_name: String,
    /// «тема/всего тем» → `theme_number`.
    pub(in crate::level::scene) theme_number: String,
    /// «запись/записей» → `entry_number`.
    pub(in crate::level::scene) entry_number: String,
    /// Тело записи → `content`.
    pub(in crate::level::scene) content: String,
    /// Пара (id темы, id записи) на экране; `None`, когда записей нет.
    pub(in crate::level::scene) shown: Option<(i32, i32)>,
}

impl DiaryLine {
    fn empty() -> Self {
        Self {
            theme_name: String::new(),
            theme_number: "00/00".to_owned(),
            entry_number: "00/00".to_owned(),
            content: String::new(),
            shown: None,
        }
    }
}

impl JournalUi {
    /// Навигация по квестовому логу ≙ команды листа дневника `sub_58E9A0` (`0x58E9A0`): сдвиг темы на `theme` и записи на `entry` (-1/0/+1); 0/1 (up/down) → `sub_593180` = ЗАПИСЬ, 2/3 → `sub_591CE0` = ТЕМА; границы ЗАЦИКЛЕНЫ в группе (`sub_58CD00`/`sub_58CD80`; кламп — изобретение порта); смена темы сбрасывает запись (`sub_5910A0`, `0x5910A0`); пустой журнал мёртв, хранилище читается через `peek`.
    /// `news_navigate` ≙ `sub_58EAF0`: 0/1 — циклический канал (distinct-заголовки пула), 2/3 — запись внутри канала; пустой пул — молча.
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
                self.news_cursor = channels[target].1;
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
                    .position(|&index| index == self.news_cursor)
                    .unwrap_or(0);
                let step = if code == 3 { 1 } else { same.len() - 1 };
                self.news_cursor = same[(position + step) % same.len()];
            }
            _ => {}
        }
    }

    /// Сдвиг темы/записи дневника стрелками листа (см. [`JournalUi::news_navigate`]: те же правила цикла).
    pub(in crate::level::scene) fn navigate(&mut self, theme: isize, entry: isize) {
        let theme_pos = self.theme;
        let entry_pos = self.entry;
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
                self.theme = next;
                // Новая тема — первая запись (`sub_5910A0`).
                self.entry = 0;
            }
        }
        if entry != 0 && entry_count > 0 {
            self.entry = ((entry_pos as isize) + entry).rem_euclid(entry_count as isize) as usize;
        }
    }

    /// Открыть редактор: `sub_470CF0` прячет `theme_name`/`content`, показывает `theme_edit`/`content_edit` (один из двух) и `ok`/`cancel`. Буфер пуст: оригинал зовёт с `byte_6820FC`.
    pub(in crate::level::scene) fn editor_open(&mut self, kind: JournalEditorKind) {
        self.editor = Some(kind);
        self.editor_text = String::new();
    }

    /// Закрыть редактор без принятия ≙ `sub_470830(..., 1)`; видимость восстановят кадровые ветки, здесь только состояние.
    pub(in crate::level::scene) fn editor_close(&mut self) {
        self.editor = None;
        self.editor_text = String::new();
    }

    /// Печать в буфер редактора ([`UiEvent::Text`]). `edit_length` темы = 100 (`JournalSheet.txt`); у multiedit длины нет. Сверх лимита символ отбрасывается; управляющие символы (winit включает их в `KeyEvent::text`, но они же идут по каналу `Key`) в буфер не пишутся. `true`, если что-то напечатано.
    pub(in crate::level::scene) fn type_text(&mut self, text: &str) -> bool {
        let limit = match self.editor {
            Some(JournalEditorKind::Header) => 100,
            _ => usize::MAX,
        };
        let mut typed = false;
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            if self.editor_text.chars().count() >= limit {
                break;
            }
            self.editor_text.push(ch);
            typed = true;
        }
        typed
    }

    /// ≙ `sub_594C80` (дневник, `a2 == 1`): первая по порядку записи ЗАПИСЬ (родитель не ноль) с битом «непрочитано» — её тема и сама запись выходят на экран; записей нет — первая непрочитанная тема. Непрочитанного нет — позиция не меняется. Гасит бит показ ([`GameScene::sync_journal_screens`]), не этот шаг.
    pub(in crate::level::scene) fn jump_to_unread(&mut self) {
        let target = crate::logic::pol::runtime::peek(|runtime| {
            let records = runtime.journal().diary().records();
            let unread = |record: &&crate::logic::pol::journal::Record| record.flag & 1 != 0;
            records
                .iter()
                .find(|record| record.parent != 0 && unread(record))
                .map(|entry| (entry.parent, Some(entry.id)))
                .or_else(|| records.iter().find(unread).map(|theme| (theme.id, None)))
        })
        .flatten();
        let Some((theme, entry)) = target else {
            return;
        };
        self.select_theme_by_id(theme);
        if let Some(entry) = entry {
            self.select_entry_by_id(entry);
        }
    }

    /// Выбрать тему по id (команда 5: `sub_5910A0` — тема и её первая запись).
    pub(in crate::level::scene) fn select_theme_by_id(&mut self, id: i32) {
        let found = crate::logic::pol::runtime::peek(|runtime| {
            runtime
                .journal()
                .diary()
                .themes()
                .position(|theme| theme.id == id)
        })
        .flatten();
        if let Some(index) = found {
            self.theme = index;
            self.entry = 0;
        }
    }

    /// Выбрать запись по id внутри текущей темы (команда 6).
    pub(in crate::level::scene) fn select_entry_by_id(&mut self, id: i32) {
        let found = crate::logic::pol::runtime::peek(|runtime| {
            let diary = runtime.journal().diary();
            let themes: Vec<_> = diary.themes().collect();
            let theme = themes.get(self.theme.min(themes.len().saturating_sub(1)))?;
            diary.entries_of(theme.id).position(|entry| entry.id == id)
        })
        .flatten();
        if let Some(index) = found {
            self.entry = index;
        }
    }

    /// «Да» вопроса удаления: команда 1 — убрать тему (`Diary::remove` уносит и записи) и выбрать следующую по индексу, снятому ДО удаления (`58CCC0`); команда 3 — убрать запись, выбрать соседнюю.
    pub(in crate::level::scene) fn erase_confirm(
        &mut self,
        kind: JournalEraseKind,
        level: &LevelData,
    ) {
        match kind {
            JournalEraseKind::Theme => {
                let plan = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    let index = self.theme.min(themes.len().saturating_sub(1));
                    themes
                        .get(index)
                        .map(|theme| (theme.id, index + 1 < themes.len(), index, themes.len()))
                })
                .flatten();
                if let Some((id, has_next, index, _count)) = plan {
                    crate::logic::pol::runtime::with(&level.assets, |runtime| {
                        runtime.journal_remove(id);
                    });
                    // Следующая тема — та же позиция, если есть (`58CCC0`: сосед ДО удаления); на последней — предыдущая (clamp ниже).
                    self.theme = if has_next {
                        index
                    } else {
                        index.saturating_sub(1)
                    };
                    self.entry = 0;
                }
            }
            JournalEraseKind::Entry => {
                let plan = crate::logic::pol::runtime::peek(|runtime| {
                    let diary = runtime.journal().diary();
                    let themes: Vec<_> = diary.themes().collect();
                    let theme = themes.get(self.theme.min(themes.len().saturating_sub(1)))?;
                    let entries: Vec<_> = diary.entries_of(theme.id).collect();
                    let index = self.entry.min(entries.len().saturating_sub(1));
                    entries.get(index).map(|entry| (entry.id, index))
                })
                .flatten();
                if let Some((id, index)) = plan {
                    crate::logic::pol::runtime::with(&level.assets, |runtime| {
                        runtime.journal_remove(id);
                    });
                    // Соседняя запись: та же позиция (сдвинулась на место удалённой), на конце — предыдущая.
                    let count = crate::logic::pol::runtime::peek(|runtime| {
                        let diary = runtime.journal().diary();
                        let themes: Vec<_> = diary.themes().collect();
                        themes
                            .get(self.theme)
                            .map_or(0, |theme| diary.entries_of(theme.id).count())
                    })
                    .unwrap_or(0);
                    self.entry = if index < count {
                        index
                    } else {
                        count.saturating_sub(1)
                    };
                }
            }
        }
    }

    /// Насос вопроса удаления — тот же модальный слой, что у вопроса меню ([`GameScene::pump_ingame_menu`]): `Y`/`N`, мышь по кнопкам, остальное съедается до ответа. Ответ читает [`JournalUi::erase_confirm`].
    /// Бокс снимается ТОЛЬКО ответом: незнакомая клавиша и отпускание мимо кнопок его оставляют — контракт `sub_477370` (sentinel −1 @ `0x4773A7` держит бокс до записи ответа в `QuestionBox+0x60`).
    /// `cursor` — позиция курсора на экране (из ввода сцены).
    pub(in crate::level::scene) fn pump_question(
        &mut self,
        event: &UiEvent,
        cursor: Option<(f32, f32)>,
        level: &LevelData,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;
        use skin_ui::scene::UiMouseButton;
        let Some((question, _)) = self.question.as_mut() else {
            return None;
        };
        let answer = match event {
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                let Some(cursor) = cursor else {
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
            // События окна пропускаются (Focus гасит зажатие кнопки). Курсор тоже: `Continue` не перерисовывает кадр, и квадрат курсора замирал бы до ответа; позицию пишет [`GameScene::place_own_cursor`].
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
        let Some((_, kind)) = self.question.take() else {
            return Some(SceneCmd::Redraw);
        };
        Some(match answer {
            Answer::Yes => {
                self.erase_confirm(kind, level);
                SceneCmd::Redraw
            }
            // «Нет» — тема/запись остаются (`sub_58ED90` просто не зовёт слот удаления).
            _ => SceneCmd::Redraw,
        })
    }

    /// Тексты вкладки journal: тема и запись под курсором дневника ([`JournalUi::theme`]/[`JournalUi::entry`]) из хранилища `PolRuntime` (читается через `peek`). Раскладка порта: заголовок темы → `theme_name`, «тема/всего тем» → `theme_number`, «запись/записей» → `entry_number`, тело → `content`.
    pub(in crate::level::scene) fn diary_line(&self) -> DiaryLine {
        crate::logic::pol::runtime::peek(|runtime| {
            let diary = runtime.journal().diary();
            let themes: Vec<_> = diary.themes().collect();
            if themes.is_empty() {
                return DiaryLine::empty();
            }
            let theme_index = self.theme.min(themes.len() - 1);
            let theme = themes[theme_index];
            let entries: Vec<_> = diary.entries_of(theme.id).collect();
            let entry_text = entries
                .get(self.entry.min(entries.len().saturating_sub(1)))
                .map_or(String::new(), |entry| entry.text.clone());
            let entry_counter = if entries.is_empty() {
                "00/00".to_owned()
            } else {
                format!(
                    "{:02}/{:02}",
                    self.entry.min(entries.len() - 1) + 1,
                    entries.len()
                )
            };
            // Пара на экране — для гашения «непрочитано» (ид `None`, когда записей нет).
            let shown = entries
                .get(self.entry.min(entries.len().saturating_sub(1)))
                .map(|entry| (theme.id, entry.id));
            DiaryLine {
                theme_name: theme.text.clone(),
                theme_number: format!("{:02}/{:02}", theme_index + 1, themes.len()),
                entry_number: entry_counter,
                content: entry_text,
                shown,
            }
        })
        .unwrap_or_else(DiaryLine::empty)
    }

    /// Лист `JournalSheet`: тексты строки дневника и видимость пар «показ ↔ ввод» редактора.
    pub(in crate::level::scene) fn fill_sheet(
        &self,
        screen: &mut crate::logic::interface::Screen,
        line: &DiaryLine,
    ) {
        // Заголовок ТЕМЫ — в полосу `theme_name`, ТЕЛО записи — в широкое окно `content`; счётчики при своих текстах (`theme_number` — тема/всего тем, `entry_number` — запись/записей в теме).
        set_widget_text(screen, "theme_name", line.theme_name.clone());
        set_widget_text(screen, "theme_number", line.theme_number.clone());
        set_widget_text(screen, "entry_number", line.entry_number.clone());
        set_widget_text(screen, "content", line.content.clone());
        // (`sub_470CF0`/`sub_470830`) видимость пар «показ ↔ ввод». Режим показа: `theme_edit`/`content_edit`/`ok`/`cancel` спрятаны конструктором (`sub_46F210`) — это меряет `debug_screen_widget_visible`.
        // Режим ввода: показывается ОДИН edit (Header → `theme_edit`, Content → `content_edit`), оба показ-виджета спрятаны, `ok`/`cancel` видны; буфер кладётся в тело edit'а, где его читает `sub_471210`.
        let editor = self.editor;
        let buffer = self.editor_text.clone();
        for widget in ["theme_edit", "content_edit", "ok", "cancel"] {
            let visible = match (editor, widget) {
                (Some(JournalEditorKind::Header), "theme_edit")
                | (Some(JournalEditorKind::Content), "content_edit")
                | (Some(_), "ok" | "cancel") => true,
                _ => false,
            };
            if let Some(w) = screen.widget_mut(widget) {
                w.visible = visible;
            }
        }
        if let Some(kind) = editor {
            let edit_widget = match kind {
                JournalEditorKind::Header => "theme_edit",
                JournalEditorKind::Content => "content_edit",
            };
            set_widget_text(screen, edit_widget, buffer);
        }
        // Показ-виджеты в режиме ввода спрятаны целиком (`sub_470CF0`), при закрытии редактора возвращаются (`sub_470830`): раньше их прятали, но никто не возвращал — «текст журнала исчезает после закрытия» при любом способе закрытия (ok/Esc/вопрос удаления).
        for widget in ["theme_name", "content"] {
            if let Some(w) = screen.widget_mut(widget) {
                w.visible = editor.is_none();
            }
        }
    }

    /// Строка листа новостей: канал, текст, курсор и картинка текущей записи (`5918D0`/`591C00` строят список каналов и ставят текущую новость); `None` — пул пуст.
    pub(in crate::level::scene) fn news_line(&self) -> Option<(String, String, usize, String)> {
        crate::logic::pol::runtime::peek(|runtime| {
            let items = runtime.news().items();
            let cursor = self.news_cursor.min(items.len().saturating_sub(1));
            items.get(cursor).map(|item| {
                (
                    item.channel.clone(),
                    item.text.clone(),
                    cursor,
                    item.image.clone(),
                )
            })
        })
        .flatten()
    }
}
