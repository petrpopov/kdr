//! Интерфейс: внутриигровое меню, сохранение и загрузка.

use crate::level::scene::*;

impl GameScene {
    /// ≙ `sub_56B350`, всё, что делают `M` и кнопка 8 HUD. Оригинал: `MenuMgr::ic_State::set(0, …)` чистит четыре строки подсказки, `FormMgr::enter_options` паркует `OptionsDlg` как PENDING-форму (это и ставит уровень на паузу), `sub_466610(gs, 8, 1)` зажигает кнопку меню HUD. У порта `FormMgr` нет, пауза — собственная проверка [`Self::tick`] по этому полю. Режим 1 — литеральный `push 1` в `0x4651E6`, прочитанный дизассемблером (Hex-Rays печатает там `sub_4807E0(5)`, склеив `push 1` с предыдущим вызовом). Идемпотентно: второе `M` при поднятом меню не пересобирает его; у оригинала это невозможно вовсе (менеджер ввода уровня не тикается), [`Self::pump_ingame_menu`] повторяет это, глотая клавишу — защита поверх защиты.
    pub(in crate::level::scene) fn open_ingame_menu(&mut self) {
        use crate::shell::options_screen::{OptionsMode, OptionsScreenView};
        if self.shell.options.is_some() {
            return;
        }
        // Под концом игры меню игрока не открывается: у оригинала до `sub_56B350` дело не доходит (менеджер ввода уровня мёртв вместе с кадром `sub_402CF0`). Гейт ввода уже глотает `M`/`Esc`; это страховка поверх.
        if self.shell.game_ended.is_some() {
            return;
        }
        // Не над занавесом скрытого движения: там текущая форма `HMForm`, менеджер ввода игровой формы не работает и `sub_56B350` недостижим, а `interface_overlay` отдаёт занавесу весь кадр — открытое здесь меню было бы невидимой модалкой.
        if self.ui.forms.curtain_up(self.ui.screens) {
            return;
        }
        // Диалог СТРОИТСЯ ОДИН РАЗ и паркуется при закрытии: `sub_465160` создаёт дочерний `OptionsScreen` лениво («создать, если нужно»), а `back` — `controller->slot1()`, ставящий `active := false` и ничего больше (ни `Apply`, ни `Revert`, `dirtyNew` остаётся). Поэтому у оригинала «подвигал гамму → back → снова `M`» показывает ползунок ТАМ, ГДЕ ЕГО ПОТЯНУЛИ, и следующий `ok` применит те правки. Пересборка выбрасывала всё это вместе с выбранным советом дня и открытой вкладкой.
        // Припаркованный диалог открывается заново на подсказке, а не на панели, где его закрыли: оригинал при КАЖДОМ открытии зовёт `setMode(1)` ({ДИЗ} `sub_54FBC0` `0x54FD09`), см. [`OptionsScreenView::reenter_mode`].
        let view = match self.shell.parked_options.take() {
            Some(mut view) => {
                view.reenter_mode();
                view
            }
            None => {
                let config = crate::core::config::registry_snapshot();
                let Some(view) =
                    OptionsScreenView::open(&self.level.assets, OptionsMode::InGame, &config)
                else {
                    // Диагностика загрузчика ресурса — только stderr.
                    self.tech_note("экран настроек не загружен");
                    return;
                };
                view
            }
        };
        // Арт диалога не назван ни одним листом, который перечислил `load_interface`: подгружаем здесь, иначе построитель квадов молча ничего не нарисует.
        let assets = view.assets();
        for picture in &assets.pictures {
            self.ensure_picture(picture);
        }
        for face in &assets.fonts {
            self.ensure_font(face);
        }
        self.shell.options = Some(view);
        // Сбросить каждую клавишу, которую сцена считает ЗАЖАТОЙ — как это уже делает каскад `Esc` ступенью раньше. У оригинала такой строки нет и не нужно: `byte_70DC88[DIK]` — массив, который DirectInput держит актуальным, читает его кто-то или нет, и к закрытию меню он уже говорит то, что говорят пальцы игрока. Порт строит этот массив из СОБЫТИЙ (`PressedKeys::set`), а `Self::pump_ingame_menu` глотает события, включая ребро `Released` клавиши, зажатой к открытию меню. Без строки зажатая стрелка + `M` + отпускание стрелки оставляли `pressed` залипшим: `drive_camera_input` идёт ВЫШЕ паузы в `Self::tick`, камера ехала всё время, пока меню открыто, и после закрытия — до повторного нажатия и отпускания клавиши. Мышь ошибке не подвержена: `Self::on_event` защёлкивает `held_mouse_buttons` ДО гейта оверлея; это клавиатурная половина той же защёлки.
        self.input.pressed.clear();
        // ≙ `sub_47B760(0, nullptr ×4)` — первая строка `sub_56B350`: курсор становится стрелкой без подсказок, цель под ним сбрасывается сразу, а не с первым кадром ([`Self::game_form_under_modal`]).
        self.cursor.pick = None;
        self.cursor.pick_dirty = true;
        // ≙ `sub_466610(gameScreen, 8, 1)`: пара `menu` HUD горит, пока меню поднято.
        if let Some(hud) = self.ui.hud.as_mut() {
            hud.set_toggle(crate::level::hud::MENU_BUTTON, true);
        }
        eprintln!("kdrport level {}: in-game menu opened", self.level.name);
    }

    /// ≙ хвост `FormMgr::pump`, снимающий оверлей, плюс `GameForm::on_enter` (`sub_56F9F0`), чьё первое действие — `sub_466610(gs, 8, 0)`.
    pub(in crate::level::scene) fn close_ingame_menu(&mut self) {
        // Паркуется, а не сбрасывается (см. [`Self::open_ingame_menu`]): `self.shell.options` остаётся флагом «диалог ПОДНЯТ», который читают все; здесь объект только отодвигается.
        self.shell.parked_options = self.shell.options.take();
        // Вопрос ушёл вместе с меню — «чей это был вопрос» (`resave`) тоже.
        self.questions.menu = None;
        if let Some(hud) = self.ui.hud.as_mut() {
            hud.set_toggle(crate::level::hud::MENU_BUTTON, false);
        }
    }

    /// ≙ хвост `LooseGameAct` (`0x6332F0`): модальное окно опций в режиме 2. `{ПСК}` `Screens::show(7)` + `setMode(2)` — та же дочь `GameScreen`, что `M` открывает в режиме 1 ([`Self::open_ingame_menu`]); `setMode(2)` переставляет кнопки (видны только `ok`/`cancel`), панель открывания — `SaveLoad` (`recon-ingame-menu` §3.2). У порта режим вшит в экземпляр ([`crate::shell::options_screen::OptionsMode`]), поэтому «тот же экземпляр, другой режим» — новый [`crate::shell::options_screen::OptionsMode::LoadOnly`]; припаркованный диалог режима 1 УХОДИТ, как вело бы перенацеливание единственного ребёнка.
    /// ОТСТУПЛЕНИЕ: припаркованные ползунки режима 1 теряются (у оригинала их сохранил бы переиспользованный ребёнок). На шипнутых данных окно режима 2 открывается один раз за жизнь процесса (флаг конца игры пишут два акта, и после него уровень живёт до сноса), расхождение ненаблюдаемо; открытое до смерти меню закрывается `cancel`'ом и парка не оставляет.
    pub(in crate::level::scene) fn open_end_of_game_dialog(&mut self) {
        use crate::shell::options_screen::{OptionsMode, OptionsScreenView};
        let config = crate::core::config::registry_snapshot();
        self.shell.parked_options = None;
        let Some(mut view) =
            OptionsScreenView::open(&self.level.assets, OptionsMode::LoadOnly, &config)
        else {
            // Экран не собрался (нет `OptionsScreen.txt`): флаг всё равно поднят, уровень замер; окно нечем показать — то же «честное обеднение», что у [`Self::open_ingame_menu`].
            eprintln!(
                "kdrport level {}: game over -- OptionsScreen.txt не собрался, окно режима 2 нечем показать",
                self.level.name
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
        self.shell.options = Some(view);
        // Режим 2 открывается СРАЗУ на панели сейвов, кнопки `load` (и её [`OptionsOutcome::SaveLoadOpened`]) в нём нет: строки слотов читаются здесь, как у списка сейвов главного меню. Без этого окно поражения показывало пустой список при живых сейвах.
        self.refresh_save_slots();
    }

    /// ≙ «снос `GameScreen` → главное меню»: уровень уходит целиком, остаётся форма меню. Тот же хвост, что у «да» в вопросах выхода (`sub_4654D0` → родителя `GameScreen`); зовётся из трёх мест: «да» в вопросе `exit`, `Esc` и `ok` режима 2 ([`Self::pump_ingame_menu`]).
    pub(in crate::level::scene) fn switch_to_main_menu(&mut self) -> SceneCmd {
        self.close_ingame_menu();
        self.input.captured = false;
        self.input.pressed.clear();
        SceneCmd::Switch(SceneNode::Canvas(Box::new(MenuScene::open(
            self.level.assets.clone(),
            "MainMenu",
            crate::core::config::registry_snapshot(),
        ))))
    }

    /// Модальный вопрос НАД окном меню — общий хвост `exit` (`mm_exitfromgame`, `sub_47EFE0`) и перезаписи занятого слота (`mm_resaving`, `sub_47DC30` → `sub_47A9C0`). Второй аргумент — «чей» вопрос: `Some(slot)` — перезапись слота, `None` — выход.
    pub(in crate::level::scene) fn open_ingame_question(
        &mut self,
        key: &str,
        resave_slot: Option<crate::logic::saves::SaveSlot>,
    ) {
        let (width, height) = self.ui_canvas_i32();
        self.questions.menu = crate::shell::question_box::QuestionBox::open(
            &self.level.assets,
            &self.level.strings,
            key,
            (width, height),
        )
        .map(|question| MenuQuestion {
            question,
            resave: resave_slot,
        });
        if let Some(menu) = self.questions.menu.as_ref() {
            let assets = menu.question.assets();
            let (pictures, fonts) = (assets.pictures, assets.fonts);
            for picture in &pictures {
                self.ensure_picture(picture);
            }
            for face in &fonts {
                self.ensure_font(face);
            }
        }
    }

    /// Перечитать строки слотов в ОТКРЫТУЮ панель сейвов. Меню закрыто (`options` нет) — делать нечего: перечитывание случится при открытии.
    pub(in crate::level::scene) fn refresh_save_slots(&mut self) {
        // Меню закрыто — строки никому не нужны: прежде все восемь слотов читались с диска (и разбирались `levels.txt` с `locale2`) ради отбрасываемого результата, на каждом автосейве.
        if self.shell.options.is_none() {
            return;
        }
        let rows = crate::logic::saves::slot_rows(&self.shell.saves_dir, &self.level.assets);
        if let Some(view) = self.shell.options.as_mut() {
            view.refresh_save_slots(rows.to_vec());
        }
    }

    /// Записать сейв в слот — общий хвост кнопки `save` панели, F5 и «да» вопроса `mm_resaving`. Гейт «мир осел» СНЯТ: у оригинала тракт записи (`sub_465200` → `sub_50EC10`) не проверяет НИЧЕГО; модальность экрана держит мир стоячим (у порта — заморозка в [`Self::tick`] при открытом меню), и сохранение из меню всегда снимает консистентный мир. Отказ один — нет живой кампании.
    pub(in crate::level::scene) fn perform_ui_save(&mut self, slot: crate::logic::saves::SaveSlot) {
        // Имя слота: то, что набрано в панели сохранения; F5 панель не открывает — тогда подпись `os_quicksave` ({ПСК sub_465200}).
        let description = match self
            .shell
            .options
            .as_ref()
            .and_then(crate::shell::options_screen::OptionsScreenView::save_name)
        {
            Some(typed) => typed.trim().to_owned(),
            None => self.level.strings.get("os_quicksave").trim().to_owned(),
        };
        if self.write_save_slot(slot, description) {
            // `str_res` здесь недоступен (метод trait-impl ScriptWorld): читается та же таблица напрямую.
            let line = self.level.strings.get("mm_gamesaved").to_owned();
            self.post_message(if line.is_empty() {
                String::from("Игра сохранена.")
            } else {
                line
            });
        }
    }

    /// Снять мир и записать его в `slot` с подписью `description`; `false` — отказ, его строка уже в ленте. Строки открытой панели перечитываются в любом случае. Общая часть [`Self::perform_ui_save`] и YOLO-автосейвов ([`Self::autosave`]).
    pub(in crate::level::scene) fn write_save_slot(
        &mut self,
        slot: crate::logic::saves::SaveSlot,
        description: String,
    ) -> bool {
        let written = self
            .snapshot()
            .map_err(|error| error.to_string())
            .and_then(|mut data| {
                data.header.description = description;
                let path = crate::logic::saves::slot_path(&self.shell.saves_dir, slot);
                crate::logic::saves::save_to_file(path, &data).map_err(|error| error.to_string())
            });
        if let Err(error) = &written {
            self.post_message(format!("Сохранение невозможно: {error}."));
        }
        self.refresh_save_slots();
        written.is_ok()
    }

    /// Загрузить слот из окна игры — `ok` панели в стратегии загрузки. Успех ≙ `OptionsScreen+160 = 2`: уровень СНОСИТСЯ целиком и строится заново из сейва ([`LoadingScene::saved_node`](crate::shell::loading_screen::LoadingScene::saved_node) → [`Self::open`]). Отказ чтения (класс `Wrong save version`) остаётся сообщением на панели — процесс жив.
    pub(in crate::level::scene) fn ui_load_slot(
        &mut self,
        slot: crate::logic::saves::SaveSlot,
    ) -> SceneCmd {
        let path = crate::logic::saves::slot_read_path(&self.shell.saves_dir, slot);
        match super::super::load_save_file(path, &self.level.assets) {
            Ok(data) => {
                self.close_ingame_menu();
                self.input.captured = false;
                self.input.pressed.clear();
                SceneCmd::Switch(crate::shell::loading_screen::LoadingScene::saved_node(
                    self.level.assets.clone(),
                    data,
                    DebugOptions::session(),
                    self.level.system_config.clone(),
                ))
            }
            Err(error) => {
                if let Some(view) = self.shell.options.as_mut() {
                    view.set_saveload_error(error.to_string());
                }
                SceneCmd::Redraw
            }
        }
    }

    /// F5 (DIK `0x3F`, `0x70DBC7`) — квиксейв (`sub_465200(shell, 0, 1)`). Слот записи — более СТАРЫЙ из `save0`/`save1` по mtime (`saves::quick_save_target`, ≙ `sub_4649F0`), подпись записи — `os_quicksave`; быстрого слота-файла у оригинала нет, после записи слот становится «свежее». Гейта «мир осел» нет (см. [`Self::perform_ui_save`]).
    pub(in crate::level::scene) fn quicksave(&mut self) {
        let slot = crate::logic::saves::quick_save_target(&self.shell.saves_dir);
        self.perform_ui_save(slot);
    }

    /// F9 (DIK `0x43`, `0x70DBCB`) — квиклоад (`sub_465200(shell, 0, 0)`). Источник — более СВЕЖИЙ из `save0`/`save1` (`saves::quick_load_source`): после F5 это только что записанный слот. Файл читается сразу: отказ — строка в ленту, мир жив; успех — тот же снос уровня, что у кнопки «загрузить».
    pub(in crate::level::scene) fn quickload(&mut self) -> SceneCmd {
        let slot = crate::logic::saves::quick_load_source(&self.shell.saves_dir);
        let path = crate::logic::saves::slot_read_path(&self.shell.saves_dir, slot);
        match super::super::load_save_file(path, &self.level.assets) {
            Ok(data) => {
                self.input.captured = false;
                self.input.pressed.clear();
                SceneCmd::Switch(crate::shell::loading_screen::LoadingScene::saved_node(
                    self.level.assets.clone(),
                    data,
                    DebugOptions::session(),
                    self.level.system_config.clone(),
                ))
            }
            Err(error) => {
                self.post_message(format!("Загрузка невозможна: {error}."));
                SceneCmd::Redraw
            }
        }
    }

    /// Одно событие ввода при поднятом внутриигровом меню. `Some(cmd)` — событие СЪЕДЕНО; съедено всё, кроме событий, которыми владеет окно (resize, focus, close): у оригинала менеджер ввода уровня не тикается вовсе, пока `OptionsDlg` — pending-форма (`sub_54F6E0`), ни игровая клавиша, ни тактический клик до мира не доходят. `Esc` — единственная клавиша, которую читает собственный тик оверлея (`sub_54F770`: `byte_70DB89` → `controller->slot1()`), и она закрывает меню.
    pub(in crate::level::scene) fn pump_ingame_menu(
        &mut self,
        event: &UiEvent,
    ) -> Option<SceneCmd> {
        // Пиксели окна, как у `Self::screen_click` и `Hud::hit_test`: фиксированного интерфейсного разрешения у порта нет ([`crate::logic::interface::Screen::sheet`]), каждый внутриигровой лист раскладывается по ЖИВОМУ размеру, оверлей центруется в нём — диалог надо перецентрировать до вопроса о точке.
        self.layout_overlays();
        let point = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32));

        // Подтверждение модально НАД диалогом настроек: пока оно поднято, мышь больше никто не видит. {ВЫВ} `sub_47A9C0` получает это запуском собственного модального цикла: разведка его не читала, граф вызовов — единственное свидетельство; насколько оно тонкое — в доке модуля [`crate::shell::question_box`].
        if self.questions.menu.is_some() {
            return self.pump_menu_question(event, point);
        }

        if let UiEvent::CursorPosition { .. } = event {
            // Не съедено: [`Self::place_own_cursor`] записывает позицию, грязнит пик и показывает диалог там, где курсор сейчас, — один писатель на все три, чтобы диалог следовал за курсором, который игрок ВИДИТ, а не за ОС-указателем (раньше делалось здесь из `physical`; переехало, когда курсор перестал быть ОС-указателем, см. [`InputState::cursor_screen`]).
            return None;
        }

        match event {
            UiEvent::Key {
                code: KeyCode::Escape,
                state: UiElementState::Pressed,
                ..
            } => {
                // В режиме 2 `Esc` — не «закрыть и вернуться» (игра кончена, возвращаться некуда), а «снос `GameScreen` → главное меню».
                if self.shell.game_ended.is_some() {
                    return Some(self.switch_to_main_menu());
                }
                self.close_ingame_menu();
                Some(SceneCmd::Redraw)
            }
            // Имя слота: набор знаков идёт в поле правки панели сохранения (`SaveLoad.txt` `edit`); без выбранной строки знаки глотаются.
            UiEvent::Text(text) => {
                let typed = self
                    .shell
                    .options
                    .as_mut()
                    .is_some_and(|view| view.type_save_name(text));
                Some(if typed {
                    SceneCmd::Redraw
                } else {
                    SceneCmd::Continue
                })
            }
            // Клавиши панели сейвов (стрелки, `Enter`, правка имени) — по ОТПУСКАНИЮ, {ДИЗ} `sub_47FC00`/`sub_460BE0`; остальные клавиши диалог глотает.
            UiEvent::Key { code, state, .. } => {
                let Some(view) = self.shell.options.as_mut() else {
                    return Some(SceneCmd::Continue);
                };
                let outcome = view.on_key(*code, *state);
                Some(self.apply_options_outcome(outcome))
            }
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => self.click_options_dialog(*state, point),
            UiEvent::MouseButton { .. }
            | UiEvent::Wheel(_)
            | UiEvent::RelativeMouseMotion { .. } => Some(SceneCmd::Continue),
            // События уровня окна принадлежат окну, а не диалогу.
            _ => None,
        }
    }

    /// Событие при поднятом подтверждении (модально НАД диалогом настроек): вопрос отвечает сам, всё
    /// прочее проглатывается, кроме событий окна. Всегда `Some`, кроме событий, принадлежащих окну.
    fn pump_menu_question(
        &mut self,
        event: &UiEvent,
        point: Option<(i32, i32)>,
    ) -> Option<SceneCmd> {
        use crate::shell::question_box::Answer;

        // Один ответ, два входа: ветка мыши ниже и ветка `Y`/`N` после неё кончаются в ОДНОМ `match answer`, как `sub_476CC0` (слот 41) и `sub_477370` (слот 37) оба пишут `QuestionBox+0x60`.
        let answer = match event {
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state,
            } => {
                // СЪЕДЕНО, даже когда положение курсора ещё неизвестно: `cursor_screen` заполняет только `UiEvent::CursorPosition`, до первого движения мыши он `None`, и `None`, отвеченный через `?`, пропустил бы клик в тактический мир СКВОЗЬ модальный вопрос. Окно узкое, но гард обещает проглотить всё.
                let (Some((x, y)), Some(question)) = (
                    point,
                    self.questions.menu.as_mut().map(|menu| &mut menu.question),
                ) else {
                    return Some(SceneCmd::Continue);
                };
                if *state == UiElementState::Pressed {
                    question.on_mouse_down(x, y);
                    return Some(SceneCmd::Redraw);
                }
                question.on_mouse_up(x, y)
            }
            // `Y`/`N` ≙ слот 37 (`sub_477370`), см. [`QuestionBox::on_event`]: значат что-то только эти две клавиши, `Esc` включая; остальные по-прежнему ПРОГЛАТЫВАЮТСЯ (`Answer::Pending` → `Continue`), как раньше блок делал со всей клавиатурой.
            UiEvent::Key { .. } => {
                let Some(question) = self.questions.menu.as_mut().map(|menu| &mut menu.question)
                else {
                    return Some(SceneCmd::Continue);
                };
                match question.on_event(event) {
                    Answer::Pending => return Some(SceneCmd::Continue),
                    answered => answered,
                }
            }
            // Все прочие события глотаются: на вопрос надо ответить. `Focused` не из них — оно принадлежит окну и отменяет нажатие, с которым игрок ушёл Alt-Tab'ом (ветка `Focused(false)` в `Self::on_event` зовёт [`QuestionBox::on_focus_lost`]); проглоченное, оно оставляло нажатие живым, и отпускание, пришедшее с фокусом, отвечало на вопрос, на который никто не кликал дважды.
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close => return None,
            UiEvent::CursorPosition { .. } => return None,
            _ => return Some(SceneCmd::Continue),
        };
        Some(match answer {
            // «Да» ≙ `OptionsScreen+160 := 1` → слот 12 `GameScreen` (`sub_4654D0`): просит РОДИТЕЛЯ снести весь `GameScreen`. «Да» вопроса `mm_resaving` — ДРУГОЕ «да»: не снос уровня, а запись сейва в занятый слот (у оригинала у каждого окна свой слот-обработчик «да»).
            Answer::Yes => {
                if let Some(slot) = self
                    .questions
                    .menu
                    .as_mut()
                    .and_then(|menu| menu.resave.take())
                {
                    self.questions.menu = None;
                    self.perform_ui_save(slot);
                    // Запись закрывает меню, как и запись в пустой слот (`sub_47FA60`).
                    self.close_ingame_menu();
                    SceneCmd::Redraw
                } else {
                    self.switch_to_main_menu()
                }
            }
            // «Нет» — назад в меню, уровень не тронут. «Нет» перезаписи ≙ `sub_47FA60` → `sub_47DEA0`: строки перечитаны (набранное имя пропадает, подпись `os_quicksave` быстрым строкам не возвращается).
            Answer::No => {
                let resave = self
                    .questions
                    .menu
                    .as_ref()
                    .is_some_and(|menu| menu.resave.is_some());
                self.questions.menu = None;
                if resave {
                    let rows =
                        crate::logic::saves::slot_rows(&self.shell.saves_dir, &self.level.assets);
                    if let Some(view) = self.shell.options.as_mut() {
                        view.refill_save_slots(rows);
                    }
                }
                SceneCmd::Redraw
            }
            Answer::Pending => SceneCmd::Redraw,
        })
    }

    /// Левая кнопка по диалогу настроек: нажатие и отпускание идут в вид, исход — в действие уровня.
    fn click_options_dialog(
        &mut self,
        state: UiElementState,
        point: Option<(i32, i32)>,
    ) -> Option<SceneCmd> {
        // То же правило, что у вопроса выше: клик до первого `CursorPosition` ГЛОТАЕТСЯ, а не пропускается вниз в уровень.
        let Some((x, y)) = point else {
            return Some(SceneCmd::Continue);
        };
        let mut config = crate::core::config::registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(view) = self.shell.options.as_mut() else {
            drop(config);
            return Some(SceneCmd::Continue);
        };
        let outcome = if state == UiElementState::Pressed {
            view.on_mouse_down(x, y, &mut config)
        } else {
            view.on_mouse_up(x, y, &mut config)
        };
        drop(config);
        Some(self.apply_options_outcome(outcome))
    }

    /// Исход диалога настроек → действие уровня (общий хвост мыши и клавиш).
    fn apply_options_outcome(
        &mut self,
        outcome: crate::shell::options_screen::OptionsOutcome,
    ) -> SceneCmd {
        use crate::shell::options_screen::{OptionsOutcome, EXIT_QUESTION_KEY};
        match outcome {
            // ≙ `back`/`cancel` → `controller->slot1()` → `OptionsDlg::onDone` (`sub_5500F0`). Режим 1 (`M`, параметр 0): только `active := false`, уровень продолжается. Режим 2 (`sub_6332F0` → `sub_550AC0(mgr, 1)`, параметр 1): `{ДИЗ}` ещё и `sub_481A70` — `GameScreen->vt[7]()` (родитель) `->vt[12](GameScreen)`, та же связка, что сносит `GameScreen` на «да» вопроса `exit`, то есть уход в главное меню.
            OptionsOutcome::Close if self.shell.game_ended.is_some() => self.switch_to_main_menu(),
            OptionsOutcome::Close => {
                self.close_ingame_menu();
                SceneCmd::Redraw
            }
            // Панель сейвов открыта — строки перечитываются (файлы могли измениться с прошлого показа).
            OptionsOutcome::SaveLoadOpened => {
                self.refresh_save_slots();
                SceneCmd::Redraw
            }
            // Исполнение панели в стратегии ЗАПИСИ ≙ `sub_47FA60`. Занятый слот сначала спрашивает (`mm_resaving`, `sub_47DC30` → `sub_47A9C0`), пустой пишется сразу; запись ЗАКРЫВАЕТ меню ({ДИЗ} `sub_47FA60`: `OptionsScreen+160 = 2`, затем `controller->slot1()`).
            OptionsOutcome::SaveSlot(slot) => {
                if saves::slot_occupied(&self.shell.saves_dir, slot) {
                    self.open_ingame_question("mm_resaving", Some(slot));
                } else {
                    self.perform_ui_save(slot);
                    self.close_ingame_menu();
                }
                SceneCmd::Redraw
            }
            // `ok` панели в стратегии ЗАГРУЗКИ ≙ `OptionsScreen+160 = 2`: снос уровня и пересборка из сейва. Отказ чтения остаётся сообщением на панели — процесс жив.
            OptionsOutcome::LoadSlot(slot) => self.ui_load_slot(slot),
            OptionsOutcome::ConfirmExit => {
                self.open_ingame_question(EXIT_QUESTION_KEY, None);
                SceneCmd::Redraw
            }
            OptionsOutcome::Redraw => SceneCmd::Redraw,
            OptionsOutcome::Idle => SceneCmd::Continue,
            // Вышел из употребления: `ok` режима 2 теперь несёт слот ([`OptionsOutcome::LoadSlot`]); прежнее «грузить = уйти в меню» было заглушкой времён, когда сейвов у порта не было.
            OptionsOutcome::Load => SceneCmd::Continue,
        }
    }
}
