//! Аудит ключей `system.cfg` (`docs/options-keys-audit.md`): то, что проверяется без данных игры.

use kdgame::core::config::SystemConfig;

/// Ловушка круга «запуск → выход → запуск»: без ключа окно порта по умолчанию оконное ({ОТСТ}), а запись при выходе
/// (`sub_48F120`) пишет ВСЕ ключи реестра. Если ключа не было, он обязан лечь в файл в том значении, на котором играли
/// (окно), а не в умолчании оригинала `0` (полный экран): иначе второй запуск без единой правки пользователя
/// открывал бы игру на весь экран.
#[test]
fn a_first_run_without_the_windowed_key_stays_windowed_after_the_exit_write() {
    let mut config = SystemConfig::parse("");
    assert!(config.video().windowed, "порт без ключа — в окне");
    config.pin_port_defaults();
    let written = String::from_utf8(config.serialize()).unwrap();
    let again = SystemConfig::parse(&written);
    assert!(
        again.video().windowed,
        "запись при выходе не должна менять окно на полный экран:\n{written}"
    );
}

/// Явный выбор пользователя («полный экран») закрепление умолчаний не трогает.
#[test]
fn an_explicit_fullscreen_choice_survives_the_pin() {
    let mut config = SystemConfig::parse("system.video.windowed \"0\"\r\n");
    config.pin_port_defaults();
    assert!(!config.video().windowed);
}

/// Ключи без читателя (разрешение, драйвер) живут в файле как у оригинала, но на окно не влияют.
#[test]
fn the_legacy_resolution_keys_do_not_move_the_window() {
    let small =
        SystemConfig::parse("system.video.width \"640\"\r\nsystem.video.height \"480\"\r\n");
    let large =
        SystemConfig::parse("system.video.width \"7680\"\r\nsystem.video.height \"4320\"\r\n");
    assert_eq!(small.video(), large.video());
}

/// {ОТСТ решение владельца} Чужие ключи файла (новая игра, `Options`, рукотворная правка) при записи не теряются; снятые с поддержки ключи пропадают.
#[test]
fn an_unknown_key_survives_the_game_exit_write_and_a_retired_one_does_not() {
    let config = SystemConfig::parse(
        "some.unknown.key \"7\"\r\ngame.type \"3\"\r\nsystem.video.bpp \"16\"\r\ngame.player \"Neo\"\r\n",
    );
    let written = String::from_utf8(config.serialize()).unwrap();
    assert!(written.contains("some.unknown.key \"7\"\r\n"), "{written}");
    assert!(
        written.contains("game.type \"3\""),
        "известные ключи на месте"
    );
    assert!(!written.contains("system.video.bpp"), "{written}");
    assert!(!written.contains("game.player"), "{written}");
}

/// Список снятых ключей игры и `Options` один и тот же; ни один из них не зарегистрирован ни там ни там.
#[test]
fn retired_keys_agree_between_game_and_options() {
    assert_eq!(
        kdgame::core::config::RETIRED_KEYS,
        options::catalog::RETIRED_KEYS
    );
    for key in kdgame::core::config::RETIRED_KEYS {
        assert!(
            kdgame::core::config::registered_default(key).is_none(),
            "{key}"
        );
        assert!(options::catalog::find(key).is_none(), "{key}");
    }
}
