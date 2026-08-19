//! ⭐ Гейт задачи D2 — два глагола, которые двигают КАМЕРУ: `camfocus(X)` и `camfollow(X)`.
//!
//! Разведка: `docs/audit/recon-script-04-acts.md` §Q9. Контракт шва:
//! `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`.
//!
//! ⚠️ **Тесты написаны КАДРАМИ и СОБЫТИЯМИ.** Ни один не зовёт `act_cam::focus_start` напрямую:
//! реестр повторяющихся ошибок, пункт 9 — «тест покрыл формулу, а не путь до неё». Первая половина
//! файла крутит настоящую очередь актов с миром-шпионом, вторая грузит НАСТОЯЩУЮ карту и вертит
//! `GpuScene::tick` — тот же вызов, что делает оконный цикл.
//!
//! ⚠️ Второе правило оттуда же: **`start()` и первый `update()` в оригинале в РАЗНЫХ кадрах**.
//! На этом стоит весь тест ветки промаха: акт, у которого цель не нашлась, обязан закончиться на
//! ПЕРВОМ `update`, то есть во втором своём кадре, а не в том же, где стартовал.
//!
//! Что сторожится:
//!
//! * `camfocus` резолвит цель тремя способами ПОДРЯД и именно в этом порядке;
//! * цель не нашлась ⇒ часы акта откатываются на 0.5 с назад и акт кончается сразу, камеру не
//!   трогая (`[ДИЗ]` `0x633F02`);
//! * цель нашлась ⇒ ровно один `MoveTo` с постоянной `0.5f` и ровно 0.5 с жизни;
//! * `camfollow` наводит камеру КАЖДЫЙ кадр с постоянной `0.2f` и не задерживает группу `|`;
//! * тело, которого не было в момент `start`, `camfollow` не найдёт уже никогда;
//! * на настоящей карте `camfocus(bartolomiu)` из `_bartolomiu.act` действительно наводит камеру
//!   на этого персонажа, а `camfocus` по имени убитого — на место, где он упал.

use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::scene::GameScene;
use kdgame::logic::alignment::Relation;
use kdgame::logic::campaign;
use kdgame::logic::pol::act::{ActMap, ActResolver, CAMFOCUS_SECONDS, CAMFOLLOW_SMOOTHING};
use kdgame::logic::pol::ast::Decl;
use kdgame::logic::pol::death_place;
use kdgame::logic::pol::parse_str;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::pol::sched::ActQueue;
use kdgame::logic::pol::world::ScriptWorld;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// Сколько кадров тест готов ждать, прежде чем признать акт зависшим.
const FRAME_LIMIT: u64 = 400;

// ---------------------------------------------------------------------------
// Мир-шпион
// ---------------------------------------------------------------------------

/// Мир, который записывает КАЖДОЕ наведение камеры и отвечает на лукапы тем, что задал тест.
///
/// Три источника заводятся раздельно, потому что проверяется их ПОРЯДОК: имя, которое есть и у
/// тела, и у объекта уровня, обязано разрешиться в тело.
#[derive(Debug, Default)]
struct SpyWorld {
    /// Что отвечает [`ScriptWorld::entity_position`]: имя → точка.
    bodies: Vec<(String, [f32; 3])>,
    /// Что отвечает [`ScriptWorld::object_position`].
    objects: Vec<(String, [f32; 3])>,
    /// Каждое наведение: точка и постоянная сглаживания.
    aims: Vec<([f32; 3], f32)>,
}

impl SpyWorld {
    fn with_body(name: &str, at: [f32; 3]) -> Self {
        Self {
            bodies: vec![(name.to_owned(), at)],
            ..Self::default()
        }
    }

    fn with_object(name: &str, at: [f32; 3]) -> Self {
        Self {
            objects: vec![(name.to_owned(), at)],
            ..Self::default()
        }
    }

    /// Подвинуть тело — так тест видит, что `camfollow` наводится на СВЕЖУЮ позицию, а не на ту,
    /// что была в момент `start`.
    fn move_body(&mut self, name: &str, to: [f32; 3]) {
        for (body, at) in &mut self.bodies {
            if body == name {
                *at = to;
            }
        }
    }
}

impl ScriptWorld for SpyWorld {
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

    fn entity_position(&self, sys_id: &str) -> Option<[f32; 3]> {
        self.bodies
            .iter()
            .find(|(name, _)| name == sys_id)
            .map(|(_, at)| *at)
    }

    fn object_position(&self, name: &str) -> Option<[f32; 3]> {
        self.objects
            .iter()
            .find(|(object, _)| object == name)
            .map(|(_, at)| *at)
    }

    fn camera_move_to(&mut self, point: [f32; 3], seconds: f32) {
        self.aims.push((point, seconds));
    }

    /// D1 к задаче D2 отношения не имеет: «никто не пошёл», акт движения кончается на первом
    /// `update`. Шпион камеры движение не меряет — его меряет `logic_pol_move.rs`.
    fn script_move(
        &mut self,
        _sys_id: &str,
        _target: kdgame::logic::pol::world::MoveTarget<'_>,
        _gait: kdgame::logic::pol::world::MoveGait,
    ) -> Option<kdgame::logic::pol::world::ScriptMove> {
        None
    }

    fn script_move_running(&self, _body: usize) -> bool {
        false
    }

    fn script_move_finish(&mut self, _handle: kdgame::logic::pol::world::ScriptMove) {}

    /// D3 к задаче D2 отношения не имеет: шпион камеры режим катсцены не меряет — его меряет
    /// `logic_pol_scene.rs`. Ворота открыты, чтобы `sscene` в образцах не зависал.
    fn scene_gate_open(&self) -> bool {
        true
    }

    fn enter_scene_mode(&mut self) {}

    fn leave_scene_mode(&mut self) {}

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

// ---------------------------------------------------------------------------
// Прогон кадров
// ---------------------------------------------------------------------------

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

/// Очередь с одним именованным актом. Ни одного кадра ещё не было.
fn queue(source: &str, name: &str) -> ActQueue {
    let map = acts(source);
    let mut queue = ActQueue::new();
    let expr = map
        .resolve(name)
        .unwrap_or_else(|| panic!("акт `{name}` не объявлен в образце"));
    queue.push_expr(expr, &map);
    queue
}

/// Крутить кадры, пока очередь не опустеет; вернуть номер последнего кадра.
fn run_to_empty(queue: &mut ActQueue, dt: f32, world: &mut SpyWorld) -> u64 {
    while !queue.is_empty() {
        assert!(
            queue.frame() < FRAME_LIMIT,
            "очередь не опустела за {FRAME_LIMIT} кадров: {:?}",
            queue.log().texts()
        );
        queue.tick(dt, world);
    }
    queue.frame()
}

// ---------------------------------------------------------------------------
// 1. Ветка промаха — то самое отличие, которое задача D2 закрывает
// ---------------------------------------------------------------------------

/// ⭐ **Цель не нашлась ⇒ акт кончается на ПЕРВОМ `update` и камеру не трогает.**
///
/// `[ДИЗ]` `0x633E20`, второй хвост: `now − [0x682AB4]` (= `now − 0.5`) кладётся в поле часов, а
/// `MoveTo` не зовётся вовсе. `update` (`0x633F20`) сравнивает `now − startTime` с теми же 0.5 и
/// сразу ставит «готов».
///
/// До задачи D2 порт этой ветки не имел: заглушка A4 ВСЕГДА считала, что цель нашлась, потому что
/// искать было негде (об этом стоял док-комментарий в `logic/pol/act.rs`). Тест — граница между
/// «искали и не нашли» и «не искали».
///
/// Кадры считаются так: кадр 1 — `start` (очередь наполнена до первого тика), кадр 2 — первый
/// `update`, он же последний. Ровно два кадра, и ни одного наведения.
#[test]
fn a_camfocus_that_finds_nothing_is_over_on_its_first_update() {
    death_place::reset();
    const SOURCE: &str = "look = camfocus(nobody_here);";

    let mut world = SpyWorld::default();
    let mut queue = queue(SOURCE, "look");
    let last = run_to_empty(&mut queue, 0.25, &mut world);

    assert_eq!(
        last, 2,
        "промахнувшийся camfocus обязан кончиться на первом же update"
    );
    assert!(
        world.aims.is_empty(),
        "камеру трогать было нечем, а её тронули: {:?}",
        world.aims
    );
    assert_eq!(
        queue.log().texts(),
        ["camfocus(nobody_here)"],
        "акт всё равно отмечается в журнале — журнал пишется до эффекта"
    );
}

/// ...а та же строка при найденной цели живёт свои 0.5 с и наводит камеру ровно один раз.
///
/// Две половины одного факта в одном тесте намеренно: разница между ними — единственное
/// наблюдаемое следствие резолва, и держать их порознь значит позволить одной протухнуть.
#[test]
fn a_camfocus_that_finds_its_target_flies_for_half_a_second() {
    death_place::reset();
    const SOURCE: &str = "look = camfocus(bartolomiu);";

    let mut world = SpyWorld::with_body("bartolomiu", [12.0, -3.0, 0.5]);
    let mut queue = queue(SOURCE, "look");
    run_to_empty(&mut queue, 0.25, &mut world);

    // Старт приходится на кадр 1, то есть на момент `dt` по часам планировщика.
    assert_eq!(
        queue.time() - 0.25,
        CAMFOCUS_SECONDS,
        "camfocus обязан длиться ровно 0.5 с"
    );
    assert_eq!(
        world.aims,
        [([12.0, -3.0, 0.5], CAMFOCUS_SECONDS)],
        "ровно одно наведение, в точку тела и с постоянной 0.5f"
    );
}

// ---------------------------------------------------------------------------
// 2. Три способа резолва и их порядок
// ---------------------------------------------------------------------------

/// ⭐ **Порядок трёх способов — тела, потом место смерти, потом объект уровня.**
///
/// `[ПСК]` `0x633E20`: `sub_5C6A50` → `sub_5C6A10` → `sub_4315D0`, три ветки одного `if/else`.
/// Порядок не косметика: имя, которое отвечает в двух пространствах имён, разрешается в РАННЕЕ.
///
/// Второй способ — реестр мест смерти (`PoL::TaskDatabase + 0x3C`,
/// [`kdgame::logic::pol::death_place`]), и это находка задачи D2: разведка
/// (`recon-script-04` §5 п.7) искала его как файл данных и не нашла.
#[test]
fn camfocus_tries_the_body_then_the_death_place_then_the_level_object() {
    const SOURCE: &str = "look = camfocus(motty);";

    // (1) только тело.
    death_place::reset();
    let mut only_body = SpyWorld::with_body("motty", [1.0, 1.0, 1.0]);
    run_to_empty(&mut queue(SOURCE, "look"), 0.25, &mut only_body);
    assert_eq!(only_body.aims, [([1.0, 1.0, 1.0], CAMFOCUS_SECONDS)]);

    // (2) только место смерти.
    death_place::reset();
    death_place::record("motty", [2.0, 2.0, 2.0]);
    let mut only_grave = SpyWorld::default();
    run_to_empty(&mut queue(SOURCE, "look"), 0.25, &mut only_grave);
    assert_eq!(only_grave.aims, [([2.0, 2.0, 2.0], CAMFOCUS_SECONDS)]);

    // (3) только объект уровня.
    death_place::reset();
    let mut only_object = SpyWorld::with_object("motty", [3.0, 3.0, 3.0]);
    run_to_empty(&mut queue(SOURCE, "look"), 0.25, &mut only_object);
    assert_eq!(only_object.aims, [([3.0, 3.0, 3.0], CAMFOCUS_SECONDS)]);

    // ...и все три разом: побеждает первый.
    death_place::reset();
    death_place::record("motty", [2.0, 2.0, 2.0]);
    let mut all_three = SpyWorld {
        bodies: vec![("motty".to_owned(), [1.0, 1.0, 1.0])],
        objects: vec![("motty".to_owned(), [3.0, 3.0, 3.0])],
        aims: Vec::new(),
    };
    run_to_empty(&mut queue(SOURCE, "look"), 0.25, &mut all_three);
    assert_eq!(
        all_three.aims,
        [([1.0, 1.0, 1.0], CAMFOCUS_SECONDS)],
        "живое тело обязано побеждать и могилу, и объект того же имени"
    );

    // ...а без тела остаётся могила, и только потом объект.
    death_place::reset();
    death_place::record("motty", [2.0, 2.0, 2.0]);
    let mut grave_and_object = SpyWorld {
        bodies: Vec::new(),
        objects: vec![("motty".to_owned(), [3.0, 3.0, 3.0])],
        aims: Vec::new(),
    };
    run_to_empty(&mut queue(SOURCE, "look"), 0.25, &mut grave_and_object);
    assert_eq!(
        grave_and_object.aims,
        [([2.0, 2.0, 2.0], CAMFOCUS_SECONDS)],
        "место смерти обязано побеждать объект уровня того же имени"
    );
    death_place::reset();
}

// ---------------------------------------------------------------------------
// 3. `camfollow`
// ---------------------------------------------------------------------------

/// ⭐ **`camfollow` наводит камеру КАЖДЫЙ кадр и группу `|` не задерживает.**
///
/// `[ДИЗ]` `0x631EBE mov dword ptr [esp], 0x3e4ccccd` (= `0.2f`) + `0x631EDC call 0x494300` —
/// в теле `update` нет ни таймера, ни проверки завершения. `isDone`/`isTerminating` оба
/// `return 0` (`sub_43D2D0`), поэтому группу закрывает `wait(1)`, а не он.
///
/// Тело двигается между кадрами: наведение обязано идти в НОВУЮ точку, иначе слежение вырождается
/// в один снимок на старте.
#[test]
fn camfollow_aims_every_frame_and_never_holds_a_parallel_group_up() {
    const SOURCE: &str = "chase = (camfollow(specops_3) | wait(1));";

    let mut world = SpyWorld::with_body("specops_3", [0.0, 0.0, 0.0]);
    let mut queue = queue(SOURCE, "chase");
    let mut step = 0.0_f32;
    while !queue.is_empty() {
        assert!(queue.frame() < FRAME_LIMIT, "группа не кончилась");
        queue.tick(0.25, &mut world);
        step += 1.0;
        world.move_body("specops_3", [step, 0.0, 0.0]);
    }

    // `wait(1)` при шаге 0.25 — четыре `update`, и столько же кадров получает `camfollow`.
    assert_eq!(
        queue.time() - 0.25,
        1.0,
        "группу держит wait(1), а не бесконечный camfollow"
    );
    // Кадр 1 — `start`, наведения в нём нет; тело двигается после КАЖДОГО кадра, поэтому первый
    // `update` (кадр 2) видит уже `[1,0,0]`. Ровно это и требуется доказать: точка берётся заново
    // в каждом кадре, а не запоминается на старте.
    assert_eq!(
        world.aims,
        [
            ([1.0, 0.0, 0.0], CAMFOLLOW_SMOOTHING),
            ([2.0, 0.0, 0.0], CAMFOLLOW_SMOOTHING),
            ([3.0, 0.0, 0.0], CAMFOLLOW_SMOOTHING),
            ([4.0, 0.0, 0.0], CAMFOLLOW_SMOOTHING),
        ],
        "по наведению на кадр, каждое — в свежую позицию тела, с постоянной 0.2f"
    );
}

/// Тела не было в момент `start` ⇒ `camfollow` не наведётся уже никогда, даже когда тело появится.
///
/// `[ПСК]` `0x631E70` кладёт УКАЗАТЕЛЬ в `this+24`, а `0x631EA0` проверяет именно его
/// (`if (*(this + 24) != nullptr)`), а не имя. Порт хранит не указатель, а ответ «нашли ли», и
/// именно это делает поведение тем же.
#[test]
fn a_camfollow_that_found_nobody_at_start_never_aims() {
    const SOURCE: &str = "chase = (camfollow(latecomer) | wait(1));";

    let mut world = SpyWorld::default();
    let mut queue = queue(SOURCE, "chase");
    // Тело приходит после первого кадра, то есть уже после `start`.
    queue.tick(0.25, &mut world);
    world.bodies.push(("latecomer".to_owned(), [5.0, 5.0, 5.0]));
    run_to_empty(&mut queue, 0.25, &mut world);

    assert!(
        world.aims.is_empty(),
        "тело, появившееся после start, слежением не подхватывается: {:?}",
        world.aims
    );
}

// ---------------------------------------------------------------------------
// 4. Настоящая карта
// ---------------------------------------------------------------------------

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
        "KDR_GAME_DIR points at {base:?}, which holds no Scripts/acts"
    );
    there
}

/// Кампания из ровно тех объявлений, которые нужны одному тесту — шипнутые файлы не читаются.
fn install_campaign(source: &str) {
    runtime::install(PolRuntime::from_sources(vec![(
        "d2.act".to_owned(),
        source.as_bytes().to_vec(),
    )]));
}

/// В какую МИРОВУЮ ТОЧКУ нацелена поза камеры.
///
/// [`Camera::focus_on`] ставит глаз в `цель − направление * `[`Camera::FOCUS_DISTANCE`], а
/// `yaw`/`pitch` берёт из того же направления — значит цель восстанавливается обратно ровно так.
fn aimed_point(pose: CameraPose) -> [f32; 3] {
    let (sin_yaw, cos_yaw) = pose.yaw_radians.sin_cos();
    let (sin_pitch, cos_pitch) = pose.pitch_radians.sin_cos();
    let forward = glam::Vec3::new(sin_yaw * cos_pitch, cos_yaw * cos_pitch, sin_pitch);
    (pose.position + forward * Camera::FOCUS_DISTANCE).to_array()
}

/// Крутить настоящие кадры, пока камера не отправится в полёт; вернуть точку, в которую её
/// нацелили. `None` — так и не отправилась.
fn first_flight_target(scene: &mut GameScene, frames: usize) -> Option<[f32; 3]> {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(50), &mut ctx);
        if let Some(destination) = scene.camera().flight_destination() {
            return Some(aimed_point(destination));
        }
    }
    None
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    glam::Vec3::from_array(a).distance(glam::Vec3::from_array(b))
}

/// ⭐ **Приёмка задачи: `camfocus(bartolomiu)` наводит камеру на самого Бартоломью.**
///
/// `[ДАН]` строка шипнутая — `_bartolomiu.act:7`, `on start` квеста `bartolomiu_1`:
/// `sscene(camfocus(bartolomiu) & wait(1) & say(player,shturm_start_game_05) & …)`, и `bartolomiu`
/// стоит в `Scripts/Spawn/h_house.txt`. Квест сюда не тянется (его старт — разговор с `samlee`),
/// поэтому глагол подан тем же способом, что во всех тестах C4: `strigger` на вход на карту.
///
/// Ничего не зовётся напрямую: грузится настоящий уровень, крутятся настоящие кадры
/// [`GpuScene::tick`] — тот же вызов, что делает оконный цикл, — и смотрится, куда уехала камера.
/// Под тестом сразу вся цепочка: объявление уровня, условие `context`, триггер, очередь актов,
/// `LeafAct::start`, `act_cam::focus_start`, `ScriptWorld::entity_position`,
/// `ScriptWorld::camera_move_to`, `GameScene::center_camera_on_over` и `Camera::focus_on`.
#[test]
fn camfocus_of_bartolomiu_really_aims_the_camera_at_him_on_h_house() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    campaign::reset();
    death_place::reset();
    install_campaign("strigger d2_look = context(h_house,0) : camfocus(bartolomiu).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let Some(bartolomiu) = scene
        .population_placements()
        .iter()
        .find(|placement| placement.sys_name == "bartolomiu")
        .map(|placement| placement.position)
    else {
        panic!("на h_house нет тела bartolomiu -- тест мерил бы пустоту");
    };

    let aimed = first_flight_target(&mut scene, 20).expect("камера так и не полетела");
    assert!(
        distance(aimed, bartolomiu) < 0.01,
        "камера нацелена в {aimed:?}, а Бартоломью стоит в {bartolomiu:?}"
    );
    // ...и это ПОЛЁТ, а не прыжок: полёт длится 0.5 + 0.1 с, то есть после 50 мс кадра он ещё в
    // воздухе, а камера уже не там, где была.
    assert!(
        scene.camera().is_flying(),
        "camfocus обязан лететь, а не телепортировать камеру"
    );
}

/// ⭐ **Убитое тело остаётся целью `camfocus` — на том месте, где упало.**
///
/// Это второй способ резолва, и на настоящей карте он проверяется одним способом: убить тело
/// (`GameScene::debug_kill_body` — тот же путь смерти, что у выстрела) и попросить `camfocus` по
/// его имени. Живого тела к тому моменту уже нет: [`ScriptWorld::entity_position`] не отдаёт
/// труп — ровно как реестр оригинала не отдаёт снятую сущность.
///
/// `[ДИЗ]` писатель этой карты — сам эмиттер смерти: `0x5D0143 lea ecx, [ebx + 0x3c]`,
/// `0x5D0146 call 0x5cf8d0`. Разбор — в [`kdgame::logic::pol::death_place`].
#[test]
fn a_body_that_died_is_still_a_camfocus_target_where_it_fell() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    campaign::reset();
    death_place::reset();
    // ⭐ Подписка на СМЕРТЬ, а не на ход: `on_dead(X)` — шипнутая форма (`strigger add_moru_fail =
    // on_dead(lor) : …`), и она держит проверку внутри хода игрока. Через смену хода тест ходить
    // не может: ход противника поднимает собственные наведения камеры (`EntityTake`), и первым
    // полётом оказался бы чужой.
    install_campaign("strigger d2_grave = on_dead(bartolomiu) : camfocus(bartolomiu).\n");
    let assets = Rc::new(Assets::new(base));
    let Ok(mut scene) = GameScene::load(Rc::clone(&assets), "h_house") else {
        return;
    };
    let Some((index, victim, fell_at)) = scene
        .population_placements()
        .iter()
        .enumerate()
        .find(|(_, placement)| placement.sys_name == "bartolomiu")
        .map(|(index, placement)| (index, placement.sys_name.clone(), placement.position))
    else {
        panic!("на h_house нет тела bartolomiu");
    };

    scene.debug_kill_body(index, None);
    assert_eq!(
        death_place::of(&victim),
        Some(fell_at),
        "путь смерти обязан занести место падения в реестр"
    );
    // ⭐ Без этой строки тест был бы пустым: место падения совпадает с позицией тела, и «навелись
    // на труп» не отличить от «навелись на могилу». Отличает вот что — ПЕРВЫЙ способ резолва трупа
    // уже не отдаёт, ровно как реестр сущностей оригинала не отдаёт снятую сущность.
    assert_eq!(
        ScriptWorld::entity_position(&scene, &victim),
        None,
        "мёртвое тело не должно отвечать на первый способ резолва"
    );

    let aimed = first_flight_target(&mut scene, 20).expect("камера так и не полетела");
    assert!(
        distance(aimed, fell_at) < 0.01,
        "камера нацелена в {aimed:?}, а тело упало в {fell_at:?}"
    );
}
