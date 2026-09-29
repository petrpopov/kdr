//! Level objects: the typed view of a `.mllev` object placement's property strings.
//!
//! Every one of the corpus's 3420 placements carries `Name`, `name`, `floor`, `object`,
//! `box_size`, `solidobject`, `shadow` and `sounds`; the interesting ones add behaviour on top.
//! `DynObjectOldData::ReadVars` (`0x42B440`, and its twin `sub_429E20`) is the original's reader,
//! and its keyword list is exactly what [`LevelObject`] models:
//!
//! * `use` — makes the object usable AND names its caption: the value is a key into
//!   `Scripts/Logic/str_res.txt` (`uo_maindoor` → "Основной вход"). 544 placements on 31 maps.
//! * `usekey` — the `key(<name>)` item that opens it; `usewisdom` — the skill needed to hack it
//!   instead.
//! * `storage` / `database` — container and terminal contents, read as parameter strings
//!   (see [`super::params`]), NOT as item scripts.
//! * `crushtype` (or `crashtype`, which the engine accepts as an equal spelling) and `hitpoints` —
//!   destructibility.
//! * `sounds` — five `;`-separated slots.
//! * `animated`, `ghost`, `transparent`, `curstate`, `station` — flags; the last two are read by
//!   the engine but appear in no shipped map.
//!
//! Keys the engine never looks for are ignored here too, including the shipped typos `storagg`,
//! `hitponts`, `hitpoint`, `hiypoints`, `tranparent`, `usg` and `uss`: reading them would give
//! this port containers and hitpoints the original does not have.

use super::params::{DatabaseSpec, StorageSpec};
use crate::level::document::{LevelDocument, ObjectPlacement};
use std::collections::BTreeSet;
use vis::algebra::Matrix3;

/// Sound slots a `sounds=` property carries.
pub const SOUND_SLOTS: usize = 5;

/// ⭐ Баг владельца #7 (2026-09-24): дверные `use`-типы корпуса — значения `str_res.txt`,
/// которые редактор ставит на ПРОХОД (двери и ворота), а не на мебель. Замер по
/// расстановкам всех карт: 15 видов, 351 размещение. Вторая, «бессловесная» рука
/// предиката (меш/имя содержит `door`) покрывает декоративные двери вовсе без `use`
/// (`command` `door01`/`doorlast` — меш `comdoor1`; `suburbia` `Door_08` — меш
/// `sh1door_2`), так что ни одно из пяти исключённых расширением имён не держится
/// на этом списке одно.
pub const DOOR_USE_LABELS: &[&str] = &[
    "uo_autodoor",
    "uo_autogate",
    "uo_backdoor",
    "uo_centralgate",
    "uo_closegate",
    "uo_door",
    "uo_energydoor",
    "uo_enter",
    "uo_lockdoor",
    "uo_maindoor",
    "uo_metaldoor",
    "uo_olddoor",
    "uo_secretdoor",
    "uo_warehousedoor",
    "uo_wooddoor",
];

/// `0x42BDD0`: `mov dword ptr [ebx + 0xb0], 0x96` — the `usewisdom` both `ReadVars` twins force
/// onto an object that names a `usekey` but no threshold of its own. Deliberately out of reach of
/// every `people.txt` `wisdom`, which is what makes such an object key-only.
pub const KEY_ONLY_WISDOM: i32 = 150;

/// What an object is made of, for destruction effects and sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrushType {
    Wood,
    Metal,
    Glass,
    Stone,
    Blast,
    /// `no` — indestructible.
    None,
    /// A spelling not in the shipped corpus; kept rather than silently mapped to `None`.
    Unknown,
}

impl CrushType {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "wood" => CrushType::Wood,
            "metal" => CrushType::Metal,
            "glass" => CrushType::Glass,
            "stone" => CrushType::Stone,
            "blast" => CrushType::Blast,
            "no" => CrushType::None,
            _ => CrushType::Unknown,
        }
    }
}

/// One placed object, with its behaviour resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelObject {
    /// `Name` — the editor identity, lower-cased so it compares directly against a `.grid`
    /// block's `ManObjName`/`HeightObjName` (which the original lower-cases on read).
    pub name: String,
    /// `name` — the mesh instance name (`Mesh_DynamicObj43_hhb1door_1shad_1`).
    pub mesh_name: String,
    /// `floor` — which storey the object belongs to.
    pub floor: Option<u32>,
    /// `use` — the `str_res.txt` caption key; `Some` means the object can be used at all.
    pub use_label: Option<String>,
    /// `usekey` — the key item that opens it.
    pub use_key: Option<String>,
    /// `usewisdom` — the skill threshold for hacking it open; `0` when neither key nor
    /// `storage` authors one **and the object names no key**, `150` when it names one without a
    /// threshold (see [`LevelObject::from_placement`]). A `storage=` value's own `wisdom(N)`
    /// lands in the same record field, so a container's threshold usually comes from there.
    pub use_wisdom: i32,
    /// `storage` — container contents and capacity.
    pub storage: Option<StorageSpec>,
    /// `database` — terminal contents.
    pub database: Option<DatabaseSpec>,
    /// `hitpoints`.
    pub hitpoints: Option<i32>,
    /// `crushtype`/`crashtype`.
    pub crush_type: CrushType,
    /// `sounds` split on `;`, trimmed; short lists leave the remaining slots empty.
    pub sounds: [String; SOUND_SLOTS],
    /// `animated=auto`.
    pub animated: bool,
    /// `ghost=yes` — walk-through.
    pub ghost: bool,
    /// `transparent=yes`.
    pub transparent: bool,
    /// `box_size=vector3(x,y,z)` as authored by the editor.
    pub box_size: Option<[f32; 3]>,
    /// The placement's world transform, so a consumer need not go back to the document.
    pub world: Matrix3,
}

impl LevelObject {
    /// Build from one placement's properties.
    ///
    /// # B0.2: `usewisdom` is not simply what the map authored
    ///
    /// The tail of both `ReadVars` twins (`sub_42B440` at `0x42BDC7`, `sub_429E20` at the same
    /// place in its own body) raises the threshold for anything that names a key:
    ///
    /// ```text
    /// cmp dword ptr [ebx + 0xb0], 0     ; +176 = usewisdom
    /// jne skip
    /// mov dword ptr [ebx + 0xb0], 0x96  ; = 150
    /// ```
    ///
    /// — i.e. `if (!usekey.empty() && usewisdom == 0) usewisdom = 150;`, verified in bytes, not in
    /// Hex-Rays. The field's own default is `0`, written by the record's constructor
    /// (`sub_429750`: `*(this + 176) = 0`).
    ///
    /// It matters because `150` is above any character's `people.txt` `wisdom` (the shipped
    /// maximum is well under `100`), so a key-locked object cannot be picked open — while a `0`
    /// would let anyone through, since `sub_566F50`'s wisdom arm runs even when the key is missing
    /// and `0` passes for every body. Reading the key without this rule is what would make the
    /// gate in [`crate::logic::doors::use_permission`] a no-op on 40 of the corpus's 46 locks.
    #[must_use]
    pub fn from_placement(placement: &ObjectPlacement) -> Self {
        let property = |key: &str| placement.property(key).map(str::trim);
        let flag = |key: &str, truth: &str| property(key).is_some_and(|value| value == truth);

        let mut sounds: [String; SOUND_SLOTS] = Default::default();
        if let Some(value) = property("sounds") {
            for (slot, part) in sounds.iter_mut().zip(value.split(';')) {
                *slot = part.trim().to_owned();
            }
        }

        let use_key = property("usekey").map(str::to_owned);
        // `.parse().ok().unwrap_or(0)` reproduces the original's `istringstream >> int`: the one
        // shipped `usewisdom no` (a `redhot` placement) leaves the field at its constructed `0`
        // there, and at `0` here.
        let authored_wisdom = property("usewisdom")
            .and_then(|value| value.parse().ok())
            .unwrap_or(0);
        // ⭐ KDR-76 (а): the `storage=` value's own `wisdom(N)` lands in the SAME record field
        // `usewisdom` writes — `sub_42ADC0` stores it at `[edi+0xb0]` (`0x42AE80`), the exact
        // offset `ReadVars`' `usewisdom` arm writes and whose tail (`0x42BDC7`) then raises to
        // [`KEY_ONLY_WISDOM`] for keyed objects. Every shipped safe/ATM authors its threshold
        // this way; no shipped object carries both keys (measured), so "key wins" is exact.
        // ⭐ Волна 4: то же для `database=` — второй читатель порога (`sub_42A790`) пишет
        // в тот же `+0xb0`; терминалы корпуса порогуют им (`EmergencyBox_01`:
        // `database wisdom(50), items(database_01), experience(50)`).
        let storage = property("storage").map(StorageSpec::parse);
        let database = property("database").map(DatabaseSpec::parse);
        let threshold = if authored_wisdom != 0 {
            authored_wisdom
        } else if let Some(database) = database.as_ref().filter(|spec| spec.wisdom != 0) {
            database.wisdom
        } else {
            storage.as_ref().map_or(0, |storage| storage.wisdom)
        };
        let locked_by_key = use_key.as_deref().is_some_and(|key| !key.is_empty());

        LevelObject {
            name: property("Name").unwrap_or_default().to_ascii_lowercase(),
            mesh_name: property("name").unwrap_or_default().to_owned(),
            floor: property("floor").and_then(|value| value.parse().ok()),
            use_label: property("use").map(str::to_owned),
            use_wisdom: if threshold == 0 && locked_by_key {
                KEY_ONLY_WISDOM
            } else {
                threshold
            },
            use_key,
            storage,
            database,
            hitpoints: property("hitpoints").and_then(|value| value.parse().ok()),
            // `crashtype` is not a typo the port tolerates — `DynObjectOldData::ReadVars` checks
            // both spellings in the same `if`, so the engine treats them as one key.
            crush_type: property("crushtype")
                .or_else(|| property("crashtype"))
                .map_or(CrushType::None, CrushType::parse),
            sounds,
            animated: flag("animated", "auto"),
            ghost: flag("ghost", "yes"),
            transparent: flag("transparent", "yes"),
            box_size: property("box_size").and_then(parse_vector3),
            world: placement.world,
        }
    }

    /// Whether the player can interact with it at all.
    #[must_use]
    pub fn is_usable(&self) -> bool {
        self.use_label.is_some()
    }

    /// ⭐ Баг владельца #7 (2026-09-24): размещение — ДВЕРЬ (или ворота), а не мебель.
    ///
    /// Критерий двух рук, обе измерены по расстановкам корпуса:
    /// * `use` — дверной тип из [`DOOR_USE_LABELS`] (`h_house` `edoor`: `uo_maindoor`);
    /// * меш (`name Mesh_…`) или само имя размещения содержит «door» — декоративные
    ///   двери без `use` (`command` `door01`/`doorlast`; `suburbia` `Door_08`).
    ///
    /// Потребитель — расширенный допуск реестра проходимости
    /// ([`crate::logic::doors::DoorCells::from_grid_admitting_excluding`]):
    /// нефлагированный след ДВЕРИ — открытый проём, который оригинал никогда не
    /// запечатывает (его реестр `sub_532750` берёт только флаг), а запечатка портом
    /// наглухо ломала живые проходы: вход жилого дома `edoor` h_house (run.log
    /// 2026-09-24: гексы 2026/1949/1952 недостижимы из 1954 — «нельзя зайти в дом»),
    /// левый коридор штаб-квартиры синдиката `door01` command (гексы 347/348 из 139).
    /// Мебель (баки, мешки, коробки) дверью не отвечает и запечатывается расширением
    /// как раньше.
    #[must_use]
    pub fn is_door(&self) -> bool {
        self.use_label
            .as_deref()
            .is_some_and(|label| DOOR_USE_LABELS.contains(&label))
            || self.name.contains("door")
            || self.mesh_name.to_ascii_lowercase().contains("door")
    }

    /// Whether it holds items.
    #[must_use]
    pub fn is_container(&self) -> bool {
        self.storage
            .as_ref()
            .is_some_and(|storage| !storage.items.is_empty())
    }

    /// Whether it can be destroyed.
    ///
    /// ⭐ KDR-146 — почему здесь НЕ читается бит «разрушаемо взрывом» (бит 2 флагов части,
    /// `+80`; в данные уровня он приходит из флага `0x100` — `desc+72 & 0x100`, а у дверей
    /// тот же бит выглядит как «a blast may not break this» `+401`). Разведка KDR-145/146
    /// уточнила СМЫСЛ этого флага: `desc+72 & 0x100` означает «**hitpoints заданы и
    /// ≠ 10000**» — маркер «у части есть настоящая прочность», а не отдельное разрешение на
    /// взрыв. Значение 10000 — «неразрушаемо» по определению (заводское), и предикат порта
    /// `hitpoints > 0` с порогом фазы 1 ([`super::explosion::Blast::breaks_body`], доставленный
    /// урон против `hitpoints`) уже исключает взрывное разрушение записи с 10000 очков: урон
    /// корпуса ни одной гранаты до них не достаёт, а фаза 2 (скрипт/пуля) у оригинала по
    /// этому биту и не ветвится. Поведение совпадает без отдельного парсинга флага —
    /// потому он здесь и не читается (см. `KNOWN_DIVERGENCES.md`, раздел KDR-145).
    #[must_use]
    pub fn is_destructible(&self) -> bool {
        !matches!(self.crush_type, CrushType::None | CrushType::Unknown)
            && self.hitpoints.is_some_and(|points| points > 0)
    }

    /// ⭐ KDR-145: ось-выровненный габарит размещения — пара углов `low..high`, собранная из
    /// редакторского `box_size` (ПОЛНЫЙ размер) и переноса мировой матрицы (`world.0[12..15]`,
    /// та же конвенция позиции, что у [`Self::usable_on_hex`]). `None` — у записи нет
    /// `box_size`: измерение корпуса (h_house 89/89, china_town 85/85 destructible-записей)
    /// показывает, что разрушаемое размещение его всегда несёт, поэтому у записи без него
    /// разрушение не даёт геометрии ни для взрыва, ни для эффектов.
    ///
    /// Компоненты взяты по модулю: в корпусе есть нулевые и отрицательные (`Window_36`
    /// china_town: `vector3(0, 2.00778, 1.3817)`; `burdock`: x = −2.27) — размер без знака,
    /// и половинки обязаны давать `low <= high` на любой оси.
    #[must_use]
    pub fn box_aabb(&self) -> Option<([f32; 3], [f32; 3])> {
        let size = self.box_size?;
        let centre = [self.world.0[12], self.world.0[13], self.world.0[14]];
        let low_high = |axis: usize| {
            let half = size[axis].abs() / 2.0;
            (centre[axis] - half, centre[axis] + half)
        };
        let (lx, hx) = low_high(0);
        let (ly, hy) = low_high(1);
        let (lz, hz) = low_high(2);
        Some(([lx, ly, lz], [hx, hy, hz]))
    }

    /// Центр [`Self::box_aabb`] без пары углов — то, чем оригинал ([ДИЗ] `sub_4A0790`,
    /// фабрика визуала разрушения) кормит эффекты и что возвращает
    /// `GameScene::destroy_object` своим вызывающим.
    #[must_use]
    pub fn box_centre(&self) -> Option<[f32; 3]> {
        self.box_size
            .map(|_| [self.world.0[12], self.world.0[13], self.world.0[14]])
    }
}

/// Every object of one level, indexed the way the tactical grid addresses them.
#[derive(Debug, Clone, Default)]
pub struct LevelObjects {
    objects: Vec<LevelObject>,
    /// ⭐ KDR-145: имена, уже разрушенные в этой сцене — порт-локальный эквивалент байта
    /// `+400` оригинала (`StaticObj`/`DynObject`), который `Entity::ForceOpen`/разрушение
    /// ([ДИЗ] `sub_4368E0`) взводит и проверяет: `byte(base+400) == 0` — единственный гейт
    /// повторного срабатывания. Ключ — имя (в нижнем регистре, как хранит
    /// [`LevelObject::name`]), потому что и реестр дверей, и поиск «первой записи» у
    /// оригинала идут по имени: одно разрушение — на имя, навсегда.
    destroyed: BTreeSet<String>,
}

impl LevelObjects {
    #[must_use]
    pub fn from_document(document: &LevelDocument) -> Self {
        LevelObjects {
            objects: document
                .object_placements
                .iter()
                .map(LevelObject::from_placement)
                .collect(),
            destroyed: BTreeSet::new(),
        }
    }

    /// Objects sharing an editor name, in placement order.
    ///
    /// A plural lookup rather than a single one because names REPEAT: `h_house` places two
    /// different doors both called `edoor`, and a `.grid` block naming `edoor` therefore refers to
    /// whichever one covers those hexes.
    pub fn by_name<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a LevelObject> + 'a {
        self.objects
            .iter()
            .filter(move |object| object.name.eq_ignore_ascii_case(name))
    }

    /// ⭐ KDR-76: имя используемого объекта, РАЗМЕЩЕНИЕ которого стоит на гексе `(x, y)`, —
    /// замена пикинга луча по мешу, которым оригинал находит объекты, не упомянутые в реестре
    /// проходимости `.grid` (банкомат `BMachine` на china_town). Реестр (`DoorCells`) остаётся
    /// первым источником: у зарегистрированных объектов гексы заперты, и волна к ним подводит
    /// игрока. Первое размещение с `use` на этом гексе побеждает — то же «первая запись»,
    /// что и у [`Self::by_name`].
    #[must_use]
    pub fn usable_on_hex(&self, x: i32, y: i32) -> Option<String> {
        self.objects
            .iter()
            .filter(|object| object.use_label.is_some())
            .find(|object| {
                let (gx, gy) =
                    super::hex::world_to_hex_coords(object.world.0[12], object.world.0[13]);
                gx == x && gy == y
            })
            .map(|object| object.name.clone())
    }

    pub fn iter(&self) -> impl Iterator<Item = &LevelObject> {
        self.objects.iter()
    }

    /// ⭐ KDR-76 (б): потребить хранилище объекта — вернуть `(имя набора, опыт)` и опустошить
    /// его `storage`, чтобы повторное использование ничего не высыпало (у оригинала окно
    /// `sub_5729A0` переоткрывается, но незабранного после полного высыпания нет). `None` —
    /// объект с этим именем не контейнер или уже потреблён.
    ///
    /// Первая запись имени побеждает — то же правило «первой записи», что и у чтения
    /// `use`/`usewisdom` в сцене.
    pub fn take_container(&mut self, name: &str) -> Option<(String, i32)> {
        let storage = self
            .objects
            .iter_mut()
            .find(|object| object.name.eq_ignore_ascii_case(name) && object.is_container())?
            .storage
            .take()?;
        Some((storage.items, storage.experience))
    }

    /// ⭐ Волна 4: потребить базу данных терминала — вернуть `(имя набора, опыт)` и
    /// опустошить его `database`, чтобы повторное использование не раскладывало записи
    /// и не давало опыт второй раз. Первая запись имени побеждает — то же правило, что
    /// у [`Self::take_container`].
    pub fn take_database(&mut self, name: &str) -> Option<(String, i32)> {
        let database = self
            .objects
            .iter_mut()
            .find(|object| {
                object.name.eq_ignore_ascii_case(name)
                    && object
                        .database
                        .as_ref()
                        .is_some_and(|database| !database.items.is_empty())
            })?
            .database
            .take()?;
        Some((database.items, database.experience))
    }

    /// ⭐ KDR-145 ≙ `byte(base+400) != 0` оригинала: разрушен ли объект с этим именем.
    /// Имя — то, по которому оригинал держит сущности (`sub_42D340` ищет «первую запись»),
    /// поэтому состояние здесь ИМЕННОЕ, а не поразмещенческое.
    #[must_use]
    pub fn is_destroyed(&self, name: &str) -> bool {
        self.destroyed.contains(&name.to_ascii_lowercase())
    }

    /// ⭐ KDR-145 ≙ взведение `+400` (`sub_4368E0` пишет его на выходе): отметить имя
    /// разрушенным. `true` — впервые (флаг только что встал), `false` — уже стоял:
    /// повторное разрушение ничего не делает, ровно как гейт `byte(base+400) == 0`
    /// оригинала.
    pub fn mark_destroyed(&mut self, name: &str) -> bool {
        self.destroyed.insert(name.to_ascii_lowercase())
    }

    /// ⭐ KDR-145 ≙ фильтр фазы 2 `sub_430BD0`: найти запись имени, которая ещё НЕ
    /// разрушена (`+400 == 0`) и разрушаема (`+401 != 0` — бит `0x80` данных уровня; у
    /// порта его отвечает предикат [`LevelObject::is_destructible`], см. там же про бит 2
    /// флагов взрыва) — и разрушить её, взведя флаг. Возврат — ИНДЕКС разрушенной
    /// записи (≡ индексу размещения в `LevelDocument::object_placements`, сборка
    /// поэлементная), `None` — имени нет, оно не разрушаемо или уже разрушено.
    ///
    /// «Первая destructible-запись» побеждает — то же правило первой записи, что у
    /// [`Self::by_name`]/[`Self::take_container`]. Возврат — индекс, а не ссылка:
    /// сцена прячет меш и играет эффекты ПО ЗАПИСИ, как `sub_4368E0` прячет ви-узел
    /// именно найденной сущности — дубликат того же имени (в корпусе есть: `edoor`×2
    /// на h_house, `light03`×2 на china_town) остаётся стоять.
    pub fn smash(&mut self, name: &str) -> Option<usize> {
        if self.is_destroyed(name) {
            return None;
        }
        let index = self.objects.iter().position(|object| {
            object.name.eq_ignore_ascii_case(name) && object.is_destructible()
        })?;
        self.mark_destroyed(name);
        Some(index)
    }

    /// ⭐ Сцена спасения Томаса — script-ветка `destruct(X)`: радиус-0 дескриптор
    /// `PoL::DestructAct` (`0x630D10` → `ExpMan` слот 6). Сверка по кэшу декомпиляции
    /// (`~/.cache/kdr-recon/kdgame/code/00430BD0_sub_430BD0.c`): ветка
    /// `*(float *)(a3 + 24) <= 0.0` снимает с цели ВСЁ сравнение с прочностью — площадной
    /// скан, дистанцию до корпуса и «сила ниже доставленного урона» не выполняются вовсе;
    /// в общем хвосте фазы 2 у цели остаются только гейты `+236` (меш на месте),
    /// `+400 == 0` (ещё цел) и `+401 != 0`.
    ///
    /// ⛔ **Почему у порта script-ветка не спрашивает прочность вовсе.** Байт `+401` у
    /// порта отвечает [`LevelObject::is_destructible`] — и запись без `hitpoints`/`crushtype`
    /// его не проходит. Но живая цель глагола именно такая: `depot01a` на freezone
    /// (`freezone.mllev` — решётчатая дверь `usekey=picklock`, НИ `crushtype`, НИ
    /// `hitpoints`), и `destruct(depot01a)` стоит в `moru_win_act` (`__sys.act:131`) как
    /// единственный способ выпустить Томаса из-за решётки. Кампания обязана работать на
    /// своих данных — значит, script-разрушение читает только одноразовость `+400`.
    /// (Строгая семантика `+401` для дверей конспектом KDR-145/146 не закрывается: если
    /// бы она отказывала depot01a у оригинала, сцена была бы сломана и там.)
    ///
    /// Взрыв и пуля ходят прежним [`Self::smash`] — их hp-контракт не тронут.
    /// Возврат — ИНДЕКС разрушенной записи, `None` — имени нет или уже разрушено.
    pub fn smash_unconditionally(&mut self, name: &str) -> Option<usize> {
        if self.is_destroyed(name) {
            return None;
        }
        let index = self
            .objects
            .iter()
            .position(|object| object.name.eq_ignore_ascii_case(name))?;
        self.mark_destroyed(name);
        Some(index)
    }

    /// Запись по индексу [`Self::smash`] (поэлементная сборка из placements).
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&LevelObject> {
        self.objects.get(index)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }
}

/// `vector3(x,y,z)` → `[x, y, z]`.
fn parse_vector3(value: &str) -> Option<[f32; 3]> {
    let inner = value.trim().strip_prefix("vector3(")?.strip_suffix(')')?;
    let mut parts = inner.split(',');
    let mut vector = [0.0f32; 3];
    for slot in &mut vector {
        *slot = parts.next()?.trim().parse().ok()?;
    }
    parts.next().is_none().then_some(vector)
}

/// Logical path, spelled the way the image spells it (`sub_55E0E0`: `"scripts/pol/sscene_obj.txt"`).
pub const SSCENE_OBJ_PATH: &str = "scripts/pol/sscene_obj.txt";

/// ⭐ **W5d ≙ `scripts/pol/sscene_obj.txt` — whitelist «скриптовый use-объект уровня»**,
/// читатель конструктора `GameFormDetail::ObjectUseManager` (`sub_55E0E0`, ленивый
/// синглтон `0x710C80` через `sub_569380`).
///
/// Роль (разведка, `/tmp/w456recon`): ctor открывает файл, парсит общим читателем
/// таблицов (`sub_406E40`) и по именам колонок `level`/`object` раскладывает ячейки в
/// пары `+76..+91`. Читатель `sub_56CD00` (его зовёт слот исполнения use
/// `sub_567E20`) перебирает записи и отвечает «да» ТОГДА И ТОЛЬКО ТОГДА, когда
/// колонка `object` равна имени используемого объекта, а колонка `level` — имени
/// ТЕКУЩЕГО уровня (точное сравнение строк STL). Членство переключает КОД действия
/// use: `sub_5AE860(актёр, объект, 0xC083)` против дверного/ключевого пути
/// `0x28083`/`0x8083` — «терминальный» use вместо дверного.
///
/// Все 13 шипных пар — объекты, чьи `on_use`-триггеры кампании запускают катсцены
/// (`sscene`): консоли `pc01`–`pc03` и супер-двери на `aqua`, `console_02` на
/// `m_ship`, `du` на `battlemasters_factory` и т.д. Use-тракт порта (KDR-85) сам по
/// себе этот файл НЕ читает: сигнал `on_use` в оригинале шёл своей шиной, а код
/// действия `0xC083` — слой анимации актёра, которого у порта нет; читатель здесь —
/// чтобы данные были прочитаны и закреплены корпусом, а не выдумана проводка.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptUseObjects {
    pairs: Vec<(String, String)>,
}

impl ScriptUseObjects {
    /// Parse the two-column file. The first record is the header (`level`/`object`);
    /// every record after it is one (level, object) pair. Empty cells drop the pair —
    /// the original's cell views stay default-constructed and never match.
    ///
    /// # Errors
    /// Whatever [`super::table::split_records`] rejects.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<ScriptUseObjects, super::table::TableError> {
        let pairs = super::table::split_records(name, bytes)?
            .into_iter()
            .skip(1)
            .filter_map(|mut fields| {
                if fields.len() < 2 {
                    return None;
                }
                let object = fields.swap_remove(1);
                let level = fields.swap_remove(0);
                (!level.is_empty() && !object.is_empty()).then_some((level, object))
            })
            .collect();
        Ok(ScriptUseObjects { pairs })
    }

    /// `sub_56CD00`: does THIS level's use of THIS object go by the scripted path?
    /// Both comparisons are exact — the original compares `std::string` equality.
    #[must_use]
    pub fn is_scripted_use(&self, level: &str, object: &str) -> bool {
        self.pairs
            .iter()
            .any(|(row_level, row_object)| row_level == level && row_object == object)
    }

    /// The shipped pairs, in file order — diagnostic and corpus seam.
    #[must_use]
    pub fn pairs(&self) -> &[(String, String)] {
        &self.pairs
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(properties: &[(&str, &str)]) -> ObjectPlacement {
        ObjectPlacement {
            path: "root/general/floors/floor1/object/Test".to_owned(),
            shared_mesh_index: 0,
            world: Matrix3([
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ]),
            anim: Default::default(),
            properties: properties
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
        }
    }

    #[test]
    fn reads_a_shipped_door() {
        let object = LevelObject::from_placement(&placement(&[
            ("Name", "Door4"),
            ("box_size", "vector3(0.0641863,1.29947,2.04988)"),
            ("crushtype", "metal"),
            ("floor", "1"),
            ("hitpoints", "99"),
            ("use", "uo_maindoor"),
            (
                "sounds",
                "none;doors\\wood_door_03;doors\\wood_door_03;none;none",
            ),
            ("name", "Mesh_DynamicObj1_hhb1door_1shad_1"),
        ]));
        // Lower-cased so it matches the `.grid` side without a second normalisation step.
        assert_eq!(object.name, "door4");
        assert_eq!(object.floor, Some(1));
        assert_eq!(object.crush_type, CrushType::Metal);
        assert_eq!(object.hitpoints, Some(99));
        assert_eq!(object.use_label.as_deref(), Some("uo_maindoor"));
        assert_eq!(object.sounds[1], "doors\\wood_door_03");
        assert_eq!(object.sounds[4], "none");
        assert!(object.is_usable() && object.is_destructible());
        assert_eq!(object.box_size, Some([0.064_186_3, 1.299_47, 2.049_88]));
    }

    /// ⭐ Баг владельца #7 (2026-09-24): размещение — ДВЕРЬ, а не мебель. Все четыре
    /// записи — дословно из корпуса: `edoor` h_house (обе руки), `door01` command
    /// (меш, без use), `Door_08` suburbia (меш, без use); бак и шкаф дверью не
    /// отвечают — их расширение запечатывает как раньше.
    #[test]
    fn is_door_answers_for_the_corpuss_own_doors_and_furniture() {
        let edoor = LevelObject::from_placement(&placement(&[
            ("Name", "edoor"),
            ("use", "uo_maindoor"),
            ("name", "Mesh_DynamicObj43_hhb1door_1shad_1"),
        ]));
        assert!(edoor.is_door(), "use uo_maindoor + дверной меш");
        let door01 = LevelObject::from_placement(&placement(&[
            ("Name", "door01"),
            ("name", "Mesh_DynamicObj9_comdoor1shad_2"),
        ]));
        assert!(
            door01.is_door(),
            "декоративная дверь без use — меш comdoor1"
        );
        let door_08 = LevelObject::from_placement(&placement(&[
            ("Name", "Door_08"),
            ("name", "Mesh_DynamicObj39_sh1door_2shad_1"),
        ]));
        assert!(
            door_08.is_door(),
            "имя в нижнем регистре и меш регистронезависимо"
        );
        let bin = LevelObject::from_placement(&placement(&[
            ("Name", "garbcontainersmall04"),
            ("use", "uo_trash"),
            ("name", "Mesh_DynamicObj26_garbage_container_1shad_1"),
        ]));
        assert!(!bin.is_door(), "мусорный бак — мебель, запечатывается");
        let wardrobe = LevelObject::from_placement(&placement(&[
            ("Name", "htcase08"),
            ("use", "uo_wardrobe"),
            ("name", "Mesh_DynamicObj51_locker_1shad_2"),
        ]));
        assert!(!wardrobe.is_door(), "шкаф — мебель");
        let gate = LevelObject::from_placement(&placement(&[
            ("Name", "grille_02"),
            ("use", "uo_autogate"),
            ("name", "Mesh_DynamicObj70_grille_1shad_1"),
        ]));
        assert!(gate.is_door(), "ворота — тоже проход");
    }

    #[test]
    fn crashtype_is_an_accepted_spelling_not_a_typo() {
        // sub_42B440 tests `crushtype` and `crashtype` in one condition.
        let object = LevelObject::from_placement(&placement(&[("crashtype", "glass")]));
        assert_eq!(object.crush_type, CrushType::Glass);
    }

    #[test]
    fn the_shipped_typos_are_ignored_exactly_as_the_engine_ignores_them() {
        let object = LevelObject::from_placement(&placement(&[
            ("hitponts", "800"),
            ("storagg", "items(army_box_4), weight(100)"),
            ("tranparent", "yes"),
        ]));
        assert_eq!(object.hitpoints, None);
        assert!(object.storage.is_none());
        assert!(!object.transparent);
        assert!(!object.is_container());
    }

    #[test]
    fn a_container_carries_its_set_and_capacity() {
        let object = LevelObject::from_placement(&placement(&[
            ("Name", "chest"),
            ("storage", "items(army_box_2),weight(90)"),
        ]));
        let storage = object.storage.as_ref().expect("storage");
        assert_eq!(storage.items, "army_box_2");
        assert_eq!(storage.weight, 90);
        assert!(object.is_container());
        // A container is not automatically usable: that takes a `use` caption.
        assert!(!object.is_usable());
    }

    #[test]
    fn a_containers_threshold_comes_from_its_storage_wisdom() {
        // ⭐ KDR-76 (а) — china_town `Safe_06` дословно: use=uo_safe,
        // storage=wisdom(20), items(penta2_normal), weight(100), experience(100).
        let object = LevelObject::from_placement(&placement(&[
            ("Name", "Safe_06"),
            ("use", "uo_safe"),
            (
                "storage",
                "wisdom(20), items(penta2_normal), weight(100), experience(100)",
            ),
        ]));
        assert_eq!(object.use_wisdom, 20);
        assert_eq!(object.crush_type, CrushType::None);
    }

    #[test]
    fn an_authored_usewisdom_still_wins_over_storage() {
        // Ключа `usewisdom` вместе со `storage` в корпусе нет, но оба писателя пишут
        // одно поле +0xb0, и последний прочитанный побеждает; порядок итерации свойств
        // ключ/значение держит «usewisdom позже storage» за автором карты.
        let object = LevelObject::from_placement(&placement(&[
            ("storage", "wisdom(20), items(money7)"),
            ("use", "uo_automat"),
            ("usewisdom", "90"),
        ]));
        assert_eq!(object.use_wisdom, 90);
    }

    #[test]
    fn a_keyed_container_without_threshold_is_still_key_only() {
        // Подъём до 150 стоит в хвосте ReadVars, ПОСЛЕ разбора storage, -- значит,
        // действует и на порог, взятый из storage.
        let object = LevelObject::from_placement(&placement(&[
            ("Name", "box"),
            ("use", "uo_storagebox"),
            ("usekey", "picklock"),
            ("storage", "wisdom(0), items(army_box_1), weight(30)"),
        ]));
        assert_eq!(object.use_wisdom, KEY_ONLY_WISDOM);
    }

    #[test]
    fn take_container_consumes_the_storage_once() {
        let mut objects = LevelObjects {
            objects: vec![LevelObject::from_placement(&placement(&[
                ("Name", "BMachine"),
                ("use", "uo_old_bank"),
                (
                    "storage",
                    "wisdom(60), items(money1000),weight(0), experience(100)",
                ),
            ]))],
            ..Default::default()
        };
        assert_eq!(
            objects.take_container("bmachine"),
            Some(("money1000".to_owned(), 100)),
            "первое вскрытие отдаёт набор и опыт"
        );
        assert_eq!(
            objects.take_container("bmachine"),
            None,
            "повторное -- хранилище уже пусто"
        );
    }

    #[test]
    fn a_locked_object_names_its_key_and_hack_threshold() {
        let object = LevelObject::from_placement(&placement(&[
            ("use", "uo_lockdoor"),
            ("usekey", "old_key"),
            ("usewisdom", "90"),
        ]));
        assert_eq!(object.use_key.as_deref(), Some("old_key"));
        assert_eq!(object.use_wisdom, 90);
    }

    #[test]
    fn an_indestructible_object_is_not_destructible_even_with_hitpoints() {
        let object =
            LevelObject::from_placement(&placement(&[("crushtype", "no"), ("hitpoints", "800")]));
        assert!(!object.is_destructible());
    }

    #[test]
    fn objects_with_the_same_name_are_all_reachable() {
        // h_house places two doors called `edoor`.
        let objects = LevelObjects {
            objects: vec![
                LevelObject::from_placement(&placement(&[("Name", "EDoor"), ("floor", "1")])),
                LevelObject::from_placement(&placement(&[("Name", "edoor"), ("floor", "2")])),
            ],
            ..Default::default()
        };
        let floors: Vec<Option<u32>> = objects
            .by_name("edoor")
            .map(|object| object.floor)
            .collect();
        assert_eq!(floors, [Some(1), Some(2)]);
    }

    #[test]
    fn a_malformed_box_size_reads_as_absent() {
        let object = LevelObject::from_placement(&placement(&[("box_size", "vector3(1,2)")]));
        assert_eq!(object.box_size, None);
    }

    /// ⭐ KDR-145: разрушение одноразово — гейт `byte(+400)` оригинала.
    #[test]
    fn destruction_is_once_only() {
        let mut objects = LevelObjects {
            objects: vec![LevelObject::from_placement(&placement(&[
                ("Name", "cartonbox_05"),
                ("box_size", "vector3(0.6,1.4,0.95)"),
                ("crushtype", "wood"),
                ("hitpoints", "30"),
            ]))],
            ..Default::default()
        };
        assert!(!objects.is_destroyed("cartonbox_05"));
        assert!(
            objects.smash("cartonbox_05").is_some(),
            "первое разрушение находит запись"
        );
        assert!(
            objects.is_destroyed("CARTONBOX_05"),
            "имя регистронезависимо"
        );
        // Повторное -- ничего: +400 уже взведён (sub_4368E0 refuses).
        assert!(objects.smash("cartonbox_05").is_none());
        assert!(!objects.mark_destroyed("cartonbox_05"), "флаг уже стоял");
    }

    /// `is_destroyed` отвечает по первой записи имени -- как `by_name`, -- даже когда
    /// записей несколько (h_house ставит две двери `edoor`).
    #[test]
    fn is_destroyed_follows_the_first_record_of_the_name() {
        let mut objects = LevelObjects {
            objects: vec![
                LevelObject::from_placement(&placement(&[
                    ("Name", "edoor"),
                    ("floor", "1"),
                    ("crushtype", "metal"),
                    ("hitpoints", "40"),
                ])),
                LevelObject::from_placement(&placement(&[("Name", "edoor"), ("floor", "2")])),
            ],
            ..Default::default()
        };
        assert!(!objects.is_destroyed("edoor"));
        objects.mark_destroyed("edoor");
        // Имя, а не запись: обе записи теперь за одним флагом.
        assert!(objects.is_destroyed("edoor"));
        assert!(!objects.is_destroyed("other"));
    }

    /// Неразрушаемая запись (`crushtype no` / без hitpoints) фильтром фазы 2 не проходит,
    /// и имя остаётся чистым.
    #[test]
    fn an_indestructible_record_is_never_smashed() {
        let mut objects = LevelObjects {
            objects: vec![
                LevelObject::from_placement(&placement(&[
                    ("Name", "wall"),
                    ("crushtype", "no"),
                    ("hitpoints", "800"),
                ])),
                LevelObject::from_placement(&placement(&[("Name", "bare")])),
            ],
            ..Default::default()
        };
        assert!(
            objects.smash("wall").is_none(),
            "crushtype no -- не ломается"
        );
        assert!(
            objects.smash("bare").is_none(),
            "без hitpoints -- не ломается"
        );
        assert!(!objects.is_destroyed("wall"));
        assert!(!objects.is_destroyed("bare"));
    }

    /// ⭐ Волна 4: порог терминала читается из database wisdom(N) (тот же байт +0xb0,
    /// что у storage), и take_database потребляет спеку одноразово.
    #[test]
    fn a_terminals_threshold_comes_from_its_database_and_is_consumed_once() {
        // freezone EmergencyBox_01 дословно.
        let mut objects = LevelObjects {
            objects: vec![LevelObject::from_placement(&placement(&[
                ("Name", "EmergencyBox_01"),
                ("use", "uo_console"),
                ("database", "wisdom(50), items(database_01), experience(50)"),
                ("hitpoints", "30"),
                ("crushtype", "metal"),
            ]))],
            ..Default::default()
        };
        let object = &objects.objects[0];
        assert_eq!(object.use_wisdom, 50, "порог — wisdom(N) database-спеки");
        assert_eq!(
            objects.take_database("emergencybox_01"),
            Some(("database_01".to_owned(), 50)),
            "первое вскрытие отдаёт набор и опыт"
        );
        assert_eq!(
            objects.take_database("emergencybox_01"),
            None,
            "повторное -- спека уже потреблена"
        );
    }

    /// Габарит из `box_size` + переноса матрицы: полный размер пополам вокруг переноса,
    /// знак компонент не влияет (`burdock` china_town несёт отрицательный x).
    #[test]
    fn the_box_aabb_halves_the_authored_size_around_the_placement_translation() {
        let mut object = LevelObject::from_placement(&placement(&[
            ("Name", "box"),
            ("box_size", "vector3(2, -4, 1)"),
        ]));
        let (low, high) = object.box_aabb().expect("box_size есть");
        assert_eq!(low, [-1.0, -2.0, -0.5]);
        assert_eq!(high, [1.0, 2.0, 0.5]);
        assert_eq!(object.box_centre(), Some([0.0, 0.0, 0.0]));
        // Без box_size геометрии нет -- и центра нет.
        object.box_size = None;
        assert_eq!(object.box_aabb(), None);
        assert_eq!(object.box_centre(), None);
    }

    // -----------------------------------------------------------------------
    // W5d: sscene_obj.txt — whitelist «скриптовый use-объект уровня»
    // -----------------------------------------------------------------------

    /// ⭐ W5d: строки читаются парами (level, object), заголовок пропускается,
    /// совпадение — ТОЧНОЕ по обеим колонкам, как сравнение строк `sub_56CD00`.
    #[test]
    fn sscene_obj_pairs_match_exactly_on_both_columns() {
        let bytes = crate::logic::table::encode_cp1251(
            "level\tobject\r\naqua\tpc01\r\nm_ship\tconsole_02\r\n",
        );
        let objects = ScriptUseObjects::parse("sscene_obj.txt", &bytes).expect("parse");
        assert_eq!(objects.len(), 2);
        assert!(objects.is_scripted_use("aqua", "pc01"));
        assert!(objects.is_scripted_use("m_ship", "console_02"));
        // Чужой уровень при том же объекте -- НЕТ.
        assert!(!objects.is_scripted_use("m_ship", "pc01"));
        // Чужой объект при том же уровне -- НЕТ.
        assert!(!objects.is_scripted_use("aqua", "console_02"));
        // Заголовок -- не пара.
        assert!(!objects.is_scripted_use("level", "object"));
    }

    /// ⭐ W5d: корпус-гейт на шипнутый файл -- 13 пар, и среди них ровно те связки,
    /// чьи `on_use`-триггеры кампании запускают катсцены (`aqua` pc01--pc03 и
    /// супер-двери, `m_ship` console_02, `battlemasters_factory` du).
    #[test]
    fn the_shipped_sscene_obj_carries_the_cutscene_use_pairs() {
        let Ok(game_dir) = std::env::var("KDR_GAME_DIR") else {
            eprintln!("KDR_GAME_DIR не задан -- корпус-гейт sscene_obj пропущен");
            return;
        };
        let Some(bytes) = crate::shell::Assets::new(std::path::PathBuf::from(game_dir))
            .read_bytes("scripts/pol/sscene_obj.txt")
        else {
            eprintln!("scripts/pol/sscene_obj.txt нет в VFS -- корпус-гейт sscene_obj пропущен");
            return;
        };
        let objects = ScriptUseObjects::parse("sscene_obj.txt", &bytes).expect("шипнутый файл");
        assert_eq!(objects.len(), 13, "13 пар уровень→объект, как в спеке");
        for (level, object) in [
            ("aqua", "pc01"),
            ("aqua", "pc02"),
            ("aqua", "pc03"),
            ("aqua", "super_door_d"),
            ("aqua", "super_door_e"),
            ("aqua", "main_console"),
            ("m_ship", "console_02"),
            ("battlemasters_factory", "du"),
            ("pd_5floor", "video_console"),
            ("delichi_2", "central_terminal"),
            ("delichi_l1", "console_04"),
            ("suburb_1", "inner_door_17"),
        ] {
            assert!(
                objects.is_scripted_use(level, object),
                "шип несёт пару {level}->{object}"
            );
        }
        assert!(!objects.is_scripted_use("aqua", "du"));
    }
}
