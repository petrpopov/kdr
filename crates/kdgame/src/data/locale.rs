//! `Scripts/pol/locale.txt`: каждая произносимая реплика кампании, ключ — id фразы.
//!
//! В отличие от [`super::locale2`] (оверлей таблиц `Scripts/Logic/`) — плоский словарь без точек в
//! ключах, значение — ПАРА: текст и `.wav`. Потребитель — `PoL::SayAct`
//! (`classes/PoL__SayAct.c:177`: `sub_5CFA30(out, this + 24)` с id из `say(<кто>,<phrase_id>)` в
//! `Scripts/acts/*.act`): в `.act` нет кириллицы вне `//` (проверено на 53), текст сюжета здесь.
//! Файл: 966 записей = 1 заголовок + 144 пустых разделителя + **821 ключ** (у 582 есть `sound`, у
//! 239 нет). Заголовок называет четыре колонки, `sub_5C5A70` просит три (`sys_id`, `text`,
//! `sound`), `description` отсутствует (Excel отбросил хвостовые пустые).
//!
//! # `sub_5C5A70` (0x5C5A70)
//!
//! * колонки по ИМЕНИ (`sub_5CC950`), с записи 1;
//! * КЛЮЧ — `tolower`, как в [`super::locale2`] (поставляемые и так строчные);
//! * путь ЗВУКА — тоже `tolower`, затем `if (find(sound, "sounds/", 0) != 0) sound.insert(0,
//!   "sounds/")`. **Проверки на пустоту нет**: фраза без `sound` даёт голую `"sounds/"`
//!   (воспроизведено, закреплено тестом). Ни один из 582 путей не начинается с `sounds/`
//!   (`UNITS/Husky/cm_04.wav`, `quests2/gann/sm_01.wav`): префикс ставится всегда.
//!
//! # Словарь, показывающий игроку его промахи
//!
//! `sub_5C5930` (0x5C5930) при отсутствии ключа возвращает `text = "No such phrase: " + key`,
//! `sound = ""`: не отладочный остаток; [`super::str_res::StringTable::get`] и
//! [`super::locale2::Locale2::get`] дают молчаливую пустую строку. [`Locale::say`] воспроизводит,
//! поэтому возвращает владеемую [`Phrase`].

use super::table::{Table, TableError};
use super::tables::LogicError;
use crate::data::Assets;
use std::collections::BTreeMap;

/// Логический путь, как пишет `sub_5C5A70` (`"scripts/pol/locale.txt"`).
pub const LOCALE_PATH: &str = "Scripts/pol/locale.txt";

/// Префикс, который `sub_5C5A70` навязывает каждому пути звука.
pub const SOUND_PREFIX: &str = "sounds/";

const KEY_COLUMN: &str = "sys_id";
const TEXT_COLUMN: &str = "text";
const SOUND_COLUMN: &str = "sound";

/// Одна реплика `say(...)`: что написано и что играется.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Phrase {
    /// Сама реплика дословно из колонки `text` или диагностика `No such phrase: …`.
    pub text: String,
    /// Путь с префиксом `sounds/` в нижнем регистре. Фраза без авторского звука несёт голый префикс `"sounds/"`, как оставляет оригинал (док модуля). ПРОМАХ несёт пустую строку: так вызывающий отличает их.
    pub sound: String,
}

impl Phrase {
    /// Называет ли фраза проигрываемый файл, в отличие от голого `"sounds/"` неавторской ячейки или пустой строки промаха.
    #[must_use]
    pub fn has_sound(&self) -> bool {
        self.sound.len() > SOUND_PREFIX.len()
    }
}

/// ≙ карта синглтона `sub_5C6100`: все 821 фраза, ключи в нижнем регистре.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locale {
    rows: BTreeMap<String, Phrase>,
}

impl Locale {
    /// ≙ `sub_5C5A70` (0x5C5A70): прочитать `Scripts/pol/locale.txt` в словарь фраз.
    ///
    /// # Errors
    /// Всё, что отвергает [`Table::parse`].
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Locale, TableError> {
        Ok(Locale::from_table(&Table::parse(name, bytes)?))
    }

    /// То же поверх уже разобранной таблицы.
    #[must_use]
    pub fn from_table(table: &Table) -> Locale {
        let mut rows = BTreeMap::new();
        for row in table.rows() {
            let Some(key) = row.get(KEY_COLUMN).map(str::trim) else {
                continue;
            };
            if key.is_empty() {
                continue;
            }
            rows.insert(
                key.to_ascii_lowercase(),
                Phrase {
                    text: row.get(TEXT_COLUMN).unwrap_or_default().to_owned(),
                    sound: sound_path(row.get(SOUND_COLUMN).unwrap_or_default()),
                },
            );
        }
        Locale { rows }
    }

    /// Прочитать словарь через слой ассетов.
    ///
    /// # Errors
    /// [`LogicError::Read`], когда файла нет, [`LogicError::Parse`], когда он искажён.
    pub fn load(assets: &Assets) -> Result<Locale, LogicError> {
        let path = assets.asset(LOCALE_PATH);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        Ok(Locale::parse("locale.txt", &bytes)?)
    }

    /// ≙ `sub_5C5930` (0x5C5930) через `sub_5CFA30` (0x5CFA30, единственная точка входа образа в этот файл): фраза для id `say(...)`.
    ///
    /// Промах НЕ молчалив (док модуля): игрок видит `No such phrase: <key>`.
    #[must_use]
    pub fn say(&self, key: &str) -> Phrase {
        let key = key.to_ascii_lowercase();
        match self.rows.get(&key) {
            Some(phrase) => phrase.clone(),
            None => Phrase {
                text: format!("No such phrase: {key}"),
                sound: String::new(),
            },
        }
    }

    /// ≙ `sub_5C5A20` (0x5C5A20): только ТЕКСТ (вызывающим, которым `.wav` не нужен).
    ///
    /// Та же таблица и поиск, что у [`Locale::say`], но **другое сообщение о промахе**. `{ДИЗ}`:
    ///
    /// ```text
    /// 0x005c5a30  call 0x5cb3b0                  ; the shared hash find
    /// 0x005c5a37  jne  0x5c5a54                  ; hit  -> basic_string(node + 0x10) = the text
    /// 0x005c5a3d  push 0x6982f4                  ; miss -> "No such string: " (read out of the PE)
    /// 0x005c5a43  call 0x404920                  ;         concatenated with the key
    /// ```
    ///
    /// Плохой ключ журнала — `No such string: <key>`, ключ реплики — `No such phrase: <key>`. Точку
    /// входа использует `PoL::JournalAct`: `sub_630A00` зовёт `sub_6300E0` (`0x630a31`, `0x630a47`)
    /// = `sub_5C6100()` → `sub_5C5A20` раз для заголовка и раз для записи, прежде чем отдать ТЕКСТЫ
    /// в [`crate::logic::pol::journal::QuestLog::add_rec`].
    #[must_use]
    pub fn string(&self, key: &str) -> String {
        let key = key.to_ascii_lowercase();
        match self.rows.get(&key) {
            Some(phrase) => phrase.text.clone(),
            None => format!("No such string: {key}"),
        }
    }

    /// Заимствованный поиск для вызывающих, которым нужно знать лишь, есть ли ключ.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn get(&self, key: &str) -> Option<&Phrase> {
        self.rows.get(&key.to_ascii_lowercase())
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.rows.len()
    }
}

/// ≙ половина звука из цикла `sub_5C5A70`: нижний регистр, затем навязанный префикс `sounds/`.
///
/// Буквально, включая случай, о котором оригинал явно не думал: пустая ячейка даёт голый префикс, потому что `find("sounds/")` на пустой строке — `npos`, а он `!= 0`.
fn sound_path(raw: &str) -> String {
    let mut sound = raw.trim().to_lowercase();
    if !sound.starts_with(SOUND_PREFIX) {
        sound.insert_str(0, SOUND_PREFIX);
    }
    sound
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::table::encode_cp1251;

    fn locale(text: &str) -> Locale {
        Locale::parse("locale.txt", &encode_cp1251(text)).expect("parse")
    }

    #[test]
    fn a_phrase_is_text_plus_sound() {
        let locale = locale(
            "sys_id\ttext\tsound\tdescription\r\n\
             husky_talk\tКогда я о чем-то думаю\tUNITS/Husky/cm_04.wav\r\n",
        );
        let phrase = locale.say("husky_talk");
        assert_eq!(phrase.text, "Когда я о чем-то думаю");
        assert_eq!(phrase.sound, "sounds/units/husky/cm_04.wav");
        assert!(phrase.has_sound());
    }

    #[test]
    fn the_sound_path_is_lowercased_and_prefixed_but_never_prefixed_twice() {
        assert_eq!(
            sound_path("UNITS/Husky/cm_04.wav"),
            "sounds/units/husky/cm_04.wav"
        );
        assert_eq!(sound_path("Sounds/Q/a.wav"), "sounds/q/a.wav");
        // Проверки на пустоту в `sub_5C5A70` нет: неавторская ячейка действительно даёт голый префикс. `has_sound` отличает это от настоящего пути.
        assert_eq!(sound_path(""), "sounds/");
    }

    #[test]
    fn a_phrase_with_no_sound_column_carries_the_bare_prefix() {
        let locale = locale("sys_id\ttext\tsound\r\none_manual_entry\tТекст\r\n");
        let phrase = locale.say("one_manual_entry");
        assert_eq!(phrase.sound, "sounds/");
        assert!(!phrase.has_sound());
    }

    #[test]
    fn a_missing_phrase_prints_itself_on_the_screen() {
        // Единственный из трёх словарей, который НЕ возвращает молчаливую пустоту.
        let locale = locale("sys_id\ttext\tsound\r\na\tA\tq.wav\r\n");
        let miss = locale.say("bartolomiu_9_start");
        assert_eq!(miss.text, "No such phrase: bartolomiu_9_start");
        assert_eq!(miss.sound, "");
        assert!(!miss.has_sound());
        assert_eq!(locale.get("bartolomiu_9_start"), None);
    }

    #[test]
    fn the_key_is_lowercased_on_the_way_in_and_on_the_way_out() {
        let locale = locale("sys_id\ttext\tsound\r\nBartolomiu_Talk\tЭ-э-э\tq.wav\r\n");
        assert_eq!(locale.say("bartolomiu_talk").text, "Э-э-э");
        assert_eq!(locale.say("BARTOLOMIU_TALK").text, "Э-э-э");
    }

    #[test]
    fn a_multi_line_unquoted_phrase_keeps_its_sound() {
        // Поставляемая форма `bartolomiu_talk`: пять физических строк, одна запись. До 2026-08-10 читатель видел пять записей, первая `"Э-э-э, "` вовсе без `.wav`.
        let locale = locale("sys_id\ttext\tsound\r\ntalk\tЭ-э-э, \nвот\tq/rm_04.wav\r\n");
        assert_eq!(locale.len(), 1);
        let phrase = locale.say("talk");
        assert_eq!(phrase.text, "Э-э-э, \nвот");
        assert_eq!(phrase.sound, "sounds/q/rm_04.wav");
    }

    #[test]
    fn blank_separator_records_are_not_phrases() {
        // 144 из 966 записей `locale.txt` — пустые разделители.
        let locale = locale("sys_id\ttext\tsound\r\na\tA\tq.wav\r\n\t\t\r\nb\tB\tw.wav\r\n");
        assert_eq!(locale.len(), 2);
    }
}
