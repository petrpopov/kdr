//! Command-line parsing → `LaunchOptions`. Faithful to kdgame.exe's `sub_43D2D0(flag)` "is-present"
//! semantics for `-nointro`/`-nofilms`/`-fs`; value flags (`-level`/`-load`/`-config`) take the next
//! token. Adds custom `-windowed`/`-console`. Unknown args are ignored.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchOptions {
    pub no_intro: bool,
    pub no_films: bool,
    pub fullscreen: Option<bool>, // -fs → Some(true), -windowed → Some(false), else None (use cfg)
    pub level: Option<String>,
    pub load: Option<String>,
    pub config: Option<String>,
    pub console: bool,
}

impl LaunchOptions {
    /// Parse from an iterator of argument strings (excluding argv[0]).
    pub fn from_args<I: IntoIterator<Item = String>>(args: I) -> Self {
        let args: Vec<String> = args.into_iter().collect();
        let mut o = LaunchOptions::default();
        let mut i = 0;
        while i < args.len() {
            let take_value = |i: &mut usize| -> Option<String> {
                let v = args.get(*i + 1).cloned();
                if v.is_some() {
                    *i += 1;
                }
                v
            };
            match args[i].as_str() {
                "-nointro" => o.no_intro = true,
                "-nofilms" => o.no_films = true,
                "-fs" => o.fullscreen = Some(true),
                "-windowed" => o.fullscreen = Some(false),
                "-console" => o.console = true,
                "-level" => o.level = take_value(&mut i),
                "-load" => o.load = take_value(&mut i),
                "-config" => o.config = take_value(&mut i),
                _ => {}
            }
            i += 1;
        }
        o
    }

    /// Convenience for `main`: parse the process args (skipping argv[0]).
    pub fn from_env() -> Self {
        Self::from_args(std::env::args().skip(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> LaunchOptions {
        LaunchOptions::from_args(args.iter().map(|s| s.to_string()))
    }
    #[test]
    fn defaults_are_empty() {
        let o = parse(&[]);
        assert!(!o.no_intro && !o.no_films && !o.console);
        assert_eq!(o.fullscreen, None);
        assert_eq!(o.level, None);
        assert_eq!(o.load, None);
        assert_eq!(o.config, None);
    }
    #[test]
    fn native_flags() {
        let o = parse(&["-nointro", "-nofilms", "-fs"]);
        assert!(o.no_intro && o.no_films);
        assert_eq!(o.fullscreen, Some(true));
    }
    #[test]
    fn windowed_overrides_fs_to_false() {
        assert_eq!(parse(&["-windowed"]).fullscreen, Some(false));
    }
    #[test]
    fn value_flags_take_next_token() {
        let o = parse(&["-level", "h_house", "-load", "save3", "-config", "dev"]);
        assert_eq!(o.level.as_deref(), Some("h_house"));
        assert_eq!(o.load.as_deref(), Some("save3"));
        assert_eq!(o.config.as_deref(), Some("dev"));
    }
    #[test]
    fn value_flag_without_value_is_none() {
        assert_eq!(parse(&["-level"]).level, None);
    }
    #[test]
    fn console_flag() {
        assert!(parse(&["-console"]).console);
    }
    #[test]
    fn unknown_flags_ignored() {
        let o = parse(&["-nointro", "--weird", "junk"]);
        assert!(o.no_intro);
    }
}
