//! D18/P2 (KDR-147, волна 4): имплант как источник ЖИВЫХ характеристик — писатель
//! `sub_516F50(H, group=6, kind=8)` → `sub_516CD0(A, type, amount)` и регенерация в конце
//! обработчика начала хода тела `sub_530710`. Контракты с адресами:
//! docs/audit/2026-09-11-recon-contracts.md §1 (карта H/A/B, таблица 9 типов, §1.2 тик).
//!
//! Установка идёт НАСТОЯЩИМ путём игры: клик из `S_BACKPACK` → клик в `S_IMPLANT`
//! ([`GameScene::click_inventory_slot`]), как ведёт игрок; регенерация — через кольцо хода
//! (`debug_end_turn` + кадры), как в `logic_turn_start.rs`.
//!
//! Карта A-каналов оригинала (действующие параметры, `H[19]`):
//! точность `A[10]+A[20]`, сила `A[11]+A[21]`, реакция `A[9]+A[22]`, интеллект `A[8]+A[18]`,
//! зрение `A[14]+A.float[26]`, регенерация `A[19]`, сопротивления `A[15..18]+A[23..25]`.

use kdgame::level::scene::{hero_trait_values, GameScene};
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::turn::{side_of_team, Side};
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const DEFAULT_MAPS: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps";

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

/// Загрузка уровня с ЧИСТОЙ кампанией: вступительные акты не играют, расстановка остаётся
/// загрузочной (приём `logic_turn_start.rs`/`install_triggerless_campaign`).
fn load(level: &str) -> Option<GameScene> {
    let base = game_dir();
    let maps = maps_dir();
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).ok()?;
    runtime::install(PolRuntime::from_sources(Vec::new()));
    campaign::reset();
    kdgame::logic::rng::pin_seed(Some(level_seed(level)));
    GameScene::load_from_bytes(Rc::new(Assets::new(base)), level, &bytes).ok()
}

fn level_seed(level: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in level.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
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

fn tick_until_side(scene: &mut GameScene, side: Side, max_frames: usize) -> bool {
    for _ in 0..max_frames {
        if scene.current_turn_side() == Some(side) {
            return true;
        }
        run_frames(scene, 1);
    }
    scene.current_turn_side() == Some(side)
}

/// Сдать ход игрока и дождаться, пока кольцо вернётся к игроку: к моменту возврата
/// `begin_side_turn(Player)` уже отработал по всем телам игрока (в т.ч. шаг регенерации).
fn cycle_to_player(scene: &mut GameScene, max_frames: usize) -> bool {
    scene.debug_end_turn();
    tick_until_side(scene, Side::Player, max_frames)
}

/// Первое тело стороны игрока с живым здоровьем и балансом ОЗ — носитель импланта.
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

/// Установить имплант НАСТОЯЩИМ путём: набор `item_sets.txt` в рюкзак игрока, клик из
/// `S_BACKPACK` на курсор, клик в `S_IMPLANT`. `icon_fragment` отличает полку рюкзака.
/// Боевой режим НЕ трогает — его ставит вызывающий (тесту регенерации нужен бой).
fn install_implant(scene: &mut GameScene, index: usize, item_set: &str, icon_fragment: &str) {
    scene.debug_select(index);
    assert!(
        scene.debug_give_set(item_set),
        "набор {item_set} обязан выдаваться (item_sets.txt)"
    );
    scene.debug_open_screen(kdgame::logic::screens::GameScreenState::Inventory);
    scene.debug_set_frame_size(1280, 720);

    // Клик №1: предмет с полки рюкзака на курсор.
    let layout = scene.debug_inventory_layout().expect("раскладка инвентаря");
    let backpack = layout
        .groups
        .iter()
        .position(|group| group.def.name == "S_BACKPACK")
        .expect("S_BACKPACK в раскладке");
    let slot = layout.groups[backpack]
        .items
        .iter()
        .find(|item| item.icon.contains(icon_fragment))
        .unwrap_or_else(|| panic!("{icon_fragment} лежит в рюкзаке после выдачи"))
        .rect;
    scene.debug_click_inventory_slot((slot[0] + slot[2]) / 2, (slot[1] + slot[3]) / 2);
    assert!(
        scene.debug_held_description().is_some(),
        "клик по рюкзаку поднимает предмет на курсор"
    );

    // Клик №2: курсор в группу имплантов — та самая операция `sub_516F50` (group == 6).
    let layout = scene.debug_inventory_layout().expect("раскладка инвентаря");
    let implants = layout
        .groups
        .iter()
        .position(|group| group.def.name == "S_IMPLANT")
        .expect("S_IMPLANT в раскладке");
    let [l, t, r, b] = layout.groups[implants].def.region();
    scene.debug_click_inventory_slot((l + r) / 2, (t + b) / 2);
}

/// Слот импланта занят: предмет встал в `S_IMPLANT`, на курсоре ничего.
fn implant_is_installed(scene: &mut GameScene, icon_fragment: &str) -> bool {
    let layout = scene.debug_inventory_layout().expect("раскладка инвентаря");
    layout.groups.iter().any(|group| {
        group.def.name == "S_IMPLANT"
            && group
                .items
                .iter()
                .any(|item| item.icon.contains(icon_fragment))
    }) && scene.debug_held_description().is_none()
}

/// Приёмка 1: установка импланта точности поднимает действующую точность СРАЗУ, в той же
/// операции — лист персонажа (`hero_trait_values`, виджет `accuracy`) показывает базу + бонус
/// без смены карты и без пересборки.
#[test]
fn accuracy_implant_raises_effective_accuracy_the_same_operation() {
    let Some(mut scene) = load("h_house") else {
        return;
    };
    let hero = pick_player(&scene);
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_set_frame_size(1280, 720);

    let base = scene.body(hero).accuracy.unwrap_or(0.0) as i32;
    let before = hero_trait_values(scene.body(hero))[3].expect("у человека есть точность");
    assert_eq!(before, base, "до установки лист показывает базу");

    install_implant(&mut scene, hero, "accuracy_implant", "accuracy_implant");
    assert!(
        implant_is_installed(&mut scene, "accuracy_implant"),
        "имплант встал в S_IMPLANT"
    );

    // Шипнутый `accuracy_implant` несёт +6 (equipment.txt, basic_effect 6).
    let after = hero_trait_values(scene.body(hero))[3].expect("лист после установки");
    eprintln!("AUDIT_ACCURACY base={base} before={before} after={after}");
    assert_eq!(
        after,
        base + 6,
        "установка применяет дельту немедленно (sub_516CD0 type 5: A[20] += amount)"
    );
    assert_eq!(
        scene.body(hero).accuracy_bonus,
        6,
        "бонус канала A[20] записан телу"
    );
}

/// Приёмка 2: повторная установка и «пересборка» не удваивают бонус — сумма ровно +N за
/// каждый УСТАНОВЛЕННЫЙ предмет: писатель зовётся один раз на установку (sub_516F50), никаких
/// повторных прочтений инвентаря поверх живых каналов.
#[test]
fn reinstalling_and_resyncing_never_doubles_the_bonus() {
    let Some(mut scene) = load("h_house") else {
        return;
    };
    let hero = pick_player(&scene);
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_set_frame_size(1280, 720);
    let base_shock = scene.body(hero).resistances.shock;

    // Первый antishocker: +45 ровно.
    install_implant(&mut scene, hero, "antishocker", "antishocker");
    assert!(
        implant_is_installed(&mut scene, "antishocker"),
        "первый встал"
    );
    assert_eq!(
        scene.body(hero).resistances.shock,
        base_shock + 45,
        "ровно +45 после первой установки"
    );

    // Кадры с открытым экраном: раскладка пересобирается каждый кадр, живые каналы — нет.
    run_frames(&mut scene, 10);
    assert_eq!(
        scene.body(hero).resistances.shock,
        base_shock + 45,
        "пересборка раскладки/экрана бонус не удваивает"
    );

    // Повторное взятие из имплант-слота запрещено (ImplantSlotStrategy::Take, sub_5B1020):
    // клик по установленному импланту ничего не поднимает и ничего не меняет.
    let layout = scene.debug_inventory_layout().expect("раскладка инвентаря");
    let implants = layout
        .groups
        .iter()
        .position(|group| group.def.name == "S_IMPLANT")
        .expect("S_IMPLANT в раскладке");
    let [l, t, r, b] = layout.groups[implants].items[0].rect;
    scene.debug_click_inventory_slot((l + r) / 2, (t + b) / 2);
    assert!(
        scene.debug_held_description().is_none(),
        "установленный имплант не вынимается"
    );
    assert_eq!(
        scene.body(hero).resistances.shock,
        base_shock + 45,
        "запрещённое взятие не трогает сумму"
    );

    // Второй ТАКОЙ ЖЕ имплант: суммируется до +90, а не даёт +90 поверх первых +45.
    install_implant(&mut scene, hero, "antishocker", "antishocker");
    assert_eq!(
        scene.body(hero).resistances.shock,
        base_shock + 90,
        "два установленных импланта — ровно +2N"
    );
}

/// Приёмка 3: имплант регенерации лечит РАНЕНОЕ тело на его величину в начале ХОДА тела —
/// через общий кламп, с сообщением `aiu_got_health` и эффектом `hit_medikit`; здоровое тело
/// не лечится и ничего не сообщает. Тик — конец `sub_530710` (§1.2).
#[test]
fn regeneration_implant_heals_a_wounded_body_on_its_turn_start() {
    let Some(mut scene) = load("h_house") else {
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let hero = pick_player(&scene);

    install_implant(
        &mut scene,
        hero,
        "metabolism_accelerator",
        "metabolism_accelerator",
    );
    assert!(
        implant_is_installed(&mut scene, "metabolism_accelerator"),
        "имплант регенерации встал в S_IMPLANT"
    );
    assert_eq!(
        scene.body(hero).regeneration,
        6,
        "канал A[19] накопил +6 (sub_516CD0 type 2)"
    );

    // Раним до 10 (максимум игрока — 20): кламп HP при лечении не режет дозу +6.
    let mut health = scene.body(hero).health.expect("у игрока есть здоровье");
    health.current = 10;
    let max = health.max;
    scene.body_mut(hero).health = Some(health);
    assert!(
        !scene
            .debug_messages()
            .iter()
            .any(|message| message.contains("здоровье увеличено")),
        "до начала хода сообщений лечения нет"
    );

    assert!(
        cycle_to_player(&mut scene, 2000),
        "кольцо хода вернулось к игроку"
    );
    let healed = scene.body(hero).health.expect("жив").current;
    eprintln!("AUDIT_REGEN max={max} healed={healed}");
    assert_eq!(
        healed, 16,
        "начало хода тела лечит ровно на накопленный A[19] (+6)"
    );
    assert!(
        scene
            .debug_messages()
            .iter()
            .any(|message| message.contains("здоровье увеличено")),
        "sub_529C10: сообщение aiu_got_health"
    );
    assert!(
        scene.debug_effect_systems().contains(&"hit_medikit"),
        "sub_529C10: эффект hit_medikit на пациенте"
    );
}

/// Та же регенерация, здоровое тело: доза применяется, кламп оставляет HP = max,
/// `actual == 0` — и тогда НЕТ ни сообщения, ни эффекта.
#[test]
fn a_healthy_body_is_not_healed_and_not_announced() {
    let Some(mut scene) = load("h_house") else {
        return;
    };
    scene.debug_pin_combat_mode(Some(true));
    let hero = pick_player(&scene);

    install_implant(
        &mut scene,
        hero,
        "metabolism_accelerator",
        "metabolism_accelerator",
    );
    assert!(implant_is_installed(&mut scene, "metabolism_accelerator"));
    let full = scene.body(hero).health.expect("жив").current;

    assert!(
        cycle_to_player(&mut scene, 2000),
        "кольцо хода вернулось к игроку"
    );
    assert_eq!(
        scene.body(hero).health.expect("жив").current,
        full,
        "здоровое тело не «лечится»"
    );
    assert!(
        !scene
            .debug_messages()
            .iter()
            .any(|message| message.contains("здоровье увеличено")),
        "actual == 0 не рассылает сообщение (if actual != 0)"
    );
    assert!(
        !scene.debug_effect_systems().contains(&"hit_medikit"),
        "и эффект не играется"
    );
}

/// Приёмка 4: имплант интеллекта — взлом (`sub_562040` читает `sub_516C50` = база + бонус)
/// и лист персонажа читают ОДНО И ТО ЖЕ эффективное значение.
#[test]
fn wisdom_implant_is_read_the_same_by_hack_and_the_sheet() {
    let Some(mut scene) = load("h_house") else {
        return;
    };
    let hero = pick_player(&scene);
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_set_frame_size(1280, 720);

    let sheet_before = hero_trait_values(scene.body(hero))[4].expect("интеллект у человека");
    let hack_before = scene.debug_hack_attempt(Some(hero), None).wisdom_eff;
    assert_eq!(
        hack_before, sheet_before,
        "до установки оба читателя согласованы"
    );

    // Шипнутый `brain_accelarator` несёт +10 (equipment.txt, basic_effect 10).
    install_implant(&mut scene, hero, "brain_accelarator", "brain_accelarator");
    assert!(implant_is_installed(&mut scene, "brain_accelarator"));

    let sheet_after = hero_trait_values(scene.body(hero))[4].expect("интеллект после");
    let hack_after = scene.debug_hack_attempt(Some(hero), None).wisdom_eff;
    eprintln!("AUDIT_WISDOM sheet={sheet_after} hack={hack_after}");
    assert_eq!(sheet_after, sheet_before + 10, "лист вырос на бонус");
    assert_eq!(
        hack_after, sheet_after,
        "взлом и лист читают одно и то же значение с бонусом"
    );
}

/// Приёмка 5: сопротивления меняются сразу после установки (каналы A[23..25] — второе
/// слагаемое настоящих геттеров сопротивлений).
#[test]
fn resistance_implant_updates_resistances_after_installation() {
    let Some(mut scene) = load("h_house") else {
        return;
    };
    let hero = pick_player(&scene);
    scene.debug_pin_combat_mode(Some(false));
    scene.debug_set_frame_size(1280, 720);

    let base = scene.body(hero).resistances;
    // oilrill/science-тела несут терморегуляторы спавном; берём тело игрока — у него чисто.
    assert_eq!(base.shock, scene.body(hero).resistances.shock);

    // Шипнутый antishocker несёт +45 shock (equipment.txt).
    install_implant(&mut scene, hero, "antishocker", "antishocker");
    assert!(implant_is_installed(&mut scene, "antishocker"));

    let after = scene.body(hero).resistances;
    eprintln!("AUDIT_RES base={:?} after={:?}", base, after);
    assert_eq!(after.shock, base.shock + 45, "shock: A[23] += amount");
    assert_eq!(after.flame, base.flame, "flame не тронут");
    assert_eq!(after.electric, base.electric, "electric не тронут");
}
