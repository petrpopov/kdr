//! Узел штурма (`AssaultNode`): состояния, преследование и тик.

use super::*;

/// Девять состояний `AssaultEnemyNode` (`sub_5A4560`, vtable `0x69688C` слот 2).
///
/// Доказано дизассемблером. Диспетчер не `switch`: он индексирует два параллельных массива, `dword_711140[2*state]` (обработчик) и
/// `dword_711144[2*state]` (смещение thunk множественного наследования для `this`); всю таблицу пишет один инициализатор `sub_67D130`:
///
/// ```asm
/// 0x0067d130  mov dword ptr [0x711140], 0x5a6650   ; 0 thinkFixed
/// 0x0067d144  mov dword ptr [0x711148], 0x5a6ac0   ; 1 thinkLookRound
/// 0x0067d158  mov dword ptr [0x711150], 0x5a5b10   ; 2 thinkAttack
/// 0x0067d16c  mov dword ptr [0x711158], 0x5a7480   ; 3 thinkWeaponSearch
/// 0x0067d180  mov dword ptr [0x711160], 0x5a7860   ; 4 thinkWeaponTake
/// 0x0067d194  mov dword ptr [0x711168], 0x5a6f70   ; 5 thinkPursuit
/// 0x0067d1a8  mov dword ptr [0x711170], 0x561140   ; 6 (parked)
/// 0x0067d1bc  mov dword ptr [0x711178], 0x5a6f40   ; 7 (wait, then back to 0)
/// 0x0067d1d0  mov dword ptr [0x711180], 0x5a7430   ; 8 (interrupt cleanup)
/// 0x0067d1e4  ret
/// ```
///
/// Каждый нечётный слот (`0x711144`, `0x71114c`, ...) пишется `0`, а `ret` сразу после слота `8` доказывает, что записей ровно девять.
///
/// * девять состояний, не шесть: у `FixedEnemyNode` шесть плюс встроенный случай `7`;
/// * номера двух классов не совпадают: `3` у Assault — `thinkWeaponSearch`, у Fixed — `thinkReturn2Base`; голое число между классами
///   слило бы поиск оружия с ходом домой.
///
/// Это ИСПРАВЛЯЕТ заметку проекта про `0x59CCE0`, считавшую состояниями `sub_5A5000`, `sub_5A5230` и `sub_5A4980`: их нет ни в одном
/// слоте; `callers sub_5A5000` и `callers sub_5A5230` — ровно `sub_5A6650, sub_5A6AC0` (два триггера погони, их зовут оттуда),
/// а `callers sub_5A4980` — `sub_5A7480, sub_5A7860`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssaultState {
    /// `0` `sub_5A6650`, `thinkFixed`: состояние «стоит», которое тем не менее ходит.
    Fixed,
    /// `1` `sub_5A6AC0`, `thinkLookRound`.
    LookRound,
    /// `2` `sub_5A5B10`, `thinkAttack`.
    Attack,
    /// `3` `sub_5A7480`, `thinkWeaponSearch`.
    WeaponSearch,
    /// `4` `sub_5A7860`, `thinkWeaponTake`.
    WeaponTake,
    /// `5` `sub_5A6F70`, `thinkPursuit`; у `FixedEnemyNode` такого состояния нет вовсе.
    Pursuit,
    /// `6` `sub_561140`: узел ВЫКЛЮЧЕН. Не заглушка: обработчик `xor al, al; ret 4` (доказано дизассемблером, `0x561140`, пять байт),
    /// ничего не делает и не выходит.
    ///
    /// Достигается только снаружи через слот 8 vtable (`sub_5A4B90`: `*(this+10) = 6`); слот 7 (`sub_59CE60`:
    /// `return *(this+10) == 6 && *(this+4) == 0`) спрашивает «остановлен и бездействует». Оба слота ОБЩИЕ с `FixedEnemyNode`
    /// ([`State::Stopped`], [`AssaultNode::stop`], [`LeafNode::stop`]). Это «узел закончил», не ошибка.
    Stopped,
    /// `7` `sub_5A6F40`: ждать поставленную ходьбу, затем обратно в [`Self::Fixed`] (`0x5A6F40`, 36 байт, прочитан целиком):
    ///
    /// ```asm
    /// 0x005a6f49  lea  eax, [esi + 0x48]      ; +72 -- the remembered enemy cell
    /// 0x005a6f4d  call 0x5b8230
    /// 0x005a6f52  test al, al
    /// 0x005a6f54  jne  0x5a6f5d
    /// 0x005a6f56  mov  dword ptr [esi + 0x28], 0   ; state = 0 (thinkFixed)
    /// 0x005a6f5d  xor  al, al                      ; always returns false
    /// ```
    ///
    /// Аналогичная ветка Fixed ведёт в своё состояние `3` (`thinkReturn2Base`), штурмовик в `0`: возврата на пост у штурмовика нет.
    WaitMove,
    /// `8` `sub_5A7430`: очистка по прерыванию (`0x5A7430`, 67 байт, прочитан целиком):
    ///
    /// ```asm
    /// 0x005a7430  mov  eax, [ecx + 0x24]           ; the interrupt code
    /// 0x005a7433  mov  dword ptr [ecx + 0x28], 0   ; STATE = 0 -- unconditional, before anything
    /// 0x005a743a  test eax, eax
    /// 0x005a743c  jne  0x5a7462                    ; code 0: pop the head of the list at +0x78
    /// 0x005a745d  mov  al, 1                       ; ...and RE-DISPATCH
    /// 0x005a7462  cmp  eax, 7
    /// 0x005a7465  jne  0x5a745d                    ; any other code: re-dispatch too
    /// 0x005a7467  mov  dword ptr [ecx + 0xc], 3    ; code 7: phase = spent...
    /// 0x005a746e  xor  al, al                      ; ...and stop
    /// ```
    ///
    /// Чтение Hex-Rays «теряет» безусловное `state = 0` и показывает только запись фазы; в потоке инструкций оно первое, до ветки,
    /// так что состояние всегда возвращает узел в `thinkFixed`.
    Interrupted,
}

impl AssaultState {
    /// Индекс таблицы, по которому диспетчеризует оригинал (у `AssaultEnemyNode` и `FixedEnemyNode` номера не общие).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Fixed => 0,
            Self::LookRound => 1,
            Self::Attack => 2,
            Self::WeaponSearch => 3,
            Self::WeaponTake => 4,
            Self::Pursuit => 5,
            Self::Stopped => 6,
            Self::WaitMove => 7,
            Self::Interrupted => 8,
        }
    }

    /// Адрес обработчика в `kdgame.exe` по таблице `sub_67D130`.
    #[must_use]
    pub const fn handler_va(self) -> u32 {
        match self {
            Self::Fixed => 0x005A_6650,
            Self::LookRound => 0x005A_6AC0,
            Self::Attack => 0x005A_5B10,
            Self::WeaponSearch => 0x005A_7480,
            Self::WeaponTake => 0x005A_7860,
            Self::Pursuit => 0x005A_6F70,
            Self::Stopped => 0x0056_1140,
            Self::WaitMove => 0x005A_6F40,
            Self::Interrupted => 0x005A_7430,
        }
    }

    /// Имя, которое движок печатает для состояния (`|A|<name>:`), или `None` для четырёх безымянных.
    #[must_use]
    pub const fn printed_name(self) -> Option<&'static str> {
        match self {
            Self::Fixed => Some("thinkFixed"),
            Self::LookRound => Some("thinkLookRound"),
            Self::Attack => Some("thinkAttack"),
            Self::WeaponSearch => Some("thinkWeaponSearch"),
            Self::WeaponTake => Some("thinkWeaponTake"),
            Self::Pursuit => Some("thinkPursuit"),
            Self::Stopped | Self::WaitMove | Self::Interrupted => None,
        }
    }
}

/// Какой из двух триггеров ввёл штурмовое тело в [`AssaultState::Pursuit`].
///
/// Отдельные функции с отдельными флагами, радиусами и строками лога; у `FixedEnemyNode` их нет. `thinkFixed` и
/// `thinkLookRound` проверяют оба, в этом порядке, раньше всего остального.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PursuitTrigger {
    /// `sub_5A5230`, флаг `+68`: «|A|thinkLookRound: в меня стреляли - будем преследовать» (`0x696934`). Погоня к клетке СТРЕЛКА с разбросом радиуса `3`.
    ShotAt,
    /// `sub_5A5000`, флаг `+48`: «|A|thinkLookRound: мне сообщили о враге» (`0x69696C`). Погоня к клетке сообщённого врага с разбросом радиуса `1`.
    Reported,
}

/// Радиус рассыпки клетки погони: второй аргумент `sub_5B47D0` на месте триггера.
///
/// `sub_5A5230` строит диск кандидатов `sub_5B47D0(this + 60, 3, ...)`, `sub_5A5000` — `sub_5B47D0(this + 13, 1, ...)` [СЕГ]; хвосты
/// сводят диск к ДОСТИЖИМЫМ клеткам (`sub_5B54F0(..., 1)` по полю проходимости тела, заполненному `sub_55C270(graph, 0, 0, 0)`) и
/// берут ОДНУ равномерно случайную (`sub_5B54A0` -> `sub_510C20(count)`). На пустом множестве `sub_5B54A0` отвечает `{0, 0}`;
/// ОТСТУПЛЕНИЕ: порт отвечает самой клеткой триггера.
pub const PURSUIT_SCATTER_SHOT_AT: i32 = 3;

/// См. [`PURSUIT_SCATTER_SHOT_AT`]: диск «мне сообщили» у `sub_5A5000`.
pub const PURSUIT_SCATTER_REPORTED: i32 = 1;

/// Один лист дерева поведения для тела `assault`/`assaulttech`.
///
/// Это ВТОРОЙ класс, не режим [`LeafNode`]: `assault` — 125 из 787 размещений на всех 31 картах (16%), в 3.3 раза больше `fixed` (38);
/// самое частое боевое поведение игры играл не тот автомат.
///
/// # Чем отличается от `FixedEnemyNode`
///
/// | difference | proof |
/// |---|---|
/// | nine states, not six | `sub_67D130`, disassembled -- [`AssaultState`] |
/// | **no return-to-post state exists** | the table has no such handler; every give-up path ends on the spot or in `thinkFixed` |
/// | **`thinkAttack` with no target CHASES** instead of walking home | `sub_5A5B10`: `*(this+72) = *(this+84); *(this+76) = *(this+88); *(this+40) = 5` |
/// | two pursuit triggers Fixed does not have | `sub_5A5230` / `sub_5A5000`, both ending `*(this+40) = 5` |
/// | `thinkPursuit` is a real state | `sub_5A6F70`, 1205 bytes |
/// | it sweeps a turn EARLIER | `[0x697c40] = 2` against Fixed's `[0x697c28] = 3` |
///
/// Уровень доказательств: таблица диспетчера, два порога повторов, радиусы `5.0` и `22.0`, состояния `6`, `7`, `8` и писатель shot-at
/// сняты дизассемблером; тела состояний `0`, `1`, `2`, `5` прочитаны по псевдокоду Hex-Rays целиком, записи состояния и фазы выборочно
/// сверены с потоком инструкций, не все float-константы перечитаны, и ни одна непроверенная сюда не попала.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssaultNode {
    pub(super) state: AssaultState,
    pub(super) phase: TurnPhase,
    /// `+44`, счётчик простоя `thinkFixed` (не то поле, что `+56` у [`LeafNode`]).
    pub(super) retries: u32,
    /// `+20`, плечо обзора `thinkLookRound`.
    pub(super) look_step: u32,
    /// `+72/+76`: клетка, за которой гонится тело; переживает ходы, как точка патруля.
    pub(super) remembered_enemy: Option<usize>,
    /// `+84/+88`: где стояла цель, когда `thinkAttack` видел её в последний раз; при потере цели копируется в `+72/+76`: это погоня вместо хода домой.
    pub(super) last_enemy_seen: Option<usize>,
    /// Какой триггер сработал последним (для лога вызывающего и тестов).
    pub(super) last_trigger: Option<PursuitTrigger>,
    /// Список игнорирования: набор `AssaultEnemyNode` на `+120` (`this+30` dword). Жизнь та же, что у [`LeafNode`]: прерывание `1` добавляет,
    /// `4`/`5` и новый повтор чистят, состояние `8` (`Interrupted`, `sub_5A7430`) снимает ПЕРВЫЙ перед возвратом в `thinkFixed`.
    pub(super) ignored_targets: [usize; IGNORED_TARGETS_CAP],
    pub(super) ignored_len: usize,
}

impl Default for AssaultNode {
    fn default() -> Self {
        Self::new()
    }
}

impl AssaultNode {
    /// Узел в [`AssaultState::Fixed`] (состояние `0`).
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: AssaultState::Fixed,
            phase: TurnPhase::Clear,
            retries: 0,
            look_step: 0,
            remembered_enemy: None,
            last_enemy_seen: None,
            last_trigger: None,
            ignored_targets: [0; IGNORED_TARGETS_CAP],
            ignored_len: 0,
        }
    }

    #[must_use]
    pub fn state(&self) -> AssaultState {
        self.state
    }

    #[must_use]
    pub fn phase(&self) -> TurnPhase {
        self.phase
    }

    #[must_use]
    pub fn retries(&self) -> u32 {
        self.retries
    }

    #[must_use]
    pub fn look_step(&self) -> u32 {
        self.look_step
    }

    /// Клетка, за которой гонится тело: `+72/+76` оригинала.
    #[must_use]
    pub fn remembered_enemy(&self) -> Option<usize> {
        self.remembered_enemy
    }

    /// Какой из двух триггеров последним отправил узел в [`AssaultState::Pursuit`].
    #[must_use]
    pub fn last_trigger(&self) -> Option<PursuitTrigger> {
        self.last_trigger
    }

    /// Поставить узел в заданное состояние (для тестов и восстановления узла).
    pub fn set_state(&mut self, state: AssaultState) {
        self.state = state;
    }

    /// `sub_5A4B90`, слот 8 vtable «выключить узел»: `state = 6`, затем слот 7. Та же функция, что [`LeafNode::stop`] (слот 8 обеих vtable
    /// держит `0x5A4B90`), потому у двух классов одна пара методов ([`AssaultState::Stopped`]).
    pub fn stop(&mut self) {
        self.state = AssaultState::Stopped;
    }

    /// `sub_59CE60`, слот 7 «выключен ли узел»: `state == 6 && *(this+4) == 0`; второй член — слот текущей активности ([`LeafNode::is_stopped`]).
    #[must_use]
    pub fn is_stopped(&self, action_busy: bool) -> bool {
        self.state == AssaultState::Stopped && !action_busy
    }

    /// `sub_5B8750(this, NULL)`: тик БЕЗ указателя `done`: пре-гейт пишет в фазу начало ([`TurnPhase::Clear`], `0`) и выходит, автомат не
    /// запускается; так `sub_5969D0` обслуживает НЕкурсорных детей каждый кадр.
    pub fn tick_null(&mut self) {
        self.phase = TurnPhase::Clear;
    }

    /// Запомнить клетку погони: то, что `sub_5A5230`/`sub_5A5000` пишут в `+72/+76` после выбора клетки у стрелка и куда идёт `thinkPursuit`.
    pub fn set_remembered_enemy(&mut self, cell: Option<usize>) {
        self.remembered_enemy = cell;
    }

    /// Список игнорирования: набор оригинала на `+120`, жизнь как у [`LeafNode`].
    #[must_use]
    pub fn ignored_targets(&self) -> &[usize] {
        &self.ignored_targets[..self.ignored_len]
    }

    /// Цель в список игнорирования (код прерывания `1`, `sub_576700`).
    pub fn push_ignored(&mut self, target: usize) {
        let live = &self.ignored_targets[..self.ignored_len];
        if !live.contains(&target) && self.ignored_len < IGNORED_TARGETS_CAP {
            self.ignored_targets[self.ignored_len] = target;
            self.ignored_len += 1;
        }
    }

    /// Очистить список: `sub_473D30(this+24)` на кодах `4`/`5` и при новом повторе.
    pub fn clear_ignored(&mut self) {
        self.ignored_len = 0;
    }

    /// Снять ПЕРВЫЙ элемент списка: код-0 ветка `sub_5A7430` (`0x5a743c`..`0x5a745d`: pop головы набора `+120`, затем re-dispatch). У движка
    /// `std::set` и «голова» — наименьший ключ; у порта список в порядке добавления, голова — добавленный раньше всех. `None` — пуст.
    pub fn pop_ignored_front(&mut self) -> Option<usize> {
        if self.ignored_len == 0 {
            return None;
        }
        let front = self.ignored_targets[0];
        self.ignored_targets.copy_within(1..self.ignored_len, 0);
        self.ignored_len -= 1;
        Some(front)
    }

    /// Два триггера погони в порядке движка: `sub_5A5230`, затем `sub_5A5000`.
    ///
    /// Тела кончаются одинаково (`sub_5AD6D0(this+32, 7); *(this+40) = 5; *(this+12) = 2; return 1`), различаются флагом и клеткой. Хвост `sub_5A5230`:
    ///
    /// ```text
    /// *(_DWORD *)(this + 40) = 5;   // state = 5, thinkPursuit
    /// *(_DWORD *)(this + 12) = 2;   // phase = 2, the turn goes on
    /// return 1;
    /// ```
    ///
    /// Сам узел не гонится прямо за клеткой триггера: оригинал строит диск кандидатов вокруг сохранённой клетки ([`candidate_disc`], радиус
    /// [`PURSUIT_SCATTER_SHOT_AT`] / [`PURSUIT_SCATTER_REPORTED`]), фильтрует ([`keep_reachable`]) и берёт РАВНОМЕРНО СЛУЧАЙНУЮ (`sub_5B54A0`).
    /// Выбор требует поля проходимости тела, поэтому живёт в шве мира [`crate::logic::ai_turn::AiWorld::take_pursuit_trigger`]
    /// ([`crate::level::scene_ai::GameScene::ai_scatter_pursuit_cell`]); узел лишь называет, какой флаг потребляется.
    pub(super) fn pursuit_trigger(&mut self, inputs: &Inputs) -> Option<PursuitTrigger> {
        if inputs.shot_at {
            Some(PursuitTrigger::ShotAt)
        } else if inputs.enemy_reported {
            Some(PursuitTrigger::Reported)
        } else {
            None
        }
    }

    pub(super) fn enter_pursuit(&mut self, trigger: PursuitTrigger) {
        self.last_trigger = Some(trigger);
        self.state = AssaultState::Pursuit;
        self.phase = TurnPhase::Working;
    }

    /// `thinkFixed` (`sub_5A6650`, состояние `0`), прочитан целиком. Порядок и «проваливание» посередине — движка:
    ///
    /// ```text
    /// no assault weapon AND no grenade -> "надо искать пушку!"  state = 3, phase = 2, retries = 0
    /// enemy found -> "я увидел врага!", alert allies within 22.0, retries = 0, sub_5A5730:
    ///     sub_5A5730 sets state = 2 / phase = 2 AT ITS TOP, then returns 1 only if it queued a
    ///     repositioning walk. On 0 the handler FALLS THROUGH to LABEL_7 in the same frame.
    /// LABEL_7:
    ///     sub_5A5230 ("в меня стреляли")   -> state = 5, retries = 0
    ///     sub_5A5000 ("сообщили о враге")  -> state = 5, retries = 0
    ///     a remembered enemy cell with a route -> queue the walk, state = 7, phase = 2
    ///     ++retries >= [0x697c40] (=2) -> "пора оборачиваться": state = 1, look_step = 0,
    ///                                     retries = 0, phase = 2, first sweep leg queued
    ///     otherwise -> "еще не время обернуться": phase = 3 and NOTHING else
    /// ```
    ///
    /// Проваливание ДОКАЗАНО дизассемблером, а не псевдокодом:
    ///
    /// ```asm
    /// 0x005a67fc  mov  dword ptr [esi + 0x2c], 0   ; retries = 0, BEFORE the call
    /// 0x005a6803  call 0x5a5730
    /// 0x005a6808  test al, al
    /// 0x005a680a  jne  0x5a6a7a                    ; queued a walk -> done for this frame
    /// 0x005a6810  ...                              ; otherwise straight on into the ignore-list
    /// 0x005a6828  call 0x5a5230                    ; ...the two triggers...
    /// 0x005a683f  call 0x5a5000
    /// 0x005a6931  inc  dword ptr [esi + 0x2c]      ; ...and the idle counter, target or no target
    /// ```
    ///
    /// Тело, заметившее кого-то на клетке, которую не нужно покидать, ставит состояние `2` и продолжает думать: оно может закончить кадр,
    /// гонясь за стрелком, и тратит остаток хода (`phase = 3`), а не стреляет на месте. Воспроизведено как есть.
    pub(super) fn tick_fixed(&mut self, inputs: &Inputs) -> bool {
        // Тест движка: «нет оружия `AssaultWeaponComparator` И нет гранаты»; одна граната считается вооружённостью. У техники состояния поиска оружия нет ([`Inputs::tech`]).
        if !inputs.has_usable_weapon && !inputs.tech {
            self.state = AssaultState::WeaponSearch;
            self.phase = TurnPhase::Working;
            self.retries = 0;
            return false;
        }
        if inputs.target_found {
            self.retries = 0;
            // Первые две инструкции `sub_5A5730` до любого компаратора.
            self.state = AssaultState::Attack;
            self.phase = TurnPhase::Working;
            if inputs.repositioning {
                return false;
            }
            // ...иначе движок идёт дальше в триггеры; нарочно: тело, замеченное под обстрелом, кончает кадр погоней за СТРЕЛКОМ, а не атакой на увиденное.
        }
        if let Some(trigger) = self.pursuit_trigger(inputs) {
            self.retries = 0;
            self.enter_pursuit(trigger);
            return false;
        }
        if inputs.remembered_enemy_position && inputs.route_available {
            self.state = AssaultState::WaitMove;
            self.phase = TurnPhase::Working;
            return false;
        }
        self.retries += 1;
        if self.retries >= ASSAULT_RETRY_LIMIT {
            self.retries = 0;
            self.look_step = 0;
            self.state = AssaultState::LookRound;
            self.phase = TurnPhase::Working;
        } else {
            self.phase = TurnPhase::Spent;
        }
        false
    }

    /// `thinkLookRound` (`sub_5A6AC0`, состояние `1`), прочитан целиком.
    ///
    /// Трёхплечевой обзор, как у `FixedEnemyNode`, с одним видимым отличием: оба триггера погони опрашиваются ДО обзора, и штурмовик,
    /// обстрелянный в середине обзора, бросает его и идёт искать, а фиксированный дозавершает разворот. Охрана движка — одна конъюнкция
    /// `ignore-list check && sub_5A5230(this) == 0 && sub_5A5000(this) == 0`: обзор идёт, только когда оба триггера молчат.
    ///
    /// В отличие от `thinkFixed`, обработчик НЕ сбрасывает счётчик простоя на триггере (`*(this+44) = 0` пишет только `thinkFixed`).
    ///
    /// Не воспроизведено, общее с [`LeafNode::tick_look_round`]: движок двигает плечо, только когда тело смотрит в угол плеча
    /// (`fabs(*(this+80) - facing) < [0x7088D0]`, `0.10471975` = 6°), иначе повторяет поворот; [`super::ai_turn::AiSide`] ставит плечо
    /// за тик и читает счётчик напрямую, как уже делает `LeafNode`.
    pub(super) fn tick_look_round(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            self.state = AssaultState::Attack;
            self.phase = TurnPhase::Working;
            if inputs.repositioning {
                return false;
            }
        }
        if let Some(trigger) = self.pursuit_trigger(inputs) {
            self.enter_pursuit(trigger);
            return false;
        }
        if self.look_step >= LOOK_STEPS {
            // «полностью закончил разворот»: `*(this+40) = 0`, `*(this+12) = 3`; состояние НОЛЬ, возврата на пост нет.
            self.state = AssaultState::Fixed;
            self.look_step = 0;
            self.phase = TurnPhase::Spent;
        } else {
            self.look_step += 1;
            self.phase = TurnPhase::Working;
        }
        false
    }

    /// `thinkAttack` (`sub_5A5B10`, состояние `2`), прочитан целиком, 2869 байт.
    ///
    /// У `thinkAttack` `FixedEnemyNode` (`sub_59CEB0`) нет трёх вещей:
    ///
    /// 1. цели не осталось -> ПОГОНЯ, а не ход домой. Хвост движка:
    ///    ```text
    ///    *(_DWORD *)(this + 72) = *(_DWORD *)(this + 84);   // remembered cell = last seen cell
    ///    *(_DWORD *)(this + 76) = *(_DWORD *)(this + 88);
    ///    *(_DWORD *)(this + 40) = 5;                        // state = thinkPursuit
    ///    *(_DWORD *)(this + 12) = 2;                        // the turn goes ON
    ///    *(_DWORD *)(this + 36) = 0;
    ///    ```
    ///    Fixed печатает «врагов нет - на базу» и идёт в состояние `3`; у штурмовика такого состояния нет;
    /// 2. прерывание `1` («нет линии офня») идёт к цели: «|A|thinkAttack: подойдем поближе» (`0x696C18`): строит поле проходимости, берёт
    ///    клетку достижимого врага (если недостижим, случайную в радиусе `6`) и ставит ход; у кода `1` Fixed вызова маршрутизации нет;
    /// 3. тест оружия «нет штурмового оружия И нет гранаты», так что тело с одними гранатами вооружено.
    ///
    /// Половина маршрута воспроизведена: [`Self::half_route`] (=`sub_530FD0`) внутри [`super::ai_turn::AiWorld::approach`], единственного
    /// вызывающего этой ветки: движок стирает половину маршрута со стороны ЦЕЛИ (векторы target-first), и тело проходит ближние `ceil(n/2)` клеток.
    ///
    /// Не воспроизведено, намеренно: переключение оружия по здоровью. Доказано дизассемблером, `0x5A627F..0x5A6297`: `call 0x510BE0` / `fstp [ebp-0x18]`
    /// / `movss xmm0, [0x683710]` (`9a 99 19 3f` = `0.60000002`) / `comiss xmm0, [ebp-0x18]` / `jbe`: `0.6 <= health` выбирает `sub_5B6D80`,
    /// `health < 0.6` выбирает `sub_5B6D30`. Что именно ПЕРЕКЛЮЧАЮТ эти функции, не прочитано, шва режима оружия у порта нет, порог только записан здесь.
    ///
    /// Не воспроизведено, намеренно: ветка гранаты. Её охрана:
    ///
    /// ```c
    /// if ( sub_5B7900(unit)                 /* a grenade is carried */
    ///      && ( v79 == 0                    /* ...my weapon is NOT assault-class */
    ///           || sub_5B4310(...) != 0 ) ) /* ...or the grenade would catch a SECOND enemy */
    /// ```
    ///
    /// `sub_5B4310` — «поймает ли граната, брошенная в эту цель, хотя бы ещё одного врага»: берёт радиус взрыва гранаты (`sub_537850` предмета
    /// в руках, класс `4`) и обходит дерево видимых врагов в поисках другого, кроме цели. Чтение «можно ли бросать отсюда» было догадкой.
    ///
    /// Порт ветку не возьмёт ни так, ни этак: бросок идёт, только когда АКТИВНЫЙ предмет уже метаем (`sub_516A10(storage, 772)`), у ИИ это руки;
    /// флаг быстрого доступа принадлежит игроку, и граната в рюкзаке активной не становится. С гранатой в руках `v79` равен `0`, и движок
    /// бросает безусловно, как и порт; групповой тест решает только недостижимый для порта случай.
    pub(super) fn tick_attack(&mut self, inputs: &Inputs) -> bool {
        if let Some(hex) = inputs.target_hex {
            // `*(this+84/88)` = клетка цели, пишется при каждом выборе цели.
            self.last_enemy_seen = Some(hex);
        }
        if !inputs.has_usable_weapon && !inputs.tech {
            self.state = AssaultState::WeaponSearch;
            self.phase = TurnPhase::Working;
            return false;
        }
        if !inputs.target_found {
            self.remembered_enemy = self.last_enemy_seen;
            self.state = AssaultState::Pursuit;
            self.phase = TurnPhase::Working;
            return false;
        }
        match inputs.interrupt {
            Interrupt::OutOfMovePoints => {
                self.phase = TurnPhase::Spent;
                false
            }
            Interrupt::Reaction | Interrupt::NewEnemy => {
                // `sub_473D30(this+24)` идёт ДО `phase = 1`: повтор снова решает по ПОЛНОМУ видимому множеству; чистка наблюдаема.
                self.clear_ignored();
                self.phase = TurnPhase::Started;
                // `LABEL_63: v79 = 1`: эти два кода перенаправляются.
                true
            }
            Interrupt::NoLineOfFire => {
                // «подойдем поближе»: маршрут строится к цели; без маршрута движок ставит фазу 3 и останавливается, с маршрутом ставит ходьбу и держит ход.
                // Прежде цель попадает в список игнорирования (`sub_576700`; сама вставка в `AiSide::attack_chain`, которой известен номер сущности), а
                // `sub_5A3490` решает, стоит ли подход очков хода; следующая цель, пережившая список, перефокусирует узел (в порте на следующем кадре),
                // а не ведёт к телу, в которое нельзя стрелять.
                if (inputs.next_target.is_some() && inputs.can_act) || inputs.route_available {
                    self.phase = TurnPhase::Working;
                } else {
                    self.phase = TurnPhase::Spent;
                }
                false
            }
            Interrupt::None => {
                if inputs.aimed_at_target {
                    self.state = AssaultState::Attack;
                    true
                } else {
                    self.phase = TurnPhase::Working;
                    false
                }
            }
        }
    }

    /// `thinkPursuit` (`sub_5A6F70`, состояние `5`), прочитан целиком, 1205 байт; у `FixedEnemyNode` погони в шести обработчиках нет.
    ///
    /// ```text
    /// enemy found -> "|A|thinkPursuit: я увидел врага!", alert allies (22.0), sub_5A5730
    /// interrupt == 7 -> "не хватило мувпоинтов", clear it, phase = 3
    /// standing on the remembered cell:
    ///     not facing the way it wants -> queue the rotation, phase = 2
    ///     facing it -> "никого не догнал - переход стационарное состояние": state = 0, phase = 2
    /// otherwise -> "идем в заданную точку", route to the cell:
    ///     empty route -> remembered cell = where the body stands, RETURN TRUE (re-dispatch, and
    ///                    the next pass therefore takes the "standing on it" branch)
    ///     a route -> queue the walk, phase = 2
    /// ```
    ///
    /// Ветка отказа переводит тело в `thinkFixed` там, где оно стоит (строка лога словами движка); назад на пост класс не ходит нигде.
    pub(super) fn tick_pursuit(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            if let Some(hex) = inputs.target_hex {
                self.last_enemy_seen = Some(hex);
            }
            self.state = AssaultState::Attack;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            self.phase = TurnPhase::Spent;
            return false;
        }
        if inputs.at_remembered_position || self.remembered_enemy.is_none() {
            // «никого не догнал»: прямо в thinkFixed на месте.
            self.state = AssaultState::Fixed;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.route_available {
            self.phase = TurnPhase::Working;
            false
        } else {
            // Движок пишет клетку тела в `+72/+76` и перенаправляет, следующий проход читает «стоит на ней» и сдаётся; сброс клетки то же самое в терминах порта.
            self.remembered_enemy = None;
            self.phase = TurnPhase::Working;
            true
        }
    }

    /// `thinkWeaponSearch` (`sub_5A7480`, состояние `3`), тело прочитано целиком:
    ///
    /// ```text
    /// sub_5B8690(0.0)
    /// if sub_5B59A0(unit, &target_cell):        // already standing on the cell
    ///     if sub_5A4980(this) == 0: phase = 3   // nothing to pick up -- give the turn up
    ///     return 0                              // ...and on success sub_5A4980 sets state = 4
    /// if the activity queue is busy: return 0
    /// if target_cell == the body's own cell:    // the remembered cell has gone stale
    ///     sub_55C270(router, 0, &out, 0)        // ask the router for candidates
    ///     if none: phase = 3; return 0
    ///     target_cell = the first candidate
    /// if interrupt == 7: interrupt = 0; phase = 3; return 0
    /// build the route:
    ///     empty  -> target_cell = own cell; RETURN 1 (re-dispatch into the arrival branch)
    ///     a route-> queue the walk, subscribe to interrupt 7; phase = 2; return 0
    /// ```
    ///
    /// `sub_5A7480` сам `state` не пишет: переход в `thinkWeaponTake` делает общий помощник `sub_5A4980` («недалеко есть оружие - переход к его
    /// захвату!», `0x6968F0`), у порта [`Inputs::weapon_taken`]; его `return 1` — ПЕРЕНАПРАВЛЕНИЕ того же обработчика (`while (handler(...)) ;`
    /// диспетчера), не следующее состояние.
    ///
    /// `sub_5B59A0(unit, &cell)` («стоит на ней») и «клетка == своя клетка» («протухла») — один вопрос к одному полю `+72/+76`; порт считает
    /// «нет запомненной клетки» обоими: общая ветка (попробовать подбор, иначе отдать ход) одинакова при любом чтении.
    ///
    /// За запросом кандидатов роутера (`sub_55C270`) и помощником подбора (`sub_5A4980`) у порта ничего нет: никто ничего не подбирает, клеток
    /// с оружием не предлагается. Безоружное штурмовое тело отдаёт ход здесь каждый ход, как и сам движок на карте, где идти не к чему.
    pub(super) fn tick_weapon_search(&mut self, inputs: &Inputs) -> bool {
        if inputs.at_remembered_position || self.remembered_enemy.is_none() {
            if inputs.weapon_taken {
                self.state = AssaultState::WeaponTake;
            } else {
                // «нечего подбирать»: `phase = 3`, СОСТОЯНИЕ не двигается: `sub_5A7480` его не пишет.
                self.phase = TurnPhase::Spent;
            }
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            self.phase = TurnPhase::Spent;
            return false;
        }
        // Пустой маршрут ставит клетку на клетку тела и ПЕРЕНАПРАВЛЯЕТ (`ret = 1`); следующий проход берёт ветку выше и завершается; сброс клетки то же, что в `tick_pursuit`.
        if !inputs.route_available {
            self.remembered_enemy = None;
            self.phase = TurnPhase::Working;
            return true;
        }
        self.phase = TurnPhase::Working;
        false
    }

    /// `thinkWeaponTake` (`sub_5A7860`, состояние `4`), тело прочитано целиком, 253 байта:
    ///
    /// ```text
    /// sub_5B8690(0.0)
    /// if sub_5B8460(&target_cell, &AssaultWeaponComparator::vftable):  // the weapon there fits
    ///     state = 0                                    // -> thinkFixed, armed
    /// else if interrupt == 7:
    ///     interrupt = 0; phase = 3
    /// else if !sub_5B59A0(unit, &target_cell) || sub_5A4980(this) == 0:
    ///     phase = 2; state = 0                         // did not arrive / nothing to take
    /// return 0
    /// ```
    ///
    /// Обработчик всегда возвращает `0` (один тик, один шаг), и его единственный выход `state = 0`: домой идти некуда, ветки «взял» и «не смог»
    /// различаются лишь тем, пишется ли ещё `phase = 2`.
    pub(super) fn tick_weapon_take(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_taken {
            self.state = AssaultState::Fixed;
        } else if inputs.interrupt == Interrupt::OutOfMovePoints {
            self.phase = TurnPhase::Spent;
        } else {
            // `!sub_5B59A0(unit, &cell) || sub_5A4980(this) == 0`: первая ветка уже исключена, единственный `weapon_taken` порта делает второе
            // слагаемое истинным, дуга безусловна; состояние движка то же в обоих случаях, различается только `phase = 2`.
            self.phase = TurnPhase::Working;
            self.state = AssaultState::Fixed;
        }
        false
    }

    /// Один кадр: диспетчер `sub_5A4560`, той же формы, что у [`LeafNode::tick`] (пре-гейт `sub_5B8750`, боевой гейт `sub_5C3800`, затем `while (handler(...)) ;`).
    ///
    /// Состояния без воспроизведённых тел: [`AssaultState::Stopped`] (`sub_561140`) ничего не делает, потому что ничего не делает ОРИГИНАЛ
    /// (`xor al, al; ret 4`); [`AssaultState::Interrupted`] (`sub_5A7430`) и [`AssaultState::WaitMove`] (`sub_5A6F40`) воспроизведены по потоку инструкций.
    pub fn tick(&mut self, inputs: &Inputs) -> Ticked {
        let mut steps: u32 = 0;

        if inputs.previous_action_busy {
            return Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps: 0,
            };
        }
        if !inputs.in_combat {
            return Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps: 0,
            };
        }

        loop {
            if steps >= MAX_STEPS_PER_FRAME {
                break;
            }
            steps += 1;

            let keep = match self.state {
                AssaultState::Fixed => self.tick_fixed(inputs),
                AssaultState::LookRound => self.tick_look_round(inputs),
                AssaultState::Attack => self.tick_attack(inputs),
                AssaultState::Pursuit => self.tick_pursuit(inputs),
                AssaultState::WeaponSearch => self.tick_weapon_search(inputs),
                AssaultState::WeaponTake => self.tick_weapon_take(inputs),
                // `xor al, al; ret 4`: всё тело оригинала.
                AssaultState::Stopped => false,
                // `sub_5A6F40`: `sub_5B8230(this + 72)` — общий ходячий помощник; пока он отвечает 1 (маршрут играет), узел держит кадр, и только его «0»
                // пишет `state = 0`. У порта помощника выполняет `AiSide::act` (ходьба и хвост подбора на прибытии), поэтому кадр ДЕРЖИТСЯ, а ответ
                // приходит действием кадра; явный `sub_machine_finished == true` — контракт «помощник уже ответил 0» для тестов и восстановления узла.
                AssaultState::WaitMove => {
                    if inputs.sub_machine_finished {
                        self.state = AssaultState::Fixed;
                    }
                    false
                }
                AssaultState::Interrupted => {
                    // `mov [ecx+0x28], 0` ПЕРВЫМ, до ветки по коду.
                    self.state = AssaultState::Fixed;
                    if inputs.interrupt == Interrupt::OutOfMovePoints {
                        self.phase = TurnPhase::Spent;
                        false
                    } else {
                        // Код 0: «pop фронта игнора `+120`» (`0x5a743c jne` перепрыгивает pop для ненулевого кода), затем `mov al, 1` — re-dispatch в том же
                        // кадре; очередь игноров разгружается по одному.
                        if inputs.interrupt == Interrupt::None {
                            self.pop_ignored_front();
                        }
                        true
                    }
                }
            };

            if !keep {
                break;
            }
        }

        if self.phase.is_spent() || !inputs.can_act {
            self.phase = TurnPhase::Clear;
            Ticked {
                fraction: 1.0,
                turn_spent: true,
                steps,
            }
        } else {
            Ticked {
                fraction: 0.0,
                turn_spent: false,
                steps,
            }
        }
    }
}
