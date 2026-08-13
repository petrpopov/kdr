//! M8 block 9 — the hidden-movement CURTAIN: `HiddenMovementScreen` plus the form machine that
//! raises and lowers it.
//!
//! [`super::hidden_movement`] (M7) is the camera MASK — "may this particular body be watched".
//! This module is the other, independent half: while a computer side takes its turn the engine
//! **covers the picture of the world completely** and shows a full-screen backdrop with a progress
//! bar. The two meet only in that both live inside somebody else's turn.
//!
//! # ⭐ The player does not see the world at all
//!
//! `HiddenMovementScreen`'s render slot (slot 15, `sub_474CC0`, `0x474CC0`) is disassembled at
//! `0x474CC0..0x474D10` and its first act — before anything is drawn — is a device `Clear`:
//!
//! ```text
//! mov  eax,[esi]; call [eax+0x48]      ; slot 18 = isVisible; nothing happens when it is 0
//! cmp  byte ptr [0x70D3CA], 0
//! jne  .only_bar
//! call 0x492910                        ; the device
//! push 0 / 1.0f / 0 / 1 / 0 / 0        ; Clear(dwCount=0, lpRects=0, dwFlags=1 /*TARGET*/,
//! push a2; mov ecx,esi; call 0x4BB4A0  ;       dwColor=0, dvZ=1.0f, dwStencil=0), Dialog::render
//! .only_bar:
//! mov  ecx,[esi+0x5C]; jmp [[ecx]+0x3C]   ; slot 15 of the clip widget -- the bar, always
//! ```
//!
//! So this is stronger than the project's older note "the camera does not follow a hidden move":
//! there is no picture to follow. `1065353216 = 0x3F800000` is `1.0f`, the D3D7 `Clear` depth.
//!
//! `byte_70D3CA` is BSS, default `0`, and is written in exactly one place — `sub_46A8C0`, the
//! console command **`hm <arg>`** (`byte_70D3CA = (arg == "0")`). It is a debugging toggle, not a
//! menu option: with it set the world stays visible and only the bar is drawn on top. Reproduced as
//! [`FormMgr::set_bar_only`].
//!
//! # The bar is a CLIPPING WRAPPER, not a stretched picture
//!
//! The constructor (`sub_473E10`, `0x473E10`) takes the `progress` row OUT of the dialog's child
//! list, news a fresh `Widget("progress")` (`operator new(0x40)`), makes the new widget a child of
//! `background` and the original row a child of THAT, and remembers the wrapper's full width. The
//! picture never moves and is never scaled; the wrapper's width is cut
//! (`sub_475000`, [`HiddenMovementScreen::set_progress`]).
//!
//! # The shipped anomalies, reproduced rather than fixed
//!
//! * **13 picture columns, `static_states = 12`.** `sub_48BA10` reads `static_image0..n-1` with
//!   `n = atoi(static_states)`, so the thirteenth (`back_e0` again) is never loaded. `half` is 6
//!   either way. On disk there are only EIGHT distinct files; five table entries are repeats.
//! * **The "civil" half is not civil.** `pick_backdrop` splits the set in two at `half`, and the
//!   padding puts `back_e`/`back_e0` inside the lower half — so the civilian branch shows an enemy
//!   backdrop one time in three. That is the shipped data's own defect; this port reproduces the
//!   list and the split exactly.
//! * **`HMForm` reads a byte its constructors do not initialise.** The object is
//!   `operator new(0x10)` and all three inline constructors write exactly three fields
//!   (`0x55120D..0x551221`: vptr, `next_time = 0`, `period = 3.0f`). `HMForm::tick` (`0x54F740`)
//!   then does `movzx eax, byte [ecx+0xC]` every three seconds and re-asserts the curtain with it.
//!
//!   ⛔ **The older note here — "nothing writes that byte, ever" — was WRONG and is withdrawn
//!   (`PLAN.md` A5).** Its writer is [`FormMgr::set_camera_take`] ≙ `CameraDeviceImp` slot 3
//!   (`sub_54F3C0`, `0x54F3C0`), and it is the entire reason the curtain ever comes down in the
//!   middle of a computer turn: a watched activity drops it, the end of that activity brings it
//!   back. Reading the note as "the value is a constant we get to pick" is what left the port
//!   drawing the backdrop over every activity it had just decided to show.
//!
//!   The constructor seed of `true` stands and is correct — `on_enter` zeroes `next_time`, so the
//!   first tick of a turn must RE-ASSERT the curtain rather than cancel it. Only the window before
//!   the first camera take reads genuine heap garbage in the original
//!   (`crates/kdgame/oracle/KNOWN_DIVERGENCES.md`).

use super::interface::{Body, Region, Screen};
use super::rng::Lehmer;
use super::screens::{apply_anchors, set_static_state, GameScreenState, Screens};
use crate::level::ui::{intersect, screen_assets, Rect, ScreenAssets, UiBuilder};

/// The backdrop row of `Scripts/interface/HiddenMovementScreen.txt` — `static`, `0,0,640,480`,
/// `link=center`, thirteen `static_image` columns.
pub const BACKGROUND: &str = "background";

/// The bar row — `static`, `172,437,625,452`, one picture.
pub const PROGRESS: &str = "progress";

/// `HMForm`'s own re-assert period: `mov dword ptr [esi+8], 0x40400000` at `0x551219` — `3.0f`.
pub const HM_PERIOD: f32 = 3.0;

/// Side code whose turn shows the UPPER half of the backdrop set (`HMForm::on_event`, `0x54FAE0`).
pub const SIDE_ENEMY: i32 = 2;

/// Side code whose turn shows the LOWER half.
pub const SIDE_CIVILIAN: i32 = 8;

/// ≙ the index arithmetic inside `HiddenMovementScreen::pick_backdrop` (`sub_474D10`,
/// `0x474D10`), disassembled at `0x474D10..0x474D57`:
///
/// ```text
/// a2 == 1:  esi = [edi+0x64]; call rand; cdq; idiv esi; edx += esi   ; the UPPER half
/// a2 == 0:  call rand; cdq; idiv [edi+0x64]                          ; the LOWER half
/// otherwise: nothing at all -- neither branch is taken
/// ```
///
/// Three details the recon report's prose and this disassembly settle between them: the argument
/// `1` is the upper half and `0` the lower (not the other way round); the division is `idiv`, and
/// the value used is the REMAINDER `edx`; and the `+ half` happens after it, so the two halves are
/// disjoint by construction whatever the draw was.
///
/// `None` for `half == 0`, which is the original's own division by zero — the port refuses rather
/// than faults, since a backdrop with no pictures cannot show one anyway.
#[must_use]
pub fn backdrop_index(half: usize, draw: u32, upper_half: bool) -> Option<usize> {
    if half == 0 {
        return None;
    }
    let index = draw as usize % half;
    Some(if upper_half { index + half } else { index })
}

// ---------------------------------------------------------------------------------------------
// the screen
// ---------------------------------------------------------------------------------------------

/// ≙ `HiddenMovementScreen` (vtable `0x687484`), as its constructor `sub_473E10` (`0x473E10`)
/// leaves it: build the screen from `HiddenMovementScreen.txt`, pull the `progress` row out of the
/// dialog's children, wrap it in a clipping widget parented to `background`, and remember the
/// wrapper's full width and half the backdrop count.
///
/// The field names are the original's offsets: [`Self::bar`] is `this[22]` (`+0x58`),
/// [`Self::clip`] `this[23]` (`+0x5C`), [`Self::full_width`] `this[24]` (`+0x60`),
/// [`Self::half`] `this[25]` (`+0x64`).
///
/// Both [`Self::bar`] and [`Self::clip`] are held in `background`-LOCAL pixels, because in the
/// original both are descendants of `background` and `Widget::RecalcAbsolute` (slot 38,
/// `sub_4BAE00`) adds the parent's accumulated offset at draw time. That nesting is load-bearing
/// and not a detail: `background` carries `link=center`, so on any window bigger than 640x480 the
/// bar has to travel with it.
#[derive(Debug, Clone, PartialEq)]
pub struct HiddenMovementScreen {
    /// The sheet with `progress` already removed — `background` and nothing else.
    pub screen: Screen,
    /// The picture the bar draws (`static_image0` of the `progress` row).
    bar_image: Option<String>,
    /// `this[22]`: where that picture sits, in `background`-local pixels. Never moves.
    bar: Region,
    /// `this[23]`: the clipping wrapper, whose RIGHT edge [`Self::set_progress`] moves.
    clip: Region,
    /// `this[24]`: `x2 - x1` of the wrapper as authored — 453 for the shipped sheet.
    full_width: i32,
    /// `this[25]`: `(int)(n * 0.5f)` over the backdrop's picture count — 6 for the shipped sheet.
    half: usize,
    /// The `+20` byte `Widget::SetVisible` (slot 17, `sub_4BB5B0`) writes and slot 15 tests first.
    visible: bool,
}

impl HiddenMovementScreen {
    /// ≙ `HiddenMovementScreen::HiddenMovementScreen` (`sub_473E10`, `0x473E10`): assemble the
    /// curtain out of the parsed sheet.
    ///
    /// The original's `sub_4BB410` removal by name is reproduced literally — the row leaves the
    /// dialog's child list, so `Dialog::render` no longer draws it and only the explicit slot-15
    /// call at the end of `sub_474CC0` does.
    #[must_use]
    pub fn new(mut screen: Screen) -> HiddenMovementScreen {
        let (bar_image, bar) = match screen
            .widgets
            .iter()
            .position(|widget| widget.name == PROGRESS)
        {
            Some(at) => {
                let widget = screen.widgets.remove(at);
                screen.anchors.retain(|(name, _)| name != PROGRESS);
                let image = match &widget.body {
                    Body::Static(art) => art.images.first().cloned(),
                    _ => widget.image.clone(),
                };
                (image.filter(|path| !path.is_empty()), widget.region)
            }
            None => (None, Region::default()),
        };
        // `(int)(n * 0.5f)` over the pictures the backdrop actually LOADED, which for the shipped
        // sheet is 12 (`static_states`), not the 13 filled columns -- see the module doc.
        let half = match screen.widget(BACKGROUND).map(|widget| &widget.body) {
            Some(Body::Static(art)) => (art.images.len() as f32 * 0.5) as usize,
            _ => 0,
        };
        let full_width = bar.width();
        HiddenMovementScreen {
            screen,
            bar_image,
            clip: bar.clone(),
            bar,
            full_width,
            half,
            // `Widget`'s own constructor leaves the flag set; `HMForm::on_enter` asserts it anyway.
            visible: true,
        }
    }

    /// ≙ `Dialog::ApplyAnchors` (slot 40, `sub_45CC10`) on this screen: `background` is
    /// `link=center`, so this is what centres the 640x480 backdrop in a bigger window.
    ///
    /// Incremental like every other caller of it — calling it every frame costs nothing.
    pub fn layout(&mut self, width: i32, height: i32) {
        apply_anchors(&mut self.screen, width, height);
    }

    /// ≙ `HiddenMovementScreen::pick_backdrop` (`sub_474D10`, `0x474D10`): choose a backdrop out of
    /// the upper or the lower half of the picture set and show it.
    ///
    /// The index arithmetic is [`backdrop_index`], which the golden table
    /// `oracle/gold/hm_backdrop_index.tsv` diffs against the original's own bytes; here it is
    /// wrapped in the draw and the `Static::SetState` (`sub_4BC060`) the original hands it to.
    ///
    /// ⚠️ **The DRAW is this port's, not the original's.** `sub_474D10` calls the CRT `rand()`
    /// through the IAT at `0x681248`, and this port has [`Lehmer`] instead — whose relationship to
    /// `sub_50B750`'s integer form is explicitly unresolved (`crate::logic::rng`'s module doc). So
    /// the number differs and the arithmetic over it does not. [`Lehmer::next_below`] already
    /// answers inside `0..half`, which makes the original's `%` a no-op rather than a second
    /// reduction.
    ///
    /// Returns the index it selected, for a caller (or a test) that wants to see the draw.
    pub fn pick_backdrop(&mut self, upper_half: bool, rng: &mut Lehmer) -> Option<usize> {
        if self.half == 0 {
            return None;
        }
        let draw = rng.next_below(self.half as u32);
        let index = backdrop_index(self.half, draw, upper_half)?;
        let widget = self.screen.widget_mut(BACKGROUND)?;
        set_static_state(widget, index);
        Some(index)
    }

    /// ≙ `HiddenMovementScreen::set_progress` (`sub_475000`, `0x475000`): the bar is `f` of its
    /// full width.
    ///
    /// ```text
    /// x2 = (int)( (float)this[24] * f + (float)x1 )
    /// this[23]->setRegion(x1, y1, x2, y2)      ; sub_4BA8C0
    /// ```
    ///
    /// Two things the arithmetic settles and a paraphrase would not: the multiply happens BEFORE
    /// `x1` is added, and the truncation is a single `(int)(float)` at the end. (`x1` is an exact
    /// integer, so "`(int)(w*f) + x1`" is the same value — the two readings do not disagree.)
    /// Only the RIGHT edge moves; the picture inside does not.
    pub fn set_progress(&mut self, fraction: f32) {
        let (x1, y1, _, y2) = self.clip.bounds();
        let x2 = (self.full_width as f32 * fraction + x1 as f32) as i32;
        self.clip = Region::rect(x1, y1, x2, y2);
    }

    /// ≙ `Widget::SetVisible` slot 17 (`sub_4BB5B0`, `0x4BB5B0`) on the screen itself: the `+20`
    /// byte slot 15 tests before it draws anything.
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    /// ≙ slot 18 (`sub_62B300`: `return this[20]`).
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// `this[25]` — how many pictures each half of the backdrop set holds.
    #[must_use]
    pub fn half(&self) -> usize {
        self.half
    }

    /// `this[24]` — the wrapper's authored width, the denominator of every bar measurement.
    #[must_use]
    pub fn full_width(&self) -> i32 {
        self.full_width
    }

    /// The wrapper's CURRENT box in `background`-local pixels: `(left, top, right, bottom)` with
    /// the right edge wherever [`Self::set_progress`] last put it.
    #[must_use]
    pub fn bar_clip(&self) -> (i32, i32, i32, i32) {
        self.clip.bounds()
    }

    /// Which backdrop is showing (`Static::SetState`'s own `this[19]`).
    #[must_use]
    pub fn backdrop_state(&self) -> Option<usize> {
        match self.screen.widget(BACKGROUND).map(|widget| &widget.body) {
            Some(Body::Static(art)) => Some(art.state),
            _ => None,
        }
    }

    /// Where `background` currently sits, which is what both the bar and its wrapper hang off.
    #[must_use]
    fn background_origin(&self) -> (i32, i32) {
        let (origin_x, origin_y) = self.screen.origin();
        match self.screen.widget(BACKGROUND) {
            Some(widget) => {
                let (left, top, _, _) = widget.region.bounds();
                (left + origin_x, top + origin_y)
            }
            None => (origin_x, origin_y),
        }
    }

    /// Every picture this screen draws, for the loader — the thirteen backdrop columns and the bar.
    #[must_use]
    pub fn assets(&self) -> ScreenAssets {
        let mut assets = screen_assets(&self.screen);
        if let Some(image) = self.bar_image.as_deref() {
            assets.pictures.insert(image.to_owned());
        }
        assets
    }

    /// ≙ slot 15 (`sub_474CC0`, `0x474CC0`) minus the `Clear`, which is a DEVICE call and belongs
    /// with the renderer ([`crate::level::gpu::GpuLevel::set_curtain`] is where it landed).
    ///
    /// `bar_only` is `byte_70D3CA`, the `hm` console command's toggle: with it set the backdrop and
    /// the `Clear` are both skipped and only the bar is drawn over the live world. Note the bar is
    /// drawn on BOTH paths — the original falls through into `.only_bar`.
    pub fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect, bar_only: bool) {
        if !self.visible {
            return;
        }
        if !bar_only {
            builder.screen(&self.screen, clip);
        }
        let Some(image) = self.bar_image.as_deref() else {
            return;
        };
        let (offset_x, offset_y) = self.background_origin();
        let (cl, ct, cr, cb) = self.clip.bounds();
        let wrapper = intersect(
            clip,
            [cl + offset_x, ct + offset_y, cr + offset_x, cb + offset_y],
        );
        let (bar_x, bar_y, _, _) = self.bar.bounds();
        builder.picture(image, bar_x + offset_x, bar_y + offset_y, wrapper);
    }
}

// ---------------------------------------------------------------------------------------------
// the forms
// ---------------------------------------------------------------------------------------------

/// ≙ `HMForm` (vtable `0x692B50`), the whole 16-byte object.
///
/// `{ vptr, next_time: f32, period: f32 = 3.0, flag: u8 }` — and the last field is the shipped
/// defect described in the module doc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HmForm {
    /// `+4`. Zeroed by the constructor and again by `on_enter`, so the first tick fires at once.
    next_time: f32,
    /// `+8`. `3.0f`, written by all three inline constructors.
    period: f32,
    /// `+0xC`. **Never written by the original.** `true` here — see the module doc.
    flag: bool,
}

impl Default for HmForm {
    fn default() -> HmForm {
        HmForm {
            next_time: 0.0,
            period: HM_PERIOD,
            flag: true,
        }
    }
}

/// Which of `FormMgr`'s seven slots is the current form. Only the two this block reaches are
/// modelled; `ShopForm`, `PanicForm`, `JournalForm` and `InventoryForm` belong to other blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Form {
    /// Before the first turn — `mgr[0]` is null.
    #[default]
    None,
    /// `mgr[4]`, `logic_forms_game`.
    Game,
    /// `mgr[2]`, `logic_forms_hidden_movement`.
    HiddenMovement,
}

/// ≙ `FormMgr` (ctor `sub_54F5D0`, singleton `dword_70FDE0`), narrowed to the two forms block 9
/// needs, and owning the curtain it drives.
///
/// The original's manager holds the seven form pointers and nothing else; the screen lives in the
/// `Screens` singleton and is reached through `sub_482490`. Here the manager owns it, because this
/// port has no screen registry to look it up in — `crate::logic::screens::Screens` is a state word,
/// not a container.
#[derive(Debug, Clone, PartialEq)]
pub struct FormMgr {
    current: Form,
    hm: HmForm,
    screen: Option<HiddenMovementScreen>,
    /// `byte_70D3CA` — the `hm` console command (`sub_46A8C0`). See the module doc.
    bar_only: bool,
}

impl FormMgr {
    /// The manager as `sub_54FDD0` leaves it: no current form, and the curtain built and idle.
    #[must_use]
    pub fn new(screen: Option<HiddenMovementScreen>) -> FormMgr {
        FormMgr {
            current: Form::None,
            hm: HmForm::default(),
            screen,
            bar_only: false,
        }
    }

    #[must_use]
    pub fn current(&self) -> Form {
        self.current
    }

    #[must_use]
    pub fn screen(&self) -> Option<&HiddenMovementScreen> {
        self.screen.as_ref()
    }

    #[must_use]
    pub fn screen_mut(&mut self) -> Option<&mut HiddenMovementScreen> {
        self.screen.as_mut()
    }

    /// `byte_70D3CA`: draw only the bar and leave the world visible. The original's own caller is
    /// the console command `hm 0`; this port has no console, so the seam is a debug setter.
    pub fn set_bar_only(&mut self, bar_only: bool) {
        self.bar_only = bar_only;
    }

    #[must_use]
    pub fn bar_only(&self) -> bool {
        self.bar_only
    }

    /// ≙ `FormMgr::enter_hm` (`sub_550550`, `0x550550`): a computer side's turn has begun.
    ///
    /// `*mgr = mgr[2]`, a fresh `HMForm` (`operator new(0x10)`), then its `on_enter` and its
    /// `on_event(&side)` back to back. The original also broadcasts event `0xE` with payload `3`,
    /// which this port has no bus for.
    pub fn enter_hm(&mut self, side: i32, screens: &mut Screens, rng: &mut Lehmer) {
        self.current = Form::HiddenMovement;
        self.hm = HmForm::default();
        self.hm_on_enter(screens);
        self.hm_on_event(side, rng);
    }

    /// ≙ `HMForm::on_enter`, slot 1 (`sub_5502B0`, `0x5502B0`): sound down, curtain up, timer
    /// armed, `Screens::show(8)`.
    fn hm_on_enter(&mut self, screens: &mut Screens) {
        self.curtain_sound(true, screens);
        if let Some(screen) = self.screen.as_mut() {
            screen.set_visible(true);
        }
        self.hm.next_time = 0.0;
        // `open`, not `show`: `sub_550550` also clears the camera gate (`sub_522510(0)`) on the way
        // in, and only the return-to-the-game opener puts it back.
        screens.open(GameScreenState::HiddenMovement);
    }

    /// ≙ `HMForm::on_event`, slot 4 (`sub_54FAE0`, `0x54FAE0`): the side code picks WHICH half of
    /// the backdrop set is drawn from. Any other code does nothing at all.
    fn hm_on_event(&mut self, side: i32, rng: &mut Lehmer) {
        let upper = match side {
            SIDE_ENEMY => true,
            SIDE_CIVILIAN => false,
            _ => return,
        };
        if let Some(screen) = self.screen.as_mut() {
            screen.pick_backdrop(upper, rng);
        }
    }

    /// ≙ `FormMgr::enter_game` (`sub_550490`, `0x550490`): the turn is the player's again.
    ///
    /// ⚠️ This function takes an `int` in the decompilation and **never reads it** — it always
    /// switches to `mgr[4]`, `GameForm`. `sub_550490(mgr, 1)` and `sub_550490(0)` do the same
    /// thing; a caller that reads the argument as a form index builds a state machine that does
    /// not exist (recon report §6, refutation 5). Hence no parameter here.
    ///
    /// `GameForm::on_enter` is what takes the curtain down: `sub_4816D0` is called from it
    /// (`sub_54F7A0`/`sub_54F8F0`/`sub_54FBC0`/`sub_5502B0` are the four form entry points in that
    /// function's caller list) with state `0`, the "take everything down" branch.
    pub fn enter_game(&mut self, screens: &mut Screens) {
        self.current = Form::Game;
        self.curtain_sound(false, screens);
        // `sub_550490` also restores the camera gate — it is the ONLY opener that restores
        // anything, and a curtain that took the camera away must give it back even when the port's
        // own guard below decides the screen state is already right.
        screens.set_camera_input(true);
        if screens.current() == GameScreenState::HiddenMovement {
            screens.show(GameScreenState::None);
        }
    }

    /// ≙ `CameraDeviceImp` slot 3 (`sub_54F3C0`, `0x54F3C0`) — **the only writer of the byte
    /// `HMForm::flag` (`+0xC`), and the reason the curtain ever comes down mid-turn.**
    ///
    /// `PLAN.md` A5. Disassembled at `0x54F465`:
    ///
    /// ```text
    /// cmp byte ptr [ebp+8], 0   ; the argument: "a camera take is running"
    /// sete al                   ; al = (arg == 0)
    /// mov byte ptr [esi+0Ch], al
    /// test al, al
    /// jne  skip
    /// mov dword ptr [esi+4], 0  ; only when arg != 0: re-arm the timer to fire at once
    /// ```
    ///
    /// So a take STARTING writes `flag = false` **and** zeroes `next_time`, which makes the very
    /// next [`Self::pump`] lower the curtain immediately; a take ENDING writes `flag = true` and
    /// leaves the timer alone, so the curtain comes back within at most [`HM_PERIOD`] seconds. That
    /// trailing period is the original's, not a simplification: the world stays visible for up to
    /// three seconds after the watched activity finishes.
    ///
    /// ⚠️ The port used to have no writer at all, so `flag` kept its constructor value of `true`
    /// for the whole computer turn and `set_world_render(false)` held with it — every "this
    /// activity is shown" decision was invisible by construction. That was the defect the
    /// 2026-08-13 play-test hit, NOT the constructor value, which is right (`on_enter` zeroes the
    /// timer, so the first tick of a turn must re-assert the curtain rather than cancel it).
    ///
    /// The original reaches this through `AIUtilsDetail::EntityTake`/`DamageTake`; the corpus
    /// cannot show those call edges because the dispatch is through the vtable slot, and
    /// `sub_54F3C0` accordingly has zero direct callers.
    pub fn set_camera_take(&mut self, taking: bool) {
        self.hm.flag = !taking;
        if taking {
            self.hm.next_time = 0.0;
        }
    }

    /// ≙ `FormMgr::set_progress` (`sub_5511D0`, `0x5511D0`): only reaches the bar while the CURRENT
    /// form is the hidden-movement one (`if (*mgr == mgr[2])`).
    pub fn set_progress(&mut self, fraction: f32) {
        if self.current != Form::HiddenMovement {
            return;
        }
        if let Some(screen) = self.screen.as_mut() {
            screen.set_progress(fraction);
        }
    }

    /// ≙ `FormMgr::pump` (`sub_54F6E0`, `0x54F6E0`) as far as this block reaches it: tick the
    /// current form once per frame. The pending-form half of that function (tick as a readiness
    /// predicate, then `on_enter`) has no form in this port that waits, so it is not modelled.
    pub fn pump(&mut self, now: f32, screens: &mut Screens) {
        if self.current != Form::HiddenMovement {
            return;
        }
        self.hm_tick(now, screens);
    }

    /// ≙ `HMForm::tick`, slot 2 (`sub_54F740`, `0x54F740`), disassembled:
    ///
    /// ```text
    /// movss xmm0,[ecx+4]; movss xmm1,[0x70D960]; comiss xmm0,xmm1; ja ret
    /// movss xmm0,[ecx+8]; movzx eax, byte [ecx+0xC]; addss xmm0,xmm1
    /// push eax; movss [ecx+4],xmm0; call 0x54F490
    /// ```
    ///
    /// The comparison is `next_time > now → return`, so a zeroed timer fires on the first frame.
    /// The byte it pushes is the uninitialised one — see the module doc.
    fn hm_tick(&mut self, now: f32, screens: &mut Screens) {
        if self.hm.next_time > now {
            return;
        }
        self.hm.next_time = now + self.hm.period;
        let flag = self.hm.flag;
        self.set_curtain(flag, screens);
    }

    /// ≙ `sub_54F490` (`0x54F490`): the whole curtain in one call — the world flag, the three sound
    /// channels, and the screen's own visibility.
    fn set_curtain(&mut self, visible: bool, screens: &mut Screens) {
        self.curtain_sound(visible, screens);
        if let Some(screen) = self.screen.as_mut() {
            screen.set_visible(visible);
        }
    }

    /// The `sub_522560(v == 0)` / `sub_522520(v == 0)` pair the three call sites share.
    ///
    /// `sub_522520(x)` forwards `vt[13](id, x == 0)` for the three ids of
    /// [`crate::logic::screens::CURTAIN_SOUND_GROUPS`], so a curtain going UP silences all three;
    /// `sub_522560(x)` writes `byte_70BC94 = x`, i.e. the INVERSE of the curtain.
    ///
    /// ⭐ Both globals now live in [`Screens::gates`] rather than in a second copy here, because
    /// the original writes ONE global from two places: this tick, and the session opener
    /// `sub_5502B0`. Two copies would drift the first time the curtain blinked.
    ///
    /// `byte_70BC94` was recorded as "what reads it is UNRESOLVED"; it is resolved — the whole-image
    /// scan for the literal finds four references, and the only consumer is the 3-D block of
    /// `sub_4034F0`, the frame the profiler scope `"game.render"` opens.
    fn curtain_sound(&mut self, curtained: bool, screens: &mut Screens) {
        screens.set_world_render(!curtained);
        screens.set_sound_groups(!curtained);
    }

    /// Is the curtain on the frame right now? Both halves of slot 15's own gate: the screens
    /// manager has state `8` up (`sub_4816D0`), and the screen's `+20` byte is set.
    #[must_use]
    pub fn curtain_up(&self, screens: Screens) -> bool {
        screens.current() == GameScreenState::HiddenMovement
            && self
                .screen
                .as_ref()
                .is_some_and(HiddenMovementScreen::is_visible)
    }

    /// Does the frame under the curtain have to be blacked out? `false` in `hm 0` mode, where the
    /// original skips the `Clear` and leaves the world showing.
    #[must_use]
    pub fn clears_the_frame(&self, screens: Screens) -> bool {
        self.curtain_up(screens) && !self.bar_only
    }

    /// ≙ slot 15 (`sub_474CC0`) once its `Clear` has been hoisted into the renderer.
    pub fn draw(&self, screens: Screens, builder: &mut UiBuilder<'_>, clip: Rect) {
        if !self.curtain_up(screens) {
            return;
        }
        if let Some(screen) = self.screen.as_ref() {
            screen.draw(builder, clip, self.bar_only);
        }
    }

    /// Anchor the curtain to the current video mode — see [`HiddenMovementScreen::layout`].
    pub fn layout(&mut self, width: i32, height: i32) {
        if let Some(screen) = self.screen.as_mut() {
            screen.layout(width, height);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::ui::{UiResources, PLAIN};
    use crate::logic::interface::Screen;

    /// The shipped sheet in miniature: the same two rows, the same regions, the same `link`, and a
    /// backdrop of six pictures so `half` is 3 and the two halves are told apart by name.
    const SHEET: &str = "name\ttype\tregion\tlink\tstatic_states\tstatic_image0\tstatic_image1\t\
static_image2\tstatic_image3\tstatic_image4\tstatic_image5\r\n\
\t\t0,0,640,480\t\t\t\t\t\t\t\t\r\n\
background\tstatic\t0,0,640,480\tcenter\t6\tc0.tga\tc1.tga\tc2.tga\te0.tga\te1.tga\te2.tga\r\n\
progress\tstatic\t172,437,625,452\t\t1\tbar.tga\t\t\t\t\t\r\n";

    fn curtain() -> HiddenMovementScreen {
        HiddenMovementScreen::new(
            Screen::parse("HiddenMovementScreen.txt", SHEET.as_bytes()).expect("parse"),
        )
    }

    #[test]
    fn the_constructor_pulls_the_bar_out_of_the_dialog_and_remembers_its_width() {
        let screen = curtain();
        // `sub_4BB410`: the row is gone from the child list, so `Dialog::render` cannot draw it.
        assert_eq!(screen.screen.widgets.len(), 1);
        assert_eq!(screen.screen.widgets[0].name, BACKGROUND);
        assert!(screen.screen.widget(PROGRESS).is_none());
        // `this[24]` = 625 - 172.
        assert_eq!(screen.full_width(), 453);
        // `this[25]` = (int)(6 * 0.5f).
        assert_eq!(screen.half(), 3);
        // `this[23]` starts as the bar's own box: a full bar until somebody cuts it.
        assert_eq!(screen.bar_clip(), (172, 437, 625, 452));
        assert!(screen.is_visible());
    }

    #[test]
    fn the_shipped_half_is_the_picture_count_divided_by_two_and_truncated() {
        // 13 filled columns but `static_states = 12`, so twelve pictures load and half is six --
        // and the same six either way, which is why the anomaly does not move the split.
        for (states, expected) in [(12usize, 6usize), (13, 6), (1, 0), (7, 3)] {
            let columns: String = (0..states).map(|index| format!("\tp{index}.tga")).collect();
            let header: String = (0..states)
                .map(|index| format!("\tstatic_image{index}"))
                .collect();
            let sheet = format!(
                "name\ttype\tregion\tstatic_states{header}\r\n\t\t0,0,640,480\t\r\n\
background\tstatic\t0,0,640,480\t{states}{columns}\r\n"
            );
            let screen =
                HiddenMovementScreen::new(Screen::parse("H.txt", sheet.as_bytes()).expect("parse"));
            assert_eq!(screen.half(), expected, "{states} pictures");
        }
    }

    #[test]
    fn the_bar_is_exactly_the_fraction_of_its_full_width() {
        let mut screen = curtain();
        // Measured, not eyeballed: x2 - x1 must be trunc(453 * f) for every f.
        for fraction in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            screen.set_progress(fraction);
            let (left, top, right, bottom) = screen.bar_clip();
            assert_eq!(left, 172);
            assert_eq!((top, bottom), (437, 452));
            assert_eq!(right - left, (453.0f32 * fraction) as i32, "f = {fraction}");
        }
        // A zero fraction is an EMPTY box, not a one-pixel sliver.
        screen.set_progress(0.0);
        assert_eq!(screen.bar_clip(), (172, 437, 172, 452));
        // ...and a full one is exactly the authored box back again.
        screen.set_progress(1.0);
        assert_eq!(screen.bar_clip(), (172, 437, 625, 452));
        // Setting it twice is not cumulative -- the formula is absolute, from `x1` and the FULL
        // width, so a bar that went up never has to be reset before it can go down.
        screen.set_progress(0.5);
        screen.set_progress(0.5);
        assert_eq!(screen.bar_clip().2, 172 + 226);
    }

    #[test]
    fn the_two_halves_of_the_backdrop_set_are_disjoint_and_the_upper_one_is_offset_by_half() {
        let mut screen = curtain();
        let mut rng = Lehmer::new(1);
        let mut lower = Vec::new();
        let mut upper = Vec::new();
        for _ in 0..64 {
            lower.push(screen.pick_backdrop(false, &mut rng).expect("a pick"));
            upper.push(screen.pick_backdrop(true, &mut rng).expect("a pick"));
        }
        assert!(lower.iter().all(|index| *index < 3), "{lower:?}");
        assert!(
            upper.iter().all(|index| (3..6).contains(index)),
            "{upper:?}"
        );
        // ...and the state really moved on the widget, not just in the return value.
        let last = screen.pick_backdrop(true, &mut rng).expect("a pick");
        assert_eq!(screen.backdrop_state(), Some(last));
    }

    #[test]
    fn a_backdrop_with_no_pictures_picks_nothing_rather_than_dividing_by_zero() {
        let sheet = "name\ttype\tregion\r\n\t\t0,0,640,480\r\nbackground\twidget\t0,0,640,480\r\n";
        let mut screen =
            HiddenMovementScreen::new(Screen::parse("H.txt", sheet.as_bytes()).expect("parse"));
        assert_eq!(screen.half(), 0);
        assert_eq!(screen.pick_backdrop(true, &mut Lehmer::new(1)), None);
    }

    #[test]
    fn the_bar_travels_with_the_centred_backdrop() {
        let mut screen = curtain();
        screen.layout(1280, 720);
        // `link=center`: (1280 - 640) / 2, (720 - 480) / 2.
        assert_eq!(
            screen
                .screen
                .widget(BACKGROUND)
                .expect("bg")
                .region
                .bounds(),
            (320, 120, 960, 600)
        );
        let resources = UiResources::new();
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        // Nothing is loaded, so nothing is drawn -- but both pictures were ASKED for, at the
        // places the nesting puts them.
        assert_eq!(builder.missing(), ["bar.tga", "c0.tga"]);
    }

    #[test]
    fn the_curtain_draws_the_backdrop_then_the_bar_clipped_to_the_fraction() {
        let mut screen = curtain();
        screen.layout(1280, 720);
        screen.set_progress(0.5);
        let mut resources = UiResources::new();
        resources.insert_picture("c0.tga", picture(640, 480));
        resources.insert_picture("bar.tga", picture(453, 15));
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        let frame = builder.finish();
        assert_eq!(frame.counts(), (2, 0));
        // The backdrop, centred.
        assert_eq!(frame.quads[0].dst, [320, 120, 960, 600]);
        assert_eq!(frame.quads[0].color, PLAIN);
        // The bar: at 320+172, 120+437, CUT to trunc(453 * 0.5) = 226 pixels of width...
        assert_eq!(frame.quads[1].dst, [492, 557, 492 + 226, 572]);
        // ...and the source moves with the clip, so the picture is not squeezed into the stub.
        assert_eq!(frame.quads[1].src, [0, 0, 226, 15]);

        // An empty bar draws no quad at all -- the wrapper is an empty rectangle.
        screen.set_progress(0.0);
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        assert_eq!(builder.finish().counts(), (1, 0));
    }

    #[test]
    fn an_invisible_curtain_draws_nothing_and_bar_only_skips_the_backdrop() {
        let mut screen = curtain();
        screen.layout(1280, 720);
        screen.set_progress(1.0);
        let mut resources = UiResources::new();
        resources.insert_picture("c0.tga", picture(640, 480));
        resources.insert_picture("bar.tga", picture(453, 15));

        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], true);
        assert_eq!(
            builder.finish().counts(),
            (1, 0),
            "`hm 0` leaves the world visible and draws the bar alone"
        );

        screen.set_visible(false);
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 1280, 720], false);
        assert!(
            builder.finish().is_empty(),
            "slot 15 returns before anything is drawn when the +20 byte is clear"
        );
    }

    fn picture(width: u32, height: u32) -> crate::level::assets::DecodedTexture {
        crate::level::assets::DecodedTexture::new(
            width,
            height,
            vec![0x80; (width * height * 4) as usize],
        )
        .expect("texture")
    }

    // -- the form machine ------------------------------------------------------------------

    fn manager() -> (FormMgr, Screens, Lehmer) {
        (
            FormMgr::new(Some(curtain())),
            Screens::new(),
            Lehmer::new(7),
        )
    }

    /// `PLAN.md` A5: the whole point of the curtain machinery — a watched activity takes the world
    /// back, and the world stays visible for the rest of the period once the activity ends.
    ///
    /// Before A5 the port had no writer for `HMForm+0xC` at all, so the curtain stayed up for the
    /// entire computer turn and every "this activity is shown" decision was invisible. This test is
    /// the fixture for that: it fails the moment the writer is removed again.
    #[test]
    fn a_camera_take_drops_the_curtain_and_its_end_gives_the_curtain_back() {
        let (mut forms, mut screens, mut rng) = manager();
        forms.enter_hm(SIDE_ENEMY, &mut screens, &mut rng);
        assert!(
            forms.curtain_up(screens),
            "the turn opens behind the curtain"
        );
        assert!(!screens.gates().world_render, "and the world is not drawn");

        // ≙ `sub_54F3C0(1, entity)`: `flag = false` AND `next_time = 0`, so the very next pump
        // lowers the curtain rather than waiting out a period.
        forms.set_camera_take(true);
        forms.pump(0.1, &mut screens);
        assert!(
            !forms.curtain_up(screens),
            "a take must take the curtain down on the first pump, not after HM_PERIOD"
        );
        assert!(
            screens.gates().world_render,
            "the world has to be drawn for the take to be worth anything"
        );

        // ≙ `sub_54F3C0(0, entity)`: `flag = true`, and the timer is deliberately NOT re-armed.
        forms.set_camera_take(false);
        forms.pump(0.2, &mut screens);
        assert!(
            !forms.curtain_up(screens),
            "the timer was not re-armed, so the world stays visible inside the period"
        );

        forms.pump(0.1 + HM_PERIOD, &mut screens);
        assert!(
            forms.curtain_up(screens),
            "once the period is out the curtain comes back by itself"
        );
        assert!(!screens.gates().world_render);
    }

    #[test]
    fn entering_the_hidden_movement_form_raises_the_curtain_and_shows_state_eight() {
        let (mut forms, mut screens, mut rng) = manager();
        assert_eq!(forms.current(), Form::None);
        assert!(!forms.curtain_up(screens));

        forms.enter_hm(SIDE_ENEMY, &mut screens, &mut rng);
        assert_eq!(forms.current(), Form::HiddenMovement);
        assert_eq!(screens.current(), GameScreenState::HiddenMovement);
        assert_eq!(screens.current_name(), Some("HiddenMovementScreen"));
        assert!(forms.curtain_up(screens));
        assert!(forms.clears_the_frame(screens));
        // The curtain's own gate state: `byte_70BC94` goes to 0 and the three sound ids go quiet,
        // and `sub_550550` takes the camera away on top of that.
        assert!(!screens.gates().world_render);
        assert!(!screens.gates().sound_groups);
        assert!(!screens.gates().camera_input);
        // The enemy side draws from the UPPER half.
        let state = forms
            .screen()
            .and_then(HiddenMovementScreen::backdrop_state);
        assert!(matches!(state, Some(3..=5)), "{state:?}");
    }

    #[test]
    fn the_side_code_chooses_the_half_and_an_unknown_one_changes_nothing() {
        let (mut forms, mut screens, mut rng) = manager();
        forms.enter_hm(SIDE_CIVILIAN, &mut screens, &mut rng);
        let state = forms
            .screen()
            .and_then(HiddenMovementScreen::backdrop_state);
        assert!(matches!(state, Some(0..=2)), "{state:?}");

        // Side 4 is the player's own and reaches neither branch -- the backdrop stays put.
        let before = forms
            .screen()
            .and_then(HiddenMovementScreen::backdrop_state);
        forms.enter_hm(4, &mut screens, &mut rng);
        assert_eq!(
            forms
                .screen()
                .and_then(HiddenMovementScreen::backdrop_state),
            before
        );
    }

    #[test]
    fn returning_the_turn_to_the_player_takes_the_curtain_down() {
        let (mut forms, mut screens, mut rng) = manager();
        forms.enter_hm(SIDE_ENEMY, &mut screens, &mut rng);
        forms.enter_game(&mut screens);
        assert_eq!(forms.current(), Form::Game);
        assert_eq!(screens.current(), GameScreenState::None);
        assert!(!forms.curtain_up(screens));
        // `sub_550490` is the only opener that restores anything, and it restores all three.
        assert_eq!(screens.gates(), crate::logic::screens::Gates::default());
    }

    #[test]
    fn the_bar_only_moves_while_the_hidden_movement_form_is_current() {
        let (mut forms, mut screens, mut rng) = manager();
        // `sub_5511D0`'s own guard: no form, no bar.
        forms.set_progress(1.0);
        assert_eq!(forms.screen().expect("screen").bar_clip().2, 625);

        forms.enter_hm(SIDE_ENEMY, &mut screens, &mut rng);
        forms.set_progress(0.25);
        assert_eq!(
            forms.screen().expect("screen").bar_clip().2 - 172,
            (453.0f32 * 0.25) as i32
        );

        forms.enter_game(&mut screens);
        forms.set_progress(1.0);
        assert_eq!(
            forms.screen().expect("screen").bar_clip().2 - 172,
            (453.0f32 * 0.25) as i32,
            "the game form does not own the bar"
        );
    }

    #[test]
    fn the_form_re_asserts_the_curtain_every_three_seconds_and_not_oftener() {
        let (mut forms, mut screens, mut rng) = manager();
        forms.enter_hm(SIDE_ENEMY, &mut screens, &mut rng);
        // `next_time` was zeroed by `on_enter`, so the first pump fires.
        forms.pump(0.0, &mut screens);
        assert!(forms.curtain_up(screens));
        // A hostile poke at the screen between ticks is NOT undone before the period is out...
        forms.screen_mut().expect("screen").set_visible(false);
        forms.pump(2.9, &mut screens);
        assert!(!forms.curtain_up(screens));
        // ...and IS undone by the tick at three seconds, which is the whole point of the timer.
        forms.pump(3.0, &mut screens);
        assert!(forms.curtain_up(screens));

        // The game form is not pumped at all.
        forms.enter_game(&mut screens);
        forms.screen_mut().expect("screen").set_visible(false);
        forms.pump(100.0, &mut screens);
        assert!(!forms.screen().expect("screen").is_visible());
    }

    #[test]
    fn bar_only_keeps_the_curtain_up_but_stops_the_frame_being_cleared() {
        let (mut forms, mut screens, mut rng) = manager();
        forms.enter_hm(SIDE_ENEMY, &mut screens, &mut rng);
        forms.set_bar_only(true);
        assert!(forms.curtain_up(screens));
        assert!(
            !forms.clears_the_frame(screens),
            "`hm 0` skips the Clear as well as the backdrop"
        );
    }

    #[test]
    fn a_manager_with_no_sheet_at_all_never_claims_a_curtain() {
        let mut forms = FormMgr::new(None);
        let mut screens = Screens::new();
        let mut rng = Lehmer::new(1);
        forms.enter_hm(SIDE_ENEMY, &mut screens, &mut rng);
        assert_eq!(screens.current(), GameScreenState::HiddenMovement);
        assert!(
            !forms.curtain_up(screens),
            "nothing to draw, nothing to clear"
        );
        assert!(!forms.clears_the_frame(screens));
    }
}
