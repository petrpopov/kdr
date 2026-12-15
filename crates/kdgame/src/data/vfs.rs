//! Источник данных игры: VFS движка над шипнутым набором `.pak` с приоритетами монтирования оригинала плюс дисковый оверлей рабочего каталога сверху.
//!
//! **Приоритет данных порта (решение владельца 2026-10-10, `docs/data-priority.md`):** мод > `kdrport_update/` > перевод 1.8 `kdrport_converted/` (только у 1.8, [`super::convert_pc18`]) > файлы рабочего каталога > паки `polmis` > паки `Data`. Ниже — исходное описание оригинала (там диск бьёт всё).
//!
//! Файловая система оригинала (скомпилирована в kdgame.exe, `mll_fs.dll` kdgame не импортирует) разрешает логическое имя по приоритету: обычный файл в рабочем каталоге побеждает, затем наборы паков по возрастанию приоритета монтирования — `mods/<game.mod>/*.pak` (0) перекрывает `polmis/*.pak` (1), тот — `Data/*.pak` (2), имена сравниваются в нижнем регистре. Порт монтирует тот же порядок через [`mll_fs::System`] (поздние монтирования перекрывают ранние): паки `Data`, затем `polmis`, затем мода и последним дисковый оверлей ([`mll_fs::HddSubFs`]), то есть диск побеждает все паки, как у оригинала.
//!
//! `Data_unpacked/` — НЕ источник: это удобство разработки эпохи ремастера (байтовая распаковка паков; единственное известное расхождение — `Scripts/levels.txt` с девелоперской строкой `h_sandbox`, которой в паках нет). Всё, что читает порт, идёт из паков или с диска рабочего каталога.
//!
//! Два вида чтения рядом:
//! * байтовые ([`Assets::read_bytes`], [`Assets::file_source`], [`Assets::sound_scripts`]) идут прямо в VFS: байты пака расшифровываются/распаковываются в памяти и диска не касаются;
//! * прежний путевой API ([`Assets::asset`], [`Assets::screen_file`], …) при первом обращении материализует запись пака в каталог кэша под корнем игры и отдаёт этот путь, чтобы сотни путевых читателей порта работали как были, а байты шли из паков. Кэш контентно-стабилен (извлечь, если нет); это артефакт порта.
use mll_fs::SubFs as _;
use options::paths::remove_tree_tolerant;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Куда под корнем игры материализуются записи паков: точечный каталог рядом с `kdrport_logs/`/`saves/` движка — не индексируется и не перечисляется.
mod prefetch;

const CACHE_DIR_NAME: &str = ".kdrport_cache";

/// Девелоперская распаковка паков ремастера. Не источник VFS оригинала (в стоковой установке её нет) и здесь тоже намеренно не источник.
const UNPACKED_DIR_NAME: &str = "Data_unpacked";

/// Каталог добавочных файлов порта: внутри подкаталоги по играм — `common/` (всем), `kdr/`, `vz/`, `pc18/` ([`options::game_kind::GameKind::update_subdirs`]); пути в каждом — как в игре (`Pictures/...`, `Scripts/...`). Приоритет — выше обычных файлов рабочего каталога, паков `polmis` и `Data`, ниже файлов и паков активного мода (раздел «Приоритет данных» в `docs/data-priority.md`). {ВЫВ ПОРТА}: в оригинале слоя нет, это способ поставлять «файлы обновления поверх игры». Файлы прямо в корне `kdrport_update/` (раскладка до разделения по играм) не читаются: правки КДР ломали ВЗ и 1.8.
pub const UPDATE_DIR_NAME: &str = options::paths::UPDATE_SUBDIR;

/// Каталоги добавочных файлов по ВОЗРАСТАНИЮ приоритета: для каждого корня `kdrport_update` (сначала поставка — `extra_update`, от дальнего к ближнему, последним `<игра>/kdrport_update`) — его подкаталоги игры `game` в порядке [`options::game_kind::GameKind::update_subdirs`]. Существование не проверяется.
fn update_layers(
    extra_update: &[PathBuf],
    base: &Path,
    game: options::game_kind::GameKind,
) -> Vec<PathBuf> {
    extra_update
        .iter()
        .cloned()
        .chain(std::iter::once(base.join(UPDATE_DIR_NAME)))
        .flat_map(|root| game.update_subdirs().iter().map(move |sub| root.join(sub)))
        .collect()
}

/// Каталог HD-картинок интерфейса: подкаталоги по играм — те же, что у `kdrport_update` ([`options::game_kind::GameKind::update_subdirs`]), пути внутри — как в игре. В общий индекс эти файлы НЕ входят (HD-файл подменил бы оригинал везде, с неправильным размером): искать их можно только через [`Assets::hd_picture`].
pub const HD_DIR_NAME: &str = options::paths::HD_SUBDIR;

/// Опись в корне каждого каталога HD-слоя: строки `crc32<TAB>логическое имя[<TAB>sha256 HD-объекта]` — контрольная сумма ОРИГИНАЛА, из которого сделан HD-файл (пишет `tools/hd/upscale.py`). HD-файл без записи или с другой суммой не берётся: одинаковый размер не доказывает, что картинка та же (рамка меню ремастера лежит в `kdr_scripts` и перекрывает рамку ВЗ того же размера; мод может подменить картинку так же).
pub const HD_MANIFEST_NAME: &str = options::hd_map::MANIFEST;

/// Корни HD-слоя по возрастанию приоритета: «слабые» — рядом с каждым корнем поставки (`kdrport_hd` возле каждого `kdrport_update` из `extra_update`), затем «пользовательский» — HD-пак, поставленный окном настроек в папку пользователя, когда в каталог игры писать нельзя ([`options::paths::hd_user_dir`]), последним «сильный» — `<игра>/kdrport_hd`. Существование не проверяется.
fn hd_roots(extra_update: &[PathBuf], user: Option<PathBuf>, base: &Path) -> Vec<PathBuf> {
    extra_update
        .iter()
        .filter_map(|update| update.parent().map(|parent| parent.join(HD_DIR_NAME)))
        .chain(user)
        .chain(std::iter::once(base.join(HD_DIR_NAME)))
        .collect()
}

/// Каталоги HD-картинок по возрастанию приоритета: корни [`hd_roots`], в каждом — подкаталоги игры. Существование не проверяется.
fn hd_layers(
    extra_update: &[PathBuf],
    user: Option<PathBuf>,
    base: &Path,
    game: options::game_kind::GameKind,
) -> Vec<PathBuf> {
    hd_roots(extra_update, user, base)
        .into_iter()
        .flat_map(|root| game.update_subdirs().iter().map(move |sub| root.join(sub)))
        .collect()
}

/// Разрешаем объект только внутри своего слоя. Отсутствующий объект не должен
/// менять CRC файла из нижнего слоя. Старые описи с двумя полями остаются рабочими.
fn read_hd_manifest(
    dir: &Path,
    layer: &mut HashMap<String, Source>,
    into: &mut HashMap<String, u32>,
) {
    layer.remove(HD_MANIFEST_NAME);
    let text = fs::read_to_string(dir.join(HD_MANIFEST_NAME)).unwrap_or_default();
    for line in text.lines() {
        if let Some(entry) = options::hd_map::parse(line) {
            if let Some(Source::Disk(path)) = layer.get(&entry.object) {
                layer.insert(entry.logical, Source::Disk(path.clone()));
                into.insert(entry.original.to_owned(), entry.crc);
            }
        } else if let Some((crc, name)) = line.split_once('\t') {
            if name.contains('\t') {
                continue;
            }
            if let Ok(crc) = u32::from_str_radix(crc.trim(), 16) {
                let key = normalize_logical(name.trim());
                let hd = key
                    .strip_suffix(".bik")
                    .map_or_else(|| key.clone(), |stem| format!("{stem}.mkv"));
                if layer.contains_key(&hd) {
                    into.insert(key, crc);
                }
            }
        }
    }
    layer.retain(|name, _| !name.starts_with("objects/"));
}

/// Шипнутая раскладка данных игры под установкой ParadiseCrackedRemaster.
pub struct Assets {
    pub base: PathBuf,
    /// Смонтированный VFS: паки `Data` < паки `polmis` < паки мода < дисковый оверлей в `base` (поздние монтирования перекрывают, ПОСЛЕДНИЙ — диск — побеждает, как у оригинала).
    system: mll_fs::System,
    /// Все разрешимые логические имена и где они лежат; ключи в написании [`normalize_logical`].
    index: HashMap<String, Source>,
    /// HD-картинки интерфейса (`kdrport_hd/<игра>/...`) по логическим именам ([`normalize_logical`]); НЕ часть `index`.
    hd: HashMap<String, PathBuf>,
    /// Контрольные суммы оригиналов из описей HD-слоя ([`HD_MANIFEST_NAME`]); поздний слой перекрывает ранний.
    hd_sources: HashMap<String, u32>,
    /// Найденные каталоги HD-слоя (по возрастанию приоритета) и сколько файлов в каждом — для журнала ([`Assets::hd_layer_report`]).
    hd_found: Vec<(PathBuf, usize)>,
    /// Корень материализованных записей паков (см. модуль).
    cache_dir: PathBuf,
    /// Общая очередь промахов для путевых запросов и прогрева этой установки.
    materializations: Arc<Materializations>,
    missing_texture_diagnostics: Mutex<BTreeSet<String>>,
    texture_fallback_diagnostics: Mutex<BTreeMap<String, String>>,
    /// Какая игра под `base`: определяется по данным один раз при построении VFS (`options::game_kind`).
    detection: options::game_kind::Detection,
    /// Слой перевода 1.8 ([`Assets::converted`]).
    converted: Option<super::convert_pc18::Converted>,
    /// Кеш разобранного на весь запуск ([`super::memo`]); пересоздание `Assets` (смена мода, игры) сбрасывает его.
    memo: super::memo::Memo,
}

/// Куда разрешается логическое имя: настоящий файл на диске (оверлей или рабочий каталог) или запись смонтированного набора паков.
#[derive(Clone)]
enum Source {
    Disk(PathBuf),
    /// Запись пака; строка — каталог кэша ПОБЕДИВШЕГО пака ([`pak_cache_tag`]).
    Vfs(Arc<str>),
}

/// Альтернативные расширения текстур, пробуемые по приоритету, когда точного логического пути из шейдера нет в индексе: текст шейдера называет исходный формат материала, а шипнутый оверлей иногда несёт лишь пересохранённого соседа с другим расширением в том же каталоге.
const TEXTURE_FALLBACK_EXTENSIONS: [&str; 6] = ["tga", "dds", "jpg", "jpeg", "bmp", "pcx"];

impl Assets {
    /// Строит VFS так, как оригинал загружается: активный мод — из ключа `game.mod` конфига движка (пусто = без мода), каталоги паков монтируются в порядке приоритета оригинала, дисковый оверлей рабочего каталога сверху.
    pub fn new(base: PathBuf) -> Self {
        let game_mod = crate::core::config::SystemConfig::load()
            .text("game.mod")
            .trim()
            .to_owned();
        Self::with_update_dirs(base, &game_mod, &exe_update_dirs())
    }

    /// [`Assets::new`] с именем мода от вызывающего (тесты фиксируют его, а не читают конфиг машины).
    #[must_use]
    pub fn with_mod(base: PathBuf, game_mod: &str) -> Self {
        Self::with_update_dirs(base, game_mod, &[])
    }

    /// [`Assets::with_mod`] плюс дополнительные корни `kdrport_update` (рядом с исполняемым файлом, корень репозитория при `cargo run`): они НИЖЕ `<игра>/kdrport_update` и выше обычных файлов каталога игры. Из каждого корня подключаются `common/` и каталог игры ([`update_layers`]).
    #[must_use]
    pub fn with_update_dirs(base: PathBuf, game_mod: &str, extra_update: &[PathBuf]) -> Self {
        // Обход рабочего каталога (ему не нужна игра) идёт в потоке, пока главный определяет игру и открывает паки; вставляется в индекс ПОСЛЕ паков, как раньше: обычный файл рабочего каталога бьёт `Data`/`polmis`. Симлинки исключены, чтобы распаковавшаяся фикстура не вышла за корень.
        let walk_base = || {
            let mut walked = HashMap::new();
            walk_disk_root(&base, &base, &mut walked);
            walked
        };
        let (detection, walked, dirs, mut opened) = std::thread::scope(|scope| {
            let walker = scope.spawn(walk_base);
            let detection = options::game_kind::detect(&base);
            // Порядок ВОЗРАСТАНИЯ приоритета (поздние вставки в индекс и монтирования побеждают):
            // `Data` < `polmis` < файлы рабочего каталога < `kdrport_update/` < мод (паки, затем его файлы на диске).
            // Решение владельца 2026-10-10, `docs/data-priority.md`.
            let dirs = pack_dirs(&base, game_mod);
            // Паки всех каталогов открываются параллельно (открытие читает оглавление и подбирает ключ — на внешнем диске это ожидание ввода-вывода); монтируются потом по порядку приоритета.
            let jobs: Vec<(usize, PathBuf)> = dirs
                .iter()
                .enumerate()
                .flat_map(|(at, dir)| {
                    paks_in(dir, detection.kind, dirs.first().is_some_and(|d| d == dir))
                        .into_iter()
                        .map(move |path| (at, path))
                })
                .collect();
            let results: Vec<_> = jobs
                .into_par_iter()
                .map(|(at, path)| {
                    let reader = path.to_str().map(mll_fs::PakReader::open_lazy_known);
                    (at, path, reader)
                })
                .collect();
            let mut opened: Vec<Vec<_>> = dirs.iter().map(|_| Vec::new()).collect();
            for (at, path, reader) in results {
                opened[at].push((path, reader));
            }
            let walked = walker.join().expect("обход каталога не паникует");
            (detection, walked, dirs, opened)
        });
        let mut system = mll_fs::System::new();
        let mut index = HashMap::new();
        let is_mod_dir = |dir: &Path| {
            dir.parent()
                .and_then(Path::file_name)
                .is_some_and(|parent| parent.eq_ignore_ascii_case("mods"))
        };
        let mut mount_dir = |at: usize,
                             system: &mut mll_fs::System,
                             index: &mut HashMap<String, Source>| {
            for (pak_path, reader) in std::mem::take(&mut opened[at]) {
                // Путь не в UTF-8 — пака не открывали и не открываем (как раньше, молча).
                let Some(reader) = reader else {
                    continue;
                };
                match reader {
                    Ok(pak) => {
                        let tag: Arc<str> = pak_cache_tag(&pak_path).into();
                        for entry in pak.entries() {
                            if entry.is_dir() {
                                continue;
                            }
                            index.insert(normalize_logical(&entry.name), Source::Vfs(tag.clone()));
                        }
                        system.mount(Arc::new(pak));
                    }
                    Err(error) => {
                        eprintln!(
                            "kdrport assets: cannot mount {} ({error}) -- its files are \
                             unreachable through the VFS",
                            pak_path.display()
                        );
                    }
                }
            }
        };
        for (at, dir) in dirs.iter().enumerate() {
            if !is_mod_dir(dir) {
                mount_dir(at, &mut system, &mut index);
            }
        }
        // Обычный файл рабочего каталога бьёт `Data`/`polmis`.
        index.extend(walked);
        if let Some(base_str) = base.to_str() {
            system.mount(Arc::new(NonEmptyDisk(mll_fs::HddSubFs::new(base_str))));
        }
        // Слои ВЫШЕ перевода 1.8 собираются отдельно: их имена перевод не перекрывает.
        let mut upper = HashMap::new();
        // Добавочные файлы `kdrport_update/`: бьют рабочий каталог, уступают моду. Из каждого
        // корня — только `common/` и каталог своей игры ([`update_layers`]).
        for dir in update_layers(extra_update, &base, detection.kind) {
            walk_disk_root(&dir, &dir, &mut upper);
        }
        // Мод: паки, затем его файлы на диске (`Mods/<мод>/...`, пути относительно каталога мода).
        for (at, dir) in dirs.iter().enumerate().filter(|(_, dir)| is_mod_dir(dir)) {
            mount_dir(at, &mut system, &mut upper);
            walk_disk_root(dir, dir, &mut upper);
        }
        let above: HashSet<String> = upper.keys().cloned().collect();
        index.extend(upper);
        let mut hd_index = HashMap::new();
        let mut hd_sources = HashMap::new();
        let mut hd_found = Vec::new();
        for dir in hd_layers(
            extra_update,
            options::paths::hd_user_dir(&base),
            &base,
            detection.kind,
        ) {
            let mut layer = HashMap::new();
            walk_disk_root(&dir, &dir, &mut layer);
            // Замена без собственной описи не наследует чужой CRC.
            for name in layer.keys() {
                if let Some(stem) = name.strip_suffix(".mkv") {
                    hd_sources.remove(&format!("{stem}.bik"));
                } else {
                    hd_sources.remove(name);
                }
            }
            read_hd_manifest(&dir, &mut layer, &mut hd_sources);
            if !layer.is_empty() {
                hd_found.push((dir, layer.len()));
            }
            hd_index.extend(layer);
        }
        let hd = hd_index
            .into_iter()
            .filter_map(|(key, source)| match source {
                Source::Disk(path) => Some((key, path)),
                Source::Vfs(_) => None,
            })
            .collect();
        let cache_dir = cache_root_for(&base);
        let mut assets = Self {
            base,
            system,
            index,
            hd,
            hd_sources,
            hd_found,
            cache_dir,
            materializations: Default::default(),
            missing_texture_diagnostics: Mutex::new(BTreeSet::new()),
            texture_fallback_diagnostics: Mutex::new(BTreeMap::new()),
            detection,
            converted: None,
            memo: super::memo::Memo::default(),
        };
        if assets.detection.kind == options::game_kind::GameKind::PreRemaster18 {
            assets.attach_converted(&above);
        }
        assets
    }

    /// Кеш разобранного на весь запуск: разбор файла один раз, дальше `Arc` (док модуля `memo`).
    #[must_use]
    pub fn memo(&self) -> &super::memo::Memo {
        &self.memo
    }

    /// Слой перевода 1.8 ([`super::convert_pc18`]): перевести (или взять готовое по метке) и
    /// подключить ВЫШЕ паков и файлов игры, НИЖЕ `kdrport_update` и мода — имена из `above`
    /// перевод не перекрывает (`docs/data-priority.md`). Входы переводчик читает через весь VFS:
    /// исправленная таблица 1.8 в `kdrport_update/pc18/` переводится вместо исходной.
    fn attach_converted(&mut self, above: &HashSet<String>) {
        let read = |logical: &str| self.read_bytes(logical);
        let Some(converted) = super::convert_pc18::ensure(&self.base, &read) else {
            eprintln!(
                "kdrport convert 1.8: перевода нет — задания, сцены и имена 1.8 не подключены"
            );
            return;
        };
        let mut layer = HashMap::new();
        walk_disk_root(&converted.dir, &converted.dir, &mut layer);
        for (key, source) in layer {
            // Метка и журнал лежат в корне слоя — не данные игры.
            if !key.contains('/') || above.contains(&key) {
                continue;
            }
            self.index.insert(key, source);
        }
        eprintln!(
            "kdrport convert 1.8: слой {} (метка {})",
            converted.dir.display(),
            converted.stamp
        );
        self.converted = Some(converted);
    }

    /// Перевод 1.8, подключённый к этому VFS (`None` — не 1.8 или перевода нет).
    #[must_use]
    pub fn converted(&self) -> Option<&super::convert_pc18::Converted> {
        self.converted.as_ref()
    }

    /// Какая игра под корнем (по данным, `options::game_kind`).
    #[must_use]
    pub fn game(&self) -> crate::core::game_dir::GameKind {
        self.detection.kind
    }

    /// Все признаки определения игры — для журнала запуска.
    #[must_use]
    pub fn game_detection(&self) -> &options::game_kind::Detection {
        &self.detection
    }

    /// Байтовое чтение по логическому пути — чтение VFS без материализации. Разрешается так, как отвечает на открытие файловая система оригинала: СНАЧАЛА диск рабочего каталога (динамически — файл, брошенный рядом с игрой, виден без перезагрузки), затем наборы паков по приоритету монтирования.
    ///
    /// Файл диска, найденный при обходе рабочего каталога, читается по его НАСТОЯЩЕМУ пути из
    /// индекса: `HddSubFs` повторяет оригинал и склеивает путь в нижнем регистре, а на
    /// чувствительной к регистру ФС (Linux) `Scripts/Logic/a.txt` под именем `scripts/logic/a.txt`
    /// не открывается. Файл, брошенный на диск после обхода, на такой ФС ищется без учёта
    /// регистра, только если его нет и в паках. На macOS/Windows ответ тот же, что у `HddSubFs`.
    /// {ВЫВ ПОРТА}
    pub fn read_bytes(&self, logical: &str) -> Option<Vec<u8>> {
        let normalized = normalize_logical(logical);
        read_indexed_disk(&self.index, &normalized)
            .or_else(|| self.system.read(&mll_fs::FsPath::new(&normalized)).ok())
            .or_else(|| fs::read(find_ignoring_case(&self.base, &normalized)?).ok())
    }

    /// Материализует запись пака в каталог кэша и возвращает путь. Идемпотентно и безопасно при конкуренции (запись рядом + rename); `None` только когда запись не прочитать вовсе.
    ///
    /// Кэш раскладывается по пакам (`<кэш>/<метка пака>/<имя>`): одно логическое имя из разных паков (Data и мод) — разные файлы, и включение/выключение мода не подсовывает чужую копию.
    fn materialize(&self, normalized: &str, tag: &str) -> Option<PathBuf> {
        materialize_in(
            &self.system,
            &self.cache_dir,
            &self.materializations,
            normalized,
            tag,
        )
        .map(|(path, _)| path)
    }

    /// Определение экрана `scripts/interface/<Name>.txt` — путь, который `sub_48A730` строит из собственного префикса `"scripts/interface/"` фабрики и суффикса `".txt"`. Разрешается через VFS-индекс, а не прямым соединением каталога: десять экранов движка шипятся ТОЛЬКО в паке `datavz` (среди них `PanicScreen.txt`, к тому же в `Scripts/Interface/` с заглавной `I`), прямое соединение их не видит. Из-за этого `FormMgr::enter_panic` считался заблокированным на «`PanicScreen.txt` нет в паках КДР» — он есть, это соединение и создавало видимость отсутствия.
    pub fn screen_file(&self, name: &str) -> PathBuf {
        let normalized = normalize_logical(&format!("Scripts/interface/{name}.txt"));
        match self.index.get(&normalized).cloned() {
            Some(source) => self.path_of(&normalized, source),
            // Не в индексе (ещё не шипнутое имя или `Assets` над несуществующим корнем): имя там, где его положил бы РАБОЧИЙ КАТАЛОГ — той же построенной от рабочего каталога формой, что у фабрики экранов оригинала.
            None => self.base.join(format!("scripts/interface/{name}.txt")),
        }
    }

    /// `fonts/<name>.mlf`, путь, который строит `FontMgr`. Обе половины — литералы в конструкторе менеджера (`sub_4B89E0`, `0x4B89E0`, хранит `"fonts/"` в `this+40` и `".mlf"` в `this+44`), `sub_4B9130` склеивает их вокруг имени вызывающего. Через VFS-индекс, как любой ассет: мод со своим шрифтом побеждает так же, как для текстуры.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn font(&self, name: &str) -> PathBuf {
        self.asset(&format!("fonts/{name}.mlf"))
    }

    /// Разрешает ассет меню тем же VFS, что ассеты уровня; прежний откат от `base` остаётся для вызывающих, нарочно передающих ещё не существующий выходной путь.
    pub fn asset(&self, rel: &str) -> PathBuf {
        let normalized = normalize_logical(rel);
        match self.index.get(&normalized).cloned() {
            Some(source) => self.path_of(&normalized, source),
            None => self.base.join(rel),
        }
    }

    /// HD-версия картинки `logical` из слоя `kdrport_hd/`; `None` — файла нет. Имя сравнивается как у остального VFS ([`normalize_logical`]: без учёта регистра, `/` и `\\`).
    #[must_use]
    pub fn hd_picture(&self, logical: &str) -> Option<PathBuf> {
        self.hd.get(&normalize_logical(logical)).cloned()
    }

    /// Есть ли у игры HD-слой (`kdrport_hd/`) хоть с одной картинкой: без него HD-режим уровня (HD-атласы шрифтов, дробный масштаб) не включается.
    #[must_use]
    pub fn has_hd_layer(&self) -> bool {
        !self.hd.is_empty()
    }

    /// Строка для журнала запуска: какие каталоги HD-слоя найдены (слабый → сильный) и сколько файлов в каждом; без слоя — «нет».
    #[must_use]
    pub fn hd_layer_report(&self) -> String {
        if self.hd_found.is_empty() {
            return "HD-слой: нет (HD-ресурсы ставит окно настроек, вкладка «HD-ресурсы»)"
                .to_owned();
        }
        let parts: Vec<String> = self
            .hd_found
            .iter()
            .map(|(dir, count)| format!("{} ({count} файлов)", dir.display()))
            .collect();
        format!("HD-слой: {}", parts.join(" < "))
    }

    /// Контрольная сумма оригинала, из которого сделан HD-файл `logical`, по описи HD-слоя ([`HD_MANIFEST_NAME`]).
    #[must_use]
    pub fn hd_source_crc(&self, logical: &str) -> Option<u32> {
        self.hd_sources.get(&normalize_logical(logical)).copied()
    }

    /// Все логические имена индекса под `prefix` на любой глубине, по алфавиту (в отличие от [`Self::list_directory`], который берёт один уровень); пустой `prefix` — весь индекс. Для инструментов: какие файлы игра реально открывает.
    #[must_use]
    pub fn logical_names_under(&self, prefix: &str) -> Vec<String> {
        let normalized = normalize_logical(prefix);
        let prefix = if normalized.is_empty() {
            String::new()
        } else {
            format!("{normalized}/")
        };
        let mut paths: Vec<String> = self
            .index
            .keys()
            .filter(|path| path.starts_with(&prefix))
            .cloned()
            .collect();
        paths.sort_unstable();
        paths
    }

    fn path_of(&self, normalized: &str, source: Source) -> PathBuf {
        match source {
            Source::Disk(path) => path,
            Source::Vfs(tag) => self
                .materialize(normalized, &tag)
                .unwrap_or_else(|| self.base.join(normalized)),
        }
    }

    /// Логическое имя ролика (`intro`, `episode1`, …) → путь к исходному `video/<имя>.bik` игры.
    /// Через индекс: каталог называется `Video/` у ремастера и ВЗ и `video/` у 1.8, а на системах
    /// с учётом регистра это разные имена. Ролик открывает `crate::data::clip::ClipSource::open`.
    /// Ролика нет — путь `Video/<имя>.bik`, который не откроется (вызывающий покажет карточку
    /// ошибки).
    pub fn film(&self, name: &str) -> PathBuf {
        self.indexed_path(&format!("video/{name}.bik"))
            .unwrap_or_else(|| self.base.join("Video").join(format!("{name}.bik")))
    }

    /// Логическое имя ролика → его звуковая дорожка как логический путь для
    /// `muffle::Sound::play_stream_once`: сам `video/<имя>.bik` (`muffle` разбирает Bink Audio).
    /// У петель меню `binks-kdr/*.bik` дорожек нет `{ДАН}`, их через проигрыватель и не пускают.
    #[must_use]
    pub fn film_audio(&self, name: &str) -> String {
        format!("video/{name}.bik")
    }

    /// Ссылка `.bik` виджета меню (`binks-kdr/rain.bik`) → путь к ролику.
    /// Ролик открывает `crate::data::clip::ClipSource`.
    pub fn clip(&self, rel: &str) -> PathBuf {
        self.asset(rel)
    }

    pub(crate) fn indexed_path(&self, logical: &str) -> Option<PathBuf> {
        let normalized = normalize_logical(logical);
        match self.index.get(&normalized)?.clone() {
            Source::Disk(path) => Some(path),
            Source::Vfs(tag) => self.materialize(&normalized, &tag),
        }
    }

    /// VFS как файловый источник `Send + Sync` для аудио-движка. Сам [`Assets`] ходит как `Rc` и не пересекает границу потока, которой требует `muffle::FileSource` (поток декодирования читает через него); клон смонтированного [`mll_fs::System`] делит открытые хендлы паков, поэтому разрешение звука идёт в том же порядке приоритета (диск, затем паки мода / polmis / `Data`), а байты читаются прямо из паков.
    #[must_use]
    pub fn file_source(&self) -> Arc<dyn muffle::FileSource> {
        let disk = self
            .index
            .iter()
            .filter(|(_, source)| matches!(source, Source::Disk(_)))
            .map(|(name, source)| (name.clone(), source.clone()))
            .collect();
        Arc::new(VfsFiles {
            system: self.system.clone(),
            disk,
        })
    }

    /// Все скрипты звука `.seng` из VFS как `(логический путь, текст)` по порядку путей. Оригинал скрипты звука по имени не называет: `sub_4F21C0` обходит список каталога и берёт каждую запись с расширением `".seng"`. Здесь — по индексу (список каталога порта), ограниченному `Scripts/Sound/`: без префикса дисковый оверлей (сам рабочий каталог) выдал бы каждый скрипт ВТОРОЙ раз под написанием своего подкаталога, а движок сканирует один каталог, не дерево.
    #[must_use]
    #[cfg_attr(
        not(any(test, feature = "internals")),
        expect(dead_code, reason = "для тестов")
    )]
    pub fn sound_scripts(&self) -> Vec<(String, String)> {
        self.sound_scripts_reader()()
    }

    /// То же, что [`Self::sound_scripts`], но чтение отложено в `Send`-замыкание: список путей и
    /// источник файлов снимаются сразу, сами файлы читает тот, кто позовёт замыкание (фоновый подъём звука).
    pub fn sound_scripts_reader(&self) -> impl FnOnce() -> Vec<(String, String)> + Send {
        let mut logical: Vec<String> = self
            .index
            .keys()
            .filter(|path| path.starts_with("scripts/sound/") && path.ends_with(".seng"))
            .cloned()
            .collect();
        logical.sort_unstable();
        let files = self.file_source();
        move || {
            logical
                .into_iter()
                .filter_map(|path| {
                    let bytes = files.read(&path)?;
                    Some((path, String::from_utf8_lossy(&bytes).into_owned()))
                })
                .collect()
        }
    }

    /// ≙ `sub_4AB920` — перечисление ОДНОГО каталога по логическому пути. Оригинал перебирает каталог настоящим `FindFirstFile`; у порта каталог — VFS-индекс, берутся ключи НЕПОСРЕДСТВЕННО под `prefix` (вложенные подкаталоги не разворачиваются: движок читает один уровень).
    ///
    /// Порядок лексикографический — {ВЫВОД ПОРТА}, не измеренный порядок `FindFirstFile`. У `LoadingScreen` от порядка зависит наблюдаемое поведение: розыгрыш картинки `rand() % (n - 1)` не выдаёт ПОСЛЕДНИЙ элемент (`crate::shell::loading_screen::shipped_pick`). NTFS отдаёт имена в порядке B-дерева, практически по алфавиту, поэтому сортировка на шипнутых данных даёт тот же ответ, но детерминированность наша, а не оригинала.
    #[must_use]
    pub fn list_directory(&self, prefix: &str) -> Vec<String> {
        let normalized = normalize_logical(prefix);
        if normalized.is_empty() {
            return Vec::new();
        }
        let prefix = format!("{normalized}/");
        let mut paths: Vec<String> = self
            .index
            .keys()
            .filter(|path| {
                path.strip_prefix(&prefix)
                    .is_some_and(|rest| !rest.is_empty() && !rest.contains('/'))
            })
            .cloned()
            .collect();
        paths.sort_unstable();
        paths
    }

    /// Разрешает ссылку на текстуру по индексу с упорядоченным откатом (первый попавший побеждает),
    /// когда точный логический путь не поставляется: (1) точный нормализованный путь; (2) тот же
    /// stem, другое расширение в порядке [`TEXTURE_FALLBACK_EXTENSIONS`] (пробованное
    /// пропускается); (3) регистр где угодно — покрыто (1)/(2): [`normalize_logical`] приводит к
    /// нижнему регистру каждый ключ индекса И каждый поиск. `logical` нормализован (вызывающие
    /// держат исходный путь для диагностики); возвращает путь и, если сработал откат, логический
    /// путь подмены.
    pub(crate) fn resolve_texture_path(&self, logical: &str) -> Option<(PathBuf, Option<String>)> {
        let found = self.resolve_texture_path_quiet(logical);
        if let Some((_, Some(candidate))) = &found {
            self.note_texture_fallback(logical.to_owned(), candidate.clone());
        }
        found
    }

    /// [`Self::resolve_texture_path`] без отметки отката: для фонового прогрева кеша, который ещё не знает, понадобится ли текстура уровню.
    pub(crate) fn resolve_texture_path_quiet(
        &self,
        logical: &str,
    ) -> Option<(PathBuf, Option<String>)> {
        if let Some(path) = self.indexed_path(logical) {
            return Some((path, None));
        }
        let (stem, original_extension) = split_stem_extension(logical);
        for extension in TEXTURE_FALLBACK_EXTENSIONS {
            if original_extension == Some(extension) {
                continue;
            }
            let candidate = format!("{stem}.{extension}");
            if let Some(path) = self.indexed_path(&candidate) {
                return Some((path, Some(candidate)));
            }
        }
        None
    }

    pub(crate) fn note_texture_fallback(&self, logical: String, resolved: String) {
        match self.texture_fallback_diagnostics.lock() {
            Ok(mut diagnostics) => {
                diagnostics.insert(logical, resolved);
            }
            Err(poisoned) => {
                poisoned.into_inner().insert(logical, resolved);
            }
        }
    }

    /// Забирает записанные пары (логический, путь отката) в стабильном лексикографическом порядке, чтобы срабатывание отката расширения текстуры было проверяемо, а не молчаливо. Разрушающе: для разового итога за сессию/весь корпус (например тест, утверждающий общий итог по всем уровням).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn drain_texture_fallback_diagnostics(&self) -> Vec<(String, String)> {
        let mut diagnostics = match self.texture_fallback_diagnostics.lock() {
            Ok(diagnostics) => diagnostics,
            Err(poisoned) => poisoned.into_inner(),
        };
        std::mem::take(&mut *diagnostics).into_iter().collect()
    }

    /// Неразрушающий снимок тех же пар в том же порядке: одна игровая сессия ходит по многим уровням с одним `Assets`, и поуровневое место отчёта (`GameScene::open`) не должно очищать запись раньше, чем её прочтёт итоговый потребитель (например корпусный тест).
    pub fn texture_fallback_diagnostics(&self) -> Vec<(String, String)> {
        match self.texture_fallback_diagnostics.lock() {
            Ok(diagnostics) => diagnostics.clone().into_iter().collect(),
            Err(poisoned) => poisoned.into_inner().clone().into_iter().collect(),
        }
    }

    /// Отметить текстуру как использованную уровнем: откат расширения или отсутствие попадают в диагностику так же, как при её настоящем чтении. Для того, что декодировал молчаливый прогрев. `logical` нормализован.
    pub(crate) fn note_texture_use(&self, logical: &str) {
        if self.resolve_texture_path(logical).is_none() {
            self.note_missing_texture(logical.to_owned());
        }
    }

    pub(crate) fn note_missing_texture(&self, logical: String) {
        // Отравление значит лишь, что предыдущий вызывающий отчёта запаниковал; сохранить диагностику полезнее, чем превращать пропавшую текстуру в панику.
        match self.missing_texture_diagnostics.lock() {
            Ok(mut diagnostics) => {
                diagnostics.insert(logical);
            }
            Err(poisoned) => {
                poisoned.into_inner().insert(logical);
            }
        }
    }

    /// Забирает нормализованные логические пути отсутствующих текстур в стабильном лексикографическом порядке.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn drain_missing_texture_diagnostics(&self) -> Vec<String> {
        let mut diagnostics = match self.missing_texture_diagnostics.lock() {
            Ok(diagnostics) => diagnostics,
            Err(poisoned) => poisoned.into_inner(),
        };
        std::mem::take(&mut *diagnostics).into_iter().collect()
    }
}

/// Снимок VFS, читающий байты по логическому пути ([`Assets::file_source`]).
struct VfsFiles {
    system: mll_fs::System,
    /// Дисковая часть индекса: настоящие пути файлов рабочего каталога (см. [`Assets::read_bytes`]).
    disk: HashMap<String, Source>,
}

impl muffle::FileSource for VfsFiles {
    fn read(&self, vfs_path: &str) -> Option<Vec<u8>> {
        let normalized = normalize_logical(vfs_path);
        read_indexed_disk(&self.disk, &normalized)
            .or_else(|| self.system.read(&mll_fs::FsPath::new(&normalized)).ok())
    }

    fn exists(&self, vfs_path: &str) -> bool {
        let normalized = normalize_logical(vfs_path);
        self.disk.contains_key(&normalized)
            || self.system.file_exists(&mll_fs::FsPath::new(&normalized))
    }
}

/// Путь под `base`, чьи компоненты совпадают с `normalized` без учёта регистра (при нескольких
/// кандидатах — первый по имени); `None` — такого файла нет.
fn find_ignoring_case(base: &Path, normalized: &str) -> Option<PathBuf> {
    let mut path = base.to_path_buf();
    for part in normalized.split('/') {
        let exact = path.join(part);
        if exact.exists() {
            path = exact;
            continue;
        }
        let mut names: Vec<_> = fs::read_dir(&path)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .filter(|name| name.to_string_lossy().eq_ignore_ascii_case(part))
            .collect();
        names.sort();
        path = path.join(names.first()?);
    }
    path.is_file().then_some(path)
}

/// Байты файла диска по настоящему пути из индекса; `None` — имени нет на диске (или файл исчез
/// после обхода), тогда чтение идёт обычным порядком VFS.
fn read_indexed_disk(index: &HashMap<String, Source>, normalized: &str) -> Option<Vec<u8>> {
    match index.get(normalized)? {
        Source::Disk(path) => fs::read(path).ok(),
        Source::Vfs(_) => None,
    }
}

/// `kdrport_update` рядом с исполняемым файлом и выше по дереву (до трёх уровней: `target/release` → корень репозитория при `cargo run`), от дальнего к ближнему. Дубликаты и сам `<игра>/kdrport_update` отбрасывает вызывающий порядком.
fn exe_update_dirs() -> Vec<PathBuf> {
    let Ok(exe) = std::env::current_exe() else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = update_dir_candidates(&exe)
        .into_iter()
        .filter(|dir| dir.is_dir())
        .collect();
    dirs.reverse();
    dirs
}

/// Где искать `kdrport_update` для программы `exe`, от ближнего к дальнему: рядом с ней и на три уровня выше, а внутри пакета macOS (`X.app/Contents/MacOS/prog`) ещё `Contents/Resources/kdrport_update` — туда его кладёт упаковка. Существование не проверяется.
fn update_dir_candidates(exe: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in exe.ancestors().skip(1).take(4) {
        if dir.file_name().is_some_and(|name| name == "Contents") {
            out.push(dir.join("Resources").join(UPDATE_DIR_NAME));
        }
        out.push(dir.join(UPDATE_DIR_NAME));
    }
    out
}

/// Каталоги паков `base` по ВОЗРАСТАНИЮ приоритета монтирования: `Data`, затем `polmis` (оверлей миссионных паков стоковой установки), затем каталог активного мода под `mods/`. Отсутствующий каталог ничего не даёт. Регистры — как шипнуты: `Data`, `polmis`/`PoLmis`, `mods`/`Mods`.
fn pack_dirs(base: &Path, game_mod: &str) -> Vec<PathBuf> {
    // Доремастер 1.8.0 пишет каталог строчными (`data`); на чувствительной к регистру ФС ищем оба.
    let data = ["Data", "data"]
        .iter()
        .map(|name| base.join(name))
        .find(|dir| dir.is_dir())
        .unwrap_or_else(|| base.join("Data"));
    let mut dirs = vec![data];
    for name in ["polmis", "PoLmis"] {
        let dir = base.join(name);
        if dir.is_dir() {
            dirs.push(dir);
            break;
        }
    }
    dirs.extend(active_mod_dir(base, game_mod));
    dirs
}

/// Каталог активного мода `game_mod` под `mods/` (`Mods/`), если мод запущен; `None` — имя пустое или у каталога нет `info.txt`.
#[must_use]
pub fn active_mod_dir(base: &Path, game_mod: &str) -> Option<PathBuf> {
    let mod_name = game_mod.trim();
    if mod_name.is_empty() {
        return None;
    }
    // {ДИЗ} sub_4AEE60 @0x4AEE60: каталог мода монтируется, только если открывается `<Mods>/<имя>/info.txt` (sub_404530, ifstream); у оригинала на Windows имя файла без учёта регистра, порт повторяет это и на чувствительных ФС.
    ["mods", "Mods"]
        .iter()
        .map(|parent| base.join(parent).join(mod_name))
        .find(|dir| dir.is_dir() && find_ci(dir, "info.txt").is_some())
}

/// Файл `name` в каталоге `dir` без учёта регистра имени (точное совпадение предпочтительнее).
#[must_use]
pub fn find_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    let exact = dir.join(name);
    if exact.is_file() {
        return Some(exact);
    }
    fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .find(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
                && e.path().is_file()
        })
        .map(|e| e.path())
}

/// Время создания файла в целых секундах (у оригинала `st_ctime` из `stat64i32` — на Windows время создания, 32-битные секунды). Переносимо: `created()` даёт время создания на Windows, macOS и Linux (statx); где ФС его не хранит — время последней записи, иначе 0 (тогда решает имя).
fn created_secs(path: &Path) -> u64 {
    let Ok(meta) = fs::metadata(path) else {
        return 0;
    };
    meta.created()
        .or_else(|_| meta.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// Порядок паков одного каталога по ВОЗРАСТАНИЮ приоритета (побеждает последний). {ДИЗ} sub_4AC820 @0x4AC820 (вставка в упорядоченное множество из sub_4AB4C0): ключ = (приоритет каталога, время создания — БОЛЬШЕЕ идёт раньше, имя по возрастанию); sub_4AB4C0 обходит множество от конца к началу и каждый раз перезаписывает запись имя файла → пак, так что побеждает наименьший ключ: СВЕЖЕЙ создания пак, а при равных секундах — первый по имени. Здесь это: время создания по возрастанию, при равенстве имена по убыванию.
fn order_paks(mut paks: Vec<(PathBuf, u64)>) -> Vec<PathBuf> {
    paks.sort_by(|(pa, ta), (pb, tb)| ta.cmp(tb).then_with(|| pb.file_name().cmp(&pa.file_name())));
    paks.into_iter().map(|(p, _)| p).collect()
}

/// Порядок паков `data/` КДР 1.8 по ВОЗРАСТАНИЮ приоритета: основные паки, затем обновления `upd*` по имени (`upd1_04 < upd1_06 < upd1_08`); среди основных — по имени (у них нет общих файлов, замер по паку 1.8.0).
///
/// {ДИЗ game.exe 0x469750}: 1.8 упорядочивает паки так же, как kdgame, — по времени создания файла: `_stat64i32` (`0x46984E`), `st_ctime` в ключ (`0x4698EB`), вставка в упорядоченное множество `sub_46BF00` (ключ — время создания по убыванию, затем имя). Время создания отражало порядок, в котором установщик и патчи 1.04/1.06/1.08 клали паки; у скопированной или распакованной установки оно теряется (на T7 все восемь паков созданы в пределах трёх секунд, при равных секундах побеждал бы первый по имени — основные паки поверх обновлений). {ВЫВ ПОРТА} (решение владельца 2026-10-12): порядок, который давала установка, задаётся явно.
fn order_paks_pc18(mut paks: Vec<PathBuf>) -> Vec<PathBuf> {
    let key = |path: &PathBuf| {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        (stem.starts_with("upd"), stem)
    };
    paks.sort_by_key(key);
    paks
}

/// Файлы `*.pak` одного каталога в порядке монтирования оригинала (см. [`order_paks`]); у 1.8 в каталоге `data` — явный порядок [`order_paks_pc18`]. Файлы `._*` (двойники AppleDouble при копировании с macOS) не паки и пропускаются.
fn paks_in(dir: &Path, game: options::game_kind::GameKind, is_data_dir: bool) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let paks: Vec<(PathBuf, u64)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && !path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("._"))
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("pak"))
        })
        .map(|path| {
            let secs = created_secs(&path);
            (path, secs)
        })
        .collect();
    if is_data_dir && game == options::game_kind::GameKind::PreRemaster18 {
        return order_paks_pc18(paks.into_iter().map(|(path, _)| path).collect());
    }
    order_paks(paks)
}

/// Каталог кэша одного пака: `pak-<имя>-<отпечаток>`, отпечаток — FNV-1a от пути, размера и времени изменения пака. Обновлённый пак получает новый каталог, старые копии не всплывают.
fn pak_cache_tag(pak: &Path) -> String {
    let meta = fs::metadata(pak).ok();
    let size = meta.as_ref().map_or(0, fs::Metadata::len);
    let modified = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let key = format!("{}|{size}|{modified}", pak.display());
    for byte in key.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let stem: String = pak
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("{PAK_TAG_PREFIX}{stem}-{hash:016x}")
}

/// Префикс каталогов кэша по пакам; всё остальное в корне кэша — плоский кэш прежних версий порта.
const PAK_TAG_PREFIX: &str = "pak-";

/// Удаляет плоский кэш прежних версий (каталоги `animations/`, `maps/`… прямо в корне кэша): он отдавал запись по одному имени, без учёта пака.
fn drop_legacy_flat_cache(cache: &Path) {
    let Ok(entries) = fs::read_dir(cache) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(PAK_TAG_PREFIX)
        {
            continue;
        }
        remove_tree_tolerant(&entry.path());
    }
}

/// По одной выполняющейся распаковке на физическую цель кэша установки. После завершения запись убирается в том числе при ошибке.
type Materializations = Mutex<HashMap<PathBuf, Arc<OnceLock<bool>>>>;

/// Тело [`Assets::materialize`] без `Assets`: так же его зовёт фоновое упреждающее чтение ([`Prefetch`]).
/// Второй элемент — распаковал ли файл сам вызывающий.
fn materialize_in(
    system: &mll_fs::System,
    cache_dir: &Path,
    materializations: &Materializations,
    normalized: &str,
    tag: &str,
) -> Option<(PathBuf, bool)> {
    let target = cache_dir.join(tag).join(normalized);
    if target.is_file() {
        return Some((target, false));
    }
    let flight = {
        let mut pending = materializations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(pending.entry(target.clone()).or_default())
    };
    let mut leader = false;
    let mut extracted = false;
    let available = *flight.get_or_init(|| {
        leader = true;
        // Пока регистрировали промах, файл мог появиться (в том числе из другого процесса).
        if target.is_file() {
            return true;
        }
        extracted = extract_pack_entry(system, normalized, &target).is_some();
        extracted
    });
    if leader {
        materializations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&target);
    }
    available.then_some((target, extracted))
}

fn extract_pack_entry(system: &mll_fs::System, normalized: &str, target: &Path) -> Option<()> {
    let bytes = system.read(&mll_fs::FsPath::new(normalized)).ok()?;
    let parent = target.parent()?;
    fs::create_dir_all(parent).ok()?;
    // Имя черновика уникально на ВЫЗОВ, а не на процесс: потоки одного процесса (тесты,
    // загрузка) извлекают тот же файл одновременно, и общий черновик один поток переименовывал,
    // пока другой его ещё писал, — читатель получал обрезанный файл (первый прогон тестов на
    // свежей распаковке 2.05: `gigamarket.grid` «не разбирается»).
    static NEXT_STAGING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let staging = target.with_file_name(format!(
        "{}.part-{}-{}",
        target.file_name()?.to_string_lossy(),
        std::process::id(),
        NEXT_STAGING.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    if fs::write(&staging, &bytes).is_err() {
        let _ = fs::remove_file(&staging);
        return None;
    }
    // Конкурентный извлекатель мог выиграть гонку; в любом случае цель теперь существует.
    if fs::rename(&staging, target).is_err() {
        let _ = fs::remove_file(&staging);
        if !target.is_file() {
            return None;
        }
    }
    Some(())
}

/// Корень кэша материализации: `<base>/.kdrport_cache`, когда корень игры доступен для записи, иначе временный каталог машины (установка только для чтения всё равно получает работающий VFS).
fn cache_root_for(base: &Path) -> PathBuf {
    // `KDR_CACHE_DIR` — отдельный каталог кэша (замеры первой распаковки на чистом кэше, не трогая настоящий); пусто или недоступно — обычный порядок.
    if let Some(custom) = std::env::var_os("KDR_CACHE_DIR").filter(|v| !v.is_empty()) {
        let custom = PathBuf::from(custom);
        if fs::create_dir_all(&custom).is_ok() {
            return custom;
        }
    }
    let preferred = base.join(CACHE_DIR_NAME);
    if fs::create_dir_all(&preferred).is_ok() {
        drop_legacy_flat_cache(&preferred);
        return preferred;
    }
    let fallback = std::env::temp_dir().join("kdr-vfs-cache");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

/// Дисковый оверлей рабочего каталога для [`mll_fs::System`]: [`mll_fs::HddSubFs`], для которого файл НУЛЕВОГО размера не существует, и чтение уходит в паки ниже.
///
/// {ДИЗ sub_4AAE60} (у kdgame и polmis одинаково): файл сначала открывается с диска (`sub_4B6C10` → `fopen(.., "rb")`, `sub_4B6EA0` пишет размер `ftell` в `+0x1C`); `0x4AAF8F cmp dword ptr [eax+0x1C], 0` / `jne 0x4AB005` — непустой файл диска отдаётся, иначе объект удаляется и читается пак (`0x4AAFA2 call sub_4AB030`); нет и в паках — пустой файл (`sub_4B6D40`). Сам `HddSubFs` повторяет `mll_fs.dll` (там пустой файл существует, сверено оракулом), поэтому правило — здесь, а не в `mll_fs`.
struct NonEmptyDisk(mll_fs::HddSubFs);

impl NonEmptyDisk {
    fn has_bytes(&self, path: &mll_fs::FsPath) -> bool {
        self.0.file_size(path).is_some_and(|size| size > 0)
    }
}

impl mll_fs::SubFs for NonEmptyDisk {
    fn file_exists(&self, path: &mll_fs::FsPath) -> bool {
        self.has_bytes(path) || self.0.is_dir(path)
    }
    fn file_size(&self, path: &mll_fs::FsPath) -> Option<u64> {
        self.0.file_size(path).filter(|size| *size > 0)
    }
    fn is_dir(&self, path: &mll_fs::FsPath) -> bool {
        self.0.is_dir(path)
    }
    fn is_readonly(&self, path: &mll_fs::FsPath) -> bool {
        self.0.is_readonly(path)
    }
    fn date(&self, path: &mll_fs::FsPath) -> i64 {
        self.0.date(path)
    }
    fn read(&self, path: &mll_fs::FsPath) -> mll_fs::FsResult<Vec<u8>> {
        self.0.read(path)
    }
    fn write(
        &self,
        path: &mll_fs::FsPath,
        append: bool,
    ) -> mll_fs::FsResult<Box<dyn std::io::Write>> {
        self.0.write(path, append)
    }
    fn make_dir(&self, path: &mll_fs::FsPath) -> mll_fs::FsResult<()> {
        self.0.make_dir(path)
    }
    fn delete_file(&self, path: &mll_fs::FsPath) -> mll_fs::FsResult<()> {
        self.0.delete_file(path)
    }
    fn list(&self, dir: &mll_fs::FsPath) -> Vec<String> {
        self.0.list(dir)
    }
    fn disk_path(&self) -> String {
        self.0.disk_path()
    }
    fn system_readonly(&self) -> bool {
        self.0.system_readonly()
    }
}

/// Индексирует каждый настоящий НЕПУСТОЙ файл под `root` (рекурсивно) как дисковый источник, ПЕРЕЗАПИСЫВАЯ разрешение того же имени из паков: оверлей рабочего каталога побеждает. Файл нулевого размера пропускается — у оригинала он не перекрывает пак ([`NonEmptyDisk`]). Пропускаются также: симлинки (распакованная фикстура не должна выйти за корень или зациклиться), артефакты копирования macOS (`._*`, `.DS_Store` — оригинал читает паки, не каталоги, и их не видит), девелоперская распаковка `Data_unpacked` и собственный кэш материализации порта.
fn walk_disk_root(base: &Path, root: &Path, index: &mut HashMap<String, Source>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("._") || name == ".DS_Store" {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            // Не источник VFS оригинала и не то, что должен видеть движок.
            if root == base
                && (name == UNPACKED_DIR_NAME
                    || name == CACHE_DIR_NAME
                    || name == UPDATE_DIR_NAME
                    || name == HD_DIR_NAME
                    || name == super::convert_pc18::CONVERTED_DIR_NAME)
            {
                continue;
            }
            walk_disk_root(base, &path, index);
        } else if file_type.is_file() {
            // Пустой файл диска не перекрывает пак ([`NonEmptyDisk`]).
            if entry.metadata().is_ok_and(|meta| meta.len() == 0) {
                continue;
            }
            let Ok(relative) = path.strip_prefix(base) else {
                continue;
            };
            let Some(relative) = relative.to_str() else {
                continue;
            };
            index.insert(normalize_logical(relative), Source::Disk(path));
        }
    }
}

/// Делит нормализованный логический путь на `(stem, расширение)`: stem сохраняет префикс каталога, расширение — суффикс после последней `.` имени файла (уже в нижнем регистре); `None`, когда в имени нет точки.
fn split_stem_extension(logical: &str) -> (&str, Option<&str>) {
    let file_start = logical.rfind('/').map_or(0, |index| index + 1);
    let file_name = &logical[file_start..];
    match file_name.rfind('.') {
        Some(dot) => (&logical[..file_start + dot], Some(&file_name[dot + 1..])),
        None => (logical, None),
    }
}

/// Приводит виндовое написание архива к ключу VFS.
pub(crate) fn normalize_logical(logical: &str) -> String {
    let path = logical.replace('\\', "/");
    let path = path.trim_start_matches('/');
    let path = path.strip_prefix("./").unwrap_or(path);
    path.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod vfs_order_tests {
    use super::*;

    /// Минимальный STORED-образ zip (метод 0, без шифрования), собранный руками, — раскладка, которую принимает `mll_fs` от шипнутых паков, без зависимости-писателя.
    fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write as _;
        fn crc_of(data: &[u8]) -> u32 {
            mll_fs::crc32::crc32(data)
        }
        let mut out = Vec::new();
        let mut central = Vec::new();
        let mut offsets = Vec::new();
        for (name, data) in entries {
            offsets.push(out.len() as u32);
            let crc = crc_of(data);
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&[0, 0]); // version
            out.extend_from_slice(&[0, 0]); // flags
            out.extend_from_slice(&0u16.to_le_bytes()); // method 0
            out.extend_from_slice(&0u16.to_le_bytes()); // time
            out.extend_from_slice(&0u16.to_le_bytes()); // date
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // comp
            out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // uncomp
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.write_all(name.as_bytes()).unwrap();
            out.write_all(data).unwrap();
        }
        for ((name, data), offset) in entries.iter().zip(&offsets) {
            let crc = crc_of(data);
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&[20, 0]); // version made by
            central.extend_from_slice(&[20, 0]); // version needed
            central.extend_from_slice(&[0, 0]); // flags
            central.extend_from_slice(&0u16.to_le_bytes()); // method
            central.extend_from_slice(&0u16.to_le_bytes()); // time
            central.extend_from_slice(&0u16.to_le_bytes()); // date
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra
            central.extend_from_slice(&0u16.to_le_bytes()); // comment
            central.extend_from_slice(&0u16.to_le_bytes()); // disk
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            central.extend_from_slice(&offset.to_le_bytes());
            central.write_all(name.as_bytes()).unwrap();
        }
        let cd_off = out.len() as u32;
        let cd_size = central.len() as u32;
        out.write_all(&central).unwrap();
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes()); // EOCD sig
        out.extend_from_slice(&[0, 0]); // disk
        out.extend_from_slice(&[0, 0]); // cd disk
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out
    }

    struct TempRoot(PathBuf);
    impl TempRoot {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "kdr-vfs-{tag}-{}-{}",
                std::process::id(),
                std::thread::current()
                    .name()
                    .unwrap_or("t")
                    .replace("::", "-") // `:` в имени каталога запрещён на Windows
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(path.join("Data")).unwrap();
            Self(path)
        }
        fn pak(&self, dir: &str, name: &str, entries: &[(&str, &[u8])]) {
            let dir_path = self.0.join(dir);
            std::fs::create_dir_all(&dir_path).unwrap();
            std::fs::write(dir_path.join(name), stored_zip(entries)).unwrap();
        }
        fn file(&self, rel: &str, bytes: &[u8]) {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
    }
    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Весь порядок разрешения оригинала разом: файл рабочего каталога бьёт все паки, пак мода бьёт polmis, polmis бьёт `Data`, имена сворачиваются в нижний регистр.
    #[test]
    fn the_originals_priority_order_disk_mod_polmis_data() {
        let root = TempRoot::new("order");
        root.pak("Data", "d.pak", &[("Scripts/logic/a.txt", b"data\n")]);
        root.pak(
            "polmis",
            "m.pak",
            &[
                ("Scripts/Logic/A.txt", b"polmis\n"),
                ("b.txt", b"polmis-only\n"),
            ],
        );
        root.pak(
            "Mods/mymod",
            "mod.pak",
            &[("scripts/logic/a.txt", b"mod\n")],
        );
        root.file("Mods/mymod/Info.TXT", b"name=\"m\"\n");

        // Без мода: polmis бьёт Data, регистр сворачивается (запрос в верхнем регистре, обратные слэши тоже), имя только из polmis разрешается.
        let plain = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            plain.read_bytes("scripts/logic/a.txt").unwrap(),
            b"polmis\n"
        );
        assert_eq!(
            plain.read_bytes("SCRIPTS\\LOGIC\\A.TXT").unwrap(),
            b"polmis\n"
        );
        assert_eq!(plain.read_bytes("b.txt").unwrap(), b"polmis-only\n");

        // С модом: пак мода бьёт polmis.
        let modded = Assets::with_mod(root.0.clone(), "mymod");
        assert_eq!(modded.read_bytes("scripts/logic/a.txt").unwrap(), b"mod\n");

        // Обычный файл рабочего каталога бьёт паки `Data`/`polmis`, но уступает моду (решение владельца 2026-10-10).
        root.file("Scripts/logic/a.txt", b"disk\n");
        let with_disk = Assets::with_mod(root.0.clone(), "mymod");
        assert_eq!(
            with_disk.read_bytes("scripts/logic/a.txt").unwrap(),
            b"mod\n"
        );
        let plain_disk = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            plain_disk.read_bytes("scripts/logic/a.txt").unwrap(),
            b"disk\n"
        );
        // Дисковый файл, известный только диску, тоже разрешается (оверлей — рабочий каталог).
        root.file("Video/logo.h264", b"stream");
        assert_eq!(with_disk.read_bytes("video/logo.h264").unwrap(), b"stream");
    }

    /// Каталог мода без `info.txt` оригинал не монтирует; имя файла сравнивается без учёта регистра.
    #[test]
    fn a_mod_folder_needs_info_txt_in_any_case() {
        let root = TempRoot::new("modinfo");
        root.pak("Data", "d.pak", &[("a.txt", b"data\n")]);
        root.pak("Mods/nomanifest", "mod.pak", &[("a.txt", b"mod\n")]);
        let without = Assets::with_mod(root.0.clone(), "nomanifest");
        assert_eq!(without.read_bytes("a.txt").unwrap(), b"data\n");
        root.file("Mods/nomanifest/INFO.txt", b"name=\"x\"\n");
        let with = Assets::with_mod(root.0.clone(), "nomanifest");
        assert_eq!(with.read_bytes("a.txt").unwrap(), b"mod\n");
    }

    /// Порядок паков одного каталога: побеждает пак с более поздним временем создания, при равных секундах — первый по имени (sub_4AC820).
    #[test]
    fn packs_of_one_folder_newest_wins_then_first_name() {
        let p = |n: &str| PathBuf::from(format!("d/{n}"));
        // По возрастанию приоритета: последний побеждает.
        let order = order_paks(vec![
            (p("a.pak"), 100),
            (p("b.pak"), 200),
            (p("c.pak"), 100),
            (p("d.pak"), 200),
        ]);
        assert_eq!(order, vec![p("c.pak"), p("a.pak"), p("d.pak"), p("b.pak")]);
    }

    /// 1.8: обновления поверх основных паков и друг друга по номеру, время создания не решает.
    #[test]
    fn preremaster_paks_mount_updates_last_in_number_order() {
        let order = order_paks_pc18(
            [
                "upd1_08.pak",
                "models.pak",
                "UPD1_04.pak",
                "scripts.pak",
                "upd1_06.pak",
                "res.pak",
            ]
            .map(PathBuf::from)
            .to_vec(),
        );
        assert_eq!(
            order,
            [
                "models.pak",
                "res.pak",
                "scripts.pak",
                "UPD1_04.pak",
                "upd1_06.pak",
                "upd1_08.pak"
            ]
            .map(PathBuf::from)
        );
    }

    /// Мод сообщества из поставки: `Mods/vz_grenades` с `info.txt` в нижнем регистре и `mod.pak`, двойник `._mod.pak` пропускается.
    #[test]
    fn vz_grenades_shaped_mod_mounts_over_data() {
        let root = TempRoot::new("vzgren");
        root.pak("Data", "d.pak", &[("scripts/grenade.txt", b"data\n")]);
        root.pak(
            "Mods/vz_grenades",
            "mod.pak",
            &[("scripts/grenade.txt", b"vz\n")],
        );
        root.file("Mods/vz_grenades/._mod.pak", b"\x00\x05\x16\x07junk");
        root.file("Mods/vz_grenades/info.txt", b"name=\"x\"\n");
        let a = Assets::with_mod(root.0.clone(), "vz_grenades");
        assert_eq!(a.read_bytes("scripts/grenade.txt").unwrap(), b"vz\n");
    }

    /// Кэш распакованных записей помнит, из КАКОГО пака запись: файл, извлечённый из `Data` без мода, не подменяет запись мода после его включения (и обратно). Прежде кэш шёл по одному имени: `unit_inv.txt` из `Data` (`grenade_max_bounce 1`) жил в кэше, и мод `vz_grenades` (`0`) не действовал на путях через файл.
    #[test]
    fn the_cache_does_not_serve_a_data_copy_after_the_mod_is_enabled() {
        let root = TempRoot::new("vzcache");
        root.pak("Data", "d.pak", &[("scripts/pol/unit_inv.txt", b"data\n")]);
        root.pak(
            "Mods/vz_grenades",
            "mod.pak",
            &[("scripts/pol/unit_inv.txt", b"vz\n")],
        );
        root.file("Mods/vz_grenades/info.txt", b"name=\"x\"\n");
        let read = |game_mod: &str| {
            let a = Assets::with_mod(root.0.clone(), game_mod);
            fs::read(a.indexed_path("scripts/pol/unit_inv.txt").unwrap()).unwrap()
        };
        assert_eq!(read(""), b"data\n");
        assert_eq!(read("vz_grenades"), b"vz\n");
        assert_eq!(read(""), b"data\n");
    }

    /// Приоритет данных целиком (от сильного к слабому): мод (пак, затем его файлы на диске) > `kdrport_update/` > файлы рабочего каталога > `polmis` > `Data`.
    #[test]
    fn the_data_priority_mod_update_disk_polmis_data() {
        let root = TempRoot::new("prio5");
        root.pak(
            "Data",
            "d.pak",
            &[
                ("x/a.txt", b"data\n"),
                ("x/b.txt", b"data\n"),
                ("x/c.txt", b"data\n"),
                ("x/d.txt", b"data\n"),
                ("x/e.txt", b"data\n"),
            ],
        );
        root.pak(
            "polmis",
            "m.pak",
            &[
                ("x/b.txt", b"polmis\n"),
                ("x/c.txt", b"polmis\n"),
                ("x/d.txt", b"polmis\n"),
                ("x/e.txt", b"polmis\n"),
            ],
        );
        root.file("x/c.txt", b"disk\n");
        root.file("x/d.txt", b"disk\n");
        root.file("x/e.txt", b"disk\n");
        root.file("kdrport_update/common/X/D.txt", b"update\n");
        root.file("kdrport_update/common/x/e.txt", b"update\n");
        root.pak("Mods/mymod", "mod.pak", &[("x/e.txt", b"modpak\n")]);
        root.file("Mods/mymod/info.txt", b"name=\"x\"\n");
        root.file("Mods/mymod/x/f.txt", b"modfile\n");
        root.file("kdrport_update/common/x/f.txt", b"update\n");
        root.file("kdrport_update/common/x/g.txt", b"update-only\n");
        let a = Assets::with_mod(root.0.clone(), "mymod");
        let read = |name: &str| String::from_utf8(a.read_bytes(name).unwrap()).unwrap();
        assert_eq!(read("x/a.txt"), "data\n");
        assert_eq!(read("x/b.txt"), "polmis\n", "polmis > Data");
        assert_eq!(read("x/c.txt"), "disk\n", "disk > polmis");
        assert_eq!(read("x/d.txt"), "update\n", "kdrport_update > disk");
        assert_eq!(read("x/e.txt"), "modpak\n", "mod pak > kdrport_update");
        assert_eq!(
            read("x/f.txt"),
            "modfile\n",
            "mod loose file > kdrport_update"
        );
        assert_eq!(read("x/g.txt"), "update-only\n");
        // Без мода: kdrport_update остаётся выше диска.
        let plain = Assets::with_mod(root.0.clone(), "");
        assert_eq!(plain.read_bytes("x/e.txt").unwrap(), b"update\n");
    }

    /// Дополнительный `kdrport_update` (рядом с exe) ниже `<игра>/kdrport_update`, но выше файлов каталога; мод по-прежнему выше всех.
    #[test]
    fn an_extra_update_dir_sits_between_the_game_update_dir_and_the_disk() {
        let root = TempRoot::new("extra");
        let extra = TempRoot::new("extra-exe");
        root.file("x/a.txt", b"disk\n");
        root.file("x/b.txt", b"disk\n");
        extra.file("common/x/a.txt", b"extra\n");
        extra.file("common/x/b.txt", b"extra\n");
        root.file("kdrport_update/common/x/b.txt", b"game-update\n");
        let a = Assets::with_update_dirs(root.0.clone(), "", std::slice::from_ref(&extra.0));
        assert_eq!(a.read_bytes("x/a.txt").unwrap(), b"extra\n");
        assert_eq!(a.read_bytes("x/b.txt").unwrap(), b"game-update\n");
    }

    /// После переноса папок прежних версий (`options::migrate_legacy_layout`, его зовёт запуск игры) правки КДР из старого `kdr_update` лежат в `kdrport_update/kdr` и работают у КДР, а старый кэш удалён.
    #[test]
    fn migrated_legacy_update_dir_keeps_working_and_the_old_cache_is_gone() {
        let root = TempRoot::new("migrate");
        root.file("kdr_update/x/m.txt", b"moved\n");
        root.file(".kdr_vfs_cache/pak-old/a.bin", b"stale");
        root.file("Maps/h_house.mllev", b"L");
        options::migrate_legacy_layout(&root.0);
        let a = Assets::with_mod(root.0.clone(), "");
        assert_eq!(a.game(), options::GameKind::KdrRemaster);
        assert!(!root.0.join("kdr_update").exists());
        assert!(!root.0.join(".kdr_vfs_cache").exists());
        assert_eq!(a.read_bytes("x/m.txt").unwrap(), b"moved\n");
    }

    #[test]
    fn hd_objects_resolve_aliases_and_movies_but_not_missing_objects() {
        let root = TempRoot::new("hd_objects");
        root.file("Maps/h_house.mllev", b"L");
        let hash = "a".repeat(64);
        root.file(&format!("kdrport_hd/kdr/objects/{hash}.tga"), b"hd");
        root.file(&format!("kdrport_hd/kdr/objects/{hash}.mkv"), b"film");
        root.file("kdrport_hd/kdr/hd_manifest.txt", format!(
            "00112233\tp/a.tga\t{hash}\n00112234\tp/b.tga\t{hash}\n00112235\tvideo/a.bik\t{hash}\n00112236\tp/c.tga\t{}\n",
            "b".repeat(64)).as_bytes());
        let a = Assets::with_mod(root.0.clone(), "");
        let path = a.hd_picture("P/A.TGA").unwrap();
        assert_eq!(a.hd_picture("p/b.tga"), Some(path));
        assert_eq!(a.hd_source_crc("p/b.tga"), Some(0x00112234));
        assert_eq!(a.hd_source_crc("video/a.bik"), Some(0x00112235));
        assert_eq!(
            fs::read(a.hd_picture("video/a.mkv").unwrap()).unwrap(),
            b"film"
        );
        assert!(a.hd_picture("p/c.tga").is_none());
        assert!(a.hd_source_crc("p/c.tga").is_none());
        assert!(a.hd_picture(&format!("objects/{hash}.tga")).is_none());
    }

    /// HD-слой: файл ищется по имени игры (регистр и `\\` не важны), `common/` виден всем, каталог чужой игры и служебные `._*` (macOS на exFAT) нет; в общий индекс HD-файл не попадает, оригинал читается как раньше.
    #[test]
    fn hd_pictures_are_found_by_game_and_stay_out_of_the_general_index() {
        let root = TempRoot::new("hd");
        root.file("Maps/h_house.mllev", b"L");
        root.file("Pictures/Interface/Loading/loading_03.tga", b"orig");
        root.file(
            "kdrport_hd/kdr/Pictures/Interface/Loading/loading_03.tga",
            b"hd",
        );
        root.file(
            "kdrport_hd/kdr/Pictures/Interface/Loading/._loading_04.tga",
            b"junk",
        );
        root.file("kdrport_hd/vz/Pictures/Interface/other.tga", b"vz");
        root.file("kdrport_hd/common/Pictures/Interface/c.tga", b"common");
        let a = Assets::with_mod(root.0.clone(), "");
        assert_eq!(a.game(), options::GameKind::KdrRemaster);
        let hd = a
            .hd_picture("pictures\\INTERFACE/loading/Loading_03.tga")
            .expect("hd");
        assert_eq!(std::fs::read(hd).unwrap(), b"hd");
        assert!(a.hd_picture("Pictures/Interface/c.tga").is_some(), "common");
        assert!(
            a.hd_picture("Pictures/Interface/other.tga").is_none(),
            "чужая игра"
        );
        assert!(
            a.hd_picture("Pictures/Interface/Loading/._loading_04.tga")
                .is_none(),
            "служебный файл macOS"
        );
        assert_eq!(
            a.read_bytes("pictures/interface/loading/loading_03.tga")
                .unwrap(),
            b"orig",
            "общий индекс отдаёт оригинал"
        );
        assert_eq!(
            std::fs::read(a.asset("Pictures/Interface/Loading/loading_03.tga")).unwrap(),
            b"orig"
        );
    }

    /// Поставочный корень (`extra_update`): HD лежит рядом с его `kdrport_update`; каталог игры сильнее.
    #[test]
    fn hd_pictures_honour_the_shipped_root_and_the_game_dir_wins() {
        let root = TempRoot::new("hd-extra");
        root.file("Maps/h_house.mllev", b"L");
        let extra = TempRoot::new("hd-extra-root");
        extra.file("kdrport_hd/kdr/p/a.tga", b"shipped");
        extra.file("kdrport_hd/kdr/p/b.tga", b"shipped");
        root.file("kdrport_hd/kdr/p/b.tga", b"game");
        let update = extra.0.join("kdrport_update");
        let a = Assets::with_update_dirs(root.0.clone(), "", std::slice::from_ref(&update));
        assert_eq!(
            std::fs::read(a.hd_picture("p/a.tga").unwrap()).unwrap(),
            b"shipped"
        );
        assert_eq!(
            std::fs::read(a.hd_picture("p/b.tga").unwrap()).unwrap(),
            b"game"
        );
    }

    /// Из `kdrport_update` подключаются `common/` и каталог СВОЕЙ игры; чужой каталог и файлы прямо в корне (раскладка до разделения) не видны. Своя игра сильнее `common/`.
    #[test]
    fn only_common_and_the_own_game_update_dirs_are_read() {
        let kdr = TempRoot::new("upd-kdr");
        kdr.file("Maps/h_house.mllev", b"L");
        let vz = TempRoot::new("upd-vz");
        vz.file("Maps/pd_5floor.mllev", b"L");
        vz.file("PoLmis/readme.txt", b"r");
        for root in [&kdr, &vz] {
            root.file("kdrport_update/Scripts/acts/__sys.act", b"flat\n");
            root.file("kdrport_update/common/x/c.txt", b"common\n");
            root.file("kdrport_update/common/x/k.txt", b"common\n");
            root.file("kdrport_update/kdr/x/k.txt", b"kdr\n");
            root.file("kdrport_update/vz/x/v.txt", b"vz\n");
        }
        let a = Assets::with_mod(kdr.0.clone(), "");
        assert_eq!(a.game(), options::GameKind::KdrRemaster);
        assert_eq!(a.read_bytes("x/c.txt").unwrap(), b"common\n");
        assert_eq!(
            a.read_bytes("x/k.txt").unwrap(),
            b"kdr\n",
            "своя игра > common"
        );
        assert!(a.read_bytes("x/v.txt").is_none(), "каталог ВЗ не виден КДР");
        assert!(
            a.read_bytes("scripts/acts/__sys.act").is_none(),
            "корень не читается"
        );
        let b = Assets::with_mod(vz.0.clone(), "");
        assert_eq!(b.game(), options::GameKind::PowerOfLaw);
        assert_eq!(
            b.read_bytes("x/k.txt").unwrap(),
            b"common\n",
            "правки КДР не видны ВЗ"
        );
        assert_eq!(b.read_bytes("x/v.txt").unwrap(), b"vz\n");
        assert!(b.read_bytes("scripts/acts/__sys.act").is_none());
    }

    /// Порядок слоёв: корни поставки, затем `<игра>/kdrport_update`; в каждом — `common`, затем каталог игры.
    #[test]
    fn update_layers_order_roots_then_game_subdirs() {
        let layers = update_layers(
            &[PathBuf::from("/exe/kdrport_update")],
            Path::new("/g"),
            options::GameKind::KdrRemaster,
        );
        assert_eq!(
            layers,
            [
                "/exe/kdrport_update/common",
                "/exe/kdrport_update/kdr",
                "/g/kdrport_update/common",
                "/g/kdrport_update/kdr",
            ]
            .map(PathBuf::from)
        );
    }

    /// HD-слой: поставка (слабый) < папка пользователя < `<игра>/kdrport_hd` (сильный); в каждом — `common`, затем каталог игры.
    #[test]
    fn hd_layers_order_supply_then_user_then_game() {
        let layers = hd_layers(
            &[PathBuf::from("/exe/kdrport_update")],
            Some(PathBuf::from("/user/hd/g-1")),
            Path::new("/g"),
            options::GameKind::PowerOfLaw,
        );
        assert_eq!(
            layers,
            [
                "/exe/kdrport_hd/common",
                "/exe/kdrport_hd/vz",
                "/user/hd/g-1/common",
                "/user/hd/g-1/vz",
                "/g/kdrport_hd/common",
                "/g/kdrport_hd/vz",
            ]
            .map(PathBuf::from)
        );
        assert_eq!(
            hd_roots(&[], None, Path::new("/g")),
            [PathBuf::from("/g/kdrport_hd")]
        );
    }

    /// Внутри пакета macOS добавочные файлы лежат в `Contents/Resources/kdrport_update`; рядом с программой и выше — как раньше.
    #[test]
    fn update_dirs_include_the_mac_bundle_resources() {
        let exe = Path::new("/Apps/KDRPort.app/Contents/MacOS/kdrport");
        let found = update_dir_candidates(exe);
        assert_eq!(
            found,
            vec![
                PathBuf::from("/Apps/KDRPort.app/Contents/MacOS/kdrport_update"),
                PathBuf::from("/Apps/KDRPort.app/Contents/Resources/kdrport_update"),
                PathBuf::from("/Apps/KDRPort.app/Contents/kdrport_update"),
                PathBuf::from("/Apps/KDRPort.app/kdrport_update"),
                PathBuf::from("/Apps/kdrport_update"),
            ]
        );
        let plain = update_dir_candidates(Path::new("/g/KDRPort/kdrport"));
        assert_eq!(plain[0], PathBuf::from("/g/KDRPort/kdrport_update"));
        assert!(!plain
            .iter()
            .any(|dir| dir.ends_with("Resources/kdrport_update")));
    }

    /// Путевой API обслуживает байты ПАКА: проиндексированная запись материализуется в кэш один раз, все следующие вызывающие читают тот же файл.
    #[test]
    fn path_shaped_reads_serve_pack_bytes_through_the_cache() {
        let root = TempRoot::new("cache");
        root.pak("Data", "d.pak", &[("maps/house.mllev", b"LEVELBYTES")]);
        let assets = Assets::with_mod(root.0.clone(), "");

        let path = assets.asset("maps/house.mllev");
        assert!(
            path.starts_with(root.0.join(CACHE_DIR_NAME)),
            "a pack entry materializes under the cache root, got {}",
            path.display()
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"LEVELBYTES");
        // Второй вызов: тот же путь, без повторного извлечения (файл просто есть).
        assert_eq!(assets.asset("maps/house.mllev"), path);
        assert_eq!(
            assets.read_bytes("maps/house.mllev").unwrap(),
            b"LEVELBYTES"
        );
        // Дисковое имя сохраняет настоящий путь, а не копию в кэше.
        root.file("pictures/interface/button.tga", b"TGA");
        let with_disk_file = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            with_disk_file.asset("pictures/interface/Button.TGA"),
            root.0.join("pictures/interface/button.tga")
        );
        // Промах всё равно отвечает формой рабочего каталога и читается как отсутствующий.
        assert!(assets.asset("sounds/none.wav") == root.0.join("sounds/none.wav"));
        assert!(assets.read_bytes("does/not/exist.txt").is_none());
    }

    #[test]
    fn concurrent_materialization_reads_the_pack_once() {
        let root = TempRoot::new("concurrent-cache");
        let payload = vec![0x5a; 4 * 1024 * 1024];
        let name = "maps/house.mllev";
        root.pak("Data", "d.pak", &[(name, &payload)]);
        let assets = Assets::with_mod(root.0.clone(), "");
        let Source::Vfs(tag) = &assets.index[name] else {
            panic!("expected a pack entry");
        };
        let cache_dir = root.0.join("cold-cache");
        let start = std::sync::Barrier::new(8);
        let extracted = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..8)
                .map(|_| {
                    // Like Prefetch, these readers hold clones of the same mounted system.
                    let system = assets.system.clone();
                    let materializations = Arc::clone(&assets.materializations);
                    let (start, cache_dir) = (&start, &cache_dir);
                    scope.spawn(move || {
                        start.wait();
                        let (path, extracted) =
                            materialize_in(&system, cache_dir, &materializations, name, tag)
                                .unwrap();
                        assert_eq!(path, cache_dir.join(tag.as_ref()).join(name));
                        usize::from(extracted)
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| worker.join().unwrap())
                .sum::<usize>()
        });
        assert_eq!(
            std::fs::read(cache_dir.join(tag.as_ref()).join(name)).unwrap(),
            payload
        );
        assert_eq!(
            extracted, 1,
            "{extracted} competing reads of the same pack entry"
        );
    }

    #[test]
    fn failed_materialization_can_be_retried() {
        let root = TempRoot::new("cache-retry");
        let name = "maps/house.mllev";
        root.pak("Data", "d.pak", &[(name, b"LEVELBYTES")]);
        let assets = Assets::with_mod(root.0.clone(), "");
        let Source::Vfs(tag) = &assets.index[name] else {
            panic!("expected a pack entry");
        };
        let cache_dir = root.0.join("cold-cache");
        let target = cache_dir.join(tag.as_ref()).join(name);
        std::fs::create_dir_all(&target).unwrap();
        assert!(materialize_in(
            &assets.system,
            &cache_dir,
            &assets.materializations,
            name,
            tag
        )
        .is_none());
        std::fs::remove_dir(&target).unwrap();
        assert_eq!(
            materialize_in(
                &assets.system,
                &cache_dir,
                &assets.materializations,
                name,
                tag
            ),
            Some((target, true))
        );
    }

    /// Скан скриптов звука и перечисление каталога идут по VFS: содержимое паков перечисляется (в нижнем регистре), каталог кэша в листинг не протекает.
    #[test]
    fn listings_and_sound_scripts_run_over_the_vfs() {
        let root = TempRoot::new("list");
        root.pak(
            "Data",
            "d.pak",
            &[
                ("Scripts/Sound/character.seng", b"[character]\n"),
                ("Scripts/Sound/effects.seng", b"[effects]\n"),
                ("Scripts/logic/other.txt", b"x"),
            ],
        );
        root.file("Scripts/Sound/extra.seng", b"[extra]\n");
        let assets = Assets::with_mod(root.0.clone(), "");

        let scripts = assets.sound_scripts();
        let names: Vec<&str> = scripts.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            names,
            [
                "scripts/sound/character.seng",
                "scripts/sound/effects.seng",
                "scripts/sound/extra.seng",
            ]
        );
        assert_eq!(scripts[2].1, "[extra]\n");

        let listing = assets.list_directory("Scripts/Sound");
        assert_eq!(
            listing,
            vec![
                "scripts/sound/character.seng",
                "scripts/sound/effects.seng",
                "scripts/sound/extra.seng",
            ]
        );
        // Листинг корня рабочего каталога не предлагает ни собственного кэша порта, ни девелоперской распаковки ремастера.
        assert!(!assets
            .list_directory("")
            .contains(&CACHE_DIR_NAME.to_owned()));
        assert!(!assets
            .list_directory("")
            .contains(&"data_unpacked".to_owned()));
    }

    /// macOS при любом копировании кладёт AppleDouble-форки (`._*`) и `.DS_Store`: мусор копирования, не данные игры; оригинал их не видит (читает паки, рабочий каталог — как есть), и disk-индекс порта обязан так же, иначе листинги (`sound_scripts`, `list_directory`, листинг актов `pol/runtime.rs`) получают фантомные записи.
    #[test]
    fn the_disk_overlay_skips_appledouble_and_finder_files() {
        let root = TempRoot::new("appledouble");
        root.file("Scripts/Logic/start.txt", b"real data");
        root.file("Scripts/Logic/._start.txt", b"resource fork");
        root.file("Scripts/Logic/._.DS_Store", b"nested fork");
        root.file(".DS_Store", b"finder");

        let assets = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            assets.read_bytes("scripts/logic/start.txt").unwrap(),
            b"real data"
        );
        // Защита — в том, что ПРЕДЛАГАЕТСЯ движку: листинги остаются чистыми...
        assert_eq!(
            assets.list_directory("Scripts/Logic"),
            vec!["scripts/logic/start.txt"]
        );
        assert!(!assets
            .list_directory("")
            .iter()
            .any(|name| { name == ".ds_store" || name.starts_with("._") || name.contains("/._") }));
        // (Путевой поиск явно названного форка падает в форму промаха рабочего каталога, как до переключения на VFS: движок его не спрашивает, важна защита листинга выше.)
    }

    /// {ДИЗ sub_4AAE60 0x4AAF8F}: файл диска нулевого размера оригинал не отдаёт, а читает пак. Пустой файл не перекрывает пак ни в байтовом чтении, ни в путевом, ни в звуковом источнике, ни когда его подложили после построения индекса; непустой — перекрывает, как прежде.
    #[test]
    fn an_empty_disk_file_does_not_shadow_the_pack() {
        let root = TempRoot::new("emptydisk");
        root.pak(
            "Data",
            "d.pak",
            &[
                ("Scripts/levels.txt", b"pack levels\n"),
                ("Scripts/late.txt", b"pack late\n"),
                ("Scripts/full.txt", b"pack full\n"),
            ],
        );
        root.file("Scripts/levels.txt", b"");
        root.file("Scripts/full.txt", b"disk full\n");
        root.file("Scripts/only_disk.txt", b"");

        let assets = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            assets.read_bytes("scripts/levels.txt").unwrap(),
            b"pack levels\n"
        );
        assert_eq!(
            fs::read(assets.asset("Scripts/levels.txt")).unwrap(),
            b"pack levels\n"
        );
        assert_eq!(
            assets.file_source().read("scripts/levels.txt").unwrap(),
            b"pack levels\n"
        );
        assert_eq!(
            assets.read_bytes("scripts/full.txt").unwrap(),
            b"disk full\n"
        );
        // Подложенный после обхода пустой файл тоже не бьёт пак (верхний слой `System`).
        root.file("Scripts/late.txt", b"");
        assert_eq!(
            assets.read_bytes("scripts/late.txt").unwrap(),
            b"pack late\n"
        );
        // Пустой файл, которого нет в паках: оригинал отдаёт пустой файл (`sub_4B6D40`).
        assert_eq!(
            assets
                .read_bytes("scripts/only_disk.txt")
                .unwrap_or_default(),
            b""
        );
    }

    /// `Data_unpacked` — не источник: даже лежащая в нём одноимённая копия не перекрывает пак для ИГРОВОГО логического имени (замок против соблазна «вернуть оверлей ради тестов»). Сам каталог под своим именем `data_unpacked/...` диску виден — как оригиналу: это настоящий подкаталог рабочего каталога.
    #[test]
    fn data_unpacked_is_not_a_source() {
        let root = TempRoot::new("nounpack");
        root.pak("Data", "d.pak", &[("scripts/logic/a.txt", b"pack\n")]);
        root.file(
            "Data_unpacked/kdr_scripts/Scripts/logic/a.txt",
            b"unpacked\n",
        );

        let assets = Assets::with_mod(root.0.clone(), "");
        assert_eq!(
            assets.read_bytes("scripts/logic/a.txt").unwrap(),
            b"pack\n",
            "the unpacked copy lives under its own prefix and never shadows the pack"
        );
        // ...и девелоперская распаковка нигде не ПРЕДЛАГАЕТСЯ: ни в листинге, ни при разрешении пути.
        assert!(assets.asset("scripts/logic/a.txt").is_file());
        assert!(assets
            .list_directory("scripts/logic")
            .iter()
            .all(|name| !name.starts_with("data_unpacked")));
    }
}
