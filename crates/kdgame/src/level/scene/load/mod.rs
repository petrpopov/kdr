//! Загрузка уровня: конструкторы, статическая геометрия, эффекты, заселение.

mod bodies;
mod constructors;
mod effects;
mod fresh_scene;
mod level_entry;
mod node_loaders;
mod options;
mod population;
mod stages;
mod static_level;

pub(in crate::level::scene) use self::bodies::*;
pub(in crate::level::scene) use self::effects::*;
pub use self::options::*;
pub(in crate::level::scene) use self::population::*;
pub(in crate::level::scene) use self::static_level::*;

/// Расстановка тел переехала в `logic::placement`; старый путь для сцены.
pub use crate::logic::placement::*;
