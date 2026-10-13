//! «Какой материал под этим пикселем?» — разворачивает экранный пиксель через камеру уровня и сообщает каждый треугольник, который задевает луч, от ближнего, с материалом, который его нарисовал.
//!
//! Существует потому, что гадать дорого: целый раунд анализа яркости окон ушёл на `hhb2window_1shad`, пока изолирующий рендер не доказал, что этого материала в кадре вообще нет. Луч отвечает точно, видит СКВОЗЬ прозрачные поверхности (стекло и стена за ним сообщаются обе) и не требует правок рендерера.
//!
//! Использование: `cargo run -p kdgame --example pick_material --release -- <level> x,y,z,yawDeg,pitchDeg <pixel_x> <pixel_y> [width height]`

use std::path::PathBuf;
use std::rc::Rc;

use glam::{Mat4, Vec3, Vec4};
use kdgame::data::vfs::Assets;
use kdgame::level::assets::LevelAssets;
use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::scene::GameScene;

/// Möller–Trumbore, двусторонний (умолчание устройства в движке — `D3DCULL_NONE`, и выбор не должен промахнуться мимо поверхности лишь потому, что мы смотрим на её изнанку).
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
    let assets = Rc::new(Assets::new(base));
    // Карта — через файловую систему игры (паки, оверлеи, `.bsp` 1.8), как её грузит сама игра:
    // у «Власти Закона» и 1.8 каталога `Data_unpacked/kdr_maps` нет.
    let bytes = assets.level_bytes(&level).expect("read level");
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
    // Разворачиваем центр пикселя: у NDC +Y вверх, у фреймбуфера +Y вниз.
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

    // KDR_FLOORS=ground совпадает с собственным видом захвата только по нижнему этажу. Без него луч попадает в верхний этаж, которого кадр не рисует, и сообщает материал, которого на экране нет, — ровно тот класс неверного ответа, который этот инструмент призван предотвращать.
    let ground_only = matches!(std::env::var("KDR_FLOORS").as_deref(), Ok("ground"));

    let mut hits: Vec<(f32, usize)> = Vec::new();
    for (index, draw) in prepared.draws.iter().enumerate() {
        if ground_only && matches!(draw.floor, kdgame::level::gpu::Floor::Numbered(n) if n > 1) {
            continue;
        }
        let model = Mat4::from_cols_array(&draw.model);
        for tri in draw.indices.chunks_exact(3) {
            let p = |i: u32| model.transform_point3(Vec3::from(draw.vertices[i as usize].position));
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
                "PLACED OBJECT (no lightmap atlas: object meshes carry no second UV set)"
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
                "    stage {i}: {key}  blend={:?} reflection={} alpha_test={:?} uv_set={:?} tcmod={:?}",
                stage.blend, stage.reflection, stage.alpha_test, stage.uv_set, stage.tcmod
            );
        }
        if seen.len() >= 4 {
            break;
        }
    }
}
