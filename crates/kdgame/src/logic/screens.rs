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

/// ≙ the three global flags the session's screen openers toggle AROUND a `sub_4816D0` call — the
/// original's whole notion of "modality".
///
/// Each field is one global of the original, and each was traced to its readers by a linear scan of
/// the whole image for the literal address (not just the decompiled pseudocode), because a
/// pseudocode grep cannot see a read the decompiler failed on:
///
/// | field | global | setter | who reads it |
/// |---|---|---|---|
/// | [`Gates::world_render`] | `byte_70BC94` | `sub_522560` → `sub_4037F0` | `sub_4034F0`, the frame the profiler scope `"game.render"` opens — 4 refs total |
/// | [`Gates::camera_input`] | `byte_6F1001` | `sub_522510` | `sub_402CF0`, the camera-input tick — **exactly 2 refs in the image**, the write and this read |
/// | [`Gates::sound_groups`] | — | `sub_522520` | `Muffle::ISound::instance()->vt[13](id, !on)` for ids `3`, `5`, `2` |
///
/// ⭐ **`sub_522510` is NOT a world pause.** `HANDOFF.md` recorded it as "the world under an open
/// screen does not stop (`sub_522510(0)` not reproduced)"; the scan says its only reader is the
/// camera-input tick, so what an open screen actually takes away is the CAMERA, and the world keeps
/// ticking and drawing. The one thing that does stop the 3-D frame is
/// [`Gates::world_render`], and only `HMForm::activate` (`sub_5502B0`) ever clears it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gates {
    /// `byte_70BC94`: whether `sub_4034F0` draws the 3-D world at all.
    pub world_render: bool,
    /// `byte_6F1001`: whether `sub_402CF0` reads the camera keys, the wheel and the screen edge.
    pub camera_input: bool,
    /// Whether the three sound ids of [`CURTAIN_SOUND_GROUPS`] are audible.
    pub sound_groups: bool,
}

impl Default for Gates {
    /// Plain gameplay: everything on, which is what `sub_550490` (back to the game) sets.
    fn default() -> Gates {
        Gates {
            world_render: true,
            camera_input: true,
            sound_groups: true,
        }
    }
}

/// The three sound ids `sub_522520` passes to `Muffle::ISound`'s slot 13, in the original's own
/// order.
///
/// **Proven:** the call shape. Slot 13 (`vt+52`), two arguments `(id, on == 0)` — so the second is
/// "silence it" (polarity taken from the call sites: ordinary play is `sub_522520(1)`, the curtain
/// is `sub_522520(0)`) — and the ids are literally `3`, `5`, `2`.
///
/// ⚠️ **Assumed, NOT proven:** what those three ids name. Inside `muffle.dll` slot 13
/// (`0x10016F10`) indexes a group array by the id (`mov ecx,[esi+eax*4+0x10]` @ `0x1001AEE2`) and
/// calls slot 3 of what it finds. That array holds **7** groups — one root plus six built by the
/// loop `mov ebx, 6` @ `0x10019CB9` — and it is indexed from exactly one place in the whole DLL, so
/// nothing inside `muffle` names the slots. The `.seng` lexer has exactly six category keywords, in
/// token order `theme`(13) `effect`(14) `speech`(15) `menu`(16) `ambient`(17) `debug`(18).
/// [`muffle::group_index`] therefore assumes root = 0 and categories = 1..6 in that order, which
/// makes these three ids **`speech`, `ambient`, `effect`** — the set a curtain would sensibly
/// silence, leaving music and UI clicks. Recorded as a divergence risk in
/// `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`; the way to settle it is a live capture, not more
/// static reading.
pub const CURTAIN_SOUND_GROUPS: [u8; 3] = [3, 5, 2];

/// ≙ the `Session` singleton (`dword_70FDE0`, `sub_54F5D0`) as far as screens are concerned: which
/// in-game screen is up, and what the three [`Gates`] are while it is.
///
/// ⭐ **ONE current screen. There is no stack, and this is now settled rather than assumed.** The
/// session keeps a cache of six form objects (`session+2` `HMForm`, `+3` `ShopFormImp`, `+4`
/// `GameFormImp`, `+5` `PanicForm`, `+6` `InventoryFormImp3`, `+8` `JournalForm`) and **one**
/// current-form pointer at `session+0`. Every opener has the same shape: build-or-reuse its form,
/// store it in `session+0`, call the form's slot 1, flip the gates, and broadcast event `0xE`.
/// Slot 1 is what reaches `sub_4816D0` (`GameFormImp` → `sub_56F9F0` → `sub_4816D0(0)`,
/// `InventoryFormImp3` → `sub_58AB00` → `(1)`, `ShopFormImp` → `sub_588C30` → `(2)`, `JournalForm`
/// → `sub_591A70` → `(3)`, `HMForm` → `sub_5502B0` → `(8)`, `PanicForm` → `sub_56FB10` → `(9)`),
/// and `sub_4816D0` in turn activates exactly one named child of `GameScreen` and remembers it in a
/// single field, `gameScreen+160`. Modality is done by DISABLING THE SIBLINGS
/// (`sub_466FC0` walks every child and clears its input byte, sparing only the child named
/// `"HeroInfoScreen"`), never by pushing.
///
/// Event `0xE` itself turned out not to be the mechanism at all: `sub_50F660` is a broadcast over a
/// subscriber list, and its payload (`1` game, `2` trade, `3` hidden movement, `4` journal,
/// `5` inventory) is the outer application state, not a `sub_4816D0` code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Screens {
    current: GameScreenState,
    gates: Gates,
}

impl Screens {
    #[must_use]
    pub fn new() -> Screens {
        Screens::default()
    }

    /// ≙ `Screens::show` (`sub_4816D0`, `0x4816D0`) ALONE — the screen swap with no gate change.
    ///
    /// Three of the original's openers really do call it bare: `sub_54FBC0` (the in-game menu,
    /// code 7), `sub_54F7A0` and `sub_54F8F0` (the item description, code 10). None of the three
    /// touches a gate, so the camera still answers the arrow keys under an open `OptionsScreen`.
    /// That is the original's behaviour, not an omission — see [`Screens::open`].
    pub fn show(&mut self, state: GameScreenState) {
        self.current = state;
    }

    /// ≙ the session opener for `state`: `sub_4816D0` plus whatever gates that particular opener
    /// flips. The gate column is per-OPENER and asymmetric, so it is spelled out rather than
    /// derived:
    ///
    /// | opener | state | `world_render` | `camera_input` | `sound_groups` |
    /// |---|---|---|---|---|
    /// | `sub_550490` back to the game | [`GameScreenState::None`] | `1` | `1` | `1` |
    /// | `sub_550850` | `Inventory` | — | `0` | — |
    /// | `sub_550E90` | `Trade` | — | `0` | — |
    /// | `sub_550960` | `Journal` | — | `0` | — |
    /// | `sub_550550` + `sub_5502B0` | `HiddenMovement` | **`0`** | `0` | **`0`** |
    /// | `sub_550B40` | `Panic` | `1` | `0` | `1` |
    /// | `sub_54FBC0` / `sub_54F7A0` / `sub_54F8F0` | `Options`, `Description` | — | — | — |
    ///
    /// A dash is "this opener does not write that global", so the flag keeps whatever the previous
    /// opener left — which is why only the back-to-the-game opener restores anything, and why the
    /// port must not "tidy" the omissions into a symmetric enable/disable pair.
    pub fn open(&mut self, state: GameScreenState) {
        match state {
            GameScreenState::None => {
                self.set_world_render(true);
                self.set_camera_input(true);
                self.set_sound_groups(true);
            }
            GameScreenState::Inventory | GameScreenState::Trade | GameScreenState::Journal => {
                self.set_camera_input(false);
            }
            GameScreenState::HiddenMovement => {
                self.set_camera_input(false);
                self.set_world_render(false);
                self.set_sound_groups(false);
            }
            GameScreenState::Panic => {
                self.set_world_render(true);
                self.set_sound_groups(true);
                self.set_camera_input(false);
            }
            // `sub_54FBC0` / `sub_54F7A0` / `sub_54F8F0` write no gate at all.
            //
            // `Dialog` (code 4) and `Helper` (code 6) are here because their openers were NOT
            // found, not because they were read and found empty: `sub_4816D0` is the only caller
            // of theirs this recon reached. Leaving the gates alone is the conservative reading —
            // it is what the two openers that ARE known to be bare (`Options`, `Description`) do.
            GameScreenState::HeroInfo
            | GameScreenState::Helper
            | GameScreenState::Options
            | GameScreenState::Dialog
            | GameScreenState::Description => {}
        }
        self.show(state);
    }

    #[must_use]
    pub fn current(self) -> GameScreenState {
        self.current
    }

    /// The three globals as they stand right now.
    #[must_use]
    pub fn gates(self) -> Gates {
        self.gates
    }

    /// ≙ `sub_522560(on)` → `sub_4037F0` → `byte_70BC94 = on`.
    ///
    /// Public because the hidden-movement curtain writes it on its OWN clock as well as at the
    /// screen change: `sub_54F490` flips all three every `HMForm::tick` period
    /// ([`crate::logic::hidden_movement_screen::FormMgr`]). Both writers must land on one flag, the
    /// way they land on one global in the original.
    pub fn set_world_render(&mut self, on: bool) {
        self.gates.world_render = on;
    }

    /// ≙ `sub_522510(on)` → `byte_6F1001 = on`: whether `sub_402CF0` reads the camera at all.
    pub fn set_camera_input(&mut self, on: bool) {
        self.gates.camera_input = on;
    }

    /// ≙ `sub_522520(on)`: `ISound::vt[13](id, on == 0)` over [`CURTAIN_SOUND_GROUPS`].
    ///
    /// The write REACHES the mixer from here, on change only, because that is where the original
    /// puts it: `sub_522520` IS the setter, and the three vtable calls are its whole body. An
    /// earlier revision re-asserted the three ids once a frame from the camera tick, which is 180
    /// cross-thread messages a second saying nothing changed.
    pub fn set_sound_groups(&mut self, on: bool) {
        if self.gates.sound_groups == on {
            return;
        }
        self.gates.sound_groups = on;
        apply_sound_groups(on);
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

/// ⭐ **L1** ≙ `sub_45CC10` `case 5` as `GameScreen` applies it to a NESTED SCREEN: put the whole
/// window in the middle of the device and move nothing inside it.
///
/// # Why a nested screen is not anchored like a widget sheet
///
/// `[ДИЗ]` `sub_461C70` (the `GameScreen` constructor) builds every in-game screen and registers
/// each one with the SAME call — `sub_45CDC0(this, child, 5)`, where `5` is [`Link::Center`]:
/// `InventoryScreen`, `TradeScreen`, `JournalScreen`, `DialogScreen`, `HeroInfoScreen`,
/// `HelperScreen`, `FlagDescScreen`, `HiddenMovementScreen`, `PanicScreen`. The three panels the
/// HUD owns are in the same list with the other codes (`WeaponIcon` `2`, `MessageWindow` `4`, six
/// `VehicleMonitor`s `3`), which is what [`crate::level::hud::Hud`]'s own placement already does.
///
/// Slot 40 ([`apply_anchors`]) is then called on the HOST sheet and on nothing else: its four
/// direct callers in the image are `sub_461C70` (`GameScreen`) and the constructors of the three
/// shell menus, `sub_475660` / `sub_4757D0` / `sub_4758F0`, each of which registers its content
/// with code `5` and immediately anchors ITSELF. So a nested screen never has its own children
/// re-anchored; it is placed as a unit, and its contents keep the places the sheet gives them
/// because `SetPos` (slot 23, `sub_4BABC0`) writes a TRANSLATION MATRIX into `Widget::Location`
/// rather than moving rectangles.
///
/// In this port a widget region is already stored RELATIVE to
/// [`Screen::origin`](super::interface::Screen::origin) (`Screen::from_table` subtracts it at load,
/// `Screen::hit_test` and `UiBuilder::screen_at` add it back), so translating the sheet IS the
/// translation matrix — nothing inside has to be touched.
///
/// Returns the window's new top-left corner, i.e. the offset any layer drawn in the screen's own
/// coordinates has to add — the slot grids of `InventoryScreen`/`TradeScreen` and the three nested
/// sheets of `JournalScreen` come from their own tables and are not widgets of this screen.
///
/// ⛔ Before L1 this port ran [`apply_anchors`] over these screens instead. On the one sheet whose
/// backdrop is smaller than the window (`DialogScreen`, `0,0,500,300`) that put the frame in the
/// corner, the text in the middle of the SCREEN and the `back` button in the screen's bottom-right
/// — the live run of 2026-08-19, findings 1 and 2.
pub fn center_child_screen(screen: &mut Screen, width: i32, height: i32) -> (i32, i32) {
    let (left, top, right, bottom) = screen.sheet.bounds();
    // The same signed, truncating-toward-zero halving `apply_anchors` proves for `Link::Center`
    // (`cdq; sub eax,edx; sar eax,1`), and the same absolute `MoveTo` (slot 24, `sub_4BAC20`).
    let x = (width - (right - left)) / 2;
    let y = (height - (bottom - top)) / 2;
    screen.sheet.translate(x - left, y - top);
    (x, y)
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

/// ≙ the body of `sub_522520(on)`: the three ids of [`CURTAIN_SOUND_GROUPS`], each handed to
/// `ISound`'s slot 13 with `on == 0` as its "silence it" flag.
///
/// A no-op when the sound system is not up — `Sound::with` answers `None` then, which is the state
/// every test runs in.
pub fn apply_sound_groups(on: bool) {
    let _ = muffle::Sound::with(|sound| {
        for group in CURTAIN_SOUND_GROUPS {
            sound.set_group_muted(usize::from(group), !on);
        }
    });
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

    /// The gate column of [`Screens::open`], opener by opener. Written as exact triples rather
    /// than "the camera is off" properties, so a mutant that flips one flag of one row cannot
    /// survive.
    #[test]
    fn every_opener_writes_exactly_the_gates_its_original_writes() {
        // Plain gameplay is all three on.
        let screens = Screens::new();
        assert_eq!(
            screens.gates(),
            Gates {
                world_render: true,
                camera_input: true,
                sound_groups: true
            }
        );

        // `sub_550850` / `sub_550E90` / `sub_550960` take the CAMERA and nothing else. The world
        // keeps drawing -- that is the point of the `sub_522510` refutation.
        for state in [
            GameScreenState::Inventory,
            GameScreenState::Trade,
            GameScreenState::Journal,
        ] {
            let mut screens = Screens::new();
            screens.open(state);
            assert_eq!(
                screens.gates(),
                Gates {
                    world_render: true,
                    camera_input: false,
                    sound_groups: true
                },
                "{state:?}"
            );
            assert!(
                screens.gates().world_render,
                "{state:?} must NOT stop the world -- `sub_522510` is a camera gate"
            );
        }

        // `sub_5502B0` is the only thing in the image that clears `byte_70BC94`.
        let mut curtain = Screens::new();
        curtain.open(GameScreenState::HiddenMovement);
        assert_eq!(
            curtain.gates(),
            Gates {
                world_render: false,
                camera_input: false,
                sound_groups: false
            }
        );

        // `sub_550B40` turns the world and the sound back ON on its way into the panic screen,
        // and only takes the camera.
        let mut panic = Screens::new();
        panic.open(GameScreenState::HiddenMovement);
        panic.open(GameScreenState::Panic);
        assert_eq!(
            panic.gates(),
            Gates {
                world_render: true,
                camera_input: false,
                sound_groups: true
            }
        );

        // The bare openers write no gate: whatever the previous screen left, stays.
        for state in [
            GameScreenState::Options,
            GameScreenState::Description,
            GameScreenState::HeroInfo,
            GameScreenState::Helper,
            GameScreenState::Dialog,
        ] {
            let mut screens = Screens::new();
            screens.open(GameScreenState::Inventory);
            let before = screens.gates();
            screens.open(state);
            assert_eq!(screens.gates(), before, "{state:?} writes no gate");
            assert!(
                !screens.gates().camera_input,
                "{state:?} does not RESTORE the camera either"
            );
        }

        // ...and only `sub_550490` restores anything.
        let mut back = Screens::new();
        back.open(GameScreenState::HiddenMovement);
        back.open(GameScreenState::None);
        assert_eq!(back.gates(), Gates::default());
        assert_eq!(back.current(), GameScreenState::None);
    }

    /// `Screens::show` is the bare `sub_4816D0` and must not touch a gate, or the three openers
    /// that call it bare would stop being distinguishable from the ones that do not.
    #[test]
    fn show_alone_never_touches_a_gate() {
        let mut screens = Screens::new();
        screens.open(GameScreenState::HiddenMovement);
        let gates = screens.gates();
        screens.show(GameScreenState::None);
        assert_eq!(screens.current(), GameScreenState::None);
        assert_eq!(screens.gates(), gates);
        assert!(!screens.gates().world_render);
    }

    #[test]
    fn the_three_curtain_sound_ids_are_the_originals_own_three() {
        assert_eq!(CURTAIN_SOUND_GROUPS, [3, 5, 2]);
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

    /// ⭐ **L1.** The 500x300 window of `DialogScreen.txt`, with the two anchors it really carries.
    const WINDOW: &str = "name\ttype\tregion\tlink\timage\r\n\
\t\t0,0,500,300\t\tpictures/interface/DialogScreen/dialog.tga\r\n\
back\tbutton\t418,263,486,291\tright_bottom\t\r\n\
content\ttextbox\t120,25,409,286\tcenter\t\r\n\
portrait\twidget\t5,155,115,284\t\t\r\n";

    fn window() -> Screen {
        Screen::parse("DialogScreen.txt", WINDOW.as_bytes()).expect("parse")
    }

    /// ⭐ **L1.** A nested screen moves as ONE unit: the sheet lands in the middle of the device and
    /// every widget keeps its authored place INSIDE the frame.
    #[test]
    fn a_nested_screen_is_centred_whole_and_nothing_inside_it_moves() {
        let mut screen = window();
        let authored = screen.widget("back").expect("back").region.bounds();
        let origin = center_child_screen(&mut screen, 800, 600);
        // (800 - 500) / 2, (600 - 300) / 2 -- the same absolute `MoveTo` a `center` widget gets.
        assert_eq!(origin, (150, 150));
        assert_eq!(screen.sheet.bounds(), (150, 150, 650, 450));
        assert_eq!(screen.origin(), (150, 150));
        // Widget regions are stored relative to the origin, so NONE of them changed...
        assert_eq!(
            screen.widget("back").expect("back").region.bounds(),
            authored,
            "the button keeps its place inside the frame"
        );
        // ...and the button is hit-testable exactly where the frame now draws it.
        assert_eq!(
            screen
                .hit_test(150 + 450, 150 + 275)
                .map(|widget| widget.name.as_str()),
            Some("back")
        );
        // The top-left corner, where the whole window used to sit, answers nothing at all now.
        assert_eq!(screen.hit_test(10, 10).map(|w| w.name.as_str()), None);
        // ...and the point the button occupied while the window was in the corner is now plain
        // window background, which is exactly the miss the player got before L1.
        assert_eq!(
            screen.hit_test(450, 275).map(|w| w.name.as_str()),
            Some("content")
        );
    }

    /// Re-placing at the same size must not drift — `MoveTo` is absolute, not a shift, and the
    /// overlay calls this every frame.
    #[test]
    fn centring_a_nested_screen_twice_lands_it_in_the_same_place() {
        let mut screen = window();
        let first = center_child_screen(&mut screen, 1600, 1200);
        let bounds = screen.sheet.bounds();
        let second = center_child_screen(&mut screen, 1600, 1200);
        assert_eq!(first, second);
        assert_eq!(screen.sheet.bounds(), bounds);
        // ...and a change of size moves it to the new middle, not by a delta from the old one.
        let third = center_child_screen(&mut screen, 800, 600);
        assert_eq!(third, (150, 150));
        assert_eq!(screen.sheet.bounds(), (150, 150, 650, 450));
    }

    /// A window WIDER than the device: the halving truncates toward zero, exactly as the
    /// `center` branch of `apply_anchors` does, and the sheet lands at the origin rather than at
    /// the huge positive number an unsigned shift would give.
    #[test]
    fn a_nested_screen_larger_than_the_device_lands_at_the_corner() {
        let mut screen = window();
        assert_eq!(center_child_screen(&mut screen, 499, 299), (0, 0));
        assert_eq!(screen.sheet.bounds(), (0, 0, 500, 300));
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
