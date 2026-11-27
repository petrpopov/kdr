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
        for command in BUILTIN
            .iter()
            .chain(super::npc_commands::COMMANDS)
            .chain(super::item_commands::COMMANDS)
            .chain(super::campaign_commands::COMMANDS)
            .chain(super::object_commands::COMMANDS)
        {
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

/// Команды, доступные без режима разработчика (достаточно разрешённой консоли): справка, чтение и перечни, показывающие то же, что игрок видит сам, и читы деньгами и свободной правкой листа (решение владельца 2026-10-18: «должно просто работать, если включена консоль»). Всё остальное, включая любую будущую команду, — читерское: оно меняет игру или показывает скрытое.
const SAFE_WITHOUT_DEVELOPER_MODE: &[&str] = &[
    "help",
    "about",
    "clear",
    "echo",
    "level",
    "map",
    "objects",
    "get",
    "find",
    "team",
    "npcs",
    "enemies",
    "factions",
    "guns",
    "ammo",
    "implants",
    "money_set",
    "money_add",
    "free_edit",
    "tuning",
];

/// Строка отказа читерской команды без режима разработчика.
pub(in crate::level::scene) const NEEDS_DEVELOPER_MODE: &str =
    "нужен режим разработчика (port.debug.enabled = 1 в system.cfg или окне настроек, вкладка «Отладка»)";

/// Команда меняет игру не как обычный игрок или показывает скрытое: без режима разработчика отказ.
pub(in crate::level::scene) fn needs_developer_mode(name: &str) -> bool {
    !SAFE_WITHOUT_DEVELOPER_MODE.contains(&name.to_lowercase().as_str())
}

const BUILTIN: &[Command] = &[
    Command {
        name: "help",
        usage: "help [команда]",
        help: "список команд или справка по одной",
        run: help,
    },
    Command {
        name: "about",
        usage: "about [github|releases]",
        help: "версия порта и ссылки на GitHub; github или releases открывает страницу в браузере",
        run: about,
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
        usage: "give <набор|предмет>... [to <id>] | give list [часть имени]",
        help: "выдать в рюкзак: набор из item_sets.txt (notebook, money500) или одиночный предмет (amc4); to <id> — кому; list показывает имена",
        run: give,
    },
    Command {
        name: "money_set",
        usage: "money_set <сумма>",
        help: "деньги отряда стали ровно столько (0 и больше); пишутся в сейв",
        run: money_set,
    },
    Command {
        name: "money_add",
        usage: "money_add <сумма>",
        help: "прибавить к деньгам отряда (можно с минусом, итог не ниже 0); пишутся в сейв",
        run: money_add,
    },
    Command {
        name: "level",
        usage: "level",
        help: "имя уровня, фаза, число тел, выбранный боец",
        run: level,
    },
    Command {
        name: "map",
        usage: "map",
        help: "имя текущей карты; при YOLO-надписи «Карта загружена» показывает её снова",
        run: map,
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
        help: "изменить числовой ключ system.cfg (нужен режим разработчика); ответ говорит, когда он подействует; в файл запишется при выходе",
        run: set,
    },
    Command {
        name: "find",
        usage: "find <часть имени>",
        help: "найти ключи system.cfg по части имени",
        run: find,
    },
    Command {
        name: "tuning",
        usage: "tuning [dump|reload]",
        help: "параметры порта kdrport_tuning.toml: без аргумента — отличия от умолчаний; dump — записать шаблон со всеми параметрами в папку пользователя; reload — перечитать файл",
        run: tuning,
    },
    Command {
        name: "god",
        usage: "god [on|off]",
        help: "неуязвимость отряда (пули не опускают ниже 1 ОЗ); без аргумента переключает",
        run: god,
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

/// Параметры порта ([`crate::core::tuning`]): показать отличия, записать шаблон, перечитать файл.
fn tuning(_scene: &mut GameScene, args: &[&str]) -> Reply {
    tuning_reply(args)
}

fn tuning_reply(args: &[&str]) -> Reply {
    use crate::core::tuning as tune;
    match args.first().map(|arg| arg.to_lowercase()).as_deref() {
        None | Some("show") => {
            let path = tune::file_path().map_or_else(
                || "папка пользователя не найдена".to_owned(),
                |path| path.display().to_string(),
            );
            let differences = tune::differences(tune::tuning());
            let mut lines = vec![format!("файл: {path}")];
            if differences.is_empty() {
                lines.push("все параметры по умолчанию".to_owned());
            } else {
                lines.extend(differences.into_iter().map(|line| format!("  {line}")));
            }
            Ok(lines)
        }
        Some("dump") => {
            let dir = options::port_config::dir()
                .ok_or_else(|| "папка пользователя не найдена".to_owned())?;
            let path = tune::dump_into(&dir, tune::tuning())
                .map_err(|error| format!("шаблон не записан: {error}"))?;
            let mut lines = vec![format!("шаблон записан: {}", path.display())];
            if path.file_name().and_then(|name| name.to_str()) != Some(tune::FILE_NAME) {
                lines.push(format!(
                    "{} уже есть и не тронут; рядом — умолчания",
                    tune::FILE_NAME
                ));
            }
            Ok(lines)
        }
        Some("reload") => Ok(tune::reload()),
        Some(other) => Err(format!("tuning: «{other}» — нужно dump или reload")),
    }
}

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
                lines.push(format!("  {:<13} {}", command.name, command.help));
            }
            Ok(lines)
        }
    }
}

/// Версия и ссылки порта ({ОТСТ добавка порта}); с аргументом открывает страницу в браузере.
fn about(_scene: &mut GameScene, args: &[&str]) -> Reply {
    about_reply(args)
}

fn about_reply(args: &[&str]) -> Reply {
    let mut lines: Vec<String> = options::links::about_text()
        .lines()
        .map(str::to_owned)
        .collect();
    let url = match args.first().map(|arg| arg.to_lowercase()).as_deref() {
        None => return Ok(lines),
        Some("github") => options::links::GITHUB_URL,
        Some("releases") => options::links::RELEASES_URL,
        Some(other) => return Err(format!("about: «{other}» — нужно github или releases")),
    };
    crate::core::browser::open_url(url)?;
    lines.push(format!("открыто в браузере: {url}"));
    Ok(lines)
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
        Some(_) => {
            // Хвост `to <id>` называет получателя; без него — выбранный боец или первый живой отряда.
            let (names, target) = match args {
                [names @ .., "to", who] => (names, Some(scene.resolve_body(who)?)),
                _ => (args, None),
            };
            if names.is_empty() {
                return Err("give <набор|предмет>... [to <id>]".to_owned());
            }
            let target = target.or_else(|| {
                scene
                    .world
                    .selected
                    .filter(|&number| scene.try_body(number).is_some())
            });
            Ok(scene.cheat_give(target, names))
        }
    }
}

/// Число суммы денег; без числа — подсказка с текущей суммой.
fn money_arg(scene: &GameScene, args: &[&str], usage: &str) -> Result<i64, String> {
    let [value] = args else {
        return Err(format!(
            "{usage}; сейчас у отряда {}",
            scene.trade.purse.amount()
        ));
    };
    value
        .parse::<i64>()
        .map_err(|_| format!("«{value}» — не целое число"))
}

/// Строка ответа денежной команды: новая сумма и прежняя.
fn money_reply((before, after): (i32, i32)) -> Reply {
    Ok(vec![format!("деньги отряда: {after} (было {before})")])
}

fn money_set(scene: &mut GameScene, args: &[&str]) -> Reply {
    let amount = money_arg(scene, args, "money_set <сумма>")?;
    if amount < 0 {
        return Err("сумма не может быть меньше 0; убавить — money_add -N".to_owned());
    }
    money_reply(scene.cheat_set_money(amount)?)
}

fn money_add(scene: &mut GameScene, args: &[&str]) -> Reply {
    let amount = money_arg(scene, args, "money_add <сумма>")?;
    let current = i64::from(scene.trade.purse.amount());
    money_reply(scene.cheat_set_money(current.saturating_add(amount))?)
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

fn map(scene: &mut GameScene, _args: &[&str]) -> Reply {
    let mut lines = vec![format!(
        "карта «{}» ({})",
        scene.map_title(),
        scene.level.name
    )];
    if crate::level::scene::tactical::yolo_on(config::YOLO_MAP_BANNER_KEY) {
        scene.ui.map_banner.replay();
        lines.push("надпись показана снова".to_owned());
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
        format!(
            "{}; в system.cfg запишется при выходе из игры",
            when_applied(key)
        ),
    ])
}

/// Когда правка ключа реестра доходит до игры: консольная `set` отвечает честно, а не «сразу» про всё.
/// Гамма, громкости и музыкальные темы подхватываются раз в кадр ([`crate::shell::live_settings`], `GameScene::refresh_live_settings`).
fn when_applied(key: &str) -> &'static str {
    // Сроки живут в справке каталога (`docs/wiki/`): одно место на консоль и на документ.
    options::help_data::help(key).map_or("действует сразу", |help| {
        help.apply.console_text()
    })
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
pub(super) fn switch_arg(args: &[&str], current: bool) -> Result<bool, String> {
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
            "ВКЛ -- отряд и его техника не погибают ни от какого урона (ОЗ не ниже 1)"
        } else {
            "выкл"
        }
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
    fn console_wiki_matches_the_command_registry() {
        let wiki = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/wiki/console.md"
        ));
        let mut rows: std::collections::BTreeMap<&str, (&str, &str)> =
            std::collections::BTreeMap::new();
        for line in wiki.lines() {
            let Some(row) = line.strip_prefix("| <a id=\"cmd-") else {
                continue;
            };
            let (name, columns) = row.split_once("\"></a>").expect("command anchor");
            let mut columns = columns.trim_end_matches(" |").split(" | ");
            let syntax = columns.next().expect("command syntax").trim_matches('`');
            let description = columns.next().expect("command description");
            assert!(!description.is_empty(), "{name}");
            let developer_only = columns.next().expect("developer mode column");
            assert!(columns.next().is_none(), "{name}: extra column");
            assert!(
                rows.insert(name, (syntax, developer_only)).is_none(),
                "{name}: duplicate row"
            );
        }

        for command in Registry::builtin().all() {
            let (syntax, developer_only) = rows.remove(command.name).unwrap_or_else(|| {
                panic!("{}: no entry in docs/wiki/console.md", command.name);
            });
            assert_eq!(
                syntax.replace("\\|", "|"),
                command.usage,
                "{}",
                command.name
            );
            assert_eq!(
                developer_only,
                if needs_developer_mode(command.name) {
                    "Да"
                } else {
                    "Нет"
                },
                "{}",
                command.name
            );
        }
        assert!(rows.is_empty(), "unknown commands: {:?}", rows.keys());
    }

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

    /// `tuning` без аргумента показывает отличия (в тестах их нет), чужое слово — отказ; команда доступна без режима разработчика. `dump`/`reload` не зовём: они трогают папку пользователя.
    #[test]
    fn tuning_shows_defaults_and_rejects_unknown_words() {
        let lines = tuning_reply(&[]).expect("показ параметров");
        assert_eq!(
            lines.last().map(String::as_str),
            Some("все параметры по умолчанию")
        );
        assert!(tuning_reply(&["bogus"]).is_err());
        assert!(!needs_developer_mode("tuning"));
        assert!(Registry::builtin().find("tuning").is_some());
    }

    #[test]
    fn registry_finds_by_name_replaces_and_completes() {
        let mut registry = Registry::builtin();
        assert!(registry.find("HELP").is_some(), "имя без учёта регистра");
        assert!(registry.find("no_such").is_none());
        // Дополнение по началу имени: все и только команды на «g», по алфавиту.
        let completed = registry.names_with_prefix("g");
        assert!(completed.contains(&"give"), "{completed:?}");
        assert!(
            completed.iter().all(|name| name.starts_with('g')),
            "{completed:?}"
        );
        assert!(
            completed.windows(2).all(|pair| pair[0] < pair[1]),
            "{completed:?}"
        );
        assert_eq!(
            completed.len(),
            registry
                .all()
                .iter()
                .filter(|command| command.name.starts_with('g'))
                .count(),
            "{completed:?}"
        );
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

    /// `about` печатает версию и ссылки и работает без режима разработчика; `about github`/`releases` открывает страницу, неизвестное слово — отказ без браузера.
    #[test]
    fn about_prints_links_and_opens_the_named_page() {
        assert!(!needs_developer_mode("about"));
        let _ = crate::core::browser::take_opened();
        let lines = about_reply(&[]).unwrap();
        assert!(lines[0].contains(options::links::VERSION));
        assert!(lines.iter().any(|l| l.contains(options::links::GITHUB_URL)));
        assert!(crate::core::browser::take_opened().is_empty());
        about_reply(&["GitHub"]).unwrap();
        about_reply(&["releases"]).unwrap();
        assert_eq!(
            crate::core::browser::take_opened(),
            [options::links::GITHUB_URL, options::links::RELEASES_URL]
        );
        assert!(about_reply(&["nope"]).is_err());
        assert!(crate::core::browser::take_opened().is_empty());
    }

    #[test]
    fn only_reading_commands_are_safe_without_developer_mode() {
        let registry = Registry::builtin();
        for name in [
            "help",
            "get",
            "find",
            "team",
            "guns",
            "factions",
            "HELP",
            "money_set",
            "money_add",
            "free_edit",
        ] {
            assert!(!needs_developer_mode(name), "{name}");
        }
        for name in [
            "god",
            "look",
            "possess",
            "give",
            "give_gun",
            "set",
            "heal",
            "kill",
            "kill_all_enemies",
            "life",
            "ap",
            "peace",
            "war",
            "set_stat",
            "all_npcs",
            "pos",
            "stats",
            "inspector",
            "никогда_не_слышали",
        ] {
            assert!(needs_developer_mode(name), "{name}");
        }
        // Каждая безопасная команда существует: опечатка в списке молча отказала бы справке.
        for name in SAFE_WITHOUT_DEVELOPER_MODE {
            assert!(registry.find(name).is_some(), "{name}");
        }
    }

    /// Ключи делятся по сроку действия: сразу, со следующей карты, после перезапуска, только в новой игре — у каждого срока свой ответ.
    #[test]
    fn set_tells_when_a_key_takes_effect() {
        let now = when_applied("system.video.gamma");
        assert_eq!(when_applied("game.sound.musicvol"), now);
        assert_eq!(when_applied("system.sound.themes"), now);
        let answers = [
            now,
            when_applied("game.animaquality"),
            when_applied("port.window.mode"),
            when_applied("game.type"),
        ];
        for (i, a) in answers.iter().enumerate() {
            for b in &answers[i + 1..] {
                assert_ne!(a, b, "сроки различаются: {answers:?}");
            }
        }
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
