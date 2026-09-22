//! ⭐ Сцена спасения Томаса целиком — `__sys.act:121-141`, настоящий freezone, настоящая
//! шипнутая кампания, кадры [`GpuScene::tick`].
//!
//! Путь владельца: Мору в отряде, Лор погибает от руки игрока на freezone —
//! `moru_win_trigger` (`context(freezone) & on_dead(lor) & hero(moru)`) играет
//! `moru_win_act`: Мору бежит к двери склада, `open(depot_s)`, `destruct(depot01a)`
//! (решётка, за которой сидит Томас), пять реплик, оба бегут к `moru_leave`, и триггеры
//! `moru_disappear`/`tomas_disappear` снимают тела. До двух фиксов этой связки сцена
//! ломалась дважды: `remove_hero` не открывал `nohero(moru)` (исчезновение не стреляло
//! вообще), а `destruct(depot01a)` молча отказывал на записи без прочности.
//!
//! # Почему предусловия через probe-триггеры
//!
//! `moru_win = 1` ставит `samlee___2a / on success`, а `hero(moru)` — `add_hero` из
//! `add_moru`; обе цепочки начинаются на china_town (разговоры с Сэм Ли и Мору) и на
//! freezone не воспроизводимы: Сэм Ли на этой карте не спавнится. Тела Мору на freezone
//! тоже нет — в игре он приезжает В ОТРЯДЕ (перенос партии), которого у отдельной
//! загрузки сцены нет; сам глагол `disappear(moru)` без тела честно снимает ноль тел
//! (ветка «no such body» оригинала), а его СИНХРОНИЗАЦИЮ покрывает
//! `tests/logic_pol_hero_sync.rs`. Поэтому probe-триггеры досылают ровно два факта
//! (`hero(moru)`, `moru_win = 1`) теми же глаголами (`force_add_hero`, `inc`), какими
//! их досылает кампания, — а ВСЯ сцена и оба триггера исчезновения берутся из
//! шипнутого `__sys.act` без единой правки.
//!
//! Пропуск, если корпус не смонтирован.

use kdgame::level::scene::GameScene;
use kdgame::logic::pol::runtime::{self, PolRuntime, ACTS_DIRECTORY};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// Сколько кадров по 50 мс тест готов ждать конца сцены. Внутри `moru_win_act` —
/// `wait(1)` и пара `runz` через полкарты; 1200 кадров = минута игрового времени,
/// с запасом на стартовые сцены freezone.
const FRAME_LIMIT: usize = 1200;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    let acts = base
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    let map = base
        .join("Data_unpacked/kdr_maps/Maps/freezone.mllev")
        .is_file();
    assert!(
        (acts && map) || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Scripts/acts или Maps/freezone.mllev"
    );
    acts && map
}

/// Шипнутая кампания ЦЕЛИКОМ плюс два probe-триггера предусловий (см. заголовок файла).
fn shipped_campaign_with_probes(assets: &Assets) -> PolRuntime {
    let mut sources: Vec<(String, Vec<u8>)> = Vec::new();
    for logical in assets.list_directory(ACTS_DIRECTORY) {
        if !logical.ends_with(".act") {
            continue;
        }
        let path = assets.asset(&logical);
        let name = logical.rsplit('/').next().unwrap_or(&logical).to_owned();
        match std::fs::read(&path) {
            Ok(bytes) => sources.push((name, bytes)),
            Err(error) => eprintln!("kdr pol: {logical} could not be read ({error})"),
        }
    }
    sources.push((
        "moru_probe.act".to_owned(),
        "strigger moru_join_probe = on_use(moru_join_probe) : force_add_hero(moru).\n\
         strigger moru_win_probe = on_use(moru_win_probe) : inc(moru_win)."
            .as_bytes()
            .to_vec(),
    ));
    let mut runtime = PolRuntime::from_sources(sources);
    runtime.load_data(assets);
    runtime
}

/// Один настоящий кадр уровня — [`GpuScene::tick`], как его делает оконный цикл.
fn frame(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_millis(50), &mut ctx);
    // Реплика ждёт игрока — закрываем тем же швом, что и клавиша (E1).
    scene.debug_dismiss_line();
}

fn counter(name: &str) -> Option<i32> {
    runtime::peek(|campaign| campaign.counter(name)).flatten()
}

/// События `object_smash` по имени из телеметрии трассы.
fn smash_events(scene: &mut GameScene, name: &str) -> Vec<String> {
    scene
        .debug_drain_trace()
        .into_iter()
        .filter(|event| {
            event.kind == "object_smash" && event.data.contains(&format!("name={name}"))
        })
        .map(|event| event.data)
        .collect()
}

fn alive(scene: &GameScene, sys_name: &str) -> bool {
    scene
        .bodies()
        .any(|(_, placement)| placement.sys_name == sys_name && !placement.is_gone())
}

/// ⭐ **Сцена доигрывается: счётчик, решётка, дверь и Томас исчезают.**
#[test]
fn after_lor_dies_the_moru_win_scene_runs_and_tomas_leaves_the_level() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base));
    runtime::install(shipped_campaign_with_probes(&assets));
    let mut scene = GameScene::load(Rc::clone(&assets), "freezone").expect("реальный freezone");

    // Осадка загрузки: стартовые триггеры freezone отыграли, журнал трассы чист.
    for _ in 0..40 {
        frame(&mut scene);
    }
    scene.debug_drain_trace();
    assert!(
        alive(&scene, "tomas"),
        "предусловие: Томас сидит за решёткой"
    );
    assert!(alive(&scene, "lor"), "предусловие: Лор жив");
    assert_eq!(
        counter("moru_win"),
        Some(0),
        "предусловие: сцена спасения ещё не разрешена"
    );

    // Предусловия кампании теми же глаголами: Мору допущен (замена «он в отряде»)
    // и samlee___2a закрыта (замена разговора). Кадры доигрывают акты probe-триггеров.
    runtime::with(&assets, |rt| {
        rt.object_used("moru_join_probe", None);
        rt.object_used("moru_win_probe", None);
    });
    for _ in 0..40 {
        frame(&mut scene);
    }
    assert_eq!(
        runtime::peek(|rt| rt.registry().is_hero("moru")),
        Some(true),
        "предусловие: hero(moru) открыт (фикс A)"
    );
    assert_eq!(counter("moru_win"), Some(1), "предусловие: сцена разрешена");

    // Лор погибает от руки игрока — тот же `body_died`, что зовёт смерть тела.
    let lor = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "lor" && !placement.is_gone())
        .map(|(number, _)| number)
        .expect("Лор на карте");
    scene.debug_kill_body(lor, None);

    // Сцена `moru_win_act` + оба триггера исчезновения — до устойчивого состояния.
    let mut smash: Vec<String> = Vec::new();
    let mut depth_zero_seen = false;
    for _ in 0..FRAME_LIMIT {
        frame(&mut scene);
        smash.extend(smash_events(&mut scene, "depot01a"));
        if runtime::peek(|rt| rt.queue().is_empty()) == Some(true) && scene.debug_scene_depth() == 0
        {
            depth_zero_seen = true;
            break;
        }
    }
    assert!(
        depth_zero_seen,
        "очередь/сцена не осели за {FRAME_LIMIT} кадров — moru_win_act где-то стоит"
    );

    // 1) Хвост триггера: `inc(freezone_depot_s)` доигран.
    assert_eq!(
        counter("freezone_depot_s"),
        Some(1),
        "moru_win_trigger обязан доиграть до inc(freezone_depot_s)"
    );
    // 2) Решётка склада снята script-разрушением (фикс B).
    assert_eq!(
        smash.len(),
        1,
        "destruct(depot01a) обязан снять решётку ровно один раз: {smash:?}"
    );
    // 3) Томас снят с карты `tomas_disappear` (фикс A: nohero(moru) открылся).
    assert!(
        !alive(&scene, "tomas"),
        "tomas_disappear обязан снять Томаса после сцены"
    );
}

/// ⭐ **Повторный вход в разрешённое состояние не взрывает ничего: триггер на
/// фронте `on_dead`, а не на уровне.** Вторая смерть тела Лора невозможна, поэтому
/// здесь проверяется скромное: после осадки счётчики стоят на месте и тело Томаса
/// не «возрождается» повторными кадрами.
#[test]
fn the_settled_scene_stays_settled() {
    let base = game_dir();
    if !corpus_available(&base) {
        return;
    }
    runtime::reset();
    let assets = Rc::new(Assets::new(base));
    runtime::install(shipped_campaign_with_probes(&assets));
    let mut scene = GameScene::load(Rc::clone(&assets), "freezone").expect("реальный freezone");

    for _ in 0..40 {
        frame(&mut scene);
    }
    scene.debug_drain_trace();
    runtime::with(&assets, |rt| {
        rt.object_used("moru_join_probe", None);
        rt.object_used("moru_win_probe", None);
    });
    for _ in 0..40 {
        frame(&mut scene);
    }
    let lor = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "lor" && !placement.is_gone())
        .map(|(number, _)| number)
        .expect("Лор на карте");
    scene.debug_kill_body(lor, None);
    for _ in 0..FRAME_LIMIT {
        frame(&mut scene);
        if runtime::peek(|rt| rt.queue().is_empty()) == Some(true) && scene.debug_scene_depth() == 0
        {
            break;
        }
    }

    let depot = counter("freezone_depot_s");
    assert!(!alive(&scene, "tomas"), "Томас снят после сцены");
    for _ in 0..100 {
        frame(&mut scene);
    }
    assert_eq!(counter("freezone_depot_s"), depot, "счётчик не ползёт");
    assert!(
        !alive(&scene, "tomas"),
        "Томас не возвращается повторными кадрами"
    );
}
