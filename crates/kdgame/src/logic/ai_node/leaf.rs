//! Узел «лист» (`LeafNode`): неподвижная охрана, его состояния и тик.

use super::*;

/// Шесть названных состояний и два, которые диспетчер ведёт без собственного обработчика.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// `thinkBase`.
    Base,
    /// `thinkLookRound`.
    LookRound,
    /// `thinkAttack`.
    Attack,
    /// `thinkReturn2Base`.
    Return2Base,
    /// `thinkWeaponSearch`.
    WeaponSearch,
    /// `thinkWeaponTake`.
    WeaponTake,
    /// Собственный случай `7` диспетчера: `thinkMedkitTake`. Переименование прежнего `PursueLastSeen`: у случая нет печатаемого имени состояния, и порт гадал «преследовать последнего виденного врага». Обработчик (`sub_5B8230`, общий с штурмовым классом) по своим строкам лога говорит иное:
    ///
    /// ```text
    /// 0x697CFC  'thinkMedkitTake: мы подошли к аптечке - возьмем, если сможем'
    /// 0x697D3C  'thinkMedkitTake: не хватило мувпоинтов'
    /// ```
    ///
    /// Пара `this+64/+68`, к которой он идёт, — клетка ПРЕДМЕТА (аптечки), её кормит ветка `sub_5B8840(this+64)` из `thinkBase`, и по прибытии помощник зовёт `sub_5B64B0` («взять») и отправляет узел в состояние `3` (Return2Base). Ничто в фиксированном классе позицию врага не помнит;
    /// погоня — `+72/+76` ШТУРМОВОГО класса (`AssaultState::Pursuit`), порт её несёт отдельно.
    KitTake,
    /// Состояние `6`: «узел выключен», пишется СНАРУЖИ машины слотом 8 vtable. Доказано данными и дизассемблером, и это ТА ЖЕ пара слотов у обоих классов (`vtables.tsv`: слот 8 `FixedEnemyNode 0x695BA0` и `AssaultEnemyNode 0x69688C` держит `0x5A4B90`; слот 7 `0x59CE60` у обоих):
    ///
    /// ```c
    /// int __thiscall sub_5A4B90(int *this) {     // slot 8 -- "stop"
    ///   int v1 = *this;
    ///   *(this + 10) = 6;                        // state = 6
    ///   return (*(int (**)(void))(v1 + 28))();   // ...then ask slot 7
    /// }
    /// bool __thiscall sub_59CE60(_DWORD *this) { // slot 7 -- "is stopped?"
    ///   return *(this + 10) == 6 && *(this + 4) == 0;
    /// }
    /// ```
    ///
    /// У диспетчера `FixedEnemyNode` обработчика для `6` нет, значение падает в ветку по умолчанию («выйти из цикла, `keep` без изменений»), и узел просто перестаёт думать: в этом весь смысл. У `AssaultEnemyNode` настоящий слот таблицы с телом `xor al, al; ret 4`, то же ничто ([`AssaultState::Stopped`], [`LeafNode::stop`]).
    /// Это ИСПРАВЛЯЕТ `docs/audit/recon-assault-node.md` §1, читавший состояние `6` как недостижимую заглушку: второй проход нашёл два слота vtable и опроверг.
    Stopped,
}

impl State {
    /// Имя, которое оригинал печатает для состояния. У [`State::KitTake`] имени уровня диспетчера нет, но собственные строки лога его обработчика печатают `thinkMedkitTake` (вариант).
    #[must_use]
    pub const fn printed_name(self) -> Option<&'static str> {
        match self {
            Self::Base => Some("thinkBase"),
            Self::LookRound => Some("thinkLookRound"),
            Self::Attack => Some("thinkAttack"),
            Self::Return2Base => Some("thinkReturn2Base"),
            Self::WeaponSearch => Some("thinkWeaponSearch"),
            Self::WeaponTake => Some("thinkWeaponTake"),
            // Сам случай в движке безымянный; имя `thinkMedkitTake` дают строки лога его обработчика.
            Self::KitTake => Some("thinkMedkitTake"),
            Self::Stopped => None,
        }
    }
}

/// Один лист дерева поведения.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeafNode {
    pub(super) state: State,
    pub(super) phase: TurnPhase,
    pub(super) retries: u32,
    pub(super) look_step: u32,
    pub(super) patrol_target: Option<usize>,
    /// Список игнорирования: набор `FixedEnemyNode` на `+88` (`this+22` dword). `thinkAttack` кладёт в него цель, к которой нет линии огня (`sub_576700`, код прерывания `1`), решает по разности (`sub_5B7F10`) и чистит в момент, когда новый ход ретейкает атаку (`phase == 1`) или срабатывает реакция (коды `4`/`5`).
    /// Массив фиксированного размера, не `Vec`, потому что узел [`Copy`] (движок тоже копирует узлы по значению: поток сейва пишет их целиком).
    pub(super) ignored_targets: [usize; IGNORED_TARGETS_CAP],
    pub(super) ignored_len: usize,
    /// Клетка предмета, к которой идёт `thinkMedkitTake`: `+64/+68`, пишет ветка `sub_5B8840` из `thinkBase` на пути в состояние `7`.
    pub(super) kit_target: Option<usize>,
    /// Одноразовый запрос «встать» (`sub_5B6D80`) из да-ветки `sub_5B60F0`: ставит [`Self::tick_attack`], снимает `crate::logic::ai_turn::AiSide::attack_chain` и зовёт мир. Не поле оригинала: у движка встать — вызов внутри обработчика, у порта мир зовётся из `act`, поэтому сигнал едет на узле один кадр.
    pub(super) owe_stand_up: bool,
    /// Одноразовый запрос «сесть» (`sub_5B6D30`) из не-да ветки `sub_5B60F0` в [`Self::tick_attack`]: игнор-набор исчерпан, боец не сидит: сесть и сдать ход (`phase = 3`). Тот же механизм порта, что у [`Self::owe_stand_up`].
    pub(super) owe_sit_down: bool,
}

impl Default for LeafNode {
    fn default() -> Self {
        Self::new()
    }
}

impl LeafNode {
    /// Узел в [`State::Base`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Base,
            phase: TurnPhase::Clear,
            retries: 0,
            look_step: 0,
            // `sub_59F2A0`, конструктор `PatrolEnemyNode`, обнуляет `+80/+84`: точка патруля начинается клеткой `(0, 0)`, НЕ позицией тела; по поведению это «точка, на которой тело не стоит и почти наверняка не достанет», то есть `None`: первый проход сбрасывает её на место тела, выбор идёт проходом позже.
            patrol_target: None,
            // Набор движка начинается пустым (конструктор обнуляет узел до `thinkBase`).
            ignored_targets: [0; IGNORED_TARGETS_CAP],
            ignored_len: 0,
            kit_target: None,
            owe_stand_up: false,
            owe_sit_down: false,
        }
    }

    #[must_use]
    pub fn state(&self) -> State {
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

    /// Точка патруля, к которой идёт узел: `+80/+84` оригинала, **переживает ходы**: тело идёт к той же точке сколько нужно ходов и выбирает новую, только прибыв (разведка `0x5A13D0`).
    #[must_use]
    pub fn patrol_target(&self) -> Option<usize> {
        self.patrol_target
    }

    /// Записать точку патруля. `None` — «маршрут пуст, вернуть точку на место тела»: следующий проход выберет новую.
    pub fn set_patrol_target(&mut self, target: Option<usize>) {
        self.patrol_target = target;
    }

    /// Список игнорирования: набор оригинала на `+88`. Читает вызывающий, чтобы сфокусировать узел на цели, которой список не называет; пишет [`Self::push_ignored`].
    #[must_use]
    pub fn ignored_targets(&self) -> &[usize] {
        &self.ignored_targets[..self.ignored_len]
    }

    /// Цель в список игнорирования: ветка прерывания `1` `thinkAttack` (`sub_576700`, «нет линии огня - добавляем врага в список игнорирования»). У движка множество: повторное добавление no-op.
    pub fn push_ignored(&mut self, target: usize) {
        let live = &self.ignored_targets[..self.ignored_len];
        if !live.contains(&target) && self.ignored_len < IGNORED_TARGETS_CAP {
            self.ignored_targets[self.ignored_len] = target;
            self.ignored_len += 1;
        }
    }

    /// Очистить список игнорирования: `sub_473D30(this+22)`, `thinkAttack` зовёт при ретейке хода (`phase == 1`) и на кодах прерывания `4`/`5`.
    pub fn clear_ignored(&mut self) {
        self.ignored_len = 0;
    }

    /// Клетка предмета, к которой идёт [`State::KitTake`]: `+64/+68`.
    #[must_use]
    pub fn kit_target(&self) -> Option<usize> {
        self.kit_target
    }

    /// Снять одноразовый запрос «встать», если он стоит. `Some(())`: кадр обязан вызвать `AiWorld::stand_up` (`sub_5B6D80`) и отчитаться [`Act`](super::ai_turn::Act).
    pub fn take_stand_up_request(&mut self) -> Option<()> {
        self.owe_stand_up.then_some(())
    }

    /// Снять одноразовый запрос «сесть», если он стоит. `Some(())`: кадр обязан вызвать `AiWorld::sit_down` (`sub_5B6D30`); результат мир игнорирует, у движка его тоже никто не читает (отказ по MP ход уже не спасает).
    pub fn take_sit_down_request(&mut self) -> Option<()> {
        self.owe_sit_down.then_some(())
    }

    /// Записать клетку предмета или забыть её (`None`), когда достигнута или потеряна.
    pub fn set_kit_target(&mut self, cell: Option<usize>) {
        self.kit_target = cell;
    }

    /// Поставить узел в заданное состояние, сбросив счётчики, которые сбрасывают правила входа (для тестов и восстановления сохранённого узла).
    pub fn set_state(&mut self, state: State) {
        self.enter(state);
    }

    /// `sub_5A4B90`, слот 8 vtable «выключить узел»: `state = 6`, затем слот 7. Доказано данными (`vtables.tsv`: слот 8 `FixedEnemyNode 0x695BA0` и `AssaultEnemyNode 0x69688C` один `0x5A4B90`) и четырнадцатибайтовым телом, процитированным на [`State::Stopped`].
    /// Пишется СНАРУЖИ машины (ни один обработчик обоих классов не пишет `6`), поэтому метод, а не переход.
    pub fn stop(&mut self) {
        self.state = State::Stopped;
    }

    /// `sub_59CE60`, слот 7 «выключен ли узел»: `state == 6 && *(this+4) == 0`. Второй член — слот ТЕКУЩЕЙ АКТИВНОСТИ узла, у порта вне структуры ([`super::ai_turn::Sensed::previous_action_busy`]), поэтому вызывающий передаёт его, а не метод делает вид, что знает.
    #[must_use]
    pub fn is_stopped(&self, action_busy: bool) -> bool {
        self.state == State::Stopped && !action_busy
    }

    /// `sub_5B8750(this, NULL)`: тик БЕЗ указателя `done`: пре-гейт пишет в фазу начало ([`TurnPhase::Clear`], `0`) и выходит, автомат не запускается; так `sub_5969D0` обслуживает НЕкурсорных детей каждый кадр.
    pub fn tick_null(&mut self) {
        self.phase = TurnPhase::Clear;
    }

    /// Каким компаратором СТАЦИОНАРНЫЙ лист выбирает клетку обстрела: `sub_59D950` (`FixedEnemyNode::thinkBase`), и **это не класс, а ветка**. Доказано данными (собственные строки лога движка, печатаемые за инструкцию до конструктора компаратора каждой ветки) и псевдокодом для ветвления:
    ///
    /// | branch | printed | constructor | kind |
    /// |---|---|---|---|
    /// | `sub_5B4950(me, &set) != 0` -- MY OWN visible-enemy set is not empty | `\|F\|thinkBase: я увидел врага!` (`0x695C0C`) | `sub_5B30D0` | [`HexComparatorKind::Assault`] |
    /// | otherwise, the GROUP's reported set (`sub_5B4AC0`) yields one | `\|F\|thinkBase: моя команда засекла врага!` (`0x695C2C`) | `sub_5B30F0` | [`HexComparatorKind::Fixed`] |
    ///
    /// Страж, заметивший вас САМ, идёт к штурмовому кольцу дистанции, а действующий по радиовызову почти не покидает пост. Это единственное место корпуса, где один узел на ходу меняет компаратор, и поэтому «фиксированное» тело оригинала иногда идёт в атаку (разведка hex-comparators §8).
    ///
    /// Ветка `Fixed` достижима: ответ группы — `sub_5B4AC0` (`level::scene::GameScene::group_visible_hostiles`), спрашивается в порядке веток `thinkBase`, только когда собственное зрение тела ничего не нашло, и её первый номер КОРМИТ тело целью (`Sensed::group_spotted_enemy`, `GameScene::sense`).
    /// ОТСТУПЛЕНИЕ: какой член множества движок отдаёт телу, не прочитано; порт отдаёт ПЕРВЫЙ (по возрастанию номера множества).
    #[must_use]
    pub const fn comparator_kind(saw_enemy_himself: bool) -> HexComparatorKind {
        if saw_enemy_himself {
            HexComparatorKind::Assault
        } else {
            HexComparatorKind::Fixed
        }
    }

    /// Перейти в `state`, сбросив счётчик, который этот вход обесценивает: `retries` принадлежит `Base`, `look_step` — `LookRound`, и каждый чистится при выходе из своего состояния или повторном входе. Выход из `LookRound` в `Base` чистит ОБА: обзор кончен, и бюджет повторов базы начинается заново.
    pub(super) fn enter(&mut self, state: State) {
        if state != State::Base {
            self.retries = 0;
        }
        if state == State::LookRound || self.state == State::LookRound {
            self.look_step = 0;
        }
        if self.state == State::LookRound && state == State::Base {
            self.retries = 0;
        }
        self.state = state;
    }

    pub(super) fn tick_base(&mut self, inputs: &Inputs) -> bool {
        // У техники состояния поиска оружия нет ([`Inputs::tech`]); безоружная машина (`armored_vechicle`, весь блок оружия нули) продолжает, что бы ни значило её поведение, как её собственный класс.
        if !inputs.has_usable_weapon && !inputs.tech {
            self.enter(State::WeaponSearch);
            false
        } else if inputs.target_found {
            // Новая атака ретейкает ход (`phase == 1` у движка), ретейк гонит `sub_473D30(this+22)`: список игнорирования в новое столкновение не переживает.
            self.clear_ignored();
            self.enter(State::Attack);
            false
        } else if inputs.kit_site.is_some() {
            // `sub_5B8840(this+64)`: клетка предмета паркуется на узле, и узел идёт в состояние `7` (`thinkMedkitTake`); строки обработчика называют аптечку.
            self.kit_target = inputs.kit_site;
            self.enter(State::KitTake);
            self.phase = TurnPhase::Working;
            false
        } else if inputs.patrols {
            // Состояние `0` у `PatrolEnemyNode` — `thinkPatrol`, который ХОДИТ: состояния обзора и счётчика простоя у него нет ([`Inputs::patrols`]); ходьбой управляет вызывающий (`AiSide::patrol_step`), узел лишь держит ход открытым.
            self.phase = TurnPhase::Working;
            false
        } else {
            // `if ( (int)++*(_DWORD *)(this + 56) >= 3 )`: оригинал увеличивает ПЕРВЫМ и сравнивает НОВОЕ значение, так что тело стоит ровно ДВА хода и обзор идёт на ТРЕТИЙ (сравнение до приращения, как было до разведки `0x59D950`, давало лишний ход простоя на обзор).
            //
            // Обработчик события `6` (`sub_59CDC0`) пишет `2` прямо в счётчик, когда выстрел попадает в тело или ближе 5.0 к нему, так что следующий же проход простоя читает `++2 >= 3` и обозревает СРАЗУ, а не после двух тихих ходов.
            if inputs.shot_fired_nearby {
                self.retries = RETRY_LIMIT - 1;
            }
            self.retries += 1;
            if self.retries >= RETRY_LIMIT {
                // «пора оборачиваться»: `+12 = 2`, `+40 = 1`, `+56 = 0`: ход идёт ДАЛЬШЕ, первое плечо обзора ставится активностью; `enter` чистит счётчик.
                self.enter(State::LookRound);
                self.phase = TurnPhase::Working;
            } else {
                // «еще не время обернуться»: `+12 = 3` и больше ничего; тело НИЧЕГО не делает.
                self.phase = TurnPhase::Spent;
            }
            false
        }
    }

    pub(super) fn tick_look_round(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            self.enter(State::Attack);
            false
        } else if self.look_step >= LOOK_STEPS {
            self.enter(State::Base);
            self.phase = TurnPhase::Spent;
            false
        } else {
            self.look_step += 1;
            false
        }
    }

    /// `thinkAttack` по телу `sub_59CEB0`, прочитанному целиком. Собственный `switch` движка по полю прерывания делает три РАЗНЫЕ вещи, и ни одна не смена состояния:
    ///
    /// | code | printed line | what it does |
    /// |---|---|---|
    /// | `7` | "закончились мувпоинты" | clears the code, `phase = 3`. **State stays `Attack`.** |
    /// | `4`/`5` | "сработала реакция или увидел нового врага" | clears the code AND the ignore list, `phase = 1` -- the turn is retaken from the top |
    /// | `1` | "нет линии огня - добавляем врага в список игнорирования" | puts the target in the ignore list and re-decides; the only branch that returns non-zero |
    ///
    /// В `Return2Base` ведёт ОДИН путь: «врагов нет - на базу», то есть цели нет вовсе.
    ///
    /// # Список игнорирования оживляет код `1`
    ///
    /// Список — поле УЗЛА ([`Self::ignored_targets`], набор движка на `+88`), а не мира. Арифметика движка буквально: текущая цель идёт в список (`sub_576700`); разность «видимые минус игнорируемые» (`sub_5B7F10`) спрашивается заново: непустой ответ значит, что есть другая цель,
    /// `phase = 2`, и обработчик возвращает `1` (диспетчер перезапускает его в ТОМ ЖЕ кадре; порт переносит перефокус на следующий кадр: «одно действие за кадр», [`Inputs::next_target`]); пустой ответ падает в `sub_5B60F0`.
    /// Этот помощник спрашивает НЕ «остались ли MP», а «ЧЕЛОВЕК ЛИ И СИДИТ ЛИ» (`GraphHuman+48 == 1`): сидит → встать (`sub_5B6D80`), очистить ignore и повторить попытку (`phase = 2`); не сидит → ветка завершения (`phase = 3`) со своей установкой стойки у движка
    /// (не воспроизведено: тела `5B6D80`/`5B6D30` в корпусе не читаны, [`AssaultNode::tick_attack`] про ту же пару). Само вставание — действие кадра, его выполняет мир через `AiSide::attack_chain` ([`Self::owe_stand_up`]).
    pub(super) fn tick_attack(&mut self, inputs: &Inputs) -> bool {
        // Как в `tick_base`: у техники искать негде ([`Inputs::tech`]).
        if !inputs.has_usable_weapon && !inputs.tech {
            self.enter(State::WeaponSearch);
            return false;
        }
        if !inputs.target_found {
            // «врагов нет - на базу».
            self.enter(State::Return2Base);
            return false;
        }
        match inputs.interrupt {
            Interrupt::OutOfMovePoints => {
                // Ход кончен на месте; узел в следующий ход всё ещё атакует.
                self.phase = TurnPhase::Spent;
                false
            }
            Interrupt::Reaction | Interrupt::NewEnemy => {
                // «сработала реакция или увидел нового врага»: `sub_473D30(this+22)` ПЕРВЫМ, затем `phase = 1`: ретейк снова видит ПОЛНЫЙ набор; с списком на узле это наблюдаемая чистка.
                self.clear_ignored();
                self.phase = TurnPhase::Started;
                false
            }
            Interrupt::NoLineOfFire => {
                // «нет линии огня - добавляем врага в список игнорирования»: сама вставка в `AiSide::attack_chain`, единственном месте, знающем НОМЕР СУЩНОСТИ цели (движок пушит сущность, `sub_576700(&list, &target)`; список порта ключуется так же).
                if inputs.next_target.is_some() {
                    // Другая цель пережила список: `phase = 2`, возврат `1`: диспетчер перезапускает `thinkAttack`, решающий уже по разности; перефокус порта на следующем кадре (`Inputs::next_target`).
                    self.phase = TurnPhase::Working;
                } else if inputs.is_sitting {
                    // `sub_5B60F0` ответил «человек и сидит»: встать (`sub_5B6D80`), очистить ignore и повторить (`phase = 2`). Вставание делает мир одним действием кадра (`AiWorld::stand_up`), поэтому узел лишь ставит одноразовый запрос; встав, тело на следующем кадре перерешает с полным набором (у стоящего линия огня может открыться).
                    self.clear_ignored();
                    self.owe_stand_up = true;
                    self.phase = TurnPhase::Working;
                } else {
                    // Не сидит: ветка завершения `sub_59CEB0`: сесть (`sub_5B6D30`) и `phase = 3`. Список при выходе НЕ чистится: его чистит только да-ветка (и ретейк `phase == 1` / коды `4`/`5`).
                    self.owe_sit_down = true;
                    self.phase = TurnPhase::Spent;
                }
                false
            }
            Interrupt::None => {
                if inputs.aimed_at_target {
                    self.state = State::Attack;
                    true
                } else {
                    false
                }
            }
        }
    }

    pub(super) fn tick_return_to_base(&mut self, inputs: &Inputs) -> bool {
        // У техники состояние 2 — `sub_5A8910`, возврат НАПРАВЛЕНИЯ: тело не ходит, «дошёл» значит «снова смотрит на исходный курс» (разница < 6°); маршрута домой нет, вопрос route_available пропускается целиком.
        let home_reached = if inputs.tech {
            inputs.at_spawn_heading
        } else {
            inputs.at_home
        };
        if home_reached {
            self.enter(State::Base);
            false
        } else if inputs.interrupt != Interrupt::None || !inputs.can_act {
            self.phase = TurnPhase::Spent;
            false
        } else if !inputs.tech && !inputs.route_available {
            self.enter(State::Base);
            false
        } else {
            false
        }
    }

    pub(super) fn tick_weapon_search(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_site_known && inputs.route_available {
            self.enter(State::WeaponTake);
            false
        } else if inputs.interrupt != Interrupt::None || !inputs.can_act {
            self.phase = TurnPhase::Spent;
            false
        } else if inputs.weapon_site_known {
            // Клетка известна, но маршрута нет: восстановленный обработчик просит повтор, а не простой.
            self.phase = TurnPhase::Spent;
            false
        } else {
            false
        }
    }

    pub(super) fn tick_weapon_take(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_taken {
            self.enter(State::Return2Base);
            false
        } else if inputs.interrupt != Interrupt::None {
            self.phase = TurnPhase::Spent;
            false
        } else if !inputs.weapon_site_known || !inputs.route_available {
            self.enter(State::Return2Base);
            false
        } else {
            false
        }
    }

    /// Один кадр: диспетчер из дока модуля.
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
                State::Base => self.tick_base(inputs),
                State::LookRound => self.tick_look_round(inputs),
                State::Attack => self.tick_attack(inputs),
                State::Return2Base => self.tick_return_to_base(inputs),
                State::WeaponSearch => self.tick_weapon_search(inputs),
                State::WeaponTake => self.tick_weapon_take(inputs),
                // `sub_5B8230`, общий с штурмовым классом. Его `return 1` держит кадр диспетчера (ходьба играет); `return 0` говорит «прибыл и взял», и следующее состояние пишет ДИСПЕТЧЕР: состояние `3` у фиксированного класса (Return2Base). `sub_machine_finished` — это «прибыл и взял».
                State::KitTake => {
                    if inputs.sub_machine_finished {
                        self.enter(State::Return2Base);
                    }
                    break;
                }
                // Ветка диспетчера ПО УМОЛЧАНИЮ: у `sub_59CCE0` нет `case 6`, значение выходит из цикла с нетронутым `keep`, узел дальше не думает ([`State::Stopped`]).
                State::Stopped => break,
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
