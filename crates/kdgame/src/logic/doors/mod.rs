//! Doors and lifts: the hex edges a usable object rewrites when it opens or shuts, and the two
//! runtime triggers that drive them — a blast, and the player's own use command.
//!
//! Recon: `docs/audit/recon-doors.md`, `docs/audit/recon-doors-passability.md` and
//! `docs/audit/recon-doors-open.md`. Four things are settled by disassembly and are what this
//! module reproduces:
//!
//! * `sub_437170` (`0x437170`) is the ONLY function in the corpus that writes a hex's six stored
//!   edge costs. It writes `0` when opening and `100` when shutting, on the hex's own edge AND on
//!   the neighbour's return edge `(d + 3) % 6`; when there is no neighbour cell at all it writes
//!   `100` on its own edge unconditionally, open path included (`0x437275`);
//! * `sub_4370A0` (`0x4370A0`) is the per-object wrapper, and it calls `sub_437170` TWICE with
//!   opposite flags on two registries of cells keyed by the same object name;
//! * the entity constructor `sub_436100` (`0x436100`, tail `0x43623B`–`0x43626F`) runs that
//!   wrapper on EVERY door the moment the level is built, so a shut door's edges come from the
//!   constructor and not from the `.grid` — see [`Doors::seal_all`];
//! * `sub_4368E0` (`Entity::ForceOpen`) has exactly one caller in the whole binary, and that
//!   caller is `sub_430BD0`, the explosion's damage function. **A blast near a door blows it
//!   open.**
//!
//! The SECOND trigger — the player clicking the thing — was found on the fourth recon pass
//! and is [`Doors::toggle`]. Three earlier passes reported
//! "`DoorProperty::Toggle` has no callers at all"; that was a GREP ARTEFACT, not a fact about the
//! binary. Hex-Rays prints the owner's property pointer both as `+ 392)` (bytes) and as
//! `*(this + 98)` (dword index), and only the second form contains `sub_4370F0`
//! (`Entity::Toggle`), `sub_4367F0` (`SetOpen`), `sub_436BC0` (`IsUsableAndClosed`) and
//! `sub_436990` (`HasProperty`). The chain, disassembled end to end:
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
//! **There is no second passability channel.** `Entity::ForceOpen` was re-read in full for this
//! (`0x4368E0`, 150 bytes) precisely to test the opposite hypothesis, and it writes nothing but
//! those edges plus the persistent byte `+400`; `+400` means "has been forced", is read only by
//! serialisation and by the lift-floor gate `sub_4372B0`, and has no bearing on whether anybody can
//! walk through. So opening and shutting share one mechanism, and this module already had it —
//! what was missing was the caller.
//!
//! What is deliberately NOT here, because recon did not resolve it (see
//! [`crate::logic::doors::LIMITS`] for the list the port has to answer for):
//!
//! * ~~`usekey`/`usewisdom`~~ — **no longer unresolved.** `sub_566F50` was read end to end
//!   and IS the consumer of both; it is reproduced by [`use_permission`], and the reader rule that
//!   makes it bite is [`crate::logic::objects::KEY_ONLY_WISDOM`]. What is still missing is the
//!   original's per-use SIDE EFFECTS, which need subsystems this port does not have: the
//!   `gf_key_used`/`open_success`/`gf_need_key`/`gf_no_wisdom`/`open_fail` lines go to the log
//!   instead of to a HUD (there is no HUD until M8), and sound events `0x30`/`0x31` plus the key
//!   item's own use sound are not played;
//! * the guard on the OPEN path of `sub_437170` (`sub_43A950(cell) == 0 && cell.room != neighbour
//!   .room` skips the write). The port's parsed `.grid` carries no room id at all, so the guard
//!   has nothing to test. The SHUT path has no such guard and is exact.
//!
//! The SECOND cell registry (`dword_70FC4C+56`), which `sub_4370A0` drives in antiphase with the
//! first, used to be on that list and no longer is: `sub_532750` sorts a property block into the
//! first registry on `prop+16 != 0 && prop+32 == 0` and into the second on `prop+16 != 0 &&
//! prop+32 != 0`, and `prop+32` — the `DynamicManeuverability` written after `ManObjName`, i.e.
//! [`super::grid::HexProperty::maneuver_dynamic_maneuverability`] — is zero in every property
//! block of all 31 shipped grids (`tests/logic_grid.rs`). **Proved by data:** the second registry
//! is empty on shipped content, so driving only the first is exact rather than simplified.
//!
//! **Вердикт по `sub_532750` и расширенный допуск.** Порог допуска перечитан по
//! кэшу декомпиляции (`~/.cache/kdr-recon/kdgame/code/00532750_sub_532750.c`, SHA-256 копии
//! в /tmp совпадает с шипнутым exe): `+16` и `+32` записи свойств — ЭТО И ЕСТЬ две
//! `DynamicManeurability` (читаются `istream >>`, пишутся байтом `v != 0` на `0x533F..`;
//! никакого «резолва имени» или указателя там нет, имя — строка на `+20`), условие
//! реестра A — `byte(+16) != 0 && byte(+32) == 0`, реестра B — `!= 0 && != 0`, реестра C
//! (`+17`, `DynHeight`) — ключ `HeightObjName` на `+36`. НЕфлагированные блоки с непустым
//! `ManObjName` (`GarbageSack01`, `CartonBox_08`-след, `TechBox_04`/`WoodBox_07` Freezone)
//! оригинал НЕ admittит никуда — и файл оставляет их проходимыми: «сквозь помойные баки»,
//! «Лорис сквозь коробки», коробочный штабель у каморки. Это дыра ДАННЫХ, а не движка,
//! поэтому сцена строит реестр РАСШИРЕННЫМ допуском
//! [`DoorCells::from_grid_admitting_excluding`] (имя в расстановках + не лифт + след
//! ≤ [`WIDENED_MAX_CELLS`] + имя не дверное — баг владельца #7), а [`Self::from_grid`]
//! остаётся точной копией правила оригинала для корпусных гейтов. Расхождение —
//! `oracle/KNOWN_DIVERGENCES.md`, раздел волны 4.

use super::grid::{Grid, EDGES};
use super::hex;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

/// Edge cost that `sub_437170` writes for an OPEN edge.
pub const OPEN_COST: i32 = 0;

/// Edge cost it writes for a SHUT one. Above [`hex::MOVE_BLOCK_THRESHOLD`], so a shut door is a
/// wall to the pathfinder in the same breath.
pub const SHUT_COST: i32 = 100;

/// Хвост возврата `DoorProperty::Toggle`/`SetOpen` — «пять кадров запаса» после
/// того, как все детали доехали. [ДИЗ] `0x4267DB addss xmm0, [0x6833c0]` в `sub_426740`
/// (и тот же шаг в `sub_426670`); [ДАН] по адресу `0x6833C0` лежит `cd cc 4c 3e` =
/// `0.20000000298`. Полный дедлайн = `t + max(длительность_детали × |Δфазы|) + 0.2`
pub const MOVE_TAIL_SECONDS: f32 = 0.2;

/// Потолок «следа имени» расширенного допуска
/// ([`DoorCells::from_grid_admitting`]) — сколько нефлагированных гексов одного
/// `ManObjName` на одной карте ещё считается мебелью. Измерено по корпусу: реальная
/// мебель укладывается в 16 (`WoodBox_04` Freezone — 9, `TechBox_02` — 16, `cartonbox_08`
/// h_house — 2, `GarbageSack01` — 1), а каждая «кисть»/мусорный дефолт-блок уходит далеко
/// за неё (`lampstolb27` 72, `weaponbox_01` 380, `boardglass_19` 1460, `msglass_8` 4051).
pub const WIDENED_MAX_CELLS: usize = 16;

/// The unresolved parts of the door mechanism, spelled out so a reader of this module does not
/// have to infer them from what is missing. Referenced by the module doc.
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

/// The cells each PASSAGE-BLOCKING OBJECT governs — the port's stand-in for the registry
/// `dword_70FC4C+44` that `sub_532750` (`0x532750`) builds at load, keyed the way `sub_4370A0`
/// looks it up (by the owner's name).
///
/// Built from `ManObjName`, which the `.grid` parser already lower-cases exactly as `sub_532750`
/// does, so the lookup is case-insensitive by construction.
///
/// **This is not a registry of doors, whatever the type is called.** The original admits a
/// property block only on `prop+16 != 0 && prop+32 == 0`: the first `DynamicManeuverability` (the
/// one between `HeightObjName` and `ManObjName`, which this port calls
/// [`HexProperty::height_dynamic_maneuverability`] after its file position) set, and the second
/// (`maneuver_dynamic_maneuverability`) clear. What that flag actually marks is "the passability of
/// these hexes is dynamic", and the level editors put it on every piece of destructible furniture
/// as well: `h_house`'s 69 entries include `trash01`–`03`, `garbagecont_01`/`02`,
/// `cartonbox_01`–`10`, `barrel2`/`4`/`05`…, `sofa02`–`04`, `bookcase*`, `chest01`/`02`,
/// `armchair*` and `chairsimple*` alongside `door4`, `door2` and `door05`. Recon §8 of
/// `recon-doors-passability.md` explains why they behave alike: an object gets `DoorProperty`
/// exactly when its name is in THIS registry, so as far as the engine is concerned a barrel is a
/// door — it seals its hexes at build time and a blast frees them.
///
/// The field naming is a trap in both directions: the flag is the "height" one, and
/// `maneuver_dynamic_maneuverability` is the one that is zero everywhere. **Proved by data**
/// (all 31 shipped grids, 6256 property blocks): the FIRST `DynamicManeuverability` reads `1` on
/// 1944 blocks and `0` on 4312; the SECOND is `0` on all 6256, so `prop+32 == 0` never actually
/// rejects anything and the live condition is the first field alone. The second clause is kept
/// because it is what `sub_532750` tests, not because shipped data needs it.
///
/// Without the flag test the registry also swallows LIFTS, whose blocks carry a `ManObjName` too
/// (`ManObjName:Lift`, `lift1`, `Police_Lift`, `radarlift`) — six shipped maps have one, and
/// `DynHeight`, the lift flag, is set on exactly 6 blocks corpus-wide — plus every named-but-static
/// piece of scenery. **Proved by data:** the unfiltered rule takes 2161 names over 34033 hexes
/// corpus-wide, the original's rule 1797 names over 7251, and the four lift names above are among
/// the 361 names it drops entirely.
///
/// The same name routinely appears on BOTH kinds of block — 788 of them corpus-wide — and that is
/// not a contradiction: the flagged hexes are the gap the object opens, the unflagged ones are its
/// static footprint, which stays a wall whatever the object does. `h_house`'s `Door4` is one of
/// them (block 1 flagged, blocks 44 and 45 not).
///
/// [`HexProperty::height_dynamic_maneuverability`]: super::grid::HexProperty::height_dynamic_maneuverability
#[derive(Debug, Clone, Default)]
pub struct DoorCells {
    cells: BTreeMap<String, Vec<(usize, usize)>>,
}

impl DoorCells {
    /// ⚠️ СУЖЕННЫЙ (оригинальный) допуск — только флаг
    /// `height_dynamic_maneuverability != 0 && maneuver_dynamic_maneuverability == 0`
    /// ([`sub_532750`], вердикт волны 4 см. в doc-комментарии типа). Оригинал admittит
    /// ровно эти блоки; расширенное правило, которым живёт сцена —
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

    /// Без исключений — [`Self::from_grid_admitting_excluding`] с пустым
    /// множеством дверей (корпусные замеры «до» и тесты волны 4). Живая сцена зовёт
    /// ИСКЛЮЧАЮЩИЙ конструктор.
    #[must_use]
    pub fn from_grid_admitting(grid: &Grid) -> Self {
        Self::from_grid_admitting_excluding(grid, &BTreeSet::new())
    }

    /// Расширенный допуск — НЕфлагированный блок с непустым `ManObjName`
    /// присоединяется к реестру своего имени при ПЯТИ условиях:
    ///
    /// 1. **блок не лифтовый** (`DynHeight:0` и пустой `HeightObjName`) — лифты остаются
    ///    в реестре C загрузчика;
    /// 2. **след имени на этой карте не больше [`WIDENED_MAX_CELLS`] гексов** — мебель
    ///    покрывает горстку клеток, а каждая «кисть» редактора (мусорный дефолт-блок
    ///    `h_house` `ManObjName:MSGlass_8` на 4051 гекс, из которых 1855 — обычный
    ///    проходимый пол; `club_out` `boardglass_19` на 1460; `lampstolb27` Freezone
    ///    на 72) уходит целиком.
    ///
    /// 3. **у блока пустой `RegionName`** — клетки зон спавна (`player`, `tomas`, …) живут
    ///    ровно как у оригинала: запечатка мебели в зоне спавна двигает рассадку тел
    ///    (h_house: контейнер у зоны `player` — тело №1 переезжало в чужую зону), а
    ///    расстановка — золотые числа оригинала.
    ///
    /// 4. **4-хвост: имя не «двойное»** — на этой карте у него НЕТ
    ///    флагированных блоков (первая рука этого конструктора, правило `sub_532750`).
    ///    Замер по живым прогонам: расширенный след ДВОЙНОГО имени запечатывал живые
    ///    проходы и затыкал игру. china_town: герой kdr83 спавнится на нефлагированном
    ///    гексе `weaponcase_07` (53,9), а маршрут подхода 4938→4936 идёт ПО следам
    ///    `weaponcase_07`/`weaponcase_09` — запечатка давила поле до 1 гекса
    ///    («подход не строится», enemy_spotted не приходит за 900 тиков). h_house:
    ///    `garbcontainersmall04` (след 14 гексов, гекс (21,13) — второй вход на площадь
    ///    Бартоломиу; первый, гекс (29,14) `garbagesack01`, ЗАПЕЧАТАН приёмкой волны 4
    ///    намеренно) — вместе с баком площадь запиралась наглухо, и волна с занятостью
    ///    (`sub_52CBC0`) отказывала в подходе → 11 тестов `logic_pol_bring` красные.
    ///    Смысл правила: у двойного имени флагированные клетки — его динамический проём
    ///    (уже в реестре, открываются use/взрывом), а нефлагированный след — тот же
    ///    размещённый предмет, чью проходимость файл оставляет как у оригинала; расширение
    ///    же придумано ради «чистой» мебели без флага вовсе (`GarbageSack01` h_house,
    ///    `TechBox_04`/`WoodBox_07` Freezone — у Freezone двойных имён нет ни одного).
    ///
    /// 5. **5-хвост (2026-09-24, баг владельца #7): имя не ДВЕРНОЕ** — среди
    ///    РАЗМЕЩЕНИЙ этой карты нет двери с таким именем (дверной `use`-тип или
    ///    «door» в мешe/имени — [`crate::logic::objects::LevelObject::is_door`]).
    ///    Обоснование от оригинала: реестр `sub_532750` admittит только флаг
    ///    ([ДИЗ], вердикт волны 4 выше), [ДАН] клетки этих дверей файл оставляет
    ///    ОТКРЫТЫМИ (`edoor` h_house (25,28)/(26,28): рёбра 0; `door01` command
    ///    (13,22): рёбра 0), а живой прогон 2026-09-24 показал, что запечатка
    ///    проёма без ключа в данных ломает проход: `edoor` h_house (3 клетки входа
    ///    жилого дома, use=uo_maindoor — «нельзя зайти в дом», run.log: гексы
    ///    2026/1949/1952 недостижимы из 1954), `door01`/`doorlast` command (левый
    ///    коридор штаб-квартиры синдиката: 347/348 из 139 недостижимы),
    ///    `Door_08` suburbia, `Door_Device03` sewer. Дверь — не мебель: запечатка
    ///    проёма не чинит «дыру данных», а ломает проход. Итого исключение снимает
    ///    5 имён / 16 клеток корпуса (+edoor песочницы h_sandbox вне корпусного
    ///    счёта). ФЛАГИРОВАННЫЕ двери (door4, doorlux, door04/door14, griddoor …)
    ///    идут первой рукой и этим условием не трогаются.
    ///
    /// ⚠️ Изначально между (1) и (2) стоял ещё фильтр «имя стоит в расстановках карты»
    /// (буквальное прочтение брифа) — СНЯТ по замеру: приёмочные объекты самой волны
    /// `GarbageSack01` (h_house) и `WoodBox_07` (Freezone) в `.mllev` НЕ размещены вовсе
    /// (имя только в `.grid`), фильтр оставлял ровно те дыры, ради которых всё
    /// затевалось; а «кисти» отсекает потолок (2) — `msglass_8` не проходит его ни в
    /// каком виде.
    ///
    /// Зачем: у оригинала НЕфлагированные блоки не admittятся ни в один реестр, и файл
    /// оставляет их проходимыми — «сквозь помойные баки», «Лорис сквозь коробки»,
    /// каморка за коробочным штабелем (`TechBox_04`/`WoodBox_07` Freezone). Данные —
    /// дыра поставки, а не поведение движка; порт затыкает её на загрузке
    /// ([`Doors::seal_all`] печатает всех вошедших) и снимает запечатку на
    /// использование/разрушение (тот же [`Doors::force_open`]/[`Doors::toggle`]).
    /// Расхождение с оригиналом записано в `oracle/KNOWN_DIVERGENCES.md`.
    #[must_use]
    pub fn from_grid_admitting_excluding(grid: &Grid, door_placements: &BTreeSet<String>) -> Self {
        let mut cells: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        // Счётчики «следа имени»: только нефлагированные блоки (флагированные и так в
        // реестре) и флагированные клетки по именам — для условия (4) «не двойное».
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
                        // Расширенная рука: см. doc комментария. Флагированная рука выше
                        // повторяет [`Self::from_grid`] дословно. Условие (4): имя без
                        // флагированных клеток на этой карте — не «двойное»; условие (5):
                        // имя не дверное (баг владельца #7).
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

    /// Баг владельца #6b: добавить имя-ПСЕВДОНИМ, указывающий на уже
    /// существующие клетки реестра — см. [`Doors::alias_cells`]. Пустое множество или уже
    /// занятое имя — холостой вызов (возвращает `false`).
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

/// Rewrites the six edge costs of every listed hex, and the matching return edge of each
/// neighbour — `sub_437170` (`0x437170`), read from the disassembly:
///
/// ```text
/// v19 = 100; if (open) v19 = 0;
/// *(neighbourBase + 4 * ((dir + 3) % 6) + 20) = v19;
/// *(thisCellEdge) = v19;
/// ```
///
/// Both ends are written, which is why a door does not become a one-way wall. The original walks
/// the same neighbour tables (`dword_703FB0`) this port's [`hex::neighbour`] holds.
///
/// **When the neighbour cell does not exist, the original writes `100` on its own edge
/// unconditionally** — the `else` arm at `0x437275` is a bare `mov dword ptr [edi + esi], 0x64`,
/// outside the `cmovne` that picks `0` for the open path. Proved by disassembly. So an edge of a
/// door hex that points off the grid stays a wall even while the door is open; an earlier version
/// of this function skipped such an edge on the shut path and opened it on the open path.
///
/// The OPEN path of the original additionally skips edges that cross a room boundary; see the
/// module doc for why that guard cannot be reproduced from the parsed `.grid`.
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

/// Клетки ЛИФТА — третий реестр загрузчика (`sub_532750`, блоки с флагом
/// `+17` `DynHeight`, ключ `HeightObjName` на `+36`), параллельный [`DoorCells`]. Лифт НЕ
/// попадает в реестр дверей (у его блоков `height_dynamic_maneuverability == 0`, так что
/// правило A их не берёт) и живёт только здесь; правило рёбер у него СВОЁ — не 0/100 по
/// флагу, а сравнение высот ([`write_lift_edges`]).
///
/// Владелец механизма — `ElevatorProperty` (vtable `0x6836F0`, ctor `sub_437550`, тот же
/// 8-слотовый интерфейс, что у двери: slot 3 `Toggle` `sub_437920`, слот 6 ПЕРЕОПРЕДЕЛЁН
/// `sub_4379C0` → `sub_437A10` — «перестановка клеток между этажами»; разбор —
/// `docs/audit/recon-doors.md` §4). Перестановка не разобрана побайтово (SSE-тело,
/// `docs/audit/recon-doors-passability.md`: unresolved) — переносится ПРАВИЛО, названное
/// владельцем: высота клетки становится целевой, ребро соединяет клетки с разницей высот
/// не больше допуска. Данные: именованные лифты есть на 6 картах корпуса (`lift1` —
/// freezone/h_house, `Police_Lift` — crossroad, `Lift` — prison, `RadarLift` —
/// spaceport/spaceport_temp); на `h_house` два блока `lift1` — `DynHeight:1` (платформа)
/// и `DynHeight:0` (шахта).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiftGroup {
    /// `DynHeight:1` — платформа: клетки, чья ВЫСОТА меняется вместе с лифтом.
    pub platform: Vec<(usize, usize)>,
    /// `DynHeight:0` при непустом `HeightObjName` — шахта/этажные блоки, высоту не меняющие.
    pub shaft: Vec<(usize, usize)>,
}

/// Реестр лифтов одной карты: имя (нижний регистр, как ключ [`Doors`]) → [`LiftGroup`].
#[derive(Debug, Clone, Default)]
pub struct LiftCells {
    lifts: BTreeMap<String, LiftGroup>,
}

impl LiftCells {
    /// Собрать из сетки: каждый property block с непустым `height_object_name` входит в
    /// группу своего имени, делённую флагом `dynamic_height` на платформу и шахту.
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

/// Допуск правила рёбер лифта (`sub_437A10`): соседние клетки с разницей высот НЕ больше
/// этого соединяются проходимым ребром. Значение названо владельцем механизма.
pub const LIFT_STEP_TOLERANCE: f32 = 0.6;

/// Переставить клетки платформы на другой этаж — «перестановка клеток
/// между этажами» `sub_437A10`: ВЫСОТА клетки платформы меняется вместе с лифтом
/// (`центр[2] += дельта`), и всё, что считается от высоты клетки — пики, волны пути,
/// спавн — немедленно видит клетку на новом этаже. У оригинала это единственный
/// механизм: тело на клетке едет вместе с ней, потому что его опора — клетка.
/// Визуальная половина (меш платформы) едет клипом, тела — пассажирами сцены.
pub fn move_lift_cells(grid: &mut Grid, cells: &[(usize, usize)], delta: f32) {
    for &(x, y) in cells {
        if let Some(index) = grid.index(x, y) {
            grid.hexes[index].center[2] += delta;
        }
    }
}

/// Переписать рёбра клеток лифта под их ТЕКУЩУЮ высоту — правило `sub_437A10`: клетка
/// соединяется с соседом стоимостью [`OPEN_COST`], когда разница их высот не больше
/// [`LIFT_STEP_TOLERANCE`], и [`SHUT_COST`] иначе. Запись ДВУСТОРОННЯЯ — своё ребро и
/// встречное ребро соседа, как у [`write_edges`]: проход по лифту проверяет ребро той
/// клетки, С которой уходит ход, поэтому несимметричная запись сделала бы лифт
/// односторонним.
///
/// Высоты клеток НЕ читаются со «смещением» — клетку к этому моменту
/// обязана переставить [`move_lift_cells`]. Прежняя версия считала «пол = авторская
/// высота + offset», оставляя САМИ клетки на нижнем этаже: сосед-платформа брался со
/// старой высотой, замкнутая платформа рассыпалась на изолированные клетки и волна
/// пути не выходила ни наверх, ни обратно (живой баг «после подъёма хакера не
/// передвинуть, лифт не спустить»).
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

/// One usable object's runtime state — the fields of the owner class `off_6836D4` that the door
/// path actually reads.
///
/// Без `Eq` — `clip_seconds`/`moving_until` это `f32` (секунды из дорожек и
/// игровой момент), сравнивать их на точное равенство никто не обязан.
#[derive(Debug, Clone, PartialEq)]
pub struct Door {
    /// `+8` of the owner, the key both cell registries are looked up by.
    pub name: String,
    /// `DoorProperty`'s own `+8`: the bool `IsClosed` (`sub_4265E0`) answers from.
    pub open: bool,
    /// The owner's `+400`: the persistent "has been forced" flag. `sub_4368E0` refuses to fire
    /// twice by testing it, and sets it on the way out; it is also what a save restores.
    pub forced: bool,
    /// Длительность клипа этой двери в секундах — максимум по деталям имени
    /// времени последнего ключа дорожки (`sub_4369A0`); дорожки лежат в записи объекта
    /// `.mllev` ([ДАН], прибавка 2026-09-05 в `docs/audit/recon-door-animation.md`:
    /// `u32 nTrans; nTrans×{t,xyz}; u32 nAngles; nAngles×{t,quat}`; `Door_02` = 3.3333 с).
    /// Пишет сцена при загрузке; `0.0` — данных нет (порт тогда едет только хвостовые
    /// [`MOVE_TAIL_SECONDS`]).
    pub clip_seconds: f32,
    /// Игровой момент, до которого дверь «едет» — дедлайн, который оригинал
    /// возвращает из `DoorProperty::Toggle`/`SetOpen` и кладёт в `UseActivity+0x18`
    /// (`sub_5BB470`, [ДИЗ 0x5BB4CF]) и в `PoL::DoorAct+24` (`0x62FFA0`). `0.0` — дверь не
    /// двигали. Пока часы меньше дедлайна, [`Doors::moving`] отвечает «едет» — ровно как
    /// `UseActivity` отвечает «занят», пока `deadline > game_time`.
    pub moving_until: f32,
    /// Фаза, с которой стартовало текущее движение — `+2200` оригинала в момент
    /// `SetAnim` (`sub_426BD0`). Вместе с [`Door::target`]/[`Door::move_started`]/[`Door::move_seconds`]
    /// делает фазу ФУНКЦИЕЙ игрового времени ([`Door::phase_at`]) — оригинал доводит её
    /// кадровым `sub_427EE0`, у порта тот же линейный ход свёрнут в формулу.
    pub phase_from: f32,
    /// Целевая фаза `+2204` (`sub_426BD0`), `0.0` — закрыто, `1.0` — открыто.
    pub target: f32,
    /// Игровой момент старта движения `+2208` (`sub_426BD0`).
    pub move_started: f32,
    /// Сколько фаза едет РЕАЛЬНЫМ временем — `|Δфазы| × длительность клипа`
    /// ([ДИЗ `sub_426BD0`: возврат `duration × |target − phase|`]; [ПСК `sub_427EE0`],
    /// подтверждён дизассемблером 0x427F5F..0x427F70: `u = (now − start) / (|Δ|·duration)`).
    pub move_seconds: f32,
}

impl Door {
    /// ≙ фаза `+2200` такой, какой её доводит кадровый `sub_427EE0` ([ПСК],
    /// подтверждён дизассемблером 0x427F5F..0x428019): фаза линейно идёт от `phase_from`
    /// к `target` за `move_seconds` игровых секунд и в момент `u ≥ 1` защёлкивается в
    /// цель. Формула — тот же линейный ход без покадровой записи; расхождение меньше
    /// кадра: оригинал отвечает фазой последнего тика, эта — точным значением на `now`.
    #[must_use]
    pub fn phase_at(&self, now: f32) -> f32 {
        if self.move_seconds <= 0.0 || now >= self.move_started + self.move_seconds {
            self.target
        } else {
            let u = (now - self.move_started) / self.move_seconds;
            self.phase_from + u * (self.target - self.phase_from)
        }
    }

    /// ≙ `DynObject::SetAnim` (`sub_426BD0`): поставить цель фазы с момента
    /// `now`. Гейты те же: клип короче `0.001` — движения нет (у оригинала такой объект
    /// вообще перестаёт быть дверью, `sub_4364D0`; у порта остаётся хвостовое окно
    /// KDR-90, а фаза встаёт в ноль — `else *(this+2200) = 0`), `|Δфазы| ≤ 0.001` —
    /// движение не заводится и состояние фазы не трогается. Возврат — сколько ехать,
    /// `|Δ| × клип` (тот же возврат, из которого `sub_426740` собирает дедлайн
    /// `t + … + 0.2`).
    ///
    /// `pub(crate)` — та же арифметика нужна ЛИФТУ (`ElevatorProperty::Toggle`
    /// `sub_437920` ведёт фазу тем же `SetAnim`, скена `use_lift` зовёт её отсюда), а
    /// второй копии формулы заводить нельзя.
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

/// Every door of one level, plus the cells each of them governs.
///
/// **The name is narrower than the contents: this is every object that blocks its hexes** — the
/// registry admits barrels, crates, bins and furniture on exactly the same flag it admits doors on,
/// and the engine treats them alike (see [`DoorCells`]). Read `Doors` as "the level's
/// passage-blocking objects" everywhere below; the type keeps its name only because renaming it
/// would touch files this change is not allowed to.
///
/// The constructor `sub_436100` (`0x436100`) seals a newly built owner: registry `+44` gets
/// `closed`, registry `+56` gets `open`. This port drives only the first (the second is empty on
/// shipped data — module doc), so every door starts SHUT.
///
/// **The shipped grids do NOT already spell that.** An earlier version of this comment claimed the
/// door cells' authored edge costs were the closed ones; measurement says the opposite — 6398 of
/// the corpus's 7251 blocked hexes are fully passable in all six directions as the file writes
/// them. The `.grid` is not the final word: the level loader reads it verbatim, and only then does
/// each entity's constructor overwrite its own cells. That post-load pass is [`Doors::seal_all`],
/// and its absence is what let the special forces walk through a shut door in the `r4` live run —
/// and, on the same evidence, what let a drone park itself under a garbage bin. "The data says
/// those cells are passable" was true of the FILE and false of the game.
#[derive(Debug, Clone, Default)]
pub struct Doors {
    cells: DoorCells,
    doors: BTreeMap<String, Door>,
    /// ≙ the global `std::set<string>` behind `sub_57A760` (`dword_710EE8`) — the names of
    /// the objects that have already been opened once. See [`Doors::was_used`].
    used: BTreeSet<String>,
}

impl Doors {
    #[must_use]
    pub fn from_grid(grid: &Grid) -> Self {
        let cells = DoorCells::from_grid(grid);
        Doors::with_cells(cells)
    }

    /// Без исключений — [`Self::from_grid_admitting_excluding`] с пустым
    /// множеством дверей. Живая сцена зовёт исключающий конструктор (баг владельца #7).
    #[must_use]
    pub fn from_grid_admitting(grid: &Grid) -> Self {
        let cells = DoorCells::from_grid_admitting(grid);
        Doors::with_cells(cells)
    }

    /// С исключением дверей (баг владельца #7, 2026-09-24):
    /// `door_placements` — имена РАЗМЕЩЕНИЙ-дверей этой карты (в нижнем регистре,
    /// как их собирает сцена из [`crate::logic::objects::LevelObject::is_door`]);
    /// расширенная рука таких имён не берёт. Флагированная рука (правило оригинала)
    /// не фильтруется вовсе.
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

    /// **Баг владельца #6b: псевдоним имени размещения.** Реестр оригинала
    /// ключеван ИМЕНЕМ РАЗМЕЩЕНИЯ (`sub_532750` сортирует блок свойств по `ManObjName`, а
    /// употребление ищет сущность по имени размещения, `sub_42D340`) — у `depot01a`
    /// (`use=uo_backdoor, usekey=picklock`) клетки находятся ВСЕГДА, и решётка каморки
    /// вскрывается отмычкой в любой заход. Реестр ПОРТА собран из `.grid`-имён: клетка
    /// решётки несёт `ManObjName:griddoor`, имени `depot01a` в реестре нет — и клик отказывал
    /// «no use property» (run.log:4983). Фикс: сцена трассирует след каждого `use`-размещения
    /// (та же AABB-машина, что у destruct) и регистрирует НАЙДЕННОЕ МНОЖЕСТВО — пересечённое с
    /// клетками, уже состоящими в реестре, — ДОПОЛНИТЕЛЬНО под именем размещения.
    ///
    /// Это ПСЕВДОНИМ существующих клеток, не новый допуск: клетки уже запечатаны
    /// [`Self::seal_all`] под своим grid-именем, корпусной состав реестра не растёт.
    /// Имя размещения == grid-имя (`door_02`↔`door_02`) — холостой вызов (`false`):
    /// пересечение и так лежит под этим именем. Состояние алиаса рождается закрытым
    /// (`sub_436100`), клип ему даст `max_clip_seconds` размещения.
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

    /// Shuts every door's own cells right after the level is built — the tail of the entity
    /// constructor `sub_436100` (`0x436100`, `0x43623B`–`0x43626F`), which looks its cells up in
    /// registry `dword_70FC4C+44` (`sub_429C70`, `0x429C70`) and hands them to `sub_437170`
    /// (`0x437170`) with the flag `0`, i.e. SHUT.
    ///
    /// Proved by disassembly: `push 0; lea ebx, [edi+8]; push ebx; lea ecx, [esi+0x2c];
    /// call 0x429c70; push eax; push esi; call 0x437170`. The write is unconditional — the shut
    /// path of `sub_437170` carries none of the open path's guards.
    ///
    /// This runs AFTER the `.grid`'s costs have been loaded and after
    /// [`super::hex::seal_solid_hexes`], and it overwrites both, which is the whole point: the
    /// file's edge costs for a door hex are not final (see this type's doc for the 6398-of-7251
    /// measurement). Ordering is load → seal → `seal_all` → any `PassField::compute`, so the very
    /// first path anybody plots already sees the doors shut.
    ///
    /// Doors already flagged open are skipped, so a stray second call cannot re-shut what a blast
    /// has blown open. At load nothing is open yet, so at the only call site this is every door.
    ///
    /// **Every registered object, not only the ones named like doors.** The original runs this
    /// constructor for each placement whose name is in registry `+44`, and that registry is full of
    /// bins, crates and furniture (see [`DoorCells`]). Narrowing this to names containing "door"
    /// would reproduce the old bug mirrored: 223 hexes get sealed on `h_house`, only one of which
    /// is `door4`'s.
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
    /// Запомнить за именем наибольшую из длительностей клипа. Детали одной двери
    /// — это несколько placements с одним `Name`, у каждой своя дорожка; оригинал берёт
    /// МАКСИМУМ по деталям (`sub_426740`: `cmovbe` в цикле), поэтому и здесь `max`.
    /// Имена вне реестра молча игнорируются: не дверь — не едет.
    pub fn max_clip_seconds(&mut self, name: &str, seconds: f32) {
        if let Some(door) = self.doors.get_mut(&name.to_ascii_lowercase()) {
            door.clip_seconds = door.clip_seconds.max(seconds);
        }
    }

    /// «дверь едет» — часы ещё не дошли до дедлайна. Ровно предикат
    /// `UseActivity::Update` (`sub_5BB470`): занят, пока `deadline > game_time`, —
    /// в самый момент дедлайна уже свободен.
    #[must_use]
    pub fn moving(&self, name: &str, now: f32) -> bool {
        self.doors
            .get(&name.to_ascii_lowercase())
            .is_some_and(|door| now < door.moving_until)
    }

    /// ≙ `Entity::ForceOpen` (`sub_4368E0`) composed with `DoorProperty::ForceOpen`
    /// (`sub_426660`) and `sub_4370A0`: set the bool, write the cells open, latch the persistent
    /// flag.
    ///
    /// Answers `false` — changing nothing — when the door is unknown or `forced` is already set,
    /// which is the original's own guard (`byte(base+400) == 0`) and is what keeps one explosion
    /// from re-opening the same door on every body it damages.
    ///
    /// The original has a second condition, `byte(base+401) != 0`, an object-data bit meaning
    /// "a blast may break this one". Its source property is unresolved (see [`LIMITS`]), so this
    /// port opens every door it reaches instead of some of them.
    ///
    /// Окно движения взрыв не заводит — и это оригинал, а не упрощение:
    /// кадровый обход `Entity::UpdateAnims` пропускает форсированную дверь целиком
    /// ([ДИЗ 0x43712D: `cmp byte ptr [ebx+0x190], 0; jne` — гейт `+400` стоит ДО цикла]),
    /// так что `moving_until` здесь не трогается.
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

    /// ≙ `Entity::Toggle` (`sub_4370F0`) composed with `DoorProperty::Toggle` (`sub_426740`) and
    /// `sub_4370A0`: flip the object's own bool and rewrite its cells to match. **This is the path
    /// the player uses** — the click chain in this module's doc ends here.
    ///
    /// Answers `None` when no such object is registered (`sub_4370F0`'s `test ecx, ecx / je` arm,
    /// which returns its argument untouched when the entity carries no property), and `Some(open)`
    /// with the NEW state otherwise.
    ///
    /// Three differences from [`Self::force_open`], all of them read off the disassembly rather
    /// than chosen:
    ///
    /// * `force_open` latches `forced` and refuses to run twice. `sub_4370F0` does not touch
    ///   `+400` and does not test it, so a toggled door may be toggled again for ever;
    /// * `force_open` always opens. This inverts, so it can SHUT a door too — the original's own
    ///   `DoorProperty::Toggle` is a plain `v2 = !*(prop + 8)` before it calls `sub_4370A0`;
    /// * `force_open` is reached from an explosion, this from a use command.
    ///
    /// Both end in the same [`write_edges`], because `sub_437170` is the only writer of a hex's
    /// stored edge costs in the whole binary (module doc).
    ///
    /// Как у оригинала, вызов ВОЗВРАЩАЕТ длительность движения — дедлайн
    /// `t + max(длительность_детали × |Δфазы|) + 0.2` ([ДИЗ 0x4267CF..0x4267E8], хвост
    /// `0.2` — [ДАН 0x6833C0]) — и этот порт теперь его несёт: `moving_until` получает
    /// `now + |Δ|·клип + MOVE_TAIL_SECONDS`, а [`Doors::moving`] отвечает на него до
    /// истечения. Δ теперь НАСТОЯЩАЯ фазовая дистанция — `toggle` ≙
    /// `sub_426B50` (`SetAnim(1 − round(фаза), t)`), так что перезаезд недоезжавшей двери
    /// (фаза 0.5) занимает полклипа, как у оригинала; KDR-90-овская Δ=1 осталась верной
    /// только для хода с края. Потребителя дедлайна на КЛИКЕ нет — `UseActivity` не
    /// портирована (M8), окно видно в [`Doors::moving`] и в трассе.
    ///
    /// Порядок операций сохранён буквально ([ДИЗ 0x426754 → 0x4267CA]): флип флага, окно
    /// движения, рёбра — рёбра НЕ ждут конца окна.
    pub fn toggle(&mut self, name: &str, grid: &mut Grid, now: f32) -> Option<bool> {
        let key = name.to_ascii_lowercase();
        let door = self.doors.get_mut(&key)?;
        door.open = !door.open;
        // ≙ sub_426B50: `SetAnim(1.0 - round(фаза), t)` — флаг состояния на фазу не влияет.
        let target = 1.0 - door.phase_at(now).round();
        door.start_move(target, now);
        write_edges(grid, self.cells.cells(&key), door.open);
        Some(door.open)
    }

    /// ≙ `DoorProperty::SetOpen` (`sub_426670`, слот 4) — состояние ставится ЯВНО, а не
    /// инвертируется, и возврат — длительность движения в секундах
    /// `|Δфазы| × clip_seconds + MOVE_TAIL_SECONDS`. Так зовёт скрипт: `PoL::DoorAct::start`
    /// (`0x62FFA0`) кладёт `возврат − t` в `+24`, и `Timing::Door` его отсчитывает.
    /// Δ — настоящая фазовая дистанция до цели (`sub_426BD0`), так что вызов
    /// на полупереезде даёт полклипа.
    ///
    /// `None` — имени нет в реестре (у оригинала `0x62FFA0` тогда не трогает `+24`, и акт
    /// кончается на первом же update — вызывающий отвечает `0.0`). Рёбра, как и у
    /// оригинала, переписываются при любом ответе (`sub_4370A0` вне условных веток).
    /// Уже-в-нужном-состоянии: Δфазы = 0 (`|target − phase| < 0.001` в `sub_426BD0` не
    /// заводит движение), окно состоит из одного хвоста.
    pub fn set_open(&mut self, name: &str, grid: &mut Grid, open: bool, now: f32) -> Option<f32> {
        let key = name.to_ascii_lowercase();
        let door = self.doors.get_mut(&key)?;
        door.open = open;
        let seconds = door.start_move(f32::from(open), now) + MOVE_TAIL_SECONDS;
        write_edges(grid, self.cells.cells(&key), open);
        Some(seconds)
    }

    /// Диагностический шов: фаза двери `0..1` на показание `now` — то, чем
    /// `sub_427EE0` оригинала двигает дорожку (`время в дорожке = фаза × длительность`,
    /// [ДИЗ 0x428090/0x42805A..0x428069]). Фаза растёт по [`Door::phase_at`]; Consumer
    /// визуальной части — сцена, выбирающая ключи дорожки этим значением.
    #[must_use]
    pub fn phase(&self, name: &str, now: f32) -> Option<f32> {
        self.doors
            .get(&name.to_ascii_lowercase())
            .map(|door| door.phase_at(now))
    }

    /// ≙ the `+32 & 4` half of `Entity::IsUsableAndClosed` (`sub_436BC0`) crossed with this
    /// registry: **can the player click this object at all.**
    ///
    /// Two conditions, and both are needed:
    ///
    /// * the name is in [`DoorCells`], i.e. the `.grid` gave the entity a `DoorProperty` to
    ///   toggle (`sub_532750`, and §8 of `docs/audit/recon-doors-passability.md`);
    /// * the object's `.mllev` carries a non-empty `use` — that string is what
    ///   `DynObjectOldData::ReadVars` turns into the entity's `+32 & 4` bit, and its VALUE is the
    ///   caption key `sub_522080` looks up in `Scripts/Logic/str_res.txt` (`uo_wooddoor` →
    ///   «Деревянная дверь»). `h_house`'s `Door05`, the one placement that cuts that map in half,
    ///   carries `use uo_wooddoor` and passes both.
    ///
    /// `use_label` is [`crate::logic::objects::LevelObject::use_label`]; it is passed in rather
    /// than looked up here so this module keeps knowing nothing about `.mllev` documents.
    ///
    /// **The `&& property->IsClosed()` half of `sub_436BC0` is deliberately NOT here.** That
    /// conjunct belongs to the CURSOR CAPTION, not to the click: `sub_436BC0`'s only reader is
    /// `sub_522080`, which copies the object's caption out for `sub_567540` (the cursor/menu
    /// builder), so the original stops OFFERING a caption once the door is open. The click itself
    /// runs the default branch of `sub_567E20` and is gated by neither conjunct — an open door can
    /// be used again to shut it, which is [`Self::toggle`]'s whole point. Adding it here would
    /// forbid shutting.
    ///
    /// §A1 аудита 2026-09-28: у порта этот конъюнкт больше НИЧЕГО не гейтит — прежде им
    /// гейтись сам курсор (`usable_object_on_hex`/`usable_named_object` прятали ОТКРЫТЫЙ
    /// объект, и повторное вскрытие контейнера/закрытие двери были недостижимы). Подпись
    /// курсора («имя + use-метка») портом пока не рисуется вовсе (см.
    /// `cursor_hint_lines`: только тела), так что `is_closed` остаётся моделью конъюнкта
    /// без потребителя внутри сцены.
    #[must_use]
    pub fn is_usable(&self, name: &str, use_label: Option<&str>) -> bool {
        !self.cells.cells(name).is_empty()
            && use_label.is_some_and(|label| !label.trim().is_empty())
    }

    /// ≙ the `&& property->IsClosed()` half of `sub_436BC0` — **the CURSOR's half**, and only the
    /// cursor's.
    ///
    /// `sub_436BC0` has exactly one reader, `sub_522080`, and `sub_522080` has exactly one reader,
    /// `sub_567540` — the builder of the cursor's caption and menu (`recon-doors-open.md` §4). So
    /// the original stops OFFERING an object to the cursor the moment it is open, while the click
    /// itself ([`Self::is_usable`] plus `use_permission`) keeps working so the door can be shut
    /// again.
    ///
    /// A name this registry does not carry is not a door, and answering `false` for it keeps the
    /// caller from offering the cursor an object that has no state to be in.
    #[must_use]
    pub fn is_closed(&self, name: &str) -> bool {
        self.doors
            .get(&name.to_ascii_lowercase())
            .is_some_and(|door| !door.open)
    }

    /// ≙ `sub_57A7F0(sub_57A760(), name)`: has this object already been opened once?
    ///
    /// The original keeps a process-global `std::set<string>` (`dword_710EE8`, built lazily by
    /// `sub_57A5D0`) and `sub_566F50` answers "yes, you may" the moment the name is in it, before
    /// it looks at any key or at any stat. That is what lets a door you unlocked be shut and
    /// re-opened after its key has been destroyed.
    #[must_use]
    pub fn was_used(&self, name: &str) -> bool {
        self.used.contains(&name.to_ascii_lowercase())
    }

    /// ≙ `sub_57A960` (insert-if-absent) on that same set.
    ///
    /// ⚠️ **When the original inserts is UNRESOLVED.** The writer is `sub_56FE80`, a sibling slot
    /// of `sub_567E20` on the same class (same `+92` target name, same `+120` actor), and nothing
    /// in the corpus says which frame calls it. This port marks on a successful gate pass, because
    /// that is the only reading under which the mechanism is self-consistent: the key is destroyed
    /// on use (`sub_566F50`'s tail), so without the memo the second `U` on the same door — the one
    /// that shuts it — would answer `NeedKey` for a door the body just unlocked.
    pub fn mark_used(&mut self, name: &str) {
        self.used.insert(name.to_ascii_lowercase());
    }

    /// Which registered object governs the hex at `(x, y)`, if any — the port's stand-in for
    /// `sub_42D340`'s "find the entity this click landed on".
    ///
    /// The original picks the entity by RAY against its mesh and then looks its cells up by name;
    /// this port has no per-object pick geometry, so it goes the other way round, from the hex the
    /// cursor resolved to back to the name registered on it. Same registry
    /// (`dword_70FC4C+44`/[`DoorCells`]), opposite direction; recorded as a divergence.
    #[must_use]
    pub fn object_on_cell(&self, x: usize, y: usize) -> Option<&str> {
        self.cells
            .names()
            .find(|name| self.cells.cells(name).contains(&(x, y)))
    }
}

/// What [`use_permission`] answered, in the original's own order of decision.
///
/// The four failing variants differ only by which `str_res` line `sub_566F50` prints, but they are
/// kept apart rather than collapsed to a bool because the messages are the only thing a player
/// ever sees of this gate, and because a test that asserts "refused" without asserting WHY would
/// pass on the wrong branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseVerdict {
    /// The name is already in the used set — `sub_566F50` returns `1` before reading anything.
    AlreadyUsed,
    /// A `key(...)` matching `usekey` was found in this inventory slot. **The caller must destroy
    /// it**: `0x567220  mov eax,[ebx]; push 1; call [eax]` is the item's own deleting destructor,
    /// run right after `sub_51F650` unlinks it from the body. Messages `gf_key_used` and
    /// `open_success`, sound event `0x31`, plus the item's own use sound
    /// (`SndPlayer` slot 5 with the prototype's `+100`).
    KeyUsed { slot: usize },
    /// `wisdom > usewisdom` with a non-zero threshold: picked open. Sound `0x31`, message
    /// `open_success`.
    Hacked,
    /// `usewisdom == 0`: opens with no sound and no message at all (`0x56725E  test esi,esi; je`
    /// jumps straight past both). This is the ordinary unlocked door.
    Unlocked,
    /// `usekey` is set and the body carries no such key. Messages `gf_need_key`, then `open_fail`.
    NeedKey,
    /// No key is required and `wisdom <= usewisdom`. Messages `gf_no_wisdom`, then `open_fail`.
    NoWisdom,
    /// The object has no record at all (`sub_5232B0` returns `-1`, `0x567242  js`). Only
    /// `open_fail`.
    Refused,
}

impl UseVerdict {
    /// Whether the gate let the use through — `sub_566F50`'s own return value.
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

/// ≙ `sub_566F50` (`0x566F50`, 1515 bytes): **may this body open this object?**
///
/// The one gate between the click and [`Doors::toggle`]. Its answer does not merely allow or
/// forbid — it changes the activity mask the caller builds. `sub_567E20`, its only caller,
/// disassembled at `0x567E20`..`0x567EB2`:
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
/// The two masks differ in exactly one bit, `0x20000`, and `sub_5AE860` turns that bit into flag
/// `2` of the `UseActivity` it starts — the flag whose branch reaches `Entity::Toggle`. Every
/// other bit, including the whole walk-and-turn preamble, is identical. **So a refused use still
/// walks the body to the object; it just does not open it.** This port has no `UseActivity` and no
/// walk-to-object (both recorded in `oracle/KNOWN_DIVERGENCES.md`), so here the difference is
/// simply whether [`Doors::toggle`] runs.
///
/// # Order of decision, and the one trap in it
///
/// 1. `already_used` → [`UseVerdict::AlreadyUsed`], before anything is read;
/// 2. `use_key` non-empty → scan the body's keys for that exact name
///    (`sub_520630(person, it, 8, 128)`: the iterator is filtered by item CATEGORY MASK `128`, the
///    keys, and the comparison is against the item prototype's own name at `+8`);
/// 3. **whether or not step 2 found a key**, fall through to the wisdom arm. Disassembled at
///    `0x567235`:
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
/// 4. failure names the key first: `gf_need_key` when `use_key` is set, else `gf_no_wisdom` when
///    the threshold is `>= 0`, and `open_fail` in every case.
///
/// The trap is step 3. A locked door whose key you do NOT carry is still offered to the wisdom
/// check, so a threshold of `0` would open every lock in the game for anybody — which is exactly
/// why the reader forces `150` onto a keyed object that authored none
/// ([`crate::logic::objects::KEY_ONLY_WISDOM`]). The two halves only make sense together.
///
/// `use_wisdom` here is `-1` for "this port found no `.mllev` record for the name", matching what
/// `sub_5232B0` returns in that case.
///
/// `keys_carried` yields `(slot, key name)` for the body's `key(...)` items and nothing else — the
/// caller does the category filtering the original's iterator mask does.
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
