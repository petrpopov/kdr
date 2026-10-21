//! `Scripts/Logic/str_res.txt` — каждая строка текста, которую показывает игра, по ключу. Движок не
//! хранит показываемый текст в коде: подпись, отказ или сообщение — КЛЮЧ, и `sub_5230E0` превращает
//! его в строку в момент показа (поэтому порт мог носить ключи — `uo_wooddoor`, `gf_need_key`,
//! `aiu_no_ammo` — не разрешая ни одного, пока текст никто не рисовал). Это резолвер.
//!
//! # `sub_5230E0` и одна неожиданность
//!
//! ```text
//! sub_5230E0(out, key):
//!     if (sub_5231E0(key, tmp))  out = tmp;
//!     else                       out = byte_6820FC;
//! ```
//!
//! `byte_6820FC` — нулевой байт, то есть **ПУСТАЯ строка**: неизвестный ключ не печатает себя, не
//! печатает заглушку и не предупреждает (прочитано из образа: `pefile.get_data(0x6820FC)` =
//! `b"\x00..."`). [`StringTable::get`] это воспроизводит, [`StringTable::resolve`] — тот же поиск с
//! диагностикой порта для вызывающих, которым ключ в логе нужнее пустой строки.
//!
//! # Форматирование
//!
//! `sub_492000` — `vsprintf` в `std::string`: обычное форматирование C, аргументы кладёт тот, кто
//! ставит сообщение. Скан ВСЕХ файлов `kdr_scripts/Scripts/` и `datavz/Scripts/` (regex `%[-+
//! #0-9.]*[a-zA-Z]|\{\d+\}|\$\w+|<\w+>`) нашёл подстановки ровно в одном файле, этом, в двух
//! написаниях: **`%s` ×55 и `%i` ×5**, не более двух на строку (`locale.txt`, `locale2.txt`,
//! `Tips.txt`, `Flags.txt`, `HotLine.txt`, `credits.txt`, `traits_desc.txt` их не несут). Поэтому
//! [`format1`]/[`format2`] подставляют первую *конверсию* позиционно, а не тянут реализацию printf:
//! замена литерала `"%s"` оставляла на экране голый `%i` в пяти строках (`aiu_got_health`,
//! `aiu_got_exp`, `team_got_exp`, `gqs_got_money`, `gqs_got_experience`). Оба вида печатаются
//! текстом (вызывающий уже превратил целое в строку), так что хватает одной подстановки.

use super::table::{Table, TableError};
use std::collections::BTreeMap;

/// Колонки таблицы: `sys_name`, `contents`, `description`.
const KEY_COLUMN: &str = "sys_name";
/// Колонка с самим текстом.
const TEXT_COLUMN: &str = "contents";

/// Каждая строка `str_res.txt` по ключу.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StringTable {
    rows: BTreeMap<String, String>,
}

impl StringTable {
    /// Прочитать таблицу. Строки без `sys_name` пропускаются, как везде в `Scripts/Logic/`
    /// пропускается безымянная запись.
    ///
    /// # Errors
    /// Всё, что отвергает [`Table::parse`].
    pub fn parse(name: &str, bytes: &[u8]) -> Result<StringTable, TableError> {
        Ok(StringTable::from_table(&Table::parse(name, bytes)?))
    }

    /// То же над таблицей, уже прочитанной кем-то другим (сцена читает весь `Scripts/Logic/` одним
    /// загрузчиком).
    #[must_use]
    pub fn from_table(table: &Table) -> StringTable {
        let mut rows = BTreeMap::new();
        for row in table.rows() {
            let Some(key) = row.get(KEY_COLUMN).map(str::trim) else {
                continue;
            };
            if key.is_empty() {
                continue;
            }
            // Повтор ключа не перезаписывает: поиск `sub_5231E0` — линейный `std::find` (`sub_41AC80`) от начала таблицы, побеждает ПЕРВАЯ строка. {ДАН} `str_res.txt` ВЗ несёт `aui_unsuitable_pack` дважды: «неподходящее место» и ниже «Одели скафандр».
            rows.entry(key.to_owned())
                .or_insert_with(|| row.get(TEXT_COLUMN).unwrap_or_default().to_owned());
        }
        StringTable { rows }
    }

    /// ≙ `sub_5230E0`: текст для `key` или **пустая строка**, если строки нет (модульный док: это
    /// поведение оригинала, а не запасной вариант порта).
    #[must_use]
    pub fn get(&self, key: &str) -> &str {
        self.rows.get(key).map_or("", String::as_str)
    }

    /// Тот же поиск, но при отсутствии ключа говорит об этом, а не возвращает пустоту.
    /// Для логов и тестов; ЭКРАН обязан идти через [`Self::get`].
    #[must_use]
    pub fn resolve(&self, key: &str) -> String {
        match self.rows.get(key) {
            Some(text) => text.clone(),
            None => format!("<{key}?>"),
        }
    }

    #[must_use]
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.rows.len()
    }
}

/// ≙ `sub_492000` с одним аргументом: подставить первую конверсию шаблона `str_res`.
/// Не printf: шипнутые шаблоны несут `%s` и `%i` и ничего больше (модульный док), оба печатаются
/// текстом, а настоящий форматтер был бы подсистемой без второго вызывающего. Шаблон без конверсии
/// возвращается неизменным, как оставил бы `vsprintf`.
#[must_use]
pub fn format1(template: &str, first: &str) -> String {
    match first_conversion(template) {
        Some((at, end)) => {
            let mut out = String::with_capacity(template.len() + first.len());
            out.push_str(&template[..at]);
            out.push_str(first);
            out.push_str(&template[end..]);
            out
        }
        None => template.to_owned(),
    }
}

/// ≙ `sub_492000` с двумя аргументами: `gf_key_used` — `%s: использовали: %s`, `aiu_got_exp` — `%s
/// получил(а) %i опыта`.
#[must_use]
pub fn format2(template: &str, first: &str, second: &str) -> String {
    format1(&format1(template, first), second)
}

/// Диапазон байт самой левой конверсии `%<буква>` или `None`.
/// Намеренно узко: `%` и одна ASCII-буква — все написания корпуса. `%` с чем-то другим (включая
/// второй `%`) остаётся данными: `%%` в шипнутых строках нет, расширение было бы угадыванием без
/// проверки.
fn first_conversion(template: &str) -> Option<(usize, usize)> {
    let bytes = template.as_bytes();
    bytes.iter().enumerate().find_map(|(at, byte)| {
        (*byte == b'%' && bytes.get(at + 1).is_some_and(u8::is_ascii_alphabetic))
            .then_some((at, at + 2))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> StringTable {
        let text = "sys_name\tcontents\tdescription\r\nopen_fail\t%s: shut!\t-\r\n\tstray\t-\r\n";
        let bytes: Vec<u8> = text.bytes().collect();
        StringTable::parse("str_res.txt", &bytes).expect("parse")
    }

    /// ≙ sub_5230e0.
    #[test]
    fn a_missing_key_resolves_to_the_empty_string_like_the_original() {
        let table = table();
        assert_eq!(table.get("open_fail"), "%s: shut!");
        // `byte_6820FC` — нулевой байт: оригинал печатает НИЧЕГО для неизвестного ключа.
        assert_eq!(table.get("no_such_key"), "");
        // ...а диагностическая форма говорит, какой это был ключ.
        assert_eq!(table.resolve("no_such_key"), "<no_such_key?>");
        // Строка без `sys_name` не строка.
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn a_repeated_key_keeps_its_first_row() {
        // `sub_5231E0` ищет `std::find` от начала: `str_res.txt` ВЗ, `aui_unsuitable_pack` дважды.
        let text = "sys_name\tcontents\tdescription\r\naui_unsuitable_pack\tplace\t-\r\naui_unsuitable_pack\tscuba on\t-\r\n";
        let bytes: Vec<u8> = text.bytes().collect();
        let table = StringTable::parse("str_res.txt", &bytes).expect("parse");
        assert_eq!(table.get("aui_unsuitable_pack"), "place");
    }

    #[test]
    fn the_formatter_fills_the_slots_left_to_right_and_leaves_the_rest_alone() {
        assert_eq!(format1("%s: shut!", "Loris"), "Loris: shut!");
        assert_eq!(
            format2("%s used: %s", "Loris", "picklock"),
            "Loris used: picklock"
        );
        // Нет слота — нет изменений: `vsprintf` тоже скопировал бы шаблон как есть.
        assert_eq!(format1("plain", "Loris"), "plain");
        // Один слот, два аргумента: второму некуда деваться, и ничего не дописывается.
        assert_eq!(format2("%s only", "a", "b"), "a only");
    }

    #[test]
    fn percent_i_is_filled_too_the_way_vsprintf_fills_it() {
        // Пять шипнутых строк с `%i`, как их пишет `str_res.txt`.
        assert_eq!(
            format2("%s получил(а) %i опыта", "Лорис", "120"),
            "Лорис получил(а) 120 опыта"
        );
        assert_eq!(
            format2("%s: здоровье увеличено на %i.", "Лорис", "7"),
            "Лорис: здоровье увеличено на 7."
        );
        assert_eq!(
            format1("Получено %i кредитов", "500"),
            "Получено 500 кредитов"
        );
        // Побеждает самая левая конверсия, какого бы она ни была вида.
        assert_eq!(format1("%i then %s", "1"), "1 then %s");
        assert_eq!(format1("%s then %i", "a"), "a then %i");
        // `%`, не являющийся конверсией, остаётся данными.
        assert_eq!(format1("100% done", "x"), "100% done");
        assert_eq!(format1("50%% off", "x"), "50%% off");
    }
}
