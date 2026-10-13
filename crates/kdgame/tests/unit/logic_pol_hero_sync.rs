//! Hero-состояние POL-реестра обязано следовать за скриптовыми глаголами отряда. Сцена спасения
//! Томаса (`__sys.act:121-137`): `moru_win_trigger` снимает Мору `remove_hero(moru)`, исчезновение
//! Мору и Томаса взводят `moru_disappear`/`tomas_disappear` на `nohero(moru) & moru_win > 0`.
//! Симптом: после смерти Лора тела не исчезали — hero-состояние реестра
//! ([`kdgame::logic::pol::registry::Registry::set_hero`]) синхронизировалось ТОЛЬКО при входе на
//! уровень ([`PolRuntime::enter_level`]), а `force_add_hero`/`add_hero`/`remove_hero` писали ростер
//! и отряд (`ScriptWorld::roster_set`/`squad_add`/`squad_remove`), реестр не уведомляя. ⚠️
//! СОБЫТИЯМИ: кампания парсером, кадры [`PolRuntime::tick`], наблюдаются мир-шпион и реестр.
//! Мини-кампания — выжимка `__sys.act:121-137`: `sscene(runz|…)` выкинута, `inc(moru_win)`
//! перенесён из `samlee___2a / on success` в акт триггера, триггеры исчезновения — дословно.

use kdgame::logic::alignment::Relation;
use kdgame::logic::pol::runtime::PolRuntime;
use kdgame::logic::pol::world::{MoveGait, MoveTarget, ScriptMove, ScriptWorld};

/// Секунд в кадре: больше игрового, чтобы `wait` не растягивал прогон (приём
/// `tests/logic_pol_quest.rs`).
const DT: f32 = 0.5;

/// Сколько кадров тест готов ждать. Самый долгий акт здесь — окно вербовки, и то
/// отвечает сразу; сотни кадров — порядок запаса.
const SETTLE: usize = 200;

/// Мир, который записывает, о чём его попросили, и больше ничего не умеет.
#[derive(Debug, Default)]
struct HeroSpyWorld {
    /// Каждый `disappear(X)` — то самое «тело снято с карты», ради чего всё затевалось.
    disappeared: Vec<String>,
    /// Каждый `roster_set(X, allowed)` — ростер-половина `PoL::HeroAct`.
    roster: Vec<(String, bool)>,
    /// Каждый `squad_add(X)` — отрядная половина.
    joined: Vec<String>,
    /// Каждый `squad_remove(X)`.
    left: Vec<String>,
}

impl ScriptWorld for HeroSpyWorld {
    fn spawn_by_sys_id(&mut self, _sys_id: &str) -> usize {
        0
    }

    fn disappear(&mut self, sys_id: &str) -> usize {
        self.disappeared.push(sys_id.to_owned());
        1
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

    fn roster_set(&mut self, sys_id: &str, allowed: bool) {
        self.roster.push((sys_id.to_owned(), allowed));
    }

    fn squad_add(&mut self, sys_id: &str) -> bool {
        self.joined.push(sys_id.to_owned());
        true
    }

    fn squad_remove(&mut self, sys_id: &str) -> bool {
        self.left.push(sys_id.to_owned());
        true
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

    fn say_show(&mut self, _who: &str, _phrase_key: &str) -> bool {
        false
    }

    fn say_window_open(&self) -> bool {
        false
    }

    fn say_finish(&mut self) {}
}

/// Прогнать кадры до пустой очереди (с запасом) — «мир осел».
fn drain(runtime: &mut PolRuntime, world: &mut dyn ScriptWorld) {
    for _ in 0..SETTLE {
        runtime.tick(DT, world);
        if runtime.queue().is_empty() {
            // Ещё один: акт, кончившийся этим кадром, обязан успеть начаться.
            runtime.tick(DT, world);
            if runtime.queue().is_empty() {
                return;
            }
        }
    }
    panic!("очередь актов не опустела за {SETTLE} кадров");
}

/// Выжимка `__sys.act:121-137` — см. заголовок файла.
const MORU_WIN: &str = "\
counter moru_win;
counter freezone_depot_s;
strigger moru_win_trigger = context(freezone) & on_dead(lor) & hero(moru) : inc(moru_win) & remove_hero(moru) & inc(freezone_depot_s).
trigger moru_disappear = (context(china_town) | context(freezone) | context(h_house)) & alive(moru) & nohero(moru) & moru_win > 0 : disappear(moru).
trigger tomas_disappear = context(freezone) & alive(tomas) & nohero(moru) & moru_win > 0 : disappear(tomas).";

/// **`remove_hero` внутри уровня обязан открыть `nohero(moru)` в тот же кадр, что у оригинала.**
/// Путь целиком: смерть Лора → `moru_win_trigger` → акт (`inc`, `remove_hero`, `inc`) → применение
/// эффектов → hero-листья пересчитаны → `moru_disappear`/`tomas_disappear` взводятся → их акты
/// снимают тела миром.
#[test]
fn remove_hero_inside_a_level_reopens_the_disappear_triggers() {
    let mut runtime = PolRuntime::from_sources(vec![(
        "moru_win.act".to_owned(),
        MORU_WIN.as_bytes().to_vec(),
    )]);
    let mut world = HeroSpyWorld::default();

    // Мору пришёл на карту В ОТРЯДЕ — так же, как в игре: он вербовался на
    // china_town, и партия переехала. `enter_level` — единственный ДО фикса
    // писатель hero-состояния, поэтому предусловие через него и ставится.
    runtime.enter_level("freezone", 0, &["player".to_owned(), "moru".to_owned()]);
    drain(&mut runtime, &mut world);
    assert!(
        runtime.registry().is_hero("moru"),
        "предусловие: Мору в отряде, hero(moru) истинен"
    );

    // Лор погибает от руки игрока — `moru_win_trigger` стреляет.
    runtime.body_died("lor", true, [0.0; 3]);
    drain(&mut runtime, &mut world);

    assert!(
        !runtime.registry().is_hero("moru"),
        "remove_hero(moru) внутри уровня обязан снять hero-бит реестра"
    );
    assert_eq!(
        runtime.counter("moru_win"),
        Some(1),
        "счётчик сцены взведён — исчезновение разрешено"
    );
    assert_eq!(
        runtime.counter("freezone_depot_s"),
        Some(1),
        "хвост триггера доигран"
    );
    assert!(
        world.disappeared.contains(&"moru".to_owned()),
        "moru_disappear обязан снять тело Мору; мир видел: {:?}",
        world.disappeared
    );
    assert!(
        world.disappeared.contains(&"tomas".to_owned()),
        "tomas_disappear обязан снять тело Томаса; мир видел: {:?}",
        world.disappeared
    );
}

/// **`force_add_hero` обязан ОТКРЫТЬ `hero(X)`.** `_rejoining.act` держит «возвращение в отряд» на
/// `hero(...)`: вербовка через триггер писала ростер и отряд, но не реестр, и ветка `hero(katrin)`
/// оставалась мёртвой.
#[test]
fn force_add_hero_inside_a_level_opens_the_hero_fact() {
    let mut runtime = PolRuntime::from_sources(vec![(
        "rejoin.act".to_owned(),
        "counter c; strigger rejoin = on_use(rejoin) : force_add_hero(katrin)."
            .as_bytes()
            .to_vec(),
    )]);
    let mut world = HeroSpyWorld::default();

    runtime.enter_level("freezone", 0, &["player".to_owned()]);
    drain(&mut runtime, &mut world);
    assert!(
        !runtime.registry().is_hero("katrin"),
        "предусловие: Катрин ещё не допущена"
    );

    runtime.object_used("rejoin", None);
    drain(&mut runtime, &mut world);

    assert!(
        runtime.registry().is_hero("katrin"),
        "force_add_hero обязан допустить Катрин в реестре, а не только в ростере"
    );
    assert!(
        world.roster.contains(&("katrin".to_owned(), true)),
        "ростер-половина не пропала: {:?}",
        world.roster
    );
    assert!(
        world.joined.contains(&"katrin".to_owned()),
        "отрядная половина не пропала: {:?}",
        world.joined
    );
}

/// **Отказ игрока оставляет `hero(X)` ложным.** `PoL::HeroCondition::Update` (`sub_62D510`) не
/// доверяет событию, а перечитывает мир: истина = сторона тела X `sub_516670 == 4` (игрок), а
/// событие приходит только от реального изменения состава (`sub_556470`). Ростер-счётчик
/// `sub_5D11E0` → `sub_5C9640` к условию не относится. Ловушка: ветки `prison_*_trigger`
/// (`nohero(jerom) & nohero(tony) & hero(job)`) при отказанном Джероме запускали сразу две сцены.
#[test]
fn a_refused_add_hero_does_not_raise_the_hero_condition() {
    let mut runtime = PolRuntime::from_sources(vec![(
        "ask.act".to_owned(),
        "counter c; strigger offer = on_use(offer) : add_hero(katrin)."
            .as_bytes()
            .to_vec(),
    )]);
    let mut world = RefusingWorld::default();

    runtime.enter_level("freezone", 0, &["player".to_owned()]);
    drain(&mut runtime, &mut world);

    runtime.object_used("offer", None);
    drain(&mut runtime, &mut world);

    assert!(
        !runtime.registry().is_hero("katrin"),
        "отказ игрока: тело не на стороне игрока, hero(katrin) ложно"
    );
    assert!(
        world.left.is_empty() && world.joined.is_empty(),
        "отказ не вступает: {:?}",
        world.joined
    );
}

/// Согласие игрока и успешное вступление поднимают `hero(X)`.
#[test]
fn an_accepted_add_hero_raises_the_hero_condition() {
    let mut runtime = PolRuntime::from_sources(vec![(
        "ask.act".to_owned(),
        "counter c; strigger offer = on_use(offer) : add_hero(katrin)."
            .as_bytes()
            .to_vec(),
    )]);
    let mut world = RefusingWorld {
        accept: true,
        ..RefusingWorld::default()
    };

    runtime.enter_level("freezone", 0, &["player".to_owned()]);
    drain(&mut runtime, &mut world);
    runtime.object_used("offer", None);
    drain(&mut runtime, &mut world);

    assert_eq!(world.joined, ["katrin"]);
    assert!(runtime.registry().is_hero("katrin"));
}

/// Мир, в котором вопрос вербовки поднимается и игрок отвечает «Нет»
/// (умолчание [`ScriptWorld::recruit_ask`] — «спрашивать не на чем», что
/// ведёт себя как `force_add_hero`; здесь нужен именно вопрос).
#[derive(Debug, Default)]
struct RefusingWorld {
    /// Ответ игрока на вопрос вербовки.
    accept: bool,
    joined: Vec<String>,
    left: Vec<String>,
}

impl ScriptWorld for RefusingWorld {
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

    fn squad_add(&mut self, sys_id: &str) -> bool {
        self.joined.push(sys_id.to_owned());
        true
    }

    fn squad_remove(&mut self, sys_id: &str) -> bool {
        self.left.push(sys_id.to_owned());
        true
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

    fn say_show(&mut self, _who: &str, _phrase_key: &str) -> bool {
        false
    }

    fn say_window_open(&self) -> bool {
        false
    }

    fn say_finish(&mut self) {}

    fn recruit_ask(&mut self, _sys_id: &str) -> kdgame::logic::pol::world::RecruitAsk {
        kdgame::logic::pol::world::RecruitAsk::Asked
    }

    fn recruit_answer(&mut self) -> Option<bool> {
        Some(self.accept)
    }
}
