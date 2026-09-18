//! D21/P5 (KDR-147, волна 4): окно персонажа — распределение очков StandartLeveluper
//! с ПРИМЕНЕНИЕМ на выходе. Контракты с адресами:
//! docs/audit/2026-09-11-recon-contracts.md §3 — восемь временных прибавок в порядке
//! сила/ловкость/реакция/точность/интеллект/механика/зрение/HP; показ = канал A + временная
//! (`589D00`), правая колонка = блок B + временная (`589BE0`), остаток = free_points − сумма
//! (`589CC0`); гейты `58B1B0` (minus только при ненулевой временной, plus — при остатке > 0 и
//! предикате пределов `5899B0`); закрытие (Esc `58A060`, кнопка `58A030`) и смена героя
//! (`58A140` → `58AA00` → `589840`) ПРИМЕНЯЮТ распределение, деструктор — нет.
//!
//! ⛔ Выдуманного диалога OK/Cancel НЕТ: закрытие = применение. ⛔ Очки не списываются до
//! выхода из окна.
//!
//! Лист персонажа в порту — `InventoryScreen` (та же форма `InventoryFormImp3`, что несёт
//! leveluper у оригинала): виджеты `strength..health` / `maxstrength..maxhealth`,
//! `<имя>_flash_plus`/`<имя>_flash_minus` и `level_up_points` лежат в шипнутом
//! `Scripts/interface/InventoryScreen.txt` [ДАН].
//!
//! Всё через настоящие пути ввода: ключи — `on_event(UiEvent::Key)` (I открывает лист,
//! Esc закрывает), клики — `debug_screen_click`/`debug_screen_release` по прямоугольникам
//! `debug_screen_widget_rect` (тот же ход, что у `logic_journal_screen.rs`). Единственный шов —
//! `debug_give_experience` (настоящая `Experience::give`), потому что поднять уровень убийством
//! в headless-тесте дороже, а контракт приёмки допускает «настоящую награду или debug-шов».
//!
//! Данные героя (`people.txt`, строка `player` — хакер): сила 40, ловкость 75, реакция 40,
//! точность 40, интеллект 70, механика 0, зрение 20, HP 20; `levelup_rise` 8. Потолки
//! `5899B0` (образ PE): D<100, S+D<180, S+A<160, S+W<200, A+M<200, V<120. Отсюда границы
//! приёмки 3: точность блокируется на 80-м «+» (S+A = 160), сила — на 65-м (S+D = 180);
//! реакция и HP предела не имеют.
//!
//! CPU-only, молча пропускается без корпуса.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kdgame::level::scene::{hero_max_trait_values, hero_trait_values, GameScene};
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx, UiElementState, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use winit::keyboard::KeyCode;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";
const WIDTH: i32 = 1280;
const HEIGHT: i32 = 720;

/// people.txt, строка `player` — базы каналов героя.
const BASE_STRENGTH: i32 = 40;
const BASE_DEXTERITY: i32 = 75;
const BASE_REACTION: i32 = 40;
const BASE_ACCURACY: i32 = 40;
const BASE_HEALTH: i32 = 20;
/// `levelup_rise` строки `player`: очков за уровень.
const RISE: i32 = 8;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn maps_dir() -> PathBuf {
    std::env::var_os("KDR_MAPS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_MAPS))
}

fn corpus_available() -> bool {
    let base = game_dir();
    let maps = maps_dir();
    if base.is_dir() && maps.is_dir() {
        return true;
    }
    if std::env::var_os("KDR_GAME_DIR").is_some() {
        panic!("KDR_GAME_DIR был задан явно как {base:?}, но это не похоже на установку игры");
    }
    false
}

/// Загрузка уровня с ЧИСТОЙ кампанией — тот же приём, что у `parity_implants.rs`:
/// вступительные акты не играют, расстановка остаётся загрузочной.
fn load() -> Option<GameScene> {
    let bytes = std::fs::read(maps_dir().join("h_house.mllev")).ok()?;
    runtime::install(PolRuntime::from_sources(Vec::new()));
    campaign::reset();
    kdgame::logic::rng::pin_seed(Some(0x1e7e_1e7e));
    let mut scene =
        GameScene::load_from_bytes(Rc::new(Assets::new(game_dir())), "h_house", &bytes).ok()?;
    scene.debug_set_frame_size(WIDTH as u32, HEIGHT as u32);
    Some(scene)
}

fn tick(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_millis(50), &mut ctx);
}

/// Настоящее событие клавиши — тот же путь, каким его получает игра.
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

/// Первое тело отряда игрока — герой листа.
fn pick_player(scene: &GameScene) -> usize {
    use kdgame::logic::turn::{side_of_team, Side};
    scene
        .bodies()
        .find(|(_, placement)| {
            side_of_team(&placement.team) == Some(Side::Player)
                && placement.health.is_some()
                && placement.experience.is_some()
        })
        .map(|(number, _)| number)
        .expect("на карте есть тело отряда игрока")
}

/// Клик по КНОПКЕ открытого листа: нажатие вдавливает, отпускание выполняет (`sub_4BD3E0`).
fn click_button(scene: &mut GameScene, widget: &str) {
    let (x, y) = {
        let [left, top, right, bottom] = scene
            .debug_screen_widget_rect("InventoryScreen", widget, WIDTH, HEIGHT)
            .unwrap_or_else(|| panic!("InventoryScreen/{widget} есть в таблице"));
        ((left + right) / 2, (top + bottom) / 2)
    };
    assert!(
        scene.debug_screen_click(x, y, WIDTH, HEIGHT),
        "клик ({x},{y}) съеден интерфейсом"
    );
    scene.debug_screen_release(x, y, WIDTH, HEIGHT);
}

/// Кадровое наполнение виджетов без GPU — тот же `sync_in_game_screens`, что рисует игру.
fn sheet_text(scene: &mut GameScene, widget: &str) -> String {
    let _keys = scene.debug_interface_picture_keys();
    scene
        .debug_screen_widget_text("InventoryScreen", widget)
        .unwrap_or_else(|| panic!("InventoryScreen/{widget} есть в таблице"))
}

/// Текст виджета БЕЗ кадра — для проверок «после клика до кадра» не годится, поэтому всегда
/// через [`sheet_text`].
fn open_sheet(scene: &mut GameScene, hero: usize) {
    scene.debug_select(hero);
    assert_eq!(scene.current_screen(), None, "перед открытием — чистый HUD");
    press_key(scene, KeyCode::KeyI);
    assert_eq!(
        scene.current_screen(),
        Some("InventoryScreen"),
        "I открывает лист персонажа"
    );
    tick(scene);
}

fn close_with_escape(scene: &mut GameScene) {
    press_key(scene, KeyCode::Escape);
    assert_eq!(scene.current_screen(), None, "Esc закрыл лист");
}

/// Награда за `levels` уровней настоящим `Experience::give` (шов опыта; rise строки `player`).
fn award_levels(scene: &mut GameScene, hero: usize, levels: i32) -> i32 {
    let exp = match levels {
        0 => 0,
        // Пороги levelups.txt: уровень 2 стоит 3000, максимум 18 — 999998.
        2 => 3_500,
        _ => 999_998,
    };
    scene.debug_give_experience(hero, exp);
    let free = scene
        .debug_body_experience(hero)
        .expect("у человека есть опыт")
        .free_points;
    assert_eq!(free, RISE * levels, "награда = rise × уровней");
    free
}

// ---------------------------------------------------------------------------
// Приёмка 1: уровень → очки, лист открывается и показывает остаток
// ---------------------------------------------------------------------------

#[test]
fn leveling_up_pays_points_and_the_sheet_opens() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    let hero = pick_player(&scene);
    let free = award_levels(&mut scene, hero, 2);
    assert!(free > 0, "после уровня очки есть");

    open_sheet(&mut scene, hero);
    assert_eq!(
        sheet_text(&mut scene, "level_up_points"),
        free.to_string(),
        "остаток в листе = свободные очки, временных ещё нет"
    );
}

// ---------------------------------------------------------------------------
// Приёмка 2: «+» в два параметра — показ вырос, остаток уменьшился
// ---------------------------------------------------------------------------

#[test]
fn plus_raises_the_shown_values_and_spends_the_pool() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    let hero = pick_player(&scene);
    let free = award_levels(&mut scene, hero, 2);

    open_sheet(&mut scene, hero);
    click_button(&mut scene, "strength_flash_plus");
    assert_eq!(
        sheet_text(&mut scene, "strength"),
        (BASE_STRENGTH + 1).to_string(),
        "левая колонка (канал A + временная) выросла"
    );
    assert_eq!(
        sheet_text(&mut scene, "maxstrength"),
        (BASE_STRENGTH + 1).to_string(),
        "правая колонка (блок B + временная) выросла"
    );
    click_button(&mut scene, "accuracy_flash_plus");
    assert_eq!(
        sheet_text(&mut scene, "accuracy"),
        (BASE_ACCURACY + 1).to_string()
    );
    assert_eq!(
        sheet_text(&mut scene, "maxaccuracy"),
        (BASE_ACCURACY + 1).to_string()
    );
    assert_eq!(
        sheet_text(&mut scene, "level_up_points"),
        (free - 2).to_string(),
        "остаток уменьшился на две временные"
    );
    // ⛔ Очки до выхода НЕ списаны: тело всё ещё в исходном состоянии.
    assert_eq!(
        scene.body(hero).accuracy_bonus,
        0,
        "до закрытия каналы тела не тронуты (589840 не вызывался)"
    );
    assert_eq!(
        scene
            .debug_body_experience(hero)
            .expect("опыт есть")
            .free_points,
        free,
        "free_points тела не списан до выхода"
    );
}

// ---------------------------------------------------------------------------
// Приёмка 3: пределы 5899B0
// ---------------------------------------------------------------------------

/// Точность: плюс блокируется на границе S+A < 160 — 80 «+» принимаются, 81-й нет.
#[test]
fn accuracy_plus_stops_at_the_strength_plus_accuracy_ceiling() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    let hero = pick_player(&scene);
    let free = award_levels(&mut scene, hero, 18);
    open_sheet(&mut scene, hero);

    // S+A = 80; ровно 80 очков в точность доводят сумму до 160.
    for _ in 0..80 {
        click_button(&mut scene, "accuracy_flash_plus");
    }
    assert_eq!(
        sheet_text(&mut scene, "accuracy"),
        (BASE_ACCURACY + 80).to_string(),
        "восемьдесят «+» приняты"
    );
    assert_eq!(
        sheet_text(&mut scene, "level_up_points"),
        (free - 80).to_string()
    );
    // 81-й: S+A = 160, «< 160» ложно — временная не растёт.
    click_button(&mut scene, "accuracy_flash_plus");
    assert_eq!(
        sheet_text(&mut scene, "accuracy"),
        (BASE_ACCURACY + 80).to_string(),
        "плюс на границе S+A<160 заблокирован"
    );
    assert_eq!(
        sheet_text(&mut scene, "level_up_points"),
        (free - 80).to_string(),
        "заблокированный плюс очко не тратит"
    );
}

/// Сила: плюс блокируется на границе S+D < 180 — 65 «+» принимаются, 66-й нет.
#[test]
fn strength_plus_stops_at_the_strength_plus_dexterity_ceiling() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    let hero = pick_player(&scene);
    let free = award_levels(&mut scene, hero, 18);
    assert_eq!(
        scene.body(hero).dexterity,
        Some(BASE_DEXTERITY),
        "граница S+D<180 считается от базы ловкости строки player"
    );
    open_sheet(&mut scene, hero);

    // S+D = 40+75 = 115; 65 очков в силу доводят сумму до 180.
    for _ in 0..65 {
        click_button(&mut scene, "strength_flash_plus");
    }
    assert_eq!(
        sheet_text(&mut scene, "strength"),
        (BASE_STRENGTH + 65).to_string()
    );
    click_button(&mut scene, "strength_flash_plus");
    assert_eq!(
        sheet_text(&mut scene, "strength"),
        (BASE_STRENGTH + 65).to_string(),
        "плюс на границе S+D<180 заблокирован"
    );
    assert_eq!(
        sheet_text(&mut scene, "level_up_points"),
        (free - 65).to_string()
    );
}

/// Реакция и HP предела не имеют (`5899B0` case 2/7 — всегда можно).
#[test]
fn reaction_and_health_plus_are_never_blocked() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    let hero = pick_player(&scene);
    let free = award_levels(&mut scene, hero, 18);
    open_sheet(&mut scene, hero);

    for _ in 0..90 {
        click_button(&mut scene, "reaction_flash_plus");
    }
    assert_eq!(
        sheet_text(&mut scene, "reaction"),
        (BASE_REACTION + 90).to_string(),
        "90 «+» в реакцию приняты — предела нет"
    );
    for _ in 0..40 {
        click_button(&mut scene, "health_flash_plus");
    }
    assert_eq!(
        sheet_text(&mut scene, "maxhealth"),
        (BASE_HEALTH + 40).to_string(),
        "40 «+» в HP приняты — предела нет"
    );
    assert_eq!(
        sheet_text(&mut scene, "level_up_points"),
        (free - 130).to_string()
    );
}

// ---------------------------------------------------------------------------
// Приёмка 4: minus до выхода возвращает временную
// ---------------------------------------------------------------------------

#[test]
fn minus_returns_the_temporary_before_closing() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    let hero = pick_player(&scene);
    let free = award_levels(&mut scene, hero, 2);
    open_sheet(&mut scene, hero);

    click_button(&mut scene, "accuracy_flash_plus");
    click_button(&mut scene, "accuracy_flash_plus");
    assert_eq!(
        sheet_text(&mut scene, "accuracy"),
        (BASE_ACCURACY + 2).to_string()
    );

    click_button(&mut scene, "accuracy_flash_minus");
    assert_eq!(
        sheet_text(&mut scene, "accuracy"),
        (BASE_ACCURACY + 1).to_string(),
        "minus снял одну временную"
    );
    assert_eq!(
        sheet_text(&mut scene, "level_up_points"),
        (free - 1).to_string(),
        "очко вернулось в остаток"
    );

    click_button(&mut scene, "accuracy_flash_minus");
    assert_eq!(
        sheet_text(&mut scene, "accuracy"),
        BASE_ACCURACY.to_string(),
        "вторая minus обнулила временную"
    );
    // Третья minus при нулевой временной — ничего (гейт 58B1B0: minus только при > 0).
    click_button(&mut scene, "accuracy_flash_minus");
    assert_eq!(
        sheet_text(&mut scene, "level_up_points"),
        free.to_string(),
        "minus при нулевой временной ничего не делает"
    );
    // И у другого параметра своя временная: minus по точности не трогает силу.
    click_button(&mut scene, "strength_flash_plus");
    click_button(&mut scene, "accuracy_flash_minus");
    assert_eq!(
        sheet_text(&mut scene, "strength"),
        (BASE_STRENGTH + 1).to_string()
    );
}

// ---------------------------------------------------------------------------
// Приёмка 5: Esc ПРИМЕНЯЕТ распределение; повторное открытие чистое
// ---------------------------------------------------------------------------

#[test]
fn escape_applies_the_distribution_and_a_reopen_starts_clean() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    let hero = pick_player(&scene);
    let free = award_levels(&mut scene, hero, 2);
    open_sheet(&mut scene, hero);

    // Потратить ВСЕ очки: точность +16.
    for _ in 0..free {
        click_button(&mut scene, "accuracy_flash_plus");
    }
    assert_eq!(sheet_text(&mut scene, "level_up_points"), "0");
    assert_eq!(
        scene.body(hero).accuracy_bonus,
        0,
        "до выхода каналы не тронуты"
    );

    close_with_escape(&mut scene);

    // Применение: канал A вырос, free_points списан.
    let sheet = hero_trait_values(scene.body(hero));
    assert_eq!(
        sheet[3].expect("точность у человека"),
        BASE_ACCURACY + free,
        "канал A точности (лист/выстрел) вырос на потраченное"
    );
    assert_eq!(
        scene.body(hero).accuracy_bonus,
        free,
        "применение легло в живой канал A[20]"
    );
    let max_sheet = hero_max_trait_values(scene.body(hero));
    assert_eq!(
        max_sheet[3].expect("блок B"),
        BASE_ACCURACY + free,
        "блок B (правая колонка) вырос на потраченное"
    );
    assert_eq!(
        scene
            .debug_body_experience(hero)
            .expect("опыт есть")
            .free_points,
        0,
        "сумма временных списана из free_points"
    );
    assert_eq!(
        scene.debug_levelup_temps(),
        [0; 8],
        "после применения временных нет (58AA00)"
    );

    // Повторное открытие: прибавки обнулены, показывают применённое, остаток 0.
    open_sheet(&mut scene, hero);
    assert_eq!(
        sheet_text(&mut scene, "accuracy"),
        (BASE_ACCURACY + free).to_string(),
        "лист показывает применённый канал"
    );
    assert_eq!(sheet_text(&mut scene, "level_up_points"), "0", "остаток 0");
    close_with_escape(&mut scene);
    // Повторное закрытие не списывает дважды.
    assert_eq!(
        scene
            .debug_body_experience(hero)
            .expect("опыт есть")
            .free_points,
        0,
        "пустое распределение не трогает очки"
    );
}

// ---------------------------------------------------------------------------
// Приёмка 6: покупка HP — текущее только если было полным
// ---------------------------------------------------------------------------

#[test]
fn buying_health_at_full_hp_tops_current_too() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    let hero = pick_player(&scene);
    award_levels(&mut scene, hero, 2);
    open_sheet(&mut scene, hero);
    for _ in 0..3 {
        click_button(&mut scene, "health_flash_plus");
    }
    assert_eq!(
        sheet_text(&mut scene, "maxhealth"),
        (BASE_HEALTH + 3).to_string()
    );
    close_with_escape(&mut scene);

    let health = scene.body(hero).health.expect("жив");
    assert_eq!(health.max, BASE_HEALTH + 3, "максимум вырос");
    assert_eq!(
        health.current,
        BASE_HEALTH + 3,
        "HP было полным — текущее поднялось вместе с максимумом"
    );
}

#[test]
fn buying_health_wounded_raises_only_the_maximum() {
    if !corpus_available() {
        eprintln!("skip: корпус игры не смонтирован");
        return;
    }
    let Some(mut scene) = load() else {
        return;
    };
    let hero = pick_player(&scene);
    award_levels(&mut scene, hero, 2);
    // Ранение до закрытия листа — единственный честный способ быть раненым в окне.
    let mut health = scene.body(hero).health.expect("жив");
    health.current = 10;
    scene.body_mut(hero).health = Some(health);

    open_sheet(&mut scene, hero);
    for _ in 0..3 {
        click_button(&mut scene, "health_flash_plus");
    }
    close_with_escape(&mut scene);

    let health = scene.body(hero).health.expect("жив");
    assert_eq!(health.max, BASE_HEALTH + 3, "максимум вырос");
    assert_eq!(
        health.current, 10,
        "HP было неполным — текущее НЕ тронуто (589840: sub_5142C0 под ветвью)"
    );
}
