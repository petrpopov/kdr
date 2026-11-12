//! Превращает поставочный `.SKIN` (`SKN2`) в бинарный glTF 2.0 (`.glb`) — для сайта KDRPort
//! (hero-сцена). Поза — клип `.SKEL` в момент `time` (как в `skin_to_masce`); без клипа — пустая поза.
//!
//! ```text
//! cargo run -q -p kdgame --example skin_to_gltf -- <in.SKIN> <out.glb> [clip.SKEL] [time]
//! ```
//!
//! Пишет позиции, нормали, UV и индексы каждого куска; материал куска — по имени материала меша
//! (без текстур: сайт назначает текстуры сам). Оси и масштаб — как в данных игры.

use std::collections::BTreeSet;
use std::path::PathBuf;

use kdgame::model::pose::Clip;
use kdgame::model::skel::{Skel, Track};
use kdgame::model::skin_mesh::{DeformedMesh, SkinMesh};
use kdgame::model::skn2::Skin;
use serde_json::{json, Map, Value};

struct Prim {
    material: String,
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u16>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: skin_to_gltf <in.SKIN> <out.glb> [clip.SKEL] [time]");
        std::process::exit(2);
    }
    let input = PathBuf::from(&args[0]);
    let name = input
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("skin")
        .to_owned();
    let bytes = std::fs::read(&input).expect("readable .SKIN");
    let skin = Skin::parse(&name, &bytes).expect("a SKN2-magic .SKIN");
    let mesh = SkinMesh::build(&skin).expect("buildable skin");

    let clip = match args.get(2) {
        Some(path) => {
            let clip_bytes = std::fs::read(path).expect("readable .SKEL");
            Clip::from_skel(Skel::parse(path, &clip_bytes).expect("a SKEL-magic clip"))
        }
        None => Clip::from_skel(Skel {
            version: 0x8001,
            root: Track::default(),
            bones: Vec::new(),
        }),
    };
    let time: f32 = args.get(3).and_then(|t| t.parse().ok()).unwrap_or(0.0);

    let pose = clip.sample(time);
    let binding = mesh.bind_to(&pose);
    let mut deformed = DeformedMesh::for_mesh(&mesh);
    mesh.deform(&pose, &binding, &mut deformed);
    let vis = mesh.to_vis_mesh(&deformed, &name);

    let prims: Vec<Prim> = vis
        .raw_pieces
        .iter()
        .filter(|p| !p.vertices.is_empty() && !p.indices.is_empty())
        .map(|p| Prim {
            material: vis
                .materials
                .get(p.material_index as usize)
                .map_or_else(|| "default".to_owned(), |m| m.name.clone()),
            positions: p.vertices.iter().map(|v| v.0).collect(),
            normals: p.normals.iter().map(|v| v.0).collect(),
            uvs: p.tex_coords.iter().map(|v| v.0).collect(),
            indices: p.indices.clone(),
        })
        .collect();

    let glb = write_glb(&name, &prims);
    std::fs::write(&args[1], &glb).expect("writable output");
    let materials: BTreeSet<&str> = prims.iter().map(|p| p.material.as_str()).collect();
    eprintln!(
        "{} -> {} ({} bytes): {} pieces, {} vertices, {} triangles, materials: {:?}",
        args[0],
        args[1],
        glb.len(),
        prims.len(),
        prims.iter().map(|p| p.positions.len()).sum::<usize>(),
        prims.iter().map(|p| p.indices.len() / 3).sum::<usize>(),
        materials,
    );
}

fn bounds(points: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in points {
        for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(p) {
            *l = l.min(*v);
            *h = h.max(*v);
        }
    }
    (lo, hi)
}

fn push_view(bin: &mut Vec<u8>, views: &mut Vec<Value>, data: &[u8], target: u32) -> usize {
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let offset = bin.len();
    bin.extend_from_slice(data);
    views.push(json!({
        "buffer": 0, "byteOffset": offset, "byteLength": data.len(), "target": target
    }));
    views.len() - 1
}

fn f32_bytes<const N: usize>(items: &[[f32; N]]) -> Vec<u8> {
    items
        .iter()
        .flat_map(|v| v.iter().flat_map(|x| x.to_le_bytes()))
        .collect()
}

fn write_glb(name: &str, prims: &[Prim]) -> Vec<u8> {
    const ARRAY_BUFFER: u32 = 34962;
    const ELEMENT_ARRAY_BUFFER: u32 = 34963;
    const FLOAT: u32 = 5126;
    const UNSIGNED_SHORT: u32 = 5123;

    let mut bin: Vec<u8> = Vec::new();
    let mut views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();
    let mut materials: Vec<String> = Vec::new();
    let mut primitives: Vec<Value> = Vec::new();

    for p in prims {
        let mut attributes = Map::new();

        let view = push_view(&mut bin, &mut views, &f32_bytes(&p.positions), ARRAY_BUFFER);
        let (lo, hi) = bounds(&p.positions);
        accessors.push(json!({
            "bufferView": view, "componentType": FLOAT, "count": p.positions.len(),
            "type": "VEC3", "min": lo, "max": hi
        }));
        attributes.insert("POSITION".into(), json!(accessors.len() - 1));

        if p.normals.len() == p.positions.len() {
            let view = push_view(&mut bin, &mut views, &f32_bytes(&p.normals), ARRAY_BUFFER);
            accessors.push(json!({
                "bufferView": view, "componentType": FLOAT, "count": p.normals.len(), "type": "VEC3"
            }));
            attributes.insert("NORMAL".into(), json!(accessors.len() - 1));
        }
        if p.uvs.len() == p.positions.len() {
            let view = push_view(&mut bin, &mut views, &f32_bytes(&p.uvs), ARRAY_BUFFER);
            accessors.push(json!({
                "bufferView": view, "componentType": FLOAT, "count": p.uvs.len(), "type": "VEC2"
            }));
            attributes.insert("TEXCOORD_0".into(), json!(accessors.len() - 1));
        }

        let index_bytes: Vec<u8> = p.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let view = push_view(&mut bin, &mut views, &index_bytes, ELEMENT_ARRAY_BUFFER);
        accessors.push(json!({
            "bufferView": view, "componentType": UNSIGNED_SHORT, "count": p.indices.len(),
            "type": "SCALAR"
        }));
        let indices = accessors.len() - 1;

        let material = if let Some(found) = materials.iter().position(|m| m == &p.material) {
            found
        } else {
            materials.push(p.material.clone());
            materials.len() - 1
        };
        primitives.push(json!({
            "attributes": Value::Object(attributes), "indices": indices, "material": material
        }));
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let gltf = json!({
        "asset": { "version": "2.0", "generator": "kdrport skin_to_gltf" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0, "name": name }],
        "meshes": [{ "name": name, "primitives": primitives }],
        "materials": materials.iter().map(|m| json!({
            "name": m,
            "pbrMetallicRoughness": { "baseColorFactor": [0.5, 0.5, 0.5, 1.0], "metallicFactor": 0.0 }
        })).collect::<Vec<_>>(),
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": views,
        "accessors": accessors,
    });
    let mut json_bytes = serde_json::to_vec(&gltf).expect("serializable glTF");
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67_u32.to_le_bytes()); // "glTF"
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&u32::try_from(total).expect("glb < 4 GiB").to_le_bytes());
    out.extend_from_slice(
        &u32::try_from(json_bytes.len())
            .expect("json < 4 GiB")
            .to_le_bytes(),
    );
    out.extend_from_slice(&0x4E4F_534A_u32.to_le_bytes()); // "JSON"
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&u32::try_from(bin.len()).expect("bin < 4 GiB").to_le_bytes());
    out.extend_from_slice(&0x004E_4942_u32.to_le_bytes()); // "BIN\0"
    out.extend_from_slice(&bin);
    out
}
