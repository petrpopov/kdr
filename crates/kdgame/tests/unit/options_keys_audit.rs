//! Аудит ключей `system.cfg` (`docs/archive/audit/options-keys-audit.md`): то, что проверяется без данных игры.

use kdgame::core::config::SystemConfig;

/// Круг «запуск → выход → запуск» режим окна не меняет: у порта режим — зарегистрированный ключ с умолчанием «окно», запись при выходе кладёт именно его, а не умолчание оригинала (полный экран).
#[test]
fn a_first_run_stays_windowed_after_the_exit_write() {
    let config = SystemConfig::parse("");
    assert!(config.video().windowed, "порт без ключа — в окне");
    let written = String::from_utf8(config.serialize()).unwrap();
    let again = SystemConfig::parse(&written);
    assert!(
        again.video().windowed,
        "запись при выходе не должна менять окно на полный экран:\n{written}"
    );
}

/// Явный выбор пользователя («полный экран») запись при выходе сохраняет.
#[test]
fn an_explicit_fullscreen_choice_survives_the_exit_write() {
    let config = SystemConfig::parse("port.window.mode \"1\"\r\n");
    let again = SystemConfig::parse(&String::from_utf8(config.serialize()).unwrap());
    assert!(!again.video().windowed);
}

/// Ключи разрешения оригинала (`system.video.width`/`height`, 1024×768) сняты: окно от них не зависит, в файл они не пишутся.
#[test]
fn the_legacy_resolution_keys_do_not_move_the_window_and_are_not_written() {
    let small =
        SystemConfig::parse("system.video.width \"640\"\r\nsystem.video.height \"480\"\r\n");
    let large =
        SystemConfig::parse("system.video.width \"7680\"\r\nsystem.video.height \"4320\"\r\n");
    assert_eq!(small.window(), large.window());
    let written = String::from_utf8(large.serialize()).unwrap();
    assert!(!written.contains("system.video.width"), "{written}");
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
