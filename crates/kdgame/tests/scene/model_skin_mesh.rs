//! Тесты `kdgame::model::skin_mesh` — разобранный `.SKIN` в деформируемый меш и деформация по позе
//! `.SKEL`. Юнит-мутационное покрытие (формула row-vector/сопряжённый, расположение `pad0`/`pad1`,
//! вывод индекса корзины, игнорируемый 5-й float веса, регистронезависимые кости) — в
//! `src/model/skin_mesh.rs`, на вручную собранных `Skin`. Здесь корпус целиком (540 `SKN2` + 72
//! legacy `SKIN\0`): ранее измеренные инварианты (веса в сумме 1.0, цели bind внутри куска)
//! держатся для этого читателя; `hacker_base.SKIN` в позе первого ключа `ac_gs_fall.SKEL` обязан
//! дать связное человеческое тело с измеренной ограничивающей коробкой и распределением длин рёбер.

use crate::common::require_game_dir;
use std::path::{Path, PathBuf};

use glam::Vec3;
use kdgame::model::pose::Clip;
use kdgame::model::skel::Skel;
use kdgame::model::skin_mesh::{DeformedMesh, SkinMesh};
use kdgame::model::skn2::Skin;

fn game_dir() -> Option<PathBuf> {
    Some(require_game_dir())
}

/// Recursively collects every `.SKIN`-suffixed file (case-insensitive — the shipped tree mixes
/// `.SKIN` and `.skin`), matching `tests/model_skn2.rs`'s own corpus walk.
fn find_skin_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            find_skin_files(&path, out);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("skin"))
        {
            out.push(path);
        }
    }
}

// Whole-corpus gate

/// Каждый шипнутый `.SKIN` (540 `SKN2` + 72 legacy `SKIN\0`, тот же набор, что пинит
/// `tests/model_skn2.rs`) строится в [`SkinMesh`] без ошибки, веса влияний каждой вершины
/// суммируются в `1.0` (измеренный факт), итоги совпадают с независимым Python-замером до читателя
/// (SKN2: 540 файлов, 1,122,778 вершин, 1,486,789 влияний; legacy: 16,547 вершин, 19,084 влияния):
/// регресс в любую сторону сдвигает число. Одно измеренное legacy-исключение: транскод оригинала
/// имеет сборщики корзин только для k = 1..5, вершина с большим числом влияний не получает bind
/// (сумма 0) — в корпусе одна, `businesswoman.SKIN` кусок 0 вершина 294 (7 влияний), оригинал тоже
/// рисует её в начале координат; любая ДРУГАЯ непривязанная отвергается.
#[test]
fn every_parsed_skn2_file_builds_into_a_weight_consistent_skin_mesh() {
    let Some(base) = game_dir() else {
        eprintln!("skip: no KDR_GAME_DIR set and no default game dir found -- see game_dir()");
        return;
    };
    let root = base.join("Data_unpacked");
    let mut files = Vec::new();
    find_skin_files(&root, &mut files);
    files.sort();

    let mut parsed_skn2 = 0usize;
    let mut parsed_legacy = 0usize;
    let mut built = 0usize;
    let mut total_vertices = 0usize;
    let mut total_influences = 0usize;
    let mut build_failures: Vec<String> = Vec::new();
    let mut weight_sum_failures: Vec<String> = Vec::new();
    let mut unbound_failures: Vec<String> = Vec::new();

    for path in &files {
        let bytes =
            std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let name = path.to_string_lossy();
        let Ok(skin) = Skin::parse(&name, &bytes) else {
            continue; // a text-magic skin: out of scope for this reader, see model_skn2.rs
        };
        if bytes.starts_with(b"SKN2\0") {
            parsed_skn2 += 1;
        } else {
            parsed_legacy += 1;
        }

        match SkinMesh::build(&skin) {
            Ok(mesh) => {
                built += 1;
                for (piece_index, piece) in mesh.pieces().iter().enumerate() {
                    for vertex_index in 0..piece.uvs.len() {
                        let influences = mesh.influences(piece_index, vertex_index);
                        total_vertices += 1;
                        total_influences += influences.len();
                        if influences.is_empty() {
                            // Allowed only for the one measured k>5 vertex (see the doc above);
                            // an SKN2 file always binds every vertex, so any other unbound
                            // vertex is lost geometry.
                            let is_the_measured_degenerate_vertex = bytes.starts_with(b"SKIN\0")
                                && name.ends_with("businesswoman.SKIN")
                                && piece_index == 0
                                && vertex_index == 294;
                            if !is_the_measured_degenerate_vertex {
                                unbound_failures.push(format!(
                                    "{name}: piece {piece_index} vertex {vertex_index} has no \
                                     influence"
                                ));
                            }
                            continue;
                        }
                        let weight_sum: f32 =
                            influences.iter().map(|influence| influence.weight).sum();
                        if (weight_sum - 1.0).abs() > 1.0e-3 {
                            weight_sum_failures.push(format!(
                                "{}: piece {piece_index} vertex {vertex_index}: weight sum {weight_sum}",
                                path.display()
                            ));
                        }
                    }
                }
            }
            Err(error) => build_failures.push(format!("{}: {error}", path.display())),
        }
    }

    eprintln!(
        "skin_mesh corpus: {} .SKIN files, {parsed_skn2} parsed as SKN2, {parsed_legacy} parsed \
         as legacy SKIN\\0, {built} built, {total_vertices} vertices, {total_influences} \
         influences",
        files.len(),
    );

    assert!(
        build_failures.is_empty(),
        "unexpected SkinMesh::build failures, first few: {:?}",
        &build_failures[..build_failures.len().min(5)]
    );
    assert!(
        weight_sum_failures.is_empty(),
        "unexpected weight-sum drift, first few: {:?}",
        &weight_sum_failures[..weight_sum_failures.len().min(5)]
    );
    assert!(
        unbound_failures.is_empty(),
        "unexpected unbound vertices, first few: {:?}",
        &unbound_failures[..unbound_failures.len().min(5)]
    );

    assert_eq!(parsed_skn2, 540, "shipped files parsing as SKN2");
    assert_eq!(parsed_legacy, 72, "shipped files parsing as legacy SKIN\\0");
    assert_eq!(built, 612, "every parsed file must build cleanly");
    assert_eq!(
        total_vertices, 1_139_325,
        "total vertices across the corpus (1,122,778 SKN2 + 16,547 legacy)"
    );
    assert_eq!(
        total_influences, 1_505_873,
        "total influences across the corpus (1,486,789 SKN2 + 19,084 legacy)"
    );
}

// Worked example: hacker_base.SKIN posed by ac_gs_fall.SKEL's first key

/// A worked example, measured here against this crate's actual
/// reader/sampler/deformer rather than the Python byte-follower used to derive the numbers before
/// this module was written: `hacker_base.SKIN` deformed by `ac_gs_fall.SKEL`'s first keyframe
/// (`Clip::sample(0.0)`, which clamps every independently-timed track to its first key — see
/// `pose.rs`'s doc) produces a connected human body, not a torn-apart pile of parts.
#[test]
fn hacker_base_posed_by_ac_gs_fall_first_key_is_a_connected_human() {
    let Some(game_dir) = game_dir() else {
        eprintln!("skip: no KDR_GAME_DIR set and no default game dir found -- see game_dir()");
        return;
    };
    let base = game_dir.join("Data_unpacked");
    let skin_path = base.join("kdr_animations/Animations/Skins/Characters/hacker_base.SKIN");
    let skel_path = base.join("datavz/Animations/Anims/characters/ac_gs_fall.SKEL");
    let (Ok(skin_bytes), Ok(skel_bytes)) = (std::fs::read(&skin_path), std::fs::read(&skel_path))
    else {
        eprintln!(
            "skip: hacker_base.SKIN / ac_gs_fall.SKEL unavailable ({}, {})",
            skin_path.display(),
            skel_path.display()
        );
        return;
    };

    let skin = Skin::parse("hacker_base", &skin_bytes).expect("hacker_base.SKIN parses");
    let mesh = SkinMesh::build(&skin).expect("hacker_base.SKIN builds into a SkinMesh");
    let skel = Skel::parse("ac_gs_fall", &skel_bytes).expect("ac_gs_fall.SKEL parses");
    let clip = Clip::from_skel(skel);
    let pose = clip.sample(0.0);

    let binding = mesh.bind_to(&pose);
    let mut deformed = DeformedMesh::for_mesh(&mesh);
    mesh.deform(&pose, &binding, &mut deformed);

    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    let mut edge_lengths: Vec<f32> = Vec::new();
    for (piece_index, piece) in mesh.pieces().iter().enumerate() {
        let positions = deformed.piece(piece_index);
        for &position in positions {
            min = min.min(position);
            max = max.max(position);
        }
        for triangle in piece.indices.chunks_exact(3) {
            let a = positions[triangle[0] as usize];
            let b = positions[triangle[1] as usize];
            let c = positions[triangle[2] as usize];
            edge_lengths.push(a.distance(b));
            edge_lengths.push(b.distance(c));
            edge_lengths.push(c.distance(a));
        }
    }

    assert!(
        !edge_lengths.is_empty(),
        "hacker_base.SKIN has at least one triangle"
    );
    let mean_edge: f32 = edge_lengths.iter().sum::<f32>() / edge_lengths.len() as f32;
    let max_edge: f32 = edge_lengths.iter().copied().fold(0.0f32, f32::max);

    eprintln!(
        "hacker_base @ ac_gs_fall[0]: bbox min {min:?} max {max:?}, {} edges, mean {mean_edge}, \
         max {max_edge}",
        edge_lengths.len()
    );

    // Bounding box, per the task: x[-0.34..0.27] y[-0.38..0.26] z[0.00..1.56].
    assert!((min.x - -0.34).abs() < 0.01, "min.x = {}", min.x);
    assert!((max.x - 0.27).abs() < 0.01, "max.x = {}", max.x);
    assert!((min.y - -0.38).abs() < 0.01, "min.y = {}", min.y);
    assert!((max.y - 0.26).abs() < 0.01, "max.y = {}", max.y);
    assert!((min.z - 0.00).abs() < 0.01, "min.z = {}", min.z);
    assert!((max.z - 1.56).abs() < 0.01, "max.z = {}", max.z);

    // A torn-apart (wrong-convention) mesh measures ~0.0315 mean / ~0.51 max instead; the
    // tolerances below are tight enough to fail on that reading but loose enough for f32 vs. the
    // f64 Python reference's last-digit drift.
    assert!(
        (mean_edge - 0.0269).abs() < 0.002,
        "mean edge length {mean_edge}, expected ~0.0269"
    );
    assert!(
        (max_edge - 0.162).abs() < 0.02,
        "max edge length {max_edge}, expected ~0.162"
    );
}
