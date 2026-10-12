//! `Scripts/pol/random_phrases.txt` — болтовня NPC, которой отвечает тот, про кого скрипт
//! промолчал.
//!
//! # Что это на самом деле
//!
//! Это **не** второй словарь реплик: тексты и озвучка лежат в `locale.txt` ([`crate::data::locale`]),
//! здесь только соответствие «кто → какие ключи локали ему позволены, и в каких эпизодах». `{ДАН}`
//! три колонки, 150 строк данных:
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
//! Структура: `sys_name → vector<vector<ключ>>`, внешний индекс — **эпизод**. Выборка —
//! `sub_5CF490` (`0x5CF490`) `{ПСК}`:
//!
//! ```text
//! row = find(table, sys_name)
//! bucket = row[+16] + 12*episode          // episode = sub_5C6B30() = dword_70FD74->vt[8]()
//! если bucket пуст → вернуть пустые строки
//! иначе  key = bucket[ rand() % size(bucket) ]
//!        sub_5CFA30(out, key)             // текст+звук из locale.txt
//! ```
//!
//! # ⚠️ Данные не различают два чтения
//!
//! `phases` и `phrases` — два списка через точку. Как `sub_5CD4C0` раскладывает второй по первому —
//! попарно или «каждую фразу в каждый эпизод», — данными не различить: `{ДАН}` во всех 150 строках
//! `phases` = `0.1.2.3.4.5`, а `phrases` — РОВНО ОДИН ключ, оба чтения дают одно наполнение. Порт
//! берёт «каждую фразу в каждый названный эпизод» и помечает `{ВЫВ}`; тело `sub_5CD4C0`
//! дизассемблером не читалось. Разницы нет: `rand() % 1 == 0`, выбор детерминирован.

use crate::data::table::{Table, TableError};
use crate::data::tables::LogicError;
use crate::data::Assets;
use std::collections::BTreeMap;

/// Логический путь, как его пишет `sub_5CD4C0`.
pub const RANDOM_PHRASES_PATH: &str = "Scripts/pol/random_phrases.txt";

const NAME_COLUMN: &str = "sys_name";
const PHASES_COLUMN: &str = "phases";
const PHRASES_COLUMN: &str = "phrases";

/// Разделитель обоих списков. `{ДАН}` точка, не запятая и не пробел.
const LIST_SEPARATOR: char = '.';

/// Колонки таблицы 1.8 после переводчика (`data::convert_pc18`): номер эпизода порта и ключи
/// «первой фразы».
const EPISODE_COLUMN: &str = "episode";
const FIRST_COLUMN: &str = "first";

/// ≙ карте синглтона `dword_71135C`: `sys_name → корзины ключей по эпизодам`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RandomPhrases {
    rows: BTreeMap<String, Vec<Vec<String>>>,
    /// Таблица 1.8 (есть колонка `episode`): (имя, эпизод) → корзины по ФАЗАМ. ≙ `game.exe`
    /// `sub_4FD0F0`: файл `phrases_<эпизод+1>.txt`, колонка `phase<фаза>` {ПСК sub_4FDF40}.
    /// `None` — таблица ремастера, выбор прежний.
    staged: Option<BTreeMap<(String, usize), Vec<Vec<String>>>>,
    /// «Первая фраза» 1.8 (колонка 5, `FirstPhraseManagerImp`): (имя, эпизод) → ключи.
    first: BTreeMap<(String, usize), Vec<String>>,
}

impl RandomPhrases {
    /// ≙ `sub_5CD4C0` (`0x5CD4C0`) над уже прочитанной таблицей.
    #[must_use]
    pub fn from_table(table: &Table) -> RandomPhrases {
        if table.column_index(EPISODE_COLUMN).is_some() {
            return RandomPhrases::from_staged(table);
        }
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
        RandomPhrases {
            rows,
            ..RandomPhrases::default()
        }
    }

    /// Таблица 1.8 после переводчика: строка = (имя, фаза, ключи, эпизод, ключи первой фразы).
    fn from_staged(table: &Table) -> RandomPhrases {
        let mut staged: BTreeMap<(String, usize), Vec<Vec<String>>> = BTreeMap::new();
        let mut first = BTreeMap::new();
        let list = |cell: Option<&str>| -> Vec<String> {
            cell.unwrap_or_default()
                .split(LIST_SEPARATOR)
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .map(str::to_owned)
                .collect()
        };
        for row in table.rows() {
            let name = row.get(NAME_COLUMN).unwrap_or_default().trim();
            let Ok(episode) = row
                .get(EPISODE_COLUMN)
                .unwrap_or_default()
                .trim()
                .parse::<usize>()
            else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let key = (name.to_ascii_lowercase(), episode);
            let first_keys = list(row.get(FIRST_COLUMN));
            if !first_keys.is_empty() {
                first.entry(key.clone()).or_insert(first_keys);
            }
            let keys = list(row.get(PHRASES_COLUMN));
            if keys.is_empty() {
                continue;
            }
            let buckets = staged.entry(key).or_default();
            for phase in list(row.get(PHASES_COLUMN))
                .iter()
                .filter_map(|cell| cell.parse::<usize>().ok())
            {
                if buckets.len() <= phase {
                    buckets.resize(phase + 1, Vec::new());
                }
                buckets[phase].extend(keys.iter().cloned());
            }
        }
        RandomPhrases {
            rows: BTreeMap::new(),
            staged: Some(staged),
            first,
        }
    }

    /// Таблица 1.8 (выбор по эпизоду И фазе, запасные строки по роли).
    #[must_use]
    pub fn is_staged(&self) -> bool {
        self.staged.is_some()
    }

    /// Корзина болтовни для эпизода и фазы кампании: у таблицы 1.8 — по паре ({ПСК sub_4FD0F0},
    /// `sub_4FDF40`), у таблицы ремастера — прежний [`Self::bucket`] по `episode`.
    #[must_use]
    pub fn bucket_at(&self, sys_name: &str, episode: usize, phase: usize) -> &[String] {
        match &self.staged {
            Some(staged) => staged
                .get(&(sys_name.to_ascii_lowercase(), episode))
                .and_then(|buckets| buckets.get(phase))
                .map_or(&[], Vec::as_slice),
            None => self.bucket(sys_name, episode),
        }
    }

    /// Ключи «первой фразы» 1.8 этого имени в этом эпизоде (пусто — нет). Показ первой фразы
    /// (`FirstPhraseDrv`, наблюдатель зрения тела, `sub_4E8150`/`sub_4E85E0`) в порте не сделан.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn first_phrases(&self, sys_name: &str, episode: usize) -> &[String] {
        self.first
            .get(&(sys_name.to_ascii_lowercase(), episode))
            .map_or(&[], Vec::as_slice)
    }

    /// Прочитать файл через слой ресурсов.
    ///
    /// # Errors
    /// [`LogicError::Read`] — файла нет, [`LogicError::Parse`] — не разбирается.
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

    /// То же, но нечитаемый файл даёт ПУСТУЮ таблицу: у ленивой инициализации оригинала тоже нет
    /// ветки ошибки — без файла болтовня просто не звучит.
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
    /// `roll` — то, что оригинал берёт как `rand() % size(bucket)`; приходит снаружи, потому что
    /// генератор — общий ресурс сцены, а не свойство таблицы. `None`, когда строки нет или её
    /// корзина для эпизода пуста: у оригинала обе ветки возвращают пустые строки, и окно не
    /// показывается.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn pick(&self, sys_name: &str, episode: usize, roll: u32) -> Option<&str> {
        let bucket = self.bucket(sys_name, episode);
        if bucket.is_empty() {
            return None;
        }
        let index = roll as usize % bucket.len();
        bucket.get(index).map(String::as_str)
    }

    /// Корзина ключей этого имени в этом эпизоде — то, что `sub_5CF490` берёт по `row[+16] +
    /// 12*episode`, до броска.
    /// Отдельно от [`Self::pick`]: бросать надо ТОЛЬКО когда есть из чего выбирать — генератор
    /// общий, и лишний холостой шаг сдвинул бы поток.
    #[must_use]
    pub fn bucket(&self, sys_name: &str, episode: usize) -> &[String] {
        self.rows
            .get(&sys_name.to_ascii_lowercase())
            .and_then(|buckets| buckets.get(episode))
            .map_or(&[], Vec::as_slice)
    }

    /// Сколько имён в таблице.
    #[must_use]
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.rows.len()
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

    /// Эпизод вне списка строки — пустая корзина, то есть молчание; это не то же, что «имени нет»
    /// (у оригинала обе ветки возвращают пустые строки), но различать полезно.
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

    const STAGED: &str = "sys_name\tphases\tphrases\tepisode\tfirst\r\n\
guard\t0\tg_0_0.g_0_1\t0\tg_first\r\n\
guard\t2\tg_2_0\t0\tg_first\r\n\
guard\t0\tg2_0_0\t1\t\r\n";

    /// Таблица 1.8: корзина — по эпизоду И фазе; ключи первой фразы — отдельно.
    #[test]
    fn the_preremaster_table_picks_by_episode_and_phase() {
        let table = RandomPhrases::parse("random_phrases.txt", STAGED.as_bytes()).expect("parse");
        assert!(table.is_staged());
        assert_eq!(table.bucket_at("guard", 0, 0), ["g_0_0", "g_0_1"]);
        assert_eq!(table.bucket_at("guard", 0, 1), [] as [&str; 0]);
        assert_eq!(table.bucket_at("guard", 0, 2), ["g_2_0"]);
        assert_eq!(table.bucket_at("guard", 1, 0), ["g2_0_0"]);
        assert_eq!(table.first_phrases("guard", 0), ["g_first"]);
        assert!(table.first_phrases("guard", 1).is_empty());
    }

    /// Таблица ремастера не меняет выбора: `bucket_at` = прежний `bucket` по эпизоду.
    #[test]
    fn the_remaster_table_keeps_its_episode_pick() {
        let table = table();
        assert!(!table.is_staged());
        assert_eq!(table.bucket_at("husky", 2, 3), table.bucket("husky", 2));
    }
}
