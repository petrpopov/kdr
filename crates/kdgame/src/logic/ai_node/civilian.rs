//! Узел гражданского (`CivilianNode`): мир, состояния и тик.

use super::*;

/// Состояния `CivilianNode::tick` (`sub_59A760`, vtable `0x6953CC` слот 2): машина за `randomNPC(<n>)`, не лист и не штурм.
///
/// Доказано дизассемблером: диспетчер — настоящий `switch` по `+8` узла:
///
/// ```asm
/// 0x0059a7d9  cmp eax, 0xA
/// 0x0059a7dc  ja  0x59a7ef                    ; the default arm -- see the trap below
/// 0x0059a7de  jmp dword ptr [eax*4 + 0x59a8ac]
/// ```
///
/// и одиннадцать dword по `0x59A8AC` из образа — одиннадцать целей ниже.
///
/// # Ловушка, которую порт намеренно НЕ воспроизводит
///
/// Ветка `default` прыгает на тот же `test bl, bl / jne`, где `bl` инициализирован `1`: любое состояние выше `10` крутится в `tick` вечно,
/// а `sub_59ADE0` (слот 8, «выключить узел») пишет как раз `11`. Это контракт владельца: перестать тикать узел, когда `sub_59AE40` (слот 7)
/// ответил «закончил». Владелец ([`super::ai_turn::AiSide`]) спрашивает это до входа в машину, так что [`CivilianState::Finished`] выходит из цикла.
///
/// * `0` не ходьба: это решение на тик; ходит `3`, `4` и `8`;
/// * случай `10` представлен: ветка, пишущая `10`, обходит СОБСТВЕННЫЙ контейнер тела (`sub_520630(sub_538050(body), .., 8, 2)`), это ПЕРЕЗАРЯДКА ([`CivilianNode::tick_ammo`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CivilianState {
    /// `0` `sub_598EB0`: корневое решение. Тревога -> `6`/`4`, отложенная пауза -> `2`, бюджет простоя больше `3` -> `8`/`6`, иначе `1`.
    Root,
    /// `1`: встроено в диспетчер: `*a2 = 1`, состояние обратно в `0`, доля `1.0`; ход доигран.
    Done,
    /// `2` `sub_599AF0`: отсчёт паузы.
    Wait,
    /// `3` `sub_599020`: взять точку из `CheckPoints` и идти к ней.
    GoToPoint,
    /// `4` `sub_5993A0`: БЕЖАТЬ по вектору, сохранённому при попадании.
    Flee,
    /// `5` `sub_598A00`: прибытие: повернуться на направление точки и взвести паузу, если точка просила.
    Arrived,
    /// `6` `sub_598550`: ВООРУЖЁННЫЙ гражданский отстреливается по фракции из своей враждебной маски.
    Engage,
    /// `7` `sub_599CB0`: сказать что-то про объекты в `1.0` от тела.
    Comment,
    /// `8` `sub_599B30`: 40% пойти к ближайшей «точке интереса» вместо точки маршрута.
    GoToInterest,
    /// `9` `sub_599EA0`: оружие и боеприпасы.
    Ammo,
    /// `10`: встроено в диспетчер: ожидание, остающееся после перезарядки в `9`. Доказано дизассемблером (`0x0059a85b movss xmm0, [0x70D960] / comiss xmm0, [esi+0x18] /
    /// jbe`): пока часы не прошли `+24` узла, тик кончается здесь (единственная из одиннадцати веток не пишет `*a2`); после, состояние возвращается в `9`, и `switch` входится заново в ТОМ ЖЕ тике.
    ReloadCooldown,
    /// `11`: записано `sub_59ADE0`: узел выключен; не случай `switch`, см. ловушку в доке типа.
    Finished,
}

/// Что `CivilianNode::tick` попросил у мира в этом кадре, для отчёта вызывающего. Действия идут ЧЕРЕЗ [`CivilianWorld`], потому что несколько
/// состояний ветвятся по успеху (состояние `3` повторяет до шести раз с новой точкой); это только отчёт.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CivilianAct {
    /// Поставлен `MoveActivity` (`sub_5AD870`, маска `0x27`): состояния `3`, `4`, `8`.
    Walk,
    /// Поставлен `RotateActivity` (`sub_5AE170`, маска `3`): состояние `5`.
    Turn,
    /// Поставлена атака (`sub_5AE2E0`) на это тело: состояние `6`.
    Shoot(usize),
    /// Лежащий ствол взят в руки: охота состояния `9` (`sub_599EA0`, else).
    TakeWeapon,
}

/// Швы `CivilianNode` с идущим уровнем, уже привязанные к ОДНОМУ телу. Не [`super::ai_turn::Sensed`]: машина спрашивает В СЕРЕДИНЕ
/// обработчиков и ветвится по ответам (состояние `3` строит до шести маршрутов за тик, `4` до семи клеток), снимок до тика этого не выразил бы.
/// [`super::ai_turn::AiSide`] подгоняет `dyn AiWorld` и индекс тела под это.
pub trait CivilianWorld {
    /// `sub_510C20(n)`: равномерное целое на `[0, n - 1]`.
    fn roll_int(&mut self, n: u32) -> u32;
    /// `sub_510BE0()`: равномерное вещественное на `[0, 1]`, закрытое сверху ([`super::rng::Lehmer::next_f32`]).
    fn roll_real(&mut self) -> f32;
    /// `sub_5B5370`: клетка тела.
    fn here(&self) -> Option<usize>;
    /// Слот 3 `CheckPoints`: точка, к которой тело идёт сейчас.
    fn point(&mut self) -> Option<crate::logic::checkpoints::CheckPoint>;
    /// Слот 5 `CheckPoints` (и слоты 4, 6, которые кругу не нужны): к следующей точке; для `CircleCheckPoints` это новая выборка, `sub_523EF0`.
    fn next_point(&mut self);
    /// `sub_55C2E0` + `sub_5AD870(..., 0x27)`: маршрут к `cell` и постановка ходьбы; `false` — пустой маршрут движка, из-за него оборачивается каждый цикл повтора.
    ///
    /// Все три ходячих состояния (`3`, `4`, `8`) передают маску `0x27`, не `0x3A7` врагов ([`super::activity::MASK_MOVE`]): у гражданского нет декораторов
    /// `0x200`/`0x100`/`0x80`. Что они включают, не прочитано, мувер порта маску хода не читает, различие записано здесь, а не константой, которую никто не читает.
    fn walk_to(&mut self, cell: usize) -> bool;
    /// `sub_5AE170(body, facing, 3)`: поворот на собственное направление точки маршрута.
    fn turn_to(&mut self, facing: f32) -> bool;
    /// `sub_5993A0`: `(*(vtbl + 12))(character)`, скаляр, который проверяется `>= 2` и затем идёт как расстояние В КЛЕТКАХ ([`CivilianNode::tick_flee`]: порт кормит его очками хода).
    fn range(&self) -> i32;
    /// `sub_5B23E0(sub_516680(character))`: скаляр, который `sub_598EB0` проверяет `> 3`.
    fn wander_budget(&self) -> i32;
    /// `sub_597BA0`: «есть ли предмет типа 8 (режим 1)». Решает `6` против `4` на пути тревоги и поднимает ли попадание флаг тревоги вообще.
    fn weapon_nearby(&self) -> bool;
    /// `sub_516A10(character, 1) != 0 && sub_538050(it) != 0`: предмет категории `1` с непустым стеком, заряженное оружие в руке.
    fn loaded_weapon(&self) -> bool;
    /// Только `sub_516A10(character, 1) != 0`: оружие в руках, ПУСТОЕ ИЛИ НЕТ. Два вопроса — один `if`/`else` в `sub_599EA0` и выбирают разные ветки:
    /// с патронами идёт домой (`0`), без патронов перезаряжается, совсем без оружия охотится; ответ [`Self::loaded_weapon`] убрал бы среднюю ветку.
    fn has_weapon(&self) -> bool;
    /// Средняя ветка `sub_599EA0`: ПЕРЕЗАРЯДИТЬ оружие в руках из собственных стеков тела; ожидание состояния `10` потом делает её ходом.
    ///
    /// Не подбор с земли: итератор `sub_520630(sub_538050(body), .., 8, 2)` открыт на собственном контейнере, принимается предмет с типом боеприпаса
    /// оружия (`sub_537860(weapon) == sub_537850(item)`): либо весь стек (`sub_538050(item) <= sub_537F70(weapon)`, магазин не переполняется), либо
    /// отщепляется магазин. `false`, если ничего не подошло: узел падает в тот же хвост, что ветка «оружия нет вовсе».
    fn reload(&mut self) -> bool;
    /// `sub_545F70(entity->graphHuman(), 1 | 2)`: испуганный гражданский БЕЖИТ. Доказано дизассемблером; это [`super::movepoints::set_gait`]:
    ///
    /// ```asm
    /// 0x00598ae7  push 1                 ; sub_598AB0, "somebody hit me"
    /// 0x00598aeb  call dword ptr [edx + 0x10]
    /// 0x00598af0  call 0x545f70          ;   -> gait = 1 = RUN
    /// 0x00598f39  push 2                 ; sub_598EB0, +40 has counted down to zero
    /// 0x00598f3d  call dword ptr [edx + 0x10]
    /// 0x00598f42  call 0x545f70          ;   -> gait = 2 = WALK
    /// ```
    ///
    /// (`push` принадлежит `sub_545F70`, `ret 4`; вызов vtable между ними аргументов не берёт и достаёт `GraphHuman`; Hex-Rays согласен: `sub_545F70(v7, 1)`.)
    /// Тот же `sub_545F70` зовут три кнопки позы (`sub_5731D0`, `sub_573240`, `sub_5732F0`), `1` там тоже бег.
    ///
    /// Попадание не включает особую анимацию: гражданский бежит десять тиков и возвращается к ходьбе, по цене бега порта [`super::movepoints::mp_per_hex`].
    fn set_gait(&mut self, gait: Gait);
    /// Скан тел `sub_598550`: первая сущность, чей байт фракции (`sub_516670`) пересекается с `factions` и в которую `sub_528330` разрешает стрелять отсюда.
    fn hostile_in_sight(&self, factions: u32) -> Option<usize>;
    /// `sub_5AE2E0(..., 0x17087, ...)`: поставить выстрел.
    fn shoot(&mut self, target: usize) -> bool;
    /// `my position - his position`: вектор, по которому бежит состояние `4`.
    fn away_from(&self, target: usize) -> Option<[f32; 3]>;
    /// Проекция `sub_5993A0`: собственная клетка в мировых XY плюс `range * direction`, обратно через `sub_40E9F0`; `None`, если результат за картой или в заблокированной клетке.
    fn flee_cell(&self, away: [f32; 3], range: i32) -> Option<usize>;
    /// Тот же тест для запасного смещения `(dx, dy)` ОТ ТЕКУЩЕЙ клетки.
    fn cell_offset(&self, dx: i32, dy: i32) -> Option<usize>;
    /// `sub_5B59A0`: клетка ближайшего объекта типа `7`, «точки интереса» состояния `8`.
    fn interest_cell(&mut self) -> Option<usize>;
    /// Взять ПЕРВЫЙ ДОСТИЖИМЫЙ лежащий ствол В РУКИ: охота ветки «оружия нет вовсе» (`sub_599EA0`, else): скан тип-8/режим-1, достижимость
    /// `sub_527F80(1, entity, item, 3, ...)` и `sub_516F50(container, 3, item)`. Цены MP у тела `sub_599EA0` нет. `false` — оружия в досягаемости нет.
    fn take_ground_weapon(&mut self) -> bool;
}

/// Сколько тиков держится испуганная поза после попадания: `0x00598ad9 mov [edi+0x28], 0xA`.
pub const CIVILIAN_SCARED_TICKS: i32 = 10;

/// Собственный гейт бюджета `sub_5993A0`: ниже него состояние сразу отдаёт ход (`0x005993e1 cmp eax, 2 / jl`).
/// То, что скаляр это очки хода, вывод, не доказательство: то же число десять инструкций спустя идёт как расстояние в клетках ([`CivilianWorld::range`]).
pub const CIVILIAN_FLEE_MIN_RANGE: i32 = 2;

/// Гейт `sub_598EB0` на любое действие в этом тике: `sub_5B23E0(...) > 3`.
pub const CIVILIAN_IDLE_MIN_BUDGET: i32 = 3;

/// Шанс, с которым состояние `8` берёт ход к точке интереса. Доказано дизассемблером: `0x00599bce comiss xmm0, dword ptr [0x6849d8] / ja`, по `0x6849D8`
/// `cd cc cc 3e` = `0x3ECCCCCD`. Выборка строго ВЫШЕ отказывает, ветка берётся в 40%. Записано битами, а не `0.4`: это разные `f32`, сравнение `<=`.
pub const CIVILIAN_INTEREST_CHANCE: f32 = f32::from_bits(0x3ECC_CCCD);

/// `CivilianNode`: `sub_59A760` и девять обработчиков, на которые она диспетчеризует.
///
/// Имена полей по сериализатору (`sub_597F40` пишет `+60, +40, +56, +36, +32, +20, +8, +12, +16` и затем объект `CheckPoints`: так доказано, что состояние,
/// а что scratch).
///
/// # Что порт опускает
///
/// * поля ответа `+12`/`+16`/`+20`/`+24` и эпилог `sub_59A0E0`, который ими качает. Все обращения к этим четырём смещениям во всех шестнадцати функциях
///   класса: `+12`, `+16`, `+20` пишут состояния `0`, `1`, `2`, `5`, `sub_598AB0` (`+12 = 1`, `+20 = 3`) и `sub_599750` (та же пара), читает **только `sub_59A0E0`**,
///   она считает `+20` вниз и взводит `+24` от `(*(vtbl + 24))(bodyData->+16, 6 | 9)`. Вся подсистема нужна для тайминга РЕЧИ (`sub_544D00`); не хватает приёмника
///   реплик и смысла акцессора ( возвращает абсолютное время; `sub_59A9B0` `FixedNPCNode` использует его индекс `9` так же). Перенос счётчиков без них добавил бы состояние, которое никто не читает;
/// * тело состояния `7`, `sub_599CB0`: то же и ещё нужен набор объектов уровня в `1.0` от тела, а индекса типизированных объектов движка у порта нет (из-за этого же
///   [`CivilianWorld::interest_cell`] в живой игре отвечает `None`). Переход обратно в `0` портирован;
/// * событие шума `sub_599750`, id наблюдателя `6`. Радиус доказан: `0x005997cc movss xmm0, [0x682ac4] / comiss xmm0, xmm2 / jbe`, по `0x682AC4` `00 00 c8 42` = `100.0`,
///   сравнивается с КВАДРАТОМ расстояния, радиус **10.0** мировых единиц. Не портирован: тело обработчика — `+20 = 3; +12 = 1`, поля ответа; гражданский, слышащий выстрел
///   рядом, не бежит и не меняет состояние, а начинает говорить; без приёмника реплик это была бы пустышка с вызывающим;
/// * ветка «оружия нет вовсе» состояния `9` (`sub_516A10(character, 2047)`, скан типа 8/режима 1 `sub_527F80`) портирована охотой `take_ground_weapon`;
/// * длина ожидания состояния `10` (счётчики `sub_59A0E0` выше): сам гейт портирован, значение даёт тот же неопознанный акцессор, индекс `8` ([`CivilianNode::tick_reload_wait`]).
///
/// Испуганная походка (`sub_545F70(.., 1)` при попадании и `(.., 2)` через десять тиков) это [`super::movepoints::set_gait`] ([`CivilianWorld::set_gait`]); перезарядка (половина `9` и `10`) — [`CivilianWorld::reload`].
///
/// # У этого класса нет авторской страховки
///
/// Движок печатает русскую строку при каждой смене состояния девяти БОЕВЫХ узлов (`crates/kdgame/recon/AI-STATE-LOG-STRINGS.md`) и **ни одной** для гражданских:
/// каждый переход снят с потока инструкций, сверить не с чем.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CivilianNode {
    /// `+8`.
    pub(super) state: CivilianState,
    /// `+36`: сколько тиков паузы ещё должно; взводится только состоянием `5` и только если точка просила ([`super::checkpoints::CheckPoint::wait`]).
    pub(super) wait_counter: i32,
    /// `+40`: тиков испуганной позы осталось (считается, не показывается).
    pub(super) scared_ticks: i32,
    /// `+32`: «что-то попало в меня с прошлого тика».
    pub(super) alarmed: bool,
    /// `+56`: КОДЫ ФРАКЦИЙ, с которыми тело рассорилось, через ИЛИ (`super::turn::Side::code`: игрок `4`, враг `2`, гражданский `8`). Пусто, пока кто-то не выстрелит в тело.
    pub(super) hostile_factions: u32,
    /// `+44/+48/+52`: направление ОТ того, что попало в тело. Scratch и у оригинала (`sub_597F40` не сериализует).
    pub(super) away: [f32; 3],
    /// Что поставил последний тик, для отчёта вызывающего (поля оригинала нет).
    pub(super) last_act: Option<CivilianAct>,
}

impl Default for CivilianNode {
    fn default() -> Self {
        Self::new()
    }
}

impl CivilianNode {
    /// Узел в [`CivilianState::Root`], злиться не на что.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: CivilianState::Root,
            wait_counter: 0,
            scared_ticks: 0,
            alarmed: false,
            hostile_factions: 0,
            away: [0.0; 3],
            last_act: None,
        }
    }

    #[must_use]
    pub fn state(&self) -> CivilianState {
        self.state
    }

    /// `+56`.
    #[must_use]
    pub fn hostile_factions(&self) -> u32 {
        self.hostile_factions
    }

    /// `+40`.
    #[must_use]
    pub fn scared_ticks(&self) -> i32 {
        self.scared_ticks
    }

    /// `+36`.
    #[must_use]
    pub fn wait_counter(&self) -> i32 {
        self.wait_counter
    }

    /// Что поставил на мир последний [`Self::tick`].
    #[must_use]
    pub fn last_act(&self) -> Option<CivilianAct> {
        self.last_act
    }

    /// Поставить узел в заданное состояние (для тестов и восстановления; сериализатор оригинала `sub_597F40` читает `+8` прямо из потока).
    pub fn set_state(&mut self, state: CivilianState) {
        self.state = state;
    }

    /// `sub_59ADE0`, слот 8: `*(this + 8) = 11`, затем слот 7.
    pub fn stop(&mut self) {
        self.state = CivilianState::Finished;
    }

    /// `sub_59AE40`, слот 7: `*(this + 8) == 11 && *(this + 64) == 0`; второй член — слот активности, у порта в сцене, его передаёт вызывающий.
    #[must_use]
    pub fn is_stopped(&self, action_busy: bool) -> bool {
        self.state == CivilianState::Finished && !action_busy
    }

    /// `sub_598AB0`, событие `5` наблюдателя `sub_59AD60`: в меня ПОПАЛИ.
    ///
    /// Доказано дизассемблером (`0x598abf..0x598b2e`), единственное чувство этого класса: нет обработчиков гибели соседа, вида врага, чужой тревоги;
    /// враг входит в мир гражданского, только стреляя в него. Остальные три выдумывать нельзя.
    ///
    /// `attacker` — `None`, когда `a2` движка нулевой: поза и счётчик всё равно идут, остальное нет. Первое действие движка (`sub_59C750(a3)` против `+60`:
    /// жертва ли это тело) здесь работа вызывающего, он уже нашёл узел.
    pub fn on_hit(&mut self, world: &mut dyn CivilianWorld, attacker: Option<CivilianAttacker>) {
        self.scared_ticks = CIVILIAN_SCARED_TICKS;
        // `0x00598ad9 mov [edi+0x28], 0xA`, затем `sub_545F70(graphHuman, 1)`; порядок движка: счётчик и походка ДО взгляда на атакующего, так что попадание ниоткуда
        // (`a2 == nullptr`, взрыв без владельца) всё равно заставляет тело бежать.
        world.set_gait(Gait::Run);
        // Поля ответа `+12 = 1` / `+20 = 3` — единственные другие записи, не переносятся (док типа).
        let Some(attacker) = attacker else {
            return;
        };
        self.hostile_factions |= attacker.faction;
        // `if (!sub_597BA0(this)) *(this+32) = 1`: тревога поднимается, только когда оружия достать НЕЛЬЗЯ, и это отправляет тело в `4` (бег), а не в `6` (ответный огонь).
        if !attacker.weapon_nearby {
            self.alarmed = true;
        }
        self.away = attacker.away;
    }

    /// `case 0`, `sub_598EB0`: решение на тик (не ходьба).
    pub(super) fn tick_root(&mut self, world: &mut dyn CivilianWorld) -> bool {
        // `*(this+16) = *(this+12); *(this+12) = 0`: паркует режим ответа. Не портировано.
        if self.alarmed {
            // `2 * sub_597BA0(this) + 4`: оружие в досягаемости значит ответный огонь, иначе бег.
            let armed = world.weapon_nearby();
            self.alarmed = false;
            self.state = if armed {
                CivilianState::Engage
            } else {
                CivilianState::Flee
            };
            return true;
        }
        if self.wait_counter > 0 {
            self.state = CivilianState::Wait;
            return true;
        }
        // `0x00598f24 test ecx, ecx / je`: счётчик трогается только при ненулевом, и ходьба возвращается в тик, когда он ДОСТИГ нуля, а не во все после.
        if self.scared_ticks != 0 {
            self.scared_ticks -= 1;
            if self.scared_ticks <= 0 {
                world.set_gait(Gait::Walk);
            }
        }
        if world.wander_budget() > CIVILIAN_IDLE_MIN_BUDGET {
            // `2 * (*(this+56) == 0) + 6`: не на кого злиться значит гулять.
            self.state = if self.hostile_factions == 0 {
                CivilianState::GoToInterest
            } else {
                CivilianState::Engage
            };
            return true;
        }
        self.state = CivilianState::Done;
        false
    }

    /// `case 2`, `sub_599AF0`: всегда перенаправляется.
    pub(super) fn tick_wait(&mut self) -> bool {
        self.wait_counter -= 1;
        self.state = if self.wait_counter > 0 {
            CivilianState::Done
        } else {
            // ...и `*(this+16) = 0`, припаркованный режим ответа, которого у порта нет.
            CivilianState::Root
        };
        true
    }

    /// `case 3`, `sub_599020`: идти к текущей точке маршрута, повторяя с новыми точками; здесь на деле происходят блуждания `randomNPC(<n>)`:
    ///
    /// ```text
    /// attempts = sub_510C20(6) + 1                 -- 1..6
    /// repeat attempts times:
    ///     point = CheckPoints slot 3               -- the CURRENT point, not a new one
    ///     route = sub_55C2E0(body, point)
    ///     if route non-empty and the cell is not blocked: state = 5, queue the walk, done
    ///     repeat sub_510C20(11) times:             -- 0..10 times, so a retry may re-use the
    ///         CheckPoints slot 5                   --   same point
    /// state = 1
    /// ```
    ///
    /// Всегда отвечает «не перенаправлять» (`return 0`).
    pub(super) fn tick_go_to_point(&mut self, world: &mut dyn CivilianWorld) -> bool {
        let attempts = world.roll_int(6) + 1;
        for _ in 0..attempts {
            if let Some(point) = world.point() {
                if world.walk_to(point.cell) {
                    self.last_act = Some(CivilianAct::Walk);
                    self.state = CivilianState::Arrived;
                    return false;
                }
            }
            let redraws = world.roll_int(11);
            for _ in 0..redraws {
                world.next_point();
            }
        }
        self.state = CivilianState::Done;
        false
    }

    /// `case 4`, `sub_5993A0`: БЕЖАТЬ, единственный числовой тест бюджета в классе.
    ///
    /// Это НЕ [`super::ai_turn::Mood::Fleeing`], сливать нельзя: `sub_5834E0` (`StrategyDetail::UsualPanicSelector`) форсирует `normal`, когда
    /// `sub_516670(body) == 8`, а `super::turn::Side::Civilian.code()` и есть `8`, так что гражданский в таблицу паники не попадает (ни проверки морали, ни
    /// счётчика выносливости, ни смены драйвера). Бег — это это состояние, направление — вектор, сохранённый при попадании, а не «от того, что вижу».
    ///
    /// Порядок выборок в запасной ветке `int, int, real, real` — движка, смещение от ТЕКУЩЕЙ клетки; у почти такого же
    /// [`super::checkpoints::CirclePoints::draw`] от клетки спавна и пятая выборка на направление; один общий код рассинхронизировал бы оба.
    pub(super) fn tick_flee(&mut self, world: &mut dyn CivilianWorld) -> bool {
        let range = world.range();
        if range < CIVILIAN_FLEE_MIN_RANGE {
            self.state = CivilianState::Done;
            return true;
        }
        // `1.0 / sqrt(x*x + y*y + z*z)`, записывается обратно в поле узла.
        let length = (self.away[0] * self.away[0]
            + self.away[1] * self.away[1]
            + self.away[2] * self.away[2])
            .sqrt();
        if length > 0.0 {
            for axis in &mut self.away {
                *axis /= length;
            }
            if let Some(cell) = world.flee_cell(self.away, range) {
                if world.walk_to(cell) {
                    self.last_act = Some(CivilianAct::Walk);
                    self.state = CivilianState::Done;
                    return false;
                }
            }
        }
        // Нулевой вектор у оригинала делит на ноль и попадает в ту же запасную ветку с NaN, которые ни один тест клетки не примет; пропуск проекции это охрана порта, не поведение.
        let attempts = world.roll_int(6) + 1;
        for _ in 0..attempts {
            let dx = i32::try_from(world.roll_int(11)).unwrap_or(0) + range;
            let dy = i32::try_from(world.roll_int(11)).unwrap_or(0) + range;
            let dx = if world.roll_real() > 0.5 { -dx } else { dx };
            let dy = if world.roll_real() > 0.5 { -dy } else { dy };
            if let Some(cell) = world.cell_offset(dx, dy) {
                if world.walk_to(cell) {
                    self.last_act = Some(CivilianAct::Walk);
                    self.state = CivilianState::Done;
                    return false;
                }
            }
        }
        self.state = CivilianState::Done;
        true
    }

    /// `case 5`, `sub_598A00`: прибытие и единственное место, где взводится пауза.
    pub(super) fn tick_arrived(&mut self, world: &mut dyn CivilianWorld) -> bool {
        let Some(point) = world.point() else {
            self.state = CivilianState::Root;
            return true;
        };
        if world.here() != Some(point.cell) {
            self.state = CivilianState::Root;
            return true;
        }
        if world.turn_to(point.facing_radians) {
            self.last_act = Some(CivilianAct::Turn);
        }
        self.state = CivilianState::Done;
        if point.wait {
            // `sub_510C20(5) + 1`: ОДНА выборка в `+36` и `+20`, плюс `+16 = 2`; в порт переходит только счётчик паузы.
            self.wait_counter = i32::try_from(world.roll_int(5)).unwrap_or(0) + 1;
        }
        false
    }

    /// `case 6`, `sub_598550`: вооружённый гражданский стреляет и затем бежит; при успешном выстреле состояние становится `4`, не `6`: ОДНА активность и уход по вектору (поэтому состояние кормит и `+44/+48/+52`).
    pub(super) fn tick_engage(&mut self, world: &mut dyn CivilianWorld) -> bool {
        if !world.loaded_weapon() {
            self.state = CivilianState::Ammo;
            return true;
        }
        if let Some(target) = world.hostile_in_sight(self.hostile_factions) {
            self.state = CivilianState::Flee;
            if let Some(away) = world.away_from(target) {
                self.away = away;
            }
            if world.shoot(target) {
                self.last_act = Some(CivilianAct::Shoot(target));
            }
            return false;
        }
        self.state = CivilianState::GoToInterest;
        false
    }

    /// `case 8`, `sub_599B30`: 40% к ближайшей точке интереса, иначе к маршруту. Вызовы в этом порядке, `&&` замыкается: выборка только когда ЕСТЬ куда идти (важно для потока случайных).
    pub(super) fn tick_go_to_interest(&mut self, world: &mut dyn CivilianWorld) -> bool {
        if let Some(cell) = world.interest_cell() {
            if world.roll_real() <= CIVILIAN_INTEREST_CHANCE && world.walk_to(cell) {
                self.last_act = Some(CivilianAct::Walk);
                self.state = CivilianState::Comment;
                return false;
            }
        }
        self.state = CivilianState::GoToPoint;
        true
    }

    /// `case 9`, `sub_599EA0`: проверка оружия, ПЕРЕЗАРЯДКА и хвост. Три исхода движка:
    ///
    /// ```text
    /// weapon = sub_516A10(character, 1)            -- category 1, i.e. "in the hands"
    /// if weapon and sub_538050(weapon) != 0:   state = 0,  return 1   -- loaded, nothing to do
    /// if weapon:                                                     -- present but EMPTY
    ///     for item in container(character, type 8, mode 2):          -- MY OWN stacks
    ///         if sub_537860(weapon) == sub_537850(item):
    ///             load it whole, or split a magazine's worth off it
    ///             state = 10, +24 = cooldown,  return 0              -- the turn ends here
    /// else:                                                          -- no weapon at all
    ///     stow ANY active item into the backpack (sub_516A10(.., 2047) + 51F670/516F50(.., 7))
    ///     first REACHABLE ground weapon -> into the HANDS, state stays 9, return 1
    ///     ... nothing found: state = 8,  return 1
    /// state = 8,  return 1
    /// ```
    ///
    /// Средняя ветка — перезарядка (итератор на `sub_538050(body)`, контейнере тела, не на уровне; у порта есть [`super::carried::reload`]); землю ищет `else`.
    /// Перезарядка возвращает `0` (не перенаправляет), а охота возвращает `1` и ОСТАЁТСЯ в `9`: взятое оружие делает следующий проход «вооружён», цикл кончается
    /// ([`MAX_STEPS_PER_FRAME`] охраняет остальное).
    pub(super) fn tick_ammo(&mut self, world: &mut dyn CivilianWorld) -> bool {
        if world.loaded_weapon() {
            self.state = CivilianState::Root;
            return true;
        }
        if world.has_weapon() {
            if world.reload() {
                self.state = CivilianState::ReloadCooldown;
                return false;
            }
            self.state = CivilianState::GoToInterest;
            return true;
        }
        // Ветка «оружия нет вовсе»: любой активный предмет в рюкзак (пустые руки порту не мешают), затем первый достижимый лежащий ствол В РУКИ, состояние `9` до следующего прохода.
        if world.take_ground_weapon() {
            self.last_act = Some(CivilianAct::TakeWeapon);
            self.state = CivilianState::Ammo;
            return true;
        }
        self.state = CivilianState::GoToInterest;
        true
    }

    /// `case 10`, встроено в `sub_59A760`: ожидание после перезарядки.
    ///
    /// ```asm
    /// 0x0059a85b  movss  xmm0, dword ptr [0x70d960]   ; the game clock
    /// 0x0059a862  comiss xmm0, dword ptr [esi + 0x18] ; the node's +24
    /// 0x0059a866  jbe    <epilogue>                   ; not yet -- end the tick
    ///             mov    dword ptr [esi + 8], 9       ; expired -- back to 9, same tick
    /// ```
    ///
    /// ОТСТУПЛЕНИЕ: порт не ждёт. `+24` пишется только из `(*(vtbl + 24))(bodyData->+16, 8)`, акцессора с неизвестным смыслом, честного дедлайна нет,
    /// гейт всегда открыт, и ожидание стоит один тик самого перехода: нижняя граница движка (`sub_599EA0` кончает тик до входа в это состояние), не больше.
    pub(super) fn tick_reload_wait(&mut self) -> bool {
        self.state = CivilianState::Ammo;
        true
    }

    /// Один кадр, `sub_59A760`. `action_busy` — `+64` движка (слот активности): ненулевой, и `switch` не входится вовсе, `*a2 = 0`, `0.0`.
    /// `in_combat` — гейт `sub_5C3800`, который класс спрашивает там же, где два боевых листа, и с той же НЕРЕШЁННОЙ полярностью (54 вызывающих,
    /// `*(dword_7112EC + 16) == 0`, захвата в рантайме нет); порт везде принимает одно чтение.
    pub fn tick(
        &mut self,
        world: &mut dyn CivilianWorld,
        action_busy: bool,
        in_combat: bool,
    ) -> Ticked {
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
                break;
            }
            steps += 1;

            let again = match self.state {
                CivilianState::Root => self.tick_root(world),
                CivilianState::Done => {
                    // Встроено в диспетчер: `*a2 = 1`, `+12 = +16`, `+8 = 0`, доля `1.0`.
                    self.state = CivilianState::Root;
                    spent = true;
                    break;
                }
                CivilianState::Wait => self.tick_wait(),
                CivilianState::GoToPoint => self.tick_go_to_point(world),
                CivilianState::Flee => self.tick_flee(world),
                CivilianState::Arrived => self.tick_arrived(world),
                CivilianState::Engage => self.tick_engage(world),
                // `sub_599CB0` говорит и возвращается в `0`; реплика не портирована (док типа), остальное — переход.
                CivilianState::Comment => {
                    self.state = CivilianState::Root;
                    true
                }
                CivilianState::GoToInterest => self.tick_go_to_interest(world),
                CivilianState::Ammo => self.tick_ammo(world),
                CivilianState::ReloadCooldown => self.tick_reload_wait(),
                // `default` движка крутится здесь вечно ([`CivilianState`]).
                CivilianState::Finished => break,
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

/// Кто выстрелил в гражданского, в терминах, которые хранит [`CivilianNode::on_hit`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CivilianAttacker {
    /// `sub_516670(attacker)`: байт фракции, через ИЛИ в `+56` узла.
    pub faction: u32,
    /// `my position - his position`.
    pub away: [f32; 3],
    /// `sub_597BA0(this)` на момент попадания ([`CivilianWorld::weapon_nearby`]).
    pub weapon_nearby: bool,
}
