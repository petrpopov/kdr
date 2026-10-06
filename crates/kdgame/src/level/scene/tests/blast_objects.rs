//! Тесты сцены: взрыв гранаты и разрушаемые объекты — дальность, затухание и прочность.

use super::*;

/// 3: граната «Черепашка» на `factory` в комнате с коробками. Взрыв достаёт радиусом шести единиц все восемь `texbox` и три двери, но прочность `hitpoints` (40 у коробок, 99 у дверей) выше доставленного с затуханием `1/d³` урона 60 везде, кроме трёх коробок на самой точке взрыва.
/// {ПСК sub_430BD0}: `ForceOpen` (`sub_4368E0`) зовётся только для имён, прошедших тот же отбор, что и разрушение; прежний порт открывал и прятал ВСЕ достигнутые радиусом объекты.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_grenade_in_the_box_room_breaks_only_the_boxes_it_can_afford_to() {
    let mut scene = real_level("factory");
    let blast = explosion::Blast {
        point: [29.370_937, 73.875_49, 18.118_898],
        radius: 6.0,
        damage: [(1, 60.0), (0, 0.0), (0, 0.0)],
    };
    scene.blow_doors_open(&blast);
    scene.smash_destructibles(&blast);

    let forced: std::collections::BTreeSet<String> = scene
        .objects
        .doors
        .cells()
        .names()
        .filter(|name| {
            scene
                .objects
                .doors
                .get(name)
                .is_some_and(|door| door.forced)
        })
        .map(str::to_owned)
        .collect();
    let broken: std::collections::BTreeSet<String> = ["texbox_02", "texbox_03", "texbox_07"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(forced, broken, "открыты и спрятаны только пробитые коробки");
    for name in [
        "texbox_1",
        "texbox_04",
        "texbox_05",
        "texbox_06",
        "texbox_08",
        "door3",
    ] {
        assert!(
            !scene.objects.level.is_destroyed(name),
            "{name} стоит: радиус его достаёт, прочность не даёт сломать"
        );
    }
    for name in &broken {
        assert!(scene.objects.level.is_destroyed(name), "{name} разрушен");
    }
}
