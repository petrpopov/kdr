//! Интерфейс: клики по HUD и виджетам экранов.

use crate::level::scene::*;
use crate::shell::scenes::{widget_mouse_sounds, widget_release_sound, WidgetSounds};
use skin_ui::widget::HotspotState;

/// Слоты звука кнопки игрового экрана: [`crate::logic::interface::Button::sounds`] индексируется состоянием (normal/pushed/selected), а [`WidgetSounds::from_columns`] ждёт порядок колонок листа (normal/selected/pushed).
fn button_widget_sounds(sounds: &[String; 3]) -> WidgetSounds {
    WidgetSounds {
        normal: sounds[0].clone(),
        pushed: sounds[1].clone(),
        selected: sounds[2].clone(),
    }
}

impl GameScene {
    /// Левый клик, попавший в интерфейс, диспетчеризованный как у оригинала: `Widget::HitTest` (слот 8) называет виджет, `GameScreen::onStaticEvent` (`sub_4657B0`) решает, что это значит, `GameScreenController::onButton` (`sub_56DEE0`) — таблица ниже. Возвращает, ПОГЛОЩЁН ли клик — ответ для аргумента `over_ui` [`Self::handle_tactical_click`].
    pub(in crate::level::scene) fn handle_hud_click(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        was_double: bool,
    ) -> bool {
        use crate::level::hud::{HudAction, HudHit, WidgetEvent};

        // Якоря должны быть актуальны до проверки точки: `render` делает это каждый кадр, но клик может прийти раньше первого. Тем же «клик раньше кадра» оправдан и SYNC: занятость панелей `VehicleMonitor` (и видимость строк мониторов) живёт в `sync`, клик между кадрами обязан видеть уже взломанного робота; записи под ним — compare-and-store.
        let hud_click_state = self.hud_state();
        if let Some(hud) = self.ui.hud.as_mut() {
            hud.layout(width.max(1), height.max(1));
            hud.sync(&hud_click_state);
        }
        // Иконки врагов и техники — дети `GameScreen`, созданные ПОСЛЕ строк таблицы: лежат поверх и спрашиваются первыми (порядок рисования).
        let icons = self.icon_frame(width.max(1), height.max(1));
        if let Some((body, kind)) =
            crate::level::enemy_icons::hit(&icons, crate::level::enemy_icons::ICON_SIZE, x, y)
                .map(|icon| (icon.body, icon.kind))
        {
            self.click_icon(body, kind, was_double);
            return true;
        }
        let Some(hud) = self.ui.hud.as_ref() else {
            return false;
        };
        let Some(hit) = hud.hit_test(x, y) else {
            return false;
        };
        let action = match hit {
            HudHit::MessageWindow => None,
            // {ДИЗ} `sub_4654D0` → `sub_56E0A0`: двойной ЛКМ (`0x70DA78`) = код 3 — камера к бойцу за `0.2f` (`sub_52B850` слот 2, `0x3E4CCCCD`), БЕЗ выделения (оно прошло на первом клике пары); одинарный ЛКМ (`0x70DA58`) = код 1 — выделить (`sub_56B0E0`); ПКМ (`0x70DA64`) = код 2 — инвентарь ([`Self::handle_hud_right_click`]).
            HudHit::Monitor(index) => {
                let body = self.hud_state().monitors.get(index).map(|row| row.body);
                if was_double {
                    if let Some(body) = body {
                        self.center_camera_on_icon_body(body);
                    }
                    return true;
                }
                body.map(HudAction::SelectSquadMember)
            }
            // ≙ слот 12 `HackVehicleMgr::IconAsWidget` (`sub_465730`): клик по строке панели идёт тем же словарём, что клик по 22×15 значку (код 2 → выделить `sub_56B0E0`, код 8 → камера 0.2f). Индекс панели = индекс строки списка (`hack_vehicle_roster`), по нему резолвится тело.
            HudHit::VehicleMonitor(index) => {
                if let Some(&body) = self.sighting.hack_vehicle_roster.get(index) {
                    self.click_icon(
                        body,
                        crate::level::enemy_icons::IconKind::Vehicle,
                        was_double,
                    );
                }
                return true;
            }
            HudHit::Widget(name) => {
                // Оригинал поднимает PRESS и затем CLICK: четырнадцать пар действуют на нажатии (`case 2`), три повторяемых — на отпускании (`case 3`). Здесь доставлены оба, потому что для сцены winit-нажатие левой — весь жест.
                let hud = self.ui.hud.as_mut().expect("checked above");
                hud.act(&name, WidgetEvent::Press)
                    .or_else(|| hud.act(&name, WidgetEvent::Click))
            }
        };
        let Some(action) = action else {
            // Всё равно поглощён: клик лёг на рамку, тело не должно идти к гексу под ней.
            return true;
        };
        self.run_hud_action(action);
        true
    }

    /// Маршрутизация ПРАВОЙ кнопки в интерфейс. ⛔ Предпосылка («`dword_70DA58` = ПКМ», `sub_477230`
    /// у окна реплики) опровергнута корпусом: `0x70DA58` — ОТПУСКАНИЕ ЛКМ (`sub_4AD020` копирует
    /// `this+16` в `0x70DA40`, насос `sub_4AD130` `case 12` `DIMOFS_BUTTON0` = ЛЕВАЯ пишет
    /// `this+36/40/44` ≙ `0x70DA54/58/5C`; ПКМ — `0x70DA60/64/68`, {ДИЗ}, таблица порта —
    /// [`crate::shell::double_click`]); `sub_477230` — только vtable `CreditsMenu` (`0x687A14`,
    /// слот 37; тик титров, закрывают ЛКМ-отпускание и четыре клавиши); у `DialogScreen` слот 37 =
    /// `sub_45F6F0` — четыре клавиши и ЛКМ-дописывание, ПКМ не читается; `QuestionBox` — только
    /// `Y`/`N` ({ДИЗ} два `cmp byte ptr`) ⇒ «ПКМ закрывает окно реплики» не доказано, не
    /// переносится. Подтверждено (`{ПСК} sub_4654D0`, слот 12 `GameScreen`): мышь над
    /// `personmonitor`/`vehiclemonitor` уходит контроллеру кодами — двойной ЛКМ (`0x70DA78`) → 3,
    /// отпускание ЛКМ (`0x70DA58`) → 1, двойной ПКМ (`0x70DA7C`) → 4, иначе отпускание ПКМ
    /// (`0x70DA64`) → 2. Код 2 у `personmonitor` → `sub_56E0A0` case 2 = ИНВЕНТАРЬ бойца
    /// (`sub_550850`, как `I`); у `vehiclemonitor` (`sub_56E140`) нет — ПКМ ничего; код 5
    /// (`weapon_icon`, `sub_4657B0` → `sub_56E1A0`) читает НАЖАТИЯ: ЛКМ (`0x70DA54`) →
    /// `sub_56B5D0`, ПКМ (`0x70DA60`) → `DescDlg` (описание предмета, `sub_550410`). Гейт как у
    /// левого клика: экран не открыт, ввод не заперт. Камеру ПКМ НЕ ТРОГАЕТ: орбита «глазами» на
    /// УДЕРЖАНИИ (`0x70DA68`, [`Self::drive_person_camera_input`]) — действия по фронтам, камера по
    /// уровню.
    pub(in crate::level::scene) fn handle_hud_right_click(&mut self, pressed: bool) -> SceneCmd {
        use crate::level::hud::{HudAction, HudHit, WidgetEvent};
        // Окно описания живёт, пока ПКМ удерживается: `DescriptionScreen` слот 37 (`sub_45C8C0`) каждый кадр спрашивает `dword_70DA68` (ПКМ УДЕРЖИВАЕТСЯ, {ДИЗ} `sub_4AD130` case 13: `*(this+56) = данные & 0x80`) и при нуле зовёт `listener->slot1()`. Отпускание закрывает окно и возвращает то, что под ним.
        if self.ui.screens.current() == crate::logic::screens::GameScreenState::Description {
            return if !pressed && self.close_description() {
                SceneCmd::Redraw
            } else {
                SceneCmd::Continue
            };
        }
        // Открытый экран ПКМ не глотает: `SESlotView` слот 33 читает `dword_70DA60` НАПРЯМУЮ и переводит наведение в режим 4 (`0x4859EE cmp [edi+0x20],0` / `cmovne eax,4`) — описание предмета под курсором (`sub_5B2720` → `sub_550410`), без ввода-гейта игрока.
        if matches!(
            self.ui.screens.current(),
            crate::logic::screens::GameScreenState::Inventory
                | crate::logic::screens::GameScreenState::Trade
        ) {
            if pressed {
                if let Some((x, y)) = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32)) {
                    let (width, height) = self.ui_canvas_i32();
                    if self.describe_slot_item_at(x, y, width, height)
                        || self.describe_commodity_at(x, y, width, height)
                        || self.describe_trait_at(x, y, width, height)
                    {
                        return SceneCmd::Redraw;
                    }
                }
            }
            return SceneCmd::Continue;
        }
        if self.player_input_locked() || self.ui.screens.current().screen_name().is_some() {
            return SceneCmd::Continue;
        }
        let Some((x, y)) = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32)) else {
            return SceneCmd::Continue;
        };
        let (width, height) = self.ui_canvas_i32();
        // Тот же «клик раньше кадра» синк, что у левого клика ([`Self::handle_hud_click`]): занятость панелей актуальна до хит-теста.
        let hud_click_state = self.hud_state();
        if let Some(hud) = self.ui.hud.as_mut() {
            hud.layout(width.max(1), height.max(1));
            hud.sync(&hud_click_state);
        }
        let action = match self.ui.hud.as_ref().and_then(|hud| hud.hit_test(x, y)) {
            // Нажатие ПКМ по `weapon_icon` ≙ код 5 → `sub_56E1A0` ветка `0x70DA60` → DescDlg; на ОТПУСКАНИИ оригинал этот виджет не спрашивает.
            Some(HudHit::Widget(name)) if pressed && name == "weapon_icon" => self
                .ui
                .hud
                .as_mut()
                .and_then(|hud| hud.act("weapon_icon", WidgetEvent::AltPress)),
            // Отпускание ПКМ над панелью бойца ≙ код 2 → `sub_56E0A0` case 2 → `sub_550850`; действие на отпускании, не нажатии: коды 1/2 читают СЧЁТЧИКИ отпусканий (`0x70DA58`/`0x70DA64`), порт повторяет ту же грань.
            Some(HudHit::Monitor(index)) if !pressed => self
                .hud_state()
                .monitors
                .get(index)
                .map(|row| HudAction::OpenInventoryOf(row.body)),
            // У `vehiclemonitor` случая 2 нет ({ДИЗ sub_56E140}); двойной клик ПКМ (код 4) у обоих мониторов пуст. Не выдумываем.
            _ => None,
        };
        match action {
            Some(action) => {
                self.run_hud_action(action);
                SceneCmd::Redraw
            }
            // Не потреблено: ПКМ остаётся невидимой для мира (политика ветки «not bound to anything» ниже) и НЕ хватает камеру.
            None => SceneCmd::Continue,
        }
    }

    /// Режим 4 `SESlotView` (`sub_485990`) над экраном инвентаря или торговли: предмет под точкой `(x, y)` — в карточку описания. `false` — под точкой нет предмета (земля/прилавок включены: у них тот же вид слотов).
    pub(in crate::level::scene) fn describe_slot_item_at(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> bool {
        use crate::logic::slot_view::SlotHit;
        let Some(name) = self.ui.screens.current_name() else {
            return false;
        };
        self.layout_in_game_screens(width, height);
        let (origin_x, origin_y) = self
            .ui
            .in_game_screens
            .get(name)
            .map_or((0, 0), crate::logic::interface::Screen::origin);
        let layout = if name == "TradeScreen" {
            self.trade_layout()
        } else {
            self.inventory_layout()
        };
        let Some(layout) = layout else {
            return false;
        };
        let Some(SlotHit::Item { group, item }) = layout.hit(x - origin_x, y - origin_y) else {
            return false;
        };
        let Some(slot) = layout
            .groups
            .get(group)
            .and_then(|view| view.items.get(item))
            .map(|slot_item| slot_item.inventory_slot)
        else {
            return false;
        };
        let Some(found) = self.item_at(&layout, group, slot) else {
            return false;
        };
        self.open_description_of(found);
        true
    }

    /// Товар торговца: ПКМ по картинке выделенного товара `TradeScreen` (регион виджета `commodity`) открывает карточку этого предмета. Полка торговца — не сетка слотов, а список вкладки с ОДНИМ показанным товаром ([`Self::trade_selected_item`]), поэтому [`Self::describe_slot_item_at`] его не видит.
    pub(in crate::level::scene) fn describe_commodity_at(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> bool {
        if self.ui.screens.current_name() != Some("TradeScreen") {
            return false;
        }
        self.layout_in_game_screens(width, height);
        let Some(screen) = self.ui.in_game_screens.get("TradeScreen") else {
            return false;
        };
        let Some(widget) = screen.widget("commodity") else {
            return false;
        };
        let (origin_x, origin_y) = screen.origin();
        let (left, top, right, bottom) = widget.region.bounds();
        let inside = x >= left + origin_x
            && x < right + origin_x
            && y >= top + origin_y
            && y < bottom + origin_y;
        if !inside {
            return false;
        }
        let Some(item) = self.trade_selected_item().cloned() else {
            return false;
        };
        self.open_description_of(item);
        true
    }

    /// ПКМ по НАЗВАНИЮ характеристики на листе персонажа — `sub_58A620`: слот 3 `InventoryFormImp3`
    /// зовёт `sub_58A6B0(индекс)` → `sub_58AB80` (индекс → `sys_name` строки `traits_desc.txt`) →
    /// текст `traits_desc.<имя>.desc` из `locale2.txt` → `sub_550390`/`sub_54F7A0` открывают то же
    /// окно описания, что и карточка предмета. Имя характеристики нарисовано в фоне листа, поэтому
    /// проверяется область виджета `*_place` ([`HERO_TRAIT_PLACES`]); ПКМ по предмету спрашивается
    /// РАНЬШЕ и остаётся без изменений. `false` — точка не на названии.
    pub(in crate::level::scene) fn describe_trait_at(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> bool {
        if self.ui.screens.current_name() != Some("InventoryScreen") {
            return false;
        }
        self.layout_in_game_screens(width, height);
        let Some(screen) = self.ui.in_game_screens.get("InventoryScreen") else {
            return false;
        };
        let (origin_x, origin_y) = screen.origin();
        let mut trait_name = None;
        for (widget, sys_name) in HERO_TRAIT_PLACES {
            let Some(widget) = screen.widget(widget).filter(|widget| widget.visible) else {
                continue;
            };
            let (left, top, right, bottom) = widget.region.bounds();
            if x >= left + origin_x
                && x < right + origin_x
                && y >= top + origin_y
                && y < bottom + origin_y
            {
                trait_name = Some(sys_name);
                break;
            }
        }
        let Some(sys_name) = trait_name else {
            return false;
        };
        // Текст берётся ТОЛЬКО из оверлея: собственная колонка `traits_desc.txt` у оригинала мертва
        // (`sub_58A6B0` открывает файл только проверить `sys_name`), промах — пустая строка.
        let text = self
            .level
            .locale2()
            .field_owned("traits_desc", sys_name, "desc");
        self.open_trait_description(text);
        true
    }

    /// ≙ `sub_56E1A0` ветка `0x70DA60`: `sub_516A10(sub_538050(выбранный), 2047)` — АКТИВНЫЙ предмет любого класса, не «оружие в руках»; нет предмета (`nullptr`) — экран не открывается.
    pub(in crate::level::scene) fn describe_active_item(&mut self) {
        let Some(index) = self.world.selected else {
            return;
        };
        let Some(item) = self
            .active_item_slot(index, carried::class::ANY)
            .and_then(|slot| self.body(index).inventory.slot(slot).cloned())
        else {
            return;
        };
        self.open_description_of(item);
    }

    /// ≙ `sub_550410(item)` → `sub_54F8F0` (`DescDlg`): показать карточку предмета; предмет запоминается для [`Self::sync_description_screen`].
    pub(in crate::level::scene) fn open_description_of(&mut self, item: carried::Carried) {
        use crate::logic::screens::GameScreenState;
        let below = self.ui.screens.current();
        // Поверх инвентаря/торговли окно ложится вторым слоем: `sub_54F8F0` ни флаги экранов (`Screens::open` для `Description` их не пишет), ни сессию торговли не трогает, поэтому и порт обходит [`Self::open_screen`] с его сносом полок, возвратом непроданного и сбросом вкладки.
        if matches!(below, GameScreenState::Inventory | GameScreenState::Trade) {
            self.ui.description_return = Some(below);
            self.ui.description_item = Some(item);
            self.ui.description_trait = None;
            self.ui.screens.open(GameScreenState::Description);
            return;
        }
        // Окно описания, открытое из HUD (иконка оружия), закрывается в HUD; вторая карточка поверх первой возврата не перезаписывает.
        if below != GameScreenState::Description {
            self.ui.description_return = None;
        }
        self.ui.description_item = Some(item);
        self.ui.description_trait = None;
        self.open_screen(GameScreenState::Description);
    }

    /// Открыть то же окно `DescriptionScreen` с ТЕКСТОМ характеристики ([`Self::describe_trait_at`]):
    /// предмет при этом не показывается, возврат — экран под окном, как у карточки. ≙ `sub_58A620` →
    /// `sub_550390` → `sub_54F7A0`: второй слой поверх листа персонажа, а не `Screens::show`-переход.
    pub(in crate::level::scene) fn open_trait_description(&mut self, text: String) {
        use crate::logic::screens::GameScreenState;
        let below = self.ui.screens.current();
        if matches!(below, GameScreenState::Inventory | GameScreenState::Trade) {
            self.ui.description_return = Some(below);
            self.ui.description_item = None;
            self.ui.description_trait = Some(text);
            self.ui.screens.open(GameScreenState::Description);
            return;
        }
        if below != GameScreenState::Description {
            self.ui.description_return = None;
        }
        self.ui.description_item = None;
        self.ui.description_trait = Some(text);
        self.open_screen(GameScreenState::Description);
    }

    /// Закрыть окно описания и вернуть то, что лежало под ним. `false` — окно не было открыто.
    /// ≙ `DescriptionScreen` слот 37 (`sub_45C8C0`: ПКМ не удерживается → `listener->slot1()` → `sub_5501B0`: `DescDlg+8 = 0`) и `DescDlg` слот 0 (`sub_54F770`: `Esc` → тот же `slot1`). Закрывается ТОЛЬКО оно: торговля и инвентарь под ним живут.
    pub(in crate::level::scene) fn close_description(&mut self) -> bool {
        use crate::logic::screens::GameScreenState;
        if self.ui.screens.current() != GameScreenState::Description {
            return false;
        }
        self.ui.description_trait = None;
        match self.ui.description_return.take() {
            Some(below) => self.ui.screens.open(below),
            None => self.open_screen(GameScreenState::None),
        }
        true
    }

    /// ≙ `GameScreenController` (`sub_56DEE0` / `sub_56DE20` / `sub_56E1A0` / `sub_56E140`): что каждое действие HUD запускает в ЭТОМ порте. Каждая ветка либо зовёт метод, который у порта уже был (кнопки проводятся к механикам, а не к новым копиям), либо одной строкой говорит, чего ждёт.
    pub(in crate::level::scene) fn run_hud_action(&mut self, action: crate::level::hud::HudAction) {
        use crate::level::hud::HudAction;
        use crate::logic::screens::GameScreenState;

        match action {
            HudAction::ToggleRun => {
                // YOLO «группа отряда»: при группе кнопка — как клавиша `R` всей группе.
                if self.group_stance_key(HotKey::Run) {
                    return;
                }
                if !self.player_input_locked() {
                    self.toggle_selected_gait();
                }
            }
            HudAction::ToggleCrouch => {
                // YOLO «группа отряда»: при группе кнопка — как клавиша `S` всей группе.
                if self.group_stance_key(HotKey::Crouch) {
                    return;
                }
                if !self.player_input_locked() {
                    self.toggle_selected_stance();
                }
            }
            // `sub_56B700` / `sub_56B7B0`: оба — XOR одного бита `GameForm+0x28`; бит взлома порт уже хранит ([`World::hack_mode`]).
            HudAction::ToggleHack => self.toggle_hack_mode(),
            HudAction::ToggleUse => {
                // Липкого бита USE у порта нет: `cursor_manager::adviser` читает зажатый Alt, ничего не защёлкивая; использовать объект под курсором сразу — тот же итог для одного клика.
                self.use_object_at_cursor();
            }
            HudAction::ToggleEyes => self.toggle_person_camera(),
            // `sub_570080`, тот же код, что у клавиши `Home`.
            HudAction::ToggleRoof => self.toggle_roofs(),
            // ≙ `sub_56B670` — переключить ЛИПКИЙ БИТ конусов (`GameForm+40` бит 2); нажатое состояние кнопки 9 обновит `sync` через `HudState::visibility_shown` (оригинал передаёт тот же бит в `sub_466610(…, 9, …)`).
            // Бит РИСУЕТ: конусы зон видимости строит [`Self::visibility_cone_contours`] (OR с удержанием `L` там же); к сетке тактических меток бит отношения не имеет — у той выключателя нет.
            HudAction::ToggleVisibility => {
                self.sighting.zones_sticky = !self.sighting.zones_sticky;
            }
            // Не `end_turn_current` напрямую: конец хода — ещё и «уйти с карты» ([`Self::request_end_turn`]). Кнопка панели и `Enter` идут одним путём: у оригинала обе поднимают одно состояние `6` формы (`sub_56A420` для клавиши, `GameScreenController` для кнопки), решение — `sub_569F30` в одном месте.
            HudAction::EndTurn => {
                // YOLO «приказы нескольким бойцам»: посреди ходьб конец хода откладывается ([`Self::press_end_turn`]); выключено — как раньше.
                self.press_end_turn();
            }
            HudAction::SelectAimshot => self.set_selected_fire_mode(accuracy::FireMode::Aimed),
            HudAction::SelectSnapshot => self.set_selected_fire_mode(accuracy::FireMode::Snapshot),
            HudAction::SelectAutoshot => self.set_selected_fire_mode(accuracy::FireMode::Autoshot),
            HudAction::Reload => {
                if let (Some(index), false) = (self.world.selected, self.player_input_locked()) {
                    self.reload_body(index);
                }
            }
            HudAction::OpenJournal => self.open_screen(GameScreenState::Journal),
            // F5: кнопка `13` — `sub_56B780`, переключатель ИСТОЧНИКА активного предмета, ничего не открывает ([`Self::toggle_fast_access`]); кнопки инвентаря на панели нет, `I` — единственный вход в `InventoryScreen`.
            HudAction::ToggleFastAccess => self.toggle_fast_access(),
            HudAction::DescribeWeapon => self.describe_active_item(),
            HudAction::UseActiveItem => self.use_active_item(),
            // ≙ `sub_56DEE0` case 8 → `sub_56B350`. НЕ `open_screen`: внутриигровое меню — оверлей порта ([`ShellState::options`]), у `GameScreenState::Options` нет листа в [`IN_GAME_SCREENS`].
            HudAction::OpenMenu => self.open_ingame_menu(),
            // F5 ≙ `sub_56EFF0(hero, 1)` / `sub_56EFF0(hero, 0)`, обе отвергаются `sub_56DE20`, пока флаг быстрого доступа не поднят ([`Self::cycle_fast_access`] несёт гейт).
            HudAction::PreviousItem => {
                self.cycle_fast_access(false);
            }
            HudAction::NextItem => {
                self.cycle_fast_access(true);
            }
            HudAction::ScrollMessagesUp | HudAction::ScrollMessagesDown => {
                // ≙ `sub_465BD0` (ветки `message_scroll_up`/`message_scroll_down`): скролл ТЕКСТА ленты построчный — textbox-слот `+220` со шагом `1`; стрелки на самом листе `MessageWindow.txt` (левый столбик), повторяются под курсором.
                match action {
                    HudAction::ScrollMessagesUp => self.messages.scroll_up(),
                    HudAction::ScrollMessagesDown => self.messages.scroll_down(),
                    _ => unreachable!("arm matched above"),
                }
            }
            HudAction::ExpandMessages => {
                // ≙ `sub_464BA0`: цель выдвижения (`this+96`) на полшага к `f21` (развёрнуто). Нажатия: верхняя зона правого столбика `message_up` (`sub_4657B0`) и `Num +` (`sub_56A420`, DIK `0x4E`).
                self.messages.expand();
            }
            HudAction::CollapseMessages => {
                // ≙ `sub_4647A0`: цель выдвижения на полшага к `f22` (утоплено). Нажатия: нижняя зона `message_down` и `Num −` (DIK `0x4A`).
                self.messages.collapse();
            }
            HudAction::SelectSquadMember(body) => {
                // YOLO «группа отряда»: Shift+щелчок по аватарке — в группу или из неё.
                if self.shift_click_squad_body(body) {
                    return;
                }
                // `sub_56E140(idx, 1)` — «выбрать этого бойца» монитора.
                self.try_select_by_player(body);
            }
            HudAction::OpenInventoryOf(body) => {
                // `sub_56E0A0` case 2: инвентарь КЛИКНУТОГО бойца (`sub_550850` с его сущностью) БЕЗ смены выделения — у оригинала экран несёт сущность параметром. Порт-`InventoryScreen` владельца-параметра не имеет, показывает ВЫДЕЛЕННОГО ([`Self::inventory_layout`]),
                // поэтому «инвентарь X» выражен парой клавиши `I` после клика по панели: выделить и открыть — водопровод порта, не поведение оригинала (у оригинала `sub_550850` и выделение независимы).
                // Панель (`sub_56B8F0`) отдаёт только людей; у порта кнопку могут дать и машине — инвентаря у неё нет (`AsHuman()` = `NULL`).
                if self
                    .try_body(body)
                    .is_some_and(|placement| !placement.is_vehicle)
                    && self.try_select(body)
                {
                    self.open_screen(GameScreenState::Inventory);
                }
            }
        }
    }

    /// Левый клик, предложенный интерфейсу: сначала открытый внутриигровой экран, затем HUD; `true` — поглощён, до мира не доходит. Открытый экран поглощает ВСЁ внутри своего листа, а он после [`crate::logic::screens::apply_anchors`] — всё окно.
    /// ⚠️ Раньше здесь стояло «оригинал останавливает мир под открытым экраном (`sub_522510(0)`)» — неверно: скан образа по `byte_6F1001` находит две ссылки, запись и одно чтение в тике ввода камеры `sub_402CF0`, то есть `sub_522510` отнимает только камеру ([`crate::logic::screens::Gates`]).
    /// Поглощение клика всё равно верно по причине `sub_466FC0`: открытие экрана гасит входной байт каждого брата нового экрана, HUD и мир под ним перестают отвечать мыши.
    pub(in crate::level::scene) fn screen_click(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        was_double: bool,
    ) -> bool {
        if let Some(name) = self.ui.screens.current_name() {
            // Клик видит актуальную раскладку листа, даже если пришёл раньше первого кадра. В живом окне раскладку каждый тик обновляет отрисовка (расхождение видел лишь headless), но у оригинала «клик по ещё не нарисованному окну» не существует: форма листа создаётся при открытии (`sub_550850` → `sub_589A80` → ctor `sub_5892F0`), координаты всегда верны.
            // [`Self::debug_screen_click`] это делал, обычный путь нет — клик с неприменёнными якорями (origin (0,0)) молча мазал по сетке слотов.
            self.layout_in_game_screens(width, height);
            // Стрелки `up`/`down` текстбокса: `{ДИЗ}` `sub_487920` — шаг на нажатие (событие 2), повтор на удержание (событие 4).
            if self.press_scroll_arrow(x, y) {
                return true;
            }
            // Кнопки полки земли: шаг на нажатие (событие 2), повтор на удержание ([`Self::tick_ground_hold`]).
            if self.press_ground_arrow(x, y) {
                return true;
            }
            let screen = self.ui.in_game_screens.get(name);
            let mut hit = screen
                .and_then(|screen| screen.hit_test(x, y))
                .map(|widget| widget.name.clone());
            // Вложенный лист журнала рисуется ПОВЕРХ окна (`screen_at` со сдвигом окна), поэтому его виджеты испытываются первыми; имя листа идёт в диспетчер: у `DatabaseSheet` свои под-вкладки, его `back` закрывает журнал.
            // Точка переводится в систему листа ОДНИМ вычитанием угла окна: рисование кладёт виджет в `регион + origin_листа + origin_окна` ([`crate::level::ui::UiBuilder::screen_at`]), `Screen::hit_test` вычитает `origin_листа` сам — аргумент ему `точка − origin_окна`.
            // Прибавка `+ sheet_x/y` возвращала листу его угол (DatabaseSheet `81,39`): вся кликабельная зона стояла левее-выше нарисованного, под-вкладки не нажимались там, где игрок их видит, а клик по видной под-вкладке уходил в `back` и закрывал журнал («табы не кликаются»).
            let mut dispatch_screen = name;
            let sheet_name;
            if name == "JournalScreen" && hit.is_none() {
                // Тот же выбор активного листа, что при рисовании: страница новостей раньше не испытывалась (`JOURNAL_TABS.get(3)` = None), и клики по ней уходили в пустоту.
                let sheet = journal_active_sheet(self.ui.screen_page)
                    .and_then(|sheet| self.ui.in_game_screens.get(sheet));
                if let (Some(journal), Some(sheet)) = (screen, sheet) {
                    let (journal_x, journal_y) = journal.origin();
                    if let Some(widget) = sheet.hit_test(x - journal_x, y - journal_y) {
                        hit = Some(widget.name.clone());
                        sheet_name = sheet.name.clone();
                        dispatch_screen = sheet_name.as_str();
                    }
                }
            }
            // Клик по МАРКЕРУ флага на локальной карте — `sub_471560` (NavigationSheet::Flag, фаза 3): у оригинала маркеры — дочерние виджеты `level_map`, лежат ПОВЕРХ; у порта таблицей не объявлены, поэтому точка испытывается, когда hit пришёл в `level_map` (или мимо всех виджетов листа).
            // Зона — квадрат маркера 24×24 (`Flags/<цвет>.tga`, [КОРПУС]) вокруг своей точки; под ним поднимается модальный `FlagDescScreen` (`sub_45DCF0`). Метки городской карты (`MapEpisode`, `sub_4728C0`) — другой класс, своего окна нет.
            if name == "JournalScreen"
                && self.ui.screen_page == 2
                && self.navigation.mode == 0
                && hit.as_deref().is_none_or(|widget| widget == "level_map")
            {
                if let Some(index) = self.navigation_flag_under(x, y) {
                    self.flag_desc_open(index);
                    return true;
                }
                // Мимо маркера, но по `level_map`: hit как есть (клик по карте — ничего).
                if hit.as_deref() == Some("level_map") {
                    return true;
                }
            }
            // `{ДИЗ}` `sub_4BBF40` (мышь статика): на событии нажатия (`a2[5]`) статик играет СВОЙ `static_sound_click` (`this+21`) через общий проигрыватель (`this+10`, `vt[1]`) и только потом шлёт событие хозяину. Звук идёт на нажатии, а не на отпускании; пустая колонка молчит. Журнал `JournalScreen` колонки `static_sound_click` не несёт (его вкладки `database`/`journal`/`navigation` — статики, а `button_sound_*` у статика не читаются: `sub_48BA10` берёт одну колонку), так что вкладки у оригинала немые.
            if let Some(name) = hit
                .as_deref()
                .and_then(|widget| self.static_click_sound_name(dispatch_screen, widget))
            {
                self.ui.widget_sounds.play(&name);
            }
            // КНОПКА и СТАТИК на нажатии только ВДАВЛИВАЮТСЯ (`{ДИЗ}` `sub_4BD3E0` + `sub_4717E0`/`sub_471BB0`: фаза 1 — курсорная подмена, фаза 3 — ДЕЙСТВИЕ по отпусканию, `sub_4BD5F0` — ушёл курсор, действия нет).
            // Статики-закладки (вкладки, под-вкладки, `ok`/`cancel` редактора, кнопки режима карты) раньше действовали на нажатии — расхождение снято: вдавливаются и исполняются в [`Self::screen_release`]. Нарисованное состояние статики не трогаем: нажатие меняет только курсор (`sub_4BC060`), не картинку.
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
                    self.ui.armed_screen_button =
                        Some((dispatch_screen.to_owned(), widget.to_owned()));
                    self.refresh_screen_button_states(x, y);
                    return true;
                }
            }
            // Сетка ячеек приходит из своей таблицы в АВТОРСКИХ координатах листа, а лист стоит по центру устройства: клик переводится в его систему, как `Screen::hit_test` строчкой выше для виджетов.
            let (origin_x, origin_y) =
                screen.map_or((0, 0), crate::logic::interface::Screen::origin);
            let (local_x, local_y) = (x - origin_x, y - origin_y);
            // ≙ `{ДИЗ sub_45F8C0}` (+ сёстры 0x45F7E0/0x45F9A0): при ЛКМ по окну реплики (`dword_70DA54` != 0) форма зовёт у текстбокса `content` слот 59 (vt+236) — дописать строку до конца — ТОЛЬКО когда виджет под курсором отсутствует или это сам `content` (`v2 == 0 || v2 == sub_48A730(this, "content")`);
            // `back` и статики `up`/`down` завершению не подлежат. Окно НЕ закрывается: жетон `+92` взводят только `back` и четыре клавиши.
            if name == "DialogScreen"
                && self.say.window.is_some()
                && hit
                    .as_deref()
                    .is_none_or(|widget| widget == crate::logic::say::CONTENT_WIDGET)
            {
                if let Some(window) = self.say.window.as_mut() {
                    window.finish_typing();
                }
                return true;
            }
            match hit {
                Some(widget) => self.handle_screen_widget(dispatch_screen, &widget),
                // `InventoryScreen`: у сетки слотов своего виджета нет — клик, не попавший ни в один НАСТОЯЩИЙ виджет, и есть сигнал игры, что он лёг на сетку; здесь спрашивается `SlotLayout::hit`.
                None if name == "InventoryScreen" => self.click_inventory_slot(local_x, local_y),
                // Та же причина над объединённой раскладкой `TradeScreen` ([`Self::trade_layout`]).
                None if name == "TradeScreen" => self.click_trade_slot(local_x, local_y),
                None => {}
            }
            return true;
        }
        self.handle_hud_click(x, y, width, height, was_double)
    }

    /// Кнопка ли виджет открытого экрана — по этому [`Self::screen_click`] решает, ждать отпускания или действовать сразу.
    pub(in crate::level::scene) fn screen_widget_is_button(
        &self,
        screen: &str,
        widget: &str,
    ) -> bool {
        matches!(
            self.ui
                .in_game_screens
                .get(screen)
                .and_then(|sheet| sheet.widget(widget))
                .map(|widget| &widget.body),
            Some(crate::logic::interface::Body::Button(_))
        )
    }

    /// Отпускание левой кнопки над открытым экраном ≙ ветка `a2[284] || a2[412]` в `{ДИЗ}` `sub_4BD3E0` (`0x4BD3E0`) и фаза 3 статика в `sub_4717E0`/`sub_471BB0`: кнопка возвращается в `Selected`, и ЗДЕСЬ выполняется действие — но только если отпустили над той же кнопкой, которую вдавили (`sub_4BD5F0`, `0x4BD5F0`: ушёл курсор — `Normal`, действия нет).
    /// Статики журнала и торговли ходят тем же путём; для вложенных листов журнала диспетчер идёт ИМЕНЕМ ЛИСТА (`DatabaseSheet`/…), сохранённым при нажатии.
    pub(in crate::level::scene) fn screen_release(&mut self, x: i32, y: i32) {
        let Some((dispatch_screen, armed)) = self.ui.armed_screen_button.take() else {
            return;
        };
        let Some(name) = self.ui.screens.current_name() else {
            self.refresh_screen_button_states(x, y);
            return;
        };
        // Точка отпускается над тем же листом, где нажимала: для вложенного листа журнала hit-test открытого окна мимо — лист испытывается со сдвигом окна ([`Self::screen_click`]).
        let over = if name == "JournalScreen" && dispatch_screen != "JournalScreen" {
            let journal_origin = self
                .ui
                .in_game_screens
                .get("JournalScreen")
                .map(crate::logic::interface::Screen::origin);
            let sheet_hit = journal_origin.and_then(|(journal_x, journal_y)| {
                self.ui
                    .in_game_screens
                    .get(&dispatch_screen)
                    .and_then(|sheet| sheet.hit_test(x - journal_x, y - journal_y))
                    .map(|widget| widget.name.clone())
            });
            sheet_hit.as_deref() == Some(armed.as_str())
        } else {
            self.ui
                .in_game_screens
                .get(name)
                .and_then(|screen| screen.hit_test(x, y))
                .is_some_and(|widget| widget.name == armed)
        };
        self.refresh_screen_button_states(x, y);
        if over {
            // Ветка C `sub_4BD3E0`: клик по зажатой кнопке играет слот `normal` — звук отпускания (у журнала колонка пуста, у других листов может быть).
            self.play_button_release_sound(&dispatch_screen, &armed);
            self.handle_screen_widget(&dispatch_screen, &armed);
        }
    }

    /// Статик ли виджет открытого экрана — второй кандидат на «нажатие-отпускание» ([`Self::screen_click`]): вкладки журнала, под-вкладки базы, `ok`/`cancel` редактора, кнопки режима карты — все `static` в таблицах, и у оригинала их действие на фазе 3 (`sub_4717E0`, `sub_471BB0`).
    pub(in crate::level::scene) fn screen_widget_is_static(
        &self,
        screen: &str,
        widget: &str,
    ) -> bool {
        matches!(
            self.ui
                .in_game_screens
                .get(screen)
                .and_then(|sheet| sheet.widget(widget))
                .map(|widget| &widget.body),
            Some(crate::logic::interface::Body::Static(_))
        )
    }

    /// Три состояния кнопки открытого экрана по одному кадровому вопросу «где курсор» (`{ДИЗ}` `sub_4BD3E0` + `sub_4BD5F0`): вдавленная — `Pushed`, под курсором — `Selected`, остальные — `Normal`. У оригинала это события `MouseEnter`/`MouseLeave` виджета; порт спрашивает про весь лист сразу: хит-тест один на лист ([`crate::logic::interface::Screen::hit_test`]), второй копии цепочки быть не должно.
    pub(in crate::level::scene) fn refresh_screen_button_states(&mut self, x: i32, y: i32) {
        use crate::logic::interface::{Body, ButtonState};

        let Some(name) = self.ui.screens.current_name() else {
            return;
        };
        let armed = self.ui.armed_screen_button.clone();
        let Some(screen) = self.ui.in_game_screens.get_mut(name) else {
            return;
        };
        let hovered = screen.hit_test(x, y).map(|widget| widget.name.clone());
        // Звуки кнопок ≙ веткам A/B `sub_4BD3E0` и уходу `sub_4BD5F0`: собираются по ПЕРЕХОДУ состояния (кадровый вопрос «где курсор» повторяется каждый кадр, звук — один раз на вход/нажатие).
        let mut played: Vec<String> = Vec::new();
        for widget in &mut screen.widgets {
            if let Body::Button(button) = &mut widget.body {
                let next = if armed.as_ref().map(|(_, w)| w.as_str()) == Some(widget.name.as_str())
                {
                    ButtonState::Pushed
                } else if hovered.as_deref() == Some(widget.name.as_str()) {
                    ButtonState::Selected
                } else {
                    ButtonState::Normal
                };
                let previous = match button.state {
                    ButtonState::Normal => HotspotState::Normal,
                    ButtonState::Selected => HotspotState::Hover,
                    ButtonState::Pushed => HotspotState::Pressed,
                };
                let sounds = button_widget_sounds(&button.sounds);
                for name in widget_mouse_sounds(
                    &sounds,
                    previous,
                    next != ButtonState::Normal,
                    next == ButtonState::Pushed,
                ) {
                    played.push(name.to_owned());
                }
                button.state = next;
            }
        }
        for name in played {
            self.ui.widget_sounds.play(&name);
        }
    }

    /// Имя `static_sound_click` статика открытого экрана (`{ДИЗ}` `sub_4BBF40`): играется на нажатии. Пустая колонка и не-статик — `None`.
    pub(in crate::level::scene) fn static_click_sound_name(
        &self,
        screen: &str,
        widget: &str,
    ) -> Option<String> {
        self.ui
            .in_game_screens
            .get(screen)
            .and_then(|sheet| sheet.widget(widget))
            .and_then(|widget| match &widget.body {
                crate::logic::interface::Body::Static(static_widget) => static_widget.sound.clone(),
                _ => None,
            })
    }

    /// Играет `static_sound_click` статика ([`Self::static_click_sound_name`]).
    pub(in crate::level::scene) fn play_static_click_sound(&mut self, screen: &str, widget: &str) {
        if let Some(name) = self.static_click_sound_name(screen, widget) {
            self.ui.widget_sounds.play(&name);
        }
    }

    /// Слот `normal` кнопки (звук отпускания, ветка C `sub_4BD3E0`). У статика колонки нет.
    fn play_button_release_sound(&mut self, screen: &str, widget: &str) {
        let name = self
            .ui
            .in_game_screens
            .get(screen)
            .and_then(|sheet| sheet.widget(widget))
            .and_then(|widget| match &widget.body {
                crate::logic::interface::Body::Button(button) => {
                    let sounds = button_widget_sounds(&button.sounds);
                    widget_release_sound(&sounds, true).map(str::to_owned)
                }
                _ => None,
            });
        if let Some(name) = name {
            self.ui.widget_sounds.play(&name);
        }
    }

    /// Действия рамки, которые порт честно умеет: закрыться, переключить вкладки (три листа `JournalScreen`, пять фильтров `TradeScreen`) и `buy`/`sell`/`up_buy`/`down_buy` `TradeScreen`. Остальное на этих пяти экранах — данные, которыми владеют другие блоки, поэтому здесь намеренно останов, а не догадка.
    /// `prev_hero`/`next_hero` закрыты блоком C: здесь стояла заглушка «порядок выделения корпус не называет» — называет: `sub_572110` (`0x572110`) строит `RadiusHeroScroller` по позиции торговца и радиусу `dword_710C18` (`5.0f`), листаются бойцы У ПРИЛАВКА ([`Self::scroll_trade_hero`]).
    pub(in crate::level::scene) fn handle_screen_widget(&mut self, screen: &str, widget: &str) {
        use crate::logic::screens::GameScreenState;
        // `DialogScreen` — единственный экран, который НЕ закрывается кликом сам: `back` (`sub_45E870`) только взводит жетон `+92`, экран снимает `SayAct`, вернувшись из вложенного цикла ([`Self::finish_say_window`]). Ветка ПЕРЕД общей: имя кнопки то же — `back`.
        if screen == "DialogScreen" {
            if widget == crate::logic::say::BACK_BUTTON {
                self.close_say_window();
            }
            return;
        }
        // Лист дневника — свой контракт `ok`/`cancel` (редактор), который НЕ закрывает журнал. Ветка ПЕРЕД общей `ok`/`cancel`-закрывалкой: имена совпадают, семантика JournalSheet другая (`sub_470830` команды 5/6/7).
        if screen == "JournalSheet" {
            self.handle_journal_sheet_widget(widget);
            return;
        }
        // Биография героя: `ok` закрывает её (вложенный цикл `sub_45E4C0`), лист персонажа под ней остаётся.
        if screen == "HeroInfoScreen" {
            if widget == "ok" {
                self.close_hero_info();
            }
            return;
        }
        // `is_tip_back` = «Закрыть (Esc)», и каждый из пяти листов несёт для него одно имя виджета (`back` у инвентаря и торговли, `ok` у информации о герое, `power` у журнала).
        if matches!(widget, "back" | "ok" | "cancel" | "power") {
            // (D22/`5B0770`) Кнопка закрытия торговли (`587B70`) допускает выход только при пустом DragDropManager (`5B0770 == 0`); предмет на курсоре ([`InventoryUi::held`]) — запрет: закрытие унесло бы прилавок ([`Self::return_unsold_goods`]) вместе с предметом в руке игрока.
            if screen == "TradeScreen" && self.inventory.held.is_some() {
                return;
            }
            self.open_screen(GameScreenState::None);
            return;
        }
        // Имена экранов исключают друг друга: у каждого свой обработчик, проваливаться дальше нечему.
        match screen {
            "InventoryScreen" => self.handle_inventory_screen_widget(widget),
            "DatabaseSheet" => self.handle_database_sheet_widget(widget),
            "JournalScreen" => self.handle_journal_screen_widget(screen, widget),
            "NavigationSheet" => self.handle_navigation_sheet_widget(widget),
            "TradeScreen" => self.handle_trade_screen_widget(screen, widget),
            _ => {}
        }
    }

    /// Виджеты листа дневника: четыре кнопки правки и `ok`/`cancel` редактора.
    fn handle_journal_sheet_widget(&mut self, widget: &str) {
        match widget {
            "newtheme" => self.journal_sheet_command(0),
            "deltheme" => self.journal_sheet_command(1),
            "newentry" => self.journal_sheet_command(2),
            "delentry" => self.journal_sheet_command(3),
            "ok" => {
                // `ok` действует только в режиме редактора (виджеты спрятаны конструктором `sub_46F210` в режиме показа — клик по невидимому невозможен, hit_test проверяет visible).
                if self.journal.editor.is_some() {
                    match self.journal.editor {
                        Some(JournalEditorKind::Header) => self.journal_sheet_command(5),
                        Some(JournalEditorKind::Content) => self.journal_sheet_command(6),
                        None => {}
                    }
                }
            }
            "cancel" => self.journal_sheet_command(7),
            _ => {}
        }
    }

    /// Виджеты экрана инвентаря: «Уволить», «Разрядить», кнопки leveluper'а, смена героя.
    fn handle_inventory_screen_widget(&mut self, widget: &str) {
        // Кнопка «Уволить» (`dismiss`, `is_tip_dismiss`) ≙ команда `0` контроллера `InventoryFormImp3` (`sub_58A560` case `0` → `sub_589E10`). Гейт кнопки — байт `+108` записи персонажа (`sub_589B10`: `sub_46D2B0(экран, 0, гейт && *(описание+108) != 0)`);
        // у порта нет выключения КАРТИНКИ кнопки — гейт стоит на клике, нажатие молчит (та же пара, что у кнопок leveluper'а выше).
        if widget == "dismiss" {
            self.ask_dismiss_selected_hero();
            return;
        }
        // Кнопка «Разрядить» (`is_tip_unload`) ≙ команда 1 контроллера инвентаря (`sub_58A560` case 1 → `sub_5B2CF0`): журнал оружия из группы рук встаёт на курсор drag&drop. Привязка кнопки к команде доказана согласованностью двух форм (у инвентаря и торговли ровно одна разрядка и один виджет `unload`).
        if widget == "unload" {
            let out = self.unload_selected_weapon();
            if let Some(unload) = out {
                // «разряжено: … на курсоре» — порт-прибавка; у оригинала разрядка молчит, отправителя в ленту нет. Только stderr.
                self.tech_note(format!(
                    "разряжено: {} x{} на курсоре",
                    unload.ammo, unload.rounds
                ));
            }
            return;
        }
        // Кнопки leveluper'а — `<имя>_flash_plus`/`<имя>_flash_minus` (`InventoryScreen.txt`, пара на каждую характеристику). Имя → индекс — [`HERO_TRAIT_WIDGETS`], порядок как у менеджера повышения.
        // Гейты (`sub_58B1B0`: minus только при ненулевой временной, plus — при остатке > 0 и пределах `5899B0`) стоят внутри обработчиков — у оригинала сам mutator (`sub_58A310`/`sub_589AF0`) их не проверяет.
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
        // Кнопка «инфо» (`info`, `is_tip_info`) ≙ команда 3 контроллера инвентаря (`sub_58A560` case 3 → `sub_550760`): биография героя.
        if widget == "info" {
            self.open_hero_info();
            return;
        }
        // (`58A330` → `58A140`) Смена героя ПРИМЕНЯЕТ распределение прежнего: слот 1 привязки (`sub_58AA00`) коммитит старого и обнуляет временные ДО привязки нового; затем лист показывает другое тело (`sub_572110`-подобный обход отряда — [`Self::cycle_squad_selection`], тот же, что у `N`).
        match widget {
            "prev_hero" => {
                self.leveluper_commit();
                self.cycle_squad_selection(false);
            }
            "next_hero" => {
                self.leveluper_commit();
                self.cycle_squad_selection(true);
            }
            _ => {}
        }
    }

    /// Виджеты листа database: кнопки под-вкладок юнитов.
    fn handle_database_sheet_widget(&mut self, widget: &str) {
        // Кнопки под-вкладок листа database (`outfit`/`tech`/`forces`/`people`). Пустой юнит кнопкой не является (`sub_470E40` его погасил) — клик молчит; непустой становится активным (`sub_471FA0`/`sub_471260`) и показывает текущую запись с гашением «непрочитано».
        if crate::logic::handbook::UNITS
            .iter()
            .any(|unit| unit.widget == widget)
        {
            self.database.switch(widget, &self.level);
        }
    }

    /// Виджеты экрана журнала: вкладки, четыре стрелки, три строчки `*_update`.
    fn handle_journal_screen_widget(&mut self, screen: &str, widget: &str) {
        if let Some(page) = JOURNAL_TABS.iter().position(|(tab, _)| *tab == widget) {
            self.switch_journal_tab(screen, page);
            return;
        }
        match widget {
            "up" | "down" | "left" | "right" => self.journal_arrow_navigate(widget),
            // Три строчки `*_update` кликабельны: клик шлёт слот 2 контроллера формы (`sub_58F260`) с индексом кнопки 0/1/2 (`{ДИЗ 4717E0}`, фаза 3: `(*(owner+8))(owner, v5)`), НО только при погашенном байте включённости (`*((this+164)+8*v5) == 0`).
            // Байтом заведует `sub_470010` (тик `sub_58CF40`): он нулевой у НЕПРОЧИТАННОГО раздела (state 0, светлая `_n`) и взведён у прочитанного (state 2, тёмная `_p`) — светлая строчка кликается, тёмная мертва.
            name @ ("database_update" | "journal_update" | "navigation_update") => {
                self.journal_update_line(name);
            }
            _ => {}
        }
    }

    /// Клик по вкладке журнала: переключить страницу, перекрасить кнопки вкладок.
    fn switch_journal_tab(&mut self, screen: &str, page: usize) {
        // ≙ `sub_4717E0`: повторный клик по УЖЕ активной вкладке шлёт контроллеру код 4 — возврат к листу новостей, а не повторный выбор страницы (`{ДИЗ 471991 push 4}`).
        if self.ui.screen_page == page {
            self.ui.screen_page = JOURNAL_NEWS_PAGE;
            return;
        }
        self.activate_journal_tab(screen, page);
    }

    /// ≙ `sub_4712B0`: вкладка `page` становится активной (зажата), остальные отпущены; лист показан.
    fn activate_journal_tab(&mut self, screen: &str, page: usize) {
        self.ui.screen_page = page;
        // Активация листа navigation гасит «появилась новая карта» (`sub_591650`: byte_70FC20 и байт листа — в 0).
        if page == 2 {
            self.navigation.dirty = false;
        }
        for (index, (tab, _)) in JOURNAL_TABS.iter().enumerate() {
            if let Some(button) = self
                .ui
                .in_game_screens
                .get_mut(screen)
                .and_then(|sheet| sheet.widget_mut(tab))
            {
                crate::logic::screens::set_static_state(button, usize::from(index == page));
            }
        }
    }

    /// Четыре кнопки-стрелки — навигация по АКТИВНОМУ листу (раньше они всегда листали квестовый лог, хотя первая вкладка — database).
    fn journal_arrow_navigate(&mut self, widget: &str) {
        // Контракт команд один у всех листов ≙ `sub_58E9A0` (лист дневника) и слот 5 юнитов database (`sub_58FFA0` и братья).
        // Живой прогон владельца подтвердил прочтение по виду стрелок: **up/down — ТЕМЫ** (up = следующая, down = предыдущая), **left/right — ЗАПИСИ** (left = предыдущая, right = следующая), зацикливание в пределах группы.
        // Разведдок J-3 переворачивал оси по байтовому прочтению «коды 0/1 → `sub_593180` = выводчик ЗАПИСИ» (то же, что опровергнуто своп текстов выше): байтовый разбор 593180/591CE0 требует переразбора — ОТСТУПЛЕНИЕ.
        match widget {
            "up" => match self.ui.screen_page {
                0 => self.database.navigate(1, 0, &self.level),
                1 => self.journal.navigate(1, 0),
                // `58EAF0`: код 0 — следующий канал (циклично).
                crate::level::scene::JOURNAL_NEWS_PAGE => self.journal.news_navigate(0),
                _ => {}
            },
            "down" => match self.ui.screen_page {
                0 => self.database.navigate(-1, 0, &self.level),
                1 => self.journal.navigate(-1, 0),
                // Код 1 — предыдущий канал.
                crate::level::scene::JOURNAL_NEWS_PAGE => self.journal.news_navigate(1),
                _ => {}
            },
            "left" => match self.ui.screen_page {
                0 => self.database.navigate(0, -1, &self.level),
                1 => self.journal.navigate(0, -1),
                // NewsSheet: у 58EAF0 код 2 — своя семантика (предыдущая запись канала).
                crate::level::scene::JOURNAL_NEWS_PAGE => self.journal.news_navigate(2),
                _ => {}
            },
            "right" => match self.ui.screen_page {
                0 => self.database.navigate(0, 1, &self.level),
                1 => self.journal.navigate(0, 1),
                // NewsSheet: код 3 — следующая запись канала.
                crate::level::scene::JOURNAL_NEWS_PAGE => self.journal.news_navigate(3),
                _ => {}
            },
            _ => {}
        }
    }

    /// Клик по строчке `*_update` экрана журнала ≙ слот 2 контроллера формы `sub_58F260`: лист раздела показывается «к непрочитанному» (`slot2(sheet, 1)`), затем включается вкладка раздела (`sub_4712B0`). Тёмная строчка (раздел прочитан) мертва.
    fn journal_update_line(&mut self, name: &str) {
        let index = match name {
            "database_update" => 0usize,
            "journal_update" => 1,
            _ => 2,
        };
        let unread = self
            .ui
            .in_game_screens
            .get("JournalScreen")
            .and_then(|screen| screen.widget(name))
            .is_some_and(|widget| match &widget.body {
                crate::logic::interface::Body::Static(art) => art.state == 0,
                _ => false,
            });
        if !unread {
            return;
        }
        match index {
            // `sub_5913A0` (`a2 == 1`): первый юнит с непрочитанным, в нём первая непрочитанная запись (`sub_594870`).
            0 => self.database.activate_unread(&self.level),
            // `sub_591210` (`a2 == 1`): `sub_594C80` — первая непрочитанная запись дневника, тема и запись на экран.
            1 => self.journal.jump_to_unread(),
            // `sub_591650` от `a2` не зависит: показ листа гасит «новую карту» (в [`Self::activate_journal_tab`]).
            _ => {}
        }
        self.activate_journal_tab("JournalScreen", index);
    }

    /// Виджеты листа navigation: кнопки режима карты.
    fn handle_navigation_sheet_widget(&mut self, widget: &str) {
        // Кнопки режима карты — `sub_471BB0`. Фаза 3 (отпускание): клик по УЖЕ зажатой кнопке только снимает её зажатие (`case 3`, ветка `flag != 0`) и НЕ переключает режим; клик по чужой гасит обе, зажимает свою и шлёт контроллеру (слот 2 = `sub_472980`) индекс 0/1.
        // `usize::MAX` — «ни одна не зажата», состояние после клика по активной кнопке (байты +124/+132 = 0/0).
        if let Some(mode) = ["localmap", "citymap"].iter().position(|n| *n == widget) {
            if self.navigation.mode == mode {
                self.navigation.mode = usize::MAX;
                if let Some(button) = self
                    .ui
                    .in_game_screens
                    .get_mut("NavigationSheet")
                    .and_then(|sheet| sheet.widget_mut(widget))
                {
                    crate::logic::screens::set_static_state(button, 0);
                }
                return;
            }
            self.navigation.mode = mode;
            for (index, name) in ["localmap", "citymap"].iter().enumerate() {
                if let Some(button) = self
                    .ui
                    .in_game_screens
                    .get_mut("NavigationSheet")
                    .and_then(|sheet| sheet.widget_mut(name))
                {
                    crate::logic::screens::set_static_state(button, usize::from(index == mode));
                }
            }
        }
    }

    /// Виджеты экрана торговли: вкладки фильтров, `buy`/`sell`, листание предметов и героев.
    fn handle_trade_screen_widget(&mut self, screen: &str, widget: &str) {
        if let Some(page) = TRADE_TABS.iter().position(|(tab, _)| *tab == widget) {
            self.ui.screen_page = page;
            self.trade.selected = 0;
            for (index, (tab, _)) in TRADE_TABS.iter().enumerate() {
                if let Some(button) = self
                    .ui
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
            // `RadiusHeroScroller`: `sub_572110` (`0x572110`) заполняет скроллер ПОЗИЦИЕЙ ТОРГОВЦА и радиусом `dword_710C18` = `0x40A00000` = `5.0f` — листаются не все, а стоящие у прилавка ([`Self::scroll_trade_hero`]).
            "prev_hero" => self.scroll_trade_hero(false),
            "next_hero" => self.scroll_trade_hero(true),
            _ => {}
        }
    }

    /// `up_buy`/`down_buy` листают [`TradeUi::selected`] по списку ТЕКУЩЕЙ вкладки с замыканием, а не зажимом: «за концом» оригиналу не нужно выключать свои две стрелки (`ts_tip_up_buy` = «Следующий предмет», `ts_tip_down_buy` = «Предыдущий предмет», о границе ни слова).
    pub(in crate::level::scene) fn trade_page(&mut self, forward: bool) {
        let len = self.trade_tab_stock().len();
        if len == 0 {
            return;
        }
        self.trade.selected = if forward {
            (self.trade.selected + 1) % len
        } else {
            (self.trade.selected + len - 1) % len
        };
    }
}
