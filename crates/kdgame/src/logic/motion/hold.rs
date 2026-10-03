//! Что тело держит и что это с ним делает: слот `hands` → запись предмета → класс анимации +
//! `.SKIN` предмета в руке.
//!
//! Цепочка оригинала (`recon/annotations/kdgame.jsonl`, `0x5401D0`, `0x547A50`):
//!
//! ```text
//! spawn table `weapons` column  -- an item_sets.txt SET name, not an item name
//!   -> ItemSets::get -> ThingScript -> inventory::instantiate -> the held record
//!     -> sub_537BB0  hold_type  (WeaponInfo+45)   -> sub_547A50 -> mask -> bit -> species column
//!     -> sub_537BA0  hold_model (WeaponInfo+0xDC) -> sub_449850 -> "animations/skins/items/…skin"
//! ```
//!
//! Две последние половины идут от ОДНОГО вызова `sub_548020`. Первый переход измерен: из 434 тел
//! `People` (всего 735), что что-то несут, **0** называют в `hands` `sys_name` предмета, все 434 —
//! запись `item_sets.txt` (`mag31_normal` -> `weapon (mag31, standart_police_shell, 14)`):
//! [`hands_item_name`], `examples/dump_hold.rs`.
//!
//! # Какая колонка, и ловушка
//!
//! Скин — `hold_model`, **не** `item_model` (на корпусе неразличимы: `hold_model` КДР =
//! `basename(item_model)` на всех 49 строках `weapons.txt`; различает только раскладка
//! `sub_5401D0`: `item_model` рядом с `item_shader`/`item_width`/ `item_height` — иконка инвентаря,
//! [`crate::model::skin_mesh::weapon_skin_logical_path`]). Класс анимации — `hold_type`, **номер
//! бита маски**, не значение enum: вывод и таблица в [`WeaponClass::from_hold_type`].
//!
//! # Не оружие в руках (`sub_548020`)
//!
//! `weapons.txt` пишет пять из восьми классов (`rifle` 20, `pistol` 12, `autocannon` 8, `cannon` 6,
//! `rocket` 3). Остальные приходят от *вида* предмета: `sub_548020` по флагам вида
//! (`4`/`256`/`512`, `sub_537B80`/`sub_537B90`) в маску `0x40` = `Grenade`, по виду `1024`
//! (`sub_5165C0`) и при пустых руках в `0x01` = `Freehands`. ОТСТУПЛЕНИЕ (измерено): порт флагов
//! вида не моделирует, ветвится по ТАБЛИЦЕ записи ([`ItemKind`]): [`ItemKind::Grenade`] — ветка
//! `Grenade`, остальные читают `hold_type`; на данных совпадает (9 строк `grenades.txt` пишут
//! `hold_type = grenade`; `equipment.txt` `freehands` 8, `none` 14, `-` 28). У
//! `armors.txt`/`ammunition.txt` нет `hold_type`/`hold_model`: «класс не меняется».

use crate::logic::inventory::{instantiate, ItemInstance};
use crate::logic::item_sets::ItemSets;
use crate::logic::items::{ItemKind, ItemTables};
use crate::logic::spawn_runtime::PlacedCharacter;
use crate::model::skin_mesh::{item_skin_logical_path, weapon_skin_logical_path};
use crate::model::species::WeaponClass;

/// Слот [`PlacedCharacter::items`], откуда берётся держимый предмет: `weapons` колонка экипировки оригинала — `hands` крейта (`crate::logic::spawn_runtime`).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub const HANDS_SLOT: &str = "hands";

/// Класс тела с пустыми руками: `sub_548020` даёт пустым рукам маску `0x01`, чей бит 0 — [`WeaponClass::Freehands`], первая колонка каждого блока стойки `species/*.txt`.
pub const EMPTY_HANDS_CLASS: WeaponClass = WeaponClass::Freehands;

/// Один разрешённый держимый предмет: всё, что нужно от него слою анимации и рендереру.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldItem {
    /// `sys_name`, названное ячейкой `hands` таблицы спавна.
    pub sys_name: String,
    /// В какой таблице разрешился: селектор ветки `sub_548020` (док модуля).
    pub kind: ItemKind,
    /// Ячейка `hold_model` дословно. Может нести подкаталог (`grenades.txt` пишет `shells_new/grenade`) и быть пустой, где таблица пишет `-`.
    pub hold_model: String,
    /// Колонка матрицы видов, в которую предмет ставит держателя. `None` = **класс не меняется** (`hold_type` `none`/пусто/неизвестно, `switch` `sub_547A50` не срабатывает), [`WeaponClass::from_hold_type`].
    pub class: Option<WeaponClass>,
    /// Логический путь `.SKIN` предмета в архиве (`sub_449850`), или `None`, когда `hold_model` пуст и строить нечего. Записи `weapons.txt` идут в `animations/skins/items/weapons/`, остальное на каталог выше: префиксы `sub_449850` из дока модуля.
    pub skin_logical: Option<String>,
}

/// Имя в слоте `hands` расставленного тела, если есть. **Это имя набора `item_sets.txt`, а не `sys_name` предмета.** Измерено по всем 31 уровню: 434 из 735 тел `People` что-то несут, и **0** из этих имён есть в любой из пяти таблиц предметов:
/// каждое (`mag31_normal`, `eagle6_normal`, `beyker_gun`, …) — запись `item_sets.txt`, чей скрипт читается, например, `weapon (mag31, standart_police_shell, 14)`. Этот переход делает [`resolve_hands`]; [`resolve`] обрабатывает только голое имя предмета.
/// Ячейка слота может называть несколько наборов (`ItemCell::All`/`Choice` разрешаются в список); рука держит ОДИН, а `sub_548020` — вызов с одним предметом, поэтому берётся первый. Ни одна ячейка `hands` в данных не разрешается больше чем в один (`examples/dump_hold.rs`).
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn hands_item_name(body: &PlacedCharacter) -> Option<&str> {
    body.items
        .iter()
        .find(|(slot, _)| *slot == HANDS_SLOT)
        .and_then(|(_, items)| items.first())
        .map(String::as_str)
}

/// Разрешает один `sys_name` в [`HeldItem`], угадывая, какая таблица им владеет ([`ItemTables::kind_of`]). Лучше [`resolve_as`], когда вызывающий знает таблицу: `fiery_grenade` есть И в `ammunition.txt`, И в `grenades.txt` (бросается как граната и стреляется как патрон),
/// а `kind_of` сообщает `Ammo`, у которого нет ни `hold_model`, ни `hold_type`, и оно разрешилось бы в «ничего не держит, класс не меняет». [`resolve_hands`] таблицу всегда знает: её назвал вызов `item_sets.txt`, создавший предмет.
/// `None` только когда ни одна таблица имени не несёт: так идут две поставляемые ошибки авторства (`henric_specialist`, `hustav44`, [`crate::logic::inventory`]) и любая ячейка спавна с неавторенным предметом.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn resolve(tables: &ItemTables, sys_name: &str) -> Option<HeldItem> {
    resolve_as(tables, sys_name, tables.kind_of(sys_name)?)
}

/// [`resolve`] с заданной таблицей-владельцем вместо угаданной (единственное имя в данных, где догадка неверна, в доке [`resolve`]). `None`, когда таблица `kind` `sys_name` не несёт.
#[must_use]
pub fn resolve_as(tables: &ItemTables, sys_name: &str, kind: ItemKind) -> Option<HeldItem> {
    // ОТСТУПЛЕНИЕ: порт ветвится по ТАБЛИЦЕ там, где `sub_548020` по флагам вида предмета (док модуля). `Grenade` замыкается в свой класс; всё остальное читает колонку `hold_type`.
    let (hold_model, class) = match kind {
        ItemKind::Weapon => {
            let weapon = tables.weapons.get(sys_name)?;
            (
                weapon.hold_model.clone(),
                WeaponClass::from_hold_type(&weapon.hold_type),
            )
        }
        ItemKind::Grenade => {
            let grenade = tables.grenades.get(sys_name)?;
            (grenade.hold_model.clone(), Some(WeaponClass::Grenade))
        }
        ItemKind::Equipment => {
            let equipment = tables.equipment.get(sys_name)?;
            (
                equipment.hold_model.clone(),
                WeaponClass::from_hold_type(&equipment.hold_type),
            )
        }
        // Ни у одной из таблиц нет колонки `hold_model` или `hold_type`: из них ничего не держат, и тело, несущее такое, сохраняет прежний класс.
        ItemKind::Armor | ItemKind::Ammo => (String::new(), None),
    };
    let skin_logical = (!hold_model.is_empty()).then(|| match kind {
        ItemKind::Weapon => weapon_skin_logical_path(&hold_model),
        _ => item_skin_logical_path(&hold_model),
    });
    Some(HeldItem {
        sys_name: sys_name.to_owned(),
        kind,
        hold_model,
        class,
        skin_logical,
    })
}

/// [`resolve`] для вызывающего с голым именем, который хочет, чтобы оно оказалось В РУКЕ: три держимых таблицы перебираются по очереди (`weapons.txt`, `grenades.txt`, `equipment.txt`) вместо вопроса [`ItemTables::kind_of`], чья таблица владеет именем.
/// Нужно, потому что порядок таблиц `kind_of` отвечает `Ammo` для `fiery_grenade` ([`resolve`]), а у `ammunition.txt` нет ни `hold_model`, ни `hold_type`: самое желанное в руке имя корпуса разрешилось бы в «ничего не держит». `armors.txt` пропускается по той же причине: броню носят, а не держат.
///
/// ОТСТУПЛЕНИЕ: порт-онли отладочный шов. Единственный вызывающий — флаг `-give` (`crate::level::scene::load_population`), у которого оригинала нет. Движок этой развилки не проходит НИКОГДА: он приходит к предмету через вызов скрипта, который сам называет таблицу ([`resolve_hands`]), и потому ничего не угадывает.
/// Порядок трёх таблиц — выбор порта; на данных он значим ровно для одного имени (`fiery_grenade`), остальные namespace'ы не пересекаются.
#[must_use]
pub fn resolve_holdable(tables: &ItemTables, sys_name: &str) -> Option<HeldItem> {
    [ItemKind::Weapon, ItemKind::Grenade, ItemKind::Equipment]
        .into_iter()
        .find_map(|kind| resolve_as(tables, sys_name, kind))
}

/// Разрешает то, что назвала ячейка `hands` таблицы спавна: сперва имя набора `item_sets.txt` (то, что на деле держит каждая ячейка данных, [`hands_item_name`]), затем голое `sys_name` предмета как запасной вариант.
/// Скрипт набора инстанцируется так же, как содержимое контейнера ([`crate::logic::inventory::instantiate`], тот же интерпретатор `ThingScript`), и первый экземпляр, который можно ДЕРЖАТЬ, становится держимым предметом. Записи `ammo(...)`/`money(...)`/`key(...)` в том же наборе пропускаются:
/// `weapon (mag31, standart_police_shell, 14)` даёт один экземпляр `Weapon` с патронами внутри, но бывают и наборы, пишущие патроны отдельным вызовом, и рука всё равно держит оружие. `None`, когда имя не набор и не предмет, или набор не держит ничего держимого.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn resolve_hands(sets: &ItemSets, tables: &ItemTables, name: &str) -> Option<HeldItem> {
    if let Some(set) = sets.get(name) {
        let instantiated = instantiate(&set.script, tables);
        return instantiated
            .items
            .iter()
            .find_map(holdable_item)
            // Сам ВЫЗОВ уже сказал, из какой таблицы предмет, так что угадывать не надо (`resolve`: догадка ошибается на `fiery_grenade`).
            .and_then(|(sys_name, kind)| resolve_as(tables, sys_name, kind));
    }
    // Не набор: namespace колонки `hands` на каждой строке данных — `item_sets.txt`, но формат не запрещает назвать предмет прямо, поэтому это настоящий запасной вариант.
    resolve(tables, name)
}

/// `sys_name` И таблица-владелец инстанцированного предмета, который может занять руку, или `None` для записей, которые не могут (`ammo`, `money`, `key`, `info` и надеваемая `armor`). Вид берётся из варианта [`ItemInstance`], то есть из вызова `item_sets.txt`, который его создал, а не из поиска по имени,
/// так что имя из двух таблиц разрешается в ту, что имел в виду скрипт ([`resolve`]).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
fn holdable_item<'a>(instance: &'a ItemInstance<'a>) -> Option<(&'a str, ItemKind)> {
    match instance {
        ItemInstance::Weapon { weapon, .. } => Some((&weapon.common.sys_name, ItemKind::Weapon)),
        ItemInstance::Grenade(grenade) => Some((&grenade.common.sys_name, ItemKind::Grenade)),
        ItemInstance::Implant(equipment)
        | ItemInstance::Camera(equipment)
        | ItemInstance::Shield(equipment)
        | ItemInstance::Scanner(equipment)
        | ItemInstance::Medikit { equipment, .. } => {
            Some((&equipment.common.sys_name, ItemKind::Equipment))
        }
        ItemInstance::Key(_)
        | ItemInstance::Money(_)
        | ItemInstance::Ammo { .. }
        | ItemInstance::Armor(_)
        | ItemInstance::Info { .. } => None,
    }
}

/// Предмет, который держит расставленное тело, уже разрешённый. `None` для пустых рук или для ячейки `hands`, называющей то, чего нет ни в `item_sets.txt`, ни в таблицах предметов.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn held_item(sets: &ItemSets, tables: &ItemTables, body: &PlacedCharacter) -> Option<HeldItem> {
    resolve_hands(sets, tables, hands_item_name(body)?)
}

/// Из какой колонки `species/*.txt` берутся анимации расставленного тела. [`EMPTY_HANDS_CLASS`], когда руки пусты, названный набор/предмет не разрешается или `hold_type` держимого `none`/пусто/неизвестно: `None` из [`WeaponClass::from_hold_type`] значит «класс не меняется», а у создаваемого тела прежнего класса нет, и оно стартует там, где `sub_548020` стартует безрукое.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn weapon_class_of(
    sets: &ItemSets,
    tables: &ItemTables,
    body: &PlacedCharacter,
) -> WeaponClass {
    held_item(sets, tables, body)
        .and_then(|item| item.class)
        .unwrap_or(EMPTY_HANDS_CLASS)
}
