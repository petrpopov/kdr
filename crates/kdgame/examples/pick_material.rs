//! "What material is under this pixel?" — unprojects a screen pixel through the level camera and
//! reports every triangle the ray hits, nearest first, with the material that drew it.
//!
//! This exists because guessing is expensive: a whole round of window-brightness analysis was spent
//! on `hhb2window_1shad` before an isolation render proved that material is not even in view. A
//! ray answers the question exactly, sees THROUGH transparent surfaces (so a pane and the wall
//! behind it are both reported), and needs no changes to the renderer.
//!
//! Usage:
//!   cargo run -p kdgame --example pick_material --release -- <level> x,y,z,yawDeg,pitchDeg \
//!       <pixel_x> <pixel_y> [width height]

use std::path::PathBuf;
use std::rc::Rc;

use glam::{Mat4, Vec3, Vec4};
use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::scene::GameScene;
use kdgame::shell::assets::Assets;

/// Möller–Trumbore, two-sided (the engine's device default is `D3DCULL_NONE`, and a pick must not
/// miss a surface just because we are looking at its back).
fn ray_triangle(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let edge1 = b - a;
    let edge2 = c - a;
    let h = dir.cross(edge2);
    let det = edge1.dot(h);
    if det.abs() < 1e-8 {
        return None;
    }
    let inv_det = 1.0 / det;
    let s = origin - a;
    let u = inv_det * s.dot(h);
    if !(-1e-6..=1.000_001).contains(&u) {
        return None;
    }
    let q = s.cross(edge1);
    let v = inv_det * dir.dot(q);
    if v < -1e-6 || u + v > 1.000_001 {
        return None;
    }
    let t = inv_det * edge2.dot(q);
    (t > 1e-4).then_some(t)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().unwrap_or_else(|| "h_house".to_owned());
    let spec = args.next().expect("x,y,z,yawDeg,pitchDeg");
    let px: f32 = args.next().expect("pixel_x").parse().expect("pixel_x");
    let py: f32 = args.next().expect("pixel_y").parse().expect("pixel_y");
    let width: f32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(1258.0);
    let height: f32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(730.0);
    let parts: Vec<f32> = spec.split(',').map(|p| p.trim().parse().unwrap()).collect();

    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let assets = Rc::new(Assets::new(base));
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).expect("read level");
    let scene = GameScene::load_from_bytes(assets, &level, &bytes).expect("load");
    let prepared = scene.prepared();

    let camera = Camera::from_pose(
        &prepared.bounds,
        CameraPose {
            position: Vec3::new(parts[0], parts[1], parts[2]),
            yaw_radians: parts[3].to_radians(),
            pitch_radians: parts[4].to_radians(),
        },
    );
    // Unproject the pixel centre: NDC has +Y up, the framebuffer +Y down.
    let ndc_x = (px + 0.5) / width * 2.0 - 1.0;
    let ndc_y = 1.0 - (py + 0.5) / height * 2.0;
    let inverse = camera.view_projection_matrix(width / height).inverse();
    let unproject = |z: f32| -> Vec3 {
        let p: Vec4 = inverse * Vec4::new(ndc_x, ndc_y, z, 1.0);
        Vec3::new(p.x, p.y, p.z) / p.w
    };
    let near = unproject(0.0);
    let far = unproject(1.0);
    let origin = camera.position();
    let dir = (far - near).normalize();
    println!("ray from {origin:?} dir {dir:?}  (pixel {px},{py} of {width}x{height})");

    // KDR_FLOORS=ground matches the capture's own ground-floor-only view. Without it the ray hits
    // the upper storey the frame does not draw, and reports a material that is not on screen --
    // exactly the class of wrong answer this tool exists to prevent.
    let ground_only = matches!(std::env::var("KDR_FLOORS").as_deref(), Ok("ground"));

    let mut hits: Vec<(f32, usize)> = Vec::new();
    for (index, draw) in prepared.draws.iter().enumerate() {
        if ground_only && matches!(draw.floor, kdgame::level::gpu::Floor::Numbered(n) if n > 1) {
            continue;
        }
        let model = Mat4::from_cols_array(&draw.model);
        for tri in draw.indices.chunks_exact(3) {
            let p = |i: u16| model.transform_point3(Vec3::from(draw.vertices[i as usize].position));
            if let Some(t) = ray_triangle(origin, dir, p(tri[0]), p(tri[1]), p(tri[2])) {
                hits.push((t, index));
            }
        }
    }
    hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    if hits.is_empty() {
        println!("no geometry under that pixel");
        return;
    }
    let mut seen = std::collections::BTreeSet::new();
    for (t, index) in hits.iter().take(200) {
        if !seen.insert((*index, (t * 100.0) as i64)) {
            continue;
        }
        let draw = &prepared.draws[*index];
        let placed = draw
            .vertices
            .iter()
            .all(|v| v.lm_uv[0] == 0.0 && v.lm_uv[1] == 0.0);
        println!(
            "\n{t:8.3}  draw #{index} '{}'  {} stage(s)  folds_lightmap={}  lightmapped={}  {}",
            draw.name,
            draw.stages.len(),
            draw.folds_lightmap,
            draw.state.lightmapped,
            if placed {
                "PLACED OBJECT (no atlas since the 2026-07-31 fix)"
            } else {
                "general/basis"
            }
        );
        for (i, stage) in draw.stages.iter().enumerate() {
            let key = match stage.source {
                kdgame::level::gpu::StageSource::Texture(t) => prepared
                    .texture_keys
                    .get(t)
                    .cloned()
                    .unwrap_or_else(|| "?".into()),
                kdgame::level::gpu::StageSource::Lightmap => "$lightmap".into(),
            };
            println!(
                "    stage {i}: {key}  blend={:?} reflection={} alpha_test={:?}",
                stage.blend, stage.reflection, stage.alpha_test
            );
        }
        if seen.len() >= 4 {
            break;
        }
    }
}
