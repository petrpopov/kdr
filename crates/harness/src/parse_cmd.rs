//! Разбор команд сценария: первое слово строки выбирает функцию, по одной на команду.
use crate::parse_cond::{parse_cond, parse_number, parse_timeout_flag};
use crate::scenario::{parse_key, Cmd, SandboxCmd};
use crate::syntax::SyntaxError;

type Parsed<T> = Result<T, SyntaxError>;

/// Разобрать одну строку-команду (уже разбитую на токены).
pub(crate) fn parse_line(tokens: &[String]) -> Parsed<Cmd> {
    let head = tokens
        .first()
        .ok_or(SyntaxError::Expected("пустая команда"))?;
    let rest = &tokens[1..];
    match head.as_str() {
        "launch" => Ok(Cmd::Launch(rest.to_vec())),
        "click" => parse_click(rest),
        "press" => parse_press(rest),
        "wheel" => Ok(Cmd::Wheel(parse_number(rest.first())?)),
        "hover" => parse_hover(rest),
        "wait" => parse_wait(rest),
        "expect" => {
            let (cond, _used) = parse_cond(rest)?;
            Ok(Cmd::Expect(cond))
        }
        "set_speed" => parse_set_speed(rest),
        "sandbox" => parse_sandbox(rest).map(Cmd::Sandbox),
        "end_turn" => Ok(Cmd::EndTurn),
        "dump" => parse_dump(rest),
        "screenshot" => Ok(Cmd::Screenshot(rest.join(" "))),
        "skip_film" => Ok(Cmd::SkipFilm),
        other => Err(SyntaxError::UnknownCommand(other.to_owned())),
    }
}

/// Обязательный строковый аргумент `index` или подсказка `usage`.
fn arg(args: &[String], index: usize, usage: &'static str) -> Parsed<String> {
    args.get(index).cloned().ok_or(SyntaxError::Expected(usage))
}

fn parse_click(rest: &[String]) -> Parsed<Cmd> {
    let (kind, args) = rest
        .split_first()
        .ok_or(SyntaxError::Expected("click жду вид и адрес"))?;
    match kind.as_str() {
        "ui" => Ok(Cmd::ClickUi(args.join(" "))),
        "world" => Ok(Cmd::ClickWorld(parse_number(args.first())?)),
        "icon" => Ok(Cmd::ClickIcon(parse_number(args.first())?)),
        "screen" => Ok(Cmd::ClickScreen(
            parse_number(args.first())?,
            parse_number(args.get(1))?,
        )),
        "body" => Ok(Cmd::ClickBody {
            name: arg(args, 0, "click body жду имя тела")?,
            alt: args.get(1).map(String::as_str) == Some("alt"),
        }),
        "object" => Ok(Cmd::ClickObject(arg(
            args,
            0,
            "click object жду имя объекта",
        )?)),
        other => Err(SyntaxError::UnknownClick(other.to_owned())),
    }
}

fn parse_press(rest: &[String]) -> Parsed<Cmd> {
    let code = parse_key(
        rest.first()
            .ok_or(SyntaxError::Expected("press жду клавишу"))?,
    )?;
    match rest.get(1).map(String::as_str) {
        None => Ok(Cmd::Press(code)),
        Some("down") => Ok(Cmd::KeyHold {
            code,
            pressed: true,
        }),
        Some("up") => Ok(Cmd::KeyHold {
            code,
            pressed: false,
        }),
        Some(other) => Err(SyntaxError::PressSuffix {
            code,
            other: other.to_owned(),
        }),
    }
}

fn parse_hover(rest: &[String]) -> Parsed<Cmd> {
    let (kind, args) = rest
        .split_first()
        .ok_or(SyntaxError::Expected("hover жду вид и адрес"))?;
    match kind.as_str() {
        "world" => Ok(Cmd::HoverWorld(parse_number(args.first())?)),
        "body" => Ok(Cmd::HoverBody(arg(args, 0, "hover body жду имя")?)),
        other => Err(SyntaxError::HoverKind(other.to_owned())),
    }
}

fn parse_wait(rest: &[String]) -> Parsed<Cmd> {
    // `wait <n> ticks` -- число идёт ПЕРВЫМ (постфиксная форма спеки).
    if rest
        .first()
        .map(String::as_str)
        .is_some_and(|t| t.parse::<u32>().is_ok())
        && rest.get(1).map(String::as_str) == Some("ticks")
    {
        return Ok(Cmd::WaitTicks(parse_number(rest.first())?));
    }
    let (kind, args) = rest
        .split_first()
        .ok_or(SyntaxError::Expected("wait жду вид ожидания"))?;
    match kind.as_str() {
        "ticks" => Ok(Cmd::WaitTicks(parse_number(args.first())?)),
        "screen" => {
            let timeout = parse_timeout_flag(args.get(1..))?;
            Ok(Cmd::WaitScreen {
                name: arg(args, 0, "wait screen жду имя")?,
                timeout,
            })
        }
        "until" => {
            let (cond, used) = parse_cond(args)?;
            let timeout = parse_timeout_flag(args.get(used..))?;
            Ok(Cmd::WaitUntil { cond, timeout })
        }
        other => Err(SyntaxError::UnknownWait(other.to_owned())),
    }
}

fn parse_set_speed(rest: &[String]) -> Parsed<Cmd> {
    let n: u32 = parse_number(rest.first())?;
    if n == 0 {
        return Err(SyntaxError::Expected(
            "скорость — целое >= 1 (1 = проверять каждый тик)",
        ));
    }
    Ok(Cmd::SetSpeed(n))
}

fn parse_dump(rest: &[String]) -> Parsed<Cmd> {
    let (kind, args) = rest
        .split_first()
        .ok_or(SyntaxError::Expected("dump жду что печатать"))?;
    match kind.as_str() {
        "bodies" => Ok(Cmd::DumpBodies),
        "cursor" => Ok(Cmd::DumpCursor),
        "objects" => Ok(Cmd::DumpObjects),
        "trade" => Ok(Cmd::DumpTrade),
        // Зоны выхода текущей карты — слот 1..=8 и его гексы.
        "exits" => Ok(Cmd::DumpExits),
        // п.4 аудита 28.09: слои тактических меток текущего кадра — сколько
        // гексов несёт каждый (path/front/joint/land), до GPU.
        "layers" => Ok(Cmd::DumpLayers),
        "trace" => {
            if args.first().map(String::as_str) != Some("tail") {
                return Err(SyntaxError::Expected("dump trace ожидает `tail <n>`"));
            }
            Ok(Cmd::DumpTrace(parse_number(args.get(1))?))
        }
        other => Err(SyntaxError::UnknownDump(other.to_owned())),
    }
}

fn parse_on_off(text: Option<&String>) -> Parsed<bool> {
    match text.map(String::as_str) {
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        _ => Err(SyntaxError::Expected("жду on|off")),
    }
}

/// `sandbox <вид> …`: простые команды разбираются здесь, остальные — в
/// [`parse_sandbox_actions`].
fn parse_sandbox(rest: &[String]) -> Parsed<SandboxCmd> {
    let (kind, args) = rest
        .split_first()
        .ok_or(SyntaxError::Expected("sandbox жду команду"))?;
    Ok(match kind.as_str() {
        "god" => SandboxCmd::God {
            who: arg(args, 0, "god жду имя|team")?,
            on: parse_on_off(args.get(1))?,
        },
        "teleport" => SandboxCmd::Teleport {
            name: arg(args, 0, "teleport жду имя")?,
            hex: parse_number(args.get(1))?,
        },
        "teleport_near" => SandboxCmd::TeleportNear {
            name: arg(args, 0, "teleport_near жду имя")?,
            other: arg(args, 1, "teleport_near жду `рядом с кем`")?,
        },
        "spawn" => SandboxCmd::Spawn {
            sys: arg(args, 0, "spawn жду sys_name")?,
            hex: parse_number(args.get(1))?,
        },
        "relation" => SandboxCmd::Relation {
            a: arg(args, 0, "relation жду a")?,
            b: arg(args, 1, "relation жду b")?,
            relation: arg(args, 2, "relation жду friend|enemy|neutral")?,
        },
        // `sandbox mp <n> [имя]`: без имени -- всему отряду (как раньше),
        // с именем -- конкретному телу.
        "mp" => SandboxCmd::Mp {
            mp: parse_number(args.first())?,
            name: args.get(1).cloned(),
        },
        "freeze_ai" => SandboxCmd::FreezeAi(parse_on_off(args.first())?),
        "select" => SandboxCmd::Select(arg(args, 0, "select жду имя")?),
        "arm" => SandboxCmd::Arm {
            name: arg(args, 0, "arm жду <имя> <граната>")?,
            grenade: arg(args, 1, "arm жду <имя> <граната>")?,
        },
        "camera_to" => SandboxCmd::CameraTo(parse_number(args.first())?),
        "use_body" => SandboxCmd::UseBody(arg(args, 0, "use_body жду имя")?),
        "hack" => SandboxCmd::Hack {
            target: arg(args, 0, "hack жду <цель>")?,
        },
        "give_set" => SandboxCmd::GiveSet {
            name: arg(args, 0, "give_set жду <набор>")?,
            to: args.get(1).cloned(),
        },
        "wisdom" => SandboxCmd::Wisdom {
            name: arg(args, 0, "wisdom жду <имя>")?,
            value: parse_number(args.get(1))?,
        },
        "add_rank" => SandboxCmd::AddRank(arg(args, 0, "add_rank жду <имя>")?),
        "first_phrase_said" => {
            SandboxCmd::FirstPhraseSaid(arg(args, 0, "first_phrase_said жду <имя>")?)
        }
        "counter" => SandboxCmd::Counter {
            name: arg(args, 0, "counter жду <имя> <n>")?,
            value: parse_number(args.get(1))?,
        },
        "config" => SandboxCmd::Config {
            key: arg(args, 0, "config жду <ключ> <n>")?,
            value: parse_number(args.get(1))?,
        },
        "act" => SandboxCmd::Act(arg(args, 0, "act жду <имя акта>")?),
        "use_object" => SandboxCmd::UseObject(arg(args, 0, "use_object жду <имя объекта>")?),
        "open_trade" => SandboxCmd::OpenTrade,
        "open_trade_with" => SandboxCmd::OpenTradeWith(arg(args, 0, "open_trade_with жду имя")?),
        "seam_click" => {
            SandboxCmd::SeamClick(parse_number(args.first())?, parse_number(args.get(1))?)
        }
        "board" => SandboxCmd::Board {
            passenger: arg(args, 0, "board жду <пассажир>")?,
            carrier: arg(args, 1, "board жду <носитель>")?,
        },
        "unboard" => SandboxCmd::Unboard {
            passenger: arg(args, 0, "unboard жду <пассажир>")?,
        },
        "teleport_exit" => SandboxCmd::TeleportExit {
            name: arg(args, 0, "teleport_exit жду <имя>")?,
            slot: match args.get(1) {
                Some(slot) => Some(parse_number(Some(slot))?),
                None => None,
            },
        },
        "team" => SandboxCmd::Team {
            name: arg(args, 0, "team жду <имя>")?,
            team: arg(args, 1, "team жду <player|enemy|civilian>")?,
        },
        "hp" => SandboxCmd::Hp {
            name: arg(args, 0, "hp жду <имя>")?,
            hp: parse_number(args.get(1))?,
        },
        other => return parse_sandbox_actions(other, args),
    })
}

/// Остальные `sandbox`-команды: полки, рюкзак, гибель, смотритель.
fn parse_sandbox_actions(kind: &str, args: &[String]) -> Parsed<SandboxCmd> {
    Ok(match kind {
        "take_from_box" => {
            SandboxCmd::TakeFromBox(arg(args, 0, "take_from_box жду <имя тела: кто забирает>")?)
        }
        // `sandbox take_shelf <имя> <подстрока>` — взять со полки трупа.
        "take_shelf" => SandboxCmd::TakeShelf {
            name: arg(args, 0, "take_shelf жду <имя тела>")?,
            what: arg(args, 1, "take_shelf жду <подстрока описания предмета>")?,
        },
        // `sandbox put_backpack <имя> money<N>` — деньги в рюкзак тела.
        "put_backpack" => {
            let name = arg(args, 0, "put_backpack жду <имя тела>")?;
            let money = args
                .get(1)
                .and_then(|token| token.strip_prefix("money"))
                .and_then(|digits| digits.parse::<i32>().ok())
                .ok_or(SyntaxError::Expected(
                    "put_backpack жду вторым токеном `money<N>`",
                ))?;
            SandboxCmd::PutBackpack { name, money }
        }
        // `sandbox pick_ground <имя>` — клавиша `Z`, подъём с пола гекса.
        "pick_ground" => SandboxCmd::PickGround(arg(args, 0, "pick_ground жду <имя>")?),
        // `sandbox rounds <имя> <n>` — счётчик магазина активного ствола
        // (`debug_set_rounds` ≙ `sub_5BA990`: меняется счётчик, «обойма — предмет»
        // жива). Воспроизводит «кончились патроны» (n.log:745-752).
        "rounds" => SandboxCmd::Rounds {
            name: arg(args, 0, "rounds жду <имя>")?,
            value: parse_number(args.get(1))?,
        },
        "face" => {
            if args.len() != 3 || args[1].as_str() != "toward" {
                return Err(SyntaxError::Expected("face жду <имя> toward <цель>"));
            }
            SandboxCmd::Face {
                name: args[0].clone(),
                toward: args[2].clone(),
            }
        }
        "kill" => SandboxCmd::Kill {
            victim: arg(args, 0, "kill жду <жертва>")?,
            killer: args.get(1).cloned(),
        },
        // Диагностика п.2 аудита 28.09: покадровый смотритель ОЗ + занавеса.
        "watch" => {
            if args.len() == 1 && args[0] == "off" {
                return Ok(SandboxCmd::Watch { names: Vec::new() });
            }
            if args.is_empty() {
                return Err(SyntaxError::Expected("watch жду <имя> [имя>…] или `off`"));
            }
            SandboxCmd::Watch {
                names: args.to_vec(),
            }
        }
        other => return Err(SyntaxError::UnknownSandbox(other.to_owned())),
    })
}
