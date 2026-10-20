//! Строка версии оригинала в левом нижнем углу меню («Ver. 1.64.000»).
//!
//! # Что делает оригинал
//!
//! Конструктор `MenuMgr` (`sub_477CF0`, код 1.64: `polmis.exe` ВЗ и `kdgame.exe` ремастера — по
//! одним адресам) создаёт виджет текста `version` (`sub_486C40("version")`, `0x477F26`) и вешает
//! его на сам `MenuMgr` (`sub_4BAB00`, `0x477F40`) `{ДИЗ}`:
//! * текст — поток `"Ver. "` + major (`[0x6F3244]` = 1) + `"."` + minor в два знака с нулями
//!   (`[0x6F3248]` = 64) + `"."` + сборка в три знака с нулями (`[0x70D924]`, `0x477FF8`);
//!   сборка лежит в `.data` без начального значения, и записи в неё в коде нет (в образе один
//!   читатель, кроме этого, — `0x491066`), поэтому всегда `000` — так и на снимке владельца;
//! * при запущенном моде (байт `+0x98` объекта мода, `0x478015`; его ставит `sub_404530`, когда
//!   открывается `<Mods>/<имя>/info.txt`) — хвост `" mod: "` и строка `+0x74` (`0x47802C`). Это
//!   ВТОРАЯ строка объекта мода, `sub_404530` её только создаёт пустой (имя мода — четвёртая,
//!   `+0x8C`), поэтому на экране `"Ver. 1.64.000 mod: "` без имени;
//! * прямоугольник `(5, 585)–(300, 599)` (слот `+0x9C`, `0x478042..0x478057`), шрифт `"tip"` и
//!   цвет — ЧИСЛО `0x4E595A` (слот `+0xA0` = `sub_487050(name, color)`, `push 0x4E595A` /
//!   `push 0x684D10 "tip"`, `0x478060`; Hex-Rays печатает его адресом `loc_4E5958 + 2`);
//!   выравнивание `+0x74` виджета конструктор `sub_486C40` ставит в 0 — влево и вверх.
//!
//! Рисуется после всех форм (`sub_47AB50`: формы `sub_4BB4A0`, потом виджет, если виден);
//! видимым его делает оболочка меню (`sub_477860`, слот `+68`, 1), прячет игра (`sub_477A90`,
//! 0) — строка стоит на КАЖДОЙ форме меню, а на уровне её нет.
//!
//! Доремастер (`game.exe` 1.8.0, конструктор `MenuMgr` `0x4D4A70`): тот же виджет `version`
//! (`0x4D4CDD`) и прямоугольник (`0x4D4EC9..0x4D4EE4`), шрифт `"tip"`, цвет `0x00FF00`
//! (`0x4D4EF0`), текст `"Ver. "`, 1, `"."`, 8 в два знака с нулём и `" РЕМАСТЕР WWW.REALITY413.RU"`
//! (`0x4D4D0D..0x4D4DB1`) — без сборки. Формат
//! `"Ver. %d.%0.2d.%0.3d"` в `game.exe` (`0x46E8D5`) пишет журнал падения `Crush_*.log`, не меню.
//! Строка `mod_info` 1.8 (`(600, 585)–(799, 599)`, «mod: …» при моде) в порт не перенесена.
//!
//! # Правило порта
//!
//! Ремастер строку НЕ рисует: номер нарисован на фоне меню («ver. 2.04»/«ver. 2.05»,
//! [`options::game_version`]) — решение владельца. Номер берётся там же, где подпись окна
//! настроек ([`options::game_version::detect_version`]: exe игры, иначе ресурсы); номера нет —
//! нет и строки.

use crate::core::game_dir::GameKind;
use crate::data::Assets;
use crate::model::font::Font;
use crate::model::text::{layout_paragraph, HAlign, VAlign};
use skin_ui::raster::Canvas;

/// Прямоугольник виджета на холсте 800×600: `left, top, right, bottom` `{ДИЗ 0x478042}`.
pub const RECT: (i32, i32, i32, i32) = (5, 585, 300, 599);

/// Шрифт виджета `{ДИЗ 0x478067 push 0x684D10 "tip"}`.
pub const FONT: &str = "tip";

/// Цвет строки ВЗ `{ДИЗ 0x478060 push 0x4E595A}`.
pub const COLOR_1_64: u32 = 0x004E_595A;

/// Цвет строки доремастера `{ДИЗ game.exe 0x4D4EF0 push 0xFF00}`.
pub const COLOR_1_8: u32 = 0x0000_FF00;

/// Текст строки версии игры `game` с номером `version` («1.64», «1.08» — как отдаёт
/// [`options::game_version::detect_version`]); `mod_active` — запущен ли мод. `None` — строку
/// не рисовать (ремастер, номер неизвестен).
#[must_use]
pub fn text(game: GameKind, version: Option<&str>, mod_active: bool) -> Option<String> {
    let version = version?;
    match game {
        GameKind::PowerOfLaw => Some(format!(
            "Ver. {version}.000{}",
            if mod_active { " mod: " } else { "" }
        )),
        GameKind::PreRemaster18 => Some(format!("Ver. {version} РЕМАСТЕР WWW.REALITY413.RU")),
        GameKind::KdrRemaster | GameKind::Unknown => None,
    }
}

/// Цвет строки игры `game`.
#[must_use]
pub fn color(game: GameKind) -> u32 {
    match game {
        GameKind::PreRemaster18 => COLOR_1_8,
        _ => COLOR_1_64,
    }
}

/// Готовая к рисованию строка версии: текст, шрифт и цвет.
pub struct VersionLine {
    text: String,
    font: Font,
    color: u32,
}

impl VersionLine {
    /// Строка версии установки `assets`; `None` — у этой игры её нет или нет шрифта.
    #[must_use]
    pub fn load(assets: &Assets) -> Option<Self> {
        let game = assets.game();
        if !matches!(game, GameKind::PowerOfLaw | GameKind::PreRemaster18) {
            return None;
        }
        let version = options::game_version::detect_version(&assets.base, game);
        let game_mod = crate::core::config::registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .text("game.mod")
            .to_owned();
        let mod_active = crate::data::vfs::active_mod_dir(&assets.base, &game_mod).is_some();
        let text = text(game, version.as_deref(), mod_active)?;
        let Some(font) = crate::shell::loading_screen::load_font(assets, FONT) else {
            eprintln!("kdrport menu: нет шрифта {FONT} — строка версии «{text}» не рисуется");
            return None;
        };
        Some(Self {
            text,
            font,
            color: color(game),
        })
    }

    /// Текст строки.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Нарисовать строку в её прямоугольнике: влево и вверх, одной строкой.
    pub fn draw(&self, canvas: &mut Canvas) {
        let (left, top, right, bottom) = RECT;
        let bytes: Vec<u8> = self
            .text
            .chars()
            .filter_map(mll_core::text::encode_cp1251)
            .collect();
        let paragraph = layout_paragraph(
            &self.font,
            &bytes,
            HAlign::Left,
            VAlign::Top,
            (right - left) as u32,
            (bottom - top) as u32,
            0,
        );
        crate::shell::loading_screen::draw_paragraph(
            canvas,
            &self.font,
            &paragraph,
            left,
            top,
            bottom - top,
            0,
            self.color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_of_law_shows_the_build_and_the_mod_tail() {
        assert_eq!(
            text(GameKind::PowerOfLaw, Some("1.64"), false).as_deref(),
            Some("Ver. 1.64.000")
        );
        assert_eq!(
            text(GameKind::PowerOfLaw, Some("1.64"), true).as_deref(),
            Some("Ver. 1.64.000 mod: ")
        );
        assert_eq!(color(GameKind::PowerOfLaw), 0x004E_595A);
    }

    #[test]
    fn preremaster_shows_its_own_tail_in_green() {
        assert_eq!(
            text(GameKind::PreRemaster18, Some("1.08"), false).as_deref(),
            Some("Ver. 1.08 РЕМАСТЕР WWW.REALITY413.RU")
        );
        assert_eq!(color(GameKind::PreRemaster18), 0x0000_FF00);
    }

    #[test]
    fn remaster_and_unknown_numbers_draw_nothing() {
        assert_eq!(text(GameKind::KdrRemaster, Some("2.05"), false), None);
        assert_eq!(text(GameKind::Unknown, Some("1.64"), false), None);
        assert_eq!(text(GameKind::PowerOfLaw, None, false), None);
        assert_eq!(text(GameKind::PreRemaster18, None, false), None);
    }

    /// Данных нет (ремастерный разбор без паков) — строки нет, рисовать нечего.
    #[test]
    fn an_empty_install_has_no_line() {
        let root =
            std::env::temp_dir().join(format!("kdr-version-line-empty-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert!(VersionLine::load(&Assets::with_mod(root.clone(), "")).is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
