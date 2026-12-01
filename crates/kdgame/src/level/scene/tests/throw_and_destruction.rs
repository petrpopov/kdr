//! Тесты сцены: броски, разрушения, взлом.

use super::*;

/// Читатель дневника в ленте справа. Вход в уровень зажигает `strigger start_game`, чей акт открывается тремя `addrec`; каждый `addrec` — два `Diary::Add` с инкрементом счётчика (`sub_52C780` → `sub_57CBF0`), и кадровая ветка игровой формы (`GameFormImp::Do`, `sub_569F30`, опрос каждые 0.35 c) печатает в ленту строку `gf_journal_updated` («В журнал добавлена запись», `str_res.txt:104`). Краснеет на реализации без опроса (записи видны только в логе) и на «пишем каждый кадр» (второй прогон кадров без новых `addrec` надул бы ленту дубликатами).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn entering_a_level_posts_the_journal_line_once_and_not_twice() {
    let mut scene = real_h_house();
    let want = scene.level.strings.get("gf_journal_updated").to_owned();
    assert!(
        !want.is_empty(),
        "gf_journal_updated обязан резолвиться из str_res shipped-данных"
    );

    // Кадры кампании: старт-сцена с тремя addrec доигрывает первые тики. Часы уровня (`set_clock_seconds`, шов теста ≙ `dword_70D960`) идут: опрос срабатывает, когда `clock` переваливает очередной `+0.35 c`, как у `sub_569F30`.
    for frame in 0..40 {
        scene.set_clock_seconds(frame as f32 * 0.1);
        scene.debug_pump_campaign(std::time::Duration::from_millis(100));
    }
    assert!(
        scene.messages.lines.contains(&want),
        "в ленте нет «{want}», хотя addrec стартовой сцены прошёл; лента: {:?}",
        scene.debug_messages()
    );

    // Без новых записей дневника строка не повторяется.
    for frame in 40..50 {
        scene.set_clock_seconds(frame as f32 * 0.1);
        scene.debug_pump_campaign(std::time::Duration::from_millis(100));
    }
    let seen = scene
        .messages
        .lines
        .iter()
        .filter(|line| **line == want)
        .count();
    assert_eq!(
        seen, 1,
        "строка «{want}» должна появиться один раз, а не на каждый опрос"
    );

    // ≙ cue 27 (`journal_was_updated` → `interface/j_update`) из той же головы `sub_569F30`: один раз НА СМЕНУ ШТАМПА, вместе со строкой ленты, и не чаще.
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

/// ≙ `ThingThrowManager` (`sub_5AE600`): бросок уходит с АКТИВНЫМ предметом, отфильтрованным маской `772`, а не с тем, что держат руки. Три состояния одного тела на шипнутом уровне, мутант каждого:
/// * курсор быстрого доступа на гранате РЮКЗАКА → летит ТОТ слот (убивает «бросок всё ещё читает слот 3»: панель рисовала гранату, а бросить её было нечем);
/// * активный предмет — ОРУЖИЕ → броска нет вовсе, и граната в руках остаётся в руках (убивает «руки — запасной вариант»: порт бросал, где оригинал стрелял бы);
/// * флаг опущен, граната в руках → всё равно бросок (убивает правку, читающую только курсор рюкзака).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_throw_leaves_with_the_active_item_not_with_the_hands() {
    let mut scene = real_h_house();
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
        scene
            .level
            .item_tables
            .grenades
            .contains_key("handy_grenade"),
        "grenades.txt must carry handy_grenade, or nothing here can be thrown"
    );
    // Один юнит: внутри дальности любой шипнутой гранаты, арифметика не становится причиной провала фазы.
    let aim = {
        let at = scene.body(thrower).position;
        [at[0] + 1.0, at[1], at[2]]
    };
    // Взрыв достаёт метателя (`sub_401760` не пропускает никого), а у шипнутого `player` 20 HP: `handy_grenade` под ногами убила бы его — труп и отказывает следующему броску, и РОНЯЕТ слоты, которые читает тест. Пул HP, который здесь нечем опустошить, — фикстура, не физика: проверяется, какой слот уходит из хранилища.
    let healths: Vec<(usize, _)> = scene
        .bodies()
        .map(|(number, placement)| (number, placement.health))
        .collect();
    let heal = |scene: &mut GameScene| {
        // `plasma_bomb` (150 energy) теперь доходит до тел — соседа по взрыву она убивает и снимает с карты; лечим только тех, кто ещё на ней.
        for &(number, health) in &healths {
            if let Some(body) = scene.try_body_mut(number) {
                body.health = health;
            }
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

    // 1. Ствол в руках, граната в слоте 24, курсор НА гранате.
    stock(
        &mut scene,
        &[
            (3, gun()),
            (24, carried::Carried::Grenade("plasma_bomb".to_owned())),
        ],
    );
    scene.body_mut(thrower).fast_access = true;
    scene.body_mut(thrower).fast_access_slot = Some(24);
    heal(&mut scene);
    assert!(
        scene.debug_throw_between(thrower, aim),
        "`sub_516A10(inv, 772)` answers slot 24 and `sub_5AE600` throws it"
    );
    // Предмет снимается с хранения в КАДРЕ БРОСКА (`sub_5BE6C0`), не в кадре клика — активность доигрывается до конца.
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

    // 2. Граната в руках, ствол в слоте 22, курсор НА стволе: броска нет вовсе.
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

    // 3. Флаг ОПУЩЕН, граната в руках: старое поведение цело — `0x516A81` делает руки ответом опущенного флага.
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

/// БРОШЕННАЯ ГРАНАТА достаёт живые тела через настоящую сцену. Арифметические тесты таким быть не могли, и поэтому `blast`/`grenade`/`explosion` называли недостижимыми: все три были проверены оракулом, и ни одна живая игра их не звала. Идёт через `GameScene::throw_between` — тот же метод, до которого доходят клавиша `V` и `fire_between` ИИ, — на шипнутом уровне, со строкой шипнутого `grenades.txt`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_thrown_grenade_takes_health_off_the_bodies_around_it() {
    let mut scene = real_h_house();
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

    // Жертва в одном юните от метателя: заведомо в `range` любой шипнутой гранаты и в дальности броска любого тела — геометрия шипнутого уровня здесь не проверяемое.
    let at = scene.body(thrower).position;
    scene.body_mut(victim).position = [at[0] + 1.0, at[1], at[2]];

    // Шипнутая граната в руки метателя: `handy_grenade` — `range 4`, `basic_dmg 30 strike`, строка, которую расписывает тест `explosion::Blast::from_grenade`.
    assert!(
        scene
            .level
            .item_tables
            .grenades
            .contains_key("handy_grenade"),
        "grenades.txt must carry handy_grenade"
    );
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(thrower).inventory.slot_count())
        .start;
    scene
        .body_mut(thrower)
        .inventory
        .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));

    // Обоим даётся запас, которого взрыв не выберет: меряется «урон дошёл», а не «убило». Погибшее тело смерть СНИМАЕТ из общего списка (`{ДИЗ 0x518C28..0x518C63}`), и спрашивать его здоровье после броска было бы не у кого.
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
    // Взрыв больше не в кадре броска: активность доигрывает до детонации.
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
    // Граната ушла из руки: `sub_5BE6C0` вынимает её из хранилища первым действием.
    assert!(
        carried::grenade_slot(&scene.body(thrower).inventory).is_none(),
        "a thrown grenade must leave the thrower's hands"
    );
    // Метатель в одном юните от взрыва тоже внутри него: `sub_401760` не пропускает бросившую сущность.
    let thrower_hp = scene.body(thrower).health.expect("a person has an HP pool");
    assert!(
        thrower_hp.current < thrower_hp.max,
        "a grenade at your own feet hurts you: {thrower_hp:?}"
    );
}

/// Единственный рантайм-триггер дверей, найденный разведкой: `sub_430BD0` (функция урона взрыва) — ЕДИНСТВЕННЫЙ вызывающий `Entity::ForceOpen` (`sub_4368E0`) во всём бинаре. Проверяется на сетке, которую читает пафайндер, на шипнутой двери шипнутого уровня: до взрыва гексы двери замурованы, после — нет, и эффект идемпотентен (`byte(base+400)`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_grenade_next_to_a_shipped_door_blows_it_open() {
    let mut scene = real_h_house();
    let thrower = scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with people.txt stats");

    // Настоящая дверь настоящей карты и её настоящие гексы. `door4`, а не `edoor`: оба блока `EDoor` на `h_house` несут `DynamicManeuverability:0`, движок дверью её вообще не делает (`doors::DoorCells`), выбор её был выбором по имени, а не по флагу. `door2` и `door05` подошли бы так же.
    let door = "door4";
    let cells = scene.objects.doors.cells().cells(door).to_vec();
    assert!(!cells.is_empty(), "h_house names `{door}` on its grid");
    let blocked = |scene: &GameScene| {
        let grid = scene
            .world
            .sealed_grid
            .as_ref()
            .expect("h_house has a grid");
        cells
            .iter()
            .filter(|&&(x, y)| {
                grid.hex(x, y)
                    .is_some_and(|hex| hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD))
            })
            .count()
    };
    assert!(blocked(&scene) > 0, "a shut door blocks something");
    assert_eq!(
        scene.objects.doors.get(door).map(|door| door.open),
        Some(false)
    );

    // Метатель на гексе самой двери и шипнутая `handy_grenade` (`range 4`, урон 30) в руки: её 30 меньше прочности двери 99, граната дверь НЕ пробивает ({ПСК sub_430BD0}); открывает её только сильный взрыв ниже.
    let centre = scene
        .world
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
    assert!(
        blocked(&scene) > 0,
        "30 урона гранаты не пробивают дверь прочностью 99, как у оригинала"
    );
    // Достаточно сильный взрыв в центре двери открывает все её рёбра.
    let strong = explosion::Blast {
        point: centre,
        radius: 4.0,
        damage: [(1, 1000.0), (0, 0.0), (0, 0.0)],
    };
    scene.blow_doors_open(&strong);
    assert_eq!(
        blocked(&scene),
        0,
        "the blast opened every edge of the door"
    );
    let state = scene.objects.doors.get(door).expect(door);
    assert!(state.open && state.forced);
    // Открыты двери, которые ДОСТАЛО, а не все на карте: проверка радиуса, ничего не делающая, открыла бы все — этот провал и закреплён.
    let opened = scene
        .objects
        .doors
        .cells()
        .names()
        .filter(|name| scene.objects.doors.get(name).is_some_and(|door| door.open))
        .count();
    assert!(
        opened < scene.objects.doors.len(),
        "{opened} of {} doors opened -- a 4-unit blast must not reach the whole map",
        scene.objects.doors.len()
    );

    // Второй взрыв ничего не меняет: `sub_4368E0` выходит рано, когда `+400` уже стоит. Точка второго взрыва — точка РЕАЛЬНОЙ детонации (двери меряются по 3D, посадка параболы по высоте не обязана совпадать с центром гекса).
    let grid = scene
        .world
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
        damage: [(1, 1000.0), (0, 0.0), (0, 0.0)],
    };
    scene.blow_doors_open(&blast);
    assert_eq!(
        scene.world.sealed_grid.as_ref().expect("grid").hexes,
        grid.hexes,
        "a door already forced is not written again"
    );
}

/// Закрепление отказа (порт уже равен оригиналу): клик в режиме взлома по контейнеру — «Нельзя взломать», как `{ДИЗ 0x562040}` для любой НЕ-сущности. Бит H кликом снимается (`sub_568FB0`), хранилище не открывается.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hack_mode_click_on_the_atm_is_refused_like_the_original() {
    let mut scene = real_level("china_town");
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
        Some(scene.level.strings.get("gf_no_ent_4_hack")),
        "контейнер -- не сущность: «Нельзя взломать» (gf_no_ent_4_hack)"
    );
    assert!(
        scene.debug_ground_descriptions().is_empty(),
        "отказ hack-режима ничего не вскрывает"
    );
}

/// `sub_5B5E50` — «безопасен ли бросок». Дефект оригинала перенесён БУКВАЛЬНО: сосед стороны 2/8 ближе радиуса×1.2 от ТОЧКИ запрещает бросок, чьей бы подкомандой он ни был (имя актора сравнивается с самим собой, `{ДИЗ 0x5B6070}`); равенство радиуса и расстояния бросок разрешает (строгий знак, `{ДИЗ 0x5B5F1C}`); ×1.2 в двойной точности (`{ДАН 0x697C08}`); пустая подкоманда актора — сразу «можно»; нечеловек — радиус 0.0.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_ai_throw_safety_reproduces_the_original_defect() {
    let mut scene = real_h_house();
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
    scene
        .world
        .entities
        .set_team(civilian, registry::TEAM_CIVILIAN);
    scene.body_mut(civilian).subteam = "samlee".to_owned(); // ЧУЖАЯ: «исправленное» сравнение имён её пропустило бы
    clear_the_stage(&mut scene, &[thrower, civilian]);

    scene.body_mut(thrower).position = [100.0, 0.0, 0.0];
    let point = [40.0, 0.0, 0.0];
    // Радиус 5.0 ×1.2 = 6.0 точно. Мутация (а): сосед ЧУЖОЙ фракции в 5.0 от точки — бросок запрещён.
    scene.body_mut(civilian).position = [45.0, 0.0, 0.0];
    assert!(
        !scene.throw_is_safe(thrower, 5.0, point),
        "сосед стороны 8 в радиусе не запретил бросок: имя сравнивали с именем соседа"
    );
    // Мутация (в, строгий знак): ровно НА радиусе — разрешено.
    scene.body_mut(civilian).position = [46.0, 0.0, 0.0];
    assert!(
        scene.throw_is_safe(thrower, 5.0, point),
        "равенство радиуса и расстояния отказало бросок: знак нестрогий"
    );
    // Мутация (в, двойная точность): сырое 1.5 даёт путь f64 РОВНО 1.8, и сосед ровно на 1.8 разрешён; умножение во float дало бы 1.8000001 и отказало.
    assert_eq!((f64::from(1.5f32) * 1.2) as f32, 1.8f32);
    scene.body_mut(civilian).position = [1.8, 0.0, 0.0];
    assert!(
        scene.throw_is_safe(thrower, 1.5, [0.0, 0.0, 0.0]),
        "×1.2 разошлось с двойной точностью оригинала"
    );
    // Мутация (б, сторона броска): пустая подкоманда актора — сразу «можно», сосед в радиусе не мешает.
    scene.body_mut(thrower).subteam = String::new();
    scene.body_mut(civilian).position = [45.0, 0.0, 0.0];
    assert!(
        scene.throw_is_safe(thrower, 5.0, point),
        "бросающий без подкоманды прошёл через обход группы"
    );
    // Нечеловек — радиус 0.0: ни одна проверка расстояния не срабатывает.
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

// Боевые визуальные эффекты.

/// Реальный корпус: БРОШЕННАЯ ГРАНАТА наконец ВИДНА. Гейт на логике менеджера зелен и тогда, когда сцена его не зовёт, поэтому проверяется вход целиком: от `throw_between` до живой системы с ожидаемым ИМЕНЕМ и до спрайтов, которые получит рендер. `army_grenade` выбрана из данных: её `hit_effect` = `hit_huge_g_explosion_fire` (единственная связка с реализованными ДВУМЯ слоями — `SmokeEffect` и `FireEffect`), а `additional_dmg_type = flame` — условие, по которому `ParadiseExpMan` поджигает землю.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_thrown_grenade_puts_its_named_explosion_effect_into_the_live_list() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    // Декали (`MarkEffect`) и их перекраска зависят от `game.marks_on_walls`/`game.dynamic_lights`: тест фиксирует умолчания реестра `sub_4908A0` (1/1), а не файл игрока.
    {
        let mut registry = crate::core::config::registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        registry.set_int("game.marks_on_walls", 1);
        registry.set_int("game.dynamic_lights", 1);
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
    // Граната кладётся в руки здесь: `-give` подменяет только то, что боец ДЕРЖИТ для анимации и пропа, а `throw_between` читает настоящий инвентарь. Шипнутая раскладка `h_sandbox` гранат не раздаёт, а искать по корпусу карту, которая раздаёт, значило бы привязать тест к чужим данным.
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
    // Взрыв играет в конце полёта: доигрываем активность.
    scene.debug_finish_throw();

    let live = scene.debug_effect_systems();
    assert!(
        live.contains(&"hit_huge_g_explosion_fire"),
        "система взрыва гранаты играет: {live:?}"
    );
    assert!(
        live.contains(&effects::GROUND_FLAME),
        "взрыв с типом урона flame поджигает землю: {live:?}"
    );
    // Доходит до рендера: спрайты есть, и они на ЗЕМЛЕ. Сверка идёт с землёй под самой частицей, а не под точкой прицела: граната ложится с разбросом (`blast::resolve_throw`), «куда целились» и «куда упало» — разные клетки с разной высотой. Снимок берётся на тех же часах, на которых эффект родился: возраст частиц нулевой, все сидят на источнике.
    let groups = scene.debug_effect_sprites(scene.world.clock_seconds);
    let drawn: usize = groups.iter().map(|(_, sprites)| sprites.len()).sum();
    assert!(
        drawn > 0,
        "менеджер обязан отдать рендеру спрайты: {groups:?}"
    );
    assert!(
        groups
            .iter()
            .flat_map(|(_, sprites)| sprites)
            .any(|sprite| matches!(
                sprite.orientation,
                crate::level::particles::SpriteOrientation::Triangle { .. }
            )),
        "при `game.marks_on_walls = 1` взрыв оставляет декаль-проекцию (`blackmark`): {groups:?}"
    );
    for (_, sprites) in &groups {
        for sprite in sprites {
            // Треугольник декали, спроецированной на геометрию уровня (`sub_424360`), лежит на ПОВЕРХНОСТИ, а не на земле гекса: на стене он поднимается до куба `[центр ∓ 1.1·R]`. Его высоту меряют тесты проектора (`logic::decal`, gpu `level_decals`), а этот проверяет посадку остальных спрайтов.
            if matches!(
                sprite.orientation,
                crate::level::particles::SpriteOrientation::Triangle { .. }
            ) {
                continue;
            }
            let ground = scene.ground_z_at(sprite.position);
            // Допустимы z-сдвиги слоёв (+0.2 у GrenadeEffect, +0.8 у ExplosionSmokeEffect, {ДИЗ} кейсы 2/12 `sub_49CE60`), поэтому коридор 0.85.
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

/// Деньги — ТАБЛИЧНАЯ запись (`equipment.txt: money`, item_model=equipment/money): их дроп обязан резолвиться настоящим скином, а не фолбэком `What_is.skin` («?» над каждым трупом мирного).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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
        .objects
        .drops
        .iter()
        .filter(|(_, ground)| matches!(ground.item, carried::Carried::Money(_)))
        .count();
    assert!(money_drops > 0, "у мирных есть деньги в карманах");
    for (_, ground) in scene.objects.drops.iter() {
        if matches!(ground.item, carried::Carried::Money(_)) {
            assert_eq!(
                scattered_skin_path(&ground.item, &scene.level.item_tables)
                    .as_deref()
                    .unwrap_or_default(),
                "animations/skins/items/equipment/money.skin",
                "деньги рисуются моделью денег, не What_is"
            );
        }
    }
}

/// НАСТОЯЩИЙ бросок fiery_grenade на настоящей карте обязан зажечь диск («огней на земле после огненной гранаты не было»). Диск считался по СИЛЁНОМУ гриду, а клетка посадки бывает заперта в нём целиком (мебель/закрытые двери — все рёбра 100): огонь взрывался «на столе» и не расползался.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_fiery_grenade_sets_real_ground_fire_on_h_house() {
    let mut scene = real_h_house();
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

/// Взрыв гранаты ЛОМАЕТ разрушаемое. Реальный бросок `army_grenade` (90 strike — единственная шипнутая граната с большим доставляемым уроном) по `cartonbox_05` h_house: ломается разрушаемое в пределах дальности гранаты от ФАКТИЧЕСКОЙ точки взрыва (гранату после касания может унести докат — физика оригинала, точка непредсказуема); повторный прогон того же взрыва не делает ничего. Затем детерминированный взрыв в центр самого ящика: меш скрыт из слепка уровня, гексы из реестра дверей освобождены, пять обломков-скинов лежат на земле, звук `model_destruct` резолвится данными, трасса несёт `object_smash`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_grenade_blast_smashes_destructibles_once_and_litters_debris_on_h_house() {
    let mut scene = real_h_house();
    let name = "cartonbox_05";
    let object = scene
        .objects
        .level
        .by_name(name)
        .find(|object| object.is_destructible())
        .expect("h_house ставит разрушаемый CartonBox_05")
        .clone();
    assert_eq!(object.crush_type, objects::CrushType::Wood);
    let centre = object.box_centre().expect("box_size есть");
    // Снапшот ДО броска: всё разрушенное после — дело рук этого взрыва.
    let destroyed_before: std::collections::BTreeSet<String> = scene
        .objects
        .level
        .iter()
        .filter(|object| scene.objects.level.is_destroyed(&object.name))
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
    // Сломано только разрушаемое в пределах дальности гранаты (`grenades.txt`, колонка `range`) от фактической точки взрыва: докат гранаты — физика оригинала, во что именно она попадёт, заранее не известно.
    let reach = scene
        .level
        .item_tables
        .grenades
        .get("army_grenade")
        .expect("army_grenade есть в grenades.txt")
        .range as f32;
    let destroyed_after: std::collections::BTreeSet<String> = scene
        .objects
        .level
        .iter()
        .filter(|object| scene.objects.level.is_destroyed(&object.name))
        .map(|object| object.name.clone())
        .collect();
    let broken: Vec<&String> = destroyed_after.difference(&destroyed_before).collect();
    assert!(
        !broken.is_empty(),
        "взрыв в мебели обязан что-то сломать: точка {blast_at:?}"
    );
    for name in broken {
        let object = scene
            .objects
            .level
            .by_name(name)
            .next()
            .expect("сломанный объект есть в слепке уровня");
        assert!(object.is_destructible(), "{name}: сломано неразрушаемое");
        let (low, high) = object.box_aabb().expect("у разрушаемого есть бокс");
        let distance = explosion::distance_to_box(blast_at, low, high);
        assert!(
            distance <= reach,
            "{name}: сломан за дальностью взрыва ({distance:.2} > {reach})"
        );
    }

    // Повторный прогон ТОГО ЖЕ взрыва — ничего: одноразовость (+400) на уровне фазы 1.
    let debris_before = scene.destruction.debris.len();
    scene.debug_drain_trace();
    scene.smash_destructibles(&explosion::Blast {
        point: blast_at,
        radius: 5.0,
        damage: [(1, 90.0), (6, 5.0), (0, 0.0)],
    });
    assert_eq!(
        scene
            .objects
            .level
            .iter()
            .filter(|object| scene.objects.level.is_destroyed(&object.name))
            .count(),
        destroyed_after.len(),
        "повторный взрыв не ломает"
    );
    assert_eq!(
        scene.destruction.debris.len(),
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

    // Детерминированный добивающий взрыв В ЦЕНТР ящика (та же фаза 1, точность абсолютная): ящик ломается, и всё его разрушение наблюдаемо.
    scene.smash_destructibles(&explosion::Blast {
        point: centre,
        radius: 2.0,
        damage: [(1, 1000.0), (0, 0.0), (0, 0.0)],
    });
    assert!(scene.objects.level.is_destroyed(name));
    assert_eq!(
        scene.destroy_object(name, "blast", None),
        None,
        "уже разрушен"
    );

    // Меш скрыт: дроу размещения опустошены в слепке, пересборка заказана.
    let placement_index = scene
        .objects
        .level
        .iter()
        .position(|object| object.name == name)
        .expect("размещение с тем же индексом, что запись");
    let draws: &[usize] = scene
        .objects
        .object_draws
        .get(&placement_index)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert!(!draws.is_empty(), "у ящика есть свои дроу");
    for &draw_index in draws {
        assert!(
            scene.world.prepared.draws[draw_index].indices.is_empty(),
            "дроу {draw_index} разрушенного ящика не рисуется"
        );
    }
    assert!(scene.world.gpu.is_none(), "заказана пересборка уровня");

    // Гексы освобождены: ящик — «дверь» глазами движка (DoorCells), force_open прошёл.
    let cells = scene.objects.doors.cells().cells(name).to_vec();
    assert!(
        !cells.is_empty(),
        "cartonbox_05 в реестре динамической проходимости"
    );
    assert_eq!(
        scene
            .objects
            .doors
            .get(name)
            .map(|door| (door.open, door.forced)),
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

    // Обломки: скины wood_1..5 (round-robin), стартуют ВНУТРИ объёма СВОЕЙ части и ЛЕТЯТ (тик `sub_4EF230` двигает их, LifeTime слоёв 10/7/12 с убирает). Реальный бросок сломал несколько частей: каждый обломок меряется габаритом СВОЕГО источника, то есть попадает хотя бы в один из разрушенных габаритов.
    let smashed_aabbs: Vec<([f32; 3], [f32; 3])> = scene
        .objects
        .level
        .iter()
        .filter(|object| scene.objects.level.is_destroyed(&object.name))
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
        !scene.destruction.debris.is_empty(),
        "взрыв в ящике сыплет обломки (слой Density=150 на мелкой части)"
    );
    // Полёт: один подшаг времени меняет позиции; полный срок (12 с > LifeTime всех трёх слоёв) убирает ВСЕ обломки — они исчезают в полёте, не оседая.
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
        scene.destruction.debris.is_empty(),
        "после 12 сек (LifeTime слоёв 10/7/12) обломков нет"
    );
    assert!(
        scene.debug_shard_pushes().is_empty(),
        "дерево осколков стекла не даёт"
    );

    // Звук — из данных: model_destruct несёт crush/wood_crash_01 в amb_onetime.
    let (group, variant) = scene
        .audio
        .effect_table
        .system_sound("model_destruct")
        .expect("система model_destruct звучит");
    assert_eq!(group, sound::GROUP_AMB_ONETIME);
    assert_eq!(variant, "sounds/crush/wood_crash_01.wav");

    // Телеметрия для харнесса, без фильтра по имени: реальный бросок сам мог сломать cartonbox_05 (посадка недетерминирована: докат), тогда его событие утекло в ПРЕДЫДУЩИЙ drain, а этот принёс только детерминированное добивание.
    let trace = scene.debug_drain_trace();
    assert!(
        trace.iter().any(|event| event.kind == "object_smash"),
        "трасса несёт object_smash: {trace:?}"
    );
}

/// Нарезка стекла (п.2 контракта `sub_4D0430`): крупный треугольник делится, пока площадь не упадёт ниже MaxSquare, мелкий живёт один; сумма площадей детей равна площади родителя (деление не теряет и не удваивает стекло); кап [`SHARD_CAP`] не даёт мегамешу съесть память.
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

/// `blast`-объект (crushtype blast; на h_house их 22) при разрушении НЕ даёт ни осколков, ни обломков, ни звука таблицы — ТОЛЬКО эффект `hit_medium_g_explosion` в центре AABB (`sub_4A03B0`: `obj+96 == 1` → `sub_49CE60`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_blast_object_plays_only_the_extra_explosion_effect() {
    let mut scene = real_h_house();
    let blast = scene
        .objects
        .level
        .iter()
        .find(|object| object.crush_type == objects::CrushType::Blast && object.is_destructible())
        .expect("h_house ставит blast-объекты")
        .clone();
    scene.destroy_object(
        &blast.name,
        "blast",
        Some(blast.box_centre().unwrap_or([0.0; 3])),
    );
    assert!(scene.objects.level.is_destroyed(&blast.name));
    // Виден ровно доп. взрыв (9 слоёв системы — по живому эффекту на слой) и ничего больше: ни model_destruct, ни wood_destruct.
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
    assert!(
        scene.destruction.debris.is_empty(),
        "blast не даёт обломков-скинов"
    );
    assert!(
        scene.debug_shard_pushes().is_empty(),
        "blast не даёт осколков"
    );
    // Звука таблицы нет: у blast ветка звука отсутствует (switch default `sub_4A03B0`), model_destruct для взрыва не играл бы вовсе.
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_fiery_grenade_lights_a_disc_of_wedges_not_a_single_hearth() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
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
    for _ in 0..=effects::GROUND_FLAME_TURNS {
        scene.audio.effects.risk_site_tick();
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
    // RiskSiteImp+4 = сумма flame-пары fiery_grenade (basic 10 strike / additional 10 flame) БЕЗ затухания: `sub_430BD0` передаёт сырую пару.
    assert!(burning
        .iter()
        .all(|&cell| scene.debug_fire_amount_at(cell) == Some(10.0)));
    // ground_flame на каждый клин: «диск» виден и в живом списке эффектов.
    assert_eq!(
        scene
            .debug_effect_systems()
            .iter()
            .filter(|name| **name == effects::GROUND_FLAME)
            .count(),
        fires,
        "по одному ground_flame на клин"
    );

    // Жизнь в ХОДАХ: три походовых тика гасят ВСЕ клинья и чистят поле клеток (слот 4 `sub_529760` + слот 0 `sub_526480`).
    for _ in 0..=effects::GROUND_FLAME_TURNS {
        scene.audio.effects.risk_site_tick();
    }
    assert_eq!(scene.debug_ground_fire_count(), 0);
    assert!(scene.debug_burning_cells().is_empty());
}

/// Декаль смерти `hit_blood_spot` (контракт `sub_546CC0`): обе человеческие стратегии гибели кладут «большое пятно крови» в позиции тела, пока шипнутый флаг `blood` (`unit_inv.txt`, строка `blood 1`) включён; с нулевым пятна нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_death_lays_the_blood_spot_decal_only_while_the_blood_flag_is_on() {
    const BLOOD_SPOTS: [&str; 3] = ["blood_spot", "blood_spot2", "blood_spot3"];
    let mut scene = real_level("h_sandbox");
    let victim = scene
        .bodies()
        .find(|&(_, placement)| placement.health.is_some())
        .map(|(number, _)| number)
        .expect("на h_sandbox есть живое тело");
    assert!(
        scene.level.unit_inv.is_some(),
        "unit_inv.txt загружен — гейт `blood` читается из данных"
    );
    scene.debug_kill_body(victim, None);
    let laid = scene.debug_effect_sprites(scene.world.clock_seconds);
    assert!(
        laid.iter().any(|(material, group)| {
            BLOOD_SPOTS.contains(&material.as_str()) && !group.is_empty()
        }),
        "смерть кладёт пятно крови: {laid:?}"
    );

    // Тот же смертельный исход с выключенным флагом: декали НЕТ.
    let mut quiet = real_level("h_sandbox");
    let mut inv = quiet.level.unit_inv.expect("unit_inv.txt загружен");
    inv.blood = 0.0;
    quiet.level.unit_inv = Some(inv);
    quiet.debug_kill_body(victim, None);
    let laid_quiet = quiet.debug_effect_sprites(quiet.world.clock_seconds);
    assert!(
        laid_quiet
            .iter()
            .all(|(material, _)| !BLOOD_SPOTS.contains(&material.as_str())),
        "blood = 0: пятна крови нет: {laid_quiet:?}"
    );
}

/// «Кружочки вокруг машины не появляются»: кольцо носителя обязано выступать за корпус — `SetEffect` (слот 24 `sub_449A90`) меряет радиус по САМОЙ сущности; табличный `Radius=0.5` у `large`-корпуса прятал кольцо внутри машины. Кольцо выделения бойца в машине шире, чем у того же бойца пешком.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_carriers_selection_ring_clears_its_hull() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    assert!(
        scene.body(jeep).footprint_rings >= 1,
        "jeep (large) обязан иметь габаритные кольца"
    );
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    let ring_radius = |scene: &mut GameScene| {
        let groups = scene.debug_selection_ring_sprites();
        let sprites: Vec<_> = groups.iter().flat_map(|(_, list)| list.iter()).collect();
        assert!(!sprites.is_empty(), "кольцо обязано рисоваться");
        let count = sprites.len() as f32;
        let centre = [
            sprites.iter().map(|s| s.position[0]).sum::<f32>() / count,
            sprites.iter().map(|s| s.position[1]).sum::<f32>() / count,
        ];
        sprites
            .iter()
            .map(|s| {
                ((s.position[0] - centre[0]).powi(2) + (s.position[1] - centre[1]).powi(2)).sqrt()
            })
            .sum::<f32>()
            / count
    };
    scene.debug_select(moru);
    let on_foot = ring_radius(&mut scene);
    assert!(scene.debug_board_carrier(jeep, moru));
    scene.debug_select(moru);
    let seated = ring_radius(&mut scene);
    assert!(
        seated > on_foot,
        "кольцо носителя ({seated:.2}) обязано быть шире кольца пешего бойца ({on_foot:.2})"
    );
}

/// «Кружочки остаются рядом с трамваем»: кольцо выделения сидящего рисуется вокруг НОСИТЕЛЯ, а не на устаревшей клетке бойца. У оригинала кольцо — реакция графа на выделение (`sub_548020`/`sub_548410` → `sub_547D10(this,3,…)`, разведка `…crew-of-vanishing-carrier.md` §3), у скрытой фигуры эффекты сняты (`sub_4444A0`), а `Selector` (хвост `sub_572F80`) активирует и носитель.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

/// Метатель игрока h_house со статами `people.txt` — стенд бросков экрана.
fn a_shield_thrower(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| {
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && placement.strength.is_some()
                && placement.dexterity.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house places a player body with people.txt stats")
}

/// Кладёт `standart_shield` в слот 24 и делает его активным; возврат — `charge` и `range` строки `equipment.txt`.
fn arm_a_shield(scene: &mut GameScene, thrower: usize) -> (i32, f32) {
    let row = scene
        .level
        .item_tables
        .equipment
        .get("standart_shield")
        .expect("equipment.txt carries standart_shield")
        .clone();
    let (charge, range) = (row.charge.expect("charge"), row.range.expect("range"));
    let mut storage = crate::logic::death::Inventory::<carried::Carried>::new();
    storage.grow_to(27);
    storage.place(24, carried::Carried::Shield("standart_shield".to_owned()));
    scene.body_mut(thrower).inventory = storage;
    scene.body_mut(thrower).fast_access = true;
    scene.body_mut(thrower).fast_access_slot = Some(24);
    (charge, range)
}

/// Кадр настоящего цикла броска: часы уровня вперёд на кадр, затем тик активных бросков (НЕ [`GameScene::debug_finish_throw`]).
fn step_throw_frame(scene: &mut GameScene, dt: f32) {
    scene.world.clock_seconds += dt;
    scene.advance_active_throw(dt);
}

/// Щит БРОСАЮТ тем же путём, что гранату (`ThingThrowManager` `sub_5AE600`: класс `& 0x300` → `CameraShieldThrowManager`), но он не взрывается: по прилёту `sub_5BEEE0` ставит запись в пул щитов, предмет уходит из рюкзака,
/// живёт `charge` ходов игрока (`sub_52C4C0`) и пока стоит, держит эффект `effects_visuals`. Радиус — колонка `range`.
/// {ВЫВ} Правило порта: полёт кончается ПЕРВЫМ контактом (отражённого сегмента нет), поэтому запись встаёт в ФАКТИЧЕСКОЙ точке посадки, а не в точке прицела, как у стока.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_thrown_shield_stands_on_its_actual_landing_lives_its_charge_and_leaves_the_pack() {
    let mut scene = real_h_house();
    let thrower = a_shield_thrower(&scene);
    let (charge, range) = arm_a_shield(&mut scene, thrower);
    let aim = {
        let at = scene.body(thrower).position;
        [at[0] + 1.0, at[1], at[2]]
    };
    assert!(
        scene.debug_throw_between(thrower, aim),
        "a shield is a mask-772 item: the throw is accepted"
    );
    assert!(
        scene.debug_shields().is_empty(),
        "nothing stands before the shield lands"
    );
    // Время и точка установки — настоящими кадрами, без `debug_finish_throw`: срок полёта берём у живой активности.
    let frame = 1.0 / 30.0;
    let (mut due, mut placed_at) = (None, None);
    for _ in 0..600 {
        step_throw_frame(&mut scene, frame);
        if let Some((_, deadline)) = scene
            .debug_active_throw()
            .filter(|(_, deadline)| *deadline < f32::MAX)
        {
            due.get_or_insert(deadline);
        }
        if !scene.debug_shields().is_empty() {
            placed_at = Some(scene.world.clock_seconds);
            break;
        }
    }
    let due = due.expect("the flight starts and gets a detonation deadline");
    let placed_at = placed_at.expect("the shield lands");
    assert!(
        placed_at > due && placed_at <= due + 2.0 * frame,
        "the shield is placed on the first frame past the flight deadline: due {due:.3}, placed {placed_at:.3}"
    );
    assert_eq!(
        scene.body(thrower).inventory.slot(24),
        None,
        "the shield left the pack (`sub_51F670`) and is not coming back"
    );
    let shields = scene.debug_shields();
    assert_eq!(shields.len(), 1, "one shield stands: {shields:?}");
    let (at, turns, radius) = shields[0];
    let flight = scene
        .debug_last_flight()
        .expect("the flight is recorded")
        .clone();
    assert_eq!(
        flight.bounces, 1,
        "the shield flight ends on its first contact, with no reflected segment"
    );
    assert!(
        (at[0] - flight.landing[0]).abs() < 1e-3 && (at[1] - flight.landing[1]).abs() < 1e-3,
        "the record stands where the parabola landed: placed {at:?}, landing {:?}",
        flight.landing
    );
    assert!(
        (at[0] - aim[0]).hypot(at[1] - aim[1]) < 0.5 && (at[2] - aim[2]).abs() < 0.1,
        "a short throw still lands beside the aim: placed {at:?}, aim {aim:?}"
    );
    assert_eq!(turns, charge, "lifetime is the `charge` column");
    assert!(
        (radius - range).abs() < f32::EPSILON,
        "radius is the `range` column"
    );
    assert!(
        scene.audio.effects.live_systems().contains(&"spc_shield"),
        "the placed shield plays its effects_visuals system: {:?}",
        scene.audio.effects.live_systems()
    );
    // Каждое начало хода игрока снимает единицу; на последней запись и эффект исчезают.
    for _ in 0..charge - 1 {
        scene.tick_shields();
        assert_eq!(scene.debug_shields().len(), 1, "still standing");
    }
    scene.tick_shields();
    assert!(
        scene.debug_shields().is_empty(),
        "gone after `charge` turns"
    );
    assert!(
        !scene.audio.effects.live_systems().contains(&"spc_shield"),
        "and its effect is stopped with it"
    );
}

/// {ВЫВ} Предел отскоков `unit_inv.txt` не двигает экран: при `0` и `1` одинаковы время полёта и точка
/// установки, отскок ровно один (первый контакт). Обычная граната предел читает по-прежнему: `0` — один
/// отскок, `1` — два.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shield_ignores_the_bounce_limit_while_grenades_keep_it() {
    let frame = 1.0 / 30.0;
    let shield_flight = |limit: i32| -> (f32, [f32; 3], u32) {
        let mut scene = real_h_house();
        let thrower = a_shield_thrower(&scene);
        arm_a_shield(&mut scene, thrower);
        let mut inv = scene.level.unit_inv.expect("unit_inv.txt loads");
        inv.grenade_max_bounce = limit;
        scene.level.unit_inv = Some(inv);
        let aim = {
            let at = scene.body(thrower).position;
            [at[0] + 1.0, at[1], at[2]]
        };
        assert!(scene.debug_throw_between(thrower, aim), "бросок состоялся");
        for _ in 0..600 {
            step_throw_frame(&mut scene, frame);
            if !scene.debug_shields().is_empty() {
                let flight = scene.debug_last_flight().expect("полёт записан").clone();
                let (at, _, _) = scene.debug_shields()[0];
                return (flight.duration, at, flight.bounces);
            }
        }
        panic!("экран не встал при пределе отскоков {limit}");
    };
    let (duration0, at0, bounces0) = shield_flight(0);
    let (duration1, at1, bounces1) = shield_flight(1);
    assert_eq!(
        (duration0, at0, bounces0),
        (duration1, at1, bounces1),
        "экран не зависит от предела отскоков"
    );
    assert_eq!(bounces0, 1, "экран кончается первым контактом");

    let grenade_bounces = |limit: i32| -> u32 {
        let mut scene = real_h_house();
        let thrower = a_shield_thrower(&scene);
        let mut inv = scene.level.unit_inv.expect("unit_inv.txt loads");
        inv.grenade_max_bounce = limit;
        scene.level.unit_inv = Some(inv);
        let hands = crate::logic::death::Group::Hands
            .range(scene.body(thrower).inventory.slot_count())
            .start;
        scene.body_mut(thrower).fast_access = false;
        scene
            .body_mut(thrower)
            .inventory
            .place(hands, carried::Carried::Grenade("handy_grenade".to_owned()));
        let aim = {
            let at = scene.body(thrower).position;
            [at[0] + 1.0, at[1], at[2]]
        };
        assert!(
            scene.debug_throw_between(thrower, aim),
            "бросок гранаты состоялся"
        );
        scene.debug_finish_throw();
        scene
            .debug_last_flight()
            .expect("полёт гранаты записан")
            .bounces
    };
    assert_eq!(
        grenade_bounces(0),
        1,
        "обычная граната: предел 0 — один отскок"
    );
    assert_eq!(
        grenade_bounces(1),
        2,
        "обычная граната: предел 1 — два отскока"
    );
}

/// {ВЫВ} Препятствие перед точкой прицела: полёт кончается на стеклянной панели, а опоры под её точкой
/// контакта нет — экран не создаётся (ни в панели, ни за ней). Предмет при этом уже покинул рюкзак.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shield_thrown_at_a_point_behind_a_pane_stops_at_the_pane_and_is_not_created() {
    let mut scene = real_level("police_dept");
    let crossing = super::breakage::find_a_pane_crossing(&mut scene);
    let thrower = scene
        .bodies()
        .find(|(_, placement)| placement.strength.is_some() && placement.dexterity.is_some())
        .map(|(number, _)| number)
        .expect("police_dept places a body with people.txt stats");
    {
        let body = scene.body_mut(thrower);
        body.strength = Some(90);
        body.dexterity = Some(90);
    }
    assert!(scene.debug_teleport_body(thrower, crossing.from_hex));
    arm_a_shield(&mut scene, thrower);
    let aim = scene.world.grid.clone().expect("сетка").hexes[crossing.to_hex].center;
    assert!(scene.debug_throw_between(thrower, aim), "бросок состоялся");
    scene.debug_finish_throw();
    let flight = scene.debug_last_flight().expect("полёт записан").clone();
    let start_side = super::breakage::side(
        scene.world.grid.clone().expect("сетка").hexes[crossing.from_hex].center,
        crossing.crossing,
        crossing.normal,
    );
    assert!(
        super::breakage::side(flight.landing, crossing.crossing, crossing.normal) * start_side
            > 0.0,
        "посадка экрана на стороне бросающего, до панели: {:?}",
        flight.landing
    );
    assert!(
        scene.debug_shields().is_empty(),
        "под точкой контакта с панелью нет опоры — экран не создаётся: {:?}",
        scene.debug_shields()
    );
    assert_eq!(
        scene.body(thrower).inventory.slot(24),
        None,
        "предмет уже покинул рюкзак на кадре броска"
    );
}

/// Опора под посадкой: ровная поверхность принимается, висящая над ней точка — нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shield_stand_needs_a_surface_right_under_the_landing() {
    let scene = real_h_house();
    let at = scene.body(a_shield_thrower(&scene)).position;
    let floor = scene
        .shield_stand([at[0] + 1.0, at[1], at[2]])
        .expect("пол под точкой броска");
    assert!(
        (floor[2] - at[2]).abs() < 0.1,
        "опора — пол на уровне клетки: {floor:?} против {at:?}"
    );
    assert!(
        scene
            .shield_stand([at[0] + 1.0, at[1], at[2] + 5.0])
            .is_none(),
        "висящая точка без опоры в пределах допуска не принимается"
    );
}

/// Пуля, чей луч пересекает щит, ловится им: исход `5`, урона нет, патрон потрачен, играет `hit_shield`. Контроль без щита на той же паре тел бьёт.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_bullet_through_a_shield_is_caught_and_does_no_damage() {
    let mut scene = real_level("prison");
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables).is_none() {
            continue;
        }
        for target in numbers.iter().copied() {
            if shooter == target
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
                || !r6_line(&scene, shooter, target).is_clear()
            {
                continue;
            }
            pair = Some((shooter, target));
            break 'search;
        }
    }
    let (shooter, target) = pair.expect("prison offers one clear line of fire");
    let hurt = |scene: &mut GameScene| -> bool {
        let full = scene.body(target).health;
        scene.body_mut(shooter).current_mp = Some(500);
        let (shooter_pos, target_pos) = (scene.body(shooter).position, scene.body(target).position);
        let fired = scene.fire_between(shooter, target);
        scene.debug_finish_shot();
        let damaged = scene
            .try_body(target)
            .is_none_or(|placement| placement.health != full);
        if scene.try_body(target).is_some() {
            scene.body_mut(target).health = full;
        }
        scene.body_mut(shooter).position = shooter_pos;
        scene.body_mut(target).position = target_pos;
        fired && damaged
    };
    // Контроль: без щита выстрелы по этой паре попадают хоть раз.
    assert!(
        (0..40).any(|_| hurt(&mut scene)),
        "control: the unshielded pair takes damage"
    );
    // Щит в середине отрезка, цилиндр от ступней стрелка.
    let (a, b) = (scene.body(shooter).position, scene.body(target).position);
    let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, a[2].min(b[2])];
    scene.place_shield(
        middle,
        &ShieldCharge {
            turns: 3,
            radius: 1.0,
            effect: "spc_shield".to_owned(),
        },
    );
    assert!(
        !(0..40).any(|_| hurt(&mut scene)),
        "every bullet through the shield is caught: no damage"
    );
    assert!(
        scene.inflight.shield_arrivals.is_empty(),
        "every caught bullet arrived and was consumed"
    );
    assert!(
        scene.audio.effects.live_systems().contains(&"hit_shield"),
        "the catch plays hit_shield at arrival: {:?}",
        scene.audio.effects.live_systems()
    );
}

/// Пара «вооружённый стрелок → цель с чистой линией огня» на `prison`; у всех тел пары огромный запас ОЗ, у стрелка — точность наверняка.
fn shield_duel() -> (GameScene, usize, usize) {
    let mut scene = real_level("prison");
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        if carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables).is_none() {
            continue;
        }
        for target in numbers.iter().copied() {
            if shooter != target
                && scene
                    .try_body(target)
                    .is_some_and(|placement| placement.health.is_some())
                && r6_line(&scene, shooter, target).is_clear()
            {
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) = pair.expect("prison offers one clear line of fire");
    for body in [shooter, target] {
        scene.body_mut(body).health = Some(health::Health::full(100_000));
    }
    scene.body_mut(shooter).accuracy_bonus = 10_000;
    (scene, shooter, target)
}

/// Сколько ОЗ потеряли стрелок и цель за `shots` выстрелов (между выстрелами ОЗ и места возвращаются).
fn shield_series(scene: &mut GameScene, shooter: usize, target: usize, shots: usize) -> (i32, i32) {
    let (mut shooter_lost, mut target_lost) = (0, 0);
    for _ in 0..shots {
        let positions = (scene.body(shooter).position, scene.body(target).position);
        let pack = scene.body(shooter).inventory.clone();
        scene.body_mut(shooter).current_mp = Some(500);
        let fired = scene.fire_between(shooter, target);
        scene.debug_finish_shot();
        assert!(fired, "the shot is accepted");
        for (body, lost) in [(shooter, &mut shooter_lost), (target, &mut target_lost)] {
            let health = scene.body(body).health.expect("pool");
            *lost += health.max - health.current;
            scene.body_mut(body).health = Some(health::Health::full(health.max));
        }
        scene.body_mut(shooter).inventory = pack;
        scene.body_mut(shooter).position = positions.0;
        scene.body_mut(target).position = positions.1;
    }
    (shooter_lost, target_lost)
}

fn place_test_shield(scene: &mut GameScene, at: [f32; 3], radius: f32) {
    scene.place_shield(
        at,
        &ShieldCharge {
            turns: 3,
            radius,
            effect: "spc_shield".to_owned(),
        },
    );
}

/// Снаряд щит не гасит: {ДИЗ} исход `5` зовёт слот 3 `ParadiseExpMan`, а слоты 1-3 его vtable (`0x682C44`) — одна `sub_40D5A0`, та же, что у попадания. Граната подствольника (`standart_grenade`, радиус 5) взрывается на стенке щита радиуса 1 вокруг цели и ранит её.
/// Раньше порт на исходе `5` выходил до взрыва: щит держал ракеты и гранаты целиком.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shell_caught_by_a_shield_explodes_on_its_wall_and_wounds_the_body_inside() {
    let (mut scene, shooter, target) = shield_duel();
    let hands = crate::logic::death::Group::Hands
        .range(scene.body(shooter).inventory.slot_count())
        .start;
    scene.body_mut(shooter).inventory.place(
        hands,
        carried::Carried::Weapon {
            weapon: "bull".to_owned(),
            ammo: Some("standart_grenade".to_owned()),
            rounds: Some(5),
        },
    );
    let centre = scene.body(target).position;
    place_test_shield(&mut scene, centre, 1.0);
    let (_, target_lost) = shield_series(&mut scene, shooter, target, 1);
    let blast = scene.debug_last_blast_point().expect("the shell went off");
    let off_axis = ((blast[0] - centre[0]).powi(2) + (blast[1] - centre[1]).powi(2)).sqrt();
    assert!(
        (0.5..=1.01).contains(&off_axis),
        "the shell blew up on the shield wall, {off_axis} from the axis"
    );
    assert!(
        target_lost > 0,
        "the blast on the wall reaches the body inside"
    );
    assert!(
        scene.audio.effects.live_systems().contains(&"hit_shield"),
        "the catch still plays hit_shield"
    );
    assert!(scene.inflight.shield_arrivals.is_empty());
}

/// Обычная пуля, упёршаяся в стенку щита, бьёт блоком радиуса `0.1` в точке на стенке ({ДИЗ sub_401760}): стенка, проходящая сквозь тело цели, её не защищает. Щит радиуса 1 стоит ЗА целью так, что ближняя к стрелку стенка идёт через неё.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_bullet_caught_on_a_shield_wall_through_the_target_still_wounds_it() {
    let (mut scene, shooter, target) = shield_duel();
    let (a, b) = (scene.body(shooter).position, scene.body(target).position);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = (dx * dx + dy * dy).sqrt();
    let centre = [b[0] + dx / length, b[1] + dy / length, a[2].min(b[2])];
    place_test_shield(&mut scene, centre, 1.0);
    let (shooter_lost, target_lost) = shield_series(&mut scene, shooter, target, 20);
    assert!(
        target_lost > 0,
        "the wall runs through the target: it is wounded"
    );
    assert_eq!(shooter_lost, 0, "a plain bullet never hurts its shooter");
}

/// Из-под щита не выстрелить: дуло внутри цилиндра, ближний корень луча позади (`t <= 0`), дальний — стенка на выходе ловит пулю ({ДИЗ sub_4B0260}). Щит, из которого дуло торчит наружу, пулю не держит: оба корня позади.
/// Решает только точка дула (кость руки + `barrel` оружия, `sub_5BA800`), не клетка стрелка; без окна костей нет, и дуло — на оси тела, поэтому щит ставится относительно самой точки дула.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shooter_under_a_shield_hits_only_when_the_muzzle_sticks_out() {
    let (mut scene, shooter, target) = shield_duel();
    let feet = scene.body(shooter).position;
    let muzzle = scene.debug_bullet_muzzle(shooter).expect("armed");
    let aim = scene.body(target).position;
    let (dx, dy) = (aim[0] - muzzle[0], aim[1] - muzzle[1]);
    let length = (dx * dx + dy * dy).sqrt();
    // Щит радиуса 1 позади дула: дуло в 5 см от стенки снаружи, стрелок почти весь внутри.
    let behind = [
        muzzle[0] - dx / length * 1.05,
        muzzle[1] - dy / length * 1.05,
        feet[2],
    ];
    place_test_shield(&mut scene, behind, 1.0);
    let (_, through) = shield_series(&mut scene, shooter, target, 20);
    assert!(through > 0, "the muzzle sticks out: bullets fly");
    // Тот же щит, сдвинутый на 10 см вперёд: дуло в 5 см внутри.
    let _ = scene.inflight.shields.clear();
    let inside = [
        muzzle[0] - dx / length * 0.95,
        muzzle[1] - dy / length * 0.95,
        feet[2],
    ];
    place_test_shield(&mut scene, inside, 1.0);
    let (_, held) = shield_series(&mut scene, shooter, target, 20);
    assert_eq!(
        held, 0,
        "the muzzle is inside: the far wall catches every bullet"
    );
}

/// Скриптовый `destruct` взрывает и объект без прочности ({ДИЗ `sub_430BD0`}: у радиуса 0 фаза 2 гейтится только «меш есть / цел / не `invisible`», хвост `sub_4368E0` → `sub_4A03B0` играет эффект материала). {ДАН} «Власть Закона», `delichi_1`: лифты `delichi_lift_1..4` — `CrushType Blast` без `hitpoints`; сцена `new_zone` (открыли ворота к лифтам) зовёт `destruct` всех четырёх. Раньше порт прятал их молча — взрыва не было.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn script_destruct_of_a_blast_object_without_hitpoints_plays_the_explosion() {
    use crate::logic::pol::world::ScriptWorld;
    let Some(base) = crate::test_support::paths::stock_dir()
        .filter(|dir| dir.join("Data").is_dir() && dir.join("PoLmis").is_dir())
    else {
        crate::testkit::skip::no_data("нет данных «Власти Закона» (KDR_STOCK_DIR) —");
        return;
    };
    install_triggerless_campaign();
    let mut scene = GameScene::load_debug(
        Rc::new(Assets::new(base)),
        "delichi_1",
        &DebugOptions::default(),
        &SystemConfig::default(),
    )
    .expect("delichi_1 must load");
    let lift = "delichi_lift_1";
    let object = scene
        .objects
        .level
        .iter()
        .find(|object| object.name.eq_ignore_ascii_case(lift))
        .expect("СТЕНД: на delichi_1 есть delichi_lift_1");
    assert_eq!(object.crush_type, objects::CrushType::Blast, "СТЕНД");
    assert!(!object.is_destructible(), "СТЕНД: у лифта нет hitpoints");
    assert!(
        !scene
            .audio
            .effects
            .live_systems()
            .contains(&"hit_medium_g_explosion"),
        "СТЕНД: взрыва до destruct нет"
    );
    scene.destruct(lift);
    assert!(scene.objects.level.is_destroyed(lift), "лифт разрушен");
    assert!(
        scene
            .audio
            .effects
            .live_systems()
            .contains(&"hit_medium_g_explosion"),
        "destruct лифта играет взрыв: {:?}",
        scene.audio.effects.live_systems()
    );
}

/// Вспышка взрыва проверяет видимость с камеры до первого кадра ({ДИЗ sub_4EB150}: `ShotTracer` камера→центр, `|d| − 0.1`, маска `22`; любое попадание — `this+160 = 1`). Вспышка в открытом воздухе перед камерой рисуется, вспышка под полом гаснет, не нарисовавшись; остальные слои взрыва не трогаются.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_explosion_flash_hidden_from_the_camera_is_cancelled_before_its_first_frame() {
    let mut scene = real_level("h_house");
    quiet_after_load();
    let body = squad_body(&scene);
    let feet = scene.body(body).position;
    let camera = scene.rig.camera.position();
    let toward = (Vec3::from_array(feet) - camera).normalize();
    let open_air = (camera + toward * 2.0).to_array();
    let buried = [feet[0], feet[1], feet[2] - 30.0];
    let flashes = |scene: &GameScene| {
        scene
            .audio
            .effects
            .sprites_by_material(scene.world.clock_seconds)
            .into_iter()
            .filter(|(material, _)| material == "hit_flash_yellow")
            .map(|(_, sprites)| sprites.len())
            .sum::<usize>()
    };
    for (point, expected_visible) in [(open_air, true), (buried, false)] {
        scene.audio.effects = crate::level::effects::EffectManager::new(1.0);
        let clock = scene.world.clock_seconds;
        scene.audio.effects.play_ground(
            &scene.audio.effect_table,
            "hit_medium_g_explosion_fire",
            point,
            point,
            point[2],
            clock,
        );
        assert!(flashes(&scene) > 0, "СТЕНД: вспышка родилась");
        scene.probe_effect_visibility();
        scene.audio.effects.tick(clock);
        assert_eq!(
            flashes(&scene) > 0,
            expected_visible,
            "вспышка в {point:?} (камера {camera:?})"
        );
        assert!(
            scene
                .audio
                .effects
                .sprites_by_material(clock)
                .iter()
                .any(|(material, _)| material == "hit_grenade_explosion"),
            "огонь взрыва остаётся при любой видимости вспышки"
        );
    }
}
