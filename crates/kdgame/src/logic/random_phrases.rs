//! ⭐ Задача E4: `Scripts/pol/random_phrases.txt` — болтовня NPC, которой отвечает тот, про кого
//! скрипт промолчал.
//!
//! Разведка: `docs/audit/recon-script-05-dialogs.md` §2.7. Контракт:
//! `docs/superpowers/specs/2026-08-19-script-engine-session-e-say.md`.
//!
//! # Что это на самом деле
//!
//! Это **не** второй словарь реплик: тексты и озвучка лежат там же, в `locale.txt`
//! ([`super::locale`]), а здесь — только соответствие «кто → какие ключи локали ему позволены, и в
//! каких эпизодах». `[ДАН]` три колонки, 150 строк данных:
//!
//! ```text
//! sys_name  phases       phrases
//! player    0.1.2.3.4.5  player_talk
//! husky     0.1.2.3.4.5  husky_talk
//! soldier_b 0.1.2.3.4.5  soldier_talk      <- несколько типов делят одну фразу
//! ```
//!
//! Загрузчик оригинала — `sub_5CD4C0` (`0x5CD4C0`, 2401 байт, строка
//! `"scripts/pol/random_phrases.txt"`), ленивая инициализация из `sub_5D0D00` через `dword_71135C`.
//! Структура в памяти: `sys_name → vector<vector<ключ>>`, внешний индекс — **эпизод**.
//!
//! Выборка — `sub_5CF490` (`0x5CF490`) `[ПСК]`:
//!
//! ```text
//! row = find(table, sys_name)
//! bucket = row[+16] + 12*episode          // episode = sub_5C6B30() = dword_70FD74->vt[8]()
//! если bucket пуст → вернуть пустые строки
//! иначе  key = bucket[ rand() % size(bucket) ]
//!        sub_5CFA30(out, key)             // текст+звук из locale.txt
//! ```
//!
//! # ⚠️ Одно место, где шипнутые данные не дают различить два чтения
//!
//! Колонки `phases` и `phrases` — два списка через точку. Как именно тело `sub_5CD4C0`
//! раскладывает второй по первому — попарно или «каждую фразу в каждый эпизод», — данными не
//! различить: `[ДАН]` во всех 150 строках `phases` = `0.1.2.3.4.5`, а `phrases` — РОВНО ОДИН ключ,
//! так что оба чтения дают одно и то же наполнение. Порт берёт «каждую фразу в каждый названный
//! эпизод» и помечает это `[ВЫВ]`; тело `sub_5CD4C0` дизассемблером не читалось. Практическое
//! следствие ноль: `rand() % 1 == 0`, выбор детерминирован.

use super::table::{Table, TableError};
use super::tables::LogicError;
use crate::shell::Assets;
use std::collections::BTreeMap;

/// Логический путь, как его пишет `sub_5CD4C0`.
pub const RANDOM_PHRASES_PATH: &str = "Scripts/pol/random_phrases.txt";

const NAME_COLUMN: &str = "sys_name";
const PHASES_COLUMN: &str = "phases";
const PHRASES_COLUMN: &str = "phrases";

/// Разделитель обоих списков. `[ДАН]` точка, не запятая и не пробел.
const LIST_SEPARATOR: char = '.';

/// ≙ карте синглтона `dword_71135C`: `sys_name → корзины ключей по эпизодам`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RandomPhrases {
    rows: BTreeMap<String, Vec<Vec<String>>>,
}

impl RandomPhrases {
    /// ≙ `sub_5CD4C0` (`0x5CD4C0`) над уже прочитанной таблицей.
    #[must_use]
    pub fn from_table(table: &Table) -> RandomPhrases {
        let mut rows: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
        for row in table.rows() {
            let Some(name) = row.get(NAME_COLUMN).map(str::trim) else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let keys: Vec<&str> = row
                .get(PHRASES_COLUMN)
                .unwrap_or_default()
                .split(LIST_SEPARATOR)
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .collect();
            if keys.is_empty() {
                continue;
            }
            let buckets = rows.entry(name.to_ascii_lowercase()).or_default();
            for episode in row
                .get(PHASES_COLUMN)
                .unwrap_or_default()
                .split(LIST_SEPARATOR)
                .map(str::trim)
                .filter_map(|cell| cell.parse::<usize>().ok())
            {
                if buckets.len() <= episode {
                    buckets.resize(episode + 1, Vec::new());
                }
                for key in &keys {
                    buckets[episode].push((*key).to_owned());
                }
            }
        }
        RandomPhrases { rows }
    }

    /// Прочитать файл через слой ресурсов.
    ///
    /// # Errors
    /// [`LogicError::Read`], когда файла нет, [`LogicError::Parse`], когда он не разбирается.
    pub fn load(assets: &Assets) -> Result<RandomPhrases, LogicError> {
        let path = assets.asset(RANDOM_PHRASES_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(RandomPhrases::parse("random_phrases.txt", &bytes)?)
    }

    /// То же над байтами.
    ///
    /// # Errors
    /// Всё, что отвергает [`Table::parse`].
    pub fn parse(name: &str, bytes: &[u8]) -> Result<RandomPhrases, TableError> {
        Ok(RandomPhrases::from_table(&Table::parse(name, bytes)?))
    }

    /// То же, но нечитаемый файл даёт ПУСТУЮ таблицу: у оригинала ленивая инициализация тоже не
    /// имеет ветки ошибки — без файла болтовня просто не звучит.
    #[must_use]
    pub fn load_or_empty(assets: &Assets) -> RandomPhrases {
        match RandomPhrases::load(assets) {
            Ok(table) => table,
            Err(error) => {
                eprintln!("kdr: no {RANDOM_PHRASES_PATH}, NPC chatter will be silent: {error}");
                RandomPhrases::default()
            }
        }
    }

    /// ≙ `sub_5CF490` (`0x5CF490`): ключ локали, которым этому `sys_name` отвечать в этом эпизоде.
    ///
    /// `roll` — то, что оригинал берёт как `rand() % size(bucket)`; передаётся снаружи, потому что
    /// генератор — общий ресурс сцены, а не свойство таблицы. `None`, когда строки нет вовсе или
    /// её корзина для этого эпизода пуста: обе ветки у оригинала возвращают пустые строки, и в
    /// обеих окно не показывается.
    #[must_use]
    pub fn pick(&self, sys_name: &str, episode: usize, roll: u32) -> Option<&str> {
        let bucket = self.bucket(sys_name, episode);
        if bucket.is_empty() {
            return None;
        }
        let index = roll as usize % bucket.len();
        bucket.get(index).map(String::as_str)
    }

    /// Корзина ключей этого имени в этом эпизоде — то, что `sub_5CF490` берёт по
    /// `row[+16] + 12*episode`, до броска.
    ///
    /// Отдельно от [`Self::pick`], потому что бросок стоит делать ТОЛЬКО когда есть из чего
    /// выбирать: генератор — общий ресурс, и лишний холостой шаг сдвинул бы поток.
    #[must_use]
    pub fn bucket(&self, sys_name: &str, episode: usize) -> &[String] {
        self.rows
            .get(&sys_name.to_ascii_lowercase())
            .and_then(|buckets| buckets.get(episode))
            .map_or(&[], Vec::as_slice)
    }

    /// Сколько имён в таблице.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Пуста ли она.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: &str = "sys_name\tphases\tphrases\r\n\
player\t0.1.2.3.4.5\tplayer_talk\r\n\
husky\t0.1.2\thusky_talk.husky_talk_2\r\n\
mute\t0.1\t\r\n";

    fn table() -> RandomPhrases {
        RandomPhrases::parse("random_phrases.txt", SHEET.as_bytes()).expect("parse")
    }

    #[test]
    fn a_name_answers_in_every_episode_its_row_lists() {
        let table = table();
        assert_eq!(table.len(), 2, "строка без ключей не заводится вовсе");
        for episode in 0..=5 {
            assert_eq!(table.pick("player", episode, 0), Some("player_talk"));
        }
    }

    /// Эпизод вне списка строки — пустая корзина, то есть молчание. Это не то же самое, что
    /// «имени нет»: у оригинала обе ветки возвращают пустые строки, но различать их полезно.
    #[test]
    fn an_episode_outside_the_row_is_silence() {
        let table = table();
        assert_eq!(table.pick("husky", 2, 0), Some("husky_talk"));
        assert_eq!(table.pick("husky", 3, 0), None);
        assert_eq!(table.pick("nobody", 0, 0), None);
    }

    /// `rand() % size(bucket)` — бросок приходит снаружи и заворачивается по размеру корзины.
    #[test]
    fn the_roll_wraps_around_the_bucket() {
        let table = table();
        assert_eq!(table.pick("husky", 0, 0), Some("husky_talk"));
        assert_eq!(table.pick("husky", 0, 1), Some("husky_talk_2"));
        assert_eq!(table.pick("husky", 0, 2), Some("husky_talk"));
        // Один ключ -- выбор детерминирован, каким бы ни был бросок: ровно случай шипнутых данных.
        assert_eq!(table.pick("player", 0, 12345), Some("player_talk"));
    }
}
