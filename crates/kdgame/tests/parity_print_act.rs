//! TD-L05: PrintAct — печать сценарной строки в игровую ленту. Снято с 630110
//! (непустая строка → 56E350; ведущий `$` снимается и остаток разрешается через
//! 6300E0); НЕ запись запуска оригинала. Аудит:
//! docs/audit/2026-09-12-top-down-parity.md §8 TD-L05; KDR-147 волна 3.
//!
//! Контракт: `print(Текст)` кладёт строку в ленту; `print($ключ)` печатает
//! локализованную строку ключа; пустой print не печатает ничего.

use kdgame::level::scene::GameScene;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::Assets;
use std::{path::PathBuf, rc::Rc, time::Duration};

fn level(source: &str) -> GameScene {
    let base = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    runtime::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "probe.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
    GameScene::load(Rc::new(Assets::new(base)), "h_house").expect("реальный h_house")
}

fn talk_and_settle(scene: &mut GameScene, who: &str) {
    let assets = Assets::new(
        std::env::var_os("KDR_GAME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster")),
    );
    runtime::with(&assets, |campaign| {
        campaign.talk(who, &mut |_item| false);
    });
    for _ in 0..10 {
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
}

#[test]
fn print_puts_the_script_line_into_the_feed() {
    // Латиница: исходник кампании читается как CP1251, а литерал этого файла — UTF-8;
    // кодировка — отдельная территория парсера, здесь проверяется путь в ленту.
    let mut scene = level(r#"strigger t = on_talk(bartolomiu) : print("script feed line");"#);
    talk_and_settle(&mut scene, "bartolomiu");
    assert!(
        scene
            .debug_messages()
            .iter()
            .any(|line| line.contains("script feed line")),
        "print(Текст) обязан попасть в игровую ленту (630110 → 56E350): {:?}",
        scene.debug_messages()
    );
}

#[test]
fn print_resolves_a_leading_dollar_through_str_res() {
    let mut scene = level(r#"strigger t = on_talk(bartolomiu) : print("$lgc_death");"#);
    talk_and_settle(&mut scene, "bartolomiu");
    // `$` снят, ключ разрешён: в ленте — локализованная строка, а не «$lgc_death».
    let lines = scene.debug_messages();
    assert!(
        lines
            .iter()
            .any(|line| !line.contains('$') && !line.trim().is_empty()),
        "print($ключ) печатает разрешённую строку (6300E0): {lines:?}"
    );
    assert!(
        lines.iter().all(|line| !line.contains("lgc_death")),
        "сырой ключ в ленту не попадает: {lines:?}"
    );
}
