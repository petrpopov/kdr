//! Тесты сцены: прочее.

use super::*;

#[test]
fn projects_serialized_object_placement_before_non_commuting_shared_root_world() {
    let placement_world = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 4.0, 5.0, 6.0, 1.0,
    ]);
    // Общие ассеты часто несут это преобразование системы координат в корне; применение сериализованного размещения после него оставило бы трансляцию размещения непреобразованной.
    let shared_root_world = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 10.0, 20.0, 30.0, 1.0,
    ]);
    let mesh = Mesh {
        name: "shared".into(),
        nodes: vec![MeshNode {
            name: "root".into(),
            parent: None,
            rest_rotation: Quaternion([0.0, 0.0, 0.0, 1.0]),
            rest_translation: Vector3([0.0, 0.0, 0.0]),
            pre_rotate: identity(),
            pre_translate: identity(),
            post_transform: shared_root_world,
        }],
        materials: vec![],
        poly_groups: vec![],
        raw_pieces: vec![RawPiece {
            name: "triangle".into(),
            node_index: 0,
            material_index: u32::MAX,
            vertices: vec![
                Point3([0.0, 0.0, 0.0]),
                Point3([2.0, 0.0, 0.0]),
                Point3([0.0, 4.0, 0.0]),
            ],
            normals: vec![],
            tex_coords: vec![Point2([0.0, 0.0]); 3],
            indices: vec![0, 1, 2],
        }],
    };
    let document = LevelDocument {
        shared_meshes: vec![mesh],
        static_meshes: vec![],
        deferred_object_placements: vec![],
        effect_placements: vec![],
        deferred_effect_placements: vec![],
        sound_placements: vec![],
        deferred_sound_placements: vec![],
        object_placements: vec![ObjectPlacement {
            path: "root/general/floors/floor1/object/StaticObj".into(),
            shared_mesh_index: 0,
            world: placement_world,
            anim: Default::default(),
            properties: vec![],
        }],
        basis: None,
        lightmap: None,
        sections: vec![],
        consumed: 0,
    };

    let renders = project_static_and_placed_meshes(&document);
    assert_eq!(renders.len(), 1);
    // Рендер несёт кортеж; у статичного предмета дорожки нет — метки нет.
    assert!(
        renders[0].local_worlds.is_none(),
        "нет дорожки — нет метки анимируемой детали"
    );
    assert_eq!(
        renders[0].render.pieces[0].world,
        mat_mul(&placement_world, &shared_root_world)
    );
    assert_eq!(renders[0].render.bounds.center, [15.0, 13.0, 24.0]);
    assert_eq!(renders[0].render.bounds.half, [1.0, 2.0, 0.0]);
}

// Узел пакета Б на маске — `sub_5882C0`, гейт ранга покупки.

/// Открыть прилавок `doshi` (у него есть товар; у `toru` прилавок пуст — `crates/harness/scenarios/trade_round.kdr`) и выбрать покупателя с пустым кошельком выше отказа по деньгам.
fn a_doshi_counter(scene: &mut GameScene, buyer: usize) {
    let doshi = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "doshi")
        .map(|(number, _)| number)
        .expect("на china_town стоит doshi с товаром");
    scene.debug_open_trade_with(doshi);
    assert!(
        !scene.trade_tab_stock().is_empty(),
        "у doshi открыт вкладка с товаром"
    );
    scene.world.selected = Some(buyer);
    scene.trade.purse.set(1_000_000);
}

/// Портрет торговца в окне торговли грузит само окно: `{ДИЗ}` `ShopFormImp` слот 4 (`sub_587FB0`) → `sub_48A390`, путь `off_6F2FA8` (`"Pictures/Interface/Portraits/"`) + имя + `off_6F2FAC` (`"_talk.tga"`), `sub_460010(путь)` → `trader->vt[76]`. Порт брал `_talk` только из кэша, куда его клало окно реплики: если с торговцем не говорили, портрета не было. `{ДАН}` `doshi_talk.tga` в поставке есть.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_trade_window_shows_the_trader_portrait_without_a_talk() {
    let mut scene = real_level("china_town");
    let doshi = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "doshi")
        .map(|(number, _)| number)
        .expect("на china_town стоит doshi");
    let portrait = crate::logic::say::portrait_path("doshi");
    assert!(
        scene.ui.resources.picture(&portrait).is_none(),
        "до торговли портрета в кэше нет: разговора не было"
    );
    scene.debug_open_trade_with(doshi);
    let frame = scene.interface_overlay(800, 600);
    let drawn = frame.textures.iter().enumerate().any(|(index, texture)| {
        texture.key == portrait
            && texture.image.width > 1
            && frame.quads.iter().any(|quad| quad.texture == index)
    });
    assert!(drawn, "в окне торговли нарисован портрет {portrait}");
}

/// Отказ гейта ранга — единственная строка покупки, которую оригинал несёт в ЛЕНТУ (`no_rank` из str_res). Позитивная строка «куплено за …» была отсебятиной порта и ушла в stderr (`tech_note`), так что успех проверяют кошельком.
fn a_rank_refusal(scene: &GameScene) -> bool {
    let no_rank = scene.level.strings.get("no_rank").to_owned();
    scene.debug_messages().contains(&no_rank)
}

/// {ДИЗ 0x587A20..0x587A61}: купленное ложится в зону `S_TRADE` (лот прилавка владельца-покупателя), а не в карман героя; кошелёк уменьшился.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_purchase_lands_on_the_trade_counter_not_in_the_backpack() {
    let mut scene = real_level("china_town");
    let buyer = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на china_town стоят люди");
    a_doshi_counter(&mut scene, buyer);
    let items_before = scene.body(buyer).inventory.iter_items().count();
    scene.trade_buy();
    assert!(scene.trade.purse.amount() < 1_000_000, "покупка прошла");
    assert_eq!(scene.trade.counter.len(), 1, "вещь на прилавке S_TRADE");
    assert_eq!(scene.trade.counter[0].owner, buyer);
    assert_eq!(
        scene.body(buyer).inventory.iter_items().count(),
        items_before,
        "в карманы героя покупка не легла"
    );
}

/// {ДИЗ 0x5B2190}: открытие экрана выкидывает на землю то, что не влезло в сетку рюкзака, — предмет не остаётся невидимым в хранилище.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn opening_the_inventory_drops_what_does_not_fit_the_backpack_grid() {
    use crate::logic::death::Group;
    let mut scene = real_level("china_town");
    let hero = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на china_town стоят люди");
    scene.world.selected = Some(hero);
    for _ in 0..400 {
        let _ = scene.body_mut(hero).inventory.insert(
            Group::Backpack,
            carried::Carried::Ammo {
                ammo: "standart_police_shell".to_owned(),
                count: Some(32),
            },
        );
    }
    let before_items = scene
        .body(hero)
        .inventory
        .iter_group(Group::Backpack)
        .count();
    let before_drops = scene.objects.drops.len();
    scene.open_screen(crate::logic::screens::GameScreenState::Inventory);
    let after_items = scene
        .body(hero)
        .inventory
        .iter_group(Group::Backpack)
        .count();
    assert!(after_items < before_items, "не влезшее вынуто из хранилища");
    assert_eq!(
        scene.objects.drops.len() - before_drops,
        before_items - after_items,
        "и каждое лежит на земле"
    );
    let layout = scene.inventory_layout().expect("раскладка есть");
    assert!(
        layout.groups.iter().all(|view| view.overflow.is_empty()),
        "невидимых предметов не осталось"
    );
}

/// `sub_5882C0`: гейт ранга покупки читает ранг тела `player` ИЗ ОТРЯДА, а не у выделенного. `{ДИЗ 0x5882CB}` — обход `(0x100, 4, 0x3B0000)`, `{ДИЗ 0x5882F4..0x588317}` — сравнение имени с `"player"`. Краснеет на прежней реализации (ранг выделенного): выделенный с рангом `-1000` получил бы отказ `no_rank`, хотя тело `player` в отряде с рангом `999` покупку разрешает.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_buy_rank_gate_reads_the_player_body_of_the_squad_not_the_selection() {
    let mut scene = real_level("china_town");
    let mut squad: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .take(2)
        .collect();
    assert_eq!(squad.len(), 2, "на china_town стоят люди");
    let (player, chosen) = (squad.remove(0), squad.remove(0));
    scene
        .world
        .entities
        .set_team(player, registry::TEAM_PLAYER_SQUAD);
    scene
        .world
        .entities
        .set_team(chosen, registry::TEAM_PLAYER_SQUAD);
    scene.body_mut(player).sys_name = "player".to_owned();
    scene.body_mut(player).rank = 999;
    scene.body_mut(chosen).rank = -1000;

    a_doshi_counter(&mut scene, chosen);
    scene.trade_buy();

    assert!(
        !a_rank_refusal(&scene),
        "покупка прошла: ранг прочитан у тела `player` отряда, а не у выделенного; \
             сообщения: {:#?}",
        scene.debug_messages()
    );
    assert!(
        scene.trade.purse.amount() < 1_000_000,
        "и кошелёк реально уменьшился"
    );
}

/// `sub_5882C0`, хвост: в отряде НЕТ тела `player` — гейт ранга СНИМАЕТСЯ. `{ДИЗ 0x588346: if (v1 == nullptr) return v9 <= 0xFFFF}`; у порта та же семантика — [`crate::logic::trade::rank_allows`] (`unwrap_or(0xFFFF)`). Краснеет на прежней реализации: ранг выделенного (`-1000`) дал бы отказ.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_squad_without_a_player_body_never_refuses_the_rank_gate() {
    let mut scene = real_level("china_town");
    let chosen = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на china_town стоят люди");
    scene
        .world
        .entities
        .set_team(chosen, registry::TEAM_PLAYER_SQUAD);
    scene.body_mut(chosen).rank = -1000;

    a_doshi_counter(&mut scene, chosen);
    scene.trade_buy();

    assert!(
        !a_rank_refusal(&scene),
        "без тела `player` в отряде ранг не отказывает: {:#?}",
        scene.debug_messages()
    );
    assert!(
        scene.trade.purse.amount() < 1_000_000,
        "покупка реально прошла: кошелёк уменьшился (строку «куплено» порт больше в ленту              не пишет)"
    );
}

/// `give(item)` без второго аргумента ≙ `PoL::GiveItemsAct` `0x6331D0`: цель всегда `sub_5C6B40()` = сущность с `sys_id` `"player"`. {ДИЗ 0x633213..0x633246} Ветка «собеседник» (`sub_6349C0`) на деле тоже ведёт на `0x633246`: найден — `jne 0x633246`, не найден — `test eax; jne` не берётся, но второй `sub_5C6A50` вернул 0 и тот же переход. Краснеет на прежней реализации (первый боец отряда по номеру): Лайка с меньшим номером забирала все предметы.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_bare_give_goes_to_the_player_body_not_the_first_squad_member() {
    let mut scene = real_level("china_town");
    let people: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .take(2)
        .collect();
    assert_eq!(people.len(), 2, "на china_town стоят люди");
    let (husky, player) = (people[0], people[1]);
    for &index in &people {
        scene
            .world
            .entities
            .set_team(index, registry::TEAM_PLAYER_SQUAD);
    }
    scene.body_mut(husky).sys_name = "husky".to_owned();
    scene.body_mut(player).sys_name = "player".to_owned();
    let count = |scene: &GameScene, index: usize| {
        scene
            .body(index)
            .inventory
            .iter_items_outside(crate::logic::death::Group::Implants)
            .count()
    };
    let (before_husky, before_player) = (count(&scene, husky), count(&scene, player));

    scene.give("mac15c_normal", None);

    assert_eq!(
        count(&scene, husky),
        before_husky,
        "Лайка ничего не получила"
    );
    assert!(count(&scene, player) > before_player, "предмет у `player`");
}

/// ≙ `sub_5888C0`: отказ покупки по деньгам играет cue 26 (`logic_denied` → `interface/j_update`) вместе с сообщением `no_money`.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_money_refusal_sounds_logic_denied() {
    let mut scene = real_level("china_town");
    let buyer = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на china_town стоят люди");
    a_doshi_counter(&mut scene, buyer);
    scene.trade.purse.set(0); //_money: кошелёк пуст, цена положительна -- отказ
    let before = scene.debug_ui_cue_log().len();
    scene.trade_buy();
    let refusal = scene.level.strings.get("no_money").to_owned();
    assert!(
        scene.messages.lines.contains(&refusal),
        "отказ по деньгам постит no_money; лента: {:?}",
        scene.debug_messages()
    );
    let cues = &scene.debug_ui_cue_log()[before..];
    assert_eq!(
        cues,
        ["sounds/interface/j_update.wav".to_owned()],
        "logic_denied = interface/j_update (не not.wav!) -- колонка файла"
    );
}

/// ≙ `sub_588B00`: продажа НЕПУСТОГО прилавка играет cue 22 (`sell_to_trader` → `interface/sell`); пустой прилавок — тишина (его `trade_sell` отработал ранним выходом, как «if the area was not empty» оригинала).
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_sale_sounds_sell_to_trader_and_an_empty_counter_stays_silent() {
    let mut scene = real_level("china_town");
    let buyer = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на china_town стоят люди");
    a_doshi_counter(&mut scene, buyer);
    let before = scene.debug_ui_cue_log().len();
    scene.trade_sell();
    assert!(
        scene.debug_ui_cue_log()[before..].is_empty(),
        "пустой прилавок молчит"
    );
    scene.trade.counter.push(CounterLot {
        owner: buyer,
        item: carried::Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(5),
        },
    });
    scene.trade_sell();
    assert_eq!(
        scene.debug_ui_cue_log()[before..],
        ["sounds/interface/sell.wav".to_owned()],
        "продажа звучит sell_to_trader"
    );
}

/// Широкие места НЕ сузились — они переехали целиком. `sub_5B9540` шаг 2 ходит вторым лучом `sub_51FFD0`, третья маска `[ДИЗ 0x52008B: mov dword ptr [ebp - 0x40], 0x3b0000]`: сидящий в технике для этого вопроса виден, в отличие от самой пули. Дверь «дойдёт ли пуля» снята с [`GameScene::ai_can_fire`] (у фабрики `sub_5B71A0` её нет): «прицелен» у ИИ отвечает цена+патроны, а вопрос линии в полном объёме — свойство [`Self::r6_line`] и кандидатов [`Self::line_bodies_for_shot`], которыми живёт отказ на тело внутри `attack::resolve_pull`. Краснеет на реализации, где широкую кандидатку сузили до `0x10000`: пассажир перестал бы мешать линии, а он обязан быть виден и пешим, и сидящим в носителе.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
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

/// «Джоб один раз говорит фразу, когда даёшь ему дробовик». Идёт настоящим кадром ([`GpuScene::tick`]), а не прямым вызовом [`GameScene::check_weapon_voices`]: проверяется и то, что кадр её вообще зовёт. Наблюдаемое без звукового устройства — [`sound::SoundBridge::voice_log`], хвост запущенных реплик банка.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_shotgun_in_the_hand_makes_its_owner_say_so_exactly_once() {
    let mut scene = real_h_house();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let frame = |scene: &mut GameScene| {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(16), &mut ctx);
    };

    // Кадр до всякой выдачи: карта грузится с чьим-то оружием в руках, и если бы фраза шла от ЗАГРУЗКИ, а не от смены активного предмета, она уже прозвучала бы.
    frame(&mut scene);
    let before = scene.audio.sound.voice_log().len();

    // Тело стороны игрока, чья звуковая схема несёт строку `got shotgun`.
    let body = scene
        .body_numbers()
        .find(|index| {
            let placement = scene.body(*index);
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && scene
                    .voices
                    .schemes
                    .cue(&placement.sys_name, sound::EVENT_GOT_SHOTGUN)
                    .is_some()
        })
        .expect("h_house ставит на карту бойца игрока с озвученной схемой");

    // `briggit` — шипнутый ствол калибра `1.8`, то есть ровно первая ветка `sub_5805B0`.
    assert_eq!(
        scene
            .level
            .item_tables
            .weapons
            .get("briggit")
            .map(|weapon| weapon.caliber),
        Some("1.8".parse().unwrap()),
        "если калибр `briggit` изменился, тест проверяет не ту ветку"
    );
    let hands = crate::logic::death::Group::Hands.range(scene.body(body).inventory.slot_count());
    scene.body_mut(body).inventory.place(
        hands.start,
        carried::Carried::Weapon {
            weapon: "briggit".to_owned(),
            ammo: None,
            rounds: None,
        },
    );
    scene.body_mut(body).fast_access = false;

    frame(&mut scene);
    let said: Vec<String> = scene.audio.sound.voice_log()[before..].to_vec();
    assert_eq!(
        said.len(),
        1,
        "ровно одна реплика за кадр, в котором ствол попал в руку: {said:?}"
    );
    assert!(
        said[0].starts_with("sounds/units/"),
        "реплика тела берётся из `Scripts/species/sounds.txt`: {said:?}"
    );
    let scheme_names = scene
        .voices
        .schemes
        .cue(&scene.body(body).sys_name, sound::EVENT_GOT_SHOTGUN)
        .expect("строка схемы")
        .names;
    assert!(
        scheme_names
            .iter()
            .any(|name| said[0] == sound::unit_variant_path(name)),
        "прозвучал файл строки `got shotgun` этой схемы: {said:?} из {scheme_names:?}"
    );

    // «Один раз» — бит на теле: следующие кадры молчат, хотя ствол в руке всё тот же.
    for _ in 0..3 {
        frame(&mut scene);
    }
    assert_eq!(
        scene.audio.sound.voice_log().len(),
        before + 1,
        "фраза про оружие говорится один раз за жизнь тела на карте"
    );
    assert_eq!(
        scene.body(body).said_weapon_voices,
        1,
        "взведён бит 0 -- ветка дробовика `test cl, 1`"
    );
}

/// Два преобразования, ради которых существует [`GameScene::shot_from_rear`]. Сам предикат закреплён в тестах `logic::facing`; здесь проверяется, что МЕСТО ВЫСТРЕЛА отдаёт ему верное. Каждое утверждение падает на своей ошибке: (1) перепутанные `muzzle`/`aim` (направление пошло бы цель → стрелок, и каждый выстрел в лицо считался бы выстрелом в спину); (2) потерянный `.to_radians()` (`120` градусов отвечает «не со спины», `120` РАДИАН — наоборот: `cos(120°) = -0.5` против `cos(120 rad) = +0.81`); (3) потерянная нормализация (последняя пара: та же геометрия отвечает иначе, когда в член `z * z` подана мировая дельта, а не единичное направление).
#[test]
fn the_rear_flag_runs_muzzle_to_aim_in_degrees_and_on_a_unit_direction() {
    // Курс `0` — часовой `logic::facing`: тело смотрит вдоль -Y.
    let target = Vec3::new(0.0, 0.0, 0.0);
    let from_behind = Vec3::new(0.0, 5.0, 0.0);
    let from_the_front = Vec3::new(0.0, -5.0, 0.0);
    assert!(GameScene::shot_from_rear(0.0, from_behind, target));
    assert!(!GameScene::shot_from_rear(0.0, from_the_front, target));

    // Градусы, не радианы.
    assert!(
        !GameScene::shot_from_rear(120.0, from_behind, target),
        "at 120 DEGREES the body has turned away from that line; only reading the number as \
             radians makes this a back shot"
    );

    // Единичное направление, не мировая дельта: стрелок в 5 юнитах позади и в 4 выше.
    let steeply_behind = Vec3::new(0.0, 5.0, 4.0);
    assert!(
        GameScene::shot_from_rear(0.0, steeply_behind, target),
        "normalized this is dot 0.781 against z*z 0.390 -- a back shot; unnormalized it would \
             be dot 5 against z*z 16 and answer the opposite"
    );
}

/// `sub_577A20`: смена отношения ИГРОКА к группе уходит всем сущностям группы оповещением `0x23` по их собственным шинам; смена между чужими фракциями не шлёт ничего.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_player_relation_change_dispatches_the_label_repaint_to_the_whole_group() {
    let mut scene = real_h_house();
    let (_, name) = a_subteam_of(&scene);
    let group = scene.subteam_walk(&name);
    assert!(!group.is_empty());
    scene.debug_drain_bus_log();
    scene.set_alignment(alignment::PLAYER_FACTION, &name, alignment::Relation::Enemy);
    let mut repaints: Vec<usize> = scene
        .debug_drain_bus_log()
        .iter()
        .filter(|dispatch| {
            dispatch.bus == BusKind::Entity
                && dispatch.code == EntityEvent::FACTION_LABEL_REPAINT.raw()
        })
        .map(|dispatch| dispatch.sender.expect("у шины сущности есть отправитель"))
        .collect();
    repaints.sort_unstable();
    let mut expected = group;
    expected.sort_unstable();
    assert_eq!(
        repaints, expected,
        "оповещение 0x23 дошло не ровно до группы {name}"
    );

    // Смена между ДВУМЯ ЧУЖИМИ фракциями игрока не трогает: хвост `sub_577D30` срабатывает только на `"player"`.
    scene.debug_drain_bus_log();
    scene.set_alignment("samlee", "bar_guard", alignment::Relation::Enemy);
    assert!(
        scene
            .debug_drain_bus_log()
            .iter()
            .all(|dispatch| dispatch.code != EntityEvent::FACTION_LABEL_REPAINT.raw()),
        "чужая смена отношения разослала 0x23"
    );
}

/// `sub_5A44A0` на настоящем уровне: долетевший выстрел поднимает «в меня стреляли» у цели и у каждого тела в `NEAR_MISS_RADIUS` от попадания, запоминает клетку СТРЕЛКА и самого стрелка не трогает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_landing_shot_raises_the_shot_at_flag_on_the_bodies_near_it() {
    let mut scene = real_level(ASSAULT_LEVEL);
    // Номер тела — номер слота реестра, первый выдаваемый слот — `1` (`{ДИЗ 0x516EB7: mov eax, 1}`).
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
    // Радиус — движка, и он не «все»: шипнутый уровень шире пяти юнитов, так что кто-то должен остаться вне.
    assert!(
        scene
            .bodies()
            .any(|(_, placement)| placement.shot_at_from.is_none()),
        "a 5.0-unit radius that caught the whole level would not be a radius"
    );
}

/// `sub_596A40` на настоящем уровне: заметив врага, предупреждаются СОЮЗНИКИ в `ALERT_RADIUS` и никто больше — ни другая сторона, ни вызывающий.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn spotting_an_enemy_reports_it_to_the_allies_within_the_alert_radius() {
    let mut scene = real_level(ASSAULT_LEVEL);
    // Тело с наибольшим числом соседей своей стороны, чтобы у рассылки была аудитория.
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
    // И это РАДИУС, а не объявление на всю сторону.
    assert!(
        scene.bodies().any(|(index, placement)| index != speaker
            && turn::side_of_team(&placement.team) == speaker_side
            && placement.reported_enemy_at.is_none()),
        "a 22.0-unit radius that reached every ally on a shipped level would not be a radius"
    );
}

/// Прочерк — штатное значение колонок эффектов, и он молчит так же, как пустая колонка; без этой ветки `"-"` стал бы искомым ключом системы.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_dashed_effect_column_plays_nothing_through_the_scene() {
    let mut scene = real_level("h_sandbox");
    scene.play_body_hit_effect("-", [10.0, 10.0, 1.0], [11.0, 10.0, 1.0]);
    scene.play_body_hit_effect("", [10.0, 10.0, 1.0], [11.0, 10.0, 1.0]);
    scene.play_tracer_effect("-", [0.0; 3], [1.0; 3]);
    assert!(scene.debug_effect_systems().is_empty());
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn without_cheats_the_bullet_wounds_and_the_god_key_shields_only_while_on() {
    // Читы порта — только в режиме разработчика ([`crate::core::dev_mode`]).
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let before = scene
        .body(fighter)
        .health
        .expect("у бойца есть пул ОЗ")
        .current;

    // Регресс обычного пути: без читов пуля отнимает ОЗ по-настоящему.
    scene.apply_bullet_arrival(0, cheat_bullet(fighter, 1), "");
    let wounded = scene.body(fighter).health.expect("боец жив").current;
    assert_eq!(wounded, before - 1, "без читов урон проходит");

    // `Q`: неуязвимость ВКЛ — урон считается честно, зажим стоит на итоге.
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert!(
        scene.debug.god_teams.contains(squad::PLAYER_TEAM),
        "нажатие Q обязано взвести дверь sandbox god"
    );
    scene.apply_bullet_arrival(0, cheat_bullet(fighter, before), "");
    let health = scene.body(fighter).health.expect("бог не снимает тело");
    assert_eq!(health.current, 1, "защищённое тело не падает ниже 1 ОЗ");

    // `Q` ещё раз: выкл — снова раним до смерти. Смерть СНИМАЕТ тело из списка, поэтому наблюдаем её снятием записи, а не чтением пула.
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert!(
        !scene.debug.god_teams.contains(squad::PLAYER_TEAM),
        "повторное Q обязано снять неуязвимость"
    );
    scene.apply_bullet_arrival(0, cheat_bullet(fighter, 1), "");
    assert!(
        scene.is_gone(fighter),
        "после выключения чита смертельная пуля добивает"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_health_key_sets_999_over_the_native_max_and_touches_living_squad_only() {
    // Читы порта — только в режиме разработчика ([`crate::core::dev_mode`]).
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    scene.debug_set_body_health(fighter, 3);
    let enemy = scene
        .body_numbers()
        .find(|&number| {
            scene
                .try_body(number)
                .is_some_and(|body| body.team == "enemy" && body.health.is_some())
        })
        .expect("h_sandbox сажает сторону enemy");
    let enemy_before = scene.body(enemy).health.expect("у врага есть ОЗ");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);

    scene.on_event(key_event(KeyCode::KeyA, true), &mut ctx);

    let health = scene.body(fighter).health.expect("пул на месте");
    assert_eq!(health.current, CHEAT_HP, "A обязана поставить 999");
    assert_eq!(
        health.max, CHEAT_HP,
        "потолок поднимается вместе с запасом: иначе первая же пуля зажимает 999 обратно к родному максимуму (живой лог 05.09: hp 999 -> 20)"
    );
    // Запас держится: пуля честно отнимает и НЕ зажимается к родному потолку.
    scene.apply_bullet_arrival(0, cheat_bullet(fighter, 9), "");
    let health = scene.body(fighter).health.expect("боец жив");
    assert_eq!(
        health.current,
        CHEAT_HP - 9,
        "урон виден на фоне запаса, запас не сгорает"
    );
    assert_eq!(
        scene.body(enemy).health.expect("враг жив"),
        enemy_before,
        "чужая сторона не тронута"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_health_cheat_counts_only_living_squad_bodies_with_a_pool() {
    let mut scene = real_level("h_sandbox");
    assert_eq!(
        scene.debug_cheat_squad_health(CHEAT_HP),
        scene
            .body_numbers()
            .filter(|&number| {
                scene.try_body(number).is_some_and(|body| {
                    body.team == squad::PLAYER_TEAM
                        && !body.is_gone()
                        && body.health.is_some_and(|health| !health.is_dead())
                })
            })
            .count(),
        "задеты только живые бойцы отряда с пулом здоровья"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_mp_key_sets_999_is_spendable_and_the_next_side_turn_restores_natively() {
    // Читы порта — только в режиме разработчика ([`crate::core::dev_mode`]).
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let native = scene
        .body(fighter)
        .movement
        .as_ref()
        .map(|movement| movement.turn_start_mp)
        .expect("у бойца есть снимок хода");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);

    scene.on_event(key_event(KeyCode::KeyO, true), &mut ctx);
    assert_eq!(
        scene.body(fighter).current_mp,
        Some(CHEAT_MP),
        "O ставит 999"
    );

    // С 999 очками боец РЕАЛЬНО тратит: штатный подбор вещи списывает свою цену из читового баланса (та же дверь spend_mp, что у ходьбы).
    let victim = scene
        .body_numbers()
        .find(|&number| {
            number != fighter
                && scene.try_body(number).is_some_and(|body| {
                    !body.is_gone()
                        && body
                            .inventory
                            .iter_group(crate::logic::death::Group::Everything)
                            .count()
                            > 0
                })
        })
        .expect("h_sandbox сажает кого-то с вещами");
    let where_it_fell = scene.body(victim).position;
    scene.retire_dead_body(victim, false, None);
    scene.body_mut(fighter).position = where_it_fell;
    let outcome = scene.debug_pick_up_from_ground(fighter);
    let PickUp::Taken { cost, .. } = outcome else {
        panic!("вещь под ногами обязана подняться, а не дать {outcome:?}");
    };
    assert!(
        (1..CHEAT_MP).contains(&cost),
        "цена подъёма -- разумное число очков, а не {cost}"
    );
    assert_eq!(
        scene.body(fighter).current_mp,
        Some(CHEAT_MP - cost),
        "ход живёт с 999 очками: цена списана честно"
    );

    // «На ход»: начало хода стороны переписывает баланс родным снимком.
    scene.begin_side_turn(turn::Side::Player);
    assert_eq!(
        scene.body(fighter).current_mp,
        Some(native),
        "следующий ход восстанавливается по-родному, а не оставляет 999"
    );
    assert_ne!(native, CHEAT_MP, "родной запас хода не равен читовому");
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_items_key_gives_a_set_and_a_single_name_and_skips_garbage() {
    // Читы порта — только в режиме разработчика ([`crate::core::dev_mode`]).
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let backpack = |scene: &GameScene| {
        scene
            .body(fighter)
            .inventory
            .iter_group(crate::logic::death::Group::Backpack)
            .map(|(slot, _)| slot)
            .collect::<Vec<_>>()
    };
    let before = backpack(&scene);
    let purse_before = scene.trade.purse.amount();
    let path = std::env::temp_dir().join(format!("kdr75_cheats_{}.txt", std::process::id()));
    std::fs::write(
        &path,
        "notebook\nmoney500\namc4\n# закомментировано -- не выдаётся\n\nno_such_item_xyz\n",
    )
    .expect("временный cheats.txt записан");
    scene.debug_set_cheats_path(Some(path.clone()));

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::KeyD, true), &mut ctx);

    let carried: Vec<&crate::logic::carried::Carried> = scene
        .body(fighter)
        .inventory
        .iter_group(crate::logic::death::Group::Backpack)
        .map(|(_, item)| item)
        .collect();
    assert!(
        carried.iter().any(
            |item| matches!(item, crate::logic::carried::Carried::Key(name) if name == "notebook")
        ),
        "набор notebook разрешён дверью спавна рюкзаков и лежит в рюкзаке: {carried:?}"
    );
    assert!(
        carried.iter().any(|item| item.sys_name() == Some("amc4")),
        "одиночное имя ушло скриптовой дверью give и лежит в рюкзаке: {carried:?}"
    );
    // Нога money у набора — СЧЁТЧИК КОШЕЛЬКА отряда (`sub_628CB0`/`sub_628CE0`): bring-скан читает только кошелёк, предметом в рюкзаке денег нет.
    assert_eq!(
        scene.trade.purse.amount(),
        purse_before + 500,
        "набор money500 обязан пополнить кошелёк, а не рюкзак"
    );
    assert!(
        !carried
            .iter()
            .any(|item| matches!(item, crate::logic::carried::Carried::Money(_))),
        "деньги не должны лежать в рюкзаке предметом: {carried:?}"
    );
    assert_eq!(
        backpack(&scene).len(),
        before.len() + 2,
        "мусорное имя и комментарий ничего не добавили"
    );
    let _ = std::fs::remove_file(&path);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_items_key_creates_a_template_when_the_file_is_absent() {
    // Читы порта — только в режиме разработчика ([`crate::core::dev_mode`]).
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let backpack_count = |scene: &GameScene| {
        scene
            .body(fighter)
            .inventory
            .iter_group(crate::logic::death::Group::Backpack)
            .count()
    };
    let before = backpack_count(&scene);
    let path = std::env::temp_dir().join(format!("kdr75_template_{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&path);
    scene.debug_set_cheats_path(Some(path.clone()));

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    // Паники быть не должно: файла нет — шаблон создан, рюкзак пуст.
    scene.on_event(key_event(KeyCode::KeyD, true), &mut ctx);

    let template = std::fs::read_to_string(&path).expect("шаблон создан нажатием D");
    assert!(
        template.contains("# notebook") && template.contains("# money500"),
        "в шаблоне два закомментированных примера владельца"
    );
    assert_eq!(
        backpack_count(&scene),
        before,
        "создание шаблона само по себе ничего не выдаёт"
    );
    // Повторное нажатие перечитывает созданный файл: всё закомментировано — тихо.
    scene.on_event(key_event(KeyCode::KeyD, true), &mut ctx);
    assert_eq!(backpack_count(&scene), before);
    let _ = std::fs::remove_file(&path);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_cheat_keys_are_dead_while_a_screen_is_open() {
    // Читы порта — только в режиме разработчика ([`crate::core::dev_mode`]).
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.debug_set_body_health(fighter, 3);
    let health_before = scene.body(fighter).health;
    let mp_before = scene.body(fighter).current_mp;

    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(
        scene.ui.screens.current().screen_name(),
        Some("InventoryScreen"),
        "инвентарь открыт"
    );
    for code in [KeyCode::KeyQ, KeyCode::KeyA, KeyCode::KeyO, KeyCode::KeyD] {
        scene.on_event(key_event(code, true), &mut ctx);
    }
    assert!(
        scene.debug.god_teams.is_empty(),
        "под открытым экраном Q не взводит бога"
    );
    assert_eq!(scene.body(fighter).health, health_before, "A не дошла");
    assert_eq!(scene.body(fighter).current_mp, mp_before, "O не дошла");

    // Первый Esc закрывает экран, и только после этого мир слышит читы.
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.ui.screens.current().screen_name(), None);
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert!(scene.debug.god_teams.contains(squad::PLAYER_TEAM));
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_cheat_keys_are_dead_while_the_journal_is_open() {
    // Читы порта — только в режиме разработчика ([`crate::core::dev_mode`]).
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.debug_set_body_health(fighter, 3);
    let health_before = scene.body(fighter).health;
    let mp_before = scene.body(fighter).current_mp;

    scene.on_event(key_event(KeyCode::KeyJ, true), &mut ctx);
    assert_eq!(
        scene.ui.screens.current().screen_name(),
        Some("JournalScreen"),
        "журнал открыт"
    );
    for code in [KeyCode::KeyQ, KeyCode::KeyA, KeyCode::KeyO, KeyCode::KeyD] {
        scene.on_event(key_event(code, true), &mut ctx);
    }
    assert!(
        scene.debug.god_teams.is_empty(),
        "под журналом Q не взводит бога"
    );
    assert_eq!(scene.body(fighter).health, health_before, "A не дошла");
    assert_eq!(scene.body(fighter).current_mp, mp_before, "O не дошла");

    // Esc закрывает журнал, и только после этого мир слышит читы.
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.ui.screens.current().screen_name(), None);
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert!(scene.debug.god_teams.contains(squad::PLAYER_TEAM));
}

/// Полка окна банкомата РИСУЕТ деньги и отдаёт их КЛИКОМ по полке — вход, которым игрок уносит содержимое. Состояние (`storebox` = `money(1000)`, ожидание `box` харнесса) было зелёным, а окно у владельца ПУСТОЕ: [`crate::logic::slots::footprint`] отвечал `None` для `Carried::Money`, [`crate::logic::slot_view::SlotLayout`] уводил предмет в overflow, ни иконки, ни клика не существовало. У оригинала вид предмета (`SEItemView`, `sub_4834C0`) занимает свою ячейку всегда: нет картинки — рисуется `wrong_image.tga` [аннотация 0x4834C0], полка предметов не теряет. Краснел: иконки `equipment/money` в кадре нет, клик по полке нечем попасть, кошелёк не растёт.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_atm_shelf_draws_its_money_and_a_click_pays_it_into_the_purse() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let _hacker = a_player_hacker_at_the_atm(&mut scene, 61);

    assert!(scene.debug_click_object("bmachine"));
    assert_eq!(scene.current_screen(), Some("InventoryScreen"));

    // ВИДИМЫЙ слой: иконка денег в кадре окна. `box money(1000)` зелёный и без правки — он мерит состояние, а не картинку.
    let keys = scene.debug_interface_picture_keys();
    assert!(
        keys.iter().any(|key| key.contains("equipment/money")),
        "иконки денег нет в нарисованном кадре окна банкомата: {keys:?}"
    );
    let layout = scene
        .inventory_layout()
        .expect("экран открыт -- раскладка строится");
    let ground = layout
        .groups
        .iter()
        .find(|group| group.def.name == "S_GROUND")
        .expect("S_GROUND в раскладке инвентаря");
    assert_eq!(
        ground.items.len(),
        1,
        "money(1000) обязан стоять на полке окна, overflow {:?}",
        ground.overflow
    );
    assert!(
        ground.items[0].icon.contains("equipment/money"),
        "иконка полки -- money.tga, а не заглушка: {}",
        ground.items[0].icon
    );

    // КЛИК по полке — «клик взял»: деньги зачисляются в кошелёк отряда (`sub_52C360`), на курсор не ходят.
    let [left, top, right, bottom] = ground.items[0].rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(
        scene.inventory.held.is_none(),
        "деньги на курсоре не ходят (sub_52C360)"
    );
    assert_eq!(
        scene.debug_money(),
        1100,
        "кошелёк 100 + money(1000) с полки окна"
    );
    let keys = scene.debug_interface_picture_keys();
    assert!(
        !keys.iter().any(|key| key.contains("equipment/money")),
        "полка отдала предмет -- иконка ушла из кадра"
    );
}

/// Клик по ДЕНЬГАМ на полке пола листа персонажа зачисляет их в кошелёк отряда. Сценарий владельца: хакер стоит на трупе, нижняя полка листа показывает вещи и деньги жертвы, клик по деньгам «ничего не делает» — ветка пола [`Self::take_from_ground`] вешала деньги на курсор, а деньги (kind 64) не ходят на курсоре нигде: полки ящика и трупа платят в кошелёк (`sub_52C360`), пол замыкает тройку.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_click_on_plain_ground_shelf_money_pays_into_the_purse() {
    let mut scene = real_level("china_town");
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    scene.open_screen(crate::logic::screens::GameScreenState::None);

    let (_victim, victim_hex) = a_dead_victim_with_money_beside(&mut scene, 2651);
    assert!(scene.debug_teleport_body(hacker, victim_hex));
    scene.debug_select(hacker);
    scene.open_screen(crate::logic::screens::GameScreenState::Inventory);
    // Кадр интерфейса: таблица слотов грузится лениво (так делает и рендер).
    let _ = scene.debug_interface_picture_keys();
    let layout = scene
        .inventory_layout()
        .expect("лист открыт -- раскладка строится");
    let ground = layout
        .groups
        .iter()
        .find(|group| group.def.name == "S_GROUND")
        .expect("S_GROUND в раскладке инвентаря");
    let money = ground
        .items
        .iter()
        .find(|item| item.icon.contains("equipment/money"))
        .expect("деньги жертвы стоят на полке пола (радиус 2.0, KDR-106)");
    let [left, top, right, bottom] = money.rect;
    let before = scene.debug_money();
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);

    assert_eq!(
        scene.debug_money(),
        before + 500,
        "клик по деньгам полки пола платит в кошелёк отряда (sub_52C360)"
    );
    assert!(scene.inventory.held.is_none(), "деньги на курсоре не ходят");
    assert!(
        !scene
            .debug_ground_descriptions()
            .iter()
            .any(|item| item.contains("money")),
        "взятые деньги с пола ушли"
    );
}
