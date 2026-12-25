//! Список установок игр в папке пользователя KDRPort (`installs.txt`): путь, какая игра в нём
//! лежит ([`crate::game_kind::detect_game`]) и отметка «последняя выбранная».
//!
//! {ДИЗ ПОРТА} (решение владельца 2026-10-13): раньше файл `game_dir.txt` хранил один путь;
//! теперь порт помнит несколько установок (КДР, 2.1, ВЗ, 1.8), а окно настроек и окно выбора папки
//! показывают их списком. Старый `game_dir.txt` читается (его путь становится единственной и
//! последней выбранной установкой) и при первой записи списка удаляется.
//!
//! Формат — по строке на установку, поля через табуляцию:
//! ```text
//! # комментарий
//! *<TAB>kdr<TAB>/Games/ParadiseCrackedRemaster
//! <TAB>vz<TAB>/Games/PowerOfLawMissions
//! ```
//! первое поле — `*` у последней выбранной (иначе пусто), второе — [`GameKind::id`], третье — путь.
//! Строка без табуляций (правка руками) — это просто путь, игра не определена.
//!
//! Недоступная установка (внешний диск не подключён) из списка НЕ убирается: убрать её может
//! только пользователь («Убрать из списка» в окне настроек; файлы игры при этом не трогаются).
use crate::game_kind::GameKind;
use std::path::{Path, PathBuf};

/// Имя файла списка установок в папке пользователя.
pub const INSTALLS_FILE: &str = "installs.txt";

/// Имя прежнего файла с одним путём (читается и переносится в [`INSTALLS_FILE`]).
pub const LEGACY_FILE: &str = "game_dir.txt";

/// Шапка файла (для того, кто откроет его руками).
const HEADER: &str =
    "# KDRPort: установки игр. Поля через табуляцию: «*» у последней выбранной, игра, путь.";

/// Одна установка.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    /// Каталог игры.
    pub path: PathBuf,
    /// Игра, определённая при добавлении или последнем выборе ([`GameKind::Unknown`] — ещё не
    /// определялась: перенесённый путь с отключённого диска).
    pub game: GameKind,
    /// Версия игры по данным ([`crate::game_version::detect_version`]): определяется при
    /// добавлении в список, в файл не пишется. `None` — каталог недоступен или версии в данных нет.
    pub version: Option<String>,
}

impl Install {
    /// Установка с версией, определённой по данным каталога.
    #[must_use]
    pub fn detected(path: &Path, game: GameKind) -> Self {
        Self {
            path: path.to_path_buf(),
            game,
            version: crate::game_version::detect_version(path, game),
        }
    }

    /// Подпись игры для списка: «КДР ремастер 2.05» (без версии — просто игра).
    #[must_use]
    pub fn game_label(&self) -> String {
        match (self.game, &self.version) {
            (GameKind::Unknown, _) => "игра не определена".to_owned(),
            (game, Some(version)) => format!("{} {version}", game.short_title()),
            (game, None) => game.short_title().to_owned(),
        }
    }

    /// Строка для выпадающего списка: «КДР ремастер 2.05 — /путь».
    #[must_use]
    pub fn label(&self) -> String {
        format!("{} — {}", self.game_label(), self.path.display())
    }
}

/// Один и тот же каталог: совпадают части пути (лишний `/` в конце, `.` не мешают) или, если оба
/// пути сейчас доступны, их канонические формы (ссылки, `..`). На Windows — без учёта регистра.
#[must_use]
pub fn same_path(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| -> PathBuf { p.components().collect() };
    let (pa, pb) = (plain(a), plain(b));
    if pa == pb {
        return true;
    }
    if cfg!(windows) && pa.to_string_lossy().to_lowercase() == pb.to_string_lossy().to_lowercase() {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

/// Список установок.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installs {
    items: Vec<Install>,
    /// Номер последней выбранной в `items`.
    last: Option<usize>,
}

impl Installs {
    /// Все установки в порядке добавления.
    #[must_use]
    pub fn items(&self) -> &[Install] {
        &self.items
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Последняя выбранная установка.
    #[must_use]
    pub fn last(&self) -> Option<&Install> {
        self.last.and_then(|index| self.items.get(index))
    }

    /// Номер установки с этим путём ([`same_path`]).
    #[must_use]
    pub fn position(&self, path: &Path) -> Option<usize> {
        self.items
            .iter()
            .position(|item| same_path(&item.path, path))
    }

    /// Установка с этим путём.
    #[must_use]
    pub fn get(&self, path: &Path) -> Option<&Install> {
        self.position(path).map(|index| &self.items[index])
    }

    /// Добавляет установку (тот же каталог второй раз не добавляется: обновляется игра, если она
    /// теперь известна). Возвращает номер установки. «Последнюю выбранную» не меняет.
    pub fn add(&mut self, path: &Path, game: GameKind) -> usize {
        if let Some(index) = self.position(path) {
            if game != GameKind::Unknown && game != self.items[index].game {
                self.items[index] = Install::detected(&self.items[index].path, game);
            }
            return index;
        }
        self.items.push(Install::detected(path, game));
        self.items.len() - 1
    }

    /// [`Self::add`] и отметка «последняя выбранная».
    pub fn select(&mut self, path: &Path, game: GameKind) {
        self.last = Some(self.add(path, game));
    }

    /// Убирает установку из списка (файлы не трогаются). `true` — была в списке.
    pub fn remove(&mut self, path: &Path) -> bool {
        let Some(index) = self.position(path) else {
            return false;
        };
        self.items.remove(index);
        self.last = match self.last {
            Some(last) if last == index => None,
            Some(last) if last > index => Some(last - 1),
            other => other,
        };
        true
    }

    /// Разбор текста [`INSTALLS_FILE`]. Повторы одного каталога сливаются в первый.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut list = Self::default();
        for raw in text.lines() {
            let line = raw.trim_start_matches('\u{feff}').trim_end_matches('\r');
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.splitn(3, '\t').collect();
            let (mark, game, path) = match fields.as_slice() {
                [mark, game, path] => (mark.trim(), GameKind::from_id(game.trim()), *path),
                _ => ("", GameKind::Unknown, line.trim()),
            };
            if path.is_empty() {
                continue;
            }
            let index = list.add(Path::new(path), game);
            if mark == "*" && list.last.is_none() {
                list.last = Some(index);
            }
        }
        list
    }

    /// Текст [`INSTALLS_FILE`].
    #[must_use]
    pub fn render(&self) -> String {
        let mut text = format!("{HEADER}\n");
        for (index, item) in self.items.iter().enumerate() {
            let mark = if self.last == Some(index) { "*" } else { "" };
            text.push_str(&format!(
                "{mark}\t{}\t{}\n",
                item.game.id(),
                item.path.display()
            ));
        }
        text
    }

    /// Читает список из `user_dir`: [`INSTALLS_FILE`], а если его нет — прежний [`LEGACY_FILE`]
    /// (его путь — единственная и последняя выбранная установка; игра определяется, если каталог
    /// сейчас доступен). Ничего нет — пустой список.
    #[must_use]
    pub fn load(user_dir: &Path) -> Self {
        if let Ok(text) = std::fs::read_to_string(user_dir.join(INSTALLS_FILE)) {
            return Self::parse(&text);
        }
        let mut list = Self::default();
        if let Some(path) = read_legacy(user_dir) {
            let game = if path.is_dir() {
                crate::game_kind::detect_game(&path)
            } else {
                GameKind::Unknown
            };
            list.select(&path, game);
        }
        list
    }

    /// Пишет [`INSTALLS_FILE`] (создаёт `user_dir`); прежний [`LEGACY_FILE`] после этого удаляется —
    /// его путь уже в списке.
    ///
    /// # Errors
    /// Ошибка создания папки или записи файла.
    pub fn save(&self, user_dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(user_dir)?;
        crate::port_config::snapshot_legacy(user_dir)?;
        std::fs::write(user_dir.join(INSTALLS_FILE), self.render())?;
        let legacy = user_dir.join(LEGACY_FILE);
        if legacy.is_file() {
            let _ = std::fs::remove_file(legacy);
        }
        Ok(())
    }
}

/// Путь из прежнего [`LEGACY_FILE`]: первая непустая строка.
fn read_legacy(user_dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(user_dir.join(LEGACY_FILE)).ok()?;
    text.lines()
        .map(|line| line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}'))
        .find(|line| !line.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kdrport-installs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Распакованный ремастер: игра узнаётся по `Maps/h_house.mllev`.
    fn make_game(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        std::fs::create_dir_all(dir.join("Maps")).unwrap();
        std::fs::write(dir.join("Maps").join("h_house.mllev"), b"").unwrap();
        dir.to_path_buf()
    }

    #[test]
    fn game_ids_round_trip_and_unknown_ids_are_unknown() {
        for game in GameKind::KNOWN {
            assert_eq!(GameKind::from_id(game.id()), game);
            assert_ne!(game.short_title(), GameKind::Unknown.short_title());
        }
        assert_eq!(GameKind::from_id("unknown"), GameKind::Unknown);
        assert_eq!(GameKind::from_id("будущая"), GameKind::Unknown);
    }

    #[test]
    fn tab_separated_paths_preserve_significant_spaces() {
        let list = Installs::parse("\tkdr\t/Игра\n*\tkdr\t/Игра \r\n");
        assert_eq!(list.items().len(), 2);
        assert_eq!(list.last().unwrap().path, Path::new("/Игра "));
    }

    #[test]
    fn the_file_round_trips_with_the_last_mark_and_spaces_in_paths() {
        let mut list = Installs::default();
        list.add(Path::new("/games/Paradise Cracked"), GameKind::KdrRemaster);
        list.select(Path::new("/games/Power of Law"), GameKind::PowerOfLaw);
        list.add(Path::new("D:\\Games\\PC 1.8"), GameKind::PreRemaster18);
        let text = list.render();
        assert!(text.contains("*\tvz\t/games/Power of Law\n"), "{text}");
        let back = Installs::parse(&text);
        assert_eq!(back, list);
        assert_eq!(back.last().unwrap().path, Path::new("/games/Power of Law"));
        assert_eq!(
            back.items()[0].label(),
            "КДР ремастер — /games/Paradise Cracked"
        );
    }

    #[test]
    fn a_hand_written_line_is_a_path_with_an_unknown_game() {
        let list = Installs::parse("\u{feff}# x\n\n  /a/b c  \r\n*\tkdr21\t/d\n*\tkdr\t/e\n");
        assert_eq!(list.items().len(), 3);
        assert_eq!(list.items()[0].path, Path::new("/a/b c"));
        assert_eq!(list.items()[0].game, GameKind::Unknown);
        assert_eq!(list.items()[0].game_label(), "игра не определена");
        // Две отметки «*» (правка руками) — побеждает первая.
        assert_eq!(list.last().unwrap().path, Path::new("/d"));
        // Старая метка `kdr21` — ремастер.
        assert_eq!(list.last().unwrap().game, GameKind::KdrRemaster);
    }

    #[test]
    fn the_same_directory_is_listed_once() {
        let game = make_game(&scratch("dupe"));
        let mut list = Installs::default();
        list.add(&game, GameKind::Unknown);
        // Слэш в конце, `.` и `..` — тот же каталог.
        let mut trailing = game.clone().into_os_string();
        trailing.push("/");
        assert_eq!(list.add(Path::new(&trailing), GameKind::KdrRemaster), 0);
        assert_eq!(list.add(&game.join("."), GameKind::Unknown), 0);
        assert_eq!(
            list.add(&game.join("Data").join(".."), GameKind::Unknown),
            0
        );
        assert_eq!(list.items().len(), 1);
        // Игра, ставшая известной, запоминается и не затирается «неизвестной».
        assert_eq!(list.items()[0].game, GameKind::KdrRemaster);
        // Повторы в файле сливаются.
        let parsed = Installs::parse("\tkdr\t/g\n*\tvz\t/g/\n");
        assert_eq!(parsed.items().len(), 1);
        assert_eq!(parsed.last().unwrap().game, GameKind::PowerOfLaw);
    }

    #[test]
    fn removing_keeps_the_last_mark_on_the_right_item() {
        let mut list = Installs::default();
        list.add(Path::new("/a"), GameKind::KdrRemaster);
        list.add(Path::new("/b"), GameKind::PowerOfLaw);
        list.select(Path::new("/c"), GameKind::PreRemaster18);
        assert!(list.remove(Path::new("/a")));
        assert_eq!(list.last().unwrap().path, Path::new("/c"));
        assert!(!list.remove(Path::new("/a")));
        assert!(list.remove(Path::new("/c")));
        assert!(list.last().is_none());
        assert_eq!(list.items().len(), 1);
    }

    #[test]
    fn the_old_single_line_file_is_read_and_moved_to_the_list() {
        let user = scratch("legacy");
        let game = make_game(&scratch("legacy-game"));
        std::fs::write(
            user.join(LEGACY_FILE),
            format!("\n  {}  \r\n", game.display()),
        )
        .unwrap();
        let list = Installs::load(&user);
        assert_eq!(list.items().len(), 1);
        let last = list.last().unwrap();
        assert_eq!(last.path, game);
        assert_eq!(
            last.game,
            GameKind::KdrRemaster,
            "доступный каталог определяется сразу"
        );
        list.save(&user).unwrap();
        assert!(!user.join(LEGACY_FILE).exists(), "старый файл перенесён");
        assert_eq!(Installs::load(&user), list);
    }

    #[test]
    fn an_unavailable_legacy_path_is_kept_with_an_unknown_game() {
        let user = scratch("legacy-gone");
        std::fs::write(user.join(LEGACY_FILE), "/Volumes/NotMounted/Game\n").unwrap();
        let list = Installs::load(&user);
        assert_eq!(
            list.last().unwrap().path,
            Path::new("/Volumes/NotMounted/Game")
        );
        assert_eq!(list.last().unwrap().game, GameKind::Unknown);
        // Новый файл главнее старого.
        std::fs::write(user.join(INSTALLS_FILE), "*\tvz\t/x\n").unwrap();
        assert_eq!(Installs::load(&user).last().unwrap().path, Path::new("/x"));
        assert!(Installs::load(&scratch("empty")).is_empty());
    }
}
