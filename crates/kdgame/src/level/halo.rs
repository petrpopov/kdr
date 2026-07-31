//! The halo-sprite math, transcribed from the decompiled `HaloEffect`/`SimpleHaloEffect`
//! (recon `HALO-EFFECTS.md`). Pure CPU math with no GPU or parser dependency, so every formula
//! here is unit-testable on its own — the reason the port evaluates halos on the CPU and hands
//! the GPU finished numbers rather than re-deriving them in a shader.
//!
//! Three things in here look wrong and are not:
//! - The near branch of [`HaloResponse::evaluate`] does **not** apply `near_color_factor`; it
//!   leaves the colour untouched (`sub_4E89C0`). Every shipped system sets that factor to `1.0`,
//!   so the two readings agree on real data, but the code is what it is.
//! - [`SIZE_SCALE`] is a bare 2.199 with no obvious geometric meaning. It is
//!   `1600 / (tan(pi/3) * 420)`, computed once at startup in `sub_67B2C0`.
//! - Fading in takes five times as long as fading out (0.5 s against 0.1 s). That asymmetry is
//!   in the original's own initialisation (`sub_4E8CF0`).

/// Half-extent multiplier applied to a halo's evaluated size when the quad is built
/// (`sub_4E8650`'s `dword_70EDA0`, initialised in `sub_67B2C0` as `1600 / (tan(pi/3) * 420)`).
///
/// ⚠️ **Read off the disassembly, not the pseudocode.** Hex-Rays renders `sub_67B2C0` as
/// `1600.0 / (1.047197461128235 * 420.0)` — it drops the `__libm_sse2_tan` call whose result the
/// division actually uses and substitutes the tangent's ARGUMENT for its RESULT. The machine code
/// is `tan(pi/3) = 1.7320504` in the denominator, so the true constant is **2.19943**, not the
/// 3.63783 that reading yields: every sprite in the engine was 1.654x oversized on each axis (2.7x
/// the area) while the port trusted it. See the test below for the six instructions.
///
/// The `pi/3` is a 60-degree field of view and `1600/420` a screen-space-over-far-plane ratio
/// (420 is `far-clip-plane`'s own default in `sub_4B12D0`), which keeps this constant a lead for
/// the still-open question of the original's FOV — see `HALO-EFFECTS.md`.
pub const SIZE_SCALE: f32 = 1600.0 / (TAN_FRAC_PI_3 * 420.0);

/// `tan(1.0471974611282349)` narrowed to `f32`, which is what `cvtsd2ss` leaves in `xmm1` — the
/// original computes the tangent in double and does the rest of the arithmetic in single, so the
/// port rounds at the same point. Not a `tan()` call because `f32::tan` is not `const`.
const TAN_FRAC_PI_3: f32 = 1.732_050_4;

/// Texture coordinates of the six vertices, written once at effect init (`sub_4E8CF0`) and never
/// touched again. Two triangles, sharing no vertices — the original does not index this quad.
pub const QUAD_UVS: [[f32; 2]; 6] = [
    [0.0, 1.0],
    [1.0, 1.0],
    [1.0, 0.0],
    [0.0, 1.0],
    [1.0, 0.0],
    [0.0, 0.0],
];

/// How a halo system responds to camera distance.
///
/// The two variants are the two classes the shipped corpus actually places: `HaloEffect` (541
/// placements once `redlamp` is counted, which is `halo_middle` under another name) and
/// `SimpleHaloEffect` (9, all `halo_new`). `BlinkingHaloEffect` exists in the binary and in
/// `3DEffects.txt` but is never placed in any of the 32 shipped maps, so it is deliberately not
/// modelled here — see `HALO-EFFECTS.md`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HaloResponse {
    /// `HaloEffect` (`sub_4E89C0`): size and colour interpolate between a near and a far reading.
    Distance {
        small_size: f32,
        large_size: f32,
        near_dist: f32,
        far_dist: f32,
        near_color_factor: f32,
        far_color_factor: f32,
    },
    /// `SimpleHaloEffect` (`sub_4E81D0`/`sub_4E8B90`): one constant size, colour untouched. Its
    /// update does the occlusion check and nothing else.
    Fixed { size: f32 },
}

/// What a halo looks like this frame, before occlusion is applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HaloSample {
    /// World-space size as the original stores it at `+108`, i.e. **before** [`SIZE_SCALE`].
    pub size: f32,
    /// Multiplier applied to the placement's base colour.
    pub color_factor: f32,
}

impl HaloResponse {
    /// Evaluates size and colour factor at a camera distance, exactly as `sub_4E89C0` does.
    ///
    /// `distance` is the plain euclidean distance from the camera to the halo's world position.
    /// A negative or non-finite distance is treated as the near case, which is what the
    /// original's `NearDist <= d` comparison does with a NaN (the comparison fails, so it takes
    /// the near branch).
    #[must_use]
    pub fn evaluate(&self, distance: f32) -> HaloSample {
        match *self {
            Self::Fixed { size } => HaloSample {
                size,
                color_factor: 1.0,
            },
            Self::Distance {
                small_size,
                large_size,
                near_dist,
                far_dist,
                near_color_factor,
                far_color_factor,
            } => {
                // Spelled `distance < near_dist || is_nan` rather than `!(near_dist <= distance)`
                // so the NaN case is explicit: the original's comparison fails on a NaN and falls
                // into this same branch.
                if distance < near_dist || distance.is_nan() {
                    // The near branch leaves the colour alone -- it does NOT multiply by
                    // `near_color_factor`. Transcribed, not normalised; see the module docs.
                    HaloSample {
                        size: small_size,
                        color_factor: 1.0,
                    }
                } else if distance <= far_dist {
                    // The original precomputes these three spans in the constructor
                    // (`+192`/`+196`/`+200`) and multiplies by their reciprocal.
                    let span = far_dist - near_dist;
                    let t = (distance - near_dist) / span;
                    HaloSample {
                        size: small_size + (large_size - small_size) * t,
                        color_factor: near_color_factor
                            + (far_color_factor - near_color_factor) * t,
                    }
                } else {
                    HaloSample {
                        size: large_size,
                        color_factor: far_color_factor,
                    }
                }
            }
        }
    }
}

/// The six world-space corners of a camera-facing quad (`sub_4E8650`).
///
/// `right` and `up` are the camera's own basis vectors; `size` is [`HaloSample::size`], scaled
/// here by [`SIZE_SCALE`] the way the original scales it at build time. Vertex order and the
/// duplicated corners match the original exactly so [`QUAD_UVS`] lines up index for index.
#[must_use]
pub fn quad_corners(center: [f32; 3], right: [f32; 3], up: [f32; 3], size: f32) -> [[f32; 3]; 6] {
    let extent = size * SIZE_SCALE;
    let r = [right[0] * extent, right[1] * extent, right[2] * extent];
    let u = [up[0] * extent, up[1] * extent, up[2] * extent];
    let corner = |sr: f32, su: f32| {
        [
            center[0] + r[0] * sr + u[0] * su,
            center[1] + r[1] * sr + u[1] * su,
            center[2] + r[2] * sr + u[2] * su,
        ]
    };
    [
        corner(-1.0, 1.0),
        corner(1.0, 1.0),
        corner(1.0, -1.0),
        corner(-1.0, 1.0),
        corner(1.0, -1.0),
        corner(-1.0, -1.0),
    ]
}

/// Seconds a halo takes to reach full brightness after becoming visible (`sub_4E8CF0`'s `+96`).
pub const FADE_IN_SECONDS: f32 = 0.5;
/// Seconds a halo takes to go dark after being occluded (`sub_4E8CF0`'s `+100`).
pub const FADE_OUT_SECONDS: f32 = 0.1;
/// Minimum interval between two occlusion traces for one halo (`sub_4E8E60`).
pub const TRACE_INTERVAL_SECONDS: f32 = 0.2;

/// The occlusion state machine of `sub_4E8E60`, one per placed halo.
///
/// The numbering is the original's own (`+84`): `0` hidden, `1` visible, `2` fading out,
/// `3` fading in. Kept as a Rust enum rather than the raw integers, but the transitions and the
/// two durations are transcribed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FadeState {
    Hidden,
    Visible,
    FadingOut { started: f32 },
    FadingIn { started: f32 },
}

/// One halo's visibility over time: the fade state plus when it was last traced.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HaloVisibility {
    state: FadeState,
    last_trace: Option<f32>,
}

impl Default for HaloVisibility {
    fn default() -> Self {
        Self::new()
    }
}

impl HaloVisibility {
    /// A halo that has not been traced yet, starting hidden.
    ///
    /// Starting hidden (rather than visible) is what makes a level fade its halos up over the
    /// first half second instead of flashing them on at full brightness — the original reaches the
    /// same place because its records are constructed with a zero colour.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: FadeState::Hidden,
            last_trace: None,
        }
    }

    #[must_use]
    pub const fn state(&self) -> FadeState {
        self.state
    }

    /// Whether this halo is due for another occlusion trace at `now`.
    ///
    /// The original throttles to one trace per [`TRACE_INTERVAL_SECONDS`] per halo; a caller that
    /// ignores this and traces every frame gets the same picture at several times the cost.
    #[must_use]
    pub fn wants_trace(&self, now: f32) -> bool {
        match self.last_trace {
            None => true,
            Some(last) => now - last > TRACE_INTERVAL_SECONDS,
        }
    }

    /// Feeds in a fresh trace result. `reachable` is true when the ray from the camera to the
    /// halo hit nothing, i.e. the halo is not occluded.
    pub fn observe(&mut self, now: f32, reachable: bool) {
        self.last_trace = Some(now);
        self.state = match (self.state, reachable) {
            (FadeState::Hidden, true) => FadeState::FadingIn { started: now },
            (FadeState::FadingOut { .. }, true) => FadeState::FadingIn { started: now },
            (FadeState::Visible, false) => FadeState::FadingOut { started: now },
            (FadeState::FadingIn { .. }, false) => FadeState::FadingOut { started: now },
            (unchanged, _) => unchanged,
        };
    }

    /// Advances the fade and returns the brightness multiplier to apply to the halo's colour,
    /// in `0.0..=1.0`.
    ///
    /// Completing a fade flips the state, matching the original's own branch endings: a finished
    /// fade-in becomes `Visible` at full colour, a finished fade-out becomes `Hidden` at zero.
    pub fn brightness(&mut self, now: f32) -> f32 {
        match self.state {
            FadeState::Hidden => 0.0,
            FadeState::Visible => 1.0,
            FadeState::FadingIn { started } => {
                let elapsed = now - started;
                if elapsed > FADE_IN_SECONDS {
                    self.state = FadeState::Visible;
                    1.0
                } else {
                    (elapsed / FADE_IN_SECONDS).clamp(0.0, 1.0)
                }
            }
            FadeState::FadingOut { started } => {
                let elapsed = now - started;
                if elapsed > FADE_OUT_SECONDS {
                    self.state = FadeState::Hidden;
                    0.0
                } else {
                    (1.0 - elapsed / FADE_OUT_SECONDS).clamp(0.0, 1.0)
                }
            }
        }
    }
}

/// One placed halo: where it is, what colour it tints its sprite, and how it responds to
/// distance. Built once at level load; only its [`HaloVisibility`] changes afterwards.
#[derive(Clone, Debug, PartialEq)]
pub struct HaloInstance {
    /// Centre of the placement's editor box, as `sub_4385F0` computes it — see
    /// [`super::document::EffectPlacement::position`], not the matrix's translation row.
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub response: HaloResponse,
}

/// The halos of one level, plus what could not be resolved.
#[derive(Clone, Debug, Default)]
pub struct HaloCollection {
    pub instances: Vec<HaloInstance>,
    /// Effect systems placed in the level that this port does not draw, with their placement
    /// counts — particles, weapon VFX, and the inert `light(...)` editor leftovers (recon
    /// `0x41E660`: the original builds nothing from them either).
    ///
    /// Reported rather than dropped: an effect the original draws and the port does not is a
    /// visible gap, and the corpus has 449 such placements today.
    pub unresolved: std::collections::BTreeMap<String, usize>,
}

impl HaloCollection {
    /// Resolves every effect placement of a level against the effect table.
    #[must_use]
    pub fn collect(
        placements: &[super::document::EffectPlacement],
        table: &super::effect_table::EffectTable,
    ) -> Self {
        let mut collection = Self::default();
        for placement in placements {
            match table.halo_system(&placement.system) {
                Some(system) => collection.instances.push(HaloInstance {
                    position: placement.position(),
                    color: placement.color_or_default(),
                    response: system.response,
                }),
                None => {
                    *collection
                        .unresolved
                        .entry(placement.system.clone())
                        .or_default() += 1;
                }
            }
        }
        collection
    }

    /// How many placements were skipped, across all unresolved systems.
    #[must_use]
    pub fn unresolved_count(&self) -> usize {
        self.unresolved.values().sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `halo_middle`, the system behind 480 of the corpus's 584 halo placements (and, byte for
    /// byte, `redlamp`).
    const HALO_MIDDLE: HaloResponse = HaloResponse::Distance {
        small_size: 0.13,
        large_size: 0.7,
        near_dist: 4.0,
        far_dist: 10.0,
        near_color_factor: 1.0,
        far_color_factor: 0.5,
    };

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn the_size_scale_matches_the_originals_startup_computation() {
        // `sub_67B2C0`, read off the DISASSEMBLY rather than the pseudocode -- see [`SIZE_SCALE`]:
        //
        //   movsd    xmm0, qword_6822F8      ; 1.0471974611282349 (pi/3)
        //   call     __libm_sse2_tan
        //   cvtsd2ss xmm1, xmm0              ; xmm1 = tan(pi/3)
        //   movss    xmm0, dword_682314      ; 1600.0
        //   mulss    xmm1, dword_682310      ; * 420.0
        //   divss    xmm0, xmm1
        //   movss    dword_70EDA0, xmm0
        //
        // Recomputed here in f64 and compared loosely, so this fails if someone replaces the
        // expression with a wrong literal -- which is exactly how the 3.6378 regression happened.
        let expected = 1600.0_f64 / (1.047_197_461_128_235_f64.tan() * 420.0);
        assert!(
            (f64::from(SIZE_SCALE) - expected).abs() < 1e-5,
            "{SIZE_SCALE}"
        );
        // The value itself, so a reader does not have to evaluate the expression, and so the
        // Hex-Rays reading (3.6378, the tan ARGUMENT substituted for its RESULT) cannot pass.
        assert!((SIZE_SCALE - 2.199_43).abs() < 1e-4, "{SIZE_SCALE}");
    }

    /// The two copies of the engine's one sprite constant must not drift apart: they mirror a
    /// single global (`dword_70EDA0`), initialised in a single place.
    #[test]
    fn the_particle_path_uses_the_same_sprite_scale() {
        assert!(
            (SIZE_SCALE - crate::level::particles::SPRITE_SCALE).abs() < 1e-6,
            "{SIZE_SCALE} vs {}",
            crate::level::particles::SPRITE_SCALE
        );
    }

    #[test]
    fn nearer_than_near_dist_gives_the_small_size_and_an_untouched_colour() {
        for distance in [0.0, 1.0, 3.999] {
            let sample = HALO_MIDDLE.evaluate(distance);
            assert!(close(sample.size, 0.13), "{distance} -> {sample:?}");
            assert!(close(sample.color_factor, 1.0), "{distance} -> {sample:?}");
        }
    }

    #[test]
    fn beyond_far_dist_gives_the_large_size_and_the_far_colour_factor() {
        for distance in [10.001, 50.0, 600.0] {
            let sample = HALO_MIDDLE.evaluate(distance);
            assert!(close(sample.size, 0.7), "{distance} -> {sample:?}");
            assert!(close(sample.color_factor, 0.5), "{distance} -> {sample:?}");
        }
    }

    #[test]
    fn between_the_two_distances_both_size_and_colour_interpolate_linearly() {
        // Midpoint of 4..10 is 7, so both quantities sit exactly halfway.
        let sample = HALO_MIDDLE.evaluate(7.0);
        assert!(close(sample.size, 0.13 + (0.7 - 0.13) * 0.5), "{sample:?}");
        assert!(close(sample.color_factor, 0.75), "{sample:?}");

        // A quarter of the way along, to catch a formula that only happens to work at the middle.
        let sample = HALO_MIDDLE.evaluate(5.5);
        assert!(close(sample.size, 0.13 + (0.7 - 0.13) * 0.25), "{sample:?}");
        assert!(close(sample.color_factor, 0.875), "{sample:?}");
    }

    #[test]
    fn the_two_boundaries_agree_with_the_branches_on_either_side() {
        let near = HALO_MIDDLE.evaluate(4.0);
        assert!(
            close(near.size, 0.13) && close(near.color_factor, 1.0),
            "{near:?}"
        );
        let far = HALO_MIDDLE.evaluate(10.0);
        assert!(
            close(far.size, 0.7) && close(far.color_factor, 0.5),
            "{far:?}"
        );
    }

    #[test]
    fn a_fixed_response_ignores_distance_entirely() {
        let simple = HaloResponse::Fixed { size: 0.2 };
        for distance in [0.0, 7.0, 1000.0] {
            let sample = simple.evaluate(distance);
            assert!(close(sample.size, 0.2) && close(sample.color_factor, 1.0));
        }
    }

    #[test]
    fn a_nan_distance_falls_into_the_near_branch_like_the_originals_comparison_does() {
        let sample = HALO_MIDDLE.evaluate(f32::NAN);
        assert!(close(sample.size, 0.13), "{sample:?}");
    }

    #[test]
    fn the_quad_is_centred_camera_facing_and_scaled_by_the_size_constant() {
        let center = [10.0, 20.0, 30.0];
        let right = [1.0, 0.0, 0.0];
        let up = [0.0, 0.0, 1.0];
        let corners = quad_corners(center, right, up, 0.5);
        let extent = 0.5 * SIZE_SCALE;

        // Corner 0 is left-top, 1 right-top, 2 right-bottom, 5 left-bottom; 3 and 4 repeat 0 and 2
        // to close the second triangle.
        assert_eq!(corners[0], [10.0 - extent, 20.0, 30.0 + extent]);
        assert_eq!(corners[1], [10.0 + extent, 20.0, 30.0 + extent]);
        assert_eq!(corners[2], [10.0 + extent, 20.0, 30.0 - extent]);
        assert_eq!(corners[3], corners[0]);
        assert_eq!(corners[4], corners[2]);
        assert_eq!(corners[5], [10.0 - extent, 20.0, 30.0 - extent]);

        // The mean of the six corners is the centre: the quad is not offset in any direction.
        let mean = corners.iter().fold([0.0f32; 3], |acc, corner| {
            [
                acc[0] + corner[0] / 6.0,
                acc[1] + corner[1] / 6.0,
                acc[2] + corner[2] / 6.0,
            ]
        });
        assert!(close(mean[0], 10.0) && close(mean[1], 20.0) && close(mean[2], 30.0));
    }

    #[test]
    fn a_halo_starts_hidden_and_wants_a_trace_immediately() {
        let visibility = HaloVisibility::new();
        assert_eq!(visibility.state(), FadeState::Hidden);
        assert!(visibility.wants_trace(0.0));
    }

    #[test]
    fn tracing_is_throttled_to_one_per_interval() {
        let mut visibility = HaloVisibility::new();
        visibility.observe(1.0, true);
        assert!(!visibility.wants_trace(1.0));
        // Deliberately not probed exactly at `1.0 + TRACE_INTERVAL_SECONDS`: in f32 that sum is
        // 0.20000005 past the observation, so the boundary itself is float noise rather than a
        // property worth pinning. What matters is that a shorter wait is refused and a longer one
        // is allowed.
        assert!(!visibility.wants_trace(1.19));
        assert!(visibility.wants_trace(1.21));
    }

    #[test]
    fn becoming_visible_ramps_up_over_half_a_second() {
        let mut visibility = HaloVisibility::new();
        visibility.observe(0.0, true);
        assert!(close(visibility.brightness(0.0), 0.0));
        assert!(close(visibility.brightness(0.25), 0.5));
        assert!(close(visibility.brightness(0.5), 1.0));
        // Past the end it latches to fully visible and stays there.
        assert!(close(visibility.brightness(0.6), 1.0));
        assert_eq!(visibility.state(), FadeState::Visible);
        assert!(close(visibility.brightness(100.0), 1.0));
    }

    #[test]
    fn becoming_occluded_ramps_down_five_times_faster_than_it_ramps_up() {
        let mut visibility = HaloVisibility::new();
        visibility.observe(0.0, true);
        let _ = visibility.brightness(1.0);
        assert_eq!(visibility.state(), FadeState::Visible);

        visibility.observe(1.0, false);
        assert!(close(visibility.brightness(1.0), 1.0));
        assert!(close(visibility.brightness(1.05), 0.5));
        assert!(close(visibility.brightness(1.1), 0.0));
        assert_eq!(visibility.state(), FadeState::Hidden);
        assert!(close(visibility.brightness(100.0), 0.0));
    }

    #[test]
    fn a_halo_re_occluded_mid_fade_in_turns_around_without_reaching_full_brightness() {
        let mut visibility = HaloVisibility::new();
        visibility.observe(0.0, true);
        assert!(close(visibility.brightness(0.2), 0.4));
        visibility.observe(0.3, false);
        assert!(matches!(visibility.state(), FadeState::FadingOut { .. }));
        // The fade-out restarts from full rather than from the interrupted 0.6, matching the
        // original: the state machine carries no partial-progress term.
        assert!(close(visibility.brightness(0.35), 0.5));
    }

    #[test]
    fn repeating_the_same_observation_does_not_restart_a_fade() {
        let mut visibility = HaloVisibility::new();
        visibility.observe(0.0, true);
        visibility.observe(0.3, true);
        // Still the fade that began at 0.0, so a quarter second in it is halfway -- if the second
        // observation had restarted it, this would read 0.0.
        assert!(close(visibility.brightness(0.25), 0.5));
    }
}
