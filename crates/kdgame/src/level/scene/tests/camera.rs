//! Тесты сцены: камера и скрытое движение.

use super::*;

/// **Замер владельца 2026-08-20, второй заход: «Сам-Ли появился, но заговорить не
/// получается — курсор не меняется, и хакер проходит сквозь него».**
///
/// Торговец был исключён из ТРЁХ мест сразу — занятости клеток, луча наведения и подхода, — и
/// все три исключения держались на одном утверждении: «торговец не рисуется вовсе». Утверждение
/// умерло вместе с прошлой правкой, и осталась фигура-призрак.
///
/// Проверяются обе половины замера: клетка занята (сквозь него не пройти) и луч курсора его
/// находит (значит курсор сменится и разговор начнётся).
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_trader_occupies_his_hex_and_the_cursor_ray_finds_him() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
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

    let position = scene.body(trader).position;
    scene.center_camera_on_body_over(position, 0.0);
    scene.settle_camera();
    scene.frame_size = (800, 600);
    scene.cursor_screen = Some((400.0, 300.0));
    scene.tactical_cursor = true;
    scene.update_cursor_pick();
    let pick = scene
        .cursor_pick
        .expect("наведение обязано что-то посчитать");
    assert!(
        matches!(pick, Pick::Body { id, .. } if id as usize == trader),
        "луч курсора обязан найти торговца -- «курсор не меняется, игра его не видит»; \
             получено {pick:?}"
    );
}

/// **Номер, из глаз которого смотрела камера, уходит с карты — камера отцепляется ТУТ ЖЕ,
/// не дожидаясь кадра.**
///
/// До `R6` это держалось на покадровой проверке `drive_person_camera`, а она спрашивает по
/// НОМЕРУ; слот, который успел занять новый жилец с непустой костью `view_bone`, отвечал «тело
/// есть», и камера оставалась в чужой голове. `R6` цену гонки поднял: тот же номер теперь
/// выбрасывает тело из кандидатов курсора, так что новый жилец ещё и перестал бы ловиться
/// наведением.
///
/// ⛔ **КРАСНЕЕТ на прежнем поведении**: до правки [`GameScene::forget_body_number`] камеры не
/// касался вовсе, и сразу после `disappear` она всё ещё числилась привязанной к снятому номеру.
///
/// Ввод настоящий: глагол `disappear(X)` очереди актов — тот самый, которым `_bus_turn.act`
/// каждый ход снимает автобусы.
#[test]
fn a_body_that_disappears_takes_the_person_camera_out_of_its_head() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

/// Один прогон обеих половин проверок 2 и 3: помеха встаёт на линию УЖЕ ПОСЛЕ того, как
/// предвыстрельная проверка отработала, и дальше вопрос решает только трассировка САМОЙ пули.
///
/// ⚠️ Это не искусственная поза, а форма самого тракта оригинала: `sub_5BA230` считает точку
/// прицела, право стрелять и разброс РОВНО ОДИН РАЗ на очередь (`if (счётчик == 1)
/// sub_5BDCA0 else sub_5BDE90`), а каждая пуля потом трассирует сама. Различить широкую маску
/// предвыстрельной проверки и узкую маску пули можно только там, где линия изменилась между
/// ними.
///
/// ⛔ **`None` означает РОВНО ОДНО: файлов игры нет** (см. док [`r6_h_house_with_a_bus`]).
/// Всякая другая несобравшаяся часть стенда — паника, называющая ИМЕННО свою причину; иначе
/// пять разных поводов свелись бы к одному сообщению, и четыре из пяти раз оно врало бы.
///
/// Иначе отдаёт «потрачено ли хоть сколько-то патронов», то есть вылетела ли пуля.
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
    // Помеха: боец отряда, если камере надо сесть ему в голову (кнопка «глаза» работает
    // только по выделенному бойцу отряда), иначе -- третий враг, которого можно посадить.
    let blocker = if attach_camera_to_blocker {
        *squad
            .first()
            .expect("СТЕНД НЕ СОБРАЛСЯ: на h_house нет ни одного бойца отряда игрока")
    } else {
        enemies
            .iter()
            .copied()
            .find(|&number| number != shooter && number != target)
            .expect(
                "СТЕНД НЕ СОБРАЛСЯ: на h_house нет ТРЕТЬЕГО врага, которого можно поставить \
                     помехой между стрелком и целью",
            )
    };
    const MAGAZINE: i32 = 30;
    assert!(
        r6_load_magazine(&mut scene, shooter, MAGAZINE),
        "СТЕНД НЕ СОБРАЛСЯ: стрелку #{shooter} не удалось зарядить магазин -- активного \
             оружия у него нет, и «сколько патронов осталось» ничего не покажет"
    );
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
        assert!(
            scene.debug_board_carrier(bus, blocker),
            "посадка не состоялась -- дальше мерили бы не маску"
        );
    }
    // Линия ещё чиста: помеха стоит там, где стояла.
    assert!(
        scene.debug_fire_between(shooter, target),
        "предвыстрельная проверка отказала на чистой линии"
    );
    assert!(scene.debug_shot_playing(), "очередь пуль не завелась");
    // ...и вот теперь помеха встаёт ровно посередине.
    r6_block_the_line(&mut scene, shooter, target, blocker);

    scene.debug_finish_shot();
    let left = r6_rounds_left(&scene, shooter).unwrap_or_else(|| {
        panic!(
            "СТЕНД НЕ СОБРАЛСЯ: после выстрела у стрелка #{shooter} не читается счётчик \
                 патронов -- мерить «вылетела ли пуля» нечем"
        )
    });
    Some(left < MAGAZINE)
}

/// **Проверка 2. Пассажир НЕ перехватывает пулю, а тот же пеший на том же месте —
/// перехватывает.**
///
/// Сама пуля — `sub_5BDE90` → `sub_4993C0(…, 128)` (`[ДИЗ 0x5BDEC6: push 0x80]`) →
/// `sub_5208F0` с третьей маской `0x10000`.
///
/// ⛔ **КРАСНЕЕТ на маске `0x3B0000` у пули**: сидящий в машине снова встал бы на пути, и
/// патрон не был бы потрачен.
#[test]
fn a_seated_body_does_not_stop_a_bullet_but_the_same_body_on_foot_does() {
    // `None` -- ТОЛЬКО «файлов игры нет»; всё, что могло не собраться, уже упало внутри.
    let Some(on_foot) = r6_bullet_run(false, false) else {
        return;
    };
    assert!(
        !on_foot,
        "пеший на линии не остановил пулю: маска обхода у пули шире `0x10000`"
    );
    let seated = r6_bullet_run(true, false)
        .expect("файлы игры были на месте секунду назад -- вторая половина обязана собраться");
    assert!(
        seated,
        "пассажир остановил пулю: у пули третья маска шире `0x10000`"
    );
}

/// **Проверка 3, вторая половина. Тело, из глаз которого смотрит камера, пулю
/// ОСТАНАВЛИВАЕТ.**
///
/// Бит `0x20` у маски пули (`128`) снят, поэтому предикат ④ к ней не применяется. Это и есть
/// весь смысл [`shot::TracerMask`]: две маски различаются, и «сделаем одинаково для
/// единообразия» — это правка поведения.
///
/// ⛔ **КРАСНЕЕТ на реализации, где предикат ④ применили к ОБЕИМ маскам**: тело камеры
/// перестало бы быть помехой, и патрон был бы потрачен.
#[test]
fn the_body_the_camera_looks_out_of_still_stops_a_bullet() {
    // `None` -- ТОЛЬКО «файлов игры нет»; всё, что могло не собраться, уже упало внутри.
    let Some(spent) = r6_bullet_run(false, true) else {
        return;
    };
    assert!(
        !spent,
        "тело, из глаз которого смотрит камера, пропустило пулю: предикат курсора применён к пуле"
    );
}

/// Review fix #1 (Escape ordering): a selection is cleared by the FIRST `Escape`, without
/// switching the scene or touching `Self::captured`; only a SECOND `Escape` (nothing left to
/// clear) opens the menu -- the task brief's own "sticky modes first, selection second" order,
/// which this port's own lack of any other sticky mode collapses into "selection first"
/// (`Self::deselect`'s own doc).
///
/// B3 rewrote the last rung. It used to switch the scene to `MainMenu` outright, which is
/// this port's own invention: the original's `Esc` cascade ENDS in `sub_56B350`, the in-game
/// menu, and leaving the level is `exit` plus its yes/no question. So the second `Escape` now
/// opens the menu and stays on the level, and a THIRD closes it again.
#[test]
fn escape_clears_selection_before_releasing_the_mouse_or_opening_the_ingame_menu() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let anchor_hex = scene
        .squad_anchor_hex()
        .expect("h_house names exactly one player-team body");
    assert!(scene.debug_select_by_hex(anchor_hex));
    assert!(scene.selected().is_some());

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    let first = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(
        matches!(first, SceneCmd::Redraw),
        "the first Escape must only redraw, not switch scenes"
    );
    assert_eq!(
        scene.selected(),
        None,
        "the first Escape must clear the selection"
    );
    assert_eq!(
        scene.level_name, "h_house",
        "the first Escape must not have left the level"
    );
    assert!(
        scene.options.is_none(),
        "the first Escape must NOT have opened the menu -- the selection came first"
    );

    let second = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(
        matches!(second, SceneCmd::Redraw),
        "with nothing left to clear, a second Escape opens the menu -- it does not leave"
    );
    assert!(!matches!(second, SceneCmd::Switch(_)));
    assert!(scene.options.is_some(), "the second Escape opens the menu");
    assert_eq!(scene.level_name, "h_house");

    // ...and the third closes it again (`sub_54F770`: the overlay's whole per-frame tick is
    // "is Esc down -> controller->slot1()").
    let third = scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(matches!(third, SceneCmd::Redraw));
    assert!(scene.options.is_none());
}

/// ПКМ не хватает камеру: захват (`Self::captured`) не ставится ни одной из граней, а защёлка
/// удержания (`Self::held_mouse_buttons.1`, орбита «глазами» `0x70DA68`) живёт как раньше.
#[test]
fn a_right_click_routes_to_the_hud_and_never_grabs_the_camera() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let anchor = scene
        .squad_anchor_hex()
        .expect("h_house has a squad anchor");
    assert!(scene.debug_select_by_hex(anchor));
    assert!(scene.tactical_cursor);

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.frame_size = (800, 600);
    // Точка над КАРТОЙ, не над HUD: маршрутизация ответит «не потреблено».
    scene.cursor_screen = Some((400.0, 300.0));
    assert!(!scene.captured);
    scene.on_event(right_mouse_event(true), &mut ctx);
    assert!(
        scene.held_mouse_buttons.1,
        "удержание ПКМ защёлкнуто -- орбита жива"
    );
    assert!(
        !scene.captured,
        "захват камеры ПКМ в тактическом режиме не ставится"
    );
    scene.on_event(right_mouse_event(false), &mut ctx);
    assert!(!scene.held_mouse_buttons.1);
    assert!(!scene.captured);
}

/// Хвост бага #4: вскрытая С КЛЮЧОМ дверь (`china_town door_08` в канализацию,
/// `usekey=old_key`) на перезаходе открывается кликом БЕЗ ключа — гейт `sub_566F50`
/// коротит по «already used» (`sub_57A7F0`) раньше, чем ищет ключ: «дверь в канализацию
/// после первого вскрытия — открыта с первого хода каждого входа» (владелец, там же).
/// Ключ при первом вскрытии СПИСАН (`0x567226` — уничтожение предмета).
#[test]
fn a_used_door_opens_again_without_its_key() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    crate::logic::door_memory::reset_for_tests();
    let assets = Rc::new(Assets::new(base));
    let source =
        GameScene::load(Rc::clone(&assets), "h_house").expect("h_house must load stand-alone");
    let squad = source.squad().clone();
    drop(source);

    // Заход №1: вскрыть door_08 ключом old_key -- ключ обязан списаться.
    let mut china = GameScene::load_arriving(
        Rc::clone(&assets),
        "china_town",
        Incoming {
            squad,
            landing_point: None,
            camera_pose: None,
            rng: None,
            maps: None,
            purse: None,
            handbook: None,
        },
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("china_town must load with an incoming squad");
    let door = "door_08";
    let cells = china.doors.cells().cells(door).to_vec();
    assert_eq!(
        cells,
        vec![(36, 49), (37, 49)],
        "china_town names `{door}` on two cells"
    );
    let actor = select_a_body_with_wisdom(&mut china);
    assert!(actor > 0, "нужен боец, способный нести ключ");
    let actor_number = china.selected.expect("помощник выделил бойца");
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
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    china.debug_set_cursor_hex(Some(door_hex));
    assert!(china.debug_use_at_cursor(), "ключ вскрыл door_08");
    assert_eq!(china.doors.get(door).map(|state| state.open), Some(true));
    assert!(
        china.body(actor_number).inventory.slot(key_slot).is_none(),
        "ключ списан при вскрытии -- sub_566F50 уничтожает его"
    );
    let squad = china.squad().clone();
    drop(china);

    // Заход №2: ключа нет ни у кого -- дверь заперта, но мемо пускает клик БЕЗ ключа.
    let mut again = GameScene::load_arriving(
        assets,
        "china_town",
        Incoming {
            squad,
            landing_point: None,
            camera_pose: None,
            rng: None,
            maps: None,
            purse: None,
            handbook: None,
        },
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("china_town must load with an incoming squad");
    assert_eq!(
        again.doors.get(door).map(|state| state.open),
        Some(false),
        "перезаход запер дверь (баг #4: открытость не переносится)"
    );
    let actor_number = again.selected.unwrap_or_else(|| {
        select_a_body_with_wisdom(&mut again);
        again.selected.expect("боец отряда выделен")
    });
    assert!(again.debug_teleport_body(actor_number, a_hex_beside(&again, &cells)));
    let door_hex = again
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    again.debug_set_cursor_hex(Some(door_hex));
    assert!(
        again.debug_use_at_cursor(),
        "уже вскрытая дверь открывается БЕЗ ключа: гейт коротит по was_used (sub_57A7F0)"
    );
    assert_eq!(again.doors.get(door).map(|state| state.open), Some(true));
}

// ==================== Баг владельца #6b: решётка depot01a не вскрывается ====================
//
// Клетки решётки каморки Катрин на freezone несёт `ManObjName:griddoor`, а РАЗМЕЩЕНИЕ
// зовётся `depot01a` (`use=uo_backdoor, usekey=picklock`) — у оригинала реестр
// проходимости ключеван ИМЕНЕМ РАЗМЕЩЕНИЯ, и дверь всегда вскрывается отмычкой
// Порт собирал
// реестр только из `.grid`-имён — клик отказывал «no use property» (run.log:4983).

/// Кейс-оракул фикса: клетки размещения дополнительно зарегистрированы под именем
/// размещения — `cells("depot01a")` это те же клетки, что `cells("griddoor")`
/// (флагированная половина решётки, единственная в реестре; вторая (3,26) —
/// нефлагированный след двойного имени, вне реестра по правилу волны 4-хвост).
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты freezone), выведен из дефолтных прогонов; запускать явно --ignored"]
fn aliased_cells_equal_grid_cells() {
    let Some(scene) = real_level("freezone") else {
        return;
    };
    let alias = scene.doors.cells().cells("depot01a").to_vec();
    let grid_name = scene.doors.cells().cells("griddoor").to_vec();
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

/// End to end on shipped data: `h_house`'s `door2` is `usekey=picklock usewisdom=60`,
/// and `sub_566F50` decides what happens to it.
///
/// Three states of the same door, in the order the original checks them
/// ([`crate::logic::doors::use_permission`]):
///
/// 1. no key, wisdom at or under the threshold → refused, and the routing table does not move;
/// 2. a `key(picklock)` in the pack → opens, **and the key is gone** (`0x567213` unlinks it,
///    `0x567226` destroys it);
/// 3. shut it again → still opens, on the "already used" memo alone, with no key left to spend.
///
/// Step 3 is the one that proves the memo has to exist: without it a body could open a door and
/// then be unable to close the door it just opened.
#[test]
fn a_locked_shipped_door_wants_its_key_and_spends_it() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    scene.set_possess_any(true);
    let door = "door2";
    let cells = scene.doors.cells().cells(door).to_vec();
    assert!(!cells.is_empty(), "h_house names `{door}` on its grid");
    assert_eq!(
        scene
            .level_objects
            .by_name(door)
            .find_map(|object| object.use_key.clone())
            .as_deref(),
        Some("picklock")
    );
    assert_eq!(
        scene
            .level_objects
            .by_name(door)
            .map(|object| object.use_wisdom)
            .next(),
        Some(60)
    );

    // A body the threshold really does exclude -- picked by its own stat, not by name, so the
    // test cannot start passing because some other body was chosen.
    let actor = scene
        .bodies()
        .find(|(_, placement)| placement.wisdom > 0 && placement.wisdom <= 60)
        .map(|(number, _)| number)
        .expect("h_house places a body of ordinary wisdom");
    scene.selected = Some(actor);
    // Использование -- слот 2 (`sub_567E20`) ПО ПРИБЫТИИ подхода; гейт
    // здесь проверяется вплотную (постановкой на соседнюю клетку), ходьбу меряют
    // далёкие проверки контейнера.
    assert!(scene.debug_teleport_body(actor, a_hex_beside(&scene, &cells)));
    let actor_name = scene.body(actor).sys_name.clone();
    let hex = scene
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    scene.debug_set_cursor_hex(Some(hex));

    assert!(
        !scene.debug_use_at_cursor(),
        "no key and wisdom <= 60: gf_need_key, and the door stays shut"
    );
    assert_eq!(scene.doors.get(door).map(|state| state.open), Some(false));
    // And the refusal is now VISIBLE -- the two `str_res` lines `sub_566F50` posts,
    // resolved through the shipped table and filled with the actor's name. Asserted on the
    // shipped Russian text, so a reader that lost the table or the `%s` shows up here.
    assert_eq!(
        scene.debug_messages(),
        [
            format!("{actor_name}: нужен ключ"),
            format!("{actor_name}: не открывается!"),
        ],
        "the pane must carry gf_need_key then open_fail"
    );

    // Hand it a lockpick -- the item 25 of the corpus's 46 locks ask for.
    let slot = scene
        .body_mut(actor)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Key("picklock".to_owned()),
        )
        .expect("the backpack has room");
    assert!(scene.debug_use_at_cursor(), "the key opens it");
    assert_eq!(scene.doors.get(door).map(|state| state.open), Some(true));
    assert_eq!(
        scene.debug_messages().last().map(String::as_str),
        Some(format!("{actor_name}: вскрыто!").as_str()),
        "open_success closes the successful use"
    );
    assert!(
        scene
            .debug_messages()
            .iter()
            .any(|line| line.contains("picklock")),
        "gf_key_used names the key that was spent: {:?}",
        scene.debug_messages()
    );
    assert!(
        scene.body(actor).inventory.slot(slot).is_none(),
        "the key is spent -- sub_566F50 destroys it on use"
    );

    // And the memo carries the body past a lock it can no longer pick.
    assert!(scene.doors.was_used(door));
    assert!(
        scene.debug_use_at_cursor(),
        "an already-used object needs no key the second time"
    );
    assert_eq!(scene.doors.get(door).map(|state| state.open), Some(false));
}

/// The hidden-movement mask is really installed per turn, and it really decides by
/// category.
///
/// ⛔ Rewritten by `PLAN.md` A2. This test used to assert `for_computer_turn(0)` and called
/// that "the shipped default" -- it was asserting the port's own guess. The registry
/// (`sub_4908A0`) registers all ten checkboxes as `1`, so a shipped install shows the AI moving.
#[test]
fn the_hidden_movement_mask_follows_the_turn_and_the_category() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let enemy = scene
        .bodies()
        .find(|(_, placement)| turn::side_of_team(&placement.team) == Some(turn::Side::Enemy))
        .map(|(number, _)| number)
        .expect("h_house places enemies");

    // The player's own turn installs an EMPTY mask: nothing is shown through it at all.
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Player));
    assert_eq!(
        scene.camera_mask,
        hidden_movement::CameraMask::for_player_turn()
    );
    assert!(!scene.shows_move_of(enemy));

    // A computer side's turn installs `BASE_MASK | checkboxes`, and on a shipped install the
    // checkbox word is the full `0x3FF00` -- so the enemy's move IS watched out of the box.
    scene.debug_end_turn();
    assert_eq!(scene.current_turn_side(), Some(turn::Side::Enemy));
    assert_eq!(
        scene.camera_mask,
        hidden_movement::CameraMask::for_computer_turn(0x3FF00),
        "the shipped registry defaults light every checkbox"
    );
    assert!(scene.shows_move_of(enemy));

    // Clearing the word is what the options screen's checkboxes do; then nothing is shown,
    // because `BASE_MASK` alone carries no category bit.
    scene.camera_mask = hidden_movement::CameraMask::for_computer_turn(0);
    assert!(!scene.shows_move_of(enemy));

    // And the MOVE bits alone are enough -- the matcher never reads a shoot bit.
    scene.camera_mask = hidden_movement::CameraMask::for_computer_turn(ALL_MOVES_SHOWN);
    assert!(scene.shows_move_of(enemy));
}

/// Блок F-c: мышь в виде от бойца ДОХОДИТ до стратегии — до этого блока
/// [`GameScene::drive_camera_input`] выходил из функции сразу, и режим `2` был смотровым.
///
/// Настоящий уровень, настоящее тело с `view_bone`, настоящий путь ввода. Проверяются три
/// вещи разом: гейт кнопок (только правая), точная величина шага (`camera_speed * пиксели /
/// сторона экрана`, БЕЗ `dt`) и то, что орбита при этом не тронута.
#[test]
fn the_mouse_turns_the_person_camera_and_only_with_the_right_button() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some(body) = scene.body_numbers().find(|&body| {
        scene.body(body).team == squad::PLAYER_TEAM && !scene.body(body).view_bone.is_empty()
    }) else {
        eprintln!("skip: h_house offered no player body with a view_bone");
        return;
    };
    assert!(scene.debug_select(body));
    scene.debug_toggle_person_camera();
    assert_eq!(scene.debug_person_camera_body(), Some(body));
    scene.frame_size = (800, 600);
    let orbit_before = scene.camera.orbit_distance();

    // Ни одна кнопка не зажата -- дельта СЪЕДЕНА, но углы не тронуты.
    scene.cursor_delta = (40.0, 30.0);
    scene.drive_camera_input(0.016);
    assert_eq!(scene.camera.person_yaw(), 0.0);
    assert_eq!(scene.camera.person_pitch(), 0.0);
    assert_eq!(
        scene.cursor_delta,
        (0.0, 0.0),
        "дельта съедена в любом случае"
    );

    // Правая ВМЕСТЕ с левой -- тоже отказ ([ДИЗ] `0x40320E`/`0x403218`).
    scene.held_mouse_buttons = (true, true, false);
    scene.cursor_delta = (40.0, 30.0);
    scene.drive_camera_input(0.016);
    assert_eq!(scene.camera.person_yaw(), 0.0);

    // Только правая -- работает, и величина шага ровно `speed * px / сторона`.
    scene.held_mouse_buttons = (false, true, false);
    scene.cursor_delta = (40.0, 30.0);
    scene.drive_camera_input(0.016);
    let speed = scene.camera.camera_speed();
    assert!(
        (scene.camera.person_yaw() - speed * 40.0 / 800.0).abs() < 1e-6,
        "{}",
        scene.camera.person_yaw()
    );
    assert!(
        (scene.camera.person_pitch() - speed * 30.0 / 600.0).abs() < 1e-6,
        "{}",
        scene.camera.person_pitch()
    );
    // И это НЕ зависит от `dt`: тот же шаг при вчетверо большем кадре.
    let yaw_after_one = scene.camera.person_yaw();
    scene.cursor_delta = (40.0, 0.0);
    scene.drive_camera_input(0.064);
    assert!(
        (scene.camera.person_yaw() - 2.0 * yaw_after_one).abs() < 1e-6,
        "{}",
        scene.camera.person_yaw()
    );
    // Орбиты у режима `2` нет вовсе -- её никто не трогал.
    assert_eq!(scene.camera.orbit_distance(), orbit_before);
}

/// ⛔ Живой прогон 2026-08-15: «теперь опять можно смотреть в небо». Коридор наклона у орбиты
/// есть и он оригинала ([ДАН] `0x6F3B34` = 35.0°, `0x6F3B38` = 89.9°), но проверялся он только
/// вызовом [`Camera::orbit_pitch`] напрямую. Этот тест ведёт орбиту СОБЫТИЯМИ, тем самым путём,
/// которым её ведёт рука, и упирается в оба конца.
#[test]
fn dragging_the_orbit_to_either_extreme_stops_inside_the_originals_corridor() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.mouse_sensitivity = 1.7;
    // Правая кнопка = орбита. `Shift` НЕ нажат: с ним ветка другая и коридора у неё нет.
    scene.held_mouse_buttons = (false, true, false);
    assert!(!scene.pressed.shift);

    let mut drag = |scene: &mut GameScene, dy: f64| {
        for _ in 0..200 {
            scene.on_event(UiEvent::RelativeMouseMotion { delta: (0.0, dy) }, &mut ctx);
            scene.drive_camera_input(0.016);
        }
        scene.camera.pitch_radians().to_degrees()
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

/// **ГЕЙТ КРАЕВОГО СКРОЛЛА.** Жалоба живого прогона: доводишь курсор до края — камера
/// почти никогда не начинает тянуть уровень; в оригинале курсор ПРИЛИПАЕТ и уровень едет
/// всегда.
///
/// Пороги были ВЕРНЫЕ (`docs/audit/recon-edge-scroll.md`: `x < 2.0` — [ДИЗ] константа
/// `0x682300`, `x > W - 3` — [ДИЗ] `sub eax, 3` на `0x403094`). Расхождение — в источнике
/// позиции: у порта не было собственного курсора, он брал ОС-указатель, а тот за кромкой окна
/// перестаёт слать события, и позиция замирала ВНУТРИ кадра. Хуже: пока позиции не было
/// вовсе, `drive_camera_input` каждый кадр подставлял середину экрана.
///
/// ⛔ **Переписан 2026-08-15 по второму живому прогону, а не подогнан.** Прежняя редакция
/// гоняла позицию относительными счётчиками — так порт и работал, пока указатель был заперт всё
/// время уровня. Владелец на это ответил «свободного курсора теперь нет, он приклеен к центру»:
/// на macOS отвязанный указатель шлёт только `*MouseDragged`, а свободное `MouseMoved` — нет.
/// Теперь замок живёт лишь на время жеста камеры, а вне жеста позицию кладёт ОС
/// (`UiEvent::CursorPosition`), и тест ходит ТЕМ ЖЕ путём, что игра.
///
/// ⚠️ Насыщения на `-1` в этом режиме не бывает: ОС не выпускает указатель за окно и
/// останавливает его на `0` / `W - 1`. Полоса от этого не пропадает — `0 < 2.0` слева и
/// `W - 1 > W - 3` справа, — но становится на пиксель уже, чем у оригинала. Записано в
/// `KNOWN_DIVERGENCES.md`; сама арифметика зажима покрыта золотыми таблицами
/// (`tests/oracle_cursor.rs`, 44 625 точек), а не этим тестом.
#[test]
fn dragging_the_mouse_past_the_edge_saturates_the_cursor_and_keeps_scrolling() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.mouse_sensitivity = 1.7;

    // Середина кадра — заведомо вне полосы: тест не может пройти «просто так».
    let os_cursor = |x: f64, y: f64| UiEvent::CursorPosition { physical: (x, y) };
    scene.on_event(os_cursor(400.0, 300.0), &mut ctx);
    assert_eq!(scene.cursor_screen, Some((400.0, 300.0)));

    // Игрок доводит указатель до левой кромки окна. Дальше ОС его не пустит — это и есть
    // крайнее значение, которое порт когда-либо увидит.
    scene.on_event(os_cursor(0.0, 300.0), &mut ctx);
    assert_eq!(scene.cursor_screen, Some((0.0, 300.0)));
    let edge = scene.cursor_screen.expect("позиция от ОС").0;
    assert!(
        edge < crate::logic::camera_input::edge_scroll_near_margin(scene.frame_size.0 as f32),
        "кромка окна {edge} обязана лежать ВНУТРИ полосы -- иначе скролл не поймать"
    );

    // И теперь — то, ради чего всё: камера тянет уровень КАЖДЫЙ кадр, пока курсор упёрт.
    // Дельта устройства при этом уже вычерпана (её съел предыдущий кадр), так что двигать
    // ничего не нужно: работает одна лишь позиция.
    scene.cursor_delta = (0.0, 0.0);
    let mut previous = scene.camera().position();
    for frame in 0..4 {
        scene.tick(Duration::from_millis(16), &mut ctx);
        let now = scene.camera().position();
        assert!(
            (now[0] - previous[0]).abs() > 1e-4 || (now[1] - previous[1]).abs() > 1e-4,
            "кадр {frame}: краевой скролл обязан двигать камеру, а она стоит на {now:?}"
        );
        previous = now;
    }

    // Симметрично: правая кромка окна -- последний пиксель, `W - 1`.
    scene.on_event(os_cursor(799.0, 300.0), &mut ctx);
    assert_eq!(scene.cursor_screen, Some((799.0, 300.0)));
    let edge = scene.cursor_screen.expect("позиция от ОС").0;
    assert!(
        edge > scene.frame_size.0 as f32
            - crate::logic::camera_input::edge_scroll_far_margin(scene.frame_size.0 as f32),
        "правая кромка {edge} обязана лежать внутри полосы"
    );
    scene.cursor_delta = (0.0, 0.0);
    let mut previous = scene.camera().position();
    for frame in 0..4 {
        scene.tick(Duration::from_millis(16), &mut ctx);
        let now = scene.camera().position();
        assert!(
            (now[0] - previous[0]).abs() > 1e-4 || (now[1] - previous[1]).abs() > 1e-4,
            "кадр {frame}: у правой кромки скролл обязан двигать камеру, а она стоит на {now:?}"
        );
        previous = now;
    }
}

/// ⛔ **Гейт против регрессии, которую поймал только живой прогон:** пока кнопка камеры не
/// зажата, указатель обязан быть СВОБОДЕН.
///
/// 2026-08-15 порт запирал его на всё время уровня (`CursorGrabMode::Locked`), и на macOS это
/// отняло у него свободное движение целиком: отвязанному указателю система шлёт только
/// `*MouseDragged`, поэтому камера правой кнопкой крутилась, а курсор стоял намертво. Замок
/// теперь совпадает по времени с жестом камеры — ровно тогда движение и приходит.
#[test]
fn the_pointer_is_free_until_a_camera_button_grabs_it() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);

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

/// Блок E, and this is the PORT'S decision rather than the original's: a player who grabs the
/// camera keeps it for the rest of the activity, instead of having it torn back 0.2 s later.
#[test]
fn manual_camera_input_stops_the_follow_for_the_rest_of_the_activity() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some(_) = start_a_long_watched_walk(&mut scene) else {
        eprintln!("skip: h_house offered no walkable body/route");
        return;
    };
    let armed = scene.camera_take.map(EntityTake::next_at);

    // The `Left`/`Down` arrow, i.e. `sub_402CF0`'s own pan, through the real input path.
    scene.frame_size = (800, 600);
    scene.pressed.set(KeyCode::ArrowLeft, true);
    scene.drive_camera_input(0.016);
    assert!(scene.camera_take.is_some_and(EntityTake::is_suspended));

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..125 {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(16), &mut ctx);
        if !scene.is_moving() {
            break;
        }
        assert_eq!(
            scene.camera_take.map(EntityTake::next_at),
            armed,
            "a suspended take re-armed itself -- the follow took the camera back"
        );
    }
}

/// (глазной прогон 09.09, пункт 2.5): класс камеры скрытого движения для машины —
/// СТОРОНА СЛОВА, а не «техника с экипажем/пустая» (гипотеза `crewed` снята разведкой
/// `…vehicle-stop-and-camera.md` §2: ветка `0x4000`/`0x10000` — сторона 8 по КЛАССУ тела).
/// Машина, принявшая сторону отряда (`sub_515A30`/`sub_518F80` при посадке), — кандидат
/// класса «свои» (бит `0x400`); чекбокс «техника на уровне» (`0x4000`) за неё больше не
/// отвечает. Пустая машина стороны 1 («ничья», скриптовый трамвай до посадки) — класс
/// нейтралов (`0x1000`).
#[test]
fn a_carrier_is_camera_classified_by_its_word_side() {
    let Some(mut scene) = china_town_for_vehicles() else {
        return;
    };
    let jeep = the_jeep(&scene);

    // До посадки: слово «ничей» (1) — нейтральный класс.
    scene.camera_mask = hidden_movement::CameraMask::for_computer_turn(
        hidden_movement::NEUTRAL_MOVE | hidden_movement::CIVILIAN_VEHICLE_MOVE,
    );
    assert!(
        scene.shows_move_of(jeep),
        "пустая машина стороны 1 показывается по чекбоксу нейтралов"
    );
    scene.camera_mask =
        hidden_movement::CameraMask::for_computer_turn(hidden_movement::CIVILIAN_VEHICLE_MOVE);
    assert!(
        !scene.shows_move_of(jeep),
        "бит civilian_vehicles не отвечает за машину стороны 1"
    );

    // После посадки: слово — сторона отряда (4), класс «свои».
    let beside = a_free_cell_beside(&scene, jeep, 0);
    let moru = a_player_mechanic(&mut scene, beside);
    assert!(scene.debug_board_carrier(jeep, moru));
    scene.camera_mask =
        hidden_movement::CameraMask::for_computer_turn(hidden_movement::FRIEND_MOVE);
    assert!(
        scene.shows_move_of(jeep),
        "носитель со стороной отряда показывается по чекбоксу «свои»"
    );
    scene.camera_mask =
        hidden_movement::CameraMask::for_computer_turn(hidden_movement::CIVILIAN_VEHICLE_MOVE);
    assert!(
        !scene.shows_move_of(jeep),
        "«техника на уровне» (civilian_vehicles) не отвечает за машину стороны игрока"
    );
}

/// (живой прогон car2.log: «Space сфокусировался на том месте, где я посадил
/// хакера в трамвай, а не на трамвае»): фокус камеры по выделенному СИДЯЩЕМУ — позиция
/// НОСИТЕЛЯ, как и кольцо выделения.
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
