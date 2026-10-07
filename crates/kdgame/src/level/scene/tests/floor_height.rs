//! Тесты сцены: на какой высоте стоит тело — `z` клетки грида, а не поверхность геометрии.

use super::*;

/// Живой дамп владельца, `science`: Катрин после оборванной ходьбы стоит на гексе 1861, `гекс_z=0.00`, `трасса_z=0.30` — ступни на 0.3 ниже края плиты. Это ответ ДАННЫХ: у оригинала высоту тела НИКОГДА не даёт трасса по геометрии.
/// `Person::update` (`sub_44AF50`) каждый кадр переписывает `z` позиции (`+0x16C`, `{ДИЗ 0x44B181}`): с мувером — `sub_40E580` (интерполяция высот клеток грида), без мувера — `sub_40E980` = поле `+8` 56-байтной записи клетки под `(x, y)` (`{ДИЗ 0x40E9D9..0x40E9DC}`: `fld [eax+ecx*8+8]`). Мувер на каждом пройденном гексе ставит тело в первые три float той же записи (`sub_4506D0`).
/// В `science.grid` клетка 1861 записана `(25.5 52.82755 0.0)`, соседи — 0.1, а видимая плита там 0.30: оригинал ставит тело на 0.0 точно так же.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_body_stops_at_the_grid_height_of_its_hex_not_at_the_traced_floor() {
    const HEX: usize = 1861;
    const FROM: usize = 1862;
    let mut scene = real_level("science");
    scene.debug_pin_combat_mode(Some(false));
    let body = scene
        .bodies()
        .find(|(_, placement)| {
            placement.movement.is_some()
                && placement.section == Section::People
                && placement.move_speed().is_some()
        })
        .map(|(index, _)| index)
        .expect("на science есть ходячий человек");
    scene.place_body_on_hex(body, FROM);
    let sealed = scene
        .world
        .sealed_grid
        .clone()
        .expect("science ships a walkable grid");
    let grid_z = sealed.hexes[HEX].center[2];
    assert!(
        grid_z.abs() < 1e-6,
        "science.grid: клетка 1861 на высоте 0.0"
    );
    let field = PassField::compute(&sealed, FROM, |_| None);
    let route = field
        .path_to(&sealed, HEX)
        .expect("1861 соседствует с 1862");
    assert!(scene.start_move_along(body, &route, activity::MASK_MOVE));
    for _ in 0..600 {
        if !scene.is_moving() {
            break;
        }
        scene.advance_active_movement(1.0 / 30.0);
    }
    assert!(!scene.is_moving(), "ходьба на один гекс доиграла");
    let placement = scene.body(body);
    assert_eq!(placement.hex, HEX);
    assert!(
        (placement.position[2] - grid_z).abs() < 1e-4,
        "тело стоит на z клетки грида ({grid_z}), как sub_40E980, а не {}",
        placement.position[2]
    );
    let probe = scene.floor_probe(placement.position);
    let traced = probe.trace_z.expect("под гексом есть геометрия");
    assert!(
        traced - grid_z > 0.2,
        "геометрия плиты выше клетки грида ({traced}): расхождение в данных, у оригинала то же"
    );
}
