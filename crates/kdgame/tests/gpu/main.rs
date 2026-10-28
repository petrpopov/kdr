//! Слой `gpu`: отрисовка через wgpu (внеэкранно). Нужен `--features gpu`, адаптер wgpu и установка игры.
//! См. `tests/README.md`.

#[path = "../common/mod.rs"]
mod common;

mod gpu_smoke;
mod level_capture;
mod level_character;
mod level_corpse_pick;
mod level_cursor_body_mesh;
mod level_decals;
mod level_effect_sprites;
mod level_effect_textures;
mod level_gpu_skinning;
mod level_grenade_trails;
mod level_grid_overlay;
mod level_modern_glass;
mod level_muzzle;
mod level_person_camera;
mod level_rebuild_cost;
mod level_rebuild_transforms;
mod level_render_scale;
mod level_scene_dump;
mod level_shadow_parallel;
mod level_shadows;
mod level_shock_shot_harness;
mod level_tank_burst;
mod level_tank_rocket_broken_block;
mod level_texture_cache;
mod level_tracer_model;
mod level_tracer_width;
mod level_unseen_frame;
mod level_vehicle_hit_volume;
mod level_vehicle_shot;
mod level_view_culling;
mod ui_pass_cache;
mod ui_pass_hd;
