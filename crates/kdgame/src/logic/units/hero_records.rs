//! Записи героев: что тело героя оставляет после себя, уходя из реестра, и что получает обратно
//! новое тело того же имени. ≙ синглтон `sub_57C3E0` (`unk_710F04`, хеш-карта по имени
//! `HumanInfo`).
//!
//! # Устройство оригинала
//!
//! * **Кто.** Только люди с колонкой `type` = `hero` (`1`) или `antihero` (`4`): `{ДИЗ 0x512CEB}
//!   cmp dword [eax+0x1a8], 1` / `{ДИЗ 0x512CF4} cmp dword [eax+0x1a8], 4` в деструкторе
//!   `HumanEntity` (`sub_512CB0`), те же два сравнения — в спавнере (`sub_54C000`) и в
//!   конструкторах блоков характеристик (`sub_511B70`, `sub_511DF0`).
//! * **Запись — в деструкторе** (`sub_512CB0` → `sub_57C640`): любое удаление тела героя из
//!   реестра (`disappear`, снятие погибшего, сносы смены карты) перезаписывает его запись:
//!   * имена имплантов группы `6`;
//!   * предметы групп `1, 2, 3, 4, 5, 7` целиком (сериализованные, с патронами и зарядами) парами
//!     «группа, предмет»;
//!   * блок B (максимумы: база + прокачка, `+80` контекста) и из блока A (`+76`) уровень, опыт,
//!     свободные очки и звание (`+68` записи = `sub_5166A0`).
//! * **Чтение — при постройке тела** (`sub_54C000`, ветка `sub_57C2B0(имя) != 0`):
//!   * каждая из групп `1, 2, 3, 4, 5, 7`, оказавшаяся ПУСТОЙ после колонок спавна, получает
//!     предметы записи (`sub_516F50`); непустая группа остаётся при своём;
//!   * имплант записи, которого нет среди имплантов спавна, создаётся по имени и ставится;
//!     лишние импланты спавна остаются;
//!   * блок A (`sub_511DF0`, `{ДИЗ 0x511E49..0x511EAB}`): действующие характеристики = блок B
//!     записи (то есть здоровье полное, мораль полная, ран нет), уровень, опыт и очки — из записи;
//!     начисление `base_levelup` (`{ДИЗ 0x511EF3..0x511F07}`) обходится прыжком `0x511EAB`.
//!   * Итоговые очки хода считаются ПОСЛЕ вставки предметов (`sub_51FCC0(A, sub_5165F0(B))`).
//! * **Жизнь хранилища**: одна игра. Разбор игры (`sub_510110`) сначала сносит все тела
//!   (`sub_50B960`, записи пишутся), затем чистит карту (`sub_57C460` → `sub_57C070`).
//!
//! # Отступления порта
//!
//! * Записи едут в сейве порта куском `SaveData::hero_records` (у оригинала — хвост `game_logic`, `sub_57B220`); при загрузке `replace_all` ставит их целиком. Ростер героев (`crate::logic::squad::roster`) — отдельное состояние.
//! * Импланты хранятся предметами, а не именами; восстанавливается всё равно по имени и только
//!   недостающее, как у оригинала.
//! * Блок B у порта — база `people.txt` плюс [`PopulationPlacement::levelup`] и `health.max`;
//!   запись несёт ровно эти две величины, остальное блока B порт берёт из строки заново.

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;

use crate::logic::carried::Carried;
use crate::logic::death::{Group, Inventory};
use crate::logic::experience::Experience;
use crate::logic::levelup;
use crate::logic::people::PersonRole;
use crate::logic::placement::PopulationPlacement;
use crate::logic::spawn::Section;

/// Группы, чьи предметы запись несёт целиком, в порядке массива `sub_57C640` (`v75 = {1,2,3,4,5,7}`).
pub const RECORDED_GROUPS: [Group; 6] = [
    Group::Head,
    Group::Body,
    Group::Hands,
    Group::KneeLeft,
    Group::KneeRight,
    Group::Backpack,
];

/// Запись одного героя.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeroRecord {
    /// Группа `6` — по имени (`sub_537F80`).
    pub implants: Vec<Carried>,
    /// Группы [`RECORDED_GROUPS`]: предметы в порядке обхода группы.
    pub items: Vec<(Group, Carried)>,
    /// Блок B порта: применённая прокачка.
    pub levelup: [i32; levelup::TRAIT_COUNT],
    /// Блок B порта: максимум здоровья (прокачка HP растит его напрямую).
    pub health_max: Option<i32>,
    /// Из блока A: уровень, опыт, свободные очки. Мораль берётся из блока B (максимум), поэтому здесь не хранится.
    pub experience: Option<Experience>,
    /// Звание ≙ слово `+0x44` записи (`sub_57C640`: `+68 = sub_5166A0(тело)`), назад — в блок A
    /// (`{ДИЗ 0x511EA6: mov eax, [edx+0x44]; mov [esi], eax}`, `sub_511DF0`). `None` — запись из
    /// сейва порта, где звания ещё не было: тело оставляет звание строки `people.txt`.
    #[serde(default)]
    pub rank: Option<i32>,
}

/// Ведёт ли тело запись: человек с ролью `hero`/`antihero` (`HumanInfo+0x1A8` ∈ {1, 4}).
#[must_use]
pub fn keeps_record(section: Section, role: Option<PersonRole>) -> bool {
    section == Section::People && matches!(role, Some(PersonRole::Hero | PersonRole::Antihero))
}

impl HeroRecord {
    /// ≙ `sub_57C640`: снимок уходящего тела.
    #[must_use]
    pub fn capture(placement: &PopulationPlacement) -> Self {
        let implants = placement
            .inventory
            .iter_group(Group::Implants)
            .map(|(_, item)| item.clone())
            .collect();
        let items = RECORDED_GROUPS
            .iter()
            .flat_map(|&group| {
                placement
                    .inventory
                    .iter_group(group)
                    .map(move |(_, item)| (group, item.clone()))
            })
            .collect();
        HeroRecord {
            implants,
            items,
            levelup: placement.levelup,
            health_max: placement.health.map(|health| health.max),
            experience: placement.experience,
            rank: Some(placement.rank),
        }
    }

    /// Половина `sub_54C000` про предметы: пустые группы — из записи, недостающие импланты — по имени.
    /// Возвращает, сколько предметов легло.
    pub fn restore_inventory(&self, inventory: &mut Inventory<Carried>) -> usize {
        let mut placed = 0;
        for group in RECORDED_GROUPS {
            if inventory.iter_group(group).next().is_some() {
                continue;
            }
            for (_, item) in self.items.iter().filter(|(g, _)| *g == group) {
                if inventory.insert(group, item.clone()).is_ok() {
                    placed += 1;
                }
            }
        }
        // Каждое имя записи ищет СВОЙ, ещё не сопоставленный имплант спавна; не нашло — имплант создаётся.
        let mut matched: Vec<usize> = Vec::new();
        for implant in &self.implants {
            let found = inventory
                .iter_group(Group::Implants)
                .find(|(slot, item)| {
                    !matched.contains(slot) && item.sys_name() == implant.sys_name()
                })
                .map(|(slot, _)| slot);
            match found {
                Some(slot) => matched.push(slot),
                None => {
                    if let Ok(slot) = inventory.insert(Group::Implants, implant.clone()) {
                        matched.push(slot);
                        placed += 1;
                    }
                }
            }
        }
        placed
    }

    /// Половина `sub_511DF0`/`sub_511B70` про характеристики: блок B из записи, действующие каналы = блок B.
    /// Зовётся на только что построенном теле, у которого бонусы надетого уже посчитаны.
    pub fn restore_stats(&self, placement: &mut PopulationPlacement) {
        placement.levelup = self.levelup;
        // Каналы A порта несут прокачку в тех же полях, что импланты (`crate::level::scene::GameScene::leveluper_commit`).
        placement.strength_bonus += self.levelup[levelup::STRENGTH];
        placement.reaction_bonus += self.levelup[levelup::REACTION];
        placement.accuracy_bonus += self.levelup[levelup::ACCURACY];
        placement.wisdom_bonus += self.levelup[levelup::WISDOM];
        placement.sight_bonus += self.levelup[levelup::SIGHT] as f32;
        // `A[7] = B[0]`: здоровье полное по максимуму записи.
        if let (Some(health), Some(max)) = (placement.health.as_mut(), self.health_max) {
            health.max = max;
            health.current = max;
        }
        // `A[0]` — звание записи.
        if let Some(rank) = self.rank {
            placement.rank = rank;
        }
        // `A[4..6]` из записи; `A[9] = B[2]` — мораль полная.
        if let (Some(experience), Some(recorded)) = (placement.experience.as_mut(), self.experience)
        {
            experience.level = recorded.level;
            experience.exp = recorded.exp;
            experience.free_points = recorded.free_points;
            experience.morale = experience.morale_max;
        }
    }
}

thread_local! {
    /// ≙ объект за `sub_57C3E0()`.
    static RECORDS: RefCell<HashMap<String, HeroRecord>> = RefCell::new(HashMap::new());
}

/// ≙ деструктор `sub_512CB0`: тело героя уходит из реестра — его запись перезаписывается. Не герой — ничего.
pub fn remember(placement: &PopulationPlacement) {
    if !keeps_record(placement.section, placement.role) {
        return;
    }
    let record = HeroRecord::capture(placement);
    eprintln!(
        "kdrport hero record: {} -- {} item(s), {} implant(s) remembered",
        placement.sys_name,
        record.items.len(),
        record.implants.len()
    );
    RECORDS.with(|records| {
        records
            .borrow_mut()
            .insert(placement.sys_name.clone(), record)
    });
}

/// ≙ `sub_57C2B0` + `sub_57C200`: запись по имени, если есть.
#[must_use]
pub fn lookup(name: &str) -> Option<HeroRecord> {
    RECORDS.with(|records| records.borrow().get(name).cloned())
}

/// ≙ `sub_57C460` в разборе игры `sub_510110`: новая игра начинает без записей.
pub fn reset() {
    RECORDS.with(|records| records.borrow_mut().clear());
}

/// Все записи процесса по имени героя, в порядке имён — кусок сейва (хвост `game_logic`
/// оригинала, `sub_57B220`).
#[must_use]
pub fn all() -> Vec<(String, HeroRecord)> {
    let mut records: Vec<(String, HeroRecord)> = RECORDS.with(|records| {
        records
            .borrow()
            .iter()
            .map(|(name, record)| (name.clone(), record.clone()))
            .collect()
    });
    records.sort_by(|a, b| a.0.cmp(&b.0));
    records
}

/// Заменить все записи процесса записями сейва (чтение того же куска).
pub fn replace_all(saved: &[(String, HeroRecord)]) {
    RECORDS.with(|records| {
        let mut records = records.borrow_mut();
        records.clear();
        records.extend(saved.iter().cloned());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weapon(name: &str, rounds: i32) -> Carried {
        Carried::Weapon {
            weapon: name.to_owned(),
            ammo: Some("ammo".to_owned()),
            rounds: Some(rounds),
        }
    }

    fn record_with(items: Vec<(Group, Carried)>, implants: Vec<Carried>) -> HeroRecord {
        HeroRecord {
            implants,
            items,
            levelup: [0; levelup::TRAIT_COUNT],
            health_max: None,
            experience: None,
            rank: None,
        }
    }

    #[test]
    fn an_empty_group_takes_the_recorded_items_with_their_state() {
        let record = record_with(
            vec![
                (Group::Hands, weapon("gun", 7)),
                (Group::Body, Carried::Armor("vest".to_owned())),
                (Group::Backpack, Carried::Armor("spare".to_owned())),
            ],
            Vec::new(),
        );
        let mut inventory = Inventory::new();
        assert_eq!(record.restore_inventory(&mut inventory), 3);
        let hands: Vec<&Carried> = inventory.iter_group(Group::Hands).map(|(_, i)| i).collect();
        assert_eq!(
            hands,
            vec![&weapon("gun", 7)],
            "патроны в стволе переживают запись"
        );
        assert_eq!(inventory.iter_group(Group::Body).count(), 1);
        assert_eq!(inventory.iter_group(Group::Backpack).count(), 1);
    }

    #[test]
    fn a_group_the_spawn_already_filled_keeps_its_own_items() {
        let record = record_with(vec![(Group::Hands, weapon("old", 1))], Vec::new());
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Hands, weapon("new", 30))
            .expect("hands are free");
        assert_eq!(record.restore_inventory(&mut inventory), 0);
        let hands: Vec<&Carried> = inventory.iter_group(Group::Hands).map(|(_, i)| i).collect();
        assert_eq!(hands, vec![&weapon("new", 30)]);
    }

    #[test]
    fn implants_are_matched_by_name_and_only_the_missing_ones_are_added() {
        let record = record_with(
            Vec::new(),
            vec![
                Carried::Implant("eye".to_owned()),
                Carried::Implant("eye".to_owned()),
                Carried::Implant("arm".to_owned()),
            ],
        );
        let mut inventory = Inventory::new();
        inventory
            .insert(Group::Implants, Carried::Implant("eye".to_owned()))
            .expect("free");
        inventory
            .insert(Group::Implants, Carried::Implant("leg".to_owned()))
            .expect("free");
        assert_eq!(record.restore_inventory(&mut inventory), 2);
        let mut names: Vec<&str> = inventory
            .iter_group(Group::Implants)
            .filter_map(|(_, i)| i.sys_name())
            .collect();
        names.sort_unstable();
        assert_eq!(names, vec!["arm", "eye", "eye", "leg"]);
    }

    #[test]
    fn only_heroes_and_antiheroes_keep_a_record() {
        assert!(keeps_record(Section::People, Some(PersonRole::Hero)));
        assert!(keeps_record(Section::People, Some(PersonRole::Antihero)));
        assert!(!keeps_record(Section::People, Some(PersonRole::Enemy)));
        assert!(!keeps_record(Section::People, Some(PersonRole::Civilian)));
        assert!(!keeps_record(Section::People, None));
        assert!(!keeps_record(Section::Vehicles, Some(PersonRole::Hero)));
    }
}
