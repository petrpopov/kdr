//! Doors and lifts: the hex edges a usable object rewrites when it opens or shuts, driven by a blast
//! and by the player's use command.
//!
//! Settled by disassembly:
//!
//! * `sub_437170` (`0x437170`) is the only function that writes a hex's six stored edge costs: `0` when
//!   opening, `100` when shutting, on the hex's own edge and the neighbour's return edge `(d + 3) % 6`;
//!   with no neighbour cell it writes `100` on its own edge even on the open path (`0x437275`);
//! * `sub_4370A0` (`0x4370A0`) is the per-object wrapper, calling `sub_437170` twice with opposite
//!   flags on two cell registries keyed by the same object name;
//! * the entity constructor `sub_436100` (`0x436100`, tail `0x43623B`–`0x43626F`) runs that wrapper
//!   on every door at level build, so a shut door's edges come from the constructor, not the `.grid`
//!   ([`Doors::seal_all`]);
//! * `sub_4368E0` (`Entity::ForceOpen`) has one caller, `sub_430BD0` (explosion damage): a blast near
//!   a door blows it open.
//!
//! The second trigger, the player's click, is [`Doors::toggle`]. Hex-Rays prints the owner's property
//! pointer both as `+ 392)` and `*(this + 98)`; only the second form shows `sub_4370F0`
//! (`Entity::Toggle`), `sub_4367F0` (`SetOpen`), `sub_436BC0` (`IsUsableAndClosed`) and
//! `sub_436990` (`HasProperty`), so grepping the first form finds no callers of the toggle.
//!
//! ```text
//! ObjectUseManager slot 2 (sub_567E20)   the click; default branch, flags 0x28083
//!   sub_5AE860 -> UseActivity (sub_5BB190), bit 1
//!     UseActivity::Update (sub_5BB470)   0x5BB4CA: call 0x5242D0
//!       sub_5242D0                       "use by name", argument = GAME TIME (dword_70D960)
//!         sub_433870 -> sub_433890 -> sub_42D340   name -> first matching entity
//!           sub_4370F0  Entity::Toggle   [ecx+0x188] = property, [eax+0xC] = slot 3
//!             sub_426740  DoorProperty::Toggle   flips its own bool +8
//!               sub_4370A0 -> sub_437170          the SAME six edge costs, 0 / 100
//! ```
//!
//! There is no second passability channel: `Entity::ForceOpen` (`0x4368E0`) writes only those edges
//! plus the persistent byte `+400` ("has been forced"), read by serialisation and the lift-floor gate
//! `sub_4372B0`.
//!
//! Not reproduced (see [`crate::logic::doors::LIMITS`]):
//!
//! * the per-use side effects of `usekey`/`usewisdom`: `sub_566F50` is reproduced by [`use_permission`]
//!   (with [`crate::logic::objects::KEY_ONLY_WISDOM`]), but the `gf_key_used`/`open_success`/
//!   `gf_need_key`/`gf_no_wisdom`/`open_fail` lines go to the log (no HUD), and sound events
//!   `0x30`/`0x31` plus the key's use sound are not played;
//! * the guard on the open path of `sub_437170` (`sub_43A950(cell) == 0 && cell.room != neighbour
//!   .room` skips the write): the parsed `.grid` has no room id. The shut path has no guard and is exact.
//!
//! The second cell registry (`dword_70FC4C+56`, driven by `sub_4370A0` in antiphase) is empty on shipped content: `sub_532750` fills it on
//! `prop+16 != 0 && prop+32 != 0`, and `prop+32` ([`super::grid::HexProperty::maneuver_dynamic_maneuverability`])
//! is zero in all 31 shipped grids (`tests/logic_grid.rs`), so driving only the first is exact.
//!
//! `sub_532750` (decompiled in the recon cache as `00532750_sub_532750.c`) and the widened admission: `+16` and `+32` of a property block are the two
//! `DynamicManeurability` bytes (read via `istream >>`, stored as `v != 0` at `0x533F..`); registry A
//! is `byte(+16) != 0 && byte(+32) == 0`, B is both nonzero, C (`+17`, `DynHeight`) keys on
//! `HeightObjName` at `+36`. Unflagged blocks with a non-empty `ManObjName` (`GarbageSack01`,
//! `CartonBox_08`, `TechBox_04`/`WoodBox_07` in Freezone) are admitted nowhere by the original, and the
//! file leaves them walkable: a hole in the DATA, not the engine. ОТСТУПЛЕНИЕ: the scene builds the
//! registry with the widened rule [`DoorCells::from_grid_admitting_excluding`] (name in placements,
//! not a lift, footprint <= [`WIDENED_MAX_CELLS`], not a door name); [`Self::from_grid`] stays the
//! exact original rule.

use super::grid::{Grid, EDGES};
use super::hex;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

/// Edge cost `sub_437170` writes for an open edge.
pub const OPEN_COST: i32 = 0;

/// Edge cost for a shut edge; above [`hex::MOVE_BLOCK_THRESHOLD`], so a shut door is a wall to the pathfinder.
pub const SHUT_COST: i32 = 100;

/// Хвост возврата `DoorProperty::Toggle`/`SetOpen`: «пять кадров запаса» после того, как все детали
/// доехали. `0x4267DB addss xmm0, [0x6833c0]` в `sub_426740` (тот же шаг в `sub_426670`) [ДИЗ];
/// по `0x6833C0` лежит `cd cc 4c 3e` = `0.2` [ДАН]. Дедлайн = `t + max(длительность_детали × |Δфазы|) + 0.2`
pub const MOVE_TAIL_SECONDS: f32 = 0.2;

/// Потолок «следа имени» для расширенного допуска ([`DoorCells::from_grid_admitting`]): сколько
/// нефлагированных гексов одного `ManObjName` на карте ещё считается мебелью. По корпусу мебель
/// укладывается в 16 (`WoodBox_04` Freezone 9, `TechBox_02` 16), а «кисти»/мусорные блоки уходят далеко
/// за неё (`lampstolb27` 72, `weaponbox_01` 380, `msglass_8` 4051).
pub const WIDENED_MAX_CELLS: usize = 16;

/// Неразобранные части механизма дверей; на них ссылается doc модуля.
pub const LIMITS: &[&str] = &[
    "the gate's messages and sounds: use_permission decides exactly as sub_566F50 does, but its \
     five str_res lines go to the log (no HUD before M8) and events 0x30/0x31 are not played",
    "when the 'already used' set is written: the original's writer is sub_56FE80 and its single \
     caller is sub_57A960 (the CLICK open path, [ДИЗ xref 2026-09-07]) -- script and blast doors \
     are not remembered by the original's levels.dat at all, and the port's session memory \
     (logic::door_memory) matches since KDR-132: script open() no longer writes it (the earlier \
     NAMED divergence, audit 2026-09-10 §9), blast never did",
    "the door's VISUAL half is fed but not yet drawn: KDR-97 tracks the phase (Door::phase_at, \
     sub_427EE0's linear advance) and the per-part key tracks are stored whole \
     (ObjectPlacement::anim, sampled by level::keyanim), and the scene pushes the sampled part \
     matrix into the frame through GpuLevel::set_draw_model_override; what is NOT reproduced is \
     the mid-move RESTART the way the original freezes it (a forced door's in-flight move is \
     never advanced: 0x43712D gates UpdateAnims before the loop, the port simply stops pushing \
     and leaves the load-time closed matrix)",
    "phase_at covers only the a-to-b advance doors use: sub_427EE0's loop bit (+80 & 1, fmod \
     with start rebasing) and sub_426BD0's t==0 instant snap are not reproduced -- neither \
     occurs on any door track of the shipped corpus (two angular keys at most)",
    "Entity::SetOpen (slot 4) as a SAVE channel is reproduced per-session since KDR-115: \
     logic::door_memory keeps {door -> open} across level re-entries (the levels.dat loop is \
     sub_57A810/sub_524280) and replays it through set_open after seal_all; what is still absent \
     is the DISK half -- no saves exist in this port at all",
    "the open-path room-id guard in sub_437170 (the parsed .grid has no room id)",
    "the per-object 'a blast may not break this' bit (+401, from object data byte +24 & 0x80)",
];

/// Клетки каждого проходо-блокирующего объекта: замена реестра `dword_70FC4C+44`, который
/// `sub_532750` (`0x532750`) строит при загрузке, с поиском по имени владельца, как `sub_4370A0`; имена в нижнем регистре, как у `sub_532750`.
///
/// Не реестр дверей, несмотря на имя: оригинал берёт блок свойств при `prop+16 != 0 && prop+32 == 0`
/// (первый `DynamicManeuverability`, [`HexProperty::height_dynamic_maneuverability`], взведён, второй,
/// `maneuver_dynamic_maneuverability`, нет). Флаг значит «проходимость этих гексов динамическая»;
/// редакторы ставят его и на разрушаемую мебель (`h_house`: `trash01`–`03`, `cartonbox_01`–`10`,
/// `sofa02`–`04` рядом с `door4`, `door05`), и движок обращается с ними как с дверью: запечатывает при
/// сборке уровня, взрыв освобождает.
///
/// Данные (31 сетка, 6256 блоков): первый флаг = 1 у 1944 блоков, второй = 0 у всех, так что на деле
/// решает один первый флаг; второе условие оставлено, потому что его проверяет `sub_532750`.
/// Без проверки флага в реестр попали бы лифты (`ManObjName:Lift`, `lift1`, `Police_Lift`, `radarlift`)
/// и вся именованная статика: без фильтра 2161 имя на 34033 гекса, по правилу оригинала 1797 на 7251.
///
/// Одно имя часто стоит на блоках обоих видов (788 случаев): флагированные гексы — проём объекта,
/// нефлагированные — статичный след, остающийся стеной (`Door4` на `h_house`: блок 1 флагирован, 44 и 45 нет).
///
/// [`HexProperty::height_dynamic_maneuverability`]: super::grid::HexProperty::height_dynamic_maneuverability
#[derive(Debug, Clone, Default)]
pub struct DoorCells {
    cells: BTreeMap<String, Vec<(usize, usize)>>,
}

impl DoorCells {
    /// Суженный (оригинальный) допуск: только `height_dynamic_maneuverability != 0 &&
    /// maneuver_dynamic_maneuverability == 0` ([`sub_532750`]). Сцена живёт расширенным правилом
    /// [`Self::from_grid_admitting_excluding`].
    #[must_use]
    pub fn from_grid(grid: &Grid) -> Self {
        let mut cells: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        for y in 0..grid.height {
            for x in 0..grid.width {
                let Some(name) = grid
                    .hex(x, y)
                    .and_then(|hex| grid.property_of(hex))
                    .filter(|property| {
                        property.height_dynamic_maneuverability != 0
                            && property.maneuver_dynamic_maneuverability == 0
                    })
                    .map(|property| property.maneuver_object_name.as_str())
                    .filter(|name| !name.is_empty())
                else {
                    continue;
                };
                cells.entry(name.to_owned()).or_default().push((x, y));
            }
        }
        DoorCells { cells }
    }

    /// То же, что [`Self::from_grid_admitting_excluding`] с пустым множеством дверей (для замеров и тестов).
    #[must_use]
    pub fn from_grid_admitting(grid: &Grid) -> Self {
        Self::from_grid_admitting_excluding(grid, &BTreeSet::new())
    }

    /// Расширенный допуск: нефлагированный блок с непустым `ManObjName` входит в реестр своего имени при условиях:
    ///
    /// 1. блок не лифтовый (`DynHeight:0`, пустой `HeightObjName`);
    /// 2. след имени на карте не больше [`WIDENED_MAX_CELLS`] гексов (отсекает «кисти» редактора:
    ///    `h_house` `MSGlass_8` на 4051 гекс, `club_out` `boardglass_19` на 1460);
    /// 3. пустой `RegionName`: клетки зон спавна живут как у оригинала, иначе запечатка мебели в зоне
    ///    двигает рассадку тел (h_house: контейнер у зоны `player`);
    /// 4. имя не «двойное»: на карте у него нет флагированных блоков (правило `sub_532750`). Иначе
    ///    запечатка давила живые проходы: china_town, подход 4938→4936 идёт по следам
    ///    `weaponcase_07`/`09`; h_house `garbcontainersmall04` запирал площадь (вторую дорогу к
    ///    ней, гекс (29,14) `garbagesack01`, запечатка закрывает намеренно), и занятость
    ///    (`sub_52CBC0`) отказывала в подходе. У двойного имени флагированные клетки уже его проём,
    ///    а расширение нужно «чистой» мебели без флага (`GarbageSack01`, `TechBox_04`/`WoodBox_07`);
    /// 5. среди размещений карты нет двери с таким именем ([`crate::logic::objects::LevelObject::is_door`]).
    ///    Реестр `sub_532750` берёт только флаг [ДИЗ], и клетки этих дверей файл оставляет открытыми [ДАН]
    ///    (`edoor` h_house (25,28)/(26,28), `door01` command (13,22)); запечатка проёма без ключа в данных
    ///    ломает проход (`edoor` h_house — вход в жилой дом, `door01`/`doorlast` command, `Door_08`
    ///    suburbia, `Door_Device03` sewer). Снимает 5 имён / 16 клеток корпуса. Флагированные двери
    ///    (door4, doorlux, griddoor …) идут первой рукой и не затронуты.
    ///
    /// Фильтр «имя стоит в расстановках карты» не используется: `GarbageSack01` (h_house) и `WoodBox_07`
    /// (Freezone) в `.mllev` не размещены вовсе, а «кисти» отсекает потолок (2).
    ///
    /// ОТСТУПЛЕНИЕ: оригинал нефлагированные блоки не принимает нигде, и файл оставляет их проходимыми
    /// («сквозь помойные баки», «Лорис сквозь коробки») — дыра данных. Порт затыкает её при загрузке
    /// ([`Doors::seal_all`]) и снимает запечатку при использовании/разрушении ([`Doors::force_open`]/[`Doors::toggle`]).
    #[must_use]
    pub fn from_grid_admitting_excluding(grid: &Grid, door_placements: &BTreeSet<String>) -> Self {
        let mut cells: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        // Счётчики следа: нефлагированные блоки и флагированные клетки по именам (для условия 4).
        let mut unflagged_per_name: BTreeMap<&str, usize> = BTreeMap::new();
        let mut flagged_per_name: BTreeMap<&str, usize> = BTreeMap::new();
        for y in 0..grid.height {
            for x in 0..grid.width {
                let Some(property) = grid.hex(x, y).and_then(|hex| grid.property_of(hex)) else {
                    continue;
                };
                let name = property.maneuver_object_name.as_str();
                if name.is_empty()
                    || property.dynamic_height
                    || !property.height_object_name.is_empty()
                    || !property.region_name.is_empty()
                {
                    continue;
                }
                if property.height_dynamic_maneuverability != 0
                    && property.maneuver_dynamic_maneuverability == 0
                {
                    *flagged_per_name.entry(name).or_default() += 1;
                } else if property.height_dynamic_maneuverability == 0
                    && property.maneuver_dynamic_maneuverability == 0
                {
                    *unflagged_per_name.entry(name).or_default() += 1;
                }
            }
        }
        for y in 0..grid.height {
            for x in 0..grid.width {
                let Some(name) = grid
                    .hex(x, y)
                    .and_then(|hex| grid.property_of(hex))
                    .filter(|property| {
                        property.height_dynamic_maneuverability != 0
                            && property.maneuver_dynamic_maneuverability == 0
                    })
                    .map(|property| property.maneuver_object_name.as_str())
                    .filter(|name| !name.is_empty())
                    .or_else(|| {
                        // Условие 4: имя без флагированных клеток; условие 5: имя не дверное.
                        grid.hex(x, y)
                            .and_then(|hex| grid.property_of(hex))
                            .filter(|property| {
                                property.height_dynamic_maneuverability == 0
                                    && property.maneuver_dynamic_maneuverability == 0
                                    && !property.dynamic_height
                                    && property.height_object_name.is_empty()
                                    && property.region_name.is_empty()
                            })
                            .map(|property| property.maneuver_object_name.as_str())
                            .filter(|name| {
                                !name.is_empty()
                                    && !flagged_per_name.contains_key(*name)
                                    && !door_placements.contains(*name)
                                    && unflagged_per_name
                                        .get(*name)
                                        .is_some_and(|&count| count <= WIDENED_MAX_CELLS)
                            })
                    })
                else {
                    continue;
                };
                cells.entry(name.to_owned()).or_default().push((x, y));
            }
        }
        DoorCells { cells }
    }

    #[must_use]
    pub fn cells(&self, name: &str) -> &[(usize, usize)] {
        self.cells
            .get(&name.to_ascii_lowercase())
            .map_or(&[], Vec::as_slice)
    }

    /// Добавить имя-псевдоним на уже существующие клетки реестра ([`Doors::alias_cells`]); пустое
    /// множество или занятое имя — холостой вызов (`false`).
    pub(crate) fn insert_alias(&mut self, name: &str, cells: Vec<(usize, usize)>) -> bool {
        if cells.is_empty() {
            return false;
        }
        let key = name.to_ascii_lowercase();
        if self.cells.contains_key(&key) {
            return false;
        }
        self.cells.insert(key, cells);
        true
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.cells.keys().map(String::as_str)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

/// Переписывает шесть рёбер каждого гекса и встречное ребро соседа: `sub_437170` (`0x437170`).
///
/// ```text
/// v19 = 100; if (open) v19 = 0;
/// *(neighbourBase + 4 * ((dir + 3) % 6) + 20) = v19;
/// *(thisCellEdge) = v19;
/// ```
///
/// Пишутся оба конца, иначе дверь стала бы односторонней стеной. Таблицы соседей оригинала
/// (`dword_703FB0`) совпадают с [`hex::neighbour`].
///
/// Если соседней клетки нет, оригинал пишет `100` на своё ребро безусловно: `else` по `0x437275` —
/// голый `mov dword ptr [edi + esi], 0x64` вне `cmovne`. Ребро, смотрящее за край сетки, остаётся
/// стеной и при открытой двери. Охрану открытого пути (рёбра через границу комнат) см. в doc модуля.
pub fn write_edges(grid: &mut Grid, cells: &[(usize, usize)], open: bool) {
    let cost = if open { OPEN_COST } else { SHUT_COST };
    for &(x, y) in cells {
        let Some(index) = grid.index(x, y) else {
            continue;
        };
        for dir in 0..EDGES {
            let neighbour = hex::neighbour(x, y, dir).and_then(|(nx, ny)| grid.index(nx, ny));
            match neighbour {
                Some(neighbour) => {
                    grid.hexes[neighbour].costs[hex::opposite(dir)] = cost;
                    grid.hexes[index].costs[dir] = cost;
                }
                None => grid.hexes[index].costs[dir] = SHUT_COST,
            }
        }
    }
}

/// Клетки лифта: третий реестр загрузчика (`sub_532750`, блоки с флагом `+17` `DynHeight`, ключ
/// `HeightObjName` на `+36`), параллельный [`DoorCells`]. Правило рёбер своё: сравнение высот
/// ([`write_lift_edges`]), а не 0/100.
///
/// Владелец — `ElevatorProperty` (vtable `0x6836F0`, ctor `sub_437550`, тот же 8-слотовый интерфейс:
/// slot 3 `Toggle` `sub_437920`, слот 6 переопределён `sub_4379C0` → `sub_437A10`, «перестановка
/// клеток между этажами»). Перестановка не разобрана побайтово (SSE-тело), переносится названное
/// владельцем правило: высота клетки становится целевой, ребро соединяет клетки с разницей высот не
/// больше допуска. Лифты есть на 6 картах (`lift1`, `Police_Lift`, `Lift`, `RadarLift`); на `h_house` два
/// блока `lift1`: `DynHeight:1` (платформа) и `DynHeight:0` (шахта).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiftGroup {
    /// `DynHeight:1`: платформа, высота клеток меняется вместе с лифтом.
    pub platform: Vec<(usize, usize)>,
    /// `DynHeight:0` при непустом `HeightObjName`: шахта/этажные блоки, высоту не меняют.
    pub shaft: Vec<(usize, usize)>,
}

/// Реестр лифтов карты: имя (нижний регистр, как ключ [`Doors`]) → [`LiftGroup`].
#[derive(Debug, Clone, Default)]
pub struct LiftCells {
    lifts: BTreeMap<String, LiftGroup>,
}

impl LiftCells {
    /// Собрать из сетки: блок с непустым `height_object_name` входит в группу своего имени, платформа/шахта по `dynamic_height`.
    #[must_use]
    pub fn from_grid(grid: &Grid) -> Self {
        let mut lifts: BTreeMap<String, LiftGroup> = BTreeMap::new();
        for y in 0..grid.height {
            for x in 0..grid.width {
                let Some(name) = grid
                    .hex(x, y)
                    .and_then(|hex| grid.property_of(hex))
                    .filter(|property| !property.height_object_name.is_empty())
                    .map(|property| property.height_object_name.to_ascii_lowercase())
                else {
                    continue;
                };
                let dynamic = grid
                    .hex(x, y)
                    .and_then(|hex| grid.property_of(hex))
                    .is_some_and(|property| property.dynamic_height);
                let group = lifts.entry(name).or_default();
                if dynamic {
                    group.platform.push((x, y));
                } else {
                    group.shaft.push((x, y));
                }
            }
        }
        LiftCells { lifts }
    }

    /// Группа одного лифта.
    #[must_use]
    pub fn group(&self, name: &str) -> Option<&LiftGroup> {
        self.lifts.get(&name.to_ascii_lowercase())
    }

    /// Имена лифтов карты.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.lifts.keys().map(String::as_str)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.lifts.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lifts.is_empty()
    }
}

/// Допуск правила рёбер лифта (`sub_437A10`): соседи с разницей высот не больше этого соединяются проходимым ребром.
pub const LIFT_STEP_TOLERANCE: f32 = 0.6;

/// Переставить клетки платформы на другой этаж, «перестановка клеток между этажами» `sub_437A10`:
/// `центр[2] += дельта`, и всё от высоты клетки (пики, волны пути, спавн) сразу видит новый этаж.
/// Тело на клетке едет вместе с ней, потому что его опора — клетка; меш платформы едет клипом.
pub fn move_lift_cells(grid: &mut Grid, cells: &[(usize, usize)], delta: f32) {
    for &(x, y) in cells {
        if let Some(index) = grid.index(x, y) {
            grid.hexes[index].center[2] += delta;
        }
    }
}

/// Переписать рёбра клеток лифта под текущую высоту (`sub_437A10`): [`OPEN_COST`], когда разница высот
/// не больше [`LIFT_STEP_TOLERANCE`], иначе [`SHUT_COST`]. Запись двусторонняя, как у [`write_edges`]:
/// проход проверяет ребро клетки, с которой уходит ход, и односторонняя запись сделала бы лифт односторонним.
///
/// Высоты не читаются со смещением: клетки к этому моменту обязана переставить [`move_lift_cells`].
pub fn write_lift_edges(grid: &mut Grid, cells: &[(usize, usize)]) {
    for &(x, y) in cells {
        let Some(index) = grid.index(x, y) else {
            continue;
        };
        let floor = grid.hexes[index].center[2];
        for dir in 0..EDGES {
            let cost = match hex::neighbour(x, y, dir).and_then(|(nx, ny)| grid.index(nx, ny)) {
                Some(neighbour) => {
                    let neighbour_floor = grid.hexes[neighbour].center[2];
                    if (floor - neighbour_floor).abs() <= LIFT_STEP_TOLERANCE {
                        OPEN_COST
                    } else {
                        SHUT_COST
                    }
                }
                // Края сетки нет и у лифта: стена, как у [`write_edges`].
                None => SHUT_COST,
            };
            grid.hexes[index].costs[dir] = cost;
            if let Some(neighbour) =
                hex::neighbour(x, y, dir).and_then(|(nx, ny)| grid.index(nx, ny))
            {
                grid.hexes[neighbour].costs[hex::opposite(dir)] = cost;
            }
        }
    }
}

/// Состояние одного используемого объекта: поля владельца `off_6836D4`, которые читает путь двери.
///
/// Без `Eq`: `clip_seconds`/`moving_until` это `f32`.
#[derive(Debug, Clone, PartialEq)]
pub struct Door {
    /// `+8` владельца: ключ, по которому ищутся оба реестра клеток.
    pub name: String,
    /// Собственный `+8` `DoorProperty`: bool, которым отвечает `IsClosed` (`sub_4265E0`).
    pub open: bool,
    /// `+400` владельца: сохраняемый флаг «уже взломан»; `sub_4368E0` по нему не срабатывает дважды, его восстанавливает сейв.
    pub forced: bool,
    /// Длительность клипа двери, секунды: максимум по деталям имени времени последнего ключа дорожки
    /// (`sub_4369A0`); дорожки лежат в записи объекта `.mllev`:
    /// `u32 nTrans; nTrans×{t,xyz}; u32 nAngles; nAngles×{t,quat}` (`Door_02` = 3.3333 с) [ДАН].
    /// Пишет сцена при загрузке; `0.0` — данных нет (едет только [`MOVE_TAIL_SECONDS`]).
    pub clip_seconds: f32,
    /// Игровой момент, до которого дверь «едет»: дедлайн, который оригинал возвращает из
    /// `DoorProperty::Toggle`/`SetOpen` и кладёт в `UseActivity+0x18` (`sub_5BB470`, [ДИЗ 0x5BB4CF]) и в
    /// `PoL::DoorAct+24` (`0x62FFA0`). `0.0` — дверь не двигали; пока часы меньше дедлайна,
    /// [`Doors::moving`] отвечает «едет».
    pub moving_until: f32,
    /// Фаза, с которой стартовало движение: `+2200` оригинала в момент `SetAnim` (`sub_426BD0`). Вместе с
    /// [`Door::target`]/[`Door::move_started`]/[`Door::move_seconds`] делает фазу функцией игрового времени
    /// ([`Door::phase_at`]); оригинал доводит её кадровым `sub_427EE0`.
    pub phase_from: f32,
    /// Целевая фаза `+2204` (`sub_426BD0`): `0.0` закрыто, `1.0` открыто.
    pub target: f32,
    /// Игровой момент старта движения `+2208` (`sub_426BD0`).
    pub move_started: f32,
    /// Сколько фаза едет реальным временем: `|Δфазы| × длительность клипа`
    /// ([ДИЗ `sub_426BD0`: возврат `duration × |target − phase|`]; [ПСК `sub_427EE0`],
    /// подтверждено дизассемблером 0x427F5F..0x427F70: `u = (now − start) / (|Δ|·duration)`).
    pub move_seconds: f32,
}

impl Door {
    /// Фаза `+2200`, какой её доводит `sub_427EE0` ([ПСК], дизассемблер 0x427F5F..0x428019): линейно от
    /// `phase_from` к `target` за `move_seconds` и при `u ≥ 1` защёлкивается в цель. Расхождение меньше
    /// кадра: оригинал отвечает фазой последнего тика, здесь точное значение на `now`.
    #[must_use]
    pub fn phase_at(&self, now: f32) -> f32 {
        if self.move_seconds <= 0.0 || now >= self.move_started + self.move_seconds {
            self.target
        } else {
            let u = (now - self.move_started) / self.move_seconds;
            self.phase_from + u * (self.target - self.phase_from)
        }
    }

    /// `DynObject::SetAnim` (`sub_426BD0`): поставить цель фазы с момента `now`; возврат — сколько ехать,
    /// `|Δ| × клип` (из него `sub_426740` собирает дедлайн `t + … + 0.2`). Клип короче `0.001` — движения
    /// нет (оригинал такой объект вообще перестаёт считать дверью, `sub_4364D0`; порт оставляет хвостовое
    /// окно, фаза в ноль: `else *(this+2200) = 0`); `|Δфазы| ≤ 0.001` — движение не заводится.
    ///
    /// `pub(crate)`: та же арифметика нужна лифту (`ElevatorProperty::Toggle` `sub_437920`), второй копии формулы быть не должно.
    pub(crate) fn start_move(&mut self, target: f32, now: f32) -> f32 {
        let phase = self.phase_at(now);
        let delta = (target - phase).abs();
        let mut ride = 0.0_f32;
        if self.clip_seconds >= 0.001 {
            if delta > 0.001 {
                ride = delta * self.clip_seconds;
                self.phase_from = phase;
                self.target = target;
                self.move_seconds = ride;
                self.move_started = now;
            }
        } else {
            // `sub_426BD0`: дорожки нет — фаза мгновенно в ноль.
            self.phase_from = 0.0;
            self.target = 0.0;
            self.move_seconds = 0.0;
            self.move_started = now;
        }
        self.moving_until = now + ride + MOVE_TAIL_SECONDS;
        ride
    }
}

/// Все двери одного уровня и клетки, которыми они управляют.
///
/// Имя уже содержимого: это все объекты, блокирующие свои гексы (бочки, ящики, мебель наравне с
/// дверьми, см. [`DoorCells`]); тип не переименован, чтобы не трогать лишние файлы.
///
/// Конструктор `sub_436100` (`0x436100`) запечатывает владельца: реестр `+44` получает `closed`,
/// `+56` получает `open`. Порт ведёт только первый (второй пуст на данных игры), все двери стартуют закрытыми.
///
/// Авторские рёбра в `.grid` не «закрытые»: 6398 из 7251 блокированных гексов полностью проходимы
/// во все шесть сторон. Загрузчик читает файл как есть, и только затем конструкторы объектов
/// переписывают свои клетки ([`Doors::seal_all`]); без этого спецназ проходил через закрытую дверь.
#[derive(Debug, Clone, Default)]
pub struct Doors {
    cells: DoorCells,
    doors: BTreeMap<String, Door>,
    /// `std::set<string>` за `sub_57A760` (`dword_710EE8`): имена уже открывавшихся объектов ([`Doors::was_used`]).
    used: BTreeSet<String>,
}

impl Doors {
    #[must_use]
    pub fn from_grid(grid: &Grid) -> Self {
        let cells = DoorCells::from_grid(grid);
        Doors::with_cells(cells)
    }

    /// То же, что [`Self::from_grid_admitting_excluding`] с пустым множеством дверей.
    #[must_use]
    pub fn from_grid_admitting(grid: &Grid) -> Self {
        let cells = DoorCells::from_grid_admitting(grid);
        Doors::with_cells(cells)
    }

    /// С исключением дверей: `door_placements` — имена размещений-дверей карты в нижнем регистре
    /// ([`crate::logic::objects::LevelObject::is_door`]); расширенная рука их не берёт, флагированная не фильтруется.
    #[must_use]
    pub fn from_grid_admitting_excluding(grid: &Grid, door_placements: &BTreeSet<String>) -> Self {
        let cells = DoorCells::from_grid_admitting_excluding(grid, door_placements);
        Doors::with_cells(cells)
    }

    fn with_cells(cells: DoorCells) -> Self {
        let doors = cells
            .names()
            .map(|name| {
                (
                    name.to_owned(),
                    Door {
                        name: name.to_owned(),
                        open: false,
                        forced: false,
                        clip_seconds: 0.0,
                        moving_until: 0.0,
                        phase_from: 0.0,
                        target: 0.0,
                        move_started: 0.0,
                        move_seconds: 0.0,
                    },
                )
            })
            .collect();
        Doors {
            cells,
            doors,
            used: BTreeSet::new(),
        }
    }

    /// Псевдоним имени размещения: реестр оригинала ключуется именем размещения (`sub_532750` сортирует
    /// блок по `ManObjName`, а использование ищет сущность по имени размещения, `sub_42D340`), и у
    /// `depot01a` (`use=uo_backdoor, usekey=picklock`) клетки находятся всегда. Реестр порта собран из
    /// `.grid`-имён (у решётки `ManObjName:griddoor`), поэтому сцена трассирует след каждого `use`-размещения
    /// и регистрирует найденные клетки (пересечённые с уже состоящими в реестре) ещё и под именем размещения.
    ///
    /// Это псевдоним существующих клеток, не новый допуск: они уже запечатаны [`Self::seal_all`].
    /// Имя размещения == grid-имя (`door_02`) — холостой вызов (`false`). Состояние псевдонима рождается
    /// закрытым (`sub_436100`), клип ему даёт `max_clip_seconds` размещения.
    pub fn alias_cells(&mut self, name: &str, cells: &[(usize, usize)]) -> bool {
        if !self.cells.insert_alias(name, cells.to_vec()) {
            return false;
        }
        let key = name.to_ascii_lowercase();
        self.doors.insert(
            key.clone(),
            Door {
                name: key,
                open: false,
                forced: false,
                clip_seconds: 0.0,
                moving_until: 0.0,
                phase_from: 0.0,
                target: 0.0,
                move_started: 0.0,
                move_seconds: 0.0,
            },
        );
        true
    }

    /// Закрывает клетки каждой двери сразу после сборки уровня: хвост конструктора `sub_436100`
    /// (`0x436100`, `0x43623B`–`0x43626F`), который берёт клетки из реестра `dword_70FC4C+44`
    /// (`sub_429C70`, `0x429C70`) и отдаёт `sub_437170` (`0x437170`) с флагом `0`, то есть SHUT.
    ///
    /// Дизассемблер: `push 0; lea ebx, [edi+8]; push ebx; lea ecx, [esi+0x2c]; call 0x429c70; push eax;
    /// push esi; call 0x437170`. Запись безусловная: у пути закрытия `sub_437170` нет охран пути открытия.
    ///
    /// Идёт после загрузки `.grid` и [`super::hex::seal_solid_hexes`] и перезаписывает обе (рёбра двери в
    /// файле не окончательны). Порядок: загрузка → seal → `seal_all` → любой `PassField::compute`.
    /// Уже открытые двери пропускаются, чтобы повторный вызов не закрыл выбитую взрывом.
    ///
    /// Все зарегистрированные объекты, не только «дверные» по имени: оригинал гоняет этот конструктор
    /// для каждого размещения из реестра `+44`, а там бочки, ящики и мебель ([`DoorCells`]); на `h_house`
    /// запечатывается 223 гекса, из них `door4` лишь один.
    pub fn seal_all(&self, grid: &mut Grid) {
        for (name, door) in &self.doors {
            if door.open {
                continue;
            }
            write_edges(grid, self.cells.cells(name), false);
        }
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Door> {
        self.doors.get(&name.to_ascii_lowercase())
    }

    #[must_use]
    pub fn cells(&self) -> &DoorCells {
        &self.cells
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.doors.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.doors.is_empty()
    }
    /// Запомнить за именем наибольшую длительность клипа: деталей у двери несколько (placements с одним
    /// `Name`), оригинал берёт максимум (`sub_426740`: `cmovbe` в цикле). Имена вне реестра игнорируются.
    pub fn max_clip_seconds(&mut self, name: &str, seconds: f32) {
        if let Some(door) = self.doors.get_mut(&name.to_ascii_lowercase()) {
            door.clip_seconds = door.clip_seconds.max(seconds);
        }
    }

    /// «Дверь едет»: часы ещё не дошли до дедлайна; предикат `UseActivity::Update` (`sub_5BB470`):
    /// занят, пока `deadline > game_time`.
    #[must_use]
    pub fn moving(&self, name: &str, now: f32) -> bool {
        self.doors
            .get(&name.to_ascii_lowercase())
            .is_some_and(|door| now < door.moving_until)
    }

    /// `Entity::ForceOpen` (`sub_4368E0`) вместе с `DoorProperty::ForceOpen` (`sub_426660`) и `sub_4370A0`:
    /// ставит bool, открывает клетки, защёлкивает сохраняемый флаг.
    ///
    /// `false` без изменений, если двери нет или `forced` уже взведён (охрана оригинала `byte(base+400) == 0`):
    /// взрыв не открывает ту же дверь заново на каждом задетом теле. Вторую охрану оригинала,
    /// `byte(base+401) != 0` («взрыв может это сломать»), порт не повторяет: источник свойства не найден
    /// ([`LIMITS`]), открываются все достигнутые двери.
    ///
    /// Окно движения взрыв не заводит, и это оригинал: `Entity::UpdateAnims` пропускает форсированную дверь
    /// целиком ([ДИЗ 0x43712D: `cmp byte ptr [ebx+0x190], 0; jne`, гейт `+400` стоит до цикла]),
    /// `moving_until` не трогается.
    pub fn force_open(&mut self, name: &str, grid: &mut Grid) -> bool {
        let key = name.to_ascii_lowercase();
        let Some(door) = self.doors.get_mut(&key) else {
            return false;
        };
        if door.forced {
            return false;
        }
        door.open = true;
        door.forced = true;
        write_edges(grid, self.cells.cells(&key), true);
        true
    }

    /// `Entity::Toggle` (`sub_4370F0`) вместе с `DoorProperty::Toggle` (`sub_426740`) и `sub_4370A0`: переворачивает
    /// bool объекта и переписывает клетки. Это путь игрока: цепочка клика из doc модуля кончается здесь.
    ///
    /// `None`, если объекта нет (ветка `test ecx, ecx / je` в `sub_4370F0` возвращает аргумент как есть),
    /// иначе `Some(open)` с НОВЫМ состоянием. Отличия от [`Self::force_open`] (по дизассемблеру):
    ///
    /// * `force_open` защёлкивает `forced` и не срабатывает дважды; `sub_4370F0` `+400` не трогает и не
    ///   проверяет, так что переключённую дверь можно переключать снова;
    /// * `force_open` всегда открывает, а здесь инверсия (`v2 = !*(prop + 8)`), дверь можно и закрыть;
    /// * `force_open` приходит от взрыва, `toggle` от команды использования.
    ///
    /// Вызов возвращает длительность движения, дедлайн `t + max(длительность_детали × |Δфазы|) + 0.2`
    /// ([ДИЗ 0x4267CF..0x4267E8], хвост `0.2` [ДАН 0x6833C0]): `moving_until = now + |Δ|·клип + MOVE_TAIL_SECONDS`,
    /// его отдаёт [`Doors::moving`]. Δ — настоящая фазовая дистанция: `toggle` ≙ `sub_426B50`
    /// (`SetAnim(1 − round(фаза), t)`), недоехавшая дверь (фаза 0.5) занимает полклипа. Потребителя
    /// дедлайна на клике нет (`UseActivity` не портирована).
    ///
    /// Порядок операций сохранён ([ДИЗ 0x426754 → 0x4267CA]): флип флага, окно движения, рёбра; рёбра не ждут конца окна. Оба пути кончаются в [`write_edges`] через `sub_4370A0`: `sub_437170` единственный пишет рёбра.
    pub fn toggle(&mut self, name: &str, grid: &mut Grid, now: f32) -> Option<bool> {
        let key = name.to_ascii_lowercase();
        let door = self.doors.get_mut(&key)?;
        door.open = !door.open;
        // `sub_426B50`: `SetAnim(1.0 - round(фаза), t)`; флаг состояния на фазу не влияет.
        let target = 1.0 - door.phase_at(now).round();
        door.start_move(target, now);
        write_edges(grid, self.cells.cells(&key), door.open);
        Some(door.open)
    }

    /// `DoorProperty::SetOpen` (`sub_426670`, слот 4): состояние ставится явно, а не инвертируется; возврат —
    /// длительность движения `|Δфазы| × clip_seconds + MOVE_TAIL_SECONDS`. Так зовёт скрипт: `PoL::DoorAct::start`
    /// (`0x62FFA0`) кладёт `возврат − t` в `+24`, и `Timing::Door` его отсчитывает. Δ — настоящая фазовая
    /// дистанция (`sub_426BD0`).
    ///
    /// `None` — имени нет в реестре (`0x62FFA0` тогда не трогает `+24`, акт кончается на первом update,
    /// вызывающий отвечает `0.0`). Рёбра переписываются при любом ответе (`sub_4370A0` вне условных веток).
    /// Уже в нужном состоянии: Δфазы = 0 (`|target − phase| < 0.001` в `sub_426BD0`), окно из одного хвоста.
    pub fn set_open(&mut self, name: &str, grid: &mut Grid, open: bool, now: f32) -> Option<f32> {
        let key = name.to_ascii_lowercase();
        let door = self.doors.get_mut(&key)?;
        door.open = open;
        let seconds = door.start_move(f32::from(open), now) + MOVE_TAIL_SECONDS;
        write_edges(grid, self.cells.cells(&key), open);
        Some(seconds)
    }

    /// Фаза двери `0..1` на момент `now`, которой `sub_427EE0` двигает дорожку (`время в дорожке = фаза × длительность`,
    /// [ДИЗ 0x428090/0x42805A..0x428069]); растёт по [`Door::phase_at`]. Потребитель — сцена, выбирающая ключи дорожки.
    #[must_use]
    pub fn phase(&self, name: &str, now: f32) -> Option<f32> {
        self.doors
            .get(&name.to_ascii_lowercase())
            .map(|door| door.phase_at(now))
    }

    /// Половина `+32 & 4` из `Entity::IsUsableAndClosed` (`sub_436BC0`) на этом реестре: можно ли вообще кликнуть объект.
    ///
    /// Два условия:
    ///
    /// * имя есть в [`DoorCells`], то есть `.grid` дал сущности `DoorProperty` (`sub_532750`);
    /// * в `.mllev` объекта непустой `use`: `DynObjectOldData::ReadVars` делает из него бит `+32 & 4`, а
    ///   значение — ключ подписи, которую `sub_522080` ищет в `Scripts/Logic/str_res.txt` (`uo_wooddoor` →
    ///   «Деревянная дверь»; `Door05` в `h_house`, режущая карту пополам, проходит оба).
    ///
    /// `use_label` ([`crate::logic::objects::LevelObject::use_label`]) передаётся снаружи, чтобы модуль не знал про `.mllev`.
    ///
    /// Конъюнкта `&& property->IsClosed()` из `sub_436BC0` здесь нет намеренно: он относится к подписи
    /// курсора, не к клику. Единственный читатель `sub_436BC0` — `sub_522080`, копирующая подпись для
    /// `sub_567540` (построитель курсора/меню), так что открытому объекту оригинал подпись не предлагает;
    /// сам клик (ветка по умолчанию `sub_567E20`) не зависит ни от одного условия, открытую дверь можно
    /// закрыть ([`Self::toggle`]). Подпись курсора порт пока не рисует (`cursor_hint_lines`: только тела),
    /// `is_closed` остаётся моделью конъюнкта без потребителя в сцене.
    #[must_use]
    pub fn is_usable(&self, name: &str, use_label: Option<&str>) -> bool {
        !self.cells.cells(name).is_empty()
            && use_label.is_some_and(|label| !label.trim().is_empty())
    }

    /// Половина `&& property->IsClosed()` из `sub_436BC0`: относится только к курсору.
    ///
    /// У `sub_436BC0` один читатель, `sub_522080`, и у `sub_522080` один, `sub_567540` (подпись и меню курсора). Открытый
    /// объект курсору больше не предлагается, а клик ([`Self::is_usable`] плюс `use_permission`) работает,
    /// чтобы дверь можно было закрыть. Имя вне реестра не дверь: `false`.
    #[must_use]
    pub fn is_closed(&self, name: &str) -> bool {
        self.doors
            .get(&name.to_ascii_lowercase())
            .is_some_and(|door| !door.open)
    }

    /// `sub_57A7F0(sub_57A760(), name)`: этот объект уже открывали?
    ///
    /// Оригинал держит глобальный `std::set<string>` (`dword_710EE8`, лениво строится `sub_57A5D0`), и
    /// `sub_566F50` отвечает «можно», как только имя в нём, не глядя на ключи и навык: открытую один раз
    /// дверь можно закрыть и открыть снова, даже когда ключ уничтожен.
    #[must_use]
    pub fn was_used(&self, name: &str) -> bool {
        self.used.contains(&name.to_ascii_lowercase())
    }

    /// `sub_57A960` (вставка, если нет) на том же множестве.
    ///
    /// Когда оригинал вставляет, неизвестно: писатель `sub_56FE80` (соседний слот `sub_567E20` того же
    /// класса, то же `+92` имя цели, тот же `+120` актор), а какой кадр его зовёт — в корпусе не видно. Порт
    /// отмечает при успешном проходе проверки: ключ при использовании уничтожается (хвост `sub_566F50`), и без
    /// памяти второе `U` по той же двери, закрывающее её, ответило бы `NeedKey`.
    pub fn mark_used(&mut self, name: &str) {
        self.used.insert(name.to_ascii_lowercase());
    }

    /// Какой объект реестра управляет гексом `(x, y)`; замена «найти сущность, куда попал клик» из `sub_42D340`.
    ///
    /// ОТСТУПЛЕНИЕ: оригинал выбирает сущность лучом по мешу и ищет клетки по имени; у порта нет
    /// геометрии выбора по объектам, поэтому от гекса под курсором идёт обратно к имени в том же
    /// реестре (`dword_70FC4C+44`/[`DoorCells`]).
    #[must_use]
    pub fn object_on_cell(&self, x: usize, y: usize) -> Option<&str> {
        self.cells
            .names()
            .find(|name| self.cells.cells(name).contains(&(x, y)))
    }
}

/// Ответ [`use_permission`] в порядке решений оригинала.
///
/// Четыре отказа различаются тем, какую строку `str_res` печатает `sub_566F50`; не свёрнуты в bool,
/// потому что игрок видит только эти сообщения, а тест «отказано» без причины пройдёт и на чужой ветке.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseVerdict {
    /// Имя уже в множестве использованных: `sub_566F50` возвращает `1`, ничего не читая.
    AlreadyUsed,
    /// В этом слоте инвентаря найден `key(...)`, совпавший с `usekey`. Вызывающий обязан его уничтожить:
    /// `0x567220  mov eax,[ebx]; push 1; call [eax]` — удаляющий деструктор предмета после отвязки
    /// `sub_51F650`. Сообщения `gf_key_used`, `open_success`, звук `0x31` и собственный звук предмета
    /// (`SndPlayer` слот 5, `+100` прототипа).
    KeyUsed { slot: usize },
    /// `wisdom > usewisdom` при ненулевом пороге: взлом. Звук `0x31`, сообщение `open_success`.
    Hacked,
    /// `usewisdom == 0`: открывается без звука и сообщений (`0x56725E  test esi,esi; je` перепрыгивает оба). Обычная незапертая дверь.
    Unlocked,
    /// `usekey` задан, нужного ключа у тела нет. Сообщения `gf_need_key`, затем `open_fail`.
    NeedKey,
    /// Ключ не нужен и `wisdom <= usewisdom`. Сообщения `gf_no_wisdom`, затем `open_fail`.
    NoWisdom,
    /// У объекта нет записи вовсе (`sub_5232B0` возвращает `-1`, `0x567242  js`). Только `open_fail`.
    Refused,
}

impl UseVerdict {
    /// Пропустила ли проверка использование: возврат `sub_566F50`.
    #[must_use]
    pub fn opens(self) -> bool {
        matches!(
            self,
            UseVerdict::AlreadyUsed
                | UseVerdict::KeyUsed { .. }
                | UseVerdict::Hacked
                | UseVerdict::Unlocked
        )
    }
}

/// `sub_566F50` (`0x566F50`, 1515 байт): может ли это тело открыть этот объект?
///
/// Единственная проверка между кликом и [`Doors::toggle`]; она меняет маску активности, которую строит
/// вызывающий. `sub_567E20` (единственный вызывающий), `0x567E20`..`0x567EB2`:
///
/// ```text
/// mov ebx, 0x28083                 ; the default mask
/// ...
/// call 0x566f50
/// test al, al
/// jne  keep                        ; gate passed -> mask stays 0x28083
/// mov  ecx, edi                    ; else: CLEAR the target name
/// mov  ebx, 0x8083
/// call [0x681ad0]                  ; std::string::clear
/// keep:
/// push ebx / push edi / push [esi+0x78] / call 0x5ae860
/// ```
///
/// Маски различаются битом `0x20000`, `sub_5AE860` делает из него флаг `2` у запускаемого `UseActivity`
/// (ветка, доходящая до `Entity::Toggle`). Отказ всё равно ведёт тело к объекту, но дверь не открывает.
/// У порта нет `UseActivity` и хода к объекту, поэтому разница лишь в том, запускается ли [`Doors::toggle`].
///
/// # Порядок решений и ловушка
///
/// 1. `already_used` → [`UseVerdict::AlreadyUsed`], до чтения чего-либо;
/// 2. `use_key` непуст: поиск ключа по точному имени среди ключей тела (`sub_520630(person, it, 8, 128)`:
///    итератор фильтруется маской категории `128`, сравнение с именем прототипа на `+8`);
/// 3. независимо от того, найден ли ключ, дальше ветка навыка, `0x567235`:
///    ```text
///    call 0x5232b0          ; usewisdom, or -1 when the object has no record
///    test esi, esi
///    js   fail              ; < 0 -> refused
///    call 0x516680 / 0x516c50
///    cmp  eax, esi
///    jle  fail              ; wisdom must be STRICTLY greater
///    test esi, esi
///    je   success_quiet     ; threshold 0 -> open, no sound, no message
///    ```
/// 4. отказ называет ключ первым: `gf_need_key` при заданном `use_key`, иначе `gf_no_wisdom` при пороге
///    `>= 0`, и `open_fail` всегда.
///
/// Ловушка в шаге 3: запертая дверь, ключа от которой нет, всё равно идёт в проверку навыка, и порог
/// `0` открыл бы любой замок кому угодно, поэтому читатель форсирует `150` для объекта с ключом без
/// авторского порога ([`crate::logic::objects::KEY_ONLY_WISDOM`]); две половины имеют смысл только вместе.
///
/// `use_wisdom` = `-1`, если для имени нет записи `.mllev` (как `sub_5232B0`). `keys_carried` отдаёт
/// `(слот, имя ключа)` только для `key(...)`; фильтр по категории делает вызывающий.
#[must_use]
pub fn use_permission<'a>(
    already_used: bool,
    use_key: Option<&str>,
    use_wisdom: i32,
    keys_carried: impl Iterator<Item = (usize, &'a str)>,
    wisdom: i32,
) -> UseVerdict {
    if already_used {
        return UseVerdict::AlreadyUsed;
    }
    let wanted = use_key.map(str::trim).filter(|key| !key.is_empty());
    if let Some(wanted) = wanted {
        if let Some((slot, _)) = keys_carried.into_iter().find(|(_, name)| *name == wanted) {
            return UseVerdict::KeyUsed { slot };
        }
    }
    if use_wisdom >= 0 && wisdom > use_wisdom {
        return if use_wisdom == 0 {
            UseVerdict::Unlocked
        } else {
            UseVerdict::Hacked
        };
    }
    if wanted.is_some() {
        UseVerdict::NeedKey
    } else if use_wisdom >= 0 {
        UseVerdict::NoWisdom
    } else {
        UseVerdict::Refused
    }
}
