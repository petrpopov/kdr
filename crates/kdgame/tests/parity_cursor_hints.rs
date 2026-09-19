//! KDR-147 / волна 6 (TD-H02): курсор сообщает ПОЛНЫЙ результат проверки, а не только имя.
//!
//! Контракт — `docs/audit/2026-09-12-top-down-parity.md` §6 TD-H02: оригинальный тракт
//! `56EE90 → 55F580 → 47B760 → 47AB80` несёт ЧЕТЫРЕ независимые строки/цвета (имя зелёным,
//! стоимость, вероятность/дистанция, причина отказа — по активному менеджеру курсора). До этой
//! волны `GameScene::cursor_hint_lines` заполнял только `lines[0]` именем тела.
//!
//! Главный принцип проверки: **факты и отказы читаются теми же предикатами, которыми гейтится
//! клик**, — лечение через гейт `use_medikit`, стрельба через `attack::resolve_pull` с нулём
//! выстрелов (тот же вызов, что стоит на фабрике клика), а не вторыми копиями правил. Отказ
//! в подсказке и отказ клика потому не могут разойтись. Тесты ведутся настоящими путями:
//! `Ctrl` — `on_event(UiEvent::Key)`, клик — `debug_tactical_click`, наведение —
//! `debug_set_cursor_body`, строки — `debug_cursor_hint_lines` (тот же вызов, что делает кадр).

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::cursor_manager::CursorManager;
use kdgame::logic::cursors::{HINT_REFUSAL, HINT_TEXT};
use kdgame::logic::items::ItemTables;
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &std::path::Path) -> bool {
    base.join("Data_unpacked").is_dir() || base.join("Data").is_dir()
}

/// Чистый уровень без вступительных актов — тот же приём, что у `parity_voice_lines`.
fn load(level: &str, seed: u32) -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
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
    let mut scene =
        GameScene::load_debug(assets, level, &options, &SystemConfig::default()).ok()?;
    scene.debug_set_frame_size(1024, 768);
    Some(scene)
}

/// `Ctrl` ЗАЖИМАЕТСЯ настоящим вводом и не отпускается — курсорная развилка
/// `10 Treatment : 7 Attack` читает именно «клавиша держится» (`byte_70DC88[DIK]`).
fn press_ctrl(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut scene_ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.on_event(
        UiEvent::Key {
            code: KeyCode::ControlLeft,
            state: UiElementState::Pressed,
            repeat: false,
        },
        &mut scene_ctx,
    );
}

fn body_by_name(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("на уровне стоит {sys_name}"))
}

/// Актёр ставится на соседнюю СВОБОДНУЮ клетку пациента — гексами, как в
/// `parity_voice_lines`: подход «цены с подходом» считается ВОЛНОЙ по гексам
/// (`blocker_toward`), и `cost == 1` («вплотную») отвечает только соседний гекс.
fn stand_beside(scene: &mut GameScene, actor: usize, patient: usize) {
    let spot = (0..kdgame::logic::grid::EDGES).find_map(|dir| {
        let grid = scene.debug_grid()?;
        let (x, y) = grid.coords(scene.body(patient).hex)?;
        let (nx, ny) = kdgame::logic::hex::neighbour(x, y, dir)?;
        let hex = grid.index(nx, ny)?;
        scene.debug_teleport_body(actor, hex).then_some(hex)
    });
    assert!(spot.is_some(), "у клетки пациента есть соседний гекс");
}

/// Пациент: живое тело с непустым отображаемым именем (пустое имя подсказку гасит —
/// оригинальное правило `sub_55F580`), не сам актёр.
fn patient_of(scene: &GameScene, actor: usize) -> usize {
    scene
        .bodies()
        .find(|(number, placement)| {
            *number != actor
                && !placement.display_name.is_empty()
                && placement.health.is_some()
                && !placement.is_gone()
        })
        .map(|(number, _)| number)
        .expect("на china_town есть живое тело с именем")
}

/// ⭐ **TD-H02, лечение: наведение на лечимого пациента с аптечкой — имя + цена.**
///
/// Оригинал: `TreatmentCursorMgr::test` (`sub_5658F0`) пишет имя зелёным и числовые строки;
/// порт обязан показывать ЦЕНУ действия. Цена — вторая строка подсказки, и читается она
/// вердиктом `GameScene::treatment_verdict`, которым гейтится клик (`use_medikit`):
/// «цена с подходом» в форме курсора взлома `0x5625DD` —
/// `(клеток волны − 1) × mp_per_hex + mp_to_activate`; актёр подведён вплотную,
/// поэтому подход нулевой и ожидание — голая цена аптечки из `equipment.txt`.
#[test]
fn hovering_a_healable_patient_shows_his_name_and_the_price() {
    let Some(mut scene) = load("china_town", 0x0d02) else {
        return;
    };
    let tables = Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"));
    let actor = scene.debug_spawn_at("stormtrooper_2", 2651);
    assert_ne!(actor, 0, "актёр заспавнился");
    assert!(
        scene.debug_arm_medikit(actor, "standart_medikit", Some(24)),
        "аптечка в руке — иначе Ctrl даёт Attack, а не Treatment"
    );
    let patient = patient_of(&scene, actor);
    assert!(
        scene.debug_give_medikit(patient, "standart_medikit"),
        "у пациента есть аптечка — её цену и показывает строка"
    );
    assert!(scene.debug_select(actor), "актёр выделен");
    stand_beside(&mut scene, actor, patient);
    // Вне боя баланс МП не спрашивается — гейт цены не мешает подсказке.
    scene.debug_pin_combat_mode(Some(false));

    scene.debug_set_cursor_body(Some(patient));
    press_ctrl(&mut scene);
    let (manager, kind) = scene.debug_cursor_over_pick(1024, 768);
    assert_eq!(manager, CursorManager::Treatment, "Ctrl + аптечка в руке");
    assert_eq!(kind, Some(kdgame::logic::cursors::CursorKind::Pickup));

    let lines = scene.debug_cursor_hint_lines();
    let name = scene.body(patient).display_name.clone();
    assert_eq!(
        lines[0],
        Some((name, HINT_TEXT)),
        "первая строка — отображаемое имя пациента, зелёным"
    );
    let price = tables
        .equipment
        .get("standart_medikit")
        .and_then(|row| row.mp_to_activate)
        .unwrap_or(0);
    assert_eq!(
        lines[1],
        Some((price.to_string(), HINT_TEXT)),
        "вторая строка — цена лечения из `equipment.txt`, тот же вердикт, что гейтит клик"
    );
}

/// ⭐ **TD-H02, лечение без МП: имя + ПРИЧИНА ОТКАЗА, и клик отказывает ТОЙ ЖЕ проверкой.**
///
/// В бою (`sub_5C3800()` != 0) гейт цены лечения — `mp < mp_to_activate` ДО списания —
/// даёт строку `aiu_no_mps_for_treat` красным (`HINT_REFUSAL`); клик (`debug_tactical_click`,
/// тот же диспетчер, что у настоящего ввода) обязан отказать тем же вердиктом: здоровье
/// не тронуто, аптечка не сожжена, в ленте — та же строка отказа, и никакого вопроса.
#[test]
fn a_patient_out_of_move_points_shows_the_refusal_and_the_click_refuses_the_same_way() {
    let Some(mut scene) = load("china_town", 0x0d02) else {
        return;
    };
    let actor = scene.debug_spawn_at("stormtrooper_2", 2651);
    assert_ne!(actor, 0, "актёр заспавнился");
    assert!(scene.debug_arm_medikit(actor, "standart_medikit", Some(24)));
    let patient = patient_of(&scene, actor);
    assert!(scene.debug_give_medikit(patient, "standart_medikit"));
    assert!(scene.debug_select(actor));
    stand_beside(&mut scene, actor, patient);
    // Боевой режим и пустой баланс ЛЕКАРЯ: гейт цены (518DF0 — расход MP лечащего,
    // аудит §4) обязан отказать. Субъект вердикта — выделенный лекарь, не пациент.
    scene.debug_pin_combat_mode(Some(true));
    scene.body_mut(actor).current_mp = Some(0);

    scene.debug_set_cursor_body(Some(patient));
    press_ctrl(&mut scene);
    let (manager, _) = scene.debug_cursor_over_pick(1024, 768);
    assert_eq!(manager, CursorManager::Treatment);

    let lines = scene.debug_cursor_hint_lines();
    let refusal = match &lines[1] {
        Some((text, colour)) => {
            assert_eq!(*colour, HINT_REFUSAL, "причина отказа — красным");
            text.clone()
        }
        other => panic!("вторая строка — причина отказа, получено {other:?}"),
    };
    assert!(!refusal.is_empty(), "строка отказа не пустая");
    let name = scene.body(patient).display_name.clone();
    assert_eq!(
        lines[0],
        Some((name, HINT_TEXT)),
        "имя остаётся зелёным рядом с отказом"
    );

    // КЛИК — тот же предикат: `handle_tactical_click` → `use_medikit` → `treatment_verdict`.
    let health_before = scene.body(patient).health;
    scene.debug_tactical_click();
    assert_eq!(
        scene.body(patient).health,
        health_before,
        "отказанный клик не лечит"
    );
    assert!(
        scene
            .body(patient)
            .inventory
            .iter_group(kdgame::logic::death::Group::Everything)
            .any(|(_, item)| matches!(item, kdgame::logic::carried::Carried::Medikit { .. })),
        "аптечка не сожжена: отказ стоит до списания заряда"
    );
    assert!(
        scene.debug_messages().iter().any(|line| *line == refusal),
        "лента несёт ТУ ЖЕ строку отказа, что и подсказка ({refusal:?})"
    );
}

/// ⭐ **TD-H02, стрельба: наведение на врага с `Ctrl` — имя + вероятность/дистанция.**
///
/// `AttackCursorMgr::test` (`sub_561730`/`sub_56F360`) пишет имя зелёным и подсказки
/// «шанс/AP». Порт обязан показывать цену спуска (`shot::mp_cost` — за очередь) и вероятность
/// с дистанцией — ЧИСЛАМИ того же `attack::resolve_pull(…, 0 выстрелов, …)`, которым гейтится
/// фабрика клика. Жребий при этом не тратится: второй вызов подсказки обязан дать тот же
/// ответ (петля пуль при счётчике 0 не ходит, кубик не бросается).
#[test]
fn hovering_an_enemy_with_ctrl_shows_the_name_cost_probability_and_distance() {
    let Some(mut scene) = load("china_town", 0x0d02) else {
        return;
    };
    let tables = Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"));
    let shooter = body_by_name(&scene, "guard");
    let victim = scene
        .bodies()
        .find(|(number, placement)| placement.sys_name == "guard" && *number != shooter)
        .map(|(number, _)| number)
        .expect("на china_town стоят минимум два охранника");
    // Детерминированный магазин: пустой ствол — красный отказ вместо чисел.
    let set_rounds = |scene: &mut GameScene, count: i32| {
        let placement = scene.body_mut(shooter);
        if let Some((slot, _)) = kdgame::logic::carried::armed_slot(&placement.inventory, &tables) {
            assert!(kdgame::logic::carried::set_rounds(
                &mut placement.inventory,
                slot,
                count
            ));
        } else {
            panic!("у guard в руках оружие — иначе тест меряет не тот тракт");
        }
    };
    set_rounds(&mut scene, 10);
    assert!(scene.debug_select(shooter), "стрелец выделен");
    assert!(
        scene.debug_teleport_body_beside(shooter, victim),
        "стрелец вплотную к цели: линия огня чистая"
    );

    scene.debug_set_cursor_body(Some(victim));
    press_ctrl(&mut scene);
    let (manager, kind) = scene.debug_cursor_over_pick(1024, 768);
    assert_eq!(manager, CursorManager::Attack, "Ctrl без аптечки — Attack");
    assert_eq!(kind, Some(kdgame::logic::cursors::CursorKind::CanAttack));

    let lines = scene.debug_cursor_hint_lines();
    let name = scene.body(victim).display_name.clone();
    assert_eq!(lines[0], Some((name, HINT_TEXT)), "имя цели, зелёным");
    let cost = match &lines[1] {
        Some((text, colour)) => {
            assert_eq!(*colour, HINT_TEXT, "цена — не отказ");
            text.parse::<i32>()
                .unwrap_or_else(|_| panic!("цена спуска — целое число MP, {text:?}"))
        }
        other => panic!("вторая строка — цена спуска, получено {other:?}"),
    };
    assert!(cost > 0, "режим стрельбы стоит МП, получено {cost}");
    let probability = match &lines[2] {
        Some((text, colour)) => {
            assert_eq!(*colour, HINT_TEXT);
            assert!(
                text.ends_with('%'),
                "вероятность пишется с процентом: {text:?}"
            );
            text.trim_end_matches('%')
                .parse::<i32>()
                .unwrap_or_else(|_| panic!("вероятность — целые проценты, {text:?}"))
        }
        other => panic!("третья строка — вероятность, получено {other:?}"),
    };
    assert!(
        (1..=100).contains(&probability),
        "проценты точности в границах формулы, получено {probability}"
    );
    let distance = match &lines[3] {
        Some((text, colour)) => {
            assert_eq!(*colour, HINT_TEXT);
            text.parse::<f32>()
                .unwrap_or_else(|_| panic!("дистанция — число, {text:?}"))
        }
        other => panic!("четвёртая строка — дистанция, получено {other:?}"),
    };
    assert!(
        distance > 0.0,
        "дистанция положительная, получено {distance}"
    );

    // ⭐ Проверка «жребий не тратится»: тот же вопрос кадром позже — тот же ответ.
    // В оригинале `mgr->test` зовётся КАЖДЫЙ кадр; продублируй он бросок кубика,
    // вероятности всей партии уехали бы от оригинала с первого наведения.
    let again = scene.debug_cursor_hint_lines();
    assert_eq!(lines, again, "подсказка детерминирована: кубик не тронут");
}
