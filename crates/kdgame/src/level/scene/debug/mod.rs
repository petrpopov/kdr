//! Отладочные доступы `debug_*` к сцене, разложенные по областям.

mod combat;
mod hex_inspector;
pub(in crate::level::scene) use self::hex_inspector::hex_steps;
mod port;
mod state;
mod tactical;
mod ui;
mod world;
