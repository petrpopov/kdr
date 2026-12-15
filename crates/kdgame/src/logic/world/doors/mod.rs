//! Двери и лифты: рёбра гексов, которые используемый объект переписывает при открытии/закрытии
//! (взрыв и команда использования игрока).
//!
//! Снято дизассемблером:
//!
//! * `sub_437170` (`0x437170`) — единственный писатель шести рёбер гекса: `0` при открытии, `100`
//!   при закрытии, на своём ребре и встречном соседа `(d + 3) % 6`; без соседней клетки пишет `100`
//!   на своё ребро даже при открытии (`0x437275`);
//! * `sub_4370A0` (`0x4370A0`) — обёртка объекта: два вызова `sub_437170` с противоположными
//!   флагами на двух реестрах клеток по одному имени;
//! * конструктор `sub_436100` (`0x436100`, хвост `0x43623B`–`0x43626F`) гонит обёртку на каждой
//!   двери при сборке уровня: закрытая дверь получает рёбра от конструктора, а не из `.grid`
//!   ([`Doors::seal_all`]);
//! * `sub_4368E0` (`Entity::ForceOpen`) зовёт только `sub_430BD0` (урон взрыва): рядом взорвалось —
//!   дверь выбита.
//!
//! Второй триггер — клик ([`Doors::toggle`]). Hex-Rays печатает указатель свойств владельца то как
//! `+ 392)`, то как `*(this + 98)`; только вторая форма показывает `sub_4370F0` (`Entity::Toggle`),
//! `sub_4367F0` (`SetOpen`), `sub_436BC0` (`IsUsableAndClosed`), `sub_436990` (`HasProperty`):
//! грепом по первой форме вызывающих не найти.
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
//! Второго канала проходимости нет: `Entity::ForceOpen` (`0x4368E0`) пишет те же рёбра и
//! сохраняемый байт `+400` (читают сериализация и гейт этажа лифта `sub_4372B0`).
//!
//! Не воспроизведено (`crate::logic::doors::LIMITS`): побочки `usekey`/`usewisdom` (`sub_566F50`
//! — [`use_permission`] с [`crate::logic::objects::KEY_ONLY_WISDOM`]; строки
//! `gf_key_used`/`open_success`/`gf_need_key`/`gf_no_wisdom`/ `open_fail` идут в лог, звуки
//! `0x30`/`0x31` и ключа нет); охрана открывающего пути `sub_437170` (`sub_43A950(cell) == 0 &&
//! cell.room != neighbour.room` пропускает запись): в `.grid` нет id комнаты (закрытие без охраны,
//! точное).
//!
//! Второй реестр клеток (`dword_70FC4C+56`, `sub_4370A0` в противофазе) пуст на данных:
//! `sub_532750` заполняет его при `prop+16 != 0 && prop+32 != 0`, а `prop+32`
//! ([`crate::logic::grid::HexProperty::maneuver_dynamic_maneuverability`]) нулевой во всех 31 сетке
//! (`tests/logic_grid.rs`). `sub_532750` (`00532750_sub_532750.c`): `+16`/`+32` — два байта
//! `DynamicManeurability` (`istream >>`, `v != 0` по `0x533F..`); реестр A = `+16 != 0 && +32 ==
//! 0`, B = оба, C (`+17`, `DynHeight`) по `HeightObjName` на `+36`. Нефлагированные блоки с
//! непустым `ManObjName` (`GarbageSack01`, `CartonBox_08`, `TechBox_04`/`WoodBox_07` в Freezone)
//! оригинал не принимает нигде, и клетки остаются проходимыми ровно так, как их цены записал
//! редактор: проходимость решают только цена ребра (`>= 80`, `sub_55C3F0`/`sub_55AC80`) и
//! занятость сущностью, третьего источника в обходе нет {ДИЗ}. Порт повторяет это: реестр —
//! [`DoorCells::from_grid`], без расширения «мебель по имени».
//!
//! Запечатывает реестр не загрузчик, а конструктор владельца `sub_436100`: по одному на
//! размещение `.mllev` с именем. Имя `.grid` без размещения (`door_main1..4`/`door_entrance1..2`
//! `police_dept`, `cbdoor` `radar`, `object03..14` `h_house`) владельца не имеет и остаётся таким,
//! каким его оставил редактор — открытым проёмом ([`Doors::seal_owned`]).

use crate::logic::grid::{Grid, EDGES};
use crate::logic::hex;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

/// Edge cost `sub_437170` writes for an open edge.
pub const OPEN_COST: i32 = 0;

/// Edge cost for a shut edge; above [`hex::MOVE_BLOCK_THRESHOLD`], so a shut door is a wall to the pathfinder.
pub const SHUT_COST: i32 = 100;

/// Хвост возврата `DoorProperty::Toggle`/`SetOpen`: «пять кадров запаса» после того, как все детали
/// доехали. `0x4267DB addss xmm0, [0x6833c0]` в `sub_426740` (тот же шаг в `sub_426670`) {ДИЗ};
/// по `0x6833C0` лежит `cd cc 4c 3e` = `0.2` {ДАН}. Дедлайн = `t + max(длительность_детали × |Δфазы|) + 0.2`
pub const MOVE_TAIL_SECONDS: f32 = 0.2;

/// Наибольшее значение ползунка YOLO `port.yolo.door_speed`, в процентах.
pub const DOOR_SPEED_MAX_PERCENT: i64 = 400;

thread_local! {
    /// Подмена для тестов одного потока: перекрывает и выключатель YOLO, и реестр. В игре `None`.
    static DOOR_SPEED_OVERRIDE: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}

/// Шов тестов: закрепить ответ [`door_speed_percent`] для ТЕКУЩЕГО потока (`None` — снять).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn set_thread_door_speed(forced: Option<i64>) {
    DOOR_SPEED_OVERRIDE.with(|cell| cell.set(forced));
}

/// Скорость дверей в процентах {ОТСТ решение владельца}: `100` (как у оригинала), пока YOLO mode выключен; иначе ключ [`crate::core::config::YOLO_DOOR_SPEED_KEY`], зажатый в `100..=`[`DOOR_SPEED_MAX_PERCENT`]. Читается при каждом старте хода двери — правка в окне настроек действует сразу. Лифты ([`Door::start_move`]) её не читают.
#[must_use]
pub fn door_speed_percent() -> i64 {
    if let Some(forced) = DOOR_SPEED_OVERRIDE.with(std::cell::Cell::get) {
        return forced.clamp(100, DOOR_SPEED_MAX_PERCENT);
    }
    if !crate::core::yolo::enabled() {
        return 100;
    }
    crate::core::config::registry_int(crate::core::config::YOLO_DOOR_SPEED_KEY)
        .clamp(100, DOOR_SPEED_MAX_PERCENT)
}

/// Клетки каждого проходо-блокирующего объекта: замена реестра `dword_70FC4C+44`, который
/// `sub_532750` (`0x532750`) строит при загрузке, с поиском по имени владельца (как `sub_4370A0`),
/// имена в нижнем регистре, как у `sub_532750`.
///
/// Не реестр дверей: оригинал берёт блок при `prop+16 != 0 && prop+32 == 0` (первый
/// [`HexProperty::height_dynamic_maneuverability`] взведён, второй
/// `maneuver_dynamic_maneuverability` нет); флаг — «проходимость динамическая», его ставят и
/// разрушаемой мебели (`h_house`: `trash01`–`03`, `cartonbox_01`–`10`, `sofa02`–`04`): движок
/// запечатывает её при сборке, взрыв освобождает. Данные (31 сетка, 6256 блоков): первый флаг у
/// 1944, второй `0` у всех (решает первый, второе условие оставлено как у `sub_532750`). Без
/// фильтра попали бы лифты и вся статика (2161 имя на 34033 гекса против 1797 на 7251). Одно имя
/// стоит на блоках обоих видов (788 случаев): флагированные — проём, нефлагированные — стена
/// (`Door4` `h_house`: блок 1 флагирован, 44 и 45 нет).
///
/// [`HexProperty::height_dynamic_maneuverability`]:
/// crate::logic::grid::HexProperty::height_dynamic_maneuverability
#[derive(Debug, Clone, Default)]
pub struct DoorCells {
    cells: BTreeMap<String, Vec<(usize, usize)>>,
}

impl DoorCells {
    /// Допуск оригинала: только `height_dynamic_maneuverability != 0 &&
    /// maneuver_dynamic_maneuverability == 0` (`sub_532750`) {ДИЗ}.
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
}

/// Переписывает шесть рёбер гекса и встречное ребро соседа: `sub_437170` (`0x437170`).
///
/// ```text
/// v19 = 100; if (open) v19 = 0;
/// *(neighbourBase + 4 * ((dir + 3) % 6) + 20) = v19;
/// *(thisCellEdge) = v19;
/// ```
///
/// Пишутся оба конца (иначе дверь стала бы односторонней стеной); таблица соседей `dword_703FB0` =
/// [`hex::neighbour`]. Без соседней клетки оригинал безусловно пишет `100` на своё ребро (`else` по
/// `0x437275`, `mov dword ptr [edi + esi], 0x64` вне `cmovne`): ребро за краем сетки остаётся
/// стеной и у открытой двери. Охрана открытого пути — в доке модуля.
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

/// Клетки лифта: третий реестр загрузчика (`sub_532750`, флаг `+17` `DynHeight`, ключ
/// `HeightObjName` на `+36`), параллельный [`DoorCells`]; правило рёбер своё: сравнение высот
/// ([`write_lift_edges`]), не 0/100.
///
/// Владелец — `ElevatorProperty` (vtable `0x6836F0`, ctor `sub_437550`; slot 3 `Toggle`
/// `sub_437920`, слот 6 `sub_4379C0` → `sub_437A10` «перестановка клеток между этажами»).
/// Перестановка `sub_437A10`: высота клеток платформы становится целевой (`a4` = Z дорожки, `owner+108 → +2436`, не «индекс этажа»),
/// затем по [`LiftEdge`] пишутся рёбра: открыто при разнице высот не больше допуска. Конструктор `sub_437550` зовёт её ОДИН РАЗ при создании: авторские рёбра платформы в `.grid` не годятся (у `freezone` платформа закрыта к земле и открыта к верхнему этажу). Лифты на 6 картах; на
/// `h_house` два блока `lift1`: `DynHeight:1` (платформа) и `0` (в реестр не входит).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiftGroup {
    /// `DynHeight:1`: платформа, высота клеток меняется вместе с лифтом.
    pub platform: Vec<(usize, usize)>,
    /// Рёбра между клеткой платформы и соседом ДРУГОГО блока свойств, в порядке загрузчика (`sub_532750`: на каждую клетку платформы шесть направлений, прямое и встречное ребро подряд).
    pub edges: Vec<LiftEdge>,
}

/// Одно направленное ребро записи лифта (`sub_437670`, тройка `{клетка, сосед, направление}`): индексы клеток сетки и направление от `from`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiftEdge {
    pub from: usize,
    pub to: usize,
    pub dir: usize,
}

/// Реестр лифтов карты: имя (нижний регистр, как ключ [`Doors`]) → [`LiftGroup`].
#[derive(Debug, Clone, Default)]
pub struct LiftCells {
    lifts: BTreeMap<String, LiftGroup>,
}

impl LiftCells {
    /// Собрать из сетки: клетка с `dynamic_height` и непустым `height_object_name` входит в платформу лифта своего имени.
    /// Клетка с `DynHeight:0` в реестр не попадает даже с именем ({ДИЗ sub_532750: вставка в карту лифтов под `if (*(v74 + 17))`}): на `battlemasters_factory` у дверей `DOOR08`/`DOOR09` такие клетки несут мусорные `HeightObjName:door08/door09`, и лифт без платформы перехватывал дверь.
    #[must_use]
    pub fn from_grid(grid: &Grid) -> Self {
        let mut lifts: BTreeMap<String, LiftGroup> = BTreeMap::new();
        for y in 0..grid.height {
            for x in 0..grid.width {
                let Some(name) = grid
                    .hex(x, y)
                    .and_then(|hex| grid.property_of(hex))
                    .filter(|property| {
                        property.dynamic_height && !property.height_object_name.is_empty()
                    })
                    .map(|property| property.height_object_name.to_ascii_lowercase())
                else {
                    continue;
                };
                let group = lifts.entry(name).or_default();
                group.platform.push((x, y));
                // Сосед из другого блока свойств даёт два ребра подряд ({ДИЗ sub_532750: `v88 != v129[4]`}).
                let Some(from) = grid.index(x, y) else {
                    continue;
                };
                for dir in 0..EDGES {
                    let Some(to) =
                        hex::neighbour(x, y, dir).and_then(|(nx, ny)| grid.index(nx, ny))
                    else {
                        continue;
                    };
                    if grid.hexes[to].property == grid.hexes[from].property {
                        continue;
                    }
                    group.edges.push(LiftEdge { from, to, dir });
                    group.edges.push(LiftEdge {
                        from: to,
                        to: from,
                        dir: hex::opposite(dir),
                    });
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

/// Переписать рёбра лифта под текущие высоты клеток (`sub_437A10`, вторая половина): для каждой записи [`LiftEdge`] оба конца должны быть «живыми» ({ДИЗ 0x437A10: флаг `+17` свойства ИЛИ `sub_43A950` ≠ 0}, т. е. клетка платформенная или не сплошная), иначе ребро остаётся авторским. Живая пара: [`OPEN_COST`], когда разница высот не больше [`LIFT_STEP_TOLERANCE`], иначе [`SHUT_COST`]; запись двусторонняя (своё ребро и встречное соседа).
///
/// Высоты не читаются со смещением: клетки к этому моменту обязана переставить [`move_lift_cells`]. Рёбра внутри платформы (один блок свойств) записей не имеют и остаются авторскими.
pub fn write_lift_edges(grid: &mut Grid, edges: &[LiftEdge]) {
    let alive = |grid: &Grid, index: usize| {
        let hex = &grid.hexes[index];
        grid.property_of(hex)
            .is_some_and(|property| property.dynamic_height)
            || !hex::hex_is_solid(hex)
    };
    for edge in edges {
        if !alive(grid, edge.from) || !alive(grid, edge.to) {
            continue;
        }
        let gap = (grid.hexes[edge.from].center[2] - grid.hexes[edge.to].center[2]).abs();
        let cost = if gap <= LIFT_STEP_TOLERANCE {
            OPEN_COST
        } else {
            SHUT_COST
        };
        grid.hexes[edge.from].costs[edge.dir] = cost;
        grid.hexes[edge.to].costs[hex::opposite(edge.dir)] = cost;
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
    /// `u32 nTrans; nTrans×{t,xyz}; u32 nAngles; nAngles×{t,quat}` (`Door_02` = 3.3333 с) {ДАН}.
    /// Пишет сцена при загрузке; `0.0` — данных нет (едет только [`MOVE_TAIL_SECONDS`]).
    pub clip_seconds: f32,
    /// Игровой момент, до которого дверь «едет»: дедлайн, который оригинал возвращает из
    /// `DoorProperty::Toggle`/`SetOpen` и кладёт в `UseActivity+0x18` (`sub_5BB470`, {ДИЗ 0x5BB4CF}) и в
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
    /// Байт `+2196` (`sub_426BD0` взводит, `sub_427EE0` гасит): анимация движения идёт, и кадр, на котором она дойдёт до цели, переключит звук объекта на конечный слот ([`Doors::take_settled`]).
    pub animating: bool,
    /// Сколько фаза едет реальным временем: `|Δфазы| × длительность клипа`
    /// ({ДИЗ `sub_426BD0`: возврат `duration × |target − phase|`}; {ПСК `sub_427EE0`},
    /// подтверждено дизассемблером 0x427F5F..0x427F70: `u = (now − start) / (|Δ|·duration)`).
    pub move_seconds: f32,
}

impl Door {
    /// Фаза `+2200`, какой её доводит `sub_427EE0` ({ПСК}, дизассемблер 0x427F5F..0x428019): линейно от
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

    /// `DynObject::SetAnim` (`sub_426BD0`): цель фазы с момента `now`; возврат — `|Δ| × клип` (из
    /// него `sub_426740` собирает дедлайн `t + … + 0.2`). Клип короче `0.001`: движения нет
    /// (оригинал перестаёт считать объект дверью, `sub_4364D0`; порт оставляет хвостовое окно,
    /// `else *(this+2200) = 0`); `|Δфазы| ≤ 0.001`: движение не заводится. `pub(crate)`: та же
    /// арифметика у лифта (`ElevatorProperty::Toggle` `sub_437920`).
    pub(crate) fn start_move(&mut self, target: f32, now: f32) -> f32 {
        self.start_move_at_speed(target, now, 100)
    }

    /// [`Self::start_move`] со створкой, едущей `speed_percent`/100 быстрее (YOLO [`door_speed_percent`]): делится только время хода, хвост [`MOVE_TAIL_SECONDS`] остаётся. `100` — ровно арифметика оригинала.
    pub(crate) fn start_move_at_speed(&mut self, target: f32, now: f32, speed_percent: i64) -> f32 {
        let phase = self.phase_at(now);
        let delta = (target - phase).abs();
        let mut ride = 0.0_f32;
        if self.clip_seconds >= 0.001 {
            if delta > 0.001 {
                ride = delta * self.clip_seconds;
                if speed_percent != 100 {
                    ride *= 100.0 / speed_percent.clamp(100, DOOR_SPEED_MAX_PERCENT) as f32;
                }
                self.phase_from = phase;
                self.target = target;
                self.move_seconds = ride;
                self.move_started = now;
                self.animating = true;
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
/// Имя шире содержимого: все блокирующие объекты (бочки, ящики, мебель наравне с дверьми,
/// [`DoorCells`]). Конструктор `sub_436100` (`0x436100`) запечатывает владельца: реестр `+44`
/// получает `closed`, `+56` `open`; порт ведёт только первый (второй пуст), все двери стартуют
/// закрытыми. Рёбра в `.grid` не «закрытые» (6398 из 7251 блокированных гексов проходимы во все
/// стороны): загрузчик читает как есть, затем конструкторы переписывают ([`Doors::seal_all`]),
/// иначе спецназ проходил бы через закрытую дверь.
#[derive(Debug, Clone, Default)]
pub struct Doors {
    cells: DoorCells,
    doors: BTreeMap<String, Door>,
    /// `std::set<string>` за `sub_57A760` (`dword_710EE8`): имена уже открывавшихся объектов ([`Doors::was_used`]).
    used: BTreeSet<String>,
    /// Имена размещений, зарегистрированные поверх клеток grid-имени ([`Doors::alias_cells`]): один физический объект под двумя именами, состояние у них одно ([`Doors::sync_twins`]).
    aliases: BTreeSet<String>,
    /// Позы створок для лучей видимости/огня/курсора ([`Doors::cached_poses`]).
    poses: PoseCache,
}

/// Мировая матрица куска створки и обратная к ней.
pub type PartPose = (glam::Mat4, glam::Mat4);

/// Кеш поз деталей одной сцены: на деталь — фаза (биты `f32`), для которой посчитано, и матрицы её кусков. Ключ — сама фаза, поэтому писателей состояния дверей (`set_open`, `toggle`, `force`, ход часов) отслеживать не нужно: сменилась фаза — пересчёт. Клон реестра начинает с пустого кеша.
#[derive(Debug, Default)]
struct PoseCache(std::cell::RefCell<Vec<Option<PoseEntry>>>);

/// Фаза (биты `f32`) и позы кусков, посчитанные для неё.
type PoseEntry = (u32, std::rc::Rc<[PartPose]>);

impl Clone for PoseCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static GET_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Doors {
    /// Позы кусков детали номер `part` из `parts` деталей сцены в фазе `phase`: из кеша, если фаза та же бит в бит, иначе `build` и запоминание. `build` обязан быть чистой функцией детали и фазы.
    pub fn cached_poses(
        &self,
        part: usize,
        parts: usize,
        phase: f32,
        build: impl FnOnce() -> Vec<PartPose>,
    ) -> std::rc::Rc<[PartPose]> {
        let bits = phase.to_bits();
        let mut entries = self.poses.0.borrow_mut();
        if entries.len() != parts {
            entries.clear();
            entries.resize(parts, None);
        }
        if let Some((cached_bits, poses)) = entries.get(part).and_then(Option::as_ref) {
            if *cached_bits == bits {
                return std::rc::Rc::clone(poses);
            }
        }
        let poses: std::rc::Rc<[PartPose]> = build().into();
        if let Some(slot) = entries.get_mut(part) {
            *slot = Some((bits, std::rc::Rc::clone(&poses)));
        }
        poses
    }
}

impl Doors {
    /// Реестр объектов уровня по правилу оригинала ([`DoorCells::from_grid`]).
    #[must_use]
    pub fn from_grid(grid: &Grid) -> Self {
        let cells = DoorCells::from_grid(grid);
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
                        animating: false,
                    },
                )
            })
            .collect();
        Doors {
            cells,
            doors,
            used: BTreeSet::new(),
            aliases: BTreeSet::new(),
            poses: PoseCache::default(),
        }
    }

    /// Псевдоним имени размещения: реестр оригинала ключуется именем размещения (`sub_532750`
    /// сортирует по `ManObjName`, использование ищет сущность по имени размещения, `sub_42D340`; у
    /// `depot01a` (`use=uo_backdoor, usekey=picklock`) клетки находятся всегда).
    ///
    /// Реестр порта собран из `.grid`-имён (`ManObjName:griddoor`), поэтому сцена трассирует след
    /// каждого `use`-размещения и регистрирует найденные клетки (пересечённые с реестром) ещё и под
    /// именем размещения. Это псевдоним существующих (уже запечатанных, [`Self::seal_all`]) клеток;
    /// имя == grid-имя (`door_02`) — холостой вызов (`false`). Состояние рождается закрытым
    /// (`sub_436100`), клип — `max_clip_seconds` размещения.
    pub fn alias_cells(&mut self, name: &str, cells: &[(usize, usize)]) -> bool {
        if !self.cells.insert_alias(name, cells.to_vec()) {
            return false;
        }
        let key = name.to_ascii_lowercase();
        self.aliases.insert(key.clone());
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
                animating: false,
            },
        );
        true
    }

    /// Закрывает клетки каждой двери сразу после сборки уровня: хвост конструктора `sub_436100`
    /// (`0x436100`, `0x43623B`–`0x43626F`): клетки из реестра `dword_70FC4C+44` (`sub_429C70`,
    /// `0x429C70`) отдаются `sub_437170` (`0x437170`) с флагом `0` (SHUT; у закрытия `sub_437170`
    /// нет охран открытия).
    ///
    /// Дизассемблер: `push 0; lea ebx, [edi+8]; push ebx; lea ecx, [esi+0x2c]; call 0x429c70; push
    /// eax; push esi; call 0x437170`; запись безусловна (у закрытия нет охран открытия). Порядок:
    /// загрузка `.grid` → [`crate::logic::hex::seal_solid_hexes`] → `seal_owned` → любой
    /// `PassField::compute`; перезаписывает обе. Уже открытые двери пропускаются (повторный вызов
    /// не закроет выбитую). Все зарегистрированные объекты, не только «дверные»: оригинал гоняет
    /// конструктор для каждого размещения реестра `+44`, на `h_house` запечатывается 223 гекса,
    /// `door4` лишь один.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn seal_all(&self, grid: &mut Grid) {
        self.seal_owned(grid, |_| true);
    }

    /// То же, что [`Self::seal_all`], но только для имён, у которых есть владелец: конструктор
    /// `sub_436100` гонится по размещениям `.mllev`, а не по именам `.grid` {ДИЗ 0x436100}. Имя
    /// реестра без размещения (`door_main1` `police_dept`, `cbdoor` `radar`) никто не запечатывает:
    /// проём остаётся открытым, как в сетке редактора. `owned` — «есть размещение с этим именем»
    /// (имя в нижнем регистре, как ключ реестра).
    pub fn seal_owned(&self, grid: &mut Grid, owned: impl Fn(&str) -> bool) {
        for (name, door) in &self.doors {
            if door.open || !owned(name) {
                continue;
            }
            write_edges(grid, self.cells.cells(name), false);
        }
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Door> {
        #[cfg(test)]
        GET_CALLS.set(GET_CALLS.get() + 1);
        // Ключи реестра в нижнем регистре; имена короче 64 байт приводятся на стеке, без выделения (вызывается на каждую деталь каждого луча).
        let bytes = name.as_bytes();
        if bytes.len() <= 64 {
            let mut buffer = [0u8; 64];
            let lowered = &mut buffer[..bytes.len()];
            lowered.copy_from_slice(bytes);
            lowered.make_ascii_lowercase();
            // `make_ascii_lowercase` не ломает UTF-8: меняются только байты ASCII.
            return std::str::from_utf8(lowered)
                .ok()
                .and_then(|key| self.doors.get(key));
        }
        self.doors.get(&name.to_ascii_lowercase())
    }

    #[must_use]
    pub fn cells(&self) -> &DoorCells {
        &self.cells
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.doors.len()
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

    /// Кадровая доводка `sub_427EE0` (из `Entity::UpdateAnims` `sub_437120`): объекты, чья анимация движения дошла до цели к моменту `now`, с конечной фазой. Флаг [`Door::animating`] гаснет — каждый объект отвечает один раз за движение. Выбитую дверь `sub_437120` не обходит ({ДИЗ 0x43712D}: гейт `+400`), её движение не доводится.
    pub fn take_settled(&mut self, now: f32) -> Vec<(String, f32)> {
        self.doors
            .values_mut()
            .filter(|door| {
                door.animating && !door.forced && now >= door.move_started + door.move_seconds
            })
            .map(|door| {
                door.animating = false;
                (door.name.clone(), door.target)
            })
            .collect()
    }

    /// `Entity::ForceOpen` (`sub_4368E0`) с `DoorProperty::ForceOpen` (`sub_426660`) и
    /// `sub_4370A0`: ставит bool, открывает клетки, защёлкивает сохраняемый флаг.
    ///
    /// `false` без изменений, если двери нет или `forced` взведён (охрана `byte(base+400) == 0`:
    /// взрыв не открывает ту же дверь заново на каждом теле). Вторую охрану `byte(base+401) != 0`
    /// («взрыв может это сломать») порт не повторяет: источник свойства не найден (`LIMITS`),
    /// открываются все достигнутые. Окно движения взрыв не заводит (оригинал: `Entity::UpdateAnims`
    /// пропускает форсированную дверь, {ДИЗ 0x43712D: `cmp byte ptr [ebx+0x190], 0; jne`, гейт
    /// `+400` до цикла}); `moving_until` не трогается.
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
        self.sync_twins(&key, grid);
        true
    }

    /// `Entity::Toggle` (`sub_4370F0`) с `DoorProperty::Toggle` (`sub_426740`) и `sub_4370A0`:
    /// переворачивает bool объекта и переписывает клетки; путь игрока (цепочка клика из доков
    /// модуля).
    ///
    /// `None`, если объекта нет (`test ecx, ecx / je` в `sub_4370F0` возвращает аргумент как есть),
    /// иначе `Some(open)` с НОВЫМ состоянием. Отличия от [`Self::force_open`]: тот защёлкивает
    /// `forced` (дважды не срабатывает) и всегда открывает, `sub_4370F0` `+400` не трогает (`v2 =
    /// !*(prop + 8)`: можно и закрыть); тот от взрыва, этот от команды.
    ///
    /// Дедлайн `t + max(длительность_детали × |Δфазы|) + 0.2` ({ДИЗ 0x4267CF..0x4267E8}, хвост
    /// `0.2` {ДАН 0x6833C0}): `moving_until = now + |Δ|·клип + MOVE_TAIL_SECONDS`
    /// ([`Doors::moving`]). Δ — настоящая фазовая дистанция: `toggle` ≙ `sub_426B50` (`SetAnim(1 −
    /// round(фаза), t)`), недоехавшая дверь (0.5) занимает полклипа; потребителя на клике нет
    /// (`UseActivity` не портирована). Порядок сохранён {ДИЗ 0x426754 → 0x4267CA}: флип, окно
    /// движения, рёбра (не ждут конца окна). Оба пути кончаются в [`write_edges`] через
    /// `sub_4370A0`: рёбра пишет только `sub_437170`.
    pub fn toggle(&mut self, name: &str, grid: &mut Grid, now: f32) -> Option<bool> {
        let key = name.to_ascii_lowercase();
        let door = self.doors.get_mut(&key)?;
        door.open = !door.open;
        // `sub_426B50`: `SetAnim(1.0 - round(фаза), t)`; флаг состояния на фазу не влияет.
        let target = 1.0 - door.phase_at(now).round();
        door.start_move_at_speed(target, now, door_speed_percent());
        let open = door.open;
        write_edges(grid, self.cells.cells(&key), open);
        self.sync_twins(&key, grid);
        Some(open)
    }

    /// `DoorProperty::SetOpen` (`sub_426670`, слот 4): состояние ставится явно; возврат — `|Δфазы|
    /// × clip_seconds + MOVE_TAIL_SECONDS`. Так зовёт скрипт: `PoL::DoorAct::start` (`0x62FFA0`)
    /// кладёт `возврат − t` в `+24`, его отсчитывает `Timing::Door`. `None` — имени нет в реестре
    /// (`0x62FFA0` не трогает `+24`, акт кончается на первом update, вызывающий отвечает `0.0`).
    /// Рёбра переписываются при любом ответе (`sub_4370A0` вне условных веток); Δ — как у
    /// `sub_426BD0`; уже в нужном состоянии: Δфазы = 0 (`|target − phase| < 0.001` в `sub_426BD0`),
    /// окно из одного хвоста.
    pub fn set_open(&mut self, name: &str, grid: &mut Grid, open: bool, now: f32) -> Option<f32> {
        let key = name.to_ascii_lowercase();
        let door = self.doors.get_mut(&key)?;
        door.open = open;
        let seconds = door.start_move_at_speed(f32::from(open), now, door_speed_percent())
            + MOVE_TAIL_SECONDS;
        write_edges(grid, self.cells.cells(&key), open);
        self.sync_twins(&key, grid);
        Some(seconds)
    }

    /// Имена-близнецы `key`: другой реестровый объект на тех же клетках, один из пары — псевдоним ([`Self::alias_cells`]). Оригинал держит ОДИН объект на дверь, порт — две записи (grid-имя и имя размещения), и без общего состояния разрушение одного оставляло второй «закрытым».
    fn twins_of(&self, key: &str) -> Vec<String> {
        let mine = self.cells.cells(key);
        let key_is_alias = self.aliases.contains(key);
        self.doors
            .keys()
            .filter(|other| other.as_str() != key)
            .filter(|other| key_is_alias || self.aliases.contains(*other))
            .filter(|other| {
                self.cells
                    .cells(other)
                    .iter()
                    .any(|cell| mine.contains(cell))
            })
            .cloned()
            .collect()
    }

    /// Переносит состояние `key` (открытость, разрушение, движение) на близнецов и пишет рёбра их клеток, чтобы две записи одной двери никогда не расходились.
    fn sync_twins(&mut self, key: &str, grid: &mut Grid) {
        let twins = self.twins_of(key);
        let Some(source) = self.doors.get(key).cloned() else {
            return;
        };
        for twin in twins {
            if let Some(door) = self.doors.get_mut(&twin) {
                door.open = source.open;
                door.forced = source.forced;
                door.moving_until = source.moving_until;
                door.phase_from = source.phase_from;
                door.target = source.target;
                door.move_started = source.move_started;
                door.move_seconds = source.move_seconds;
                door.clip_seconds = door.clip_seconds.max(source.clip_seconds);
                write_edges(grid, self.cells.cells(&twin), source.open);
            }
        }
    }

    /// Дверь пройдена насквозь: открыта рукой/скриптом или выбита. Курсор и выбор мышью такой объект не предлагают для `use` ({ДИЗ `sub_567540`: подпись только у закрытого, `sub_436BC0` = `use && IsClosed`}) — клик по проёму идёт ходьбой, а не закрывает дверь.
    #[must_use]
    pub fn is_passed_through(&self, name: &str) -> bool {
        self.doors
            .get(&name.to_ascii_lowercase())
            .is_some_and(|door| door.open || door.forced)
    }

    /// Фаза двери `0..1` на момент `now`, которой `sub_427EE0` двигает дорожку (`время в дорожке = фаза × длительность`,
    /// {ДИЗ 0x428090/0x42805A..0x428069}); растёт по [`Door::phase_at`]. Потребитель — сцена, выбирающая ключи дорожки.
    #[must_use]
    pub fn phase(&self, name: &str, now: f32) -> Option<f32> {
        self.doors
            .get(&name.to_ascii_lowercase())
            .map(|door| door.phase_at(now))
    }

    /// Половина `+32 & 4` из `Entity::IsUsableAndClosed` (`sub_436BC0`): можно ли вообще кликнуть
    /// объект.
    ///
    /// Два условия: имя есть в [`DoorCells`] (`.grid` дал `DoorProperty`, `sub_532750`) и в
    /// `.mllev` непустой `use` (`DynObjectOldData::ReadVars` делает бит `+32 & 4`; значение — ключ
    /// подписи, которую `sub_522080` ищет в `Scripts/Logic/str_res.txt`: `uo_wooddoor` →
    /// «Деревянная дверь», `Door05` в `h_house` проходит оба). `use_label`
    /// ([`crate::logic::objects::LevelObject::use_label`]) передаётся снаружи. Конъюнкта `&&
    /// property->IsClosed()` (`sub_436BC0`) отсутствует намеренно: она про подпись курсора, не клик
    /// (единственный читатель `sub_436BC0` — `sub_522080`, копирует подпись для `sub_567540`); клик
    /// (ветка по умолчанию `sub_567E20`) от неё не зависит, открытую дверь можно закрыть
    /// ([`Self::toggle`]). Подпись курсора — [`Self::is_closed`].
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
    /// Читатель — подпись курсора над объектом (`GameScene::object_hint_label`).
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
    /// Когда оригинал вставляет, неизвестно: писатель `sub_56FE80` (соседний слот `sub_567E20` того
    /// же класса, то же `+92` имя цели, тот же `+120` актор), какой кадр его зовёт — не видно. Порт
    /// отмечает при успешной проверке: ключ при использовании уничтожается (хвост `sub_566F50`),
    /// без памяти второе `U` по той же двери ответило бы `NeedKey`.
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
/// Единственная проверка между кликом и [`Doors::toggle`]; меняет маску активности вызывающего.
/// `sub_567E20` (единственный вызывающий), `0x567E20`..`0x567EB2`:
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
/// Маски различаются битом `0x20000`: `sub_5AE860` делает из него флаг `2` у `UseActivity` (ветка
/// до `Entity::Toggle`); отказ всё равно ведёт тело к объекту, но дверь не открывает. У порта нет
/// `UseActivity`: разница лишь в запуске [`Doors::toggle`].
///
/// # Порядок решений и ловушка
///
/// 1. `already_used` → [`UseVerdict::AlreadyUsed`] до чтения чего-либо;
/// 2. `use_key` непуст: поиск ключа по точному имени среди ключей тела (`sub_520630(person, it, 8,
///   128)`, маска категории `128`, имя прототипа на `+8`);
/// 3. независимо от ключа, ветка навыка `0x567235`:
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
/// 4. отказ называет ключ первым: `gf_need_key` при `use_key`, иначе `gf_no_wisdom` при пороге `>=
///   0`, и `open_fail`.
///
/// Ловушка шага 3: запертая дверь без ключа тоже идёт в проверку навыка, и порог `0` открыл бы
/// любой замок, поэтому читатель форсирует `150` для объекта с ключом без авторского порога
/// ([`crate::logic::objects::KEY_ONLY_WISDOM`]): две половины осмысленны только вместе.
/// `use_wisdom` = `-1`, если для имени нет записи `.mllev` (как `sub_5232B0`); `keys_carried`
/// отдаёт `(слот, имя ключа)` только для `key(...)`, категорию фильтрует вызывающий.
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
