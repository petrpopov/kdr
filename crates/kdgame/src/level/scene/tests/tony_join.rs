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
