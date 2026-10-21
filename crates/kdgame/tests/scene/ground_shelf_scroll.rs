//! Полка земли листается кнопками `ground_to_left`/`ground_to_right` ({ДИЗ} `sub_46D370` →
//! `sub_485F60`): шаг одна клетка на нажатие, повтор после 0.6 с удержания, сброс при открытии
//! экрана. Без прокрутки выросшая вправо полка рисовалась поверх HUD (замер владельца).

use crate::common::{game_dir, maps_dir};
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::screens::GameScreenState;
use kdgame::logic::turn::{side_of_team, Side};
use kdgame::testkit::run_frames;
use skin_ui::scene::{GpuScene, UiElementState, UiEvent, UiMouseButton};
use std::rc::Rc;

const WIDTH: i32 = 1280;
const HEIGHT: i32 = 720;

fn load() -> Option<GameScene> {
    let bytes = std::fs::read(maps_dir().join("h_house.mllev")).ok()?;
    runtime::install(PolRuntime::from_sources(Vec::new()));
    campaign::reset();
    kdgame::logic::rng::pin_seed(Some(0x5EED_6001));
    GameScene::load_from_bytes(Rc::new(Assets::new(game_dir())), "h_house", &bytes).ok()
}

fn ground_scroll(scene: &mut GameScene) -> i32 {
    let layout = scene.debug_inventory_layout().expect("раскладка инвентаря");
    layout
        .groups
        .iter()
        .find(|group| group.def.name == "S_GROUND")
        .expect("S_GROUND в раскладке")
        .scroll
}

/// Живой путь мыши: курсор в точку, левая кнопка в `state`.
fn mouse(scene: &mut GameScene, (x, y): (i32, i32), state: UiElementState) {
    let mut ctx = kdgame::testkit::ctx();
    scene.on_event(
        UiEvent::CursorPosition {
            physical: (f64::from(x), f64::from(y)),
        },
        &mut ctx,
    );
    scene.on_event(
        UiEvent::MouseButton {
            button: UiMouseButton::Left,
            state,
        },
        &mut ctx,
    );
}

fn button_center(scene: &mut GameScene, widget: &str) -> (i32, i32) {
    let [left, top, right, bottom] = scene
        .debug_screen_widget_rect("InventoryScreen", widget, WIDTH, HEIGHT)
        .unwrap_or_else(|| panic!("InventoryScreen/{widget} есть в таблице"));
    ((left + right) / 2, (top + bottom) / 2)
}

#[test]
fn the_ground_shelf_scrolls_with_its_buttons_and_resets_on_open() {
    let Some(mut scene) = load() else {
        return;
    };
    let hero = scene
        .bodies()
        .find(|(_, body)| {
            side_of_team(&body.team) == Some(Side::Player)
                && body.health.is_some()
                && !body.is_gone()
        })
        .map(|(index, _)| index)
        .expect("на h_house есть боец отряда");
    let at = scene.body(hero).position;
    // Сорок копий первой вещи бойца у его ног: полка 27 клеток шириной их не вмещает.
    let item = scene
        .body(hero)
        .inventory
        .iter_items()
        .map(|(_, item)| item.clone())
        .next()
        .expect("у бойца h_house есть вещи");
    for _ in 0..40 {
        scene.debug_add_world_drop(item.clone(), at);
    }
    assert!(scene.debug_select(hero));
    scene.debug_open_screen(GameScreenState::Inventory);
    scene.debug_set_frame_size(WIDTH as u32, HEIGHT as u32);
    assert_eq!(ground_scroll(&mut scene), 0);
    let right = button_center(&mut scene, "ground_to_right");
    mouse(&mut scene, right, UiElementState::Pressed);
    assert_eq!(ground_scroll(&mut scene), -1, "нажатие — одна клетка");
    // Удержание: до 0.6 с повтора нет (кадр теста — `testkit::DT`), после — шаг каждый кадр.
    run_frames(&mut scene, 3);
    assert_eq!(
        ground_scroll(&mut scene),
        -1,
        "в первые доли секунды повтора нет"
    );
    run_frames(&mut scene, 60);
    let held = ground_scroll(&mut scene);
    assert!(
        held < -1,
        "после 0.6 с удержания полка листается сама: {held}"
    );
    mouse(&mut scene, right, UiElementState::Released);
    run_frames(&mut scene, 10);
    assert_eq!(
        ground_scroll(&mut scene),
        held,
        "отпустили — прокрутка стоит"
    );

    let left = button_center(&mut scene, "ground_to_left");
    mouse(&mut scene, left, UiElementState::Pressed);
    mouse(&mut scene, left, UiElementState::Released);
    assert_eq!(ground_scroll(&mut scene), held + 1);

    // Повторное открытие экрана — `Fill`, прокрутка с нуля.
    scene.debug_open_screen(GameScreenState::None);
    scene.debug_open_screen(GameScreenState::Inventory);
    assert_eq!(ground_scroll(&mut scene), 0);
}
