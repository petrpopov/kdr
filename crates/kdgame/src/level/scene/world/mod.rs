//! Мир сцены: объекты, лифты, техника, гибель.

mod bus_routes;
mod carriers;
mod death;
mod dismount;
mod door_chain;
mod figures;
mod interactive;
mod kept_doors;
mod lifts;
mod objects;
mod transport;

pub(in crate::level::scene) use self::carriers::*;
pub use self::death::*;
pub(in crate::level::scene) use self::door_chain::*;
pub(in crate::level::scene) use self::interactive::{InteractiveObject, Lock};
pub(in crate::level::scene) use self::lifts::*;
pub(in crate::level::scene) use self::objects::*;
