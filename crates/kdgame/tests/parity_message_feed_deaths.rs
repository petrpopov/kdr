//! TD-L02 (KDR-147, волна 5): смерти и опыт за убийство доходят до игровой ленты.
//! Снято с `sub_50F7F0`/`sub_526770` стокового движка 1.64 (дизассемблер); НЕ запись
//! запуска оригинала. Аудит: docs/audit/2026-09-12-top-down-parity.md §3 TD-L02.
//!
//! Контракт: обработчик смерти `sub_50F7F0` ПЕРВЫМ же шагом печатает `lgc_death`
//! («%s: Смерть.» с именем жертвы из `sub_52B5B0`) через ленту `sub_56E350` — без
//! гейтов ни по убийце, ни по опыту ([ДИЗ 0x50F84F..0x50F8B7]). Раздача опыта
//! `sub_526770` печатает `team_got_exp` («команда получила %i опыта») ДО распределения:
//! гейт величины `[ДИЗ 0x526798: test esi,esi; je 0x52690a]` — при нулевой цене не
//! выполняется ничего, гейт стороны `[ДИЗ 0x5267AD: cmp eax, 4]`, печать
//! `[ДИЗ 0x526807: call 0x56E350]` стоит раньше цикла раздачи. Оба сообщения — на
//! оповещение `3` шины менеджера (та же смерть, что у experience/campaign_hears_a_death),
//! НЕ на каждое удаление тела; лечение `529C10` и урон `5299B0` — другие отправители.
//!
//! Ожидаемые строки собираются из ШИПНУТОГО `str_res.txt` (cp1251) тем же
//! [`kdgame::logic::str_res::format1`], каким их собирает сцена: тест требует
//! локализованную строку, а не ключ.

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::level::scene::GameScene;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::str_res::{format1, StringTable};
use kdgame::shell::Assets;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &std::path::Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Scripts/acts"
    );
    there
}

/// Чистый `h_house`: настоящий уровень, вступительные акты не играют — тот же приём,
/// что у `parity_levelup.rs`.
fn load() -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::install(PolRuntime::from_sources(Vec::new()));
    kdgame::logic::campaign::reset();
    kdgame::logic::squad::roster::reset();
    kdgame::logic::rng::pin_seed(Some(0x1e7e_1e7e));
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, "h_house").ok()
}

/// Шипнутая таблица строк — та же, из которой сцена берёт тексты сообщений.
fn shipped_str_res() -> StringTable {
    let bytes =
        std::fs::read(game_dir().join("Data_unpacked/kdr_scripts/Scripts/Logic/str_res.txt"))
            .expect("str_res.txt в корпусе");
    StringTable::parse("str_res.txt", &bytes).expect("шипнутый str_res читается")
}

/// Первое тело с данным `sys_name`.
fn pick_body(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("на h_house стоит тело {sys_name}"))
}

/// Первое живое тело отряда игрока.
fn pick_player(scene: &GameScene) -> usize {
    use kdgame::logic::turn::{side_of_team, Side};
    scene
        .bodies()
        .find(|(_, placement)| {
            side_of_team(&placement.team) == Some(Side::Player) && placement.experience.is_some()
        })
        .map(|(number, _)| number)
        .expect("на h_house стоит отряд игрока")
}

/// ⭐ **Убийство бойцом игрока доносит до ленты ОБЕ строки, смерть — раньше опыта.**
///
/// `[ДАН]` `people.txt` `controller::experience` = 32, `str_res.txt`: `lgc_death` =
/// «%s: Смерть.», `team_got_exp` = «команда получила %i опыта». Порядок в ленте —
/// порядок `sub_50F7F0`: `lgc_death` в начале обработчика, `team_got_exp` в начале
/// `sub_526770`, раздача после печати.
#[test]
fn a_player_side_kill_feeds_lgc_death_then_team_got_exp() {
    let Some(mut scene) = load() else {
        return;
    };
    let strings = shipped_str_res();
    let killer = pick_player(&scene);
    let victim = pick_body(&scene, "controller");
    let price = scene.body(victim).exp_for_kill;
    assert_ne!(price, 0, "[ДАН] у controller цена за убийство ненулевая");
    let lgc = format1(
        strings.get("lgc_death"),
        &scene.body(victim).display_name.clone(),
    );
    let team = format1(strings.get("team_got_exp"), &price.to_string());

    scene.debug_kill_body(victim, Some(killer));

    let messages = scene.debug_messages();
    let at_lgc = messages
        .iter()
        .position(|line| *line == lgc)
        .unwrap_or_else(|| {
            panic!("в ленте нет локализованной lgc_death ({lgc:?}); лента: {messages:?}")
        });
    let at_team = messages
        .iter()
        .position(|line| *line == team)
        .unwrap_or_else(|| {
            panic!("в ленте нет team_got_exp с числом опыта ({team:?}); лента: {messages:?}")
        });
    assert!(
        at_lgc < at_team,
        "сообщение о смерти стоит раньше сообщения об опыте; лента: {messages:?}"
    );
}

/// ⛔ **Смерть без опыта: `lgc_death` есть, `team_got_exp` НЕТ.**
///
/// `lgc_death` печатается на смерть как таковую; цена жертвы в гейте печати опыта
/// проверяется ДО всего тела `sub_526770` (`[ДИЗ 0x526798]`), поэтому нулевая цена
/// — ни строки, ни раздачи. «Опыт 0 у жертвы» выставляется в живом снимке тела тем
/// же публичным швом, каким тесты правят состояние (`try_body_mut`).
#[test]
fn a_zero_price_death_feeds_lgc_death_but_never_team_got_exp() {
    let Some(mut scene) = load() else {
        return;
    };
    let strings = shipped_str_res();
    let killer = pick_player(&scene);
    let victim = pick_body(&scene, "teen");
    scene
        .try_body_mut(victim)
        .expect("teen в реестре")
        .exp_for_kill = 0;
    let lgc = format1(
        strings.get("lgc_death"),
        &scene.body(victim).display_name.clone(),
    );
    let zero = format1(strings.get("team_got_exp"), "0");

    scene.debug_kill_body(victim, Some(killer));

    let messages = scene.debug_messages();
    assert!(
        messages.iter().any(|line| *line == lgc),
        "lgc_death печатается на любую смерть; лента: {messages:?}"
    );
    assert!(
        !messages.iter().any(|line| *line == zero),
        "нулевая цена не печатает team_got_exp ([ДИЗ 0x526798]); лента: {messages:?}"
    );
}

/// ⛔ **Смерть без убийцы: `lgc_death` есть, `team_got_exp` НЕТ.**
///
/// Вызов `sub_526770` стоит за `v32 != 0 && sub_516670(v32) == 4`
/// (`[ДИЗ 0x50F92B..0x50F92F]`): без убийцы опыта и его строки в ленте нет, хотя
/// цена жертвы ненулевая — та же развилка, что у раздачи.
#[test]
fn a_killerless_death_feeds_lgc_death_but_never_team_got_exp() {
    let Some(mut scene) = load() else {
        return;
    };
    let strings = shipped_str_res();
    let victim = pick_body(&scene, "controller");
    let price = scene.body(victim).exp_for_kill;
    assert_ne!(price, 0, "предусловие: цена жертвы ненулевая");
    let lgc = format1(
        strings.get("lgc_death"),
        &scene.body(victim).display_name.clone(),
    );
    let team = format1(strings.get("team_got_exp"), &price.to_string());

    scene.debug_kill_body(victim, None);

    let messages = scene.debug_messages();
    assert!(
        messages.iter().any(|line| *line == lgc),
        "lgc_death печатается на любую смерть; лента: {messages:?}"
    );
    assert!(
        !messages.iter().any(|line| *line == team),
        "смерть без убийцы не печатает team_got_exp ([ДИЗ 0x50F92B]); лента: {messages:?}"
    );
}
