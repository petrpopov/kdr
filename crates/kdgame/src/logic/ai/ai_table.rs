//! `Scripts/Spawn/ai.txt`: какое поведение получает порождённое тело и в какой подкоманде оно воюет.
//!
//! Соединение уже установлено (разведка, 2026-08-06): колонка `label` самой таблицы спавна — ключ в эту таблицу. Измерено на поставляемом корпусе: из 52 различных значений `label` во всех `Scripts/Spawn/*.txt` **51 присутствуют здесь**; единственный промах — литеральная строка `label`, заголовок, повторно вставленный внутрь файла данных.
//!
//! # Две фабрики узлов, два разных правила строк
//!
//! `sub_552FF0` и `sub_5526E0` превращают строку `type` в `AINode`. Для врагов сравнение ТОЧНОЕ. Для гражданских строка **токенизируется**, так что `randomNPC(4)` и `bus(train01)` — имя плюс аргумент. Неизвестная строка **молча** не создаёт узел: в `spawnerr.log` не попадает ничего.
//! Движок знает ещё седьмой тип, `seeker_<name>`, который не использует ни одна поставляемая строка КДР.
//!
//! Модуль только ЧИТАЕТ таблицу и классифицирует строки; узлов не строит и поведения не решает. Само дерево поведения — следующая задача.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::logic::table::{Table, TableError, TableErrorKind};

/// Одна ячейка `type`, уже классифицированная. Токенизированные формы несут аргумент.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Behaviour {
    /// Вообще нет ИИ: поставляемая строка `none`.
    None,
    Fixed,
    Patrol,
    Assault,
    FixedTech,
    PatrolTech,
    AssaultTech,
    Indifferent,
    Alarmist,
    /// `t_bot`: торговый бот.
    TradingBot,
    /// `r_bot`: ремонтный бот.
    RepairBot,
    /// `a_bot`: рекламный бот. Ни одна поставляемая строка не использует, но движок тип знает.
    AdvertisingBot,
    /// `randomNPC(<n>)`, токенизировано: имя плюс один целый аргумент.
    RandomNpc(i32),
    /// `bus(<name>)`, токенизировано: имя плюс один строковый аргумент.
    Bus(String),
    /// `seeker_<name>`: движок знает, ни одна поставляемая строка не использует.
    Seeker(String),
    /// Строка, которой не знает ни одна фабрика. Оригинал не создаёт для неё узел и молчит; порт хранит текст, чтобы вызывающий мог сообщить.
    Unknown(String),
}

impl Behaviour {
    /// Классифицировать одну ячейку `type`. Не падает: нераспознанная строка становится [`Behaviour::Unknown`], как у оригинала (узел не создаётся, тишина).
    ///
    /// ⚠️ **Один классификатор на две фабрики.** У оригинала их две: вражеская сравнивает строки ТОЧНО, гражданская токенизирует. Здесь оба правила применяются к каждой ячейке, поэтому `randomNPC(4)` в строке врага классифицируется здесь, а в оригинале не дало бы узла вовсе. В поставляемом корпусе такого нет,
    /// а различить их может только вызывающий, знающий, в какой фабрике он стоит: такого вызывающего у модуля пока нет.
    #[must_use]
    pub fn classify(cell: &str) -> Behaviour {
        // Сначала точное совпадение: без свёртывания регистра.
        if let Some(exact) = match cell {
            "none" => Some(Behaviour::None),
            "fixed" => Some(Behaviour::Fixed),
            "patrol" => Some(Behaviour::Patrol),
            "assault" => Some(Behaviour::Assault),
            "fixedtech" => Some(Behaviour::FixedTech),
            "patroltech" => Some(Behaviour::PatrolTech),
            "assaulttech" => Some(Behaviour::AssaultTech),
            "indifferent" => Some(Behaviour::Indifferent),
            "alarmist" => Some(Behaviour::Alarmist),
            "t_bot" => Some(Behaviour::TradingBot),
            "r_bot" => Some(Behaviour::RepairBot),
            "a_bot" => Some(Behaviour::AdvertisingBot),
            _ => None,
        } {
            return exact;
        }

        // Токенизированная форма: `name(argument)`.
        if let Some(open) = cell.find('(') {
            if cell.ends_with(')') {
                let name = &cell[..open];
                let arg = &cell[open + 1..cell.len() - 1];
                match name {
                    "randomNPC" => match arg.parse::<i32>() {
                        Ok(n) => return Behaviour::RandomNpc(n),
                        Err(_) => return Behaviour::Unknown(cell.to_owned()),
                    },
                    "bus" => return Behaviour::Bus(arg.to_owned()),
                    _ => return Behaviour::Unknown(cell.to_owned()),
                }
            }
        }

        // Префиксная форма: `seeker_<name>`.
        if let Some(suffix) = cell.strip_prefix("seeker_") {
            if !suffix.is_empty() {
                return Behaviour::Seeker(suffix.to_owned());
            }
            return Behaviour::Unknown(cell.to_owned());
        }

        Behaviour::Unknown(cell.to_owned())
    }
}

/// Одна строка `ai.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiRow {
    pub label: String,
    pub behaviour: Behaviour,
    /// `subteam` дословно. `"none"` — настоящее поставляемое значение и НЕ превращается в `Option::None`.
    pub subteam: String,
}

/// Вся таблица, индексированная по `label`.
#[derive(Debug, Clone, Default)]
pub struct AiTable {
    rows: Vec<AiRow>,
    by_label: BTreeMap<String, usize>,
}

impl AiTable {
    /// Разобрать таблицу из сырых байт файла.
    pub fn parse(bytes: &[u8]) -> Result<Self, TableError> {
        let table = Table::parse("ai.txt", bytes)?;
        // Заголовок проверяется один раз, чтобы переименованная колонка падала даже на таблице вовсе без строк данных: до `Row::required` в этом случае не дошло бы.
        for column in ["label", "type", "subteam"] {
            if table.column_index(column).is_none() {
                return Err(TableError {
                    table: "ai.txt".to_owned(),
                    record: None,
                    kind: TableErrorKind::NoSuchColumn {
                        column: column.to_owned(),
                    },
                });
            }
        }

        let mut rows: Vec<AiRow> = Vec::new();
        let mut by_label: BTreeMap<String, usize> = BTreeMap::new();

        for row in table.rows() {
            // Короткая запись — ошибка, а не пустая ячейка: `crate::logic::alignment` читает тот же корпус так же, а молча пустой `label` вошёл бы в индекс.
            let label = row.required("label")?.to_owned();
            let behaviour = Behaviour::classify(row.required("type")?);
            let subteam = row.required("subteam")?.to_owned();

            let index = rows.len();
            // В индексе побеждает первое вхождение.
            by_label.entry(label.clone()).or_insert(index);

            rows.push(AiRow {
                label,
                behaviour,
                subteam,
            });
        }

        Ok(AiTable { rows, by_label })
    }

    /// Строка, которую выбирает ячейка `label` таблицы спавна, или `None`, когда такой метки в таблице нет.
    #[must_use]
    pub fn get(&self, label: &str) -> Option<&AiRow> {
        self.by_label.get(label).map(|&index| &self.rows[index])
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Обход всех строк в порядке файла, включая дубликаты, недостижимые через [`get`](Self::get).
    pub fn rows(&self) -> impl ExactSizeIterator<Item = &AiRow> {
        self.rows.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Помощник: собрать минимальный байтовый литерал ai.txt.
    fn ai_bytes(body: &[u8]) -> Vec<u8> {
        let mut buf = b"label\ttype\tsubteam\r\n".to_vec();
        buf.extend_from_slice(body);
        buf
    }

    #[test]
    fn classify_exact_none() {
        assert_eq!(Behaviour::classify("none"), Behaviour::None);
    }
    #[test]
    fn classify_exact_fixed() {
        assert_eq!(Behaviour::classify("fixed"), Behaviour::Fixed);
    }
    #[test]
    fn classify_exact_patrol() {
        assert_eq!(Behaviour::classify("patrol"), Behaviour::Patrol);
    }
    #[test]
    fn classify_exact_assault() {
        assert_eq!(Behaviour::classify("assault"), Behaviour::Assault);
    }
    #[test]
    fn classify_exact_fixedtech() {
        assert_eq!(Behaviour::classify("fixedtech"), Behaviour::FixedTech);
    }
    #[test]
    fn classify_exact_patroltech() {
        assert_eq!(Behaviour::classify("patroltech"), Behaviour::PatrolTech);
    }
    #[test]
    fn classify_exact_assaulttech() {
        assert_eq!(Behaviour::classify("assaulttech"), Behaviour::AssaultTech);
    }
    #[test]
    fn classify_exact_indifferent() {
        assert_eq!(Behaviour::classify("indifferent"), Behaviour::Indifferent);
    }
    #[test]
    fn classify_exact_alarmist() {
        assert_eq!(Behaviour::classify("alarmist"), Behaviour::Alarmist);
    }
    #[test]
    fn classify_exact_t_bot() {
        assert_eq!(Behaviour::classify("t_bot"), Behaviour::TradingBot);
    }
    #[test]
    fn classify_exact_r_bot() {
        assert_eq!(Behaviour::classify("r_bot"), Behaviour::RepairBot);
    }
    #[test]
    fn classify_exact_a_bot() {
        assert_eq!(Behaviour::classify("a_bot"), Behaviour::AdvertisingBot);
    }

    #[test]
    fn classify_case_sensitive() {
        assert_ne!(Behaviour::classify("Fixed"), Behaviour::Fixed);
        assert!(matches!(
            Behaviour::classify("Fixed"),
            Behaviour::Unknown(_)
        ));
    }

    #[test]
    fn classify_trailing_space_is_unknown() {
        assert!(matches!(
            Behaviour::classify("fixed "),
            Behaviour::Unknown(_)
        ));
    }

    #[test]
    fn classify_prefix_not_matching() {
        assert!(matches!(
            Behaviour::classify("fixedtec"),
            Behaviour::Unknown(_)
        ));
    }

    #[test]
    fn classify_fixedtech_not_fixed() {
        assert_ne!(Behaviour::classify("fixedtech"), Behaviour::Fixed);
    }

    #[test]
    fn classify_random_npc_zero() {
        assert_eq!(Behaviour::classify("randomNPC(0)"), Behaviour::RandomNpc(0));
    }

    #[test]
    fn classify_random_npc_100() {
        assert_eq!(
            Behaviour::classify("randomNPC(100)"),
            Behaviour::RandomNpc(100)
        );
    }

    #[test]
    fn classify_random_npc_negative() {
        assert_eq!(
            Behaviour::classify("randomNPC(-1)"),
            Behaviour::RandomNpc(-1)
        );
    }

    #[test]
    fn classify_random_npc_abc_is_unknown() {
        let result = Behaviour::classify("randomNPC(abc)");
        assert!(matches!(result, Behaviour::Unknown(_)));
        assert_ne!(result, Behaviour::RandomNpc(0));
    }

    #[test]
    fn classify_random_npc_empty_parens_is_unknown() {
        let result = Behaviour::classify("randomNPC()");
        assert!(matches!(result, Behaviour::Unknown(_)));
        assert_ne!(result, Behaviour::RandomNpc(0));
    }

    #[test]
    fn classify_bus_train01() {
        assert_eq!(
            Behaviour::classify("bus(train01)"),
            Behaviour::Bus("train01".to_owned())
        );
    }

    #[test]
    fn classify_bus_train02() {
        assert_eq!(
            Behaviour::classify("bus(train02)"),
            Behaviour::Bus("train02".to_owned())
        );
    }

    #[test]
    fn classify_seeker_boss() {
        assert_eq!(
            Behaviour::classify("seeker_boss"),
            Behaviour::Seeker("boss".to_owned())
        );
    }

    #[test]
    fn classify_seeker_empty_name() {
        let result = Behaviour::classify("seeker_");
        assert_eq!(result, Behaviour::Unknown("seeker_".to_owned()));
    }

    #[test]
    fn parse_table_and_lookup() {
        let input = ai_bytes(
            b"some_label\tnone\tnone\r\n\
              p_f\tfixed\tpolice\r\n\
              p_p\tpatrol\tpolice\r\n\
              pt_a\tassaulttech\tpolice\r\n\
              china_train1\tbus(train01)\tnone\r\n\
              china_train2\tbus(train02)\tnone\r\n",
        );
        let table = AiTable::parse(&input).expect("parse");
        assert_eq!(table.len(), 6);

        let pf = table.get("p_f").expect("p_f exists");
        assert_eq!(pf.behaviour, Behaviour::Fixed);
        assert_eq!(pf.subteam, "police");

        let ch = table.get("china_train1").expect("china_train1 exists");
        assert_eq!(ch.behaviour, Behaviour::Bus("train01".to_owned()));
        assert_eq!(ch.subteam, "none");
    }

    #[test]
    fn subteam_none_is_verbatim_string() {
        let input = ai_bytes(b"some_label\tnone\tnone\r\n");
        let table = AiTable::parse(&input).expect("parse");
        let row = table.get("some_label").expect("exists");
        assert_eq!(row.subteam, "none");
    }

    #[test]
    fn unknown_label_returns_none() {
        let input = ai_bytes(b"some_label\tnone\tnone\r\n");
        let table = AiTable::parse(&input).expect("parse");
        assert!(table.get("no such label").is_none());
    }

    #[test]
    fn duplicate_label_first_wins() {
        let input = ai_bytes(b"x\tfixed\tpolice\r\nx\tpatrol\tarmy\r\n");
        let table = AiTable::parse(&input).expect("parse");
        assert_eq!(table.len(), 2);

        let row = table.get("x").expect("x exists");
        assert_eq!(row.subteam, "police");
        assert_eq!(row.behaviour, Behaviour::Fixed);
    }

    #[test]
    fn empty_type_is_unknown_not_none() {
        let result = Behaviour::classify("");
        assert_ne!(result, Behaviour::None);
        assert!(matches!(result, Behaviour::Unknown(ref s) if s.is_empty()));
    }
}
