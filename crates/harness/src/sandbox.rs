//! Исполнение `sandbox …`-команд: тонкие обёртки над отладочными швами [`GameScene`].
//! Одна функция — одна команда; общий вход — [`run_sandbox`].
use crate::host::{Host, SURFACE};
use crate::scenario::SandboxCmd;
use crate::step::{game_mut_or, StepFailure, StepResult};
use kdgame::level::scene::GameScene;

/// Выполнить `sandbox`-команду. Заметка шага — `Ok` (пройден) или `Err` (провал).
pub(crate) fn run_sandbox(host: &mut Host, cmd: &SandboxCmd) -> StepResult {
    // Диагностика п.2 аудита 28.09: смотритель ОЗ/занавеса живёт в ХОСТЕ (не в сцене),
    // поэтому его ветка стоит ДО займа `game` — и работает даже без активной игровой сцены.
    if let SandboxCmd::Watch { names } = cmd {
        return Ok(watch(host, names));
    }
    // Остальные команды живут в игровой сцене.
    game_mut_or(host, "sandbox живёт в игре")?;
    match cmd {
        SandboxCmd::God { who, on } => god(host, who, *on),
        SandboxCmd::Teleport { name, hex } => teleport(host, name, *hex),
        SandboxCmd::TeleportNear { name, other } => teleport_near(host, name, other),
        SandboxCmd::Spawn { sys, hex } => spawn(host, sys, *hex),
        SandboxCmd::Face { name, toward } => face(host, name, toward),
        SandboxCmd::Relation { a, b, relation } => set_relation(host, a, b, relation),
        SandboxCmd::Mp { mp, name } => set_mp(host, *mp, name.as_deref()),
        SandboxCmd::FreezeAi(on) => freeze_ai(host, *on),
        SandboxCmd::SeamClick(x, y) => seam_click(host, *x, *y),
        SandboxCmd::PickGround(name) => pick_ground(host, name),
        SandboxCmd::OpenTradeWith(name) => open_trade_with(host, name),
        SandboxCmd::OpenTrade => open_trade(host),
        SandboxCmd::UseBody(name) => use_body(host, name),
        SandboxCmd::Select(name) => select(host, name),
        SandboxCmd::Arm { name, grenade } => arm(host, name, grenade),
        SandboxCmd::CameraTo(hex) => camera_to(host, *hex),
        SandboxCmd::Board { passenger, carrier } => board(host, passenger, carrier),
        SandboxCmd::Unboard { passenger } => unboard(host, passenger),
        SandboxCmd::TeleportExit { name, slot } => teleport_exit(host, name, *slot),
        SandboxCmd::Team { name, team } => set_team(host, name, team),
        SandboxCmd::Wisdom { name, value } => wisdom(host, name, *value),
        SandboxCmd::AddRank(name) => add_rank(host, name),
        SandboxCmd::FirstPhraseSaid(name) => first_phrase_said(host, name),
        SandboxCmd::Counter { name, value } => set_counter(host, name, *value),
        SandboxCmd::Config { key, value } => set_config(host, key, *value),
        SandboxCmd::Act(name) => run_act(host, name),
        SandboxCmd::UseObject(name) => use_object(host, name),
        SandboxCmd::TakeFromBox(name) => take_from_box(host, name),
        SandboxCmd::TakeShelf { name, what } => take_shelf(host, name, what),
        SandboxCmd::Hack { target } => hack(host, target),
        SandboxCmd::Hp { name, hp } => set_hp(host, name, *hp),
        SandboxCmd::Rounds { name, value } => rounds(host, name, *value),
        SandboxCmd::PutBackpack { name, money } => put_backpack(host, name, *money),
        SandboxCmd::GiveSet { name, to } => give_set(host, name, to.as_deref()),
        SandboxCmd::Kill { victim, killer } => kill(host, victim, killer.as_deref()),
        // Смотритель обрабатывается ДО займа `game` (см. голову функции); сюда ветка
        // доходит только мёртвой — непокрытой её оставить нельзя (исчерпывающий match).
        SandboxCmd::Watch { .. } => Ok("смотритель уже вооружён/снят выше".to_owned()),
    }
}

/// Провал «тело под `имя` не найдено».
fn body_missing(name: &str) -> StepFailure {
    StepFailure(format!("тело под `{name}` не найдено"))
}

/// Номер живого тела по имени (или провал «тело не найдено»).
fn body_number(game: &GameScene, name: &str) -> Result<usize, StepFailure> {
    host_snapshot_number(game, name).ok_or_else(|| body_missing(name))
}

/// Номер тела по имени через снимок (только чтение, работает при живом `&mut`).
pub(crate) fn host_snapshot_number(game: &GameScene, name: &str) -> Option<usize> {
    let snapshot = game.debug_snapshot();
    snapshot
        .bodies
        .iter()
        .find(|placement| {
            !placement.is_gone
                && (placement.sys_name.contains(name)
                    || placement.display_name.contains(name)
                    || placement.team == name
                    || placement.number.to_string() == name)
        })
        .map(|placement| placement.number)
}

fn on_off(value: bool) -> &'static str {
    if value {
        "on"
    } else {
        "off"
    }
}

fn watch(host: &mut Host, names: &[String]) -> String {
    host.arm_watch(names);
    if names.is_empty() {
        "смотритель снят".to_owned()
    } else {
        format!(
            "смотритель вооружён: ОЗ {} + занавес очереди актов, события \
             hp_watch/script_hold",
            names.join(", ")
        )
    }
}

fn god(host: &mut Host, who: &str, on: bool) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    // Имя может быть командой (team) или телом: пробуем команду, потом тело.
    let is_team = game.bodies().any(|(_, placement)| placement.team == who)
        || matches!(who, "player" | "enemy" | "civilian");
    if is_team {
        game.debug_god_mode(Some(who), None, on);
    } else {
        let Some(number) = host_snapshot_number(game, who) else {
            return Err(StepFailure(format!("`{who}` не команда и не тело")));
        };
        game.debug_god_mode(None, Some(number), on);
    }
    Ok(format!("бог для `{who}`: {}", on_off(on)))
}

fn teleport(host: &mut Host, name: &str, hex: u32) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    if game.debug_teleport_body(number, hex as usize) {
        Ok(format!(
            "тело #{number} (`{name}`) телепортировано на гекс {hex}"
        ))
    } else {
        Err(StepFailure(format!("гекса {hex} нет в сетке")))
    }
}

fn teleport_near(host: &mut Host, name: &str, other: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    let other_number = body_number(game, other)?;
    if number == other_number {
        return Err(StepFailure(
            "телепортировать тело рядом с самим собой нельзя".to_owned(),
        ));
    }
    if game.debug_teleport_body_beside(number, other_number) {
        Ok(format!(
            "тело #{number} (`{name}`) поставлено вплотную к #{other_number} (`{other}`)"
        ))
    } else {
        Err(StepFailure(
            "позиция соседнего тела не прочитана".to_owned(),
        ))
    }
}

fn spawn(host: &mut Host, sys: &str, hex: u32) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = game.debug_spawn_at(sys, hex as usize);
    if number == 0 {
        Err(StepFailure(format!(
            "спавн `{sys}` не дал тел (см. stderr)"
        )))
    } else {
        Ok(format!("спавн `{sys}` -> тело #{number} на гексе {hex}"))
    }
}

fn face(host: &mut Host, name: &str, toward: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    // Оба имени — к номерам живых тел, затем шов сцены.
    let among_alive = |name: &str| StepFailure(format!("тело под `{name}` не найдено среди живых"));
    let actor = host_snapshot_number(game, name).ok_or_else(|| among_alive(name))?;
    let target = host_snapshot_number(game, toward).ok_or_else(|| among_alive(toward))?;
    if game.debug_face_toward(actor, target) {
        host.tick_frame();
        Ok(format!(
            "тело #{actor} (`{name}`) развёрнуто лицом к #{target} (`{toward}`)"
        ))
    } else {
        Err(StepFailure(format!(
            "не удалось развернуть `{name}` к `{toward}`"
        )))
    }
}

fn set_relation(host: &mut Host, a: &str, b: &str, relation: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let parsed = match relation {
        "friend" => kdgame::logic::alignment::Relation::Friend,
        "enemy" => kdgame::logic::alignment::Relation::Enemy,
        "neutral" => kdgame::logic::alignment::Relation::Neutral,
        other => {
            return Err(StepFailure(format!("`{other}` — жду friend|enemy|neutral")));
        }
    };
    game.debug_set_relation(a, b, parsed);
    Ok(format!("отношение {a}--{b} = {relation}"))
}

fn set_mp(host: &mut Host, mp: i32, name: Option<&str>) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let has_balance = |game: &GameScene, number: usize| {
        game.try_body(number)
            .is_some_and(|placement| placement.current_mp.is_some())
    };
    if let Some(name) = name {
        // Конкретному телу -- независимо от его строки команды: слово и строка
        // команды у порта -- два хозяина.
        let number = body_number(game, name)?;
        if has_balance(game, number) {
            game.debug_set_current_mp(number, mp);
            Ok(format!("ОД = {mp} выставлено телу #{number} (`{name}`)"))
        } else {
            Err(StepFailure(format!(
                "у тела #{number} (`{name}`) нет баланса ОД"
            )))
        }
    } else {
        let mut touched = 0usize;
        let numbers: Vec<usize> = game
            .bodies()
            .filter(|(_, placement)| {
                placement.team == kdgame::logic::squad::PLAYER_TEAM && !placement.is_gone()
            })
            .map(|(number, _)| number)
            .collect();
        for number in numbers {
            if has_balance(game, number) {
                game.debug_set_current_mp(number, mp);
                touched += 1;
            }
        }
        Ok(format!("ОД = {mp} выставлено {touched} бойцу(ам) отряда"))
    }
}

fn freeze_ai(host: &mut Host, on: bool) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    game.debug_freeze_ai(on);
    Ok(format!("ИИ заморожен: {}", on_off(on)))
}

fn seam_click(host: &mut Host, x: i32, y: i32) -> StepResult {
    let game = game_mut_or(host, "seam_click живёт в игре")?;
    game.debug_screen_click(x, y, SURFACE.0 as i32, SURFACE.1 as i32);
    game.debug_screen_release(x, y, SURFACE.0 as i32, SURFACE.1 as i32);
    host.tick_frame();
    Ok(format!("seam-клик в ({x}, {y}) выполнен"))
}

/// Клавиша `Z` названного бойца — поднять ПЕРВЫЙ предмет СВОЕГО гекса
/// (`debug_pick_up_from_ground`). Приёмка уносит модель из кадра тем же жестом,
/// каким чистится реестр дропа.
fn pick_ground(host: &mut Host, name: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    let taken = game.debug_pick_up_from_ground(number);
    host.tick_frame();
    Ok(format!("`{name}` поднял предмет с пола гекса: {taken:?}"))
}

fn open_trade_with(host: &mut Host, name: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    game.debug_open_trade_with(number);
    host.tick_frame();
    Ok(format!("торговля с телом #{number} (`{name}`) открыта"))
}

fn open_trade(host: &mut Host) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    game.debug_open_screen(kdgame::logic::screens::GameScreenState::Trade);
    host.tick_frame();
    Ok("debug_open_screen(Trade) выполнен (capture-шов)".to_owned())
}

fn use_body(host: &mut Host, name: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    let eaten = game.debug_use_body(number);
    host.tick_frame();
    Ok(format!(
        "debug_use_body(#{number} `{name}`) -> клик съеден: {eaten}"
    ))
}

fn select(host: &mut Host, name: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    if game.debug_select(number) {
        Ok(format!("выделено тело #{number} (`{name}`)"))
    } else {
        Err(StepFailure(format!(
            "выделить тело #{number} (`{name}`) отказалось"
        )))
    }
}

fn arm(host: &mut Host, name: &str, grenade: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    if game.debug_arm_grenade(number, grenade) {
        Ok(format!("граната {grenade} в руке #{number} (`{name}`)"))
    } else {
        Err(StepFailure(format!(
            "руку #{number} (`{name}`) занять гранатой {grenade} не удалось"
        )))
    }
}

fn camera_to(host: &mut Host, hex: u32) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    if game.debug_camera_to(hex as usize) {
        host.tick_frame();
        Ok(format!("камера над гексом {hex}"))
    } else {
        Err(StepFailure(format!("гекс {hex} не найден в сетке уровня")))
    }
}

fn board(host: &mut Host, passenger: &str, carrier: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let passenger_no = host_snapshot_number(game, passenger)
        .ok_or_else(|| StepFailure(format!("пассажир под `{passenger}` не найден")))?;
    let carrier_no = host_snapshot_number(game, carrier)
        .ok_or_else(|| StepFailure(format!("носитель под `{carrier}` не найден")))?;
    // Шов: порядок аргументов (carrier, passenger).
    if game.debug_board_carrier(carrier_no, passenger_no) {
        host.tick_frame();
        Ok(format!(
            "#{passenger_no} (`{passenger}`) сел в #{carrier_no} (`{carrier}`)"
        ))
    } else {
        Err(StepFailure(
            "посадка отказала (слот 3: вместимость/сторона/уже сидит -- см. stderr)".to_owned(),
        ))
    }
}

fn unboard(host: &mut Host, passenger: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, passenger)?;
    if game.debug_leave_carrier(number) {
        host.tick_frame();
        Ok(format!(
            "#{number} (`{passenger}`) высажен со своего носителя"
        ))
    } else {
        Err(StepFailure(format!(
            "#{number} (`{passenger}`) и не сидел ни в ком"
        )))
    }
}

fn teleport_exit(host: &mut Host, name: &str, slot: Option<u32>) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    let exits = game.debug_exit_hexes();
    let target = match slot {
        Some(want) => exits.iter().find(|(s, _)| *s as u32 == want),
        None => exits.first(),
    };
    let Some((_, hexes)) = target else {
        return Err(StepFailure(format!(
            "зоны выхода {slot:?} нет; есть {:?}",
            exits.iter().map(|(s, _)| *s).collect::<Vec<_>>()
        )));
    };
    let Some(&hex) = hexes.first() else {
        return Err(StepFailure("зона выхода пуста".to_owned()));
    };
    if game.debug_teleport_body(number, hex) {
        host.tick_frame();
        Ok(format!(
            "#{number} (`{name}`) поставлен на гекс {hex} зоны выхода {:?}",
            target.map(|(s, _)| *s)
        ))
    } else {
        Err(StepFailure(format!("гекса {hex} нет в сетке")))
    }
}

fn set_team(host: &mut Host, name: &str, team: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let code = match team {
        "created" => kdgame::logic::registry::TEAM_CREATED,
        "enemy" => kdgame::logic::registry::TEAM_ENEMY,
        "player" => kdgame::logic::registry::TEAM_PLAYER_SQUAD,
        "civilian" => kdgame::logic::registry::TEAM_CIVILIAN,
        other => {
            return Err(StepFailure(format!(
                "`{other}` — жду created|player|enemy|civilian"
            )));
        }
    };
    let number = body_number(game, name)?;
    if game.debug_set_body_team(number, code) {
        Ok(format!(
            "тело #{number} (`{name}`) переведено в команду `{team}`"
        ))
    } else {
        Err(StepFailure(format!("тела #{number} нет в реестре")))
    }
}

fn wisdom(host: &mut Host, name: &str, value: i32) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    if game.debug_set_wisdom(number, value) {
        Ok(format!("мудрость тела #{number} (`{name}`) = {value}"))
    } else {
        Err(StepFailure(format!(
            "тела #{number} (`{name}`) нет в реестре"
        )))
    }
}

fn add_rank(host: &mut Host, name: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let before = game.debug_rank(name);
    let after = game.debug_add_rank(name);
    host.tick_frame();
    Ok(format!(
        "add_rank({name}): было {before:?}, стало {after:?}"
    ))
}

fn first_phrase_said(host: &mut Host, name: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    game.debug_mark_first_phrase_said(name);
    Ok(format!("первая фраза `{name}` отмечена сказанной"))
}

fn set_counter(host: &mut Host, name: &str, value: i32) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let before = game.debug_campaign_counter(name);
    if !game.debug_set_campaign_counter(name, value) {
        return Err(StepFailure(format!("счётчика `{name}` в кампании нет")));
    }
    host.tick_frame();
    Ok(format!("счётчик {name}: было {before:?}, стало {value}"))
}

fn set_config(host: &mut Host, key: &str, value: i32) -> StepResult {
    let before = kdgame::core::config::registry_int(key);
    kdgame::core::config::registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set_int(key, i64::from(value));
    host.tick_frame();
    Ok(format!("настройка {key}: было {before}, стало {value}"))
}

fn run_act(host: &mut Host, name: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    if !game.debug_run_campaign_act(name) {
        return Err(StepFailure(format!("акта `{name}` в кампании нет")));
    }
    host.tick_frame();
    Ok(format!("акт {name} поставлен в очередь"))
}

fn use_object(host: &mut Host, name: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    // Актёр — кто выделен (`debug_use_object` читает выделение), тот же порядок,
    // что у `sandbox hack`.
    if game.selected().is_none() {
        return Err(StepFailure(
            "никто не выделен -- перед `sandbox use_object` нужен `sandbox select <имя>`"
                .to_owned(),
        ));
    }
    let eaten = game.debug_use_object(name);
    host.tick_frame();
    if eaten {
        Ok(format!(
            "использование объекта `{name}` исполнено выделенным бойцом"
        ))
    } else {
        Err(StepFailure(format!(
            "использование `{name}` не состоялось (нет объекта на гексе / гейт -- \
             см. stderr)"
        )))
    }
}

/// Подъём первого предмета полки окна-хранилища. Актёр — названное
/// тело (не обязательно выделенное): рюкзак, куда падает вещь, и есть смысл
/// параметра.
fn take_from_box(host: &mut Host, name: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    let taken = game.debug_take_from_box(number);
    host.tick_frame();
    if taken {
        Ok(format!(
            "`{name}` забрал первый предмет полки окна-хранилища"
        ))
    } else {
        Err(StepFailure(
            "подъём не состоялся: полка пуста, окна нет, телу некуда класть или \
             ввод заперт -- см. stderr"
                .to_owned(),
        ))
    }
}

/// «забрать» с полки трупа предмет по подстроке описания. Актёр —
/// названное тело: его чтение полки и есть вход шва, деньги же пополняют
/// общий кошелёк отряда.
fn take_shelf(host: &mut Host, name: &str, what: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    let taken = game.debug_take_from_corpse_shelf(number, what);
    host.tick_frame();
    if taken {
        Ok(format!("`{name}` забрал с полки трупа предмет «{what}»"))
    } else {
        Err(StepFailure(
            "взятие не состоялось: полки трупа нет, предмета с таким описанием \
             на ней нет или ввод заперт -- см. stderr"
                .to_owned(),
        ))
    }
}

fn hack(host: &mut Host, target: &str) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, target)?;
    // Актёр — кто выделен (`debug_hack` читает выделение). Кладём его вплотную по ГЕКСАМ
    // (`debug_stand_beside`, волна sub_56DA70): позиция из `teleport_near` гейт близости
    // не проходит, а ходьба человека в headless не продвигается.
    let Some(actor) = game.selected() else {
        return Err(StepFailure(
            "никто не выделен -- перед `sandbox hack` нужен `sandbox select <имя>`".to_owned(),
        ));
    };
    if !game.debug_stand_beside(actor, number) {
        return Err(StepFailure(format!(
            "не вышло поставить #{actor} вплотную к #{number} (волна не дошла)"
        )));
    }
    let eaten = game.debug_hack(number);
    host.tick_frame();
    if eaten {
        Ok(format!(
            "взлом #{number} (`{target}`) исполнен телом #{actor} вплотную"
        ))
    } else {
        Err(StepFailure(format!(
            "взлом #{number} (`{target}`) не состоялся (гейты/бросок — см. stderr)"
        )))
    }
}

fn set_hp(host: &mut Host, name: &str, hp: i32) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    if game.debug_set_body_health(number, hp) {
        Ok(format!("живое HP тела #{number} (`{name}`) = {hp}"))
    } else {
        Err(StepFailure(format!(
            "у тела #{number} (`{name}`) нет пула здоровья (техника/торговец?)"
        )))
    }
}

fn rounds(host: &mut Host, name: &str, value: i32) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    if game.debug_set_rounds(number, value) {
        Ok(format!(
            "магазин ствола тела #{number} (`{name}`) = {value}"
        ))
    } else {
        Err(StepFailure(format!(
            "у тела #{number} (`{name}`) активный предмет — не ствол, или ствол \
             без магазина (шов счётчик не заводит)"
        )))
    }
}

/// Деньги В РЮКЗАК названного тела (порт-онли выдача): жертва
/// уносит их с собой, и смерть рассыпает их на землю рядом с трупом.
fn put_backpack(host: &mut Host, name: &str, money: i32) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let number = body_number(game, name)?;
    let put =
        game.debug_put_in_backpack(number, kdgame::logic::carried::Carried::Money(Some(money)));
    host.tick_frame();
    if put {
        Ok(format!("`{name}`: деньги({money}) в рюкзаке"))
    } else {
        Err(StepFailure(
            "рюкзак полон или тела нет -- деньги не положены".to_owned(),
        ))
    }
}

fn give_set(host: &mut Host, name: &str, to: Option<&str>) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let recipient = match to {
        Some(who) => match host_snapshot_number(game, who) {
            Some(number) => Some(game.body(number).sys_name.clone()),
            None => return Err(StepFailure(format!("адресат `{who}` не найден"))),
        },
        None => None,
    };
    let given = game.debug_give_set_to(name, recipient.as_deref());
    host.tick_frame();
    if given {
        Ok(format!(
            "набор `{name}` выдан ({})",
            match recipient.as_deref() {
                Some(who) => format!("рюкзак/кошелёк адресата `{who}`"),
                None => "телу игрока / кошельку".to_owned(),
            }
        ))
    } else {
        Err(StepFailure(format!(
            "набор `{name}` не выдан: имя не разрешилось в item_sets.txt или адресату некуда положить (см. stderr)"
        )))
    }
}

fn kill(host: &mut Host, victim: &str, killer: Option<&str>) -> StepResult {
    let game = game_mut_or(host, "sandbox живёт в игре")?;
    let victim_number = host_snapshot_number(game, victim)
        .ok_or_else(|| StepFailure(format!("жертва под `{victim}` не найдена")))?;
    let killer_number = match killer {
        None => None,
        Some(name) => match host_snapshot_number(game, name) {
            Some(number) => Some(number),
            None => return Err(StepFailure(format!("убийца под `{name}` не найден"))),
        },
    };
    game.debug_kill_body(victim_number, killer_number);
    Ok(format!(
        "тело #{victim_number} (`{victim}`) убито{}",
        killer_number
            .map(|number| format!(" телом #{number}"))
            .unwrap_or_default()
    ))
}
