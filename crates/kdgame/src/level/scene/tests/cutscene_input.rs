//! Ввод игрока под скриптом: пока очередь актов непуста (катсцена `sscene`, вступление), форма
//! игрока не тикается — клавиши мира и клик по карте мертвы; в катсцене ещё и курсор не рисуется.
//! Цепочка оригинала — [`GameScene::game_form_held_by_script`], курсор —
//! `GameScene::game_mouse_cursor_drawn`.

use super::*;
use crate::logic::screens::GameScreenState;

/// `h_house` с кампанией из одного триггера: `chain` играет на первых кадрах. Без файлов игры — паника `game_dir`, как у всех тестов слоя `scene`.
fn h_house_playing(chain: &str) -> GameScene {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![(
            "cut.act".to_owned(),
            format!("strigger cut = context(h_house,0) : {chain}.\n").into_bytes(),
        )],
    ));
    let mut scene = real_h_house();
    scene.input.frame_size = (800, 600);
    scene.input.cursor_screen = Some((400.0, 300.0));
    scene
}

fn queue_busy() -> bool {
    crate::logic::pol::runtime::peek(|campaign| !campaign.queue().is_empty()).unwrap_or(false)
}

fn cursor_textures(scene: &mut GameScene) -> usize {
    scene
        .interface_overlay(800, 600)
        .textures
        .iter()
        .filter(|texture| {
            texture
                .key
                .starts_with(crate::logic::cursors::PICTURE_PREFIX)
        })
        .count()
}

/// Кадры до `stop`; `true`, если дождались.
fn run_until(
    scene: &mut GameScene,
    ctx: &mut SceneCtx<'_>,
    stop: impl Fn(&GameScene) -> bool,
) -> bool {
    for _ in 0..2000 {
        if stop(scene) {
            return true;
        }
        scene.tick(Duration::from_millis(50), ctx);
    }
    stop(scene)
}

/// Жалоба владельца: «в катсценах работают клавиатура и мышь». Под `sscene(...)`: `I` не открывает инвентарь, `Esc` — меню, курсор не рисуется ({ДИЗ 0x47499D} `ScriptSceneScreen` гасит флаг курсора). Сцена кончилась — всё возвращается: проверка не «ввод сломан навсегда».
/// Без правки краснеет на курсоре и на `I`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_cutscene_hides_the_cursor_and_ignores_the_players_keys() {
    let mut scene = h_house_playing("sscene(wait(2))");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    assert!(
        run_until(&mut scene, &mut ctx, |scene| scene.debug_scene_depth() > 0),
        "`sscene(...)` так и не включил режим катсцены"
    );
    assert!(queue_busy(), "катсцена стоит в очереди актов");

    assert_eq!(cursor_textures(&mut scene), 0, "в катсцене курсора нет");
    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    scene.on_event(key_event(KeyCode::KeyI, false), &mut ctx);
    assert_eq!(
        scene.ui.screens.current(),
        GameScreenState::None,
        "`I` в катсцене инвентарь не открывает"
    );
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    scene.on_event(key_event(KeyCode::Escape, false), &mut ctx);
    assert!(
        scene.shell.options.is_none(),
        "`Esc` в катсцене меню не открывает"
    );

    assert!(
        run_until(&mut scene, &mut ctx, |_| !queue_busy()),
        "катсцена не доиграла"
    );
    assert_eq!(scene.debug_scene_depth(), 0);
    assert!(
        cursor_textures(&mut scene) > 0,
        "сцена кончилась — курсор снова есть"
    );
    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(
        scene.ui.screens.current(),
        GameScreenState::Inventory,
        "сцена кончилась — `I` снова открывает инвентарь"
    );
}

/// Запирает ОЧЕРЕДЬ, а не режим катсцены ({ДИЗ 0x510260}: `call 0x5c2060; jne 0x5c2750` — кадр скрипта ВМЕСТО кольца с формой игрока): голый `wait` без `sscene` клавиши тоже глушит, но курсор не прячет — флаг курсора гасит только экран катсцены.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_busy_act_queue_without_a_cutscene_still_holds_the_keys_but_keeps_the_cursor() {
    let mut scene = h_house_playing("wait(2)");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    assert!(
        run_until(&mut scene, &mut ctx, |_| queue_busy()),
        "`wait(2)` так и не встал в очередь"
    );
    assert_eq!(scene.debug_scene_depth(), 0, "катсцены нет");

    assert!(
        cursor_textures(&mut scene) > 0,
        "без катсцены курсор рисуется"
    );
    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(
        scene.ui.screens.current(),
        GameScreenState::None,
        "пока очередь непуста, `I` не доходит до формы игрока"
    );

    assert!(
        run_until(&mut scene, &mut ctx, |_| !queue_busy()),
        "`wait(2)` не доиграл"
    );
    scene.on_event(key_event(KeyCode::KeyI, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Inventory);
}

/// `-nofilms` гасит и сюжетные ролики: `movie()` сценария не поднимает плёнку и не вешает очередь актов (без флага плёнка поднимается либо ошибкой «ролик не открылся»).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn nofilms_skips_the_story_movie_without_holding_the_queue() {
    use crate::logic::pol::world::ScriptWorld;
    let mut scene = real_h_house();
    crate::logic::movies::set_skip_story_films(true);
    ScriptWorld::play_movie(&mut scene, "episode2");
    crate::logic::movies::set_skip_story_films(false);
    assert!(!ScriptWorld::movie_playing(&scene), "плёнка не поднята");
    assert!(
        scene.world.gpu_error.is_none(),
        "и ошибки нет: ролик пропущен"
    );
}
