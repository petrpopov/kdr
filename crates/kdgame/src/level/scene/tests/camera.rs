//! Тесты сцены: камера и скрытое движение.

use super::*;

/// «Сам-Ли появился, но заговорить не получается — курсор не меняется, и хакер проходит сквозь него». Торговец был исключён из ТРЁХ мест сразу — занятости клеток, луча наведения и подхода, — и все три исключения держались на «торговец не рисуется вовсе»; утверждение умерло вместе с прошлой правкой, осталась фигура-призрак. Проверяются обе половины замера: клетка занята (сквозь него не пройти) и луч курсора его находит (курсор сменится, разговор начнётся).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_trader_occupies_his_hex_and_the_cursor_ray_finds_him() {
    let mut scene = real_level("china_town");
    let trader = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "samlee")
        .map(|(number, _)| number)
        .expect("china_town сажает Сам-Ли");
    let hex = scene.body(trader).hex;

    assert_eq!(
        scene.occupancy_by_hex().get(hex).copied().flatten(),
        Some(u32::try_from(trader).expect("индекс тела влезает в u32")),
        "клетка торговца обязана быть занята им самим -- «хакер проходит сквозь него»"
    );

    // Тест мерит луч курсора, не зрение: торговец вне зоны видимости отряда, и туман (рендер прячет и мирных) снял бы его с луча.
    scene.debug_mark_ever_seen(trader);
    let position = scene.body(trader).position;
    scene.center_camera_on_body_over(position, 0.0);
    scene.settle_camera();
    scene.input.frame_size = (800, 600);
    scene.input.cursor_screen = Some((400.0, 300.0));
    scene.rig.tactical_cursor = true;
    scene.update_cursor_pick();
    let pick = scene
        .cursor
        .pick
        .expect("наведение обязано что-то посчитать");
    assert!(
        matches!(pick, Pick::Body { id, .. } if id as usize == trader),
        "луч курсора обязан найти торговца -- «курсор не меняется, игра его не видит»; \
             получено {pick:?}"
    );
}

/// Номер, из глаз которого смотрела камера, уходит с карты — камера отцепляется ТУТ ЖЕ, не дожидаясь кадра. Раньше это держала покадровая проверка `drive_person_camera`, а она спрашивает по НОМЕРУ: слот, который успел занять новый жилец с непустой костью `view_bone`, отвечал «тело есть», и камера оставалась в чужой голове; к тому же тот же номер выбрасывает тело из кандидатов курсора, и новый жилец перестал бы ловиться наведением. Краснеет на прежнем поведении ([`GameScene::forget_body_number`] камеры не касался: сразу после `disappear` она всё ещё числилась привязанной к снятому номеру). Ввод настоящий: глагол `disappear(X)` очереди актов — тот, которым `_bus_turn.act` каждый ход снимает автобусы.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_body_that_disappears_takes_the_person_camera_out_of_its_head() {
    let mut scene = real_h_house();
    let hero = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игрока стоит Хакер");
    assert!(scene.debug_select(hero), "боец отряда обязан выделяться");
    scene.debug_toggle_person_camera();
    assert_eq!(
        scene.debug_person_camera_body(),
        Some(hero),
        "кнопка «глаза» не вошла в режим -- проверять было бы нечего"
    );

    let taken = scene.disappear("player");
    assert_eq!(taken, 1, "глагол не снял бойца с карты");
    assert!(scene.try_body(hero).is_none(), "номер не освободился");

    assert_eq!(
        scene.debug_person_camera_body(),
        None,
        "камера осталась привязана к снятому номеру #{hero}: первый же новый жилец слота \
             получит чужой вид из глаз и молча выпадет из наведения"
    );
}

/// Один прогон обеих половин проверок 2 и 3: помеха встаёт на линию УЖЕ ПОСЛЕ предвыстрельной проверки, и дальше решает только трассировка САМОЙ пули. Это не искусственная поза, а форма тракта оригинала: `sub_5BA230` считает точку прицела, право стрелять и разброс РОВНО ОДИН РАЗ на очередь (`if (счётчик == 1) sub_5BDCA0 else sub_5BDE90`), а каждая пуля трассирует сама; широкую маску предвыстрельной проверки и узкую маску пули различить можно только там, где линия изменилась между ними.
/// `None` значит РОВНО ОДНО: файлов игры нет (см. [`r6_h_house_with_a_bus`]). Любая другая несобравшаяся часть стенда — паника с ЕЁ причиной: иначе пять поводов свелись бы к одному сообщению, и четыре из пяти раз оно врало бы. Иначе отдаёт «поймала ли пулю помеха» (пуля обязана вылететь: помеха враждебна стрелку, отказа линии нет).
fn r6_bullet_run(seat_the_blocker: bool, attach_camera_to_blocker: bool) -> Option<bool> {
    let (mut scene, bus) = r6_h_house_with_a_bus()?;
    let enemies = r6_enemy_people(&scene);
    let squad: Vec<usize> = scene
        .player_squad_people()
        .map(|(number, _)| number)
        .collect();
    let (shooter, target) = r6_shooting_pair(&scene, &enemies, &enemies).unwrap_or_else(|| {
        panic!(
            "СТЕНД НЕ СОБРАЛСЯ: среди {} врагов h_house не нашлось ни одной пары, по которой \
                 выстрел проходит (чистая линия, очки хода, патроны). Проверять маску не на чем",
            enemies.len()
        )
    });
    // Помеха — боец отряда: стрелку-врагу он враждебен, и проверка тел первой пули (`sub_5B9540` шаг 2, широкая маска — сидящего она видит) его пропускает. Дальше решает только трасса САМОЙ пули.
    let blocker = *squad
        .first()
        .expect("СТЕНД НЕ СОБРАЛСЯ: на h_house нет ни одного бойца отряда игрока");
    const MAGAZINE: i32 = 30;
    assert!(
        r6_load_magazine(&mut scene, shooter, MAGAZINE),
        "СТЕНД НЕ СОБРАЛСЯ: стрелку #{shooter} не удалось зарядить магазин -- активного \
             оружия у него нет, и «сколько патронов осталось» ничего не покажет"
    );
    // Точность за сотню: попадание без броска, пуля идёт ровно по прицелу — через помеху.
    scene.body_mut(shooter).accuracy = Some(1000.0);
    if attach_camera_to_blocker {
        assert!(scene.debug_select(blocker));
        scene.debug_toggle_person_camera();
        assert_eq!(
            scene.debug_person_camera_body(),
            Some(blocker),
            "кнопка «глаза» не вошла в режим"
        );
    }
    if seat_the_blocker {
        // `armored_vechicle` стоит в h_house.txt с `team=enemy`, и `spawnz` её применяет: бойца отряда такая машина не берёт (`sub_5804D0`). Проверка — про маску пули по сидящему, не про посадку: носитель делается ничейным.
        assert!(scene.debug_set_body_team(bus, registry::TEAM_CREATED));
        assert!(
            scene.debug_board_carrier(bus, blocker),
            "посадка не состоялась -- дальше мерили бы не маску"
        );
    }
    // Линия чиста: помеха стоит там, где стояла.
    assert!(
        scene.debug_fire_between(shooter, target),
        "предвыстрельная проверка отказала на чистой линии"
    );
    assert!(scene.debug_shot_playing(), "очередь пуль не завелась");
    // Теперь помеха встаёт ровно посередине.
    r6_block_the_line(&mut scene, shooter, target, blocker);

    let blocker_hp = scene.body(blocker).health.as_ref().map(|h| h.current);
    scene.debug_finish_shot();
    let left = r6_rounds_left(&scene, shooter).unwrap_or_else(|| {
        panic!(
            "СТЕНД НЕ СОБРАЛСЯ: после выстрела у стрелка #{shooter} не читается счётчик \
                 патронов -- мерить «вылетела ли пуля» нечем"
        )
    });
    assert!(
        left < MAGAZINE,
        "пуля не вылетела: враждебная стрелку помеха отказала линию огня"
    );
    Some(scene.body(blocker).health.as_ref().map(|h| h.current) < blocker_hp)
}

/// Пассажир НЕ перехватывает пулю, а тот же пеший на том же месте — перехватывает. Пуля — `sub_5BDE90` → `sub_4993C0(…, 128)` (`{ДИЗ 0x5BDEC6: push 0x80}`) → `sub_5208F0` с третьей маской `0x10000`. Краснеет на маске `0x3B0000` у пули: сидящий в машине снова поймал бы пулю.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_seated_body_does_not_stop_a_bullet_but_the_same_body_on_foot_does() {
    // `None` — ТОЛЬКО «файлов игры нет»; всё, что могло не собраться, уже упало внутри.
    let Some(on_foot) = r6_bullet_run(false, false) else {
        return;
    };
    assert!(on_foot, "пеший на линии не поймал пулю");
    let seated = r6_bullet_run(true, false)
        .expect("файлы игры были на месте секунду назад -- вторая половина обязана собраться");
    assert!(
        !seated,
        "пассажир поймал пулю: у пули третья маска шире `0x10000`"
    );
}

/// Тело, из глаз которого смотрит камера, пулю ОСТАНАВЛИВАЕТ: бит `0x20` у маски пули (`128`) снят, поэтому предикат ④ к ней не применяется — в этом весь смысл [`shot::TracerMask`]: две маски различаются, и «сделаем одинаково для единообразия» — правка поведения. Краснеет на реализации, где предикат ④ применили к ОБЕИМ маскам: тело камеры перестало бы ловить пулю.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_body_the_camera_looks_out_of_still_stops_a_bullet() {
    // `None` — ТОЛЬКО «файлов игры нет»; всё, что могло не собраться, уже упало внутри.
    let Some(caught) = r6_bullet_run(false, true) else {
        return;
    };
    assert!(
        caught,
        "тело, из глаз которого смотрит камера, пропустило пулю: предикат курсора применён к пуле"
    );
}

/// ПКМ не хватает камеру: захват (`Self::captured`) не ставится ни одной из граней, а защёлка удержания (`Self::mouse.right`, орбита «глазами» `0x70DA68`) живёт как раньше.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_right_click_routes_to_the_hud_and_never_grabs_the_camera() {
    let mut scene = real_h_house();
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    assert!(scene.rig.tactical_cursor);

    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    // Точка над КАРТОЙ, не над HUD: маршрутизация ответит «не потреблено».
    scene.input.cursor_screen = Some((400.0, 300.0));
    assert!(!scene.input.captured);
    scene.on_event(right_mouse_event(true), &mut ctx);
    assert!(
        scene.input.mouse.right,
        "удержание ПКМ защёлкнуто -- орбита жива"
    );
    assert!(
        !scene.input.captured,
        "захват камеры ПКМ в тактическом режиме не ставится"
    );
    scene.on_event(right_mouse_event(false), &mut ctx);
    assert!(!scene.input.mouse.right);
    assert!(!scene.input.captured);
}

/// Вскрытая С КЛЮЧОМ дверь (`china_town door_08` в канализацию, `usekey=old_key`) на перезаходе открывается кликом БЕЗ ключа: гейт `sub_566F50` коротит по «already used» (`sub_57A7F0`) раньше, чем ищет ключ («дверь в канализацию после первого вскрытия — открыта с первого хода каждого входа»). Ключ при первом вскрытии СПИСАН (`0x567226` — уничтожение предмета).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_used_door_opens_again_without_its_key() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    crate::logic::door_memory::reset_for_tests();
    let assets = Rc::new(Assets::new(base));
    let source =
        GameScene::load(Rc::clone(&assets), "h_house").expect("h_house must load stand-alone");
    let squad = source.squad().clone();
    drop(source);

    // Заход №1: вскрыть door_08 ключом old_key; ключ обязан списаться.
    let mut china = GameScene::open(
        Rc::clone(&assets),
        LoadRequest::new(LevelSource::Name("china_town"))
            .incoming(Incoming {
                combat_flag: None,
                squad,
                landing_point: None,
                camera_pose: None,
                rng: None,
                maps: None,
                purse: None,
                handbook: None,
            })
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("china_town must load with an incoming squad");
    let door = "door_08";
    let cells = china.objects.doors.cells().cells(door).to_vec();
    assert_eq!(
        cells,
        vec![(36, 49), (37, 49)],
        "china_town names `{door}` on two cells"
    );
    let actor = select_a_body_with_wisdom(&mut china);
    assert!(actor > 0, "нужен боец, способный нести ключ");
    let actor_number = china.world.selected.expect("помощник выделил бойца");
    let key_slot = china
        .body_mut(actor_number)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Key("old_key".to_owned()),
        )
        .expect("the backpack has room");
    assert!(china.debug_teleport_body(actor_number, a_hex_beside(&china, &cells)));
    let door_hex = china
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    china.debug_set_cursor_hex(Some(door_hex));
    assert!(china.debug_use_at_cursor(), "ключ вскрыл door_08");
    assert_eq!(
        china.objects.doors.get(door).map(|state| state.open),
        Some(true)
    );
    assert!(
        china.body(actor_number).inventory.slot(key_slot).is_none(),
        "ключ списан при вскрытии -- sub_566F50 уничтожает его"
    );
    let squad = china.squad().clone();
    drop(china);

    // Заход №2: ключа нет ни у кого — дверь заперта, но мемо пускает клик БЕЗ ключа.
    let mut again = GameScene::open(
        assets,
        LoadRequest::new(LevelSource::Name("china_town"))
            .incoming(Incoming {
                combat_flag: None,
                squad,
                landing_point: None,
                camera_pose: None,
                rng: None,
                maps: None,
                purse: None,
                handbook: None,
            })
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("china_town must load with an incoming squad");
    assert_eq!(
        again.objects.doors.get(door).map(|state| state.open),
        Some(false),
        "перезаход запер дверь (баг #4: открытость не переносится)"
    );
    let actor_number = again.world.selected.unwrap_or_else(|| {
        select_a_body_with_wisdom(&mut again);
        again.world.selected.expect("боец отряда выделен")
    });
    assert!(again.debug_teleport_body(actor_number, a_hex_beside(&again, &cells)));
    let door_hex = again
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    again.debug_set_cursor_hex(Some(door_hex));
    assert!(
        again.debug_use_at_cursor(),
        "уже вскрытая дверь открывается БЕЗ ключа: гейт коротит по was_used (sub_57A7F0)"
    );
    assert_eq!(
        again.objects.doors.get(door).map(|state| state.open),
        Some(true)
    );
}

// Решётка depot01a не вскрывается. Клетки решётки каморки Катрин на freezone несёт `ManObjName:griddoor`, а РАЗМЕЩЕНИЕ зовётся `depot01a` (`use=uo_backdoor, usekey=picklock`): у оригинала реестр проходимости ключуется ИМЕНЕМ РАЗМЕЩЕНИЯ, и дверь всегда вскрывается отмычкой. Порт собирал реестр только из `.grid`-имён — клик отказывал «no use property».

/// Клетки размещения дополнительно зарегистрированы под именем размещения: `cells("depot01a")` — те же клетки, что `cells("griddoor")` (флагированная половина решётки, единственная в реестре; вторая (3,26) — нефлагированный след двойного имени, вне реестра по правилу волны).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn aliased_cells_equal_grid_cells() {
    let scene = real_level("freezone");
    let alias = scene.objects.doors.cells().cells("depot01a").to_vec();
    let grid_name = scene.objects.doors.cells().cells("griddoor").to_vec();
    assert_eq!(
        grid_name,
        vec![(4, 26)],
        "СТЕНД НЕ СОБРАЛСЯ: флагированная клетка решётки обязана быть в реестре"
    );
    assert_eq!(
        alias, grid_name,
        "имя размещения depot01a — псевдоним тех же клеток реестра, что и grid-имя \
             griddoor: новых допусков нет, алиас указывает на существующие клетки"
    );
}

/// Строка ленты «ключ использован» (`gf_key_used`): отображаемое имя актёра, затем отображаемое имя ключа.
fn key_used_line(scene: &GameScene, actor: usize, key: &str) -> String {
    let placement = scene.body(actor);
    let actor_shown = if placement.display_name.trim().is_empty() {
        placement.sys_name.clone()
    } else {
        placement.display_name.clone()
    };
    crate::data::str_res::format2(
        scene.level.strings.get("gf_key_used"),
        &actor_shown,
        scene.level.item_tables.display_name(key),
    )
}

/// {ДИЗ sub_566F50} ключ ищется ТОЛЬКО в инвентаре действующего бойца (`sub_538050(this+30)` → `sub_520630`), общего склада отряда нет: отмычка товарища замок не открывает и при открытии умением (мудрость выше порога) не расходуется. Боец с ключом тратит свой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_squad_mates_picklock_is_neither_used_nor_spent() {
    let mut scene = real_h_house();
    scene.set_possess_any(true);
    let door = "door2";
    let cells = scene.objects.doors.cells().cells(door).to_vec();
    let actor = scene
        .bodies()
        .find(|(_, placement)| placement.wisdom > 0 && placement.wisdom <= 60)
        .map(|(number, _)| number)
        .expect("h_house places a body of ordinary wisdom");
    let mate = scene
        .bodies()
        .map(|(number, _)| number)
        .find(|number| *number != actor)
        .expect("a second body");
    let mate_slot = scene
        .body_mut(mate)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Key("picklock".to_owned()),
        )
        .expect("the backpack has room");
    scene.world.selected = Some(actor);
    assert!(scene.debug_teleport_body(actor, a_hex_beside(&scene, &cells)));
    let hex = scene
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    scene.debug_set_cursor_hex(Some(hex));
    assert!(
        !scene.debug_use_at_cursor(),
        "ключ товарища не открывает дверь"
    );
    assert_eq!(
        scene.objects.doors.get(door).map(|state| state.open),
        Some(false)
    );
    assert!(
        scene.body(mate).inventory.slot(mate_slot).is_some(),
        "чужой ключ на месте"
    );
    // Умение выше порога открывает без ключа: чужой ключ по-прежнему цел, строки «использовали» нет.
    scene.body_mut(actor).wisdom = 500;
    assert!(
        scene.debug_use_at_cursor(),
        "мудрость выше порога открывает"
    );
    assert!(
        scene.body(mate).inventory.slot(mate_slot).is_some(),
        "умением открыл актёр — ключ товарища не тронут"
    );
    assert!(
        !scene
            .debug_messages()
            .iter()
            .any(|line| *line == key_used_line(&scene, actor, "picklock")),
        "ключ не использовался: {:?}",
        scene.debug_messages()
    );
}

/// Сквозной тест на шипнутых данных: `door2` `h_house` — `usekey=picklock usewisdom=60`, и её судьбу решает `sub_566F50`. Три состояния одной двери в порядке проверок оригинала ([`crate::logic::doors::use_permission`]): (1) нет ключа, мудрость не выше порога → отказ, таблица проходимости не двигается; (2) `key(picklock)` в рюкзаке → открывает, И КЛЮЧА БОЛЬШЕ НЕТ (`0x567213` отвязывает, `0x567226` уничтожает); (3) закрыть снова → всё равно открывает, по одному мемо «уже использовано», без ключа. Шаг 3 доказывает, что мемо обязано быть: иначе тело открыло бы дверь и не смогло бы закрыть то, что открыло.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_locked_shipped_door_wants_its_key_and_spends_it() {
    let mut scene = real_h_house();
    scene.set_possess_any(true);
    let door = "door2";
    let cells = scene.objects.doors.cells().cells(door).to_vec();
    assert!(!cells.is_empty(), "h_house names `{door}` on its grid");
    assert_eq!(
        scene
            .objects
            .level
            .by_name(door)
            .find_map(|object| object.use_key.clone())
            .as_deref(),
        Some("picklock")
    );
    assert_eq!(
        scene
            .objects
            .level
            .by_name(door)
            .map(|object| object.use_wisdom)
            .next(),
        Some(60)
    );

    // Тело, которое порог действительно исключает: выбирается по собственной характеристике, а не по имени, чтобы тест не позеленел из-за выбора другого тела.
    let actor = scene
        .bodies()
        .find(|(_, placement)| placement.wisdom > 0 && placement.wisdom <= 60)
        .map(|(number, _)| number)
        .expect("h_house places a body of ordinary wisdom");
    scene.world.selected = Some(actor);
    // Использование — слот 2 (`sub_567E20`) ПО ПРИБЫТИИ подхода; гейт проверяется вплотную (постановкой на соседнюю клетку), ходьбу меряют далёкие проверки контейнера.
    assert!(scene.debug_teleport_body(actor, a_hex_beside(&scene, &cells)));
    // Лента называет бойца ОТОБРАЖАЕМЫМ именем, не кодом расстановки.
    let actor_name = scene.shown_body_name(actor);
    assert_ne!(
        actor_name,
        scene.body(actor).sys_name,
        "стенд: имя и код различаются"
    );
    let hex = scene
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    scene.debug_set_cursor_hex(Some(hex));

    assert!(
        !scene.debug_use_at_cursor(),
        "no key and wisdom <= 60: gf_need_key, and the door stays shut"
    );
    assert_eq!(
        scene.objects.doors.get(door).map(|state| state.open),
        Some(false)
    );
    // Отказ теперь ВИДЕН: две строки `str_res`, которые постит `sub_566F50`, разрешены через шипнутую таблицу и заполнены именем актёра. Сверка по шипнутому русскому тексту — читатель, потерявший таблицу или `%s`, проявится здесь.
    assert_eq!(
        scene.debug_messages(),
        [
            format!("{actor_name}: нужен ключ"),
            format!("{actor_name}: не открывается!"),
        ],
        "the pane must carry gf_need_key then open_fail"
    );

    // Дать отмычку — предмет, который просят 25 из 46 замков корпуса.
    let slot = scene
        .body_mut(actor)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Key("picklock".to_owned()),
        )
        .expect("the backpack has room");
    assert!(scene.debug_use_at_cursor(), "the key opens it");
    assert_eq!(
        scene.objects.doors.get(door).map(|state| state.open),
        Some(true)
    );
    assert_eq!(
        scene.debug_messages().last().map(String::as_str),
        Some(format!("{actor_name}: вскрыто!").as_str()),
        "open_success closes the successful use"
    );
    // Лента несёт ОТОБРАЖАЕМОЕ имя предмета из таблиц, а не системный id.
    let shown = scene
        .level
        .item_tables
        .common("picklock")
        .map(|common| common.name.clone())
        .expect("picklock есть в таблицах предметов");
    assert!(!shown.is_empty() && shown != "picklock");
    assert!(
        scene
            .debug_messages()
            .iter()
            .any(|line| *line == key_used_line(&scene, actor, "picklock")),
        "gf_key_used names the key that was spent by its shown name {shown:?}: {:?}",
        scene.debug_messages()
    );
    assert!(
        scene.body(actor).inventory.slot(slot).is_none(),
        "the key is spent -- sub_566F50 destroys it on use"
    );

    // Мемо проводит тело мимо замка, который оно больше не вскроет. Створка доехала (UseActivity держала ввод); закрывает клик по САМОЙ створке (луч в меш) — у оригинала по открытой створке щелчок не действует, поэтому здесь включена галка YOLO «закрывать открытые двери щелчком».
    assert!(scene.objects.doors.was_used(door));
    scene.set_clock_seconds(scene.clock_seconds() + 30.0);
    set_test_flag(crate::core::config::YOLO_CLOSE_OPEN_DOORS_KEY, Some(true));
    assert!(scene.debug_set_cursor_named(door));
    let used = scene.debug_use_at_cursor();
    set_test_flag(crate::core::config::YOLO_CLOSE_OPEN_DOORS_KEY, None);
    assert!(used, "an already-used object needs no key the second time");
    assert_eq!(
        scene.objects.doors.get(door).map(|state| state.open),
        Some(false)
    );
}

/// Лента не показывает системный код предмета, даже когда у записи нет отображаемого имени: оригинал на промахе печатает пустое место (`sub_5230E0`), а не `picklock`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_feed_never_prints_an_item_code_for_a_spent_key() {
    let mut scene = real_h_house();
    scene.set_possess_any(true);
    let door = "door2";
    let cells = scene.objects.doors.cells().cells(door).to_vec();
    let actor = scene
        .bodies()
        .find(|(_, placement)| placement.wisdom > 0 && placement.wisdom <= 60)
        .map(|(number, _)| number)
        .expect("h_house places a body of ordinary wisdom");
    scene.world.selected = Some(actor);
    assert!(scene.debug_teleport_body(actor, a_hex_beside(&scene, &cells)));
    let hex = scene
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    scene.debug_set_cursor_hex(Some(hex));
    scene
        .level
        .item_tables
        .equipment
        .get_mut("picklock")
        .expect("picklock есть в таблицах")
        .common
        .name
        .clear();
    scene
        .body_mut(actor)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Key("picklock".to_owned()),
        )
        .expect("the backpack has room");
    assert!(scene.debug_use_at_cursor(), "the key opens it");
    assert!(
        scene
            .debug_messages()
            .iter()
            .all(|line| !line.contains("picklock")),
        "код предмета в ленте: {:?}",
        scene.debug_messages()
    );
}

/// Маска скрытого движения действительно ставится на каждый ход и решает по категориям. Переписан: тест утверждал `for_computer_turn(0)` и называл это «шипнутым дефолтом» — это была собственная догадка порта. Реестр (`sub_4908A0`) регистрирует все десять чекбоксов как `1`, так что на шипнутой установке ход ИИ показывается.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_hidden_movement_mask_follows_the_turn_and_the_category() {
    let mut scene = real_h_house();
    let enemy = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Enemy))
        .map(|(number, _)| number)
        .expect("h_house places enemies");

    // Собственный ход игрока ставит ПУСТУЮ маску: сквозь неё не показывается ничего.
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
    assert_eq!(
        scene.turn.camera_mask,
        hidden_movement::CameraMask::for_player_turn()
    );
    assert!(!scene.shows_move_of(enemy));

    // Ход компьютерной стороны ставит `BASE_MASK | checkboxes`, и на шипнутой установке слово чекбоксов — полные `0x3FF00`: ход врага виден из коробки.
    scene.debug_end_turn();
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));
    assert_eq!(
        scene.turn.camera_mask,
        hidden_movement::CameraMask::for_computer_turn(0x3FF00),
        "the shipped registry defaults light every checkbox"
    );
    assert!(scene.shows_move_of(enemy));

    // Сброс слова — то, что делают чекбоксы экрана настроек; тогда не показывается ничего, потому что один `BASE_MASK` не несёт ни бита категории.
    scene.turn.camera_mask = hidden_movement::CameraMask::for_computer_turn(0);
    assert!(!scene.shows_move_of(enemy));

    // Одних битов ХОДА достаточно: сопоставитель бит выстрела не читает никогда.
    scene.turn.camera_mask = hidden_movement::CameraMask::for_computer_turn(ALL_MOVES_SHOWN);
    assert!(scene.shows_move_of(enemy));
}

/// «Теперь опять можно смотреть в небо»: коридор наклона у орбиты есть и он оригинала ({ДАН} `0x6F3B34` = 35.0°, `0x6F3B38` = 89.9°), но проверялся только прямым вызовом [`Camera::orbit_pitch`]. Тест ведёт орбиту СОБЫТИЯМИ, тем путём, которым её ведёт рука, и упирается в оба конца.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn dragging_the_orbit_to_either_extreme_stops_inside_the_originals_corridor() {
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    scene.input.mouse_sensitivity = 1.7;
    // Правая кнопка = орбита. `Shift` НЕ нажат: с ним ветка другая и коридора у неё нет.
    scene.input.mouse = MouseButtons {
        left: false,
        right: true,
        middle: false,
    };
    assert!(!scene.input.pressed.shift);

    let mut drag = |scene: &mut GameScene, dy: f64| {
        for _ in 0..200 {
            scene.on_event(UiEvent::RelativeMouseMotion { delta: (0.0, dy) }, &mut ctx);
            scene.drive_camera_input(0.016);
        }
        scene.rig.camera.pitch_radians().to_degrees()
    };

    let up = drag(&mut scene, -40.0);
    assert!(
        (up - (-35.0)).abs() < 0.5,
        "⛔ вверх обязано упереться в 35° ([0x6F3B34]), а упёрлось в {up}°"
    );
    assert!(up < 0.0, "камера смотрит ВНИЗ: в небо коридор не пускает");

    let down = drag(&mut scene, 40.0);
    assert!(
        (down - (-89.9)).abs() < 0.5,
        "⛔ вниз обязано упереться в 89.9° ([0x6F3B38]), а упёрлось в {down}°"
    );
}

/// Гейт против регрессии, которую поймал только живой прогон: пока кнопка камеры не зажата, указатель обязан быть СВОБОДЕН. Порт запирал его на всё время уровня (`CursorGrabMode::Locked`), и на macOS это отняло свободное движение целиком: отвязанному указателю система шлёт только `*MouseDragged`, камера правой кнопкой крутилась, а курсор стоял намертво. Замок теперь совпадает по времени с жестом камеры — ровно тогда движение и приходит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_pointer_is_free_until_a_camera_button_grabs_it() {
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);

    assert_eq!(
        scene.cursor_mode(),
        CursorMode::Hidden,
        "без зажатой кнопки указатель свободен, а системная стрелка спрятана -- курсор рисует порт"
    );
    for button in [UiMouseButton::Right, UiMouseButton::Middle] {
        scene.on_event(
            UiEvent::MouseButton {
                button,
                state: UiElementState::Pressed,
            },
            &mut ctx,
        );
        assert_eq!(
            scene.cursor_mode(),
            CursorMode::Captured,
            "жест камеры ({button:?}) обязан запереть указатель"
        );
        scene.on_event(
            UiEvent::MouseButton {
                button,
                state: UiElementState::Released,
            },
            &mut ctx,
        );
        assert_eq!(
            scene.cursor_mode(),
            CursorMode::Hidden,
            "отпустил кнопку -- указатель снова свободен ({button:?})"
        );
    }
}

/// РЕШЕНИЕ ПОРТА, а не оригинала: игрок, захвативший камеру, держит её до конца активности, а не получает её обратно через 0.2 с.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn manual_camera_input_stops_the_follow_for_the_rest_of_the_activity() {
    let mut scene = real_h_house();
    let Some(_) = start_a_long_watched_walk(&mut scene) else {
        panic!("h_house offered no walkable body/route");
    };
    let armed = scene.rig.takes.first().copied().map(EntityTake::next_at);

    // Стрелка `Left`/`Down` — собственный пан `sub_402CF0` через настоящий путь ввода.
    scene.input.frame_size = (800, 600);
    let keymap = scene.input.keymap.clone();
    scene.input.pressed.set(&keymap, KeyCode::ArrowLeft, true);
    scene.drive_camera_input(0.016);
    assert!(scene
        .rig
        .takes
        .first()
        .copied()
        .is_some_and(EntityTake::is_suspended));

    for _ in 0..125 {
        let mut ctx = crate::testkit::ctx();
        scene.tick(Duration::from_millis(16), &mut ctx);
        if !scene.is_moving() {
            break;
        }
        assert_eq!(
            scene.rig.takes.first().copied().map(EntityTake::next_at),
            armed,
            "a suspended take re-armed itself -- the follow took the camera back"
        );
    }
}

/// Класс камеры скрытого движения для машины — СТОРОНА СЛОВА, а не «техника с экипажем/пустая» (гипотеза `crewed` снята разведкой `…vehicle-stop-and-camera.md` §2: ветка `0x4000`/`0x10000` — сторона 8 по КЛАССУ тела). Машина, принявшая сторону отряда (`sub_515A30`/`sub_518F80` при посадке), — кандидат класса «свои» (бит `0x400`); чекбокс «техника на уровне» (`0x4000`) за неё больше не отвечает. Пустая машина стороны 1 («ничья», скриптовый трамвай до посадки) — класс нейтралов (`0x1000`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_carrier_is_camera_classified_by_its_word_side() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);

    // До посадки: слово «ничей» (1) — нейтральный класс.
    scene.turn.camera_mask = hidden_movement::CameraMask::for_computer_turn(
        hidden_movement::NEUTRAL_MOVE | hidden_movement::CIVILIAN_VEHICLE_MOVE,
    );
    assert!(
        scene.shows_move_of(jeep),
        "пустая машина стороны 1 показывается по чекбоксу нейтралов"
    );
    scene.turn.camera_mask =
        hidden_movement::CameraMask::for_computer_turn(hidden_movement::CIVILIAN_VEHICLE_MOVE);
    assert!(
        !scene.shows_move_of(jeep),
        "бит civilian_vehicles не отвечает за машину стороны 1"
    );

    // После посадки: слово — сторона отряда (4), класс «свои».
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    scene.turn.camera_mask =
        hidden_movement::CameraMask::for_computer_turn(hidden_movement::FRIEND_MOVE);
    assert!(
        scene.shows_move_of(jeep),
        "носитель со стороной отряда показывается по чекбоксу «свои»"
    );
    scene.turn.camera_mask =
        hidden_movement::CameraMask::for_computer_turn(hidden_movement::CIVILIAN_VEHICLE_MOVE);
    assert!(
        !scene.shows_move_of(jeep),
        "«техника на уровне» (civilian_vehicles) не отвечает за машину стороны игрока"
    );
}

/// Фокус камеры по выделенному СИДЯЩЕМУ — позиция НОСИТЕЛЯ, как и кольцо выделения («Space сфокусировался на том месте, где я посадил хакера в трамвай, а не на трамвае»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn space_focuses_the_seated_body_through_his_carrier() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    scene.debug_select(moru);

    let focus = scene
        .focus_subject_position()
        .expect("фокус выделенного обязан отвечать");
    let jeep_xy = [scene.body(jeep).position[0], scene.body(jeep).position[1]];
    let distance = ((focus[0] - jeep_xy[0]).powi(2) + (focus[1] - jeep_xy[1]).powi(2)).sqrt();
    assert!(
        distance < 1.5,
        "Space обязан наводить камеру на трамвай/машину ({distance:.2} от носителя), \
             а не на точку посадки"
    );
}

/// Игрок сдаёт ход, кольцо крутится, пока ход не вернётся к нему: компьютерная сторона кончает ход только своими кадрами (её `end_turn` ничего не делает).
fn pass_the_turn_round_to_the_player(scene: &mut GameScene) {
    scene.debug_end_turn();
    assert_ne!(
        scene.current_turn_side(),
        Some(turn::Side::Player),
        "ход сдан"
    );
    for _ in 0..20_000 {
        scene.pump_turn_ring();
        if scene.current_turn_side() == Some(turn::Side::Player) {
            return;
        }
    }
    panic!("ход не вернулся игроку: {:?}", scene.current_turn_side());
}

/// Снять выбор так, как снимает игрок, — клавишей `Esc`.
fn deselect_by_escape(scene: &mut GameScene) {
    let mut ctx = crate::testkit::ctx();
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    scene.on_event(key_event(KeyCode::Escape, false), &mut ctx);
    assert_eq!(scene.world.selected, None, "Esc снимает выбор");
}

/// «Можно нажать пробел, и камера всё равно сфокусируется на хакере, а не должна вообще». `sub_56A420`: ветка `Space` (`byte_70DBC1`) зовёт `Cameraman::MoveTo` только при `GameForm+48 != 0`. Краснеет на прежнем запасном варианте «без выбора — к первому телу отряда».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn space_without_a_selection_leaves_the_camera_where_it_is() {
    quiet_after_load();
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();
    let body = a_squad_body_of(&scene);
    assert!(scene.debug_select(body));
    scene.rig.camera.cancel_flight();
    scene.on_event(key_event(KeyCode::Space, true), &mut ctx);
    scene.on_event(key_event(KeyCode::Space, false), &mut ctx);
    assert!(
        scene.rig.camera.flight_target().is_some(),
        "с выбором пробел ведёт камеру к бойцу"
    );

    deselect_by_escape(&mut scene);
    scene.rig.camera.cancel_flight();
    scene.on_event(key_event(KeyCode::Space, true), &mut ctx);
    scene.on_event(key_event(KeyCode::Space, false), &mut ctx);
    assert_eq!(
        scene.rig.camera.flight_target(),
        None,
        "без выбора пробел камеру не трогает"
    );
}

/// (решение владельца) Ход вернулся игроку: камера летит к бойцу, выбранному до сдачи хода.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_returned_turn_flies_the_camera_to_the_selected_fighter() {
    quiet_after_load();
    let mut scene = real_h_house();
    let body = a_squad_body_of(&scene);
    assert!(scene.debug_select(body));
    scene.rig.camera.cancel_flight();
    pass_the_turn_round_to_the_player(&mut scene);
    assert_eq!(scene.world.selected, Some(body), "выбор пережил ход ИИ");
    let target = scene
        .rig
        .camera
        .flight_target()
        .expect("на возврате хода камера летит к выбранному");
    let position = scene.body(body).position;
    let distance = ((target.x - position[0]).powi(2) + (target.y - position[1]).powi(2)).sqrt();
    assert!(
        distance < 1.5,
        "камера летит к выбранному бойцу ({distance:.2} от него)"
    );
}

/// (решение владельца) Ход вернулся игроку, а выбран никто: камера остаётся там, где её оставил ход ИИ.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_returned_turn_without_a_selection_leaves_the_camera_alone() {
    quiet_after_load();
    let mut scene = real_h_house();
    let body = a_squad_body_of(&scene);
    assert!(scene.debug_select(body));
    deselect_by_escape(&mut scene);
    scene.rig.camera.cancel_flight();
    let pose = scene.rig.camera.pose();
    pass_the_turn_round_to_the_player(&mut scene);
    assert_eq!(scene.rig.camera.flight_target(), None, "полёта нет");
    assert_eq!(scene.rig.camera.pose(), pose, "камера стоит, где стояла");
}
