//! `Config` — хранилище настроек `Options.exe`: три типизированных словаря (int/float/string) по
//! точечному имени, файл `system.cfg` строками `name "value"`.
//!
//! Перенос `Options/faithful/src/core/config.{hpp,cpp}` (реконструкция `sub_407C20`
//! «DefaultConfig», `sub_406380` «Save», `sub_404B40`/`sub_404C30`/`sub_406A50` «Load»).
//!
//! - 34 ключа в порядке регистрации `sub_407C20`: 26 int, 7 float, 1 string.
//! - Сохранение тремя ГРУППАМИ (все int, все float, все string), внутри каждой по алфавиту (это
//!   даёт `BTreeMap`). Формат `%s "%d"\n` / `"%f"` (6 знаков) / `"%s"`, значение всегда в кавычках.
//!   Оригинал открывает `fopen(path, "wt")`, то есть `\n` становится `\r\n`; порт пишет `\r\n` явно,
//!   чтобы вывод совпадал с эталоном на любой ОС.
//! - Загрузка: значение из файла всегда побеждает дефолт (сначала `Config::load_defaults`, потом
//!   `Config::load`). Ключ кончается на первом из `=`/пробел/таб/CR/LF, значение — первая пара
//!   `"..."` дальше. Нет кавычки до конца буфера — `Config::load` прекращает чтение: так делает
//!   оригинал (`sub_4062E0` возвращает 0), а реконструкция на C++ продолжала.
use std::collections::BTreeMap;
use std::path::Path;

/// Faithful settings store: three typed dictionaries (int/float/string), persisted to
/// `system.cfg` as `name "value"` lines. See the module docs for the save/load contract.
#[derive(Clone, Debug, Default)]
pub struct Config {
    ints: BTreeMap<String, i32>,
    floats: BTreeMap<String, f32>,
    strs: BTreeMap<String, String>,
}

impl Config {
    /// An empty store: no keys registered yet. Call [`Self::load_defaults`] before reading any
    /// value, exactly as every caller in `Options.exe` does (`sub_407C20` runs once at dialog
    /// init, before the dialog ever reads a setting).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register all 34 variables with their type and default value, in `sub_407C20`'s own
    /// registration order (kept here purely so this table can be diffed line-by-line against
    /// the disassembly in `docs/audit/recon-options-exe-keys.md`).
    pub fn load_defaults(&mut self) {
        // --- ints (sub_406D90), 26 ---
        self.set_int("system.video.driver", 0);
        self.set_int("system.video.device", 0);
        self.set_int("system.video.width", 1024);
        self.set_int("system.video.height", 768);
        self.set_int("system.video.bpp", 16);
        self.set_int("system.video.freq", 85);
        self.set_int("system.video.texquality", 0);
        self.set_int("system.video.mipmap", -1);
        self.set_int("system.video.windowed", 0);
        self.set_int("system.video.intel", 0);
        self.set_int("system.video.reflection", 1);
        self.set_int("system.sound.type", 0);
        self.set_int("system.video.triple", 0);
        self.set_int("system.video.shadowquality", 6);
        self.set_int("system.video.usecompressing", 0);
        self.set_int("system.video.tl_optimization", 0);
        self.set_int("system.video.lightmaps", 1);
        self.set_int("game.environment", 1);
        self.set_int("game.dynamic_lights", 1);
        self.set_int("game.mark_path", 1);
        self.set_int("game.mark_lands", 1);
        self.set_int("game.mark_exit_zone", 1);
        self.set_int("game.mark_wave_front", 1);
        self.set_int("game.marks_on_walls", 1);
        self.set_int("game.helper", 1);
        self.set_int("game.type", 2);
        // --- floats (sub_406F50), 7 ---
        self.set_float("system.input.sensitivity", 1.7);
        self.set_float("system.video.gamma", 1.0);
        self.set_float("system.video.effectsquality", 1.0);
        self.set_float("system.net.refreshtime", 10.0);
        self.set_float("game.anispeed", 3.0);
        self.set_float("game.camera_speed", 1.0);
        self.set_float("game.animaquality", 1.0);
        // --- strings (sub_406BC0), 1 ---
        self.set_str("game.mod", "");
    }

    /// The stored value for `key`, or `default` if the key was never set (registered default
    /// missing, or never loaded).
    #[must_use]
    pub fn get_int(&self, key: &str, default: i32) -> i32 {
        self.ints.get(key).copied().unwrap_or(default)
    }
    #[must_use]
    pub fn get_float(&self, key: &str, default: f32) -> f32 {
        self.floats.get(key).copied().unwrap_or(default)
    }
    #[must_use]
    pub fn get_str<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.strs.get(key).map_or(default, String::as_str)
    }

    /// `sub_406D90` — sets/creates an int key.
    pub fn set_int(&mut self, key: &str, v: i32) {
        self.ints.insert(key.to_string(), v);
    }
    /// `sub_406F50` — sets/creates a float key.
    pub fn set_float(&mut self, key: &str, v: f32) {
        self.floats.insert(key.to_string(), v);
    }
    /// `sub_406BC0` — sets/creates a string key.
    pub fn set_str(&mut self, key: &str, v: &str) {
        self.strs.insert(key.to_string(), v.to_string());
    }

    #[must_use]
    pub fn has_int(&self, key: &str) -> bool {
        self.ints.contains_key(key)
    }
    #[must_use]
    pub fn has_float(&self, key: &str) -> bool {
        self.floats.contains_key(key)
    }
    #[must_use]
    pub fn has_str(&self, key: &str) -> bool {
        self.strs.contains_key(key)
    }

    /// Разобрать пары `key "value"` из `path`: ключ уходит в тот типизированный словарь, который им
    /// владеет, и перезаписывает значение. `false`, если файл не прочитан.
    ///
    /// # Два намеренных отличия от `Options/faithful/src/core/config.cpp`
    ///
    /// 1. Неизвестные ключи отбрасываются, а не хранятся. Реконструкция клала их в словарь строк и
    ///   писала обратно; настоящие регистраторы `sub_406D90`/`sub_406F50`/`sub_406BC0` держат такой
    ///   ключ в отдельной «сырой» карте (`dword_41116c`), откуда его достаёт только вызов
    ///   регистратора по имени. `Options.exe` регистрирует ровно 34 ключа, поэтому остальное при
    ///   сохранении пропадает — в том числе 22 ключа `kdgame.exe` (`game.movies` — маска
    ///   просмотренных роликов, `game.hidden_movement.*`, `game.sound.*`). **Не возвращать хранение
    ///   неизвестных ключей.**
    ///
    /// 2. Нет кавычки — обрывается ВЕСЬ разбор, а не один ключ: `sub_4062E0` ищет открывающую,
    ///   затем закрывающую `"` по всему буферу (не по строке), без них возвращает 0. Если ниже
    ///   встретится чужая `"`, сканер примет её за недостающую — это побайтное поведение оригинала,
    ///   не ошибка порта.
    #[must_use]
    pub fn load(&mut self, path: &Path) -> bool {
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        let n = bytes.len();
        let mut i = 0usize;
        while i < n {
            // Skip separators before the key: '=' ' ' '\t' '\r' '\n' -- sub_406240's own
            // separator set (the quote is deliberately absent from it).
            while i < n && matches!(bytes[i], b'=' | b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            if i >= n {
                break;
            }
            let key_start = i;
            // Ключ идёт до следующего байта из того же набора разделителей, поэтому `key="value"` и
            // `key "value"` кончаются одинаково, без отдельной обрезки.
            while i < n && !matches!(bytes[i], b'=' | b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            let key = String::from_utf8_lossy(&bytes[key_start..i]).into_owned();

            // sub_4062E0: scan forward -- past whatever sits between the key and the value, '='
            // included -- for the opening quote, then for the closing one. Either one missing
            // before EOF is the original's "return 0" case: stop reading the file here, keeping
            // every key already applied above.
            while i < n && bytes[i] != b'"' {
                i += 1;
            }
            if i >= n {
                break; // no opening quote before EOF
            }
            i += 1; // opening quote
            let val_start = i;
            while i < n && bytes[i] != b'"' {
                i += 1;
            }
            if i >= n {
                break; // no closing quote before EOF
            }
            let val = String::from_utf8_lossy(&bytes[val_start..i]).into_owned();
            i += 1; // closing quote

            if key.is_empty() {
                continue;
            }
            if self.has_int(&key) {
                self.set_int(&key, c_atoi(&val));
            } else if self.has_float(&key) {
                self.set_float(&key, c_atof(&val));
            } else if self.has_str(&key) {
                self.set_str(&key, &val);
            }
            // else: unknown key -- dropped. See the doc comment above.
        }
        true
    }

    /// Exactly what [`Self::save`] writes, without touching a file. Exposed so the differential
    /// oracle test can byte-compare it against a captured `expected.cfg` directly.
    #[must_use]
    pub fn render(&self) -> String {
        let mut out = String::new();
        for (k, v) in &self.ints {
            out.push_str(k);
            out.push_str(" \"");
            out.push_str(itoa(*v).as_str());
            out.push_str("\"\r\n");
        }
        for (k, v) in &self.floats {
            out.push_str(k);
            out.push_str(" \"");
            // 6 знаков, как `%s "%f"\n` оригинала. Форматтер Rust округляет float32 на границе 6-го
            // знака так же, как printf в glibc/macOS (до чётного), а не как MSVCR110 (от нуля) —
            // проверено оракл-тестом.
            out.push_str(&format!("{v:.6}"));
            out.push_str("\"\r\n");
        }
        for (k, v) in &self.strs {
            out.push_str(k);
            out.push_str(" \"");
            out.push_str(v); // no escaping -- neither does the original.
            out.push_str("\"\r\n");
        }
        out
    }

    /// Write ints (`%s "%d"`), then floats (`%s "%f"`), then strings (`%s "%s"`), CRLF-terminated
    /// — `sub_406380`'s own three-pass order. Returns `false` if the file cannot be written.
    #[must_use]
    pub fn save(&self, path: &Path) -> bool {
        std::fs::write(path, self.render()).is_ok()
    }
}

/// `%d`-friendly int-to-string (avoids pulling in a formatting crate for the one-liner
/// `format!("{v}")` already is -- kept as a named function so [`Config::render`]'s three loops
/// read the same shape).
fn itoa(v: i32) -> String {
    v.to_string()
}

/// A permissive integer parse matching C's `atoi`: skip leading whitespace, take an optional
/// sign, take digits until a non-digit, and default to `0` on anything that yields no digits at
/// all (never panics, never rejects trailing garbage the way `str::parse` would).
fn c_atoi(s: &str) -> i32 {
    let s = s.trim_start();
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let neg = matches!(bytes.first(), Some(b'-'));
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    let digits_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if digits_start == i {
        return 0;
    }
    let magnitude: i64 = s[digits_start..i].parse().unwrap_or(0);
    let signed = if neg { -magnitude } else { magnitude };
    signed.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// A permissive float parse matching C's `atof`: scan the longest valid-looking decimal-float
/// prefix (optional sign, digits, optional `.digits`, optional exponent) and parse just that
/// prefix, defaulting to `0.0` if the prefix is empty (never panics, never rejects trailing
/// garbage).
fn c_atof(s: &str) -> f32 {
    let s = s.trim_start();
    let bytes = s.as_bytes();
    let mut i = 0usize;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        i += 1;
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i < bytes.len() && matches!(bytes[i], b'e' | b'E') {
        let mut j = i + 1;
        if j < bytes.len() && matches!(bytes[j], b'+' | b'-') {
            j += 1;
        }
        let exp_digits_start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_digits_start {
            i = j;
        }
    }
    s[..i].parse::<f32>().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_disassembled_table_exactly() {
        let mut c = Config::new();
        c.load_defaults();
        assert_eq!(c.get_int("system.video.bpp", -1), 16);
        assert_eq!(c.get_int("system.video.freq", -1), 85);
        assert_eq!(c.get_float("system.video.gamma", -1.0), 1.0);
        assert_eq!(c.get_float("game.anispeed", -1.0), 3.0);
        assert_eq!(c.get_float("game.camera_speed", -1.0), 1.0);
        assert_eq!(c.get_float("system.net.refreshtime", -1.0), 10.0);
        assert_eq!(c.get_int("system.video.usecompressing", -1), 0);
        assert_eq!(c.get_int("system.video.tl_optimization", -1), 0);
        assert_eq!(c.get_str("game.mod", "?"), "");
    }

    #[test]
    fn thirty_four_keys_no_duplicates() {
        let mut c = Config::new();
        c.load_defaults();
        assert_eq!(c.ints.len() + c.floats.len() + c.strs.len(), 34);
    }

    #[test]
    fn render_groups_ints_then_floats_then_strings_lexicographically() {
        let mut c = Config::new();
        c.load_defaults();
        let text = c.render();
        let keys: Vec<&str> = text.lines().map(|l| l.split(' ').next().unwrap()).collect();
        // 26 ints, 7 floats, 1 string, each block sorted -- and not a single merged stream
        // (game.animaquality, a float key, must NOT be first: it would be if the write were one
        // lexicographic pass over all 34 keys).
        assert_eq!(keys.len(), 34);
        assert_ne!(keys[0], "game.animaquality");
        assert!(keys[..26].windows(2).all(|w| w[0] < w[1]));
        assert!(keys[26..33].windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn load_lets_the_file_win_over_the_default() {
        let mut c = Config::new();
        c.load_defaults();
        let tmp = std::env::temp_dir().join("options_config_unit_test_load_wins.cfg");
        std::fs::write(&tmp, "game.type \"0\"\r\n").unwrap();
        assert!(c.load(&tmp));
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(c.get_int("game.type", -1), 0);
        // an omitted key keeps its registered default
        assert_eq!(c.get_float("game.anispeed", -1.0), 3.0);
    }

    #[test]
    fn load_drops_keys_the_registry_never_saw() {
        let mut c = Config::new();
        c.load_defaults();
        let tmp = std::env::temp_dir().join("options_config_unit_test_unknown_key.cfg");
        // game.movies is real kdgame.exe data Options.exe never registers.
        std::fs::write(&tmp, "game.movies \"7\"\r\ngame.type \"1\"\r\n").unwrap();
        assert!(c.load(&tmp));
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(c.get_int("game.type", -1), 1);
        assert!(!c.has_int("game.movies"));
        assert!(!c.has_str("game.movies"));
        assert!(!c.render().contains("game.movies"));
    }

    /// `sub_4062E0` returns 0 -- and the whole load stops -- when the buffer runs out before it
    /// finds a closing `"`.
    #[test]
    fn load_stops_the_whole_parse_at_a_genuinely_unterminated_quote() {
        let mut c = Config::new();
        c.load_defaults();
        let tmp = std::env::temp_dir().join("options_config_unit_test_eof_abort.cfg");
        std::fs::write(
            &tmp,
            "game.type \"1\"\r\ngame.helper \"unterminated to true eof",
        )
        .unwrap();
        assert!(c.load(&tmp));
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(
            c.get_int("game.type", -1),
            1,
            "the key before the break stays applied"
        );
        assert_eq!(
            c.get_int("game.helper", -1),
            1,
            "the key whose quote never closes keeps its registered default"
        );
    }

    /// Тот же закон на третьей, правильной строке: сканер не знает про строки и принимает
    /// открывающую кавычку `game.mark_path "0"` за закрывающую для `game.helper` (`sub_4062E0` ищет
    /// `"` по всему буферу). Итог: `game.mark_path` остаётся с дефолтом (`1`), `game.helper`
    /// получает мусор (`atoi` даёт 0).
    #[test]
    fn an_unterminated_quote_can_swallow_a_later_well_formed_lines_own_quote() {
        let mut c = Config::new();
        c.load_defaults();
        let tmp = std::env::temp_dir().join("options_config_unit_test_eof_abort_3line.cfg");
        std::fs::write(
            &tmp,
            "game.type \"1\"\r\ngame.helper \"unterminated\r\ngame.mark_path \"0\"\r\n",
        )
        .unwrap();
        assert!(c.load(&tmp));
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(c.get_int("game.type", -1), 1);
        assert_eq!(
            c.get_int("game.mark_path", -1),
            1,
            "game.mark_path's own \"0\" was consumed as game.helper's closing quote, so it never \
             applies and the registered default (1) survives"
        );
    }

    /// The key separator set is `=`, space, tab, CR, LF -- the quote is NOT one of them, but a key
    /// always meets a real separator (here, `=`) before any quote either this crate or the original
    /// ever writes.
    #[test]
    fn load_accepts_a_key_terminated_by_bare_equals_with_no_surrounding_space() {
        let mut c = Config::new();
        c.load_defaults();
        let tmp = std::env::temp_dir().join("options_config_unit_test_bare_equals.cfg");
        std::fs::write(&tmp, "system.video.bpp=\"32\"\r\n").unwrap();
        assert!(c.load(&tmp));
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(c.get_int("system.video.bpp", -1), 32);
    }
}
