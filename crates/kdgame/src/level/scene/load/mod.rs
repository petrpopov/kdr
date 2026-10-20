//! Загрузка уровня: конструкторы, статическая геометрия, эффекты, заселение.

mod bodies;
mod constructors;
mod effects;
mod fresh_scene;
mod level_entry;
mod node_loaders;
mod options;
mod population;
mod request;
mod restore_bodies;
mod stages;
mod static_level;

pub(in crate::level::scene) use self::bodies::*;
pub(in crate::level::scene) use self::effects::*;
pub use self::options::*;
pub use self::population::msav_import::load_save_file;
#[cfg_attr(
    not(feature = "internals"),
    expect(unused_imports, reason = "публичный путь для тестов и harness")
)]
pub use self::population::msav_import::{import_original_save, Imported};
pub(in crate::level::scene) use self::population::*;
pub use self::request::*;
pub(in crate::level::scene) use self::static_level::*;
