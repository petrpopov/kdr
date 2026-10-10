//! Тесты сцены: единый «активный предмет» (`sub_516A10`) у лечения, описания, ПКМ и иконки HUD.

use super::*;
use crate::logic::screens::GameScreenState;

/// Боец h_house с «дырявым» рюкзаком: в руках `du`, на слоте 26 аптечка (заряд 3); быстрый доступ поднят и стоит на аптечке.
fn body_with_the_kit_selected(scene: &mut GameScene) -> usize {
    let body = a_body_with_a_gappy_storage(scene);
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(26);
    body
}

/// `sub_56C230`/`sub_573360`: лечит АКТИВНАЯ аптечка (`sub_516A10(info, 32)`), а не только лежащая в руках. До правки аптечка под курсором быстрого доступа не считалась.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_medikit_chosen_in_quick_access_treats_and_turns_ctrl_into_the_treatment_cursor() {
    let mut scene = real_h_house();
    let body = body_with_the_kit_selected(&mut scene);

    assert!(
        matches!(
            scene.treatment_verdict(body),
            TreatmentVerdict::Dose { slot: 26, .. }
        ),
        "аптечка под курсором быстрого доступа — активный предмет, лечение доступно"
    );
    assert!(
        scene
            .cursor_selection()
            .expect("боец выделен")
            .holds_treatment_item,
        "Ctrl с активной аптечкой даёт курсор лечения"
    );

    // Флаг опущен: активны руки (оружие), аптечка в рюкзаке не лечит.
    scene.body_mut(body).fast_access = false;
    assert!(matches!(
        scene.treatment_verdict(body),
        TreatmentVerdict::NoMedikit
    ));
    assert!(!scene.cursor_selection().unwrap().holds_treatment_item);
}

/// Лечение целиком: аптечка выбрана в быстром доступе, раненый пациент выздоравливает.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_quick_access_medikit_heals_the_wounded_patient() {
    let mut scene = real_h_house();
    let body = body_with_the_kit_selected(&mut scene);
    let mut health = scene.body(body).health.expect("у бойца есть здоровье");
    health.current = (health.max - 5).max(1);
    scene.body_mut(body).health = Some(health);
    let before = health.current;
    let done = scene.treat(body, body);
    assert!(done.is_some(), "аптечка из быстрого доступа лечит");
    assert!(scene.body(body).health.unwrap().current > before);
}

fn point_over_the_weapon_icon(scene: &mut GameScene) -> (i32, i32) {
    lay_out_hud_for_clicks(scene);
    find_widget_point(
        scene.ui.hud.as_ref().expect("h_house builds a HUD"),
        "weapon_icon",
    )
    .expect("weapon_icon виден: у активного предмета есть иконка")
}

fn at(x: i32, y: i32) -> UiEvent {
    UiEvent::CursorPosition {
        physical: (f64::from(x), f64::from(y)),
    }
}

/// ПКМ по иконке описывает АКТИВНЫЙ предмет (`sub_56E1A0` → `sub_516A10(inv, 2047)`), а не оружие в руках; ЛКМ окна описания НЕ открывает (`sub_56E1A0`: ЛКМ `dword_70DA54` → `sub_56B5D0`). С дрожью мыши между нажатием и отпусканием.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_hud_icon_describes_the_active_item_not_the_weapon_in_the_hands() {
    for button_is_right in [true, false] {
        let mut scene = real_h_house();
        let body = body_with_the_kit_selected(&mut scene);
        let sound = SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = silent_ctx(&sound, &text);
        scene.input.frame_size = (800, 600);
        scene.rig.tactical_cursor = true;
        let (x, y) = point_over_the_weapon_icon(&mut scene);
        let (down, up) = if button_is_right {
            (right_mouse_event(true), right_mouse_event(false))
        } else {
            (mouse_event(true), mouse_event(false))
        };
        scene.on_event(at(x, y), &mut ctx);
        scene.on_event(down, &mut ctx);
        scene.on_event(at(x + 1, y), &mut ctx);
        if !button_is_right {
            scene.on_event(up, &mut ctx);
            assert_ne!(
                scene.ui.screens.current(),
                GameScreenState::Description,
                "ЛКМ по иконке не открывает описание (тело {body})"
            );
            assert!(scene.ui.description_item.is_none());
            continue;
        }
        // ПКМ ещё удержана: окно, открытое ею, живёт до отпускания.
        assert_eq!(scene.ui.screens.current(), GameScreenState::Description);
        assert!(
            matches!(
                scene.ui.description_item,
                Some(carried::Carried::Medikit { .. })
            ),
            "карточка — аптечки, выбранной в быстром доступе (тело {body})"
        );
        scene.on_event(up, &mut ctx);
    }
}

/// Сканер в быстром доступе: ЛКМ по иконке (`sub_56E1A0` → `sub_56B5D0` → `sub_5303D0`) включает импульс — тела в радиусе `range` (`termoscanner` = 10, {ДАН} `equipment.txt`) проявляются сквозь стены, дальше радиуса — нет; в бою списывается `mp_to_activate` (10); окна описания нет. До правки ЛКМ открывала «инфо». С дрожью мыши между нажатием и отпусканием.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_left_click_on_a_quick_access_scanner_pulses_instead_of_describing_it() {
    quiet_after_load();
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);
    scene.body_mut(body).inventory.take(26);
    scene
        .body_mut(body)
        .inventory
        .place(26, carried::Carried::Scanner("termoscanner".to_owned()));
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(26);
    scene.world.combat.current = true;
    scene.body_mut(body).current_mp = Some(30);
    let center = scene.body(body).position;
    let others: Vec<usize> = scene
        .bodies()
        .filter(|(index, placement)| *index != body && placement.team != squad::PLAYER_TEAM)
        .map(|(index, _)| index)
        .take(2)
        .collect();
    let [near, far] = others[..] else {
        panic!("на h_house нужны два чужих тела");
    };
    // Ближнее — в 6 единицах (внутри радиуса 10), дальнее — в 14 (вне его); ни одно не нарисовано.
    scene.body_mut(near).position = [center[0] + 6.0, center[1], center[2]];
    scene.body_mut(far).position = [center[0], center[1] + 14.0, center[2]];
    scene.sighting.drawn_marks.remove(&near);
    scene.sighting.drawn_marks.remove(&far);

    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.rig.tactical_cursor = true;
    let (x, y) = point_over_the_weapon_icon(&mut scene);
    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(at(x + 1, y), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);

    assert_ne!(
        scene.ui.screens.current(),
        GameScreenState::Description,
        "ЛКМ по сканеру не открывает «инфо»"
    );
    assert!(
        scene.sighting.drawn_marks.contains(&near),
        "тело в радиусе сканера проявилось"
    );
    assert!(
        !scene.sighting.drawn_marks.contains(&far),
        "тело дальше радиуса сканера не проявилось"
    );
    assert_eq!(
        scene.body(body).current_mp,
        Some(20),
        "импульс в бою стоит mp_to_activate = 10"
    );

    // Очков хода меньше цены: импульса нет (`0x530423 jl`), очки не тратятся.
    scene.body_mut(body).current_mp = Some(9);
    scene.sighting.drawn_marks.remove(&near);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);
    assert!(!scene.sighting.drawn_marks.contains(&near));
    assert_eq!(scene.body(body).current_mp, Some(9));
}

/// YOLO «сканер как в доремастере» (`port.yolo.scanner_mode`): пока сканер — активный предмет, человек в обычном конусе зрения виден сквозь стены; без сканера, без YOLO mode, вне конуса и в режиме «импульс 1.64» стены работают как раньше. ЛКМ по иконке в этом режиме импульса не даёт и очков не тратит.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_pre_remaster_scanner_sees_people_through_walls_inside_the_cone_only() {
    use crate::core::yolo;
    use crate::core::yolo_gear::{self, ScannerMode};

    quiet_after_load();
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);
    scene.body_mut(body).inventory.take(26);
    scene
        .body_mut(body)
        .inventory
        .place(26, carried::Carried::Scanner("termoscanner".to_owned()));
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(26);
    let centre = scene.body(body).position;
    let probe = scene
        .bodies()
        .find(|(index, placement)| {
            *index != body
                && placement.team != squad::PLAYER_TEAM
                && placement.section == Section::People
        })
        .map(|(index, _)| index)
        .expect("на h_house есть чужой человек");

    // Видит ли `body` пробу там, где она стоит сейчас.
    let sees = |scene: &GameScene| -> bool {
        scene
            .visible_bodies(body)
            .is_some_and(|seen| seen.contains(&probe))
    };

    // Ищем точку, где стены прячут человека от обычного зрения, а конус сканера его накрывает.
    yolo::set_thread_override(Some(true));
    let mut found = None;
    'sweep: for radius in [5.0_f32, 6.5, 8.0, 10.0, 12.0] {
        for step in 0..72 {
            let angle = (step as f32) * 5.0_f32.to_radians();
            let spot = [
                centre[0] + radius * angle.cos(),
                centre[1] + radius * angle.sin(),
                centre[2],
            ];
            scene.body_mut(probe).position = spot;
            yolo_gear::set_scanner_mode_override(Some(ScannerMode::Pulse164));
            let plain = sees(&scene);
            yolo_gear::set_scanner_mode_override(Some(ScannerMode::PreRemaster));
            let xray = sees(&scene);
            if !plain && xray {
                found = Some(spot);
                break 'sweep;
            }
        }
    }
    let spot = found.expect("на h_house есть точка, где стена прячет человека в конусе сканера");
    scene.body_mut(probe).position = spot;

    // Режим «как в доремастере» + сканер активен: виден.
    yolo_gear::set_scanner_mode_override(Some(ScannerMode::PreRemaster));
    assert!(sees(&scene), "сканер снимает стену в конусе");
    // Режим «импульс 1.64»: стена прячет, как в оригинале.
    yolo_gear::set_scanner_mode_override(Some(ScannerMode::Pulse164));
    assert!(!sees(&scene), "в режиме импульса зрение прежнее");
    // YOLO mode выключен: режим доремастера не действует.
    yolo_gear::set_scanner_mode_override(Some(ScannerMode::PreRemaster));
    yolo::set_thread_override(Some(false));
    assert!(!sees(&scene), "без YOLO mode - как в оригинале");
    yolo::set_thread_override(Some(true));
    // Сканер не активный предмет (быстрый доступ опущен, он лежит в рюкзаке): зрение прежнее.
    scene.body_mut(body).fast_access = false;
    assert!(!sees(&scene), "сканер в рюкзаке не активен");
    scene.body_mut(body).fast_access = true;
    assert!(sees(&scene), "снова активен - снова виден");

    // Вне конуса сканер не помогает: радиус дальше внешнего радиуса зрения.
    scene.body_mut(probe).position = [centre[0] + 200.0, centre[1], centre[2]];
    assert!(!sees(&scene), "далеко за радиусом зрения - не виден");

    // ЛКМ по иконке в режиме доремастера: ни импульса, ни трат очков.
    scene.body_mut(probe).position = spot;
    scene.world.combat.current = true;
    scene.body_mut(body).current_mp = Some(30);
    scene.sighting.drawn_marks.remove(&probe);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.rig.tactical_cursor = true;
    let (x, y) = point_over_the_weapon_icon(&mut scene);
    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(at(x + 1, y), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);
    assert_eq!(
        scene.body(body).current_mp,
        Some(30),
        "в режиме доремастера иконка очков не тратит"
    );
    yolo::set_thread_override(None);
    yolo_gear::set_scanner_mode_override(None);
}

/// ПКМ в открытом инвентаре (режим 4 `SESlotView`, `0x4859EE`) показывает описание предмета под курсором; раньше правая кнопка глоталась целиком при любом открытом экране.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_right_click_in_the_open_inventory_describes_the_item_under_the_cursor() {
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    scene.input.frame_size = (800, 600);
    scene.rig.tactical_cursor = true;
    scene.open_screen(GameScreenState::Inventory);
    scene.layout_in_game_screens(800, 600);
    let (ox, oy) = scene
        .ui
        .in_game_screens
        .get("InventoryScreen")
        .expect("лист инвентаря загружен")
        .origin();
    let [l, t, r, b] = scene
        .inventory_layout()
        .expect("раскладка")
        .groups
        .iter()
        .flat_map(|group| group.items.iter())
        .find(|item| item.icon.contains("medikit"))
        .expect("аптечка видна в раскладке")
        .rect;
    let (x, y) = ((l + r) / 2 + ox, (t + b) / 2 + oy);
    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(right_mouse_event(true), &mut ctx);
    scene.on_event(at(x + 1, y), &mut ctx);

    assert_eq!(scene.ui.screens.current(), GameScreenState::Description);
    assert_eq!(
        scene.ui.description_item,
        scene.body(body).inventory.slot(26).cloned(),
        "карточка — предмета под курсором"
    );
}

/// Листание быстрого доступа меняет АКТИВНЫЙ предмет (его модель и иконку), но не двигает предметы между руками и рюкзаком: `sub_56EFF0` трогает только курсор.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cycling_quick_access_never_moves_the_item_out_of_the_hands() {
    let mut scene = real_h_house();
    let body = body_with_the_kit_selected(&mut scene);
    let hands_before = scene.body(body).inventory.slot(3).cloned();
    assert!(scene.cycle_fast_access(true));
    assert_eq!(scene.body(body).inventory.slot(3).cloned(), hands_before);
    assert_ne!(
        scene.active_item_slot(body, carried::class::ANY),
        Some(3),
        "активным стал выбранный в кольце предмет"
    );
}

/// Боец с гранатой на слоте 24, курсором быстрого доступа на ней; возвращает номер тела и точку броска рядом.
fn body_aiming_the_quick_access_grenade(scene: &mut GameScene) -> (usize, [f32; 3]) {
    let body = a_body_with_a_gappy_storage(scene);
    scene.body_mut(body).fast_access = true;
    scene.body_mut(body).fast_access_slot = Some(24);
    // Кадр, в который курсор уже стоял на гранате: так предмет запоминается до броска.
    scene.settle_fast_access_cursors();
    let at = scene.body(body).position;
    (body, [at[0] + 3.0, at[1], at[2]])
}

/// {ПСК sub_581BB0} Брошена одна из двух одинаковых гранат — курсор остаётся на оставшейся такой же, а не уходит в руки.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn throwing_one_of_two_grenades_keeps_the_cursor_on_the_other() {
    let mut scene = real_h_house();
    let (body, aim) = body_aiming_the_quick_access_grenade(&mut scene);
    scene
        .body_mut(body)
        .inventory
        .place(23, carried::Carried::Grenade("handy_grenade".to_owned()));
    scene.release_grenade(body, 24, aim, &mut None);
    assert!(
        scene.body(body).fast_access,
        "значок рюкзака остаётся поднятым"
    );
    assert_eq!(scene.body(body).fast_access_slot, Some(23));
    assert_eq!(
        scene.active_item_slot(body, carried::class::ANY),
        Some(23),
        "активна вторая граната, а не оружие в руках"
    );
}

/// {ПСК sub_581BB0} Брошена единственная такая граната — курсор переезжает на следующий предмет рюкзака.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn throwing_the_only_grenade_moves_the_cursor_to_the_next_backpack_item() {
    let mut scene = real_h_house();
    let (body, aim) = body_aiming_the_quick_access_grenade(&mut scene);
    scene.release_grenade(body, 24, aim, &mut None);
    assert!(scene.body(body).fast_access);
    let slot = scene
        .active_item_slot(body, carried::class::ANY)
        .expect("у бойца есть активный предмет");
    assert_eq!(slot, 26, "следующий в кольце — аптечка");
    assert_eq!(scene.body(body).fast_access_slot, Some(26));
}

/// {ПСК sub_581BB0} В рюкзаке ничего не осталось — флаг `+72` сбрасывается, активны руки, значок рюкзака гаснет.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn throwing_the_last_backpack_item_returns_to_the_hands() {
    let mut scene = real_h_house();
    let (body, aim) = body_aiming_the_quick_access_grenade(&mut scene);
    for slot in [26, 27] {
        scene.body_mut(body).inventory.take(slot);
    }
    scene.release_grenade(body, 24, aim, &mut None);
    assert!(!scene.body(body).fast_access, "флаг быстрого доступа снят");
    assert_eq!(scene.body(body).fast_access_slot, None);
    assert_eq!(scene.active_item_slot(body, carried::class::ANY), Some(3));
}

/// Предмет под курсором ушёл не броском (выброс, перекладка) — кадровая сверка делает то же самое.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_cursor_item_removed_any_other_way_is_reseated_by_the_frame_check() {
    let mut scene = real_h_house();
    let (body, _aim) = body_aiming_the_quick_access_grenade(&mut scene);
    scene.body_mut(body).inventory.take(24);
    scene.settle_fast_access_cursors();
    assert!(scene.body(body).fast_access);
    assert_eq!(scene.body(body).fast_access_slot, Some(26));
}

/// Открыть прилавок `doshi` на china_town (у него есть товар) и выбрать бойца; возвращает точку в середине картинки товара.
fn open_doshis_counter(scene: &mut GameScene) -> (i32, i32) {
    let doshi = scene
        .bodies()
        .find(|(_, placement)| placement.sys_name == "doshi")
        .map(|(number, _)| number)
        .expect("на china_town стоит doshi с товаром");
    let buyer = scene
        .bodies()
        .find(|(_, placement)| placement.section == Section::People)
        .map(|(number, _)| number)
        .expect("на china_town стоят люди");
    scene.world.selected = Some(buyer);
    scene.debug_open_trade_with(doshi);
    scene.input.frame_size = (800, 600);
    scene.rig.tactical_cursor = true;
    scene.layout_in_game_screens(800, 600);
    let screen = scene
        .ui
        .in_game_screens
        .get("TradeScreen")
        .expect("лист торговли загружен");
    let (left, top, right, bottom) = screen
        .widget("commodity")
        .expect("в листе есть commodity")
        .region
        .bounds();
    let (origin_x, origin_y) = screen.origin();
    ((left + right) / 2 + origin_x, (top + bottom) / 2 + origin_y)
}

/// ПКМ над товаром торговца открывает карточку ВЫДЕЛЕННОГО товара; с дрожью мыши между нажатием и отпусканием. До правки правая кнопка работала только над предметами бойца (сетка слотов), а у торговца не было слотов вовсе.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_right_click_on_the_traders_commodity_describes_it() {
    let mut scene = real_level("china_town");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let (x, y) = open_doshis_counter(&mut scene);
    let wanted = scene
        .trade_selected_item()
        .cloned()
        .expect("на открытой вкладке есть выделенный товар");
    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(right_mouse_event(true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Description);
    scene.on_event(at(x + 1, y), &mut ctx);
    assert_eq!(scene.ui.description_item, Some(wanted));
}

/// Окно описания живёт, пока ПКМ удержана (`DescriptionScreen` слот 37, `dword_70DA68`); отпускание закрывает ТОЛЬКО его — торговля под ним остаётся.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn releasing_the_right_button_closes_only_the_description() {
    let mut scene = real_level("china_town");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let (x, y) = open_doshis_counter(&mut scene);
    let trader = scene.trade_partner();
    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(right_mouse_event(true), &mut ctx);
    scene.on_event(at(x + 1, y), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Description);
    scene.on_event(right_mouse_event(false), &mut ctx);
    assert_eq!(
        scene.ui.screens.current(),
        GameScreenState::Trade,
        "под окном описания была торговля"
    );
    assert_eq!(scene.trade_partner(), trader, "сессия торговли жива");
}

/// `Esc` под окном описания закрывает только его, второй `Esc` — уже торговлю.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn escape_closes_the_description_and_leaves_the_trade_open() {
    let mut scene = real_level("china_town");
    quiet_after_load();
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let (x, y) = open_doshis_counter(&mut scene);
    let trader = scene.trade_partner();
    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(right_mouse_event(true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Description);
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Trade);
    assert_eq!(scene.trade_partner(), trader);
    scene.on_event(key_event(KeyCode::Escape, true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::None);
}

/// Левый клик по открытому окну закрывает его (слово владельца), с дрожью мыши между нажатием и отпусканием, и не уходит в мир под ним.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_left_click_closes_the_description_and_returns_to_the_trade() {
    let mut scene = real_level("china_town");
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = silent_ctx(&sound, &text);
    let (x, y) = open_doshis_counter(&mut scene);
    let selected = scene.world.selected;
    scene.on_event(at(x, y), &mut ctx);
    scene.on_event(right_mouse_event(true), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Description);
    scene.on_event(at(5, 5), &mut ctx);
    scene.on_event(mouse_event(true), &mut ctx);
    scene.on_event(at(6, 5), &mut ctx);
    scene.on_event(mouse_event(false), &mut ctx);
    assert_eq!(scene.ui.screens.current(), GameScreenState::Trade);
    assert_eq!(scene.world.selected, selected, "клик не дошёл до мира");
}

/// Текст виджета `text`/`textbox` листа — парный к [`set_widget_text`].
fn screen_text(screen: &crate::logic::interface::Screen, widget: &str) -> String {
    use crate::logic::interface::Body;
    match screen.widget(widget).map(|w| &w.body) {
        Some(Body::Text(style)) => style.text.clone(),
        Some(Body::TextBox(tb)) => tb.style.text.clone(),
        _ => String::new(),
    }
}

/// Карточка несёт требования, а картинка предмета встаёт в квадрат `image_place` окна: раньше окно показывало вес, цену и урон, а квадрат слева пустовал.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_description_shows_the_requirements_and_the_item_picture() {
    let mut scene = real_h_house();
    let _body = a_body_with_a_gappy_storage(&mut scene);
    scene.open_description_of(carried::Carried::Weapon {
        weapon: "du".to_owned(),
        ammo: None,
        rounds: None,
    });
    scene.layout_in_game_screens(800, 600);
    scene.sync_in_game_screens();
    let strings = &scene.level.strings;
    let screen = scene
        .ui
        .in_game_screens
        .get("DescriptionScreen")
        .expect("лист описания загружен");
    let left = screen_text(screen, "left");
    assert!(
        left.contains(strings.get("tp_strength")) && left.contains(strings.get("tp_wisdom")),
        "в левой колонке требования силы и интеллекта: {left:?}"
    );
    let (picture, region) = scene
        .description_picture()
        .expect("у оружия есть картинка в квадрате image_place");
    assert!(picture.starts_with("pictures/interface/inventory/"));
    assert!(region[2] > region[0] && region[3] > region[1]);
}

/// Раскладка Хакера из сейва владельца (prison): ручная граната в слоте 5, аптечка в 29, подобранная шоковая граната в 31; курсор быстрого доступа — на шоковой. Шоковая брошена → {ПСК sub_581BB0} равной в кольце нет → курсор на ПЕРВЫЙ предмет кольца по возрастанию слота (`sub_5830C0` идёт `sub_513B40` вперёд с начала группы `8`), то есть на ручную гранату в слоте 5, а не на соседнюю аптечку.
/// Следующий клик по врагу бросает ручную гранату — то, что показал лог владельца (`BOOM ... blast r 4.0, dmg [(1, 30.0)...]`); иконка панели — та же граната ([`GameScene::active_item_slot`] с любой маской).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn after_the_spent_grenade_the_cursor_goes_to_the_first_ring_item_like_the_hackers_storage() {
    let mut scene = real_h_house();
    let body = a_body_with_a_gappy_storage(&mut scene);
    {
        let placement = scene.body_mut(body);
        placement.inventory.grow_to(33);
        for slot in 4..33 {
            placement.inventory.take(slot);
        }
        placement
            .inventory
            .place(5, carried::Carried::Grenade("handy_grenade".to_owned()));
        placement.inventory.place(
            29,
            carried::Carried::Medikit {
                equipment: "standart_medikit".to_owned(),
                charge: Some(18),
            },
        );
        placement.inventory.place(
            31,
            carried::Carried::Grenade("police_shock_grenade".to_owned()),
        );
        placement.fast_access = true;
        placement.fast_access_slot = Some(31);
    }
    scene.settle_fast_access_cursors();
    let at = scene.body(body).position;
    scene.release_grenade(body, 31, [at[0] + 3.0, at[1], at[2]], &mut None);
    assert!(scene.body(body).fast_access);
    assert_eq!(scene.body(body).fast_access_slot, Some(5));
    let slot = scene
        .active_item_slot(body, carried::class::ANY)
        .expect("активный предмет есть");
    assert_eq!(
        scene.body(body).inventory.slot(slot),
        Some(&carried::Carried::Grenade("handy_grenade".to_owned())),
        "иконка панели и бросок — ручная граната"
    );
    assert_eq!(
        GameScene::throw_item_slot_of(scene.body(body)),
        Some(5),
        "бросок возьмёт ровно то, что показывает панель"
    );
}
