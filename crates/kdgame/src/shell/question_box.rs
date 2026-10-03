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
//!
//! # ⌨️ Two buttons, two ways to press them
//!
//! The box also answers `Y`/`N` — see [`QuestionBox::on_event`] for the disassembly. That is not a
//! convenience: it is the reason `QuestionBox` overrides the keyboard slot at all, and one of only
//! two forms in the shell that do.

use crate::level::ui::{Rect, UiBlend, UiBuilder, UiResources};
use crate::logic::interface::Screen;
use crate::logic::str_res::StringTable;
use crate::shell::Assets;
use skin_ui::raster::Canvas;
use skin_ui::scene::{UiElementState, UiEvent};
use winit::keyboard::KeyCode;

/// The table `sub_47A9C0` builds its dialog from.
pub const TABLE: &str = "QuestionBox";

/// What the box has been told, if anything.
///
/// ≙ `QuestionBox+0x60`, an `int`: **[ДИЗ]** `sub_477370` writes `1` for «да» and `0` for «нет»,
/// and `0x4773A7 cmp dword ptr [esi+0x60], -1` is the sentinel test for «ещё не отвечено» —
/// [`Answer::Pending`] IS that `-1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Still waiting — the original's `-1`.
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
    /// ≙ `QuestionBox+0x60` — the ONE field both inputs write, `-1` ([`Answer::Pending`]) until
    /// one of them does.
    ///
    /// **[ДИЗ]** the mouse path is slot 41 (`sub_476CC0`), which writes `+0x60` off the widget
    /// NAME (`yes`/`no`); the keyboard path is slot 37 (`sub_477370`), which writes the same
    /// `+0x60` off two scan codes. Two inputs, one answer — so this port keeps a single writer
    /// ([`QuestionBox::record`]) rather than a second branch of logic.
    answer: Answer,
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
            answer: Answer::Pending,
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

    /// The SAME walk [`Self::render_ui`] emits, flattened onto a CPU [`Canvas`] — the menu host
    /// (`MenuScene`) has no GPU quad pipeline, so its question is composited here:
    /// pictures source-over verbatim, glyphs as atlas coverage tinted by the quad's colour
    /// (the atlas byte is coverage AND brightness at once — `sub_4B9B00`'s `0x01010101 * b`).
    /// 1:1, never scaled, clipped to the canvas — the same contract [`UiQuad`] carries.
    pub fn composite(&self, resources: &UiResources, canvas: &mut Canvas) {
        let clip = [0, 0, canvas.w as i32, canvas.h as i32];
        let mut builder = UiBuilder::new(resources);
        self.render_ui(&mut builder, clip);
        let frame = builder.finish();
        for quad in frame.quads {
            let Some(texture) = frame.textures.get(quad.texture) else {
                continue;
            };
            let (source_w, source_h) = (texture.image.width as i32, texture.image.height as i32);
            let rgba = texture.image.rgba.as_slice();
            let [left, top, right, bottom] = quad.dst;
            for y in top.max(0)..bottom.min(canvas.h as i32) {
                for x in left.max(0)..right.min(canvas.w as i32) {
                    let (sx, sy) = (quad.src[0] + (x - left), quad.src[1] + (y - top));
                    if sx < 0 || sy < 0 || sx >= source_w || sy >= source_h {
                        continue;
                    }
                    let offset = ((sy * source_w + sx) * 4) as usize;
                    let source = match quad.blend {
                        UiBlend::Picture => {
                            let (b, g, r, a) = (
                                rgba[offset] as u32,
                                rgba[offset + 1] as u32,
                                rgba[offset + 2] as u32,
                                rgba[offset + 3] as u32,
                            );
                            (a << 24) | (r << 16) | (g << 8) | b
                        }
                        UiBlend::Glyph => {
                            // Coverage comes from the atlas byte; RGB from the quad's colour.
                            let coverage = rgba[offset] as f32 / 255.0;
                            let channel = |value: f32| ((value * coverage) * 255.0 + 0.5) as u32;
                            (channel(quad.color[3]) << 24)
                                | (channel(quad.color[0]) << 16)
                                | (channel(quad.color[1]) << 8)
                                | channel(quad.color[2])
                        }
                    };
                    let index = (y as u32 * canvas.w + x as u32) as usize;
                    canvas.px[index] = skin_ui::raster::over(source, canvas.px[index]);
                }
            }
        }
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
        // Copied out before [`Self::record`] borrows `self` mutably; the ORIGINAL compares the
        // widget's name too (`sub_476CC0`), so the name is what this keeps.
        let hit = self.hit(x, y).map(str::to_owned);
        match (pressed.as_deref(), hit.as_deref()) {
            (Some("yes"), Some("yes")) => self.record(Answer::Yes),
            (Some("no"), Some("no")) => self.record(Answer::No),
            _ => Answer::Pending,
        }
    }

    /// ⌨️ One keyboard event — the SECOND way into the one answer.
    ///
    /// **[ДИЗ]** vtable `QuestionBox` = `0x687C24`, slot 37 → `sub_477370`. `QuestionBox` is only
    /// the second form in the whole shell that overrides this slot (`CreditsMenu` is the other;
    /// `MainMenu`/`GameMenu`/`OptionsScreen` keep the `sub_630B80` stub `mov al,1 / ret`), and it
    /// overrides it exactly for these two keys:
    ///
    /// ```text
    /// 0x477387  cmp byte ptr [0x70DA9D], 0     ; DIK_Y = 0x70DA9D - 0x70DA88 = 0x15
    /// 0x47738E  je  0x477397
    /// 0x477390  mov dword ptr [esi+0x60], 1    ; ответ = ДА
    /// 0x477397  cmp byte ptr [0x70DAB9], 0     ; DIK_N = 0x70DAB9 - 0x70DA88 = 0x31
    /// 0x47739E  je  0x4773A7
    /// 0x4773A0  mov dword ptr [esi+0x60], 0    ; ответ = НЕТ
    /// 0x4773A7  cmp dword ptr [esi+0x60], -1   ; ещё не отвечено?
    /// 0x4773AD  mov byte ptr [esi+0x5C], 1     ; ...нет: «закрыться»
    /// 0x4773B1  xor al, al                     ; 0 = модальный цикл окончен
    /// 0x4773B5  mov al, 1                      ; ...да: крутиться дальше
    /// ```
    ///
    /// The array's base is proved rather than guessed: **[ДИЗ]** `sub_4A8D90` @ `0x4A8DC2` does
    /// `memset(0x70DA88, 0, 0x300)` — three adjacent 256-byte DIK-indexed arrays (`0x70DA88`,
    /// `0x70DB88`, `0x70DC88`).
    ///
    /// ⛔ **Exactly two `cmp byte ptr` in the whole body**, so exactly two keys: no `Enter`, no
    /// `Esc`, no `Space`. Convenience the original does not have is invention, and the answer is
    /// irreversible in both directions here.
    ///
    /// **Scan codes, not characters.** `0x15`/`0x31` are DirectInput positions, so the layout is
    /// irrelevant: on ЙЦУКЕН the physical `Y` prints «Н» and still means ДА. `winit`'s `KeyCode`
    /// is a physical position too, which is why [`KeyCode::KeyY`]/[`KeyCode::KeyN`] is the literal
    /// translation and no character mapping belongs anywhere near this.
    ///
    /// # ⚠️ Two things this does NOT prove
    ///
    /// **[ВЫВ]** the PRESS edge. `0x70DA88` and `0x70DB88` are both 256 bytes and both cleared by
    /// that one `memset`; what distinguishes them is **not established** (press vs. release is the
    /// recon's hypothesis, nothing more), so «по нажатию или по отпусканию» is not settled by the
    /// disassembly. This port answers on `Pressed` with `repeat: false` because that is what every
    /// other key in this port's menus does. Lead for whoever settles it: disassemble `0x4F18E0`
    /// (the `GetDeviceData` buffer, bit `0x80`) and see which branch writes which array.
    ///
    /// ⚠️ **Only while the box is up.** The very same byte `0x70DA9D` is read by `sub_402CF0` as
    /// «switch to the personal camera». There is no conflict in the original because the question
    /// is modal and eats the input — so `Y` must never be bound globally to reach this.
    pub fn on_event(&mut self, event: &UiEvent) -> Answer {
        let UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        } = event
        else {
            return Answer::Pending;
        };
        match code {
            KeyCode::KeyY => self.record(Answer::Yes),
            KeyCode::KeyN => self.record(Answer::No),
            _ => Answer::Pending,
        }
    }

    /// The single writer of `+0x60`: ≙ `mov dword ptr [esi+0x60], 1|0`, reached from the mouse
    /// slot and the keyboard slot alike.
    fn record(&mut self, answer: Answer) -> Answer {
        self.answer = answer;
        answer
    }

    /// What the box has been told so far — [`Answer::Pending`] ≙ the original's `-1`, i.e. the
    /// form has no business closing yet (`0x4773A7`).
    #[must_use]
    pub fn answer(&self) -> Answer {
        self.answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn shipped() -> Option<QuestionBox> {
        let base = crate::test_support::paths::game_dir();
        if !base.is_dir() {
            eprintln!("skip: {} is not mounted", base.display());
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
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

    fn key(code: KeyCode) -> UiEvent {
        UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        }
    }

    /// ⌨️ **[ДИЗ]** `sub_477370`: `Y` (DIK `0x15`) writes `+0x60 = 1`, `N` (DIK `0x31`) writes
    /// `+0x60 = 0`, and only then may the form close.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn y_answers_yes_and_n_answers_no() {
        let Some(mut box_) = shipped() else {
            return;
        };
        assert_eq!(box_.answer(), Answer::Pending, "the `-1` sentinel");
        assert_eq!(box_.on_event(&key(KeyCode::KeyY)), Answer::Yes);
        assert_eq!(box_.answer(), Answer::Yes, "`+0x60` really was written");

        let Some(mut box_) = shipped() else {
            return;
        };
        assert_eq!(box_.on_event(&key(KeyCode::KeyN)), Answer::No);
        assert_eq!(box_.answer(), Answer::No);
    }

    /// ⛔ The guard against inventing convenience. The body of `sub_477370` holds EXACTLY two
    /// `cmp byte ptr` against the keyboard array, so exactly two keys answer this box.
    /// `Enter`/`Esc`/`Space` are the three a porter reaches for by reflex, and none of them is
    /// there — nor is any modifier state, nor a `Released` edge, nor auto-repeat.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn no_other_key_and_no_other_edge_answers_the_question() {
        let Some(mut box_) = shipped() else {
            return;
        };
        for code in [
            KeyCode::Enter,
            KeyCode::NumpadEnter,
            KeyCode::Escape,
            KeyCode::Space,
            // The layout trap, pinned as a NON-answer: on ЙЦУКЕН the physical `L` prints «Д»,
            // so a port that mapped CHARACTERS instead of scan codes would have made this «да» —
            // and would have made the physical `Y` («Н» on that layout) mean «нет», i.e. the exact
            // opposite of `0x477390`. The original reads DIK positions; so does this.
            KeyCode::KeyL,
            KeyCode::Digit1,
        ] {
            assert_eq!(
                box_.on_event(&key(code)),
                Answer::Pending,
                "{code:?} must not answer -- the original never reads it"
            );
            assert_eq!(box_.answer(), Answer::Pending);
        }

        // The RELEASE edge of the right key is not an answer either -- **[ВЫВ]**, see
        // [`QuestionBox::on_event`]: which of `0x70DA88`/`0x70DB88` is which front is unproved, so
        // this port answers on one edge only rather than on both.
        assert_eq!(
            box_.on_event(&UiEvent::Key {
                code: KeyCode::KeyY,
                state: UiElementState::Released,
                repeat: false,
            }),
            Answer::Pending
        );
        // ...and neither is a key the OS is auto-repeating.
        assert_eq!(
            box_.on_event(&UiEvent::Key {
                code: KeyCode::KeyY,
                state: UiElementState::Pressed,
                repeat: true,
            }),
            Answer::Pending
        );
        // Nor is anything that is not a key at all.
        assert_eq!(box_.on_event(&UiEvent::Focused(false)), Answer::Pending);
        assert_eq!(box_.answer(), Answer::Pending, "still `-1`");
    }

    /// One answer, two inputs (`sub_476CC0` and `sub_477370` write the same `+0x60`): a keyboard
    /// answer must leave the box in exactly the state a click leaves it in, and a half-finished
    /// click must not change what the keyboard says.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_keyboard_and_the_mouse_reach_the_same_answer() {
        let (Some(mut clicked), Some(mut typed)) = (shipped(), shipped()) else {
            return;
        };
        let (no_x, no_y) = (243 + 177, 236 + 111);
        clicked.on_mouse_down(no_x, no_y);
        assert_eq!(clicked.on_mouse_up(no_x, no_y), Answer::No);
        assert_eq!(typed.on_event(&key(KeyCode::KeyN)), Answer::No);
        assert_eq!(clicked.answer(), typed.answer());

        // A press held on `yes` does not stop `N` from answering, and does not survive it as a
        // «да» either: the keyboard slot writes the field outright.
        let Some(mut box_) = shipped() else {
            return;
        };
        let (yes_x, yes_y) = (243 + 67, 236 + 111);
        box_.on_mouse_down(yes_x, yes_y);
        assert_eq!(box_.on_event(&key(KeyCode::KeyN)), Answer::No);
        assert_eq!(box_.answer(), Answer::No);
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
