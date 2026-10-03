//! Интерфейс: внутриигровое меню, сохранение и загрузка.

use crate::level::scene::*;

impl GameScene {
    /// B3 ≙ `sub_56B350`, the whole of what `M` and HUD button 8 do.
    ///
    /// The original: `MenuMgr::ic_State::set(0, …)` clears the four tip lines, `FormMgr::enter_options`
    /// parks `OptionsDlg` as the PENDING form (which is what pauses the level), and
    /// `sub_466610(gs, 8, 1)` lights the HUD's own menu button. This port has no `FormMgr`, so the
    /// pause is [`Self::tick`]'s own check on this field.
    ///
    /// Mode **1** is `0x4651E6`'s literal `push 1`, read in the disassembler — Hex-Rays prints
    /// `sub_4807E0(5)` there because it glued the `push 1` to the previous call
    ///
    /// Idempotent: a second `M` while the menu is up must not rebuild it. In the original that
    /// cannot happen at all (the level's input manager is not ticked), and
    /// [`Self::pump_ingame_menu`] reproduces that by swallowing the key — this guard is the belt to
    /// that braces.
    pub(in crate::level::scene) fn open_ingame_menu(&mut self) {
        use crate::shell::options_screen::{OptionsMode, OptionsScreenView};
        if self.options.is_some() {
            return;
        }
        // Под концом игры меню игрока не открывается — в оригинале до `sub_56B350`
        // дело не доходит вовсе (менеджер ввода уровня мёртв вместе с кадром `sub_402CF0`).
        // Гейт ввода уже глотает `M`/`Esc`; это пояс на том ремне.
        if self.game_ended.is_some() {
            return;
        }
        // M8 block 9: not over the hidden-movement curtain. `HMForm` is the current form there, so
        // the game form's input manager is not running and `sub_56B350` cannot be reached at all --
        // and `interface_overlay` gives the curtain the whole frame, so a menu opened here would be
        // an invisible modal.
        if self.forms.curtain_up(self.screens) {
            return;
        }
        // The dialog is BUILT ONCE and parked when it closes — `sub_465160` creates the child
        // `OptionsScreen` lazily ("create if needed") and `back` is `controller->slot1()`, which
        // sets `active := false` and nothing else: no `Apply`, no `Revert`, `dirtyNew` left standing
        // So in the original «подвигал гамму → back →
        // снова `M`» shows the slider WHERE IT WAS DRAGGED, and the next `ok` applies those older
        // edits. Rebuilding here threw all of that away, along with the chosen tip of the day and
        // the open tab.
        let view = match self.parked_options.take() {
            Some(view) => view,
            None => {
                let config = crate::core::config::registry_snapshot();
                let Some(view) =
                    OptionsScreenView::open(&self.assets, OptionsMode::InGame, &config)
                else {
                    // Диагностика загрузчика ресурса — только stderr.
                    self.tech_note("экран настроек не загружен");
                    return;
                };
                view
            }
        };
        // The dialog's art is named by NO sheet `load_interface` censused, so it has to be pulled
        // in here or the quad builder would silently draw nothing at all.
        let assets = view.assets();
        for picture in &assets.pictures {
            self.ensure_picture(picture);
        }
        for face in &assets.fonts {
            self.ensure_font(face);
        }
        self.options = Some(view);
        // ⛔ Drop every key this scene thinks is HELD, exactly as the `Esc` cascade already does one
        // rung earlier.
        //
        // The original has no such line and needs none: `byte_70DC88[DIK]` is an array DirectInput
        // keeps current whether or not anything reads it, so by the time the menu closes it already
        // says what the player's fingers say. This port rebuilds that array from EVENTS
        // (`PressedKeys::set`), and `Self::pump_ingame_menu` swallows events -- including the
        // `Released` edge of a key that was down when the menu opened. Without this line, holding an
        // arrow, pressing `M` and then letting the arrow go left `pressed` stuck: `drive_camera_input`
        // runs ABOVE the pause in `Self::tick`, so the camera slid the whole time the menu was up
        // and went on sliding after it closed, until the player pressed and released that key again.
        //
        // The mouse never had the bug -- `Self::on_event` latches `held_mouse_buttons` BEFORE the
        // overlay guard. This is the keyboard half of that same latch.
        self.pressed.clear();
        // ≙ `sub_466610(gameScreen, 8, 1)`: the HUD's `menu` pair lights while the menu is up.
        if let Some(hud) = self.hud.as_mut() {
            hud.set_toggle(crate::level::hud::MENU_BUTTON, true);
        }
        eprintln!("kdr level {}: in-game menu opened", self.level_name);
    }

    /// ≙ the tail of `FormMgr::pump` that drops the overlay plus `GameForm::on_enter`
    /// (`sub_56F9F0`), whose own first act is `sub_466610(gs, 8, 0)`.
    pub(in crate::level::scene) fn close_ingame_menu(&mut self) {
        // Parked, not dropped — see [`Self::open_ingame_menu`]. `self.options` stays the "is the
        // dialog UP" flag every other reader treats it as; this only moves the object aside.
        self.parked_options = self.options.take();
        self.question = None;
        // Вопрос ушёл вместе с меню — «чей это был вопрос» тоже.
        self.resave_question = None;
        if let Some(hud) = self.hud.as_mut() {
            hud.set_toggle(crate::level::hud::MENU_BUTTON, false);
        }
    }

    /// ≙ хвост `LooseGameAct` (`0x6332F0`): модальное окно опций в режиме 2.
    ///
    /// `[ПСК]` `Screens::show(7)` + `setMode(2)` — а это ТА ЖЕ дочь `GameScreen`, которую `M`
    /// открывает в режиме 1 ([`Self::open_ingame_menu`]); `setMode(2)` переставляет кнопки
    /// («видны только `ok`/`cancel`»), а панелью открывания становится `SaveLoad`
    /// (`recon-ingame-menu` §3.2, таблица режимов). У порта режим вшит в экземпляр
    /// ([`crate::shell::options_screen::OptionsMode`]), поэтому «тот же экземпляр, другой
    /// режим» — новый экземпляр
    /// [`crate::shell::options_screen::OptionsMode::LoadOnly`]; припаркованный
    /// режим-1-dialog при этом УХОДИТ, как и вело бы «перенацеливание» единственного ребёнка.
    ///
    /// ⛔ Припаркованные ползунки режима 1 при этом теряются — в оригинале их сохранил бы
    /// переиспользованный ребёнок. На шипнутых данных окно режима 2 открывается один раз за жизнь
    /// процесса (флаг конца игры пишут только два акта, и после него уровень живёт до сноса), так
    /// что расхождение ненаблюдаемо; открытое до смерти меню закрывается `cancel`'ом и парка не
    /// оставляет.
    pub(in crate::level::scene) fn open_end_of_game_dialog(&mut self) {
        use crate::shell::options_screen::{OptionsMode, OptionsScreenView};
        let config = crate::core::config::registry_snapshot();
        self.parked_options = None;
        let Some(mut view) = OptionsScreenView::open(&self.assets, OptionsMode::LoadOnly, &config)
        else {
            // Экран не собрался (нет `OptionsScreen.txt`) — флаг всё равно поднят, уровень
            // замер; окно нечем показать, и это то же «честное обеднение», что у
            // [`Self::open_ingame_menu`].
            eprintln!(
                "kdr level {}: game over -- OptionsScreen.txt не собрался, окно режима 2 нечем показать",
                self.level_name
            );
            return;
        };
        // Арт диалога не назван ни одним листом `load_interface` — догружаем, как режим 1.
        let assets = view.assets();
        for picture in &assets.pictures {
            self.ensure_picture(picture);
        }
        for face in &assets.fonts {
            self.ensure_font(face);
        }
        // HiDPI: раскладка диалога — в логическом холсте.
        let (width, height) = self.ui_canvas_i32();
        view.layout(width, height);
        self.options = Some(view);
    }

    /// ≙ «снос `GameScreen` → главное меню»: уровень уходит целиком, остаётся форма меню.
    /// Тот же хвост, что у «да» в вопросах выхода (`sub_4654D0` → родителя `GameScreen`).
    /// Зовёт его из трёх мест: «да» в вопросе `exit`, `Esc` и `ok` режима 2
    /// ([`Self::pump_ingame_menu`]).
    pub(in crate::level::scene) fn switch_to_main_menu(&mut self) -> SceneCmd {
        self.close_ingame_menu();
        self.captured = false;
        self.pressed.clear();
        SceneCmd::Switch(SceneNode::Canvas(Box::new(MenuScene::open(
            self.assets.clone(),
            "MainMenu",
            crate::core::config::registry_snapshot(),
        ))))
    }

    /// Открыть модальный вопрос НАД окном меню — общий хвост
    /// `exit` (`mm_exitfromgame`, `sub_47EFE0`) и перезаписи занятого слота
    /// (`mm_resaving`, `sub_47DC30` → `sub_47A9C0`). Второй аргумент — «чей» вопрос:
    /// `Some(slot)` — перезапись слота, `None` — выход.
    pub(in crate::level::scene) fn open_ingame_question(
        &mut self,
        key: &str,
        resave_slot: Option<crate::logic::saves::SaveSlot>,
    ) {
        let (width, height) = self.ui_canvas_i32();
        self.question = crate::shell::question_box::QuestionBox::open(
            &self.assets,
            &self.strings,
            key,
            (width, height),
        );
        self.resave_question = resave_slot;
        if let Some(question) = self.question.as_ref() {
            let assets = question.assets();
            let (pictures, fonts) = (assets.pictures, assets.fonts);
            for picture in &pictures {
                self.ensure_picture(picture);
            }
            for face in &fonts {
                self.ensure_font(face);
            }
        }
    }

    /// Перечитать строки слотов в ОТКРЫТУЮ панель сейвов.
    /// Меню закрыто (`options` нет) — делать нечего: перечитывание случится при открытии.
    pub(in crate::level::scene) fn refresh_save_slots(&mut self) {
        let rows = crate::logic::saves::slot_rows(&self.saves_dir, &self.assets);
        if let Some(view) = self.options.as_mut() {
            view.refresh_save_slots(rows.to_vec());
        }
    }

    /// Записать сейв в слот — общий хвост кнопки `save` панели, F5
    /// и «да» вопроса `mm_resaving`.
    ///
    /// §A2 аудита 2026-09-28: гейт «мир осел» СНЯТ — у оригинала тракт записи
    /// (`sub_465200` → `sub_50EC10`) не проверяет НИЧЕГО: модальность экрана держит мир
    /// стоячим (у порта — заморозка в [`Self::tick`] при открытом меню), и сохранение из
    /// меню всегда снимает консистентный мир. Отказ остался один — нет живой кампании.
    pub(in crate::level::scene) fn perform_ui_save(&mut self, slot: crate::logic::saves::SaveSlot) {
        match self.snapshot() {
            Ok(data) => {
                let path = crate::logic::saves::slot_path(&self.saves_dir, slot);
                match crate::logic::saves::save_to_file(path, &data) {
                    Ok(()) => {
                        // `str_res` здесь недоступен (это метод trait-impl ScriptWorld) —
                        // читается та же таблица напрямую.
                        let line = self.strings.get("mm_gamesaved").to_owned();
                        self.post_message(if line.is_empty() {
                            String::from("Игра сохранена.")
                        } else {
                            line
                        });
                    }
                    Err(error) => {
                        self.post_message(format!("Сохранение невозможно: {error}."));
                    }
                }
            }
            Err(error) => {
                self.post_message(format!("Сохранение невозможно: {error}."));
            }
        }
        self.refresh_save_slots();
    }

    /// Загрузить слот из окна игры — `ok` панели в стратегии загрузки.
    /// Успех ≙ `OptionsScreen+160 = 2`: уровень СНОСИТСЯ целиком и строится заново из сейва
    /// ([`LoadingScene::saved_node`] → [`Self::load_saved_debug_with_progress`]). Отказ
    /// чтения (`Wrong save version`-класс) остаётся сообщением на панели — процесс жив.
    pub(in crate::level::scene) fn ui_load_slot(
        &mut self,
        slot: crate::logic::saves::SaveSlot,
    ) -> SceneCmd {
        let path = crate::logic::saves::slot_path(&self.saves_dir, slot);
        match crate::logic::saves::load_from_file(path) {
            Ok(data) => {
                self.close_ingame_menu();
                self.captured = false;
                self.pressed.clear();
                SceneCmd::Switch(crate::shell::loading_screen::LoadingScene::saved_node(
                    self.assets.clone(),
                    data,
                    DebugOptions::default(),
                    self.system_config.clone(),
                ))
            }
            Err(error) => {
                if let Some(view) = self.options.as_mut() {
                    view.set_saveload_error(error.to_string());
                }
                SceneCmd::Redraw
            }
        }
    }

    /// F5 (DIK `0x3F`, `0x70DBC7`) — квиксейв (`sub_465200(shell, 0, 1)`).
    /// §A2(б) аудита 2026-09-28: слот записи — более СТАРЫЙ из `save0`/`save1` по mtime
    /// (`saves::quick_save_target`, ≙ `sub_4649F0`), подпись записи — `os_quicksave`;
    /// быстрого слота-файла у оригинала нет, после записи слот становится «свежее».
    /// Гейта «мир осел» больше нет (см. [`Self::perform_ui_save`]).
    pub(in crate::level::scene) fn quicksave(&mut self) {
        let slot = crate::logic::saves::quick_save_target(&self.saves_dir);
        self.perform_ui_save(slot);
    }

    /// F9 (DIK `0x43`, `0x70DBCB`) — квиклоад (`sub_465200(shell, 0, 0)`).
    /// §A2(б): источник — более СВЕЖИЙ из `save0`/`save1` (`saves::quick_load_source`)
    /// — после F5 это только что записанный слот. Файл читается сразу: отказ — строка в
    /// ленту, мир жив; успех — тот же снос уровня, что у кнопки «загрузить».
    pub(in crate::level::scene) fn quickload(&mut self) -> SceneCmd {
        let slot = crate::logic::saves::quick_load_source(&self.saves_dir);
        let path = crate::logic::saves::slot_path(&self.saves_dir, slot);
        match crate::logic::saves::load_from_file(path) {
            Ok(data) => {
                self.captured = false;
                self.pressed.clear();
                SceneCmd::Switch(crate::shell::loading_screen::LoadingScene::saved_node(
                    self.assets.clone(),
                    data,
                    DebugOptions::default(),
                    self.system_config.clone(),
                ))
            }
            Err(error) => {
                self.post_message(format!("Загрузка невозможна: {error}."));
                SceneCmd::Redraw
            }
        }
    }

    /// B3: one input event, while the in-game menu is up.
    ///
    /// `Some(cmd)` means the event was CONSUMED. Everything is, except the events the window
    /// itself owns (resize, focus, close) — in the original the level's input manager is not ticked
    /// at all while `OptionsDlg` is the pending form (`sub_54F6E0`), so no gameplay key and no
    /// tactical click can reach the world. `Esc` is the one key the overlay's own tick reads
    /// (`sub_54F770`: `byte_70DB89` -> `controller->slot1()`), and it closes the menu.
    pub(in crate::level::scene) fn pump_ingame_menu(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        use crate::shell::options_screen::{OptionsOutcome, EXIT_QUESTION_KEY};
        use crate::shell::question_box::Answer;

        // Window pixels, exactly like `Self::screen_click` and `Hud::hit_test`: this port has no
        // fixed interface resolution (`crate::logic::interface::Screen::sheet`'s own doc), every
        // in-game sheet is laid out at the LIVE size, and the overlay is centred in it -- so the
        // dialog has to be re-centred before it is asked about a point.
        self.layout_overlays();
        let point = self.cursor_screen.map(|(x, y)| (x as i32, y as i32));

        // The confirmation is modal OVER the settings dialog: while it is up nothing else sees the
        // mouse. **[ВЫВ]** that `sub_47A9C0` gets that by running its own modal loop -- the recon
        // left it unread and the call graph is the only evidence; see
        // [`crate::shell::question_box`]'s module doc for exactly how thin that is.
        if self.question.is_some() {
            // ⌨️ One answer, two inputs: the mouse arm below and the `Y`/`N` arm after it both end
            // up in the SAME `match answer`, exactly as `sub_476CC0` (slot 41) and `sub_477370`
            // (slot 37) both write `QuestionBox+0x60`.
            let answer = match event {
                UiEvent::MouseButton {
                    button: UiMouseButton::Left,
                    state,
                } => {
                    // ⛔ CONSUMED even when the cursor position is not known yet: `cursor_screen` is
                    // filled by `UiEvent::CursorPosition` alone, so it is `None` until the mouse
                    // first moves -- and a `None` answered with `?` would let that click fall
                    // through into the tactical world THROUGH a modal question. The window is
                    // narrow, but the guard promises to swallow everything.
                    let (Some((x, y)), Some(question)) = (point, self.question.as_mut()) else {
                        return Some(SceneCmd::Continue);
                    };
                    if *state == UiElementState::Pressed {
                        question.on_mouse_down(x, y);
                        return Some(SceneCmd::Redraw);
                    }
                    question.on_mouse_up(x, y)
                }
                // ⌨️ `Y`/`N` ≙ slot 37 (`sub_477370`) — see [`QuestionBox::on_event`]. Only those
                // two keys mean anything: `Esc` included, every other key is still SWALLOWED
                // (`Answer::Pending` -> `Continue`), which is what this block did with the whole
                // keyboard before.
                UiEvent::Key { .. } => {
                    let Some(question) = self.question.as_mut() else {
                        return Some(SceneCmd::Continue);
                    };
                    match question.on_event(event) {
                        Answer::Pending => return Some(SceneCmd::Continue),
                        answered => answered,
                    }
                }
                // Every other event is swallowed: the question has to be answered.
                // ⛔ `Focused` is NOT one of them — it belongs to the window, and it is what cancels
                // a press the player made and then Alt-Tabbed away from (`Self::on_event`'s own
                // `Focused(false)` arm calls [`QuestionBox::on_focus_lost`]). Swallowing it here
                // left that press live, so the release arriving with the focus answered the
                // question nobody had clicked twice.
                UiEvent::Resized { .. }
                | UiEvent::ScaleFactorChanged { .. }
                | UiEvent::Focused(_)
                | UiEvent::Close => return None,
                UiEvent::CursorPosition { .. } => return None,
                _ => return Some(SceneCmd::Continue),
            };
            return Some(match answer {
                // «да» ≙ `OptionsScreen+160 := 1` -> `GameScreen` slot 12 (`sub_4654D0`)
                // asking ITS parent to tear the whole `GameScreen` down.
                // «да» вопроса `mm_resaving` — ДРУГОЙ «да»: не снос
                // уровня, а записать сейв в занятый слот (тот же строй, что у оригинала,
                // где у каждого окна свой слот-обработчик «да»).
                Answer::Yes => {
                    if let Some(slot) = self.resave_question.take() {
                        self.question = None;
                        self.perform_ui_save(slot);
                        SceneCmd::Redraw
                    } else {
                        self.switch_to_main_menu()
                    }
                }
                // «нет» -- back to the menu, level untouched.
                Answer::No => {
                    self.question = None;
                    self.resave_question = None;
                    SceneCmd::Redraw
                }
                Answer::Pending => SceneCmd::Redraw,
            });
        }

        if let UiEvent::CursorPosition { .. } = event {
            // Not consumed: [`Self::place_own_cursor`] is what records the position, dirties the
            // pick and shows the dialog where the cursor is now — one writer for all three, so the
            // dialog follows the cursor the player SEES rather than the OS pointer. It used to be
            // done here, from `physical` directly; the move happened when the cursor stopped being
            // the OS pointer at all (`Self::cursor_screen`'s own doc).
            return None;
        }

        match event {
            UiEvent::Key {
                code: KeyCode::Escape,
                state: UiElementState::Pressed,
                ..
            } => {
                // В режиме 2 `Esc` — не «закрыть и вернуться» (игра кончена,
                // возвращаться некуда), а «снос `GameScreen` → главное меню».
                if self.game_ended.is_some() {
                    return Some(self.switch_to_main_menu());
                }
                self.close_ingame_menu();
                Some(SceneCmd::Redraw)
            }
            // ⛔ Every other key, `M` included. In the original `M` cannot reopen the menu because
            // `sub_56A420` is not running at all while the overlay is up.
            UiEvent::Key { .. } => Some(SceneCmd::Continue),
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                // Same rule as the question above: a click before the first `CursorPosition` event
                // is SWALLOWED, not passed down to the level.
                let Some((x, y)) = point else {
                    return Some(SceneCmd::Continue);
                };
                let mut config = crate::core::config::registry()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let Some(view) = self.options.as_mut() else {
                    drop(config);
                    return Some(SceneCmd::Continue);
                };
                let outcome = if *state == UiElementState::Pressed {
                    view.on_mouse_down(x, y, &mut config)
                } else {
                    view.on_mouse_up(x, y, &mut config)
                };
                drop(config);
                Some(match outcome {
                    // ≙ `back` -> `controller->slot1()` -> `OptionsDlg::onDone` (`sub_5500F0`):
                    // the overlay goes away and the level resumes.
                    OptionsOutcome::Close => {
                        self.close_ingame_menu();
                        SceneCmd::Redraw
                    }
                    // Панель сейвов открыта — строки перечитываются
                    // (файлы могли измениться с прошлого показа).
                    OptionsOutcome::SaveLoadOpened => {
                        self.refresh_save_slots();
                        SceneCmd::Redraw
                    }
                    // `ok` панели в стратегии ЗАПИСИ. Занятый слот
                    // сначала спрашивает (`mm_resaving`, `sub_47DC30` → `sub_47A9C0`), пустой
                    // пишется сразу. Обе ветки остаются в меню.
                    OptionsOutcome::SaveSlot(slot) => {
                        if saves::slot_path(&self.saves_dir, slot).is_file() {
                            self.open_ingame_question("mm_resaving", Some(slot));
                        } else {
                            self.perform_ui_save(slot);
                        }
                        SceneCmd::Redraw
                    }
                    // `ok` панели в стратегии ЗАГРУЗКИ ≙
                    // `OptionsScreen+160 = 2` — снос уровня и пересборка из сейва. Отказ
                    // чтения остаётся сообщением на панели: процесс жив.
                    OptionsOutcome::LoadSlot(slot) => self.ui_load_slot(slot),
                    OptionsOutcome::ConfirmExit => {
                        self.open_ingame_question(EXIT_QUESTION_KEY, None);
                        SceneCmd::Redraw
                    }
                    OptionsOutcome::Redraw => SceneCmd::Redraw,
                    OptionsOutcome::Idle => SceneCmd::Continue,
                    // ⛔ Вышел из употребления в `ok` режима 2 теперь несёт слот
                    // ([`OptionsOutcome::LoadSlot`]); прежнее «грузить = уйти в меню» было
                    // заглушкой времён, когда сейвов у порта не было.
                    OptionsOutcome::Load => SceneCmd::Continue,
                })
            }
            UiEvent::MouseButton { .. }
            | UiEvent::Wheel(_)
            | UiEvent::RelativeMouseMotion { .. } => Some(SceneCmd::Continue),
            // Window-level events belong to the window, not to the dialog.
            _ => None,
        }
    }
}
