//! Данные персонажей: поставочные форматы скина и скелета и таблица, решающая, какой клип анимации играет персонаж.
//!
//! Эти три — собственные форматы `kdgame.exe`, а не DLL движка. `vis_mesh.dll` грузит меши как репозитории `MASCEV04` и вовсе не содержит строки `SKN2`; игра сама разбирает `.SKIN`/`.SKEL` и преобразует, прежде чем что-то отдать движку (`crates/vis_mesh/recon/SKN2-FORMAT.md`).

pub mod attachment;
pub mod font;
pub mod font_hd;
pub mod font_mgr;
pub mod pose;
pub mod skel;
pub mod skin_mesh;
pub mod skn2;
pub mod species;
pub mod text;
