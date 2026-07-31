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
    /// `-pose x,y,z,yawDeg,pitchDeg` — pins the level camera to an exact pose.
    ///
    /// NOT a flag of the original. It exists so a frame of the port can be reproduced exactly,
    /// which is what comparing against a screenshot of the original requires: without it the only
    /// way to line the two up is to fly the free camera by hand to "about the same place", and a
    /// whole round of window-brightness analysis was wasted on measuring different surfaces in the
    /// two images. Held as raw numbers rather than a `level::camera::CameraPose` to keep `core`
    /// independent of `level`; degrees, because that is what a human types.
    pub pose: Option<[f32; 5]>,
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
                "-pose" => o.pose = take_value(&mut i).as_deref().and_then(parse_pose),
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

/// `x,y,z,yawDeg,pitchDeg` → five finite numbers, or nothing.
///
/// All-or-nothing on purpose: a pose that is silently half-applied would defeat the flag's only
/// job, which is that two runs framed the same way really are framed the same way.
fn parse_pose(spec: &str) -> Option<[f32; 5]> {
    let mut out = [0.0_f32; 5];
    let mut count = 0usize;
    for field in spec.split(',') {
        let value: f32 = field.trim().parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        *out.get_mut(count)? = value;
        count += 1;
    }
    (count == 5).then_some(out)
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

    #[test]
    fn pose_takes_five_comma_separated_numbers() {
        let o = parse(&["-pose", "20,36,6.5,0,-3"]);
        assert_eq!(o.pose, Some([20.0, 36.0, 6.5, 0.0, -3.0]));
    }

    #[test]
    fn pose_tolerates_spaces_around_the_numbers() {
        assert_eq!(
            parse(&["-pose", " 1 , 2 , 3 , 4 , 5 "]).pose,
            Some([1.0, 2.0, 3.0, 4.0, 5.0])
        );
    }

    /// A malformed pose must not silently become a *different* pose: the whole point of the flag is
    /// that a frame is reproducible, so anything but five finite numbers is refused outright.
    #[test]
    fn a_malformed_pose_is_refused_rather_than_partially_applied() {
        for spec in [
            "1,2,3",         // too few
            "1,2,3,4,5,6",   // too many
            "1,2,three,4,5", // not a number
            "1,2,3,4,nan",   // not finite
            "1,2,3,4,inf",   // not finite
            "",              // empty
        ] {
            assert_eq!(parse(&["-pose", spec]).pose, None, "{spec:?}");
        }
        assert_eq!(parse(&["-pose"]).pose, None);
    }
}
