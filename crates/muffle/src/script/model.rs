//! Parsed `.seng` model. Grammar/token set proven from the lexer literals table
//! (RECON.md Phase 0.5): 6 categories, 7 properties, 4 lifecycle flags.

/// Block category (token ids 13–18 in the original lexer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Effect,
    Theme,
    Ambient,
    Speech,
    Debug,
    Menu,
}

/// Lifecycle hint (`permanent` / `discard` / `precache`; default = none given).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lifecycle {
    #[default]
    Default,
    Permanent,
    Discard,
    Precache,
}

/// `cone <numbers...>;` — DS3D sound-cone parameters, stored losslessly
/// (no shipped script uses it; runtime effect deferred — YAGNI).
#[derive(Debug, Clone, PartialEq)]
pub struct Cone {
    pub params: Vec<f32>,
}

/// One parsed block: `<category> <name> { <property>; ... }`.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundDef {
    pub category: Category,
    pub name: String,
    /// `file "vfs/path"` — `None` => supplied at call time (the variant string).
    pub file: Option<String>,
    /// `None` = no repeat; `Some(-1)` = bare `repeat` (infinite loop);
    /// `Some(0)` = `repeat 0` (play once — corpus evidence: `amb_onetime`).
    pub repeat: Option<i64>,
    /// `use3D`/`no3D`; default true (3D on).
    pub spatial: bool,
    /// `distance <min> <max>` — 3D rolloff range.
    pub distance: Option<(f32, f32)>,
    pub cone: Option<Cone>,
    /// `volume <f>` — base gain, multiplied by the API volume arg. Default 1.0.
    pub volume: f32,
    pub lifecycle: Lifecycle,
}

impl SoundDef {
    pub fn new(category: Category, name: impl Into<String>) -> Self {
        SoundDef {
            category,
            name: name.into(),
            file: None,
            repeat: None,
            spatial: true,
            distance: None,
            cone: None,
            volume: 1.0,
            lifecycle: Lifecycle::Default,
        }
    }

    /// True only for bare `repeat` (`Some(-1)`); `repeat 0` plays once.
    pub fn loops(&self) -> bool {
        self.repeat == Some(-1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_engine() {
        let d = SoundDef::new(Category::Effect, "bullet");
        assert_eq!(d.volume, 1.0);
        assert!(d.spatial);
        assert_eq!(d.repeat, None);
        assert_eq!(d.file, None);
        assert_eq!(d.lifecycle, Lifecycle::Default);
        assert!(!d.loops());
    }

    #[test]
    fn repeat_semantics() {
        let mut d = SoundDef::new(Category::Ambient, "amb_onetime");
        d.repeat = Some(-1);
        assert!(d.loops());
        d.repeat = Some(0); // `repeat 0` = play once (corpus: amb_onetime/lodinamic2d)
        assert!(!d.loops());
    }
}
