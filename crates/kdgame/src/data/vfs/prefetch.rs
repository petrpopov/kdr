//! Упреждающее чтение: файлы, которые загрузка почти наверняка попросит, читаются заранее в фоне,
//! несколькими потоками сразу. Холодный внешний диск (USB, exFAT) отвечает на каждый запрос с
//! задержкой, а загрузка просит файлы по одному; запросы пачкой в 8 потоков складывают эти задержки
//! в одну. Файлы пака при этом извлекаются в кэш (параллельно, как и при первом использовании), а
//! файлы, уже лежащие на диске, читаются в кеш ОС. В памяти не остаётся ничего: чтение идёт через
//! один буфер на поток, результат — только тёплый кеш ОС и готовые файлы `.kdrport_cache`.
//!
//! Поведение игры не меняется: прогрев ничего не сообщает и ничего не кладёт в `Assets`; что не
//! успел, главный поток прочитает сам, как и раньше.
use super::{materialize_in, normalize_logical, Assets, Materializations, Source};
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Потоков ввода-вывода: глубина очереди запросов к диску (на SSD хватило бы и меньше, на USB — не мало).
const IO_THREADS: usize = 8;

/// Каталоги, из которых загрузка уровня и экраны читают таблицы и шрифты; берутся целиком (это мелкие текстовые файлы и шрифты).
const STARTUP_DIRS: [&str; 7] = [
    "scripts/logic/",
    "scripts/pol/",
    "scripts/interface/",
    "scripts/species/",
    "scripts/themesmanager/",
    "scripts/effects/",
    "fonts/",
];

/// Каталог экранов: тексты разбираются на ссылки на картинки (поле `pictures/...`), и эти картинки читаются следом.
const INTERFACE_DIR: &str = "scripts/interface/";

/// Расширения картинок, которые ищем в текстах экранов.
const PICTURE_EXTENSIONS: [&str; 5] = [".tga", ".dds", ".jpg", ".png", ".bmp"];

/// Набор файлов к упреждающему чтению; `Send`, живёт в фоновом потоке отдельно от `Assets`.
pub struct Prefetch {
    system: mll_fs::System,
    cache_dir: PathBuf,
    materializations: Arc<Materializations>,
    entries: Vec<(String, Source)>,
    /// Картинки, на которые ссылаются экраны: только ключи `pictures/`, чтобы поток не держал весь индекс.
    pictures: HashMap<String, Source>,
}

impl Assets {
    /// Старт процесса: общие таблицы, шрифты, экраны и их картинки, плюс файлы стартового уровня (`-level`), если он известен. Возвращается сразу, чтение идёт в фоновом потоке.
    pub fn prefetch_startup(&self, level: Option<&str>) {
        if std::env::var_os("KDR_NO_PREFETCH").is_some() {
            return;
        }
        let level = level.map(normalize_logical);
        let mut plan = self.prefetch_plan(|key| {
            STARTUP_DIRS.iter().any(|dir| key.starts_with(dir))
                || key
                    .strip_prefix("scripts/")
                    .is_some_and(|rest| !rest.contains('/'))
                || key == "scripts/spawn/ai.txt"
                || level
                    .as_deref()
                    .is_some_and(|level| is_level_file(key, level))
        });
        plan.with_interface_pictures(self);
        plan.spawn();
    }

    /// Начало загрузки уровня: файлы, названные по уровню (карта, сетка, `scripts/spawn/<уровень>.txt`, …). Возвращается сразу.
    pub fn prefetch_level(&self, level: &str) {
        if std::env::var_os("KDR_NO_PREFETCH").is_some() {
            return;
        }
        let level = normalize_logical(level);
        let plan = self.prefetch_plan(|key| is_level_file(key, &level));
        plan.spawn();
    }

    fn prefetch_plan(&self, pick: impl Fn(&str) -> bool) -> Prefetch {
        let mut entries: Vec<(String, Source)> = self
            .index
            .iter()
            .filter(|(key, _)| pick(key))
            .map(|(key, source)| (key.clone(), source.clone()))
            .collect();
        // Порядок независим от хеш-таблицы: воспроизводимый прогрев проще разбирать.
        entries.sort_by(|left, right| left.0.cmp(&right.0));
        Prefetch {
            system: self.system.clone(),
            cache_dir: self.cache_dir.clone(),
            materializations: Arc::clone(&self.materializations),
            entries,
            pictures: HashMap::new(),
        }
    }
}

impl Prefetch {
    fn with_interface_pictures(&mut self, assets: &Assets) {
        self.pictures = assets
            .index
            .iter()
            .filter(|(key, _)| key.starts_with("pictures/"))
            .map(|(key, source)| (key.clone(), source.clone()))
            .collect();
    }

    fn spawn(self) {
        if self.entries.is_empty() {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("kdr-prefetch".into())
            .spawn(move || self.run());
    }

    fn run(self) {
        let Ok(pool) = rayon::ThreadPoolBuilder::new()
            .num_threads(IO_THREADS)
            .thread_name(|n| format!("kdr-prefetch-io-{n}"))
            .build()
        else {
            return;
        };
        pool.install(|| {
            self.entries.par_iter().for_each(|(key, source)| {
                self.warm(key, source);
            });
            // Тексты экранов теперь в кэше: названные в них картинки — второй волной.
            if self.pictures.is_empty() {
                return;
            }
            let mut wanted: Vec<String> = self
                .entries
                .iter()
                .filter(|(key, _)| key.starts_with(INTERFACE_DIR))
                .flat_map(|(key, source)| self.picture_names(key, source))
                .filter(|name| self.pictures.contains_key(name))
                .collect();
            wanted.sort();
            wanted.dedup();
            wanted.par_iter().for_each(|key| {
                if let Some(source) = self.pictures.get(key) {
                    self.warm(key, source);
                }
            });
        });
        crate::core::boot_clock::mark("  prefetch done");
    }

    /// Извлекает запись в кэш (если её там нет) либо читает в кеш ОС; ошибки молча пропускаются (файл прочтёт главный поток и сообщит сам).
    fn warm(&self, key: &str, source: &Source) {
        match source {
            Source::Disk(path) => read_through(path),
            Source::Vfs(tag) => {
                if let Some((path, extracted)) = materialize_in(
                    &self.system,
                    &self.cache_dir,
                    &self.materializations,
                    key,
                    tag,
                ) {
                    // Только что записанный файл лежит в кеше ОС сам; лежавший с прошлого запуска надо прочитать.
                    if !extracted {
                        read_through(&path);
                    }
                }
            }
        }
    }

    /// Нормализованные пути картинок, упомянутые в тексте экрана.
    fn picture_names(&self, key: &str, source: &Source) -> Vec<String> {
        let bytes = match source {
            Source::Disk(path) => fs::read(path).ok(),
            Source::Vfs(_) => self.system.read(&mll_fs::FsPath::new(key)).ok(),
        };
        let Some(bytes) = bytes else {
            return Vec::new();
        };
        String::from_utf8_lossy(&bytes)
            .split(|c: char| c.is_whitespace() || c == '"' || c == ',' || c == ';')
            .map(normalize_logical)
            .filter(|token| {
                token.starts_with("pictures/")
                    && PICTURE_EXTENSIONS.iter().any(|ext| token.ends_with(ext))
            })
            .collect()
    }
}

/// Файл «про уровень»: имя без расширения совпадает с уровнем либо один из каталогов пути назван уровнем.
fn is_level_file(key: &str, level: &str) -> bool {
    let mut parts = key.split('/').peekable();
    while let Some(part) = parts.next() {
        let name = if parts.peek().is_none() {
            part.split('.').next().unwrap_or(part)
        } else {
            part
        };
        if name == level {
            return true;
        }
    }
    false
}

/// Читает файл целиком в кеш ОС через буфер потока; содержимое не сохраняется.
fn read_through(path: &Path) {
    thread_local! {
        static BUFFER: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let Ok(mut file) = fs::File::open(path) else {
        return;
    };
    BUFFER.with(|buffer| {
        let mut buffer = buffer.borrow_mut();
        buffer.resize(1 << 20, 0);
        while file.read(&mut buffer).is_ok_and(|n| n > 0) {}
    });
}

#[cfg(test)]
mod tests {
    use super::is_level_file;

    #[test]
    fn a_level_file_is_named_by_the_level() {
        assert!(is_level_file("maps/to_mars01.mllev", "to_mars01"));
        assert!(is_level_file("scripts/spawn/to_mars01.txt", "to_mars01"));
        assert!(is_level_file("maps/to_mars01/lightmap.tga", "to_mars01"));
        assert!(!is_level_file("maps/to_mars011.mllev", "to_mars01"));
        assert!(!is_level_file("scripts/logic/tech.txt", "to_mars01"));
    }
}
