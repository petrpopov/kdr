//! Тесты сцены ролика, звука меню и фонового шума.

use super::*;

#[test]
fn film_scene_switches_when_queue_drains() {
    let _audio = crate::test_support::audio_singleton();
    let mut film = FilmScene::from_clips(
        vec![FilmClip::playing(Box::new(OneFrame), None)],
        SceneNode::Canvas(Box::new(EmptyScene)),
    );
    let mut ctx = crate::testkit::ctx();

    assert!(matches!(
        film.tick(Duration::from_millis(100), &mut ctx),
        SceneCmd::Switch(_)
    ));
}

/// Дорожка клипа из фильма: у HD-ролика поток из его же файла, у оригинала — путь `.bik`.
#[test]
fn film_clip_takes_the_audio_of_the_hd_file() {
    use crate::data::clip::hd_tests::{fake_bik, Rig};
    use crate::data::clip::ClipSource;
    let rig = Rig::new("film");
    rig.put(&fake_bik(95, 52, 15, 1, 250), "tiny_x2.mkv", None);
    let assets = rig.assets();
    let clip = FilmClip::from_film(rig.open().expect("открылся"), &assets, "fake");
    assert!(matches!(clip.audio, Some(FilmAudio::Stream(_))));
    // Оригинал — дорожка самого `.bik` по логическому пути.
    let _off = crate::data::hd::force_hd_art(false);
    let original = ClipSource::open_clip(&assets, "binks-kdr/fake.bik").expect("оригинал");
    let clip = FilmClip::from_film(original, &assets, "fake");
    assert!(matches!(clip.audio, Some(FilmAudio::File(ref path)) if path == "video/fake.bik"));
}

/// HD-фильм (кадр в 2 раза плотнее оригинала) выводится холстом 4:3 в разрешении кадра с множителем больше 1: окно вписывает его во всё окно, а не 1:1 по центру. Обычный фильм остаётся холстом 800×600.
#[test]
fn an_hd_film_renders_a_fit_to_window_canvas() {
    struct HdFrame(Vec<u32>);
    impl FrameSource for HdFrame {
        fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
            None
        }
        fn next_pixels(
            &mut self,
            _dt: Duration,
        ) -> Option<(skin_ui::scene::FramePixels<'_>, u32, u32, u32)> {
            Some((skin_ui::scene::FramePixels::Argb(&self.0), 1280, 640, 2))
        }
        fn finished(&self) -> bool {
            false
        }
    }
    let _audio = crate::test_support::audio_singleton();
    let mut film = FilmScene::overlay(vec![FilmClip::playing(
        Box::new(HdFrame(vec![0xFF20_4060; 1280 * 640])),
        None,
    )]);
    let mut ctx = crate::testkit::ctx();
    film.tick(Duration::from_millis(16), &mut ctx);
    let canvas = film.render(&mut ctx);
    assert_eq!((canvas.w, canvas.h, canvas.scale), (1280, 960, 2));
    assert_eq!(canvas.get(640, 480), 0xFF20_4060, "кадр в центре");
    assert_eq!(canvas.get(640, 10), 0xFF00_0000, "поле сверху чёрное");
    assert_eq!(film.frames_shown(), 1);

    let mut plain = FilmScene::overlay(vec![FilmClip::playing(Box::new(OneFrame), None)]);
    plain.tick(Duration::from_millis(16), &mut ctx);
    let canvas = plain.render(&mut ctx);
    assert_eq!((canvas.w, canvas.h, canvas.scale), (800, 600, 1));
}

/// Ролик выводится 1:1 в пикселях окна, без целого множителя меню (решение владельца).
#[test]
fn a_film_is_presented_one_to_one() {
    let _audio = crate::test_support::audio_singleton();
    let film = FilmScene::from_clips(
        vec![FilmClip::playing(Box::new(OneFrame), None)],
        SceneNode::Canvas(Box::new(EmptyScene)),
    );
    assert_eq!(
        film.presentation(),
        skin_ui::scene::CanvasPresentation::Native
    );
}

#[test]
fn deferred_film_target_is_created_once_only_after_the_final_film() {
    let _audio = crate::test_support::audio_singleton();
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let factory_calls = calls.clone();
    let mut film = FilmScene::from_clips_deferred(
        vec![
            FilmClip::playing(Box::new(OneFrame), None),
            FilmClip::playing(Box::new(OneFrame), None),
        ],
        move || {
            factory_calls.set(factory_calls.get() + 1);
            SceneNode::Canvas(Box::new(EmptyScene))
        },
    );
    let mut ctx = crate::testkit::ctx();

    assert_eq!(
        calls.get(),
        0,
        "construction must not load the route target"
    );
    assert!(matches!(
        film.tick(Duration::from_millis(100), &mut ctx),
        SceneCmd::Redraw
    ));
    assert_eq!(
        calls.get(),
        0,
        "intermediate films must not load the route target"
    );
    assert!(matches!(
        film.tick(Duration::from_millis(100), &mut ctx),
        SceneCmd::Switch(SceneNode::Canvas(_))
    ));
    assert_eq!(calls.get(), 1, "final film creates the target exactly once");
}

/// Бут-ролики играют ДО меню. У оригинала `sub_46BCE0` крутится синхронно в конструкторе Shell, а `MenuMgr`/`External` (единственный стартующий тему MAINMENU ≙ `sub_477860` → `sub_47A8D0`) создаются лениво из главного цикла — ПОСЛЕ роликов. Маршрут бута обязан строиться отложенно: пока плёнка идёт, ни `MenuScene`, ни его темы не существует.
#[test]
fn boot_films_defer_the_main_menu_and_its_theme_until_the_playlist_ends() {
    let _lock = crate::test_support::audio_singleton();
    let (dir, _capture) = menu_theme_rig();
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    let plan = crate::core::boot::BootPlan {
        films: vec!["a", "b"],
        route: crate::core::boot::Route::MainMenu,
    };
    let node = crate::shell::app::boot_film_scene(
        vec![
            FilmClip::playing(Box::new(OneFrame), None),
            FilmClip::playing(Box::new(OneFrame), None),
        ],
        assets,
        &plan,
        &crate::core::cli::LaunchOptions::default(),
        &SystemConfig::default(),
    );
    let SceneNode::Canvas(mut film) = node else {
        panic!("бут-ролики живут на Canvas-сцене FilmScene");
    };
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    // Первый тик: первый клип доиграл, очередь перешла на второй — меню ещё НЕТ.
    assert!(matches!(
        film.tick(Duration::from_millis(50), &mut ctx),
        SceneCmd::Redraw
    ));
    assert_eq!(
        playing_theme(),
        None,
        "пока идут бут-ролики, тема MAINMENU не заводится: меню построено быть не обязано"
    );

    // Второй тик: очередь иссякла — маршрут строится ТОЛЬКО ТЕПЕРЬ, и его тема заводится.
    let switched = film.tick(Duration::from_millis(50), &mut ctx);
    let SceneCmd::Switch(next) = switched else {
        panic!("очередь плёнок иссякла — Switch на маршрут (MenuScene)");
    };
    assert_eq!(
        playing_theme(),
        Some("MAINMENU".to_owned()),
        "меню строится ПОСЛЕ роликов: тема MAINMENU заводится на входе в меню, не раньше"
    );
    let menu_is_main = match next {
        SceneNode::Canvas(scene) => scene.as_any().downcast_ref::<MenuScene>().is_some(),
        SceneNode::Gpu(_) => false,
    };
    assert!(
        menu_is_main,
        "маршрутом бута после роликов обязан быть MenuScene"
    );
    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// На время ЛЮБОГО плейлиста оригинал глушит весь ISound [ДИЗ `sub_46BCE0`: вход `vt[13](0,1)`, выход `vt[13](0,0)`]. Тема при этом НЕ останавливается — глохнет: по выходе из плейлиста слышна снова без перезапуска.
#[test]
fn a_film_playlist_mutes_isound_for_its_duration_and_restores_it_after() {
    let _lock = crate::test_support::audio_singleton();
    let (dir, capture) = menu_theme_rig();
    muffle::Sound::with(|sound| sound.play_theme("MAINMENU"));
    assert!(
        capture_audible(&capture),
        "предусловие: тема меню слышна в смеси"
    );

    let mut film = FilmScene::overlay(vec![FilmClip::playing(Box::new(OneFrame), None)]);
    assert_eq!(
        playing_theme(),
        Some("MAINMENU".to_owned()),
        "плейлист тему не останавливает — она глохнет, а живёт"
    );
    assert!(
        capture_silent(&capture),
        "пока плейлист идёт, ISound заглушен (sub_46BCE0 vt[13](0,1))"
    );

    // Очередь иссякла — мьют снят, тема слышна снова.
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    film.tick(Duration::from_millis(50), &mut ctx);
    assert!(film.is_done(), "клип доиграл — оверлей готов к снятию");
    assert!(
        capture_audible(&capture),
        "выход из плейлиста снимает мьют (vt[13](0,0)): тема снова слышна"
    );
    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Весь маршрут меню СОБЫТИЯМИ: открытие главного меню заводит MAINMENU, подформы её не трогают, титры подменяют её на CREDITS, возврат из титров оставляет тишину (оригинал MAINMENU после титров не возобновляет), вход в игру тему останавливает.
#[test]
fn the_main_menu_plays_its_theme_credits_swap_it_and_the_game_stops_it() {
    let _lock = crate::test_support::audio_singleton();
    let (dir, _capture) = menu_theme_rig();
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));

    // Само слово бага: «нет музыки в главном меню — должна быть».
    let mut menu = MenuScene::open(assets.clone(), "MainMenu", SystemConfig::default());
    assert_eq!(
        playing_theme(),
        Some("MAINMENU".to_owned()),
        "открытие главного меню обязано завести тему MAINMENU"
    );

    // Подформы тему не трогают.
    assert!(matches!(menu.act(MenuAction::Game), SceneCmd::Redraw));
    assert_eq!(menu.active, "GameMenu");
    assert_eq!(playing_theme(), Some("MAINMENU".to_owned()));
    assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
    assert_eq!(menu.active, "MainMenu");

    // Титры подменяют тему (у muffle одна активная тема).
    assert!(matches!(menu.act(MenuAction::Credits), SceneCmd::Redraw));
    assert_eq!(menu.active, "CreditsMenu");
    assert_eq!(
        playing_theme(),
        Some("CREDITS".to_owned()),
        "показ титров играет CREDITS (sub_477050(1))"
    );

    // Возврат из титров: сессия титров уничтожена, MAINMENU не возобновляется — меню молчит до следующей перестройки оболочки (оригинал, {ВЫВ по ДИЗ}).
    assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
    assert_eq!(menu.active, "MainMenu");
    assert_eq!(
        playing_theme(),
        None,
        "после титров тишина: MAINMENU не возобновляется (sub_477050(0))"
    );

    // Вход в игру останавливает тему (≈ sub_630350: пара create/destroy сессии) — даже если перед этим меню было перестроено и MAINMENU играл.
    let mut fresh = MenuScene::open(assets.clone(), "MainMenu", SystemConfig::default());
    assert_eq!(playing_theme(), Some("MAINMENU".to_owned()));
    assert!(matches!(fresh.act(MenuAction::Game), SceneCmd::Redraw));
    assert!(matches!(
        fresh.act(MenuAction::NewGame),
        SceneCmd::Switch(_)
    ));
    assert_eq!(
        playing_theme(),
        None,
        "переход меню -> игра останавливает меню-тему"
    );

    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disabling_musical_themes_also_stops_and_restores_menu_music() {
    let _lock = crate::test_support::audio_singleton();
    let (dir, _capture) = menu_theme_rig();
    let key = "system.sound.themes";
    let set = |n| {
        crate::core::config::registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_int(key, n)
    };
    let previous = crate::core::config::registry_int(key);
    set(0);
    let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
    let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
    let initial = playing_theme();
    let mut ctx = crate::testkit::ctx();
    set(1);
    menu.tick(Duration::from_millis(16), &mut ctx);
    let enabled = playing_theme();
    set(0);
    menu.tick(Duration::from_millis(16), &mut ctx);
    menu.act(MenuAction::Credits);
    let disabled = playing_theme();
    set(previous);
    crate::sound_with(|sound| sound.stop_theme());
    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(initial, None);
    assert_eq!(enabled.as_deref(), Some("MAINMENU"));
    assert_eq!(disabled, None);
}

/// Ролик с дорожкой: звук жив, пока ролик не кончился; скип режет его.
#[test]
fn a_film_clip_plays_its_soundtrack_and_skipping_cuts_it() {
    let _lock = crate::test_support::audio_singleton();
    let (dir, capture) = film_audio_rig();
    let mut film = FilmScene::from_clips(
        vec![FilmClip::playing(
            Box::new(OneFrame),
            Some("film.wav".to_owned()),
        )],
        SceneNode::Canvas(Box::new(EmptyScene)),
    );
    assert!(
        film.film_audio_playing(),
        "дорожка ролика обязана играть сразу после открытия"
    );

    // Скип: Space (46C2CC) режет и картинку, и звук. Мышь ролик не пропускает: цикл оригинала читает только Space/Esc.
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    assert!(matches!(
        film.on_event(
            UiEvent::Key {
                code: winit::keyboard::KeyCode::Space,
                state: UiElementState::Pressed,
                repeat: false,
            },
            &mut ctx
        ),
        SceneCmd::Switch(_)
    ));
    for _ in 0..32 {
        if !film.film_audio_playing() {
            break;
        }
        capture.render_block(2048);
    }
    assert!(!film.film_audio_playing(), "скип обязан остановить дорожку");
    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Клип без дорожки — немой (петли меню / нет .ogg), и это не паника.
#[test]
fn a_clip_without_audio_is_silent_by_design() {
    let _lock = crate::test_support::audio_singleton();
    let (dir, _capture) = film_audio_rig();
    let mut film = FilmScene::from_clips(
        vec![FilmClip::playing(Box::new(OneFrame), None)],
        SceneNode::Canvas(Box::new(EmptyScene)),
    );
    assert!(!film.film_audio_playing());
    let held = TestCtx::new();
    let ctx = held.ctx();
    let cmd = {
        let mut ctx = ctx;
        // Пропускает только Space — мышь у цикла оригинала не работает.
        film.on_event(
            UiEvent::Key {
                code: winit::keyboard::KeyCode::Space,
                state: UiElementState::Pressed,
                repeat: false,
            },
            &mut ctx,
        )
    };
    assert!(matches!(cmd, SceneCmd::Switch(_)));
    muffle::Sound::shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Логический путь дорожки — сам `.bik` ролика.
#[test]
fn film_audio_is_the_bik_itself() {
    let root = std::env::temp_dir().join(format!("kdr-film-audio-{}", std::process::id()));
    std::fs::create_dir_all(root.join("Video")).unwrap();
    std::fs::write(root.join("Video/episode1.bik"), b"BIKi").unwrap();
    let assets = Assets::new(root.clone());
    assert_eq!(assets.film_audio("episode1"), "video/episode1.bik");
    assert_eq!(assets.film("episode1"), root.join("Video/episode1.bik"));
    let _ = std::fs::remove_dir_all(root);
}

/// Карточка ошибки (на месте несуществующего ролика) ДЕРЖИТ очередь: кадров нет (`frames_shown` стоит), тик не двигает очередь (не Switch), мышь не работает, Space идёт дальше, Esc кончает всё. Оригинал на месте этой карточки бросает `CasusImprovisus` c `mainmenu_no_film`.
#[test]
fn a_missing_film_becomes_an_error_card_that_holds_the_queue() {
    let _audio = crate::test_support::audio_singleton();
    let mut ctx = crate::testkit::ctx();
    // Очередь: карточка + один настоящий клип; шрифт не нужен — мерим механику, не пиксели.
    let mut film = FilmScene::from_clips(
        vec![
            FilmClip::error_card(
                "Вставьте диск Б и перезапустите игру.".to_owned(),
                "nope",
                None,
            ),
            FilmClip::playing(Box::new(OneFrame), None),
        ],
        SceneNode::Canvas(Box::new(EmptyScene)),
    );

    // Кадров нет, тик не заканчивает карточку сама.
    for _ in 0..8 {
        assert!(matches!(
            film.tick(Duration::from_millis(50), &mut ctx),
            SceneCmd::Redraw
        ));
    }
    assert_eq!(film.frames_shown(), 0, "у карточки нет кадров");

    // Мышь карточку не снимает.
    assert!(matches!(
        film.on_event(UiEvent::MouseDown, &mut ctx),
        SceneCmd::Continue
    ));

    // Space — к следующему клипу (уже не карточка: кадры пошли).
    assert!(matches!(
        film.on_event(
            UiEvent::Key {
                code: winit::keyboard::KeyCode::Space,
                state: UiElementState::Pressed,
                repeat: false,
            },
            &mut ctx
        ),
        SceneCmd::Redraw
    ));
    film.tick(Duration::from_millis(50), &mut ctx);
    assert!(
        film.frames_shown() > 0,
        "после карточки очередь дошла до настоящего клипа"
    );
}

/// Карточка ВИДИМА: с шрифтом из поставки на чёрном холсте появляются негёркие пиксели — тот же `.mlf`-тракт, что у экрана загрузки. Корпус-gated (шрифт `mila_s` из игры).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_missing_film_error_card_paints_its_message() {
    let _audio = crate::test_support::audio_singleton();
    let Some(base) = shipped_game_dir() else {
        panic!("KDR corpus not mounted");
    };
    let assets = Assets::new(base);
    let font =
        crate::shell::loading_screen::load_font(&assets, crate::shell::loading_screen::TITLE_FONT)
            .expect("mila_s из поставки обязан грузиться");
    let mut ctx = crate::testkit::ctx();
    let mut film = FilmScene::from_clips(
        vec![FilmClip::error_card(
            "Вставьте диск Б и перезапустите игру.".to_owned(),
            "nope",
            Some(font),
        )],
        SceneNode::Canvas(Box::new(EmptyScene)),
    );
    let canvas = film.render(&mut ctx);
    let painted = canvas.px.iter().filter(|&&px| px != 0xFF00_0000).count();
    assert!(
        painted > 100,
        "карточка обязана рисовать текст: {painted} негёрких пикселей мало"
    );
}

#[test]
fn ambient_pool_parses_rows_until_an_empty_name() {
    let bytes = ambient_table(
        "Sample Description\t25",
        &[
            "sounds/interface/noise/car.wav\t",
            "sounds/interface/noise/police.wav\t",
            "",                  // строка без колонок — ПРОПУСК [ДИЗ 0x4781cb -> 0x478259]
            "\t",                // пустое имя — обрыв чтения [ДИЗ 0x4781e6 -> 0x47827E]
            "after/break.wav\t", // ...и эта строка уже не читается
        ],
    );
    let pool = AmbientPool::parse(&bytes);
    assert_eq!(
        pool.samples,
        [
            "sounds/interface/noise/car.wav",
            "sounds/interface/noise/police.wav"
        ]
    );
    assert_eq!(pool.period, 25, "atoi(cell(0,1)) заголовка");
    assert_eq!(pool.delay_secs, AMBIENT_DELAY_FIRST);
    assert_eq!(pool.next_fire, None);
}

#[test]
fn ambient_pool_defaults_without_a_header_number() {
    // Второго столбца в заголовке нет — период остаётся литералом 40 {ДИЗ 0x478173}.
    let bytes = ambient_table("Sample Description", &["a.wav\t"]);
    assert_eq!(AmbientPool::parse(&bytes).period, AMBIENT_PERIOD_DEFAULT);
    // Нечисловое поле — atoi даёт ноль, как у слотов раскладки.
    let bytes = ambient_table("Sample Description\tсразу", &["a.wav\t"]);
    assert_eq!(AmbientPool::parse(&bytes).period, 0);
    // Совсем пустой файл — только дефолты.
    let pool = AmbientPool::parse(&[]);
    assert!(pool.samples.is_empty());
    assert_eq!(pool.period, AMBIENT_PERIOD_DEFAULT);
}

#[test]
fn ambient_first_tick_only_latches_the_clock() {
    let bytes = ambient_table("Sample Description\t30", &["n.wav\t"]);
    let mut pool = AmbientPool::parse(&bytes);
    let mut rng = AmbientRng::new(7);
    // Первый кадр: next_fire == 0.0 -> запомнить now и молчать {ДИЗ 0x47b465}.
    assert_eq!(ambient_tick(&mut pool, 100.0, &mut rng), None);
    assert_eq!(pool.next_fire, Some(100.0));
    // Интервал ещё не вышел — тишина (comiss + jbe).
    assert_eq!(ambient_tick(&mut pool, 105.0, &mut rng), None);
}

#[test]
fn ambient_fires_after_the_delay_and_redraws_it() {
    let bytes = ambient_table("Sample Description\t7", &["a.wav\t", "b.wav\t", "c.wav\t"]);
    let mut pool = AmbientPool::parse(&bytes);
    pool.delay_secs = 5.0;
    let mut rng = AmbientRng::new(11);
    assert_eq!(ambient_tick(&mut pool, 0.0, &mut rng), None);
    // 0.0 - 0.0 <= 5.0: на первом же кадре после защёлки — рано.
    assert_eq!(ambient_tick(&mut pool, 5.0, &mut rng), None);
    let fired = ambient_tick(&mut pool, 5.001, &mut rng).expect("интервал вышел");
    assert!(fired == "a.wav" || fired == "b.wav" || fired == "c.wav");
    assert_eq!(pool.next_fire, Some(5.001), "удар переставил часы");
    // Новый интервал — rand() % 7 + 10, то есть [10, 17) {ДИЗ 0x47b4b8..0x47b4c9}.
    assert!((10.0..17.0).contains(&pool.delay_secs));
    // И сразу снова тихо: новый интервал не меньше десяти секунд.
    assert_eq!(ambient_tick(&mut pool, 20.0, &mut rng), None);
}

#[test]
fn ambient_determinism_same_seed_same_strikes() {
    let bytes = ambient_table("Sample Description\t30", &["a.wav\t", "b.wav\t"]);
    let run = |seed: u32| {
        let mut pool = AmbientPool::parse(&bytes);
        pool.delay_secs = 1.0;
        let mut rng = AmbientRng::new(seed);
        let mut strikes = Vec::new();
        ambient_tick(&mut pool, 0.0, &mut rng);
        let mut now = 0.0;
        for _ in 0..8 {
            now += 60.0;
            if let Some(sample) = ambient_tick(&mut pool, now, &mut rng) {
                strikes.push((sample, pool.delay_secs));
            }
        }
        strikes
    };
    assert_eq!(run(42), run(42), "один сид -- одна последовательность");
    // Период 30: каждый интервал лежит в [10, 40).
    for (_, delay) in run(42) {
        assert!((10.0..40.0).contains(&delay));
    }
}

#[test]
fn ambient_empty_pool_never_fires() {
    let mut pool = AmbientPool::default();
    let mut rng = AmbientRng::new(1);
    assert_eq!(ambient_tick(&mut pool, 0.0, &mut rng), None);
    assert_eq!(ambient_tick(&mut pool, 1000.0, &mut rng), None);
    assert_eq!(pool.next_fire, None, "пустой пул и часы не защёлкивает");
}

#[test]
fn menu_ambient_plays_noise_then_thunder_into_the_log() {
    let noise = AmbientPool::parse(&ambient_table("Sample Description\t30", &["n.wav\t"]));
    let thunder = AmbientPool::parse(&ambient_table("Sample Description\t15", &["t.wav\t"]));
    let mut ambient = MenuAmbient::new(noise, thunder, 3);
    let mut player = WidgetSoundPlayer::default();
    // Первый тик защёлкивает часы, второй (интервал 10 с) ударяет оба пула.
    ambient.tick(Duration::from_secs(1), &mut player);
    assert!(player.played_log().is_empty());
    ambient.tick(Duration::from_secs(11), &mut player);
    // Порядок оригинала: noise, затем thunder {ДИЗ 0x47a7c8..0x47a7d3}; журнал ведётся и без звуковой системы (безголовый тест меряет его, не звук).
    assert_eq!(player.played_log(), ["n.wav", "t.wav"]);
}

/// Корпус-гейт: шипнутые Noise.txt/Thunder.txt — 13 шумов периодом 30 и 3 грома периодом 15, все имена — файлы `sounds/interface/...`. Без игровых данных — пропуск.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn shipped_noise_and_thunder_pools() {
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        return;
    }
    let assets = Assets::new(base);
    let noise = read_ambient_pool(&assets, "Noise");
    assert_eq!(noise.samples.len(), 13, "13 шумовых сэмплов");
    assert_eq!(noise.period, 30);
    assert!(noise
        .samples
        .iter()
        .all(|s| s.starts_with("sounds/interface/")));
    assert!(noise
        .samples
        .contains(&"sounds/interface/noise/car.wav".to_owned()));
    let thunder = read_ambient_pool(&assets, "Thunder");
    assert_eq!(thunder.samples.len(), 3, "3 грома");
    assert_eq!(thunder.period, 15);
    assert!(thunder
        .samples
        .iter()
        .all(|s| s.starts_with("sounds/interface/thunder/")));
}
