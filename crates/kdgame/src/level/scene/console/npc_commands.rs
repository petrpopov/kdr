//! Команды консоли про тела: составы, координаты, здоровье и ход, фракции, характеристики.
//!
//! Каждая команда зовёт тот же код сцены, что игра (какой именно — в доке функции и в отчёте задачи D2b); обходов мимо движка нет.
use super::commands::{switch_arg, Command, Reply};
use crate::level::scene::*;

/// Сколько строк состава показывает одна команда.
const LIST_LIMIT: usize = 150;

pub(super) const COMMANDS: &[Command] = &[
    Command {
        name: "team",
        usage: "team",
        help: "ваш отряд: id, имя, гекс, ОЗ, очки хода",
        run: team,
    },
    Command {
        name: "npcs",
        usage: "npcs",
        help: "видимые сейчас NPC (враги тоже), не из отряда",
        run: npcs,
    },
    Command {
        name: "enemies",
        usage: "enemies",
        help: "видимые сейчас враги (по alignment.txt)",
        run: enemies,
    },
    Command {
        name: "spawn",
        usage: "spawn <sys_id>",
        help: "поставить на карту тех, кого скрипт ставит spawn/spawnz (строки таблицы карты с пустой фазой)",
        run: spawn,
    },
    Command {
        name: "all_npcs",
        usage: "all_npcs",
        help: "все живые NPC карты, и невидимые тоже",
        run: all_npcs,
    },
    Command {
        name: "all_enemies",
        usage: "all_enemies",
        help: "все живые враги карты, и невидимые тоже",
        run: all_enemies,
    },
    Command {
        name: "pos",
        usage: "pos [id]",
        help: "где стоит тело: гекс, сетка, мировые координаты; без id — выбранный боец",
        run: pos,
    },
    Command {
        name: "look",
        usage: "look <id|объект>",
        help: "навести камеру на тело (и невидимое, тело остаётся скрытым) или на объект карты по имени из objects",
        run: look,
    },
    Command {
        name: "heal",
        usage: "heal [id|team] [очки]",
        help: "поднять здоровье (до максимума или на N очков) тем же писателем, что аптечка",
        run: heal,
    },
    Command {
        name: "kill",
        usage: "kill <id> [id ...]",
        help: "убить NPC как выстрелом отряда: смерть видят скрипты, квесты, опыт, добыча; можно несколько id",
        run: kill,
    },
    Command {
        name: "kill_all_enemies",
        usage: "kill_all_enemies",
        help: "убить всех живых врагов карты (как all_enemies, и невидимых) тем же путём, что kill",
        run: kill_all_enemies,
    },
    Command {
        name: "life",
        usage: "life [on|off]",
        help: "жизни отряда 999 (on) или стандартный максимум (off); без аргумента переключает",
        run: life,
    },
    Command {
        name: "ap",
        usage: "ap [on|off]",
        help:
            "очки хода отряда 999 каждый ход (on) или стандартные (off); без аргумента переключает",
        run: ap,
    },
    Command {
        name: "factions",
        usage: "factions",
        help: "фракции alignment.txt и их отношение к вам",
        run: factions,
    },
    Command {
        name: "peace",
        usage: "peace <фракция>",
        help: "помириться с фракцией (как скриптовый alignment(player, X, neutral))",
        run: peace,
    },
    Command {
        name: "war",
        usage: "war <фракция>",
        help: "поссориться с фракцией (как скриптовый alignment(player, X, enemy))",
        run: war,
    },
    Command {
        name: "stats",
        usage: "stats [id]",
        help: "все характеристики тела со значениями",
        run: stats,
    },
    Command {
        name: "set_stat",
        usage: "set_stat <характеристика> <0..999> [id]",
        help: "поставить характеристику НАВСЕГДА (потолок прокачки можно превысить); имена: stats",
        run: set_stat,
    },
    Command {
        name: "unstick",
        usage: "unstick",
        help: "ввод заперт, а ход твой: показать, что держит, и снять зависшее (слежение камеры, поворот, ходьбы) — вместо сейва/лоада",
        run: unstick,
    },
    Command {
        name: "exp",
        usage: "exp [N|+N|-N] [id|team]",
        help: "очки опыта: показать, поставить N или добавить +N (уровни и очки развития растут, как от опыта в игре); team — весь отряд",
        run: exp,
    },
    Command {
        name: "free_edit",
        usage: "free_edit [on|off]",
        help: "свободная правка характеристик на листе персонажа: кнопки +/- без очков развития и выше потолков (0..999, здоровье от 1); без аргумента показывает состояние; до выхода из игры",
        run: free_edit,
    },
];

/// Тело участвует в составах: живое, не труп.
fn alive(placement: &crate::logic::placement::PopulationPlacement) -> bool {
    !placement.is_gone() && placement.corpse.is_none()
}

/// Одна строка состава: id, имя, фракция, гекс, ОЗ, очки хода.
fn line(scene: &GameScene, number: usize) -> String {
    let Some(body) = scene.try_body(number) else {
        return format!("#{number}");
    };
    let name = if body.display_name.trim().is_empty() {
        "-"
    } else {
        body.display_name.trim()
    };
    let faction = if body.subteam.is_empty() {
        body.team.as_str()
    } else {
        body.subteam.as_str()
    };
    let health = body.health.map_or_else(
        || "ОЗ -".to_owned(),
        |h| format!("ОЗ {}/{}", h.current, h.max),
    );
    let mp = body
        .current_mp
        .map_or_else(String::new, |mp| format!(" ОД {mp}"));
    let kind = if body.is_vehicle {
        " [машина]"
    } else {
        ""
    };
    format!(
        "{:<20} {name} ({faction}) гекс {} {health}{mp}{kind}",
        scene.body_id(number),
        body.hex
    )
}

/// Состав по условию: заголовок с числом и строки (не больше [`LIST_LIMIT`]).
fn roster(
    scene: &GameScene,
    title: &str,
    keep: impl Fn(&GameScene, usize, &crate::logic::placement::PopulationPlacement) -> bool,
) -> Reply {
    let numbers: Vec<usize> = scene
        .bodies()
        .filter(|(number, body)| alive(body) && keep(scene, *number, body))
        .map(|(number, _)| number)
        .collect();
    let mut lines = vec![format!("{title}: {}", numbers.len())];
    lines.extend(numbers.iter().take(LIST_LIMIT).map(|&n| line(scene, n)));
    if numbers.len() > LIST_LIMIT {
        lines.push(format!("... показано {LIST_LIMIT} из {}", numbers.len()));
    }
    Ok(lines)
}

fn is_squad(body: &crate::logic::placement::PopulationPlacement) -> bool {
    body.team == squad::PLAYER_TEAM
}

fn team(scene: &mut GameScene, _args: &[&str]) -> Reply {
    roster(scene, "отряд", |_, _, body| is_squad(body))
}

fn npcs(scene: &mut GameScene, _args: &[&str]) -> Reply {
    roster(scene, "видимые NPC", |scene, number, body| {
        !is_squad(body) && !scene.fog_hides_body(number)
    })
}

fn enemies(scene: &mut GameScene, _args: &[&str]) -> Reply {
    roster(scene, "видимые враги", |scene, number, body| {
        !is_squad(body) && !scene.fog_hides_body(number) && scene.is_hostile_to_player(number)
    })
}

/// `spawn <sys_id>` — тот же путь, что акт `spawn`/`spawnz` ([`crate::logic::pol::world::ScriptWorld::spawn_by_sys_id`], слот 12 `sub_54B490`): ставятся строки таблицы карты с пустой фазой и этим `sys_id`. Нужна, когда сценарий уже отыграл, а тело не встало (пилот ВЗ до починки `spawn`).
fn spawn(scene: &mut GameScene, args: &[&str]) -> Reply {
    let [sys_id] = args else {
        return Err("spawn <sys_id> (имя из Scripts/Spawn/<карта>.txt)".to_owned());
    };
    let placed = crate::logic::pol::world::ScriptWorld::spawn_by_sys_id(scene, sys_id);
    if placed == 0 {
        return Err(format!(
            "{sys_id}: в таблице карты нет строки только для скрипта с таким именем, или зоне некуда ставить"
        ));
    }
    Ok(vec![format!("{sys_id}: поставлено тел {placed}")])
}

fn all_npcs(scene: &mut GameScene, _args: &[&str]) -> Reply {
    roster(scene, "все NPC", |_, _, body| !is_squad(body))
}

fn all_enemies(scene: &mut GameScene, _args: &[&str]) -> Reply {
    roster(scene, "все враги", |scene, number, body| {
        !is_squad(body) && scene.is_hostile_to_player(number)
    })
}

fn pos(scene: &mut GameScene, args: &[&str]) -> Reply {
    let number = scene.target_or_default(args.first())?;
    let body = scene
        .try_body(number)
        .ok_or_else(|| GameScene::no_such_body(number))?;
    let hex = body.hex;
    // Идущее тело живёт в `ActiveMovement::body`, а `placement.position` пишется по концу ходьбы ({ДИЗ sub_546990}: у оригинала сущность и есть ходок).
    let world = scene
        .movement
        .active
        .iter()
        .find(|active| active.index == number)
        .map_or(body.position, |active| active.body.position().to_array());
    let mut lines = vec![format!(
        "{} (команда {}) гекс {hex}",
        scene.body_id(number),
        body.team
    )];
    if let Some(grid) = scene.world.sealed_grid.as_ref() {
        if let Some((x, y)) = grid.coords(hex) {
            lines.push(format!("сетка ({x},{y})"));
        }
        if let Some(cell) = grid.hexes.get(hex) {
            lines.push(format!(
                "центр гекса ({:.2}, {:.2}, {:.2})",
                cell.center[0], cell.center[1], cell.center[2]
            ));
        }
    }
    lines.push(format!(
        "мировые координаты ({:.2}, {:.2}, {:.2})",
        world[0], world[1], world[2]
    ));
    Ok(lines)
}

/// Тот же перелёт, что щелчок по значку тела ([`GameScene::center_camera_on_body`], точка + метр); туман и видимость не трогаются — скрытое тело остаётся скрытым.
fn look(scene: &mut GameScene, args: &[&str]) -> Reply {
    let [word] = args else {
        return Err(
            "нужен id тела или имя объекта: look <id|объект> (id — в all_npcs, team; объекты — в objects)"
                .to_owned(),
        );
    };
    let number = match scene.resolve_body(word) {
        Ok(number) => number,
        Err(body_error) => {
            // Не тело — объект карты по имени (`objects`): камера на точку размещения, как скриптовый `camfocus`.
            let Some(point) = scene.object_point(word) else {
                return Err(format!(
                    "{body_error}; объекта «{word}» на карте тоже нет (objects)"
                ));
            };
            scene.center_camera_on_over(point, crate::level::camera::Camera::LOOK_AT_SECONDS);
            return Ok(vec![format!("камера на объект {}", word.to_lowercase())]);
        }
    };
    let body = scene
        .try_body(number)
        .ok_or_else(|| GameScene::no_such_body(number))?;
    // Идущее тело — у ходока, как в `pos`.
    let position = scene
        .movement
        .active
        .iter()
        .find(|active| active.index == number)
        .map_or(body.position, |active| active.body.position().to_array());
    scene.center_camera_on_body(position);
    Ok(vec![format!("камера на {}", scene.body_id(number))])
}

fn heal(scene: &mut GameScene, args: &[&str]) -> Reply {
    let (who, amount) = match args {
        [] => (None, None),
        [first] => (Some(*first), None),
        [first, amount] => (
            Some(*first),
            Some(
                amount
                    .parse::<i32>()
                    .map_err(|_| format!("«{amount}» — не число очков"))?,
            ),
        ),
        _ => return Err("heal [id|team] [очки]".to_owned()),
    };
    let numbers: Vec<usize> = if who == Some("team") {
        scene
            .bodies()
            .filter(|(_, body)| alive(body) && is_squad(body))
            .map(|(number, _)| number)
            .collect()
    } else {
        vec![scene.target_or_default(who.as_ref())?]
    };
    let mut lines = Vec::new();
    for number in numbers {
        let (before, after) = scene.cheat_heal(number, amount)?;
        lines.push(format!("{}: ОЗ {before} -> {after}", scene.body_id(number)));
    }
    Ok(lines)
}

fn kill(scene: &mut GameScene, args: &[&str]) -> Reply {
    if args.is_empty() {
        return Err("kill <id> [id ...] (id — из all_npcs/team)".to_owned());
    }
    // Номера снимаются до первого убийства: смерть меняет отношения фракций и составы.
    let mut errors = Vec::new();
    let mut numbers = Vec::new();
    for who in args {
        match scene.resolve_body(who) {
            Ok(number) if !numbers.contains(&number) => numbers.push(number),
            Ok(_) => {}
            Err(error) => errors.push(format!("{who}: {error}")),
        }
    }
    kill_each(scene, numbers, errors)
}

fn kill_all_enemies(scene: &mut GameScene, args: &[&str]) -> Reply {
    if !args.is_empty() {
        return Err("kill_all_enemies — без аргументов".to_owned());
    }
    let numbers: Vec<usize> = scene
        .bodies()
        .filter(|(number, body)| {
            alive(body) && !is_squad(body) && scene.is_hostile_to_player(*number)
        })
        .map(|(number, _)| number)
        .collect();
    if numbers.is_empty() {
        return Ok(vec!["живых врагов на карте нет".to_owned()]);
    }
    kill_each(scene, numbers, Vec::new())
}

/// Общая часть `kill`/`kill_all_enemies`: каждое тело — через [`GameScene::cheat_kill`]; ошибка одного не останавливает остальных, но если не убит никто — это ошибка команды.
fn kill_each(scene: &mut GameScene, numbers: Vec<usize>, mut errors: Vec<String>) -> Reply {
    let mut lines = Vec::new();
    for number in numbers {
        let id = scene.body_id(number);
        match scene.cheat_kill(number) {
            Ok(()) => lines.push(format!(
                "{id} убит: путь смерти от выстрела (оповещения, опыт, добыча)"
            )),
            Err(error) => errors.push(format!("{id}: {error}")),
        }
    }
    if lines.is_empty() {
        return Err(errors.join("; "));
    }
    if lines.len() > 1 {
        lines.push(format!("убито: {}", lines.len()));
    }
    lines.extend(errors.into_iter().map(|error| format!("ошибка: {error}")));
    Ok(lines)
}

fn life(scene: &mut GameScene, args: &[&str]) -> Reply {
    let current = !scene.debug.native_health_max.is_empty();
    let on = switch_arg(args, current)?;
    if on {
        let touched = scene.debug_cheat_squad_health(CHEAT_HP);
        Ok(vec![format!(
            "жизни отряда = {CHEAT_HP} у {touched} бойца(ов); life off вернёт стандартные"
        )])
    } else {
        let touched = scene.debug_restore_squad_health();
        Ok(vec![format!(
            "жизни отряда вернулись к стандартному максимуму у {touched} бойца(ов)"
        )])
    }
}

fn ap(scene: &mut GameScene, args: &[&str]) -> Reply {
    let on = switch_arg(args, scene.debug.ap_cheat)?;
    scene.debug.ap_cheat = on;
    if on {
        let touched = scene.debug_cheat_squad_mp(CHEAT_MP);
        return Ok(vec![format!(
            "очки хода отряда = {CHEAT_MP} у {touched} бойца(ов) и в каждом следующем ходу; ap off вернёт стандартные"
        )]);
    }
    // Стандартный запас хода — снимок начала хода тела (`turn_start_mp`), тот же, из которого игра присваивает очки каждой стороне ({ДИЗ 0x5573E1}, `turn::mp_restore`).
    let squad: Vec<usize> = scene
        .bodies()
        .filter(|&(number, body)| {
            alive(body) && scene.under_squad_control(number) && body.current_mp.is_some()
        })
        .map(|(number, _)| number)
        .collect();
    let mut touched = 0;
    for number in squad {
        let native = scene
            .try_body(number)
            .and_then(|body| body.movement.as_ref().map(|m| m.turn_start_mp));
        if let (Some(native), Some(current)) = (
            native,
            scene.try_body(number).and_then(|body| body.current_mp),
        ) {
            scene.debug_set_current_mp(number, current.min(native));
            touched += 1;
        }
    }
    scene.overlay.invalidate();
    Ok(vec![format!(
        "очки хода отряда вернулись к стандартным у {touched} бойца(ов)"
    )])
}

/// Подпись отношения игрока к фракции: статическая таблица плюс пары, рождённые убийствами.
fn relation_to_player(scene: &GameScene, subteam: &str) -> &'static str {
    let hostile = scene
        .world
        .alignment
        .is_enemy(alignment::PLAYER_FACTION, subteam)
        || crate::logic::campaign::peek(|campaign| {
            campaign
                .enemy_detector()
                .is_enemy_name_to_subteam(alignment::PLAYER_FACTION, subteam)
        })
        .unwrap_or(false);
    if hostile {
        "враг"
    } else if scene
        .world
        .alignment
        .get(alignment::PLAYER_FACTION)
        .is_some_and(|player| player.friends.iter().any(|f| f == subteam))
    {
        "друг"
    } else {
        "нейтрально"
    }
}

fn factions(scene: &mut GameScene, _args: &[&str]) -> Reply {
    let mut lines = vec!["фракции (отношение к вам, живых тел):".to_owned()];
    for faction in scene.world.alignment.iter() {
        if faction.subteam == alignment::PLAYER_FACTION {
            continue;
        }
        let bodies = scene
            .bodies()
            .filter(|(_, body)| alive(body) && body.subteam == faction.subteam)
            .count();
        lines.push(format!(
            "  {:<18} {:<11} {bodies:>3}  {}",
            faction.subteam,
            relation_to_player(scene, &faction.subteam),
            faction.name
        ));
    }
    Ok(lines)
}

/// Общая часть `peace`/`war`.
fn change_relation(
    scene: &mut GameScene,
    args: &[&str],
    usage: &str,
    relation: alignment::Relation,
) -> Reply {
    let [name] = args else {
        return Err(format!("{usage}; список фракций: factions"));
    };
    let faction = scene.cheat_faction(name)?;
    let before = relation_to_player(scene, &faction);
    scene.cheat_set_relation(&faction, relation);
    let after = relation_to_player(scene, &faction);
    let hostile_now = scene
        .bodies()
        .filter(|(number, body)| {
            alive(body) && body.subteam == faction && scene.is_hostile_to_player(*number)
        })
        .count();
    Ok(vec![
        format!("{faction}: было «{before}», стало «{after}»"),
        format!("враждебных тел этой фракции на карте: {hostile_now}"),
    ])
}

fn peace(scene: &mut GameScene, args: &[&str]) -> Reply {
    change_relation(scene, args, "peace <фракция>", alignment::Relation::Neutral)
}

fn war(scene: &mut GameScene, args: &[&str]) -> Reply {
    change_relation(scene, args, "war <фракция>", alignment::Relation::Enemy)
}

/// Подписи характеристик в порядке индексов прокачки ([`HERO_TRAIT_WIDGETS`]).
const TRAIT_LABELS: [&str; 8] = [
    "сила",
    "ловкость",
    "реакция",
    "точность",
    "интеллект",
    "механика",
    "зрение",
    "здоровье",
];

/// Короткие имена, понятные `set_stat`, поверх полных ([`HERO_TRAIT_WIDGETS`]).
fn trait_index(name: &str) -> Option<usize> {
    let lower = name.to_lowercase();
    let alias = match lower.as_str() {
        "str" => "strength",
        "dex" => "dexterity",
        "rea" | "react" => "reaction",
        "acc" => "accuracy",
        "wis" | "int" | "intellect" => "wisdom",
        "mech" | "drive" => "mechanics",
        "hp" | "health" => "health",
        other => other,
    };
    HERO_TRAIT_WIDGETS
        .iter()
        .position(|widget| *widget == alias)
}

fn stats(scene: &mut GameScene, args: &[&str]) -> Reply {
    let number = scene.target_or_default(args.first())?;
    let body = scene
        .try_body(number)
        .ok_or_else(|| GameScene::no_such_body(number))?;
    let current = hero_trait_values(body);
    let maximum = hero_max_trait_values(body);
    let mut lines = vec![format!(
        "{}: характеристики (сейчас / максимум)",
        scene.body_id(number)
    )];
    for (index, widget) in HERO_TRAIT_WIDGETS.iter().enumerate() {
        let shown = |value: Option<i32>| value.map_or_else(|| "-".to_owned(), |v| v.to_string());
        lines.push(format!(
            "  {widget:<10} {:<10} {} / {}",
            TRAIT_LABELS[index],
            shown(current[index]),
            shown(maximum[index])
        ));
    }
    lines.push(format!(
        "  сопротивления (база): shock {} flame {} electric {}",
        body.resistances.shock, body.resistances.flame, body.resistances.electric
    ));
    if let Some(experience) = body.experience {
        lines.push(format!(
            "  уровень {} опыт {} свободных очков {}",
            experience.level, experience.exp, experience.free_points
        ));
    }
    if let Some(mp) = body.current_mp {
        lines.push(format!("  очки хода сейчас {mp}"));
    }
    lines.push("поставить: set_stat <имя> <0..999> [id]".to_owned());
    Ok(lines)
}

fn unstick(scene: &mut GameScene, _args: &[&str]) -> Reply {
    Ok(scene.cheat_unstick())
}

/// Опыт бойца: показать (без числа), поставить `N` или сдвинуть `+N`/`-N`. Прибавка идёт тем же начислением, что раздача опыта в игре (`Experience::give` ≙ `sub_514190`): уровни растут по порогам, очки развития начисляются, звучит подъём уровня. Уменьшение снижает только накопленный опыт — уровень и очки остаются (у оригинала опыт вниз уровень не отнимает).
fn exp(scene: &mut GameScene, args: &[&str]) -> Reply {
    let usage = "exp [N|+N|-N] [id|team]";
    let is_number = |word: &str| {
        let digits = word.trim_start_matches(['+', '-']);
        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
    };
    let (value, who) = match args {
        [] => (None, None),
        [word] if is_number(word) => (Some(*word), None),
        [who] => (None, Some(*who)),
        [value, who] if is_number(value) => (Some(*value), Some(*who)),
        _ => return Err(usage.to_owned()),
    };
    let numbers: Vec<usize> = if who == Some("team") {
        scene
            .bodies()
            .filter(|(_, body)| alive(body) && is_squad(body) && body.experience.is_some())
            .map(|(number, _)| number)
            .collect()
    } else {
        vec![scene.target_or_default(who.as_ref())?]
    };
    let mut lines = Vec::new();
    for number in numbers {
        let id = scene.body_id(number);
        let Some(before) = scene.try_body(number).and_then(|body| body.experience) else {
            return Err(format!("{id}: опыта нет (не человек)"));
        };
        let Some(word) = value else {
            lines.push(format!(
                "{id}: опыт {} уровень {} свободных очков {}",
                before.exp, before.level, before.free_points
            ));
            continue;
        };
        let parsed: i32 = word
            .parse()
            .map_err(|_| format!("«{word}» — не число; {usage}"))?;
        let target = if word.starts_with(['+', '-']) {
            before.exp.saturating_add(parsed)
        } else {
            parsed
        }
        .max(0);
        if target >= before.exp {
            scene.cheat_give_experience(number, target - before.exp);
        } else if let Some(pool) = scene
            .try_body_mut(number)
            .and_then(|body| body.experience.as_mut())
        {
            pool.exp = target;
        }
        let after = scene
            .try_body(number)
            .and_then(|body| body.experience)
            .unwrap_or(before);
        lines.push(format!(
            "{id}: опыт {} -> {}, уровень {} -> {}, свободных очков {} -> {}",
            before.exp, after.exp, before.level, after.level, before.free_points, after.free_points
        ));
    }
    if lines.is_empty() {
        return Err("в отряде нет бойцов с опытом".to_owned());
    }
    Ok(lines)
}

/// Потолок значения для `set_stat` — общий с свободной правкой листа.
const STAT_MAX: i32 = TRAIT_EDIT_MAX;

fn set_stat(scene: &mut GameScene, args: &[&str]) -> Reply {
    let (name, value, who) = match args {
        [name, value] => (*name, *value, None),
        [name, value, who] => (*name, *value, Some(*who)),
        _ => return Err("set_stat <характеристика> <0..999> [id]".to_owned()),
    };
    let index = trait_index(name)
        .ok_or_else(|| format!("характеристики «{name}» нет; список имён: stats"))?;
    let value: i32 = value.parse().map_err(|_| format!("«{value}» — не число"))?;
    if !(0..=STAT_MAX).contains(&value) {
        return Err(format!("значение должно быть от 0 до {STAT_MAX}"));
    }
    let number = scene.target_or_default(who.as_ref())?;
    let change = scene.cheat_set_trait(number, index, value)?;
    Ok(vec![format!(
        "{}: {} {} -> {} (навсегда)",
        scene.body_id(number),
        HERO_TRAIT_WIDGETS[index],
        change.before,
        change.after
    )])
}

/// Свободная правка листа персонажа {ОТСТ добавка порта}: состояние живёт до выхода из игры ([`crate::core::dev_mode::set_free_edit`]), в сейв не пишется; без аргумента — только показать.
fn free_edit(_scene: &mut GameScene, args: &[&str]) -> Reply {
    let on = match args {
        [] => crate::core::dev_mode::free_edit_on(),
        ["on" | "1"] => crate::core::dev_mode::set_free_edit(true),
        ["off" | "0"] => crate::core::dev_mode::set_free_edit(false),
        _ => return Err("free_edit [on|off]".to_owned()),
    };
    Ok(vec![format!(
        "free_edit = {}",
        if on {
            "ВКЛ -- на листе персонажа +/- меняют характеристики без очков и потолков (0..999, здоровье от 1)"
        } else {
            "выкл"
        }
    )])
}
