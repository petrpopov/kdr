//! M4's character data: the shipped skin and skeleton formats, and the table that decides which
//! animation clip a character plays.
//!
//! These three are `kdgame.exe`'s own formats, not the engine DLLs'. `vis_mesh.dll` loads meshes
//! as `MASCEV04` repositories and contains no `SKN2` string at all; the game parses `.SKIN`/`.SKEL`
//! itself and converts before handing anything to the engine (`crates/vis_mesh/recon/SKN2-FORMAT.md`).

pub mod attachment;
pub mod font;
pub mod font_mgr;
pub mod pose;
pub mod skel;
pub mod skin_mesh;
pub mod skn2;
pub mod species;
pub mod text;
