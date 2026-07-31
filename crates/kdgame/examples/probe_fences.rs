//! Throwaway probe (delete once the "glowing fences" question is settled): for every draw whose
//! material name matches a filter, reports how it is routed (basis vs placed object, folded vs
//! general multipass, `$lightmap` present or not) and what the baked atlas actually gives it,
//! sampled at each triangle's UV1 centroid.
//!
//! Usage: cargo run -p kdgame --example probe_fences --release -- <level> <name_substring>...

use std::path::PathBuf;
use std::rc::Rc;

use glam::{Mat4, Vec3};
use kdgame::level::assets::DecodedTexture;
use kdgame::level::gpu::StageSource;
use kdgame::level::scene::GameScene;
use kdgame::shell::assets::Assets;

fn luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// Nearest-texel fetch with the same wrap the sampler uses.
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

fn percentile(sorted: &[f32], p: f32) -> f32 {
    if sorted.is_empty() {
        return f32::NAN;
    }
    let idx = ((sorted.len() - 1) as f32 * p).round() as usize;
    sorted[idx]
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().unwrap_or_else(|| "h_house".to_owned());
    let filters: Vec<String> = args.map(|a| a.to_lowercase()).collect();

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
    println!(
        "{level}: {} draws, atlas {}x{}",
        prepared.draws.len(),
        atlas.width,
        atlas.height
    );

    // Whole-map baseline: what a lightmapped basis draw typically samples.
    let mut all: Vec<f32> = Vec::new();
    for draw in prepared.draws.iter() {
        let placed = draw.vertices.iter().all(|v| v.lm_uv == [0.0, 0.0]);
        if placed {
            continue;
        }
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
            all.push(luma(sample(atlas, u, v)));
        }
    }
    all.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "whole-map basis atlas luma: p10 {:.1} p50 {:.1} p90 {:.1} p99 {:.1} max {:.1} ({} tris)",
        percentile(&all, 0.10),
        percentile(&all, 0.50),
        percentile(&all, 0.90),
        percentile(&all, 0.99),
        percentile(&all, 1.0),
        all.len()
    );

    // KDR_DEGENERATE=1 lists draws whose base UVs are all the same point: such a draw samples ONE
    // texel across its whole geometry, which is a flat colour where the original shows a texture.
    if std::env::var_os("KDR_DEGENERATE").is_some() {
        let mut tris = 0usize;
        let mut found = 0usize;
        for (index, draw) in prepared.draws.iter().enumerate() {
            let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
            for v in draw.vertices.iter() {
                u0 = u0.min(v.uv[0]);
                u1 = u1.max(v.uv[0]);
                v0 = v0.min(v.uv[1]);
                v1 = v1.max(v.uv[1]);
            }
            if u1 - u0 < 1e-4 && v1 - v0 < 1e-4 {
                found += 1;
                tris += draw.indices.len() / 3;
                println!(
                    "  DEGENERATE UV: draw #{index} '{}' {} tris  uv ({u0:.3},{v0:.3})  {}",
                    draw.name,
                    draw.indices.len() / 3,
                    if draw.vertices.iter().all(|v| v.lm_uv == [0.0, 0.0]) {
                        "PLACED"
                    } else {
                        "basis"
                    }
                );
            }
        }
        println!("{level}: {found} draws / {tris} triangles sample a single texel");
        return;
    }

    // KDR_REGION="x0,x1,y0,y1" selects by WHERE a draw is instead of what it is called -- the only
    // way to answer "what is that fence on the screenshot" without guessing from material names.
    let region: Option<[f32; 4]> = std::env::var("KDR_REGION").ok().and_then(|spec| {
        let v: Vec<f32> = spec
            .split(',')
            .filter_map(|p| p.trim().parse().ok())
            .collect();
        (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
    });

    for (index, draw) in prepared.draws.iter().enumerate() {
        let name = draw.name.to_lowercase();
        // Match the material name OR any stage's texture: a placed object is called `DynObj_3`,
        // so its texture is the only thing that identifies it.
        let textures: Vec<String> = draw
            .stages
            .iter()
            .filter_map(|s| match s.source {
                StageSource::Texture(t) => prepared.texture_keys.get(t).map(|k| k.to_lowercase()),
                StageSource::Lightmap => None,
            })
            .collect();
        let matches = filters
            .iter()
            .any(|f| name.contains(f.as_str()) || textures.iter().any(|t| t.contains(f.as_str())));
        if !filters.is_empty() && !matches {
            continue;
        }
        let model = Mat4::from_cols_array(&draw.model);
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for v in draw.vertices.iter() {
            let p = model.transform_point3(Vec3::from(v.position));
            lo = lo.min(p);
            hi = hi.max(p);
        }
        if let Some([x0, x1, y0, y1]) = region {
            if hi.x < x0 || lo.x > x1 || hi.y < y0 || lo.y > y1 {
                continue;
            }
        }
        let placed = draw.vertices.iter().all(|v| v.lm_uv == [0.0, 0.0]);
        let mut lumas: Vec<f32> = Vec::new();
        let mut nonfinite = 0usize;
        for tri in draw.indices.chunks_exact(3) {
            let uv: Vec<[f32; 2]> = tri
                .iter()
                .map(|i| draw.vertices[*i as usize].lm_uv)
                .collect();
            let u = (uv[0][0] + uv[1][0] + uv[2][0]) / 3.0;
            let v = (uv[0][1] + uv[1][1] + uv[2][1]) / 3.0;
            if !u.is_finite() || !v.is_finite() {
                nonfinite += 1;
                continue;
            }
            lumas.push(luma(sample(atlas, u, v)));
        }
        lumas.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let stages: Vec<String> = draw
            .stages
            .iter()
            .map(|s| match s.source {
                StageSource::Texture(t) => format!(
                    "{}[{:?}]",
                    prepared
                        .texture_keys
                        .get(t)
                        .cloned()
                        .unwrap_or_else(|| "?".into()),
                    s.blend
                ),
                StageSource::Lightmap => format!("$lightmap[{:?}]", s.blend),
            })
            .collect();
        println!(
            "\ndraw #{index} '{}' {} tris  floor={:?}  {}  folded={} lightmapped={}",
            draw.name,
            draw.indices.len() / 3,
            draw.floor,
            if placed { "PLACED" } else { "basis" },
            draw.folds_lightmap,
            draw.state.lightmapped,
        );
        println!(
            "  bbox ({:.1},{:.1},{:.1})..({:.1},{:.1},{:.1})",
            lo.x, lo.y, lo.z, hi.x, hi.y, hi.z
        );
        println!("  stages: {}", stages.join(" -> "));
        // How many times the texture repeats across this draw: the thing that sets the on-screen
        // texel frequency, hence the mip level the GPU picks.
        let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for v in draw.vertices.iter() {
            u0 = u0.min(v.uv[0]);
            u1 = u1.max(v.uv[0]);
            v0 = v0.min(v.uv[1]);
            v1 = v1.max(v.uv[1]);
        }
        let scales: Vec<String> = draw
            .stages
            .iter()
            .map(|s| format!("{:?}", s.uv_scale))
            .collect();
        println!(
            "  uv range u {u0:.2}..{u1:.2} ({:.1} tiles)  v {v0:.2}..{v1:.2} ({:.1} tiles)  stage uv_scale {}",
            u1 - u0,
            v1 - v0,
            scales.join(" ")
        );
        if lumas.is_empty() {
            println!("  atlas: none sampled ({nonfinite} non-finite UV tris)");
        } else {
            println!(
                "  atlas luma: p10 {:.1} p50 {:.1} p90 {:.1} max {:.1}  ({} tris, {nonfinite} non-finite)",
                percentile(&lumas, 0.10),
                percentile(&lumas, 0.50),
                percentile(&lumas, 0.90),
                percentile(&lumas, 1.0),
                lumas.len()
            );
        }
    }
}
