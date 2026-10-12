//! Ворота тюрьмы после штурма остаются открытыми и при возврате на карту — правка данных КДР
//! `_doors.act` (добавочный `kdrport_update/kdr/Scripts/acts/zzz_kdr_patches.act`): скриптовый `open` в память карты не пишется, а
//! `on_kill(gate_N)` — разовый сигнал, поэтому без парного триггера по состоянию `dead(gate_N)`
//! створки на возврате стояли закрытыми.

use super::*;

const GATE_DOORS: [(&str, &str); 2] = [("gate_1", "door_entr_01"), ("gate_2", "door_entrance02")];

fn door_open(scene: &GameScene, name: &str) -> bool {
    scene
        .debug_door_state(name)
        .unwrap_or_else(|| panic!("на prison нет двери {name}"))
        .0
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn prison_gates_blown_once_stay_open_when_the_squad_comes_back() {
    kdr112_reset();
    let mut house = real_level("h_sandbox");
    let Some(mut prison) = house.arrive_at_named_level("prison", None) else {
        panic!("prison must load as a named-level destination");
    };
    kdr112_settle(&mut prison, 200);
    for (_, door) in GATE_DOORS {
        assert!(!door_open(&prison, door), "СТЕНД: {door} закрыта до штурма");
    }
    let killer = kdr112_body(&prison, "player");
    for (gate, _) in GATE_DOORS {
        let body = kdr112_body(&prison, gate);
        prison.debug_kill_body(body, Some(killer));
        kdr112_run_frames(&mut prison, 5);
    }
    kdr112_settle(&mut prison, 200);
    for (_, door) in GATE_DOORS {
        assert!(
            door_open(&prison, door),
            "{door} открыта сразу после гибели мишени"
        );
    }

    let Some(mut away) = prison.arrive_at_named_level("gigamarket", None) else {
        panic!("gigamarket must load");
    };
    kdr112_settle(&mut away, 200);
    let Some(mut back) = away.arrive_at_named_level("prison", None) else {
        panic!("prison must load again");
    };
    kdr112_settle(&mut back, 200);
    kdr112_run_frames(&mut back, 40);
    for (gate, door) in GATE_DOORS {
        assert!(
            back.bodies()
                .all(|(_, placement)| placement.sys_name != gate || placement.is_gone()),
            "мишень {gate} на возврате мертва"
        );
        assert!(
            door_open(&back, door),
            "{door} открыта и после возврата на prison"
        );
    }
}
