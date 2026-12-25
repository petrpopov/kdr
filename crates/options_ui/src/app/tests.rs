use super::*;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kdrport-options-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn app(tag: &str, show_all: bool) -> (OptionsApp, PathBuf) {
    let dir = scratch(tag);
    let cfg = dir.join("kdrport_config").join("system.cfg");
    (
        OptionsApp::with_config_path(dir.clone(), cfg, show_all, None, Plan::default()),
        dir,
    )
}

/// Вкладка YOLO есть всегда, выключатель по умолчанию погашен.
#[test]
fn yolo_tab_exists_and_the_switch_defaults_off() {
    assert!(Tab::all().contains(&Tab::Group(catalog::Group::Yolo)));
    let (mut app, dir) = app("yolo", false);
    assert_eq!(app.settings.int(YOLO_KEY), 0);
    assert!(app.settings.is_default(YOLO_KEY));
    app.settings.set(YOLO_KEY, Value::Int(1));
    assert!(!app.settings.is_default(YOLO_KEY));
    let _ = std::fs::remove_dir_all(dir);
}

fn make_game(dir: &std::path::Path) {
    std::fs::create_dir_all(dir.join("Data")).unwrap();
    std::fs::create_dir_all(dir.join("Maps")).unwrap();
    std::fs::write(dir.join("Maps").join("h_house.mllev"), b"").unwrap();
}

/// Выбор установки: негодная папка отклоняется с причиной и в список не попадает; годная
/// добавляется последней выбранной, пишется в файл списка и отдаётся окну-хозяину один раз;
/// выбор уже открытой папки пересборки не просит.
#[test]
fn choosing_an_install_validates_remembers_and_hands_over_once() {
    let (mut app, dir) = app("change-dir", false);
    let user = dir.join("user");
    app.use_installs_dir(Some(user.clone()));
    let bad = dir.join("not-a-game");
    std::fs::create_dir_all(&bad).unwrap();
    app.change_game_dir(bad);
    assert!(app.installs.is_empty());
    assert!(app.take_new_root().is_none());
    let (text, is_error) = app.message.clone().unwrap();
    assert!(is_error && text.contains("данных игры"), "{text}");

    let good = dir.join("game");
    make_game(&good);
    app.message = None;
    app.change_game_dir(good.clone());
    assert!(app.message.is_none());
    assert_eq!(app.take_new_root(), Some(good.clone()));
    assert!(app.take_new_root().is_none());
    let saved = options::installs::Installs::load(&user);
    assert_eq!(saved.last().unwrap().path, good);
    assert_eq!(saved.last().unwrap().game, GameKind::KdrRemaster);

    // Открытая сейчас папка: запоминается, но пересобирать нечего.
    make_game(&dir);
    app.change_game_dir(dir.clone());
    assert!(app.take_new_root().is_none());
    assert_eq!(options::installs::Installs::load(&user).items().len(), 2);
    let _ = std::fs::remove_dir_all(dir);
}

/// Распаковка установщика: готовый каталог добавляется в список и отдаётся окну-хозяину, как
/// «Добавить каталог игры…»; ошибка — красной строкой, список не трогается.
#[test]
fn a_finished_unpack_adds_the_install_like_add_folder() {
    use gamepick::unpacking::Outcome;
    let (mut app, dir) = app("unpack-done", false);
    let user = dir.join("user");
    app.use_installs_dir(Some(user.clone()));
    app.finish_unpack(Outcome::Failed("Не распаковано: битый файл".into()));
    assert!(app.message.clone().unwrap().1);
    assert!(app.installs.is_empty());

    let game = dir.join("unpacked");
    make_game(&game);
    app.finish_unpack(Outcome::Done {
        dest: game.clone(),
        report: "Распаковано: 1 файлов".into(),
    });
    assert_eq!(
        app.message.clone().unwrap(),
        ("Распаковано: 1 файлов".to_owned(), false)
    );
    assert_eq!(app.take_new_root(), Some(game.clone()));
    assert_eq!(
        options::installs::Installs::load(&user)
            .last()
            .unwrap()
            .path,
        game
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// Список установок: открытый каталог виден, даже если его нет в списке; недоступная установка
/// остаётся; «Убрать из списка» трогает только список.
#[test]
fn the_install_list_shows_the_open_root_and_forgets_only_the_entry() {
    let (mut app, dir) = app("installs", false);
    let user = dir.join("user");
    let other = dir.join("other");
    make_game(&other);
    let gone = dir.join("unplugged");
    let mut list = Installs::default();
    list.add(&other, GameKind::PowerOfLaw);
    list.select(&gone, GameKind::KdrRemaster);
    list.save(&user).unwrap();
    app.use_installs_dir(Some(user.clone()));
    let rows = app.install_rows();
    assert_eq!(rows.len(), 3, "открытый каталог + две сохранённые");
    assert!(same(&rows[0].0.path, &dir));
    assert!(
        rows[1].1 && !rows[2].1,
        "вторая на месте, третья недоступна"
    );

    // Низ окна и вкладка «Запуск» рисуются со списком.
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let ctx = ui.ctx().clone();
        app.bottom_bar(ui, &ctx, &eframe::Frame::_new_kittest());
        app.launch_page(ui);
    });
    output.textures_delta.clear();

    app.forget_install(&gone);
    assert!(other.join("Maps").join("h_house.mllev").is_file());
    let saved = Installs::load(&user);
    assert_eq!(saved.items().len(), 1);
    assert!(saved.last().is_none());
    assert_eq!(app.install_rows().len(), 2);
    let _ = std::fs::remove_dir_all(dir);
}

/// Несколько установок одной игры (разные версии ремастера в разных папках): каждая добавляется
/// через «Добавить каталог игры…», узнаётся как ремастер и остаётся в списке отдельной строкой.
#[test]
fn several_remaster_installs_are_all_recognised_and_kept() {
    let (mut app, dir) = app("several-remasters", false);
    let user = dir.join("user");
    app.use_installs_dir(Some(user.clone()));
    let versions: Vec<PathBuf> = ["remaster_a", "remaster_b", "remaster_c"]
        .iter()
        .map(|name| dir.join(name))
        .collect();
    for path in &versions {
        make_game(path);
        app.change_game_dir(path.clone());
        assert!(app.message.is_none(), "{:?}", app.message);
    }
    let saved = Installs::load(&user);
    assert_eq!(saved.items().len(), versions.len());
    for (item, path) in saved.items().iter().zip(&versions) {
        assert!(same(&item.path, path));
        assert_eq!(item.game, GameKind::KdrRemaster);
    }
    assert!(same(&saved.last().unwrap().path, &versions[2]));
    let rows = app.install_rows();
    assert_eq!(
        rows.len(),
        versions.len() + 1,
        "открытый каталог + три ремастера"
    );
    let _ = std::fs::remove_dir_all(dir);
}

fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
    options::installs::same_path(a, b)
}

/// Каждая вкладка рисуется без паники — и с основными опциями, и со всеми.
#[test]
fn every_tab_renders_with_and_without_all_options() {
    for show_all in [false, true] {
        let (mut app, dir) = app(&format!("render{show_all}"), show_all);
        let ctx = egui::Context::default();
        for tab in Tab::all() {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                app.show_all = show_all;
                match tab {
                    Tab::Group(group) => app.group_page(ui, group),
                    Tab::Mods => app.mods_page(ui),
                    Tab::Hd => app.hd_page(ui),
                    Tab::Saves => app.saves.show(ui),
                    Tab::Launch => app.launch_page(ui),
                }
            });
            output.textures_delta.clear();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// «Применить» пишет файл игры (все ключи реестра без снятых с поддержки и порт-ключи), чужие ключи не теряются, ОК-цикл читается обратно.
#[test]
fn save_writes_the_games_file_and_keeps_foreign_keys() {
    let (mut app, dir) = app("save", false);
    std::fs::create_dir_all(app.cfg_path.parent().unwrap()).unwrap();
    std::fs::write(&app.cfg_path, "future.key \"keep\"\r\ngame.type \"0\"\r\n").unwrap();
    app.settings = Settings::load(&app.cfg_path);
    app.saved = app.settings.clone();
    assert!(!app.dirty());
    app.settings.set("game.type", Value::Int(3));
    assert!(app.dirty());
    assert!(app.save());
    assert!(!app.dirty());
    let text = std::fs::read_to_string(&app.cfg_path).unwrap();
    assert!(text.contains("game.type \"3\"\r\n"));
    assert!(text.contains("future.key \"keep\"\r\n"));
    assert_eq!(
        text.lines().count(),
        options::catalog::OPTIONS.len() + 1,
        "все ключи каталога и один чужой"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn separate_profiles_keep_window_keys_launch_flags_and_unsaved_edits_local() {
    let base = scratch("profiles");
    let user = base.join("user");
    let open = |game: &str| {
        let root = base.join(game);
        make_game(&root);
        let cfg = root.join("kdrport_config/system.cfg");
        let profile = options::port_config::prepare_in(&user, &root).unwrap();
        let mut app =
            OptionsApp::with_paths(root, cfg, Some(profile), false, None, Plan::default());
        app.use_installs_dir(Some(user.clone()));
        app
    };
    let mut first = open("1.8");
    first.set_window_size(Some((2560, 1440)));
    first.settings.set(YOLO_KEY, Value::Int(1));
    first.settings.set("game.type", Value::Int(0));
    first.assign("run", "KeyU", false);
    first.prefs.set("nointro", true);
    let other = base.join("remaster");
    make_game(&other);
    first.change_game_dir(other.clone());
    assert_eq!(first.switch_request, Some(other));
    assert!(first.take_new_root().is_none());
    assert!(first.installs.is_empty());
    assert!(first.save());
    let mut second = open("remaster");
    assert_eq!(second.window_size(), None);
    assert!(!second.settings.flag(YOLO_KEY));
    assert_eq!(second.settings.int("game.type"), 2);
    assert_eq!(second.keymap.keys("run"), ["KeyR"]);
    assert!(!second.prefs.is_on("nointro"));
    assert!(!second.dirty());
    second.set_window_size(Some((1280, 720)));
    assert!(second.save());
    let first = open("1.8");
    assert!(first.settings.flag(YOLO_KEY));
    assert_eq!(first.window_size(), Some((2560, 1440)));
    assert_eq!(first.keymap.keys("run"), ["KeyU"]);
    assert!(first.prefs.is_on("nointro"));
    assert_ne!(first.port_path, second.port_path);
    assert!(!user.join("port.cfg").exists());
    assert!(!std::fs::read_to_string(first.cfg_path)
        .unwrap()
        .contains("port."));
}

/// «По экрану» в списке размеров: выбор числа и возврат к умолчанию; страница рисуется в обоих видах.
#[test]
fn the_size_list_offers_by_screen_as_the_default() {
    let (mut app, dir) = app("by-screen", true);
    assert_eq!(app.window_size(), None);
    assert!(app.settings.is_default(WIDTH_KEY) && app.settings.is_default(HEIGHT_KEY));
    let ctx = egui::Context::default();
    for size in [None, Some((1920, 1080))] {
        app.set_window_size(size);
        assert_eq!(app.window_size(), size);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.group_page(ui, catalog::Group::Video);
        });
        output.textures_delta.clear();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Переназначение клавиши пишется в `keys.cfg` и читается обратно; без изменений файла раскладки не появляется.
#[test]
fn rebinding_a_key_is_saved_to_keys_cfg_only_when_changed() {
    let (mut app, dir) = app("keys", false);
    let keys_file = app.keys_path.clone();
    assert!(app.save());
    assert!(!keys_file.exists(), "умолчания не создают файл раскладки");

    app.assign("run", "KeyU", false);
    app.assign("end_turn", "F2", true);
    assert!(app.dirty());
    assert!(app.save());
    assert!(!app.dirty());
    let text = std::fs::read_to_string(&keys_file).unwrap();
    assert_eq!(
        text,
        "port.key.end_turn \"Enter NumpadEnter F2\"\r\nport.key.run \"KeyU\"\r\n"
    );
    let again = Keymap::load(&keys_file);
    assert_eq!(again.keys("run"), ["KeyU"]);

    app.keymap.reset("run");
    app.keymap.reset("end_turn");
    assert!(app.dirty(), "возврат к умолчанию тоже изменение");
    assert!(app.save());
    assert_eq!(std::fs::read_to_string(&keys_file).unwrap(), "");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Страница «Управление» с клавишами рисуется и с захватом, и со спором двух действий.
#[test]
fn the_controls_page_renders_with_a_conflict_and_a_pending_capture() {
    let (mut app, dir) = app("keys-render", true);
    app.assign("run", "KeyS", false);
    assert_eq!(app.keymap.conflicts().len(), 1);
    app.capturing = Some(("crouch", false));
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.group_page(ui, catalog::Group::Input);
    });
    output.textures_delta.clear();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Каждая подвкладка «Управления» рисуется; открытая подвкладка, которой нет в обычном виде, заменяется первой.
#[test]
fn every_keys_subtab_renders() {
    let (mut app, dir) = app("keys-tabs", true);
    let ctx = egui::Context::default();
    for section in keys_page::key_tabs(true) {
        app.keys_tab = section;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.group_page(ui, catalog::Group::Input);
        });
        output.textures_delta.clear();
    }
    app.show_all = false;
    app.keys_tab = options::keymap::Section::Console;
    let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
        app.group_page(ui, catalog::Group::Input);
    });
    assert!(keys_page::key_tabs(false).contains(&app.keys_tab));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Каталог справки в репозитории (`docs/wiki/`).
fn wiki_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/wiki")
}

/// Ссылки окна без ключа: раздел клавиш, флаги запуска, оглавление справки — файлы и заголовки на месте.
#[test]
fn the_fixed_links_point_to_existing_pages() {
    let keys = keys_page::keys_help_url();
    let (page, anchor) = keys
        .strip_prefix(options::wiki::WIKI_BASE_URL)
        .and_then(|rest| rest.split_once('#'))
        .expect("ссылка на раздел клавиш");
    let text = std::fs::read_to_string(wiki_dir().join(page)).unwrap();
    assert!(text.contains("\n## Клавиши\n") && anchor == "клавиши");
    for page in ["launch-flags.md", "README.md"] {
        let url = wiki_page_url(page);
        assert!(url.ends_with(page));
        assert!(wiki_dir().join(page).is_file(), "{page}");
    }
}

#[test]
fn basic_view_shows_real_options_and_hides_legacy() {
    let basic: Vec<_> = catalog::group_options(catalog::Group::Video)
        .into_iter()
        .filter(|def| def.level == Level::Basic)
        .map(|def| def.key)
        .collect();
    assert!(basic.contains(&"system.video.gamma"));
    assert!(basic.contains(&"system.video.reflection"));
    assert!(!Tab::all().contains(&Tab::Group(catalog::Group::Legacy)));
}

/// `port.hd_art`: без HD-файлов недоступна, после установки включается и сохраняется, после
/// удаления выключается; статус показывает версию и число файлов.
#[test]
fn hd_art_follows_the_installed_pack() {
    let (mut app, dir) = app("hd-art", false);
    std::fs::create_dir_all(app.cfg_path.parent().unwrap()).unwrap();
    app.hd.set_game(GameKind::KdrRemaster);
    assert!(!app.hd.has_layer());
    assert!(app.hd.status_line().starts_with("Не установлено"));

    // Пак «поставлен»: файлы и метка версии в <игра>/kdrport_hd/kdr.
    let pack = dir.join(options::paths::HD_SUBDIR).join("kdr");
    std::fs::create_dir_all(pack.join("Pictures")).unwrap();
    std::fs::write(pack.join("Pictures/a.tga"), b"hd").unwrap();
    std::fs::write(pack.join(options::paths::HD_VERSION_FILE), "2026.11\n").unwrap();
    app.settings.set(hd_page::HD_ART_KEY, Value::Int(0));
    app.finish_hd(crate::hd::job::Outcome::Installed {
        version: "2026.11".to_owned(),
        files: 1,
        root: dir.join(options::paths::HD_SUBDIR),
    });
    assert!(app.hd.has_layer());
    assert!(app.settings.flag(hd_page::HD_ART_KEY));
    assert!(!app.dirty(), "включение сохранено сразу");
    assert_eq!(
        app.hd.status_line(),
        "Установлено, версия 2026.11 (1 файлов, в папке игры)"
    );

    app.remove_hd();
    assert!(!app.hd.has_layer());
    assert!(!pack.exists());
    assert!(!app.settings.flag(hd_page::HD_ART_KEY));
    assert!(!app.dirty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn cannot_handoff_the_window_until_unpack_is_collected() {
    let (mut app, root) = app("unpack-switch", false);
    app.use_installs_dir(Some(root.join("user")));
    let next = root.join("other");
    make_game(&next);
    app.unpack_job = Some(gamepick::unpacking::UnpackJob::start(
        root.join("missing.zip"),
        root.join("out"),
        egui::Context::default(),
    ));
    app.change_game_dir(next.clone());
    assert!(app.take_new_root().is_none());
    assert!(app.installs.is_empty());
    app.unpack_job = None;
    app.change_game_dir(next.clone());
    assert_eq!(app.take_new_root(), Some(next));
}

fn render_frame(
    app: &mut OptionsApp,
    ctx: &egui::Context,
    size: egui::Vec2,
    time: f64,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        time: Some(time),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest());
    });
    output.textures_delta.clear();
    output
}

fn press(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn keyboard_search_jumps_to_action_subtab_without_changing_settings() {
    let (mut app, _) = app("find-by-key", false);
    let ctx = egui::Context::default();
    setup_style(&ctx);
    let size = egui::vec2(820.0, 620.0);
    for (i, events) in [
        vec![],
        vec![press(egui::Key::F, egui::Modifiers::COMMAND)],
        vec![egui::Event::Text("port.key.quick_save".into())],
        vec![press(egui::Key::Enter, egui::Modifiers::NONE)],
        vec![],
    ]
    .into_iter()
    .enumerate()
    {
        let _ = render_frame(&mut app, &ctx, size, i as f64 * 0.1, events);
    }
    assert_eq!(app.tab, Tab::Group(catalog::Group::Input));
    assert_eq!(app.keys_tab, options::keymap::Section::Screens);
    assert!(!app.dirty());
}

fn visible_text(frame: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    frame.shapes.iter().find_map(|s| {
        let egui::Shape::Text(text) = &s.shape else {
            return None;
        };
        let rect = text.visual_bounding_rect();
        (text.galley.text().starts_with(label) && s.clip_rect.contains_rect(rect)).then_some(rect)
    })
}

#[test]
fn mouse_search_reveals_a_distant_disabled_setting_without_enabling_it() {
    let (mut app, _) = app("find-by-mouse", false);
    let ctx = egui::Context::default();
    setup_style(&ctx);
    let mut time = 0.0;
    let mut frame = |events| {
        time += 0.05;
        render_frame(&mut app, &ctx, egui::vec2(760.0, 560.0), time, events)
    };
    frame(vec![]);
    frame(vec![press(egui::Key::F, egui::Modifiers::COMMAND)]);
    frame(vec![egui::Event::Text(
        "port.yolo.script_doors_no_wait".into(),
    )]);
    let popup = frame(vec![]);
    let label = "Не ждать открытия двери";
    let pos = visible_text(&popup, label)
        .expect("вариант в списке")
        .center();
    for pressed in [true, false] {
        frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }
    for _ in 0..15 {
        frame(vec![]);
    }
    assert!(
        visible_text(&frame(vec![]), label).is_some(),
        "строка прокручена в видимую область"
    );
    assert_eq!(app.tab, Tab::Group(catalog::Group::Yolo));
    assert!(!app.settings.flag(YOLO_KEY));
    assert!(!app.dirty());
}

#[test]
fn narrow_and_default_windows_keep_slider_values_and_actions_visible() {
    for size in [
        egui::vec2(640.0, 432.0),
        egui::vec2(760.0, 560.0),
        egui::vec2(980.0, 700.0),
        crate::window_state::DEFAULT_INNER_SIZE,
    ] {
        let (mut app, _) = app("slider-layout", false);
        app.tab = Tab::Group(catalog::Group::Sound);
        app.settings.set("game.sound.musicvol", Value::Int(100));
        let ctx = egui::Context::default();
        setup_style(&ctx);
        for i in 0..3 {
            let _ = render_frame(&mut app, &ctx, size, i as f64 * 0.1, vec![]);
        }
        let out = render_frame(&mut app, &ctx, size, 0.3, vec![]);
        for text in [
            "Громкость музыки",
            "100",
            "Запуск",
            "Применить",
            "Отмена",
            "Добавить",
            "Распаковать",
        ] {
            assert!(visible_text(&out, text).is_some(), "{text} at {size:?}");
        }
    }
}
