//! Тесты сцены: прочее.

use super::*;

#[test]
fn projects_serialized_object_placement_before_non_commuting_shared_root_world() {
    let placement_world = Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 4.0, 5.0, 6.0, 1.0,
    ]);
    // Shared assets often contain this coordinate-system conversion at their root.  Applying
    // the serialized placement after it would leave the placement translation unconverted.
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

// -- `R9`: узел пакета Б на маске — `sub_5882C0`, гейт ранга покупки ----------------------

/// Открыть прилавок `doshi` (у него есть товар; у `toru` прилавок пуст —
/// `crates/harness/scenarios/trade_round.kdr`) и выбрать покупателя с пустым кошельком
/// выше отказа по деньгам.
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
    scene.selected = Some(buyer);
    scene.purse.set(1_000_000);
}

/// Отказ гейта ранга — единственная строка покупки, которую оригинал несёт в ЛЕНТУ
/// (`no_rank` из str_res). Позитивная строка «куплено за …» была портовской отсебятиной
/// и ушла в stderr (`tech_note`), так что успех здесь проверяют кошельком.
fn a_rank_refusal(scene: &GameScene) -> bool {
    let no_rank = scene.strings.get("no_rank").to_owned();
    scene
        .debug_messages()
        .iter()
        .any(|message| *message == no_rank)
}

/// **`R9` (`sub_5882C0`): гейт ранга покупки читает ранг тела `player` ИЗ ОТРЯДА, а не у
/// выделенного.** `[ДИЗ 0x5882CB]` — обход `(0x100, 4, 0x3B0000)`, `[ДИЗ 0x5882F4..0x588317]`
/// — сравнение имени с `"player"`.
///
/// ⛔ КРАСНЕЕТ на прежней реализации (ранг выделенного): выделенный с рангом `-1000` получил
/// бы отказ `no_rank`, хотя тело `player` в отряде рангом `999` покупку разрешает.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_buy_rank_gate_reads_the_player_body_of_the_squad_not_the_selection() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    let mut squad: Vec<usize> = scene
        .bodies()
        .filter(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .take(2)
        .collect();
    assert_eq!(squad.len(), 2, "на china_town стоят люди");
    let (player, chosen) = (squad.remove(0), squad.remove(0));
    scene.entities.set_team(player, registry::TEAM_PLAYER_SQUAD);
    scene.entities.set_team(chosen, registry::TEAM_PLAYER_SQUAD);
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
        scene.purse.amount() < 1_000_000,
        "и кошелёк реально уменьшился"
    );
}

/// **`R9` (`sub_5882C0`, хвост): в отряде НЕТ тела `player` — гейт ранга СНИМАЕТСЯ.**
/// `[ДИЗ 0x588346: if (v1 == nullptr) return v9 <= 0xFFFF]`; у порта та же семантика живёт
/// в [`crate::logic::trade::rank_allows`] (`unwrap_or(0xFFFF)`).
///
/// ⛔ КРАСНЕЕТ на прежней реализации: ранг выделенного (`-1000`) дал бы отказ.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_squad_without_a_player_body_never_refuses_the_rank_gate() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    let chosen = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на china_town стоят люди");
    scene.entities.set_team(chosen, registry::TEAM_PLAYER_SQUAD);
    scene.body_mut(chosen).rank = -1000;

    a_doshi_counter(&mut scene, chosen);
    scene.trade_buy();

    assert!(
        !a_rank_refusal(&scene),
        "без тела `player` в отряде ранг не отказывает: {:#?}",
        scene.debug_messages()
    );
    assert!(
        scene.purse.amount() < 1_000_000,
        "покупка реально прошла: кошелёк уменьшился (строку «куплено» порт больше в ленту              не пишет)"
    );
}

/// W1 ≙ `sub_5888C0`: отказ покупки по деньгам играет cue 26 (`logic_denied` →
/// `interface/j_update`) вместе с сообщением `no_money`.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_money_refusal_sounds_logic_denied() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    let buyer = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на china_town стоят люди");
    a_doshi_counter(&mut scene, buyer);
    scene.purse.set(0); //_money: кошелёк пуст, цена положительна -- отказ
    let before = scene.debug_ui_cue_log().len();
    scene.trade_buy();
    let refusal = scene.strings.get("no_money").to_owned();
    assert!(
        scene.messages.contains(&refusal),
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

/// W1 ≙ `sub_588B00`: продажа НЕПУСТОГО прилавка играет cue 22 (`sell_to_trader` →
/// `interface/sell`); пустой прилавок — тишина (его `trade_sell` отработал ранним
/// выходом, как «if the area was not empty» оригинала).
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_sale_sounds_sell_to_trader_and_an_empty_counter_stays_silent() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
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
    scene.trade_counter.push(CounterLot {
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

/// **Замер владельца: «Джоб один раз говорит фразу, когда даёшь ему дробовик».**
///
/// Ведётся настоящим кадром игры ([`GpuScene::tick`]), а не вызовом
/// [`GameScene::check_weapon_voices`] напрямую: проверять надо в том числе то, что кадр её
/// вообще зовёт. Наблюдаемое без звукового устройства — [`sound::SoundBridge::voice_log`],
/// хвост запущенных реплик банка.
#[test]
fn a_shotgun_in_the_hand_makes_its_owner_say_so_exactly_once() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

    // Кадр до всякой выдачи: карта грузится с чьим-то оружием в руках, и если бы фраза шла от
    // ЗАГРУЗКИ, а не от смены активного предмета, она бы уже прозвучала.
    frame(&mut scene);
    let before = scene.sound.voice_log().len();

    // Тело стороны игрока, чья звуковая схема несёт строку `got shotgun`.
    let body = scene
        .body_numbers()
        .find(|index| {
            let placement = scene.body(*index);
            turn::side_of_team(&placement.team) == Some(turn::Side::Player)
                && scene
                    .sound_schemes
                    .cue(&placement.sys_name, sound::EVENT_GOT_SHOTGUN)
                    .is_some()
        })
        .expect("h_house ставит на карту бойца игрока с озвученной схемой");

    // `briggit` — шипнутый ствол калибра `1.8`, то есть ровно первая ветка `sub_5805B0`.
    assert_eq!(
        scene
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
    let said: Vec<String> = scene.sound.voice_log()[before..].to_vec();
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
        .sound_schemes
        .cue(&scene.body(body).sys_name, sound::EVENT_GOT_SHOTGUN)
        .expect("строка схемы")
        .names;
    assert!(
        scheme_names
            .iter()
            .any(|name| said[0] == sound::unit_variant_path(name)),
        "прозвучал файл строки `got shotgun` этой схемы: {said:?} из {scheme_names:?}"
    );

    // «Один раз» — бит на теле. Следующие кадры молчат, хотя ствол в руке всё тот же.
    for _ in 0..3 {
        frame(&mut scene);
    }
    assert_eq!(
        scene.sound.voice_log().len(),
        before + 1,
        "фраза про оружие говорится один раз за жизнь тела на карте"
    );
    assert_eq!(
        scene.body(body).said_weapon_voices,
        1,
        "взведён бит 0 -- ветка дробовика `test cl, 1`"
    );
}

/// KI-1: `sub_577A20` -- смена отношения ИГРОКА к группе уходит всем сущностям группы
/// оповещением `0x23` по их собственным шинам; смена между чужими фракциями не шлёт ничего.
#[test]
fn a_player_relation_change_dispatches_the_label_repaint_to_the_whole_group() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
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

    // Смена между ДВУМЯ ЧУЖИМИ фракциями игрока не трогает: хвост `sub_577D30` срабатывает
    // только на `"player"`.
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

/// Прочерк — штатное значение колонок эффектов, и он обязан молчать так же, как пустая
/// колонка. Без этой ветки `"-"` стал бы искомым ключом системы.
#[test]
fn a_dashed_effect_column_plays_nothing_through_the_scene() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
    scene.play_body_hit_effect("-", [10.0, 10.0, 1.0], [11.0, 10.0, 1.0]);
    scene.play_body_hit_effect("", [10.0, 10.0, 1.0], [11.0, 10.0, 1.0]);
    scene.play_tracer_effect("-", [0.0; 3], [1.0; 3]);
    assert!(scene.debug_effect_systems().is_empty());
}

#[test]
fn the_items_key_gives_a_set_and_a_single_name_and_skips_garbage() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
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
    let purse_before = scene.purse.amount();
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
    scene.frame_size = (800, 600);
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
    // KDR-77-стык: money-нога набора -- СЧЁТЧИК КОШЕЛЬКА отряда (sub_628CB0/
    // sub_628CE0), bring-скан читает только кошелёк; предметом в рюкзаке денег нет.
    assert_eq!(
        scene.purse.amount(),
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

#[test]
fn the_items_key_creates_a_template_when_the_file_is_absent() {
    let Some(mut scene) = real_level("h_sandbox") else {
        return;
    };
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
    scene.frame_size = (800, 600);
    // ⛔ Паники быть не должно: файла нет -- шаблон создан, рюкзак пуст.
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
    // Повторное нажатие перечитывает созданный файл: всё закомментировано -- тихо.
    scene.on_event(key_event(KeyCode::KeyD, true), &mut ctx);
    assert_eq!(backpack_count(&scene), before);
    let _ = std::fs::remove_file(&path);
}

/// Полка окна банкомата обязана РИСОВАТЬ деньги и отдавать их КЛИКОМ по полке —
/// тот вход, которым игрок и уносит содержимое. Регресс 2026-09-06 (n.log 550): состояние
/// (`storebox` = `money(1000)`, ожидание `box` харнесса) было зелёным, а окно у владельца
/// ПУСТОЕ — [`crate::logic::slots::footprint`] отвечал `None` для `Carried::Money`,
/// [`crate::logic::slot_view::SlotLayout`] уводил предмет в overflow, и ни иконки, ни клика
/// не существовало. У оригинала вид предмета (`SEItemView`, `sub_4834C0`) занимает свою
/// ячейку всегда: нет картинки — рисуется `wrong_image.tga` [аннотация 0x4834C0], полка
/// предметов не теряет.
///
/// Красный ДО правки: иконки `equipment/money` в нарисованном кадре нет, клик по полке
/// нечем попасть, кошелёк не растёт.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_atm_shelf_draws_its_money_and_a_click_pays_it_into_the_purse() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let _hacker = a_player_hacker_at_the_atm(&mut scene, 61);

    assert!(scene.debug_click_object("bmachine"));
    assert_eq!(scene.current_screen(), Some("InventoryScreen"));

    // ВИДИМЫЙ слой: иконка денег в кадре окна. `box money(1000)` здесь зелёный и до правки --
    // он мерит состояние, а не картинку (урок этого дефекта).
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

    // КЛИК по полке -- «клик взял»: деньги зачисляются в кошелёк отряда (sub_52C360),
    // на курсор не ходят.
    let [left, top, right, bottom] = ground.items[0].rect;
    scene.click_inventory_slot((left + right) / 2, (top + bottom) / 2);
    assert!(
        scene.held_item.is_none(),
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

/// **КРАСНЫЙ до правки: клик по ДЕНЬГАМ на полке пола листа персонажа
/// зачисляет их в кошелёк отряда.** Сценарий владельца (скрин 2026-09-08): хакер
/// стоит на трупе, нижняя полка листа показывает вещи и деньги жертвы, клик по
/// деньгам «ничего не делает» — ветка пола [`Self::take_from_ground`] вешала
/// деньги на курсор, а деньги (kind 64) не ходят на курсоре нигде: полка ящика
/// и полка трупа платят в кошелёк (`sub_52C360`) — пол замыкает тройку.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_click_on_plain_ground_shelf_money_pays_into_the_purse() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    scene.open_screen(crate::logic::screens::GameScreenState::None);

    let (_victim, victim_hex) = a_dead_victim_with_money_beside(&mut scene, 2651);
    assert!(scene.debug_teleport_body(hacker, victim_hex));
    scene.debug_select(hacker);
    scene.open_screen(crate::logic::screens::GameScreenState::Inventory);
    // Кадр интерфейса: таблица слотов грузится лениво (то же делает рендер).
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
    assert!(scene.held_item.is_none(), "деньги на курсоре не ходят");
    assert!(
        !scene
            .debug_ground_descriptions()
            .iter()
            .any(|item| item.contains("money")),
        "взятые деньги с пола ушли"
    );
}
