//! Узел «лист» (`LeafNode`): неподвижная охрана, его состояния и тик.

use super::*;

/// The six named states plus the two the dispatcher handles without a handler of their own.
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
    /// The dispatcher's own case `7` -- `thinkMedkitTake`.
    ///
    /// ⚠️ This RENAMES the port's earlier `PursueLastSeen`, and the rename is a recon result, not a
    /// cosmetic pass. The case has no printed state name, and the port had guessed "pursue the last
    /// seen enemy" for it. Reading the case's handler (`sub_5B8230`, shared with the assault class)
    /// against its own log strings says otherwise:
    ///
    /// ```text
    /// 0x697CFC  'thinkMedkitTake: мы подошли к аптечке - возьмем, если сможем'
    /// 0x697D3C  'thinkMedkitTake: не хватило мувпоинтов'
    /// ```
    ///
    /// The pair `this+64/+68` it walks to is the cell of an ITEM (a medkit), fed by `thinkBase`'s
    /// `sub_5B8840(this+64)` arm, and on arrival the helper calls `sub_5B64B0` -- "take it" -- and
    /// sends the node to state `3` (Return2Base). Nothing in the fixed class remembers an enemy's
    /// position; the chase is the ASSAULT class's `+72/+76` (`AssaultState::Pursuit`), which this
    /// port already carries separately.
    KitTake,
    /// State `6` -- "this node is switched off", written from OUTSIDE the machine by vtable slot 8.
    ///
    /// PROVED BY DATA + DISASSEMBLER, and it is the SAME pair of slots for both classes
    /// (`vtables.tsv`: `FixedEnemyNode 0x695BA0` slot 8 and `AssaultEnemyNode 0x69688C` slot 8 both
    /// hold `0x5A4B90`; slot 7 is `0x59CE60` for both):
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
    /// `FixedEnemyNode`'s dispatcher has no handler for `6`, so the value falls into its default arm
    /// ("leave the loop, `keep` unchanged") and the node simply stops thinking -- which is the whole
    /// point. `AssaultEnemyNode` has a real table slot for it whose body is `xor al, al; ret 4`, i.e.
    /// the same nothing. See [`AssaultState::Stopped`] and [`LeafNode::stop`].
    ///
    /// ⚠️ This CORRECTS `docs/audit/recon-assault-node.md` §1, which read state `6` as an
    /// unreachable stub; the second pass found the
    /// two vtable slots and refuted it.
    Stopped,
}

impl State {
    /// The name the original prints for this state. [`State::KitTake`] has no dispatcher-level
    /// name, but its handler's own log strings print `thinkMedkitTake` -- see the variant.
    #[must_use]
    pub const fn printed_name(self) -> Option<&'static str> {
        match self {
            Self::Base => Some("thinkBase"),
            Self::LookRound => Some("thinkLookRound"),
            Self::Attack => Some("thinkAttack"),
            Self::Return2Base => Some("thinkReturn2Base"),
            Self::WeaponSearch => Some("thinkWeaponSearch"),
            Self::WeaponTake => Some("thinkWeaponTake"),
            // The case itself is nameless in the engine; the handler's own log strings
            // name it `thinkMedkitTake` (see the variant's doc).
            Self::KitTake => Some("thinkMedkitTake"),
            Self::Stopped => None,
        }
    }
}

/// One leaf of the behaviour tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeafNode {
    pub(super) state: State,
    pub(super) phase: TurnPhase,
    pub(super) retries: u32,
    pub(super) look_step: u32,
    pub(super) patrol_target: Option<usize>,
    /// The ignore list -- `FixedEnemyNode`'s set at `+88` (`this+22` dword). `thinkAttack`
    /// puts a target it has no line of fire to into it (`sub_576700`, interrupt code `1`), decides
    /// against the difference (`sub_5B7F10`), and clears it the moment a fresh turn retakes the
    /// attack (`phase == 1`) or a reaction fires (codes `4`/`5`). A fixed-size array, not a
    /// `Vec`, because the node is [`Copy`] (the engine copies nodes around by value too -- the
    /// save stream writes them whole).
    pub(super) ignored_targets: [usize; IGNORED_TARGETS_CAP],
    pub(super) ignored_len: usize,
    /// The item cell `thinkMedkitTake` walks to -- `+64/+68`, written by `thinkBase`'s
    /// `sub_5B8840` arm on its way to state `7`.
    pub(super) kit_target: Option<usize>,
    /// Одноразовый запрос «встать» (`sub_5B6D80`) из да-ветки `sub_5B60F0` —
    /// [`Self::tick_attack`] ставит его, `crate::logic::ai_turn::AiSide::attack_chain` снимает и
    /// зовёт мир. Не поле оригинала: у движка встать — вызов внутри обработчика, у порта мир
    /// вызывается из `act`, поэтому сигнал едет на узле один кадр.
    pub(super) owe_stand_up: bool,
    /// хвост: одноразовый запрос «сесть» (`sub_5B6D30`) из не-да ветки
    /// `sub_5B60F0` в [`Self::tick_attack`] — игнор-набор исчерпан, боец не сидит: сесть и
    /// сдать ход (`phase = 3`). Тот же порт-механизм, что и [`Self::owe_stand_up`].
    pub(super) owe_sit_down: bool,
}

impl Default for LeafNode {
    fn default() -> Self {
        Self::new()
    }
}

impl LeafNode {
    /// A node parked in [`State::Base`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Base,
            phase: TurnPhase::Clear,
            retries: 0,
            look_step: 0,
            // `sub_59F2A0`, the `PatrolEnemyNode` constructor, zeroes `+80/+84` -- the patrol point
            // starts as the cell `(0, 0)`, NOT as the body's own position. Behaviourally that is
            // "a point the body is not standing on and almost certainly cannot reach", which is
            // this `None`: the first pass resets it to where the body stands, and the draw happens
            // on the pass after that.
            patrol_target: None,
            // The engine's set starts empty (the ctor zeroes the node before `thinkBase`
            // ever runs).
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

    /// The patrol point this node is walking to -- the original's `+80/+84`, which **survives
    /// across turns**: a body walks to the same point for as many turns as it takes and only draws
    /// a new one once it arrives (recon note `0x5A13D0`).
    #[must_use]
    pub fn patrol_target(&self) -> Option<usize> {
        self.patrol_target
    }

    /// Store the patrol point. `None` is the original's "the route came back empty, put the point
    /// back where the body stands" -- the next pass then draws a fresh one.
    pub fn set_patrol_target(&mut self, target: Option<usize>) {
        self.patrol_target = target;
    }

    /// The ignore list -- the original's set at `+88`. Read by the caller to focus the
    /// node on a target the list does not name, and written by [`Self::push_ignored`].
    #[must_use]
    pub fn ignored_targets(&self) -> &[usize] {
        &self.ignored_targets[..self.ignored_len]
    }

    /// Put a target into the ignore list -- `thinkAttack`'s interrupt-`1` branch
    /// (`sub_576700`, "нет линии огня - добавляем врага в список игнорирования"). A set in the
    /// engine: re-adding is a no-op.
    pub fn push_ignored(&mut self, target: usize) {
        let live = &self.ignored_targets[..self.ignored_len];
        if !live.contains(&target) && self.ignored_len < IGNORED_TARGETS_CAP {
            self.ignored_targets[self.ignored_len] = target;
            self.ignored_len += 1;
        }
    }

    /// Clear the ignore list -- `sub_473D30(this+22)`, which `thinkAttack` runs when the
    /// turn is retaken (`phase == 1`) and on interrupt codes `4`/`5`.
    pub fn clear_ignored(&mut self) {
        self.ignored_len = 0;
    }

    /// The item cell [`State::KitTake`] walks to -- `+64/+68`.
    #[must_use]
    pub fn kit_target(&self) -> Option<usize> {
        self.kit_target
    }

    /// Снять одноразовый запрос «встать», если он стоит. `Some(())` — кадр обязан
    /// вызвать `AiWorld::stand_up` (`sub_5B6D80`) и отчитаться [`Act`](super::ai_turn::Act).
    pub fn take_stand_up_request(&mut self) -> Option<()> {
        self.owe_stand_up.then_some(())
    }

    /// хвост: снять одноразовый запрос «сесть», если он стоит. `Some(())` — кадр
    /// обязан вызвать `AiWorld::sit_down` (`sub_5B6D30`); результат мир игнорирует — у
    /// движка его тоже никто не читает (отказ по MP ход уже не спасает).
    pub fn take_sit_down_request(&mut self) -> Option<()> {
        self.owe_sit_down.then_some(())
    }

    /// Store the item cell, or forget it (`None`) once it is reached or lost.
    pub fn set_kit_target(&mut self, cell: Option<usize>) {
        self.kit_target = cell;
    }

    /// Place the node in a given state, resetting the counters the entry rules reset. For tests and
    /// for a caller restoring a saved node.
    pub fn set_state(&mut self, state: State) {
        self.enter(state);
    }

    /// `sub_5A4B90` -- vtable slot 8, "switch this node off": `state = 6`, then ask slot 7.
    ///
    /// PROVED BY DATA (`vtables.tsv`: slot 8 of `FixedEnemyNode 0x695BA0` and of
    /// `AssaultEnemyNode 0x69688C` is the same `0x5A4B90`) and by the fourteen-byte body quoted on
    /// [`State::Stopped`]. It is written from OUTSIDE the machine -- no handler of either class
    /// writes `6` -- so this is a method and not a transition.
    pub fn stop(&mut self) {
        self.state = State::Stopped;
    }

    /// `sub_59CE60` -- vtable slot 7, "is this node switched off?": `state == 6 && *(this+4) == 0`.
    ///
    /// The second term is the node's CURRENT ACTIVITY slot, which lives outside this struct in this
    /// port ([`super::ai_turn::Sensed::previous_action_busy`] is its sense), so the caller passes it
    /// in rather than this pretending to know it.
    #[must_use]
    pub fn is_stopped(&self, action_busy: bool) -> bool {
        self.state == State::Stopped && !action_busy
    }

    /// `sub_5B8750(this, NULL)` — тик БЕЗ указателя `done`:
    /// пре-гейт пишет в фазу начало ([`TurnPhase::Clear`], `0`) и выходит, автомат не
    /// запускается. Так `sub_5969D0` обслуживает НЕкурсорных детей каждый кадр.
    pub fn tick_null(&mut self) {
        self.phase = TurnPhase::Clear;
    }

    /// M12: which comparator a STATIONARY leaf picks its firing cell with -- `sub_59D950`
    /// (`FixedEnemyNode::thinkBase`), and **it is not the class, it is the branch**.
    ///
    /// PROVED BY DATA (the engine's own log lines, printed one instruction before each branch's
    /// comparator constructor) + PSEUDOCODE for the branching:
    ///
    /// | branch | printed | constructor | kind |
    /// |---|---|---|---|
    /// | `sub_5B4950(me, &set) != 0` -- MY OWN visible-enemy set is not empty | `\|F\|thinkBase: я увидел врага!` (`0x695C0C`) | `sub_5B30D0` | [`HexComparatorKind::Assault`] |
    /// | otherwise, the GROUP's reported set (`sub_5B4AC0`) yields one | `\|F\|thinkBase: моя команда засекла врага!` (`0x695C2C`) | `sub_5B30F0` | [`HexComparatorKind::Fixed`] |
    ///
    /// So a guard who spots you HIMSELF walks up to the assault stand-off ring, and a guard acting
    /// on a radio call barely leaves his post. This is the only place in the corpus where one node
    /// swaps its comparator at runtime, and it is the reason a "fixed" body in the original
    /// sometimes charges -- `docs/audit/recon-hex-comparators.md` §8, which closed the question its
    /// own first pass left open.
    ///
    /// **(N3): the `Fixed` branch is reachable.** The group's answer is `sub_5B4AC0`
    /// (`level::scene::GameScene::group_visible_hostiles`), asked in `thinkBase`'s own branch
    /// order -- only when the body's own vision found nothing -- and its first number then FEEDS
    /// the body a target (`Sensed::group_spotted_enemy`, `GameScene::sense`). ⚠️ Which member of
    /// the set the engine hands the body was not read; the port hands the FIRST (the set's own
    /// ascending order). Recorded in `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
    #[must_use]
    pub const fn comparator_kind(saw_enemy_himself: bool) -> HexComparatorKind {
        if saw_enemy_himself {
            HexComparatorKind::Assault
        } else {
            HexComparatorKind::Fixed
        }
    }

    /// Move to `state` and reset whichever counter that entry invalidates.
    ///
    /// `retries` belongs to `Base` and `look_step` to `LookRound`, so each is cleared whenever its
    /// own state is left or re-entered. Leaving `LookRound` for `Base` clears BOTH -- the sweep is
    /// over and the base's own retry budget starts fresh.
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
        // A tech node has no weapon-search state to go to -- see [`Inputs::tech`]. An unarmed
        // vehicle (`armored_vechicle`, whose whole weapon block is zeroes) simply carries on with
        // whatever its behaviour is, exactly as its own class would.
        if !inputs.has_usable_weapon && !inputs.tech {
            self.enter(State::WeaponSearch);
            false
        } else if inputs.target_found {
            // A fresh attack retakes the turn (`phase == 1` in the engine), and the retake
            // runs `sub_473D30(this+22)` -- the ignore list does not survive into a new engagement.
            self.clear_ignored();
            self.enter(State::Attack);
            false
        } else if inputs.kit_site.is_some() {
            // `sub_5B8840(this+64)` -- an item cell is parked on the node and the node
            // goes to state `7` (`thinkMedkitTake`). The earlier reading sent an empty-armed guard
            // to "PursueLastSeen" here; the handler's own strings name a medkit.
            self.kit_target = inputs.kit_site;
            self.enter(State::KitTake);
            self.phase = TurnPhase::Working;
            false
        } else if inputs.patrols {
            // `PatrolEnemyNode`'s state `0` is `thinkPatrol`, which WALKS. It has no look-round
            // state to fall into and no idle counter -- see [`Inputs::patrols`]. The caller drives
            // the walk itself (`AiSide::patrol_step`), so the node just holds the turn open for it.
            self.phase = TurnPhase::Working;
            false
        } else {
            // `if ( (int)++*(_DWORD *)(this + 56) >= 3 )` -- the original increments FIRST and
            // compares the NEW value, so a body stands still for exactly TWO turns and sweeps on
            // the THIRD. Comparing before the increment (which this did until the recon note on
            // `0x59D950` read the branch) cost one extra idle turn per sweep.
            //
            // The event-`6` handler (`sub_59CDC0`) writes `2` straight into this counter
            // when a shot lands on the body or within 5.0 of it, so the very next idle pass reads
            // `++2 >= 3` and sweeps AT ONCE instead of after its two quiet turns.
            if inputs.shot_fired_nearby {
                self.retries = RETRY_LIMIT - 1;
            }
            self.retries += 1;
            if self.retries >= RETRY_LIMIT {
                // "пора оборачиваться": `+12 = 2`, `+40 = 1`, `+56 = 0` -- the turn goes ON, the
                // sweep's first leg is queued as an activity. `enter` clears the counter.
                self.enter(State::LookRound);
                self.phase = TurnPhase::Working;
            } else {
                // "еще не время обернуться": `+12 = 3` and nothing else. The body does NOTHING.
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

    /// `thinkAttack` -- rewritten for M8.1 against the body of `sub_59CEB0`, read in full.
    ///
    /// ⚠️ **This corrects the previous revision, which sent every interrupt to `Return2Base`.** The
    /// engine's own `switch` over the interrupt field does three DIFFERENT things, and none of them
    /// is a state change:
    ///
    /// | code | printed line | what it does |
    /// |---|---|---|
    /// | `7` | "закончились мувпоинты" | clears the code, `phase = 3`. **State stays `Attack`.** |
    /// | `4`/`5` | "сработала реакция или увидел нового врага" | clears the code AND the ignore list, `phase = 1` -- the turn is retaken from the top |
    /// | `1` | "нет линии огня - добавляем врага в список игнорирования" | puts the target in the ignore list and re-decides; the only branch that returns non-zero |
    ///
    /// `Return2Base` is reached by ONE path only -- "врагов нет - на базу", i.e. no target at all.
    ///
    /// # the ignore list makes code `1` live
    ///
    /// The branch used to be reported unreachable "because this port has no ignore list". The list
    /// is a field of the NODE ([`Self::ignored_targets`], the engine's set at `+88`), so it belongs
    /// here and not to the world. The engine's own arithmetic, carried literally:
    ///
    /// * the current target goes into the list (`sub_576700`);
    /// * the difference "visible minus ignored" (`sub_5B7F10`) is re-asked -- a non-empty answer
    ///   means another target exists, `phase = 2`, and the handler returns `1` (the dispatcher
    ///   re-runs it in the SAME frame); this port moves that re-focus to the next frame, which is
    ///   already its own "one action per frame" convention (see [`Inputs::next_target`]);
    /// * an empty answer falls to `sub_5B60F0`.
    ///   Аудит §2.1: тот помощник
    ///   спрашивает НЕ «остались ли MP», а «ЧЕЛОВЕК ЛИ И СИДИТ ЛИ» (`GraphHuman+48 == 1`):
    ///   сидит → встать (`sub_5B6D80`), очистить ignore и повторить попытку (`phase = 2`); не
    ///   сидит → ветка завершения (`phase = 3`), со своей установкой стойки у движка (не
    ///   воспроизведено — тела функций `5B6D80`/`5B6D30` в корпусе не читаны, см. доку
    ///   [`AssaultNode::tick_attack`] про ту же пару). Само вставание — действие кадра, его
    ///   выполняет мир через `AiSide::attack_chain` ([`Self::owe_stand_up`]).
    ///   Прежняя подстановка `can_act` меняла поведение при одинаковом запасе MP — именно её
    ///   аудит и снял.
    pub(super) fn tick_attack(&mut self, inputs: &Inputs) -> bool {
        // As in `tick_base`: a tech node has nowhere to go looking. See [`Inputs::tech`].
        if !inputs.has_usable_weapon && !inputs.tech {
            self.enter(State::WeaponSearch);
            return false;
        }
        if !inputs.target_found {
            // "врагов нет - на базу".
            self.enter(State::Return2Base);
            return false;
        }
        match inputs.interrupt {
            Interrupt::OutOfMovePoints => {
                // The turn is over where it stands; the node is still attacking next turn.
                self.phase = TurnPhase::Spent;
                false
            }
            Interrupt::Reaction | Interrupt::NewEnemy => {
                // "сработала реакция или увидел нового врага": `sub_473D30(this+22)` FIRST, then
                // `phase = 1` -- the retake sees the FULL set again. with the list on the
                // node this is now an observable clear, not the no-op it used to be.
                self.clear_ignored();
                self.phase = TurnPhase::Started;
                false
            }
            Interrupt::NoLineOfFire => {
                // "нет линии огня - добавляем врага в список игнорирования". The push itself
                // happens in `AiSide::attack_chain`, which is the only place that knows the
                // target's ENTITY NUMBER (the engine pushes the entity, `sub_576700(&list,
                // &target)`; this port's list is keyed the same way).
                if inputs.next_target.is_some() {
                    // Another target survives the list: `phase = 2`, return `1` -- the dispatcher
                    // re-runs `thinkAttack`, which now decides on the difference set. The port's
                    // re-focus lands on the next frame (see `Inputs::next_target`).
                    self.phase = TurnPhase::Working;
                } else if inputs.is_sitting {
                    // `sub_5B60F0` ответил «человек и сидит» — встать (`sub_5B6D80`),
                    // очистить ignore и повторить попытку (`phase = 2`). Вставание делает мир
                    // одним действием кадра (`AiWorld::stand_up`), поэтому узел лишь ставит
                    // одноразовый запрос; встав, тело на следующем кадре перерешает с полным
                    // набором — у стоящего линия огня может открыться.
                    self.clear_ignored();
                    self.owe_stand_up = true;
                    self.phase = TurnPhase::Working;
                } else {
                    // Не сидит — ветка завершения `sub_59CEB0`: сесть (`sub_5B6D30`) и
                    // `phase = 3`. Список при выходе НЕ чистится: чистит его только да-ветка
                    // (и ретейк `phase == 1` / коды `4`/`5`).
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
        // У техники state 2 — `sub_5A8910`, возврат НАПРАВЛЕНИЯ: тело не
        // ходит, «дошёл» означает «снова смотрит на исходный курс» (разница < 6°). Маршрута
        // домой у неё тоже нет — вопрос route_available пропускáется целиком.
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
            // The site is known but no route reaches it -- the recovered handler asks for a retry
            // here rather than idling, and an earlier revision of this port dropped that branch.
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

    /// One frame -- the dispatcher of the module doc.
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
                // `sub_5B8230`, shared with the assault class. Its `return 1` keeps the
                // dispatcher's frame (the walk plays); its `return 0` says "arrived and taken", and
                // the DISPATCHER is what writes the next state -- state `3` for the fixed class
                // (Return2Base). `sub_machine_finished` is that "arrived and taken".
                State::KitTake => {
                    if inputs.sub_machine_finished {
                        self.enter(State::Return2Base);
                    }
                    break;
                }
                // The dispatcher's DEFAULT arm: `sub_59CCE0` has no `case 6`, so the value leaves
                // the loop with `keep` untouched and the node thinks no further. See
                // [`State::Stopped`].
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
