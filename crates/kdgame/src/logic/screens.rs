//! The in-game screen state machine, the anchor applier, and the two widget setters the drawing
//! half needs — everything that MOVES a [`Screen`](super::interface::Screen) after
//! [`super::interface`] has built it.
//!
//! [`super::interface`] is deliberately inert: it parses and it hit-tests, and it never changes a
//! region. This module is the other side of that split. It exists separately (rather than as more
//! `impl` blocks over there) because everything here needs something the loader cannot know — the
//! CURRENT VIDEO MODE, or a live game state.
//!
//! # The three original functions
//!
//! * `Screens::show` (`sub_4816D0`, `0x4816D0`) — eleven states, each naming one
//!   `Scripts/interface/<Name>.txt` child of `GameScreen`. [`GameScreenState`].
//! * `Dialog::ApplyAnchors` (slot 40, `sub_45CC10`, `0x45CC10`) — the ONLY adaptation the engine
//!   makes to a screen larger than the interface was authored for. [`apply_anchors`].
//! * `Static::SetState` (`sub_4BC060`, `0x4BC060`) — which of a `static`'s pictures is showing.
//!   [`set_static_state`].
//!
//! # ⭐ There is no virtual canvas. Widgets live in absolute device pixels.
//!
//! This is measured, not assumed: a linear pass over all 10041 decompiled functions for
//! `/ 800.0`, `/ 600.0`, `/ 640.0` and `/ 480.0` finds **zero** occurrences
//! (`docs/audit/m8/recon-widget-engine.md` §C.1). The `/ 1024.0` and `/ 768.0` divisions that do
//! exist belong to `Lagoon`, a root class outside the `Widget` tree entirely.
//!
//! The authored base is **640x480**, hard-coded in `Dialog::Dialog` (`0x45C9AD`:
//! `mov [esi+0x4C], 0x280` / `mov [esi+0x50], 0x1E0`) AFTER the table has been read, so it is the
//! same for all 43 shipped screens — including the seven whose own sheet says `0,0,800,600`.
//! Everything a bigger screen gets is [`apply_anchors`]: five corner rules, plus the screen's own
//! region stretched to `(0, 0, W, H)`.

use super::interface::{Body, Link, Region, Screen, Widget};

/// ≙ `sub_4816D0` (`0x4816D0`): which child screen of `GameScreen` is showing.
///
/// The codes are the function's own `switch` labels and the names are the C strings it compares —
/// each is a real `Scripts/interface/<Name>.txt`. Two states carry a side effect in the original
/// that this port does not reproduce yet, and both are recorded on the variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameScreenState {
    /// Take everything down (`sub_47B860(1)`, `sub_468050(gameScreen)`) — the plain HUD.
    #[default]
    None = 0,
    Inventory = 1,
    Trade = 2,
    Journal = 3,
    Dialog = 4,
    HeroInfo = 5,
    Helper = 6,
    /// Also `sub_465160(gameScreen)`.
    Options = 7,
    /// Also `sub_47B860(0)`. Entered by `HMForm::on_enter` (`sub_5502B0`) at the start of a
    /// computer side's turn.
    HiddenMovement = 8,
    /// Also `sub_47B860(0)`.
    Panic = 9,
    Description = 10,
}

impl GameScreenState {
    /// Every state in code order — the table `sub_4816D0` switches over.
    pub const ALL: [GameScreenState; 11] = [
        GameScreenState::None,
        GameScreenState::Inventory,
        GameScreenState::Trade,
        GameScreenState::Journal,
        GameScreenState::Dialog,
        GameScreenState::HeroInfo,
        GameScreenState::Helper,
        GameScreenState::Options,
        GameScreenState::HiddenMovement,
        GameScreenState::Panic,
        GameScreenState::Description,
    ];

    /// The argument `sub_4816D0` takes. A code outside `0..=10` reaches its `default:` and changes
    /// nothing, which is what `None` here means for a caller that got a number from elsewhere.
    #[must_use]
    pub fn from_code(code: i32) -> Option<GameScreenState> {
        GameScreenState::ALL
            .into_iter()
            .find(|state| *state as i32 == code)
    }

    /// The `Scripts/interface/<Name>.txt` stem this state activates, or `None` for
    /// [`GameScreenState::None`], which activates nothing.
    #[must_use]
    pub fn screen_name(self) -> Option<&'static str> {
        Some(match self {
            GameScreenState::None => return None,
            GameScreenState::Inventory => "InventoryScreen",
            GameScreenState::Trade => "TradeScreen",
            GameScreenState::Journal => "JournalScreen",
            GameScreenState::Dialog => "DialogScreen",
            GameScreenState::HeroInfo => "HeroInfoScreen",
            GameScreenState::Helper => "HelperScreen",
            GameScreenState::Options => "OptionsScreen",
            GameScreenState::HiddenMovement => "HiddenMovementScreen",
            GameScreenState::Panic => "PanicScreen",
            GameScreenState::Description => "DescriptionScreen",
        })
    }
}

/// ≙ the singleton `sub_4816D0` drives (`dword_70D3F4` → its `"GameScreen"` child): which in-game
/// screen is up right now.
///
/// ⚠️ **ONE current screen, no stack.** Recon left the modality question open and said so
/// (`docs/audit/m8/recon-screens.md` §6, UNRESOLVED): the transport is event `0xE` posted through
/// `sub_50F660`, and its receiver — `BaseForm` plus its five descendants `GameFormImp`,
/// `InventoryFormImp3`, `ShopFormImp`, `HMForm`, `PanicForm` — was not read. `sub_4816D0` ITSELF
/// keeps no stack: it activates one named child and nothing else, so a flat current-screen field
/// is what the disassembled function supports. If the receiver turns out to keep a LIFO, this type
/// is where it goes. Recorded in `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Screens {
    current: GameScreenState,
}

impl Screens {
    #[must_use]
    pub fn new() -> Screens {
        Screens::default()
    }

    /// ≙ `Screens::show` (`sub_4816D0`, `0x4816D0`).
    pub fn show(&mut self, state: GameScreenState) {
        self.current = state;
    }

    #[must_use]
    pub fn current(self) -> GameScreenState {
        self.current
    }

    /// The `.txt` stem of whatever is up, or `None` when only the HUD is.
    #[must_use]
    pub fn current_name(self) -> Option<&'static str> {
        self.current.screen_name()
    }
}

/// ≙ `Dialog::ApplyAnchors`, slot 40 (`sub_45CC10`, `0x45CC10`): re-place the anchored widgets for
/// a screen of `width` x `height` device pixels.
///
/// Three details are disassembled (`0x45CC10..0x45CD2E`) and all three are load-bearing:
///
/// 1. **It is INCREMENTAL.** The delta is against
///    [`Screen::applied_size`](super::interface::Screen::applied_size) — the size the anchors were
///    last applied at, seeded with 640x480 by the `Dialog` constructor — not against the base. A
///    repeat call at an unchanged size returns immediately (`test esi,esi; jne / test edi,edi; je`
///    at `0x45CC48`), so calling this every frame costs nothing and never drifts.
/// 2. **`left_top` is an EMPTY BRANCH.** The switch is `add eax,-2; cmp eax,3; ja default`, so
///    codes 0 and 1 fall through and the widget stays on its authored coordinates. That is the
///    original's behaviour, not a gap in this port.
/// 3. **`center` divides SIGNED, truncating toward zero** (`cdq; sub eax,edx; sar eax,1`), which
///    is Rust's `/ 2` and NOT `>> 1`. The two disagree by one for a widget wider than the screen.
///
/// `SetPos` (slot 23) is a RELATIVE shift and `MoveTo` (slot 24) an ABSOLUTE placement; `center`
/// is the only rule that uses the second.
///
/// The screen's own region is stretched to `(0, 0, width, height)` first
/// (`sub_4BA8C0(loc, 0, 0, ScreenW, ScreenH)`), which is what makes the whole window the screen's
/// hit area at any resolution.
pub fn apply_anchors(screen: &mut Screen, width: i32, height: i32) {
    let dx = width - screen.applied_size.0;
    let dy = height - screen.applied_size.1;
    screen.applied_size = (width, height);
    if dx == 0 && dy == 0 {
        return;
    }
    screen.sheet = Region::rect(0, 0, width, height);
    // Cloned because the map is walked while its widgets are mutated; the original walks an
    // `std::map` of raw `Widget*` and has no such problem.
    for (name, link) in screen.anchors.clone() {
        let Some(widget) = screen.widget_mut(&name) else {
            continue;
        };
        match link {
            // Codes 0 and 1 are the switch's `default`.
            Link::None | Link::LeftTop => {}
            Link::LeftBottom => widget.region.translate(0, dy),
            Link::RightTop => widget.region.translate(dx, 0),
            Link::RightBottom => widget.region.translate(dx, dy),
            Link::Center => {
                let (left, top, right, bottom) = widget.region.bounds();
                // `MoveTo(x, y)` == `SetPos(x - left, y - top)` (slot 24, `sub_4BAC20`).
                let x = (width - (right - left)) / 2;
                let y = (height - (bottom - top)) / 2;
                widget.region.translate(x - left, y - top);
            }
        }
    }
}

/// ≙ `Static::SetState` (`sub_4BC060`, `0x4BC060`): pick which of a `static`'s pictures shows.
///
/// The original guards the index against the picture COUNT (`this[19] = i; this[6] = images[i]`
/// only when `i < count`) and leaves the widget alone otherwise; reproduced. A non-`static` widget
/// has no state to set and is left alone too, which is what `sub_4657B0` relies on when it walks a
/// mixed list of HUD widgets.
///
/// Returns whether anything changed, so a caller can keep a redraw flag honest.
pub fn set_static_state(widget: &mut Widget, state: usize) -> bool {
    let Body::Static(art) = &mut widget.body else {
        return false;
    };
    if state >= art.images.len() {
        return false;
    }
    let changed = art.state != state;
    art.state = state;
    changed
}

/// ≙ `Widget::SetVisible`, slot 17 (`sub_4BB5B0`, `0x4BB5B0`): the `+20` byte.
///
/// The original also drops both focuses through the screen (`parent->vt[31]`) when the widget goes
/// invisible. This port has no focus manager yet — input still goes through
/// `crate::logic::cursor_manager` — so only the flag moves. Recorded in
/// `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
pub fn set_visible(widget: &mut Widget, visible: bool) {
    widget.visible = visible;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::interface::{Screen, BASE_HEIGHT, BASE_WIDTH};

    /// Two widgets anchored to the two corners `GameScreen.txt` actually uses, one centred one,
    /// and one with no anchor at all.
    const SHEET: &str = "name\ttype\tregion\tlink\tstatic_states\tstatic_image0\tstatic_image1\r\n\
\t\t0,0,640,480\t\t\t\t\r\n\
hud\twidget\t0,400,100,480\tleft_bottom\t\t\t\r\n\
clock\twidget\t600,0,640,40\tright_top\t\t\t\r\n\
box\twidget\t0,0,100,100\tcenter\t\t\t\r\n\
title\twidget\t10,10,50,20\tleft_top\t\t\t\r\n\
still\twidget\t10,30,50,40\t\t\t\t\r\n\
lamp\tstatic\t0,0,10,10\t\t2\ta.tga\tb.tga\r\n";

    fn sheet() -> Screen {
        Screen::parse("GameScreen.txt", SHEET.as_bytes()).expect("parse")
    }

    #[test]
    fn every_one_of_the_eleven_states_names_its_own_shipped_file() {
        assert_eq!(GameScreenState::ALL.len(), 11);
        for (code, state) in GameScreenState::ALL.into_iter().enumerate() {
            assert_eq!(state as i32, code as i32);
            assert_eq!(GameScreenState::from_code(code as i32), Some(state));
        }
        assert_eq!(GameScreenState::None.screen_name(), None);
        assert_eq!(
            GameScreenState::HiddenMovement.screen_name(),
            Some("HiddenMovementScreen")
        );
        assert_eq!(
            GameScreenState::Options.screen_name(),
            Some("OptionsScreen")
        );
        // Every non-zero state names a distinct file.
        let mut names: Vec<&str> = GameScreenState::ALL
            .into_iter()
            .filter_map(GameScreenState::screen_name)
            .collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count);
        assert_eq!(count, 10);
        // Out of range is the switch's `default`.
        assert_eq!(GameScreenState::from_code(11), None);
        assert_eq!(GameScreenState::from_code(-1), None);
    }

    #[test]
    fn the_manager_starts_on_the_bare_hud_and_remembers_what_was_shown() {
        let mut screens = Screens::new();
        assert_eq!(screens.current(), GameScreenState::None);
        assert_eq!(screens.current_name(), None);
        screens.show(GameScreenState::Inventory);
        assert_eq!(screens.current_name(), Some("InventoryScreen"));
        screens.show(GameScreenState::None);
        assert_eq!(screens.current_name(), None);
    }

    #[test]
    fn the_anchor_delta_is_against_the_last_applied_size_and_not_the_base() {
        let mut screen = sheet();
        assert_eq!(screen.applied_size, (BASE_WIDTH, BASE_HEIGHT));
        apply_anchors(&mut screen, 1024, 768);
        assert_eq!(screen.applied_size, (1024, 768));
        // dx = 384, dy = 288.
        assert_eq!(
            screen.widget("hud").expect("hud").region.bounds(),
            (0, 688, 100, 768)
        );
        assert_eq!(
            screen.widget("clock").expect("clock").region.bounds(),
            (984, 0, 1024, 40)
        );
        // A second call at the same size is a no-op, not a second shift.
        apply_anchors(&mut screen, 1024, 768);
        assert_eq!(
            screen.widget("hud").expect("hud").region.bounds(),
            (0, 688, 100, 768)
        );
        // ...and going back to the base takes it exactly back.
        apply_anchors(&mut screen, BASE_WIDTH, BASE_HEIGHT);
        assert_eq!(
            screen.widget("hud").expect("hud").region.bounds(),
            (0, 400, 100, 480)
        );
        assert_eq!(
            screen.widget("clock").expect("clock").region.bounds(),
            (600, 0, 640, 40)
        );
    }

    #[test]
    fn left_top_and_no_anchor_both_stay_exactly_where_the_file_put_them() {
        let mut screen = sheet();
        apply_anchors(&mut screen, 1280, 1024);
        assert_eq!(
            screen.widget("title").expect("title").region.bounds(),
            (10, 10, 50, 20),
            "`left_top` is an empty switch branch in the original"
        );
        assert_eq!(
            screen.widget("still").expect("still").region.bounds(),
            (10, 30, 50, 40),
            "an empty `link` is never registered at all"
        );
        // ...and only the anchored ones are in the map.
        assert_eq!(screen.anchors.len(), 4);
    }

    #[test]
    fn centring_is_absolute_and_truncates_toward_zero() {
        let mut screen = sheet();
        apply_anchors(&mut screen, 1024, 768);
        // (1024 - 100) / 2 = 462, (768 - 100) / 2 = 334 -- an ABSOLUTE placement, not a shift.
        assert_eq!(
            screen.widget("box").expect("box").region.bounds(),
            (462, 334, 562, 434)
        );
        // An odd screen narrower than the widget: -1 / 2 truncates to 0, while `>> 1` would give
        // the huge positive number an unsigned shift produces.
        let mut narrow = sheet();
        apply_anchors(&mut narrow, 99, 99);
        assert_eq!(
            narrow.widget("box").expect("box").region.bounds(),
            (0, 0, 100, 100)
        );
    }

    #[test]
    fn the_screens_own_region_is_stretched_to_the_whole_device() {
        let mut screen = sheet();
        assert_eq!(screen.sheet.bounds(), (0, 0, 640, 480));
        apply_anchors(&mut screen, 1024, 768);
        assert_eq!(screen.sheet.bounds(), (0, 0, 1024, 768));
        // ...which is what makes a point anywhere in the window belong to the screen at all --
        // `Screen::hit_test`'s first act is to reject anything outside the sheet.
        assert!(screen.sheet.contains(1000, 700));
        // ...and the widget the anchor just moved is reachable where it now is.
        assert_eq!(
            screen.hit_test(50, 700).map(|widget| widget.name.as_str()),
            Some("hud")
        );
    }

    #[test]
    fn a_static_state_is_bounded_by_the_picture_count_and_a_non_static_is_left_alone() {
        let mut screen = sheet();
        let lamp = screen.widget_mut("lamp").expect("lamp");
        assert!(set_static_state(lamp, 1));
        let Body::Static(art) = &lamp.body else {
            panic!("expected a static");
        };
        assert_eq!(art.state, 1);
        // Past the end changes nothing at all.
        assert!(!set_static_state(lamp, 2));
        let Body::Static(art) = &lamp.body else {
            panic!("expected a static");
        };
        assert_eq!(art.state, 1);
        // The same state again is not a change.
        assert!(!set_static_state(lamp, 1));

        let hud = screen.widget_mut("hud").expect("hud");
        assert!(!set_static_state(hud, 0));
    }

    #[test]
    fn visibility_is_the_plain_flag() {
        let mut screen = sheet();
        let hud = screen.widget_mut("hud").expect("hud");
        assert!(hud.visible);
        set_visible(hud, false);
        assert!(!hud.visible);
        // ...and an invisible widget stops answering hit tests, as slot 8 requires.
        assert_eq!(
            screen.hit_test(50, 450).map(|widget| widget.name.as_str()),
            None
        );
    }
}
