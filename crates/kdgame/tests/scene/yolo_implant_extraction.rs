//! YOLO «извлечение имплантов с последствиями» (`port.yolo.implant_extraction`).
//!
//! Оригинал: `ImplantSlotStrategy::Take` (`sub_5B1020`) установленный имплант не вынимает никогда
//! (проверка при выключенной опции — тут и в `parity_implants.rs`). Опция добавляет вопрос «да/нет»,
//! снятие прибавки, потерю хода и три хода штрафа `X`, `2X/3`, `X/3`.
//! Всё через настоящие пути: установка — клики рюкзак → слот имплантов, извлечение — клик по импланту,
//! ответ — клавиша `Y`/`N`, ходы — кольцо ходов (`debug_end_turn` + кадры), ходьба — `debug_start_move`.

use crate::common::{game_dir, maps_dir};
use kdgame::core::yolo;
use kdgame::core::yolo_gear;
use kdgame::data::Assets;
use kdgame::level::scene::GameScene;
use kdgame::logic::campaign;
use kdgame::logic::hex::SealedGrid;
use kdgame::logic::path::PassField;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::turn::{side_of_team, Side};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::rc::Rc;
use std::time::Duration;
use winit::keyboard::KeyCode;

fn load() -> Option<GameScene> {
    let bytes = std::fs::read(maps_dir().join("h_house.mllev")).ok()?;
    runtime::install(PolRuntime::from_sources(Vec::new()));
    campaign::reset();
    kdgame::logic::rng::pin_seed(Some(0x1e7e_1e7e));
    GameScene::load_from_bytes(Rc::new(Assets::new(game_dir())), "h_house", &bytes).ok()
}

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

fn press_key(scene: &mut GameScene, code: KeyCode) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    for state in [UiElementState::Pressed, UiElementState::Released] {
        scene.on_event(
            UiEvent::Key {
                code,
                state,
                repeat: false,
            },
            &mut ctx,
        );
    }
}

/// Сдать ход и дождаться возврата хода игроку.
fn cycle_to_player(scene: &mut GameScene) {
    scene.debug_end_turn();
    for _ in 0..2000 {
        if scene.current_turn_side() == Some(Side::Player) {
            return;
        }
        run_frames(scene, 1);
    }
    panic!("кольцо хода не вернулось к игроку");
}

fn pick_player(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| {
            side_of_team(&placement.team) == Some(Side::Player)
                && placement.health.is_some()
                && placement.current_mp.is_some()
                && !placement.is_gone()
        })
        .map(|(number, _)| number)
        .expect("на карте есть тело отряда игрока")
}

/// Положить `antishocker` в слот имплантов настоящими кликами.
fn install_antishocker(scene: &mut GameScene, index: usize) {
    scene.debug_select(index);
    assert!(scene.debug_give_set("antishocker"));
    scene.debug_open_screen(kdgame::logic::screens::GameScreenState::Inventory);
    scene.debug_set_frame_size(1280, 720);
    let layout = scene.debug_inventory_layout().expect("раскладка");
    let backpack = layout
        .groups
        .iter()
        .position(|group| group.def.name == "S_BACKPACK")
        .expect("S_BACKPACK");
    let slot = layout.groups[backpack]
        .items
        .iter()
        .find(|item| item.icon.contains("antishocker"))
        .expect("antishocker в рюкзаке")
        .rect;
    scene.debug_click_inventory_slot((slot[0] + slot[2]) / 2, (slot[1] + slot[3]) / 2);
    let layout = scene.debug_inventory_layout().expect("раскладка");
    let implants = layout
        .groups
        .iter()
        .position(|group| group.def.name == "S_IMPLANT")
        .expect("S_IMPLANT");
    let [l, t, r, b] = layout.groups[implants].def.region();
    scene.debug_click_inventory_slot((l + r) / 2, (t + b) / 2);
    assert!(scene.debug_held_description().is_none(), "имплант встал");
}

/// Клик по установленному импланту (точка — центр первого предмета группы `S_IMPLANT`).
fn click_installed_implant(scene: &mut GameScene) {
    let layout = scene.debug_inventory_layout().expect("раскладка");
    let implants = layout
        .groups
        .iter()
        .position(|group| group.def.name == "S_IMPLANT")
        .expect("S_IMPLANT");
    let [l, t, r, b] = layout.groups[implants]
        .items
        .iter()
        .find(|item| item.icon.contains("antishocker"))
        .expect("antishocker стоит в слоте имплантов")
        .rect;
    scene.debug_click_inventory_slot((l + r) / 2, (t + b) / 2);
}

fn try_walk(scene: &mut GameScene, hero: usize) -> bool {
    scene.debug_select(hero);
    let start = scene.body(hero).hex;
    let sealed: &SealedGrid = scene.debug_sealed_grid().expect("сетка");
    let occupied: std::collections::BTreeSet<usize> =
        scene.bodies().map(|(_, placement)| placement.hex).collect();
    let field = PassField::compute(sealed, start, |hex| {
        (occupied.contains(&hex) && hex != start).then_some(hex as u32)
    });
    let target = (0..sealed.hexes.len())
        .filter_map(|hex| field.distance(hex).map(|d| (d, hex)))
        .filter(|(d, _)| *d == 2)
        .map(|(_, hex)| hex)
        .next()
        .expect("в двух шагах есть свободный гекс");
    scene.debug_set_current_mp(hero, 400);
    scene.debug_set_cursor_hex(Some(target));
    scene.debug_start_move();
    let started = scene.is_moving();
    for _ in 0..3000 {
        if !scene.is_moving() {
            break;
        }
        scene.debug_advance_movement(Duration::from_millis(33));
    }
    started
}

fn setup() -> Option<(GameScene, usize, i32)> {
    let mut scene = load()?;
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_set_frame_size(1280, 720);
    let hero = pick_player(&scene);
    let base = scene.body(hero).resistances.shock;
    install_antishocker(&mut scene, hero);
    assert_eq!(scene.body(hero).resistances.shock, base + 45);
    Some((scene, hero, base))
}

fn reset_overrides() {
    yolo::set_thread_override(None);
    yolo_gear::set_implant_extraction_override(None);
}

/// Опция выключена (по умолчанию): клик по установленному импланту, как в оригинале, ничего не
/// делает — ни вопроса, ни курсора, прибавка на месте, ни обездвиживания.
#[test]
fn with_the_option_off_an_installed_implant_stays_put() {
    let Some((mut scene, hero, base)) = setup() else {
        return;
    };
    yolo::set_thread_override(Some(false));
    yolo_gear::set_implant_extraction_override(Some(true));
    click_installed_implant(&mut scene);
    assert_eq!(scene.debug_implant_question(), None, "вопроса нет");
    assert!(scene.debug_held_description().is_none(), "курсор пуст");
    assert_eq!(scene.body(hero).resistances.shock, base + 45);
    assert!(!scene.body(hero).implant_shock);
    // Выключен и YOLO mode, и сама галка: тоже как в оригинале.
    yolo::set_thread_override(Some(true));
    yolo_gear::set_implant_extraction_override(Some(false));
    click_installed_implant(&mut scene);
    assert_eq!(scene.debug_implant_question(), None);
    reset_overrides();
}

/// «Нет» оставляет всё как было.
#[test]
fn answering_no_keeps_the_implant() {
    let Some((mut scene, hero, base)) = setup() else {
        return;
    };
    yolo::set_thread_override(Some(true));
    yolo_gear::set_implant_extraction_override(Some(true));
    click_installed_implant(&mut scene);
    assert_eq!(scene.debug_implant_question(), Some(hero), "вопрос поднят");
    press_key(&mut scene, KeyCode::KeyN);
    assert_eq!(scene.debug_implant_question(), None, "N снял вопрос");
    assert!(scene.debug_held_description().is_none());
    assert_eq!(scene.body(hero).resistances.shock, base + 45);
    assert!(!scene.body(hero).implant_shock);
    reset_overrides();
}

/// «Да» в бою: имплант уничтожен (не на курсоре — решение 680b06ab), прибавка снята, ход потерян;
/// три хода штрафа 45/30/15 и возврат к базе.
#[test]
fn answering_yes_removes_the_bonus_costs_the_turn_and_fades_over_three_turns() {
    let Some((mut scene, hero, base)) = setup() else {
        return;
    };
    // Обездвиживание и потеря хода — только в бою (вне боя ходов нет).
    scene.debug_pin_combat_mode(Some(true));
    yolo::set_thread_override(Some(true));
    yolo_gear::set_implant_extraction_override(Some(true));
    click_installed_implant(&mut scene);
    press_key(&mut scene, KeyCode::KeyY);
    assert_eq!(scene.debug_implant_question(), None);
    assert!(
        scene.debug_held_description().is_none(),
        "вынутый имплант уничтожается, на курсор не попадает"
    );
    let body = scene.body(hero);
    assert_eq!(body.resistances.shock, base, "прибавка снята");
    assert!(body.implant_shock, "без хода");
    assert_eq!(body.current_mp, Some(0), "очки хода потеряны");
    assert_eq!(body.implant_fades.len(), 1);

    // Ходьба в ход извлечения запрещена.
    assert!(!try_walk(&mut scene, hero), "обездвиженное тело не идёт");

    // Три хода штрафа: 45, 30, 15, потом база.
    let mut seen = Vec::new();
    for _ in 0..4 {
        cycle_to_player(&mut scene);
        seen.push(scene.body(hero).resistances.shock - base);
    }
    assert_eq!(seen, vec![-45, -30, -15, 0]);
    assert!(!scene.body(hero).implant_shock);
    assert!(scene.body(hero).implant_fades.is_empty());
    assert!(
        try_walk(&mut scene, hero),
        "на следующем ходу тело снова ходит"
    );
    reset_overrides();
}

/// Штраф вынутого импланта переживает сохранение и загрузку по настоящему пути (`snapshot` -> файл -> `load_from_file` -> `GameScene::open`): обездвиженность и расписание восстановления на месте, дальше штраф идёт 45, 30, 15, база. Старый файл без куска штрафов читается и штрафа не несёт.
#[test]
fn the_implant_penalty_survives_save_and_load() {
    use kdgame::core::config::SystemConfig;
    use kdgame::level::scene::{DebugOptions, LevelSource, LoadRequest};
    use kdgame::logic::saves;

    let Some((mut scene, hero, base)) = setup() else {
        return;
    };
    // Штраф по ходам и обездвиживание — бой (вне боя штраф спадает по времени).
    scene.debug_pin_combat_mode(Some(true));
    runtime::install(PolRuntime::from_sources(vec![(
        "probe.act".to_owned(),
        b"counter nturns;".to_vec(),
    )]));
    yolo::set_thread_override(Some(true));
    yolo_gear::set_implant_extraction_override(Some(true));
    click_installed_implant(&mut scene);
    press_key(&mut scene, KeyCode::KeyY);
    assert!(scene.body(hero).implant_shock);
    // Один ход штрафа уже прошёл: в файл идёт середина расписания, не только начало.
    cycle_to_player(&mut scene);
    assert_eq!(scene.body(hero).resistances.shock - base, -45);
    let stage = scene.body(hero).implant_fades.clone();
    assert_eq!(stage.len(), 1);

    let data = scene.snapshot().expect("мир снимается");
    let saved = data.implant_penalties.as_ref().expect("кусок штрафов есть");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].number, hero);
    assert_eq!(saved[0].fades, stage);
    let path =
        std::env::temp_dir().join(format!("kdr_implant_penalty_{}.json", std::process::id()));
    saves::save_to_file(&path, &data).expect("сейв записался");
    let loaded = saves::load_from_file(&path).expect("свой файл читается");
    let _ = std::fs::remove_file(&path);
    drop(scene);

    // «Новый процесс»: синглтоны снесены.
    runtime::reset();
    campaign::reset();
    kdgame::logic::kills::reset_for_tests();
    kdgame::logic::door_memory::reset_for_tests();
    kdgame::level::scene::entities::reset_for_tests();
    runtime::install(PolRuntime::from_sources(vec![(
        "probe.act".to_owned(),
        b"counter nturns;".to_vec(),
    )]));
    let assets = Rc::new(Assets::new(game_dir()));
    let open = |data: &saves::SaveData| {
        GameScene::open(
            Rc::clone(&assets),
            LoadRequest::new(LevelSource::Save(data))
                .debug(&DebugOptions::default())
                .config(&SystemConfig::default())
                .progress(&mut |_tick| {}),
        )
        .expect("лоад из сейва")
    };
    let mut restored = open(&loaded);
    restored.debug_pin_combat_mode(Some(true));
    assert_eq!(
        restored.body(hero).implant_fades,
        stage,
        "расписание восстановлено"
    );
    assert_eq!(restored.body(hero).resistances.shock - base, -45);
    let mut seen = Vec::new();
    for _ in 0..3 {
        cycle_to_player(&mut restored);
        seen.push(restored.body(hero).resistances.shock - base);
    }
    assert_eq!(
        seen,
        vec![-30, -15, 0],
        "штраф дошёл до конца после загрузки"
    );
    assert!(restored.body(hero).implant_fades.is_empty());
    drop(restored);

    // Старый файл: куска нет — штрафа нет, чтение не падает.
    let mut old = loaded.clone();
    old.implant_penalties = None;
    let plain = open(&old);
    assert!(!plain.body(hero).implant_shock);
    assert!(plain.body(hero).implant_fades.is_empty());
    reset_overrides();
}
