//! `logic_players` — игроки кольца ходов и деревья узлов ИИ (`sub_556E90`): семь ячеек, в
//! каждой байт «есть», класс игрока и его тело (`HumanPlayer` — слово; `EnemyPlayer` — слово и
//! `EnemyRoot` с подкомандами; `CivilianPlayer` — слово и `CivilRoot` с узлами гражданских).
//! Раскладки узлов сняты с писателей (`sub_596620`, `sub_59F5B0`, `sub_5AABF0`, `sub_59CAC0`,
//! `sub_5A4100`, `sub_597F40`, `sub_5981F0`, `sub_597CF0`, `sub_598390`, `sub_523B40`) и сверены с
//! пятью настоящими сейвами.
//!
//! Отряд игрока в этом куске НЕ лежит: бойцы отряда — тела реестра стороны игрока
//! ([`super::entities`]); здесь только очередь ходов и память узлов ИИ.

use super::super::SaveError;
use super::fields::{format_error, Fields};

/// Узел дерева ИИ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// Подкоманда: имя и дети.
    Subteam { name: String, children: Vec<Node> },
    /// `PatrolEnemyNode`: 4 слова, 8 слов, байт, 5 слов.
    Patrol {
        words: Vec<u32>,
        flag: u8,
        tail: Vec<u32>,
    },
    /// `PatrolTechEnemyNode`: 9 слов, байт, 5 слов.
    PatrolTech {
        words: Vec<u32>,
        flag: u8,
        tail: Vec<u32>,
    },
    /// `AssaultTechEnemyNode`: раскладка та же, что у `PatrolTechEnemyNode` (`sub_5AABF0`).
    AssaultTech {
        words: Vec<u32>,
        flag: u8,
        tail: Vec<u32>,
    },
    /// `BusNode` (`sub_597E60`): три слова и вложенный маршрут (`SimpleBusRoute` — одна строка).
    Bus {
        words: [u32; 3],
        route_class: String,
        route: String,
    },
    /// `FixedEnemyNode`: 13 слов.
    Fixed { words: Vec<u32> },
    /// `AssaultEnemyNode`: 11 слов, байт, 6 слов, строка, пары слов.
    Assault {
        words: Vec<u32>,
        flag: u8,
        tail: Vec<u32>,
        text: String,
        pairs: Vec<(u32, u32)>,
    },
    /// `CivilianNode` с точками обхода `CircleCheckPoints`.
    Civilian {
        words: Vec<u32>,
        flag: u8,
        tail: Vec<u32>,
        /// Семь слов `CircleCheckPoints` (`sub_523B40`).
        points: [u32; 7],
    },
    /// `IndifferentNode`: два слова.
    Indifferent { words: [u32; 2] },
    /// `AdvertisingBotNode`: 9 слов.
    AdvertisingBot { words: Vec<u32> },
    /// `TradingBotNode`: 11 слов.
    TradingBot { words: Vec<u32> },
}

/// Игрок кольца.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Player {
    Human {
        word: u32,
    },
    Enemy {
        word: u32,
        roots: Vec<(String, Node)>,
    },
    Civilian {
        word: u32,
        nodes: Vec<Node>,
    },
}

/// Кусок целиком.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Players {
    pub top: u32,
    pub slots: Vec<Option<Player>>,
}

fn words(fields: &mut Fields<'_>, count: usize) -> Result<Vec<u32>, SaveError> {
    (0..count).map(|_| fields.u32()).collect()
}

fn read_node(fields: &mut Fields<'_>, class: &str) -> Result<Node, SaveError> {
    Ok(match class {
        "SubteamNode" => {
            let name = fields.string()?;
            let count = fields.u32()? as usize;
            let mut children = Vec::with_capacity(count);
            for _ in 0..count {
                let class = fields.string()?;
                children.push(read_node(fields, &class)?);
            }
            Node::Subteam { name, children }
        }
        "PatrolEnemyNode" => Node::Patrol {
            words: words(fields, 12)?,
            flag: fields.u8()?,
            tail: words(fields, 5)?,
        },
        "PatrolTechEnemyNode" => Node::PatrolTech {
            words: words(fields, 9)?,
            flag: fields.u8()?,
            tail: words(fields, 5)?,
        },
        "AssaultTechEnemyNode" => Node::AssaultTech {
            words: words(fields, 9)?,
            flag: fields.u8()?,
            tail: words(fields, 5)?,
        },
        "BusNode" => {
            let words = [fields.u32()?, fields.u32()?, fields.u32()?];
            let route_class = fields.string()?;
            if route_class != "SimpleBusRoute" {
                return Err(format_error(format!(
                    "у BusNode ожидался SimpleBusRoute, а не {route_class}"
                )));
            }
            Node::Bus {
                words,
                route_class,
                route: fields.string()?,
            }
        }
        "FixedEnemyNode" => Node::Fixed {
            words: words(fields, 13)?,
        },
        "AssaultEnemyNode" => {
            let w = words(fields, 11)?;
            let flag = fields.u8()?;
            let tail = words(fields, 6)?;
            // Игра 2002 года (`sub_527840`) строку и пары не пишет: они появились позже.
            let (text, pairs) = if fields.version() > super::fields::GAME_2002_VERSION {
                let text = fields.string()?;
                let count = fields.u32()? as usize;
                let mut pairs = Vec::with_capacity(count);
                for _ in 0..count {
                    pairs.push((fields.u32()?, fields.u32()?));
                }
                (text, pairs)
            } else {
                (String::new(), Vec::new())
            };
            Node::Assault {
                words: w,
                flag,
                tail,
                text,
                pairs,
            }
        }
        "CivilianNode" => {
            let w = words(fields, 4)?;
            let flag = fields.u8()?;
            let tail = words(fields, 4)?;
            let inner = fields.string()?;
            if inner != "CircleCheckPoints" {
                return Err(format_error(format!(
                    "у CivilianNode ожидался CircleCheckPoints, а не {inner}"
                )));
            }
            let mut points = [0_u32; 7];
            for slot in &mut points {
                *slot = fields.u32()?;
            }
            Node::Civilian {
                words: w,
                flag,
                tail,
                points,
            }
        }
        "IndifferentNode" => Node::Indifferent {
            words: [fields.u32()?, fields.u32()?],
        },
        "AdvertisingBotNode" => Node::AdvertisingBot {
            words: words(fields, 9)?,
        },
        "TradingBotNode" => Node::TradingBot {
            words: words(fields, 11)?,
        },
        other => {
            return Err(format_error(format!(
                "узел ИИ {other} неизвестен (на {:#x})",
                fields.position()
            )))
        }
    })
}

/// Разобрать `logic_players`.
///
/// # Errors
/// Раскладка не сошлась.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn decode(bytes: &[u8]) -> Result<Players, SaveError> {
    decode_versioned(bytes, super::fields::CURRENT_VERSION)
}

/// То же для архива версии `version`.
///
/// # Errors
/// Раскладка не сошлась.
pub fn decode_versioned(bytes: &[u8], version: u32) -> Result<Players, SaveError> {
    let mut fields = Fields::new(bytes, "logic_players").with_version(version);
    let top = fields.u32()?;
    let count = if version > super::fields::GAME_2002_VERSION {
        7
    } else {
        3
    }; // игра 2002: три игрока (`sub_578EB0`)
    let mut slots = Vec::with_capacity(count);
    for _ in 0..count {
        if !fields.flag()? {
            slots.push(None);
            continue;
        }
        let class = fields.string()?;
        slots.push(Some(match class.as_str() {
            "HumanPlayer" => Player::Human {
                word: fields.u32()?,
            },
            "EnemyPlayer" => {
                let word = fields.u32()?;
                let count = fields.u32()? as usize;
                let mut roots = Vec::with_capacity(count);
                for _ in 0..count {
                    let key = fields.string()?;
                    let class = fields.string()?;
                    roots.push((key, read_node(&mut fields, &class)?));
                }
                Player::Enemy { word, roots }
            }
            "CivilianPlayer" => {
                let word = fields.u32()?;
                let mut nodes = Vec::new();
                while fields.u32()? != 0 {
                    let class = fields.string()?;
                    nodes.push(read_node(&mut fields, &class)?);
                }
                Player::Civilian { word, nodes }
            }
            other => return Err(format_error(format!("игрок {other} неизвестен"))),
        }));
    }
    fields.finish()?;
    Ok(Players { top, slots })
}
