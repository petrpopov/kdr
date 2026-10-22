//! Брошенная камера (`handycam`) на полигоне: боец не видит врага, бросает камеру к нему — враг должен проявиться, пока камера живёт.
//!
//! {ДИЗ sub_5BEEE0} камера ложится в точку приземления броска (`sub_52C680` → `CameraSpectator` `sub_524950`, зритель стороны бросившего, `sub_554EF0`); {ДИЗ sub_527D20} видит тело другой стороны, если хоть одна его точка СТРОГО внутри круга `range` по горизонтали и луч от камеры до неё открыт; ход игрока снимает счётчик `charge` (`sub_52C460`).
//! Отчёт — `target/arena/camera.md`.

use std::rc::Rc;

use kdgame::logic::carried::Carried;
use kdgame::logic::spawn::Section;

use crate::duel::Arena;
use crate::roster::{self, TargetKind};

/// Куда целится бросок: недолёт до цели по линии «боец → цель», метры.
const SHORT_OF_TARGET: [f32; 7] = [0.5, 2.0, 3.0, 4.0, 4.5, 5.5, 7.0];
/// Шагов полосы до цели (в пределах броска); обзор бойца урезается до [`THROWER_SIGHT`], чтобы цель видела только камера.
const TARGET_STEPS: usize = 12;

/// Радиус обзора бойца на полигоне, метры.
const THROWER_SIGHT: f32 = 2.0;

#[derive(Debug, Default)]
struct Row {
    short: f32,
    note: String,
    landed: Option<[f32; 3]>,
    camera_to_target: f32,
    seen_without: bool,
    seen_with: bool,
    turns_lived: Option<usize>,
    hidden_after: bool,
}

#[test]
#[ignore = "полигон: cargo test -p kdgame --features arena --test arena camera -- --ignored --nocapture"]
fn camera() {
    let assets = Rc::new(kdgame::data::Assets::new(crate::common::game_dir()));
    let level: String = crate::env_or("ARENA_LEVEL", crate::DEFAULT_LEVEL.to_owned());
    let mut rows = Vec::new();
    for short in SHORT_OF_TARGET {
        let row = case(&assets, &level, short);
        eprintln!("arena: camera {row:?}");
        rows.push(row);
    }
    let mut md = format!(
        "# Брошенная камера\n\nУровень `{level}`, цель в {TARGET_STEPS} шагах полосы, бросок с недолётом до цели.\n\n\
         | недолёт | легла | камера→цель | видна без камеры | видна с камерой | передач хода до исчезновения (3 стороны) | скрыта после | заметка |\n|---|---|---|---|---|---|---|---|\n"
    );
    for row in &rows {
        md += &format!(
            "| {} | {:?} | {:.2} | {} | {} | {:?} | {} | {} |\n",
            row.short,
            row.landed,
            row.camera_to_target,
            row.seen_without,
            row.seen_with,
            row.turns_lived,
            row.hidden_after,
            row.note
        );
    }
    let dir = crate::out_dir();
    std::fs::create_dir_all(&dir).expect("каталог отчёта");
    std::fs::write(dir.join("camera.md"), md).expect("отчёт");
    eprintln!("arena: camera: отчёт {}", dir.join("camera.md").display());
}

fn case(assets: &Rc<kdgame::data::Assets>, level: &str, short: f32) -> Row {
    let mut row = Row {
        short,
        ..Row::default()
    };
    let mut arena = Arena::new(assets, level, crate::SEED);
    arena.make_police_hostile();
    arena.scene.debug_pin_combat_mode(None);
    let steps = TARGET_STEPS.min(arena.lane.hexes.len() - 2);
    let Some(thrower) = arena.spawn(
        roster::row(Section::People, "player", "player", 0),
        arena.lane.hexes[1],
    ) else {
        row.note = "боец не посажен".to_owned();
        return row;
    };
    let Some(target) = arena.spawn(
        roster::target_row(TargetKind::Bare, "enemy", 0),
        arena.lane.hexes[1 + steps],
    ) else {
        row.note = "цель не посажена".to_owned();
        return row;
    };
    let scene = &mut arena.scene;
    if let Some((_, angle)) = scene.body(thrower).sight {
        scene.body_mut(thrower).sight = Some((THROWER_SIGHT, angle));
    }
    scene.debug_observe_squad_sight();
    row.seen_without = !scene.debug_fog_hides_body(target);
    let (a, b) = (scene.body(thrower).position, scene.body(target).position);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = (dx * dx + dy * dy).sqrt();
    let aim = [b[0] - dx / length * short, b[1] - dy / length * short, b[2]];
    let mut storage = kdgame::logic::death::Inventory::<Carried>::new();
    storage.grow_to(27);
    storage.place(24, Carried::Camera("handycam".to_owned()));
    {
        let body = scene.body_mut(thrower);
        body.inventory = storage;
        body.fast_access = true;
        body.fast_access_slot = Some(24);
        body.current_mp = Some(999);
    }
    if !scene.debug_throw_between(thrower, aim) {
        row.note = "бросок не принят".to_owned();
        return row;
    }
    scene.debug_finish_throw();
    let cameras = scene.debug_cameras();
    let Some((at, turns, range, side)) = cameras.first().cloned() else {
        row.note = "камера не легла".to_owned();
        return row;
    };
    row.landed = Some(at);
    row.camera_to_target = ((b[0] - at[0]).powi(2) + (b[1] - at[1]).powi(2)).sqrt();
    row.note = format!("charge {turns}, range {range}, сторона {side}");
    scene.debug_observe_squad_sight();
    row.seen_with = !scene.debug_fog_hides_body(target);
    for turn in 1..=40 {
        scene.debug_end_turn();
        if scene.debug_cameras().is_empty() {
            row.turns_lived = Some(turn);
            break;
        }
    }
    scene.debug_observe_squad_sight();
    row.hidden_after = scene.debug_fog_hides_body(target);
    row
}

/// Настоящие карты со стенами: каждое тело, которого отряд не видит, × до четырёх свободных гексов в 2.5–4.5 м от него. Камера на центре гекса (как ложится брошенная) и для сравнения — на высоте глаз.
#[test]
#[ignore = "полигон: cargo test -p kdgame --features arena --test arena camera_maps -- --ignored --nocapture"]
fn camera_maps() {
    let assets = Rc::new(kdgame::data::Assets::new(crate::common::game_dir()));
    let mut md = String::from(
        "# Камера на картах\n\n| карта | проб | видит с земли | видит с высоты глаз | только с высоты глаз |\n|---|---|---|---|---|\n",
    );
    for level in [
        "h_house",
        "china_town",
        "cityhall",
        "police_dept",
        "freezone",
        "prison",
    ] {
        let Ok(mut scene) = kdgame::level::scene::GameScene::load(Rc::clone(&assets), level) else {
            eprintln!("arena: camera_maps {level}: не загрузился");
            continue;
        };
        scene.debug_observe_squad_sight();
        let Some(grid) = scene.debug_grid().cloned() else {
            continue;
        };
        let hidden: Vec<(usize, [f32; 3])> = scene
            .body_numbers()
            .filter(|&n| scene.debug_fog_hides_body(n))
            .filter_map(|n| scene.try_body(n).map(|b| (n, b.position)))
            .collect();
        let (mut probes, mut ground, mut eye, mut eye_only) = (0, 0, 0, 0);
        for (body, at) in hidden {
            let near: Vec<[f32; 3]> = grid
                .hexes
                .iter()
                .filter(|hex| hex.costs.iter().any(|cost| *cost < 50))
                .map(|hex| hex.center)
                .filter(|c| {
                    let d = ((c[0] - at[0]).powi(2) + (c[1] - at[1]).powi(2)).sqrt();
                    (2.5..=4.5).contains(&d) && (c[2] - at[2]).abs() < 1.5
                })
                .collect();
            let step = (near.len() / 4).max(1);
            for centre in near.into_iter().step_by(step).take(4) {
                probes += 1;
                let mut seen = [false; 2];
                for (k, lift) in [0.0, 1.6].into_iter().enumerate() {
                    scene.debug_place_camera(
                        [centre[0], centre[1], centre[2] + lift],
                        3,
                        5.0,
                        "spc_camera",
                        "player",
                    );
                    seen[k] = scene.debug_camera_seen_bodies("player").contains(&body);
                    scene.debug_clear_cameras();
                }
                ground += usize::from(seen[0]);
                eye += usize::from(seen[1]);
                eye_only += usize::from(seen[1] && !seen[0]);
            }
        }
        eprintln!("arena: camera_maps {level}: проб {probes}, с земли {ground}, с глаз {eye}, только с глаз {eye_only}");
        md += &format!("| {level} | {probes} | {ground} | {eye} | {eye_only} |\n");
    }
    let dir = crate::out_dir();
    std::fs::create_dir_all(&dir).expect("каталог отчёта");
    std::fs::write(dir.join("camera_maps.md"), md).expect("отчёт");
}
