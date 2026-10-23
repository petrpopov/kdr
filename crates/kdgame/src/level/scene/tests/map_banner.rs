//! YOLO «Карта … загружена» на настоящей карте: надпись встаёт с первым кадром интерфейса и рисуется цветом своей игры; без галки её нет; консольная `map` называет карту без режима разработчика и показывает надпись снова.
use super::*;
use crate::core::config::YOLO_MAP_BANNER_KEY;
use crate::level::scene::tactical::set_test_flag;
use crate::level::scene::ui::BannerStyle;

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_map_banner_names_the_map_in_the_games_colours() {
    set_test_flag(YOLO_MAP_BANNER_KEY, Some(true));
    let mut scene = real_level("h_house");
    assert_eq!(
        scene.ui.map_banner.shown_text(),
        None,
        "до первого кадра надписи нет"
    );
    let frame = scene.interface_overlay(800, 600);
    let title = scene.map_title();
    assert_ne!(title, "h_house", "у h_house есть LevelName");
    let shown = scene
        .ui
        .map_banner
        .shown_text()
        .expect("надпись встала с первым кадром")
        .to_owned();
    assert!(shown.contains(&title), "надпись называет карту: {shown}");
    let style = BannerStyle::of(scene.level.assets.game());
    let text_colour = crate::level::ui::text_color(style.text);
    // Первый кадр — начало проявления: цвет текста тот же, непрозрачность ещё мала.
    assert!(
        frame
            .quads
            .iter()
            .any(|quad| quad.color[..3] == text_colour[..3] && quad.dst[1] >= 28),
        "буквы надписи цветом игры {:06X}",
        style.text
    );

    // Консоль: имя карты без режима разработчика, надпись заново.
    crate::core::dev_mode::set_thread_override(Some(false));
    scene.debug.console.lines.clear();
    scene.console_execute("map");
    // Первая строка — эхо команды; ответ называет карту и её системное имя.
    let output = scene.debug.console.lines[1..].join("\n");
    assert!(
        output.contains(&title) && output.contains("h_house"),
        "{output}"
    );
    // Надпись встаёт заново со следующим кадром интерфейса.
    let _ = scene.interface_overlay(800, 600);
    assert!(
        scene
            .ui
            .map_banner
            .shown_text()
            .is_some_and(|shown| shown.contains(&title)),
        "надпись снова на экране"
    );
    crate::core::dev_mode::set_thread_override(None);

    // Без галки на новой карте надписи нет.
    set_test_flag(YOLO_MAP_BANNER_KEY, Some(false));
    let mut plain = real_level("h_house");
    let _ = plain.interface_overlay(800, 600);
    assert_eq!(plain.ui.map_banner.shown_text(), None);
    set_test_flag(YOLO_MAP_BANNER_KEY, None);
}
