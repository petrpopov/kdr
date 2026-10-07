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

/// Живой лог владельца, `science`: «Черепашка» (`grenades.txt`: `turtle`, `range` 6, `basic_dmg` 60 strike) легла вплотную к стеклу `glass_04`, стекло устояло. Это ответ ДАННЫХ, не порта: у `glass_04` `hitpoints` 800 (на science таких четыре; обычные стёкла карт — 5..60), а фаза 1 `sub_430BD0` ломает часть, только когда прочность `[part+0x64]` СТРОГО ниже доставленного (`{ДИЗ 0x430D95..0x430DE1}` без затухания, `{ДИЗ 0x430EBA..0x430EE1}` с ним; `comiss xmm3, xmm7; jb`). Имя части, в которую упала граната (исход 4 трассы, `sub_5BE9C0` → `DamagerImp` слот 4 `sub_5236C0` → `ParadiseExpMan` слот 5 `sub_40D670` → `sub_430B70`), ломается безусловно ТОЛЬКО при радиусе `<= 0` (`{ДИЗ 0x430D33..0x430D3E}` → `0x430F17`) — это путь пули, не гранаты.
/// Та же «Черепашка» у стекла обычной прочности его разбивает; строка `BOOM` называет ближайший объект и итог сравнения.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_turtle_grenade_breaks_ordinary_glass_but_not_the_800_hitpoint_pane_on_science() {
    let mut scene = real_level("science");
    let turtle = |point: [f32; 3]| explosion::Blast {
        point,
        radius: 6.0,
        damage: [(1, 60.0), (0, 0.0), (0, 0.0)],
    };
    let pane = scene
        .objects
        .level
        .by_name("glass_04")
        .next()
        .expect("science ставит glass_04")
        .clone();
    assert_eq!(pane.crush_type, objects::CrushType::Glass);
    assert_eq!(
        pane.hitpoints,
        Some(800),
        "прочность стекла — из данных уровня"
    );

    let report = scene.smash_destructibles(&turtle([45.239_346, 27.882_824, 4.303_000_5]));
    assert!(
        !scene.objects.level.is_destroyed("glass_04"),
        "60 урона против 800 прочности: стекло стоит"
    );
    assert!(
        report.contains("nearest \"glass_04\"") && report.contains("vs hitpoints 800 -> holds"),
        "строка BOOM называет ближайший объект и итог: {report}"
    );

    let weak = scene
        .objects
        .level
        .iter()
        .find(|object| {
            object.crush_type == objects::CrushType::Glass
                && object.is_destructible()
                && object.hitpoints.is_some_and(|points| points < 60)
        })
        .expect("на science есть стекло обычной прочности")
        .clone();
    let centre = weak.box_centre().expect("у стекла есть габарит");
    let report = scene.smash_destructibles(&turtle(centre));
    assert!(
        scene.objects.level.is_destroyed(&weak.name),
        "{} ({:?} прочности) разбито: {report}",
        weak.name,
        weak.hitpoints
    );
}
