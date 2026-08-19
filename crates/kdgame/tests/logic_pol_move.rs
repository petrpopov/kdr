//! Задача D1: глаголы `walk`/`run`/`crawl` и их `z`-формы — приёмка НА НАСТОЯЩЕЙ КАРТЕ.
//!
//! Разведка: `docs/audit/recon-script-04-acts.md` §Q5. Шов:
//! `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`.
//!
//! ⚠️ **Ни один тест здесь не зовёт `act_move::move_start` напрямую.** Каждый ставит настоящую
//! кампанию, грузит настоящий уровень и крутит настоящие КАДРЫ (`GpuScene::tick` — тот же вызов,
//! что делает оконный цикл), после чего смотрит на карту. Реестр повторяющихся ошибок, №9: тест,
//! зовущий внутреннюю функцию, покрывает формулу, а не путь к ней.
//!
//! Что здесь сторожится:
//!
//! * ⭐ `runz(player,hacker_leave)` из `_bartolomiu.act` находит клетку ПО ИМЕНИ и уводит бойца;
//! * четыре молчаливых отказа `sub_633810`: имени зоны нет, координата вне карты, боец уже в
//!   клетке, пути нет — каждый кончает акт сразу и никого не двигает;
//! * `run` действительно ставит бег, а по окончании ходьбы походка возвращается — это `+60` акта,
//!   который `0x633AB0` кладёт обратно;
//! * ⭐ движение по скрипту **не тратит очки хода**: маска `0x80020` не несёт `UpdateMPDrv`.

use kdgame::level::scene::GameScene;
use kdgame::logic::campaign;
use kdgame::logic::movepoints::Gait;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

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
        "KDR_GAME_DIR указывает на {base:?}, где нет Scripts/acts"
    );
    there
}

/// Кампания ровно из тех объявлений, которые нужны тесту — файлы игры не читаются вовсе.
fn install_campaign(source: &str) {
    runtime::install(PolRuntime::from_sources(vec![(
        "d1.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
}

/// Прогнать `frames` настоящих кадров уровня.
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

/// Сколько актов очередь уже доиграла — единственный способ увидеть «акт кончился», не заглядывая
/// внутрь акта.
fn drained() -> u64 {
    runtime::peek(|runtime| runtime.queue().drained_count()).unwrap_or(0)
}

/// Уровень `h_house` с подставленной кампанией. `None`, когда файлов игры нет.
fn h_house(source: &str) -> Option<(Rc<Assets>, GameScene)> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    campaign::reset();
    install_campaign(source);
    let assets = Rc::new(Assets::new(base));
    let scene = GameScene::load(Rc::clone(&assets), "h_house").ok()?;
    Some((assets, scene))
}

/// Индекс тела с этим `sys_id` — то же, что ищет `sub_5C6A50`.
fn body_of(scene: &GameScene, sys_id: &str) -> usize {
    scene
        .population_placements()
        .iter()
        .position(|placement| placement.sys_name == sys_id)
        .unwrap_or_else(|| panic!("на карте нет тела с sys_id {sys_id:?}"))
}

// ---------------------------------------------------------------------------
// 1. Главный тест: имя зоны из настоящего файла уводит настоящего бойца
// ---------------------------------------------------------------------------

/// ⭐ **`runz(player,hacker_leave)` — строка `_bartolomiu.act:7`, на карте, где эта зона есть.**
///
/// `[ДАН]` `hacker_leave` подписывает ровно две клетки `h_house.grid`; `sub_633720` берёт ПЕРВУЮ в
/// порядке хранения оригинала, то есть `(11, 12)`. Проверяется вся цепочка разом: объявление
/// уровня, условие `context`, триггер, очередь актов, `ScriptWorld::script_move`, резолв имени
/// клетки, поиск пути, настоящий ходок и запись новой клетки в тело.
#[test]
fn the_verb_runz_walks_a_real_body_to_a_cell_found_by_name() {
    let Some((_assets, mut scene)) =
        h_house("strigger d1_run = context(h_house,0) : runz(player,hacker_leave).\n")
    else {
        return;
    };
    let body = body_of(&scene, "player");
    let from = scene.population_placements()[body].hex;

    let target = scene
        .debug_grid()
        .expect("у h_house есть сетка")
        .named_cell("hacker_leave")
        .expect("h_house.grid подписывает клетку hacker_leave");
    assert_eq!(
        target,
        (11, 12),
        "sub_633720 берёт первую по порядку хранения оригинала"
    );
    let target_hex = scene
        .debug_grid()
        .expect("сетка")
        .index(target.0, target.1)
        .expect("клетка внутри карты");
    assert_ne!(from, target_hex, "иначе тест не мерил бы ничего");

    // Ходьба через всю карту — это сотни кадров; акт держит очередь ровно столько, сколько идёт
    // тело, потому что таймаута у него нет.
    for _ in 0..600 {
        if drained() > 0 {
            break;
        }
        run_frames(&mut scene, 1);
    }

    assert!(drained() > 0, "акт движения так и не кончился");
    assert!(!scene.is_moving(), "ходок должен быть отпущен");
    assert_eq!(
        scene.population_placements()[body].hex,
        target_hex,
        "боец обязан стоять в клетке, подписанной hacker_leave (шёл из {from})"
    );
}

/// ⭐ Тот же ход, но проверяются ДВЕ вещи, ради которых у глагола отдельная строка таблицы походок:
/// пока идёт `runz`, боец БЕЖИТ, а когда пришёл — походка возвращается к той, что была.
///
/// `[ДАН]` строка таблицы `0x70AAD8` для `run` — стойка `2`, походка `1`; `0x633AB0` кладёт обратно
/// сохранённые `+52/+56/+60`.
#[test]
fn a_scripted_run_sets_the_running_gait_and_puts_the_old_one_back() {
    let Some((_assets, mut scene)) =
        h_house("strigger d1_run = context(h_house,0) : runz(player,hacker_leave).\n")
    else {
        return;
    };
    let body = body_of(&scene, "player");
    let before = scene.population_placements()[body].gait;

    let mut seen_running = false;
    for _ in 0..600 {
        if drained() > 0 {
            break;
        }
        run_frames(&mut scene, 1);
        if scene.is_moving() && scene.population_placements()[body].gait == Gait::Run {
            seen_running = true;
        }
    }
    assert!(drained() > 0, "акт движения так и не кончился");
    assert!(
        seen_running,
        "во время `runz` боец обязан быть в беге: строка таблицы 0x70AADC для run — 1"
    );
    assert_eq!(
        scene.population_placements()[body].gait,
        before,
        "по окончании ходьбы 0x633AB0 кладёт сохранённую походку обратно"
    );
}

/// ⭐ **Движение по скрипту не тратит очки хода.**
///
/// `[ДИЗ]` `sub_5AD870`: списание навешивает `UpdateMPDrv`, гейт `0x5AD9D1 test bl, 1`; маска
/// скрипта `0x80020` этого бита не несёт. Чтобы проверка была не пустой, боевой режим включается
/// принудительно — вне боя не тратит НИКТО (`sub_518DF0` спрашивает `sub_5C3800`), и тест не
/// отличил бы одно от другого.
#[test]
fn a_scripted_walk_spends_no_movement_points_even_in_combat() {
    let Some((_assets, mut scene)) =
        h_house("strigger d1_run = context(h_house,0) : runz(player,hacker_leave).\n")
    else {
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let body = body_of(&scene, "player");
    let before = scene.population_placements()[body].current_mp;
    assert!(
        before.is_some_and(|mp| mp > 0),
        "у бойца обязан быть ненулевой запас, иначе тест ничего не мерит"
    );

    for _ in 0..600 {
        if drained() > 0 {
            break;
        }
        run_frames(&mut scene, 1);
    }
    assert!(drained() > 0, "акт движения так и не кончился");
    assert_eq!(
        scene.population_placements()[body].current_mp,
        before,
        "в маске скрипта нет UpdateMPDrv: с баланса не должно уйти ни очка"
    );
}

// ---------------------------------------------------------------------------
// 2. Четыре молчаливых отказа `sub_633810`
// ---------------------------------------------------------------------------

/// Прогнать кампанию из одной строки и вернуть `(клетка бойца до, клетка после, кадров до конца
/// акта)`. Ждём немного: каждый из этих случаев обязан кончиться сразу.
fn a_refusal(source: &str, sys_id: &str) -> (usize, usize, usize) {
    let Some((_assets, mut scene)) = h_house(source) else {
        return (0, 0, 0);
    };
    let body = body_of(&scene, sys_id);
    let before = scene.population_placements()[body].hex;
    let mut frames = 0;
    for _ in 0..40 {
        if drained() > 0 {
            break;
        }
        run_frames(&mut scene, 1);
        frames += 1;
    }
    assert!(
        drained() > 0,
        "акт обязан кончиться сам: у оригинала все эти случаи молчаливые и мгновенные"
    );
    assert!(
        !scene.is_moving(),
        "никакой ходьбы в этих случаях начаться не должно"
    );
    (before, scene.population_placements()[body].hex, frames)
}

/// Имени зоны нет ни на одной клетке ⇒ акт готов, никто не идёт, ошибки наружу нет.
/// Разведка §Q5, шаг 2: «при неудаче акт мгновенно готов».
#[test]
fn a_zone_name_no_cell_carries_finishes_the_act_at_once() {
    if !corpus_available(&game_dir()) {
        return;
    }
    let (before, after, frames) = a_refusal(
        "strigger d1_nozone = context(h_house,0) : runz(player,no_such_zone_at_all).\n",
        "player",
    );
    assert_eq!(before, after, "боец не сдвинулся");
    assert!(frames <= 5, "акт держал очередь {frames} кадров");
}

/// Координата вне карты ⇒ акт готов. Разведка §Q5, шаг 3: `0 <= x < ширина`, `0 <= y < высота`.
/// `[ДАН]` `h_house` — 57×77, так что `(999,999)` заведомо снаружи.
#[test]
fn a_cell_outside_the_map_finishes_the_act_at_once() {
    if !corpus_available(&game_dir()) {
        return;
    }
    let (before, after, frames) = a_refusal(
        "strigger d1_offmap = context(h_house,0) : walk(player,999,999).\n",
        "player",
    );
    assert_eq!(before, after);
    assert!(frames <= 5, "акт держал очередь {frames} кадров");
}

/// Боец уже стоит в целевой клетке ⇒ акт готов (шаг 4, `sub_6336F0`). Координата берётся у самого
/// бойца, чтобы тест не зависел от того, где карта его посадила.
#[test]
fn a_body_already_on_the_target_cell_finishes_the_act_at_once() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    // Первый заход — только чтобы узнать, где боец стоит.
    let Some((_assets, scene)) = h_house("counter d1_unused = 0.\n") else {
        return;
    };
    let body = body_of(&scene, "player");
    let hex = scene.population_placements()[body].hex;
    let (x, y) = scene
        .debug_grid()
        .expect("сетка")
        .coords(hex)
        .expect("клетка внутри карты");
    drop(scene);

    let (before, after, frames) = a_refusal(
        &format!("strigger d1_here = context(h_house,0) : walk(player,{x},{y}).\n"),
        "player",
    );
    assert_eq!(before, after);
    assert_eq!(before, hex, "и это та самая клетка, что и была");
    assert!(frames <= 5, "акт держал очередь {frames} кадров");
}

/// Пути нет ⇒ акт готов немедленно, молча, без признака ошибки (шаг 5). Целью берётся клетка,
/// которой сетка `h_house` не даёт пройти — глухая стена по краю карты, `(0,0)`.
#[test]
fn an_unreachable_cell_finishes_the_act_at_once_and_silently() {
    if !corpus_available(&game_dir()) {
        return;
    }
    let (before, after, frames) = a_refusal(
        "strigger d1_nopath = context(h_house,0) : walk(player,0,0).\n",
        "player",
    );
    assert_eq!(before, after, "боец не сдвинулся");
    assert!(frames <= 5, "акт держал очередь {frames} кадров");
}

// ---------------------------------------------------------------------------
// 3. Такты
// ---------------------------------------------------------------------------

/// ⚠️ `start()` и первый `update()` — в РАЗНЫХ кадрах, и акт движения тут не исключение: даже
/// самый быстрый отказ занимает не меньше двух кадров планировщика, потому что решение «активности
/// нет ⇒ готово» принимает `update`, а не `start`.
///
/// Меряется на отказе (он короткий и детерминированный), а разница видна по номеру кадра очереди,
/// а не по количеству прогнанных кадров сцены.
#[test]
fn start_and_the_first_update_of_a_move_are_two_different_frames() {
    if !corpus_available(&game_dir()) {
        return;
    }
    let Some((_assets, mut scene)) =
        h_house("strigger d1_nozone = context(h_house,0) : runz(player,no_such_zone_at_all).\n")
    else {
        return;
    };
    // Первый кадр сцены, в котором очередь уже не пуста: акт СТАРТОВАЛ, но ещё не готов.
    let mut started_at = None;
    for _ in 0..40 {
        run_frames(&mut scene, 1);
        let (started, done) = runtime::peek(|runtime| {
            (
                runtime.queue().head_started(),
                runtime.queue().drained_count(),
            )
        })
        .unwrap_or((false, 0));
        if started_at.is_none() && started && done == 0 {
            started_at = runtime::peek(|runtime| runtime.queue().frame());
        }
        if done > 0 {
            break;
        }
    }
    let started_at = started_at.expect("акт обязан хоть раз побывать «начат, но не готов»");
    let finished_at = runtime::peek(|runtime| runtime.queue().frame()).expect("кампания загружена");
    assert!(
        finished_at > started_at,
        "start и первый update обязаны попасть в разные кадры очереди ({started_at} -> {finished_at})"
    );
}
