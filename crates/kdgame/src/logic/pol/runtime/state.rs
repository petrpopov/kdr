//! Среда сценариев `PolRuntime`: загрузка, чтения состояния, журнал и новости.

use super::*;

impl PolRuntime {
    /// Parse every `Scripts/acts/*.act` and build the registry. ≙ the script load in the `Shell`
    /// constructor `sub_5C8420`.
    #[must_use]
    pub fn load(assets: &Assets) -> PolRuntime {
        let listing = assets.list_directory(ACTS_DIRECTORY);
        let mut sources = Vec::new();
        let mut files_found = 0;
        for logical in listing {
            if !logical.ends_with(ACT_EXTENSION) {
                continue;
            }
            files_found += 1;
            let path = assets.asset(&logical);
            match std::fs::read(&path) {
                Ok(bytes) => sources.push((file_name(&logical), bytes)),
                Err(error) => eprintln!("kdr pol: {logical} could not be read ({error})"),
            }
        }
        let mut runtime = PolRuntime::from_sources(sources);
        runtime.stats.files_found = files_found;
        runtime.load_data(assets);
        runtime
    }

    /// Read the three dictionaries the acts consult while they run. ≙ the lazy singletons
    /// `sub_5C6100` (`locale.txt`), `sub_5C31D0` (`locale2.txt`) and the `news` reader's table.
    ///
    /// Separate from [`PolRuntime::from_sources`] on purpose: a campaign can be built out of text
    /// with no game directory in sight, and every test that does so still gets a runtime whose
    /// journal verbs work — they simply resolve every key to the original's own miss diagnostic,
    /// `No such string: <key>` (`[ДИЗ]` `0x5c5a3d`).
    ///
    /// None of the three is fatal by absence, and that is the original's behaviour rather than a
    /// convenience: a missing `locale2.txt` blanks every localized name (`sub_5C31A0` returns the
    /// empty string), and a missing phrase prints its own miss.
    pub fn load_data(&mut self, assets: &Assets) {
        self.data.locale = match Locale::load(assets) {
            Ok(locale) => locale,
            Err(error) => {
                eprintln!("kdr pol: no Scripts/pol/locale.txt, journal entries will read as misses: {error}");
                Locale::default()
            }
        };
        self.data.locale2 = Locale2::load_or_empty(assets);
        self.data.news = match load_logic_table(assets, NEWS_TABLE) {
            Ok(table) => Some(table),
            Err(error) => {
                eprintln!(
                    "kdr pol: no Scripts/Logic/news.txt, add_news will find no profile: {error}"
                );
                None
            }
        };
    }

    /// The same over sources already in memory — what a test builds a campaign out of.
    ///
    /// `name` is the file name the registry sorts and reports by; `bytes` is the file verbatim,
    /// CP1251 and all ([`parse`] owns the decoding).
    #[must_use]
    pub fn from_sources(sources: Vec<(String, Vec<u8>)>) -> PolRuntime {
        let mut builder = RegistryBuilder::new();
        let mut files_parsed = 0;
        let mut declarations_skipped = 0;
        for (name, bytes) in sources {
            let script = parse(&bytes);
            declarations_skipped += script.skipped.len();
            files_parsed += 1;
            builder.add_file(name, script);
        }
        let registry = builder.build();
        let stats = LoadStats {
            files_found: files_parsed,
            files_parsed,
            declarations_skipped,
            triggers: registry.trigger_count(),
            counters: registry.counter_count(),
            conditions: registry.condition_count(),
            quests: registry.quest_count(),
            unresolved: registry.unresolved().len(),
            duplicates: registry.duplicates().len(),
        };
        PolRuntime {
            registry,
            queue: ActQueue::new(),
            stats,
            applied: 0,
            fired: Vec::new(),
            level: None,
            journal: QuestLog::new(),
            journal_stamp: 0,
            news: NewsPool::new(),
            data: ScriptData::default(),
            talks: 0,
            bring_pending: Vec::new(),
        }
    }

    /// The numbers of the load.
    #[must_use]
    pub fn stats(&self) -> &LoadStats {
        &self.stats
    }

    /// The registry, for a caller that wants to read a counter or a trigger's state.
    #[must_use]
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The scheduler, for a caller that wants to read the act log back.
    #[must_use]
    pub fn queue(&self) -> &ActQueue {
        &self.queue
    }

    /// The quest log — what the `journal` tab of `JournalScreen` will draw.
    #[must_use]
    pub fn journal(&self) -> &QuestLog {
        &self.journal
    }

    /// Показ темы и её записи ГАСИТ бит 0 «непрочитано» у обеих записей.
    ///
    /// ≙ `[ДИЗ]` гашение стоит в показывателях листа дневника: `0x591DA3` (`sub_591CE0`,
    /// показ записи) и `0x593250` (`sub_593180`, показ темы) — оба
    /// `and dword ptr [запись + флаг], 0FFFFFFFEh`. Ими жив индикатор `journal_update`
    /// (`sub_58D960` — «в дневнике есть запись с `flag & 1`»), а сами биты пишет `addrec`
    /// единицей (`recon-journal.md` §4.1 — `mov dword ptr [..], 1`).
    pub fn journal_mark_shown(&mut self, theme_id: i32, entry_id: i32) {
        let diary = self.journal.diary_mut();
        diary.mark_shown(theme_id);
        diary.mark_shown(entry_id);
    }

    /// ≙ reading `dword_710F24`: how many `Diary::Add`s have happened. The snapshot
    /// is the reader's business — in the original `sub_57CC60` writes the level form's own
    /// `dword_710F20`, and here the scene keeps its copy of this number.
    #[must_use]
    pub fn journal_stamp(&self) -> u64 {
        self.journal_stamp
    }

    /// ≙ `sub_57CBD0`: has any `addrec` actually added records since `stamp`? The pane reader
    /// asks this every 0.35 s; `eraserec` never makes the answer yes (see
    /// [`Self::journal_stamp`]).
    #[must_use]
    pub fn journal_changed_since(&self, stamp: u64) -> bool {
        self.journal_stamp != stamp
    }

    /// The news the campaign has handed out — what the `NewsSheet` tab will draw.
    #[must_use]
    pub fn news(&self) -> &NewsPool {
        &self.news
    }

    /// Показанная новость становится прочитанной — шов листа новостей
    /// журнала (маркер стоит в показывателе, как гашение бита дневника выше).
    pub fn news_mark_shown(&mut self, index: usize) {
        self.news.mark_shown(index);
    }

    /// ≙ `sub_52E960` — перечитать пул новостей из `news.txt` по фильтру
    /// (episode, phase). Разведдок: `docs/audit/2026-09-19-journal-full-recon.md` §2 —
    /// это ПЕРВЫЙ из трёх путей наполнения пула в оригинале (наблюдатель спавнера,
    /// события 1 «вход на уровень» и 2 «смена фазы»); порт до сих пор знал только
    /// `add_news` (второй путь), поэтому J на старте показывал пустой лист.
    ///
    /// Эпизод и фазу читает ВЫЗЫВАЮЩИЙ (в оригинале — из слотов 2 и 4 спавнера
    /// `dword_70FD74`, в порту — [`crate::logic::campaign::Campaign`]; см.
    /// [`refresh_news_if_loaded`]). Отсутствие `news.txt` — не ошибка: это тот же
    /// «logged miss», что и у [`Self::debug_add_news`].
    pub fn news_refresh(&mut self, episode: i32, phase: i32) {
        let Some(table) = self.data.news.clone() else {
            return;
        };
        if let Err(error) = self
            .news
            .refresh(&table, &self.data.locale2, episode, phase)
        {
            eprintln!("kdr pol: news refresh refused: {error}");
            return;
        }
        eprintln!(
            "kdr pol: news pool refreshed for episode {episode} phase {phase} — {} item(s)",
            self.news.len()
        );
    }

    /// (мост TD-F03): спавн тела группы на текущем уровне — добавить
    /// наблюдаемого в каждый eliminate. Вызывает сцена при входе и спавнах.
    pub fn eliminate_spawn(&mut self, sys_name: &str, group: &str) {
        self.registry.eliminate_spawn(sys_name, group);
    }

    /// (мост TD-F03): деструкция сущности (не on_dead — другой словарь!).
    pub fn eliminate_destroy(&mut self, sys_name: &str) {
        self.registry.eliminate_destroy(sys_name);
    }

    /// Test seam: завести новость в пул тем же путём, что акт `add_news`
    /// (таблица + локаль — те же поля данных кампании).
    #[doc(hidden)]
    pub fn debug_add_news(&mut self, sys_name: &str) -> bool {
        let Some(table) = self.data.news.clone() else {
            return false;
        };
        self.news.add(&table, &self.data.locale2, sys_name).is_ok()
    }

    /// Тестовый шов: подложить таблицу `news.txt` тем же полем
    /// [`ScriptData::news`], каким [`PolRuntime::load_data`] кладёт настоящую, — чтобы
    /// parity-тест сейва мог наполнить пул новостей `debug_add_news` без игрового каталога.
    #[doc(hidden)]
    pub fn debug_set_news_table(&mut self, table: Table) {
        self.data.news = Some(table);
    }

    /// Тестовый шов: размер пула новостей — проверить, что отложенный
    /// [`refresh_news_if_loaded`] действительно исполнился хвостом [`with`].
    #[doc(hidden)]
    #[must_use]
    pub fn debug_news_len(&self) -> usize {
        self.news.len()
    }

    // Пользовательский дневник — команды 5/6 контроллера `sub_58ED90`.

    /// ≙ `sub_58ED90` команда 5 (принять заголовок): запись с `parent = 0` и **flag = 0**
    /// (`[ДИЗ]` `v31 = 0` / `v36 = 0` в декомпиляте — стековая запись пользователя несёт
    /// ноль, тогда как `addrec` пишет единицу, [`SCRIPT_FLAG`]). Ноль в бите 0 значит:
    /// пользовательская запись никогда не «непрочитана» и `journal_update` на неё не
    /// отвечает — так у оригинала, отдельного хранилища под пользователя нет, та же
    /// общая список дневника.
    ///
    /// Возвращает id новой темы (`Diary::Add` → `++last_id`), чтобы сцена выбрала её
    /// ([`Diary::add`]'s own doc). Ид всегда ≥ 1, `0` тем и так не бывает.
    pub fn journal_add_user_theme(&mut self, text: &str) -> i32 {
        self.journal
            .diary_mut()
            .add(crate::logic::pol::journal::THEME_PARENT, text, 0)
    }

    /// ≙ `sub_58ED90` команда 6 (принять текст): запись с `parent = id выбранной темы`
    /// и flag = 0 (см. [`Self::journal_add_user_theme`]). Возвращает id новой записи.
    pub fn journal_add_user_entry(&mut self, theme_id: i32, text: &str) -> i32 {
        self.journal.diary_mut().add(theme_id, text, 0)
    }

    /// ≙ «удалить» команд 1/3: слот 1 менеджера, `sub_529770` — убрать запись и всё, что
    /// под ней (тема уносит свои записи). Вопрос `jf_can_erase_theme`/`jf_can_erase_entry`
    /// задаёт ВЫЗЫВАЮЩИЙ (`sub_550A90` стоит в `sub_58ED90` ПЕРЕД слотом удаления) — здесь
    /// только само удаление, отдельных защит у сценарных записей нет: оригинал спросит
    /// и удалит любую выбранную.
    pub fn journal_remove(&mut self, id: i32) {
        self.journal.diary_mut().remove(id);
    }

    /// The three dictionaries the acts read.
    #[must_use]
    pub fn data(&self) -> &ScriptData {
        &self.data
    }

    /// Every trigger that has fired since load, oldest first.
    #[must_use]
    pub fn fired(&self) -> &[String] {
        &self.fired
    }

    /// One counter by name, or `None` when the campaign declares no such counter.
    #[must_use]
    pub fn counter(&self, name: &str) -> Option<i32> {
        self.registry
            .counter_by_name(name)
            .map(|id| self.registry.counter_value(id))
    }

    /// The level currently announced to `context(...)`.
    #[must_use]
    pub fn level(&self) -> Option<&str> {
        self.level.as_deref()
    }

    /// One line of the boot log — parsed files and what came out of them.
    pub fn log_load(&self) {
        let stats = &self.stats;
        eprintln!(
            "kdr pol: {} of {} script(s) parsed -- {} trigger(s), {} counter(s), {} quest(s), \
             {} condition node(s); {} unresolved name(s), {} duplicate name(s), \
             {} dropped declaration(s)",
            stats.files_parsed,
            stats.files_found,
            stats.triggers,
            stats.counters,
            stats.quests,
            stats.conditions,
            stats.unresolved,
            stats.duplicates,
            stats.declarations_skipped,
        );
    }
}

/// [`ActResolver`] over the registry's name table — how `REF_ACT` finds `first_scene_act`.
pub(super) struct RegistryActs<'a>(pub(super) &'a Registry);

impl ActResolver for RegistryActs<'_> {
    fn resolve(&self, name: &str) -> Option<&ActExpr> {
        self.0.act_by_name(name).map(|id| &self.0.act(id).body)
    }
}

/// The bare file name of a logical path, which is what the registry sorts and reports by.
pub(super) fn file_name(logical: &str) -> String {
    logical
        .rsplit('/')
        .next()
        .unwrap_or(logical)
        .to_ascii_lowercase()
}
