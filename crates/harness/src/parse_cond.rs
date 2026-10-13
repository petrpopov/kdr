//! Разбор условий `expect`/`wait until`: первое слово выбирает функцию, по одной на вид
//! условия. Каждая возвращает условие и число съеденных токенов.
use crate::scenario::{BodyFilter, BodyPred, Cmp, Cond, HeldWant, DEFAULT_TIMEOUT_TICKS};
use crate::syntax::SyntaxError;
use std::str::FromStr;

type Parsed<T> = Result<T, SyntaxError>;
/// Условие и сколько токенов оно съело.
type ParsedCond = Parsed<(Cond, usize)>;

const NO_OPERATOR: SyntaxError = SyntaxError::Expected("жду оператор >=|<=|>|<|==|!=");

/// Число из токена: нет токена — «жду число», не число — «`x` — не число».
pub(crate) fn parse_number<T: FromStr>(text: Option<&String>) -> Parsed<T> {
    let text = text.ok_or(SyntaxError::Expected("жду число"))?;
    text.parse::<T>()
        .map_err(|_| SyntaxError::NotANumber(text.clone()))
}

/// `timeout <n>` в хвосте или умолчание.
pub(crate) fn parse_timeout_flag(tail: Option<&[String]>) -> Parsed<u32> {
    match tail {
        None | Some([]) => Ok(DEFAULT_TIMEOUT_TICKS),
        Some([flag, value]) if flag == "timeout" => value
            .parse::<u32>()
            .map_err(|_| SyntaxError::NotANumber(value.clone())),
        Some(other) => Err(SyntaxError::TrailingTokens(other.to_vec())),
    }
}

/// Разобрать условие; вернуть его и сколько токенов съедено.
pub(crate) fn parse_cond(tokens: &[String]) -> ParsedCond {
    let head = tokens
        .first()
        .ok_or(SyntaxError::Expected("пустое условие"))?;
    match head.as_str() {
        "screen" => parse_screen(tokens),
        "bodies" => parse_bodies_cond(tokens),
        "trace" => parse_trace_has(tokens),
        "hp" => parse_hp(tokens),
        "helper" => {
            let name = tokens
                .get(1)
                .ok_or(SyntaxError::Expected("жду `helper <имя>|none`"))?;
            Ok((Cond::Helper(name.clone()), 2))
        }
        "camera" => parse_camera(tokens),
        "selected" => {
            let name = word(tokens, 1, "жду `selected <имя>`")?;
            Ok((Cond::Selected { name }, 2))
        }
        "trade" => {
            // `trade` или `trade partner~<подстрока>` — тем же стилем, что `trace has actor~X`.
            let partner = optional_tilde(
                tokens,
                "partner~",
                "жду `trade` или `trade partner~<подстрока>`",
            )?;
            let consumed = 1 + usize::from(partner.is_some());
            Ok((Cond::Trade { partner }, consumed))
        }
        "say" => {
            // `say` или `say line~<префикс>` — тем же стилем, что `trade partner~<подстрока>`.
            let line = optional_tilde(tokens, "line~", "жду `say` или `say line~<префикс>`")?;
            let consumed = 1 + usize::from(line.is_some());
            Ok((Cond::Say { line }, consumed))
        }
        // `<вид> <подстрока> count<CMP><n>`.
        "ground" | "box" | "shelf" | "picture" | "scatter" => parse_listing_cond(tokens, head),
        // `cursor kind <Вид>` — какой вид курсора рисует кадр (`Normal`, `CanUse`, `CanMove`…).
        "cursor" if tokens.get(1).map(String::as_str) == Some("kind") => {
            let kind = word(tokens, 2, "жду `cursor kind <вид>`")?;
            Ok((Cond::CursorKind(kind), 3))
        }
        // `cursor nohint` — ни одной строки подсказки под курсором.
        "cursor" if tokens.get(1).map(String::as_str) == Some("nohint") => {
            Ok((Cond::CursorNoHint, 2))
        }
        "cursor" => {
            let hint = optional_tilde(tokens, "hint~", "жду `cursor hint~<подстрока>`")?
                .ok_or(SyntaxError::Expected("жду `cursor hint~<подстрока>`"))?;
            Ok((Cond::CursorHint(hint), 2))
        }
        "message" => {
            let value = word(tokens, 1, "message жду подстроку")?;
            Ok((Cond::Message(value), 2))
        }
        // `rounds <имя> <cmp> <n>` — счётчик магазина активного ствола.
        "rounds" => parse_rounds(tokens),
        // `grid on|off` — слой-замена конусов обзора клавиши L.
        "grid" => match tokens.get(1).map(String::as_str) {
            Some("on") => Ok((Cond::Grid(true), 2)),
            Some("off") => Ok((Cond::Grid(false), 2)),
            _ => Err(SyntaxError::Expected("жду `grid on` или `grid off`")),
        },
        // `held` / `held no` / `held <подстрока>` — курсор drag&drop.
        "held" => match tokens.get(1).map(String::as_str) {
            None => Ok((Cond::Held(HeldWant::Something), 1)),
            Some("no") => Ok((Cond::Held(HeldWant::Empty), 2)),
            Some(substring) => Ok((Cond::Held(HeldWant::Contains(substring.to_owned())), 2)),
        },
        "turn" => {
            let side = word(tokens, 1, "turn жду со стороной")?;
            Ok((Cond::Turn(side), 2))
        }
        "level" => {
            let name = word(tokens, 1, "level жду с именем карты")?;
            Ok((Cond::Level(name), 2))
        }
        "exit_question" => parse_question(tokens, "exit_question", false, |raised| {
            Cond::ExitQuestion { raised }
        }),
        "bring_question" => parse_question(tokens, "bring_question", true, |raised| {
            Cond::BringQuestion { raised }
        }),
        "recruit_question" => parse_question(tokens, "recruit_question", true, |raised| {
            Cond::RecruitQuestion { raised }
        }),
        "script_holds" => parse_question(tokens, "script_holds", true, |raised| {
            Cond::ScriptHolds { raised }
        }),
        "door" => parse_door(tokens),
        "game_ended" => parse_game_ended(tokens),
        "quest" => {
            let name = word(tokens, 1, "quest жду с именем квеста")?;
            let state = word(tokens, 2, "quest жду с состоянием (Started|Completed|...)")?;
            Ok((Cond::Quest { name, state }, 3))
        }
        "money" => {
            let cmp = operator(tokens, "money жду оператор >= <= > < == !=")?;
            let value = parse_number(tokens.get(2))?;
            Ok((Cond::Money { cmp, value }, 3))
        }
        "icons" => {
            let cmp = operator(tokens, "icons жду оператор >= <= > < == !=")?;
            let value = parse_number(tokens.get(2))?;
            Ok((Cond::Icons { cmp, value }, 3))
        }
        "consistent" => Ok((Cond::Consistent, 1)),
        "rank" => {
            let name = word(tokens, 1, "rank жду <имя> <оп> <n>")?;
            let cmp = tokens
                .get(2)
                .and_then(|token| Cmp::parse(token))
                .ok_or(SyntaxError::Expected("rank жду <имя> <оп> <n>"))?;
            let value = parse_number(tokens.get(3))?;
            Ok((Cond::Rank { name, cmp, value }, 4))
        }
        "counter" => {
            let name = word(tokens, 1, "counter жду <имя> <оп> <n>")?;
            let cmp = tokens
                .get(2)
                .and_then(|token| Cmp::parse(token))
                .ok_or(SyntaxError::Expected("counter жду <имя> <оп> <n>"))?;
            let value = parse_number(tokens.get(3))?;
            Ok((Cond::Counter { name, cmp, value }, 4))
        }
        "stat" => {
            let name = word(tokens, 1, "stat жду <имя> <оп> <n>")?;
            let cmp = tokens
                .get(2)
                .and_then(|token| Cmp::parse(token))
                .ok_or(SyntaxError::Expected("stat жду <имя> <оп> <n>"))?;
            let value = parse_number(tokens.get(3))?;
            Ok((Cond::Stat { name, cmp, value }, 4))
        }
        "widget" => {
            let screen = word(tokens, 1, "widget жду <экран> <виджет> <подстрока>")?;
            let widget = word(tokens, 2, "widget жду <экран> <виджет> <подстрока>")?;
            let substring = word(tokens, 3, "widget жду <экран> <виджет> <подстрока>")?;
            Ok((
                Cond::Widget {
                    screen,
                    widget,
                    substring,
                },
                4,
            ))
        }
        other => Err(SyntaxError::UnknownCondition(other.to_owned())),
    }
}

/// Токен `index` или подсказка `usage`.
fn word(tokens: &[String], index: usize, usage: &'static str) -> Parsed<String> {
    tokens
        .get(index)
        .cloned()
        .ok_or(SyntaxError::Expected(usage))
}

/// Оператор сравнения во втором токене.
fn operator(tokens: &[String], usage: &'static str) -> Parsed<Cmp> {
    tokens
        .get(1)
        .and_then(|token| Cmp::parse(token))
        .ok_or(SyntaxError::Expected(usage))
}

/// Необязательный второй токен вида `<префикс>значение`.
fn optional_tilde(tokens: &[String], prefix: &str, usage: &'static str) -> Parsed<Option<String>> {
    match tokens.get(1) {
        None => Ok(None),
        Some(token) => match token.strip_prefix(prefix) {
            Some(value) => Ok(Some(value.to_owned())),
            None => Err(SyntaxError::Expected(usage)),
        },
    }
}

fn parse_screen(tokens: &[String]) -> ParsedCond {
    let name = word(tokens, 1, "screen жду с именем")?;
    // `screen <имя> no` — экран ЗАКРЫТ (отрицательная форма).
    let present = tokens.get(2).map(String::as_str) != Some("no");
    let used = if present { 2 } else { 3 };
    Ok((Cond::Screen { name, present }, used))
}

/// `trace has <вид> [no] [within <n> [ticks]] [actor~X] [target~X] [distinct<CMP><n>]`.
fn parse_trace_has(tokens: &[String]) -> ParsedCond {
    if tokens.get(1).map(String::as_str) != Some("has") {
        return Err(SyntaxError::Expected("жду `trace has <вид> …`"));
    }
    let Some(kind) = tokens.get(2) else {
        return Err(SyntaxError::Expected("не назван вид события"));
    };
    let mut used = 3;
    let mut within = None;
    let mut actor = None;
    let mut target = None;
    let mut distinct = None;
    // `no` сразу за видом — отрицательная форма («события нет»).
    let mut present = true;
    if tokens.get(used).map(String::as_str) == Some("no") {
        present = false;
        used += 1;
    }
    while used < tokens.len() {
        if tokens[used] == "timeout" {
            break;
        }
        if let Some(rest) = tokens[used].strip_prefix("distinct") {
            distinct = Some(parse_cmp_value(rest)?);
            used += 1;
            continue;
        }
        match tokens[used].as_str() {
            "within" => {
                let Some(value) = tokens.get(used + 1) else {
                    return Err(SyntaxError::Expected("within жду с числом"));
                };
                within = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| SyntaxError::NotANumber(value.clone()))?,
                );
                used += 2;
                // необязательное слово `ticks`
                if tokens.get(used).map(String::as_str) == Some("ticks") {
                    used += 1;
                }
            }
            other if let Some(value) = other.strip_prefix("actor~") => {
                actor = Some(value.to_owned());
                used += 1;
            }
            // Диагностика п.2 аудита 28.09: фильтр по второй стороне события
            // (у `death` — жертва), зеркалом `actor~`.
            other if let Some(value) = other.strip_prefix("target~") => {
                target = Some(value.to_owned());
                used += 1;
            }
            other => return Err(SyntaxError::ExtraConditionToken(other.to_owned())),
        }
    }
    Ok((
        Cond::TraceHas {
            kind: kind.clone(),
            within,
            actor,
            target,
            distinct,
            present,
        },
        used,
    ))
}

/// `hp <имя|side> <cmp> <n>`.
fn parse_hp(tokens: &[String]) -> ParsedCond {
    if tokens.len() < 4 {
        return Err(SyntaxError::Expected("жду `hp <имя|side> <cmp> <n>`"));
    }
    let cmp = Cmp::parse(&tokens[2]).ok_or(NO_OPERATOR)?;
    let value: i32 = tokens[3]
        .parse()
        .map_err(|_| SyntaxError::NotANumber(tokens[3].clone()))?;
    Ok((
        Cond::Hp {
            who: tokens[1].clone(),
            cmp,
            value,
        },
        4,
    ))
}

/// `camera pivot <hex>` — точка наведения, `camera at body <имя>` —
/// навелась ли камера на тело; классика — `camera at <hex>` (проекция глаза).
fn parse_camera(tokens: &[String]) -> ParsedCond {
    if tokens.get(1).map(String::as_str) == Some("flying") {
        if tokens.get(2).map(String::as_str) == Some("to")
            && tokens.get(3).map(String::as_str) == Some("body")
        {
            let name = word(tokens, 4, "жду `camera flying to body <имя>`")?;
            return Ok((Cond::CameraFliesTo { name: Some(name) }, 5));
        }
        return Ok((Cond::CameraFliesTo { name: None }, 2));
    }
    if tokens.get(1).map(String::as_str) == Some("spline") {
        // `camera spline` / `camera spline no` — идёт ли пролёт `.cameras`.
        if tokens.get(2).map(String::as_str) == Some("no") {
            return Ok((Cond::CameraSpline(false), 3));
        }
        return Ok((Cond::CameraSpline(true), 2));
    }
    if tokens.get(1).map(String::as_str) == Some("pivot") {
        let hex = parse_number(tokens.get(2))?;
        return Ok((Cond::CameraPivot(hex), 3));
    }
    if tokens.get(1).map(String::as_str) != Some("at") || tokens.len() < 3 {
        return Err(SyntaxError::Expected(
            "жду `camera at <hex>`, `camera pivot <hex>` или `camera at body <имя>`",
        ));
    }
    if tokens[2] == "body" {
        let name = word(tokens, 3, "жду `camera at body <имя>`")?;
        return Ok((Cond::CameraAtBody { name }, 4));
    }
    Ok((Cond::CameraAt(parse_number(Some(&tokens[2]))?), 3))
}

/// Условия-счётчики `ground`/`box`/`shelf`/`picture`/`scatter`: у каждого свой текст
/// подсказки и своё условие в результате.
fn parse_listing_cond(tokens: &[String], head: &str) -> ParsedCond {
    match head {
        "ground" => parse_count_cond(
            tokens,
            "ground",
            "ground жду подстроку описания предмета",
            |substring, cmp, value| Cond::Ground {
                substring,
                cmp,
                value,
            },
        ),
        "box" => parse_count_cond(
            tokens,
            "box",
            "box жду подстроку описания предмета полки",
            |substring, cmp, value| Cond::Box {
                substring,
                cmp,
                value,
            },
        ),
        // `shelf <подстрока> count<CMP><n>` — полка АКТИВНОГО окна трупа.
        "shelf" => parse_count_cond(
            tokens,
            "shelf",
            "shelf жду подстроку описания предмета полки трупа",
            |substring, cmp, value| Cond::CorpseShelf {
                substring,
                cmp,
                value,
            },
        ),
        // `picture <подстрока> count<CMP><n>` — картинки нарисованного кадра.
        "picture" => parse_count_cond(
            tokens,
            "picture",
            "picture жду подстроку ключа картинки",
            |substring, cmp, value| Cond::Picture {
                substring,
                cmp,
                value,
            },
        ),
        // `scatter <подстрока> count<CMP><n>` — модели лежащих предметов в мире.
        _ => parse_count_cond(
            tokens,
            "scatter",
            "scatter жду подстроку ключа скина",
            |substring, cmp, value| Cond::Scatter {
                substring,
                cmp,
                value,
            },
        ),
    }
}

/// `<вид> <подстрока> count<CMP><n>`: общая форма условий-счётчиков.
/// `missing` — подсказка, когда нет подстроки.
fn parse_count_cond(
    tokens: &[String],
    cond: &'static str,
    missing: &'static str,
    build: impl FnOnce(String, Cmp, i32) -> Cond,
) -> ParsedCond {
    let substring = word(tokens, 1, missing)?;
    let Some(count) = tokens.get(2) else {
        return Err(SyntaxError::CountUsage { cond });
    };
    let Some(rest) = count.strip_prefix("count") else {
        return Err(SyntaxError::CountToken {
            cond,
            got: count.clone(),
        });
    };
    let (cmp, value) = parse_cmp_value(rest)?;
    Ok((build(substring, cmp, value), 3))
}

/// `rounds <имя> <cmp> <n>`.
fn parse_rounds(tokens: &[String]) -> ParsedCond {
    let (Some(name), Some(cmp_token), Some(value_token)) =
        (tokens.get(1), tokens.get(2), tokens.get(3))
    else {
        return Err(SyntaxError::Expected("жду `rounds <имя> <cmp> <n>`"));
    };
    let cmp = Cmp::parse(cmp_token).ok_or(NO_OPERATOR)?;
    let value: i32 = value_token
        .parse()
        .map_err(|_| SyntaxError::NotANumber(value_token.clone()))?;
    Ok((
        Cond::Rounds {
            name: name.clone(),
            cmp,
            value,
        },
        4,
    ))
}

/// Условие-вопрос `<имя> [no]`. `timeout_follows` — `timeout 300` не наш: его съедает
/// `parse_timeout_flag` по числу потреблённых.
fn parse_question(
    tokens: &[String],
    question: &'static str,
    timeout_follows: bool,
    build: impl FnOnce(bool) -> Cond,
) -> ParsedCond {
    match tokens.get(1).map(String::as_str) {
        None => Ok((build(true), 1)),
        Some("timeout") if timeout_follows => Ok((build(true), 1)),
        Some("no") => Ok((build(false), 2)),
        Some(other) => Err(SyntaxError::AfterQuestion {
            question,
            other: other.to_owned(),
        }),
    }
}

/// `door <имя> <open|shut|moving> [no]` или `door <имя> phase<CMP><n>`.
fn parse_door(tokens: &[String]) -> ParsedCond {
    let name = word(
        tokens,
        1,
        "door жду с именем двери и состоянием (open|shut|moving)",
    )?;
    // review съеденное — точное число токенов условия, а не
    // `tokens.len().min(4)`: на `door X open timeout 600` то выражение
    // проглатывало `timeout` и оставляло `parse_timeout_flag` голый `600`.
    let (open, moving, phase, used) = match tokens.get(2).map(String::as_str) {
        Some("open") => (Some(true), None, None, 3),
        Some("shut") => (Some(false), None, None, 3),
        Some("moving") => match tokens.get(3).map(String::as_str) {
            None => (None, Some(true), None, 3),
            Some("no") => (None, Some(false), None, 4),
            Some(other) => return Err(SyntaxError::DoorMovingSuffix(other.to_owned())),
        },
        // `door <имя> phase<CMP><n>` — фаза створки в процентах.
        Some(state) if state.starts_with("phase") => {
            let (cmp, value) = parse_cmp_value(state.strip_prefix("phase").expect("phase"))?;
            (None, None, Some((cmp, value)), 3)
        }
        Some(other) => return Err(SyntaxError::DoorState(other.to_owned())),
        None => {
            return Err(SyntaxError::Expected(
                "door жду с состоянием (open|shut|moving|phase…)",
            ))
        }
    };
    Ok((
        Cond::Door {
            name,
            open,
            moving,
            phase,
        },
        used,
    ))
}

/// `game_ended [win|lose|no]`.
fn parse_game_ended(tokens: &[String]) -> ParsedCond {
    let (raised, win, used) = match tokens.get(1).map(String::as_str) {
        None => (true, None, 1),
        Some("win") => (true, Some(true), 2),
        Some("lose") => (true, Some(false), 2),
        Some("no") => (false, None, 2),
        Some(other) => return Err(SyntaxError::GameEndedSuffix(other.to_owned())),
    };
    Ok((Cond::GameEnded { raised, win }, used))
}

/// `bodies [where ф=з …] предикат…` — фильтры до предикатов; предикат опознаётся по
/// `count`/`target`/`hp`/`alive`.
fn parse_bodies_cond(tokens: &[String]) -> ParsedCond {
    let mut used = 1;
    let mut filters = Vec::new();
    if tokens.get(used).map(String::as_str) == Some("where") {
        used += 1;
        while used < tokens.len() {
            let token = &tokens[used];
            let is_filter =
                token.contains('=') && !starts_with_predicate(token) && !token.starts_with("count");
            if !is_filter {
                break;
            }
            filters.push(parse_filter(token)?);
            used += 1;
        }
        if filters.is_empty() {
            return Err(SyntaxError::Expected("`where` есть, а фильтров нет"));
        }
    }
    let mut preds = Vec::new();
    while used < tokens.len() {
        let token = &tokens[used];
        if token == "timeout" {
            break;
        }
        preds.push(parse_body_pred(token)?);
        used += 1;
    }
    if preds.is_empty() {
        return Err(SyntaxError::Expected(
            "не назван ни один предикат (count|target|hp|alive)",
        ));
    }
    Ok((Cond::Bodies { filters, preds }, used))
}

/// Один предикат условия `bodies`.
fn parse_body_pred(token: &str) -> Parsed<BodyPred> {
    if let Some(rest) = token.strip_prefix("count") {
        let (cmp, value) = parse_cmp_value(rest)?;
        Ok(BodyPred::Count(cmp, value))
    } else if token == "target!=none" {
        Ok(BodyPred::TargetIsNone(false))
    } else if token == "target=none" {
        Ok(BodyPred::TargetIsNone(true))
    } else if let Some(rest) = token.strip_prefix("hp") {
        let (cmp, value) = parse_cmp_value(rest)?;
        Ok(BodyPred::Hp(cmp, value))
    } else if let Some(rest) = token.strip_prefix("mp") {
        let (cmp, value) = parse_cmp_value(rest)?;
        Ok(BodyPred::Mp(cmp, value))
    } else if token == "alive" {
        Ok(BodyPred::Count(Cmp::Ge, 1))
    } else {
        Err(SyntaxError::UnknownPredicate(token.to_owned()))
    }
}

fn starts_with_predicate(token: &str) -> bool {
    token.starts_with("count")
        || token.starts_with("hp")
        || token.starts_with("mp")
        || token.starts_with("target")
        || token == "alive"
}

/// `subteam=police` / `sys_name~=police` — точное и подстрочное сравнение.
fn parse_filter(token: &str) -> Parsed<BodyFilter> {
    if let Some((field, value)) = token.split_once("~=") {
        return Ok(BodyFilter {
            field: field.to_owned(),
            substring: true,
            value: value.to_owned(),
        });
    }
    let (field, value) = token
        .split_once('=')
        .ok_or_else(|| SyntaxError::FilterWithoutEquals(token.to_owned()))?;
    Ok(BodyFilter {
        field: field.to_owned(),
        substring: false,
        value: value.to_owned(),
    })
}

fn parse_cmp_value(rest: &str) -> Parsed<(Cmp, i32)> {
    // rest — например `>=3`; операторы по убыванию длины
    for op in [">=", "<=", "==", "!=", ">", "<"] {
        if let Some(value) = rest.strip_prefix(op) {
            let cmp = Cmp::parse(op).expect("перечисленные операторы разбираются");
            let value: i32 = value
                .parse()
                .map_err(|_| SyntaxError::NotANumber(value.to_owned()))?;
            return Ok((cmp, value));
        }
    }
    Err(SyntaxError::NotOperatorAndNumber(rest.to_owned()))
}
