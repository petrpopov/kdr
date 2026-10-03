//! Общий фильтр «ШИПНУТЫЙ корпус» для корпусных тестов `kdgame`.
//!
//! Все корпусные гейты этого крейта меряют ПОСТАВКУ игры золотыми числами: 32 карты `.mllev`,
//! 31 грид `.grid`, 31 таблица спавна, 58 строк `levels.txt`, 45 файлов `.shader`, 912 тел на
//! всём корпусе. Числа сняты независимым счётом по шипнутым файлам — они и есть предмет теста,
//! поэтому ПРАВИТЬ ИХ НЕЛЬЗЯ: заменить 912 на «сколько получилось» = выбросить сам тест.
//!
//! Но каталог с данными — рабочий каталог живого человека, и в нём лежит не только поставка:
//!
//! * **песочницы разработчика.** Уровень `h_sandbox` собран копированием `h_house`
//!   (`h_sandbox.mllev`, `h_sandbox.grid`, `h_sandbox.shader`, `Scripts/Spawn/h_sandbox.txt`
//!   плюс строка в `Scripts/levels.txt`) и нужен для ручного теста — он ОСТАЁТСЯ на месте.
//!   Без фильтра он добавляет к корпусу 1 карту, 1 грид, 1 таблицу спавна, 1 шейдер, 1 строку
//!   `levels.txt` и 11 тел, и роняет ~14 тестовых бинарей на расхождении с золотыми числами.
//! * **метаданные macOS.** При копировании на не-HFS том Finder кладёт рядом с каждым файлом
//!   AppleDouble-двойник `._<имя>`. Это вообще не файл игры: `._h_sandbox.mllev` не парсится
//!   как уровень, `._x.grid` — как грид, а перечисление каталога считает их наравне с
//!   настоящими. Они появляются и исчезают сами, поэтому фильтруются ВСЕГДА и безусловно.
//!
//! Фильтр живёт ТОЛЬКО в тестах. Движок обязан уметь грузить `h_sandbox` — в этом весь смысл
//! песочницы, — поэтому в `crates/kdgame/src/` ничего подобного нет и быть не должно.

#![allow(dead_code)]

use kdgame::logic::grid::Grid;
use kdgame::logic::levels::LevelTable;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 31 грид на 32 карты: у `suburbia_night` есть `.mllev`, но нет `.grid` — ровно как нет и
/// строки в `levels.txt`.
pub const SHIPPED_GRIDS: usize = 31;

/// Оверлеи VFS в том же порядке, в каком их индексирует [`kdgame::shell::Assets`] — нужны, чтобы
/// найти `Scripts/levels.txt` и его стоковую копию, не поднимая весь индекс ассетов.
const OVERLAY_ROOTS: [&str; 8] = [
    "Data_unpacked/kdr_scripts",
    "Data_unpacked/kdr_maps",
    "Data_unpacked/kdr_textures",
    "Data_unpacked/kdr_pictures",
    "Data_unpacked/kdr_sounds_new",
    "Data_unpacked/kdr_sounds",
    "Data_unpacked/datavz",
    "",
];

/// Страховочный список песочниц — уровни, которых В ПОСТАВКЕ НЕТ: разработчик кладёт их руками
/// для ручного теста и убирать не собирается.
///
/// Это ВТОРОЙ, запасной источник. Основной — честная разность `Scripts/levels.txt` и стоковой
/// копии `Scripts/levels.txt.bak` (см. [`non_shipped_levels`]); список нужен ровно на случай,
/// когда `.bak` рядом не оказалось. Ни одно имя отсюда не ОБЯЗАНО существовать: фильтр по
/// отсутствующему имени — пустая операция, поэтому корпус без песочницы проходит те же тесты с
/// теми же числами.
pub const KNOWN_SANDBOX_LEVELS: &[&str] = &["h_sandbox"];

#[allow(unused_imports)]
pub use super::paths::{game_dir, models_dir};

/// AppleDouble-двойник macOS: имя файла начинается на `._`.
///
/// Если не отфильтровать — перечисление каталога вернёт `._h_sandbox.mllev` наравне с картами,
/// парсер уровня на нём падает («не парсится уровень»), а счётчики корпуса удваиваются. Игре
/// эти файлы неизвестны: движок ходит через индекс ассетов и просто их не запрашивает.
pub fn is_apple_double(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("._"))
}

/// Имена уровней, которых НЕТ в шипнутой поставке (в нижнем регистре).
///
/// Честный источник — разность двух таблиц: живой `Scripts/levels.txt` минус стоковая копия
/// `Scripts/levels.txt.bak`, лежащая рядом. Всё, что появилось в живой таблице сверх стоковой,
/// добавил разработчик руками — сейчас это ровно `h_sandbox`. Разность считается ТЕМ ЖЕ
/// парсером ([`LevelTable::parse`]), которым таблицу читает игра, а не отдельным грепом.
///
/// Обе таблицы читаются «мягко»: нет `.bak` (чистая установка) — разность просто пуста, и в
/// дело идёт запасной [`KNOWN_SANDBOX_LEVELS`]. Нет ни одной песочницы — множество пусто,
/// фильтры вырождаются в тождество, золотые числа сходятся сами.
pub fn non_shipped_levels() -> &'static BTreeSet<String> {
    static CACHE: OnceLock<BTreeSet<String>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let mut excluded: BTreeSet<String> = KNOWN_SANDBOX_LEVELS
            .iter()
            .map(|name| name.to_ascii_lowercase())
            .collect();
        // Без установки (слой без данных) работает один запасной список.
        let base = super::paths::try_game_dir();
        if let Some((live, stock)) = base.as_deref().and_then(|base| {
            Some((
                level_table_names(base, "Scripts/levels.txt")?,
                level_table_names(base, "Scripts/levels.txt.bak")?,
            ))
        }) {
            excluded.extend(live.difference(&stock).cloned());
        }
        excluded
    })
}

/// Имена уровней одной таблицы `levels.txt`-формата, найденной по оверлеям, в нижнем регистре.
pub fn level_table_names(base: &Path, relative: &str) -> Option<BTreeSet<String>> {
    let path = OVERLAY_ROOTS
        .iter()
        .map(|root| base.join(root).join(relative))
        .find(|candidate| candidate.is_file())?;
    let bytes = std::fs::read(path).ok()?;
    let table = LevelTable::parse(&bytes).ok()?;
    Some(
        table
            .levels
            .iter()
            .map(|level| level.name.to_ascii_lowercase())
            .collect(),
    )
}

/// Входит ли уровень в шипнутую поставку. Сравнение регистронезависимое: два грида шипятся как
/// `Cityhall.grid`/`Freezone.grid`, а таблицы называют их со строчной.
pub fn is_shipped_level(name: &str) -> bool {
    !non_shipped_levels().contains(&name.to_ascii_lowercase())
}

/// Оба фильтра разом для файла, названного по уровню (`<уровень>.mllev`, `.grid`, `.shader`,
/// `Spawn/<уровень>.txt`): выбрасывает AppleDouble-мусор и файлы не-шипнутых уровней.
pub fn is_shipped_path(path: &Path) -> bool {
    if is_apple_double(path) {
        return false;
    }
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_none_or(is_shipped_level)
}

/// Отсортированный список файлов каталога с данным расширением, уже очищенный
/// [`is_shipped_path`] — замена россыпи одинаковых `read_dir(...).filter(extension)` по
/// корпусным тестам.
pub fn shipped_files(directory: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|found| found.eq_ignore_ascii_case(extension))
                && is_shipped_path(path)
        })
        .collect();
    files.sort();
    files
}

/// Имена (file stem) шипнутых файлов каталога с данным расширением, отсортированные.
pub fn shipped_stems(directory: &Path, extension: &str) -> Vec<String> {
    shipped_files(directory, extension)
        .into_iter()
        .filter_map(|path| path.file_stem()?.to_str().map(str::to_owned))
        .collect()
}

/// Выбрасывает из разобранной `levels.txt` строки не-шипнутых уровней.
///
/// Строка песочницы попадает в таблицу так же, как её файлы попадают в перечисление каталога, и
/// ломает золотое «58 строк» ровно тем же способом. Фильтровать надо ИМЕННО здесь, а не в
/// [`LevelTable::parse`]: игра обязана видеть `h_sandbox` в таблице, иначе песочница не грузится.
pub fn retain_shipped_levels(table: &mut LevelTable) {
    table.levels.retain(|level| is_shipped_level(&level.name));
}

/// Все шипнутые гриды корпуса, разобранные, в порядке имён файлов.
///
/// Тихо пропускается (пустой вектор), когда том с данными не подключён — общая договорённость
/// корпусных гейтов этого крейта.
pub fn grids() -> Vec<(String, Grid)> {
    let directory = models_dir();
    if !directory.is_dir() {
        eprintln!(
            "skip: KDR grid corpus unavailable ({})",
            directory.display()
        );
        return Vec::new();
    }
    shipped_files(&directory, "grid")
        .into_iter()
        .map(|path| {
            let level = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_owned();
            let bytes = std::fs::read(&path).expect("read grid");
            let grid = Grid::parse(&level, &bytes)
                .unwrap_or_else(|error| panic!("{level}.grid must parse: {error}"));
            (level, grid)
        })
        .collect()
}
