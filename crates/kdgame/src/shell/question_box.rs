//! The yes/no confirmation box — `sub_47A9C0`, drawn from `Scripts/interface/QuestionBox.txt`.
//!
//! The original asks it exactly where a decision cannot be taken back. The one this port needs is
//! `OptionsScreen::onWidget`'s `exit` branch (`sub_47EFE0`, recon `docs/audit/recon-ingame-menu.md`
//! §5.2): the string `"mm_exitfromgame"` goes through `sub_479AC0` (localization) into `sub_47A9C0`,
//! and only a "yes" sets `OptionsScreen+160 = 1`, which is what tears the level down.
//!
//! # ⚠️ Modal there, a state machine here
//!
//! **[ВЫВ]** `sub_47A9C0` blocks in a nested modal loop and returns the answer as an `int`.
//!
//! What that rests on, in full: the recon itself left this open — `recon-ingame-menu.md` §7
//! UNRESOLVED-4 says verbatim «`sub_47A9C0` (вопрос да/нет) разобран только по имени таблицы
//! `QuestionBox.txt`; что он возвращает и как крутит собственный модальный цикл — **не проверял**».
//! The chain that makes it plausible is `sub_47A9C0` → `sub_4764D0` → `sub_4AEB40`, whose callee
//! list holds `sub_403810` (the per-frame update) — i.e. a callee that pumps frames from inside the
//! call. That is a HEX-RAYS reading of a call graph, and this project has been burned by pseudocode
//! twice; nobody has stepped `sub_47A9C0` in a disassembler or watched it run.
//!
//! None of which changes what this port must do: a `winit` event loop cannot block whatever
//! `sub_47A9C0` does, so the box is a piece of state the host owns, feeds events to first, and asks
//! for an [`Answer`]. Nothing else about it is invented — the table, the two buttons, the backdrop
//! and the text resource are all the shipped data's.
//!
//! # What this deliberately is NOT
//!
//! Not a general "message box". `MessageBox/ask.tga` has siblings in the shipped art and the engine
//! has other modal shapes, but nothing in this port calls them, and a widget with no caller is the
//! defect this project audits for. One question, two buttons.

use crate::level::ui::{Rect, UiBuilder};
use crate::logic::interface::Screen;
use crate::logic::str_res::StringTable;
use crate::shell::Assets;

/// The table `sub_47A9C0` builds its dialog from.
pub const TABLE: &str = "QuestionBox";

/// What the box has been told, if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Still waiting.
    Pending,
    /// `yes` — the caller's irreversible thing may proceed.
    Yes,
    /// `no` — put everything back.
    No,
}

/// One `yes`/`no` question, already laid out and ready to draw.
pub struct QuestionBox {
    screen: Screen,
    /// Where the sheet's top-left corner sits in the 800×600 canvas.
    offset: (i32, i32),
    /// The widget the mouse went down on, so a press that slides off the button does not fire —
    /// the same rule `skin_ui::widget::Hotspot` applies in the menu.
    pressed: Option<String>,
}

impl QuestionBox {
    /// Read `QuestionBox.txt`, resolve `key` through `str_res.txt`, and centre the sheet.
    ///
    /// `None` when the table is missing — a caller that cannot ask the question must not pretend it
    /// got an answer, so the sites below treat `None` as "do nothing at all".
    ///
    /// ⚠️ **[ВЫВОД ПОРТА]** the centring, exactly as in
    /// [`crate::shell::options_screen::OptionsScreenView::open`]: `(canvas - sheet) / 2` with
    /// integer division. `sub_45CAF0` centres a child dialog in its parent, but the rounding of an
    /// odd remainder was not read.
    #[must_use]
    pub fn open(
        assets: &Assets,
        strings: &StringTable,
        key: &str,
        canvas: (i32, i32),
    ) -> Option<QuestionBox> {
        // `sub_479AC0` is the localization step: what reaches the widget is the RESOLVED sentence.
        // A key with no row resolves to the EMPTY string (`sub_5230E0`, [`StringTable::get`]'s own
        // doc) -- the original's own behaviour, so the box would show its buttons over a blank
        // rather than printing a key at the player.
        Self::ask(assets, strings, strings.get(key).to_owned(), canvas)
    }

    /// The same box, built from a sentence the caller has ALREADY composed.
    ///
    /// Exists because not every question in the original is a bare key: `gf_can_exit_level`
    /// («Вы действительно хотите выйти на уровень %s?») reaches `sub_550A90` through an `sprintf`
    /// (`sub_492000` at `0x56A0xx`, fed the destination's `LevelName`), so its text is composed
    /// before the box is built, not looked up inside it. `strings` is still needed — the sheet's own
    /// widget tips are localized from it either way ([`Screen::resolve_tips`]).
    #[must_use]
    pub fn ask(
        assets: &Assets,
        strings: &StringTable,
        text: String,
        canvas: (i32, i32),
    ) -> Option<QuestionBox> {
        let bytes = std::fs::read(assets.screen_file(TABLE)).ok()?;
        let mut screen = Screen::parse(&format!("{TABLE}.txt"), &bytes).ok()?;
        screen.resolve_tips(strings);
        crate::level::scene::set_widget_text(&mut screen, "text", text);
        let (left, top, right, bottom) = screen.sheet.bounds();
        let offset = (
            (canvas.0 - (right - left)) / 2,
            (canvas.1 - (bottom - top)) / 2,
        );
        Some(QuestionBox {
            screen,
            offset,
            pressed: None,
        })
    }

    /// Every picture and face the sheet names, for a host that preloads its interface art.
    #[must_use]
    pub fn assets(&self) -> crate::level::ui::ScreenAssets {
        crate::level::ui::screen_assets(&self.screen)
    }

    /// Re-centre for a canvas of `(width, height)` — see
    /// [`crate::shell::options_screen::OptionsScreenView::layout`] for why the window rather than
    /// the parent sheet.
    pub fn layout(&mut self, width: i32, height: i32) {
        let (left, top, right, bottom) = self.screen.sheet.bounds();
        self.offset = ((width - (right - left)) / 2, (height - (bottom - top)) / 2);
    }

    pub fn render_ui(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        builder.screen_at(&self.screen, self.offset.0, self.offset.1, clip);
    }

    /// The widget under the cursor, in the sheet's own coordinates.
    fn hit(&self, x: i32, y: i32) -> Option<&str> {
        self.screen
            .hit_test(x - self.offset.0, y - self.offset.1)
            .map(|widget| widget.name.as_str())
    }

    /// Press. Always consumes the event: the box is modal, so a click that misses both buttons is
    /// swallowed rather than reaching whatever is underneath.
    pub fn on_mouse_down(&mut self, x: i32, y: i32) {
        self.pressed = self.hit(x, y).map(str::to_owned);
    }

    /// The window lost focus while the button was held: the press is forgotten.
    ///
    /// The `Released` edge is delivered to whatever window took the focus, so a press kept here
    /// would be matched against a release the player made somewhere else entirely — an Alt-Tab out
    /// and back would answer «да» to a question nobody clicked twice. The box has no pressed
    /// picture of its own, so nothing else has to be undone.
    pub fn on_focus_lost(&mut self) {
        self.pressed = None;
    }

    /// Release. Answers only when press and release landed on the same button.
    pub fn on_mouse_up(&mut self, x: i32, y: i32) -> Answer {
        let pressed = self.pressed.take();
        match (pressed.as_deref(), self.hit(x, y)) {
            (Some("yes"), Some("yes")) => Answer::Yes,
            (Some("no"), Some("no")) => Answer::No,
            _ => Answer::Pending,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

    fn shipped() -> Option<QuestionBox> {
        let base = PathBuf::from(GAME_DIR);
        if !base.is_dir() {
            eprintln!("skip: {GAME_DIR} is not mounted");
            return None;
        }
        let assets = Assets::new(base.clone());
        let strings = std::fs::read(assets.asset("scripts/logic/str_res.txt"))
            .ok()
            .and_then(|bytes| StringTable::parse("str_res.txt", &bytes).ok())
            .expect("the shipped str_res.txt must parse");
        Some(
            QuestionBox::open(&assets, &strings, "mm_exitfromgame", (800, 600))
                .expect("the shipped QuestionBox.txt must build a box"),
        )
    }

    /// Geometry and content, in exact numbers: the sheet is `0,0,313,127`, so a centred box sits at
    /// `((800-313)/2, (600-127)/2)`, and the `text` widget carries the RESOLVED sentence, not the
    /// key.
    #[test]
    fn the_shipped_table_builds_a_centred_box_carrying_the_localized_question() {
        let Some(box_) = shipped() else {
            return;
        };
        assert_eq!(box_.offset, (243, 236));
        let (left, top, right, bottom) = box_.screen.sheet.bounds();
        assert_eq!((left, top, right, bottom), (0, 0, 313, 127));

        let crate::logic::interface::Body::Text(style) = &box_
            .screen
            .widget("text")
            .expect("QuestionBox.txt has a `text` widget")
            .body
        else {
            panic!("`text` must be a text widget");
        };
        assert_eq!(style.text, "Завершить игру и выйти в главное меню?");
        assert_ne!(style.text, "mm_exitfromgame", "the key must be resolved");
        assert_eq!(style.font, "mila_s");
        assert_eq!(style.color, 65280);
        // The backdrop and both buttons come off the same table.
        assert_eq!(
            box_.screen.image.as_deref(),
            Some("pictures/interface/MessageBox/ask.tga")
        );
        let assets = box_.assets();
        assert!(assets.fonts.contains("mila_s"));
        assert!(assets
            .pictures
            .contains("pictures/interface/MessageBox/yes_n.tga"));
    }

    /// Both answers, and both ways of NOT answering.
    #[test]
    fn a_click_answers_only_when_press_and_release_share_a_button() {
        let Some(mut box_) = shipped() else {
            return;
        };
        // `yes` is `40,99,95,123` in sheet coordinates -> `283,335 .. 338,359` on screen.
        let (yes_x, yes_y) = (243 + 67, 236 + 111);
        // `no` is `150,99,205,123` -> `393,335 .. 448,359`.
        let (no_x, no_y) = (243 + 177, 236 + 111);
        assert_eq!(box_.hit(yes_x, yes_y), Some("yes"));
        assert_eq!(box_.hit(no_x, no_y), Some("no"));

        box_.on_mouse_down(yes_x, yes_y);
        assert_eq!(box_.on_mouse_up(yes_x, yes_y), Answer::Yes);

        box_.on_mouse_down(no_x, no_y);
        assert_eq!(box_.on_mouse_up(no_x, no_y), Answer::No);

        // Pressed on one button, released on the other: no answer, and the press is spent.
        box_.on_mouse_down(yes_x, yes_y);
        assert_eq!(box_.on_mouse_up(no_x, no_y), Answer::Pending);
        assert_eq!(box_.on_mouse_up(yes_x, yes_y), Answer::Pending);

        // A click on the backdrop is swallowed and answers nothing.
        box_.on_mouse_down(243 + 10, 236 + 10);
        assert_eq!(box_.on_mouse_up(243 + 10, 236 + 10), Answer::Pending);
        // ...and so is one clean outside the sheet.
        assert_eq!(box_.hit(0, 0), None);
    }

    /// ⛔ P0, from this widget's side: a hand that trembles between press and release still answers.
    ///
    /// The menu's sibling path lost every click to exactly that tremor (`Hotspot::on_mouse` was
    /// told the button was up on each move, which un-pressed the button). This box cannot have that
    /// bug — it keeps the press by widget NAME and is never shown a move at all — but "cannot have"
    /// is a claim, so it is measured. The host's half of the same gesture is
    /// `GameScene`'s own test.
    #[test]
    fn a_trembling_hand_still_answers_no() {
        let Some(mut box_) = shipped() else {
            return;
        };
        let (no_x, no_y) = (243 + 177, 236 + 111);
        box_.on_mouse_down(no_x, no_y);
        // One pixel away, still inside `no` (`150,99,205,123` -> `393,335 .. 448,359`).
        assert_eq!(box_.hit(no_x + 1, no_y), Some("no"));
        assert_eq!(box_.on_mouse_up(no_x + 1, no_y), Answer::No);

        // ...and the other side: a release that drifted onto the OTHER button answers nothing.
        let (yes_x, yes_y) = (243 + 67, 236 + 111);
        box_.on_mouse_down(no_x, no_y);
        let answer = box_.on_mouse_up(yes_x, yes_y);
        assert_ne!(answer, Answer::No);
        assert_ne!(answer, Answer::Yes);
        assert_eq!(answer, Answer::Pending);
    }

    /// Alt-Tab in mid-click: the press is forgotten, so the release that arrives with the focus
    /// answers nothing.
    #[test]
    fn losing_the_focus_forgets_the_press() {
        let Some(mut box_) = shipped() else {
            return;
        };
        let (yes_x, yes_y) = (243 + 67, 236 + 111);
        box_.on_mouse_down(yes_x, yes_y);
        assert_eq!(box_.pressed.as_deref(), Some("yes"));
        box_.on_focus_lost();
        assert_eq!(box_.pressed, None);
        let answer = box_.on_mouse_up(yes_x, yes_y);
        assert_ne!(answer, Answer::Yes, "a cancelled press must not answer");
        assert_eq!(answer, Answer::Pending);
    }

    /// No table, no box — the caller must not be handed one that cannot be answered.
    #[test]
    fn a_missing_table_yields_no_box() {
        let assets = Assets::new(PathBuf::from("/nonexistent-kdr-root"));
        assert!(QuestionBox::open(
            &assets,
            &StringTable::default(),
            "mm_exitfromgame",
            (800, 600)
        )
        .is_none());
    }
}
