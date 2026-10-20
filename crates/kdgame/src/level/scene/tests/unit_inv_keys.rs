//! Ключи `unit_inv.txt`, которые порт прежде держал константами: сцена берёт их из загруженного
//! файла ([`crate::logic::unit_inv::UnitInvExtra`]). Каждый тест меняет значение в
//! `scene.level.unit_inv` и ждёт, что поведение сцены сдвинется; на константе тест краснеет.

use super::*;
use crate::logic::unit_inv::UnitInvExtra;

/// Подменить ключи сверх основных в загруженной таблице сцены.
fn with_extra(scene: &mut GameScene, edit: impl FnOnce(&mut UnitInvExtra)) {
    let mut inv = scene.level.unit_inv.expect("unit_inv.txt загружен");
    edit(&mut inv.extra);
    scene.level.unit_inv = Some(inv);
}

/// Тело `people` с очками хода, точностью и здоровьем.
fn a_live_person(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| {
            placement.section == Section::People
                && placement.current_mp.is_some()
                && placement.movement.is_some()
                && placement.accuracy.is_some()
                && placement.health.is_some()
        })
        .map(|(index, _)| index)
        .expect("на карте есть живой человек с очками хода")
}

/// `accuracy_per_turn` (`dword_703EF4`): начало хода снимает с долга точности не больше этого числа.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_turn_start_recovers_accuracy_by_unit_inv_accuracy_per_turn() {
    let mut scene = real_h_house();
    let body = a_live_person(&scene);
    let side = turn::side_of_team(&scene.body(body).team).expect("у тела есть сторона");
    assert_eq!(scene.level.unit_inv_extra().accuracy_per_turn, 20);

    scene.body_mut(body).run_accuracy_debt = 30;
    scene.begin_side_turn(side);
    assert_eq!(scene.body(body).run_accuracy_debt, 10, "образ: 20 за ход");

    with_extra(&mut scene, |extra| extra.accuracy_per_turn = 7);
    scene.body_mut(body).run_accuracy_debt = 30;
    scene.begin_side_turn(side);
    assert_eq!(scene.body(body).run_accuracy_debt, 23, "файл: 7 за ход");
}

/// `react_prb_factor` (`dword_703F18`): знаменатель шанса ответного выстрела. При разнице реакций
/// 100 и 25 из образа шанс 4 — выстрел всегда; отрицательный знаменатель делает шанс отрицательным —
/// никогда.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_reaction_roll_divides_by_unit_inv_react_prb_factor() {
    let mut scene = real_h_house();
    let reactor = scene
        .bodies()
        .find(|(_, placement)| {
            GameScene::body_weapon(placement, &scene.level.item_tables).is_some()
        })
        .map(|(index, _)| index)
        .expect("на h_house есть вооружённое тело");
    let walker = scene
        .bodies()
        .map(|(index, _)| index)
        .find(|&index| index != reactor)
        .expect("второе тело");
    scene.world.combat.current = false;
    scene.body_mut(reactor).reaction = Some(100);
    scene.body_mut(reactor).reaction_bonus = 0;
    scene.body_mut(walker).reaction = Some(0);
    scene.body_mut(walker).reaction_bonus = 0;

    assert!(scene.may_react_at(walker, reactor), "100 / 25 > rand");
    with_extra(&mut scene, |extra| extra.react_prb_factor = -25.0);
    assert!(!scene.may_react_at(walker, reactor), "100 / -25 < rand");
}

/// `friendly_death_morale_factor` (`dword_703F10`): множитель штрафа морали одноимённым при гибели.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn a_death_penalises_morale_by_unit_inv_friendly_death_morale_factor() {
    let penalty_with = |factor: i32| {
        let mut scene = real_h_house();
        let victim = scene
            .bodies()
            .find(|(_, placement)| {
                placement.section == Section::People && placement.experience.is_some()
            })
            .map(|(index, _)| index)
            .expect("человек с моралью");
        with_extra(&mut scene, |extra| {
            extra.friendly_death_morale_factor = factor
        });
        let placement = scene.body_mut(victim);
        placement.fibre = 0.5;
        let experience = placement.experience.as_mut().expect("мораль");
        experience.morale_max = 100;
        experience.morale = 100;
        scene.experience_hears_a_death(crate::logic::observers::EventArg::Death {
            victim,
            killer: None,
        });
        100 - scene
            .body(victim)
            .experience
            .as_ref()
            .expect("мораль")
            .morale
    };
    assert_eq!(penalty_with(40), 20, "образ: trunc(0.5 × 40)");
    assert_eq!(penalty_with(10), 5, "файл: trunc(0.5 × 10)");
}

/// `pick_up_mps_per_kg` (`dword_703F1C`): цена подъёма предмета у ИИ — `ceil(вес × коэффициент)`.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_ai_pickup_cost_scales_by_unit_inv_pick_up_mps_per_kg() {
    let scene = real_h_house();
    let tables = &scene.level.item_tables;
    let (name, weight) = tables
        .armors
        .iter()
        .map(|(name, armor)| (name.clone(), armor.weight))
        .find(|&(_, weight)| weight >= 2.0)
        .expect("в armors.txt есть броня тяжелее 2 кг");
    let item = crate::logic::carried::Carried::Armor(name);
    assert_eq!(
        GameScene::ai_pickup_cost(&item, tables, 1.0),
        weight.ceil() as i32
    );
    assert_eq!(
        GameScene::ai_pickup_cost(&item, tables, 3.0),
        (weight * 3.0).ceil() as i32
    );
    assert_ne!(
        GameScene::ai_pickup_cost(&item, tables, 1.0),
        GameScene::ai_pickup_cost(&item, tables, 3.0)
    );
}

/// `pick_up_mps_per_kg` (`dword_703F1C`): подъём с земли ИГРОКОМ — `sub_5275C0` через
/// [`crate::logic::slots::mp_cost`] — тоже платит `ceil(вес × коэффициент)` из файла.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_player_pickup_cost_scales_by_unit_inv_pick_up_mps_per_kg() {
    let cost_with = |factor: f32| {
        let mut scene = real_h_house();
        let (name, weight) = scene
            .level
            .item_tables
            .armors
            .iter()
            .map(|(name, armor)| (name.clone(), armor.weight))
            .find(|&(_, weight)| weight >= 2.0)
            .expect("в armors.txt есть броня тяжелее 2 кг");
        let taker = a_live_person(&scene);
        let item = crate::logic::carried::Carried::Armor(name);
        let at = scene.body(taker).position;
        scene.debug_add_world_drop(item.clone(), at);
        let first = scene
            .ground_entries_under(scene.body(taker))
            .into_iter()
            .next()
            .map(|(_, item)| item);
        assert_eq!(first, Some(item), "под ногами первой лежит наша броня");
        scene.debug_set_current_mp(taker, 10_000);
        with_extra(&mut scene, |extra| extra.pick_up_mps_per_kg = factor);
        match scene.debug_pick_up_from_ground(taker) {
            PickUp::Taken { cost, .. } => (cost, weight),
            other => panic!("броня обязана подняться, а не дать {other:?}"),
        }
    };
    let (image, weight) = cost_with(1.0);
    assert_eq!(image, weight.ceil() as i32, "образ: 1 очко за кг");
    let (modded, _) = cost_with(3.0);
    assert_eq!(modded, (weight * 3.0).ceil() as i32, "файл: 3 очка за кг");
}

/// `start_money` и `money` (`dword_703F60`, `byte_703F5C`): кошелёк первой загрузки. Кошелёк,
/// приехавший с прошлой карты, файл не перебивает.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_first_purse_comes_from_unit_inv_start_money_and_money() {
    let scene = real_h_house();
    let shipped = scene.level.unit_inv.expect("unit_inv.txt загружен");
    assert_eq!(scene.trade.purse.amount(), 100, "образ: 100");

    let mut modded = shipped;
    modded.extra.start_money = 555;
    let trade = GameScene::fresh_trade(None, Some(modded));
    assert_eq!(trade.purse.amount(), 555);

    modded.extra.money = false;
    let trade = GameScene::fresh_trade(None, Some(modded));
    assert_eq!(
        trade.purse.amount(),
        crate::logic::trade::Purse::DISABLED_AMOUNT,
        "счёт денег выключен"
    );

    let trade = GameScene::fresh_trade(None, None);
    assert_eq!(trade.purse.amount(), 100, "файл не прочитан — образ");
}

/// Колонка `ai_min_accuracy` `people.txt` (`person+0x1A4`) — порог шанса годной позиции
/// `sub_5B6130` берётся у тела, а не константой 70.
#[test]
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
fn the_position_gate_reads_the_bodys_ai_min_accuracy() {
    let mut scene = real_h_house();
    let shooter = scene
        .bodies()
        .find(|(_, placement)| {
            matches!(
                GameScene::body_weapon(placement, &scene.level.item_tables),
                Some((_, Some(_)))
            )
        })
        .map(|(index, _)| index)
        .expect("на h_house есть тело с заряженным стволом");
    let victim = scene
        .bodies()
        .map(|(index, _)| index)
        .find(|&index| index != shooter)
        .expect("второе тело");
    assert_eq!(
        scene.body(shooter).ai_min_accuracy,
        70,
        "поставка: колонки нет"
    );
    // Порог урона выключен, чтобы решал только шанс.
    scene.body_mut(shooter).ai_min_damage = -1.0e9;
    let suitable =
        |scene: &GameScene| scene.ai_position_suitable(scene.body(shooter), scene.body(victim));

    scene.body_mut(shooter).ai_min_accuracy = i32::MIN;
    assert!(suitable(&scene), "любой шанс не ниже i32::MIN");
    scene.body_mut(shooter).ai_min_accuracy = i32::MAX;
    assert!(!suitable(&scene), "никакой шанс не дотягивает до i32::MAX");
}
