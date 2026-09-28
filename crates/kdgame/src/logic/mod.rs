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
pub mod ai_car;
pub mod ai_civil;
pub mod ai_inv;
pub mod ai_node;
pub mod ai_table;
pub mod ai_turn;
pub mod alignment;
pub mod attack;
pub mod blast;
pub mod bring;
pub mod camera_focus;
pub mod camera_input;
pub mod camera_take;
pub mod campaign;
pub mod carried;
pub mod carrier;
pub mod checkpoints;
pub mod credits;
pub mod cursor;
pub mod cursor_manager;
pub mod cursors;
pub mod damage;
pub mod death;
pub mod destroyed_memory;
pub mod door_memory;
pub mod doors;
pub mod experience;
pub mod explosion;
pub mod facing;
pub mod flags;
pub mod grenade;
pub mod grid;
pub mod hack;
pub mod handbook;
pub mod health;
pub mod hex;
pub mod hidden_movement;
pub mod hidden_movement_screen;
pub mod hit_zone;
pub mod hold;
pub mod hotline;
pub mod idle;
pub mod implants;
pub mod interface;
pub mod inventory;
pub mod item_sets;
pub mod items;
pub mod kills;
pub mod levels;
pub mod levels_dat;
pub mod levelup;
pub mod loadout;
pub mod locale;
pub mod locale2;
pub mod logic_sounds;
pub mod movement;
pub mod movepoints;
pub mod movies;
pub mod music;
pub mod objects;
pub mod observers;
pub mod options;
pub mod panic;
pub mod params;
pub mod path;
pub mod people;
pub mod pick;
pub mod pol;
pub mod random_phrases;
pub mod registry;
pub mod rng;
pub mod saves;
pub mod say;
pub mod screens;
pub mod script_scene;
pub mod shoot_activity;
pub mod shot;
pub mod slot_drag;
pub mod slot_view;
pub mod slots;
pub mod sound;
pub mod spawn;
pub mod spawn_runtime;
pub mod squad;
pub mod str_res;
pub mod table;
pub mod tables;
pub mod things;
pub mod throw_activity;
pub mod tips;
pub mod trade;
pub mod transitions;
pub mod treatment;
pub mod turn;
pub mod turn_ring;
pub mod unit_inv;
pub mod vision;
pub mod world_trace;
