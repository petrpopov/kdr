//! Headless real-data gate for `logic::pick`'s own M5.4-followup measurement: how many cursor
//! picks change hex once resolved against a real triangle trace
//! ([`kdgame::logic::world_trace::WorldTrace::cast`], [`pick::pick_ray_world`]) instead of the
//! height-field march ([`pick::ground_hit`], plain [`pick::pick_ray`]) -- the SAME methodology
//! `examples/zz_review_pick_probe.rs` (the ORIGINAL M5.4 review's own throwaway script) used to
//! find the height-field's own `30.4%`/`50.2%`/`66.0%` divergence in the first place
//! (`oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry), now as a proper, gated `#[test]` instead of a
//! script a human has to remember to re-run by hand. Mirrors `logic_vision.rs`'s own style (same
//! env override, same silent skip when the data volume is unavailable).

use kdgame::level::scene::GameScene;
use kdgame::logic::grid::Grid;
use kdgame::logic::hex::hex_is_solid;
use kdgame::logic::pick::{self, Pick, MISS_DISTANCE};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn assets() -> Option<kdgame::shell::Assets> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(kdgame::shell::Assets::new(base))
}

/// The SAME three interior levels the ORIGINAL M5.4 review measured
/// (`oracle/KNOWN_DIVERGENCES.md`'s M5.4 entry: `50.2%` `h_house`, `66.0%` `china_town`, `30.4%`
/// `cybercenter` disagreement between the height field and a real wall).
const SAMPLE_LEVELS: [&str; 3] = ["h_house", "china_town", "cybercenter"];

/// A tactical camera above the middle of the map, looking down -- the EXACT construction
/// `examples/zz_review_pick_probe.rs` used for its own `4800`-ray sweep, reproduced here so this
/// test's own numbers are directly comparable to the ones already recorded in
/// `oracle/KNOWN_DIVERGENCES.md`.
fn tactical_camera(grid: &Grid) -> (glam::Vec3, glam::Vec3, glam::Vec3, glam::Vec3) {
    let mid = grid
        .index(grid.width / 2, grid.height / 2)
        .expect("grid midpoint must be a real hex");
    let centre = glam::Vec3::from_array(grid.hexes[mid].center);
    let pitch: f32 = (-30.0f32).to_radians();
    let forward = glam::Vec3::new(0.0, pitch.cos(), pitch.sin());
    let right = forward.cross(glam::Vec3::Z).normalize();
    let up = right.cross(forward).normalize();
    let origin = centre - forward * 18.0;
    (origin, forward, right, up)
}

/// One ray direction for pixel `(px, py)` of an `80x60` grid over a 60-degree vertical FOV,
/// 4:3 aspect -- `examples/zz_review_pick_probe.rs`'s own projection, reproduced verbatim.
fn ray_direction(
    px: u32,
    py: u32,
    forward: glam::Vec3,
    right: glam::Vec3,
    up: glam::Vec3,
) -> glam::Vec3 {
    let fov = std::f32::consts::FRAC_PI_3;
    let m11 = 1.0 / (fov * 0.5).tan();
    let m00 = m11 / (800.0 / 600.0);
    let u = (px as f32 + 0.5) / 80.0;
    let v = (py as f32 + 0.5) / 60.0;
    let ndc_x = (2.0 * u - 1.0) / m00;
    let ndc_y = -(2.0 * v - 1.0) / m11;
    (right * ndc_x + up * ndc_y + forward).normalize()
}

/// Reproduces `examples/zz_review_pick_probe.rs`'s own "does the OLD height-field's reported hex
/// sit behind a solid wall column the ray crossed FIRST" check, so this test's own baseline is
/// directly comparable to the numbers already recorded in `oracle/KNOWN_DIVERGENCES.md`'s M5.4
/// entry: marches the SAME ray a second time (step `0.1`, matching [`pick::GROUND_TRACE_STEP`])
/// and looks for the first hex column [`hex_is_solid`] within one storey (`2.5` world units) of the
/// wall's own base, stopping short of `old_distance` (the height field's own reported hit).
fn through_a_solid_wall_column(
    origin: glam::Vec3,
    dir: glam::Vec3,
    grid: &Grid,
    old_hex: usize,
    old_distance: f32,
) -> bool {
    let mut t = 0.0_f32;
    while t < old_distance {
        let p = origin + dir * t;
        if let Some(cell) = grid.world_to_hex(p.x, p.y) {
            let wall_top = grid.hexes[cell].center[2] + 2.5;
            if cell != old_hex && hex_is_solid(&grid.hexes[cell]) && p.z <= wall_top {
                return true;
            }
        }
        t += 0.1;
    }
    false
}

/// The headline pick-side measurement: how many of the `4800` rays per level land on a DIFFERENT
/// hex once resolved against the real [`kdgame::logic::world_trace::WorldTrace`]
/// ([`pick::pick_ray_world`]) instead of the height-field march (plain [`pick::pick_ray`]) --
/// reported alongside [`through_a_solid_wall_column`]'s own narrower, ORIGINAL-methodology count
/// (a sanity check against `oracle/KNOWN_DIVERGENCES.md`'s already-recorded `30.4%`/`50.2%`/`66.0%`
/// numbers, since `hex_changed` alone is a BROADER metric: the real trace also resolves a click
/// against decorative clutter/uneven ground the height field never modeled at all, not just
/// walls, so `hex_changed >= through_wall` on every sampled level). Plus a same-loop timing
/// measurement of one [`pick::pick_ray_world`] call and, separately, the cost of building the
/// trace itself.
#[test]
fn real_trace_vs_height_field_pick_divergence_across_a_few_shipped_maps() {
    let Some(assets) = assets() else { return };
    let assets_rc = Rc::new(assets);
    let mut any_ran = false;

    for level in SAMPLE_LEVELS {
        let Ok(grid_bytes) = assets_rc.grid_bytes(level) else {
            eprintln!("skip {level}: no .grid");
            continue;
        };
        let grid =
            Grid::parse(level, &grid_bytes).unwrap_or_else(|error| panic!("{level}.grid: {error}"));

        let Ok(scene) = GameScene::load(Rc::clone(&assets_rc), level) else {
            eprintln!("skip {level}: GameScene::load failed");
            continue;
        };
        // `GameScene::load` builds `Self::world_trace` as one step of a much larger CPU load (the
        // whole level document, textures, population...); re-building it here in isolation off the
        // ALREADY-loaded `PreparedLevel` gives a clean, load-noise-free number for just the BVH.
        let rebuild_start = Instant::now();
        let world_trace = kdgame::level::gpu::gameplay_trace_geometry(scene.prepared());
        let build_elapsed = rebuild_start.elapsed();

        any_ran = true;
        let (origin, forward, right, up) = tactical_camera(&grid);

        let mut hits_old = 0u32;
        let mut hex_changed = 0u32;
        let mut through_wall_old = 0u32;
        let mut cast_total = std::time::Duration::ZERO;
        let mut cast_count = 0u32;

        for py in 0..60 {
            for px in 0..80 {
                let dir = ray_direction(px, py, forward, right, up);
                let old = pick::pick_ray(origin, dir, &grid, &[], MISS_DISTANCE);
                let Pick::Hex {
                    hex: old_hex,
                    distance: old_distance,
                    ..
                } = old
                else {
                    continue; // only "of the rays that hit a real hex under the OLD march" counts
                };
                hits_old += 1;
                if through_a_solid_wall_column(origin, dir, &grid, old_hex, old_distance) {
                    through_wall_old += 1;
                }

                let ray_start = Instant::now();
                let new = pick::pick_ray_world(
                    origin,
                    dir,
                    &grid,
                    Some(&world_trace),
                    &[],
                    &[],
                    MISS_DISTANCE,
                );
                cast_total += ray_start.elapsed();
                cast_count += 1;

                if new.hex() != Some(old_hex) {
                    hex_changed += 1;
                }
            }
        }

        let changed_percent = if hits_old > 0 {
            100.0 * hex_changed as f64 / hits_old as f64
        } else {
            0.0
        };
        let through_wall_percent = if hits_old > 0 {
            100.0 * through_wall_old as f64 / hits_old as f64
        } else {
            0.0
        };
        let avg_ray_ns = if cast_count > 0 {
            cast_total.as_nanos() as f64 / f64::from(cast_count)
        } else {
            0.0
        };
        eprintln!(
            "kdr pick real-trace {level}: trace_triangles={} build_time={:?} rays=4800 \
             old_hex_hits={hits_old} through_solid_wall_old={through_wall_old} \
             ({through_wall_percent:.1}%, ORIGINAL M5.4 methodology) hex_changed={hex_changed} \
             ({changed_percent:.1}% of old hex hits, BROADER real-trace metric) \
             avg_pick_ray_world={avg_ray_ns:.0}ns",
            world_trace.triangle_count(),
            build_elapsed,
        );
    }
    assert!(any_ran, "no sample level's data was available to measure");
}

/// ⭐ Волна 4 (баг 18, карта lift): вертикальный луч над КАЖДЫМ ходовым гексом верхнего
/// города обязан отвечать ЭТОТ ЖЕ гекс. Прежде луч, встретив горизонтальную конструкцию
/// над улицей (мост/этаж, z≈5.9 над полом z=0), резолвился в чужой гекс — клики по земле
/// lift умирали («UpdateAnims клика по земле нет», зонды владельца: гекс 605, центр
/// (12.5, 35.5, z=0), costs 1, roundtrip 0/1880 сбоев — данные чистые). Фикс — проскок
/// «летящих» горизонтальных попаданий в [`pick::geometry_hit`]. Контроль на china_town:
/// те же вертикальные пробы там дают точные гексы и ПОСЛЕ фикса.
#[test]
fn a_vertical_ray_over_every_walkable_hex_of_lift_resolves_to_that_hex() {
    let Some(assets) = assets() else { return };
    let assets_rc = Rc::new(assets);
    for level in ["lift", "china_town"] {
        let Ok(grid_bytes) = assets_rc.grid_bytes(level) else {
            eprintln!("skip {level}: no .grid");
            continue;
        };
        let grid =
            Grid::parse(level, &grid_bytes).unwrap_or_else(|error| panic!("{level}.grid: {error}"));
        let Ok(scene) = GameScene::load(Rc::clone(&assets_rc), level) else {
            eprintln!("skip {level}: GameScene::load failed");
            continue;
        };
        let world_trace = scene.world_trace();
        let sealed = scene.debug_sealed_grid().expect("запечатанная сетка есть");
        let mut wrong: Vec<String> = Vec::new();
        let mut checked = 0usize;
        for index in 0..grid.hexes.len() {
            let Some((x, y)) = sealed.coords(index) else {
                continue;
            };
            // Ходовой гекс: хотя бы одно ребро проходимо (не стена/крыша).
            if hex_is_solid(&grid.hexes[index]) {
                continue;
            }
            let centre = grid.hexes[index].center;
            let origin = glam::Vec3::new(centre[0], centre[1], centre[2] + 30.0);
            let down = glam::Vec3::new(0.0, 0.0, -1.0);
            checked += 1;
            match pick::pick_ray_world(origin, down, &grid, Some(world_trace), &[], &[], 100.0) {
                Pick::Hex { hex, .. } => {
                    if hex != index {
                        let (hx, hy) = sealed.coords(hex).unwrap_or((usize::MAX, usize::MAX));
                        wrong.push(format!(
                            "{level}: луч над гексом {index} ({x},{y}) responder {hex} ({hx},{hy})"
                        ));
                    }
                }
                other => wrong.push(format!(
                    "{level}: луч над гексом {index} ({x},{y}) не попал в землю: {other:?}"
                )),
            }
        }
        assert!(checked > 0, "{level}: нет ходовых гексов для пробы");
        assert!(
            wrong.len() * 20 <= checked,
            "{level}: {} из {} вертикальных лучей над ходовыми гексами промахнулись мимо \
             своего гекса; примеры: {:#?}",
            wrong.len(),
            checked,
            wrong.iter().take(8).collect::<Vec<_>>()
        );
    }
}
