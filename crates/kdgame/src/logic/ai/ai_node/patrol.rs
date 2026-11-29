//! Узел патруля (`PatrolNode`): состояния, лечение и тик.

use super::*;

// PatrolEnemyNode: ТРЕТИЙ класс, прочитан целиком из кэша.

/// Семь состояний `PatrolEnemyNode` плюс собственное [`PatrolState::Stopped`] порта.
///
/// Диспетчер `sub_59F910` (vtable `0x6960B8`, слот 2) — тот же цикл `while (handler())`; метки case
/// — строки `|P|`:
///
/// ```text
/// 0 sub_5A13D0 thinkPatrol   1 sub_5A00D0 thinkAttack    2 sub_5A2B60 thinkWeaponSearch
/// 3 sub_5A2330 thinkThingTake 4 sub_5A30A0 thinkWeaponTake 5 sub_5A0BB0 thinkCure
/// 6 sub_5A1E80 thinkPursuit
/// ```
///
/// НЕ «Fixed с флагом»: нет `thinkLookRound` (и idle-счётчика), нет `thinkReturn2Base` (домой
/// ходить некуда), зато есть лечение союзника, сбор вещей и погоня.
///
/// Тот же узел ведёт и `patroltech` ([`Inputs::tech`]): `PatrolTechEnemyNode` (vtable `0x69709C`) —
/// три состояния `0` `sub_5A9A70` `thinkPatrol`, `1` `sub_5A9000` `thinkAttack`, `2` `sub_5AA330`
/// `thinkPursuit` {ПСК; строки `|PT|`}, ветки которых — подмножество человеческих в том же порядке:
/// без гейта оружия наверху `thinkPatrol`, без лечения, сбора и поиска оружия; безоружная машина в
/// `thinkAttack` уходит в погоню («нет оружия - будем преследовать», `0x697220`). Номера состояний
/// у класса свои (погоня — `2`), у порта — те же [`PatrolState::Patrol`]/[`PatrolState::Attack`]/
/// [`PatrolState::Pursuit`]. Слоты стопа СВОИ: vtable
/// `0x6960B8` slot 8 = `sub_59FAC0` (`*(this+10) = 7`), slot 7 = `sub_59FB00` (`state == 7 &&
/// activity == 0`); `7`, а не `6`: `6` занята `thinkPursuit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatrolState {
    /// `0` `sub_5A13D0`: `thinkPatrol`.
    Patrol,
    /// `1` `sub_5A00D0`: `thinkAttack`.
    Attack,
    /// `2` `sub_5A2B60`: `thinkWeaponSearch` (бег `0x3A7`, «дошел — выбирает новую»).
    WeaponSearch,
    /// `3` `sub_5A2330`: `thinkThingTake`: точка сбора, три подбора + нормализация стволов.
    ThingTake,
    /// `4` `sub_5A30A0`: `thinkWeaponTake` (`sub_5B8460` + `PatrolWeaponComparator`).
    WeaponTake,
    /// `5` `sub_5A0BB0`: `thinkCure`: лечение раненого союзника.
    Cure,
    /// `6` `sub_5A1E80`: `thinkPursuit`.
    Pursuit,
    /// `7`: «узел выключен» (`sub_59FAC0`/`sub_59FB00`, vtable `0x6960B8`, слоты 8/7).
    Stopped,
}

/// Дистанция «пациент в досягаемости лечения»: порог `sub_5B59FAD0` в `sub_5A0BB0` (`> 1.5` — подход, иначе `sub_5B4490(healer, patient)`).
pub const CURE_REACH: f32 = 1.5;

/// Тело `PatrolEnemyNode`: третий класс дерева, строка `ai.txt` `patrol`.
///
/// Поля, сверенные по телам `sub_5A13D0`/`sub_5A2330`/`sub_5A0BB0`/`sub_5A1E80`:
///
/// | поле | оригинал | роль |
/// |---|---|---|
/// | [`Self::patrol_target`] | `+80/+84` | ОДНА пара на всё: точка патруля, сбора, подхода «подойдем поближе», погони |
/// | `Self::last_enemy_seen` | `+92/+96` | где видели врага в последний раз |
/// | [`Self::patient`] | `+56` | кого лечим ([`PatrolState::Cure`]) |
/// | `ignored_targets` | `+100` | ignore-набор `thinkAttack` (`sub_576700(this+25)`, `sub_5B7F10`) |
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatrolNode {
    pub(super) state: PatrolState,
    pub(super) phase: TurnPhase,
    pub(super) patrol_target: Option<usize>,
    pub(super) last_enemy_seen: Option<usize>,
    // {ВЫВ YOLO} Для показа доворота: чей это след. Не участвует в решениях патруля.
    last_enemy_body: Option<usize>,
    pub(super) patient: Option<usize>,
    pub(super) last_trigger: Option<PursuitTrigger>,
    /// Триггер, по которому узел ВОШЁЛ в погоню в этом тике и чью клетку ещё не забрали (consume-проводка тика, [`Self::take_entered_trigger`]).
    pub(super) trigger_pending: bool,
    pub(super) ignored_targets: [usize; IGNORED_TARGETS_CAP],
    pub(super) ignored_len: usize,
}

impl Default for PatrolNode {
    fn default() -> Self {
        Self::new()
    }
}

impl PatrolNode {
    /// Узел в [`PatrolState::Patrol`]. `sub_59F2A0` (ctor) обнуляет `+80/+84`: точка начинается «не здесь», как у [`LeafNode::new`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: PatrolState::Patrol,
            phase: TurnPhase::Clear,
            patrol_target: None,
            last_enemy_seen: None,
            last_enemy_body: None,
            patient: None,
            last_trigger: None,
            trigger_pending: false,
            ignored_targets: [0; IGNORED_TARGETS_CAP],
            ignored_len: 0,
        }
    }

    #[must_use]
    pub fn state(&self) -> PatrolState {
        self.state
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn phase(&self) -> TurnPhase {
        self.phase
    }

    /// Где врага видели в последний раз (`+92/+96`).
    #[must_use]
    pub fn last_enemy_seen(&self) -> Option<usize> {
        self.last_enemy_seen
    }

    pub(crate) fn last_enemy_body(&self) -> Option<usize> {
        self.last_enemy_body
    }

    pub(crate) fn set_last_enemy_body(&mut self, body: Option<usize>) {
        self.last_enemy_body = body;
    }

    /// Точка `+80/+84`: она же точка патруля, точка сбора и клетка погони (док типа).
    #[must_use]
    pub fn patrol_target(&self) -> Option<usize> {
        self.patrol_target
    }

    pub fn set_patrol_target(&mut self, target: Option<usize>) {
        self.patrol_target = target;
    }

    /// Пациент `+56`: кто лечится руками этого тела.
    #[must_use]
    pub fn patient(&self) -> Option<usize> {
        self.patient
    }

    pub fn set_patient(&mut self, patient: Option<usize>) {
        self.patient = patient;
    }

    /// Кого последним взяли в триггер погони: для consume-проводки и тестов.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn last_trigger(&self) -> Option<PursuitTrigger> {
        self.last_trigger
    }

    /// Поставить узел в данное состояние: для тестов и восстановления сохранённого узла.
    pub fn set_state(&mut self, state: PatrolState) {
        self.state = state;
    }

    /// `sub_59FAC0`: vtable slot 8 этого класса, `*(this+10) = 7`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn stop(&mut self) {
        self.state = PatrolState::Stopped;
    }

    /// `sub_59FB00`: vtable slot 7, `state == 7 && activity == 0`.
    #[must_use]
    pub fn is_stopped(&self, action_busy: bool) -> bool {
        self.state == PatrolState::Stopped && !action_busy
    }

    /// `sub_5B8750(this, NULL)`: тик БЕЗ указателя `done`: пре-проверка пишет в фазу начало ([`TurnPhase::Clear`], `0`) и выходит, автомат не запускается. Так `sub_5969D0` обслуживает НЕкурсорных детей каждый кадр.
    pub fn tick_null(&mut self) {
        self.phase = TurnPhase::Clear;
    }

    #[must_use]
    pub fn ignored_targets(&self) -> &[usize] {
        &self.ignored_targets[..self.ignored_len]
    }

    /// `sub_576700(this+25)`: push в набор; повтор — no-op, как у `std::set`.
    pub fn push_ignored(&mut self, target: usize) {
        let live = &self.ignored_targets[..self.ignored_len];
        if !live.contains(&target) && self.ignored_len < IGNORED_TARGETS_CAP {
            self.ignored_targets[self.ignored_len] = target;
            self.ignored_len += 1;
        }
    }

    /// `sub_473D30(this+25)`: чистка на кодах `4`/`5` и ретейке.
    pub fn clear_ignored(&mut self) {
        self.ignored_len = 0;
    }

    /// Триггеры погони в порядке тела `thinkPatrol`: «в меня стреляли» (`+76`), затем «мне сообщили» (`+44`). Хвосты пишут `state = 6` и точку в диске вокруг клетки триггера; у порта клетку пишет consume-проводка тика (радиус ноль, как у штурмовика).
    pub(super) fn pursuit_trigger(&mut self, inputs: &Inputs) -> Option<PursuitTrigger> {
        if inputs.shot_at {
            Some(PursuitTrigger::ShotAt)
        } else if inputs.enemy_reported {
            Some(PursuitTrigger::Reported)
        } else {
            None
        }
    }

    /// Триггер погони, по которому узел вошёл в неё с прошлого вызова, — один раз. Отдельно от [`Self::last_trigger`]: вход в погоню без триггера («враг скрылся», `thinkAttack`) клетку триггера не забирает, а вход по триггеру из самой погони (на точке погони — сдача в `thinkPatrol`, тот же тик) — забирает.
    pub fn take_entered_trigger(&mut self) -> Option<PursuitTrigger> {
        if std::mem::take(&mut self.trigger_pending) {
            self.last_trigger
        } else {
            None
        }
    }

    pub(super) fn enter_pursuit(&mut self, trigger: PursuitTrigger) {
        self.last_trigger = Some(trigger);
        self.trigger_pending = true;
        self.state = PatrolState::Pursuit;
        self.phase = TurnPhase::Working;
    }

    /// `sub_5A13D0` (`thinkPatrol`), ветки в порядке тела:
    ///
    /// 1. `sub_5B7900 == 0 && sub_5B77E0(PatrolWC) == 0`: «надо искать пушку!» -> 2 (та же двойная проверка
    ///    `sub_5B7900`/`sub_5B77E0`, что наверху `thinkAttack`);
    /// 2. `sub_5B4950`+`sub_5B5240`: «я увидел врага!», рассылка 22.0, -> 1 (`sub_59FD00` на том же
    ///    проходе; у порта выбор клетки первого прохода `attack_chain`);
    /// 3. 3/4: триггеры -> 6 (точку ставит consume-проводка); 5: «нужно лечить» -> 5
    ///    ([`Inputs::wounded_ally`]);
    /// 4. `sub_5B85B0`: самолечение (тик ДО машины); `sub_5B57C0(…, 35)`: «увидел
    ///    оружие/патроны/аптечку» -> 3;
    /// 5. «дошел — новая точка»/«не хватило мувпоинтов»/«идем в заданную точку»: ходьбу делает
    ///    `AiSide::patrol_step`.
    pub(super) fn tick_patrol(&mut self, inputs: &Inputs) -> bool {
        // `|PT|thinkPatrol` (`sub_5A9A70`) начинается сразу с «я увидела врага!»: гейта оружия у техники нет.
        if !inputs.tech && !inputs.has_usable_weapon && !inputs.has_grenade {
            self.state = PatrolState::WeaponSearch;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.target_found {
            if let Some(hex) = inputs.target_hex {
                self.last_enemy_seen = Some(hex);
            }
            self.state = PatrolState::Attack;
            self.phase = TurnPhase::Working;
            return false;
        }
        if let Some(trigger) = self.pursuit_trigger(inputs) {
            self.enter_pursuit(trigger);
            return false;
        }
        // Лечения и сбора у `|PT|thinkPatrol` нет: после триггеров сразу нога патруля.
        if !inputs.tech && inputs.wounded_ally.is_some() && inputs.has_medikit {
            self.patient = inputs.wounded_ally;
            self.state = PatrolState::Cure;
            self.phase = TurnPhase::Working;
            return false;
        }
        if let Some(site) = inputs.item_site.filter(|_| !inputs.tech) {
            self.patrol_target = Some(site);
            self.state = PatrolState::ThingTake;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            // «не хватило мувпоинтов»: `+36 = 0`, фаза 3.
            self.phase = TurnPhase::Spent;
            return false;
        }
        // «идем в заданную точку» (или «выбирает новую»): ногу делает act.
        self.phase = TurnPhase::Working;
        false
    }

    /// `sub_5A00D0` (`thinkAttack`): отличия от фиксированного листа:
    ///
    /// * проверка оружия та же двойная (`5B7900`/`5B77E0`), и она в САМОМ ВЕРХУ;
    /// * цель пропала — не «на базу», а ПОГОНЯ: `+80/+84 = +92/+96`, `state = 6` («враг скрылся — преследуем»);
    /// * код `1` («подойдем поближе») ВЕДЁТ: клетка подхода первого живого видимого (`55CAA0`) или случайная из диска r6, half-route `sub_530FD0`, бег `0x3A7`; у порта это общий [`AiWorld::approach`](crate::logic::ai::ai_turn::AiWorld::approach) с [`half_route`] внутри.
    pub(super) fn tick_attack(&mut self, inputs: &Inputs) -> bool {
        // `|PT|thinkAttack` (`sub_5A9000`): `sub_5B5C30 == 0` — «нет оружия - будем преследовать»: `state = 2` (погоня), `phase = 2`, прерывание снято; клетка погони не трогается. Поиска оружия у техники нет.
        if inputs.tech && !inputs.has_usable_weapon {
            self.state = PatrolState::Pursuit;
            self.phase = TurnPhase::Working;
            return false;
        }
        if !inputs.tech && !inputs.has_usable_weapon && !inputs.has_grenade {
            self.state = PatrolState::WeaponSearch;
            self.phase = TurnPhase::Working;
            return false;
        }
        if let Some(hex) = inputs.target_hex {
            self.last_enemy_seen = Some(hex);
        }
        if !inputs.target_found {
            // {ДИЗ 0x5A0B31..0x5A0B4B}: `+80/+84 = +92/+96`, `state = 6`, `phase = 2` — и всё: флаги триггеров («в меня стреляли» `+76`, «мне сообщили» `+44`) эта ветка не читает и не гасит. Прежде порт оставлял здесь триггер ПРОШЛОЙ погони, и проводка тика затирала место врага клеткой давнего стрелка.
            self.last_trigger = None;
            self.patrol_target = self.last_enemy_seen;
            self.state = PatrolState::Pursuit;
            self.phase = TurnPhase::Working;
            return false;
        }
        match inputs.interrupt {
            Interrupt::OutOfMovePoints => {
                self.phase = TurnPhase::Spent;
                false
            }
            Interrupt::Reaction | Interrupt::NewEnemy => {
                self.clear_ignored();
                self.phase = TurnPhase::Started;
                true
            }
            Interrupt::NoLineOfFire => {
                // Push в игнор делает `attack_chain` (знает номер сущности). Дальше у оригинала: есть следующий — re-dispatch (return 1, у порта следующий кадр); нет — ПОДХОД, который act делает тем же кадром.
                if (inputs.next_target.is_some() && inputs.can_act) || inputs.route_available {
                    self.phase = TurnPhase::Working;
                } else {
                    self.phase = TurnPhase::Spent;
                }
                false
            }
            Interrupt::None => {
                if inputs.aimed_at_target {
                    self.state = PatrolState::Attack;
                    true
                } else {
                    self.phase = TurnPhase::Working;
                    false
                }
            }
        }
    }

    /// `sub_5A2B60` (`thinkWeaponSearch`): клетку перечитывает мир каждый кадр (`sub_5B59A0(me, +80)`), дошёл — `sub_5A4980` пишет 4; нет ни клетки, ни маршрута — «мне некуда ходить» фазой 3, состояние НЕ меняется (следующий ход переспросит).
    pub(super) fn tick_weapon_search(&mut self, inputs: &Inputs) -> bool {
        if inputs.weapon_site_known && inputs.route_available {
            self.state = PatrolState::WeaponTake;
            self.phase = TurnPhase::Working;
        } else if inputs.interrupt != Interrupt::None || !inputs.can_act {
            self.phase = TurnPhase::Spent;
        } else if inputs.weapon_site_known {
            // Клетка есть, маршрут нет: «не хватило мувпоинтов», доигрываем.
            self.phase = TurnPhase::Spent;
        } else {
            // Ни клетки, ни оружия: кадр держится, `act` честно спишет ход (GaveUp).
        }
        false
    }

    /// `sub_5A2330` (`thinkThingTake`) на точке сбора. Порядок тела: цель -> стоим на точке (хвост подбора — act) -> триггеры -> пациент -> самолечение (в тике) -> код 7 -> нечего собирать (`sub_5B57C0 == 0` -> 0) -> ходьба.
    pub(super) fn tick_thing_take(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            if let Some(hex) = inputs.target_hex {
                self.last_enemy_seen = Some(hex);
            }
            self.state = PatrolState::Attack;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.at_remembered_position {
            // Хвост на точке: `sub_5B6320`+`sub_5B64B0`+`sub_5B6640`+`sub_5B4510` делает act; он же переведёт узел в [`PatrolState::Patrol`] (оригинал: `state = 0`).
            self.phase = TurnPhase::Working;
            return false;
        }
        if let Some(trigger) = self.pursuit_trigger(inputs) {
            self.enter_pursuit(trigger);
            return false;
        }
        if inputs.wounded_ally.is_some() && inputs.has_medikit {
            self.patient = inputs.wounded_ally;
            self.state = PatrolState::Cure;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            // Код 7: фаза 3 БЕЗ смены состояния: точка сбора остаётся на следующий ход.
            self.phase = TurnPhase::Spent;
            return false;
        }
        if self.patrol_target.is_none() {
            match inputs.item_site {
                Some(site) => self.patrol_target = Some(site),
                // Нечего собирать: `state = 0`, дальше патрулируем.
                None => self.state = PatrolState::Patrol,
            }
        }
        self.phase = TurnPhase::Working;
        false
    }

    /// `sub_5A0BB0` (`thinkCure`): лечение раненого союзника. Порядок тела: цель -> триггеры -> самолечение (в тике) -> «пациент выздоровел / аптечки нет»: снять и -> 0 -> код 7 -> в досягаемости `sub_5B4490(healer, patient)` и обратно к оружию, иначе подход (`55CAA0`; у порта ходьба к клетке пациента, `act`).
    pub(super) fn tick_cure(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            if let Some(hex) = inputs.target_hex {
                self.last_enemy_seen = Some(hex);
            }
            self.state = PatrolState::Attack;
            self.phase = TurnPhase::Working;
            return false;
        }
        if let Some(trigger) = self.pursuit_trigger(inputs) {
            self.enter_pursuit(trigger);
            return false;
        }
        // `+56 == 0 || sub_5B5100(пациент) >= 50 || sub_5B5B70 == 0`: пациент снят. У порта «выздоровел» читается как «мир больше не называет его раненым».
        if inputs.wounded_ally != self.patient || !inputs.has_medikit {
            self.patient = None;
            self.state = PatrolState::Patrol;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            self.phase = TurnPhase::Spent;
            return false;
        }
        // Лечение или подход: act тем же кадром; узел держит.
        self.phase = TurnPhase::Working;
        false
    }

    /// `sub_5A1E80` (`thinkPursuit`): цель -> 1 (alert 22.0); код 7 -> фаза 3; на точке — доворот к `+92/+96` у движка, у порта сразу сдача в 0 («никого не догнал»; фасная нога не воспроизводится, та же условность, что у штурмовой погони); маршрута нет — точка = своя клетка и re-dispatch.
    pub(super) fn tick_pursuit(&mut self, inputs: &Inputs) -> bool {
        if inputs.target_found {
            if let Some(hex) = inputs.target_hex {
                self.last_enemy_seen = Some(hex);
            }
            self.state = PatrolState::Attack;
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.interrupt == Interrupt::OutOfMovePoints {
            self.phase = TurnPhase::Spent;
            return false;
        }
        // На клетке погони движок сперва поворачивается к месту, где видел врага (`RotateActivity 0x87`, фаза 2), и в патруль уходит, только уже смотря туда; поворот ставит `act`.
        if inputs.at_remembered_position
            && self.last_enemy_seen.is_some()
            && !inputs.facing_last_enemy
        {
            self.phase = TurnPhase::Working;
            return false;
        }
        if inputs.at_remembered_position || self.patrol_target.is_none() {
            // «никого не догнал»: `state = 0`, `phase = 2` {ПСК sub_5A1E80}; следующий проход диспетчера — `thinkPatrol` со всеми его вопросами (цель, триггеры, лечение, сбор), а не сразу нога патруля. У порта тот же тик: `true` — повтор диспетчера.
            self.state = PatrolState::Patrol;
            self.phase = TurnPhase::Working;
            return true;
        }
        // «идем в заданную точку»: маршрут `sub_55C2E0` к `+80/+84` строит НОГА (`act`), а не вопрос «достижима ли цель»: у тела в погоне цели в виду нет, и прежний `route_available` (достижимость ЦЕЛИ) был всегда ложью — погоня сбрасывалась в патруль в начале каждого хода, без шага и без поворота к месту, где видели врага.
        // Пустой маршрут у движка пишет в `+80/+84` СВОЮ клетку (`sub_5B5370`), и следующий проход идёт веткой «стоим на клетке погони» — поворот к `+92/+96`; у порта это делает та же нога ([`crate::logic::ai::ai_turn::AiSide`], `PatrolState::Pursuit`).
        self.phase = TurnPhase::Working;
        false
    }

    /// Один кадр диспетчера `sub_59F910`: та же петля, что у двух других классов.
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
                PatrolState::Patrol => self.tick_patrol(inputs),
                PatrolState::Attack => self.tick_attack(inputs),
                PatrolState::WeaponSearch => self.tick_weapon_search(inputs),
                PatrolState::ThingTake => self.tick_thing_take(inputs),
                PatrolState::WeaponTake => {
                    // `sub_5A30A0`: `sub_5B8460` успех -> фаза 3 (состояние остаётся), предмет пропал/не дошёл -> `state = 0`. У порта прибытие и хвост делает act: он уводит узел в thinkPatrol сразу.
                    if inputs.weapon_taken {
                        self.state = PatrolState::Patrol;
                    } else if inputs.interrupt == Interrupt::OutOfMovePoints {
                        self.phase = TurnPhase::Spent;
                    } else if !inputs.weapon_site_known || !inputs.route_available {
                        self.state = PatrolState::Patrol;
                    }
                    false
                }
                PatrolState::Cure => self.tick_cure(inputs),
                PatrolState::Pursuit => self.tick_pursuit(inputs),
                // `xor al, al; ret 4`: тот же ноль, что у штурмовой «парковки».
                PatrolState::Stopped => false,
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
