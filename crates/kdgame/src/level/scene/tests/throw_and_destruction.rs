//! Тесты сцены: броски, разрушения, взлом.

use super::*;

/// Читатель дневника в ленте справа. Вход в уровень зажигает `strigger
/// start_game`, чей акт открывается тремя `addrec`; каждый `addrec` — это два `Diary::Add`
/// с инкрементом счётчика (`sub_52C780` → `sub_57CBF0`), и кадровая ветка игровой формы
/// (`GameFormImp::Do`, `sub_569F30`, опрос каждые 0.35 c) печатает в ленту строку
/// `gf_journal_updated` («В журнал добавлена запись», `str_res.txt:104`). Разведка:
///
/// ⛔ Краснеет на реализации без опроса (записи видны только в логе) и на «пишем каждый
/// кадр» (второй прогон кадров без новых `addrec` надует ленту дубликатами).
#[test]
fn entering_a_level_posts_the_journal_line_once_and_not_twice() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let want = scene.strings.get("gf_journal_updated").to_owned();
    assert!(
        !want.is_empty(),
        "gf_journal_updated обязан резолвиться из str_res shipped-данных"
    );

    // Кадры кампании: старт-сцена с её тремя addrec доигрывает первые же тики. Часы уровня
    // (`set_clock_seconds`, шов теста ≙ `dword_70D960`) идут — опрос срабатывает, когда
    // `clock` переваливает очередной `+0.35 c`, как у `sub_569F30`.
    for frame in 0..40 {
        scene.set_clock_seconds(frame as f32 * 0.1);
        scene.debug_pump_campaign(std::time::Duration::from_millis(100));
    }
    assert!(
        scene.messages.contains(&want),
        "в ленте нет «{want}», хотя addrec стартовой сцены прошёл; лента: {:?}",
        scene.debug_messages()
    );

    // Без новых записей дневника строка не повторяется.
    for frame in 40..50 {
        scene.set_clock_seconds(frame as f32 * 0.1);
        scene.debug_pump_campaign(std::time::Duration::from_millis(100));
    }
    let seen = scene.messages.iter().filter(|line| **line == want).count();
    assert_eq!(
        seen, 1,
        "строка «{want}» должна появиться один раз, а не на каждый опрос"
    );

    // W1 ≙ cue 27 (`journal_was_updated` → `interface/j_update`) из той же головы
    // `sub_569F30`: один раз НА СМЕНУ ШТАМПА, вместе со строкой ленты, и не чаще.
    let cues = scene
        .debug_ui_cue_log()
        .iter()
        .filter(|cue| **cue == "sounds/interface/j_update.wav")
        .count();
    assert_eq!(
        cues,
        1,
        "журнальный cue звучит один раз на смену штампа; журнал cue: {:?}",
        scene.debug_ui_cue_log()
    );
}

/// 2026-08-14 ≙ `ThingThrowManager` (`sub_5AE600`): **a throw leaves with the ACTIVE item
/// filtered by mask `772`**, not with whatever the hands hold.
///
/// Three states of one body on a shipped level, and the mutant each one kills:
///
/// * the quick-access cursor stands on a BACKPACK grenade → THAT slot is what flies. Kills
///   «the throw still reads slot 3», the state the owner saw: the panel drew the grenade and
///   nothing could throw it.
/// * the active item is a WEAPON → no throw at all, and the grenade in the hands is still in
///   the hands afterwards. Kills «the hands are a fall-back», the state where this port threw
///   and the original would have fired.
/// * the flag is down and the grenade is in the hands → still thrown. Kills a fix that reads
///   only the backpack cursor.
#[test]
fn a_throw_leaves_with_the_active_item_not_with_the_hands() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let thrower = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
                && placement.dexterity.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with people.txt stats");
    assert!(
        scene.item_tables.grenades.contains_key("handy_grenade"),
        "grenades.txt must carry handy_grenade, or nothing here can be thrown"
    );
    // One unit away: inside every shipped grenade's reach, so the arithmetic never becomes the
    // reason a phase fails.
    let aim = {
        let at = scene.body(thrower).position;
        [at[0] + 1.0, at[1], at[2]]
    };
    // The blast reaches the thrower (`sub_401760` skips nobody) and the shipped `player` has 20
    // HP, so a `handy_grenade` at its own feet kills it -- and a corpse both refuses the next
    // throw and DROPS the very slots this test reads. An HP pool nothing here can empty is
    // fixture, not physics: what is under test is which slot leaves the storage.
    let healths: Vec<(usize, _)> = scene
        .bodies()
        .map(|(number, placement)| (number, placement.health))
        .collect();
    let heal = |scene: &mut GameScene| {
        for &(number, health) in &healths {
            scene.body_mut(number).health = health;
        }
        scene.body_mut(thrower).health = Some(crate::logic::health::Health::full(100_000));
    };
    let gun = || carried::Carried::Weapon {
        weapon: "du".to_owned(),
        ammo: Some("standart_shell".to_owned()),
        rounds: Some(5),
    };
    let stock = |scene: &mut GameScene, items: &[(usize, carried::Carried)]| {
        let mut storage = crate::logic::death::Inventory::<carried::Carried>::new();
        storage.grow_to(27);
        for (slot, item) in items {
            storage.place(*slot, item.clone());
        }
        scene.body_mut(thrower).inventory = storage;
    };
    let slot_of =
        |scene: &GameScene, slot: usize| scene.body(thrower).inventory.slot(slot).cloned();

    // 1. Gun in the hands, grenade at slot 24, cursor ON the grenade.
    stock(
        &mut scene,
        &[
            (3, gun()),
            (24, carried::Carried::Grenade("handy_grenade".to_owned())),
        ],
    );
    scene.body_mut(thrower).fast_access = true;
    scene.body_mut(thrower).fast_access_slot = Some(24);
    heal(&mut scene);
    assert!(
        scene.debug_throw_between(thrower, aim),
        "`sub_516A10(inv, 772)` answers slot 24 and `sub_5AE600` throws it"
    );
    // Предмет снимается с хранения в КАДРЕ БРОСКА (`sub_5BE6C0`), не в кадре
    // клика — доигрываем активность до конца.
    scene.debug_finish_throw();
    assert_eq!(
        slot_of(&scene, 24),
        None,
        "the grenade UNDER THE CURSOR is the one that left the storage"
    );
    assert_eq!(
        slot_of(&scene, 3),
        Some(gun()),
        "and the hands, which nothing threw, are untouched"
    );

    // 2. Grenade in the hands, gun at slot 22, cursor ON the gun: no throw whatever.
    stock(
        &mut scene,
        &[
            (3, carried::Carried::Grenade("handy_grenade".to_owned())),
            (22, gun()),
        ],
    );
    scene.body_mut(thrower).fast_access = true;
    scene.body_mut(thrower).fast_access_slot = Some(22);
    heal(&mut scene);
    assert!(
        !scene.debug_throw_between(thrower, aim),
        "the active item is a weapon, so mask 772 answers nullptr and the throw returns early"
    );
    assert_ne!(
        slot_of(&scene, 3),
        None,
        "the grenade in the HANDS must not have been thrown -- that is the old bug, and the \
             original would have fired the gun the cursor stands on"
    );
    assert_eq!(
        slot_of(&scene, 3),
        Some(carried::Carried::Grenade("handy_grenade".to_owned())),
        "and it is still the same grenade"
    );

    // 3. Flag DOWN, grenade in the hands: the old behaviour, unbroken -- `0x516A81` makes the
    // hands the lowered flag's own answer.
    stock(
        &mut scene,
        &[(3, carried::Carried::Grenade("handy_grenade".to_owned()))],
    );
    scene.body_mut(thrower).fast_access = false;
    scene.body_mut(thrower).fast_access_slot = None;
    heal(&mut scene);
    assert!(
        scene.debug_throw_between(thrower, aim),
        "with the flag down the active item IS slot 3"
    );
    // Предмет снимается в КАДРЕ БРОСКА, не клика (как в сценарии 1) — доигрываем.
    scene.debug_finish_throw();
    assert_eq!(
        slot_of(&scene, 3),
        None,
        "and the grenade left the hands the way it always did"
    );
}

/// M11-fix wave 3 (audit F2): a THROWN GRENADE reaches live bodies through the real scene.
///
/// This is the test the arithmetic ones could not be, and the reason the audit called
/// `blast`/`grenade`/`explosion` unreachable: all three were oracle-verified and no running
/// game ever called any of them. It goes through `GameScene::throw_between` -- the same method
/// the `V` key and the AI's own `fire_between` reach -- on a shipped level, with a shipped
/// `grenades.txt` row.
#[test]
fn a_thrown_grenade_takes_health_off_the_bodies_around_it() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let thrower = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with people.txt stats");
    let victim = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Enemy)
                && placement.health.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places an enemy with an HP pool");
    assert_ne!(thrower, victim);

    // Stand the victim one unit from the thrower, well inside every shipped grenade's `range`
    // and inside every body's throw reach -- the geometry of the shipped level is not the
    // thing under test here.
    let at = scene.body(thrower).position;
    scene.body_mut(victim).position = [at[0] + 1.0, at[1], at[2]];

    // Put a shipped grenade in the thrower's hands. `handy_grenade` is `range 4`,
    // `basic_dmg 30 strike` -- the row `explosion::Blast::from_grenade`'s own test spells out.
    assert!(
        scene.item_tables.grenades.contains_key("handy_grenade"),
        "grenades.txt must carry handy_grenade"
    );
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));

    // `R4c`: обоим даётся запас, которого взрыв не выберет. Меряется здесь «урон дошёл», а
    // не «убило»; а погибшее тело смерть теперь СНИМАЕТ из общего списка
    // (`[ДИЗ 0x518C28..0x518C63]`), и спрашивать его здоровье после броска было бы не у кого.
    for body in [thrower, victim] {
        scene.body_mut(body).health = Some(health::Health::full(100_000));
    }
    let before = scene
        .body(victim)
        .health
        .expect("a person has an HP pool")
        .current;
    let aim = scene.body(victim).position;
    assert!(
        scene.debug_throw_between(thrower, aim),
        "the throw must happen"
    );
    // Взрыв больше не в кадре броска — активность доигрывает до детонации.
    scene.debug_finish_throw();

    let after = scene
        .body(victim)
        .health
        .expect("a person has an HP pool")
        .current;
    assert!(
        after < before,
        "the blast must have reached the body next to it: {before} -> {after}"
    );
    // The grenade left the hand -- `sub_5BE6C0` pulls it out of the storage as its first act.
    assert!(
        carried::grenade_slot(&scene.body(thrower).inventory).is_none(),
        "a thrown grenade must leave the thrower's hands"
    );
    // ...and the thrower, standing one unit from the blast, is inside it too: nothing in
    // `sub_401760` skips the entity that threw.
    let thrower_hp = scene.body(thrower).health.expect("a person has an HP pool");
    assert!(
        thrower_hp.current < thrower_hp.max,
        "a grenade at your own feet hurts you: {thrower_hp:?}"
    );
}

/// The one runtime door trigger recon found: `sub_430BD0` (the explosion's damage function) is
/// the ONLY caller of `Entity::ForceOpen` (`sub_4368E0`) in the whole binary.
///
/// Asserted on the grid the pathfinder reads, on a shipped level, on a shipped door: before
/// the blast the door's hexes are walled, after it they are not, and the effect is idempotent
/// (`byte(base+400)`).
#[test]
fn a_grenade_next_to_a_shipped_door_blows_it_open() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let thrower = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with people.txt stats");

    // A real door of a real map, and its real hexes. `door4`, not `edoor`: `EDoor`'s two
    // `h_house` blocks both carry `DynamicManeuverability:0`, so the engine never makes it a
    // door at all (`doors::DoorCells`), and picking it here was picking by name instead of by
    // flag. `door2` and `door05` would do as well.
    let door = "door4";
    let cells = scene.doors.cells().cells(door).to_vec();
    assert!(!cells.is_empty(), "h_house names `{door}` on its grid");
    let blocked = |scene: &GameScene| {
        let grid = scene.sealed_grid.as_ref().expect("h_house has a grid");
        cells
            .iter()
            .filter(|&&(x, y)| {
                grid.hex(x, y)
                    .is_some_and(|hex| hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD))
            })
            .count()
    };
    assert!(blocked(&scene) > 0, "a shut door blocks something");
    assert_eq!(scene.doors.get(door).map(|door| door.open), Some(false));

    // Stand the thrower on the door's own hex so the blast certainly reaches it, and hand him
    // the shipped `handy_grenade` (`range 4`).
    let centre = scene
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.hex(cells[0].0, cells[0].1))
        .expect("the door hex exists")
        .center;
    scene.body_mut(thrower).position = centre;
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
    assert!(
        scene.debug_throw_between(thrower, centre),
        "the throw lands"
    );
    // Детонация отложена до конца полёта.
    scene.debug_finish_throw();

    assert_eq!(
        blocked(&scene),
        0,
        "the blast opened every edge of the door"
    );
    let state = scene.doors.get(door).expect(door);
    assert!(state.open && state.forced);
    // ...and it opened the doors it REACHED, not every door on the map: a radius test that
    // did nothing would open all of them, which is the failure this pins.
    let opened = scene
        .doors
        .cells()
        .names()
        .filter(|name| scene.doors.get(name).is_some_and(|door| door.open))
        .count();
    assert!(
        opened < scene.doors.len(),
        "{opened} of {} doors opened -- a 4-unit blast must not reach the whole map",
        scene.doors.len()
    );

    // ...and a second blast changes nothing: `sub_4368E0` returns early once `+400` is set.
    // Точка второго взрыва = точка РЕАЛЬНОЙ детонации (двери меряются по 3D,
    // и посадка параболы не обязана совпадать с центром гекса по высоте).
    let grid = scene
        .sealed_grid
        .as_mut()
        .expect("grid")
        .door_edges_mut()
        .clone();
    let blast = explosion::Blast {
        point: scene
            .debug_last_blast_point()
            .expect("the throw detonated and recorded its blast point"),
        radius: 4.0,
        damage: [(0, 0.0); crate::logic::explosion::DAMAGE_ENTRIES],
    };
    scene.blow_doors_open(&blast);
    assert_eq!(
        scene.sealed_grid.as_ref().expect("grid").hexes,
        grid.hexes,
        "a door already forced is not written again"
    );
}

/// ЗАКРЕПЛЕНИЕ отказа (порт уже равен оригиналу): клик в режиме взлома по контейнеру —
/// «Нельзя взломать», как `[ДИЗ 0x562040]` для любой НЕ-сущности. Бит H кликом снимается
/// (`sub_568FB0`), хранилище не открывается.
#[test]
fn a_hack_mode_click_on_the_atm_is_refused_like_the_original() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    let _hacker = a_player_hacker_at_the_atm(&mut scene, 75);
    scene.debug_set_frame_size(1280, 720);
    let atm_hex = scene
        .object_hex("bmachine")
        .expect("BMachine на china_town");

    scene.toggle_hack_mode();
    assert!(scene.debug_hack_mode(), "sub_56B700 raised the bit");
    scene.debug_set_cursor_hex(Some(atm_hex));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        CursorManager::Hack,
        "модификатор H сильнее классификации цели (sub_573468)"
    );

    scene.handle_tactical_click();
    assert!(
        !scene.debug_hack_mode(),
        "клик в hack-режиме снимает бит (sub_568FB0)"
    );
    assert_eq!(
        scene.debug_messages().last().map(String::as_str),
        Some(scene.strings.get("gf_no_ent_4_hack")),
        "контейнер -- не сущность: «Нельзя взломать» (gf_no_ent_4_hack)"
    );
    assert!(
        scene.debug_ground_descriptions().is_empty(),
        "отказ hack-режима ничего не вскрывает"
    );
}

/// Далёкого робота хакер СНАЧАЛА ОБХОДИТ НОГАМИ, и только дойдя — взламывает.
///
/// ≙ `sub_56AE20` состояние `2`: слот 4 (`sub_56DA70`) видит, что цель не вплотную, слот 1
/// (`sub_5683A0`) строит `MoveActivity` до клетки из таблицы поля проходимости, и по её концу
/// `sub_570460` доводит действие. Разбор — [`crate::logic::hack::needs_approach`].
///
/// ⛔ **Замер владельца на живой игре 2026-08-29** и есть повод этой проверки: «хакер не
/// подбегает к роботу, стоит на месте, очки тратятся только на взлом». Порт отказывал в
/// подходе по неверному чтению таблицы `dword_70FFD0`.
///
/// Проверено МУТАЦИЕЙ: если `hack_body_inner` вернуть прежний отказ вместо
/// `start_hack_approach`, первый же `assert` краснеет — робот остаётся чужим и ходьбы нет.
#[test]
fn a_far_robot_is_walked_up_to_before_the_roll() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some((hacker, robot)) = a_hacker_and_a_robot(&scene) else {
        panic!("h_house ships patrol_drone/cyber_spider rows");
    };
    scene.debug_pin_combat_mode(Some(false));
    // В оригинале подход ходока прерывается на первом же НОВОМ враге в поле
    // зрения (гейт `OpponentViewDrv`/`ReactionDrv`, спека KDR-83), а полиция h_house
    // (`controller_w_n`, метка `p_p` → подкоманда `police`) открывается по дороге. Само
    // прерывание меряют `logic_walk_interrupt.rs` и сценарий
    // `kdr83_walk_interrupt.kdr`; здесь проверяется механика подхода, поэтому полиция на
    // время проверки нейтральна и ходьба доходит.
    scene.debug_set_relation(
        alignment::PLAYER_FACTION,
        "police",
        alignment::Relation::Neutral,
    );
    scene.select(hacker);
    scene.body_mut(hacker).wisdom = 500;
    scene.body_mut(hacker).current_mp = Some(1_000);

    let start_hex = scene.body(hacker).hex;
    let goal = scene
        .blocker_toward(start_hex, robot)
        .expect("волна обязана достать робота")
        .from;
    assert_ne!(
        start_hex, goal,
        "проверка про ДАЛЁКУЮ цель: боец не должен уже стоять вплотную"
    );

    // Клик по роботу: взлома ещё нет, есть приказ идти.
    assert!(scene.debug_hack(robot), "клик съеден -- строится подход");
    assert_ne!(
        scene.body(robot).team,
        squad::PLAYER_TEAM,
        "бросок делается ПОСЛЕ прибытия, а не в момент приказа"
    );
    assert_eq!(
        scene.debug_pending_hack(),
        Some((hacker, robot)),
        "подход отложил именно этот взлом"
    );

    // ...и ноги действительно идут. Кадры крутятся, пока держится ходьба.
    let tick = Duration::from_millis(16);
    for _ in 0..4_000 {
        if scene.debug_pending_hack().is_none() {
            break;
        }
        scene.debug_advance_movement(tick);
    }
    assert_eq!(
        scene.body(hacker).hex,
        goal,
        "боец дошёл до клетки, записанной волной рядом с роботом"
    );
    assert_eq!(
        scene.body(robot).team,
        squad::PLAYER_TEAM,
        "по прибытии сработал слот 6 -- робот перешёл к игроку"
    );
    // ⚠️ Очки хода здесь НЕ проверяются, и это не пропуск: проверка идёт ВНЕ боя, а вне боя
    // `sub_518DF0` не списывает ничего вовсе (`crate::logic::movepoints::spend_mp`) — ни за
    // дорогу, ни за попытку. Цену самой попытки меряет
    // `a_hack_costs_ten_move_points_in_combat_whether_it_works_or_not`.
}

/// KI-3: `sub_5B5E50` -- «безопасен ли бросок». Дефект оригинала перенесён БУКВАЛЬНО:
/// сосед стороны 2/8 ближе радиуса×1.2 от ТОЧКИ запрещает бросок, чьей бы подкомандой он ни
/// был (имя актора сравнивается с самим собой, `[ДИЗ 0x5B6070]`); равенство радиуса и
/// расстояния бросок разрешает (строгий знак, `[ДИЗ 0x5B5F1C]`); ×1.2 в двойной точности
/// (`[ДАН 0x697C08]`); пустая подкоманда актора -- сразу «можно»; нечеловек -- радиус 0.0.
#[test]
fn the_ai_throw_safety_reproduces_the_original_defect() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let thrower = scene
        .bodies()
        .find(|(_, placement)| placement.role.is_some())
        .map(|(number, _)| number)
        .expect("на h_house стоят люди");
    scene.body_mut(thrower).subteam = "police".to_owned();
    let civilian = scene
        .bodies()
        .find(|(number, _)| *number != thrower)
        .map(|(number, _)| number)
        .expect("на h_house не одно тело");
    scene.entities.set_team(civilian, registry::TEAM_CIVILIAN);
    scene.body_mut(civilian).subteam = "samlee".to_owned(); // ЧУЖАЯ: «исправленное» сравнение имён её пропустило бы
    clear_the_stage(&mut scene, &[thrower, civilian]);

    scene.body_mut(thrower).position = [100.0, 0.0, 0.0];
    let point = [40.0, 0.0, 0.0];
    // Радиус 5.0 ×1.2 = 6.0 точно.
    // (мутация а) сосед ЧУЖОЙ фракции в 5.0 от точки -- бросок запрещён.
    scene.body_mut(civilian).position = [45.0, 0.0, 0.0];
    assert!(
        !scene.throw_is_safe(thrower, 5.0, point),
        "сосед стороны 8 в радиусе не запретил бросок: имя сравнивали с именем соседа"
    );
    // (мутация в, строгий знак) ровно НА радиусе -- разрешено.
    scene.body_mut(civilian).position = [46.0, 0.0, 0.0];
    assert!(
        scene.throw_is_safe(thrower, 5.0, point),
        "равенство радиуса и расстояния отказало бросок: знак нестрогий"
    );
    // (мутация в, двойная точность) сырое 1.5: путь f64 даёт РОВНО 1.8, и сосед ровно на
    // 1.8 разрешён; умножение во float дало бы 1.8000001 и отказало бы.
    assert_eq!((f64::from(1.5f32) * 1.2) as f32, 1.8f32);
    scene.body_mut(civilian).position = [1.8, 0.0, 0.0];
    assert!(
        scene.throw_is_safe(thrower, 1.5, [0.0, 0.0, 0.0]),
        "×1.2 разошлось с двойной точностью оригинала"
    );
    // (мутация б, сторона броска) пустая подкоманда актора -- сразу «можно», сосед в радиусе
    // не мешает.
    scene.body_mut(thrower).subteam = String::new();
    scene.body_mut(civilian).position = [45.0, 0.0, 0.0];
    assert!(
        scene.throw_is_safe(thrower, 5.0, point),
        "бросающий без подкоманды прошёл через обход группы"
    );
    // Нечеловек -- радиус 0.0: ни одна проверка расстояния не срабатывает.
    scene.body_mut(thrower).subteam = "police".to_owned();
    let vehicle = a_vehicle_of(&scene).expect("на h_house стоит patrol_drone");
    scene.body_mut(vehicle).subteam = "police".to_owned();
    scene.body_mut(vehicle).position = [40.0, 0.0, 0.0];
    scene.body_mut(civilian).position = [40.5, 0.0, 0.0];
    assert!(
        scene.throw_is_safe(vehicle, 5.0, point),
        "нечеловек получил ненулевой радиус: слот 5 «привести к человеку» потерян"
    );
}

// ================= Блок D: боевые визуальные эффекты =================

/// Реальный корпус: **брошенная граната наконец ВИДНА**.
///
/// Это тот самый тест, ради которого написан урок 2026-08-07: гейт на логике менеджера зелен и
/// тогда, когда сцена его не зовёт. Здесь проверяется вход целиком — от `throw_between` до
/// живой системы с ожидаемым ИМЕНЕМ и до спрайтов, которые рендер получит.
///
/// `army_grenade` выбрана из данных, а не наугад: её `hit_effect` = `hit_huge_g_explosion_fire`
/// (единственная связка, у которой реализованы ДВА слоя — `SmokeEffect` и `FireEffect`), а
/// `additional_dmg_type = flame` — это и есть условие, по которому `ParadiseExpMan` поджигает
/// землю.
#[test]
fn a_thrown_grenade_puts_its_named_explosion_effect_into_the_live_list() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "h_sandbox").expect("h_sandbox must load");
    assert!(
        scene.debug_effect_systems().is_empty(),
        "уровень грузится без единого событийного эффекта"
    );
    let Some(thrower) = scene
        .bodies()
        .find(|(_, placement)| placement.team == crate::logic::squad::PLAYER_TEAM)
        .map(|(number, _)| number)
    else {
        panic!("h_sandbox расставляет бойца игрока");
    };
    // Граната кладётся в руки прямо здесь: `-give` подменяет только то, что боец ДЕРЖИТ для
    // анимации и пропа, а `throw_between` читает настоящий инвентарь. Шипнутая раскладка
    // `h_sandbox` гранат не раздаёт, а искать по всему корпусу карту, которая раздаёт, значило
    // бы привязать тест к чужим данным.
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("army_grenade".to_owned()));
    let from = scene.body(thrower).position;
    let aim = [from[0] + 4.0, from[1] + 4.0, from[2]];
    assert!(
        scene.debug_throw_between(thrower, aim),
        "боец с гранатой в руках должен её бросить"
    );
    // Взрыв играет в конце полёта — доигрываем активность.
    scene.debug_finish_throw();

    let live = scene.debug_effect_systems();
    assert_eq!(
        live.iter()
            .filter(|name| **name == "hit_huge_g_explosion_fire")
            .count(),
        12,
        "все 12 реализованных слоёв системы взрыва живы (Ground-набор id): {live:?}"
    );
    assert!(
        live.contains(&effects::GROUND_FLAME),
        "взрыв с типом урона flame поджигает землю: {live:?}"
    );
    // ...и это доходит до рендера: спрайты есть, и они на ЗЕМЛЕ.
    //
    // Сверяется с землёй под самой частицей, а не под точкой прицела: граната ложится с
    // разбросом (`blast::resolve_throw`), так что «куда целились» и «куда упало» -- разные
    // клетки с разной высотой. Снимок берётся на тех же часах, на которых эффект родился,
    // поэтому возраст частиц ровно нулевой и все они сидят на источнике.
    let groups = scene.debug_effect_sprites(scene.clock_seconds);
    let drawn: usize = groups.iter().map(|(_, sprites)| sprites.len()).sum();
    assert!(
        drawn > 0,
        "менеджер обязан отдать рендеру спрайты: {groups:?}"
    );
    for (_, sprites) in &groups {
        for sprite in sprites {
            let ground = scene.ground_z_at(sprite.position);
            // Допустимы z-сдвиги слоёв (+0.2 у GrenadeEffect, +0.8 у
            // ExplosionSmokeEffect, [ДИЗ] кейсы 2/12 `sub_49CE60`) -- поэтому коридор 0.85.
            assert!(
                (sprite.position[2] - ground).abs() < 0.85,
                "взрыв сажается на землю ({ground}), а не остаётся на {:?}",
                sprite.position
            );
        }
    }

    // Горящая земля живёт в ХОДАХ: кадровые тики её не гасят.
    for step in 1..200 {
        scene.debug_tick_effects(step as f32 * 0.1);
    }
    assert!(
        scene
            .debug_effect_systems()
            .contains(&effects::GROUND_FLAME),
        "TurnsNum=-1: кадровый тик не гасит горящую землю"
    );
}

/// Глазная доводка 10.09 («знак вопроса над трупом»): деньги — ТАБЛИЧНАЯ запись
/// (`equipment.txt: money`, item_model=equipment/money), их дроп обязан резолвиться
/// настоящим скином, а не фолбэком `What_is.skin` («?» над каждым трупом мирного).
#[test]
fn money_drops_resolve_to_their_real_skin_not_the_question_mark() {
    let base = game_dir();
    if !base.is_dir() {
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "china_town").expect("china_town must load");
    let civilians: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Civilian))
        .map(|(number, _)| number)
        .collect();
    assert!(!civilians.is_empty(), "china_town places civilians");
    for index in civilians {
        scene.debug_kill_body(index, None);
    }
    let money_drops = scene
        .world_drops
        .iter()
        .filter(|(_, ground)| matches!(ground.item, carried::Carried::Money(_)))
        .count();
    assert!(money_drops > 0, "у мирных есть деньги в карманах");
    for (_, ground) in scene.world_drops.iter() {
        if matches!(ground.item, carried::Carried::Money(_)) {
            assert_eq!(
                scattered_skin_path(&ground.item, &scene.item_tables)
                    .as_deref()
                    .unwrap_or_default(),
                "animations/skins/items/equipment/money.skin",
                "деньги рисуются моделью денег, не What_is"
            );
        }
    }
}

/// Глазной прогон 10.09 («огней на земле после огненной гранаты не было»): НАСТОЯЩИЙ
/// бросок fiery_grenade на настоящей карте обязан зажечь диск. Причина прошлого провала:
/// диск считался по СИЛЁНОМУ гриду, а клетка посадки бывает заперта в нём целиком (мебель/
/// закрытые двери -- все рёбра 100) -- огонь взрывался «на столе» и не расползался.
#[test]
fn a_fiery_grenade_sets_real_ground_fire_on_h_house() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let thrower = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body");
    let at = scene.body(thrower).position;
    let aim = [at[0] + 2.0, at[1], at[2]];
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("fiery_grenade".to_owned()));
    assert!(scene.debug_throw_between(thrower, aim), "бросок состоялся");
    scene.debug_finish_throw();
    assert!(
        scene.debug_ground_fire_count() > 1,
        "диск клиньев, а не один очаг: {}",
        scene.debug_ground_fire_count()
    );
    assert!(
        scene.debug_burning_cells().len() >= 6,
        "клинья несут по три клетки: {:?}",
        scene.debug_burning_cells()
    );
}

/// Взрыв гранаты ЛОМАЕТ разрушаемое. Реальный бросок `army_grenade`
/// (90 strike — единственная шипнутая граната с большим доставляемым уроном) по
/// `cartonbox_05` h_house: набор разрушенного равен предикату фазы 1
/// ([`explosion::Blast::breaks_body`]) от ФАКТИЧЕСКОЙ точки взрыва (гранату после
/// касания может унести докат — физика оригинала, точка непредсказуема), повторный
/// прогон того же взрыва не делает ничего. Затем детерминированный взрыв в центр
/// самого ящика: меш скрыт из слепка уровня, гексы из реестра дверей освобождены,
/// пять обломков-скинов лежат на земле, звук `model_destruct` резолвится данными,
/// трасса несёт `object_smash`.
#[test]
fn a_grenade_blast_smashes_destructibles_once_and_litters_debris_on_h_house() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let name = "cartonbox_05";
    let object = scene
        .level_objects
        .by_name(name)
        .find(|object| object.is_destructible())
        .expect("h_house ставит разрушаемый CartonBox_05")
        .clone();
    assert_eq!(object.crush_type, objects::CrushType::Wood);
    let centre = object.box_centre().expect("box_size есть");
    // Снапшот ДО броска: всё разрушенное после -- дело рук этого взрыва.
    let destroyed_before: std::collections::BTreeSet<String> = scene
        .level_objects
        .iter()
        .filter(|object| scene.level_objects.is_destroyed(&object.name))
        .map(|object| object.name.clone())
        .collect();
    assert!(destroyed_before.is_empty(), "на входе ничего не разрушено");
    let thrower = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body");
    {
        let body = scene.body_mut(thrower);
        body.strength = Some(90);
        body.dexterity = Some(90);
    }
    let grid = scene.debug_grid().expect("h_house ships a grid").clone();
    let (bx, by) = crate::logic::hex::world_to_hex_coords(centre[0], centre[1]);
    let (bx, by) = (bx.max(0) as usize, by.max(0) as usize);
    let spot = (0..crate::logic::grid::EDGES)
        .find_map(|dir| grid.neighbour(bx, by, dir))
        .expect("у клетки ящика есть сосед");
    assert!(scene.debug_teleport_body(thrower, spot), "телепорт к ящику");
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("army_grenade".to_owned()));
    assert!(
        scene.debug_throw_between(thrower, centre),
        "бросок состоялся"
    );
    scene.debug_finish_throw();
    let blast_at = scene
        .debug_last_blast_point()
        .expect("граната детонировала");
    // Разрушено ровно то, что предикат фазы 1 требует от фактической точки, -- и
    // НЕ только то, в что целились: докат гранаты -- физика оригинала.
    let expected: std::collections::BTreeSet<String> = scene
        .level_objects
        .iter()
        .filter(|object| object.is_destructible())
        .filter(|object| {
            object.box_aabb().is_some_and(|(low, high)| {
                let blast = explosion::Blast {
                    point: blast_at,
                    radius: 5.0,
                    damage: [(1, 90.0), (6, 5.0), (0, 0.0)],
                };
                blast.breaks_body(low, high, object.hitpoints.unwrap_or(0))
            })
        })
        .map(|object| object.name.clone())
        .collect();
    assert!(
        !expected.is_empty(),
        "взрыв в мебели обязан что-то сломать: точка {blast_at:?}"
    );
    let destroyed_after: std::collections::BTreeSet<String> = scene
        .level_objects
        .iter()
        .filter(|object| scene.level_objects.is_destroyed(&object.name))
        .map(|object| object.name.clone())
        .collect();
    assert_eq!(
        destroyed_after
            .difference(&destroyed_before)
            .cloned()
            .collect::<std::collections::BTreeSet<_>>(),
        expected,
        "разрушено ровно по предикату взрыва"
    );

    // Повторный прогон ТОГО ЖЕ взрыва -- ничего: одноразовость (+400) на уровне фазы 1.
    let debris_before = scene.debris.len();
    scene.debug_drain_trace();
    scene.smash_destructibles(&explosion::Blast {
        point: blast_at,
        radius: 5.0,
        damage: [(1, 90.0), (6, 5.0), (0, 0.0)],
    });
    assert_eq!(
        scene
            .level_objects
            .iter()
            .filter(|object| scene.level_objects.is_destroyed(&object.name))
            .count(),
        destroyed_after.len(),
        "повторный взрыв не ломает"
    );
    assert_eq!(
        scene.debris.len(),
        debris_before,
        "повторный взрыв не сыплет"
    );
    assert!(
        scene
            .debug_drain_trace()
            .iter()
            .all(|event| event.kind != "object_smash"),
        "повторный взрыв не трассируется"
    );

    // Детерминированный добивающий взрыв В ЦЕНТР ящика (та же фаза 1, точность
    // абсолютная): ящик ломается, и всё его разрушение наблюдаемо.
    scene.smash_destructibles(&explosion::Blast {
        point: centre,
        radius: 2.0,
        damage: [(1, 1000.0), (0, 0.0), (0, 0.0)],
    });
    assert!(scene.level_objects.is_destroyed(name));
    assert_eq!(
        scene.destroy_object(name, "blast", None),
        None,
        "уже разрушен"
    );

    // Меш скрыт: дроу размещения опустошены в слепке, пересборка заказана.
    let placement_index = scene
        .level_objects
        .iter()
        .position(|object| object.name == name)
        .expect("размещение с тем же индексом, что запись");
    let draws: &[usize] = scene
        .object_draws
        .get(&placement_index)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert!(!draws.is_empty(), "у ящика есть свои дроу");
    for &draw_index in draws {
        assert!(
            scene.prepared.draws[draw_index].indices.is_empty(),
            "дроу {draw_index} разрушенного ящика не рисуется"
        );
    }
    assert!(scene.gpu.is_none(), "заказана пересборка уровня");

    // Гексы освобождены: ящик -- «дверь» глазами движка (DoorCells), force_open прошёл.
    let cells = scene.doors.cells().cells(name).to_vec();
    assert!(
        !cells.is_empty(),
        "cartonbox_05 в реестре динамической проходимости"
    );
    assert_eq!(
        scene.doors.get(name).map(|door| (door.open, door.forced)),
        Some((true, true)),
        "взрыв форсировал объект (sub_4368E0)"
    );
    let sealed = scene.debug_sealed_grid().expect("grid");
    assert!(
        cells.iter().all(|&(x, y)| {
            sealed.hex(x, y).is_some_and(|hex| {
                hex.costs
                    .iter()
                    .all(|&cost| cost < crate::logic::hex::MOVE_BLOCK_THRESHOLD)
            })
        }),
        "все рёбра гексов ящика открыты"
    );

    // Обломки: скины wood_1..5 (round-robin), стартуют ВНУТРИ объёма СВОЕЙ части и
    // ЛЕТЯТ (тик sub_4EF230 двигает их, LifeTime слоёв 10/7/12 сек убирает).
    // Реальный бросок сломал несколько частей -- каждый обломок меряется габаритом
    // СВОЕГО источника, то есть попадает хотя бы в один из разрушенных габаритов.
    let smashed_aabbs: Vec<([f32; 3], [f32; 3])> = scene
        .level_objects
        .iter()
        .filter(|object| scene.level_objects.is_destroyed(&object.name))
        .filter_map(objects::LevelObject::box_aabb)
        .collect();
    let drawn = scene.debug_scattered_items();
    let kinds: BTreeSet<String> = drawn.iter().map(|item| item.kind.clone()).collect();
    for piece in 1..=5 {
        let skin = format!("animations/skins/items/wood_{piece}.skin");
        assert!(kinds.contains(&skin), "нет обломка {skin}: {kinds:?}");
    }
    for item in &drawn {
        if item.kind.starts_with("animations/skins/items/wood_") {
            assert!(
                smashed_aabbs.iter().any(|(low, high)| {
                    (0..3).all(|axis| {
                        low[axis] <= item.position[axis] && item.position[axis] <= high[axis]
                    })
                }),
                "обломок стартовал в объёме своей части: {:?} против {smashed_aabbs:?}",
                item.position
            );
        }
    }
    assert!(
        !scene.debris.is_empty(),
        "взрыв в ящике сыплет обломки (слой Density=150 на мелкой части)"
    );
    // Полёт: один подшаг времени меняет позиции; полный срок (12 сек > LifeTime всех
    // трёх слоёв) убирает ВСЕ обломки -- они исчезают в полёте, не оседая.
    let before: Vec<[f32; 3]> = scene
        .debug_scattered_items()
        .iter()
        .map(|item| item.position)
        .collect();
    scene.debug_advance_destruction(0.25);
    let after: Vec<[f32; 3]> = scene
        .debug_scattered_items()
        .iter()
        .map(|item| item.position)
        .collect();
    assert_ne!(before, after, "обломки летят: подшаг двигает их");
    for step in 0..240 {
        scene.debug_advance_destruction(0.05); // 240 * 0.05 = 12.0 сек
        let _ = step;
    }
    assert!(
        scene.debris.is_empty(),
        "после 12 сек (LifeTime слоёв 10/7/12) обломков нет"
    );
    assert!(
        scene.debug_shard_pushes().is_empty(),
        "дерево осколков стекла не даёт"
    );

    // Звук -- из данных: model_destruct несёт crush/wood_crash_01 в amb_onetime.
    let (group, variant) = scene
        .effect_table
        .system_sound("model_destruct")
        .expect("система model_destruct звучит");
    assert_eq!(group, sound::GROUP_AMB_ONETIME);
    assert_eq!(variant, "sounds/crush/wood_crash_01.wav");

    // Телеметрия для харнесса. Ревью без фильтра по имени — реальный
    // бросок сам мог сломать cartonbox_05 (посадка недетерминирована: докат),
    // тогда его событие утекло в ПРЕДЫДУЩИЙ drain, а этот принёс только
    // детерминированное добивание.
    let trace = scene.debug_drain_trace();
    assert!(
        trace.iter().any(|event| event.kind == "object_smash"),
        "трасса несёт object_smash: {trace:?}"
    );
}

/// Нарезка стекла (п.2 контракта `sub_4D0430`) — крупный треугольник
/// делится, пока площадь не упадёт ниже MaxSquare, мелкий живёт один; сумма площадей
/// детей равна площади родителя (деление не теряет и не удваивает стекло); кап
/// [`SHARD_CAP`] не даёт мегамешу съесть память.
#[test]
fn glass_triangles_are_cut_until_max_square_and_area_is_conserved() {
    let mut rng = crate::logic::rng::Lehmer::new(4242);
    let triangle = |points: [[f32; 3]; 3]| ShardTriangle {
        position: points,
        uv: [[0.0, 0.0]; 3],
        lm_uv: [[0.0, 0.0]; 3],
        normal: [[0.0, 0.0, 1.0]; 3],
    };
    // Мелкий: 0.5 × 0.1 = 0.025 ≤ MaxSquare 0.1 — НЕ делится.
    let small = triangle([[0.0, 0.0, 0.0], [0.5, 0.0, 0.0], [0.0, 0.1, 0.0]]);
    let kept = subdivide_into_shards(vec![(small, 7usize)], 0.1, SHARD_CAP, &mut rng);
    assert_eq!(kept.len(), 1, "мелкий треугольник -- один осколок");
    assert_eq!(kept[0].1, 7, "груз (дроу-источник) едет с осколком");

    // Крупный: 2.0 × 2.0 / 2 = 2.0 > 0.1 — делится до MaxSquare.
    let big = triangle([[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]]);
    let parent_area = big.area();
    let cut = subdivide_into_shards(vec![(big, 0usize)], 0.1, SHARD_CAP, &mut rng);
    assert!(
        cut.len() >= 24,
        "осколков много ( area/max_square ≈ 20 × запас на неравные деления): {}",
        cut.len()
    );
    let child_area: f32 = cut.iter().map(|(piece, _)| piece.area()).sum();
    assert!(
        (child_area - parent_area).abs() < 1e-2,
        "площадь сохраняется: {child_area} против {parent_area}"
    );
    for (piece, _) in &cut {
        assert!(
            piece.area() <= 0.1 + 1e-3,
            "всякий осколок не крупнее MaxSquare+ε: {}",
            piece.area()
        );
    }

    // Кап: треугольник 40×40 (площадь 800 ≈ 8000 осколков) обрезается до SHARD_CAP.
    let huge = triangle([[0.0, 0.0, 0.0], [40.0, 0.0, 0.0], [0.0, 40.0, 0.0]]);
    let capped = subdivide_into_shards(vec![(huge, 0usize)], 0.1, SHARD_CAP, &mut rng);
    assert_eq!(capped.len(), SHARD_CAP, "кап защищает от мегамеша");
}

/// `blast`-объект (crushtype blast; на h_house их 22) при разрушении НЕ
/// даёт ни осколков, ни обломков, ни звука таблицы — ТОЛЬКО эффект
/// `hit_medium_g_explosion` в центре AABB (sub_4A03B0: `obj+96 == 1` → sub_49CE60).
#[test]
fn a_blast_object_plays_only_the_extra_explosion_effect() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let blast = scene
        .level_objects
        .iter()
        .find(|object| object.crush_type == objects::CrushType::Blast && object.is_destructible())
        .expect("h_house ставит blast-объекты")
        .clone();
    scene.destroy_object(
        &blast.name,
        "blast",
        Some(blast.box_centre().unwrap_or([0.0; 3])),
    );
    assert!(scene.level_objects.is_destroyed(&blast.name));
    // Виден ровно доп. взрыв (9 слоёв системы -- по живому эффекту на слой) — и
    // ничего больше: ни model_destruct, ни wood_destruct.
    let systems = scene.debug_effect_systems();
    assert!(
        systems.contains(&"hit_medium_g_explosion"),
        "доп. эффект взрыва сыгран: {systems:?}"
    );
    assert!(
        systems
            .iter()
            .all(|system| *system == "hit_medium_g_explosion"),
        "никаких спрайтов model_destruct: {systems:?}"
    );
    assert!(scene.debris.is_empty(), "blast не даёт обломков-скинов");
    assert!(
        scene.debug_shard_pushes().is_empty(),
        "blast не даёт осколков"
    );
    // И звука таблицы нет: system_sound у model_destruct есть, но разрушение blast
    // его не звало -- проверяется тем, что модель_деструкт вообще не игралась бы для
    // взрыва: у blast ветка звука отсутствует (switch default sub_4A03B0).
}

#[test]
fn a_fiery_grenade_lights_a_disc_of_wedges_not_a_single_hearth() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load(assets, "h_sandbox").expect("h_sandbox must load");
    let Some(thrower) = scene
        .bodies()
        .find(|(_, placement)| placement.team == crate::logic::squad::PLAYER_TEAM)
        .map(|(number, _)| number)
    else {
        panic!("h_sandbox расставляет бойца игрока");
    };
    // Пробная клетка: первая свободная, где диск радиуса 4 действительно даёт клинья.
    let grid = scene.debug_grid().expect("h_sandbox ships a grid").clone();
    let probe = (0..grid.hexes.len())
        .find(|&candidate| {
            scene.debug_occupant_of_hex(candidate).is_none()
                && scene.debug_ignite_ground(grid.hexes[candidate].center, 4.0, 10.0) > 0
        })
        .expect("h_sandbox имеет открытую поляну");
    // Погасить пробу: клинья броска должны лечь на чистое поле.
    for _ in 0..effects::GROUND_FLAME_TURNS {
        scene.effects.turn_tick();
    }
    assert!(scene.debug_burning_cells().is_empty(), "проба погашена");
    assert!(scene.debug_teleport_body(thrower, probe), "бросок отсюда");
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("fiery_grenade".to_owned()));
    let from = grid.hexes[probe].center;
    let aim = [from[0] + 2.0, from[1], from[2]];
    assert!(scene.debug_throw_between(thrower, aim), "бросок состоялся");
    scene.debug_finish_throw();

    // Диск, а не очаг: клиньев несколько, горящих клеток — минимум на один полный клин.
    let fires = scene.debug_ground_fire_count();
    assert!(
        fires > 1,
        "один очаг — это старая половинчатая проводка: {fires}"
    );
    let burning = scene.debug_burning_cells();
    assert!(burning.len() >= 3, "клин несёт три клетки: {burning:?}");
    // RiskSiteImp+4 = сумма flame-пары fiery_grenade (basic 10 strike / additional 10
    // flame) — БЕЗ затухания: `sub_430BD0` передаёт сырую пару.
    assert!(burning
        .iter()
        .all(|&cell| scene.debug_fire_amount_at(cell) == Some(10.0)));
    // ground_flame на каждый клин: «диск» видно и в живом списке эффектов.
    assert_eq!(
        scene
            .debug_effect_systems()
            .iter()
            .filter(|name| **name == effects::GROUND_FLAME)
            .count(),
        fires,
        "по одному ground_flame на клин"
    );

    // Жизнь в ХОДАХ: три походовых тика гасят ВСЕ клинья и чистят поле клеток
    // (слот 4 `sub_529760` + слот 0 `sub_526480`).
    for _ in 0..effects::GROUND_FLAME_TURNS {
        scene.effects.turn_tick();
    }
    assert_eq!(scene.debug_ground_fire_count(), 0);
    assert!(scene.debug_burning_cells().is_empty());
}

/// Декаль смерти `hit_blood_spot` (контракт `sub_546CC0`): обе человеческие стратегии
/// гибели кладут «большое пятно крови» в позиции тела, пока шипнутый флаг `blood`
/// (`unit_inv.txt`, строка `blood 1`) включён; с нулевым — пятна нет.
#[test]
fn a_death_lays_the_blood_spot_decal_only_while_the_blood_flag_is_on() {
    const BLOOD_SPOTS: [&str; 3] = ["blood_spot", "blood_spot2", "blood_spot3"];
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
    let victim = scene
        .bodies()
        .find(|&(_, placement)| placement.health.is_some())
        .map(|(number, _)| number)
        .expect("на h_sandbox есть живое тело");
    assert!(
        scene.unit_inv.is_some(),
        "unit_inv.txt загружен — гейт `blood` читается из данных"
    );
    scene.debug_kill_body(victim, None);
    let laid = scene.debug_effect_sprites(scene.clock_seconds);
    assert!(
        laid.iter().any(|(material, group)| {
            BLOOD_SPOTS.contains(&material.as_str()) && !group.is_empty()
        }),
        "смерть кладёт пятно крови: {laid:?}"
    );

    // Тот же смертельный исход с выключенным флагом: декали НЕТ.
    let mut quiet = real_level("h_sandbox").expect("уровень уже грузился");
    let mut inv = quiet.unit_inv.expect("unit_inv.txt загружен");
    inv.blood = 0.0;
    quiet.unit_inv = Some(inv);
    quiet.debug_kill_body(victim, None);
    let laid_quiet = quiet.debug_effect_sprites(quiet.clock_seconds);
    assert!(
        laid_quiet
            .iter()
            .all(|(material, _)| !BLOOD_SPOTS.contains(&material.as_str())),
        "blood = 0: пятна крови нет: {laid_quiet:?}"
    );
}

/// (живой прогон 09.09 вечер-4: «кружочки вокруг машины не появляются»): кольцо
/// носителя обязано выступать за корпус — `SetEffect` (слот 24 `sub_449A90`) меряет радиус по
/// САМОЙ сущности, `max(0.5, 0.4·габарит)`. Табличный `Radius=0.5` у `large`-корпуса прятал
/// кольцо внутри машины.
#[test]
fn the_carriers_selection_ring_clears_its_hull() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let rings = scene.body(jeep).footprint_rings;
    assert!(rings >= 1, "jeep (large) обязан иметь габаритные кольца");
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    scene.debug_select(moru);

    let groups = scene.debug_selection_ring_sprites();
    let sprites: Vec<_> = groups.iter().flat_map(|(_, list)| list.iter()).collect();
    assert!(!sprites.is_empty(), "кольцо обязано рисоваться");
    let centre = [
        sprites.iter().map(|s| s.position[0]).sum::<f32>() / sprites.len() as f32,
        sprites.iter().map(|s| s.position[1]).sum::<f32>() / sprites.len() as f32,
    ];
    let mean_radius = sprites
        .iter()
        .map(|s| ((s.position[0] - centre[0]).powi(2) + (s.position[1] - centre[1]).powi(2)).sqrt())
        .sum::<f32>()
        / sprites.len() as f32;
    let wanted = (0.4 * (2 * rings + 1) as f32).max(0.5);
    assert!(
        (mean_radius - wanted).abs() < 0.2,
        "радиус кольца {mean_radius:.2} не соответствует габариту носителя ({wanted:.2})"
    );
}

/// (глазной прогон 09.09, пункт 1: «кружочки остаются рядом с трамваем»):
/// кольцо выделения сидящего рисуется вокруг НОСИТЕЛЯ, а не на устаревшей клетке бойца.
/// У оригинала кольцо — реакция графа на выделение (`sub_548020`/`sub_548410` →
/// `sub_547D10(this,3,…)`, разведка `…crew-of-vanishing-carrier.md` §3), у скрытой фигуры
/// эффекты сняты (`sub_4444A0`), а `Selector` (`sub_572F80`-хвост) активирует и носитель.
#[test]
fn the_selection_ring_of_a_seated_body_is_drawn_around_the_carrier() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    scene.debug_select(moru);

    let groups = scene.debug_selection_ring_sprites();
    let sprites: Vec<_> = groups.iter().flat_map(|(_, list)| list.iter()).collect();
    assert!(
        !sprites.is_empty(),
        "кольцо выделения обязано рисоваться (эффект small_selection есть на карте)"
    );
    let count = sprites.len() as f32;
    let centre = [
        sprites.iter().map(|s| s.position[0]).sum::<f32>() / count,
        sprites.iter().map(|s| s.position[1]).sum::<f32>() / count,
    ];
    let jeep_xy = [scene.body(jeep).position[0], scene.body(jeep).position[1]];
    let moru_xy = [scene.body(moru).position[0], scene.body(moru).position[1]];
    let distance =
        |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    assert!(
        distance(centre, jeep_xy) < distance(centre, moru_xy),
        "центр кольца — носитель ({:.2},{:.2}), а не устаревшая клетка бойца ({:.2},{:.2}); \
             фактический центр ({:.2},{:.2})",
        jeep_xy[0],
        jeep_xy[1],
        moru_xy[0],
        moru_xy[1],
        centre[0],
        centre[1],
    );
}
