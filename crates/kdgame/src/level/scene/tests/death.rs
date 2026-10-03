//! Тесты сцены: гибель тел и трупы.

use super::*;

/// Количество тел, которое ставит строка `street_trader` (`quantity = 2`,
/// `Scripts/Spawn/china_town.txt`) на заводской сложности: `total = ceil(2 * 0.8) = 2`
/// ([`crate::logic::spawn_runtime::Difficulty::Hard`] — умолчание `game.type`).
fn kdr44_reach_china_town() -> Option<(GameScene, Vec<usize>)> {
    kdr44_reset();
    let mut first_house = real_h_house()?;
    let Some(china) = first_house.arrive_at_named_level("china_town", None) else {
        panic!("china_town must load as a named-level destination");
    };
    let traders: Vec<usize> = china
        .bodies()
        .filter(|(_, placement)| placement.sys_name == "street_trader")
        .map(|(number, _)| number)
        .collect();
    assert_eq!(
        traders.len(),
        2,
        "СТЕНД НЕ СОБРАЛСЯ: `street_trader` обязан ставить двух тел на заводской сложности"
    );
    Some((china, traders))
}

/// Уйти на `h_house` и вернуться на `china_town` — полный круг владельца.
fn kdr44_round_trip(mut china: GameScene) -> GameScene {
    let Some(mut house) = china.arrive_at_named_level("h_house", None) else {
        panic!("h_house must load as a named-level destination");
    };
    let Some(china_again) = house.arrive_at_named_level("china_town", None) else {
        panic!("china_town must load as a named-level destination");
    };
    china_again
}

/// Сам дефект: убил ОДНОГО из двух уличных торговцев — на возврате стоит РОВНО ОДИН.
///
/// Ровно один, а не ноль и не два: ноль значил бы поимённое вето (а рядовые держатся
/// СЧЁТЧИКОМ — `[ДИЗ 0x57A35C]`, OnDeath без имён), два — потерю списка. Это и есть
/// мутация (г) задачи: замени счётчик поимённым вето — обе строки `street_trader`
/// (`quantity = 2`) возьмутся именем и карта опустеет.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_killed_street_trader_does_not_resurrect_but_one_still_stands() {
    let Some((mut china, mut traders)) = kdr44_reach_china_town() else {
        return;
    };
    china.debug_kill_body(traders.pop().unwrap(), None);
    assert_eq!(
        kdr44_count(&china, "street_trader"),
        1,
        "спутник: убранное тело ушло из реестра той же смертью"
    );
    let china_again = kdr44_round_trip(china);
    assert_eq!(
        kdr44_count(&china_again, "street_trader"),
        1,
        "killed = 1 вычтен формулой: alive = 2 - 1, пол `floor(2*0.5)` = 1"
    );
}

/// Полное истребление строки возвращает «гарантированный хвост»: на заводской сложности
/// `floor(2 * 0.5) = 1`, и `max(2 - 2, 1) = 1`. ⛔ Это НЕ баг порта, а буква `sub_50D980`
/// (`[ДИЗ 0x50DA4C: movss xmm2, [0x68210C]]` — константы frac): не «чинить».
#[test]
fn killing_both_street_traders_still_returns_the_guaranteed_tail_of_one() {
    let Some((mut china, traders)) = kdr44_reach_china_town() else {
        return;
    };
    for trader in traders {
        china.debug_kill_body(trader, None);
    }
    let china_again = kdr44_round_trip(china);
    assert_eq!(
        kdr44_count(&china_again, "street_trader"),
        1,
        "alive = 0, но floor_n = 1: хвост возвращает одного"
    );
}

/// Поимённое вето: убитый Сам-Ли (`samlee`, секция `traders`) на возврате НЕ стоит, а Тору и
/// Доши (`toru`/`doshi`) — живые, в списке убитых не числятся и не исчезают
/// (pending-eyes.md:23).
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_dead_named_trader_stays_dead_and_his_neighbours_stand() {
    let Some((mut china, _)) = kdr44_reach_china_town() else {
        return;
    };
    assert_eq!(kdr44_count(&china, "samlee"), 1, "Сам-Ли стоит до смерти");
    let samlee = china
        .bodies()
        .find_map(|(number, placement)| (placement.sys_name == "samlee").then_some(number))
        .expect("Сам-Ли обязан стоять на первом заходе");
    china.debug_kill_body(samlee, None);
    let china_again = kdr44_round_trip(china);
    assert_eq!(
        kdr44_count(&china_again, "samlee"),
        0,
        "поимённое вето: убитый торговец не возвращается вовсе"
    );
    assert_eq!(
        kdr44_count(&china_again, "toru"),
        1,
        "Тору жив -- его никто не убивал"
    );
    assert_eq!(
        kdr44_count(&china_again, "doshi"),
        1,
        "Доши жив -- его никто не убивал"
    );
}

/// Свои не считаются: смерть бойца отряда (строки таблицы у него нет,
/// [`crate::logic::squad::land`] ставит `record = 0`) не трогает счётчики — уличные торговцы
/// возвращаются в полном составе. Геройский список, наоборот, ловит сторону 4 ПОИМЁННО
/// ([`crate::logic::kills::DeadHeroes`]) — так у оригинала.
#[test]
fn a_dead_squad_member_is_not_counted() {
    let Some((mut china, _)) = kdr44_reach_china_town() else {
        return;
    };
    let squad_member = china
        .bodies()
        .find_map(|(number, placement)| {
            (placement.record == 0
                && turn::side_of_team(&placement.team) == Some(turn::Side::Player))
            .then_some(number)
        })
        .expect("приехавший отряд обязан иметь тело без строки расстановки");
    china.debug_kill_body(squad_member, None);
    let china_again = kdr44_round_trip(china);
    assert_eq!(
        kdr44_count(&china_again, "street_trader"),
        2,
        "смерть своего не вычитает: у отряда нет записи в списке убитых"
    );
}

/// Тот же выстрел ЧУЖОЙ стороной: `on_kill` молчит (`[ДИЗ 0x5d019c] cmp eax,4 / jne`),
/// отношений не касается никто — стриггер `kill_lor` на сигнал kind 0, а он не вышел.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты freezone), выведен из дефолтных прогонов; запускать явно --ignored"]
fn an_enemy_side_kill_of_lor_changes_no_relations() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let lor = kdr112_body(&scene, "lor");
    let killer = kdr112_an_enemy(&scene);

    scene.debug_kill_body(lor, Some(killer));
    kdr112_run_frames(&mut scene, 12);

    assert!(
        kdr112_overrides().is_empty(),
        "чужое убийство — только on_dead: кампания отношений не писала"
    );
    assert_eq!(
        scene.debug_relation("player", "bar_guard"),
        alignment::Relation::Neutral
    );
}

/// Смерть без убийцы — форма `die(X)` (`[ДИЗ 0x5d0172]`): тоже только `on_dead`.
#[test]
fn an_ownerless_death_of_lor_changes_no_relations() {
    let Some(mut scene) = kdr112_reach_freezone() else {
        return;
    };
    let lor = kdr112_body(&scene, "lor");

    scene.debug_kill_body(lor, None);
    kdr112_run_frames(&mut scene, 12);

    assert!(kdr112_overrides().is_empty());
    assert_eq!(
        scene.debug_relation("player", "bar_guard"),
        alignment::Relation::Neutral
    );
}

/// ДАЛЁКИЙ банкомат при малой мудрости: подход всё равно случается, а отказ гейта
/// печатается ПО ПРИБЫТИИ (`sub_566F50` живёт в слоте 2, не в клике).
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_far_container_walks_first_and_refuses_on_arrival() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    neutralize_player_hostiles(&mut scene);
    let hacker = a_player_hacker_at_the_atm(&mut scene, 60);
    scene.body_mut(hacker).current_mp = Some(10_000);
    let far_hex = a_far_reachable_hex(&scene, ATM_ADJACENT_HEX);
    assert!(scene.debug_teleport_body(hacker, far_hex));

    assert!(scene.debug_click_object("bmachine"));
    assert!(
        scene.debug_pending_object_use().is_some(),
        "гейт мудрости не отменяет подход -- он снимает только бит открытия"
    );
    run_out_pending_object_use(&mut scene);

    let actor_name = scene.body(hacker).sys_name.clone();
    let messages: Vec<String> = scene.debug_messages().to_vec();
    assert!(
        messages
            .iter()
            .any(|line| *line == str_res::format1(scene.strings.get("gf_no_wisdom"), &actor_name)),
        "отказ гейта напечатан на месте, есть {messages:?}"
    );
    assert!(
        scene.debug_storebox_items().is_empty(),
        "отказ не открывает хранилище"
    );
    assert!(
        scene.debug_ground_descriptions().is_empty(),
        "отказ ничего не высыпает"
    );
}

/// КОНТЕЙНЕР ВПЛОТНУЮ: окно-хранилище вместо высыпания — экран инвентаря с полкой
/// ящика (`sub_5729A0` -> `sub_550850` с `StoreBoxGround2`), забор — в кошелёк
/// (деньги, `sub_52C360`), повторное вскрытие показывает остаток и не дублирует
/// опыт (`sub_5C5130`).
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn an_adjacent_container_opens_the_storebox_window_instead_of_dropping() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    let experience_before = scene
        .debug_body_experience(hacker)
        .expect("у человека есть опыт")
        .exp;

    assert!(scene.debug_click_object("bmachine"));
    assert_eq!(
        scene.current_screen(),
        Some("InventoryScreen"),
        "успех открывает лист персонажа с полкой ящика (sub_550850)"
    );
    assert!(
        scene
            .debug_storebox_items()
            .iter()
            .any(|item| item == "money(1000)"),
        "money1000 лежит НА ПОЛКЕ ОКНА, есть {:?}",
        scene.debug_storebox_items()
    );
    assert!(
        scene.debug_ground_descriptions().is_empty(),
        "пол пуст -- окно заменяет высыпание (расхождение KDR-76 закрыто)"
    );
    let experience_after_open = scene
        .debug_body_experience(hacker)
        .expect("у человека есть опыт")
        .exp;
    assert_eq!(
        experience_after_open - experience_before,
        100,
        "storage experience(100) начислен при открытии, как sub_526650 в хвосте визита"
    );

    // Забор: деньги уходят в кошелёк отряда (тот же `sub_52C360`, что у денег со
    // слотов: «на курсор не уходят»), полка опустевает.
    assert!(scene.debug_take_from_box(hacker), "предмет поднялся");
    assert!(
        !scene
            .debug_storebox_items()
            .iter()
            .any(|item| item == "money(1000)"),
        "полка отдала предмет: {:?}",
        scene.debug_storebox_items()
    );
    assert_eq!(
        scene.debug_money(),
        1100,
        "кошелёк отряда 100 + money(1000)"
    );
    assert!(scene.debug_ground_descriptions().is_empty());

    // Повторное вскрытие: гейт «уже использовано» проходит без броска, окно
    // открывается с ОСТАТКОМ, опыт не дублируется.
    let atm_hex = scene
        .object_hex("bmachine")
        .expect("BMachine на china_town");
    scene.debug_set_cursor_hex(Some(atm_hex));
    assert!(scene.debug_use_object("bmachine"));
    assert_eq!(
        scene.current_screen(),
        Some("InventoryScreen"),
        "повторное вскрытие снова показывает окно"
    );
    assert!(scene.debug_storebox_items().is_empty(), "остаток пуст");
    let experience_after_reopen = scene
        .debug_body_experience(hacker)
        .expect("у человека есть опыт")
        .exp;
    assert_eq!(
        experience_after_reopen, experience_after_open,
        "опыт один раз (sub_5C5130)"
    );
    assert!(scene.debug_ground_descriptions().is_empty());
}

/// ЗАРЕГИСТРИРОВАННЫЙ контейнер (`Safe_06`, `.grid` запирает его гексы): кандидаты
/// подхода — СОСЕДИ его клеток ([ДИЗ 0x430560], ветка `sub_429C70(+44)`), поэтому
/// боец приходит ВПЛОТНУЮ, но не на сам сейф, и окно показывает penta2_normal.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn the_registered_safe_is_approached_to_a_neighbour_cell_and_opens_the_window() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    neutralize_player_hostiles(&mut scene);
    let safe_cells = scene.doors.cells().cells("safe_06").to_vec();
    assert!(
        !safe_cells.is_empty(),
        "Safe_06 зарегистрирован в china_town.grid"
    );
    // Стартуем с УЛИЧНОЙ клетки у сейфа: первая соседняя клетка его гексов, из
    // которой волновая сеть карта достижима (комната сейфа связана с коридором).
    let near_cell = {
        let sealed = scene.sealed_grid.as_ref().expect("china_town has a grid");
        let mut best: Option<(usize, usize)> = None;
        for &(x, y) in &safe_cells {
            for direction in 0..6 {
                let Some((nx, ny)) = hex::neighbour(x, y, direction) else {
                    continue;
                };
                let Some(candidate) = sealed.index(nx, ny) else {
                    continue;
                };
                let field = PassField::compute(sealed, candidate, |_| None);
                let reached = (0..sealed.hexes.len())
                    .filter(|&h| field.distance(h).is_some())
                    .count();
                if reached > best.map_or(0, |(_, count)| count) {
                    best = Some((candidate, reached));
                }
            }
        }
        let (candidate, reached) = best.expect("у сейфа есть хоть одна соседняя клетка");
        assert!(
            reached > 20,
            "комната сейфа обязана быть связной с картой, а не карман: {reached}"
        );
        eprintln!("PROBE safe near_cell={candidate} reached={reached}");
        candidate
    };
    let hacker = scene.debug_spawn_at("stormtrooper_2", near_cell);
    assert_ne!(hacker, 0, "актёр заспавнился");
    assert!(scene.debug_set_body_team(hacker, TEAM_PLAYER_SQUAD));
    assert!(scene.debug_select(hacker));
    assert!(scene.debug_set_wisdom(hacker, 500));
    scene.body_mut(hacker).current_mp = Some(10_000);
    let far_hex = a_far_reachable_hex(&scene, near_cell);
    assert!(scene.debug_teleport_body(hacker, far_hex));

    assert!(scene.debug_click_object("safe_06"), "клик съеден");
    let (actor, name, goal) = scene.debug_pending_object_use().expect("подход отложен");
    assert_eq!(actor, hacker);
    assert_eq!(name, "safe_06");
    let goal_coords = scene
        .sealed_grid
        .as_ref()
        .and_then(|sealed| sealed.coords(goal));
    assert!(
        !safe_cells.contains(&goal_coords.expect("цель в сетке")),
        "подход ведёт в СОСЕДНЮЮ клетку, а не на запертый гекс сейфа ({goal})"
    );

    run_out_pending_object_use(&mut scene);
    assert_eq!(
        scene.body(hacker).hex,
        goal,
        "боец дошёл до соседней клетки"
    );
    assert!(
        scene
            .debug_storebox_items()
            .iter()
            .any(|item| item.contains("penta2")),
        "penta2_normal в полке окна, есть {:?}",
        scene.debug_storebox_items()
    );
    assert!(scene.debug_ground_descriptions().is_empty(), "пол пуст");
}

// M11-fix -- audit `docs/audit/m6-combat.md` F3/F4/F7: four modules that were written,
// proved and never called from the running game.

/// F7: dying really runs `sub_582180` -- implants destroyed, everything else on the ground.
///
/// The expected drop count comes from counting the body's own slots BEFORE the death, group by
/// group, rather than from anything [`crate::logic::death::die_over_hex`] returns: implants sit
/// inside `Group::Everything`, so "dropped == everything minus implants" is a statement about
/// the shipped inventory that the code under test cannot make true by itself.
///
/// **`R4c`: и ЗАПИСЬ ПОСЛЕ ЭТОГО УХОДИТ.** До задачи тест утверждал обратное («номер
/// остаётся»), и это было правдой ровно про порт: `[ДИЗ 0x518C28..0x518C63]` у оригинала
/// `sub_518BC0` при согласии стратегии зовёт `sub_51F590` — слот обнуляется. Тела в общем
/// списке становится на одно меньше, и остальные номера при этом НЕ сдвигаются: слот
/// обнуляется, а не выкидывается со сдвигом (`[ДИЗ 0x51F5C2]`).
#[test]
fn death_destroys_the_implants_drops_the_rest_and_takes_the_entry_away() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let before_count = scene.bodies().count();
    // A body carrying BOTH kinds, so the two passes are told apart rather than assumed equal.
    let index = scene
        .bodies()
        .find(|(_, body)| {
            body.inventory
                .iter_group(crate::logic::death::Group::Implants)
                .count()
                > 0
                && body
                    .inventory
                    .iter_group(crate::logic::death::Group::Everything)
                    .count()
                    > body
                        .inventory
                        .iter_group(crate::logic::death::Group::Implants)
                        .count()
        })
        .map(|(number, _)| number)
        .expect("h_house must place at least one body wearing an implant AND carrying gear");
    let implants = scene
        .body(index)
        .inventory
        .iter_group(crate::logic::death::Group::Implants)
        .count();
    let everything = scene
        .body(index)
        .inventory
        .iter_group(crate::logic::death::Group::Everything)
        .count();
    // Чужие номера, снятые ДО смерти: снятие одной записи не имеет права их двигать.
    let others_before: Vec<(usize, String)> = scene
        .bodies()
        .filter(|&(number, _)| number != index)
        .map(|(number, placement)| (number, placement.sys_name.clone()))
        .collect();
    assert_eq!(scene.debug_world_drops().len(), 0, "nothing is dropped yet");

    scene.retire_dead_body(index, false, None);

    assert_eq!(
        scene.debug_world_drops().len(),
        everything - implants,
        "group 8 minus group 6 lands on the ground: {everything} carried, {implants} of them \
             implants"
    );
    assert_ne!(
        scene.debug_world_drops().len(),
        everything,
        "an implant must be DESTROYED, not dropped -- running the passes the other way round \
             is exactly the bug `strip_on_death`'s order exists to prevent"
    );
    // `R4c`: склада у трупа нет не потому, что он пуст, а потому, что тела нет вовсе.
    assert!(
        scene.try_body(index).is_none(),
        "стратегия человека отвечает 1 [ДИЗ 0x5823BB], значит запись обязана уйти"
    );
    assert_eq!(
        scene.debug_corpse_numbers(),
        vec![index],
        "an ordinary death leaves a corpse: the tear-apart bit was clear"
    );
    assert_eq!(
        scene.bodies().count(),
        before_count - 1,
        "из общего списка ушла ровно одна запись"
    );
    // ...и остальные номера при этом НЕ сдвинулись: слот обнуляется, а не выкидывается со
    // сдвигом (`[ДИЗ 0x51F5C2: mov dword [eax+edx*4], 0]`).
    assert!(
        others_before.iter().all(|&(number, ref name)| scene
            .try_body(number)
            .map(|body| &body.sys_name)
            == Some(name)),
        "снятие записи сдвинуло чужие номера"
    );

    // Idempotent: something noticing the death a second time must not re-drop an empty body.
    let dropped = scene.debug_world_drops().len();
    scene.retire_dead_body(index, false, None);
    assert_eq!(scene.debug_world_drops().len(), dropped);
    assert_eq!(
        scene.debug_corpse_numbers(),
        vec![index],
        "и труп не удвоен"
    );
}

/// **`R4b`, тест 1: смерть на настоящей карте даёт трупу дом, и в доме лежит ВСЁ, что
/// назвала перепись читателей.**
///
/// Каждое поле сверяется с независимо взятым значением — с тем, что сцена отвечает про тело
/// сама, — а не с константой. Поэтому дом, из которого убрали любое поле (или подставили в
/// него умолчание), здесь красный: номер рисуемого тела, место и поворот проверяются против
/// живых ответов до смерти, строка клипов — против [`GameScene::body_pools`], предмет в руке —
/// против [`GameScene::active_prop_kind`] после смерти.
#[test]
fn a_death_gives_the_corpse_a_home_carrying_every_rebuild_push() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Тело, которое РИСУЕТСЯ и за которым стоит вид: иначе половина полей дома законно пуста
    // и проверка ничего не сторожит.
    let index = scene
        .body_numbers()
        .find(|&number| scene.drawn_body(number).is_some() && scene.body_pools(number).is_some())
        .expect("h_house ставит хотя бы одно рисуемое тело с набором клипов");
    let drawn_before = scene.drawn_body(index).expect("тело рисуется");
    let position_before = scene.body(index).position;
    let facing_before = scene.body(index).facing_degrees;
    // п. 1: вид предмета в руке — последний ответ ДО смерти; после неё склад пуст,
    // и независимого источника для сверки больше нет.
    let held_before = scene.active_prop_kind(index);
    assert!(
        scene.debug_corpse_numbers().is_empty(),
        "до первой смерти трупов нет"
    );

    scene.retire_dead_body(index, false, None);

    assert_eq!(
        scene.debug_corpse_numbers(),
        vec![index],
        "труп лёг в дом под тем номером, который тело носило при жизни"
    );
    let laid = scene.debug_corpse_display(index);
    assert_eq!(laid.len(), 1, "ровно одна запись");
    let (drawn, position, facing, has_pools, death_clip, held_kind) = laid[0];
    assert_eq!(drawn, Some(drawn_before), "номер рисуемого тела");
    assert_eq!(position, position_before, "место, где труп лежит");
    assert_eq!(facing, facing_before, "поворот");
    assert!(has_pools, "строка матрицы клипов");
    // Клип смерти выбран и записан в дом при смерти — пересборки обязаны его
    // переиспользовать; у рисованного тела с пулами death-ячейка непуста.
    assert!(death_clip.is_some(), "клип смерти выбран при смерти");
    // п. 1: дом несёт и предмет в руке — захваченный ДО раздевания, в точности тот,
    // что отвечал живой склад; вооружённого при смерти сторожит поимённо
    // `a_corpse_that_died_holding_an_item_pushes_it_to_the_rebuild`.
    assert_eq!(
        held_kind, held_before,
        "дом несёт вид предмета, снятый с тела ДО смерти"
    );
    // Второе замечание той же смерти дом не удваивает: сторож «раздевается ровно один раз».
    scene.retire_dead_body(index, false, None);
    assert_eq!(scene.debug_corpse_numbers(), vec![index]);
}

/// **п.1: труп, умерший с предметом в руке, доезжает до пересборки С ПРЕДМЕТОМ.**
///
/// ≙ оригинал: модель в руке — часть узла показа (`sub_548020`, слот 9 `GraphHuman`,
/// читает активный предмет `sub_516A10`), и стратегия гибели её не трогает — в диапазоне
/// `sub_582180..0x5823CE` вызова `0x548020` нет вовсе (сплошной список call-целей), так что
/// труп остаётся С ОРУЖИЕМ. У порта пересборка есть, а склад к моменту
/// [`Self::lay_corpse`] уже опустошен (`die_over_hex` идёт раньше), поэтому вид предмета
/// обязан захватываться ДО раздевания и ехать из дома трупа ([`CorpseDisplay`]).
///
/// Тело нарочно взято с ПЕРЕКЛАДЫВАНИЕМ (быстрый доступ на предмет не из руки): у тела,
/// вооружённого с загрузки, слепок сам держит оружие, и мутация «пушить None как раньше»
/// видна только там, где захваченный вид отличается от слепочного.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты prison), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_corpse_that_died_holding_an_item_pushes_it_to_the_rebuild() {
    let Some(mut scene) = real_level("prison") else {
        return;
    };
    // Рисуемое тело с оружием в руке и другим предметом-носителем вида в рюкзаке — та же
    // раскладка, что у `the_prop_in_the_hand_follows_the_active_item`.
    let (index, _hands_kind, other_slot, other_kind) = scene
        .body_numbers()
        .find_map(|number| {
            scene.drawn_body(number)?;
            let slots = prop_slots(&scene, number);
            let hands = slots.iter().find(|(slot, _)| *slot == 3).map(|(_, k)| *k)?;
            let (slot, kind) = slots.iter().find(|(slot, k)| *slot != 3 && *k != hands)?;
            Some((number, hands, *slot, *kind))
        })
        .expect("prison ставит рисуемое тело с оружием в руке и другим предметом в рюкзаке");
    let drawn = scene.drawn_body(index).expect("тело рисуется");
    // «Взяли в руку» другой предмет — тем же чтением активного предмета (`sub_516A10`),
    // каким модель в руке выбирает `sub_548020`.
    scene.body_mut(index).fast_access = true;
    scene.body_mut(index).fast_access_slot = Some(other_slot);
    assert_eq!(
        scene.active_prop_kind(index),
        Some(other_kind),
        "предусловие: в активной руке именно этот предмет"
    );

    scene.retire_dead_body(index, false, None);

    // В доме лежит захваченный ДО раздевания вид — склад к моменту смерти уже пуст, и
    // вычислить его после было бы нечем.
    let laid = scene.debug_corpse_display(index);
    assert_eq!(laid.len(), 1, "ровно один труп");
    assert_eq!(
        laid[0].5,
        Some(other_kind),
        "дом несёт предмет, который был в руке при смерти"
    );
    // И пуш пересборки обязан нести ЕГО, а не «пусто»: модель в руке трупа остаётся с
    // предметом и у оригинала.
    let push = scene
        .all_body_held_kinds()
        .into_iter()
        .find(|&(instance, _)| instance == drawn)
        .expect("осиротевший труп обязан ехать в пушах пересборки");
    assert_eq!(
        push,
        (drawn, Some(other_kind)),
        "труп доезжает до пересборки С ПРЕДМЕТОМ в руке, а не с пустой рукой"
    );
}

/// **`R4b`, тест 3: судьба «ни трупа, ни показа» дома НЕ получает.**
///
/// `[ДИЗ 0x582399..0x5823B9]` при взведённом `0x200000` смерть зовёт `sub_546430`, то есть
/// освобождает место в складе сцены; узла показа не остаётся, и класть в дом нечего. Вещи при
/// этом всё равно падают — соседний тест это и держит.
#[test]
fn a_torn_apart_body_gets_no_home_at_all() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let index = scene
        .body_numbers()
        .find(|&number| scene.drawn_body(number).is_some())
        .expect("h_house ставит рисуемое тело");

    scene.retire_dead_body(index, true, None);

    // `R4c`: запись ушла в обеих судьбах — бит `0x200000` решает судьбу УЗЛА ПОКАЗА, а не
    // записи (`[ДИЗ 0x582399..0x5823B9]` внутри стратегии, `[ДИЗ 0x518C28]` снаружи неё).
    assert!(scene.try_body(index).is_none());
    assert!(
        scene.debug_corpse_numbers().is_empty(),
        "разорванное тело дома не получает"
    );
    assert!(
        scene.debug_corpse_display(index).is_empty(),
        "и по его номеру в доме пусто"
    );
}

/// Живой баг «дроны после уничтожения остаются на карте»: реестр чист (`R4c`), а ФИГУРКА
/// остаётся — её вечно кормит дом трупов.
///
/// ≙ оригинал: `VehicleDeathStrategy` (`sub_5824F0`) после экипажа зовёт `sub_546430` — «тело
/// исчезает полностью, останков НЕТ»; труп-останок оставляет только человеческая стратегия
/// `sub_582180` (см. доку [`Self::lay_corpse`]). Порт же клал технику в дом с
/// `orphaned = true`, и [`Self::orphaned_corpses`] везла её фигуру в каждый пуш пересборки.
///
/// После фикса у погибшей техники не остаётся НИ дома, НИ инстанса в плотном списке.
#[test]
fn a_dead_drone_gets_no_home_and_no_figure() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Техника h_house — patrol_drone/cyber_spider; отбираем по стратегии гибели, а не по
    // имени: механизм, под который пишет тест, сидит на поле записи (`Body::death_strategy`).
    let index = scene
        .body_numbers()
        .find(|&number| {
            scene.entities.payload(number).is_some_and(|body| {
                body.death_strategy == crate::logic::death::DeathStrategy::Vehicle
            })
        })
        .expect("h_house ships patrol_drone/cyber_spider rows");
    let drawn = scene.drawn_body(index).expect("дрон рисуется");
    let position = scene.body(index).position;
    // Взрыв смерти техники (`tech.txt` `death_damage`/`death_radius`) не должен задеть
    // соседей: остальных отводим за сцену — тот же приём, что у прочих смертей.
    clear_the_stage(&mut scene, &[index]);
    let figures_before = scene.prepared.characters.len();

    scene.debug_kill_body(index, None);

    // (а) реестр чист — это и сегодня так (`R4c`): стратегия отвечает 1 [ДИЗ 0x5826AB].
    assert!(scene.try_body(index).is_none());
    // (б) дома трупов у техники НЕТ — сегодня красное: дом заполнен, и рендер вечно ест.
    assert!(
        !scene.debug_corpse_numbers().contains(&index),
        "техника (sub_5824F0 -> sub_546430) дома трупов не получает"
    );
    // (в) и ФИГУРЫ нет: слот показа освобождён, инстанс вынут из плотного списка, и ни один
    // пуш пересборки на место дрона ничего не ставит.
    assert_eq!(
        scene.prepared.characters.len(),
        figures_before - 1,
        "инстанс дрона вынут из плотного списка рисуемых тел"
    );
    assert!(
        scene
            .debug_rebuild_transforms()
            .iter()
            .all(|&(_, at, _)| at != position),
        "на месте погибшего дрона (слот {drawn}) не стоит ни одной фигуры"
    );
}

/// **`R4b`: сдвиг плотного списка рисуемых тел доходит и до трупа.**
///
/// Номер рисуемого тела указывает в `PreparedLevel::characters`, а тот плотный: `disappear`
/// вынимает из него элемент СО СДВИГОМ ([`GameScene::undraw_bodies`]). Без петли по дому труп
/// после каждого исчезновения получал бы чужой трансформ — а `_bus_turn.act` делает
/// `disappear` каждый ход.
#[test]
fn a_corpses_drawn_index_follows_the_shift_of_the_dense_list() {
    use crate::logic::pol::world::ScriptWorld;

    let Some(mut scene) = real_h_house() else {
        return;
    };
    // Труп нужен ПОЗДНЕЕ в плотном списке, чем то, что исчезнет: сдвигается только хвост.
    let mut drawn_bodies: Vec<(usize, usize)> = scene
        .body_numbers()
        .filter_map(|number| Some((number, scene.drawn_body(number)?)))
        .collect();
    drawn_bodies.sort_by_key(|&(_, drawn)| drawn);
    let Some(&(victim, _)) = drawn_bodies.first() else {
        return;
    };
    let victim_name = scene.body(victim).sys_name.clone();
    let Some(&(corpse_number, corpse_drawn)) = drawn_bodies
        .iter()
        .find(|&&(number, _)| scene.body(number).sys_name != victim_name)
    else {
        return;
    };
    // `R4c`: сдвиг считается по СПИСКУ, снятому до смерти, а не по записи трупа — записи
    // после смерти нет вовсе, и без дома пересчитать её было бы негде.
    let vanishing_below = drawn_bodies
        .iter()
        .filter(|&&(number, drawn)| {
            drawn < corpse_drawn && scene.body(number).sys_name == victim_name
        })
        .count();
    assert!(
        vanishing_below > 0,
        "исчезающее тело обязано стоять в плотном списке РАНЬШЕ трупа, иначе сдвигать нечего"
    );

    scene.retire_dead_body(corpse_number, false, None);
    assert!(
        scene.try_body(corpse_number).is_none(),
        "смерть снимает запись -- дом остаётся единственным, кто помнит номер рисуемого тела"
    );
    assert_eq!(
        scene.debug_corpse_display(corpse_number)[0].0,
        Some(corpse_drawn)
    );

    let removed = scene.disappear(&victim_name);
    assert!(removed > 0);

    assert_eq!(
        scene.debug_corpse_display(corpse_number)[0].0,
        Some(corpse_drawn - vanishing_below),
        "дом обязан сдвинуться ровно на число снятых, стоявших в списке раньше"
    );
}

/// F7, the branch: the tear-apart bit changes the BODY's fate and nothing about the loot.
///
/// This is the assertion that pins the disassembled ORDER of `sub_582180` (both inventory
/// passes, then `if (bit) sub_546430`) against `logic::death`'s own module doc, which claims a
/// torn-apart body "leaves neither a corpse nor anything on the ground". The drops happen
/// first, so they survive the branch.
#[test]
fn a_torn_apart_body_still_drops_its_loot_and_only_its_fate_changes() {
    let Some(mut scene) = real_h_house() else {
        return;
    };
    let index = scene
        .bodies()
        .find(|(_, body)| {
            body.inventory
                .iter_group(crate::logic::death::Group::Everything)
                .count()
                > 0
        })
        .map(|(number, _)| number)
        .expect("h_house must place at least one body carrying something");

    scene.retire_dead_body(index, true, None);

    // `R4c`: судьбу больше не спрашивают у записи — записи нет. Видно её по следствию:
    // разорванное тело дома не получает (`sub_546430` вместо позы №3), а вещи всё равно на
    // земле, потому что оба обхода склада стоят ДО развилки по биту.
    assert!(
        scene.try_body(index).is_none(),
        "стратегия человека отвечает 1 -- запись обязана уйти [ДИЗ 0x5823BB]"
    );
    assert!(
        scene.debug_corpse_numbers().is_empty(),
        "разорванное тело дома не получает"
    );
    assert!(
        !scene.debug_world_drops().is_empty(),
        "the drop pass runs BEFORE the fate branch, so a torn-apart body still leaves its \
             belongings behind"
    );
}

/// **(переписано новой разведкой диза): дроп на гексе НЕ даёт курсор `Use`.**
/// `ScatteredItem` (`[ДИЗ 0x40F350]`) — только визуал: в реестре имён его нет, и
/// курсорная половина теста `UseCursorMgr` (`sub_567540`, ветка `sub_522080`)
/// возвращается раньше записи картинки. Курсор над дропом — обычный `Move`.
/// Красный до правки: прежний фикc KDR-117 отвечал `CursorTarget::Named` (= `Use`)
/// на гекс с дропом.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_drop_on_a_hex_reads_as_plain_ground() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);

    let hex = scene.body(hacker).hex;
    let center = scene.body(hacker).position;
    let entry =
        scene.debug_add_world_drop(crate::logic::carried::Carried::Money(Some(500)), center);
    scene.debug_set_cursor_hex(Some(hex));
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        crate::logic::cursor_manager::CursorManager::Move,
        "дроп без имени в реестре объектов -- plain ground, курсор Move \
             (sub_567540 выходит раньше записи картинки Use)"
    );
    // Курсор ничего не подобрал: запись дропа на месте.
    assert!(scene.debug_world_drops().get(entry).is_some());
}

/// **Курсорная половина: над трупом порт обязан предлагать `Use`.**
/// У оригинала труп — сущность под лучом (запись стёрта `sub_51F590`, узел
/// показа остаётся), и цепь отвечает за чужую сущность `side_manager(Other)` =
/// `Use` (`0x573570`), картинка `CanUse`. Красная половина «луч ДОЛЖЕН попадать
/// в труп» здесь не мерится (пиннинг его заменяет) — её гоняет харнесс-клик
/// `click world` по настоящему пикингу; до правки трупа не было ни в луче, ни в
/// цепи вовсе.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_corpse_offers_the_use_cursor() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    assert!(scene.debug_teleport_body(hacker, 2652));
    scene.debug_select(hacker);
    let (victim, _) = a_dead_victim_with_money_beside(&mut scene, 2652);

    assert!(
        scene.debug_set_cursor_corpse(victim).is_some(),
        "труп под номером жертвы лежит в доме показа"
    );
    let (manager, kind) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        crate::logic::cursor_manager::CursorManager::Use,
        "труп под курсором -- чужая сущность, менеджер Use"
    );
    assert_eq!(
        kind,
        Some(crate::logic::cursors::CursorKind::CanUse),
        "картинка UseCursorMgr -- «можно использовать»"
    );
}

/// **Клик по ДАЛЁКОМУ трупу — боец идёт сам, полка открывается по
/// прибытии** (слот 1 `EntityUseManager` `sub_5683A0` → `MakeMoveActivity 0x8FBB`,
/// слот 6 по завершении `MoveActivity`). Красный до правки: клик по трупу не
/// строил ни ходьбы, ни отложенного открытия.
#[test]
#[ignore = "владелец 29.09: тяжёлый тест (полная загрузка карты china_town), выведен из дефолтных прогонов; запускать явно --ignored"]
fn a_far_corpse_is_walked_up_to_before_its_shelf_opens() {
    let Some(mut scene) = real_level("china_town") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.debug_pin_combat_mode(Some(false));
    neutralize_player_hostiles(&mut scene);
    let hacker = a_player_hacker_at_the_atm(&mut scene, 61);
    scene.body_mut(hacker).current_mp = Some(10_000);
    let (victim, victim_hex) = a_dead_victim_with_money_beside(&mut scene, 2652);

    // Боец -- далеко от трупа, но достижимо волной (от открытой 2652, не от
    // «киоска»).
    let far_hex = a_far_reachable_hex(&scene, 2652);
    assert!(scene.debug_teleport_body(hacker, far_hex));
    scene.debug_select(hacker);
    for _ in 0..400 {
        if scene.player_side_has_the_turn() {
            break;
        }
        scene.debug_pump_campaign(std::time::Duration::from_millis(50));
    }
    assert!(
        scene.player_side_has_the_turn(),
        "кампания дошла до хода игрока"
    );

    scene.debug_set_cursor_corpse(victim);
    let (manager, _) = scene.debug_cursor_over_pick(1280, 720);
    assert_eq!(
        manager,
        crate::logic::cursor_manager::CursorManager::Use,
        "Use-курсор над трупом -- с ЛЮБОГО расстояния (sub_561280 гейтит клик, не курсор)"
    );
    // ⚠️ Смерти теперь доходят до ленты (`lgc_death`), а прокачка хода
    // на china_town приносит посторонние смерти («Штурмовик: Смерть.»). Смысл проверки —
    // «клик НЕ открывает полку немедленно, ничего не пишет о ней», поэтому сравниваем
    // ОКНО ленты после клика, а не пустоту всей накопленной истории.
    let messages_before_click = scene.debug_messages().len();
    scene.debug_tactical_click();

    assert!(
        scene.debug_messages()[messages_before_click..].is_empty(),
        "в момент клика полка не открывается: {:?}",
        &scene.debug_messages()[messages_before_click..]
    );
    let (actor, goal) = scene
        .debug_pending_corpse_use()
        .expect("подход к трупу отложен");
    assert_eq!(actor, hacker);
    assert_eq!(goal, victim_hex, "цель подхода -- клетка трупа");

    let tick = std::time::Duration::from_millis(16);
    for _ in 0..8_000 {
        if scene.debug_pending_corpse_use().is_none() {
            break;
        }
        scene.debug_advance_movement(tick);
    }
    assert!(
        scene.debug_pending_corpse_use().is_none(),
        "подход к трупу завершился за 8000 кадров"
    );
    assert_eq!(
        scene.body(hacker).hex,
        victim_hex,
        "боец дошёл до клетки трупа -- здесь и только здесь открывают"
    );
    assert!(
        scene
            .debug_corpse_shelf_items()
            .iter()
            .any(|item| item == "money(500)"),
        "по прибытии полка трупа открыта: {:?}",
        scene.debug_corpse_shelf_items()
    );
}

/// **КРАСНЫЙ до правки: смерть ПОСРЕДИ ХОДЬБЫ кладёт труп и лут туда, куда
/// ходок дошёл** (`[ДИЗ 0x582210..0x58229E]`: непассажира смерть не переносит, лут --
/// `sub_546900` от ПОЗИЦИИ УЗЛА; `0x58236F`). Порт гасил ходьбу без финализации --
/// труп и лут уезжали на протухшую позицию/гекс старта маршрута, и на многоуровневой
/// карте труп оказывался под приподнятой плитой соседнего уровня (скриншот владельца).
///
/// ⛔ Ходок — НЕ техника: `VehicleDeathStrategy` (`sub_5824F0` → `sub_546430`) дома трупов
/// не получает вовсе (`sub_546430` освобождает слот показа, останков НЕТ), и мерить
/// «позицию трупа в доме» на дроне нечем. Первым телом с маршрутом на `h_house` шёл
/// `patrol_drone` — теперь отбор берёт тело, оставляющее труп-останок.
#[test]
fn dying_mid_walk_lays_the_corpse_and_loot_where_the_walker_actually_stopped() {
    let Some(mut scene) = real_level("h_house") else {
        return;
    };
    scene.debug_set_frame_size(1280, 720);
    scene.set_possess_any(true);
    // Ходок с маршрутом и скоростью -- тот же отбор, что у rebuild-проверок ходьбы, плюс
    // стратегия гибели, оставляющая труп (не-техника).
    let (walker, start_hex) = scene
        .bodies()
        .filter(|&(index, _)| {
            scene.entities.payload(index).is_some_and(|body| {
                body.death_strategy != crate::logic::death::DeathStrategy::Vehicle
            })
        })
        .find(|(_, placement)| placement.movement.is_some() && placement.walk_speed.is_some())
        .map(|(index, placement)| (index, placement.hex))
        .expect("h_house has a body with a walk speed");
    scene.debug_select(walker);
    // Что-то в складе: смерть обязана что-то уронить (замер лута иначе пуст).
    let walker_name = scene.body(walker).sys_name.clone();
    assert!(
        scene.debug_give_set_to("picklock", Some(&walker_name)),
        "ключ выдан ходоку"
    );

    // Самая далёкая достижимая клетка -- маршрут на много гексов, смерть заведомо не
    // «на старте».
    let sealed = scene.debug_sealed_grid().expect("grid").clone();
    let field = crate::logic::path::PassField::compute(&sealed, start_hex, |_| None);
    let target_hex = (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max_by_key(|&(distance, hex)| (distance, hex))
        .map(|(_, hex)| hex)
        .expect("a route exists");
    scene.debug_set_cursor_hex(Some(target_hex));
    scene.debug_start_move();
    assert!(scene.debug_active_walk_position().is_some(), "ходьба пошла");

    // Несколько тактов ходьбы: ходок заведомо ушёл от старта. Два часа секунд -- с
    // запасом на стартовый разворот (Progress::Turning) и медленную походку 3.3 u/s:
    // 2 с дают ~6.6 единиц, несколько гексов.
    for _ in 0..60 {
        scene.debug_advance_movement(std::time::Duration::from_millis(33));
    }
    let (index, live_position, _facing) = scene
        .debug_active_walk_position()
        .expect("ходьба ещё идёт: маршрут много длиннее двенадцати тактов");
    assert_eq!(index, walker, "идёт тот, кого убиваем");

    let start_hex = scene.body(walker).hex;
    scene.debug_kill_body(walker, None);

    // Труп -- на ФАКТИЧЕСКОЙ точке сплайна, а не на протухшей стартовой.
    let corpses = scene.debug_corpse_display(walker);
    assert!(
        !corpses.is_empty(),
        "у непассажира стратегия гибели отвечает «1»: труп есть"
    );
    assert_eq!(
        corpses[0].1, live_position,
        "труп стоит там, куда довела ходьба (узел показа смерть не переносит)"
    );

    // Гекс трупа -- гекс фактического места смерти, и лут рассыпан вокруг ЕГО центра
    // (`sub_546900` по позиции узла -> `sub_40E9F0`): каждая запись лежит в своём гексе
    // смерти (разброс ±0.45 меньше радиуса гекса 0.5, соседний гекс недостижим).
    let death_hex = scene
        .debug_grid()
        .expect("grid")
        .world_to_hex(live_position[0], live_position[1])
        .expect("ходок в сетке");
    let drops = scene.debug_world_drops().iter().count();
    assert!(
        drops > 0,
        "вооружённый ходок что-то нёс: лут выпал (иначе проверка пуста)"
    );
    let death_center = scene
        .debug_grid()
        .expect("grid")
        .hexes
        .get(death_hex)
        .expect("гекс смерти в сетке")
        .center;
    for (_, ground) in scene.debug_world_drops().iter() {
        assert!(
            (ground.position[0] - death_center[0]).abs() <= crate::logic::death::DROP_SCATTER
                && (ground.position[1] - death_center[1]).abs()
                    <= crate::logic::death::DROP_SCATTER,
            "лут рассыпан вокруг центра гекса фактической смерти {death_hex}, \
                 а не старта маршрута: {:?} против {death_center:?}",
            ground.position
        );
    }
    assert_ne!(
        death_hex, start_hex,
        "замер осмыслен: смерть случилась не на стартовом гексе"
    );
}
