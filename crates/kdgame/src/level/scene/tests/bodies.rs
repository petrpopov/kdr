//! Тесты сцены: реестр тел, отряд, настройки.

use super::*;

/// Переход не лечит бойца и не отбирает у него добытое — тело переезжает ТО ЖЕ. ≙ `sub_5107C0`: `UsualLevelEnter` сущностей не конструирует, а переставляет уже существующие, поэтому терять при переезде нечего по устройству; у порта это тоже устройство: реестр живёт весь запуск ([`super::entities`]), тело переезжает в своём слоте, груз не нужен. Замер владельца: когда-то везли только состав отряда, а тело собиралось заново по `people.txt` — каждый переход возвращал полное здоровье и выбрасывал подобранное; потом тела возили клонами (`Incoming::carried_bodies`), груз упразднён вместе с полем. Мутация: убрать сдачу реестра держателю (`stow_entities_for_arrival`) — прибытие получает пустой реестр, тела собираются заново, обе половины краснеют (здоровье возвращается к полному, добытая вещь исчезает).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_wound_and_a_picked_up_thing_survive_the_crossing() {
    let mut from = real_h_house();
    let fighter = from
        .squad_body_indices()
        .next()
        .expect("h_house ships exactly one player-team body");
    // Ранение и добыча — ровно то, что прежде терялось.
    let full = from
        .body(fighter)
        .health
        .as_ref()
        .map(|health| health.max)
        .expect("a person carries a health pool");
    let wounded = full / 2;
    if let Some(health) = from.body_mut(fighter).health.as_mut() {
        health.current = wounded;
    }
    let loot_before = from.body(fighter).inventory.iter_items().count();
    from.body_mut(fighter)
        .inventory
        .insert(
            crate::logic::death::Group::Backpack,
            crate::logic::carried::Carried::Armor("kevlar".to_owned()),
        )
        .expect("рюкзак растёт, места хватает всегда");
    assert_eq!(
        from.body(fighter).inventory.iter_items().count(),
        loot_before + 1,
        "добыча действительно легла в рюкзак"
    );

    let incoming = Incoming {
        squad: from.carried_squad(),
        landing_point: Some(3),
        camera_pose: None,
        rng: None,
        maps: None,
        purse: None,
        handbook: None,
    };
    // Тело переезжает само: реестр сдаётся держателю и берётся новой картой в аренду; ранение и добыча никуда не пишутся, они живут в записи.
    from.stow_entities_for_arrival();
    let next = GameScene::load_arriving(
        from.assets.clone(),
        "china_town",
        incoming,
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("china_town must load");

    let arrived = next
        .squad_body_indices()
        .next()
        .expect("боец обязан приехать");
    assert_eq!(
        next.body(arrived)
            .health
            .as_ref()
            .map(|health| health.current),
        Some(wounded),
        "переход не лечит: здоровье приезжает таким, каким было"
    );
    assert_eq!(
        next.body(arrived).inventory.iter_items().count(),
        loot_before + 1,
        "подобранное на прошлой карте приезжает вместе с бойцом"
    );
    // Место всё-таки НОВОЕ — иначе тело приехало бы на клетку прошлой карты.
    let grid = next
        .grid
        .as_ref()
        .expect("china_town.grid must have loaded");
    let landing_hexes = CrossingPoints::from_grid(grid).hexes(3).to_vec();
    assert!(
        landing_hexes.contains(&next.body(arrived).hex),
        "боец стоит на площадке точки входа этой карты, а не там, где стоял на прошлой"
    );
}

/// `B` переключает `storage+72` у ВЫБРАННОГО тела и НЕ открывает никакого экрана — прямое опровержение прежнего поведения порта, где `B` делила ветку с клавишей инвентаря.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn key_b_flips_the_active_item_source_and_opens_no_screen() {
    use crate::logic::screens::GameScreenState;
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let neighbour = scene
        .body_numbers()
        .find(|index| *index != body)
        .expect("h_house places more than one body");
    scene.body_mut(neighbour).fast_access = false;

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);

    assert!(!scene.body(body).fast_access, "starts down");
    scene.on_event(key_event(KeyCode::KeyB, true), &mut ctx);
    // Весь смысл: `B` оригинала не зовёт ни `sub_550850`, ни `sub_550960`, ни `sub_550AC0`, поэтому на экране после неё ничего не должно оказаться.
    assert_ne!(
        scene.screens.current(),
        GameScreenState::Inventory,
        "`B` used to open `InventoryScreen` here -- `sub_56B780` opens nothing at all"
    );
    assert_eq!(scene.screens.current(), GameScreenState::None);
    assert!(scene.body(body).fast_access, "false -> true");
    assert!(
        !scene.body(neighbour).fast_access,
        "`sub_538050` reaches the SELECTED body's storage and no other"
    );

    scene.on_event(key_event(KeyCode::KeyB, true), &mut ctx);
    assert!(
        !scene.body(body).fast_access,
        "true -> false: `sub_51FC00(!value)`"
    );
    assert_eq!(scene.screens.current(), GameScreenState::None);

    // Без выбора клавиша инертна, а не паникует.
    scene.deselect();
    let before: Vec<bool> = scene
        .bodies()
        .map(|(_, placement)| placement.fast_access)
        .collect();
    scene.on_event(key_event(KeyCode::KeyB, true), &mut ctx);
    let after: Vec<bool> = scene
        .bodies()
        .map(|(_, placement)| placement.fast_access)
        .collect();
    assert_eq!(before, after, "no selection, no storage to flip");
    assert_eq!(scene.screens.current(), GameScreenState::None);
}

/// «Перебор быстрого доступа показывает патроны» ≙ третье условие шага курсора `sub_5830C0` — `sub_527F80(2, body, thing, 3, 0, 0)` → `sub_52D0E0(thing, 3)`, шестиклассовый белый список `{1, 4, 32, 256, 512, 1024}`. Маска стратегии `2047` пропустила бы патрон, поэтому порт, воспроизводящий одну маску, этот тест провалит. Три класса закреплены отдельно, потому что «всё, кроме боеприпасов» прошло бы тест, глядящий только на патроны: ПАТРОНЫ (`2`), КЛЮЧ (`128`, оригинал находит его через `sub_566F50`) и надетый ШЛЕМ (`16`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_quick_access_ring_skips_ammunition_keys_and_armour() {
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.body_mut(body).fast_access = true;

    // Два полных круга в каждую сторону: должна быть видна каждая остановка кольца и ничего больше.
    let mut seen: Vec<usize> = Vec::new();
    for key in [KeyCode::BracketRight, KeyCode::BracketLeft] {
        for _ in 0..2 * GAPPY_OCCUPIED.len() {
            scene.on_event(key_event(key, true), &mut ctx);
            if let Some(slot) = scene.body(body).fast_access_slot {
                if !seen.contains(&slot) {
                    seen.push(slot);
                }
            }
        }
    }
    seen.sort_unstable();
    assert_eq!(
        seen, GAPPY_RING,
        "the ring is the hand-holdable slots alone"
    );
    for skipped in [22, 25, 1] {
        assert!(
            !seen.contains(&skipped),
            "slot {skipped} is not hand-holdable and must never be a stop of the ring"
        );
    }
    assert!(
        !seen.contains(&3),
        "slot 3 IS hand-holdable and IS inside group 8 -- it is out because the cursor step's \
             fourth condition throws away the item already in the hands (`0x5831D2`)"
    );
    assert_ne!(
        seen,
        GAPPY_OCCUPIED.to_vec(),
        "walking every occupied slot of group 8 is exactly the defect being fixed"
    );

    // И собственная конфигурация владельца: рюкзак с ПАТРОНАМИ и одной гранатой. Обе клавиши должны сесть на гранату и остаться на ней.
    let mut storage = crate::logic::death::Inventory::<carried::Carried>::new();
    storage.grow_to(24);
    storage.place(
        22,
        carried::Carried::Ammo {
            ammo: "standart_shell".to_owned(),
            count: Some(10),
        },
    );
    storage.place(23, carried::Carried::Grenade("handy_grenade".to_owned()));
    scene.body_mut(body).inventory = storage;
    scene.body_mut(body).fast_access_slot = None;
    for key in [KeyCode::BracketRight, KeyCode::BracketLeft] {
        for _ in 0..3 {
            scene.on_event(key_event(key, true), &mut ctx);
            assert_eq!(
                scene.body(body).fast_access_slot,
                Some(23),
                "the grenade is the only stop; the cartridges are not one"
            );
            assert_ne!(
                scene.body(body).fast_access_slot,
                Some(22),
                "«перебор показывает патроны» -- the defect this asserts is gone"
            );
        }
    }
}

/// [`GameScene::debug_select_by_hex`] идёт через ТОТ ЖЕ гейт [`crate::logic::squad::can_select`], что настоящий тактический клик, — не только чистый предикат из `tests/logic_squad.rs`, но и настоящий путь вызова на уровне сцены.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn debug_select_by_hex_is_gated_by_possess_any_end_to_end() {
    let mut scene = real_h_house();
    let non_player_hex = scene
        .bodies()
        .find(|(_, placement)| placement.team != squad::PLAYER_TEAM)
        .map(|(_, placement)| placement.hex)
        .expect("h_house places at least one non-player body");

    // Уровень входится с первым членом отряда выделенным (`Self::select_on_level_entry`), поэтому проверяется, что ОТКАЗ оставил это выделение в покое, а не что ничего не выбрано.
    let on_entry = scene.selected();
    assert!(on_entry.is_some(), "a level enters with a squad member up");
    assert!(
        !scene.debug_select_by_hex(non_player_hex),
        "a non-player body must not be selectable without possess_any"
    );
    assert_eq!(scene.selected(), on_entry);

    scene.set_possess_any(true);
    assert!(
        scene.debug_select_by_hex(non_player_hex),
        "the SAME body must become selectable once possess_any is on"
    );
    assert!(scene.selected().is_some());
}

/// Слагаемое снаряжения в сопротивлении действительно доходит до живого тела (`docs/audit/m6-combat.md` F1). Каждое проверяемое число прочитано с ШИПНУТЫХ ТАБЛИЦ вручную, а не получено проверяемым кодом: `science` на фазе 0 спавнит `oilrill` (`Scripts/Spawn/science.txt`: `oilrill ... (+ antishocker thermoregulator thermoregulator thermoregulator metabolism_accelerator ir_filter)` в колонке `implants`), строка `people.txt` — `flame_res 10  electric_res 50  shock_res 25`, импланты `equipment.txt` оценивает как `antishocker shock 45` и `thermoregulator flame 45`:
///
/// | ось | база | надето | ожидается |
/// |---|---|---|---|
/// | shock | 25 | один `antishocker`, `+45` | `70` |
/// | flame | 10 | три `thermoregulator`, `+135` | `145` |
/// | electric | 50 | ничего этого вкуса | `50` |
///
/// Три оси проверяются отдельно, двигаются только две: порт, прибавивший бонус не в то поле или во все три, провалится на строке electric. `145` — ещё и за `100`, то есть за точкой, где `damage::resisted` (клампа у неё нет нарочно) превращает удар flame в лечение: поведение, ради которого существует док модуля `implants`, раньше недостижимое в живой игре.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn worn_implants_are_added_to_the_base_resistances_a_live_body_fights_with() {
    let scene = real_level("science");
    let (_, body) = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "oilrill")
        .expect("`science` spawns `oilrill` at phase 0 -- Scripts/Spawn/science.txt");
    assert_eq!(
        body.resistances.shock, 70,
        "shock: people.txt 25 + one antishocker 45"
    );
    assert_eq!(
        body.resistances.flame, 145,
        "flame: people.txt 10 + three thermoregulators, 45 each"
    );
    assert_eq!(
        body.resistances.electric, 50,
        "electric: people.txt 50 and NOTHING worn of that flavour -- a bonus landing here \
             would mean the effect type is being ignored"
    );
}

/// Два контроля того же уровня к тесту выше, оба с шипнутых таблиц:
/// * `chingiz` — ячейка `implants` `-`, строка `people.txt` `shock 80  electric 20  flame 80`: тело без надетого читает свою строку ТОЧНО, так что бонус, прибавленный безусловно (или база, молча заменённая бонусом), ловится на трёх разных ненулевых числах;
/// * `police` — ячейка `implants` `(+ strength_amplifier accuracy_implant ir_filter metabolism_accelerator)`, все четыре `status always` в `equipment.txt`, но ни один не вкуса СОПРОТИВЛЕНИЯ (`strength`, `accuracy`, `sight`, `health`), против строки `people.txt` из одних нулей: это гейт маршрутизации по типу эффекта — реализация, суммирующая каждый надетый `always`-эффект в сопротивления, дала бы этому телу `+7` зрения и `+6` здоровья сопротивления и провалилась бы.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_body_wearing_nothing_of_a_resisted_flavour_keeps_exactly_its_table_resistances() {
    let scene = real_level("science");
    let triple = |name: &str| {
        let (_, body) = scene
            .bodies()
            .find(|(_, placement)| placement.sys_name == name)
            .unwrap_or_else(|| panic!("`science` spawns `{name}` -- Scripts/Spawn/science.txt"));
        (
            body.resistances.shock,
            body.resistances.electric,
            body.resistances.flame,
        )
    };
    assert_eq!(
        triple("chingiz"),
        (80, 20, 80),
        "chingiz wears nothing: its people.txt row must arrive untouched"
    );
    assert_eq!(
        triple("police"),
        (0, 0, 0),
        "police wears four `always` implants, none of a resisted flavour"
    );
}

/// Собственный `hit_effect` техники переживает синтез `tech.txt` → [`crate::logic::items::WeaponInfo`], который нести его не может (`docs/audit/m4-characters.md` F6). `science` спавнит `cyber_spider_small` на фазе 0, ячейка `hit_effect` её строки `tech.txt` — `hit_shock_explosion` (читано с шипнутой таблицы, не с порта). Человеческий контроль столь же важен: тело из `people.txt` не должно нести здесь НИЧЕГО — его эффект попадания задан на патроне и ищется вживую, а порт, заполнивший поле всем, дал бы каждому выстрелу человека взрыв техники.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_vehicles_own_hit_effect_survives_into_the_running_scene() {
    let scene = real_level("science");
    let (_, spider) = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "cyber_spider_small")
        .expect("`science` spawns `cyber_spider_small` at phase 0");
    assert_eq!(spider.tech_hit_effect, "hit_shock_explosion");
    let (_, person) = scene
        .bodies()
        .find(|(_, placement)| !placement.is_vehicle)
        .expect("`science` spawns people too");
    assert!(
        person.tech_hit_effect.is_empty(),
        "{} is a person and must carry no tech-row hit effect, got {:?}",
        person.sys_name,
        person.tech_hit_effect
    );
}

/// Спавн-половина шага 7: «трамвай едет сам» — это ДАННЫЕ, не код: `Scripts/acts/_bus_turn.act` на `on_start_turn` ведёт `bus_turn_counter`, а его `spawnz(city_bus_02)`/`spawnz(city_bus_02_2)` ставят трамвай на первый ход игрока. Проверяется шипнутый акт целиком — рантайм живой, `PolRuntime::load`.
/// ⚠️ Половина disappearance здесь НЕ проверяется: `disappear(city_bus_02)` на `counter = 2` встаёт в хвост очереди актов ЗА вступительной сценой карты и в headless-прогоне не исполняется — очередь стоит на реплике `say(job, job_join_call_start)`, которая без окна и ввода не завершается вовсе (24000 кадров — ноль продвижения). Это дефект ДРУГОЙ подсистемы (исполнение `say`-очереди без ввода), чинится не этим тестом; сам механизм `disappear` тел проверен рядом (`a_disappearing_carrier_puts_its_passengers_back_on_the_map`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_china_town_tram_act_spawns_the_buses_on_the_first_player_turn() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::squad::roster::reset();
    let assets = Rc::new(Assets::new(base));
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::load(&assets));
    pin_level_rng("china_town");
    let mut scene =
        GameScene::load(Rc::clone(&assets), "china_town").expect("china_town must load");

    let trams = |scene: &GameScene| -> std::collections::BTreeSet<String> {
        scene
            .bodies()
            .filter(|(_, placement)| placement.sys_name.starts_with("city_bus"))
            .map(|(_, placement)| placement.sys_name.clone())
            .collect()
    };
    // Первый `on_start_turn` случился при загрузке; акты `spawnz` стоят в очереди — прокачать её кадрами, прежде чем мерить мир.
    tick_china_town(&mut scene, 24);
    let before = trams(&scene);
    assert!(
        before.contains("city_bus_02") && before.contains("city_bus_02_2"),
        "первый on_start_turn обязан заспавнить пару трамваев: {before:?}"
    );

    // «В трамвай сесть не удалось»: скриптовый спавн у оригинала идёт БЕЗ чтения колонки team — трамвай остаётся «ничьим» (байт 1), и маска курсора `0x0D` (`[ДИЗ 0x573542]`) пускает к нему посадочный Shipment-курсор, хотя строка таблицы несёт `team=enemy`.
    let tram = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "city_bus_02")
        .map(|(number, _)| number)
        .expect("трамвай на карте");
    assert_eq!(
        scene
            .entities
            .entry(tram)
            .map_or(0, |entry| entry.word().team()),
        registry::TEAM_CREATED,
        "скриптовая техника рождается «ничьей» — иначе маска 0x0D не пустит посадку"
    );
    // Селектор доказан своими тестами: `is_shipment` читает `placement.is_tech` (`sub_517340`), сторона только что проверена; пара {tech, 1} даёт Shipment.
    assert!(
        scene.body(tram).is_tech,
        "city_bus_02 — tech-строка (type=tech), без неё селектор не увидит машину"
    );
}
