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

/// **The whole table, all 25 rows, spelled out as literal data.** Nothing else in this module
/// pins the `rec → (tab, widget, keys)` binding: counts, permutation checks and per-record spot
/// checks all survive a swap of two rows. And this binding is exactly what the options screen
/// resolves widget names through, so a silent permutation would wire the wrong slider to the
/// wrong setting with every other test still green.
///
/// Three mutations this is here to kill, each one confirmed to pass the rest of the suite:
/// swapping the keys of rec 16 and rec 17 (`neutral_related.move` ↔ `friend_related.move`),
/// renaming rec 6's widget from `effects` to anything else, and swapping the tabs of rec 5 and
/// rec 8 (which leaves the 6/4/5/10 per-tab counts intact).
///
/// The expected data is transcribed from `docs/audit/recon-options-tabs-widgets.md` §1, not
/// read back out of [`SETTINGS`].
#[test]
fn every_one_of_the_twenty_five_rows_is_the_row_the_recon_says_it_is() {
    use Tab::{Audio, Camera, System, Video};
    #[rustfmt::skip]
    const EXPECTED: [(usize, Tab, &str, &[&str]); 25] = [
        (0,  Video,  "marks",             &["game.marks_on_walls"]),
        (1,  Video,  "lights",            &["game.dynamic_lights"]),
        (2,  Video,  "environment",       &["game.environment"]),
        (3,  System, "path",              &["game.mark_path"]),
        (4,  System, "hexgrid",           &["game.mark_wave_front", "game.mark_exit_zone", "game.mark_lands"]),
        (5,  Video,  "shadows",           &["system.video.shadowquality"]),
        (6,  Video,  "effects",           &["system.video.effectsquality"]),
        (7,  Video,  "gamma",             &["system.video.gamma"]),
        (8,  Audio,  "voices",            &["game.sound.voicesvol"]),
        (9,  Audio,  "ambient",           &["game.sound.ambientvol"]),
        (10, Audio,  "effects",           &["game.sound.effectsvol"]),
        (11, Audio,  "music",             &["game.sound.musicvol"]),
        (12, System, "anima",             &["game.anispeed"]),
        (13, System, "camera",            &["game.camera_speed"]),
        (14, System, "mouse",             &["system.input.sensitivity"]),
        (15, Camera, "enemy_movement",    &["game.hidden_movement.enemy_related.move"]),
        (16, Camera, "neutral_movement",  &["game.hidden_movement.neutral_related.move"]),
        (17, Camera, "ally_movement",     &["game.hidden_movement.friend_related.move"]),
        (18, Camera, "civilian_movement", &["game.hidden_movement.civilian_humans_traders.move"]),
        (19, Camera, "vehicle_movement",  &["game.hidden_movement.civilian_vehicles.move"]),
        (20, Camera, "enemy_fire",        &["game.hidden_movement.enemy_related.shoot"]),
        (21, Camera, "neutral_fire",      &["game.hidden_movement.neutral_related.shoot"]),
        (22, Camera, "ally_fire",         &["game.hidden_movement.friend_related.shoot"]),
        (23, Camera, "civilian_fire",     &["game.hidden_movement.civilian_humans_traders.shoot"]),
        (24, Camera, "vehicle_fire",      &["game.hidden_movement.civilian_vehicles.shoot"]),
    ];
    for (rec, tab, widget, keys) in EXPECTED {
        let spec = &SETTINGS[rec];
        assert_eq!(spec.rec, rec);
        assert_eq!(spec.tab, tab, "record {rec} ({widget}) is on the wrong tab");
        assert_eq!(
            spec.widget, widget,
            "record {rec} has the wrong widget name"
        );
        assert_eq!(
            spec.keys, keys,
            "record {rec} ({widget}) writes the wrong keys"
        );
    }
    // A widget name is unique only WITHIN a tab: `effects` is both Video rec 6 and Audio rec 10,
    // which is exactly the sort of collision a screen looking widgets up by name can trip over.
    let mut named: Vec<(Tab, &str)> = SETTINGS.iter().map(|s| (s.tab, s.widget)).collect();
    let before = named.len();
    named.sort_unstable_by_key(|(tab, widget)| (format!("{tab:?}"), *widget));
    named.dedup();
    assert_eq!(before, named.len(), "two records share a tab AND a name");
    assert_eq!(SETTINGS[6].widget, SETTINGS[10].widget);
    assert_ne!(SETTINGS[6].tab, SETTINGS[10].tab);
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

// 4. The shipped volume bug -------------------------------------------------------------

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
    // ⛔ What `f64` actually does, measured rather than assumed: it does NOT make the bug go
    // away, it MOVES it. All 22 f32 casualties survive the double-precision round trip ...
    for n in LOSES_ONE {
        assert_eq!(
            (f64::from(n as i32) * 0.01f64 * 100.0f64) as i64,
            n,
            "volume {n} is an f32-only casualty"
        );
    }
    // ... and two entirely different values start losing one instead: 29 and 58, both of which
    // are intact in f32. So a widened port would disagree with the original on 24 volumes, in
    // both directions -- not on none.
    let f64_casualties: Vec<i64> = (0..=100i64)
        .filter(|&n| (f64::from(n as i32) * 0.01f64 * 100.0f64) as i64 != n)
        .collect();
    assert_eq!(f64_casualties, vec![29, 58]);
    assert!(!observed.contains(&29) && !observed.contains(&58));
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

    wrapper.set(0, 0.0, &cfg); // marks: checkbox off
    wrapper.set(12, 1.0, &cfg); // anima: top of the slider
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

/// ⛔ **No setter writes the registry — not even an ⚡ one.** `sub_480740`'s callees are
/// `sub_48F3F0` (read) and `sub_4ACDA0` (the gamma ramp); neither `sub_48FC80` nor `sub_48FFC0`
/// appears in any of the five. What ⚡ buys is an engine effect and a backup — nothing else. The
/// engine effect is now real for gamma ([`poke_engine`]); this test still measures the registry
/// side, which must stay untouched.
///
/// So the whole difference between gamma (⚡) and voices (not ⚡) is visible only through
/// `revert`, and that is what this pins on both sides.
#[test]
fn no_setter_writes_the_registry_and_only_the_immediate_ones_take_a_backup() {
    let mut cfg = SystemConfig::default();
    let mut wrapper = OptionsWrapper::new();

    wrapper.set(7, 1.0, &cfg); // gamma: ⚡
    wrapper.set(8, 1.0, &cfg); // voices: not ⚡
    assert_eq!(
        cfg.get_str("system.video.gamma"),
        None,
        "sub_480740 reads the registry and pokes the engine; it does not write"
    );
    assert_eq!(cfg.get_str("game.sound.voicesvol"), None);
    assert!(wrapper.is_dirty(7) && wrapper.is_dirty(8));

    // Reverting proves which of the two took a backup: gamma gets written back, voices is not
    // touched at all because its dirtyOld was never raised.
    let mut reverted = wrapper.clone();
    reverted.revert(&mut cfg);
    assert_eq!(cfg.float("system.video.gamma"), 0.8000001);
    assert_eq!(
        cfg.get_str("game.sound.voicesvol"),
        None,
        "record 8 has no backup, so Revert skips it"
    );

    // And `ok` writes both, because both are dirtyNew.
    let mut cfg = SystemConfig::default();
    wrapper.apply(&mut cfg);
    assert_eq!(cfg.float("system.video.gamma"), 3.0);
    assert_eq!(cfg.int("game.sound.voicesvol"), 100);
}

/// ⛔ The observable consequence of the setter not writing the registry: leaving the screen by
/// any route that is neither `ok` nor `cancel` — `back`, `exit`, or a crash — persists the value
/// the screen was ENTERED with. A port whose setter wrote the registry would save the dragged
/// value instead, and `Shell::~Shell`'s flush would make the difference permanent.
#[test]
fn leaving_without_ok_or_cancel_persists_the_value_the_screen_was_entered_with() {
    // ⛔ Not `mut`, and that is the point: nothing on this path can write the registry, and the
    // compiler says so.
    let cfg = SystemConfig::default();
    let mut wrapper = OptionsWrapper::new();
    wrapper.set(7, 1.0, &cfg); // drag gamma to the top ...
    wrapper.set(11, 0.9, &cfg); // ... and music up to 90
                                // ... then walk away: no apply, no revert, just the shutdown flush.
    let text = String::from_utf8(cfg.serialize()).unwrap();
    assert!(
        text.contains("system.video.gamma \"0.800000\""),
        "the file must carry the OLD gamma, got: {text}"
    );
    assert!(text.contains("game.sound.musicvol \"50\""));
    assert!(!text.contains("system.video.gamma \"3.000000\""));
}

/// `Revert` restores the value the screen was ENTERED with, not the intermediate one — and it
/// does so **without any first-drag guard**, because the setter never moves the registry the
/// backup is read from. Dragging twice re-reads the same untouched `0.8`, so the second backup
/// equals the first; that is why `mov word ptr [esi+off], 0x101` is unconditional in all five ⚡
/// setters. This test is what keeps that reasoning honest: it drags twice on purpose.
#[test]
fn revert_restores_the_original_value_after_two_moves_and_ignores_untouched_records() {
    let mut cfg = SystemConfig::default();
    let mut wrapper = OptionsWrapper::new();
    // Enter the screen with gamma at its registered default, 0.8.
    assert_eq!(cfg.float("system.video.gamma"), 0.8);

    wrapper.set(7, 1.0, &cfg); // stage 3.0 ...
    wrapper.set(7, 0.5, &cfg); // ... then 1.5, the intermediate value
    assert_eq!(
        cfg.get_str("system.video.gamma"),
        None,
        "neither drag wrote the registry"
    );
    assert_eq!(wrapper.value(7), 0.5);

    // A checkbox that was also touched: it has no backup, so Revert must not write it at all.
    wrapper.set(0, 0.0, &cfg);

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
/// one lower than it started. 60 is one of the 22 unlucky values; 61 is not, and gets the same
/// treatment intact — both sides of the same boundary.
///
/// ⚠️ Note WHERE the unit is lost, now that the setter is known not to write the registry: not
/// on the way in — the registry still says 60 while the slider is being dragged — but inside
/// `Revert`, which feeds the backup `60 * 0.01f` to the applier's `trunc(p * 100.0f)`.
#[test]
fn cancelling_a_volume_nudge_leaves_it_one_lower() {
    let mut cfg = SystemConfig::default();
    cfg.set_int("game.sound.musicvol", 60);
    let mut wrapper = OptionsWrapper::new();

    wrapper.set(11, 0.9, &cfg);
    assert_eq!(
        cfg.int("game.sound.musicvol"),
        60,
        "the drag reaches the engine, not the registry"
    );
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
    wrapper.set(11, 0.9, &cfg);
    wrapper.revert(&mut cfg);
    assert_eq!(cfg.int("game.sound.musicvol"), 61);
}

/// ⛔ `clear_flags` must clear **`dirtyOld` too**, not just `dirtyNew`. The original does it in
/// one 16-bit store per record (`*(WORD*)(rec + 12) = 0`), so the two cannot come apart there;
/// in Rust they can, and the mutation "clear only `dirtyNew`" is otherwise invisible.
///
/// The sequence that exposes it: drag an ⚡ slider, press `ok`, then press `cancel`. Correct
/// behaviour is that `cancel` does nothing at all — `ok` consumed the backup along with
/// everything else. A wrapper that kept `dirtyOld` would push the now-stale pre-`ok` gamma back
/// into the registry, silently undoing the `ok` the user just pressed.
#[test]
fn apply_clears_the_backup_flag_too_so_a_later_cancel_cannot_undo_it() {
    let mut cfg = SystemConfig::default();
    let mut wrapper = OptionsWrapper::new();

    wrapper.set(7, 1.0, &cfg); // gamma -> top, backup = 0.8 in slider units
    wrapper.apply(&mut cfg);
    assert_eq!(cfg.float("system.video.gamma"), 3.0);

    wrapper.revert(&mut cfg);
    assert_eq!(
        cfg.float("system.video.gamma"),
        3.0,
        "Apply cleared dirtyOld, so this Revert had nothing to do"
    );
    assert_ne!(
        cfg.float("system.video.gamma"),
        0.8000001,
        "a stale backup must not resurrect the pre-Apply value"
    );

    // Mirror image: Revert clears dirtyNew as well, so a later Apply cannot re-apply the
    // cancelled value.
    let mut cfg = SystemConfig::default();
    let mut wrapper = OptionsWrapper::new();
    wrapper.set(7, 1.0, &cfg);
    wrapper.revert(&mut cfg);
    assert_eq!(cfg.float("system.video.gamma"), 0.8000001);
    wrapper.apply(&mut cfg);
    assert_eq!(
        cfg.float("system.video.gamma"),
        0.8000001,
        "Revert cleared dirtyNew, so this Apply had nothing to do"
    );
    assert_ne!(cfg.float("system.video.gamma"), 3.0);
}

/// Rec 4 is the one record that writes more than one key: `0x40A000` pushes the same byte to
/// `game.mark_wave_front`, `game.mark_exit_zone` and `game.mark_lands`.
#[test]
fn the_hexgrid_checkbox_writes_three_keys_and_leaves_mark_path_alone() {
    let mut cfg = SystemConfig::default();
    let mut wrapper = OptionsWrapper::new();
    wrapper.set(4, 0.0, &cfg);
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
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 20, 16, 21, 17, 22, 18, 23, 19,
            24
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
    wrapper.set(14, 1.0, &cfg); // sensitivity
    assert_eq!(wrapper.value(14), 1.0);
    wrapper.apply(&mut cfg);
    assert_eq!(
        cfg.float("system.input.sensitivity"),
        6.5,
        "the registry gets the converted value, and only on Apply"
    );
    assert_eq!(
        wrapper.value(14),
        1.0,
        "the record still holds slider units"
    );
    wrapper.set(5, 1.0, &cfg); // shadows
    assert_eq!(wrapper.value(5), 1.0);
    assert_ne!(wrapper.value(5), 6.0);
    wrapper.set(0, 1.0, &cfg); // a checkbox
    assert_eq!(wrapper.value(0), 1.0);
}

/// `set` quantizes with the record's own step before staging, so a value off the grid is
/// snapped exactly as the widget would snap it.
#[test]
fn set_quantizes_with_the_records_own_step() {
    let mut cfg = SystemConfig::default();
    let mut wrapper = OptionsWrapper::new();
    // shadows: step 1/6, so 0.3 snaps to 2/6.
    wrapper.set(5, 0.3, &cfg);
    assert_eq!(wrapper.value(5), quantize(0.3, SHADOW_STEP));
    assert_eq!(to_config(5, wrapper.value(5)), Setting::Int(2));
    // gamma: step 0.025, so 0.51 snaps to 0.5.
    wrapper.set(7, 0.51, &cfg);
    assert_eq!(wrapper.value(7), 0.5);
    wrapper.apply(&mut cfg);
    assert_eq!(cfg.float("system.video.gamma"), 1.5);
}

// 6. ползунок громкости доезжает до mixer'а, пока звук играет ---------------
//
// Оригинал применяет громкости к ДВИЖКУ сразу: немедленные сеттеры зовут
// `sub_40CD30`/`sub_40CD60`/`sub_40CF50` прямо при перетаскивании (ambient→гр. 5,
// effects→гр. 3, music→гр. 1), voices добирается на ok/cancel (`sub_40A2A0`→гр. 2),
// и старт уровня `sub_402650` применяет все четыре из реестра. Групповые номера
// подтверждены дизассемблером — `recon/annotations/kdgame-kdr126.jsonl`.
// Эти три теста мерят ЗВУК, а не факт вызова: голос звучит в блоке захвата —
// ползунок обязан его приглушить, пока он играет.

/// Аудио-риг: временный каталог с зацикленным тоном постоянной амплитуды, живой
/// `Sound` на `CaptureBackend`. Тон — DC-константа: блок захвата имеет постоянный
/// пик, и «половина ползунка = ровно половина амплитуды» измеряется без оговорок.
fn audio_rig(script: &str) -> (std::path::PathBuf, muffle::CaptureHandle) {
    let dir = std::env::temp_dir().join(format!(
        "kdgame-options-audio-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos()
    ));
    std::fs::create_dir_all(dir.join("sounds")).unwrap();
    std::fs::write(
        dir.join("sounds").join("tone.wav"),
        muffle::testutil::wav_i16(44100, 2, &vec![9000i16; 44100 * 2]),
    )
    .unwrap();
    let format = muffle::pcm::AudioFormat {
        rate: 44100,
        channels: 2,
    };
    let (backend, capture) = muffle::CaptureBackend::new(format);
    muffle::Sound::init(
        Box::new(backend),
        std::sync::Arc::new(muffle::DirSource::new(&dir)),
    )
    .expect("audio engine starts");
    muffle::Sound::with(|s| s.load_script(script))
        .unwrap()
        .expect("script parses");
    (dir, capture)
}

/// Шов решения: громкость группы, отданная mixer'у (`None` = звук не поднят — NaN).
fn applied_group_gain(group: usize) -> f32 {
    muffle::Sound::with(|s| s.group_volume(group)).unwrap_or(f32::NAN)
}

fn block_peak(capture: &muffle::CaptureHandle) -> f32 {
    capture
        .render_block(2048)
        .iter()
        .fold(0.0f32, |acc, &s| acc.max(s.abs()))
}

/// Крутить блоки, пока источник не станет слышен (потоковому декоду нужно время).
fn wait_audible(capture: &muffle::CaptureHandle) -> f32 {
    for _ in 0..400 {
        let peak = block_peak(capture);
        if peak > 0.05 {
            return peak;
        }
    }
    panic!("the sound never became audible");
}

/// Слово владельца: «настройка громкости эффектов должна влиять на эффекты». Прямо
/// при перетаскивании, до всякого `ok` — так у оригинала (`sub_480660` → `sub_40CD60`).
#[test]
fn dragging_the_effects_slider_responds_while_the_sound_plays() {
    let _lock = crate::test_support::audio_singleton();
    let (dir, capture) = audio_rig("effect beep { repeat; no3D; file \"sounds/tone.wav\"; }");
    muffle::Sound::with(|s| s.emit_sound("beep", 1.0));
    let audible = wait_audible(&capture);
    assert!(
        applied_group_gain(3) == 1.0,
        "до ползунка группа эффектов в умолчании"
    );

    let cfg = SystemConfig::default();
    let mut wrapper = OptionsWrapper::new();
    wrapper.set(10, 0.0, &cfg); // rec 10 = «effects», мгновенный
    assert_eq!(
        applied_group_gain(3),
        0.0,
        "перетаскивание обязано отдать mixer'у ноль группы 3 немедленно"
    );
    for _ in 0..8 {
        let peak = block_peak(&capture);
        assert!(
            peak < 1e-4,
            "ползунок эффектов в нуле обязан замолчать микс сразу, пик {peak}"
        );
    }
    // И полпозиции — ровно 0.5 (≙ `vol*0.01` против ползунка 50): шов решения.
    wrapper.set(10, 0.5, &cfg);
    assert_eq!(applied_group_gain(3), 0.5);
    let _ = audible;
    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ползунок музыки управляет и меню-темой, и level-темой: обе — группа 1
/// (`sub_40CF50`), перетаскивание применяется немедленно (`sub_480C50`).
#[test]
fn dragging_the_music_slider_responds_while_the_theme_plays() {
    let _lock = crate::test_support::audio_singleton();
    let (dir, capture) = audio_rig("theme MAINMENU { repeat; file \"sounds/tone.wav\"; }");
    muffle::Sound::with(|s| {
        assert!(s.play_theme("MAINMENU"), "тема из рига обязана завестись");
    });
    wait_audible(&capture);

    let cfg = SystemConfig::default();
    let mut wrapper = OptionsWrapper::new();
    wrapper.set(11, 0.0, &cfg); // rec 11 = «music», мгновенный
    assert_eq!(
        applied_group_gain(1),
        0.0,
        "перетаскивание обязано отдать mixer'у ноль группы 1 немедленно"
    );
    for _ in 0..8 {
        let peak = block_peak(&capture);
        assert!(
            peak < 1e-4,
            "ползунок музыки в нуле обязан замолчать тему сразу, пик {peak}"
        );
    }
    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Таблица «запись → группа `ISound +40`», номера подтверждены
/// дизассемблером (`recon/annotations/kdgame-kdr126.jsonl`): voices→2, ambient→5,
/// effects→3, music→1; все остальные записи — `None`. Перечислением, не диапазоном.
#[test]
fn the_four_volume_records_map_to_the_groups_the_engine_uses() {
    assert_eq!(volume_group(8), Some(2), "voices: sub_40A2A0 → sub_40CF20");
    assert_eq!(volume_group(9), Some(5), "ambient: sub_409D30 → sub_40CD30");
    assert_eq!(
        volume_group(10),
        Some(3),
        "effects: sub_409EF0 → sub_40CD60"
    );
    assert_eq!(volume_group(11), Some(1), "music: sub_40A0E0 → sub_40CF50");
    for rec in (0..25).filter(|rec| !(8..=11).contains(rec)) {
        assert_eq!(volume_group(rec), None, "rec {rec} — не громкость");
    }
}

/// `voices` — НЕ мгновенный: перетаскивание движок не трогает, `ok` применяет
/// (`sub_40A2A0` → `sub_40CF20`, группа 2). Обе половины ассиметрии — в одном тесте.
#[test]
fn ok_applies_the_voices_slider_to_the_speech_group() {
    let _lock = crate::test_support::audio_singleton();
    let (dir, capture) = audio_rig("speech guy { repeat; no3D; file \"sounds/tone.wav\"; }");
    muffle::Sound::with(|s| s.emit_sound("guy", 1.0));
    wait_audible(&capture);

    let mut cfg = SystemConfig::default();
    let mut wrapper = OptionsWrapper::new();
    wrapper.set(8, 0.0, &cfg); // rec 8 = «voices», НЕ мгновенный
    assert_eq!(
        applied_group_gain(2),
        1.0,
        "перетаскивание voices движок не трогает — так в оригинале"
    );
    assert!(
        block_peak(&capture) > 0.05,
        "голос продолжает звучать до ok"
    );
    wrapper.apply(&mut cfg);
    assert_eq!(
        applied_group_gain(2),
        0.0,
        "ok обязан применить voices к группе 2"
    );
    for _ in 0..8 {
        let peak = block_peak(&capture);
        assert!(
            peak < 1e-4,
            "ok обязан применить voices к группе 2, пик {peak}"
        );
    }
    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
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
