//! Интерфейс: клики по HUD и виджетам экранов.

use crate::level::scene::*;

impl GameScene {
    /// M8 block 4: a left click that landed on the interface, dispatched the original's way —
    /// `Widget::HitTest` (slot 8) names the widget, `GameScreen::onStaticEvent` (`sub_4657B0`)
    /// decides what it means, and `GameScreenController::onButton` (`sub_56DEE0`) is the table
    /// below.
    ///
    /// Returns whether the click was CONSUMED, which is the answer
    /// [`Self::handle_tactical_click`]'s `over_ui` argument has been waiting for since M5.
    pub(in crate::level::scene) fn handle_hud_click(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        was_double: bool,
    ) -> bool {
        use crate::level::hud::{HudAction, HudHit, WidgetEvent};

        // The anchors have to be current before a point can be tested against them; `render` does
        // this every frame, but a click can arrive before the first one ever ran.
        // W5c: тем же «клик раньше кадра» оправдан и SYNC — занятость панелей
        // `VehicleMonitor` (как и видимость строк мониторов) живёт в `sync`, и клик между
        // кадрами обязан видеть уже взломанного робота. Все записи под ним —
        // compare-and-store, повторный sync кадром ничего не меняет.
        let hud_click_state = self.hud_state();
        if let Some(hud) = self.hud.as_mut() {
            hud.layout(width.max(1), height.max(1));
            hud.sync(&hud_click_state);
        }
        // Блок G: иконки врагов и техники — дети `GameScreen`, созданные ПОСЛЕ строк таблицы,
        // значит лежат поверх них и спрашиваются первыми: тот же порядок, в каком они рисуются.
        let icons = self.icon_frame(width.max(1), height.max(1));
        if let Some((body, kind)) =
            crate::level::enemy_icons::hit(&icons, crate::level::enemy_icons::ICON_SIZE, x, y)
                .map(|icon| (icon.body, icon.kind))
        {
            self.click_icon(body, kind, was_double);
            return true;
        }
        let Some(hud) = self.hud.as_ref() else {
            return false;
        };
        let Some(hit) = hud.hit_test(x, y) else {
            return false;
        };
        let action = match hit {
            HudHit::MessageWindow => None,
            HudHit::Monitor(index) => self
                .hud_state()
                .monitors
                .get(index)
                .map(|row| HudAction::SelectSquadMember(row.body)),
            // W5c ≙ слот 12 `HackVehicleMgr::IconAsWidget` (`sub_465730`): клик по
            // строке панели идёт тем же словарём, что клик по 22×15 значку (код 2 →
            // выделить `sub_56B0E0`, код 8 → камера 0.2f). Индекс панели = индекс строки
            // списка (`hack_vehicle_roster`), чем и resolves тело.
            HudHit::VehicleMonitor(index) => {
                if let Some(&body) = self.hack_vehicle_roster.get(index) {
                    self.click_icon(
                        body,
                        crate::level::enemy_icons::IconKind::Vehicle,
                        was_double,
                    );
                }
                return true;
            }
            HudHit::Widget(name) => {
                // The original raises a PRESS and then a CLICK; the fourteen pairs act on the
                // press (`case 2`), the three repeatables on the release (`case 3`). Both are
                // delivered here because a winit left-button-down is the whole gesture as far as
                // this scene is concerned.
                let hud = self.hud.as_mut().expect("checked above");
                hud.act(&name, WidgetEvent::Press)
                    .or_else(|| hud.act(&name, WidgetEvent::Click))
            }
        };
        let Some(action) = action else {
            // Still consumed: the click landed on the frame, and a body must not walk to a hex
            // hidden behind it.
            return true;
        };
        self.run_hud_action(action);
        true
    }

    /// Правка аудита §D п.22 (28.09, вечер): маршрутизация ПРАВОЙ кнопки в интерфейс.
    ///
    /// ⛔ **Предпоска аудита опровергнута корпусом, до всякой правки.** Аудит прочёл
    /// `dword_70DA58` как «ПКМ» и приписал `sub_477230` окну реплики — оба чтения неверны:
    /// * `0x70DA58` — ОТПУСКАНИЕ ЛКМ, не ПКМ: снимок мыши (`sub_4AD020` копирует `this+16` в
    ///   `0x70DA40`), а насос `sub_4AD130` в `case 12` (`DIMOFS_BUTTON0` = ЛЕВАЯ) пишет
    ///   `this+36/40/44` = нажатия/отпускания/удержание ≙ `0x70DA54/58/5C`; ПКМ — тройка
    ///   `0x70DA60/64/68`. Та же таблица уже сидит в порте версией `[ДИЗ]` —
    ///   [`crate::shell::double_click`].
    /// * `sub_477230` несёт ТОЛЬКО vtable `CreditsMenu` (`0x687A14`, слот 37; `vtables.tsv`) —
    ///   это тик титров, и закрывают его ЛКМ-отпускание + те же четыре клавиши. У
    ///   `DialogScreen` (окно реплики) слот 37 = `sub_45F6F0` — ЧЕТЫРЕ клавиши и
    ///   ЛКМ-дописывание текста, ПКМ там не читается вовсе; `QuestionBox` отвечает только
    ///   `Y`/`N` ([ДИЗ] ровно два `cmp byte ptr`). ⇒ «ПКМ закрывает окно реплики» — НЕ
    ///   доказано и в порт не переносится.
    ///
    /// Что у оригинала ПОДТВЕРЖДЕНО (`[ПСК] sub_4654D0`, слот 12 `GameScreen`): нажатия мыши
    /// над виджетами `personmonitor`/`vehiclemonitor` уходят контроллеру кодами — двойной
    /// клик ЛКМ (`0x70DA78`) → 3, отпускание ЛКМ (`0x70DA58`) → 1, двойной клик ПКМ
    /// (`0x70DA7C`) → 4, иначе отпускание ПКМ (`0x70DA64`) → 2. Потребители кодов:
    /// * код 2 у `personmonitor` → `sub_56E0A0` case 2 = **ИНВЕНТАРЬ этого бойца**
    ///   (`sub_550850` — тот же экран, что открывает `I`); у `vehiclemonitor` (`sub_56E140`)
    ///   случая 2 нет — ПКМ там ничего не делает;
    /// * код 5 (`weapon_icon`, `sub_4657B0` → `sub_56E1A0`) читает флаги НАЖАТИЙ: ЛКМ
    ///   (`0x70DA54`) → `sub_56B5D0`, ПКМ (`0x70DA60`) → **`DescDlg` — описание предмета в
    ///   руке** (`sub_550410`).
    ///
    /// Отсюда два перенесённых действия. Гейт — как у левого клика: экран не открыт, ввод не
    /// заперт (у оригинала во время активности виджетные события не приходят — сменяется
    /// менеджер ввода). Камеру ПКМ НЕ ТРОГАЕТ: орбита «глазами» сидит на УДЕРЖАНИИ
    /// (`0x70DA68`, [`Self::drive_person_camera_input`]) и сосуществует с этими действиями
    /// ровно как в оригинале — действия стреляют по фронтам, камера по уровню.
    pub(in crate::level::scene) fn handle_hud_right_click(&mut self, pressed: bool) -> SceneCmd {
        use crate::level::hud::{HudAction, HudHit, WidgetEvent};
        if self.player_input_locked() || self.screens.current().screen_name().is_some() {
            return SceneCmd::Continue;
        }
        let Some((x, y)) = self.cursor_screen.map(|(x, y)| (x as i32, y as i32)) else {
            return SceneCmd::Continue;
        };
        let (width, height) = self.ui_canvas_i32();
        // Тот же «клик раньше кадра» синк, что у левого клика ([`Self::handle_hud_click`]):
        // занятость панелей обязана быть актуальной до хит-теста.
        let hud_click_state = self.hud_state();
        if let Some(hud) = self.hud.as_mut() {
            hud.layout(width.max(1), height.max(1));
            hud.sync(&hud_click_state);
        }
        let action = match self.hud.as_ref().and_then(|hud| hud.hit_test(x, y)) {
            // Нажатие ПКМ по `weapon_icon` ≙ код 5 → `sub_56E1A0` ветка `0x70DA60` → DescDlg.
            // На ОТПУСКАНИИ оригинал этого виджета не спрашивает вовсе.
            Some(HudHit::Widget(name)) if pressed && name == "weapon_icon" => self
                .hud
                .as_mut()
                .and_then(|hud| hud.act("weapon_icon", WidgetEvent::AltPress)),
            // Отпускание ПКМ над панелью бойца ≙ код 2 → `sub_56E0A0` case 2 → `sub_550850`.
            // Действие отпусканию, не нажатию: коды 1/2 читают СЧЁТЧИКИ отпусканий
            // (`0x70DA58`/`0x70DA64`), и порт повторяет ту же грань.
            Some(HudHit::Monitor(index)) if !pressed => self
                .hud_state()
                .monitors
                .get(index)
                .map(|row| HudAction::OpenInventoryOf(row.body)),
            // `vehiclemonitor` случая 2 не имеет ([ДИЗ sub_56E140]); двойной клик ПКМ (код 4)
            // у обоих мониторов пуст. Не выдумываем.
            _ => None,
        };
        match action {
            Some(action) => {
                self.run_hud_action(action);
                SceneCmd::Redraw
            }
            // Не потреблено: ПКМ продолжает быть невидимой для мира (та же политика, что у
            // «not bound to anything»-ветки ниже) и НЕ хватает камеру на себя.
            None => SceneCmd::Continue,
        }
    }

    /// ≙ `GameScreenController` (`sub_56DEE0` / `sub_56DE20` / `sub_56E1A0` / `sub_56E140`): what
    /// each of the HUD's own actions runs in THIS port.
    ///
    /// Every arm either calls a method the port already had — which is the point: the buttons are
    /// wired to the mechanics, not to new copies of them — or says in one line what it is waiting
    /// for.
    pub(in crate::level::scene) fn run_hud_action(&mut self, action: crate::level::hud::HudAction) {
        use crate::level::hud::HudAction;
        use crate::logic::screens::GameScreenState;

        match action {
            HudAction::ToggleRun => {
                if !self.player_input_locked() {
                    self.toggle_selected_gait();
                }
            }
            HudAction::ToggleCrouch => {
                if !self.player_input_locked() {
                    self.toggle_selected_stance();
                }
            }
            // `sub_56B700` / `sub_56B7B0`: both are XORs of one bit of `GameForm+0x28`, and the
            // hack bit is the one this port already keeps ([`Self::hack_mode`]).
            HudAction::ToggleHack => self.toggle_hack_mode(),
            HudAction::ToggleUse => {
                // The port has no sticky USE bit -- `cursor_manager::adviser` reads the held Alt
                // key for it and nothing latches it. Using the object under the cursor outright is
                // the same end result for one click.
                self.use_object_at_cursor();
            }
            HudAction::ToggleEyes => self.toggle_person_camera(),
            // `sub_570080`, the same code the `Home` key runs.
            HudAction::ToggleRoof => self.toggle_roofs(),
            // ≙ `sub_56B670` — переключить ЛИПКИЙ БИТ конусов (`GameForm+40` бит 2);
            // нажатое состояние кнопки 9 обновит `sync` через `HudState::visibility_shown`
            // (оригинал передаёт тот же бит в `sub_466610(…, 9, …)`).
            // Бит теперь РИСУЕТ — конусы зон видимости строит
            // [`Self::visibility_cone_contours`] (OR с удержанием `L` там же); к сетке
            // тактических меток бит отношения не имеет: у той выключателя нет вообще.
            HudAction::ToggleVisibility => {
                self.visibility_zones_sticky = !self.visibility_zones_sticky;
            }
            // Не `end_turn_current` напрямую: конец хода — это ещё и «уйти с карты», см.
            // [`Self::request_end_turn`]. Кнопка панели и `Enter` обязаны идти одним путём: в
            // оригинале обе поднимают одно и то же состояние `6` формы (`sub_56A420` для клавиши,
            // `GameScreenController` для кнопки), и решение принимает `sub_569F30` в одном месте.
            HudAction::EndTurn => {
                if !self.player_input_locked() {
                    self.request_end_turn();
                }
            }
            HudAction::SelectAimshot => self.set_selected_fire_mode(accuracy::FireMode::Aimed),
            HudAction::SelectSnapshot => self.set_selected_fire_mode(accuracy::FireMode::Snapshot),
            HudAction::SelectAutoshot => self.set_selected_fire_mode(accuracy::FireMode::Autoshot),
            HudAction::Reload => {
                if let (Some(index), false) = (self.selected, self.player_input_locked()) {
                    self.reload_body(index);
                }
            }
            HudAction::OpenJournal => self.open_screen(GameScreenState::Journal),
            // F5: button `13` is `sub_56B780`, the ACTIVE-ITEM SOURCE toggle, and it opens
            // nothing -- see [`Self::toggle_fast_access`]. The panel has no inventory button at
            // all; `I` is the only way into `InventoryScreen`.
            HudAction::ToggleFastAccess => self.toggle_fast_access(),
            HudAction::DescribeWeapon => {
                // `sub_56E1A0` -- the description of the item in hand.
                self.open_screen(GameScreenState::Description);
            }
            // B3 ≙ `sub_56DEE0` case 8 -> `sub_56B350`. NOT `open_screen`: the in-game menu is
            // an overlay of this port's own (see [`Self::options`]'s field doc), and
            // `GameScreenState::Options` has no sheet in [`IN_GAME_SCREENS`] to open.
            HudAction::OpenMenu => self.open_ingame_menu(),
            // F5 ≙ `sub_56EFF0(hero, 1)` / `sub_56EFF0(hero, 0)`, both refused by `sub_56DE20`
            // unless the quick-access flag is up -- [`Self::cycle_fast_access`] carries the gate.
            HudAction::PreviousItem => {
                self.cycle_fast_access(false);
            }
            HudAction::NextItem => {
                self.cycle_fast_access(true);
            }
            HudAction::ScrollMessagesUp | HudAction::ScrollMessagesDown => {
                // ≙ `sub_465BD0` (ветки `message_scroll_up`/`message_scroll_down`): скролл
                // ТЕКСТА ленты построчный — textbox-слот `+220` со шагом `1`. Стрелки живут на
                // самом листе `MessageWindow.txt` (левый столбик), повторяются под курсором.
                let cap = self.message_extent.lines();
                let ceiling = self.messages.len().saturating_sub(cap);
                match action {
                    HudAction::ScrollMessagesUp => {
                        self.message_scroll = (self.message_scroll + 1).min(ceiling);
                    }
                    HudAction::ScrollMessagesDown => {
                        self.message_scroll = self.message_scroll.saturating_sub(1);
                    }
                    _ => unreachable!("arm matched above"),
                }
            }
            HudAction::ExpandMessages => {
                // ≙ `sub_464BA0`: цель выдвижения (`this+96`) на полшага к `f21` (развёрнуто).
                // Нажатия: верхняя зона правого столбика `message_up` (`sub_4657B0`) и `Num +`
                // (`sub_56A420`, DIK `0x4E`).
                self.message_extent = self.message_extent.expand();
                let cap = self.message_extent.lines();
                let ceiling = self.messages.len().saturating_sub(cap);
                self.message_scroll = self.message_scroll.min(ceiling);
            }
            HudAction::CollapseMessages => {
                // ≙ `sub_4647A0`: цель выдвижения на полшага к `f22` (утоплено). Нажатия:
                // нижняя зона `message_down` и `Num −` (DIK `0x4A`).
                self.message_extent = self.message_extent.collapse();
                let cap = self.message_extent.lines();
                let ceiling = self.messages.len().saturating_sub(cap);
                self.message_scroll = self.message_scroll.min(ceiling);
            }
            HudAction::SelectSquadMember(body) => {
                // `sub_56E140(idx, 1)` -- the monitor's own "select this soldier".
                self.try_select(body);
            }
            HudAction::OpenInventoryOf(body) => {
                // `sub_56E0A0` case 2: инвентарь КЛИКНУТОГО бойца (`sub_550850` с его
                // сущностью), БЕЗ смены выделения — у оригинала экран носит сущность параметром.
                // Портовой `InventoryScreen` владельца-параметра нет: она показывает ВЫДЕЛЕННОГО
                // ([`Self::inventory_layout`]), поэтому «инвентарь X» порт выражает той же
                // парой, что и клавиша `I` после клика по панели: выделить и открыть. Это
                // водопровод порта, а не поведение оригинала; сами `sub_550850` и выделение
                // у оригинала независимы.
                if self.try_select(body) {
                    self.open_screen(GameScreenState::Inventory);
                }
            }
        }
    }

    /// M8 block 4: a left click offered to the interface — the open in-game screen first, then
    /// the HUD. `true` when it was consumed and must not reach the world.
    ///
    /// An open screen consumes EVERYTHING inside its own sheet, which after
    /// [`crate::logic::screens::apply_anchors`] is the whole window.
    ///
    /// ⚠️ This used to say "the original stops the world under an open screen outright
    /// (`sub_522510(0)`)". **That was wrong about `sub_522510`** — a scan of the whole image for
    /// `byte_6F1001` finds exactly two references, the write and one read in the camera-input tick
    /// `sub_402CF0`, so what it takes away is the camera and nothing else
    /// ([`crate::logic::screens::Gates`]). Swallowing the click is still right, and for the reason
    /// `sub_466FC0` gives: opening a screen clears the input byte of every sibling of the new
    /// screen, so the HUD and the world under it stop answering the mouse.
    pub(in crate::level::scene) fn screen_click(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        was_double: bool,
    ) -> bool {
        if let Some(name) = self.screens.current_name() {
            // Клик обязан видеть актуальную раскладку листа, даже если он пришёл
            // раньше первого нарисованного кадра. В живом окне раскладку каждый тик обновляет
            // отрисовка, поэтому расхождение было видно только headless-прогону -- но у
            // оригинала «клик по ещё не нарисованному окну» вообще не существует: форма листа
            // создаётся при открытии (`sub_550850` -> `sub_589A80` -> ctor `sub_5892F0`), и её
            // координаты всегда деверные. [`Self::debug_screen_click`] уже делал это; обычный
            // путь ввода делал нет -- и клик с неприменёнными якорями (origin (0,0)) попадал
            // мимо сетки слотов молча.
            self.layout_in_game_screens(width, height);
            let screen = self.in_game_screens.get(name);
            let mut hit = screen
                .and_then(|screen| screen.hit_test(x, y))
                .map(|widget| widget.name.clone());
            // Полный журнал: вложенный лист журнала рисуется ПОВЕРХ окна (`screen_at` со
            // сдвигом окна), поэтому его виджеты испытываются первыми. Имя листа идёт в
            // диспетчер: у `DatabaseSheet` свои под-вкладки, а его `back` закрывает журнал.
            //
            // Точка переводится в систему листа ОДНИМ вычитанием угла окна.
            // Рисование кладёт виджет в `регион + origin_листа + origin_окна`
            // ([`crate::level::ui::UiBuilder::screen_at`]), а `Screen::hit_test` вычитает
            // `origin_листа` сам — значит, аргумент ему нужен `точка − origin_окна`. Бывшее
            // здесь `+ sheet_x/y` возвращало листу его собственный угол DatabaseSheet
            // (`81,39` из таблицы): вся кликабельная зона листа стояла на `81,39`
            // левее-выше нарисованного — под-вкладки базы знаний не нажимались там, где
            // игрок их видит, а клик по видной под-вкладке уводил в `back` и закрывал
            // журнал (находка владельца 2026-09-07 — «табы не кликаются»).
            let mut dispatch_screen = name;
            let sheet_name;
            if name == "JournalScreen" && hit.is_none() {
                // Тот же выбор активного листа, что и в рисовании — страница
                // новостей раньше не испытывалась вовсе (`JOURNAL_TABS.get(3)` = None), и клики
                // по листу новостей уходили в пустоту.
                let sheet = journal_active_sheet(self.screen_page)
                    .and_then(|sheet| self.in_game_screens.get(sheet));
                if let (Some(journal), Some(sheet)) = (screen, sheet) {
                    let (journal_x, journal_y) = journal.origin();
                    if let Some(widget) = sheet.hit_test(x - journal_x, y - journal_y) {
                        hit = Some(widget.name.clone());
                        sheet_name = sheet.name.clone();
                        dispatch_screen = sheet_name.as_str();
                    }
                }
            }
            // Клик по МАРКЕРУ флага на локальной карте — `sub_471560`
            // (NavigationSheet::Flag, фаза 3): в оригинале маркеры — дочерние виджеты
            // `level_map`, то есть лежат ПОВЕРХ него; в порту маркеры таблицей не
            // объявлены, поэтому точка испытывается, когда hit пришёл в `level_map` (или
            // мимо всех виджетов листа). Зона попадания — квадрат маркера 24×24
            // (`Flags/<цвет>.tga`, [КОРПУС]) вокруг своей точки; под ним поднимается
            // модальный `FlagDescScreen` (`sub_45DCF0`). Метки городской карты
            // (`MapEpisode`, `sub_4728C0`) — другой класс, своего окна у них нет.
            if name == "JournalScreen"
                && self.screen_page == 2
                && self.navigation_mode == 0
                && hit.as_deref().is_none_or(|widget| widget == "level_map")
            {
                if let Some(index) = self.navigation_flag_under(x, y) {
                    self.flag_desc_open(index);
                    return true;
                }
                // Мимо маркера, но по `level_map`: оставить hit как есть (клик по карте —
                // ничего).
                if hit.as_deref() == Some("level_map") {
                    return true;
                }
            }
            // **КНОПКА и СТАТИК на нажатии только ВДАВЛИВАЮТСЯ** (`[ДИЗ]` `sub_4BD3E0` +
            // `sub_4717E0`/`sub_471BB0`: фаза 1 — курсорная подмена, фаза 3 — ДЕЙСТВИЕ по
            // отпусканию, `sub_4BD5F0` — ушёл курсор, действия нет). P2/K-3 (разведдок
            // §4): прежде статики-закладки (вкладки, под-вкладки, `ok`/`cancel`
            // редактора, кнопки режима карты) действовали на нажатии — расхождение
            // снято: они вдавливаются вместе с кнопками и исполняются в
            // [`Self::screen_release`]. Нарисованное состояние статики НЕ трогаем:
            // нажатие меняет только курсор (`sub_4BC060`), не картинку.
            if let Some(widget) = hit.as_deref() {
                if self.screen_widget_is_button(dispatch_screen, widget)
                    || (matches!(
                        dispatch_screen,
                        "JournalScreen"
                            | "DatabaseSheet"
                            | "JournalSheet"
                            | "NavigationSheet"
                            | "NewsSheet"
                            | "TradeScreen"
                    ) && self.screen_widget_is_static(dispatch_screen, widget))
                {
                    self.armed_screen_button =
                        Some((dispatch_screen.to_owned(), widget.to_owned()));
                    self.refresh_screen_button_states(x, y);
                    return true;
                }
            }
            // **L1:** сетка ячеек приходит из своей таблицы в АВТОРСКИХ координатах листа, а
            // лист стоит по центру устройства — клик переводится в его систему, ровно как
            // `Screen::hit_test` строчкой выше делает это для виджетов.
            let (origin_x, origin_y) =
                screen.map_or((0, 0), crate::logic::interface::Screen::origin);
            let (local_x, local_y) = (x - origin_x, y - origin_y);
            // ≙ `[ДИЗ sub_45F8C0]` (+ сёстры 0x45F7E0/0x45F9A0): при ЛКМ по окну
            // реплики (`dword_70DA54` != 0) форма зовёт у текстбокса `content` слот 59 (vt+236)
            // — дописать строку до конца — ТОЛЬКО когда виджет под курсором отсутствует или это
            // сам `content` (`v2 == 0 || v2 == sub_48A730(this, "content")`); кнопка `back` и
            // статики `up`/`down` завершению не подлежат. Окно НЕ закрывается: жетон `+92`
            // взводят только `back` и четыре клавиши.
            if name == "DialogScreen"
                && self.say_window.is_some()
                && hit
                    .as_deref()
                    .is_none_or(|widget| widget == crate::logic::say::CONTENT_WIDGET)
            {
                if let Some(window) = self.say_window.as_mut() {
                    window.finish_typing();
                }
                return true;
            }
            match hit {
                Some(widget) => self.handle_screen_widget(dispatch_screen, &widget),
                // M8/B3-1: `InventoryScreen`'s slot grid has no widget of its own -- a click that
                // missed every REAL widget is the game's own signal that the click landed on the
                // grid instead, and this is where `SlotLayout::hit` gets asked about it.
                None if name == "InventoryScreen" => self.click_inventory_slot(local_x, local_y),
                // M8/B3-3: same reason, over `TradeScreen`'s own merged layout
                // ([`Self::trade_layout`]).
                None if name == "TradeScreen" => self.click_trade_slot(local_x, local_y),
                None => {}
            }
            return true;
        }
        self.handle_hud_click(x, y, width, height, was_double)
    }

    /// Кнопка ли этот виджет открытого экрана — то, по чему [`Self::screen_click`] решает, ждать
    /// отпускания или действовать сразу.
    pub(in crate::level::scene) fn screen_widget_is_button(
        &self,
        screen: &str,
        widget: &str,
    ) -> bool {
        matches!(
            self.in_game_screens
                .get(screen)
                .and_then(|sheet| sheet.widget(widget))
                .map(|widget| &widget.body),
            Some(crate::logic::interface::Body::Button(_))
        )
    }

    /// **Отпускание левой кнопки над открытым экраном** ≙ ветка `a2[284] || a2[412]` в
    /// `[ДИЗ]` `sub_4BD3E0` (`0x4BD3E0`) и фаза 3 статика в `sub_4717E0`/`sub_471BB0`:
    /// кнопка возвращается в `Selected` и ВОТ ТУТ выполняется её действие — но только если
    /// отпустили над той же кнопкой, которую вдавили (`sub_4BD5F0`, `0x4BD5F0`: ушёл
    /// курсор — состояние падает в `Normal`, действия нет). P2/K-3: статики журнала и
    /// торговли ходят тем же путём; для вложенных листов журнал диспетчер идёт ИМЕНЕМ
    /// ЛИСТА (`DatabaseSheet`/…), сохранённым при нажатии.
    pub(in crate::level::scene) fn screen_release(&mut self, x: i32, y: i32) {
        let Some((dispatch_screen, armed)) = self.armed_screen_button.take() else {
            return;
        };
        let Some(name) = self.screens.current_name() else {
            self.refresh_screen_button_states(x, y);
            return;
        };
        // Точка отпускается над тем же листом, где нажимала: для вложенного листа журнала
        // hit-test открытого окна мимо — лист испытывается со сдвигом окна (тот же ход,
        // что в [`Self::screen_click`]).
        let over = if name == "JournalScreen" && dispatch_screen != "JournalScreen" {
            let journal_origin = self
                .in_game_screens
                .get("JournalScreen")
                .map(crate::logic::interface::Screen::origin);
            let sheet_hit = journal_origin.and_then(|(journal_x, journal_y)| {
                self.in_game_screens
                    .get(&dispatch_screen)
                    .and_then(|sheet| sheet.hit_test(x - journal_x, y - journal_y))
                    .map(|widget| widget.name.clone())
            });
            sheet_hit.as_deref() == Some(armed.as_str())
        } else {
            self.in_game_screens
                .get(name)
                .and_then(|screen| screen.hit_test(x, y))
                .is_some_and(|widget| widget.name == armed)
        };
        self.refresh_screen_button_states(x, y);
        if over {
            self.handle_screen_widget(&dispatch_screen, &armed);
        }
    }

    /// Статик ли этот виджет открытого экрана — второй кандидат на «нажатие-отпускание»
    /// ([`Self::screen_click`]): вкладки журнала, под-вкладки базы, `ok`/`cancel`
    /// редактора, кнопки режима карты — все они `static` в таблицах, и у оригинала их
    /// действие стоит на фазе 3 (`sub_4717E0`, `sub_471BB0`).
    pub(in crate::level::scene) fn screen_widget_is_static(
        &self,
        screen: &str,
        widget: &str,
    ) -> bool {
        matches!(
            self.in_game_screens
                .get(screen)
                .and_then(|sheet| sheet.widget(widget))
                .map(|widget| &widget.body),
            Some(crate::logic::interface::Body::Static(_))
        )
    }

    /// Три состояния кнопки открытого экрана по одному кадровому вопросу «где курсор»
    /// (`[ДИЗ]` `sub_4BD3E0` + `sub_4BD5F0`): вдавленная — `Pushed`, та, что под курсором —
    /// `Selected`, остальные — `Normal`.
    ///
    /// У оригинала это события `MouseEnter`/`MouseLeave` конкретного виджета; порт спрашивает про
    /// весь лист сразу, потому что хит-тест у него один на лист
    /// ([`crate::logic::interface::Screen::hit_test`]) и второй копии цепочки быть не должно.
    pub(in crate::level::scene) fn refresh_screen_button_states(&mut self, x: i32, y: i32) {
        use crate::logic::interface::{Body, ButtonState};

        let Some(name) = self.screens.current_name() else {
            return;
        };
        let armed = self.armed_screen_button.clone();
        let Some(screen) = self.in_game_screens.get_mut(name) else {
            return;
        };
        let hovered = screen.hit_test(x, y).map(|widget| widget.name.clone());
        for widget in &mut screen.widgets {
            if let Body::Button(button) = &mut widget.body {
                button.state =
                    if armed.as_ref().map(|(_, w)| w.as_str()) == Some(widget.name.as_str()) {
                        ButtonState::Pushed
                    } else if hovered.as_deref() == Some(widget.name.as_str()) {
                        ButtonState::Selected
                    } else {
                        ButtonState::Normal
                    };
            }
        }
    }

    /// The frame actions this port can honestly do: close itself, switch tabs (`JournalScreen`'s
    /// three sheets, `TradeScreen`'s five filters), and — M8/B3-3 — `TradeScreen`'s own
    /// `buy`/`sell`/`up_buy`/`down_buy`.
    ///
    /// Everything else on these five screens is data another block of M8 owns, so this
    /// deliberately stops here instead of guessing.
    ///
    /// **Блок C ЗАКРЫЛ `prev_hero`/`next_hero`.** Здесь стояла заглушка с честной причиной:
    /// «порядок выделения корпус не называет». Он его называет — `sub_572110` (`0x572110`)
    /// строит `RadiusHeroScroller` по позиции торговца и радиусу `dword_710C18` (`5.0f`), то есть
    /// листаются бойцы У ПРИЛАВКА. См. [`Self::scroll_trade_hero`].
    pub(in crate::level::scene) fn handle_screen_widget(&mut self, screen: &str, widget: &str) {
        use crate::logic::screens::GameScreenState;
        // E1: `DialogScreen` — единственный экран, который НЕ закрывается кликом сам. Клик по
        // `back` (`sub_45E870`) только взводит жетон `+92`; экран снимает `SayAct`, вернувшись из
        // вложенного цикла ([`Self::finish_say_window`]). Ветка стоит ПЕРЕД общей, потому что имя
        // кнопки здесь то же самое — `back`.
        if screen == "DialogScreen" {
            if widget == crate::logic::say::BACK_BUTTON {
                self.close_say_window();
            }
            return;
        }
        // Лист дневника — свой контракт `ok`/`cancel` (редактор), который НЕ
        // закрывает журнал. Ветка стоит ПЕРЕД общей `ok`/`cancel`-закрывалкой ниже: имена
        // совпадают, а семантика у JournalSheet другая (`sub_470830` команды 5/6/7).
        if screen == "JournalSheet" {
            match widget {
                "newtheme" => self.journal_sheet_command(0),
                "deltheme" => self.journal_sheet_command(1),
                "newentry" => self.journal_sheet_command(2),
                "delentry" => self.journal_sheet_command(3),
                "ok" => {
                    // ok действует только в режиме редактора (виджеты спрятаны конструктором
                    // `sub_46F210` в режиме показа — клик по невидимому невозможен, hit_test
                    // проверяет visible).
                    if self.journal_editor.is_some() {
                        match self.journal_editor {
                            Some(JournalEditorKind::Header) => self.journal_sheet_command(5),
                            Some(JournalEditorKind::Content) => self.journal_sheet_command(6),
                            None => {}
                        }
                    }
                }
                "cancel" => self.journal_sheet_command(7),
                _ => {}
            }
            return;
        }
        // `is_tip_back` = «Закрыть (Esc)», and every one of the five sheets carries the same widget
        // name for it (`back` on the inventory and the trade screen, `ok` on the hero info,
        // `power` on the journal).
        if matches!(widget, "back" | "ok" | "cancel" | "power") {
            // **(D22/`5B0770`):** кнопка закрытия торговли (`587B70`)
            // допускает выход только при пустом DragDropManager (`5B0770 == 0`); предмет на
            // курсоре ([`Self::held_item`]) — запрет. Иначе закрытие унесло бы прилавок
            // ([`Self::return_unsold_goods`]) вместе с предметом, который игрок держит.
            if screen == "TradeScreen" && self.held_item.is_some() {
                return;
            }
            self.open_screen(GameScreenState::None);
            return;
        }
        if screen == "InventoryScreen" {
            // п.30 аудита (§D): кнопка «Уволить» (`dismiss`, `is_tip_dismiss`) ≙ команда `0`
            // контроллера `InventoryFormImp3` (`sub_58A560` case `0` → `sub_589E10`).
            // Гейт кнопки — байт `+108` записи персонажа (`sub_589B10`:
            // `sub_46D2B0(экран, 0, гейт && *(описание+108) != 0)`); у порта нет выключения
            // КАРТИНКИ кнопки — гейт стоит на клике, нажатие молчит (та же пара, что у
            // кнопок leveluper'а выше).
            if widget == "dismiss" {
                self.ask_dismiss_selected_hero();
                return;
            }
            // Кнопка «Разрядить» (`is_tip_unload`) ≙ команда 1 контроллера
            // инвентаря (`sub_58A560` case 1 -> `sub_5B2CF0`): журнал оружия из группы рук
            // встаёт на курсор drag&drop. Привязка кнопки к команде у оригинала доказана
            // согласованностью двух форм (инвентарь и торговля — у обеих ровно одна
            // разрядка и ровно один виджет `unload`), см.
            if widget == "unload" {
                let out = self.unload_selected_weapon();
                if let Some(unload) = out {
                    // «разряжено: … на курсоре» — порт-прибавка; у оригинала
                    // разрядка молчит, отправителя в ленту у неё нет. Только stderr.
                    self.tech_note(format!(
                        "разряжено: {} x{} на курсоре",
                        unload.ammo, unload.rounds
                    ));
                }
                return;
            }
            // **D21/P5: кнопки leveluper'а** — `<имя>_flash_plus`/`<имя>_flash_minus`
            // (`InventoryScreen.txt`, по паре на каждую характеристику). Имя → индекс — по
            // [`HERO_TRAIT_WIDGETS`], порядок тот же, что у менеджера повышения. Гейты
            // (`sub_58B1B0`: minus только при ненулевой временной, plus — при остатке > 0 и
            // пределах `5899B0`) стоят внутри обработчиков — как у оригинала, где сам mutator
            // (`sub_58A310`/`sub_589AF0`) их не проверяет.
            if let Some(trait_name) = widget.strip_suffix("_flash_plus") {
                if let Some(index) = HERO_TRAIT_WIDGETS
                    .iter()
                    .position(|name| *name == trait_name)
                {
                    self.leveluper_plus(index);
                    return;
                }
            }
            if let Some(trait_name) = widget.strip_suffix("_flash_minus") {
                if let Some(index) = HERO_TRAIT_WIDGETS
                    .iter()
                    .position(|name| *name == trait_name)
                {
                    self.leveluper_minus(index);
                    return;
                }
            }
            // **D21/P5 (`58A330` → `58A140`): смена героя ПРИМЕНЯЕТ распределение прежнего**
            // — слот 1 привязки (`sub_58AA00`) коммитит старого и обнуляет временные ДО
            // привязки нового; затем лист показывает другое тело (`sub_572110`-подобный
            // обход отряда — здесь [`Self::cycle_squad_selection`], тот же обход, что у `N`).
            match widget {
                "prev_hero" => {
                    self.leveluper_commit();
                    self.cycle_squad_selection(false);
                    return;
                }
                "next_hero" => {
                    self.leveluper_commit();
                    self.cycle_squad_selection(true);
                    return;
                }
                _ => {}
            }
        }
        if screen == "DatabaseSheet" {
            // Полный журнал: кнопки под-вкладок листа database (`outfit`/`tech`/`forces`/
            // `people`). Пустой юнит кнопкой не является (`sub_470E40` его погасил) — клик
            // молчит; непустой становится активным (`sub_471FA0`/`sub_471260`) и показывает
            // свою текущую запись с гашением «непрочитано».
            if crate::logic::handbook::UNITS
                .iter()
                .any(|unit| unit.widget == widget)
            {
                self.database_switch(widget);
                return;
            }
        }
        if screen == "JournalScreen" {
            if let Some(page) = JOURNAL_TABS.iter().position(|(tab, _)| *tab == widget) {
                // ≙ `sub_4717E0`: повторный клик по УЖЕ активной вкладке шлёт
                // контроллеру код 4 — возврат к листу новостей, а не повторный выбор
                // той же страницы (`[ДИЗ 471991 push 4]`).
                if self.screen_page == page {
                    self.screen_page = JOURNAL_NEWS_PAGE;
                    return;
                }
                self.screen_page = page;
                // Активация листа navigation гасит «появилась новая карта»
                // (`sub_591650`: byte_70FC20 и байт листа — в 0).
                if page == 2 {
                    self.navigation_dirty = false;
                }
                for (index, (tab, _)) in JOURNAL_TABS.iter().enumerate() {
                    if let Some(button) = self
                        .in_game_screens
                        .get_mut(screen)
                        .and_then(|sheet| sheet.widget_mut(tab))
                    {
                        crate::logic::screens::set_static_state(button, usize::from(index == page));
                    }
                }
                return;
            }
            // Четыре кнопки-стрелки экрана — навигация по АКТИВНОМУ листу (полный
            // журнал: раньше они всегда листали квестовый лог, хотя первая вкладка —
            // database). Контракт команд один у всех листов ≙ `sub_58E9A0` (лист дневника) и
            // слот 5 юнитов database (`sub_58FFA0` и братья).
            // Восстановлено 2026-09-21 (живой прогон владельца). Коррекция J-3
            // (разведдок docs/audit/2026-09-19-journal-full-recon.md §5) переворачивала
            // оси по байтовому прочтению «коды 0/1 → sub_593180 = выводчик ЗАПИСИ» —
            // того же, что опровергнут своп текстов выше. Живой прогон подтвердил
            // прежнее прочтение KDR-82 (по виду стрелок): **up/down — ТЕМЫ** (up =
            // следующая, down = предыдущая), **left/right — ЗАПИСИ** (left = предыдущая,
            // right = следующая); зацикливание в пределах группы. Байтовый разбор
            // 593180/591CE0 требует переразбора — см. KNOWN_DIVERGENCES.md.
            match widget {
                "up" => match self.screen_page {
                    0 => self.database_navigate(1, 0),
                    1 => self.journal_navigate(1, 0),
                    // `58EAF0`: код 0 — следующий канал (циклично).
                    crate::level::scene::JOURNAL_NEWS_PAGE => self.news_navigate(0),
                    _ => {}
                },
                "down" => match self.screen_page {
                    0 => self.database_navigate(-1, 0),
                    1 => self.journal_navigate(-1, 0),
                    // код 1 — предыдущий канал.
                    crate::level::scene::JOURNAL_NEWS_PAGE => self.news_navigate(1),
                    _ => {}
                },
                "left" => match self.screen_page {
                    0 => self.database_navigate(0, -1),
                    1 => self.journal_navigate(0, -1),
                    // NewsSheet: у 58EAF0 код 2 — своя семантика (предыдущая запись канала).
                    crate::level::scene::JOURNAL_NEWS_PAGE => self.news_navigate(2),
                    _ => {}
                },
                "right" => match self.screen_page {
                    0 => self.database_navigate(0, 1),
                    1 => self.journal_navigate(0, 1),
                    // NewsSheet: код 3 — следующая запись канала.
                    crate::level::scene::JOURNAL_NEWS_PAGE => self.news_navigate(3),
                    _ => {}
                },
                // P2 (K-2, разведдок §4): три строчки `*_update` кликабельны — клик шлёт
                // слот 2 АКТИВНОГО листа с индексом кнопки 0/1/2 (`[ДИЗ 4717E0]`, вторая
                // половина: `(*(owner+8))(owner, v5)`), НО только при погашенном флаге
                // включённости (`*((this+164)+8*v5) == 0`): байтом живёт `sub_470010`,
                // взводящий его ПО НЕПРОЧИТАННОСТИ — строчка «есть непрочитанное» мертва
                // для клика, прочитав раздел, игрок получает кликабельную строчку. Порт
                // спрашивает то же самое у нарисованного состояния: state 2 (зелёный,
                // прочитано) — клик идёт, state 0 (тёмный) — молчит.
                name @ ("database_update" | "journal_update" | "navigation_update") => {
                    let index = match name {
                        "database_update" => 0usize,
                        "journal_update" => 1,
                        _ => 2,
                    };
                    let read = self
                        .in_game_screens
                        .get("JournalScreen")
                        .and_then(|screen| screen.widget(name))
                        .is_some_and(|widget| match &widget.body {
                            crate::logic::interface::Body::Static(art) => art.state == 2,
                            _ => false,
                        });
                    if !read {
                        return;
                    }
                    match journal_active_sheet(self.screen_page) {
                        // NewsSheet: слот 2 = `58EAF0` — навигация каналами/записями.
                        Some("NewsSheet") => match index {
                            0 => self.news_navigate(0),
                            1 => self.news_navigate(1),
                            // 58EAF0 код 2: предыдущая запись (прыжок по имени — `403F70`;
                            // порт сводит его к обходу канала, сверно с J1).
                            _ => self.news_navigate(2),
                        },
                        // JournalSheet/DatabaseSheet/NavigationSheet: чья функция стоит за
                        // «слотом 2 контроллера» их листов — вопрос того же
                        // мультинаследования JF_*, что и K-4 (vtable 0x694F70 называет
                        // `58ED90` — операции редактора, что для строчки «Посмотреть
                        // последнее обновление в Дневнике» бессмысленно; ABI дочитан не до
                        // конца) — не выдумывать: журнал отвечает только там, где контракт
                        // прочитан.
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if screen == "NavigationSheet" {
            // Кнопки режима карты — `sub_471BB0`. Фаза 3 (отпускание): клик по
            // УЖЕ зажатой кнопке только снимает её зажатие (`case 3`, ветка `flag != 0`)
            // и НЕ переключает режим; клик по чужой гасит обе, зажимает свою и шлёт
            // контроллеру (слот 2 = `sub_472980`) индекс 0/1. `usize::MAX` — «ни одна не
            // зажата», состояние после клика по активной кнопке (байты +124/+132 = 0/0).
            if let Some(mode) = ["localmap", "citymap"].iter().position(|n| *n == widget) {
                if self.navigation_mode == mode {
                    self.navigation_mode = usize::MAX;
                    if let Some(button) = self
                        .in_game_screens
                        .get_mut("NavigationSheet")
                        .and_then(|sheet| sheet.widget_mut(widget))
                    {
                        crate::logic::screens::set_static_state(button, 0);
                    }
                    return;
                }
                self.navigation_mode = mode;
                for (index, name) in ["localmap", "citymap"].iter().enumerate() {
                    if let Some(button) = self
                        .in_game_screens
                        .get_mut("NavigationSheet")
                        .and_then(|sheet| sheet.widget_mut(name))
                    {
                        crate::logic::screens::set_static_state(button, usize::from(index == mode));
                    }
                }
                return;
            }
        }
        if screen == "TradeScreen" {
            if let Some(page) = TRADE_TABS.iter().position(|(tab, _)| *tab == widget) {
                self.screen_page = page;
                self.trade_selected = 0;
                for (index, (tab, _)) in TRADE_TABS.iter().enumerate() {
                    if let Some(button) = self
                        .in_game_screens
                        .get_mut(screen)
                        .and_then(|sheet| sheet.widget_mut(tab))
                    {
                        crate::logic::screens::set_static_state(button, usize::from(index == page));
                    }
                }
                return;
            }
            match widget {
                "buy" => self.trade_buy(),
                "sell" => self.trade_sell(),
                "up_buy" => self.trade_page(true),
                "down_buy" => self.trade_page(false),
                // Блок C: `RadiusHeroScroller`. `sub_572110` (`0x572110`) заполняет скроллер
                // ПОЗИЦИЕЙ ТОРГОВЦА и радиусом `dword_710C18` = `0x40A00000` = `5.0f`, поэтому
                // листаются не все, а только стоящие у прилавка -- [`Self::scroll_trade_hero`].
                "prev_hero" => self.scroll_trade_hero(false),
                "next_hero" => self.scroll_trade_hero(true),
                _ => {}
            }
        }
    }

    /// M8/B3-3: `up_buy`/`down_buy` — page [`Self::trade_selected`] through the CURRENT tab's own
    /// list, wrapping rather than clamping (there is no "past the end" concept the original's own
    /// two arrows would need to disable themselves for; `ts_tip_up_buy` = «Следующий предмет»,
    /// `ts_tip_down_buy` = «Предыдущий предмет», neither hints at a boundary).
    pub(in crate::level::scene) fn trade_page(&mut self, forward: bool) {
        let len = self.trade_tab_stock().len();
        if len == 0 {
            return;
        }
        self.trade_selected = if forward {
            (self.trade_selected + 1) % len
        } else {
            (self.trade_selected + len - 1) % len
        };
    }
}
