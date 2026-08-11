//! `FontMgr` — the process-wide `.mlf` cache every widget asks for its face **by name**.
//!
//! [`super::font`] reads one file. This reads the whole set, because that is the shape the
//! interface needs: `text_font`/`textbox_font` are NAMES in `Scripts/interface/*.txt`
//! (`msg_s` 51 rows, `mila_s` 8, `oskar` 7, `smallest` 6, `msg_b` 1, `mila_b` 1, `biggest` 1 —
//! seven of the nine shipped faces), and every consumer resolves them through one singleton.
//!
//! # The original
//!
//! `FontMgr::FontMgr` (`sub_4B89E0`, `0x4B89E0`) stores `"fonts/"` at `this+40` and `".mlf"` at
//! `this+44`; `FontMgr::Get` (`sub_4B9130`, `0x4B9130`) concatenates them around the caller's name
//! and answers out of its own cache. The singleton is `dword_70E848`, read by `sub_48DA20` (the
//! `text` widget's layout) and `sub_48DB70` (its draw).
//!
//! # Why this does not read files itself
//!
//! Everything a `.mlf` is reached through in this port goes past `shell::Assets` — the overlay
//! index, so a mod's own font wins the same way its own texture does. A cache in `model/` that
//! opened files by path would bypass that. So the caller does the reading and this owns the map;
//! [`FontMgr::path`] is the one piece of the original's own arithmetic that stays here.

use super::font::Font;
use std::collections::BTreeMap;

/// ≙ `FontMgr` (ctor `sub_4B89E0`, `0x4B89E0`): faces by name, loaded at most once each.
///
/// A face that failed to load is remembered as a failure, not retried: the original's `Get`
/// likewise caches whatever its loader produced. [`FontMgr::get`] answers `None` for it forever
/// after, which is what makes a missing font cost one log line rather than one per frame.
#[derive(Debug, Clone, Default)]
pub struct FontMgr {
    faces: BTreeMap<String, Option<Font>>,
}

impl FontMgr {
    /// `"fonts/"` and `".mlf"` — both literals of `sub_4B89E0`'s constructor body.
    pub const PREFIX: &'static str = "fonts/";
    /// See [`FontMgr::PREFIX`].
    pub const SUFFIX: &'static str = ".mlf";

    #[must_use]
    pub fn new() -> FontMgr {
        FontMgr::default()
    }

    /// ≙ the concatenation inside `FontMgr::Get` (`sub_4B9130`, `0x4B9130`): `fonts/<name>.mlf`.
    #[must_use]
    pub fn path(name: &str) -> String {
        format!("{}{name}{}", FontMgr::PREFIX, FontMgr::SUFFIX)
    }

    /// ≙ `FontMgr::Get` (`sub_4B9130`, `0x4B9130`) — the cached face, or `None` if it was asked
    /// for and could not be read.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Font> {
        self.faces.get(name).and_then(Option::as_ref)
    }

    /// Has this name been asked for at all? Distinguishes "never requested" from "requested and
    /// missing", which is what keeps a caller from re-reading a file that is not there.
    #[must_use]
    pub fn is_resolved(&self, name: &str) -> bool {
        self.faces.contains_key(name)
    }

    /// Records the outcome of one load attempt. `None` means the file was missing or malformed.
    pub fn insert(&mut self, name: &str, font: Option<Font>) {
        self.faces.insert(name.to_owned(), font);
    }

    /// Loads `name` through `read` unless it is already resolved, and answers the cached face.
    /// `read` is handed the logical path [`FontMgr::path`] builds, never a bare name.
    pub fn load_with(
        &mut self,
        name: &str,
        read: impl FnOnce(&str) -> Option<Font>,
    ) -> Option<&Font> {
        if !self.is_resolved(name) {
            let font = read(&FontMgr::path(name));
            self.insert(name, font);
        }
        self.get(name)
    }

    /// How many distinct faces have been asked for, loaded or not.
    #[must_use]
    pub fn len(&self) -> usize {
        self.faces.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// The names that resolved to a real face, in name order.
    pub fn loaded(&self) -> impl Iterator<Item = &str> {
        self.faces
            .iter()
            .filter(|(_, font)| font.is_some())
            .map(|(name, _)| name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::font::{Glyph, GLYPHS};

    fn stub(line_height: u32) -> Font {
        Font {
            line_height,
            glyphs: vec![Glyph::default(); GLYPHS],
            atlas_width: 1,
            atlas_height: 1,
            atlas: vec![0],
        }
    }

    #[test]
    fn the_path_is_the_two_literals_of_the_constructor() {
        assert_eq!(FontMgr::path("msg_s"), "fonts/msg_s.mlf");
        assert_eq!(FontMgr::path("biggest"), "fonts/biggest.mlf");
    }

    #[test]
    fn a_face_is_read_once_and_answered_from_the_cache_afterwards() {
        let mut manager = FontMgr::new();
        let mut reads = 0;
        for _ in 0..3 {
            let font = manager.load_with("msg_s", |path| {
                reads += 1;
                assert_eq!(path, "fonts/msg_s.mlf");
                Some(stub(15))
            });
            assert_eq!(font.map(|font| font.line_height), Some(15));
        }
        assert_eq!(reads, 1, "the manager is a cache, not a loader loop");
        assert_eq!(manager.len(), 1);
        assert_eq!(manager.loaded().collect::<Vec<_>>(), ["msg_s"]);
    }

    #[test]
    fn a_face_that_failed_is_not_retried_and_is_still_marked_resolved() {
        let mut manager = FontMgr::new();
        let mut reads = 0;
        for _ in 0..3 {
            assert!(manager
                .load_with("nope", |_| {
                    reads += 1;
                    None
                })
                .is_none());
        }
        assert_eq!(reads, 1);
        assert!(manager.is_resolved("nope"));
        assert!(manager.get("nope").is_none());
        assert_eq!(manager.loaded().count(), 0);
        // ...and a name never asked for is distinguishable from one that failed.
        assert!(!manager.is_resolved("mila_s"));
    }

    #[test]
    fn several_faces_live_side_by_side() {
        let mut manager = FontMgr::new();
        manager.insert("msg_s", Some(stub(15)));
        manager.insert("oskar", Some(stub(11)));
        assert_eq!(manager.get("msg_s").map(|f| f.line_height), Some(15));
        assert_eq!(manager.get("oskar").map(|f| f.line_height), Some(11));
        assert_eq!(manager.loaded().collect::<Vec<_>>(), ["msg_s", "oskar"]);
    }
}
