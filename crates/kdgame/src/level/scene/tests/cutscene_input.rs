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
    let mut ctx = crate::testkit::ctx();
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
    let mut ctx = crate::testkit::ctx();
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

/// Катсцена из реплики, ходьбы и второй реплики (ходьба — та же, что в первой сцене КДР, `_bartolomiu.act`).
const SKIPPABLE: &str = "sscene(say(player,shturm_start_game_05) & walk(player,23,15) & say(player,shturm_start_game_05))";

/// Где стоит тело игрока.
fn player_position(scene: &GameScene) -> [f32; 3] {
    let body = scene
        .body_by_sys_name("player")
        .expect("на h_house есть игрок");
    scene.try_body(body).expect("тело игрока").position
}

/// Досмотреть катсцену, закрывая каждую реплику `Enter`, как игрок.
fn watch_to_the_end(scene: &mut GameScene, ctx: &mut SceneCtx<'_>) {
    for _ in 0..4000 {
        if !queue_busy() {
            return;
        }
        if scene.say_line().is_some() {
            scene.on_event(key_event(KeyCode::Enter, true), ctx);
            scene.on_event(key_event(KeyCode::Enter, false), ctx);
        }
        scene.tick(Duration::from_millis(10), ctx);
    }
    panic!("катсцена не доиграла");
}

/// YOLO «Промотка катсцен»: `Esc` в катсцене — и катсцена доигрывает сама, без единого нажатия больше, реплики закрываются сами, а тело приходит туда же, куда при просмотре. Без промотки (галка выключена) та же катсцена стоит на первой реплике.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn esc_skips_a_cutscene_to_the_same_outcome_as_watching_it() {
    use crate::core::config::YOLO_SKIP_CUTSCENES_KEY;
    let mut ctx = crate::testkit::ctx();

    set_test_flag(YOLO_SKIP_CUTSCENES_KEY, Some(false));
    let mut watched = h_house_playing(SKIPPABLE);
    assert!(run_until(&mut watched, &mut ctx, |scene| scene
        .say_line()
        .is_some()));
    watch_to_the_end(&mut watched, &mut ctx);
    let watched_at = player_position(&watched);

    set_test_flag(YOLO_SKIP_CUTSCENES_KEY, Some(true));
    let mut skipped = h_house_playing(SKIPPABLE);
    assert!(
        run_until(&mut skipped, &mut ctx, |scene| scene.say_line().is_some()),
        "первая реплика катсцены так и не показалась"
    );
    let start = player_position(&skipped);
    skipped.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    skipped.on_event(key_event(KeyCode::Escape, false), &mut ctx);
    assert!(
        skipped.cutscene_skipping(),
        "`Esc` в катсцене включает промотку"
    );
    assert!(
        skipped.shell.options.is_none(),
        "съеденный `Esc` меню не открывает"
    );
    for _ in 0..5 {
        skipped.tick(Duration::from_millis(10), &mut ctx);
    }
    assert!(
        skipped.ui.cutscene_fade > 0.0 && !skipped.cutscene_skip_dark(),
        "экран сначала гаснет, ускорения ещё нет"
    );
    let mut ticks = 0;
    while queue_busy() {
        skipped.tick(Duration::from_millis(10), &mut ctx);
        ticks += 1;
        assert!(ticks < 4000, "промотанная катсцена не доиграла без нажатий");
    }
    skipped.tick(Duration::from_millis(10), &mut ctx);
    set_test_flag(YOLO_SKIP_CUTSCENES_KEY, None);

    assert!(skipped.say_line().is_none(), "реплик на экране не осталось");
    assert_eq!(skipped.debug_scene_depth(), 0, "режим катсцены снят");
    assert!(
        !skipped.cutscene_skipping(),
        "катсцена кончилась — промотка тоже"
    );
    for _ in 0..60 {
        skipped.tick(Duration::from_millis(10), &mut ctx);
    }
    assert_eq!(skipped.ui.cutscene_fade, 0.0, "картинка проявилась");
    let skipped_at = player_position(&skipped);
    assert_ne!(start, skipped_at, "ходьба катсцены прошла");
    let gap = Vec3::from_array(skipped_at).distance(Vec3::from_array(watched_at));
    assert!(
        gap < 0.01,
        "промотка привела игрока в {skipped_at:?}, просмотр — в {watched_at:?}"
    );
}

/// Без галки `Esc` в катсцене — как у оригинала: закрывает реплику, промотки нет, вторая реплика ждёт игрока.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn without_the_option_esc_only_closes_the_line() {
    use crate::core::config::YOLO_SKIP_CUTSCENES_KEY;
    set_test_flag(YOLO_SKIP_CUTSCENES_KEY, Some(false));
    let mut scene = h_house_playing(SKIPPABLE);
    let mut ctx = crate::testkit::ctx();
    assert!(run_until(&mut scene, &mut ctx, |scene| scene
        .say_line()
        .is_some()));
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    scene.on_event(key_event(KeyCode::Escape, false), &mut ctx);
    assert!(!scene.cutscene_skipping());
    assert!(
        run_until(&mut scene, &mut ctx, |scene| scene.say_line().is_some()),
        "вторая реплика показывается и ждёт игрока"
    );
    for _ in 0..200 {
        scene.tick(Duration::from_millis(10), &mut ctx);
    }
    assert!(scene.say_line().is_some(), "реплика сама не закрывается");
    assert_eq!(scene.debug_scene_depth(), 1, "катсцена идёт");
    set_test_flag(YOLO_SKIP_CUTSCENES_KEY, None);
}

/// Квест по щелчку: камера, пауза, реплика, запись журнала и предмет — как `on start` у торговцев КДР.
const QUEST_ON_TALK: &str = "strigger quiet_q = on_talk(bartolomiu) : (camfocus(bartolomiu) | wait(2)) & say(bartolomiu,bartolomiu_1_start) & addrec(quiet_q,bartolomiu_1_header,bartolomiu_1_entry) & inc(quiet_q_started)";

/// h_house с кампанией из одного файла `source` (объявления целиком, не цепочка).
fn h_house_with(source: &str) -> GameScene {
    crate::logic::pol::runtime::reset();
    crate::logic::campaign::reset();
    crate::logic::pol::runtime::install(crate::logic::pol::runtime::PolRuntime::from_sources(
        vec![(
            "quiet.act".to_owned(),
            format!("counter quiet_q_started.\n{source}.\n").into_bytes(),
        )],
    ));
    real_h_house()
}

fn quiet_counter() -> i32 {
    crate::logic::pol::runtime::peek(|campaign| campaign.counter("quiet_q_started"))
        .flatten()
        .unwrap_or(-1)
}

/// Разговор с Бартоломью, как его заводит конец подхода; `true` — окно реплики так и не открылось.
fn talk_to_bartolomiu(scene: &mut GameScene, ctx: &mut SceneCtx<'_>) -> bool {
    let body = scene
        .body_by_sys_name("bartolomiu")
        .expect("на h_house есть Бартоломью");
    scene.talk_to(body, "bartolomiu");
    let mut silent = true;
    for _ in 0..1000 {
        if scene.say_line().is_some() {
            silent = false;
            scene.on_event(key_event(KeyCode::Enter, true), ctx);
            scene.on_event(key_event(KeyCode::Enter, false), ctx);
        }
        scene.tick(Duration::from_millis(10), ctx);
        if !queue_busy() && scene.say_line().is_none() {
            break;
        }
    }
    assert!(!queue_busy(), "разговор не доиграл");
    silent
}

/// YOLO «Квесты без разговоров»: квест по щелчку выдаётся без окна реплики и без паузы перед ней, журнал и счётчик пишутся, а в ленте появляется «<Имя>: получен квест». Без галки та же цепочка показывает реплику.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_quest_talk_runs_silently_and_posts_a_feed_line() {
    use crate::core::config::YOLO_QUIET_QUESTS_KEY;
    let mut ctx = crate::testkit::ctx();

    set_test_flag(YOLO_QUIET_QUESTS_KEY, Some(false));
    let mut loud = h_house_with(QUEST_ON_TALK);
    assert!(
        !talk_to_bartolomiu(&mut loud, &mut ctx),
        "без галки реплика показывается"
    );
    assert_eq!(quiet_counter(), 1);

    set_test_flag(YOLO_QUIET_QUESTS_KEY, Some(true));
    let mut quiet = h_house_with(QUEST_ON_TALK);
    let lines_before = quiet.messages.lines.len();
    let frame_before =
        crate::logic::pol::runtime::peek(|campaign| campaign.queue().time()).unwrap_or(0.0);
    assert!(
        talk_to_bartolomiu(&mut quiet, &mut ctx),
        "с галкой окно реплики не открывается"
    );
    let spent = crate::logic::pol::runtime::peek(|campaign| campaign.queue().time()).unwrap_or(0.0)
        - frame_before;
    set_test_flag(YOLO_QUIET_QUESTS_KEY, None);
    assert_eq!(quiet_counter(), 1, "остальная цепочка выполнилась");
    assert!(
        spent < 1.0,
        "пауза перед репликой пропущена, ушло {spent} с"
    );
    let posted = &quiet.messages.lines[lines_before..];
    assert!(
        posted.iter().any(|line| line.ends_with(": получен квест")),
        "в ленте строка о квесте: {posted:?}"
    );
}

/// Вступление в отряд не молчит и с галкой: цепочка с `add_hero` показывает реплику.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_recruiting_talk_is_never_silent() {
    use crate::core::config::YOLO_QUIET_QUESTS_KEY;
    let mut ctx = crate::testkit::ctx();
    set_test_flag(YOLO_QUIET_QUESTS_KEY, Some(true));
    let mut scene = h_house_with(
        "strigger quiet_q = on_talk(bartolomiu) : say(bartolomiu,bartolomiu_1_start) & addrec(quiet_q,bartolomiu_1_header,bartolomiu_1_entry) & add_hero(bartolomiu) & inc(quiet_q_started)",
    );
    let body = scene
        .body_by_sys_name("bartolomiu")
        .expect("на h_house есть Бартоломью");
    scene.talk_to(body, "bartolomiu");
    let shown = run_until(&mut scene, &mut ctx, |scene| scene.say_line().is_some());
    set_test_flag(YOLO_QUIET_QUESTS_KEY, None);
    assert!(shown, "персонаж, который вступает в отряд, говорит");
}
