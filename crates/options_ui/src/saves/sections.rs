//! Секции редактора: какая часть сейва в какой секции, как её показать и как принять правку обратно.
//!
//! Секция показывает не весь сейв, а выбранные места: для каждого места известно, откуда оно
//! берётся в дереве сейва (`root`) и где лежит в окне секции (`view`). Принимая правку, секция:
//! * принимает только известные места ([`Mode::Leaf`] — число/строка/флаг того же вида,
//!   [`Mode::Whole`] — любое поддерево, например список предметов);
//! * не даёт менять опознавательные поля ([`Mode::ReadOnly`]: имя героя, номер тела);
//! * не принимает ключей, которых в секции нет (лишнее не уезжает молча).
//!
//! Принять правку и записать её — разные шаги: «годится ли сейв для игры» решает
//! [`super::check`].
use serde_json::{Map, Value};

/// Секция окна.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Characters,
    Locations,
    Items,
    Money,
    Raw,
}

/// Секции в порядке показа.
pub const ALL: [Section; 5] = [
    Section::Characters,
    Section::Locations,
    Section::Items,
    Section::Money,
    Section::Raw,
];

/// Что в порте не сохраняется вовсе (так задумано, это не дефект сейва): честно показывается рядом с секциями.
pub const NOT_SAVED: [&str; 4] = [
    "Место гибели героя: порт его не пишет, после загрузки тело стоит там, где его построил уровень.",
    "Состояние форм интерфейса (меню, журнал, магазин и т. п.): при загрузке окна открываются заново.",
    "Снаряды в полёте: сейв делается между ходами, в воздухе ничего нет.",
    "Музыка боя (пик опасности): пересоздаётся при загрузке.",
];

impl Section {
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Section::Characters => "Персонажи",
            Section::Locations => "Локации",
            Section::Items => "Предметы",
            Section::Money => "Деньги",
            Section::Raw => "Сырой JSON",
        }
    }

    /// Пояснение к секции над формой.
    #[must_use]
    pub fn summary(self) -> &'static str {
        match self {
            Section::Characters => {
                "Персонажи отряда и записи ушедших героев: восемь характеристик, уровень, опыт, здоровье, очки хода. Значения «навсегда» можно ставить выше обычных пределов (до 999): игра их не ограничивает."
            }
            Section::Locations => {
                "Где идёт кампания: текущий уровень, восемь выходов с него, запрещённые уровни и посещённые карты."
            }
            Section::Items => {
                "Рюкзак и слоты персонажей отряда и вещи в записях ушедших героев. Предметы добавляются и убираются кнопками, названия берутся из данных игры."
            }
            Section::Money => "Кошелёк отряда.",
            Section::Raw => {
                "Весь сейв как есть. Правьте осторожно: сохранить можно только то, что игра сумеет прочитать."
            }
        }
    }
}

/// Как секция обращается с местом.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Одно значение (число, строка, флаг): вид значения менять нельзя.
    Leaf,
    /// Показывается для опознания, менять нельзя.
    ReadOnly,
    /// Всё поддерево заменяется целиком (списки предметов).
    Whole,
}

/// Одно место: откуда в дереве сейва и куда в окне секции.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    /// JSON-указатель в дереве сейва.
    pub root: String,
    /// JSON-указатель в окне секции.
    pub view: String,
    pub mode: Mode,
}

fn pair(root: impl Into<String>, view: impl Into<String>, mode: Mode) -> Pair {
    Pair {
        root: root.into(),
        view: view.into(),
        mode,
    }
}

/// Одинаковый путь в дереве и в окне.
fn same(path: impl Into<String>, mode: Mode) -> Pair {
    let path = path.into();
    pair(path.clone(), path, mode)
}

/// Индекс записи тела с этим номером в `entities`.
fn entity_index(root: &Value, number: u64) -> Option<usize> {
    root.pointer("/entities")?
        .as_array()?
        .iter()
        .position(|body| body.get("number").and_then(Value::as_u64) == Some(number))
}

/// Число значений характеристик, повышаемых за уровень (`levelup`).
pub const TRAIT_COUNT: usize = 8;

/// Числовые характеристики тела, которые правит секция «Персонажи» (ключи `placement`).
pub const BODY_NUMBERS: [&str; 10] = [
    "strength",
    "dexterity",
    "reaction",
    "accuracy",
    "wisdom",
    "mechanics",
    "record_accuracy",
    "record_dexterity",
    "current_mp",
    "morale",
];

/// Поля опыта.
pub const EXPERIENCE_FIELDS: [&str; 5] = ["level", "exp", "free_points", "morale", "morale_max"];

fn push_leaf_if_number(out: &mut Vec<Pair>, root: &Value, root_path: &str, view_path: &str) {
    if root.pointer(root_path).is_some_and(Value::is_number) {
        out.push(pair(root_path, view_path, Mode::Leaf));
    }
}

fn character_pairs(root: &Value) -> Vec<Pair> {
    let mut out = Vec::new();
    let members = root
        .pointer("/squad/members")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    for i in 0..members {
        out.push(pair(
            format!("/squad/members/{i}/person"),
            format!("/squad/{i}/person"),
            Mode::ReadOnly,
        ));
        let Some(body) = root
            .pointer(&format!("/squad/members/{i}/body"))
            .and_then(Value::as_u64)
        else {
            continue;
        };
        out.push(pair(
            format!("/squad/members/{i}/body"),
            format!("/squad/{i}/body"),
            Mode::ReadOnly,
        ));
        let Some(k) = entity_index(root, body) else {
            continue;
        };
        let base = format!("/entities/{k}/placement");
        let view = format!("/squad/{i}/placement");
        for key in ["display_name", "sys_name"] {
            if root.pointer(&format!("{base}/{key}")).is_some() {
                out.push(pair(
                    format!("{base}/{key}"),
                    format!("{view}/{key}"),
                    Mode::ReadOnly,
                ));
            }
        }
        for key in BODY_NUMBERS {
            push_leaf_if_number(
                &mut out,
                root,
                &format!("{base}/{key}"),
                &format!("{view}/{key}"),
            );
        }
        for n in 0..2 {
            push_leaf_if_number(
                &mut out,
                root,
                &format!("{base}/sight/{n}"),
                &format!("{view}/sight/{n}"),
            );
        }
        for key in ["current", "max"] {
            push_leaf_if_number(
                &mut out,
                root,
                &format!("{base}/health/{key}"),
                &format!("{view}/health/{key}"),
            );
        }
        for key in EXPERIENCE_FIELDS {
            push_leaf_if_number(
                &mut out,
                root,
                &format!("{base}/experience/{key}"),
                &format!("{view}/experience/{key}"),
            );
        }
        for n in 0..TRAIT_COUNT {
            push_leaf_if_number(
                &mut out,
                root,
                &format!("{base}/levelup/{n}"),
                &format!("{view}/levelup/{n}"),
            );
        }
    }
    let records = root
        .pointer("/hero_records")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    for j in 0..records {
        out.push(pair(
            format!("/hero_records/{j}/0"),
            format!("/hero_records/{j}/name"),
            Mode::ReadOnly,
        ));
        let base = format!("/hero_records/{j}/1");
        let view = format!("/hero_records/{j}");
        push_leaf_if_number(
            &mut out,
            root,
            &format!("{base}/health_max"),
            &format!("{view}/health_max"),
        );
        for key in EXPERIENCE_FIELDS {
            push_leaf_if_number(
                &mut out,
                root,
                &format!("{base}/experience/{key}"),
                &format!("{view}/experience/{key}"),
            );
        }
        for n in 0..TRAIT_COUNT {
            push_leaf_if_number(
                &mut out,
                root,
                &format!("{base}/levelup/{n}"),
                &format!("{view}/levelup/{n}"),
            );
        }
    }
    out
}

fn location_pairs(root: &Value) -> Vec<Pair> {
    let mut out = Vec::new();
    let leaf_if = |out: &mut Vec<Pair>, path: &str, want: fn(&Value) -> bool| {
        if root.pointer(path).is_some_and(want) {
            out.push(same(path, Mode::Leaf));
        }
    };
    leaf_if(&mut out, "/header/level", Value::is_string);
    leaf_if(&mut out, "/header/episode", Value::is_number);
    leaf_if(&mut out, "/header/phase", Value::is_number);
    if root.pointer("/campaign").is_some_and(Value::is_object) {
        leaf_if(&mut out, "/campaign/current_level", Value::is_string);
        leaf_if(&mut out, "/campaign/episode", Value::is_number);
        leaf_if(&mut out, "/campaign/phase", Value::is_number);
        leaf_if(&mut out, "/campaign/difficulty", Value::is_number);
        let exits = root
            .pointer("/campaign/exits")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        for n in 0..exits {
            leaf_if(&mut out, &format!("/campaign/exits/{n}"), Value::is_string);
        }
        if root.pointer("/campaign/blocked").is_some() {
            out.push(same("/campaign/blocked", Mode::Whole));
        }
        // Может быть `null` (пришли не с другой карты) или именем уровня: вид меняется, значит поддерево целиком.
        if root.pointer("/campaign/pending_entry").is_some() {
            out.push(same("/campaign/pending_entry", Mode::Whole));
        }
    }
    if root
        .pointer("/levels_visited")
        .is_some_and(Value::is_object)
    {
        out.push(same("/levels_visited/visited", Mode::Whole));
        leaf_if(
            &mut out,
            "/levels_visited/navigation_dirty",
            Value::is_boolean,
        );
    }
    out
}

fn item_pairs(root: &Value) -> Vec<Pair> {
    let mut out = Vec::new();
    let members = root
        .pointer("/squad/members")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    for i in 0..members {
        let Some(body) = root
            .pointer(&format!("/squad/members/{i}/body"))
            .and_then(Value::as_u64)
        else {
            continue;
        };
        let Some(k) = entity_index(root, body) else {
            continue;
        };
        let slots = format!("/entities/{k}/placement/inventory/slots");
        if !root.pointer(&slots).is_some_and(Value::is_array) {
            continue;
        }
        out.push(pair(
            format!("/squad/members/{i}/person"),
            format!("/squad/{i}/person"),
            Mode::ReadOnly,
        ));
        out.push(pair(
            format!("/squad/members/{i}/body"),
            format!("/squad/{i}/body"),
            Mode::ReadOnly,
        ));
        out.push(pair(slots, format!("/squad/{i}/slots"), Mode::Whole));
    }
    let records = root
        .pointer("/hero_records")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    for j in 0..records {
        out.push(pair(
            format!("/hero_records/{j}/0"),
            format!("/hero_records/{j}/name"),
            Mode::ReadOnly,
        ));
        for key in ["implants", "items"] {
            if root
                .pointer(&format!("/hero_records/{j}/1/{key}"))
                .is_some_and(Value::is_array)
            {
                out.push(pair(
                    format!("/hero_records/{j}/1/{key}"),
                    format!("/hero_records/{j}/{key}"),
                    Mode::Whole,
                ));
            }
        }
    }
    out
}

fn money_pairs(root: &Value) -> Vec<Pair> {
    let mut out = Vec::new();
    push_leaf_if_number(&mut out, root, "/purse/amount", "/purse/amount");
    if root
        .pointer("/purse/enabled")
        .is_some_and(Value::is_boolean)
    {
        out.push(same("/purse/enabled", Mode::Leaf));
    }
    out
}

/// Места секции для этого сейва.
#[must_use]
pub fn pairs(section: Section, root: &Value) -> Vec<Pair> {
    match section {
        Section::Characters => character_pairs(root),
        Section::Locations => location_pairs(root),
        Section::Items => item_pairs(root),
        Section::Money => money_pairs(root),
        Section::Raw => vec![pair("", "", Mode::Whole)],
    }
}

/// Что секции не хватает в этом сейве (кусок сейва пуст): честный список для показа под формой.
#[must_use]
pub fn absent(section: Section, root: &Value) -> Vec<String> {
    let has = |path: &str| root.pointer(path).is_some_and(|value| !value.is_null());
    let mut out = Vec::new();
    let mut need = |path: &str, what: &str| {
        if !has(path) {
            out.push(format!(
                "{what} (`{}`): в этом сейве нет",
                path.trim_start_matches('/')
            ));
        }
    };
    match section {
        Section::Characters => {
            need("/squad", "Отряд");
            need("/entities", "Тела на карте");
            need("/hero_records", "Записи ушедших героев");
        }
        Section::Locations => {
            need("/campaign", "Кампания (текущий уровень, выходы, запреты)");
            need("/levels_visited", "Посещённые карты");
        }
        Section::Items => {
            need("/squad", "Отряд");
            need("/hero_records", "Записи ушедших героев");
        }
        Section::Money => need("/purse", "Кошелёк"),
        Section::Raw => {}
    }
    out
}

/// Окно секции: только места секции, остальное сейва не показывается.
#[must_use]
pub fn extract(section: Section, root: &Value) -> Value {
    if section == Section::Raw {
        return root.clone();
    }
    let mut view = Value::Null;
    for pair in pairs(section, root) {
        if let Some(value) = root.pointer(&pair.root) {
            set_at(&mut view, &pair.view, value.clone());
        }
    }
    if view.is_null() {
        Value::Object(Map::new())
    } else {
        view
    }
}

/// Положить значение по JSON-указателю, создавая объекты и списки по пути (число в пути — список).
pub fn set_at(target: &mut Value, pointer: &str, value: Value) {
    let tokens: Vec<&str> = pointer.split('/').skip(1).collect();
    let mut node = target;
    for (position, token) in tokens.iter().enumerate() {
        let next_is_index = tokens
            .get(position + 1)
            .is_some_and(|next| next.parse::<usize>().is_ok());
        if let Ok(index) = token.parse::<usize>() {
            if !node.is_array() {
                *node = Value::Array(Vec::new());
            }
            let Value::Array(items) = node else { return };
            while items.len() <= index {
                items.push(Value::Null);
            }
            node = &mut items[index];
        } else {
            if !node.is_object() {
                *node = Value::Object(Map::new());
            }
            let Value::Object(map) = node else { return };
            node = map.entry((*token).to_owned()).or_insert(Value::Null);
        }
        if position + 1 == tokens.len() {
            *node = value;
            return;
        }
        if node.is_null() {
            *node = if next_is_index {
                Value::Array(Vec::new())
            } else {
                Value::Object(Map::new())
            };
        }
    }
    if tokens.is_empty() {
        *node = value;
    }
}

/// Листья окна (скаляры и пустые контейнеры) с их указателями.
fn leaves(value: &Value, path: &str, out: &mut Vec<String>) {
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, inner) in map {
                leaves(inner, &format!("{path}/{}", escape(key)), out);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for (index, inner) in items.iter().enumerate() {
                leaves(inner, &format!("{path}/{index}"), out);
            }
        }
        _ => out.push(path.to_owned()),
    }
}

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

fn kind_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "пусто",
        Value::Bool(_) => "флаг да/нет",
        Value::Number(_) => "число",
        Value::String(_) => "текст",
        Value::Array(_) => "список",
        Value::Object(_) => "набор полей",
    }
}

/// Вид значения при замене: число остаётся числом (целое — целым), текст — текстом, флаг — флагом.
fn convert_leaf(old: &Value, new: &Value, view_path: &str) -> Result<Value, String> {
    match (old, new) {
        (Value::Number(old), Value::Number(new)) => {
            if old.is_f64() {
                new.as_f64()
                    .and_then(serde_json::Number::from_f64)
                    .map(Value::Number)
                    .ok_or_else(|| format!("{view_path}: не число"))
            } else if new.is_i64() || new.is_u64() {
                Ok(Value::Number(new.clone()))
            } else {
                // 40.0 допустимо как 40, 40.5 для целого поля — нет.
                match new.as_f64() {
                    Some(float) if float.fract() == 0.0 && float.abs() < 1e15 => {
                        Ok(Value::from(float as i64))
                    }
                    _ => Err(format!("{view_path}: здесь нужно целое число")),
                }
            }
        }
        (Value::String(_), Value::String(_)) | (Value::Bool(_), Value::Bool(_)) => Ok(new.clone()),
        _ => Err(format!(
            "{view_path}: здесь нужно значение вида «{}», а не «{}»",
            kind_name(old),
            kind_name(new)
        )),
    }
}

/// Принять правку окна секции в дерево сейва. Всё или ничего: при ошибке дерево не меняется.
/// Возвращает, сколько мест изменилось.
///
/// # Errors
/// Текст по-русски: какое место и что с ним не так.
pub fn apply(section: Section, root: &mut Value, view: &Value) -> Result<usize, String> {
    if section == Section::Raw {
        let changed = usize::from(*root != *view);
        if !view.is_object() {
            return Err("сейв — это набор полей `{ ... }`".to_owned());
        }
        *root = view.clone();
        return Ok(changed);
    }
    let pairs = pairs(section, root);
    let mut found = Vec::new();
    leaves(view, "", &mut found);
    for leaf in &found {
        let covered = pairs
            .iter()
            .any(|pair| leaf == &pair.view || leaf.starts_with(&format!("{}/", pair.view)));
        if !covered {
            return Err(format!(
                "{leaf}: такого места в разделе «{}» нет — менять его здесь нельзя",
                section.title()
            ));
        }
    }
    let mut next = root.clone();
    let mut changed = 0;
    for pair in &pairs {
        let Some(old) = root.pointer(&pair.root) else {
            continue;
        };
        let Some(new) = view.pointer(&pair.view) else {
            return Err(format!(
                "{}: значение пропало — верните ключ или отмените правку",
                pair.view
            ));
        };
        match pair.mode {
            Mode::ReadOnly => {
                if old != new {
                    return Err(format!(
                        "{}: это поле только для опознания, менять его нельзя",
                        pair.view
                    ));
                }
            }
            Mode::Leaf => {
                let converted = convert_leaf(old, new, &pair.view)?;
                if converted != *old {
                    if let Some(slot) = next.pointer_mut(&pair.root) {
                        *slot = converted;
                        changed += 1;
                    }
                }
            }
            Mode::Whole => {
                if old != new {
                    if let Some(slot) = next.pointer_mut(&pair.root) {
                        *slot = new.clone();
                        changed += 1;
                    }
                }
            }
        }
    }
    *root = next;
    Ok(changed)
}

/// Порядок верхних ключей окна секции (дерево JSON хранит ключи по алфавиту, а читать удобнее «отряд, потом герои»).
#[must_use]
pub fn top_order(section: Section) -> &'static [&'static str] {
    match section {
        Section::Characters | Section::Items => &["squad", "hero_records"],
        Section::Locations => &["header", "campaign", "levels_visited"],
        Section::Money | Section::Raw => &[],
    }
}

/// Ключи объекта в порядке показа: сперва перечисленные в `order`, остальные по алфавиту.
#[must_use]
pub fn ordered_keys<'a>(map: &'a Map<String, Value>, order: &[&str]) -> Vec<&'a String> {
    let mut keys: Vec<&String> = Vec::with_capacity(map.len());
    for name in order {
        if let Some((key, _)) = map.get_key_value(*name) {
            keys.push(key);
        }
    }
    keys.extend(map.keys().filter(|key| !order.contains(&key.as_str())));
    keys
}

/// Текст JSON окна секции: с отступами, верхние ключи в порядке [`top_order`].
#[must_use]
pub fn pretty(view: &Value, section: Section) -> String {
    let Value::Object(map) = view else {
        return serde_json::to_string_pretty(view).unwrap_or_default();
    };
    if map.is_empty() {
        return "{}".to_owned();
    }
    let mut out = String::from("{\n");
    let keys = ordered_keys(map, top_order(section));
    let last = keys.len().saturating_sub(1);
    for (index, key) in keys.into_iter().enumerate() {
        let body = serde_json::to_string_pretty(&map[key]).unwrap_or_default();
        let key_text = serde_json::to_string(key).unwrap_or_default();
        out.push_str(&format!("  {key_text}: "));
        out.push_str(&body.replace('\n', "\n  "));
        out.push_str(if index == last { "\n" } else { ",\n" });
    }
    out.push('}');
    out
}

/// Верхние ключи сейва (для выбора куска в «сыром JSON»).
#[must_use]
pub fn top_keys(root: &Value) -> Vec<String> {
    root.as_object()
        .map(|map| map.keys().cloned().collect())
        .unwrap_or_default()
}

/// Один верхний кусок сейва для «сырого JSON»: `{ "<ключ>": ... }`.
#[must_use]
pub fn extract_part(root: &Value, part: &str) -> Value {
    let mut map = Map::new();
    if let Some(value) = root.get(part) {
        map.insert(part.to_owned(), value.clone());
    }
    Value::Object(map)
}

/// Принять правку одного верхнего куска. Возвращает, изменился ли он.
///
/// # Errors
/// Текст по-русски: в окне должен остаться ровно этот ключ.
pub fn apply_part(root: &mut Value, view: &Value, part: &str) -> Result<usize, String> {
    let Some(map) = view.as_object() else {
        return Err("здесь нужен набор полей `{ ... }`".to_owned());
    };
    if map.len() != 1 || !map.contains_key(part) {
        return Err(format!(
            "в этом окне правится только кусок «{part}»: оставьте в нём один ключ"
        ));
    }
    let Some(slot) = root.get_mut(part) else {
        return Err(format!("куска «{part}» в сейве нет"));
    };
    if *slot == map[part] {
        return Ok(0);
    }
    *slot = map[part].clone();
    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "header": {"format": "kdr-save", "format_version": 9, "level": "h_house", "episode": 0, "phase": 0},
            "campaign": {"current_level": "h_house", "episode": 0, "phase": 0,
                "exits": ["a","b","none","none","none","none","none","none"],
                "blocked": [], "pending_entry": null},
            "levels_visited": {"visited": ["h_house"], "navigation_dirty": false},
            "purse": {"amount": 100, "enabled": true},
            "squad": {"members": [{"person": "player", "body": 3, "items": []}]},
            "entities": [
                {"number": 1, "placement": {"strength": 1}},
                {"number": 3, "placement": {"sys_name": "player", "display_name": "Хакер",
                    "strength": 40, "accuracy": 38.0, "sight": [20.0, 120.0],
                    "health": {"current": 20, "max": 20},
                    "experience": {"level": 1, "exp": 10, "free_points": 0, "morale": 100, "morale_max": 100},
                    "levelup": [0,0,0,0,0,0,0,0],
                    "inventory": {"slots": [null, null, {"Armor": "x"}]}}}
            ],
            "hero_records": [["albert", {"implants": [], "items": [], "levelup": [0,0,0,0,0,0,0,0],
                "health_max": 34, "experience": null}]]
        })
    }

    #[test]
    fn characters_view_lists_the_squad_member_by_body_number() {
        let view = extract(Section::Characters, &sample());
        assert_eq!(view["squad"][0]["person"], "player");
        assert_eq!(view["squad"][0]["placement"]["strength"], 40);
        assert_eq!(view["squad"][0]["placement"]["health"]["max"], 20);
        assert_eq!(view["hero_records"][0]["health_max"], 34);
        assert!(view.pointer("/entities").is_none());
    }

    #[test]
    fn a_leaf_edit_reaches_the_right_body_only() {
        let mut root = sample();
        let mut view = extract(Section::Characters, &root);
        view["squad"][0]["placement"]["strength"] = json!(999);
        view["squad"][0]["placement"]["accuracy"] = json!(77);
        assert_eq!(apply(Section::Characters, &mut root, &view), Ok(2));
        assert_eq!(root["entities"][1]["placement"]["strength"], 999);
        assert_eq!(root["entities"][1]["placement"]["accuracy"], json!(77.0));
        assert_eq!(root["entities"][0]["placement"]["strength"], 1);
    }

    #[test]
    fn a_wrong_kind_or_a_foreign_key_or_a_changed_name_is_refused_and_changes_nothing() {
        let original = sample();
        for edit in [
            |v: &mut Value| v["squad"][0]["placement"]["strength"] = json!("много"),
            |v: &mut Value| v["squad"][0]["placement"]["strength"] = json!(1.5),
            |v: &mut Value| v["squad"][0]["person"] = json!("другой"),
            |v: &mut Value| v["squad"][0]["placement"]["hex"] = json!(5),
            |v: &mut Value| {
                v["squad"][0]["placement"]
                    .as_object_mut()
                    .unwrap()
                    .remove("strength");
            },
        ] {
            let mut root = original.clone();
            let mut view = extract(Section::Characters, &root);
            edit(&mut view);
            assert!(apply(Section::Characters, &mut root, &view).is_err());
            assert_eq!(root, original);
        }
    }

    #[test]
    fn whole_places_take_any_shape_and_locations_take_exits_and_blocked() {
        let mut root = sample();
        let mut view = extract(Section::Locations, &root);
        view["campaign"]["exits"][2] = json!("sewer");
        view["campaign"]["blocked"] = json!(["china_town"]);
        view["campaign"]["pending_entry"] = json!("h_house");
        view["campaign"]["current_level"] = json!("freezone");
        assert_eq!(apply(Section::Locations, &mut root, &view), Ok(4));
        assert_eq!(root["campaign"]["exits"][2], "sewer");
        assert_eq!(root["campaign"]["blocked"][0], "china_town");
        assert_eq!(root["campaign"]["pending_entry"], "h_house");
        assert_eq!(root["campaign"]["current_level"], "freezone");
    }

    #[test]
    fn money_and_items_sections() {
        let mut root = sample();
        let mut view = extract(Section::Money, &root);
        view["purse"]["amount"] = json!(999_999);
        assert_eq!(apply(Section::Money, &mut root, &view), Ok(1));
        assert_eq!(root["purse"]["amount"], 999_999);

        let mut view = extract(Section::Items, &root);
        assert_eq!(view["squad"][0]["slots"][2]["Armor"], "x");
        view["squad"][0]["slots"][0] = json!({"Key": "back_key"});
        assert_eq!(apply(Section::Items, &mut root, &view), Ok(1));
        assert_eq!(
            root["entities"][1]["placement"]["inventory"]["slots"][0]["Key"],
            "back_key"
        );
    }

    #[test]
    fn absent_pieces_are_named_not_hidden() {
        let root = json!({"header": {}, "purse": null});
        let missing = absent(Section::Money, &root);
        assert_eq!(missing.len(), 1);
        assert!(missing[0].contains("purse"));
        assert!(absent(Section::Characters, &root).len() >= 3);
        assert_eq!(extract(Section::Money, &root), json!({}));
    }

    #[test]
    fn raw_replaces_the_whole_tree_but_only_with_an_object() {
        let mut root = sample();
        assert!(apply(Section::Raw, &mut root, &json!([1])).is_err());
        let mut view = extract(Section::Raw, &root);
        view["header"]["level"] = json!("sewer");
        assert_eq!(apply(Section::Raw, &mut root, &view), Ok(1));
        assert_eq!(root["header"]["level"], "sewer");
    }

    #[test]
    fn pretty_puts_the_squad_before_the_records_and_reads_back_the_same() {
        let view = extract(Section::Characters, &sample());
        let text = pretty(&view, Section::Characters);
        assert!(text.find("\"squad\"").unwrap() < text.find("\"hero_records\"").unwrap());
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), view);
        assert_eq!(pretty(&json!({}), Section::Money), "{}");
        let money = extract(Section::Money, &sample());
        assert_eq!(
            serde_json::from_str::<Value>(&pretty(&money, Section::Money)).unwrap(),
            money
        );
    }

    #[test]
    fn a_raw_part_is_edited_alone() {
        let mut root = sample();
        assert!(top_keys(&root).contains(&"purse".to_owned()));
        let mut view = extract_part(&root, "purse");
        assert_eq!(view, json!({"purse": {"amount": 100, "enabled": true}}));
        view["purse"]["amount"] = json!(5);
        assert_eq!(apply_part(&mut root, &view, "purse"), Ok(1));
        assert_eq!(root["purse"]["amount"], 5);
        assert_eq!(apply_part(&mut root, &view, "purse"), Ok(0));
        assert!(apply_part(&mut root, &json!({"other": 1}), "purse").is_err());
        assert!(apply_part(&mut root, &json!({"purse": 1, "x": 2}), "purse").is_err());
    }

    #[test]
    fn set_at_builds_objects_and_padded_lists() {
        let mut v = Value::Null;
        set_at(&mut v, "/a/2/b", json!(1));
        assert_eq!(v, json!({"a": [null, null, {"b": 1}]}));
    }
}
