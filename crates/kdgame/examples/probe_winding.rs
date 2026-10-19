//! Разведка: в каких осях лежат нормали расставленных объектов карты — мировых или осях объекта?
//!
//! Для каждого куска-объекта голосует навивку двумя способами: позиции после `model` против нормалей как есть («мировые нормали», так голосует порт) и позиции в осях объекта против тех же нормалей («нормали в осях объекта»). Чистый голос (>= 90 %) только во втором способе — признак, что нормали не повёрнуты.
//!
//! Использование: `cargo run -p kdgame --example probe_winding --release -- <level> [подстрока имени]`

use std::rc::Rc;

use glam::{Mat4, Vec3};
use kdgame::data::vfs::Assets;
use kdgame::level::assets::LevelAssets;
use kdgame::level::scene::GameScene;

fn vote(positions: &[Vec3], normals: &[Vec3], indices: &[u32]) -> (u32, u32) {
    let (mut negative, mut positive) = (0, 0);
    for t in indices.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| positions[i as usize]);
        let n = (b - a).cross(c - a);
        if n.length() < 1e-6 {
            continue;
        }
        let mean = normals[t[0] as usize] + normals[t[1] as usize] + normals[t[2] as usize];
        if n.dot(mean) < 0.0 {
            negative += 1;
        } else {
            positive += 1;
        }
    }
    (negative, positive)
}

fn verdict((negative, positive): (u32, u32)) -> &'static str {
    let total = (negative + positive).max(1) as f32;
    if negative as f32 / total >= 0.9 {
        "basis"
    } else if positive as f32 / total >= 0.9 {
        "reversed"
    } else {
        "mixed"
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().expect("level");
    let filter = args.next().unwrap_or_default().to_lowercase();
    // Необязательно: `x,y,r` — печатать каждый кусок-объект, чей центр в радиусе r от (x,y).
    let near: Option<[f32; 3]> = args.next().map(|spec| {
        let v: Vec<f32> = spec.split(',').map(|p| p.trim().parse().unwrap()).collect();
        [v[0], v[1], v[2]]
    });
    let assets = Rc::new(Assets::new(kdr_test_paths::require_game_dir()));
    let bytes = assets.level_bytes(&level).expect("read level");
    let scene = GameScene::load_from_bytes(assets, &level, &bytes).expect("load");
    let prepared = scene.prepared();
    let mut tally = std::collections::BTreeMap::<(&str, &str), u32>::new();
    for draw in prepared.draws.iter() {
        let model = Mat4::from_cols_array(&draw.model);
        if model == Mat4::IDENTITY {
            continue;
        }
        let local: Vec<Vec3> = draw
            .vertices
            .iter()
            .map(|v| Vec3::from(v.position))
            .collect();
        let normals: Vec<Vec3> = draw.vertices.iter().map(|v| Vec3::from(v.normal)).collect();
        let world: Vec<Vec3> = local.iter().map(|p| model.transform_point3(*p)).collect();
        let w = verdict(vote(&world, &normals, &draw.indices));
        let l = verdict(vote(&local, &normals, &draw.indices));
        *tally.entry((w, l)).or_default() += 1;
        let suspicious = w != "basis" && l == "basis";
        let centre = model.transform_point3(Vec3::from(draw.centroid));
        if let Some([x, y, r]) = near {
            if (centre.x - x).hypot(centre.y - y) <= r {
                let stages: Vec<String> = draw
                    .stages
                    .iter()
                    .map(|stage| match stage.source {
                        kdgame::level::gpu::StageSource::Texture(t) => {
                            prepared.texture_keys.get(t).cloned().unwrap_or_default()
                        }
                        kdgame::level::gpu::StageSource::Lightmap => "$lightmap".into(),
                    })
                    .collect();
                println!(
                    "NEAR {:12} ({:.1},{:.1},{:.1}) world={w:8} local={l:8} polarity={:?} cull={:?} tris={} {:?}",
                    draw.name,
                    centre.x,
                    centre.y,
                    centre.z,
                    draw.polarity,
                    draw.state.cull,
                    draw.indices.len() / 3,
                    stages
                );
            }
        }
        if (filter.is_empty() && suspicious)
            || (!filter.is_empty() && draw.name.to_lowercase().contains(&filter))
        {
            println!(
                "{:40} world={w:8} local={l:8} polarity={:?} rot_z={:.0}°",
                draw.name,
                draw.polarity,
                model.x_axis.y.atan2(model.x_axis.x).to_degrees()
            );
        }
    }
    println!("\nсводка (мировой голос, голос в осях объекта) -> кусков:");
    for ((w, l), n) in tally {
        println!("  {w:8} {l:8} {n}");
    }
}
