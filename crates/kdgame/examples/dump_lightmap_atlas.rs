//! Throwaway probe (delete when the localized-lighting question is settled): dumps a level's baked
//! lightmap atlas to PNG and reports whether it contains LOCALIZED bright spots -- the pools of
//! light under lamps and the separately-lit interiors the reference screenshot shows -- or a flat
//! wash. Mean brightness alone cannot tell those apart, which is why this reports a coarse-cell
//! histogram as well as the image.
//!
//! Usage: `cargo run -p kdgame --example dump_lightmap_atlas --release -- <out_dir> [level ...]`

use std::path::{Path, PathBuf};
use std::rc::Rc;

use kdgame::level::scene::GameScene;
use kdgame::shell::assets::Assets;

fn main() {
    let mut args = std::env::args().skip(1);
    let out_dir = PathBuf::from(args.next().unwrap_or_else(|| "/tmp/kdr_atlas".to_owned()));
    let levels: Vec<String> = {
        let rest: Vec<String> = args.collect();
        if rest.is_empty() {
            vec!["h_house".to_owned(), "china_town".to_owned()]
        } else {
            rest
        }
    };
    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    std::fs::create_dir_all(&out_dir).expect("create out dir");
    let assets = Rc::new(Assets::new(base));

    for level in &levels {
        let path = maps.join(format!("{level}.mllev"));
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("{level}: {}: {error}", path.display());
                continue;
            }
        };
        let scene = match GameScene::load_from_bytes(assets.clone(), level, &bytes) {
            Ok(scene) => scene,
            Err(error) => {
                eprintln!("{level}: load failed: {error}");
                continue;
            }
        };
        let Some(atlas) = scene.prepared().lightmap.as_ref() else {
            println!("{level}: NO LIGHTMAP ATLAS");
            continue;
        };
        let (width, height) = (atlas.width, atlas.height);
        write_png(
            &out_dir.join(format!("{level}_atlas.png")),
            width,
            height,
            &atlas.rgba,
        );
        report(level, width, height, &atlas.rgba);
        report_coverage(level, scene.prepared(), width, height, &atlas.rgba);
        report_uv_orientation(level, scene.prepared(), width, height, &atlas.rgba);
    }
}

/// The question the atlas image alone cannot answer: does the geometry the port actually DRAWS
/// receive those pools, and where in the world are the brightest lit surfaces? Reports world
/// surface area split by whether the draw receives the lightmap at all, then the area-weighted
/// luminance distribution over the lit part, then the world centroid of the brightest draws (which
/// is what `KDR_CAPTURE_POSE` needs to aim at).
fn report_coverage(
    level: &str,
    prepared: &kdgame::level::gpu::PreparedLevel,
    width: u32,
    height: u32,
    rgba: &[u8],
) {
    use kdgame::level::gpu::StageSource;

    let sample = |u: f32, v: f32| -> f32 {
        // Nearest texel with the same clamp the atlas sampler uses.
        let x = (u * width as f32).clamp(0.0, (width - 1) as f32) as u32;
        let y = (v * height as f32).clamp(0.0, (height - 1) as f32) as u32;
        let at = ((y * width + x) * 4) as usize;
        0.299 * f32::from(rgba[at])
            + 0.587 * f32::from(rgba[at + 1])
            + 0.114 * f32::from(rgba[at + 2])
    };

    let (mut area_lit, mut area_unlit) = (0.0f64, 0.0f64);
    // (area-weighted luminance, area, world centroid) per lit draw.
    let mut lit_draws: Vec<(f32, f64, [f32; 3])> = Vec::new();
    // (area, material name, folded) per draw that receives no lightmap at all.
    let mut unlit_draws: Vec<(f64, String, bool)> = Vec::new();
    // Area-weighted histogram over face luminance, in 16-unit buckets of the 0..255 range.
    let mut histogram = [0.0f64; 16];

    for draw in prepared.draws.iter() {
        // The skybox cube surrounds the whole level, so its six faces dwarf every real surface in
        // the map; leaving it in makes every area-weighted percentage below meaningless.
        if draw.floor == kdgame::level::gpu::Floor::Sky {
            continue;
        }
        let receives_lightmap = if draw.folds_lightmap {
            draw.state.lightmapped
        } else {
            draw.stages
                .iter()
                .any(|stage| stage.source == StageSource::Lightmap)
        };
        let model = glam::Mat4::from_cols_array(&draw.model);
        let mut draw_area = 0.0f64;
        let mut draw_weighted = 0.0f64;
        let mut draw_centroid = glam::Vec3::ZERO;
        for triangle in draw.indices.chunks_exact(3) {
            let v = [
                &draw.vertices[triangle[0] as usize],
                &draw.vertices[triangle[1] as usize],
                &draw.vertices[triangle[2] as usize],
            ];
            let world: Vec<glam::Vec3> = v
                .iter()
                .map(|vertex| model.transform_point3(glam::Vec3::from(vertex.position)))
                .collect();
            let area = f64::from((world[1] - world[0]).cross(world[2] - world[0]).length() * 0.5);
            if !area.is_finite() || area <= 0.0 {
                continue;
            }
            draw_area += area;
            draw_centroid += (world[0] + world[1] + world[2]) / 3.0 * area as f32;
            if !receives_lightmap {
                continue;
            }
            // Barycentric interior grid, never the corners: the corners of a large quad sit in a
            // material's dark vignette and systematically under-report (the methodology note in
            // HANDOFF.md that turned 1779 "black" faces into 25).
            let mut luminance = 0.0f32;
            let mut samples = 0u32;
            for i in 1..4u32 {
                for j in 1..(4 - i) {
                    let (a, b) = (i as f32 / 4.0, j as f32 / 4.0);
                    let c = 1.0 - a - b;
                    let u = a * v[0].lm_uv[0] + b * v[1].lm_uv[0] + c * v[2].lm_uv[0];
                    let w = a * v[0].lm_uv[1] + b * v[1].lm_uv[1] + c * v[2].lm_uv[1];
                    if !u.is_finite() || !w.is_finite() {
                        continue;
                    }
                    luminance += sample(u, w);
                    samples += 1;
                }
            }
            if samples > 0 {
                let mean = luminance / samples as f32;
                draw_weighted += f64::from(mean) * area;
                let bucket = ((mean / 16.0) as usize).min(histogram.len() - 1);
                histogram[bucket] += area;
            }
        }
        if draw_area <= 0.0 {
            continue;
        }
        if receives_lightmap {
            area_lit += draw_area;
            lit_draws.push((
                (draw_weighted / draw_area) as f32,
                draw_area,
                (draw_centroid / draw_area as f32).into(),
            ));
        } else {
            area_unlit += draw_area;
            unlit_draws.push((draw_area, draw.name.clone(), draw.folds_lightmap));
        }
    }

    let total = area_lit + area_unlit;
    println!(
        "{level}: world area lit={:.1}% unlit={:.1}% (draws folded={} multipass={})",
        100.0 * area_lit / total,
        100.0 * area_unlit / total,
        prepared.draws.iter().filter(|d| d.folds_lightmap).count(),
        prepared.draws.iter().filter(|d| !d.folds_lightmap).count(),
    );
    let buckets: Vec<String> = histogram
        .iter()
        .enumerate()
        .filter(|(_, area)| **area > 0.0)
        .map(|(index, area)| {
            format!(
                "{}-{}:{:.1}%",
                index * 16,
                index * 16 + 15,
                100.0 * area / area_lit
            )
        })
        .collect();
    println!(
        "{level}: lit area by lightmap luminance  {}",
        buckets.join("  ")
    );
    unlit_draws.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (area, name, folded) in unlit_draws.iter().take(5) {
        println!("{level}: largest UNLIT draw area={area:.0} folded={folded} {name}");
    }
    lit_draws.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (luminance, area, centroid) in lit_draws.iter().take(5) {
        println!(
            "{level}: brightest draw luminance={luminance:.1} area={area:.0} \
             centroid=({:.1},{:.1},{:.1})",
            centroid[0], centroid[1], centroid[2]
        );
    }
}

/// Luminance of each 16x16 cell, so a compact pool of light shows up as a few very bright cells
/// against a dark median -- the shape a flat wash cannot produce. Reports the median cell, the
/// 99th-percentile cell, and their ratio: the higher the ratio, the more localized the atlas is.
fn report(level: &str, width: u32, height: u32, rgba: &[u8]) {
    const CELL: u32 = 16;
    let mut cells: Vec<f32> = Vec::new();
    for cell_y in 0..height / CELL {
        for cell_x in 0..width / CELL {
            let mut sum = 0.0f32;
            let mut count = 0u32;
            for y in cell_y * CELL..(cell_y + 1) * CELL {
                for x in cell_x * CELL..(cell_x + 1) * CELL {
                    let at = ((y * width + x) * 4) as usize;
                    // Rec.601 luma on the raw gamma bytes, which is what the eye sees here.
                    sum += 0.299 * f32::from(rgba[at])
                        + 0.587 * f32::from(rgba[at + 1])
                        + 0.114 * f32::from(rgba[at + 2]);
                    count += 1;
                }
            }
            cells.push(sum / count as f32);
        }
    }
    // Channel balance of the atlas's own brightest texels -- the light pools. Compared against the
    // ORIGINAL's rendered highlights, this decides whether the raw payload is RGB or BGR.
    {
        let mut lum: Vec<(f32, usize)> = Vec::new();
        for at in (0..rgba.len()).step_by(4) {
            lum.push((
                0.299 * f32::from(rgba[at])
                    + 0.587 * f32::from(rgba[at + 1])
                    + 0.114 * f32::from(rgba[at + 2]),
                at,
            ));
        }
        lum.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (label, fraction) in [("top 0.1%", 0.001f32), ("top 1%", 0.01), ("top 10%", 0.10)] {
            let take = ((lum.len() as f32) * fraction) as usize;
            let (mut r, mut g, mut b) = (0.0f64, 0.0f64, 0.0f64);
            for (_, at) in lum.iter().take(take) {
                r += f64::from(rgba[*at]);
                g += f64::from(rgba[at + 1]);
                b += f64::from(rgba[at + 2]);
            }
            let n = take as f64;
            println!(
                "{level}: atlas {label} channel means  c0={:.1} c1={:.1} c2={:.1}  c0/c2={:.2}",
                r / n,
                g / n,
                b / n,
                r / b.max(1e-6)
            );
        }
    }
    cells.sort_by(f32::total_cmp);
    let at = |q: f32| cells[((cells.len() - 1) as f32 * q) as usize];
    // A cell counts as "lit" when it is well above the atlas's own median -- the definition of a
    // pool of light is local contrast, not absolute brightness (this is a night map).
    let median = at(0.5);
    let lit = cells.iter().filter(|c| **c > median.max(1.0) * 3.0).count();
    println!(
        "{level}: {width}x{height} cells={} p10={:.1} median={:.1} p90={:.1} p99={:.1} max={:.1} \
         cells_over_3x_median={lit} ({:.2}%)",
        cells.len(),
        at(0.10),
        median,
        at(0.90),
        at(0.99),
        cells[cells.len() - 1],
        100.0 * lit as f32 / cells.len() as f32,
    );
}

fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    let file = std::fs::File::create(path).expect("create png");
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("png header")
        .write_image_data(rgba)
        .expect("png data");
    println!("wrote {}", path.display());
}

/// Settles the second UV set's ORIENTATION by counting, not by looking -- the same method that
/// settled the quaternion component order and the file V origin.
///
/// A baked atlas packs each surface's lighting into one contiguous island. So two triangles that
/// share a world-space edge AND are coplanar (same normal) are two halves of one continuous
/// surface, and a correct UV1 makes them sample two ADJACENT atlas texels: the luminance either
/// side of the shared edge must agree. A transposed or flipped UV1 sends them to unrelated places
/// in the atlas, and that agreement collapses.
///
/// This measures the mean cross-edge luminance jump for the identity mapping and for every flip /
/// transpose of it. The correct orientation is the one with the smallest jump; if identity already
/// wins by a wide margin, the port reads UV1 correctly and the darkness is not an orientation bug.
fn report_uv_orientation(
    level: &str,
    prepared: &kdgame::level::gpu::PreparedLevel,
    width: u32,
    height: u32,
    rgba: &[u8],
) {
    // (u, v) -> the sampled variant's (u, v). Identity first.
    type Variant = (&'static str, fn(f32, f32) -> (f32, f32));
    let variants: [Variant; 6] = [
        ("identity", |u, v| (u, v)),
        ("flip_v", |u, v| (u, 1.0 - v)),
        ("flip_u", |u, v| (1.0 - u, v)),
        ("flip_uv", |u, v| (1.0 - u, 1.0 - v)),
        ("swap_uv", |u, v| (v, u)),
        ("swap_flip_v", |u, v| (v, 1.0 - u)),
    ];

    let sample = |u: f32, v: f32| -> f32 {
        let x = (u * width as f32).clamp(0.0, (width - 1) as f32) as u32;
        let y = (v * height as f32).clamp(0.0, (height - 1) as f32) as u32;
        let at = ((y * width + x) * 4) as usize;
        0.299 * f32::from(rgba[at])
            + 0.587 * f32::from(rgba[at + 1])
            + 0.114 * f32::from(rgba[at + 2])
    };
    // A packed atlas leaves unwritten gutter between its islands, and that gutter is exactly zero.
    // A wrong orientation sends face interiors into it; the right one never does. This is
    // independent of the continuity metric and cannot be gamed by landing in a dark region.
    let is_gutter = |u: f32, v: f32| -> bool {
        let x = (u * width as f32).clamp(0.0, (width - 1) as f32) as u32;
        let y = (v * height as f32).clamp(0.0, (height - 1) as f32) as u32;
        let at = ((y * width + x) * 4) as usize;
        rgba[at] == 0 && rgba[at + 1] == 0 && rgba[at + 2] == 0
    };

    // One entry per triangle: world positions, world normal, and the three lm UVs.
    struct Face {
        world: [glam::Vec3; 3],
        normal: glam::Vec3,
        lm: [[f32; 2]; 3],
    }
    let mut faces: Vec<Face> = Vec::new();
    for draw in prepared.draws.iter() {
        if draw.floor == kdgame::level::gpu::Floor::Sky {
            continue;
        }
        let lightmapped = if draw.folds_lightmap {
            draw.state.lightmapped
        } else {
            draw.stages
                .iter()
                .any(|stage| stage.source == kdgame::level::gpu::StageSource::Lightmap)
        };
        if !lightmapped {
            continue;
        }
        let model = glam::Mat4::from_cols_array(&draw.model);
        for triangle in draw.indices.chunks_exact(3) {
            let v: Vec<_> = triangle
                .iter()
                .map(|index| &draw.vertices[*index as usize])
                .collect();
            let world = [
                model.transform_point3(glam::Vec3::from(v[0].position)),
                model.transform_point3(glam::Vec3::from(v[1].position)),
                model.transform_point3(glam::Vec3::from(v[2].position)),
            ];
            let normal = (world[1] - world[0]).cross(world[2] - world[0]);
            if normal.length() < 1e-6 {
                continue;
            }
            let lm = [v[0].lm_uv, v[1].lm_uv, v[2].lm_uv];
            if lm.iter().flatten().any(|value| !value.is_finite()) {
                continue;
            }
            faces.push(Face {
                world,
                normal: normal.normalize(),
                lm,
            });
        }
    }

    // Hash edges on quantized world endpoints (1/64 world unit), order-independent.
    let key = |a: glam::Vec3, b: glam::Vec3| -> ([i32; 3], [i32; 3]) {
        let q = |p: glam::Vec3| {
            [
                (p.x * 64.0) as i32,
                (p.y * 64.0) as i32,
                (p.z * 64.0) as i32,
            ]
        };
        let (qa, qb) = (q(a), q(b));
        if qa <= qb {
            (qa, qb)
        } else {
            (qb, qa)
        }
    };
    type EdgeKey = ([i32; 3], [i32; 3]);
    let mut edges: std::collections::HashMap<EdgeKey, Vec<(usize, usize)>> =
        std::collections::HashMap::new();
    for (index, face) in faces.iter().enumerate() {
        for corner in 0..3 {
            let k = key(face.world[corner], face.world[(corner + 1) % 3]);
            edges.entry(k).or_default().push((index, corner));
        }
    }

    // Sample just INSIDE each triangle, 15% of the way from the shared edge's midpoint toward the
    // opposite vertex: on the edge itself both triangles would sample the same texel by
    // construction, which would measure nothing.
    let inside = |face: &Face, corner: usize, map: fn(f32, f32) -> (f32, f32)| -> f32 {
        let (a, b, c) = (corner, (corner + 1) % 3, (corner + 2) % 3);
        let u = 0.425 * face.lm[a][0] + 0.425 * face.lm[b][0] + 0.15 * face.lm[c][0];
        let v = 0.425 * face.lm[a][1] + 0.425 * face.lm[b][1] + 0.15 * face.lm[c][1];
        let (u, v) = map(u, v);
        sample(u, v)
    };

    let mut gutter = [0u32; 6];
    let mut gutter_samples = 0u32;
    let mut sums = [0.0f64; 6];
    // Guard against a false win: a variant that simply lands everything in the atlas's dark
    // background would score a near-zero jump for a trivial reason. Track each variant's own mean
    // sampled luminance so the jump can be read RELATIVE to the signal it is measured against.
    let mut means = [0.0f64; 6];
    let mut pairs = 0u32;
    for sharing in edges.values() {
        if sharing.len() != 2 {
            continue;
        }
        let (left, right) = (sharing[0], sharing[1]);
        // Coplanar continuation only: across a wall/floor corner a real discontinuity is expected
        // and would drown the signal. 5 degrees.
        if faces[left.0].normal.dot(faces[right.0].normal).abs() < 0.996 {
            continue;
        }
        pairs += 1;
        for (index, (_, map)) in variants.iter().enumerate() {
            let a = inside(&faces[left.0], left.1, *map);
            let b = inside(&faces[right.0], right.1, *map);
            sums[index] += f64::from((a - b).abs());
            means[index] += f64::from(a + b) * 0.5;
        }
    }
    for face in faces.iter() {
        // Barycentric interior point, well away from the island's own edge texels.
        let (u, v) = (
            (face.lm[0][0] + face.lm[1][0] + face.lm[2][0]) / 3.0,
            (face.lm[0][1] + face.lm[1][1] + face.lm[2][1]) / 3.0,
        );
        gutter_samples += 1;
        for (index, (_, map)) in variants.iter().enumerate() {
            let (mu, mv) = map(u, v);
            if is_gutter(mu, mv) {
                gutter[index] += 1;
            }
        }
    }
    if gutter_samples > 0 {
        let report: Vec<String> = variants
            .iter()
            .enumerate()
            .map(|(index, (name, _))| {
                format!(
                    "{name}={:.2}%",
                    100.0 * f64::from(gutter[index]) / f64::from(gutter_samples)
                )
            })
            .collect();
        println!(
            "{level}: UV1 gutter hits over {gutter_samples} face centroids (lower = correct)  {}",
            report.join("  ")
        );
    }
    if pairs == 0 {
        println!("{level}: UV1 orientation: no coplanar shared edges to measure");
        return;
    }
    let report: Vec<String> = variants
        .iter()
        .enumerate()
        .map(|(index, (name, _))| {
            let jump = sums[index] / f64::from(pairs);
            let mean = means[index] / f64::from(pairs);
            format!(
                "{name}=jump {jump:.2}/mean {mean:.1}={:.3}",
                jump / mean.max(1e-6)
            )
        })
        .collect();
    println!(
        "{level}: UV1 orientation, mean cross-edge luminance jump over {pairs} coplanar pairs \
         (lower = correct)  {}",
        report.join("  ")
    );
}
