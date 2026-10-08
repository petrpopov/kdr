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

/// Запись при выходе идёт по списку зарегистрированных ключей, как `std::map` оригинала с 56 умолчаниями: ключ, которого игра не знает, при выходе не сохраняется (`kdr-options` свои чужие ключи сохраняет сам). Тест фиксирует это поведение, чтобы ключ, добавленный только в Options, не остался незамеченным.
#[test]
fn an_unknown_key_does_not_survive_the_game_exit_write() {
    let config = SystemConfig::parse("some.unknown.key \"7\"\r\ngame.type \"3\"\r\n");
    let written = String::from_utf8(config.serialize()).unwrap();
    assert!(!written.contains("some.unknown.key"));
    assert!(
        written.contains("game.type \"3\""),
        "известные ключи на месте"
    );
}
