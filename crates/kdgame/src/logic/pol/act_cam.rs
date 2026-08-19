//! Task D2: the two verbs that move the CAMERA — `camfocus(X)` and `camfollow(X)`.
//!
//! Recon: `docs/audit/recon-script-04-acts.md` §Q9. Seam contract:
//! `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`.
//!
//! | verb | class | `start` | `update` | shape |
//! |---|---|---|---|---|
//! | `camfocus(X)` | `PoL::CameraFocusAct` | `0x633E20` | `0x633F20` | lasts **exactly 0.5 s** |
//! | `camfollow(X)` | `PoL::CamFollowAct` | `0x631E70` | `0x631EA0` | **never finishes, never counts** |
//!
//! Both end in the same primitive, `Cameraman::MoveTo` (`sub_494300`), which this port reaches
//! through [`super::world::ScriptWorld::camera_move_to`]. They differ in three things: how the
//! target is found, what smoothing constant is passed, and how often.
//!
//! # `camfocus` is a FLIGHT of a fixed length, not a jump, and not a distance
//!
//! `[ДИЗ]` `0x633F20`, the whole body of `update`:
//!
//! ```asm
//! 0x633f27  call 0x5c6a00                              ; now
//! 0x633f34  subss xmm0, dword ptr [esi + 0x24]         ; now - startTime
//! 0x633f39  comiss xmm0, dword ptr [0x682ab4]          ; the .rdata constant
//! 0x633f40  jb 0x633f46                                ; not yet -- keep going
//! 0x633f42  mov byte ptr [esi + 0x22], 1               ; done
//! ```
//!
//! The four bytes at VA `0x682AB4` are `00 00 00 3F` = `0.5f`, read out of the image. So the act
//! is over half a second after it started, whatever the camera is doing and however far it had to
//! travel — which is why the shipped campaign writes `(camfocus(X) | wait(1))` and gets a group
//! that lasts one second, not `max(flight, 1)`.
//!
//! ⚠️ The flight the camera actually makes is `0.5 + `
//! [`crate::level::camera::Camera::FLIGHT_START_KEY_SECONDS`]` = 0.6 s`, because the argument of
//! `MoveTo` is the destination keyframe's TIME on a track that starts at `-0.1`. The act does not
//! wait for it: it counts its own half second off the level clock. That one-tenth of overlap is the
//! original's, not a port artefact.
//!
//! # ⭐ The miss branch, and why it could not be written before this task
//!
//! `[ДИЗ]` `0x633E20`'s two tails. Target found:
//!
//! ```asm
//! 0x633ec6  call 0x5c6a00                   ; now
//! 0x633ecb  fstp dword ptr [esi + 0x24]     ; startTime = now
//! 0x633ed8  mov dword ptr [esp], 0x3f000000 ; 0.5f
//! 0x633ee5  call 0x494300                   ; Cameraman::MoveTo
//! 0x633eeb  mov byte ptr [esi + 0x21], 1    ; started
//! ```
//!
//! Target NOT found:
//!
//! ```asm
//! 0x633ef5  call 0x5c6a00                            ; now
//! 0x633f02  subss xmm0, dword ptr [0x682ab4]         ; now - 0.5
//! 0x633f0b  mov byte ptr [esi + 0x21], 1             ; started
//! 0x633f0f  movss dword ptr [esi + 0x24], xmm0       ; startTime = now - 0.5
//! ```
//!
//! — the clock is back-dated by the act's whole duration, so `update`'s `>= 0.5` is true the first
//! time it is asked and the act ends in one frame, without ever touching the camera. Task A4 could
//! not reproduce that: with no world to look in, EVERY `camfocus` would have taken the miss branch
//! and every scene in the campaign would have been silently shortened. It therefore assumed the
//! target always resolves and wrote the divergence down. This module removes it.
//!
//! # The three ways `camfocus` finds its target, in the original's own order
//!
//! 1. **A body** — `sub_5C6A50(name)` on the entity registry, then `sub_546990` for its position.
//! 2. **A death place** — `sub_5C6A10(name)`, which is `sub_5CF450` over the map at
//!    `PoL::TaskDatabase + 0x3C`. ⭐ That map is filled by ONE writer, the death emitter: see
//!    [`super::death_place`], which closes the «источник данных не найден» of
//!    `docs/audit/recon-script-04-acts.md` §5 item 7. `camfocus(motty)` after `motty` is dead flies
//!    to the spot he fell on, and that is what step 2 is for — step 1 no longer has him.
//! 3. **A level object** — `sub_4315D0(objects, name)`, position at `+372/+376/+380`. `[ДАН]` the
//!    shipped campaign needs this one: `camfocus(door_entrance02)` 12 times,
//!    `camfocus(door_entr_01)` 6, `camfocus(super_door_a)` 3.
//!
//! ⚠️ `camfollow` has only step 1 (`[ПСК]` `0x631E70` calls `sub_5C6A50` and nothing else), and it
//! takes that step ONCE, in `start` — `0x631EA0` then re-reads the STORED pointer
//! (`if (*(this + 24) != nullptr)`), not the name. A `camfollow` whose body was not on the level
//! when the act began never aims at anything, however late that body arrives.
//!
//! # ⛔ `camspline` and `camset` are not here
//!
//! `docs/audit/recon-script-04-acts.md` §Q9/§5 item 8: `camspline` occurs **0 times** in the live
//! files and was never taken apart; `camset` is a registered keyword with no `PoL::*Act` class
//! behind it at all and 0 live occurrences. Both stay the stubs task A4 left. Writing them would be
//! prohibition 2 (`docs/REGLAMENT.md` §2).

use super::act::ActCtx;
use super::ast::Arg;

/// The `sys_id` / point name / object name a camera verb carries.
///
/// Both classes open by looking their string up, and an empty one resolves to nothing at all — the
/// registry find, the map find and the object find each fail on it, so the empty case needs no
/// branch of its own.
fn subject(args: &[Arg]) -> Option<&str> {
    args.first()
        .and_then(Arg::as_ident)
        .filter(|name| !name.is_empty())
}

/// ⭐ `PoL::CameraFocusAct::start` `0x633E20` — resolve the target three ways, and on a hit ask the
/// camera to fly there over [`super::act::CAMFOCUS_SECONDS`].
///
/// Answers **whether the target was found**, which is the one bit
/// [`super::act::LeafAct::start`] needs: on `false` it back-dates the act's clock by the same
/// half-second, so the act finishes on its first `update` exactly as `0x633F0F` makes it.
///
/// Called from `start`, i.e. in a frame of its own — the first `update` is the frame after.
pub fn focus_start(args: &[Arg], ctx: &mut ActCtx<'_>) -> bool {
    let Some(name) = subject(args) else {
        eprintln!("kdr pol: camfocus() -- no target named; the act ends at once");
        return false;
    };
    // The original's order, and it is load-bearing rather than cosmetic: a name that answers in two
    // of the three namespaces resolves to the EARLIER one, so a body outranks the place it once
    // died on, and both outrank a level object of the same name. `[ДАН]` the namespaces really do
    // overlap -- `police_car` and `mini_truck` are `Scripts/Spawn/*.txt` rows and are also spelled
    // as `camfocus` arguments beside plain door names like `door_entrance02`.
    let (source, point) = if let Some(point) = ctx.world().entity_position(name) {
        ("body", Some(point))
    } else if let Some(point) = super::death_place::of(name) {
        ("death place", Some(point))
    } else if let Some(point) = ctx.world().object_position(name) {
        ("object", Some(point))
    } else {
        ("nothing", None)
    };
    let Some(point) = point else {
        eprintln!(
            "kdr pol: camfocus({name}) -- no body, no death place, no object; the act ends at once"
        );
        return false;
    };
    ctx.world()
        .camera_move_to(point, super::act::CAMFOCUS_SECONDS);
    eprintln!(
        "kdr pol: camfocus({name}) -> {source} at {point:?}, flying for {}s",
        super::act::CAMFOCUS_SECONDS
    );
    true
}

/// `PoL::CamFollowAct::start` `0x631E70` — find the body ONCE and remember it.
///
/// ```text
/// entity = sub_5C6A50(name);      ; this+24
/// if (entity) sub_514900(entity, this+8, 1);   ; subscribe as an observer
/// this+28 = 1;                    ; started -- unconditionally
/// ```
///
/// This port has no entity pointer to keep, so what is remembered is the NAME, and the observer
/// subscription has no counterpart at all: the only thing the original uses it for is to drop the
/// pointer when the body dies (`0x631E30` on the second vtable clears `+16`), and a name that no
/// longer resolves already answers `None` here.
///
/// ⚠️ The consequence of "once" is reproduced, though: the answer to "was there a body at all" is
/// taken now, in `start`, and [`follow_update`] does nothing for ever if it was `false`.
pub fn follow_start(args: &[Arg], ctx: &mut ActCtx<'_>) -> bool {
    let Some(name) = subject(args) else {
        eprintln!("kdr pol: camfollow() -- no target named; nothing will be followed");
        return false;
    };
    let found = ctx.world().entity_position(name).is_some();
    eprintln!("kdr pol: camfollow({name}) -> found={found}");
    found
}

/// `PoL::CamFollowAct::update` `0x631EA0` — aim at the body again, EVERY frame.
///
/// ```asm
/// 0x631ebe  mov dword ptr [esp], 0x3e4ccccd   ; = 0.2f
/// 0x631edc  call 0x494300                     ; Cameraman::MoveTo
/// ```
///
/// `attached` is what [`follow_start`] answered; the original's own guard is the stored pointer
/// (`if (*(this + 24) != nullptr)`), and this is the same test spelled with the name.
///
/// ⭐ **The smoothing constant equals the interval between calls** (0.2 both ways), which is what
/// makes the follow continuous rather than a series of jerks: each new flight is keyed at the pose
/// the camera has right now ([`crate::level::camera::Camera::fly_to`]), so it replaces the previous
/// one mid-air instead of restarting it. The same coincidence already drives
/// [`crate::logic::camera_take::EntityTake`], whose period is that very number.
///
/// ⚠️ Here the interval is the LOGIC FRAME, not 0.2 s: `0x631EA0` is a plain `update` slot with no
/// timer in it. So a `camfollow` re-issues the aim far more often than an `EntityTake` does. That
/// is the original's shape, and it is harmless for the same reason — a flight keyed at the current
/// pose can be replaced any number of times without the camera moving any faster.
pub fn follow_update(args: &[Arg], attached: bool, ctx: &mut ActCtx<'_>) {
    if !attached {
        return;
    }
    let Some(name) = subject(args) else {
        return;
    };
    let Some(point) = ctx.world().entity_position(name) else {
        return;
    };
    ctx.world().camera_move_to(point, CAMFOLLOW_SMOOTHING);
}

/// How hard `camfollow` pulls, in seconds of smoothing — the same number
/// [`super::act::CAMFOLLOW_SMOOTHING`] holds, named here so this module reads as one piece.
/// `[ДИЗ]` the immediate `0x3E4CCCCD` at `0x631EBE`, which is `0.2f`.
pub const CAMFOLLOW_SMOOTHING: f32 = super::act::CAMFOLLOW_SMOOTHING;
