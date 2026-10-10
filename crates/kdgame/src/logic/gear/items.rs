//! Пять таблиц предметов (`weapons`, `ammunition`, `armors`, `equipment`, `grenades`) типизированными записями и поиск, превращающий имя из скрипта предмета в одну из них.
//!
//! Это половина данных `ThingFactory` оригинала: что предмет ЕСТЬ. Здесь ничего не считается (ни шанса попадания, ни затухания урона). Типы колонок измерены по всем поставляемым строкам, а не выведены по образцу: целые на всех 182 строках, `basic_accuracy` всегда процент, `barrel`/`shell` всегда тройки через `;`.
//!
//! * `-` значит «нет»: в `description`, `barrel`, `initials` и нескольких колонках моделей; нормализуется в пустую строку / `None`, а не носится литералом, который интерфейсу пришлось бы чистить;
//! * имена — `sys_name`: то же пространство, из которого берут скрипты предметов, таблицы спавна и свойства `storage` контейнеров.

use serde::{Deserialize, Serialize};

use crate::data::locale2::Locale2;
use crate::data::table::{Row, Table, TableError};
use crate::data::tables::{load_logic_table, LogicError};
use crate::data::Assets;
use std::collections::BTreeMap;

/// Вид урона, общий у оружия, патронов и гранат. Варианты и [`DamageType::code`] — собственные оригинала, восстановлены из таблицы «написание → число» `sub_52FB70` (разведка `0x52FB70`, дизассемблирована целиком). Как у таблиц `hold_type` и `suit`, это цепочка ТОЧНЫХ сравнений строк, не префиксов,
/// поэтому ошибочно написанная ячейка проваливается, а не принимается за ближайшего соседа.
///
/// Коды важны: диспетчер урона `sub_5844B0` переключается по ним, и переключатель устроен не по порядку таблицы: `strike`/`energy`/`explosive` (1/3/5) попадают в HP БЕЗ сопротивления, а ровно три вида, имеющие колонку сопротивления в `people.txt`, — три сопротивляемые ветки:
/// `shock` (2) против `shock_res`, `electric` (4) против `electric_res`, `flame` (6) против `flame_res`. Совпадение числа сопротивляемых кодов и колонок — перекрёстная проверка, что нумерация верна.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DamageType {
    #[default]
    None,
    Strike,
    Shock,
    Energy,
    Electric,
    /// Принимается парсером оригинала, но заведён на НУЛЕ поставляемых строк (измерено по `weapons.txt`, `ammunition.txt` и `grenades.txt`: шесть колонок на всех пишут `none` 118, `strike` 77, `energy` 17, `flame` 12, `shock` 11, `electric` 3 раза). Оставлен, чтобы оверлей данных, который его пишет, разбирался как у оригинала, а не сворачивался в [`DamageType::Unknown`].
    Explosive,
    Flame,
    /// Написание, которого собственная таблица оригинала тоже не знает.
    Unknown,
}

impl DamageType {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "none" | "" | "-" => DamageType::None,
            "strike" => DamageType::Strike,
            "shock" => DamageType::Shock,
            "energy" => DamageType::Energy,
            "electric" => DamageType::Electric,
            "explosive" => DamageType::Explosive,
            "flame" => DamageType::Flame,
            _ => DamageType::Unknown,
        }
    }

    /// Число, которое `sub_52FB70` возвращает для написания: то, по чему переключается диспетчер урона. У [`DamageType::Unknown`] своего кода нет (таблица оригинала его не назначает), поэтому `None`, а не выдуманный сентинел, который будущий `match` принял бы за настоящий вид.
    #[must_use]
    pub const fn code(self) -> Option<i32> {
        match self {
            DamageType::None => Some(0),
            DamageType::Strike => Some(1),
            DamageType::Shock => Some(2),
            DamageType::Energy => Some(3),
            DamageType::Electric => Some(4),
            DamageType::Explosive => Some(5),
            DamageType::Flame => Some(6),
            DamageType::Unknown => None,
        }
    }
}

/// Колонки, общие у всех таблиц предметов.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ItemCommon {
    pub sys_name: String,
    /// Отображаемое имя. После [`ItemTables::load`] это ячейка `Scripts/pol/locale2.txt` `<table>.<sys_name>.name`, НЕ собственная колонка `name` таблицы: колонка у оригинала мертва ([`crate::data::locale2`]), и они расходятся на 101 из 147 поставляемых `weapons`-ячеек.
    /// `ItemCommon::read` по-прежнему заполняет её из колонки, так что вызывающий, разбирающий таблицу руками без [`ItemTables::localize`], получает текст самого файла.
    pub name: String,
    pub basic_cost: i32,
    /// Модель/шейдер инвентаря и габарит сетки, который резервирует экран инвентаря.
    pub item_model: String,
    pub item_shader: String,
    pub item_width: i32,
    pub item_height: i32,
    pub description: String,
}

// `weight` и `min_rank` НЕ общие: у `ammunition.txt` нет ни одной колонки; они на четырёх таблицах, которые их несут, так что читатель не придумает вес патрону.

impl ItemCommon {
    /// Заменить две отображаемые ячейки ячейками `Scripts/pol/locale2.txt` или пустыми, когда в оверлее нет ключа ([`ItemTables::localize`], там и почему без запасного варианта).
    fn localize(&mut self, locale2: &Locale2, table: &str, sys_name: &str) {
        self.name = locale2.field_owned(table, sys_name, "name");
        self.description = locale2.field_owned(table, sys_name, "description");
    }

    fn read(row: &Row<'_>) -> Result<Self, TableError> {
        Ok(ItemCommon {
            sys_name: text(row, "sys_name")?,
            name: row.required("name")?.trim().to_owned(),
            // `-` у всех 34 строк `equipment.txt` «Власти Закона»: поток (`Row::stream_i32`), как у оригинала.
            basic_cost: row.stream_i32("basic_cost")?,
            item_model: text(row, "item_model")?,
            item_shader: text(row, "item_shader")?,
            item_width: row.i32("item_width")?,
            item_height: row.i32("item_height")?,
            description: text(row, "description")?,
        })
    }
}

/// Строка `weapons.txt`. Serde: встроенная пушка техники едет в сейве внутри `PopulationPlacement::tech_weapon`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WeaponInfo {
    pub common: ItemCommon,
    pub weight: f32,
    pub min_rank: i32,
    /// `pistol` / `cannon` / `autocannon` …: какой набор анимаций и слот руки.
    pub hold_type: String,
    pub strength: i32,
    pub wisdom: i32,
    /// Совпадает с `caliber` принимаемых патронов.
    pub caliber: f32,
    pub qty_in_aim_shot: i32,
    pub qty_in_auto_shot: i32,
    pub mp_to_shot: i32,
    pub mp_to_reload: i32,
    pub basic_damage: i32,
    pub additional_damage: i32,
    pub basic_damage_type: DamageType,
    pub additional_damage_type: DamageType,
    pub range: i32,
    /// **Ёмкость магазина в патронах**, несмотря на название колонки ([`WeaponInfo::magazine_capacity`], аксессор для всех потребителей).
    pub basic_quality: i32,
    /// `basic_accuracy` как написано: `70%` читается `70`. Оставлено авторским процентом, не делённым.
    pub basic_accuracy_percent: i32,
    pub shot_sound: String,
    pub autoshot_sound: String,
    pub ammo_load_sound: String,
    pub hold_model: String,
    pub flash_effect_name: String,
    /// Смещение дула из `"x;y;z"`.
    pub barrel: Option<[f32; 3]>,
    /// Смещение вылета гильзы.
    pub shell: Option<[f32; 3]>,
    pub max_scatter: i32,
}

/// Строка `ammunition.txt`.
#[derive(Debug, Clone, PartialEq)]
pub struct AmmoInfo {
    pub common: ItemCommon,
    pub caliber: f32,
    pub shells_effect: String,
    pub basic_damage: i32,
    pub additional_damage: i32,
    pub basic_damage_type: DamageType,
    pub additional_damage_type: DamageType,
    pub range: i32,
    /// Дистанция, за которой урон начинает падать, и насколько.
    pub falloff_level: i32,
    pub damage_falloff: i32,
    /// **Наибольшее число, которое может держать одна пачка этого патрона** ([`AmmoInfo::stack_cap`]).
    pub basic_quality: i32,
    pub damage_radius: f32,
    pub trace_effect: String,
    pub hit_effect: String,
}

impl WeaponInfo {
    /// `sub_537F70`: сколько патронов держит магазин оружия. Перезарядка
    /// ([`crate::logic::carried::reload`]) заполняет до него, предикат `sub_566AD0` отказывает, когда
    /// магазин дошёл.
    ///
    /// # Почему колонка `basic_quality` — ёмкость
    ///
    /// Имя обманчиво, колонки «размер магазина» нет; измерено тремя чтениями:
    ///
    /// * **Геттер**: `0x00537F70: mov eax,[ecx+0x80]; ret`, `int` на `WeaponInfo+0x80`;
    /// * **Парсер** `sub_5401D0`: пара (резолв `sub_542F90`) `basic_quality` —
    ///   `dword_7042D4`/`dword_7042D8` (`00542F90_sub_542F90.c:445`/`:450`), `0x005407B7 mov
    ///   eax,[0x7042D4]` … `0x005407EE lea eax,[ebx+0x80]` / `0x005407FB call [0x68195C]`
    ///   (`operator>>(int&)`); Hex-Rays теряет операнд, как у шести соседей. Тот же код кладёт
    ///   `qty_in_aim_shot` на `+0x7C` и `mp_to_shot` на `+0x90`, как установили
    ///   [`crate::logic::shot::rounds_per_pull`] и [`crate::logic::shot::mp_cost`];
    /// * **Подпись**: `sub_53AFE0` печатает поле под `tp_bquality` = `Количество в обойме:`
    ///   (`Scripts/Logic/str_res.txt`).
    ///
    /// Четвёртое: `sub_53BCF0` (присоединить магазин) зажимает магазин, чей счёт превышает
    /// `*(weaponInfo + 128)` (`0x80`). **Данные**: `energic`/`mark4` (ракетницы) `1`, `bumblebee`
    /// `3`, `du` `5`, `mark8` (автопушка) `100`, для калибра не выше [`AmmoInfo::stack_cap`] (у
    /// «качества» причины не было бы).
    #[must_use]
    pub const fn magazine_capacity(&self) -> i32 {
        self.basic_quality
    }
}

impl AmmoInfo {
    /// Потолок `sub_544DC0` для записи счёта пачки: `AmmoInfo+0x78`, колонка `basic_quality` из
    /// `ammunition.txt`.
    ///
    /// `sub_544DC0(item, n)` — единственный СЕТТЕР счёта боеприпаса (`sub_51FA60` стороны стрельбы
    /// — другой, с нулевым полом): `v7 = *(*(this+4) + 120); count = min(n, v7)` (`120 == 0x78`).
    /// Смещение закреплено парсером боеприпасов: пара `basic_quality` — `dword_7041EC`
    /// (`00540CE0_sub_540CE0.c:292`/`:297`), `0x0053E1A5 mov eax,[0x7041EC]` … `0x0053E1DC lea
    /// eax,[esi+0x78]`; `caliber` (`dword_7041B4`) ложится на `+0x80`, где `sub_537850` читает
    /// float подбора патрона к оружию. **На данных зажим не срабатывает** (патронов `basic_quality`
    /// не меньше наибольшего магазина калибра: `0.4`: 30 против 5…15; `1.1`: 100 против 20…100;
    /// `2.0`: 128 против 36…64; `3.1`: 1 против 1); воспроизведён: доказан, дёшев, оверлей с
    /// пониженной строкой разошёлся бы молча.
    #[must_use]
    pub const fn stack_cap(&self) -> i32 {
        self.basic_quality
    }
}

/// Строка `armors.txt`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArmorInfo {
    pub common: ItemCommon,
    pub weight: f32,
    pub min_rank: i32,
    /// `strike` / `energy`: от чего защищает лучше всего.
    pub armor_type: String,
    pub strength: i32,
    /// Слоты имплантов.
    pub slots: i32,
    /// Множители урона по зонам попадания: ниже 1 защищает, выше 1 ухудшает.
    pub body: f32,
    pub legs: f32,
    pub hands: f32,
    pub head: f32,
    /// Множитель при попадании сзади.
    pub rear_amplify: f32,
    pub mp_to_activate: i32,
    /// `suit`: внешний вид на модели персонажа (`norm`, `suit1`, `scuba`, …).
    pub suit: String,
}

/// Строка `equipment.txt`. `Default`, как у `WeaponInfo`: герметичные тестовые фикстуры строят строку руками ([`crate::logic::slots`], [`crate::logic::slot_view`]); боевой путь читает строки таблицы.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EquipmentInfo {
    pub common: ItemCommon,
    pub weight: f32,
    pub min_rank: i32,
    /// `medic` / `scaner` / `camera` / `shield` / `amplifier` / `key` …
    pub equipment_type: String,
    pub hold_type: String,
    /// `None`, где таблица пишет `-`: 28 из 50 строк (ключи, кейсы, блокнот, квестовый кристалл), потому что у ключа нет требования навыка, цены активации и эффекта. `None` говорит именно это, а `0` читался бы «требует навык 0» и не отличался бы от написанного нуля.
    pub wisdom: Option<i32>,
    /// `always` / `on/off` / `one-time`: как активируется.
    pub status: String,
    pub mp_to_activate: Option<i32>,
    pub basic_effect: Option<i32>,
    pub charge: Option<i32>,
    /// Дробное число: `float` по `>>` в `sub_53EE60` (щит/камера, `+0x70`) и `sub_53F7F0` (сканер, `+0x6C`) {ДИЗ}; у «Власти Закона» `0.5` / `1.5`.
    pub range: Option<f32>,
    pub basic_effect_type: String,
    pub hold_model: String,
    pub effects_visuals: String,
}

/// Строка `grenades.txt`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GrenadeInfo {
    pub common: ItemCommon,
    pub weight: f32,
    pub min_rank: i32,
    pub strength: i32,
    pub wisdom: i32,
    pub mp_to_activate: i32,
    pub range: i32,
    pub basic_damage: i32,
    pub additional_damage: i32,
    pub basic_damage_type: DamageType,
    pub additional_damage_type: DamageType,
    pub hold_model: String,
    pub trace_effect: String,
    pub hit_effect: String,
}

/// Имя частицы `hit_effect` попавшего выстрела: ПАТРОНА, когда орудие стреляет им, иначе самого
/// орудия.
///
/// Данные (`head -1 Scripts/Logic/*.txt`): у `weapons.txt` колонки `hit_effect` НЕТ (только
/// `flash_effect_name`, вспышка дула), поэтому у [`WeaponInfo`] поля нет и выстрел персонажа берёт
/// имя с патрона; у `ammunition.txt` все 51 строка заполнены (`hit_small_sparks`,
/// `hit_tiny_explosion`, ...), запасной `gun_hit_effect` для персонажа не срабатывает; у `tech.txt`
/// колонка путь пушки техники: 12 из 59 заполнены, 47 (безоружные) пусто, техника патрон не
/// стреляет (`GameScene::body_weapon` — `None`), тогда запасной. Запасной вариант, а не `match` по
/// «это техника»: модифицированная строка `ammunition.txt` с пустой ячейкой деградирует в орудие.
/// Это только ДОВОДИТ значение до попадания; частицу оригинал привязывает к одному из четырёх
/// слотов точек тела (`RealEntity` слот 24, `sub_449A90`), здесь этого нет.
#[must_use]
pub fn hit_effect_at_impact<'a>(gun_hit_effect: &'a str, ammo: Option<&'a AmmoInfo>) -> &'a str {
    match ammo {
        Some(ammo) if !ammo.hit_effect.is_empty() => ammo.hit_effect.as_str(),
        _ => gun_hit_effect,
    }
}

/// В какой таблице разрешается имя.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Weapon,
    Ammo,
    Armor,
    Equipment,
    Grenade,
}

/// Все пять таблиц по `sys_name`.
#[derive(Debug, Clone, Default)]
pub struct ItemTables {
    pub weapons: BTreeMap<String, WeaponInfo>,
    pub ammunition: BTreeMap<String, AmmoInfo>,
    pub armors: BTreeMap<String, ArmorInfo>,
    pub equipment: BTreeMap<String, EquipmentInfo>,
    pub grenades: BTreeMap<String, GrenadeInfo>,
}

impl ItemTables {
    /// Прочитать и типизировать все пять поставляемых таблиц и заменить их отображаемый текст `Scripts/pol/locale2.txt` ([`Self::localize`]: отсюда текст, который видит игрок).
    pub fn load(assets: &Assets) -> Result<Self, LogicError> {
        let mut tables = ItemTables {
            weapons: read(&load_logic_table(assets, "weapons")?, read_weapon)?,
            ammunition: read(&load_logic_table(assets, "ammunition")?, read_ammo)?,
            armors: read(&load_logic_table(assets, "armors")?, read_armor)?,
            equipment: read(&load_logic_table(assets, "equipment")?, read_equipment)?,
            grenades: read(&load_logic_table(assets, "grenades")?, read_grenade)?,
        };
        tables.localize(&Locale2::load_or_empty(assets));
        Ok(tables)
    }

    /// Перезаписать каждое `name`/`description` ячейкой `Scripts/pol/locale2.txt` этой строки. ≙ места показа оригинала (`sub_58A6B0`, `sub_518FB0`, `sub_524CC0` прочитаны целиком): строят `<table>.<sys_name>.<column>` и читают оверлей, собственную колонку таблицы с этим именем не открывают.
    /// Тексты действительно различаются (101 из 147 `weapons`-ячеек), так что это не no-op под видом верности. **Отсутствующий ключ ОБНУЛЯЕТ поле**: у оригинала запасного варианта нет, а выдумка вывела бы на экран текст, которого игра не показывает; у всех 182 строк предметов оба ключа есть.
    pub fn localize(&mut self, locale2: &Locale2) {
        for (sys_name, row) in &mut self.weapons {
            row.common.localize(locale2, "weapons", sys_name);
        }
        for (sys_name, row) in &mut self.ammunition {
            row.common.localize(locale2, "ammunition", sys_name);
        }
        for (sys_name, row) in &mut self.armors {
            row.common.localize(locale2, "armors", sys_name);
        }
        for (sys_name, row) in &mut self.equipment {
            row.common.localize(locale2, "equipment", sys_name);
        }
        for (sys_name, row) in &mut self.grenades {
            row.common.localize(locale2, "grenades", sys_name);
        }
    }

    /// В какой таблице лежит `sys_name`, если вообще. Пространства имён почти не пересекаются, но `fiery_grenade` и в `ammunition.txt`, и в `grenades.txt` (бросается как граната и стреляется как патрон), и поиск отдаёт первое совпадение в порядке таблиц (weapon, ammo, armor, equipment, grenade): это имя сообщается как `Ammo`.
    /// Лучше вызов, назвавший предмет: скрипт предмета говорит `grenade(fiery_grenade)` или `ammo(fiery_grenade)` и уже знает таблицу; этот поиск для вызывающих с голым именем.
    #[must_use]
    pub fn kind_of(&self, sys_name: &str) -> Option<ItemKind> {
        if self.weapons.contains_key(sys_name) {
            Some(ItemKind::Weapon)
        } else if self.ammunition.contains_key(sys_name) {
            Some(ItemKind::Ammo)
        } else if self.armors.contains_key(sys_name) {
            Some(ItemKind::Armor)
        } else if self.equipment.contains_key(sys_name) {
            Some(ItemKind::Equipment)
        } else if self.grenades.contains_key(sys_name) {
            Some(ItemKind::Grenade)
        } else {
            None
        }
    }

    /// Отображаемое имя предмета для строк ленты: `name` записи из `locale2` ({ПСК sub_52B5B0}-путь `prototype+40`). Нет записи или пустое имя — пустая строка, как у оригинала (`sub_5230E0` на промахе): системный код (`picklock`) игроку не показывается никогда.
    #[must_use]
    pub fn display_name(&self, sys_name: &str) -> &str {
        self.common(sys_name)
            .map_or("", |common| common.name.as_str())
    }

    /// Общие колонки той записи, что несёт это имя.
    #[must_use]
    pub fn common(&self, sys_name: &str) -> Option<&ItemCommon> {
        match self.kind_of(sys_name)? {
            ItemKind::Weapon => self.weapons.get(sys_name).map(|item| &item.common),
            ItemKind::Ammo => self.ammunition.get(sys_name).map(|item| &item.common),
            ItemKind::Armor => self.armors.get(sys_name).map(|item| &item.common),
            ItemKind::Equipment => self.equipment.get(sys_name).map(|item| &item.common),
            ItemKind::Grenade => self.grenades.get(sys_name).map(|item| &item.common),
        }
    }

    /// Полное число записей во всех пяти таблицах.
    #[must_use]
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.weapons.len()
            + self.ammunition.len()
            + self.armors.len()
            + self.equipment.len()
            + self.grenades.len()
    }
}

fn read<T>(
    table: &Table,
    reader: fn(&Row<'_>) -> Result<T, TableError>,
) -> Result<BTreeMap<String, T>, LogicError> {
    let mut records = BTreeMap::new();
    for row in table.rows() {
        let key = row.required("sys_name")?.trim().to_owned();
        records.insert(key, reader(&row)?);
    }
    Ok(records)
}

fn read_weapon(row: &Row<'_>) -> Result<WeaponInfo, TableError> {
    Ok(WeaponInfo {
        common: ItemCommon::read(row)?,
        weight: row.f32("weight")?,
        min_rank: row.i32("min_rank")?,
        hold_type: text(row, "hold_type")?,
        strength: row.i32("strength")?,
        wisdom: row.i32("wisdom")?,
        caliber: row.f32("caliber")?,
        qty_in_aim_shot: row.i32("qty_in_aim_shot")?,
        qty_in_auto_shot: row.i32("qty_in_auto_shot")?,
        mp_to_shot: row.i32("mp_to_shot")?,
        mp_to_reload: row.i32("mp2reload")?,
        basic_damage: row.i32("basic_damage")?,
        additional_damage: row.i32("additional_damage")?,
        basic_damage_type: DamageType::parse(row.required("basic_damage_type")?),
        additional_damage_type: DamageType::parse(row.required("additional_damage_type")?),
        range: row.i32("range")?,
        basic_quality: row.i32("basic_quality")?,
        basic_accuracy_percent: percent(row, "basic_accuracy")?,
        shot_sound: text(row, "shot_sound")?,
        autoshot_sound: text(row, "autoshot_sound")?,
        ammo_load_sound: text(row, "ammo_load_sound")?,
        hold_model: text(row, "hold_model")?,
        flash_effect_name: text(row, "flash_effect_name")?,
        barrel: vector3(row.required("barrel")?),
        shell: vector3(row.required("shell")?),
        max_scatter: row.i32("max_scatter")?,
    })
}

fn read_ammo(row: &Row<'_>) -> Result<AmmoInfo, TableError> {
    Ok(AmmoInfo {
        common: ItemCommon::read(row)?,
        caliber: row.f32("caliber")?,
        shells_effect: text(row, "shells_effect")?,
        basic_damage: row.i32("basic_damage")?,
        additional_damage: row.i32("additional_damage")?,
        basic_damage_type: DamageType::parse(row.required("basic_damage_type")?),
        additional_damage_type: DamageType::parse(row.required("additional_damage_type")?),
        range: row.i32("range")?,
        falloff_level: row.i32("falloff_level")?,
        damage_falloff: row.i32("damage_falloff")?,
        basic_quality: row.i32("basic_quality")?,
        damage_radius: row.f32("damage_radius")?,
        trace_effect: text(row, "trace_effect")?,
        hit_effect: text(row, "hit_effect")?,
    })
}

fn read_armor(row: &Row<'_>) -> Result<ArmorInfo, TableError> {
    Ok(ArmorInfo {
        common: ItemCommon::read(row)?,
        weight: row.f32("weight")?,
        min_rank: row.i32("min_rank")?,
        armor_type: text(row, "type")?,
        strength: row.i32("strength")?,
        slots: row.i32("slots")?,
        body: row.f32("body")?,
        legs: row.f32("legs")?,
        hands: row.f32("hands")?,
        head: row.f32("head")?,
        rear_amplify: row.f32("rear_amplify")?,
        mp_to_activate: row.i32("mp_to_activate")?,
        suit: text(row, "suit")?,
    })
}

fn read_equipment(row: &Row<'_>) -> Result<EquipmentInfo, TableError> {
    Ok(EquipmentInfo {
        common: ItemCommon::read(row)?,
        // «Власть Закона» пишет вес через запятую (`0,1`): поток берёт начало, как `istream >>` оригинала.
        weight: row.stream_f32("weight")?,
        min_rank: row.i32("min_rank")?,
        equipment_type: text(row, "type")?,
        hold_type: text(row, "hold_type")?,
        wisdom: optional_number(row, "wisdom")?,
        status: text(row, "status")?,
        mp_to_activate: optional_number(row, "mp_to_activate")?,
        basic_effect: optional_number(row, "basic_effect")?,
        charge: optional_number(row, "charge")?,
        range: optional_float(row, "range")?,
        basic_effect_type: text(row, "basic_effect_type")?,
        hold_model: text(row, "hold_model")?,
        effects_visuals: text(row, "effects_visuals")?,
    })
}

fn read_grenade(row: &Row<'_>) -> Result<GrenadeInfo, TableError> {
    Ok(GrenadeInfo {
        common: ItemCommon::read(row)?,
        weight: row.f32("weight")?,
        min_rank: row.i32("min_rank")?,
        strength: row.i32("strength")?,
        wisdom: row.i32("wisdom")?,
        mp_to_activate: row.i32("mp_to_activate")?,
        range: row.i32("range")?,
        basic_damage: row.i32("basic_dmg")?,
        additional_damage: row.i32("additional_dmg")?,
        basic_damage_type: DamageType::parse(row.required("basic_dmg_type")?),
        additional_damage_type: DamageType::parse(row.required("additional_dmg_type")?),
        hold_model: text(row, "hold_model")?,
        trace_effect: text(row, "trace_effect")?,
        hit_effect: text(row, "hit_effect")?,
    })
}

/// Дробная колонка с маркером `-` «не применимо»; читается потоком `istream >> float` ([`Row::stream_f32`]).
fn optional_float(row: &Row<'_>, column: &str) -> Result<Option<f32>, TableError> {
    let value = row.required(column)?.trim();
    if value.is_empty() || value == "-" {
        return Ok(None);
    }
    row.stream_f32(column).map(Some)
}

/// Числовая колонка, которая может нести маркер таблицы `-` «не применимо». Число читается потоком
/// ([`Row::stream_i32`]), как `istream >> int` оригинала.
fn optional_number(row: &Row<'_>, column: &str) -> Result<Option<i32>, TableError> {
    let value = row.required(column)?.trim();
    if value.is_empty() || value == "-" {
        return Ok(None);
    }
    row.stream_i32(column).map(Some)
}

/// Текстовая колонка с применённым соглашением `-` «нет».
fn text(row: &Row<'_>, column: &str) -> Result<String, TableError> {
    let value = row.required(column)?.trim();
    Ok(if value == "-" {
        String::new()
    } else {
        value.to_owned()
    })
}

/// `70%` → `70`.
fn percent(row: &Row<'_>, column: &str) -> Result<i32, TableError> {
    let value = row.required(column)?.trim();
    let digits = value.strip_suffix('%').unwrap_or(value);
    digits.parse().map_err(|_| TableError {
        table: String::new(),
        record: Some(row.number()),
        kind: crate::data::table::TableErrorKind::NotANumber {
            column: column.to_owned(),
            value: value.to_owned(),
        },
    })
}

/// `"0.127;0.017;0.066"` → `[x, y, z]`; хвостовой `;` допускается, у ствола `du` он есть. `-` и непарсимое читается `None`.
fn vector3(value: &str) -> Option<[f32; 3]> {
    let value = value.trim().trim_matches('"');
    if value.is_empty() || value == "-" {
        return None;
    }
    let mut parts = value.trim_end_matches(';').split(';');
    let mut vector = [0.0f32; 3];
    for slot in &mut vector {
        *slot = parts.next()?.trim().parse().ok()?;
    }
    parts.next().is_none().then_some(vector)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_of(header: &str, record: &str) -> Table {
        Table::parse("t.txt", format!("{header}\r\n{record}\r\n").as_bytes()).expect("parse")
    }

    /// Каждое написание, которое перечисляет `sub_52FB70`, с числом, которое она возвращает; закреплены по отдельности, а не циклом, так что мутация, меняющая две ветки местами, ловится по имени.
    #[test]
    fn damage_type_codes_match_the_originals_own_table() {
        for (spelling, expected, code) in [
            ("none", DamageType::None, 0),
            ("strike", DamageType::Strike, 1),
            ("shock", DamageType::Shock, 2),
            ("energy", DamageType::Energy, 3),
            ("electric", DamageType::Electric, 4),
            ("explosive", DamageType::Explosive, 5),
            ("flame", DamageType::Flame, 6),
        ] {
            assert_eq!(
                DamageType::parse(spelling),
                expected,
                "parsing {spelling:?}"
            );
            assert_eq!(expected.code(), Some(code), "code of {spelling:?}");
        }
    }

    /// Пара, делающая нумерацию убедительной: ровно три вида с колонкой сопротивления `people.txt` — три, которые диспетчер (`sub_5844B0`) сопротивляет, и это чётные коды; будущая перенумерация таблицы это ломает.
    #[test]
    fn the_resisted_flavours_are_exactly_the_three_with_a_resistance_column() {
        let resisted = [DamageType::Shock, DamageType::Electric, DamageType::Flame];
        for flavour in resisted {
            let code = flavour.code().expect("a listed flavour has a code");
            assert_eq!(code % 2, 0, "{flavour:?} is resisted, so its code is even");
        }
        for flavour in [
            DamageType::Strike,
            DamageType::Energy,
            DamageType::Explosive,
        ] {
            let code = flavour.code().expect("a listed flavour has a code");
            assert_eq!(code % 2, 1, "{flavour:?} is unresisted, so its code is odd");
        }
    }

    /// `-` и пустая ячейка — собственные «нет» таблиц; то, чего таблица оригинала не знает, не имеет кода вовсе, а не сентинел, который `match` принял бы за настоящий вид.
    #[test]
    fn an_unlisted_spelling_has_no_code() {
        assert_eq!(DamageType::parse("-"), DamageType::None);
        assert_eq!(DamageType::parse(""), DamageType::None);
        assert_eq!(DamageType::parse("plasma"), DamageType::Unknown);
        assert_eq!(DamageType::Unknown.code(), None);
        // Точное сравнение, не префикс: таблица оригинала не приняла бы это за `flame`.
        assert_eq!(DamageType::parse("flamethrower"), DamageType::Unknown);
    }

    /// {ДИЗ 0x53F067 / 0x53F9A6}: колонка `range` оборудования читается `istream >> float`, а карточка печатает её `movss` ({ДИЗ 0x539A94}) — дробные `0.5` и `1.5` щитов «Власти Закона» целыми не становятся; `-` — «нет».
    #[test]
    fn equipment_range_keeps_its_fraction() {
        let header = "sys_name\tname\tbasic_cost\titem_model\titem_shader\titem_width\titem_height\t\
description\tweight\tmin_rank\ttype\thold_type\twisdom\tstatus\tmp_to_activate\tbasic_effect\tcharge\t\
range\tbasic_effect_type\thold_model\teffects_visuals";
        for (cell, expected) in [
            ("0.5", Some(0.5)),
            ("1.5", Some(1.5)),
            ("10", Some(10.0)),
            ("-", None),
        ] {
            let table = row_of(
                header,
                &format!("s\tS\t0\t-\t-\t1\t1\t-\t0,1\t0\tshield\t-\t1\ton/off\t5\t1\t3\t{cell}\t-\t-\t-"),
            );
            let info = read_equipment(&table.row(0).expect("row")).expect("equipment");
            assert_eq!(info.range, expected, "{cell}");
        }
    }

    #[test]
    fn reads_a_weapon_row() {
        let table = row_of(
            "sys_name\tname\tinitials\tbasic_cost\thold_type\tstrength\twisdom\tcaliber\tweight\t\
qty_in_aim_shot\tqty_in_auto_shot\tmp_to_shot\tmp2reload\tbasic_damage\tadditional_damage\t\
basic_damage_type\tadditional_damage_type\trange\tbasic_quality\tbasic_accuracy\tshot_sound\t\
autoshot_sound\tammo_load_sound\thold_model\tflash_effect_name\titem_model\titem_shader\t\
item_width\titem_height\tbarrel\tshell\tdescription\tmin_rank\tmax_scatter",
            "du\tDu\t-\t450\tpistol\t1\t7\t0.4\t0.5\t1\t1\t10\t1\t0\t6\tnone\tshock\t\
0\t5\t60%\tweapons/Du_s\tweapons/Du_s\tweapons/Du_r\tdu\tflash_small_flame\tweapons/du\t\
weapons/du\t4\t3\t\"0.257;0.013;0.083;\"\t\"0.108;0.022;0.081\"\t-\t0\t13",
        );
        let weapon = read_weapon(&table.row(0).expect("row")).expect("weapon");
        assert_eq!(weapon.common.sys_name, "du");
        // Кириллицу покрывает корпусной гейт, читающий настоящие байты CP1251; эта фикстура — UTF-8 литерал и была бы испорчена тем же декодером.
        assert_eq!(weapon.common.name, "Du");
        assert_eq!(weapon.common.basic_cost, 450);
        assert_eq!(weapon.basic_accuracy_percent, 60);
        assert_eq!(weapon.additional_damage_type, DamageType::Shock);
        assert_eq!(weapon.basic_damage_type, DamageType::None);
        // Хвостовой `;` в поставляемом значении не должен терять тройку.
        assert_eq!(weapon.barrel, Some([0.257, 0.013, 0.083]));
        assert_eq!(weapon.shell, Some([0.108, 0.022, 0.081]));
        // `-` читается как отсутствующее, а не литеральный текст.
        assert_eq!(weapon.common.description, "");
    }

    /// Две вещи сразу, обе по ПОСТАВЛЯЕМОЙ строке `standart_shell`, скопированной дословно (заголовок и запись) из `ammunition.txt`: 1) `read_ammo` хранит `hit_effect`: через парсер значение вообще попадает в порт; 2) [`hit_effect_at_impact`] предпочитает патрон орудию и откатывается к орудию,
    /// только когда патрона нет (техника) или ячейка патрона пуста (у поставляемых нет, у модифицированной может быть). Строка орудия НАМЕРЕННО отличается от строки патрона, чтобы реализация, вернувшая не ту, не прошла случайно.
    #[test]
    fn a_landed_shot_takes_its_hit_effect_from_the_cartridge_and_falls_back_to_the_gun() {
        let table = row_of(
            "sys_name\tname\tinitials\tcaliber\tshells_effect\tbasic_damage\tadditional_damage\t\
basic_damage_type\tadditional_damage_type\trange\tfalloff_level\tdamage_falloff\tbasic_quality\t\
damage_radius\tfile_name\tshot_name\ttrace_effect\thit_effect\tbasic_cost\titem_model\t\
item_shader\titem_width\titem_height\tdescription",
            "standart_shell\t----------------\t-\t0.4\tshell_0_4\t5\t0\tstrike\tnone\t14\t7\t0\t\
30\t0.1\t\t\ttrace_small_line_orange\thit_small_sparks\t25\tshells_new/standart_shell\t\
ammunition/standart_shell\t2\t2\t-",
        );
        let ammo = read_ammo(&table.row(0).expect("row")).expect("ammo");
        assert_eq!(ammo.hit_effect, "hit_small_sparks");

        // Собственная ячейка орудия техники из строки `cyber_spider_small` `tech.txt`.
        let gun = "hit_shock_explosion";
        assert_eq!(
            hit_effect_at_impact(gun, Some(&ammo)),
            "hit_small_sparks",
            "a cartridge in the gun answers, not the gun"
        );
        assert_eq!(
            hit_effect_at_impact(gun, None),
            "hit_shock_explosion",
            "no cartridge -- the vehicle-gun path"
        );
        let mut blank = ammo.clone();
        blank.hit_effect = String::new();
        assert_eq!(
            hit_effect_at_impact(gun, Some(&blank)),
            "hit_shock_explosion",
            "a blank cartridge cell degrades to the gun, not to nothing"
        );
        assert_eq!(
            hit_effect_at_impact("", Some(&blank)),
            "",
            "neither side authored one: the answer is empty, and the caller shows no particle"
        );
    }

    /// Ёмкость магазина по ПОСТАВЛЯЕМЫМ строкам, скопированным дословно (заголовок и запись) из `weapons.txt` и `ammunition.txt`: `du` и `standart_shell`, те же, что у тестов выше, чтобы фикстуры не расходились с настоящими колонками.
    /// Ожидаемые числа из независимого источника: сами таблицы, перекрёстно с подписью подсказки `tp_bquality` = «Количество в обойме» в `str_res.txt`. `du` держит 5 патронов патрона, пачка которого 30 в коробке; числа РАЗНЫЕ намеренно, чтобы реализация, читающая ёмкость с патрона (или предел пачки с орудия), не прошла.
    #[test]
    fn the_magazine_capacity_is_the_weapons_basic_quality_and_the_stack_cap_the_cartridges() {
        let weapons = row_of(
            "sys_name\tname\tinitials\tbasic_cost\thold_type\tstrength\twisdom\tcaliber\tweight\t\
qty_in_aim_shot\tqty_in_auto_shot\tmp_to_shot\tmp2reload\tbasic_damage\tadditional_damage\t\
basic_damage_type\tadditional_damage_type\trange\tbasic_quality\tbasic_accuracy\tshot_sound\t\
autoshot_sound\tammo_load_sound\thold_model\tflash_effect_name\titem_model\titem_shader\t\
item_width\titem_height\tbarrel\tshell\tdescription\tmin_rank\tmax_scatter",
            "du\tDu\t-\t450\tpistol\t1\t7\t0.4\t0.5\t1\t1\t10\t1\t0\t6\tnone\tshock\t\
0\t5\t60%\tweapons/Du_s\tweapons/Du_s\tweapons/Du_r\tdu\tflash_small_flame\tweapons/du\t\
weapons/du\t4\t3\t\"0.257;0.013;0.083;\"\t\"0.108;0.022;0.081\"\t-\t0\t13",
        );
        let du = read_weapon(&weapons.row(0).expect("row")).expect("weapon");
        assert_eq!(du.magazine_capacity(), 5);
        assert_eq!(
            du.basic_quality, 5,
            "the accessor reads that column and no other"
        );
        // Соседние целые колонки той же строки, чтобы читатель, взявший не ту, ловился по значению, а не по везению.
        assert_ne!(
            du.magazine_capacity(),
            du.mp_to_reload,
            "mp2reload is 1, not 5"
        );
        assert_ne!(du.magazine_capacity(), du.mp_to_shot, "mp_to_shot is 10");
        assert_ne!(
            du.magazine_capacity(),
            du.qty_in_aim_shot,
            "one round a pull"
        );
        assert_eq!(
            (du.mp_to_reload, du.mp_to_shot, du.qty_in_aim_shot),
            (1, 10, 1)
        );

        let ammunition = row_of(
            "sys_name\tname\tinitials\tcaliber\tshells_effect\tbasic_damage\tadditional_damage\t\
basic_damage_type\tadditional_damage_type\trange\tfalloff_level\tdamage_falloff\tbasic_quality\t\
damage_radius\tfile_name\tshot_name\ttrace_effect\thit_effect\tbasic_cost\titem_model\t\
item_shader\titem_width\titem_height\tdescription",
            "standart_shell\t----------------\t-\t0.4\tshell_0_4\t5\t0\tstrike\tnone\t14\t7\t0\t\
30\t0.1\t\t\ttrace_small_line_orange\thit_small_sparks\t25\tshells_new/standart_shell\t\
ammunition/standart_shell\t2\t2\t-",
        );
        let shell = read_ammo(&ammunition.row(0).expect("row")).expect("ammo");
        assert_eq!(shell.stack_cap(), 30);
        assert_eq!(shell.basic_quality, 30);
        // Пара, на которую опирается перезарядка: коробка держит шесть магазинов, и собственный потолок патрона никогда не ограничивает.
        assert!(shell.stack_cap() > du.magazine_capacity());
        // Обе строки несут калибр, по которому сверяется совместимость, и они согласуются.
        assert_eq!(du.caliber, 0.4);
        assert_eq!(shell.caliber, 0.4);
    }

    #[test]
    fn a_percentage_without_its_sign_still_reads() {
        let table = row_of("sys_name\tbasic_accuracy", "x\t80");
        assert_eq!(
            percent(&table.row(0).expect("row"), "basic_accuracy"),
            Ok(80)
        );
    }

    #[test]
    fn a_dash_vector_reads_as_absent() {
        assert_eq!(vector3("-"), None);
        assert_eq!(vector3(""), None);
        assert_eq!(vector3("1;2"), None);
        assert_eq!(vector3("1;2;3"), Some([1.0, 2.0, 3.0]));
    }

    #[test]
    fn damage_types_cover_the_shipped_spellings() {
        for (text, expected) in [
            ("none", DamageType::None),
            ("strike", DamageType::Strike),
            ("energy", DamageType::Energy),
            ("shock", DamageType::Shock),
            ("electric", DamageType::Electric),
            ("flame", DamageType::Flame),
        ] {
            assert_eq!(DamageType::parse(text), expected);
        }
        assert_eq!(DamageType::parse("plasma"), DamageType::Unknown);
    }

    #[test]
    fn kind_of_reports_which_table_owns_a_name() {
        let mut tables = ItemTables::default();
        tables.grenades.insert(
            "handy_grenade".to_owned(),
            GrenadeInfo {
                common: ItemCommon {
                    sys_name: "handy_grenade".to_owned(),
                    name: String::new(),
                    basic_cost: 0,
                    item_model: String::new(),
                    item_shader: String::new(),
                    item_width: 0,
                    item_height: 0,
                    description: String::new(),
                },
                weight: 0.0,
                min_rank: 0,
                strength: 0,
                wisdom: 0,
                mp_to_activate: 0,
                range: 0,
                basic_damage: 0,
                additional_damage: 0,
                basic_damage_type: DamageType::None,
                additional_damage_type: DamageType::None,
                hold_model: String::new(),
                trace_effect: String::new(),
                hit_effect: String::new(),
            },
        );
        assert_eq!(tables.kind_of("handy_grenade"), Some(ItemKind::Grenade));
        assert_eq!(tables.kind_of("wolf2"), None);
        assert_eq!(tables.len(), 1);
    }
}
