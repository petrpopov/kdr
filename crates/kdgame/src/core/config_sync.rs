//! Согласование реестра настроек с `system.cfg` на диске: файл правят и другие (окно `kdrport-options`,
//! рука), а игра раньше читала его ОДИН раз и при выходе переписывала целиком, затирая чужие правки.
//!
//! {ОТСТ решение владельца} Игра помнит СНИМОК файла (`baseline`: что в нём было при последнем чтении
//! или записи) и по нему отличает «кто что менял»:
//!
//! - **чтение** ([`FileSync::poll`]): в реестр вливаются ТОЛЬКО ключи, которые файл поменял
//!   относительно снимка; остальные (игрой же и изменённые) стоят. Когда смотреть на файл, говорит
//!   система: игра подписана на КАТАЛОГ `system.cfg` ([`FileSync::watch`]; каталог, а не файл, потому
//!   что окно и редакторы сохраняют через «записать рядом и переименовать»), и пока событий нет, диск
//!   не трогается вовсе. Подписка не создалась (сетевой диск, нет каталога) — запасной путь: раз в
//!   секунду время изменения и длина файла;
//! - **запись** ([`FileSync::write`]): свежий файл читается заново, ключи, которые поменял КТО-ТО ДРУГОЙ
//!   (файл против снимка), а игра не трогала (реестр против снимка), вливаются в реестр, и пишется
//!   реестр. Итог: файл = свежий файл + собственные правки игры; на спорном ключе побеждает игра.
//!
//! Файлов два ({ДИЗ ПОРТА} решение владельца 2026-10-13, `options::port_config`): `system.cfg` игры
//! (ключи игры) и файл `port.cfg` в профиле установки (`port.*`). У каждого свой снимок и своя
//! подписка; каждый видит и пишет только свои ключи. Пока отдельного файла нет — один `system.cfg` со всеми
//! ключами, как раньше.
//!
//! Влитые из файла значения доходят до потребителей так же, как правки внутриигрового окна:
//! читатели «по месту» смотрят реестр сами, а гамма, громкости и музыкальные темы — через
//! [`crate::shell::live_settings`] (раз в кадр).
use super::config::{self, SystemConfig};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use options::port_config::Scope;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Как часто смотреть на время изменения файла, когда подписки на каталог нет.
pub const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Признак «файл тот же»: время изменения и длина (на грубых часах правка в ту же долю секунды
/// меняет хотя бы длину).
type Stamp = (SystemTime, u64);

fn stamp_of(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn read_config(path: &Path, scope: Scope) -> Option<SystemConfig> {
    let bytes = std::fs::read(path).ok()?;
    Some(SystemConfig::parse(&String::from_utf8_lossy(&bytes)).restricted_to(scope))
}

/// Подписка на каталог файла: система поднимает флаг, кадр его снимает.
struct DirWatch {
    /// Держит подписку живой; события приходят в поток `notify`.
    _watcher: RecommendedWatcher,
    /// Было событие в каталоге после последней проверки.
    dirty: Arc<AtomicBool>,
}

impl std::fmt::Debug for DirWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DirWatch")
            .field("dirty", &self.dirty.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

/// Снимок файла и признак его состояния; сам реестр передаётся в вызовы.
#[derive(Debug)]
pub struct FileSync {
    /// Какие ключи этот файл видит и пишет.
    scope: Scope,
    baseline: SystemConfig,
    stamp: Option<Stamp>,
    checked: Option<Instant>,
    watch: Option<DirWatch>,
}

impl FileSync {
    /// `baseline` — то, что игра прочитала из файла; признак берётся с `path` сейчас.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn new(baseline: SystemConfig, path: &Path) -> Self {
        Self::new_in(Scope::All, baseline, path)
    }

    /// [`Self::new`] для файла, который несёт только ключи `scope`.
    #[must_use]
    pub fn new_in(scope: Scope, baseline: SystemConfig, path: &Path) -> Self {
        Self {
            scope,
            baseline: baseline.restricted_to(scope),
            stamp: stamp_of(path),
            checked: None,
            watch: None,
        }
    }

    /// Подписывается на каталог `path`: дальше [`Self::poll`] смотрит файл только после события
    /// системы. `false` — подписка не создалась, остаётся опрос раз в [`POLL_INTERVAL`].
    pub fn watch(&mut self, path: &Path) -> bool {
        let Some(dir) = path.parent() else {
            return false;
        };
        let Some(name) = path.file_name().map(std::ffi::OsStr::to_os_string) else {
            return false;
        };
        let dirty = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&dirty);
        let handler = move |event: notify::Result<notify::Event>| match event {
            // Только события про сам файл: в каталоге лежит и другое.
            Ok(event) => {
                if event
                    .paths
                    .iter()
                    .any(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(&name)))
                {
                    flag.store(true, Ordering::Release);
                }
            }
            // Очередь событий переполнилась или подписка сломалась: проверить файл на всякий случай.
            Err(_) => flag.store(true, Ordering::Release),
        };
        let Ok(mut watcher) = notify::recommended_watcher(handler) else {
            return false;
        };
        if watcher.watch(dir, RecursiveMode::NonRecursive).is_err() {
            return false;
        }
        self.watch = Some(DirWatch {
            _watcher: watcher,
            dirty,
        });
        true
    }

    /// После события в каталоге (с подпиской) или раз в [`POLL_INTERVAL`] (без неё): если файл
    /// изменился, вливает в `registry` ключи, которые он поменял относительно снимка. Возвращает
    /// ключи, значение которых в реестре действительно сменилось.
    pub fn poll(&mut self, registry: &mut SystemConfig, path: &Path, now: Instant) -> Vec<String> {
        if let Some(watch) = &self.watch {
            if !watch.dirty.swap(false, Ordering::AcqRel) {
                return Vec::new();
            }
        } else {
            if self
                .checked
                .is_some_and(|last| now.duration_since(last) < POLL_INTERVAL)
            {
                return Vec::new();
            }
            self.checked = Some(now);
        }
        let stamp = stamp_of(path);
        if stamp == self.stamp {
            return Vec::new();
        }
        self.stamp = stamp;
        // Файл не читается (стёрт, занят): снимок остаётся, при выходе файл будет записан заново.
        let Some(file) = read_config(path, self.scope) else {
            return Vec::new();
        };
        let external = file.differing_keys(&self.baseline);
        let before = registry.clone();
        registry.take_keys_from(&file, &external);
        self.baseline = file;
        registry.differing_keys(&before)
    }

    /// Пишет файл: свежее содержимое + собственные правки игры (см. модуль). Новые чужие правки
    /// попадают и в `registry`. Снимок и признак обновляются.
    ///
    /// # Errors
    /// Ошибка ввода-вывода.
    pub fn write(&mut self, registry: &mut SystemConfig, path: &Path) -> std::io::Result<()> {
        if let Some(fresh) = read_config(path, self.scope) {
            let foreign = fresh.differing_keys(&self.baseline);
            let own = registry
                .restricted_to(self.scope)
                .differing_keys(&self.baseline);
            let take: Vec<String> = foreign.into_iter().filter(|k| !own.contains(k)).collect();
            registry.take_keys_from(&fresh, &take);
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let bytes = registry.serialize_in(self.scope);
        std::fs::write(path, &bytes)?;
        self.baseline = SystemConfig::parse(&String::from_utf8_lossy(&bytes));
        self.stamp = stamp_of(path);
        Ok(())
    }
}

/// Процессное состояние: файлы и их снимки (один `system.cfg` или `system.cfg` игры + профильный `port.cfg`). Порядок замков везде один: сначала реестр, потом это.
static SYNC: Mutex<Vec<(FileSync, std::path::PathBuf)>> = Mutex::new(Vec::new());

/// Запоминает, что игра прочитала из файла (зовёт [`config::init_registry`]).
pub(crate) fn begin(baseline: &SystemConfig) {
    // Без записи на диск (тесты, стенд) файл не наблюдается: не трогаем даже `config_dir`.
    if !config::writes_enabled() {
        SYNC.lock().unwrap_or_else(|e| e.into_inner()).clear();
        return;
    }
    let files = match config::port_file_path() {
        Some(port) => vec![(Scope::Game, config::file_path()), (Scope::Port, port)],
        None => vec![(Scope::All, config::file_path())],
    };
    let mut syncs = Vec::new();
    for (scope, path) in files {
        let mut sync = FileSync::new_in(scope, baseline.clone(), &path);
        // Каталога ещё нет (первый запуск): создаём, чтобы было на что подписаться; файл появится при записи.
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if !sync.watch(&path) {
            eprintln!(
                "kdrport config: no change notifications for {}, checking it once a second",
                path.display()
            );
        }
        syncs.push((sync, path));
    }
    *SYNC.lock().unwrap_or_else(|e| e.into_inner()) = syncs;
}

/// Кадровая проверка файла: ключи, сменившиеся в реестре из-за внешней правки. Запись на диск
/// выключена (тесты, стенд) — пусто.
pub fn poll_registry() -> Vec<String> {
    if !config::writes_enabled() {
        return Vec::new();
    }
    let mut registry = config::registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut guard = SYNC.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    let mut changed = Vec::new();
    for (sync, path) in guard.iter_mut() {
        changed.extend(sync.poll(&mut registry, path, now));
    }
    changed
}

/// Запись реестра в `system.cfg` со слиянием чужих правок; `registry` уже взят вызывающим. Запись на
/// диск выключена — как прежний [`SystemConfig::save`] (память).
///
/// # Errors
/// Ошибка ввода-вывода.
pub fn save_registry(registry: &mut SystemConfig) -> std::io::Result<()> {
    if !config::writes_enabled() {
        return registry.save();
    }
    let mut guard = SYNC.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_empty() {
        return registry.save();
    }
    for (sync, path) in guard.iter_mut() {
        sync.write(registry, path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(label: &str) -> std::path::PathBuf {
        let dir = config::testing::unique_scratch_dir(label);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
        // Грубые часы файловой системы: разводим время изменения явно.
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() + Duration::from_secs(5))
            .unwrap();
    }

    #[test]
    fn poll_takes_only_keys_the_file_changed() {
        let d = dir("poll");
        let path = d.join("system.cfg");
        std::fs::write(&path, "game.type \"1\"\r\ngame.anispeed \"1.500000\"\r\n").unwrap();
        let mut registry = SystemConfig::parse(&std::fs::read_to_string(&path).unwrap());
        let mut sync = FileSync::new(registry.clone(), &path);
        // Игра меняет свой ключ, внешний файл — другой.
        registry.set_float("game.anispeed", 2.0);
        put(&path, "game.type \"3\"\r\ngame.anispeed \"1.500000\"\r\n");
        let changed = sync.poll(&mut registry, &path, Instant::now());
        assert_eq!(changed, vec!["game.type".to_owned()]);
        assert_eq!(registry.int("game.type"), 3);
        assert_eq!(
            registry.float("game.anispeed"),
            2.0,
            "собственную правку игры файл не стирает"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Ждёт, пока событие системы дойдёт до флага (оно асинхронно), и возвращает итог проверки.
    fn poll_until(sync: &mut FileSync, registry: &mut SystemConfig, path: &Path) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let changed = sync.poll(registry, path, Instant::now());
            if !changed.is_empty() || Instant::now() > deadline {
                return changed;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// С подпиской на каталог: правка окна (запись рядом + переименование) доходит без опроса, а
    /// собственная запись игры и соседние файлы каталога реестр не трогают.
    #[test]
    fn watch_picks_up_an_external_replace_without_polling() {
        let d = dir("watch");
        let path = d.join("system.cfg");
        std::fs::write(&path, "game.type \"1\"\r\n").unwrap();
        let mut registry = SystemConfig::parse("game.type \"1\"\r\n");
        let mut sync = FileSync::new(registry.clone(), &path);
        assert!(sync.watch(&path), "подписка на каталог создаётся");
        // Даём системе запустить подписку (FSEvents стартует не мгновенно).
        std::thread::sleep(Duration::from_millis(300));
        assert!(sync.poll(&mut registry, &path, Instant::now()).is_empty());

        std::fs::write(d.join("other.txt"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            sync.poll(&mut registry, &path, Instant::now()).is_empty(),
            "чужой файл каталога — не правка настроек"
        );

        let tmp = d.join("system.cfg.tmp");
        std::fs::write(&tmp, "game.type \"4\"\r\n").unwrap();
        std::fs::rename(&tmp, &path).unwrap();
        assert_eq!(
            poll_until(&mut sync, &mut registry, &path),
            vec!["game.type".to_owned()]
        );
        assert_eq!(registry.int("game.type"), 4);

        registry.set_int("game.type", 5);
        sync.write(&mut registry, &path).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            sync.poll(&mut registry, &path, Instant::now()).is_empty(),
            "своя запись игры не возвращается как внешняя правка"
        );
        assert_eq!(registry.int("game.type"), 5);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn poll_is_quiet_without_a_change_and_throttled() {
        let d = dir("quiet");
        let path = d.join("system.cfg");
        std::fs::write(&path, "game.type \"1\"\r\n").unwrap();
        let mut registry = SystemConfig::parse("game.type \"1\"\r\n");
        let mut sync = FileSync::new(registry.clone(), &path);
        let t0 = Instant::now();
        assert!(sync.poll(&mut registry, &path, t0).is_empty());
        put(&path, "game.type \"2\"\r\n");
        assert!(
            sync.poll(&mut registry, &path, t0 + Duration::from_millis(300))
                .is_empty(),
            "чаще раза в секунду файл не смотрится"
        );
        assert_eq!(
            sync.poll(&mut registry, &path, t0 + Duration::from_secs(2)),
            vec!["game.type".to_owned()]
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_float_spelling_of_the_file_is_not_a_change() {
        let d = dir("float");
        let path = d.join("system.cfg");
        std::fs::write(&path, "game.anispeed \"1.500000\"\r\n").unwrap();
        let mut registry = SystemConfig::parse("game.anispeed \"1.500000\"\r\n");
        let mut sync = FileSync::new(registry.clone(), &path);
        // Реестр пишет число иначе, чем файл (`1.5` против `1.500000`), но это то же значение.
        registry.set_float("game.anispeed", 1.5);
        put(&path, "game.anispeed \"1.500000\"\r\ngame.type \"3\"\r\n");
        let changed = sync.poll(&mut registry, &path, Instant::now());
        assert_eq!(changed, vec!["game.type".to_owned()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Выход игры: внешнее окно правило файл, пока игра шла, — правка остаётся, а собственные правки игры ложатся поверх.
    #[test]
    fn exit_write_keeps_external_edits_and_adds_the_games_own() {
        let d = dir("exit");
        let path = d.join("system.cfg");
        SystemConfig::default().save_to_for_test(&path);
        let mut registry = SystemConfig::parse(&std::fs::read_to_string(&path).unwrap());
        let mut sync = FileSync::new(registry.clone(), &path);
        // Игра: маска роликов. Окно: YOLO и громкость музыки, плюс чужой ключ.
        registry.set_int("game.movies", 7);
        put(
            &path,
            &(std::fs::read_to_string(&path).unwrap()
                + "future.key \"x\"\r\n"
                + "port.yolo.enabled \"1\"\r\n"
                + "game.sound.musicvol \"20\"\r\n"),
        );
        sync.write(&mut registry, &path).unwrap();
        let on_disk = SystemConfig::parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(on_disk.int("game.movies"), 7, "правка игры записана");
        assert_eq!(
            on_disk.int("port.yolo.enabled"),
            1,
            "правка окна не затёрта"
        );
        assert_eq!(on_disk.int("game.sound.musicvol"), 20);
        assert_eq!(on_disk.get_str("future.key"), Some("x"));
        assert_eq!(
            registry.int("game.sound.musicvol"),
            20,
            "реестр узнал о ней"
        );
        // Повторная запись без правок ничего не меняет.
        let text = std::fs::read_to_string(&path).unwrap();
        sync.write(&mut registry, &path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Спор за один ключ: игра правила его сама, значит побеждает она.
    #[test]
    fn on_a_contested_key_the_game_wins_at_exit() {
        let d = dir("contest");
        let path = d.join("system.cfg");
        std::fs::write(&path, "game.type \"1\"\r\n").unwrap();
        let mut registry = SystemConfig::parse("game.type \"1\"\r\n");
        let mut sync = FileSync::new(registry.clone(), &path);
        registry.set_int("game.type", 2);
        put(&path, "game.type \"3\"\r\n");
        sync.write(&mut registry, &path).unwrap();
        let on_disk = SystemConfig::parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(on_disk.int("game.type"), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Собственная запись игры не выглядит потом как внешняя правка.
    #[test]
    fn the_games_own_write_is_not_seen_as_external() {
        let d = dir("own");
        let path = d.join("system.cfg");
        std::fs::write(&path, "game.type \"1\"\r\n").unwrap();
        let mut registry = SystemConfig::parse("game.type \"1\"\r\n");
        let mut sync = FileSync::new(registry.clone(), &path);
        registry.set_int("game.type", 2);
        sync.write(&mut registry, &path).unwrap();
        assert!(sync.poll(&mut registry, &path, Instant::now()).is_empty());
        assert_eq!(registry.int("game.type"), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Два файла: `system.cfg` игры видит и пишет только ключи игры, профильный `port.cfg` — только `port.*`; правка одного не трогает другой.
    #[test]
    fn the_game_file_and_the_shared_port_file_each_keep_their_own_keys() {
        let d = dir("split");
        let (game, port) = (d.join("system.cfg"), d.join("port.cfg"));
        // В файле игры остались прежние `port.*`: их больше не читают.
        std::fs::write(&game, "game.type \"1\"\r\nport.ui.scale \"3\"\r\n").unwrap();
        std::fs::write(&port, "port.ui.scale \"2\"\r\n").unwrap();
        let mut registry = SystemConfig::parse(&std::fs::read_to_string(&game).unwrap());
        registry.overlay_port(&SystemConfig::parse(
            &std::fs::read_to_string(&port).unwrap(),
        ));
        assert_eq!(registry.int("port.ui.scale"), 2, "отдельный файл главнее");
        let mut game_sync = FileSync::new_in(Scope::Game, registry.clone(), &game);
        let mut port_sync = FileSync::new_in(Scope::Port, registry.clone(), &port);

        // Окно правит отдельный файл: доходит через его снимок, файл игры молчит.
        put(&port, "port.ui.scale \"4\"\r\n");
        let t = Instant::now() + Duration::from_secs(10);
        assert!(game_sync.poll(&mut registry, &game, t).is_empty());
        assert_eq!(
            port_sync.poll(&mut registry, &port, t),
            vec!["port.ui.scale".to_owned()]
        );
        assert_eq!(registry.int("port.ui.scale"), 4);

        // Выход игры: каждый файл — своими ключами.
        registry.set_int("game.type", 3);
        registry.set_int("port.yolo.enabled", 1);
        game_sync.write(&mut registry, &game).unwrap();
        port_sync.write(&mut registry, &port).unwrap();
        let game_text = std::fs::read_to_string(&game).unwrap();
        let port_text = std::fs::read_to_string(&port).unwrap();
        assert!(game_text.contains("game.type \"3\""));
        assert!(!game_text.contains("port."), "{game_text}");
        assert!(port_text.contains("port.yolo.enabled \"1\""));
        assert!(port_text.contains("port.ui.scale \"4\""));
        assert!(!port_text.contains("game."), "{port_text}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
