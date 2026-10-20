//! Ввод экрана настроек: мышь, фокус, активация элементов, значения.

use super::*;

impl OptionsScreenView {
    /// Двигает мышь; `down` — ДЕРЖИТСЯ ли левая кнопка прямо сейчас.
    ///
    /// `down` — разница между кнопкой, которая кликает, и той, что не может: `Hotspot::on_mouse`
    /// пересчитывает состояние из `(inside, down)`, движение «кнопка отпущена» роняет нажатую
    /// кнопку в `Hover`, и отпускание ничего не запускает. Настоящая мышь дрожит на пиксель-два
    /// между нажатием и отпусканием: зашитое `false` убило бы КАЖДУЮ кнопку диалога в живой игре
    /// (тесты без движения зелёные). Позиция перетаскивания идёт через `Self::set_value`, как
    /// нажатие и отпускание: сеттер оригинала зовётся на КАЖДОЕ событие виджета, для пяти записей ⚡
    /// отдаёт значение движку (`logic::options::poke_engine`): гамма светлеет непрерывно, а не при
    /// отпускании; поэтому метод берёт реестр.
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
            // ≙ веткам A/B `sub_4BD3E0` и уходу `sub_4BD5F0` (отображение — у `scenes`).
            let fallback = config.flag(crate::core::config::HOVER_SOUNDS_KEY);
            for name in widget_mouse_sounds_with(
                &self.buttons[index].sounds,
                previous,
                inside,
                down,
                fallback,
            ) {
                self.widget_sounds.play(name);
            }
        }
        if redraw {
            OptionsOutcome::Redraw
        } else {
            OptionsOutcome::Idle
        }
    }

    /// Окно потеряло фокус при зажатой кнопке: заканчивает любое перетаскивание и даёт каждой кнопке покинуть нажатую картинку — как движение с отпущенной кнопкой.
    ///
    /// Без этого Alt-Tab посреди клика оставляет виджет нарисованным нажатым навсегда: отпускание, которое сняло бы его, достаётся окну, взявшему фокус. Перетаскивание отбрасывается, а не фиксируется: значение, заданное на нажатии, остаётся, а позиция, на которой игрок не отпускал, не пишется.
    pub fn on_focus_lost(&mut self, x: i32, y: i32, config: &SystemConfig) -> OptionsOutcome {
        self.dragging = None;
        self.on_mouse_move(x, y, false, config)
    }

    /// Нажатие мыши сейчас — см. [`Self::on_mouse_down_at`].
    pub fn on_mouse_down(&mut self, x: i32, y: i32, config: &mut SystemConfig) -> OptionsOutcome {
        self.on_mouse_down_at(x, y, config, std::time::Instant::now())
    }

    /// Нажатие мыши в момент `at` (момент нужен двойному щелчку): контрол под курсором побеждает кнопку (в поставочных таблицах они не перекрываются, а контролы принадлежат странице, нарисованной поверх кадра).
    ///
    /// {ВЫВ ПОРТА} флажок переключается ЗДЕСЬ, на нажатии. Разведка прочла обработчик (`sub_47F930` и соседи: `setState(state == 0)`, затем новое состояние уходит в обёртку), но не прочла, какой край мыши поднимает событие виджета.
    pub fn on_mouse_down_at(
        &mut self,
        x: i32,
        y: i32,
        config: &mut SystemConfig,
        at: std::time::Instant,
    ) -> OptionsOutcome {
        // ≙ `CMouse` (`sub_4AD130`): двойной щелчок различается на КАЖДОМ нажатии левой, где бы оно ни было.
        let double = self.double_click.press(at, x, y);
        if let Some(index) = self.hit_control(x, y) {
            let rec = self.controls[index].rec;
            match SETTINGS[rec].control {
                Control::Check => {
                    // `setState(*(widget+76) == 0)` — простое обращение текущего состояния.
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
        // Панель сейвов получает мышь, только когда курсор над её листом ({ДИЗ} `sub_4BB100` отдаёт событие ребёнку под курсором): слот 33 `sub_47FC90` — нажатие → `vt[1]` стратегии, двойной → `vt[2]`.
        if self.active == Panel::SaveLoad && self.save_load.contains(self.save_load_origin, x, y) {
            return match self.save_load.on_press(x, y, double) {
                PanelEffect::Execute => self.execute_save_load(),
                PanelEffect::Redraw => OptionsOutcome::Redraw,
                PanelEffect::None => OptionsOutcome::Idle,
            };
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
            let fallback = config.flag(crate::core::config::HOVER_SOUNDS_KEY);
            for name in widget_mouse_sounds_with(
                &self.buttons[index].sounds,
                previous,
                inside,
                true,
                fallback,
            ) {
                self.widget_sounds.play(name);
            }
        }
        if redraw {
            OptionsOutcome::Redraw
        } else {
            OptionsOutcome::Idle
        }
    }

    /// Отпускание мыши: заканчивает перетаскивание и запускает не более одной кнопки.
    pub fn on_mouse_up(&mut self, x: i32, y: i32, config: &mut SystemConfig) -> OptionsOutcome {
        let dragged = self.dragging.take();
        if let Some(index) = dragged {
            // Позиция отпускания фиксируется через обёртку: само перетаскивание двигало только рисуемую рукоять (см. `on_mouse_move`).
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
            // `Hotspot::on_release` поднимает `redraw` безусловно, поэтому настоящее изменение меряется по самому состоянию — иначе каждое отпускание где угодно перерисовывало бы экран.
            let before = self.buttons[index].hotspot.state;
            let effects = self.buttons[index].hotspot.on_release(x, y);
            redraw |= self.buttons[index].hotspot.state != before;
            if effects.play_click {
                // ≙ ветка C `sub_4BD3E0`: клик играет слот normal (у поставочных опций колонка пуста — тишина, это данные).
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

    /// `OptionsScreen::onWidget` (`sub_47EFE0`, слот 41), ограниченный кнопками, которые рисует порт.
    pub(super) fn activate(
        &mut self,
        name: &'static str,
        config: &mut SystemConfig,
    ) -> OptionsOutcome {
        // {ДИЗ} `sub_47EFE0`, первый блок: любой виджет, кроме `ok`, при поднятой панели сейвов прячет поле правки БЕЗ записи текста (флаг стратегии не трогает).
        if name != "ok" && self.active == Panel::SaveLoad {
            self.save_load.close_edit();
        }
        match name {
            // `ok` панели сейвов ≙ `sub_47FA60`: исполнить стратегию над выбранной строкой (видимое поле правки сперва отдаёт текст, `sub_47E850`).
            "ok" if self.active == Panel::SaveLoad => self.execute_save_load(),
            // `sub_4811A0` = Apply, кончающийся `sub_48F120(1)`: в файл уходит ВЕСЬ реестр, каждый зарегистрированный ключ, а не только тронутые. Отказ записи сообщается и глушится — каталог профиля только для чтения не должен убивать игру.
            "ok" => {
                // Режим 2 сюда не доходит: его активная панель — всегда `SaveLoad`, и `ok` уходит в первый рычаг этого match (выбор слота → [`OptionsOutcome::LoadSlot`]): «ok режима 2 грузит». Реестр настроек на панели сейвов не применяется и не пишется.
                self.wrapper.apply(config);
                if let Err(error) = crate::core::config_sync::save_registry(config) {
                    eprintln!("kdrport: could not write system.cfg ({error})");
                }
                match self.mode {
                    OptionsMode::Options => OptionsOutcome::Close,
                    // В режиме 1 `ok` применяет и возвращает на страницу подсказки. (Режим 2 вышел выше — применять ему нечего.)
                    OptionsMode::InGame => {
                        self.active = Panel::Tip;
                        OptionsOutcome::Redraw
                    }
                    // Недостижимо: LoadOnly обслужен первым рычагом (панель сейвов).
                    OptionsMode::LoadOnly => OptionsOutcome::Redraw,
                }
            }
            // `save`/`load` (коды +124/+128 ≙ `sub_4809B0` `setStrategy(1)`/`(2)`) открывают панель `SaveLoad` в своей стратегии. Хост на исходе [`OptionsOutcome::SaveLoadOpened`] перечитывает строки слотов — файлы могли измениться с прошлого показа.
            // ≙ `sub_4809B0(1)`/`(2)`: новая стратегия, выбор строки прежний; панель видна и берёт клавиатуру (`sub_4BB4E0(1, SaveLoad)`).
            "save" | "load" if self.mode == OptionsMode::InGame => {
                self.active = Panel::SaveLoad;
                self.save_load.error = None;
                self.save_load.set_strategy(if name == "save" {
                    SaveLoadStrategy::Save
                } else {
                    SaveLoadStrategy::Load
                });
                OptionsOutcome::SaveLoadOpened
            }
            // `sub_4800C0` = Revert, затем четыре пересинхронизации вкладок. БЕЗ записи файла: возвращённые значения лежат в реестре и уедут при следующей записи.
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
                    // Режим 2 закрывается БЕЗ пересинхронизации: на экране нет вкладки, которую синхронизировать.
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
            // `back` (+120) — это сразу `controller->slot1()`: диалог закончен.
            "back" => OptionsOutcome::Close,
            // `exit` (+116): сначала спросить `mm_exitfromgame` (`sub_47A9C0`), и только «да» пишет `OptionsScreen+160 = 1` и сносит уровень. Вопрос — дело ХОСТА: здесь блокировать нельзя.
            "exit" => OptionsOutcome::ConfirmExit,
            // `save`/`load` нужны панель `SaveLoad` и сейвы, а у порта нет ни того, ни другого. Они остаются ВИДИМЫМИ (режим 1 их показывает, а скрытие было бы вторым расхождением) и инертными; ответ `Close` молча превратил бы их в `back`.
            _ => OptionsOutcome::Idle,
        }
    }

    /// ≙ `sub_47FA60`: исполнить стратегию над выбранной строкой. Отказ (`sub_47E850`: пустое имя, нетронутая быстрая строка) молчит.
    pub(super) fn execute_save_load(&mut self) -> OptionsOutcome {
        if self.save_load.prepare_execute().is_none() {
            return OptionsOutcome::Redraw;
        }
        let slot = SAVE_SLOTS[self.save_load.selected];
        match self.save_load.strategy {
            SaveLoadStrategy::Save => OptionsOutcome::SaveSlot(slot),
            SaveLoadStrategy::Load => OptionsOutcome::LoadSlot(slot),
        }
    }

    /// Клавиша. Действуют только ОТПУСКАНИЯ и только при видимой панели сейвов: {ДИЗ} `sub_47FC00` и поле правки `sub_460BE0` читают массив отпусканий `0x70DB88`; клавиатуру панель получает, когда она видна (`sub_4BAD60` проверяет видимость, `sub_47EFE0`/`sub_4807E0` отдают ей фокус). Остальные панели диалога клавиш не читают (`OptionsScreen` слот 34 = `sub_4DC160`, `return 1`).
    pub fn on_key(&mut self, code: KeyCode, state: UiElementState) -> OptionsOutcome {
        if self.active != Panel::SaveLoad || state != UiElementState::Released {
            return OptionsOutcome::Idle;
        }
        match self.save_load.on_key_release(code) {
            PanelEffect::Execute => self.execute_save_load(),
            PanelEffect::Redraw => OptionsOutcome::Redraw,
            PanelEffect::None => OptionsOutcome::Idle,
        }
    }

    /// Записывает запись и отражает в [`Self::values`] значение, которым ВИДЖЕТ в итоге владеет: `OptionsWrapper::set` квантует, поэтому рисуемая позиция — квантованная.
    ///
    /// `config` здесь ОБЩИЙ намеренно: сеттер виджета читает реестр (для резервной копии записей ⚡) и никогда его не пишет; пишут только `ok`/`cancel`. Общая ссылка делает это проверяемым компилятором фактом и с этой стороны вызова.
    pub(super) fn set_value(&mut self, rec: usize, value: f32, config: &SystemConfig) {
        self.wrapper.set(rec, value, config);
        self.values[rec] = self.wrapper.value(rec);
    }

    /// {ВЫВОД ПОРТА, не доказано} пиксель → значение ползунка.
    ///
    /// Разведка прочла обратное направление с дизассемблера (`0x4BDA1E mulss xmm0,[edi+0x40]; cvttss2si` — пиксельное смещение рукояти равно `trunc(width * value)`), а ОБРАТНОЕ отметила как нерешённое. Здесь догадка порта: линейное отображение прямоугольника на `[0,1]`, с зажимом, затем привязка к шагу самой записи (`sub_4BD980`; шаг — зашитый в [`SETTINGS`], а НЕ мёртвая колонка `slide_step` из `.txt`).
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

    /// `true`, пока хотспот какой-нибудь кнопки в [`HotspotState::Pressed`]. Активная вкладка НЕ считается: она лишь РИСУЕТСЯ нажатой ([`Self::draw_state`]), её хотспот — нет.
    #[cfg(test)]
    pub(crate) fn any_button_held(&self) -> bool {
        self.buttons
            .iter()
            .any(|button| button.hotspot.state == HotspotState::Pressed)
    }

    /// Контрол под курсором, ищется только на реально видимой странице.
    pub(super) fn hit_control(&self, x: i32, y: i32) -> Option<usize> {
        let tab = self.active.tab()?;
        self.controls
            .iter()
            .position(|control| SETTINGS[control.rec].tab == tab && control.rect.contains(x, y))
    }
}

/// Выбор картинки [`Hotspot::image`], вынесенный, чтобы [`OptionsScreenView::draw_state`] мог переопределить состояние активной вкладки, не мутируя хотспот.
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
