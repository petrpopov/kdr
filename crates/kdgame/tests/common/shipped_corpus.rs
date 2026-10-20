//! Общий фильтр «ШИПНУТЫЙ корпус» для корпусных тестов `kdgame`. Они меряют ПОСТАВКУ золотыми
//! числами (32 карты `.mllev`, 31 грид, 31 таблица спавна, 58 строк `levels.txt`, 45 `.shader`, 912
//! тел), снятыми независимым счётом: править их нельзя (заменить 912 на «сколько получилось» =
//! выбросить тест). Рабочий каталог данных живой, и фильтр убирает чужое: песочницу разработчика
//! `h_sandbox` (`.mllev`/`.grid`/`.shader`, `Scripts/Spawn/h_sandbox.txt`, строка в `levels.txt` —
//! копия `h_house`; добавляла бы карту, грид, таблицу, шейдер, строку и 11 тел) и
//! AppleDouble-двойники macOS `._<имя>` (не файлы игры, но перечисление их считает). Фильтр —
//! ТОЛЬКО в тестах: движок обязан грузить `h_sandbox`, в `crates/kdgame/src/` ничего подобного быть
//! не должно.

#![allow(dead_code)]

use kdgame::logic::grid::Grid;
use kdgame::logic::levels::LevelTable;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 31 грид на 32 карты: у `suburbia_night` есть `.mllev`, но нет `.grid` — ровно как нет и
/// строки в `levels.txt`.
pub const SHIPPED_GRIDS: usize = 31;

/// Оверлеи VFS в том же порядке, в каком их индексирует [`kdgame::data::Assets`] — нужны, чтобы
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

/// Страховочный список песочниц — уровней, которых В ПОСТАВКЕ НЕТ (разработчик кладёт их руками).
/// Запасной источник: основной — разность `Scripts/levels.txt` и `levels.txt.bak`
/// ([`non_shipped_levels`]); список нужен, когда `.bak` нет. Имя отсюда не ОБЯЗАНО существовать:
/// фильтр по отсутствующему имени пуст.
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

/// Файл данных с расширением `extension` (без учёта регистра), не AppleDouble-двойник `._*`:
/// macOS создаёт их рядом с каждым файлом на exFAT-диске (13 934 штуки в распаковке 2.05), и
/// обход каталога, который их не выбрасывает, считает и читает мусор.
pub fn is_data_file(path: impl AsRef<Path>, extension: &str) -> bool {
    let path = path.as_ref();
    !is_apple_double(path)
        && path
            .extension()
            .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

/// Имена уровней, которых НЕТ в шипнутой поставке (в нижнем регистре): разность живой
/// `Scripts/levels.txt` и стоковой `levels.txt.bak` рядом, посчитанная ТЕМ ЖЕ парсером
/// ([`LevelTable::parse`]), что и в игре. Сейчас это ровно `h_sandbox`. Нет `.bak` — разность пуста
/// и в дело идёт [`KNOWN_SANDBOX_LEVELS`]; нет песочниц — фильтры вырождаются в тождество.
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

/// Выбрасывает из `levels.txt` строки не-шипнутых уровней. Фильтровать надо ИМЕННО здесь, а не в
/// [`LevelTable::parse`]: игра обязана видеть `h_sandbox` в таблице, иначе песочница не грузится.
pub fn retain_shipped_levels(table: &mut LevelTable) {
    table.levels.retain(|level| is_shipped_level(&level.name));
}

/// Все шипнутые гриды корпуса, разобранные, в порядке имён файлов. Нет каталога гридов —
/// падение: тесты гридов идут только в слоях с данными игры.
pub fn grids() -> Vec<(String, Grid)> {
    let directory = models_dir();
    assert!(
        directory.is_dir(),
        "нет каталога гридов {} (KDR_MODELS или Data_unpacked/kdr_maps/Models установки)",
        directory.display()
    );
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

/// Все файлы данных с расширением `extension` под `root` (рекурсивно, без служебных копий
/// macOS — [`is_data_file`]); нечитаемый каталог пропускается.
pub fn find_data_files(root: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            find_data_files(&path, extension, out);
        } else if is_data_file(&path, extension) {
            out.push(path);
        }
    }
}

/// Все `.skin` под `root` ([`find_data_files`]).
pub fn find_skin_files(root: &Path, out: &mut Vec<PathBuf>) {
    find_data_files(root, "skin", out);
}

/// Все `.skel` под `root` ([`find_data_files`]).
pub fn find_skel_files(root: &Path, out: &mut Vec<PathBuf>) {
    find_data_files(root, "skel", out);
}
