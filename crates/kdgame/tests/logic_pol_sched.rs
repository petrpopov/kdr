//! Гейт планировщика актов `PoL::` — задача A4 плана `2026-08-16-script-engine-plan.md`.
//!
//! ⚠️ **Каждый тест здесь прогоняет КАДРЫ.** Ни один не зовёт `start`/`update` у акта напрямую:
//! в оригинале гонщик `sub_5C27D0` — это `if (!isStarted()) start(); else update(dt);`, и тест,
//! который зовёт две половины подряд, меряет то, чего игра не делает никогда. Урок раунда 7:
//! дважды подряд полный `--lib` прошёл правку зелёным, потому что покрыта была формула, а не путь
//! к ней.
//!
//! Что здесь сторожится, по разведке `docs/audit/recon-script-04-acts.md`:
//!
//! * `|` кончается по ПОСЛЕДНЕМУ ребёнку, но считает только тех, у кого `isTerminating()` истинно;
//! * `camfocus` длится ровно 0.5 с (константа `0x682AB4` = `0.5f`), `wait(N)` — N секунд;
//! * `camfollow` не терминирует: он не задерживает `|` и НИКОГДА не заканчивается сам;
//! * `start()` и первый `update()` — в разных кадрах;
//! * очередь верхнего уровня крутит только голову.

use kdgame::logic::alignment::Relation;
use kdgame::logic::pol::act::{ActMap, ActResolver};
use kdgame::logic::pol::ast::Decl;
use kdgame::logic::pol::parse_str;
use kdgame::logic::pol::sched::ActQueue;
use kdgame::logic::pol::world::{MoveGait, MoveTarget, NoWorld, ScriptMove, ScriptWorld};

/// Сколько кадров тест готов ждать, прежде чем признать акт зависшим.
const FRAME_LIMIT: u64 = 4000;

/// Разобрать исходник и собрать реестр именованных актов.
fn acts(source: &str) -> ActMap {
    let script = parse_str(source);
    assert!(
        script.skipped.is_empty(),
        "образец теста не разобрался: {:?}",
        script.skipped
    );
    let mut map = ActMap::new();
    for decl in &script.decls {
        if let Decl::Act(def) = decl {
            map.insert(&def.name, def.action.clone());
        }
    }
    assert!(!map.is_empty(), "в образце нет ни одного именованного акта");
    map
}

/// Очередь с перечисленными актами, в указанном порядке. Ни одного кадра ещё не было.
fn queue(source: &str, names: &[&str]) -> ActQueue {
    let map = acts(source);
    let mut queue = ActQueue::new();
    for name in names {
        let expr = map
            .resolve(name)
            .unwrap_or_else(|| panic!("акт `{name}` не объявлен в образце"));
        queue.push_expr(expr, &map);
    }
    queue
}

/// Крутить кадры, пока очередь не опустеет. Возвращает номер последнего кадра.
///
/// ⚠️ **Мир здесь [`SpyWorld`], а не [`NoWorld`], и это не мелочь.** С задачи D2 `camfocus`
/// резолвит цель, и цель, которую НЕ нашли, откатывает часы акта на пол-секунды назад
/// (`[ДИЗ]` `0x633F02`) — акт кончается на первом же `update`. Значит на пустом мире все
/// длительности ниже стали бы нулевыми, а таблица тактов первой сцены съехала бы на восемь кадров.
/// `SpyWorld` отвечает «тело есть» на любое имя, то есть меряется ветка попадания — та самая, ради
/// которой писались эти числа. Ветка промаха проверяется в `logic_pol_cam.rs`.
fn run_to_empty(queue: &mut ActQueue, dt: f32) -> u64 {
    let mut world = SpyWorld::default();
    while !queue.is_empty() {
        assert!(
            queue.frame() < FRAME_LIMIT,
            "очередь не опустела за {FRAME_LIMIT} кадров: {:?}",
            queue.log().texts()
        );
        queue.tick(dt, &mut world);
    }
    queue.frame()
}

/// Сколько СЕКУНД занял единственный акт очереди, считая от кадра, в котором он стартовал.
///
/// Старт всегда приходится на кадр 1 (очередь наполняется до первого тика), то есть на момент
/// `dt` по часам планировщика — поэтому длительность и меряется от него.
fn seconds_of(source: &str, name: &str, dt: f32) -> f32 {
    let mut queue = queue(source, &[name]);
    run_to_empty(&mut queue, dt);
    queue.time() - dt
}

// ---------------------------------------------------------------------------
// 1. `|` кончается по последнему: camfocus = 0.5 с против wait
// ---------------------------------------------------------------------------

/// ⭐ Мнимое противоречие образца `(camfocus(x) | wait(1))` снимается длительностями: `camfocus`
/// летит ровно 0.5 с, `wait(1)` ждёт 1 с, группа кончается по ПОСЛЕДНЕМУ — за 1 с.
/// А при `wait(0.2)` последним оказывается уже `camfocus`, и та же группа длится 0.5 с.
///
/// Шаг `dt` берётся четырьмя разными значениями, все — точные двоичные дроби: дробный шаг это то
/// место, где `f64` вместо `f32` и накопленная ошибка вычитания видны сразу.
#[test]
fn parallel_ends_with_the_last_terminating_child() {
    const SOURCE: &str = "
        long_wait  = (camfocus(armored_vechicle) | wait(1));
        short_wait = (camfocus(armored_vechicle) | wait(0.2));
        bare_focus = camfocus(armored_vechicle);
    ";
    for dt in [0.5_f32, 0.25, 0.125, 0.015_625] {
        assert_eq!(
            seconds_of(SOURCE, "long_wait", dt),
            1.0,
            "(camfocus | wait(1)) при dt = {dt}"
        );
        assert_eq!(
            seconds_of(SOURCE, "short_wait", dt),
            0.5,
            "(camfocus | wait(0.2)) при dt = {dt}"
        );
        assert_eq!(
            seconds_of(SOURCE, "bare_focus", dt),
            0.5,
            "одинокий camfocus при dt = {dt}"
        );
    }
}

/// `wait(N)` — это N СЕКУНД реального времени, а не ходов и не кадров: одна и та же секунда
/// набирается любым шагом.
#[test]
fn wait_counts_seconds_not_frames() {
    const SOURCE: &str = "
        one   = wait(1);
        two   = wait(2);
        third = wait(0.25);
    ";
    for dt in [0.5_f32, 0.25, 0.125, 0.015_625] {
        assert_eq!(seconds_of(SOURCE, "one", dt), 1.0, "wait(1) при dt = {dt}");
        assert_eq!(seconds_of(SOURCE, "two", dt), 2.0, "wait(2) при dt = {dt}");
    }
    // Шаг крупнее самого ожидания: акт кончается на первом же `update`, лишнего кадра нет.
    assert_eq!(seconds_of(SOURCE, "third", 1.0), 1.0);
}

// ---------------------------------------------------------------------------
// 2. camfollow: не задерживает `|` и не кончается сам
// ---------------------------------------------------------------------------

/// `camfollow` не входит в `total` группы `|` (`isTerminating() == false`), поэтому не задерживает
/// сцену ни на кадр: `(camfollow | wait(1))` длится ровно столько же, сколько `wait(1)` один.
#[test]
fn camfollow_never_holds_a_parallel_up() {
    const SOURCE: &str = "
        follow_and_wait = (camfollow(specops_3) | wait(1));
        just_wait       = wait(1);
    ";
    for dt in [0.5_f32, 0.25, 0.125] {
        assert_eq!(
            seconds_of(SOURCE, "follow_and_wait", dt),
            seconds_of(SOURCE, "just_wait", dt),
            "camfollow добавил времени при dt = {dt}"
        );
        assert_eq!(seconds_of(SOURCE, "follow_and_wait", dt), 1.0);
    }
}

/// ⚠️ **Поправка к постановке задачи.** Одинокий `camfollow` НЕ завершается мгновенно — он не
/// завершается вовсе: `CamFollowAct::isDone` (0x631EA0) возвращает 0 безусловно, а гонщик снимает
/// голову со списка только по `isDone`. Значит `trigger x = … : camfollow(y);` намертво затыкает
/// очередь актов оригинала, и порт обязан вести себя так же.
///
/// В живых данных `camfollow` встречается 7 раз и всегда внутри `|` рядом с завершаемым актом —
/// то есть авторы этой ямы не касались.
#[test]
fn a_lone_camfollow_never_finishes_and_jams_the_queue() {
    const SOURCE: &str = "lone_follow = camfollow(specops_3);";
    let mut queue = queue(SOURCE, &["lone_follow"]);
    for _ in 0..1000 {
        queue.tick(0.25, &mut NoWorld);
    }
    assert_eq!(
        queue.len(),
        1,
        "акт снялся с очереди, хотя не может кончиться"
    );
    assert_eq!(queue.drained_count(), 0, "очередь считает себя опустевшей");
    assert_eq!(
        queue.log().texts(),
        ["camfollow(specops_3)"],
        "заглушка должна отметиться ровно один раз за все 250 секунд"
    );
}

/// `|`, у которого ВСЕ дети незавершаемы, имеет `total == 0` и не кончается никогда — то же
/// `isDone` = `total != 0 && done == total`, только с другой стороны.
#[test]
fn a_parallel_of_only_camfollows_never_finishes() {
    const SOURCE: &str = "two_follows = (camfollow(a) | camfollow(b));";
    let mut queue = queue(SOURCE, &["two_follows"]);
    for _ in 0..200 {
        queue.tick(0.25, &mut NoWorld);
    }
    assert_eq!(queue.len(), 1);
    assert_eq!(queue.log().texts(), ["camfollow(a)", "camfollow(b)"]);
}

// ---------------------------------------------------------------------------
// 3. `&` действительно ждёт
// ---------------------------------------------------------------------------

/// `&` — это ВРЕМЕННА́Я композиция: второй `wait(1)` не начинается, пока не кончился первый.
/// Если бы `&` работал как `|`, вышла бы 1 секунда вместо двух.
#[test]
fn sequential_waits_for_the_previous_act() {
    const SOURCE: &str = "
        two_waits   = wait(1) & wait(1);
        three_waits = wait(1) & wait(1) & wait(1);
        mixed       = wait(1) & (camfocus(x) | wait(1));
    ";
    for dt in [0.5_f32, 0.25, 0.125] {
        assert_eq!(seconds_of(SOURCE, "two_waits", dt), 2.0, "dt = {dt}");
        assert_eq!(seconds_of(SOURCE, "three_waits", dt), 3.0, "dt = {dt}");
        assert_eq!(seconds_of(SOURCE, "mixed", dt), 2.0, "dt = {dt}");
    }
}

/// Гард `sub_633BC0`: последовательность с двумя незавершаемыми детьми не запускается вовсе —
/// `cur = end`, и весь `&` молча считается выполненным. Ни одна заглушка не отмечается.
#[test]
fn the_sequential_guard_drops_a_sequence_that_could_never_finish() {
    const SOURCE: &str = "doomed = camfollow(a) & camfollow(b);";
    let mut queue = queue(SOURCE, &["doomed"]);
    queue.tick(0.25, &mut NoWorld);
    assert!(queue.is_empty(), "гард обязан снять акт в первом же кадре");
    assert!(
        queue.log().is_empty(),
        "ни один ребёнок не должен был стартовать: {:?}",
        queue.log().texts()
    );
}

// ---------------------------------------------------------------------------
// 4. start() и первый update() — в РАЗНЫХ кадрах
// ---------------------------------------------------------------------------

/// Прицельный тест на `if (!isStarted()) start(); else update(dt);`.
///
/// Мгновенный акт занимает ДВА кадра гонщика: в первом он только стартует и ничего не делает, во
/// втором делает своё дело и снимается с очереди. Планировщик, слепивший старт и первый `update`,
/// прошёл бы всё остальное в этом файле и сломался бы ровно здесь.
#[test]
fn start_and_the_first_update_are_two_different_frames() {
    const SOURCE: &str = "one_shot = disappear(controller);";
    let mut queue = queue(SOURCE, &["one_shot"]);

    queue.tick(0.25, &mut NoWorld);
    assert!(queue.head_started(), "первый кадр обязан быть стартом");
    assert!(
        queue.log().is_empty(),
        "в кадре старта акт ничего не делает: {:?}",
        queue.log().texts()
    );
    assert_eq!(queue.len(), 1);

    queue.tick(0.25, &mut NoWorld);
    assert_eq!(queue.log().texts(), ["disappear(controller)"]);
    assert!(queue.is_empty());
    assert_eq!(queue.drained_count(), 1);
}

/// То же самое, но измерением: `dt` кадра, в котором акт СТАРТУЕТ, не попадает в `wait`.
///
/// Первый кадр здесь длиной в 100 секунд. Если бы старт и первый `update` жили в одном кадре,
/// `wait(1)` кончился бы немедленно; вместо этого он отсчитывает свою секунду по кадрам ПОСЛЕ
/// старта.
#[test]
fn the_frame_that_starts_an_act_does_not_feed_its_timer() {
    const SOURCE: &str = "patient = wait(1);";
    let mut queue = queue(SOURCE, &["patient"]);

    queue.tick(100.0, &mut NoWorld);
    assert!(queue.head_started());
    assert_eq!(queue.len(), 1, "стокадровый кадр старта съел ожидание");

    for _ in 0..4 {
        queue.tick(0.25, &mut NoWorld);
    }
    assert!(queue.is_empty());
    assert_eq!(queue.time() - 100.0, 1.0, "ожидание должно быть ровно 1 с");
}

// ---------------------------------------------------------------------------
// 5. крутится только голова очереди
// ---------------------------------------------------------------------------

/// Очередь верхнего уровня — строгая FIFO с ОДНОЙ работающей головой: второй акт не подаёт
/// признаков жизни, пока первый не снят. Два акта верхнего уровня не идут параллельно никогда —
/// параллельность в языке даёт только `|`.
#[test]
fn only_the_head_of_the_queue_runs() {
    const SOURCE: &str = "
        slow = wait(1);
        fast = disappear(controller);
    ";
    let mut queue = queue(SOURCE, &["slow", "fast"]);
    assert_eq!(queue.len(), 2);

    // Кадр 1 — старт `slow`, кадры 2..4 — три четверти его секунды.
    for _ in 0..4 {
        queue.tick(0.25, &mut NoWorld);
    }
    assert_eq!(queue.len(), 2, "`slow` ещё идёт");
    assert_eq!(
        queue.log().texts(),
        ["wait(1)"],
        "`fast` не имел права даже стартовать"
    );

    run_to_empty(&mut queue, 0.25);
    assert_eq!(queue.log().texts(), ["wait(1)", "disappear(controller)"]);
    assert_eq!(
        queue.drained_count(),
        1,
        "очередь опустела ровно один раз, а не после каждого акта"
    );
}

/// Голова, которая не кончается, не пропускает вперёд никого — очередь за одиноким `camfollow`
/// стоит целиком.
#[test]
fn a_jammed_head_blocks_everything_behind_it() {
    const SOURCE: &str = "
        jam  = camfollow(specops_3);
        next = say(specops_1,shturm_start_game_01);
    ";
    let mut queue = queue(SOURCE, &["jam", "next"]);
    for _ in 0..200 {
        queue.tick(0.25, &mut NoWorld);
    }
    assert_eq!(queue.len(), 2);
    assert_eq!(queue.log().texts(), ["camfollow(specops_3)"]);
}

// ---------------------------------------------------------------------------
// 6. потактовый прогон первой сцены игры
// ---------------------------------------------------------------------------

/// `first_scene_act` из `Scripts/acts/__sys.act:45–57` — дословно, включая имя `armored_vechicle`
/// с авторской опечаткой. Вызывается он из
/// `strigger start_game = context(h_house,0) & hero(player) : … & first_scene_act.`, то есть при
/// заходе на первый уровень игры.
const FIRST_SCENE: &str = "
first_scene_act = sscene(
        disappear(controller) & disappear(controller_n) & disappear(controller_w)
      & disappear(controller_w_n) & disappear(patrol_drone)
      & spawnz(armored_vechicle) & spawnz(specops) & spawnz(specops_1)
      & spawnz(specops_2) & spawnz(specops_3)
      & run(specops_2,28,36) & run(specops_3,23,37) & run(specops_1,25,34)
      & (camfocus(armored_vechicle) | wait(1))
      & (camfocus(specops) | wait(1))
      & say(specops_1,shturm_start_game_01) & say(specops_2,shturm_start_game_02)
      & (run(specops_2,27,31) | run(specops_3,24,31) | camfollow(specops_3))
      & say(specops_3,shturm_start_game_03)
      & say(specops_1,shturm_start_game_04)
      & (camfocus(specops_3) | runz(specops_1,loris))
      & qsend(bartolomiu_1,quest_start_task_completed)
      );
";

/// Первая сцена игры по тактам, шаг 0.25 с — эффектов ещё нет, проверяются ПОРЯДОК и МОМЕНТЫ.
///
/// Разбор такт-в-такт — `docs/audit/recon-script-04-acts.md` §4. Читается таблица так:
///
/// * кадр 1 — вход в режим катсцены и `start` первого ребёнка; сама сцена ещё ничего не сделала;
/// * кадры 2..14 — тринадцать мгновенных актов, **ровно по одному в кадр**: пять `disappear`,
///   пять `spawnz`, три `run` (движение здесь заглушка, поэтому мгновенно; с настоящим
///   `MoveActivity` эти три такта растянутся, а порядок останется);
/// * кадры 15 и 19 — две «постановочные» камеры по секунде: `camfocus` отмечается вместе с
///   `wait(1)`, но кончается вдвое раньше, и группу держит `wait`;
/// * кадры 23, 24, 26, 27 — четыре реплики подряд, БЕЗ пауз между ними: `say` мгновенный,
///   `&` его не ждёт;
/// * кадр 25 — совместная пробежка со слежением: оба `run` и `camfollow` стартуют разом, группа
///   кончается по последнему из ДВУХ считаемых детей;
/// * кадр 28 — `camfocus` и `runz` вместе, группу держит `camfocus` со своими 0.5 с;
/// * кадр 30 — `qsend` и в том же кадре выход из режима сцены.
///
/// ⚠️ Расхождение с таблицей разведки, в пользу её же псевдокода: выход из сцены (её такт T23)
/// приходится на ТОТ ЖЕ кадр, в котором закончился внутренний акт, потому что `ScriptSceneAct::
/// update` ставит `done` и снимает замок сразу после `inner->update`. Отдельным кадром это быть
/// не может. По той же причине опустошение очереди (T24) — тоже кадр 30.
#[test]
fn the_first_scene_of_the_game_runs_tick_by_tick() {
    let expected: &[(u64, &str)] = &[
        (1, "sscene(enter)"),
        (2, "disappear(controller)"),
        (3, "disappear(controller_n)"),
        (4, "disappear(controller_w)"),
        (5, "disappear(controller_w_n)"),
        (6, "disappear(patrol_drone)"),
        (7, "spawnz(armored_vechicle)"),
        (8, "spawnz(specops)"),
        (9, "spawnz(specops_1)"),
        (10, "spawnz(specops_2)"),
        (11, "spawnz(specops_3)"),
        (12, "run(specops_2,28,36)"),
        (13, "run(specops_3,23,37)"),
        (14, "run(specops_1,25,34)"),
        (15, "camfocus(armored_vechicle)"),
        (15, "wait(1)"),
        (19, "camfocus(specops)"),
        (19, "wait(1)"),
        (23, "say(specops_1,shturm_start_game_01)"),
        (24, "say(specops_2,shturm_start_game_02)"),
        (25, "run(specops_2,27,31)"),
        (25, "run(specops_3,24,31)"),
        (25, "camfollow(specops_3)"),
        (26, "say(specops_3,shturm_start_game_03)"),
        (27, "say(specops_1,shturm_start_game_04)"),
        (28, "camfocus(specops_3)"),
        (28, "runz(specops_1,loris)"),
        (30, "qsend(bartolomiu_1,quest_start_task_completed)"),
        (30, "sscene(leave)"),
    ];

    let mut queue = queue(FIRST_SCENE, &["first_scene_act"]);
    let last = run_to_empty(&mut queue, 0.25);

    assert_eq!(queue.log().frames(), expected);
    assert_eq!(last, 30, "сцена обязана уложиться ровно в 30 кадров");
    assert_eq!(queue.drained_count(), 1);
}

/// Та же сцена при другом шаге кадра: длительности в СЕКУНДАХ те же, число кадров — нет.
///
/// Две секундные камеры и одна половинная — единственное время в сцене, всё прочее мгновенно, так
/// что сцена длится 2.5 с плюс по кадру на каждый мгновенный такт. Тест сторожит не число, а то,
/// что порядок событий от шага не зависит.
#[test]
fn the_first_scene_keeps_its_order_at_any_frame_step() {
    let mut coarse = queue(FIRST_SCENE, &["first_scene_act"]);
    run_to_empty(&mut coarse, 0.25);
    let coarse_order: Vec<String> = coarse
        .log()
        .texts()
        .iter()
        .map(|text| (*text).to_owned())
        .collect();

    let mut fine = queue(FIRST_SCENE, &["first_scene_act"]);
    run_to_empty(&mut fine, 0.015_625);
    let fine_order: Vec<String> = fine
        .log()
        .texts()
        .iter()
        .map(|text| (*text).to_owned())
        .collect();

    assert_eq!(coarse_order, fine_order);
    assert!(
        fine.frame() > coarse.frame(),
        "мелкий шаг обязан дать больше кадров: {} против {}",
        fine.frame(),
        coarse.frame()
    );
}

// ---------------------------------------------------------------------------
// прочее: ссылки, sscene, конец игры
// ---------------------------------------------------------------------------

/// `REF_ACT` — ссылка на акт, объявленный по имени, возможно в другом файле. Разрешается
/// БЕЗ учёта регистра: оригинал приводит ключ к нижнему регистру (`sub_5C97D0`).
#[test]
fn an_act_reference_runs_the_act_it_names() {
    const SOURCE: &str = "
        outer = say(a,b) & Inner_Act;
        inner_act = qsend(bartolomiu_1,quest_task_completed);
    ";
    let mut queue = queue(SOURCE, &["outer"]);
    run_to_empty(&mut queue, 0.25);
    assert_eq!(
        queue.log().texts(),
        ["say(a,b)", "qsend(bartolomiu_1,quest_task_completed)"]
    );
}

/// Ссылка в никуда не роняет сцену и не исчезает бесследно: акт кончается за кадр, а промах
/// виден вызывающему. Оригинал в этом месте молчит.
#[test]
fn an_unresolved_reference_finishes_instead_of_hanging() {
    const SOURCE: &str = "outer = say(a,b) & no_such_act & say(c,d);";
    let mut queue = queue(SOURCE, &["outer"]);
    run_to_empty(&mut queue, 0.25);
    assert_eq!(queue.log().texts(), ["say(a,b)", "say(c,d)"]);
}

/// `sscene` — декоратор: режим держится ровно столько, сколько идёт внутренний акт, и снимается
/// в том же кадре, в котором тот кончился.
#[test]
fn a_cutscene_wraps_exactly_its_inner_act() {
    const SOURCE: &str = "scene = sscene(wait(1) & say(a,b));";
    let mut queue = queue(SOURCE, &["scene"]);
    run_to_empty(&mut queue, 0.25);
    assert_eq!(
        queue.log().frames(),
        [
            (1, "sscene(enter)"),
            (2, "wait(1)"),
            (6, "say(a,b)"),
            (6, "sscene(leave)"),
        ]
    );
}

/// `isGameEnding` — десятый слот, истинный только у `wingame`/`loosegame`. Пока его никто не
/// читает, но очередь его показывает: конец кампании ставится именно так.
#[test]
fn only_wingame_reports_that_it_ends_the_game() {
    const SOURCE: &str = "
        victory = wingame;
        ordinary = say(a,b);
    ";
    let mut winner = queue(SOURCE, &["victory"]);
    winner.tick(0.25, &mut NoWorld);
    assert!(winner.head_ends_game());

    let mut plain = queue(SOURCE, &["ordinary"]);
    plain.tick(0.25, &mut NoWorld);
    assert!(!plain.head_ends_game());
}

// ---------------------------------------------------------------------------
// C0/C3: мир доходит до акта — и его зовут ровно глаголы кампании
// ---------------------------------------------------------------------------

/// Мир-шпион: записывает имя КАЖДОГО вызванного метода и больше ничего не делает.
///
/// Задача C0 проложила провод: `ScriptWorld` идёт от `GameScene::pump_campaign` через
/// `PolRuntime::tick` и `ActQueue::tick` в `ActCtx`
/// (`docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`, решения 1 и 2).
/// Задача C3 первой начала им пользоваться — из глаголов кампании.
#[derive(Debug, Default)]
struct SpyWorld {
    calls: Vec<&'static str>,
}

impl ScriptWorld for SpyWorld {
    fn spawn_by_sys_id(&mut self, _sys_id: &str) -> usize {
        self.calls.push("spawn_by_sys_id");
        0
    }

    fn disappear(&mut self, _sys_id: &str) -> usize {
        self.calls.push("disappear");
        0
    }

    fn destruct(&mut self, _name: &str) {
        self.calls.push("destruct");
    }

    fn door(&mut self, _name: &str, _open: bool) -> f32 {
        self.calls.push("door");
        0.0
    }

    fn squad_size(&self) -> usize {
        0
    }

    fn grant_experience(&mut self, _per_member: &[i32]) {
        self.calls.push("grant_experience");
    }

    fn give(&mut self, _item: &str, _to: Option<&str>) {
        self.calls.push("give");
    }

    fn give_money(&mut self, _amount: i32) {
        self.calls.push("give_money");
    }

    fn set_alignment(&mut self, _a: &str, _b: &str, _relation: Relation) {
        self.calls.push("set_alignment");
    }

    fn roster_set(&mut self, _sys_id: &str, _allowed: bool) {
        self.calls.push("roster_set");
    }

    fn squad_add(&mut self, _sys_id: &str) -> bool {
        self.calls.push("squad_add");
        false
    }

    fn squad_remove(&mut self, _sys_id: &str) -> bool {
        self.calls.push("squad_remove");
        false
    }

    fn refresh_exit_mask(&mut self) {
        self.calls.push("refresh_exit_mask");
    }

    fn request_level(&mut self, _destination: &str) {
        self.calls.push("request_level");
    }

    fn play_movie(&mut self, _name: &str) {
        self.calls.push("play_movie");
    }

    fn end_game(&mut self, _win: bool) {
        self.calls.push("end_game");
    }

    /// ⭐ D1. Шпион отвечает «пошёл, тело 0» ровно ОДИН раз на вызов и тут же — что тот, кто
    /// «пошёл», уже стоит: так акт движения проходит ОБЕ свои половины (запрос и завершение с
    /// возвратом параметров) за те же два кадра, что и любой другой глагол, и очередь в тесте
    /// не зависает.
    fn script_move(
        &mut self,
        _sys_id: &str,
        _target: kdgame::logic::pol::world::MoveTarget<'_>,
        _gait: kdgame::logic::pol::world::MoveGait,
    ) -> Option<kdgame::logic::pol::world::ScriptMove> {
        self.calls.push("script_move");
        Some(kdgame::logic::pol::world::ScriptMove {
            body: 0,
            // ⭐ `R4e`: номерок прогулки ≙ указатель `act+68` оригинала. Шпион держит один
            // номерок на все свои ответы — прогулка у него ровно одна, и сверять его тут не с
            // чем: сверяет его настоящий мир (`GameScene::script_move_tickets`).
            ticket: 1,
            saved_gait: kdgame::logic::movepoints::Gait::Walk,
            saved_stance: kdgame::logic::movepoints::Stance::SimpleStand,
        })
    }

    /// `&self` — как и `squad_size`, шпион его записать не может; см. оговорку у теста ниже.
    fn script_move_running(&self, _body: usize) -> bool {
        false
    }

    fn script_move_finish(&mut self, _handle: kdgame::logic::pol::world::ScriptMove) {
        self.calls.push("script_move_finish");
    }

    /// ⭐ D2. Шпион отвечает «тело есть» на ЛЮБОЕ имя, чтобы `camfocus` дошёл до камеры первым же
    /// способом — иначе сторож ниже проверял бы ветку промаха, а не провод.
    ///
    /// Лукапы `&self`, записать их шпион не может (та же причина, что у `squad_size`); что порядок
    /// трёх способов именно такой, доказывает `logic_pol_cam.rs`.
    fn entity_position(&self, _sys_id: &str) -> Option<[f32; 3]> {
        Some([1.0, 2.0, 3.0])
    }

    fn object_position(&self, _name: &str) -> Option<[f32; 3]> {
        None
    }

    fn camera_move_to(&mut self, _point: [f32; 3], _seconds: f32) {
        self.calls.push("camera_move_to");
    }

    /// ⚠️ Как и `squad_size`, берёт `&self` — шпион записать его не может. Что ворота действительно
    /// спрашивают у мира, доказывает `logic_pol_scene.rs`.
    fn scene_gate_open(&self) -> bool {
        true
    }

    fn enter_scene_mode(&mut self) {
        self.calls.push("enter_scene_mode");
    }

    fn leave_scene_mode(&mut self) {
        self.calls.push("leave_scene_mode");
    }

    /// E1: у шпиона нет ни экрана, ни сущностей — говорить некому, и акт кончается в своём первом
    /// `update`, как у оригинала с ненайденным `sys_name`. Настоящее окно меряет [`TalkingWorld`].
    fn say_show(&mut self, _who: &str, _phrase_key: &str) -> bool {
        self.calls.push("say_show");
        false
    }

    fn say_window_open(&self) -> bool {
        false
    }

    fn say_finish(&mut self) {
        self.calls.push("say_finish");
    }
}

/// Мир ДОХОДИТ до тела акта, и его зовут ровно те глаголы, которые уже оживлены.
///
/// Тест сторожит обе половины шва разом и остаётся границей между «провод» и «эффект»:
///
/// * провод есть — цепочка `ActQueue::tick(dt, world)` → `ActCtx` крутится с ЧУЖИМ миром,
///   не только с [`NoWorld`];
/// * граница «провод/эффект» видна поимённо, и порядок вызовов повторяет порядок глаголов в
///   `&`-цепочке.
///
/// После слияния C1, C2 и C3 в мир уходят ВСЕ шестнадцать глаголов сессии C. Три места, где
/// вызовов не столько же, сколько глаголов, и каждое — факт оригинала, а не случайность:
///
/// * `force_add_hero` даёт ДВА вызова, и порядок не косметика: `roster_set` идёт ПЕРЕД
///   `squad_add`, потому что вступление (`sub_5C62E0`) спрашивает ростер (`sub_5CA0A0`) и
///   отказывает имени, которого там нет. Переставить их местами — сломать все двенадцать живых
///   `force_add_hero`;
/// * `remove_hero` без `force_` ростера не трогает — один вызов;
/// * `enable_level`/`disable_level` дают по пересчёту маски зон каждый (вторая половина
///   `sub_549CF0`), а `wingame` зовёт мир **вторым тактом** акта, а не первым.
///
/// ⚠️ `squad_size` в списке нет намеренно: метод берёт `&self`, шпион его записать не может.
/// Что размер отряда действительно спрашивается у мира, доказывает `logic_pol_world.rs`
/// (`the_squad_size_comes_from_the_world`).
///
/// ⭐ Задачи D1 и D2 дописали строку про «вызовов не столько же, сколько глаголов», каждая свою.
///
/// * `run`/`runz` (D1) — первые ДЛИТЕЛЬНЫЕ глаголы, у которых мир зовётся ДВАЖДЫ и в разных
///   тактах: `script_move` из `start` (кадр `n`), `script_move_finish` из того `update`, в котором
///   ходьба кончилась (`0x633AB0`: сначала `isRunning()`, потом возврат сохранённых параметров,
///   потом `done = 1`). Между ними стоит `script_move_running`, которого в списке нет по той же
///   причине, что и `squad_size` — метод берёт `&self`;
/// * `camfocus` (D2) наводит камеру из `start` (`0x633ED8`/`0x633EE5`), то есть в кадре, где
///   предыдущий акт цепочки только что закончился, — раньше собственной записи в журнал;
/// * `camfollow` (D2) наводит из `update`, зато КАЖДЫЙ кадр; здесь он живёт ровно один кадр,
///   потому что группу закрывает `wait(0.25)` — сам он не кончается никогда.
///
/// Лукапы (`entity_position`/`object_position`) в списке отсутствуют по той же причине, что и
/// `squad_size`: они берут `&self`. Их порядок сторожит `logic_pol_cam.rs`.
///
/// ⚠️ Тест обязан краснеть на каждой задаче, которая подключает глагол — это и есть его смысл.
/// C1, C2, C3, D1 и D2 свои строки вписали; задаче C4 менять его НЕ пришлось: она дала миру
/// настоящее тело, а не новые вызовы.
#[test]
fn the_world_is_touched_only_by_the_verbs_that_are_already_alive() {
    const SOURCE: &str = "
        world_verbs =
            disappear(controller) &
            spawnz(specops) &
            destruct(barrel) &
            open(gate) &
            close(gate) &
            exp(200) &
            money(50) &
            give(pistol) &
            alignment(bar_guard,player,enemy) &
            force_add_hero(loris) &
            remove_hero(loris) &
            enable_level(plaza) &
            disable_level(sewer) &
            movie(intro) &
            level(china_town) &
            run(specops_2,27,31) &
            runz(player,hacker_leave) &
            camfocus(bartolomiu) &
            (camfollow(specops_3) | wait(0.25)) &
            wingame;
    ";

    let mut queue = queue(SOURCE, &["world_verbs"]);
    let mut spy = SpyWorld::default();
    while !queue.is_empty() {
        assert!(
            queue.frame() < FRAME_LIMIT,
            "очередь не опустела за {FRAME_LIMIT} кадров: {:?}",
            queue.log().texts()
        );
        queue.tick(0.25, &mut spy);
    }

    assert_eq!(
        queue.log().texts(),
        [
            "disappear(controller)",
            "spawnz(specops)",
            "destruct(barrel)",
            "open(gate)",
            "close(gate)",
            "exp(200)",
            "money(50)",
            "give(pistol)",
            "alignment(bar_guard,player,enemy)",
            "force_add_hero(loris)",
            "remove_hero(loris)",
            "enable_level(plaza)",
            "disable_level(sewer)",
            "movie(intro)",
            "level(china_town)",
            "run(specops_2,27,31)",
            "runz(player,hacker_leave)",
            "camfocus(bartolomiu)",
            "camfollow(specops_3)",
            "wait(0.25)",
            "wingame",
        ],
        "журнал актов от оживления глаголов не меняется: он пишется до эффекта"
    );
    assert_eq!(
        spy.calls,
        [
            "disappear",          // disappear(controller)  C2
            "spawn_by_sys_id",    // spawnz(specops)        C2
            "destruct",           // destruct(barrel)       C2
            "door",               // open(gate)             C2, из start
            "door",               // close(gate)            C2, из start
            "grant_experience",   // exp(200)               C1
            "give_money",         // money(50)              C1
            "give",               // give(pistol)           C1
            "set_alignment",      // alignment(...)         C1
            "roster_set",         // force_add_hero(loris)  C2, ПЕРЕД вступлением
            "squad_add",          // force_add_hero(loris)  C2
            "roster_set",         // remove_hero(loris)     V1: ветка «убрать» несёт ТОТ ЖЕ гейт +9
            "squad_remove",       // remove_hero(loris)     C2
            "refresh_exit_mask",  // enable_level(plaza)    C3
            "refresh_exit_mask",  // disable_level(sewer)   C3
            "play_movie",         // movie(intro)           C3
            "request_level",      // level(china_town)      C3
            "script_move",        // run(specops_2,27,31)   D1, из start
            "script_move_finish", // ...и из update, когда ходьба кончилась
            "script_move",        // runz(player,hacker_leave) D1
            "script_move_finish",
            "camera_move_to", // camfocus(bartolomiu)   D2, из start
            "camera_move_to", // camfollow(specops_3)   D2, из update, раз в кадр
            "end_game",       // wingame                C3, вторым тактом
        ],
        "в мир ушёл не тот набор вызовов, который подключён"
    );
}

// ---------------------------------------------------------------------------
// ⭐ E1: модальная реплика замораживает очередь, а её время достаётся следующему акту
// ---------------------------------------------------------------------------

/// Мир с НАСТОЯЩИМ окном: открывается по `say_show`, закрывается снаружи, как это делает игрок.
///
/// Здесь мерится арифметика планировщика, а не сцена: что при открытом окне не двигаются ни
/// часы, ни номер кадра, ни очередь, и что накопленное время уходит в `dt` следующего акта
/// целиком (`docs/audit/recon-script-10-say-and-modality.md` §2.3).
#[derive(Debug, Default)]
struct TalkingWorld {
    open: bool,
    shown: Vec<String>,
    finished: usize,
}

impl ScriptWorld for TalkingWorld {
    fn spawn_by_sys_id(&mut self, _sys_id: &str) -> usize {
        0
    }
    fn disappear(&mut self, _sys_id: &str) -> usize {
        0
    }
    fn destruct(&mut self, _name: &str) {}
    fn door(&mut self, _name: &str, _open: bool) -> f32 {
        0.0
    }
    fn squad_size(&self) -> usize {
        0
    }
    fn grant_experience(&mut self, _per_member: &[i32]) {}
    fn give(&mut self, _item: &str, _to: Option<&str>) {}
    fn give_money(&mut self, _amount: i32) {}
    fn set_alignment(&mut self, _a: &str, _b: &str, _relation: Relation) {}
    fn roster_set(&mut self, _sys_id: &str, _allowed: bool) {}
    fn squad_add(&mut self, _sys_id: &str) -> bool {
        false
    }
    fn squad_remove(&mut self, _sys_id: &str) -> bool {
        false
    }
    fn refresh_exit_mask(&mut self) {}
    fn request_level(&mut self, _destination: &str) {}
    fn play_movie(&mut self, _name: &str) {}
    fn end_game(&mut self, _win: bool) {}
    fn entity_position(&self, _sys_id: &str) -> Option<[f32; 3]> {
        None
    }
    fn object_position(&self, _name: &str) -> Option<[f32; 3]> {
        None
    }
    fn camera_move_to(&mut self, _point: [f32; 3], _seconds: f32) {}
    fn script_move(
        &mut self,
        _sys_id: &str,
        _target: MoveTarget<'_>,
        _gait: MoveGait,
    ) -> Option<ScriptMove> {
        None
    }
    fn script_move_running(&self, _body: usize) -> bool {
        false
    }
    fn script_move_finish(&mut self, _handle: ScriptMove) {}
    fn scene_gate_open(&self) -> bool {
        true
    }
    fn enter_scene_mode(&mut self) {}
    fn leave_scene_mode(&mut self) {}

    fn say_show(&mut self, who: &str, phrase_key: &str) -> bool {
        self.shown.push(format!("{who}/{phrase_key}"));
        self.open = true;
        true
    }

    fn say_window_open(&self) -> bool {
        self.open
    }

    fn say_finish(&mut self) {
        self.finished += 1;
    }
}

/// ⭐ **Пока окно открыто, планировщик стоит целиком: ни кадра, ни секунды, ни следующего акта.**
///
/// `[ДИЗ]` `sub_5C27D0` держит реентрантный замок `+8` на всё время вложенного цикла `0x4AEB40`,
/// и кадровая функция `sub_46B900` спрашивает этот замок ПЕРВЫМ (`0x46BAD2`). То есть ни один акт
/// не тикается, сколько бы кадров ни прокрутило окно.
#[test]
fn an_open_line_freezes_the_frame_counter_the_clock_and_the_queue() {
    let mut queue = queue(
        "line_act = say(bartolomiu,bartolomiu_1_start) & wait(3) & inc(after);",
        &["line_act"],
    );
    let mut world = TalkingWorld::default();
    // Кадр 1 — `start` цепочки, кадр 2 — первый `update`, он и открывает окно.
    queue.tick(0.25, &mut world);
    queue.tick(0.25, &mut world);
    assert_eq!(world.shown, ["bartolomiu/bartolomiu_1_start"]);
    assert!(queue.is_held(), "окно открыто -> очередь держат");
    let (frame, time) = (queue.frame(), queue.time());

    // Двадцать кадров по четверти секунды — пять секунд чтения.
    for _ in 0..20 {
        queue.tick(0.25, &mut world);
    }
    assert_eq!(queue.frame(), frame, "номер кадра планировщика не растёт");
    assert!(
        (queue.time() - time).abs() < f32::EPSILON,
        "часы планировщика стоят: у оригинала их двигает вход в тик, а входа нет"
    );
    assert!(
        (queue.carried_seconds() - 5.0).abs() < 1e-3,
        "накоплено {} с вместо пяти",
        queue.carried_seconds()
    );
    assert_eq!(world.finished, 0, "уборка ещё не наступила");
    assert_eq!(
        queue.log().texts(),
        ["say(bartolomiu,bartolomiu_1_start)"],
        "следующие акты цепочки под окном не выполняются"
    );

    // Игрок нажал.
    world.open = false;
    queue.tick(0.25, &mut world);
    assert_eq!(world.finished, 1, "уборка ровно один раз");
    assert!(!queue.is_held());

    // ⭐ И следующий кадр получает всё накопленное время: `wait(3)` съеден.
    queue.tick(0.25, &mut world);
    assert_eq!(
        queue.log().texts(),
        ["say(bartolomiu,bartolomiu_1_start)", "wait(3)"],
        "wait стартовал в кадре закрытия и отработал в следующем"
    );
    queue.tick(0.25, &mut world);
    assert_eq!(
        queue.log().texts(),
        [
            "say(bartolomiu,bartolomiu_1_start)",
            "wait(3)",
            "inc(after)"
        ],
        "трёхсекундная пауза обязана быть съедена пятью секундами чтения"
    );
}

/// Обратная сторона: короткий показ съедает только свою долю, остаток `wait` отрабатывается.
#[test]
fn a_short_line_leaves_the_rest_of_the_wait_alone() {
    let mut queue = queue(
        "line_act = say(job,job_talk) & wait(3) & inc(after);",
        &["line_act"],
    );
    let mut world = TalkingWorld::default();
    queue.tick(0.25, &mut world);
    queue.tick(0.25, &mut world);
    assert!(queue.is_held());
    // Полсекунды чтения.
    queue.tick(0.25, &mut world);
    queue.tick(0.25, &mut world);
    world.open = false;
    // Кадр закрытия + кадр `wait`: 0.5 накопленных + 0.25 = 0.75 из трёх.
    queue.tick(0.25, &mut world);
    queue.tick(0.25, &mut world);
    assert_eq!(
        queue.log().texts(),
        ["say(job,job_talk)", "wait(3)"],
        "пауза ещё идёт"
    );
    for _ in 0..12 {
        queue.tick(0.25, &mut world);
    }
    assert_eq!(
        queue.log().texts(),
        ["say(job,job_talk)", "wait(3)", "inc(after)"],
        "и кончается своим чередом"
    );
}
