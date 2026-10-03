//! Порт-сторона дифференциального оракла `vis_mesh` плюс общие генераторы входов. Три
//! детерминированные подкоманды:
//!
//! ```text
//! cargo run -q -p vis_mesh --example oracle_trace -- extract <map.mllev> <n> <out.masce>
//! cargo run -q -p vis_mesh --example oracle_trace -- rays    <mesh.masce> <count> <out.rays>
//! cargo run -q -p vis_mesh --example oracle_trace -- trace   <mesh.masce> <rays.txt> [trace_type]
//! ```
//!
//! `extract` достаёт один шипнутый репозиторий `MASCEV04` из `.mllev`
//! (`root/general/shared/mesh/<n>` — ровно то, что `kdgame.exe` отдаёт `Vis::MeshMgr::embedMesh`,
//! `tests/masce_corpus.rs`); `rays` пишет список лучей по габаритам меша с фиксированным зерном —
//! обе стороны трассируют одинаковые лучи, ни одна их не выдумывает; `trace` печатает `<index>
//! <distance>` на луч в формате `oracle/harness/direct_call/trace_oracle.exe` оригинального
//! `vis_mesh.dll` под wine; потоки затем диффятся.

use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;

use mll_core::io::IbinStream;
use storage::registry::Registry;
use storage::repository::Repository;
use vis::algebra::{Point3, Vector3};
use vis_mesh::geometry::Ray3;
use vis_mesh::mesh::{Mesh, MASCE_TAG};
use vis_mesh::piece::TraceType;
use vis_mesh::state::MeshState;

/// Byte ranges of every `MASCEV04` repository embedded in a `.mllev` image. Found by the tag plus a
/// real `Repository::restore` (the same restore the runtime does), not by reimplementing the
/// enclosing archive framing — that reader lives in `kdgame`, which depends on this crate.
fn embedded_repository_ranges(bytes: &[u8], registry: &Registry) -> Vec<(usize, usize)> {
    let tag: Vec<u8> = MASCE_TAG.bytes().chain(std::iter::once(0u8)).collect();
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + tag.len() <= bytes.len() {
        let Some(found) = bytes[at..]
            .windows(tag.len())
            .position(|window| window == tag.as_slice())
        else {
            break;
        };
        let start = at + found;
        let mut stream = IbinStream::new(&bytes[start..]);
        match Repository::restore(&mut stream, MASCE_TAG, registry) {
            Ok(_) => {
                let end = start + stream.tell();
                out.push((start, end));
                at = end.max(start + 1);
            }
            Err(_) => at = start + 1,
        }
    }
    out
}

/// A tiny, fully specified LCG (Numerical Recipes' constants) so the ray list is reproducible on
/// any platform and in any language — the oracle's rays must not depend on a crate's RNG.
struct Lcg(u32);
impl Lcg {
    fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        // Top 24 bits -> [0, 1); avoids the low bits' short period.
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.next_f32()
    }
    /// A uniform index into a slice of `len` items (`len > 0`), from the same LCG stream.
    fn index(&mut self, len: usize) -> usize {
        ((self.next_f32() * len as f32) as usize).min(len - 1)
    }
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| a[k] - b[k])
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
/// Unit vector. `model_triangles` drops zero-area triangles, so the `+X` fallback is unreachable
/// for the ray classes; it exists only so a ray list can never carry a NaN.
fn normalize(a: [f32; 3]) -> [f32; 3] {
    let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if len > 0.0 {
        std::array::from_fn(|k| a[k] / len)
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// Каждый НЕВЫРОЖДЕННЫЙ треугольник меша тремя вершинами модели в порядке «кусок, затем индекс»;
/// класс лучей «в треугольник» целится в них. Нулевой площади исключены: в шипнутых мешах они есть
/// (`h_house` меш 103 — 20), любое барицентрическое взвешивание схлопывается в голую вершину
/// соседа, луч попадает в трещину, и реализации расходятся по причине, не связанной ни с одной.
fn model_triangles(mesh: &Mesh) -> Vec<[[f32; 3]; 3]> {
    let mut out = Vec::new();
    for piece in &mesh.raw_pieces {
        for tri in piece.indices.chunks_exact(3) {
            let idx = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            if idx.iter().all(|&i| i < piece.vertices.len()) {
                let corners = [
                    piece.vertices[idx[0]].0,
                    piece.vertices[idx[1]].0,
                    piece.vertices[idx[2]].0,
                ];
                let n = cross(sub(corners[1], corners[0]), sub(corners[2], corners[0]));
                if n[0] != 0.0 || n[1] != 0.0 || n[2] != 0.0 {
                    out.push(corners);
                }
            }
        }
    }
    out
}

fn model_bounds(mesh: &Mesh) -> ([f32; 3], [f32; 3]) {
    let mut low = [f32::INFINITY; 3];
    let mut high = [f32::NEG_INFINITY; 3];
    for piece in &mesh.raw_pieces {
        for vertex in &piece.vertices {
            for axis in 0..3 {
                low[axis] = low[axis].min(vertex.0[axis]);
                high[axis] = high[axis].max(vertex.0[axis]);
            }
        }
    }
    if low[0] > high[0] {
        (low, high) = ([-1.0; 3], [1.0; 3]);
    }
    (low, high)
}

/// Детерминированные лучи пяти классов: в лоб через коробку, вскользь по граням, **в треугольник**
/// (перпендикуляр на внутренность названного треугольника с обеих сторон), параллельные осям
/// (знаменатель slab ровно ноль), в упор изнутри. Класса «позади начала» нет НАМЕРЕННО: луч от меша
/// измерял ничего (0 попаданий на обеих сторонах на каждом меше), и удаление `if t < 0.0 { return
/// None }` порта давало расхождения только у класса в упор (differ читает отрицательную дистанцию
/// как промах); баг отрицательного `t` виден лишь при геометрии С ОБЕИХ сторон начала, что даёт
/// класс «в треугольник» (луч вдоль нормали с отступом `radius/4`): hit rate 4160/4160, удаление
/// гарда даёт 28 из 50 выборочных расхождений, добавление back-face culling краснит 12 из 12
/// диффнутых пар (единственный класс, бьющий в треугольник сзади). Два варианта отвергнуты замером
/// — меряли обусловленность конфигурации, не порт: целиться точно в вершину/середину ребра (луч в
/// трещину, 1402 из 41600 лучей расходятся случайно) и на `1e-3` внутрь угла по случайному
/// направлению (дистанция скользящего попадания усиливается `1/sin(incidence)`).
fn generate_rays(mesh: &Mesh, count: usize) -> Vec<Ray3> {
    let (low, high) = model_bounds(mesh);
    let extent = [
        (high[0] - low[0]).max(1e-3),
        (high[1] - low[1]).max(1e-3),
        (high[2] - low[2]).max(1e-3),
    ];
    let radius = extent.iter().fold(0.0f32, |a, &b| a.max(b));

    let triangles = model_triangles(mesh);
    let mut rng = Lcg(0x5EED_1234);
    let mut rays = Vec::with_capacity(count);
    for index in 0..count {
        let ray = match index % 5 {
            // 0: head-on — from outside the box straight at a random interior point.
            0 => {
                let target = [
                    rng.range(low[0], high[0]),
                    rng.range(low[1], high[1]),
                    rng.range(low[2], high[2]),
                ];
                let direction = [
                    rng.range(-1.0, 1.0),
                    rng.range(-1.0, 1.0),
                    rng.range(-1.0, 1.0),
                ];
                let origin = [
                    target[0] - direction[0] * radius * 2.0,
                    target[1] - direction[1] * radius * 2.0,
                    target[2] - direction[2] * radius * 2.0,
                ];
                Ray3::new(Vector3(direction), Point3(origin))
            }
            // 1: grazing — travels along +X just outside a face of the box.
            1 => Ray3::new(
                Vector3([1.0, 0.0, 0.0]),
                Point3([
                    low[0] - radius,
                    high[1] + rng.range(-0.02, 0.02) * extent[1],
                    rng.range(low[2], high[2]),
                ]),
            ),
            // 2: triangle-targeted — perpendicular onto a NAMED triangle's interior, from either
            // side.
            2 if !triangles.is_empty() => {
                let tri = triangles[rng.index(triangles.len())];
                // Barycentric weights that stay a safe distance inside the triangle: the smallest
                // is 0.2, so the target is never near an edge or a corner.
                let w = match rng.index(6) {
                    0 => [0.5, 0.25, 0.25],
                    1 => [0.25, 0.5, 0.25],
                    2 => [0.25, 0.25, 0.5],
                    3 => [0.4, 0.4, 0.2],
                    4 => [0.2, 0.4, 0.4],
                    _ => [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
                };
                let target: [f32; 3] =
                    std::array::from_fn(|k| w[0] * tri[0][k] + w[1] * tri[1][k] + w[2] * tri[2][k]);
                // Approach along the triangle's own normal, from one side or the other -- half of
                // these are deliberately BACK-FACE hits, which nothing else in the ray list checks
                // and which the double-sided contract (`ray_vs_triangle` culls nothing) depends on.
                let n = normalize(cross(sub(tri[1], tri[0]), sub(tri[2], tri[0])));
                let side = if rng.next_f32() < 0.5 { 1.0 } else { -1.0 };
                let standoff = radius * 0.25;
                Ray3::new(
                    Vector3(std::array::from_fn(|k| -side * n[k])),
                    Point3(std::array::from_fn(|k| target[k] + side * n[k] * standoff)),
                )
            }
            // A mesh with no triangles at all has no boundary to aim at; fall through to the
            // point-blank class rather than emitting a differently-shaped ray list.
            2 => Ray3::new(
                Vector3([
                    rng.range(-1.0, 1.0),
                    rng.range(-1.0, 1.0),
                    rng.range(-1.0, 1.0),
                ]),
                Point3([
                    rng.range(low[0], high[0]),
                    rng.range(low[1], high[1]),
                    rng.range(low[2], high[2]),
                ]),
            ),
            // 3: axis-parallel — a slab-test denominator of exactly zero on two axes.
            3 => Ray3::new(
                Vector3([0.0, 0.0, 1.0]),
                Point3([
                    rng.range(low[0], high[0]),
                    rng.range(low[1], high[1]),
                    low[2] - radius,
                ]),
            ),
            // 4: point-blank — origin INSIDE the mesh's own box (the aim-bug shape).
            _ => Ray3::new(
                Vector3([
                    rng.range(-1.0, 1.0),
                    rng.range(-1.0, 1.0),
                    rng.range(-1.0, 1.0),
                ]),
                Point3([
                    rng.range(low[0], high[0]),
                    rng.range(low[1], high[1]),
                    rng.range(low[2], high[2]),
                ]),
            ),
        };
        rays.push(ray);
    }
    rays
}

fn read_rays(path: &Path) -> Vec<Ray3> {
    let text = std::fs::read_to_string(path).expect("readable ray list");
    text.lines()
        .filter_map(|line| {
            let values: Vec<f32> = line
                .split_whitespace()
                .filter_map(|token| token.parse().ok())
                .collect();
            (values.len() == 6).then(|| {
                Ray3::new(
                    Vector3([values[0], values[1], values[2]]),
                    Point3([values[3], values[4], values[5]]),
                )
            })
        })
        .collect()
}

fn load_mesh(path: &Path) -> Mesh {
    let bytes = std::fs::read(path).expect("readable MASCEV04 mesh");
    Mesh::from_masce(&bytes).expect("valid MASCEV04 mesh")
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: oracle_trace <extract|rays|trace> ...";
    let Some(command) = args.first().map(String::as_str) else {
        eprintln!("{usage}");
        return ExitCode::FAILURE;
    };
    match command {
        "extract" => {
            let (map, index, out) = (&args[1], args[2].parse::<usize>().unwrap(), &args[3]);
            let mut registry = Registry::new();
            vis::register_all(&mut registry);
            let bytes = std::fs::read(map).expect("readable map");
            let ranges = embedded_repository_ranges(&bytes, &registry);
            eprintln!("{map}: {} embedded MASCEV04 repositories", ranges.len());
            let (start, end) = ranges[index];
            std::fs::write(out, &bytes[start..end]).expect("writable output");
            let mesh = Mesh::from_masce(&bytes[start..end]).expect("valid mesh");
            eprintln!(
                "wrote {out} ({} bytes): {} pieces, {} vertices, {} triangles",
                end - start,
                mesh.raw_pieces.len(),
                mesh.raw_pieces
                    .iter()
                    .map(|p| p.vertices.len())
                    .sum::<usize>(),
                mesh.raw_pieces
                    .iter()
                    .map(|p| p.indices.len() / 3)
                    .sum::<usize>(),
            );
        }
        // Re-serialize a MASCEV04 mesh through this crate's writer. Tracing the ORIGINAL DLL on
        // both the shipped bytes and these gives a differential check of `Mesh::to_masce` against
        // the original loader, not just against our own reader.
        "rewrite" => {
            let mesh = load_mesh(Path::new(&args[1]));
            let bytes = mesh.to_masce();
            std::fs::write(&args[2], &bytes).expect("writable output");
            eprintln!("rewrote {} -> {} ({} bytes)", args[1], args[2], bytes.len());
        }
        "rays" => {
            let mesh = load_mesh(Path::new(&args[1]));
            let count = args[2].parse::<usize>().unwrap();
            let mut out = String::new();
            for ray in generate_rays(&mesh, count) {
                out.push_str(&format!(
                    "{:.9} {:.9} {:.9} {:.9} {:.9} {:.9}\n",
                    ray.dir.0[0],
                    ray.dir.0[1],
                    ray.dir.0[2],
                    ray.origin.0[0],
                    ray.origin.0[1],
                    ray.origin.0[2]
                ));
            }
            std::fs::write(&args[3], out).expect("writable ray list");
            eprintln!("wrote {} rays to {}", count, args[3]);
        }
        "trace" => {
            let mesh = load_mesh(Path::new(&args[1]));
            let rays = read_rays(Path::new(&args[2]));
            let trace_type = args.get(3).map(|value| match value.as_str() {
                "0" => TraceType::Cursor,
                "1" => TraceType::Visibility,
                _ => TraceType::Physics,
            });
            let state = MeshState::new(Rc::new(mesh));
            println!("RAYS BEGIN");
            for (index, ray) in rays.iter().enumerate() {
                let distance = match trace_type {
                    Some(kind) => state.trace_ray_typed(ray, kind),
                    None => state.trace_ray(ray),
                };
                println!("{index} {distance:.9}");
            }
            println!("RAYS END {}", rays.len());
        }
        _ => {
            eprintln!("{usage}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
