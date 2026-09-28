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

    /// Sample the rotation at `t` (normalized lerp; clamp; empty -> identity quaternion).
    #[must_use]
    pub fn sample_orient(&self, t: f32) -> Quaternion {
        sample(&self.orient, t, |a, b, f| nlerp(*a, *b, f))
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

/// Normalized lerp of two quaternions (cheap, stable for close keys). Flips the second if the dot is
/// negative to take the short path.
fn nlerp(a: Quaternion, b: Quaternion, f: f32) -> Quaternion {
    let dot = a.0[0] * b.0[0] + a.0[1] * b.0[1] + a.0[2] * b.0[2] + a.0[3] * b.0[3];
    let s = if dot < 0.0 { -1.0 } else { 1.0 };
    let mut q = [0.0f32; 4];
    for (i, slot) in q.iter_mut().enumerate() {
        *slot = a.0[i] * (1.0 - f) + b.0[i] * s * f;
    }
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 1e-8 {
        for x in &mut q {
            *x /= len;
        }
    } else {
        q = [0.0, 0.0, 0.0, 1.0];
    }
    Quaternion(q)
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
    /// `[Vis.AnimTrack]`; `duration` = the max keyframe time across all tracks.
    #[must_use]
    pub fn from_repository(repo: &Repository) -> MeshAnim {
        let mut tracks: Vec<AnimTrack> = Vec::new();
        for obj in repo.all() {
            if let Some(v) = obj.as_any().downcast_ref::<VisAnimTrack>() {
                tracks.push(AnimTrack::from_vis(v));
            }
        }
        let duration = tracks
            .iter()
            .map(|t| {
                let a = t.origin.last().map(|k| k.0).unwrap_or(0.0);
                let b = t.orient.last().map(|k| k.0).unwrap_or(0.0);
                a.max(b)
            })
            .fold(0.0f32, f32::max);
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
