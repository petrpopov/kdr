//! {РЕШ YOLO «Безоружная техника высаживает водителя»} Кого высаживает машина ИИ, у которой
//! кончились патроны.
//!
//! # Оригинал
//!
//! У оригинала такого нет: машина с пустым боезапасом (`sub_5283B0`, код `1`) каждый ход
//! доворачивает на цель, получает отказ фабрики `sub_5B7360` и сдаёт ход. Водителя в машине ИИ
//! движок не держит вовсе: экипаж есть только у машин, в которые сели бойцы.
//!
//! # Правило порта — по данным, без списка имён
//!
//! {ДАН} Сторону и класс машины даёт её строка таблицы спавна: колонка `label` → строка
//! `Scripts/Spawn/ai.txt` (`type`, `subteam`). Все вооружённые машины ИИ трёх игр стоят с меткой
//! класса `*tech`: `pt_p`/`pt_a`/`pt_f` (`patroltech`/`assaulttech`/`fixedtech`, полиция; у ВЗ
//! подкоманда `htpd`), `at_p`/`at_a` (армия), `sst_p`/`sst_a` (Служба безопасности), `not_p`/`not_a`
//! (Новый порядок), `rgt_p` (частная охрана). Машины с меткой `some_label` (`type none`) — стоянка
//! без ИИ, они не стреляют.
//!
//! 1. **Есть ли кому выходить.** {ДАН} `tech.txt`, колонка `capacity`: у всех роботов
//!    (`type = robot`: дроны, пауки, «Горны», Защитник) она `0` — сидеть в них некому, водителя
//!    нет. Высаживают только машины с местами (`type = tech`, `capacity > 0`).
//! 2. **Метка водителя.** Строка `ai.txt` той же подкоманды, чей класс — класс машины без `tech`
//!    (`patroltech` → `patrol`, `assaulttech` → `assault`, `fixedtech` → `fixed`): `pt_p` → `p_p`,
//!    `at_p` → `a_p`, `sst_p` → `ss_p`, `not_a` → `no_a`, `rgt_p` → `rg_p`. Такой строки нет —
//!    первая строка подкоманды с человеческим боевым классом. Нет и её — водителя нет (у ВЗ
//!    подкоманда `liar_t` есть только у роботов).
//! 3. **Кто водитель и что у него в руках.** Строка таблицы спавна с той же подкомандой (по её
//!    `label`), в секции людей, чья строка `people.txt` имеет `type = enemy` (рядовой боец: именные
//!    `antihero`/`hero` не выходят): сперва из таблицы ЭТОЙ карты (с меткой водителя, затем с любой
//!    меткой подкоманды), потом из таблиц всех карт по алфавиту. Берётся первая по файлу; её
//!    `hands`/`implants`/`backpack`/броня — снаряжение водителя (те же ячейки, что разбирает
//!    обычная расстановка).
//!
//! {ДАН} Что правило даёт на поставочных таблицах (вооружённые машины ИИ с местами):
//!
//! | игра | карта: машина (метка) | водитель |
//! |---|---|---|
//! | ремастер | `bar`, `cityhall`, `police_dept`: `rocket_tank_police` (`pt_p`, police) | `p_p`: `police` / `controller` / `controller` |
//! | ремастер | `club_out`, `gigamarket`, `police_dept`: `rocket_tank_army`/`rc_tank` (`sst_p`, s_service) | `ss_p`: `specops` |
//! | ремастер | `crossroad`: `rocket_tank_army` (`sst_p`) | `ss_p`: `agent` |
//! | ремастер | `crossroad`, `spaceport`: `walking_death`/`rocket_tank_army` (`at_p`, army) | `a_p`: `commando` |
//! | ремастер | `crossroad`, `radar`: `walking_death` (`not_p`/`not_a`, new_order) | `no_p`/`no_a`: `specops` |
//! | ВЗ | `c_road44`, `delichi_1`, `gardens`: `rc_tank`/`mortar_tank`/`armored_vechicle` (`pt_a`, htpd) | `p_a`: `police_n` / `police_sniper` |
//! | ВЗ | `plaza`: `armored_vechicle` (`pt_f`, htpd) | `p_f`: `police_n` |
//! | доремастер | `cityhall`, `police_dept`: `rocket_tank_police` (`pt_a`, police) | `p_a`: `police` |
//! | доремастер | `police_dept`: `rc_tank` (`sst_a`) | `ss_a`: `specops` |
//! | доремастер | `crossroad`, `spaceport`: `walking_death`/`rocket_tank_army` (`at_a`) | `a_a`: `commando` |
//! | доремастер | `club_out`, `gigamarket`: `walking_death`/`rc_tank` (`at_a`) | армейцев на карте нет — `commando` из таблиц других карт |
//!
//! Строка водителя переписывается: одна штука, фаза пустая (ставит только этот вызов), метка —
//! из правила 2, сторона (`team`) — машины.

use crate::logic::ai_table::{AiRow, AiTable, Behaviour};
use crate::logic::people::PersonRole;
use crate::logic::spawn::{Section, SpawnEntry};

/// Машина, у которой кончились патроны: что о ней нужно правилу.
#[derive(Debug, Clone, Copy)]
pub struct Machine<'a> {
    /// Класс узла по `ai.txt` (`patroltech` и т. п.).
    pub behaviour: &'a Behaviour,
    /// Подкоманда по `ai.txt` (`police`, `army`, ...).
    pub subteam: &'a str,
    /// `tech.txt::capacity`: сколько мест.
    pub capacity: i32,
    /// Сторона машины — колонка `team` её строки спавна (`enemy`, ...).
    pub team: &'a str,
}

/// Почему водителя нет.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoDriver {
    /// Мест нет (`capacity = 0`, робот): сидеть было некому.
    NoSeats,
    /// Класс машины — не боевая техника (`none`, гражданские классы).
    NotACombatMachine,
    /// В `ai.txt` нет ни одной человеческой боевой строки этой подкоманды.
    NoHumanLabel { subteam: String },
    /// Ни одна таблица спавна не ставит рядового бойца этой подкоманды.
    NoFighterRow { subteam: String },
}

impl std::fmt::Display for NoDriver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NoDriver::NoSeats => write!(formatter, "no seats (tech.txt capacity 0)"),
            NoDriver::NotACombatMachine => write!(formatter, "not a combat machine (ai.txt type)"),
            NoDriver::NoHumanLabel { subteam } => {
                write!(formatter, "ai.txt has no human fighter label of subteam {subteam:?}")
            }
            NoDriver::NoFighterRow { subteam } => write!(
                formatter,
                "no spawn table places an ordinary fighter (people.txt type enemy) of subteam {subteam:?}"
            ),
        }
    }
}

/// Класс человека, соответствующий классу техники (правило 2).
#[must_use]
pub fn human_class_of(machine: &Behaviour) -> Option<Behaviour> {
    match machine {
        Behaviour::FixedTech => Some(Behaviour::Fixed),
        Behaviour::PatrolTech => Some(Behaviour::Patrol),
        Behaviour::AssaultTech => Some(Behaviour::Assault),
        _ => None,
    }
}

fn is_human_fighter(behaviour: &Behaviour) -> bool {
    matches!(
        behaviour,
        Behaviour::Fixed | Behaviour::Patrol | Behaviour::Assault
    )
}

/// Метка водителя (правило 2): строка `ai.txt` той же подкоманды с классом машины без `tech`, иначе первая человеческая боевая строка подкоманды.
pub fn driver_label(ai: &AiTable, machine: &Machine<'_>) -> Result<String, NoDriver> {
    let Some(class) = human_class_of(machine.behaviour) else {
        return Err(NoDriver::NotACombatMachine);
    };
    let same_subteam = |row: &&AiRow| row.subteam == machine.subteam;
    ai.rows()
        .iter()
        .filter(same_subteam)
        .find(|row| row.behaviour == class)
        .or_else(|| {
            ai.rows()
                .iter()
                .filter(same_subteam)
                .find(|row| is_human_fighter(&row.behaviour))
        })
        .map(|row| row.label.clone())
        .ok_or_else(|| NoDriver::NoHumanLabel {
            subteam: machine.subteam.to_owned(),
        })
}

/// Подходит ли строка спавна в водители: секция людей, рядовой боец (`people.txt type = enemy`), метка — человеческий боевой класс той же подкоманды.
fn fighter_row(
    entry: &SpawnEntry,
    ai: &AiTable,
    role_of: &impl Fn(&str) -> Option<PersonRole>,
    subteam: &str,
) -> bool {
    entry.section == Section::People
        && role_of(&entry.people) == Some(PersonRole::Enemy)
        && ai
            .get(&entry.label)
            .is_some_and(|row| row.subteam == subteam && is_human_fighter(&row.behaviour))
}

/// Строка спавна водителя (правила 1–3), уже переписанная: одна штука, пустая фаза, метка водителя, сторона машины. `zone` остаётся от найденной строки — место ставит вызывающий.
/// `level` — таблица карты, `others` — таблицы всех карт по алфавиту (берутся, только если на карте бойца подкоманды нет); `role_of` — колонка `type` строки `people.txt` по `sys_name`.
pub fn driver_row<'a>(
    machine: &Machine<'_>,
    ai: &AiTable,
    role_of: impl Fn(&str) -> Option<PersonRole>,
    level: &'a [SpawnEntry],
    others: impl IntoIterator<Item = &'a SpawnEntry> + Clone,
) -> Result<SpawnEntry, NoDriver> {
    if machine.capacity <= 0 {
        return Err(NoDriver::NoSeats);
    }
    let label = driver_label(ai, machine)?;
    let subteam = machine.subteam;
    let fits = |entry: &&SpawnEntry| fighter_row(entry, ai, &role_of, subteam);
    let same_label = |entry: &&SpawnEntry| entry.label == label;
    let found = level
        .iter()
        .filter(fits)
        .find(same_label)
        .or_else(|| level.iter().find(fits))
        .or_else(|| others.clone().into_iter().filter(fits).find(same_label))
        .or_else(|| others.into_iter().find(fits));
    let Some(found) = found else {
        return Err(NoDriver::NoFighterRow {
            subteam: subteam.to_owned(),
        });
    };
    let mut row = found.clone();
    row.phase = Vec::new();
    row.quantity = 1;
    row.label = label;
    row.team = machine.team.to_owned();
    row.dont_spawn_if_no_space = true;
    Ok(row)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::spawn::SpawnTable;

    const AI: &[u8] = b"label\ttype\tsubteam\r\n\
some_label\tnone\tnone\r\n\
p_f\tfixed\tpolice\r\n\
p_p\tpatrol\tpolice\r\n\
p_a\tassault\tpolice\r\n\
pt_p\tpatroltech\tpolice\r\n\
a_a\tassault\tarmy\r\n\
at_p\tpatroltech\tarmy\r\n\
lt_p\tpatroltech\tliar_t\r\n";

    const HEADER: &str = "people\tphase\tzone\tquantity\tlabel\tdirection\tteam\thands\timplants\tbackpack\tbody\thead\tknee_left\tknee_right\r\n";

    fn table(level: &str, rows: &str) -> SpawnTable {
        SpawnTable::parse(level, format!("{HEADER}{rows}").as_bytes()).expect("таблица")
    }

    fn people(sys_name: &str) -> Option<PersonRole> {
        match sys_name {
            "police" | "police_n" | "commando" => Some(PersonRole::Enemy),
            "john" => Some(PersonRole::Antihero),
            _ => None,
        }
    }

    fn ai() -> AiTable {
        AiTable::parse(AI).expect("ai.txt")
    }

    fn machine<'a>(behaviour: &'a Behaviour, subteam: &'a str, capacity: i32) -> Machine<'a> {
        Machine {
            behaviour,
            subteam,
            capacity,
            team: "enemy",
        }
    }

    #[test]
    fn the_driver_label_is_the_machine_class_without_tech_in_the_same_subteam() {
        let class = Behaviour::PatrolTech;
        assert_eq!(
            driver_label(&ai(), &machine(&class, "police", 2)).as_deref(),
            Ok("p_p")
        );
        // У армии в таблице нет `a_p`: первая человеческая боевая строка подкоманды.
        assert_eq!(
            driver_label(&ai(), &machine(&class, "army", 2)).as_deref(),
            Ok("a_a")
        );
        assert_eq!(
            driver_label(&ai(), &machine(&class, "liar_t", 2)),
            Err(NoDriver::NoHumanLabel {
                subteam: "liar_t".to_owned()
            })
        );
    }

    #[test]
    fn a_robot_has_nobody_inside() {
        let class = Behaviour::PatrolTech;
        let level = table(
            "x",
            "police\t0\tz\t1\tp_p\t1\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n",
        );
        assert_eq!(
            driver_row(
                &machine(&class, "police", 0),
                &ai(),
                people,
                &level.entries,
                []
            ),
            Err(NoDriver::NoSeats)
        );
    }

    #[test]
    fn the_driver_is_the_first_ordinary_fighter_of_the_subteam_on_this_level() {
        let class = Behaviour::PatrolTech;
        // Именной `john` (antihero) пропущен, `p_a` уступает строке с меткой водителя `p_p`.
        let level = table(
            "x",
            "john\t0\tz\t1\tp_p\t1\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n\
police_n\t0\tz\t3\tp_a\t1\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n\
police\t0.1\tz\t2\tp_p\t1\tenemy\tpenta6_normal\t-\t-\t-\t-\t-\t-\r\n",
        );
        let row = driver_row(
            &machine(&class, "police", 2),
            &ai(),
            people,
            &level.entries,
            [],
        )
        .expect("водитель");
        assert_eq!(row.people, "police");
        assert_eq!(row.label, "p_p");
        assert_eq!(row.quantity, 1);
        assert!(row.phase.is_empty());
        assert_eq!(row.team, "enemy");
        assert_eq!(
            row.hands,
            crate::logic::spawn::ItemCell::Fixed("penta6_normal".to_owned())
        );
    }

    #[test]
    fn without_a_fighter_on_this_level_other_levels_are_asked() {
        let class = Behaviour::PatrolTech;
        let level = table(
            "x",
            "police\t0\tz\t1\tp_p\t1\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n",
        );
        let other = table(
            "y",
            "commando\t0\tz\t1\ta_a\t1\tenemy\t-\t-\t-\t-\t-\t-\t-\r\n",
        );
        let row = driver_row(
            &machine(&class, "army", 2),
            &ai(),
            people,
            &level.entries,
            other.entries.iter(),
        )
        .expect("водитель из другой карты");
        assert_eq!(row.people, "commando");
        let none = driver_row(
            &machine(&class, "army", 2),
            &ai(),
            people,
            &level.entries,
            [],
        );
        assert_eq!(
            none,
            Err(NoDriver::NoFighterRow {
                subteam: "army".to_owned()
            })
        );
    }
}
