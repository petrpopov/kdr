//! The engine's dotted-key settings registry, and the `system.cfg` overlay on top of it.
//!
//! # The registry is the source of defaults, NOT the file
//!
//! `sub_4908A0` (`0x4908A0`) registers **56 keys with their default values** at boot, through three
//! typed registrars — `sub_48FC80(key, int)`, `sub_48FFC0(key, float)`, `sub_48F920(key, str)` —
//! and `system.cfg` is then layered over that. Readers ask by key (`sub_48F550`), and a key the
//! file does not mention resolves to its REGISTERED default.
//!
//! ⛔ That distinction is not cosmetic, and getting it wrong has already cost this port a working
//! feature. A machine with no `system.cfg` at all -- how the game ships -- resolves every key to
//! the registered default; earlier revisions of this port read "the key is absent" as "the value is
//! zero / the default is unrecoverable" and hard-coded a guess. For `game.hidden_movement.*` that
//! guess was `0` against a real default of `1`, which is why the camera never followed anybody —
//! see [`crate::logic::hidden_movement`].
//!
//! # The file is not `<game dir>/system.cfg`
//!
//! `sub_48F270` resolves the settings file through `SHGetSpecialFolderLocation(CSIDL_APPDATA)` +
//! `"KDRemaster"` + `"system.cfg"` -- i.e. `%APPDATA%\KDRemaster\system.cfg`, a per-user profile
//! path, never the game's own install directory. `Options.exe` (the standalone settings dialog)
//! builds the identical path, so the two programs share one file. [`config_dir`] is this port's
//! cross-platform translation of that CSIDL, and [`SystemConfig::load`]/[`SystemConfig::save`] are
//! the only things in this crate that should ever touch it.
//!
//! A `system.cfg` sitting in the game's install directory (an earlier revision of this port read
//! `<base>/system.cfg`) is not the file either program reads or writes; if one exists there it is a
//! hand-made artifact, not the engine's own state.
//!
//! # File format and its three quirks
//!
//! `sub_48F120` writes one `key "value"` pair per line: `%s "%d"\n` / `%s "%f"\n` (six digits after
//! the point) / `%s "%s"\n`, opened `"wt"` so every `\n` becomes `\r\n` on disk, EVERY registered
//! key in one lexicographically ordered stream (a `std::map<string,...>` walked in key order), not
//! only the ones a session touched. See [`SystemConfig::serialize`].
//!
//! The reader is two hand-rolled tokenizers, `sub_48EFE0` (key) and `sub_48F080` (value), driven by
//! `sub_48F810`'s loop -- and this port's [`SystemConfig::parse`] reproduces all three of their
//! quirks exactly, not "made safe":
//!
//! - a key token that runs into the end of the buffer without ever hitting a trailing whitespace
//!   byte is not recovered -- the whole parse ends there (`sub_48EFE0`, `0x48F03D`);
//! - the value tokenizer's search for the OPENING `"` never examines the buffer's very last byte
//!   (`sub_48F080`, `0x48F0A3: cmp ecx, len-1`); a lone `"` sitting there is never found;
//! - the value scan is destructive and does not stop at a line break: on failure it leaves the
//!   cursor consumed near the end of the buffer (dropping the current line WITHOUT rewinding to
//!   retry as a fresh key, `sub_48F810` @ `0x48F889..0x48F8DD`), and on success it happily grabs the
//!   FIRST `"..."` pair anywhere ahead, even one that lexically belongs to a different key several
//!   lines down. An entirely unquoted file parses to nothing; an unquoted line followed later by a
//!   quoted one steals that quoted value for itself instead of the key it actually belongs to.
//!
//! These are not bugs this port softens. A hand-edited `system.cfg` that trips one of them must
//! misbehave exactly the way the original does.
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

/// A registered default, carrying the type the original's registrar gave it.
///
/// The three variants are exactly the three registrars of `sub_4908A0`: `sub_48FC80` (int),
/// `sub_48FFC0` (float), `sub_48F920` (string).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    Int(i64),
    Float(f32),
    Str(&'static str),
}

/// `sub_4908A0`'s registration list, **in its own order**, so this table can be diffed against the
/// disassembly line by line.
///
/// Every value here is read off the instruction stream (`tools/pe_disasm.py`, `0x4908A0..0x490BA9`),
/// not off the Hex-Rays listing: the integers are the literal `push` operands and the floats are the
/// literal `mov dword ptr [esp], <bits>` patterns (`0x3fd9999a` = `1.7f`, `0x3f4ccccd` = `0.8f`,
/// `0x3fc00000` = `1.5f`, `0x3e19999a` = `0.15f`, `0x3dcccccd` = `0.1f`, `0x40400000` = `3.0f`).
///
/// ⚠️ Two entries are string keys whose default is the empty string built at `unk_6820FC`
/// (`game.mod`) and the literal `"Player"` (`game.player`).
///
/// # ⛔ Keys nothing reads — do NOT "wire them up"
///
/// Registering a key is not the same as using it. The 2026-08-13 reader sweep
/// (`docs/audit/recon-config-readers.md`) took the FULL xref list of each key's string literal out
/// of IDA's `strings.tsv` — which includes functions Hex-Rays never decompiled, so "the only xref
/// is `sub_4908A0`" is a proof of absence, not a failed search — and found seven keys with no
/// reader anywhere in `kdgame.exe`:
///
/// | key | state |
/// |---|---|
/// | `system.sound.type` | registered (`0`), never read, never written |
/// | `system.sound.update_freq` | registered (`1.0`), dead |
/// | `system.sound.themes` | registered (`1`), **READ — метка «dead» снята KDR-46 (2026-09-07)**:
///   загрузчик тем `sub_558480` зовёт `sub_522910(7)`, а слот 7 таблицы `off_7035F8` — строка
///   `system.sound.themes` (`[ДАН]` дамп таблицы); 0 полностью гасит музыку. Строковый xref этого
///   видеть не мог: читатель берёт ключ ПО ИНДЕКСУ, без строки |
/// | `game.cursor_refreshtime` | registered (`0.15`), dead |
/// | `game.show_fos` | registered (`0`), dead |
/// | `game.show_banner` | registered (`0`), dead |
/// | `game.helper` | WRITTEN by `sub_47A1F0` (`1` on first hint shown), never read |
///
/// And one key that is registered here but is **not a setting at all**: `game.movies` is a bitmask
/// of watched cutscenes. `sub_40C790` tests bit `i` per row of the movie table, and `sub_40C880`
/// does a read-modify-write (`sub_48FC80("game.movies", (1 << i) | old)`) when a movie plays. It is
/// save-game-shaped progress living in the config file, so anything that "applies" it as an option
/// is wrong by construction.
///
/// Three of these have plausible-sounding names (`system.sound.*`) and would be easy to hook to
/// this port's `muffle` layer on the assumption the original does. It does not — с одной
/// поправкой KDR-46: `system.sound.themes` оригинал ЧИТАЕТ (см. выше). The audit's absence proof
/// stands for the rest of `kdgame.exe`: not for `Options.exe` or the DLLs.
pub const DEFAULTS: &[(&str, Setting)] = &[
    ("system.video.driver", Setting::Int(0)),
    ("system.video.device", Setting::Int(0)),
    ("system.video.width", Setting::Int(1024)),
    ("system.video.height", Setting::Int(768)),
    ("system.video.bpp", Setting::Int(32)),
    ("system.video.freq", Setting::Int(0)),
    ("system.video.windowed", Setting::Int(0)),
    ("system.video.intel", Setting::Int(0)),
    ("system.video.reflection", Setting::Int(1)),
    ("system.input.sensitivity", Setting::Float(1.7)),
    ("system.sound.type", Setting::Int(0)),
    ("system.sound.update_freq", Setting::Float(1.0)),
    ("system.sound.themes", Setting::Int(1)),
    ("game.sound.voicesvol", Setting::Int(50)),
    ("game.sound.ambientvol", Setting::Int(50)),
    ("game.sound.effectsvol", Setting::Int(50)),
    ("game.sound.musicvol", Setting::Int(50)),
    ("system.video.gamma", Setting::Float(0.8)),
    ("system.video.triple", Setting::Int(0)),
    ("system.video.effectsquality", Setting::Float(1.0)),
    ("system.video.tl_optimization", Setting::Int(1)),
    ("system.video.lightmaps", Setting::Int(1)),
    ("game.anispeed", Setting::Float(1.5)),
    ("game.animaquality", Setting::Float(1.0)),
    ("game.cursor_refreshtime", Setting::Float(0.15)),
    ("game.marks_on_walls", Setting::Int(1)),
    ("game.dynamic_lights", Setting::Int(1)),
    ("game.environment", Setting::Int(1)),
    ("game.camera_speed", Setting::Float(1.5)),
    ("system.video.texquality", Setting::Int(0)),
    ("system.video.mipmap", Setting::Int(-1)),
    ("system.video.usecompressing", Setting::Int(1)),
    ("system.net.refreshtime", Setting::Float(3.0)),
    ("game.player", Setting::Str("Player")),
    ("system.video.shadowrate", Setting::Float(0.1)),
    ("system.video.shadowquality", Setting::Int(6)),
    ("game.mark_wave_front", Setting::Int(1)),
    ("game.mark_exit_zone", Setting::Int(1)),
    ("game.mark_path", Setting::Int(1)),
    ("game.mark_lands", Setting::Int(1)),
    ("game.show_fos", Setting::Int(0)),
    ("game.show_banner", Setting::Int(0)),
    ("game.movies", Setting::Int(0)),
    ("game.mod", Setting::Str("")),
    ("game.helper", Setting::Int(1)),
    ("game.type", Setting::Int(2)),
    ("game.hidden_movement.enemy_related.move", Setting::Int(1)),
    ("game.hidden_movement.enemy_related.shoot", Setting::Int(1)),
    ("game.hidden_movement.friend_related.move", Setting::Int(1)),
    ("game.hidden_movement.friend_related.shoot", Setting::Int(1)),
    ("game.hidden_movement.neutral_related.move", Setting::Int(1)),
    (
        "game.hidden_movement.neutral_related.shoot",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_vehicles.move",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_vehicles.shoot",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_humans_traders.move",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_humans_traders.shoot",
        Setting::Int(1),
    ),
];

/// The registered default for `key`, or `None` if `sub_4908A0` never registered it.
#[must_use]
pub fn registered_default(key: &str) -> Option<Setting> {
    DEFAULTS
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value)
}

#[derive(Clone, Debug, Default)]
pub struct SystemConfig {
    kv: HashMap<String, String>,
}

/// The subset of settings the boot path consumes (with defaults baked in).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoConfig {
    pub driver: i64,
    pub device: i64,
    pub bpp: i64,
    pub freq: i64,
    pub windowed: bool,
    pub triple: bool,
    /// `system.video.lightmaps` — whether the per-level baked lightmap atlas is loaded and
    /// multiplied over the base texture. `sub_4908A0` defaults it to 1, and `sub_4B2E00` drops the
    /// `map $lightmap` shader stage when it is 0.
    pub lightmaps: bool,
    /// `system.video.gamma` — the exponent of the whole-screen hardware gamma ramp the original
    /// uploads via `IDirectDrawGammaControl::SetGammaRamp` once per apply (recon
    /// `LIGHTING-AND-GAMMA.md` Q2, `sub_4ACDA0` @ `0x4acda0`, default `sub_48FFC0("system.video.gamma",
    /// 1061997773 /* = 0.8f */)`). Already clamped to `[GAMMA_MIN, GAMMA_MAX]` here, exactly as
    /// `sub_4ACDA0` clamps its `a3` argument before storing it into `dword_6F3640`, so every other
    /// reader of this field can use it directly as the ramp exponent's denominator.
    pub gamma: f32,
    /// `system.video.effectsquality` — the one global multiplier every particle system scales its
    /// count by: `MaxPartNum * effects_quality + base` (recon @ `0x409EC0`). `sub_4908A0` defaults
    /// it to `1.0` and the options slider clamps it to `[0,1]` in steps of `0.025`.
    ///
    /// **Divergence, deliberate.** The original never applies the stored value at startup: its
    /// options screen only feeds the file's value back into the slider WIDGET (`sub_47FFE0` →
    /// `sub_4BD980`, which repaints and returns without calling the handler), so the field keeps its
    /// constructor default of `1.0` until the player drags the slider in that session. The port
    /// honours the file instead, which is a strict superset: at the shipped default of `1.0` — and
    /// with no `system.cfg` at all, which is how the game ships — behaviour is identical.
    pub effects_quality: f32,
    /// `system.video.shadowrate` — the minimum interval, in seconds, between two silhouette
    /// rebuilds for one character's shadow (`level/shadow_pass.rs`). Default `0.1`, per this
    /// setting's documented base period; `sub_43D260` multiplies that period by 1.0/10.0/1000.0
    /// depending on a per-owner render-state flag this port has no shipped-data source for, so
    /// that multiplier is NOT modeled here — see `oracle/KNOWN_DIVERGENCES.md`.
    pub shadow_rate: f32,
}

/// `sub_4ACDA0`'s clamp on the config value, applied before it is ever used as the ramp exponent's
/// denominator (`dword_6F3640 = a3 < 0.5 ? 0.5 : (a3 > 6.0 ? 6.0 : a3)`).
pub const GAMMA_MIN: f32 = 0.5;
pub const GAMMA_MAX: f32 = 6.0;

/// The options slider's own clamp on `system.video.effectsquality` (`sub_4BD980`). The setter
/// itself does not clamp -- unlike its neighbours -- so this is the only bound the original has.
pub const EFFECTS_QUALITY_MIN: f32 = 0.0;
pub const EFFECTS_QUALITY_MAX: f32 = 1.0;

impl Default for VideoConfig {
    fn default() -> Self {
        // Every field below is `sub_4908A0`'s registered default (see `DEFAULTS`) EXCEPT one.
        //
        // ⚠️ **`windowed` is a deliberate divergence, and it is the only one.** The original
        // registers `system.video.windowed` as `0`, i.e. full screen; this port boots windowed so a
        // developer run cannot lock the desktop. Resolution is not read from the config at all in
        // either build -- `sub_46BCE0` pins 800×600 -- so `width`/`height` have no field here.
        Self {
            driver: 0,
            device: 0,
            bpp: 32,
            freq: 0,
            windowed: true,
            triple: false,
            lightmaps: true,
            gamma: 0.8,
            effects_quality: 1.0,
            shadow_rate: 0.1,
        }
    }
}

/// The options slider's own clamp on `system.video.shadowrate`: a period of `0.0` or less would
/// make [`crate::level::shadow_pass::ShadowPass::update`]'s throttle always due (rebuild every
/// frame), and a negative value has no meaning at all as a period, so this floors it just above
/// zero rather than letting a hand-edited `system.cfg` produce a nonsensical negative wait.
pub const SHADOW_RATE_MIN: f32 = 0.0;

/// A whitespace byte the original's tokenizers treat as a separator: space, tab, CR, LF.
fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

/// `sub_48EFE0` (`0x48EFE0`): a key token. Skips leading whitespace, then takes bytes up to the
/// next whitespace byte.
///
/// ⛔ Quirk, reproduced deliberately: if the token runs into the end of the buffer without ever
/// hitting a *trailing* whitespace byte (`0x48F03D: cmp eax,[edi+0x1C]; jne`), this returns `None`
/// even though every byte from the token's start to the end of the buffer unambiguously belongs to
/// it. A file whose last line has no trailing line break loses its last key outright -- see
/// [`loses_the_last_key_when_the_file_has_no_trailing_newline`][test] below.
///
/// [test]: tests::loses_the_last_key_when_the_file_has_no_trailing_newline
fn read_key(buf: &[u8], pos: &mut usize) -> Option<String> {
    let len = buf.len();
    while *pos < len && is_ws(buf[*pos]) {
        *pos += 1;
    }
    let start = *pos;
    while *pos < len && !is_ws(buf[*pos]) {
        *pos += 1;
    }
    if *pos >= len {
        return None;
    }
    Some(String::from_utf8_lossy(&buf[start..*pos]).into_owned())
}

/// `sub_48F080` (`0x48F080`): a value token -- an opening `"`, bytes copied verbatim, a closing `"`.
///
/// ⛔ Two quirks, reproduced deliberately, not softened:
///
/// - **the search for the OPENING quote never examines the buffer's very last byte** — the boundary
///   is `len - 1`, not `len` (`0x48F0A3: mov eax,[edi+0x1C]; dec eax; cmp ecx,eax; je`). A `"`
///   sitting alone at the final byte of the buffer is never found -- see
///   [`never_finds_an_opening_quote_sitting_in_the_buffers_last_byte`][t1] below.
/// - **the cursor moves destructively even when the scan fails**: every byte the opening-quote scan
///   looked at is consumed, so a failed read leaves `*pos` at the boundary it bailed at, not back
///   where the value token started -- see
///   [`a_failed_value_read_still_advances_the_cursor`][t2] below, and
///   [`an_entirely_unquoted_file_parses_to_nothing`][t3] for the emergent effect that has on
///   [`SystemConfig::parse`]'s loop.
///
/// [t1]: tests::never_finds_an_opening_quote_sitting_in_the_buffers_last_byte
/// [t2]: tests::a_failed_value_read_still_advances_the_cursor
/// [t3]: tests::an_entirely_unquoted_file_parses_to_nothing
fn read_value(buf: &[u8], pos: &mut usize) -> Option<String> {
    let len = buf.len();
    // The opening-quote scan never looks at buf[len - 1].
    let bound = len.saturating_sub(1);
    while *pos < bound && buf[*pos] != b'"' {
        *pos += 1;
    }
    if *pos >= bound {
        *pos = bound;
        return None;
    }
    *pos += 1; // skip the opening quote
    let start = *pos;
    while *pos < len && buf[*pos] != b'"' {
        *pos += 1;
    }
    if *pos >= len {
        return None;
    }
    let value = String::from_utf8_lossy(&buf[start..*pos]).into_owned();
    *pos += 1; // skip the closing quote
    Some(value)
}

/// Environment override for [`config_dir`]. Exists so tests -- and manual verification -- can point
/// the reader/writer at a scratch directory instead of the real per-user profile path. Never used
/// by anything that ships to a player; only the three `KDR_CONFIG_DIR`-setting tests in this module
/// and a developer's own shell touch it.
pub const CONFIG_DIR_OVERRIDE_VAR: &str = "KDR_CONFIG_DIR";

/// Where `sub_48F270` resolves `system.cfg`'s directory to, translated per-platform with no new
/// dependency (`std::env` + `PathBuf` only):
///
/// - Windows: `%APPDATA%\KDRemaster` -- the literal directory `SHGetSpecialFolderLocation(CSIDL_APPDATA)`
///   resolves to on that OS;
/// - macOS: `~/Library/Application Support/KDRemaster` -- the platform's own analogue of "the
///   user's roaming app-data root";
/// - every other Unix: `$XDG_CONFIG_HOME/KDRemaster`, falling back to `~/.config/KDRemaster` when
///   `XDG_CONFIG_HOME` is unset, per the XDG base-directory convention Linux/BSD desktops expect.
///
/// Set [`CONFIG_DIR_OVERRIDE_VAR`] (`KDR_CONFIG_DIR`) to bypass all of the above outright.
#[must_use]
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(CONFIG_DIR_OVERRIDE_VAR) {
        return PathBuf::from(dir);
    }
    platform_config_dir()
}

#[cfg(target_os = "windows")]
fn platform_config_dir() -> PathBuf {
    let appdata = std::env::var_os("APPDATA").unwrap_or_else(|| OsString::from("."));
    PathBuf::from(appdata).join("KDRemaster")
}

#[cfg(target_os = "macos")]
fn platform_config_dir() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_else(|| OsString::from("."));
    PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("KDRemaster")
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn platform_config_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("KDRemaster");
    }
    let home = std::env::var_os("HOME").unwrap_or_else(|| OsString::from("."));
    PathBuf::from(home).join(".config").join("KDRemaster")
}

/// [`config_dir`]`().join("system.cfg")` -- the one path [`SystemConfig::load`] reads and
/// [`SystemConfig::save`] writes.
#[must_use]
pub fn file_path() -> PathBuf {
    config_dir().join("system.cfg")
}

// -- The registry singleton ------------------------------------------------------------------

/// ≙ `dword_70D90C`, the ONE settings registry of the original process: `sub_48F550` reads it,
/// `sub_48FC80`/`sub_48FFC0` write it, `sub_4908A0` seeds it with 56 defaults at boot and
/// `sub_48F120` dumps it whole to the file.
static REGISTRY: OnceLock<Mutex<SystemConfig>> = OnceLock::new();

/// The process-wide settings registry, loading `system.cfg` on first touch.
///
/// ⛔ **There must be exactly one.** Before this existed, `shell::app::run` loaded the file once and
/// handed CLONES to the scenes, then wrote its OWN stale clone back out on shutdown -- so a setting
/// the options screen had just written to the file was overwritten by a value from before the game
/// started. Anything that mutates settings must go through this; a `SystemConfig` passed by
/// reference into a subsystem (the options screen, the level) stays a plain value so that subsystem
/// remains testable without the global.
#[must_use]
pub fn registry() -> &'static Mutex<SystemConfig> {
    REGISTRY.get_or_init(|| Mutex::new(SystemConfig::load()))
}

/// Seed [`registry`] explicitly, ≙ `sub_4908A0` + the file overlay running before anything reads a
/// key. Called once from [`crate::shell::app::run`]; also how a test pins the registry to a known
/// state instead of whatever the developer's profile happens to hold.
pub fn init_registry(config: SystemConfig) {
    match REGISTRY.get() {
        Some(lock) => *lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = config,
        None => {
            // A losing race here would mean two threads booted the shell at once; the loser's
            // value is simply dropped, which cannot happen in the single-threaded shell.
            let _ = REGISTRY.set(Mutex::new(config));
        }
    }
}

/// A snapshot of [`registry`], for the callers that need a plain value (the level loader keeps one
/// for the whole map). Poisoning is ignored: a settings lock poisoned by an unrelated panic must
/// not turn every later read into a second panic.
#[must_use]
pub fn registry_snapshot() -> SystemConfig {
    registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

// -- The engine half of the immediate settings ------------------------------------------------

/// ≙ `dword_6F3640`, the gamma the ENGINE is currently running on — which is **not** the same thing
/// as `system.video.gamma` in the registry, and the difference is observable in both builds.
///
/// `sub_4ACDA0` (`0x4acda0`) clamps its argument to `[GAMMA_MIN, GAMMA_MAX]`, stores it here, builds
/// a 256-entry ramp from it and uploads that ramp with `IDirectDrawGammaControl::SetGammaRamp`. Its
/// three callers are the two that matter:
///
/// * the slider's SETTER `sub_480740` — engine only, **no registry write** (`logic::options`'s own
///   module doc proves the whole callee list). So dragging the gamma slider changes the picture at
///   once while the registry still holds the old value;
/// * the `OptionsUpdater` APPLIER `sub_409FC0` — `sub_48FFC0("system.video.gamma", v)` *and*
///   `sub_4ACDA0(v)`, i.e. `ok`/`cancel` move both;
/// * boot (`sub_4AE070`), which seeds this from the registry with no scaling.
///
/// ⇒ a port that read the registry to decide the on-screen gamma would show nothing while the
/// player drags, and would keep the new picture after `cancel`. Hence a separate cell.
///
/// The initial value is `1.0` because that is what the original's `.data` holds at `0x6F3640`
/// (bytes `00 00 80 3f`, read out of the PE) — an identity ramp until something applies a gamma.
/// Stored as bits in an atomic because it is read once per rendered frame and written only by the
/// options screen; `f32` has no atomic of its own.
static ENGINE_GAMMA: AtomicU32 = AtomicU32::new(0x3f80_0000);

/// The gamma the engine is running on — see [`ENGINE_GAMMA`]. Already clamped, so a reader can use
/// it directly as the ramp exponent's denominator.
#[must_use]
pub fn engine_gamma() -> f32 {
    f32::from_bits(ENGINE_GAMMA.load(Ordering::Relaxed))
}

/// ≙ `sub_4ACDA0`: clamp and hand the value to the engine. The clamp is the original's own
/// (`0x4acdb5`/`0x4acdce` store `0x3f000000`/`0x40c00000` — `0.5f`/`6.0f` — for the out-of-range
/// arms), applied BEFORE the value is stored, so every reader sees an in-range exponent.
///
/// This port has no hardware ramp to upload: the curve is evaluated analytically in
/// `level/present_blit.wgsl`, which reads this value once per frame. Building the 256-entry LUT here
/// would produce a table nothing consumes.
pub fn set_engine_gamma(value: f32) {
    // ⚠️ The original's arms are `a3 >= 0.5` then `a3 <= 6.0`, so a NaN would land in the low arm
    // and store `0.5`, whereas `clamp` propagates NaN. Unreachable either way -- every producer is a
    // slider position or a parsed config float -- and stated rather than left as a silent
    // difference.
    let clamped = value.clamp(GAMMA_MIN, GAMMA_MAX);
    ENGINE_GAMMA.store(clamped.to_bits(), Ordering::Relaxed);
    // ⭐ ...and this is the `SetGammaRamp` call itself. The original's ramp lives in the DISPLAY, so
    // it covers the main menu, the settings dialog and the films exactly as it covers the 3-D frame
    // — the player dragging gamma on the main menu watches the whole screen move. This port renders
    // those two through different presenters, so the value has to reach both: the level frame reads
    // it back through `GameScene::refresh_live_settings`, and every CANVAS scene through
    // `skin_ui`'s own blit. Setting them together here is what keeps them from disagreeing.
    skin_ui::window::set_present_gamma(clamped);
}

impl SystemConfig {
    /// `sub_48F810`'s parse loop, driving [`read_key`]/[`read_value`] exactly as the original does:
    /// a key-read failure ends the WHOLE parse (not just the current line); a value-read failure
    /// drops the line's insert but does not rewind the cursor, which is what lets one malformed
    /// line swallow everything after it. See the module doc for the three named quirks and the unit
    /// tests below for each in isolation.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let buf = text.as_bytes();
        let mut pos = 0usize;
        let mut kv = HashMap::new();
        while let Some(key) = read_key(buf, &mut pos) {
            if let Some(value) = read_value(buf, &mut pos) {
                kv.insert(key, value);
            }
            // A failed value read is not retried as a key: sub_48F810 falls straight back to the
            // top of the loop, and `pos` was already consumed destructively by read_value's scan.
        }
        Self { kv }
    }

    /// Load from [`file_path`]; a missing/unreadable file yields an empty config (every key falls
    /// through to its registered default), matching a fresh install with no `system.cfg` yet.
    #[must_use]
    pub fn load() -> Self {
        match std::fs::read_to_string(file_path()) {
            Ok(s) => Self::parse(&s),
            Err(_) => Self::default(),
        }
    }

    /// `sub_48F120` (`0x48F120`): the engine's writer, byte for byte. `fopen(path, "wt")` then EVERY
    /// registered key (`DEFAULTS`, sorted lexicographically -- how a `std::map<string,...>` walks
    /// its own storage), one `key "value"\r\n` line each, regardless of whether the loaded file
    /// carried that key. `"wt"` is Windows text mode: the CRT turns every `\n` the format string
    /// emits into `\r\n` on disk, which is what this returns literally rather than a bare `\n`.
    ///
    /// A key's value comes from `self` (i.e. from the file this `SystemConfig` was loaded from, if
    /// it carried that key) when present, otherwise from the same registered default a fresh boot
    /// would use -- [`Self::int`]/[`Self::float`]/[`Self::text`] already implement exactly that
    /// fallback.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut keys: Vec<&str> = DEFAULTS.iter().map(|(key, _)| *key).collect();
        keys.sort_unstable();
        let mut out = Vec::new();
        for key in keys {
            let default = registered_default(key).expect("key came from DEFAULTS");
            let line = match default {
                Setting::Int(_) => format!("{key} \"{}\"", self.int(key)),
                Setting::Float(_) => format!("{key} \"{:.6}\"", self.float(key)),
                Setting::Str(_) => format!("{key} \"{}\"", self.text(key)),
            };
            out.extend_from_slice(line.as_bytes());
            out.extend_from_slice(b"\r\n");
        }
        out
    }

    /// Writes [`Self::serialize`]'s bytes to [`file_path`], creating the settings directory first if
    /// it does not exist yet.
    ///
    /// `Shell::~Shell` (`sub_4AE740`) calls the original's writer unconditionally on the way out --
    /// this port reproduces that: [`crate::shell::app::run`] calls this once, after the window event
    /// loop returns, so every session rewrites the file exactly like the original does, even one
    /// that never touched a settings screen.
    pub fn save(&self) -> std::io::Result<()> {
        let dir = config_dir();
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("system.cfg"), self.serialize())
    }

    /// `sub_48FC80` (`0x48FC80`): the engine's **int registrar/writer**. Every checkbox of the
    /// options screen and every integer setting goes through it (`push <value>; push <key ptr>;
    /// call 0x48fc80`), and it is also what `sub_4908A0` uses to register an int default at boot.
    ///
    /// The original stores the value typed, inside `dword_70D90C`'s `Options::XVar` node; this port
    /// keeps the registry as strings (see [`Self::parse`]), so the int is rendered decimal — which
    /// is exactly what [`Self::serialize`]'s `%s "%d"\n` would emit for it anyway.
    ///
    /// ⚠️ The original also raises the global "config is dirty" byte `byte_70D8F8` here. This port
    /// has no equivalent because [`Self::save`] is unconditional (recon
    /// `docs/audit/recon-options-screen-apply.md` §7 proves the guard is open in practice: the flag
    /// is set within the first milliseconds of boot by `sub_4908A0`'s own 56 registrations and is
    /// never cleared).
    pub fn set_int(&mut self, key: &str, value: i64) {
        self.kv.insert(key.to_owned(), value.to_string());
    }

    /// `sub_48FFC0` (`0x48FFC0`): the engine's **float registrar/writer**, the sibling of
    /// [`Self::set_int`] (`gamma`, `sensitivity`, `anispeed`, `camera_speed`, `effectsquality`).
    ///
    /// ⛔ The stored text is Rust's shortest round-tripping form (`format!("{value}")`), **not**
    /// `serialize`'s `{:.6}`. Six digits after the point is the FILE format (`%s "%f"\n`,
    /// `sub_48F120`), not the registry's precision: the original keeps a real `float` in the node
    /// and hands that exact float back to the next reader. Rendering with six digits here would
    /// make `set_float` → [`Self::get_float`] lossy, and the options screen's revert path compares
    /// registry floats bit for bit.
    pub fn set_float(&mut self, key: &str, value: f32) {
        self.kv.insert(key.to_owned(), format!("{value}"));
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.kv.get(key).map(String::as_str)
    }
    pub fn get_int(&self, key: &str) -> Option<i64> {
        self.get_str(key).and_then(|s| s.parse().ok())
    }
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get_int(key).map(|n| n != 0)
    }
    pub fn get_float(&self, key: &str) -> Option<f32> {
        self.get_str(key).and_then(|s| s.parse().ok())
    }

    /// `sub_48F550`, the integer read: the file's value if it carries the key, otherwise the value
    /// `sub_4908A0` registered. `0` for a key no registrar ever saw, which the original has no
    /// answer for either.
    #[must_use]
    pub fn int(&self, key: &str) -> i64 {
        self.get_int(key).unwrap_or(match registered_default(key) {
            Some(Setting::Int(n)) => n,
            Some(Setting::Float(f)) => f as i64,
            _ => 0,
        })
    }

    /// [`Self::int`] read as the flag the original treats every `0`/`1` key as.
    #[must_use]
    pub fn flag(&self, key: &str) -> bool {
        self.int(key) != 0
    }

    /// The float read, defaulting through the registry the same way [`Self::int`] does.
    #[must_use]
    pub fn float(&self, key: &str) -> f32 {
        self.get_float(key)
            .unwrap_or(match registered_default(key) {
                Some(Setting::Float(f)) => f,
                Some(Setting::Int(n)) => n as f32,
                _ => 0.0,
            })
    }

    /// The string read, defaulting through the registry.
    #[must_use]
    pub fn text(&self, key: &str) -> &str {
        match self.get_str(key) {
            Some(value) => value,
            None => match registered_default(key) {
                Some(Setting::Str(value)) => value,
                _ => "",
            },
        }
    }

    pub fn video(&self) -> VideoConfig {
        let d = VideoConfig::default();
        VideoConfig {
            driver: self.get_int("system.video.driver").unwrap_or(d.driver),
            device: self.get_int("system.video.device").unwrap_or(d.device),
            bpp: self.get_int("system.video.bpp").unwrap_or(d.bpp),
            freq: self.get_int("system.video.freq").unwrap_or(d.freq),
            windowed: self.get_bool("system.video.windowed").unwrap_or(d.windowed),
            triple: self.get_bool("system.video.triple").unwrap_or(d.triple),
            lightmaps: self
                .get_bool("system.video.lightmaps")
                .unwrap_or(d.lightmaps),
            gamma: self
                .get_float("system.video.gamma")
                .unwrap_or(d.gamma)
                .clamp(GAMMA_MIN, GAMMA_MAX),
            effects_quality: self
                .get_float("system.video.effectsquality")
                .unwrap_or(d.effects_quality)
                .clamp(EFFECTS_QUALITY_MIN, EFFECTS_QUALITY_MAX),
            shadow_rate: self
                .get_float("system.video.shadowrate")
                .unwrap_or(d.shadow_rate)
                .max(SHADOW_RATE_MIN),
        }
    }
}

/// Test-only plumbing for pointing [`config_dir`] at a scratch directory.
///
/// ⛔ Lives OUTSIDE `mod tests` on purpose: it is not this module's tests that need it most.
/// `shell::options_screen`'s `ok` button ends in [`SystemConfig::save`] (`sub_4811A0` ->
/// `sub_48F120`), so the test that proves the file is really written has to redirect the very same
/// environment variable — and [`CONFIG_DIR_OVERRIDE_VAR`] is process-global, so it must share ONE
/// mutex with the tests here rather than take a second one of its own.
#[cfg(test)]
pub(crate) mod testing {
    use std::path::PathBuf;

    /// ⛔ `std::env::set_var`/`remove_var` are PROCESS-global, and `cargo test` runs tests in
    /// parallel threads. Without this lock, one test's `remove_var` lands between another's
    /// `set_var` and its [`super::SystemConfig::load`], sending that load at the developer's REAL
    /// `~/Library/Application Support/KDRemaster/system.cfg` instead of the scratch directory --
    /// an intermittent failure whose value depends on what the machine happens to have played.
    /// Observed 2026-08-13; the tests themselves were always racy, adding neighbours to the module
    /// just made the interleaving likelier.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// [`ENV_LOCK`], ignoring poisoning: an unrelated failing test must not cascade into "every
    /// path test panics too".
    pub(crate) fn lock_env() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A fresh, empty directory under the system temp root, unique per process and per call.
    pub(crate) fn unique_scratch_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kdgame-config-test-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// ⛔ A scratch `system.cfg` directory, for the lifetime of one test.
    ///
    /// **Any test that can reach the options screen's `ok` writes a real file**: `sub_4811A0` ends
    /// in `sub_48F120(1)`, and this port's [`super::SystemConfig::save`] is a real
    /// `std::fs::write` into [`super::config_dir`]. Without this guard those writes land in the
    /// developer's own `~/Library/Application Support/KDRemaster/system.cfg` — and, worse for the
    /// test that reads the file back, a sibling test's `ok` lands in ITS scratch directory, because
    /// [`super::CONFIG_DIR_OVERRIDE_VAR`] is process-global.
    ///
    /// So the guard does both halves: it redirects the writer, and it holds [`lock_env`] for as
    /// long as the redirection stands.
    pub(crate) struct ScratchConfigDir {
        dir: PathBuf,
        _env: std::sync::MutexGuard<'static, ()>,
    }

    impl ScratchConfigDir {
        pub(crate) fn new(label: &str) -> Self {
            let env = lock_env();
            let dir = unique_scratch_dir(label);
            std::env::set_var(super::CONFIG_DIR_OVERRIDE_VAR, &dir);
            Self { dir, _env: env }
        }

        /// The file [`super::SystemConfig::save`] will write.
        pub(crate) fn file(&self) -> PathBuf {
            self.dir.join("system.cfg")
        }
    }

    impl Drop for ScratchConfigDir {
        fn drop(&mut self) {
            std::env::remove_var(super::CONFIG_DIR_OVERRIDE_VAR);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{lock_env, unique_scratch_dir};
    use super::*;
    const SAMPLE: &str = "\
system.video.driver \"0\"\r
system.video.device \"0\"\r
system.video.bpp \"32\"\r
system.video.freq \"60\"\r
system.video.windowed \"1\"\r
system.video.triple \"0\"\r
system.sound.volume \"100\"\r
";
    #[test]
    fn parses_dotted_keys() {
        let c = SystemConfig::parse(SAMPLE);
        assert_eq!(c.get_int("system.video.bpp"), Some(32));
        assert_eq!(c.get_int("system.video.freq"), Some(60));
        assert_eq!(c.get_bool("system.video.windowed"), Some(true));
        assert_eq!(c.get_bool("system.video.triple"), Some(false));
    }
    #[test]
    fn lightmaps_default_on_and_are_config_gated() {
        // sub_4908A0 defaults system.video.lightmaps to 1.
        assert!(SystemConfig::parse(SAMPLE).video().lightmaps);
        assert!(
            !SystemConfig::parse("system.video.lightmaps \"0\"\r\n")
                .video()
                .lightmaps
        );
        assert!(
            SystemConfig::parse("system.video.lightmaps \"1\"\r\n")
                .video()
                .lightmaps
        );
    }

    /// The particle-count multiplier. Default `1.0` is what the original always runs at in
    /// practice (its options screen never feeds the stored value back into the field), so this is
    /// the value that must survive: at `1.0`, `small_flame` gets `50*1 + 10 = 60` particles.
    #[test]
    fn effects_quality_defaults_to_one_and_is_clamped_to_the_slider_range() {
        assert_eq!(SystemConfig::parse("").video().effects_quality, 1.0);
        assert_eq!(
            SystemConfig::parse("system.video.effectsquality \"0.5\"\r\n")
                .video()
                .effects_quality,
            0.5
        );
        assert_eq!(
            SystemConfig::parse("system.video.effectsquality \"9\"\r\n")
                .video()
                .effects_quality,
            EFFECTS_QUALITY_MAX
        );
        assert_eq!(
            SystemConfig::parse("system.video.effectsquality \"-3\"\r\n")
                .video()
                .effects_quality,
            EFFECTS_QUALITY_MIN
        );
    }

    #[test]
    fn typed_video_view() {
        let v = SystemConfig::parse(SAMPLE).video();
        assert_eq!(v.bpp, 32);
        assert_eq!(v.freq, 60);
        assert!(v.windowed);
        assert!(!v.triple);
    }
    #[test]
    fn missing_keys_use_defaults() {
        let v = SystemConfig::parse("").video();
        assert_eq!(v.bpp, 32); // default
        assert!(v.windowed); // default windowed
        assert_eq!(v.gamma, 0.8); // sub_48FFC0("system.video.gamma", 1061997773 /* 0.8f */)
    }
    #[test]
    fn gamma_default_and_clamp() {
        // sub_4ACDA0 @ 0x4acda0: dword_6F3640 = a3 < 0.5 ? 0.5 : (a3 > 6.0 ? 6.0 : a3).
        assert_eq!(SystemConfig::parse(SAMPLE).video().gamma, 0.8);
        assert_eq!(
            SystemConfig::parse("system.video.gamma \"0.1\"\r\n")
                .video()
                .gamma,
            0.5
        );
        assert_eq!(
            SystemConfig::parse("system.video.gamma \"12.0\"\r\n")
                .video()
                .gamma,
            6.0
        );
        assert_eq!(
            SystemConfig::parse("system.video.gamma \"2.0\"\r\n")
                .video()
                .gamma,
            2.0
        );
    }
    /// The shadow rebuild throttle period. `0.1` is what the shipped default renders with in
    /// practice (no `system.cfg` at all); a negative override is floored at `0.0` rather than left
    /// negative, which would make `ShadowPass::update`'s "is a recompute due" check nonsensical.
    #[test]
    fn shadow_rate_defaults_to_a_tenth_of_a_second_and_floors_negative_overrides() {
        assert_eq!(SystemConfig::parse("").video().shadow_rate, 0.1);
        assert_eq!(
            SystemConfig::parse("system.video.shadowrate \"0.5\"\r\n")
                .video()
                .shadow_rate,
            0.5
        );
        assert_eq!(
            SystemConfig::parse("system.video.shadowrate \"-3\"\r\n")
                .video()
                .shadow_rate,
            SHADOW_RATE_MIN
        );
    }

    /// `sub_4908A0` registers 56 keys and no key twice. Counted off the instruction stream, not off
    /// the Hex-Rays listing: the run is 46 scalar registrations followed by the ten
    /// `game.hidden_movement.*` ones (`0x490B2A..0x490BA0`).
    #[test]
    fn the_registry_holds_every_key_sub_4908a0_registers_exactly_once() {
        assert_eq!(DEFAULTS.len(), 56);
        let mut seen: Vec<&str> = DEFAULTS.iter().map(|(key, _)| *key).collect();
        seen.sort_unstable();
        let before = seen.len();
        seen.dedup();
        assert_eq!(before, seen.len(), "a key is registered twice");
    }

    /// ⛔ The regression this whole registry exists for. All ten hidden-movement checkboxes default
    /// to **ON**, so an install with no `system.cfg` -- which is how the game ships -- watches the
    /// AI move. The port used to hard-code `0` here on the reasoning "the shipped file carries no
    /// such key", and that is why the camera never followed anything.
    ///
    /// Proven by disassembler, not pseudocode: `0x490B2A`, `0x490B36`, `0x490B42`, `0x490B4E`,
    /// `0x490B5D`, `0x490B69`, `0x490B75`, `0x490B81`, `0x490B8D`, `0x490B99` are ten `push 1`
    /// instructions, each followed by `call 0x48fc80` with the matching key pointer.
    #[test]
    fn every_hidden_movement_checkbox_defaults_to_on() {
        let empty = SystemConfig::parse("");
        let keys: Vec<&str> = DEFAULTS
            .iter()
            .map(|(key, _)| *key)
            .filter(|key| key.starts_with("game.hidden_movement."))
            .collect();
        assert_eq!(keys.len(), 10, "ten checkboxes are registered");
        for key in keys {
            assert!(empty.flag(key), "{key} must default to 1, not 0");
        }
    }

    /// A file value wins over the registered default; a key the file omits falls through to it.
    #[test]
    fn the_file_is_an_overlay_on_the_registry_not_a_replacement() {
        let cfg = SystemConfig::parse("game.type \"0\"\r\n");
        assert_eq!(cfg.int("game.type"), 0, "the file's value wins");
        assert_eq!(
            cfg.float("game.anispeed"),
            1.5,
            "an omitted key keeps sub_4908A0's default"
        );
        assert_eq!(cfg.text("game.player"), "Player");
        assert_eq!(cfg.int("system.video.mipmap"), -1);
        assert_eq!(cfg.int("system.video.shadowquality"), 6);
    }

    /// The float defaults, read as `mov dword ptr [esp], <bits>` operands rather than from
    /// Hex-Rays. Pinned as values so a mistranscribed bit pattern cannot pass silently.
    #[test]
    fn the_float_defaults_are_the_literal_instruction_operands() {
        let cfg = SystemConfig::parse("");
        assert_eq!(cfg.float("system.input.sensitivity"), 1.7); // 0x3fd9999a
        assert_eq!(cfg.float("system.sound.update_freq"), 1.0); // 0x3f800000
        assert_eq!(cfg.float("system.video.gamma"), 0.8); // 0x3f4ccccd
        assert_eq!(cfg.float("game.anispeed"), 1.5); // 0x3fc00000
        assert_eq!(cfg.float("game.cursor_refreshtime"), 0.15); // 0x3e19999a
        assert_eq!(cfg.float("game.camera_speed"), 1.5); // 0x3fc00000
        assert_eq!(cfg.float("system.net.refreshtime"), 3.0); // 0x40400000
        assert_eq!(cfg.float("system.video.shadowrate"), 0.1); // 0x3dcccccd
    }

    /// `VideoConfig` is the typed view of the registry, so its fields must not drift away from it.
    /// `windowed` is exempt and documented as the port's single deliberate divergence.
    #[test]
    fn the_typed_video_view_agrees_with_the_registry() {
        let d = VideoConfig::default();
        assert_eq!(
            registered_default("system.video.bpp"),
            Some(Setting::Int(d.bpp))
        );
        assert_eq!(
            registered_default("system.video.freq"),
            Some(Setting::Int(d.freq))
        );
        assert_eq!(
            registered_default("system.video.gamma"),
            Some(Setting::Float(d.gamma))
        );
        assert_eq!(
            registered_default("system.video.shadowrate"),
            Some(Setting::Float(d.shadow_rate))
        );
        assert_eq!(
            registered_default("system.video.windowed"),
            Some(Setting::Int(0)),
            "the original boots full screen; this port's `true` is the documented divergence"
        );
    }

    /// Blank runs between entries are just whitespace to `sub_48EFE0`'s leading-whitespace skip --
    /// nothing special. ⛔ Unlike the C++ `Options` reconstruction, the real tokenizer has no
    /// comment syntax at all: a `;`/`#` prefixed line is not a comment, it is an unquoted key/value
    /// pair, and it trips the same destructive-scan quirk as any other unquoted line -- see
    /// [`an_entirely_unquoted_file_parses_to_nothing`] below.
    #[test]
    fn blank_lines_between_entries_are_just_skipped_whitespace() {
        let c = SystemConfig::parse("\r\n\r\nsystem.video.bpp \"16\"\r\n\r\n");
        assert_eq!(c.get_int("system.video.bpp"), Some(16));
    }

    // -- The three named quirks (module doc), each pinned in isolation -----------------------

    /// `sub_48EFE0` @ `0x48F03D`: a key token that runs into the end of the buffer without ever
    /// hitting a trailing whitespace byte is not recovered at all. ⚠️ This is a KEY-token quirk, not
    /// a value one: a well-formed `key "value"` entry with no trailing `\r\n` after its closing
    /// quote parses just fine (the value tokenizer's closing-quote scan has no such boundary) -- what
    /// is lost is a file whose very last line is truncated to a bare key, with nothing after it to
    /// terminate the token at all (a truncated write, or a hand-edit missing its value entirely).
    #[test]
    fn loses_the_last_key_when_the_file_has_no_trailing_newline() {
        let cfg = SystemConfig::parse("game.type \"0\"\r\ngame.player \"Neo\"");
        assert_eq!(
            cfg.int("game.type"),
            0,
            "a well-formed entry survives even with no trailing separator after it"
        );
        assert_eq!(
            cfg.text("game.player"),
            "Neo",
            "the KEY had a trailing space before its quote, so sub_48EFE0 terminated it fine, and \
             the value's closing quote is found even sitting in the buffer's very last byte -- only \
             the OPENING-quote scan has the len-1 boundary quirk"
        );

        // Now truncate the file so its last line is the bare key with nothing after it at all.
        let truncated = SystemConfig::parse("game.type \"0\"\r\ngame.player");
        assert_eq!(
            truncated.int("game.type"),
            0,
            "the earlier, complete entry must still have parsed"
        );
        assert_eq!(
            truncated.text("game.player"),
            "Player",
            "sub_48EFE0 never returns a token that ran off the end of the buffer without a \
             terminator, so this key is lost outright and falls through to its registered default"
        );
    }

    /// `sub_48F080` @ `0x48F0A3`: the opening-quote scan's boundary is `len - 1`, not `len` -- the
    /// buffer's very last byte is never inspected as a candidate opening quote.
    #[test]
    fn never_finds_an_opening_quote_sitting_in_the_buffers_last_byte() {
        let mut pos = 0usize;
        // The only `"` in the buffer is the final byte.
        let buf = b"xx\"";
        assert_eq!(
            read_value(buf, &mut pos),
            None,
            "the boundary check bails at len-1 without ever looking at buf[len-1]"
        );
        assert_eq!(pos, buf.len() - 1, "the cursor is left at the boundary");
    }

    /// Same quirk, one byte later: once the quote is NOT the last byte, it is found normally.
    #[test]
    fn finds_an_opening_quote_one_byte_before_the_last() {
        let mut pos = 0usize;
        let buf = b"x\"a\"";
        assert_eq!(read_value(buf, &mut pos), Some("a".to_owned()));
    }

    /// `sub_48F080`'s scan is destructive: a failed read still advances `*pos`, it does not restore
    /// the position the value token started at.
    #[test]
    fn a_failed_value_read_still_advances_the_cursor() {
        let mut pos = 0usize;
        let buf = b"no quotes here at all";
        assert_eq!(read_value(buf, &mut pos), None);
        assert_eq!(
            pos,
            buf.len() - 1,
            "the scan consumed the whole buffer up to the len-1 boundary even though it failed"
        );
    }

    /// The emergent behaviour the destructive-cursor quirk produces: an entirely unquoted file (no
    /// `"` anywhere in the buffer at all) parses to nothing. This is exactly what turned this
    /// project's earlier, hand-made 47-byte artifact -- `system.video.gamma 1.0` / bare
    /// `system.video.windowed 1`, unquoted, LF-separated -- into an empty config: the first key's
    /// value scan runs out of buffer looking for an opening quote that is never there, the cursor is
    /// left consumed near EOF by that failed scan, and the very next `read_key` call fails too, so
    /// the parse loop exits having inserted zero entries.
    #[test]
    fn an_entirely_unquoted_file_parses_to_nothing() {
        let cfg = SystemConfig::parse("system.video.gamma 1.0\nsystem.video.windowed 1\n");
        assert!(cfg.get_float("system.video.gamma").is_none());
        assert!(cfg.get_bool("system.video.windowed").is_none());
        assert_eq!(
            cfg.float("system.video.gamma"),
            0.8,
            "falls through to the registered default, same as no file at all"
        );
    }

    /// ⚠️ Sharper corollary of the same destructive scan: the opening-quote search does not stop at
    /// a line break, so an unquoted line followed LATER in the buffer by an unrelated quoted pair
    /// does not just fail cleanly -- it steals that later pair as its OWN value. `game.type`'s
    /// quoted `"0"`, several lines further down, ends up filed under `system.video.gamma` instead,
    /// and `game.type` itself is never reached at all.
    #[test]
    fn an_unquoted_line_can_steal_a_later_keys_quoted_value() {
        let cfg = SystemConfig::parse(
            "system.video.gamma 1.0\nsystem.video.windowed 1\ngame.type \"0\"\r\n",
        );
        assert!(
            cfg.get_int("game.type").is_none(),
            "game.type's own quoted pair was consumed by system.video.gamma's scan first"
        );
        assert_eq!(
            cfg.get_str("system.video.gamma"),
            Some("0"),
            "the scan reached across two newlines and grabbed game.type's \"0\" instead"
        );
    }

    // -- The two registry writers (sub_48FC80 / sub_48FFC0) -------------------------------------

    /// ⛔ `set_float` must be LOSSLESS. The registry is not the file: the original keeps a real
    /// `float` in its `Options::XVar` node, so whatever `sub_48FFC0` stored is what the next
    /// `sub_48F3F0` hands back, bit for bit. `0.19999999` is picked deliberately -- it is not
    /// representable in six decimal digits, so a `{:.6}` store (the FILE's `%f` format) would come
    /// back as `0.2` and this assert would fail.
    #[test]
    fn set_float_round_trips_exactly_through_get_float() {
        let mut cfg = SystemConfig::default();
        let awkward = 0.19999999_f32;
        cfg.set_float("system.input.sensitivity", awkward);
        assert_eq!(cfg.get_float("system.input.sensitivity"), Some(awkward));
        assert_eq!(cfg.float("system.input.sensitivity"), awkward);
        assert_ne!(
            cfg.get_str("system.input.sensitivity"),
            Some("0.200000"),
            "six-digit rendering is the file format, not the registry"
        );

        // Same for a value that IS exactly representable, and for one with a long tail.
        cfg.set_float("system.video.gamma", 0.26666668);
        assert_eq!(cfg.get_float("system.video.gamma"), Some(0.26666668));
        cfg.set_float("game.anispeed", 5.0);
        assert_eq!(cfg.get_str("game.anispeed"), Some("5"));
        assert_eq!(cfg.float("game.anispeed"), 5.0);
    }

    /// `sub_48FC80`: an int lands in the registry as plain decimal, readable by every accessor, and
    /// it OVERRIDES the registered default from that point on.
    #[test]
    fn set_int_overrides_the_registered_default() {
        let mut cfg = SystemConfig::default();
        assert_eq!(cfg.int("game.marks_on_walls"), 1, "registered default");
        cfg.set_int("game.marks_on_walls", 0);
        assert_eq!(cfg.get_str("game.marks_on_walls"), Some("0"));
        assert_eq!(cfg.int("game.marks_on_walls"), 0);
        assert!(!cfg.flag("game.marks_on_walls"));
        cfg.set_int("system.video.mipmap", -1);
        assert_eq!(cfg.get_int("system.video.mipmap"), Some(-1));
    }

    // -- Path resolution -----------------------------------------------------------------------

    /// [`CONFIG_DIR_OVERRIDE_VAR`] wins over every platform default outright.
    #[test]
    fn config_dir_override_wins_over_the_platform_default() {
        let _env = lock_env();
        let scratch = unique_scratch_dir("override");
        std::env::set_var(CONFIG_DIR_OVERRIDE_VAR, &scratch);
        assert_eq!(config_dir(), scratch);
        assert_eq!(file_path(), scratch.join("system.cfg"));
        std::env::remove_var(CONFIG_DIR_OVERRIDE_VAR);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    // -- Round trip: what the writer emits, the reader must recover ---------------------------

    /// The writer emits EVERY registered key, and the reader must recover every value that was not
    /// the registered default -- picking one game of each `Setting` type so a value that silently
    /// fell back to its default could not make this pass by accident.
    #[test]
    fn round_trip_through_serialize_and_parse_preserves_every_registered_key() {
        let original = SystemConfig::parse(
            "game.type \"0\"\r\nsystem.video.gamma \"2.250000\"\r\ngame.player \"Neo\"\r\n",
        );
        let text = String::from_utf8(original.serialize()).expect("writer output is valid utf8");
        assert!(
            text.ends_with("\r\n"),
            "every line, including the last, ends CRLF"
        );
        let round_tripped = SystemConfig::parse(&text);
        for (key, setting) in DEFAULTS {
            match setting {
                Setting::Int(_) => assert_eq!(
                    original.int(key),
                    round_tripped.int(key),
                    "{key} did not round-trip"
                ),
                Setting::Float(_) => assert!(
                    (original.float(key) - round_tripped.float(key)).abs() < 1e-6,
                    "{key} did not round-trip: {} vs {}",
                    original.float(key),
                    round_tripped.float(key)
                ),
                Setting::Str(_) => assert_eq!(
                    original.text(key),
                    round_tripped.text(key),
                    "{key} did not round-trip"
                ),
            }
        }
        assert_eq!(round_tripped.int("game.type"), 0);
        assert_eq!(round_tripped.text("game.player"), "Neo");
        assert!((round_tripped.float("system.video.gamma") - 2.25).abs() < 1e-6);
    }

    /// The writer's lexicographic order and the `%f` format's six digits, pinned directly.
    #[test]
    fn serialize_orders_keys_lexicographically_and_formats_floats_to_six_digits() {
        let cfg = SystemConfig::default();
        let text = String::from_utf8(cfg.serialize()).unwrap();
        let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
        assert_eq!(
            lines.len(),
            DEFAULTS.len(),
            "every registered key is written, once each"
        );
        let mut sorted = lines.clone();
        sorted.sort_unstable();
        assert_eq!(
            lines, sorted,
            "the stream is lexicographically ordered by key"
        );
        assert!(
            lines.contains(&"game.anispeed \"1.500000\""),
            "floats format to exactly six digits after the point"
        );
    }

    /// [`SystemConfig::save`] writes to the resolved [`config_dir`], and [`SystemConfig::load`]
    /// reads the exact same path back -- verified with [`CONFIG_DIR_OVERRIDE_VAR`] pointed at a
    /// scratch directory, never the real per-user profile.
    #[test]
    fn save_then_load_round_trips_through_the_resolved_config_dir() {
        let _env = lock_env();
        let scratch = unique_scratch_dir("save-load");
        std::env::set_var(CONFIG_DIR_OVERRIDE_VAR, &scratch);

        let config = SystemConfig::parse("game.type \"1\"\r\ngame.player \"Tester\"\r\n");
        config
            .save()
            .expect("save must succeed against a scratch dir");
        assert!(scratch.join("system.cfg").is_file());

        let loaded = SystemConfig::load();
        assert_eq!(loaded.int("game.type"), 1);
        assert_eq!(loaded.text("game.player"), "Tester");
        // The writer emits every registered key, not only the ones this session's config carried.
        assert_eq!(
            loaded.int("system.video.bpp"),
            32,
            "an untouched key keeps its default"
        );

        std::env::remove_var(CONFIG_DIR_OVERRIDE_VAR);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    /// A missing settings directory does not fail the game -- [`SystemConfig::load`] falls back to
    /// `Self::default()` exactly like a fresh install with no `system.cfg` yet.
    #[test]
    fn load_with_no_file_present_yields_registry_defaults() {
        let _env = lock_env();
        let scratch = unique_scratch_dir("no-file-yet");
        std::env::set_var(CONFIG_DIR_OVERRIDE_VAR, &scratch);
        let loaded = SystemConfig::load();
        assert_eq!(
            loaded.int("game.type"),
            2,
            "DEFAULT_GAME_TYPE, sub_4908A0's registered value"
        );
        assert_eq!(loaded.float("system.video.gamma"), 0.8);
        std::env::remove_var(CONFIG_DIR_OVERRIDE_VAR);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    /// ⛔ The registry is ONE object per process, and a write through it must be visible to the
    /// next reader -- that is the whole reason it exists. Uses [`init_registry`] so the assertions
    /// never depend on the developer's real profile file.
    ///
    /// Shares [`lock_env`] with the path tests: they point `KDR_CONFIG_DIR` at scratch
    /// directories, and a `registry()` call landing between one of those `set_var`/`remove_var`
    /// pairs would trigger a first-touch [`SystemConfig::load`] against the wrong directory.
    #[test]
    fn the_settings_registry_is_one_object_that_survives_across_readers() {
        let _env = lock_env();
        init_registry(SystemConfig::parse("game.type \"7\"\r\n"));
        assert_eq!(registry_snapshot().int("game.type"), 7);

        // A writer takes the lock, mutates, drops it...
        registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_int("game.marks_on_walls", 0);
        // ...and the NEXT reader sees the write, rather than a stale clone.
        assert_eq!(
            registry_snapshot().get_str("game.marks_on_walls"),
            Some("0")
        );
        assert_eq!(
            registry_snapshot().int("system.video.bpp"),
            32,
            "an untouched key still falls through to sub_4908A0's default"
        );

        // A second `init_registry` REPLACES the contents rather than being ignored -- the
        // `OnceLock::set` path is only taken the first time.
        init_registry(SystemConfig::parse("game.type \"1\"\r\n"));
        assert_eq!(registry_snapshot().int("game.type"), 1);
        assert_eq!(
            registry_snapshot().get_str("game.marks_on_walls"),
            None,
            "the previous contents were replaced, not merged"
        );
    }

    /// A real `system.cfg` captured off the original (`Options/faithful/tests/data/
    /// reference_system.cfg`) must parse cleanly and hand back sensible values -- this is the file
    /// format's ground truth, not a hand-built fixture.
    #[test]
    fn parses_a_reference_system_cfg_captured_off_the_original() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../Options/faithful/tests/data/reference_system.cfg");
        let Ok(text) = std::fs::read_to_string(&path) else {
            eprintln!("skip: {} not present", path.display());
            return;
        };
        let cfg = SystemConfig::parse(&text);
        assert_eq!(cfg.int("system.video.width"), 1024);
        assert_eq!(cfg.int("system.video.height"), 768);
        assert_eq!(cfg.int("game.type"), 2);
        assert_eq!(cfg.text("game.mod"), "");
        assert!((cfg.float("game.anispeed") - 3.0).abs() < 1e-6);
        assert!((cfg.float("system.video.gamma") - 1.0).abs() < 1e-6);
    }
}
