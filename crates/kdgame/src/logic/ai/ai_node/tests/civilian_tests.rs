use super::*;
use crate::logic::checkpoints::CheckPoint;

/// Мир одного гражданского, поставленный простыми числами. Две очереди розыгрышей потребляются по порядку и после исчерпания дают `0` / `1.0`, так что тесту нужно выписать только розыгрыши, которые его интересуют.
#[derive(Debug)]
struct FakeWorld {
    ints: Vec<u32>,
    int_at: usize,
    reals: Vec<f32>,
    real_at: usize,
    here: Option<usize>,
    point: Option<CheckPoint>,
    redraws: u32,
    walks: Vec<usize>,
    unreachable: Vec<usize>,
    turns: Vec<f32>,
    range: i32,
    wander_budget: i32,
    weapon_nearby: bool,
    loaded_weapon: bool,
    hostile: Option<usize>,
    shots: Vec<usize>,
    away: [f32; 3],
    flee_cell: Option<usize>,
    offset_cell: Option<usize>,
    interest: Option<usize>,
    /// Ответ охоты state `9`: лежащий ствол взят в руки.
    take_ground_weapon: bool,
    /// `sub_516A10(character, 1) != 0`: оружие в руках, заряженное или нет.
    has_weapon: bool,
    /// Находит ли собственный скан контейнеров `sub_599EA0` подходящие патроны.
    reloadable: bool,
    /// Каждый `sub_545F70` этого тика, по порядку.
    gaits: Vec<Gait>,
    reloads: u32,
}

impl Default for FakeWorld {
    fn default() -> Self {
        Self {
            ints: Vec::new(),
            int_at: 0,
            reals: Vec::new(),
            real_at: 0,
            here: Some(10),
            point: Some(CheckPoint {
                cell: 42,
                facing_radians: 2.5,
                wait: false,
            }),
            redraws: 0,
            walks: Vec::new(),
            unreachable: Vec::new(),
            turns: Vec::new(),
            // С запасом выше обоих порогов, так что гражданский по умолчанию имеет что делать.
            range: 6,
            wander_budget: 6,
            weapon_nearby: false,
            loaded_weapon: false,
            hostile: None,
            shots: Vec::new(),
            away: [1.0, 0.0, 0.0],
            flee_cell: Some(77),
            offset_cell: Some(88),
            interest: None,
            take_ground_weapon: false,
            has_weapon: false,
            reloadable: false,
            gaits: Vec::new(),
            reloads: 0,
        }
    }
}

impl CivilianWorld for FakeWorld {
    fn roll_int(&mut self, _n: u32) -> u32 {
        let drawn = self.ints.get(self.int_at).copied().unwrap_or(0);
        self.int_at += 1;
        drawn
    }
    fn roll_real(&mut self) -> f32 {
        let drawn = self.reals.get(self.real_at).copied().unwrap_or(1.0);
        self.real_at += 1;
        drawn
    }
    fn here(&self) -> Option<usize> {
        self.here
    }
    fn point(&mut self) -> Option<CheckPoint> {
        self.point
    }
    fn next_point(&mut self) {
        self.redraws += 1;
    }
    fn walk_to(&mut self, cell: usize) -> bool {
        if self.unreachable.contains(&cell) {
            return false;
        }
        self.walks.push(cell);
        true
    }
    fn turn_to(&mut self, facing: f32) -> bool {
        self.turns.push(facing);
        true
    }
    fn range(&self) -> i32 {
        self.range
    }
    fn wander_budget(&self) -> i32 {
        self.wander_budget
    }
    fn weapon_nearby(&self) -> bool {
        self.weapon_nearby
    }
    fn loaded_weapon(&self) -> bool {
        self.loaded_weapon
    }
    fn has_weapon(&self) -> bool {
        self.has_weapon || self.loaded_weapon
    }
    fn reload(&mut self) -> bool {
        self.reloads += 1;
        self.reloadable
    }
    fn set_gait(&mut self, gait: Gait) {
        self.gaits.push(gait);
    }
    fn hostile_in_sight(&self, factions: u32) -> Option<usize> {
        (factions != 0).then_some(self.hostile).flatten()
    }
    fn shoot(&mut self, target: usize) -> bool {
        self.shots.push(target);
        true
    }
    fn away_from(&self, _target: usize) -> Option<[f32; 3]> {
        Some(self.away)
    }
    fn flee_cell(&self, _away: [f32; 3], _range: i32) -> Option<usize> {
        self.flee_cell
    }
    fn cell_offset(&self, _dx: i32, _dy: i32) -> Option<usize> {
        self.offset_cell
    }
    fn interest_cell(&mut self) -> Option<usize> {
        self.interest
    }
    fn take_ground_weapon(&mut self) -> bool {
        // Взятый ствол появляется в руках: следующий проход state `9` читает «вооружён».
        if self.take_ground_weapon {
            self.has_weapon = true;
        }
        self.take_ground_weapon
    }
}

/// Попадание от фракции игрока, подбирать нечего.
fn shot_by_player() -> CivilianAttacker {
    CivilianAttacker {
        faction: 4,
        away: [0.0, -1.0, 0.0],
        weapon_nearby: false,
    }
}

/// Путь простаивающего гражданского по умолчанию целиком в ОДНОМ тике: корень решает, `8` проигрывает свои 40% (идти всё равно некуда), `3` берёт точку из `CheckPoints` и идёт, узел паркуется в `5` в ожидании прибытия.
#[test]
fn an_idle_civilian_goes_root_interest_route_and_parks_in_arrived() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    let ticked = node.tick(&mut world, false, true);

    assert_eq!(world.walks, vec![42]);
    assert_eq!(node.state(), CivilianState::Arrived);
    assert_eq!(node.last_act(), Some(CivilianAct::Walk));
    assert!(
        !ticked.turn_spent,
        "`sub_599020` returns 0 and never reaches case 1"
    );
    assert_eq!(ticked.fraction, 0.0);
}

/// Собственная проверка бюджета `sub_598EB0`: на `3` и ниже узел идёт в case `1`, а case `1` — ЕДИНСТВЕННОЕ место, где пишется `*a2 = 1`, поэтому завершение хода стоит второго кадра.
#[test]
fn a_civilian_with_no_budget_left_spends_its_turn_on_the_frame_after() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld {
        wander_budget: CIVILIAN_IDLE_MIN_BUDGET,
        ..FakeWorld::default()
    };

    let first = node.tick(&mut world, false, true);
    assert_eq!(node.state(), CivilianState::Done);
    assert!(!first.turn_spent, "state 1 has not been dispatched yet");
    assert!(world.walks.is_empty());

    let second = node.tick(&mut world, false, true);
    assert!(second.turn_spent);
    assert_eq!(second.fraction, 1.0);
    assert_eq!(node.state(), CivilianState::Root, "case 1 rewinds to 0");
}

/// Главное в классе: **гражданский узнаёт о бое, только когда в него стреляют**, и тогда БЕЖИТ: собственным состоянием `4`, а не таблицей паники (которую `sub_5834E0` для фракции `8` принуждает к `normal`) и не `Mood::Fleeing`.
#[test]
fn being_shot_makes_a_civilian_run_along_the_stored_vector() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    node.on_hit(&mut world, Some(shot_by_player()));

    assert_eq!(node.hostile_factions(), 4, "the shooter's faction is kept");
    assert_eq!(node.scared_ticks(), CIVILIAN_SCARED_TICKS);
    assert_eq!(
        world.gaits,
        vec![Gait::Run],
        "`sub_545F70(.., 1)` -- being shot makes the body RUN"
    );

    node.tick(&mut world, false, true);
    assert_eq!(
        world.walks,
        vec![77],
        "the projection off the stored vector is what it runs to"
    );
    assert_eq!(node.state(), CivilianState::Done);
}

/// То же попадание при оружии в досягаемости берёт ДРУГУЮ половину `2 * sub_597BA0(this) + 4`: тревога не поднимается вовсе, корень доходит до проверки обиды и идёт в `6`.
#[test]
fn a_civilian_that_can_reach_a_weapon_shoots_back_instead_of_running() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld {
        weapon_nearby: true,
        loaded_weapon: true,
        hostile: Some(9),
        ..FakeWorld::default()
    };
    node.on_hit(
        &mut world,
        Some(CivilianAttacker {
            weapon_nearby: true,
            ..shot_by_player()
        }),
    );

    node.tick(&mut world, false, true);
    assert_eq!(world.shots, vec![9], "state 6 queues the attack");
    assert_eq!(
        node.state(),
        CivilianState::Flee,
        "and `sub_598550` leaves for state 4, not for itself"
    );
}

/// Безоружный гражданский с обидой падает `6 -> 9 -> 8` и идёт по маршруту: это всё, что порт воспроизводит от состояния патронов.
#[test]
fn an_unarmed_civilian_with_a_grudge_falls_through_ammo_to_the_route() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    // Обида без тревоги: второе решение корня, `2 * (mask == 0) + 6`.
    node.on_hit(
        &mut world,
        Some(CivilianAttacker {
            weapon_nearby: true,
            ..shot_by_player()
        }),
    );
    node.tick(&mut world, false, true);

    assert_eq!(world.walks, vec![42], "it walked its route point after all");
    assert_eq!(node.state(), CivilianState::Arrived);
}

/// `+40` считает десять тиков бега, и десятый возвращает тело на шаг: `0x00598ad9 mov [edi+0x28], 0xA` против `0x00598f28 dec ecx / jg`.
///
/// Попадание доставлено намеренно без нападающего: именно в этой ветке движок пишет счётчик и походку и возвращается, так что тревога не поднимается, а корень доходит до счётчика каждый тик, а не уходит в состояние `4`.
#[test]
fn a_civilian_stops_running_exactly_ten_ticks_after_it_was_shot() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld {
        // На пороге: каждый тик кончается в case `1`, и корень перезаходит.
        wander_budget: CIVILIAN_IDLE_MIN_BUDGET,
        ..FakeWorld::default()
    };
    node.on_hit(&mut world, None);
    assert_eq!(world.gaits, vec![Gait::Run]);
    assert_eq!(node.scared_ticks(), CIVILIAN_SCARED_TICKS);

    // Два кадра на декремент: корень кончается в case `1`, а case `1` — собственный кадр.
    for _ in 0..(2 * (CIVILIAN_SCARED_TICKS - 1)) {
        node.tick(&mut world, false, true);
    }
    assert_eq!(node.scared_ticks(), 1);
    assert_eq!(world.gaits, vec![Gait::Run], "still running on the ninth");

    node.tick(&mut world, false, true);
    assert_eq!(node.scared_ticks(), 0);
    assert_eq!(
        world.gaits,
        vec![Gait::Run, Gait::Walk],
        "`sub_545F70(.., 2)` on the tick the counter reaches zero"
    );

    node.tick(&mut world, false, true);
    node.tick(&mut world, false, true);
    assert_eq!(
        world.gaits,
        vec![Gait::Run, Gait::Walk],
        "and never again -- the engine's `test ecx, ecx / je` skips a zero counter"
    );
}

/// Средняя ветка state `9`: ПУСТОЕ оружие в руках перезаряжается из стопок самого тела, узел паркуется в `10` без re-dispatch.
#[test]
fn a_civilian_with_an_empty_weapon_reloads_and_ends_its_frame() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Ammo);
    let mut world = FakeWorld {
        has_weapon: true,
        loaded_weapon: false,
        reloadable: true,
        ..FakeWorld::default()
    };

    let first = node.tick(&mut world, false, true);
    assert_eq!(world.reloads, 1);
    assert_eq!(node.state(), CivilianState::ReloadCooldown);
    assert!(
        !first.turn_spent,
        "`sub_599EA0`'s reload branch returns 0 -- the frame ends without case 1"
    );
    assert!(world.walks.is_empty(), "reloading queues no activity");

    // Магазин теперь полон, поэтому `10 -> 9 -> 0` проходит за один кадр, и корень занимается днём тела.
    world.loaded_weapon = true;
    node.tick(&mut world, false, true);
    assert_eq!(
        world.reloads, 1,
        "the cooldown does not reload a second time"
    );
    assert_eq!(node.state(), CivilianState::Arrived);
}

/// То же состояние без чего-либо к заряду выпадает на собственный хвост движка, state `8`.
#[test]
fn a_civilian_with_nothing_to_load_falls_out_of_the_ammo_state() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Ammo);
    let mut world = FakeWorld {
        has_weapon: true,
        reloadable: false,
        ..FakeWorld::default()
    };

    node.tick(&mut world, false, true);
    assert_eq!(world.reloads, 1);
    assert_eq!(
        world.walks,
        vec![42],
        "8 loses its roll, 3 walks the route point"
    );
    assert_eq!(node.state(), CivilianState::Arrived);
}

/// Ветка «оружия нет вовсе» (`sub_599EA0`, else): достижимый лежащий ствол берётся В РУКИ, ветка отвечает 1, и машина ПЕРЕЗАХОДИТ в state `9` тем же тиком; следующий проход уже читает «вооружён, но пуст» и пытается перезарядить взятое.
#[test]
fn an_unarmed_civilian_hunts_a_reachable_ground_weapon() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Ammo);
    let mut world = FakeWorld {
        take_ground_weapon: true,
        reloadable: true,
        ..FakeWorld::default()
    };
    let ticked = node.tick(&mut world, false, true);
    assert_eq!(
        node.last_act(),
        Some(CivilianAct::TakeWeapon),
        "охота отметила взятый ствол"
    );
    assert_eq!(
        world.reloads, 1,
        "взятым стволом машина занялась тем же тиком"
    );
    assert_eq!(
        node.state(),
        CivilianState::ReloadCooldown,
        "перезарядка взятого ствола оставляет узел в 10"
    );
    assert!(!ticked.turn_spent, "ветка перезарядки кадр не сдаёт");
    assert!(world.walks.is_empty(), "охота не строит маршрута");
}

/// ...а когда на земле ничего нет, машина проваливается в state `8` тем же тиком (поиск вещи → маршрут), как у оригинала.
#[test]
fn an_unarmed_civilian_with_no_ground_weapon_goes_to_the_interest_state() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Ammo);
    let mut world = FakeWorld::default();
    node.tick(&mut world, false, true);
    assert_eq!(node.state(), CivilianState::Arrived, "8 -> 3 -> маршрут");
    assert_ne!(node.last_act(), Some(CivilianAct::TakeWeapon));
}

/// Два попадания от двух фракций ИЛИ-ются в одну маску: `*(this+56) |= sub_516670(a2)`.
#[test]
fn grudges_accumulate_rather_than_replace() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    node.on_hit(&mut world, Some(shot_by_player()));
    node.on_hit(
        &mut world,
        Some(CivilianAttacker {
            faction: 2,
            ..shot_by_player()
        }),
    );
    assert_eq!(node.hostile_factions(), 4 | 2);
}

/// Структура повторов `sub_599020`: одна попытка на `sub_510C20(6) + 1` и между попытками `sub_510C20(11)` свежих очков. Поставлено с недостижимой точкой, так что каждая попытка проваливается.
#[test]
fn an_unreachable_route_point_is_retried_and_redrawn_the_engines_number_of_times() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld {
        // `sub_510C20(6)` → 2, значит три попытки; затем `sub_510C20(11)` → 4 на каждый перебор.
        ints: vec![2, 4, 4, 4],
        unreachable: vec![42],
        ..FakeWorld::default()
    };

    node.tick(&mut world, false, true);
    assert!(world.walks.is_empty());
    assert_eq!(world.redraws, 12, "three attempts, four redraws each");
    assert_eq!(node.state(), CivilianState::Done);
}

/// Состояние `5` взводит паузу ТОЛЬКО когда точка её просила, а состояние `2` отсчитывает. `CircleCheckPoints` не просит никогда, потому поставляемые гражданские `randomNPC` не паузят: код живой, это ДАННЫЕ его не дают.
#[test]
fn the_pause_is_armed_by_the_points_own_flag_and_counted_down_by_state_two() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Arrived);
    let mut world = FakeWorld {
        here: Some(42),
        // `sub_510C20(5)` → 2, значит пауза 3 тика.
        ints: vec![2],
        point: Some(CheckPoint {
            cell: 42,
            facing_radians: 2.5,
            wait: true,
        }),
        ..FakeWorld::default()
    };

    node.tick(&mut world, false, true);
    assert_eq!(world.turns, vec![2.5], "it turns onto the point's heading");
    assert_eq!(node.wait_counter(), 3);

    // 1 (потратить ход) → 0 → 2 → 1: счётчик падает на единицу за ход.
    node.tick(&mut world, false, true);
    node.tick(&mut world, false, true);
    assert_eq!(node.wait_counter(), 2);
}

/// ...а то же прибытие с погашенным флагом не взводит ничего.
#[test]
fn a_circle_point_arms_no_pause() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Arrived);
    let mut world = FakeWorld {
        here: Some(42),
        ints: vec![2],
        ..FakeWorld::default()
    };
    node.tick(&mut world, false, true);
    assert_eq!(node.wait_counter(), 0);
}

/// Единственная числовая проверка бюджета `sub_5993A0` во всём классе. Ниже `2` состояние отдаёт ход В ТОМ ЖЕ ТИКЕ: возвращает `1`, так что case `1` идёт сразу.
#[test]
fn a_civilian_too_poor_to_run_gives_the_turn_back_in_the_same_tick() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Flee);
    let mut world = FakeWorld {
        range: CIVILIAN_FLEE_MIN_RANGE - 1,
        ..FakeWorld::default()
    };

    let ticked = node.tick(&mut world, false, true);
    assert!(world.walks.is_empty());
    assert!(
        ticked.turn_spent,
        "`return 1` re-dispatches straight into case 1"
    );
}

/// Запасной путь бегства: когда проекция отклонена, случайное смещение пробуется до `sub_510C20(6) + 1` раз, порядок розыгрышей на попытку `int, int, real, real`.
#[test]
fn a_refused_projection_falls_back_to_the_random_offset() {
    let mut node = CivilianNode::new();
    node.set_state(CivilianState::Flee);
    let mut world = FakeWorld {
        flee_cell: None,
        ..FakeWorld::default()
    };
    node.on_hit(&mut world, Some(shot_by_player()));

    node.tick(&mut world, false, true);
    assert_eq!(world.walks, vec![88], "the offset cell, not the projection");
}

/// 40%-ные ворота состояния `8` в обе стороны против константы, прочитанной из образа.
#[test]
fn the_interest_walk_is_taken_below_the_threshold_and_refused_above_it() {
    let mut lucky = CivilianNode::new();
    let mut world = FakeWorld {
        interest: Some(64),
        reals: vec![CIVILIAN_INTEREST_CHANCE],
        ..FakeWorld::default()
    };
    lucky.tick(&mut world, false, true);
    assert_eq!(world.walks, vec![64]);
    assert_eq!(lucky.state(), CivilianState::Comment);

    let mut unlucky = CivilianNode::new();
    let mut world = FakeWorld {
        interest: Some(64),
        // На один ulp выше порога: `ja` берётся, ветка отклонена.
        reals: vec![f32::from_bits(CIVILIAN_INTEREST_CHANCE.to_bits() + 1)],
        ..FakeWorld::default()
    };
    unlucky.tick(&mut world, false, true);
    assert_eq!(world.walks, vec![42], "it walks its route point instead");
}

/// Ворота боя на том же месте и с тем же ответом, что у двух боевых листьев.
#[test]
fn out_of_combat_the_switch_is_not_entered_at_all() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    let ticked = node.tick(&mut world, false, false);
    assert_eq!(ticked.fraction, 1.0);
    assert!(ticked.turn_spent);
    assert_eq!(ticked.steps, 0);
    assert!(world.walks.is_empty());
    assert_eq!(
        node.state(),
        CivilianState::Root,
        "not one field was touched"
    );
}

/// Играющая активность тоже означает отсутствие переключения: преамбула диспетчера.
#[test]
fn a_playing_activity_stops_the_dispatcher_before_the_switch() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    let ticked = node.tick(&mut world, true, true);
    assert_eq!(ticked.fraction, 0.0);
    assert!(!ticked.turn_spent);
    assert!(world.walks.is_empty());
}

/// ⚠️ Ловушка. `sub_59ADE0` пишет `11`, и собственная ветка `default` движка крутится внутри `tick` вечно, потому что `bl` всё ещё `1`. Порт выходит из цикла, а вызывающий перестаёт спрашивать (`sub_59AE40`).
#[test]
fn a_finished_node_leaves_the_loop_instead_of_hanging_the_way_the_engine_would() {
    let mut node = CivilianNode::new();
    let mut world = FakeWorld::default();
    node.stop();
    assert_eq!(node.state(), CivilianState::Finished);
    assert!(node.is_stopped(false));
    assert!(
        !node.is_stopped(true),
        "an activity still playing is not idle"
    );

    let ticked = node.tick(&mut world, false, true);
    assert_eq!(ticked.steps, 1, "one dispatch, then out");
    assert!(world.walks.is_empty());
}
