//! Слой `arena` — полигон: дуэли «стрелок → цель» по всем атакующим роботам и технике из данных игры.
//!
//! Не входит ни в быстрый слой, ни в `--features scene`: бинарь собирается только с `--features arena`, а все его тесты помечены `ignore` (даже `--all-features` их только собирает). Запуск — `python3 tools/arena.py` (он же `cargo test -p kdgame --features arena --test arena -- --ignored --nocapture`). Отчёт — `target/arena/`.
//!
//! Переменные: `ARENA_FILTER` — подстрока `sys_name` стрелка; `ARENA_REPS` — выстрелов в серии (умолчание 20); `ARENA_LEVEL` — площадка (умолчание [`DEFAULT_LEVEL`]); `ARENA_OUT` — каталог отчёта.
//! См. `tests/README.md`.

#[path = "../common/mod.rs"]
mod common;

mod camera;
mod duel;
mod god;
mod lane;
mod report;
mod roster;
mod shields;

use std::rc::Rc;

use duel::{Arena, Door};
use report::Case;
use roster::{State, TargetKind};

/// Площадка по умолчанию: самая длинная ровная открытая полоса среди проверенных карт ([`probe_lanes`]).
const DEFAULT_LEVEL: &str = "police_dept";
/// Зерно генератора на загрузку площадки.
const SEED: u32 = 0x00A2_E7A0;

fn env_or<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn out_dir() -> std::path::PathBuf {
    std::env::var_os("ARENA_OUT").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/arena"),
        std::path::PathBuf::from,
    )
}

/// Четыре дистанции от дальности оружия: вплотную (соседний гекс), половина, 0.9 и предельная.
fn distances(range: f32, step: f32) -> Vec<(&'static str, f32)> {
    vec![
        ("вплотную", step),
        ("средняя", (range * 0.5).max(step)),
        ("дальняя", (range * 0.9).max(step)),
        ("предельная", range.max(step)),
    ]
}

/// Серия выстрелов по одной цели на одной дистанции.
fn run_series(
    arena: &mut Arena,
    shooter: usize,
    kind: TargetKind,
    distance: f32,
    door: Door,
    reps: usize,
) -> (Vec<duel::ShotRecord>, f32, Option<String>) {
    let Some(team) = arena.scene.try_body(shooter).map(|body| body.team.clone()) else {
        return (
            Vec::new(),
            0.0,
            Some("стрелок погиб раньше этой серии".to_owned()),
        );
    };
    let Some((mut target, actual)) = arena.place_target(kind, &team, distance) else {
        return (
            Vec::new(),
            0.0,
            Some(format!("цель {} не посажена", kind.label())),
        );
    };
    let mut shots = Vec::new();
    for _ in 0..reps {
        let shot = arena.shoot(shooter, target, door);
        let died = shot.died;
        let shooter_died = shot.shooter_died;
        shots.push(shot);
        if shooter_died {
            // Взрыв гибели цели (`death_damage`/`death_radius`) задел стрелка — серия кончается, следующую ведёт свежий стрелок.
            break;
        }
        if died {
            arena.remove(target);
            match arena.place_target(kind, &team, distance) {
                Some((fresh, _)) => target = fresh,
                None => break,
            }
        } else {
            arena.heal(target);
        }
    }
    arena.remove(target);
    (shots, actual, None)
}

/// Вся матрица: каждый атакующий из `tech.txt` × состояние × цель × дистанция.
#[test]
#[ignore = "полигон: python3 tools/arena.py"]
fn robots() {
    let started = std::time::Instant::now();
    let assets = Rc::new(kdgame::data::Assets::new(common::game_dir()));
    let level: String = env_or("ARENA_LEVEL", DEFAULT_LEVEL.to_owned());
    let reps: usize = env_or("ARENA_REPS", 20);
    let filter: String = env_or("ARENA_FILTER", String::new());
    let shooters: Vec<_> = roster::shooters(&assets)
        .into_iter()
        .filter(|shooter| filter.is_empty() || shooter.sys_name.contains(&filter))
        .collect();
    assert!(!shooters.is_empty(), "нет стрелков под фильтром {filter:?}");
    let mut cases: Vec<Case> = Vec::new();
    for shooter in &shooters {
        // «Свой с начала» для техники в игре не бывает: ни одна строка спавна не ставит технику на сторону игрока, своей машина становится только взломом (или посадкой — не этот этап). Поэтому состояния два: враг и взломан.
        let mut states = vec![State::Enemy];
        if shooter.robot {
            states.push(State::Hacked);
        }
        for state in states {
            // Свежая площадка на каждое состояние: взлом и смерти одного прогона не текут в другой.
            let mut arena = Arena::new(&assets, &level, SEED);
            arena.make_police_hostile();
            let door = if state == State::Enemy {
                Door::Ai
            } else {
                Door::Click
            };
            let mut placed = arena.place_shooter(shooter, state);
            for kind in TargetKind::ALL {
                for (label, distance) in distances(shooter.range, arena.lane.step) {
                    let mut case = Case {
                        shooter: shooter.clone(),
                        state,
                        target: kind,
                        distance_label: label,
                        distance,
                        actual: 0.0,
                        door,
                        shots: Vec::new(),
                        setup_error: None,
                        reference: None,
                        snapshot: None,
                    };
                    // Прошлая серия убила стрелка взрывом гибели цели — свежий стрелок.
                    if let Ok(number) = placed {
                        if arena
                            .scene
                            .try_body(number)
                            .is_none_or(|body| body.is_gone())
                        {
                            arena.remove(number);
                            placed = arena.place_shooter(shooter, state);
                        }
                    }
                    match &placed {
                        Err(error) => case.setup_error = Some(error.clone()),
                        Ok(number) => {
                            let (shots, actual, error) =
                                run_series(&mut arena, *number, kind, distance, door, reps);
                            case.shots = shots;
                            case.actual = actual;
                            case.setup_error = error;
                        }
                    }
                    eprintln!(
                        "arena: {} -> {}",
                        case.title(),
                        if case.problems().is_empty() {
                            "ok".to_owned()
                        } else if case.failures().is_empty() {
                            format!("открыто: {}", case.problems().join("; "))
                        } else {
                            case.failures().join("; ")
                        }
                    );
                    cases.push(case);
                }
            }
        }
    }
    let seconds = started.elapsed().as_secs_f32();
    let dir = out_dir();
    report::write(&dir, &level, seconds, &cases);
    let bad: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let failures = case.failures();
            (!failures.is_empty()).then(|| format!("{}: {}", case.title(), failures.join("; ")))
        })
        .collect();
    eprintln!(
        "arena: {} случаев за {seconds:.0} с, нарушений {}; отчёт {}",
        cases.len(),
        bad.len(),
        dir.join("report.html").display()
    );
    assert!(
        bad.is_empty(),
        "полигон нашёл нарушения:\n{}",
        bad.join("\n")
    );
}

/// Зонд: длина самой длинной ровной полосы на нескольких картах — выбор [`DEFAULT_LEVEL`].
#[test]
#[ignore = "полигон: python3 tools/arena.py"]
fn probe_lanes() {
    let assets = Rc::new(kdgame::data::Assets::new(common::game_dir()));
    for level in [
        "h_house",
        "freezone",
        "china_town",
        "redhot",
        "cityhall",
        "police_dept",
        "science",
        "lift",
    ] {
        let Ok(scene) = kdgame::level::scene::GameScene::load(Rc::clone(&assets), level) else {
            eprintln!("{level}: не загрузился");
            continue;
        };
        let lane = scene.debug_grid().and_then(lane::longest_lane);
        eprintln!(
            "{level}: полоса {:?}",
            lane.map(|lane| (lane.hexes.len(), lane.length(), lane.step, lane.hexes[0]))
        );
    }
}
