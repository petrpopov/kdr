//! Гейт кампании — задача C3 раунда «скриптовый движок, сессия C».
//!
//! Разбор оригинала: `docs/audit/recon-script-06-campaign.md` (слоты 2/3/4/7/8/9/10/11 спавнера
//! `dword_70FD74`) и `docs/audit/recon-script-09-spawn-phase-and-scripted-spawn.md` §3.2 (сброс
//! фазы). Контракт шва: `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md` §3.
//!
//! ⚠️ **Каждый глагол здесь гоняется КАДРАМИ через `ActQueue`.** Ни один тест не зовёт
//! `act_campaign::perform` и не дёргает `Campaign` там, где действие делает скрипт: реестр
//! повторяющихся ошибок `docs/REGLAMENT.md` №9 — «тест покрыл формулу, а не путь до неё». Прямыми
//! вызовами здесь ходят только загрузка уровня (`Campaign::enter_level` — её проводит задача C4)
//! и чтение результата.
//!
//! Что сторожится:
//!
//! * ⭐ флага «уровень доступен» нет — есть СПИСОК ЗАПРЕЩЁННЫХ, и на новой игре он пуст;
//! * `disable_level(X)` закрывает выход, `enable_level(X)` открывает — на настоящей `levels.txt`;
//! * фаза живёт внутри эпизода: переживает смену уровня и обнуляется при смене эпизода;
//! * `wingame` завершается ВТОРЫМ тактом, а не первым;
//! * `level(X)` не проходит ни одной проверки и увозит куда сказано;
//! * золотая таблица `oracle/gold/level_gates.tsv` — все 59 уровней, все 8 слотов каждого.

use kdgame::logic::alignment::Relation;
use kdgame::logic::campaign::{self, Campaign};
use kdgame::logic::levels::{LevelTable, SLOTS};
use kdgame::logic::pol::act::{ActMap, ActResolver};
use kdgame::logic::pol::ast::Decl;
use kdgame::logic::pol::parse_str;
use kdgame::logic::pol::sched::ActQueue;
use kdgame::logic::pol::world::ScriptWorld;
use kdgame::shell::Assets;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Сколько кадров тест готов ждать, прежде чем признать акт зависшим.
const FRAME_LIMIT: u64 = 4000;

// ---------------------------------------------------------------------------
// мир-шпион и прогон кадрами
// ---------------------------------------------------------------------------

/// Мир, который только записывает, чем его тронули. Уровня за ним нет — это задача C4.
#[derive(Debug, Default)]
struct SpyWorld {
    /// Имена вызванных методов, по порядку.
    calls: Vec<&'static str>,
    /// Аргументы `request_level`.
    requested: Vec<String>,
    /// Аргументы `play_movie`.
    movies: Vec<String>,
    /// Аргументы `end_game`.
    ended: Vec<bool>,
}

impl SpyWorld {
    /// Сколько раз пересчитывалась маска зон выхода — вторая половина `sub_549CF0`.
    fn refreshes(&self) -> usize {
        self.calls
            .iter()
            .filter(|c| **c == "refresh_exit_mask")
            .count()
    }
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

    fn request_level(&mut self, destination: &str) {
        self.calls.push("request_level");
        self.requested.push(destination.to_owned());
    }

    fn play_movie(&mut self, name: &str) {
        self.calls.push("play_movie");
        self.movies.push(name.to_owned());
    }

    fn end_game(&mut self, win: bool) {
        self.calls.push("end_game");
        self.ended.push(win);
    }

    /// D2: кампанийные глаголы камеры не трогают — мир без тел и объектов.
    fn entity_position(&self, _sys_id: &str) -> Option<[f32; 3]> {
        None
    }

    fn object_position(&self, _name: &str) -> Option<[f32; 3]> {
        None
    }

    fn camera_move_to(&mut self, _point: [f32; 3], _seconds: f32) {
        self.calls.push("camera_move_to");
    }

    /// D1 к задаче C3 отношения не имеет: «никто не пошёл», акт движения кончается на первом
    /// же `update`.
    fn script_move(
        &mut self,
        _sys_id: &str,
        _target: kdgame::logic::pol::world::MoveTarget<'_>,
        _gait: kdgame::logic::pol::world::MoveGait,
    ) -> Option<kdgame::logic::pol::world::ScriptMove> {
        self.calls.push("script_move");
        None
    }

    fn script_move_running(&self, _body: usize) -> bool {
        false
    }

    fn script_move_finish(&mut self, _handle: kdgame::logic::pol::world::ScriptMove) {
        self.calls.push("script_move_finish");
    }

    fn scene_gate_open(&self) -> bool {
        true
    }

    fn enter_scene_mode(&mut self) {
        self.calls.push("enter_scene_mode");
    }

    fn leave_scene_mode(&mut self) {
        self.calls.push("leave_scene_mode");
    }

    /// E1: шпиону говорить нечем — ни экрана, ни сущностей у него нет, и `say` кончается в своём
    /// первом `update`, как у оригинала с ненайденным `sys_name`.
    fn say_show(&mut self, _who: &str, _phrase_key: &str) -> bool {
        false
    }

    fn say_window_open(&self) -> bool {
        false
    }

    fn say_finish(&mut self) {}

    fn take_spoken(&mut self) -> Vec<String> {
        Vec::new()
    }
}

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
    map
}

/// Очередь с одним актом из образца.
fn queue(source: &str, name: &str) -> ActQueue {
    let map = acts(source);
    let expr = map
        .resolve(name)
        .unwrap_or_else(|| panic!("акт `{name}` не объявлен в образце"));
    let mut queue = ActQueue::new();
    queue.push_expr(expr, &map);
    queue
}

/// Прогнать акт КАДРАМИ до конца и вернуть, чем он тронул мир.
fn run(source: &str, name: &str) -> (SpyWorld, ActQueue) {
    let mut queue = queue(source, name);
    let mut world = SpyWorld::default();
    while !queue.is_empty() {
        assert!(
            queue.frame() < FRAME_LIMIT,
            "очередь не опустела за {FRAME_LIMIT} кадров: {:?}",
            queue.log().texts()
        );
        queue.tick(0.25, &mut world);
    }
    (world, queue)
}

// ---------------------------------------------------------------------------
// шипнутые данные
// ---------------------------------------------------------------------------

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_scripts/Scripts/levels.txt")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Scripts/levels.txt"
    );
    there
}

/// Настоящая `Scripts/levels.txt` игры.
fn shipped_levels(base: &Path) -> LevelTable {
    LevelTable::load(&Assets::new(base.to_path_buf())).expect("шипнутая levels.txt")
}

/// Золотая таблица `oracle/gold/level_gates.tsv`, снятая `tools/gen_gold_level_gates.py`.
fn gold() -> Vec<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("oracle/gold/level_gates.tsv");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("нет золотой таблицы {path:?}: {err}"));
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .skip(1)
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

// ---------------------------------------------------------------------------
// 1. золотая таблица выходов
// ---------------------------------------------------------------------------

/// ⭐ Оракул: по каждому уровню `levels.txt` и каждому из восьми слотов порт обязан дать тот же
/// ответ, что и золотая таблица, снятая независимо (python по тем же данным).
///
/// Список запретов пуст — это состояние НОВОЙ ИГРЫ, и именно оно доказывает главный ответ
/// разведки: «на старте открыт каждый выход, который назван в `levels.txt`»
/// (`recon-script-06` §4.1).
///
/// ⛔ Числа править нельзя: если порт разошёлся — разошёлся порт.
#[test]
fn every_exit_of_every_level_matches_the_golden_table() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("нет установки игры — оракул выходов пропущен");
        return;
    }
    campaign::reset();
    let levels = shipped_levels(&base);
    let rows = gold();
    assert_eq!(rows.len(), 59 * SLOTS, "в золотой таблице не 59 уровней");

    let mut checked = 0;
    let mut open = 0;
    for row in &rows {
        let (level, episode, slot, destination, is_open) = (
            row[0].as_str(),
            row[1].parse::<i32>().expect("episode"),
            row[2].parse::<usize>().expect("slot"),
            row[3].as_str(),
            row[4] == "1",
        );
        campaign::with(|campaign| {
            campaign.enter_level(level, &levels);
            assert_eq!(
                campaign.episode(),
                episode,
                "эпизод уровня {level} разошёлся с таблицей"
            );
            let answer = campaign.query_exit(1 << (slot - 1));
            if is_open {
                assert_eq!(
                    answer.as_deref(),
                    Some(destination),
                    "{level}: слот {slot} обязан вести на {destination}"
                );
            } else {
                assert_eq!(answer, None, "{level}: слот {slot} обязан быть закрыт");
            }
        });
        checked += 1;
        open += usize::from(is_open);
    }
    assert_eq!(checked, 59 * SLOTS);
    assert_eq!(open, 100, "открытых выходов на новой игре должно быть 100");
    campaign::reset();
}

/// Проверка целостности данных из той же §5 п.1 разведки: для каждой пары `(L, exit_i = M)` у `M`
/// обязана быть колонка `entry_j`, равная `L`. На ней ловятся опечатки таблицы.
///
/// Семь переходов её не проходят, и это не опечатки, а односторонние шлюзы: три из `lift_temp`,
/// три из `hall_temp` и один из `spaceport_temp` — карты-переходники, с которых ролик увозит
/// игрока в следующий эпизод и на которые не возвращаются.
#[test]
fn every_exit_has_a_matching_entry_except_the_one_way_stubs() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("нет установки игры — проверка целостности пропущена");
        return;
    }
    let levels = shipped_levels(&base);
    let mut one_way: Vec<String> = Vec::new();
    let mut gold_one_way: Vec<String> = Vec::new();

    for level in &levels.levels {
        for (slot, exit) in level.exits.iter().enumerate() {
            let Some(destination) = exit else { continue };
            let reciprocal = levels.get(destination).is_some_and(|target| {
                target
                    .entries
                    .iter()
                    .flatten()
                    .any(|entry| entry.eq_ignore_ascii_case(&level.name))
            });
            if !reciprocal {
                one_way.push(format!("{}.exit_{} -> {destination}", level.name, slot + 1));
            }
        }
    }
    for row in gold() {
        if row[5] == "0" {
            gold_one_way.push(format!("{}.exit_{} -> {}", row[0], row[2], row[3]));
        }
    }
    one_way.sort();
    gold_one_way.sort();
    assert_eq!(
        one_way, gold_one_way,
        "порт и голден расходятся в опечатках"
    );
    assert_eq!(
        one_way.len(),
        7,
        "односторонних переходов должно быть ровно семь: {one_way:?}"
    );
    assert!(
        one_way.iter().all(|entry| entry.contains("_temp.")),
        "односторонним имеет право быть только переходник: {one_way:?}"
    );
}

/// Голдены разбиения на эпизоды, названные разведкой поимённо (`recon-script-06` §5 п.2).
#[test]
fn the_four_episodes_start_where_the_recon_says() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("нет установки игры — эпизоды пропущены");
        return;
    }
    campaign::reset();
    let levels = shipped_levels(&base);
    for (level, episode) in [("h_house", 0), ("prison", 1), ("hall", 2), ("dock", 3)] {
        campaign::with(|campaign| {
            campaign.enter_level(level, &levels);
            assert_eq!(campaign.episode(), episode, "эпизод {level}");
        });
    }
    campaign::reset();
}

// ---------------------------------------------------------------------------
// 2. ⭐ шлюз монорельса: disable_level закрывает, enable_level открывает
// ---------------------------------------------------------------------------

/// `[ДАН]` Правые части двух настоящих триггеров `Scripts/acts/_monorail.act`, дословно:
///
/// ```text
/// trigger giga_close_exits = context(gigamarket) & monorail_turns = 2 :
///     (open(train_11) | open(train_12)) & disable_level(police_dept) & disable_level(suburbia).
/// trigger clear_monorail_turns_a = on_leave_level(...) :
///     reset(monorail_turns) & enable_level(gigamarket) & enable_level(police_dept).
/// ```
const MONORAIL: &str = "
    giga_close_exits = (open(train_11) | open(train_12))
        & disable_level(police_dept) & disable_level(suburbia);
    giga_open_exits = enable_level(police_dept) & enable_level(suburbia);
";

/// ⭐ Приёмка первой половины задачи: шлюз монорельса действительно закрывает и открывает выходы
/// гигамаркета, и делает это на НАСТОЯЩЕЙ `levels.txt`.
///
/// `[ДАН]` У `gigamarket` восемь слотов, из них `exit_4 = police_dept` и `exit_5 = suburbia` —
/// ровно те два уровня, которые гасит `giga_close_exits`. Остальные четыре выхода
/// (`prison`, `lift`, `bar`, `hall_temp`) обязаны остаться открытыми: закрывается ЦЕЛЕВОЙ УРОВЕНЬ,
/// а не зона.
#[test]
fn the_monorail_airlock_shuts_and_reopens_the_exits_of_gigamarket() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("нет установки игры — шлюз монорельса пропущен");
        return;
    }
    campaign::reset();
    let levels = shipped_levels(&base);
    campaign::with(|campaign| campaign.enter_level("gigamarket", &levels));

    let police = 1 << 3;
    let suburbia = 1 << 4;
    let prison = 1 << 0;
    let open = |mask: u32| campaign::peek(|campaign| campaign.query_exit(mask)).flatten();

    assert_eq!(open(police).as_deref(), Some("police_dept"));
    assert_eq!(open(suburbia).as_deref(), Some("suburbia"));

    let (world, queue) = run(MONORAIL, "giga_close_exits");
    assert_eq!(
        queue.log().texts(),
        [
            "open(train_11)",
            "open(train_12)",
            "disable_level(police_dept)",
            "disable_level(suburbia)",
        ]
    );
    assert_eq!(
        world.refreshes(),
        2,
        "⚠️ вторая половина sub_549CF0 обязана идти за каждым запретом, иначе шлюз \
         не сработает в тот же ход"
    );
    assert_eq!(open(police), None, "police_dept обязан закрыться");
    assert_eq!(open(suburbia), None, "suburbia обязана закрыться");
    assert_eq!(
        open(prison).as_deref(),
        Some("prison"),
        "закрылся выход, которого никто не запрещал"
    );
    assert_eq!(
        campaign::peek(|campaign| campaign.blocked().to_vec()).unwrap(),
        ["police_dept", "suburbia"],
        "список запрещённых уровней собран не так"
    );

    let (world, _) = run(MONORAIL, "giga_open_exits");
    assert_eq!(world.refreshes(), 2);
    assert_eq!(open(police).as_deref(), Some("police_dept"));
    assert_eq!(open(suburbia).as_deref(), Some("suburbia"));
    assert!(campaign::peek(|campaign| campaign.blocked().is_empty()).unwrap());
    campaign::reset();
}

/// Запрет переживает смену уровня: `__sys.act:591` гасит `spaceport` на `hall`, и с любой другой
/// карты эпизода космопорт остаётся закрытым.
///
/// `[ДАН]` `strigger start_skycity = context(hall,0) : addrec(quest_hacker_31q,…)
/// & disable_level(spaceport).` — единственный `disable_level`, срабатывающий по ходу сюжета.
#[test]
fn a_forbidden_level_stays_forbidden_after_a_level_change() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("нет установки игры — запрет через уровень пропущен");
        return;
    }
    campaign::reset();
    let levels = shipped_levels(&base);
    campaign::with(|campaign| campaign.enter_level("hall", &levels));

    run("start_skycity = disable_level(spaceport);", "start_skycity");
    assert!(campaign::peek(|campaign| campaign.is_blocked("spaceport")).unwrap());

    campaign::with(|campaign| campaign.enter_level("crossroad", &levels));
    assert!(
        campaign::peek(|campaign| campaign.is_blocked("spaceport")).unwrap(),
        "список запретов обязан пережить смену уровня"
    );
    let closed = campaign::peek(|campaign| {
        (0..SLOTS)
            .filter(|slot| {
                campaign.exits()[*slot] == "spaceport" && campaign.query_exit(1 << slot).is_none()
            })
            .count()
    })
    .unwrap();
    assert_eq!(
        closed, 1,
        "на crossroad выход в spaceport обязан быть закрыт"
    );
    campaign::reset();
}

// ---------------------------------------------------------------------------
// 3. ⭐ фаза живёт внутри эпизода
// ---------------------------------------------------------------------------

/// ⭐ Приёмка второй половины задачи, на настоящих данных: `phase(N)` ставит фазу кадрами, фаза
/// переживает переход `h_house` → `china_town` (оба — эпизод 0) и обнуляется на `prison`
/// (эпизод 1).
///
/// Разбор — `recon-script-09` §3.2: `sub_54DD60` сохраняет фазу только при
/// `dword_70FD6C == episode`, иначе кладёт ноль в обе стороны.
#[test]
fn the_phase_lives_inside_an_episode_on_the_shipped_table() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("нет установки игры — тест фазы пропущен");
        return;
    }
    campaign::reset();
    let levels = shipped_levels(&base);
    campaign::with(|campaign| campaign.enter_level("h_house", &levels));

    let (world, queue) = run("set_phase = phase(3);", "set_phase");
    assert_eq!(queue.log().texts(), ["phase(3)"]);
    assert!(world.calls.is_empty(), "phase(N) не трогает уровень");
    assert_eq!(campaign::peek(Campaign::phase), Some(3));

    campaign::with(|campaign| campaign.enter_level("china_town", &levels));
    assert_eq!(campaign::peek(Campaign::episode), Some(0));
    assert_eq!(
        campaign::peek(Campaign::phase),
        Some(3),
        "внутри эпизода фаза обязана пережить смену уровня"
    );

    campaign::with(|campaign| campaign.enter_level("prison", &levels));
    assert_eq!(campaign::peek(Campaign::episode), Some(1));
    assert_eq!(
        campaign::peek(Campaign::phase),
        Some(0),
        "смена эпизода обязана обнулить фазу"
    );
    campaign::reset();
}

/// `phase(N)` — ПРИСВАИВАНИЕ, не инкремент: две подряд дают вторую, а не сумму.
/// `[ДАН]` В живых данных 16 вызовов, значения 1..5.
#[test]
fn phase_assigns_and_never_increments() {
    campaign::reset();
    run("twice = phase(5) & phase(2);", "twice");
    assert_eq!(campaign::peek(Campaign::phase), Some(2));
    campaign::reset();
}

// ---------------------------------------------------------------------------
// 4. ⭐ wingame — два такта
// ---------------------------------------------------------------------------

/// ⭐ `wingame` завершается ВТОРЫМ тактом, а не первым — единственный такой акт среди разобранных.
///
/// `[ПСК]` `sub_630BA0`: `v = this[12]++;` — при `v == 0` акт делает свою первую половину и НЕ
/// помечает готовность, при `v == 1` переключает экран, поднимает флаг «игра окончена» и только
/// тогда ставит `this[9] = 1`.
///
/// Меряется кадрами: у мгновенного акта после кадра старта уходит РОВНО один кадр
/// (`tests/logic_pol_sched.rs::start_and_the_first_update_are_two_different_frames`), у `wingame` —
/// два, и конец игры объявляется только во втором.
#[test]
fn wingame_finishes_on_its_second_takt_and_not_the_first() {
    campaign::reset();
    let mut queue = queue("victory = wingame;", "victory");
    let mut world = SpyWorld::default();

    queue.tick(0.25, &mut world); // кадр 1 — только старт
    assert!(queue.head_started());
    assert!(queue.log().is_empty());

    queue.tick(0.25, &mut world); // кадр 2 — такт 1 акта
    assert_eq!(queue.log().texts(), ["wingame"]);
    assert_eq!(queue.len(), 1, "wingame снялся с очереди на первом такте");
    assert!(
        world.ended.is_empty(),
        "конец игры объявлен на первом такте: {:?}",
        world.calls
    );

    queue.tick(0.25, &mut world); // кадр 3 — такт 2 акта
    assert!(queue.is_empty(), "wingame обязан кончиться вторым тактом");
    assert_eq!(world.ended, [true]);
    assert_eq!(
        queue.log().texts(),
        ["wingame"],
        "акт отмечается в журнале один раз, а не по такту"
    );
    campaign::reset();
}

/// Мгновенный акт рядом с двухтактным: `loosegame` кончается первым же тактом, как и все прочие.
/// `[ДАН]` В живых данных не вызывается ни разу — проигрыш даёт движок, не скрипт.
#[test]
fn loosegame_is_a_single_takt_act() {
    campaign::reset();
    let (world, queue) = run("defeat = loosegame;", "defeat");
    assert_eq!(queue.frame(), 2, "старт плюс один такт");
    assert_eq!(world.ended, [false]);
    campaign::reset();
}

// ---------------------------------------------------------------------------
// 5. level(X) и movie(X[,уровень])
// ---------------------------------------------------------------------------

/// ⭐ Приёмка сессии: `_bartolomiu.act` кончается на `level(china_town)`, и порт обязан
/// запросить смену уровня.
///
/// `[ДАН]` Единственный `level(...)` во всех живых данных — хвост сцены Бартоломью:
/// `… & addrec(bartolomiu_1q,bartolomiu_1_header,bartolomiu_1_entry) & level(china_town).`
///
/// ⚠️ Проверок нет никаких: акт не спрашивает ни бой, ни зоны, ни список запретов, ни
/// `levels.txt` (`recon-script-06` §Q2). Тест это и закрепляет: `china_town` ЗАПРЕЩЁН, а уехать
/// туда всё равно можно.
#[test]
fn the_bartolomiu_scene_asks_for_china_town_through_no_check_at_all() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("нет установки игры — приёмка level(X) пропущена");
        return;
    }
    campaign::reset();
    let levels = shipped_levels(&base);
    campaign::with(|campaign| {
        campaign.enter_level("h_house", &levels);
        campaign.set_level_enabled("china_town", false);
    });

    const BARTOLOMIU: &str = "
        bartolomiu_tail = addrec(bartolomiu_1q,bartolomiu_1_header,bartolomiu_1_entry)
            & level(china_town);
    ";
    let (world, queue) = run(BARTOLOMIU, "bartolomiu_tail");
    assert_eq!(
        queue.log().texts(),
        [
            "addrec(bartolomiu_1q,bartolomiu_1_header,bartolomiu_1_entry)",
            "level(china_town)",
        ]
    );
    assert_eq!(world.requested, ["china_town"], "смена уровня не запрошена");
    assert!(
        world.movies.is_empty(),
        "level(X) не имеет отношения к роликам"
    );
    assert_eq!(
        campaign::peek(|campaign| campaign.pending_entry().map(str::to_owned)).unwrap(),
        Some("h_house".to_owned()),
        "слот 8 обязан запомнить, ОТКУДА мы уходим"
    );
    campaign::reset();
}

/// `movie(X)` без второго аргумента — только ролик, имя БЕЗ пути и расширения, и акт готов сразу.
/// `[ДАН]` `__sys.act:792` — `wait(3) & movie(add_final) & wingame`.
#[test]
fn a_movie_without_a_level_only_plays_and_finishes_at_once() {
    campaign::reset();
    let (world, queue) = run("final = movie(add_final);", "final");
    assert_eq!(world.movies, ["add_final"]);
    assert!(world.requested.is_empty());
    assert_eq!(queue.frame(), 2, "старт плюс один такт");
    campaign::reset();
}

/// `movie(X, уровень)` — ролик И смена уровня через слот 7, где точка входа задана явно.
///
/// `[ДАН]` Три вызова, и все три — смена эпизода через карту-переходник:
/// `movie(episode2,lift)`, `movie(episode3,hall)`, `movie(episode4,dock)`.
///
/// `[ПСК]` Такт второй берётся из поля `+34`: ветка со сменой уровня НЕ ставит `+33`, и готовность
/// проставляет уже повторный вызов (`if (!this[34]) { this[33] = 1; return; }`).
#[test]
fn a_movie_with_a_level_also_changes_the_level_and_takes_a_second_takt() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("нет установки игры — movie(X, уровень) пропущен");
        return;
    }
    campaign::reset();
    let levels = shipped_levels(&base);
    campaign::with(|campaign| campaign.enter_level("lift_temp", &levels));

    let (world, queue) = run("to_episode2 = movie(episode2,lift);", "to_episode2");
    assert_eq!(world.movies, ["episode2"]);
    assert_eq!(world.requested, ["lift"]);
    assert_eq!(
        campaign::peek(|campaign| campaign.pending_entry().map(str::to_owned)).unwrap(),
        Some("lift_temp".to_owned()),
        "слот 7 обязан назвать точку входа явно"
    );
    assert_eq!(queue.frame(), 3, "старт плюс два такта");
    campaign::reset();
}

// ---------------------------------------------------------------------------
// 6. что кампания отдаёт задачам C1 и C4
// ---------------------------------------------------------------------------

/// Отношения фракций, поставленные скриптом, обязаны пережить уровень: порт перечитывает
/// `alignment.txt` при каждой загрузке, поэтому запись копится в кампании и проигрывается поверх
/// (контракт §4, `recon-script-06` §Q5). Сеттер пишет C1, проигрывание — C4; здесь проверяется
/// только хранилище и его порядок.
#[test]
fn the_campaign_keeps_script_relations_in_the_order_they_were_set() {
    campaign::reset();
    campaign::with(|campaign| {
        campaign.push_alignment("bar_guard", "player", Relation::Enemy);
        campaign.push_alignment("police", "player", Relation::Neutral);
    });
    let kept = campaign::peek(|campaign| campaign.alignment_overrides().to_vec()).unwrap();
    assert_eq!(
        kept,
        [
            ("bar_guard".to_owned(), "player".to_owned(), Relation::Enemy),
            ("police".to_owned(), "player".to_owned(), Relation::Neutral),
        ]
    );
    campaign::reset();
}

/// Каждая карта показывает ровно те выходы, которые названы в её строке — не больше.
///
/// Считает выходы порта по всем шипнутым уровням и сверяет с суммой золотой таблицы; это тот же
/// вопрос, что и оракул выше, но заданный одним числом, чтобы регрессия была видна сразу.
#[test]
fn the_shipped_table_opens_a_hundred_exits_on_a_new_game() {
    let base = game_dir();
    if !corpus_available(&base) {
        eprintln!("нет установки игры — счёт выходов пропущен");
        return;
    }
    campaign::reset();
    let levels = shipped_levels(&base);
    let mut per_level: BTreeMap<String, usize> = BTreeMap::new();
    campaign::with(|campaign| {
        for level in &levels.levels {
            campaign.enter_level(&level.name, &levels);
            let open = (0..SLOTS)
                .filter(|slot| campaign.query_exit(1 << slot).is_some())
                .count();
            per_level.insert(level.name.clone(), open);
        }
    });
    assert_eq!(per_level.values().sum::<usize>(), 100);
    assert_eq!(per_level.get("h_house"), Some(&3));
    assert_eq!(per_level.get("gigamarket"), Some(&6));
    assert_eq!(per_level.get("final"), Some(&0), "с финала выхода нет");
    campaign::reset();
}
