//! Тесты сцены: клетки сетки под объектами уровня — кто их запечатывает и кто нет.
//! Оригинал запечатывает клетки конструктором владельца-размещения (`sub_436100`) по флагированным блокам `.grid` (`sub_532750`); цена ребра и занятость сущностью — единственные источники проходимости (`sub_55C3F0`/`sub_55AC80`).

use super::*;

/// Есть ли у клетки проходимое ребро в запечатанной сетке сцены. Стены соседей (`seal_solid_hexes`) пишут `100` на встречные рёбра, поэтому «все шесть открыты» у проёма между столбами не бывает — важно, что ход через клетку есть.
fn has_a_way_through(scene: &GameScene, cell: (usize, usize)) -> bool {
    let grid = scene.world.sealed_grid.as_ref().expect("сетка");
    grid.hex(cell.0, cell.1)
        .expect("клетка на карте")
        .costs
        .iter()
        .any(|&cost| cost < hex::MOVE_BLOCK_THRESHOLD)
}

/// Все ли шесть рёбер клетки заперты.
fn shut_all_around(scene: &GameScene, cell: (usize, usize)) -> bool {
    let grid = scene.world.sealed_grid.as_ref().expect("сетка");
    grid.hex(cell.0, cell.1)
        .expect("клетка на карте")
        .costs
        .iter()
        .all(|&cost| cost >= hex::MOVE_BLOCK_THRESHOLD)
}

/// Клетки имени реестра сцены.
fn cells_of(scene: &GameScene, name: &str) -> Vec<(usize, usize)> {
    scene.objects.doors.cells().cells(name).to_vec()
}

/// Бак `garbagesack01` h_house — нефлагированный блок БЕЗ размещения в `.mllev`: невидимая метка, не стена. Оригинал его не запечатывает; порт запечатывал и оставлял за жилым домом дыру в один гекс.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn an_unflagged_name_without_a_placement_is_not_a_wall() {
    let scene = real_h_house();
    assert!(
        scene
            .objects
            .level
            .by_name("garbagesack01")
            .next()
            .is_none(),
        "размещения у метки нет (данные)"
    );
    assert!(
        has_a_way_through(&scene, (29, 14)),
        "клетка (29,14) проходима, как её оставил редактор"
    );
    assert!(
        cells_of(&scene, "garbagesack01").is_empty(),
        "нефлагированные блоки реестр оригинала не принимает"
    );
}

/// Главная дверь участка и радарной станции — флагированные клетки реестра БЕЗ размещения-владельца: открытый проём, как в сетке (цены `1`). Запечатка по реестру делала их стеной.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn main_doors_without_an_owner_stay_open_ways() {
    for (level, names) in [
        (
            "police_dept",
            &[
                "door_main1",
                "door_main2",
                "door_main3",
                "door_main4",
                "door_entrance1",
                "door_entrance2",
            ][..],
        ),
        ("radar", &["cbdoor"][..]),
    ] {
        let scene = real_level(level);
        for name in names {
            assert!(
                scene.objects.level.by_name(name).next().is_none(),
                "{level}: у {name} нет размещения (данные)"
            );
            let cells = cells_of(&scene, name);
            assert!(!cells.is_empty(), "{level}: {name} стоит в реестре сетки");
            assert!(
                cells.iter().any(|&cell| has_a_way_through(&scene, cell)),
                "{level}: проём {name} запечатан, а владельца у него нет"
            );
        }
    }
}

/// Обратная сторона: объект С размещением запечатан как раньше (дверь `door_01` police_dept закрыта).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_placed_door_is_still_sealed_by_its_owner() {
    let scene = real_level("police_dept");
    assert!(scene.objects.level.by_name("door_01").next().is_some());
    let cells = cells_of(&scene, "door_01");
    assert!(!cells.is_empty());
    assert!(
        cells.iter().all(|&cell| shut_all_around(&scene, cell)),
        "дверь с размещением запечатана"
    );
}
