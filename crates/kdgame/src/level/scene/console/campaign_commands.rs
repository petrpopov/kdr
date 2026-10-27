//! Команды консоли про счётчики кампании: доверие, служба, престиж «Полицейских историй» и любой счётчик скрипта.
//!
//! Запись идёт тем же писателем, что акт скрипта (`counter_set` ≙ слот 11 `0x62BEF0`, с уведомлением триггеров): поставленная «служба» выше 25 тут же даёт доверие, как убийство в игре.
use super::commands::{Command, Reply};
use crate::level::scene::*;

pub(super) const COMMANDS: &[Command] = &[
    Command {
        name: "counter",
        usage: "counter <имя> [N|+N|-N]",
        help: "счётчик скрипта кампании: показать, поставить или сдвинуть (триггеры срабатывают, как от акта)",
        run: counter,
    },
    Command {
        name: "trust",
        usage: "trust [N|+N|-N]",
        help: "доверие Управления (счётчик trust, ВЗ): решает развилку бунта на hover",
        run: trust,
    },
    Command {
        name: "service",
        usage: "service [N|+N|-N]",
        help: "служба (счётчик police_state, ВЗ): больше 25 — +1 доверие и сброс до 10, ниже 0 — проигрыш",
        run: service,
    },
    Command {
        name: "rank",
        usage: "rank [N|+N|-N|list] [id]",
        help: "звание бойца (scripts/ranks.txt): показать, назначить номером или сдвинуть; list — все звания; без id — выбранный боец",
        run: rank,
    },
    Command {
        name: "prestige",
        usage: "prestige [N|+N|-N]",
        help: "престиж (счётчик rank, ВЗ): 10 очков — вызов к протокольному офицеру и новое звание",
        run: prestige,
    },
];

/// Значение счётчика кампании; `None` — нет кампании или счётчика.
pub(in crate::level::scene) fn campaign_counter(name: &str) -> Option<i32> {
    crate::logic::pol::runtime::peek(|campaign| campaign.counter(name)).flatten()
}

/// Показать (без аргумента) или записать счётчик `name`: `N` — поставить, `+N`/`-N` — сдвинуть.
fn change(scene: &mut GameScene, name: &str, args: &[&str], usage: &str) -> Reply {
    let Some(before) = campaign_counter(name) else {
        return Err(format!(
            "счётчика «{name}» в скриптах этой игры нет (он есть в «Власти Закона»)"
        ));
    };
    let value = match args {
        [] => return Ok(vec![format!("{name} = {before}")]),
        [word] => {
            // Знак впереди — сдвиг, без знака — новое значение.
            let relative = word.starts_with(['+', '-']);
            let number: i32 = word
                .parse()
                .map_err(|_| format!("«{word}» — не число; {usage}"))?;
            if relative {
                before.saturating_add(number)
            } else {
                number
            }
        }
        _ => return Err(usage.to_owned()),
    };
    let written = crate::logic::pol::runtime::with(&scene.level.assets, |campaign| {
        campaign.debug_set_counter(name, value)
    });
    if !written {
        return Err(format!("счётчик «{name}» не записан"));
    }
    let mut lines = vec![format!("{name}: {before} -> {value}")];
    if name == SERVICE && value < 0 {
        lines.push("служба ниже нуля — скрипт объявит проигрыш (police_state_main)".to_owned());
    }
    Ok(lines)
}

const TRUST: &str = "trust";
const SERVICE: &str = "police_state";
const PRESTIGE: &str = "rank";

fn counter(scene: &mut GameScene, args: &[&str]) -> Reply {
    let usage = "counter <имя> [N|+N|-N]";
    let [name, rest @ ..] = args else {
        return Err(usage.to_owned());
    };
    change(scene, name, rest, usage)
}

fn trust(scene: &mut GameScene, args: &[&str]) -> Reply {
    change(scene, TRUST, args, "trust [N|+N|-N]")
}

fn service(scene: &mut GameScene, args: &[&str]) -> Reply {
    change(scene, SERVICE, args, "service [N|+N|-N]")
}

fn prestige(scene: &mut GameScene, args: &[&str]) -> Reply {
    change(scene, PRESTIGE, args, "prestige [N|+N|-N]")
}

/// Звание бойца: показать, назначить или сдвинуть. Пишется то же поле, что меняет повышение `add_rank` (`sub_514510`), и оттуда же его берут лист персонажа, торговля и запись героя.
fn rank(scene: &mut GameScene, args: &[&str]) -> Reply {
    let usage = "rank [N|+N|-N|list] [id]";
    let Some(table) = scene.rank_table().cloned() else {
        return Err("у этой игры нет таблицы званий (scripts/ranks.txt)".to_owned());
    };
    let last = i32::try_from(table.len()).unwrap_or(i32::MAX) - 1;
    if args.first() == Some(&"list") {
        let mut lines = vec![format!("звания ({}):", table.len())];
        lines.extend((0..=last).map(|number| format!("  {number:>2}  {}", table.name(number))));
        return Ok(lines);
    }
    // Первое слово — значение, если похоже на число со знаком или без; иначе это id.
    let (value, who) = match args {
        [] => (None, None),
        [word]
            if word
                .trim_start_matches(['+', '-'])
                .bytes()
                .all(|b| b.is_ascii_digit()) =>
        {
            (Some(*word), None)
        }
        [who] => (None, Some(who)),
        [value, who] => (Some(*value), Some(who)),
        _ => return Err(usage.to_owned()),
    };
    let number = scene.target_or_default(who)?;
    let body = scene
        .try_body(number)
        .ok_or_else(|| GameScene::no_such_body(number))?;
    if body.section != crate::logic::spawn::Section::People {
        return Err(format!(
            "{}: звание есть только у людей",
            scene.body_id(number)
        ));
    }
    let before = body.rank;
    let Some(word) = value else {
        return Ok(vec![format!(
            "{}: звание {before} «{}» (из 0..{last}; rank list — все)",
            scene.body_id(number),
            table.name(before)
        )]);
    };
    let parsed: i32 = word
        .parse()
        .map_err(|_| format!("«{word}» — не число; {usage}"))?;
    let after = if word.starts_with(['+', '-']) {
        before.saturating_add(parsed)
    } else {
        parsed
    };
    if !(0..=last).contains(&after) {
        return Err(format!("звание должно быть от 0 до {last} (rank list)"));
    }
    scene
        .try_body_mut(number)
        .ok_or_else(|| GameScene::no_such_body(number))?
        .rank = after;
    Ok(vec![format!(
        "{}: звание {before} «{}» -> {after} «{}»",
        scene.body_id(number),
        table.name(before),
        table.name(after)
    )])
}

impl GameScene {
    /// Строки «Служба в полиции» для блока статистики (`P`): только если в скриптах игры есть счётчики `a_system.act` «Власти Закона» (`police_state`, `trust`, `state_temp`, `rank`). Пусто — у игры этого механизма нет.
    #[must_use]
    pub(in crate::level::scene) fn police_standing_lines(&self) -> Vec<String> {
        let (Some(service), Some(trust)) = (campaign_counter(SERVICE), campaign_counter(TRUST))
        else {
            return Vec::new();
        };
        let mut lines = vec![
            "Служба в полиции".to_owned(),
            format!("  Доверие: {trust}"),
            format!("  Служба: {service} / 26 до доверия (ниже 0 — провал)"),
        ];
        if let Some(steps) = campaign_counter("state_temp") {
            lines.push(format!("  До престижа: {steps} / 3 доверия"));
        }
        if let Some(prestige) = campaign_counter(PRESTIGE) {
            lines.push(format!("  Престиж: {prestige} / 10 до звания"));
        }
        if let Some(katy) = self.body_by_sys_name("player") {
            let rank = self.rank_name_of(katy);
            if !rank.is_empty() {
                lines.push(format!("  Звание: {rank}"));
            }
        }
        lines
    }
}
