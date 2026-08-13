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
//! # ⚠️ Every constant here is `f32`, and that is load-bearing
//!
//! Compute in `f32`, never `f64`. The shipped volume bug below exists *only* at single precision;
//! at double precision the round trip is exact and the bug disappears, which would silently make
//! this port disagree with the original on 22 of 101 volume values.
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
//! See [`tests::the_volume_round_trip_loses_one_on_exactly_twenty_two_values`].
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
//! Each `OptionsUpdater` slot does two things: writes the registry **and pokes the engine**. Only
//! the first half lives here. The engine half of the five immediate settings is
//! `sub_4ACDA0` (gamma ramp), `sub_40CD30` / `sub_40CD60` / `sub_40CF50` (ambient / effects / music
//! volume) and `sub_4AD680` (mouse sensitivity) — plus `sub_403F60`, `sub_413DD0`, `sub_451680`,
//! `sub_49B820` on non-immediate records. This port has no counterpart for any of them yet, and
//! inventing one would be a fabricated wiring. Writing [`SystemConfig`] is the whole contract.
//!
//! Nor does anything here write the file. `Apply` ends with `sub_48F120(1)`, dumping the WHOLE
//! registry to `system.cfg`; in this port that is the caller's `cfg.save()` — see [`OptionsWrapper::apply`].

use crate::core::config::{Setting, SystemConfig};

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
/// Rows come from `docs/audit/recon-options-tabs-widgets.md` §1, where each is proven three ways:
/// widget name → dialog field (tab constructors), dialog field → wrapper slot (the `onCommand` /
/// slot-42 handlers), wrapper slot → record offset `+4+12*rec` (the setter bodies) → updater slot
/// `+4+4*rec` → the key string pushed before `sub_48FC80`/`sub_48FFC0`.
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
    // (`docs/audit/recon-options-tabs-widgets.md` §5.1). The read-back path (`sub_47FED0` via the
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
/// It is observable only on rec 4, the one record that writes more than one key, but reproducing it
/// costs nothing.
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
    /// **The five immediate records (7, 9, 10, 11, 14) do more.** Their setters emit
    /// `mov word ptr [esi+off], 0x101` — *both* flags in one store — back up the CURRENT registry
    /// value converted to slider units into `oldValue`, and push the new value to the registry and
    /// the engine right away, before `ok` is ever pressed (`sub_480740` gamma, `sub_480520`
    /// ambient, `sub_480660` effects, `sub_480C50` music, `sub_480BD0` sensitivity; recon
    /// `docs/audit/recon-options-screen-apply.md` §5).
    ///
    /// ⚠️ **[ВЫВОД ПОРТА, не доказано]** — the backup is taken **once**, guarded by `dirtyOld`. The
    /// recon does not cover what a second drag of the same slider does; a `mov word ..., 0x101`
    /// re-executes unconditionally, so on the bytes alone the backup would be overwritten with the
    /// intermediate value and `cancel` would restore *that* instead of the value the screen was
    /// entered with. Since the whole documented purpose of `oldValue` is "how it was before this
    /// screen" (screen-apply §1), this port guards the backup. If an oracle run ever shows the
    /// original restoring an intermediate value, this guard is what to delete.
    pub fn set(&mut self, rec: usize, p: f32, cfg: &mut SystemConfig) {
        let spec = &SETTINGS[rec];
        let value = quantize(p, spec.step());
        self.records[rec].new_value = value;
        self.records[rec].dirty_new = true;
        if spec.immediate {
            if !self.records[rec].dirty_old {
                self.records[rec].old_value = from_config(rec, cfg);
                self.records[rec].dirty_old = true;
            }
            write(rec, value, cfg);
        }
    }

    /// `OptionsWrapper::Apply` (`sub_4811A0`) — the `ok` button.
    ///
    /// For every record whose `dirtyNew` is up, in [`APPLY_ORDER`], call its `OptionsUpdater` slot
    /// with `newValue`: the slot writes the registry and pokes the engine (this port does the first
    /// half only — see the module doc). Then clear **both** flags on all 25 records, which the
    /// original does as one `*(WORD*)(rec + 12) = 0` per record.
    ///
    /// ⚠️ **The original's `Apply` ends with `sub_48F120(1)` — a dump of the ENTIRE registry to
    /// `system.cfg`, every registered key, not just the touched ones.** That step is deliberately
    /// NOT here: the file write is the caller's `cfg.save()`, so this stays a pure function of the
    /// wrapper and the registry. A caller that forgets it reproduces "the settings screen forgot
    /// everything on restart", which the original does not do.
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
    /// the other 20 were never applied to anything, so there is nothing to undo. `Revert` does NOT
    /// write the file either (`sub_4800C0` has no `sub_48F120` call), but it leaves the reverted
    /// values in the registry, so the next write — the next `ok`, or `Shell::~Shell` on the way out
    /// — persists them.
    ///
    /// ⛔ On a volume this loses one unit, on purpose: the backup is `cfg * 0.01f` and the applier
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
fn write(rec: usize, p: f32, cfg: &mut SystemConfig) {
    let value = to_config(rec, p);
    for key in SETTINGS[rec].keys {
        match value {
            Setting::Int(n) => cfg.set_int(key, n),
            Setting::Float(f) => cfg.set_float(key, f),
            // No options record writes a string; `sub_48F920` is not in any of the 25 slots.
            Setting::Str(s) => cfg.set_int(key, s.parse().unwrap_or(0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::registered_default;

    /// The five ⚡ records of `docs/audit/recon-options-screen-apply.md` §5, by the address of the
    /// setter that stores `0x101` into both flag bytes at once.
    const IMMEDIATE: [usize; 5] = [
        7,  // 0x480785, sub_480740, system.video.gamma
        9,  // 0x480560, sub_480520, game.sound.ambientvol
        10, // 0x4806A3, sub_480660, game.sound.effectsvol
        11, // 0x480C96, sub_480C50, game.sound.musicvol
        14, // 0x480C26, sub_480BD0, system.input.sensitivity
    ];

    // -- 1. The table itself --------------------------------------------------------------------

    #[test]
    fn the_table_has_twenty_five_records_in_order_and_every_key_is_registered() {
        assert_eq!(SETTINGS.len(), 25);
        for (i, spec) in SETTINGS.iter().enumerate() {
            assert_eq!(spec.rec, i, "record {i} is out of order");
            assert!(!spec.keys.is_empty(), "record {i} writes no key at all");
            for key in spec.keys {
                assert!(
                    registered_default(key).is_some(),
                    "record {i} writes `{key}`, which sub_4908A0 never registers -- an invented key"
                );
            }
        }
        // 24 records write one key; rec 4 writes three.
        let keys_total: usize = SETTINGS.iter().map(|s| s.keys.len()).sum();
        assert_eq!(keys_total, 27);
        assert_eq!(SETTINGS[4].keys.len(), 3);
    }

    #[test]
    fn exactly_five_records_are_immediate_and_voices_is_not_one_of_them() {
        let immediate: Vec<usize> = SETTINGS
            .iter()
            .filter(|s| s.immediate)
            .map(|s| s.rec)
            .collect();
        assert_eq!(immediate, IMMEDIATE.to_vec());
        assert_eq!(immediate.len(), 5);
        // ⚠️ The asymmetry, stated outright: three of the four volumes apply instantly, `voices`
        // does not. Its setter sub_481180 is three instructions with no engine call, and its
        // applier 0x40A2A0 has none either.
        assert!(
            !SETTINGS[8].immediate,
            "game.sound.voicesvol must NOT be immediate"
        );
        assert!(SETTINGS[9].immediate && SETTINGS[10].immediate && SETTINGS[11].immediate);
    }

    /// Steps come from the code (`sub_4BD950` calls at `0x47FFEB`, `0x480022`, `0x480047`,
    /// `0x47FEDB`, `0x47FF1A`, `0x47FF59`), NOT from the `.txt` tables — whose `slide_step` would
    /// have said 0.3 for gamma and 0.1 for shadows.
    #[test]
    fn slider_steps_are_the_hard_coded_ones_and_checkboxes_have_none() {
        assert_eq!(SETTINGS[5].step(), 0.16666667);
        assert_ne!(SETTINGS[5].step(), 0.1, "Video.txt's slide_step is dead");
        assert_eq!(SETTINGS[6].step(), 0.025);
        assert_eq!(SETTINGS[7].step(), 0.025);
        assert_ne!(SETTINGS[7].step(), 0.3, "Video.txt's slide_step is dead");
        for spec in &SETTINGS[8..=11] {
            assert_eq!(spec.step(), 0.01, "{}", spec.widget);
        }
        for spec in &SETTINGS[12..=14] {
            assert_eq!(spec.step(), 0.001, "{}", spec.widget);
        }
        for spec in &SETTINGS {
            if spec.control == Control::Check {
                assert_eq!(spec.step(), 0.0, "a checkbox has no step");
            }
        }
    }

    /// Tab membership, pinned per record: 6 Video, 4 Audio, 5 System, 10 Camera.
    #[test]
    fn every_record_belongs_to_the_tab_its_constructor_builds_it_on() {
        let count = |tab: Tab| SETTINGS.iter().filter(|s| s.tab == tab).count();
        assert_eq!(count(Tab::Video), 6);
        assert_eq!(count(Tab::Audio), 4);
        assert_eq!(count(Tab::System), 5);
        assert_eq!(count(Tab::Camera), 10);
        // The two ambiguous rows the recon resolved twice over (sub_47F930 forward, sub_47FED0
        // backward): System/path is mark_path, System/hexgrid is mark_wave_front -- NOT swapped.
        assert_eq!(SETTINGS[3].widget, "path");
        assert_eq!(SETTINGS[3].keys[0], "game.mark_path");
        assert_eq!(SETTINGS[4].widget, "hexgrid");
        assert_eq!(SETTINGS[4].keys[0], "game.mark_wave_front");
        assert_ne!(SETTINGS[3].keys[0], SETTINGS[4].keys[0]);
    }

    // -- 2. Forward formulas, in exact numbers ---------------------------------------------------

    #[test]
    fn the_forward_formulas_are_the_appliers_arithmetic() {
        // gamma, 0x409FC0: p * 3.0
        assert_eq!(to_config(7, 0.5), Setting::Float(1.5));
        assert_eq!(to_config(7, 0.0), Setting::Float(0.0));
        assert_eq!(to_config(7, 1.0), Setting::Float(3.0));
        // shadowquality, 0x40A230: trunc(p * 6.0) -- both ends of the range.
        assert_eq!(to_config(5, 1.0), Setting::Int(6));
        assert_eq!(to_config(5, 0.0), Setting::Int(0));
        assert_eq!(to_config(5, 0.5), Setting::Int(3));
        // camera_speed, 0x409DD0: clamp01(p) * 4.5 + 0.5 -- both ends.
        assert_eq!(to_config(13, 1.0), Setting::Float(5.0));
        assert_eq!(to_config(13, 0.0), Setting::Float(0.5));
        // anispeed, 0x409D70, byte-identical body.
        assert_eq!(to_config(12, 1.0), Setting::Float(5.0));
        assert_eq!(to_config(12, 0.0), Setting::Float(0.5));
        // sensitivity, 0x40A090: p * 6.0 + 0.5 -- and NO clamp, unlike its two neighbours.
        assert_eq!(to_config(14, 1.0), Setting::Float(6.5));
        assert_eq!(to_config(14, 0.0), Setting::Float(0.5));
        // volumes, 0x40A2A0 & co: trunc(p * 100.0)
        assert_eq!(to_config(9, 0.5), Setting::Int(50));
        assert_eq!(to_config(8, 1.0), Setting::Int(100));
        assert_eq!(to_config(11, 0.0), Setting::Int(0));
        // effectsquality, 0x409EC0: the value passes through untouched -- there is no `mulss` in
        // that applier at all.
        assert_eq!(to_config(6, 0.375), Setting::Float(0.375));
        assert_ne!(
            to_config(6, 0.375),
            Setting::Float(0.375 * 3.0),
            "effectsquality has no span factor"
        );
        // checkboxes: an int, never a float.
        assert_eq!(to_config(0, 1.0), Setting::Int(1));
        assert_eq!(to_config(0, 0.0), Setting::Int(0));
        assert_eq!(to_config(24, 1.0), Setting::Int(1));
    }

    /// `anispeed`/`camera_speed` are the ONLY two appliers with their own clamp (`0x409D78`);
    /// `sensitivity` has none, so an out-of-range slider position runs straight out of its band.
    #[test]
    fn only_the_two_speed_appliers_clamp_their_input() {
        assert_eq!(to_config(12, 2.0), Setting::Float(5.0));
        assert_eq!(to_config(12, -1.0), Setting::Float(0.5));
        assert_eq!(to_config(13, 2.0), Setting::Float(5.0));
        assert_eq!(
            to_config(14, 2.0),
            Setting::Float(12.5),
            "sub_4AD680's applier does not clamp"
        );
        assert_ne!(to_config(14, 2.0), Setting::Float(6.5));
    }

    // -- 3. Reverse formulas on the registered defaults -------------------------------------------

    /// Exact `f32` equality, no epsilon: these are the literal products of the constants read out
    /// of the PE, computed the same way the resync functions compute them.
    #[test]
    fn the_reverse_formulas_on_the_registered_defaults() {
        let cfg = SystemConfig::default();
        // gamma: 0.8 * 0.33333334
        assert_eq!(from_config(7, &cfg), 0.26666668);
        // anispeed: (1.5 - 0.5) * 0.22222222 -- i.e. the constant itself.
        assert_eq!(from_config(12, &cfg), 0.22222222);
        assert_eq!(from_config(13, &cfg), 0.22222222);
        // sensitivity: (1.7 - 0.5) * 0.16666667.
        //
        // ⚠️ This is 0.20000002, NOT 0.2 and NOT 0.19999999: 1.7f32 is 1.7000000476837158, so the
        // difference is 1.2000000476837158 and the product overshoots. Pinned exactly, because the
        // overshoot is the whole reason this is computed in f32.
        assert_eq!(from_config(14, &cfg), 0.20000002);
        assert_ne!(from_config(14, &cfg), 0.2);
        // shadowquality: 6 * 0.16666667 lands exactly on 1.0 (the top of the slider).
        assert_eq!(from_config(5, &cfg), 1.0);
        // effectsquality: 1.0, passed through.
        assert_eq!(from_config(6, &cfg), 1.0);
        // volumes: 50 * 0.01 -- exactly 0.5 in f32.
        for rec in 8..=11 {
            assert_eq!(from_config(rec, &cfg), 0.5);
        }
        // every checkbox defaults to 1 in sub_4908A0, so every one comes back as 1.0.
        for rec in [0usize, 1, 2, 3, 4, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24] {
            assert_eq!(from_config(rec, &cfg), 1.0, "record {rec}");
        }
    }

    /// The reverse direction reads the registry through the DEFAULT-aware accessors, so an
    /// explicit file value wins and both zero and non-zero checkbox states come back right.
    #[test]
    fn the_reverse_formulas_follow_the_file_when_it_carries_the_key() {
        let mut cfg = SystemConfig::default();
        cfg.set_int("game.marks_on_walls", 0);
        assert_eq!(from_config(0, &cfg), 0.0);
        cfg.set_int("game.marks_on_walls", 1);
        assert_eq!(from_config(0, &cfg), 1.0);
        cfg.set_float("system.video.gamma", 3.0);
        assert_eq!(
            from_config(7, &cfg),
            1.0,
            "3.0 * 0.33333334 lands exactly on the top of the slider"
        );
        cfg.set_int("system.video.shadowquality", 0);
        assert_eq!(from_config(5, &cfg), 0.0);
        cfg.set_float("system.input.sensitivity", 6.5);
        assert_eq!(from_config(14, &cfg), 1.0);
    }

    // -- 4. ⭐ The shipped volume bug -------------------------------------------------------------

    /// ⛔ **This is the test this module exists to keep honest.** In `f32`, `trunc(n * 0.01f *
    /// 100.0f)` is `n - 1` for exactly 22 of the 101 possible volumes, and `n` for the other 79.
    /// The original therefore cannot store 5, 10, 15 …, and "nudge a volume then Cancel" drops it
    /// by one. Reproduced, not repaired.
    ///
    /// The expected list is not derived from this code: it is the list the recon computed
    /// independently (`recon-options-tabs-widgets.md` §5.2, `recon-options-screen-apply.md` §5.2).
    #[test]
    fn the_volume_round_trip_loses_one_on_exactly_twenty_two_values() {
        const LOSES_ONE: [i64; 22] = [
            5, 10, 15, 20, 23, 27, 30, 40, 43, 46, 49, 53, 54, 59, 60, 67, 73, 80, 86, 92, 98, 99,
        ];
        let mut observed: Vec<i64> = Vec::new();
        for n in 0..=100i64 {
            let mut cfg = SystemConfig::default();
            cfg.set_int("game.sound.ambientvol", n);
            let p = from_config(9, &cfg); // n as f32 * 0.01f32
            let back = to_config(9, p); // trunc(p * 100.0f32)
            let Setting::Int(back) = back else {
                panic!("a volume is an int setting");
            };
            if back == n {
                continue;
            }
            assert_eq!(back, n - 1, "volume {n} came back as {back}, not n or n-1");
            observed.push(n);
        }
        assert_eq!(observed, LOSES_ONE.to_vec());
        assert_eq!(observed.len(), 22);
        // Both sides of one boundary, spelled out: 4 survives, 5 does not.
        assert!(!observed.contains(&4));
        assert!(observed.contains(&5));
        // ⛔ f64 would make the bug vanish -- the exact failure mode this test guards against.
        for n in LOSES_ONE {
            assert_eq!(
                (f64::from(n as i32) * 0.01f64 * 100.0f64) as i64,
                n,
                "at double precision the round trip is exact, which is NOT what the original does"
            );
        }
    }

    /// The two other truncating sliders do NOT have the bug — so the volume test above is pinning a
    /// real asymmetry, not an artifact of how this port truncates.
    #[test]
    fn shadowquality_and_gamma_round_trip_exactly() {
        for n in 0..=6i64 {
            let mut cfg = SystemConfig::default();
            cfg.set_int("system.video.shadowquality", n);
            assert_eq!(to_config(5, from_config(5, &cfg)), Setting::Int(n));
        }
        // gamma at the slider's own 0.025 grid, over its whole 0..3 range.
        for i in 0..=40i32 {
            let p = quantize(i as f32 * 0.025, 0.025);
            let Setting::Float(v) = to_config(7, p) else {
                panic!("gamma is a float setting");
            };
            let mut cfg = SystemConfig::default();
            cfg.set_float("system.video.gamma", v);
            assert_eq!(
                quantize(from_config(7, &cfg), 0.025),
                p,
                "gamma position {i} did not survive the round trip"
            );
        }
    }

    // -- 5. Quantization ---------------------------------------------------------------------------

    /// `sub_4BD980`'s three quirks, each on both sides of its boundary.
    #[test]
    fn quantize_rounds_half_down_ignores_a_non_positive_step_and_clamps_to_the_unit_range() {
        // Exactly .5 of a step rounds DOWN (`comiss; jbe`, i.e. `frac > 0.5`, not `>=`) ...
        assert_eq!(quantize(0.05, 0.1), 0.0);
        // ... and a hair above it rounds up. Both sides of the same boundary.
        assert_eq!(quantize(0.050001, 0.1), 0.1);
        assert_eq!(quantize(0.049999, 0.1), 0.0);
        // A whole step lands on itself; 1.5 steps rounds down again.
        assert_eq!(quantize(0.1, 0.1), 0.1);
        assert_eq!(quantize(0.15, 0.1), 0.1);
        assert_eq!(quantize(0.150001, 0.1), 0.2);

        // step <= 0: `0x4BD995 jbe` leaves the field alone entirely -- the value is NOT clamped,
        // NOT zeroed, NOT snapped. Both a zero and a negative step.
        assert_eq!(quantize(0.37, 0.0), 0.37);
        assert_eq!(quantize(9.5, 0.0), 9.5, "not even the [0,1] clamp runs");
        assert_eq!(quantize(-4.0, -0.1), -4.0);

        // The clamp, both ends.
        assert_eq!(quantize(2.0, 0.1), 1.0);
        assert_eq!(quantize(1.0, 0.1), 1.0);
        assert_eq!(quantize(-1.0, 0.1), 0.0);
        assert_eq!(quantize(0.0, 0.1), 0.0);
        // `if !(x > 0.0)` rather than `if x < 0.0`, so NaN lands on zero instead of propagating.
        assert_eq!(quantize(f32::NAN, 0.1), 0.0);
    }

    /// The shadow slider's 1/6 step gives exactly seven reachable positions, one per config value.
    #[test]
    fn the_shadow_step_yields_seven_positions() {
        let mut seen: Vec<i64> = (0..=100)
            .map(|i| {
                let Setting::Int(v) = to_config(5, quantize(i as f32 / 100.0, SHADOW_STEP)) else {
                    panic!("shadowquality is an int setting");
                };
                v
            })
            .collect();
        seen.dedup();
        assert_eq!(seen, vec![0, 1, 2, 3, 4, 5, 6]);
    }

    // -- 6/7/8/9/10. The wrapper -------------------------------------------------------------------

    #[test]
    fn apply_writes_only_the_dirty_records_and_then_clears_every_flag() {
        let mut cfg = SystemConfig::default();
        let mut wrapper = OptionsWrapper::new();

        wrapper.set(0, 0.0, &mut cfg); // marks: checkbox off
        wrapper.set(12, 1.0, &mut cfg); // anima: top of the slider
        assert!(wrapper.is_dirty(0) && wrapper.is_dirty(12));
        assert!(!wrapper.is_dirty(1));
        // Neither is immediate, so nothing has reached the registry yet.
        assert_eq!(cfg.get_str("game.marks_on_walls"), None);
        assert_eq!(cfg.get_str("game.anispeed"), None);

        wrapper.apply(&mut cfg);
        assert_eq!(cfg.get_str("game.marks_on_walls"), Some("0"));
        assert_eq!(cfg.float("game.anispeed"), 5.0); // clamp01(1.0) * 4.5 + 0.5
                                                     // ⛔ The untouched neighbour must be ABSENT, not merely equal to its default: that is what
                                                     // proves `Apply` walks the dirty flag rather than writing all 25 records.
        assert_eq!(
            cfg.get_str("game.dynamic_lights"),
            None,
            "record 1 was never touched, so no slot ran for it"
        );
        assert!(!wrapper.is_dirty(0) && !wrapper.is_dirty(12));

        // A second Apply must be a no-op: the flags are down, so a value someone else put in the
        // registry meanwhile survives untouched.
        cfg.set_int("game.marks_on_walls", 1);
        cfg.set_float("game.anispeed", 2.75);
        wrapper.apply(&mut cfg);
        assert_eq!(cfg.get_str("game.marks_on_walls"), Some("1"));
        assert_eq!(cfg.float("game.anispeed"), 2.75);
    }

    /// The five ⚡ records reach the registry the instant the widget moves; the other 20 wait for
    /// `ok`. Both sides, on the pair that differs only by that flag: gamma vs voices.
    #[test]
    fn only_the_immediate_records_reach_the_registry_before_apply() {
        let mut cfg = SystemConfig::default();
        let mut wrapper = OptionsWrapper::new();

        wrapper.set(7, 1.0, &mut cfg); // gamma, immediate
        assert_eq!(
            cfg.float("system.video.gamma"),
            3.0,
            "sub_480740 writes the registry and calls sub_4ACDA0 on the spot"
        );

        wrapper.set(8, 1.0, &mut cfg); // voices, NOT immediate
        assert_eq!(
            cfg.get_str("game.sound.voicesvol"),
            None,
            "sub_481180 is three instructions: newValue and dirtyNew, nothing else"
        );
        assert!(wrapper.is_dirty(8));

        wrapper.apply(&mut cfg);
        assert_eq!(cfg.int("game.sound.voicesvol"), 100);
    }

    /// `Revert` restores the value the screen was ENTERED with, not the intermediate one — the
    /// backup is taken once, on the first move. ⚠️ That guard is this port's inference; see
    /// [`OptionsWrapper::set`].
    #[test]
    fn revert_restores_the_original_value_after_two_moves_and_ignores_untouched_records() {
        let mut cfg = SystemConfig::default();
        let mut wrapper = OptionsWrapper::new();
        // Enter the screen with gamma at its registered default, 0.8.
        assert_eq!(cfg.float("system.video.gamma"), 0.8);

        wrapper.set(7, 1.0, &mut cfg); // -> 3.0
        assert_eq!(cfg.float("system.video.gamma"), 3.0);
        wrapper.set(7, 0.5, &mut cfg); // -> 1.5, the intermediate value
        assert_eq!(cfg.float("system.video.gamma"), 1.5);

        // A checkbox that was also touched: it has no backup, so Revert must not write it at all.
        wrapper.set(0, 0.0, &mut cfg);

        wrapper.revert(&mut cfg);
        // ⛔ 0.8 * 0.33333334f = 0.26666668 goes into the backup, and 0.26666668 * 3.0f comes back
        // as 0.8000001, NOT 0.8. Gamma has its own (much milder) version of the volume bug: the
        // backup is stored raw, un-quantized, so the f32 round trip drifts by one ulp-ish step.
        // Pinned exactly rather than with a tolerance -- an "almost 0.8" assert would hide it.
        assert_eq!(cfg.float("system.video.gamma"), 0.8000001);
        assert_ne!(cfg.float("system.video.gamma"), 0.8);
        assert_ne!(cfg.float("system.video.gamma"), 1.5, "not the intermediate");
        assert_eq!(
            cfg.get_str("game.marks_on_walls"),
            None,
            "a checkbox never sets dirtyOld, so Revert has nothing to undo for it"
        );
        assert!(!wrapper.is_dirty(0) && !wrapper.is_dirty(7));
    }

    /// ⛔ The shipped `cancel` bug, end to end: nudge a volume, cancel, and the volume comes back
    /// one lower than it started. 50 is one of the 22 unlucky values' neighbours — 50 itself
    /// survives, so this uses 60, which does not.
    #[test]
    fn cancelling_a_volume_nudge_leaves_it_one_lower() {
        let mut cfg = SystemConfig::default();
        cfg.set_int("game.sound.musicvol", 60);
        let mut wrapper = OptionsWrapper::new();

        wrapper.set(11, 0.9, &mut cfg);
        assert_eq!(cfg.int("game.sound.musicvol"), 90);
        wrapper.revert(&mut cfg);
        assert_eq!(
            cfg.int("game.sound.musicvol"),
            59,
            "trunc(60 * 0.01f * 100.0f) == 59 -- reproduced deliberately"
        );

        // And a volume outside the unlucky list survives the same trip intact.
        let mut cfg = SystemConfig::default();
        cfg.set_int("game.sound.musicvol", 61);
        let mut wrapper = OptionsWrapper::new();
        wrapper.set(11, 0.9, &mut cfg);
        wrapper.revert(&mut cfg);
        assert_eq!(cfg.int("game.sound.musicvol"), 61);
    }

    /// Rec 4 is the one record that writes more than one key: `0x40A000` pushes the same byte to
    /// `game.mark_wave_front`, `game.mark_exit_zone` and `game.mark_lands`.
    #[test]
    fn the_hexgrid_checkbox_writes_three_keys_and_leaves_mark_path_alone() {
        let mut cfg = SystemConfig::default();
        let mut wrapper = OptionsWrapper::new();
        wrapper.set(4, 0.0, &mut cfg);
        wrapper.apply(&mut cfg);

        assert_eq!(cfg.get_str("game.mark_wave_front"), Some("0"));
        assert_eq!(cfg.get_str("game.mark_exit_zone"), Some("0"));
        assert_eq!(cfg.get_str("game.mark_lands"), Some("0"));
        assert_ne!(
            cfg.get_str("game.mark_path"),
            Some("0"),
            "rec 3 is a separate record and was never touched"
        );
        assert_eq!(cfg.get_str("game.mark_path"), None);

        // Read-back looks at the FIRST key only, so a file where the three disagree shows the
        // wave-front one.
        cfg.set_int("game.mark_exit_zone", 1);
        assert_eq!(from_config(4, &cfg), 0.0);
    }

    #[test]
    fn apply_walks_the_records_in_the_binarys_own_order() {
        assert_eq!(
            APPLY_ORDER,
            [
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 20, 16, 21, 17, 22, 18, 23,
                19, 24
            ]
        );
        // ... and it is a permutation of 0..25, so no record is applied twice or skipped.
        let mut sorted = APPLY_ORDER;
        sorted.sort_unstable();
        assert_eq!(sorted, std::array::from_fn::<usize, 25, _>(|i| i));
        // The tail is NOT ascending -- that is the whole point of pinning it.
        assert_ne!(APPLY_ORDER[16], 16);
        assert_eq!(APPLY_ORDER[16], 20);
    }

    /// A record's staged value is in SLIDER units, even for a checkbox: `value(rec)` never returns
    /// the `0`/`1` that lands in the config, only the `0.0`/`1.0` the record holds.
    #[test]
    fn a_record_stages_slider_units_not_config_units() {
        let mut cfg = SystemConfig::default();
        let mut wrapper = OptionsWrapper::new();
        wrapper.set(14, 1.0, &mut cfg); // sensitivity
        assert_eq!(wrapper.value(14), 1.0);
        assert_eq!(
            cfg.float("system.input.sensitivity"),
            6.5,
            "the registry gets the converted value"
        );
        wrapper.set(5, 1.0, &mut cfg); // shadows
        assert_eq!(wrapper.value(5), 1.0);
        assert_ne!(wrapper.value(5), 6.0);
        wrapper.set(0, 1.0, &mut cfg); // a checkbox
        assert_eq!(wrapper.value(0), 1.0);
    }

    /// `set` quantizes with the record's own step before staging, so a value off the grid is
    /// snapped exactly as the widget would snap it.
    #[test]
    fn set_quantizes_with_the_records_own_step() {
        let mut cfg = SystemConfig::default();
        let mut wrapper = OptionsWrapper::new();
        // shadows: step 1/6, so 0.3 snaps to 2/6.
        wrapper.set(5, 0.3, &mut cfg);
        assert_eq!(wrapper.value(5), quantize(0.3, SHADOW_STEP));
        assert_eq!(to_config(5, wrapper.value(5)), Setting::Int(2));
        // gamma: step 0.025, so 0.51 snaps to 0.5.
        wrapper.set(7, 0.51, &mut cfg);
        assert_eq!(wrapper.value(7), 0.5);
        assert_eq!(cfg.float("system.video.gamma"), 1.5);
    }

    /// A fresh wrapper is entirely clean, and `Default` is `new`.
    #[test]
    fn a_fresh_wrapper_is_clean() {
        let wrapper = OptionsWrapper::default();
        for rec in 0..25 {
            assert!(!wrapper.is_dirty(rec));
            assert_eq!(wrapper.value(rec), 0.0);
        }
        let mut cfg = SystemConfig::default();
        let mut wrapper = wrapper;
        wrapper.apply(&mut cfg);
        wrapper.revert(&mut cfg);
        assert!(
            String::from_utf8(cfg.serialize())
                .unwrap()
                .contains("game.anispeed \"1.500000\""),
            "neither pass wrote anything, so every key is still at its registered default"
        );
    }
}
