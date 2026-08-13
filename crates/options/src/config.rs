//! `Config` — the `Options.exe` settings store: three typed dictionaries (int/float/string),
//! keyed by a dotted name, persisted to `system.cfg` as `name "value"` lines.
//!
//! Ported from `Options/faithful/src/core/config.{hpp,cpp}` (itself a reconstruction of
//! `sub_407C20` "DefaultConfig", `sub_406380` "Save" and `sub_404B40`/`sub_404C30`/`sub_406A50`
//! "Load" in `Options.exe`), re-verified against the binary by
//! `docs/audit/recon-options-exe-keys.md`. See that document for per-key evidence; the summary
//! that matters here:
//!
//! - **34 keys**, in the order `sub_407C20` registers them: 26 ints, 7 floats, 1 string.
//! - **Save order is three GROUPS, not one stream**: all ints (lexicographic), then all floats
//!   (lexicographic), then all strings — never merged. `BTreeMap` gives us the lexicographic
//!   order for free within each group.
//! - **Save format**: `%s "%d"\n` / `%s "%f"\n` / `%s "%s"\n`, i.e. `key "value"` with the value
//!   always quoted, floats formatted to 6 decimal places, opened `fopen(path, "wt")` — which on
//!   the original's Windows CRT turns `\n` into `\r\n`. This port writes literal `\r\n` directly
//!   so the output is byte-identical to the captured goldens on every host platform, rather than
//!   relying on a platform text-mode translation the way the C++ reconstruction's native (POSIX)
//!   test build does.
//! - **Load**: a file's value for a key always wins over that key's registered default (call
//!   [`Config::load_defaults`] before [`Config::load`], exactly like every caller in this crate's
//!   tests). A key ends at the first of `=` / space / tab / CR / LF (the quote is never a key
//!   separator, so `key="value"` and `key "value"` parse identically). A value is delimited by
//!   the first `"..."` pair found by scanning forward from there; if either quote is missing
//!   before the buffer ends, [`Config::load`] stops reading the file right there (see its doc
//!   comment) — this is the ORIGINAL's behaviour (`sub_4062E0` returns 0 on a missing quote,
//!   which aborts the whole parse), not the C++ reconstruction's (which keeps going).
use std::collections::BTreeMap;
use std::path::Path;

/// Faithful settings store: three typed dictionaries (int/float/string), persisted to
/// `system.cfg` as `name "value"` lines. See the module docs for the save/load contract.
///
/// `BTreeMap` (rather than `HashMap`) is deliberate: `Config::render`/`save` must emit each
/// group in lexicographic-by-key order to match the original's `std::map` traversal, and
/// `BTreeMap`'s iteration order already is that order for our all-ASCII dotted keys.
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

    /// Parse `key "value"` pairs out of `path` and route each key to whichever typed map already
    /// owns it, overwriting that key's current value. Returns `false` if the file cannot be read.
    ///
    /// # Two deliberate divergences from `Options/faithful/src/core/config.cpp`
    ///
    /// **1. Unknown keys are dropped, not kept.** The C++ reconstruction routes a key it doesn't
    /// recognise into the *string* map anyway (`else setStr(key, val); // unknown -> keep as
    /// string`), so its `save()` writes such keys back out. `docs/audit/recon-options-exe-keys.md`
    /// §5 disassembles the real `sub_406D90`/`sub_406F50`/`sub_406BC0` registrars and shows the
    /// original does the opposite: an unrecognised key from the file sits in a separate "raw" map
    /// (`dword_41116c`) that only a *registrar* call can promote out of, by name, into a typed
    /// map. `Options.exe` registers exactly the 34 keys above and nothing else, so any key the
    /// file carries that isn't one of them is **never promoted and never written back** —
    /// `Options.exe`'s save silently drops it.
    ///
    /// This matters concretely for the 22 keys `kdgame.exe` knows and `Options.exe` doesn't
    /// (`game.movies`, all ten `game.hidden_movement.*` switches, the four `game.sound.*`
    /// volumes, etc. — see `docs/audit/recon-options-exe-keys.md` §2(в)): running `Options.exe`
    /// and saving *erases* every one of them from `system.cfg`, including `game.movies`, which
    /// is not really a setting at all but a bitmask of cutscenes already watched. `kdgame.exe`
    /// re-registers its own defaults for anything missing on its next boot, so this is lossy but
    /// not fatal — it is, however, real behaviour to reproduce, not a bug to "fix" by keeping
    /// unknown keys around. **Do not change this back to keeping unknown keys** — that would
    /// reintroduce the C++ reconstruction's proven-wrong divergence from the shipped binary.
    ///
    /// **2. A missing quote aborts the WHOLE parse, not just that one key.** `sub_4062E0` (the
    /// value reader) scans forward for an opening `"`, then for a closing `"`; per
    /// `docs/audit/recon-options-exe-keys.md` §5, "если кавычки не встретилось до конца буфера —
    /// возвращает 0", and that `0` propagates up as a hard stop of the whole load, not just a
    /// skipped key. The C++ reconstruction instead takes whatever text remains up to EOF as the
    /// value and carries on -- proven wrong the same way the unknown-key handling was. Note the
    /// scan is over the raw BUFFER, with no notion of "line": if a later line happens to contain
    /// a `"` byte, the scanner finds *that* one as the missing quote rather than reaching true
    /// EOF, silently mis-attributing that later line's quote and corrupting whatever comes after
    /// it. That is not a bug in this port -- it is the original parser's actual, byte-level
    /// behaviour, faithfully reproduced.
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
            // The key runs until the NEXT byte from that same separator set -- so `key="value"`
            // (no space around '=') and `key "value"` terminate the key identically, and neither
            // leaves a trailing '=' or space glued onto it (no separate trim step needed: the
            // scan already stopped exactly at the boundary).
            while i < n && !matches!(bytes[i], b'=' | b' ' | b'\t' | b'\r' | b'\n') {
                i += 1;
            }
            let key = String::from_utf8_lossy(&bytes[key_start..i]).into_owned();

            // sub_4062E0: scan forward -- past whatever sits between the key and the value,
            // '=' included -- for the opening quote, then for the closing one. Either one
            // missing before EOF is the original's "return 0" case: stop reading the file here,
            // keeping every key already applied above. See the divergence note above for why
            // this differs from `config.cpp` and why the scan is buffer-wide, not line-wide.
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
            // 6 decimal places, exactly like the original's `%s "%f"\n`. This uses Rust's
            // formatter, which (verified empirically, see the oracle test) rounds a float32
            // sitting exactly on the 6th-decimal boundary the SAME way glibc/macOS libc's
            // printf does (round-half-to-even) -- not a third rounding rule, and still not the
            // original's MSVCR110 round-half-away-from-zero. See
            // `Options/faithful/tests/golden/Options/KNOWN_DIVERGENCES.md`.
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
    /// finds a closing `"`. Here `game.helper`'s value is never closed and the file ends right
    /// there (nothing after it at all), so the abort fires with the value scan still empty-handed:
    /// `game.type` (parsed before the broken line) stays applied, `game.helper` is untouched and
    /// keeps its registered default.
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

    /// Same rule, demonstrated with a THIRD, well-formed line after the broken one: the value
    /// scanner has no notion of "line", so it keeps hunting for `"` straight through
    /// `game.helper`'s missing closer -- into `game.mark_path "0"` on the next line -- and
    /// swallows that line's OWN opening quote as if it were `game.helper`'s closer. The result is
    /// not "abort cleanly at the broken line": it is that `game.mark_path`'s intended `"0"` is
    /// never read as its own key/value pair at all, so it keeps its registered default (`1`, not
    /// `0`) -- the observable "third line does not apply" the audit called for, produced by the
    /// SAME buffer-wide (not line-wide) scan `sub_4062E0` actually performs. `game.helper` itself
    /// picks up whatever garbled text got swallowed, which fails `atoi` and becomes `0` -- also
    /// not its default, which further confirms the file was not silently ignored past that point.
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

    /// The key separator set is `=`, space, tab, CR, LF -- the quote is NOT one of them, but a
    /// key always meets a real separator (here, `=`) before any quote either this crate or the
    /// original ever writes. `key="value"` (no space around `=`) must parse identically to
    /// `key "value"`.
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
