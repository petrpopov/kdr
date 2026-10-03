//! `OptionsWrapper` — the 25-record staging buffer behind the options screen, and the two
//! conversions that sit between a widget and the settings registry.
//!
//! Recon: `docs/audit/recon-options-screen-apply.md` (the wrapper's layout, the 25 `OptionsUpdater`
//! slots, `ok`, `cancel`, the five immediate settings) and
//! `docs/audit/recon-options-tabs-widgets.md` (which widget of which tab is which record, and both
//! directions of every slider formula, with addresses).
//!
//! # The shape of the thing
//!
//! `OptionsWrapper` is an array of **25 records of 12 bytes** starting at `+4`: `newValue` (float,
//! `+4+12*i`), `oldValue` (float backup, `+8+12*i`), `dirtyNew` (byte, `+12+12*i`), `dirtyOld`
//! (byte, `+13+12*i`), plus a pointer to the `OptionsUpdater` singleton at `+0x130`.
//!
//! ⚠️ **A record's value is always a float, and always in SLIDER units (`0..1`)** — a checkbox
//! stores `0.0`/`1.0`, never the `0`/`1` that ends up in the config. Proven by disassembler: every
//! one of the 15 checkbox setters is the same five instructions (`sub_4807C0`, rec 0:
//! `movzx eax, byte [ebp+8]; cvtdq2ps xmm0, xmm0; mov byte [ecx+0xC],1; movss [ecx+4],xmm0`).
//! That uniformity is what makes revert correct: one float per record backs up any setting.
//!
//! Two vtables must not be confused. `OptionsWrapper`'s own vtable holds the **setters** the widget
//! handlers call (`0x480xxx`); the `OptionsUpdater` singleton's vtable `0x68264C` holds the 25
//! **appliers** (`0x409xxx`/`0x40Axxx`), slot `+4+4*rec`, which convert slider units to config units
//! and write the registry. [`to_config`] is that applier half; [`from_config`] is the tab
//! constructors' resynchronization half (`sub_47FFE0` Video, `sub_47FCD0` Audio, `sub_47FED0`
//! System, `sub_47FDB0` Camera).
//!
//! # ⛔ Who writes the registry: ONLY the appliers, i.e. only `ok` and `cancel`
//!
//! A widget setter never touches the settings registry. Not even one of the five ⚡ "immediate"
//! ones — those are immediate about the **engine**, not about the registry, and the distinction is
//! the difference between two observably different games.
//!
//! Proven, not assumed: the full callee list of each of the five is a registry **reader** plus an
//! engine call, and contains neither `sub_48FC80` (int writer) nor `sub_48FFC0` (float writer).
//!
//! | setter | rec | callees |
//! |---|---|---|
//! | `sub_480740` gamma | 7 | `sub_48F3F0` (read float), `sub_4ACDA0` (gamma ramp) |
//! | `sub_480520` ambient | 9 | `sub_48F550` (read int), `sub_40CD30` |
//! | `sub_480660` effects | 10 | `sub_48F550`, `sub_40CD60` |
//! | `sub_480C50` music | 11 | `sub_48F550`, `sub_40CF50` |
//! | `sub_480BD0` sensitivity | 14 | `sub_48F3F0`, `sub_4AD680` |
//!
//! `sub_480740` in full: `sub_4ACDA0(a2 * 3.0); *(float *)(this + 88) = a2;
//! v3 = sub_48F3F0("system.video.gamma"); *(_WORD *)(this + 96) = 257;
//! *(float *)(this + 92) = v3 * 0.33333334;` — apply to the engine, stage the new value, read the
//! registry, raise both flags, keep the reading as the backup. No write.
//!
//! Consequences worth stating, because both are user-visible in the original:
//!
//! - **"nudge gamma, then leave by `back`/`exit`"** (neither `ok` nor `cancel`) keeps the OLD gamma
//!   in the registry, so the file `Shell::~Shell` writes on the way out carries the old value even
//!   though the screen looked different. A port whose setter wrote the registry would save the new
//!   one.
//! - The `oldValue` backup **cannot go stale**, which is why `mov word ptr [esi+off], 0x101` is
//!   unconditional in all five: a second drag re-reads a registry nothing has changed, so "back up
//!   once" and "back up every time" are the same function. [`OptionsWrapper::set`] therefore has no
//!   first-drag guard, and needs none.
//!
//! # ⚠️ Every constant here is `f32`, and that is load-bearing
//!
//! Compute in `f32`, never `f64`. Widening does not "fix" the volume bug below and does not even
//! remove it — it **moves** it: all 22 of the `f32` casualties survive the round trip in `f64`, but
//! `29` and `58` (both intact in `f32`) start losing one instead. So a `f64` port would disagree
//! with the original on 24 of the 101 volumes, in both directions. Verified in
//! [`tests::the_volume_round_trip_loses_one_on_exactly_twenty_two_values`].
//!
//! # ⛔ The shipped volume bug is reproduced ON PURPOSE. Do not "fix" it.
//!
//! A volume slider is `n * 0.01f` going out to the widget and `trunc(p * 100.0f)` coming back in.
//! In `f32` that round trip is not the identity: for `n` in
//! `5, 10, 15, 20, 23, 27, 30, 40, 43, 46, 49, 53, 54, 59, 60, 67, 73, 80, 86, 92, 98, 99` it
//! yields `n - 1` (recon tabs-widgets §5.2, screen-apply §5.2). Consequences, both real in the
//! original: the game **physically cannot store** a volume of 5, 10, 15 …; and "nudge a volume,
//! then press Cancel" leaves it one lower than it started, because `Revert` feeds the backup
//! (`cfg * 0.01f`) back through the same truncating applier. Rounding instead of truncating, or
//! widening to `f64`, would make the port diverge from the original on both counts.
//! See [`tests::the_volume_round_trip_loses_one_on_exactly_twenty_two_values`] and
//! [`tests::cancelling_a_volume_nudge_leaves_it_one_lower`].
//!
//! Note where the Cancel case loses its unit: **in `Revert`, not in the setter**. The setter only
//! reads `n * 0.01f` into the backup (an exact operation as far as it goes); the truncation happens
//! when `Revert` hands that backup to the applier, which does `trunc(backup * 100.0f)`.
//!
//! # ⛔ Slider steps come from CODE, not from `Scripts/interface/*.txt`
//!
//! Each tab's constructor ends by calling its own resynchronization function, and that function's
//! first act per slider is `sub_4BD950` (`Slider::setStep`) with a **hard-coded** constant, which
//! overwrites whatever the `.txt` table's `slide_step` column asked for (gamma: 0.025 in code vs
//! 0.3 in the table; shadows: 1/6 vs 0.1; and `System`/`Audio`/`Camera` have no such column at
//! all). The steps in [`SETTINGS`] are the code's.
//!
//! # ⛔ What this module deliberately does NOT do
//!
//! **No engine effect, anywhere.** Each `OptionsUpdater` slot does two things — writes the registry
//! and pokes the engine — and only the first half lives here. Likewise the five ⚡ setters do
//! exactly one thing, poke the engine, and here they do **nothing at all** beyond taking the
//! backup. The engine calls in question are `sub_4ACDA0` (gamma ramp), `sub_40CD30` / `sub_40CD60`
//! / `sub_40CF50` (ambient / effects / music volume) and `sub_4AD680` (mouse sensitivity), plus
//! `sub_403F60`, `sub_413DD0`, `sub_451680`, `sub_49B820` on non-immediate records. This port has
//! no counterpart for any of them yet, and inventing one would be a fabricated wiring. Writing
//! [`SystemConfig`] — from `apply`/`revert` only — is the whole contract.
//!
//! Nor does anything here write the file. `Apply` ends with `sub_48F120(1)`, dumping the WHOLE
//! registry to `system.cfg`; in this port that is the caller's `cfg.save()` — see
//! [`OptionsWrapper::apply`].

use crate::core::config::{Setting, SystemConfig};

#[cfg(test)]
mod tests;

/// The four child dialogs of `OptionsScreen`: `Video` (`sub_47D810`), `Audio` (`sub_47C850`),
/// `System` (`sub_47D520`), `Camera` (`sub_47C9C0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Video,
    Audio,
    System,
    Camera,
}

/// What kind of widget drives a record.
///
/// `Check` is a `static` with `static_states = 2` (`sub_4BC060` stores a plain `int` state index in
/// `+0x4C`; there is no float in a checkbox at all). `Slider` is `sub_4BD980`'s widget: a
/// `f32 ∈ [0,1]` at `+0x40` quantized to multiples of the `f32` step at `+0x44` — see [`quantize`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Check,
    Slider { step: f32 },
}

/// One row of the 25-record table: which tab's which widget writes which config key, and how.
#[derive(Clone, Copy, Debug)]
pub struct SettingSpec {
    /// Index into `OptionsWrapper`'s record array; also picks the `OptionsUpdater` slot `+4+4*rec`.
    pub rec: usize,
    pub tab: Tab,
    /// The widget's name in the tab's `.txt` layout, as its constructor passes it to `sub_48A730`.
    pub widget: &'static str,
    /// Every config key this record writes. Exactly one for 24 records; **three** for rec 4.
    /// The FIRST key is the one [`from_config`] reads back.
    pub keys: &'static [&'static str],
    pub control: Control,
    /// ⚡ Applied the moment the user drags the slider, before `ok` — see [`OptionsWrapper::set`].
    pub immediate: bool,
}

impl SettingSpec {
    /// The quantization step `Slider::setStep` (`sub_4BD950`) hard-codes for this record, or `0.0`
    /// for a checkbox. `0.0` is not a placeholder: [`quantize`] with a non-positive step is a no-op
    /// by `sub_4BD980`'s own first branch, which is exactly the right behaviour for a widget that
    /// has no step.
    #[must_use]
    pub fn step(&self) -> f32 {
        match self.control {
            Control::Check => 0.0,
            Control::Slider { step } => step,
        }
    }
}

const CHECK: Control = Control::Check;

/// The 25 records, in record order.
///
/// Rows come from `docs/audit/recon-options-tabs-widgets.md` §1, and they are **not all equally
/// certain** — the recon's own `[ДИЗ]`/`[ВЫВ]` marking says so, and flattening that into "proven"
/// would be claiming more than the corpus gives. The chain is three links:
///
/// | link | how it was established |
/// |---|---|
/// | widget name → dialog field | `[ВЫВ]` — the tab constructors' `sub_48A730(this, "<name>")` order, read off Hex-Rays |
/// | dialog field → wrapper slot | `[ВЫВ]` — the `onCommand` / slot-42 handlers, short bodies but still pseudocode |
/// | wrapper slot → record offset `+4+12*rec` → updater slot `+4+4*rec` → key string | `[ДИЗ]` — setter bodies and the string each applier pushes before `sub_48FC80`/`sub_48FFC0` |
///
/// So the last link is disassembler-hard; the first two are inference, cross-checked against the
/// reverse (tab resynchronization) functions, which touch the same fields with the same keys.
///
/// ⚠️ **Audio is the weak row.** `sub_47FCD0`, the Audio tab's reverse function, is the one that was
/// **never disassembled** (recon tabs-widgets UNRESOLVED-3, 221 bytes at `0x47FCD0`): it is taken
/// from pseudocode alone, so the cross-check that hardens Video/System/Camera does not exist for
/// the four volumes. Their **order** — `voices`, `ambient`, `effects`, `music` on records 8..=11 —
/// is therefore the single most swappable thing in this table, and the four are otherwise identical
/// (same step, same formula, same type), so nothing else here would notice a permutation. If an
/// oracle run ever shows the wrong slider moving the wrong volume, start at `0x47FCD0`.
///
/// The forward evidence for that order is `sub_47F410` (`Audio::onCommand`, `[ВЫВ]`) mapping fields
/// `+88/+92/+96/+100` to wrapper slots `+36/+40/+44/+48`, and the fact that only three of the four
/// volumes are ⚡ — `voices` is the odd one out `[ДИЗ]`, which pins record 8 independently of the
/// other three.
pub const SETTINGS: [SettingSpec; 25] = [
    // -- Video ---------------------------------------------------------------------------------
    SettingSpec {
        rec: 0,
        tab: Tab::Video,
        widget: "marks",
        keys: &["game.marks_on_walls"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 1,
        tab: Tab::Video,
        widget: "lights",
        keys: &["game.dynamic_lights"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 2,
        tab: Tab::Video,
        widget: "environment",
        keys: &["game.environment"],
        control: CHECK,
        immediate: false,
    },
    // -- System (the two checkboxes sit in the middle of the record array) ----------------------
    SettingSpec {
        rec: 3,
        tab: Tab::System,
        widget: "path",
        keys: &["game.mark_path"],
        control: CHECK,
        immediate: false,
    },
    // ⚠️ ONE checkbox, THREE keys: `0x40A000` pushes all three with the same byte
    // The read-back path (`sub_47FED0` via the
    // getter `sub_47E730`) looks at `game.mark_wave_front` only, so a hand-edited file where the
    // three disagree is invisible on screen.
    SettingSpec {
        rec: 4,
        tab: Tab::System,
        widget: "hexgrid",
        keys: &[
            "game.mark_wave_front",
            "game.mark_exit_zone",
            "game.mark_lands",
        ],
        control: CHECK,
        immediate: false,
    },
    // -- Video sliders --------------------------------------------------------------------------
    SettingSpec {
        rec: 5,
        tab: Tab::Video,
        widget: "shadows",
        keys: &["system.video.shadowquality"],
        control: Control::Slider { step: SHADOW_STEP },
        immediate: false,
    },
    SettingSpec {
        rec: 6,
        tab: Tab::Video,
        widget: "effects",
        keys: &["system.video.effectsquality"],
        control: Control::Slider { step: 0.025 },
        immediate: false,
    },
    SettingSpec {
        rec: 7,
        tab: Tab::Video,
        widget: "gamma",
        keys: &["system.video.gamma"],
        control: Control::Slider { step: 0.025 },
        immediate: true,
    },
    // -- Audio ----------------------------------------------------------------------------------
    // ⚠️ `voices` is NOT immediate although the other three volumes are: its setter `sub_481180` is
    // three instructions with no engine call, and its applier `0x40A2A0` has none either.
    SettingSpec {
        rec: 8,
        tab: Tab::Audio,
        widget: "voices",
        keys: &["game.sound.voicesvol"],
        control: Control::Slider { step: 0.01 },
        immediate: false,
    },
    SettingSpec {
        rec: 9,
        tab: Tab::Audio,
        widget: "ambient",
        keys: &["game.sound.ambientvol"],
        control: Control::Slider { step: 0.01 },
        immediate: true,
    },
    SettingSpec {
        rec: 10,
        tab: Tab::Audio,
        widget: "effects",
        keys: &["game.sound.effectsvol"],
        control: Control::Slider { step: 0.01 },
        immediate: true,
    },
    SettingSpec {
        rec: 11,
        tab: Tab::Audio,
        widget: "music",
        keys: &["game.sound.musicvol"],
        control: Control::Slider { step: 0.01 },
        immediate: true,
    },
    // -- System sliders --------------------------------------------------------------------------
    SettingSpec {
        rec: 12,
        tab: Tab::System,
        widget: "anima",
        keys: &["game.anispeed"],
        control: Control::Slider { step: 0.001 },
        immediate: false,
    },
    SettingSpec {
        rec: 13,
        tab: Tab::System,
        widget: "camera",
        keys: &["game.camera_speed"],
        control: Control::Slider { step: 0.001 },
        immediate: false,
    },
    SettingSpec {
        rec: 14,
        tab: Tab::System,
        widget: "mouse",
        keys: &["system.input.sensitivity"],
        control: Control::Slider { step: 0.001 },
        immediate: true,
    },
    // -- Camera: five `.move` checkboxes then five `.shoot` ones ---------------------------------
    SettingSpec {
        rec: 15,
        tab: Tab::Camera,
        widget: "enemy_movement",
        keys: &["game.hidden_movement.enemy_related.move"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 16,
        tab: Tab::Camera,
        widget: "neutral_movement",
        keys: &["game.hidden_movement.neutral_related.move"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 17,
        tab: Tab::Camera,
        widget: "ally_movement",
        keys: &["game.hidden_movement.friend_related.move"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 18,
        tab: Tab::Camera,
        widget: "civilian_movement",
        keys: &["game.hidden_movement.civilian_humans_traders.move"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 19,
        tab: Tab::Camera,
        widget: "vehicle_movement",
        keys: &["game.hidden_movement.civilian_vehicles.move"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 20,
        tab: Tab::Camera,
        widget: "enemy_fire",
        keys: &["game.hidden_movement.enemy_related.shoot"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 21,
        tab: Tab::Camera,
        widget: "neutral_fire",
        keys: &["game.hidden_movement.neutral_related.shoot"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 22,
        tab: Tab::Camera,
        widget: "ally_fire",
        keys: &["game.hidden_movement.friend_related.shoot"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 23,
        tab: Tab::Camera,
        widget: "civilian_fire",
        keys: &["game.hidden_movement.civilian_humans_traders.shoot"],
        control: CHECK,
        immediate: false,
    },
    SettingSpec {
        rec: 24,
        tab: Tab::Camera,
        widget: "vehicle_fire",
        keys: &["game.hidden_movement.civilian_vehicles.shoot"],
        control: CHECK,
        immediate: false,
    },
];

// -- The literal `f32` constants the appliers and the resync functions load ----------------------
//
// Read out of the PE at the VAs the instructions reference, not off Hex-Rays (which has lied about
// float constants in this project twice): `[0x682ab4] = 0.5`, `[0x682ab8] = 3.0`,
// `[0x682abc] = 4.5`, `[0x682ac0] = 6.0`, `[0x682ac4] = 100.0`, `[0x6822ec] = 0.01`,
// `[0x682108] = 0.33333334`, `[0x688a3c] = 0.16666667`, `[0x688a40] = 0.22222222`.

/// `0x688a3c` = `0x3E2AAAAB`. Doubles as the shadow slider's step (`0x480047`) and as the inverse
/// factor of both `shadowquality` (`* 1/6`) and `sensitivity` (`* 1/6`).
const SHADOW_STEP: f32 = 0.16666667;

/// `0x688a40` = `0x3E638E39`, the inverse of the `4.5` span of `anispeed`/`camera_speed`.
const INV_SPEED_SPAN: f32 = 0.22222222;

/// `0x682108` = `0x3EAAAAAB`, the inverse of gamma's `3.0`.
const INV_GAMMA_SPAN: f32 = 0.33333334;

/// `0x6822ec` = `0x3C23D70A`. ⛔ This is `0.009999999776482582`, not `1/100` — the whole volume bug
/// lives in that gap.
const INV_VOLUME_SPAN: f32 = 0.01;

/// The order `OptionsWrapper::Apply` (`sub_4811A0`) and `Revert` (`sub_4800C0`) walk the records
/// in: records `0..=15` ascending, then the Camera `move`/`shoot` pairs interleaved
/// (`20, 16, 21, 17, 22, 18, 23, 19, 24`). That is how the calls are laid out in the binary.
///
/// ⚠️ **In this port the order is not observable at all**, and no test can make it so: no two
/// records share a key, and rec 4's three keys are written inside a single record's own loop, not
/// across records. Substituting a plain `0..25` walk would pass every test in this module. It is
/// reproduced because it is what the binary does and it costs nothing — not because anything here
/// depends on it. It would start to matter only if a future record wrote a key another record also
/// writes, or if an applier's engine half (which this port does not have) had an order-dependent
/// side effect.
pub const APPLY_ORDER: [usize; 25] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 20, 16, 21, 17, 22, 18, 23, 19, 24,
];

/// `Slider::setValue` (`sub_4BD980`, `0x4BD980`): snap `value` to the nearest multiple of `step`,
/// then clamp into `[0,1]`.
///
/// Faithful in three details that a "sane" rounding would get wrong:
///
/// - **a step of `0.0` or less makes this a no-op** — `0x4BD995 jbe` returns before touching the
///   field, which is also why the resync functions must call `setStep` *before* `setValue`;
/// - **exactly `.5` rounds DOWN**: the test is `frac > 0.5` (`0x4BD9AF comiss; 0x4BD9B6 jbe`), not
///   `>=`, and the truncation to the multiple index is `cvttss2si`, i.e. toward zero;
/// - the low clamp is written `if !(x > 0.0) { x = 0.0 }` (`0x4BD9E7`), so a NaN would also land on
///   `0.0` rather than propagate.
///
/// ⚠️ Known edge, not reachable from a widget: `value / step >= i32::MAX` saturates the `as i32`
/// cast and the following `n += 1` then overflows, which panics in a debug build (the original's
/// `cvttss2si` would yield `0x80000000` and wrap). A slider's own value is in `[0,1]` and its
/// smallest step is `0.001`, so the ratio never exceeds 1000; only a synthetic call can get there.
#[must_use]
// `!(x > 0.0)` is the instruction, not a stylistic accident: it is what routes NaN to 0.0 instead
// of letting it through, so the "clearer" `x < 0.0` would be a different function.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub fn quantize(value: f32, step: f32) -> f32 {
    if step <= 0.0 {
        return value;
    }
    let q = value / step;
    // cvttss2si: truncation toward zero into an i32.
    let mut n = q as i32;
    if q - (n as f32) > 0.5 {
        n += 1;
    }
    let mut x = (n as f32) * step;
    if x > 1.0 {
        x = 1.0;
    }
    if !(x > 0.0) {
        x = 0.0;
    }
    x
}

/// `p.clamp(0.0, 1.0)` written the way `0x409D78..0x409D8D` writes it — the only two appliers that
/// clamp at all (`anispeed`, `camera_speed`; the slider has already clamped, so this is redundant
/// in practice and reproduced only for exactness).
// Spelled out branch for branch (`comiss; ja` twice) rather than as `f32::clamp`, so the NaN path
// and the operand order stay visibly the original's.
#[allow(clippy::manual_clamp)]
fn clamp01(p: f32) -> f32 {
    if 0.0 > p {
        0.0
    } else if p > 1.0 {
        1.0
    } else {
        p
    }
}

/// Slider units → config units: the arithmetic of record `rec`'s `OptionsUpdater` slot
/// (vtable `0x68264C`, slot `+4+4*rec`), minus the engine poke.
///
/// | rec | applier | formula |
/// |---|---|---|
/// | 5 | `0x40A230` | `Int(trunc(p * 6.0))` |
/// | 6 | `0x409EC0` | `Float(p)` — no `mulss` at all |
/// | 7 | `0x409FC0` | `Float(p * 3.0)` |
/// | 8,9,10,11 | `0x40A2A0`/`0x409D30`/`0x409EF0`/`0x40A0E0` | `Int(trunc(p * 100.0))` |
/// | 12,13 | `0x409D70`/`0x409DD0` | `Float(clamp01(p) * 4.5 + 0.5)` |
/// | 14 | `0x40A090` | `Float(p * 6.0 + 0.5)` |
/// | checks | 15 slots | `Int(0/1)` |
///
/// `trunc` is `cvttss2si`, toward zero — **not** rounding. See the module doc on the volume bug.
///
/// # Panics
/// If `rec >= 25`.
#[must_use]
pub fn to_config(rec: usize, p: f32) -> Setting {
    match rec {
        // 0x40A230: mulss 6.0 ; cvttss2si ; call sub_48FC80
        5 => Setting::Int((p * 6.0) as i64),
        // 0x409EC0: the value goes to sub_48FFC0 exactly as it came off the slider.
        6 => Setting::Float(p),
        // 0x409FC0: mulss 3.0 ; call sub_48FFC0 ; call sub_4ACDA0
        7 => Setting::Float(p * 3.0),
        // mulss 100.0 ; cvttss2si ; call sub_48FC80
        8..=11 => Setting::Int((p * 100.0) as i64),
        // 0x409D70 / 0x409DD0, byte-identical bodies bar the key and the globals.
        12 | 13 => Setting::Float(clamp01(p) * 4.5 + 0.5),
        // 0x40A090: mulss 6.0 ; addss 0.5 ; call sub_48FFC0 ; call sub_4AD680
        14 => Setting::Float(p * 6.0 + 0.5),
        // The 15 checkbox appliers: `movzx eax, byte [ebp+8]; push eax; push <key>; call sub_48FC80`.
        // The record only ever holds 0.0 or 1.0 here — its source is `*(widget+76) != 0`, a bool.
        0..=4 | 15..=24 => Setting::Int(i64::from(p != 0.0)),
        _ => panic!("OptionsWrapper has 25 records, not {}", rec + 1),
    }
}

/// Config units → slider units (`0..1`): the arithmetic each tab's resynchronization function runs
/// when the tab is built and again after `cancel` — `sub_47FFE0` (Video), `sub_47FCD0` (Audio),
/// `sub_47FED0` (System), `sub_47FDB0` (Camera), all four driven together by `sub_47FEA0`.
///
/// | rec | formula | reader |
/// |---|---|---|
/// | 5 | `int as f32 * 0.16666667` | `sub_48F550` |
/// | 6 | `float` | `sub_48F3F0` |
/// | 7 | `float * 0.33333334` | `sub_48F3F0` |
/// | 8..=11 | `int as f32 * 0.01` | `sub_48F550` |
/// | 12,13 | `(float - 0.5) * 0.22222222` | `sub_48F3F0` |
/// | 14 | `(float - 0.5) * 0.16666667` | `sub_48F3F0` |
/// | checks | `1.0` if the int is non-zero, else `0.0` | `sub_48F550` |
///
/// The result is NOT quantized here; the original hands it to `sub_4BD980`, which quantizes. Only
/// [`OptionsWrapper::set`] — i.e. the path a user drag takes — goes through [`quantize`].
///
/// Reads through [`SystemConfig::int`]/[`SystemConfig::float`], so a key the file omits resolves to
/// `sub_4908A0`'s registered default, exactly like the original's registry lookup.
///
/// # Panics
/// If `rec >= 25`.
#[must_use]
pub fn from_config(rec: usize, cfg: &SystemConfig) -> f32 {
    let key = SETTINGS[rec].keys[0];
    match rec {
        5 => cfg.int(key) as f32 * SHADOW_STEP,
        6 => cfg.float(key),
        7 => cfg.float(key) * INV_GAMMA_SPAN,
        8..=11 => cfg.int(key) as f32 * INV_VOLUME_SPAN,
        12 | 13 => (cfg.float(key) - 0.5) * INV_SPEED_SPAN,
        14 => (cfg.float(key) - 0.5) * SHADOW_STEP,
        0..=4 | 15..=24 => f32::from(u8::from(cfg.int(key) != 0)),
        _ => panic!("OptionsWrapper has 25 records, not {}", rec + 1),
    }
}

/// One 12-byte record of the wrapper.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Record {
    /// `+4+12*i` — what the user set, in slider units.
    new_value: f32,
    /// `+8+12*i` — the pre-change registry value, also in slider units. Only the five immediate
    /// records ever fill it.
    old_value: f32,
    /// `+12+12*i` — "the user touched this", drives `Apply`.
    dirty_new: bool,
    /// `+13+12*i` — "a backup exists", drives `Revert`.
    dirty_old: bool,
}

/// The options screen's staging buffer: 25 records, `ok` (`sub_4811A0`) and `cancel`
/// (`sub_4800C0`).
///
/// The screen owns one of these (`OptionsScreen + 112`) and hands the same instance to all four
/// child dialogs (`dialog + 0x54`).
#[derive(Clone, Debug)]
pub struct OptionsWrapper {
    records: [Record; 25],
}

impl Default for OptionsWrapper {
    fn default() -> Self {
        Self::new()
    }
}

impl OptionsWrapper {
    /// A wrapper with nothing touched: 25 zeroed records, both flags down on each.
    #[must_use]
    pub fn new() -> Self {
        Self {
            records: [Record::default(); 25],
        }
    }

    /// The user moved a widget: `OptionsWrapper`'s own setter for record `rec`
    /// (vtable slot `4*(rec+1)`, one of `sub_4804C0 … sub_481180`).
    ///
    /// Every setter quantizes through the widget first — the value that reaches the record is the
    /// slider's `+0x40` field, which `sub_4BD980` has already snapped — so [`quantize`] runs here
    /// with the record's own hard-coded step (a checkbox's step is `0.0`, which makes it a no-op).
    /// Then `newValue = v; dirtyNew = 1`.
    ///
    /// **The five immediate records (7, 9, 10, 11, 14) do one more thing** — and it is not what
    /// "immediate" first suggests. Their setters emit `mov word ptr [esi+off], 0x101` (*both* flags
    /// in one store), **read** the current registry value, convert it to slider units and keep it as
    /// `oldValue`, and hand the new value **to the engine** right away: `sub_4ACDA0` for gamma,
    /// `sub_40CD30`/`sub_40CD60`/`sub_40CF50` for the three volumes, `sub_4AD680` for sensitivity.
    ///
    /// ⛔ **They do NOT write the registry.** Neither does any other setter — the registry is
    /// written by the `OptionsUpdater` appliers alone, i.e. by [`Self::apply`] and [`Self::revert`].
    /// The callee list of all five is a reader plus an engine call and contains no `sub_48FC80` /
    /// `sub_48FFC0`; see the module doc for the table and for `sub_480740`'s body in full. This is
    /// why `cfg` is taken by shared reference here: the type system now states the fact.
    ///
    /// That also settles a question the recon left open. Because the registry does not move, the
    /// backup cannot go stale, so re-reading it on every drag and reading it only on the first are
    /// the same function — which is exactly why `mov word ..., 0x101` is unconditional in all five.
    /// No first-drag guard, and none needed.
    ///
    /// **The engine half is [`poke_engine`], and for gamma it is real.** A `set` on record 7 hands
    /// the value to `core::config::set_engine_gamma` (≙ `sub_4ACDA0`) at once, which is what makes
    /// the picture follow the knob while it is being dragged. The other four immediate records have
    /// no target in this port yet, and `poke_engine`'s own doc says which work each is waiting on
    /// rather than pretending they are done.
    pub fn set(&mut self, rec: usize, p: f32, cfg: &SystemConfig) {
        let spec = &SETTINGS[rec];
        let value = quantize(p, spec.step());
        self.records[rec].new_value = value;
        self.records[rec].dirty_new = true;
        if spec.immediate {
            self.records[rec].old_value = from_config(rec, cfg);
            self.records[rec].dirty_old = true;
            poke_engine(rec, value);
        }
    }

    /// `OptionsWrapper::Apply` (`sub_4811A0`) — the `ok` button.
    ///
    /// For every record whose `dirtyNew` is up, in [`APPLY_ORDER`], call its `OptionsUpdater` slot
    /// with `newValue`: the slot writes the registry ([`write`]) **and** pokes the engine
    /// ([`poke_engine`]). Then clear **both** flags on all 25 records, which the
    /// original does as one `*(WORD*)(rec + 12) = 0` per record.
    ///
    /// ⚠️ **The original's `Apply` ends with `sub_48F120(1)` — a dump of the ENTIRE registry to
    /// `system.cfg`, every registered key, not just the touched ones.** That step is deliberately
    /// NOT here: the file write is the caller's `cfg.save()`, so this stays a pure function of the
    /// wrapper and the registry. A caller that forgets it loses less than it sounds — this port
    /// also flushes on shutdown, mirroring `Shell::~Shell` (`sub_4AE740`), so what is lost is only
    /// the settings of a session that ends abnormally.
    pub fn apply(&mut self, cfg: &mut SystemConfig) {
        for &rec in &APPLY_ORDER {
            if self.records[rec].dirty_new {
                write(rec, self.records[rec].new_value, cfg);
            }
        }
        self.clear_flags();
    }

    /// `OptionsWrapper::Revert` (`sub_4800C0`) — the `cancel` button. The mirror of
    /// [`Self::apply`]: same slots, same order, but guarded by `dirtyOld` and fed `oldValue`.
    ///
    /// At most **five** records can be reverted — the immediate ones — and that is not a shortfall:
    /// the other 20 changed nothing outside the wrapper, so there is nothing to undo. `Revert` does
    /// NOT write the file either (`sub_4800C0` has no `sub_48F120` call), but it leaves the reverted
    /// values in the registry, so the next write — the next `ok`, or `Shell::~Shell` on the way out
    /// — persists them.
    ///
    /// ⚠️ Note the asymmetry that follows from [`Self::set`] not writing the registry: `Revert`
    /// **writes a key its own `set` never wrote**. Reverting gamma stores an explicit
    /// `oldValue * 3.0` where before there may have been no key at all, only the registered default
    /// — and that value is not bit-identical to the default it came from (`0.8` comes back as
    /// `0.8000001`). The original does exactly this; it is the same round trip that costs the
    /// volumes their unit, just far smaller.
    ///
    /// ⛔ On a volume it costs a whole unit, on purpose: the backup is `cfg * 0.01f` and the applier
    /// writes `trunc(backup * 100.0f)`. See the module doc.
    pub fn revert(&mut self, cfg: &mut SystemConfig) {
        for &rec in &APPLY_ORDER {
            if self.records[rec].dirty_old {
                write(rec, self.records[rec].old_value, cfg);
            }
        }
        self.clear_flags();
    }

    /// The tail both `sub_4811A0` and `sub_4800C0` share: `for (i = 25; i; --i) { *(WORD*)(v2 - 1)
    /// = 0; v2 += 12; }` — both flag bytes of every record, in one 16-bit store each.
    fn clear_flags(&mut self) {
        for record in &mut self.records {
            record.dirty_new = false;
            record.dirty_old = false;
        }
    }

    /// Has the user touched record `rec` since the last [`Self::apply`]/[`Self::revert`]?
    /// (`dirtyNew`, `+12+12*rec`.)
    #[must_use]
    pub fn is_dirty(&self, rec: usize) -> bool {
        self.records[rec].dirty_new
    }

    /// Record `rec`'s staged value in slider units (`newValue`, `+4+12*rec`).
    #[must_use]
    pub fn value(&self, rec: usize) -> f32 {
        self.records[rec].new_value
    }
}

/// The registry-writing half of an `OptionsUpdater` slot: convert with [`to_config`], then push the
/// result through `sub_48FC80` (int) or `sub_48FFC0` (float) for every key of the record — three of
/// them for rec 4.
///
/// ⛔ This is the ONLY place in the module that writes [`SystemConfig`], and it is reachable only
/// from [`OptionsWrapper::apply`] and [`OptionsWrapper::revert`] — never from
/// [`OptionsWrapper::set`], which is what the original does. See the module doc.
fn write(rec: usize, p: f32, cfg: &mut SystemConfig) {
    let value = to_config(rec, p);
    for key in SETTINGS[rec].keys {
        match value {
            Setting::Int(n) => cfg.set_int(key, n),
            Setting::Float(f) => cfg.set_float(key, f),
            // Unreachable by construction: `to_config` returns Int or Float only, and no options
            // slot calls the string registrar `sub_48F920` at all. Loud rather than silent, so that
            // a future type mistake in `to_config` cannot degrade into a quietly written zero.
            Setting::Str(s) => unreachable!("no options record writes a string, got {s:?}"),
        }
    }
    // An `OptionsUpdater` slot has TWO halves, and this function is the first. The second is the
    // engine poke, and it is not optional even here: gamma's slot is
    // `sub_409FC0 = { v = a1 * 3.0; sub_48FFC0("system.video.gamma", v); sub_4ACDA0(v); }` — read in
    // the disassembler at `0x409FC8..0x409FF2`, both calls in one body. Without this line `cancel`
    // would restore the registry and leave the screen on the reverted-away picture.
    poke_engine(rec, p);
}

/// The **engine** half of an options record: what the original hands to a subsystem rather than to
/// the settings registry. Slider units in, engine units out.
///
/// Reached from two places, exactly as in the original: [`OptionsWrapper::set`] for the five ⚡
/// immediate records (setter → engine only), and [`write`] for every applied record (`ok`/`cancel`
/// → registry *and* engine).
///
/// **The four volumes now have their target.** Each lands in `muffle`'s per-group
/// volume (`ISound` slot +40) with the SLIDER value — the original passes the very same `0..1`
/// number both from the immediate setter (`sub_480520`/`sub_480660`/`sub_480C50`) and from the
/// applier (`sub_40A2A0`/`sub_409D30`/`sub_409EF0`/`sub_40A0E0`); `*0.01` against the 0..100
/// config int is the same scale. Group ids verified on the consumer side
/// (`recon/annotations/kdgame-kdr126.jsonl`): music 1, voices 2, effects 3, ambient 5.
///
/// ⛔ Still blocked, and still listed rather than dropped: `system.input.sensitivity`
/// (`sub_4AD680`) needs a mouse-sensitivity multiplier the port's input layer does not have at
/// all (`logic/camera_input.rs` takes raw pixels). Wiring it here today would mean inventing the
/// target, which is the exact defect the 2026-08-08 audit was called over.
fn poke_engine(rec: usize, p: f32) {
    // `sub_480740`: `sub_4ACDA0(a2 * 3.0)`, and `sub_409FC0` scales by the same `[0x682ab8] = 3.0f`
    // before its own `sub_4ACDA0`. The slider's native `0..1` is config/engine space `0..3`;
    // `set_engine_gamma` applies `sub_4ACDA0`'s own `[0.5, 6.0]` clamp.
    if rec == GAMMA_REC {
        crate::core::config::set_engine_gamma(p * GAMMA_SLIDER_SCALE);
    }
    if let Some(group) = volume_group(rec) {
        muffle::Sound::with(|sound| sound.set_group_volume(group, p));
    }
}

/// The `ISound +40` group id each volume record feeds (`[ПСК, idalib 2026-09-07]`):
/// voices→2, ambient→5, effects→3, music→1. `sub_4AD680` (sensitivity) has no muffle
/// counterpart and stays `None`.
pub(crate) fn volume_group(rec: usize) -> Option<usize> {
    match rec {
        8 => Some(2),  // sub_40A2A0 → sub_40CF20
        9 => Some(5),  // sub_409D30 → sub_40CD30
        10 => Some(3), // sub_409EF0 → sub_40CD60
        11 => Some(1), // sub_40A0E0 → sub_40CF50
        _ => None,
    }
}

/// `system.video.gamma`'s record index — the ⚡ record whose setter is `sub_480740` and whose
/// applier slot is `sub_409FC0`.
const GAMMA_REC: usize = 7;

/// `[0x682ab8]` = `3.0f`, the constant both of gamma's engine call sites multiply by before calling
/// `sub_4ACDA0` (`0x409FC8` and `0x480748` — same operand address in both).
const GAMMA_SLIDER_SCALE: f32 = 3.0;
