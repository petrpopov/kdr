//! Реестр команд консоли и встроенные команды.
//!
//! Команда — имя, подсказка по вызову, справка и обработчик `fn(&mut GameScene, &[&str]) -> Reply`. Обработчик возвращает строки ответа или текст ошибки; печатью, историей и логом занимается [`GameScene::console_execute`].
use crate::core::config::{self, Setting};
use crate::level::scene::*;

/// Ответ команды: строки вывода или одно сообщение об ошибке.
pub(in crate::level::scene) type Reply = Result<Vec<String>, String>;

/// Обработчик команды: сцена и слова после имени.
pub(in crate::level::scene) type Handler = fn(&mut GameScene, &[&str]) -> Reply;

/// Строка реестра.
#[derive(Clone, Copy)]
pub(in crate::level::scene) struct Command {
    pub(in crate::level::scene) name: &'static str,
    /// Как вызывать: `give <набор|предмет>...`.
    pub(in crate::level::scene) usage: &'static str,
    /// Одна строка о том, что команда делает.
    pub(in crate::level::scene) help: &'static str,
    pub(in crate::level::scene) run: Handler,
}

/// Таблица команд консоли.
pub(in crate::level::scene) struct Registry {
    commands: Vec<Command>,
}

impl Registry {
    /// Пустой реестр.
    pub(in crate::level::scene) fn empty() -> Self {
        Self {
            commands: Vec::new(),
        }
    }

    /// Реестр со встроенными командами.
    pub(in crate::level::scene) fn builtin() -> Self {
        let mut registry = Self::empty();
        for command in BUILTIN {
            registry.register(*command);
        }
        registry
    }

    /// Добавить команду; одноимённая заменяется (так команду можно переопределить).
    pub(in crate::level::scene) fn register(&mut self, command: Command) {
        match self.commands.iter_mut().find(|c| c.name == command.name) {
            Some(slot) => *slot = command,
            None => self.commands.push(command),
        }
        self.commands.sort_by_key(|c| c.name);
    }

    pub(in crate::level::scene) fn find(&self, name: &str) -> Option<Command> {
        let lower = name.to_lowercase();
        self.commands.iter().find(|c| c.name == lower).copied()
    }

    /// Имена команд, начинающиеся с `prefix`, по алфавиту.
    pub(in crate::level::scene) fn names_with_prefix(&self, prefix: &str) -> Vec<&'static str> {
        let lower = prefix.to_lowercase();
        self.commands
            .iter()
            .map(|c| c.name)
            .filter(|name| name.starts_with(&lower))
            .collect()
    }

    pub(in crate::level::scene) fn all(&self) -> &[Command] {
        &self.commands
    }
}

/// Разбить строку на слова по пробелам; слово в двойных кавычках может содержать пробелы.
pub(in crate::level::scene) fn split_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    for ch in line.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(current);
    }
    words
}

const BUILTIN: &[Command] = &[
    Command {
        name: "help",
        usage: "help [команда]",
        help: "список команд или справка по одной",
        run: help,
    },
    Command {
        name: "clear",
        usage: "clear",
        help: "очистить вывод консоли",
        run: clear,
    },
    Command {
        name: "echo",
        usage: "echo <текст>",
        help: "напечатать текст",
        run: echo,
    },
    Command {
        name: "give",
        usage: "give <набор|предмет>... | give list [часть имени]",
        help: "выдать в рюкзак: набор из item_sets.txt (notebook, money500) или одиночный предмет (amc4); list показывает имена",
        run: give,
    },
    Command {
        name: "level",
        usage: "level",
        help: "имя уровня, фаза, число тел, выбранный боец",
        run: level,
    },
    Command {
        name: "pos",
        usage: "pos [номер тела]",
        help: "где стоит боец: гекс, координаты сетки, центр гекса",
        run: pos,
    },
    Command {
        name: "get",
        usage: "get <ключ>",
        help: "значение ключа system.cfg (с умолчанием)",
        run: get,
    },
    Command {
        name: "set",
        usage: "set <ключ> <значение>",
        help: "изменить числовой ключ system.cfg; действует сразу, в файл запишется при выходе",
        run: set,
    },
    Command {
        name: "find",
        usage: "find <часть имени>",
        help: "найти ключи system.cfg по части имени",
        run: find,
    },
    Command {
        name: "god",
        usage: "god [on|off]",
        help: "неуязвимость отряда (пули не опускают ниже 1 ОЗ); без аргумента переключает",
        run: god,
    },
    Command {
        name: "hp",
        usage: "hp",
        help: "здоровье живых бойцов отряда 999",
        run: hp,
    },
    Command {
        name: "mp",
        usage: "mp",
        help: "очки действия живых бойцов отряда 999 до конца хода",
        run: mp,
    },
    Command {
        name: "possess",
        usage: "possess [on|off]",
        help: "управлять любым бойцом; без аргумента переключает",
        run: possess,
    },
    Command {
        name: "inspector",
        usage: "inspector",
        help: "инспектор гекса под курсором вкл/выкл",
        run: inspector,
    },
];

fn help(scene: &mut GameScene, args: &[&str]) -> Reply {
    let registry = &scene.debug.console.registry;
    match args.first() {
        Some(name) => {
            let command = registry
                .find(name)
                .ok_or_else(|| format!("команды «{name}» нет"))?;
            Ok(vec![
                command.usage.to_owned(),
                format!("  {}", command.help),
            ])
        }
        None => {
            let mut lines =
                vec!["команды (help <команда> — подробнее; Tab дополняет имя):".to_owned()];
            for command in registry.all() {
                lines.push(format!("  {:<10} {}", command.name, command.help));
            }
            Ok(lines)
        }
    }
}

fn clear(scene: &mut GameScene, _args: &[&str]) -> Reply {
    scene.debug.console.lines.clear();
    scene.debug.console.scroll = 0;
    Ok(Vec::new())
}

fn echo(_scene: &mut GameScene, args: &[&str]) -> Reply {
    Ok(vec![args.join(" ")])
}

/// Сколько имён показывает `give list`.
const LIST_LIMIT: usize = 60;

fn give(scene: &mut GameScene, args: &[&str]) -> Reply {
    match args.first() {
        None => Err("give <набор|предмет>... ; give list [часть имени] покажет имена".to_owned()),
        Some(&"list") => give_list(scene, args.get(1).copied().unwrap_or("")),
        Some(_) => Ok(scene.cheat_give(args)),
    }
}

fn give_list(scene: &GameScene, filter: &str) -> Reply {
    let filter = filter.to_lowercase();
    let mut names: Vec<String> = match ItemSets::load(&scene.level.assets) {
        Ok(sets) => sets
            .iter()
            .map(|set| format!("{} (набор)", set.name))
            .collect(),
        Err(error) => return Err(format!("item_sets.txt не прочитан ({error})")),
    };
    let tables = &scene.level.item_tables;
    names.extend(tables.weapons.keys().cloned());
    names.extend(tables.ammunition.keys().cloned());
    names.extend(tables.armors.keys().cloned());
    names.extend(tables.equipment.keys().cloned());
    names.extend(tables.grenades.keys().cloned());
    names.retain(|name| name.to_lowercase().contains(&filter));
    names.sort();
    let total = names.len();
    let mut lines: Vec<String> = names
        .chunks(4)
        .take(LIST_LIMIT / 4)
        .map(|row| row.join("  "))
        .collect();
    if total > LIST_LIMIT {
        lines.push(format!(
            "... показано {LIST_LIMIT} из {total}; сузьте: give list <часть имени>"
        ));
    } else if total == 0 {
        lines.push("ничего не нашлось".to_owned());
    }
    Ok(lines)
}

fn level(scene: &mut GameScene, _args: &[&str]) -> Reply {
    let bodies = scene.body_numbers().count();
    let selected = scene
        .world
        .selected
        .and_then(|n| scene.try_body(n).map(|b| format!("#{n} {}", b.sys_name)))
        .unwrap_or_else(|| "никого".to_owned());
    Ok(vec![
        format!("уровень {}", scene.level.name),
        format!("фаза кампании {}", scene.level.campaign_phase.unwrap_or(0)),
        format!("тел в реестре {bodies}"),
        format!("выбран {selected}"),
    ])
}

fn pos(scene: &mut GameScene, args: &[&str]) -> Reply {
    let number = match args.first() {
        Some(word) => word
            .trim_start_matches('#')
            .parse::<usize>()
            .map_err(|_| format!("«{word}» — не номер тела"))?,
        None => scene
            .world
            .selected
            .or_else(|| scene.cheat_target())
            .ok_or_else(|| "некого показывать: никто не выбран".to_owned())?,
    };
    let body = scene
        .try_body(number)
        .ok_or_else(|| format!("тела #{number} нет"))?;
    let hex = body.hex;
    let mut lines = vec![format!(
        "#{number} {} (команда {}) гекс {hex}",
        body.sys_name, body.team
    )];
    if let Some(grid) = scene.world.sealed_grid.as_ref() {
        if let Some((x, y)) = grid.coords(hex) {
            lines.push(format!("сетка ({x},{y})"));
        }
        if let Some(cell) = grid.hexes.get(hex) {
            lines.push(format!(
                "центр ({:.2}, {:.2}, {:.2})",
                cell.center[0], cell.center[1], cell.center[2]
            ));
        }
    }
    Ok(lines)
}

/// Значение ключа в реестре процесса одной строкой; `None` — ключ неизвестен.
fn show_key(key: &str) -> Option<String> {
    let default = config::registered_default(key);
    config::with_registry(|registry| match default {
        Some(Setting::Int(default)) => Some(format!("{} (умолчание {default})", registry.int(key))),
        Some(Setting::Float(default)) => {
            Some(format!("{} (умолчание {default})", registry.float(key)))
        }
        Some(Setting::Str(default)) => Some(format!(
            "\"{}\" (умолчание \"{default}\")",
            registry.text(key)
        )),
        None => registry
            .get_str(key)
            .map(|value| format!("\"{value}\" (ключ не зарегистрирован)")),
    })
}

fn get(_scene: &mut GameScene, args: &[&str]) -> Reply {
    let [key] = args else {
        return Err("get <ключ>; поиск ключей: find <часть имени>".to_owned());
    };
    let value = show_key(key).ok_or_else(|| format!("ключа «{key}» нет (find <часть имени>)"))?;
    Ok(vec![format!("{key} = {value}")])
}

fn set(_scene: &mut GameScene, args: &[&str]) -> Reply {
    let [key, value] = args else {
        return Err("set <ключ> <значение>".to_owned());
    };
    let before = show_key(key).ok_or_else(|| format!("ключа «{key}» нет (find <часть имени>)"))?;
    let mut registry = config::registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match config::registered_default(key) {
        Some(Setting::Int(_)) => {
            let parsed = value
                .parse::<i64>()
                .map_err(|_| format!("«{value}» — не целое число"))?;
            registry.set_int(key, parsed);
        }
        Some(Setting::Float(_)) => {
            let parsed = value
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("«{value}» — не число"))?;
            registry.set_float(key, parsed);
        }
        _ => {
            return Err(format!(
                "{key}: строковые и незарегистрированные ключи консоль не меняет (правьте system.cfg)"
            ));
        }
    }
    drop(registry);
    let after = show_key(key).unwrap_or_default();
    Ok(vec![
        format!("{key} = {after}; было {before}"),
        "действует сразу; в system.cfg запишется при выходе из игры".to_owned(),
    ])
}

/// Сколько ключей показывает `find`.
const FIND_LIMIT: usize = 40;

fn find(_scene: &mut GameScene, args: &[&str]) -> Reply {
    let [part] = args else {
        return Err("find <часть имени>".to_owned());
    };
    let part = part.to_lowercase();
    let mut keys: Vec<&str> = config::DEFAULTS
        .iter()
        .chain(config::PORT_DEFAULTS)
        .map(|(key, _)| *key)
        .filter(|key| key.to_lowercase().contains(&part))
        .collect();
    keys.sort_unstable();
    if keys.is_empty() {
        return Ok(vec!["ничего не нашлось".to_owned()]);
    }
    let total = keys.len();
    let mut lines: Vec<String> = keys
        .into_iter()
        .take(FIND_LIMIT)
        .map(|key| format!("{key} = {}", show_key(key).unwrap_or_default()))
        .collect();
    if total > FIND_LIMIT {
        lines.push(format!(
            "... показано {FIND_LIMIT} из {total}; сузьте запрос"
        ));
    }
    Ok(lines)
}

/// `on`/`off`/пусто → новое состояние переключателя.
fn switch_arg(args: &[&str], current: bool) -> Result<bool, String> {
    match args {
        [] => Ok(!current),
        ["on" | "1"] => Ok(true),
        ["off" | "0"] => Ok(false),
        _ => Err("ожидалось on, off или пусто".to_owned()),
    }
}

fn god(scene: &mut GameScene, args: &[&str]) -> Reply {
    let current = scene.debug.god_teams.contains(squad::PLAYER_TEAM);
    let on = switch_arg(args, current)?;
    scene.debug_god_mode(Some(squad::PLAYER_TEAM), None, on);
    Ok(vec![format!(
        "god (отряд) = {}",
        if on {
            "ВКЛ -- урон пулями зажимается на 1 ОЗ"
        } else {
            "выкл"
        }
    )])
}

fn hp(scene: &mut GameScene, _args: &[&str]) -> Reply {
    let touched = scene.debug_cheat_squad_health(CHEAT_HP);
    Ok(vec![format!(
        "здоровье отряда = {CHEAT_HP} у {touched} бойца(ов) (до первой раны; мёртвые не тронуты)"
    )])
}

fn mp(scene: &mut GameScene, _args: &[&str]) -> Reply {
    let touched = scene.debug_cheat_squad_mp(CHEAT_MP);
    Ok(vec![format!(
        "очки действия = {CHEAT_MP} у {touched} бойца(ов) (до конца хода)"
    )])
}

fn possess(scene: &mut GameScene, args: &[&str]) -> Reply {
    let on = switch_arg(args, scene.debug.possess_any)?;
    scene.debug.possess_any = on;
    Ok(vec![format!(
        "possess = {}",
        if on { "ВКЛ" } else { "выкл" }
    )])
}

fn inspector(_scene: &mut GameScene, _args: &[&str]) -> Reply {
    let on = crate::core::dev_mode::toggle_inspector();
    Ok(vec![format!(
        "инспектор гекса = {}",
        if on { "ВКЛ" } else { "выкл" }
    )])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_split_on_spaces_and_keep_quoted_groups() {
        assert_eq!(
            split_words("give  notebook  amc4"),
            ["give", "notebook", "amc4"]
        );
        assert_eq!(split_words("echo \"a  b\" c"), ["echo", "a  b", "c"]);
        assert_eq!(split_words("echo \"\""), ["echo", ""]);
        assert!(split_words("   ").is_empty());
    }

    #[test]
    fn registry_finds_by_name_replaces_and_completes() {
        let mut registry = Registry::builtin();
        assert!(registry.find("HELP").is_some(), "имя без учёта регистра");
        assert!(registry.find("no_such").is_none());
        assert_eq!(registry.names_with_prefix("g"), ["get", "give", "god"]);
        let before = registry.all().len();
        registry.register(Command {
            name: "echo",
            usage: "echo",
            help: "заменённая",
            run: |_, _| Ok(vec![]),
        });
        assert_eq!(
            registry.all().len(),
            before,
            "одноимённая команда заменяет, а не дублирует"
        );
        assert_eq!(registry.find("echo").unwrap().help, "заменённая");
    }

    #[test]
    fn switch_argument_toggles_or_sets() {
        assert_eq!(switch_arg(&[], false), Ok(true));
        assert_eq!(switch_arg(&[], true), Ok(false));
        assert_eq!(switch_arg(&["on"], true), Ok(true));
        assert_eq!(switch_arg(&["off"], true), Ok(false));
        assert!(switch_arg(&["maybe"], true).is_err());
    }
}
