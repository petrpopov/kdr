//! Converts a shipped `.SKIN` (`SKN2`) into the `MASCEV04` byte stream the ORIGINAL
//! `vis_mesh.dll` accepts through `Vis::MeshMgr::embedMesh` — the input generator for the
//! `vis_mesh` differential oracle's skinned-mesh case
//! (`crates/vis_mesh/oracle/harness/direct_call/`).
//!
//! ```text
//! cargo run -q -p kdgame --example skin_to_masce -- <in.SKIN> <out.masce> [clip.SKEL] [time]
//! ```
//!
//! A `.SKIN` has no unposed geometry (every shipped vertex position is bit-exact zero — see
//! `SkinMesh::to_vis_mesh`'s doc), so the conversion is always OF A POSE. With a `clip.SKEL` the
//! pose is that clip sampled at `time` (default 0); without one, the pose is empty, which leaves
//! every influence at its bone-local offset.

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
