//! Одноразовый зонд (удалить, когда вопрос о «светящихся заборах» решён): где уровень ярок по его собственным данным? Сообщает самые яркие сэмплируемые атласом треугольники basis с их мировыми позициями и материалами, плюс каждое размещение ореола и частиц, чтобы утверждение вроде «заборы светятся в оригинале» можно было сверить с тем, что карта действительно содержит рядом с ними.
//!
//! Использование: `cargo run -p kdgame --example probe_bright --release -- <level> [x0 x1 y0 y1]`

use std::path::PathBuf;
use std::rc::Rc;

use glam::{Mat4, Vec3};
use kdgame::level::assets::DecodedTexture;
use kdgame::level::scene::GameScene;
use kdgame::shell::assets::Assets;

fn luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

fn sample(atlas: &DecodedTexture, u: f32, v: f32) -> [f32; 3] {
    let wrap = |t: f32, n: u32| -> u32 {
        let n = n as f32;
        let t = t - (t / n).floor() * n;
        (t as u32).min(n as u32 - 1)
    };
    let x = wrap(u * atlas.width as f32, atlas.width);
    let y = wrap(v * atlas.height as f32, atlas.height);
    let i = ((y * atlas.width + x) * 4) as usize;
    [
        atlas.rgba[i] as f32,
        atlas.rgba[i + 1] as f32,
        atlas.rgba[i + 2] as f32,
    ]
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().unwrap_or_else(|| "h_house".to_owned());
    let bounds: Vec<f32> = args.filter_map(|a| a.parse().ok()).collect();
    let region = (bounds.len() == 4).then(|| (bounds[0], bounds[1], bounds[2], bounds[3]));

    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let assets = Rc::new(Assets::new(base));
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).expect("read level");
    let scene = GameScene::load_from_bytes(assets, &level, &bytes).expect("load");
    let prepared = scene.prepared();
    let atlas = prepared.lightmap.as_ref().expect("atlas");

    let mut rows: Vec<(f32, Vec3, String, [f32; 3])> = Vec::new();
    for draw in prepared.draws.iter() {
        if draw.vertices.iter().all(|v| v.lm_uv == [0.0, 0.0]) {
            continue;
        }
        let model = Mat4::from_cols_array(&draw.model);
        for tri in draw.indices.chunks_exact(3) {
            let uv: Vec<[f32; 2]> = tri
                .iter()
                .map(|i| draw.vertices[*i as usize].lm_uv)
                .collect();
            let u = (uv[0][0] + uv[1][0] + uv[2][0]) / 3.0;
            let v = (uv[0][1] + uv[1][1] + uv[2][1]) / 3.0;
            if !u.is_finite() || !v.is_finite() {
                continue;
            }
            let world = tri
                .iter()
                .map(|i| model.transform_point3(Vec3::from(draw.vertices[*i as usize].position)))
                .fold(Vec3::ZERO, |a, b| a + b)
                / 3.0;
            if let Some((x0, x1, y0, y1)) = region {
                if world.x < x0 || world.x > x1 || world.y < y0 || world.y > y1 {
                    continue;
                }
            }
            let rgb = sample(atlas, u, v);
            rows.push((luma(rgb), world, draw.name.clone(), rgb));
        }
    }
    rows.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("brightest atlas samples ({} tris considered):", rows.len());
    let mut shown = std::collections::BTreeMap::<String, usize>::new();
    for (l, world, name, rgb) in rows.iter() {
        let count = shown.entry(name.clone()).or_default();
        if *count >= 3 {
            continue;
        }
        *count += 1;
        println!(
            "  luma {l:6.1}  rgb ({:3.0},{:3.0},{:3.0})  at ({:6.1},{:6.1},{:5.1})  {name}",
            rgb[0], rgb[1], rgb[2], world.x, world.y, world.z
        );
        if shown.values().sum::<usize>() >= 30 {
            break;
        }
    }

    println!("\nhalo placements ({}):", prepared.halos.len());
    for halo in prepared.halos.iter() {
        println!("  {:?}", halo);
    }
    println!("\nparticle placements ({}):", prepared.particles.len());
    for p in prepared.particles.iter() {
        println!("  {:?}", p);
    }
}
