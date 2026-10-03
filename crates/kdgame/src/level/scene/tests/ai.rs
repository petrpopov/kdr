//! Тесты сцены: мост к ИИ.

use super::*;

/// **Проверка 5 (KDR-113-редакция). Широкие места НЕ сузились — они переехали целиком.**
///
/// `sub_5B9540` шаг 2 ходит вторым лучом `sub_51FFD0`, третья маска
/// `[ДИЗ 0x52008B: mov dword ptr [ebp - 0x40], 0x3b0000]`. ⇒ сидящий в технике для этого
/// вопроса виден, в отличие от самой пули. KDR-113 снял дверь «дойдёт ли пуля» с
/// [`GameScene::ai_can_fire`] (у фабрики `sub_5B71A0` её нет): «прицелен» у ИИ теперь
/// отвечает цена+патроны, а вопрос линии в полном объёме — свойство [`Self::r6_line`]
/// и кандидатов [`Self::line_bodies_for_shot`], которыми живёт отказ на тело внутри
/// `attack::resolve_pull`.
///
/// ⛔ **КРАСНЕЕТ на реализации, где широкую кандидатку сузили до `0x10000`**: пассажир
/// перестал бы мешать линии — а он обязан быть виден и пешим, и сидящим в носителе.
#[test]
fn the_line_question_still_sees_a_passenger_because_its_mask_is_the_wide_one() {
    let Some((mut scene, bus)) = r6_h_house_with_a_bus() else {
        return;
    };
    let enemies = r6_enemy_people(&scene);
    let (shooter, target) = r6_shooting_pair(&scene, &enemies, &enemies).unwrap_or_else(|| {
        panic!(
            "СТЕНД НЕ СОБРАЛСЯ: среди {} врагов h_house не нашлось ни одной пары, \
                     по которой выстрел проходит. Проверять маску не на чем",
            enemies.len()
        )
    });
    let blocker = enemies
        .iter()
        .copied()
        .find(|&number| number != shooter && number != target)
        .expect(
            "СТЕНД НЕ СОБРАЛСЯ: на h_house нет ТРЕТЬЕГО врага, которого можно поставить \
                 помехой между стрелком и целью",
        );

    // «Прицелен» у ИИ — цена и патроны; тела и стены в ответ не входят.
    assert!(
        scene.ai_can_fire(shooter, target),
        "ai_can_fire меряет цену и патроны, линию он больше не спрашивает"
    );
    r6_block_the_line(&mut scene, shooter, target, blocker);
    assert!(
        scene.ai_can_fire(shooter, target),
        "тело на линии не должно менять ответ ai_can_fire -- у фабрики такого отказа нет"
    );
    assert!(
        !r6_line(&scene, shooter, target).is_clear(),
        "пеший посреди линии держит вопрос линии закрытым (широкая кандидатка)"
    );

    assert!(
        scene.debug_board_carrier(bus, blocker),
        "посадка не состоялась -- дальше мерили бы не маску"
    );
    assert!(
        !scene.bodies_on_map().any(|(number, _)| number == blocker),
        "узкая дверь обязана была потерять пассажира -- иначе проверка ниже ничего не значит"
    );
    assert!(
        !r6_line(&scene, shooter, target).is_clear(),
        "ИИ перестал замечать сидящего в технике: широкую кандидатку сузили до `0x10000`"
    );
}

/// **«пуля в стену».** Выстрел сквозь геометрию уровня СТАРТУЕТ — у фабрики
/// `sub_5B71A0` двери «дойдёт ли пуля» нет, вопрос линии решает полёт (`sub_5BA230` →
/// `sub_5B9540`): пуля умирает в стене, патрон израсходован, у цели ОЗ нетронуты. Именно
/// этого не хватало живому багу «Лорис не стреляет, топчется»: прежний гейт отказывал
/// очередь на геометрии, и патруль складывал ходы в цикл «отход — подойдем поближе».
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении**: `attack::resolve_pull` отвечал
/// `BlockedByGeometry`, `fire_between` возвращал `false` — выстрела нет вовсе.
#[test]
fn a_shot_through_the_level_geometry_starts_and_the_bullet_dies_in_it() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Лорис в тестовой посадке `real_h_house` не сажается (зона `loris1` вне тестового
    // набора записей), поэтому её роль исполняет настоящий patroller с настоящим стволом,
    // поставленный на её гекс 2567 — комната с ОДНОЙ дверью ([ДАН Spawn/h_house.txt: loris
    // ss_p; tests/logic_grid.rs: hex 2567]), игрок — снаружи.
    let loris = scene
        .body_numbers()
        .find(|&n| {
            scene.body(n).subteam == "police"
                && scene.body(n).health.is_some()
                && !scene.body(n).is_vehicle
        })
        .expect("h_house seats a police-subteam patroller");
    let victim = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игрока стоит Хакер");
    assert!(
        scene.debug_teleport_body(loris, 2567),
        "hex 2567 свободен для посадки -- комната Лорис на месте"
    );
    // Стенд-самопроверка: между комнатой Лорис и игроком — геометрия уровня.
    assert!(
        matches!(
            r6_line(&scene, loris, victim),
            shot::LineOfFire::BlockedByGeometry { .. }
        ),
        "стенд: между loris и игроком обязана быть стена -- иначе проверять нечего"
    );
    assert!(
        scene.ai_can_fire(loris, victim),
        "«прицелен» у ИИ измеряет цену и патроны -- стену он не видит"
    );
    scene.body_mut(loris).current_mp = Some(100);
    // Магазин заряжаем швом стенда R6: у посаженного ряды `(~ mac15c …)` счётчик может
    // быть не заведён, а «патрон израсходован» обязан быть наблюдаемым.
    assert!(
        r6_load_magazine(&mut scene, loris, 14),
        "СТЕНД НЕ СОБРАЛСЯ: стрелку #{loris} не удалось зарядить магазин"
    );
    let mag_before = r6_rounds_left(&scene, loris);
    let hp_before = scene.body(victim).health.as_ref().map(|h| h.current);
    assert!(
        scene.debug_fire_between(loris, victim),
        "выстрел сквозь стену обязан СТАРТОВАТЬ -- фабрика такой двери не имеет"
    );
    assert!(scene.debug_shot_playing(), "очередь пуль не завелась");
    scene.debug_finish_shot();
    let mag_after = r6_rounds_left(&scene, loris);
    assert!(
        mag_after
            .zip(mag_before)
            .is_some_and(|(after, before)| after < before),
        "пуля израсходована: {mag_before:?} -> {mag_after:?}"
    );
    assert_eq!(
        scene.body(victim).health.as_ref().map(|h| h.current),
        hp_before,
        "пуля умерла в стене -- у цели ОЗ нетронуты"
    );
}

/// M12 (P1-17): the `specops` regression, on the real level that produced it.
///
/// `AiSide::comparator_for` used to answer `None` for `patrol`/`patroltech` because the first
/// attempt to wire them handed the patrol predicate the naive `MP / mp_per_hex` disc, and
/// `h_house`'s `specops` walked twenty hexes out of the fight. This asserts the two halves of
/// what closed it, on the shipped data rather than on a fixture:
///
/// 1. the reserve really bites -- the walking radius is a small fraction of the move-range
///    budget the same body's overlay would draw;
/// 2. the route the patrol comparator picks is inside that radius, so no body can walk out of
///    the fight through this path however the predicate rates the cells.
///
/// [`Self::an_enemy_turn_shoots_the_player`](fn@an_enemy_turn_shoots_the_player) is the other
/// half of the same oracle: it fails the moment a patrol body repositions instead of firing.
#[test]
fn a_patrolling_body_is_held_near_the_fight_by_its_own_reserve() {
    let Some(scene) = real_h_house() else {
        return;
    };
    let patrols: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| {
            matches!(
                placement.behaviour,
                ai_table::Behaviour::Patrol | ai_table::Behaviour::PatrolTech
            ) && placement.movement.is_some()
        })
        .map(|(index, _)| index)
        .collect();
    assert!(
        !patrols.is_empty(),
        "h_house places `patrol` rows -- this test is pointless without them"
    );
    let target = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Player))
        .map(|(number, _)| number)
        .expect("h_house places a player body");

    let mut routed = 0;
    for body in patrols {
        let radius = scene.ai_walk_radius(body);
        let budget = i32::try_from(scene.body_budget_hexes(body)).unwrap_or(i32::MAX);
        let placement = scene.body(body);
        let mp = placement.current_mp.unwrap_or(0);
        let per_hex = placement
            .movement
            .as_ref()
            .expect("filtered on `movement.is_some()`")
            .mp_per_hex;
        let unit_inv = scene.unit_inv.expect("a real level loads unit_inv.txt");
        // The FIXED half of the reserve, which no fire-mode rung can hand back: a full sweep
        // plus a pose change. `8 + 7` on the shipped file, computed rather than spelled so the
        // assertion still means the same thing under a data overlay.
        let fixed = ai_node::angle_mp(std::f32::consts::TAU, unit_inv.turn_threshold_radians())
            + unit_inv.mps_for_pose_change;
        assert_eq!(fixed, 15, "the shipped unit_inv.txt reserves 8 + 7");
        assert!(
            radius >= 0 && radius <= (mp - fixed) / per_hex,
            "body #{body}: radius {radius} did not pay the fixed reserve \
                 (mp {mp}, per hex {per_hex}, reserve {fixed})"
        );
        assert!(
            radius < budget,
            "body #{body}: radius {radius} against a move-range budget of {budget}"
        );

        if let Some(path) =
            scene.ai_reposition_route(body, target, ai_node::HexComparatorKind::Patrol)
        {
            routed += 1;
            // A hex path may wind, but it cannot leave the disc the candidates came from: the
            // winner is a cell of `candidate_disc(current, radius)`, so its Chebyshev offset
            // from the start is bounded by the radius.
            let sealed = scene.sealed_grid.as_ref().expect("h_house has a grid");
            let start = sealed
                .coords(scene.body(body).hex)
                .expect("the body stands on a real cell");
            let end = sealed
                .coords(*path.last().expect("a non-empty route"))
                .expect("the winner is a real cell");
            let dx = i64::try_from(end.0).unwrap_or(0) - i64::try_from(start.0).unwrap_or(0);
            let dy = i64::try_from(end.1).unwrap_or(0) - i64::try_from(start.1).unwrap_or(0);
            assert!(
                dx.abs() <= i64::from(radius) && dy.abs() <= i64::from(radius),
                "body #{body} left its own disc: ({dx}, {dy}) against radius {radius}"
            );
        }
    }
    assert!(
        routed > 0,
        "no patrol body chose a cell at all -- the wiring would be untested"
    );
}

/// **(б): полиция целится во взломанного дрона НАПРЯМУЮ** — вопрос цели ИИ идёт
/// предикатом `sub_5767A0` (ключ стороны: `4` → литерал `"player"`, `2` → подкоманда), а не
/// сравнением подкоманд. `[ДАН]` `alignment.txt`: `police` перечисляет `player` во врагах,
/// поэтому после взлома (сторона 2→4, ключ `player`) бывшие свои видят дрон целью сами, без
/// группового зрения (`sub_5B4AC0`) — как в журнале владельца: hp 16→4→0 от полиции.
///
/// Краснеет на предикате по подкомандам: дрон с нестертым/стертым `subteam` там — «своя»
/// (`is_enemy("police", "police")` ложь), и цель ИИ не назначается никогда; групповое зрение
/// в [`GameScene::ai_target_for`] не входит.
#[test]
fn police_aim_at_the_hacked_drone_directly_not_only_through_the_group_answer() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    // Наблюдатель -- другое тело полиции с подкомандой (второй дрон), не сама цель.
    let observer = scene
        .bodies()
        .find(|(number, placement)| {
            *number != robot
                && turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement.subteam == "police"
        })
        .map(|(number, _)| number)
        .expect("h_house ставит нескольких роботов pt_p -> police [ДАН]");
    // Видимость строим сами, как в проверке группового зрения: юнит в сторону от цели,
    // глубоко внутри внутреннего радиуса обзора, где конус и стены не спрашиваются.
    let here = scene.body(robot).position;
    scene.body_mut(observer).position = [here[0] + 1.0, here[1], here[2]];
    assert_ne!(
        scene.ai_target_for(observer),
        Some(robot),
        "до взлома дрон для полиции -- своя подкоманда, цели быть не должно"
    );

    scene.debug_pin_combat_mode(Some(false));
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    stand_next_to(&mut scene, hacker, robot);
    assert!(scene.debug_hack(robot), "the hack must land");
    assert!(
        scene.hostile_between(observer, robot),
        "police -> player -- враги по alignment.txt [ДАН]; это и есть sub_5767A0"
    );
    assert_eq!(
        scene.ai_target_for(observer),
        Some(robot),
        "цель ИИ обязана прийти от предиката sub_5767A0 напрямую, а не от группы"
    );
}

/// M11-fix, audit `docs/audit/m6-combat.md` F6: the two conversions
/// [`GameScene::shot_from_rear`] exists for.
///
/// The predicate itself is pinned in `logic::facing`'s own tests; what is checked here is that
/// the SHOT SITE hands it the right things. Each assertion below fails on a different specific
/// mistake:
/// * swapping `muzzle`/`aim` (the direction would run target -> shooter, and every face-on shot
///   would count as a back shot),
/// * dropping `.to_radians()` (`120` degrees answers "not from behind", `120` RADIANS answers
///   the opposite -- `cos(120 deg) = -0.5` against `cos(120 rad) = +0.81`),
/// * dropping the normalization (the last pair: the same geometry answers differently when the
///   `z * z` term is fed a world-space delta instead of a unit direction).
#[test]
fn the_rear_flag_runs_muzzle_to_aim_in_degrees_and_on_a_unit_direction() {
    // Facing `0` is `logic::facing`'s sentinel: the body looks along -Y.
    let target = Vec3::new(0.0, 0.0, 0.0);
    let from_behind = Vec3::new(0.0, 5.0, 0.0);
    let from_the_front = Vec3::new(0.0, -5.0, 0.0);
    assert!(GameScene::shot_from_rear(0.0, from_behind, target));
    assert!(!GameScene::shot_from_rear(0.0, from_the_front, target));

    // Degrees, not radians.
    assert!(
        !GameScene::shot_from_rear(120.0, from_behind, target),
        "at 120 DEGREES the body has turned away from that line; only reading the number as \
             radians makes this a back shot"
    );

    // Unit direction, not a world-space delta: the shooter is 5 units behind and 4 units above.
    let steeply_behind = Vec3::new(0.0, 5.0, 4.0);
    assert!(
        GameScene::shot_from_rear(0.0, steeply_behind, target),
        "normalized this is dot 0.781 against z*z 0.390 -- a back shot; unnormalized it would \
             be dot 5 against z*z 16 and answer the opposite"
    );
}

/// P1-18: the levels whose shipped `Spawn/*.txt` carries an `r_bot` row -- measured with
/// `grep -l r_bot`, which answers exactly these seven (`ai.txt` being the behaviour table
/// itself, not a level). More than one because the first that LOADS is the one that matters and
/// naming a single map would make this test hostage to that map's own loader debts.
const REPAIR_BOT_LEVELS: &[&str] = &["factory", "service", "science", "radar", "sewer", "reactor"];

/// **P1-18: the repair bot fires.** The acceptance criterion of this task, on shipped data.
///
/// Until this commit `bot_repair_shot` answered `false` for every body in the game, on the
/// reading that a shot needs a target and `sub_5B71F0` has none this port could supply. The
/// bytes say the opposite: `sub_5B71F0` builds its target descriptor from the SHOOTER's own
/// entity id (`0x5b72f0 push esi`, `esi = [ebp+8]`), so the pull genuinely has no target and the
/// missing piece was a TYPE ([`ShootTarget`]), not a subsystem.
///
/// Three things are pinned, and each one would have been green on its own before:
///
/// 1. the seam the node actually calls returns `true` and leaves a pull running;
/// 2. that pull asks for the same clips a real shot does -- `Shoot`, then `ShootRecoil` per
///    round -- which is the only thing a player can SEE of it;
/// 3. **nobody's health moves.** A point shot that quietly went through the body pipeline would
///    pass (1) and (2) and be a fabrication; this is the assertion that says it did not.
#[test]
fn a_shipped_repair_bot_really_fires_and_damages_nobody() {
    let mut found = None;
    for name in REPAIR_BOT_LEVELS {
        let Some(scene) = real_level(name) else {
            // No game directory at all -- the same silent skip every other real-data test takes.
            return;
        };
        let repair_bot = scene
            .body_numbers()
            .find(|&body| matches!(scene.body(body).behaviour, ai_table::Behaviour::RepairBot));
        if let Some(body) = repair_bot {
            found = Some((scene, body, *name));
            break;
        }
    }
    let (mut scene, body, level) = found.expect(
        "one of the shipped r_bot levels must place a repair bot, or this test measures nothing",
    );
    // `tech.txt`'s `repair_bot` row carries `weapons/hcyber` and `24,energy`, so `sub_4714D0`
    // has something to answer with. A row that did not would be a DATA answer, and saying so
    // beats a green test that proves nothing.
    assert!(
        GameScene::body_weapon(scene.body(body), &scene.item_tables).is_some(),
        "{level}: the repair bot's own tech row must carry a weapon"
    );
    let before: Vec<Option<i32>> = scene
        .bodies()
        .map(|(_, placement)| placement.health.map(|health| health.current))
        .collect();
    scene.body_mut(body).current_mp = Some(500);

    assert!(
        AiWorld::bot_repair_shot(&mut scene, body),
        "{level}: body {body} is an r_bot with a weapon -- `sub_5B71F0` must take the shot"
    );
    assert!(
        scene.debug_shot_playing(),
        "a point shot is an activity like any other and must outlive its factory"
    );
    let played = scene.debug_finish_shot();
    assert!(!scene.debug_shot_playing(), "...and must finish");

    assert!(
        played.iter().all(|&(index, _)| index == body),
        "the repair bot animates itself and nobody else: {played:?}"
    );
    let actions: Vec<Action> = played.iter().map(|&(_, action)| action).collect();
    assert_eq!(
        actions.first(),
        Some(&Action::Shoot),
        "anim code 12 first, exactly as at a body: {actions:?}"
    );
    assert!(
        actions.contains(&Action::ShootRecoil),
        "anim code 13 -- the shot itself, once per round: {actions:?}"
    );

    let after: Vec<Option<i32>> = scene
        .bodies()
        .map(|(_, placement)| placement.health.map(|health| health.current))
        .collect();
    assert_eq!(
        before, after,
        "{level}: a point shot has no target entity and must take nobody's health"
    );

    // ...and the body really does reach the AI as the class whose node makes that call. Without
    // this the test would prove a seam nothing routes to.
    assert_eq!(
        AiWorld::sense(&scene, body).civilian,
        Some(ai_turn::CivilianBehaviour::Bot {
            kind: ai_bot::BotKind::Repair
        }),
        "{level}: body {body} must reach `BotNode` as an r_bot"
    );
}

/// y-координата центра гекса -- для пробы зерна в KDR-113.
fn hex_center_y(scene: &GameScene, hex: usize) -> Option<f32> {
    scene
        .grid
        .as_ref()
        .and_then(|grid| grid.hexes.get(hex))
        .map(|cell| cell.center[1])
}

/// Ход, прерванный на замечании, обязан пересняться и кончиться выстрелом.
///
/// Форма хода 14 из `td.log` владельца (второй запуск, `h_house`): Лорис (`spawnz(loris)`,
/// `ai.txt` `ss_p` = `patrol`) идёт свою патрульную ногу, ПОСРЕДИ ноги живой глаз замечает
/// игрока — ходьба останавливается, маршрут гибнет — и её узел должен получить код 5
/// («увидел нового врага»), переснять ход и выстрелить В ТОМ ЖЕ ХОДЕ
/// (`[ДИЗ] sub_59CEB0`/`sub_5A00D0`: коды 4/5 -> фаза 1; `sub_5C0F20` -> `sub_5AEB10(5,…)`).
///
/// До правки тело уже помечено «отходившим» в момент постановки ноги
/// (`AiSide::act`, патрульная ветка), замечание до узла не доходит, выстрела нет — тест
/// красный ровно на поведении из лога владельца.
///
/// Расстановка: кампания без триггеров (`install_triggerless_campaign`), игрок за стенкой
/// верхней этажки (hex 2482, z 0.79) — из стартового конуса Лорис не виден (проверено
/// прогоном: в начале хода `0 see a target`), но вся её нога южнее стенки (y < 19.2) видит
/// его. Второй патрульный (`specops_1`, дальний угол) с БОЛЬШИМ номером держит ход стороны
/// живым, пока нога Лорис играет, — как drone_1 и controller #8 в логе. Зерно подбирается
/// пробой до хода (одинаковый код `ai_patrol_draw`, сцена ещё не тикает), чтобы её нога
/// гарантированно зашла в комнату к игроку; после пробы генератор ставится заново.
#[test]
fn loris_patrol_walk_interrupted_by_a_sighting_fires_within_the_same_turn() {
    install_triggerless_campaign();
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let frame = std::time::Duration::from_millis(16);

    let loris = scene.debug_spawn_at("loris", 2567);
    assert_ne!(loris, 0, "spawnz(loris) must seat her");
    assert_eq!(
        scene.body(loris).behaviour,
        ai_table::Behaviour::Patrol,
        "the ambush row is a patrol one, or this test measures the wrong class"
    );
    let player = scene
        .body_numbers()
        .find(|&body| scene.body(body).sys_name == "player")
        .expect("h_house has the player");
    scene.debug_teleport_body(player, 2482);
    let rear = scene.debug_spawn_at("specops_1", 360);
    assert_ne!(rear, 0, "the rear patroller must seat");
    scene.debug_pin_combat_mode(Some(true));
    if let Some(health) = scene.body_mut(player).health.as_mut() {
        health.current = 9999;
    }
    let drone = scene
        .body_numbers()
        .find(|&body| scene.body(body).sys_name == "patrol_drone")
        .expect("h_house carries patrol drones");
    // Проба зерна: тот же код расстановки, сцена ещё не тикала, потребление генератора
    // не важно -- перед ходом зерно ставится заново. Нога обязана привести её в комнату
    // игрока (южнее стенки), иначе замечания не будет вовсе.
    let chosen = (1..=500u32)
        .find(|&seed| {
            scene.rng = crate::logic::rng::Lehmer::new(seed);
            let _ = scene.ai_patrol_draw(drone);
            scene
                .ai_patrol_draw(loris)
                .and_then(|draw| hex_center_y(&scene, draw))
                .is_some_and(|y| y < 19.0)
        })
        .unwrap_or_else(|| panic!("no seed sends her leg into the player's room in 500"));
    scene.rng = crate::logic::rng::Lehmer::new(chosen);

    // Никто не видит игрока в начале хода -- иначе тест стрелял бы без замечания.
    assert_eq!(
        AiWorld::sense(&scene, loris).target,
        None,
        "the arrangement must hide the player at turn start"
    );

    let mut side =
        ai_turn::AiSide::new(i32::try_from(turn::Side::Enemy.code()).expect("a side code fits"));
    side.begin_turn();
    let mut frames = 0;
    loop {
        let ticked = AiWorld::in_combat(&scene)
            .then(|| side.tick(&mut scene))
            .expect("the gate was just forced open");
        let fired_at_player = scene.debug_shot_shooter() == Some(loris)
            && scene.debug_shot_target() == Some(ShootTarget::Body(player));
        if fired_at_player {
            return; // её ход кончился выстрелом -- то, чего требует оригинал
        }
        scene.tick(frame, &mut ctx);
        frames += 1;
        if ticked.done {
            break;
        }
        assert!(frames < 24000, "the side never played out");
    }
    panic!(
        "the sighting stopped her leg ({frames} frames) but her turn ended without a shot \
             -- the interrupt never reached her node"
    );
}

/// Приёмка аудита §2.3 (`2026-09-12-ai-inventory-finish.md`): `sub_5B54A0`
/// выбирает ИНДЕКС общим генератором уровня. То же зерно — тот же розыгрыш, и кандидат по
/// этому индексу один и тот же: кандидаты живут в ПОРЯДКЕ ХРАНЕНИЯ, без HashSet/сортировки,
/// переставляющих элементы между зерном и выборкой.
#[test]
fn patrol_draw_with_the_same_seed_redraws_the_same_cell() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let body = scene
        .body_numbers()
        .find(|&body| scene.body_budget_hexes(body) > 0)
        .expect("CIVIL_LEVEL must carry a body with move points");

    let draws: Vec<Option<usize>> = (1..=8)
        .map(|seed| {
            scene.rng = Lehmer::new(seed);
            let first = scene.ai_patrol_draw(body);
            // Тот же зерно заново: ответ обязан совпасть клетка в клетку.
            scene.rng = Lehmer::new(seed);
            assert_eq!(
                scene.ai_patrol_draw(body),
                first,
                "зерно {seed}: тот же розыгрыш — та же клетка"
            );
            first
        })
        .collect();
    // Кандидатов у живого тела много, а розыгрыш — именно ИНДЕКС: восемь зёрен обязаны
    // дать больше одной клетки (для сортированного/хэшированного набора с фиксированным
    // отображением значения в жребий это тоже бы выполнялось, но вместе с проверкой
    // scan-порядка в `candidate_disc` контракт «индекс в порядке хранения» закрыт с двух
    // сторон).
    assert!(
        draws
            .iter()
            .filter_map(|d| *d)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            > 1,
        "восемь зёрен дали одну клетку — жребий не индексный: {draws:?}"
    );
}

/// A trading bot's zone is the disc `sub_5B47D0(home, 10)` on a real grid -- non-empty, centred
/// on where the body stands, and NOT the whole map.
#[test]
fn a_shipped_trading_bot_gets_a_real_zone_around_where_it_stands() {
    let Some(scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let Some(body) = scene
        .body_numbers()
        .find(|&body| matches!(scene.body(body).behaviour, ai_table::Behaviour::TradingBot))
    else {
        panic!("{CIVIL_LEVEL} must carry a t_bot row");
    };
    let home = AiWorld::bot_home_cell(&scene, body).expect("a placed body has a cell");
    assert_eq!(home, scene.body(body).hex);
    let zone = ai_bot::BotZone {
        home,
        radius: ai_bot::TRADING_ZONE_RADIUS,
    };
    let cells = scene.bot_zone_cells(zone);
    assert!(!cells.is_empty(), "the disc must land on the grid");
    assert!(
        cells.contains(&home),
        "and must contain the cell it is centred on"
    );
    let total = scene.grid.as_ref().map_or(0, |g| g.width * g.height);
    assert!(
        cells.len() < total,
        "a radius-10 disc is not the whole map ({} of {total})",
        cells.len()
    );
    assert!(
        AiWorld::bot_target_in_zone(&scene, body, body, zone),
        "the bot itself stands inside its own zone"
    );
}

/// Подходная клетка бота — СВОБОДНАЯ клетка РЯДОМ с целью, не сама цель, и маршрут
/// к ней строится. Именно на этом горел дефект
/// `docs/bugs/2026-08-19-bot-walks-into-the-occupied-cell.md`: прежний ответ «клетка самой
/// цели» не имел маршрута никогда, `walk_to` отвечал `false`, узел садился в отдых, ход
/// пропадал. Замер того раунда: все 15 пар «бот — видимая цель» на этой карте — маршрут в
/// клетку цели НЕТ, в свободные соседние ЕСТЬ; здесь те же пары меряются швом целиком.
#[test]
fn a_bots_approach_cell_is_a_free_ring_cell_of_the_target_and_a_route_reaches_it() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
    let bots = bots_of(&scene);
    assert!(!bots.is_empty(), "{CIVIL_LEVEL} must carry bot rows");
    let occupancy = scene.occupancy_by_hex();

    let mut pairs = 0;
    for bot in bots {
        let Some(seen) = scene.visible_bodies(bot) else {
            continue;
        };
        for target in seen {
            let Some(cell) = AiWorld::bot_approach_cell(&mut scene, bot, target) else {
                panic!("волна обязана упереться в видимое тело {target}");
            };
            let target_hex = scene.body(target).hex;
            assert_ne!(
                cell, target_hex,
                "подходная клетка — не клетка самой цели (тот самый дефект)"
            );
            assert_ne!(
                occupancy.get(cell).copied().flatten(),
                Some(target as u32),
                "клетка {cell} занята целью"
            );
            let grid = scene.grid.as_ref().expect("{CIVIL_LEVEL} has a grid");
            let (tx, ty) = grid.coords(target_hex).expect("hex of a placed body");
            assert!(
                (0..crate::logic::grid::EDGES).any(|dir| grid.neighbour(tx, ty, dir) == Some(cell)),
                "клетка {cell} — не сосед цели {target_hex}: записана не frontier-клетка"
            );
            assert!(
                scene.ai_patrol_path(bot, cell).is_some(),
                "маршрут к подходной клетке {cell} не строится — ход опять потерян"
            );
            pairs += 1;
        }
    }
    assert!(
        pairs > 0,
        "нужна хотя бы одна пара «бот — видимая цель», иначе тест меряет пустоту"
    );
}

/// `sub_5A44A0` against a real level: a landing shot raises "в меня стреляли" on its target and
/// on every body within `NEAR_MISS_RADIUS` of the impact, remembers the SHOOTER's cell, and
/// never touches the shooter itself.
#[test]
fn a_landing_shot_raises_the_shot_at_flag_on_the_bodies_near_it() {
    let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
    // `R4a1`: номер тела — это номер слота реестра, а первый выдаваемый слот — `1`
    // (`[ДИЗ 0x516EB7: mov eax, 1]`). Прежде здесь стоял `0`.
    let shooter = 1_usize;
    let target = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) != turn::side_of_team(&scene.body(shooter).team)
        })
        .map(|(number, _)| number)
        .expect("a shipped level has more than one side");
    let impact = scene.body(target).position;
    let shooter_hex = scene.body(shooter).hex;

    scene.note_shot_landed(shooter, impact, Some(target));

    assert_eq!(
        scene.body(target).shot_at_from,
        Some(shooter_hex),
        "the target notices whatever the distance, and remembers WHERE the shot came from"
    );
    assert_eq!(
        scene.body(shooter).shot_at_from,
        None,
        "`sub_5B5450(owner) != a2` -- a body never reports itself"
    );
    for (index, placement) in scene.bodies() {
        if index == shooter || index == target {
            continue;
        }
        let near = distance3(placement.position, impact) < NEAR_MISS_RADIUS;
        assert_eq!(
            placement.shot_at_from.is_some(),
            near,
            "body {index} at {:.2} units from the impact",
            distance3(placement.position, impact)
        );
    }
    // The radius is the engine's, and it is not "everybody": a shipped level is far wider than
    // five units, so somebody must have been left out.
    assert!(
        scene
            .bodies()
            .any(|(_, placement)| placement.shot_at_from.is_none()),
        "a 5.0-unit radius that caught the whole level would not be a radius"
    );
}

/// `sub_596A40` against a real level: spotting an enemy tells the ALLIES within `ALERT_RADIUS`
/// and nobody else -- not the other side, and not the caller.
#[test]
fn spotting_an_enemy_reports_it_to_the_allies_within_the_alert_radius() {
    let Some(mut scene) = real_level(ASSAULT_LEVEL) else {
        return;
    };
    // The body with the most same-side neighbours nearby, so the broadcast has an audience.
    let side_of = |scene: &GameScene, body: usize| turn::side_of_team(&scene.body(body).team);
    let speaker = scene
        .body_numbers()
        .max_by_key(|&body| {
            scene
                .bodies()
                .filter(|&(index, placement)| {
                    index != body
                        && turn::side_of_team(&placement.team) == side_of(&scene, body)
                        && distance3(placement.position, scene.body(body).position) <= ALERT_RADIUS
                })
                .count()
        })
        .expect("a shipped level has bodies");
    let enemy = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) != side_of(&scene, speaker))
        .map(|(number, _)| number)
        .expect("a shipped level has more than one side");
    let enemy_hex = scene.body(enemy).hex;
    let origin = scene.body(speaker).position;
    let speaker_side = side_of(&scene, speaker);

    scene.alert_allies(speaker, enemy, ALERT_RADIUS);

    let mut told = 0_usize;
    for (index, placement) in scene.bodies() {
        if index == speaker {
            assert_eq!(
                placement.reported_enemy_at, None,
                "`v10 != a2` -- the caller is skipped"
            );
            continue;
        }
        let expected = turn::side_of_team(&placement.team) == speaker_side
            && !placement.is_gone()
            && distance3(placement.position, origin) <= ALERT_RADIUS;
        assert_eq!(
            placement.reported_enemy_at.is_some(),
            expected,
            "body {index} at {:.2} units, side {:?}",
            distance3(placement.position, origin),
            turn::side_of_team(&placement.team)
        );
        if expected {
            assert_eq!(placement.reported_enemy_at, Some(enemy_hex));
            told += 1;
        }
    }
    assert!(
        told > 0,
        "the broadcast must reach somebody, or it proves nothing"
    );
    // And it is a RADIUS, not a side-wide announcement.
    assert!(
        scene.bodies().any(|(index, placement)| index != speaker
            && turn::side_of_team(&placement.team) == speaker_side
            && placement.reported_enemy_at.is_none()),
        "a 22.0-unit radius that reached every ally on a shipped level would not be a radius"
    );
}
