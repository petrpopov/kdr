//! `GameScreen` as a living object: the HUD's widget pointers, its live-data setters, its click
//! dispatcher and the four nested panels it owns.
//!
//! [`crate::logic::interface`] turns `Scripts/interface/GameScreen.txt` into a [`Screen`] and stops
//! there — it parses and hit-tests and never changes a widget. This module is the constructor
//! `sub_461C70` and everything the running game calls on what it built.
//!
//! # The original, function by function
//!
//! | RVA | what | here |
//! |---|---|---|
//! | `0x461C70` | `GameScreen::GameScreen` — finds every widget by name, builds the six monitors, the message window and the vehicle monitor | [`Hud::new`] |
//! | `0x466550` | `setBodyState(int[5])` — four body parts plus a three-bit status mask | [`Hud::set_body_state`] |
//! | `0x571B50` | what FILLS that array, off the selected body's per-zone wound counters | [`body_state`] |
//! | `0x466610` | `setToggle(k, on)` — `hot[k]` visible ⇒ `base[k]->SetState(on)` | [`Hud::set_toggle`] |
//! | `0x4649D0` | `getToggle(k)` — `base[k]`'s current picture index | [`Hud::toggle`] |
//! | `0x464830` | `setButtonEnabled(k, on)` — `base[k]->SetState(on ? 0 : 2)`, `hot[k]->SetEnabled(on)` | [`Hud::set_button_enabled`] |
//! | `0x4647E0` | the same for the three REPEATABLE buttons at `+276/+280/+284` | [`Hud::set_repeat_enabled`] |
//! | `0x571D00` | the whole "a body got selected" refresh | [`Hud::sync`] |
//! | `0x56BEC0` / `0x567990` | the whole "nothing is selected" reset | [`Hud::sync`] |
//! | `0x466820` / `0x4666F0` | a monitor's `movepoints` / `health` text | [`Hud::set_monitor`] |
//! | `0x4669B0` | the whole per-monitor refresh | [`Hud::set_monitor`] |
//! | `0x466B30` | `weapon_icon` + `ammo_desc` | [`Hud::set_weapon`] |
//! | `0x4668F0` | the three per-mode shot prices and their colour | [`Hud::set_shot_costs`] |
//! | `0x4657B0` | `onStaticEvent` — which widget was clicked and what it means | [`Hud::on_static_event`] |
//! | `0x56DEE0` / `0x56DE20` | button index → action | [`HudAction`] |
//!
//! # Two corrections to `docs/audit/m8/recon-screens.md`, both disassembled
//!
//! 1. **`sub_466610` calls `SetState` on `base[k]`, not on `hot[k]`.** §2.3 of the recon report
//!    reads it as `if (hot[k]->isVisible()) hot[k]->setState(state)`. The bytes at `0x46661A` and
//!    `0x46662F` are `mov ecx,[esi+edi*8+0xa8]` for the VISIBILITY test and
//!    `mov ecx,[esi+edi*8+0xa4]` for the `SetState` — `0xa8` is `hot[k]`, `0xa4` is `base[k]`. It
//!    matters: six of the fourteen `hot` widgets carry `static_states = 0` and could never show a
//!    picture at all, so the recon reading would have made half the HUD's toggles dead.
//! 2. **There is a second, separate setter — `sub_464830` — and it is the ENABLE half.** It writes
//!    `base[k]->SetState(enabled ? 0 : 2)` and `hot[k]->SetEnabled(enabled)` (`0x464837..0x46485E`).
//!    So each button has three looks and the shipped columns line up with them exactly:
//!    `static_image0` empty (enabled, off — the engraved icon in `metal.tga` shows through),
//!    `static_image1` the lit picture (`run.tga`), `static_image2` the grey one (`run_gray.tga`).
//!
//! # The body-part states are wound counters, and the thresholds are disassembled
//!
//! `sub_571B50` reads `sub_515D60(person, zone) = *(person + 23 + zone)` — the same five-dword
//! block [`crate::logic::treatment::StatPenalties`] already models (`pool+23..+27`) — and maps it
//! with `cmp 1 / cmp 5 / cmp 0xf` (`0x571BC8`, `0x571BD6`, `0x571BE6`):
//!
//! ```text
//! n <= 1  -> 1        6 <= n <= 15 -> 3
//! 2 <= n <= 5 -> 2    n > 15       -> 4
//! ```
//!
//! ⚠️ **State 4 does not exist.** `static_states` is `4` and `static_image0..3` are the only
//! columns, so `Static::SetState(4)` fails its own bounds check and the widget keeps whatever it
//! was showing. That is the original's behaviour, reproduced, not a gap here.
//!
//! The zone order is `1 head, 2 body, 3 hands, 4 legs` — the same codes
//! [`crate::logic::hit_zone::zone_code`] already carries — and the mask bits come from
//! `sub_516DF0(person, damage_type)` with `2 -> bit 1 shock`, `4 -> bit 0 electric`,
//! `6 -> bit 2 flame`, which are exactly [`crate::logic::items::DamageType`]'s own codes.

use super::ui::{Rect, UiBuilder};
use crate::logic::interface::{Body, Link, Screen, Widget};
use crate::logic::screens::{set_static_state, set_visible};

mod actions;
mod state;
#[cfg(test)]
mod tests;

pub use self::actions::*;
pub use self::state::*;

/// `GameScreen` and the panels it owns.
///
/// The four `.txt` files are separate screens in the original too — `sub_461C70` news a
/// `MessageWindow` (`0x74` bytes), six `PersonIconMgr::Monitor` (`0x6C`) and one `VehicleMonitor`
/// (`0x48`), and every one of them is a `Dialog` with its own 43 slots.
pub struct Hud {
    /// `Scripts/interface/GameScreen.txt`.
    pub screen: Screen,
    /// Six copies of `PersonMonitor.txt`, stacked down the left edge.
    pub monitors: Vec<Screen>,
    /// W5c: шесть копий `VehicleMonitor.txt` — пул `vm0..vm5` [ДИЗ 0x461E06..0x461E4F],
    /// занятые первыми [`VEHICLE_MONITORS`] роботами событийного списка взлома
    /// (`HackVehicleMgr`, см. [`HudState::vehicles`]). Пустой вектор — лист не читается,
    /// панелей нет (и клика по ним тоже).
    pub vehicle_monitors: Vec<Screen>,
    /// `MessageWindow.txt`. Visible only while it has something to say — the original's own
    /// `message_control` arrow appears with it. The sheet SLIDES: the drawer's current height
    /// ([`Self::message_extent_px`]) shifts the sheet DOWN, so its top part stays glued to the
    /// BOTTOM of the screen and grows upwards — the original's own `sub_467620` behaviour.
    pub message_window: Screen,
    /// The pane's `message_box`, drawn WITHOUT the slide and pinned to the box's bottom.
    ///
    /// (2026-09-23, live-run fix): the original re-regions the textbox every
    /// animation frame (`sub_467620`'s `vtable+204` call) instead of sliding it with the sheet —
    /// its lines stay at the bottom of the visible pane while the background rides down. A
    /// second one-widget sheet is this port's shape for that: the pane's own `message_box` is
    /// hidden on its sheet and this clone, its vertical align flipped to `bottom` (the
    /// textbox's own scroll-to-end, `sub_464590` code `3`), is drawn unshifted under the same
    /// clip.
    pub message_text: Screen,
    /// How many of [`Self::monitors`] carry a body this frame.
    live_monitors: usize,
    /// W5c: сколько панелей [`Self::vehicle_monitors`] заняты строками взлома.
    live_vehicle_monitors: usize,
    /// Whether the message window is up.
    message_visible: bool,
    /// How far the pane is drawn out — `HudState::message_extent_px`,
    /// the visible height of the pane's sheet.
    message_extent_px: i32,
    /// The device size [`Self::layout`] last saw, which is what places the panels.
    size: (i32, i32),
    /// п.15: флаг мигающей лампы `levelup` n-й панели — ≙ байт `PersonMonitor+84`
    /// ([ПСК sub_4682A0]: ставится битом 2 слова статуса, гасится битом же).
    levelup_lamp: [bool; MONITORS],
    /// п.15: текущая фаза мигания (видима ли лампа) — ≙ видимость виджета, которую
    /// переворачивает тик монитора.
    levelup_phase: [bool; MONITORS],
    /// п.15: штамп последнего переворота — ≙ `PersonMonitor+88`, против глобального
    /// `dword_70D960` ([ПСК sub_467800]: переворот, когда прошло больше `0.5`).
    levelup_stamp: [f32; MONITORS],
}

/// The pane's whole sheet is `230,215,630,480` — `265` px tall in the shipped 640×480 logic.
/// Hidden under half of that is the drawer's clamp (`f21` fully drawn / `f22` sunk) and its
/// half-step; this port restates them as pixels for the slide and the clip.
pub const MESSAGE_SHEET_HEIGHT: i32 = 265;

impl Hud {
    /// ≙ `GameScreen::GameScreen` (`sub_461C70`, `0x461C70`): take the parsed sheets and wire the
    /// panels the constructor news.
    ///
    /// The original also creates ten anonymous overlay widgets (cursors, the drag layer) and the
    /// two icon managers; none of them is a `.txt` row and none is reached by anything this port
    /// runs yet, so they are absent rather than stubbed.
    #[must_use]
    pub fn new(
        screen: Screen,
        monitor: &Screen,
        mut message_window: Screen,
        vehicle_monitor: Option<&Screen>,
    ) -> Hud {
        // The pane's own `message_box` never draws with the sheet — the textbox is re-regioned
        // every frame in the original, so it stays put while the background slides. Hide it on
        // the sheet and build the one-widget overlay it is drawn through instead.
        let mut message_text = message_window.clone();
        message_text.widgets.clear();
        // The overlay draws TEXT ONLY — the backdrop stays with the sliding sheet, and a
        // second copy of it here would paint over the slide.
        message_text.image = None;
        if let Some(widget) = message_window.widget_mut("message_box") {
            let mut overlay = widget.clone();
            if let Body::TextBox(text_box) = &mut overlay.body {
                // `sub_464590` pins the textbox's scroll to its end on every post — the
                // bottom-anchored layout is what that looks like for fewer lines than fit.
                text_box.style.align = crate::logic::interface::Align::parse("left|bottom");
            }
            message_text.widgets.push(overlay);
            widget.visible = false;
        }
        Hud {
            screen,
            monitors: (0..MONITORS).map(|_| monitor.clone()).collect(),
            // W5c: пул `vm0..vm5` — шесть копий `VehicleMonitor.txt`. Лист — right_top
            // (`485,0,639,66`), панели рисуются столбиком вниз от правого верхнего угла.
            vehicle_monitors: vehicle_monitor
                .map(|sheet| (0..VEHICLE_MONITORS).map(|_| sheet.clone()).collect())
                .unwrap_or_default(),
            message_window,
            message_text,
            live_monitors: 0,
            live_vehicle_monitors: 0,
            message_visible: false,
            message_extent_px: 0,
            levelup_lamp: [false; MONITORS],
            levelup_phase: [false; MONITORS],
            levelup_stamp: [0.0; MONITORS],
            size: (
                crate::logic::interface::BASE_WIDTH,
                crate::logic::interface::BASE_HEIGHT,
            ),
        }
    }

    /// ≙ `Dialog::ApplyAnchors` (slot 40, `sub_45CC10`) on `GameScreen`, plus the placement of
    /// the three nested panels: everything that depends on the CURRENT video mode and nothing else.
    ///
    /// Call it before [`Self::hit_test`] or [`Self::draw`]; the applier underneath is incremental
    /// (its first instruction is "if the delta is zero, return"), so calling it every frame is
    /// free and a resize can never be missed.
    pub fn layout(&mut self, width: i32, height: i32) {
        crate::logic::screens::apply_anchors(&mut self.screen, width, height);
        self.size = (width, height);
    }

    /// Where the i-th monitor's top-left sits, relative to the panel's own sheet — `sub_461C70`'s
    /// `i * (region.h + 2)`.
    #[must_use]
    pub fn monitor_offset(&self, index: usize) -> (i32, i32) {
        let height = self
            .monitors
            .first()
            .map_or(0, |monitor| monitor.sheet.height());
        (0, index as i32 * (height + MONITOR_GAP))
    }

    /// Блок G: абсолютный `rect.top` первой СВОБОДНОЙ панели стопки мониторов — единственное,
    /// что `sub_468060` (`0x468060`) берёт у HUD, чтобы узнать, докуда вверх может расти колонка
    /// иконок врагов ([`crate::level::enemy_icons::EnemyGrid`]).
    ///
    /// Массив `GameScreen+0x58` — шесть пар `{Widget*, bool used}` с шагом 8, и скан ищет первую,
    /// у которой флаг снят. В порте «занято» = [`Self::live_monitors`], поэтому первая свободная
    /// — панель с этим номером; когда заняты все шесть, отдаётся позиция сразу за последней (на
    /// шипнутых данных это `348`, и зажим `0x15e` = 350 её накрывает).
    #[must_use]
    pub fn free_panel_top(&self) -> i32 {
        let (width, height) = self.size;
        let link = self.monitors.first().map_or(Link::LeftTop, Hud::panel_link);
        let (_, py) = Hud::panel_offset(link, width, height);
        let (_, sy) = self.monitor_offset(self.live_monitors.min(MONITORS));
        let top = self
            .monitors
            .first()
            .map_or(0, |monitor| monitor.sheet.bounds().1);
        py + sy + top
    }

    /// Блок G: абсолютный правый край панели мониторов — от него `sub_4681A0` (`0x4681A0`)
    /// отмеряет `+50` до начала ряда иконок взламываемой техники
    /// ([`crate::level::enemy_icons::HackGrid`]).
    #[must_use]
    pub fn monitor_panel_right(&self) -> i32 {
        let (width, height) = self.size;
        let Some(monitor) = self.monitors.first() else {
            return 0;
        };
        let (px, _) = Hud::panel_offset(Hud::panel_link(monitor), width, height);
        px + monitor.sheet.bounds().2
    }

    /// Where a nested panel lands at this window size.
    ///
    /// The panel is placed by the same five corner rules `Dialog::ApplyAnchors` (`sub_45CC10`)
    /// applies to a widget, read off the `link` its own rows carry — `PersonMonitor.txt` is
    /// `left_top` throughout, `MessageWindow.txt` `right_bottom`, `VehicleMonitor.txt`
    /// `right_top`.
    ///
    /// **L1 закрыл это как факт — раньше здесь стояло «ЭТО ЧТЕНИЕ ПОРТА».**
    /// `[ДИЗ]` `sub_461C70` регистрирует каждую панель одним вызовом `sub_45CDC0(this, панель,
    /// код)` — `WeaponIcon` `2`, `MessageWindow` `4`, шесть `VehicleMonitor` `3`, — а слот 40
    /// (`sub_45CC10`) зовётся ТОЛЬКО на листе-хозяине: четыре прямых вызывающих во всём образе —
    /// `sub_461C70` и конструкторы трёх меню оболочки. То есть вложенный лист двигается ЦЕЛИКОМ по
    /// одной метке, ровно как здесь, и его собственные строки не переякориваются никогда.
    /// Метку `center` того же механизма реализует
    /// [`crate::logic::screens::center_child_screen`].
    #[must_use]
    fn panel_offset(link: Link, width: i32, height: i32) -> (i32, i32) {
        let (dx, dy) = (
            width - crate::logic::interface::BASE_WIDTH,
            height - crate::logic::interface::BASE_HEIGHT,
        );
        match link {
            Link::None | Link::LeftTop => (0, 0),
            Link::LeftBottom => (0, dy),
            Link::RightTop => (dx, 0),
            Link::RightBottom => (dx, dy),
            Link::Center => (dx / 2, dy / 2),
        }
    }

    /// The anchor every row of a panel agrees on, or [`Link::LeftTop`] when they do not.
    #[must_use]
    fn panel_link(screen: &Screen) -> Link {
        let mut link = Link::LeftTop;
        for widget in &screen.widgets {
            if widget.link != Link::None {
                link = widget.link;
                break;
            }
        }
        link
    }

    /// ≙ `Static::SetState` on a widget of `GameScreen`, by name — the shape every one of the
    /// original's setters takes (`sub_48A730(this, "head")` then `sub_4BC060(state)`).
    fn set_state(&mut self, name: &str, state: usize) {
        if let Some(widget) = self.screen.widget_mut(name) {
            set_static_state(widget, state);
        }
    }

    /// The same `SetState`, on a widget of the message pane's own `MessageWindow` sheet —
    /// `sub_465BD0` lights the pane's own left-hand `message_scroll` column through
    /// `sub_48A730(this, "message_scroll")` + `sub_4BC060(state)` on the pane, not on
    /// `GameScreen`.
    fn set_message_state(&mut self, name: &str, state: usize) {
        if let Some(widget) = self.message_window.widget_mut(name) {
            set_static_state(widget, state);
        }
    }

    /// ≙ `GameScreen::setBodyState` (`sub_466550`, `0x466550`): four body parts, then the status
    /// mask unpacked one bit at a time.
    ///
    /// `state[0..4]` are head, body, hands, legs; `state[4]` is the mask (`& 1` electric, `& 2`
    /// shock, `& 4` flame). A state past the widget's picture count is refused by
    /// [`crate::logic::screens::set_static_state`], which is what makes the counter's own state `4`
    /// a no-op — see the module doc.
    pub fn set_body_state(&mut self, state: [i32; 5]) {
        for (name, value) in ["head", "body", "hands", "legs"].into_iter().zip(state) {
            self.set_state(name, value.max(0) as usize);
        }
        let mask = state[4];
        self.set_state("electric", usize::from(mask & 1 != 0));
        self.set_state("shock", usize::from(mask & 2 != 0));
        self.set_state("flame", usize::from(mask & 4 != 0));
    }

    /// ≙ `GameScreen::setToggle` (`sub_466610`, `0x466610`): `hot[k]` visible ⇒
    /// `base[k]->SetState(on)`.
    ///
    /// See the module doc for why the SetState goes to `base[k]` — this is one of the two
    /// corrections to the recon report, and both receivers are disassembled.
    pub fn set_toggle(&mut self, button: usize, on: bool) {
        let Some(&(base, hot)) = BUTTONS.get(button) else {
            return;
        };
        if !self.screen.widget(hot).is_some_and(|widget| widget.visible) {
            return;
        }
        self.set_state(base, usize::from(on));
    }

    /// ≙ `GameScreen::getToggle` (`sub_4649D0`, `0x4649D0`): `base[k]`'s current picture index,
    /// straight out of the `Static`'s `+76`.
    #[must_use]
    pub fn toggle(&self, button: usize) -> usize {
        let Some(&(base, _)) = BUTTONS.get(button) else {
            return 0;
        };
        match self.screen.widget(base).map(|widget| &widget.body) {
            Some(Body::Static(art)) => art.state,
            _ => 0,
        }
    }

    /// ≙ `sub_464830` (`0x464830`): `base[k]->SetState(on ? 0 : 2)` and `hot[k]->SetEnabled(on)`.
    ///
    /// State `0` is the EMPTY column of the shipped data, which is deliberate: an enabled but
    /// inactive button shows the icon engraved into `metal.tga` and nothing of its own.
    pub fn set_button_enabled(&mut self, button: usize, on: bool) {
        let Some(&(base, hot)) = BUTTONS.get(button) else {
            return;
        };
        self.set_state(base, if on { 0 } else { 2 });
        if let Some(widget) = self.screen.widget_mut(hot) {
            widget.enabled = on;
        }
    }

    /// ≙ `sub_4647E0` (`0x4647E0`): the same two writes for one of the three repeatable buttons,
    /// which the constructor keeps in their own `+276 + 4j` block rather than in the pairs.
    pub fn set_repeat_enabled(&mut self, repeat: usize, on: bool) {
        let Some(&name) = REPEATS.get(repeat) else {
            return;
        };
        self.set_state(name, if on { 0 } else { 2 });
        if let Some(widget) = self.screen.widget_mut(name) {
            widget.enabled = on;
        }
    }

    /// ≙ `GameScreen::setWeapon` (`sub_466B30`, `0x466B30`).
    ///
    /// With an item in hand the icon's picture is `"pictures/interface/inventory/" + stem + ".tga"`
    /// and the widget's region shrinks to the picture's own size, CENTRED in the authored box
    /// (`v24 = x + (right - w - x) / 2`, then `sub_4BA8C0`). With `nullptr` — empty hands — the icon
    /// is hidden and `ammo_desc` is set to `byte_6820FC`, the engine's shared empty string.
    ///
    /// The centring needs the picture's size, which only the draw side knows, so it is done there
    /// ([`Self::draw`]); what this records is the picture and the text.
    pub fn set_weapon(&mut self, stem: Option<&str>, ammo: &str) {
        let picture = stem.map(|stem| format!("{ICON_PREFIX}{stem}.tga"));
        if let Some(widget) = self.screen.widget_mut("weapon_icon") {
            set_visible(widget, picture.is_some());
            widget.image = picture;
        }
        if let Some(widget) = self.screen.widget_mut("ammo_desc") {
            if let Body::Text(style) = &mut widget.body {
                style.text = ammo.to_owned();
            }
        }
    }

    /// ≙ `sub_4668F0` (`0x4668F0`): the three per-mode prices, each with the colour `sub_55E4B0`
    /// picked for it.
    pub fn set_shot_costs(&mut self, costs: [(String, u32); 3]) {
        for (name, (text, color)) in SHOT_COST_WIDGETS.into_iter().zip(costs) {
            if let Some(widget) = self.screen.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    style.text = text;
                    style.color = color;
                }
            }
        }
    }

    /// ≙ `sub_4669B0` (`0x4669B0`) + `sub_466820` + `sub_4666F0`: one person monitor's visibility,
    /// its two number pairs and its portrait state.
    ///
    /// The old `set_static_state(widget, usize::from(row.selected))` on `icon` was a guaranteed
    /// no-op: `icon` has zero pictures in `PersonMonitor.txt`, and "selected" is drawn elsewhere.
    ///
    /// `in_combat` — тот самый кеш `byte [ebp-0xd]` из `sub_4682A0`: вне боя ОБА поля очков
    /// действия показывают [`MP_MASKED`], а не число. Здоровье режима не знает (см. [`MP_MASKED`]).
    /// Параметр, а не поле [`MonitorRow`], потому что в оригинале режим тоже не свойство строки: он
    /// опрашивается один раз на весь проход обновления.
    /// п.15: `clock` — показания `dword_70D960` для мигания `levelup`.
    pub fn set_monitor(
        &mut self,
        index: usize,
        row: Option<&MonitorRow>,
        in_combat: bool,
        clock: f32,
    ) {
        let Some(monitor) = self.monitors.get_mut(index) else {
            return;
        };
        let Some(row) = row else {
            // `sub_4669B0` drives visibility off `*(record+4)`; with no body there is no record.
            for widget in &mut monitor.widgets {
                set_visible(widget, false);
            }
            return;
        };
        for widget in &mut monitor.widgets {
            set_visible(widget, true);
        }
        // ⛔ Здоровье — БЕЗУСЛОВНО число: ветки `health`/`maxhealth` в `sub_4682A0` про режим боя
        // не спрашивают вовсе.
        let health = [("health", row.health), ("maxhealth", row.max_health)];
        // ...а очки действия вне боя маскируются обе — см. [`MP_MASKED`].
        let movement = [
            ("movepoints", row.movepoints),
            ("maxmovepoints", row.max_movepoints),
        ];
        for (name, value) in health {
            if let Some(widget) = monitor.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    // `itoa(value, buf, 10)` -- base ten, no padding, minus sign and all.
                    style.text = value.to_string();
                }
            }
        }
        for (name, value) in movement {
            if let Some(widget) = monitor.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    style.text = if in_combat {
                        value.to_string()
                    } else {
                        MP_MASKED.to_owned()
                    };
                }
            }
        }
        // Bit 1 of the record mask in `sub_4682A0`: the original places a ready picture through
        // slot 19 of the widget; `icon` in `PersonMonitor.txt` has `static_states = 0`, so there
        // is exactly one picture and no state cycling.
        if let Some(widget) = monitor.widget_mut("icon") {
            let path = portrait_path(&row.sys_name, row.portrait);
            if let Body::Static(art) = &mut widget.body {
                // ⚠️ No portrait clears the PICTURE, it does not hide the widget. `sub_4682A0`
                // never touches `icon`'s visibility, and hiding it here cost the monitor its click
                // area: `icon`'s `16,11,50,45` is most of a `0,0,108,56` panel, and
                // `Screen::hit_test` only answers for a visible widget -- so a portrait-less
                // monitor stopped being selectable at all.
                //
                // Compare-and-store, so this stays what [`Self::sync`]'s doc promises it is: a
                // once-a-frame call that allocates nothing when nothing changed.
                if art.images.first().map(String::as_str) != Some(path.as_str()) {
                    art.images = if path.is_empty() {
                        Vec::new()
                    } else {
                        vec![path]
                    };
                }
                art.state = 0;
            }
        }
        // The overlays this port has nothing to drive stay down rather than showing at random.
        // `invehicle` — исключение: сидящий в носителе боец зажигает его
        // (`sub_4682A0`, бит 0 статуса; разведка
        // `docs/audit/2026-09-09-kdr144-vehicle-selection-visual.md` §4).
        // п.15 (§A9): биты 1/2/3 слова статуса — `inmovement`/`levelup`/`inpanic`
        // ([ПСК sub_4682A0]: `visible(бит)`, а у `levelup` ещё флаг панели `+84` и штамп
        // `+88 = dword_70D960`; [ПСК sub_467800]: тик монитора переворачивает видимость, когда
        // `dword_70D960 − штамп > 0.5`). `heartbeat` остаётся погашен — его драйвера
        // (пульсирующая пульс-кнопка) у порта нет.
        for name in ["heartbeat", "heartbeatmask"] {
            if let Some(widget) = monitor.widget_mut(name) {
                set_visible(widget, false);
            }
        }
        if let Some(widget) = monitor.widget_mut("inmovement") {
            set_visible(widget, row.in_movement);
        }
        if let Some(widget) = monitor.widget_mut("inpanic") {
            set_visible(widget, row.in_panic);
        }
        if let Some(widget) = monitor.widget_mut("levelup") {
            if row.levelup {
                if !self.levelup_lamp[index] {
                    // ≙ sub_4682A0: бит пришёл — зажечь и поставить штамп.
                    self.levelup_lamp[index] = true;
                    self.levelup_phase[index] = true;
                    self.levelup_stamp[index] = clock;
                } else if clock - self.levelup_stamp[index] > LEVELUP_BLINK_PERIOD {
                    // ≙ sub_467800: полпериода прошло — перевернуть фазу, переставить штамп.
                    self.levelup_phase[index] = !self.levelup_phase[index];
                    self.levelup_stamp[index] = clock;
                }
                set_visible(widget, self.levelup_phase[index]);
            } else {
                self.levelup_lamp[index] = false;
                set_visible(widget, false);
            }
        }
        if let Some(widget) = monitor.widget_mut("invehicle") {
            set_visible(widget, row.in_vehicle);
        }
    }

    /// W5c: одна панель пула `vm0..vm5` против одной строки списка взлома. Видна ТЕ,
    /// у которой есть строка ([`HudState::vehicles`]); занятость панелей — как у
    /// [`Self::monitors`]: «занято» = `live_vehicle_monitors`.
    ///
    /// Тексты — живые значения тела; MP вне боя маскируется веткой монитора ([`MP_MASKED`]).
    /// `icon` — `SetState(selected)`: состояние 1 зажигает `car_push.tga` — тот же признак
    /// «выделено сейчас», что кадр 22×15 значка (`IconExtended::SetState` `sub_466690`).
    pub fn set_vehicle_monitor(&mut self, index: usize, row: Option<&VehicleRow>, in_combat: bool) {
        let Some(panel) = self.vehicle_monitors.get_mut(index) else {
            return;
        };
        let Some(row) = row else {
            for widget in &mut panel.widgets {
                set_visible(widget, false);
            }
            return;
        };
        for widget in &mut panel.widgets {
            set_visible(widget, true);
        }
        for (name, value) in [("health", row.health), ("movepoints", row.movepoints)] {
            if let Some(widget) = panel.widget_mut(name) {
                if let Body::Text(style) = &mut widget.body {
                    style.text = if name == "movepoints" && !in_combat {
                        MP_MASKED.to_owned()
                    } else {
                        value.to_string()
                    };
                }
            }
        }
        if let Some(widget) = panel.widget_mut("icon") {
            set_static_state(widget, usize::from(row.selected));
        }
    }

    /// Где верхний левый угол n-й панели `VehicleMonitor` относительно её листа:
    /// столбик вниз от правого верхнего угла с тем же зазором `+2`, каким `sub_463640`
    /// складывает стопку `pm0..pm5` (`i * (region.h + 2)`). Раскладка НЕскольких vm-панелей
    /// в оригинале не снята ([ВЫВ]: все шесть создаются на одном якоре `right_top` и
    /// чем рассованы — не найдено); выбран родственный узор той же ctor-эпохи.
    fn vehicle_monitor_offset(&self, index: usize) -> (i32, i32) {
        let height = self
            .vehicle_monitors
            .first()
            .map_or(0, |panel| panel.sheet.height());
        (0, index as i32 * (height + MONITOR_GAP))
    }

    /// The whole HUD against one frame of game state — `sub_571B50` + `sub_571D00` +
    /// `sub_466B30` + `sub_4668F0` on the selected path, `sub_56BEC0` + `sub_567990` on the empty
    /// one.
    ///
    /// Cheap enough to call every frame: every write underneath is a compare-and-store.
    pub fn sync(&mut self, state: &HudState) {
        self.live_monitors = state.monitors.len().min(MONITORS);
        for index in 0..MONITORS {
            self.set_monitor(
                index,
                state.monitors.get(index),
                state.in_combat,
                state.clock_seconds,
            );
        }
        // W5c: панели `vm0..vm5` — первыми строками списка взлома.
        self.live_vehicle_monitors = state.vehicles.len().min(VEHICLE_MONITORS);
        for index in 0..VEHICLE_MONITORS {
            self.set_vehicle_monitor(index, state.vehicles.get(index), state.in_combat);
        }
        // The pane is up while it has lines AND is drawn out at all — the original's
        // sunk pane is off screen (its sheet rides below the window edge, `sub_467620`).
        self.message_visible = !state.messages.is_empty() && state.message_extent_px > 0;
        self.message_extent_px = state.message_extent_px;
        self.set_messages(&state.messages);

        // `sub_570080`/`sub_56B670` keep their own flags and are refreshed whatever is selected.
        self.set_toggle(5, state.roofs_hidden);
        self.set_toggle(9, state.visibility_shown);

        let Some(body) = state.selected.as_ref() else {
            // ≙ `sub_56BEC0`: every toggle off, the four action buttons disabled, the body cleared.
            for button in [0, 1, 3, 8, 5, 7] {
                self.set_toggle(button, false);
            }
            for button in [3, 2, 1, 0, 12, 11, 10, 13] {
                self.set_button_enabled(button, false);
            }
            // ≙ `sub_567990`: the three repeatables off, no weapon, no prices.
            for repeat in 0..REPEATS.len() {
                self.set_repeat_enabled(repeat, false);
            }
            self.set_weapon(None, "");
            self.set_shot_costs([
                (String::new(), COST_AFFORDABLE),
                (String::new(), COST_AFFORDABLE),
                (String::new(), COST_AFFORDABLE),
            ]);
            self.set_body_state([0; 5]);
            return;
        };

        // ≙ `sub_571B50`.
        self.set_body_state(body_state(body.wounds, body.effects));
        // ≙ `sub_571D00`, in its own order — which is load-bearing and counter-intuitive.
        //
        // ⚠️ The four enables run BEFORE the four toggles, and a toggle writes state `0` or `1`
        // over whatever the enable put there. So on the SELECT path the grey `_gray` picture of a
        // `run`/`sit` the body cannot use is immediately overwritten and never shows. That is the
        // original's own ordering (`0x571D00`: `sub_464830` ×4, then `sub_466610` ×4), and
        // `sub_56BEC0` proves it is not a misreading — the DESELECT path runs the two in the
        // opposite order, toggles first and enables last, and there the grey is what stays up.
        self.set_button_enabled(3, true);
        self.set_button_enabled(2, true);
        self.set_button_enabled(1, body.can_crouch);
        self.set_button_enabled(0, body.can_run);
        self.set_toggle(1, body.crouching);
        self.set_toggle(0, body.running);
        self.set_toggle(3, body.sticky_use);
        self.set_toggle(2, body.sticky_hack);
        self.set_button_enabled(13, true);
        self.set_toggle(13, body.fast_access);
        // The three fire-mode buttons are enabled exactly while there is a weapon that HAS the
        // mode. Enable and toggle are applied one button at a time and in that order, because the
        // toggle overwrites the enable's own picture (see the note on `sub_571D00`'s order below):
        // a mode the weapon cannot fire must be left on the grey `_p` picture the enable put
        // there, which is what `sub_567990` produces for an unarmed body.
        // The gate is "the active item is a WEAPON" (`sub_56F860`'s own arm), not "the
        // icon shows something" -- the icon shows a grenade just as readily.
        for (index, button) in [12, 11, 10].into_iter().enumerate() {
            let available = body.active_is_weapon && body.shot_costs[index].is_some();
            self.set_button_enabled(button, available);
            if available {
                self.set_toggle(button, body.fire_mode == index);
            }
        }
        self.set_repeat_enabled(0, body.can_reload);
        // F5: the two arrows follow `sub_572D00`'s own gate — the storage's `+72` read as `== 1`,
        // NOT "is the body armed", which is what this port asserted before F5 and no recon backs.
        // `sub_56DE20` refuses both arms under the same test, so an enabled-but-dead arrow was the
        // only thing the old reading could produce.
        self.set_repeat_enabled(1, body.fast_access);
        self.set_repeat_enabled(2, body.fast_access);
        self.set_weapon(body.weapon_icon.as_deref(), &body.ammo_text);
        self.set_shot_costs(shot_cost_texts(
            body.shot_costs,
            body.current_mp,
            state.in_combat,
        ));
    }

    /// The message window's `message_box`, newest lines last — ≙ what `sub_56E350` accumulates in
    /// the original's own `textbox`. Written into the UNSLID overlay sheet ([`Self::message_text`]),
    /// which pins the lines to the box's bottom.
    fn set_messages(&mut self, lines: &[String]) {
        if let Some(widget) = self.message_text.widget_mut("message_box") {
            if let Body::TextBox(text_box) = &mut widget.body {
                text_box.style.text = lines.join("\n");
            }
        }
        // `message_control` is the extent column beside the pane; it belongs to `GameScreen`,
        // not to the window, and `sub_4657B0` is the only thing that lights it.
        if lines.is_empty() {
            self.set_state("message_control", 0);
        }
    }

    /// ≙ `GameScreen::onStaticEvent`, slot 42 (`sub_4657B0`, `0x4657B0`): what a click on a named
    /// widget means.
    ///
    /// The three blocks are the original's, in its order — the fourteen pairs by INDEX first, then
    /// the three repeatables (which also repaint themselves), then the three arms resolved by name.
    /// Anything else answers `None`, which is the function falling off its end.
    /// ≙ `sub_4BB100`'s `child.visible && child.enabled` gate: may this widget take the mouse and
    /// therefore raise an event at all?
    #[must_use]
    pub fn accepts_input(&self, name: &str) -> bool {
        self.screen
            .widget(name)
            .is_some_and(|widget| widget.visible && widget.enabled)
    }

    /// [`Self::on_static_event`] behind that gate — what a caller holding a [`HudHit::Widget`]
    /// wants.
    pub fn act(&mut self, name: &str, event: WidgetEvent) -> Option<HudAction> {
        if !self.accepts_input(name) {
            return None;
        }
        self.on_static_event(name, event)
    }

    pub fn on_static_event(&mut self, name: &str, event: WidgetEvent) -> Option<HudAction> {
        if let Some(button) = BUTTONS
            .iter()
            .position(|&(_, hot)| hot == name)
            .or_else(|| BUTTONS.iter().position(|&(base, _)| base == name))
        {
            if event == WidgetEvent::Press {
                return button_action(button);
            }
            return None;
        }
        if let Some(repeat) = REPEATS.iter().position(|&repeat| repeat == name) {
            match event {
                WidgetEvent::Press => self.set_state(name, 1),
                WidgetEvent::Click => {
                    self.set_state(name, 0);
                    return repeat_action(repeat);
                }
                WidgetEvent::Enter => self.set_state(name, 1),
                WidgetEvent::Leave => self.set_state(name, 0),
                WidgetEvent::AltPress => {}
            }
            return None;
        }
        match (name, event) {
            // The RIGHT-hand column (`GameScreen.txt`): the extent. `sub_4657B0` inlines
            // `sub_464BA0` (upper zone: one half-step towards fully drawn) / `sub_4647A0`
            // (lower zone: one half-step towards sunk) and lights the column's own picture.
            ("message_up", WidgetEvent::Press) => {
                self.set_state("message_control", 2);
                Some(HudAction::ExpandMessages)
            }
            ("message_down", WidgetEvent::Press) => {
                self.set_state("message_control", 1);
                Some(HudAction::CollapseMessages)
            }
            ("message_up" | "message_down", WidgetEvent::Click | WidgetEvent::Leave) => {
                self.set_state("message_control", 0);
                None
            }
            // The pane's OWN left-hand column (`MessageWindow.txt`): one-line text scroll,
            // `sub_465BD0` — textbox slot `+220` with step `1`, the pane's `message_scroll`
            // column lit through `sub_4BC060(2)`/`(1)`.
            ("message_scroll_up", WidgetEvent::Press | WidgetEvent::Enter) => {
                self.set_message_state("message_scroll", 2);
                Some(HudAction::ScrollMessagesUp)
            }
            ("message_scroll_down", WidgetEvent::Press | WidgetEvent::Enter) => {
                self.set_message_state("message_scroll", 1);
                Some(HudAction::ScrollMessagesDown)
            }
            (
                "message_scroll_up" | "message_scroll_down",
                WidgetEvent::Click | WidgetEvent::Leave,
            ) => {
                self.set_message_state("message_scroll", 0);
                None
            }
            ("weapon_icon", WidgetEvent::Press | WidgetEvent::AltPress) => {
                Some(HudAction::DescribeWeapon)
            }
            _ => None,
        }
    }

    /// Whether a device point lands on the interface at all, and on what.
    ///
    /// This is the answer `GameScene::handle_tactical_click` has been passing a literal `false` for
    /// since M5: a click the HUD swallows must never also move a body. The order is the original's
    /// z-order — the panels are children created AFTER the table's rows, so they lie on top and are
    /// tested first.
    #[must_use]
    pub fn hit_test(&self, x: i32, y: i32) -> Option<HudHit> {
        let (width, height) = self.size;
        // `GameScreen`'s own rows are asked FIRST. The pane's sheet is `230..630`
        // wide and the right-hand `message_control` column starts at `x=614`, so the column
        // OVERLAPS the pane's right edge — and in the original it is the column that wins: the
        // pane is a nested `Dialog` drawn under its parent's rows, and the mouse focus walks the
        // same order (the note on [`Self::draw`] has the picture). metal2 and `journal` sit on
        // that edge for the same reason.
        // ⚠️ `Widget::HitTest` (slot 8, `sub_4BAA50`) tests VISIBLE only — `enabled` is
        // `sub_4BB100`'s business, one level up, where it decides who may take the mouse FOCUS.
        // The two questions are genuinely different: this one has to answer yes for the opaque
        // `metal` frame (a `widget` row, born disabled — a click on the panel must not walk the
        // body behind it), while [`Self::act`] refuses that same widget.
        if let Some(widget) = self.screen.hit_test(x, y) {
            return Some(HudHit::Widget(widget.name.clone()));
        }
        if self.message_visible {
            let (mx, my) = Hud::panel_offset(Hud::panel_link(&self.message_window), width, height);
            // The sheet is drawn SHIFTED (the drawer's current height, see [`Self::draw`]) —
            // the arrows ride with it, so the hit test asks at the shifted place. The sheet
            // itself answers even where no visible widget does (its `message_box` never
            // draws): a panel swallows the click either way.
            let shift = MESSAGE_SHEET_HEIGHT - self.message_extent_px;
            let (local_x, local_y) = (x - mx, y - my - shift);
            if self.message_window.sheet.contains(local_x, local_y) {
                if let Some(widget) = self
                    .message_window
                    .hit_test(local_x, local_y)
                    .filter(|widget| widget.enabled)
                {
                    if matches!(
                        widget.name.as_str(),
                        "message_scroll_up" | "message_scroll_down"
                    ) {
                        return Some(HudHit::Widget(widget.name.clone()));
                    }
                }
                return Some(HudHit::MessageWindow);
            }
        }
        for index in 0..self.live_monitors {
            let Some(monitor) = self.monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(monitor), width, height);
            let (sx, sy) = self.monitor_offset(index);
            if monitor.hit_test(x - px - sx, y - py - sy).is_some() {
                return Some(HudHit::Monitor(index));
            }
        }
        // W5c: строки `VehicleMonitor` — поверх всего остального (панели пула — дети,
        // созданные ПОСЛЕ мониторов: тот же z-порядок, что у левой стопки).
        for index in 0..self.live_vehicle_monitors {
            let Some(panel) = self.vehicle_monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(panel), width, height);
            let (sx, sy) = self.vehicle_monitor_offset(index);
            if panel.hit_test(x - px - sx, y - py - sy).is_some() {
                return Some(HudHit::VehicleMonitor(index));
            }
        }
        None
    }

    /// Everything the HUD draws this frame, in the original's order.
    ///
    /// The pane's own sheet goes FIRST — under `GameScreen`'s rows. The
    /// shipped sheets overlap on purpose: the pane is `230..630` wide while `metal2` starts at
    /// `592` and the `message_control` column at `614`, and the ORIGINAL shows the column and the
    /// metal on top of the pane's edge (the live-run screenshot of 2026-09-23 has both plainly
    /// visible). This port drew the pane last, which is what put its sheet over the buttons.
    ///
    /// Live-run fix (same day): the pane is glued to the BOTTOM of the screen and grows
    /// UPWARDS — the sheet is drawn shifted DOWN by `height − extent`, so its top edge (the
    /// terminal's header) rides at `215 + shift` and everything below the visible strip is the
    /// sheet's own upper part, never a hole above the screen's bottom edge. The textbox does
    /// NOT slide: the original re-regions it every frame (`sub_467620`), which here is the
    /// unshifted [`Self::message_text`] overlay under the same clip, its lines pinned to the
    /// box's bottom (the textbox's own scroll-to-end). The extent itself animates at
    /// `144.96 px/s` in the scene (`sub_467620`'s own `this+100`); this draw is one frame of
    /// that flight.
    pub fn draw(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        let (width, height) = self.size;
        if self.message_visible {
            let (mx, my) = Hud::panel_offset(Hud::panel_link(&self.message_window), width, height);
            let (_, sheet_top, _, sheet_bottom) = self.message_window.sheet.bounds();
            // The drawer's current shift: fully drawn leaves the sheet at home, every lesser
            // extent rides it down so the visible strip still ends at the screen's bottom.
            let shift = MESSAGE_SHEET_HEIGHT - self.message_extent_px;
            let strip = [
                clip[0],
                (sheet_top + my + shift).max(clip[1]),
                clip[2],
                (sheet_bottom + my).min(clip[3]),
            ];
            builder.screen_at(&self.message_window, mx, my + shift, strip);
            builder.screen_at(&self.message_text, mx, my, strip);
        }
        builder.screen(&self.screen, clip);
        // `weapon_icon` is a `static` with NO state pictures at all (`static_states` is blank on
        // the shipped row): `sub_466B30` gives it its picture through `SetImage`, slot 19, and
        // centres it. Nothing in the table-driven walk covers that case, so it is drawn here —
        // safely last, because the four rows that follow it in the file (`ammo_desc` and the three
        // price texts) sit above and below its box and never overlap it.
        if let Some(icon) = self.screen.widget("weapon_icon") {
            if let (true, Some(picture)) = (icon.visible, icon.image.as_deref()) {
                let (left, top, right, bottom) = icon.region.bounds();
                builder.picture_centered(picture, [left, top, right, bottom], clip);
            }
        }
        for index in 0..self.live_monitors {
            let Some(monitor) = self.monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(monitor), width, height);
            let (sx, sy) = self.monitor_offset(index);
            builder.screen_at(monitor, px + sx, py + sy, clip);
        }
        // W5c: панели `vm0..vm5` — последними, поверх строк `GameScreen` (вложенные
        // диалоги рисуются после листа-хозяина; левая стопка выше — тот же порядок).
        for index in 0..self.live_vehicle_monitors {
            let Some(panel) = self.vehicle_monitors.get(index) else {
                continue;
            };
            let (px, py) = Hud::panel_offset(Hud::panel_link(panel), width, height);
            let (sx, sy) = self.vehicle_monitor_offset(index);
            builder.screen_at(panel, px + sx, py + sy, clip);
        }
    }

    /// Every picture and face the HUD and its panels name, for the loader.
    #[must_use]
    pub fn assets(&self) -> super::ui::ScreenAssets {
        let mut assets = super::ui::screen_assets(&self.screen);
        let panels = std::iter::once(&self.message_window)
            .chain(self.monitors.first())
            .chain(self.vehicle_monitors.first());
        for screen in panels {
            let more = super::ui::screen_assets(screen);
            assets.pictures.extend(more.pictures);
            assets.fonts.extend(more.fonts);
        }
        assets
    }

    /// The widget under a point, for a tooltip — `tip` is already the resolved string by then
    /// ([`crate::logic::interface::Screen::resolve_tips`]).
    #[must_use]
    pub fn tip_at(&self, x: i32, y: i32) -> Option<&str> {
        let widget: &Widget = self.screen.hit_test(x, y)?;
        widget.tip.as_deref().filter(|tip| !tip.is_empty())
    }
}
