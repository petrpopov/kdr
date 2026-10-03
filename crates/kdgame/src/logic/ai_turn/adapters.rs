//! Переходники мира к узлам (`CivilianBody`, `BotBody`, `BusBody`, `AlarmistBody`) и `inputs_from`.

use super::*;

/// Вид мира с одного тела, как его хочет [`CivilianNode`].
///
/// Гражданский автомат задаёт вопросы посреди обработчиков, а не по снимку (док [`CivilianWorld`]), поэтому ему нужен сам мир; переходник привязывает индекс тела, который берут все методы [`AiWorld`].
pub(super) struct CivilianBody<'a> {
    pub(super) world: &'a mut dyn AiWorld,
    pub(super) body: usize,
}

impl CivilianWorld for CivilianBody<'_> {
    fn roll_int(&mut self, n: u32) -> u32 {
        self.world.roll_int(n)
    }
    fn roll_real(&mut self) -> f32 {
        self.world.roll_real()
    }
    fn here(&self) -> Option<usize> {
        self.world.body_hex(self.body)
    }
    fn point(&mut self) -> Option<CheckPoint> {
        self.world.civilian_point(self.body)
    }
    fn next_point(&mut self) {
        self.world.civilian_next_point(self.body);
    }
    fn walk_to(&mut self, cell: usize) -> bool {
        // Те же `sub_55C2E0` + `MoveActivity`, что ставит отрезок патруля: движок строит оба через `sub_5AD870(..., 0x27)`, так что здесь один маршрут-и-ходьба, а не два.
        self.world.patrol_walk(self.body, cell)
    }
    fn turn_to(&mut self, facing: f32) -> bool {
        self.world.civilian_turn(self.body, facing)
    }
    fn range(&self) -> i32 {
        self.world.civilian_range(self.body)
    }
    fn wander_budget(&self) -> i32 {
        self.world.civilian_wander_budget(self.body)
    }
    fn weapon_nearby(&self) -> bool {
        self.world.civilian_weapon_nearby(self.body)
    }
    fn loaded_weapon(&self) -> bool {
        self.world.civilian_loaded_weapon(self.body)
    }
    fn has_weapon(&self) -> bool {
        self.world.civilian_has_weapon(self.body)
    }
    fn reload(&mut self) -> bool {
        self.world.civilian_reload(self.body)
    }
    fn set_gait(&mut self, gait: Gait) {
        self.world.civilian_set_gait(self.body, gait);
    }
    fn hostile_in_sight(&self, factions: u32) -> Option<usize> {
        self.world.civilian_hostile(self.body, factions)
    }
    fn shoot(&mut self, target: usize) -> bool {
        self.world.fire(self.body, target)
    }
    fn away_from(&self, target: usize) -> Option<[f32; 3]> {
        self.world.civilian_away_from(self.body, target)
    }
    fn flee_cell(&self, away: [f32; 3], range: i32) -> Option<usize> {
        self.world.civilian_flee_cell(self.body, away, range)
    }
    fn cell_offset(&self, dx: i32, dy: i32) -> Option<usize> {
        self.world.civilian_cell_offset(self.body, dx, dy)
    }
    fn interest_cell(&mut self) -> Option<usize> {
        self.world.civilian_interest_cell(self.body)
    }
    fn take_ground_weapon(&mut self) -> bool {
        self.world.civilian_take_ground_weapon(self.body)
    }
}

/// Вид мира с одного тела, как его хочет [`BotNode`].
///
/// Зона НЕ поле: это свойство УЗЛА (`+40..+48` в движке, здесь пересобирается из домашней клетки), поэтому узел отдаёт её каждому шву, которому она нужна, и они разойтись не могут.
pub(super) struct BotBody<'a> {
    pub(super) world: &'a mut dyn AiWorld,
    pub(super) body: usize,
}

impl BotWorld for BotBody<'_> {
    fn roll_int(&mut self, n: u32) -> u32 {
        self.world.roll_int(n)
    }
    fn here(&self) -> Option<usize> {
        self.world.body_hex(self.body)
    }
    fn visible_targets(&mut self, zone: Option<BotZone>) -> Vec<usize> {
        self.world.bot_visible_targets(self.body, zone)
    }
    fn reachable_cells(&mut self, zone: Option<BotZone>) -> Vec<usize> {
        self.world.bot_reachable_cells(self.body, zone)
    }
    fn walk_to(&mut self, cell: usize) -> bool {
        // `sub_55C2E0` + `sub_5AD870(..., 0x47)`. Половина маршрута та же, что у каждого класса, поэтому идёт через тот же шов; отличается только тип активности, а мувер порта типа не читает вовсе (`super::ai_bot::ACTIVITY_BOT`).
        self.world.patrol_walk(self.body, cell)
    }
    fn can_see(&self, target: usize) -> bool {
        self.world.bot_can_see(self.body, target)
    }
    fn target_in_zone(&self, target: usize, zone: BotZone) -> bool {
        self.world.bot_target_in_zone(self.body, target, zone)
    }
    fn approach_cell(&mut self, target: usize) -> Option<usize> {
        self.world.bot_approach_cell(self.body, target)
    }
    fn shoot_above_self(&mut self) -> bool {
        self.world.bot_repair_shot(self.body)
    }
}

/// Вид мира с одного автобуса, как его хочет [`BusNode`].
pub(super) struct BusBody<'a> {
    pub(super) world: &'a mut dyn AiWorld,
    pub(super) body: usize,
}

impl BusWorld for BusBody<'_> {
    fn roll_int(&mut self, n: u32) -> u32 {
        self.world.roll_int(n)
    }
    fn here(&self) -> Option<usize> {
        self.world.body_hex(self.body)
    }
    fn cell_kind(&self, cell: usize) -> RouteCell {
        self.world.bus_cell_kind(self.body, cell)
    }
    fn entry_cell(&mut self) -> Option<usize> {
        self.world.bus_entry_cell(self.body)
    }
    fn next_leg(&mut self, from: usize) -> Option<Vec<usize>> {
        self.world.bus_next_leg(self.body, from)
    }
    fn lane_clear(&mut self) -> bool {
        self.world.bus_lane_clear(self.body)
    }
    fn mark(&mut self) {
        self.world.bus_mark(self.body);
    }
    fn take_off_map(&mut self) {
        self.world.bus_take_off_map(self.body);
    }
    fn drop_passengers(&mut self) -> bool {
        self.world.bus_drop_passengers(self.body)
    }
    fn put_on_map(&mut self, cell: usize) -> bool {
        self.world.bus_put_on_map(self.body, cell)
    }
    fn drive(&mut self, path: &[usize]) -> bool {
        self.world.bus_drive(self.body, path)
    }
}

/// Вид мира с одного alarmist: один шов, и он запись.
pub(super) struct AlarmistBody<'a> {
    pub(super) world: &'a mut dyn AiWorld,
    pub(super) body: usize,
}

impl AlarmistWorld for AlarmistBody<'_> {
    fn force_shock(&mut self) {
        self.world.force_shock(self.body);
    }
}

/// Та половина [`Inputs`], на которую порт может ответить, и честные значения по умолчанию для той, на которую не может.
pub(super) fn inputs_from(in_combat: bool, sensed: &Sensed) -> Inputs {
    Inputs {
        in_combat,
        previous_action_busy: sensed.previous_action_busy,
        can_act: sensed.can_act,
        // `sub_5B60F0`: «человек и сидит», не «есть MP» ([`Sensed::is_sitting`]).
        is_sitting: sensed.is_sitting,
        has_usable_weapon: sensed.has_usable_weapon,
        target_found: sensed.target.is_some(),
        // Это поле питает ТОЛЬКО ветку `WaitMove` штурмового класса (`AiSide::tick` перезаписывает его из клетки погони узла). Состояние `7` фиксированного класса — `KitTake`, его ведёт `kit_site`: старое чтение («PursueLastSeen», запомненная позиция врага) было догадкой, которую дизассемблер снял.
        remembered_enemy_position: false,
        aimed_at_target: sensed.aimed_at_target,
        // Поле прерывания (`+0x24`) несёт коды оригинала.
        // Код `7` («закончились мувпоинты») сюда НЕ выводится из `can_act == false`: он приходит СОБЫТИЕМ канала ([`AiWorld::take_move_points_interrupt`], писатель — мир при завершении движения с mp == 0) и доставляется в ветках [`AiSide::tick`]. Различие «хвост против кода 7»:
        // хвост диспетчера `sub_5B8160` (`phase == 3` ИЛИ mp == 0 → ход сдан) — честный конец хода на пустом бюджете БЕЗ события; код 7 — событие ДОИГРАВШЕГО ДВИЖЕНИЯ, и свитч `thinkAttack` разбирает его ДО хвоста. Тело с пустым бюджетом и не начатым движением код 7 не получает вовсе.
        // Код `5` («увидел нового врага») доходит до Fixed-узла через `AiSide::new_enemy_interrupts` в ветке Fixed у `tick`, не через `Sensed`.
        //
        // Код `1` писатель для штурмового тела ИМЕЕТ: «нет линии огня» — ровно `Sensed::aimed_at_target == false` при цели в виду, а ветка кода `1` в `thinkAttack` печатает «подойдем поближе» и идёт. Код получают оба класса, и только повернувшееся тело: писатель движка — собственный отказ активности СТРЕЛЬБЫ
        // (`thinkAttack` подписывает узел на событие `1` сразу после успеха `sub_5B71A0`), то есть «прицелился и всё равно не может выстрелить», а не «ещё разворачивается». Обработчик фиксированного листа по нему не маршрутизирует (его ответ — сменить цель или сдаться), поэтому ходьбу никто не выдумывает.
        // `4`/`5` остаются без писателя: подсистема реакции движка — его слой активностей, который порт разрешает внутри одного кадра (`Sensed::shot_fired_nearby` — единственная реакция, доходящая до узла).
        interrupt: if sensed.target.is_some()
            && sensed.turned_onto_target
            && !sensed.aimed_at_target
        {
            Interrupt::NoLineOfFire
        } else {
            Interrupt::None
        },
        // См. `Sensed::next_target`: заполняет `AiSide::tick` из собственного списка игнора узла; здесь `None`, чтобы вызывающий, не гоняющий перефокус, оставался честным.
        next_target: sensed.next_target,
        // Штурмовой класс этого НЕ читает (его обработчик события `6` поднимает флаг «в меня стреляли»), поэтому условие только для фиксированного листа.
        shot_fired_nearby: sensed.shot_fired_nearby && !sensed.assault,
        // См. `Sensed::kit_site`. `AiSide::tick` перезаписывает из сохранённой точки узла, когда узел В `KitTake`: движок держит клетку на узле (`+64/+68`), не в мире.
        kit_site: sensed.kit_site,
        at_home: sensed.at_home,
        route_available: sensed.route_to_target,
        // Брошенного оружия для поиска нет: `death::corpse_fate` роняет добычу, но подбирать её не станет никто.
        weapon_site_known: false,
        weapon_taken: false,
        // Подавтомат состояния `7` раньше безусловно считался закончившим, и состояние проваливалось насквозь. Теперь у состояния есть тело: ходьбу-и-взятие ведёт `AiSide::act` (`State::KitTake`), он же переводит узел в `Return2Base`, так что честное значение по умолчанию «не закончил».
        sub_machine_finished: false,
        // Какого класса был бы лист: у патрульного нет состояния обзора.
        patrols: sensed.patrols,
        // ...а у tech нет состояния поиска оружия.
        tech: sensed.tech,
        // Собственные входы штурмового класса. `at_remembered_position` и `remembered_enemy_position` `AiSide::tick` перезаписывает из УЗЛА, где живёт клетка погони; здесь они false, а не угаданы.
        shot_at: sensed.shot_at,
        enemy_reported: sensed.enemy_reported,
        at_remembered_position: false,
        target_hex: sensed.target_hex,
        // `sub_5A5730` не ставит ходьбу перепозиционирования в порту: компараторы гексов не портированы (`Inputs::repositioning`).
        repositioning: false,
        // Входы патрульного класса. `patient_in_reach` заполняет тик из узла (чей пациент) и мира (сколько до него): здесь честный `false`.
        has_grenade: sensed.has_grenade,
        has_medikit: sensed.has_medikit,
        wounded_ally: sensed.wounded_ally,
        item_site: sensed.item_site,
        patient_in_reach: false,
        at_spawn_heading: sensed.at_spawn_heading,
    }
}
