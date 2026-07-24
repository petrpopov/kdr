//! `Vis::MeshMgr` / `Vis::AnimMgr` (RECON §2) — the mesh + animation caches. `embed_*` inserts a
//! parsed asset; `get_*` returns the shared handle. File-locating is abstracted behind `MeshSource`
//! (wired to `mll_fs::system` in the game); as owned values, not global singletons.

use crate::anim::{AnimLoadError, MeshAnim};
use crate::mesh::{Mesh, MeshLoadError};
use std::collections::HashMap;
use std::rc::Rc;

/// A source of raw asset bytes by name/path (the `mll_fs` seam). Return `None` if not found.
pub trait MeshSource {
    fn read(&self, path: &str) -> Option<Vec<u8>>;
}

/// The mesh cache.
#[derive(Default)]
pub struct MeshMgr {
    meshes: HashMap<String, Rc<Mesh>>,
}

impl MeshMgr {
    #[must_use]
    pub fn new() -> Self {
        MeshMgr::default()
    }
    /// Load `bytes` as a `MASCEV04` mesh repository, cache under `name`, return the shared handle.
    ///
    /// # Errors
    /// [`MeshLoadError`] if `bytes` is not a well-formed `MASCEV04` mesh repository.
    pub fn embed_mesh(&mut self, name: &str, bytes: &[u8]) -> Result<Rc<Mesh>, MeshLoadError> {
        let mesh = Rc::new(Mesh::from_masce(bytes)?);
        self.meshes.insert(name.to_string(), Rc::clone(&mesh));
        Ok(mesh)
    }
    /// Load `path` through `src` (if not already cached), parse, cache under `path`.
    ///
    /// # Errors
    /// [`MeshMgrError::NotFound`] if `src` has no bytes for `path`; [`MeshMgrError::Parse`] if those
    /// bytes are not a well-formed `MASCEV04` mesh repository.
    pub fn load_mesh(
        &mut self,
        path: &str,
        src: &dyn MeshSource,
    ) -> Result<Rc<Mesh>, MeshMgrError> {
        if let Some(m) = self.meshes.get(path) {
            return Ok(Rc::clone(m));
        }
        let bytes = src
            .read(path)
            .ok_or_else(|| MeshMgrError::NotFound(path.to_string()))?;
        self.embed_mesh(path, &bytes).map_err(MeshMgrError::Parse)
    }
    #[must_use]
    pub fn get_mesh(&self, name: &str) -> Option<Rc<Mesh>> {
        self.meshes.get(name).map(Rc::clone)
    }
    #[must_use]
    pub fn has_mesh(&self, name: &str) -> bool {
        self.meshes.contains_key(name)
    }
    pub fn remove_mesh(&mut self, name: &str) -> bool {
        self.meshes.remove(name).is_some()
    }
}

/// The animation cache.
#[derive(Default)]
pub struct AnimMgr {
    anims: HashMap<String, Rc<MeshAnim>>,
}

impl AnimMgr {
    #[must_use]
    pub fn new() -> Self {
        AnimMgr::default()
    }
    /// Load `bytes` as a `MASCEV04` animation repository, cache under `name`, return the handle.
    ///
    /// # Errors
    /// [`AnimLoadError`] if `bytes` is not a well-formed `MASCEV04` animation repository.
    pub fn embed_anim(&mut self, name: &str, bytes: &[u8]) -> Result<Rc<MeshAnim>, AnimLoadError> {
        let anim = Rc::new(MeshAnim::from_masce(bytes)?);
        self.anims.insert(name.to_string(), Rc::clone(&anim));
        Ok(anim)
    }
    /// Load `path` through `src` (if not already cached), parse, cache under `path`.
    ///
    /// # Errors
    /// [`AnimMgrError::NotFound`] if `src` has no bytes for `path`; [`AnimMgrError::Parse`] if those
    /// bytes are not a well-formed `MASCEV04` animation repository.
    pub fn load_anim(
        &mut self,
        path: &str,
        src: &dyn MeshSource,
    ) -> Result<Rc<MeshAnim>, AnimMgrError> {
        if let Some(a) = self.anims.get(path) {
            return Ok(Rc::clone(a));
        }
        let bytes = src
            .read(path)
            .ok_or_else(|| AnimMgrError::NotFound(path.to_string()))?;
        self.embed_anim(path, &bytes).map_err(AnimMgrError::Parse)
    }
    #[must_use]
    pub fn get_anim(&self, name: &str) -> Option<Rc<MeshAnim>> {
        self.anims.get(name).map(Rc::clone)
    }
    #[must_use]
    pub fn has_anim(&self, name: &str) -> bool {
        self.anims.contains_key(name)
    }
    pub fn remove_anim(&mut self, name: &str) -> bool {
        self.anims.remove(name).is_some()
    }
}

/// `MeshMgrError`/`MeshLoadFailureError` (RECON §2).
#[derive(Debug)]
pub enum MeshMgrError {
    NotFound(String),
    Parse(MeshLoadError),
}
/// `AnimMgrError`/`AnimLoadFailureError` (RECON §2).
#[derive(Debug)]
pub enum AnimMgrError {
    NotFound(String),
    Parse(AnimLoadError),
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MapSource(HashMap<String, Vec<u8>>);
    impl MeshSource for MapSource {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            self.0.get(path).cloned()
        }
    }

    fn min_masce() -> Vec<u8> {
        // A minimal real-format MASCEV04 mesh repo (one node, one triangle piece), built with the vis
        // crate (crate::mesh::test_support::synth_mesh_bytes) — the exact bytes Mesh::from_masce reads.
        crate::mesh::test_support::synth_mesh_bytes(crate::mesh::test_support::IDENTITY16, &[])
    }

    fn min_anim() -> Vec<u8> {
        // A minimal real-format MASCEV04 anim repo (one [Vis.AnimTrack], origin 0->20 over ticks 0..2),
        // built with the vis crate — the exact bytes MeshAnim::from_masce reads.
        use mll_core::io::ObinStream;
        use storage::registry::Registry;
        use storage::repository::Repository;
        use vis::algebra::Point3;
        use vis::animtrack::{AnimTrack, Key};
        let mut reg = Registry::new();
        vis::register_all(&mut reg);
        let mut repo = Repository::new(crate::anim::ANIM_TAG);
        repo.add_object(Box::new(AnimTrack {
            class: reg.class_by_name("[Vis.AnimTrack]").unwrap(),
            node_name: "root".into(),
            origin_anim: vec![
                Key {
                    time: 0,
                    value: Point3([0.0, 0.0, 0.0]),
                },
                Key {
                    time: 2,
                    value: Point3([20.0, 0.0, 0.0]),
                },
            ],
            orient_anim: vec![],
        }));
        let mut w = ObinStream::new();
        repo.store(&mut w, |c| reg.info(c).name.as_str());
        w.into_bytes()
    }

    #[test]
    fn embed_get_has_remove() {
        let mut mgr = MeshMgr::new();
        assert!(!mgr.has_mesh("bik14"));
        let m = mgr.embed_mesh("bik14", &min_masce()).unwrap();
        assert_eq!(Rc::strong_count(&m), 2); // ours + the cache's
        assert!(mgr.has_mesh("bik14"));
        assert!(mgr.get_mesh("bik14").is_some());
        assert!(mgr.remove_mesh("bik14"));
        assert!(!mgr.has_mesh("bik14"));
    }

    #[test]
    fn load_mesh_uses_the_source_then_caches() {
        let mut files = HashMap::new();
        files.insert("char/bik14.masce".to_string(), min_masce());
        let src = MapSource(files);
        let mut mgr = MeshMgr::new();
        let a = mgr.load_mesh("char/bik14.masce", &src).unwrap();
        let b = mgr.load_mesh("char/bik14.masce", &src).unwrap(); // second time: from cache
        assert!(Rc::ptr_eq(&a, &b));
        assert!(matches!(
            mgr.load_mesh("missing.masce", &src),
            Err(MeshMgrError::NotFound(_))
        ));
    }

    #[test]
    fn anim_mgr_embed_load_get_has_remove() {
        let mut mgr = AnimMgr::new();
        assert!(!mgr.has_anim("walk"));
        let a = mgr.embed_anim("walk", &min_anim()).unwrap();
        assert_eq!(Rc::strong_count(&a), 2); // ours + the cache's
        assert!(mgr.has_anim("walk"));
        assert!((mgr.get_anim("walk").unwrap().duration - 2.0).abs() < 1e-6);
        // load via a source: first from the source, second from the cache (same Rc).
        let mut files = HashMap::new();
        files.insert("anims/walk.masce".to_string(), min_anim());
        let src = MapSource(files);
        let x = mgr.load_anim("anims/walk.masce", &src).unwrap();
        let y = mgr.load_anim("anims/walk.masce", &src).unwrap();
        assert!(Rc::ptr_eq(&x, &y));
        assert!(matches!(
            mgr.load_anim("missing.masce", &src),
            Err(AnimMgrError::NotFound(_))
        ));
        assert!(mgr.remove_anim("walk"));
        assert!(!mgr.has_anim("walk"));
    }
}
