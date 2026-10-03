use super::*;
use crate::core::config::testing::ScratchConfigDir;
use crate::core::config::Setting;
use std::path::PathBuf;

/// The shipped-data harness the neighbouring `shell::scenes` tests use: skip cleanly when the
/// proprietary tree is not mounted, but do NOT let a present-but-broken tree pass silently.
fn open_mode(mode: OptionsMode, config: &SystemConfig) -> Option<OptionsScreenView> {
    let base = crate::test_support::paths::game_dir();
    if !base.exists() {
        eprintln!("skip: {} is not mounted", base.display());
        return None;
    }
    Some(
        OptionsScreenView::open(&Assets::new(base), mode, config)
            .expect("the shipped OptionsScreen.txt must build a dialog"),
    )
}

fn button(view: &OptionsScreenView, name: &str) -> Rect {
    view.buttons
        .iter()
        .find(|button| button.name == name)
        .unwrap_or_else(|| panic!("no `{name}` button"))
        .hotspot
        .rect
}

fn control(view: &OptionsScreenView, rec: usize) -> Rect {
    view.controls
        .iter()
        .find(|control| control.rec == rec)
        .unwrap_or_else(|| panic!("no control for record {rec}"))
        .rect
}

/// Press and release in the same spot — one whole click.
fn click(
    view: &mut OptionsScreenView,
    x: i32,
    y: i32,
    config: &mut SystemConfig,
) -> OptionsOutcome {
    view.on_mouse_move(x, y, false, &*config);
    view.on_mouse_down(x, y, config);
    view.on_mouse_up(x, y, config)
}

fn centre(rect: Rect) -> (i32, i32) {
    ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2)
}

// -- 1. The layout ---------------------------------------------------------------------------

/// Ten buttons and exactly 25 controls, whose records are `0..25` with no gap and no repeat.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shipped_tables_build_ten_buttons_and_all_twenty_five_controls() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let mut names: Vec<&str> = view.buttons.iter().map(|button| button.name).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["audio", "back", "camera", "cancel", "exit", "load", "ok", "save", "system", "video",]
    );
    assert_eq!(view.buttons.len(), 10);

    assert_eq!(view.controls.len(), 25);
    let mut recs: Vec<usize> = view.controls.iter().map(|control| control.rec).collect();
    recs.sort_unstable();
    assert_eq!(recs, (0..25).collect::<Vec<usize>>());

    // ⚠️ The two rows that are the easiest to swap: `System/path` is record 3 and
    // `System/hexgrid` is record 4, not the other way round.
    assert_eq!(SETTINGS[3].widget, "path");
    assert_eq!(SETTINGS[4].widget, "hexgrid");
    assert_ne!(control(&view, 3), control(&view, 4));
    // `path` sits BELOW `hexgrid` on the shipped page (139 vs 91), which is what pins the pair.
    assert_eq!(control(&view, 4).t, 91 + view.offset.1);
    assert_eq!(control(&view, 3).t, 139 + view.offset.1);
}

// -- 2. Geometry, in exact numbers ------------------------------------------------------------

/// W2: звуки кнопок диалога опций. Шипнутый `OptionsScreen.txt` несёт ТОЛЬКО колонку
/// `button_sound_pushed` — наведение и отпускание молчат (слоты selected/normal пусты, у
/// оригинала это NULL-слоты), нажатие играет именованный блок. Это данные, а не умолчание
/// кода: маппинг веток A/B/C — в `shell::scenes` (разведка R2a).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn widget_sounds_of_the_dialog_follow_the_pushed_column() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let mut view = view;
    let mut config = config;

    // `cancel`: hover — тишина, нажатие — блок, отпускание — тишина.
    let (x, y) = centre(button(&view, "cancel"));
    view.on_mouse_move(x, y, false, &config);
    assert!(
        view.widget_sounds.played_log().is_empty(),
        "hover без колонки selected — тишина"
    );
    view.on_mouse_down(x, y, &mut config);
    assert_eq!(view.widget_sounds.played_log(), ["options_button_cancel"]);
    view.on_mouse_up(x, y, &mut config);
    assert_eq!(
        view.widget_sounds.played_log(),
        ["options_button_cancel"],
        "release без колонки normal — тишина"
    );

    // Вкладка `audio` — свой блок `options_top_button` на нажатии.
    let (x, y) = centre(button(&view, "audio"));
    view.on_mouse_move(x, y, false, &config);
    view.on_mouse_down(x, y, &mut config);
    assert_eq!(
        view.widget_sounds.played_log(),
        ["options_button_cancel", "options_top_button"]
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_dialog_is_centred_and_its_ok_button_lands_where_the_table_plus_the_offset_says() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    // (800 - 471) / 2 = 164, (600 - 420) / 2 = 90 -- computed, not hard-coded, in `open`.
    assert_eq!(view.offset, (164, 90));
    assert_eq!(button(&view, "ok"), Rect::new(282, 468, 373, 506));
    assert_eq!(button(&view, "ok").l, 118 + 164);
    assert_eq!(button(&view, "ok").r, 209 + 164);
    // The gamma slider, the one every numeric test below drags.
    assert_eq!(control(&view, 7), Rect::new(436, 421, 566, 435));
    assert_eq!(control(&view, 7).w(), 130);
}

// -- 3. Visibility per mode, both sides -------------------------------------------------------

/// `ok` and `back` are the SAME rectangle; the mode decides which one the click reaches.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shared_rectangle_belongs_to_ok_in_mode_zero_and_to_back_in_mode_one() {
    // This test presses `ok`, and `ok` writes a file -- see [`ScratchConfigDir`].
    let _scratch = ScratchConfigDir::new("shared-rect");
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    assert_eq!(button(&view, "ok"), button(&view, "back"));
    assert_eq!(button(&view, "cancel"), button(&view, "exit"));

    // Mode 0: the click is `ok` -- it applies and closes.
    let mut config = SystemConfig::default();
    let mut view = open_mode(OptionsMode::Options, &config).expect("mounted above");
    let (x, y) = centre(button(&view, "ok"));
    view.on_mouse_down(x, y, &mut config);
    view.set_value(0, 0.0, &config); // stage something so `ok` has work to do
    assert_eq!(
        view.on_mouse_up(x, y, &mut config),
        OptionsOutcome::Close,
        "in mode 0 the lower-left button is `ok`"
    );
    assert_eq!(config.get_str("game.marks_on_walls"), Some("0"));

    // Mode 1 ON THE TIP PAGE: the very same pixel is `back` -- it closes WITHOUT applying.
    let mut config = SystemConfig::default();
    let mut view = open_mode(OptionsMode::InGame, &config).expect("mounted above");
    assert_eq!(view.active, Panel::Tip, "mode 1 opens on the tip page");
    view.set_value(0, 0.0, &config);
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
    assert_eq!(
        config.get_str("game.marks_on_walls"),
        None,
        "`back` is controller->slot1() alone -- it never runs Apply"
    );

    // And the save/load strips are dead in mode 0, live in mode 1.
    assert!(!button_visible(OptionsMode::Options, Panel::Video, "save"));
    assert!(!button_visible(OptionsMode::Options, Panel::Video, "load"));
    assert!(button_visible(OptionsMode::InGame, Panel::Tip, "save"));
    assert!(button_visible(OptionsMode::InGame, Panel::Tip, "load"));
    // Mode 2 hides the tabs and keeps ok/cancel.
    assert!(!button_visible(
        OptionsMode::LoadOnly,
        Panel::SaveLoad,
        "video"
    ));
    assert!(button_visible(OptionsMode::LoadOnly, Panel::SaveLoad, "ok"));
    assert!(button_visible(OptionsMode::Options, Panel::Video, "video"));
}

/// Mode 1's own button set ON THE TIP PAGE, by CLICKING rather than by asking
/// [`button_visible`]: `back` and `exit` answer, `save`/`load` open the save-slot panel
/// and the
/// `ok`/`cancel` pair that shares their rectangles cannot be reached while the tip page is up.
///
/// ⚠️ "while the tip page is up" is the whole point — see
/// [`the_ingame_bottom_pair_follows_the_panel`]. This test used to claim the pair was
/// unreachable in mode 1 *at all*, and that claim is what made a settings change made in the
/// in-game menu impossible to apply.
///
/// [`the_ingame_bottom_pair_follows_the_panel`]: tests::the_ingame_bottom_pair_follows_the_panel
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn in_the_ingame_mode_the_four_level_buttons_are_live_and_ok_cancel_are_not() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::InGame, &config) else {
        return;
    };
    // `back` -- the dialog is finished, and nothing was applied.
    let (x, y) = centre(button(&view, "back"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);

    // `exit` -- the host is asked to put the question up. NOT `Close`: answering `Close` here
    // would silently turn "leave the game" into "go back to the level".
    let mut view = open_mode(OptionsMode::InGame, &config).expect("mounted above");
    let (x, y) = centre(button(&view, "exit"));
    assert_eq!(
        click(&mut view, x, y, &mut config),
        OptionsOutcome::ConfirmExit
    );
    assert_ne!(
        click(&mut view, x, y, &mut config),
        OptionsOutcome::Close,
        "`exit` must never close the dialog on its own"
    );

    // `save` and `load` are on screen (mode 1 shows them) and each OPENS the save-slot
    // panel in its own strategy (KDR-147 P9 волна 3 ≙ `setStrategy(1)`/`(2)`); the
    // host re-reads the slot rows on the returned `SaveLoadOpened`. `ok` with nothing
    // selected refuses on the panel (≙ `sub_47E850`'s «пустое имя → отказ»).
    for (name, strategy) in [
        ("save", SaveLoadStrategy::Save),
        ("load", SaveLoadStrategy::Load),
    ] {
        let mut view = open_mode(OptionsMode::InGame, &config).expect("mounted above");
        assert!(button_visible(OptionsMode::InGame, view.active, name));
        let (x, y) = centre(button(&view, name));
        assert_eq!(
            click(&mut view, x, y, &mut config),
            OptionsOutcome::SaveLoadOpened,
            "{name}"
        );
        assert_eq!(
            view.active,
            Panel::SaveLoad,
            "{name}: панель сейвов открыта"
        );
        assert_eq!(view.save_load.strategy, strategy, "{name}");
        let (x, y) = centre(button(&view, "ok"));
        assert_eq!(
            click(&mut view, x, y, &mut config),
            OptionsOutcome::Redraw,
            "{name}: `ok` без выбора — отказ на панели, не смена сцены"
        );
        assert_eq!(view.saveload_error(), Some("Слот не выбран."), "{name}");
    }

    // The other side: while the TIP page is up, `ok` and `cancel` share their rectangles with
    // `back`/`exit` and lose -- clicking `cancel`'s rectangle hit `exit` above, and staging a
    // record then clicking `ok`'s rectangle applies NOTHING.
    assert_eq!(view.active, Panel::Tip);
    view.set_value(0, 0.0, &config);
    let mut config = SystemConfig::default();
    let (x, y) = centre(button(&view, "ok"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
    assert_eq!(
        config.get_str("game.marks_on_walls"),
        None,
        "that rectangle is `back` on the tip page, and `back` never runs Apply"
    );
    assert!(!button_visible(OptionsMode::InGame, Panel::Tip, "ok"));
    assert!(!button_visible(OptionsMode::InGame, Panel::Tip, "cancel"));
}

/// ⛔ **THE GATE OF THIS FIX.** Measured on the running original: in the in-game menu the bottom
/// pair follows the PANEL. On the tip page it is `НАЗАД`/`ВЫХОД`; click any of the four tabs and
/// the very same two rectangles become `ОК`/`ОТМЕНА`, and `ОК` there really does write the
/// settings.
///
/// Before this, the port kept `back`/`exit` for the whole of mode 1, so a hidden-movement
/// checkbox changed mid-level could not be applied by any click that existed — which is exactly
/// what a live run found. The click path is exercised end to end (tab, checkbox, `ok`) rather
/// than asking [`button_visible`], because the defect was in what the CLICK reached.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_ingame_bottom_pair_follows_the_panel() {
    // `ok` writes a file -- see [`ScratchConfigDir`].
    let _scratch = ScratchConfigDir::new("ingame-pair");
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::InGame, &config) else {
        return;
    };

    // The tip page: the level pair, not the settings pair.
    assert!(button_visible(OptionsMode::InGame, Panel::Tip, "back"));
    assert!(!button_visible(OptionsMode::InGame, Panel::Tip, "ok"));

    // Click the `camera` tab -- the pair swaps over, on every one of the four tabs.
    let (tab_x, tab_y) = centre(button(&view, "camera"));
    click(&mut view, tab_x, tab_y, &mut config);
    assert_eq!(view.active, Panel::Camera);
    for panel in [Panel::Video, Panel::Audio, Panel::System, Panel::Camera] {
        assert!(
            button_visible(OptionsMode::InGame, panel, "ok"),
            "{panel:?}: a settings tab shows ok/cancel"
        );
        assert!(
            !button_visible(OptionsMode::InGame, panel, "back"),
            "{panel:?}: ...and hides back/exit"
        );
    }

    // Uncheck "show the enemy's moves" (rec 15) and press `ok` -- the key must reach the config.
    const ENEMY_MOVE_REC: usize = 15;
    let (check_x, check_y) = centre(control(&view, ENEMY_MOVE_REC));
    click(&mut view, check_x, check_y, &mut config);
    assert_eq!(view.values[ENEMY_MOVE_REC], 0.0, "the box is now unchecked");

    let (ok_x, ok_y) = centre(button(&view, "ok"));
    assert_eq!(
        click(&mut view, ok_x, ok_y, &mut config),
        OptionsOutcome::Redraw,
        "mode 1's `ok` applies and drops back to the tip page -- it does not close"
    );
    assert_eq!(
        config.get_str("game.hidden_movement.enemy_related.move"),
        Some("0"),
        "⛔ THE DEFECT: `ok` on a tab of the in-game menu must reach the settings"
    );
    // ...and having applied, mode 1 is back on the tip page, so the pair swaps back.
    assert_eq!(view.active, Panel::Tip);
    assert!(button_visible(OptionsMode::InGame, view.active, "back"));
}

/// Mode 1 opens on `TipOfTheDay`, and that panel is a real sheet carrying a real shipped hint —
/// the DRAWING of it is `crate::level::scene`'s, but the content is decided here.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_ingame_mode_opens_on_a_tip_panel_carrying_the_first_shipped_hint() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::InGame, &config) else {
        return;
    };
    assert_eq!(view.active, Panel::Tip);
    let tip = view.tip.as_ref().expect("TipOfTheDay.txt must load");
    let crate::logic::interface::Body::Text(style) =
        &tip.widget("tip").expect("the `tip` widget").body
    else {
        panic!("`tip` must be a text widget");
    };
    assert_eq!(style.font, "mila_s");
    assert_eq!(style.color, 65280);
    // ⚠️ [ВЫВОД ПОРТА] the FIRST tip -- see `TIP_INDEX`.
    assert_eq!(TIP_INDEX, 0);
    assert!(style.text.starts_with("Если ваш персонаж"));
    assert_ne!(
        style.text, "tip of the day",
        "the authored placeholder must have been overwritten"
    );
    // The tip box is `65,78,407,366`, which is NOT the page sheet `55,78,417,366`.
    assert_eq!(tip.sheet.bounds(), (55, 78, 417, 366));
    // ...and every face the panel names is offered to a host that preloads.
    assert!(view.assets().fonts.contains("mila_s"));
}

/// A click on `save`'s rectangle in mode 0 must reach nothing at all — it is hidden.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_hidden_button_is_not_clickable() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let (x, y) = centre(button(&view, "save"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Idle);
}

// -- 4. A checkbox ----------------------------------------------------------------------------

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn clicking_a_checkbox_flips_the_drawn_state_but_reaches_the_registry_only_on_ok() {
    let _scratch = ScratchConfigDir::new("checkbox");
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    // `marks` (rec 0) starts ON: sub_4908A0 registers game.marks_on_walls as 1.
    assert_eq!(view.values[0], 1.0);
    let (x, y) = centre(control(&view, 0));
    assert_eq!(
        view.on_mouse_down(x, y, &mut config),
        OptionsOutcome::Redraw
    );
    assert_eq!(view.values[0], 0.0, "the drawn state flipped");
    assert!(view.wrapper.is_dirty(0));
    // ⛔ Record 0 is NOT one of the five immediate ones, so the config must not know yet.
    assert_eq!(config.get_str("game.marks_on_walls"), None);

    // Releasing must not flip it back.
    view.on_mouse_up(x, y, &mut config);
    assert_eq!(view.values[0], 0.0);
    assert_eq!(config.get_str("game.marks_on_walls"), None);

    // `ok` is what writes it.
    let (ok_x, ok_y) = centre(button(&view, "ok"));
    assert_eq!(
        click(&mut view, ok_x, ok_y, &mut config),
        OptionsOutcome::Close
    );
    assert_eq!(config.get_str("game.marks_on_walls"), Some("0"));
}

// -- 5. Dragging stages; only ok and cancel reach the registry ---------------------------------

/// ⛔ **No setter writes the settings registry — not even one of the five ⚡ records.** Their
/// callee lists (`logic::options`'s module doc) hold a registry READER plus an engine call and
/// no `sub_48FC80`/`sub_48FFC0` at all: "immediate" is about the ENGINE (`sub_4ACDA0` and
/// friends), which this port has no counterpart for. So a drag changes nothing outside the
/// screen, and `ok` is what commits.
///
/// The remaining asymmetry between the five and the other twenty is the BACKUP, and it is
/// observable through `cancel`: gamma's setter takes one, `voices`' does not.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_drag_only_stages_and_only_the_immediate_records_take_a_backup() {
    let _scratch = ScratchConfigDir::new("drag-stages");
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    // gamma, rec 7, one of the five ⚡ records.
    let rect = control(&view, 7);
    view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
    view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
    assert_eq!(view.values[7], 1.0, "the widget moved");
    assert_eq!(
        config.get_str("system.video.gamma"),
        None,
        "sub_480740 reads the registry for its backup and pokes sub_4ACDA0 -- it never writes"
    );
    assert_eq!(config.float("system.video.gamma"), 0.8, "still the default");

    // voices, rec 8, on the Audio page -- not one of the five.
    view.active = Panel::Audio;
    let rect = control(&view, 8);
    view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
    view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
    // 129/130 = 0.99230766, snapped by the volume step 0.01 down to 0.98999995 -- a volume
    // slider cannot reach 1.0 from its last pixel, unlike gamma's coarser 0.025 grid.
    assert_eq!(view.values[8], 0.98999995, "the widget moved");
    assert_ne!(view.values[8], 1.0);
    assert_eq!(config.get_str("game.sound.voicesvol"), None);

    // `ok` is the one thing that commits either of them.
    let (x, y) = centre(button(&view, "ok"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
    assert_eq!(config.float("system.video.gamma"), 3.0);
    assert_eq!(config.int("game.sound.voicesvol"), 98);

    // ...and the other side, on a fresh screen: `cancel` after the same two drags writes gamma
    // BACK (its setter left a backup) and leaves `voices` untouched (it left none).
    let mut config = SystemConfig::default();
    let mut view = open_mode(OptionsMode::Options, &config).expect("mounted above");
    let rect = control(&view, 7);
    view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
    view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
    view.active = Panel::Audio;
    let rect = control(&view, 8);
    view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
    view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
    let (x, y) = centre(button(&view, "cancel"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
    assert_eq!(
        config.get_str("system.video.gamma"),
        Some("0.8000001"),
        "Revert fed rec 7's backup through the applier, which DOES write"
    );
    assert_eq!(
        config.get_str("game.sound.voicesvol"),
        None,
        "rec 8 never set dirtyOld, so Revert had nothing to undo for it"
    );
}

// -- 6. Pixel -> value, in exact numbers ------------------------------------------------------

/// ⚠️ The formula under test is the port's invention (see [`OptionsScreenView::pixel_to_value`]);
/// these numbers pin what it computes, not what the original was measured to compute.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_pixel_to_value_map_hits_both_ends_and_quantizes_in_between() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let index = view
        .controls
        .iter()
        .position(|control| control.rec == 7)
        .expect("gamma");
    let rect = control(&view, 7);
    assert_eq!((rect.l, rect.r), (436, 566));

    // Left edge: 0/130 -> 0.0, and gamma's applier turns that into 0.0.
    assert_eq!(view.pixel_to_value(index, rect.l), 0.0);
    // Right edge (the last pixel INSIDE the rectangle): 129/130 = 0.99230766, which the 0.025
    // step rounds UP to exactly 1.0.
    assert_eq!(view.pixel_to_value(index, rect.r - 1), 1.0);
    assert_ne!(view.pixel_to_value(index, rect.r - 1), 0.99230766);
    // A pixel off the grid: 64/130 = 0.4923077 snaps to 0.5 -- the quantizer is doing work.
    assert_eq!(view.pixel_to_value(index, rect.l + 64), 0.5);
    assert_ne!(view.pixel_to_value(index, rect.l + 64), 0.4923077);
    assert_eq!(view.pixel_to_value(index, rect.l + 65), 0.5);
    // Outside the rectangle the clamp holds both ends.
    assert_eq!(view.pixel_to_value(index, rect.l - 50), 0.0);
    assert_eq!(view.pixel_to_value(index, rect.r + 50), 1.0);

    // ...and 0.5 on the gamma slider is what the applier would turn into 1.5 (`0x409FC0`:
    // p * 3.0). The applier does not RUN yet -- only `ok`/`cancel` run it -- so this asks the
    // conversion directly rather than looking in the registry.
    view.on_mouse_down(rect.l + 64, rect.t + 1, &mut config);
    assert_eq!(options::to_config(7, view.values[7]), Setting::Float(1.5));
    assert_eq!(config.get_str("system.video.gamma"), None);
    // The pixel one to the right of the rectangle is not a hit at all.
    assert!(view.hit_control(rect.r, rect.t + 1).is_none());
}

// -- 6b. The fill width, in exact pixels ------------------------------------------------------

/// ⛔ **`trunc`, never `round`.** The disassembler reads the knob's pixel count as
/// `0x4BDA1E mulss xmm0,[edi+0x40]; cvttss2si` — a truncation toward zero — and this is the only
/// place in the whole dialog where that instruction is reproduced at all. Both drawing paths are
/// pinned, because the two hosts compute the same number in two different ways.
///
/// The value is chosen so the two rules DISAGREE: pixel 10 of the 130-px track quantizes to
/// `0.075` on gamma's `0.025` grid, and `130 * 0.075 = 9.75` — nine columns truncated, ten
/// rounded. A value that happened to land on a whole pixel would let a rounding version pass.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_slider_fill_truncates_the_column_count_it_never_rounds_it() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let rect = control(&view, 7);
    assert_eq!(rect.w(), 130, "every slider's region is 130 px wide");
    view.on_mouse_down(rect.l + 10, rect.t + 1, &mut config);
    view.on_mouse_up(rect.l + 10, rect.t + 1, &mut config);
    assert_eq!(view.values[7], 0.075);
    assert_eq!(rect.w() as f32 * view.values[7], 9.75, "the awkward number");

    // 1. The raster path (`draw_control` -> `blit_clipped`), counted in painted columns.
    //
    // ⚠️ The measurement runs against an OPAQUE stand-in for `progress.tga`, not the shipped
    // art: the real bar's left end is rounded, so two of its first nine columns are fully
    // transparent and counting painted pixels there would measure the PICTURE rather than the
    // clip rule. The geometry under test -- how many columns `draw_control` offers the blit --
    // is the same either way.
    let index = view
        .controls
        .iter()
        .position(|control| control.rec == 7)
        .expect("gamma");
    let mut bar = Canvas::new(131, 15);
    bar.px.fill(0xFFFF_FFFF);
    view.controls[index].art = ControlArt::Slider { bar: Some(bar) };
    let mut canvas = Canvas::new(SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32);
    view.draw_control(&mut canvas, &view.controls[index]);
    let painted = (0..rect.w())
        .filter(|dx| (rect.t..rect.b).any(|y| canvas.get((rect.l + dx) as u32, y as u32) != 0))
        .count() as i32;
    assert_eq!(
        painted, 9,
        "trunc(130 * 0.075) = 9 columns; rounding would have painted 10"
    );
    assert_ne!(painted, 10);

    // 2. The quad path (`render_ui`), whose fill is a narrowed CLIP rectangle rather than a
    // column loop -- so the same number has to be measured on the emitted quad.
    let assets = Assets::new(crate::test_support::paths::game_dir());
    let mut resources = crate::level::ui::UiResources::default();
    for logical in view.assets().pictures {
        if let Ok(image) = assets.texture_rgba(&logical) {
            resources.insert_picture(&logical, image);
        }
    }
    let mut builder = crate::level::ui::UiBuilder::new(&resources);
    view.render_ui(&mut builder, [0, 0, SCREEN_WIDTH, SCREEN_HEIGHT]);
    let frame = builder.finish();
    let track = view.controls[index]
        .logicals
        .first()
        .expect("the bar's logical path");
    assert!(track.ends_with("progress.tga"), "{track}");
    let texture = frame
        .textures
        .iter()
        .position(|texture| &texture.key == track)
        .expect("the bar's texture must be in the frame");
    // Ten sliders share this one picture, so the gamma one is found by its own corner.
    let quad = frame
        .quads
        .iter()
        .find(|quad| quad.texture == texture && quad.dst[0] == rect.l && quad.dst[1] == rect.t)
        .expect("the gamma bar must have been emitted");
    assert_eq!(
        quad.dst[2] - quad.dst[0],
        9,
        "the clip rectangle carries the same truncated width"
    );
    assert_ne!(quad.dst[2] - quad.dst[0], 10);
}

// -- 6c. `ok` reaches the DISK ----------------------------------------------------------------

/// ⛔ `ok` is `sub_4811A0`, and its last act is `sub_48F120(1)`: the WHOLE registry goes to the
/// FILE, every registered key, with no "was this one changed" test anywhere in it
/// Every other test in this module stops at the
/// in-memory registry, so none of them can see an `ok` that never reaches the disk.
///
/// [`ScratchConfigDir`] redirects that write at a directory this test owns.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn ok_writes_the_whole_registry_to_the_settings_file() {
    let scratch = ScratchConfigDir::new("options-ok");
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let path = scratch.file();
    assert!(!path.exists(), "nothing has been written yet");

    // `marks` (rec 0) is registered as 1; click it off.
    let (x, y) = centre(control(&view, 0));
    view.on_mouse_down(x, y, &mut config);
    view.on_mouse_up(x, y, &mut config);
    assert_eq!(view.values[0], 0.0);
    assert!(
        !path.exists(),
        "staging a widget must not touch the file -- only `ok` writes"
    );

    let (ok_x, ok_y) = centre(button(&view, "ok"));
    assert_eq!(
        click(&mut view, ok_x, ok_y, &mut config),
        OptionsOutcome::Close
    );

    let text = std::fs::read_to_string(&path).expect("`ok` must have written system.cfg");
    assert!(
        text.contains("game.marks_on_walls \"0\""),
        "the edited key must be in the file:\n{text}"
    );
    // ...and it is the WHOLE registry, not just the key the player touched.
    let lines = text.split("\r\n").filter(|line| !line.is_empty()).count();
    assert_eq!(
        lines,
        crate::core::config::DEFAULTS.len(),
        "sub_48F120 walks every registered key"
    );
    let reloaded = SystemConfig::load();
    assert_eq!(reloaded.int("game.marks_on_walls"), 0);
    assert_eq!(
        reloaded.int("system.video.bpp"),
        32,
        "an untouched key was written at its registered default"
    );
}

// -- 7. cancel --------------------------------------------------------------------------------

/// `cancel` must do BOTH halves: `sub_4800C0` puts the registry back, and the four tab
/// resynchronizations put the widgets back.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cancel_restores_the_registry_and_the_drawn_slider_position() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    // The screen was entered at the registered default, 0.8 -> position 0.26666668.
    assert_eq!(config.float("system.video.gamma"), 0.8);
    assert_eq!(view.values[7], 0.26666668);

    let rect = control(&view, 7);
    view.on_mouse_down(rect.r - 1, rect.t + 1, &mut config);
    view.on_mouse_up(rect.r - 1, rect.t + 1, &mut config);
    assert_eq!(view.values[7], 1.0);
    assert_eq!(
        config.get_str("system.video.gamma"),
        None,
        "the drag staged the value and nothing more"
    );

    let (x, y) = centre(button(&view, "cancel"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Close);
    // ⛔ 0.8 * 0.33333334f is stored as the backup and 0.26666668 * 3.0f comes back as
    // 0.8000001, not 0.8 -- gamma's own (mild) version of the shipped volume bug. Pinned
    // exactly; an "almost 0.8" assert would hide it.
    assert_eq!(config.float("system.video.gamma"), 0.8000001);
    assert_ne!(config.float("system.video.gamma"), 3.0);
    // ...and the SECOND half: the drawn position followed the registry back down. It lands one
    // f32 step ABOVE where it started (0.2666667 vs 0.26666668), because the resynchronization
    // reads the drifted 0.8000001 back out -- the same round trip, seen from the widget side.
    assert_eq!(view.values[7], 0.2666667);
    assert_ne!(view.values[7], 0.26666668);
    assert_ne!(
        view.values[7], 1.0,
        "the widget did not stay where it was dragged"
    );
}

// -- 8. Tabs ----------------------------------------------------------------------------------

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn clicking_a_tab_switches_the_page_and_moves_the_pushed_artwork_with_it() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let index_of = |view: &OptionsScreenView, name: &str| {
        view.buttons
            .iter()
            .position(|button| button.name == name)
            .expect("tab button")
    };
    let (video, audio) = (index_of(&view, "video"), index_of(&view, "audio"));

    assert_eq!(view.active, Panel::Video);
    assert_eq!(view.draw_state(video), HotspotState::Pressed);
    assert_ne!(view.draw_state(audio), HotspotState::Pressed);

    let (x, y) = centre(button(&view, "audio"));
    assert_eq!(click(&mut view, x, y, &mut config), OptionsOutcome::Redraw);
    assert_eq!(view.active, Panel::Audio);
    assert_eq!(view.draw_state(audio), HotspotState::Pressed);
    assert_ne!(
        view.draw_state(video),
        HotspotState::Pressed,
        "the old tab gave the pushed picture back"
    );
    // ...and the Video page's controls are no longer reachable by the mouse.
    let marks = centre(control(&view, 0));
    assert!(view.hit_control(marks.0, marks.1).is_none());
    // The Audio page's are.
    let voices = centre(control(&view, 8));
    assert!(view.hit_control(voices.0, voices.1).is_some());
}

/// ⛔ P0: the same tab click, driven the way a hand drives it — with the mouse MOVING while the
/// button is held.
///
/// `on_mouse_move` used to report a hard-coded "button up", which put the pressed tab back into
/// `Hover`, and `Hotspot::on_release` fires out of `Pressed` alone. One pixel of tremor was
/// enough to make every button of this dialog dead in the live game; [`click`] above never
/// moves, which is exactly why it never saw it.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_tab_switches_even_when_the_mouse_trembles_between_press_and_release() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let audio_index = view
        .buttons
        .iter()
        .position(|button| button.name == "audio")
        .expect("tab button");
    let (x, y) = centre(button(&view, "audio"));
    assert_eq!(view.active, Panel::Video);

    view.on_mouse_move(x, y, false, &config);
    view.on_mouse_down(x, y, &mut config);
    assert_eq!(
        view.buttons[audio_index].hotspot.state,
        HotspotState::Pressed
    );
    // The tremor: one pixel, button still held.
    view.on_mouse_move(x + 1, y, true, &config);
    assert_eq!(
        view.buttons[audio_index].hotspot.state,
        HotspotState::Pressed,
        "a move with the button HELD must not un-press it"
    );
    assert_eq!(
        view.on_mouse_up(x + 1, y, &mut config),
        OptionsOutcome::Redraw
    );
    assert_eq!(view.active, Panel::Audio);
}

/// The other side, and the reason the fix cannot simply ignore moves: a press dragged OFF the
/// tab and released outside switches nothing.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_press_dragged_off_a_tab_and_released_outside_switches_nothing() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let (x, y) = centre(button(&view, "audio"));
    view.on_mouse_move(x, y, false, &config);
    view.on_mouse_down(x, y, &mut config);
    // Off the button entirely -- the dialog's own bottom-right corner carries no widget.
    let (off_x, off_y) = (view.offset.0 + 5, view.offset.1 + 5);
    assert!(view.button_rect("audio").expect("tab").contains(x, y));
    assert!(!view
        .button_rect("audio")
        .expect("tab")
        .contains(off_x, off_y));
    view.on_mouse_move(off_x, off_y, true, &config);
    // `Idle`, not even a repaint: the move off the rectangle already gave the highlight back,
    // so the release changes no state at all.
    assert_eq!(
        view.on_mouse_up(off_x, off_y, &mut config),
        OptionsOutcome::Idle
    );
    assert_ne!(
        view.active,
        Panel::Audio,
        "a release outside the tab must not open it"
    );
    assert_eq!(view.active, Panel::Video);
}

/// Alt-Tab with the button held: the `Released` edge goes to another window, so the dialog has
/// to drop the press itself or the button stays drawn pressed for good.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn losing_the_focus_leaves_no_button_pressed_and_no_drag_running() {
    let mut config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let (x, y) = centre(button(&view, "cancel"));
    view.on_mouse_move(x, y, false, &config);
    view.on_mouse_down(x, y, &mut config);
    assert!(view.any_button_held());

    view.on_focus_lost(x, y, &config);
    assert!(
        !view.any_button_held(),
        "the pressed picture must not survive an Alt-Tab"
    );
    assert_eq!(view.dragging, None);
    // ...and the release that comes back with the focus belongs to no press any more.
    view.on_mouse_up(x, y, &mut config);
    assert_ne!(
        view.active,
        Panel::Audio,
        "a cancelled press must not act on return"
    );

    // The same for a slider: the drag ends, and the value stays where the PRESS staged it.
    // (`dragging` indexes `controls`, not the record: gamma is record 7, control 5.)
    let rect = control(&view, 7);
    let gamma = view
        .controls
        .iter()
        .position(|control| control.rec == 7)
        .expect("the gamma slider");
    assert_eq!(gamma, 5);
    view.on_mouse_down(rect.l, rect.t + 1, &mut config);
    assert_eq!(view.dragging, Some(gamma));
    assert_eq!(view.values[7], 0.0);
    view.on_focus_lost(rect.r - 1, rect.t + 1, &config);
    assert_eq!(view.dragging, None);
    assert_eq!(
        view.values[7], 0.0,
        "the position the player never released on is not committed"
    );
}

// -- 9. The renderer actually puts pixels down ------------------------------------------------

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn render_paints_the_frame_inside_the_dialog_and_nothing_outside_it() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let mut canvas = Canvas::new(SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32);
    view.render(&mut canvas);

    // (164 + 471/2, 90 + 420/2) = (399, 300) -- the middle of the frame.
    let inside = canvas.get(399, 300);
    let outside = canvas.get(10, 10);
    assert_eq!(outside, 0, "the canvas outside the dialog is untouched");
    assert_ne!(inside, outside, "the frame must have been drawn");
    assert_eq!(inside >> 24, 0xFF, "frame.tga is 24-bit, i.e. opaque");

    // The pixel just outside the frame's right edge is still untouched, the one just inside is
    // not -- both sides of the dialog's own boundary.
    assert_eq!(canvas.get((164 + 471) as u32, 300), 0);
    assert_ne!(canvas.get((164 + 470) as u32, 300), 0);
}

// -- 10. The bars as the PLAYER sees them, after presentation ---------------------------------

/// The Canvas column a physical screen column samples, modelling the presentation exactly:
/// `window.rs`'s fullscreen triangle spans the letterboxed viewport with `uv = 0..1`, and the
/// sampler is `FilterMode::Nearest`, so the sampled texel is `floor(uv * size)` taken at the
/// screen pixel's CENTRE.
fn sampled_texel(viewport: skin_ui::window::Viewport, x: u32, y: u32) -> (u32, u32) {
    let u = (f64::from(x - viewport.x) + 0.5) / f64::from(viewport.width);
    let v = (f64::from(y - viewport.y) + 0.5) / f64::from(viewport.height);
    (
        (u * f64::from(viewport.logical_size.0)) as u32,
        (v * f64::from(viewport.logical_size.1)) as u32,
    )
}

/// `[(colour, run length), …]` of a row of pixels.
fn runs(row: &[u32]) -> Vec<(u32, usize)> {
    let mut out: Vec<(u32, usize)> = Vec::new();
    for &pixel in row {
        match out.last_mut() {
            Some((colour, len)) if *colour == pixel => *len += 1,
            _ => out.push((pixel, 1)),
        }
    }
    out
}

/// The bar's own black separator, `progress.tga`'s only structural colour. The bars themselves
/// are NOT one flat colour (`ffaf1414` with an `ffe01717` highlight column at the far end) and
/// one bar even has a transparent column that shows the panel through, so "a bar" can only be
/// defined as "everything between two separators", never as "a run of one colour".
const SEPARATOR: u32 = 0xFF00_0000;

/// Widths of the stretches between separators, and of the separators themselves.
///
/// ⚠️ The picture's first two and last columns are transparent, so the first and last stretch
/// are the panel showing through rather than bars — the caller drops them.
fn bars_and_separators(row: &[u32]) -> (Vec<usize>, Vec<usize>) {
    let classified: Vec<u32> = row
        .iter()
        .map(|pixel| u32::from(*pixel == SEPARATOR))
        .collect();
    let mut bars = Vec::new();
    let mut separators = Vec::new();
    for (is_separator, len) in runs(&classified) {
        if is_separator == 1 {
            separators.push(len);
        } else {
            bars.push(len);
        }
    }
    (bars, separators)
}

/// **The defect of the 2026-08-14 live run, measured on a real frame** ("the progress bars
/// in the settings are drawn unevenly").
///
/// The art is uneven ON PURPOSE — `progress.tga` has 21 bars growing `3,3,3,3,3,3,4,4,4,4,4,
/// 5,5,5,5,6,6,6,7,7,15` px with 1 px separators, and that is the shipped scale, not a bug. What
/// WAS a bug is that presenting the 800×600 Canvas at a fractional scale re-cut that pattern:
/// at the old 1280×720 default (×1.2) the six leading 3 px bars came out `3,3,4,4,4,3` and the
/// separators `1,2,1,1,1,1` (`docs/bugs/2026-08-14-slider-measurement.md` §1.2).
///
/// So this measures the bar TWICE — in the Canvas and again after the nearest-resample onto the
/// screen — and requires every screen run to be exactly `k ×` its Canvas run. That can only hold
/// while `letterbox` snaps to a whole `k`; it fails on the ×1.2 viewport this replaces.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn on_screen_the_slider_bars_are_the_art_multiplied_by_a_whole_scale() {
    use skin_ui::window::letterbox;

    let config = SystemConfig::default();
    let Some(mut view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    // Gamma (record 7), pushed all the way right so all 21 bars are lit. Written directly
    // because this measures DRAWING, not the drag rule the tests above pin.
    view.values[7] = 1.0;
    let rect = control(&view, 7);
    let mut canvas = Canvas::new(SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32);
    view.render(&mut canvas);

    // The row through the middle of the bar, and the same row resampled onto a screen.
    let row = (rect.t + 7) as u32;
    let art: Vec<u32> = (rect.l..rect.r)
        .map(|x| canvas.get(x as u32, row))
        .collect();
    let presented = |viewport: skin_ui::window::Viewport| -> Vec<u32> {
        let screen_y = (viewport.y..viewport.y + viewport.height)
            .find(|y| sampled_texel(viewport, viewport.x, *y).1 == row)
            .expect("the bar's row must be on screen");
        (viewport.x..viewport.x + viewport.width)
            .map(|x| sampled_texel(viewport, x, screen_y))
            .filter(|(tx, _)| (rect.l..rect.r).contains(&(*tx as i32)))
            .map(|(tx, ty)| canvas.get(tx, ty))
            .collect()
    };

    // 1. The art, as it lands in the Canvas: the shipped scale, which the port must not alter.
    let (art_bars, art_separators) = bars_and_separators(&art);
    assert_eq!(
        art_bars[1..art_bars.len() - 1],
        [3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7, 15],
        "the shipped progress.tga, unchanged by the port"
    );
    assert_eq!(art_separators, vec![1; 22], "every separator is 1 px");

    // 2. On screen, for the default window and for two others. Every run must be exactly `k ×`
    //    its Canvas run, which is only possible while the presented scale is a whole number.
    for (surface, k) in [
        ((1600u32, 1200u32), 2usize),
        ((1280, 720), 1),
        ((3440, 1440), 2),
    ] {
        let viewport = letterbox(surface, (SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32));
        assert_eq!(
            (viewport.width as usize, viewport.height as usize),
            (800 * k, 600 * k),
            "{surface:?} must present at ×{k}"
        );
        let screen = presented(viewport);
        let (bars, separators) = bars_and_separators(&screen);
        assert_eq!(
            bars[1..bars.len() - 1],
            [3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7, 15].map(|width| width * k),
            "{surface:?}: on screen every bar is exactly ×{k} of the art"
        );
        assert_eq!(
            separators,
            vec![k; 22],
            "{surface:?}: and so is every separator"
        );
        // The strongest form of the same statement: the screen row IS the art row with each
        // pixel repeated `k` times -- no column duplicated more often than its neighbour.
        let repeated: Vec<u32> = art
            .iter()
            .flat_map(|p| std::iter::repeat_n(*p, k))
            .collect();
        assert_eq!(screen, repeated, "{surface:?}");
    }

    // 3. The counter-measurement that names the defect. At the ×1.2 viewport the 1280×720
    //    default used to produce, six bars that are 3 px each in the art come out `3,3,4,4,4,3`
    //    and their 1 px separators come out `1,2,1,1,1,1` -- exactly what the owner photographed.
    let stretched = skin_ui::window::Viewport::with_logical(160, 0, 960, 720, (800, 600));
    let (bars, separators) = bars_and_separators(&presented(stretched));
    assert_eq!(
        bars[1..bars.len() - 1],
        [3, 3, 4, 4, 4, 3, 4, 4, 4, 4, 4, 6, 6, 6, 6, 8, 7, 7, 8, 9, 18],
        "the ×1.2 row, digit for digit as the measurement recorded it"
    );
    assert_eq!(
        separators,
        vec![1, 2, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1]
    );
    assert_ne!(
        separators,
        vec![1; 22],
        "a fractional scale cannot keep the separators equal -- that is the whole defect"
    );
}

/// The other half of the whole-scale snap: it moves where every button IS on screen, so the
/// physical→Canvas mapping has to move with it or the dialog stops taking clicks. This drives
/// the real chain — `letterbox` → `surface_to_logical` → the dialog's own hit test — from
/// PHYSICAL window pixels, at ×1 (offset by black bars) and at ×2 (no bars, two screen pixels
/// per Canvas pixel).
///
/// ⛔ It also moves the mouse a physical pixel BETWEEN press and release. A click test that does
/// not is blind: `Hotspot::on_mouse` recomputes state from `(inside, down)`, and a move reported
/// as "button up" silently drops the press — which is how 1876 green tests missed that no button
/// in the live game worked at all.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_in_window_pixels_still_lands_on_ok_at_both_whole_scales() {
    use skin_ui::window::{letterbox, surface_to_logical};

    let _scratch = ScratchConfigDir::new("letterbox-hit");
    let mut config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    let (cx, cy) = centre(button(&view, "ok"));

    for (surface, k) in [((1280u32, 720u32), 1i32), ((1600, 1200), 2)] {
        let viewport = letterbox(surface, (SCREEN_WIDTH as u32, SCREEN_HEIGHT as u32));
        let mut view = open_mode(OptionsMode::Options, &config).expect("mounted above");
        // Where `ok`'s centre physically is, black bars included.
        let physical = (
            f64::from(viewport.x) + f64::from(cx * k) + 0.5,
            f64::from(viewport.y) + f64::from(cy * k) + 0.5,
        );
        let (x, y) = surface_to_logical(viewport, physical).expect("inside the canvas");
        assert_eq!(
            (x, y),
            (cx, cy),
            "{surface:?}: ×{k} maps back to `ok`'s centre"
        );

        view.on_mouse_move(x, y, false, &config);
        assert_eq!(
            view.on_mouse_down(x, y, &mut config),
            OptionsOutcome::Redraw,
            "{surface:?}: the press reached `ok` and asked for a repaint"
        );
        // The jitter: one PHYSICAL pixel right, mapped through the same viewport, button held.
        let (jx, jy) = surface_to_logical(viewport, (physical.0 + 1.0, physical.1))
            .expect("one pixel over is still inside `ok`");
        view.on_mouse_move(jx, jy, true, &config);
        view.set_value(0, 0.0, &config);
        assert_eq!(
            view.on_mouse_up(jx, jy, &mut config),
            OptionsOutcome::Close,
            "{surface:?}: the press must survive the jitter and fire `ok`"
        );
        assert_eq!(config.get_str("game.marks_on_walls"), Some("0"));
        config = SystemConfig::default();

        // ...and a point in the black bar must not reach the dialog at all.
        if viewport.x > 0 {
            assert_eq!(surface_to_logical(viewport, (0.0, physical.1)), None);
        }
        if viewport.y > 0 {
            assert_eq!(surface_to_logical(viewport, (physical.0, 0.0)), None);
        }
    }
}

// -- The three modes' starting panels ---------------------------------------------------------

/// Modes 1 and 2 are expressible even though their panels are not drawn: the start panel and
/// the button set are both what `sub_4807E0` says.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_options_mode_starts_on_the_panel_the_original_selects() {
    let config = SystemConfig::default();
    let Some(view) = open_mode(OptionsMode::Options, &config) else {
        return;
    };
    assert_eq!(view.active, Panel::Video);
    assert_eq!(
        open_mode(OptionsMode::InGame, &config).unwrap().active,
        Panel::Tip
    );
    assert_eq!(
        open_mode(OptionsMode::LoadOnly, &config).unwrap().active,
        Panel::SaveLoad
    );
    // A panel that carries no settings has no tab, so nothing is hit-tested on it and nothing
    // is drawn -- the documented "missing panel draws nothing" rule.
    assert_eq!(Panel::Tip.tab(), None);
    assert_eq!(Panel::SaveLoad.tab(), None);
    assert_eq!(Panel::Video.tab(), Some(Tab::Video));
}

/// A view over a directory with no game data at all answers `None` instead of panicking.
#[test]
fn a_missing_data_tree_yields_no_dialog() {
    let assets = Assets::new(PathBuf::from("/nonexistent-kdr-root"));
    assert!(
        OptionsScreenView::open(&assets, OptionsMode::Options, &SystemConfig::default()).is_none()
    );
}
