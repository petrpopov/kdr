//! `Vis::MeshAnim` (RECON §2) — a loaded animation asset: its own `MAANIV01` `Storage::Repository`
//! of `[Vis.AnimTrack]` objects (RECON §2: "`MeshAnim` = its own `Storage::Repository` of
//! `AnimTrack`s"). PURE REUSE of `storage` + `vis::animtrack::AnimTrack` — NOT a bespoke byte parser.
//! The shipped `.SKEL` is kdgame's raw format (kdgame converts it to `MAANIV01` before `vis_mesh` sees
//! it); that conversion + the `.SKEL` parser are deferred to the kdgame port. `MeshStateAnim` (Task
//! 12) drives a `MeshState` from these tracks.

use storage::registry::Registry;
use storage::repository::Repository;
use storage::StorageError;
use vis::algebra::{Point3, Quaternion, Vector3};
use vis::animtrack::AnimTrack as VisAnimTrack;

/// The `Storage::Repository` tag an animation repository carries: `MAANIV01`. The original's
/// `MeshAnim` ctor (vis_mesh.dll @0x1000A710, image base 0x10000000) constructs its inner
/// repository as `Storage::Repository::Repository(this+0x10, "MAANIV01")` [ДИЗ] — the ANIM repo
/// tag is NOT the mesh repo's `MASCEV04` (mesh.rs `MASCE_TAG`), even though both use the same
/// Storage container format. No `MAANIV01` file ships (0 in the delivery); verified against the
/// ctor, not data.
pub const ANIM_TAG: &str = "MAANIV01";

/// One node's runtime animation track: origin (translation) + orient (rotation) keyframes. Converted
/// from `vis::animtrack::AnimTrack` (whose keys carry `u32` tick times) to `f32` times for
/// interpolation — same data, runtime-friendly time (the tick->seconds scale is a kdgame-side detail,
/// deferred; the player supplies `t` in the same units).
#[derive(Debug, Clone, PartialEq)]
pub struct AnimTrack {
    pub node_name: String,
    pub origin: Vec<(f32, Point3)>,
    pub orient: Vec<(f32, Quaternion)>,
}

impl AnimTrack {
    fn from_vis(v: &VisAnimTrack) -> AnimTrack {
        AnimTrack {
            node_name: v.node_name.clone(),
            origin: v
                .origin_anim
                .iter()
                .map(|k| (k.time as f32, k.value))
                .collect(),
            orient: v
                .orient_anim
                .iter()
                .map(|k| (k.time as f32, k.value))
                .collect(),
        }
    }

    /// Sample the translation at `t` (linear interp; clamp to the endpoints; empty -> zero).
    #[must_use]
    pub fn sample_origin(&self, t: f32) -> Vector3 {
        match sample(&self.origin, t, |a, b, f| {
            Point3([
                a.0[0] + (b.0[0] - a.0[0]) * f,
                a.0[1] + (b.0[1] - a.0[1]) * f,
                a.0[2] + (b.0[2] - a.0[2]) * f,
            ])
        }) {
            Some(p) => Vector3(p.0),
            None => Vector3([0.0, 0.0, 0.0]),
        }
    }

    /// Sample the rotation at `t` (SLERP on the unit sphere; clamp; empty -> identity quaternion).
    #[must_use]
    pub fn sample_orient(&self, t: f32) -> Quaternion {
        sample(&self.orient, t, |a, b, f| slerp(*a, *b, f))
            .unwrap_or(Quaternion([0.0, 0.0, 0.0, 1.0]))
    }
}

/// Generic keyframe sampler: clamp to endpoints, else lerp between the bracketing keys via `mix`.
fn sample<T: Copy>(keys: &[(f32, T)], t: f32, mix: impl Fn(&T, &T, f32) -> T) -> Option<T> {
    if keys.is_empty() {
        return None;
    }
    if t <= keys[0].0 {
        return Some(keys[0].1);
    }
    let last = keys.len() - 1;
    if t >= keys[last].0 {
        return Some(keys[last].1);
    }
    for w in keys.windows(2) {
        let (t0, a) = w[0];
        let (t1, b) = w[1];
        if t >= t0 && t <= t1 {
            let f = if t1 > t0 { (t - t0) / (t1 - t0) } else { 0.0 };
            return Some(mix(&a, &b, f));
        }
    }
    Some(keys[last].1)
}

/// Spherical lerp of two quaternions — the original's orient evaluation [ДИЗ: chain
/// `sub_10014DF0` -> `sub_10014A50` -> `sub_100152C0`, vis_mesh.dll, image base 0x10000000]:
/// textbook SLERP — dot, flip `b` when `dot < 0` (short path), and when `1 - |dot| >= 0.001`
/// weights `sin((1-t)·θ)/sin(θ)` and `sin(t·θ)/sin(θ)` with `θ = acos(|dot|)`; otherwise a plain
/// linear fallback. No renormalization (unit inputs stay on the sphere in the SLERP branch).
fn slerp(a: Quaternion, b: Quaternion, f: f32) -> Quaternion {
    let mut dot = a.0[0] * b.0[0] + a.0[1] * b.0[1] + a.0[2] * b.0[2] + a.0[3] * b.0[3];
    let mut b = b;
    if dot < 0.0 {
        b = Quaternion([-b.0[0], -b.0[1], -b.0[2], -b.0[3]]);
        dot = -dot;
    }
    let (s0, s1) = if 1.0 - dot >= 0.001 {
        let theta = dot.acos();
        let sin_theta = theta.sin();
        (
            ((1.0 - f) * theta).sin() / sin_theta,
            (f * theta).sin() / sin_theta,
        )
    } else {
        (1.0 - f, f)
    };
    Quaternion([
        a.0[0] * s0 + b.0[0] * s1,
        a.0[1] * s0 + b.0[1] * s1,
        a.0[2] * s0 + b.0[2] * s1,
        a.0[3] * s0 + b.0[3] * s1,
    ])
}

/// A loaded animation asset (a `MAANIV01` repository of `[Vis.AnimTrack]`s).
#[derive(Debug, Clone, PartialEq)]
pub struct MeshAnim {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<AnimTrack>,
}

/// Failure to load an animation: the underlying `MAANIV01` `Repository::restore` failed.
#[derive(Debug)]
pub enum AnimLoadError {
    Restore(StorageError),
}

impl MeshAnim {
    /// Load an animation from `MAANIV01` `Storage::Repository` bytes: restore the `[Vis.AnimTrack]`
    /// objects through the typed registry, then wrap them (RECON §2). The asset `name` is set by the
    /// caller (`AnimMgr::embed_anim`); the repo carries no top-level name.
    ///
    /// # Errors
    /// [`AnimLoadError::Restore`] if the byte stream is not a well-formed `MAANIV01` repository.
    pub fn from_masce(bytes: &[u8]) -> Result<MeshAnim, AnimLoadError> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut r = mll_core::io::IbinStream::new(bytes);
        let repo = Repository::restore(&mut r, ANIM_TAG, &reg).map_err(AnimLoadError::Restore)?;
        Ok(MeshAnim::from_repository(&repo))
    }

    /// Build from an already-restored `MAANIV01` animation repository: one runtime `AnimTrack` per
    /// `[Vis.AnimTrack]`. `duration` [ДИЗ] is what the original's ctor stores at this+0x44 via
    /// `getDuration` @0x100069C0: the FIRST repository object's `originAnim` span —
    /// `last.time − first.time` (0 for an empty originAnim); it is NOT a max over all tracks.
    #[must_use]
    pub fn from_repository(repo: &Repository) -> MeshAnim {
        let mut tracks: Vec<AnimTrack> = Vec::new();
        for obj in repo.all() {
            if let Some(v) = obj.as_any().downcast_ref::<VisAnimTrack>() {
                tracks.push(AnimTrack::from_vis(v));
            }
        }
        let duration = repo
            .all()
            .next()
            .and_then(|obj| obj.as_any().downcast_ref::<VisAnimTrack>())
            .map_or(0.0, |first| {
                match (first.origin_anim.first(), first.origin_anim.last()) {
                    (Some(a), Some(b)) => (b.time as f32) - (a.time as f32),
                    _ => 0.0, // empty originAnim -> 0
                }
            });
        MeshAnim {
            name: String::new(),
            duration,
            tracks,
        }
    }

    #[must_use]
    pub fn track_for(&self, node_name: &str) -> Option<&AnimTrack> {
        self.tracks.iter().find(|t| t.node_name == node_name)
    }
}

/// `Vis::MeshStateAnim` (RECON §2) — binds an animation to a posed state and drives it. Thin wrapper
/// over `MeshState::apply_anim`: holds the current time + the shared `MeshAnim`.
#[derive(Debug, Clone)]
pub struct MeshStateAnim {
    pub anim: std::rc::Rc<MeshAnim>,
    pub time: f32,
}

impl MeshStateAnim {
    #[must_use]
    pub fn new(anim: std::rc::Rc<MeshAnim>) -> Self {
        MeshStateAnim { anim, time: 0.0 }
    }
    /// Advance to absolute time `t` and pose `state` (RECON §5d: recompose bones, leave OBB stale).
    pub fn update(&mut self, state: &mut crate::state::MeshState, t: f32) {
        self.time = t;
        state.apply_anim(&self.anim, t);
    }
    #[must_use]
    pub fn current_time(&self) -> f32 {
        self.time
    }
    #[must_use]
    pub fn duration(&self) -> f32 {
        self.anim.duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mll_core::io::ObinStream;
    use vis::animtrack::Key;

    /// Build a `MAANIV01` animation repo (one `[Vis.AnimTrack]`) with the `vis` crate -> bytes.
    fn synth_anim_bytes() -> Vec<u8> {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut repo = Repository::new(ANIM_TAG);
        repo.add_object(Box::new(VisAnimTrack {
            class: reg.class_by_name("[Vis.AnimTrack]").unwrap(),
            node_name: "root".into(),
            origin_anim: vec![
                Key {
                    time: 0,
                    value: Point3([0.0, 0.0, 0.0]),
                },
                Key {
                    time: 1,
                    value: Point3([10.0, 0.0, 0.0]),
                },
            ],
            orient_anim: vec![Key {
                time: 0,
                value: Quaternion([0.0, 0.0, 0.0, 1.0]),
            }],
        }));
        let mut w = ObinStream::new();
        repo.store(&mut w, |c| reg.info(c).name.as_str());
        w.into_bytes()
    }

    fn track() -> AnimTrack {
        AnimTrack {
            node_name: "root".into(),
            origin: vec![
                (0.0, Point3([0.0, 0.0, 0.0])),
                (1.0, Point3([10.0, 0.0, 0.0])),
            ],
            orient: vec![(0.0, Quaternion([0.0, 0.0, 0.0, 1.0]))],
        }
    }

    /// One track spec for [`track_repo`]: (node name, origin keys, orient keys).
    type TrackSpec<'a> = (&'a str, &'a [(u32, Point3)], &'a [(u32, Quaternion)]);

    /// A `MAANIV01` repository of `[Vis.AnimTrack]`s with the given per-track key lists, in order
    /// (object order is what the duration formula reads).
    fn track_repo(specs: &[TrackSpec<'_>]) -> Repository {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut repo = Repository::new(ANIM_TAG);
        for (name, origin, orient) in specs {
            repo.add_object(Box::new(VisAnimTrack {
                class: reg.class_by_name("[Vis.AnimTrack]").unwrap(),
                node_name: (*name).into(),
                origin_anim: origin
                    .iter()
                    .map(|(t, v)| Key {
                        time: *t,
                        value: *v,
                    })
                    .collect(),
                orient_anim: orient
                    .iter()
                    .map(|(t, v)| Key {
                        time: *t,
                        value: *v,
                    })
                    .collect(),
            }));
        }
        repo
    }

    #[test]
    fn duration_spans_the_first_origin_track_not_absolute_times() {
        // [ДИЗ] getDuration @0x100069C0: first object's originAnim last − first. Keys 10..25
        // (and a longer orient tail of 40) must give 15 — the SPAN, not the max absolute time.
        let repo = track_repo(&[
            (
                "root",
                &[(10, Point3([0.0, 0.0, 0.0])), (25, Point3([1.0, 0.0, 0.0]))],
                &[
                    (0, Quaternion([0.0, 0.0, 0.0, 1.0])),
                    (40, Quaternion([0.0, 0.0, 0.0, 1.0])),
                ],
            ),
            ("other", &[(0, Point3([0.0, 0.0, 0.0]))], &[]),
        ]);
        let anim = MeshAnim::from_repository(&repo);
        assert!((anim.duration - 15.0).abs() < 1e-6, "got {}", anim.duration);
    }

    #[test]
    fn duration_reads_only_the_first_object_not_a_max_over_tracks() {
        // The old port formula took the max last-key across ALL tracks (100 here); the original
        // reads only the FIRST repository object (0..5 -> 5).
        let repo = track_repo(&[
            (
                "first",
                &[(0, Point3([0.0, 0.0, 0.0])), (5, Point3([1.0, 0.0, 0.0]))],
                &[],
            ),
            (
                "second",
                &[(0, Point3([0.0, 0.0, 0.0])), (100, Point3([2.0, 0.0, 0.0]))],
                &[],
            ),
        ]);
        let anim = MeshAnim::from_repository(&repo);
        assert!((anim.duration - 5.0).abs() < 1e-6, "got {}", anim.duration);
    }

    #[test]
    fn duration_of_an_empty_first_origin_is_zero() {
        // Empty originAnim on the first object -> 0, whatever the orient keys or later tracks hold.
        let repo = track_repo(&[
            (
                "first",
                &[],
                &[
                    (0, Quaternion([0.0, 0.0, 0.0, 1.0])),
                    (30, Quaternion([0.0, 0.0, 0.0, 1.0])),
                ],
            ),
            (
                "second",
                &[(0, Point3([0.0, 0.0, 0.0])), (50, Point3([1.0, 0.0, 0.0]))],
                &[],
            ),
        ]);
        let anim = MeshAnim::from_repository(&repo);
        assert_eq!(anim.duration, 0.0);
        // and an empty repository is 0 too.
        assert_eq!(MeshAnim::from_repository(&track_repo(&[])).duration, 0.0);
    }

    #[test]
    fn origin_interpolates_and_clamps() {
        let t = track();
        assert_eq!(t.sample_origin(0.0), Vector3([0.0, 0.0, 0.0]));
        assert_eq!(t.sample_origin(0.5), Vector3([5.0, 0.0, 0.0])); // midpoint
        assert_eq!(t.sample_origin(1.0), Vector3([10.0, 0.0, 0.0]));
        assert_eq!(t.sample_origin(2.0), Vector3([10.0, 0.0, 0.0])); // clamp past end
    }

    #[test]
    fn empty_track_returns_neutral() {
        let e = AnimTrack {
            node_name: "x".into(),
            origin: vec![],
            orient: vec![],
        };
        assert_eq!(e.sample_origin(0.3), Vector3([0.0, 0.0, 0.0]));
        assert_eq!(e.sample_orient(0.3), Quaternion([0.0, 0.0, 0.0, 1.0]));
    }

    /// f32 quaternion comparison (only sin/cos rounding may differ).
    fn assert_q_close(actual: Quaternion, expected: [f32; 4]) {
        for (x, e) in actual.0.iter().zip(expected.iter()) {
            assert!((x - e).abs() < 1e-5, "component: {x} vs {e}");
        }
    }

    #[test]
    fn slerp_quarter_arc_stays_on_the_sphere_where_nlerp_left_it() {
        // identity -> 180° about x: dot = 0 -> SLERP branch, θ = π/2, f = 0.25 gives weights
        // sin(3π/8), sin(π/8) -> (sin 22.5°, 0, 0, cos 22.5°). nlerp at the same point lands at
        // (0.31624, 0, 0, 0.94868) — off the arc; this pins the spherical path.
        let q = slerp(
            Quaternion([0.0, 0.0, 0.0, 1.0]),
            Quaternion([1.0, 0.0, 0.0, 0.0]),
            0.25,
        );
        assert_q_close(q, [0.38268343, 0.0, 0.0, 0.9238795]);
        let len = (q.0[0] * q.0[0] + q.0[1] * q.0[1] + q.0[2] * q.0[2] + q.0[3] * q.0[3]).sqrt();
        assert!((len - 1.0).abs() < 1e-6, "slerp result must be unit: {len}");
    }

    #[test]
    fn slerp_equatorial_midpoint_is_the_half_rotation() {
        // identity -> 90° about z: dot = cos 45°, θ = 45°; the midpoint is the 45° rotation
        // (0, 0, sin 22.5°, cos 22.5°). Endpoints return the keys untouched.
        let a = Quaternion([0.0, 0.0, 0.0, 1.0]);
        let b = Quaternion([0.0, 0.0, 0.70710677, 0.70710677]);
        assert_q_close(slerp(a, b, 0.5), [0.0, 0.0, 0.38268343, 0.9238795]);
        assert_q_close(slerp(a, b, 0.0), [0.0, 0.0, 0.0, 1.0]);
        assert_q_close(slerp(a, b, 1.0), [0.0, 0.0, 0.70710677, 0.70710677]);
    }

    #[test]
    fn slerp_flips_a_negative_dot_to_the_short_path() {
        // b is the NEGATED 60°-about-x quaternion (dot = −cos 30° < 0): the original flips b and
        // interpolates toward (0.5, 0, 0, √3/2) — the midpoint is the 30° rotation
        // (sin 15°, 0, 0, cos 15°), not the long way around through the antipode.
        let q = slerp(
            Quaternion([0.0, 0.0, 0.0, 1.0]),
            Quaternion([-0.5, 0.0, 0.0, -0.86602545]),
            0.5,
        );
        assert_q_close(q, [0.25881905, 0.0, 0.0, 0.9659258]);
    }

    #[test]
    fn slerp_close_quaternions_take_the_linear_fallback() {
        // 1 − dot = 1 − cos 2° ≈ 6.1e−4 < 0.001: the plain linear branch, midpoint = lerp average.
        let a = Quaternion([0.0, 0.0, 0.0, 1.0]);
        let b = Quaternion([0.0, 0.0, 0.034899496, 0.99939084]);
        assert_q_close(slerp(a, b, 0.5), [0.0, 0.0, 0.017449748, 0.9996954]);
        // and the antipode of identity flips to dot = +1: also linear, identity at any t.
        assert_q_close(
            slerp(a, Quaternion([0.0, 0.0, 0.0, -1.0]), 0.7),
            [0.0, 0.0, 0.0, 1.0],
        );
    }

    #[test]
    fn slerp_identity_pair_is_identity() {
        let a = Quaternion([0.0, 0.0, 0.0, 1.0]);
        assert_q_close(slerp(a, a, 0.3), [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn sample_orient_slerps_between_keys() {
        // Wiring: the sampler feeds bracketing orient keys to slerp — 90°-about-z pair, midpoint
        // sampled through the public API.
        let t = AnimTrack {
            node_name: "root".into(),
            origin: vec![],
            orient: vec![
                (0.0, Quaternion([0.0, 0.0, 0.0, 1.0])),
                (1.0, Quaternion([0.0, 0.0, 0.70710677, 0.70710677])),
            ],
        };
        assert_q_close(t.sample_orient(0.5), [0.0, 0.0, 0.38268343, 0.9238795]);
    }

    #[test]
    fn anim_repo_tag_is_maaniv01() {
        // [ДИЗ] vis_mesh.dll MeshAnim ctor @0x1000A710 (image base 0x10000000) builds its inner
        // repository as Storage::Repository::Repository(this+0x10, "MAANIV01") — pinned by this
        // constant, distinct from the mesh repo tag MASCEV04.
        assert_eq!(ANIM_TAG, "MAANIV01");
        assert_ne!(ANIM_TAG, crate::mesh::MASCE_TAG);
    }

    #[test]
    fn from_masce_loads_a_synthetic_anim_repo() {
        // Real-format MAANIV01 anim repo ([Vis.AnimTrack]) built with the vis crate — the hermetic
        // stand-in for a real .masce anim (none ship; .SKEL is kdgame's — Grounded fact 5).
        let anim = MeshAnim::from_masce(&synth_anim_bytes()).unwrap();
        assert_eq!(anim.tracks.len(), 1);
        let tr = anim.track_for("root").unwrap();
        assert_eq!(tr.origin.len(), 2);
        assert_eq!(tr.origin[1], (1.0, Point3([10.0, 0.0, 0.0])));
        assert_eq!(tr.orient.len(), 1);
        assert_eq!(anim.duration, 1.0); // max key time (ticks -> f32)
    }

    #[test]
    fn bad_tag_is_a_load_error() {
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut w = ObinStream::new();
        Repository::new("NOTMASCE").store(&mut w, |c| reg.info(c).name.as_str());
        assert!(matches!(
            MeshAnim::from_masce(&w.into_bytes()),
            Err(AnimLoadError::Restore(_))
        ));
    }
}
