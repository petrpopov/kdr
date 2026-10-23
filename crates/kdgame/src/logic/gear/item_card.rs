//! Карточка предмета для окна описания (`DescDlg`, `sub_54F8F0`): название, картинка, описание и две колонки «подпись — значение».
//!
//! `sub_54F8F0` берёт прототип предмета (`sub_5164E0`) и собирает пять полей для `sub_45C370`: название — `+40` ({ПСК sub_537F60}), описание — `+52` (`sub_537A80`), имя картинки — `+64` (`sub_537FC0`, колонка `item_shader`, файл `pictures/interface/inventory/<имя>.tga` по `sub_45C260(0)`) и две строки колонок, которые заполняет слот 1 класса прототипа (`WeaponInfo` `sub_53AFE0`, `ArmorInfo` `sub_539020`, `AmmoInfo` `sub_5388E0`, `GrenadeInfo` `sub_539BE0`, `MedikitInfo` `sub_53A6A0`, `ImplantInfo` `sub_53A250`, `CameraInfo`/`ShieldInfo` `sub_539780`, `ScannerInfo` `sub_53AB90`). Слот 1 у `MoneyInfo`/`KeyInfo` — пустышка (`nullsub_2`): колонок нет.
//! Подписи — ключи `tp_*` из `str_res.txt`, значения — числа записи таблицы в том же порядке, что у оригинала (по строке на пару, обе колонки склеены `\n`). Требования (`tp_strength`, `tp_wisdom`) стоят первыми у тех классов, что их несут.

use crate::data::str_res::StringTable;
use crate::logic::accuracy::FireMode;
use crate::logic::carried::Carried;
use crate::logic::combat::damage::short_name_key;
use crate::logic::combat::shot;
use crate::logic::items::{DamageType, EquipmentInfo, ItemTables};
use crate::logic::slot_view::icon_path;
use crate::logic::unit_inv::UnitInvExtra;

/// Всё, что окно описания показывает про один предмет.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemCard {
    /// Название ({ПСК sub_537F60}, `prototype+40`).
    pub name: String,
    /// Описание ({ПСК sub_537A80}, `prototype+52`).
    pub description: String,
    /// Логический путь картинки в квадрате `image_place`; `None` — файла-имени нет.
    pub picture: Option<String>,
    /// Пары «подпись — значение» в порядке оригинала; пусто у денег и ключей.
    pub rows: Vec<(String, String)>,
}

/// Число так, как печатает его `ostream << float` по умолчанию (`%g`): `2` вместо `2.0`, `0.8` вместо `0.8000`.
fn float_text(value: f32) -> String {
    format!("{value}")
}

/// `число (тип)` — `sub_529D10(тип, 0)`: короткое название типа урона в скобках после числа.
fn damage_text(strings: &StringTable, amount: i32, kind: DamageType) -> String {
    format!("{amount} ({})", strings.get(short_name_key(kind)))
}

/// Название типа эффекта импланта — `sub_53C3B0`: ключ `tip_*` по номеру канала, `tip_unknown` для остального.
fn effect_type_text(strings: &StringTable, basic_effect_type: &str) -> String {
    let key = match basic_effect_type.trim() {
        "sight" => "tip_sight",
        "wisdom" => "tip_wisdom",
        "health" => "tip_health",
        "strength" => "tip_strength",
        "reaction" => "tip_reaction",
        "accuracy" => "tip_accuracy",
        "shock" => "tip_shock",
        "flame" => "tip_flame",
        "electric" => "tip_electric",
        _ => "tip_unknown",
    };
    strings.get(key).to_owned()
}

/// Собрать карточку. `None` — у предмета нет записи в таблицах (деньги, записка энциклопедии).
///
/// `extra` — ключи `unit_inv.txt`: делители снапа и очереди (`snapshot_mps_factor`/`autoshot_mps_factor`) те же, что у цены выстрела в бою ([`shot::mp_cost`]), так что карточка и бой не расходятся.
#[must_use]
pub fn item_card(
    item: &Carried,
    tables: &ItemTables,
    strings: &StringTable,
    extra: &UnitInvExtra,
) -> Option<ItemCard> {
    let row = |key: &str, value: String| (strings.get(key).to_owned(), value);
    let (common, rows) = if let Some(weapon) = item.weapon(tables) {
        let auto = weapon.qty_in_auto_shot;
        // `{ДИЗ 0x53B4xx}`: тройка «прицельно/снап/очередь» — `(int)(float)(mp / делитель)`, та же формула, что у цены выстрела ([`shot::mp_cost`]); у оружия без очереди (`qty_in_auto_shot <= 1`) в позиции очереди дефис.
        let bullets = format!(
            "{}/{}/{}",
            weapon.qty_in_aim_shot,
            weapon.qty_in_aim_shot,
            if auto <= 1 {
                "-".to_owned()
            } else {
                auto.to_string()
            }
        );
        let shot_mp = format!(
            "{}/{}/{}",
            shot::mp_cost(weapon, FireMode::Aimed, extra),
            shot::mp_cost(weapon, FireMode::Snapshot, extra),
            if auto <= 1 {
                "-".to_owned()
            } else {
                shot::mp_cost(weapon, FireMode::Autoshot, extra).to_string()
            }
        );
        (
            &weapon.common,
            vec![
                row("tp_strength", weapon.strength.to_string()),
                row("tp_wisdom", weapon.wisdom.to_string()),
                row("tp_caliber", float_text(weapon.caliber)),
                row("tp_weight", float_text(weapon.weight)),
                row("tp_bquality", weapon.basic_quality.to_string()),
                row("tp_baccuracy", weapon.basic_accuracy_percent.to_string()),
                row(
                    "tp_bdmg",
                    damage_text(strings, weapon.basic_damage, weapon.basic_damage_type),
                ),
                row(
                    "tp_admg",
                    damage_text(
                        strings,
                        weapon.additional_damage,
                        weapon.additional_damage_type,
                    ),
                ),
                row("tp_cost", weapon.common.basic_cost.to_string()),
                row("tp_shootbullets", bullets),
                row("tp_shootmp", shot_mp),
                row("tp_mp2reload", weapon.mp_to_reload.to_string()),
            ],
        )
    } else if let Some(armor) = item.armor(tables) {
        (
            &armor.common,
            vec![
                row("tp_strength", armor.strength.to_string()),
                row("tp_weight", float_text(armor.weight)),
                row("tp_body", float_text(armor.body)),
                row("tp_legs", float_text(armor.legs)),
                row("tp_head", float_text(armor.head)),
                row("tp_hands", float_text(armor.hands)),
                row(
                    "tp_dmg_type",
                    strings
                        .get(short_name_key(DamageType::parse(&armor.armor_type)))
                        .to_owned(),
                ),
                row("tp_rear_amplify", float_text(armor.rear_amplify)),
                row("tp_cost", armor.common.basic_cost.to_string()),
            ],
        )
    } else if let Some(ammo) = item.ammo(tables) {
        (
            &ammo.common,
            vec![
                row("tp_caliber", float_text(ammo.caliber)),
                row("tp_falloff", ammo.falloff_level.to_string()),
                row("tp_dmg_radius", float_text(ammo.damage_radius)),
                row(
                    "tp_bdmg",
                    damage_text(strings, ammo.basic_damage, ammo.basic_damage_type),
                ),
                row(
                    "tp_admg",
                    damage_text(strings, ammo.additional_damage, ammo.additional_damage_type),
                ),
                row("tp_stacksize", ammo.basic_quality.to_string()),
                row("tp_damage_falloff", ammo.damage_falloff.to_string()),
                row("tp_cost", ammo.common.basic_cost.to_string()),
            ],
        )
    } else if let Some(grenade) = item.grenade(tables) {
        (
            &grenade.common,
            vec![
                row("tp_strength", grenade.strength.to_string()),
                row("tp_wisdom", grenade.wisdom.to_string()),
                row("tp_weight", float_text(grenade.weight)),
                row("tp_dmg_radius", grenade.range.to_string()),
                row(
                    "tp_bdmg",
                    damage_text(strings, grenade.basic_damage, grenade.basic_damage_type),
                ),
                row(
                    "tp_admg",
                    damage_text(
                        strings,
                        grenade.additional_damage,
                        grenade.additional_damage_type,
                    ),
                ),
                row("tp_cost", grenade.common.basic_cost.to_string()),
            ],
        )
    } else if let Some(equipment) = item.equipment(tables) {
        (
            &equipment.common,
            equipment_rows(item, equipment, strings, &row),
        )
    } else if let Carried::Key(name) = item {
        // `KeyInfo`: слот 1 — пустышка, колонок нет; название, описание и картинка — из записи.
        (&tables.equipment.get(name.as_str())?.common, Vec::new())
    } else {
        return None;
    };
    Some(ItemCard {
        name: common.name.clone(),
        description: common.description.clone(),
        picture: icon_path(item, tables),
        rows,
    })
}

/// Колонки классов снаряжения: аптечка, имплант, камера/щит, сканер.
fn equipment_rows(
    item: &Carried,
    equipment: &EquipmentInfo,
    strings: &StringTable,
    row: &dyn Fn(&str, String) -> (String, String),
) -> Vec<(String, String)> {
    let number = |value: Option<i32>| value.unwrap_or(0).to_string();
    let cost = row("tp_cost", equipment.common.basic_cost.to_string());
    match item {
        Carried::Medikit { .. } => vec![
            row("tp_wisdom", number(equipment.wisdom)),
            row("tp_weight", float_text(equipment.weight)),
            row("tp_charge", number(equipment.charge)),
            row("tp_dose", number(equipment.basic_effect)),
            row("tp_mp2act", number(equipment.mp_to_activate)),
            cost,
        ],
        Carried::Implant(_) => vec![
            row("tp_wisdom", number(equipment.wisdom)),
            row("tp_effect", number(equipment.basic_effect)),
            row("tp_mp2act", number(equipment.mp_to_activate)),
            row(
                "tp_eff_type",
                effect_type_text(strings, &equipment.basic_effect_type),
            ),
            cost,
        ],
        // `CameraInfo`/`ShieldInfo` (`sub_539780`) и `ScannerInfo` (`sub_53AB90`) печатают одно и то же: те же четыре числа в том же порядке.
        _ => vec![
            row("tp_wisdom", number(equipment.wisdom)),
            row("tp_mp2act", number(equipment.mp_to_activate)),
            row("tp_weight", float_text(equipment.weight)),
            row(
                "tp_range",
                equipment.range.map_or_else(|| number(None), float_text),
            ),
            cost,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::items::{ArmorInfo, GrenadeInfo, ItemCommon, WeaponInfo};

    fn strings() -> StringTable {
        let text = "sys_name\tcontents\tdescription\r\n\
            tp_strength\tStr:\t-\r\ntp_wisdom\tWis:\t-\r\ntp_weight\tWeight:\t-\r\n\
            tp_cost\tCost:\t-\r\ntp_caliber\tCaliber:\t-\r\ntp_bquality\tMag:\t-\r\n\
            tp_baccuracy\tAcc:\t-\r\ntp_bdmg\tDmg:\t-\r\ntp_admg\tAdd:\t-\r\n\
            tp_shootbullets\tRate:\t-\r\ntp_shootmp\tMP:\t-\r\ntp_mp2reload\tReload:\t-\r\n\
            tp_dmg_radius\tRadius:\t-\r\ntp_body\tBody:\t-\r\ntp_legs\tLegs:\t-\r\n\
            tp_head\tHead:\t-\r\ntp_hands\tHands:\t-\r\n\
            dt_st\tst\t-\r\ndt_n\tn\t-\r\ndt_fl\tfl\t-\r\n";
        StringTable::parse("str_res.txt", text.as_bytes()).expect("таблица разбирается")
    }

    /// Значение строки карточки по подписи, а не по номеру строки.
    fn value<'a>(card: &'a ItemCard, label: &str) -> &'a str {
        card.rows
            .iter()
            .find(|(l, _)| l == label)
            .map(|(_, v)| v.as_str())
            .unwrap_or_else(|| panic!("в карточке нет строки {label}"))
    }

    fn weapon_tables() -> ItemTables {
        let mut tables = ItemTables::default();
        tables.weapons.insert(
            "rifle".to_owned(),
            WeaponInfo {
                common: ItemCommon {
                    sys_name: "rifle".to_owned(),
                    name: "Винтовка".to_owned(),
                    basic_cost: 900,
                    item_shader: "weapons/rifle".to_owned(),
                    description: "Длинная.".to_owned(),
                    ..ItemCommon::default()
                },
                weight: 4.5,
                strength: 14,
                wisdom: 9,
                caliber: 0.4,
                qty_in_aim_shot: 1,
                qty_in_auto_shot: 5,
                mp_to_shot: 90,
                mp_to_reload: 12,
                basic_quality: 30,
                basic_accuracy_percent: 70,
                basic_damage: 0,
                basic_damage_type: DamageType::Strike,
                ..WeaponInfo::default()
            },
        );
        tables
    }

    fn weapon(name: &str) -> Carried {
        Carried::Weapon {
            weapon: name.to_owned(),
            ammo: None,
            rounds: None,
        }
    }

    #[test]
    fn a_weapon_card_leads_with_the_requirements_and_ends_with_the_reload_cost() {
        let card = item_card(
            &weapon("rifle"),
            &weapon_tables(),
            &strings(),
            &UnitInvExtra::IMAGE,
        )
        .expect("карточка");
        let labels: Vec<&str> = card.rows.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Str:", "Wis:", "Caliber:", "Weight:", "Mag:", "Acc:", "Dmg:", "Add:", "Cost:",
                "Rate:", "MP:", "Reload:"
            ]
        );
        let values: Vec<&str> = card.rows.iter().map(|(_, v)| v.as_str()).collect();
        assert_eq!(&values[..4], ["14", "9", "0.4", "4.5"]);
        assert_eq!(values[6], "0 (st)", "тип урона коротким именем в скобках");
        assert_eq!(values[7], "0 (n)");
        // 90 прицельно, 36 снапом (÷2.5), 60 очередью (÷1.5); пули — прицельно/снап/очередь.
        assert_eq!(values[9], "1/1/5");
        assert_eq!(values[10], "90/36/60");
        assert_eq!(card.name, "Винтовка");
        assert_eq!(
            card.picture.as_deref(),
            Some("pictures/interface/inventory/weapons/rifle.tga")
        );
    }

    #[test]
    fn a_weapon_without_a_burst_prints_dashes_in_the_burst_position() {
        let mut tables = weapon_tables();
        tables
            .weapons
            .get_mut("rifle")
            .expect("есть")
            .qty_in_auto_shot = 1;
        let card = item_card(&weapon("rifle"), &tables, &strings(), &UnitInvExtra::IMAGE)
            .expect("карточка");
        assert_eq!(value(&card, "Rate:"), "1/1/-");
        assert_eq!(value(&card, "MP:"), "90/36/-");
    }

    /// Делители снапа и очереди — строки `unit_inv.txt`, а не значения образа: с делителями 4 и 3 винтовка в 90 стоит 22 снапом и 30 очередью, как в бою ([`shot::mp_cost`]). ⛔ Краснеет на зашитых 2.5/1.5.
    #[test]
    fn the_shot_prices_divide_by_the_unit_inv_factors() {
        let modded = UnitInvExtra {
            snapshot_mps_factor: 4.0,
            autoshot_mps_factor: 3.0,
            ..UnitInvExtra::IMAGE
        };
        let card =
            item_card(&weapon("rifle"), &weapon_tables(), &strings(), &modded).expect("карточка");
        assert_eq!(value(&card, "MP:"), "90/22/30");
    }

    #[test]
    fn an_armor_card_names_the_requirement_and_the_zone_multipliers() {
        let mut tables = ItemTables::default();
        tables.armors.insert(
            "suit".to_owned(),
            ArmorInfo {
                common: ItemCommon {
                    sys_name: "suit".to_owned(),
                    name: "Костюм".to_owned(),
                    basic_cost: 90,
                    ..ItemCommon::default()
                },
                strength: 10,
                weight: 5.0,
                // Все четыре зоны разные: перепутанные колонки видны по значению.
                body: 0.8,
                legs: 0.9,
                hands: 0.7,
                head: 1.4,
                armor_type: "flame".to_owned(),
                rear_amplify: 1.7,
                ..ArmorInfo::default()
            },
        );
        let card = item_card(
            &Carried::Armor("suit".to_owned()),
            &tables,
            &strings(),
            &UnitInvExtra::IMAGE,
        )
        .expect("карточка");
        assert_eq!(card.rows[0], ("Str:".to_owned(), "10".to_owned()));
        assert_eq!(value(&card, "Weight:"), "5", "вес 5.0 печатается как 5");
        assert_eq!(
            [
                value(&card, "Body:"),
                value(&card, "Legs:"),
                value(&card, "Hands:"),
                value(&card, "Head:"),
            ],
            ["0.8", "0.9", "0.7", "1.4"]
        );
    }

    #[test]
    fn a_grenade_card_shows_both_requirements() {
        let mut tables = ItemTables::default();
        tables.grenades.insert(
            "boom".to_owned(),
            GrenadeInfo {
                common: ItemCommon {
                    sys_name: "boom".to_owned(),
                    name: "Граната".to_owned(),
                    ..ItemCommon::default()
                },
                strength: 20,
                wisdom: 10,
                ..GrenadeInfo::default()
            },
        );
        let card = item_card(
            &Carried::Grenade("boom".to_owned()),
            &tables,
            &strings(),
            &UnitInvExtra::IMAGE,
        )
        .expect("карточка");
        assert_eq!(card.rows[0].1, "20");
        assert_eq!(card.rows[1].1, "10");
    }

    #[test]
    fn money_has_no_card() {
        assert_eq!(
            item_card(
                &Carried::Money(Some(5)),
                &ItemTables::default(),
                &strings(),
                &UnitInvExtra::IMAGE
            ),
            None
        );
    }
}
