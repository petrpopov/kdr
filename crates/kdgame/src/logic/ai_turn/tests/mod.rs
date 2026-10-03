use super::*;

mod assault_chase;
mod cursor_and_budget;
mod frame_and_shots;
mod mixed_sides;
mod patrol_and_civilian;
mod peaceful_bodies;
mod stance_and_kit;

/// A world of plain numbers: what each body senses, and a log of what was done to it.
#[derive(Debug, Default)]
struct FakeWorld {
    in_combat: bool,
    bodies: Vec<usize>,
    sensed: BTreeMap<usize, Sensed>,
    /// Bodies whose `fire` is refused by the world.
    refuse_fire: BTreeSet<usize>,
    /// Bodies whose `approach` is refused by the world.
    refuse_approach: BTreeSet<usize>,
    /// Bodies whose `flee` is refused by the world.
    refuse_flee: BTreeSet<usize>,
    /// Bodies whose `wander` is refused by the world.
    refuse_wander: BTreeSet<usize>,
    /// M12: bodies for which the comparator picked a cell OTHER than the one they stand on, so
    /// `reposition` reports a walk. Empty by default -- every test written before M12 therefore
    /// asks exactly what it used to.
    offer_reposition: BTreeSet<usize>,
    fired: Vec<(usize, usize)>,
    approached: Vec<(usize, usize)>,
    /// M12: every `reposition` call, refused or not -- so a test can tell "was not asked" from
    /// "was asked and stayed put".
    reposition_calls: Vec<(usize, usize)>,
    /// Sightings the world still owes the side -- what
    /// [`AiWorld::take_walk_interrupt`] drains.
    walk_interrupts: BTreeMap<usize, usize>,
    /// F2.1 (G5): события «кончились мувпоинты» (код `7`), которые мир ещё должен
    /// доставить — что [`AiWorld::take_move_points_interrupt`] гасит. Пишут ходьбой с
    /// `walk_ends_turn` (мини-модель «движение доиграло на mp == 0») и тесты напрямую.
    move_points_spent: BTreeSet<usize>,
    /// M12 (P1-11): which comparator each `reposition` call asked for. Separate from
    /// `reposition_calls` so the tests written before the comparators landed keep reading the
    /// pair they were written against.
    reposition_kinds: Vec<HexComparatorKind>,
    fled: Vec<(usize, usize)>,
    wandered: Vec<usize>,
    turned: Vec<(usize, usize)>,
    swept: Vec<(usize, u32)>,
    refuse_sweep: BTreeSet<usize>,
    /// M9 patrol: where each body stands, so "arrived at the stored point" can be staged.
    stands_on: BTreeMap<usize, usize>,
    /// The hex [`AiWorld::patrol_draw`] hands out next.
    next_draw: usize,
    /// Points [`AiWorld::patrol_walk`] refuses to route to -- the empty-route case.
    unreachable: BTreeSet<usize>,
    /// Which bodies drew a point, and which points were actually walked to.
    draws: Vec<usize>,
    walked_to: Vec<(usize, usize)>,
    /// M12 (P1-12): which bodies asked their `CheckPoints` object for its current point.
    civilian_draws: Vec<usize>,
    /// ...and which asked it to move on to the next one (state `3`'s re-draw loop).
    civilian_redraws: Vec<usize>,
    /// ...and which turned onto a route point's heading, with the heading (state `5`).
    civilian_turns: Vec<(usize, f32)>,
    /// The scalar behind both `civilian_range` and `civilian_wander_budget`. Above
    /// `CIVILIAN_IDLE_MIN_BUDGET` so a civilian of this world has something to do.
    civilian_budget: i32,
    /// `sub_510BE0`'s answer. `1.0` refuses the 40% interest branch, which is what makes the
    /// default path fall through to the route point.
    next_real: f32,
    /// Whether the route point asks for a pause on arrival -- `CircleCheckPoints` never does.
    point_waits: bool,
    /// Bodies for which `sub_597BA0` says there is a weapon within reach.
    weapon_nearby: BTreeSet<usize>,
    /// The cell `civilian_flee_cell` hands out; `None` makes the projection fail.
    flee_cell: Option<usize>,
    /// The cell `sub_5B59A0` hands out.
    interest_cell: Option<usize>,
    /// Hits waiting to be delivered to a civilian node.
    civilian_hits: BTreeMap<usize, CivilianAttacker>,
    /// M11: the cell each trigger hands back when the node consumes it.
    pursuit_cells: BTreeMap<(usize, PursuitTrigger), usize>,
    /// M11: which triggers were consumed, in order -- the flag must be taken exactly once.
    triggers_taken: Vec<(usize, PursuitTrigger)>,
    /// M11: `sub_596A40`'s broadcasts.
    alerted: Vec<(usize, usize)>,
    /// Радиус каждого broadcast — 22.0 у штурмовика/патруля, 34.0 у гвардии.
    alert_ranges: Vec<f32>,
    /// Вызовы хвоста точки сбора и его ответ.
    things_taken: Vec<(usize, usize)>,
    take_things_ok: bool,
    /// Вызовы лечения союзника и его ответ.
    cures: Vec<(usize, usize)>,
    cure_ok: bool,
    /// Ответ `bodies_distance` — `None` значит «мир молчит», что
    /// читается «в досягаемости» (машина завершается, а не ходит вечно).
    distance_answer: Option<f32>,
    /// Выключать ли телу `can_act` после выстрела — мини-модель
    /// биллинга MP (у фейка очки не убывают, и ход из вооружённых тел не кончился бы).
    fire_ends_turn: bool,
    /// Ходьба списывает ход — мини-модель биллинга MP для пробы
    /// «мирная сторона доигрывает без предохранителя» (мгновенные маршруты фейка
    /// иначе крутят бота/мирного на месте вечно).
    walk_ends_turn: bool,
    /// `sub_5AD010` -- «реакция паники ещё играет».
    panic_playing: bool,
    /// Ответ `sub_5AD200` на выдаче (`None` = normal).
    panic_state: Option<crate::logic::panic::PanicState>,
    /// Курсы расстановки и журнал доворотов на курс.
    spawn_facings: BTreeMap<usize, f32>,
    heading_turns: Vec<(usize, f32)>,
    /// M11: bodies whose shot-at flag was dropped by the state gate.
    forgotten: Vec<usize>,
    /// M12 (P1-14): what `sub_5B4CB0` hands a bot.
    bot_visible: Vec<usize>,
    /// ...and what `sub_55C270(..., 4)` does.
    bot_reachable: Vec<usize>,
    /// Every zone argument the bot seams were called with -- the check that a `t_bot` never
    /// asks an unzoned question and an `a_bot` never asks a zoned one.
    bot_zones_asked: Vec<Option<BotZone>>,
    /// Bodies that asked for the repair bot's shot into the air.
    repair_shots: Vec<usize>,
    /// Whether that shot is taken. `false` by default, which is what `GameScene` answers.
    repair_shot_ok: bool,
    /// M12 (P1-14): bodies an `AlarmistNode` forced into `shock`.
    forced_shocks: Vec<usize>,
    /// M12 wave 2: every `sub_545F70` a civilian node made, in order.
    gaits: Vec<(usize, Gait)>,
    /// What `visible_targets` hands a combat node. Empty by default, which
    /// `AiSide::tick` reads as "the one target `sense` named is all there is".
    visible: Vec<usize>,
    /// Targets `aimed_at` answers `true` for. Empty by default -- the conservative
    /// end, where a re-focused node will not fire.
    aimed_bodies: BTreeSet<usize>,
    /// Whether `take_kit` succeeds. `true` by default.
    take_kit_ok: bool,
    /// Every `take_kit` call.
    kits_taken: Vec<(usize, usize)>,
    /// Every `stand_up` call.
    stood_up: Vec<usize>,
    /// Whether `stand_up` succeeds. `false` by default, like `take_kit_ok` -- a test that
    /// wants the stand-up to succeed sets it, and the fake world then also flips the body's
    /// own `is_sitting` off, so a stood-up body reads as standing on the next frame exactly
    /// like `GameScene`'s does.
    stand_up_ok: bool,
    /// The cell `weapon_site` hands each body (`sub_5B59A0`).
    weapon_sites: BTreeMap<usize, usize>,
    /// Every `weapon_site` question, in order.
    weapon_site_asked: Vec<usize>,
    /// Every `take_weapon_at` arrival, refused or not.
    weapons_taken: Vec<(usize, usize)>,
    /// Each body's home (`thinkReturn2Base`'s walk target).
    spawn_hexes: BTreeMap<usize, usize>,
    /// The winner `firing_cell` hands each body; absent = `None`
    /// («резерв исчерпан / диск пуст»).
    firing_cells: BTreeMap<usize, usize>,
    /// Every `firing_cell` question.
    firing_cells_asked: Vec<usize>,
    /// Every `self_heal` question.
    healed: Vec<usize>,
    /// Whether `self_heal` succeeds.
    self_heal_ok: bool,
    /// Every `arm_grenade` question, in order.
    grenade_asked: Vec<usize>,
    /// Bodies whose `arm_grenade` answers `true` — «граната в руках,
    /// гейт `5B7900`+`5B4310` прошёл, бросай».
    grenade_armed: BTreeSet<usize>,
    /// хвост: сущности, умершие с точки зрения события 3 (`body_gone`).
    gone_bodies: BTreeSet<usize>,
    /// хвост: тела, у которых `forget_dead_report` был спрошен.
    dead_reports: Vec<usize>,
    /// Хвост (B6): every `sit_down` call.
    sat_down: Vec<usize>,
    /// Хвост (B6): every `stance_by_health` call.
    health_stanced: Vec<usize>,
    /// F1.1/F1.3 (G3): whose body's activity is playing right now — шов
    /// [`AiWorld::activity_owner`]. `None` по умолчанию: фейк без активностей не
    /// держит ход никогда. Тесты ставят `Some(body)`, чтобы сдержать курсор на
    /// ходящем ребёнке или проверить пер-тельность busy.
    activity_owner: Option<usize>,
    /// F1.2: every `sense` question, in order — проба «курсор не откатывается за
    /// сыгравших детей»: тело позади курсора не спрашивается вовсе. `RefCell`, потому
    /// что шов `sense(&self)`.
    sense_asked: std::cell::RefCell<Vec<usize>>,
}

/// The hex a fake body stands on unless a test says otherwise.
const HOME_HEX: usize = 100;

/// M11: where the fake target stands, so an assault node has a cell to chase once the target
/// is taken away from it.
const TARGET_HEX: usize = 200;

impl FakeWorld {
    fn armed_and_aimed(bodies: &[usize], target: usize) -> Self {
        let mut world = FakeWorld {
            in_combat: true,
            bodies: bodies.to_vec(),
            // M12 (P1-12): a civilian of this world has enough budget to bother
            // (`CIVILIAN_IDLE_MIN_BUDGET` is `3`) and loses the 40% interest roll, so its
            // default path is the route point. Both are overridden per test.
            civilian_budget: 10,
            next_real: 1.0,
            ..Default::default()
        };
        for &body in bodies {
            world.sensed.insert(
                body,
                Sensed {
                    previous_action_busy: false,
                    can_act: true,
                    // The fake bodies stand by default (`Sensed::is_sitting` is `false`);
                    // tests that need a sitting body set the field themselves.
                    is_sitting: false,
                    has_usable_weapon: true,
                    target: Some(target),
                    aimed_at_target: true,
                    // The fake bodies start already turned onto their target: these tests are
                    // about the turn machinery, not about the M8.3 angle gate, which has its
                    // own tests below.
                    turned_onto_target: true,
                    route_to_target: true,
                    at_home: true,
                    mood: Mood::Normal,
                    patrols: false,
                    civilian: None,
                    tech: false,
                    // M11: the fixed class by default, so every test written before the
                    // assault node existed keeps asking exactly what it used to.
                    assault: false,
                    assault_tech: false,
                    shot_at: false,
                    enemy_reported: false,
                    target_hex: Some(TARGET_HEX),
                    // A body that is `armed_and_aimed` is by construction one that can engage
                    // from where it stands -- `sub_5B6130`'s own answer, so `thinkBase` hands
                    // it straight to `thinkAttack` without choosing a cell.
                    target_in_weapon_range: true,
                    // The tests below write their own targets: the group question is
                    // the scene's, not the fake world's.
                    group_spotted_enemy: false,
                    // The re-focus seams. Tests that need a second visible target or
                    // a shot reaction write their own.
                    next_target: None,
                    shot_fired_nearby: false,
                    kit_site: None,
                    // No ground weapon anywhere, unless a test drops one.
                    weapon_site: None,
                    // Патрульные входы — по умолчанию «мир молчит»
                    // (ни гранат, ни аптечек, ни раненых, ни предметов на земле).
                    has_grenade: false,
                    has_medikit: false,
                    wounded_ally: None,
                    item_site: None,
                    at_spawn_heading: true,
                },
            );
        }
        world
    }
}

impl AiWorld for FakeWorld {
    fn in_combat(&self) -> bool {
        self.in_combat
    }
    fn side_bodies(&self, _side_code: i32) -> Vec<usize> {
        self.bodies.clone()
    }
    fn sense(&self, body: usize) -> Sensed {
        self.sense_asked.borrow_mut().push(body);
        self.sensed.get(&body).copied().unwrap_or_default()
    }
    fn activity_owner(&self) -> Option<usize> {
        self.activity_owner
    }
    fn visible_targets(&mut self, _body: usize) -> Vec<usize> {
        self.visible.clone()
    }
    fn aimed_at(&self, _body: usize, target: usize) -> bool {
        self.aimed_bodies.contains(&target)
    }
    fn turned_onto(&self, _body: usize, _target: usize) -> bool {
        true
    }
    fn take_kit(&mut self, body: usize, cell: usize) -> bool {
        self.kits_taken.push((body, cell));
        self.take_kit_ok
    }
    fn spawn_hex(&self, body: usize) -> Option<usize> {
        self.spawn_hexes.get(&body).copied()
    }
    fn weapon_site(&mut self, body: usize) -> Option<usize> {
        self.weapon_site_asked.push(body);
        self.weapon_sites.get(&body).copied()
    }
    fn take_weapon_at(&mut self, body: usize, cell: usize) -> bool {
        self.weapons_taken.push((body, cell));
        true
    }
    fn take_things_at(&mut self, body: usize, cell: usize) -> bool {
        self.things_taken.push((body, cell));
        self.take_things_ok
    }
    fn cure_ally(&mut self, body: usize, patient: usize) -> bool {
        self.cures.push((body, patient));
        self.cure_ok
    }
    fn bodies_distance(&self, _a: usize, _b: usize) -> Option<f32> {
        self.distance_answer
    }
    fn spawn_facing(&self, body: usize) -> Option<f32> {
        self.spawn_facings.get(&body).copied()
    }
    fn turn_to_heading(&mut self, body: usize, heading: f32) -> bool {
        self.heading_turns.push((body, heading));
        // Как `set_stance` у настоящего мира: фейк пишет «живой» курс, чтобы следующий
        // sense увидел разворот.
        if let Some(s) = self.sensed.get_mut(&body) {
            s.at_spawn_heading = true;
        }
        true
    }
    fn firing_cell(&mut self, body: usize, _target: usize) -> Option<usize> {
        self.firing_cells_asked.push(body);
        self.firing_cells.get(&body).copied()
    }
    fn self_heal(&mut self, body: usize) -> bool {
        self.healed.push(body);
        self.self_heal_ok
    }
    fn stand_up(&mut self, body: usize) -> bool {
        self.stood_up.push(body);
        if self.stand_up_ok {
            // The real scene's `set_stance` writes the field, so the next `sense` reads a
            // standing body; the fake world does the same to its own snapshot.
            if let Some(s) = self.sensed.get_mut(&body) {
                s.is_sitting = false;
            }
            true
        } else {
            false
        }
    }
    fn body_gone(&self, _body: usize, other: usize) -> bool {
        self.gone_bodies.contains(&other)
    }
    fn forget_dead_report(&mut self, body: usize) {
        self.dead_reports.push(body);
    }
    fn sit_down(&mut self, body: usize) -> bool {
        self.sat_down.push(body);
        // Успех по умолчанию: фейк сразу «сидит», но у него `is_sitting` и так false —
        // сессий приседа, влияющих на следующий sense, здесь не моделируется.
        true
    }
    fn stance_by_health(&mut self, body: usize) -> bool {
        self.health_stanced.push(body);
        true
    }
    fn fire(&mut self, body: usize, target: usize) -> bool {
        if self.refuse_fire.contains(&body) {
            return false;
        }
        self.fired.push((body, target));
        if self.fire_ends_turn {
            // Хвост диспетчера кончает ход на `MP == 0`; выстрел в реальной сцене
            // списывает цену. Мини-модель для пробы «полный ход».
            if let Some(s) = self.sensed.get_mut(&body) {
                s.can_act = false;
            }
        }
        true
    }
    fn arm_grenade(&mut self, body: usize, _target: usize) -> bool {
        self.grenade_asked.push(body);
        self.grenade_armed.contains(&body)
    }
    fn approach(&mut self, body: usize, target: usize) -> bool {
        if self.refuse_approach.contains(&body) {
            return false;
        }
        self.approached.push((body, target));
        true
    }
    fn reposition(&mut self, body: usize, target: usize, kind: HexComparatorKind) -> bool {
        self.reposition_calls.push((body, target));
        self.reposition_kinds.push(kind);
        self.offer_reposition.contains(&body)
    }
    fn flee(&mut self, body: usize, from: usize) -> bool {
        if self.refuse_flee.contains(&body) {
            return false;
        }
        self.fled.push((body, from));
        true
    }
    fn turn_toward(&mut self, body: usize, target: usize) -> bool {
        self.turned.push((body, target));
        true
    }
    fn sweep_turn(&mut self, body: usize, leg: u32) -> bool {
        if self.refuse_sweep.contains(&body) {
            return false;
        }
        self.swept.push((body, leg));
        true
    }
    fn body_hex(&self, body: usize) -> Option<usize> {
        Some(self.stands_on.get(&body).copied().unwrap_or(HOME_HEX))
    }

    // -- M12 (P1-12): the civilian seams. A body of this fake world has a budget big enough to
    // walk, one route point to walk to, and neither a weapon nor anything to be angry at, so
    // the machine's default path is 0 -> 8 -> 3 -> walk.

    fn roll_int(&mut self, n: u32) -> u32 {
        // Deterministic, and deliberately the SMALLEST legal answer: state `3` then makes
        // exactly one attempt and re-draws zero times, which is what makes `civilian_draws`
        // readable in a test.
        let _ = n;
        0
    }
    fn roll_real(&mut self) -> f32 {
        self.next_real
    }
    fn civilian_point(&mut self, body: usize) -> Option<CheckPoint> {
        self.civilian_draws.push(body);
        if self.refuse_wander.contains(&body) {
            return None;
        }
        Some(CheckPoint {
            cell: self.next_draw,
            facing_radians: 1.0,
            wait: self.point_waits,
        })
    }
    fn civilian_next_point(&mut self, body: usize) {
        self.civilian_redraws.push(body);
    }
    fn civilian_turn(&mut self, body: usize, facing: f32) -> bool {
        self.civilian_turns.push((body, facing));
        true
    }
    fn civilian_range(&self, _body: usize) -> i32 {
        self.civilian_budget
    }
    fn civilian_wander_budget(&self, _body: usize) -> i32 {
        self.civilian_budget
    }
    fn civilian_weapon_nearby(&self, body: usize) -> bool {
        self.weapon_nearby.contains(&body)
    }
    fn civilian_loaded_weapon(&self, body: usize) -> bool {
        self.sense(body).has_usable_weapon
    }
    fn civilian_has_weapon(&self, body: usize) -> bool {
        self.sense(body).has_usable_weapon
    }
    fn civilian_set_gait(&mut self, body: usize, gait: Gait) {
        self.gaits.push((body, gait));
    }
    fn civilian_hostile(&self, body: usize, factions: u32) -> Option<usize> {
        (factions != 0).then(|| self.sense(body).target).flatten()
    }
    fn civilian_away_from(&self, _body: usize, _target: usize) -> Option<[f32; 3]> {
        Some([1.0, 0.0, 0.0])
    }
    fn civilian_flee_cell(&self, _body: usize, _away: [f32; 3], _range: i32) -> Option<usize> {
        self.flee_cell
    }
    fn civilian_cell_offset(&self, _body: usize, dx: i32, dy: i32) -> Option<usize> {
        self.flee_cell
            .map(|cell| cell + (dx + dy).unsigned_abs() as usize)
    }
    fn civilian_interest_cell(&mut self, _body: usize) -> Option<usize> {
        self.interest_cell
    }
    fn take_civilian_hit(&mut self, body: usize) -> Option<CivilianAttacker> {
        self.civilian_hits.remove(&body)
    }

    fn patrol_draw(&mut self, body: usize) -> Option<usize> {
        if self.refuse_wander.contains(&body) {
            // "мне некуда ходить!!!" -- the empty candidate set.
            return None;
        }
        self.draws.push(body);
        Some(self.next_draw)
    }

    fn panic_reaction_playing(&self, _body: usize) -> bool {
        self.panic_playing
    }
    fn refresh_panic(&mut self, _body: usize) -> Option<crate::logic::panic::PanicState> {
        self.panic_state
    }
    fn patrol_walk(&mut self, body: usize, target: usize) -> bool {
        if self.unreachable.contains(&target) {
            return false;
        }
        self.wandered.push(body);
        self.walked_to.push((body, target));
        if self.walk_ends_turn {
            // Мини-модель биллинга: маршрут съел остаток очков...
            if let Some(s) = self.sensed.get_mut(&body) {
                s.can_act = false;
            }
            // ...и мир пишет СОБЫТИЕ 7, как сцена при завершении движения с mp == 0.
            self.move_points_spent.insert(body);
        }
        true
    }

    fn alert_allies(&mut self, body: usize, target: usize, range: f32) {
        self.alerted.push((body, target));
        self.alert_ranges.push(range);
    }

    fn take_pursuit_trigger(&mut self, body: usize, which: PursuitTrigger) -> Option<usize> {
        let cell = self.pursuit_cells.remove(&(body, which))?;
        self.triggers_taken.push((body, which));
        Some(cell)
    }

    fn forget_being_shot_at(&mut self, body: usize) {
        self.forgotten.push(body);
    }

    // -- KDR-113 -------------------------------------------------------------------------

    fn take_walk_interrupt(&mut self, body: usize) -> Option<usize> {
        self.walk_interrupts.remove(&body)
    }

    // -- F2.1 (G5) ----------------------------------------------------------------------

    fn take_move_points_interrupt(&mut self, body: usize) -> bool {
        self.move_points_spent.remove(&body)
    }

    // -- M12 (P1-14) --------------------------------------------------------------------

    fn bot_visible_targets(&mut self, _body: usize, zone: Option<BotZone>) -> Vec<usize> {
        self.bot_zones_asked.push(zone);
        self.bot_visible.clone()
    }
    fn bot_reachable_cells(&mut self, _body: usize, zone: Option<BotZone>) -> Vec<usize> {
        self.bot_zones_asked.push(zone);
        self.bot_reachable.clone()
    }
    fn bot_can_see(&self, _body: usize, _target: usize) -> bool {
        true
    }
    fn bot_target_in_zone(&self, _body: usize, _target: usize, _zone: BotZone) -> bool {
        true
    }
    fn bot_approach_cell(&mut self, _body: usize, _target: usize) -> Option<usize> {
        Some(TARGET_HEX)
    }
    fn bot_repair_shot(&mut self, body: usize) -> bool {
        self.repair_shots.push(body);
        self.repair_shot_ok
    }
    fn bot_home_cell(&self, _body: usize) -> Option<usize> {
        Some(HOME_HEX)
    }
    fn force_shock(&mut self, body: usize) {
        self.forced_shocks.push(body);
    }
}

// M11: an assault body in a running turn

/// An `assault` side, armed and looking at a target it cannot shoot.
fn assault_world(bodies: &[usize], target: usize) -> FakeWorld {
    let mut world = FakeWorld::armed_and_aimed(bodies, target);
    for &body in bodies {
        world.sensed.entry(body).and_modify(|s| s.assault = true);
    }
    world
}

// -- M12 (P1-14): the bots, the bus and the alarmist reach the turn ------------------------
//
// These are WIRING tests, not formula tests. Each machine's own arithmetic is covered in its
// own module (`ai_bot`, `ai_bus`, `ai_civil`); what is checked here is the one thing a unit
// test of the machine cannot see -- that a placement of that behaviour actually gets that
// machine, and that the side's turn still ends.

fn civilian_world(bodies: &[usize], behaviour: CivilianBehaviour) -> FakeWorld {
    let mut world = FakeWorld::armed_and_aimed(bodies, 9);
    for &body in bodies {
        world.sensed.entry(body).and_modify(|s| {
            s.civilian = Some(behaviour);
            s.target = None;
            s.aimed_at_target = false;
            s.route_to_target = false;
        });
        world.stands_on.insert(body, HOME_HEX);
    }
    world
}
