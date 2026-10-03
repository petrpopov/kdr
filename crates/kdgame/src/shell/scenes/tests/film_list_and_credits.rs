//! Тесты меню: список роликов, титры, настройки, отрисовка экранов.

use super::*;

/// Приёмка задачи B, пункт 1: дочерний диалог — свойство ОДНОЙ формы.
///
/// `VideoMenu` его несёт (`sub_4758F0` строит `VideoMenuImp` в конструкторе), остальные формы
/// меню — нет, и уход с формы диалог не уничтожает, а паркует: `MenuMgr::SetActiveForm`
/// (`sub_47B240`) форму по имени НАХОДИТ, а строит только отсутствующую.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn only_the_video_menu_carries_the_film_list_dialog() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    with_movie_mask(0);
    let assets = std::rc::Rc::new(Assets::new(base));

    for name in ["MainMenu", "GameMenu", "OptionsMenu", "CreditsMenu"] {
        let menu = MenuScene::open(assets.clone(), name, SystemConfig::default());
        assert!(menu.video.is_none(), "{name} не несёт списка роликов");
    }

    let mut menu = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
    assert!(menu.video.is_some(), "VideoMenu несёт");
    assert!(menu.parked_video.is_none());
    // Уход на `MainMenu` паркует ребёнка, а не выбрасывает его.
    assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
    assert_eq!(menu.active, "MainMenu");
    assert!(menu.video.is_none(), "на MainMenu диалога нет");
    assert!(menu.parked_video.is_some(), "...но он не уничтожен");
    crate::core::config::init_registry(SystemConfig::default());
}

/// Приёмка задачи B, пункт 2, ТОЧНЫЕ индексы: маска реестра решает, какие строки подписаны.
/// При `game.movies == 0` список пуст (чистая установка — так у оригинала), при `0b101` в нём
/// ровно две записи, и это записи **0 и 2** таблицы `0x70BD08`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_registry_mask_decides_which_films_the_dialog_lists() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));

    with_movie_mask(0);
    let empty = MenuScene::open(assets.clone(), "VideoMenu", SystemConfig::default());
    assert_eq!(
        empty.video.as_ref().map(VideoMenuImpView::len),
        Some(0),
        "на чистой установке список пуст по устройству оригинала"
    );

    with_movie_mask(0b101);
    let two = MenuScene::open(assets.clone(), "VideoMenu", SystemConfig::default());
    let dialog = two.video.as_ref().expect("диалог построен");
    assert_eq!(dialog.entries(), &[0, 2]);
    assert_eq!(
        dialog.labels(),
        &["Paradise Team Лого".to_owned(), "Интро".to_owned()]
    );

    with_movie_mask(255);
    let all = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
    assert_eq!(all.video.as_ref().map(VideoMenuImpView::len), Some(8));
    crate::core::config::init_registry(SystemConfig::default());
}

/// Приёмка задачи B, пункт 3 — СОБЫТИЯМИ, а не вызовом обработчика.
///
/// `cancel` (`265,378,357,416` плюс собственный сдвиг листа `164,90`) закрывает диалог и уводит
/// на `MainMenu` ≙ `sub_476E30`: `form->slot7()->slot12(form)`, который `sub_479E10` безусловно
/// сводит туда же. `ok` при пустом списке не делает НИЧЕГО и никуда не уходит.
///
/// ⛔ Между нажатием и отпусканием ходит мышь — без этого тест слеп: `Hotspot::on_mouse`
/// пересчитывает состояние из `(inside, down)`, и 1876 зелёных тестов однажды не заметили, что
/// не работает ни одна кнопка меню.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cancel_closes_the_film_list_and_ok_on_an_empty_one_does_nothing() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    // Лист 471×420 центрируется в 800×600 -> (164, 90).
    let (ok_x, ok_y) = (164 + (118 + 209) / 2, 90 + (378 + 416) / 2);
    let (cancel_x, cancel_y) = (164 + (265 + 357) / 2, 90 + (378 + 416) / 2);

    with_movie_mask(0);
    let mut menu = MenuScene::open(assets.clone(), "VideoMenu", SystemConfig::default());
    menu.on_event(
        UiEvent::MouseMove {
            x: ok_x,
            y: ok_y - 1,
        },
        &mut ctx,
    );
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(
        UiEvent::MouseMove {
            x: ok_x,
            y: ok_y + 1,
        },
        &mut ctx,
    );
    let fired = menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert!(
        matches!(fired, SceneCmd::Continue),
        "ОК при пустом списке не делает ничего: `selected < count` не выполнено"
    );
    assert_eq!(menu.active, "VideoMenu", "и никуда не уводит");
    assert!(menu.video.is_some());

    // ...а `cancel` уводит, и диалог уезжает в парковку вместе с формой.
    menu.on_event(
        UiEvent::MouseMove {
            x: cancel_x,
            y: cancel_y - 1,
        },
        &mut ctx,
    );
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(
        UiEvent::MouseMove {
            x: cancel_x,
            y: cancel_y + 1,
        },
        &mut ctx,
    );
    assert!(matches!(
        menu.on_event(UiEvent::MouseUp, &mut ctx),
        SceneCmd::Redraw
    ));
    assert_eq!(menu.active, "MainMenu");
    assert!(menu.video.is_none());
    assert!(menu.parked_video.is_some());
    crate::core::config::init_registry(SystemConfig::default());
}

/// Приёмка обеих задач раунда 13 разом, СОБЫТИЯМИ: клик по «Новая» на `GameMenu` взводит в
/// `game.movies` бит ролика `episode1` — и ТОЛЬКО его, — а список меню «Ролики» после этого
/// вырастает ровно на одну строку, «Эпизод 1».
///
/// ⛔ Не вызов `mark_watched` руками и не `act(NewGame)`: путь до пометки идёт через
/// `MenuScene::entry_film` (≙ `sub_477A90`), и именно ПУТЬ раунд 10 уже однажды оставил мёртвым
/// при зелёной формуле. Дрожь между нажатием и отпусканием обязательна — урок раунда 3.
///
/// ⚠️ `Video/episode1.h264` в поставке нет, поэтому сцена ролика не строится и `Switch` уводит
/// сразу на загрузку. Бит при этом взводится всё равно, и это ОРИГИНАЛ: цикл `sub_46BCE0`
/// стоит до открытия файлов (`0x46BDB5`), а не после.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn starting_a_new_game_raises_the_episode1_bit_and_grows_the_film_list_by_that_one_row() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    // Чистая установка: маска нулевая, список роликов пуст.
    with_movie_mask(0);
    let empty = MenuScene::open(assets.clone(), "VideoMenu", SystemConfig::default());
    assert_eq!(empty.video.as_ref().map(VideoMenuImpView::len), Some(0));

    let mut menu = MenuScene::open(assets.clone(), "GameMenu", SystemConfig::default());
    let new = menu
        .hotspots
        .iter()
        .find(|hotspot| hotspot.action == MenuAction::NewGame)
        .expect("GameMenu.txt объявляет кнопку `new`")
        .rect;
    // Числа таблицы, чтобы уехавшая кнопка ловилась здесь, а не молча промахивалась.
    assert_eq!(new, Rect::new(644, 229, 762, 261));
    let (x, y) = ((new.l + new.r) / 2, (new.t + new.b) / 2);
    menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
    assert!(matches!(
        menu.on_event(UiEvent::MouseUp, &mut ctx),
        SceneCmd::Switch(_)
    ));

    // Точное значение, а не «бит стоит»: `episode1` — запись 3 таблицы `0x70BD08`.
    assert_eq!(
        registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .int(crate::logic::movies::MOVIES_KEY),
        0b1000,
        "взведён бит 3 и только он"
    );

    // ...и список вырос ровно на эту запись.
    let grown = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
    let dialog = grown.video.as_ref().expect("диалог построен");
    assert_eq!(dialog.entries(), &[3]);
    assert_eq!(dialog.labels(), &["Эпизод 1".to_owned()]);
    crate::core::config::init_registry(SystemConfig::default());
}

/// Вторая сторона того же механизма: `ok` в самом меню роликов тоже проходит через пометку
/// (≙ `sub_46AF10` -> верхний цикл `sub_46BCE0`), а не только «новая игра».
///
/// Маска ставится в `0b1` — виден один `pub_logo`; жмём `ok` СОБЫТИЯМИ и проверяем, что маска
/// осталась ровно `0b1`: read-modify-write повторного ролика ничего не добавляет и ничего не
/// теряет. Мутант с `=` вместо `|=` дал бы то же значение — поэтому вторая половина теста
/// ставит вдобавок бит 2 и требует, чтобы после `ok` по `pub_logo` он УЦЕЛЕЛ.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ok_on_the_film_list_marks_through_the_same_read_modify_write() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    let (ok_x, ok_y) = (164 + (118 + 209) / 2, 90 + (378 + 416) / 2);

    with_movie_mask(0b101);
    let mut menu = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
    assert_eq!(
        menu.video
            .as_ref()
            .and_then(VideoMenuImpView::selected_movie),
        Some(&crate::logic::movies::MOVIES[0]),
        "выбрана первая строка -- pub_logo"
    );
    menu.on_event(
        UiEvent::MouseMove {
            x: ok_x,
            y: ok_y - 1,
        },
        &mut ctx,
    );
    menu.on_event(UiEvent::MouseDown, &mut ctx);
    menu.on_event(
        UiEvent::MouseMove {
            x: ok_x,
            y: ok_y + 1,
        },
        &mut ctx,
    );
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert_eq!(
        registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .int(crate::logic::movies::MOVIES_KEY),
        0b101,
        "бит 0 уже стоял, бит 2 обязан уцелеть -- это `|=`, а не `=`"
    );
    crate::core::config::init_registry(SystemConfig::default());
}

/// **Приёмка задачи: двойной клик по строке играет ролик, минуя `ОК`.**
///
/// Гоняется СОБЫТИЯМИ сцены, как игрок: движение, нажатие, ДРОЖЬ в один пиксель, отпускание,
/// второе нажатие. Дрожь тут не украшение — она и есть проверка допуска `<= 2.0` из
/// `sub_4AD130`: тест без движения между нажатием и отпусканием проверял бы жест, недоступный
/// человеку, и однажды уже пропустил, что в игре не нажимается ни одна кнопка.
///
/// Целится в строку 1 (`intro`) при выборе, стоящем на строке 0, — значит проверяется и то,
/// ЧТО именно заиграло: мутант, играющий «выбранное до клика», отдал бы `pub_logo`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_double_click_on_a_row_plays_that_film_without_touching_ok() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    // Биты 0 и 2 -- `pub_logo` и `intro`; строка 1 списка это запись 2 таблицы.
    with_movie_mask(0b101);
    let mut menu = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
    let row = menu
        .video
        .as_ref()
        .expect("VideoMenu несёт диалог")
        .row_rect(1)
        .expect("вторая строка списка");
    let (x, y) = ((row.l + row.r) / 2, (row.t + row.b) / 2);
    assert_eq!(menu.video.as_ref().map(VideoMenuImpView::selected), Some(0));

    // Первый клик: выбор переезжает на строку 1, ролик НЕ играет.
    menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
    assert!(matches!(
        menu.on_event(UiEvent::MouseDown, &mut ctx),
        SceneCmd::Redraw
    ));
    assert_eq!(menu.video.as_ref().map(VideoMenuImpView::selected), Some(1));
    // ⛔ Дрожь руки между нажатием и отпусканием -- ровно один пиксель, внутри допуска.
    menu.on_event(UiEvent::MouseMove { x, y: y + 1 }, &mut ctx);
    menu.on_event(UiEvent::MouseUp, &mut ctx);
    assert_eq!(menu.active, "VideoMenu", "одиночный клик никуда не уводит");

    // Второй клик -- он же двойной. проигрыватель поднимается ОВЕРЛЕЕМ ЭТОЙ ЖЕ
    // сцены (`47B240` не заменяет объекты), поэтому сцена перерисовывается, а не
    // переключается на построенное заново меню.
    let played = menu.on_event(UiEvent::MouseDown, &mut ctx);
    assert!(
        matches!(played, SceneCmd::Redraw),
        "двойной клик обязан поднять плёнку оверлеем текущей сцены, а не переключить сцену"
    );
    assert!(
        menu.film_playing(),
        "двойной клик обязан УВЕСТИ на проигрыватель, а не оставить список"
    );
    assert_eq!(
        menu.film_list_selection(),
        Some(1),
        "и играет именно выбранная строка: выбор при подъёме плёнки не трогается"
    );
    // И заиграл ИМЕННО `intro`: бит 2 таблицы `0x70BD08`, взведённый верхним циклом
    // `sub_46BCE0`. Бит 0 (`pub_logo`) стоял и обязан уцелеть.
    assert_eq!(
        registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .int(crate::logic::movies::MOVIES_KEY),
        0b101,
        "маска уже содержала оба бита -- сыграл intro, а не episode1"
    );
    crate::core::config::init_registry(SystemConfig::default());
}

/// ⛔ Два МЕДЛЕННЫХ клика подряд роликом не становятся: детектор двойного клика — не «второй
/// клик по той же строке». Окно проверяется на самом детекторе (там его можно двигать), а
/// здесь — что сцена вообще спрашивает детектор, а не играет по любому повторному нажатию.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn two_clicks_outside_the_double_click_window_do_not_play_anything() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    with_movie_mask(0b1);
    let mut menu = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
    // Окно сводится к нулю -- любой второй клик оказывается «поздним».
    menu.double_click.interval = std::time::Duration::ZERO;
    let row = menu
        .video
        .as_ref()
        .expect("VideoMenu несёт диалог")
        .row_rect(0)
        .expect("первая строка списка");
    let (x, y) = ((row.l + row.r) / 2, (row.t + row.b) / 2);
    menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
    for _ in 0..4 {
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x, y: y + 1 }, &mut ctx);
        menu.on_event(UiEvent::MouseUp, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
    }
    assert_eq!(
        menu.active, "VideoMenu",
        "четыре медленных клика -- и ни одного ролика"
    );
    crate::core::config::init_registry(SystemConfig::default());
}

/// Клавиатура диалога — СОБЫТИЯМИ сцены, и она НЕ та же, что у титров: ↓ переставляет
/// выбор, Esc закрывает.
///
/// ⛔ На `VideoMenu` без открытого диалога Escape не делает ничего (слот 37 формы —
/// унаследованный `sub_630B80`), и обратное однажды было портовой выдумкой. Здесь клавишу
/// ловит РЕБЁНОК, у которого слот 34 свой (`sub_476E90`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_film_lists_own_keys_move_the_selection_and_close_it() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    with_movie_mask(255);
    let mut menu = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
    assert_eq!(menu.video.as_ref().map(VideoMenuImpView::selected), Some(0));
    assert!(matches!(
        menu.on_event(press(KeyCode::ArrowDown), &mut ctx),
        SceneCmd::Redraw
    ));
    assert_eq!(menu.video.as_ref().map(VideoMenuImpView::selected), Some(1));
    assert_eq!(
        menu.video
            .as_ref()
            .and_then(VideoMenuImpView::selected_movie),
        Some(&crate::logic::movies::MOVIES[1])
    );
    assert!(matches!(
        menu.on_event(press(KeyCode::Escape), &mut ctx),
        SceneCmd::Redraw
    ));
    assert_eq!(menu.active, "MainMenu");
    crate::core::config::init_registry(SystemConfig::default());
}

/// **Титры ползут, и ползут ровно на `(int)(прошло · 20.0)` пикселя.**
///
/// Гоняется СОБЫТИЯМИ сцены — `Scene::tick`, тот самый вызов, который делает драйвер, — а не
/// вызовом [`CreditsRoll::tick`] напрямую: раунд 10 уже закрывал формулу зелёным тестом при
/// мёртвом пути до неё.
///
/// Обе стороны усечения `cvttss2si` (`0x4772C1`): `0.049 · 20 = 0.98` — ноль, `0.051 · 20 =
/// 1.02` — единица. Округляющий мутант дал бы `1` и `1`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_credits_scroll_by_exactly_twenty_pixels_per_second_of_scene_ticks() {
    let _audio = crate::test_support::audio_singleton();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let held = TestCtx::new();

    for (seconds, expected) in [
        (0.049_f32, 0),
        (0.051_f32, 1),
        (1.0_f32, 20),
        (5.0_f32, 100),
    ] {
        let mut menu = MenuScene::open(assets.clone(), "CreditsMenu", SystemConfig::default());
        assert_eq!(
            menu.credits.as_ref().map(CreditsRoll::advance),
            Some(0),
            "открытый экран стоит на нуле"
        );
        let mut ctx = held.ctx();
        assert!(matches!(
            menu.tick(Duration::from_secs_f32(seconds), &mut ctx),
            SceneCmd::Redraw
        ));
        let credits = menu.credits.as_ref().expect("роль построена");
        assert_eq!(credits.advance(), expected, "прошло {seconds} с");
        // Сдвиг текстбокса — тот же счёт со знаком минус (`slot56(-v5)`), пока не упёрся.
        assert_eq!(credits.scroll(), -expected);
    }
}

/// Несколько тиков подряд копятся, а не заменяют друг друга: 0.25 + 0.25 + 0.5 = 1.0 с = 20.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn successive_scene_ticks_accumulate_into_one_offset() {
    let _audio = crate::test_support::audio_singleton();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let mut menu = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
    let held = TestCtx::new();
    let mut ctx = held.ctx();
    for seconds in [0.25_f32, 0.25, 0.5] {
        menu.tick(Duration::from_secs_f32(seconds), &mut ctx);
    }
    assert_eq!(
        menu.credits.as_ref().map(CreditsRoll::advance),
        Some(20),
        "0.25 + 0.25 + 0.5 секунды -- это ровно двадцать пикселей"
    );
}

/// ⛔ Прокрутка — свойство ОДНОЙ формы, а не всех: слот 37 переопределяет только `CreditsMenu`.
/// Обе стороны — на `MainMenu` роли нет вовсе, и уход с титров её уносит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn no_form_but_the_credits_has_a_roll_at_all() {
    let _audio = crate::test_support::audio_singleton();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    for name in ["MainMenu", "GameMenu", "OptionsMenu", "VideoMenu"] {
        let mut menu = MenuScene::open(assets.clone(), name, SystemConfig::default());
        assert!(menu.credits.is_none(), "{name} не крутит титры");
        menu.tick(Duration::from_secs_f32(5.0), &mut ctx);
        assert!(menu.credits.is_none(), "{name} после тика");
    }

    let mut credits = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
    assert!(credits.credits.is_some());
    credits.tick(Duration::from_secs_f32(5.0), &mut ctx);
    assert_eq!(
        credits.credits.as_ref().map(CreditsRoll::advance),
        Some(100)
    );
    // ...а Escape уводит на `MainMenu` и роль исчезает вместе с формой.
    assert!(matches!(
        credits.on_event(press(KeyCode::Escape), &mut ctx),
        SceneCmd::Redraw
    ));
    assert_eq!(credits.active, "MainMenu");
    assert!(credits.credits.is_none());
}

/// Кадр титров — это плитка плюс текст, а не чёрный прямоугольник.
///
/// ⛔ И ни одного пикселя ключа прозрачности: плитки грузятся тем же
/// [`skin_ui::tga::decode_picture`], что и остальной интерфейс.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_credits_frame_carries_a_tile_and_moving_text() {
    let _audio = crate::test_support::audio_singleton();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    let assets = std::rc::Rc::new(Assets::new(base));
    let mut menu = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
    assert_eq!(
        menu.credits.as_ref().and_then(CreditsRoll::tile_path),
        Some("pictures/interface/credits/newtile_01.tga")
    );
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    let fingerprint = |canvas: &Canvas| {
        canvas.px.iter().fold(0u64, |acc, pixel| {
            acc.wrapping_mul(31).wrapping_add(u64::from(*pixel))
        })
    };
    let first = menu.render(&mut ctx);
    assert_eq!((first.w, first.h), (800, 600));
    assert_ne!(
        first
            .px
            .iter()
            .filter(|pixel| **pixel != 0xFF00_0000)
            .count(),
        0,
        "плитка обязана лечь на кадр"
    );
    assert_eq!(
        first
            .px
            .iter()
            .filter(|pixel| skin_ui::tga::is_source_color_key(**pixel))
            .count(),
        0,
        "ключ прозрачности утёк в кадр"
    );

    // Первый кадр -- ОДНА плитка: конструктор подбивает роль 34 пустыми строками
    // (`0x258 / 18 + 1`), то есть 612 пикселями, а коробка высотой 599. Пока сдвиг меньше 13,
    // ни одной буквы на экране нет, и это оригинал, а не пустой экран.
    //
    // Две секунды -- сорок пикселей, и текст выезжает снизу.
    menu.tick(Duration::from_secs_f32(2.0), &mut ctx);
    let moved = menu.render(&mut ctx);
    assert_ne!(
        fingerprint(&first),
        fingerprint(&moved),
        "текст обязан выехать в коробку"
    );
    // ...и продолжает ехать.
    menu.tick(Duration::from_secs_f32(1.0), &mut ctx);
    let further = menu.render(&mut ctx);
    assert_ne!(fingerprint(&moved), fingerprint(&further));
}

/// `OptionsMenu` is a backdrop carrying a child dialog, not a menu of buttons: zero hotspots
/// and a built `OptionsScreen`. Both sides -- `MainMenu` has the buttons and no dialog.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_options_menu_is_pure_decoration_and_carries_the_settings_dialog() {
    let _audio = crate::test_support::audio_singleton();
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        eprintln!("skip: the game data tree is not mounted");
        return;
    }
    let assets = std::rc::Rc::new(Assets::new(base));

    let options = MenuScene::open(assets.clone(), "OptionsMenu", SystemConfig::default());
    assert_eq!(
        options.hotspots.len(),
        0,
        "the five `widget` rows are decoration -- `ok`/`cancel` of the child dialog are the way out"
    );
    assert!(
        options.options.is_some(),
        "the child `OptionsScreen` dialog must be built with the form"
    );
    // The five rows are still DRAWN where their art exists -- and it mostly does not: they name
    // `MainMenu/video|audio|gameplay|system|back.tga`, of which only `video.tga` and `back.tga`
    // are shipped at all. That the other three are missing is itself the evidence that these
    // rows are leftovers rather than a working menu.
    assert_eq!(options.static_images.len(), 2);
    assert_eq!(options.videos.len(), 5, "the bink decorations still play");

    let main = MenuScene::open(assets, "MainMenu", SystemConfig::default());
    assert!(
        main.options.is_none(),
        "no other form owns an OptionsScreen"
    );
    assert_eq!(main.hotspots.len(), 5);
}

/// ⛔ **A level starts on the settings the player has JUST applied.**
///
/// The whole reason [`crate::core::config::registry`] exists: the options screen is one click
/// away from `new`, `ok` (`sub_4811A0`) writes the registry, and the level loader is handed
/// what the registry says at that moment — never a snapshot from when the menu was built. The
/// scene is deliberately constructed with a stale `SystemConfig` that says the OPPOSITE, so an
/// implementation that kept and read it would be caught here.
///
/// Driven the way a player drives it: a real click on a real checkbox of the shipped `Video`
/// page, then a real click on `ok`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_started_level_is_handed_the_settings_the_options_screen_just_wrote() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        eprintln!("skip: the game data tree is not mounted");
        return;
    }
    // `ok` writes a real `system.cfg`; send it to a scratch directory, not the developer's.
    let _scratch = crate::core::config::testing::ScratchConfigDir::new("menu-into-game");
    // ⛔ Touch the registry BEFORE seeding it. `init_registry`'s `OnceLock::set` path drops its
    // value outright when a sibling test's first `registry()` call wins the race, and then this
    // test runs against whatever `system.cfg` that first touch happened to load. Forcing the
    // initialization first makes `init_registry` take its overwrite-under-the-lock branch.
    let _ = registry();
    crate::core::config::init_registry(SystemConfig::default());

    // The stale clone says `marks_on_walls = 1`, which is also `sub_4908A0`'s own default --
    // the player is about to turn it OFF.
    let stale = SystemConfig::parse("game.marks_on_walls \"1\"\r\n");
    let mut menu = MenuScene::open(std::rc::Rc::new(Assets::new(base)), "OptionsMenu", stale);
    assert_eq!(
        menu.level_settings().int("game.marks_on_walls"),
        1,
        "the session starts at the registered default"
    );

    // `marks` is record 0 of `SETTINGS`, on the `Video` page the dialog opens on.
    let rect = menu
        .options
        .as_ref()
        .expect("OptionsMenu carries the dialog")
        .control_rect(0)
        .expect("the `marks` checkbox");
    let (x, y) = ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2);
    menu.pump_options(UiEvent::MouseMove { x, y });
    menu.pump_options(UiEvent::MouseDown);
    menu.pump_options(UiEvent::MouseUp);
    assert_eq!(
        menu.level_settings().int("game.marks_on_walls"),
        1,
        "a staged widget has not been applied yet -- only `ok` applies"
    );

    // `ok` is `118,378,209,416` in `OptionsScreen.txt`, plus the dialog's own (164, 90).
    let (ok_x, ok_y) = (164 + 163, 90 + 397);
    menu.pump_options(UiEvent::MouseMove { x: ok_x, y: ok_y });
    menu.pump_options(UiEvent::MouseDown);
    let closed = menu.pump_options(UiEvent::MouseUp);
    assert!(
        matches!(closed, Some(SceneCmd::Redraw)),
        "`ok` applies and leaves the OptionsMenu"
    );
    assert_eq!(menu.active, "MainMenu");

    // And THIS is what the starting level is handed.
    assert_eq!(
        menu.level_settings().get_str("game.marks_on_walls"),
        Some("0"),
        "the level must see what the player just applied, not the clone this scene was built with"
    );
    assert_eq!(menu.level_settings().int("game.marks_on_walls"), 0);

    // ...and the transition that consumes it still runs end to end.
    assert!(matches!(menu.act(MenuAction::Game), SceneCmd::Redraw));
    assert_eq!(menu.active, "GameMenu");
    assert!(
        matches!(menu.act(MenuAction::NewGame), SceneCmd::Switch(_)),
        "`new` starts a level (or its diagnostic), it does not sit still"
    );
    // The registry is process-wide; leave it on the registered defaults rather than on this
    // test's edit.
    crate::core::config::init_registry(SystemConfig::default());
}

/// B2/1b: the settings dialog is ONE object that survives leaving `OptionsMenu`.
///
/// `MenuMgr::SetActiveForm` (`sub_47B240`) never destroys a form — it looks it up by name
/// (`sub_48A730`: find, build only if absent) and activates it. `back` out of the settings is
/// `sub_479E10` routing to `MainMenu`, not a teardown. So a value staged but not applied, the
/// tab the player was on, and the raised `dirtyNew` flag all have to be there on the way back —
/// and the next `ok` must apply that older edit, which is exactly what a rebuilt dialog lost.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn leaving_the_settings_dialog_and_coming_back_keeps_what_was_staged() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        eprintln!("skip: the game data tree is not mounted");
        return;
    }
    let _scratch = crate::core::config::testing::ScratchConfigDir::new("menu-dialog-parked");
    let _ = registry();
    crate::core::config::init_registry(SystemConfig::default());

    let mut menu = MenuScene::open(
        std::rc::Rc::new(Assets::new(base)),
        "OptionsMenu",
        SystemConfig::default(),
    );

    // Flip `marks` (record 0) without pressing `ok`, and note the tab is `Video`.
    let rect = menu
        .options
        .as_ref()
        .expect("OptionsMenu carries the dialog")
        .control_rect(0)
        .expect("the `marks` checkbox");
    let (x, y) = ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2);
    menu.pump_options(UiEvent::MouseMove { x, y });
    menu.pump_options(UiEvent::MouseDown);
    menu.pump_options(UiEvent::MouseUp);
    let staged = menu.options.as_ref().expect("still open").staged_value(0);
    assert_eq!(staged, 0.0, "the checkbox was ticked off but not applied");
    assert_eq!(
        menu.level_settings().int("game.marks_on_walls"),
        1,
        "nothing has reached the registry -- only `ok` applies"
    );

    // Leave the way `back` does, and come back.
    assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
    assert_eq!(menu.active, "MainMenu");
    assert!(menu.options.is_none(), "the dialog is down...");
    assert!(menu.parked_options.is_some(), "...but not destroyed");
    assert!(matches!(menu.act(MenuAction::Options), SceneCmd::Redraw));
    assert_eq!(menu.active, "OptionsMenu");

    assert_eq!(
        menu.options.as_ref().expect("open again").staged_value(0),
        staged,
        "⛔ the staged edit must survive the round trip -- a rebuilt dialog would read 1 again"
    );

    // ...and the next `ok` applies that older edit, which is the whole observable point.
    let (ok_x, ok_y) = (164 + 163, 90 + 397);
    menu.pump_options(UiEvent::MouseMove { x: ok_x, y: ok_y });
    menu.pump_options(UiEvent::MouseDown);
    menu.pump_options(UiEvent::MouseUp);
    assert_eq!(
        menu.level_settings().get_str("game.marks_on_walls"),
        Some("0"),
        "⛔ the edit made before `back` is what `ok` writes now"
    );

    crate::core::config::init_registry(SystemConfig::default());
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn real_game_menu_builds_five_buttons_including_the_inert_pair() {
    let _audio = crate::test_support::audio_singleton();
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        return;
    }
    let menu = MenuScene::open(
        std::rc::Rc::new(Assets::new(base)),
        "GameMenu",
        SystemConfig::default(),
    );
    assert_eq!(menu.hotspots.len(), 5);
    assert!(menu
        .hotspots
        .iter()
        .any(|hotspot| hotspot.action == MenuAction::Multiplayer));
    assert!(menu
        .hotspots
        .iter()
        .any(|hotspot| hotspot.action == MenuAction::Training));
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn real_main_menu_builds_five_buttons_and_five_video_decorations() {
    let _audio = crate::test_support::audio_singleton();
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        return;
    }
    let menu = MenuScene::open(
        std::rc::Rc::new(Assets::new(base)),
        "MainMenu",
        SystemConfig::default(),
    );
    assert_eq!(menu.hotspots.len(), 5);
    assert_eq!(menu.videos.len(), 5);
    assert!(menu.hotspots.iter().all(|hotspot| {
        hotspot.images.normal.is_some()
            && hotspot.images.selected.is_some()
            && hotspot.images.pressed.is_some()
    }));
}

/// Дефект живого прогона 2026-08-14: кнопка «ВИДЕО» приезжала сплошным голубым, и голубые
/// полосы шли по краю рамки настроек и вокруг `ОК`/`ОТМЕНА`.
///
/// Голубой — ключ прозрачности ([`skin_ui::tga::SOURCE_COLOR_KEY`]), а не цвет. Проверяем по
/// шипнутым файлам и на СОБРАННОМ кадре: у исходных растров ключевые пиксели есть, у кадра —
/// ни одного.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_real_menu_and_options_screens_render_without_one_cyan_pixel() {
    let _audio = crate::test_support::audio_singleton();
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        return;
    }
    let assets = Assets::new(base);
    // Сначала — что чинить есть что: сырой растр кнопки на 64% состоит из ключа.
    let raw = std::fs::read(assets.asset("pictures/interface/MainMenu/video.tga")).unwrap();
    let unkeyed = skin_ui::tga::decode(&raw).unwrap();
    assert_eq!(
        unkeyed
            .px
            .iter()
            .filter(|pixel| skin_ui::tga::is_source_color_key(**pixel))
            .count(),
        1698
    );

    let mut menu = MenuScene::open(
        std::rc::Rc::new(assets),
        "MainMenu",
        SystemConfig::default(),
    );
    let sound = skin_ui::audio::SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for step in 0..2 {
        if step == 1 {
            assert!(matches!(menu.act(MenuAction::Options), SceneCmd::Redraw));
        }
        let frame = menu.render(&mut ctx);
        let cyan = frame
            .px
            .iter()
            .filter(|pixel| skin_ui::tga::is_source_color_key(**pixel))
            .count();
        assert_eq!(cyan, 0, "step {step}: ключ прозрачности утёк в кадр");
        // И ключевые места стали ЧЁРНЫМИ, а не дырами: единственные непрозрачные пиксели
        // кадра — чистый ноль из ещё не декодированной подложки видео-виджета, которую
        // `VideoWidget::composite` кладёт копированием (это его давняя повадка, не наша).
        assert!(frame
            .px
            .iter()
            .all(|pixel| pixel >> 24 == 0xFF || *pixel == 0));
    }
}

/// Диалог роликов действительно ПОПАДАЕТ в кадр, а не просто существует в поле.
///
/// Три независимые проверки: ключ прозрачности в кадр не течёт (картинки диалога грузятся
/// `decode_picture`, как весь остальной интерфейс); кадр с диалогом отличается от кадра без
/// него; и подсветка реально ездит — после ↓ меняются пиксели ровно в полосе строки 1
/// (`87+32 = 119` плюс сдвиг листа `90`), а полоса строки 0 возвращается к подложке.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_film_list_reaches_the_frame_and_its_highlight_moves() {
    let _audio = crate::test_support::audio_singleton();
    let _registry = lock_registry();
    let Some(base) = shipped_game_dir() else {
        eprintln!("skip: дерево игры не смонтировано");
        return;
    };
    with_movie_mask(255);
    let mut menu = MenuScene::open(
        std::rc::Rc::new(Assets::new(base)),
        "VideoMenu",
        SystemConfig::default(),
    );
    let held = TestCtx::new();
    let mut ctx = held.ctx();

    let with_dialog = menu.render(&mut ctx);
    assert_eq!(
        with_dialog
            .px
            .iter()
            .filter(|pixel| skin_ui::tga::is_source_color_key(**pixel))
            .count(),
        0,
        "ключ прозрачности утёк в кадр"
    );

    // Полоса строки `i` в экранных координатах: `y = 90 + 87 + 32i`, `x` внутри `66..396`+164.
    let stripe = |canvas: &Canvas, row: i32| -> u64 {
        let y = (90 + 87 + 32 * row + 13) as u32;
        (164 + 66..164 + 396).fold(0u64, |acc, x| {
            acc.wrapping_mul(31)
                .wrapping_add(u64::from(canvas.get(x as u32, y)))
        })
    };
    let (row0_before, row1_before) = (stripe(&with_dialog, 0), stripe(&with_dialog, 1));
    let row2_before = stripe(&with_dialog, 2);

    // Тот же кадр без ребёнка — подложка формы одна.
    let parked = menu.video.take();
    let without = menu.render(&mut ctx);
    assert_ne!(
        stripe(&without, 0),
        row0_before,
        "без диалога полоса первой строки другая"
    );
    menu.video = parked;

    assert!(matches!(
        menu.on_event(press(KeyCode::ArrowDown), &mut ctx),
        SceneCmd::Redraw
    ));
    let moved = menu.render(&mut ctx);
    assert_ne!(stripe(&moved, 0), row0_before, "подсветка ушла со строки 0");
    assert_ne!(stripe(&moved, 1), row1_before, "...и встала на строку 1");
    // ...и ровно на эти две строки: сдвиг подсветки — не перерисовка всего списка.
    assert_eq!(
        stripe(&moved, 2),
        row2_before,
        "третья строка не должна меняться от хода подсветки"
    );
    crate::core::config::init_registry(SystemConfig::default());
}
