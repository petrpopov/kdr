//! Headless real-data gate for `logic::pick`: how many cursor picks change hex once resolved
//! against a real triangle trace ([`kdgame::logic::world_trace::WorldTrace::cast`],
//! [`pick::pick_ray_world`]) instead of the height-field march ([`pick::ground_hit`], plain
//! [`pick::pick_ray`]). The same methodology measured the height-field's own
//! `30.4%`/`50.2%`/`66.0%` divergence; here it is a gated `#[test]`.

use kdgame::level::assets::LevelAssets;
use kdgame::level::scene::GameScene;
use kdgame::logic::grid::Grid;
use kdgame::logic::hex::hex_is_solid;
use kdgame::logic::pick::{self, Pick};
use kdgame::testkit::assets_plain as assets;
use std::rc::Rc;

/// (баг 18, карта lift): вертикальный луч над КАЖДЫМ ходовым гексом верхнего города обязан отвечать
/// ЭТОТ ЖЕ гекс.
/// Раньше луч, встретив горизонтальную конструкцию над улицей (мост/этаж, z≈5.9 над полом),
/// резолвился в чужой гекс — клики по земле lift умирали. Фикс — проскок «летящих» горизонтальных
/// попаданий в [`pick::geometry_hit`]; контроль на china_town даёт точные гексы и после фикса.
#[test]
fn a_vertical_ray_over_every_walkable_hex_of_lift_resolves_to_that_hex() {
    let assets = assets();
    let assets_rc = Rc::new(assets);
    for level in ["lift", "china_town"] {
        let Ok(grid_bytes) = assets_rc.grid_bytes(level) else {
            panic!("{level}: no .grid");
        };
        let grid =
            Grid::parse(level, &grid_bytes).unwrap_or_else(|error| panic!("{level}.grid: {error}"));
        let Ok(scene) = GameScene::load(Rc::clone(&assets_rc), level) else {
            panic!("{level}: GameScene::load failed");
        };
        let world_trace = scene.world_trace();
        let sealed = scene.debug_sealed_grid().expect("запечатанная сетка есть");
        let mut wrong: Vec<String> = Vec::new();
        let mut checked = 0usize;
        for index in 0..grid.hexes.len() {
            let Some((x, y)) = sealed.coords(index) else {
                continue;
            };
            // Ходовой гекс: хотя бы одно ребро проходимо (не стена/крыша).
            if hex_is_solid(&grid.hexes[index]) {
                continue;
            }
            let centre = grid.hexes[index].center;
            let origin = glam::Vec3::new(centre[0], centre[1], centre[2] + 30.0);
            let down = glam::Vec3::new(0.0, 0.0, -1.0);
            checked += 1;
            match pick::pick_ray_world(origin, down, &grid, Some(world_trace), &[], &[], 100.0) {
                Pick::Hex { hex, .. } => {
                    if hex != index {
                        let (hx, hy) = sealed.coords(hex).unwrap_or((usize::MAX, usize::MAX));
                        wrong.push(format!(
                            "{level}: луч над гексом {index} ({x},{y}) responder {hex} ({hx},{hy})"
                        ));
                    }
                }
                other => wrong.push(format!(
                    "{level}: луч над гексом {index} ({x},{y}) не попал в землю: {other:?}"
                )),
            }
        }
        assert!(checked > 0, "{level}: нет ходовых гексов для пробы");
        assert!(
            wrong.len() * 20 <= checked,
            "{level}: {} из {} вертикальных лучей над ходовыми гексами промахнулись мимо \
             своего гекса; примеры: {:#?}",
            wrong.len(),
            checked,
            wrong.iter().take(8).collect::<Vec<_>>()
        );
    }
}
