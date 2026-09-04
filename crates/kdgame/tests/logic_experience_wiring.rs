//! ⭐ **KDR-9: опыт за убийство, повышение уровня и штраф морали при смерти — на НАСТОЯЩЕЙ
//! смерти.**
//!
//! Ни один тест здесь не зовёт [`kdgame::logic::experience`] напрямую: каждый грузит настоящую
//! карту, убивает настоящее тело штатной дверью [`GameScene::debug_kill_body`] (тот же путь, что
//! стрельба и скриптовый `kill`) и смотрит на живое состояние тел — [`GameScene::debug_body_experience`].
//!
//! Правило и его `[ДИЗ]`-обоснование — `docs/audit/recon-experience-for-kill.md`; карта —
//! `h_sandbox` (`[ДАН] Spawn/h_sandbox.txt`): `player` (сторона 4, один) и `controller`
//! (сторона enemy), без вступительных актов. Данные строк: `controller` — `experience 32`,
//! `fibre 0.7`, `morale 80`; `player` — `base_levelup 0`, `levelup_rise 8`.

use kdgame::level::scene::GameScene;
use kdgame::logic::experience::Experience;
use kdgame::logic::experience::LevelThresholds;
use kdgame::logic::spawn::Section;
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

/// Снимок живого состояния опыта — для сравнения «до/после».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExperienceState {
    level: i32,
    exp: i32,
    free_points: i32,
    morale: i32,
}

impl ExperienceState {
    fn of(experience: Experience) -> Self {
        Self {
            level: experience.level,
            exp: experience.exp,
            free_points: experience.free_points,
            morale: experience.morale,
        }
    }
}

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &std::path::Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Scripts/acts"
    );
    there
}

/// Чистый `h_sandbox`: `player` и `controller`, без вступительных актов.
fn h_sandbox() -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    kdgame::logic::campaign::reset();
    kdgame::logic::pol::runtime::reset();
    kdgame::logic::squad::roster::reset();
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, "h_sandbox").ok()
}

/// Тела одной секции с данной командой (имя строки расстановки).
fn bodies_of_team(scene: &GameScene, team: &str) -> Vec<usize> {
    scene
        .bodies()
        .filter(|(_, placement)| placement.team == team)
        .map(|(number, _)| number)
        .collect()
}

/// Пороги уровня из тех же данных, что читала загрузка.
fn shipped_thresholds() -> LevelThresholds {
    let bytes =
        std::fs::read(game_dir().join("Data_unpacked/kdr_scripts/Scripts/Logic/levelups.txt"))
            .expect("levelups.txt в корпусе");
    LevelThresholds::parse(&bytes).expect("шипнутые пороги читаются")
}

/// ⭐ **Убийца со стороны 4 получает цену жертвы, а его уровень пересчитан по порогам.**
///
/// `sub_50F7F0`: опыт за жертву — её колонка `experience` (`controller`: **32**), раздача
/// `sub_526770`; `player` — единственный живой человек стороны 4 на карте, поэтому весь опыт
/// идёт ему (`[ДИЗ 0x5268C6..0x526905]`, ветка одного члена).
#[test]
fn a_player_side_kill_pays_the_lone_killer_the_victim_price() {
    let Some(mut scene) = h_sandbox() else {
        return;
    };
    let killer = *bodies_of_team(&scene, "player")
        .first()
        .expect("на h_sandbox стоит player");
    let victim = *bodies_of_team(&scene, "enemy")
        .first()
        .expect("на h_sandbox стоит controller");

    // Спавн: `base_levelup 0` -> уровень 0, опыта 0, очков 0, мораль 100 (`sub_511DF0`).
    assert_eq!(
        scene.debug_body_experience(killer).map(ExperienceState::of),
        Some(ExperienceState {
            level: 0,
            exp: 0,
            free_points: 0,
            morale: 100
        })
    );
    // Техника и торговцы пула не имеют: фильтр раздачи — kind 0x100.
    assert!(
        scene
            .bodies()
            .filter(|(_, placement)| placement.section != Section::People)
            .all(|(_, placement)| placement.experience.is_none()),
        "не-люди получили пул опыта — фильтр kind 0x100 потерян"
    );

    scene.debug_kill_body(victim, Some(killer));

    // `[ДАН] controller::experience = 32`: вся цена — убийце, других членов стороны нет.
    assert_eq!(
        scene.debug_body_experience(killer).map(ExperienceState::of),
        Some(ExperienceState {
            level: 0,
            exp: 32,
            free_points: 0,
            morale: 100
        }),
        "32 < 500 (второй порог): уровень остался 0, очков нет"
    );
    // Уровень обязаны пересчитать по таблице порогов — сверим с ней же.
    let thresholds = shipped_thresholds();
    assert_eq!(
        scene
            .debug_body_experience(killer)
            .map(|experience| experience.level),
        Some(thresholds.level_for(32))
    );
}

/// ⭐ **Мораль жертвы падает на `trunc((1 − fibre) × 40)` — даже у самого убитого.**
///
/// Штраф (`sub_5274C0`, `[ДАН 0x703F10 = 40]`) получает КАЖДАЯ запись с именем жертвы,
/// включая её саму: оповещение `3` стоит ДО стратегии гибели, запись ещё в реестре
/// (`[ДИЗ 0x518BF9]` против `[ДИЗ 0x518C14]`). `[ДАН] controller`: `fibre 0.7`, `morale 80`
/// → `trunc(0.3 × 40) = 12` → мораль `68`.
#[test]
fn a_death_takes_morale_by_fibre_including_the_victim() {
    let Some(mut scene) = h_sandbox() else {
        return;
    };
    let victim = *bodies_of_team(&scene, "enemy")
        .first()
        .expect("на h_sandbox стоит controller");

    assert_eq!(
        scene
            .body(victim)
            .experience
            .map(|experience| experience.morale),
        Some(80),
        "[ДАН] controller::morale = 80"
    );

    scene.debug_kill_body(victim, None);

    // К моменту проверки тело жертвы уже снято стратегией гибели; наблюдение — по телеметрии
    // сцены, отметка `morale` пишется В МОМЕНТ штрафа.
    let marks: Vec<String> = scene
        .debug_drain_trace()
        .into_iter()
        .filter(|event| event.kind == "morale" && event.target == Some(victim))
        .map(|event| event.data)
        .collect();
    assert_eq!(
        marks,
        vec!["delta=-12 morale=68".to_owned()],
        "(1 − 0.7) × 40 = 12 морали: `[ДАН] controller::fibre = 0.7`, стартовая 80"
    );
}

/// ⛔ **Смерть без убийцы опыта не даёт никому** — `sub_50F7F0` раздаёт только при
/// существующем убийце (`a1[1] != 0`), а его сторона обязана быть четвёркой.
#[test]
fn a_killerless_death_pays_nothing() {
    let Some(mut scene) = h_sandbox() else {
        return;
    };
    let victim = *bodies_of_team(&scene, "enemy")
        .first()
        .expect("на h_sandbox стоит controller");
    let before: Vec<(usize, Option<ExperienceState>)> = scene
        .bodies()
        .map(|(number, placement)| (number, placement.experience.map(ExperienceState::of)))
        .collect();

    scene.debug_kill_body(victim, None);

    // Само убитое тело стратегия гибели сняла — сравнивать можно только выживших; убитой
    // доли и не бывает: без убийцы раздачи нет вовсе.
    for (number, state) in before {
        if scene.try_body(number).is_none() {
            continue;
        }
        assert_eq!(
            scene.debug_body_experience(number).map(ExperienceState::of),
            state,
            "тело {number} получило опыт за смерть без убийцы"
        );
    }
}

/// ⛔ **Убийца НЕ со стороны 4 опыта не получает**: `sub_516670(убийца) == 4` — единственная
/// развилка хвоста `sub_50F7F0`; величина вычисляется и выбрасывается.
#[test]
fn an_enemy_side_kill_pays_nothing() {
    let Some(mut scene) = h_sandbox() else {
        return;
    };
    let killer = *bodies_of_team(&scene, "enemy")
        .first()
        .expect("на h_sandbox стоит controller");
    let victim = *bodies_of_team(&scene, "civilian")
        .first()
        .expect("на h_sandbox стоит гражданский");

    let before = scene.debug_body_experience(killer);

    scene.debug_kill_body(victim, Some(killer));

    assert_eq!(
        scene.debug_body_experience(killer),
        before,
        "убийца со стороны enemy получил опыт: развилка `cmp eax, 4` потеряна"
    );
}
