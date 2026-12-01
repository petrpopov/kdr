//! Среда сценариев `PolRuntime`: загрузка, чтения состояния, журнал и новости.

use super::*;
use crate::logic::pol::Script;
use rayon::prelude::*;

/// Имя добавочного файла правок КДР. Сортируется ПОСЛЕ всех файлов кампании (`z_update_01.act` —
/// последний в поставке): узлы его триггеров встают в хвост реестра, поиндексные куски старых
/// сейвов ложатся на прежние номера. Порядок и индексы актов менять нельзя (сейвы).
pub const APPENDED_FILE: &str = "zzz_kdr_patches.act";

/// Имя добавочного файла правок «Власти Закона». Тот же контракт хвоста, что у
/// [`APPENDED_FILE`]: `zzz_vz_patches.act` сортируется после всех файлов ВЗ (`z_update_01.act`),
/// поэтому старые сейвы ВЗ ложатся на префикс, а новые узлы остаются свежими.
pub const VZ_APPENDED_FILE: &str = "zzz_vz_patches.act";

/// Известные добавочные файлы правок, по игре. Список закрыт и привязан к [`Assets::game`]:
/// чужой добавочный файл (например, `zzz_kdr_patches.act` в установке ВЗ) НЕ становится хвостом и
/// меняет форму реестра — старый сейв к нему не применяется.
fn is_appended_file(name: &str, game: crate::core::game_dir::GameKind) -> bool {
    use crate::core::game_dir::GameKind;
    match game {
        GameKind::KdrRemaster => name == APPENDED_FILE,
        GameKind::PowerOfLaw => name == VZ_APPENDED_FILE,
        GameKind::PreRemaster18 | GameKind::Unknown => false,
    }
}

impl PolRuntime {
    /// Разобрать все `Scripts/acts/*.act` и собрать реестр (≙ загрузка в конструкторе `Shell`, `sub_5C8420`).
    #[must_use]
    pub fn load(assets: &Assets) -> PolRuntime {
        let listing = assets.list_directory(ACTS_DIRECTORY);
        let mut paths = Vec::new();
        for logical in listing {
            if !logical.ends_with(ACT_EXTENSION) {
                continue;
            }
            let path = assets.asset(&logical);
            paths.push((logical, path));
        }
        let files_found = paths.len();
        // Файлы кампании читаются параллельно (первый запуск достаёт их из паков, холодный диск отдаёт быстрее при нескольких запросах сразу); порядок результата прежний — по списку каталога, сообщения об ошибках тоже по нему.
        let read: Vec<(String, std::io::Result<Vec<u8>>)> = paths
            .into_par_iter()
            .map(|(logical, path)| (logical, std::fs::read(&path)))
            .collect();
        let mut sources = Vec::new();
        for (logical, result) in read {
            match result {
                Ok(bytes) => sources.push((file_name(&logical), bytes)),
                Err(error) => eprintln!("kdrport pol: {logical} could not be read ({error})"),
            }
        }
        let mut files_found = files_found;
        // Исправления данных лежат во внешних файлах слоя `kdrport_update/<игра>/Scripts/acts/`
        // (КДР — полная замена `__sys.act` и добавочный `zzz_kdr_patches.act`; ВЗ — добавочный
        // `zzz_vz_patches.act`, `docs/data-priority.md`). Добавочный файл сортируется последним: его
        // узлы — хвост реестра. Форма реестра БЕЗ него запоминается, чтобы сейв, записанный до
        // правки, ложился на прежние номера ([`PolRuntime::apply_save`]).
        let game = assets.game();
        let appended = sources
            .iter()
            .filter(|(name, _)| is_appended_file(name, game))
            .count();
        // Разбор текста — в потоках, по файлу на задачу; каждый файл разбирается ОДИН раз и идёт и в «базовую» форму, и в полную.
        let scripts: Vec<(String, Script)> = sources
            .into_par_iter()
            .map(|(name, bytes)| {
                let script = parse(&bytes);
                (name, script)
            })
            .collect();
        let non_empty = !scripts.is_empty();
        let base_scripts: Vec<(String, Script)> = if non_empty {
            scripts
                .iter()
                .filter(|(name, _)| !is_appended_file(name, game))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        // Базовая форма, полная форма и словари независимы: считаются одновременно. Установка в `thread_local` — у вызывающего (главный поток).
        let (base_shape, mut runtime, data) = std::thread::scope(|scope| {
            let base = scope.spawn(move || {
                non_empty.then(|| {
                    let base = PolRuntime::from_scripts(base_scripts);
                    (
                        base.registry.condition_count(),
                        base.registry.quest_count(),
                        base.registry.task_node_count(),
                    )
                })
            });
            let data = scope.spawn(|| ScriptData::read(assets));
            let runtime = PolRuntime::from_scripts(scripts);
            (
                base.join().expect("сборка базовой формы не паникует"),
                runtime,
                data.join().expect("чтение словарей не паникует"),
            )
        });
        runtime.base_shape = base_shape;
        runtime.refresh_vz_tail = game == crate::core::game_dir::GameKind::PowerOfLaw && appended > 0;
        // Счёт файлов — про поставку: добавочные файлы правок в нём не участвуют.
        runtime.stats.files_parsed -= appended;
        files_found -= appended;
        runtime.stats.files_found = files_found;
        runtime.data = data;
        runtime
    }

    /// Прочитать три словаря, которыми пользуются акты: `sub_5C6100` (`locale.txt`), `sub_5C31D0`
    /// (`locale2.txt`) и таблица читателя `news`. Отдельно от [`PolRuntime::from_sources`]:
    /// кампанию можно собрать из текста без каталога игры, и глаголы журнала в тестах работают —
    /// ключи дают родную диагностику промаха `No such string: <key>` (`{ДИЗ}` `0x5c5a3d`).
    /// Отсутствие файла не фатально, как у оригинала: без `locale2.txt` локализованные имена пусты
    /// (`sub_5C31A0`).
    pub fn load_data(&mut self, assets: &Assets) {
        self.data = ScriptData::read(assets);
    }

    /// То же по источникам в памяти (`name` — имя файла для сортировки и отчёта, `bytes` — файл как
    /// есть, CP1251).
    #[must_use]
    pub fn from_sources(sources: Vec<(String, Vec<u8>)>) -> PolRuntime {
        let scripts = sources
            .into_par_iter()
            .map(|(name, bytes)| {
                let script = parse(&bytes);
                (name, script)
            })
            .collect();
        Self::from_scripts(scripts)
    }

    /// То же по уже разобранным файлам (порядок — как у источников).
    #[must_use]
    pub fn from_scripts(scripts: Vec<(String, Script)>) -> PolRuntime {
        let mut builder = RegistryBuilder::new();
        let mut files_parsed = 0;
        let mut declarations_skipped = 0;
        for (name, script) in scripts {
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
            talk_partner: None,
            base_shape: None,
            refresh_vz_tail: false,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::game_dir::GameKind;

    /// Добавочный файл чужой игры не становится хвостом: иначе префикс старого сейва поехал бы.
    #[test]
    fn appended_patch_files_are_scoped_to_their_game() {
        assert!(is_appended_file(APPENDED_FILE, GameKind::KdrRemaster));
        assert!(!is_appended_file(APPENDED_FILE, GameKind::PowerOfLaw));
        assert!(is_appended_file(VZ_APPENDED_FILE, GameKind::PowerOfLaw));
        assert!(!is_appended_file(VZ_APPENDED_FILE, GameKind::KdrRemaster));
        for game in [GameKind::PreRemaster18, GameKind::Unknown] {
            assert!(!is_appended_file(APPENDED_FILE, game));
            assert!(!is_appended_file(VZ_APPENDED_FILE, game));
        }
    }
}
