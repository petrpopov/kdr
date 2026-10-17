use super::*;

mod assault_chase;
mod cursor_and_budget;
mod frame_and_shots;
mod mixed_sides;
mod patrol_and_civilian;
mod patrol_memory;
mod patrol_tech;
mod peaceful_bodies;
mod rearm_gate;
mod stance_and_kit;

/// Мир из простых чисел: что чувствует каждое тело и журнал того, что с ним сделали.
#[derive(Debug, Default)]
struct FakeWorld {
    in_combat: bool,
    /// Машины, которые [`AiWorld::disarmed_machine_stands_down`] объявляет «водитель вышел» (YOLO `port.yolo.disarmed_driver`).
    stood_down: BTreeSet<usize>,
    bodies: Vec<usize>,
    sensed: BTreeMap<usize, Sensed>,
    refuse_fire: BTreeSet<usize>,
    /// Тела, чей выстрел отказан ЛИНИЕЙ огня ([`AiWorld::line_refused`]); остальные отказы `refuse_fire` — отказы фабрики.
    line_refused: BTreeSet<usize>,
    /// Тела, у которых отказ фабрики НЕ кончает ход ([`AiWorld::refused_shot_ends_turn`] = `false`, фаза `1`).
    refused_shot_repicks: BTreeSet<usize>,
    refuse_approach: BTreeSet<usize>,
    refuse_flee: BTreeSet<usize>,
    refuse_wander: BTreeSet<usize>,
    /// Тела, для которых компаратор выбрал клетку, ОТЛИЧНУЮ от той, на которой они стоят, так что `reposition` сообщает ходьбу. По умолчанию пусто: тесты, написанные раньше, спрашивают то же, что и раньше.
    offer_reposition: BTreeSet<usize>,
    fired: Vec<(usize, usize)>,
    approached: Vec<(usize, usize)>,
    /// Каждый вызов `reposition`, отказанный или нет: чтобы тест отличал «не спрашивали» от «спросили и осталось на месте».
    reposition_calls: Vec<(usize, usize)>,
    /// Замеченные, которые мир ещё должен стороне ([`AiWorld::take_walk_interrupt`] их вычерпывает).
    walk_interrupts: BTreeMap<usize, usize>,
    /// События «кончились мувпоинты» (код `7`), которые мир ещё должен доставить ([`AiWorld::take_move_points_interrupt`] гасит). Пишут ходьбой с `walk_ends_turn` (мини-модель «движение доиграло на mp == 0») и тесты напрямую.
    move_points_spent: BTreeSet<usize>,
    /// Какой компаратор спросил каждый вызов `reposition`; отдельно от `reposition_calls`, чтобы тесты, написанные раньше компараторов, читали ту же пару.
    reposition_kinds: Vec<HexComparatorKind>,
    fled: Vec<(usize, usize)>,
    wandered: Vec<usize>,
    turned: Vec<(usize, usize)>,
    swept: Vec<(usize, u32)>,
    refuse_sweep: BTreeSet<usize>,
    /// Где стоит каждое тело, чтобы можно было поставить «прибыл в сохранённую точку».
    stands_on: BTreeMap<usize, usize>,
    /// Гекс, который [`AiWorld::patrol_draw`] выдаст следующим.
    next_draw: usize,
    /// Точки, к которым [`AiWorld::patrol_walk`] отказывается строить маршрут: случай пустого маршрута. Тот же ответ даёт [`AiWorld::hex_reachable`].
    unreachable: BTreeSet<usize>,
    /// Тела, которые НЕ смотрят на клетку погони ([`AiWorld::faces_hex`]); доворот ([`AiWorld::turn_toward_hex`]) их отсюда убирает.
    looking_away: BTreeSet<usize>,
    /// Каждый поставленный доворот к клетке.
    looked_toward: Vec<(usize, usize)>,
    /// Какие тела выбирали точку и в какие точки реально пошли.
    draws: Vec<usize>,
    walked_to: Vec<(usize, usize)>,
    /// Какие тела спрашивали у своего `CheckPoints` текущую точку.
    civilian_draws: Vec<usize>,
    /// ...какие просили перейти к следующей (цикл перевыбора состояния `3`).
    civilian_redraws: Vec<usize>,
    /// ...какие повернулись на курс точки маршрута, с курсом (состояние `5`).
    civilian_turns: Vec<(usize, f32)>,
    /// Скаляр за `civilian_range` и `civilian_wander_budget`; выше `CIVILIAN_IDLE_MIN_BUDGET`, чтобы гражданскому этого мира было что делать.
    civilian_budget: i32,
    /// Ответ `sub_510BE0`: `1.0` отказывает ветке интереса на 40%, и умолчательный путь проваливается к точке маршрута.
    next_real: f32,
    /// Просит ли точка маршрута паузу по прибытии (`CircleCheckPoints` никогда).
    point_waits: bool,
    /// Тела, для которых `sub_597BA0` говорит, что оружие в досягаемости.
    weapon_nearby: BTreeSet<usize>,
    /// Клетка, которую выдаёт `civilian_flee_cell`; `None` ломает проекцию.
    flee_cell: Option<usize>,
    /// Клетка, которую выдаёт `sub_5B59A0`.
    interest_cell: Option<usize>,
    /// Попадания, ожидающие доставки гражданскому узлу.
    civilian_hits: BTreeMap<usize, Option<CivilianAttacker>>,
    /// Клетка, которую каждый триггер отдаёт, когда узел его потребляет.
    pursuit_cells: BTreeMap<(usize, PursuitTrigger), usize>,
    /// Какие триггеры потреблены, по порядку: флаг должен браться ровно один раз.
    triggers_taken: Vec<(usize, PursuitTrigger)>,
    /// Рассылки `sub_596A40`.
    alerted: Vec<(usize, usize)>,
    /// Радиус каждой рассылки: 22.0 у штурмовика/патруля, 34.0 у гвардии.
    alert_ranges: Vec<f32>,
    /// Вызовы хвоста точки сбора и его ответ.
    things_taken: Vec<(usize, usize)>,
    take_things_ok: bool,
    /// Вызовы лечения союзника и его ответ.
    cures: Vec<(usize, usize)>,
    cure_ok: bool,
    /// Ответ `bodies_distance`: `None` значит «мир молчит» и читается «в досягаемости» (машина завершается, а не ходит вечно).
    distance_answer: Option<f32>,
    /// Выключать ли телу `can_act` после выстрела: мини-модель биллинга MP (у фейка очки не убывают, и ход из вооружённых тел не кончился бы).
    fire_ends_turn: bool,
    /// Ходьба списывает ход: мини-модель биллинга MP для пробы «мирная сторона доигрывает без предохранителя» (мгновенные маршруты фейка иначе крутили бы бота/мирного на месте вечно).
    walk_ends_turn: bool,
    /// `sub_5AD010`: «реакция паники ещё играет».
    panic_playing: bool,
    /// Ответ `sub_5AD200` на выдаче (`None` = normal).
    panic_state: Option<crate::logic::panic::PanicState>,
    /// Курсы расстановки и журнал доворотов на курс.
    spawn_facings: BTreeMap<usize, f32>,
    heading_turns: Vec<(usize, f32)>,
    /// Тела, у которых флаг «в меня стреляли» снят гейтом состояния.
    forgotten: Vec<usize>,
    /// Что `sub_5B4CB0` отдаёт боту.
    bot_visible: Vec<usize>,
    /// ...и что делает `sub_55C270(..., 4)`.
    bot_reachable: Vec<usize>,
    /// Каждый аргумент зоны, с которым звали швы бота: проверка, что `t_bot` не спрашивает без зоны, а `a_bot` с зоной.
    bot_zones_asked: Vec<Option<BotZone>>,
    /// Тела, просившие выстрел ремонтного бота в воздух.
    repair_shots: Vec<usize>,
    /// Состоится ли этот выстрел; по умолчанию `false`, как отвечает `GameScene`.
    repair_shot_ok: bool,
    /// Тела, которых `AlarmistNode` загнал в `shock`.
    forced_shocks: Vec<usize>,
    /// Каждый `sub_545F70` гражданского узла по порядку.
    gaits: Vec<(usize, Gait)>,
    /// Что `visible_targets` отдаёт боевому узлу. По умолчанию пусто, и `AiSide::tick` читает это как «единственная цель, названная `sense`, и есть всё».
    visible: Vec<usize>,
    /// Цели, на которые `aimed_at` отвечает `true`. По умолчанию пусто (консервативный конец: перефокусированный узел не стреляет).
    aimed_bodies: BTreeSet<usize>,
    /// Удаётся ли `take_kit`; по умолчанию `true`.
    take_kit_ok: bool,
    /// Каждый вызов `take_kit`.
    kits_taken: Vec<(usize, usize)>,
    /// Каждый вызов `stand_up`.
    stood_up: Vec<usize>,
    /// Удаётся ли `stand_up`; по умолчанию `false`, как `take_kit_ok`: тест, которому нужно успешное вставание, ставит его, и фейк тогда ещё и сбрасывает собственное `is_sitting` тела, так что вставшее тело читается стоящим в следующем кадре, как у `GameScene`.
    stand_up_ok: bool,
    /// Клетка, которую `weapon_site` отдаёт каждому телу (`sub_5B59A0`).
    weapon_sites: BTreeMap<usize, usize>,
    /// Каждый вопрос `weapon_site` по порядку.
    weapon_site_asked: Vec<usize>,
    /// Каждое прибытие `take_weapon_at`, отказанное или нет.
    weapons_taken: Vec<(usize, usize)>,
    /// Дом каждого тела (цель ходьбы `thinkReturn2Base`).
    spawn_hexes: BTreeMap<usize, usize>,
    /// Победитель, которого `firing_cell` отдаёт каждому телу; отсутствие = `None` («резерв исчерпан / диск пуст»).
    firing_cells: BTreeMap<usize, usize>,
    /// Каждый вопрос `firing_cell`.
    firing_cells_asked: Vec<usize>,
    /// Каждый вопрос `self_heal`.
    healed: Vec<usize>,
    /// Удаётся ли `self_heal`.
    self_heal_ok: bool,
    /// Каждый вопрос `arm_grenade` по порядку.
    grenade_asked: Vec<usize>,
    /// Тела, у которых `arm_grenade` отвечает `true`: «граната в руках, гейт `5B7900`+`5B4310` прошёл, бросай».
    grenade_armed: BTreeSet<usize>,
    /// Сущности, умершие с точки зрения события 3 (`body_gone`).
    gone_bodies: BTreeSet<usize>,
    /// Тела, у которых `forget_dead_report` был спрошен.
    dead_reports: Vec<usize>,
    /// Каждый вызов `sit_down`.
    sat_down: Vec<usize>,
    /// Каждый вызов `stance_by_health`.
    health_stanced: Vec<usize>,
    /// Чьё тело сейчас играет активностью: шов [`AiWorld::activity_owner`]. По умолчанию `None`: фейк без активностей ход не держит. Тесты ставят `Some(body)`, чтобы удержать курсор на ходящем ребёнке или проверить пер-тельность busy.
    activity_owner: Option<usize>,
    /// Каждый вопрос `sense` по порядку: проба «курсор не откатывается за сыгравших детей»: тело позади курсора не спрашивается вовсе. `RefCell`, потому что шов `sense(&self)`.
    sense_asked: std::cell::RefCell<Vec<usize>>,
    /// Моделирует ли мир склад (`equip_best_weapon`/`switch_to_grenade` отвечают `Some`). По умолчанию нет: тесты, написанные до гейта вооружения, спрашивают то же, что и раньше.
    models_inventory: bool,
    /// Тела, чей ствол лежит в рюкзаке: `sub_5B77E0` берёт его в руки, и следующий `sense` читает «вооружён».
    stowed_gun: BTreeSet<usize>,
    /// Тела с гранатой: `sub_5B7900` кладёт её в руки.
    grenade_carriers: BTreeSet<usize>,
    /// Что у тела в руках после последней перекладки: `"gun"`, `"grenade"`.
    hands: BTreeMap<usize, &'static str>,
    /// Каждый выстрел/бросок с тем, что было в руках.
    fired_with: Vec<(usize, &'static str)>,
    /// Бросок не встаёт (`sub_5B5E50` «небезопасно» и т. п.): `fire` с гранатой в руках отказывает.
    refuse_throw: bool,
}

/// Гекс, на котором стоит фейковое тело, пока тест не скажет иное.
const HOME_HEX: usize = 100;

/// Где стоит фейковая цель, чтобы у штурмового узла была клетка для погони, когда цель у него отобрана.
const TARGET_HEX: usize = 200;

impl FakeWorld {
    fn armed_and_aimed(bodies: &[usize], target: usize) -> Self {
        let mut world = FakeWorld {
            in_combat: true,
            bodies: bodies.to_vec(),
            // У гражданского этого мира хватает бюджета (`CIVILIAN_IDLE_MIN_BUDGET` равен `3`) и он проигрывает бросок интереса на 40%, так что умолчательный путь — точка маршрута; оба переопределяются тестом.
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
                    // Фейковые тела по умолчанию стоят (`Sensed::is_sitting` равно `false`); тесту, которому нужно сидящее тело, ставит поле сам.
                    is_sitting: false,
                    has_usable_weapon: true,
                    target: Some(target),
                    aimed_at_target: true,
                    out_of_reach: false,
                    // Фейковые тела стартуют уже повёрнутыми на цель: эти тесты про машину поворотов, а не про угловой гейт, у которого свои тесты ниже.
                    turned_onto_target: true,
                    route_to_target: true,
                    approach_route: true,
                    at_home: true,
                    mood: Mood::Normal,
                    patrols: false,
                    civilian: None,
                    tech: false,
                    // По умолчанию фиксированный класс, чтобы каждый тест, написанный до штурмового узла, спрашивал то же, что и раньше.
                    assault: false,
                    assault_tech: false,
                    shot_at: false,
                    enemy_reported: false,
                    target_hex: Some(TARGET_HEX),
                    // Тело `armed_and_aimed` по построению может вступить в бой оттуда, где стоит (собственный ответ `sub_5B6130`), поэтому `thinkBase` отдаёт его прямо `thinkAttack` без выбора клетки.
                    target_in_weapon_range: true,
                    // Тесты ниже пишут собственные цели: вопрос группы — сцены, а не фейкового мира.
                    group_spotted_enemy: false,
                    // Швы перефокуса: тесты, которым нужна вторая видимая цель или реакция на выстрел, пишут свои.
                    next_target: None,
                    shot_fired_nearby: false,
                    kit_site: None,
                    // Оружия на земле нигде нет, пока тест не бросит.
                    weapon_site: None,
                    // Патрульные входы по умолчанию «мир молчит» (ни гранат, ни аптечек, ни раненых, ни предметов на земле).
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
    fn disarmed_machine_stands_down(&mut self, body: usize) -> bool {
        self.stood_down.contains(&body)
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
        // Как `set_stance` у настоящего мира: фейк пишет «живой» курс, чтобы следующий sense увидел разворот.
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
            // `set_stance` настоящей сцены пишет поле, так что следующий `sense` читает стоящее тело; фейк делает то же со своим снимком.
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
        // Успех по умолчанию: у фейка `is_sitting` и так false, сессий приседа, влияющих на следующий sense, здесь не моделируется.
        true
    }
    fn stance_by_health(&mut self, body: usize) -> bool {
        self.health_stanced.push(body);
        true
    }
    fn equip_best_weapon(
        &mut self,
        body: usize,
        _comparator: crate::logic::ai_inv::WeaponComparator,
    ) -> Option<bool> {
        if !self.models_inventory {
            return None;
        }
        let has_gun = self.stowed_gun.remove(&body)
            || self.sensed.get(&body).is_some_and(|s| s.has_usable_weapon);
        if has_gun {
            self.hands.insert(body, "gun");
            if let Some(s) = self.sensed.get_mut(&body) {
                s.has_usable_weapon = true;
            }
        }
        Some(has_gun)
    }
    fn switch_to_grenade(&mut self, body: usize) -> Option<bool> {
        if !self.models_inventory {
            return None;
        }
        let has = self.grenade_carriers.contains(&body);
        if has {
            self.hands.insert(body, "grenade");
        }
        Some(has)
    }
    fn line_refused(&self, body: usize, _target: usize) -> bool {
        self.line_refused.contains(&body)
    }
    fn refused_shot_ends_turn(&self, body: usize, _target: usize) -> bool {
        !self.refused_shot_repicks.contains(&body)
    }
    fn fire(&mut self, body: usize, target: usize) -> bool {
        if self.refuse_fire.contains(&body) {
            return false;
        }
        let held = self.hands.get(&body).copied().unwrap_or("gun");
        if held == "grenade" && self.refuse_throw {
            return false;
        }
        self.fired_with.push((body, held));
        self.fired.push((body, target));
        if self.fire_ends_turn {
            // Хвост диспетчера кончает ход на `MP == 0`, а выстрел в реальной сцене списывает цену: мини-модель для пробы «полный ход».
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

    // Швы гражданского. Тело этого фейкового мира имеет бюджет, достаточный, чтобы ходить, одну точку маршрута и ни оружия, ни причины злиться, так что умолчательный путь машины `0 -> 8 -> 3 -> ходьба`.

    fn roll_int(&mut self, n: u32) -> u32 {
        // Детерминированно и намеренно НАИМЕНЬШИЙ допустимый ответ: состояние `3` тогда делает ровно одну попытку и перевыбирает ноль раз, из-за чего `civilian_draws` читается в тесте.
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
    fn take_civilian_hit(&mut self, body: usize) -> Option<Option<CivilianAttacker>> {
        self.civilian_hits.remove(&body)
    }

    fn patrol_draw(&mut self, body: usize) -> Option<usize> {
        if self.refuse_wander.contains(&body) {
            // «мне некуда ходить!!!»: пустое множество кандидатов.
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

    fn hex_reachable(&self, _body: usize, hex: usize) -> bool {
        !self.unreachable.contains(&hex)
    }

    fn faces_hex(&self, body: usize, _hex: usize) -> bool {
        !self.looking_away.contains(&body)
    }

    fn turn_toward_hex(&mut self, body: usize, hex: usize) -> bool {
        if !self.looking_away.remove(&body) {
            return false;
        }
        self.looked_toward.push((body, hex));
        true
    }

    fn take_pursuit_trigger(&mut self, body: usize, which: PursuitTrigger) -> Option<usize> {
        let cell = self.pursuit_cells.remove(&(body, which))?;
        self.triggers_taken.push((body, which));
        Some(cell)
    }

    fn forget_being_shot_at(&mut self, body: usize) {
        self.forgotten.push(body);
    }

    fn take_walk_interrupt(&mut self, body: usize) -> Option<usize> {
        self.walk_interrupts.remove(&body)
    }

    fn take_move_points_interrupt(&mut self, body: usize) -> bool {
        self.move_points_spent.remove(&body)
    }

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

/// Сторона `assault`, вооружённая и смотрящая на цель, в которую не может стрелять.
fn assault_world(bodies: &[usize], target: usize) -> FakeWorld {
    let mut world = FakeWorld::armed_and_aimed(bodies, target);
    for &body in bodies {
        world.sensed.entry(body).and_modify(|s| s.assault = true);
    }
    world
}

// Тесты ПРОВОДКИ, а не формул: арифметика каждой машины покрыта в её модуле (`ai_bot`, `ai_bus`, `ai_civil`); здесь проверяется то, чего юнит-тест машины не увидит: что расстановка этого поведения действительно получает эту машину и что ход стороны всё ещё кончается.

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
