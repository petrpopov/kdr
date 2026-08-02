#![forbid(unsafe_code)]
//! `vis_mesh` — the engine's RUNTIME mesh + geometry-tracing layer (port of `vis_mesh.dll`).
//!
//! Built on `crates/vis/` (the serializable `[Vis.*]` object model + `mll::algebra` POD types) and
//! `crates/storage/`. It turns loaded mesh assets into a **posable, ray-traceable** runtime object
//! model: `Mesh` (a loaded skin), `MeshPiece` (per-shape traceable geometry), `MeshState` (a posed
//! instance with a per-bone world-matrix tree + `traceRay`/`traceRayWithGroup`), `MeshStateAnim`
//! (keyframe playback), and the `MeshMgr`/`AnimMgr` caches. It touches NO GPU/OS API — pure math +
//! data (the original imports no DDRAW/D3D/GDI). See `recon/RECON.md`.

pub mod anim;
pub mod geometry;
pub mod masce;
pub mod mesh;
pub mod mgr;
pub mod piece;
pub mod render;
pub mod state;

pub use render::{RenderMesh, RenderPiece};
