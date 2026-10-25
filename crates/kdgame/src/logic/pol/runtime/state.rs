//! Среда сценариев `PolRuntime`: загрузка, чтения состояния, журнал и новости.

use super::*;

/// Имя добавочного файла правок КДР. Сортируется ПОСЛЕ всех файлов кампании (`z_update_01.act` —
/// последний в поставке): узлы его триггеров встают в хвост реестра, поиндексные куски старых
/// сейвов ложатся на прежние номера. Порядок и индексы актов менять нельзя (сейвы).
pub const APPENDED_FILE: &str = "zzz_kdr_patches.act";

impl PolRuntime {
    /// Разобрать все `Scripts/acts/*.act` и собрать реестр (≙ загрузка в конструкторе `Shell`, `sub_5C8420`).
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
                Ok(bytes) => {
                    let name = file_name(&logical);
                    sources.push((name, bytes));
                }
                Err(error) => eprintln!("kdrport pol: {logical} could not be read ({error})"),
            }
        }
        // Исправления данных КДР лежат во внешних файлах слоя `kdrport_update/kdr/Scripts/acts/` (полная
        // замена `__sys.act` и добавочный `zzz_kdr_patches.act`, `docs/data-priority.md`). Добавочный
        // файл сортируется последним: его узлы — хвост реестра. Форма реестра БЕЗ него запоминается,
        // чтобы сейв, записанный до правки, ложился на прежние номера ([`PolRuntime::apply_save`]).
        crate::core::boot_clock::mark("  pol: files read");
        let has_appended = sources.iter().any(|(name, _)| name == APPENDED_FILE);
        let base_shape = (!sources.is_empty()).then(|| {
            let base = PolRuntime::from_sources(
                sources
                    .iter()
                    .filter(|(name, _)| name != APPENDED_FILE)
                    .cloned()
                    .collect(),
            );
            (
                base.registry.condition_count(),
                base.registry.quest_count(),
                base.registry.task_node_count(),
            )
        });
        crate::core::boot_clock::mark("  pol: base built");
        let mut runtime = PolRuntime::from_sources(sources);
        crate::core::boot_clock::mark("  pol: full built");
        runtime.base_shape = base_shape;
        // Счёт файлов — про поставку: добавочный файл правок в нём не участвует.
        if has_appended {
            runtime.stats.files_parsed -= 1;
            files_found -= 1;
        }
        runtime.stats.files_found = files_found;
        runtime.load_data(assets);
        runtime
    }

    /// Прочитать три словаря, которыми пользуются акты: `sub_5C6100` (`locale.txt`), `sub_5C31D0`
    /// (`locale2.txt`) и таблица читателя `news`. Отдельно от [`PolRuntime::from_sources`]:
    /// кампанию можно собрать из текста без каталога игры, и глаголы журнала в тестах работают —
    /// ключи дают родную диагностику промаха `No such string: <key>` (`{ДИЗ}` `0x5c5a3d`).
    /// Отсутствие файла не фатально, как у оригинала: без `locale2.txt` локализованные имена пусты
    /// (`sub_5C31A0`).
    pub fn load_data(&mut self, assets: &Assets) {
        self.data.locale = match Locale::load(assets) {
            Ok(locale) => locale,
            Err(error) => {
                eprintln!("kdrport pol: no Scripts/pol/locale.txt, journal entries will read as misses: {error}");
                Locale::default()
            }
        };
        self.data.locale2 = Locale2::load_or_empty(assets);
        self.data.news = match load_logic_table(assets, NEWS_TABLE) {
            Ok(table) => Some(table),
            Err(error) => {
                eprintln!(
                    "kdrport pol: no Scripts/Logic/news.txt, add_news will find no profile: {error}"
                );
                None
            }
        };
    }

    /// То же по источникам в памяти (`name` — имя файла для сортировки и отчёта, `bytes` — файл как
    /// есть, CP1251).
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
            base_shape: None,
        }
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn stats(&self) -> &LoadStats {
        &self.stats
    }

    #[must_use]
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    #[must_use]
    pub fn queue(&self) -> &ActQueue {
        &self.queue
    }

    #[must_use]
    pub fn journal(&self) -> &QuestLog {
        &self.journal
    }

    /// Показ темы и её записи ГАСИТ бит 0 «непрочитано» у обеих записей. `{ДИЗ}` гасят показыватели
    /// листа дневника: `0x591DA3` (`sub_591CE0`, запись) и `0x593250` (`sub_593180`, тема) — `and
    /// dword ptr [запись + флаг], 0FFFFFFFEh`. Бит читает `journal_update` (`sub_58D960`), пишет
    /// `addrec` единицей.
    pub fn journal_mark_shown(&mut self, theme_id: i32, entry_id: i32) {
        let diary = self.journal.diary_mut();
        diary.mark_shown(theme_id);
        diary.mark_shown(entry_id);
    }

    /// ≙ чтение `dword_710F24`: сколько было `Diary::Add`.
    /// Снимок — дело читателя (в оригинале `sub_57CC60` пишет `dword_710F20` формы уровня).
    #[must_use]
    pub fn journal_stamp(&self) -> u64 {
        self.journal_stamp
    }

    /// ≙ `sub_57CBD0`: добавлял ли `addrec` записи с момента `stamp`.
    /// Панель спрашивает каждые 0.35 с; `eraserec` ответ не меняет.
    #[must_use]
    pub fn journal_changed_since(&self, stamp: u64) -> bool {
        self.journal_stamp != stamp
    }

    #[must_use]
    pub fn news(&self) -> &NewsPool {
        &self.news
    }

    /// Показанная новость становится прочитанной (шов листа новостей журнала).
    pub fn news_mark_shown(&mut self, index: usize) {
        self.news.mark_shown(index);
    }

    /// ≙ `sub_52E960`: перечитать пул новостей из `news.txt` по фильтру (episode, phase) — ПЕРВЫЙ
    /// из трёх путей наполнения (наблюдатель спавнера, события 1 «вход на уровень» и 2 «смена
    /// фазы»; второй путь — `add_news`). Эпизод и фазу читает ВЫЗЫВАЮЩИЙ (оригинал — слоты 2 и 4
    /// спавнера `dword_70FD74`, порт — [`crate::logic::campaign::Campaign`]). Нет `news.txt` — не
    /// ошибка, а тот же «logged miss», что у `Self::debug_add_news`.
    pub fn news_refresh(&mut self, episode: i32, phase: i32) {
        let Some(table) = self.data.news.clone() else {
            return;
        };
        if let Err(error) = self
            .news
            .refresh(&table, &self.data.locale2, episode, phase)
        {
            eprintln!("kdrport pol: news refresh refused: {error}");
            return;
        }
        eprintln!(
            "kdrport pol: news pool refreshed for episode {episode} phase {phase} — {} item(s)",
            self.news.len()
        );
    }

    /// Спавн тела группы на ТЕКУЩЕМ уровне ([`Self::enter_level`]): добавить наблюдаемого в
    /// eliminate этой группы и этого уровня (зовёт сцена при входе и спавнах). До первого входа
    /// уровня нет — наблюдаемых не добавляет никому.
    pub fn eliminate_spawn(&mut self, sys_name: &str, entity: usize, group: &str) {
        let Some(level) = self.level.clone() else {
            return;
        };
        self.registry
            .eliminate_spawn(sys_name, entity, group, &level);
    }

    /// Тело стороны игрока на ТЕКУЩЕМ уровне снимает непривязанную запись своего имени в
    /// `eliminate` этого уровня — сейв, записанный до события 9 ([`Registry::eliminate_drop_joined`]).
    pub fn eliminate_drop_joined(&mut self, sys_name: &str) {
        let Some(level) = self.level.clone() else {
            return;
        };
        self.registry.eliminate_drop_joined(sys_name, &level);
    }

    /// Деструкция сущности (не `on_dead` — другой словарь).
    pub fn eliminate_destroy(&mut self, sys_name: &str, entity: usize) {
        self.registry.eliminate_destroy(sys_name, entity);
    }

    /// Тестовый шов: подложить таблицу `news.txt` в [`ScriptData::news`] без игрового каталога.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_news_table(&mut self, table: Table) {
        self.data.news = Some(table);
    }

    /// Тестовый шов: размер пула новостей.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_news_len(&self) -> usize {
        self.news.len()
    }

    // Пользовательский дневник — команды 5/6 контроллера `sub_58ED90`.

    /// ≙ `sub_58ED90` команда 5 (принять заголовок): запись с `parent = 0` и **flag = 0** (`{ДИЗ}`
    /// `v31 = 0` / `v36 = 0` в декомпиляте;
    /// `addrec` пишет единицу, `SCRIPT_FLAG`). Ноль в бите 0 — пользовательская запись никогда не
    /// «непрочитана»; общий список с дневником.
    /// Возвращает id новой темы (`Diary::Add` → `++last_id`), всегда ≥ 1.
    pub fn journal_add_user_theme(&mut self, text: &str) -> i32 {
        self.journal
            .diary_mut()
            .add(crate::logic::pol::journal::THEME_PARENT, text, 0)
    }

    /// ≙ `sub_58ED90` команда 6 (принять текст): запись с `parent = id темы` и flag = 0. Возвращает
    /// id записи.
    pub fn journal_add_user_entry(&mut self, theme_id: i32, text: &str) -> i32 {
        self.journal.diary_mut().add(theme_id, text, 0)
    }

    /// ≙ «удалить» команд 1/3: слот 1 менеджера, `sub_529770` — убрать запись и всё под ней.
    /// Вопрос `jf_can_erase_theme`/`jf_can_erase_entry`
    /// задаёт ВЫЗЫВАЮЩИЙ (`sub_550A90` стоит в `sub_58ED90` ПЕРЕД слотом удаления); особых защит у
    /// сценарных записей нет.
    pub fn journal_remove(&mut self, id: i32) {
        self.journal.diary_mut().remove(id);
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn fired(&self) -> &[String] {
        &self.fired
    }

    #[must_use]
    pub fn counter(&self, name: &str) -> Option<i32> {
        self.registry
            .counter_by_name(name)
            .map(|id| self.registry.counter_value(id))
    }

    /// Шов проверок: записать счётчик тем же писателем, что акты (`counter_set` ≙ слот 11
    /// `0x62BEF0`, с уведомлением триггеров). `false` — такого счётчика нет.
    pub fn debug_set_counter(&mut self, name: &str, value: i32) -> bool {
        let Some(id) = self.registry.counter_by_name(name) else {
            return false;
        };
        self.registry.counter_set(id, value);
        true
    }

    /// Шов прогонщика: поставить в очередь именованный акт кампании (`имя = …;`), как его ставит
    /// сработавший триггер (без обёртки репортёра). `false` — акта с таким именем нет.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_run_act(&mut self, name: &str) -> bool {
        let Some(id) = self.registry.act_by_name(name) else {
            return false;
        };
        let body = self.registry.act(id).body.clone();
        let resolver = RegistryActs(&self.registry);
        self.queue.push_expr(&body, &resolver);
        eprintln!("kdrport pol: debug: act {name} queued");
        true
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn level(&self) -> Option<&str> {
        self.level.as_deref()
    }

    pub fn log_load(&self) {
        let stats = &self.stats;
        eprintln!(
            "kdrport pol: {} of {} script(s) parsed -- {} trigger(s), {} counter(s), {} quest(s), \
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
        // Само имя: одна цифра в сводке не говорит, что потеряно (журнал владельца 1.8).
        for missing in self.registry.unresolved() {
            eprintln!(
                "kdrport pol:   unresolved {:?} \"{}\" in {} ({})",
                missing.kind, missing.name, missing.owner, missing.file
            );
        }
    }
}

/// [`ActResolver`] поверх таблицы имён реестра — так `REF_ACT` находит `first_scene_act`.
pub(super) struct RegistryActs<'a>(pub(super) &'a Registry);

impl ActResolver for RegistryActs<'_> {
    fn resolve(&self, name: &str) -> Option<&ActExpr> {
        self.0.act_by_name(name).map(|id| &self.0.act(id).body)
    }
}

pub(super) fn file_name(logical: &str) -> String {
    logical
        .rsplit('/')
        .next()
        .unwrap_or(logical)
        .to_ascii_lowercase()
}
