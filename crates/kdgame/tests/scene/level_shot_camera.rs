//! Камера при выстреле ИИ по члену отряда — правило `CameramanImp` слота 7
//! (`sub_52AD60`), а не ходового слота 3.
//!
//! Владелец (живой лог h_house): «в оригинале камера ВСЕГДА переводится и показывает,
//! как стреляют в членов команды». У порта `fire_between` спрашивал про СТРЕЛКА move-вопрос
//! (`shows_move_of`) и ехал на стрелка, поэтому выстрел по отряду оставался за кадром.
//!
//! * камера едет на ЦЕЛЬ выстрела (`sub_52AD60`: `v4 = a3`);
//! * цель СВОЕЙ команды ⇒ shoot-матчер `sub_5285A0` по стрелку (биты `0x200/0x800/0x2000`);

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::hidden_movement;
use skin_ui::scene::GpuScene;
use std::rc::Rc;
use std::time::Duration;

/// Один кадр сцены: первый `EntityTake::Update` (`sub_52AA30`) наводит камеру — при постройке take её не двигает.
fn one_frame(scene: &mut GameScene) {
    let mut ctx = kdgame::testkit::ctx();
    scene.tick(Duration::from_millis(16), &mut ctx);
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
/// Перебор по номерам тел, как в реестре (`level_rebuild_transforms.rs`): фабрика сама отвечает
/// «нет оружия / нет патрон / нет линии огня», тесту достаточно команд.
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

/// ГЛАВНОЕ: выстрел по телу ЧУЖОЙ команды переносит камеру на ЦЕЛЬ даже при выключенных чекбоксах
/// скрытых перемещений. `{ДИЗ}` `sub_52AD60`: ветка `team(v4) != team(a2)` стоит ПЕРЕД матчером,
/// гейт `mask & 0x4` входит в базу 255 (`sub_50DC20`), которую ход компьютера ставит всегда.
/// Красным до правки: порт спрашивал move-вопрос про стрелка, без чекбоксов выстрел оставался
/// скрытым.
#[test]
fn a_shot_at_another_team_moves_the_camera_onto_the_target_even_without_checkboxes() {
    let Some(mut scene) = scene() else {
        return;
    };
    // Ход компьютера с ПУСТЫМ словом чекбоксов: одна база 255 (`sub_50DC20`).
    scene.debug_set_camera_mask(hidden_movement::CameraMask::for_computer_turn(0));

    let Some((shooter, target)) = cross_team_pair(&mut scene) else {
        panic!("h_house offered no accepted cross-team shot");
    };
    let target_at = scene.body(target).position;
    let shooter_at = scene.body(shooter).position;
    // Точка, в которую обязан смотреть полёт: позиция цели плюс метр (`sub_530660`).
    let aim_at = [target_at[0], target_at[1], target_at[2] + 1.0];

    // Камера берёт только НАРИСОВАННУЮ цель (`sub_52AD60`: `graph(цель)+8`, `{ДИЗ 0x52AD91}`): отряд нарисован всегда, а тело другой карты — когда отряд его видит; тест отдаёт цель «увиденной».
    scene.debug_mark_ever_seen(target);
    scene.body_mut(shooter).current_mp = Some(500);
    assert!(
        scene.debug_fire_between(shooter, target),
        "пара, найденная перебором, обязана выстрелить"
    );
    assert!(
        flight_target(&scene).is_none(),
        "постройка take камеру не двигает: наведение приходит с первым `Update`"
    );
    one_frame(&mut scene);

    let aimed = flight_target(&scene).expect("камера не полетела к выстрелу по отряду");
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
        panic!("h_house offered no accepted same-team shot");
    };
    scene.body_mut(shooter).current_mp = Some(500);
    assert!(
        scene.debug_fire_between(shooter, target),
        "пара, найденная перебором, обязана выстрелить"
    );
    // Наведение приходит с первым кадром (см. первый тест файла): без кадра проверка пуста.
    one_frame(&mut scene);
    assert!(
        !aimed_at_target(&scene, target),
        "свой выстрел без чекбоксов обязан остаться за кадром"
    );
}

/// Камера летит к цели выстрела: точка полёта в пределах полутора единиц от точки над целью.
fn aimed_at_target(scene: &GameScene, target: usize) -> bool {
    let at = scene.body(target).position;
    flight_target(scene).is_some_and(|aimed| distance(aimed, [at[0], at[1], at[2] + 1.0]) < 1.5)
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
        panic!("h_house offered no accepted cross-team shot");
    };
    scene.body_mut(shooter).current_mp = Some(500);
    assert!(scene.debug_fire_between(shooter, target));
    one_frame(&mut scene);
    assert!(
        !aimed_at_target(&scene, target),
        "на ходу игрока выстрел не переносит камеру -- маска 0, слот 7 отвечает nullptr"
    );
}
