//! `BusNode`: `bus(<имя>)`, шесть состояний и таблица переходов по `0x59A744`.
//!
//! Пятнадцать расстановок в данных: `china_train1` = `bus(train01)` девять раз, `china_train2` =
//! `bus(train02)` шесть, по `china_town`, `gigamarket` и `police_dept`.
//!
//! # Диспетчер (`sub_59A660`) и ОБРАЩЁННАЯ конвенция
//!
//! ```asm
//! 0x0059a6c0  mov eax, [esi + 4]
//! 0x0059a6c3  cmp eax, 5
//! 0x0059a6c6  ja  <default>
//! 0x0059a6cc  jmp dword ptr [eax*4 + 0x59a744]
//! ```
//!
//! Шесть dword образа `0x59A71B, 0x59A6F5, 0x59A6E2, 0x59A6CF, 0x59A72E, 0x59A708`. **Обработчик,
//! вернувший `0`, ПЕРЕНАПРАВЛЯЕТСЯ сюда**, обратно ботам (`if (sub_598F90(a1) == 0) continue;`);
//! спутав, каждый переход стал бы концом хода. Гейтов два: слот активности `+28` и `sub_5C3800`.
//! **`BusNode` НЕ зовёт `sub_5AD060`**: у техники нет гейта паники (нет морали), проверено по
//! списку вызывающих.
//!
//! # Маршрут: почему узел никуда не едет
//!
//! Куда ехать, узел знает через три слота vtable объекта в `+24`, `SimpleBusRoute`, который фабрика
//! гражданских (`sub_5526E0`) строит из имени в `bus(...)`:
//!
//! | slot | call site shape | meaning |
//! |---|---|---|
//! | 3 (`+12`) | `(cell) -> int` | classify a cell: `0` plain, `1` parking, `2` stop, `3` terminus |
//! | 4 (`+16`) | `(1, &out)` | the cell the bus drives onto the map at |
//! | 5 (`+20`) | `(cell, &outPath)` | the next leg of the route from here |
//!
//! **ИМЕНОВАННЫЙ МАРШРУТ НЕ РАЗРЕШАЕТСЯ И В 1.64: стоящий автобус ВЕРЕН, а не пробел.** Ленивый
//! поиск кончается заглушкой (звенья проверены в образе):
//!
//! ```asm
//! 0x00403f60  mov eax, dword ptr [0x70bcdc]   ; sub_403F60 -- the IWorld global
//! 0x00403f65  ret
//! 0x00408f30  mov eax, dword ptr [ecx + 0x26c] ; slot 32 -> *(this+620) == PoLGameLevel
//! 0x00408f36  ret
//! 0x0041e330  xor eax, eax                     ; slot 100(name) -- THE ROUTE LOOKUP ITSELF
//! 0x0041e332  ret 4
//! ```
//!
//! `0x41E330` возвращает null для любого имени (тот же адрес, что `_purecall` базового
//! `GameLevel`); вызывающие не проверяют (`0x522ed0 mov edx, [eax+0xc]`), так что по коду сток
//! падает на первом ходу автобуса. Запуском не проверено: либо родной краш 1.64, либо `BusNode` не
//! тикает выше диспетчера. Данные согласны: `train01` встречается четыре раза (`ai.txt` и
//! `RegionName` в двух `.grid`), у `gigamarket` три автобуса и региона нет, таблицы маршрутов нигде
//! нет.
//!
//! Три шва [`BusWorld`] отвечают «маршрута нет», машина идёт по пустому маршруту (клетка обычная,
//! пометить, сдать ход), **оригинал делает то же.** Синтез пути из регионов `.grid` ОТВЕРГНУТ как
//! выдумка. Для 1.64 `SimpleBusRoute` (`sub_5220D0`, 16 байт: vtable + `std::string`) не нужен —
//! маршрута у уровня нет; у КДР 1.8 он есть, см. ниже.
//!
//! Авторской страховки нет: в `AI-STATE-LOG-STRINGS.md` ноль строк; переходы прочитаны по
//! псевдокоду с выборочной сверкой таблицы переходов, типа активности и `sub_510C20(5)`
//! дизассемблером.
//!
//! # Маршрут КДР 1.8 (`SimpleBusRoute` `game.exe`)
//!
//! У доремастера 1.8 маршруты ЕСТЬ: секция `LVLSPL` `.bsp`, куски клеток в объекте уровня `+2180`
//! (`crate::data::level::bsp::Route::cells_by_chunk`). Тот же класс `SimpleBusRoute` в `game.exe`
//! (vtable `0x65773C`: слот 3 `sub_517050`, слот 4 `sub_517130`, слот 5 `sub_5172C0`) находит свой
//! маршрут по имени (`sub_517570`: карта `+2180`, нет имени — исключение `CreateBusRoute`) — это и
//! есть [`BusRoute`]. На ремастере кусков нет, швы отвечают как раньше.

use crate::logic::ai_node::{Ticked, MAX_STEPS_PER_FRAME};

/// Тип активности, которым автобус строит езду: `sub_5AD870(bus, &path, 0x42)`. Доказано дизассемблером: `0x598c5e push 0x42` прямо перед `call 0x5ad870` в `sub_598B80`. НЕ `0x47` ботов ([`crate::logic::ai_bot::ACTIVITY_BOT`]): два разных числа, которые строит одна функция для двух классов.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const ACTIVITY_BUS: u32 = 0x42;

/// Сколько ходов автобус может ждать на конечной: `sub_510C20(5)`, то есть `0..=4`. Доказано дизассемблером: `0x599004 push 5` в ветке конечной `sub_598F90`, затем `call 0x510c20` и результат прямо в `+8`.
pub const TERMINUS_WAIT_DRAW: u32 = 5;

/// Что маршрут говорит о клетке: четыре ответа слота 3. Два важных прочитаны по собственным сравнениям `sub_598F90` (`== 2` и `== 3`); `1` по `sub_598B80` (`!= 1`); `0` — всё остальное.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteCell {
    /// `0`: обычная клетка маршрута.
    Plain,
    /// `1`: клетка, на которой автобус может стоять; единственный вид, из-за которого он ждёт ход.
    Parking,
    /// `2`: остановка: пассажиры выходят здесь.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    Stop,
    /// `3`: конечная: автобус уходит с карты и возвращается позже.
    Terminus,
}

impl RouteCell {
    /// Сырое целое слота 3, как его сравнивают два места вызова.
    #[must_use]
    #[cfg(test)]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Parking,
            2 => Self::Stop,
            3 => Self::Terminus,
            _ => Self::Plain,
        }
    }
}

/// Клетка маршрута — `(x, y)` сетки, как их хранит объект уровня `+2180` (пара `int`, 8 байт).
pub type RouteXY = (i32, i32);

/// `SimpleBusRoute` `game.exe` над кусками одного пути `LVLSPL`: три слота vtable, которые читает
/// [`BusNode`]. Куски — в порядке хода: вход — первая клетка первого куска, конечная — последняя
/// клетка последнего.
#[derive(Debug, Clone, Copy)]
pub struct BusRoute<'a> {
    chunks: &'a [Vec<RouteXY>],
}

impl<'a> BusRoute<'a> {
    #[must_use]
    pub fn new(chunks: &'a [Vec<RouteXY>]) -> Self {
        Self { chunks }
    }

    /// Слот 3, `sub_517050`: номер куска, на ПОСЛЕДНЕЙ клетке которого стоит автобус, — `{ДИЗ}`
    /// `0x517050..0x51712A`: кусков нет или клетка не конец куска → `1`; конец последнего куска
    /// (`N − 1`) → `3`; предпоследнего (`N − 2`) → `2`; конец любого другого → `0`.
    #[must_use]
    pub fn classify(&self, cell: RouteXY) -> RouteCell {
        let n = self.chunks.len();
        let Some(index) = self
            .chunks
            .iter()
            .position(|chunk| chunk.last() == Some(&cell))
        else {
            return RouteCell::Parking;
        };
        if index + 1 == n {
            RouteCell::Terminus
        } else if index + 2 == n {
            RouteCell::Stop
        } else {
            RouteCell::Plain
        }
    }

    /// Слот 4, `sub_517130(a1, &out)`. `a1 != 0` (так зовёт состояние `5`, `0x50F2A9 push 1`) —
    /// первая клетка первого куска. `a1 == 0` (так зовёт размещение конструктора `sub_50F590`,
    /// `0x50F5B0 push 0`) — случайная: кусок `(int)((N − 1) · r₁)`, клетка в нём
    /// `(int)((len − 2) · r₂)`, оба не меньше нуля (`cvttss2si` + `cmovs`), `r = rand() / [0x6615B0]`
    /// `{ДИЗ 0x517156..0x5171F7}`. Второе значение — следующая клетка того же куска: курс автобуса
    /// (`0x51721A..0x51728D`: разность центров клеток `i + 1` и `i` в `sub_6173BA`). `draw` — пара
    /// `r₁, r₂`; `None` — вход.
    #[must_use]
    pub fn entry(&self, draw: Option<(f32, f32)>) -> Option<(RouteXY, Option<RouteXY>)> {
        let (chunk, cell) = match draw {
            None => (0, 0),
            Some((r1, r2)) => {
                let last = self.chunks.len().saturating_sub(1);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss,
                    reason = "(int)(float) оригинала, отрицательное зажато нулём"
                )]
                let chunk = ((last as f32 * r1) as i64).max(0) as usize;
                let chunk = chunk.min(last);
                let len = self.chunks.get(chunk).map_or(0, Vec::len);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss,
                    reason = "(int)(float) оригинала, отрицательное зажато нулём"
                )]
                let cell = ((len.saturating_sub(2) as f32 * r2) as i64).max(0) as usize;
                (chunk, cell)
            }
        };
        let cells = self.chunks.get(chunk)?;
        let here = *cells.get(cell)?;
        Some((here, cells.get(cell + 1).copied()))
    }

    /// Слот 5, `sub_5172C0(cell, &out)`, `{ДИЗ 0x5172C0..0x5174C2}`: куски по порядку; клетка —
    /// ПОСЛЕДНЯЯ клетка куска `k` → весь кусок `k + 1` (`0x51742B`, `sub_4ADB60`); клетка внутри
    /// куска → клетки ПОСЛЕ неё до конца куска (флаг `[ebp−0x49]`, `0x517369`); нигде → исключение
    /// `"SimpleBusRoute: "` (у порта `None`). Оригинал разворачивает ответ (`0x517440..0x517470`):
    /// путь движка хранится с конца; здесь — в порядке хода, как путь порта
    /// (`crate::logic::path::PassField::path_to`). Кусок `k + 1` за последним оригинал читает за
    /// концом вектора (до него не доходит: конец последнего куска — конечная); у порта `None`.
    #[must_use]
    pub fn next_leg(&self, cell: RouteXY) -> Option<Vec<RouteXY>> {
        for (index, chunk) in self.chunks.iter().enumerate() {
            if chunk.last() == Some(&cell) {
                return self.chunks.get(index + 1).cloned();
            }
            if let Some(at) = chunk.iter().position(|&c| c == cell) {
                return Some(chunk[at + 1..].to_vec());
            }
        }
        None
    }
}

/// Шесть состояний `BusNode` в порядке таблицы переходов.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusState {
    /// `0` `sub_598F90`: классифицировать клетку под автобусом и идти, куда сказано.
    Classify,
    /// `1` `sub_599AB0`: `sub_515A60(data, 1)`: пометить автобус, затем сдать ход.
    Mark,
    /// `2` `sub_598770`: высадить каждого пассажира на свободную клетку вокруг автобуса; хвост пишет состояние `4` (`{ДИЗ 0x598963}`), так что ход кончается и маршрут НЕ помечается.
    DropPassengers,
    /// `3` `sub_598B80`: проехать следующую ногу.
    Drive,
    /// `4`: встроено в диспетчер (`0x59a72e`: `fld1; mov [edi], 1; mov [esi+4], 3`): кончить ход и вернуться в [`BusState::Drive`].
    EndTurn,
    /// `5` `sub_5991B0`: отсчитать ожидание на конечной, затем въехать обратно на карту.
    Waiting,
}

/// Что один тик автобуса попросил у мира, для отчёта вызывающего.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusAct {
    /// `MoveActivity` типа [`ACTIVITY_BUS`] поставлен на ногу, которую отдал маршрут.
    Drive,
    /// Пассажиры высажены: состояние `2`.
    DropPassengers,
    /// Автобус въехал обратно на карту в клетке входа маршрута: состояние `5`.
    Enter,
}

/// Швы `BusNode` с идущим уровнем, привязанные к ОДНОМУ автобусу. Первые три — слоты vtable объекта маршрута; почему они сегодня отвечают «ничего» — док модуля.
pub trait BusWorld {
    /// `sub_510C20(n)`.
    fn roll_int(&mut self, n: u32) -> u32;

    /// `sub_546900(sub_5164E0(...))`: клетка, на которой стоит автобус.
    fn here(&self) -> Option<usize>;

    /// Слот 3 маршрута: классифицировать клетку.
    fn cell_kind(&self, cell: usize) -> RouteCell {
        let _ = cell;
        RouteCell::Plain
    }

    /// Слот 4 маршрута: `(1, &out)`, клетка, на которой автобус входит на карту.
    fn entry_cell(&mut self) -> Option<usize> {
        None
    }

    /// Слот 5 маршрута: `(cell, &outPath)`, следующая нога отсюда.
    fn next_leg(&mut self, from: usize) -> Option<Vec<usize>> {
        let _ = from;
        None
    }

    /// `sub_5977D0`: «всё, что стоит на дороге впереди, — мои пассажиры?». Движок обходит ногу (`sub_55C340` -> `sub_55A910` -> `sub_55D670`/`sub_55D640`) и требует `sub_59C750(x) == myId` от каждой встреченной сущности.
    fn lane_clear(&mut self) -> bool {
        false
    }

    /// `sub_515A60(data, 1)`: единственное действие состояния `1` на самом автобусе.
    fn mark(&mut self);

    /// `sub_597C10`: снять автобус с карты (конечная достигнута).
    fn take_off_map(&mut self);

    /// Состояние `2` целиком: свободные клетки под следом автобуса (`sub_55C0D0`), каждая сущность, чей носитель этот автобус, отсоединяется (`sub_515920`) и ставится на равномерно выбранную свободную клетку.
    /// ОТСТУПЛЕНИЕ: движок бросает `CasusImprovisus`, когда свободные клетки кончились (строка `0x6954D0`): жёсткий отказ; шов порта возвращает `false`, смягчение намеренное: ронять уровень оттого, что пассажиру негде встать, — верность, о которой никто не просил.
    fn drop_passengers(&mut self) -> bool {
        false
    }

    /// Хвост состояния `5`: `sub_547930` ставит автобус, `sub_554FE0`/`sub_555150` возвращают его в списки менеджера, `sub_55CD10` на сетку.
    fn put_on_map(&mut self, cell: usize) -> bool {
        let _ = cell;
        false
    }

    /// `sub_5AD870(bus, &path, 0x42)`.
    fn drive(&mut self, path: &[usize]) -> bool {
        let _ = path;
        false
    }
}

/// Один `BusNode`: `sub_59A660` и пять обработчиков, на которые она диспетчеризует. Поля движка: `+4` состояние, `+8` счётчик ожидания на конечной, `+20` id сущности автобуса (дело вызывающего), `+24` объект маршрута (мира), `+28` слот активности (вызывающего).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusNode {
    /// `+4`.
    state: BusState,
    /// `+8`: ходов, которые ещё должен простоять на конечной.
    wait: i32,
    /// Что поставил последний тик, для отчёта вызывающего (поля оригинала нет).
    last_act: Option<BusAct>,
}

impl Default for BusNode {
    fn default() -> Self {
        Self::new()
    }
}

impl BusNode {
    /// Автобус, припаркованный в [`BusState::Classify`]: это и значит состояние `0`: «посмотреть, где стою, и решить».
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: BusState::Classify,
            wait: 0,
            last_act: None,
        }
    }

    /// Узел, каким его оставляет конструктор движка: `{ДИЗ 0x596C0E: mov dword ptr [esi + 4], 3}`
    /// (kdgame `sub_596BD0`; у `game.exe` то же — `sub_50E7A0`) — состояние `3`, езда. Сам
    /// конструктор ещё снимает автобус с карты и ставит его в случайную клетку маршрута
    /// (`0x596C6B call 0x597C10`, `0x596C72 call 0x59A280`); у порта это делает загрузка уровня
    /// (`GameScene::place_buses_on_routes`), узел строится лениво на первом ходу.
    #[must_use]
    pub fn constructed() -> Self {
        Self {
            state: BusState::Drive,
            wait: 0,
            last_act: None,
        }
    }

    #[must_use]
    pub fn state(&self) -> BusState {
        self.state
    }

    #[must_use]
    #[cfg(test)]
    pub fn wait(&self) -> i32 {
        self.wait
    }

    #[must_use]
    pub fn last_act(&self) -> Option<BusAct> {
        self.last_act
    }

    /// `case 0`, `sub_598F90`: всегда перенаправляет (`return 0`). Проваливание движка, которое пересказ теряет: конечная снимается с карты И счётчик ожидания выбирается, а затем исполнение падает в тот же `state = 1`, куда идёт обычный случай; рано возвращает только ОСТАНОВКА.
    fn tick_classify(&mut self, world: &mut dyn BusWorld) -> bool {
        let kind = world
            .here()
            .map_or(RouteCell::Plain, |c| world.cell_kind(c));
        match kind {
            RouteCell::Stop => {
                self.state = BusState::DropPassengers;
                return true;
            }
            RouteCell::Terminus => {
                world.take_off_map();
                // `sub_510C20(5)`: от нуля до четырёх ходов вне карты.
                self.wait = i32::try_from(world.roll_int(TERMINUS_WAIT_DRAW)).unwrap_or(0);
            }
            RouteCell::Plain | RouteCell::Parking => {}
        }
        self.state = BusState::Mark;
        true
    }

    /// `case 3`, `sub_598B80`: единственное состояние, двигающее автобус по маршруту. Возвращает `true` (перенаправить), если езда не поставлена: собственный `return 1` движка на пути езды заставляет диспетчер выйти из цикла с `0.0`.
    fn tick_drive(&mut self, world: &mut dyn BusWorld) -> bool {
        let Some(here) = world.here() else {
            self.state = BusState::EndTurn;
            return true;
        };
        let kind = world.cell_kind(here);
        if kind == RouteCell::Terminus {
            self.state = BusState::Waiting;
            return true;
        }
        // «не клетка парковки, ЛИБО на дороге впереди только мои пассажиры».
        if kind == RouteCell::Parking && !world.lane_clear() {
            self.state = BusState::EndTurn;
            return true;
        }
        let Some(leg) = world.next_leg(here) else {
            // РЕШЕНИЕ ПОРТА: движок спрашивает у слота 5 ногу и отдаёт что вернулось `sub_5AD870`, не глядя; без объекта маршрута отдавать нечего, и автобус стоит ход.
            self.state = BusState::EndTurn;
            return true;
        };
        if world.drive(&leg) {
            self.last_act = Some(BusAct::Drive);
            self.state = BusState::Classify;
            return false;
        }
        self.state = BusState::EndTurn;
        true
    }

    /// `case 5`, `sub_5991B0`: отстоять конечную, затем въехать обратно.
    fn tick_waiting(&mut self, world: &mut dyn BusWorld) -> bool {
        if self.wait != 0 {
            self.wait -= 1;
            self.state = BusState::EndTurn;
            return true;
        }
        let Some(entry) = world.entry_cell() else {
            self.state = BusState::EndTurn;
            return true;
        };
        // Тот же вопрос занятости, что у состояния `3`, на клетке входа: занята: простоять ещё ход.
        if world.put_on_map(entry) {
            self.last_act = Some(BusAct::Enter);
            self.state = BusState::Drive;
        } else {
            self.state = BusState::EndTurn;
        }
        true
    }

    /// Один кадр, `sub_59A660`. `action_busy` — `+28`, слот активности: ненулевой, и `switch` не входится вовсе. `in_combat` — гейт `sub_5C3800` с принятой портом полярностью. Гейта паники нет (док модуля).
    pub fn tick(&mut self, world: &mut dyn BusWorld, action_busy: bool, in_combat: bool) -> Ticked {
        self.last_act = None;
        if action_busy {
            return Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0,
            };
        }
        if !in_combat {
            return Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0,
            };
        }

        let mut steps: u32 = 0;
        let mut spent = false;
        loop {
            if steps >= MAX_STEPS_PER_FRAME {
                // Собственная граница порта: `default:` движка перенаправляет вечно на любом состоянии выше `5`, а выше `5` отсюда ничего не достижимо.
                break;
            }
            steps += 1;
            let again = match self.state {
                BusState::Classify => self.tick_classify(world),
                BusState::Mark => {
                    world.mark();
                    self.state = BusState::EndTurn;
                    true
                }
                BusState::DropPassengers => {
                    if world.drop_passengers() {
                        self.last_act = Some(BusAct::DropPassengers);
                    }
                    // Хвост `sub_598770` пишет `4`, не `1`: `[ДИЗ 0x598963: mov dword ptr [edi + 4], 4]`, затем `xor al,al; ret`: диспетчер входится заново, ветка EndTurn пишет `3`, и ход кончается БЕЗ пометки маршрута (падение в `Mark` пометило бы его в тот же тик, когда садятся пассажиры).
                    self.state = BusState::EndTurn;
                    true
                }
                BusState::Drive => self.tick_drive(world),
                BusState::EndTurn => {
                    // `0x59a72e`: `fld1; mov [edi], 1; mov [esi + 4], 3`.
                    self.state = BusState::Drive;
                    spent = true;
                    break;
                }
                BusState::Waiting => self.tick_waiting(world),
            };
            if !again {
                break;
            }
        }

        Ticked {
            fraction: if spent { 1.0 } else { 0.0 },
            turn_spent: spent,
            steps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench {
        here: Option<usize>,
        kinds: Vec<(usize, RouteCell)>,
        entry: Option<usize>,
        leg: Option<Vec<usize>>,
        lane_clear: bool,
        drive_ok: bool,
        place_ok: bool,
        drop_ok: bool,
        rolls: Vec<u32>,
        marks: u32,
        taken_off: u32,
        driven: Vec<Vec<usize>>,
    }

    impl Bench {
        fn new() -> Self {
            Self {
                here: Some(5),
                kinds: Vec::new(),
                entry: None,
                leg: None,
                lane_clear: true,
                drive_ok: true,
                place_ok: true,
                drop_ok: true,
                rolls: Vec::new(),
                marks: 0,
                taken_off: 0,
                driven: Vec::new(),
            }
        }
        fn kind(mut self, cell: usize, kind: RouteCell) -> Self {
            self.kinds.push((cell, kind));
            self
        }
    }

    impl BusWorld for Bench {
        fn roll_int(&mut self, n: u32) -> u32 {
            if self.rolls.is_empty() {
                return 0;
            }
            self.rolls.remove(0) % n.max(1)
        }
        fn here(&self) -> Option<usize> {
            self.here
        }
        fn cell_kind(&self, cell: usize) -> RouteCell {
            self.kinds
                .iter()
                .find(|(c, _)| *c == cell)
                .map_or(RouteCell::Plain, |(_, k)| *k)
        }
        fn entry_cell(&mut self) -> Option<usize> {
            self.entry
        }
        fn next_leg(&mut self, _from: usize) -> Option<Vec<usize>> {
            self.leg.clone()
        }
        fn lane_clear(&mut self) -> bool {
            self.lane_clear
        }
        fn mark(&mut self) {
            self.marks += 1;
        }
        fn take_off_map(&mut self) {
            self.taken_off += 1;
        }
        fn drop_passengers(&mut self) -> bool {
            self.drop_ok
        }
        /// `sub_547930` СТАВИТ автобус куда-то, поэтому стенд его двигает: иначе машина перечитывала бы конечную, которую только что покинула, и прыгала между состояниями `3` и `5`, как сделал бы и движок; поэтому размещение смоделировано, а не заглушено.
        fn put_on_map(&mut self, cell: usize) -> bool {
            if self.place_ok {
                self.here = Some(cell);
            }
            self.place_ok
        }
        fn drive(&mut self, path: &[usize]) -> bool {
            if self.drive_ok {
                self.driven.push(path.to_vec());
            }
            self.drive_ok
        }
    }

    #[test]
    fn a_busy_activity_slot_stops_the_machine_dead() {
        let mut node = BusNode::new();
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, true, true);
        assert_eq!(ticked.steps, 0);
        assert_eq!(world.marks, 0);
    }

    #[test]
    fn out_of_combat_the_turn_is_declared_spent() {
        let mut node = BusNode::new();
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, false, false);
        assert!(ticked.turn_spent);
        assert_eq!(ticked.steps, 0);
    }

    #[test]
    fn a_plain_cell_marks_the_bus_and_ends_the_turn_in_drive() {
        let mut node = BusNode::new();
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, false, true);
        assert_eq!(world.marks, 1);
        assert!(ticked.turn_spent);
        assert_eq!(node.state(), BusState::Drive, "state 4 writes 3");
    }

    #[test]
    fn a_stop_puts_the_passengers_down_and_ends_the_turn_without_marking() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Stop);
        let ticked = node.tick(&mut world, false, true);
        assert_eq!(node.last_act(), Some(BusAct::DropPassengers));
        assert_eq!(
            world.marks, 0,
            "state 4 does not reach state 1 in this tick"
        );
        assert!(ticked.turn_spent);
        assert_eq!(node.state(), BusState::Drive, "state 4 writes 3");
    }

    #[test]
    fn a_terminus_takes_the_bus_off_the_map_and_draws_a_wait() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Terminus);
        world.rolls = vec![3];
        let _ = node.tick(&mut world, false, true);
        assert_eq!(world.taken_off, 1);
        assert_eq!(node.wait(), 3, "`sub_510C20(5)` -> 0..=4");
        assert_eq!(
            world.marks, 1,
            "the terminus branch FALLS THROUGH to state 1"
        );
    }

    #[test]
    fn the_wait_draw_can_be_zero() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Terminus);
        world.rolls = vec![0];
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.wait(), 0, "`sub_510C20(5)` includes zero");
    }

    #[test]
    fn driving_queues_the_leg_and_leaves_the_loop() {
        let mut node = BusNode::new();
        let mut world = Bench::new();
        world.leg = Some(vec![6, 7, 8]);
        // Дойти до состояния езды так, как делает машина.
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.state(), BusState::Drive);
        let ticked = node.tick(&mut world, false, true);
        assert_eq!(world.driven, vec![vec![6, 7, 8]]);
        assert_eq!(node.last_act(), Some(BusAct::Drive));
        assert!(!ticked.turn_spent, "an activity is playing, fraction 0");
        assert_eq!(node.state(), BusState::Classify, "back round to state 0");
    }

    #[test]
    fn a_parking_cell_with_a_blocked_lane_costs_the_bus_a_turn() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Parking);
        world.leg = Some(vec![6]);
        world.lane_clear = false;
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.state(), BusState::Drive);
        let ticked = node.tick(&mut world, false, true);
        assert!(ticked.turn_spent);
        assert!(world.driven.is_empty(), "it stood still");
    }

    #[test]
    fn a_parking_cell_with_a_clear_lane_drives_anyway() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Parking);
        world.leg = Some(vec![6]);
        world.lane_clear = true;
        let _ = node.tick(&mut world, false, true);
        let _ = node.tick(&mut world, false, true);
        assert_eq!(world.driven, vec![vec![6]]);
    }

    #[test]
    fn reaching_the_terminus_from_the_drive_state_goes_to_waiting() {
        let mut node = BusNode::new();
        let mut world = Bench::new();
        // Ход один: классифицировать обычную клетку, кончить в Drive.
        let _ = node.tick(&mut world, false, true);
        // Маршрут теперь говорит, что автобус на конечной.
        world.kinds.push((5, RouteCell::Terminus));
        world.entry = Some(9);
        let ticked = node.tick(&mut world, false, true);
        // Ожидание нулевое, поэтому въезжает сразу и кончает ход.
        assert_eq!(node.last_act(), Some(BusAct::Enter));
        assert!(ticked.turn_spent);
    }

    #[test]
    fn the_terminus_wait_counts_down_one_turn_at_a_time() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Terminus);
        world.rolls = vec![2];
        world.entry = Some(9);
        // Ход один: классифицировать конечную, выбрать 2, пометить, кончить.
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.wait(), 2);
        // Ход два: Drive видит конечную, идёт в Waiting, тот тратит ход.
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.wait(), 1);
        assert_eq!(node.last_act(), None, "it is off the map, not driving");
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.wait(), 0);
        // Теперь въезжает снова.
        let _ = node.tick(&mut world, false, true);
        assert_eq!(node.last_act(), Some(BusAct::Enter));
    }

    #[test]
    fn an_occupied_entry_cell_costs_another_turn() {
        let mut node = BusNode::new();
        let mut world = Bench::new().kind(5, RouteCell::Terminus);
        world.entry = Some(9);
        world.place_ok = false;
        let _ = node.tick(&mut world, false, true);
        let ticked = node.tick(&mut world, false, true);
        assert!(ticked.turn_spent);
        assert_eq!(node.last_act(), None);
    }

    /// Смысл оговорки, под которой написан модуль: когда швы отвечают «маршрута нет», машина всё равно должна оборачиваться и каждый раз сдавать ход: автобус, державший ход открытым, повесил бы гражданскую сторону.
    #[test]
    fn with_no_route_at_all_the_bus_still_ends_every_turn() {
        struct NoRoute;
        impl BusWorld for NoRoute {
            fn roll_int(&mut self, _n: u32) -> u32 {
                0
            }
            fn here(&self) -> Option<usize> {
                Some(1)
            }
            fn mark(&mut self) {}
            fn take_off_map(&mut self) {}
        }
        let mut node = BusNode::new();
        let mut world = NoRoute;
        for turn in 0..10 {
            let ticked = node.tick(&mut world, false, true);
            assert!(ticked.turn_spent, "turn {turn} must end");
            assert!(ticked.steps < MAX_STEPS_PER_FRAME, "and must not spin");
            assert_eq!(node.last_act(), None, "and must not move");
        }
    }

    /// Куски как у `train01` china_town 1.8 в миниатюре: три куска, следующий начинается с клетки
    /// за концом предыдущего.
    fn route() -> Vec<Vec<RouteXY>> {
        vec![
            vec![(0, 0), (1, 0), (2, 0)],
            vec![(3, 0), (4, 0), (5, 0), (6, 0)],
            vec![(7, 0), (8, 0)],
        ]
    }

    #[test]
    fn the_route_classifies_chunk_ends_like_sub_517050() {
        let chunks = route();
        let route = BusRoute::new(&chunks);
        assert_eq!(route.classify((2, 0)), RouteCell::Plain, "конец куска 0");
        assert_eq!(
            route.classify((6, 0)),
            RouteCell::Stop,
            "конец предпоследнего"
        );
        assert_eq!(
            route.classify((8, 0)),
            RouteCell::Terminus,
            "конец последнего"
        );
        assert_eq!(route.classify((4, 0)), RouteCell::Parking, "середина куска");
        assert_eq!(route.classify((40, 9)), RouteCell::Parking, "вне маршрута");
        assert_eq!(BusRoute::new(&[]).classify((0, 0)), RouteCell::Parking);
    }

    #[test]
    fn the_next_leg_is_the_next_chunk_or_the_rest_of_this_one() {
        let chunks = route();
        let route = BusRoute::new(&chunks);
        assert_eq!(
            route.next_leg((2, 0)),
            Some(vec![(3, 0), (4, 0), (5, 0), (6, 0)]),
            "с конца куска — весь следующий, в порядке хода"
        );
        assert_eq!(route.next_leg((4, 0)), Some(vec![(5, 0), (6, 0)]));
        assert_eq!(route.next_leg((0, 0)), Some(vec![(1, 0), (2, 0)]));
        assert_eq!(route.next_leg((8, 0)), None, "за конечной куска нет");
        assert_eq!(
            route.next_leg((40, 9)),
            None,
            "вне маршрута — исключение у game.exe"
        );
    }

    #[test]
    fn the_entry_is_the_first_cell_and_the_draw_skips_the_last_chunk() {
        let chunks = route();
        let route = BusRoute::new(&chunks);
        assert_eq!(route.entry(None), Some(((0, 0), Some((1, 0)))));
        // r₁ = 0.99: (int)(2 · 0.99) = 1 — кусок 1; r₂ = 0.99: (int)(2 · 0.99) = 1.
        assert_eq!(
            route.entry(Some((0.99, 0.99))),
            Some(((4, 0), Some((5, 0))))
        );
        // Последний кусок жребий не выбирает (N − 1), последнюю клетку куска тоже (len − 2).
        for i in 0..100_u8 {
            let r = f32::from(i) / 100.0;
            let ((x, _), next) = route.entry(Some((r, r))).expect("клетка");
            assert!(x < 7, "кусок 2 недостижим: {x}");
            assert!(next.is_some(), "за клеткой входа всегда есть следующая");
        }
    }

    #[test]
    fn the_constructed_node_starts_driving() {
        assert_eq!(BusNode::constructed().state(), BusState::Drive);
    }

    #[test]
    fn the_measured_constants_are_the_measured_values() {
        assert_eq!(ACTIVITY_BUS, 0x42);
        assert_ne!(ACTIVITY_BUS, crate::logic::ai_bot::ACTIVITY_BOT);
        assert_eq!(TERMINUS_WAIT_DRAW, 5);
        assert_eq!(RouteCell::from_code(0), RouteCell::Plain);
        assert_eq!(RouteCell::from_code(1), RouteCell::Parking);
        assert_eq!(RouteCell::from_code(2), RouteCell::Stop);
        assert_eq!(RouteCell::from_code(3), RouteCell::Terminus);
        assert_eq!(RouteCell::from_code(99), RouteCell::Plain);
    }
}
