//! Ввод сцены: клавиши, курсор, подсказки.

mod cursor;
mod cursor_hints;
mod events;
mod keymap;
mod keys;
mod swallowed;

#[cfg(test)]
pub(in crate::level::scene) use self::events::HotKey;
pub(in crate::level::scene) use self::keymap::*;
pub(in crate::level::scene) use self::keys::*;
