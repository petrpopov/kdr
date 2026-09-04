//! ⭐ **Задача `N1`: шину оповещений гоняет НАСТОЯЩАЯ игра, а не тест.**
//!
//! `docs/REGLAMENT.md` §6, дефект №1 — «написано, доказано, не вызывается». Устройство самой шины
//! доказано проверками модуля [`kdgame::logic::observers`] (там же и мутации, на которых они
//! краснеют); здесь **ни один тест не зовёт ни `subscribe`, ни `begin_dispatch`**: каждый грузит
//! настоящую карту, крутит настоящие кадры [`GameScene::tick`] и смотрит, какие оповещения
//! прошли по шинам.
//!
//! Путей у порта два, и оба существовали ДО задачи — она их перевела на шину:
//!
//! | путь | коды | у оригинала |
//! |---|---|---|
//! | реплики пополнения отряда | `0x2E` новичку, `0x2F` остальным | `[ДИЗ 0x528BF0…0x528C65]` |
//! | реплики ухода из отряда | `0x2C` уходящему, `0x2D` остальным | `[ПСК] sub_589E10` |
//! | гибель | `6` → `3` → `5` | `[ДИЗ 0x518BD0…0x518C2A]` |
//!
//! Карта — `h_house`: её вступительная сцена вербует и увольняет по-настоящему.

use kdgame::level::scene::{BusDispatch, BusKind, GameScene};
use kdgame::logic::campaign;
use kdgame::logic::observers::{EntityEvent, EventArg, ManagerEvent, ObserverId};
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::registry::{ANY_KIND, ANY_PLACE, ANY_TEAM};
use kdgame::logic::spawn::Section;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Scripts/acts"
    );
    there
}

/// Настоящие кадры уровня: тот же вызов, что делает оконный цикл.
fn run_frames(scene: &mut GameScene, frames: usize) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
}

/// Ответить «да» окну вербовки — НАЖАТИЕМ КЛАВИШИ, тем же скан-кодом, что читает окно.
///
/// ⛔ Журнал рассылок забирается КАЖДЫЙ кадр и копится здесь. Журнал сцены — кольцо на 64 записи;
/// читать его целиком после двух десятков кадров значило бы поставить проверку в зависимость от
/// того, сколько всего рассылок прошло за эти кадры, — любая будущая рассылка в тике вытеснила бы
/// искомую, и проверка покраснела бы не по своему предмету.
fn run_frames_answering(scene: &mut GameScene, frames: usize) -> Vec<BusDispatch> {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut log = scene.debug_drain_bus_log();
    for _ in 0..frames {
        run_frames(scene, 1);
        if scene.debug_recruit_question().is_some() {
            let mut ctx = SceneCtx {
                sound: &sound,
                text: &text,
                present: None,
            };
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
    if !corpus_available(&base) {
        return None;
    }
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
    if !corpus_available(&base) {
        return None;
    }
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

/// ⭐ **Реплика пополнения — это КОД события на шине СВОЕГО тела, а не вызов проигрывателя.**
///
/// `[ДИЗ 0x528BF0: push 0x2e; 0x528BF4: call 0x518ba0]` новичку и `[ДИЗ 0x528C5E: push 0x2f;
/// 0x528C60: call 0x518ba0]` каждому остальному. `sub_5287F0` про звук не знает вовсе: код в
/// реплику переводит наблюдатель `HumanSoundStrategy` (`sub_583800`, слот 1 таблицы `0x694A38`),
/// и подписан он на шину СВОЕГО тела.
///
/// ⛔ **КРАСНЕЕТ на прежней реализации порта**: до `N1` `broadcast_teammate_voices` звала
/// `play_teammate_voice` напрямую, то есть держала у себя чужую развилку, и по шинам не проходило
/// НИЧЕГО — журнал рассылок остался бы пуст.
///
/// Ввод настоящий: кампания, кадры и ответ клавишей на окно вербовки.
#[test]
fn the_recruit_phrase_travels_as_an_event_code_on_each_bodys_own_bus() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger n1_recruit = context(h_house,0) : add_hero(bartolomiu).\n",
    ) else {
        return;
    };
    let before: Vec<usize> = scene.player_squad_people().map(|(n, _)| n).collect();
    assert!(
        !before.is_empty(),
        "на h_house за игрока никого не стоит -- тест мерил бы пустоту"
    );

    let log = run_frames_answering(&mut scene, 20);

    let recruit = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "bartolomiu")
        .map(|(number, _)| number)
        .expect("`bartolomiu` стоит на h_house при фазе 0");
    assert!(
        scene.player_squad_people().any(|(n, _)| n == recruit),
        "вербовка не довела тело до отряда -- дальше мерили бы не то"
    );

    // «Я в деле» — ОДНА рассылка, по шине самого новичка, и дошла она до его озвучки.
    let come = dispatches_of(&log, BusKind::Entity, EntityEvent::TEAMMATE_COME.raw());
    assert_eq!(
        come,
        vec![(Some(recruit), vec![ObserverId::HUMAN_SOUND_STRATEGY])],
        "код 0x2E ушёл не по шине новичка либо не дошёл до его озвучки"
    );

    // «Пришёл новенький» — каждому ОСТАЛЬНОМУ, по его собственной шине, и никому дважды.
    let new: Vec<Option<usize>> =
        dispatches_of(&log, BusKind::Entity, EntityEvent::TEAMMATE_NEW.raw())
            .into_iter()
            .map(|(sender, delivered)| {
                assert_eq!(
                    delivered,
                    vec![ObserverId::HUMAN_SOUND_STRATEGY],
                    "код 0x2F никому не доставлен: тело без подписки озвучки"
                );
                sender
            })
            .collect();
    let mut want: Vec<Option<usize>> = scene
        .player_squad_people()
        .map(|(number, _)| Some(number))
        .filter(|number| *number != Some(recruit))
        .collect();
    want.sort_unstable();
    let mut got = new;
    got.sort_unstable();
    assert_eq!(
        got, want,
        "код 0x2F получили не те тела: обход или сравнение номеров разошлись с sub_5287F0"
    );
    assert!(
        !got.contains(&Some(recruit)),
        "новичок получил и «я в деле», и «пришёл новенький»: сравнение номеров потеряно"
    );

    kdgame::logic::squad::roster::reset();
}

/// ⭐ **Уход из отряда — зеркало пополнения: `0x2C` уходящему, `0x2D` каждому остальному.**
///
/// `[ПСК] sub_589E10`: `sub_5287F0(тело, 8)`, затем `sub_518BA0(тело, 0x2C, 0)` и обход
/// `(0x100, 4, 0x3B0000)` с оповещением `0x2D`. Уходящий к этому моменту уже НЕ в команде `4`,
/// поэтому обход его и не находит, — а своё оповещение он получает первым, отдельным вызовом.
///
/// ⛔ **КРАСНЕЕТ на реализации, которая шлёт `0x2C` обходом**: уходящего в выдаче уже нет, и он
/// остался бы без реплики вовсе.
///
/// Глагол настоящий — `remove_hero` из очереди актов.
#[test]
fn dismissing_a_hero_sends_him_2c_by_name_and_the_rest_2d_by_the_mask() {
    let Some(mut scene) = level_with_campaign(
        "h_house",
        "strigger n1_dismiss = context(h_house,0) : remove_hero(player).\n",
    ) else {
        return;
    };
    let leaver = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "player")
        .map(|(number, _)| number)
        .expect("`player` стоит на h_house при фазе 0");

    let log = run_frames_collecting(&mut scene, 20);

    assert!(
        !scene.squad().members.iter().any(|m| m.person == "player"),
        "глагол не довёл увольнение до отряда -- дальше мерили бы не то"
    );
    assert_eq!(
        dispatches_of(&log, BusKind::Entity, EntityEvent::TEAMMATE_DISMISS.raw()),
        vec![(Some(leaver), vec![ObserverId::HUMAN_SOUND_STRATEGY])],
        "уходящий не получил 0x2C по своей шине: его шлют обходом, а он из выдачи уже вышел"
    );
    for (sender, delivered) in
        dispatches_of(&log, BusKind::Entity, EntityEvent::TEAMMATE_LEAVE.raw())
    {
        assert_ne!(sender, Some(leaver), "уходящий получил и 0x2C, и 0x2D");
        assert_eq!(delivered, vec![ObserverId::HUMAN_SOUND_STRATEGY]);
    }

    kdgame::logic::squad::roster::reset();
}

/// ⭐ **Гибель шлёт `6` → `3` → `5`, и `3` идёт по ДРУГОЙ шине, с отправителем `0`.**
///
/// `[ДИЗ 0x518BD0: push 6]` (шина сущности) → `[ДИЗ 0x518BF0: call 0x52b9d0]` +
/// `[ДИЗ 0x518BF9: push 3; 0x518BFB: push 0]` (шина менеджера, отправитель `0`) →
/// `[ДИЗ 0x518C14: call eax]` (стратегия гибели) → `[ДИЗ 0x518C1D: push 5]` (шина сущности) →
/// `[ДИЗ 0x518C2A: test bl,bl]` и снятие записи.
///
/// ⛔ **КРАСНЕЕТ на склейке двух словарей в один.** Число `3` есть в обоих: на шине сущности это
/// «взведены биты состояния», на шине менеджера — «кто-то погиб». Разошли порт эту тройку по шине
/// СУЩНОСТИ, и отправителем стала бы жертва вместо `0`, а сама рассылка легла бы рядом с `6` и `5`
/// на одну и ту же шину — обе проверки ниже это ловят.
///
/// Ввод настоящий: тот же `retire_dead_body`, которым кончают выстрел и взрыв.
#[test]
fn a_death_sends_six_then_three_then_five_and_the_three_comes_from_the_manager_bus() {
    let Some(mut scene) = h_house() else {
        return;
    };
    let victim = scene
        .bodies()
        .find(|(number, placement)| {
            placement.section == Section::People && scene.try_body(*number).is_some()
        })
        .map(|(number, _)| number)
        .expect("на h_house стоят люди");
    scene.debug_drain_bus_log();

    scene.debug_kill_body(victim, None);

    let after = scene.debug_drain_bus_log();
    let order: Vec<(BusKind, Option<usize>, u16)> = after
        .iter()
        .filter(|entry| {
            [
                EntityEvent::DYING.raw(),
                EntityEvent::RETIRED.raw(),
                ManagerEvent::SOMEBODY_DIED.raw(),
            ]
            .contains(&entry.code)
        })
        .map(|entry| (entry.bus, entry.sender, entry.code))
        .collect();
    assert_eq!(
        order,
        vec![
            (BusKind::Entity, Some(victim), 6),
            (BusKind::Manager, None, 3),
            (BusKind::Entity, Some(victim), 5),
        ],
        "порядок либо шина оповещений гибели разошлись с sub_518BC0"
    );

    // Груз оповещения `3` — тройка `{жертва, убийца, 0}` (`[ДИЗ 0x518BE3..0x518BE9]`), и дошло
    // оно до кампании.
    let notice = after
        .iter()
        .find(|entry| entry.bus == BusKind::Manager)
        .expect("оповещение шины менеджера пропало");
    assert_eq!(
        notice.arg,
        EventArg::Death {
            victim,
            killer: None
        }
    );
    // ⭐ KDR-9: приёмников стало ТРИ — кампания, счётчики респауна (KDR-44) и опыт/мораль
    // (`sub_50F7F0`, обработчик типа `3` из `sub_5106A0`). Порядок выдачи — порядок подписки
    // (шина вставляет узел за всеми равными кодами, `[ДИЗ 0x5ACA49]`).
    assert_eq!(
        notice.delivered,
        vec![
            ObserverId::CAMPAIGN_DEATHS,
            ObserverId::RESPAWNER_DEAD_LIST,
            ObserverId::SHARED_EXPERIENCE,
        ],
        "оповещение `3` дошло не до всех трёх приёмников смерти"
    );

    // ⭐ И оповещение ушло ДО стратегии гибели: `[ДИЗ 0x518BF9]` стоит выше `[ДИЗ 0x518C14]`.
    // ⛔ КРАСНЕЕТ на прежнем порядке порта, из-за которого и висел долг `R4c`: кампания узнавала
    // о смерти после раздевания.
    //
    // Признак НЕЗАВИСИМЫЙ от сторожа рассылки — счётчик отработавших стратегий гибели. На момент
    // оповещения он обязан быть МЕНЬШЕ, чем после всего пути: смерть эта первая, значит `0`
    // против `1`. Перенос рассылки за блок раздевания даёт `1` против `1`.
    assert_eq!(
        scene.debug_death_strategies_run(),
        1,
        "стратегия гибели не отработала -- проверка мерила бы пустоту"
    );
    assert_eq!(
        scene.debug_death_notice_after_strategies(),
        Some(0),
        "кампании сказали о смерти после того, как отработала стратегия: оповещение 3 переехало \
         за `[ДИЗ 0x518C14]`"
    );
}

/// ⭐ **Кампания узнаёт о смерти РОВНО ОДИН РАЗ**, сколько бы раз путь гибели её ни заметил.
///
/// У оригинала сторожа нет — но у него и второго замечания не бывает: после согласия стратегии
/// записи уже нет. У порта тракт выстрела способен зайти сюда дважды, и `strigger`, проснувшийся
/// дважды, — другой дефект на всякой такой карте.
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

/// ⭐ **Шина живёт НА СУЩНОСТИ, и подписывают её только людям.**
///
/// `[ДИЗ 0x515A23: add ecx, 0x1c]` — шина лежит полем сущности, а не общей таблицей сцены.
/// Подписчик у порта один — озвучка тела, `sub_57FC30`, шестнадцать кодов
/// `[ДИЗ 0x57FC42..0x57FCEA]`; у техники и торговцев этой стратегии нет.
///
/// ⛔ **КРАСНЕЕТ на общей шине сцены** («подписать один раз на всех»): у машин и торговцев коды
/// оказались бы теми же, что у людей.
#[test]
fn every_placed_human_carries_the_sound_strategy_on_its_own_bus() {
    let Some(scene) = h_house() else {
        return;
    };
    let mut want: Vec<u16> = kdgame::logic::observers::HUMAN_SOUND_STRATEGY_CODES
        .iter()
        .map(|event| event.raw())
        .collect();
    want.sort_unstable();

    let mut people = 0;
    let mut others = 0;
    for (number, placement) in scene.bodies() {
        let codes = scene.debug_entity_bus_codes(number, ObserverId::HUMAN_SOUND_STRATEGY);
        if placement.section == Section::People {
            people += 1;
            assert_eq!(
                codes, want,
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

/// ⭐ **После настоящей рассылки счётчик вложенности возвращается к нулю на КАЖДОЙ живой шине.**
///
/// `[ДИЗ 0x50F6B5: inc dword ptr [ebx]]` на входе и `[ДИЗ 0x50F6FA: dec dword ptr [ebx]]` на
/// выходе `sub_50F660` — у оригинала обе половины стоят в ОДНОЙ функции и разорваться не могут.
/// У порта их две: рассылка ищет тело по номеру на каждом шаге, и всякий выход из цикла, не
/// дошедший до конца, оставил бы счётчик взведённым.
///
/// ⛔ **КРАСНЕЕТ, если конец рассылки пропущен** (проверено мутацией: сторож у `finish_dispatch`
/// заменён на заведомо ложный — счётчик у выживших тел остаётся `1`). Взведённый навсегда счётчик
/// виден только так: рассылки продолжают ходить, а уборка занулённых узлов не срабатывает больше
/// НИКОГДА, и всякая отписка становится «занулить, но не снять».
///
/// Путь настоящий: вступление в отряд гоняет `0x2E` по шине новичка и `0x2F` по шине КАЖДОГО
/// оставшегося, и все эти тела остаются живы — на них счётчик и меряется. Гибель добавлена вторым
/// шагом: она гоняет по шинам ещё три рассылки подряд (`6` → `3` → `5`).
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

/// ⭐ **Запись ушла из реестра — ушла и её шина.**
///
/// `[ДИЗ 0x51F5C2..0x51F5CD]` слот обнуляется и тут же зовётся удаляющий деструктор: у движка
/// сущности после этого нет вовсе, а вместе с ней нет и двух слов по `+0x1C`. У порта то же самое
/// следует из типа (шина — поле нагрузки), и проверка держит именно это: новый жилец слота получит
/// СВОЮ шину, а не донашивать чужую.
#[test]
fn a_body_that_leaves_the_registry_takes_its_bus_with_it() {
    let Some(mut scene) = h_house() else {
        return;
    };
    let victim = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на h_house стоят люди");
    assert!(
        !scene
            .debug_entity_bus_codes(victim, ObserverId::HUMAN_SOUND_STRATEGY)
            .is_empty(),
        "тело без подписки -- тест мерил бы пустоту"
    );

    scene.debug_kill_body(victim, None);

    assert!(
        !scene
            .entities()
            .walk(ANY_KIND, ANY_TEAM, ANY_PLACE)
            .any(|(number, _)| number == victim),
        "человек погиб, а запись осталась: стратегия гибели перестала отдавать слот"
    );
    assert!(
        scene
            .debug_entity_bus_codes(victim, ObserverId::HUMAN_SOUND_STRATEGY)
            .is_empty(),
        "шина пережила запись: у номера появился второй хозяин"
    );
}
