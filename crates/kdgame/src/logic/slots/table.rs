//! Таблица слотов: `SlotDef`, `SlotTable`, разбор строк, факты и след предмета.

use super::*;

// Таблицы слотов

/// Одна строка `Scripts/interface/InventorySlots.txt` или `TradeSlots.txt` — 16 колонок.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotDef {
    /// Первая колонка озаглавлена по-русски («название слота»), поэтому читается по НОМЕРУ.
    pub name: String,
    pub x: i32,
    pub y: i32,
    /// В ЯЧЕЙКАХ, не в пикселях.
    pub width: i32,
    /// В ЯЧЕЙКАХ.
    pub height: i32,
    pub capacity: Capacity,
    /// ⚠️ Колонка `left_align` кладётся ИНВЕРТИРОВАННОЙ: `engine[12] = (atoi(cell) == 0)`.
    /// У всех шипнутых слотов, кроме `S_BACKPACK`, в файле стоит `1` — то есть поле `false`.
    ///
    /// ⚠️ **Имя колонки — ловушка.** Поле не влияет на выравнивание при отрисовке ничем: у
    /// `engine[12]` ровно два читателя, и оба в `sub_484E00` — это выбор НАПРАВЛЕНИЯ first-fit
    /// (`false` → слева направо `sub_4854F0`, `true` → справа налево `sub_485E00`), то есть
    /// истинный смысл «набивать от ПРАВОГО края». См. [`Grid::set_fill_from_right`].
    pub left_align: bool,
    pub selected_image: String,
    pub si_x: i32,
    pub si_y: i32,
    /// Колонка `expansion_mode`; пустая ячейка поля НЕ трогает, поэтому `None`.
    pub expansion: Option<Expansion>,
    /// Колонки `always_busy` (это СЧЁТЧИК, а не флаг) и следующие за ним `region*`.
    pub always_busy: Vec<CellRect>,
}

impl SlotDef {
    /// `sub_484E50` (`0x484E50`) — строка таблицы слотов в описание слота.
    ///
    /// Колонки по порядку: `<имя> x y width height one_item left_align unlimited
    /// selected_image si_x si_y expansion_mode always_busy region0 region2 region3`.
    /// Числовые читаются как `atoi`, то есть пустая ячейка — это `0`.
    ///
    /// # Errors
    /// Когда в таблице нет колонки с таким именем.
    pub fn from_row(row: &Row<'_>) -> Result<SlotDef, TableError> {
        let name = row.field(0).unwrap_or_default().trim().to_owned();
        let one_item = atoi(row.get("one_item")) != 0;
        let unlimited = atoi(row.get("unlimited")) != 0;
        let capacity = if unlimited {
            // `unlimited` пишется в то же поле ПОСЛЕ `one_item` и потому переопределяет его.
            Capacity::Unlimited
        } else if one_item {
            Capacity::OneItem
        } else {
            Capacity::Normal
        };
        let expansion = match row.get("expansion_mode").unwrap_or_default().trim() {
            "to_right" => Some(Expansion::ToRight),
            "to_down" => Some(Expansion::ToDown),
            _ => None,
        };
        let busy_count = atoi(row.get("always_busy")).max(0) as usize;
        let mut always_busy = Vec::with_capacity(busy_count);
        for column in ["region0", "region2", "region3"].iter().take(busy_count) {
            if let Some(rect) = parse_rect(row.get(column).unwrap_or_default()) {
                always_busy.push(rect);
            }
        }
        Ok(SlotDef {
            name,
            x: atoi(row.get("x")),
            y: atoi(row.get("y")),
            width: atoi(row.get("width")),
            height: atoi(row.get("height")),
            capacity,
            left_align: atoi(row.get("left_align")) == 0,
            selected_image: row
                .get("selected_image")
                .unwrap_or_default()
                .trim()
                .to_owned(),
            si_x: atoi(row.get("si_x")),
            si_y: atoi(row.get("si_y")),
            expansion,
            always_busy,
        })
    }

    /// Пиксельный регион слота — `(x, y, x + 10w, y + 10h)`.
    #[must_use]
    pub fn region(&self) -> [i32; 4] {
        [
            self.x,
            self.y,
            self.x + CELL_PIXELS * self.width,
            self.y + CELL_PIXELS * self.height,
        ]
    }

    /// Готовая решётка: размер, режим, направление роста и залитые «навсегда занятые»
    /// прямоугольники.
    #[must_use]
    pub fn grid(&self) -> Grid {
        let mut grid = Grid::new(self.x, self.y, self.width, self.height);
        grid.set_capacity(self.capacity);
        grid.set_fill_from_right(self.left_align);
        if let Some(expansion) = self.expansion {
            grid.set_expansion(expansion);
        }
        for rect in &self.always_busy {
            grid.fill_rect(*rect, CELL_ALWAYS_BUSY);
        }
        grid
    }
}

/// `InventorySlots.txt` / `TradeSlots.txt` целиком.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotTable {
    pub name: String,
    pub slots: Vec<SlotDef>,
}

impl SlotTable {
    /// Прочитать таблицу слотов через оверлеи ассетов.
    ///
    /// # Errors
    /// Ошибка чтения файла или разбора таблицы.
    pub fn load(assets: &Assets, name: &str) -> Result<SlotTable, LogicError> {
        let table = load_table_file(&assets.screen_file(name), name)?;
        Ok(SlotTable::from_table(name, &table)?)
    }

    /// То же над сырыми байтами CP1251 — для тестов и инструментов.
    ///
    /// # Errors
    /// Что отвергнет [`Table::parse`].
    pub fn parse(name: &str, bytes: &[u8]) -> Result<SlotTable, TableError> {
        SlotTable::from_table(name, &Table::parse(name, bytes)?)
    }

    pub(super) fn from_table(name: &str, table: &Table) -> Result<SlotTable, TableError> {
        let mut slots = Vec::with_capacity(table.len());
        for row in table.rows() {
            slots.push(SlotDef::from_row(&row)?);
        }
        Ok(SlotTable {
            name: name.to_owned(),
            slots,
        })
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&SlotDef> {
        self.slots.iter().find(|slot| slot.name == name)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

/// Смещения одного кольца спирали [`Grid::place_near`]: все `(dx, dy)` с
/// `max(|dx|,|dy|) == ring`, начиная с `(ring, 0)` против часовой — порядок внутри кольца
/// Contract-wise не закреплён (см. [`Grid::place_near`]'s own doc).
pub(super) fn ring_offsets(ring: i32) -> Vec<(i32, i32)> {
    if ring == 0 {
        return vec![(0, 0)];
    }
    let mut offsets = Vec::new();
    for dy in -ring..=ring {
        offsets.push((ring, dy));
    }
    for dx in (-ring + 1)..=ring {
        offsets.push((-dx, ring));
    }
    for dy in (-ring..=ring).rev() {
        offsets.push((-ring, dy));
    }
    for dx in (-ring..ring).rev() {
        offsets.push((dx, -ring));
    }
    offsets
}

/// `atoi` оригинала: пустая или нечисловая ячейка — это ноль, а не ошибка.
pub(super) fn atoi(cell: Option<&str>) -> i32 {
    let text = cell.unwrap_or_default().trim();
    let digits: String = text
        .char_indices()
        .take_while(|&(index, ch)| ch.is_ascii_digit() || (index == 0 && (ch == '-' || ch == '+')))
        .map(|(_, ch)| ch)
        .collect();
    digits.parse().unwrap_or(0)
}

/// `sscanf("%d,%d,%d,%d")` над ячейкой `region*`.
pub(super) fn parse_rect(cell: &str) -> Option<CellRect> {
    let mut parts = cell.trim().split(',');
    let mut next = || parts.next()?.trim().parse::<i32>().ok();
    Some(CellRect {
        x0: next()?,
        y0: next()?,
        x1: next()?,
        y1: next()?,
    })
}

// Мост к предметам порта

/// Собрать [`ItemFacts`] для предмета порта — то, что оригинал прочитал бы у его `ThingInfo`.
///
/// Возвращает `None`, когда предмет НАЗЫВАЕТ запись, которой в таблицах нет, — то есть когда
/// порт про этот предмет не знает ничего. Ключ и запись энциклопедии не называют записи в
/// принципе ([`Carried::Key`] — это уже сказано в [`super::inventory`]), поэтому у них все
/// геттеры нулевые и это не «неизвестно», а «требований нет»: в шипнутом `equipment.txt` у 28
/// строк-ключей колонка `wisdom` и вовсе прочерк. Деньгам запись тоже не нужна:
/// [`group_accepts_kind`] отвергает их до всего остального.
///
/// **Веса у боеприпасов нет**: `ammunition.txt` не имеет колонки `weight` вовсе (это уже
/// зафиксировано в [`super::items`]), поэтому вес стопки патронов здесь `0.0` — и цена её
/// подъёма с земли равна ровно одному очку хода, потому что `sub_5275C0` поднимает нулевую
/// добавку до единицы.
#[must_use]
pub fn facts_for(item: &Carried, tables: &ItemTables) -> Option<ItemFacts> {
    let kind_bits = kind_of(item).bits();
    let mut facts = ItemFacts {
        kind: kind_bits,
        ..ItemFacts::default()
    };
    match item {
        Carried::Weapon { .. } => {
            let weapon = item.weapon(tables)?;
            facts.weight = weapon.weight;
            facts.wisdom.common = weapon.wisdom;
            facts.strength.firearm = weapon.strength;
        }
        Carried::Ammo { .. } => {
            // Запись нужна только чтобы отличить известный патрон от выдуманного.
            item.ammo(tables)?;
        }
        Carried::Grenade(_) => {
            let grenade = item.grenade(tables)?;
            facts.weight = grenade.weight;
            facts.wisdom.common = grenade.wisdom;
            facts.strength.grenade = grenade.strength;
        }
        Carried::Armor(_) => {
            let armor = item.armor(tables)?;
            facts.weight = armor.weight;
            facts.helmet = armor_is_helmet(&armor.armor_type);
            facts.scuba = armor_is_scuba(&armor.suit);
            facts.strength.armor = armor.strength;
            facts.equip.wear_armor = armor.mp_to_activate;
        }
        Carried::Implant(_) => {
            let equipment = item.equipment(tables)?;
            facts.weight = equipment.weight;
            facts.wisdom.equipment = equipment.wisdom.unwrap_or(0);
            facts.equip.implant = equipment.mp_to_activate.unwrap_or(0);
        }
        Carried::Camera(_) | Carried::Shield(_) | Carried::Scanner(_) | Carried::Medikit { .. } => {
            let equipment = item.equipment(tables)?;
            facts.weight = equipment.weight;
            facts.wisdom.equipment = equipment.wisdom.unwrap_or(0);
        }
        Carried::Money(_) | Carried::Key(_) | Carried::Info { .. } => {}
    }
    Some(facts)
}

/// Сколько ячеек занимает предмет — `item_width × item_height` его строки таблицы.
///
/// Колонки есть у всех пяти таблиц предметов ([`super::items::ItemCommon`]), и это ровно та
/// пара, которую сетка слота резервирует под иконку.
#[must_use]
pub fn footprint(item: &Carried, tables: &ItemTables) -> Option<(i32, i32)> {
    // Деньги — полноценный тип оригинала (`kind == 64`, `sub_52D0E0` отвергает
    // их до таблицы переходов), они лежат в окнах-хранилищах (`storage items(money1000)`,
    // банкомат china_town) и обязаны занимать ячейку полки: вид предмета оригинала
    // (`SEItemView`, `sub_4834C0`) занимает свой бокс всегда — нет картинки, рисуется
    // `wrong_image.tga` [аннотация 0x4834C0]. Без футпринта раскладка уводила предмет
    // в overflow, и окно банкомата было пустым НАРИСОВАННО при полном состоянии.
    //
    // (4, 2) — с ДАННЫХ, не с головы: ячейка = 10 px ([ДИЗ 0x486129]:
    // `lea eax,[ebx+ebx*4]; lea eax,[esi+eax*2]` — умножение на 10); родственная авторская
    // иконка `moneycase.tga` — РОВНО 40×20 px = 4×2 ячейки [ДАН, ресурсы КДР], сама
    // `money.tga` — 43×21 px: бокс 4×2 при 1:1-центровке `sub_4834C0` она перекрывает
    // на 3 px, что штатно. Пропорции — оригинальной эпохи, а не модовой перерисовки:
    // рядом в `kdr_pictures.pak` лежат `moneycase.tga.old` (2002) и `money.tga.old`
    // (2001) с ТЕМИ ЖЕ 40×20 и 43×21 [ДАН]; в стоковом Pictures.pak 1.64 иконки денег
    // нет вовсе (единственный «money» — текстура мебельной модели
    // `Textures/Power_of_Law/Furniture/MoneyCase.DDS`). ⚠️ ThingInfo денег в бинарнике
    // не прочитано (w/h недоказаны напрямую) — правило порта, поставленное на данные;
    // см. kdgame-kdr93.jsonl (unresolved по ThingInfo).
    if matches!(item, Carried::Money(_)) {
        return Some((4, 2));
    }
    // Ключ получает бокс СВОЕЙ строки `equipment.txt`. У оригинала запись ключа
    // -- `KeyInfo` (класс 128 [ДИЗ sub_534D60 @ 0x534D60: `push 0x80` в общий init
    // sub_535240, затем vtable 0x691ABC]), живёт в реестре записей по паре (класс, имя)
    // [ДИЗ sub_52B060 @ 0x52B060: `sub_4FB390` = `[rec+0x14]` + strcmp имени из `[rec+8]`].
    // Бокс полки -- пара ThingInfo+0x1C/+0x20 в ЯЧЕЙКАХ по 10 px: вид предмета (`SEItemView`,
    // sub_4834C0) строит бокс `10*w × 10*h` и центрирует картинку 1:1 [ДИЗ sub_4834C0 @
    // 0x4834C0: `(10*w - imgW)/2`; пара берётся из записи вещи [ДИЗ sub_5164E0 @ 0x5164E0:
    // `return *(this+4)` -- запись из вещи; sub_516330 @ 0x516330: `return this + 28`]].
    // Значения пары -- [ДАН] колонки `item_width`/`item_height` его же строки таблицы
    // (имена колонок в exe: 0x691F88/0x691F94, их читает инициализатор индексов колонок
    // sub_540CE0-семья): picklock 2×6, keylock/old_key/security_pass 3×2,
    // passkey/samlee_key/electronic_key_1 2×2 -- все 25 `key()` имён скриптов строки имеют.
    // ⚠️ Писателя пары +0x1C/+0x20 в ThingInfo корпусом не найдено (греп дизасма
    // 0x515000-0x5A0000 пуст) -- решение стоит на [ДАН]-колонках таблицы; см.
    // kdgame-kdr101.jsonl. Имени без строки отвечаем None -- бокс не выдумывается.
    if let Carried::Key(name) = item {
        return tables
            .equipment
            .get(name.as_str())
            .map(|row| (row.common.item_width, row.common.item_height));
    }
    let common = match (
        item.weapon(tables),
        item.ammo(tables),
        item.armor(tables),
        item.grenade(tables),
        item.equipment(tables),
    ) {
        (Some(weapon), ..) => &weapon.common,
        (_, Some(ammo), ..) => &ammo.common,
        (_, _, Some(armor), ..) => &armor.common,
        (_, _, _, Some(grenade), _) => &grenade.common,
        (_, _, _, _, Some(equipment)) => &equipment.common,
        _ => return None,
    };
    Some((common.item_width, common.item_height))
}
