//! Загрузка документа уровня для точного рекурсивного внешнего архива `.mllev`.

pub mod assets;
pub mod banners;
pub mod camera;
pub mod cursor_draw;
pub mod dds;
pub mod double_click;
pub mod effect_table;
pub mod effects;
pub mod enemy_icons;
pub mod entities;
pub mod gpu;
pub mod grid_pass;
pub mod halo;
pub mod halo_pass;
pub mod hud;
pub mod load_progress;
pub mod mipmap;
pub mod particle_pass;
pub mod particles;
pub mod scene;
pub mod shader;
pub mod shadow_pass;
pub mod skin_pass;
pub mod skybox;
pub mod sounds;
pub mod trace;
pub mod ui;
pub mod ui_overlays;
pub mod ui_pass;
pub mod visibility_cone;
pub mod wave;
pub mod winding;

/// Совместимые пути: читатели документа уровня переехали в слой `data` (`data::level`).
pub use crate::data::level::{basis, document, keyanim, lightmap};
