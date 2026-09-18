//! D16/D17 (P1): кошелёк и справочник знаний — состояние КАМПАНИИ, переживающее
//! реальный переход карты. Снято с sub_52BAD0 (кошелёк-синглтон) и 50EC10 (архивы
//! знаний — часть сохранения); НЕ запись запуска оригинала. Аудит:
//! docs/audit/2026-09-10-gameplay-followup.md §1–2; пробы-источник:
//! docs/audit/probes/2026-09-10-followup.rs (перенесены дословно, KDR-147 волна 2).
//!
//! Контракт: обычный переход карты НЕ создаёт кошелёк/справочник заново; сброс —
//! только новая игра. Повторная выдача уже выданного набора знаний после перехода
//! не добавляет записей.

use kdgame::level::scene::GameScene;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::pol::world::ScriptWorld;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCmd, SceneCtx, SceneNode};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::{path::PathBuf, rc::Rc, time::Duration};

fn load() -> GameScene {
    let base = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    assert!(
        base.is_dir(),
        "реальные ассеты игры обязательны: это ошибка, не skip"
    );
    runtime::install(PolRuntime::from_sources(Vec::<(String, Vec<u8>)>::new()));
    GameScene::load(Rc::new(Assets::new(base)), "h_house").expect("реальный h_house")
}

fn cross(scene: &mut GameScene) -> Box<dyn GpuScene> {
    ScriptWorld::request_level(scene, "china_town");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for _ in 0..20 {
        if let SceneCmd::Switch(SceneNode::Gpu(next)) =
            scene.tick(Duration::from_millis(16), &mut ctx)
        {
            return next;
        }
    }
    panic!("реальный тик не завершил запрошенный переход карты");
}

#[test]
fn money_survives_actual_scene_transition() {
    let mut scene = load();
    ScriptWorld::give_money(&mut scene, 1234);
    let before = scene.debug_money();
    let next = cross(&mut scene);
    let next = next
        .as_any()
        .downcast_ref::<GameScene>()
        .expect("прибывшая GameScene");
    let after = next.debug_money();
    eprintln!("AUDIT_MONEY before={before} after={after}");
    assert_eq!(
        after, before,
        "кошелёк — состояние кампании, не дефолт новой карты (52BAD0)"
    );
}

#[test]
fn handbook_survives_actual_scene_transition() {
    let mut scene = load();
    assert!(
        scene.debug_give_set("database_06"),
        "реальный набор обязан добавить записи"
    );
    assert!(
        !scene.debug_give_set("database_06"),
        "повторная выдача до перехода ничего не добавляет"
    );
    let mut next = cross(&mut scene);
    let next = next
        .as_any_mut()
        .downcast_mut::<GameScene>()
        .expect("прибывшая GameScene");
    let added_again = next.debug_give_set("database_06");
    eprintln!("AUDIT_HANDBOOK duplicated_after_adds_new={added_again}");
    assert!(
        !added_again,
        "переход карты не забывает уже приобретённые знания (50EC10 — архив запуска)"
    );
}

#[test]
fn two_transitions_and_back_keep_the_wallet() {
    let mut scene = load();
    ScriptWorld::give_money(&mut scene, 777);
    let before = scene.debug_money();
    // Туда: h_house -> china_town.
    let mut next = cross(&mut scene);
    let next = next
        .as_any_mut()
        .downcast_mut::<GameScene>()
        .expect("прибывшая GameScene");
    assert_eq!(next.debug_money(), before, "первый переход сохранил сумму");
    // Обратно: china_town -> h_house.
    ScriptWorld::request_level(&mut *next, "h_house");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for _ in 0..20 {
        if let SceneCmd::Switch(SceneNode::Gpu(back)) =
            next.tick(Duration::from_millis(16), &mut ctx)
        {
            let back = back
                .as_any()
                .downcast_ref::<GameScene>()
                .expect("вернувшаяся GameScene");
            assert_eq!(
                back.debug_money(),
                before,
                "и возврат тоже: кошелёк один на запуск"
            );
            return;
        }
    }
    panic!("обратный переход не завершился");
}

#[test]
fn treatment_spends_mp_and_starts_original_effect() {
    // D20 ≙ `sub_52E540`: заряд → цена MP (`sub_518DF0`, поле `mp_to_activate`) → HP →
    // сообщение `aiu_got_health` + эффект `hit_medikit` (`sub_529C10` → `sub_547070`).
    // Проба-источник: docs/audit/probes/2026-09-10-followup.rs (KDR-147 волна 4).
    use kdgame::logic::carried::Carried;
    let mut scene = load();
    let actor = scene
        .bodies()
        .find(|(_, p)| p.sys_name == "player")
        .map(|(n, _)| n)
        .expect("тело игрока");
    scene.debug_force_combat_flag(true);
    scene.debug_set_current_mp(actor, 100);
    assert!(scene.debug_set_body_health(actor, 1));
    assert!(scene.debug_put_in_backpack(
        actor,
        Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(24),
        }
    ));
    let mp_before = scene.body(actor).current_mp.expect("пул MP");
    let result = scene.debug_use_medikit(actor).expect("лечение исполняется");
    let mp_after = scene.body(actor).current_mp.expect("пул MP");
    let effect = scene.debug_effect_systems().contains(&"hit_medikit");
    eprintln!(
        "AUDIT_TREAT restored={} spent_charge={} mp_before={mp_before} mp_after={mp_after} hit_medikit={effect}",
        result.restored, result.spent
    );
    assert!(
        mp_after < mp_before && effect,
        "sub_52E540 списывает MP и запускает hit_medikit"
    );
}

#[test]
fn empty_medikit_is_destroyed_after_the_operation() {
    // D20 ≙ `TreatmentManager` slot 6 = `sub_56FED0`: ПОСЛЕ завершённой лечебной операции
    // аптечка с нулевым остатком заряда удаляется и уничтожается, а не остаётся в инвентаре
    // предметом с зарядом 0. Аудит: docs/audit/2026-09-10-gameplay-followup.md §5 (D20);
    // docs/audit/2026-09-11-recon-contracts.md §4 («оставить с зарядом 0» — ограничение порта).
    use kdgame::logic::carried::Carried;
    let medikit = |charge: i32| Carried::Medikit {
        equipment: "standart_medikit".to_owned(),
        charge: Some(charge),
    };
    let find_medikit_charge = |scene: &GameScene, actor: usize| -> Option<i32> {
        scene
            .body(actor)
            .inventory
            .iter_items()
            .find_map(|(_, item)| match item {
                Carried::Medikit { charge, .. } => *charge,
                _ => None,
            })
    };
    let wounded_player = |scene: &mut GameScene| -> usize {
        let actor = scene
            .bodies()
            .find(|(_, p)| p.sys_name == "player")
            .map(|(n, _)| n)
            .expect("тело игрока");
        scene.debug_force_combat_flag(true);
        scene.debug_set_current_mp(actor, 100);
        assert!(scene.debug_set_body_health(actor, 1));
        // Стартовый лодаут игрока h_house сам несёт аптечку (`medikit_slot` ищет ПЕРВУЮ по
        // слотам) -- убираем их все, чтобы лечила ровно подложенная в тесте.
        let medikit_slots: Vec<usize> = scene
            .body(actor)
            .inventory
            .iter_items()
            .filter(|(_, item)| matches!(item, Carried::Medikit { .. }))
            .map(|(slot, _)| slot)
            .collect();
        let mut inventory = scene.body(actor).inventory.clone();
        for slot in medikit_slots {
            inventory.take(slot);
        }
        scene.body_mut(actor).inventory = inventory;
        actor
    };

    // Ветка 1: заряд ровно на одно лечение -> аптечка уничтожена, в инвентаре её больше нет.
    let mut scene = load();
    let actor = wounded_player(&mut scene);
    assert!(scene.debug_put_in_backpack(actor, medikit(6)));
    let hp_before = scene.body(actor).health.expect("HP игрока").current;
    let done = scene.debug_use_medikit(actor).expect("лечение исполняется");
    assert!(done.restored > 0, "лечение вернуло restoration");
    assert!(
        scene.body(actor).health.expect("HP игрока").current > hp_before,
        "HP вырос после операции"
    );
    assert_eq!(
        find_medikit_charge(&scene, actor),
        None,
        "пустая аптечка уничтожена (56FED0), а не осталась с зарядом 0"
    );

    // Ветка 2: заряд с остатком -> аптечка ОСТАЛАСЬ, заряд списан на потраченное.
    let mut scene = load();
    let actor = wounded_player(&mut scene);
    assert!(scene.debug_put_in_backpack(actor, medikit(24)));
    let done = scene.debug_use_medikit(actor).expect("лечение исполняется");
    assert_eq!(
        find_medikit_charge(&scene, actor),
        Some(24 - done.spent),
        "аптечка с остатком остаётся в инвентаре"
    );
}
