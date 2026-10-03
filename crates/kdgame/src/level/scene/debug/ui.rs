//! Отладочные доступы: интерфейс и ввод.

use crate::level::scene::*;

impl GameScene {
    /// test/capture seam: «забрать» с полки трупа предмет, чьё описание
    /// содержит `what`, — тот же хвост [`Self::take_corpse_shelf_item`], каким идёт
    /// настоящий клик по слоту. Двойник [`Self::debug_take_from_box`] для харнесса
    /// (`sandbox take_shelf <имя> <подстрока>`); полка трупа читается у тела `index`
    /// (источник признака «полка открыта» — [`Self::corpse_shelf`], не боец).
    /// Ревью 08.09: без ОТКРЫТОЙ полки шов отказывает — иначе он брал бы с пола
    /// напрямую, воспроизводя убранный клик-подбор дропа; ввод заперт -- отказ.
    #[doc(hidden)]
    pub fn debug_take_from_corpse_shelf(&mut self, index: usize, what: &str) -> bool {
        if self.player_input_locked() {
            eprintln!(
                "kdr level {}: input locked -- take_from_corpse_shelf refused",
                self.level_name
            );
            return false;
        }
        if self.corpse_shelf.is_none() {
            return false;
        }
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        let Some((entry, item)) = self
            .ground_entries_under(placement)
            .into_iter()
            .find(|(_, item)| carried_description(item).contains(what))
        else {
            return false;
        };
        self.take_corpse_shelf_item(entry, item);
        true
    }

    /// M8 block 4 test/capture seam: [`Self::open_screen`] without a click or a key — the same
    /// `Screens::show` (`sub_4816D0`) path, so a capture proves the real one.
    ///
    /// Блок C: у `TradeScreen` есть аргумент — торговец ([`Self::trade_partner`]), и снимок
    /// экрана без него показал бы пустые полки. Поэтому здесь, **и только здесь**, партнёром
    /// становится торговец с НАИМЕНЬШИМ номером, если игрок ещё ни к кому не подошёл. Это
    /// отладочный шов, а не игровая логика: настоящий путь — клик по телу торговца
    /// ([`Self::start_use_approach_at_cursor`]), и он торговца знает.
    ///
    /// ⚠️ **`R4a1b`: «первый посаженный» — снятая правда.** Товар лежит внутри записи (`R4a2`), и
    /// обход выдаёт записи по возрастанию НОМЕРА, а не по месту в списке расстановки.
    /// Записано в `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
    pub fn debug_open_screen(&mut self, state: crate::logic::screens::GameScreenState) {
        if state == crate::logic::screens::GameScreenState::Trade && self.trade_with.is_none() {
            if let Some(first) = self.first_trader_with_stock() {
                eprintln!(
                    "kdr level {}: debug_open_screen(Trade) with no approached trader -- \
                     standing in the level's FIRST seated trader #{first} (capture seam only)",
                    self.level_name
                );
                self.open_trade_with(first);
                return;
            }
        }
        self.open_screen(state);
    }

    /// **L2б** test/capture seam: какой образец озвучки реплики сейчас УДЕРЖИВАЕТСЯ окном —
    /// поле `DialogScreen+0x64` оригинала ([`crate::logic::sound::SoundBridge::speech_held`]).
    ///
    /// `None` — дескриптора нет, то есть голос оборван и освобождён.
    #[must_use]
    pub fn debug_speech_held(&self) -> Option<&str> {
        self.sound.speech_held()
    }

    /// test/capture seam: заставить следующий кадр СОБРАТЬ УРОВЕНЬ ЗАНОВО — то же, что делают
    /// два настоящих писателя `Self::gpu = None`: скриптовый спавн ([`Self::spawn_by_sys_id`]) и
    /// снятие тела ([`Self::undraw_bodies`]).
    ///
    /// Существует потому, что пересборка — единственный момент, когда инстансы рендера строятся из
    /// слепка загрузки, и именно там расходились фигура и кольцо (живой прогон 2026-08-19,
    /// находка 3.3). Заводить в тесте целый скрипт со спавном ради одного присваивания было бы
    /// дороже, а путь после этой строки полностью настоящий.
    pub fn debug_rebuild_level_next_frame(&mut self) {
        self.gpu = None;
    }

    /// test/capture seam: номер РИСУЕМОГО тела для размещения `index` — тот самый перевод
    /// ([`Self::drawn_body`]), который забывали уже трижды. `None` — тело не рисуется.
    #[must_use]
    pub fn debug_drawn_body_index(&self, index: usize) -> Option<usize> {
        self.drawn_body(index)
    }

    /// test/capture seam: какое РИСУЕМОЕ тело рендер сейчас не рисует, потому что из его глаз
    /// смотрят — то, что положил [`crate::level::gpu::GpuLevel::set_hidden_character`] (там же и
    /// разбор оригинала).
    ///
    /// `None`, если уровень ещё не собран или режим выключен.
    #[must_use]
    pub fn debug_hidden_character(&self) -> Option<usize> {
        self.gpu.as_ref()?.hidden_character()
    }

    /// test/capture seam: где НАРИСОВАННОЕ тело `index` стоит прямо сейчас, против
    /// [`Self::debug_body_world_position`] («где тело по логике»).
    ///
    /// Ровно эта пара и разъезжалась у владельца на `china_town`: кольцо рисуется по логическому
    /// месту, фигура — по инстансу рендера, а пересборка уровня возвращала инстансы в места
    /// загрузки ([`Self::all_body_transforms`]).
    ///
    /// `None`, если уровень ещё не собран (не было ни одного кадра) или тело не рисуется.
    #[must_use]
    pub fn debug_drawn_body_position(&self, index: usize) -> Option<[f32; 3]> {
        let drawn = self.drawn_body(index)?;
        Some(self.gpu.as_ref()?.character_position(drawn)?.to_array())
    }

    /// `R4d` test/capture seam: то же место, но по номеру УЖЕ РИСУЕМОГО тела, без перевода.
    ///
    /// Нужен там, где переводить нечем: у ТРУПА записи в реестре нет (`R4c`), значит и
    /// [`Self::drawn_body`] по его прежнему номеру отвечает `None`, — а фигура на карте есть, и
    /// проверка обязана уметь спросить, где она.
    #[must_use]
    pub fn debug_gpu_body_position(&self, drawn: usize) -> Option<[f32; 3]> {
        Some(self.gpu.as_ref()?.character_position(drawn)?.to_array())
    }

    /// `R4d` test/capture seam: то же движение, но по номеру УЖЕ РИСУЕМОГО тела — пара к
    /// [`Self::debug_gpu_body_position`], нужна там же и потому же: у трупа записи нет, а фигура
    /// есть.
    #[must_use]
    pub fn debug_gpu_action(&self, drawn: usize) -> Option<(Action, f32)> {
        self.gpu.as_ref()?.character_action(drawn)
    }

    /// test/capture seam: какая пара (строка, клип внутри строки) играет на УЖЕ
    /// РИСУЕМОМ теле — тот самый `+0x160` оригинала, снятый с рендера. Пара к
    /// [`Self::debug_gpu_action`], по той же причине: у трупа записи нет, а проверять «труп
    /// переигрывает ВЫБРАННЫЙ клип смерти через пересборки» надо по фигуре.
    #[must_use]
    pub fn debug_gpu_clip(&self, drawn: usize) -> Option<(Action, usize)> {
        self.gpu.as_ref()?.character_clip(drawn)
    }

    /// test/capture seam: строка матрицы клипов УЖЕ РИСУЕМОГО тела — пара к
    /// [`Self::debug_drawn_stance_pools`], по той же причине, что у [`Self::debug_gpu_action`]:
    /// у трупа записи в реестре нет, и спросить его строку можно только по номеру рисуемого тела.
    #[must_use]
    pub fn debug_gpu_stance_pools(&self, drawn: usize) -> Option<StancePools> {
        self.gpu.as_ref()?.character_stance_pools(drawn)
    }

    /// test/capture seam: из какой строки матрицы клипов НАРИСОВАННОЕ тело `index` играет прямо
    /// сейчас — пара к [`Self::debug_drawn_body_position`] и такая же проверка «а дошло ли до
    /// рендера то, что знает логика».
    ///
    /// Разъезжалась ровно эта пара: [`PopulationPlacement::stance`] оставался приседным (HUD
    /// рисовал «сидит», клетка стоила как в приседе), а инстанс после пересборки уровня играл
    /// СТОЯЧУЮ строку из слепка загрузки (`docs/bugs/2026-08-19-crouch-lost-on-rebuild.md`).
    ///
    /// `None`, если уровень ещё не собран (не было ни одного кадра) или тело не рисуется.
    #[must_use]
    pub fn debug_drawn_stance_pools(&self, index: usize) -> Option<StancePools> {
        let drawn = self.drawn_body(index)?;
        self.gpu.as_ref()?.character_stance_pools(drawn)
    }

    /// `R4d` test/capture seam: какое движение НАРИСОВАННОЕ тело `index` играет прямо сейчас и с
    /// какого показания часов уровня — пара к [`Self::debug_body_playing`] («что об этом знает
    /// запись») и такая же проверка «дошло ли до рендера то, что знает логика».
    ///
    /// Разъезжалась ровно эта пара: запись знала про выстрел, а пересобранный инстанс играл
    /// стоячий клип из слепка загрузки (`oracle/KNOWN_DIVERGENCES.md`, остаток строки `L15`).
    ///
    /// `None`, если уровень ещё не собран (не было ни одного кадра) или тело не рисуется.
    #[must_use]
    pub fn debug_drawn_action(&self, index: usize) -> Option<(Action, f32)> {
        let drawn = self.drawn_body(index)?;
        self.gpu.as_ref()?.character_action(drawn)
    }

    /// **L1** test/capture seam: клик мышью по интерфейсу в точке устройства.
    ///
    /// Мимо проходит ровно одно звено настоящего пути — чтение [`Self::cursor_screen`] и
    /// [`Self::frame_size`], которые пишет только [`Self::render`], то есть без кадра их нет.
    /// Всё остальное настоящее: экраны расставляются ТЕМ ЖЕ [`Self::layout_in_game_screens`], что
    /// и в отрисовке, а дальше идёт обычный [`Self::screen_click`].
    ///
    /// `true` — клик съеден интерфейсом.
    pub fn debug_screen_click(&mut self, x: i32, y: i32, width: i32, height: i32) -> bool {
        self.layout_in_game_screens(width, height);
        // Шов подаёт ОДИНАРНЫЙ клик: двойные пары считает [`Self::double_click`] на живом
        // вводе (`CMouse` оригинала), а шов — это клик без мыши.
        self.screen_click(x, y, width, height, false)
    }

    /// test/capture seam: ОТПУСКАНИЕ левой кнопки в той же точке — вторая половина настоящего
    /// нажатия кнопки экрана ([`Self::screen_release`], `[ДИЗ]` `sub_4BD3E0`: действие выполняет
    /// отпускание, а не нажатие).
    pub fn debug_screen_release(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.layout_in_game_screens(width, height);
        self.screen_release(x, y);
    }

    /// test/capture seam: какую из трёх картинок кнопка открытого экрана рисует ПРЯМО СЕЙЧАС
    /// (`Button+0x40` оригинала). Нужен затем, чтобы тест видел анимацию нажатия — то, чего
    /// владелец не увидел на кнопке `Ok` 2026-08-19.
    #[must_use]
    pub fn debug_screen_button_state(
        &self,
        screen: &str,
        widget: &str,
    ) -> Option<crate::logic::interface::ButtonState> {
        match self
            .in_game_screens
            .get(screen)?
            .widget(widget)
            .map(|widget| &widget.body)
        {
            Some(crate::logic::interface::Body::Button(button)) => Some(button.state),
            _ => None,
        }
    }

    /// test/capture seam: какое состояние статики открытого экрана нарисовано ПРЯМО
    /// СЕЙЧАС — зеркально [`Self::debug_screen_button_state`], для [`crate::logic::screens
    /// ::set_static_state`] (та же функция, что у кнопок). Вкладки журнала и его индикаторы
    /// `*_update` — статики, и всё их поведение видно только через выбранную картинку.
    #[must_use]
    pub fn debug_screen_static_state(&self, screen: &str, widget: &str) -> Option<usize> {
        match self
            .in_game_screens
            .get(screen)?
            .widget(widget)
            .map(|widget| &widget.body)
        {
            Some(crate::logic::interface::Body::Static(art)) => Some(art.state),
            _ => None,
        }
    }

    /// test/capture seam: устройство-точка центра маркера флага `index` — тот же
    /// пересчёт, что в [`Self::navigation_flag_under`] (картинка карты центрирована в
    /// `level_map`), чтобы тест кликал по НАРИСОВАННОМУ маркеру.
    #[must_use]
    pub fn debug_navigation_flag_point(&self, index: usize) -> Option<(i32, i32)> {
        let sheet = self.in_game_screens.get("NavigationSheet")?;
        let (sheet_x, sheet_y) = sheet.origin();
        let (journal_x, journal_y) = self.in_game_screens.get("JournalScreen")?.origin();
        let widget = sheet.widget("level_map")?;
        let (left, top, right, bottom) = widget.region.bounds();
        let rect = [
            left + sheet_x + journal_x,
            top + sheet_y + journal_y,
            right + sheet_x + journal_x,
            bottom + sheet_y + journal_y,
        ];
        let (mut map_left, mut map_top) = (rect[0], rect[1]);
        if let Some(map) = self
            .navigation_map
            .as_ref()
            .and_then(|map| self.ui_resources.picture(map))
        {
            map_left += (rect[2] - rect[0] - map.width as i32) / 2;
            map_top += (rect[3] - rect[1] - map.height as i32) / 2;
        }
        let flag = self.navigation_flags.get(index)?;
        Some((map_left + flag.x, map_top + flag.y))
    }

    /// test/capture seam: поднят ли модальный `FlagDescScreen` — текст его
    /// `content`, пока окно открыто.
    #[must_use]
    pub fn debug_flag_desc_content(&self) -> Option<String> {
        let window = self.flag_desc.as_ref()?;
        match window.screen.widget("content").map(|widget| &widget.body) {
            Some(crate::logic::interface::Body::TextBox(box_)) => Some(box_.style.text.clone()),
            _ => None,
        }
    }

    /// test/capture seam: дневник кампании — записи с их флагами, чтобы тест
    /// отличил пользовательскую запись (flag = 0) от сценарной (flag = 1).
    #[must_use]
    pub fn debug_journal_records(&self) -> Vec<(i32, i32, String, i32)> {
        crate::logic::pol::runtime::peek(|runtime| {
            runtime
                .journal()
                .diary()
                .records()
                .iter()
                .map(|record| (record.id, record.parent, record.text.clone(), record.flag))
                .collect()
        })
        .unwrap_or_default()
    }

    /// test/capture seam: текст текстового виджета открытого экрана — зеркально
    /// [`set_widget_text`], тем же перебором тел. Нужен, чтобы тест прочёл `theme_number`
    /// журнала и `name` карты, не заводя для каждого поля свой шов.
    #[must_use]
    pub fn debug_screen_widget_text(&self, screen: &str, widget: &str) -> Option<String> {
        match self
            .in_game_screens
            .get(screen)?
            .widget(widget)
            .map(|widget| &widget.body)
        {
            Some(crate::logic::interface::Body::Text(text)) => Some(text.text.clone()),
            Some(crate::logic::interface::Body::TextBox(text)) => Some(text.style.text.clone()),
            // Буфер редактора дневника живёт в телах edit/multiedit.
            Some(crate::logic::interface::Body::Edit(text))
            | Some(crate::logic::interface::Body::MultiEdit(text)) => Some(text.style.text.clone()),
            _ => None,
        }
    }

    /// **L1** test/capture seam: АБСОЛЮТНЫЙ прямоугольник виджета открытого экрана при окне
    /// `width × height` — то есть ровно то место, куда его рисует кадр.
    ///
    /// Регион виджета хранится относительно начала листа, поэтому здесь к нему прибавляется угол
    /// листа — ровно то, что делают [`crate::logic::interface::Screen::hit_test`] и
    /// [`crate::level::ui::UiBuilder::screen_at`], каждый со своей стороны.
    pub fn debug_screen_widget_rect(
        &mut self,
        screen: &str,
        widget: &str,
        width: i32,
        height: i32,
    ) -> Option<[i32; 4]> {
        self.layout_in_game_screens(width, height);
        let sheet = self.in_game_screens.get(screen)?;
        let (origin_x, origin_y) = sheet.origin();
        let (left, top, right, bottom) = sheet.widget(widget)?.region.bounds();
        Some([
            left + origin_x,
            top + origin_y,
            right + origin_x,
            bottom + origin_y,
        ])
    }

    /// Шов headless-прогона: прямоугольник виджета по имени БЕЗ имени листа — сначала открытый
    /// оверлей меню ([`Self::options`], он НАД всем — [`Self::interface_overlay`]), затем HUD
    /// (его лист лежит в [`Hud::screen`]), затем открытый поверх экран. Именно этот порядок
    /// отвечает на «клик по кнопке с таким именем»: оверлей снизу вверх — меню, HUD, экран.
    ///
    /// Оверлей опрошен ПЕРВЫМ — окно режима 2 (как и режим 1) рисуется поверх HUD и
    /// любого экрана, и `click ui cancel` сценария обязан попадать в его `cancel`, а не в чей-то
    /// виджет под ним.
    ///
    /// `None` — ни оверлей, ни HUD, ни открытый экран такого виджета не знают.
    #[doc(hidden)]
    pub fn debug_interface_widget_rect(
        &mut self,
        widget: &str,
        width: i32,
        height: i32,
    ) -> Option<[i32; 4]> {
        if let Some(view) = self.options.as_mut() {
            if let Some(rect) = view.visible_button_rect(widget, width, height) {
                return Some(rect);
            }
        }
        if let Some(hud) = self.hud.as_mut() {
            hud.layout(width, height);
            let (origin_x, origin_y) = hud.screen.origin();
            if let Some((left, top, right, bottom)) =
                hud.screen.widget(widget).map(|found| found.region.bounds())
            {
                return Some([
                    left + origin_x,
                    top + origin_y,
                    right + origin_x,
                    bottom + origin_y,
                ]);
            }
        }
        let current = self.screens.current_name()?;
        self.debug_screen_widget_rect(current, widget, width, height)
    }

    /// Шов headless-прогона: прямоугольник `index`-го значка врага этого кадра (тот же
    /// [`Self::icon_frame`], что рисует отрисовка). Индекс — позиция в списке отрисовки,
    /// `[x, y, x + ICON_SIZE, y + ICON_SIZE]` в физических пикселях кадра.
    #[doc(hidden)]
    pub fn debug_enemy_icon_rect(&self, index: usize, width: i32, height: i32) -> Option<[i32; 4]> {
        let frame = self.icon_frame(width, height);
        let icon = frame.all().nth(index)?;
        let size = crate::level::enemy_icons::ICON_SIZE;
        Some([icon.x, icon.y, icon.x + size.width, icon.y + size.height])
    }

    /// Блок F test/capture seam: поставить курсор в центр предмета раскладки инвентаря и
    /// сделать вид, что он висит там дольше [`crate::logic::slot_view::HIGHLIGHT_HOVER_SECONDS`].
    ///
    /// Существует ровно потому, что подсветка — ВРЕМЕННОЕ состояние: снимок делается одним
    /// кадром, а созревание наведения занимает две секунды игрового времени. Курсор ставится
    /// настоящий (`Self::cursor_screen`), поэтому `Self::icon_variants` его находит своим обычным
    /// хит-тестом — подделан только момент начала наведения.
    ///
    /// `Some((группа, номер))` — что теперь под курсором; `None` — раскладки нет или такого
    /// предмета в ней нет.
    pub fn debug_hover_slot_item(&mut self, group: usize, item: usize) -> Option<(usize, usize)> {
        // Таблицу слотов грузит `Self::interface_overlay`, то есть отрисовка; снимок может
        // навестись раньше первого кадра, и тогда раскладки просто нет.
        self.ensure_inventory_slot_table();
        let layout = self.inventory_layout()?;
        let slot_item = layout.groups.get(group)?.items.get(item)?;
        let [left, top, right, bottom] = slot_item.rect;
        self.cursor_screen = Some(((left + right) as f32 / 2.0, (top + bottom) as f32 / 2.0));
        let started = self.clock_seconds - crate::logic::slot_view::HIGHLIGHT_HOVER_SECONDS - 1.0;
        self.icon_interest.update(started, Some((group, item)));
        Some((group, item))
    }

    /// Блок F test/capture seam: какой растр выбран каждому предмету инвентаря ПРЯМО СЕЙЧАС —
    /// тот же `Self::icon_variants`, что зовёт отрисовка, чтобы снимок сопровождался числами, а
    /// не только картинкой.
    pub fn debug_icon_variants(&mut self) -> Vec<Vec<crate::logic::slot_view::IconVariant>> {
        self.ensure_inventory_slot_table();
        let Some(layout) = self.inventory_layout() else {
            return Vec::new();
        };
        self.icon_variants(&layout)
    }

    /// Блок C / E2 test/capture seam: левый клик по ТЕЛУ, без камеры и луча пикинга —
    /// [`Self::start_use_approach`]'s own public seam, тот же приём, что у
    /// [`Self::hack_body`]/[`Self::debug_start_move`].
    ///
    /// `true`, когда клик съеден торговой веткой (подход пошёл, экран открылся сразу, или гейт 3
    /// отказал вслух).
    pub fn debug_use_body(&mut self, target: usize) -> bool {
        self.start_use_approach(target)
    }

    /// Блок C test seam: с кем сейчас торгуют — [`Self::trade_partner`]'s own answer.
    #[must_use]
    pub fn debug_trade_partner(&self) -> Option<usize> {
        self.trade_partner()
    }

    /// Блок C test seam: кого показывает `RadiusHeroScroller` —
    /// [`Self::trade_heroes_in_radius`]'s own answer.
    #[must_use]
    pub fn debug_trade_heroes(&self) -> Vec<usize> {
        self.trade_heroes_in_radius()
    }

    /// Блок C test seam: нажать `next_hero`/`prev_hero` экрана торговли —
    /// [`Self::scroll_trade_hero`]'s own public seam.
    pub fn debug_scroll_trade_hero(&mut self, forward: bool) {
        self.scroll_trade_hero(forward);
    }

    /// M8 block 8 test/capture seam: hacks `target` exactly the way a left click in hack mode
    /// does, without a camera or a picking ray.
    pub fn debug_hack(&mut self, target: usize) -> bool {
        self.hack_body(Some(target))
    }

    /// W5c test seam: содержимое списка `HackVehicleMgr` ([`Self::hack_vehicle_roster`]) —
    /// порядок взлома. Безголовые проверки панели `VehicleMonitor` читают его, а не
    /// пересебирают кадровый предикат (который с W5c списком больше не является).
    pub fn debug_hack_vehicle_roster(&self) -> &[usize] {
        &self.hack_vehicle_roster
    }

    /// W5c test seam: строки панелей `VehicleMonitor` этого кадра — ровно то, что
    /// [`Self::hud_state`] отдаёт HUD (членство — списком, значения — живые).
    pub fn debug_hud_vehicle_rows(&self) -> Vec<crate::level::hud::VehicleRow> {
        self.hud_state().vehicles
    }

    /// Шов headless-прогона: поставить `actor` ВПЛОТНУЮ к `target` — то же, что делает
    /// тестовый помощник `stand_next_to`: гекс волны подхода ([`Self::blocker_toward`]), из
    /// которого подход стоил бы `cost == 1`. Нужен сценарию взлома: `teleport_near` правит
    /// только позицию (зрение), а гейт близости взлома читает ГЕКСЫ, и ходьба человека в
    /// headless не продвигается (ограничение прогонщика, см. README харнесса).
    #[doc(hidden)]
    pub fn debug_stand_beside(&mut self, actor: usize, target: usize) -> bool {
        if self.try_body(actor).is_none() || self.try_body(target).is_none() {
            return false;
        }
        let actor_hex = self.body(actor).hex;
        let Some(step) = self
            .blocker_toward(actor_hex, target)
            .map(|entry| entry.from)
        else {
            return false;
        };
        self.body_mut(actor).hex = step;
        true
    }

    /// Кто к кому идёт, чтобы взломать, — оба номера [`Self::pending_hack`].
    #[must_use]
    pub fn debug_pending_hack(&self) -> Option<(usize, usize)> {
        self.pending_hack
            .map(|pending| (pending.actor, pending.target))
    }

    /// Test seam: кто к какой технике идёт садиться — оба номера
    /// [`Self::pending_shipment`], по образцу [`Self::debug_pending_hack`]. `None`, пока подход
    /// не идёт.
    #[must_use]
    pub fn debug_pending_shipment(&self) -> Option<(usize, usize)> {
        self.pending_shipment
            .map(|pending| (pending.passenger, pending.carrier))
    }

    /// **(в): шесть инвариантов целостности состояния** — список нарушений человеческим
    /// языком; пустой список = всё согласовано. Единственный читатель — DSL харнесса
    /// (`expect consistent` / `wait until consistent`) и проверки T3; мир шов не меняет.
    ///
    /// Это не перенос какого-то узла оригинала, а СТОРОЖ РЕГРЕССА над уже доказанными правилами:
    /// каждое из шести утверждений опирается на перенесённое устройство, и каждое краснеет, если
    /// правка его рассогласует. Адреса оригинала здесь нарочно НЕ цитируются: шов — инструмент
    /// прогона, а не перенос узла, и цитата заводила бы в карту порта ложные записи без
    /// вызывающих. Полные обоснования — в спеке задачи
    /// (`docs/superpowers/specs/2026-09-04-kdr72-hacked-drone-subteam-and-hostility.md`).
    ///
    /// 1. **Панель отряда = живые люди стороны игрока.** Слоты панели — [`Self::squad`], счёт
    /// мест считает ЛЮДЕЙ ([`Self::player_squad_people`]); взломанная техника живёт в ВЕРХНЕЙ
    /// панели значков ([`crate::level::enemy_icons`]), в строках отряда ей не место.
    /// 2. **Слово стороны ↔ строка команды.** У порта их два (запись в `KNOWN_DIVERGENCES`),
    /// поэтому для тел НА КАРТЕ они обязаны означать одно; исключения названы самими писателями:
    /// торговец рождается словом `8` при пустой строке ([`crate::logic::spawn_runtime::
    /// team_byte_for`]), уволенный остаётся со словом `8` при пустой строке
    /// ([`Self::squad_remove`]), а у сидящего в носителе слово правит посадка, не строка (R5b).
    /// 3. **Трупы вне панелей и подписей.** Мёртвое/ушедшее тело не стоит ни в значках врагов,
    /// ни в значках техники ([`Self::icon_frame`]), ни в подписях над головами
    /// ([`Self::banner_overlays_inner`], гейт `Tab` подан швом — состояние не зависит от клавиши).
    /// 4. **subteam согласован с ai.txt.** Единственный писатель имени — расстановка
    /// ([`PopulationPlacement::subteam`], `none` ⇒ пусто), единственный стирающий — дверь смены
    /// стороны ([`Self::recruit_into_player_squad`], там же адрес). ⇒ сторона `4` — всегда
    /// пусто (все шипнутые тела игрока стоят с `none` [ДАН], а вербовка/взлом стирают);
    /// сторона `2` — ровно значение ai.txt; сторона `8` — значение ai.txt или пусто (уволенные).
    /// 5. **Значок ⇒ враждебна.** Критерий списка врагов ≙ [`Self::is_hostile_to_player`] —
    /// каждое тело значков обязано его проходить.
    /// 6. **Носитель ↔ пассажиры.** Поле «носитель» ([`Body::carrier`]) и бит места `0x20000`
    /// ([`registry::PLACE_IN_CARRIER`]) парные; носитель существует, жив и техника.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_consistency_violations(&self) -> Vec<String> {
        let mut violations: Vec<String> = Vec::new();
        let (width, height) = (1280_i32, 720_i32);

        // -- 1. панель отряда ---------------------------------------------------------------
        let mut panel: HashSet<usize> = HashSet::new();
        for member in &self.squad.members {
            let Some(number) = member.body else {
                continue;
            };
            let Some(entry) = self.entities.entry(number) else {
                continue;
            };
            if entry.payload().placement().is_gone() {
                continue; // погибший боец остаётся в панели серым портретом -- это законно
            }
            panel.insert(number);
            let placement = entry.payload().placement();
            if entry.word().team() != registry::TEAM_PLAYER_SQUAD {
                violations.push(format!(
                    "панель отряда: «{}» (#{number}) жив, но слово его записи не сторона игрока",
                    placement.sys_name
                ));
            }
            if entry.word().kind() != registry::KIND_PEOPLE {
                violations.push(format!(
                    "панель отряда: в строках отряда «{}» (#{number}) не человек -- техника \
                     живёт в верхней панели значков",
                    placement.sys_name
                ));
            }
        }
        for (number, placement) in self.player_squad_people() {
            if placement.is_gone() || panel.contains(&number) {
                continue;
            }
            violations.push(format!(
                "панель отряда: живой человек стороны игрока «{}» (#{number}) в панели не числится",
                placement.sys_name
            ));
        }

        // -- 2. слово стороны ↔ строка команды -----------------------------------------------
        for (number, entry) in
            self.entities
                .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
        {
            let placement = entry.payload().placement();
            let inside_carrier = entry.word().raw() & registry::PLACE_IN_CARRIER != 0;
            if inside_carrier {
                continue; // посадка правит словом, строку не трогает -- R5b, разрыв назван
            }
            let by_string = turn::side_of_team(&placement.team);
            let by_word = turn::Side::from_code(i32::from(entry.word().team()));
            let agrees = match by_string {
                Some(side) => by_word == Some(side),
                // пустая/`none` строка законна у новорождённого (слово 1) и у уволенного/торговца
                // (слово 8 -- оба писателя разобраны у [`crate::logic::spawn_runtime::
                // team_byte_for`] и [`Self::squad_remove`])
                None => matches!(by_word, None | Some(turn::Side::Civilian)),
            };
            if !agrees {
                violations.push(format!(
                    "сторона: у «{}» (#{number}) строка команды {:?}, а слово записи -- {:?}",
                    placement.sys_name,
                    placement.team,
                    entry.word().team(),
                ));
            }
        }

        // -- 3. трупы вне панелей и подписей ---------------------------------------------------
        let gone: HashSet<usize> = self
            .bodies()
            .filter(|(_, placement)| placement.is_gone())
            .map(|(number, _)| number)
            .collect();
        let frame = self.icon_frame(width, height);
        for icon in frame.enemies.iter().chain(frame.vehicles.iter()) {
            if gone.contains(&icon.body) {
                violations.push(format!(
                    "панели: тело #{}, сошедшее с карты, стоит в списке значков",
                    icon.body
                ));
            }
        }
        for (number, name, ..) in self.banner_overlays_inner(width, height, true) {
            if gone.contains(&number) {
                violations.push(format!(
                    "подписи: над сошедшим с карты телом #{number} («{name}») висит подпись"
                ));
            }
        }

        // -- 4. subteam ↔ ai.txt ----------------------------------------------------------------
        let mut diagnostics = BTreeSet::new();
        let table = read_table_bytes(&self.assets, AI_TABLE_LOGICAL_PATH, &mut diagnostics)
            .and_then(|bytes| ai_table::AiTable::parse(&bytes).ok());
        if let Some(table) = table.as_ref() {
            for (number, entry) in
                self.entities
                    .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
            {
                let placement = entry.payload().placement();
                let from_ai = table
                    .get(&placement.label)
                    .map(|row| row.subteam.as_str())
                    .filter(|subteam| *subteam != "none")
                    .map_or(String::new(), str::to_owned);
                let agrees = match entry.word().team() {
                    registry::TEAM_PLAYER_SQUAD => placement.subteam.is_empty(),
                    registry::TEAM_ENEMY => placement.subteam == from_ai,
                    registry::TEAM_CIVILIAN => {
                        placement.subteam == from_ai || placement.subteam.is_empty()
                    }
                    _ => true, // слово 1 -- тело ещё не распределено по сторонам
                };
                if !agrees {
                    violations.push(format!(
                        "подкоманда: у «{}» (#{number}, label {:?}, сторона {:?}) subteam {:?}, \
                         а ai.txt и дверь смены стороны дают {:?}",
                        placement.sys_name,
                        placement.label,
                        entry.word().team(),
                        placement.subteam,
                        from_ai,
                    ));
                }
            }
        }

        // -- 5. значок ⇒ враждебна ----------------------------------------------------------------
        for icon in &frame.enemies {
            if !self.is_hostile_to_player(icon.body) {
                violations.push(format!(
                    "значки: над телом #{} значок врага, хотя is_hostile_to_player отрицает",
                    icon.body
                ));
            }
        }

        // -- 6. носитель ↔ пассажиры ----------------------------------------------------------------
        for (number, entry) in
            self.entities
                .walk(registry::ANY_KIND, registry::ANY_TEAM, registry::ANY_PLACE)
        {
            let carrier = entry.payload().carrier();
            let inside_carrier = entry.word().raw() & registry::PLACE_IN_CARRIER != 0;
            match (carrier, inside_carrier) {
                (None, false) | (Some(_), true) => {}
                (None, true) => violations.push(format!(
                    "носитель: тело #{number} с битом места 0x20000, но поле «носитель» пусто"
                )),
                (Some(_), false) => violations.push(format!(
                    "носитель: у тела #{number} поле «носитель» заполнено, а бит места 0x20000 снят"
                )),
            }
            if let Some(carrier) = carrier {
                let carrier_ok = self.entities.entry(carrier).is_some_and(|entry| {
                    let placement = entry.payload().placement();
                    placement.is_vehicle && !placement.is_gone()
                });
                if !carrier_ok {
                    violations.push(format!(
                        "носитель: тело #{number} сидит в #{carrier}, которое не живая техника"
                    ));
                }
            }
        }

        violations
    }
}
