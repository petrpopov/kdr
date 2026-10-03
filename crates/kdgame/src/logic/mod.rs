//! Game logic: the data-driven half of `kdgame.exe`.
//!
//! Readers for `Scripts/Logic/*.txt`, the tactical `.grid` files and the level graph, mostly turning
//! shipped data into typed values as-is. [`hex`] derives neighbour/passability/world-coordinate facts
//! from a [`grid::Grid`] (and normalises it like the loader, [`hex::seal_solid_hexes`]); [`path`] runs
//! the tactical wave search over it. [`unit_inv`] reads `Scripts/pol/unit_inv.txt`; [`movepoints`]
//! turns it plus a [`people::PeopleTables`] row into movement-point arithmetic.

mod combat;
pub use combat::{
    accuracy, attack, blast, damage, death, explosion, grenade, hack, health, hit_zone,
    shoot_activity, shot, throw_activity, treatment,
};
mod motion;
pub use motion::{activity, facing, hold, idle, movement, movepoints, path};
mod ai;
pub use ai::{
    ai_bot, ai_bus, ai_car, ai_civil, ai_inv, ai_node, ai_table, ai_turn, checkpoints, panic,
};
mod units;
pub use units::{
    alignment, carrier, experience, implants, levelup, observers, people, placement, registry,
    squad, unit_inv,
};
mod gear;
pub use gear::{
    bring, carried, inventory, item_sets, items, loadout, params, slot_drag, slot_view, slots,
    things, trade,
};
pub mod camera_focus;
pub mod camera_input;
pub mod camera_take;
mod session;
pub use session::{
    campaign, hidden_movement, kills, levels, levels_dat, saves, spawn, spawn_runtime, turn,
    turn_ring,
};
pub mod credits;
pub mod cursor;
pub mod cursor_manager;
pub mod cursors;
mod world;
pub use world::{
    destroyed_memory, door_memory, doors, grid, hex, objects, pick, transitions, vision,
    world_trace,
};
mod audio;
pub mod flags;
pub mod handbook;
pub mod hidden_movement_screen;
pub mod hotline;
pub mod interface;
pub use audio::{logic_sounds, music, sound};
pub mod movies;
pub mod options;
pub mod pol;
pub mod random_phrases;
pub mod rng;
pub mod say;
pub mod screens;
pub mod script_scene;
pub mod tips;

/// Совместимые пути: таблицы и словари переехали в слой `data`.
pub use crate::data::{locale, locale2, str_res, table, tables};
