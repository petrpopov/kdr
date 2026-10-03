//! Превращает поставочный `.SKIN` (`SKN2`) в байтовый поток `MASCEV04`, который ОРИГИНАЛЬНЫЙ `vis_mesh.dll` принимает через `Vis::MeshMgr::embedMesh` — генератор входов для случая скиннингового меша в дифф-оракуле `vis_mesh` (`crates/vis_mesh/oracle/harness/direct_call/`).
//!
//! ```text
//! cargo run -q -p kdgame --example skin_to_masce -- <in.SKIN> <out.masce> [clip.SKEL] [time]
//! ```
//!
//! У `.SKIN` нет непозированной геометрии (каждая поставочная позиция вершины — ровно ноль бит в бит, см. док `SkinMesh::to_vis_mesh`), поэтому преобразование всегда ИЗ ПОЗЫ. С `clip.SKEL` поза — этот клип, взятый в `time` (по умолчанию 0); без него поза пуста, что оставляет каждое влияние на его локальном смещении кости.

use std::path::PathBuf;

use kdgame::model::pose::Clip;
use kdgame::model::skel::{Skel, Track};
use kdgame::model::skin_mesh::{DeformedMesh, SkinMesh};
use kdgame::model::skn2::Skin;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: skin_to_masce <in.SKIN> <out.masce> [clip.SKEL] [time]");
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
    let masce = vis.to_masce();
    std::fs::write(&args[1], &masce).expect("writable output");
    eprintln!(
        "{} -> {} ({} bytes): {} pieces, {} vertices, {} triangles",
        args[0],
        args[1],
        masce.len(),
        vis.raw_pieces.len(),
        vis.raw_pieces
            .iter()
            .map(|p| p.vertices.len())
            .sum::<usize>(),
        vis.raw_pieces
            .iter()
            .map(|p| p.indices.len() / 3)
            .sum::<usize>(),
    );
}
