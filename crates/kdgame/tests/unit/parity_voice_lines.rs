//! Игровые реплики бойцов и арбитраж их приоритета.
//!
//! Здесь закрывается остальное, что в порту ДОСТИЖИМО: у обработчика `sub_583800` перенесены все
//! шестнадцать веток ([`kdgame::logic::sound::event_voice`], таблица снята с веток и с побайтового
//! дампа статической таблицы `0x683E68` из образа `kdgame.exe`), заведены живые отправители кодов
//! `39`/`38` (тяжёлое ранение в голову — `sub_584D60`) и `40` (приказ идти — хвост `sub_56BB00`), а
//! всякая реплика банка проходит приоритетный арбитраж `sub_444510`
//! ([`kdgame::logic::sound::SoundBridge::play_body_cue`]): важная перебивает текущую, равная и
//! нижняя молчат, и проигравшая заявка НЕ ТРАТИТ жребий.
//! Реплики тела жили в четырёх состояниях без арбитража; здесь закрыто остальное достижимое: у
//! обработчика перенесены все шестнадцать веток ([`kdgame::logic::sound::event_voice`], таблица
//! снята с веток и побайтового дампа статической таблицы из образа), заведены живые отправители
//! кодов `39`/`38` (тяжёлое ранение в голову) и `40` (приказ идти), а всякая реплика банка проходит
//! приоритетный арбитраж ([`kdgame::logic::sound::SoundBridge::play_body_cue`]): важная перебивает
//! текущую, равная и нижняя молчат. ⛔ Всё, что в порту отправителя не имеет (under fire, enemy
//! sighted, treatment, random sound и соседи), в тестах не выдумано — честная заглушка-таблица в
//! [`kdgame::logic::sound::UNWIRED_VOICE_LINES`].

use crate::common::game_dir;
use std::rc::Rc;

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::items::ItemTables;
use kdgame::logic::rng::{crt_rand, crt_srand};
use kdgame::logic::sound::{parse_cue, SoundBridge};
use kdgame::shell::Assets;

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

/// Чистый уровень без вступительных актов — тот же приём, что у `parity_trader_damage`.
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

fn body_by_name(scene: &GameScene, sys_name: &str) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == sys_name)
        .map(|(number, _)| number)
        .unwrap_or_else(|| panic!("на уровне стоит {sys_name}"))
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

/// **Код `39` «critical hurt»: ранение в голову играет реплику РАНЕНОГО.**
///
/// Оригинал: `sub_584D60`, ветка `v41 == 1` — зона «голова» (коды зон `sub_537790`: 1=голова,
/// 2=корпус, 3=руки, 4=ноги): `[0x584D60: sub_518BA0(a2, 0x27, 0)]` — код `39` ЖЕРТВЕ. Точность
/// стрельца поднята в потолок (`p == 1.0` — `sub_5BDF90` кубик попадания не бросает), зона остаётся
/// честной жеребьёвкой `sub_584AF0`-цепочки, поэтому выстрелов несколько: поток ГСЧ пришпилен
/// Оригинал: ветка зоны «голова» (коды зон: 1=голова, 2=корпус, 3=руки, 4=ноги) шлёт код `39`
/// ЖЕРТВЕ. Жертва — охранник `guard`, у него в `sounds.txt` `critical hurt` = `guard/churt_01,
/// guard/churt_02=100%`: кубик стопроцентный, реплика обязана прозвучать всякий раз, когда зона
/// легла в голову. Точность стрелка поднята в потолок (`p == 1.0` — кубик попадания не бросается),
/// зона остаётся честной жеребьёвкой, поэтому выстрелов несколько: поток ГСЧ пришпилен.
/// ([`kdgame::logic::rng::pin_seed`]), перебор детерминирован.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_head_wound_makes_the_victim_speak_his_critical_hurt_line() {
    let Some(mut scene) = load("china_town", 0x1e7e_1e7e) else {
        return;
    };
    let tables = Rc::new(ItemTables::load(&Assets::new(game_dir())).expect("таблицы предметов"));
    let victim = body_by_name(&scene, "guard");
    let shooter = scene
        .bodies()
        .find(|(number, placement)| placement.sys_name == "guard" && *number != victim)
        .map(|(number, _)| number)
        .expect("на china_town стоят минимум два охранника");

    // Жертва не должна умереть раньше головы: пул поднят в потолок.
    assert!(
        scene.body(victim).health.is_some(),
        "у guard есть пул — иначе фабрика выстрела откажет"
    );
    scene.body_mut(victim).health = Some(kdgame::logic::health::Health {
        current: 1_000_000,
        max: 1_000_000,
    });
    scene.body_mut(shooter).accuracy = Some(999.0);

    // Вплотную: соседняя клетка жертвы с чистой линией огня.
    let victim_hex = scene.body(victim).hex;
    let spot = (0..kdgame::logic::grid::EDGES).find_map(|dir| {
        let grid = scene.debug_grid()?;
        let (x, y) = grid.coords(victim_hex)?;
        let (nx, ny) = kdgame::logic::hex::neighbour(x, y, dir)?;
        let hex = grid.index(nx, ny)?;
        scene.debug_teleport_body(shooter, hex).then_some(hex)
    });
    assert!(spot.is_some(), "у клетки жертвы есть сосед");
    assert!(scene.debug_select(shooter), "стрелец выделен");
    scene.debug_set_cursor_body(Some(victim));

    let mut saw_head_wound = false;
    for _ in 0..120 {
        scene.body_mut(shooter).current_mp = Some(500);
        set_rounds(&mut scene, shooter, &tables, 10);
        if !scene.debug_fire_at_cursor() {
            break;
        }
        scene.debug_finish_shot();
        if scene.is_gone(victim) {
            panic!("жертва с миллионом ОЗ не обязана умереть");
        }
        // Реплика критического ранения ЖЕРТВЫ: крейт `guard/churt_*`, процент 100.
        if scene
            .debug_voice_log()
            .iter()
            .any(|line| line.contains("guard/churt_"))
        {
            saw_head_wound = true;
            break;
        }
    }
    assert!(
        saw_head_wound,
        "за выстрелы в упор зона «голова» обязана выпасть, и жертва обязана сказать \
         guard/churt_*: журнал {:?}",
        scene.debug_voice_log()
    );
    // Код 38 стрелявшему НЕ уходит: гейт враждебности в обработчике — охранники свои.
    assert!(
        !scene
            .debug_voice_log()
            .iter()
            .any(|line| line.contains("ls_")),
        "lucky strike своим не говорят: {:?}",
        scene.debug_voice_log()
    );
}

/// **Код `40` «move command»: приказ движения играет реплику бойца.**
///
/// Оригинал: хвост `sub_56BB00` `[ДИЗ 0x56BC96: sub_518BA0(this+5, 0x28, 0)]` — код `40` ВЫДЕЛЕННОЙ
/// сущности, безусловно. Реплика обязана пройти именно арбитражный путь (`sub_444510`, банк ключей
/// 40-х), то есть занять слот «звучит сейчас», а не очередь отряда.
/// Код `40` шлётся ВЫДЕЛЕННОЙ сущности безусловно. Хакер (`player`) говорит строку
/// `hacker/mc_01..04=30%` — кубик тридцатипроцентный, поэтому зерно перебирается (поток ГСЧ
/// пришпилен, перебор детерминирован). Реплика обязана пройти именно арбитражный путь (банк ключей
/// 40-х), то есть занять слот «звучит сейчас», а не очередь отряда.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_move_order_makes_the_fighter_speak_his_move_command_line() {
    // Зерно подбирается тем же перебором, каким тест его потом и гоняет: детерминировано.
    for seed in 1..=64u32 {
        let Some(mut scene) = load("h_house", seed) else {
            return;
        };
        let hacker = body_by_name(&scene, "player");
        assert!(scene.debug_select(hacker), "Хакер выделен");
        scene.debug_pin_combat_mode(Some(false));
        scene.debug_set_frame_size(800, 600);

        // Соседняя клетка: настоящий приказ движения (по голому гексу курсор — Move).
        let hex = (0..kdgame::logic::grid::EDGES)
            .find_map(|dir| {
                let grid = scene.debug_grid()?;
                let (x, y) = grid.coords(scene.body(hacker).hex)?;
                let (nx, ny) = kdgame::logic::hex::neighbour(x, y, dir)?;
                grid.index(nx, ny)
            })
            .expect("у клетки Хакера есть сосед");
        scene.debug_set_cursor_hex(Some(hex));
        // Курсорная цепочка кадра — тот же refresh_cursor_manager, иначе менеджер клика
        // остался бы загрузочным.
        let (manager, _) = scene.debug_cursor_over_pick(800, 600);
        assert_eq!(manager, kdgame::logic::cursor_manager::CursorManager::Move);
        let before = scene.debug_voice_log().len();
        scene.debug_tactical_click();

        // Кубик 30 %: промах — просто тишина, и берётся следующее зерно.
        let Some(line) = scene.debug_voice_log().get(before..).and_then(|slice| {
            slice
                .iter()
                .find(|line| line.contains("hacker/mc_"))
                .cloned()
        }) else {
            continue;
        };
        // Реплика прошла ОБЩУЮ ветку приоритета: она в слоте «звучит сейчас» с приоритетом
        // строки `move command` из колонки `Priority` [ДАН: 5], а не в очереди отряда.
        assert_eq!(
            scene.debug_voice_current("player"),
            Some((line.as_str(), 5)),
            "реплика приказа идёт через арбитраж sub_444510"
        );
        assert!(
            scene.debug_voice_current("player").is_some(),
            "слот банка жив до ближайшего насоса"
        );
        return;
    }
    panic!("ни при одном из 64 зёрен кубик 30 % не лёг — так не бывает");
}

/// **Реплика с БОЛЬШИМ приоритетом перебивает текущую** — общая ветка
/// `sub_444510`: «`*(this+7) == 0 || *(текущая+64) < *(новая+64)`» → кубик → запуск →
/// старый голос гасится (`sub_449F70`), новая запись встаёт в слот банка.
///
/// Приоритеты — колонка `Priority` шипнутой таблицы [ДАН]: `move command` = 5, `critical hurt` =
/// 90.
/// Приоритеты — колонка `Priority` шипнутой таблицы: `move command` = 5, `critical hurt` = 90.
/// Гоняется без звуковой системы: реплика без устройства «доигрывает мгновенно» (как у очереди
/// отряда), поэтому арбитраж наблюдаем напрямую.
#[test]
fn a_higher_priority_voice_interrupts_the_playing_one() {
    let move_cue = parse_cue("hacker/mc_01=100%", "").unwrap();
    let hurt_cue = parse_cue("hacker/churt_01=100%", "").unwrap();
    let mut bridge = SoundBridge::default();

    // Ничего не звучит — первая заявка любого приоритета играется.
    assert!(
        bridge.play_body_cue("player", &move_cue, 5, [1.0, 2.0, 3.0], true, false),
        "свободный банк молча не бывает"
    );
    assert_eq!(
        bridge.voice_current("player"),
        Some(("sounds/units/hacker/mc_01.wav", 5)),
        "реплика приказа встала в слот текущей со своим приоритетом"
    );

    // Выше приоритетом — перебивает: слот переезжает на новую реплику.
    assert!(
        bridge.play_body_cue("player", &hurt_cue, 90, [1.0, 2.0, 3.0], false, false),
        "critical hurt (90) перебивает move command (5)"
    );
    assert_eq!(
        bridge.voice_current("player"),
        Some(("sounds/units/hacker/churt_01.wav", 90)),
        "в слоте теперь тяжёлое ранение"
    );

    // Доиграла — слот освободился (насос кадра, голова `sub_44A820`).
    bridge.pump_voice_queue();
    assert_eq!(bridge.voice_current("player"), None);

    // И другая схема — ДРУГОЙ банк: реплика охранника не знает про хакера.
    assert!(bridge.play_body_cue("player", &move_cue, 5, [0.0; 3], true, false));
    assert!(
        bridge.play_body_cue("guard", &move_cue, 5, [0.0; 3], true, false),
        "банки разных схем независимы"
    );
    assert_eq!(
        bridge.voice_current("player").map(|(_, priority)| priority),
        Some(5)
    );
    assert_eq!(
        bridge.voice_current("guard").map(|(_, priority)| priority),
        Some(5)
    );
}

/// **Нижним (и равным) приоритетом НЕ перебивают — и жребий НЕ тратят.**
///
/// Строгое сравнение `sub_444510`: `текущая < новая` — только так; равный приоритет молчит. Главное
/// следствие для паритета: `sub_445AD0` стоит ВНУТРИ ветки, поэтому проигравшая заявка не бросает
/// НИ ОДНОГО кубика — общая последовательность `rand()` не сдвигается.
/// Строгое сравнение арбитража: `текущая < новая` — только так, равный приоритет молчит. Главное
/// следствие для паритета: бросок кубика стоит ВНУТРИ ветки, поэтому проигравшая заявка не бросает
/// НИ ОДНОГО кубика — общая последовательность `rand()` не сдвигается. Проверяется против
/// эталонного потока `crt_rand` с тем же зерном.
#[test]
fn a_lower_or_equal_priority_voice_is_silent_and_spends_no_dice() {
    let move_cue = parse_cue("hacker/mc_01=100%", "").unwrap();
    let hurt_cue = parse_cue("hacker/churt_01=100%", "").unwrap();
    let mut bridge = SoundBridge::default();

    // Текущая — тяжёлое ранение (90).
    assert!(bridge.play_body_cue("player", &hurt_cue, 90, [0.0; 3], false, false));

    // Эталонная тройка бросков потока с зерном 7.
    crt_srand(7);
    let (first, _second, third) = (crt_rand(), crt_rand(), crt_rand());

    // РАВНЫЙ приоритет: молчит и НЕ тратит ни одного броска.
    crt_srand(7);
    assert!(
        !bridge.play_body_cue("player", &hurt_cue, 90, [0.0; 3], false, false),
        "равный не перебивает"
    );
    assert_eq!(crt_rand(), first, "гейт до кубика: ни одного броска");
    bridge.pump_voice_queue();

    // НИЖНИЙ: то же.
    assert!(bridge.play_body_cue("player", &hurt_cue, 90, [0.0; 3], false, false));
    crt_srand(7);
    assert!(
        !bridge.play_body_cue("player", &move_cue, 5, [0.0; 3], true, false),
        "нижний не перебивает"
    );
    assert_eq!(crt_rand(), first, "и здесь ни одного броска");

    // Для контраста: прошедшая заявка тратит РОВНО два броска — «звучать ли» и «какой файл».
    bridge.pump_voice_queue();
    crt_srand(7);
    assert!(bridge.play_body_cue("player", &hurt_cue, 90, [0.0; 3], false, false));
    assert_eq!(
        crt_rand(),
        third,
        "кубик съел first (звучать ли) и second (какой файл)"
    );
    assert_eq!(
        bridge.voice_current("player"),
        Some(("sounds/units/hacker/churt_01.wav", 90))
    );
}
