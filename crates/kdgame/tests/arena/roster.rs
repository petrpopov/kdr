//! Кто стреляет и во что: перечень берётся из данных игры, а не руками.

use kdgame::data::Assets;
use kdgame::logic::people::{PeopleTables, TechKind};
use kdgame::logic::spawn::{ItemCell, Section, SpawnEntry};

/// Стрелок полигона — строка `tech.txt`, у которой есть оружие (дальность и урон).
#[derive(Debug, Clone)]
pub struct Shooter {
    pub sys_name: String,
    /// Отображаемое имя из таблицы (`name`).
    pub name: String,
    /// `type == robot`: взламывается (`sub_517300`), третье состояние «взломан» есть только у них.
    pub robot: bool,
    /// Колонка `range`.
    pub range: f32,
    /// Колонка `radius` (`> 0.1` — разрывной снаряд).
    pub radius: f32,
    /// Колонки урона `basic_damage`/`additional_damage`: `(количество, вид)`.
    pub damage: Vec<(i32, String)>,
    /// Звук выстрела из таблицы (`shot_sound`): пусто — звука в данных нет.
    pub shot_sound: String,
    /// Эффекты из таблицы: вспышка, трассер, попадание.
    pub effects: Vec<String>,
}

/// Все атакующие строки техники в порядке имени.
#[must_use]
pub fn shooters(assets: &Assets) -> Vec<Shooter> {
    let tables = PeopleTables::load(assets).expect("people.txt/tech.txt читаются");
    tables
        .tech
        .values()
        .filter_map(|tech| {
            let damage: Vec<(i32, String)> = [&tech.basic_damage, &tech.additional_damage]
                .into_iter()
                .filter(|d| d.amount > 0)
                .map(|d| (d.amount, format!("{:?}", d.damage_type)))
                .collect();
            (tech.range > 0.0 && !damage.is_empty()).then(|| Shooter {
                sys_name: tech.sys_name.clone(),
                name: tech.name.clone(),
                robot: tech.kind == TechKind::Robot,
                range: tech.range,
                radius: tech.radius,
                damage,
                shot_sound: tech.shot_sound.clone(),
                effects: [&tech.flash_effect, &tech.trace_effect, &tech.hit_effect]
                    .into_iter()
                    .filter(|name| !name.is_empty() && name.as_str() != "-")
                    .cloned()
                    .collect(),
            })
        })
        .collect()
}

/// Чья сторона у стрелка.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Враг игрока, стреляет по отряду — дверь ИИ (`AiWorld::fire`).
    Enemy,
    /// Враг, взломанный Хакером тем же путём, что левый клик в режиме взлома; приказ кликом игрока.
    Hacked,
}

impl State {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            State::Enemy => "враг",
            State::Hacked => "взломан",
        }
    }
}

/// Цель дуэли.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    /// Полицейский без брони.
    Bare,
    /// Полицейский в броне `armor_2`.
    Armored,
    /// Вражеская техника: боевой робот `cyber_spider` (`tech.txt`, броня strike, 110 ОЗ).
    Vehicle,
}

impl TargetKind {
    pub const ALL: [TargetKind; 3] = [TargetKind::Bare, TargetKind::Armored, TargetKind::Vehicle];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            TargetKind::Bare => "человек без брони",
            TargetKind::Armored => "человек в броне",
            TargetKind::Vehicle => "техника",
        }
    }
}

/// Пустая строка спавна: ячейки предметов пусты, зона — первый регион сетки (её подставит шов).
#[must_use]
pub fn row(section: Section, people: &str, team: &str, record: usize) -> SpawnEntry {
    SpawnEntry {
        section,
        people: people.to_owned(),
        phase: Vec::new(),
        zone: String::new(),
        quantity: 1,
        label: String::new(),
        direction: "3".to_owned(),
        team: team.to_owned(),
        hands: ItemCell::Empty,
        implants: ItemCell::Empty,
        backpack: ItemCell::Empty,
        body: ItemCell::Empty,
        head: ItemCell::Empty,
        knee_left: ItemCell::Empty,
        knee_right: ItemCell::Empty,
        dont_spawn_if_no_space: false,
        record,
    }
}

/// Строка цели нужного вида на стороне `team`. Метка ИИ `p_p` — та же, что у полицейских `police_dept`: из неё тело получает фракцию `police` (`PopulationPlacement::subteam`), а враждебность (`sub_5767A0`) считается по фракциям, не по стороне.
#[must_use]
pub fn target_row(kind: TargetKind, team: &str, record: usize) -> SpawnEntry {
    match kind {
        TargetKind::Bare => {
            let mut entry = row(Section::People, "police", team, record);
            entry.label = "p_p".to_owned();
            entry
        }
        TargetKind::Armored => {
            let mut entry = row(Section::People, "police", team, record);
            entry.label = "p_p".to_owned();
            entry.body = ItemCell::Fixed("armor_2".to_owned());
            entry
        }
        // Техника-цель — вражеский боевой робот (`cyber_spider`, метка `pt_p` патрульной техники полиции). Пустая машина (`police_car`) не годится: без экипажа её слово стороны — «ничья», и враждебной она не считается никому (клик по ней не даёт менеджера атаки).
        TargetKind::Vehicle => {
            let mut entry = row(Section::Vehicles, "cyber_spider", team, record);
            entry.label = "pt_p".to_owned();
            entry
        }
    }
}
