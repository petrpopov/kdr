//! Переходники мира к узлам (`CivilianBody`, `BotBody`, `BusBody`, `AlarmistBody`) и `inputs_from`.

use super::*;

/// M12 (P1-12): one body's view of the world, as [`CivilianNode`] wants it.
///
/// The civilian machine asks its questions in the middle of its handlers rather than off a
/// snapshot ([`CivilianWorld`]'s own doc), so it needs the world itself; this binds the body index
/// the [`AiWorld`] methods all take.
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
        // The same `sub_55C2E0` + `MoveActivity` a patrol leg queues -- the engine builds both
        // with `sub_5AD870(..., 0x27)`, so there is one route-and-walk here and not two.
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

/// M12 (P1-14): one body's view of the world, as [`BotNode`] wants it.
///
/// The zone is NOT a field: it is a property of the NODE (`+40..+48` in the engine, rebuilt from
/// the home cell here), so the node hands it to each seam that needs it and the two cannot drift
/// apart.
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
        // `sub_55C2E0` + `sub_5AD870(..., 0x47)`. The route half is the same one every other class
        // builds, so it goes through the same seam; only the activity type differs, and this port's
        // mover reads no type at all -- see `super::ai_bot::ACTIVITY_BOT`.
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

/// M12 (P1-14): one bus's view of the world, as [`BusNode`] wants it.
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

/// M12 (P1-14): one alarmist's view of the world -- one seam, and it is a write.
pub(super) struct AlarmistBody<'a> {
    pub(super) world: &'a mut dyn AiWorld,
    pub(super) body: usize,
}

impl AlarmistWorld for AlarmistBody<'_> {
    fn force_shock(&mut self) {
        self.world.force_shock(self.body);
    }
}

/// The half of [`Inputs`] this port can answer, and honest defaults for the half it cannot.
pub(super) fn inputs_from(in_combat: bool, sensed: &Sensed) -> Inputs {
    Inputs {
        in_combat,
        previous_action_busy: sensed.previous_action_busy,
        can_act: sensed.can_act,
        // `sub_5B60F0` — «человек и сидит», не «есть MP»; см. [`Sensed::is_sitting`].
        is_sitting: sensed.is_sitting,
        has_usable_weapon: sensed.has_usable_weapon,
        target_found: sensed.target.is_some(),
        // This field feeds ONLY the assault class's `WaitMove` arm (`AiSide::tick`
        // overwrites it from the node's chase cell). The fixed class's state `7` is `KitTake`,
        // driven by `kit_site` -- the old reading ("PursueLastSeen", remembered enemy position)
        // was a guess the disassembler has retired.
        remembered_enemy_position: false,
        aimed_at_target: sensed.aimed_at_target,
        // The interrupt field (`+0x24`) carries the original's codes now. F2.1 (G5):
        // код `7` («закончились мувпоинты») сюда НЕ выводится из `can_act == false` — он
        // приходит СОБЫТИЕМ канала ([`AiWorld::take_move_points_interrupt`], писатель — мир
        // при завершении движения с mp == 0) и доставляется в arms'ах [`AiSide::tick`].
        // РАЗЛИЧИЕ «хвост vs код 7»: хвост диспетчера `sub_5B8160` (`phase == 3` ИЛИ mp == 0
        // → ход сдан) — честный конец хода на пустом бюджете БЕЗ всякого события; код 7 —
        // событие ДОИГРАВШЕГО ДВИЖЕНИЯ, и свитч `thinkAttack` разбирает его ДО хвоста.
        // Тело с пустым бюджетом и не начатым движением код 7 не получает вовсе.
        // Code `5` ("увидел нового врага") reaches the Fixed node through
        // `AiSide::new_enemy_interrupts` in the Fixed arm of `tick` -- not through `Sensed`.
        //
        // M11: code `1` DOES have a writer for an assault body. "Нет линии огня" is exactly what
        // `Sensed::aimed_at_target == false` means with a target in sight, and `thinkAttack`'s
        // code-`1` branch is the one that prints "подойдем поближе" and walks. Only the assault
        // class is fed it: `FixedEnemyNode`'s own code-`1` branch has no routing call at all, so
        // handing the fixed leaf this code would invent an approach the engine does not make.
        //
        // BOTH classes are fed code `1` now, and for a turned body only -- the engine's
        // writer is the SHOOT activity's own failure (`thinkAttack` subscribes the node to event
        // `1` right after `sub_5B71A0` succeeds), which is "aimed and still cannot fire", not
        // "still swinging around". The fixed leaf's handler does not route on it (its answer is
        // retarget-or-give-up), so nothing invents a walk. `4`/`5` stay writerless: the reaction
        // subsystem of the engine is its activity layer, which this port resolves inside one
        // frame -- see `Sensed::shot_fired_nearby` for the one reaction that DOES reach a node.
        interrupt: if sensed.target.is_some()
            && sensed.turned_onto_target
            && !sensed.aimed_at_target
        {
            Interrupt::NoLineOfFire
        } else {
            Interrupt::None
        },
        // See `Sensed::next_target` -- filled by `AiSide::tick` from the node's own
        // ignore list; left `None` here so a caller that never runs the re-focus stays honest.
        next_target: sensed.next_target,
        // The assault class does NOT read this (its event-`6` handler raises the shot-at
        // flag instead), so it is gated to the fixed leaf.
        shot_fired_nearby: sensed.shot_fired_nearby && !sensed.assault,
        // See `Sensed::kit_site`. `AiSide::tick` overwrites this from the node's stored
        // point once the node is IN `KitTake` -- the engine keeps the cell on the node (`+64/+68`),
        // not in the world.
        kit_site: sensed.kit_site,
        at_home: sensed.at_home,
        route_available: sensed.route_to_target,
        // There are no dropped weapons to look for: `death::corpse_fate` drops loot, but no body
        // ever picks any up.
        weapon_site_known: false,
        weapon_taken: false,
        // The sub-machine of state `7` used to be reported finished unconditionally, which made
        // the state fall straight through. KDR-131 gave the state a body: the walk-and-take is
        // driven by `AiSide::act` (`State::KitTake`), which is also what moves the node on to
        // `Return2Base`, so the honest default here is "not finished".
        sub_machine_finished: false,
        // M9: which leaf class this body would be -- a patrolling one has no look-round state.
        patrols: sensed.patrols,
        // M9: ...and a tech one has no weapon-search state.
        tech: sensed.tech,
        // M11: the assault class's own inputs. `at_remembered_position` and
        // `remembered_enemy_position` are overwritten by `AiSide::tick` from the NODE, which is
        // where the chased cell lives; they are left false here rather than guessed.
        shot_at: sensed.shot_at,
        enemy_reported: sensed.enemy_reported,
        at_remembered_position: false,
        target_hex: sensed.target_hex,
        // `sub_5A5730` never queues a repositioning walk in this port -- the hex comparators are
        // not ported. See `Inputs::repositioning`.
        repositioning: false,
        // Входы патрульного класса. `patient_in_reach` заполняет тик
        // из узла (чей пациент) и мира (сколько до него) — здесь честный `false`.
        has_grenade: sensed.has_grenade,
        has_medikit: sensed.has_medikit,
        wounded_ally: sensed.wounded_ally,
        item_site: sensed.item_site,
        patient_in_reach: false,
        at_spawn_heading: sensed.at_spawn_heading,
    }
}
