//! Строки параметров `key(value)` в свойствах объектов `.mllev` — `storage=`, `database=` и подобные.
//! Похожи на скрипты предметов из [`super::things`], но читаются совсем другим, куда более грубым
//! механизмом, и эта грубость воспроизведена намеренно:
//! * `sub_491DD0` сначала вырезает ВСЕ пробельные символы строки;
//! * `sub_40ECD0(text, key)` (числа) делает `text.find(key)`; при промахе возвращает **0**, а не
//!   ошибку; при совпадении берёт подстроку с `pos + key.len() + 1` — прямо мимо предполагаемой `(`
//!   — и читает целое `operator>>`;
//! * `sub_40EDC0(text, key)` (строки) делает тот же `find`, возвращает **""** при промахе, иначе
//!   берёт всё до следующей `)`.
//! Нарушить синтаксис нельзя: порядок неважен, запятые — декор, отсутствующий ключ молча читается
//! как `0`/`""`, а ключ ищется где угодно в строке, а не на границе вызова. Поэтому шипнутые
//! опечатки (`storagg`, `wisdog(100), itemg(money500)`) не «наполовину работают»: свойство не
//! просматривается вовсе, а ключи внутри не совпадают.
//! Читатели двух шипнутых применений:
//!
//! | свойство | читаемые ключи (`sub_42ADC0` / `sub_42A790`) |
//! |---|---|
//! | `storage` | `experience`, `wisdom`, `respawn`, `items`, `weight` |
//! | `database` | `experience`, `wisdom`, `items` |
//!
//! `respawn` движок читает, но ни в одной шипнутой карте он не встречается.

/// A whitespace-stripped parameter string, queried the way the original queries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Params {
    text: String,
}

impl Params {
    /// Strip all whitespace, as `sub_491DD0` does before any lookup.
    #[must_use]
    pub fn new(raw: &str) -> Self {
        Params {
            text: raw.chars().filter(|c| !c.is_whitespace()).collect(),
        }
    }

    /// Целочисленный параметр; `0`, если ключа нет или значение не число — ровно как у `sub_40ECD0`.
    /// Число читает [`extract_int`] — это `operator>>`, а не поиск «цифроподобных символов» (почему
    /// разница видна — док функции).
    #[must_use]
    pub fn number(&self, key: &str) -> i32 {
        let Some(position) = self.text.find(key) else {
            return 0;
        };
        let after = position + key.len() + 1; // skip the '(' the original skips blindly
        let Some(rest) = self.text.get(after..) else {
            return 0;
        };
        extract_int(rest)
    }

    /// String parameter: everything from just after the key's `(` up to the next `)`, or `""`.
    #[must_use]
    pub fn string(&self, key: &str) -> &str {
        let Some(position) = self.text.find(key) else {
            return "";
        };
        let after = position + key.len() + 1;
        let Some(rest) = self.text.get(after..) else {
            return "";
        };
        match rest.find(')') {
            Some(end) => &rest[..end],
            None => rest,
        }
    }

    /// Whether the key appears at all — `number` cannot distinguish "absent" from `0`.
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.text.contains(key)
    }
}

/// Целое, которое `sub_40ECD0` читает с хвоста строки параметров: `_STL::basic_istringstream` и
/// один `operator>>` в `int`.
/// **Доказано дизассемблером** (`0x0040ECD0..0x0040EDBC`, по инструкциям): `find(key)`
/// (`0x0040ED09`), `-1` → вернуть `0` (`0x0040ED11 cmp ebx,-1` / `0x0040ED16 xor eax,eax`),
/// `substr(pos + key.size() + 1)` (`0x0040ED27 inc eax` / `0x0040ED28 add eax,ebx` / `0x0040ED34
/// call substr`), затем поток над подстрокой (`0x0040ED4C`) и ровно один `operator>>(int&)`
/// (`0x0040ED80 call [0x68195C]` — тот же целочисленный thunk, которым `sub_5401D0` читает каждую
/// числовую колонку `weapons.txt`). Значение подхватывается на `0x0040ED86 mov esi,[ebp-0xE8]` и
/// возвращается.
/// ⇒ грамматика — `operator>>` и ничего больше: **не более одного знака в начале, затем цифры, и
/// чтение ОСТАНАВЛИВАЕТСЯ на первом не-цифровом символе.** Ранняя остановка — не ошибка, а поток
/// тут же выбрасывается, и хвост просто не виден.
/// Это важно на живых данных: первая версия читателя собирала каждый символ, бывший цифрой *или*
/// `-`, где угодно, и отдавала `parse()`: `"50-60"` давало `0` (собранная `"50-60"` не целое), а
/// оригинал даёт `50`. Диапазон в параметре читался как «нет» вместо нижней границы.
///
/// # Единственное, что НЕ воспроизведено
///
/// При НЕУДАЧНОМ извлечении оригинал оставляет `[ebp-0xE8]` как был — слот кадра до вызова не
/// инициализируется (записи в него в функции нет), поэтому `key(x)` вернёт то, что случайно лежало
/// в слове стека. Порт возвращает `0` — то, что он всегда возвращал и единственное значение,
/// стабильное между запусками. **Вывод:** ни одно шипнутое свойство в этот путь не попадает (за
/// каждой `(` в ключах двух читателей следует число или имя набора, которое читает `string()`, а не
/// `number()`), так что отступление ненаблюдаемо на корпусе, но оно отступление, а не
/// восстановленное поведение.
#[must_use]
pub fn extract_int(text: &str) -> i32 {
    let bytes = text.as_bytes();
    // `skipws` включён по умолчанию, но `Params::new` уже вырезал все пробельные символы
    // (`sub_491DD0`), пропускать нечего.
    let sign_len = usize::from(matches!(bytes.first(), Some(b'-' | b'+')));
    let end = bytes[sign_len..]
        .iter()
        .position(|byte| !byte.is_ascii_digit())
        .map_or(bytes.len(), |offset| sign_len + offset);
    if end == sign_len {
        // Цифр нет вовсе: извлечение не удаётся и ничего не пишет (последний раздел дока).
        return 0;
    }
    // `parse` принимает тот же `[+-]?digits`, что только что отмерено, так что падение возможно
    // лишь на величине вне диапазона — ни одно шипнутое свойство к ней не близко, а поведение
    // оригинала (C++98 `num_get` при переполнении) не измерено.
    text[..end].parse().unwrap_or(0)
}

/// A container's `storage=` property.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageSpec {
    /// `items(<item_sets name>)` — the set whose contents fill the container.
    pub items: String,
    /// `weight(N)` — carrying capacity.
    pub weight: i32,
    /// `wisdom(N)` — the skill needed to open it; `0` means no check.
    pub wisdom: i32,
    /// `experience(N)` — awarded for opening it.
    pub experience: i32,
    /// `respawn(N)` — read by the engine, absent from every shipped map.
    pub respawn: i32,
}

impl StorageSpec {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let params = Params::new(raw);
        StorageSpec {
            items: params.string("items").to_owned(),
            weight: params.number("weight"),
            wisdom: params.number("wisdom"),
            experience: params.number("experience"),
            respawn: params.number("respawn"),
        }
    }
}

/// A terminal's `database=` property: the same shape minus weight and respawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseSpec {
    /// `items(<item_sets name>)` — the set of `info(...)` records the terminal holds.
    pub items: String,
    pub wisdom: i32,
    pub experience: i32,
}

impl DatabaseSpec {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let params = Params::new(raw);
        DatabaseSpec {
            items: params.string("items").to_owned(),
            wisdom: params.number("wisdom"),
            experience: params.number("experience"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_shipped_container() {
        let storage = StorageSpec::parse("items(army_box_2),weight(90)");
        assert_eq!(storage.items, "army_box_2");
        assert_eq!(storage.weight, 90);
        // Отсутствующие ключи читаются как 0, а не ошибка: так у оригинала, а не умолчание,
        // придуманное портом.
        assert_eq!(storage.wisdom, 0);
        assert_eq!(storage.experience, 0);
    }

    #[test]
    fn whitespace_anywhere_is_irrelevant() {
        let storage =
            StorageSpec::parse("wisdom(20), items(penta2_normal), weight(100), experience(100)");
        assert_eq!(storage.items, "penta2_normal");
        assert_eq!(
            (storage.wisdom, storage.weight, storage.experience),
            (20, 100, 100)
        );
    }

    #[test]
    fn order_does_not_matter_because_lookup_is_a_substring_search() {
        let a = StorageSpec::parse("items(x),weight(5)");
        let b = StorageSpec::parse("weight(5),items(x)");
        assert_eq!(a, b);
    }

    #[test]
    fn a_shipped_typo_yields_nothing_rather_than_half_a_container() {
        // `storagg` на двух картах пишет `wisdog(100), itemg(money500),weighg(30),
        // experiencg(360)`; даже поданное сюда, ни один ключ не совпадёт.
        let storage =
            StorageSpec::parse("wisdog(100), itemg(money500),weighg(30), experiencg(360)");
        assert_eq!(storage.items, "");
        assert_eq!(
            (storage.weight, storage.wisdom, storage.experience),
            (0, 0, 0)
        );
    }

    #[test]
    fn a_database_reads_its_own_three_keys() {
        let database = DatabaseSpec::parse("wisdom(50), items(database_03), experience(50)");
        assert_eq!(database.items, "database_03");
        assert_eq!((database.wisdom, database.experience), (50, 50));
    }

    #[test]
    fn has_distinguishes_an_absent_key_from_a_zero_one() {
        let params = Params::new("weight(0)");
        assert_eq!(params.number("weight"), 0);
        assert!(params.has("weight"));
        assert!(!params.has("wisdom"));
    }

    #[test]
    fn an_unterminated_value_runs_to_the_end_like_the_original_substring() {
        assert_eq!(Params::new("items(x").string("items"), "x");
    }

    /// Баг, ради которого читатель переписан: `operator>>` останавливается на ПЕРВОМ не-цифре,
    /// поэтому диапазон читается нижней границей.
    /// Старый читатель собирал `-` откуда угодно и отдавал `"50-60"` в `parse`, тот падал, и
    /// читалось `0`. Закреплены обе стороны: значение оригинала и значение отвергнутой реализации.
    #[test]
    fn a_range_reads_as_its_lower_bound_because_extraction_stops_at_the_dash() {
        assert_eq!(Params::new("weight(50-60)").number("weight"), 50);
        assert_ne!(
            Params::new("weight(50-60)").number("weight"),
            0,
            "the rejected reading: `-` swallowed mid-number, parse fails, key reads as absent"
        );
        assert_ne!(
            Params::new("weight(50-60)").number("weight"),
            -10,
            "and it is not arithmetic on the range either"
        );
        assert_eq!(extract_int("50-60"), 50);
    }

    /// Грамматика `operator>>` с обеих сторон каждой границы: знак необязателен и не больше одного;
    /// цифры идут, пока не кончатся; поток вовсе без цифр ничего не извлекает.
    #[test]
    fn extraction_takes_one_optional_sign_then_digits_and_stops() {
        assert_eq!(extract_int("42"), 42);
        assert_eq!(extract_int("-42"), -42);
        assert_eq!(extract_int("+42"), 42);
        // Останавливается на первой не-цифре, какой бы она ни была.
        assert_eq!(extract_int("42)"), 42);
        assert_eq!(extract_int("42abc"), 42);
        assert_eq!(extract_int("7,items(x)"), 7);
        // Знак в СЕРЕДИНЕ — остановка, а не часть числа.
        assert_eq!(extract_int("1-2"), 1);
        assert_eq!(extract_int("1+2"), 1);
        // Второй знак — не цифра, поэтому останавливает чтение до первой цифры.
        assert_eq!(extract_int("--5"), 0);
        assert_eq!(extract_int("+-5"), 0);
        // Совсем нечего извлекать.
        assert_eq!(extract_int(""), 0);
        assert_eq!(extract_int("-"), 0);
        assert_eq!(extract_int("+"), 0);
        assert_eq!(extract_int(")"), 0);
        assert_eq!(extract_int("abc"), 0);
        // Ведущие нули — такие же цифры; основание десятичное, `010` — десять.
        assert_eq!(extract_int("010"), 10);
        assert_ne!(extract_int("010"), 8, "decimal, not octal");
    }

    /// Отрицательное значение проходит весь путь `Params`, а не только [`extract_int`]: `-` в
    /// начале — единственное место, где старый читатель был прав, и переписывание не должно его
    /// потерять.
    #[test]
    fn a_negative_parameter_still_reads_negative() {
        assert_eq!(Params::new("weight(-30)").number("weight"), -30);
        assert_eq!(Params::new("weight( -30 )").number("weight"), -30);
    }
}
