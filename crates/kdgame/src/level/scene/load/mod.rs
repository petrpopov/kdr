//! Загрузка уровня: конструкторы, статическая геометрия, эффекты, заселение.

mod bodies;
mod constructors;
mod effects;
mod level_entry;
mod node_loaders;
mod options;
mod placement;
mod population;
mod static_level;

pub(in crate::level::scene) use self::bodies::*;
pub(in crate::level::scene) use self::effects::*;
pub use self::options::*;
pub use self::placement::*;
pub(in crate::level::scene) use self::population::*;
pub(in crate::level::scene) use self::static_level::*;
