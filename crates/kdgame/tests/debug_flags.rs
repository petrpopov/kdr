//! Headless real-data gate for the `-entry N` and `-phase N` debug flags
//! (`LaunchOptions::entry`/`phase`, `GameScene::aim_camera_at_entry`/`load_debug`).
//!
//! Uses `h_house`, which HANDOFF.md records as having exactly 3 crossing-point slots (`Joint`
//! bits 1..=3), and `suburbia_night`, the one shipped map with an `.mllev` but no `.grid`
//! (`logic/grid.rs`'s doc comment) -- the case where `-entry` has nothing to read at all.

use kdgame::core::cli::LaunchOptions;
use kdgame::core::config::SystemConfig;
use kdgame::level::camera::Camera;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::camera_take::EntityTake;
use kdgame::logic::carried;
use kdgame::logic::grid::Grid;
use kdgame::logic::items::ItemTables;
use kdgame::logic::transitions::CrossingPoints;
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

/// `h_house.grid`, parsed straight off disk (not through `Assets`) so the expected crossing-point
/// centroids below are computed independently of `GameScene`/`Assets::grid_bytes`.
fn h_house_grid() -> Option<Grid> {
    let path = game_dir().join("Data_unpacked/kdr_maps/Models/h_house.grid");
    let bytes = std::fs::read(path).ok()?;
    Some(Grid::parse("h_house", &bytes).expect("h_house.grid must parse"))
}

fn skip_if_corpus_unavailable() -> bool {
    if h_house_grid().is_none() {
        eprintln!(
            "skip: KDR level corpus unavailable ({})",
            game_dir().display()
        );
        true
    } else {
        false
    }
}

/// The AABB centroid of a crossing point's hexes, computed independently of
/// `vis_mesh::geometry::obb_from_points` (which `aim_camera_at_entry` uses internally) so this
/// test does not just check the production code against itself.
fn point_centroid(grid: &Grid, point: u8) -> [f32; 3] {
    let hexes = CrossingPoints::from_grid(grid).hexes(point).to_vec();
    assert!(!hexes.is_empty(), "point {point} must have hexes");
    let mut min = grid.hexes[hexes[0]].center;
    let mut max = min;
    for &index in &hexes[1..] {
        let center = grid.hexes[index].center;
        for axis in 0..3 {
            min[axis] = min[axis].min(center[axis]);
            max[axis] = max[axis].max(center[axis]);
        }
    }
    [
        (min[0] + max[0]) * 0.5,
        (min[1] + max[1]) * 0.5,
        (min[2] + max[2]) * 0.5,
    ]
}

fn assert_aimed_at(camera: &kdgame::level::camera::Camera, center: [f32; 3], point: u8) {
    let center = glam::Vec3::from_array(center);
    let target_direction = (center - camera.position()).normalize();
    assert!(
        camera.forward().dot(target_direction) > 0.999,
        "point {point}: forward {:?} from {:?} does not aim at centroid {center:?}",
        camera.forward(),
        camera.position()
    );
}

#[test]
fn entry_flag_aims_the_camera_at_each_of_h_houses_three_crossing_points() {
    let Some(grid) = h_house_grid() else {
        skip_if_corpus_unavailable();
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "h_house").expect("h_house must load");

    let mut positions = Vec::new();
    for point in 1..=3u8 {
        scene
            .aim_camera_at_entry(point)
            .unwrap_or_else(|error| panic!("point {point} must exist on h_house: {error}"));
        assert_aimed_at(scene.camera(), point_centroid(&grid, point), point);
        positions.push(scene.camera().position());
    }
    // Three genuinely different platforms must not collapse onto the same framing.
    assert_ne!(positions[0], positions[1]);
    assert_ne!(positions[1], positions[2]);
    assert_ne!(positions[0], positions[2]);
}

#[test]
fn entry_point_the_level_does_not_have_leaves_the_camera_untouched_and_names_the_point() {
    if skip_if_corpus_unavailable() {
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let mut scene = GameScene::load(assets, "h_house").expect("h_house must load");
    let default_pose = scene.camera().pose();

    // h_house has only slots 1..=3 (see the module doc comment).
    let error = scene
        .aim_camera_at_entry(4)
        .expect_err("h_house has no crossing point 4");
    assert!(
        error.contains('4'),
        "diagnostic should name the missing point: {error}"
    );
    assert_eq!(
        scene.camera().pose(),
        default_pose,
        "a failed -entry must leave the camera exactly as `load` set it"
    );
}

#[test]
fn entry_flag_on_a_level_shipping_no_grid_leaves_the_camera_untouched_and_reports_why() {
    let assets_dir = game_dir();
    let grid_path = assets_dir.join("Data_unpacked/kdr_maps/Models/suburbia_night.grid");
    let map_path = assets_dir.join("Data_unpacked/kdr_maps/Maps/suburbia_night.mllev");
    if !map_path.is_file() {
        eprintln!(
            "skip: KDR level corpus unavailable ({})",
            assets_dir.display()
        );
        return;
    }
    assert!(
        !grid_path.is_file(),
        "suburbia_night is expected to ship no .grid; if this ever ships one, retarget this test"
    );

    let assets = Rc::new(Assets::new(assets_dir));
    let mut scene = GameScene::load(assets, "suburbia_night").expect("suburbia_night must load");
    let default_pose = scene.camera().pose();

    let error = scene
        .aim_camera_at_entry(1)
        .expect_err("suburbia_night ships no grid to read a crossing point from");
    assert!(error.contains("cannot read grid"), "{error}");
    assert_eq!(scene.camera().pose(), default_pose);
}

#[test]
fn load_debug_wires_the_parsed_cli_entry_flag_through_to_the_camera() {
    let Some(grid) = h_house_grid() else {
        skip_if_corpus_unavailable();
        return;
    };
    let assets = Rc::new(Assets::new(game_dir()));
    let options = LaunchOptions::from_args(
        ["-level", "h_house", "-entry", "2"]
            .iter()
            .map(ToString::to_string),
    );
    assert_eq!(options.entry, Some(2));

    let scene = GameScene::load_debug(
        assets,
        "h_house",
        &DebugOptions::from_launch_options(&options),
        &SystemConfig::default(),
    )
    .expect("h_house must load");
    assert_aimed_at(scene.camera(), point_centroid(&grid, 2), 2);
}

#[test]
fn pose_wins_over_entry_when_both_are_given() {
    if skip_if_corpus_unavailable() {
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let pose = [1.0, 2.0, 3.0, 4.0, 5.0];

    let scene = GameScene::load_debug(
        assets,
        "h_house",
        &DebugOptions {
            pose: Some(pose),
            entry: Some(2),
            ..DebugOptions::default()
        },
        &SystemConfig::default(),
    )
    .expect("h_house must load");

    assert_eq!(
        scene.camera().position(),
        glam::Vec3::new(1.0, 2.0, 3.0),
        "-pose must win over -entry when both are given"
    );
}

/// `-phase` не имеет СВОЕГО потребителя со стороны камеры: он двигает население (M4.6), и всё, что
/// камера от этого чувствует, приходит через ВЫДЕЛЕНИЕ.
///
/// ⭐ L7 (2026-08-19) переписал этот тест. Раньше он требовал буквального равенства поз, и это
/// было верно, только пока камера при заходе вставала по габаритам карты — величине, от населения
/// не зависящей. Теперь заход наводит камеру на выделенного бойца (как `sub_569F30`, состояние
/// `0`), а на `h_house` при фазе `5` бойцов игрока на карте нет вовсе: выделять некого, наводить
/// не на что, и камера остаётся в стартовой позе движка. Проверяется поэтому ПРАВИЛО, а не число.
#[test]
fn the_phase_flag_moves_the_camera_only_through_the_selection() {
    if skip_if_corpus_unavailable() {
        return;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    let without_phase = GameScene::load(assets.clone(), "h_house").expect("h_house must load");
    assert_eq!(without_phase.campaign_phase(), None);

    let scene = GameScene::load_debug(
        assets,
        "h_house",
        &DebugOptions {
            phase: Some(5),
            ..DebugOptions::default()
        },
        &SystemConfig::default(),
    )
    .expect("h_house must load");
    assert_eq!(scene.campaign_phase(), Some(5));

    for (name, scene) in [("без фазы", &without_phase), ("фаза 5", &scene)] {
        match scene.selected() {
            Some(index) => {
                // ⭐ L7-в (2026-08-20): камера стоит в `FOCUS_DISTANCE` от ТОЧКИ НАВЕДЕНИЯ, а она
                // на метр выше места тела (`sub_530660`, `EntityTake::focus_point`). До этого тест
                // мерил до ног и получал `11.73` -- `sqrt(11² + 1² + 2·11·sin45°)`, то есть падал
                // на правильном порте.
                let body = glam::Vec3::from_array(EntityTake::focus_point(
                    scene
                        .debug_body_world_position(index)
                        .expect("у выделенного тела есть место"),
                ));
                let distance = (scene.camera().position() - body).length();
                assert!(
                    (distance - Camera::FOCUS_DISTANCE).abs() < 1.0e-3,
                    "{name}: камера обязана стоять ровно в {} единицах от выделенного бойца, а стоит в {distance}",
                    Camera::FOCUS_DISTANCE
                );
            }
            None => assert_eq!(
                scene.camera().pose(),
                Camera::ENGINE_START_POSE,
                "{name}: выделять некого -- камера остаётся в стартовой позе движка"
            ),
        }
    }
}

/// M4.7 review: the comment this test used to carry ("`-phase` has no M9 consumer yet") went stale
/// the moment M4.6 wired `-phase` into [`load_population`]'s `populate` pass, and nothing in
/// the test suite exercised the flag's actual EFFECT (only that it round-trips onto
/// [`GameScene::campaign_phase`] and leaves the camera alone, both still true and still checked
/// above). `club_out` is a real level whose population visibly reshuffles across phases --
/// measured directly (`GameScene::load_debug`'s own `prepared().characters.len()`, not `populate`
/// re-derived independently, since this is exactly what a `-phase` command-line run would show):
/// pinned as a regression gate, not read off `HANDOFF.md`.
#[test]
fn phase_flag_changes_which_bodies_populate_places_on_club_out() {
    let assets_dir = game_dir();
    let map_path = assets_dir.join("Data_unpacked/kdr_maps/Maps/club_out.mllev");
    if !map_path.is_file() {
        eprintln!(
            "skip: KDR level corpus unavailable ({})",
            assets_dir.display()
        );
        return;
    }

    let mut counts = Vec::new();
    for phase in 0..=5u32 {
        let assets = Rc::new(Assets::new(assets_dir.clone()));
        let scene = GameScene::load_debug(
            assets,
            "club_out",
            &DebugOptions {
                phase: Some(phase),
                ..DebugOptions::default()
            },
            &SystemConfig::default(),
        )
        .expect("club_out must load");
        assert_eq!(scene.campaign_phase(), Some(phase));
        counts.push(scene.prepared().characters.len());
    }
    println!("club_out population by phase 0..=5: {counts:?}");
    // Re-measured after M4 phase 3 started drawing `Section::Vehicles` bodies too (the
    // `tech.txt` -> `species/vehicle.txt` join, `logic::people`'s module doc): phases 0..=2 each
    // gained the tech the level places (+4, +9, +4), phases 3..=5 place none.
    // Re-measured again 2026-08-08 (`[51, 44, 29, 14, 28, 28]` -> `[49, 44, 29, 14, 27, 27]`): the
    // difficulty rule is now wired into the spawn factory
    // (`logic::spawn_runtime::difficulty_respawner_adjust`, `sub_50D980`), which scales every
    // record's `quantity` by `game.type` -- `ceil(quantity * 0.8)` at the shipped default of `2` --
    // before a body is seated. The phases that did not move are the ones whose records all ask for
    // a quantity the ceiling leaves alone.
    //
    // Re-measured again 2026-08-18 (`[49, 44, 29, 14, 27, 27]` -> `[48, 43, 28, 13, 26, 26]`): the
    // loader dropped its second spawn pass at `phase == -1`, which was seating every EMPTY-phase
    // row on top of the requested phase (`level::scene::load_population`'s own doc). `club_out.txt`
    // carries exactly ONE such row (`beyker`, zone `beyker`, quantity 1 -- a `spawnz` target of
    // `club_out`'s own scene), which is why every phase lost exactly one body and the SHAPE of the
    // curve is untouched.
    //
    // Пересняты 2026-08-21 (`[48, 43, 28, 13, 26, 26]` -> `[50, 45, 30, 15, 28, 28]`): расстановку
    // теперь ведёт генератор движка, посеянный не хешем имени уровня, а зерном потока
    // (`logic::rng::DEFAULT_PINNED_SEED` в проверках, часы в игре). Поток чисел другой ⇒ другие
    // клетки ⇒ на две строки больше влезает на каждой фазе. Форма кривой не изменилась, и это то,
    // ради чего проверка написана: фаза РЕШАЕТ, кого ставить.
    // ⚠️ Ровно две фазы разницы на всех шести — потому что зерно одно на все шесть загрузок.
    assert_eq!(
        counts,
        vec![50, 45, 30, 15, 28, 28],
        "club_out's rendered population per phase drifted from its measured value"
    );
    let distinct: std::collections::BTreeSet<_> = counts.iter().collect();
    assert!(
        distinct.len() > 1,
        "-phase must actually change which spawn-table entries join the population, not just be \
         recorded and ignored"
    );
}

/// ⛔ Регресс-гейт правки 2026-08-13, дефект нашёл живой прогон: `-give fiery_grenade` печатал
/// `body 0 holds no grenade` на бросок (`KeyV`). Подмена доходила только до [`hold::HeldItem`] —
/// колонки матрицы видов и пропа `.SKIN`, — а бросок, выстрел и ИИ читают
/// `PopulationPlacement::inventory`, карман `Group::Hands`.
///
/// Проверяется ТЕМ ЖЕ предикатом, который печатал ту строку (`carried::grenade_slot`), на том же
/// уровне, которым воспроизводился дефект. Лог живого запуска этого не заменяет: он требует окна.
#[test]
fn give_fills_the_hands_pocket_not_only_the_held_model() {
    let assets_dir = game_dir();
    if !assets_dir
        .join("Data_unpacked/kdr_maps/Maps/h_sandbox.mllev")
        .is_file()
    {
        eprintln!(
            "skip: KDR level corpus unavailable ({})",
            assets_dir.display()
        );
        return;
    }

    let assets = Rc::new(Assets::new(assets_dir.clone()));
    let tables = ItemTables::load(&assets).expect("item tables must parse");
    let plain = GameScene::load(assets, "h_sandbox").expect("h_sandbox must load");
    let armed_before: Vec<usize> = plain
        .bodies()
        .filter(|(_, placement)| carried::armed_slot(&placement.inventory, &tables).is_some())
        .map(|(index, _)| index)
        .collect();
    let grenades_before: Vec<usize> = plain
        .bodies()
        .filter(|(_, placement)| carried::grenade_slot(&placement.inventory).is_some())
        .map(|(index, _)| index)
        .collect();

    let given = GameScene::load_debug(
        Rc::new(Assets::new(assets_dir)),
        "h_sandbox",
        &DebugOptions {
            give: Some("fiery_grenade".to_owned()),
            ..DebugOptions::default()
        },
        &SystemConfig::default(),
    )
    .expect("h_sandbox must load with -give");
    let grenades_after: Vec<usize> = given
        .bodies()
        .filter(|(_, placement)| carried::grenade_slot(&placement.inventory).is_some())
        .map(|(index, _)| index)
        .collect();

    println!(
        "h_sandbox: armed bodies {armed_before:?}, grenades in hands {grenades_before:?} -> \
         {grenades_after:?} with -give fiery_grenade"
    );
    assert!(
        !armed_before.is_empty(),
        "h_sandbox must arm somebody, or this gate proves nothing"
    );
    assert!(
        !grenades_after.is_empty(),
        "-give fiery_grenade must put a grenade into a body's Group::Hands, not only into the \
         model it holds -- with the quick-access flag down slot 3 IS the active item the throw \
         path asks for (sub_516A10(inv, 772))"
    );
    assert_eq!(
        grenades_after, armed_before,
        "-give must reach exactly the bodies whose own hands resolved, no more and no fewer"
    );
    // Тело #1 -- это то самое, чей отказ печатал живой прогон (`body 0 holds no grenade`), и оно
    // же то, которым игрок ходит. Гейт, который его не называет, дефекта бы не поймал.
    //
    // ⭐ `R4a1`: номер сдвинулся с `0` на `1` — тело адресуется номером слота реестра, а первый
    // выдаваемый слот `1` (`[ДИЗ 0x516EB7: mov eax, 1]`). Живой прогон печатал ещё старый номер.
    assert!(
        grenades_after.contains(&1),
        "body #1 (the one the player drives, and the one the live log named) must be holding the \
         given grenade"
    );
}

/// ⭐ `-path-preview` end to end: the flag on the command line reaches
/// `GameScene::path_preview` through `DebugOptions`, and OFF is the default.
///
/// The default is the point. The original draws no route under the cursor at all — layer `0` is
/// `PathShowDrv`'s and lives exactly as long as a `MoveActivity` does (`sub_5AD870` under
/// `test bl,0x10` @ `0x5AD99C`, `docs/audit/recon-path-preview.md`) — so a session started without
/// the flag must not show one. The flag is the port's own debug option, kept on the owner's
/// direction rather than deleted.
///
/// ⛔ Also pins that the option is NOT a registry key: loading with a `SystemConfig` that has never
/// heard of it still leaves the preview off, and `game.mark_path` (the key that DOES exist, default
/// `1`, [ДИЗ] `0x490AC4`) is a separate question — it decides whether layer `0` is drawn, not what
/// fills it.
#[test]
fn path_preview_is_off_unless_the_flag_asks_for_it() {
    if skip_if_corpus_unavailable() {
        return;
    }
    let level = "h_house";
    let options = LaunchOptions::from_args(
        ["-level", level, "-path-preview"]
            .iter()
            .map(|s| (*s).to_owned()),
    );
    assert!(options.path_preview, "the command line carries the flag");
    assert_eq!(options.level.as_deref(), Some(level));

    let plain = GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        level,
        &DebugOptions::default(),
        &SystemConfig::default(),
    )
    .expect("h_house must load");
    assert!(
        !plain.path_preview(),
        "a session with no flag matches the original: no hover preview"
    );

    let previewing = GameScene::load_debug(
        Rc::new(Assets::new(game_dir())),
        level,
        &DebugOptions::from_launch_options(&options),
        &SystemConfig::default(),
    )
    .expect("h_house must load with -path-preview");
    assert!(
        previewing.path_preview(),
        "-path-preview must reach the scene through DebugOptions::from_launch_options"
    );
    // ...and it must not have dragged its neighbours along with it.
    assert!(!previewing.possess_any());
}
