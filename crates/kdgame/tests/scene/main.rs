//! Слой `scene`: настоящий уровень и данные игры (h_house и др.), без перебора всех карт. Нужен `--features scene` и установка игры (`KDR_GAME_DIR`).
//! См. `tests/README.md`.

#[path = "../common/mod.rs"]
mod common;

/// На установке разработчика есть маленькая карта с игроком и контролёром.
/// В поставке тот же состав для этих проверок даёт стартовая карта.
fn player_test_level(assets: &kdgame::data::Assets) -> &'static str {
    use kdgame::level::assets::LevelAssets;
    if assets.has_level("h_sandbox") {
        "h_sandbox"
    } else {
        "h_house"
    }
}

mod build_smoke;
mod convert_pc18;
mod corpus_levels_table;
mod debug_flags;
mod game_kinds;
mod ground_shelf_scroll;
mod helper_window;
mod hero_roster_owner_save;
mod level_big_squad_exits;
mod level_carry_transport;
mod level_cursor_object;
mod level_destruction_persistence;
mod level_dismiss_screen;
mod level_door_animation;
mod level_grid_pass;
mod level_hd_interface;
mod level_hidden_movement;
mod level_live_settings;
mod level_live_stats;
mod level_shot_camera;
mod level_sounds;
mod level_vehicle_monitor;
mod level_vz_monitors;
mod level_vz_scripted_use;
mod logic_alignment_runtime;
mod logic_carrier_wiring;
mod logic_computer_use;
mod logic_container_use;
mod logic_database_use;
mod logic_experience_wiring;
mod logic_grid;
mod logic_headless_walk;
mod logic_hero_records;
mod logic_hex;
mod logic_icon_memory;
mod logic_inventory;
mod logic_items;
mod logic_journal_screen;
mod logic_localization;
mod logic_movepoints;
mod logic_observer_bus_wiring;
mod logic_path;
mod logic_people;
mod logic_pick;
mod logic_pol_bring;
mod logic_pol_c4_wiring;
mod logic_pol_data_patches;
mod logic_pol_move;
mod logic_pol_say;
mod logic_pol_scene;
mod logic_pol_talk;
mod logic_registry_wiring;
mod logic_script_destruct;
mod logic_script_walks;
mod logic_seen_memory;
mod logic_slots;
mod logic_spawn;
mod logic_spawn_runtime;
mod logic_squad;
mod logic_stance;
mod logic_trade;
mod logic_trade_screen;
mod logic_transitions;
mod logic_turn_start;
mod logic_ui_hidpi;
mod logic_vision;
mod logic_vz_data_patches;
mod logic_vz_table_patches;
mod logic_walk_interrupt;
mod logic_weapon_unload;
mod menu_version_line;
mod model_font;
mod model_skin_mesh;
mod model_skn2_masce;
mod model_species;
mod oracle_combat_mode;
mod parity_bring_isolation;
mod parity_bring_trade_order;
mod parity_campaign_state;
mod parity_cursor_hints;
mod parity_eliminate_task;
mod parity_implants;
mod parity_levelup;
mod parity_menu_exit;
mod parity_message_feed_deaths;
mod parity_message_feed_hygiene;
mod parity_moru_rescue_scene;
mod parity_new_game_reset;
mod parity_print_act;
mod parity_reaction_shot;
mod parity_run_accuracy;
mod parity_script_death_acts;
mod parity_story_films;
mod parity_trader_damage;
mod parity_visibility_cones;
mod parity_voice_senders;
mod pc18_cameras_and_routes;
mod saves_msav_extra;
mod saves_msav_load;
mod yolo_game_stats;
mod yolo_implant_extraction;
