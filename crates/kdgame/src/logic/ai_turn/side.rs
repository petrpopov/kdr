//! Сторона ИИ (`AiSide`): дерево узлов, состояние хода, учёт тел и порядок обхода.

use super::*;

/// What one frame of a computer side produced.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SideTick {
    /// The side has played out -- the flag `turn_ring` writes into its `done`. F1.2: истина —
    /// курсор: `cursor == order.len()`, либо бюджет.
    pub done: bool,
    /// The progress-bar quotient (`sub_557040`'s, over the tree's own weight). F2.2 (G4):
    /// числитель = [`AiSide::completed_weight`] (`this+12`) + доля курсорного ребёнка,
    /// знаменатель = число детей ([`AiSide::order`]); reep уменьшает знаменатель —
    /// «остановленный ребёнок исчезает из slot4». `0.0` для стороны без детей.
    pub fraction: f32,
    /// The one action performed this frame, if any.
    pub acted: Option<Act>,
    /// The turn was ended by [`MAX_FRAMES_PER_TURN`] rather than by the bodies playing out.
    pub exhausted: bool,
    /// How many bodies were still holding the turn at the END of this frame.
    ///
    /// Exists because the budget's own message says "this is a bug" without saying whose: a live
    /// run stalled a side of 21 after eleven of them had walked, and nothing in the log named the
    /// ones that never finished.
    pub holding: usize,
    /// Diagnostics, counted over the bodies ticked THIS frame (a body that has already played
    /// out is not asked again). Exists because a live run showed a side of 21 firing twice, and
    /// nothing in the log said whether the other 19 saw nobody, could not shoot, or were broken.
    pub census: Census,
}

/// Why a side's bodies did or did not act, counted for one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Census {
    /// Bodies still holding the turn at the start of this frame.
    pub asked: usize,
    /// ...of which found a target at all.
    pub with_target: usize,
    /// ...of which could fire at it right now.
    pub could_fire: usize,
    /// ...of which held no usable weapon.
    pub unarmed: usize,
    /// ...of which were out of move points.
    pub spent_points: usize,
}

/// M11: which leaf CLASS a body got, with its state inside.
///
/// The two are different classes in the original -- different vtables, different dispatchers,
/// different state counts, numbers that do not line up -- so this port keeps them as different
/// types rather than one machine with a mode flag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Node {
    /// `FixedEnemyNode` (`sub_59CCE0`), and its `patrols`/`tech` variants.
    Fixed(LeafNode),
    /// `AssaultEnemyNode` (`sub_5A4560`).
    Assault(AssaultNode),
    /// M12 (P1-12): `CivilianNode` (`sub_59A760`) -- eleven states, its own observer, and no
    /// relation to either combat class. See [`CivilianNode`].
    Civilian(CivilianNode),
    /// M12 (P1-14): one of the three bot classes -- `sub_59A520` / `sub_59AC10` / `sub_59AAE0`.
    Bot(BotNode),
    /// M12 (P1-14): `BusNode` (`sub_59A660`).
    Bus(BusNode),
    /// M12 (P1-14): `AlarmistNode` (`sub_59C6C0`).
    Alarmist(AlarmistNode),
    /// `PatrolEnemyNode` (`sub_59F910`, vtable `0x6960B8`).
    Patrol(PatrolNode),
}

impl Node {
    /// This node's state, whichever class it is -- for a log line or a test.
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

    /// `sub_5A4B90`, vtable slot 8 of BOTH classes -- switch the node off (state `6`).
    ///
    /// See [`super::ai_node::State::Stopped`]: the value is written from outside the machine, never
    /// by a handler, so it is a method on the node and a call in [`AiSide::tick`].
    pub fn stop(&mut self) {
        match self {
            Self::Fixed(node) => node.stop(),
            Self::Assault(node) => node.stop(),
            // У патруля СВОИ слоты стопа (`sub_59FAC0` пишет 7 — шестёрка
            // занята thinkPursuit), механика та же.
            Self::Patrol(node) => node.stop(),
            // ...and `CivilianNode`'s own slot 8 (`sub_59ADE0`) writes `11`, a value its own
            // dispatcher has no case for. See [`CivilianState::Finished`].
            Self::Civilian(node) => node.stop(),
            // ⚠️ **None of the three new classes has a slot 8 at all** -- their vtables carry the
            // base `AINode` entry, and nothing in `sub_59A520`/`sub_59A660`/`sub_59C6C0` reads an
            // "off" value. So a bot, a bus or an alarmist that leaves the side is simply not ticked
            // again (`side_bodies` no longer lists it); there is no state to write and inventing
            // one would give them a stop the engine does not give them.
            Self::Bot(_) | Self::Bus(_) | Self::Alarmist(_) => {}
        }
    }

    /// `sub_59CE60`, vtable slot 7 of both classes -- "is this node switched off AND idle?".
    #[must_use]
    pub fn is_stopped(self, action_busy: bool) -> bool {
        match self {
            Self::Fixed(node) => node.is_stopped(action_busy),
            Self::Assault(node) => node.is_stopped(action_busy),
            Self::Patrol(node) => node.is_stopped(action_busy),
            Self::Civilian(node) => node.is_stopped(action_busy),
            // See `stop`: no such slot on these three, so they are never "switched off".
            Self::Bot(_) | Self::Bus(_) | Self::Alarmist(_) => false,
        }
    }

    /// F1.3 (G1): `sub_5B8750(this, NULL)` — тик БЕЗ указателя `done`: пре-гейт сбрасывает
    /// фазу диспетчера в начало ([`crate::logic::activity::TurnPhase::Clear`], значение `0`)
    /// и выходит, не запуская автомат. Так движок обслуживает НЕкурсорных детей каждый кадр
    /// (`sub_5969D0`: `if (child != курсор) slot2(child, NULL)`).
    pub fn tick_null(&mut self) {
        match self {
            Self::Fixed(node) => node.tick_null(),
            Self::Assault(node) => node.tick_null(),
            Self::Patrol(node) => node.tick_null(),
            // ⚠️ Мирные и боты — no-op, и это чтение их диспетчеров, а не пробел: у
            // `CivilianNode`/`IndifferentNode`/`FixedNPCNode`/`BusNode` и трёх ботов
            // пре-гейта `sub_5B8750` в диспетчерах нет (их тики не начинаются с него),
            // и NULL-вызов им фазу не сбрасывает. Собственный сброс фазы ботов —
            // `BotNode::begin_turn`, который зовёт [`Self::begin_turn`].
            Self::Civilian(_) | Self::Bot(_) | Self::Bus(_) | Self::Alarmist(_) => {}
        }
    }
}

/// M11: a state of either class, so one log line can name both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    Fixed(State),
    Assault(AssaultState),
    /// See [`PatrolState`].
    Patrol(PatrolState),
    /// M12 (P1-12): see [`CivilianState`].
    Civilian(CivilianState),
    /// M12 (P1-14): see [`BotState`].
    Bot(BotState),
    /// M12 (P1-14): see [`BusState`].
    Bus(BusState),
    /// M12 (P1-14): `AlarmistNode` has no state field at all -- see [`super::ai_civil`].
    Alarmist,
}

/// One computer side's turn: a leaf per body, plus who has already played out.
///
/// Это [`AiSide`]'s own reading of the engine's **`CompoundNode`**
/// (`sub_596870`) — список детей `this+1`, курсор `this+2`, накопитель веса `this+12`.
/// Каждую сторону обходит ровно ОДИН курсорный ребёнок; остальные обслуживаются
/// ([`Self::service`], `sub_5969D0`). Подкоманды (`SubteamNode`) не воспроизводимы — см.
/// модульную доку; архитектура готова к рекурсивному обобщению.
#[derive(Debug, Clone, Default)]
pub struct AiSide {
    pub(super) side: i32,
    pub(super) nodes: BTreeMap<usize, Node>,
    pub(super) spent: BTreeSet<usize>,
    pub(super) frames: u32,
    /// F1.2 (G2): порядок первого появления тел — `CompoundNode`'s child list `this+1`.
    /// Порядок ВСТАВКИ (как тело впервые попал в `side_bodies`, ≙ порядок спавна), не
    /// порядок номеров: переиспользованный номер встаёт в конец списка, как новый ребёнок.
    /// Держится под [`Self::service`]: покинувшие сторону тела вычёркиваются с фиксапом
    /// курсора.
    pub(super) order: Vec<usize>,
    /// F1.2 (G2): курсор `this+2` — индекс в [`Self::order`] текущего ребёнка.
    /// `cursor == order.len()` ≙ «курсор == хвост» — ход стороны доигран
    /// (`sub_596870`: `*done = 1`). Сбрасывается в 0 в [`Self::begin_turn`].
    pub(super) cursor: usize,
    /// F1.2/F2.2 (G4): накопитель веса завершённых детей — `this+12`. Ребёнок приносит
    /// свой вес (`slot4` листа = 1.0, `sub_59AE10`) в момент, когда курсор его проходит;
    /// знаменатель полосы — [`Self::order`].len() (`sub_557040`'s quotient).
    pub(super) completed_weight: f32,
    /// M12: bodies whose fixed leaf has already chosen its firing cell THIS TURN.
    ///
    /// The engine gates the whole choose-a-cell block on `*(this+12) == 1`, its phase field, which
    /// is `1` only on the first pass of a turn: the block itself writes `2` there
    /// (`0x0059d278 mov dword ptr [edi + 0xc], 2`). The only writers that put it back to `1` are
    /// the interrupt codes `4`/`5` ("сработала реакция или увидел нового врага") -- and since
    /// KDR-113 the SIGHTING code 5 is delivered (`new_enemy_interrupts`), so this set is cleared
    /// at that delivery: a retaken turn may choose its firing cell again. Code 4 (the reaction
    /// shot, `sub_5C0030` -> `sub_5BFE50`) still has no writer in this port.
    pub(super) repositioned: BTreeSet<usize>,
    /// Кому `IndifferentNode` (`sub_59AA50`) уже отдался в этом ходу.
    /// Фаза диспетчера сбрасывается его `a2 == nullptr`-вызовом (`AiSide::begin_turn`), и
    /// `sub_5AD060` (здесь — [`AiSide::panic_gate`] с `assign`) звучит РАЗ В ХОД, не раз в кадр.
    pub(super) indifferent_gated: BTreeSet<usize>,
    /// Bodies whose walk was stopped by a SIGHTING (`OpponentViewDrv`, interrupt
    /// code 5) and whose turn has not been retaken yet. Mirrors the engine's interrupt field
    /// `+9`/`+36`: it PERSISTS until the node's own `thinkAttack` consumes it -- `AiSide::tick`
    /// delivers it on the node's first tick at the Attack state and clears it there, exactly where
    /// the handlers clear `*(this+9)` -- surviving a turn boundary the same way the engine's field
    /// does.
    ///
    /// The writer is [`AiWorld::take_walk_interrupt`]; the REACTION code 4 has no writer in this
    /// port (its subsystem does not exist), so this carries only the sighting.
    pub(super) new_enemy_interrupts: BTreeSet<usize>,
    /// F2.1 (G5): события «кончились мувпоинты» (код `7`), принятые от мира, но ещё не
    /// доставленные в машину узла — порт-эквивалент поля `+0x24` узла. Принимаются в
    /// [`Self::service`] для КАЖДОГО тела (движение могло доиграть на последнем очке, пока
    /// его владелец ждал завершения курсора), доставляются курсорному телу в кадре.
    /// Чистятся в [`Self::begin_turn`]: новый ход = очки восстановлены, устаревший «нет
    /// очков» смысла не имеет.
    pub(super) move_points_events: BTreeSet<usize>,
    /// Тела, чей выстрел этот ход уже ОТКАЗАЛ мир (`AiWorld::fire` == false при
    /// пройденном [`Sensed::aimed_at_target`]). У оригинала после доворота фабрика
    /// `sub_5B71A0` отказывает только по цене/патронам — и повторная попытка в том же ходу
    /// тем же исходом; держать кадр до бюджета сторожа — порт-изобретение. Второй отказ
    /// [`AiSide::attack_chain`] сдаёт ход ([`Act::GaveUp`]); подход после ПЕРВОГО отказа
    /// («подойдем поближе») работает как прежде. Чистится в [`Self::begin_turn`].
    pub(super) fire_refused: BTreeSet<usize>,
    /// M12 (P1-14): `PanicPlayerDetails::PanicPlayerImp` -- the gate every peaceful node opens its
    /// turn with (`sub_5AD060` / `sub_5AD010`).
    ///
    /// One object in the original, for the whole game. One per side here, which is a difference
    /// with no behavioural weight while [`AiWorld::panic_reaction_playing`] answers `false`: the
    /// singleton is assigned and released inside a single frame, so two sides can never contend for
    /// it. Said out loud because it WOULD matter the moment a reaction can span frames.
    pub(super) panic_player: PanicPlayer,
}

impl AiSide {
    #[must_use]
    pub fn new(side: i32) -> Self {
        Self {
            side,
            nodes: BTreeMap::new(),
            spent: BTreeSet::new(),
            frames: 0,
            order: Vec::new(),
            cursor: 0,
            completed_weight: 0.0,
            repositioned: BTreeSet::new(),
            indifferent_gated: BTreeSet::new(),
            new_enemy_interrupts: BTreeSet::new(),
            move_points_events: BTreeSet::new(),
            fire_refused: BTreeSet::new(),
            panic_player: PanicPlayer::new(),
        }
    }

    #[must_use]
    pub fn side(&self) -> i32 {
        self.side
    }

    /// The state one body's FIXED leaf is parked in, for a log line or a test. `None` for a body
    /// with no node at all AND for one driven by an assault node -- see
    /// [`Self::assault_state_of`].
    #[must_use]
    pub fn state_of(&self, body: usize) -> Option<State> {
        match self.nodes.get(&body) {
            Some(Node::Fixed(node)) => Some(node.state()),
            _ => None,
        }
    }

    /// M11: the state one body's ASSAULT leaf is parked in. `None` for a fixed leaf, which is what
    /// lets a test assert that a body is on the assault machine and not merely in a same-named
    /// state of the wrong one.
    #[must_use]
    pub fn assault_state_of(&self, body: usize) -> Option<AssaultState> {
        match self.nodes.get(&body) {
            Some(Node::Assault(node)) => Some(node.state()),
            _ => None,
        }
    }

    /// M11: the whole node, class included.
    #[must_use]
    pub fn node_of(&self, body: usize) -> Option<Node> {
        self.nodes.get(&body).copied()
    }

    /// **`R4a2b`: тело с этим номером УНИЧТОЖЕНО — вся память о нём стирается.**
    ///
    /// `[ДИЗ 0x51F5C2..0x51F5CD]` удаление из реестра обнуляет слот и тут же зовёт удаляющий
    /// деструктор: `mov dword [eax+edx*4], 0` / `mov eax,[ecx]; push 1; call [eax]`. То есть у
    /// оригинала сущности после этого нет вовсе, и всё, что на неё ссылалось, ссылается на
    /// покойника; у самого дерева поведения лист привязан к сущности, а не к числу.
    ///
    /// `[ДИЗ 0x516EB7..0x516ECC]` а вот номер живёт дальше: добавление отдаёт ПЕРВЫЙ СВОБОДНЫЙ
    /// слот начиная с единицы, так что освободившийся номер достаётся следующему созданному телу.
    /// Порт хранит листья в [`Self::nodes`] с ключом-номером — это порт-сторонняя раскладка, у
    /// движка её нет, — и без стирания новое тело унаследовало бы чужой лист: точку патруля,
    /// запомненного врага, ногу маршрута автобуса. А через [`Self::spent`] — ещё и «уже отходил»,
    /// то есть не сходило бы вовсе.
    ///
    /// ⚡ Достижимо КАЖДЫЙ ХОД: `_bus_turn.act` на `china_town` делает `disappear` двух автобусов и
    /// `spawnz` двух новых по `on_start_turn`.
    ///
    /// [`PanicPlayer`] отпускается той же дорогой, какой его отпускает движок
    /// (`sub_5AD010`: `sub_515A20(this)` + `this[1] = 0`), и только когда занят ИМЕННО этим телом.
    ///
    /// F1.2: тело вычёркивается и из [`Self::order`] с фиксапом курсора (`sub_596870`'s own
    /// fixup: индекс < курсора сдвигает курсор влево; == курсора — курсор остаётся на индексе
    /// и сам указывает на следующего).
    pub fn forget_body(&mut self, body: usize) {
        self.nodes.remove(&body);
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

    /// F1.2: вычеркнуть тело из списка детей с фиксапом курсора — `sub_596870`'s own
    /// bookkeeping, общий для [`Self::forget_body`] и reep'а [`Self::service`].
    pub(super) fn forget_from_order(&mut self, body: usize) {
        if let Some(index) = self.order.iter().position(|&child| child == body) {
            self.order.remove(index);
            if index < self.cursor {
                self.cursor -= 1;
            }
            // index == cursor: курсор остаётся НА индексе — после удаления он указывает на
            // следующего ребёнка, как у движка.
        }
    }

    /// `R4a2b`: номера тел, за которыми эта сторона держит лист — включая уже отходивших.
    ///
    /// Не то же, что [`Self::still_holding`]: там отходившие отфильтрованы, а унаследовать чужой
    /// лист новый жилец слота может как раз через них — «уже отходил» и есть второй из двух
    /// исходов, названных у [`Self::forget_body`].
    #[must_use]
    pub fn bodies_with_nodes(&self) -> Vec<usize> {
        self.nodes.keys().copied().collect()
    }

    /// F1.2: порядок детей дерева — [`Self::order`] как он есть. Порядок ВСТАВКИ (первого
    /// появления), не порядок номеров; шов для красной пробы
    /// `the_child_list_order_is_insertion_order_not_body_number`.
    #[must_use]
    pub fn child_order(&self) -> &[usize] {
        &self.order
    }

    /// F1.2: курсор — индекс текущего ребёнка в [`Self::child_order`]; `== len` — ход доигран.
    #[must_use]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// F2.2 (G4): накопленный вес завершённых детей — `this+12`, числитель полосы прогресса
    /// вместе с долей курсорного ребёнка.
    #[must_use]
    pub fn completed_weight(&self) -> f32 {
        self.completed_weight
    }

    /// The bodies still holding the turn, with the state each is parked in -- what the frame
    /// budget's "this is a bug" line needs in order to name names.
    ///
    /// F1.2: «кто держит ход» — курсорная истина (`order[cursor..]`), не фильтр по `spent`:
    /// истина у движка одна — курсор; `spent` — производный кэш.
    #[must_use]
    pub fn still_holding(&self) -> Vec<(usize, Option<NodeState>)> {
        self.order[self.cursor.min(self.order.len())..]
            .iter()
            .map(|body| (*body, self.nodes.get(body).map(|node| node.state())))
            .collect()
    }

    #[must_use]
    pub fn spent_count(&self) -> usize {
        self.spent.len()
    }

    /// A fresh turn: nobody has played out and the frame budget starts over.
    ///
    /// The NODES are kept. A leaf's state is what the body remembers between turns -- in the
    /// original it is a field of a tree that outlives the turn, not something rebuilt per turn.
    ///
    /// F1.2: курсор — на начало списка детей, накопитель веса — в ноль (`this+2 = 0`,
    /// `this+12 = 0`). ⚠️ Механизм сброса курсора у движка НЕ найден (вероятно, observer
    /// `{side, 0}` — событие «ход стороны начался», на которое подписан корень); порт
    /// сбрасывает его здесь, в [`SidePlayer::begin_turn`] — записано в
    pub fn begin_turn(&mut self) {
        self.spent.clear();
        self.frames = 0;
        self.cursor = 0;
        self.completed_weight = 0.0;
        // The engine's phase field is `1` at the top of a turn, which is what re-opens the
        // choose-a-firing-cell block -- see `AiSide::repositioned`.
        self.repositioned.clear();
        // M12 (P1-14): the bot dispatchers' own `a2 == nullptr` call, which is the ONLY writer of
        // phase `0` and therefore the only thing that re-opens their panic gate -- see
        // `super::ai_bot::BotNode::begin_turn`. Without it `sub_5AD060` would run once in a bot's
        // whole life, because the dispatcher's tail writes `1` and not `0`.
        for node in self.nodes.values_mut() {
            if let Node::Bot(bot) = node {
                bot.begin_turn();
            }
        }
        // Тот же вызов у `IndifferentNode` (`sub_59AA50`) -- см.
        // [`Self::indifferent_gated`].
        self.indifferent_gated.clear();
        // F2.1: непоставленные события «нет очков» сгорают на границе хода — очки
        // восстановлены, доставлять некуда (см. доку поля).
        self.move_points_events.clear();
        // Отказ выстрела — пер-ходное состояние, новый ход пробует снова.
        self.fire_refused.clear();
    }

    /// F2.2 (G4): `sub_557040`'s quotient — `this+12` (накопитель завершённых детей) плюс доля
    /// курсорного ребёнка, делённые на вес корня. У листа вес = 1.0 (`sub_59AE10`), доля
    /// бинарная; курсорное тело, уже отмеченное «отходившим», весит полный 1.0, даже если его
    /// завершение ещё держит играющая активность. Знаменатель — [`Self::order`].len(): reep
    /// вычёркивает ребёнка и из знаменателя («остановленный ребёнок исчезает из slot4»).
    /// ⚠️ При будущем `SubteamNode` знаменатель = СУММА весов детей (`sub_596930`), не их
    /// число — слот под это готов.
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
