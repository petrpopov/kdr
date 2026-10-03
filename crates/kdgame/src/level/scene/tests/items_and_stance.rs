//! Тесты сцены: предметы в руках, стойки, лечение.

use super::*;

/// W1 ≙ `sub_514190` `[0x5141EA]`: подъём уровня опытом играет cue 25 (`levelup` →
/// `interface/levelup`); опыт БЕЗ смены уровня — молчание (give ответил `None`).
#[test]
fn a_levelup_sounds_levelup_and_a_flat_give_stays_silent() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

/// (замер владельца 2026-09-07: «Джоб бегает с дробовиком как с пистолетом
/// в одной руке»): колонка матрицы видов приезжающего бойца читается с ТОГО ЖЕ ответа
/// `sub_516A10` (`sub_548020` кормит ею и класс, и модель — [ДИЗ 0x548098..0x548105]), что и
/// проп в руке, — а не из колонок таблицы расстановки, которых у вступившего в отряд бойца
/// нет (`squad_add` приезжает без `items`, известная запись `KNOWN_DIVERGENCES`), а запись
/// (R8) везёт живой инвентарь.
///
/// [ДАН] `china_town.txt`, строка `job`: `hands = -`, `backpack = brooklin_normal`;
/// `weapons.txt`, строка `brooklin`: `hold_type = rifle`. Лог владельца (`td.log`, финальная
/// freezone): `classes[… Rifle=1]` — Джоб считался в `Freehands` при живом стволе в
/// инвентаре, то есть в одной руке.
///
/// ⛔ **Мутация:** вернуть класс из `placed.items` (`hold::held_item` в цикле загрузки) —
/// у Джоба они пусты, и первая половина краснеет (`Freehands`); разрешить класс, оставив
/// проп кадровому диффу без общего источника, — краснеет вторая.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_recruited_fighter_arrives_playing_his_own_weapons_column() {
    let Some(mut china) = real_level("china_town") else {
        return;
    };
    crate::logic::squad::roster::reset();
    crate::logic::squad::roster::with(|roster| {
        assert!(roster.allow("job"), "job is admitted by the roster");
    });
    let Some(job) = china.body_by_sys_name("job") else {
        panic!("china_town seats job at phase 0");
    };
    assert!(china.squad_add("job"), "job joins through the roster gate");
    // Владелец перекладывает ствол Джобу в руки через экран инвентаря; проверке важен
    // ЖИВОЙ инвентарь, а не путь клика, поэтому ствол кладётся тем же приёмом, что и
    // добыча в соседней проверке переезда.
    let brooklin = crate::logic::carried::Carried::from_kind(
        "brooklin",
        crate::logic::items::ItemKind::Weapon,
        &china.item_tables,
    )
    .expect("brooklin is a weapon");
    china
        .body_mut(job)
        .inventory
        .insert(crate::logic::death::Group::Hands, brooklin)
        .expect("руки пусты, место есть");
    assert!(
        GameScene::body_weapon(china.body(job), &china.item_tables).is_some(),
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

/// Весь путь игрока до смены карты, СОБЫТИЯМИ: боец уже на стыке, `Enter` поднимает вопрос —
/// а подтверждение делается внутренним вызовом [`Self::arrive_through_exit`], ТОЙ ЖЕ
/// функции, которую жмёт «да» (`go_through_exit` — только обёртка над ней).
///
/// ⛔ **`R8`: клик по «да» здесь БОЛЬШЕ НЕ ДЕЛАЕТСЯ, и это не отступление.** Клик строит
/// прибытие прямо в `SceneCmd::Switch`, а тот снаружи непрозрачен — раньше тест выбрасывал
/// построенную сцену и звал `arrive_through_exit` ещё раз, и при пересоздающихся реестрах
/// двойная постройка была безразлична. С `R8` реестр переезжает по цепочке, и вторая постройка
/// означала бы второй переход с ЗАСТЫВШИМ составом отряда (позы снимаются с тел, которых у
/// сдавшей сцену карты больше нет). Возвращается сцена от ЕДИНСТВЕННОЙ постройки.
fn cross_over_by_answering_yes(scene: &mut GameScene) -> GameScene {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::Enter, true), &mut ctx);
    assert_eq!(
        scene.exit_question.as_ref().map(|pending| pending.slot),
        Some(1),
        "the party stands on h_house's crossing point 1"
    );
    scene
        .arrive_through_exit(1, None)
        .expect("h_house's exit 1 leads to china_town, which ships a map")
}

/// ⛔ Сам дефект, стороной БЕГА: включил бег — перешёл — обязан бежать и на новой карте.
///
/// Мутанта не переживёт: сверяется ТОЧНОЕ значение `Gait::Run` (а не «не Walk»), обе оси сразу
/// (стойка обязана остаться `SimpleStand`, а не «тоже что-нибудь»), и цена гекса — та самая,
/// что `sub_583730` считает для бега. Без пересчёта цены поле бы восстановилось, а подсветка
/// дальности хода и списание очков на первом же ходу новой карты врали бы по шагу.
#[test]
fn a_running_squad_member_is_still_running_after_the_level_transition() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    if walk_the_party_onto_a_crossing(&mut scene).is_none() {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
    }
    let player = squad_body(&scene);
    assert!(scene.debug_select(player), "the squad body is selectable");
    // Бег включается ТЕМ ЖЕ входом, что у игрока (кнопка панели / `KeyB` -> `Switch2Run`).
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
    assert_eq!(arrived.level_name, "china_town");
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
    // Владелец жаловался на ТРИ перехода подряд, а не на один: следующий переезд снимает позу
    // с ЖИВЫХ тел прибывшей сцены, и она обязана быть уже бегущей. Без этой строки правка
    // могла бы работать ровно один раз (поза приехала, а уехать со второй карты не смогла).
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

/// ⛔ Тот же дефект, стороной ПРИСЕДА — у стойки судьба та же (`GraphHuman+48` сериализуется
/// тем же слотом 3, что и походка), и в отличие от походки она стоит **7 MP**
/// (`dword_703EA4`), так что потерянная стойка это ещё и потерянные очки хода.
///
/// Проверяется и РЕНДЕР: приехавший присевшим боец обязан быть собран блоком клипов `Sit`, а
/// не `SimpleStand`, иначе логика знает про присед, а на экране он стоит.
#[test]
fn a_crouching_squad_member_is_still_crouching_after_the_level_transition() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    if walk_the_party_onto_a_crossing(&mut scene).is_none() {
        eprintln!("skip: h_house offered no reachable crossing hex");
        return;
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
    assert_eq!(arrived.level_name, "china_town");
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

/// F5, requirement 5 ≙ `sub_516A10`: the flag picks the SOURCE of the active item, and both
/// sides are pinned to an exact slot number.
#[test]
fn the_active_item_comes_from_the_hands_or_from_the_quick_access_cursor() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);

    let any = carried::class::ANY;

    // Flag down: the HANDS slot, exactly. Not "the first occupied slot" -- slot 1 is occupied
    // and lower, and it is the head, so a getter reading group 8 here would answer `Some(1)`.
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

    // Flag up: whatever the cursor points at.
    scene.body_mut(body).fast_access = true;
    assert_eq!(scene.active_item_slot(body, any), Some(22));
    scene.body_mut(body).fast_access_slot = Some(24);
    assert_eq!(scene.active_item_slot(body, any), Some(24));

    // 2026-08-14 [ДИЗ `0x516A51 je 0x516A81`]: a cursor pointing at NOTHING falls back to
    // the hands -- a raised flag does not mean "the backpack only". Both spellings of
    // "nothing" take that branch: an emptied slot ([ВЫВОД ПОРТА]) and a cursor never stepped.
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

/// 2026-08-14 ≙ `0x516A94 call 0x4FB390` / `0x516A99 test [ebp+8], eax`: the MASK is the
/// second argument of `sub_516A10`, and a class that misses it answers `nullptr`.
///
/// Both sides of the same border, on the same body: the hands hold a weapon, the cursor is put
/// on a medikit, and each mask picks out exactly one of the two.
#[test]
fn the_active_item_is_filtered_by_the_class_mask() {
    use crate::logic::carried::class;
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);

    // Hands: a weapon. The weapon mask finds it; the medikit mask does not.
    assert_eq!(scene.active_item_slot(body, class::WEAPON), Some(3));
    assert_eq!(scene.active_item_slot(body, class::MEDIKIT), None);
    assert_eq!(scene.active_item_slot(body, class::ANY), Some(3));

    // Cursor on the medikit (slot 26): now it is the other way round.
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

    // The grenade is `4`, so it passes the throw mask `772` and misses the weapon mask.
    scene.body_mut(body).fast_access_slot = Some(24);
    assert_eq!(scene.active_item_slot(body, class::THROWN), Some(24));
    assert_eq!(scene.active_item_slot(body, class::GRENADE), Some(24));
    assert_eq!(scene.active_item_slot(body, class::WEAPON), None);
    // ...and the cartridges pass only the ammunition bit.
    scene.body_mut(body).fast_access_slot = Some(22);
    assert_eq!(scene.active_item_slot(body, class::AMMO), Some(22));
    assert_eq!(scene.active_item_slot(body, class::ANY), Some(22));
    assert_eq!(scene.active_item_slot(body, class::WEAPON), None);
    assert_eq!(scene.active_item_slot(body, class::THROWN), None);
}

/// **The owner's defect 2 of the round-3 live run, half A: «при выборе `B` рюкзака мы не
/// должны видеть предметы в руках (ствол), а должны перебирать предметы из основного рюкзака и
/// карманов».**
///
/// ≙ the FOURTH condition of the cursor step, disassembled at `0x583186`..`0x5831D5` (and the
/// identical one in the backward step at `0x583045`) — see [`GameScene::fast_access_ring`].
///
/// Two separate facts, because either alone would pass a wrong implementation:
///
/// 1. a full circle in BOTH directions never stops on slot `3`;
/// 2. the exclusion is of the ITEM IN THE HANDS, not of its TYPE — with the same gun in the
///    hands and in the pack, the one in the pack is still a stop. (The original compares the
///    instance id `item+4`; a port that compared `sys_name`s would fail here.)
#[test]
fn the_quick_access_ring_never_stops_on_the_item_in_the_hands() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = None;

    // 1. Two full laps each way. The gun in the hands is hand-holdable and inside group 8, so
    // nothing but the fourth condition can keep it out.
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

    // 2. The same weapon in both places: `du` in the hands (slot 3) and `du` in the pack.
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

/// **The owner's defect 2, half B: «при выборе рюкзака кнопкой `B` всё равно виден пистолет
/// в руках».**
///
/// ≙ `sub_57F180` taking a full cursor step inside the strategy CONSTRUCTOR
/// ([`GameScene::seat_fast_access_cursor`], [ВЫВ]): the moment `B` goes up the active item must
/// already be the first ring entry, with no `[`/`]` press in between.
#[test]
fn key_b_seats_the_cursor_on_the_first_item_outside_the_hands() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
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

    // [ВЫВОД ПОРТА] a cursor already seated survives a `B`/`B` round trip (the recon's
    // UNRESOLVED-5: nothing traced destroys the strategy at `inv+0x11C`).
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

/// ⛔ The branch the seating step must NOT have eaten: `0x516A4F test eax,eax / je 0x516A81` —
/// with no valid candidate anywhere the active item stays whatever is IN THE HANDS, flag up or
/// not. That one is disassembled, unlike the constructor step, so it wins where they disagree.
#[test]
fn key_b_with_nothing_to_cycle_leaves_the_gun_in_the_hands_active() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    // A gun in the hands and CARTRIDGES in the pack -- occupied, but `sub_52D0E0` refuses them,
    // so the ring is empty.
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

/// ⛔ **The round-3 rule, paid for by 1876 green tests that missed a dead interface: a click
/// test must MOVE THE MOUSE between the press and the release.**
///
/// HUD button `13` (`backpack`, [`crate::level::hud::BUTTONS`]) driven the way a hand drives
/// it — `CursorPosition` → press → `CursorPosition` one pixel over → release — and the flag has
/// to be up exactly ONCE afterwards, with the cursor seated.
#[test]
fn the_backpack_hud_button_seats_the_cursor_through_a_pixel_of_tremor() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.frame_size = (800, 600);
    scene.tactical_cursor = true;

    let (x, y) = {
        let hud = scene.hud.as_mut().expect("h_house reads GameScreen.txt");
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
    // The tremor: one physical pixel, button still down.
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

/// **The owner's defect 2, half C — the half you SEE: «модель пистолета остаётся нарисованной
/// на теле».**
///
/// ≙ `GraphHuman` slot 9 (`sub_548020`) reading `sub_516A10(inv, 0x305)` — the ACTIVE item —
/// and feeding its model to `Person::sub_449850` [ДИЗ, `recon-fastaccess-hands.md` §4]. Slot 3
/// is never read there.
///
/// Driven on the real `prison` roster, so the prop kinds are the ones the loader actually
/// resolved off shipped `.SKIN` files, not fixtures. (It used to be `h_house`'s `loris`, a body
/// on an empty-phase row that a level load never seats — see
/// [`the_loader_resolves_a_prop_skin_for_every_carried_hand_holdable_item`]'s own doc.)
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты prison), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_prop_in_the_hand_follows_the_active_item() {
    let Some(mut scene) = real_level("prison") else {
        return;
    };
    // Somebody carrying a prop-bearing item in the hands AND a different one elsewhere --
    // `prison`'s `police` rows hold a gun and pack a `shock_grenade`/`electric_grenade`.
    let (body, hands_kind, other_slot, other_kind) = scene
        .body_numbers()
        .find_map(|index| {
            let slots = prop_slots(&scene, index);
            let hands = slots.iter().find(|(slot, _)| *slot == 3).map(|(_, k)| *k)?;
            let (slot, kind) = slots.iter().find(|(slot, k)| *slot != 3 && *k != hands)?;
            Some((index, hands, *slot, *kind))
        })
        .expect("prison arms somebody with a gun in hand and another prop in the pack");

    // Nothing has moved yet, so the renderer must not be told anything at all -- the load-time
    // prop already IS what the active item resolves to, for every body on the map.
    assert_eq!(
        scene.take_held_kind_changes(),
        Vec::new(),
        "a still level must push no prop overrides"
    );
    assert_eq!(scene.active_prop_kind(body), Some(hands_kind));

    // Quick access up, cursor on the other item: the hand has to change what it draws.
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
    // A DIFF, not a per-frame pin: swapping a prop reallocates GPU buffers, so a still frame
    // must push nothing.
    assert!(
        scene.take_held_kind_changes().is_empty(),
        "the same state twice must not re-push"
    );

    // Flag back down: `0x516A81` makes the hands the active item again, and the gun comes back.
    scene.body_mut(body).fast_access = false;
    assert_eq!(
        scene.take_held_kind_changes(),
        vec![(body, Some(hands_kind))]
    );

    // An item with no `hold_model` at all (a medikit on the shipped rows) empties the hand,
    // which is `sub_548020`'s own no-active-item arm -- only asserted where such a slot exists.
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

/// **Замер владельца 2026-08-20: «оружие не рисуется в руке после того, как предмет
/// переложили» (у Джоба дробовик; у хакера работает, потому что оружие лежало в руке с
/// загрузки).**
///
/// Ведётся НАСТОЯЩИМ путём экрана — [`GameScene::click_inventory_slot`], «клик взял, клик
/// положил» (`sub_5B0FB0` / `sub_5B1530`), по настоящим координатам раскладки. Формула
/// [`GameScene::active_prop_kind`] проверялась и раньше, а вот путь до неё — нет: карта
/// «слот → вид» строилась один раз на загрузке, и переложенный предмет из неё выпадал.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты prison), выведен из дефолтных прогонов; запускать явно --ignored"]
fn an_item_clicked_into_the_hands_is_the_one_the_hand_draws() {
    let Some(mut scene) = real_level("prison") else {
        return;
    };
    let (body, hands_kind, other_slot, other_kind) = scene
        .body_numbers()
        .find_map(|index| {
            let slots = prop_slots(&scene, index);
            let hands = slots.iter().find(|(slot, _)| *slot == 3).map(|(_, k)| *k)?;
            let (slot, kind) = slots.iter().find(|(slot, k)| *slot != 3 && *k != hands)?;
            Some((index, hands, *slot, *kind))
        })
        .expect("prison arms somebody with a gun in hand and another prop in the pack");

    scene.selected = Some(body);
    scene.ensure_inventory_slot_table();
    // Центр прямоугольника предмета — то же место, куда попал бы указатель владельца.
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
        scene.held_item.is_some(),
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

/// The load half of the same fix: the prop `.SKIN` is resolved for EVERY hand-holdable slot a
/// body carries, not for its `hands` cell alone — without that map there is nothing for
/// [`GameScene::active_prop_kind`] to answer with.
///
/// Measured on the shipped roster rather than asserted in the abstract: the level has to have
/// at least one body with more than one prop slot, or the test above is testing a shape the
/// data never produces.
///
/// `prison`, not `h_house`: at phase 0 the latter arms only `player` and five `controller`s,
/// each holding one gun plus a medikit (whose `.SKIN` is not an SKN2 file, so it resolves no
/// prop at all) — the two-prop bodies there, `loris` and the `specops` rows, sit on empty-phase
/// rows that only `spawnz` may place (`load_population`'s own doc). `prison` seats seven police
/// bodies at phase 0 carrying a gun in the hands AND grenades in a knee slot.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты prison), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_loader_resolves_a_prop_skin_for_every_carried_hand_holdable_item() {
    let Some(scene) = real_level("prison") else {
        return;
    };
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
    // The load-time prop and the active item agree body for body: nothing here changes what
    // an untouched level draws.
    for (index, placement) in scene.bodies() {
        assert_eq!(
            placement.drawn_prop_kind,
            scene.active_prop_kind(index),
            "body #{index} ({}) would have its prop swapped on the very first frame",
            placement.sys_name
        );
    }
}

/// The throwing mask is `772 = 4|256|512`, **not «grenades»**: `ThingThrowManager`
/// (`sub_5AE600`) and the second step of `AttackCursorMgr` (`sub_571250`) ask for the same
/// three bits, and the recon could not split them
/// (`docs/audit/recon-active-item-consumers.md`, `UNRESOLVED-4`).
///
/// Пинится именно источник предмета, а не арифметика броска: у порта она есть только для
/// гранаты (`grenades.txt`), и камера со щитом упираются в неё уже ПОСЛЕ того, как маска их
/// пропустила.
#[test]
fn the_throwing_mask_takes_a_camera_and_a_shield_too() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

    // The camera is the half of the mask `carried::grenade_slot` never had -- a fix that
    // renamed the old hands sweep instead of translating the source would answer `None` here.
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

/// **`R4a2`: поза уезжает с бойцом ПО НОМЕРУ его тела, а не по месту в списке.**
///
/// `[ДИЗ 0x516EB7..0x516ECC]` номер — первый свободный слот, и обход реестра идёт по
/// возрастанию номера; а список [`Squad::members`] порт держит в порядке ВСТУПЛЕНИЯ. Два
/// порядка расходятся, как только кто-то ушёл и вернулся, — и `remove_hero` в шипнутой кампании
/// встречается 35 раз.
///
/// ⛔ **КРАСНЕЕТ на сшивке по порядку.** Здесь после трёх настоящих глаголов
/// (`sub_5C62E0` / `sub_5C71A0` / `sub_5C62E0`) отряд стоит как `[bartolomiu #4, player #3]`,
/// а обход выдаёт тела в порядке `#3, #4`: `zip` вручил бы позу игрока Бартоломью.
#[test]
fn the_carried_squad_takes_each_members_pose_from_its_own_body() {
    use crate::logic::pol::world::ScriptWorld;

    let Some(mut scene) = real_h_house() else {
        return;
    };
    // ≙ `PoL::HeroAct` `0x5D11E0`: пускает в отряд только тех, кого объявили допущенными.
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
    // Без этого проверка была бы вакуумной: сшивка по порядку совпадает с правильной, пока
    // номера идут по возрастанию вместе со списком бойцов.
    assert!(
        first > second,
        "порядок бойцов и порядок номеров совпали ({first}, {second}) -- тест перестал              отличать сшивку по номеру от сшивки по порядку"
    );

    // Позы ставятся тем же входом, что у игрока (кнопка панели -> `Switch2Run`,
    // `sub_545F70` / `sub_449800`), и РАЗНЫЕ, иначе перепутать их было бы нечем.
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

/// ⛔ **Косяк 3.3 живого прогона 2026-08-15, закрытый с обеих сторон**
/// (`docs/bugs/2026-08-15-live-run-round7.md`): «снял выделение по `Esc` — серые гексы
/// продолжают рисоваться, хотя идти уже некем».
///
/// Обе половины гоняются событиями, приказ отдаётся кликом:
///
/// 1. **выделение снято, боец ИДЁТ — маршрут остаётся.** Это не поблажка, а оригинал: слой
///    принадлежит активности, а не выделению ([ДИЗ] `docs/audit/recon-path-preview.md` §3 —
///    по снятию выделения гасятся `front` (`sub_52C620`) и `land` (`sub_52C600`), и только
///    они);
/// 2. **ходьба кончилась, выделения нет — слой пуст.** Гасит его завершение активности
///    ([ДИЗ] dtor `0x5C0271` / слот 1 `0x5C0379`), и «идти уже некем» больше не рисует ничего.
#[test]
fn a_walk_outlives_the_selection_and_the_layer_goes_dark_when_the_walk_does() {
    let Some(mut scene) = h_house_with_a_mouse() else {
        return;
    };
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.debug_pin_combat_mode(Some(false));
    let ((x, y), _) = H_HOUSE_HEX_POINTS[0];

    move_mouse(&mut scene, &mut ctx, x, y);
    scene.on_event(mouse_event(true), &mut ctx);
    move_mouse(&mut scene, &mut ctx, x + 1, y + 1);
    scene.on_event(mouse_event(false), &mut ctx);
    assert!(scene.is_moving(), "the click must have ordered a walk");
    let lit = scene.grid_overlay_layers().path;
    assert!(!lit.is_empty());

    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(scene.selected.is_none(), "`Esc` drops the selection");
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

/// M12 (P1-17), part C: the three `CivilianNode` seams `8708e88` left on their defaults.
///
/// `AiWorld::civilian_set_gait`, `civilian_has_weapon` and `civilian_reload` were defined,
/// called by the node every frame and NOT overridden here, so in a running level a shot
/// civilian neither ran nor reloaded. The fourth change is what makes the third reachable:
/// `civilian_loaded_weapon` used to answer the same question as `civilian_has_weapon`, so the
/// node's "armed but empty -> reload" arm could not be entered by any body at all.
///
/// Asserted through the trait, not through the inherent methods, because the defect was that
/// the TRAIT impl was missing while the inherent methods were all there.
#[test]
fn a_civilian_with_an_empty_magazine_reloads_and_can_be_told_to_run() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let armed = scene
        .bodies()
        .find(|(_, placement)| {
            !placement.is_vehicle
                && carried::armed_slot(&placement.inventory, &scene.item_tables)
                    .is_some_and(|(_slot, rounds)| rounds.is_some_and(|rounds| rounds > 0))
        })
        .map(|(number, _)| number)
        .expect("h_house places bodies with loaded weapons");

    assert!(AiWorld::civilian_has_weapon(&scene, armed));
    assert!(AiWorld::civilian_loaded_weapon(&scene, armed));

    // Empty the magazine: the two questions must now DIFFER, which is the whole point.
    let slot = carried::armed_slot(&scene.body(armed).inventory, &scene.item_tables)
        .expect("just checked")
        .0;
    // ⚠️ **Доказано данными: NO shipped `h_house` body carries a spare box of its own
    // caliber**, so the reload half has to be given one -- otherwise `sub_566AD0` refuses and
    // the seam would be exercised only through its "no". Measured, not assumed: the search
    // above was first written to require one and found nothing on the whole level.
    let ammo_name = match scene.body(armed).inventory.slot(slot) {
        Some(carried::Carried::Weapon {
            ammo: Some(name), ..
        }) => name.clone(),
        _ => panic!("an armed body's hand slot holds a loaded weapon"),
    };
    scene
        .body_mut(armed)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            carried::Carried::Ammo {
                ammo: ammo_name,
                count: Some(30),
            },
        )
        .expect("the backpack grows rather than filling up");
    assert!(carried::set_rounds(
        &mut scene.body_mut(armed).inventory,
        slot,
        0
    ));
    assert!(AiWorld::civilian_has_weapon(&scene, armed));
    assert!(
        !AiWorld::civilian_loaded_weapon(&scene, armed),
        "an empty magazine must read as UNLOADED, or the reload arm is unreachable"
    );

    // ...and the reload seam really reloads, through `GameScene::reload_body`.
    assert!(AiWorld::civilian_reload(&mut scene, armed));
    assert!(AiWorld::civilian_loaded_weapon(&scene, armed));

    // The gait seam is `GameScene::set_gait`, so it writes the field the mover reads.
    AiWorld::civilian_set_gait(&mut scene, armed, movepoints::Gait::Run);
    assert_eq!(
        scene.body(armed).gait,
        if scene.body(armed).can_run {
            movepoints::Gait::Run
        } else {
            movepoints::Gait::Walk
        },
        "the seam must go through `set_gait`, veto and all -- not write the field raw"
    );
}

/// Блок E, the strongest proof available without a live run: while a watched body WALKS, the
/// camera does not turn to it once and stop — it re-issues its `LookAt` every 0.2 s
/// (`AIUtilsDetail::EntityTake::Update`, `sub_52AA30`) and the aim point travels with the body.
///
/// A screenshot cannot show this: it takes a moving object and time. What this drives is the
/// real per-frame call (`GpuScene::tick`), and what it reads back is the flight the camera is
/// actually on ([`Camera::flight_destination`]), from which the aimed-at world point is
/// recovered exactly (`destination = point − dir * 11`, `sub_494300`).
#[test]
fn the_camera_take_rides_a_walking_body_instead_of_looking_at_it_once() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let Some(index) = start_a_long_watched_walk(&mut scene) else {
        eprintln!("skip: h_house offered no walkable body/route");
        return;
    };
    assert!(
        scene.camera_take.is_some_and(|take| take.target() == index),
        "`sub_52AB50` must have built an EntityTake for the watched walk"
    );

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut aims: Vec<(f32, glam::Vec3, glam::Vec3)> = Vec::new();
    let mut previous_arm = scene.camera_take.map(EntityTake::next_at);
    // Two seconds in 16 ms frames. Half a second would be two re-issues, but a walk opens with
    // a turn ON THE SPOT (`movement::step_turn`) and a body that has not translated yet proves
    // nothing about following -- so the window has to outlast the turn.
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
        let armed = scene.camera_take.map(EntityTake::next_at);
        if armed != previous_arm {
            previous_arm = armed;
            let body = scene
                .active_movements
                .first()
                .expect("still walking")
                .body
                .position();
            let destination = scene
                .camera
                .flight_destination()
                .expect("a re-issued LookAt is a flight")
                .position;
            aims.push((scene.clock_seconds, body, destination));
        }
    }

    assert!(
        aims.len() > 1,
        "the camera issued {} LookAt(s) during the walk -- a one-shot focus, not a follow",
        aims.len()
    );
    let (first_at, first_body, first_destination) = aims[0];
    let (last_at, last_body, last_destination) = *aims.last().unwrap();
    // The measurement itself, printed: a report that says "the camera follows" should be able
    // to quote how many LookAts over how long and how far the body got.
    eprintln!(
        "kdr камера: {} наведений за {:.2} с, тело прошло {:.2} ед., точка наведения уехала \
             на {:.2} ед.",
        aims.len(),
        last_at - first_at,
        last_body.distance(first_body),
        last_destination.distance(first_destination),
    );
    // ...one per period, not one per frame.
    let periods = ((last_at - first_at) / EntityTake::PERIOD_SECONDS).round() as usize;
    assert!(
        aims.len() <= periods + 2,
        "{} LookAts in {:.2} s is faster than one per {} s",
        aims.len(),
        last_at - first_at,
        EntityTake::PERIOD_SECONDS
    );
    // The body really moved between the two aims, and the aim really followed it.
    assert!(
        last_body.distance(first_body) > 0.1,
        "the body did not move between re-issues; this proves nothing"
    );
    assert!(
        last_destination.distance(first_destination) > 0.0,
        "the camera was re-aimed at the same place twice"
    );
    // And the point aimed at is the body's position plus ONE METRE of z (`sub_530660`),
    // recovered from the flight: the eye parks `FOCUS_DISTANCE` from it.
    for (at, body, destination) in &aims {
        let aimed = glam::Vec3::from_array(EntityTake::focus_point(body.to_array()));
        assert!(
            (destination.distance(aimed) - Camera::FOCUS_DISTANCE).abs() < 0.2,
            "t={at}: the camera was not aimed at {aimed:?} (body {body:?} + 1 m of z)"
        );
    }
}

/// KI-3, шов ИИ: `AiWorld::fire` с гранатой в руках задаёт вопрос `sub_5B5E50` и отказывается
/// от броска, который накрыл бы своих или мирных, -- и бросает, когда вопрос пройден.
#[test]
fn the_ai_throw_gate_refuses_the_throw_the_blast_would_catch() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let target = scene
        .entities
        .walk(
            registry::KIND_PEOPLE,
            u32::from(registry::TEAM_PLAYER_SQUAD),
            registry::ANY_PLACE,
        )
        .map(|(number, _)| number)
        .next()
        .expect("на h_house за игроком стоит боец");
    // Метатель -- ДРУГОЙ человек, и достаточно сильный, чтобы дальность броска
    // (сила / 3.3) накрыла 5.0 юнитов до цели: при силе 10 дальность 3.03, и бросок
    // отменился бы по дальности, а не по безопасности.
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
        .item_tables
        .kind_of("handy_grenade")
        .expect("handy_grenade есть в grenades.txt");
    let grenade = carried::Carried::from_kind("handy_grenade", kind, &scene.item_tables)
        .expect("handy_grenade разворачивается в предмет");
    let slot = scene
        .body_mut(thrower)
        .inventory
        .insert(crate::logic::death::Group::Backpack, grenade)
        .expect("рюкзак принял гранату");
    // Активный предмет -- курсор быстрого доступа, когда флаг поднят
    // (`active_item_slot_of`), а не только руки: у бойца в руках оружие.
    let body = scene.body_mut(thrower);
    body.fast_access = true;
    body.fast_access_slot = Some(slot);
    let bystander = scene
        .bodies()
        .find(|(number, _)| *number != thrower && *number != target)
        .map(|(number, _)| number)
        .expect("на h_house не два тела");
    scene.entities.set_team(bystander, registry::TEAM_CIVILIAN);
    clear_the_stage(&mut scene, &[thrower, target, bystander]);
    scene.body_mut(thrower).position = [80.0, 0.0, 0.0];
    // Цель -- тело ИГРОКА (сторона 4, в обход дефекта не попадает), в 5.0 юнитах -- в дальности
    // броска. Радиус handy_grenade 4 × 1.2 = 4.8.
    scene.body_mut(target).position = [85.0, 0.0, 0.0];
    // Мирный в 0.5 от точки прицеливания -- бросить НЕЛЬЗЯ, и `fire` отказывает до всякой
    // арифметики броска.
    scene.body_mut(bystander).position = [84.5, 0.0, 0.0];
    assert!(
        !scene.fire(thrower, target),
        "ИИ бросил гранату под мирного: шов sub_5B5E50 не сработал"
    );
    // Мирный отведён за радиус (6.0 >= 4.8) -- вопрос пройден, бросок СОСТОЯЛСЯ.
    scene.body_mut(bystander).position = [79.0, 0.0, 0.0];
    assert!(
        scene.fire(thrower, target),
        "ИИ не бросил гранату там, где вопрос безопасности пройден"
    );
    // Предмет снимается в кадре броска — доигрываем активность до детонации.
    scene.debug_finish_throw();
    assert!(
        GameScene::throw_item_slot_of(scene.body(thrower)).is_none(),
        "граната осталась в руках после состоявшегося броска"
    );
}

/// M8 блок 3, ПРОВОДКА: то, что упало с убитого, можно поднять обратно — и это стоит
/// очков хода ровно столько, сколько насчитал `sub_5275C0`.
///
/// До этой задачи [`GameScene::world_drops`] был односторонним, и весь блок «предикат приёма
/// плюс цена подъёма» не исполнялся в игре ни разу. Тест ведёт живую сцену через настоящую
/// смерть, ставит второе тело на тот же гекс и подбирает — то есть проверяет ИМЕННО шов, а не
/// формулу (её держит `tests/oracle_m8_slots.rs`).
#[test]
fn what_a_corpse_drops_can_be_picked_back_up_and_it_costs_move_points() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

    // `R4c`: место падения снимается ДО смерти. После неё записи нет вовсе — спрашивать
    // труп через общий список больше не у кого, и это ровно то, что задача меняет.
    let where_it_fell = scene.body(victim).position;

    scene.retire_dead_body(victim, false, None);
    let on_the_ground = scene.debug_world_drops().iter().count();
    assert!(on_the_ground > 0, "смерть обязана что-то уронить");

    // Ставим подбирающего на тот же гекс: слот `S_GROUND` оригинала показывает ровно то, что
    // лежит под ногами.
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

    // Тело в стороне не поднимает ничего -- и это не «отказ», а «нечего». (
    // полка пола -- радиус 2.0 от центра гекса, не «свой гекс»; на h_house первое тело
    // не на гексе дропа стоит ЗА пределами этого радиуса, потому ассерт и остался.)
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

/// M8 блок 3: отказ приходит СВОИМ кодом и СВОИМ ключом `str_res`, а не «просто не
/// получилось» — то, ради чего `sub_527F80` вообще возвращает восемь разных чисел.
///
/// Гейт очков хода бьёт **только в бою** (`sub_5C3800`), поэтому боевой режим взводится явно:
/// иначе тест доказывал бы обратное тому, что написано в `can_take`.
#[test]
fn a_body_without_move_points_refuses_the_pickup_with_the_originals_reason() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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
    // `R4c`: место падения снимается ДО смерти — записи после неё нет.
    let where_it_fell = scene.body(victim).position;
    scene.retire_dead_body(victim, false, None);
    scene.body_mut(taker).position = where_it_fell;
    scene.debug_set_current_mp(taker, 0);

    scene.combat_mode = false;
    assert!(
        matches!(scene.debug_pick_up_from_ground(taker), PickUp::Taken { .. }),
        "вне боя баланс не смотрят вовсе -- это ветка sub_5C3800, а не поблажка порта"
    );

    scene.debug_set_current_mp(taker, 0);
    scene.combat_mode = true;
    let outcome = scene.debug_pick_up_from_ground(taker);
    assert_eq!(
        outcome,
        PickUp::Refused {
            refusal: crate::logic::slots::Refusal::NoMovePoints,
            key: "aui_no_movepnts",
        },
        "в бою -- отказ кодом 6 и ключом оригинала"
    );
}

/// F4, the mode: the key cycles all three, skips a burst the weapon does not have, and the
/// shot is PRICED in whatever mode the body ended up on.
///
/// The expected prices come from [`crate::logic::shot::mp_cost`] against the weapon's own
/// `mp_to_shot`, which is a different source from the scene's spend path -- and they are
/// asserted as exact numbers, so a wiring that kept passing `FireMode::Aimed` to the resolver
/// fails on the second shot rather than on the field.
#[test]
fn the_fire_mode_key_cycles_and_the_shot_is_priced_in_the_chosen_mode() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // `R4a1`: перебор идёт по НОМЕРАМ тел, а не по длине списка с дырами.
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
    // P1-19: the search loop above fired for real, and since M13 (P1-16) a shot is an ACTIVITY
    // that is still playing when the loop breaks. The original reads no player input at all
    // while one is in flight (`sub_569F30`, `0x56A0FC cmp [edi+0x10], 0; je` -- the branch that
    // reaches `UsualInputManager` is the zero one), so `toggle_selected_fire_mode` below would
    // now correctly refuse. Drop the leftover activity: this test is about the PRICE of a mode,
    // not about the input gate, which `a_second_order_mid_walk_is_ignored` covers on its own.
    scene.active_shot = None;
    let (weapon, _ammo) = GameScene::body_weapon(scene.body(shooter), &scene.item_tables)
        .expect("a body that fired holds a weapon");
    let aimed = shot::mp_cost(weapon, accuracy::FireMode::Aimed);
    let snapshot = shot::mp_cost(weapon, accuracy::FireMode::Snapshot);
    let burst = shot::burst_available(weapon);
    assert_ne!(
        aimed, snapshot,
        "the two prices must differ, or this test cannot tell the modes apart"
    );

    scene.selected = Some(shooter);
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
    // However long the cycle is, it comes back round to aimed.
    for _ in 0..3 {
        if scene.body(shooter).fire_mode == accuracy::FireMode::Aimed {
            break;
        }
        scene.toggle_selected_fire_mode();
    }
    assert_eq!(scene.body(shooter).fire_mode, accuracy::FireMode::Aimed);

    // And the price actually follows the field.
    let mut price_of = |mode: accuracy::FireMode| {
        scene.body_mut(shooter).fire_mode = mode;
        scene.body_mut(shooter).current_mp = Some(5000);
        let full = scene.body(target).health;
        let (slot, _) = carried::armed_slot(&scene.body(shooter).inventory, &scene.item_tables)
            .unwrap_or((3, None));
        carried::set_rounds(&mut scene.body_mut(shooter).inventory, slot, 100);
        assert!(scene.fire_between(shooter, target));
        scene.body_mut(target).health = full;
        5000 - scene.body(shooter).current_mp.expect("a person has a pool")
    };
    assert_eq!(price_of(accuracy::FireMode::Aimed), aimed);
    assert_eq!(price_of(accuracy::FireMode::Snapshot), snapshot);
}

/// Приёмка аудита §2.4 (`2026-09-12-ai-inventory-finish.md`): «активна не
/// аптечка, хотя она лежит в рюкзаке → лечебный курсор отказывает».
/// `sub_516A10(info, 32)` для этого порта — слот рук (быстрый доступ не моделируется):
/// аптечка в рюкзаке при постороннем предмете в руках даёт [`TreatmentVerdict::NoMedikit`],
/// та же аптечка в руках — [`TreatmentVerdict::Dose`].
#[test]
fn treatment_refuses_a_backpack_kit_while_hands_hold_something_else() {
    let Some(mut scene) = real_level(CIVIL_LEVEL) else {
        return;
    };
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

    // В руке — оружие, аптечка за спиной: лечить нечем, хотя аптечка НА ТЕЛЕ.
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

    // Руки освобождены, та же аптечка переложена в них — лечение доступно.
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
