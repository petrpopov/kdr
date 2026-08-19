//! ⭐ D3 — `sscene(...)` as a MODE: the two black curtains, the forced `game.anispeed`, the HUD
//! hidden by name, and the nesting counter that makes nested scenes one mode rather than several.
//!
//! Recon: `docs/audit/recon-script-04-acts.md` §Q7 for the shape;
//! everything below that carries a `[ДИЗ]` was read out of `kdgame.exe` for this task, because §Q7
//! is `[ПСК]` and three of its statements turned out to be wrong — see «Три поправки» below.
//!
//! # The original, function by function
//!
//! | VA | what | here |
//! |---|---|---|
//! | `0x634B80` | `SceneLock::SceneLock` — `dword_711688++`, and only `0 -> 1` enters | [`ScriptSceneMode::acquire`] |
//! | `0x634BB0` | `SceneLock::~SceneLock` — `--dword_711688`, and only `1 -> 0` leaves | [`ScriptSceneMode::release`] |
//! | `0x634BD0` | enter the mode | [`ScriptSceneMode::enter`] |
//! | `0x6350B0` | leave it | [`ScriptSceneMode::leave`] |
//! | `0x4748A0` | `ScriptSceneScreen::ScriptSceneScreen` — full screen, two `Curtain` children | [`ScriptSceneScreen::new`] |
//! | `0x474E50` | `Curtain::place(which)` — the 15% bar, top or bottom | [`ScriptSceneScreen::layout`] |
//! | `0x474BF0` | the curtain's own fill: `Blt(DDBLT_COLORFILL, dwFillColor = 0)` | [`CURTAIN_COLOR`] |
//! | `0x6341B0` | the gate: may a scene start yet | [`ScriptSceneMode::gate_open`] |
//!
//! # ⭐ Три поправки к §Q7, каждая по дизассемблеру
//!
//! §Q7 was written off Hex-Rays and reads three of the four widget descriptors as generic
//! «менеджеры». They are not generic: each `off_*` is a pointer to a NAME, and the names were read
//! straight out of the image (`.rdata`, `0x685774` / `0x685050` / `0x687394` / `0x687384`):
//!
//! 1. **`sub_481B90()` is the `GameScreen` widget** (`off_6F20F4 -> "GameScreen"`), not a «корневой
//!    менеджер виджетов». So the loop hides the HUD's own rows AND the child screens
//!    `sub_4816D0` switches between — one list, because in the original they are one child list.
//! 2. **The one child the scene does NOT hide is `DialogScreen`** (`off_6F1F84 -> "DialogScreen"`),
//!    which is exactly where `PoL::SayAct` puts its line (§Q8) — so a scene can still speak.
//! 3. ⛔ **`sub_482490()` is the `HiddenMovementScreen`** (`off_6F27E4`), NOT «второй менеджер»,
//!    and hiding it does NOT block player input. §Q7's `[ВЫВ]` «ввод игрока заблокирован» is
//!    withdrawn: nothing in either function touches input. What the pair really does is remember
//!    whether the hidden-movement curtain was up and put it back on the way out — which is why
//!    the exit computes its two sound/world flags from that saved bit (`0x6351C5`:
//!    `cmp byte [ebx+9], 0; sete al; push eax; call sub_522560`).
//!
//! And a fourth, smaller: §Q7 says the enter «глушит звуковые группы 3, 5, 2». It does the
//! opposite. `[ДИЗ]` `0x635080`/`0x635087` are `push 1; call sub_522560` and `push 1; call
//! sub_522520`, and `sub_522520(1)` is the ORDINARY-PLAY argument
//! ([`crate::logic::screens::Screens::set_sound_groups`]). A cutscene shows the world and is
//! audible; only the hidden-movement curtain silences those three groups.
//!
//! # The gate is the LOADING screen, and nothing else
//!
//! `sub_6341B0` looks up `off_6F27E0` in the widget manager and lets the scene start when it is
//! absent or invisible. `off_6F27E0` points at `"LoadingScreen"` (`0x687384`, read from the image).
//! So the sentence «сцена ждёт, пока свободен экран» means one specific thing: a scene declared on
//! `on start` does not begin while the level is still loading.
//!
//! # What is NOT here, and why
//!
//! * **No way to skip a cutscene.** `ScriptSceneScreen` overrides 2 of `Dialog`'s 43 slots
//!   (destructor and slot 13) and has no key handler; `ScriptSceneAct` has no «interrupt» entry.
//!   §Q7's conclusion stands and this port does not add one.
//! * **`sub_47B860(0)`/`(1)`** — the ctor/dtor of `ScriptSceneScreen` flip the same flag
//!   `Screens::show` flips for `HiddenMovement`/`Panic` against `None`. What it gates is not
//!   established, so nothing here writes it.
//! * **`sub_547740(2)` / `sub_5464C0(2)`** — the pair sets and clears bit 2 of `dword_7049F8` and
//!   marks every level object `|= 0x40`. The port has no such redraw bookkeeping.

use super::interface::{Region, Screen, BASE_HEIGHT, BASE_WIDTH};
use super::screens::{set_visible, GameScreenState, Screens};
use crate::level::ui::{Rect, UiBuilder};

/// `[ДИЗ]` `0x68775C` = `9A 99 19 3E` = `0.15f`, the multiplier `sub_474E50` applies to the
/// PARENT's height (`mulss xmm0, dword ptr [0x68775c]` at `0x474F0B`, right after a
/// `cvtdq2ps` of `y2 - y1`).
pub const CURTAIN_FRACTION: f32 = 0.15;

/// `[ДИЗ]` the two names the constructor gives its children — string literals at `0x687750` and
/// `0x687754`, passed to `Widget::Widget(name)` (`sub_4BA200`) at `0x474916` / `0x47495B`.
pub const CURTAIN_TOP: &str = "top";
/// See [`CURTAIN_TOP`].
pub const CURTAIN_BOTTOM: &str = "bottom";

/// `[ДИЗ]` `sub_474BF0` (`0x474BF0`) fills the curtain's whole surface with
/// `IDirectDrawSurface7::Blt(nullptr, nullptr, nullptr, 0x400 /* DDBLT_COLORFILL */, &fx)` where
/// `fx.dwSize = 0x64` and `fx.dwFillColor` (offset 80, written at `0x474C5A`) is
/// **zero**. Opaque black, no picture involved — which is why no `.tga` and no
/// `Scripts/interface/ScriptSceneScreen.txt` exist for this screen.
pub const CURTAIN_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// `[ДИЗ]` `0x634CFC` / `0x634D06`: `mov dword ptr [0x70c378], 0x40000000` and the same into
/// `0x6F1EAC` — `0x40000000` is `2.0f`. Both cells are `game.anispeed`
/// (`crate::level::scene::GameScene::anispeed`), so a cutscene plays at 2.0 whatever the slider
/// says, and `0x6350B0` puts the player's own value back.
pub const SCENE_ANISPEED: f32 = 2.0;

/// `[ДИЗ]` `off_6F1F84 -> 0x685050 -> "DialogScreen"`: the one child of `GameScreen` the enter loop
/// steps over (`call sub_481960; cmp esi, eax; je` at `0x634DF0..0x634DF7`). `PoL::SayAct` writes its line into it.
pub const KEPT_SCREEN: &str = "DialogScreen";

/// `[ДИЗ]` `off_6F27E4 -> 0x687394 -> "HiddenMovementScreen"`: the child whose visibility the enter
/// saves at `this+9` and the exit turns into the world/sound flags.
pub const CURTAIN_SCREEN: &str = "HiddenMovementScreen";

/// `[ДИЗ]` `off_6F27E0 -> 0x687384 -> "LoadingScreen"`: the gate `sub_6341B0` asks about.
pub const GATE_SCREEN: &str = "LoadingScreen";

// ---------------------------------------------------------------------------------------------
// the screen
// ---------------------------------------------------------------------------------------------

/// ≙ `ScriptSceneScreen` (vtable `0x6875E4`) as `sub_4748A0` (`0x4748A0`) leaves it: a dialog the
/// size of the device, with two `Curtain` children and nothing else.
///
/// `[ДИЗ]` The screen is known to the widget manager by the name `off_6F27EC -> 0x6873BC ->
/// `"ScriptSceneScreen"`: `sub_465E40` looks that name up before it builds one and adds the result
/// at **layer 5** (`push 5` at `0x465E9C`), and `sub_464790` removes the same name on the way out.
/// Neither is a constant here, because this port holds the screen in a field rather than in a
/// child list — [`ScriptSceneMode::screen`].
///
/// The constructor, disassembled at `0x4748A0..0x4749C2`:
///
/// ```text
/// sub_4BA8C0(0, 0, sub_493130(), sub_493140())   ; the screen's own box = the whole device
/// this[0x54] = new Curtain("top");     sub_45CDC0(this, top, 1)     ; child at layer 1
/// this[0x58] = new Curtain("bottom");  sub_45CDC0(this, bottom, 2)  ; child at layer 2
/// ecx = this[0x54]; sub_474E50(0)      ; place the top bar
/// ecx = this[0x58]; sub_474E50(1)      ; place the bottom bar
/// sub_47B860(0); this->SetVisible(1)
/// ```
///
/// ⚠️ **There is no slide-in animation**, contrary to §Q7's «анимация выезда». `sub_474E50` has no
/// timer, no interpolation and no per-frame caller: it colour-fills the bar's surface
/// (`sub_474BF0`) and sets its rectangle once. The bars appear at full height in the frame the
/// scene starts.
///
/// ⚠️ **One port seam.** The original reads the device size once, in the constructor, because its
/// video mode cannot change while a level runs. This port's window can be resized, so the same
/// formula is re-run by [`Self::layout`] — the way every other screen of this port is re-anchored
/// each frame ([`crate::logic::screens::apply_anchors`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptSceneScreen {
    /// The screen's own box, `(0, 0, device_width, device_height)`.
    sheet: Region,
    /// `this+0x54`, the `"top"` curtain.
    top: Region,
    /// `this+0x58`, the `"bottom"` curtain.
    bottom: Region,
    /// The `+20` byte `Widget::SetVisible` (slot 17) writes; the constructor ends by setting it.
    visible: bool,
}

impl ScriptSceneScreen {
    /// ≙ `sub_4748A0` for a device of `width` x `height` pixels.
    #[must_use]
    pub fn new(width: i32, height: i32) -> ScriptSceneScreen {
        let mut screen = ScriptSceneScreen {
            sheet: Region::rect(0, 0, width, height),
            top: Region::default(),
            bottom: Region::default(),
            visible: true,
        };
        screen.layout(width, height);
        screen
    }

    /// ≙ the two `sub_474E50` calls (`0x474E50`), whose arithmetic is disassembled at
    /// `0x474EE7..0x474FD8`:
    ///
    /// ```text
    /// edi   = parent.x2 - parent.x1                       ; 0x474EE7
    /// ecx   = parent.y2 - parent.y1                       ; 0x474EFE
    /// bar   = (int)((float)ecx * [0x68775c] /* 0.15f */)  ; 0x474F0B, cvttss2si
    /// which == 0:  setRect(0, 0,        edi, bar)         ; 0x474FC7
    /// which == 1:  setRect(0, ecx - bar, edi, ecx)        ; 0x474FBD
    /// ```
    ///
    /// The truncation is `cvttss2si`, i.e. toward zero — Rust's `as i32` on an `f32`.
    pub fn layout(&mut self, width: i32, height: i32) {
        self.sheet = Region::rect(0, 0, width, height);
        let bar = (height as f32 * CURTAIN_FRACTION) as i32;
        self.top = Region::rect(0, 0, width, bar);
        self.bottom = Region::rect(0, height - bar, width, height);
    }

    /// The named curtain's box, `(left, top, right, bottom)` — [`CURTAIN_TOP`] or
    /// [`CURTAIN_BOTTOM`], because the original addresses them by name and so does the test.
    #[must_use]
    pub fn curtain(&self, name: &str) -> Option<(i32, i32, i32, i32)> {
        match name {
            CURTAIN_TOP => Some(self.top.bounds()),
            CURTAIN_BOTTOM => Some(self.bottom.bounds()),
            _ => None,
        }
    }

    /// The screen's own box.
    #[must_use]
    pub fn sheet(&self) -> (i32, i32, i32, i32) {
        self.sheet.bounds()
    }

    /// ≙ slot 17 (`sub_4BB5B0`).
    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    /// ≙ slot 18 (`sub_62B300`).
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// ≙ `Dialog::render` (slot 15, `sub_4BB4A0`) over the two children: each `Curtain` is a plain
    /// `Widget` whose surface `sub_474BF0` colour-filled with zero, so what reaches the frame is
    /// two opaque black rectangles and nothing else.
    pub fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        if !self.visible {
            return;
        }
        for region in [&self.top, &self.bottom] {
            let (left, top, right, bottom) = region.bounds();
            builder.fill(CURTAIN_COLOR, [left, top, right, bottom], clip);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// the mode
// ---------------------------------------------------------------------------------------------

/// What [`ScriptSceneMode`] needs a hand on while it enters or leaves: the `GameScreen` sheet whose
/// rows it hides, and the child-screen state machine.
///
/// A bundle rather than four arguments because the two entry points take exactly the same set, and
/// because `GameScene` can hand out three disjoint field borrows in one expression.
pub struct SceneStage<'a> {
    /// ≙ `sub_481B90()` — the `GameScreen` widget, i.e. this port's HUD sheet. `None` on a level
    /// loaded without an interface, which is what most tests do.
    pub hud: Option<&'a mut Screen>,
    /// ≙ the child screens `sub_4816D0` (`Screens::show`) switches between; the port keeps ONE
    /// current where the original keeps a child list, so «hide every child but `DialogScreen`»
    /// becomes «put the current one down unless it is `DialogScreen`».
    pub screens: &'a mut Screens,
    /// The device, for [`ScriptSceneScreen::layout`].
    pub width: i32,
    pub height: i32,
}

/// One widget's two saved bits, in the order `sub_634BD0` pushes them: the name into the string
/// vector at `this+3`, `isEnabled()` into the bit vector at `this+6`, `isVisible()` into the one at
/// `this+11`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SavedWidget {
    name: String,
    enabled: bool,
    visible: bool,
}

/// Everything `sub_634BD0` saves so `sub_6350B0` can put it back — the payload of the RAII lock.
#[derive(Debug, Clone, PartialEq)]
struct SavedStage {
    /// `this+0` / `this+1`: the two `game.anispeed` cells.
    anispeed: f32,
    /// `this+8`: `GameScreen.isVisible()`.
    game_screen_visible: bool,
    /// `this+10`: `GameScreen.isEnabled()`.
    game_screen_enabled: bool,
    /// `this+9`: `HiddenMovementScreen.isVisible()`. The exit turns THIS into the world-render and
    /// sound-group flags, which is the whole reason it is saved.
    curtain_screen_visible: bool,
    /// The port's stand-in for «which child screen was up» — see [`SceneStage::screens`].
    screen_state: GameScreenState,
    /// `this+3..this+4`: the names, in child order, of everything the enter hid.
    widgets: Vec<SavedWidget>,
}

/// ≙ the counter `dword_711688` plus the state its `0 -> 1` transition takes away and its
/// `1 -> 0` transition gives back.
///
/// ⭐ **The counter is why nested `sscene` does not break the mode.** `sub_634B80` increments and
/// enters only on `0 -> 1`; `sub_634BB0` decrements and leaves only on `1 -> 0`. A scene inside a
/// scene therefore raises the curtains once and drops them once — and, just as important, the
/// inner scene does not restore the HUD out from under the outer one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScriptSceneMode {
    /// `dword_711688`.
    depth: u32,
    saved: Option<SavedStage>,
    screen: Option<ScriptSceneScreen>,
    /// The device size the curtains were last laid out for. Seeded with the authored base
    /// `Dialog::Dialog` writes (`0x45C9AD`: `0x280` x `0x1E0`), so a mode entered before the first
    /// frame still has curtains of the right proportion.
    size: (i32, i32),
}

impl ScriptSceneMode {
    /// A mode nobody has entered.
    #[must_use]
    pub fn new() -> ScriptSceneMode {
        ScriptSceneMode {
            depth: 0,
            saved: None,
            screen: None,
            size: (BASE_WIDTH, BASE_HEIGHT),
        }
    }

    /// `dword_711688` — how many `sscene` locks are alive.
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.depth
    }

    /// Is a cutscene on?
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.depth > 0
    }

    /// The curtains, while there are any.
    #[must_use]
    pub fn screen(&self) -> Option<&ScriptSceneScreen> {
        self.screen.as_ref()
    }

    /// ≙ `sub_6341B0` (`0x6341B0`): may a scene start right now?
    ///
    /// The original asks the widget manager for a child named `"LoadingScreen"` and answers yes
    /// when there is none or it is invisible. `screens` is where this port keeps that answer for
    /// every OTHER screen; the loading screen is not among them, because in this port a loading
    /// screen is a whole `skin_ui` scene of its own (`crate::shell::loading_screen`) and a level
    /// scene does not tick until it is gone. So the gate is open, structurally — and the argument
    /// is kept rather than dropped so that a future loading overlay only has to answer here.
    #[must_use]
    pub fn gate_open(screens: Screens) -> bool {
        screens.current_name() != Some(GATE_SCREEN)
    }

    /// ≙ `SceneLock::SceneLock` (`sub_634B80`, `0x634B80`): `dword_711688++`, and the enter runs
    /// only on the `0 -> 1` transition.
    ///
    /// Answers the `game.anispeed` the caller must now install — `Some(`[`SCENE_ANISPEED`]`)` on
    /// that transition and `None` on every other. The value travels out rather than being written
    /// here because a live `anispeed` change has to re-scale the bodies' measured root-motion
    /// speeds, and only `GameScene` can do that.
    pub fn acquire(&mut self, stage: SceneStage<'_>, anispeed: f32) -> Option<f32> {
        let first = self.depth == 0;
        self.depth += 1;
        if !first {
            return None;
        }
        self.enter(stage, anispeed);
        Some(SCENE_ANISPEED)
    }

    /// ≙ `SceneLock::~SceneLock` (`sub_634BB0`, `0x634BB0`): `--dword_711688`, and the exit runs
    /// only on the `1 -> 0` transition. Answers the `game.anispeed` to put back.
    pub fn release(&mut self, stage: SceneStage<'_>) -> Option<f32> {
        if self.depth == 0 {
            return None;
        }
        self.depth -= 1;
        if self.depth != 0 {
            return None;
        }
        self.leave(stage)
    }

    /// ≙ `sub_634BD0` (`0x634BD0`), in its own order.
    fn enter(&mut self, stage: SceneStage<'_>, anispeed: f32) {
        let SceneStage {
            hud,
            screens,
            width,
            height,
        } = stage;
        let screen_state = screens.current();
        let mut saved = SavedStage {
            // `*this = dword_70C378; *(this + 1) = dword_6F1EAC` -- one value in this port,
            // because `GameScene::anispeed` is the single cell both engine globals hold.
            anispeed,
            // `*((_BYTE *)v1 + 8) = GameScreen.isVisible()`, `+10 = GameScreen.isEnabled()`. The
            // port's HUD sheet has no visibility byte of its own -- it is drawn whenever no child
            // screen is up -- so both are recorded as `true`, which is what the game is in.
            game_screen_visible: true,
            game_screen_enabled: true,
            // `*((_BYTE *)v1 + 9) = HiddenMovementScreen.isVisible()`. Asked BY NAME, the way
            // `sub_482490` asks it -- the original has no enum, it has a descriptor.
            curtain_screen_visible: screen_state.screen_name() == Some(CURTAIN_SCREEN),
            screen_state,
            widgets: Vec::new(),
        };
        // The child walk, `0x634DF0..0x634F56`: every child of `GameScreen` except `DialogScreen`
        // has its name and its two bits pushed and is then switched off --
        // `vt[100](child, 0)` = SetEnabled, `vt[68](child, 0)` = SetVisible.
        if let Some(sheet) = hud {
            for widget in &mut sheet.widgets {
                if widget.name == KEPT_SCREEN {
                    continue;
                }
                saved.widgets.push(SavedWidget {
                    name: widget.name.clone(),
                    enabled: widget.enabled,
                    visible: widget.visible,
                });
                widget.enabled = false;
                set_visible(widget, false);
            }
        }
        // `sub_482490()->SetVisible(0)` -- the hidden-movement curtain goes away for the scene; in
        // this port that is the same act as putting the current child screen down. `DialogScreen`
        // is spared here for the same reason it is spared in the loop above.
        if screen_state.screen_name() != Some(KEPT_SCREEN) {
            screens.show(GameScreenState::None);
        }
        // `sub_465E40(GameScreen)`: build `ScriptSceneScreen` and add it at layer 5.
        self.size = (width, height);
        self.screen = Some(ScriptSceneScreen::new(width, height));
        // `[ДИЗ]` `0x635080`/`0x635087`: `push 1; call sub_522560` and `push 1; call sub_522520`.
        // The world keeps drawing and the three sound groups stay audible -- see the module doc.
        screens.set_world_render(true);
        screens.set_sound_groups(true);
        self.saved = Some(saved);
    }

    /// ≙ `sub_6350B0` (`0x6350B0`), in its own order. Answers the `game.anispeed` to restore.
    fn leave(&mut self, stage: SceneStage<'_>) -> Option<f32> {
        let SceneStage {
            hud,
            screens,
            width,
            height,
        } = stage;
        self.size = (width, height);
        let saved = self.saved.take()?;
        // `sub_464790(GameScreen)` -- the screen is removed by NAME (`off_6F27EC`).
        self.screen = None;
        // `sub_522560(saved_hm_visible == 0)`, `sub_522520(...)` at `0x6351C5`/`0x6351D5`: the two
        // flags come from the SAVED bit, so a scene that started while the hidden-movement curtain
        // was up leaves the world dark again instead of tearing the curtain down.
        let lit = !saved.curtain_screen_visible;
        screens.set_world_render(lit);
        screens.set_sound_groups(lit);
        // ...and the screen itself goes back up, which in this port is the state machine's field.
        screens.show(saved.screen_state);
        // The restore loop, `0x635233..0x635376`: for each SAVED NAME, look the widget up again
        // (`GameScreen->vt[16](name)`) and put both bits back. A name that is no longer there is
        // skipped -- `if ( v20 != 0 )` -- and a widget that was already hidden before the scene
        // gets its `false` back, which is the whole point of saving the bit rather than assuming.
        if let Some(sheet) = hud {
            for entry in &saved.widgets {
                let Some(widget) = sheet.widget_mut(&entry.name) else {
                    continue;
                };
                widget.enabled = entry.enabled;
                set_visible(widget, entry.visible);
            }
        }
        // `0x63537C..0x63538D`: `movss [0x70c378], xmm0` / `movss [0x6f1eac], xmm0` -- the very
        // last thing the exit does.
        Some(saved.anispeed)
    }

    /// Re-run [`ScriptSceneScreen::layout`] for the current device size — the port seam described
    /// on that method. Cheap and idempotent, so the frame may call it unconditionally.
    pub fn layout(&mut self, width: i32, height: i32) {
        self.size = (width, height);
        if let Some(screen) = self.screen.as_mut() {
            screen.layout(width, height);
        }
    }

    /// The two black bars, if a scene is on.
    pub fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        if let Some(screen) = self.screen.as_ref() {
            screen.draw(builder, clip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::ui::{UiBuilder, UiResources};
    use crate::logic::interface::Screen;

    /// A HUD sheet in miniature: three ordinary rows plus the one child the scene must spare.
    const SHEET: &str = "name\ttype\tregion\r\n\
\t\t0,0,640,480\r\n\
metal\twidget\t0,400,360,480\r\n\
run\twidget\t10,410,40,440\r\n\
DialogScreen\twidget\t0,0,640,200\r\n";

    fn hud() -> Screen {
        Screen::parse("GameScreen.txt", SHEET.as_bytes()).expect("parse")
    }

    fn stage<'a>(hud: &'a mut Screen, screens: &'a mut Screens) -> SceneStage<'a> {
        SceneStage {
            hud: Some(hud),
            screens,
            width: 800,
            height: 600,
        }
    }

    #[test]
    fn the_curtains_are_fifteen_percent_of_the_screen_top_and_bottom() {
        let screen = ScriptSceneScreen::new(800, 600);
        // `(int)(600 * 0.15f)` = 90.
        assert_eq!(screen.curtain(CURTAIN_TOP), Some((0, 0, 800, 90)));
        assert_eq!(screen.curtain(CURTAIN_BOTTOM), Some((0, 510, 800, 600)));
        assert_eq!(screen.sheet(), (0, 0, 800, 600));
        assert!(screen.is_visible());
        assert_eq!(screen.curtain("middle"), None);

        // The truncation is `cvttss2si`, toward zero: 480 * 0.15 = 72 exactly, 481 * 0.15 = 72.15.
        for (height, bar) in [(480, 72), (481, 72), (487, 73), (1080, 162), (7, 1), (5, 0)] {
            let screen = ScriptSceneScreen::new(1024, height);
            assert_eq!(
                screen.curtain(CURTAIN_TOP),
                Some((0, 0, 1024, bar)),
                "height {height}"
            );
            assert_eq!(
                screen.curtain(CURTAIN_BOTTOM),
                Some((0, height - bar, 1024, height)),
                "height {height}"
            );
        }
    }

    #[test]
    fn the_curtains_draw_two_opaque_black_bars_and_nothing_else() {
        let screen = ScriptSceneScreen::new(800, 600);
        let resources = UiResources::new();
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 800, 600]);
        let frame = builder.finish();
        assert_eq!(frame.counts(), (2, 0));
        assert_eq!(frame.quads[0].dst, [0, 0, 800, 90]);
        assert_eq!(frame.quads[1].dst, [0, 510, 800, 600]);
        for quad in &frame.quads {
            assert_eq!(quad.color, CURTAIN_COLOR);
        }
        // One texture, shared: the fill has no picture behind it.
        assert_eq!(frame.textures.len(), 1);

        // ...and an invisible screen draws nothing, the way slot 15 returns on the `+20` byte.
        let mut screen = screen;
        screen.set_visible(false);
        let mut builder = UiBuilder::new(&resources);
        screen.draw(&mut builder, [0, 0, 800, 600]);
        assert!(builder.finish().is_empty());
    }

    #[test]
    fn entering_the_mode_hides_every_hud_row_but_the_dialog_screen() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        let mut mode = ScriptSceneMode::new();
        assert!(!mode.is_active());
        // Taken BEFORE, not assumed: a `widget` row is born disabled (`0x48C27B`), so a test that
        // expected `true` back would be measuring its own guess rather than the restore.
        let before: Vec<(bool, bool)> = ["metal", "run", KEPT_SCREEN]
            .into_iter()
            .map(|name| {
                let widget = sheet.widget(name).expect(name);
                (widget.visible, widget.enabled)
            })
            .collect();

        let anispeed = mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        assert_eq!(
            anispeed,
            Some(2.0),
            "the scene forces `game.anispeed` to 2.0"
        );
        assert_eq!(mode.depth(), 1);
        assert!(mode.is_active());
        for name in ["metal", "run"] {
            let widget = sheet.widget(name).expect(name);
            assert!(!widget.visible, "{name} must be hidden");
            assert!(!widget.enabled, "{name} must be switched off");
        }
        let kept = sheet.widget(KEPT_SCREEN).expect("the dialog row");
        assert!(
            kept.visible,
            "`DialogScreen` is the one child the scene spares"
        );
        // The curtains are up, at the size the stage handed in.
        let screen = mode.screen().expect("the curtains");
        assert_eq!(screen.curtain(CURTAIN_TOP), Some((0, 0, 800, 90)));

        let back = mode.release(stage(&mut sheet, &mut screens));
        assert_eq!(back, Some(1.5), "the player's own anispeed comes back");
        assert_eq!(mode.depth(), 0);
        assert!(mode.screen().is_none(), "the screen is removed by name");
        let after: Vec<(bool, bool)> = ["metal", "run", KEPT_SCREEN]
            .into_iter()
            .map(|name| {
                let widget = sheet.widget(name).expect(name);
                (widget.visible, widget.enabled)
            })
            .collect();
        assert_eq!(after, before, "every row is back exactly as it was found");
    }

    /// ⭐ The restore is BY NAME and BY VALUE: a row the game had already hidden for its own
    /// reasons stays hidden afterwards. A restore that simply switched everything on would light
    /// up half the HUD the first time a scene ran during a computer turn.
    #[test]
    fn a_row_that_was_already_hidden_is_still_hidden_afterwards() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        sheet.widget_mut("run").expect("run").visible = false;
        sheet.widget_mut("run").expect("run").enabled = false;
        let mut mode = ScriptSceneMode::new();

        mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        mode.release(stage(&mut sheet, &mut screens));

        let run = sheet.widget("run").expect("run");
        assert!(
            !run.visible,
            "it was hidden before the scene and stays hidden"
        );
        assert!(!run.enabled);
        let metal = sheet.widget("metal").expect("metal");
        assert!(
            metal.visible,
            "...and its neighbour, which was up, is up again"
        );
    }

    /// ⭐ `dword_711688`: nested scenes are ONE mode. The inner lock must not restore the HUD.
    #[test]
    fn nested_scenes_enter_once_and_leave_once() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        let mut mode = ScriptSceneMode::new();

        assert_eq!(
            mode.acquire(stage(&mut sheet, &mut screens), 1.5),
            Some(2.0)
        );
        assert_eq!(
            mode.acquire(stage(&mut sheet, &mut screens), 2.0),
            None,
            "the inner lock enters nothing"
        );
        assert_eq!(mode.depth(), 2);
        assert!(!sheet.widget("run").expect("run").visible);

        assert_eq!(
            mode.release(stage(&mut sheet, &mut screens)),
            None,
            "the inner lock leaves nothing"
        );
        assert_eq!(mode.depth(), 1);
        assert!(
            !sheet.widget("run").expect("run").visible,
            "the HUD is still down while the outer scene runs"
        );
        assert!(mode.screen().is_some(), "and the curtains are still up");

        assert_eq!(mode.release(stage(&mut sheet, &mut screens)), Some(1.5));
        assert_eq!(mode.depth(), 0);
        assert!(sheet.widget("run").expect("run").visible);
        assert!(mode.screen().is_none());

        // A release with no lock left is a no-op rather than an underflow.
        assert_eq!(mode.release(stage(&mut sheet, &mut screens)), None);
        assert_eq!(mode.depth(), 0);
    }

    /// The two flags the exit computes from the SAVED hidden-movement bit (`0x6351C5`).
    #[test]
    fn the_world_and_the_sound_come_back_the_way_they_were_found() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        let mut mode = ScriptSceneMode::new();

        // Plain gameplay: the curtain screen is down, so the scene leaves everything lit.
        mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        assert!(screens.gates().world_render);
        assert!(screens.gates().sound_groups);
        mode.release(stage(&mut sheet, &mut screens));
        assert!(screens.gates().world_render);
        assert!(screens.gates().sound_groups);
        assert_eq!(screens.current(), GameScreenState::None);

        // A scene that starts under the hidden-movement curtain: the scene itself shows the world
        // and is audible, and the exit hands the darkness back.
        screens.open(GameScreenState::HiddenMovement);
        assert!(!screens.gates().world_render);
        mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        assert!(
            screens.gates().world_render,
            "a cutscene is never blacked out"
        );
        assert!(screens.gates().sound_groups);
        assert_eq!(screens.current(), GameScreenState::None);
        mode.release(stage(&mut sheet, &mut screens));
        assert!(!screens.gates().world_render);
        assert!(!screens.gates().sound_groups);
        assert_eq!(screens.current(), GameScreenState::HiddenMovement);
    }

    /// `DialogScreen` is spared by the screen state machine as well as by the widget loop — a
    /// scene that speaks must leave the thing it speaks into up.
    #[test]
    fn a_dialog_that_is_already_up_survives_the_scene() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        let mut mode = ScriptSceneMode::new();
        screens.open(GameScreenState::Dialog);

        mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        assert_eq!(screens.current(), GameScreenState::Dialog);
        mode.release(stage(&mut sheet, &mut screens));
        assert_eq!(screens.current(), GameScreenState::Dialog);
    }

    #[test]
    fn the_gate_is_the_loading_screen_and_nothing_else() {
        let mut screens = Screens::new();
        assert!(ScriptSceneMode::gate_open(screens));
        // Every screen this port models is a different one, so none of them shuts the gate.
        for state in GameScreenState::ALL {
            screens.show(state);
            assert!(
                ScriptSceneMode::gate_open(screens),
                "{state:?} is not `LoadingScreen`"
            );
        }
    }

    #[test]
    fn a_resize_moves_the_curtains_with_the_window() {
        let (mut sheet, mut screens) = (hud(), Screens::new());
        let mut mode = ScriptSceneMode::new();
        mode.acquire(stage(&mut sheet, &mut screens), 1.5);
        mode.layout(1920, 1080);
        assert_eq!(
            mode.screen().expect("curtains").curtain(CURTAIN_BOTTOM),
            Some((0, 918, 1920, 1080))
        );
        // ...and a mode nobody entered has nothing to lay out.
        let mut idle = ScriptSceneMode::new();
        idle.layout(1920, 1080);
        assert!(idle.screen().is_none());
    }

    #[test]
    fn a_level_with_no_interface_still_enters_and_leaves_the_mode() {
        let mut screens = Screens::new();
        let mut mode = ScriptSceneMode::new();
        let stage = SceneStage {
            hud: None,
            screens: &mut screens,
            width: 640,
            height: 480,
        };
        assert_eq!(mode.acquire(stage, 1.5), Some(2.0));
        assert!(mode.screen().is_some());
        let stage = SceneStage {
            hud: None,
            screens: &mut screens,
            width: 640,
            height: 480,
        };
        assert_eq!(mode.release(stage), Some(1.5));
        assert!(mode.screen().is_none());
    }
}
