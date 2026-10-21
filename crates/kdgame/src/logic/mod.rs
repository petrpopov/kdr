//! Game logic: the data-driven half of `kdgame.exe`.
//!
//! Readers for `Scripts/Logic/*.txt`, the tactical `.grid` files and the level graph, mostly turning
//! shipped data into typed values as-is. [`hex`] derives neighbour/passability/world-coordinate facts
//! from a [`grid::Grid`] (and normalises it like the loader, [`hex::seal_solid_hexes`]); [`path`] runs
//! the tactical wave search over it. [`unit_inv`] reads `Scripts/pol/unit_inv.txt`; [`movepoints`]
//! turns it plus a [`people::PeopleTables`] row into movement-point arithmetic.

mod combat;
pub use combat::{
    accuracy, attack, blast, damage, death, explosion, grenade, hack, health, hit_zone, shield,
    shoot_activity, shot, throw_activity, treatment, vehicle_muzzle,
};
mod motion;
pub use motion::{
    activity, anim_jitter, facing, group_cells, hold, idle, movement, movepoints, path, walkers,
};
mod ai;
#[cfg_attr(
    not(feature = "internals"),
    expect(
        unused_imports,
        reason = "ai_car портирован, но не подключён; путь нужен тестам"
    )
)]
pub use ai::{
    ai_bot, ai_bus, ai_car, ai_civil, ai_inv, ai_node, ai_table, ai_turn, checkpoints, panic,
};
mod units;
pub use units::{
    alignment, carrier, dismount, experience, hero_records, implant_fade, implants, levelup,
    observers, people, placement, ranks, registry, squad, transport_carry, unit_inv,
};
mod gear;
pub use gear::{
    backpack_pack, bring, carried, inventory, item_card, item_sets, items, loadout, params,
    slot_drag, slot_view, slots, things, trade,
};
mod camera;
pub use camera::{camera_focus, camera_input, camera_take};
mod session;
pub use session::{
    campaign, game_stats, hidden_movement, kills, levels, levels_dat, saves, spawn, spawn_runtime,
    turn, turn_ring,
};
mod ui;
pub use ui::{
    credits, cursor, cursor_manager, cursors, first_phrase, flags, handbook, helper,
    hidden_movement_screen, hotline, interface, movies, options, random_phrases, say, screens,
    script_scene, text_scroll, tips, ui_scale,
};
mod world;
pub use world::{
    container_shelves, crossing_widen, decal, destroyed_memory, door_memory, doors, grid, hex,
    objects, pick, shadow_cast, transitions, vehicle_memory, vision, world_trace,
};
mod audio;
pub use audio::{logic_sounds, music, sound};
pub mod pol;
pub mod rng;
