//! Which way the camera looks when it focuses on something — `kdgame.exe:sub_4939E0`.
//!
//! `Cameraman::MoveTo` (`sub_494300`) does NOT keep the camera's current heading and it does NOT
//! use a fixed one. It picks the heading by **searching**: sixteen candidate camera positions on a
//! cone 45° above the target, one every 22.5° of azimuth, each scored by how far a ray from the
//! target toward that position travels before geometry stops it, weighted by how well the candidate
//! agrees with where the camera already is. The scores are smoothed across neighbouring azimuths
//! and the best one wins.
//!
//! That search is the whole answer to the 2026-08-11 live-run complaint «это какой-то тупой зум, он
//! угол не изменил»: the original changes the angle because it is looking for one from which the
//! target is actually VISIBLE, which is also why the user's own screenshot of the original shows a
//! view slanted down into a building rather than a straight-on zoom.
//!
//! # How this was proved
//!
//! Every constant below was read out of the image, not out of Hex-Rays (`docs/RECON-CHEATSHEET.md`
//! trap 4, and this project has been lied to about float constants four times):
//!
//! ```text
//! 0x493A30  8b7510    mov esi, dword ptr [ebp + 0x10]   ; base azimuth is taken from a3 = delta
//! 0x493ADF  call 0x418c40                               ; 55 bytes, THREE negations: -vec3
//! 0x689A30  00 00 00 40 fb 21 e9 3f = 0.7853981256484985 = f32 0x3F490FDA = 45.0° (1 ULP < pi/4)
//! ```
//!
//! The 45° constant is loaded ONCE and handed to both `sinf` (`0x63FDCE`) and `cosf` (`0x63FFF0`),
//! which is what makes it an elevation and not two unrelated numbers.
//!
//! # What is NOT reproduced
//!
//! The original measures clearance in TWO collision worlds and keeps whichever hit is NEARER: the
//! level's own faces (`PoLGameLevel` vtable slot 13 -> `sub_424530`, tracer mask `4`) and every
//! entity in the level's object list (`sub_433960`, same mask). This port measures it in the one
//! world it has ([`crate::logic::world_trace::WorldTrace`]) and passes the result in through
//! [`choose_focus_direction`]'s `clearance` callback, which also keeps this module free of the
//! renderer; its placed objects are ordinary draws and are already in those triangles, so what is
//! genuinely missing is a hit on a CHARACTER. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
//!
//! ⚠️ **An earlier revision of this doc said the second world is "a walker stepping `0.01` at a
//! time until it has cleared a segment of `0.75`", and that this walker is what separates
//! candidates the level trace scores identically. Both halves are wrong** (`docs/audit/
//! recon-l7-scene-start-camera-side.md` §5в). `sub_433960` is a plain nearest-hit loop over the
//! object vector; the `0.01` walk is a loop around it inside `sub_4939E0` itself
//! (`0x493E0F`..`0x493F85`), and it CANNOT change the score: every pass measures its hit from the
//! FIXED target (`0x493E30 subss xmm2, [esi]`, `esi = a2`) and folds it in with `cmovbe`, i.e. a
//! MINIMUM, while each pass restarts the ray past the previous hit and so can only report GREATER
//! distances. The first hit wins every time; the `0.75` test (`0x493EFB`) only decides when to stop
//! looking.

use glam::Vec3;

/// How many azimuths the original tries. `sub_4939E0`'s own loop bound (`do { … } while (v14 < 16)`).
pub const CANDIDATE_COUNT: usize = 16;

/// Azimuth between neighbouring candidates, radians — the image's own literal `0.39269909`
/// (`0x3EC90FDB` = π/8 = 22.5°), and sixteen of them close the circle exactly.
///
/// Written as bits, like every other constant in this module, because the decimal Hex-Rays prints
/// has more digits than an `f32` holds and rounding it by hand is exactly how this project has been
/// bitten before.
pub const AZIMUTH_STEP_RADIANS: f32 = f32::from_bits(0x3EC9_0FDB);

/// How high above the target's horizon every candidate sits, radians — **45°**.
///
/// PROVED BY PE: the eight bytes at `0x689A30` are `00 00 00 40 fb 21 e9 3f` =
/// `0.7853981256484985`, and the SAME address feeds both the `sinf` (`0x63FDCE`) and the `cosf`
/// (`0x63FFF0`) call, which is what makes it an elevation rather than two unrelated numbers.
///
/// ⚠️ That double is the `f32` `0x3F490FDA` promoted, i.e. **one ULP BELOW** `(float)(π/4)`
/// (`0x3F490FDB`) — the same one-ULP-low π this engine's `0x3FC90FDA` (π/2) already showed the
/// project. Kept as the image's bits, not as `FRAC_PI_4`, so nothing silently "corrects" it.
///
/// This is the number the port was missing. [`crate::level::camera::Camera::focus_on`] used to keep
/// whatever tilt the camera already had.
pub const ELEVATION_RADIANS: f32 = f32::from_bits(0x3F49_0FDA);

/// The clearance a candidate is credited with when NOTHING blocks it (`v33 = 150.0` when the
/// measured distance came back as the original's own `-1.0` sentinel).
///
/// ⚠️ **Not a cap on the ray.** A candidate that DOES hit something at `300` is credited with
/// `300` and outscores an unobstructed one — see [`TRACE_LIMIT`].
pub const UNOBSTRUCTED_DISTANCE: f32 = 150.0;

/// How far the clearance ray actually reaches: the original's own `1.0e10`
/// (`[ДИЗ] sub_424530`: `if (*a4 == -1.0) a4 = 0x501502F9`, and `sub_4939E0` hands it the `-1.0`
/// sentinel at `0x493CB0`), i.e. no limit at all on any shipped map.
pub const TRACE_LIMIT: f32 = f32::from_bits(0x5015_02F9);

/// Floor under the alignment weight: `v31 = &v90 (0.5f); if (dot >= 0.5) v31 = &dot`, i.e.
/// `max(dot, 0.5)`. A candidate pointing away from the current view still gets half credit, so
/// clearance alone can win.
pub const MIN_ALIGNMENT_WEIGHT: f32 = 0.5;

/// Above this alignment the weight is multiplied by [`ALIGNMENT_BONUS`] — the image's own
/// `0.89999998` (`0x3F666666`, the nearest `f32` to `0.9`).
pub const ALIGNMENT_BONUS_THRESHOLD: f32 = f32::from_bits(0x3F66_6666);

/// The bonus itself (`v32 = v32 * 1.5`). Its effect is continuity: the candidate that keeps the
/// camera on the side it is already on scores highest, so the original only swings the view when
/// the current side is genuinely blocked.
pub const ALIGNMENT_BONUS: f32 = 1.5;

/// Circular smoothing kernel applied to the sixteen scores, centre last-but-two:
/// `score[k-2]*0.15 + score[k-1]*0.33 + score[k] + score[k+1]*0.33 + score[k+2]*0.15`, with the
/// image's own literals `0.15000001` and `0.33000001`.
pub const SMOOTHING_KERNEL: [f32; 5] = [
    f32::from_bits(0x3E19_999A),
    f32::from_bits(0x3EA8_F5C3),
    1.0,
    f32::from_bits(0x3EA8_F5C3),
    f32::from_bits(0x3E19_999A),
];

/// What the smoothed sum is multiplied by — the image's `0.51020408` (`0x3F029CBC`), which is
/// `1 / (1 + 0.33 + 0.33 + 0.15 + 0.15)` = `1/1.96`, i.e. the kernel normalizer.
pub const SMOOTHING_NORMALIZER: f32 = f32::from_bits(0x3F02_9CBC);

/// The `k`-th candidate camera direction: a unit vector [`ELEVATION_RADIANS`] above the horizon at
/// azimuth `base_azimuth_radians + k * `[`AZIMUTH_STEP_RADIANS`].
///
/// Points FROM the target TOWARD where the camera would sit, which is the direction the original
/// ray-casts along (`v62 = {target, cand}`) — the eventual view direction is its negation
/// ([`choose_focus_direction`]'s own return).
#[must_use]
pub fn candidate_direction(base_azimuth_radians: f32, k: usize) -> Vec3 {
    let theta = base_azimuth_radians + (k as f32) * AZIMUTH_STEP_RADIANS;
    let (sin_theta, cos_theta) = theta.sin_cos();
    let (sin_elevation, cos_elevation) = ELEVATION_RADIANS.sin_cos();
    Vec3::new(
        cos_elevation * cos_theta,
        cos_elevation * sin_theta,
        sin_elevation,
    )
}

/// The azimuth the sixteen candidates are laid out from: `atan2(delta.y, delta.x)` of
/// `delta = target − eye`.
///
/// ⚠️ Taken from the DELTA, not from its negation — proved by disassembler, `0x493A30
/// mov esi, dword ptr [ebp + 0x10]`, and `[ebp+0x10]` is `sub_4939E0`'s third argument. It matters
/// only as a phase: candidate `k = 8` is then the one pointing back at the current camera, which is
/// where [`ALIGNMENT_BONUS`] lands.
#[must_use]
pub fn base_azimuth_radians(eye: Vec3, target: Vec3) -> f32 {
    let delta = target - eye;
    if delta.x == 0.0 && delta.y == 0.0 {
        // The original falls back to a RANDOM direction here (`sub_494300`'s `|dir| < 1e-4` loop
        // calling `sub_4FAB30`). A random camera is not something this port wants to reproduce for
        // a determinism it depends on everywhere else, so a camera exactly above its target keeps
        // azimuth zero. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
        return 0.0;
    }
    delta.y.atan2(delta.x)
}

/// Score of one candidate before smoothing: `max(dot, 0.5)`, bonused by [`ALIGNMENT_BONUS`] once it
/// reaches [`ALIGNMENT_BONUS_THRESHOLD`], times the clearance (or [`UNOBSTRUCTED_DISTANCE`] when
/// nothing was hit).
#[must_use]
pub fn candidate_score(alignment: f32, clearance: Option<f32>) -> f32 {
    let mut weight = alignment.max(MIN_ALIGNMENT_WEIGHT);
    if weight >= ALIGNMENT_BONUS_THRESHOLD {
        weight *= ALIGNMENT_BONUS;
    }
    weight * clearance.unwrap_or(UNOBSTRUCTED_DISTANCE)
}

/// [`SMOOTHING_KERNEL`] applied circularly to `scores`, in place of the original's own
/// second loop.
#[must_use]
pub fn smooth_scores(scores: &[f32; CANDIDATE_COUNT]) -> [f32; CANDIDATE_COUNT] {
    let mut smoothed = [0.0_f32; CANDIDATE_COUNT];
    for (k, slot) in smoothed.iter_mut().enumerate() {
        // Summation ORDER follows the original's own expression tree, not the kernel's index order:
        // `(k-1 + k) + (k+1)`, then `+ (k-2)`, then `+ (k+2)`. Float addition is not associative,
        // and the golden table is taken from the original's bytes -- reordering these five terms
        // costs bit-exactness for nothing.
        let at = |offset: isize| {
            let index = (k as isize + offset).rem_euclid(CANDIDATE_COUNT as isize) as usize;
            scores[index]
        };
        let sum = at(-1) * SMOOTHING_KERNEL[1]
            + at(0) * SMOOTHING_KERNEL[2]
            + at(1) * SMOOTHING_KERNEL[3];
        let sum = sum + at(-2) * SMOOTHING_KERNEL[0];
        *slot = (sum + at(2) * SMOOTHING_KERNEL[4]) * SMOOTHING_NORMALIZER;
    }
    smoothed
}

/// The candidate index the original settles on: the FIRST strict maximum of the smoothed scores.
///
/// "First" is not a detail: the original's argmax is an unrolled loop that starts with element `0`
/// as the incumbent and replaces it only on `>` (`if (*v44 > *incumbent)`), so a tie keeps the lower
/// index — and ties are common, because sixteen unobstructed candidates all score
/// `0.5 * 150.0`.
#[must_use]
pub fn best_candidate(smoothed: &[f32; CANDIDATE_COUNT]) -> usize {
    let mut best = 0_usize;
    for (k, &score) in smoothed.iter().enumerate() {
        if score > smoothed[best] {
            best = k;
        }
    }
    best
}

/// The VIEW direction (eye → target, normalized) the original's focus settles on.
///
/// `clearance(candidate)` must answer "how far does a ray from the target along `candidate` travel
/// before geometry stops it", `None` meaning nothing was hit — the caller owns that measurement
/// because this module deliberately knows nothing about the renderer's world
/// (`crate::level::scene::GameScene::focus_direction_for` is the wiring).
///
/// The returned direction is the NEGATION of the winning candidate, which is where
/// `sub_4939E0`'s tail scalar `-1.0` (`0xBF800000`) goes, and it is what makes
/// `eye = target − direction * 11` in `sub_494300` put the camera ABOVE the target instead of below
/// it. Elevation is therefore always exactly −[`ELEVATION_RADIANS`]: **45° down**.
#[must_use]
pub fn choose_focus_direction(
    eye: Vec3,
    target: Vec3,
    mut clearance: impl FnMut(Vec3) -> Option<f32>,
) -> Vec3 {
    let base = base_azimuth_radians(eye, target);
    let away_from_target = (eye - target).normalize_or_zero();
    let mut scores = [0.0_f32; CANDIDATE_COUNT];
    for (k, slot) in scores.iter_mut().enumerate() {
        let candidate = candidate_direction(base, k);
        *slot = candidate_score(away_from_target.dot(candidate), clearance(candidate));
    }
    let best = best_candidate(&smooth_scores(&scores));
    -candidate_direction(base, best)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The elevation is the one number this module exists for, and it is worth pinning by its
    /// consequence rather than by its own value: a focus direction always descends at 45°.
    #[test]
    fn every_candidate_sits_exactly_45_degrees_above_the_target() {
        for k in 0..CANDIDATE_COUNT {
            let candidate = candidate_direction(0.7, k);
            let elevation = candidate.z.asin();
            assert!(
                (elevation - core::f32::consts::FRAC_PI_4).abs() < 1.0e-6,
                "candidate {k} rose {elevation} rad, not pi/4"
            );
            assert!(
                (candidate.length() - 1.0).abs() < 1.0e-6,
                "candidate {k} is not a unit vector"
            );
        }
    }

    #[test]
    fn sixteen_steps_of_the_azimuth_close_the_circle() {
        let full = AZIMUTH_STEP_RADIANS * CANDIDATE_COUNT as f32;
        assert!(
            (full - core::f32::consts::TAU).abs() < 1.0e-5,
            "sixteen 22.5-degree steps came to {full}, not a full turn"
        );
    }

    #[test]
    fn the_kernel_normalizer_is_the_reciprocal_of_the_kernel_sum() {
        let sum: f32 = SMOOTHING_KERNEL.iter().sum();
        assert!(
            (SMOOTHING_NORMALIZER - 1.0 / sum).abs() < 1.0e-6,
            "kernel sums to {sum}, whose reciprocal is not {SMOOTHING_NORMALIZER}"
        );
    }

    /// The continuity rule, which is what stops the camera swinging around on every focus: with
    /// nothing blocking any candidate, the winner is the one that keeps the camera where it is.
    #[test]
    fn an_unobstructed_focus_keeps_the_side_the_camera_is_already_on() {
        let target = Vec3::new(10.0, 20.0, 0.0);
        // Where a previous focus would have left the eye: 45° up, azimuth 0.
        let eye = target + candidate_direction(0.0, 0) * 11.0;
        let direction = choose_focus_direction(eye, target, |_| None);
        let kept = -candidate_direction(0.0, 0);
        assert!(
            direction.distance(kept) < 1.0e-5,
            "an unobstructed focus turned the camera from {kept} to {direction}"
        );
    }

    /// And the other half of the same rule: block the side the camera is on, leave one side clear,
    /// and the focus moves there instead.
    #[test]
    fn a_blocked_side_loses_to_the_clear_one() {
        let target = Vec3::new(0.0, 0.0, 0.0);
        let eye = target + candidate_direction(0.0, 0) * 11.0;
        let clear = candidate_direction(0.0, 6);
        let direction = choose_focus_direction(eye, target, |candidate| {
            // Everything is a wall 0.5 away except the sixth candidate, which is wide open. 0.5 is
            // inside the original's own `[7, 40]` zoom corridor's lower bound, i.e. genuinely no
            // room for a camera.
            if candidate.distance(clear) < 1.0e-4 {
                None
            } else {
                Some(0.5)
            }
        });
        assert!(
            direction.dot(-clear) > 0.9,
            "with only candidate 6 clear the focus chose {direction}, not {}",
            -clear
        );
    }

    /// A tie must keep the LOWER index, because the original's argmax replaces its incumbent only
    /// on a strict `>`. Sixteen unobstructed candidates with equal alignment are exactly that tie.
    #[test]
    fn a_tie_keeps_the_lower_candidate_index() {
        let smoothed = [7.0_f32; CANDIDATE_COUNT];
        assert_eq!(best_candidate(&smoothed), 0);
        let mut two_winners = [1.0_f32; CANDIDATE_COUNT];
        two_winners[5] = 9.0;
        two_winners[11] = 9.0;
        assert_eq!(best_candidate(&two_winners), 5);
    }

    #[test]
    fn the_alignment_bonus_applies_only_above_its_threshold() {
        let below = candidate_score(ALIGNMENT_BONUS_THRESHOLD - 0.01, Some(10.0));
        let above = candidate_score(ALIGNMENT_BONUS_THRESHOLD, Some(10.0));
        assert!((below - (ALIGNMENT_BONUS_THRESHOLD - 0.01) * 10.0).abs() < 1.0e-5);
        assert!((above - ALIGNMENT_BONUS_THRESHOLD * ALIGNMENT_BONUS * 10.0).abs() < 1.0e-5);
    }

    #[test]
    fn a_poorly_aligned_candidate_still_gets_half_credit() {
        let score = candidate_score(-1.0, Some(4.0));
        assert!(
            (score - MIN_ALIGNMENT_WEIGHT * 4.0).abs() < 1.0e-6,
            "got {score}"
        );
    }

    /// A camera sitting exactly over its target has no azimuth to take; the original rolls dice
    /// there, this port takes zero, and the point of the test is that it does not produce a NaN
    /// heading for the renderer.
    #[test]
    fn a_camera_directly_above_its_target_still_yields_a_finite_direction() {
        let target = Vec3::new(3.0, 4.0, 0.0);
        let direction = choose_focus_direction(target + Vec3::Z * 11.0, target, |_| None);
        assert!(direction.is_finite(), "got {direction}");
        assert!((direction.length() - 1.0).abs() < 1.0e-5);
    }

    #[test]
    fn smoothing_leaves_a_flat_score_field_untouched() {
        let flat = [3.0_f32; CANDIDATE_COUNT];
        for value in smooth_scores(&flat) {
            assert!(
                (value - 3.0).abs() < 1.0e-4,
                "flat field smoothed to {value}"
            );
        }
    }

    /// Smoothing is what makes a lone clear azimuth lose to a clear ARC, and it is the reason the
    /// original does not park the camera in a one-ray-wide gap between two walls.
    #[test]
    fn smoothing_prefers_a_wide_clear_arc_over_a_single_clear_ray() {
        let mut scores = [1.0_f32; CANDIDATE_COUNT];
        scores[2] = 40.0; // a lone gap
        for score in scores.iter_mut().take(11).skip(8) {
            *score = 30.0; // a wider, slightly shallower opening
        }
        assert_eq!(best_candidate(&smooth_scores(&scores)), 9);
        assert_eq!(best_candidate(&scores), 2, "unsmoothed, the lone gap wins");
    }
}
