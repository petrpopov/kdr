//! Команды консоли про вещи: перечни оружия, патронов, имплантов и выдача в рюкзак.
//!
//! Выдача идёт тем же писателем рюкзака, что скриптовый `give` и подбор с земли ([`GameScene::cheat_hand_over`] → `Inventory::insert`, `sub_516F50`); вещь строится так же, как вещь набора `item_sets.txt` ([`crate::logic::carried::Carried`]).
use super::commands::{Command, Reply};
use crate::level::scene::*;
use crate::logic::carried::Carried;
use crate::logic::items::{AmmoInfo, DamageType, EquipmentInfo, ItemTables, WeaponInfo};

/// Сколько строк перечня показывает одна команда.
const LIST_LIMIT: usize = 80;

pub(super) const COMMANDS: &[Command] = &[
    Command {
        name: "guns",
        usage: "guns [калибр|тип|вид|часть имени]...",
        help: "всё оружие игры; слова сужают: калибр (0.6), тип руки (pistol rifle cannon autocannon rocket), вид (firearm energy flame shock electric)",
        run: guns,
    },
    Command {
        name: "ammo",
        usage: "ammo [калибр|вариант|вид|часть имени]...",
        help: "все патроны игры; слова сужают: калибр (0.6), вариант (standard fiery light ...), вид (firearm energy ...)",
        run: ammo,
    },
    Command {
        name: "implants",
        usage: "implants [эффект|часть имени]...",
        help: "все импланты игры (эффект: sight strength reaction wisdom accuracy shock flame electric health)",
        run: implants,
    },
    Command {
        name: "give_gun",
        usage: "give_gun <оружие> [id]",
        help: "выдать оружие (пустое, без обоймы) в рюкзак; без id — выбранному бойцу",
        run: give_gun,
    },
    Command {
        name: "give_ammo",
        usage: "give_ammo <вариант> <калибр> [id] [штук]  |  give_ammo <имя патрона> [id] [штук]",
        help: "выдать обойму патронов в рюкзак (например: give_ammo standard 0.6); по умолчанию целая обойма самого вместительного оружия калибра",
        run: give_ammo,
    },
    Command {
        name: "give_implant",
        usage: "give_implant <имплант> [id]",
        help: "выдать имплант в рюкзак",
        run: give_implant,
    },
];

/// Строка перечня как пустая, если имя — заглушка из тире (`----------------` в таблицах).
fn shown_name(name: &str) -> String {
    if name.chars().any(char::is_alphabetic) {
        format!("  «{}»", name.trim())
    } else {
        String::new()
    }
}

/// Вид урона по-человечески: огнестрел — это `strike`.
fn kind_label(damage: DamageType) -> &'static str {
    match damage {
        DamageType::Strike => "firearm",
        DamageType::Energy => "energy",
        DamageType::Flame => "flame",
        DamageType::Shock => "shock",
        DamageType::Electric => "electric",
        DamageType::Explosive => "explosive",
        DamageType::None | DamageType::Unknown => "none",
    }
}

/// Вид слова фильтра: русские и английские названия видов.
fn kind_word(word: &str) -> Option<&'static str> {
    Some(match word {
        "firearm" | "strike" | "огнестрел" => "firearm",
        "energy" | "энергия" => "energy",
        "flame" | "огонь" => "flame",
        "shock" | "шок" => "shock",
        "electric" | "электричество" => "electric",
        "explosive" | "взрыв" => "explosive",
        _ => return None,
    })
}

fn same_caliber(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.005
}

/// Слово фильтра как калибр: `0.6`, `.6` или `0,6`.
fn caliber_word(word: &str) -> Option<f32> {
    word.replace(',', ".").parse::<f32>().ok()
}

/// Вид оружия: собственный вид урона, а у оружия «none» (урон даёт патрон) — вид патронов его калибра; если среди них есть обычные, это огнестрел.
fn weapon_kind(weapon: &WeaponInfo, tables: &ItemTables) -> &'static str {
    if weapon.basic_damage_type != DamageType::None {
        return kind_label(weapon.basic_damage_type);
    }
    let mut kinds = tables
        .ammunition
        .values()
        .filter(|ammo| same_caliber(ammo.caliber, weapon.caliber))
        .map(|ammo| kind_label(ammo.basic_damage_type));
    let Some(first) = kinds.next() else {
        return "none";
    };
    if first == "firearm" || kinds.any(|kind| kind == "firearm") {
        "firearm"
    } else {
        first
    }
}

/// Вариант патрона — первое слово имени; «standard» принимается за написание данных «standart».
fn ammo_variant(sys_name: &str) -> &str {
    sys_name.split('_').next().unwrap_or(sys_name)
}

fn normalize_variant(word: &str) -> String {
    let lower = word.to_lowercase();
    if lower == "standard" {
        "standart".to_owned()
    } else {
        lower
    }
}

fn gun_matches(word: &str, name: &str, weapon: &WeaponInfo, tables: &ItemTables) -> bool {
    let word = word.to_lowercase();
    if let Some(caliber) = caliber_word(&word) {
        return same_caliber(caliber, weapon.caliber);
    }
    if let Some(kind) = kind_word(&word) {
        return weapon_kind(weapon, tables) == kind;
    }
    weapon.hold_type == word || name.to_lowercase().contains(&word)
}

fn ammo_matches(word: &str, name: &str, ammo: &AmmoInfo) -> bool {
    let word = word.to_lowercase();
    if let Some(caliber) = caliber_word(&word) {
        return same_caliber(caliber, ammo.caliber);
    }
    if let Some(kind) = kind_word(&word) {
        return kind_label(ammo.basic_damage_type) == kind;
    }
    ammo_variant(name) == normalize_variant(&word) || name.to_lowercase().contains(&word)
}

/// Вывод перечня: заголовок, строки (не больше [`LIST_LIMIT`]).
fn listing(title: &str, mut rows: Vec<String>) -> Reply {
    rows.sort();
    let total = rows.len();
    let mut lines = vec![format!("{title}: {total}")];
    lines.extend(rows.into_iter().take(LIST_LIMIT));
    if total > LIST_LIMIT {
        lines.push(format!(
            "... показано {LIST_LIMIT} из {total}; сузьте фильтром"
        ));
    } else if total == 0 {
        lines.push("ничего не нашлось".to_owned());
    }
    Ok(lines)
}

fn guns(scene: &mut GameScene, args: &[&str]) -> Reply {
    let tables = &scene.level.item_tables;
    let rows = tables
        .weapons
        .iter()
        .filter(|(name, weapon)| args.iter().all(|w| gun_matches(w, name, weapon, tables)))
        .map(|(name, weapon)| {
            let extra = if weapon.additional_damage > 0 {
                format!("+{}", weapon.additional_damage)
            } else {
                String::new()
            };
            format!(
                "{name:<26} кал {:.1} {}/{} урон {}{extra} дальн {} обойма {} цена {}{}",
                weapon.caliber,
                weapon.hold_type,
                weapon_kind(weapon, tables),
                weapon.basic_damage,
                weapon.range,
                weapon.magazine_capacity(),
                weapon.common.basic_cost,
                shown_name(&weapon.common.name),
            )
        })
        .collect();
    listing("оружие", rows)
}

fn ammo(scene: &mut GameScene, args: &[&str]) -> Reply {
    let rows = scene
        .level
        .item_tables
        .ammunition
        .iter()
        .filter(|(name, ammo)| args.iter().all(|w| ammo_matches(w, name, ammo)))
        .map(|(name, ammo)| {
            let extra = if ammo.additional_damage > 0 {
                format!("+{}", ammo.additional_damage)
            } else {
                String::new()
            };
            format!(
                "{name:<28} кал {:.1} вариант {:<9} {} урон {}{extra} пачка {} цена {}",
                ammo.caliber,
                ammo_variant(name),
                kind_label(ammo.basic_damage_type),
                ammo.basic_damage,
                ammo.stack_cap(),
                ammo.common.basic_cost,
            )
        })
        .collect();
    listing("патроны", rows)
}

/// Имплант — предмет, постоянно действующий пока надет: `equipment.txt`, тип `amplifier` либо статус `always` (две `medic`-строки движок тоже называет `implant(...)`, [`crate::logic::implants`]).
fn is_implant(item: &EquipmentInfo) -> bool {
    item.equipment_type == crate::logic::implants::AMPLIFIER
        || item.status.trim() == crate::logic::implants::ALWAYS
}

fn implants(scene: &mut GameScene, args: &[&str]) -> Reply {
    let rows = scene
        .level
        .item_tables
        .equipment
        .iter()
        .filter(|(_, item)| is_implant(item))
        .filter(|(name, item)| {
            args.iter().all(|w| {
                let w = w.to_lowercase();
                name.to_lowercase().contains(&w) || item.basic_effect_type == w
            })
        })
        .map(|(name, item)| {
            format!(
                "{name:<26} эффект {} {:+} цена {}{}",
                item.basic_effect_type,
                item.basic_effect.unwrap_or(0),
                item.common.basic_cost,
                shown_name(&item.common.name),
            )
        })
        .collect();
    listing("импланты", rows)
}

/// Имя предмета из таблицы: точное, иначе единственное по части имени; несколько подходящих — ошибка со списком.
fn pick_name<'a>(
    word: &str,
    names: impl Iterator<Item = &'a String>,
    what: &str,
) -> Result<String, String> {
    let lower = word.to_lowercase();
    let all: Vec<&String> = names.collect();
    if let Some(exact) = all.iter().find(|name| name.to_lowercase() == lower) {
        return Ok((*exact).clone());
    }
    let near: Vec<&&String> = all
        .iter()
        .filter(|name| name.to_lowercase().contains(&lower))
        .collect();
    match near.as_slice() {
        [] => Err(format!("{what} «{word}» в таблицах нет")),
        [only] => Ok((**only).clone()),
        many => Err(format!(
            "«{word}» подходит к нескольким: {}",
            many.iter()
                .take(8)
                .map(|name| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// Кому и что вышло: строка ответа.
fn handed(scene: &GameScene, what: &str, target: usize, slot: usize) -> Vec<String> {
    vec![format!(
        "{what} -> {}, рюкзак, слот {slot}",
        scene.body_id(target)
    )]
}

fn give_gun(scene: &mut GameScene, args: &[&str]) -> Reply {
    let (name, who) = match args {
        [name] => (*name, None),
        [name, who] => (*name, Some(*who)),
        _ => return Err("give_gun <оружие> [id]; список: guns".to_owned()),
    };
    let target = scene.target_or_default(who.as_ref())?;
    let weapon = pick_name(name, scene.level.item_tables.weapons.keys(), "оружия")?;
    let thing = Carried::Weapon {
        weapon: weapon.clone(),
        ammo: None,
        rounds: None,
    };
    let slot = scene.cheat_hand_over(target, thing)?;
    Ok(handed(scene, &weapon, target, slot))
}

fn give_implant(scene: &mut GameScene, args: &[&str]) -> Reply {
    let (name, who) = match args {
        [name] => (*name, None),
        [name, who] => (*name, Some(*who)),
        _ => return Err("give_implant <имплант> [id]; список: implants".to_owned()),
    };
    let target = scene.target_or_default(who.as_ref())?;
    let implant = pick_name(
        name,
        scene
            .level
            .item_tables
            .equipment
            .iter()
            .filter(|(_, item)| is_implant(item))
            .map(|(key, _)| key),
        "импланта",
    )?;
    let slot = scene.cheat_hand_over(target, Carried::Implant(implant.clone()))?;
    Ok(handed(scene, &implant, target, slot))
}

/// Обойма по умолчанию: полный магазин самого вместительного оружия этого калибра, не выше пачки патрона.
fn default_clip(tables: &ItemTables, ammo: &AmmoInfo) -> i32 {
    tables
        .weapons
        .values()
        .filter(|weapon| same_caliber(weapon.caliber, ammo.caliber))
        .map(WeaponInfo::magazine_capacity)
        .max()
        .map_or(ammo.stack_cap(), |clip| clip.min(ammo.stack_cap()))
}

fn give_ammo(scene: &mut GameScene, args: &[&str]) -> Reply {
    let usage = "give_ammo <вариант> <калибр> [id] [штук]  или  give_ammo <имя патрона> [id] [штук]; список: ammo";
    let tables = &scene.level.item_tables;
    let Some(first) = args.first() else {
        return Err(usage.to_owned());
    };
    // Форма 1: точное имя патрона. Форма 2: вариант и калибр.
    let (name, rest): (String, &[&str]) = if tables.ammunition.contains_key(*first) {
        ((*first).to_owned(), &args[1..])
    } else {
        let (Some(variant), Some(caliber)) = (
            Some(normalize_variant(first)),
            args.get(1).and_then(|word| caliber_word(word)),
        ) else {
            return Err(usage.to_owned());
        };
        let found: Vec<&String> = tables
            .ammunition
            .iter()
            .filter(|(name, ammo)| {
                same_caliber(ammo.caliber, caliber) && ammo_variant(name) == variant
            })
            .map(|(name, _)| name)
            .collect();
        match found.as_slice() {
            [] => {
                return Err(format!(
                    "патрона «{first}» калибра {caliber} нет; смотрите: ammo {caliber}"
                ))
            }
            [only] => ((*only).clone(), &args[2..]),
            many => {
                return Err(format!(
                    "«{first}» {caliber} — несколько патронов: {}; назовите имя",
                    many.iter()
                        .map(|name| name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            }
        }
    };
    let info = &tables.ammunition[&name];
    let (who, count_word) = match rest {
        [] => (None, None),
        [who] => (Some(*who), None),
        [who, count] => (Some(*who), Some(*count)),
        _ => return Err(usage.to_owned()),
    };
    let cap = info.stack_cap();
    let count = match count_word {
        Some(word) => word
            .parse::<i32>()
            .map_err(|_| format!("«{word}» — не число патронов"))?
            .clamp(1, cap),
        None => default_clip(tables, info),
    };
    let target = scene.target_or_default(who.as_ref())?;
    let slot = scene.cheat_hand_over(
        target,
        Carried::Ammo {
            ammo: name.clone(),
            count: Some(count),
        },
    )?;
    Ok(handed(scene, &format!("{name} x{count}"), target, slot))
}
