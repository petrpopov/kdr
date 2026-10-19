//! Тони сам заговаривает после зачистки полиции в саду камней (`__sys.act:358`, `tony_join_trigger`).

use super::*;

/// Номера тел подкоманды `police` (`ai.txt`: `p_p`, `pt_p`) — наблюдаемые `eliminate(police, stone_park)`.
fn police_bodies(scene: &GameScene) -> Vec<usize> {
    scene
        .bodies()
        .filter(|(_, placement)| {
            placement.subteam.eq_ignore_ascii_case("police") && !placement.is_gone()
        })
        .map(|(number, _)| number)
        .collect()
}

fn eliminate_state(scene: &GameScene) -> Vec<String> {
    crate::logic::pol::runtime::with(&scene.level.assets, |rt| {
        rt.registry()
            .task_nodes()
            .iter()
            .filter(|node| {
                matches!(
                    node.kind,
                    crate::logic::pol::task::TaskKind::Eliminate { .. }
                )
            })
            .map(|node| {
                format!(
                    "{:?} internal={:?} published={:?} enabled={} watched={:?}",
                    node.kind,
                    node.internal(),
                    node.published(),
                    node.enabled(),
                    node.watched()
                )
            })
            .collect::<Vec<String>>()
    })
}

fn tony_join(scene: &GameScene) -> i32 {
    crate::logic::pol::runtime::with(&scene.level.assets, |rt| rt.counter("tony_join"))
        .unwrap_or(-1)
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn tony_speaks_up_once_the_stone_park_police_is_cleared() {
    kdr112_reset();
    let mut house = real_level("h_sandbox");
    let Some(mut park) = house.arrive_at_named_level("stone_park", None) else {
        panic!("stone_park must load as a named-level destination");
    };
    kdr112_settle(&mut park, 200);
    let police = police_bodies(&park);
    eprintln!(
        "police on stone_park: {police:?}, tony_join={}",
        tony_join(&park)
    );
    assert!(
        !police.is_empty(),
        "СТЕНД НЕ СОБРАЛСЯ: на stone_park нет полиции"
    );
    let killer = kdr112_body(&park, "player");
    for body in police {
        park.debug_kill_body(body, Some(killer));
        kdr112_run_frames(&mut park, 3);
    }
    // Сцена `sscene((run(tony,26,35) | camfollow(tony)) & say(tony,tony_join__start))`: Тони
    // бежит к отряду и сам открывает окно реплики. Ждём окно (бег — живые кадры).
    let mut spoke = false;
    for _ in 0..400 {
        kdr112_run_frames(&mut park, 1);
        if park.say.window.is_some() {
            spoke = true;
            break;
        }
    }
    for line in eliminate_state(&park) {
        if line.contains("stone_park") {
            eprintln!("ELIM {line}");
        }
    }
    assert!(
        spoke,
        "зачистка полиции завершает eliminate(police, stone_park), и tony_join_trigger \
         (`__sys.act:358`) запускает сцену: Тони сам заговаривает"
    );
}

/// Состояние `eliminate(police, stone_park)` — сырое `internal` задачи.
fn park_police_task(scene: &GameScene) -> Option<crate::logic::pol::task::TaskState> {
    crate::logic::pol::runtime::with(&scene.level.assets, |rt| {
        rt.registry()
            .task_nodes()
            .iter()
            .find(|node| {
                matches!(
                    &node.kind,
                    crate::logic::pol::task::TaskKind::Eliminate { faction, level }
                        if faction.eq_ignore_ascii_case("police")
                            && level.eq_ignore_ascii_case("stone_park")
                )
            })
            .map(|node| node.internal())
    })
}

/// Наблюдаемые eliminate — ТЕЛА, а не имена: смерть одного из одноимённых не вычёркивает соседей
/// (`62CC60` ищет узел по номеру сущности, `{ДИЗ 0x62CCA4}`). Задача завершается только со смертью
/// последнего.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn eliminate_completes_only_after_the_last_of_several_same_named_bodies() {
    kdr112_reset();
    let mut house = real_level("h_sandbox");
    let Some(mut park) = house.arrive_at_named_level("stone_park", None) else {
        panic!("stone_park must load as a named-level destination");
    };
    kdr112_settle(&mut park, 200);
    let police = police_bodies(&park);
    // Имя, которое носят хотя бы два тела группы.
    let mut by_name: std::collections::BTreeMap<String, Vec<usize>> =
        std::collections::BTreeMap::new();
    for &body in &police {
        by_name
            .entry(park.body(body).sys_name.clone())
            .or_default()
            .push(body);
    }
    let Some((name, twins)) = by_name.iter().find(|(_, bodies)| bodies.len() >= 2) else {
        panic!("СТЕНД НЕ СОБРАЛСЯ: на stone_park нет одноимённых тел полиции: {by_name:?}");
    };
    let last = *twins.last().expect("two or more");
    eprintln!("twins {name:?}: {twins:?}; police {police:?}");
    let killer = kdr112_body(&park, "player");
    for &body in police.iter().filter(|&&body| body != last) {
        park.debug_kill_body(body, Some(killer));
        kdr112_run_frames(&mut park, 3);
    }
    assert_eq!(
        park_police_task(&park),
        Some(crate::logic::pol::task::TaskState::NotCompleted),
        "жив последний {name:?} (#{last}) — задача не завершена: одноимённые умершие сняли только \
         свои записи"
    );
    park.debug_kill_body(last, Some(killer));
    kdr112_run_frames(&mut park, 3);
    assert_eq!(
        park_police_task(&park),
        Some(crate::logic::pol::task::TaskState::Completed),
        "смерть последнего тела группы завершает eliminate"
    );
}

/// Перешедший на сторону игрока выбывает из `eliminate`, как убитый: `sub_5287F0` рассылает
/// событие 9 словаря задач (`{ДИЗ 0x528AC9}` → `sub_5C2250`), на которое `sub_62C740` подписал
/// тот же `sub_62CC60`, что и на смерть. Без этого взломанные роботы Синдиката держали
/// `eliminate(syndicate,hide_fact)` ВЗ вечно, и эпизод 1 не кончался.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_body_that_joins_the_player_leaves_the_eliminate_count() {
    kdr112_reset();
    let mut house = real_level("h_sandbox");
    let Some(mut park) = house.arrive_at_named_level("stone_park", None) else {
        panic!("stone_park must load as a named-level destination");
    };
    kdr112_settle(&mut park, 200);
    let police = police_bodies(&park);
    let (&joiner, killed) = police
        .split_last()
        .expect("СТЕНД НЕ СОБРАЛСЯ: на stone_park нет полиции");
    let killer = kdr112_body(&park, "player");
    for &body in killed {
        park.debug_kill_body(body, Some(killer));
        kdr112_run_frames(&mut park, 3);
    }
    assert_eq!(
        park_police_task(&park),
        Some(crate::logic::pol::task::TaskState::NotCompleted),
        "последний полицейский #{joiner} ещё на своей стороне"
    );
    assert!(park.recruit_into_player_squad(joiner));
    kdr112_run_frames(&mut park, 3);
    assert_eq!(
        park_police_task(&park),
        Some(crate::logic::pol::task::TaskState::Completed),
        "перешедший к игроку снят с наблюдения — задача завершена"
    );
}
