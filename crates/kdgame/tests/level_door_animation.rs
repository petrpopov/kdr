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
    // Уже открытой: Δфазы = 0, остаётся только хвост 0.2.
    assert_eq!(
        ScriptWorld::door(&mut scene, "door05", true),
        0.2,
        "повторное open по открытой двери едет ноль фазы и хвост"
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
