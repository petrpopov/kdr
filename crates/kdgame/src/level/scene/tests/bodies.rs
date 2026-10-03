//! Тесты сцены: реестр тел, отряд, настройки.

use super::*;

/// **Переход не лечит бойца и не отбирает у него добытое** — тело переезжает ТО ЖЕ.
///
/// ≙ `sub_5107C0`: `UsualLevelEnter` сущностей не конструирует, он переставляет уже
/// существующие, поэтому терять при переезде нечего по устройству. С `R8` это и у порта
/// устройство: реестр живёт весь запуск ([`super::entities`]), тело переезжает в своём слоте,
/// груз не нужен.
///
/// ⛔ **Замер владельца 2026-08-29** и разбор кода: когда-то везли только состав отряда, а
/// тело собиралось заново по `people.txt` — каждый переход возвращал полное здоровье и
/// выбрасывал всё подобранное. Потом тела возили клонами (`Incoming::carried_bodies`), с
/// `R8` груз упразднён вместе с полем.
///
/// Проверено МУТАЦИЕЙ (`R8`): убрать сдачу реестра держателю
/// (`stow_entities_for_arrival`) — прибытие получает пустой реестр, тела собираются заново,
/// обе половины краснеют (здоровье возвращается к полному, добытая вещь исчезает).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_wound_and_a_picked_up_thing_survive_the_crossing() {
    let Some(mut from) = real_h_house() else {
        return;
    };
    let fighter = from
        .squad_body_indices()
        .next()
        .expect("h_house ships exactly one player-team body");
    // Ранение и добыча -- ровно то, что прежде терялось.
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
    // `R8`: тело переезжает само — реестр сдаётся держателю и берётся новой картой в
    // аренду; ранение и добыча при этом никуда не пишутся, они живут в записи.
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
    // ...а место всё-таки НОВОЕ -- иначе тело приехало бы на клетку прошлой карты.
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

/// F5, requirement 1 + 2 + 3: `B` flips `storage+72` on the SELECTED body and opens NO
/// screen -- the direct refutation of what this port did until F5, where `B` shared the
/// inventory key's arm.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn key_b_flips_the_active_item_source_and_opens_no_screen() {
    use crate::logic::screens::GameScreenState;
    let Some(mut scene) = real_h_house() else {
        return;
    };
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
    // ⛔ The whole point: the original's `B` calls none of `sub_550850`/`sub_550960`/
    // `sub_550AC0`, so nothing may be on screen afterwards.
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

    // Requirement 3: with nothing selected the key is inert, not a panic.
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

/// **The owner's own bug report, 2026-08-14: «перебор быстрого доступа показывает патроны».**
///
/// ≙ the third condition of the cursor step `sub_5830C0` — `sub_527F80(2, body, thing, 3, 0, 0)`
/// → `sub_52D0E0(thing, 3)`, the six-way whitelist `{1, 4, 32, 256, 512, 1024}`. The mask the
/// strategy carries is `2047` and would let a cartridge through
/// so a port that only reproduced the mask fails
/// this test.
///
/// Three classes are pinned separately, because "everything but ammunition" would pass a test
/// that only looked at cartridges: the CARTRIDGES (`2`), the KEY (`128`, which the original
/// finds through `sub_566F50` instead) and the worn HELMET (`16`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_quick_access_ring_skips_ammunition_keys_and_armour() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.body_mut(body).fast_access = true;

    // Two full laps in each direction: every stop the ring has must be seen, and nothing else.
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

    // ...and the owner's own configuration, spelled out: a backpack holding CARTRIDGES and one
    // grenade. Both keys must land on the grenade and stay there.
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

/// Review fix #4: [`GameScene::debug_select_by_hex`] must go through the SAME
/// [`crate::logic::squad::can_select`] gate a real tactical click does -- not just the pure
/// predicate `tests/logic_squad.rs` already covers, but the actual scene-level call path.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn debug_select_by_hex_is_gated_by_possess_any_end_to_end() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let non_player_hex = scene
        .bodies()
        .find(|(_, placement)| placement.team != squad::PLAYER_TEAM)
        .map(|(_, placement)| placement.hex)
        .expect("h_house places at least one non-player body");

    // A level now enters with its first squad member selected (`Self::select_on_level_entry`),
    // so this asserts the REFUSAL left that selection alone rather than that nothing is
    // selected at all.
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

/// M11-fix, audit `docs/audit/m6-combat.md` F1: the equipment summand of a resistance actually
/// reaches a live body.
///
/// Every number asserted here is read off the SHIPPED TABLES by hand, not produced by the code
/// under test. `science` at phase 0 spawns `oilrill`
/// (`Scripts/Spawn/science.txt`: `oilrill ... (+ antishocker thermoregulator thermoregulator
/// thermoregulator metabolism_accelerator ir_filter)` in the `implants` column), whose
/// `people.txt` row reads `flame_res 10  electric_res 50  shock_res 25`, and whose implants are
/// priced by `equipment.txt` at `antishocker shock 45` and `thermoregulator flame 45`:
///
/// | axis | base | worn | expected |
/// |---|---|---|---|
/// | shock | 25 | one `antishocker`, `+45` | `70` |
/// | flame | 10 | three `thermoregulator`s, `+135` | `145` |
/// | electric | 50 | nothing of that flavour | `50` |
///
/// The three axes are asserted separately and only two of them move, so a port that added the
/// bonus to the wrong field, or to all three, fails on the electric row. `145` is also past
/// `100`, i.e. past the point where `damage::resisted` (which deliberately has no clamp) turns
/// a flame hit into healing -- the behaviour `implants`'s module doc exists for, previously
/// unreachable in a running game.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты science), выведен из дефолтных прогонов; запускать явно --ignored"]
fn worn_implants_are_added_to_the_base_resistances_a_live_body_fights_with() {
    let Some(scene) = real_level("science") else {
        return;
    };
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

/// The same level's own two controls for the test above, both read off the shipped tables:
///
/// * `chingiz` -- `implants` cell `-`, `people.txt` row `shock 80  electric 20  flame 80`. A
///   body wearing nothing must read its row EXACTLY, so a bonus added unconditionally (or a
///   base silently replaced by the bonus) is caught here, on three different non-zero numbers.
/// * `police` -- `implants` cell `(+ strength_amplifier accuracy_implant ir_filter
///   metabolism_accelerator)`, all four of them `status always` in `equipment.txt` but none of
///   a RESISTED flavour (`strength`, `accuracy`, `sight`, `health`), against a `people.txt` row
///   of all zeroes. This is the effect-type routing gate: an implementation that summed every
///   worn `always` effect into the resistances would give this body `+7` sight and `+6` health
///   worth of resistance and fail.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты science), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_body_wearing_nothing_of_a_resisted_flavour_keeps_exactly_its_table_resistances() {
    let Some(scene) = real_level("science") else {
        return;
    };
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

/// M11-fix, audit `docs/audit/m4-characters.md` F6: a vehicle's own `hit_effect` survives the
/// `tech.txt` -> [`crate::logic::items::WeaponInfo`] synthesis that cannot carry it.
///
/// `science` spawns `cyber_spider_small` at phase 0, and its `tech.txt` row's `hit_effect` cell
/// reads `hit_shock_explosion` (read off the shipped table, not off the port). The person
/// control matters as much: a `people.txt` body must carry NOTHING here, because its hit effect
/// is authored on the cartridge and looked up live -- a port that filled this field for
/// everybody would give every human shot a vehicle's explosion.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты science), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_vehicles_own_hit_effect_survives_into_the_running_scene() {
    let Some(scene) = real_level("science") else {
        return;
    };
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

/// Шаг 7, СПАВН-половина: «трамвай едет сам» — это ДАННЫЕ, не код:
/// `Scripts/acts/_bus_turn.act` на `on_start_turn` ведёт `bus_turn_counter`, и его
/// `spawnz(city_bus_02)`/`spawnz(city_bus_02_2)` ставят трамвай на первый ход игрока
/// Проверяется shipped-акт
/// целиком — рантайм живой, `PolRuntime::load`.
///
/// ⚠️ **Половина disappearance здесь НЕ проверяется и почему.** `disappear(city_bus_02)` на
/// `counter = 2` встаёт в хвост очереди актов ЗА вступительной сценой карты и в headless
/// прогоне не исполняется: очередь стоит на реплике `say(job, job_join_call_start)`, которая
/// без окна и ввода не завершается вовсе (24000 кадров — ноль продвижения). Это дефект
/// ДРУГОЙ подсистемы (исполнение `say`-очереди без ввода), он записан в
/// `KNOWN_DIVERGENCES.md` и чинится не этой задачей. Сам механизм `disappear` тел
/// проверен рядом (`a_disappearing_carrier_puts_its_passengers_back_on_the_map`).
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
    // Первый `on_start_turn` случился при загрузке; акты `spawnz` стоят в очереди —
    // прокачать её кадрами, прежде чем мерить мир.
    tick_china_town(&mut scene, 24);
    let before = trams(&scene);
    assert!(
        before.contains("city_bus_02") && before.contains("city_bus_02_2"),
        "первый on_start_turn обязан заспавнить пару трамваев: {before:?}"
    );

    // Пункт «в трамвай сесть не удалось»: скриптовый спавн у оригинала идёт БЕЗ
    // чтения колонки team — трамвай остаётся «ничьим» (байт 1), и маска курсора `0x0D`
    // (`[ДИЗ 0x573542]`) пускает к нему посадочный Shipment-курсор, хотя строка таблицы
    // несёт `team=enemy`.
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
    // Селектор уже доказан своими тестами: `is_shipment` читает `placement.is_tech`
    // (`sub_517340`), сторона — только что проверена; пара {tech, 1} даёт Shipment.
    assert!(
        scene.body(tram).is_tech,
        "city_bus_02 — tech-строка (type=tech), без неё селектор не увидит машину"
    );
}
