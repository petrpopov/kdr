use crate::level::scene::*;

/// Дневник: страница, запись, лента новостей, редактор, вопрос о стирании и отметки опроса.
pub(in crate::level::scene) struct JournalUi {
    /// Тема дневника и запись в ней, показанные вкладкой `journal` (0-based в [`crate::logic::pol::journal::Diary::themes`] и [`crate::logic::pol::journal::Diary::entries_of`]).
    /// ≙ пара `JF_DiarySheet` в `+28`/`+32`, которую лист СЕРИАЛИЗУЕТ (`sub_58E3C0`; `sub_593180` пишет тему, `sub_591CE0` запись):
    /// выбор переживает закрытие журнала, `screen_page = 0` в [`GameScene::open_screen`] их не трогает.
    pub(in crate::level::scene) theme: usize,
    /// См. [`GameScene::journal_theme`].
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
    /// ≙ `GameFormImp+84`: показание часов уровня, когда должен идти следующий опрос дневника; перевзводится на `clock + `[`JOURNAL_POLL_PERIOD`] (`sub_569F30`: `this+84 = this+85 + dword_70D960`).
    pub(in crate::level::scene) poll_due: f32,
}
