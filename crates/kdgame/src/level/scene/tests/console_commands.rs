//! Команды консоли D2b (составы, id, здоровье, фракции, оружие, патроны, импланты, характеристики) на настоящих картах: каждая идёт через путь движка, а не мимо.
use super::*;
use crate::logic::carried::Carried;

/// Выполнить строку консоли и вернуть всё, что она напечатала.
fn run(scene: &mut GameScene, line: &str) -> String {
    // Читерские команды требуют режима разработчика (`console::commands::needs_developer_mode`).
    crate::core::dev_mode::set_thread_override(Some(true));
    scene.debug.console.lines.clear();
    scene.console_execute(line);
    scene.debug.console.lines.join("\n")
}

/// Число из заголовка состава («все NPC: 12»).
fn count_of(output: &str) -> usize {
    output
        .lines()
        .find(|line| line.starts_with("> "))
        .and_then(|_| output.lines().nth(1))
        .and_then(|header| header.rsplit(": ").next())
        .and_then(|number| number.trim().parse().ok())
        .unwrap_or_else(|| panic!("в выводе нет заголовка с числом: {output}"))
}

fn backpack(scene: &GameScene, body: usize) -> Vec<Carried> {
    scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Backpack)
        .map(|(_, item)| item.clone())
        .collect()
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn rosters_show_stable_ids_and_a_shared_name_must_be_given_by_id() {
    let mut scene = real_level("h_house");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let fighter_id = scene.body_id(fighter);

    let team = run(&mut scene, "team");
    assert!(
        team.contains(&fighter_id),
        "отряд называет id бойца: {team}"
    );

    let all = run(&mut scene, "all_npcs");
    let all_enemies = run(&mut scene, "all_enemies");
    let visible = run(&mut scene, "npcs");
    let visible_enemies = run(&mut scene, "enemies");
    assert!(count_of(&all) > 0, "на карте есть NPC: {all}");
    assert!(
        count_of(&all_enemies) <= count_of(&all)
            && count_of(&visible) <= count_of(&all)
            && count_of(&visible_enemies) <= count_of(&all_enemies),
        "составы вложены друг в друга: {all} / {all_enemies} / {visible} / {visible_enemies}"
    );
    assert!(
        count_of(&all_enemies) > 0,
        "на h_house есть враги: {all_enemies}"
    );

    // Одно скриптовое имя на двух телах: голое имя не угадывается, id — однозначен.
    let mut by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (number, body) in scene.bodies() {
        if !body.is_gone() && body.corpse.is_none() {
            by_name
                .entry(body.sys_name.clone())
                .or_default()
                .push(number);
        }
    }
    let (name, twins) = by_name
        .iter()
        .find(|(_, numbers)| numbers.len() >= 2)
        .expect("СТЕНД: на h_house есть тёзки (controller)");
    let ambiguous = run(&mut scene, &format!("pos {name}"));
    assert!(
        ambiguous.contains("носят") && ambiguous.contains(&format!("{name}#{}", twins[0])),
        "неоднозначное имя называет id тёзок: {ambiguous}"
    );
    let exact = run(&mut scene, &format!("pos {name}#{}", twins[1]));
    assert!(
        exact.contains("мировые координаты") && exact.contains(&format!("{name}#{}", twins[1])),
        "id даёт координаты именно этого тела: {exact}"
    );
    let wrong = run(&mut scene, &format!("pos zzz_nobody#{}", twins[0]));
    assert!(
        wrong.contains("ошибка"),
        "чужое имя при номере отвергается: {wrong}"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn kill_takes_the_shot_death_path_so_scripts_and_experience_see_it() {
    kdr112_reset();
    let mut house = real_level("h_sandbox");
    let Some(mut prison) = house.arrive_at_named_level("prison", None) else {
        panic!("prison must load as a named-level destination");
    };
    kdr112_settle(&mut prison, 200);
    let door = "door_entr_01";
    assert!(
        !prison.debug_door_state(door).expect("дверь есть").0,
        "СТЕНД: {door} закрыта до убийства мишени"
    );
    let gate = kdr112_body(&prison, "gate_1");
    let gate_id = prison.body_id(gate);
    let output = run(&mut prison, &format!("kill {gate_id}"));
    assert!(output.contains("убит"), "{output}");
    kdr112_run_frames(&mut prison, 5);
    kdr112_settle(&mut prison, 200);
    assert!(
        prison.debug_door_state(door).expect("дверь есть").0,
        "скриптовый триггер on_kill(gate_1) сработал и открыл {door}"
    );
    assert!(
        prison
            .try_body(gate)
            .is_none_or(|body| body.is_gone() || body.corpse.is_some()),
        "мишень мертва для всех проверок"
    );
    let again = run(&mut prison, &format!("kill {gate_id}"));
    assert!(again.contains("ошибка"), "второй раз убить нельзя: {again}");

    // Убийство засчитывается отряду: опыт и лента «Смерть».
    let victim = prison
        .bodies()
        .find(|(_, body)| {
            body.team != squad::PLAYER_TEAM
                && body.exp_for_kill > 0
                && !body.is_gone()
                && body.corpse.is_none()
        })
        .map(|(number, body)| (number, body.exp_for_kill))
        .expect("СТЕНД: на prison есть NPC с опытом за убийство");
    let experience = |scene: &GameScene| -> i32 {
        scene
            .experience_recipients()
            .iter()
            .filter_map(|&n| scene.try_body(n).and_then(|b| b.experience))
            .map(|e| e.exp)
            .sum()
    };
    let before = experience(&prison);
    let id = prison.body_id(victim.0);
    run(&mut prison, &format!("kill {id}"));
    assert!(
        experience(&prison) > before,
        "опыт за {id} (+{}) начислен отряду: {before} -> {}",
        victim.1,
        experience(&prison)
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn kill_takes_several_ids_and_kill_all_enemies_empties_the_enemy_roster() {
    kdr112_reset();
    let mut house = real_level("h_sandbox");
    let Some(mut prison) = house.arrive_at_named_level("prison", None) else {
        panic!("prison must load as a named-level destination");
    };
    kdr112_settle(&mut prison, 200);
    let enemies: Vec<String> = prison
        .bodies()
        .filter(|(number, body)| {
            body.team != squad::PLAYER_TEAM
                && !body.is_gone()
                && body.corpse.is_none()
                && prison.is_hostile_to_player(*number)
        })
        .map(|(number, _)| prison.body_id(number))
        .collect();
    assert!(enemies.len() >= 3, "СТЕНД: на prison хотя бы три врага");

    let output = run(
        &mut prison,
        &format!("kill {} {} нет_такого", enemies[0], enemies[1]),
    );
    assert_eq!(output.matches(" убит:").count(), 2, "{output}");
    assert!(output.contains("убито: 2"), "{output}");
    assert!(
        output.contains("ошибка: нет_такого"),
        "плохой id не мешает остальным: {output}"
    );

    let output = run(&mut prison, "kill_all_enemies");
    assert!(output.contains(" убит:"), "{output}");
    kdr112_run_frames(&mut prison, 5);
    assert_eq!(count_of(&run(&mut prison, "all_enemies")), 0);
    let again = run(&mut prison, "kill_all_enemies");
    assert!(again.contains("живых врагов на карте нет"), "{again}");
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn peace_and_war_rewrite_relations_like_the_script_verb_and_forgive_kills() {
    kdr112_reset();
    let mut house = real_level("h_sandbox");
    let Some(mut prison) = house.arrive_at_named_level("prison", None) else {
        panic!("prison must load as a named-level destination");
    };
    kdr112_settle(&mut prison, 200);
    let (faction, mate) = prison
        .bodies()
        .filter(|(number, body)| !body.subteam.is_empty() && prison.is_hostile_to_player(*number))
        .map(|(number, body)| (body.subteam.clone(), number))
        .next()
        .expect("СТЕНД: на prison есть враждебная фракция");
    let hostile = |scene: &GameScene| {
        scene
            .bodies()
            .filter(|(n, b)| b.subteam == faction && scene.is_hostile_to_player(*n))
            .count()
    };
    assert!(hostile(&prison) > 0);

    let output = run(&mut prison, &format!("peace {faction}"));
    assert!(output.contains("стало «нейтрально»"), "{output}");
    assert_eq!(hostile(&prison), 0, "после мира фракция не враждебна");
    assert!(
        kdr112_overrides().contains(&(
            "player".to_owned(),
            faction.clone(),
            alignment::Relation::Neutral
        )),
        "мир записан в журнал отношений кампании (повторится на следующих картах)"
    );
    let listing = run(&mut prison, "factions");
    assert!(
        listing
            .lines()
            .any(|line| line.contains(&faction) && line.contains("нейтрально")),
        "{listing}"
    );

    // Убийство рядового мирной фракции рождает рантайм-вражду (путь sub_575330) — мир её снимает.
    let id = prison.body_id(mate);
    run(&mut prison, &format!("kill {id}"));
    kdr112_run_frames(&mut prison, 5);
    let after_kill = hostile(&prison);
    run(&mut prison, &format!("peace {faction}"));
    assert_eq!(
        hostile(&prison),
        0,
        "peace снимает и вражду после убийства (была у {after_kill} тел)"
    );

    let output = run(&mut prison, &format!("war {faction}"));
    assert!(output.contains("стало «враг»"), "{output}");
    assert!(hostile(&prison) > 0, "после ссоры фракция враждебна");
    let bad = run(&mut prison, "war player");
    assert!(bad.contains("ошибка"), "{bad}");
    let bad = run(&mut prison, "peace no_such_faction");
    assert!(bad.contains("ошибка"), "{bad}");
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn life_ap_and_heal_raise_and_restore_standard_values() {
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let id = scene.body_id(fighter);
    let native = scene.body(fighter).health.expect("у бойца есть здоровье");

    run(&mut scene, "life on");
    let raised = scene.body(fighter).health.unwrap();
    assert_eq!((raised.current, raised.max), (CHEAT_HP, CHEAT_HP));
    run(&mut scene, "life on");
    run(&mut scene, "life off");
    let back = scene.body(fighter).health.unwrap();
    assert_eq!(
        back.max, native.max,
        "life off вернул СТАНДАРТНЫЙ максимум, а не 999 (повторный on не затёр память)"
    );
    assert!(back.current <= back.max && back.current > 0);

    scene.debug_set_body_health(fighter, 2);
    let output = run(&mut scene, &format!("heal {id}"));
    assert!(output.contains("-> "), "{output}");
    assert_eq!(scene.body(fighter).health.unwrap().current, native.max);
    scene.debug_set_body_health(fighter, 2);
    run(&mut scene, &format!("heal {id} 3"));
    assert_eq!(
        scene.body(fighter).health.unwrap().current,
        5,
        "heal на N очков"
    );

    let standard = scene
        .body(fighter)
        .movement
        .as_ref()
        .expect("у бойца есть движение")
        .turn_start_mp;
    run(&mut scene, "ap on");
    assert_eq!(scene.body(fighter).current_mp, Some(CHEAT_MP));
    scene.begin_side_turn(turn::Side::Player);
    assert_eq!(
        scene.body(fighter).current_mp,
        Some(CHEAT_MP),
        "ap on держится и в новом ходу"
    );
    run(&mut scene, "ap off");
    assert!(scene.body(fighter).current_mp.unwrap() <= standard);
    scene.begin_side_turn(turn::Side::Player);
    assert_eq!(
        scene.body(fighter).current_mp,
        Some(standard),
        "после ap off новый ход даёт стандартные очки"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn set_stat_changes_the_values_the_calculation_reads_for_good() {
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let id = scene.body_id(fighter);

    let listing = run(&mut scene, &format!("stats {id}"));
    for name in HERO_TRAIT_WIDGETS {
        assert!(listing.contains(name), "{name} в списке: {listing}");
    }
    let weight_before = scene.body(fighter).movement.as_ref().unwrap().max_weight;
    let output = run(&mut scene, &format!("set_stat strength 150 {id}"));
    assert!(output.contains("-> 150"), "{output}");
    assert_eq!(hero_trait_values(scene.body(fighter))[0], Some(150));
    assert!(
        scene.body(fighter).movement.as_ref().unwrap().max_weight > weight_before,
        "сила дошла до расчёта грузоподъёмности"
    );
    // «Навсегда»: не на ход.
    scene.begin_side_turn(turn::Side::Player);
    assert_eq!(hero_trait_values(scene.body(fighter))[0], Some(150));

    run(&mut scene, &format!("set_stat accuracy 7 {id}"));
    assert_eq!(
        hero_trait_values(scene.body(fighter))[3],
        Some(7),
        "можно и снизить"
    );
    run(&mut scene, &format!("set_stat dex 120 {id}"));
    assert_eq!(hero_trait_values(scene.body(fighter))[1], Some(120));
    run(&mut scene, &format!("set_stat hp 999 {id}"));
    let health = scene.body(fighter).health.unwrap();
    assert_eq!((health.current, health.max), (999, 999));

    let too_big = run(&mut scene, &format!("set_stat strength 1000 {id}"));
    assert!(too_big.contains("ошибка"), "{too_big}");
    let unknown = run(&mut scene, &format!("set_stat luck 5 {id}"));
    assert!(unknown.contains("ошибка"), "{unknown}");
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn item_lists_filter_and_give_commands_fill_the_backpack() {
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let id = scene.body_id(fighter);

    let all_guns = run(&mut scene, "guns");
    let energy = run(&mut scene, "guns energy");
    assert!(count_of(&energy) > 0 && count_of(&energy) < count_of(&all_guns));
    assert!(
        energy.lines().skip(2).all(|line| line.contains("/energy")),
        "фильтр по виду: {energy}"
    );
    let pistols = run(&mut scene, "guns pistol");
    assert!(pistols
        .lines()
        .skip(2)
        .all(|line| line.contains(" pistol/")));
    let by_caliber = run(&mut scene, "guns 0.6");
    assert!(by_caliber
        .lines()
        .skip(2)
        .all(|line| line.contains("кал 0.6")));

    let ammo = run(&mut scene, "ammo 0.6 standard");
    assert!(ammo.contains("standart_police_shell"), "{ammo}");
    let implants = run(&mut scene, "implants sight");
    assert!(implants.contains("ir_filter"), "{implants}");

    let before = backpack(&scene, fighter).len();
    let gun = run(&mut scene, &format!("give_gun amc4 {id}"));
    assert!(gun.contains("amc4"), "{gun}");
    let clip = run(&mut scene, &format!("give_ammo standard 0.6 {id}"));
    assert!(clip.contains("standart_police_shell"), "{clip}");
    let implant = run(&mut scene, &format!("give_implant ir_filter {id}"));
    assert!(implant.contains("ir_filter"), "{implant}");
    let things = backpack(&scene, fighter);
    assert_eq!(things.len(), before + 3, "{things:?}");
    assert!(things
        .iter()
        .any(|t| matches!(t, Carried::Weapon { weapon, .. } if weapon == "amc4")));
    assert!(things.iter().any(|t| matches!(
        t,
        Carried::Ammo { ammo, count: Some(n) } if ammo == "standart_police_shell" && *n > 1
    )));
    assert!(things
        .iter()
        .any(|t| matches!(t, Carried::Implant(name) if name == "ir_filter")));

    // Мусор — диагноз, ничего не выдано.
    for line in [
        format!("give_gun no_such_gun {id}"),
        format!("give_ammo standard 9.9 {id}"),
        format!("give_implant amc4 {id}"),
        "give_gun amc4 nobody#999".to_owned(),
    ] {
        assert!(run(&mut scene, &line).contains("ошибка"), "{line}");
    }
    assert_eq!(backpack(&scene, fighter).len(), before + 3);

    // `give ... to <id>` — прежняя команда с адресатом.
    run(&mut scene, &format!("give notebook to {id}"));
    assert!(backpack(&scene, fighter)
        .iter()
        .any(|t| matches!(t, Carried::Key(name) if name == "notebook")));
}

/// `money_set`/`money_add`: ровно N, прибавка с минусом не опускает ниже 0, мусор — ошибка без изменений; сумма переживает сейв и загрузку (кусок `logic_money`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn money_commands_set_and_add_the_squad_purse_and_it_survives_a_save() {
    super::save_content::fresh_process();
    super::save_content::probe_campaign();
    let mut scene = real_level("h_sandbox");
    quiet_after_load();

    let set = run(&mut scene, "money_set 1234");
    assert_eq!(scene.trade.purse.amount(), 1234);
    assert!(set.contains("деньги отряда: 1234"), "{set}");
    let added = run(&mut scene, "money_add 66");
    assert_eq!(scene.trade.purse.amount(), 1300);
    assert!(added.contains("1300 (было 1234)"), "{added}");
    run(&mut scene, "money_add -300");
    assert_eq!(scene.trade.purse.amount(), 1000, "минус убавляет");
    let floor = run(&mut scene, "money_add -5000");
    assert_eq!(scene.trade.purse.amount(), 0, "итог не ниже нуля: {floor}");

    for bad in [
        "money_set -1",
        "money_set abc",
        "money_add",
        "money_set 1 2",
    ] {
        let output = run(&mut scene, bad);
        assert!(output.contains("ошибка"), "{bad}: {output}");
        assert_eq!(scene.trade.purse.amount(), 0, "{bad} ничего не меняет");
    }

    run(&mut scene, "money_set 98765");
    let save = scene.snapshot().expect("сейв снимается");
    drop(scene);
    let restored = super::save_content::reopen_through_json(&save);
    assert_eq!(
        restored.trade.purse.amount(),
        98765,
        "деньги из консоли загрузились"
    );
}

/// `free_edit`: выключенный — лист персонажа как у оригинала (без очков «+» не поднимает, на потолке зрения 120 тоже); включённый — «+»/«−» сразу меняют настоящее значение без очков и выше потолка, вниз до 0 (здоровье до 1); изменения переживают сейв и загрузку. Щелчки — настоящие, по кнопкам листа.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn free_edit_lifts_the_ceilings_and_the_point_cost_and_the_values_survive_a_save() {
    use super::ui_hero_info::widget_center;
    use super::ui_textbox_scroll::hand_click;
    use crate::logic::levelup::{ACCURACY, HEALTH, SIGHT, STRENGTH};
    use crate::logic::screens::GameScreenState;
    super::save_content::fresh_process();
    super::save_content::probe_campaign();
    let mut scene = real_h_house();
    let mut ctx = crate::testkit::ctx();
    let hero = scene.world.selected.expect("вход на карту выделяет бойца");
    let id = scene.body_id(hero);
    let free_points = |scene: &GameScene| {
        scene
            .body(hero)
            .experience
            .expect("у героя есть опыт")
            .free_points
    };
    let max_of = |scene: &GameScene, index: usize| hero_max_trait_values(scene.body(hero))[index];
    let set_points = |scene: &mut GameScene, points: i32| {
        scene
            .body_mut(hero)
            .experience
            .as_mut()
            .expect("у героя есть опыт")
            .free_points = points;
    };
    let mut click = |scene: &mut GameScene, widget: &str| {
        scene.sync_in_game_screens();
        let (x, y) = widget_center(scene, "InventoryScreen", widget);
        hand_click(scene, &mut ctx, x, y);
        scene.sync_in_game_screens();
    };

    let off = run(&mut scene, "free_edit");
    assert!(
        off.contains("free_edit = выкл"),
        "по умолчанию выключено: {off}"
    );
    run(&mut scene, &format!("set_stat sight 120 {id}"));
    assert_eq!(max_of(&scene, SIGHT), Some(120), "зрение на потолке образа");
    scene.open_screen(GameScreenState::Inventory);

    // Выключено, очков нет: «+» силы ничего не делает.
    set_points(&mut scene, 0);
    let strength = max_of(&scene, STRENGTH).expect("сила есть");
    click(&mut scene, "strength_flash_plus");
    assert_eq!(max_of(&scene, STRENGTH), Some(strength));
    assert_eq!(scene.inventory.leveluper_temps, [0; 8]);
    // Выключено, очки есть, но зрение на потолке: «+» не поднимает.
    set_points(&mut scene, 5);
    click(&mut scene, "sight_flash_plus");
    assert_eq!(
        scene.inventory.leveluper_temps[SIGHT], 0,
        "потолок 120 держит"
    );
    // Обычная покупка за очки по-прежнему работает (временная прибавка).
    click(&mut scene, "strength_flash_plus");
    assert_eq!(scene.inventory.leveluper_temps[STRENGTH], 1);
    click(&mut scene, "strength_flash_minus");
    assert_eq!(scene.inventory.leveluper_temps[STRENGTH], 0);

    // Включено: без очков и выше потолка, значение настоящее сразу.
    set_points(&mut scene, 0);
    let on = run(&mut scene, "free_edit on");
    assert!(on.contains("free_edit = ВКЛ"), "{on}");
    assert!(
        run(&mut scene, "free_edit").contains("ВКЛ"),
        "без аргумента — показ"
    );
    click(&mut scene, "sight_flash_plus");
    click(&mut scene, "sight_flash_plus");
    assert_eq!(max_of(&scene, SIGHT), Some(122), "выше потолка 120");
    assert_eq!(hero_trait_values(scene.body(hero))[SIGHT], Some(122));
    click(&mut scene, "strength_flash_plus");
    assert_eq!(max_of(&scene, STRENGTH), Some(strength + 1));
    assert_eq!(free_points(&scene), 0, "очки не тратятся");
    assert_eq!(
        scene.inventory.leveluper_temps, [0; 8],
        "не временная прибавка"
    );

    // Вниз: до 0, здоровье до 1.
    run(&mut scene, &format!("set_stat accuracy 1 {id}"));
    click(&mut scene, "accuracy_flash_minus");
    assert_eq!(max_of(&scene, ACCURACY), Some(0));
    click(&mut scene, "accuracy_flash_minus");
    assert_eq!(max_of(&scene, ACCURACY), Some(0), "ниже нуля нельзя");
    run(&mut scene, &format!("set_stat hp 2 {id}"));
    click(&mut scene, "health_flash_minus");
    click(&mut scene, "health_flash_minus");
    let health = scene.body(hero).health.expect("здоровье");
    assert_eq!(
        (health.current, health.max),
        (1, 1),
        "максимум здоровья не ниже 1"
    );
    click(&mut scene, "health_flash_plus");
    assert_eq!(scene.body(hero).health.map(|h| h.max), Some(2));

    // Выключили — потолок снова держит, очков нет — «+» молчит.
    run(&mut scene, "free_edit off");
    click(&mut scene, "sight_flash_plus");
    assert_eq!(max_of(&scene, SIGHT), Some(122));
    assert_eq!(scene.inventory.leveluper_temps, [0; 8]);

    // Сейв и загрузка: значения настоящие.
    scene.open_screen(GameScreenState::None);
    let save = scene.snapshot().expect("сейв снимается");
    let name = scene.body(hero).sys_name.clone();
    drop(scene);
    let restored = super::save_content::reopen_through_json(&save);
    let body = restored.body(hero);
    assert_eq!(body.sys_name, name, "то же тело");
    let max = hero_max_trait_values(body);
    assert_eq!(max[SIGHT], Some(122));
    assert_eq!(max[STRENGTH], Some(strength + 1));
    assert_eq!(max[ACCURACY], Some(0));
    assert_eq!(max[HEALTH], Some(2));
    assert_eq!(body.experience.map(|e| e.free_points), Some(0));
}

/// `look`: камера летит к скрытому врагу (точка тела + метр), а он остаётся скрытым.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn look_flies_the_camera_to_a_hidden_body_without_revealing_it() {
    let mut scene = real_level("h_house");
    quiet_after_load();
    let hidden = scene
        .bodies()
        .map(|(number, _)| number)
        .find(|&number| {
            let body = scene.body(number);
            !body.is_gone() && body.corpse.is_none() && scene.fog_hides_body(number)
        })
        .expect("СТЕНД: на h_house есть скрытое туманом тело");
    let id = scene.body_id(hidden);
    let output = run(&mut scene, &format!("look {id}"));
    assert!(output.contains("камера на"), "{output}");
    let expected = glam::Vec3::from_array(scene.body(hidden).position) + glam::Vec3::Z;
    let target = scene
        .rig
        .camera
        .flight_target()
        .expect("камера летит к телу");
    assert!(
        (target - expected).length() < 0.01,
        "цель полёта {target:?} = грудь тела {expected:?}"
    );
    assert!(scene.fog_hides_body(hidden), "тело осталось скрытым");
    assert!(run(&mut scene, "look").contains("ошибка"));
}

/// «Полицейские истории»: доверие, служба и престиж — счётчики `a_system.act` ВЗ. Команды пишут их тем же писателем, что акт, и триггеры отвечают, как в игре: служба выше 25 — `trust_police_inc` (+1 доверие, служба = 10). Блок статистики `P` показывает их только у игры, где они есть.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn trust_service_and_prestige_commands_drive_the_power_of_law_counters() {
    let Some(base) = crate::test_support::paths::stock_dir()
        .filter(|dir| dir.join("Data").is_dir() && dir.join("PoLmis").is_dir())
    else {
        crate::testkit::skip::no_data("нет данных «Власти Закона» (KDR_STOCK_DIR) —");
        return;
    };
    kdr112_reset();
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load_debug(
        Rc::clone(&assets),
        "suburb",
        &DebugOptions::default(),
        &SystemConfig::default(),
    )
    .expect("suburb must load");
    // Кампания из одного `a_system.act` поставки: счётчики и триггеры службы те же, а сюжетные сцены карты не занимают очередь актов.
    let system = assets
        .read_bytes("Scripts/acts/a_system.act")
        .expect("в ВЗ есть a_system.act");
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![("a_system.act".to_owned(), system)],
    ));
    let counter = |name: &str| crate::level::scene::console::campaign_counter(name);

    let output = run(&mut scene, "trust 3");
    assert!(output.contains("trust:"), "{output}");
    assert_eq!(counter("trust"), Some(3));
    run(&mut scene, "trust +2");
    assert_eq!(counter("trust"), Some(5));
    run(&mut scene, "trust -1");
    assert_eq!(counter("trust"), Some(4));

    // Служба выше 25: скрипт сам поднимает доверие и сбрасывает службу на 10.
    run(&mut scene, "service 30");
    kdr112_run_frames(&mut scene, 10);
    assert_eq!(counter("trust"), Some(5), "trust_police_inc поднял доверие");
    assert_eq!(counter("police_state"), Some(10), "и сбросил службу на 10");

    run(&mut scene, "prestige 7");
    assert_eq!(counter("rank"), Some(7));
    let shown = run(&mut scene, "counter state_temp");
    assert!(shown.contains("state_temp = "), "{shown}");
    assert!(
        run(&mut scene, "counter no_such_counter").contains("нет"),
        "неизвестный счётчик называется"
    );

    // Звание: список, показ, назначение и сдвиг — поле, которое пишет `add_rank`.
    let list = run(&mut scene, "rank list");
    assert!(list.contains("звания ("), "{list}");
    let katy = scene
        .bodies()
        .find(|(_, body)| body.section == crate::logic::spawn::Section::People)
        .map(|(number, _)| number)
        .expect("СТЕНД: на suburb есть люди");
    let id = scene.body_id(katy);
    run(&mut scene, &format!("rank 3 {id}"));
    assert_eq!(scene.body(katy).rank, 3);
    run(&mut scene, &format!("rank +1 {id}"));
    assert_eq!(scene.body(katy).rank, 4);
    assert!(run(&mut scene, &format!("rank {id}")).contains("звание 4"));
    assert!(
        run(&mut scene, &format!("rank 999 {id}")).contains("ошибка"),
        "за пределами таблицы — отказ"
    );
    assert_eq!(scene.body(katy).rank, 4);

    let lines = scene.police_standing_lines().join("\n");
    assert!(lines.contains("Доверие: 5"), "{lines}");
    assert!(lines.contains("Служба: 10"), "{lines}");
    assert!(lines.contains("Престиж: 7"), "{lines}");
}

/// `exp`: показ, прибавка тем же начислением, что в игре (уровни и очки развития растут), установка вниз — только накопленный опыт; `team` — весь отряд.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn exp_shows_adds_and_sets_experience_through_the_game_writer() {
    let mut scene = real_level("h_house");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let id = scene.body_id(fighter);
    let before = scene.body(fighter).experience.expect("у бойца есть опыт");

    let shown = run(&mut scene, &format!("exp {id}"));
    assert!(shown.contains(&format!("опыт {}", before.exp)), "{shown}");

    run(&mut scene, &format!("exp +100000 {id}"));
    let raised = scene.body(fighter).experience.expect("опыт");
    assert_eq!(raised.exp, before.exp + 100_000);
    assert!(
        raised.level > before.level,
        "уровень вырос: {before:?} -> {raised:?}"
    );
    assert!(
        raised.free_points > before.free_points,
        "очки развития начислены"
    );

    run(&mut scene, &format!("exp 5 {id}"));
    let lowered = scene.body(fighter).experience.expect("опыт");
    assert_eq!(lowered.exp, 5);
    assert_eq!(lowered.level, raised.level, "уровень опыт вниз не отнимает");

    let team = run(&mut scene, "exp +10 team");
    assert!(team.contains(&id), "{team}");
    assert_eq!(scene.body(fighter).experience.map(|e| e.exp), Some(15));
    assert!(run(&mut scene, "exp abc").contains("ошибка"));
}

/// `unstick`: зависший объект слежения камеры держит ввод игрока ({ДАН} plaza_1 ВЗ после сцены `armada`: «действие в полёте» до сейва/лоада) — команда называет его и снимает; ввод свободен.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn unstick_releases_a_hung_camera_take_holding_the_players_input() {
    let mut scene = real_level("h_house");
    quiet_after_load();
    let fighter = squad_body(&scene);
    scene.build_camera_take(fighter, fighter);
    assert!(scene.activity_in_flight(), "СТЕНД: слежение держит ввод");
    let output = run(&mut scene, "unstick");
    assert!(
        output.contains("camera take of"),
        "снимок называет держателя: {output}"
    );
    assert!(
        output.contains("ввод заперт активностью: false"),
        "{output}"
    );
    assert!(!scene.activity_in_flight());
}

/// `objects` на яхте «Власти Закона» (`m_ship`, `PoLmis`): сюжетные пульт и двери помечены звёздочкой (`sscene_obj.txt` и `on_use` кампании), `look` по имени объекта наводит камеру, а не ищет тело.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn objects_lists_the_plot_doors_and_look_flies_to_an_object() {
    let Some(base) = crate::testkit::paths::stock_dir() else {
        crate::testkit::skip::no_data("KDR_STOCK_DIR");
        return;
    };
    let mut scene = GameScene::load(Rc::new(Assets::new(base)), "m_ship").expect("m_ship");
    let plot = run(&mut scene, "objects plot");
    for name in ["console_02", "door54", "door50", "door0902", "door56"] {
        assert!(
            plot.lines()
                .any(|line| line.starts_with('★') && line.contains(&format!(" {name} "))),
            "{name} не помечен сюжетным:\n{plot}"
        );
    }
    assert!(
        !plot.contains("console_03"),
        "console_03 сценарий не слушает:\n{plot}"
    );
    let doors = run(&mut scene, "objects door5");
    assert!(doors.contains("door54"), "{doors}");
    assert!(doors.contains("дверь"), "подпись вида из str_res: {doors}");
    let look = run(&mut scene, "look console_02");
    assert!(look.contains("камера на объект console_02"), "{look}");
    assert!(run(&mut scene, "look no_such_thing_xyz").contains("тоже нет"));
    crate::core::dev_mode::set_thread_override(None);
}

/// YOLO «подписи объектов по Tab» на яхте: под зажатым Tab с галкой перечень есть и пульт сюжета в нём помечен; без галки или без Tab — нет; отпущенный Tab сбрасывает перечень.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn tab_labels_map_objects_when_the_yolo_flag_is_on() {
    use crate::core::config::YOLO_OBJECT_LABELS_KEY;
    use crate::level::scene::tactical::set_test_flag;
    let Some(base) = crate::testkit::paths::stock_dir() else {
        crate::testkit::skip::no_data("KDR_STOCK_DIR");
        return;
    };
    let mut scene = GameScene::load(Rc::new(Assets::new(base)), "m_ship").expect("m_ship");
    set_test_flag(YOLO_OBJECT_LABELS_KEY, Some(true));
    scene.input.pressed.tab = true;
    let _ = scene.interface_overlay(800, 600);
    let objects = scene.ui.object_labels.clone().expect("перечень под Tab");
    let console = objects
        .iter()
        .find(|object| object.name == "console_02")
        .expect("console_02 в перечне");
    assert!(console.plot);
    assert_eq!(console.label, "Информационная консоль");
    assert!(objects
        .iter()
        .any(|object| object.name == "console_03" && !object.plot));
    // Подпись проецируется туда же, куда подпись тела в той же точке.
    for (text, colour, _, _) in scene.object_label_overlays(800, 600) {
        assert!(!text.is_empty());
        assert!(
            [
                crate::level::scene::ui::OBJECT_LABEL_PLOT,
                crate::level::scene::ui::OBJECT_LABEL_OTHER
            ]
            .contains(&colour),
            "{text}: {colour:#08x}"
        );
    }
    scene.input.pressed.tab = false;
    let _ = scene.interface_overlay(800, 600);
    assert!(
        scene.ui.object_labels.is_none(),
        "отпущенный Tab сбрасывает перечень"
    );
    set_test_flag(YOLO_OBJECT_LABELS_KEY, Some(false));
    scene.input.pressed.tab = true;
    let _ = scene.interface_overlay(800, 600);
    assert!(
        scene.ui.object_labels.is_none(),
        "без галки подписей объектов нет"
    );
    set_test_flag(YOLO_OBJECT_LABELS_KEY, None);
}

/// Замок объекта в перечне — теми же входами, что гейт использования `sub_566F50`: `china_town` (ремастер) несёт сейф с порогом, дверь с ключом и порогом, открытые шкафы. Интеллект «от N+1»: гейт пропускает строго больше порога.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn objects_show_the_lock_the_use_gate_checks() {
    use crate::level::scene::world::Lock;
    let mut scene = real_level("china_town");
    let objects = scene.interactive_objects();
    let lock = |name: &str| {
        objects
            .iter()
            .find(|object| object.name == name)
            .unwrap_or_else(|| panic!("{name} в перечне"))
            .lock
            .clone()
    };
    assert_eq!(
        lock("safe_06"),
        Some(Lock::Locked {
            key: None,
            wisdom: Some(20)
        })
    );
    assert_eq!(
        lock("door_08"),
        Some(Lock::Locked {
            key: Some("old_key".to_owned()),
            wisdom: None
        }),
        "ключ без своего порога — только ключ (KEY_ONLY_WISDOM)"
    );
    assert_eq!(lock("case_21"), Some(Lock::Open));
    let out = run(&mut scene, "objects safe");
    assert!(
        out.contains("safe_06 — сейф, заперто (интеллект от 21)"),
        "{out}"
    );
}
