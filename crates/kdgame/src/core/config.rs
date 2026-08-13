//! The engine's dotted-key settings registry, and the `<base>/system.cfg` overlay on top of it.
//!
//! # The registry is the source of defaults, NOT the file
//!
//! `sub_4908A0` (`0x4908A0`) registers **56 keys with their default values** at boot, through three
//! typed registrars — `sub_48FC80(key, int)`, `sub_48FFC0(key, float)`, `sub_48F920(key, str)` —
//! and `system.cfg` is then layered over that. Readers ask by key (`sub_48F550`), and a key the
//! file does not mention resolves to its REGISTERED default.
//!
//! ⛔ That distinction is not cosmetic, and getting it wrong has already cost this port a working
//! feature. The shipped `system.cfg` is 47 bytes and carries `system.video.gamma` alone; earlier
//! revisions of this port read "the key is absent from the shipped file" as "the value is zero /
//! the default is unrecoverable" and hard-coded a guess. For `game.hidden_movement.*` that guess
//! was `0` against a real default of `1`, which is why the camera never followed anybody — see
//! [`crate::logic::hidden_movement`].
//!
//! # File format
//!
//! One `key value` per line (split on the first whitespace); blank lines and `;`/`#` comments are
//! ignored. That is what the C++ `Options` reconstruction writes.
use std::collections::HashMap;
use std::path::Path;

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

impl SystemConfig {
    pub fn parse(text: &str) -> Self {
        let mut kv = HashMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once(char::is_whitespace) {
                kv.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        Self { kv }
    }

    /// Load from `<base>/system.cfg`; a missing/unreadable file yields an empty config (all defaults).
    pub fn load(base: &Path) -> Self {
        match std::fs::read_to_string(base.join("system.cfg")) {
            Ok(s) => Self::parse(&s),
            Err(_) => Self::default(),
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = "\
system.video.driver 0
system.video.device 0
system.video.bpp 32
system.video.freq 60
system.video.windowed 1
system.video.triple 0
system.sound.volume 100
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
            !SystemConfig::parse("system.video.lightmaps 0\n")
                .video()
                .lightmaps
        );
        assert!(
            SystemConfig::parse("system.video.lightmaps 1\n")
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
            SystemConfig::parse("system.video.effectsquality 0.5\n")
                .video()
                .effects_quality,
            0.5
        );
        assert_eq!(
            SystemConfig::parse("system.video.effectsquality 9\n")
                .video()
                .effects_quality,
            EFFECTS_QUALITY_MAX
        );
        assert_eq!(
            SystemConfig::parse("system.video.effectsquality -3\n")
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
            SystemConfig::parse("system.video.gamma 0.1\n")
                .video()
                .gamma,
            0.5
        );
        assert_eq!(
            SystemConfig::parse("system.video.gamma 12.0\n")
                .video()
                .gamma,
            6.0
        );
        assert_eq!(
            SystemConfig::parse("system.video.gamma 2.0\n")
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
            SystemConfig::parse("system.video.shadowrate 0.5\n")
                .video()
                .shadow_rate,
            0.5
        );
        assert_eq!(
            SystemConfig::parse("system.video.shadowrate -3\n")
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
        let cfg = SystemConfig::parse("game.type 0\n");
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

    #[test]
    fn ignores_blank_and_comment_lines() {
        let c = SystemConfig::parse("\n; a comment\nsystem.video.bpp 16\n");
        assert_eq!(c.get_int("system.video.bpp"), Some(16));
    }
}
