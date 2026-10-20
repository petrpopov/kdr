//! Переводчик данных доремастера 1.8 в формат ремастера (этапы 5–6 `multi-game.md`, задание —
//! `docs/preremaster-convert-spec.md`).
//!
//! При старте на игре [`GameKind::PreRemaster18`](options::game_kind::GameKind) [`ensure`] читает
//! старые таблицы через VFS (паки `upd1_*` уже наложены, правки `kdrport_update/pc18/` и мода —
//! тоже) и пишет файлы формата ремастера в `<игра>/kdrport_converted/` (нельзя писать — в
//! профиль пользователя, [`fallback_root`]). Дальше движок видит обычные `locale*.txt`,
//! `random_phrases.txt`, `.act`: слой подключается выше паков и файлов игры и ниже
//! `kdrport_update` (`data::vfs`, `docs/data-priority.md`).
//!
//! * Метка [`STAMP_FILE`] — версия переводчика + отпечаток содержимого входов; совпала — перевод
//!   не повторяется. Пишется последней: оборванный перевод повторится.
//! * Вывод детерминирован (порядок строк = порядок входных строк): номера узлов реестра актов
//!   лежат в сейвах, смена вывода ломает сейвы прежней версии — [`CONVERTER_VERSION`] поднимать
//!   только при изменении вывода. Отпечаток пишется в сейв (`SaveHeader::converter`).
//! * Всё выброшенное или поправленное (опечатки наград, неизвестные имена, дубликаты) — строка в
//!   [`LOG_FILE`]; игра не падает: `game.exe` такие места молча пропускает.
//!
//! {ВЫВ ПОРТА}: в оригинале перевода нет — `game.exe` читает эти таблицы сам; переводчик даёт
//! движку ремастера то же поведение данными его формата.

mod names;
mod phrases;
mod quests;
mod scenes;
mod spawn;
mod text;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// Версия вывода переводчика. Поднимать при ЛЮБОМ изменении выходных файлов (сейвы 1.8 держат
/// номера узлов реестра актов).
/// 2 — ячейка `first phrase` = `-` больше не даёт ключа (первая фраза показывается в порте).
/// 3 — строки таблиц сцен (`sscenes/episode*.txt`) все одноразовые (`strigger`): сыгранная сцена
/// вычёркивает свою строку (`sub_5B3990` → `sub_5B2410`).
pub const CONVERTER_VERSION: u32 = 5;

/// Каталог вывода под корнем игры.
pub const CONVERTED_DIR_NAME: &str = "kdrport_converted";

/// Метка: версия + отпечаток входов.
pub const STAMP_FILE: &str = "kdrport_converted.stamp";

/// Журнал выброшенного.
pub const LOG_FILE: &str = "convert.log";

/// Чтение логического пути через VFS.
pub(crate) type Reader<'a> = dyn Fn(&str) -> Option<Vec<u8>> + 'a;

/// Журнал переводчика: строка на случай.
#[derive(Default)]
pub struct Log {
    lines: Vec<String>,
}

impl Log {
    fn note(&mut self, file: &str, message: String) {
        self.lines.push(format!("{file}: {message}"));
    }

    #[must_use]
    pub fn lines(&self) -> &[String] {
        &self.lines
    }
}

/// Таблица 1.8 по логическому пути; нет файла или не разбирается — `None` и строка в журнал.
fn sheet(read: &Reader<'_>, path: &str, log: &mut Log) -> Option<text::Sheet> {
    let Some(bytes) = read(path) else {
        log.note(path, "нет файла".to_owned());
        return None;
    };
    match text::Sheet::parse(path, &bytes) {
        Ok(sheet) => Some(sheet),
        Err(error) => {
            log.note(path, format!("не разбирается: {error}"));
            None
        }
    }
}

/// Строки `locale.txt` (`sys_id`, `text`, `sound`, `description`) без повторов ключей.
#[derive(Default)]
pub(crate) struct LocaleRows {
    rows: Vec<(String, String, String)>,
    seen: HashSet<String>,
}

impl LocaleRows {
    fn add(&mut self, key: &str, text: &str, sound: Option<&str>, log: &mut Log, file: &str) {
        if !self.seen.insert(key.to_ascii_lowercase()) {
            log.note(
                file,
                format!("ключ {key} уже есть в locale.txt — повтор выброшен"),
            );
            return;
        }
        self.rows.push((
            key.to_owned(),
            text.to_owned(),
            sound.unwrap_or("").to_owned(),
        ));
    }

    fn into_bytes(self) -> Vec<u8> {
        let mut out = text::TsvWriter::default();
        out.record(&["sys_id", "text", "sound", "description"]);
        for (key, text, sound) in &self.rows {
            out.record(&[key, text, sound, ""]);
        }
        out.into_bytes()
    }
}

/// Именованные условия «эпизод + набор фаз» (раздел 3.6): в языке актов нет условия «фаза = N» без
/// уровня, есть `context(<уровень>, <фаза>)`; «уровень эпизода E и фаза из S» — `context(L,p) | …`
/// по всем уровням E из `levels.txt`. Это же даёт то, что у `game.exe` выходит само: задания
/// живут только в своём эпизоде.
#[derive(Default)]
pub(crate) struct PhaseConds {
    used: BTreeMap<(usize, Vec<i64>), String>,
}

impl PhaseConds {
    fn name(&mut self, episode: usize, phases: &[i64]) -> String {
        let digits = if phases.iter().all(|p| (0..10).contains(p)) {
            phases.iter().map(i64::to_string).collect::<String>()
        } else {
            phases
                .iter()
                .map(|p| p.to_string().replace('-', "m"))
                .collect::<Vec<_>>()
                .join("_")
        };
        let name = format!("pc18_e{episode}_ph{digits}");
        self.used
            .entry((episode, phases.to_vec()))
            .or_insert_with(|| name.clone());
        name
    }
}

const LEVELS: &str = "scripts/levels.txt";

/// Уровни по эпизодам из `levels.txt` (колонки `level`, `episode`), в порядке файла.
fn levels_by_episode(read: &Reader<'_>, log: &mut Log) -> BTreeMap<usize, Vec<String>> {
    let mut out: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let Some(sheet) = sheet(read, LEVELS, log) else {
        return out;
    };
    let (Some(level_at), Some(episode_at)) = (sheet.col("level"), sheet.col("episode")) else {
        log.note(
            LEVELS,
            "нет колонок level/episode — условия фаз пусты".to_owned(),
        );
        return out;
    };
    for row in &sheet.rows {
        let level = text::Sheet::cell(row, level_at).trim();
        if level.is_empty() {
            continue;
        }
        if !text::is_ident(level) {
            log.note(LEVELS, format!("уровень {level:?} не годится для .act"));
            continue;
        }
        let episode = text::atoi(text::Sheet::cell(row, episode_at));
        if let Ok(episode) = usize::try_from(episode) {
            out.entry(episode).or_default().push(level.to_owned());
        }
    }
    out
}

/// Итог перевода: файлы (логический путь в написании для диска → байты) и журнал.
pub struct Output {
    pub files: Vec<(String, Vec<u8>)>,
    pub log: Log,
}

/// Все входы переводчика (логические пути), в порядке отпечатка.
#[must_use]
pub fn inputs() -> Vec<String> {
    let mut seen = HashSet::new();
    names::inputs()
        .into_iter()
        .map(str::to_owned)
        .chain(phrases::inputs())
        .chain(quests::inputs())
        .chain(scenes::inputs())
        .chain(spawn::inputs().into_iter().map(str::to_owned))
        .filter(|path| seen.insert(path.clone()))
        .collect()
}

/// Перевести всё. Чистая функция входов.
#[must_use]
pub fn convert(read: &Reader<'_>) -> Output {
    let mut log = Log::default();
    let mut files = Vec::new();
    let mut locale = LocaleRows::default();
    let mut phase_conds = PhaseConds::default();

    // Задания: сначала разобрать все файлы — счётчики «идёт» нужны и ссылающимся, и самим.
    let quest_files: Vec<_> = (1..=quests::FILES)
        .filter_map(|file_no| quests::read(read, file_no, &mut log))
        .collect();
    let running = quests::running_counters(&quest_files);
    let mut leaves = Vec::new();
    for file in &quest_files {
        let (act, leave) = quests::emit(file, &running, &mut phase_conds, &mut locale, &mut log);
        files.push((
            format!("Scripts/acts/pc18_quests_{}.act", leave.episode + 1),
            act,
        ));
        leaves.push(leave);
    }
    scenes::ssphrases(read, &mut locale, &mut log);
    let random = phrases::random_phrases(read, &mut locale, &mut log);
    let sscenes = scenes::sscenes(read, &mut phase_conds, &mut log);
    files.push(("Scripts/acts/pc18_sscenes.act".to_owned(), sscenes));
    let levels = levels_by_episode(read, &mut log);
    files.push((
        "Scripts/acts/pc18_common.act".to_owned(),
        common_act(&running, &phase_conds, &levels, &leaves),
    ));
    files.push(("Scripts/pol/locale.txt".to_owned(), locale.into_bytes()));
    files.push((
        "Scripts/pol/locale2.txt".to_owned(),
        names::locale2(read, &mut log),
    ));
    files.push(("Scripts/pol/random_phrases.txt".to_owned(), random));
    for (path, bytes) in spawn::tables(read, &mut log) {
        let disk = path.replacen("scripts/spawn/", "Scripts/spawn/", 1);
        files.push((disk, bytes));
    }
    Output { files, log }
}

/// `pc18_common.act`: счётчики «задание идёт», условия «эпизод + фазы», стирание журнала и снятие
/// временных героев на смене эпизода (раздел 3.7: `sub_57F610` при смене эпизода).
fn common_act(
    running: &BTreeSet<String>,
    phase_conds: &PhaseConds,
    levels: &BTreeMap<usize, Vec<String>>,
    leaves: &[quests::Leave],
) -> Vec<u8> {
    let mut act = String::new();
    act.push_str(
        "// Общее для переведённых заданий 1.8 (kdrport, переводчик 1.8).\r\n\
         // pc18_run_<задание> = 1, пока задание идёт (game.exe: состояние 1 ровно).\r\n",
    );
    for quest in running {
        let _ = write!(act, "counter {};\r\n", quests::run_counter(quest));
    }
    act.push_str("\r\n// Эпизод и фаза: уровень эпизода и фаза из набора.\r\n");
    for ((episode, phases), name) in &phase_conds.used {
        let terms: Vec<String> = levels
            .get(episode)
            .into_iter()
            .flatten()
            .flat_map(|level| {
                phases
                    .iter()
                    .map(move |phase| format!("context({level},{phase})"))
            })
            .collect();
        let body = if terms.is_empty() {
            "0".to_owned()
        } else {
            terms.join(" | ")
        };
        let _ = write!(act, "condition {name} = {body};\r\n");
    }
    act.push_str("\r\n// Смена эпизода: записи журнала заданий эпизода стираются, временные герои уходят.\r\n");
    for leave in leaves {
        let next = leave.episode + 1;
        if !leave.records.is_empty() {
            let erase: Vec<String> = leave
                .records
                .iter()
                .map(|rec| format!("eraserec({rec})"))
                .collect();
            let _ = write!(
                act,
                "strigger pc18_leave_e{} = episode({next}) : {}.\r\n",
                leave.episode,
                erase.join(" & ")
            );
        }
        for (quest, hero) in &leave.escorts {
            let _ = write!(
                act,
                "strigger pc18_leave_e{}_{quest}_{hero} = episode({next}) & {} = 1 : remove_hero({hero}).\r\n",
                leave.episode,
                quests::run_counter(quest)
            );
        }
    }
    text::encode(&act)
}

/// FNV-1a 64 над версией и содержимым входов (путь, длина или «нет», байты).
#[must_use]
pub fn fingerprint(read: &Reader<'_>) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(&CONVERTER_VERSION.to_le_bytes());
    for path in inputs() {
        feed(path.as_bytes());
        feed(&[0]);
        match read(&path) {
            Some(bytes) => {
                feed(&(bytes.len() as u64).to_le_bytes());
                feed(&bytes);
            }
            None => feed(&u64::MAX.to_le_bytes()),
        }
    }
    hash
}

/// Текст метки.
fn stamp_text(fingerprint: u64) -> String {
    format!("kdrport_converted\r\nversion\t{CONVERTER_VERSION}\r\ninputs\t{fingerprint:016x}\r\n")
}

/// Отпечаток для сейва и журнала: `<версия>:<отпечаток входов>`.
#[must_use]
pub fn stamp_id(fingerprint: u64) -> String {
    format!("{CONVERTER_VERSION}:{fingerprint:016x}")
}

/// Где лежит перевод.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    /// Корень слоя (внутри — `Scripts/…`).
    pub dir: PathBuf,
    /// [`stamp_id`].
    pub stamp: String,
    /// Перевод выполнен сейчас (`false` — метка совпала).
    pub fresh: bool,
}

/// Запасной корень, если в каталог игры писать нельзя: профиль пользователя порта.
#[must_use]
pub fn fallback_root(fingerprint: u64) -> PathBuf {
    options::paths::profile_config_dir()
        .join(CONVERTED_DIR_NAME)
        .join(format!("{fingerprint:016x}"))
}

/// Перевод для игры под `base`: метка совпала — готовый каталог, иначе перевести и записать.
/// `None` — писать некуда (в журнал); игра пойдёт без слоя.
pub fn ensure(base: &Path, read: &Reader<'_>) -> Option<Converted> {
    let fingerprint = fingerprint(read);
    ensure_in(
        &[base.join(CONVERTED_DIR_NAME), fallback_root(fingerprint)],
        fingerprint,
        read,
    )
}

/// [`ensure`] по списку кандидатов (первый, куда удалось записать, побеждает).
pub fn ensure_in(candidates: &[PathBuf], fingerprint: u64, read: &Reader<'_>) -> Option<Converted> {
    // Проверка метки и запись — одним куском: иначе второй поток (параллельные тесты, повторная
    // сборка `Assets`) видит метку, снятую на время записи, и переводит заново. Второй экземпляр
    // игры исключён замком экземпляра (`shell::instance`).
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = WRITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let stamp = stamp_text(fingerprint);
    let id = stamp_id(fingerprint);
    for dir in candidates {
        if fs::read(dir.join(STAMP_FILE)).is_ok_and(|bytes| bytes == stamp.as_bytes()) {
            return Some(Converted {
                dir: dir.clone(),
                stamp: id,
                fresh: false,
            });
        }
    }
    let output = convert(read);
    for dir in candidates {
        match write_tree(dir, &output, &stamp) {
            Ok(()) => {
                eprintln!(
                    "kdrport convert 1.8: данные переведены в {} ({} файлов, {} строк журнала {LOG_FILE})",
                    dir.display(),
                    output.files.len(),
                    output.log.lines().len()
                );
                return Some(Converted {
                    dir: dir.clone(),
                    stamp: id,
                    fresh: true,
                });
            }
            Err(error) => {
                eprintln!(
                    "kdrport convert 1.8: не записать в {}: {error}",
                    dir.display()
                );
            }
        }
    }
    None
}

/// Записать вывод: сначала снять метку, файлы — через временный рядом и переименование, лишние
/// файлы прежних версий — удалить, журнал, метка последней.
fn write_tree(dir: &Path, output: &Output, stamp: &str) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let stamp_path = dir.join(STAMP_FILE);
    if stamp_path.exists() {
        fs::remove_file(&stamp_path)?;
    }
    let mut written = HashSet::new();
    for (relative, bytes) in &output.files {
        let path = dir.join(relative);
        write_atomic(&path, bytes)?;
        written.insert(path);
    }
    let mut log = String::new();
    for line in output.log.lines() {
        log.push_str(line);
        log.push('\n');
    }
    write_atomic(&dir.join(LOG_FILE), log.as_bytes())?;
    write_atomic(&stamp_path, stamp.as_bytes())?;
    remove_stale(dir, dir, &written);
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let staging = path.with_extension(format!(
        "part-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::write(&staging, bytes)?;
    fs::rename(&staging, path).inspect_err(|_| {
        let _ = fs::remove_file(&staging);
    })
}

/// Удалить под `root/Scripts` файлы, которых нет в выводе (прежняя версия переводчика).
fn remove_stale(base: &Path, root: &Path, keep: &HashSet<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            remove_stale(base, &path, keep);
        } else if let Some(twin) = name.strip_prefix("._") {
            // Двойник AppleDouble (macOS на exFAT/FAT): осиротевший после переименования
            // черновика остаётся мусором.
            if !root.join(twin).exists() {
                let _ = fs::remove_file(&path);
            }
        } else if root != base && !keep.contains(&path) && !is_staging(&path) {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Черновик параллельной записи (другой процесс пишет тот же вывод) — не трогать.
fn is_staging(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.to_string_lossy().starts_with("part-"))
}

#[cfg(test)]
pub(crate) mod tests;
