//! Низ главного меню на каждой игре: строка версии оригинала слева («Ver. 1.64.000» у ВЗ,
//! «Ver. 1.08 РЕМАСТЕР WWW.REALITY413.RU» у доремастера, у ремастера нет — номер нарисован на
//! фоне) и строка порта «KDRPort …» справа, видимая и щёлкаемая. Установки — по переменным
//! окружения; нет переменной — установка пропускается.
use kdgame::core::config::SystemConfig;
use kdgame::core::game_dir::GameKind;
use kdgame::data::Assets;
use kdgame::shell::scenes::MenuScene;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{Scene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;

/// Переменная установки, игра и ожидаемая строка версии (номер у ВЗ и доремастера — из exe или
/// ресурсов, у ремастера строки нет).
const INSTALLS: &[(&str, GameKind)] = &[
    (kdr_test_paths::GAME_DIR, GameKind::KdrRemaster),
    (kdr_test_paths::STOCK_DIR, GameKind::PowerOfLaw),
    (kdr_test_paths::PC18_DIR, GameKind::PreRemaster18),
];

fn expected(game: GameKind, root: &std::path::Path) -> Option<String> {
    let version = options::game_version::detect_version(root, game);
    match game {
        GameKind::PowerOfLaw => version.map(|v| format!("Ver. {v}.000")),
        GameKind::PreRemaster18 => version.map(|v| format!("Ver. {v} РЕМАСТЕР WWW.REALITY413.RU")),
        _ => None,
    }
}

#[test]
fn each_game_draws_its_version_line_and_the_port_link() {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for (var, game) in INSTALLS {
        let Some(root) = kdr_test_paths::dir(var) else {
            continue;
        };
        let dir = root.display().to_string();
        let assets = Rc::new(Assets::with_mod(root.clone(), ""));
        assert_eq!(assets.game(), *game, "{dir}");
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        assert_eq!(menu.active_form(), "MainMenu", "{dir}");
        let want = expected(*game, &root);
        assert_eq!(menu.version_line_text(), want.as_deref(), "{dir}");
        match game {
            GameKind::PowerOfLaw => assert_eq!(want.as_deref(), Some("Ver. 1.64.000"), "{dir}"),
            GameKind::PreRemaster18 => assert!(
                want.as_deref().is_some_and(|t| t.starts_with("Ver. 1.0")),
                "{dir}: {want:?}"
            ),
            _ => assert_eq!(want, None, "{dir}: у ремастера номер на фоне"),
        }

        // Строка порта жива на голой форме и меняет пиксели своего прямоугольника.
        let link = menu
            .port_link_rect(&text)
            .expect("строка порта на MainMenu");
        let frame = menu.render(&mut ctx);
        assert!(
            (link[1]..link[3]).any(|y| (link[0]..link[2]).any(|x| {
                let p = frame.get(x as u32, y as u32) & 0x00FF_FFFF;
                p == 0x00B4_B4B4
            })),
            "{dir}: строка порта нарисована своим цветом"
        );
        // Строка версии: в её прямоугольнике есть пиксели её цвета (точный цвет — там, где глиф покрывает пиксель полностью).
        if want.is_some() {
            let color = if *game == GameKind::PowerOfLaw {
                0x004E_595A
            } else {
                0x0000_FF00
            };
            assert!(
                (585..599).any(|y| (5..300).any(|x| frame.get(x, y) & 0x00FF_FFFF == color)),
                "{dir}: строка версии нарисована цветом {color:06X}"
            );
        }
    }
}
