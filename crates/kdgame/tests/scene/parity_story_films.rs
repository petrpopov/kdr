//! Сюжетные ролики с музыкой и возврат видеотеки. Снято с `PoL::MovieAct` `0x630350` → `sub_46AF10`
//! → вложенный цикл проигрывателя `sub_46BCE0` и `47B240` (менеджер форм НЕ заменяет объекты при
//! возврате); не запись запуска оригинала. Плёнка — сам `.bik`, звук — его же дорожка Bink Audio
//! (крейт `bink`). `movie(X[,L])` поднимает НАСТОЯЩИЙ полноэкранный ролик поверх живого уровня;
//! акт-очередь стоит, пока плёнка не доиграла/не пропущена (Space — клип, Esc — вся очередь; мышь
//! НЕ пропускает — цикл `sub_46BCE0` читает только `0x70DCC1`/`0x70DC89`, мышиный снимок не
//! трогает); затем хвост очереди; смена карты — только после фильма; ошибка декодирования — видимая
//! ошибка. Дорожка ролика играет, тема уровня на время заглушена и возвращается; видеотека возвращает в ТОТ
//! ЖЕ экран: выбранная строка переживает просмотр, тема меню не перезапускается.

use crate::common::game_dir;
use kdgame::core::config::{init_registry, registry, SystemConfig};
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::scenes::MenuScene;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, Scene, SceneCmd, SceneCtx, SceneNode, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::Path;
use std::rc::Rc;
use std::sync::Mutex;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// `cargo test` гоняет тесты одного бинаря параллельно, а `muffle::Sound` процессный:
/// каждый тест файла берёт замок на весь прогон. Замок внутрифайловый — соседние бинари
/// своим процессом не мешают.
static FILE_LOCK: Mutex<()> = Mutex::new(());

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &Path) {}
}

struct Ctx {
    sound: SilentPlayer,
    text: TextRenderer,
}

impl Ctx {
    fn new() -> Self {
        Self {
            sound: SilentPlayer,
            text: TextRenderer::from_bytes(BUNDLED_FONT),
        }
    }
    fn scene(&mut self) -> SceneCtx<'_> {
        SceneCtx {
            sound: &self.sound,
            text: &self.text,
            present: None,
        }
    }
}

/// Уровень со вставным сценарием — тот же приём, что у `parity_script_death_acts`.
fn level(source: &str) -> GameScene {
    runtime::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "probe.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
    GameScene::load(Rc::new(Assets::new(game_dir())), "h_house").expect("реальный h_house")
}

fn talk(scene: &mut GameScene, who: &str) {
    let assets = Assets::new(game_dir());
    runtime::with(&assets, |campaign| {
        campaign.talk(who, &mut |_item| false);
    });
    scene.debug_pump_campaign(Duration::from_millis(50));
}

fn counter(name: &str) -> Option<i32> {
    runtime::peek(|campaign| campaign.counter(name)).flatten()
}

fn press(code: KeyCode) -> UiEvent {
    UiEvent::Key {
        code,
        state: UiElementState::Pressed,
        repeat: false,
    }
}

/// Разговор ставит акт в очередь, а стартует он со СЛЕДУЮЩЕГО кадра планировщика —
/// кадрами ждём подъёма плёнки (иначе assert стоял бы на пустом месте первого кадра).
fn wait_for_movie(scene: &mut GameScene, ctx: &mut SceneCtx<'_>) -> bool {
    for _ in 0..40 {
        if scene.debug_movie_playing() {
            return true;
        }
        scene.tick(Duration::from_millis(50), ctx);
    }
    scene.debug_movie_playing()
}

/// Приёмка 1: `movie(episode2,lift)` — фильм ПОКАЗАН, очередь стоит, ЗАТЕМ хвост, карта
/// уезжает только после плёнки.
#[test]
fn story_movie_plays_holding_the_act_queue_then_the_tail_and_the_map_change() {
    if !crate::common::paths::films_available() {
        return;
    }
    let _file = FILE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut scene =
        level("counter c; strigger t = on_talk(bartolomiu) : movie(episode2,lift) & inc(c);");
    let mut ctx = Ctx::new();

    talk(&mut scene, "bartolomiu");
    let mut held = ctx.scene();
    assert!(
        wait_for_movie(&mut scene, &mut held),
        "разговор обязан поднять сюжетный ролик (sub_46BCE0), а не напечатать «nothing is shown»"
    );

    // Кадры пошли: плёнка ДЕЙСТВИТЕЛЬНО показывается, а не просто открыта.
    for _ in 0..40 {
        if scene.debug_movie_frames() > 0 {
            break;
        }
        assert!(
            matches!(
                scene.tick(Duration::from_millis(50), &mut held),
                SceneCmd::Redraw
            ),
            "пока фильм играет, сцена не имеет права никуда переключаться"
        );
    }
    assert!(
        scene.debug_movie_frames() > 0,
        "фильм обязан показываться кадрами, а не чёрным экраном без декодирования"
    );

    // Пока плёнка идёт: очередь стоит (inc ещё не был: счётчик объявлен и равен 0),
    // карта не уезжает.
    for _ in 0..6 {
        assert!(
            matches!(
                scene.tick(Duration::from_millis(50), &mut held),
                SceneCmd::Redraw
            ),
            "пока фильм играет, сцена не имеет права никуда переключаться"
        );
        assert_eq!(
            counter("c"),
            Some(0),
            "акт-очередь обязана стоять, пока ролик не кончился: хвост (inc) не исполняется"
        );
        assert_eq!(
            scene.debug_pending_level_change(),
            None,
            "карта НЕ сменилась до конца фильма: level() ждёт плёнку"
        );
    }

    // Допустимый пропуск — Esc заканчивает очередь.
    assert!(matches!(
        scene.on_event(press(KeyCode::Escape), &mut held),
        SceneCmd::Continue
    ));

    // Первый же кадр после конца плёнки: оверлей снят, хвост поехал и уехал на `lift`.
    let mut switched: Option<Box<dyn GpuScene>> = None;
    for _ in 0..20 {
        if let SceneCmd::Switch(SceneNode::Gpu(next)) =
            scene.tick(Duration::from_millis(50), &mut held)
        {
            switched = Some(next);
            break;
        }
    }
    let mut next = switched.expect("после конца фильма карта обязана смениться");
    let next = next
        .as_any_mut()
        .downcast_mut::<GameScene>()
        .expect("прибывшая сцена — GameScene уровня `lift`");
    assert_eq!(
        next.debug_level_name(),
        "lift",
        "movie(episode2,lift) увозит именно на lift (change_level(L, Some(here)))"
    );
    // Хвост очереди доигрывает УЖЕ на новой карте — как у оригинала: repeat-вызов MovieAct
    // ставит done, `inc(c)` стартует следующим update — кадрами ждём его применения.
    let mut tail_ran = false;
    for _ in 0..8 {
        next.debug_pump_campaign(Duration::from_millis(50));
        if counter("c") == Some(1) {
            tail_ran = true;
            break;
        }
    }
    assert!(
        tail_ran,
        "ЗАТЕМ inc(c): хвост очереди исполнился после фильма"
    );
}

/// Скрипт уводит отряд с `h_house` на `lift_temp` (`level(X)`, тот же экран загрузки, что у
/// перехода) и отдаёт прибывшую сцену — ДО её первого кадра и первого тика.
fn arrive_at_lift_temp(source: &str, held: &mut SceneCtx<'_>) -> Box<dyn GpuScene> {
    let mut scene = level(source);
    talk(&mut scene, "bartolomiu");
    for _ in 0..20 {
        if let SceneCmd::Switch(SceneNode::Gpu(next)) = scene.tick(Duration::from_millis(50), held)
        {
            return next;
        }
    }
    panic!("level(lift_temp) обязан сменить карту");
}

/// Баг владельца (видео 2026-10-16): мэрия → `lift_temp` → `lift` давал экран загрузки, ~0.7 с
/// лиловой заглушки, ролик и второй экран загрузки. Решение порта (`transit_map`): ролик заглушки
/// (`go_highcity = context(lift_temp,0) : movie(episode2,lift)`) играет НАД УХОДЯЩЕЙ картой, потом
/// ОДНА загрузка, и прибывает сразу `lift`: ролик второй раз не
/// поднимается, сама заглушка не грузится вовсе.
#[test]
fn a_transit_map_plays_its_film_first_then_lands_straight_on_the_next_map() {
    if !crate::common::paths::films_available() {
        return;
    }
    let _file = FILE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut ctx = Ctx::new();
    let mut held = ctx.scene();
    let mut scene = level(
        "counter seen; \
         strigger leave = on_talk(bartolomiu) : level(lift_temp);\
         strigger arrived = context(lift_temp,0) : inc(seen);\
         strigger go = context(lift_temp,0) : movie(episode2,lift);",
    );
    talk(&mut scene, "bartolomiu");
    assert!(
        wait_for_movie(&mut scene, &mut held),
        "ролик заглушки обязан подняться над уходящей картой, до загрузки"
    );
    assert_eq!(
        scene.debug_level_name(),
        "h_house",
        "пока идёт ролик, отряд ещё на старой карте"
    );
    for _ in 0..4 {
        assert!(
            matches!(
                scene.tick(Duration::from_millis(50), &mut held),
                SceneCmd::Redraw
            ),
            "пока ролик идёт, карта не меняется"
        );
    }
    assert!(matches!(
        scene.on_event(press(KeyCode::Escape), &mut held),
        SceneCmd::Continue
    ));
    let mut switched: Option<Box<dyn GpuScene>> = None;
    for _ in 0..4 {
        if let SceneCmd::Switch(SceneNode::Gpu(next)) =
            scene.tick(Duration::from_millis(50), &mut held)
        {
            switched = Some(next);
            break;
        }
    }
    let mut next = switched.expect("после ролика карта обязана смениться в том же кадре");
    let next = next
        .as_any_mut()
        .downcast_mut::<GameScene>()
        .expect("прибывшая сцена — GameScene");
    assert_eq!(
        next.debug_level_name(),
        "lift",
        "заглушка lift_temp пройдена молча, прибывает сразу lift"
    );
    assert_eq!(
        counter("seen"),
        Some(0),
        "заглушка не грузится: её триггеры не срабатывают"
    );
    assert!(
        landed_on_point(next, 4),
        "отряд высажен на точке 4 lift — входе «из lift_temp» (levels.txt)"
    );
    assert!(
        next.debug_loading_screen_held(),
        "над lift висит экран загрузки, как над любой прибывшей картой"
    );
    for _ in 0..6 {
        assert!(
            !next.debug_movie_playing(),
            "ролик заглушки второй раз не поднимается"
        );
        next.tick(Duration::from_millis(50), &mut held);
    }
}

/// Тот же переход путём игрока из видео: конец хода на зоне выхода 4 мэрии (`cityhall` →
/// `lift_temp`, `levels.txt`) на НАСТОЯЩЕМ сценарии кампании (`__sys.act`, `go_highcity`).
#[test]
fn the_cityhall_exit_plays_episode2_first_and_arrives_on_lift() {
    if !crate::common::paths::films_available() {
        return;
    }
    let _file = FILE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    runtime::reset();
    let mut ctx = Ctx::new();
    let mut held = ctx.scene();
    let mut scene =
        GameScene::load(Rc::new(Assets::new(game_dir())), "cityhall").expect("реальная мэрия");
    assert!(matches!(scene.debug_go_through_exit(4), SceneCmd::Redraw));
    assert!(
        scene.debug_movie_playing(),
        "«да» на выход в lift_temp поднимает episode2 над мэрией, до загрузки"
    );
    assert_eq!(scene.debug_level_name(), "cityhall");
    assert!(matches!(
        scene.on_event(press(KeyCode::Escape), &mut held),
        SceneCmd::Continue
    ));
    let SceneCmd::Switch(SceneNode::Gpu(mut next)) =
        scene.tick(Duration::from_millis(50), &mut held)
    else {
        panic!("кадр, в котором ролик кончился, уводит отряд");
    };
    let next = next
        .as_any_mut()
        .downcast_mut::<GameScene>()
        .expect("прибывшая сцена — GameScene");
    assert_eq!(next.debug_level_name(), "lift");
    assert!(!next.debug_movie_playing());
    // Высадку на точку 4 меряет `a_transit_map_plays_its_film_first_...`: у мэрии, открытой напрямую, отряда нет (`squad=0`).
}

/// Стоит ли хоть одно тело на гексах точки перехода `point` этой карты.
fn landed_on_point(scene: &GameScene, point: u8) -> bool {
    scene
        .debug_exit_hexes()
        .into_iter()
        .filter(|(slot, _)| *slot == point)
        .flat_map(|(_, hexes)| hexes)
        .any(|hex| scene.debug_occupant_of_hex(hex).is_some())
}

/// Без ролика экран загрузки снимается на третьем тике прибывшей сцены (кадр D оригинала): кадр до
/// первого тика и кадры после тиков 1 и 2 — под экраном, после тика 3 мир открыт.
#[test]
fn the_loading_screen_leaves_the_arrived_level_on_the_third_tick() {
    let _file = FILE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut ctx = Ctx::new();
    let mut held = ctx.scene();
    let mut next = arrive_at_lift_temp(
        "strigger leave = on_talk(bartolomiu) : level(lift_temp);",
        &mut held,
    );
    let next = next
        .as_any_mut()
        .downcast_mut::<GameScene>()
        .expect("прибывшая сцена — GameScene");
    let mut shown = Vec::new();
    for _ in 0..4 {
        shown.push(next.debug_loading_screen_held());
        next.tick(Duration::from_millis(50), &mut held);
    }
    shown.push(next.debug_loading_screen_held());
    assert_eq!(
        shown,
        [true, true, true, false, false],
        "экран над уровнем: до тика, после тика 1, после тика 2; снят тиком 3"
    );
    assert!(
        !next.debug_level_frame_hidden(),
        "после снятия экрана кадр уровня рисуется"
    );
}

/// Приёмка 2: тема уровня заглушена на время плёнки и возвращается после; хвост очереди
/// (`inc`) исполняется после фильма. Без смены карты: `movie(X)` без уровня.
#[test]
fn a_story_movie_cuts_the_level_theme_and_restores_it_after() {
    if !crate::common::paths::films_available() {
        return;
    }
    let _file = FILE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut scene =
        level("counter c; strigger t = on_talk(bartolomiu) : movie(episode2) & inc(c);");
    let mut ctx = Ctx::new();

    let before = scene
        .debug_theme()
        .expect("предусловие: у h_house выбрана тема уровня");
    assert!(
        !scene.debug_movie_audio_playing(),
        "предусловие: до ролика дорожки нет"
    );

    talk(&mut scene, "bartolomiu");
    let mut held = ctx.scene();
    assert!(
        wait_for_movie(&mut scene, &mut held),
        "ролик поднят разговором"
    );
    assert_eq!(
        scene.debug_theme().map(|theme| theme.file),
        None,
        "тема уровня заглушена на время плёнки (stop_theme ≙ KDR-126)"
    );

    assert!(matches!(
        scene.on_event(press(KeyCode::Escape), &mut held),
        SceneCmd::Continue
    ));
    scene.tick(Duration::from_millis(50), &mut held);
    assert!(
        !scene.debug_movie_playing(),
        "Esc заканчивает очередь ролика (TD-V01)"
    );
    let after = scene
        .debug_theme()
        .expect("тема обязана вернуться после плёнки");
    assert_eq!(
        after.file, before.file,
        "та же тема уровня, что играла до фильма"
    );
    // inc стартует следующим update после снятия акта фильма — кадрами ждём применения.
    let mut tail_ran = false;
    for _ in 0..8 {
        scene.debug_pump_campaign(Duration::from_millis(50));
        if counter("c") == Some(1) {
            tail_ran = true;
            break;
        }
    }
    assert!(tail_ran, "хвост очереди исполнился после фильма");
}

/// Приёмка 2 (звук): с настоящим аудио-движком дорожка фильма (звук самого `.bik`)
/// действительно играет, пока плёнка на экране.
#[test]
fn the_story_movies_track_really_plays_under_a_sound_engine() {
    if !crate::common::paths::films_available() {
        return;
    }
    let _file = FILE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let _audio = crate::common::audio_lock();
    let format = muffle::pcm::AudioFormat {
        rate: 44100,
        channels: 2,
    };
    let (backend, _capture) = muffle::CaptureBackend::new(format);
    muffle::Sound::init(
        Box::new(backend),
        std::sync::Arc::new(muffle::DirSource::new(game_dir())),
    )
    .expect("аудио-движок стартует на захвате");
    let playing = {
        let mut scene =
            level("counter c; strigger t = on_talk(bartolomiu) : movie(episode2) & inc(c);");
        let mut ctx = Ctx::new();
        talk(&mut scene, "bartolomiu");
        let mut held = ctx.scene();
        let mut playing = false;
        for _ in 0..40 {
            scene.tick(Duration::from_millis(50), &mut held);
            if scene.debug_movie_audio_playing() {
                playing = true;
                break;
            }
        }
        playing
    };
    muffle::Sound::shutdown();
    assert!(
        playing,
        "дорожка Video/episode2.bik обязана играть, пока сюжетный ролик на экране"
    );
}
// Приёмка 3 — видеотека возвращается в ТОТ ЖЕ экран

/// Засеять маску `game.movies` и открыть видеотеку — единственный источник маски, из
/// которого [`MenuScene`] строит список (`sub_4759D0` → `sub_40C790`, один раз на постройку).
fn video_menu(mask: i64) -> (Rc<Assets>, MenuScene) {
    let _ = registry();
    let config = SystemConfig::parse(&format!("game.movies \"{mask}\"\r\n"));
    init_registry(config.clone());
    let assets = Rc::new(Assets::new(game_dir()));
    let menu = MenuScene::open(assets.clone(), "VideoMenu", config);
    (assets, menu)
}

/// Приёмка 3: выбранная НЕпервая строка переживает проигрывание; плёнка — оверлей ТЕКУЩЕЙ
/// сцены (Redraw, а не Switch с новым меню, — `47B240` не заменяет объекты); заход в титры
/// beforehand не мешает.
#[test]
fn the_video_library_returns_to_the_same_screen_with_the_same_row() {
    let _file = FILE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut ctx = Ctx::new();
    let mut held = ctx.scene();

    // «Второй заход в титры перед этим не ломает»: форма титров открывается и уводит назад,
    // и только потом видеотека. Отдельный экземпляр меню — порядок ЖИЗНИ, а не объекты.
    let credits = MenuScene::open(
        Rc::new(Assets::new(game_dir())),
        "CreditsMenu",
        SystemConfig::default(),
    );
    let mut credits = credits;
    assert!(
        matches!(
            credits.on_event(press(KeyCode::Escape), &mut held),
            SceneCmd::Redraw
        ),
        "Esc в титрах уводит назад (слот 37 CreditsMenu)"
    );
    drop(credits);

    // Видеотека: маска 0b111 — три строки (pub_logo, mist_logo, intro), уводим подсветку
    // на ВТОРУЮ и играем её.
    let (_assets, mut menu) = video_menu(0b111);
    assert!(
        matches!(
            menu.on_event(press(KeyCode::ArrowDown), &mut held),
            SceneCmd::Redraw
        ),
        "стрелка вниз двигает подсветку списка (sub_476E90)"
    );
    assert_eq!(
        menu.film_list_selection(),
        Some(1),
        "выбрана не первая строка"
    );

    let cmd = menu.on_event(press(KeyCode::Enter), &mut held);
    assert!(
        matches!(cmd, SceneCmd::Redraw),
        "ok поднимает плёнку ОВЕРЛЕЕМ текущей сцены (47B240 не заменяет объекты), а не строит новое меню"
    );
    assert!(menu.film_playing(), "ролик из видеотеки играет");
    assert_eq!(
        menu.film_list_selection(),
        Some(1),
        "выбор строки жив, пока плёнка на экране"
    );

    // Скип Esc — и экран ТОТ ЖЕ, строка ТА ЖЕ.
    assert!(matches!(
        menu.on_event(press(KeyCode::Escape), &mut held),
        SceneCmd::Continue
    ));
    for _ in 0..8 {
        if !menu.film_playing() {
            break;
        }
        assert!(matches!(
            menu.tick(Duration::from_millis(50), &mut held),
            SceneCmd::Redraw
        ));
    }
    assert!(!menu.film_playing(), "плёнка доиграла/пропущена");
    assert_eq!(
        menu.active_form(),
        "VideoMenu",
        "возврат в ТОТ ЖЕ экземпляр: форма не пересоздавалась"
    );
    assert_eq!(
        menu.film_list_selection(),
        Some(1),
        "выбранная строка пережила проигрывание и возврат"
    );
}
