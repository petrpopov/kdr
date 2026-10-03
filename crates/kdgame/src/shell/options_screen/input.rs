//! Ввод экрана настроек: мышь, фокус, активация элементов, значения.

use super::*;

impl OptionsScreenView {
    /// Move the mouse, with `down` telling whether the left button is HELD right now.
    ///
    /// ⛔ `down` is not a convenience: it is the difference between a button that clicks and one
    /// that cannot. `Hotspot::on_mouse` recomputes the whole state from `(inside, down)`, so a move
    /// reported as "button up" drops a pressed button back to `Hover` and the following release
    /// fires nothing. A real mouse always jitters a pixel or two between press and release, so a
    /// hard-coded `false` here made EVERY button in this dialog dead in the live game while every
    /// test — which presses and releases without moving — stayed green.
    ///
    /// An intermediate drag position goes through [`Self::set_value`], exactly like the press and
    /// the release — the original's setter is called on EVERY widget event, and for the five ⚡
    /// records that setter also hands the value to the engine, which is why a player dragging the
    /// gamma slider there watches the screen brighten continuously rather than in one step when the
    /// button comes up.
    ///
    /// ⛔ This is why the method takes a registry at all. It used to move the DRAWN knob only, and
    /// the omission was documented here as unobservable — true only for as long as the port had no
    /// engine half to poke. It has one now (`logic::options::poke_engine`), so staging on the press
    /// and the release alone would show up on screen as gamma that jumps when the mouse is released.
    pub fn on_mouse_move(
        &mut self,
        x: i32,
        y: i32,
        down: bool,
        config: &SystemConfig,
    ) -> OptionsOutcome {
        if let Some(index) = self.dragging {
            let rec = self.controls[index].rec;
            let value = self.pixel_to_value(index, x);
            self.set_value(rec, value, config);
            return OptionsOutcome::Redraw;
        }
        let mut redraw = false;
        for index in 0..self.buttons.len() {
            if !button_visible(self.mode, self.active, self.buttons[index].name) {
                continue;
            }
            let previous = self.buttons[index].hotspot.state;
            let inside = self.buttons[index].hotspot.rect.contains(x, y);
            redraw |= self.buttons[index].hotspot.on_mouse(x, y, down).redraw;
            // W2 ≙ веткам A/B `sub_4BD3E0` и уходу `sub_4BD5F0` (маппинг — у `scenes`).
            for name in widget_mouse_sounds(&self.buttons[index].sounds, previous, inside, down) {
                self.widget_sounds.play(name);
            }
        }
        if redraw {
            OptionsOutcome::Redraw
        } else {
            OptionsOutcome::Idle
        }
    }

    /// The window lost focus while the button was held: end any drag and let every button leave its
    /// pressed picture, exactly as a move with the button up would.
    ///
    /// Without this an Alt-Tab in mid-click leaves the widget drawn pressed forever — the release
    /// that would have cleared it is delivered to whatever window took the focus. The drag is
    /// dropped rather than committed: the value staged on the press stays, and no position the
    /// player never released on is written.
    pub fn on_focus_lost(&mut self, x: i32, y: i32, config: &SystemConfig) -> OptionsOutcome {
        self.dragging = None;
        self.on_mouse_move(x, y, false, config)
    }

    /// W2, диагностический шов: последние блоки `interface.seng`, запущенные кнопками
    /// диалога, в порядке запуска — тот же договор, что у `GameScene::debug_ui_log` (W1).
    #[must_use]
    pub fn debug_widget_sounds_log(&self) -> &[String] {
        self.widget_sounds.played_log()
    }

    /// Press the mouse: a control under the cursor wins over a button (they never overlap in the
    /// shipped tables, and the controls belong to the page drawn on top of the frame).
    ///
    /// ⚠️ **[ВЫВОД ПОРТА]** a checkbox flips HERE, on the press. The recon read the handler
    /// (`sub_47F930` & co.: `setState(state == 0)` then push the new state into the wrapper) but not
    /// which mouse edge raises the widget event.
    pub fn on_mouse_down(&mut self, x: i32, y: i32, config: &mut SystemConfig) -> OptionsOutcome {
        if let Some(index) = self.hit_control(x, y) {
            let rec = self.controls[index].rec;
            match SETTINGS[rec].control {
                Control::Check => {
                    // `setState(*(widget+76) == 0)` -- a plain inversion of the current state.
                    let flipped = if self.values[rec] == 0.0 { 1.0 } else { 0.0 };
                    self.set_value(rec, flipped, &*config);
                }
                Control::Slider { .. } => {
                    self.dragging = Some(index);
                    let value = self.pixel_to_value(index, x);
                    self.set_value(rec, value, &*config);
                }
            }
            return OptionsOutcome::Redraw;
        }
        // Строка списка сейвов — выбор слота (и снятие отказа).
        // Срабатывает только при ОТЖАТОЙ кнопке мыши — выбор, а не перетаскивание.
        if self.active == Panel::SaveLoad {
            if let Some(index) = self.save_load.hit_row(x, y) {
                self.save_load.selected = Some(SAVE_SLOTS[index]);
                self.save_load.error = None;
                return OptionsOutcome::Redraw;
            }
        }
        let mut redraw = false;
        for index in 0..self.buttons.len() {
            if !button_visible(self.mode, self.active, self.buttons[index].name) {
                continue;
            }
            let previous = self.buttons[index].hotspot.state;
            let inside = self.buttons[index].hotspot.rect.contains(x, y);
            let effects = self.buttons[index].hotspot.on_mouse(x, y, true);
            redraw |= effects.redraw;
            for name in widget_mouse_sounds(&self.buttons[index].sounds, previous, inside, true) {
                self.widget_sounds.play(name);
            }
        }
        if redraw {
            OptionsOutcome::Redraw
        } else {
            OptionsOutcome::Idle
        }
    }

    /// Release the mouse: ends a drag, and fires at most one button.
    pub fn on_mouse_up(&mut self, x: i32, y: i32, config: &mut SystemConfig) -> OptionsOutcome {
        let dragged = self.dragging.take();
        if let Some(index) = dragged {
            // Commit the release position through the wrapper: the drag itself only moved the
            // drawn knob (see `on_mouse_move`).
            let rec = self.controls[index].rec;
            let value = self.pixel_to_value(index, x);
            self.set_value(rec, value, &*config);
        }
        let mut fired: Option<&'static str> = None;
        let mut redraw = dragged.is_some();
        for index in 0..self.buttons.len() {
            if !button_visible(self.mode, self.active, self.buttons[index].name) {
                continue;
            }
            // `Hotspot::on_release` raises `redraw` unconditionally, so a real change is measured
            // from the state itself -- otherwise every release anywhere on screen would repaint.
            let before = self.buttons[index].hotspot.state;
            let effects = self.buttons[index].hotspot.on_release(x, y);
            redraw |= self.buttons[index].hotspot.state != before;
            if effects.play_click {
                // W2 ≙ ветка C `sub_4BD3E0`: клик играет слот normal (у шипнутых опций
                // колонка пуста — тишина, это данные).
                if let Some(name) = widget_release_sound(&self.buttons[index].sounds, true) {
                    self.widget_sounds.play(name);
                }
            }
            if effects.fire {
                fired = Some(self.buttons[index].name);
            }
        }
        match fired {
            Some(name) => self.activate(name, config),
            None if redraw => OptionsOutcome::Redraw,
            None => OptionsOutcome::Idle,
        }
    }

    /// `OptionsScreen::onWidget` (`sub_47EFE0`, slot 41), restricted to the buttons this port draws.
    pub(super) fn activate(
        &mut self,
        name: &'static str,
        config: &mut SystemConfig,
    ) -> OptionsOutcome {
        match name {
            // `ok` панели сейвов ≙ `sub_47FA60` — исполнить стратегию
            // с выбранным слотом. Выбора нет — отказ (≙ `sub_47E850`, «пустое имя → отказ»;
            // текст его отказа не снят, порт пишет свой и рисует его на панели).
            "ok" if self.active == Panel::SaveLoad => {
                return match self.save_load.selected {
                    None => {
                        self.save_load.error = Some(String::from("Слот не выбран."));
                        OptionsOutcome::Redraw
                    }
                    Some(slot) => match self.save_load.strategy {
                        SaveLoadStrategy::Save => OptionsOutcome::SaveSlot(slot),
                        SaveLoadStrategy::Load => OptionsOutcome::LoadSlot(slot),
                    },
                };
            }
            // `sub_4811A0` = Apply, ending in `sub_48F120(1)`: the WHOLE registry goes to the file,
            // every registered key, not only the touched ones. A write failure is reported and
            // swallowed -- a read-only profile directory must not kill the game.
            "ok" => {
                // ⛔ Режим 2 сюда не доходит: его активная панель — всегда `SaveLoad`, и `ok`
                // уходит в первый рычаг этого match (выбор слота → [`OptionsOutcome::LoadSlot`]),
                // как и вело KDR-71 «ok режима 2 грузит». Реестр настроек на панели сейвов
                // не применяется и не пишется.
                self.wrapper.apply(config);
                if let Err(error) = config.save() {
                    eprintln!("kdr: could not write system.cfg ({error})");
                }
                match self.mode {
                    OptionsMode::Options => OptionsOutcome::Close,
                    // §5.3: in mode 1 `ok` applies and drops back to the tip page.
                    // (Режим 2 вышел выше — применять ему нечего.)
                    OptionsMode::InGame => {
                        self.active = Panel::Tip;
                        OptionsOutcome::Redraw
                    }
                    // Недостижимо: LoadOnly обслужен первым рычагом (панель сейвов).
                    OptionsMode::LoadOnly => OptionsOutcome::Redraw,
                }
            }
            // `save`/`load` (коды +124/+128 ≙ `sub_4809B0`
            // `setStrategy(1)`/`(2)`) открывают панель `SaveLoad` в своей стратегии. Хост на
            // исходе [`OptionsOutcome::SaveLoadOpened`] перечитывает строки слотов — файлы
            // могли измениться с прошлого показа.
            "save" if self.mode == OptionsMode::InGame => {
                self.active = Panel::SaveLoad;
                self.save_load.strategy = SaveLoadStrategy::Save;
                self.save_load.error = None;
                OptionsOutcome::SaveLoadOpened
            }
            "load" if self.mode == OptionsMode::InGame => {
                self.active = Panel::SaveLoad;
                self.save_load.strategy = SaveLoadStrategy::Load;
                self.save_load.error = None;
                OptionsOutcome::SaveLoadOpened
            }
            // `sub_4800C0` = Revert, then the four tab resynchronizations. NO file write: the
            // reverted values sit in the registry and ride out on the next write.
            "cancel" => {
                self.wrapper.revert(config);
                match self.mode {
                    OptionsMode::Options => {
                        self.resync(config);
                        OptionsOutcome::Close
                    }
                    OptionsMode::InGame => {
                        self.resync(config);
                        self.active = Panel::Tip;
                        OptionsOutcome::Redraw
                    }
                    // §4: mode 2 closes WITHOUT resynchronizing -- there is no tab on screen to
                    // resynchronize.
                    OptionsMode::LoadOnly => OptionsOutcome::Close,
                }
            }
            "video" | "audio" | "system" | "camera" => {
                self.active = match name {
                    "video" => Panel::Video,
                    "audio" => Panel::Audio,
                    "system" => Panel::System,
                    _ => Panel::Camera,
                };
                OptionsOutcome::Redraw
            }
            // `back` (+120) is `controller->slot1()` outright (§5.1) -- the dialog is done.
            "back" => OptionsOutcome::Close,
            // `exit` (+116): ask `mm_exitfromgame` first (`sub_47A9C0`), and only a yes writes
            // `OptionsScreen+160 = 1` and tears the level down (§5.2). The question is the HOST's
            // to run -- it cannot block here.
            "exit" => OptionsOutcome::ConfirmExit,
            // `save`/`load` need the `SaveLoad` panel and save games, and this port has neither.
            // They stay VISIBLE (mode 1 shows them, and hiding them would be a second divergence)
            // and inert; answering `Close` would silently turn them into `back`.
            _ => OptionsOutcome::Idle,
        }
    }

    /// Stage a record and mirror the value the WIDGET ends up holding into [`Self::values`] --
    /// `OptionsWrapper::set` quantizes, so the drawn position is the quantized one.
    ///
    /// ⛔ `config` is SHARED here on purpose: a widget setter reads the registry (for the ⚡
    /// records' backup) and never writes it. Only `ok`/`cancel` write. Keeping the reference
    /// shared makes that a compiler-checked fact on this side of the call too.
    pub(super) fn set_value(&mut self, rec: usize, value: f32, config: &SystemConfig) {
        self.wrapper.set(rec, value, config);
        self.values[rec] = self.wrapper.value(rec);
    }

    /// ⚠️ **[ВЫВОД ПОРТА, не доказано]** pixel → slider value.
    ///
    /// The recon read the other direction out of the disassembler (`0x4BDA1E mulss xmm0,[edi+0x40];
    /// cvttss2si` — the knob's pixel offset is `trunc(width * value)`) and marked the INVERSE
    /// UNRESOLVED. This is the port's guess at it: a linear map of the rectangle onto `[0,1]`,
    /// clamped, then snapped by the record's own step (`sub_4BD980`, whose step is the hard-coded
    /// one in [`SETTINGS`] and NOT the dead `slide_step` column of the `.txt`).
    pub(super) fn pixel_to_value(&self, index: usize, x: i32) -> f32 {
        let rect = self.controls[index].rect;
        let width = rect.w();
        if width <= 0 {
            return 0.0;
        }
        let raw = (x - rect.l) as f32 / width as f32;
        let clamped = raw.clamp(0.0, 1.0);
        options::quantize(clamped, SETTINGS[self.controls[index].rec].step())
    }

    /// `true` while some button's hotspot sits in [`HotspotState::Pressed`]. The active tab is NOT
    /// counted: it only DRAWS pressed ([`Self::draw_state`]), its hotspot is not.
    #[cfg(test)]
    pub(crate) fn any_button_held(&self) -> bool {
        self.buttons
            .iter()
            .any(|button| button.hotspot.state == HotspotState::Pressed)
    }

    /// The control under the cursor, searched only on the page that is actually visible.
    pub(super) fn hit_control(&self, x: i32, y: i32) -> Option<usize> {
        let tab = self.active.tab()?;
        self.controls
            .iter()
            .position(|control| SETTINGS[control.rec].tab == tab && control.rect.contains(x, y))
    }
}

/// [`Hotspot::image`]'s picker, spelled out so [`OptionsScreenView::draw_state`] can override the
/// state for the active tab without mutating the hotspot.
pub(super) fn pick(images: &HotspotImages, state: HotspotState) -> Option<&Canvas> {
    match state {
        HotspotState::Normal => images.normal.as_ref(),
        HotspotState::Hover => images.selected.as_ref().or(images.normal.as_ref()),
        HotspotState::Pressed => images
            .pressed
            .as_ref()
            .or(images.selected.as_ref())
            .or(images.normal.as_ref()),
        HotspotState::Disabled => images.disabled.as_ref().or(images.normal.as_ref()),
    }
}
