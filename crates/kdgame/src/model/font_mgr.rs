//! `FontMgr` — процессный кэш `.mlf`, у которого каждый виджет просит свою гарнитуру **по имени**.
//!
//! [`super::font`] читает один файл; это читает весь набор, потому что именно такая форма нужна интерфейсу: `text_font`/`textbox_font` — ИМЕНА в `Scripts/interface/*.txt` (`msg_s` 51 строка, `mila_s` 8, `oskar` 7, `smallest` 6, `msg_b` 1, `mila_b` 1, `biggest` 1 — семь из девяти поставочных гарнитур), и каждый потребитель разрешает их через один синглтон.
//!
//! Оригинал: `FontMgr::FontMgr` (`sub_4B89E0`, `0x4B89E0`) хранит `"fonts/"` в `this+40` и `".mlf"` в `this+44`; `FontMgr::Get` (`sub_4B9130`, `0x4B9130`) клеит их вокруг имени вызывающего и отвечает из собственного кэша. Синглтон — `dword_70E848`, его читают `sub_48DA20` (раскладка `text`-виджета) и `sub_48DB70` (его рисование).
//!
//! Почему модуль сам файлов не читает: всё, до чего в порте добираются `.mlf`, идёт мимо `data::Assets` — индекс оверлеев, чтобы шрифт мода побеждал так же, как его собственная текстура. Кэш в `model/`, открывающий файлы по пути, это обошёл бы. Поэтому читает вызывающий, а модуль владеет картой; [`FontMgr::path`] — единственный кусок собственной арифметики оригинала, оставшийся здесь.

use super::font::Font;
use crate::data::vfs::Assets;
use std::collections::BTreeMap;

/// Прочитать гарнитуру `fonts/<name>.mlf` ([`FontMgr::path`]) через индекс оверлеев [`Assets`]:
/// шрифт мода побеждает так же, как его текстура. Отказ молчит — `None`.
#[must_use]
pub fn load_face(assets: &Assets, name: &str) -> Option<Font> {
    let bytes = std::fs::read(assets.asset(&FontMgr::path(name))).ok()?;
    Font::parse(name, &bytes).ok()
}

/// То же, что [`load_face`], но отказ печатается строкой `kdrport:` в stderr (гарнитуры
/// интерфейса уровня: пропавший шрифт — одна строка лога, дальше `FontMgr` помнит провал).
#[must_use]
pub fn load_face_logged(assets: &Assets, name: &str) -> Option<Font> {
    let path = assets.asset(&FontMgr::path(name));
    match std::fs::read(&path) {
        Ok(bytes) => match Font::parse(name, &bytes) {
            Ok(font) => Some(font),
            Err(error) => {
                eprintln!("kdrport: interface font unreadable: {error}");
                None
            }
        },
        Err(error) => {
            eprintln!("kdrport: no interface font ({}): {error}", path.display());
            None
        }
    }
}

/// ≙ `FontMgr` (ctor `sub_4B89E0`, `0x4B89E0`): гарнитуры по имени, каждая грузится не более одного раза.
///
/// Гарнитура, которая не загрузилась, запоминается как провал и не повторяется: `Get` оригинала так же кэширует всё, что выдал загрузчик. [`FontMgr::get`] навсегда отвечает для неё `None`, из-за чего отсутствующий шрифт стоит одной строки лога, а не одной на кадр.
#[derive(Debug, Clone, Default)]
pub struct FontMgr {
    faces: BTreeMap<String, Option<Font>>,
}

impl FontMgr {
    /// `"fonts/"` и `".mlf"` — оба литерала тела конструктора `sub_4B89E0`.
    pub const PREFIX: &'static str = "fonts/";
    /// См. [`FontMgr::PREFIX`].
    pub const SUFFIX: &'static str = ".mlf";

    #[must_use]
    pub fn new() -> FontMgr {
        FontMgr::default()
    }

    /// ≙ склейка внутри `FontMgr::Get` (`sub_4B9130`, `0x4B9130`): `fonts/<name>.mlf`.
    #[must_use]
    pub fn path(name: &str) -> String {
        format!("{}{name}{}", FontMgr::PREFIX, FontMgr::SUFFIX)
    }

    /// ≙ `FontMgr::Get` (`sub_4B9130`, `0x4B9130`) — кэшированная гарнитура или `None`, если её просили и прочитать не удалось.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn get(&self, name: &str) -> Option<&Font> {
        self.faces.get(name).and_then(Option::as_ref)
    }

    /// Просили ли это имя вообще? Различает «никогда не запрашивали» и «запрашивали, но нет», что и не даёт вызывающему перечитывать несуществующий файл.
    #[must_use]
    pub fn is_resolved(&self, name: &str) -> bool {
        self.faces.contains_key(name)
    }

    /// Записывает исход одной попытки загрузки. `None` — файла нет или он битый.
    pub fn insert(&mut self, name: &str, font: Option<Font>) {
        self.faces.insert(name.to_owned(), font);
    }

    /// Загружает `name` через `read`, если оно ещё не разрешено, и отвечает кэшированной гарнитурой. `read` получает логический путь, который строит [`FontMgr::path`], а не голое имя.
    #[cfg(test)]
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

    /// Сколько различных гарнитур запрашивали, загружены или нет.
    #[must_use]
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.faces.len()
    }

    /// Имена, разрешившиеся в настоящую гарнитуру, в порядке имён.
    #[cfg(test)]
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
        // ...а имя, которое не запрашивали, отличимо от провалившегося.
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
