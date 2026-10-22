use super::*;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kdrport-options-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app(tag: &str, show_all: bool) -> (OptionsApp, PathBuf) {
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
    assert!(Tab::all(false).contains(&Tab::Group(catalog::Group::Yolo)));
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
        app.bottom_bar(ui, &ctx);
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

/// То же для доремастера и «Власти Закона»: по две папки каждой игры, все узнаются и остаются.
#[test]
fn several_preremaster_and_power_of_law_installs_are_all_kept() {
    let (mut app, dir) = app("several-other-games", false);
    let user = dir.join("user");
    app.use_installs_dir(Some(user.clone()));
    let make_preremaster = |root: &std::path::Path| {
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::create_dir_all(root.join("models")).unwrap();
        std::fs::write(root.join("models").join("h_house.bsp"), b"").unwrap();
        std::fs::create_dir_all(root.join("scripts").join("quests")).unwrap();
        std::fs::write(
            root.join("scripts").join("quests").join("quests_1.txt"),
            b"",
        )
        .unwrap();
    };
    let make_power_of_law = |root: &std::path::Path| {
        std::fs::create_dir_all(root.join("Data")).unwrap();
        std::fs::create_dir_all(root.join("Maps")).unwrap();
        std::fs::write(root.join("Maps").join("pd_5floor.mllev"), b"").unwrap();
        std::fs::create_dir_all(root.join("PoLmis")).unwrap();
    };
    let expected = [
        ("pc_a", GameKind::PreRemaster18),
        ("pc_b", GameKind::PreRemaster18),
        ("vz_a", GameKind::PowerOfLaw),
        ("vz_b", GameKind::PowerOfLaw),
    ];
    for (name, game) in expected {
        let path = dir.join(name);
        if game == GameKind::PowerOfLaw {
            make_power_of_law(&path);
        } else {
            make_preremaster(&path);
        }
        app.change_game_dir(path);
        assert!(app.message.is_none(), "{name}: {:?}", app.message);
    }
    let saved = Installs::load(&user);
    assert_eq!(saved.items().len(), expected.len());
    for (item, (name, game)) in saved.items().iter().zip(expected) {
        assert!(same(&item.path, &dir.join(name)));
        assert_eq!(item.game, game, "{name}");
    }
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
        for tab in Tab::all(true) {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                app.show_all = show_all;
                match tab {
                    Tab::Group(group) => app.group_page(ui, group),
                    Tab::Mods => app.mods_page(ui),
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
        56 - options::catalog::RETIRED_KEYS.len() + 58 + 1,
        "реестр без снятых с поддержки, пятьдесят восемь порт-ключей и один чужой"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Две установки с общей папкой порта: настройки порта одни (окно второй игры видит правку,
/// сделанную в первой), ключи игры у каждой свои; клавиши и флаги запуска — в общей папке.
#[test]
fn port_settings_are_shared_between_installs_and_game_keys_are_not() {
    let base = scratch("shared");
    let user = base.join("user");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(options::port_config::path_in(&user), "").unwrap();
    let open = |game: &str| {
        let root = base.join(game);
        let cfg = root.join("kdrport_config").join("system.cfg");
        OptionsApp::with_paths(root, cfg, Some(user.clone()), false, None, Plan::default())
    };
    let mut kdr = open("kdr");
    assert!(kdr.settings.window_by_screen(), "умолчание — по экрану");
    assert_eq!(kdr.keys_path, user.join("keys.cfg"));
    assert_eq!(kdr.launcher_path, user.join("launcher.cfg"));
    kdr.set_window_size(Some((2560, 1440)));
    kdr.settings.set("game.type", Value::Int(0));
    assert!(kdr.save());

    let pc18 = open("pc18");
    assert_eq!(
        pc18.window_size(),
        Some((2560, 1440)),
        "один размер на все игры"
    );
    assert_eq!(pc18.settings.int("game.type"), 2, "ключ игры — свой");
    let kdr_text = std::fs::read_to_string(&kdr.cfg_path).unwrap();
    assert!(!kdr_text.contains("port."), "{kdr_text}");
    let shared = std::fs::read_to_string(options::port_config::path_in(&user)).unwrap();
    assert!(shared.contains("port.window.width \"2560\""), "{shared}");
    assert!(!shared.contains("game."), "{shared}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Смена установки при несохранённых правках порта: правки едут в окно новой установки (не
/// теряются), а запись кладёт их один раз в общий файл.
#[test]
fn switching_installs_carries_unsaved_port_edits_once() {
    let base = scratch("switch");
    let user = base.join("user");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(options::port_config::path_in(&user), "").unwrap();
    let open = |game: &str| {
        let root = base.join(game);
        let cfg = root.join("kdrport_config").join("system.cfg");
        OptionsApp::with_paths(root, cfg, Some(user.clone()), false, None, Plan::default())
    };
    let mut first = open("kdr");
    first.settings.set(YOLO_KEY, Value::Int(1));
    first.settings.set("game.type", Value::Int(0));
    first.assign("run", "KeyU", false);
    let mut second = open("vz");
    second.adopt_unsaved_port_edits(&first);
    assert!(second.settings.flag(YOLO_KEY));
    assert_eq!(
        second.settings.int("game.type"),
        2,
        "ключ игры не переезжает"
    );
    assert_eq!(second.keymap.keys("run"), ["KeyU"]);
    assert!(second.dirty());
    assert!(second.save());
    let shared = std::fs::read_to_string(options::port_config::path_in(&user)).unwrap();
    assert_eq!(shared.matches("port.yolo.enabled").count(), 1);
    assert!(shared.contains("port.yolo.enabled \"1\""));
    assert!(!second.cfg_path.with_file_name("keys.cfg").exists());
    assert!(user.join("keys.cfg").is_file());
    let _ = std::fs::remove_dir_all(&base);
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
    assert_eq!(size_label(None), "По экрану (рекомендуется)");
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

/// У каждой настройки, которую окно может показать (все вкладки, «Показать все опции»), есть ссылка «?» на раздел справки, и этот раздел есть в `docs/wiki/`.
#[test]
fn every_shown_option_has_a_help_link_to_an_existing_section() {
    let mut checked = 0;
    for tab in Tab::all(true) {
        let Tab::Group(group) = tab else { continue };
        for def in catalog::group_options(group) {
            let url = catalog::help_url(def.key)
                .unwrap_or_else(|| panic!("{}: нет ссылки на справку", def.key));
            let rest = url
                .strip_prefix(options::wiki::WIKI_BASE_URL)
                .unwrap_or_else(|| panic!("{url}: не на справку"));
            let (page, anchor) = rest.split_once('#').expect("ссылка с якорем");
            assert_eq!(anchor, options::wiki::help_anchor(def.key));
            let text = std::fs::read_to_string(wiki_dir().join(page))
                .unwrap_or_else(|e| panic!("{page}: {e}"));
            assert!(
                text.contains(&format!("\n### {}\n", def.key)),
                "{page}: нет раздела {}",
                def.key
            );
            checked += 1;
        }
    }
    assert!(checked > 50, "проверено ключей: {checked}");
}

/// Ссылки окна без ключа: раздел клавиш, флаги запуска, оглавление справки — файлы и заголовки на месте; GitHub и выпуски — адреса проекта.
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
    assert_eq!(
        options::links::GITHUB_URL,
        "https://github.com/petrpopov/kdr"
    );
    assert!(options::links::RELEASES_URL.ends_with("/releases"));
}

#[test]
fn basic_view_hides_advanced_and_legacy_options() {
    let basic: Vec<_> = catalog::group_options(catalog::Group::Video)
        .into_iter()
        .filter(|def| def.level == Level::Basic)
        .map(|def| def.key)
        .collect();
    assert!(basic.contains(&"system.video.gamma"));
    assert!(!basic.contains(&"system.video.reflection"));
    assert!(!Tab::all(false).contains(&Tab::Group(catalog::Group::Legacy)));
    assert!(Tab::all(true).contains(&Tab::Group(catalog::Group::Legacy)));
}
