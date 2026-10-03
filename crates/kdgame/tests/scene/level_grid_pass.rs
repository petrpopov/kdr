//! Headless-проверки тактического оверлея гексов на реальных данных:
//! `level::grid_pass::build_hex_layer` по ПОЛНОМУ списку гексов каждого поставочного `.grid` —
//! собирается без паники, счёты геометрии точно как обещает математика (`12 * hexes` индексов
//! независимо от дедупа, каждый индекс в диапазоне, настоящий дедуп на плотных данных);
//! `GameScene::load_from_bytes("h_house")` разрешает все ЧЕТЫРЕ материала оверлея (контракт
//! `PreparedLevel::with_grid_materials`; регресс: опечатка имени шейдер-материала `"front_grid"` →
//! `"front_grid_"` даёт `None` — уровень грузится, слой молча не рисуется, и раньше ничего не
//! падало). Стиль корпусных проверок `logic_hex.rs`/`logic_grid.rs` (тот же env-override, тихий
//! пропуск без тома данных); список гридов — из `shipped_corpus`.

use crate::common::shipped_corpus;
use crate::common::{game_dir, maps_dir};
use kdgame::level::grid_pass::{build_hex_layer, UV_SCALE};
use kdgame::shell::Assets;
use shipped_corpus::{grids, SHIPPED_GRIDS};
use std::rc::Rc;

/// Building a layer out of an ENTIRE shipped grid's hex centres (a stress case no live overlay
/// ever actually requests -- a real `front`/`path`/`joint` list is a small fraction of the map --
/// but the cheapest way to run [`build_hex_layer`] against real, geometrically-adjacent floating
/// point data at scale) must not panic, must produce exactly `12 * hexes` indices, and every index
/// must be in range of the deduplicated vertex list.
#[test]
fn every_shipped_grids_full_hex_list_builds_without_panicking() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    assert_eq!(grids.len(), SHIPPED_GRIDS, "unexpected shipped grid count");
    let mut largest_hexes = 0usize;
    let mut largest_level = String::new();
    let mut largest_deduped_vertices = 0usize;
    for (level, grid) in &grids {
        let centres: Vec<[f32; 3]> = grid.hexes.iter().map(|hex| hex.center).collect();
        let (vertices, indices) = build_hex_layer(&centres, UV_SCALE);
        assert_eq!(
            indices.len(),
            centres.len() * 12,
            "{level}: index count must be 12 per input hex regardless of dedup"
        );
        assert!(
            indices
                .iter()
                .all(|&index| (index as usize) < vertices.len()),
            "{level}: every index must address a real deduplicated vertex"
        );
        // Real, densely-packed level data always dedups SOME corners: strictly fewer vertices
        // than the undeduplicated `6 * hexes` on every shipped map that has more than one hex.
        if centres.len() > 1 {
            assert!(
                vertices.len() < centres.len() * 6,
                "{level}: {} vertices for {} hexes -- expected real dedup on packed level data",
                vertices.len(),
                centres.len()
            );
        }
        if centres.len() > largest_hexes {
            largest_hexes = centres.len();
            largest_level = level.clone();
        }
        largest_deduped_vertices = largest_deduped_vertices.max(vertices.len());
    }
    // Держит честным док `grid_pass.rs`: он называет `cybercenter.grid` (83x98=8134 гекса)
    // максимумом корпуса и `china_town` наибольшим по вершинам после дедупа (25789) — ранний
    // черновик называл `h_house` (4389 гексов), и это было неверно.
    assert_eq!(
        largest_level, "cybercenter",
        "corpus maximum moved -- update grid_pass.rs's module doc to match"
    );
    assert_eq!(largest_hexes, 8134);
    assert!(
        largest_deduped_vertices < usize::from(u16::MAX),
        "sanity: even the largest post-dedup vertex count comfortably fits a u16, though this \
         port uses u32 indices regardless (grid_pass.rs's own doc on why)"
    );
}

/// An empty hex list -- the shape [`kdgame::level::scene::GameScene::grid_overlay_layers`] returns
/// for a level with no `.grid`, or a layer nothing is currently highlighting -- builds empty
/// buffers even when handed real, otherwise-nonempty corpus data's OWN empty subset (`land`, which
/// this port never populates).
#[test]
fn an_empty_selection_from_a_real_grid_still_builds_empty_buffers() {
    let grids = grids();
    if grids.is_empty() {
        return;
    }
    let (_, first) = &grids[0];
    assert!(!first.hexes.is_empty(), "sanity: a real grid has hexes");
    let (vertices, indices) = build_hex_layer(&[], UV_SCALE);
    assert!(vertices.is_empty());
    assert!(indices.is_empty());
}

/// Все четыре материала тактического оверлея разрешаются на реальном шипнутом уровне — проверка,
/// которую провалила бы опечатка имени шейдер-материала (`"front_grid"` → `"front_grid_"`), а
/// больше ничто в наборе: у `GridMaterials`/`GridLayerMaterial` нет `#[must_use]` или не-`Option`
/// типа, и `None`-слой — валидная (хоть и неполная) загрузка по контракту
/// `PreparedLevel::with_grid_materials`; закрывает дыру только проверка содержимого.
/// `GpuLevel`/`wgpu` не нужны: разрешение материалов — CPU.
#[test]
fn h_house_resolves_all_four_grid_overlay_materials() {
    let assets = Rc::new(Assets::new(game_dir()));
    let bytes = std::fs::read(maps_dir().join("h_house.mllev")).expect("read h_house.mllev");
    let scene =
        kdgame::level::scene::GameScene::load_from_bytes(assets, "h_house", &bytes).expect("load");
    let materials = &scene.prepared().grid_materials;
    assert!(materials.path.is_some(), "path_grid must resolve");
    assert!(materials.front.is_some(), "front_grid must resolve");
    assert!(materials.joint.is_some(), "joint_grid must resolve");
    assert!(materials.land.is_some(), "land_grid must resolve");
}
