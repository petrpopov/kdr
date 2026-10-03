use super::*;

const GAME_SCREEN: &str = "name\ttype\tregion\tlink\timage\tstatic_states\tstatic_image0\t\
static_image1\tstatic_image2\tstatic_image3\ttext_font\ttext_color\ttext_text\ttext_align\r\n\
\t\t0,0,640,480\t\t\t\t\t\t\t\t\t\t\r\n\
metal\twidget\t0,320,360,480\tleft_bottom\tmetal.tga\t\t\t\t\t\t\t\t\t\r\n\
run\tstatic\t43,319,70,348\tleft_bottom\t\t3\t\trun.tga\trun_gray.tga\t\t\t\t\t\r\n\
run_hot\tstatic\t43,319,70,348\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
sit\tstatic\t72,318,99,347\tleft_bottom\t\t3\t\tsit.tga\tsit_gray.tga\t\t\t\t\t\r\n\
sit_hot\tstatic\t72,318,99,347\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
special\tstatic\t126,346,153,375\tleft_bottom\t\t3\t\tsp.tga\tsp_g.tga\t\t\t\t\t\r\n\
special_hot\tstatic\t126,346,153,375\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
use\tstatic\t102,327,129,356\tleft_bottom\t\t3\t\tuse.tga\tuse_g.tga\t\t\t\t\t\r\n\
use_hot\tstatic\t102,327,129,356\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
eyes\tstatic\t125,441,147,463\tleft_bottom\t\t3\t\teyes.tga\t\t\t\t\t\t\r\n\
roof\tstatic\t124,417,146,439\tleft_bottom\t\t3\t\troof.tga\t\t\t\t\t\t\r\n\
journal\tstatic\t594,456,638,475\tright_bottom\t\t3\t\tsign.tga\t\t\t\t\t\t\r\n\
endturn\tstatic\t1,431,42,478\tleft_bottom\t\t3\t\tend.tga\t\t\t\t\t\t\r\n\
endturn_hot\tstatic\t1,431,42,478\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
menu\tstatic\t1,330,23,388\tleft_bottom\t\t3\t\tmenu.tga\t\t\t\t\t\t\r\n\
menu_hot\tstatic\t1,330,23,388\tleft_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
visibility\tstatic\t119,394,141,416\tleft_bottom\t\t3\t\tvis.tga\t\t\t\t\t\t\r\n\
autoshot\tstatic\t253,436,285,464\tleft_bottom\t\t3\t\tauto_s.tga\tauto_p.tga\t\t\t\t\t\r\n\
snapshot\tstatic\t213,437,246,465\tleft_bottom\t\t3\t\tsnap_s.tga\tsnap_p.tga\t\t\t\t\t\r\n\
aimshot\tstatic\t175,437,208,465\tleft_bottom\t\t3\t\taim_s.tga\taim_p.tga\t\t\t\t\t\r\n\
backpack\tstatic\t309,425,352,468\tleft_bottom\t\t3\t\tbp_s.tga\tbp_p.tga\t\t\t\t\t\r\n\
reload\tstatic\t154,424,169,464\tleft_bottom\t\t3\treload_s.tga\treload_n.tga\treload_p.tga\t\t\t\t\t\r\n\
up_arrow\tstatic\t333,375,346,395\tleft_bottom\t\t3\tup_s.tga\tup_p.tga\tup_p.tga\t\t\t\t\t\r\n\
down_arrow\tstatic\t333,398,346,418\tleft_bottom\t\t3\tdn_s.tga\tdn_p.tga\tdn_p.tga\t\t\t\t\t\r\n\
message_control\tstatic\t614,385,633,438\tright_bottom\t\t3\t\tmd.tga\tmu.tga\t\t\t\t\t\r\n\
message_up\tstatic\t614,385,633,410\tright_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
message_down\tstatic\t614,411,633,438\tright_bottom\t\t0\t\t\t\t\t\t\t\t\r\n\
head\tstatic\t46,376,96,461\tleft_bottom\t\t4\t\th2.tga\th1.tga\th.tga\t\t\t\t\r\n\
body\tstatic\t46,376,96,461\tleft_bottom\t\t4\t\tb2.tga\tb1.tga\tb.tga\t\t\t\t\r\n\
hands\tstatic\t46,376,96,461\tleft_bottom\t\t4\t\tn2.tga\tn1.tga\tn.tga\t\t\t\t\r\n\
legs\tstatic\t46,376,96,461\tleft_bottom\t\t4\t\tl2.tga\tl1.tga\tl.tga\t\t\t\t\r\n\
electric\tstatic\t36,391,48,415\tleft_bottom\t\t2\t\telectric.tga\t\t\t\t\t\t\r\n\
shock\tstatic\t86,427,100,445\tleft_bottom\t\t2\t\tshock.tga\t\t\t\t\t\t\r\n\
flame\tstatic\t38,424,50,447\tleft_bottom\t\t2\t\tfire.tga\t\t\t\t\t\t\r\n\
weapon_icon\tstatic\t163,375,328,420\tleft_bottom\t\t\t\t\t\t\t\t\t\t\r\n\
ammo_desc\ttext\t167,359,326,370\tleft_bottom\t\t\t\t\t\t\tmila_s\t65280\t\thcenter|vcenter\r\n\
aimshot_mp\ttext\t180,420,205,431\tleft_bottom\t\t\t\t\t\t\toskar\t65280\t\thcenter|vcenter\r\n\
snapshot_mp\ttext\t219,420,244,431\tleft_bottom\t\t\t\t\t\t\toskar\t65280\t\thcenter|vcenter\r\n\
autoshot_mp\ttext\t258,420,283,431\tleft_bottom\t\t\t\t\t\t\toskar\t65280\t\thcenter|vcenter\r\n";

const MONITOR: &str = "name\ttype\tregion\tlink\timage\tstatic_states\tstatic_image0\t\
static_image1\ttext_font\ttext_color\ttext_text\ttext_align\r\n\
\t\t0,0,108,56\t\tmonitor.tga\t\t\t\t\t\t\t\r\n\
icon\tstatic\t16,11,50,45\tleft_top\t\t0\t\t\t\t\t\t\r\n\
invehicle\twidget\t37,38,54,47\tleft_top\tpictures/interface/GameScreen/invehicle.tga\t\t\t\t\t\t\t\r\n\
inmovement\twidget\t41,38,52,47\tleft_top\tpictures/interface/GameScreen/inmovement.tga\t\t\t\t\t\t\t\r\n\
inpanic\twidget\t36,12,50,26\tleft_top\tpictures/interface/GameScreen/inpanic.tga\t\t\t\t\t\t\t\r\n\
levelup\twidget\t0,0,20,26\tleft_top\tpictures/interface/GameScreen/levelup.tga\t\t\t\t\t\t\t\r\n\
health\ttext\t50,30,78,42\tleft_top\t\t\t\t\toskar\t16746632\t100\tright|vcenter\r\n\
maxhealth\ttext\t83,30,107,42\tleft_top\t\t\t\t\toskar\t16746632\t100\tleft|vcenter\r\n\
movepoints\ttext\t50,12,78,24\tleft_top\t\t\t\t\toskar\t65280\t0\tright|vcenter\r\n\
maxmovepoints\ttext\t83,12,107,24\tleft_top\t\t\t\t\toskar\t65280\t0\tleft|vcenter\r\n";

/// п.15: строка монитора с произвольными битами ламп.
fn lamp_row(levelup: bool, in_panic: bool, in_movement: bool) -> MonitorRow {
    MonitorRow {
        body: 0,
        health: 10,
        max_health: 10,
        movepoints: 10,
        max_movepoints: 10,
        selected: false,
        sys_name: String::new(),
        portrait: PortraitState::Normal,
        in_vehicle: false,
        levelup,
        in_panic,
        in_movement,
    }
}

/// Видимость виджета панели №0 по имени (лампы — `widget`/`static`, не текст).
fn lamp_visible(hud: &Hud, name: &str) -> Option<bool> {
    hud.monitors
        .first()
        .and_then(|screen| screen.widget(name))
        .map(|widget| widget.visible)
}

/// п.15 (§A9) ≙ [ПСК sub_4682A0]: биты 1/2/3 слова статуса зажигают `inmovement`/
/// `levelup`/`inpanic`; нулевые биты гасят. `levelup` проверяется отдельным миганием.
#[test]
fn the_panic_and_movement_lamps_follow_their_status_bits() {
    let mut hud = hud();
    hud.set_monitor(0, Some(&lamp_row(false, true, true)), true, 0.0);
    assert_eq!(
        lamp_visible(&hud, "inpanic"),
        Some(true),
        "бит паники горит"
    );
    assert_eq!(
        lamp_visible(&hud, "inmovement"),
        Some(true),
        "бит движения горит"
    );
    assert_eq!(
        lamp_visible(&hud, "invehicle"),
        Some(false),
        "сидящего в носителе нет — лампа погашена"
    );

    hud.set_monitor(0, Some(&lamp_row(false, false, false)), true, 1.0);
    assert_eq!(
        lamp_visible(&hud, "inpanic"),
        Some(false),
        "паника кончилась — лампа погашена"
    );
    assert_eq!(
        lamp_visible(&hud, "inmovement"),
        Some(false),
        "тело стоит — лампа погашена"
    );
}

/// п.15 ≙ [ПСК sub_4682A0 + sub_467800]: лампа `levelup` загорается в момент бита,
/// ставит штамп и МИГАЕТ с полупериодом 0.5 по глобальному `dword_70D960` (порт подаёт
/// `clock_seconds`); снятый бит гасит лампу.
#[test]
fn the_levelup_lamp_lights_and_blinks_on_the_half_period_stamp() {
    let mut hud = hud();
    let row = lamp_row(true, false, false);

    // t=0: бит пришёл — лампа ГОРИТ, штамп поставлен.
    hud.set_monitor(0, Some(&row), true, 0.0);
    assert_eq!(lamp_visible(&hud, "levelup"), Some(true), "зажглась");

    // t=0.4: полпериода не прошло — всё ещё горит (штамп жив).
    hud.set_monitor(0, Some(&row), true, 0.4);
    assert_eq!(
        lamp_visible(&hud, "levelup"),
        Some(true),
        "внутри полупериода"
    );

    // t=0.6: 0.5 прошло — фаза перевернулась, лампа ПОГАШЕНА.
    hud.set_monitor(0, Some(&row), true, 0.6);
    assert_eq!(
        lamp_visible(&hud, "levelup"),
        Some(false),
        "первый переворот"
    );

    // t=1.2: ещё 0.5 (с запасом на f32-округление) — снова горит.
    hud.set_monitor(0, Some(&row), true, 1.2);
    assert_eq!(
        lamp_visible(&hud, "levelup"),
        Some(true),
        "второй переворот"
    );

    // Бит снят — лампа погашена, сколько ни тикай.
    hud.set_monitor(0, Some(&lamp_row(false, false, false)), true, 2.0);
    assert_eq!(
        lamp_visible(&hud, "levelup"),
        Some(false),
        "бит ушёл — погасла"
    );
}

const MESSAGE: &str = "name\ttype\tregion\tlink\timage\tstatic_states\tstatic_image0\t\
static_image1\tstatic_image2\tstatic_image3\tstatic_sound_click\ttextbox_font\ttextbox_color\t\
textbox_text\ttextbox_align\r\n\
\t\t230,215,630,480\t\tmessage.tga\t\t\t\t\t\t\t\t\t\t\r\n\
message_scroll\tstatic\t246,270,261,315\tright_bottom\t\t3\t\t\tmsd.tga\tmsu.tga\t\t\t\t\t\r\n\
message_scroll_down\tstatic\t246,293,261,315\tright_bottom\t\t0\t\t\t\t\t\t\t\t\t\r\n\
message_scroll_up\tstatic\t246,270,261,292\tright_bottom\t\t0\t\t\t\t\t\t\t\t\t\r\n\
message_box\ttextbox\t270,240,595,470\tright_bottom\t\t\t\t\t\t\t\tsmallest\t16746632\t\tleft|top\r\n";

/// W5c: шипнутая раскладка `VehicleMonitor.txt` — фон `car.tga` 154×66 `right_top`,
/// тексты `health`/`movepoints` шрифтом `msg_s`, `icon`-статик с двумя состояниями
/// (картинка состояния 1 — `car_push.tga`).
const VEHICLE_MONITOR: &str = "name\ttype\tregion\tlink\timage\tstatic_states\tstatic_image0\t\
static_image1\ttext_font\ttext_color\ttext_text\ttext_align\r\n\
\t\t485,0,639,66\tright_top\tcar.tga\t\t\t\t\t\t\t\r\n\
health\ttext\t611,18,637,30\tright_top\t\t\t\t\tmsg_s\t16666600\t100\thcenter|vcenter\r\n\
movepoints\ttext\t611,37,637,49\tright_top\t\t\t\t\tmsg_s\t16666600\t0\thcenter|vcenter\r\n\
icon\tstatic\t524,17,595,51\tright_top\t\t2\t\tcar_push.tga\t\t\t\t\r\n";

fn hud() -> Hud {
    let screen = Screen::parse("GameScreen.txt", GAME_SCREEN.as_bytes()).expect("hud");
    let monitor = Screen::parse("PersonMonitor.txt", MONITOR.as_bytes()).expect("monitor");
    let message = Screen::parse("MessageWindow.txt", MESSAGE.as_bytes()).expect("message");
    Hud::new(screen, &monitor, message, None)
}

/// HUD с панелью техники: лист [`Self::VEHICLE_MONITOR`] подан, как его подаёт сцена.
fn hud_with_vehicles() -> Hud {
    let screen = Screen::parse("GameScreen.txt", GAME_SCREEN.as_bytes()).expect("hud");
    let monitor = Screen::parse("PersonMonitor.txt", MONITOR.as_bytes()).expect("monitor");
    let message = Screen::parse("MessageWindow.txt", MESSAGE.as_bytes()).expect("message");
    let vehicle = Screen::parse("VehicleMonitor.txt", VEHICLE_MONITOR.as_bytes()).expect("vehicle");
    Hud::new(screen, &monitor, message, Some(&vehicle))
}

fn state_of(index: &Hud, name: &str) -> usize {
    match index.screen.widget(name).map(|widget| &widget.body) {
        Some(Body::Static(art)) => art.state,
        _ => usize::MAX,
    }
}

fn message_state_of(index: &Hud, name: &str) -> usize {
    match index.message_window.widget(name).map(|widget| &widget.body) {
        Some(Body::Static(art)) => art.state,
        _ => usize::MAX,
    }
}

fn text_of(screen: &Screen, name: &str) -> String {
    match screen.widget(name).map(|widget| &widget.body) {
        Some(Body::Text(style)) => style.text.clone(),
        Some(Body::TextBox(text_box)) => text_box.style.text.clone(),
        _ => String::new(),
    }
}

#[test]
fn the_fourteen_pairs_are_the_originals_own_index_order() {
    // `k = (offset - 168) / 8`, and both halves of a pair exist on the shipped sheet.
    assert_eq!(BUTTONS.len(), 14);
    assert_eq!(BUTTONS[0], ("run", "run_hot"));
    assert_eq!(BUTTONS[7], ("endturn", "endturn_hot"));
    assert_eq!(BUTTONS[13], ("backpack", "backpack"));
    for (index, (base, hot)) in BUTTONS.into_iter().enumerate() {
        assert!(button_action(index).is_some());
        assert!(!base.is_empty() && !hot.is_empty());
    }
    assert_eq!(button_action(14), None);
    assert_eq!(repeat_action(3), None);
}

#[test]
fn a_wound_counter_becomes_one_of_the_four_thresholds() {
    // Disassembled boundaries: 1, 5, 15.
    assert_eq!(body_state([0, 1, 2, 5], 0)[0..4], [1, 1, 2, 2]);
    assert_eq!(body_state([6, 15, 16, 99], 0)[0..4], [3, 3, 4, 4]);
    // The mask travels through untouched.
    assert_eq!(body_state([0; 4], 0b101)[4], 0b101);
}

#[test]
fn the_body_state_lands_on_the_four_silhouettes_and_the_three_lamps() {
    let mut hud = hud();
    hud.set_body_state([1, 2, 3, 3, 0b101]);
    assert_eq!(state_of(&hud, "head"), 1);
    assert_eq!(state_of(&hud, "body"), 2);
    assert_eq!(state_of(&hud, "hands"), 3);
    assert_eq!(state_of(&hud, "legs"), 3);
    assert_eq!(state_of(&hud, "electric"), 1, "bit 0");
    assert_eq!(state_of(&hud, "shock"), 0, "bit 1 is clear");
    assert_eq!(state_of(&hud, "flame"), 1, "bit 2");
}

#[test]
fn state_four_is_refused_and_the_widget_keeps_what_it_had() {
    // `static_states = 4` means indices 0..3; the counter's own top step is 4 and has nowhere
    // to go. The original's `Static::SetState` bounds check is what makes this a no-op.
    let mut hud = hud();
    hud.set_body_state([3, 3, 3, 3, 0]);
    hud.set_body_state([4, 4, 4, 4, 0]);
    assert_eq!(state_of(&hud, "head"), 3);
}

#[test]
fn a_toggle_writes_the_base_widget_and_not_the_hot_one() {
    // The correction in the module doc, pinned: `run_hot` has zero pictures, so a port that
    // wrote the state there would light nothing at all.
    let mut hud = hud();
    hud.set_toggle(0, true);
    assert_eq!(state_of(&hud, "run"), 1);
    assert_eq!(state_of(&hud, "run_hot"), 0);
    assert_eq!(hud.toggle(0), 1);
    hud.set_toggle(0, false);
    assert_eq!(hud.toggle(0), 0);
}

#[test]
fn an_invisible_hot_layer_stops_the_toggle_entirely() {
    let mut hud = hud();
    set_visible(hud.screen.widget_mut("run_hot").expect("run_hot"), false);
    hud.set_toggle(0, true);
    assert_eq!(state_of(&hud, "run"), 0, "`sub_466610` checks hot[k] first");
}

#[test]
fn enabling_a_button_picks_state_zero_and_disabling_picks_state_two() {
    let mut hud = hud();
    hud.set_button_enabled(0, false);
    assert_eq!(state_of(&hud, "run"), 2, "run_gray");
    assert!(!hud.screen.widget("run_hot").expect("hot").enabled);
    hud.set_button_enabled(0, true);
    assert_eq!(state_of(&hud, "run"), 0, "the engraved icon shows through");
    assert!(hud.screen.widget("run_hot").expect("hot").enabled);
}

#[test]
fn every_button_index_maps_to_its_own_action() {
    let actions: Vec<HudAction> = (0..14).filter_map(button_action).collect();
    assert_eq!(actions.len(), 14);
    assert_eq!(actions[7], HudAction::EndTurn);
    assert_eq!(actions[2], HudAction::ToggleHack);
    assert_eq!(actions[5], HudAction::ToggleRoof);
    assert_eq!(repeat_action(0), Some(HudAction::Reload));
}

/// F5 review fix 1: WHICH arrow goes which way, pinned by widget NAME rather than by index,
/// so the mutation "swap repeats 1 and 2" cannot survive.
///
/// `sub_56DE20`'s case `1` passes `sub_56EFF0(hero, 0)` = next, and `REPEATS[1]` is the
/// constructor's `this+280` = `up_arrow` (`recon-screens.md` line 250). So the UP arrow is
/// NEXT. Counter-intuitive, and written down in [`repeat_action`]'s own doc together with the
/// recon pass that says the opposite.
#[test]
fn the_up_arrow_is_next_and_the_down_arrow_is_previous() {
    assert_eq!(REPEATS[1], "up_arrow");
    assert_eq!(REPEATS[2], "down_arrow");
    assert_eq!(repeat_action(1), Some(HudAction::NextItem));
    assert_eq!(repeat_action(2), Some(HudAction::PreviousItem));
    // ...and through the real name lookup a click walks, which is the path the game uses.
    let mut hud = hud();
    assert_eq!(
        hud.on_static_event("up_arrow", WidgetEvent::Click),
        Some(HudAction::NextItem),
        "`up_arrow` is `this+280` = case 1 = `sub_56EFF0(hero, 0)` = next"
    );
    assert_eq!(
        hud.on_static_event("down_arrow", WidgetEvent::Click),
        Some(HudAction::PreviousItem)
    );
    assert_ne!(
        hud.on_static_event("up_arrow", WidgetEvent::Click),
        Some(HudAction::PreviousItem),
        "the pre-review port had the two arrows the other way round"
    );
}

#[test]
fn a_repeatable_button_lights_on_press_and_acts_on_release() {
    let mut hud = hud();
    assert_eq!(hud.on_static_event("reload", WidgetEvent::Press), None);
    assert_eq!(state_of(&hud, "reload"), 1);
    assert_eq!(
        hud.on_static_event("reload", WidgetEvent::Click),
        Some(HudAction::Reload)
    );
    assert_eq!(state_of(&hud, "reload"), 0);
    // Hover lights it, leaving puts it back -- and neither does anything.
    assert_eq!(hud.on_static_event("reload", WidgetEvent::Enter), None);
    assert_eq!(state_of(&hud, "reload"), 1);
    assert_eq!(hud.on_static_event("reload", WidgetEvent::Leave), None);
    assert_eq!(state_of(&hud, "reload"), 0);
}

#[test]
fn the_right_column_walks_the_extent_and_the_pane_arrows_scroll_a_line() {
    let mut hud = hud();
    // `sub_4657B0`: the upper zone of the right-hand column inlines `sub_464BA0` — one
    // half-step towards FULLY DRAWN — and lights the column's own picture (state 2 →
    // `message_up.tga`).
    assert_eq!(
        hud.on_static_event("message_up", WidgetEvent::Press),
        Some(HudAction::ExpandMessages)
    );
    assert_eq!(state_of(&hud, "message_control"), 2);
    assert_eq!(hud.on_static_event("message_up", WidgetEvent::Leave), None);
    assert_eq!(state_of(&hud, "message_control"), 0);
    // The lower zone inlines `sub_4647A0` — one half-step towards SUNK.
    assert_eq!(
        hud.on_static_event("message_down", WidgetEvent::Press),
        Some(HudAction::CollapseMessages)
    );
    assert_eq!(state_of(&hud, "message_control"), 1);
    assert_eq!(
        hud.on_static_event("message_down", WidgetEvent::Click),
        None,
        "the release only drops the light"
    );
    assert_eq!(state_of(&hud, "message_control"), 0);
}

#[test]
fn the_panes_own_arrows_scroll_one_line_and_light_their_column() {
    let mut hud = hud();
    // `sub_465BD0`: Press on the pane's own left-hand arrows scrolls the textbox ONE line
    // (`+220`, step 1) and lights `message_scroll` — state 2 for the up arrow
    // (`message_scroll_up.tga`), state 1 for the down one.
    assert_eq!(
        hud.on_static_event("message_scroll_up", WidgetEvent::Press),
        Some(HudAction::ScrollMessagesUp)
    );
    assert_eq!(message_state_of(&hud, "message_scroll"), 2);
    assert_eq!(
        hud.on_static_event("message_scroll_up", WidgetEvent::Leave),
        None
    );
    assert_eq!(message_state_of(&hud, "message_scroll"), 0);
    assert_eq!(
        hud.on_static_event("message_scroll_down", WidgetEvent::Press),
        Some(HudAction::ScrollMessagesDown)
    );
    assert_eq!(message_state_of(&hud, "message_scroll"), 1);
    assert_eq!(
        hud.on_static_event("message_scroll_down", WidgetEvent::Click),
        None
    );
    assert_eq!(message_state_of(&hud, "message_scroll"), 0);
}

#[test]
fn the_textbox_does_not_ride_the_sheet() {
    let mut hud = hud();
    // Half-drawn keeps the pane up with something to say.
    hud.sync(&HudState {
        messages: vec!["строка".to_owned()],
        message_extent_px: 132,
        ..HudState::default()
    });
    assert!(hud.message_visible);
    // The sheet's own `message_box` never draws — the textbox is re-regioned in the
    // original (`sub_467620`) — and the overlay that replaces it pins the lines to the
    // box's bottom (the textbox's own scroll-to-end). The slide itself (the arrows riding
    // with the sheet) is proven against the SHIPPED sheets in `interface_corpus`.
    assert!(
        !hud.message_window
            .widget("message_box")
            .expect("message_box")
            .visible
    );
    match &hud
        .message_text
        .widget("message_box")
        .expect("overlay")
        .body
    {
        Body::TextBox(text_box) => {
            assert_eq!(
                text_box.style.align.vertical(),
                crate::model::text::VAlign::Bottom
            );
            assert_eq!(text_box.style.text, "строка");
        }
        other => panic!("overlay is not a textbox: {other:?}"),
    }
}

#[test]
fn the_weapon_icon_carries_the_inventory_prefix_and_hides_with_empty_hands() {
    let mut hud = hud();
    hud.set_weapon(Some("weapons/maca"), "стандартные");
    let icon = hud.screen.widget("weapon_icon").expect("icon");
    assert!(icon.visible);
    assert_eq!(
        icon.image.as_deref(),
        Some("pictures/interface/inventory/weapons/maca.tga")
    );
    assert_eq!(text_of(&hud.screen, "ammo_desc"), "стандартные");
    hud.set_weapon(None, "");
    assert!(!hud.screen.widget("weapon_icon").expect("icon").visible);
    assert_eq!(text_of(&hud.screen, "ammo_desc"), "");
}

#[test]
fn a_price_the_body_cannot_pay_turns_red_but_only_in_combat() {
    let costs = shot_cost_texts([Some(12), Some(6), None], 8, true);
    assert_eq!(costs[0], ("12".to_owned(), COST_TOO_DEAR));
    assert_eq!(costs[1], ("6".to_owned(), COST_AFFORDABLE));
    assert_eq!(costs[2], (String::new(), COST_AFFORDABLE));
    // Out of combat nothing is billed at all, so everything is green.
    let peace = shot_cost_texts([Some(12), Some(6), None], 0, false);
    assert_eq!(peace[0].1, COST_AFFORDABLE);
}

#[test]
fn a_selected_body_lights_the_whole_panel() {
    let mut hud = hud();
    let state = HudState {
        selected: Some(SelectedBody {
            wounds: [0, 0, 0, 0],
            effects: 0,
            running: true,
            crouching: false,
            can_run: true,
            can_crouch: false,
            sticky_use: false,
            sticky_hack: true,
            fast_access: false,
            weapon_icon: Some("weapons/maca".to_owned()),
            ammo_text: "9x19".to_owned(),
            shot_costs: [Some(10), Some(5), None],
            active_is_weapon: true,
            fire_mode: 0,
            current_mp: 40,
            can_reload: true,
        }),
        monitors: vec![MonitorRow {
            body: 3,
            health: 42,
            max_health: 60,
            movepoints: 17,
            max_movepoints: 50,
            selected: true,
            sys_name: String::new(),
            portrait: PortraitState::Normal,
            in_vehicle: false,
            levelup: false,
            in_panic: false,
            in_movement: false,
        }],
        in_combat: true,
        roofs_hidden: true,
        visibility_shown: false,
        messages: vec!["дверь заперта".to_owned()],
        message_extent_px: 265,
        clock_seconds: 0.0,
        vehicles: Vec::new(),
    };
    hud.sync(&state);
    assert_eq!(state_of(&hud, "run"), 1, "running");
    assert_eq!(state_of(&hud, "special"), 1, "hack armed");
    assert_eq!(
        state_of(&hud, "sit"),
        0,
        "the enable greyed it and `sub_571D00`'s later toggle wrote over that -- see `sync`"
    );
    assert!(
        !hud.screen.widget("sit_hot").expect("sit_hot").enabled,
        "...but the hot layer really is off, so the button cannot be pressed"
    );
    assert_eq!(state_of(&hud, "roof"), 1);
    assert_eq!(state_of(&hud, "aimshot"), 1, "the selected mode");
    assert_eq!(state_of(&hud, "autoshot"), 2, "no burst on this weapon");
    assert_eq!(text_of(&hud.screen, "aimshot_mp"), "10");
    assert_eq!(text_of(&hud.screen, "autoshot_mp"), "");
    assert_eq!(text_of(&hud.screen, "ammo_desc"), "9x19");
    assert_eq!(text_of(&hud.monitors[0], "movepoints"), "17");
    assert_eq!(text_of(&hud.monitors[0], "maxhealth"), "60");
    assert_eq!(text_of(&hud.message_text, "message_box"), "дверь заперта");
    assert_eq!(hud.live_monitors, 1);
}

/// ≙ `PersonMonitor::update` (`sub_4682A0`, развилка `0x468323..0x468355`): вне боя ОБА поля
/// очков действия монитора показывают литерал `"--"`, а в бою — числа.
///
/// Идёт настоящим путём HUD — через [`Hud::sync`] с живым [`HudState`], а не вызовом
/// форматтера: именно так эти два виджета заполняет игра.
#[test]
fn out_of_combat_the_monitor_masks_both_movepoint_fields() {
    let row = MonitorRow {
        body: 3,
        health: 42,
        max_health: 60,
        movepoints: 17,
        max_movepoints: 50,
        selected: true,
        sys_name: String::new(),
        portrait: PortraitState::Normal,
        in_vehicle: false,
        levelup: false,
        in_panic: false,
        in_movement: false,
    };
    let state = |in_combat: bool| HudState {
        monitors: vec![row.clone()],
        in_combat,
        ..HudState::default()
    };

    let mut hud = hud();
    hud.sync(&state(true));
    assert_eq!(
        text_of(&hud.monitors[0], "movepoints"),
        "17",
        "в бою — число"
    );
    assert_eq!(text_of(&hud.monitors[0], "maxmovepoints"), "50");

    hud.sync(&state(false));
    assert_eq!(
        text_of(&hud.monitors[0], "movepoints"),
        "--",
        "байты по 0x686014 = 2d 2d 00"
    );
    assert_eq!(
        text_of(&hud.monitors[0], "maxmovepoints"),
        "--",
        "маскируются ОБА: биты 0x10 и 0x80, и `sub_467AF0` пачкает ровно эту пару (0x90)"
    );

    // ...и обратно, чтобы не выжил мутант «маску поставили один раз навсегда».
    hud.sync(&state(true));
    assert_eq!(text_of(&hud.monitors[0], "movepoints"), "17");
    assert_eq!(text_of(&hud.monitors[0], "maxmovepoints"), "50");
}

/// ⛔ Сторож: ветки `health` (`test byte [edi],1`) и `maxhealth` (`test byte [edi],0x40`) в
/// `sub_4682A0` режим боя НЕ проверяют вовсе — здоровье остаётся числом в ОБОИХ режимах.
///
/// Тест существует ровно затем, чтобы следующая правка не «причесала» HP заодно с ОД.
#[test]
fn the_health_pair_stays_numeric_in_both_modes() {
    let row = MonitorRow {
        body: 0,
        health: 42,
        max_health: 60,
        movepoints: 17,
        max_movepoints: 50,
        selected: false,
        sys_name: String::new(),
        portrait: PortraitState::Normal,
        in_vehicle: false,
        levelup: false,
        in_panic: false,
        in_movement: false,
    };
    let mut hud = hud();
    for in_combat in [true, false] {
        hud.sync(&HudState {
            monitors: vec![row.clone()],
            in_combat,
            ..HudState::default()
        });
        assert_eq!(
            text_of(&hud.monitors[0], "health"),
            "42",
            "in_combat = {in_combat}"
        );
        assert_eq!(
            text_of(&hud.monitors[0], "maxhealth"),
            "60",
            "in_combat = {in_combat}"
        );
    }
}

/// ≙ блок `move` в `sub_46D580`: экран героя маскирует только ТЕКУЩИЕ очки, максимум
/// остаётся, и оба числа идут через `%0.3d` — три цифры с ведущими нулями.
///
/// ⚠️ Расхождение с монитором (там маскируются оба) — настоящее и воспроизводится как есть.
#[test]
fn the_hero_screen_masks_only_the_current_movepoints_and_pads_to_three_digits() {
    assert_eq!(hero_move_text(17, 50, false), "---/050");
    assert_eq!(hero_move_text(17, 50, true), "017/050");
    // Сторож против `%d` вместо `%0.3d`: трёхзначное число не должно обрасти нулями...
    assert_eq!(hero_move_text(120, 999, true), "120/999");
    // ...а четырёхзначное — обрезаться.
    assert_eq!(hero_move_text(0, 1234, true), "000/1234");
    // Флаг `0` при заданной точности игнорируется, минус в три цифры не входит.
    assert_eq!(hero_move_text(-5, 50, true), "-005/050");
}

/// F5 ≙ `GameFormDetail::QuickSlotSelector` (`sub_572D00`): ONE flag drives widget `13`'s
/// pressed picture and the two arrows' enable, and it is not "is the body armed".
///
/// Both sides are asserted, because the mutant that survives a one-sided test is the constant.
#[test]
fn the_quick_slot_flag_drives_button_13_and_both_arrows() {
    let armed_body = |fast_access: bool| SelectedBody {
        wounds: [0, 0, 0, 0],
        effects: 0,
        running: false,
        crouching: false,
        can_run: true,
        can_crouch: true,
        sticky_use: false,
        sticky_hack: false,
        fast_access,
        // Armed on BOTH sides on purpose: if the arrows still followed the weapon, the two
        // halves of this test could not disagree at all.
        weapon_icon: Some("weapons/maca".to_owned()),
        ammo_text: "9x19".to_owned(),
        shot_costs: [Some(10), Some(5), None],
        active_is_weapon: true,
        fire_mode: 0,
        current_mp: 40,
        can_reload: false,
    };
    let arrows_enabled = |hud: &Hud| {
        (
            hud.screen.widget("up_arrow").expect("up_arrow").enabled,
            hud.screen.widget("down_arrow").expect("down_arrow").enabled,
        )
    };

    let mut hud = hud();
    hud.sync(&HudState {
        selected: Some(armed_body(false)),
        ..HudState::default()
    });
    assert_eq!(
        state_of(&hud, "backpack"),
        0,
        "the flag is down: not pressed"
    );
    assert_eq!(arrows_enabled(&hud), (false, false));
    assert_eq!(state_of(&hud, "up_arrow"), 2, "disabled -> grey");
    assert_eq!(state_of(&hud, "down_arrow"), 2);

    hud.sync(&HudState {
        selected: Some(armed_body(true)),
        ..HudState::default()
    });
    assert_eq!(state_of(&hud, "backpack"), 1, "the flag is up: pressed");
    assert_eq!(arrows_enabled(&hud), (true, true));
    assert_eq!(state_of(&hud, "up_arrow"), 0);
    assert_eq!(state_of(&hud, "down_arrow"), 0);
}

/// 2026-08-14 ≙ `WeaponSelector`'s class branch: the three fire-mode buttons belong to the
/// WEAPON arm (`sub_56F860`) alone, so an active item that is not a weapon leaves them grey
/// **even though it has an icon of its own**.
///
/// The prices are left `Some` on the non-weapon side on purpose: that is the mutant this test
/// exists for. A gate written as `weapon_icon.is_some() && shot_costs[i].is_some()` — which is
/// what this file had until 2026-08-14 — lights all three here.
#[test]
fn the_fire_mode_buttons_follow_the_active_items_class_not_its_icon() {
    let body = |active_is_weapon: bool| SelectedBody {
        wounds: [0, 0, 0, 0],
        effects: 0,
        running: false,
        crouching: false,
        can_run: true,
        can_crouch: true,
        sticky_use: false,
        sticky_hack: false,
        fast_access: true,
        // An icon on BOTH sides: a grenade under the quick-access cursor really is drawn.
        weapon_icon: Some("things/granate".to_owned()),
        ammo_text: String::new(),
        shot_costs: [Some(10), Some(5), Some(7)],
        active_is_weapon,
        fire_mode: 0,
        current_mp: 40,
        can_reload: false,
    };
    let enabled = |hud: &Hud, name: &str| hud.screen.widget(name).expect(name).enabled;

    let mut hud = hud();
    hud.sync(&HudState {
        selected: Some(body(true)),
        ..HudState::default()
    });
    for name in ["aimshot", "snapshot", "autoshot"] {
        assert!(enabled(&hud, name), "a weapon prices and enables {name}");
    }

    hud.sync(&HudState {
        selected: Some(body(false)),
        ..HudState::default()
    });
    for name in ["aimshot", "snapshot", "autoshot"] {
        assert!(
            !enabled(&hud, name),
            "{name} must be grey while the active item is not a weapon"
        );
    }
    assert_eq!(state_of(&hud, "aimshot"), 2, "disabled -> grey");
    assert!(
        hud.screen.widget("weapon_icon").expect("icon").visible,
        "...and the item is still SHOWN -- the icon is not what the buttons follow"
    );
}

/// F5: widget `13` is the fast-access toggle, and nothing on the panel opens the inventory.
#[test]
fn button_13_is_the_fast_access_toggle_and_no_button_opens_the_inventory() {
    assert_eq!(button_action(13), Some(HudAction::ToggleFastAccess));
    for button in 0..BUTTONS.len() {
        let action = button_action(button);
        assert!(action.is_some(), "every shipped button resolves ({button})");
    }
    assert_eq!(button_action(BUTTONS.len()), None);
}

#[test]
fn no_selection_is_the_reset_path_and_greys_everything() {
    let mut hud = hud();
    hud.set_toggle(0, true);
    hud.sync(&HudState::default());
    assert_eq!(state_of(&hud, "run"), 2, "disabled -> grey");
    assert_eq!(state_of(&hud, "head"), 0, "hidden");
    assert_eq!(text_of(&hud.screen, "ammo_desc"), "");
    assert!(!hud.screen.widget("weapon_icon").expect("icon").visible);
    assert_eq!(hud.live_monitors, 0);
}

#[test]
fn a_click_on_the_hud_is_reported_and_a_click_on_the_world_is_not() {
    let mut hud = hud();
    hud.sync(&HudState {
        monitors: vec![MonitorRow {
            sys_name: "Anna".into(),
            ..MonitorRow::default()
        }],
        messages: vec!["x".to_owned()],
        ..HudState::default()
    });
    // At 640x480 nothing moves. `run_hot` covers 43,319..70,348 and lies over `run`.
    assert_eq!(
        hud.hit_test(50, 330),
        Some(HudHit::Widget("run_hot".to_owned()))
    );
    // The monitor is a panel of its own, on top of everything.
    assert_eq!(hud.hit_test(30, 25), Some(HudHit::Monitor(0)));
    // The middle of the map is not the interface.
    assert_eq!(hud.hit_test(400, 100), None);
    // `metal` is a `widget` row, born disabled: the click still lands ON the interface (the
    // frame is opaque) but the widget may not act on it.
    assert_eq!(
        hud.hit_test(200, 470),
        Some(HudHit::Widget("metal".to_owned()))
    );
    assert!(!hud.accepts_input("metal"));
    // ...and with nothing selected the action buttons are off too, so a stray click on one
    // does nothing at all.
    assert!(!hud.accepts_input("run_hot"));
    assert_eq!(hud.act("run_hot", WidgetEvent::Press), None);
}

#[test]
fn the_panels_follow_their_own_anchors_when_the_window_grows() {
    let hud = hud();
    // `PersonMonitor.txt` is `left_top` throughout: the stack never moves.
    assert_eq!(
        Hud::panel_offset(Hud::panel_link(&hud.monitors[0]), 1280, 720),
        (0, 0)
    );
    // ...and the second monitor sits one panel height plus two pixels below the first.
    assert_eq!(hud.monitor_offset(1), (0, 58));
    // `MessageWindow.txt` is `right_bottom`.
    assert_eq!(
        Hud::panel_offset(Hud::panel_link(&hud.message_window), 1280, 720),
        (640, 240)
    );
}

#[test]
fn portrait_path_matches_the_three_shipped_suffixes() {
    assert_eq!(
        portrait_path("Anna", PortraitState::Normal),
        "pictures/interface/portraits/Anna.tga"
    );
    assert_eq!(
        portrait_path("Anna", PortraitState::Gray),
        "pictures/interface/portraits/Anna_gray.tga"
    );
    assert_eq!(
        portrait_path("Anna", PortraitState::Dead),
        "pictures/interface/portraits/Anna_dead.tga"
    );
    assert_eq!(portrait_path("", PortraitState::Normal), "");
    // Codes must stay the same as the original's.
    assert_eq!(PortraitState::Gray as i32, 0);
    assert_eq!(PortraitState::Normal as i32, 1);
    assert_eq!(PortraitState::Dead as i32, 2);
}

#[test]
fn a_monitor_takes_the_portrait_of_the_body_it_shows() {
    let mut hud = hud();
    let row = MonitorRow {
        body: 0,
        health: 50,
        max_health: 50,
        movepoints: 10,
        max_movepoints: 10,
        selected: false,
        sys_name: "Anna".into(),
        portrait: PortraitState::Normal,
        in_vehicle: false,
        levelup: false,
        in_panic: false,
        in_movement: false,
    };
    hud.set_monitor(0, Some(&row), true, 0.0);
    let icon = hud.monitors[0].widget("icon").expect("icon");
    match &icon.body {
        Body::Static(art) => {
            assert_eq!(art.images, vec!["pictures/interface/portraits/Anna.tga"]);
            assert_eq!(art.state, 0);
        }
        other => panic!("expected Body::Static, got {other:?}"),
    }

    // With Dead state the path changes.
    let row_dead = MonitorRow {
        portrait: PortraitState::Dead,
        ..row
    };
    hud.set_monitor(0, Some(&row_dead), true, 0.0);
    let icon = hud.monitors[0].widget("icon").expect("icon");
    match &icon.body {
        Body::Static(art) => {
            assert_eq!(
                art.images,
                vec!["pictures/interface/portraits/Anna_dead.tga"]
            );
            assert_eq!(art.state, 0);
        }
        other => panic!("expected Body::Static, got {other:?}"),
    }
}

/// A monitor with no portrait must lose the PICTURE and keep the WIDGET.
///
/// The first version of this hid the widget, and the shipped-geometry test caught it:
/// `icon`'s `16,11,50,45` is most of a `0,0,108,56` panel and `Screen::hit_test` skips an
/// invisible widget, so a portrait-less monitor could not be clicked at all. The original never
/// touches `icon`'s visibility either.
#[test]
fn a_monitor_without_a_sys_name_clears_its_portrait_but_keeps_the_widget() {
    let mut hud = hud();
    let row = MonitorRow {
        body: 0,
        health: 50,
        max_health: 50,
        movepoints: 10,
        max_movepoints: 10,
        selected: false,
        sys_name: String::new(),
        portrait: PortraitState::Normal,
        in_vehicle: false,
        levelup: false,
        in_panic: false,
        in_movement: false,
    };
    hud.set_monitor(0, Some(&row), true, 0.0);
    let icon = hud.monitors[0].widget("icon").expect("icon");
    assert!(icon.visible, "an empty sys_name must NOT hide the icon");
    match &icon.body {
        Body::Static(art) => assert!(art.images.is_empty(), "{:?}", art.images),
        other => panic!("expected Body::Static, got {other:?}"),
    }
    // ...and it still answers a click, which is the whole reason the widget stays.
    assert!(hud.monitors[0].hit_test(30, 25).is_some());

    // Going from a portrait BACK to none clears it, rather than leaving the last one up.
    let row_ok = MonitorRow {
        sys_name: "Anna".into(),
        ..row.clone()
    };
    hud.set_monitor(0, Some(&row_ok), true, 0.0);
    match &hud.monitors[0].widget("icon").expect("icon").body {
        Body::Static(art) => {
            assert_eq!(art.images, vec!["pictures/interface/portraits/Anna.tga"]);
        }
        other => panic!("expected Body::Static, got {other:?}"),
    }
    hud.set_monitor(0, Some(&row), true, 0.0);
    match &hud.monitors[0].widget("icon").expect("icon").body {
        Body::Static(art) => assert!(art.images.is_empty(), "{:?}", art.images),
        other => panic!("expected Body::Static, got {other:?}"),
    }
}
