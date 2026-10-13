//! Пролёты камеры `models/<карта>.cameras` и пути `LVLSPL` `.bsp` на настоящих данных. 1.8 и
//! ремастер лежат на диске T7 машины разработчика; нет каталога — пропуск. Числа берутся из самих
//! данных (`tests/README.md`), а не зашиваются.
use kdgame::data::level::bsp;
use kdgame::data::level::cameras;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
use kdgame::logic::hex::world_to_hex_coords;
use std::path::PathBuf;

const PC18: &str = "/Volumes/T7/Games/ParadiseCracked_1.8.0";
const REMASTERS: &[&str] = &[
    "/Volumes/T7/Games/ParadiseCrackedRemaster",
    "/Volumes/T7/Games/ParadiseCrackedRemaster_2.05",
];

fn install(dir: &str) -> Option<Assets> {
    let root = PathBuf::from(dir);
    if root.is_dir() {
        Some(Assets::with_mod(root, ""))
    } else {
        eprintln!("нет {dir} — пропуск");
        None
    }
}

/// У 1.8 два файла пролётов; оба разбираются, у каждой камеры оба трека непусты, времена идут
/// по возрастанию, и камера на каждом ключе не смотрит вверх, а её «верх» над горизонтом (порядок
/// кватерниона и `w = −w` верны).
#[test]
fn preremaster_camera_files_parse_and_every_key_stands_upright() {
    let Some(assets) = install(PC18) else { return };
    let mut seen = 0;
    for level in ["h_house", "prison"] {
        let Some(bytes) = assets.read_bytes(&cameras::logical_path(level)) else {
            continue;
        };
        let parsed = cameras::parse(&bytes).expect(level);
        assert!(!parsed.is_empty(), "{level}");
        for (name, track) in &parsed.by_name {
            assert!(!track.keys.angles.is_empty() && !track.keys.trans.is_empty());
            assert!(track.keys.trans.windows(2).all(|w| w[0].t < w[1].t));
            for key in &track.keys.angles {
                // Взгляд не вверх, «верх» камеры (`R(w=−w)·(0,1,0)`, его `z` = `2(yz − wx)`) над
                // горизонтом. Без `w = −w` «верх» уходил бы под горизонт.
                let f = track.forward(key.t);
                let [w, x, y, z] = key.rot;
                let up_z = 2.0 * (y * z - w * x);
                assert!(f[2] < 0.05, "{level}/{name} t={}: {f:?}", key.t);
                assert!(up_z > 0.0, "{level}/{name} t={}: up.z={up_z}", key.t);
            }
            assert!(track.duration() > 0.0);
        }
        seen += 1;
    }
    assert!(seen > 0, "у 1.8 нет ни одного .cameras");
    // Сцена Episode2::Scene1 зовёт пролёт prison `Camera01`.
    let prison = cameras::parse(&assets.read_bytes("models/prison.cameras").unwrap()).unwrap();
    assert!(prison.get("Camera01").is_some());
}

/// Ремастер (и 2.05) пролётов не несёт: читатель находит пустоту, а не ошибку.
#[test]
fn remasters_have_no_camera_files() {
    for dir in REMASTERS {
        let Some(assets) = install(dir) else { continue };
        for level in ["h_house", "prison"] {
            assert!(
                assets.read_bytes(&cameras::logical_path(level)).is_none(),
                "{dir}: {level}"
            );
        }
    }
}

/// Пути `LVLSPL` всех карт 1.8 читаются до последнего байта; у маршрутов вида 0 число кусков =
/// число флагов внутри пути + 1, каждый кусок непуст и лежит в клетках неотрицательных координат.
#[test]
fn preremaster_routes_parse_on_every_map_and_chunk_by_flags() {
    let Some(assets) = install(PC18) else { return };
    let mut with_routes = 0;
    let maps: Vec<String> = assets
        .list_directory("models")
        .into_iter()
        .filter_map(|path| {
            let file = path.rsplit('/').next()?.to_ascii_lowercase();
            // Двойники macOS `._*` на T7 — не карты.
            if file.starts_with("._") {
                return None;
            }
            file.strip_suffix(".bsp").map(str::to_owned)
        })
        .collect();
    assert!(!maps.is_empty(), "у 1.8 не нашлось ни одной .bsp");
    for level in maps {
        let Ok(bytes) = assets.level_bytes(&level) else {
            continue;
        };
        if !bsp::is_bsp(&bytes) {
            continue;
        }
        let routes = bsp::routes(&level, &bytes).expect(&level);
        if !routes.is_empty() {
            with_routes += 1;
        }
        for route in routes.iter().filter(|r| r.kind == 0) {
            let inner_flags = route.points[..route.points.len() - 1]
                .iter()
                .filter(|p| p.flag != 0)
                .count();
            let chunks = route.cells_by_chunk(world_to_hex_coords);
            assert_eq!(chunks.len(), inner_flags + 1, "{level}/{}", route.name);
            for chunk in &chunks {
                assert!(!chunk.is_empty(), "{level}/{}", route.name);
                assert!(chunk.iter().all(|&(x, y)| x >= 0 && y >= 0));
            }
        }
    }
    assert!(with_routes > 0, "у 1.8 нет ни одной карты с LVLSPL");
}
