//! **Шину оповещений гоняет НАСТОЯЩАЯ игра, а не тест.** Устройство шины доказано проверками
//! [`kdgame::logic::observers`] (там мутации); здесь **ни один тест не зовёт
//! `subscribe`/`begin_dispatch`**: каждый грузит настоящую карту, крутит настоящие кадры
//! [`GameScene::tick`] и смотрит, какие оповещения прошли. Путей у порта три, все через шину:
//!
//! | путь | коды | у оригинала |
//! |---|---|---|
//! | реплики пополнения отряда | `0x2E` новичку, `0x2F` остальным | `{ДИЗ 0x528BF0…0x528C65}` |
//! | реплики ухода из отряда | `0x2C` уходящему, `0x2D` остальным | `{ПСК} sub_589E10` |
//! | гибель | `6` → `3` → `5` | `{ДИЗ 0x518BD0…0x518C2A}` |
//!
//! Карта — `h_house`: вступительная сцена вербует и увольняет по-настоящему.

use crate::common::game_dir;
use kdgame::data::Assets;
use kdgame::level::scene::{BusDispatch, BusKind, GameScene};
use kdgame::logic::campaign;
use kdgame::logic::observers::{EntityEvent, ObserverId};
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::spawn::Section;
use kdgame::testkit::run_frames;
use skin_ui::scene::{GpuScene, UiElementState, UiEvent};
use std::rc::Rc;
use winit::keyboard::KeyCode;

/// Ответить «да» окну вербовки — НАЖАТИЕМ КЛАВИШИ тем же скан-кодом, что читает окно. ⛔ Журнал
/// рассылок забирается КАЖДЫЙ кадр и копится здесь: журнал сцены — кольцо на 64 записи, чтение
/// целиком после двух десятков кадров зависело бы от числа рассылок, и проверка краснела бы не по
/// своему предмету.
fn run_frames_answering(scene: &mut GameScene, frames: usize) -> Vec<BusDispatch> {
    let mut log = scene.debug_drain_bus_log();
    for _ in 0..frames {
        run_frames(scene, 1);
        if scene.debug_recruit_question().is_some() {
            let mut ctx = kdgame::testkit::ctx();
            scene.on_event(
                UiEvent::Key {
                    code: KeyCode::KeyY,
                    state: UiElementState::Pressed,
                    repeat: false,
                },
                &mut ctx,
            );
        }
        log.extend(scene.debug_drain_bus_log());
    }
    log
}

/// То же для кадров без ответов на окно: журнал копится покадрово, кольцо ни при чём.
fn run_frames_collecting(scene: &mut GameScene, frames: usize) -> Vec<BusDispatch> {
    let mut log = scene.debug_drain_bus_log();
    for _ in 0..frames {
        run_frames(scene, 1);
        log.extend(scene.debug_drain_bus_log());
    }
    log
}

/// Настоящая карта с уже поставленной кампанией.
fn level_with_campaign(level: &str, source: &str) -> Option<GameScene> {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    kdgame::logic::squad::roster::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "n1.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, level).ok()
}

/// Чистая `h_house` без своей кампании.
fn h_house() -> Option<GameScene> {
    let base = game_dir();
    runtime::reset();
    campaign::reset();
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, "h_house").ok()
}

/// Рассылки одного кода из накопленного журнала: `(отправитель, кому дошло)`.
fn dispatches_of(
    log: &[BusDispatch],
    bus: BusKind,
    code: u16,
) -> Vec<(Option<usize>, Vec<ObserverId>)> {
    log.iter()
        .filter(|entry| entry.bus == bus && entry.code == code)
        .map(|entry| (entry.sender, entry.delivered.clone()))
        .collect()
}

/// **Скриптовый `remove_hero` реплик ухода НЕ шлёт.** `{ДИЗ}` `sub_5287F0` целиком
/// (`0x5287F0..0x528D50`) шлёт только `0x2E`/`0x2F` входящему; `0x2C`/`0x2D` стоят лишь в
/// `sub_589E10` (`0x589FA2`, `0x589FE9`, кнопка «выгнать»), а скриптовый путь `sub_5C71A0` ведёт
/// прямо в `sub_5287F0`. ⛔ КРАСНЕЕТ на реализации, шлющей реплику увольнения из `remove_hero`:
/// Мору при сюжетном уходе говорил «нет, я ещё не закончил». Кнопка проверена в сцене
/// (`the_dismiss_button_broadcasts_voices_but_the_script_verb_does_not`).
#[test]
fn the_script_remove_hero_sends_no_dismiss_or_leave_voices() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger n1_dismiss = context(h_house,0) : remove_hero(player).\n",
    ) else {
        return;
    };
    let log = run_frames_collecting(&mut scene, 20);

    assert!(
        !scene.squad().members.iter().any(|m| m.person == "player"),
        "глагол не довёл увольнение до отряда -- дальше мерили бы не то"
    );
    assert!(
        dispatches_of(&log, BusKind::Entity, EntityEvent::TEAMMATE_DISMISS.raw()).is_empty(),
        "скриптовое увольнение послало 0x2C: оригинал шлёт его только с кнопки"
    );
    assert!(
        dispatches_of(&log, BusKind::Entity, EntityEvent::TEAMMATE_LEAVE.raw()).is_empty(),
        "скриптовое увольнение послало 0x2D: оригинал шлёт его только с кнопки"
    );

    kdgame::logic::squad::roster::reset();
}

/// **Гибель доходит до кампании.** Оповещение `3` шины менеджера (`{ДИЗ 0x518BF9}`) слушает
/// кампания; проверяется следствие — сработал скриптовый `on_dead`, а не порядок записей в журнале
/// шины. Ввод настоящий: `retire_dead_body`.
#[test]
fn a_death_reaches_the_campaign_through_on_dead() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "counter dead_c;\ntrigger t = on_dead(controller) : inc(dead_c).\n",
    ) else {
        return;
    };
    let victim = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "controller")
        .map(|(number, _)| number)
        .expect("на h_house стоят controller");

    scene.debug_kill_body(victim, None);
    run_frames_collecting(&mut scene, 5);

    assert!(scene.try_body(victim).is_none(), "погибший снят с карты");
    assert_eq!(
        runtime::peek(|campaign| campaign.counter("dead_c")).flatten(),
        Some(1),
        "кампания обязана услышать гибель ровно один раз (on_dead)"
    );
}

/// **Кампания узнаёт о смерти РОВНО ОДИН РАЗ**, сколько бы раз путь гибели её ни заметил.
#[test]
fn the_campaign_hears_one_death_per_body_however_many_times_the_port_notices() {
    let Some(mut scene) = h_house() else {
        return;
    };
    // Тело со стратегией, которая записи НЕ отдаёт, — иначе второго замечания не построить.
    let victim = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на h_house стоят люди");
    scene.debug_set_death_strategy(victim, kdgame::logic::death::DeathStrategy::FeralCar);
    scene.debug_drain_bus_log();

    scene.debug_kill_body(victim, None);
    scene.debug_kill_body(victim, None);

    let notices = scene
        .debug_drain_bus_log()
        .into_iter()
        .filter(|entry| entry.bus == BusKind::Manager)
        .count();
    assert_eq!(
        notices, 1,
        "кампании сказали о смерти {notices} раз(а): сторож «ровно один раз» потерян"
    );
}

/// **Шина живёт НА СУЩНОСТИ и подписывают её только людям.** `{ДИЗ 0x515A23: add ecx, 0x1c}` — шина
/// полем сущности, не общей таблицей сцены. Подписчик один — озвучка тела `sub_57FC30`, шестнадцать
/// кодов `{ДИЗ 0x57FC42..0x57FCEA}`; у техники и торговцев стратегии нет. ⛔ КРАСНЕЕТ на общей шине
/// сцены («подписать один раз на всех»): у машин и торговцев коды были бы как у людей.
#[test]
fn every_placed_human_carries_the_sound_strategy_on_its_own_bus() {
    let Some(scene) = h_house() else {
        return;
    };
    let mut people = 0;
    let mut others = 0;
    for (number, placement) in scene.bodies() {
        let codes = scene.debug_entity_bus_codes(number, ObserverId::HUMAN_SOUND_STRATEGY);
        if placement.section == Section::People {
            people += 1;
            assert!(
                !codes.is_empty(),
                "тело #{number} ({}) без подписки озвучки на своей шине",
                placement.sys_name
            );
        } else {
            others += 1;
            assert!(
                codes.is_empty(),
                "не-человек #{number} ({}) подписан на озвучку: подписка не смотрит на вид",
                placement.sys_name
            );
        }
    }
    assert!(
        people > 0 && others > 0,
        "на h_house стоят и люди, и техника"
    );
}

/// **После настоящей рассылки счётчик вложенности возвращается к нулю на КАЖДОЙ живой шине.** `[ДИЗ
/// 0x50F6B5: inc dword ptr [ebx]]` на входе и `[ДИЗ 0x50F6FA: dec dword ptr [ebx]]` на выходе
/// `sub_50F660` — у оригинала в ОДНОЙ функции и разорваться не могут; у порта половины разорваны
/// (рассылка ищет тело по номеру на каждом шаге, выход из цикла оставил бы счётчик взведённым). ⛔
/// КРАСНЕЕТ, если конец рассылки пропущен (мутацией: у выживших остаётся `1`): взведённый навсегда
/// счётчик — уборка занулённых узлов не срабатывает НИКОГДА, отписка «занулить, но не снять». Путь
/// настоящий: вступление гоняет `0x2E`/`0x2F`, гибель добавляет `6` → `3` → `5`.
#[test]
fn no_living_body_is_left_mid_dispatch_after_real_dispatches() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger n1f_depth = context(h_house,0) : add_hero(bartolomiu).\n",
    ) else {
        return;
    };
    let log = run_frames_answering(&mut scene, 20);
    assert!(
        !dispatches_of(&log, BusKind::Entity, EntityEvent::TEAMMATE_NEW.raw()).is_empty(),
        "по шинам живых тел не прошло ни одной рассылки -- тест мерил бы пустоту"
    );

    let victim = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на h_house стоят люди");
    scene.debug_kill_body(victim, None);

    let mut checked = 0;
    for (number, placement) in scene.bodies() {
        let Some(depth) = scene.debug_entity_bus_depth(number) else {
            continue;
        };
        checked += 1;
        assert_eq!(
            depth, 0,
            "тело #{number} ({}) осталось посреди рассылки: счётчик вложенности {depth}",
            placement.sys_name
        );
    }
    assert!(checked > 0, "на h_house не осталось ни одной живой шины");

    kdgame::logic::squad::roster::reset();
}
