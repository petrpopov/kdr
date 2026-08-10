//! Game logic: the data-driven half of `kdgame.exe`.
//!
//! Almost every subsystem of the original is an interpreter of its own table, so M3 starts here:
//! the readers for `Scripts/Logic/*.txt`, the tactical `.grid` files and the level graph. Nothing
//! in this module renders or simulates — most of it turns shipped data into typed values as-is;
//! [`hex`] and [`path`] are the exceptions. [`hex`] derives neighbour/passability/world-coordinate
//! facts from a parsed [`grid::Grid`] and, via [`hex::seal_solid_hexes`]/[`hex::SealedGrid`],
//! mutates one to match the loader's own post-load normalization pass; [`path`] runs the tactical
//! wave search (`PassFieldCalcer`/`PathCalcer`/`AccessibilityCalcer`) over the result. [`unit_inv`]
//! reads `Scripts/pol/unit_inv.txt` (its own file shape, outside `Scripts/Logic/`) and
//! [`movepoints`] turns it, plus a [`people::PeopleTables`] row, into movement-point arithmetic:
//! per-hex cost, turn-start MP, route pricing, turn/stance-change cost.

pub mod accuracy;
pub mod activity;
pub mod ai_bot;
pub mod ai_bus;
pub mod ai_civil;
pub mod ai_node;
pub mod ai_table;
pub mod ai_turn;
pub mod alignment;
pub mod attack;
pub mod blast;
pub mod carried;
pub mod checkpoints;
pub mod cursor_manager;
pub mod damage;
pub mod death;
pub mod doors;
pub mod explosion;
pub mod facing;
pub mod grenade;
pub mod grid;
pub mod health;
pub mod hex;
pub mod hidden_movement;
pub mod hit_zone;
pub mod hold;
pub mod idle;
pub mod implants;
pub mod inventory;
pub mod item_sets;
pub mod items;
pub mod levels;
pub mod loadout;
pub mod movement;
pub mod movepoints;
pub mod objects;
pub mod panic;
pub mod params;
pub mod path;
pub mod people;
pub mod pick;
pub mod rng;
pub mod shoot_activity;
pub mod shot;
pub mod sound;
pub mod spawn;
pub mod spawn_runtime;
pub mod squad;
pub mod str_res;
pub mod table;
pub mod tables;
pub mod things;
pub mod transitions;
pub mod treatment;
pub mod turn;
pub mod turn_ring;
pub mod unit_inv;
pub mod vision;
pub mod world_trace;
