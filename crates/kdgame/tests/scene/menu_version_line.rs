//! Низ главного меню на каждой игре: строка версии оригинала слева («Ver. 1.64.000» у ВЗ,
//! «Ver. 1.08 РЕМАСТЕР WWW.REALITY413.RU» у доремастера, у ремастера нет — номер нарисован на
//! фоне) и строка порта «KDRPort …» справа, видимая и щёлкаемая. Установки — по переменным
//! окружения; нет переменной — установка пропускается.
use kdgame::core::config::SystemConfig;
use kdgame::core::game_dir::GameKind;
use kdgame::data::Assets;
use kdgame::shell::scenes::MenuScene;
use skin_ui::scene::Scene;
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;

/// Переменная установки и игра, что на ней стоит.
const INSTALLS: &[(&str, GameKind)] = &[
    (kdr_test_paths::GAME_DIR, GameKind::KdrRemaster),
    (kdr_test_paths::STOCK_DIR, GameKind::PowerOfLaw),
    (kdr_test_paths::PC18_DIR, GameKind::PreRemaster18),
];

#[test]
fn each_game_draws_its_version_line_and_the_port_link() {
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = kdgame::testkit::ctx();
    for (var, game) in INSTALLS {
        let Some(root) = kdr_test_paths::dir(var) else {
            continue;
        };
        let dir = root.display().to_string();
        let assets = Rc::new(Assets::with_mod(root.clone(), ""));
        assert_eq!(assets.game(), *game, "{dir}");
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        assert_eq!(menu.active_form(), "MainMenu", "{dir}");
        // Строки оригинала (снимки экранов): у ВЗ «Ver. 1.64.000», у доремастера «Ver. 1.0x РЕМАСТЕР
        // …», у ремастера строки нет — номер нарисован на фоне.
        let line = menu.version_line_text();
        match game {
            GameKind::PowerOfLaw => assert_eq!(line, Some("Ver. 1.64.000"), "{dir}"),
            GameKind::PreRemaster18 => assert!(
                line.is_some_and(|t| t.starts_with("Ver. 1.0") && t.contains("РЕМАСТЕР")),
                "{dir}: {line:?}"
            ),
            _ => assert_eq!(line, None, "{dir}: у ремастера номер на фоне"),
        }
        // Строка порта жива на голой форме и меняет пиксели своего прямоугольника: и в обычном кадре, и в HD (там те же логические координаты, пиксели в `scale` раз чаще).
        let link = menu
            .port_link_rect(&text)
            .expect("строка порта на MainMenu");
        for hd in [false, true] {
            let _hd = kdgame::shell::force_hd_art(hd);
            let mut menu = MenuScene::open(
                Rc::new(Assets::with_mod(root.clone(), "")),
                "MainMenu",
                SystemConfig::default(),
            );
            let frame = menu.render(&mut ctx);
            let s = frame.scale as i32;
            assert!(!hd || s == 1 || s == 4, "{dir}: множитель {s}");
            assert!(
                (link[1] * s..link[3] * s).any(|y| (link[0] * s..link[2] * s).any(|x| {
                    let p = frame.get(x as u32, y as u32) & 0x00FF_FFFF;
                    p == 0x00B4_B4B4
                })),
                "{dir} hd={hd}: строка порта нарисована своим цветом"
            );
        }
    }
}
