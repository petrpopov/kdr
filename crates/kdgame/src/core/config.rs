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
}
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
        }
    }
}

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
    }
    #[test]
    fn ignores_blank_and_comment_lines() {
        let c = SystemConfig::parse("\n; a comment\nsystem.video.bpp 16\n");
        assert_eq!(c.get_int("system.video.bpp"), Some(16));
    }
}
