//! Полигон режима «бога»: тяжёлые враги стреляют в бойца отряда и в машину с бойцом внутри, гранаты рвутся у их ног. С «богом» никто из защищённых не гибнет; тот же обстрел без «бога» — контроль, что огонь вообще убивает.
//!
//! Запуск (данные «Власти Закона» из `KDR_STOCK_DIR`, где есть `battlemaster`/`cyber_patrol_*`):
//! `ARENA_LEVEL=suburb cargo test -p kdgame --features arena --test arena god_mode -- --ignored --nocapture`.

use std::rc::Rc;

use kdgame::logic::spawn::{ItemCell, Section};

use crate::duel::{Arena, Door};
use crate::roster::{self, TargetKind};

/// Самые тяжёлые стрелки «Власти Закона»: «Бог войны» и его модификации, кибер-патрули.
const HEAVY: [&str; 6] = [
    "battlemaster",
    "battlemaster_2",
    "mind_master",
    "cyber_patrol",
    "cyber_patrol_a",
    "cyber_patrol_b",
];
/// Самая мощная граната таблицы (`grenades.txt`: 150 strike + 60 flame, радиус 6).
const GRENADE: &str = "plasma_bomb";
/// Машина с экипажем: бронетранспортёр ВЗ.
const CARRIER: &str = "armored_vechicle";

/// Итог серии по одной цели.
#[derive(Default, Debug)]
struct Tally {
    shots: usize,
    hits: usize,
    deaths: usize,
    min_hp: i32,
    /// Первая причина отказа выстрела/броска.
    refusal: Option<String>,
}

/// Цель серии: боец отряда на гексе или боец в машине.
#[derive(Clone, Copy)]
enum Victim {
    Person,
    Crew,
}

/// Посадить цель на гекс `hex`. Возвращает (тело, по которому стреляют, защищаемые тела).
fn place_victim(arena: &mut Arena, victim: Victim, hex: usize) -> Option<(usize, Vec<usize>)> {
    // Боец отряда без метки ИИ: фракция стороны `player`, враждебная стрелку-полиции. Метка `p_p` целей полигона дала бы фракцию стрелка — пассажир-«свой» загораживает машину, как у оригинала (широкий луч `sub_51FFD0`, маска `0x3B0000`, ловит и сидящих в носителе; свои и нейтралы блокируют).
    let mut row = roster::target_row(TargetKind::Bare, "player", 0);
    row.label = String::new();
    let person = arena.spawn(row, hex)?;
    // Фракция бойца отряда — `player` (`alignment::PLAYER_FACTION`); полиция-стрелок ей враг (`make_police_hostile` + стрелок фракции `htpd`).
    arena.scene.body_mut(person).subteam = "player".to_owned();
    match victim {
        Victim::Person => Some((person, vec![person])),
        Victim::Crew => {
            let mut row = roster::row(Section::Vehicles, CARRIER, "none", 0);
            row.label = String::new();
            let carrier = arena.spawn(row, hex)?;
            assert!(
                arena.scene.debug_board_carrier(carrier, person),
                "боец не сел в {CARRIER}"
            );
            Some((carrier, vec![carrier, person]))
        }
    }
}

fn hp(arena: &Arena, number: usize) -> i32 {
    arena
        .scene
        .try_body(number)
        .and_then(|body| body.health)
        .map_or(0, |health| health.current)
}

fn gone(arena: &Arena, number: usize) -> bool {
    arena
        .scene
        .try_body(number)
        .is_none_or(|body| body.is_gone() || body.corpse.is_some())
}

/// Серия обстрела стрелком `shooter` (строка `tech.txt`) с дистанции `distance` гексов; убитых пересаживает.
fn shooting_series(
    assets: &Rc<kdgame::data::Assets>,
    level: &str,
    shooter: &str,
    victim: Victim,
    god: bool,
    reps: usize,
) -> Result<Tally, String> {
    let mut arena = Arena::new(assets, level, 0x00A2_E7A0);
    arena.make_police_hostile();
    arena
        .scene
        .debug_set_relation("htpd", "player", kdgame::logic::alignment::Relation::Enemy);
    arena
        .scene
        .debug_set_relation("player", "htpd", kdgame::logic::alignment::Relation::Enemy);
    let mut row = roster::row(Section::Vehicles, shooter, "enemy", 0);
    row.label = "pt_p".to_owned();
    let gun = arena
        .spawn(row, arena.lane.hexes[1])
        .ok_or_else(|| format!("{shooter} не посажен"))?;
    arena.scene.debug_god_mode(Some("player"), None, god);
    let (hex, _) = arena.lane.hex_from_shooter(4.0 * arena.lane.step);
    let (mut target, mut guarded) =
        place_victim(&mut arena, victim, hex).ok_or("цель не посажена")?;
    let mut tally = Tally {
        min_hp: i32::MAX,
        ..Tally::default()
    };
    for _ in 0..reps {
        if gone(&arena, gun) {
            return Err("стрелок погиб (взрыв гибели цели)".to_owned());
        }
        // Полное здоровье перед каждым выстрелом: зажим «бога» проверяется на каждом смертельном попадании, а не только на первом.
        for &number in &guarded {
            arena.heal(number);
        }
        let shot = arena.shoot(gun, target, Door::Ai);
        tally.shots += 1;
        if tally.refusal.is_none() {
            tally.refusal = shot.refusal.clone().map(|r| {
                let factions: Vec<String> = guarded
                    .iter()
                    .map(|&n| {
                        format!(
                            "{n}: team {} subteam {:?} враг стрелку {}",
                            arena.scene.body(n).team,
                            arena.scene.body(n).subteam,
                            arena.scene.debug_hostile_between(gun, n)
                        )
                    })
                    .collect();
                format!(
                    "{r}; стрелок {gun} ({:?}), цель {target}; {factions:?}",
                    arena.scene.body(gun).subteam
                )
            });
        }
        tally.hits += shot.bullets.iter().filter(|(landed, _)| *landed).count();
        for &number in &guarded {
            tally.min_hp = tally.min_hp.min(hp(&arena, number));
        }
        if guarded.iter().any(|&number| gone(&arena, number)) {
            tally.deaths += 1;
            for number in guarded.clone() {
                arena.remove(number);
            }
            (target, guarded) =
                place_victim(&mut arena, victim, hex).ok_or("цель не пересажена")?;
        }
    }
    Ok(tally)
}

/// Серия гранат: враг-метатель на 3 гекса от цели бросает плазменную бомбу ей под ноги настоящим броском.
fn grenade_series(
    assets: &Rc<kdgame::data::Assets>,
    level: &str,
    victim: Victim,
    god: bool,
    reps: usize,
) -> Result<Tally, String> {
    let mut arena = Arena::new(assets, level, 0x00A2_E7A0);
    arena.make_police_hostile();
    arena.scene.debug_god_mode(Some("player"), None, god);
    let (hex, _) = arena.lane.hex_from_shooter(3.0 * arena.lane.step);
    let (mut target, mut guarded) =
        place_victim(&mut arena, victim, hex).ok_or("цель не посажена")?;
    let mut tally = Tally {
        min_hp: i32::MAX,
        ..Tally::default()
    };
    for _ in 0..reps {
        let mut row = roster::row(Section::People, "police", "enemy", 0);
        row.label = "p_p".to_owned();
        row.hands = ItemCell::Fixed(GRENADE.to_owned());
        let thrower = arena
            .spawn(row, arena.lane.hexes[1])
            .ok_or("метатель не посажен")?;
        arena.scene.debug_set_body_health(thrower, 9999);
        for &number in &guarded {
            arena.heal(number);
        }
        let aim = arena.scene.body(target).position;
        let hp_before: i32 = guarded.iter().map(|&n| hp(&arena, n)).sum();
        let thrown = arena.scene.debug_throw_between(thrower, aim);
        if !thrown && tally.refusal.is_none() {
            tally.refusal = Some("бросок не состоялся".to_owned());
        }
        if thrown {
            arena.scene.debug_finish_throw();
            tally.shots += 1;
            let hp_after: i32 = guarded.iter().map(|&n| hp(&arena, n)).sum();
            if hp_after < hp_before || guarded.iter().any(|&n| gone(&arena, n)) {
                tally.hits += 1;
            }
        }
        arena.remove(thrower);
        for &number in &guarded {
            tally.min_hp = tally.min_hp.min(hp(&arena, number));
        }
        if guarded.iter().any(|&number| gone(&arena, number)) {
            tally.deaths += 1;
            for number in guarded.clone() {
                arena.remove(number);
            }
            (target, guarded) =
                place_victim(&mut arena, victim, hex).ok_or("цель не пересажена")?;
        }
    }
    Ok(tally)
}

#[test]
#[ignore = "полигон: см. доку модуля"]
fn god_mode() {
    let Some(base) = kdgame::testkit::paths::stock_dir() else {
        kdgame::testkit::skip::no_data("нет данных «Власти Закона» (KDR_STOCK_DIR) —");
        return;
    };
    let assets = Rc::new(kdgame::data::Assets::new(base));
    let level: String = crate::env_or("ARENA_LEVEL", "suburb".to_owned());
    let reps: usize = crate::env_or("ARENA_REPS", 15);
    let names: Vec<String> = roster::shooters(&assets)
        .into_iter()
        .map(|shooter| shooter.sys_name)
        .filter(|name| HEAVY.contains(&name.as_str()))
        .collect();
    assert!(
        !names.is_empty(),
        "в данных нет тяжёлых стрелков {HEAVY:?} — KDR_STOCK_DIR не «Власть Закона»?"
    );
    let mut failures = Vec::new();
    let mut control_kills = 0;
    let mut report = |label: String, god: bool, result: Result<Tally, String>| match result {
        Err(error) => {
            eprintln!("arena god: {label} god={god}: НЕ ПРОВЕДЕНО: {error}");
            failures.push(format!("{label}: {error}"));
        }
        Ok(tally) => {
            eprintln!(
                "arena god: {label} god={god}: выстрелов {} попаданий {} гибелей {} мин. ОЗ {}{}",
                tally.shots,
                tally.hits,
                tally.deaths,
                tally.min_hp,
                tally
                    .refusal
                    .as_deref()
                    .map_or_else(String::new, |r| format!(" (отказ: {r})"))
            );
            if god && tally.deaths > 0 {
                failures.push(format!("{label}: под god погибли {} раз", tally.deaths));
            }
            if god && tally.hits == 0 {
                failures.push(format!("{label}: ни одного попадания — проверка пустая"));
            }
            if !god {
                control_kills += tally.deaths;
            }
        }
    };
    for victim in [Victim::Person, Victim::Crew] {
        let who = match victim {
            Victim::Person => "боец",
            Victim::Crew => "машина с бойцом",
        };
        for name in &names {
            for god in [true, false] {
                let result = shooting_series(&assets, &level, name, victim, god, reps);
                report(format!("{name} -> {who}"), god, result);
            }
        }
        for god in [true, false] {
            let result = grenade_series(&assets, &level, victim, god, reps);
            report(format!("{GRENADE} -> {who}"), god, result);
        }
    }
    assert!(
        control_kills > 0,
        "без god никто не погиб — обстрел не смертелен, проверка пустая"
    );
    assert!(failures.is_empty(), "god mode:\n{}", failures.join("\n"));
}
