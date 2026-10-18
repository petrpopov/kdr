//! Раны: `sub_526BE0` пересчитывает каналы A[10] (точность) и A[13] (ловкость) при КАЖДОЙ смене ОЗ
//! — `{ДИЗ 0x526C27}` доля = ΔОЗ/макс, `{ДИЗ 0x526C3E}` канал += trunc(база записи × доля), кламп
//! `[0, база]` у писателей `sub_5140D0`/`sub_514140`; полное здоровье ставит ровно запись (ветка
//! `0x526C73`).
//!
//! Вес: читатели оригинала (`sub_516B20` предела, `sub_581A90` перевеса) ходят по ЖИВОЙ
//! силе (база + бонус ношения); у порта пересчёт `refresh_movement_of` — перед вратами
//! ходьбы и показом веса листа/прилавка, из текущего инвентаря и каналов.

use crate::common::game_dir;
use std::rc::Rc;
use std::time::Duration;

use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::items::ItemTables;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

const WIDTH: i32 = 800;
const HEIGHT: i32 = 600;

fn load(seed: u32) -> Option<GameScene> {
    let base = game_dir();
    kdgame::logic::pol::runtime::install(kdgame::logic::pol::runtime::PolRuntime::from_sources(
        Vec::new(),
    ));
    kdgame::logic::campaign::reset();
    kdgame::logic::squad::roster::reset();
    kdgame::logic::rng::pin_seed(Some(seed));
    let assets = Rc::new(Assets::new(base));
    let mut scene = GameScene::load_debug(
        assets,
        "h_house",
        &DebugOptions::default(),
        &Default::default(),
    )
    .ok()?;
    scene.debug_set_frame_size(WIDTH as u32, HEIGHT as u32);
    Some(scene)
}

fn tick(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_millis(50), &mut ctx);
}

/// Кадровое наполнение виджетов без GPU — `interface_overlay` (тот же рендер-проход,
/// что рисует игру; приём `parity_levelup.rs`): без него лист остаётся с плейсхолдерами
/// таблицы.
fn sync_sheet(scene: &mut GameScene) {
    let _ = scene.debug_interface_picture_keys();
}

fn press_key(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for state in [
        skin_ui::scene::UiElementState::Pressed,
        skin_ui::scene::UiElementState::Released,
    ] {
        scene.on_event(
            skin_ui::scene::UiEvent::Key {
                code,
                state,
                repeat: false,
            },
            &mut ctx,
        );
    }
}

fn body_by_name(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("на уровне стоит {sys_name}"))
}

fn set_rounds(scene: &mut GameScene, body: usize, tables: &ItemTables, count: i32) {
    let placement = scene.body_mut(body);
    if let Some((slot, _)) = kdgame::logic::carried::armed_slot(&placement.inventory, tables) {
        assert!(kdgame::logic::carried::set_rounds(
            &mut placement.inventory,
            slot,
            count
        ));
    }
}

/// Ранит игрока настоящими пулями контролёра, пока ОЗ не упадёт ниже половины.
fn wound_player_until(scene: &mut GameScene, tables: &ItemTables, shooter: usize, victim: usize) {
    let max = scene.body(victim).health.expect("у игрока есть ОЗ").max;
    let below = max / 2;
    scene.body_mut(victim).health = Some(kdgame::logic::health::Health { current: max, max });
    scene.body_mut(shooter).accuracy = Some(999.0);
    for _ in 0..40 {
        scene.body_mut(shooter).current_mp = Some(500);
        set_rounds(scene, shooter, tables, 10);
        assert!(scene.debug_fire_between(shooter, victim));
        scene.debug_finish_shot();
        if scene.is_gone(victim) {
            panic!("раненый игрок не обязан умирать");
        }
        if scene.body(victim).health.expect("ОЗ").current < below {
            return;
        }
    }
    panic!("40 попаданий в упор не могут не ранить ниже {below}");
}

/// Раны снижают ЖИВЫЕ каналы точности и ловкости — и лист персонажа это показывает
/// (`sub_46D580` читает канал A[10], не запись).
#[test]
fn wounds_lower_the_live_accuracy_and_dexterity_channels() {
    let Some(mut scene) = load(0x1e7e_1e7e) else {
        return;
    };
    let tables = Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"));
    let player = body_by_name(&scene, "player");
    let shooter = body_by_name(&scene, "controller");
    let (record_accuracy, record_dexterity) = (
        scene.body(player).record_accuracy,
        scene.body(player).record_dexterity,
    );
    assert!(
        record_accuracy > 0 && record_dexterity > 0,
        "у игрока есть записи статов"
    );
    assert_eq!(
        scene.body(player).accuracy,
        Some(record_accuracy as f32),
        "до ран канал = записи"
    );
    assert!(scene.debug_teleport_body_beside(shooter, player));
    // Ранение долей здоровья: ОЗ ниже половины обязано опустить оба канала
    // (`trunc(база × Δ/макс)` при Δ ≈ −макс/2 — это −база/2 и больше).
    wound_player_until(&mut scene, &tables, shooter, player);
    let wounded_accuracy = scene.body(player).accuracy.expect("канал точности");
    let wounded_dexterity = scene.body(player).dexterity.expect("канал ловкости");
    assert!(
        wounded_accuracy < record_accuracy as f32,
        "точность {wounded_accuracy} ниже записи {record_accuracy}"
    );
    assert!(
        wounded_dexterity < record_dexterity,
        "ловкость {wounded_dexterity} ниже записи {record_dexterity}"
    );
    // Лист персонажа показывает РАНЕНУЮ точность (канал, не запись).
    scene.debug_select(player);
    press_key(&mut scene, KeyCode::KeyI);
    tick(&mut scene);
    sync_sheet(&mut scene);
    let shown = scene
        .debug_screen_widget_text("InventoryScreen", "accuracy")
        .expect("виджет accuracy есть");
    let shown: i32 = shown.trim().parse().expect("в виджете число");
    let bonus = scene.body(player).accuracy_bonus - scene.body(player).run_accuracy_debt;
    assert_eq!(
        shown,
        (wounded_accuracy as i32 + bonus).max(0),
        "лист показывает канал (плюс бонус ношения, минус долг бега — тот же канал выстрела)"
    );
    // Полное здоровье ставит ровно запись (`sub_526BE0`, ветка 0x526C73).
    let max = scene.body(player).health.expect("ОЗ").max;
    scene.debug_cheat_squad_health(max);
    assert_eq!(
        scene.body(player).accuracy,
        Some(record_accuracy as f32),
        "полное ОЗ = запись"
    );
    assert_eq!(scene.body(player).dexterity, Some(record_dexterity));
}

/// Бонус силы доходит до ЖИВОЙ проверки веса: лимит растёт с бонусом (лист показывает
/// новый максимум), а убитый в ноль лимит ПЕРЕВЕШИВАЕТ и ходьба отказывает — врата
/// `sub_581A90` читают живую сумму базы и бонуса, не снимок загрузки.
#[test]
fn strength_bonus_reaches_the_live_weight_check() {
    let Some(mut scene) = load(0x1e7e_1e7e) else {
        return;
    };
    let player = body_by_name(&scene, "player");
    let strength = scene.body(player).strength.expect("сила есть");
    let carried = scene
        .body(player)
        .movement
        .as_ref()
        .expect("движение есть")
        .carried_weight;

    // Бонус силы: лимит = (сила + бонус)/2.5 — показ листа пересчитывается на кадре.
    scene.body_mut(player).strength_bonus += 50;
    scene.debug_select(player);
    press_key(&mut scene, KeyCode::KeyI);
    tick(&mut scene);
    sync_sheet(&mut scene);
    let weight_text = scene
        .debug_screen_widget_text("InventoryScreen", "weight")
        .expect("виджет weight есть");
    let expected_max = ((strength + 50) as f32 / 2.5).round() as i32;
    assert!(
        weight_text.contains(&format!("/{expected_max:02}"))
            || weight_text.contains(&format!("/{expected_max}")),
        "лист показывает живой лимит {expected_max}: {weight_text}"
    );

    // Убитый в ноль лимит: перевес — и клик «идти» отказывает (врата sub_581A90).
    scene.body_mut(player).strength_bonus -= 50 + strength;
    press_key(&mut scene, KeyCode::Escape);
    tick(&mut scene);
    assert!(
        scene
            .body(player)
            .movement
            .as_ref()
            .expect("движение")
            .carried_weight
            > 0.0
    );
    scene.debug_select(player);
    let hex = (0..kdgame::logic::grid::EDGES)
        .find_map(|dir| {
            let grid = scene.debug_grid()?;
            let (x, y) = grid.coords(scene.body(player).hex)?;
            let (nx, ny) = kdgame::logic::hex::neighbour(x, y, dir)?;
            grid.index(nx, ny)
        })
        .expect("у клетки игрока есть сосед");
    scene.debug_set_cursor_hex(Some(hex));
    let (manager, _) = scene.debug_cursor_over_pick(WIDTH, HEIGHT);
    assert_eq!(
        manager,
        kdgame::logic::cursor_manager::CursorManager::Move,
        "соседняя клетка — приказ хода"
    );
    scene.debug_tactical_click();
    assert!(
        !scene.is_moving(),
        "перевес: ходьба отказывает (живой лимит {} кг против {:.1} ношеных)",
        0,
        carried
    );

    // Возврат бонуса: та же дверь ходит.
    scene.body_mut(player).strength_bonus += strength;
    scene.debug_tactical_click();
    assert!(scene.is_moving(), "без перевеса ходьба идёт");
}

/// Лист персонажа показывает опыт, уровень, порог следующего и мораль (`sub_46D580`), а «+»/«−» видны только когда есть что вкладывать/снимать (`sub_58B1B0`).
#[test]
fn the_character_sheet_shows_progress_and_gates_the_level_buttons() {
    let Some(mut scene) = load(0x1e7e_1e7e) else {
        return;
    };
    let player = body_by_name(&scene, "player");
    {
        let experience = scene
            .body_mut(player)
            .experience
            .as_mut()
            .expect("у игрока есть опыт");
        experience.exp = 1234;
        experience.free_points = 0;
        experience.morale = 7;
        experience.morale_max = 90;
    }
    let level = scene.body(player).experience.expect("опыт").level;
    scene.debug_select(player);
    press_key(&mut scene, KeyCode::KeyI);
    tick(&mut scene);
    sync_sheet(&mut scene);
    let text = |scene: &GameScene, widget: &str| {
        scene
            .debug_screen_widget_text("InventoryScreen", widget)
            .unwrap_or_else(|| panic!("виджет {widget} есть"))
    };
    assert_eq!(text(&scene, "experience"), "1234");
    assert_eq!(text(&scene, "level"), (level + 1).to_string());
    assert_ne!(text(&scene, "next_level"), "", "порог следующего уровня");
    assert_eq!(text(&scene, "moral"), "007/090");
    let visible = |scene: &GameScene, widget: &str| {
        scene
            .debug_screen_widget_visible("InventoryScreen", widget)
            .unwrap_or_else(|| panic!("кнопка {widget} есть"))
    };
    assert!(
        !visible(&scene, "strength_flash_plus") && !visible(&scene, "strength_flash_minus"),
        "без свободных очков обе кнопки скрыты"
    );
    scene
        .body_mut(player)
        .experience
        .as_mut()
        .expect("опыт")
        .free_points = 3;
    sync_sheet(&mut scene);
    assert!(
        visible(&scene, "health_flash_plus"),
        "со свободными очками «+» видна"
    );
    assert!(
        !visible(&scene, "health_flash_minus"),
        "«−» скрыта, пока нечего снимать"
    );
}

/// Проверка силы при надевании (`sub_52CC20` в `sub_527F80`) читает ЖИВУЮ силу `sub_516760` =
/// база + бонус, как лист и вес. Живой случай ВЗ: Максиму с 58 на листе (база + повышения)
/// не давали ствол с требованием 55 — проверка брала голую базу `people.txt`.
#[test]
fn strength_bonus_reaches_the_wear_check() {
    let Some(mut scene) = load(0x1e7e_1e7e) else {
        return;
    };
    let tables = ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов");
    let player = body_by_name(&scene, "player");
    scene.debug_select(player);
    scene.debug_open_screen(kdgame::logic::screens::GameScreenState::Inventory);
    scene.debug_set_frame_size(1280, 720);

    let layout = scene
        .debug_inventory_layout()
        .expect("раскладка инвентаря открывается");
    let hands = layout
        .groups
        .iter()
        .find(|group| group.def.name == "S_HANDS")
        .expect("S_HANDS в раскладке");
    let rect = hands.items.first().expect("в руках ствол").rect;
    let (x, y) = ((rect[0] + rect[2]) / 2, (rect[1] + rect[3]) / 2);

    scene.debug_click_inventory_slot(x, y);
    let gun = scene
        .debug_held_description()
        .expect("ствол взят на курсор");
    let need = tables
        .weapons
        .get(&gun)
        .expect("ствол в weapons.txt")
        .strength;
    assert!(need > 0, "у {gun} есть требование силы");

    // База ноль, бонус покрывает: живая сила = требованию, ствол ложится в руки.
    scene.body_mut(player).strength = Some(0);
    scene.body_mut(player).strength_bonus = need;
    scene.debug_click_inventory_slot(x, y);
    assert_eq!(
        scene.debug_held_description(),
        None,
        "база 0 + бонус {need}: ствол в руках"
    );

    // Без бонуса той же базы не хватает — отказ, ствол остаётся на курсоре.
    scene.debug_click_inventory_slot(x, y);
    assert_eq!(
        scene.debug_held_description().as_deref(),
        Some(gun.as_str())
    );
    scene.body_mut(player).strength_bonus = 0;
    scene.debug_click_inventory_slot(x, y);
    assert_eq!(
        scene.debug_held_description().as_deref(),
        Some(gun.as_str()),
        "без бонуса силы не хватает"
    );
}
