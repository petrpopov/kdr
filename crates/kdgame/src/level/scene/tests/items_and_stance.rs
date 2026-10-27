//! Тесты сцены: предметы в руках, стойки, лечение.

use super::*;

/// ≙ `sub_514190` `[0x5141EA]`: подъём уровня опытом играет cue 25 (`levelup` → `interface/levelup`); опыт БЕЗ смены уровня молчит (give ответил `None`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_levelup_sounds_levelup_and_a_flat_give_stays_silent() {
    let mut scene = real_h_house();
    let player = scene
        .bodies()
        .find(|(_, placement)| placement.experience.is_some())
        .map(|(number, _)| number)
        .expect("на h_house есть человек с опытом");
    // Первый порог шипнутых levelups.txt = 500: 600 опыта поднимают уровень.
    let before = scene.debug_ui_cue_log().len();
    scene.debug_give_experience(player, 600);
    assert_eq!(
        scene.debug_ui_cue_log()[before..],
        ["sounds/interface/levelup.wav".to_owned()],
        "новый уровень звучит"
    );
    // Тот же уровень — звука нет.
    scene.debug_give_experience(player, 10);
    assert_eq!(
        scene.debug_ui_cue_log().len(),
        before + 1,
        "без подъёма уровня cue нет"
    );
}

/// Колонка матрицы видов приезжающего бойца читается с ТОГО ЖЕ ответа `sub_516A10`, что и проп в руке (`sub_548020` кормит им и класс, и модель — {ДИЗ 0x548098..0x548105}), а не из колонок таблицы расстановки, которых у вступившего в отряд бойца нет (`squad_add` приезжает без `items`), запись же везёт живой инвентарь. {ДАН} `china_town.txt`, строка `job`: `hands = -`, `backpack = brooklin_normal`; `weapons.txt`, `brooklin`: `hold_type = rifle`. Лог владельца: `classes[… Rifle=1]` — Джоб считался в `Freehands` при живом стволе в инвентаре, бегал с дробовиком как с пистолетом.
/// Мутация: вернуть класс из `placed.items` (`hold::held_item` в цикле загрузки) — у Джоба они пусты, первая половина краснеет (`Freehands`); разрешить класс, оставив проп кадровому диффу без общего источника, — краснеет вторая.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_recruited_fighter_arrives_playing_his_own_weapons_column() {
    let mut china = real_level("china_town");
    crate::logic::squad::roster::reset();
    crate::logic::squad::roster::with(|roster| {
        assert!(roster.allow("job"), "job is admitted by the roster");
    });
    let Some(job) = china.body_by_sys_name("job") else {
        panic!("china_town seats job at phase 0");
    };
    assert!(china.squad_add("job"), "job joins through the roster gate");
    // Ствол кладётся тем же приёмом, что добыча в соседней проверке переезда: важен ЖИВОЙ инвентарь, а не путь клика.
    let brooklin = crate::logic::carried::Carried::from_kind(
        "brooklin",
        crate::logic::items::ItemKind::Weapon,
        &china.level.item_tables,
    )
    .expect("brooklin is a weapon");
    china
        .body_mut(job)
        .inventory
        .insert(crate::logic::death::Group::Hands, brooklin)
        .expect("руки пусты, место есть");
    assert!(
        GameScene::body_weapon(china.body(job), &china.level.item_tables).is_some(),
        "у вступившего бойца в живом инвентаре есть ствол"
    );

    let Some(arrived) = china.arrive_at_named_level("h_house", None) else {
        panic!("h_house must load as a named-level destination");
    };
    let Some(job) = arrived.body_by_sys_name("job") else {
        panic!("вступивший боец обязан приехать на следующую карту");
    };
    assert_eq!(
        arrived.body(job).weapon_class,
        Some(crate::model::species::WeaponClass::Rifle),
        "приехавший боец играет колонку своего живого оружия, а не Freehands"
    );
    assert!(
        arrived.active_prop_kind(job).is_some(),
        "и проп в руке разрешается с того же ответа, что и колонка"
    );
    crate::logic::squad::roster::reset();
}

/// Весь путь игрока до смены карты СОБЫТИЯМИ: боец на стыке, `Enter` поднимает вопрос, подтверждение — внутренним вызовом [`Self::arrive_through_exit`], той же функцией, что жмёт «да» (`go_through_exit` — обёртка). Клик по «да» здесь не делается: он строит прибытие прямо в `SceneCmd::Switch`, снаружи непрозрачный; вторая постройка при едущем реестре означала бы второй переход с ЗАСТЫВШИМ составом отряда (позы снимаются с тел, которых у сдавшей сцены уже нет). Возвращается сцена от ЕДИНСТВЕННОЙ постройки.
fn cross_over_by_answering_yes(scene: &mut GameScene) -> GameScene {
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert_eq!(
        scene.questions.exit.as_ref().map(|pending| pending.slot),
        Some(1),
        "the party stands on h_house's crossing point 1"
    );
    scene
        .arrive_through_exit(1, None)
        .expect("h_house's exit 1 leads to china_town, which ships a map")
}

/// Сторона БЕГА: включил бег — перешёл — на новой карте бежит. Сверяется ТОЧНОЕ `Gait::Run` (не «не Walk»), обе оси сразу (стойка `SimpleStand`) и цена гекса, как её считает `sub_583730` для бега: без пересчёта цены поле бы восстановилось, а подсветка дальности и списание очков на первом ходу новой карты врали бы на шаг.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_running_squad_member_is_still_running_after_the_level_transition() {
    let mut scene = real_h_house();
    quiet_after_load();
    if walk_the_party_onto_a_crossing(&mut scene).is_none() {
        panic!("h_house offered no reachable crossing hex");
    }
    let player = squad_body(&scene);
    assert!(scene.debug_select(player), "the squad body is selectable");
    // Бег включается ТЕМ ЖЕ входом, что у игрока (кнопка панели / `KeyB` → `Switch2Run`).
    let change = scene
        .toggle_selected_gait()
        .expect("a selected body must answer the run toggle");
    assert_eq!(change.gait, movepoints::Gait::Run);
    assert!(!change.vetoed, "h_house's player body may run");
    assert_eq!(scene.body(player).gait, movepoints::Gait::Run);
    let running_price = scene
        .body(player)
        .movement
        .as_ref()
        .map(|movement| movement.mp_per_hex);

    let arrived = cross_over_by_answering_yes(&mut scene);
    assert_eq!(arrived.level.name, "china_town");
    let landed = squad_body(&arrived);
    assert_eq!(
        arrived.body(landed).gait,
        movepoints::Gait::Run,
        "бег обязан переехать вместе с бойцом: `GraphHuman+44` — поле ТЕЛА, а тела при \
             переходе не пересоздаются (`sub_5107C0`)"
    );
    assert_eq!(
        arrived.body(landed).stance,
        movepoints::Stance::SimpleStand,
        "стойка при этом не должна была никуда деться в другую сторону"
    );
    assert_eq!(
        arrived
            .body(landed)
            .movement
            .as_ref()
            .map(|movement| movement.mp_per_hex),
        running_price,
        "`sub_583730`: цена гекса обязана быть пересчитана под бег, иначе поле восстановлено, \
             а стоит гекс как при шаге"
    );
    // Три перехода подряд, а не один: следующий переезд снимает позу с ЖИВЫХ тел прибывшей сцены, и она уже должна быть бегущей; иначе правка сработала бы ровно один раз.
    assert_eq!(
        arrived
            .carried_squad()
            .members
            .iter()
            .map(|member| (member.gait, member.stance))
            .collect::<Vec<_>>(),
        vec![(movepoints::Gait::Run, movepoints::Stance::SimpleStand)],
        "отряд, уезжающий с china_town ДАЛЬШЕ, обязан увозить тот же бег"
    );
}

/// Сторона ПРИСЕДА: судьба стойки та же (`GraphHuman+48` сериализуется тем же слотом 3, что походка), и она стоит **7 MP** (`dword_703EA4`), так что потерянная стойка — ещё и потерянные очки хода. Проверяется и РЕНДЕР: приехавший присевшим боец собирается блоком клипов `Sit`, а не `SimpleStand`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_crouching_squad_member_is_still_crouching_after_the_level_transition() {
    let mut scene = real_h_house();
    quiet_after_load();
    if walk_the_party_onto_a_crossing(&mut scene).is_none() {
        panic!("h_house offered no reachable crossing hex");
    }
    let player = squad_body(&scene);
    assert!(scene.debug_select(player), "the squad body is selectable");
    let (stance, gait) = scene
        .toggle_selected_stance()
        .expect("a selected body must answer the sit toggle");
    assert_eq!(
        stance.map(|change| change.stance),
        Some(movepoints::Stance::Crouch)
    );
    // `Switch2Sit` пишет ОБЕ оси: стойка `1`, походка `2` («садишься — переходишь на шаг»).
    assert_eq!(gait.map(|change| change.gait), Some(movepoints::Gait::Walk));
    let crouched_price = scene
        .body(player)
        .movement
        .as_ref()
        .map(|movement| movement.mp_per_hex);

    let arrived = cross_over_by_answering_yes(&mut scene);
    assert_eq!(arrived.level.name, "china_town");
    let landed = squad_body(&arrived);
    assert_eq!(
        arrived.body(landed).stance,
        movepoints::Stance::Crouch,
        "присед обязан переехать вместе с бойцом"
    );
    assert_eq!(
        arrived.body(landed).gait,
        movepoints::Gait::Walk,
        "`Switch2Sit` оставил шаг — он и обязан приехать, а не превратиться в бег"
    );
    assert_eq!(
        arrived
            .body(landed)
            .movement
            .as_ref()
            .map(|movement| movement.mp_per_hex),
        crouched_price,
        "`sub_583730`: присед умножает цену гекса на `hex_cost_crouch_factor`, и это должно \
             доехать вместе со стойкой"
    );
    // Рендерная половина: тело собрано блоком `Sit`, а не стоячим (`sub_449800`).
    let drawn = arrived
        .drawn_body(landed)
        .expect("the carried squad member IS drawn");
    let Some(pools) = arrived.body_pools(landed) else {
        panic!("a resolved people body must have both stance blocks");
    };
    assert!(
        Arc::ptr_eq(
            &arrived.prepared().characters[drawn].clip_pool,
            &pools.crouch.stay
        ),
        "приехавший присевшим боец обязан рисоваться блоком `Sit`; стоячий пул здесь — это \
             «логика присела, фигурка стоит»"
    );
}

/// ≙ `sub_516A10`: флаг выбирает ИСТОЧНИК активного предмета, обе стороны закреплены точным номером слота.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_active_item_comes_from_the_hands_or_from_the_quick_access_cursor() {
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);

    let any = carried::class::ANY;

    // Флаг опущен: слот РУК, точно. Не «первый занятый»: слот 1 (голова) занят и ниже, и геттер, читающий группу 8, ответил бы `Some(1)`.
    assert_eq!(scene.active_item_slot(body, any), Some(3));
    assert_ne!(
        scene.active_item_slot(body, any),
        Some(1),
        "`sub_516A10`'s down branch is `slots[3]`, not a scan of the storage"
    );
    scene.body_mut(body).fast_access_slot = Some(22);
    assert_eq!(
        scene.active_item_slot(body, any),
        Some(3),
        "with the flag down `sub_516A10` never asks the strategy"
    );

    // Флаг поднят: то, на что указывает курсор.
    scene.body_mut(body).fast_access = true;
    assert_eq!(scene.active_item_slot(body, any), Some(22));
    scene.body_mut(body).fast_access_slot = Some(24);
    assert_eq!(scene.active_item_slot(body, any), Some(24));

    // {ДИЗ `0x516A51 je 0x516A81`}: курсор «в никуда» откатывается на руки — поднятый флаг не значит «только рюкзак». Обе формы «никуда» идут этой веткой: опустошённый слот ({ВЫВОД ПОРТА}) и ни разу не шагнувший курсор.
    scene.body_mut(body).fast_access_slot = Some(23);
    assert_eq!(scene.active_item_slot(body, any), Some(3));
    assert_ne!(
        scene.active_item_slot(body, any),
        None,
        "this port answered `None` here until the disassembly said otherwise"
    );
    scene.body_mut(body).fast_access_slot = None;
    assert_eq!(scene.active_item_slot(body, any), Some(3));
}

/// ≙ `0x516A94 call 0x4FB390` / `0x516A99 test [ebp+8], eax`: МАСКА — второй аргумент `sub_516A10`, а класс, который её не проходит, даёт `nullptr`. Обе стороны границы на одном теле: в руках оружие, курсор на аптечке, и каждая маска выбирает ровно один из двух.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_active_item_is_filtered_by_the_class_mask() {
    use crate::logic::carried::class;
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);

    // Руки: оружие. Маска оружия его находит, маска аптечки нет.
    assert_eq!(scene.active_item_slot(body, class::WEAPON), Some(3));
    assert_eq!(scene.active_item_slot(body, class::MEDIKIT), None);
    assert_eq!(scene.active_item_slot(body, class::ANY), Some(3));

    // Курсор на аптечке (слот 26): наоборот.
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(26);
    assert_eq!(scene.active_item_slot(body, class::MEDIKIT), Some(26));
    assert_eq!(
        scene.active_item_slot(body, class::WEAPON),
        None,
        "`sub_516A10(inv, 1)` must not fall back to the hands when the ACTIVE item is a medikit"
    );
    assert_ne!(
        scene.active_item_slot(body, class::WEAPON),
        Some(3),
        "the hands are not a second chance for a mask the active item missed"
    );

    // Граната — `4`: проходит маску броска `772`, маску оружия нет.
    scene.body_mut(body).fast_access_slot = Some(24);
    assert_eq!(scene.active_item_slot(body, class::THROWN), Some(24));
    assert_eq!(scene.active_item_slot(body, class::GRENADE), Some(24));
    assert_eq!(scene.active_item_slot(body, class::WEAPON), None);
    // Патроны проходят только бит боеприпасов.
    scene.body_mut(body).fast_access_slot = Some(22);
    assert_eq!(scene.active_item_slot(body, class::AMMO), Some(22));
    assert_eq!(scene.active_item_slot(body, class::ANY), Some(22));
    assert_eq!(scene.active_item_slot(body, class::WEAPON), None);
    assert_eq!(scene.active_item_slot(body, class::THROWN), None);
}

/// «При выборе `B` рюкзака мы не должны видеть предметы в руках, а перебирать основной рюкзак и карманы». ≙ ЧЕТВЁРТОЕ условие шага курсора, дизассемблер `0x583186`..`0x5831D5` (и то же в шаге назад `0x583045`), см. [`GameScene::fast_access_ring`]. Два отдельных факта, любого одного хватило бы неверной реализации: (1) полный круг в ОБЕ стороны не останавливается на слоте `3`; (2) исключается ПРЕДМЕТ В РУКАХ, а не его ТИП — при том же стволе в руках и в рюкзаке рюкзачный остаётся остановкой (оригинал сравнивает id экземпляра `item+4`; порт, сравнивающий `sys_name`, провалится).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_quick_access_ring_never_stops_on_the_item_in_the_hands() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let mut ctx = crate::testkit::ctx();
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = None;

    // 1. Два полных круга в каждую сторону. Ствол в руках держится в руках и лежит в группе 8: удержать его вне круга может только четвёртое условие.
    for key in [KeyCode::BracketRight, KeyCode::BracketLeft] {
        for _ in 0..2 * GAPPY_OCCUPIED.len() {
            scene.on_event(key_event(key, true), &mut ctx);
            assert_ne!(
                scene.body(body).fast_access_slot,
                Some(3),
                "the ring stopped on the HANDS -- that is the owner's report verbatim"
            );
        }
    }

    // 2. Одно и то же оружие в обоих местах: `du` в руках (слот 3) и `du` в рюкзаке.
    let mut storage = crate::logic::death::Inventory::<carried::Carried>::new();
    storage.grow_to(24);
    let gun = || carried::Carried::Weapon {
        weapon: "du".to_owned(),
        ammo: Some("standart_shell".to_owned()),
        rounds: Some(2),
    };
    storage.place(3, gun());
    storage.place(23, gun());
    scene.body_mut(body).inventory = storage;
    scene.body_mut(body).fast_access_slot = None;
    for key in [KeyCode::BracketRight, KeyCode::BracketLeft] {
        for _ in 0..3 {
            scene.on_event(key_event(key, true), &mut ctx);
            assert_eq!(
                scene.body(body).fast_access_slot,
                Some(23),
                "the SECOND `du` is a different instance and stays in the ring -- the original \
                     compares `item+4`, an instance id, not a type"
            );
        }
    }
}

/// «При выборе рюкзака кнопкой `B` всё равно виден пистолет в руках»: ≙ `sub_57F180` делает полный шаг курсора внутри КОНСТРУКТОРА стратегии ([`GameScene::seat_fast_access_cursor`], {ВЫВ}) — в момент подъёма `B` активный предмет уже первый элемент круга, без нажатия `[`/`]`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn key_b_seats_the_cursor_on_the_first_item_outside_the_hands() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let mut ctx = crate::testkit::ctx();
    let any = carried::class::ANY;

    assert_eq!(
        scene.active_item_slot(body, any),
        Some(3),
        "flag down: the hands, as `0x516A81` says"
    );
    scene.on_event(key_event(KeyCode::KeyB, true), &mut ctx);
    assert_eq!(
        scene.body(body).fast_access_slot,
        Some(GAPPY_RING[0]),
        "the constructor's own step, taken when the flag went up"
    );
    assert_eq!(
        scene.active_item_slot(body, any),
        Some(24),
        "the grenade, not the gun"
    );
    assert_ne!(
        scene.active_item_slot(body, any),
        Some(3),
        "«при выборе рюкзака кнопкой B всё равно виден пистолет в руках» -- the defect itself"
    );

    // {ВЫВОД ПОРТА} посаженный курсор переживает круг `B`/`B` (ничего из прослеженного не уничтожает стратегию в `inv+0x11C`).
    scene.on_event(key_event(KeyCode::BracketRight, true), &mut ctx);
    assert_eq!(scene.body(body).fast_access_slot, Some(26));
    scene.on_event(key_event(KeyCode::KeyB, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyB, true), &mut ctx);
    assert_eq!(
        scene.body(body).fast_access_slot,
        Some(26),
        "re-entering quick access must not rewind the cursor to the first entry"
    );
}

/// Ветку, которую посадочный шаг не должен съесть: `0x516A4F test eax,eax / je 0x516A81` — без допустимого кандидата активный предмет остаётся тем, что В РУКАХ, флаг поднят или нет. Эта ветка дизассемблирована (в отличие от шага конструктора), поэтому побеждает там, где они расходятся.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn key_b_with_nothing_to_cycle_leaves_the_gun_in_the_hands_active() {
    let mut scene = real_h_house();
    quiet_after_load();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let mut ctx = crate::testkit::ctx();

    // Оружие в руках и ПАТРОНЫ в рюкзаке: заняты, но `sub_52D0E0` их отвергает — круг пуст.
    let mut storage = crate::logic::death::Inventory::<carried::Carried>::new();
    storage.grow_to(24);
    storage.place(
        3,
        carried::Carried::Weapon {
            weapon: "du".to_owned(),
            ammo: Some("standart_shell".to_owned()),
            rounds: Some(2),
        },
    );
    storage.place(
        22,
        carried::Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(10),
        },
    );
    scene.body_mut(body).inventory = storage;
    scene.body_mut(body).fast_access_slot = None;

    scene.on_event(key_event(KeyCode::KeyB, true), &mut ctx);
    assert!(scene.body(body).fast_access, "the flag is up");
    assert_eq!(
        scene.body(body).fast_access_slot,
        None,
        "an empty ring seats nothing; the cursor stays empty"
    );
    assert_eq!(
        scene.active_item_slot(body, carried::class::ANY),
        Some(3),
        "and `sub_516A10` falls back to the hands, which is the disassembled branch"
    );
}

/// Тест клика обязан ДВИГАТЬ МЫШЬ между нажатием и отпусканием (1876 зелёных тестов пропустили мёртвый интерфейс). Кнопка HUD `13` (`backpack`, [`crate::level::hud::BUTTONS`]) ведётся как рукой: `CursorPosition` → нажатие → `CursorPosition` на пиксель → отпускание; флаг поднят ровно ОДИН раз, курсор посажен.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_backpack_hud_button_seats_the_cursor_through_a_pixel_of_tremor() {
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    scene.rig.tactical_cursor = true;

    let (x, y) = {
        let hud = scene.ui.hud.as_mut().expect("h_house reads GameScreen.txt");
        hud.layout(800, 600);
        let widget = hud
            .screen
            .widget("backpack")
            .expect("GameScreen.txt carries the `backpack` row -- button 13");
        let (left, top, right, bottom) = widget.region.bounds();
        ((left + right) / 2, (top + bottom) / 2)
    };
    let at = |x: i32, y: i32| UiEvent::CursorPosition {
        physical: (x as f64, y as f64),
    };

    assert!(!scene.body(body).fast_access, "starts down");
    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    // Дрожь: один физический пиксель, кнопка зажата.
    scene.on_event(at(x + 1, y), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);

    assert!(
        scene.body(body).fast_access,
        "button 13 must raise `storage+72` even when the mouse jitters mid-click"
    );
    assert_eq!(
        scene.body(body).fast_access_slot,
        Some(GAPPY_RING[0]),
        "and it goes through the same `toggle_fast_access` the `B` key does, seating included"
    );
    assert_ne!(
        scene.active_item_slot(body, carried::class::ANY),
        Some(3),
        "the gun in the hands must not stay the active item after the panel button"
    );
}

/// «Модель пистолета остаётся нарисованной на теле»: ≙ `GraphHuman` слот 9 (`sub_548020`) читает `sub_516A10(inv, 0x305)` — АКТИВНЫЙ предмет — и отдаёт его модель `Person::sub_449850` {ДИЗ, `recon-fastaccess-hands.md` §4}; слот 3 там не читается. Идёт на настоящем составе `prison`, виды пропов — те, что загрузчик разрешил по шипнутым `.SKIN`, не заглушки (см. [`the_loader_resolves_a_prop_skin_for_every_carried_hand_holdable_item`]).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_prop_in_the_hand_follows_the_active_item() {
    let mut scene = real_level("prison");
    // Боец с пропом в руках И другим предметом в другом месте: полицейские `prison` держат ствол и носят `shock_grenade`/`electric_grenade`.
    let (body, hands_kind, other_slot, other_kind) = scene
        .body_numbers()
        .find_map(|index| {
            let slots = prop_slots(&scene, index);
            let hands = slots.iter().find(|(slot, _)| *slot == 3).map(|(_, k)| *k)?;
            let (slot, kind) = slots.iter().find(|(slot, k)| *slot != 3 && *k != hands)?;
            Some((index, hands, *slot, *kind))
        })
        .expect("prison arms somebody with a gun in hand and another prop in the pack");

    // Ничего не двигалось — рендереру не сообщается ничего: проп загрузки уже и есть то, во что разрешается активный предмет, для каждого тела карты.
    assert_eq!(
        scene.take_held_kind_changes(),
        Vec::new(),
        "a still level must push no prop overrides"
    );
    assert_eq!(scene.active_prop_kind(body), Some(hands_kind));

    // Быстрый доступ поднят, курсор на другом предмете: рука меняет рисуемое.
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(other_slot);
    assert_eq!(
        scene.active_prop_kind(body),
        Some(other_kind),
        "the prop is resolved off `sub_516A10`, not off slot 3"
    );
    assert_ne!(
        scene.active_prop_kind(body),
        Some(hands_kind),
        "«модель пистолета остаётся нарисованной на теле» -- the defect itself"
    );
    assert_eq!(
        scene.take_held_kind_changes(),
        vec![(body, Some(other_kind))],
        "and exactly that one body is pushed to the renderer"
    );
    // ДИФФ, а не покадровая запись: смена пропа переаллоцирует GPU-буферы, неподвижный кадр не должен пушить ничего.
    assert!(
        scene.take_held_kind_changes().is_empty(),
        "the same state twice must not re-push"
    );

    // Флаг опущен: `0x516A81` снова делает руки активным предметом, ствол возвращается.
    scene.body_mut(body).fast_access = false;
    assert_eq!(
        scene.take_held_kind_changes(),
        vec![(body, Some(hands_kind))]
    );

    // Предмет без `hold_model` (аптечка на шипнутых строках) опустошает руку — ветка «нет активного предмета» у `sub_548020`; проверяется, где такой слот есть.
    let drawn_slots = prop_slots(&scene, body);
    let bare = scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Everything)
        .map(|(slot, _item)| slot)
        .find(|slot| !drawn_slots.iter().any(|(drawn, _)| drawn == slot));
    if let Some(bare) = bare {
        scene.body_mut(body).fast_access = true;
        scene.body_mut(body).fast_access_slot = Some(bare);
        assert_eq!(scene.take_held_kind_changes(), vec![(body, None)]);
    }
}

/// «Оружие не рисуется в руке после того, как предмет переложили» (у Джоба дробовик; у хакера работает, потому что оружие лежало в руке с загрузки). Идёт НАСТОЯЩИМ путём экрана — [`GameScene::click_inventory_slot`], «клик взял, клик положил» (`sub_5B0FB0` / `sub_5B1530`), по координатам раскладки. Формулу [`GameScene::active_prop_kind`] проверяли раньше, путь до неё нет: карта «слот → вид» строилась один раз на загрузке, и переложенный предмет из неё выпадал.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn an_item_clicked_into_the_hands_is_the_one_the_hand_draws() {
    let mut scene = real_level("prison");
    let (body, hands_kind, other_slot, other_kind) = scene
        .body_numbers()
        .find_map(|index| {
            let slots = prop_slots(&scene, index);
            let hands = slots.iter().find(|(slot, _)| *slot == 3).map(|(_, k)| *k)?;
            let (slot, kind) = slots.iter().find(|(slot, k)| *slot != 3 && *k != hands)?;
            Some((index, hands, *slot, *kind))
        })
        .expect("prison arms somebody with a gun in hand and another prop in the pack");

    scene.world.selected = Some(body);
    scene.ensure_inventory_slot_table();
    // Центр прямоугольника предмета — место, куда попал бы указатель владельца.
    let centre = |scene: &GameScene, slot: usize| -> Option<(i32, i32)> {
        let layout = scene.inventory_layout()?;
        layout.groups.iter().find_map(|group| {
            let item = group
                .items
                .iter()
                .find(|item| item.inventory_slot == slot)?;
            let [left, top, right, bottom] = item.rect;
            Some(((left + right) / 2, (top + bottom) / 2))
        })
    };
    let (from_x, from_y) = centre(&scene, other_slot).expect("предмет виден на экране");
    let (hands_x, hands_y) = centre(&scene, 3).expect("рука видна на экране");

    scene.click_inventory_slot(from_x, from_y);
    assert!(
        scene.inventory.held.is_some(),
        "первый клик обязан поднять предмет на курсор"
    );
    scene.click_inventory_slot(hands_x, hands_y);
    assert_eq!(
        scene
            .body(body)
            .inventory
            .slot(3)
            .and_then(|item| scene.prop_kind_of(item)),
        Some(other_kind),
        "предмет обязан лечь в руку -- иначе тест проверяет не то"
    );

    assert_eq!(
        scene.active_prop_kind(body),
        Some(other_kind),
        "рука рисует то, что в неё положили"
    );
    assert_ne!(
        scene.active_prop_kind(body),
        Some(hands_kind),
        "«оружие не рисуется в руке после перекладывания» -- сам дефект"
    );
    assert_eq!(
        scene.take_held_kind_changes(),
        vec![(body, Some(other_kind))],
        "и рендеру об этом сказано ровно один раз"
    );
}

/// Загрузочная половина: проп `.SKIN` разрешается для КАЖДОГО слота, который тело может держать в руке, а не только для ячейки `hands` — без этой карты [`GameScene::active_prop_kind`] нечем отвечать. Мерится на шипнутом составе: на уровне должно быть тело с несколькими проп-слотами, иначе тест выше проверял бы форму, которой данные не дают. `prison`, не `h_house`: на фазе 0 в `h_house` вооружены лишь `player` и пять `controller` (по стволу и аптечке, чей `.SKIN` не SKN2 и пропа не даёт), а двупроповые тела (`loris`, `specops`) сидят на строках с пустой фазой, которые ставит только `spawnz` (`load_population`); `prison` сажает семь полицейских со стволом в руках И гранатами в слоте колена.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_loader_resolves_a_prop_skin_for_every_carried_hand_holdable_item() {
    let scene = real_level("prison");
    let with_props = scene
        .body_numbers()
        .filter(|&index| !prop_slots(&scene, index).is_empty())
        .count();
    assert!(
        with_props > 0,
        "prison places armed bodies; none resolved a prop skin"
    );
    let multi = scene
        .body_numbers()
        .filter(|&index| prop_slots(&scene, index).len() > 1)
        .count();
    assert!(
        multi > 0,
        "no body resolved a prop for anything but its hands -- the map would be pointless \
             and `active_prop_kind` could never differ from the load-time `held_kind`"
    );
    // Проп загрузки и активный предмет согласны по каждому телу: нетронутый уровень рисует то же.
    for (index, placement) in scene.bodies() {
        assert_eq!(
            placement.drawn_prop_kind,
            scene.active_prop_kind(index),
            "body #{index} ({}) would have its prop swapped on the very first frame",
            placement.sys_name
        );
    }
}

/// Маска броска `772 = 4|256|512` — НЕ «гранаты»: `ThingThrowManager` (`sub_5AE600`) и второй шаг `AttackCursorMgr` (`sub_571250`) спрашивают те же три бита, разведка их не разделила (`UNRESOLVED-4`). Пинится источник предмета, а не арифметика броска: она у порта есть только для гранаты (`grenades.txt`), камера и щит упираются в неё уже ПОСЛЕ маски.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_throwing_mask_takes_a_camera_and_a_shield_too() {
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let hands = 3;
    let put = |scene: &mut GameScene, item: carried::Carried| {
        scene.body_mut(body).inventory.take(hands);
        scene.body_mut(body).inventory.place(hands, item);
    };

    for (item, throwable) in [
        (carried::Carried::Camera("spy_camera".to_owned()), true),
        (carried::Carried::Shield("shield".to_owned()), true),
        (carried::Carried::Grenade("handy_grenade".to_owned()), true),
        (carried::Carried::Scanner("scanner".to_owned()), false),
        (
            carried::Carried::Ammo {
                ammo: "standart_shell".to_owned(),
                count: Some(1),
            },
            false,
        ),
    ] {
        put(&mut scene, item.clone());
        let slot = GameScene::throw_item_slot_of(scene.body(body));
        assert_eq!(
            slot.is_some(),
            throwable,
            "{item:?} against mask 772 ({})",
            carried::class::THROWN
        );
    }

    // Камера — половина маски, которой у `carried::grenade_slot` не было: исправление, лишь переименовавшее старый обход рук, ответило бы здесь `None`.
    put(
        &mut scene,
        carried::Carried::Camera("spy_camera".to_owned()),
    );
    assert_ne!(
        GameScene::throw_item_slot_of(scene.body(body)),
        carried::grenade_slot(&scene.body(body).inventory),
        "mask 772 is not the grenade bit alone"
    );
}

/// Поза уезжает с бойцом ПО НОМЕРУ его тела, а не по месту в списке: номер — первый свободный слот (`{ДИЗ 0x516EB7..0x516ECC}`), обход реестра идёт по возрастанию номера, а [`Squad::members`] порт держит в порядке ВСТУПЛЕНИЯ; порядки расходятся, как только кто-то ушёл и вернулся (`remove_hero` в шипнутой кампании 35 раз). Краснеет на сшивке по порядку: после трёх настоящих глаголов (`sub_5C62E0` / `sub_5C71A0` / `sub_5C62E0`) отряд `[bartolomiu #4, player #3]`, обход выдаёт `#3, #4`, `zip` вручил бы позу игрока Бартоломью.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_carried_squad_takes_each_members_pose_from_its_own_body() {
    use crate::logic::pol::world::ScriptWorld;

    let mut scene = real_h_house();
    // ≙ `PoL::HeroAct` `0x5D11E0`: пускает в отряд только объявленных допущенными.
    crate::logic::squad::roster::with(|roster| {
        roster.allow("bartolomiu");
        roster.allow("player");
    });
    assert!(scene.squad_add("bartolomiu"), "Бартоломью стоит на h_house");
    assert!(scene.squad_remove("player"), "игрок был в отряде");
    assert!(scene.squad_add("player"), "и вернулся в него");
    crate::logic::squad::roster::reset();

    let numbers: Vec<Option<usize>> = scene.squad().members.iter().map(|m| m.body).collect();
    let [Some(first), Some(second)] = numbers[..] else {
        panic!("отряд обязан состоять ровно из двух бойцов: {numbers:?}");
    };
    // Без этого проверка вакуумна: сшивка по порядку совпадает с правильной, пока номера растут вместе со списком.
    assert!(
        first > second,
        "порядок бойцов и порядок номеров совпали ({first}, {second}) -- тест перестал              отличать сшивку по номеру от сшивки по порядку"
    );

    // Позы ставятся тем же входом, что у игрока (кнопка панели → `Switch2Run`, `sub_545F70` / `sub_449800`), и РАЗНЫЕ, иначе перепутать их нечем.
    scene.set_gait(first, movepoints::Gait::Run);
    scene.set_stance(second, movepoints::Stance::Crouch);
    let expected: Vec<(movepoints::Gait, movepoints::Stance)> = [first, second]
        .into_iter()
        .map(|number| (scene.body(number).gait, scene.body(number).stance))
        .collect();
    assert_ne!(expected[0], expected[1], "позы обязаны различаться");

    let carried = scene.carried_squad();
    assert_eq!(
        carried
            .members
            .iter()
            .map(|member| (member.gait, member.stance))
            .collect::<Vec<_>>(),
        expected,
        "поза уехала на соседа: отряд сшит с телами по порядку, а не по номеру"
    );
}

/// Реплики ухода (`0x2C` уходящему, `0x2D` остальным) шлёт ТОЛЬКО кнопка «выгнать» (`{ДИЗ 0x589FA2}`,
/// `{ДИЗ 0x589FE9}` в `sub_589E10`); скриптовый `remove_hero` (`sub_5C71A0` → `sub_5287F0`) молчит.
/// Наблюдение — шов `debug_teammate_broadcast` (кому ушла рассылка `0x2D`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_dismiss_button_broadcasts_voices_but_the_script_verb_does_not() {
    use crate::logic::pol::world::ScriptWorld;

    let mut scene = real_h_house();
    crate::logic::squad::roster::with(|roster| {
        roster.allow("bartolomiu");
        roster.allow("player");
    });
    assert!(scene.squad_add("bartolomiu"), "Бартоломью стоит на h_house");
    // Вступление само рассылает `0x2F`: снимок обнуляется, чтобы мерить только уход.
    scene.bus.teammate_broadcast.clear();
    assert!(scene.squad_remove("bartolomiu"), "скриптовый уход");
    assert!(
        scene.debug_teammate_broadcast().is_empty(),
        "скриптовое увольнение разослало реплики ухода"
    );
    assert!(scene.squad_add("bartolomiu"), "вернулся в отряд");
    scene.bus.teammate_broadcast.clear();
    assert!(scene.squad_leave("bartolomiu", true), "кнопка «выгнать»");
    assert!(
        !scene.debug_teammate_broadcast().is_empty(),
        "кнопка не разослала реплику `leave` оставшимся"
    );
    crate::logic::squad::roster::reset();
}

/// Уволенного кнопкой можно взять обратно: ростер кнопка не трогает, поэтому разговор (`sub_5D04B0` → `sub_5C6BF0`) предлагает вступить; после скриптового `remove_hero` (ростер погашен — сюжетный уход Мору) предложения нет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hero_dismissed_by_the_button_can_be_taken_back_after_talking() {
    use crate::logic::pol::world::ScriptWorld;

    let mut scene = real_h_house();
    crate::logic::squad::roster::with(|roster| {
        roster.allow("bartolomiu");
        roster.allow("player");
    });
    assert!(scene.squad_add("bartolomiu"));
    assert!(scene.squad_leave("bartolomiu", true), "кнопка «выгнать»");
    assert!(
        scene.rejoin_offer("bartolomiu"),
        "разговор не предложил вступить"
    );
    scene
        .questions
        .recruit
        .as_mut()
        .expect("окно вопроса")
        .answer = Some(true);
    scene.settle_rejoin_offer();
    let index = scene.body_by_sys_name("bartolomiu").expect("тело");
    assert_eq!(
        scene.try_body(index).expect("тело").team,
        squad::PLAYER_TEAM
    );
    // Вернувшийся по разговору считается в `hero(X)` сразу, а не со следующего входа на карту.
    assert_eq!(
        crate::logic::pol::runtime::peek(|campaign| campaign.registry().is_hero("bartolomiu")),
        Some(true),
        "повторное вступление не подняло hero(bartolomiu)"
    );

    scene.roster_set("bartolomiu", false);
    assert!(scene.squad_remove("bartolomiu"), "скриптовый уход");
    assert!(
        !scene.rejoin_offer("bartolomiu"),
        "после remove_hero предлагать нельзя"
    );
    crate::logic::squad::roster::reset();
}

/// «Снял выделение по `Esc` — серые гексы продолжают рисоваться, хотя идти некем», закрыто с обеих сторон; обе половины событиями, приказ кликом: (1) выделение снято, боец ИДЁТ — маршрут остаётся: слой принадлежит активности, а не выделению (по снятию выделения гасятся только `front` `sub_52C620` и `land` `sub_52C600`, {ДИЗ}); (2) ходьба кончилась, выделения нет — слой пуст: его гасит завершение активности ({ДИЗ} dtor `0x5C0271` / слот 1 `0x5C0379`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_walk_outlives_the_selection_and_the_layer_goes_dark_when_the_walk_does() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let mut ctx = crate::testkit::ctx();
    scene.debug_pin_combat_mode(Some(false));
    let ((x, y), _) = h_house_hex_points(&mut scene, &mut ctx)[0];

    move_mouse(&mut scene, &mut ctx, x, y);
    scene.on_event(mouse_event(true), &mut ctx);
    move_mouse(&mut scene, &mut ctx, x + 1, y + 1);
    scene.on_event(mouse_event(false), &mut ctx);
    assert!(scene.is_moving(), "the click must have ordered a walk");
    let lit = scene.grid_overlay_layers().path;
    assert!(!lit.is_empty());

    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(scene.world.selected.is_none(), "`Esc` drops the selection");
    assert_eq!(
        scene.grid_overlay_layers().path,
        lit,
        "the route belongs to the ACTIVITY: dropping the selection must not touch it"
    );

    let tick = Duration::from_secs_f32(1.0 / 30.0);
    let mut ticks = 0usize;
    while scene.is_moving() && ticks < 100_000 {
        scene.debug_advance_movement(tick);
        ticks += 1;
    }
    assert!(!scene.is_moving(), "the walk must finish");
    move_mouse(&mut scene, &mut ctx, x, y);
    assert!(
        scene.grid_overlay_layers().path.is_empty(),
        "nobody selected, nobody walking -- and after {ticks} ticks the grey hexes are gone"
    );
}

/// Пока наблюдаемое тело ХОДИТ, камера не поворачивается к нему один раз и стоит, а повторяет `LookAt` каждые 0.2 с (`AIUtilsDetail::EntityTake::Update`, `sub_52AA30`), и точка прицела едет с телом. Снимок этого не покажет (нужны движущийся объект и время): тест гоняет покадровый вызов (`GpuScene::tick`) и читает полёт камеры ([`Camera::flight_destination`]), из него точно восстанавливается прицельная точка (`destination = point − dir * 11`, `sub_494300`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_camera_take_rides_a_walking_body_instead_of_looking_at_it_once() {
    let mut scene = real_h_house();
    let Some(index) = start_a_long_watched_walk(&mut scene) else {
        panic!("h_house offered no walkable body/route");
    };
    assert!(
        scene.rig.takes.iter().any(|take| take.target() == index),
        "`sub_52AB50` must have built an EntityTake for the watched walk"
    );

    let mut aims: Vec<(f32, glam::Vec3, glam::Vec3)> = Vec::new();
    let mut previous_arm = scene.rig.takes.first().copied().map(EntityTake::next_at);
    // Две секунды кадрами по 16 мс. Полсекунды дали бы два повтора, но ходьба открывается поворотом НА МЕСТЕ (`movement::step_turn`), а тело, ещё не сдвинувшееся, ничего не доказывает про слежение — окно должно пережить поворот.
    for _ in 0..125 {
        let mut ctx = crate::testkit::ctx();
        scene.tick(Duration::from_millis(16), &mut ctx);
        if !scene.is_moving() {
            break;
        }
        let armed = scene.rig.takes.first().copied().map(EntityTake::next_at);
        if armed != previous_arm {
            previous_arm = armed;
            let body = scene
                .movement
                .active
                .first()
                .expect("still walking")
                .body
                .position();
            let destination = scene
                .rig
                .camera
                .flight_destination()
                .expect("a re-issued LookAt is a flight")
                .position;
            aims.push((scene.world.clock_seconds, body, destination));
        }
    }

    assert!(
        aims.len() > 1,
        "the camera issued {} LookAt(s) during the walk -- a one-shot focus, not a follow",
        aims.len()
    );
    let (first_at, first_body, first_destination) = aims[0];
    let (last_at, last_body, last_destination) = *aims.last().unwrap();
    // Печатается замер: отчёт «камера следует» должен уметь назвать число `LookAt`, время и пройденный путь.
    eprintln!(
        "kdrport камера: {} наведений за {:.2} с, тело прошло {:.2} ед., точка наведения уехала \
             на {:.2} ед.",
        aims.len(),
        last_at - first_at,
        last_body.distance(first_body),
        last_destination.distance(first_destination),
    );
    // По одному на период, не на кадр.
    let periods = ((last_at - first_at) / EntityTake::PERIOD_SECONDS).round() as usize;
    assert!(
        aims.len() <= periods + 2,
        "{} LookAts in {:.2} s is faster than one per {} s",
        aims.len(),
        last_at - first_at,
        EntityTake::PERIOD_SECONDS
    );
    // Тело сдвинулось между двумя наведениями, и наведение следовало за ним.
    assert!(
        last_body.distance(first_body) > 0.1,
        "the body did not move between re-issues; this proves nothing"
    );
    assert!(
        last_destination.distance(first_destination) > 0.0,
        "the camera was re-aimed at the same place twice"
    );
    // Точка прицела — позиция тела плюс ОДИН МЕТР по z (`sub_530660`), восстановленная из полёта: глаз паркуется на `FOCUS_DISTANCE` от неё.
    for (at, body, destination) in &aims {
        let aimed = glam::Vec3::from_array(EntityTake::focus_point(body.to_array()));
        assert!(
            (destination.distance(aimed) - Camera::FOCUS_DISTANCE).abs() < 0.2,
            "t={at}: the camera was not aimed at {aimed:?} (body {body:?} + 1 m of z)"
        );
    }
}

/// Шов ИИ: `AiWorld::fire` с гранатой в руках задаёт вопрос `sub_5B5E50` и отказывается от броска, накрывшего бы своих или мирных; бросает, когда вопрос пройден.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_ai_throw_gate_refuses_the_throw_the_blast_would_catch() {
    let mut scene = real_h_house();
    let target = scene
        .world
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игроком стоит боец");
    // Метатель — ДРУГОЙ человек и достаточно сильный, чтобы дальность броска (сила / 3.3) накрыла 5.0 юнитов: при силе 10 дальность 3.03, и бросок отменился бы по дальности, а не по безопасности.
    let thrower = scene
        .bodies()
        .find(|(number, placement)| {
            *number != target
                && placement.role.is_some()
                && placement.strength.is_some_and(|strength| strength >= 17)
        })
        .map(|(number, _)| number)
        .expect("на h_house стоит сильный боец кроме игрока");
    scene.body_mut(thrower).subteam = "police".to_owned();
    let kind = scene
        .level
        .item_tables
        .kind_of("handy_grenade")
        .expect("handy_grenade есть в grenades.txt");
    let grenade = carried::Carried::from_kind("handy_grenade", kind, &scene.level.item_tables)
        .expect("handy_grenade разворачивается в предмет");
    let slot = scene
        .body_mut(thrower)
        .inventory
        .insert(crate::logic::death::Group::Backpack, grenade)
        .expect("рюкзак принял гранату");
    // Активный предмет — курсор быстрого доступа при поднятом флаге (`active_item_slot_of`), а не только руки: у бойца в руках оружие.
    let body = scene.body_mut(thrower);
    body.fast_access = true;
    body.fast_access_slot = Some(slot);
    let bystander = scene
        .bodies()
        .find(|(number, _)| *number != thrower && *number != target)
        .map(|(number, _)| number)
        .expect("на h_house не два тела");
    scene
        .world
        .entities
        .set_team(bystander, registry::TEAM_CIVILIAN);
    clear_the_stage(&mut scene, &[thrower, target, bystander]);
    scene.body_mut(thrower).position = [80.0, 0.0, 0.0];
    // Цель — тело ИГРОКА (сторона 4, в обход дефекта не попадает) в 5.0 юнитах, в дальности броска. Радиус handy_grenade 4 × 1.2 = 4.8.
    scene.body_mut(target).position = [85.0, 0.0, 0.0];
    // Мирный в 0.5 от точки прицеливания: бросить НЕЛЬЗЯ, `fire` отказывает до всякой арифметики броска.
    scene.body_mut(bystander).position = [84.5, 0.0, 0.0];
    assert!(
        !scene.fire(thrower, target),
        "ИИ бросил гранату под мирного: шов sub_5B5E50 не сработал"
    );
    // Мирный отведён за радиус (6.0 >= 4.8): вопрос пройден, бросок СОСТОЯЛСЯ.
    scene.body_mut(bystander).position = [79.0, 0.0, 0.0];
    assert!(
        scene.fire(thrower, target),
        "ИИ не бросил гранату там, где вопрос безопасности пройден"
    );
    // Предмет снимается в кадре броска: доигрываем активность до детонации.
    scene.debug_finish_throw();
    assert!(
        GameScene::throw_item_slot_of(scene.body(thrower)).is_none(),
        "граната осталась в руках после состоявшегося броска"
    );
}

/// Упавшее с убитого можно поднять обратно, и это стоит ровно столько очков хода, сколько насчитал `sub_5275C0`. Тест ведёт живую сцену через настоящую смерть, ставит второе тело на тот же гекс и подбирает: проверяется ШОВ, а не формула (её держит `tests/oracle_m8_slots.rs`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn what_a_corpse_drops_can_be_picked_back_up_and_it_costs_move_points() {
    let mut scene = real_h_house();
    let victim = scene
        .bodies()
        .find(|(_, body)| {
            body.inventory
                .iter_group(crate::logic::death::Group::Everything)
                .count()
                > 0
        })
        .map(|(number, _)| number)
        .expect("h_house must place at least one body carrying something");
    let taker = scene
        .bodies()
        .find(|&(index, body)| {
            index != victim
                && !body.is_vehicle
                && body.current_mp.is_some()
                && body.health.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house must place a SECOND person with a move-point balance");
    assert_ne!(victim, taker, "подбирает ДРУГОЕ тело, а не труп");

    // Место падения снимается ДО смерти: после неё записи нет, спрашивать труп через общий список больше не у кого.
    let where_it_fell = scene.body(victim).position;

    scene.retire_dead_body(victim, false, None);
    let on_the_ground = scene.debug_world_drops().iter().count();
    assert!(on_the_ground > 0, "смерть обязана что-то уронить");

    // Подбирающий на том же гексе: слот `S_GROUND` оригинала показывает ровно то, что лежит под ногами.
    scene.body_mut(taker).position = where_it_fell;
    scene.debug_set_current_mp(taker, 200);
    let carried_before = scene
        .body(taker)
        .inventory
        .iter_group(crate::logic::death::Group::Everything)
        .count();

    let outcome = scene.debug_pick_up_from_ground(taker);
    let PickUp::Taken { cost, .. } = outcome else {
        panic!("предмет под ногами обязан подняться, а не дать {outcome:?}");
    };
    assert!(cost >= 1, "минимальная цена подъёма -- одно очко хода");
    assert_eq!(
        scene.body(taker).current_mp,
        Some(200 - cost),
        "цена списана ровно та, что вернул sub_5275C0"
    );
    assert_eq!(
        scene
            .body(taker)
            .inventory
            .iter_group(crate::logic::death::Group::Everything)
            .count(),
        carried_before + 1,
        "предмет перешёл В РЮКЗАК (sub_516F50), а не растворился"
    );
    assert_eq!(
        scene.debug_world_drops().iter().count(),
        on_the_ground - 1,
        "с земли исчезла ровно одна запись"
    );

    // Тело в стороне не поднимает ничего — это не «отказ», а «нечего». Полка пола — радиус 2.0 от центра гекса, не «свой гекс»; на h_house первое тело не на гексе дропа стоит ЗА этим радиусом, поэтому ассерт остался.
    let far = scene
        .bodies()
        .find(|(_, body)| {
            crate::logic::hex::world_to_hex_coords(body.position[0], body.position[1])
                != crate::logic::hex::world_to_hex_coords(where_it_fell[0], where_it_fell[1])
        })
        .map(|(number, _)| number)
        .expect("на карте есть тело в стороне");
    assert_eq!(scene.debug_pick_up_from_ground(far), PickUp::Nothing);
}

/// Отказ приходит СВОИМ кодом и СВОИМ ключом `str_res`, а не «просто не получилось» — ради этого `sub_527F80` и возвращает восемь разных чисел. Гейт очков хода бьёт только в бою (`sub_5C3800`), поэтому боевой режим взводится явно (иначе тест доказывал бы обратное написанному в `can_take`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_body_without_move_points_refuses_the_pickup_with_the_originals_reason() {
    let mut scene = real_h_house();
    let victim = scene
        .bodies()
        .find(|(_, body)| {
            body.inventory
                .iter_group(crate::logic::death::Group::Everything)
                .count()
                > 0
        })
        .map(|(number, _)| number)
        .expect("h_house must place at least one body carrying something");
    let taker = scene
        .bodies()
        .find(|&(index, body)| {
            index != victim
                && !body.is_vehicle
                && body.current_mp.is_some()
                && body.health.is_some()
        })
        .map(|(number, _)| number)
        .expect("h_house must place a SECOND person with a move-point balance");
    // Место падения снимается ДО смерти — записи после неё нет.
    let where_it_fell = scene.body(victim).position;
    scene.retire_dead_body(victim, false, None);
    scene.body_mut(taker).position = where_it_fell;
    scene.debug_set_current_mp(taker, 0);

    scene.world.combat.current = false;
    assert!(
        matches!(scene.debug_pick_up_from_ground(taker), PickUp::Taken { .. }),
        "вне боя баланс не смотрят вовсе -- это ветка sub_5C3800, а не поблажка порта"
    );

    scene.debug_set_current_mp(taker, 0);
    scene.world.combat.current = true;
    let outcome = scene.debug_pick_up_from_ground(taker);
    assert_eq!(
        outcome,
        PickUp::Refused {
            refusal: crate::logic::slots::Refusal::NoMovePoints,
            key: "aui_no_movepnts",
        },
        "в бою -- отказ кодом 6 и ключом оригинала"
    );
    // Хвост `sub_5B27D0`: причина отказа — текстом `str_res` в ленту, не только звуком.
    let text = scene.level.strings.get("aui_no_movepnts").to_owned();
    assert!(!text.is_empty(), "СТЕНД: в str_res есть aui_no_movepnts");
    assert_eq!(
        scene.debug_messages().last(),
        Some(&text),
        "отказ виден игроку в ленте"
    );
}

/// Режим огня: клавиша листает все три, пропускает очередь, которой у оружия нет, а выстрел ОПЛАЧИВАЕТСЯ в том режиме, на котором оказалось тело. Ожидаемые цены берутся из [`crate::logic::shot::mp_cost`] по `mp_to_shot` оружия — источник, отличный от пути списания сцены, — и сверяются точными числами, чтобы проводка, продолжающая слать `FireMode::Aimed` в резолвер, упала на втором выстреле, а не на поле.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_fire_mode_key_cycles_and_the_shot_is_priced_in_the_chosen_mode() {
    let mut scene = real_h_house();
    // Перебор идёт по НОМЕРАМ тел, а не по длине списка с дырами.
    let numbers: Vec<usize> = scene.body_numbers().collect();
    let mut pair = None;
    'search: for shooter in numbers.iter().copied() {
        for target in numbers.iter().copied() {
            if shooter == target
                || scene
                    .try_body(target)
                    .is_none_or(|placement| placement.health.is_none())
            {
                continue;
            }
            let full = scene.body(target).health;
            scene.body_mut(shooter).current_mp = Some(5000);
            let fired = scene.fire_between(shooter, target);
            scene.body_mut(target).health = full;
            if fired {
                pair = Some((shooter, target));
                break 'search;
            }
        }
    }
    let (shooter, target) = pair.expect("h_house must offer at least one resolvable shot");
    // Цикл поиска выше стрелял по-настоящему, а выстрел — активность, ещё играющая к выходу из цикла. Оригинал не читает ввод игрока, пока активность летит (`sub_569F30`, `0x56A0FC cmp [edi+0x10], 0; je` — ветка к `UsualInputManager` нулевая), поэтому `toggle_selected_fire_mode` ниже отказал бы. Остаток активности сбрасывается: тест про ЦЕНУ режима, а не про гейт ввода (его покрывает `a_second_order_mid_walk_is_ignored`).
    scene.inflight.shot = None;
    let (weapon, _ammo) = GameScene::body_weapon(scene.body(shooter), &scene.level.item_tables)
        .expect("a body that fired holds a weapon");
    let aimed = shot::mp_cost(
        weapon,
        accuracy::FireMode::Aimed,
        &scene.level.unit_inv_extra(),
    );
    let snapshot = shot::mp_cost(
        weapon,
        accuracy::FireMode::Snapshot,
        &scene.level.unit_inv_extra(),
    );
    let burst = shot::burst_available(weapon);
    assert_ne!(
        aimed, snapshot,
        "the two prices must differ, or this test cannot tell the modes apart"
    );

    scene.world.selected = Some(shooter);
    assert_eq!(
        scene.body(shooter).fire_mode,
        accuracy::FireMode::Aimed,
        "every body starts aimed"
    );
    assert_eq!(
        scene.toggle_selected_fire_mode(),
        Some((shooter, accuracy::FireMode::Snapshot))
    );
    let after_snapshot = if burst {
        Some((shooter, accuracy::FireMode::Autoshot))
    } else {
        Some((shooter, accuracy::FireMode::Aimed))
    };
    assert_eq!(
        scene.toggle_selected_fire_mode(),
        after_snapshot,
        "a weapon whose `qty_in_auto_shot <= 1` has no burst and must be skipped, not offered"
    );
    // Как бы ни был длинен цикл, он возвращается к aimed.
    for _ in 0..3 {
        if scene.body(shooter).fire_mode == accuracy::FireMode::Aimed {
            break;
        }
        scene.toggle_selected_fire_mode();
    }
    assert_eq!(scene.body(shooter).fire_mode, accuracy::FireMode::Aimed);

    // Цена следует за полем.
    let mut price_of = |mode: accuracy::FireMode| {
        scene.body_mut(shooter).fire_mode = mode;
        scene.body_mut(shooter).current_mp = Some(5000);
        let full = scene.body(target).health;
        let (slot, _) =
            carried::armed_slot(&scene.body(shooter).inventory, &scene.level.item_tables)
                .unwrap_or((3, None));
        carried::set_rounds(&mut scene.body_mut(shooter).inventory, slot, 100);
        assert!(scene.fire_between(shooter, target));
        scene.body_mut(target).health = full;
        5000 - scene.body(shooter).current_mp.expect("a person has a pool")
    };
    assert_eq!(price_of(accuracy::FireMode::Aimed), aimed);
    assert_eq!(price_of(accuracy::FireMode::Snapshot), snapshot);
}

/// «Активна не аптечка, хотя лежит в рюкзаке → лечебный курсор отказывает»: `sub_516A10(info, 32)` — активный предмет; при опущенном флаге быстрого доступа это руки. Аптечка в рюкзаке при постороннем предмете в руках даёт [`TreatmentVerdict::NoMedikit`], та же аптечка в руках — [`TreatmentVerdict::Dose`].
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn treatment_refuses_a_backpack_kit_while_hands_hold_something_else() {
    let mut scene = real_level(CIVIL_LEVEL);
    let body = scene
        .body_numbers()
        .next()
        .expect("CIVIL_LEVEL carries bodies");

    // Полностью опустошить инвентарь подопытного.
    let slots: Vec<usize> = scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Everything)
        .map(|(slot, _)| slot)
        .collect();
    for slot in slots {
        scene.body_mut(body).inventory.take(slot);
    }

    // В руке оружие, аптечка за спиной: лечить нечем, хотя аптечка НА ТЕЛЕ.
    scene
        .body_mut(body)
        .inventory
        .insert(
            crate::logic::death::Group::Hands,
            carried::Carried::Weapon {
                weapon: "knife".to_owned(),
                ammo: None,
                rounds: None,
            },
        )
        .expect("hands take the weapon");
    let hands_slot = scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Hands)
        .map(|(slot, _)| slot)
        .next()
        .expect("the weapon is in the hands");
    scene
        .body_mut(body)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Medikit {
                equipment: "standart_medikit".to_owned(),
                charge: Some(24),
            },
        )
        .expect("the backpack grows rather than filling up");
    let back = scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Backpack)
        .map(|(slot, _)| slot)
        .next()
        .expect("the kit is in the backpack");
    assert!(
        carried::medikit_slot(&scene.body(body).inventory).is_some(),
        "precondition: аптечка на теле — прежний всёинвентарный скан её бы нашёл"
    );
    assert!(
        matches!(scene.treatment_verdict(body), TreatmentVerdict::NoMedikit),
        "аптечка в рюкзаке не активный предмет: курсор отказывает"
    );

    // Руки освобождены, та же аптечка переложена в них: лечение доступно.
    scene.body_mut(body).inventory.take(hands_slot);
    scene.body_mut(body).inventory.take(back);
    scene
        .body_mut(body)
        .inventory
        .insert(
            crate::logic::death::Group::Hands,
            carried::Carried::Medikit {
                equipment: "standart_medikit".to_owned(),
                charge: Some(24),
            },
        )
        .expect("hands take the kit");
    assert!(
        matches!(scene.treatment_verdict(body), TreatmentVerdict::Dose { .. }),
        "аптечка в руках — активный предмет: курсор лечит"
    );
}

/// {ДИЗ sub_44E1C0} скорость ходьбы мерится у клипа, который тело играет, а не раз при загрузке: смена класса оружия в руках (клипы нового класса) перемеривает все четыре скорости, иначе тело едет со скоростью прежних ног — скольжение.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_class_change_remeasures_the_walking_speeds_of_the_new_clips() {
    let mut scene = real_level("prison");
    let (body, loaded) = scene
        .body_numbers()
        .find_map(|index| {
            let placement = scene.body(index);
            let class = placement.weapon_class?;
            let speed = placement.walk_speed?;
            Some((index, (class, speed, placement.run_speed)))
        })
        .expect("prison has an armed body with a measured walk speed");
    let (class, walk, run) = loaded;
    // Подмена: тело «помнит» чужой класс и чужие скорости, а предмет в руках — тот, с которым загрузилось.
    let other = if class == crate::model::species::WeaponClass::Freehands {
        crate::model::species::WeaponClass::Pistol
    } else {
        crate::model::species::WeaponClass::Freehands
    };
    {
        let placement = scene.body_mut(body);
        placement.weapon_class = Some(other);
        placement.walk_speed = Some(999.0);
        placement.run_speed = Some(999.0);
    }
    let _ = scene.take_held_kind_changes();
    let placement = scene.body(body);
    assert_eq!(placement.weapon_class, Some(class), "the class is re-read");
    assert_eq!(
        placement.walk_speed,
        Some(walk),
        "the walk speed follows the clips of the new class, not the old measurement"
    );
    assert_eq!(placement.run_speed, run, "and so does the run speed");
}

/// `sub_514BA0` — колонка `can_use_scuba` строки `people.txt` тела. Окно инвентаря подставляло всем `false`, и скафандр («Марк XXV „Мягкий“ мод. А» ВЗ) отказывал Кэти с `can_use_scuba = yes`: «Этот персонаж не может одеть этот тип брони».
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn can_use_scuba_follows_the_people_row_of_the_body() {
    let scene = real_h_house();
    let people = crate::logic::people::PeopleTables::load(&scene.level.assets).expect("people.txt");
    let (mut yes, mut no) = (0, 0);
    for number in scene.body_numbers().collect::<Vec<_>>() {
        let sys_name = scene.body(number).sys_name.clone();
        let expected = people
            .people
            .get(&sys_name)
            .is_some_and(|person| person.can_use_scuba);
        assert_eq!(scene.can_use_scuba_of(number), expected, "{sys_name}");
        if expected {
            yes += 1;
        } else {
            no += 1;
        }
    }
    assert!(
        yes > 0 && no > 0,
        "СТЕНД: на h_house есть оба вида тел ({yes}/{no})"
    );
}
