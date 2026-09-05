//! ⭐ KDR-84: камера при выстреле ИИ по члену отряда — правило `CameramanImp` слота 7
//! (`sub_52AD60`), а не ходового слота 3.
//!
//! Владелец (живой лог h_house, 2026-09-05): «в оригинале камера ВСЕГДА переводится и
//! показывает, как стреляют в членов команды». У порта `fire_between` спрашивал про СТРЕЛКА
//! move-вопрос (`shows_move_of`) и ехал на стрелка, поэтому выстрел по отряду оставался за
//! кадром. Правило оригинала (разведка —
//! `docs/superpowers/specs/2026-09-05-kdr84-shot-camera-watches-the-target.md`):
//!
//! * камера едет на ЦЕЛЬ выстрела (`sub_52AD60`: `v4 = a3`);
//! * цель ЧУЖОЙ команды ⇒ показать ВСЕГДА — решает только бит-гейт `0x4`, входящий в
//!   постоянную базу 255, то есть на чужом ходу показ не зависит от чекбоксов;
//! * цель СВОЕЙ команды ⇒ shoot-матчер `sub_5285A0` по стрелку (биты `0x200/0x800/0x2000`);
//! * цели-тела нет ⇒ стрелок; ход игрока (маска 0) ⇒ никакой камеры.
//!
//! Тесты идут настоящей фабрикой выстрела ([`GameScene::debug_fire_between`] — та же дверь,
//! что клавиша огня и ИИ) на настоящей карте и смотрят, КУДА нацелена камера
//! ([`Camera::flight_target`] — механизм снимков KDR-68).

use kdgame::level::scene::GameScene;
use kdgame::logic::hidden_movement;
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn scene() -> Option<GameScene> {
    if !game_dir()
        .join("Data_unpacked/kdr_maps/Maps")
        .join("h_house.mllev")
        .exists()
    {
        eprintln!(
            "skip: KDR level corpus unavailable ({})",
            game_dir().display()
        );
        return None;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    match GameScene::load(assets, "h_house") {
        Ok(scene) => Some(scene),
        Err(err) => {
            eprintln!("skip: h_house did not load: {err}");
            None
        }
    }
}

/// Пара (стрелок, цель) с РАЗНЫМИ командами, чей выстрел настоящая фабрика принимает.
///
/// Перебор по номерам тел, как в реестре (`level_rebuild_transforms.rs`): фабрика сама
/// отвечает «нет оружия / нет патрон / нет линии огня», тесту достаточно команд.
/// ОЗ цели после каждой попытки восстанавливается — приёмка выстрела ранит.
fn cross_team_pair(scene: &mut GameScene) -> Option<(usize, usize)> {
    let numbers: Vec<usize> = scene.body_numbers().collect();
    for shooter in numbers.iter().copied() {
        let shooter_team = scene.body(shooter).team.clone();
        for target in numbers.iter().copied() {
            if shooter == target || scene.body(target).health.is_none() {
                continue;
            }
            if scene.body(target).team == shooter_team {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            let fired = scene.debug_fire_between(shooter, target);
            let is_shot = scene.debug_shot_shooter() == Some(shooter);
            scene.debug_finish_shot();
            scene.body_mut(target).health = full;
            if fired && is_shot {
                return Some((shooter, target));
            }
        }
    }
    None
}

/// Пара с ОДНОЙ командой — для ветки «свой ⇒ shoot-чекбоксы».
fn same_team_pair(scene: &mut GameScene) -> Option<(usize, usize)> {
    let numbers: Vec<usize> = scene.body_numbers().collect();
    for shooter in numbers.iter().copied() {
        let shooter_team = scene.body(shooter).team.clone();
        for target in numbers.iter().copied() {
            if shooter == target || scene.body(target).health.is_none() {
                continue;
            }
            if scene.body(target).team != shooter_team {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(500);
            let fired = scene.debug_fire_between(shooter, target);
            let is_shot = scene.debug_shot_shooter() == Some(shooter);
            scene.debug_finish_shot();
            scene.body_mut(target).health = full;
            if fired && is_shot {
                return Some((shooter, target));
            }
        }
    }
    None
}

/// Куда нацелена камера, или `None` — ни полёта, ни слежения.
fn flight_target(scene: &GameScene) -> Option<[f32; 3]> {
    scene.camera().flight_target().map(|point| point.to_array())
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    glam::Vec3::from_array(a).distance(glam::Vec3::from_array(b))
}

/// ⭐ ГЛАВНОЕ: выстрел по телу ЧУЖОЙ команды переносит камеру на ЦЕЛЬ даже при выключенных
/// чекбоксах скрытых перемещений.
///
/// `[ДИЗ]` `sub_52AD60`: ветка `team(v4) != team(a2)` стоит ПЕРЕД всяким матчером, а гейт
/// `mask & 0x4` входит в базу 255 (`sub_50DC20`), которую ход компьютера ставит всегда.
/// Владелец это и описал: «камера ВСЕГДА переводится и показывает, как стреляют в членов
/// команды». Красным до правки: порт спрашивал move-вопрос про стрелка, и без чекбоксов
/// выстрел оставался скрытым — камера не летела вовсе.
#[test]
fn a_shot_at_another_team_moves_the_camera_onto_the_target_even_without_checkboxes() {
    let Some(mut scene) = scene() else {
        return;
    };
    // Ход компьютера с ПУСТЫМ словом чекбоксов: одна база 255 (`sub_50DC20`).
    scene.debug_set_camera_mask(hidden_movement::CameraMask::for_computer_turn(0));

    let Some((shooter, target)) = cross_team_pair(&mut scene) else {
        eprintln!("skip: h_house offered no accepted cross-team shot");
        return;
    };
    let target_at = scene.body(target).position;
    let shooter_at = scene.body(shooter).position;
    // Точка, в которую обязан смотреть полёт: позиция цели плюс метр (`sub_530660`).
    let aim_at = [target_at[0], target_at[1], target_at[2] + 1.0];

    scene.body_mut(shooter).current_mp = Some(500);
    assert!(
        scene.debug_fire_between(shooter, target),
        "пара, найденная перебором, обязана выстрелить"
    );

    let aimed = flight_target(&mut scene).expect("камера не полетела к выстрелу по отряду");
    assert!(
        distance(aimed, aim_at) < 1.5,
        "камера нацелена в {aimed:?}, а выстрел {shooter} -> {target} прошёл по цели в {aim_at:?} \
         (стрелок стоит в {shooter_at:?})"
    );
}

/// Выстрел по СВОЕЙ команде при выключенных shoot-чекбоксах камеру не трогает —
/// `sub_5285A0` по стрелку не проходит пустое слово.
#[test]
fn a_shot_at_the_same_team_without_checkboxes_is_not_shown() {
    let Some(mut scene) = scene() else {
        return;
    };
    scene.debug_set_camera_mask(hidden_movement::CameraMask::for_computer_turn(0));

    let Some((shooter, target)) = same_team_pair(&mut scene) else {
        eprintln!("skip: h_house offered no accepted same-team shot");
        return;
    };
    scene.body_mut(shooter).current_mp = Some(500);
    assert!(
        scene.debug_fire_between(shooter, target),
        "пара, найденная перебором, обязана выстрелить"
    );
    assert!(
        flight_target(&mut scene).is_none(),
        "свой выстрел без чекбоксов обязан остаться за кадром"
    );
}

/// На ходу ИГРОКА (маска 0, `sub_5104A0` слот конфигуратора с `0`) камера не переносится
/// даже выстрелом по чужой команде: гейт `0x4` на пустой маске не проходит.
#[test]
fn during_the_player_turn_no_shot_moves_the_camera() {
    let Some(mut scene) = scene() else {
        return;
    };
    scene.debug_set_camera_mask(hidden_movement::CameraMask::for_player_turn());

    let Some((shooter, target)) = cross_team_pair(&mut scene) else {
        eprintln!("skip: h_house offered no accepted cross-team shot");
        return;
    };
    scene.body_mut(shooter).current_mp = Some(500);
    assert!(scene.debug_fire_between(shooter, target));
    assert!(
        flight_target(&mut scene).is_none(),
        "на ходу игрока выстрел не переносит камеру -- маска 0, слот 7 отвечает nullptr"
    );
}
