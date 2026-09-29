//! M6.4: how likely a shot is to land -- `sub_527930`, the original's shot-accuracy calculation.
//!
//! # The function this reproduces was mis-filed until 2026-08-05
//!
//! `sub_527930` was on record in this project as "one of the seven readers of the stance field",
//! surveyed when stances were done. It is in fact the WHOLE accuracy calculation; the stance read
//! is one of its modifier branches (recon note `0x527930`). Every constant it uses comes from
//! `Scripts/pol/unit_inv.txt` and is already typed on [`UnitInv`].
//!
//! # The data comment and the code DISAGREE -- this follows the code
//!
//! `unit_inv.txt`'s own third column documents the formula, and this port very nearly took it at
//! face value. It is wrong, in one bracket:
//!
//! ```text
//! comment:  ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP) * (AWV - weapon_accuracy/AWF)
//! code:     ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP  *  (AWV - weapon_accuracy/AWF))
//! ```
//!
//! Read the registers (`0x527BB4`..`0x527BD1`): `xmm0` becomes `AAF*fall_off*(dist*ADF)^ADP`, then
//! `xmm0 *= (AWV - weapon_accuracy/AWF)`, and only THEN is `xmm1` reloaded from `[ebp+0x10]` -- which
//! holds `AUF*unit_accuracy`, stored back at `0x527B89` -- and the product subtracted from it, before
//! a single `ACF` multiply. Nothing multiplies the bracket a second time.
//!
//! The difference is not cosmetic. At the shipped `basic_accuracy` of `70` the weapon term is
//! `1.01 - 0.70 = 0.31`, so the comment's reading would scale the SHOOTER'S OWN accuracy down to
//! under a third as well. What the code means instead is that a more accurate weapon **damps the
//! range penalty** -- it never touches the marksman's own contribution.
//!
//! # Hex-Rays lied here too (the fifth time on this binary)
//!
//! The decompiler prints the power call as `powf(a2, v32[0])`, attributing the exponent to a reused
//! stack slot. The disassembly loads it straight from the `accuracy_distance_power` global one
//! instruction before the call. A port written from the pseudocode would have raised distance to
//! whatever junk that slot held, and the error would have been invisible -- wrong accuracy at every
//! range, with no crash to point at it.
//!
//! # The cone gate -- no longer a guess, MEASURED
//!
//! `accuracy_min_scatter`/`accuracy_max_scatter` are NOT percentages. They are compared against a
//! **cone radius**: the weapon's own spread angle, in degrees, at `[info+0x98]`, turned into a
//! radius at the target's range by
//!
//! ```text
//! cone_radius = distance_2d * tan(angle * pi / 180)
//! ```
//!
//! (`0x527985`..`0x52799D`: the angle is multiplied by `1/180` at VA `0x68A240` and by `pi` at VA
//! `0x684A00`, then handed to `__libm_sse2_tanf` -- an import resolved through the IAT, not a
//! function of this binary.) [`cone_radius`] is that.
//!
//! What the two thresholds then do was, until now, a plausible retelling this module refused to
//! implement. It has since been **executed**: the emulator oracle runs the original's own bytes over
//! a grid of angles and ranges (`crates/kdgame/oracle/EMULATOR-ORACLE.md`,
//! `oracle/gold/shot_cone_gate.tsv`). The retelling was right in shape, and the whole tail is now
//! known -- [`shot_accuracy`]:
//!
//! * `cone_radius < min_scatter` -- the target is well inside the cone: **`100`, immediately**. The
//!   original does not even compute the formula (it returns at `0x5279F7`).
//! * `cone_radius < max_scatter` -- the formula is evaluated NOT at the target's real range but at
//!   [`aim_range_after_cone`], and the result is blended toward `100`:
//!   `clamped + (100 - clamped) * (1 - (cone_radius - min) / (max - min))`. At the inner threshold
//!   that is `100`, at the outer one it is the formula exactly.
//! * otherwise -- the formula at the real range, clamped.
//!
//! # ⭐ п.26 аудита 28.09: откуда берутся пороги гаранта (и почему НЕ 0.2/0.45)
//!
//! Сверка пункт-в-пункт (режимы ÷2.0/÷2.5, сидя ×1.25, конусная метрика, рампа) сошлась
//! на всех четырёх пунктах, а «расхождение 0.2/0.45 vs 0.3/0.6» разрешается в пользу
//! ФАЙЛА, и вот доказательства:
//!
//! * `.data`-инициализаторы в образе: `0x703F40 = 0x0.2` (`cd cc 4c 3e`),
//!   `0x703F44 = 0x0.45` (`66 66 e6 3e`) — прочитано из PE напрямую [ДИЗ]. Это
//!   ДО-ЗАГРУЗОЧНЫЕ значения.
//! * загрузчик конфига `sub_531020` ПЕРЕЗАПИСЫВАЕТ оба глобала из `unit_inv.txt`
//!   (`accuracy_min_scatter` → `0x703F40`, `accuracy_max_scatter` → `0x703F44`,
//!   [ПСК sub_531020, ветки разобраны]), и ОБЕ поставки несут там `0.3`/`0.6`:
//!   и сток «Власть Закона: Перехват» (`Scripts/pol/unit_inv.txt`), и КДР-ремастер
//!   (`Data_unpacked/kdr_scripts/Scripts/pol/unit_inv.txt`) [ДАН].
//! * ⇒ живой оригинал всегда считает по `0.3/0.6`; `0.2/0.45` мертвы в любой
//!   шипнутой поставке. Порт читает файл тем же загрузчиком — и уже прав; менять
//!   пороги на `.data`-дефолты значило бы РАСХОЖДЕНИЕ с оригиналом.
//! * Эмуляторный голден `oracle/gold/shot_cone_gate.tsv` (исполнение байтов
//!   `sub_527930` на сетке углов/дистанций) проходит с файловыми `0.3/0.6` — третья,
//!   независимая проверка.
//!
//! Остальные константы формулы в образе (для справки): `0x703EE4` = `0.25` (сидя),
//! `0x703EE8` = `2.0` (snapshot-делитель), `0x703EEC` = `2.5` (autoshot-делитель) — и
//! все три тоже перезаписываются загрузчиком из одноимённых ключей файла.
//!
//! ⚠️ And the clamp is real: the tail puts the percentage into `0..=100` **before** truncating
//! (`0x527C94`..`0x527CAC`). [`percent_as_int`] alone does NOT clamp -- it is the bare `cvttss2si`
//! and answers `-3` for `-3.9`, which no shot in the original ever produces. Callers want
//! [`shot_accuracy`].
//!
//! Both halves of the tail were found by the oracle DISAGREEING with a first attempt at them, not by
//! reading: the clamp showed up as 1541 zero-valued rows the port answered negatively, and the
//! aim-point push showed up as a two-point gap at one angle. Neither would have been visible to a
//! test written from the disassembly the way the rest of this module was.

use serde::{Deserialize, Serialize};

use super::unit_inv::UnitInv;

/// Which of the three fire modes a shot is taken in -- `sub_516640` returns exactly `0`/`1`/`2` and
/// `sub_527930` branches on it (recon note `0x527930`). The names are the original's own
/// (`Switch2Aimshot`/`Switch2Snapshot`/`Switch2Autoshot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FireMode {
    /// `0` -- aimed fire. The ONLY mode with no accuracy divisor at all.
    Aimed,
    /// `1` -- divided by `snapshot_accuracy_factor`.
    Snapshot,
    /// `2` -- divided by `autoshot_accuracy_factor`.
    Autoshot,
}

/// KDR-147/D6, аудит §7.2 (`docs/audit/2026-09-11-recon-contracts.md`): пары порогов
/// `sub_5B6CA0` по классам стрелка — константы САМИХ ВЫЗОВОВ, сверены по прочитанному корпусу
/// (index_src, байты float распакованы):
///
/// | класс | вызов | пара |
/// |---|---|---|
/// | `FixedEnemyNode` (`sub_59CEB0`) | `sub_5B6CA0(me, 80.0f, 15.0f)` | `(80.0, 15.0)` |
/// | `PatrolEnemyNode` (`sub_5A00D0`) | `sub_5B6CA0(me, 5.0f, 10.0f)` | `(5.0, 10.0)` |
/// | `AssaultEnemyNode` (`sub_5A5B10`) | `sub_5B6CA0(me, 30.0f, 15.0f)` | `(30.0, 15.0)` |
///
/// Техника (`*Tech`) режим не перекатывает: в её `thinkAttack` вызова `sub_5B6CA0` нет вовсе.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiFireBand {
    /// Граница «Aimed»: `roll * 100 < a2` -> `FireMode::Aimed`.
    pub aimed_below: f32,
    /// Ширина полосы «Snapshot»: `a2 <= roll*100 < a2 + a3` -> `FireMode::Snapshot`, иначе
    /// `FireMode::Autoshot`.
    pub snapshot_width: f32,
}

/// Пороги «стационарного стража»: 80% Aimed, 15% Snapshot, 5% Autoshot.
pub const AI_FIRE_BAND_FIXED: AiFireBand = AiFireBand {
    aimed_below: 80.0,
    snapshot_width: 15.0,
};
/// Пороги патрульного: 5% Aimed, 10% Snapshot, 85% Autoshot — почти весь огонь очередями.
pub const AI_FIRE_BAND_PATROL: AiFireBand = AiFireBand {
    aimed_below: 5.0,
    snapshot_width: 10.0,
};
/// Пороги штурмовика: 30% Aimed, 15% Snapshot, 55% Autoshot.
pub const AI_FIRE_BAND_ASSAULT: AiFireBand = AiFireBand {
    aimed_below: 30.0,
    snapshot_width: 15.0,
};

/// KDR-147/D6: `sub_5B6CA0(entity, a2, a3)` — ОДИН бросок `sub_510BE0` (общий генератор)
/// выбирает режим огня и ПИШЕТ его в тело (`sub_489F90`: `GraphHuman+84 = режим`), после чего
/// выстрел `sub_5B71A0` строится уже в этом режиме. Это не «всем одинаковое Aimed».
///
/// ```c
/// v8 = sub_510BE0();                        // [0, 1)
/// if (a2 <= v8 * 100.0)
///     return sub_489F90(H, (a2 + a3 <= v8 * 100.0) ? 2 : 1);
/// return sub_489F90(H, 0);
/// ```
#[must_use]
pub fn rolled_fire_mode(roll: f32, band: AiFireBand) -> FireMode {
    let draw = roll * 100.0;
    if draw < band.aimed_below {
        FireMode::Aimed
    } else if draw < band.aimed_below + band.snapshot_width {
        FireMode::Snapshot
    } else {
        FireMode::Autoshot
    }
}

impl FireMode {
    /// The code `sub_516640` returns for this mode.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            FireMode::Aimed => 0,
            FireMode::Snapshot => 1,
            FireMode::Autoshot => 2,
        }
    }
}

/// Everything `sub_527930` reads that is NOT one of the `unit_inv.txt` constants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShotInputs {
    /// The shooter's own `accuracy` stat, straight off its `people.txt` row.
    pub unit_accuracy: f32,
    /// The weapon's `basic_accuracy`, in the units the table authors it in: `70%` is `70.0`, NOT
    /// `0.7`. The division by 100 is the formula's own `AWF` term and happens exactly once, inside
    /// [`shot_accuracy_percent`] -- see the module doc.
    pub weapon_accuracy: f32,
    /// The `fall_off` term of the formula, at `[ebp-0xC]` in the original.
    ///
    /// Its source is `ammunition.txt`'s own `falloff_level` column: `sub_527930` reads it through
    /// `sub_537B50(sub_5164E0(sub_538050(weapon)))` -- the loaded magazine's info record at
    /// `+0x7C` -- and the loader `sub_53DE10` fills that offset from `falloff_level`
    /// (`0x53E195 lea eax,[esi+0x7c]`). A caller normally takes [`crate::logic::attack::accuracy_falloff`]
    /// rather than guessing; the field stays a parameter so the formula remains testable in
    /// isolation.
    pub falloff: f32,
    /// Distance from shooter to aim point, in world units.
    pub distance: f32,
    /// Whether the shooter is sitting -- the original tests the stance field `+0x30` for `1`
    /// (`sub_5164E0`), the same field this crate's stance handling already models.
    pub sitting: bool,
    pub mode: FireMode,
}

/// `sub_527930`'s accuracy, as a percentage, BEFORE the unreproduced cone gate (module doc).
///
/// Returns the raw `f32`; the original truncates toward zero into an `int` at the very end of the
/// function, which is [`percent_as_int`]'s job -- kept separate so a caller that wants to keep
/// interpolating does not have to round-trip through the truncation the original only applies once.
///
/// No clamping. The original clamps nowhere in this path, and a formula that can go negative at long
/// range is the original's own behaviour, not an oversight to paper over here.
#[must_use]
pub fn shot_accuracy_percent(inv: &UnitInv, inputs: ShotInputs) -> f32 {
    // ================================================================================
    //  READ THIS BEFORE "FIXING" THE BRACKETS BELOW.
    //
    //  Two formulas exist for this calculation and they are NOT the same. One is
    //  written in the shipped data, by the original developers, in the third column of
    //  `Scripts/pol/unit_inv.txt` next to `accuracy_distance_factor`:
    //
    //      WRONG (the data comment):
    //          accuracy = ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP)
    //                         * (AWV - weapon_accuracy/AWF)
    //                         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ multiplies EVERYTHING
    //
    //      RIGHT (what `sub_527930` actually executes):
    //          accuracy = ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP
    //                                                 * (AWV - weapon_accuracy/AWF))
    //                                                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    //                                                 multiplies ONLY the range penalty
    //
    //  The weapon term sits INSIDE the subtraction, not outside the bracket. Proof, from
    //  `python3 tools/pe_disasm.py <kdgame.exe> 0x527B76 0x527C08`:
    //
    //      0x527B7C  movss xmm0, [0x703ED0]     ; AUF
    //      0x527B84  mulss xmm0, [ebp-0x18]     ; AUF * unit_accuracy
    //      0x527B89  movss [ebp+0x10], xmm0     ; ...parked on the stack, untouched for now
    //      0x527B93  call  0x6402EA             ; xmm0 = powf(dist*ADF, ADP)
    //      0x527B9D  divss xmm2, [0x703EE0]     ; xmm2 = weapon_accuracy / AWF
    //      0x527BA5  movss xmm1, [0x703ED4]     ; AAF
    //      0x527BAD  mulss xmm1, [ebp-0x0C]     ; AAF * fall_off
    //      0x527BB4  mulss xmm0, xmm1           ; penalty = AAF*fall_off*(dist*ADF)^ADP
    //      0x527BB8  movss xmm1, [0x703EDC]     ; AWV
    //      0x527BC0  subss xmm1, xmm2           ; AWV - weapon_accuracy/AWF
    //      0x527BC4  mulss xmm0, xmm1           ; penalty *= weapon term   <-- INSIDE
    //      0x527BC8  movss xmm1, [ebp+0x10]     ; only NOW reload AUF*unit_accuracy
    //      0x527BCD  subss xmm1, xmm0           ; AUF*unit_accuracy - penalty
    //      0x527BD1  mulss xmm1, [0x703ECC]     ; * ACF  <-- the ONLY remaining multiply
    //
    //  Nothing multiplies the bracket a second time; the function goes straight on to the
    //  stance branch after `0x527BD1`.
    //
    //  WHY IT MATTERS. At the shipped `basic_accuracy` of 70% the weapon term is
    //  `1.01 - 0.70 = 0.31`. Under the comment's reading that 0.31 would also scale the
    //  shooter's own `AUF * unit_accuracy` -- a marksman with accuracy 50 would contribute
    //  60 * 0.31 = 18.6 instead of 60. Every shot in the game would be roughly a third as
    //  likely to land, at every range, with nothing to point at.
    //
    //  WHAT THE CODE MEANS. The weapon's accuracy does not scale the shooter at all; it
    //  DAMPS THE RANGE PENALTY. A better weapon loses less to distance, and a hypothetical
    //  weapon at `basic_accuracy = 101` (`AWV*AWF`) would zero the term and make distance
    //  free. That is a coherent design; the comment's version is not.
    //
    //  `tests::the_weapon_term_damps_the_range_penalty_and_does_not_scale_the_shooter`
    //  computes BOTH readings and fails if they ever agree, so a future session that
    //  "restores" the documented formula has to argue with a red test rather than a
    //  comment.
    // ================================================================================
    let ranged = (inputs.distance * inv.accuracy_distance_factor).powf(inv.accuracy_distance_power);
    let weapon_term =
        inv.accuracy_weapon_value - inputs.weapon_accuracy / inv.accuracy_weapon_factor;
    let penalty = inv.accuracy_ammo_factor * inputs.falloff * ranged * weapon_term;

    let base =
        inv.accuracy_common_factor * (inv.accuracy_unit_factor * inputs.unit_accuracy - penalty);

    let seated = if inputs.sitting {
        // `accuracy *= (ASF + 1.0)` -- `0x527BE9`..`0x527BF9`. At the shipped `0.25` this is the
        // x1.25 the project already had from the data side.
        base * (inv.accuracy_sit_factor + 1.0)
    } else {
        base
    };

    match inputs.mode {
        FireMode::Aimed => seated,
        FireMode::Snapshot => seated / inv.snapshot_accuracy_factor,
        FireMode::Autoshot => seated / inv.autoshot_accuracy_factor,
    }
}

/// The original's own final step: truncate TOWARD ZERO (`cvttss2si`), not round.
///
/// ⚠️ Does NOT clamp. The clamp lives in the tail, next to the cone gate -- see
/// [`resolve_with_cone`], which is what a caller wiring up real shooting wants.
#[must_use]
pub fn percent_as_int(percent: f32) -> i32 {
    percent.trunc() as i32
}

/// The largest percentage the original will report: `100.0f` at VA `0x682AC4`.
pub const ACCURACY_MAX: f32 = 100.0;

/// ⭐ **KDR-147 (волна 4, D19/P4)**: предел восстановления точности за один ход — PE-глобал
/// `0x703EF4` = `20` (int), сосед `accuracy_fall_factor` (`0x703EF0`) в том же блоке данных.
/// Контракт §2.2, шаг 2 `sub_530710`: точность получает `H[65] + min(config_recovery, H[68])`.
/// В отличие от [`UnitInv::accuracy_fall_factor`] ключа этого в `unit_inv.txt` НЕТ — это
/// голая константа образа, поэтому здесь она и живёт (авторские значения конфига не
/// затираем: читателя ключа во всей поставке не найдено, см. контракт §2.1).
pub const ACCURACY_RECOVERY_LIMIT: i32 = 20;

/// The cone radius at a target's range: `distance * tan(angle)`, the angle in DEGREES (module doc).
///
/// `angle_degrees` is the weapon info's `+0x98`. `distance` is the 2-D (x, y) range from the shooter
/// to the aim point -- the original ignores height here, unlike the distance the formula itself uses.
#[must_use]
pub fn cone_radius(distance: f32, angle_degrees: f32) -> f32 {
    distance * (angle_degrees * std::f32::consts::PI / 180.0).tan()
}

/// The range the formula is evaluated at once the cone has had its say (`0x527A10`..`0x527A98`).
///
/// Between the two thresholds the original does not use the real range: it pushes the aim point
/// AWAY from the shooter by the factor `max_scatter / cone_radius`, and only then measures. The
/// algebra collapses -- with `cone_radius = distance * tan(angle)` the pushed range is
/// `max_scatter / tan(angle)`, i.e. **the range at which the cone would be exactly `max_scatter`
/// wide**, whatever the target's own range was. Outside the band the aim point is untouched.
///
/// (The original computes the factor from the 3-D distance over the 2-D one and then multiplies by
/// the 3-D distance again, so both cancel; the push itself only moves x and y, which is all the
/// formula reads.)
#[must_use]
pub fn aim_range_after_cone(inv: &UnitInv, distance: f32, cone_radius: f32) -> f32 {
    if cone_radius >= inv.accuracy_min_scatter && cone_radius < inv.accuracy_max_scatter {
        distance * inv.accuracy_max_scatter / cone_radius
    } else {
        distance
    }
}

/// The whole of `sub_527930`: the cone gate, the formula at whatever range the gate leaves, the
/// clamp and the truncation, in the original's own order.
///
/// `cone_angle_degrees` is the weapon info's `+0x98`. This is what a caller wiring up real shooting
/// wants; [`shot_accuracy_percent`] on its own is the middle step and does not know about the cone.
#[must_use]
pub fn shot_accuracy(inv: &UnitInv, inputs: ShotInputs, cone_angle_degrees: f32) -> i32 {
    let radius = cone_radius(inputs.distance, cone_angle_degrees);
    // Inside the inner threshold the original returns before computing anything at all.
    if radius < inv.accuracy_min_scatter {
        return percent_as_int(ACCURACY_MAX);
    }
    let ranged = ShotInputs {
        distance: aim_range_after_cone(inv, inputs.distance, radius),
        ..inputs
    };
    let clamped = shot_accuracy_percent(inv, ranged).clamp(0.0, ACCURACY_MAX);
    if radius < inv.accuracy_max_scatter {
        let span = inv.accuracy_max_scatter - inv.accuracy_min_scatter;
        let blend = 1.0 - (radius - inv.accuracy_min_scatter) / span;
        return percent_as_int(clamped + (ACCURACY_MAX - clamped) * blend);
    }
    percent_as_int(clamped)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped constants, so a test reads like the real thing rather than like arbitrary
    /// numbers. Movement fields are irrelevant here and get the shipped values too.
    fn shipped() -> UnitInv {
        UnitInv {
            hex_cost_factor1: 10.0,
            hex_cost_factor2: 1.2,
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: 1.31,
            hex_cost_crouch_factor: 2.0,
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
            movepoints_for_shipment: 0,
            movepoints_for_landing: 0,
            accuracy_common_factor: 1.0,
            accuracy_unit_factor: 1.2,
            accuracy_ammo_factor: 1.0,
            accuracy_distance_factor: 1.0,
            accuracy_distance_power: 1.1,
            accuracy_weapon_value: 1.01,
            accuracy_weapon_factor: 100.0,
            accuracy_sit_factor: 0.25,
            snapshot_accuracy_factor: 2.0,
            autoshot_accuracy_factor: 2.5,
            accuracy_fall_factor: 1.0,
            accuracy_min_scatter: 0.3,
            accuracy_max_scatter: 0.6,
            grenade_max_bounce: 1,
            grenade_throw_factor1: 7.0,
            grenade_throw_factor2: 0.07,
            grenade_throw_factor3: 10.0,
            grenade_throw_factor4: 10.0,
            grenade_accuracy_factor: 90.0,
            grenade_distance_factor: 3.3,
            explosion_damage_base: 70.0,
            damage_fall_off_factor: 10.0,
            blood: 1.0,
        }
    }

    fn inputs() -> ShotInputs {
        ShotInputs {
            unit_accuracy: 50.0,
            weapon_accuracy: 70.0,
            falloff: 1.0,
            distance: 10.0,
            sitting: false,
            mode: FireMode::Aimed,
        }
    }

    /// THE regression this module exists to hold: the weapon term multiplies ONLY the range
    /// penalty, never the shooter's own contribution. Written as an explicit comparison against the
    /// data comment's reading, because that reading is what a future session reading `unit_inv.txt`
    /// will naturally reach for.
    #[test]
    fn the_weapon_term_damps_the_range_penalty_and_does_not_scale_the_shooter() {
        let inv = shipped();
        let got = shot_accuracy_percent(&inv, inputs());

        let ranged = 10.0_f32.powf(1.1);
        let weapon_term = 1.01 - 0.70;
        let as_code = 1.0 * (1.2 * 50.0 - 1.0 * 1.0 * ranged * weapon_term);
        let as_comment = 1.0 * (1.2 * 50.0 - 1.0 * 1.0 * ranged) * weapon_term;

        assert!(
            (got - as_code).abs() < 1e-3,
            "expected the code's reading {as_code}, got {got}"
        );
        assert!(
            (got - as_comment).abs() > 1.0,
            "the two readings must differ, or this test proves nothing (comment: {as_comment})"
        );
    }

    /// Distance is the only term the exponent touches, and accuracy falls as it grows.
    #[test]
    fn accuracy_falls_as_distance_grows() {
        let inv = shipped();
        let near = shot_accuracy_percent(
            &inv,
            ShotInputs {
                distance: 5.0,
                ..inputs()
            },
        );
        let far = shot_accuracy_percent(
            &inv,
            ShotInputs {
                distance: 25.0,
                ..inputs()
            },
        );
        assert!(near > far, "near {near} must beat far {far}");
    }

    /// A more accurate weapon loses LESS to distance -- the direct consequence of the bracket the
    /// module doc is about. With a perfectly accurate weapon (`weapon_accuracy = 101`) the term goes
    /// to zero and distance stops mattering at all.
    #[test]
    fn a_more_accurate_weapon_loses_less_to_distance() {
        let inv = shipped();
        let poor = shot_accuracy_percent(
            &inv,
            ShotInputs {
                weapon_accuracy: 20.0,
                ..inputs()
            },
        );
        let good = shot_accuracy_percent(
            &inv,
            ShotInputs {
                weapon_accuracy: 90.0,
                ..inputs()
            },
        );
        assert!(good > poor, "the better weapon {good} must beat {poor}");

        let perfect = shot_accuracy_percent(
            &inv,
            ShotInputs {
                weapon_accuracy: 101.0,
                distance: 100.0,
                ..inputs()
            },
        );
        assert!(
            (perfect - 1.2 * 50.0).abs() < 1e-3,
            "a weapon term of zero must erase the range penalty entirely, got {perfect}"
        );
    }

    /// Sitting is `x(1 + ASF)` = `x1.25` at the shipped constant.
    #[test]
    fn sitting_multiplies_by_one_and_a_quarter() {
        let inv = shipped();
        let standing = shot_accuracy_percent(&inv, inputs());
        let seated = shot_accuracy_percent(
            &inv,
            ShotInputs {
                sitting: true,
                ..inputs()
            },
        );
        assert!(
            (seated - standing * 1.25).abs() < 1e-3,
            "seated {seated} must be standing {standing} times 1.25"
        );
    }

    /// Aimed fire is undivided; the other two modes each get their own divisor, applied AFTER the
    /// stance bonus.
    #[test]
    fn only_aimed_fire_escapes_a_divisor() {
        let inv = shipped();
        let aimed = shot_accuracy_percent(&inv, inputs());
        let snap = shot_accuracy_percent(
            &inv,
            ShotInputs {
                mode: FireMode::Snapshot,
                ..inputs()
            },
        );
        let auto = shot_accuracy_percent(
            &inv,
            ShotInputs {
                mode: FireMode::Autoshot,
                ..inputs()
            },
        );

        assert!((snap - aimed / 2.0).abs() < 1e-3, "snapshot {snap}");
        assert!((auto - aimed / 2.5).abs() < 1e-3, "autoshot {auto}");
        assert!(auto < snap, "autoshot must be the worst of the three");
    }

    /// The stance bonus applies BEFORE the mode divisor -- the original's own order. Multiplication
    /// and division commute numerically, so this pins the ORDER only by pinning the combined value,
    /// which is what a reader of this test actually needs.
    #[test]
    fn the_stance_bonus_and_the_mode_divisor_compose() {
        let inv = shipped();
        let plain = shot_accuracy_percent(&inv, inputs());
        let both = shot_accuracy_percent(
            &inv,
            ShotInputs {
                sitting: true,
                mode: FireMode::Autoshot,
                ..inputs()
            },
        );
        assert!((both - plain * 1.25 / 2.5).abs() < 1e-3, "got {both}");
    }

    /// KDR-147/D6, приёмка §7.2: полосы всех трёх классов, включая границы ровно на пороге
    /// (сравнение СТРОГОЕ `a2 <= draw`: roll*100 == 80 у стража уже НЕ Aimed).
    #[test]
    fn rolled_fire_mode_bands_match_the_call_site_constants() {
        use super::{
            rolled_fire_mode, AI_FIRE_BAND_ASSAULT, AI_FIRE_BAND_FIXED, AI_FIRE_BAND_PATROL,
        };
        // Fixed (80, 15): Aimed [0,80), Snapshot [80,95), Autoshot [95,100].
        assert_eq!(rolled_fire_mode(0.0, AI_FIRE_BAND_FIXED), FireMode::Aimed);
        assert_eq!(
            rolled_fire_mode(0.7999, AI_FIRE_BAND_FIXED),
            FireMode::Aimed
        );
        assert_eq!(
            rolled_fire_mode(0.80, AI_FIRE_BAND_FIXED),
            FireMode::Snapshot
        );
        assert_eq!(
            rolled_fire_mode(0.9499, AI_FIRE_BAND_FIXED),
            FireMode::Snapshot
        );
        assert_eq!(
            rolled_fire_mode(0.95, AI_FIRE_BAND_FIXED),
            FireMode::Autoshot
        );
        assert_eq!(
            rolled_fire_mode(0.9999, AI_FIRE_BAND_FIXED),
            FireMode::Autoshot
        );
        // Patrol (5, 10): почти всё — очереди.
        assert_eq!(rolled_fire_mode(0.0, AI_FIRE_BAND_PATROL), FireMode::Aimed);
        assert_eq!(
            rolled_fire_mode(0.05, AI_FIRE_BAND_PATROL),
            FireMode::Snapshot
        );
        assert_eq!(
            rolled_fire_mode(0.1499, AI_FIRE_BAND_PATROL),
            FireMode::Snapshot
        );
        assert_eq!(
            rolled_fire_mode(0.15, AI_FIRE_BAND_PATROL),
            FireMode::Autoshot
        );
        // Assault (30, 15).
        assert_eq!(
            rolled_fire_mode(0.2999, AI_FIRE_BAND_ASSAULT),
            FireMode::Aimed
        );
        assert_eq!(
            rolled_fire_mode(0.30, AI_FIRE_BAND_ASSAULT),
            FireMode::Snapshot
        );
        assert_eq!(
            rolled_fire_mode(0.45, AI_FIRE_BAND_ASSAULT),
            FireMode::Autoshot
        );
    }

    /// The fire-mode codes are the original's own `0`/`1`/`2`.
    #[test]
    fn fire_mode_codes_match_sub_516640() {
        assert_eq!(FireMode::Aimed.code(), 0);
        assert_eq!(FireMode::Snapshot.code(), 1);
        assert_eq!(FireMode::Autoshot.code(), 2);
    }

    /// `cvttss2si` truncates toward zero, which is NOT rounding and NOT flooring for negatives --
    /// and this formula CAN go negative at long range, so the distinction is reachable.
    #[test]
    fn the_final_step_truncates_toward_zero_rather_than_rounding() {
        assert_eq!(percent_as_int(87.9), 87);
        assert_eq!(percent_as_int(-3.9), -3);
        assert_eq!(percent_as_int(0.5), 0);
    }

    /// Long range really does drive this negative with no clamp -- pinned so a future "surely it
    /// should be clamped to 0" edit has to argue with a test.
    #[test]
    fn the_formula_is_left_unclamped_and_goes_negative_at_long_range() {
        let inv = shipped();
        let very_far = shot_accuracy_percent(
            &inv,
            ShotInputs {
                distance: 400.0,
                ..inputs()
            },
        );
        assert!(
            very_far < 0.0,
            "expected a negative percentage, got {very_far}"
        );
    }
}
