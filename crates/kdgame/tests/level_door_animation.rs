//! ⭐ KDR-90 — у двери появляется окно движения: длительность клипа берётся из дорожек
//! ключей в записи объекта `.mllev`, окно = `длительность + 0.2` игровых секунд.
//!
//! [ДИЗ] `sub_426740` (`DoorProperty::Toggle`) возвращает
//! `max(длительность_детали × |Δфазы|) + t + 0.2` (константа 0.2f — [ДАН 0x6833C0]);
//! длительность детали — время последнего ключа её дорожки (`sub_4369A0`); дорожки лежат
//! прямо в записи объекта `.mllev` ([ДАН]: `u32 nTrans; nTrans×{t,xyz};
//! u32 nAngles; nAngles×{t,quat}` — `docs/audit/recon-door-animation.md`, прибавка KDR-90).
//! Проходимость окну НЕ подчиняется: рёбра переписаны ещё внутри Toggle (`0x4267CA`),
//! поэтому «открыта» и «едет» обязаны быть истиной ОДНОВРЕМЕННО.
//!
//! Скриптовый акт: `PoL::DoorAct::start` (`0x62FFA0`) кладёт в `+24`
//! `возврат − t`, и `Timing::Door` отсчитывает его — `GameScene::door` обязан
//! вернуть именно длительность, а не `0.0`.

use kdgame::level::document::LevelDocument;
use kdgame::level::scene::GameScene;
use kdgame::logic::pol::world::ScriptWorld;
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

fn maps_dir() -> PathBuf {
    PathBuf::from(
        std::env::var_os("KDR_GAME_DIR")
            .unwrap_or_else(|| "/Volumes/T7/Games/ParadiseCrackedRemaster".into()),
    )
    .join("Data_unpacked/kdr_maps/Maps")
}

fn corpus_available() -> bool {
    let maps = maps_dir();
    maps.is_dir() && maps.join("china_town.mllev").is_file()
}

fn placement_anim_seconds(level: &str, name: &str) -> Option<f32> {
    let bytes = std::fs::read(maps_dir().join(format!("{level}.mllev"))).ok()?;
    let document = LevelDocument::parse(level, &bytes).expect("shipped level parses");
    Some(
        document
            .object_placements
            .iter()
            .filter(|placement| {
                placement
                    .name()
                    .is_some_and(|own| own.eq_ignore_ascii_case(name))
            })
            .map(|placement| placement.anim_seconds())
            .fold(f32::NAN, f32::max),
    )
}

/// [ДАН] `Door_02` на `china_town`: 101 ключ перемещения с шагом 1/30 с — длительность
/// ровно 100/30; угловые ключи (2 шт.) кончаются тем же моментом и длиннее не бывают.
#[test]
fn door_02_on_china_town_carries_a_three_and_a_third_second_clip() {
    if !corpus_available() {
        return;
    }
    let seconds = placement_anim_seconds("china_town", "Door_02").expect("Door_02 on the map");
    assert_eq!(
        seconds,
        100.0 / 30.0,
        "длительность = время последнего ключа дорожки (sub_4369A0)"
    );
}

/// [ДАН] статичный предмет несёт ту же пустую `KeyAnimation` (по одному нулевому ключу
/// на дорожку) — его длительность обязана быть нулевой, а разбор не обязан падать.
#[test]
fn a_static_object_carries_the_empty_key_animation() {
    if !corpus_available() {
        return;
    }
    let seconds = placement_anim_seconds("china_town", "Bench_01").expect("Bench_01 on the map");
    assert_eq!(seconds, 0.0, "оба ключа нулевые — длительность нулевая");
}

/// Приёмка KDR-90: открытие двери заводит окно движения на `клип + 0.2` игровых секунд,
/// и в этом окне дверь УЖЕ открыта (рёбра переключаются в момент toggle, [ДИЗ 0x4267CA]).
#[test]
fn opening_a_door_starts_a_move_window_lasting_clip_plus_tail() {
    if !corpus_available() {
        return;
    }
    let clip = placement_anim_seconds("h_house", "Door05").expect("Door05 on the map");
    let assets = Rc::new(Assets::new(
        std::env::var_os("KDR_GAME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster")),
    ));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };

    assert!(
        scene.debug_open_object("door05"),
        "дверь обязана открыться -- тот же toggle, что и по щелчку"
    );
    let (open, moving) = scene.debug_door_state("door05").expect("дверь в реестре");
    assert!(open, "состояние перевёрнуто в момент toggle (0x426754)");
    assert!(
        moving,
        "окно движения открыто сразу (дедлайн = возврат Toggle)"
    );
    assert!(
        open && moving,
        "«открыта» и «едет» -- одновременно: проходимость не ждёт анимации"
    );

    // Дедлайн отсчитывается от момента toggle по игровым часам: чуть раньше — едет,
    // в самом дедлайне и позже — доехала.
    let now = scene.clock_seconds();
    assert!(
        scene.debug_door_state("door05").unwrap().1,
        "внутри окна (now < дедлайна) дверь едет"
    );
    scene.set_clock_seconds(now + clip + 0.2);
    let (_, moving) = scene.debug_door_state("door05").expect("дверь в реестре");
    assert!(!moving, "в момент дедлайна дверь доехала");
}

/// Скриптовый путь: `ScriptWorld::door` возвращает `клип + 0.2` — то, что
/// `PoL::DoorAct::start (0x62FFA0)` кладёт в `+24` (`возврат − t`), а уже открытой двери —
/// хвостовые 0.2 (Δфазы = 0). Неизвестное имя — 0.0 (у оригинала `+24` остаётся нулём).
#[test]
fn the_script_door_act_takes_the_clip_duration_from_the_world() {
    if !corpus_available() {
        return;
    }
    let clip = placement_anim_seconds("h_house", "Door05").expect("Door05 on the map");
    let assets = Rc::new(Assets::new(
        std::env::var_os("KDR_GAME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster")),
    ));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    assert_eq!(
        ScriptWorld::door(&mut scene, "door05", true),
        clip + 0.2,
        "открытие закрытой двери едет весь клип плюс хвост"
    );
    // ⭐ KDR-97: Δ решается ФАЗОЙ, а не bool ([ДИЗ sub_426BD0: `|target − phase|`]) --
    // в тот же игровой момент повторный open ехал бы весь клип заново (фаза ещё 0),
    // поэтому часы переводятся за окно, и уже-доезжавшая дверь отвечает хвостом.
    let now = scene.clock_seconds();
    scene.set_clock_seconds(now + clip + 0.2);
    assert_eq!(
        ScriptWorld::door(&mut scene, "door05", true),
        0.2,
        "повторное open по ДОЕХАВШЕЙ двери едет ноль фазы и хвост"
    );
    // Закрыть: Δфазы = 1 — снова весь клип.
    assert_eq!(
        ScriptWorld::door(&mut scene, "door05", false),
        clip + 0.2,
        "close по открытой двери едет весь клип обратно"
    );
    assert_eq!(
        ScriptWorld::door(&mut scene, "нет такой двери", true),
        0.0,
        "неизвестное имя: +24 остаётся нулём, акт кончается на первом update"
    );
}

/// ⭐ KDR-97 — эталонная дверь с дорожкой: `( china_town, Door_02 )`, первое размещение
/// с непустой дорожкой и её мировая трансляция (матрица записи).
fn door_02_track() -> Option<(kdgame::level::keyanim::KeyTracks, [f32; 3])> {
    let bytes = std::fs::read(maps_dir().join("china_town.mllev")).ok()?;
    let document = LevelDocument::parse("china_town", &bytes).expect("shipped level parses");
    let placement = document
        .object_placements
        .iter()
        .find(|placement| {
            placement
                .name()
                .is_some_and(|own| own.eq_ignore_ascii_case("Door_02"))
                && !placement.anim.is_empty()
        })
        .expect("Door_02 несёт дорожку ключей");
    let world = [
        placement.world.0[12],
        placement.world.0[13],
        placement.world.0[14],
    ];
    Some((placement.anim.clone(), world))
}

/// [ДАН] KDR-97: ключи Door_02 АБСОЛЮТНЫ — первый ключ перемещения равен трансляции
/// матрицы записи. Доказательство оригинала: строитель (`sub_431620`) кладёт матрицу
/// записи в `DynObject+2380` и немедленно перезаписывает её выборкой `фаза × длительность`
/// ([ДИЗ 0x43290E `call 0x428090`]) — будь ключи локальными смещениями, дверь уезжала бы
/// в ноль при загрузке. Данные подтверждают:Door_02 уезжает по x на ~1.62 м = `box_size.x`
/// (прибавка KDR-90 в `docs/audit/recon-door-animation.md`), и середина дорожки —
/// середина отрезка (линейный lerp, [ДИЗ sub_440100]).
#[test]
fn door_02_keys_are_absolute_and_the_track_is_linear() {
    let Some((tracks, world)) = door_02_track() else {
        return;
    };
    let first = tracks.trans.first().expect("дорожка перемещения не пуста");
    let last = tracks.trans.last().expect("не пуста");
    for axis in 0..3 {
        assert!(
            (first.pos[axis] - world[axis]).abs() < 0.01,
            "первый ключ {first:?} против трансляции записи {world:?}"
        );
    }
    let dx = (last.pos[0] - first.pos[0]).abs();
    assert!(dx > 1.0, "створка уезжает, dx={dx}");

    // Линейность (sub_440100): середина времени = середина отрезка между ключами.
    let half = tracks.duration() * 0.5;
    let mid = tracks.sample_translation(half);
    for axis in 0..3 {
        let expected = (first.pos[axis] + last.pos[axis]) * 0.5;
        assert!(
            (mid[axis] - expected).abs() < 0.01,
            "ось {axis}: {mid:?} против {expected}"
        );
    }

    // Door_02 не крутится: два угловых ключа с ОДИНАКОВЫМ кватернионом — slerp обязан
    // отвечать его же в середине (ветка 1-dot <= 0.001, [ДАН 0x682CE4]).
    assert_eq!(tracks.angles.len(), 2, "[ДАН] два угловых ключа");
    assert_eq!(tracks.angles[0].rot, tracks.angles[1].rot);
    let mid_rot = tracks.sample_rotation(half);
    for (slot, value) in mid_rot.iter().enumerate() {
        assert!(
            (value - tracks.angles[0].rot[slot]).abs() < 1e-3,
            "кватернион в середине {mid_rot:?} против ключа {:?}",
            tracks.angles[0].rot
        );
    }
}

/// Приёмка KDR-97 — ЧТО ВИДНО: створка Door_02 едет по ключам, когда фаза растёт 0→1.
/// Шов [`GameScene::debug_door_part`] отдаёт (фаза, трансляция детали); трансляция в
/// фазе 0 равна трансляции матрицы записи (статичный кадр не меняется), в середине окна —
/// середина отрезка, в конце — последний ключ (защёлкивание, `sub_427EE0`).
#[test]
fn the_leaf_rides_its_keys_as_the_phase_advances() {
    if !corpus_available() {
        return;
    }
    let Some((tracks, world)) = door_02_track() else {
        return;
    };
    let clip = placement_anim_seconds("china_town", "Door_02").expect("Door_02 on the map");
    let assets = Rc::new(Assets::new(
        std::env::var_os("KDR_GAME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster")),
    ));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "china_town") else {
        return;
    };

    // Красное до: фазы и створки нет — шов отвечает None, пока дорожки не связаны с дверью.
    let (phase, closed) = scene
        .debug_door_part("door_02")
        .expect("створка Door_02 в сцене");
    assert_eq!(phase, 0.0, "дверь закрыта — фаза 0");
    for axis in 0..3 {
        assert!(
            (closed[axis] - world[axis]).abs() < 0.01,
            "фаза 0: створка стоит в трансляции записи ({closed:?} против {world:?})"
        );
    }

    assert!(
        scene.debug_open_object("door_02"),
        "та же дверь, что в живом прогоне владельца («used door_02 -- now OPEN»)"
    );
    let now = scene.clock_seconds();

    // Середина окна: фаза 0.5, створка в середине отрезка ключей.
    scene.set_clock_seconds(now + clip * 0.5);
    let (phase, mid) = scene.debug_door_part("door_02").expect("створка");
    assert!((phase - 0.5).abs() < 1e-3, "фаза {phase}");
    let first = tracks.trans.first().expect("первый ключ").pos;
    let last = tracks.trans.last().expect("последний ключ").pos;
    for axis in 0..3 {
        let expected = (first[axis] + last[axis]) * 0.5;
        assert!(
            (mid[axis] - expected).abs() < 0.02,
            "ось {axis}: створка {mid:?} против середины {expected}"
        );
    }

    // Конец окна: фаза защёлкнута в 1, створка стоит на последнем ключе.
    scene.set_clock_seconds(now + clip);
    let (phase, open) = scene.debug_door_part("door_02").expect("створка");
    assert_eq!(phase, 1.0);
    for axis in 0..3 {
        assert!(
            (open[axis] - last[axis]).abs() < 0.01,
            "ось {axis}: {open:?} против открытой позиции {last:?}"
        );
    }
    // И дальше не едет: перезапуск часов вперёд ничего не меняет.
    scene.set_clock_seconds(now + clip + 10.0);
    assert_eq!(
        scene.debug_door_part("door_02").map(|(phase, _)| phase),
        Some(1.0)
    );
}
