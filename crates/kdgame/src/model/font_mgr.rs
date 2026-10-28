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
    let font = Font::parse(name, &bytes).ok()?;
    attach_hd_atlas(assets, name, &font);
    Some(font)
}

/// Готовый HD-атлас гарнитуры `kdrport_hd/<игра>/fonts/<имя>.tga` (ровно в [`crate::shell::HD_SCALE`] раз больше атласа `.mlf`) кладётся в шрифт; нет файла, опция выключена или размер не тот — атлас построится увеличением оригинала при первом рисовании на HD-холсте ([`Font::hd_atlas`]).
fn attach_hd_atlas(assets: &Assets, name: &str, font: &Font) {
    if !crate::shell::hd_art_enabled() {
        return;
    }
    let Some(path) = assets.hd_picture(&format!("fonts/{name}.tga")) else {
        return;
    };
    let picture = std::fs::read(&path)
        .ok()
        .and_then(|bytes| skin_ui::tga::decode(&bytes).ok());
    match picture.and_then(|p| super::font_hd::HdAtlas::from_picture(&p, font, crate::shell::HD_SCALE)) {
        Some(atlas) => {
            font.set_hd_atlas(atlas);
        }
        None => eprintln!(
            "kdrport hd: {} не годится как HD-атлас гарнитуры {name} (нужен размер атласа .mlf x{}); строится из оригинала",
            path.display(),
            crate::shell::HD_SCALE
        ),
    }
}

/// То же, что [`load_face`], но отказ печатается строкой `kdrport:` в stderr (гарнитуры
/// интерфейса уровня: пропавший шрифт — одна строка лога, дальше `FontMgr` помнит провал).
#[must_use]
pub fn load_face_logged(assets: &Assets, name: &str) -> Option<Font> {
    let path = assets.asset(&FontMgr::path(name));
    match std::fs::read(&path) {
        Ok(bytes) => match Font::parse(name, &bytes) {
            Ok(font) => {
                attach_hd_atlas(assets, name, &font);
                Some(font)
            }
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_the_two_literals_of_the_constructor() {
        assert_eq!(FontMgr::path("msg_s"), "fonts/msg_s.mlf");
        assert_eq!(FontMgr::path("biggest"), "fonts/biggest.mlf");
    }
}
