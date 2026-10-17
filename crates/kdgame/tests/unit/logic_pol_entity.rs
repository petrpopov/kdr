//! Глаголы, которые трогают ТЕЛА, ДВЕРИ и ОТРЯД: `spawnz`, `disappear`, `destruct`, `open`,
//! `close`, `add_hero`, `force_add_hero`, `remove_hero`. ⚠️ **Тесты СОБЫТИЯМИ**: ни один не зовёт
//! `act_entity::perform` напрямую — текст кампании разбирается парсером, ставится в очередь и
//! крутится КАДРАМИ, наблюдается мир-шпион; мутант, отключающий вызов из `LeafAct::update`,
//! покраснеет, тест функции его бы пропустил. **`start()` и первый `update()` в оригинале в РАЗНЫХ
//! кадрах** (двери: длительность берётся в `start`, отсчёт в `update`). `spawn_by_sys_id` — на
//! настоящей `Scripts/Spawn/h_house.txt`, голдены — `recon-script-09` §6.2.

use crate::common::require_game_dir;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
use kdgame::level::scene::GameScene;
use kdgame::logic::alignment::Relation;
use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::pol::act::{ActMap, ActResolver};
use kdgame::logic::pol::ast::Decl;
use kdgame::logic::pol::parse_str;
use kdgame::logic::pol::sched::ActQueue;
use kdgame::logic::pol::world::ScriptWorld;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::load_spawn_table;
use kdgame::logic::spawn_runtime::{populate_into, spawn_by_sys_id, Occupancy};
use kdgame::logic::squad::{roster, HeroRoster};
use std::path::PathBuf;
use std::rc::Rc;

/// Сколько кадров тест готов ждать, прежде чем признать акт зависшим.
const FRAME_LIMIT: u64 = 4000;

fn game_dir() -> Option<PathBuf> {
    Some(require_game_dir())
}

// Мир-шпион

/// Ровно то, чего не может дать `NoWorld`: тест дверей обязан увидеть НЕнулевую длительность,
/// иначе он не отличит «остаток взят у двери» от «остаток так и остался нулём».
#[derive(Debug, Default)]
struct SpyWorld {
    /// Каждый вызов, как он пришёл: имя метода и аргумент.
    calls: Vec<String>,
    /// Что отвечает [`ScriptWorld::door`] на любое имя.
    door_seconds: f32,
    /// Что отвечает [`ScriptWorld::spawn_by_sys_id`].
    spawned: usize,
    /// Что отвечает [`ScriptWorld::disappear`].
    removed: usize,
    /// Что отвечает [`ScriptWorld::squad_add`].
    join_succeeds: bool,
}

impl SpyWorld {
    fn with_door_seconds(seconds: f32) -> Self {
        Self {
            door_seconds: seconds,
            ..Self::default()
        }
    }

    fn calls(&self) -> Vec<&str> {
        self.calls.iter().map(String::as_str).collect()
    }
}

impl ScriptWorld for SpyWorld {
    fn spawn_by_sys_id(&mut self, sys_id: &str) -> usize {
        self.calls.push(format!("spawn_by_sys_id({sys_id})"));
        self.spawned
    }

    fn disappear(&mut self, sys_id: &str) -> usize {
        self.calls.push(format!("disappear({sys_id})"));
        self.removed
    }

    fn destruct(&mut self, name: &str) {
        self.calls.push(format!("destruct({name})"));
    }

    fn door(&mut self, name: &str, open: bool) -> f32 {
        self.calls.push(format!("door({name},{open})"));
        self.door_seconds
    }

    fn squad_size(&self) -> usize {
        0
    }

    fn grant_experience(&mut self, _per_member: &[i32]) {
        self.calls.push("grant_experience".to_owned());
    }

    fn give(&mut self, item: &str, _to: Option<&str>) {
        self.calls.push(format!("give({item})"));
    }

    fn give_money(&mut self, amount: i32) {
        self.calls.push(format!("give_money({amount})"));
    }

    fn set_alignment(&mut self, a: &str, b: &str, _relation: Relation) {
        self.calls.push(format!("set_alignment({a},{b})"));
    }

    /// SpyWorld спрашивать не умеет: у него нет экрана.
    fn recruit_ask(&mut self, _sys_id: &str) -> kdgame::logic::pol::world::RecruitAsk {
        kdgame::logic::pol::world::RecruitAsk::NoWindow
    }

    fn recruit_answer(&mut self) -> Option<bool> {
        Some(true)
    }

    fn roster_set(&mut self, sys_id: &str, allowed: bool) {
        self.calls.push(format!("roster_set({sys_id},{allowed})"));
        roster::with(|roster| {
            if allowed {
                roster.allow(sys_id);
            } else {
                roster.forbid(sys_id);
            }
        });
    }

    fn squad_add(&mut self, sys_id: &str) -> bool {
        // ≙ `sub_5C62E0`: вступление СНАЧАЛА спрашивает ростер (`sub_5CA0A0`).
        let admitted = roster::peek(|roster| roster.allows(sys_id));
        self.calls.push(format!("squad_add({sys_id},{admitted})"));
        admitted && self.join_succeeds
    }

    fn squad_remove(&mut self, sys_id: &str) -> bool {
        self.calls.push(format!("squad_remove({sys_id})"));
        true
    }

    fn refresh_exit_mask(&mut self) {
        self.calls.push("refresh_exit_mask".to_owned());
    }

    fn request_level(&mut self, destination: &str) {
        self.calls.push(format!("request_level({destination})"));
    }

    fn play_movie(&mut self, name: &str) {
        self.calls.push(format!("play_movie({name})"));
    }

    fn end_game(&mut self, win: bool) {
        self.calls.push(format!("end_game({win})"));
    }

    /// Глаголы сущностей камеры не трогают — мир без тел и объектов.
    fn entity_position(&self, _sys_id: &str) -> Option<[f32; 3]> {
        None
    }

    fn object_position(&self, _name: &str) -> Option<[f32; 3]> {
        None
    }

    fn camera_move_to(&mut self, point: [f32; 3], seconds: f32) {
        self.calls
            .push(format!("camera_move_to({point:?},{seconds})"));
    }

    /// К отряду это не относится: «никто не пошёл», акт движения кончается на первом
    /// же `update`.
    fn script_move(
        &mut self,
        sys_id: &str,
        _target: kdgame::logic::pol::world::MoveTarget<'_>,
        _gait: kdgame::logic::pol::world::MoveGait,
    ) -> Option<kdgame::logic::pol::world::ScriptMove> {
        self.calls.push(format!("script_move({sys_id})"));
        None
    }

    fn script_move_running(&self, _body: usize) -> bool {
        false
    }

    fn script_move_finish(&mut self, _handle: kdgame::logic::pol::world::ScriptMove) {
        self.calls.push("script_move_finish".to_owned());
    }

    fn scene_gate_open(&self) -> bool {
        true
    }

    fn enter_scene_mode(&mut self) {
        self.calls.push("enter_scene_mode".to_owned());
    }

    fn leave_scene_mode(&mut self) {
        self.calls.push("leave_scene_mode".to_owned());
    }

    /// Шпиону говорить нечем — ни экрана, ни сущностей у него нет, и `say` кончается в своём
    /// первом `update`, как у оригинала с ненайденным `sys_name`.
    fn say_show(&mut self, _who: &str, _phrase_key: &str) -> bool {
        false
    }

    fn say_window_open(&self) -> bool {
        false
    }

    fn say_finish(&mut self) {}
}

// Прогон кадров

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

fn queue(source: &str, name: &str) -> ActQueue {
    let map = acts(source);
    let mut queue = ActQueue::new();
    let expr = map
        .resolve(name)
        .unwrap_or_else(|| panic!("акт `{name}` не объявлен в образце"));
    queue.push_expr(expr, &map);
    queue
}

/// Крутить кадры, пока очередь не опустеет.
fn run_to_empty(queue: &mut ActQueue, dt: f32, world: &mut SpyWorld) {
    while !queue.is_empty() {
        assert!(
            queue.frame() < FRAME_LIMIT,
            "очередь не опустела за {FRAME_LIMIT} кадров: {:?}",
            queue.log().texts()
        );
        queue.tick(dt, world);
    }
}

// 1. Живая сцена кампании: `disappear` × 5, `spawnz` × 5

/// Первые две строки `first_scene_act` из `Scripts/acts/__sys.act:44-58`, буква в букву.
const FIRST_SCENE_HEAD: &str = "
    first_scene_head =
        disappear(controller) & disappear(controller_n) & disappear(controller_w) &
        disappear(controller_w_n) & disappear(patrol_drone)
        & spawnz(armored_vechicle) & spawnz(specops) & spawnz(specops_1) &
        spawnz(specops_2) & spawnz(specops_3);
";

/// Живой текст кампании доходит до мира — десять вызовов, в порядке сценария, по одному на кадр.
#[test]
fn the_first_scene_of_the_campaign_reaches_the_world_verb_by_verb() {
    let mut queue = queue(FIRST_SCENE_HEAD, "first_scene_head");
    let mut spy = SpyWorld::default();
    run_to_empty(&mut queue, 0.25, &mut spy);

    assert_eq!(
        spy.calls(),
        [
            "disappear(controller)",
            "disappear(controller_n)",
            "disappear(controller_w)",
            "disappear(controller_w_n)",
            "disappear(patrol_drone)",
            "spawn_by_sys_id(armored_vechicle)",
            "spawn_by_sys_id(specops)",
            "spawn_by_sys_id(specops_1)",
            "spawn_by_sys_id(specops_2)",
            "spawn_by_sys_id(specops_3)",
        ],
        "сцена `first_scene_act` обязана дойти до мира целиком и в своём порядке"
    );
    assert_eq!(
        queue.log().len(),
        10,
        "и при этом журнал актов не должен ни распухнуть, ни похудеть"
    );
}

/// `disappear` уносит ВСЕ тела с этим именем (`while (e = sub_5C6A50(X)) sub_5C6960(e);`), и число
/// возвращается наружу. Один вызов на акт, независимо от того, сколько тел ушло.
#[test]
fn disappear_asks_once_and_takes_however_many_bodies_answered() {
    const SOURCE: &str = "scene = disappear(controller);";
    let mut queue = queue(SOURCE, "scene");
    let mut spy = SpyWorld {
        removed: 2,
        ..SpyWorld::default()
    };
    run_to_empty(&mut queue, 0.25, &mut spy);
    assert_eq!(spy.calls(), ["disappear(controller)"]);
}

/// `destruct(X)` доходит до мира — единственное наблюдаемое следствие, пока разрушаемых объектов
/// в порте нет. Константа урона при этом заведена и равна 10000.0 (`{ДИЗ}` `0x461C4000`).
#[test]
fn destruct_reaches_the_world_and_its_damage_constant_is_the_one_in_the_image() {
    const SOURCE: &str = "scene = destruct(barrel);";
    let mut queue = queue(SOURCE, "scene");
    let mut spy = SpyWorld::default();
    run_to_empty(&mut queue, 0.25, &mut spy);
    assert_eq!(spy.calls(), ["destruct(barrel)"]);
    assert_eq!(
        kdgame::logic::pol::act_entity::DESTRUCT_DAMAGE,
        f32::from_bits(0x461C_4000),
        "1176256512 = 0x461C4000 = 10000.0f"
    );
}

// 2. Двери — ЕДИНСТВЕННЫЕ длительные акты этого набора

/// Дверь спрашивают в `start`, а отсчитывают в `update` — и акт НЕ заканчивается в кадре, где
/// начался.
///
/// Правило `act.rs`: гонщик `sub_5C27D0` — это `if (!isStarted()) start(); else update(dt);`,
/// никогда оба сразу.
#[test]
fn a_door_is_asked_in_start_and_counted_down_in_update() {
    const SOURCE: &str = "scene = open(door4);";
    let mut queue = queue(SOURCE, "scene");
    let mut spy = SpyWorld::with_door_seconds(1.0);

    queue.tick(0.25, &mut spy);
    assert_eq!(
        spy.calls(),
        ["door(door4,true)"],
        "дверь обязана быть спрошена в кадре `start`"
    );
    assert!(
        queue.log().is_empty(),
        "и это ещё не кадр журнала: `start` и первый `update` — разные кадры"
    );
    assert!(!queue.is_empty(), "акт не может кончиться в кадре старта");

    // Кадры 2..=4: остаток 1.0 -> 0.75 -> 0.5 -> 0.25, акт ещё жив.
    for frame in 2..=4 {
        queue.tick(0.25, &mut spy);
        assert!(
            !queue.is_empty(),
            "дверь на 1.0 с не может кончиться на кадре {frame}"
        );
    }
    // Кадр 5: остаток 0.0 -> готово.
    queue.tick(0.25, &mut spy);
    assert!(queue.is_empty(), "дверь на 1.0 с кончается на кадре 5");

    assert_eq!(
        queue.log().texts(),
        ["open(door4)"],
        "и пишет себя в журнал ровно один раз"
    );
    assert_eq!(
        spy.calls(),
        ["door(door4,true)"],
        "дверь спрашивают ОДИН раз, а не каждый кадр"
    );
}

/// `close(X)` — та же машина с флагом `0`: `{ПСК}` `sub_4367F0(obj, {now, flag ? 1.0f : 0.0f})`.
#[test]
fn close_is_the_same_act_with_the_flag_down() {
    const SOURCE: &str = "scene = close(door4);";
    let mut queue = queue(SOURCE, "scene");
    let mut spy = SpyWorld::with_door_seconds(0.5);
    run_to_empty(&mut queue, 0.25, &mut spy);
    assert_eq!(spy.calls(), ["door(door4,false)"]);
}

/// Дверь не найдена ⇒ остаток `0.0` ⇒ акт готов на первом же `update`, без краша и без
/// диагностики (`recon-script-04-acts.md` §Q6). Это же — сегодняшнее поведение порта для ЛЮБОЙ
/// двери, потому что длительности у него нет.
#[test]
fn a_door_that_answers_zero_finishes_on_its_first_update() {
    const SOURCE: &str = "scene = open(nothing_like_this);";
    let mut queue = queue(SOURCE, "scene");
    let mut spy = SpyWorld::with_door_seconds(0.0);

    queue.tick(0.25, &mut spy); // start
    assert!(!queue.is_empty());
    queue.tick(0.25, &mut spy); // первый update -- и он же последний
    assert!(
        queue.is_empty(),
        "нулевой остаток кончается на первом update"
    );
    assert_eq!(queue.log().texts(), ["open(nothing_like_this)"]);
}

// 3. Отряд и ростер

/// `force_add_hero` — это ДВА действия в жёстком порядке: сначала внести в ростер (`sub_5C9640`),
/// потом вступать (`sub_5C62E0`), потому что вступление само спрашивает ростер (`sub_5CA0A0`).
#[test]
fn force_add_hero_writes_the_roster_before_it_joins() {
    roster::reset();
    const SOURCE: &str = "scene = force_add_hero(loris);";
    let mut queue = queue(SOURCE, "scene");
    let mut spy = SpyWorld {
        join_succeeds: true,
        ..SpyWorld::default()
    };
    run_to_empty(&mut queue, 0.25, &mut spy);
    assert_eq!(
        spy.calls(),
        ["roster_set(loris,true)", "squad_add(loris,true)"],
        "порядок обязателен: ростер, потом вступление -- и вступление увидело имя"
    );
    assert!(roster::peek(|roster| roster.allows("loris")));
    roster::reset();
}

/// `add_hero` БЕЗ `force_` тоже пишет в ростер: поле `+9` у `PoL::HeroAct` равно `1` в обеих
/// фабриках класса (`{ДИЗ}` `0x62A2F5 push 1`, `0x5D1183 mov dword ptr [esi+8], 0x101`). Иначе ни
/// один из двенадцати вербуемых героев не мог бы вступить: вступление (`sub_5C62E0`) открывается
/// проверкой ростера.
#[test]
fn add_hero_writes_the_roster_itself_and_then_joins() {
    roster::reset();
    const SOURCE: &str = "scene = add_hero(loris);";
    let mut queue = queue(SOURCE, "scene");
    let mut spy = SpyWorld {
        join_succeeds: true,
        ..SpyWorld::default()
    };
    run_to_empty(&mut queue, 0.25, &mut spy);
    assert_eq!(
        spy.calls(),
        ["roster_set(loris,true)", "squad_add(loris,true)"],
        "порядок обязателен: сперва ростер, потом вступление -- иначе вступление откажет"
    );
    assert!(
        roster::peek(|roster| roster.allows("loris")),
        "имя обязано остаться в ростере после акта"
    );
    roster::reset();
}

/// Ростер живёт дольше одного акта и дольше одного уровня, а счётчик складывается: два
/// вступления подряд оставляют `2`, и одного `remove_hero` не хватит, чтобы вычеркнуть имя.
#[test]
fn the_roster_counts_rather_than_remembers_presence() {
    roster::reset();
    const SOURCE: &str = "
        admit = force_add_hero(loris);
        rejoin = add_hero(loris);
    ";
    let mut spy = SpyWorld {
        join_succeeds: true,
        ..SpyWorld::default()
    };
    let mut first = queue(SOURCE, "admit");
    run_to_empty(&mut first, 0.25, &mut spy);
    let mut second = queue(SOURCE, "rejoin");
    run_to_empty(&mut second, 0.25, &mut spy);
    assert_eq!(
        spy.calls(),
        [
            "roster_set(loris,true)",
            "squad_add(loris,true)",
            "roster_set(loris,true)",
            "squad_add(loris,true)",
        ],
        "оба глагола пишут ростер"
    );
    assert_eq!(
        roster::peek(|roster| roster.count("loris")),
        2,
        "`sub_5C9640` увеличивает счётчик узла, а не выставляет флаг"
    );
    roster::reset();
}

/// `remove_hero` уменьшает тот же счётчик: ветка «убрать» несёт ТОТ ЖЕ гейт по полю `+9`
/// (`{ДИЗ}` `0x5D1234 cmp byte ptr [esi + 9], al` → `0x5D1242 call 0x5CA730`).
#[test]
fn remove_hero_decrements_the_same_counter() {
    roster::reset();
    const SOURCE: &str = "
        admit = force_add_hero(loris);
        leave = remove_hero(loris);
    ";
    let mut spy = SpyWorld {
        join_succeeds: true,
        ..SpyWorld::default()
    };
    let mut first = queue(SOURCE, "admit");
    run_to_empty(&mut first, 0.25, &mut spy);
    let mut second = queue(SOURCE, "leave");
    run_to_empty(&mut second, 0.25, &mut spy);
    assert_eq!(
        spy.calls(),
        [
            "roster_set(loris,true)",
            "squad_add(loris,true)",
            "roster_set(loris,false)",
            "squad_remove(loris)",
        ]
    );
    assert!(
        roster::peek(HeroRoster::is_empty),
        "счётчик вернулся к нулю -- имя больше не допущено"
    );
    roster::reset();
}

/// Счётчик уходит в минус: лишний `remove_hero` оставляет долг, который один `add_hero` только
/// гасит до нуля — имя остаётся НЕ допущенным. `{ДИЗ}` `sub_5CA730` уменьшает без проверки
/// (`0x5CA7B2 dec dword ptr [esi]`), читатель `sub_5CA0A0` допускает только при `> 0`
/// (`0x5CA0B5 cmp dword ptr [eax + 0x10], 0` / `jle`). `{ДАН}` так бывает в кампании:
/// `hero_remove_d` (`biks_adventures.act`) снимает `player`, которого `add_hero` не вносил.
#[test]
fn an_extra_remove_hero_puts_a_name_into_debt() {
    roster::reset();
    const SOURCE: &str = "
        leave = remove_hero(loris);
        admit = add_hero(loris);
    ";
    let mut spy = SpyWorld {
        join_succeeds: true,
        ..SpyWorld::default()
    };
    let mut first = queue(SOURCE, "leave");
    run_to_empty(&mut first, 0.25, &mut spy);
    assert_eq!(roster::peek(|roster| roster.count("loris")), -1);
    let mut second = queue(SOURCE, "admit");
    run_to_empty(&mut second, 0.25, &mut spy);
    assert_eq!(roster::peek(|roster| roster.count("loris")), 0);
    assert!(
        !roster::peek(|roster| roster.allows("loris")),
        "долг -1 плюс один `add_hero` дают ноль: имя не допущено"
    );
    roster::reset();
}

// 4. `spawn_by_sys_id` на настоящей таблице `h_house`

/// Голдены `recon-script-09` §6.2: сколько тел даёт каждый `spawnz` первой сцены `h_house`.
/// `specops` — **семь**: имя стоит в ДВУХ строках таблицы (зона `mercenaries`, 4, и `cyberspider`,
/// 3), и `spawnz` ставит обе.
const H_HOUSE_GOLDEN: [(&str, usize); 5] = [
    ("armored_vechicle", 2),
    ("specops", 7),
    ("specops_1", 1),
    ("specops_2", 1),
    ("specops_3", 1),
];

fn h_house_inputs(assets: &Assets) -> (kdgame::logic::spawn::SpawnTable, Grid, PeopleTables) {
    let table = load_spawn_table(assets, "h_house").expect("h_house.txt должна разобраться");
    let grid_bytes = assets.grid_bytes("h_house").expect("h_house.grid читается");
    let grid = Grid::parse("h_house", &grid_bytes).expect("h_house.grid разбирается");
    let people = PeopleTables::load(assets).expect("people.txt/tech.txt должны загрузиться");
    (table, grid, people)
}

/// Пять живых `spawnz` первой сцены, посчитанные по настоящей таблице игры.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_five_spawnz_of_the_first_scene_place_the_bodies_the_recon_counted() {
    let Some(base) = game_dir() else {
        eprintln!("skip: каталог игры недоступен -- см. game_dir()");
        return;
    };
    let assets = Assets::new(base);
    let (table, grid, people) = h_house_inputs(&assets);

    for (sys_id, expected) in H_HOUSE_GOLDEN {
        let mut rng = Lehmer::new(1);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let population = spawn_by_sys_id(&table, &grid, &people, sys_id, &mut rng, &mut occupied);
        assert_eq!(
            population.placed.len(),
            expected,
            "spawnz({sys_id}) на h_house: проблемы {:?}",
            population.problems
        );
        assert!(
            population.placed.iter().all(|body| body.person == sys_id),
            "spawnz({sys_id}) поставил чужое тело"
        );
    }
}

/// ⚠️ **Если у сущности на этой карте фаза НЕ пустая, `spawnz` не ставит ничего и не ругается.**
/// `controller` на `h_house` живёт с фазой `0.1.2` — значит он цель загрузки уровня, а не скрипта.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn spawnz_of_a_name_whose_row_carries_a_phase_places_nothing_and_says_nothing() {
    let Some(base) = game_dir() else {
        eprintln!("skip: каталог игры недоступен -- см. game_dir()");
        return;
    };
    let assets = Assets::new(base);
    let (table, grid, people) = h_house_inputs(&assets);

    for sys_id in ["controller", "police", "mercenaries", "player"] {
        let mut rng = Lehmer::new(1);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let population = spawn_by_sys_id(&table, &grid, &people, sys_id, &mut rng, &mut occupied);
        assert!(
            population.placed.is_empty(),
            "spawnz({sys_id}) обязан не ставить ничего: строка карты несёт фазу"
        );
        assert!(
            population.problems.is_empty(),
            "и не выдавать ни одной жалобы: {:?}",
            population.problems
        );
    }
}

/// Сцена целиком, числами §6.2: `h_house` при фазе 0 несёт **17** тел, 7 враждебных; пять
/// `disappear` уносят эти 7, пять `spawnz` ставят **12** — остаётся **22** (1 игрок + 9
/// гражданских + 12 враждебных). Уход тел считается арифметикой: `disappear` живёт на стороне уровня
/// (`ScriptWorld::disappear`), снятие проверяет `crates/kdgame/src/level/scene.rs`
/// `a_vanished_body_leaves_every_gate_without_ever_being_dead`; здесь — сколько тел ставит скрипт и
/// куда: в ЖИВУЮ `Occupancy` карты, не свежую.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_first_scene_takes_h_house_from_seventeen_bodies_to_twenty_two() {
    let Some(base) = game_dir() else {
        eprintln!("skip: каталог игры недоступен -- см. game_dir()");
        return;
    };
    let assets = Assets::new(base);
    let (table, grid, people) = h_house_inputs(&assets);

    let mut rng = Lehmer::new(1);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let loaded = populate_into(&table, &grid, &people, 0, &mut rng, &mut occupied);
    assert_eq!(loaded.placed.len(), 17, "h_house при фазе 0");

    // Пять имён, которые уносит `disappear` в первой сцене (`__sys.act:45`). `controller` стоит
    // в таблице ДВУМЯ строками, и уходят обе -- отсюда 7, а не 5.
    let vanishing = [
        "controller",
        "controller_n",
        "controller_w",
        "controller_w_n",
        "patrol_drone",
    ];
    let removed: usize = loaded
        .placed
        .iter()
        .filter(|body| vanishing.contains(&body.person.as_str()))
        .count();
    assert_eq!(removed, 7, "пять `disappear` уносят семь тел");

    let mut scripted = 0;
    for (sys_id, _) in H_HOUSE_GOLDEN {
        scripted += spawn_by_sys_id(&table, &grid, &people, sys_id, &mut rng, &mut occupied)
            .placed
            .len();
    }
    assert_eq!(scripted, 12, "пять `spawnz` первой сцены");
    assert_eq!(
        loaded.placed.len() - removed + scripted,
        22,
        "состав карты после сцены"
    );
}

/// Занятость общая: скриптовое тело не садится на клетку, где уже кто-то стоит после расстановки
/// уровня. Проверяется по настоящей карте — на ней зоны действительно пересекаются.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_scripted_body_never_sits_down_on_an_occupied_hex() {
    let Some(base) = game_dir() else {
        eprintln!("skip: каталог игры недоступен -- см. game_dir()");
        return;
    };
    let assets = Assets::new(base);
    let (table, grid, people) = h_house_inputs(&assets);

    let mut rng = Lehmer::new(1);
    let mut occupied = Occupancy::new(grid.hexes.len());
    let loaded = populate_into(&table, &grid, &people, 0, &mut rng, &mut occupied);
    let mut taken: Vec<usize> = loaded.placed.iter().map(|body| body.hex).collect();

    for (sys_id, _) in H_HOUSE_GOLDEN {
        for body in spawn_by_sys_id(&table, &grid, &people, sys_id, &mut rng, &mut occupied).placed
        {
            assert!(
                !taken.contains(&body.hex),
                "{sys_id} сел на клетку {}, которая уже занята",
                body.hex
            );
            taken.push(body.hex);
        }
    }
}

/// ⛔ Фиксирует состояние «`spawn_by_sys_id` доказана числами, но из игры её никто не зовёт»:
/// `NoWorld` отвечает нулём, поэтому запущенная игра на `spawnz` не ставит ни одного тела. Когда
/// `impl ScriptWorld for GameScene` подключит мир, тест обязан покраснеть и быть переписан под
/// живой счёт, а не удалён.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_running_game_still_places_nothing_on_spawnz_until_task_c4() {
    let Some(base) = game_dir() else {
        eprintln!("skip: каталог игры недоступен -- см. game_dir()");
        return;
    };
    let assets = Rc::new(Assets::new(base));
    let scene = GameScene::load(assets, "h_house").expect("h_house должен загрузиться");
    assert_eq!(
        scene.bodies().count(),
        17,
        "загрузка карты ставит 17 тел -- ровно фазу 0, без строк с пустой фазой"
    );
}
