//! Три узла-БОТА фабрики гражданских: `a_bot`, `t_bot`, `r_bot`.
//!
//! Три класса в оригинале, здесь одна машина, и это чтение, а не удобство: `AdvertisingBotNode` (`sub_59A520`), `TradingBotNode` (`sub_59AC10`) и `RepairBotNode` (`sub_59AAE0`) имеют одну форму диспетчера, одну раскладку полей
//! до `+28`, один тип активности (`0x47`), один гейт паники и одни счётчики трёх/двух ходов. Различаются три вещи, это [`BotKind`]:
//!
//! | | `a_bot` | `t_bot` | `r_bot` |
//! |---|---|---|---|
//! | states | 3 | 3 | **2** -- no rest state at all |
//! | where it may walk | any reachable cell | only cells of a disc `r = 10` round its home | any reachable cell |
//! | what "attack" is | follow a target | follow a target inside the zone | **fire at a point above itself** |
//!
//! # Авторская страховка и где она кончается
//!
//! Все три печатают русскую строку в каждой ветке (`|ABOT|`, `|TBOT|`, `|RBOT|`, 37 строк в `crates/kdgame/recon/AI-STATE-LOG-STRINGS.md`, адрес каждой физически внутри печатающего обработчика), так что смысл каждой ветки авторский, не вывод.
//! Строки не покрывают раскладку полей и пороги двух счётчиков: они сняты дизассемблером.
//!
//! # Диспетчер (`sub_59A520`, остальные два байт в байт)
//!
//! ```text
//! if the activity slot (+16) is busy:
//!     *a2 = 0; if the activity says "finished": unsubscribe, clear the slot; return 0.0
//! if a2 == null: phase = 0; return 0.0                 -- "a new turn starts"
//! if sub_5C3800(): *a2 = 1; return 1.0                 -- the combat gate
//! if phase == 0:                                       -- the turn's first tick
//!     phase = 1; sub_5AD060(me); waiting = 1           -- hand myself to `PanicPlayerImp`
//! while waiting:
//!     if sub_5AD010(): *a2 = 0; return 0.0             -- the panic reaction still plays
//!     waiting = 0
//! loop { handler(); if !keep { break } }               -- every handler returns 0, so once
//! if phase == 3 { *a2 = 1; phase = 1; return 1.0 } else { *a2 = 0; return 0.0 }
//! ```
//!
//! Несущее: фаза сбрасывается в `0` вызовом с NULL-аргументом, а не хвостом (хвост пишет `1`), так что `sub_5AD060` идёт раз в ход, только потому что кто-то сперва тикает узел с нулевым out-параметром
//! ([`BotNode::begin_turn`], в порте [`super::ai_turn::AiSide::begin_turn`]); и `phase == 3` — единственный способ кончить ход (обработчик, оставивший `2`, поставил активность, узел вернётся в следующем кадре при занятом слоте).
//!
//! # Чего порт не может ответить и не притворяется
//!
//! * маска `256` у `sub_5B4CB0`: `[ДИЗ 516AC0]` отвечает `entity.word & 0x700`, то есть `256` — бит ВИДА «человек» (`registry::KIND_PEOPLE`), а не отношение. Шов [`BotWorld::visible_targets`] фильтрует по этой маске
//!   (`GameScene::bot_visible_targets`); ВИДИМЫЙ МИРНЫЙ ЧЕЛОВЕК — законная цель (рекламный бот идёт за прохожим), видимая машина маску не проходит;
//! * выстрел ремонтного бота: движок ставит `ShootActivity` в ТОЧКУ ([`BotWorld::shoot_above_self`]); `sub_5B71F0` строит дескриптор цели из id сущности СТРЕЛКА (`0x5b72f0 push esi`), так что «точка» — аргумент ГЕЙТА, а у выстрела нет цели для урона.
//!   Разницу несёт `crate::logic::shoot_activity::ShootTarget`, фабрика — `GameScene::shoot_at_point`; ремонтный бот стреляет.

use super::ai_node::Ticked;

/// Тип активности, которым все три бота строят ходьбу: `sub_5AD870(entity, &path, 0x47)`. Доказано дизассемблером на трёх местах по классу: `0x59c13b push 0x47` (`AdvertisingBotNode` состояние 0), `0x59c582 push 0x47` / `0x59b7b7 push 0x47`
/// (`TradingBotNode` состояния 0 и 1), после каждого `call 0x5ad870`. Не то же, что у автобуса, `0x42` ([`super::ai_bus::ACTIVITY_BUS`]), у гражданского `0x27` и у врага [`super::activity::MASK_MOVE`] (`0x3A7`): четыре числа четырёх классов, общее стёрло бы измеренное различие.
pub const ACTIVITY_BOT: u32 = 0x47;

/// Сколько ходов «атаки» тратит бот, прежде чем сдаться и отдохнуть. Доказано дизассемблером: `0x59aed2 cmp dword ptr [esi + 0x30], 3 / jle` в `AdvertisingBotNode::thinkAttack` и та же форма на `[esi + 0x28]` в `RepairBotNode::thinkAttack`.
/// Счётчик растёт ПЕРВЫМ и сравнивается новый, так что состояние идёт на ходах `1, 2, 3` и уходит на четвёртом (авторская строка «прошло три тура», `0x695600`, `0x695A68`).
pub const BOT_ATTACK_TURNS: i32 = 3;

/// Сколько ходов отдыха у двух классов с состоянием отдыха. Доказано дизассемблером: `0x59bc28 inc dword ptr [esi + 0x2c] / cmp ..., 1 / jle`. Счётчик обнуляется при ВХОДЕ (`thinkAttack` пишет `*(this + 11) = 0`), на первом ходу читает `1`, на втором `2`:
/// ровно два хода «отдыхаем» (`0x69570C`) до «на поиск новой цели!» (`0x6956E4`).
pub const BOT_REST_TURNS: i32 = 1;

/// Радиус диска, который `t_bot` не покидает, в клетках. Доказано дизассемблером: десериализатор `TradingBotNode` (`sub_598390`) зовёт `sub_5B47D0(this + 32, 10, this + 40)` сразу после чтения домашней клетки (непосредственное `10`
/// в коде класса, не колонка таблицы); [`super::ai_node::candidate_disc`] — эта функция, уже портирована, с полуоткрытым сканом.
pub const TRADING_ZONE_RADIUS: i32 = 10;

/// Код события, на который все три подписываются через `sub_5AD6D0(observer, 7)`: **кончились очки хода** (авторское «кончились мувпоинты», `0x695574` `|ABOT|`, `0x695664`, `0x6959E8` `|RBOT|`). Приходит в собственный `+24` узла, и каждое состояние проверяет `+24 == 7` до попытки идти.
pub const EVENT_OUT_OF_POINTS: i32 = 7;

/// Какой из трёх классов ботов этот узел. Зона `t_bot` здесь не хранится: узел хранит домашнюю клетку, диск строит мир (тип остаётся `Copy`, [`super::ai_turn::Node`] вместе с ним); движок держит развёрнутый список клеток на узле (`+40..+48`), информация та же.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotKind {
    /// `a_bot`: `AdvertisingBotNode`, `sub_59A520`. Шесть расстановок в данных.
    Advertising,
    /// `t_bot`: `TradingBotNode`, `sub_59AC10`. Четыре расстановки, все магазины.
    Trading,
    /// `r_bot`: `RepairBotNode`, `sub_59AAE0`. Двенадцать расстановок, больше всех ботов.
    Repair,
}

impl BotKind {
    /// Префикс, который движок печатает для класса, по которому читалась каждая ветка.
    #[must_use]
    pub const fn log_prefix(self) -> &'static str {
        match self {
            Self::Advertising => "|ABOT|",
            Self::Trading => "|TBOT|",
            Self::Repair => "|RBOT|",
        }
    }

    /// Есть ли у класса состояние отдыха. У `r_bot` нет: его диспетчер (`sub_59AAE0`) имеет две ветки, терминальное значение состояния `2`, у остальных `3`.
    #[must_use]
    pub const fn rests(self) -> bool {
        !matches!(self, Self::Repair)
    }
}

/// Состояния узла бота: поле `+4`, те же три значения у всех трёх классов.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotState {
    /// `0`: `sub_59BDE0` / `sub_59C1D0` / `sub_59B880`: искать цель и идти к выбранной клетке, пока цели нет.
    Searching,
    /// `1`: `sub_59AEA0` / `sub_59B4F0` / `sub_59B200`: три хода «атаки», то есть следование за целью у `a_bot`/`t_bot` и стрельба в воздух у `r_bot`.
    Attack,
    /// `2`: `sub_59BC00` / `sub_59BCF0`: два хода стояния на месте. `r_bot` сюда не попадает ([`BotKind::rests`]).
    Rest,
}

/// Фаза хода, поле `+8` (не то поле и не те значения, что у [`BotState`]). Двоичную долю `sub_5B8160` решает только она: `3` — ход кончен, иначе вернуться в следующем кадре.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotPhase {
    /// `0`: новый ход начат, гейт паники не открыт; пишется ТОЛЬКО вызовом с нулевым аргументом (док модуля).
    Fresh,
    /// `1`: гейт открыт, машина идёт.
    Running,
    /// `2`: активность поставлена, узел вернётся по её окончании.
    Acting,
    /// `3`: «мой ход закончен».
    Spent,
}

/// Что один тик бота попросил у мира, для отчёта вызывающего.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BotAct {
    /// Поставлен `MoveActivity` типа [`ACTIVITY_BOT`].
    Walk,
    /// `sub_5B71F0` запрошен для выстрела ремонтного бота в воздух, и выстрел состоялся.
    Repair,
}

/// Швы бота с идущим уровнем, уже привязанные к ОДНОМУ телу: каждый вызов движка открывается `sub_515C40(sub_516550(), *(this + 12))` («найти МОЮ сущность»), и протаскивание индекса через каждый шов повторяло бы уже сделанный вызывающим поиск.
pub trait BotWorld {
    /// `sub_510C20(n)`: равномерное целое на `[0, n - 1]`. Два равномерных выбора движка (`sub_5B5470` по id сущностей, `sub_5B54A0` по клеткам) — это оно плюс индекс, поэтому собственных швов нет.
    fn roll_int(&mut self, n: u32) -> u32;

    /// `sub_546900(sub_5164E0(entity))`: клетка тела.
    fn here(&self) -> Option<usize>;

    /// `sub_5B4CB0(myId, &out, 256)`, или `sub_5B4E00(myId, &out, 256, zone)` при заданной зоне. Маска — `sub_516AC0(entity) & 256`, бит ВИДА «человек» (`registry::KIND_PEOPLE`), не враждебность: `GameScene::bot_visible_targets` фильтрует по ней
    /// (видимый мирный человек проходит, видимая машина нет). Аргумент зоны воспроизведён: цель торгового бота должна ещё стоять на одной из его клеток (`sub_5B5C70`).
    fn visible_targets(&mut self, zone: Option<BotZone>) -> Vec<usize>;

    /// `sub_55C270(entity, 0, &out, 4)`: клетки, до которых тело дойдёт в этот ход. С зоной движок вместо этого фильтрует ЗОНУ тем же потоком (`sub_5B54F0(this + 40, &out, 1)`, [`super::ai_node::keep_reachable`]); множество то же, один шов обслуживает оба.
    fn reachable_cells(&mut self, zone: Option<BotZone>) -> Vec<usize>;

    /// `sub_55C2E0(entity, x, y, &path)` и затем `sub_5AD870(entity, &path, 0x47)`. `false` — пустой маршрут движка, при нём каждое состояние печатает «заданная точка не достижима» и возвращает клетку цели на место тела.
    fn walk_to(&mut self, cell: usize) -> bool;

    /// `sub_5B5CF0(me, target)`: «ещё вижу его?».
    fn can_see(&self, target: usize) -> bool;

    /// `sub_5B5C70(target, zone)`: «стоит ли он в моей торговой зоне?».
    fn target_in_zone(&self, target: usize, zone: BotZone) -> bool;

    /// `sub_55CC20(target)` плюс `sub_55CAA0(target)`: клетка, на которую идти, чтобы достичь цели, или `None` для «к цели нельзя подойти» движка (`0x6956B0`).
    fn approach_cell(&mut self, target: usize) -> Option<usize>;

    /// `sub_5B71F0(myId, &(my position + (1, 1, 1)), &activity, &error)`: выстрел ремонтного бота. Живая реализация — `GameScene::bot_repair_shot` -> `GameScene::shoot_at_point`, она реально ставит `ShootActivity`. УМОЛЧАНИЕ `false` намеренно: это ветка
    /// «выстрел не пошел» движка (`0x695B10`), и `BotWorld` без стрельбы (стенд, уровень без оружия) идёт по настоящей ветке машины, а не по выдуманной.
    fn shoot_above_self(&mut self) -> bool {
        false
    }
}

/// Зона торгового бота, как она нужна миру для перестройки списка клеток. Движок раскрывает её один раз в десериализаторе и хранит клетки; здесь два числа (узел остаётся `Copy`); множество то же ([`super::ai_node::candidate_disc`] = `sub_5B47D0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BotZone {
    /// Домашняя клетка `+32/+36`: где стояло тело при сборке узла.
    pub home: usize,
    /// [`TRADING_ZONE_RADIUS`].
    pub radius: i32,
}

/// Один узел бота: `sub_59A520` / `sub_59AC10` / `sub_59AAE0` и их шесть обработчиков. Имена полей по сериализаторам (`sub_597CF0` у `a_bot`, `sub_598390` у `t_bot`): они решают, что состояние, а что scratch (слот активности,
/// наблюдатель и байт паники в поток не пишутся и пересобираются при каждой загрузке).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BotNode {
    kind: BotKind,
    /// `+4`.
    state: BotState,
    /// `+8`.
    phase: BotPhase,
    /// `+24`: последнее событие наблюдателя. Действует только [`EVENT_OUT_OF_POINTS`], и действие его ГАСИТ (`*(this + 6) = 0`).
    event: i32,
    /// `+28`: сущность, выбранная состоянием поиска. У `r_bot` поля нет: он ни за кем не ходит.
    target: Option<usize>,
    /// `+32/+36` у `a_bot` (клетка, к которой идут) и `+28/+32` у `r_bot`. У `t_bot` движок разделяет: `+32/+36` — ДОМАШНЯЯ клетка, не двигается, `+52/+56` — клетка, к которой идут ([`Self::home`]).
    target_cell: Option<usize>,
    /// Только `+32/+36` у `t_bot`: центр зоны; `None` у двух других (зоны у них нет).
    home: Option<usize>,
    /// `+48` у `a_bot`, `+68` у `t_bot`, `+40` у `r_bot`: потрачено ходов на атаку.
    attack_turns: i32,
    /// `+44` у `a_bot`, `+64` у `t_bot`: потрачено ходов на отдых.
    rest_turns: i32,
    /// `+40` / `+60` / `+36`: «реакция паники ещё играет»; не сериализуется.
    awaiting_panic: bool,
    /// Что поставил последний тик, для отчёта вызывающего (поля оригинала нет).
    last_act: Option<BotAct>,
}

impl BotNode {
    /// Узел `kind` в [`BotState::Searching`], ничего пока не выбрано. Конструкторы (`sub_597C40` и др.) обнуляют всё, так что клетка цели начинается клеткой `(0, 0)`, настоящей на каждой карте; здесь `None`, а не ноль, по той же причине,
    /// что у [`super::ai_node::LeafNode::new`]: ноль отправил бы тела в угол карты на первом же тике.
    #[must_use]
    pub fn new(kind: BotKind) -> Self {
        Self {
            kind,
            state: BotState::Searching,
            phase: BotPhase::Fresh,
            event: 0,
            target: None,
            target_cell: None,
            home: None,
            attack_turns: 0,
            rest_turns: 0,
            awaiting_panic: false,
            last_act: None,
        }
    }

    #[must_use]
    pub fn kind(&self) -> BotKind {
        self.kind
    }

    #[must_use]
    pub fn state(&self) -> BotState {
        self.state
    }

    #[must_use]
    pub fn phase(&self) -> BotPhase {
        self.phase
    }

    #[must_use]
    pub fn target(&self) -> Option<usize> {
        self.target
    }

    #[must_use]
    pub fn target_cell(&self) -> Option<usize> {
        self.target_cell
    }

    #[must_use]
    pub fn attack_turns(&self) -> i32 {
        self.attack_turns
    }

    #[must_use]
    pub fn rest_turns(&self) -> i32 {
        self.rest_turns
    }

    /// Что последний [`Self::tick`] поставил на мир.
    #[must_use]
    pub fn last_act(&self) -> Option<BotAct> {
        self.last_act
    }

    /// Зона, в которой узел может ходить, или `None` для класса без неё. `sub_598390` строит её из домашней клетки в момент чтения узла, поэтому `t_bot`, которому не сказали, где он живёт, зоны не имеет и ведёт себя как `a_bot` один ход.
    #[must_use]
    pub fn zone(&self) -> Option<BotZone> {
        match (self.kind, self.home) {
            (BotKind::Trading, Some(home)) => Some(BotZone {
                home,
                radius: TRADING_ZONE_RADIUS,
            }),
            _ => None,
        }
    }

    /// `sub_598390`: «домашняя клетка прочитана»: где живёт `t_bot` и центр его зоны. Для двух других классов no-op: поля у них нет, а зону, которой движок им не даёт, давать нельзя.
    pub fn set_home(&mut self, cell: usize) {
        if matches!(self.kind, BotKind::Trading) {
            self.home = Some(cell);
        }
    }

    /// Вызов диспетчера с `a2 == nullptr`: `*(this + 8) = 0` и больше ничего. Доказано дизассемблером: первая ветка всех трёх диспетчеров и ЕДИНСТВЕННЫЙ писатель фазы `0`; без него `sub_5AD060` шёл бы раз за жизнь узла, потому что хвост пишет `1`.
    pub fn begin_turn(&mut self) {
        self.phase = BotPhase::Fresh;
    }

    /// Доставка наблюдателя: подписан `sub_5AD6D0(this + 5, 7)`, это колбэк. Читатель есть у одного [`EVENT_OUT_OF_POINTS`] в шести обработчиках, остальное хранится и не разбирается, как у оригинала.
    pub fn on_event(&mut self, event: i32) {
        self.event = event;
    }

    /// `case 0`, `thinkSearching`: состояние, где бот проводит почти всю жизнь. Порядок движка; ПРОВАЛИВАНИЕ после выбора новой клетки настоящее: блок «дошел до заданной точки» в `sub_59BDE0` не возвращает, пока множество кандидатов не пусто: прибывший бот в том же тике выбирает новую клетку и идёт к ней.
    fn tick_searching(&mut self, world: &mut dyn BotWorld) -> bool {
        let zone = self.zone();
        // 1. «вижу цель - в атаку» (`0x695510`). Цель выбирается РАВНОМЕРНО СЛУЧАЙНО из всех видимых (`sub_5B5470(vec)` = `vec[sub_510C20(len)]`), а НЕ ближайшая, как у боевых классов. `r_bot` пропускает всю ветку: в `sub_59B880` нет `sub_5B4CB0` и поля цели.
        if !matches!(self.kind, BotKind::Repair) {
            let seen = world.visible_targets(zone);
            if !seen.is_empty() {
                let pick = world.roll_int(u32::try_from(seen.len()).unwrap_or(1)) as usize;
                self.target = seen.get(pick).copied();
                self.state = BotState::Attack;
                self.phase = BotPhase::Acting;
                self.attack_turns = 0;
                return false;
            }
        }

        // 2. «дошел до заданной точки» (`0x69553C`, `0x69598C`).
        if self.target_cell.is_none() || self.target_cell == world.here() {
            let cells = world.reachable_cells(zone);
            if cells.is_empty() {
                // «мне некуда ходить!!!» (`0x6959C0`, `0x69579C`): у `a_bot` строки нет (его поле проходимости ни с чем не пересекается), ветка та же и кончает ход там, где тело стоит.
                self.phase = BotPhase::Spent;
                return false;
            }
            let pick = world.roll_int(u32::try_from(cells.len()).unwrap_or(1)) as usize;
            self.target_cell = cells.get(pick).copied();
            // `r_bot` ЕЩЁ меняет здесь состояние, в этом вся его разница: `sub_59B880` пишет `*(this + 1) = 1` и `*(this + 10) = 0` в этой ветке, прибывший ремонтный бот тратит следующие три хода на «ремонт», а не идёт снова.
            if matches!(self.kind, BotKind::Repair) {
                self.state = BotState::Attack;
                self.attack_turns = 0;
                self.phase = BotPhase::Spent;
                return false;
            }
            // ...а два других проваливаются в ходьбу ниже, в том же тике.
        }

        // 3. «кончились мувпоинты» (`0x695574`, `0x6959E8`).
        if self.event == EVENT_OUT_OF_POINTS {
            self.event = 0;
            self.phase = BotPhase::Spent;
            return false;
        }

        // 4. «иду в заданную точку» (`0x6955A0`, `0x695A10`).
        let Some(cell) = self.target_cell else {
            self.phase = BotPhase::Spent;
            return false;
        };
        if world.walk_to(cell) {
            self.last_act = Some(BotAct::Walk);
        } else {
            // «заданная точка не достижима» (`0x6955CC`, `0x695A38`): клетка цели сбрасывается на клетку тела, следующий тик читает «прибыл» и выбирает снова.
            self.target_cell = world.here();
        }
        self.phase = BotPhase::Acting;
        false
    }

    /// `case 1`, `thinkAttack`: у двух классов из трёх ничего не стреляет. Доказано дизассемблером и авторскими строками: в `sub_59AEA0` и `sub_59B4F0` нет вызова `sub_5B71F0` или другого оружейного пути за 860 и 830 байт; рекламный бот, «атакующий» прохожего, идёт за ним.
    fn tick_attack(&mut self, world: &mut dyn BotWorld) -> bool {
        // `if (*(this + 2) == 1) ++counter`: счётчик растёт только на ПЕРВОМ тике хода, ход с постановкой ходьбы и возвратом не стоит двух.
        if self.phase == BotPhase::Running {
            self.attack_turns += 1;
        }
        // «прошло три тура» (`0x695600` `|ABOT|`, `0x695A68` `|RBOT|`).
        if self.attack_turns > BOT_ATTACK_TURNS {
            self.leave_attack();
            self.phase = BotPhase::Spent;
            return false;
        }

        if matches!(self.kind, BotKind::Repair) {
            return self.tick_repair(world);
        }

        let Some(target) = self.target else {
            self.leave_attack();
            self.phase = BotPhase::Spent;
            return false;
        };
        // «цель потеряна» (`0x695630`). `t_bot` задаёт здесь ВТОРОЙ вопрос и уходит по любому: «цель ушла из зоны торговли» (`0x695884`), `sub_5B5C70(target, this + 40) == 0`.
        let lost = !world.can_see(target)
            || self
                .zone()
                .is_some_and(|zone| !world.target_in_zone(target, zone));
        if lost {
            self.leave_attack();
            self.phase = BotPhase::Spent;
            return false;
        }
        // «кончились мувпоинты» (`0x695664`).
        if self.event == EVENT_OUT_OF_POINTS {
            self.event = 0;
            self.phase = BotPhase::Spent;
            return false;
        }
        // «идем к цели» (`0x695690`). Поле проходимости заливается в режиме **5** здесь и **4** в состоянии поиска (`0x59b03b push 5` против `0x59c116 push 4`); у порта один поток, различить нельзя.
        let Some(cell) = world.approach_cell(target) else {
            // «к цели нельзя подойти - на отдых» (`0x6956B0`).
            self.leave_attack();
            self.phase = BotPhase::Spent;
            return false;
        };
        if world.here() == Some(cell) {
            // Уже стоит на ней: движок отдаёт ход без маршрута.
            self.phase = BotPhase::Spent;
            return false;
        }
        if world.walk_to(cell) {
            self.last_act = Some(BotAct::Walk);
            self.phase = BotPhase::Acting;
        } else {
            // Та же строка `0x6956B0` второй раз: пустой маршрут тоже «нельзя подойти».
            self.leave_attack();
            self.phase = BotPhase::Spent;
        }
        false
    }

    /// Ремонтная половина `case 1`, `sub_59B200`, единственное место, где стреляет любой из шести классов. «Ремонт» — выстрел из собственного оружия бота в точку `(x + 1, y + 1, z + 1)` от его позиции, в воздух прямо над собой. Константа
    /// одна на три оси, ровно `1.0f`: `0x59b328 movss xmm0, dword ptr [0x68210c]`, по `0x68210C` `00 00 80 3f`; проверено по потоку инструкций, а не Hex-Rays (float-константы — то место, где декомпилятор уже врал).
    fn tick_repair(&mut self, world: &mut dyn BotWorld) -> bool {
        // «кончились мувпоинты» (`0x695A98`).
        if self.event == EVENT_OUT_OF_POINTS {
            self.event = 0;
            self.phase = BotPhase::Spent;
            return false;
        }
        // «будем стрелять» (`0x695AC4`), затем «выстрел пошел!!!» (`0x695AE8`) или строка ошибки (`0x695B10`).
        if world.shoot_above_self() {
            self.last_act = Some(BotAct::Repair);
            self.phase = BotPhase::Acting;
        } else {
            self.phase = BotPhase::Spent;
        }
        false
    }

    /// Куда бот идёт, когда три хода атаки кончились: не одно место для всех трёх классов.
    fn leave_attack(&mut self) {
        if self.kind.rests() {
            // `*(this + 1) = 2; *(this + 11) = 0`: счётчик отдыха обнуляется при ВХОДЕ, поэтому [`BOT_REST_TURNS`] читается так.
            self.state = BotState::Rest;
            self.rest_turns = 0;
        } else {
            // Хвост `sub_59B200`: `*(this + 1) = 0`. У ремонтного бота отдыха нет, он сразу возвращается выбирать новую клетку.
            self.state = BotState::Searching;
        }
    }

    /// `case 2`, `sub_59BC00` / `sub_59BCF0`: два хода стояния. Обработчики — одна функция на двух смещениях счётчика, поэтому одно тело на оба класса.
    fn tick_rest(&mut self) -> bool {
        self.rest_turns += 1;
        if self.rest_turns > BOT_REST_TURNS {
            // «на поиск новой цели!» (`0x6956E4`).
            self.state = BotState::Searching;
        }
        // ...иначе «отдыхаем» (`0x69570C`). В любом случае ход кончен.
        self.phase = BotPhase::Spent;
        false
    }

    /// Один кадр: `sub_59A520` / `sub_59AC10` / `sub_59AAE0`. `action_busy` — слот активности `+16`, `in_combat` — гейт `sub_5C3800`, `panic_holds` — ответ `sub_5AD010` ([`super::panic::PanicPlayer::busy`]).
    /// Половина `sub_5AD060` — дело вызывающего: синглтон, которому она назначает, один на игру и на узле жить не может.
    pub fn tick(
        &mut self,
        world: &mut dyn BotWorld,
        action_busy: bool,
        in_combat: bool,
        panic_holds: bool,
    ) -> Ticked {
        self.last_act = None;
        if action_busy {
            return Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0,
            };
        }
        // Боевой гейт с полярностью, принятой портом для всех классов (см. `CivilianNode::tick`: `sub_5C3800` не решён).
        if !in_combat {
            return Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0,
            };
        }
        if self.phase == BotPhase::Fresh {
            self.phase = BotPhase::Running;
            // `sub_5AD060(me)` идёт у вызывающего; это следующее за ним `*(this + 40) = 1`.
            self.awaiting_panic = true;
        }
        if self.awaiting_panic {
            if panic_holds {
                return Ticked {
                    fraction: 0.0,
                    turn_spent: false,
                    steps: 0,
                };
            }
            self.awaiting_panic = false;
        }

        // Все обработчики возвращают `0`, `while (1)` движка идёт ровно раз: один вызов вместо цикла, возврат обработчика сохранён, чтобы будущему чтению с `1` было куда лечь.
        let again = match self.state {
            BotState::Searching => self.tick_searching(world),
            BotState::Attack => self.tick_attack(world),
            BotState::Rest => self.tick_rest(),
        };
        debug_assert!(!again, "no bot handler of the original ever returns 1");

        if self.phase == BotPhase::Spent {
            self.phase = BotPhase::Running;
            Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 1,
            }
        } else {
            Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 1,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Мир из простых чисел: трейт нужен, чтобы вести машину без уровня.
    struct Bench {
        rolls: Vec<u32>,
        here: Option<usize>,
        visible: Vec<usize>,
        reachable: Vec<usize>,
        walk_ok: bool,
        can_see: bool,
        in_zone: bool,
        approach: Option<usize>,
        shot_ok: bool,
        walked: Vec<usize>,
        shots: u32,
        zones_asked: Vec<Option<BotZone>>,
    }

    impl Bench {
        fn new() -> Self {
            Self {
                rolls: Vec::new(),
                here: Some(100),
                visible: Vec::new(),
                reachable: vec![7, 8, 9],
                walk_ok: true,
                can_see: true,
                in_zone: true,
                approach: Some(42),
                shot_ok: false,
                walked: Vec::new(),
                shots: 0,
                zones_asked: Vec::new(),
            }
        }
    }

    impl BotWorld for Bench {
        fn roll_int(&mut self, n: u32) -> u32 {
            if self.rolls.is_empty() {
                return 0;
            }
            self.rolls.remove(0) % n.max(1)
        }
        fn here(&self) -> Option<usize> {
            self.here
        }
        fn visible_targets(&mut self, zone: Option<BotZone>) -> Vec<usize> {
            self.zones_asked.push(zone);
            self.visible.clone()
        }
        fn reachable_cells(&mut self, zone: Option<BotZone>) -> Vec<usize> {
            self.zones_asked.push(zone);
            self.reachable.clone()
        }
        fn walk_to(&mut self, cell: usize) -> bool {
            if self.walk_ok {
                self.walked.push(cell);
            }
            self.walk_ok
        }
        fn can_see(&self, _target: usize) -> bool {
            self.can_see
        }
        fn target_in_zone(&self, _target: usize, _zone: BotZone) -> bool {
            self.in_zone
        }
        fn approach_cell(&mut self, _target: usize) -> Option<usize> {
            self.approach
        }
        fn shoot_above_self(&mut self) -> bool {
            self.shots += 1;
            self.shot_ok
        }
    }

    fn run(node: &mut BotNode, world: &mut Bench) -> Ticked {
        node.tick(world, false, true, false)
    }

    #[test]
    fn a_busy_activity_slot_stops_the_machine_dead() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, true, true, false);
        assert_eq!(ticked.steps, 0);
        assert!(!ticked.turn_spent);
        assert_eq!(node.state(), BotState::Searching);
        assert!(world.walked.is_empty());
    }

    #[test]
    fn out_of_combat_the_turn_is_declared_spent_without_thinking() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, false, false, false);
        assert!(ticked.turn_spent);
        assert_eq!(ticked.fraction, 1.0);
        assert_eq!(ticked.steps, 0);
        assert!(world.walked.is_empty());
    }

    #[test]
    fn a_playing_panic_reaction_holds_the_turn_and_the_node_does_not_think() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        let ticked = node.tick(&mut world, false, true, true);
        assert!(!ticked.turn_spent);
        assert_eq!(ticked.fraction, 0.0);
        assert!(world.walked.is_empty());
        // ...и в следующем кадре всё ещё ждёт.
        let ticked = node.tick(&mut world, false, true, true);
        assert!(!ticked.turn_spent);
    }

    #[test]
    fn begin_turn_reopens_the_panic_gate() {
        let mut node = BotNode::new(BotKind::Advertising);
        assert_eq!(node.phase(), BotPhase::Fresh);
        let mut world = Bench::new();
        let _ = run(&mut node, &mut world);
        assert_ne!(node.phase(), BotPhase::Fresh);
        node.begin_turn();
        assert_eq!(node.phase(), BotPhase::Fresh);
    }

    #[test]
    fn a_seen_target_is_drawn_uniformly_and_not_taken_nearest() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.visible = vec![11, 22, 33];
        // `sub_5B5470` индексирует одной выборкой `sub_510C20(len)`.
        world.rolls = vec![2];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.target(), Some(33), "the THIRD entity, not the first");
        assert_eq!(node.state(), BotState::Attack);
        assert_eq!(node.attack_turns(), 0);
    }

    #[test]
    fn arriving_draws_a_new_cell_and_walks_to_it_in_the_same_tick() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.reachable = vec![70, 80, 90];
        world.rolls = vec![1];
        let ticked = run(&mut node, &mut world);
        assert_eq!(node.target_cell(), Some(80));
        assert_eq!(world.walked, vec![80], "the fall-through is real");
        assert!(!ticked.turn_spent, "an activity was queued, phase 2");
    }

    #[test]
    fn an_empty_pass_field_ends_the_turn_where_the_body_stands() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.reachable = Vec::new();
        let ticked = run(&mut node, &mut world);
        assert!(ticked.turn_spent);
        assert!(world.walked.is_empty());
    }

    #[test]
    fn an_unreachable_point_is_reset_to_the_body_own_cell() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.reachable = vec![55];
        world.walk_ok = false;
        let _ = run(&mut node, &mut world);
        assert_eq!(
            node.target_cell(),
            Some(100),
            "reset to `here`, so the next tick draws again"
        );
    }

    #[test]
    fn out_of_move_points_ends_the_turn_and_clears_the_event() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        // Уже стоящий на клетке, к которой шёл, выбрал бы новую; поэтому дан дом, на котором он НЕ стоит.
        node.set_home(0);
        let mut world2 = Bench::new();
        world2.reachable = vec![13];
        let _ = run(&mut node, &mut world2);
        assert_eq!(node.target_cell(), Some(13));
        node.on_event(EVENT_OUT_OF_POINTS);
        node.begin_turn();
        let ticked = node.tick(&mut world, false, true, false);
        assert!(ticked.turn_spent);
        assert!(world.walked.is_empty(), "no walk on the out-of-points turn");
    }

    #[test]
    fn attack_runs_three_turns_and_then_rests_for_two() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.visible = vec![5];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Attack);

        // Три хода следования.
        for turn in 1..=3 {
            node.begin_turn();
            let _ = run(&mut node, &mut world);
            assert_eq!(node.attack_turns(), turn, "turn {turn}");
            assert_eq!(node.state(), BotState::Attack);
        }
        // Четвёртый читает `4 > 3`.
        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Rest);
        assert_eq!(node.rest_turns(), 0, "zeroed on the way in");

        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Rest, "first rest turn");
        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Searching, "exactly two rest turns");
    }

    #[test]
    fn an_advertising_bot_never_fires() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.visible = vec![5];
        for _ in 0..6 {
            node.begin_turn();
            let _ = run(&mut node, &mut world);
        }
        assert_eq!(world.shots, 0);
    }

    #[test]
    fn losing_sight_of_the_target_sends_the_bot_to_rest() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.visible = vec![5];
        let _ = run(&mut node, &mut world);
        world.can_see = false;
        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Rest);
    }

    /// «к цели нельзя подойти - на отдых» (`0x6956B0`): `approach_cell == None` (цель-«остров», волна в неё ни разу не упёрлась) уводит узел в `Rest` этим же тиком без попытки маршрута; ход отдан, сторона не виснет.
    #[test]
    fn an_unapproachable_target_sends_the_bot_to_rest_without_a_walk() {
        let mut node = BotNode::new(BotKind::Advertising);
        let mut world = Bench::new();
        world.visible = vec![5];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Attack);
        world.approach = None;
        node.begin_turn();
        let ticked = run(&mut node, &mut world);
        assert_eq!(
            node.state(),
            BotState::Rest,
            "«к цели нельзя подойти - на отдых»"
        );
        assert!(ticked.turn_spent, "ход отдан сразу, а не застрял");
        assert!(world.walked.is_empty(), "в никуда узел не идёт");
    }

    #[test]
    fn only_a_trading_bot_has_a_zone_and_only_once_it_knows_its_home() {
        let mut trading = BotNode::new(BotKind::Trading);
        assert_eq!(trading.zone(), None, "no home read yet");
        trading.set_home(4);
        assert_eq!(
            trading.zone(),
            Some(BotZone {
                home: 4,
                radius: TRADING_ZONE_RADIUS
            })
        );
        let mut advertising = BotNode::new(BotKind::Advertising);
        advertising.set_home(4);
        assert_eq!(advertising.zone(), None, "a_bot has no such field");
    }

    #[test]
    fn a_trading_bot_asks_the_world_only_about_its_zone() {
        let mut node = BotNode::new(BotKind::Trading);
        node.set_home(4);
        let mut world = Bench::new();
        let _ = run(&mut node, &mut world);
        assert!(
            world
                .zones_asked
                .iter()
                .all(|zone| zone == &node.zone() && zone.is_some()),
            "every seam call carried the zone: {:?}",
            world.zones_asked
        );
    }

    #[test]
    fn a_target_that_leaves_the_trading_zone_is_dropped_even_while_visible() {
        let mut node = BotNode::new(BotKind::Trading);
        node.set_home(4);
        let mut world = Bench::new();
        world.visible = vec![5];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Attack);
        world.can_see = true;
        world.in_zone = false;
        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Rest, "«цель ушла из зоны торговли»");
    }

    #[test]
    fn a_repair_bot_never_looks_for_a_target() {
        let mut node = BotNode::new(BotKind::Repair);
        let mut world = Bench::new();
        world.visible = vec![5, 6, 7];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.target(), None);
        assert!(
            world.zones_asked.len() == 1,
            "only the pass-field call was made"
        );
    }

    #[test]
    fn arriving_puts_a_repair_bot_straight_into_its_repair_turns() {
        let mut node = BotNode::new(BotKind::Repair);
        let mut world = Bench::new();
        world.reachable = vec![70];
        let ticked = run(&mut node, &mut world);
        assert_eq!(node.target_cell(), Some(70));
        assert_eq!(node.state(), BotState::Attack, "no fall-through for r_bot");
        assert!(ticked.turn_spent);
        assert!(world.walked.is_empty(), "r_bot does NOT walk in that tick");
    }

    #[test]
    fn a_repair_bot_shoots_for_three_turns_and_then_goes_back_to_searching() {
        let mut node = BotNode::new(BotKind::Repair);
        let mut world = Bench::new();
        world.shot_ok = true;
        world.reachable = vec![70];
        let _ = run(&mut node, &mut world);
        assert_eq!(node.state(), BotState::Attack);
        for _ in 0..3 {
            node.begin_turn();
            let _ = run(&mut node, &mut world);
        }
        assert_eq!(world.shots, 3, "three shots, one per turn");
        assert_eq!(node.state(), BotState::Attack);
        node.begin_turn();
        let _ = run(&mut node, &mut world);
        assert_eq!(
            node.state(),
            BotState::Searching,
            "r_bot has no rest state at all"
        );
        assert!(!BotKind::Repair.rests());
    }

    #[test]
    fn a_refused_shot_is_the_engine_own_branch_and_costs_the_turn() {
        let mut node = BotNode::new(BotKind::Repair);
        let mut world = Bench::new();
        world.shot_ok = false;
        world.reachable = vec![70];
        let _ = run(&mut node, &mut world);
        node.begin_turn();
        let ticked = run(&mut node, &mut world);
        assert_eq!(world.shots, 1);
        assert!(ticked.turn_spent, "«выстрел не пошел» ends the turn");
        assert_eq!(node.state(), BotState::Attack, "and stays in the state");
    }

    #[test]
    fn the_default_seam_refuses_the_shot() {
        struct Bare;
        impl BotWorld for Bare {
            fn roll_int(&mut self, _n: u32) -> u32 {
                0
            }
            fn here(&self) -> Option<usize> {
                None
            }
            fn visible_targets(&mut self, _zone: Option<BotZone>) -> Vec<usize> {
                Vec::new()
            }
            fn reachable_cells(&mut self, _zone: Option<BotZone>) -> Vec<usize> {
                Vec::new()
            }
            fn walk_to(&mut self, _cell: usize) -> bool {
                false
            }
            fn can_see(&self, _target: usize) -> bool {
                false
            }
            fn target_in_zone(&self, _target: usize, _zone: BotZone) -> bool {
                false
            }
            fn approach_cell(&mut self, _target: usize) -> Option<usize> {
                None
            }
        }
        assert!(!Bare.shoot_above_self());
    }

    #[test]
    fn the_measured_constants_are_the_measured_values() {
        assert_eq!(ACTIVITY_BOT, 0x47);
        assert_eq!(BOT_ATTACK_TURNS, 3);
        assert_eq!(BOT_REST_TURNS, 1);
        assert_eq!(TRADING_ZONE_RADIUS, 10);
        assert_eq!(EVENT_OUT_OF_POINTS, 7);
        assert_eq!(BotKind::Advertising.log_prefix(), "|ABOT|");
        assert_eq!(BotKind::Trading.log_prefix(), "|TBOT|");
        assert_eq!(BotKind::Repair.log_prefix(), "|RBOT|");
    }
}
