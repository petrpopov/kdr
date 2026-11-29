//! Сторона ИИ (`AiSide`): дерево узлов, состояние хода, учёт тел и порядок обхода.

use super::*;

/// Что произвёл один кадр компьютерной стороны.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideTick {
    /// Сторона доиграла: флаг, который `turn_ring` пишет в свой `done`. Истина: курсор `cursor == order.len()` либо бюджет.
    pub done: bool,
    /// Частное полосы прогресса (`sub_557040`, по собственному весу дерева): числитель = `AiSide::completed_weight` (`this+12`) + доля курсорного ребёнка, знаменатель = число детей (`AiSide::order`); reep уменьшает знаменатель («остановленный ребёнок исчезает из slot4»). `0.0` для стороны без детей.
    pub fraction: f32,
    /// Единственное действие этого кадра, если было.
    pub acted: Option<Act>,
    /// Ход кончен по [`MAX_FRAMES_PER_TURN`], а не потому, что тела доиграли.
    pub exhausted: bool,
    /// Сколько тел ещё держало ход в КОНЦЕ кадра. Нужно, потому что сообщение бюджета говорит «это баг», не говоря чей: живой прогон застрял на стороне из 21 после того, как одиннадцать сходили, и в логе не названы те, что не кончили.
    pub holding: usize,
    /// Диагностика по телам, тикнутым В ЭТОМ кадре (доигравшее не спрашивается снова). Нужна, потому что живой прогон показал сторону из 21, стрелявшую дважды, и лог не говорил, остальные 19 никого не видели, не могли стрелять или были сломаны.
    pub census: Census,
}

/// Почему тела стороны действовали или нет, по одному кадру.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Census {
    /// Тел, ещё державших ход в начале кадра.
    pub asked: usize,
    /// ...из них нашли цель вообще.
    pub with_target: usize,
    /// ...из них могли выстрелить сейчас.
    pub could_fire: usize,
    /// ...из них без пригодного оружия.
    pub unarmed: usize,
    /// ...из них без очков хода.
    pub spent_points: usize,
}

/// Какой КЛАСС листа получило тело, с его состоянием внутри. В оригинале это разные классы: разные vtable, диспетчеры, число состояний, номера не совпадают, поэтому порт держит их разными типами, а не одной машиной с флагом режима.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Node {
    /// `FixedEnemyNode` (`sub_59CCE0`) и его варианты `patrols`/`tech`.
    Fixed(LeafNode),
    /// `AssaultEnemyNode` (`sub_5A4560`).
    Assault(AssaultNode),
    /// `CivilianNode` (`sub_59A760`): одиннадцать состояний, свой наблюдатель, к двум боевым классам отношения нет ([`CivilianNode`]).
    Civilian(CivilianNode),
    /// Один из трёх классов ботов: `sub_59A520` / `sub_59AC10` / `sub_59AAE0`.
    Bot(BotNode),
    /// `BusNode` (`sub_59A660`).
    Bus(BusNode),
    /// `AlarmistNode` (`sub_59C6C0`).
    Alarmist(AlarmistNode),
    /// `PatrolEnemyNode` (`sub_59F910`, vtable `0x6960B8`).
    Patrol(PatrolNode),
}

impl Node {
    /// Состояние узла, какой бы он ни был класс: для строки лога или теста.
    #[must_use]
    pub fn state(self) -> NodeState {
        match self {
            Self::Fixed(node) => NodeState::Fixed(node.state()),
            Self::Assault(node) => NodeState::Assault(node.state()),
            Self::Patrol(node) => NodeState::Patrol(node.state()),
            Self::Civilian(node) => NodeState::Civilian(node.state()),
            Self::Bot(node) => NodeState::Bot(node.state()),
            Self::Bus(node) => NodeState::Bus(node.state()),
            Self::Alarmist(_) => NodeState::Alarmist,
        }
    }

    /// `sub_5A4B90`, слот 8 vtable ОБОИХ классов: выключить узел (состояние `6`). Значение пишется снаружи машины, никогда обработчиком ([`super::ai_node::State::Stopped`](crate::logic::ai::ai_node::State::Stopped)), поэтому это метод узла и вызов в [`AiSide::tick`].
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn stop(&mut self) {
        match self {
            Self::Fixed(node) => node.stop(),
            Self::Assault(node) => node.stop(),
            // У патруля СВОИ слоты стопа (`sub_59FAC0` пишет 7: шестёрка занята thinkPursuit), механика та же.
            Self::Patrol(node) => node.stop(),
            // ...и собственный слот 8 `CivilianNode` (`sub_59ADE0`) пишет `11`, значение, на которое у его диспетчера нет случая ([`CivilianState::Finished`]).
            Self::Civilian(node) => node.stop(),
            // Ни у одного из трёх новых классов слота 8 нет вовсе: их vtable несут базовую запись `AINode`, и ничто в `sub_59A520`/`sub_59A660`/`sub_59C6C0` не читает значение «выключено». Бот, автобус или паникёр, покинувший сторону, просто больше не тикается (`side_bodies` его не называет); состояния для записи нет, и выдумка дала бы им остановку, которой движок им не даёт.
            Self::Bot(_) | Self::Bus(_) | Self::Alarmist(_) => {}
        }
    }

    /// `sub_59CE60`, слот 7 vtable обоих классов: «выключен ли узел И бездействует ли».
    #[must_use]
    pub fn is_stopped(self, action_busy: bool) -> bool {
        match self {
            Self::Fixed(node) => node.is_stopped(action_busy),
            Self::Assault(node) => node.is_stopped(action_busy),
            Self::Patrol(node) => node.is_stopped(action_busy),
            Self::Civilian(node) => node.is_stopped(action_busy),
            // См. `stop`: у этих трёх слота нет, они никогда не «выключены».
            Self::Bot(_) | Self::Bus(_) | Self::Alarmist(_) => false,
        }
    }

    /// `sub_5B8750(this, NULL)`: тик БЕЗ указателя `done`: пре-гейт сбрасывает фазу диспетчера в начало ([`crate::logic::activity::TurnPhase::Clear`], `0`) и выходит, не запуская автомат. Так движок обслуживает НЕкурсорных детей каждый кадр (`sub_5969D0`: `if (child != курсор) slot2(child, NULL)`).
    pub fn tick_null(&mut self) {
        match self {
            Self::Fixed(node) => node.tick_null(),
            Self::Assault(node) => node.tick_null(),
            Self::Patrol(node) => node.tick_null(),
            // Мирные и боты no-op, и это чтение их диспетчеров, а не пробел: у `CivilianNode`/`IndifferentNode`/`FixedNPCNode`/`BusNode` и трёх ботов пре-гейта `sub_5B8750` в диспетчерах нет (их тики с него не начинаются), и NULL-вызов фазу не сбрасывает. Собственный сброс фазы ботов — `BotNode::begin_turn`, который зовёт [`Self::begin_turn`].
            Self::Civilian(_) | Self::Bot(_) | Self::Bus(_) | Self::Alarmist(_) => {}
        }
    }
}

/// Состояние любого класса, чтобы одна строка лога называла оба.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    Fixed(State),
    Assault(AssaultState),
    /// [`PatrolState`].
    Patrol(PatrolState),
    /// [`CivilianState`].
    Civilian(CivilianState),
    /// [`BotState`].
    Bot(BotState),
    /// [`BusState`].
    Bus(BusState),
    /// У `AlarmistNode` поля состояния нет вовсе (`super::ai_civil`).
    Alarmist,
}

/// Ход одной компьютерной стороны: лист на тело плюс кто уже доиграл. Это чтение [`AiSide`] **`CompoundNode`** движка (`sub_596870`): список детей `this+1`, курсор `this+2`, накопитель веса `this+12`. Каждую сторону обходит ровно ОДИН курсорный ребёнок; остальные обслуживаются (`Self::service`, `sub_5969D0`).
/// Подкоманды (`SubteamNode`) не воспроизводимы (док модуля); архитектура готова к рекурсивному обобщению.
#[derive(Debug, Clone, Default)]
pub struct AiSide {
    pub(super) side: i32,
    pub(super) nodes: BTreeMap<usize, Node>,
    pub(super) spent: BTreeSet<usize>,
    pub(super) frames: u32,
    /// Кадры подряд, когда прогресса нет, но активность видимо играет: свой счёт и свой потолок ([`MAX_FRAMES_WHILE_ACTION_PLAYS`]), отдельно от застоя [`Self::frames`].
    pub(super) frames_playing: u32,
    /// Порядок первого появления тел: список детей `CompoundNode` `this+1`. Порядок ВСТАВКИ (как тело впервые попало в `side_bodies`, ≙ порядок спавна), не порядок номеров: переиспользованный номер встаёт в конец, как новый ребёнок. Держится под [`Self::service`]: покинувшие сторону тела вычёркиваются с фиксапом курсора.
    pub(super) order: Vec<usize>,
    /// Курсор `this+2`: индекс в [`Self::order`] текущего ребёнка. `cursor == order.len()` ≙ «курсор == хвост»: ход стороны доигран (`sub_596870`: `*done = 1`). Сбрасывается в 0 в [`Self::begin_turn`].
    pub(super) cursor: usize,
    /// Накопитель веса завершённых детей: `this+12`. Ребёнок приносит свой вес (`slot4` листа = 1.0, `sub_59AE10`), когда курсор его проходит; знаменатель полосы — [`Self::order`].len() (частное `sub_557040`).
    pub(super) completed_weight: f32,
    /// Тела, чей фиксированный лист уже выбрал клетку обстрела В ЭТОТ ХОД. Движок гейтит весь блок «выбрать клетку» по `*(this+12) == 1`, полю фазы, равному `1` только на первом проходе хода: сам блок пишет туда `2` (`0x0059d278 mov dword ptr [edi + 0xc], 2`). Обратно в `1` ставят только коды прерывания `4`/`5`
    /// («сработала реакция или увидел нового врага»); код 5 (замеченное) доставляется (`new_enemy_interrupts`), и набор чистится при этой доставке: ретейк хода может снова выбрать клетку. Код 4 (ответный выстрел, `sub_5C0030` -> `sub_5BFE50`) писателя в порту не имеет.
    pub(super) repositioned: BTreeSet<usize>,
    /// Кому `IndifferentNode` (`sub_59AA50`) уже отдался в этом ходу: фаза диспетчера сбрасывается его вызовом `a2 == nullptr` (`AiSide::begin_turn`), и `sub_5AD060` ([`AiSide::panic_gate`] с `assign`) звучит РАЗ В ХОД, не раз в кадр.
    pub(super) indifferent_gated: BTreeSet<usize>,
    /// Тела, чью ходьбу остановило ЗАМЕЧЕННОЕ (`OpponentViewDrv`, код прерывания 5) и чей ход ещё не ретейкнут. Повторяет поле прерывания движка `+9`/`+36`: ДЕРЖИТСЯ, пока собственный `thinkAttack` узла его не потребит: `AiSide::tick` доставляет на первом тике узла в состоянии Attack и чистит там же,
    /// где обработчики чистят `*(this+9)`, переживая границу хода так же, как поле движка. Писатель — [`AiWorld::take_walk_interrupt`]; код РЕАКЦИИ 4 писателя у порта не имеет (подсистемы нет), поэтому здесь только замеченное.
    pub(super) new_enemy_interrupts: BTreeSet<usize>,
    /// События «кончились мувпоинты» (код `7`), принятые от мира, но ещё не доставленные в машину узла: порт-эквивалент поля `+0x24` узла. Принимаются в [`Self::service`] для КАЖДОГО тела (движение могло доиграть на последнем очке, пока владелец ждал завершения курсора), доставляются курсорному телу в кадре.
    /// Чистятся в [`Self::begin_turn`]: новый ход, очки восстановлены, устаревшее «нет очков» смысла не имеет.
    pub(super) move_points_events: BTreeSet<usize>,
    /// Тела, чей выстрел этот ход уже ОТКАЗАЛ мир (`AiWorld::fire` == false при пройденном [`Sensed::aimed_at_target`]). У оригинала после доворота фабрика `sub_5B71A0` отказывает только по цене/патронам, и повторная попытка в том же ходу даст тот же исход; держать кадр до бюджета сторожа — выдумка порта.
    /// Второй отказ [`AiSide::attack_chain`] сдаёт ход ([`Act::GaveUp`]); подход после ПЕРВОГО отказа («подойдем поближе») работает как прежде. Чистится в [`Self::begin_turn`].
    pub(super) fire_refused: BTreeSet<usize>,
    /// `PanicPlayerDetails::PanicPlayerImp`: гейт, которым каждый мирный узел открывает ход (`sub_5AD060` / `sub_5AD010`). В оригинале один объект на всю игру, здесь по одному на сторону: разница без поведенческого веса, пока [`AiWorld::panic_reaction_playing`] отвечает `false` (синглтон назначается и отпускается внутри одного кадра, две стороны за него не спорят);
    /// назван вслух, потому что это СТАЛО бы важно, как только реакция сможет идти несколько кадров.
    pub(super) panic_player: PanicPlayer,
    /// Диагностика порта для строки `STALL`: сколько раз за ход сторона тикалась и что в последний раз сбросило страховку кадров. Живой лог cityhall показал страховку на нуле, и по нему нельзя было отличить «сторона не тикается» от «каждый кадр выдаёт действие»; эти поля отвечают на это сразу.
    pub(super) ticks: u64,
    pub(super) last_progress: Option<(u64, Progress)>,
}

/// Что в последний раз засчиталось ходу стороны за прогресс (сбросило [`AiSide::frames`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Progress {
    /// Тело отходило или курсор прошёл ребёнка.
    Spent,
    /// Мир принял действие.
    Acted(Act),
}

impl AiSide {
    #[must_use]
    pub fn new(side: i32) -> Self {
        Self {
            side,
            nodes: BTreeMap::new(),
            spent: BTreeSet::new(),
            frames: 0,
            frames_playing: 0,
            order: Vec::new(),
            cursor: 0,
            completed_weight: 0.0,
            repositioned: BTreeSet::new(),
            indifferent_gated: BTreeSet::new(),
            new_enemy_interrupts: BTreeSet::new(),
            move_points_events: BTreeSet::new(),
            fire_refused: BTreeSet::new(),
            panic_player: PanicPlayer::new(),
            ticks: 0,
            last_progress: None,
        }
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn side(&self) -> i32 {
        self.side
    }

    /// Состояние, в котором припаркован ФИКСИРОВАННЫЙ лист тела, для лога или теста. `None` для тела без узла И для ведомого штурмовым узлом ([`Self::assault_state_of`]).
    #[must_use]
    #[cfg(test)]
    pub fn state_of(&self, body: usize) -> Option<State> {
        match self.nodes.get(&body) {
            Some(Node::Fixed(node)) => Some(node.state()),
            _ => None,
        }
    }

    /// Состояние ШТУРМОВОГО листа тела. `None` для фиксированного: так тест утверждает, что тело на штурмовой машине, а не просто в одноимённом состоянии не той.
    #[must_use]
    #[cfg(test)]
    pub fn assault_state_of(&self, body: usize) -> Option<AssaultState> {
        match self.nodes.get(&body) {
            Some(Node::Assault(node)) => Some(node.state()),
            _ => None,
        }
    }

    /// Весь узел, класс включая.
    #[must_use]
    #[cfg(test)]
    pub fn node_of(&self, body: usize) -> Option<Node> {
        self.nodes.get(&body).copied()
    }

    /// Тело с этим номером УНИЧТОЖЕНО: вся память о нём стирается.
    ///
    /// `{ДИЗ 0x51F5C2..0x51F5CD}` удаление из реестра обнуляет слот и зовёт удаляющий деструктор:
    /// `mov dword [eax+edx*4], 0` / `mov eax,[ecx]; push 1; call [eax]`; лист привязан к сущности,
    /// а не к числу. `{ДИЗ 0x516EB7..0x516ECC}` номер живёт дальше: добавление отдаёт ПЕРВЫЙ
    /// СВОБОДНЫЙ слот с единицы. Порт хранит листья в `Self::nodes` по номеру, и без стирания
    /// новое тело унаследовало бы чужой лист (точку патруля, врага, ногу маршрута автобуса) и через
    /// `Self::spent` «уже отходило». Достижимо КАЖДЫЙ ХОД: `_bus_turn.act` на `china_town` делает
    /// `disappear` двух автобусов и `spawnz` двух новых по `on_start_turn`.
    ///
    /// [`PanicPlayer`] отпускается как у движка (`sub_5AD010`: `sub_515A20(this)` + `this[1] = 0`),
    /// только когда занят ИМЕННО этим телом. Из `Self::order` тело вычёркивается с фиксапом
    /// курсора (`sub_596870`: индекс < курсора сдвигает курсор влево; == курсору — курсор остаётся
    /// и указывает на следующего).
    pub fn forget_body(&mut self, body: usize) {
        self.nodes.remove(&body);
        for node in self.nodes.values_mut() {
            if let Node::Patrol(node) = node {
                if node.last_enemy_body() == Some(body) {
                    node.set_last_enemy_body(None);
                }
            }
        }
        self.spent.remove(&body);
        self.repositioned.remove(&body);
        self.new_enemy_interrupts.remove(&body);
        self.move_points_events.remove(&body);
        self.fire_refused.remove(&body);
        self.forget_from_order(body);
        if self.panic_player.assigned() == Some(body) {
            self.panic_player.busy(false);
        }
    }

    /// Вычеркнуть тело из списка детей с фиксапом курсора: учёт `sub_596870`, общий для [`Self::forget_body`] и reep'а [`Self::service`].
    pub(super) fn forget_from_order(&mut self, body: usize) {
        if let Some(index) = self.order.iter().position(|&child| child == body) {
            self.order.remove(index);
            if index < self.cursor {
                self.cursor -= 1;
            }
            // index == cursor: курсор остаётся НА индексе: после удаления он указывает на следующего ребёнка, как у движка.
        }
    }

    /// Номера тел, за которыми эта сторона держит лист, включая уже отходивших. Не то же, что [`Self::still_holding`]: там отходившие отфильтрованы, а унаследовать чужой лист новый жилец слота может как раз через них: «уже отходил» — второй из двух исходов, названных у [`Self::forget_body`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn bodies_with_nodes(&self) -> Vec<usize> {
        self.nodes.keys().copied().collect()
    }

    /// Порядок детей дерева: [`Self::order`] как есть. Порядок ВСТАВКИ (первого появления), не порядок номеров; шов для красной пробы `the_child_list_order_is_insertion_order_not_body_number`.
    #[must_use]
    #[cfg(test)]
    pub fn child_order(&self) -> &[usize] {
        &self.order
    }

    /// Накопленный вес завершённых детей: `this+12`, числитель полосы прогресса вместе с долей курсорного ребёнка.
    #[must_use]
    #[cfg(test)]
    pub fn completed_weight(&self) -> f32 {
        self.completed_weight
    }

    /// Тела, всё ещё державшие ход, с состоянием каждого: то, что нужно строке «это баг» бюджета кадров, чтобы называть имена. «Кто держит ход» — курсорная истина (`order[cursor..]`), не фильтр по `spent`: истина у движка одна, курсор; `spent` — производный кэш.
    #[must_use]
    pub fn still_holding(&self) -> Vec<(usize, Option<NodeState>)> {
        self.order[self.cursor.min(self.order.len())..]
            .iter()
            .map(|body| (*body, self.nodes.get(body).map(|node| node.state())))
            .collect()
    }

    /// Одна строка для лога зависания хода: курсор, кто держит ход и в каком состоянии узла, ждущие события и счётчики страховки.
    #[must_use]
    pub fn stall_report(&self) -> String {
        let holding: Vec<String> = self
            .still_holding()
            .iter()
            .map(|(body, state)| match state {
                Some(state) => format!("#{body}:{state:?}"),
                None => format!("#{body}:no node"),
            })
            .collect();
        format!(
            "ai side {}: cursor {}/{}, {} spent, weight {:.1}, holding {:?}, \
             pending move_points_events {:?}, new_enemy_interrupts {:?}, \
             guard frames {}/{} (no progress) and {}/{} (action playing), \
             ticked {} time(s) this turn, last progress {}",
            self.side,
            self.cursor,
            self.order.len(),
            self.spent.len(),
            self.completed_weight,
            holding,
            self.move_points_events,
            self.new_enemy_interrupts,
            self.frames,
            crate::core::tuning::tuning().ai.max_frames_per_turn,
            self.frames_playing,
            crate::core::tuning::tuning()
                .ai
                .max_frames_while_action_plays,
            self.ticks,
            self.last_progress.map_or_else(
                || "never".to_owned(),
                |(tick, progress)| format!("at tick {tick}: {progress:?}"),
            ),
        )
    }

    /// Полный снимок стороны для отладочного порта (`ai`): все дети по порядку с меткой курсора, «отходил» и состоянием узла, плюс наборы событий и счётчики страховки. Только чтение.
    #[must_use]
    pub fn debug_report(&self) -> String {
        let mut out = format!(
            "side {}: cursor {}/{}, spent {:?}, weight {:.1}, guard frames {}/{} (no progress) {}/{} (action playing)\n",
            self.side,
            self.cursor,
            self.order.len(),
            self.spent,
            self.completed_weight,
            self.frames,
            crate::core::tuning::tuning().ai.max_frames_per_turn,
            self.frames_playing,
            crate::core::tuning::tuning().ai.max_frames_while_action_plays,
        );
        out.push_str(&format!(
            "  new_enemy_interrupts {:?}, move_points_events {:?}, repositioned {:?}, fire_refused {:?}, panic_player {:?}\n",
            self.new_enemy_interrupts,
            self.move_points_events,
            self.repositioned,
            self.fire_refused,
            self.panic_player.assigned(),
        ));
        for (index, body) in self.order.iter().enumerate() {
            let mark = if index == self.cursor { ">" } else { " " };
            let state = self.nodes.get(body).map_or_else(
                || "no node".to_owned(),
                |node| format!("{:?}", node.state()),
            );
            let spent = if self.spent.contains(body) {
                "spent"
            } else {
                "-"
            };
            out.push_str(&format!("  {mark}[{index}] #{body} {spent} {state}\n"));
        }
        out
    }

    #[must_use]
    #[cfg(test)]
    pub fn spent_count(&self) -> usize {
        self.spent.len()
    }

    /// Новый ход: никто не доиграл, бюджет кадров начинается заново. Узлы СОХРАНЯЮТСЯ: состояние листа — то, что тело помнит между ходами (в оригинале поле дерева, переживающего ход, а не перестраиваемого).
    /// Курсор в начало списка детей, накопитель веса в ноль (`this+2 = 0`, `this+12 = 0`). Механизм сброса курсора у движка НЕ найден (вероятно, observer `{side, 0}`: событие «ход стороны начался», на которое подписан корень); порт сбрасывает его здесь, в [`SidePlayer::begin_turn`](crate::logic::session::turn_ring::SidePlayer::begin_turn).
    pub fn begin_turn(&mut self) {
        self.spent.clear();
        self.frames = 0;
        self.frames_playing = 0;
        self.ticks = 0;
        self.last_progress = None;
        self.cursor = 0;
        self.completed_weight = 0.0;
        // Поле фазы движка в начале хода `1`, что и заново открывает блок «выбрать клетку обстрела» ([`AiSide::repositioned`]).
        self.repositioned.clear();
        // Собственный вызов `a2 == nullptr` диспетчеров ботов: ЕДИНСТВЕННЫЙ писатель фазы `0` и потому единственное, что заново открывает их гейт паники ([`super::ai_bot::BotNode::begin_turn`]). Без него `sub_5AD060` шёл бы раз за жизнь бота, потому что хвост диспетчера пишет `1`, а не `0`.
        for node in self.nodes.values_mut() {
            if let Node::Bot(bot) = node {
                bot.begin_turn();
            }
        }
        // Тот же вызов у `IndifferentNode` (`sub_59AA50`) ([`Self::indifferent_gated`]).
        self.indifferent_gated.clear();
        // Непоставленные события «нет очков» сгорают на границе хода: очки восстановлены, доставлять некуда.
        self.move_points_events.clear();
        // Отказ выстрела — пер-ходное состояние, новый ход пробует снова.
        self.fire_refused.clear();
    }

    /// Частное `sub_557040`: `this+12` (накопитель завершённых детей) плюс доля курсорного ребёнка, делённые на вес корня. У листа вес = 1.0 (`sub_59AE10`), доля бинарная; курсорное тело, уже отмеченное «отходившим», весит полный 1.0, даже если завершение держит играющая активность.
    /// Знаменатель — [`Self::order`].len(): reep вычёркивает ребёнка и из знаменателя («остановленный ребёнок исчезает из slot4»). При будущем `SubteamNode` знаменатель = СУММА весов детей (`sub_596930`), не их число: слот под это готов.
    pub(super) fn fraction_of(&self) -> f32 {
        if self.order.is_empty() {
            return 0.0;
        }
        let child = match self.order.get(self.cursor) {
            Some(&body) if self.spent.contains(&body) => 1.0,
            _ => 0.0,
        };
        (self.completed_weight + child) / self.order.len() as f32
    }
}
