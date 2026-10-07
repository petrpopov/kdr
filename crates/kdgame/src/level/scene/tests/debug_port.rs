//! Тесты сцены: команды отладочного порта (`-debugport`) отвечают по живому состоянию уровня.

use super::*;

/// Каждая команда на чтение отвечает непустым текстом на настоящем уровне и не падает; неизвестная — подсказкой.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_read_command_answers_on_a_real_level() {
    install_triggerless_campaign();
    let mut scene = real_h_house();
    let (number, placement) = scene.bodies().next().expect("на h_house есть тела");
    let name = placement.sys_name.clone();
    for command in [
        "help", "state", "ring", "ai", "bodies", "squad", "walks", "campaign",
    ] {
        let answer = scene.debug_port_command(command);
        assert!(!answer.trim().is_empty(), "{command}: пустой ответ");
    }
    let body = scene.debug_port_command(&format!("body {number}"));
    assert!(
        body.contains(&name),
        "body {number} обязан назвать {name}:\n{body}"
    );
    assert!(scene.debug_port_command("body 99999").contains("нет"));
    assert!(scene.debug_port_command("frobnicate").contains("help"));
    assert!(scene.debug_port_command("ring").contains("h_house"));
}
