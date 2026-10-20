//! Цена скриптового `spawnz`/`disappear` на процессоре: `_bus_turn.act` возит трамваи china_town
//! КАЖДЫЙ ход, и каждая пересборка уровня тянула за собой всё, что накопили прошлые.

use super::*;

/// Повтор одного и того же `spawnz` не плодит виды тел и не копирует пул текстур уровня: модель,
/// уже известная уровню, сводится к своему прежнему виду (тот же меш, тот же номер), а пул
/// текстур остаётся ТЕМ ЖЕ снимком, раз новых текстур не пришло. Краснело на коде, где
/// скриптовый проход разрешал виды из пустого кеша (`character_kinds` рос на вид автобуса за
/// каждый ход) и `with_characters` копировал пиксели всех текстур уровня (`textures.to_vec()`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_repeated_scripted_spawn_reuses_known_kinds_and_the_level_texture_pool() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let draws = Arc::clone(&scene.world.prepared.draws);
    let started = std::time::Instant::now();
    assert_eq!(scene.spawn_by_sys_id("city_bus_02a"), 1, "трамвай встал");
    eprintln!("первый spawnz: {:?}", started.elapsed());
    let bus_kind = |scene: &GameScene| {
        let bus = scene
            .bodies()
            .find(|(_, placement)| placement.sys_name == "city_bus_02a")
            .map(|(number, _)| number)
            .expect("spawnz поставил city_bus_02a");
        let drawn = scene.drawn_body(bus).expect("трамвай рисуется");
        let kind = scene.world.prepared.characters[drawn].kind;
        (
            kind,
            Arc::clone(&scene.world.prepared.character_kinds[kind].mesh),
        )
    };
    let (first_kind, first_mesh) = bus_kind(&scene);
    let kinds = scene.world.prepared.character_kinds.len();
    let textures = Arc::clone(&scene.world.prepared.textures);
    for round in 0..3 {
        assert_eq!(scene.disappear("city_bus_02a"), 1, "трамвай снят");
        let started = std::time::Instant::now();
        assert_eq!(
            scene.spawn_by_sys_id("city_bus_02a"),
            1,
            "трамвай встал снова"
        );
        eprintln!("повторный spawnz {round}: {:?}", started.elapsed());
        assert_eq!(
            scene.world.prepared.character_kinds.len(),
            kinds,
            "повтор {round}: тот же автобус не заводит новый вид"
        );
        let (kind, mesh) = bus_kind(&scene);
        assert_eq!(kind, first_kind, "повтор {round}: тот же номер вида");
        assert!(
            Arc::ptr_eq(&mesh, &first_mesh),
            "повтор {round}: тот же меш, а не заново разобранный"
        );
        assert!(
            Arc::ptr_eq(&textures, &scene.world.prepared.textures),
            "повтор {round}: пул текстур уровня не пересобран"
        );
        assert!(
            Arc::ptr_eq(&draws, &scene.world.prepared.draws),
            "повтор {round}: геометрия карты не тронута"
        );
    }
}
