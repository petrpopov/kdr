//! Реализация `GpuScene` для `GameScene` (тик, события, отрисовка) и диагностическая сцена.

use crate::level::scene::*;

impl GameScene {
    /// Диагностический снимок, не потребляет бросков.
    #[doc(hidden)]
    pub fn debug_perf_rng(&self) -> (u32, u32) {
        self.world.rng.states()
    }

    /// Тактическая форма уже доступна игроку после входа.
    #[doc(hidden)]
    pub fn debug_perf_controllable(&self) -> bool {
        !self.level_frame_hidden()
            && !self.game_form_under_modal()
            && self.ui.screens.current_name().is_none()
            && !self.console_open()
            && self.navigation.flag_desc.is_none()
            && self.journal.question.is_none()
            && self.journal.editor.is_none()
            && !self.player_input_locked()
            && !self.game_form_held_by_script()
    }
}

impl GpuScene for GameScene {
    fn tick(&mut self, dt: Duration, ctx: &mut SceneCtx) -> SceneCmd {
        // Номер тика растёт на КАЖДЫЙ кадр логики, до ранних выходов: ось времени для событий и снимков.
        self.bus.trace_tick += 1;
        // YOLO «отмена хода»: акт сценария, прошедший между нажатиями, запечатывает отмену.
        self.watch_move_undo_seals();
        // YOLO «группа отряда»: выбывшие уходят из группы.
        self.prune_squad_group();
        // Отладочный порт (`-debugport`): ответы между кадрами, до логики этого кадра — состояние целое. Без порта — пустой вызов.
        self.serve_debug_port();
        if let Some(error) = self.world.gpu_error.take() {
            self.input.captured = false;
            return SceneCmd::Switch(Self::diagnostic_node(
                self.level.assets.clone(),
                format!("level {:?} GPU error: {error}", self.level.name),
                self.level.system_config.clone(),
            ));
        }
        // ≙ ветка вложенного цикла `sub_46BCE0`: пока сюжетный ролик на экране, кадровая функция уровня не выполняется вовсе
        // (цикл оригинала живёт внутри start-вызова акта). Тикается только плёнка; доиграла — оверлей снимается, тема возвращается,
        // этот же кадр идёт обычной веткой. Выше ветки конца игры: `movie(add_final)` поднимается ДО `wingame`, встать должен весь уровень.
        if self.shell.movie.is_some() {
            // У ролика своя клавиша пропуска: промотка катсцены на нём кончается, звук ролику нужен.
            self.stop_cutscene_skip("a film started");
        }
        if let Some(film) = self.shell.movie.as_mut() {
            film.tick(dt, ctx);
            if film.is_done() {
                self.shell.movie = None;
                // Ролик перед заглушкой ([`super::transit_map`]) кончился — уходим сразу, без кадра старой карты и без её темы.
                if let Some(departure) = self.shell.transit_departure.take() {
                    return self.depart_after_transit_film(departure, ctx.present.as_deref_mut());
                }
                self.resume_level_theme();
            } else {
                self.update_listener();
                self.audio.sound.reap();
                return SceneCmd::Redraw;
            }
        }
        // ≙ шаг насоса форм `sub_46B900` (`{ДИЗ 0x46BA90}`, раньше ветки игры): экран загрузки, догрузивший этот уровень, снимается на третьем кадре ([`LoadingHold`](crate::shell::loading_screen::LoadingHold)). Ниже плёнки: вложенный цикл ролика насос форм не крутит.
        // Выше конца игры, меню и паузы отладочного порта: насос форм оригинала идёт при любом из них, логика под экраном — тоже (он только закрывает картинку).
        self.advance_loading_hold();
        // Настройки, изменённые внутриигровым меню, доезжают до этого уровня.
        // ⛔ Выше паузы (`self.shell.options.is_some()`): ползунок гаммы обязан светлить картинку во время таскания (`sub_4ACDA0` грузит рампу в железо на каждом изменении виджета).
        self.refresh_live_settings();
        // ≙ ветка ФЛАГА конца игры в `sub_46B900` (`[ДИЗ 0x46bb16, 0x46bb1c: call 0x5c37f0,
        // 0x46bb21, 0x46bb2c]`): флаг поднят — `sub_402CF0` не зовётся при любом состоянии окна (у
        // оригинала мертво всё из `sub_402CF0`); остаются рендер, очистка звука и тик очереди актов
        // (`{ДИЗ 0x46bb2c: call 0x5c2060; 0x46bb33; 0x46bb35: call 0x5c2750}`). Отсюда `cancel`
        // режима 2; выше паузы меню и камеры.
        // YOLO «Промотка катсцен»: до логики кадра и до ветки конца игры (там промотка снимается) — закрыть реплику, которую открыл прошлый кадр, или снять промотку после конца катсцены.
        self.pump_cutscene_skip(dt.as_secs_f32());
        if self.shell.game_ended.is_some() {
            self.pump_campaign(dt.as_secs_f32());
            self.update_listener();
            self.audio.sound.reap();
            // Победный снос — здесь: ветка флага не доходит до хвоста тика, а `wingame` зовёт `end_game` из `pump_campaign` этой ветки.
            if let Some(command) = self.serve_pending_shell_menu() {
                return command;
            }
            return SceneCmd::Redraw;
        }
        let pose_before = self.rig.camera.pose();
        self.drive_camera_input(dt.as_secs_f32());
        // Полёт выдвижения ленты (`sub_467620`, 144.96 px/s) и hover-скролл левых стрелок (код `4` в `sub_465BD0`); сразу за вводом камеры.
        self.message_drawer_tick(dt.as_secs_f32());
        self.message_arrow_tick(dt.as_secs_f32());
        self.tick_scroll_hold(dt.as_secs_f32());
        self.tick_ground_hold(dt.as_secs_f32());
        // Один кадр полёта фокуса — 0.2 с `Cameraman::MoveTo`. После `Camera::update`: нажатая `WASDQE` уже отменила полёт, а отменённый не должен получить кадр.
        self.rig.camera.advance_flight(dt.as_secs_f32());
        // Пролёт по ключам `.cameras` (`camspline`) — тот же кадр оператора.
        self.rig.camera.advance_spline(dt.as_secs_f32());
        // Начальный ход камеры, один раз, на первом кадре с отрядом (гипотеза — см. `Self::squad_introduced`).
        if !self.world.squad_introduced {
            if let Some(position) = self.entry_focus_position() {
                self.center_camera_on_body(position);
                self.world.squad_introduced = true;
            }
        }
        // A4/A5: повернуть орбиту на то, на что смотрит вид, и держать вид внутри карты.
        self.settle_camera();
        if self.rig.camera.pose() != pose_before {
            // Камера под неподвижным курсором тоже инвалидирует `Self::cursor_pick` (см. `Self::cursor_pick_dirty`).
            self.cursor.pick_dirty = true;
        }
        // Часы уровня двигает реальное время (`dword_70D960 += elapsed`); `set_clock_seconds` — для
        // тестов. ≙ `FormMgr::pump` (`sub_54F6E0`): пока форма PENDING (меню), ветка тика игровой
        // формы (`cur->vt[2](out)`, `sub_569F30`) не берётся и наверх уходит `0` — это и есть
        // пауза. ОТСТУПЛЕНИЕ 1: камера идёт выше паузы (у оригинала внутри `sub_569F30`,
        // замерзает); мир под рамкой 471×420 живой (`OptionsScreen` кадр не чистит). ОТСТУПЛЕНИЕ 2:
        // `update_listener`/`sound.reap` идут: при открытии меню
        // `sub_522510`/`sub_522520`/`sub_522560` не зовутся.
        if self.shell.options.is_some() {
            self.update_listener();
            self.audio.sound.reap();
            return SceneCmd::Redraw;
        }
        // «Помощник» (КДР 1.8): окно — вложенный модальный цикл `sub_4BA970` (`sub_48C4B0`), кадр уровня внутри него не идёт; мир стоит, пока окно открыто. Камера выше — то же отступление, что у меню.
        if self.helper_ui.window.is_some() {
            self.update_listener();
            self.audio.sound.reap();
            return SceneCmd::Redraw;
        }
        // Пауза отладочного порта (`pause`/`step`): кадр логики не идёт, камера и рисование живут, как под меню выше.
        if !crate::core::debug_port::logic_gate() {
            self.update_listener();
            self.audio.sound.reap();
            return SceneCmd::Redraw;
        }
        self.advance_level_frame(dt);
        // YOLO «автосейв при смене карты» после перехода по скрипту: ждёт, пока игрок снова может действовать.
        self.pump_pending_autosave();
        // Отложенная смена сцены на форму меню ([`ShellState::pending_menu`]): `wingame` просит `off_6F28AC` = `CreditsMenu` ([`Self::end_game`]), но из тика очереди сцену не заменить (контракт §6).
        if let Some(command) = self.serve_pending_shell_menu() {
            return command;
        }
        // `level(X)` во время очереди актов на ЭТОЙ сцене паркуется (`Self::pending_level_change`) и исполняется в самом конце кадра, где сцене можно заменить себя. `take()` — чтобы не грузить сломанное назначение каждый кадр.
        if let Some(destination) = self.shell.pending_level_change.take() {
            return self.go_to_named_level(&destination, ctx.present.as_deref_mut());
        }
        // Победный снос уровня: `wingame` просит `off_6F28AC` = `CreditsMenu` ([`Self::end_game`]), из тика очереди сцену не сменить — исполняем здесь.
        if let Some(command) = self.serve_pending_shell_menu() {
            return command;
        }
        SceneCmd::Redraw
    }

    /// Событие ввода сцены; клавиатура оригинала восстановлена по
    /// `GameFormDetail::UsualInputManager::update` (`sub_56A420`), все 56 байтов состояния клавиш.
    /// Чего нет в таблице — добавка порта.
    ///
    /// | DIK | клавиша | ОРИГИНАЛ |
    /// |---|---|---|
    /// | `0x30` | `B` | руки ⇄ быстрый доступ (`sub_56B780`) — **не инвентарь** |
    /// | `0x17` | `I` | инвентарь (`sub_56B270` → `sub_550850`) |
    /// | `0x11` | `W` | `Switch2Stand` («встать») |
    /// | `0x12` | `E` | перезарядка |
    /// | `0x13` | `R` | бег |
    /// | `0x1F` | `S` | присесть ⇄ встать |
    /// | `0x2E` | `C` | довести выбранного недошедшего до цели (`sub_568180` -> `sub_568070` -> `sub_56AE20`, [`GameScene::bring_selected_walker`]) |
    /// | `0x24` | `J` | журнал |
    /// | `0x31` | `N` | следующий боец |
    /// | `0x32` | `M` | меню игры |
    /// | `0x01` | `Esc` | каскад отмен, заканчивающийся тем же меню |
    /// | `0x02`–`0x0B` | `1`…`0` | выбрать бойца; Ctrl+цифра → `sub_56B830`, Alt+цифра → `sub_56B990` |
    /// | `0x14` | `T` | то же, что `C`, но ТОЛЬКО при `alternate-sit-key == 1` |
    /// | `0x1A`/`0x1B` | `[` / `]` | предыдущий / следующий предмет быстрого доступа (`sub_56EFF0(e, 1/0)`) |
    /// | `0x1C`/`0x9C` | Enter / Numpad Enter | конец хода |
    /// | `0x33`/`0x34`/`0x35` | `,` `.` `/` | очередь / навскидку / прицельный |
    /// | `0x39` | Space | камера к выбранному телу |
    /// | `0x3F`/`0x43` | F5 / F9 | быстрое сохранение / загрузка |
    /// | `0x4A`/`0x4E` | Numpad − / + | панель СООБЩЕНИЙ на страницу вниз / вверх (`sub_4647A0`/`sub_464BA0`) |
    /// | `0xC7` | Home | крыши |
    /// | `0x0F`/`0x26` | Tab / `L` (удержание) | оверлеи (`sub_547CC0`) |
    ///
    /// `Num −`/`Num +` (`sub_4647A0`/`sub_464BA0` в `sub_56A420`) ходят по выдвижению панели
    /// сообщений (`GameScreen::MessageWindow`), не по этажам: «этаж» в разведке — {ВЫВ}; см.
    /// `ExpandMessages`/`CollapseMessages` в `Self::run_hud_action`. Клавиши этажа у оригинала
    /// нет.
    /// Сознательно нет: Ctrl/Alt+цифра (`sub_56B830`, `sub_56B990` не разобраны; привязка по
    /// догадке хуже пустой); `Tab` (не доказано, какой оверлей выбирает `sub_547CC0(0/1)`; зажатая
    /// `L` ведёт единственный).
    /// {ДИЗ} Форма не обрабатывает `A D F G H K O P Q U V X Y Z` (проход по 56 байтам не находит
    /// читателя «нажато в кадре»): `P`, `V`, `Z`, `K`, `F` — ДОБАВКИ порта; `H` (`gs_tip_special`)
    /// и `G` (`swap`) читаются из массива УДЕРЖАНИЯ. `T` (строка `sub_56AE20`) свободна по ДАННЫМ
    /// ({ДАН}, не {ДИЗ}): срабатывает при `alternate-sit-key == 1` — флаге `sub_55D7B0` из
    /// `scripts/version.txt`; файла нет ни в одном из восьми `.pak`, ни в стоке: `byte_710BF0` = 0,
    /// колонка мертва (так же `C` = довод недошедшего, не приседание, `,`/`/` не переставлены).
    fn on_event(&mut self, event: UiEvent, ctx: &mut SceneCtx) -> SceneCmd {
        // Пока играет сюжетный ролик, ввод читает только он (Space — следующий клип, Esc — вся очередь, мышь — клип). Выше защёлок: цикл оригинала уровню управления не отдаёт, защёлкнутое под плёнкой нажатие не должно выстрелить после неё.
        if let Some(film) = self.shell.movie.as_mut() {
            return film.on_event(event, ctx);
        }
        // YOLO «Промотка катсцен»: `Esc` в катсцене. Выше защёлок: съеденное нажатие не должно открыть меню после катсцены.
        if self.start_cutscene_skip(&event) {
            return SceneCmd::Redraw;
        }
        // Дополнительные сочетания Mac проходят те же проверки, что F1/F5/F9.
        // Подменяем до защёлок: Cmd+Shift+L не должен одновременно показывать зоны.
        #[cfg(target_os = "macos")]
        let event = match event {
            UiEvent::Key {
                code,
                state,
                repeat,
            } if !self.console_open() => {
                let held = &self.input.held_keys;
                let code = self.input.keymap.command_alias(
                    code,
                    state == UiElementState::Pressed,
                    repeat,
                    held.logo && !held.alt && !held.ctrl,
                    held.shift,
                );
                UiEvent::Key {
                    code,
                    state,
                    repeat,
                }
            }
            other => other,
        };
        self.latch_input(&event);
        // Снимок сцены для отладки: `F11` или `\` по умолчанию, действие `scene_dump` (на macOS `F11` перехватывает система без `Fn`), с `Shift` — весь уровень. Выше модальных слоёв: нужен и под меню, и под вопросом. Клавиши у оригинала нет.
        if let UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        } = event
        {
            // Отладочная клавиша порта: только в режиме разработчика ([`crate::core::dev_mode`]); иначе событие идёт дальше как обычная клавиша. Под открытой консолью `\` — символ ввода.
            if self.input.keymap.is(code, "scene_dump")
                && crate::core::dev_mode::enabled()
                && !self.console_open()
            {
                self.request_scene_dump(self.input.held_keys.shift);
                return SceneCmd::Redraw;
            }
            // YOLO: счётчик кадров и статистика партии ([`Self::stats_overlay_key`]) — выше модальных слоёв, как снимок: блок виден и под меню. Под открытой консолью клавиши уходят ей.
            if !self.console_open() && self.stats_overlay_key(code) {
                return SceneCmd::Redraw;
            }
        }
        // Собственный курсор порта ≙ `CMouse::poll`, выше оверлеев: оригинал опрашивает устройство ниже формы, курсор ходит и под диалогом (иначе «да/нет» недостижимы).
        // Два потребителя произведения `счётчик * чувствительность` ({ДИЗ} `0x4AD1B7`, `xmm1`): дельта КАМЕРЫ (`CMouse+0x18`, `0x4AD1BF`) и позиция курсора (`CMouse+0x10`, `0x4AD1F3`).
        // Дельта камеры под оверлеем не копится: пока форма PENDING, `sub_54F6E0` игровую форму не тикает; её съедает `Self::pump_ingame_menu`.
        if let UiEvent::RelativeMouseMotion { delta } = event {
            return self.on_relative_motion(delta);
        }
        // Диагностика «ввод не дошёл» ([`Self::note_swallowed_input`]): описание нажатия берётся ДО насоса — окно, закрытое этим же нажатием, иначе пропало бы из снимка.
        let press = self.world_command_press(&event);
        let modal_before = self.game_form_under_modal() || self.console_open();
        if let Some(command) = self.pump_modals(&event, ctx) {
            if let (Some(what), false) = (press, self.console_open()) {
                self.note_swallowed_input(
                    &what,
                    if modal_before {
                        "окно поверх уровня"
                    } else {
                        "слой ввода поверх уровня (журнал/торговля/окно)"
                    },
                );
            }
            return command;
        }
        match event {
            UiEvent::Key {
                code,
                state,
                repeat,
            } => self.on_key(code, state, repeat),
            UiEvent::MouseButton { state, button } => self.on_mouse_button(state, button),
            UiEvent::CursorPosition { physical } => self.on_cursor_moved(physical),
            UiEvent::Wheel(delta) => self.on_wheel(delta),
            UiEvent::Focused(false) => {
                self.note_os_pointer(true, "окно без фокуса");
                self.on_focus_lost()
            }
            UiEvent::Focused(true) => {
                self.note_os_pointer(false, "окно в фокусе");
                SceneCmd::Redraw
            }
            UiEvent::PointerInside(inside) => {
                self.note_os_pointer(
                    !inside,
                    if inside {
                        "указатель вернулся в окно"
                    } else {
                        "указатель вышел из окна"
                    },
                );
                SceneCmd::Redraw
            }
            // Смена фактора окна (перетащили на другой монитор) приходит раньше кадра, а раскладка по событию ([`Self::layout_overlays`], клик по открытому экрану) идёт в логическом холсте:
            // [`InputState::ui_scale`] обновляется немедленно. Единственный писатель — этот матч; тела swallow-веток (`Self::pump_*`) событий не трогают.
            UiEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.set_ui_scale(scale_factor as f32);
                SceneCmd::Redraw
            }
            UiEvent::Close => SceneCmd::Quit,
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, ctx: &mut SceneCtx, frame: &mut GpuFrame<'_>) {
        self.render_frame(ctx, frame, true);
    }

    /// YOLO «Промотка катсцен»: лишние тики, пока идёт промотка и кадр логики не стоит (меню, ролик).
    fn fast_forward(&self) -> bool {
        self.cutscene_skip_dark() && self.shell.movie.is_none() && self.shell.options.is_none()
    }

    /// Кадр без зрителя: то же продвижение состояния, что у [`Self::render`], без кодирования проходов.
    fn render_unseen(&mut self, ctx: &mut SceneCtx, frame: &mut GpuFrame<'_>) {
        self.render_frame(ctx, frame, false);
    }

    /// Системный курсор: прячется, когда игра рисует свой, и ЗАПИРАЕТСЯ на время жеста камеры
    /// (`InputState::cursor_screen`). Оригинал в ОКОННОМ режиме каждый кадр возвращает указатель на
    /// край окна — обход `sub_48DE70` ({ДИЗ} `0x48DE79` гейт «не полный экран»,
    /// `0x48DE96..0x48DEE8` сравнение с `-1.0`/шириной/высотой, `0x48DF4E` — `SetCursorPos`), не
    /// дизайн: в импортах PE нет `ClipCursor`, `SetCapture`, `ShowCursor` ({ДИЗ}); `sub_48DE70`
    /// порту не нужен.
    /// ОТСТУПЛЕНИЕ: настоящий замок — `Captured` → `winit` `CursorGrabMode::Locked` (macOS:
    /// `CGAssociateMouseAndMouseCursorPosition(false)`), относительные счётчики
    /// (`DeviceEvent::MouseMotion`) идут. `Window::set_cursor_position` хуже (`winit 0.30.13`,
    /// `platform_impl/macos/window_delegate.rs:1152`): варп + `associate(true)` на вызов,
    /// ОС-указатель выходит за окно, и macOS перестаёт слать `MouseMoved`
    /// (`platform_impl/macos/app.rs:107`). `Locked` есть на macOS, Wayland, X11; на Windows
    /// `skin_ui::SceneRuntime::apply_cursor` откатывается на `Confined` (`ClipCursor`).
    /// ⛔⛔ Замок — ТОЛЬКО пока зажата кнопка камеры (орбита, перетаскивание): на весь уровень
    /// (`!cursor_table.is_empty()`) он приклеивал курсор к центру — на macOS остаются лишь
    /// `LeftMouseDragged`/`RightMouseDragged`, свободное `MouseMoved` не доходит. Без кнопки
    /// позицию кладёт ОС (`UiEvent::CursorPosition`), стрелка спрятана (`CursorMode::Hidden`).
    /// Краевой скролл достижим без замка (`x` до `0` порог `< 2.0`, до `width - 1` порог `> width -
    /// 3`); теряется лишь насыщение на `-1`/`W` (ОС останавливает указатель на пиксель раньше).
    fn set_world_resolution(&mut self, resolution: Option<(u32, u32)>) {
        self.input.world_resolution = resolution;
    }

    fn cursor_mode(&self) -> CursorMode {
        // Кнопка камеры зажата ⇒ орбита или перетаскивание: указатель под замок, движение приходит как `*MouseDragged`. Это же время заморозки позиции (`CMouse+0x64`).
        let camera_gesture = self.input.mouse.camera_gesture();
        if self.input.captured || camera_gesture {
            CursorMode::Captured
        } else if self.cursor.table.is_empty() {
            // Рисовать нечего — остаётся системная стрелка, иначе игрок без курсора вовсе.
            CursorMode::Released
        } else {
            CursorMode::Hidden
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

impl GameScene {
    /// Кадр уровня. `shown = false` — окна не видно: всё состояние (позы и жребии тел, частицы, очереди пушей, звук реплик) продвигается так же, как у показанного кадра, но проходы не кодируются, кадр FPS не засчитывается, снимок сцены ждёт видимого кадра.
    fn render_frame(&mut self, ctx: &mut SceneCtx, frame: &mut GpuFrame<'_>, shown: bool) {
        if shown {
            self.count_frame_for_fps();
        }
        let (ui_w, ui_h) = self.sync_frame_geometry(frame);
        // Дальше по кадру (`UiPass::set_frame`, сцена-дамп) интерфейс умножается тем же числом, что считает раскладка и курсор: итог режима [`crate::logic::ui_scale`], а не голый масштаб ОС. Целое представимо в `f32` точно, [`GpuFrame::ui_scale`] вернёт его же.
        frame.scale_factor = self.input.ui_scale;
        if self.world.gpu_error.is_some() {
            if shown {
                clear_error_frame(frame);
            }
            return;
        }
        if !self.ensure_gpu(frame) {
            return;
        }
        // Скорость анимации доезжает до рендера СРАЗУ, не с пересборкой: иначе ползунок
        // ([`Self::set_anispeed`], [`Self::refresh_live_settings`]) менял половину — тело шагало
        // быстрее, а ноги перебирали по-старому. Сообщение КАЖДЫЙ КАДР ближе к оригиналу:
        // `anispeed` — два глобала (`dword_70C378`, `dword_6F1EAC`), их перечитывает каждый
        // `Person`/`Vehicle` (`0x441FE4`, `0x4423B0`) и выборка клипа (`0x455933 mulss xmm0,
        // [0x6f1eac]`); см. строки таблицы [`PlayingAction`], пункты 6–9.
        let anispeed = self.world.anispeed;
        if let Some(gpu) = self.world.gpu.as_mut() {
            gpu.set_anispeed(anispeed);
        }
        // Снимок сцены (`F11`) — до обычного кадра: рисует внеэкранно и пишет блок в журнал. Невидимому кадру не нужен: запрос остаётся до первого видимого.
        if shown {
            self.run_scene_dump(ctx, frame, (ui_w, ui_h));
        }
        // Масштаб 3D (`port.video.scale3d`) читается каждый кадр: консоль и окно настроек действуют сразу. После снимка: он сам рисует в полном разрешении.
        let render_scale = crate::core::config::render_scale_percent();
        let world_resolution = self.input.world_resolution;
        if let Some(gpu) = self.world.gpu.as_mut() {
            gpu.set_render_scale(render_scale);
            gpu.set_world_resolution(world_resolution);
        }
        let inputs = self.prepare_frame(ctx, ui_w, ui_h);
        self.encode_passes(frame, inputs, shown);
    }

    /// Видна ли сейчас стрелка ОС вместо курсора игры ([`InputState::os_pointer_shown`]); смена пишется в журнал — по нему видно, откуда взялся второй курсор.
    fn note_os_pointer(&mut self, shown: bool, why: &str) {
        if self.input.os_pointer_shown != shown {
            eprintln!(
                "kdrport level {}: курсор: {why} -- {}",
                self.level.name,
                if shown {
                    "стрелка ОС, курсор игры спрятан"
                } else {
                    "курсор игры"
                }
            );
        }
        self.input.os_pointer_shown = shown;
    }

    /// Повесить над только что загруженным уровнем экран загрузки, который его грузил: `last_frame` — последний показанный кадр экрана. Снимется сам на третьем тике ([`crate::shell::loading_screen::LoadingHold`]); до того кадр уровня не рисуется.
    /// Зовёт тот, кто показывал экран (`LoadingScene`, переход через выход, `level(X)`/`movie(X, L)`).
    pub fn hold_loading_screen(&mut self, last_frame: Canvas) {
        self.shell.loading_hold = Some(crate::shell::loading_screen::LoadingHold::new(last_frame));
    }

    /// Шаг машины состояний экрана загрузки за кадр; см. [`Self::hold_loading_screen`].
    fn advance_loading_hold(&mut self) {
        if let Some(hold) = self.shell.loading_hold.as_mut() {
            if !hold.advance() {
                self.shell.loading_hold = None;
            }
        }
    }

    /// Выбросит ли следующий кадр мир целиком: поверх него плёнка ролика, экран загрузки или форма, чистящая кадр.
    pub(in crate::level::scene) fn level_frame_hidden(&self) -> bool {
        self.shell.movie.is_some()
            || self.shell.loading_hold.is_some()
            || self.ui.forms.clears_the_frame(self.ui.screens)
    }

    /// Кадр логики уровня без пауз и ранних выходов: часы, лифты, эффекты и звук, активности тел,
    /// драйвер ходов, кампания, окно реплики и звуковой кадр.
    fn advance_level_frame(&mut self, dt: Duration) {
        self.world.clock_seconds += dt.as_secs_f32();
        self.advance_implant_fades_in_peace(dt.as_secs_f32());
        // Лифты везут пассажиров сразу за часами, на той же оси, что фаза платформы (`doors::Door::phase_at`).
        self.carry_lift_riders();
        // Доводка движения объектов (`sub_437120` → `sub_427EE0`): дошедший до цели переключает звук на конечный слот.
        self.settle_moving_objects();
        // ≙ `EffectManager::tick` (`0x4A2490`) из кадрового `sub_403810` (рядом
        // `sub_4A8440("level.tick")`): слот 1 каждому эффекту, затем удаление закончивших (слот 4);
        // часы те же, что у анимации, halo и партиклей. ≙ `sub_4210E0` (`0x4210E0`), `PoLGameLevel`
        // слот 3: случайные источники звука; место с кадра `{ПСК 0x403810}` (`sub_403F60()` → мир,
        // слот 32 → уровень, `vt[12]` с `dword_70D960`), порядок до `sub_4A2490` сохранён.
        self.audio
            .sounds
            .tick(self.world.clock_seconds, &mut self.audio.sound);
        // Вспышки, рождённые с прошлого кадра, сначала спрашивают видимость с камеры — слот 10 их первого тика (`sub_4EB150`).
        self.probe_effect_visibility();
        self.audio.effects.tick(self.world.clock_seconds);
        // Полёт осколков стекла и обломков — {ДИЗ} тики `sub_4D1570`/`sub_4EF230` (у оригинала их зовёт тот же `EffectManager::tick`; у порта геометрия в слепке уровня).
        self.advance_destruction(dt.as_secs_f32());
        // Порядок кадра оригинала (`sub_403810`, {ДИЗ 0x403879..0x403904}): ЛОГИКА (кольцо ходов, внутри — насос форм, затем решения и тики активностей с кадром слежения камеры в конце тика), ПОТОМ мир (`world.vt[4]` → тик каждой сущности: мувер `sub_4507D0`).
        // Мувер читает `byte_70BC94` (мир рисуется) ещё СТАРЫМ значением: просьба камеры опустить занавес исполнится насосом следующего кадра, поэтому первая видимая ходьба под поднятым занавесом проходит мгновенно {ВЫВ из {ДИЗ 0x5BB933..0x5BB988}}.
        // Кадр драйвера ходов `sub_557150`: слот 3 `UsualLogicFrame` (`sub_510280`), раз за кадр. ≙
        // `sub_510260` — ВЫБОР, не сумма ({ДИЗ 0x510260..0x510275} `call 0x5c2060; jne 0x5c2750`):
        // непустая очередь актов тикает СКРИПТ (`sub_5C2750`), иначе кадр хода
        // (`dword_70F5B0->vt[3]` = `sub_510280`); пока играет катсцена, кольцо не тикает.
        // Sentinel-кадр загрузки (`Self::load`) зовёт `pump_turn_ring` напрямую (шов порта).
        let campaign_busy =
            crate::logic::pol::runtime::peek(|campaign| !campaign.queue().is_empty())
                .unwrap_or(false);
        // Узел ИИ тикает свою активность В ТОМ ЖЕ вызове, который отвечает «готово» (`sub_5B8750`), а кадр слежения — конец этого тика: активность, кончившаяся мувером прошлого кадра, и её хвост (0.2 с) закрываются ДО того, как кольцо спросит «занято» — иначе каждое действие стоило бы лишний кадр.
        self.settle_camera_takes();
        if !campaign_busy {
            self.pump_turn_ring();
            // ≙ хвост `sub_510280`: плеер музыки тикает в том же вызове, что драйвер кольца (`sub_557150`), и не тикает, пока играет катсцена (гейт `sub_510260` выше).
            // Запрос играет через `muffle`; без устройства решение видно в [`Self::debug_theme`].
            if let Some(cue) = self.audio.music.tick(
                self.world.clock_seconds,
                self.world.combat.current,
                self.effective_seen_danger(),
            ) {
                self.play_theme_cue(&cue);
            }
            if let Some(note) = self.audio.music.take_recalc_note() {
                eprintln!(
                    "kdrport music: пересчёт -- сумма={}, пик={}, hold={}",
                    note.sum, note.peak, note.hold
                );
            }
        }
        // ≙ `AIUtilsDetail::EntityTake::Update` (`sub_52AA30`), слот 1 `Cameraman` — конец тика активности: после решений ИИ этого кадра (активность построена — take её первым `Update` наводит камеру и просит занавес), до мувера ({ДИЗ 0x5BB977..0x5BB988}: `slot2(running)` в первом же тике).
        self.advance_camera_take();
        // Активности тел: ходьба (мувер `sub_4507D0` каждой сущности), поворот на месте — `RotateActivity`, выстрел — `ShootActivity`: у оригинала все в слоте узла `+0x10`, `sub_5B8750` тикает любую раз за кадр.
        self.advance_active_movement(dt.as_secs_f32());
        self.advance_active_rotation(dt.as_secs_f32());
        // Держащий `FirstPhraseDrv` (1.8): повороты NPC к ходоку и разговоры по первой фразе.
        self.advance_first_phrase(dt.as_secs_f32());
        self.advance_active_shot(dt.as_secs_f32());
        // И каждая ЛЕТЯЩАЯ граната — `sub_5BC8F0`, слот 1 `ThrowActivity`: объект сам отвечает, играет ли ещё.
        self.advance_active_throw(dt.as_secs_f32());
        // YOLO «открывать двери по пути»: створка доехала, ввод свободен — боец идёт к следующей двери или к цели.
        self.pump_door_chain();
        // Список значков замеченных врагов: пополнение (враг вошёл в поле зрения сам) и вычитание (смерть, потеря враждебности). После тика активностей: замеченный — виден уже в ЭТОМ кадре.
        self.observe_squad_sight();
        // Кадр планировщика актов кампании (`sub_5C27D0`). Ниже драйвера ходов: `strigger`, разбуженный `on_start_turn` этого кадра, должен успеть встать в очередь, иначе реакция на ход опоздает на кадр.
        // Внутри паузы, как вся логика уровня: часы оригинала (`dword_70D960`) стоят, пока поднят `byte_70D970`.
        self.pump_campaign(dt.as_secs_f32());
        // Сторожок: ход не-игрока стоит дольше пяти секунд реального времени — строка `STALL` со снимком причины.
        self.watch_non_player_turn(crate::core::log::seconds_since_start());
        // ≙ `sub_4885F0`, слот 5 стратегии `console`: набор текста и мигание курсора — ход ВРЕМЕНИ, поэтому в тике, а не в отрисовке ([`crate::logic::say::SayWindow::advance_typing`]).
        let now = self.world.clock_seconds;
        if let Some(window) = self.say.window.as_mut() {
            window.advance_typing(now);
        }
        // За болтовнёй (окном без акта-хозяина) прибирает кадр, строго ПОСЛЕ `pump_campaign`: за репликой акта приходит сам акт.
        self.settle_unowned_line();
        // «Помощник»: кадр менеджера (`sub_50B130`) и показ ожидающих окон.
        self.helper_frame();
        // Кадр звука: слушатель следует за камерой, парковые эмиттеры одноразовых звуков освобождаются, когда голоса доиграли.
        self.update_listener();
        self.audio.sound.reap();
        // ≙ насос `sub_44A6A0`: очередь реплик отряда — единственная, где следующая ждёт предыдущую.
        self.audio.sound.pump_voice_queue();
        self.pump_sighting_voices();
        // ≙ тикер пула болтовни `sub_44A570`: ПЕРИОДИЧЕСКИЙ (дедлайн `*(this+17)`), не последовательный. Пока живой наполнятор не снят (UNRESOLVED-3), без пула — тихий no-op (`SoundBridge::set_cycled_chatter`).
        self.audio.sound.pump_cycled_chatter(now);
        // Болтовня героев `random sound`: периодический тик записи банка схемы.
        self.pump_scheme_chatter();
        // ≙ `sub_583630`: ствол нужного калибра оказался в активной руке — тело говорит об этом один раз.
        self.check_weapon_voices();
    }
}

/// Всё, что кадр собирает у сцены до займа `GpuLevel` (снимок под борроу-чекер): пуши тел, оверлей, спрайты, контуры.
pub(in crate::level::scene) struct FrameInputs {
    character_pushes: CharacterPushes,
    hidden_character: Option<usize>,
    interface_overlay: crate::level::ui::UiFrame,
    curtain: bool,
    event_sprites: Vec<(String, Vec<crate::level::particles::ParticleSprite>)>,
    door_part_pushes: Vec<(usize, [f32; 16])>,
    shard_pushes: Vec<(usize, [f32; 16])>,
    scattered_kinds: Vec<Arc<crate::level::gpu::ScatteredItemKind>>,
    scattered_items: Vec<crate::level::gpu::ScatteredItemDraw>,
    visibility_contours: Vec<ContourStroke>,
    fog_hidden: Vec<usize>,
    /// Рисуемые тела без дросселя анимации ([`GameScene::unthrottled_characters`]).
    unthrottled: Vec<usize>,
}

impl GameScene {
    /// Размер и фактор окна кадра; возвращает логический холст интерфейса `(ui_w, ui_h)`.
    fn sync_frame_geometry(&mut self, frame: &GpuFrame<'_>) -> (u32, u32) {
        // Кэш для [`Self::update_cursor_pick`], которому нужен живой физический размер, а он бывает и из цикла событий без `GpuFrame` ([`InputState::frame_size`]).
        // Обновляется безусловно, даже на ранних выходах по ошибке GPU; смена размера метит пикинг грязным.
        let new_frame_size = (frame.width, frame.height);
        if new_frame_size != self.input.frame_size {
            self.input.frame_size = new_frame_size;
            self.cursor.pick_dirty = true;
        }
        // HiDPI: кадр — источник истины о факторе окна ([`InputState::ui_scale`]); смена множителя двигает физическое место логического курсора, [`Self::set_ui_scale`] метит пикинг грязным.
        // Интерфейс кадра раскладывается в ЛОГИЧЕСКОМ холсте `(ui_w, ui_h)`; обратно умножает [`crate::level::ui_pass::UiPass::set_frame`].
        self.set_ui_scale(frame.scale_factor);
        self.ui_canvas_of_frame()
    }

    /// Создаёт `GpuLevel` при первом кадре (и после пересборки); `false` — создание не удалось, кадр прерван.
    fn ensure_gpu(&mut self, frame: &mut GpuFrame<'_>) -> bool {
        if self.world.gpu.is_none() {
            // Снятый с показа уровень ([`World::invalidate_gpu`]) пересобирается по частям: общая часть (шейдеры, текстуры, геометрия карты, атлас) переживает спавн и разрушение.
            let built = match self.world.gpu_spare.take() {
                Some(spare) => spare.rebuild(frame, &self.world.prepared),
                None => GpuLevel::create(frame, &self.world.prepared),
            };
            match built {
                Ok(mut gpu) => {
                    if gpu.was_full_build() {
                        self.world.gpu_full_builds += 1;
                    }
                    // Живой `game.world.anispeed` сообщается ДО первого `update`, иначе первые кадры сэмплировали бы клип с дефолтом компиляции, пока логика ходит с конфигом (`GameScene::anispeed`).
                    gpu.set_anispeed(self.world.anispeed);
                    // Тени ложатся на геометрию уровня ({ДИЗ vt[17]}): та же статика без створок, что у проекции декалей.
                    gpu.set_shadow_geometry(self.audio.effects.decal_geometry());
                    // Население, пережившее пересборку (тела не менялись — выбитая дверь, осколки), сохранило место, позу, предмет и движение каждого тела; разовые пуши ниже нужны только телам, построенным заново по слепку.
                    if gpu.population_rebuilt() {
                        self.repush_body_state(&mut gpu);
                    }
                    self.world.gpu = Some(gpu);
                    // Четвёртое разовое: подсветка клеток лежит в СОБРАННОМ уровне и уходит только
                    // по флагу «изменилось»; у свежего уровня её нет — без этой строки после
                    // пересборки пропадали бы дальность хода и путь до следующего движения курсора.
                    self.overlay.dirty = true;
                }
                Err(error) => {
                    self.gpu_failure(error, frame);
                    return false;
                }
            }
        }
        true
    }

    /// Разовые пуши тел заново собранному населению ([`GpuLevel::population_rebuilt`]).
    fn repush_body_state(&self, gpu: &mut GpuLevel) {
        // Свежесобранный уровень ставит тела туда, где они стояли при ЗАГРУЗКЕ (`prepared.characters` — слепок), а пересборка идёт при каждом спавне/снятии скриптом:
        // фигурка уходила в точку высадки, оставив кольцо. Рендеру заново сообщается то, что сцена знает про каждое тело ([`Self::all_body_transforms`]).
        for (drawn, position, facing) in self.all_body_transforms() {
            gpu.set_character_transform_override(drawn, position, facing);
        }
        // Разовые пуши теряются при пересборке все вместе (инстанс собран из слепка загрузки). Их пять, список держать полным:
        // место (выше), строка матрицы клипов ([`Self::all_body_stance_pools`], `sub_449800`), предмет в руке ([`Self::all_body_held_kinds`], `sub_548020`), играемое сейчас движение (ниже).
        for (drawn, pools) in self.all_body_stance_pools() {
            gpu.set_character_stance_pools_override(drawn, pools);
        }
        for (drawn, kind) in self.all_body_held_kinds() {
            gpu.set_character_held_kind_override(drawn, kind);
        }
        // Пятое — облик по броне ([`Self::all_body_kinds`], `sub_449430`): слепок несёт скин времён загрузки.
        for (drawn, kind) in self.all_body_kinds() {
            gpu.set_character_kind_override(drawn, kind);
        }
        // Четвёртое — играемое сейчас движение: поле записи ([`PlayingAction`], `{ДИЗ 0x448C8F}`), пересборка берёт его из реестра, как остальные.
        // ВАРИАНТ клипа там же: у трупа это выбранный при смерти номер (`+0x160` оригинала), поэтому поза смерти переживает любое число пересборок; у живых `None` — вариант за инстансом.
        for (drawn, action, since_clock, fixed_clip) in self.all_body_actions() {
            gpu.restore_character_action_override(drawn, action, since_clock, fixed_clip);
        }
    }

    /// Сборка кадра на стороне сцены: выбор под курсором, оверлей сетки, пуши тел, интерфейс, спрайты.
    pub(in crate::level::scene) fn prepare_frame(
        &mut self,
        ctx: &mut SceneCtx,
        ui_w: u32,
        ui_h: u32,
    ) -> FrameInputs {
        self.refresh_cursor_pick_if_dirty();
        // ≙ `sub_4B84E0`: пока камера едет на кости, её поза пересобирается здесь по позе, которую обновление популяции оставило на теле.
        // ОТСТУПЛЕНИЕ: поза на кадр старше — `SkinPass::update` идёт внутри `GpuLevel::render` ниже; второй выбор клипа здесь поставил бы глаз на позу, в которой тело не рисуется (та же ловушка, что у `Instance::update_held` для оружия в руке).
        if self.drive_person_camera() {
            self.cursor.pick_dirty = true;
        }
        // Пересчёт только когда ТЕКУЩИЙ ключ (`Self::overlay_anchor_hex` + `Self::cursor_target_hex`) не совпал с тем, под которым закэширован `Self::grid_overlay` (зачем именованный ключ, а не «всегда Some после первого вызова» — в доке `GridOverlayKey`). Промах ключа взводит и «грязность» оверлея: СОДЕРЖИМОЕ изменилось, GPU нужно новое; слои рисуются безусловно (проверки видимости нет).
        let current_key = GridOverlayKey {
            anchor: self.overlay_anchor_hex(),
            cursor: self.cursor_target_hex(),
            // Ключ кэша слоя — живая ходьба (первая по старту): ходьб несколько, но слой маршрута меняет только показанная (`path_shown`) ходьба игрока, а она в бою одна.
            walk: self
                .movement
                .active
                .first()
                .map(|active| (active.index, active.body.hexes_traveled())),
        };
        if self.overlay.cache.as_ref().map(|(key, _)| *key) != Some(current_key) {
            self.overlay.cache = Some((current_key, self.grid_overlay_layers()));
            self.overlay.dirty = true;
        }
        // Читается до изменяемого займа `self.world.gpu` ниже (`Self::active_movement_transform`/`Self::active_movement_action`/`Self::take_stopped_movement_action` берут `&self`/`&mut self` и пересеклись бы с `&mut self.world.gpu`). Точка уже за обоими ранними выходами по ошибке GPU, поэтому `Self::just_stopped_movement` при любом `render`, вернувшемся раньше, остаётся в очереди (не потеряна, не съедена), и следующий шлёт тот единственный `Action::Stay`, что нужен прибывшему телу.
        let character_pushes = self.take_character_pushes();
        // `sub_445B70`: тело, из глаз которого смотрят, не рисуется; снимается ЗДЕСЬ — перевод
        // «размещение → рисуемое» знает только сцена (индекс прямо из камеры прятал постороннего на
        // `china_town`, а своя голова оставалась перед глазами).
        let hidden_character = self
            .rig
            .camera
            .attached_body()
            .and_then(|index| self.drawn_body(index));
        // Пока играет сюжетный ролик, интерфейсного слоя НЕТ — есть один непрозрачный лист плёнки на весь кадр (≡ рисующий своим кодом Bink оригинала, `sub_46BCE0`). Снимается до займа `&mut self` ниже, из поля оверлея.
        let film_frame = self.shell.movie.as_mut().map(|film| film.render(ctx));
        // Собирается здесь по той же причине заимствования: `&mut self.world.gpu` ниже держит изменяемый заём `self` до конца блока; `&mut self` нужен, потому что `apply_anchors` инкрементален и помнит размер последнего применения.
        let interface_overlay = match (film_frame, self.shell.loading_hold.as_ref()) {
            // HiDPI: оба слоя в логическом холсте; умножение квадов — в ui_pass.
            (Some(canvas), _) => movie_frame_ui(
                &mut self.shell.movie_ui_cache,
                &canvas,
                ui_w,
                ui_h,
                self.input.ui_scale,
            ),
            // Экран загрузки ещё в списке форм: он и есть весь интерфейс кадра, лёг туда же, куда его показывал экран загрузки.
            (None, Some(hold)) => loading_frame_ui(hold.canvas(), ui_w, ui_h, self.input.ui_scale),
            (None, None) => self.interface_overlay(ui_w, ui_h),
        };
        // Читается вместе с оверлеем (борроу-чекер). Под плёнкой и под экраном загрузки всегда занавес: кадр уровня под ними выбрасывается, как `sub_474CC0` выбрасывает свой.
        let curtain = self.level_frame_hidden();
        // Спрайты живых событийных эффектов на этот кадр (снимок до заимствования GPU); симуляцию двигает `EffectManager::tick` в `Self::tick`.
        let mut event_sprites = self
            .audio
            .effects
            .sprites_by_material(self.world.clock_seconds);
        event_sprites.extend(self.selection_ring_sprites());
        // Маркер летящей гранаты — тот же канал, что кольцо выше.
        event_sprites.extend(self.grenade_flight_sprites());
        // Матрицы анимируемых деталей (створок дверей) на кадр — снимок до `&mut self.world.gpu`.
        let door_part_pushes = self.door_part_pushes();
        // Матрицы ЛЕТЯЩИХ осколков стекла — тот же приём и оверрайд-канал, что у дверей.
        let shard_pushes = self.shard_pushes();
        // Модели лежащих предметов на кадр — до `&mut self.world.gpu` (построитель берёт `&mut self`: новые скины грузят ресурсы).
        let (scattered_kinds, scattered_items) = self.scattered_item_frame();
        // Белые контуры зон видимости (`sub_443FA0`) на кадр. Пустой список при выключенном гейте конусов (кнопка 9 отжата, `L` не держится) — легален: слот `purewhite` перестаёт рисоваться.
        let visibility_contours: Vec<ContourStroke> = self
            .visibility_cone_contours()
            .into_iter()
            .map(|cone| ContourStroke {
                points: cone.points,
            })
            .collect();
        // Туман войны: враги, которых отряд ещё не видел, считаются ДО мутабельного займа GPU; проход тел и теней читает одно множество ([`GpuLevel::set_unseen_characters`]).
        let fog_hidden = self.fog_hidden_characters();
        let unthrottled = self.unthrottled_characters();
        FrameInputs {
            character_pushes,
            hidden_character,
            interface_overlay,
            curtain,
            event_sprites,
            door_part_pushes,
            shard_pushes,
            scattered_kinds,
            scattered_items,
            visibility_contours,
            fog_hidden,
            unthrottled,
        }
    }

    /// Пуши собранного кадра в `GpuLevel` и его отрисовка.
    pub(in crate::level::scene) fn encode_passes(
        &mut self,
        frame: &mut GpuFrame<'_>,
        inputs: FrameInputs,
        shown: bool,
    ) {
        let FrameInputs {
            character_pushes,
            hidden_character,
            interface_overlay,
            curtain,
            event_sprites,
            door_part_pushes,
            shard_pushes,
            scattered_kinds,
            scattered_items,
            visibility_contours,
            fog_hidden,
            unthrottled,
        } = inputs;
        if let Some(gpu) = &mut self.world.gpu {
            // Пушится только при `Self::grid_overlay_dirty`; `GpuLevel::set_grid_overlay` лишь записывает содержимое, заливает и рисует следующий `GpuLevel::render`.
            if self.overlay.dirty {
                // Слои меток рисуются ВСЕГДА: у оригинала ни клавиши, ни общего выключателя {ДИЗ} — все 10 мест `sub_547BB0` (вход в уровень/выделение/`PathShowDrv`), `joint` горит с загрузки карты.
                // Погашение path/front при чужой форме и наполнение каждого слоя — внутри [`Self::grid_overlay_layers`], послойно, как у оригинала.
                let layers = self
                    .overlay
                    .cache
                    .as_ref()
                    .map(|(_, layers)| layers.clone())
                    .unwrap_or_default();
                gpu.set_grid_overlay(layers);
                self.overlay.dirty = false;
            }
            // Конусы зон видимости заливаются КАЖДЫЙ кадр: своего кэш-ключа нет (тела ходят и поворачивают, гейт OR-ный); дедуп — `GridPass::update_contours` по содержимому.
            // {ДИЗ} `sub_56A420` тоже пересчитывает слой конусов каждый кадр из состояния клавиши и кнопки.
            gpu.set_visibility_contours(visibility_contours);
            // Всё «телесное» кадра — из одного места, `Self::take_character_pushes` (индексы уже в нумерации рисуемых тел).
            for (index, position, facing_degrees) in character_pushes.transforms {
                gpu.set_character_transform_override(index, position, facing_degrees);
            }
            // `sub_449800`: при приседании/вставании меняется вся строка матрицы клипов тела. `GpuLevel::render` применяет это ДО заказов действий: тело, присевшее и пошедшее в одном кадре, разрешает `Walk` по строке приседа.
            for (index, pools) in character_pushes.stance_pools {
                gpu.set_character_stance_pools_override(index, pools);
            }
            // Заказ действия несёт и ВЫБРАННЫЙ логикой вариант клипа (`+0x160` оригинала; тот же шов, что у клипа смерти): так заказанный клип восстанавливается и при пересборке ([`Self::all_body_actions`]).
            for (index, action, clip) in character_pushes.actions {
                gpu.set_character_action_clip_override(index, action, clip);
            }
            // ≙ `sub_5479D0` → `sub_449430`: облик следует за надетой бронёй; запись только у изменившихся тел ([`Self::take_body_kind_changes`]).
            for (index, kind) in character_pushes.body_kinds {
                gpu.set_character_kind_override(index, kind);
            }
            // ≙ `sub_548020`: проп в руке следует за АКТИВНЫМ предметом; запись только у изменившихся тел ([`Self::take_held_kind_changes`]).
            for (index, kind) in character_pushes.held_kinds {
                gpu.set_character_held_kind_override(index, kind);
            }
            gpu.set_hidden_character(hidden_character);
            // Туман войны: враги, которых отряд ещё не видел; КАЖДЫЙ кадр, как весь «телесный» пуш.
            gpu.set_unseen_characters(&fog_hidden);
            gpu.set_unthrottled_characters(unthrottled);
            // Контракт «вызывающий кладёт, `render` заливает»; детали пушатся КАЖДЫЙ кадр: пересборка уровня роняет `GpuLevel`, и следующий кадр сам восстанавливает оверрайды.
            for (draw_index, model) in door_part_pushes {
                gpu.set_draw_model_override(draw_index, model);
            }
            // Осколки стекла: матрица меняется каждый кадр, пуш ежекадровый (пересборка восстанавливает их, как дверные).
            for (draw_index, model) in shard_pushes {
                gpu.set_draw_model_override(draw_index, model);
            }
            // Модели лежащих предметов — живое содержимое реестра дропа, список каждый кадр (подъём уходит из кадра тем же жестом, что из реестра).
            gpu.set_scattered_items(scattered_kinds, scattered_items);
            // HUD и панель сообщений поверх готового кадра: картинки и атласы грузятся при первой встрече и кэшируются по ключу, список квадов отправляется каждый кадр.
            // Спрайты эффектов тоже каждый кадр, а не по флагу: у эффекта каждый кадр другой, пустой список гасит закончившееся.
            gpu.set_event_effect_sprites(event_sprites);
            gpu.set_ui(interface_overlay);
            // `sub_474CC0` делает `Clear(dwColor = 0)`: при поднятом занавесе нарисованный миром кадр выбрасывается, фон чёрный.
            gpu.set_curtain(curtain);
            let rendered = if shown {
                gpu.render(
                    frame,
                    &self.world.prepared,
                    &self.rig.camera,
                    self.world.floor_visibility,
                    self.world.clock_seconds,
                    self.world.gamma,
                )
            } else {
                gpu.render_unseen(
                    frame,
                    &self.world.prepared,
                    &self.rig.camera,
                    self.world.floor_visibility,
                    self.world.clock_seconds,
                    self.world.gamma,
                )
            };
            if let Err(error) = rendered {
                self.gpu_failure(error, frame);
            }
        }
        // Переходы `Stay -> Lazy` случились внутри `render` (рендер-инстансы); реплика — после, уже без займа GPU.
        let lazy = self
            .world
            .gpu
            .as_mut()
            .map(GpuLevel::take_lazy_entries)
            .unwrap_or_default();
        self.play_lazy_voices(&lazy);
    }
}

/// Разметка экрана ошибки загрузки уровня ([`DiagnosticScene`]) — экран порта, у оригинала его нет;
/// числа подобраны на глаз в пикселях холста 800×600.
mod diagnostic_layout {
    /// Левый отступ всех строк.
    pub(super) const LEFT: i32 = 32;
    /// Базовая линия заголовка.
    pub(super) const TITLE_Y: i32 = 48;
    /// Кегль заголовка.
    pub(super) const TITLE_SIZE: f32 = 28.0;
    /// Цвет заголовка, `0xAARRGGBB`: красный.
    pub(super) const TITLE_COLOR: u32 = 0xFFFF_6060;
    /// Базовая линия первой строки сообщения.
    pub(super) const MESSAGE_Y: i32 = 96;
    /// Шаг строк сообщения.
    pub(super) const MESSAGE_LINE_STEP: i32 = 24;
    /// Кегль сообщения.
    pub(super) const MESSAGE_SIZE: f32 = 16.0;
    /// Базовая линия подсказки «назад».
    pub(super) const HINT_Y: i32 = 560;
    /// Кегль подсказки.
    pub(super) const HINT_SIZE: f32 = 18.0;
    /// Цвет сообщения и подсказки: белый.
    pub(super) const TEXT_COLOR: u32 = 0xFFFF_FFFF;
}

pub(in crate::level::scene) struct DiagnosticScene {
    pub(in crate::level::scene) assets: Rc<Assets>,
    pub(in crate::level::scene) message: String,
    /// Настройки сессии, чтобы возврат в главное меню ([`MenuScene::open`]) их не терял ([`LevelData::system_config`]).
    pub(in crate::level::scene) system_config: SystemConfig,
}

impl Scene for DiagnosticScene {
    fn on_event(&mut self, event: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        match event {
            UiEvent::Key {
                state: UiElementState::Pressed,
                ..
            }
            | UiEvent::MouseDown
            | UiEvent::MouseButton {
                state: UiElementState::Pressed,
                ..
            } => SceneCmd::Switch(SceneNode::Canvas(Box::new(MenuScene::open(
                self.assets.clone(),
                "MainMenu",
                self.system_config.clone(),
            )))),
            UiEvent::Close => SceneCmd::Quit,
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, ctx: &mut SceneCtx) -> Canvas {
        use diagnostic_layout as L;
        let mut canvas = Canvas::new(
            crate::core::consts::CANVAS_WIDTH,
            crate::core::consts::CANVAS_HEIGHT,
        );
        ctx.text.draw_str(
            &mut canvas,
            L::LEFT,
            L::TITLE_Y,
            "Level load error",
            L::TITLE_SIZE,
            L::TITLE_COLOR,
        );
        for (line, text) in self.message.lines().enumerate() {
            ctx.text.draw_str(
                &mut canvas,
                L::LEFT,
                L::MESSAGE_Y + line as i32 * L::MESSAGE_LINE_STEP,
                text,
                L::MESSAGE_SIZE,
                L::TEXT_COLOR,
            );
        }
        ctx.text.draw_str(
            &mut canvas,
            L::LEFT,
            L::HINT_Y,
            "Back (any key or mouse button)",
            L::HINT_SIZE,
            L::TEXT_COLOR,
        );
        canvas
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// Кадр сюжетного ролика как интерфейсный слой: ОДИН непрозрачный quad поверх занавеса, холст ролика 1:1 в пикселях ПОВЕРХНОСТИ по центру (решение владельца, {ОТСТ}: родные ролики не растягиваются, пока их не перерисовали в большем размере; тот же вьюпорт, что у [`skin_ui::scene::CanvasPresentation::Native`]). Окно меньше холста — вписывается вниз. Прежде холст растягивался дробно на всё окно (`VideoWidget::fit`).
/// `width`/`height` — логический холст интерфейса, `ui_scale` — его множитель к пикселям поверхности.
/// Текстура ЭФЕМЕРНАЯ (`super::ui_pass::EPHEMERAL_KEY_PREFIX`): контент свой каждый кадр, слот кеша один — иначе плеер застрял бы на первом кадре.
/// Не общий путь «CPU-канвас на GPU-сцену»: такой слой у уровня один — плёнка в [`ShellState::movie`].
pub(in crate::level::scene) fn movie_frame_ui(
    cache: &mut Option<MovieUiCache>,
    canvas: &Canvas,
    width: u32,
    height: u32,
    ui_scale: f32,
) -> crate::level::ui::UiFrame {
    let scale = ui_scale.max(1.0);
    let surface = (
        (width as f32 * scale).round() as u32,
        (height as f32 * scale).round() as u32,
    );
    // HD-фильм (холст 4:3 с множителем больше 1): вписывается во всю поверхность нецелым множителем, как в окне; кадр сперва уменьшается до вьюпорта усреднением (интерфейсный слой выбирает ближайший пиксель). Обычный ролик — 1:1 по центру.
    let hd = canvas.scale > 1;
    let viewport = if hd {
        skin_ui::window::fit_fractional(surface, (canvas.w, canvas.h))
    } else {
        skin_ui::window::native_viewport(surface, (canvas.w, canvas.h))
    };
    let to_ui = |pixels: u32| (pixels as f32 / scale).round() as i32;
    let dst = [
        to_ui(viewport.x),
        to_ui(viewport.y),
        to_ui(viewport.x + viewport.width),
        to_ui(viewport.y + viewport.height),
    ];
    // Ролик идёт 25 кадров в секунду, а интерфейс собирается чаще: тот же кадр не перекладывается и не заливается заново (`UiPass::set_frame` узнаёт тот же `Arc` картинки).
    if let Some(held) = cache
        .as_ref()
        .filter(|held| held.dst == dst && held.size == (canvas.w, canvas.h) && held.px == canvas.px)
    {
        return held.frame.clone();
    }
    let frame = if hd && viewport.width != 0 && viewport.height != 0 {
        let reduced = skin_ui::raster::downscale_area(canvas, viewport.width, viewport.height);
        canvas_quad_ui(&reduced, "movie-frame", dst)
    } else {
        canvas_quad_ui(canvas, "movie-frame", dst)
    };
    *cache = Some(MovieUiCache {
        px: canvas.px.clone(),
        size: (canvas.w, canvas.h),
        dst,
        frame: frame.clone(),
    });
    frame
}

/// Последний собранный кадр ролика с тем, из чего он собран ([`movie_frame_ui`]).
pub(in crate::level::scene) struct MovieUiCache {
    px: Vec<u32>,
    size: (u32, u32),
    dst: [i32; 4],
    frame: crate::level::ui::UiFrame,
}

/// Последний кадр экрана загрузки ([`crate::shell::loading_screen::LoadingHold`]) как интерфейсный слой — ТЕМ ЖЕ вьюпортом, каким его показывал презентер (родной размер или целый множитель, [`crate::shell::loading_screen::loading_viewport_mode`]): иначе снятие экрана двинуло бы картинку на кадр.
/// `width`/`height` — логический холст интерфейса, `ui_scale` — его множитель к пикселям поверхности.
pub(in crate::level::scene) fn loading_frame_ui(
    canvas: &Canvas,
    width: u32,
    height: u32,
    ui_scale: f32,
) -> crate::level::ui::UiFrame {
    loading_frame_ui_in(
        crate::shell::loading_screen::loading_viewport_mode(),
        canvas,
        width,
        height,
        ui_scale,
    )
}

/// [`loading_frame_ui`] для заданного способа вывода. Размытые поля ([`skin_ui::scene::CanvasPresentation::backdrop_percent`]) — отдельный первый quad на весь логический холст: размытая копия кадра, растянутая билинейно на ЦПУ до четверти окна (интерфейсный слой выбирает ближайший пиксель, а 96-пиксельная картинка фона дала бы ступеньки).
pub(in crate::level::scene) fn loading_frame_ui_in(
    mode: skin_ui::scene::CanvasPresentation,
    canvas: &Canvas,
    width: u32,
    height: u32,
    ui_scale: f32,
) -> crate::level::ui::UiFrame {
    let scale = ui_scale.max(1.0);
    let surface = (
        (width as f32 * scale).round() as u32,
        (height as f32 * scale).round() as u32,
    );
    // HD-кадр: вьюпорт — тем же нецелым вписыванием, каким его показал презентер, а сам кадр сначала уменьшается до размера вьюпорта усреднением (интерфейсный слой выбирает ближайший пиксель, 3200×2400 дали бы алиасинг).
    let viewport = skin_ui::window::canvas_viewport_scaled(
        mode,
        surface,
        (canvas.logical_w(), canvas.logical_h()),
        canvas.scale,
    );
    let reduced;
    let canvas = if canvas.scale > 1 && viewport.width != 0 && viewport.height != 0 {
        reduced = skin_ui::raster::downscale_area(canvas, viewport.width, viewport.height);
        &reduced
    } else {
        canvas
    };
    let to_ui = |pixels: u32| (pixels as f32 / scale).round() as i32;
    let mut frame = canvas_quad_ui(
        canvas,
        "loading-hold",
        [
            to_ui(viewport.x),
            to_ui(viewport.y),
            to_ui(viewport.x + viewport.width),
            to_ui(viewport.y + viewport.height),
        ],
    );
    let has_margins = viewport.width < surface.0 || viewport.height < surface.1;
    let Some(percent) = mode.backdrop_percent().filter(|_| has_margins) else {
        return frame;
    };
    let small = skin_ui::backdrop::blurred_backdrop(canvas, surface, percent);
    let smooth =
        skin_ui::backdrop::upscale_bilinear(&small, (width / 4).max(1), (height / 4).max(1));
    let mut backdrop = canvas_quad_ui(
        &smooth,
        "loading-hold-backdrop",
        [0, 0, width as i32, height as i32],
    );
    // Фон рисуется первым, чёткая картинка поверх: её текстура идёт вторым номером.
    for quad in &mut frame.quads {
        quad.texture += 1;
    }
    backdrop.textures.append(&mut frame.textures);
    backdrop.quads.append(&mut frame.quads);
    backdrop
}

/// Один непрозрачный quad с CPU-холстом в прямоугольнике `dst` логического холста; текстура эфемерная (ключ с [`crate::level::ui_pass::EPHEMERAL_KEY_PREFIX`]).
fn canvas_quad_ui(canvas: &Canvas, name: &str, dst: [i32; 4]) -> crate::level::ui::UiFrame {
    // ARGB (`0xAARRGGBB`) -> байты R, G, B, A: два канала меняются местами, остальные остаются; без ветвлений, цикл векторизуется.
    let mut rgba = vec![0u8; canvas.px.len() * 4];
    for (out, &argb) in rgba.chunks_exact_mut(4).zip(&canvas.px) {
        let swapped = (argb & 0xFF00_FF00) | ((argb >> 16) & 0xFF) | ((argb & 0xFF) << 16);
        out.copy_from_slice(&swapped.to_le_bytes());
    }
    let Ok(image) = DecodedTexture::new(canvas.w, canvas.h, rgba) else {
        return crate::level::ui::UiFrame::default();
    };
    crate::level::ui::UiFrame {
        textures: vec![crate::level::ui::UiTexture {
            key: format!("{}{name}", crate::level::ui_pass::EPHEMERAL_KEY_PREFIX),
            image: Arc::new(image),
        }],
        quads: vec![crate::level::ui::UiQuad {
            texture: 0,
            dst,
            src: [0, 0, canvas.w as i32, canvas.h as i32],
            color: [1.0, 1.0, 1.0, 1.0],
            blend: crate::level::ui::UiBlend::Picture,
        }],
    }
}

pub(in crate::level::scene) fn clear_error_frame(frame: &mut GpuFrame<'_>) {
    let _pass = frame
        .encoder
        .begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("level GPU error clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: frame.color,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.65,
                        g: 0.0,
                        b: 0.0,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            multiview_mask: None,
            timestamp_writes: None,
        });
}

#[cfg(test)]
mod perf_tests {
    use super::*;
    use crate::testkit;

    fn player_ready() -> GameScene {
        let mut scene = testkit::load_china_town();
        testkit::quiet_after_load();
        for _ in 0..32 {
            if scene.debug_perf_controllable() {
                return scene;
            }
            testkit::tick(&mut scene, testkit::DT);
        }
        panic!("fixture never reached player control");
    }

    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn perf_controllable_rejects_modal_question() {
        let mut scene = player_ready();
        let question = crate::shell::question_box::QuestionBox::ask(
            &scene.level.assets,
            &scene.level.strings,
            "Покинуть карту?".to_owned(),
            (800, 600),
        )
        .expect("поставочный QuestionBox");
        scene.questions.exit = Some(level_exit::ExitQuestion { question, slot: 1 });
        assert!(!scene.debug_perf_controllable());
        scene.questions.exit = None;
        assert!(scene.debug_perf_controllable());
    }

    #[test]
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    fn perf_controllable_rejects_open_screen() {
        let mut scene = player_ready();
        scene
            .ui
            .screens
            .show(crate::logic::screens::GameScreenState::Journal);
        assert!(!scene.level_frame_hidden(), "проверяем экран, а не занавес");
        assert!(!scene.debug_perf_controllable());
        scene
            .ui
            .screens
            .show(crate::logic::screens::GameScreenState::None);
        assert!(scene.debug_perf_controllable());
    }
}
