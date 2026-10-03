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
pub mod activity;
mod ai;
pub use ai::{
    ai_bot, ai_bus, ai_car, ai_civil, ai_inv, ai_node, ai_table, ai_turn, checkpoints, panic,
};
pub mod alignment;
mod gear;
pub use gear::{
    bring, carried, inventory, item_sets, items, loadout, params, slot_drag, slot_view, slots,
    things, trade,
};
pub mod camera_focus;
pub mod camera_input;
pub mod camera_take;
pub mod campaign;
pub mod carrier;
pub mod credits;
pub mod cursor;
pub mod cursor_manager;
pub mod cursors;
pub mod destroyed_memory;
pub mod door_memory;
pub mod doors;
pub mod experience;
pub mod facing;
pub mod flags;
pub mod grid;
pub mod handbook;
pub mod hex;
pub mod hidden_movement;
pub mod hidden_movement_screen;
pub mod hold;
pub mod hotline;
pub mod idle;
pub mod implants;
pub mod interface;
pub mod kills;
pub mod levels;
pub mod levels_dat;
pub mod levelup;
pub mod logic_sounds;
pub mod movement;
pub mod movepoints;
pub mod movies;
pub mod music;
pub mod objects;
pub mod observers;
pub mod options;
pub mod path;
pub mod people;
pub mod pick;
pub mod placement;
pub mod pol;
pub mod random_phrases;
pub mod registry;
pub mod rng;
pub mod saves;
pub mod say;
pub mod screens;
pub mod script_scene;
pub mod sound;
pub mod spawn;
pub mod spawn_runtime;
pub mod squad;
pub mod tips;
pub mod transitions;
pub mod turn;
pub mod turn_ring;
pub mod unit_inv;
pub mod vision;
pub mod world_trace;

/// Совместимые пути: таблицы и словари переехали в слой `data`.
pub use crate::data::{locale, locale2, str_res, table, tables};
