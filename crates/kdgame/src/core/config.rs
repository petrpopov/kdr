//! Reader for `<base>/system.cfg` — the engine's dotted-key settings registry
//! (`system.video.driver/.device/.bpp/.freq/.windowed/.triple`, etc.), the same file the C++
//! `Options` reconstruction writes. Format: one `key value` per line (whitespace-separated);
//! blank lines and `;`/`#` comments ignored. Milestone 1 reads only what boot needs; missing keys
//! fall back to defaults.
use std::collections::HashMap;
use std::path::Path;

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
        // Faithful boot defaults: windowed 800×600 @ 32bpp (resolution is hardcoded 800×600 in
        // kdgame.exe sub_46BCE0; only mode/bpp/freq come from config).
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

    #[test]
    fn ignores_blank_and_comment_lines() {
        let c = SystemConfig::parse("\n; a comment\nsystem.video.bpp 16\n");
        assert_eq!(c.get_int("system.video.bpp"), Some(16));
    }
}
