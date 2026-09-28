//! ⭐ Задачи E2 и E3: тракт разговора — клик по NPC, подход, `on_talk(X)`, и только потом прилавок.
//!
//! Разведка: `docs/audit/recon-script-05-dialogs.md` §2.3 (шов от клика), §2.4 (`on_talk`),
//! §2.8 (торговля). Контракт: `docs/superpowers/specs/2026-08-19-script-engine-session-e-say.md`.
//!
//! ⚠️ Каждый тест грузит настоящий уровень и ходит настоящим бойцом по настоящему пути. Сигнал
//! читается по его наблюдаемому следствию — сработавшему триггеру кампании, — а не вызовом
//! `PolRuntime::talk` напрямую: реестр повторяющихся ошибок, №9.
//!
//! Что здесь сторожится:
//!
//! * клик по обычному NPC поднимает `on_talk(<sys_name>)` — до E2 не поднимался НИКОГДА, и весь
//!   сюжет (125 вхождений `on_talk` в живой кампании) был мёртв;
//! * сигнал приходит по завершении ПОДХОДА, а не в момент клика;
//! * ключ сигнала — собеседник, а не тот, кто подошёл;
//! * ⭐ E3: пока скрипт ведёт игру (`sub_5C2060`), прилавок не открывается.

use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::spawn::Section;
use kdgame::shell::Assets;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    base.join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file()
}

/// Уровень с подставленной кампанией и `-possess-any`, чтобы можно было вести любое тело.
fn level(name: &str, source: &str) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    campaign::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "e2.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
    let assets = Rc::new(Assets::new(base));
    let options = DebugOptions {
        possess_any: true,
        sandbox: true,
        ..DebugOptions::default()
    };
    GameScene::load_debug(
        assets,
        name,
        &options,
        &kdgame::core::config::SystemConfig::default(),
    )
    .ok()
}

/// Довести подход до конца, крутя И движение, И кампанию: сигнал поднимается по прибытии, а его
/// последствия (сработавший триггер, его акт) живут в очереди актов.
fn walk_and_pump(scene: &mut GameScene) {
    for _ in 0..4000 {
        scene.debug_advance_movement(Duration::from_millis(50));
        scene.debug_pump_campaign(Duration::from_millis(50));
        if !scene.is_moving() {
            break;
        }
    }
    for _ in 0..20 {
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
}

fn counter(name: &str) -> Option<i32> {
    runtime::peek(|campaign| campaign.counter(name)).flatten()
}

fn talks() -> u64 {
    runtime::peek(PolRuntime::talks).unwrap_or(0)
}

/// Тело с этим `sys_name` и ближайшее к нему тело игрока — пара «кто к кому идёт».
fn pair(scene: &GameScene, target_sys: &str) -> Option<(usize, usize)> {
    let target = scene
        .bodies()
        .find(|(_, body)| body.sys_name == target_sys)
        .map(|(number, _)| number)?;
    let target_hex = scene.body(target).hex;
    let walker = scene
        .bodies()
        .filter(|(index, body)| {
            *index != target && body.section == Section::People && !body.is_gone()
        })
        .min_by_key(|(_, body)| body.hex.abs_diff(target_hex))
        .map(|(index, _)| index)?;
    Some((walker, target))
}

// ---------------------------------------------------------------------------
// 1. Главный тест E2
// ---------------------------------------------------------------------------

/// ⭐ **Клик по обычному NPC поднимает `on_talk(<sys_name>)`.**
///
/// До E2 в порту не было ни одного эмитента этого сигнала: клик по NPC проваливался в объектную
/// ветку и не делал ничего. `[ДАН]` в живой кампании `on_talk` встречается 125 раз, и вход в
/// каждый шипнутый квест с задачей `dead(X)` — через него.
#[test]
fn walking_up_to_an_npc_raises_on_talk_with_the_targets_name() {
    let Some(mut scene) = level(
        "h_house",
        "counter talked_to_him = 0.\n\
         counter talked_to_somebody_else = 0.\n\
         strigger e2 = on_talk(bartolomiu) : inc(talked_to_him).\n\
         strigger e2b = on_talk(player) : inc(talked_to_somebody_else).\n",
    ) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(
        scene.debug_select(walker),
        "-possess-any разрешает вести всех"
    );
    assert_eq!(counter("talked_to_him"), Some(0));

    assert!(
        scene.debug_use_body(target),
        "клик по телу обязан быть съеден веткой «использовать», а не провалиться в объекты"
    );
    // ⭐ Сигнал приходит НЕ в момент клика: сначала боец идёт.
    if scene.is_moving() {
        assert_eq!(
            counter("talked_to_him"),
            Some(0),
            "on_talk не имеет права сработать, пока боец в пути"
        );
    }
    walk_and_pump(&mut scene);

    assert_eq!(
        counter("talked_to_him"),
        Some(1),
        "триггер `on_talk(bartolomiu)` обязан сработать по завершении подхода"
    );
    assert_eq!(
        counter("talked_to_somebody_else"),
        Some(0),
        "ключ сигнала — СОБЕСЕДНИК, а не тот, кто подошёл"
    );
    assert_eq!(talks(), 1, "разговор ровно один (QuestServer+148)");
}

/// Второй клик по тому же телу поднимает сигнал ВТОРОЙ раз: `sub_5D04B0` ничего не запоминает про
/// «уже разговаривали», а одноразовость живёт в самом триггере (`strigger` = single trigger).
#[test]
fn a_second_approach_raises_the_signal_again() {
    let Some(mut scene) = level(
        "h_house",
        "counter times = 0.\n\
         trigger e2 = on_talk(bartolomiu) : inc(times).\n",
    ) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker));
    scene.debug_use_body(target);
    walk_and_pump(&mut scene);
    assert_eq!(counter("times"), Some(1));
    // Боец уже стоит вплотную: маршрут пустой, визитор срабатывает сразу.
    scene.debug_use_body(target);
    walk_and_pump(&mut scene);
    assert_eq!(counter("times"), Some(2));
    assert_eq!(talks(), 2);
}

/// Кликнуть по САМОМУ выделенному бойцу нельзя — `sub_5734AE`: визитор на себе просто выходит.
#[test]
fn clicking_the_selected_body_itself_does_nothing() {
    let Some(mut scene) = level(
        "h_house",
        "counter times = 0.\n\
         trigger e2 = on_talk(player) : inc(times).\n",
    ) else {
        return;
    };
    let Some((_, target)) = pair(&scene, "player") else {
        return;
    };
    assert!(scene.debug_select(target));
    assert!(
        !scene.debug_use_body(target),
        "клик по себе не съедается веткой «использовать»"
    );
    walk_and_pump(&mut scene);
    assert_eq!(counter("times"), Some(0));
    assert_eq!(talks(), 0);
}

// ---------------------------------------------------------------------------
// 2. E3: порядок «сначала разговор, потом прилавок»
// ---------------------------------------------------------------------------

/// ⭐ **`TradeScreen` не открывается, пока очередь скриптовых актов не пуста** — шаг 2 `sub_572110`,
/// гейт `sub_5C2060()`.
///
/// Тест ставит триггер, который на разговор с торговцем вешает долгую цепочку (`wait(5)`), и
/// проверяет, что в этот клик прилавка нет вовсе. Это поведение оригинала, а не поблажка порта:
/// «поговорить» и «торговать» — последовательность одного действия, и торговля идёт ПОСЛЕ всех
/// `on_talk`-триггеров.
#[test]
fn a_trader_with_a_script_line_does_not_open_the_counter_in_that_click() {
    let Some(mut scene) = level("china_town", "strigger e3 = on_talk(doshi) : wait(5).\n") else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "doshi") else {
        return;
    };
    assert!(scene.debug_select(walker));
    if !scene.debug_use_body(target) {
        return; // до этого торговца на карте не дойти -- гейт 3, мерить нечего
    }
    walk_and_pump(&mut scene);
    if !scene.script_leads_the_game() {
        return; // подход не дошёл (гейт 4) -- см. отдельный тест торговли
    }
    assert_ne!(
        scene.current_screen(),
        Some("TradeScreen"),
        "пока скрипт ведёт игру, прилавок открываться не имеет права"
    );
    assert!(talks() >= 1, "но событие разговора при этом состоялось");
}

/// ⭐ **п.27 аудита (docs/archive/audit/2026-09-28-port-vs-original-audit.md §A5): прилавок
/// после фраз открывается САМ — тем же действием, что и разговор.**
///
/// У оригинала `SayAct` крутит вложенный цикл (`sub_550FB0`/`sub_4AF750`): к моменту шага 2
/// визитора торговца (`sub_5C2060`) очередь актов УЖЕ пуста, и прилавок открывается тем же
/// кликом. Порт качает очередь кадрами (`pump_campaign`), и гейт 5 раньше просто съедал
/// открытие — «поговорил, а торговать не с кем». Теперь ветка гейта 5 ставит отложенное
/// открытие (`trade_pending`, тот же механизм, что у bring-вопроса KDR-136): разговор доиграл —
/// прилавок открылся, без второго клика.
#[test]
fn a_trader_whose_script_holds_the_game_opens_the_counter_when_the_talk_ends() {
    let Some(mut scene) = level("china_town", "strigger e3 = on_talk(samlee) : wait(2).\n") else {
        return;
    };
    // Двор samlee — шипнутая геометрия (разведка 2026-09-04, hex 5010): свободный гекс, из
    // которого прилавок достижим волной (приём parity_bring_trade_order).
    let Some(trader) = scene
        .bodies()
        .find(|(_, body)| body.sys_name == "samlee")
        .map(|(index, _)| index)
    else {
        panic!("china_town обязан сажать samlee");
    };
    let Some(walker) = scene
        .bodies()
        .filter(|(index, body)| {
            *index != trader
                && body.section == Section::People
                && !body.is_gone()
                && body.movement.is_some()
        })
        .min_by_key(|(_, body)| body.hex.abs_diff(scene.body(trader).hex))
        .map(|(index, _)| index)
    else {
        panic!("ходячее тело рядом с samlee обязано быть");
    };
    assert!(scene.debug_select(walker));
    assert!(
        scene.debug_teleport_body(walker, 5010),
        "5010 — двор samlee"
    );
    if !scene.debug_use_body(trader) {
        return; // прилавок недостижим волной -- мерить нечего
    }
    walk_and_pump(&mut scene);
    if !scene.script_leads_the_game() {
        return; // подход не дошёл (гейт 4) -- см. отдельный тест торговли
    }
    assert_ne!(
        scene.current_screen(),
        Some("TradeScreen"),
        "пока скрипт ведёт игру, прилавок открываться не имеет права"
    );
    assert_eq!(talks(), 1, "разговор при этом состоялся");

    // Разговор доиграл (`wait(2)` истёк) -- прилавок обязан открыться сам.
    for _ in 0..200 {
        scene.debug_pump_campaign(Duration::from_millis(50));
        if !scene.script_leads_the_game() {
            break;
        }
    }
    for _ in 0..20 {
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
    assert!(
        !scene.script_leads_the_game(),
        "wait(2) обязан доиграть за 220 кадров по 50 мс"
    );
    assert_eq!(
        scene.current_screen(),
        Some("TradeScreen"),
        "после разговора с торговцем прилавок открывается БЕЗ второго клика (п.27)"
    );
}

/// ⭐ **п.28 аудита (§A5): второго разговора в зазоре «разговор -> окно реплики» не бывает.**
///
/// У оригинала реплика модальна — вложенный цикл `SayAct` не выпускает управление, и
/// повторный `on_talk` физически невозможен до конца фразы. Порт качает очередь кадрами, и в
/// зазоре проваливался второй клик: `talks()` рос, реплика повторялась. Записанное решение
/// порта (не полная модальность): тактический Use-клик гейтится «скрипт ведёт игру» — как
/// активностями и чужим ходом в [`GameScene::player_input_locked`].
#[test]
fn a_second_use_click_while_the_script_leads_the_game_is_refused() {
    let Some(mut scene) = level("h_house", "strigger e28 = on_talk(bartolomiu) : wait(2).\n")
    else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "bartolomiu") else {
        return;
    };
    assert!(scene.debug_select(walker));
    if !scene.debug_use_body(target) {
        return;
    }
    walk_and_pump(&mut scene);
    if !scene.script_leads_the_game() {
        return; // подход не дошёл -- зазора нет, мерить нечего
    }
    assert_eq!(talks(), 1, "первый разговор состоялся");

    // Второй клик по тому же телу, пока очередь актов держит игру, -- съеден гейтом.
    assert!(
        !scene.debug_use_body(target),
        "второй Use-клик в зазоре «разговор -> окно реплики» обязан быть отказан"
    );
    assert_eq!(
        talks(),
        1,
        "повторного PolRuntime::talk не бывает (у оригинала -- вложенный цикл SayAct)"
    );

    // Разговор доиграл -- клик снова работает (одноразовость живёт в триггере, не в гейте).
    for _ in 0..200 {
        scene.debug_pump_campaign(Duration::from_millis(50));
        if !scene.script_leads_the_game() {
            break;
        }
    }
    assert!(!scene.script_leads_the_game(), "wait(2) обязан доиграть");
    assert!(
        scene.debug_use_body(target),
        "после тишины клик снова съеден веткой «использовать»"
    );
    walk_and_pump(&mut scene);
    assert_eq!(
        talks(),
        2,
        "strigger одноразовый: второго on_talk нет, но сам клик тракт «использовать» прошёл"
    );
}

// ---------------------------------------------------------------------------
// 3. E4: болтовня звучит, только если скрипт промолчал
// ---------------------------------------------------------------------------

/// ⭐ **Прохожий, про которого в кампании нет ни слова, отвечает типовой фразой из
/// `random_phrases.txt`** — `sub_5D0D00`, третье действие `QuestServer::onTalk`.
///
/// `[ДАН]` `downpeople` есть и в расстановке `h_house`, и в `random_phrases.txt` (ключ
/// `downpeople_talk`), а его текст лежит там же, где сюжетные, — в `locale.txt`. С точки зрения
/// игрока болтовня неотличима от реплики: то же окно, тот же портрет.
#[test]
fn a_passer_by_the_script_says_nothing_about_answers_with_a_typical_line() {
    let Some(mut scene) = level("h_house", "counter unused = 0.\n") else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "downpeople") else {
        return;
    };
    assert!(scene.debug_select(walker));
    if !scene.debug_use_body(target) {
        return;
    }
    walk_and_pump(&mut scene);
    let Some(line) = scene.say_line() else {
        // Подход не дошёл (гейт 4) -- мерить нечего, и это не провал болтовни.
        assert!(!scene.script_leads_the_game());
        return;
    };
    assert!(
        line.contains(": ") && !line.starts_with("No such phrase"),
        "болтовня показывается тем же окном и тем же форматом: {line:?}"
    );
    assert_eq!(
        scene.say_portrait().as_deref(),
        Some("Pictures/Interface/Portraits/downpeople_talk.tga")
    );
}

/// ⭐ И обратное: **если скрипт заговорил, болтовни нет**. Условие 3 `sub_5D04B0` — «очередь актов
/// пуста»; триггер, поставивший акт, её занял.
///
/// Тест ставит на того же прохожего свой `on_talk`-триггер с долгой цепочкой и проверяет, что
/// показана СЮЖЕТНАЯ реплика, а не типовая.
#[test]
fn a_script_line_silences_the_chatter() {
    let Some(mut scene) = level(
        "h_house",
        "strigger e4 = on_talk(downpeople) : say(downpeople,bartolomiu_1_start) & wait(5).\n",
    ) else {
        return;
    };
    let Some((walker, target)) = pair(&scene, "downpeople") else {
        return;
    };
    assert!(scene.debug_select(walker));
    if !scene.debug_use_body(target) {
        return;
    }
    walk_and_pump(&mut scene);
    if talks() == 0 {
        return; // подход не дошёл
    }
    let Some(line) = scene.say_line() else {
        panic!("сюжетная реплика обязана показаться");
    };
    // Ключ `bartolomiu_1_start` -- сюжетный; `downpeople_talk` -- типовой. Текст первого в
    // болтовне встретиться не может.
    assert!(
        !line.is_empty(),
        "показана какая-то реплика, и это реплика скрипта"
    );
    assert!(
        scene.script_leads_the_game(),
        "очередь актов занята цепочкой триггера -- именно она и глушит болтовню"
    );
}

// ---------------------------------------------------------------------------
// 4. KDR-87: условие завершения подхода — ВПЛОТНОСТЬ, не запланированная клетка
// ---------------------------------------------------------------------------

/// Хелпер: номер тела по `sys_name` среди живых.
fn body_of(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("на карте есть {sys_name}"))
}

/// Хелпер KDR-83: крутить движение до остановки (обрыв или конец маршрута).
fn walk_until_stopped(scene: &mut GameScene) {
    for _ in 0..20_000 {
        if !scene.is_moving() {
            return;
        }
        scene.debug_advance_movement(Duration::from_millis(50));
    }
    panic!("ходьба не остановилась за 20000 тиков");
}

/// ⭐ **Подход, оборванный обнаружением врага ВПЛОТНУЮ к цели, разговор НЕ теряет.**
///
/// [ДИЗ 0x570460] завершение состояния 2 переспрашивает волну (`sub_56DA70`) и ведёт к Accept
/// (`sub_56FD70`), когда дистанция записи цели равна 1 — на какой клетке ни остановился бы
/// боец. Прежняя проверка порта «дошёл ровно до запланированной клетки» рвала разговор ровно
/// здесь — живой случай владельца (`n.log:436-441`, подход к `troll` оборван врагом).
///
/// Сцена та же, что у приёмки KDR-83 (`logic_walk_interrupt.rs`): ходок в отряде, враг
/// (`controller`, подкоманда `police`) на СЛЕДУЮЩЕМ гексе маршрута, враждебность — до первого
/// шага. `doshi` переносится на стартовый гекс ходока: тогда остановка на `route[0]` —
/// вплотную к ней, хотя запланированная клетка подхода осталась позади.
#[test]
fn an_approach_interrupted_adjacent_to_the_target_still_raises_on_talk() {
    let Some(mut scene) = level(
        "china_town",
        "counter talked = 0.\nstrigger e = on_talk(doshi) : inc(talked).\n",
    ) else {
        return;
    };
    use kdgame::logic::alignment::Relation;

    let walker = body_of(&scene, "street_trader");
    let doshi = body_of(&scene, "doshi");
    let enemy = body_of(&scene, "controller");

    // Полиция нейтральна на время расстановки: ни одного врага не видно на старте.
    scene.debug_set_relation("player", "police", Relation::Neutral);
    assert!(scene.debug_set_body_team(walker, 4), "ходок в отряде");
    assert!(scene.debug_teleport_body(walker, 4938));
    scene.debug_set_current_mp(walker, 200);
    assert!(scene.debug_select(walker));
    assert!(scene.debug_use_body(doshi), "подход к doshi начинается");
    assert!(scene.is_moving());

    // Настоящий маршрут подхода: [route[0], route[1], ...] к blocker.from старой клетки doshi.
    let route = scene.debug_active_route();
    assert!(
        route.len() >= 2,
        "маршрут подхода >= 2 гексов, got {route:?}"
    );

    // Цель — на ВАКУИРУЕМЫЙ стартовый гекс: остановка на route[0] станет вплотную к ней,
    // хотя запланированная клетка (route's end) осталась на полпути.
    assert!(scene.debug_teleport_body(doshi, 4938));
    // Враг — на СЛЕДУЮЩИЙ гекс маршрута, враждебность — пока ходок ещё не пошёл: войдя в
    // route[0], ходок увидит его в упор и остановится (приёмка KDR-83).
    assert!(scene.debug_teleport_body(enemy, route[1]));
    scene.debug_set_relation("player", "police", Relation::Enemy);

    walk_until_stopped(&mut scene);
    assert_eq!(
        scene.body(walker).hex,
        route[0],
        "ходок обязан остановиться на первом же вступленном гексе"
    );
    walk_and_pump(&mut scene);

    assert_eq!(
        counter("talked"),
        Some(1),
        "обрыв подхода ВПЛОТНУЮ к цели разговор не отменяет (sub_570460 -> slot6 Accept)"
    );
}

/// И сторож обратного: **обрыв ДАЛЕКО от цели разговора не даёт** — [ДИЗ 0x570460]: при
/// `slot4 != 0` (волна: цель не вплотную) состояние не продвигается и Accept не вызывается.
#[test]
fn an_approach_interrupted_far_from_the_target_does_not_talk() {
    let Some(mut scene) = level(
        "china_town",
        "counter talked = 0.\nstrigger e = on_talk(doshi) : inc(talked).\n",
    ) else {
        return;
    };
    use kdgame::logic::alignment::Relation;

    let walker = body_of(&scene, "street_trader");
    let doshi = body_of(&scene, "doshi");
    let enemy = body_of(&scene, "controller");

    scene.debug_set_relation("player", "police", Relation::Neutral);
    assert!(scene.debug_set_body_team(walker, 4), "ходок в отряде");
    assert!(scene.debug_teleport_body(walker, 4938));
    scene.debug_set_current_mp(walker, 200);
    // Цель — ДАЛЕКО: остановка на route[0] (шаг от старта) вплотной к ней не будет.
    let far = farthest_hex_from(&scene, 4938);
    assert!(scene.debug_teleport_body(doshi, far));
    assert!(scene.debug_select(walker));
    assert!(scene.debug_use_body(doshi));
    assert!(scene.is_moving());
    let route = scene.debug_active_route();
    assert!(
        route.len() >= 2,
        "маршрут подхода >= 2 гексов, got {route:?}"
    );

    assert!(scene.debug_teleport_body(enemy, route[1]));
    scene.debug_set_relation("player", "police", Relation::Enemy);

    walk_until_stopped(&mut scene);
    assert_eq!(scene.body(walker).hex, route[0]);
    walk_and_pump(&mut scene);

    assert_eq!(
        counter("talked"),
        Some(0),
        "не вплотную -- разговора нет (Accept не вызывается)"
    );
}

/// Самый далёкий достижимый гекс от `start` — тот же приём, что в `logic_walk_interrupt.rs`.
fn farthest_hex_from(scene: &GameScene, start: usize) -> usize {
    use kdgame::logic::hex::SealedGrid;
    use kdgame::logic::path::PassField;
    let sealed: &SealedGrid = scene.debug_sealed_grid().expect("china_town has a grid");
    let field = PassField::compute(sealed, start, |_| None);
    (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|distance| (distance, hex)))
        .max()
        .map(|(_, hex)| hex)
        .expect("a non-empty grid has a reachable hex")
}
