//! п.31 аудита 2026-09-28 (§A8): отправители реплик-событий банка `0x683E68`.
//!
//! До этой задачи банк/кубик/приоритетный арбитраж уже работали
//! ([`kdgame::logic::sound::SoundBridge::play_body_cue`], KDR-147, `parity_voice_lines.rs`),
//! но строки `enemy sighted` / `under fire` / `enemy died` / `critical miss` /
//! `saw termoplasma exlosion` / `treatment` / `hurt` никто не ПОСЫЛАЛ — «персы не говорят
//! при промахах» и немота NPC в бою. Здесь проверяются живые отправители:
//!
//! * `VisSndPlayer` (`sub_583BF0`) — кадра видимости отряда ([`GameScene::observe_squad_sight`])
//!   и «ходок увидел» ([`GameScene::interrupt_walk_on_new_enemy`]);
//! * `ShootSndPlayer` (`sub_5833B0`/`sub_583240`/`sub_5832E0`/`sub_583B20`) — прилёт пули
//!   (`apply_bullet_arrival`), детонация (`detonate_grenade`), смерть (`retire_dead_body`)
//!   и конец стрелковой активности (`advance_active_shot`);
//! * драйвер состояния тела (`sub_448B40` бит 4) — смена движения на `Hurt`
//!   (`note_action_played`).
//!
//! Пары стрелок/цель — соседние по `alignment.txt` фракции шипнутой расстановки
//! china_town: `soldier` (syndicate) ↔ `guard` (trade_coalition) — враги [ДАН
//! alignment.txt: enemies trade_coalition = `bar_guard syndicate`]. Наблюдатель отряда —
//! `player` карты h_house. Кубик везде из общего прибитого потока `rand()`
//! ([`kdgame::logic::rng::pin_seed`]), поэтому процентные тесты перебирают зерна, как
//! `parity_voice_lines.rs`.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::items::ItemTables;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCmd, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &std::path::Path, level: &str) -> bool {
    let there = base
        .join(format!("Data_unpacked/kdr_maps/Maps/{level}.mllev"))
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Maps/{level}.mllev"
    );
    there
}

/// Чистый уровень без вступительных актов — тот же приём, что у `parity_voice_lines`.
fn load(level: &str, seed: u32) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base, level) {
        return None;
    }
    kdgame::logic::pol::runtime::install(kdgame::logic::pol::runtime::PolRuntime::from_sources(
        Vec::new(),
    ));
    kdgame::logic::campaign::reset();
    kdgame::logic::squad::roster::reset();
    kdgame::logic::rng::pin_seed(Some(seed));
    let assets = Rc::new(Assets::new(base));
    let options = DebugOptions {
        possess_any: true,
        ..DebugOptions::default()
    };
    GameScene::load_debug(assets, level, &options, &SystemConfig::default()).ok()
}

/// Один настоящий кадр логики ([`GpuScene::tick`]) — в частности, прогон
/// [`GameScene::observe_squad_sight`], на котором висит `VisSndPlayer`.
fn run_frames(scene: &mut GameScene, frames: usize) -> SceneCmd {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut last = SceneCmd::Continue;
    for _ in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        last = scene.tick(Duration::from_millis(50), &mut ctx);
    }
    last
}

fn body_by_name(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("на уровне стоит {sys_name}"))
}

/// Есть ли в журнале реплик образец с одним из перечисленных стемов.
fn spoke(scene: &GameScene, stems: &[&str]) -> bool {
    scene
        .debug_voice_log()
        .iter()
        .any(|line| stems.iter().any(|stem| line.contains(stem)))
}

/// В ствол тела записывается детерминированный магазин.
fn set_rounds(scene: &mut GameScene, body: usize, tables: &ItemTables, count: i32) {
    let placement = scene.body_mut(body);
    if let Some((slot, _)) = kdgame::logic::carried::armed_slot(&placement.inventory, tables) {
        assert!(kdgame::logic::carried::set_rounds(
            &mut placement.inventory,
            slot,
            count
        ));
    }
}

/// Враждебная вооружённая пара china_town вплотную: `shooter_name` стреляет в `victim_name`
/// (syndicate ↔ trade_coalition — враги по `alignment.txt`). Возвращает `(shooter, victim)`.
fn hostile_pair(scene: &mut GameScene, shooter_name: &str, victim_name: &str) -> (usize, usize) {
    let shooter = body_by_name(scene, shooter_name);
    let victim = body_by_name(scene, victim_name);
    assert!(
        scene.body(victim).health.is_some(),
        "у {victim_name} есть пул — иначе фабрика выстрела откажет"
    );
    assert!(
        scene.debug_teleport_body_beside(victim, shooter),
        "телепорт вплотную"
    );
    (shooter, victim)
}

/// Телепорт жертвы на `cells` клеток от стрелка (первое удачное направление) — за порог
/// «в упор»: `shot_accuracy` внутри `accuracy_min_scatter` (0.3, [ДАН unit_inv.txt]) не
/// спрашивает ни стрелка, ни оружие — 100 % всегда. Промахи требуют дистанции.
fn teleport_away(scene: &mut GameScene, shooter: usize, victim: usize, cells: usize) -> bool {
    let origin = scene.body(shooter).hex;
    for dir in 0..kdgame::logic::grid::EDGES {
        let Some(grid) = scene.debug_grid() else {
            return false;
        };
        let Some((mut x, mut y)) = grid.coords(origin) else {
            return false;
        };
        let mut hex = origin;
        for _ in 0..cells {
            let Some((nx, ny)) = kdgame::logic::hex::neighbour(x, y, dir) else {
                break;
            };
            let Some(next) = grid.index(nx, ny) else {
                break;
            };
            x = nx;
            y = ny;
            hex = next;
        }
        if hex != origin && scene.debug_teleport_body(victim, hex) {
            return true;
        }
    }
    false
}

/// Один выстрел с полным прогоном активности (прилёт пули + `ActivityStatusSender` хвост).
fn fire_once(scene: &mut GameScene, tables: &ItemTables, shooter: usize, victim: usize) -> bool {
    scene.body_mut(shooter).current_mp = Some(500);
    set_rounds(scene, shooter, tables, 10);
    if !scene.debug_fire_between(shooter, victim) {
        return false;
    }
    scene.debug_finish_shot();
    true
}

/// ⭐ «Бьют по мне»: ЦЕЛЬ выстрела говорит `under fire` — `sub_5833B0` (case `6` шины
/// игры, рассылка — хвост `sub_5BA080` через `sub_5BAF80`), и в ПРОМАХЕ тоже: груз несёт
/// цель менеджера, а не результат. Точность стрелка — ноль, все пули летят мимо.
/// Говорит солдат (`soldier/uf_*`, [ДАН] 20 %).
#[test]
fn a_shot_at_a_hostile_makes_the_target_speak_under_fire_even_on_a_miss() {
    for seed in 1..=32u32 {
        let Some(mut scene) = load("china_town", seed) else {
            return;
        };
        let tables =
            Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"));
        let (shooter, victim) = hostile_pair(&mut scene, "guard", "soldier");
        scene.body_mut(shooter).accuracy = Some(0.0);
        assert!(
            teleport_away(&mut scene, shooter, victim, 4),
            "клетка в четырёх шагах нашлась"
        );
        assert!(fire_once(&mut scene, &tables, shooter, victim));
        if !scene.is_gone(victim) && spoke(&scene, &["soldier/uf_"]) {
            return;
        }
    }
    panic!("ни при одном из 32 зёрен кубик 20 % не лёг — так не бывает");
}

/// ⭐ «Ай»: НЕсмертельное попадание заказывает клип ранения (`Action::Hurt`), и той же
/// сменой состояния драйвер `sub_448B40` (бит 4) играет строку `hurt` ЖЕРТВЕ — «когда в
/// персонажа попадают, он говорит». Говорит солдат (`soldier/hurt_*`, [ДАН] 40 %).
#[test]
fn a_nonfatal_wound_makes_the_victim_speak_hurt() {
    for seed in 1..=32u32 {
        let Some(mut scene) = load("china_town", seed) else {
            return;
        };
        let tables =
            Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"));
        let (shooter, victim) = hostile_pair(&mut scene, "guard", "soldier");
        // Жертва не должна умереть: пул поднят в потолок.
        scene.body_mut(victim).health = Some(kdgame::logic::health::Health {
            current: 1_000_000,
            max: 1_000_000,
        });
        scene.body_mut(shooter).accuracy = Some(999.0);
        let mut spoke_hurt = false;
        for _ in 0..120 {
            if !fire_once(&mut scene, &tables, shooter, victim) {
                break;
            }
            if scene.is_gone(victim) {
                panic!("жертва с миллионом ОЗ не обязана умереть");
            }
            if spoke(&scene, &["soldier/hurt_"]) {
                spoke_hurt = true;
                break;
            }
        }
        if spoke_hurt {
            return;
        }
    }
    panic!("ни при одном из 32 зёрен кубик 40 % не лёг — так не бывает");
}

/// ⭐ «Три промаха подряд»: автомат `sub_583B20` (код сущности `43` от
/// `ActivityStatusSender`). ПЕРВЫЙ выстрел по цели только записывает её (поле цели у
/// оригинала с нуля — бит «снова та же» `sub_5833B0` ставит лишь со второго выстрела по
/// ней), счётчик растёт со ВТОРОГО промаха, и реплика `critical miss`
/// (`soldier/cm_*`, [ДАН] 40 %) звучит на ЧЕТВЁРТОМ выстреле серии. Точность ноль и
/// дистанция 4 клетки: `shot_accuracy` в упор не спрашивает стрелка (100 % всегда).
#[test]
fn three_missed_pulls_at_one_target_speak_critical_miss() {
    for seed in 1..=32u32 {
        let Some(mut scene) = load("china_town", seed) else {
            return;
        };
        let tables =
            Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"));
        let (shooter, victim) = hostile_pair(&mut scene, "soldier", "guard");
        scene.body_mut(shooter).accuracy = Some(0.0);
        assert!(
            teleport_away(&mut scene, shooter, victim, 4),
            "клетка в четырёх шагах нашлась"
        );
        for _ in 0..3 {
            assert!(fire_once(&mut scene, &tables, shooter, victim));
        }
        // Счётчик дошёл только до двух — реплики НЕ БЫЛО (кубик даже не бросался).
        assert!(
            !spoke(&scene, &["soldier/cm_"]),
            "после трёх промахов (счётчик 2) реплики нет: {:?}",
            scene.debug_voice_log()
        );
        assert!(fire_once(&mut scene, &tables, shooter, victim));
        if !scene.is_gone(victim) && spoke(&scene, &["soldier/cm_"]) {
            return;
        }
    }
    panic!("ни при одном из 32 зёрен кубик 40 % не лёг — так не бывает");
}

/// ⭐ «Враг умер» (позиционная ветка, ключ `18`): убийца с ЖИВОЙ стрелковой активностью
/// говорит `enemy died 3d:` — пуля ложится в `apply_bullet_arrival`, пока `active_shot`
/// ещё держит кадр (`sub_633800(entity+48)` оригинала). У солдата строка стопроцентная
/// ([ДАН] `soldier/ed_* =100 %`) — кубик не перебирается.
#[test]
fn killing_a_hostile_with_a_live_shot_speaks_enemy_died() {
    let Some(mut scene) = load("china_town", 1) else {
        return;
    };
    let tables = Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"));
    let (shooter, victim) = hostile_pair(&mut scene, "soldier", "guard");
    scene.body_mut(victim).health = Some(kdgame::logic::health::Health {
        current: 1,
        max: 1_000_000,
    });
    scene.body_mut(shooter).accuracy = Some(999.0);
    assert!(fire_once(&mut scene, &tables, shooter, victim));
    assert!(
        scene.is_gone(victim),
        "точность 999 в упор при ОЗ=1 обязана убить"
    );
    assert!(
        spoke(&scene, &["soldier/ed_"]),
        "убийца говорит enemy died: {:?}",
        scene.debug_voice_log()
    );
}

/// ⭐ «Враг умер» (плоская ветка, ключ `19`): разорванное на части ВРАЖДЕБНОЕ тело, которое
/// наблюдатель ВИДИТ, съедает позиционную ветку (`sub_5832E0`: путь A `continue` мимо пути
/// B). В шипнутых данных НИ ОДНА схема не несёт образцов `2d:` строки `enemy died`
/// ([ДАН] sounds.txt: все клетки — `3d:`), поэтому наблюдаемое следствие — тишина убийцы:
/// его стопроцентный `3d:` НЕ звучит, хотя все гейты пути B тоже открыты.
#[test]
fn a_torn_apart_hostile_death_eats_the_killers_enemy_died_line() {
    let Some(mut scene) = load("china_town", 1) else {
        return;
    };
    let (shooter, victim) = hostile_pair(&mut scene, "soldier", "guard");
    scene.debug_kill_body_torn_apart(victim, Some(shooter));
    assert!(
        !spoke(&scene, &["soldier/ed_"]),
        "плоская ветка съедает позиционную; у схем нет 2d-семплов — тишина. Журнал: {:?}",
        scene.debug_voice_log()
    );
    // Контраст: НЕразорванная смерть тем же убийцей (без окна прилёта) — гейт «стреляю»
    // закрыт, но гейты враждебности пути A/B здесь не при чём: проверяется, что молчание
    // выше — именно победа пути A, а не глухой гейт. Путь B закрыт отсутствием окна —
    // и это тоже тишина; различить их позволяет соседний тест с живой активностью.
}

/// ⭐ «Вижу взрыв термоплазмы»: `sub_583240` (case `1` шины игры) — сравнение имени
/// эффекта прилёта с глобалом `0x7071AC` = `"hit_large_plasma_explosion"` ([ДАН]
/// `ammunition.txt`: `plasma_grenade`/`plasma_small_missile`). Стрелявший говорит
/// `saw termoplasma exlosion` (у игрока `hacker/comment=90 %`).
#[test]
fn a_plasma_explosion_makes_the_shooter_say_he_saw_termoplasma() {
    for seed in 1..=32u32 {
        let Some(mut scene) = load("h_house", seed) else {
            return;
        };
        let shooter = body_by_name(&scene, "player");
        scene.debug_explosion_voice(shooter, None, "hit_large_plasma_explosion");
        if spoke(&scene, &["hacker/comment"]) {
            // Контраст: обычный взрыв той же двери реплики НЕ рождает.
            scene.debug_explosion_voice(shooter, None, "hit_medium_g_explosion");
            let count = scene
                .debug_voice_log()
                .iter()
                .filter(|line| line.contains("hacker/comment"))
                .count();
            assert_eq!(count, 1, "не-плазменный взрыв молчит");
            return;
        }
    }
    panic!("ни при одном из 32 зёрен кубик 90 % не лёг — так не бывает");
}

/// ⭐ «Увидел врага» — эскалация опасности: первая встреча с враждебным контролёром
/// (subteam `police` — враг игрока; `danger_points` = 5) ВЫРОСЛА против пустого максимума,
/// значит идёт строка `treatment low:` (порог `sub_5816F0`: ≤ 30 → low), а НЕ простой
/// `enemy sighted`.
#[test]
fn a_first_sighting_of_a_hostile_speaks_treatment_low() {
    for seed in 1..=32u32 {
        let Some(mut scene) = load("h_house", seed) else {
            return;
        };
        let player = body_by_name(&scene, "player");
        let victim = scene
            .bodies()
            .find(|(index, placement)| {
                placement.sys_name == "controller"
                    && !scene.debug_visible_bodies(player).contains(index)
            })
            .map(|(index, _)| index)
            .expect("на h_house есть контролёр вне стартовой видимости");
        run_frames(&mut scene, 1);
        assert!(scene.debug_teleport_body_beside(victim, player));
        run_frames(&mut scene, 1);
        if scene
            .debug_voice_log()
            .iter()
            .any(|line| line.contains("hacker/tr_low_"))
        {
            return;
        }
    }
    panic!("ни при одном из 32 зёрен кубик 10 % не лёг — так не бывает");
}

/// ⭐ «Увидел врага» — простая строка: враждебное тело с НУЛЁВОЙ опасностью не растит
/// максимум (`0 <= 0`), значит — `enemy sighted` (ключ `4`), без эскалации.
/// `danger_points` припечатан нулём тем же полем, которым его пишет расстановка.
#[test]
fn a_zero_danger_hostile_sighting_speaks_enemy_sighted() {
    for seed in 1..=32u32 {
        let Some(mut scene) = load("h_house", seed) else {
            return;
        };
        let player = body_by_name(&scene, "player");
        let victim = scene
            .bodies()
            .find(|(index, placement)| {
                placement.sys_name == "controller"
                    && !scene.debug_visible_bodies(player).contains(index)
            })
            .map(|(index, _)| index)
            .expect("на h_house есть контролёр вне стартовой видимости");
        scene.body_mut(victim).danger_points = 0;
        run_frames(&mut scene, 1);
        assert!(scene.debug_teleport_body_beside(victim, player));
        run_frames(&mut scene, 1);
        if scene
            .debug_voice_log()
            .iter()
            .any(|line| line.contains("hacker/es_"))
        {
            return;
        }
    }
    panic!("ни при одном из 32 зёрен кубик 40 % не лёг — так не бывает");
}

/// ⭐ «Девушка»: `sub_581FA0` — гейт по ИМЕНИ СХЕМЫ цели (`stripper`/`high_stripper`,
/// глобалы `0x7071A4`/`A8`), БЕЗ враждебности. Простой способ получить такую схему на
/// боевой карте — переименовать ближайшее гражданское тело: для проверки нужен только
/// `sys_name`, банк говорит НАБЛЮДАТЕЛЬ.
#[test]
fn a_newly_seen_stripper_speaks_pretty_girl() {
    for seed in 1..=32u32 {
        let Some(mut scene) = load("h_house", seed) else {
            return;
        };
        let player = body_by_name(&scene, "player");
        let victim = scene
            .bodies()
            .find(|(index, placement)| {
                placement.sys_name == "housewife"
                    && !scene.debug_visible_bodies(player).contains(index)
            })
            .map(|(index, _)| index)
            .expect("на h_house есть домохозяйка вне стартовой видимости");
        scene.body_mut(victim).sys_name = "stripper".to_owned();
        run_frames(&mut scene, 1);
        assert!(scene.debug_teleport_body_beside(victim, player));
        run_frames(&mut scene, 1);
        if scene
            .debug_voice_log()
            .iter()
            .any(|line| line.contains("hacker/pg_"))
        {
            return;
        }
    }
    panic!("ни при одном из 32 зёрен кубик 90 % не лёг — так не бывает");
}

/// ⭐ Детерминизм кубика: одно и то же зерно и одна и та же цепочка реплик дают
/// ПОБАЙТОВО одинаковый журнал — «звучать ли» и «какой файл» идут из одного прибитого
/// потока `rand()` (`sub_445AD0`). Цепочка — событие-взрыв (две кости на реплику, никаких
/// иных бросков): сравнивать осмысленно можно только ЗВУКОВОЙ жребий, потому что игровые
/// броски (зоны/клипы) крутит движковый генератор, сеемый ЧАСАМИ — то же
/// `time64`-зерно, что у оригинала, и это его собственная, документированная
/// недетерминированность.
#[test]
fn the_same_seed_replays_the_same_voice_log() {
    let mut first: Option<Vec<String>> = None;
    for _ in 0..2 {
        let Some(mut scene) = load("h_house", 0x5eed_0007) else {
            return;
        };
        let shooter = body_by_name(&scene, "player");
        for effect in [
            "hit_large_plasma_explosion",
            "hit_large_plasma_explosion",
            "hit_medium_g_explosion",
            "hit_large_plasma_explosion",
            "hit_large_plasma_explosion",
        ] {
            scene.debug_explosion_voice(shooter, None, effect);
        }
        let log = scene.debug_voice_log().to_vec();
        if let Some(first) = &first {
            assert_eq!(
                &log, first,
                "одно зерно — один и тот же журнал реплик, побайтово"
            );
        } else {
            assert!(!log.is_empty(), "90 % × четыре плазмы — журнал не пуст");
            first = Some(log);
        }
    }
}
