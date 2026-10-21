//! Консоль сверху (`~`, `console/`): открытие тильдой, ввод только в неё, команды `give`/`get`/`help`, режим разработчика.
use super::*;

/// Набрать строку так, как её присылает окно: `Text` на каждый символ, затем `Enter`.
fn enter_line(scene: &mut GameScene, ctx: &mut SceneCtx, line: &str) {
    for ch in line.chars() {
        scene.on_event(UiEvent::Text(ch.to_string()), ctx);
    }
    scene.on_event(key_event(KeyCode::Enter, true), ctx);
}

fn backpack_things(scene: &GameScene, body: usize) -> Vec<crate::logic::carried::Carried> {
    scene
        .body(body)
        .inventory
        .iter_group(crate::logic::death::Group::Backpack)
        .map(|(_, item)| item.clone())
        .collect()
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_tilde_opens_the_console_and_give_hands_out_sets_and_single_names() {
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    let before = backpack_things(&scene, fighter).len();
    let purse_before = scene.trade.purse.amount();

    assert!(!scene.console_open());
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(scene.console_open(), "тильда открывает консоль");
    // Платформа присылает символ клавиши-тильды текстом следом за нажатием: в строку он не попадает.
    scene.on_event(UiEvent::Text("`".into()), &mut ctx);
    assert_eq!(scene.debug.console.input, "");

    enter_line(
        &mut scene,
        &mut ctx,
        "give notebook money500 amc4 no_such_item_xyz",
    );
    let things = backpack_things(&scene, fighter);
    assert!(
        things.iter().any(
            |item| matches!(item, crate::logic::carried::Carried::Key(name) if name == "notebook")
        ),
        "набор notebook лежит в рюкзаке: {things:?}"
    );
    assert!(
        things.iter().any(|item| item.sys_name() == Some("amc4")),
        "одиночное имя amc4 лежит в рюкзаке: {things:?}"
    );
    assert_eq!(
        scene.trade.purse.amount(),
        purse_before + 500,
        "набор money500 пополняет кошелёк, а не рюкзак"
    );
    assert_eq!(
        things.len(),
        before + 2,
        "мусорное имя ничего не добавило, деньги не в рюкзаке"
    );
    let output = scene.debug.console.lines.join("\n");
    assert!(
        output.contains("> give notebook") && output.contains("no_such_item_xyz"),
        "эхо и диагноз мусорного имени видны в консоли: {output}"
    );
    assert_eq!(
        scene.debug.console.history.last().map(String::as_str),
        Some("give notebook money500 amc4 no_such_item_xyz")
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_open_console_keeps_every_key_away_from_the_game_and_escape_only_closes_it() {
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    scene.debug_set_body_health(fighter, 3);
    let health_before = scene.body(fighter).health;
    let mp_before = scene.body(fighter).current_mp;

    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(scene.console_open());
    // Q (бог), A (здоровье), O (очки), I (инвентарь), J (журнал), F11/`\` (снимок): печатаются, а не исполняются.
    for (code, ch) in [
        (KeyCode::KeyQ, "q"),
        (KeyCode::KeyA, "a"),
        (KeyCode::KeyO, "o"),
        (KeyCode::KeyI, "i"),
        (KeyCode::KeyJ, "j"),
        (KeyCode::Backslash, "\\"),
    ] {
        scene.on_event(key_event(code, true), &mut ctx);
        scene.on_event(UiEvent::Text(ch.into()), &mut ctx);
        scene.on_event(key_event(code, false), &mut ctx);
    }
    assert_eq!(
        scene.debug.console.input, "qaoij\\",
        "символы в строке ввода"
    );
    assert!(scene.debug.god_teams.is_empty(), "Q не взвела бога");
    assert_eq!(scene.body(fighter).health, health_before, "A не дошла");
    assert_eq!(scene.body(fighter).current_mp, mp_before, "O не дошла");
    assert_eq!(
        scene.ui.screens.current().screen_name(),
        None,
        "I и J не открыли экраны"
    );
    assert!(
        scene.debug.scene_dump_requested.is_none(),
        "`\\` не просит снимок"
    );

    // Esc закрывает ТОЛЬКО консоль: внутриигровое меню не открывается.
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert!(!scene.console_open());
    assert!(scene.shell.options.is_none(), "Esc консоли не открыл меню");
    // После закрытия мир слышит клавиши снова.
    scene.on_event(key_event(KeyCode::KeyQ, true), &mut ctx);
    assert!(scene.debug.god_teams.contains(squad::PLAYER_TEAM));
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn typing_every_letter_and_digit_in_the_console_fires_no_game_binding() {
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    scene.debug_set_body_health(fighter, 3);
    let health_before = scene.body(fighter).health;
    let mp_before = scene.body(fighter).current_mp;
    let selected_before = scene.selected_person();
    let floors_before = scene.world.floor_visibility;

    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(scene.console_open());
    let keys: Vec<(KeyCode, char)> = (b'a'..=b'z')
        .map(|c| c as char)
        .chain('0'..='9')
        .map(|ch| {
            let name = if ch.is_ascii_digit() {
                format!("Digit{ch}")
            } else {
                format!("Key{}", ch.to_ascii_uppercase())
            };
            (
                crate::level::scene::key_code(&name).expect("имя клавиши"),
                ch,
            )
        })
        .collect();
    // Каждая клавиша зажата, пока набирается следующая (наложение при быстром наборе): проверяется и удержание, и нажатие.
    for (code, ch) in &keys {
        scene.on_event(key_event(*code, true), &mut ctx);
        scene.on_event(UiEvent::Text(ch.to_string()), &mut ctx);
        assert!(
            !scene.input.pressed.l
                && !scene.input.pressed.tab
                && !scene.input.held_keys.hack
                && !scene.input.held_keys.swap
                && !scene.input.push_held,
            "клавиша {code:?} под консолью защёлкнулась в игру"
        );
    }
    crate::testkit::tick(&mut scene, crate::testkit::DT);
    assert!(!scene.visibility_zones_on(), "L не включила зоны видимости");
    for (code, _) in &keys {
        scene.on_event(key_event(*code, false), &mut ctx);
    }
    assert_eq!(
        scene.debug.console.input, "abcdefghijklmnopqrstuvwxyz0123456789",
        "все символы в строке ввода"
    );
    assert!(scene.debug.god_teams.is_empty(), "Q не взвела бога");
    assert_eq!(scene.body(fighter).health, health_before, "A не дошла");
    assert_eq!(scene.body(fighter).current_mp, mp_before, "O не дошла");
    assert_eq!(
        scene.selected_person(),
        selected_before,
        "цифры не сменили бойца"
    );
    assert_eq!(
        scene.world.floor_visibility, floors_before,
        "крыши не переключились"
    );
    assert_eq!(
        scene.ui.screens.current().screen_name(),
        None,
        "экраны не открылись"
    );
    assert!(scene.shell.options.is_none(), "M не открыла меню");
    assert!(scene.debug.scene_dump_requested.is_none());
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_console_commands_god_life_get_level_and_help_answer() {
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);

    enter_line(&mut scene, &mut ctx, "god on");
    assert!(scene.debug.god_teams.contains(squad::PLAYER_TEAM));
    enter_line(&mut scene, &mut ctx, "god off");
    assert!(!scene.debug.god_teams.contains(squad::PLAYER_TEAM));
    enter_line(&mut scene, &mut ctx, "life");
    assert!(
        scene
            .body(fighter)
            .health
            .is_some_and(|h| h.current >= CHEAT_HP),
        "life поднял здоровье бойца"
    );

    scene.debug.console.lines.clear();
    enter_line(&mut scene, &mut ctx, "level");
    enter_line(&mut scene, &mut ctx, "get port.debug.enabled");
    enter_line(&mut scene, &mut ctx, "get no.such.key");
    enter_line(&mut scene, &mut ctx, "nonsense");
    enter_line(&mut scene, &mut ctx, "help give");
    let output = scene.debug.console.lines.join("\n");
    assert!(output.contains("уровень h_sandbox"), "{output}");
    assert!(output.contains("port.debug.enabled = "), "{output}");
    assert!(output.contains("ключа «no.such.key» нет"), "{output}");
    assert!(
        output.contains("неизвестная команда «nonsense»"),
        "{output}"
    );
    assert!(output.contains("give <набор|предмет>"), "{output}");
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_tilde_does_nothing_outside_developer_mode_and_the_console_closes_itself() {
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);

    // Изоляция: ключ консоли иначе читается из настоящего `system.cfg` машины (у владельца он включён).
    crate::core::dev_mode::set_console_thread_override(Some(false));
    crate::core::dev_mode::set_thread_override(Some(false));
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(
        !scene.console_open(),
        "без режима разработчика тильда молчит"
    );

    crate::core::dev_mode::set_thread_override(Some(true));
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(scene.console_open());
    // Вторая тильда закрывает.
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(!scene.console_open());
    // Режим выключили при открытой консоли: следующее событие её закрывает.
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(scene.console_open());
    crate::core::dev_mode::set_thread_override(Some(false));
    scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
    assert!(!scene.console_open());
    crate::core::dev_mode::set_console_thread_override(None);
    crate::core::dev_mode::set_thread_override(None);
}

/// Консоль открыта ключом `port.console.enabled` без режима разработчика: читерские команды отказывают понятной строкой и ничего не меняют, безопасные работают.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cheat_commands_refuse_without_developer_mode_and_safe_ones_work() {
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let fighter = squad_body(&scene);
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    crate::core::dev_mode::set_thread_override(Some(false));
    crate::core::dev_mode::set_console_thread_override(Some(true));
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(scene.console_open());
    let backpack_before = backpack_things(&scene, fighter).len();

    scene.debug.console.lines.clear();
    for line in [
        "god on",
        "possess on",
        "give notebook",
        "set port.debug.enabled 1",
        "kill 1",
    ] {
        enter_line(&mut scene, &mut ctx, line);
    }
    let output = scene.debug.console.lines.join("\n");
    assert_eq!(
        output.matches("нужен режим разработчика").count(),
        5,
        "{output}"
    );
    assert!(!scene.debug.god_teams.contains(squad::PLAYER_TEAM));
    assert!(!scene.debug.possess_any);
    assert_eq!(backpack_things(&scene, fighter).len(), backpack_before);
    assert!(
        !crate::core::dev_mode::enabled(),
        "режим разработчика не включился через set"
    );

    scene.debug.console.lines.clear();
    enter_line(&mut scene, &mut ctx, "help give");
    enter_line(&mut scene, &mut ctx, "level");
    enter_line(&mut scene, &mut ctx, "get port.debug.enabled");
    let output = scene.debug.console.lines.join("\n");
    assert!(output.contains("give <набор|предмет>"), "{output}");
    assert!(output.contains("уровень h_sandbox"), "{output}");
    assert!(!output.contains("нужен режим разработчика"), "{output}");
    crate::core::dev_mode::set_console_thread_override(None);
    crate::core::dev_mode::set_thread_override(None);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_console_key_opens_the_console_without_developer_mode() {
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);

    // Ни режима разработчика, ни ключа консоли: тильда молчит.
    crate::core::dev_mode::set_thread_override(Some(false));
    crate::core::dev_mode::set_console_thread_override(Some(false));
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(!scene.console_open());

    // port.console.enabled = 1 при выключенном режиме разработчика: консоль открывается и закрывается.
    crate::core::dev_mode::set_console_thread_override(Some(true));
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(
        scene.console_open(),
        "ключ консоли открывает её без отладки"
    );
    assert!(
        !crate::core::dev_mode::enabled(),
        "режим разработчика не включился"
    );
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(!scene.console_open());

    // Ключ сняли при открытой консоли: она закрывается сама.
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(scene.console_open());
    crate::core::dev_mode::set_console_thread_override(Some(false));
    scene.on_event(key_event(KeyCode::KeyN, true), &mut ctx);
    assert!(!scene.console_open());
    crate::core::dev_mode::set_console_thread_override(None);
    crate::core::dev_mode::set_thread_override(None);
}

/// Ссылки вывода консоли: `about` печатает адреса, кадр раскладывает их прямоугольники, наведение подсвечивает, а щелчок (нажать и отпустить на той же ссылке, с дрожью курсора между ними) открывает адрес в браузере.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn console_links_highlight_under_the_cursor_and_a_click_opens_them() {
    crate::core::dev_mode::set_thread_override(Some(true));
    let mut scene = real_level("h_sandbox");
    quiet_after_load();
    let mut ctx = crate::testkit::ctx();
    scene.input.frame_size = (800, 600);
    scene.on_event(key_event(KeyCode::Backquote, true), &mut ctx);
    assert!(scene.console_open());
    enter_line(&mut scene, &mut ctx, "about");
    let _ = crate::core::browser::take_opened();

    scene.input.cursor_screen = Some((799.0, 599.0));
    let plain = scene.interface_overlay(800, 600);
    let links = scene.debug.console.links.borrow().clone();
    let github = links
        .iter()
        .find(|link| link.url == options::links::GITHUB_URL)
        .unwrap_or_else(|| panic!("ссылка на страницу проекта нарисована: {links:?}"))
        .rect;
    assert!(
        links
            .iter()
            .any(|link| link.url == options::links::RELEASES_URL),
        "{links:?}"
    );

    // Наведение меняет кадр: подчёркивание ссылки.
    let inside = ((github[0] + 3) as f32, (github[1] + 3) as f32);
    scene.input.cursor_screen = Some(inside);
    let hovered = scene.interface_overlay(800, 600);
    assert_eq!(
        hovered.quads.len(),
        plain.quads.len() + 1,
        "под курсором у ссылки появляется подчёркивание"
    );

    // Нажали на ссылке, курсор дрогнул в её пределах, отпустили — адрес открыт.
    scene.on_event(mouse_event(true), &mut ctx);
    scene.input.cursor_screen = Some((inside.0 + 1.0, inside.1));
    scene.on_event(mouse_event(false), &mut ctx);
    assert_eq!(
        crate::core::browser::take_opened(),
        [options::links::GITHUB_URL.to_owned()]
    );
    assert!(
        scene.console_open(),
        "щелчок по ссылке консоль не закрывает"
    );

    // Нажали мимо, отпустили на ссылке — не щелчок.
    scene.input.cursor_screen = Some((799.0, 599.0));
    scene.on_event(mouse_event(true), &mut ctx);
    scene.input.cursor_screen = Some(inside);
    scene.on_event(mouse_event(false), &mut ctx);
    assert!(crate::core::browser::take_opened().is_empty());
    crate::core::dev_mode::set_thread_override(None);
}
