//! `logic_enemy_detector` → отношения фракций порта.
//!
//! Оригинал хранит граф целиком числами (кто чей враг и друг после всех `alignment(...)` скриптов),
//! порт — свежую таблицу `alignment.txt` плюс список выставленных скриптом пар
//! ([`SaveAlignment`]). Перевод: из таблицы строится исходный граф, и каждая пара, чьё отношение в
//! сейве иное, записывается переопределением.

use super::chunks::EnemyDetector;
use crate::logic::alignment::{Alignment, Relation};
use crate::logic::session::saves::{SaveAlignment, SaveEnemyDetector};
use std::collections::BTreeMap;

/// Результат перевода.
#[derive(Debug, Default)]
pub struct Converted {
    pub overrides: Vec<SaveAlignment>,
    pub runtime: SaveEnemyDetector,
    pub notes: Vec<String>,
}

fn contains(map: &[(u32, Vec<u32>)], key: u32, value: u32) -> bool {
    map.iter()
        .find(|(k, _)| *k == key)
        .is_some_and(|(_, set)| set.contains(&value))
}

/// Отношение `a → b` в сейве: друг сильнее врага (как у писателя `sub_577D30`).
fn saved_relation(detector: &EnemyDetector, a: u32, b: u32) -> Relation {
    if contains(&detector.friends, a, b) {
        Relation::Friend
    } else if contains(&detector.enemies, a, b) {
        Relation::Enemy
    } else {
        Relation::Neutral
    }
}

/// Перевести. `base` — свежий граф из `alignment.txt`.
#[must_use]
pub fn convert(detector: &EnemyDetector, base: &Alignment) -> Converted {
    let mut out = Converted::default();
    let ids: BTreeMap<&str, u32> = detector
        .names
        .iter()
        .map(|(name, id)| (name.as_str(), *id))
        .collect();
    let names: BTreeMap<u32, &str> = detector
        .names
        .iter()
        .map(|(name, id)| (*id, name.as_str()))
        .collect();
    let ordered: Vec<(&str, u32)> = ids.iter().map(|(name, id)| (*name, *id)).collect();
    for (index, (a, a_id)) in ordered.iter().enumerate() {
        for (b, b_id) in &ordered[index..] {
            if a == b {
                continue;
            }
            let forward = saved_relation(detector, *a_id, *b_id);
            let backward = saved_relation(detector, *b_id, *a_id);
            let base_forward = base.writer_relation(a, b);
            let base_backward = base.writer_relation(b, a);
            if forward == base_forward && backward == base_backward {
                continue;
            }
            if forward != backward {
                out.notes.push(format!(
                    "отношение {a} -> {b} и {b} -> {a} в сейве разные; взято первое"
                ));
            }
            let relation = if forward == base_forward {
                backward
            } else {
                forward
            };
            out.overrides.push(SaveAlignment {
                first: (*a).to_owned(),
                second: (*b).to_owned(),
                relation: relation.code(),
            });
        }
    }
    let pairs =
        |map: &[(u32, Vec<u32>)], out: &mut Vec<(String, String)>, notes: &mut Vec<String>| {
            for (key, set) in map {
                for value in set {
                    match (names.get(key), names.get(value)) {
                        (Some(first), Some(second)) => {
                            out.push(((*first).to_owned(), (*second).to_owned()));
                        }
                        _ => notes.push(format!(
                            "враждебность после убийств: номер {key} или {value} без имени"
                        )),
                    }
                }
            }
        };
    pairs(
        &detector.name_to_subteams,
        &mut out.runtime.name_to_subteams,
        &mut out.notes,
    );
    pairs(
        &detector.subteam_to_names,
        &mut out.runtime.subteam_to_names,
        &mut out.notes,
    );
    out
}
