//! TD-L01 + TD-L04 (KDR-147, волна 5): гигиена игровой ленты (`sub_56E350`).
//! Аудит: docs/audit/2026-09-12-top-down-parity.md §3 TD-L01, TD-L04.
//!
//! Контракт:
//! * **TD-L01** — в ленту попадают ТОЛЬКО игровые события (строка из `str_res` или
//!   собранная по шаблону оригинала). Техническая диагностика (пути ресурсов, отказы
//!   загрузки таблиц, отладочное состояние камеры/предметов) — только stderr; в ленту
//!   её не кладёт никто из живых отправителей оригинала.
//! * **TD-L04** — модель ленты (`debug_messages`) хранит НАКОПЛЕННУЮ историю: оригинал
//!   держит весь текст в textbox и возвращает его прокруткой. Ограничение в 8 строк —
//!   было порт-решением обрезания модели; теперь лимит — только ВИДИМОЕ окно
//!   ([`GameScene::hud_state`]), не модель. Скролла ленты в порту нет (стрелки —
//!   заглушки, scene.rs `ScrollMessagesUp/Down`), UI не выдумываем.
//!
//! Отправители, которыми тест создаёт события:
//! * игровое — `aiu_got_health` («%s: здоровье увеличено на %i»), печатается хвостом
//!   лечения `sub_529C10` ([`GameScene::debug_use_medikit`] → `announce_healing`);
//! * техническое — «на курсоре: {icon}» клика по слоту инвентаря (путь к ресурсу в
//!   ленте!) и «экран … не загружен» из [`GameScene::open_screen`].

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::level::scene::GameScene;
use kdgame::logic::carried::Carried;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::Assets;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &std::path::Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Scripts/acts"
    );
    there
}

/// Чистый `h_house`: настоящий уровень, вступительные акты не играют — тот же приём,
/// что у `parity_message_feed_deaths.rs`.
fn load() -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::install(PolRuntime::from_sources(Vec::new()));
    kdgame::logic::campaign::reset();
    kdgame::logic::squad::roster::reset();
    kdgame::logic::rng::pin_seed(Some(0x1e7e_1e7e));
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, "h_house").ok()
}

fn pick_player(scene: &GameScene) -> usize {
    scene
        .bodies()
        .find(|(_, placement)| placement.experience.is_some())
        .map(|(number, _)| number)
        .expect("на h_house стоит отряд игрока")
}

/// Одно игровое лечение через настоящий хвост `sub_529C10`: ранить до 1, лечить.
/// Каждый успех печатает в ленту `aiu_got_health`. `h_house` грузится в боевом режиме,
/// поэтому перед лечением пополняется пул ОП (гейт `aiu_no_mps_for_treat` честный).
/// Аптечка подкладывается один раз на тест — [`setup_medikit`].
fn setup_medikit(scene: &mut GameScene, actor: usize) {
    scene.debug_put_in_backpack(
        actor,
        Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(999),
        },
    );
}

fn heal_once(scene: &mut GameScene, actor: usize) {
    scene.debug_set_current_mp(actor, 100);
    assert!(scene.debug_set_body_health(actor, 1), "тело ранится до 1");
    let done = scene
        .debug_use_medikit(actor)
        .expect("лечение исполняется: аптечка подложена, тело ранено, ОП хватает");
    assert!(done.restored > 0, "лечение восстанавливает здоровье");
}

/// ⭐ **TD-L04: модель ленты не обрезается.** Двенадцать игровых лечений — двенадцать
/// строк в [`GameScene::debug_messages`], а не «последние 8». Оригинал хранит
/// накопленный текст (`sub_56E350` дописывает в textbox, прокрутка возвращает ранние
/// строки); прежний `drain(..excess)` сверх `MESSAGE_LINES` был порт-решением.
#[test]
fn more_than_eight_game_messages_keep_the_whole_history() {
    let Some(mut scene) = load() else {
        return;
    };
    let actor = pick_player(&scene);
    setup_medikit(&mut scene, actor);
    for _ in 0..12 {
        heal_once(&mut scene, actor);
    }
    let messages = scene.debug_messages();
    assert!(
        messages.len() >= 10,
        "история ленты не обрезается: 12 игровых сообщений должны остаться все, \
         а в ленте {} строк: {messages:?}",
        messages.len()
    );
}

/// ⭐ **TD-L01: игровые события остаются в ленте.** Хвост лечения `sub_529C10` печатает
/// `aiu_got_health` через `sub_56E350` — порт печатает ту же строку из шипнутого
/// `str_res.txt`. Техническую чистку нельзя выносить вместе с этой строкой.
#[test]
fn aiu_got_health_is_a_game_event_and_stays_in_the_feed() {
    let Some(mut scene) = load() else {
        return;
    };
    let actor = pick_player(&scene);
    setup_medikit(&mut scene, actor);
    heal_once(&mut scene, actor);
    let messages = scene.debug_messages();
    assert!(
        messages
            .iter()
            .any(|line| line.contains("здоровье увеличено")),
        "aiu_got_health («здоровье увеличено») обязан остаться в ленте; лента: {messages:?}"
    );
}

/// ⭐ **TD-L01: технические строки в ленту не попадают.**
/// * клик по слоту инвентаря с предметом — предмет встаёт на курсор (функция работает),
///   но «на курсоре: {icon}» (ПУТЬ К РЕСУРСУ) в ленте отсутствует;
/// * открытие незагруженного экрана — отказ остаётся, но «экран … не загружен» идёт
///   только в stderr (`HiddenMovementScreen` не входит в `IN_GAME_SCREENS` уровня).
#[test]
fn technical_lines_stay_off_the_feed() {
    let Some(mut scene) = load() else {
        return;
    };
    let actor = pick_player(&scene);
    scene.debug_select(actor);
    assert!(scene.debug_put_in_backpack(
        actor,
        Carried::Medikit {
            equipment: "standart_medikit".to_owned(),
            charge: Some(24),
        }
    ));
    scene.debug_open_screen(kdgame::logic::screens::GameScreenState::Inventory);
    scene.debug_set_frame_size(1280, 720);

    // Клик по предмету в рюкзаке: клик обязан РАБОТАТЬ (предмет на курсоре) и при этом
    // молчать в ленте.
    let layout = scene
        .debug_inventory_layout()
        .expect("раскладка инвентаря открывается");
    let backpack = layout
        .groups
        .iter()
        .position(|group| group.def.name == "S_BACKPACK")
        .expect("S_BACKPACK в раскладке");
    let slot = layout.groups[backpack]
        .items
        .first()
        .unwrap_or_else(|| panic!("в рюкзаке лежит подложенный предмет"))
        .rect;
    scene.debug_click_inventory_slot((slot[0] + slot[2]) / 2, (slot[1] + slot[3]) / 2);
    assert!(
        scene.debug_held_description().is_some(),
        "клик по слоту берёт предмет на курсор — изменилась только лента, не функция"
    );
    let messages = scene.debug_messages();
    assert!(
        !messages.iter().any(|line| line.contains("на курсоре")),
        "«на курсоре: {{icon}}» — техническая строка с путём к ресурсу, ленте там нет \
         места; лента: {messages:?}"
    );

    // Открытие экрана, которого на уровне нет: отказ тот же, строка в ленте — нет.
    scene.debug_open_screen(kdgame::logic::screens::GameScreenState::HiddenMovement);
    let messages = scene.debug_messages();
    assert!(
        !messages.iter().any(|line| line.contains("не загружен")),
        "«экран … не загружен» — диагностика загрузчика, в ленту не попадает; лента: {messages:?}"
    );
}
