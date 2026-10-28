//! HD-картинки интерфейса УРОВНЯ на настоящем `h_house`: HUD и экраны раскладываются в логических пикселях, как с оригиналами; тяжёлые фоны экранов грузятся при первом показе; дробный масштаб интерфейса включается только вместе с HD; при выключенной опции всё как раньше.
//! Синтетический HD-слой — `kdgame::testkit::hd_overlay` (картинки игры, увеличенные «ближайшим» в 4 раза); один тест читает настоящие HD-файлы установки и пропускается, если их нет.

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::level::ui::UiFrame;
use kdgame::logic::screens::GameScreenState;
use kdgame::testkit::hd_overlay::HdOverlay;
use std::rc::Rc;

const SCREENS: [&str; 4] = [
    "GameScreen",
    "PersonMonitor",
    "MessageWindow",
    "InventoryScreen",
];
const INVENTORY_BACKDROP: &str = "pictures/interface/InventoryScreen/inventory.tga";

fn load(assets: Assets) -> GameScene {
    kdgame::testkit::install_start_game_records_only(&assets);
    let mut scene = GameScene::load(Rc::new(assets), "h_house").expect("h_house грузится");
    scene.debug_set_frame_size(1280, 720);
    scene
}

/// Слой HD поверх игры: картинки нужных листов плюс фон инвентаря.
fn overlay_with_screens() -> HdOverlay {
    let plain = Assets::new(game_dir());
    let overlay = HdOverlay::new("level-hd");
    for screen in SCREENS {
        overlay.add_screen(&plain, screen);
    }
    assert!(
        overlay.written() > 20,
        "в слой попало мало картинок: {}",
        overlay.written()
    );
    overlay
}

/// Раскладка кадра без плотности текстур: ключ картинки, `dst` и `src` каждого квада.
fn layout(frame: &UiFrame) -> Vec<(String, [i32; 4], [i32; 4])> {
    frame
        .quads
        .iter()
        .map(|quad| (frame.textures[quad.texture].key.clone(), quad.dst, quad.src))
        .collect()
}

#[test]
fn an_hd_layer_changes_the_density_of_the_hud_and_not_its_layout() {
    let overlay = overlay_with_screens();
    let mut plain = {
        let _off = kdgame::shell::force_hd_art(false);
        load(Assets::new(game_dir()))
    };
    let _on = kdgame::shell::force_hd_art(true);
    let mut hd = load(overlay.assets(&game_dir()));

    let plain_footprint = plain.debug_interface_footprint();
    let hd_footprint = hd.debug_interface_footprint();
    assert_eq!(plain_footprint.hd_pictures, 0);
    assert!(
        hd_footprint.hd_pictures > 20,
        "HUD загрузился в HD: {hd_footprint:?}"
    );
    assert!(hd_footprint.hd_fonts > 0, "атласы шрифтов тоже HD");
    assert!(
        hd_footprint.deferred > 0,
        "тяжёлые фоны экранов ждут первого показа"
    );

    // Одна и та же картинка: тот же логический размер.
    for name in [
        "pictures/interface/GameScreen/metal2.tga",
        "pictures/interface/GameScreen/monitor.tga",
    ] {
        assert_eq!(
            hd.debug_picture_size(name),
            plain.debug_picture_size(name),
            "{name}"
        );
        assert!(hd.debug_picture_size(name).is_some(), "{name} загружен");
    }

    // Тот же кадр HUD: ключи, `dst` и `src` совпадают квад в квад.
    let hd_frame = hd.debug_interface_frame();
    assert_eq!(layout(&hd_frame), layout(&plain.debug_interface_frame()));
    assert!(
        hd_frame
            .textures
            .iter()
            .any(|texture| texture.image.scale > 1),
        "кадр рисует HD-текстуры"
    );
}

#[test]
fn a_heavy_hd_backdrop_loads_when_its_screen_is_first_shown() {
    let overlay = overlay_with_screens();
    let mut plain = {
        let _off = kdgame::shell::force_hd_art(false);
        load(Assets::new(game_dir()))
    };
    let _on = kdgame::shell::force_hd_art(true);
    let mut hd = load(overlay.assets(&game_dir()));

    assert_eq!(
        hd.debug_picture_size(INVENTORY_BACKDROP),
        None,
        "фон инвентаря не загружен заранее"
    );
    let before = hd.debug_interface_footprint();
    hd.debug_open_screen(GameScreenState::Inventory);
    plain.debug_open_screen(GameScreenState::Inventory);
    let hd_frame = hd.debug_interface_frame();
    let plain_frame = plain.debug_interface_frame();

    assert_eq!(
        hd.debug_picture_size(INVENTORY_BACKDROP),
        plain.debug_picture_size(INVENTORY_BACKDROP),
        "по требованию загрузился фон, и его логический размер — оригинала"
    );
    assert!(hd.debug_picture_size(INVENTORY_BACKDROP).is_some());
    let after = hd.debug_interface_footprint();
    assert!(after.deferred < before.deferred, "{before:?} -> {after:?}");
    assert!(hd_frame.textures.iter().any(|texture| texture
        .key
        .eq_ignore_ascii_case(INVENTORY_BACKDROP)
        && texture.image.scale > 1));
    assert_eq!(layout(&hd_frame), layout(&plain_frame));
}

#[test]
fn the_fractional_auto_scale_needs_hd_pictures() {
    let overlay = overlay_with_screens();
    let mut plain = {
        let _off = kdgame::shell::force_hd_art(false);
        load(Assets::new(game_dir()))
    };
    let _on = kdgame::shell::force_hd_art(true);
    let mut hd = load(overlay.assets(&game_dir()));
    for scene in [&mut plain, &mut hd] {
        scene.debug_set_frame_size_scaled(2560, 1440, 1);
        scene.debug_recompute_ui_scale(1.0);
    }
    assert_eq!(plain.debug_ui_scale_exact(), 1.0, "без HD — целый ×1");
    assert_eq!(hd.debug_ui_scale_exact(), 1.3125, "с HD — дробный");
}

/// Опция выключена: слой лежит, а уровень его не берёт — те же картинки и тот же кадр, что без слоя.
#[test]
fn with_the_option_off_the_hd_layer_is_ignored() {
    let overlay = overlay_with_screens();
    let _off = kdgame::shell::force_hd_art(false);
    let mut plain = load(Assets::new(game_dir()));
    let mut layered = load(overlay.assets(&game_dir()));
    let footprint = layered.debug_interface_footprint();
    assert_eq!(footprint, plain.debug_interface_footprint());
    assert_eq!(footprint.hd_pictures, 0);
    assert_eq!(footprint.deferred, 0);
    assert_eq!(
        layout(&layered.debug_interface_frame()),
        layout(&plain.debug_interface_frame())
    );
    layered.debug_set_frame_size_scaled(2560, 1440, 1);
    layered.debug_recompute_ui_scale(1.0);
    assert_eq!(layered.debug_ui_scale_exact(), 1.0);
}

/// Настоящие HD-файлы установки (`kdrport_hd/`): те же проверки раскладки. Нет файлов — пропуск.
#[test]
fn the_shipped_hd_hud_lays_out_like_the_originals() {
    let assets = Assets::new(game_dir());
    let probe = "pictures/interface/GameScreen/metal2.tga";
    if assets.hd_picture(probe).is_none() {
        kdgame::testkit::skip::no_data("нет kdrport_hd с картинками интерфейса уровня");
        return;
    }
    let mut plain = {
        let _off = kdgame::shell::force_hd_art(false);
        load(Assets::new(game_dir()))
    };
    let _on = kdgame::shell::force_hd_art(true);
    let mut hd = load(assets);
    let footprint = hd.debug_interface_footprint();
    assert!(footprint.hd_pictures > 20, "{footprint:?}");
    assert_eq!(
        hd.debug_picture_size(probe),
        plain.debug_picture_size(probe)
    );
    assert_eq!(
        layout(&hd.debug_interface_frame()),
        layout(&plain.debug_interface_frame())
    );
    // Экран с тяжёлым настоящим фоном: после показа раскладка снова та же.
    hd.debug_open_screen(GameScreenState::Inventory);
    plain.debug_open_screen(GameScreenState::Inventory);
    assert_eq!(
        layout(&hd.debug_interface_frame()),
        layout(&plain.debug_interface_frame())
    );
}
