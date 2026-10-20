//! Отладочные доступы: интерфейс и ввод.

use crate::level::scene::*;

impl GameScene {
    /// Шов теста/капчуры: «забрать» с полки трупа предмет, чьё описание содержит `what` — тот же хвост [`Self::take_corpse_shelf_item`], каким идёт настоящий клик по слоту; двойник [`Self::debug_take_from_box`] для харнесса (`sandbox take_shelf <имя> <подстрока>`). Полка трупа читается у тела `index` (признак «открыта» — [`InventoryUi::corpse_shelf`]). Без ОТКРЫТОЙ полки или при запертом вводе шов отказывает: иначе он брал бы с пола напрямую, воспроизводя убранный клик-подбор.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_take_from_corpse_shelf(&mut self, index: usize, what: &str) -> bool {
        if self.player_input_locked() {
            eprintln!(
                "kdrport level {}: input locked -- take_from_corpse_shelf refused",
                self.level.name
            );
            return false;
        }
        if self.inventory.corpse_shelf.is_none() {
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

    /// Шов: `Self::open_screen` без клика и клавиши — тот же путь `Screens::show` (`sub_4816D0`), так что капчура доказывает настоящий. У `TradeScreen` есть аргумент — торговец (`Self::trade_partner`), и снимок без него показал бы пустые полки; поэтому здесь и ТОЛЬКО здесь партнёром становится торговец с НАИМЕНЬШИМ номером, если игрок ни к кому не подошёл — отладочный шов, не игровая логика (настоящий путь — клик по торговцу, `Self::start_use_approach_at_cursor`). Товар лежит внутри записи, обход идёт по возрастанию НОМЕРА, а не по месту в списке расстановки: «первый посаженный» — снятая правда.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_open_screen(&mut self, state: crate::logic::screens::GameScreenState) {
        if state == crate::logic::screens::GameScreenState::Trade && self.trade.with.is_none() {
            if let Some(first) = self.first_trader_with_stock() {
                eprintln!(
                    "kdrport level {}: debug_open_screen(Trade) with no approached trader -- \
                     standing in the level's FIRST seated trader #{first} (capture seam only)",
                    self.level.name
                );
                self.open_trade_with(first);
                return;
            }
        }
        self.open_screen(state);
    }

    /// Шов: какой образец озвучки реплики УДЕРЖИВАЕТ окно — поле `DialogScreen+0x64` оригинала ([`crate::logic::sound::SoundBridge::speech_held`]); `None` — голос оборван и освобождён.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_speech_held(&self) -> Option<&str> {
        self.audio.sound.speech_held()
    }

    /// Шов: заставить следующий кадр ПЕРЕСОБРАТЬ УРОВЕНЬ с населением, построенным заново по слепку, — то, что делают скриптовый спавн (`Self::spawn_by_sys_id`) и снятие тела (`Self::undraw_bodies`) через [`World::invalidate_gpu`] (у них слепок тел меняется, здесь — нет, поэтому население просится явно: [`World::invalidate_gpu_population`]). Пересборка — единственный момент, когда инстансы рендера строятся из слепка загрузки, там и расходились фигура и кольцо; целый скрипт со спавном ради одного присваивания дороже, а путь после строки настоящий.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_rebuild_level_next_frame(&mut self) {
        self.world.invalidate_gpu_population();
    }

    /// Шов замера: сколько раз уровень собирался на видеокарте целиком ([`World::gpu_full_builds`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_gpu_full_builds(&self) -> u64 {
        self.world.gpu_full_builds
    }

    /// Шов: номер РИСУЕМОГО тела для размещения `index` — перевод ([`Self::drawn_body`]), который забывали уже трижды; `None` — тело не рисуется.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_drawn_body_index(&self, index: usize) -> Option<usize> {
        self.drawn_body(index)
    }

    /// Шов: какое РИСУЕМОЕ тело рендер не рисует, потому что из его глаз смотрят — то, что положил [`crate::level::gpu::GpuLevel::set_hidden_character`] (там разбор оригинала). `None`, если уровень не собран или режим выключен.
    #[must_use]
    pub fn debug_hidden_character(&self) -> Option<usize> {
        self.world.gpu.as_ref()?.hidden_character()
    }

    /// Шов: где НАРИСОВАННОЕ тело `index` стоит сейчас — против [`Self::debug_body_world_position`] («где тело по логике»). Разъезжалась именно эта пара: кольцо рисуется по логическому месту, фигура по инстансу рендера, а пересборка возвращала инстансы в места загрузки (`Self::all_body_transforms`). `None`, если уровень не собран (не было кадра) или тело не рисуется.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_drawn_body_position(&self, index: usize) -> Option<[f32; 3]> {
        let drawn = self.drawn_body(index)?;
        Some(
            self.world
                .gpu
                .as_ref()?
                .character_position(drawn)?
                .to_array(),
        )
    }

    /// То же место по номеру УЖЕ РИСУЕМОГО тела, без перевода: у ТРУПА записи в реестре нет, [`Self::drawn_body`] по его прежнему номеру отвечает `None`, а фигура на карте есть.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_gpu_body_position(&self, drawn: usize) -> Option<[f32; 3]> {
        Some(
            self.world
                .gpu
                .as_ref()?
                .character_position(drawn)?
                .to_array(),
        )
    }

    /// То же движение по номеру УЖЕ РИСУЕМОГО тела — пара к [`Self::debug_gpu_body_position`], по той же причине (у трупа записи нет, фигура есть).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_gpu_action(&self, drawn: usize) -> Option<(Action, f32)> {
        self.world.gpu.as_ref()?.character_action(drawn)
    }

    /// Какая пара (строка, клип внутри строки) играет на УЖЕ РИСУЕМОМ теле — `+0x160` оригинала, снятый с рендера; пара к [`Self::debug_gpu_action`]: «труп переигрывает ВЫБРАННЫЙ клип смерти через пересборки» проверяется по фигуре.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_gpu_clip(&self, drawn: usize) -> Option<(Action, usize)> {
        self.world.gpu.as_ref()?.character_clip(drawn)
    }

    /// Из какой строки матрицы клипов НАРИСОВАННОЕ тело `index` играет сейчас — пара к [`Self::debug_drawn_body_position`]: «дошло ли до рендера то, что знает логика». Разъезжалась эта пара: [`PopulationPlacement::stance`](crate::logic::placement::PopulationPlacement::stance) оставался приседным (HUD рисовал «сидит», клетка стоила как в приседе), а инстанс после пересборки играл СТОЯЧУЮ строку из слепка загрузки. `None`, если уровень не собран или тело не рисуется.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_drawn_stance_pools(&self, index: usize) -> Option<StancePools> {
        let drawn = self.drawn_body(index)?;
        self.world.gpu.as_ref()?.character_stance_pools(drawn)
    }

    /// Какое движение НАРИСОВАННОЕ тело `index` играет сейчас и с какого показания часов — пара к [`Self::debug_body_playing`] («что знает запись»): запись знала про выстрел, а пересобранный инстанс играл стоячий клип из слепка загрузки. `None`, если уровень не собран или тело не рисуется.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_drawn_action(&self, index: usize) -> Option<(Action, f32)> {
        let drawn = self.drawn_body(index)?;
        self.world.gpu.as_ref()?.character_action(drawn)
    }

    /// Шов: клик мышью по интерфейсу в точке устройства. Мимо проходит одно звено настоящего пути — чтение `InputState::cursor_screen` и `InputState::frame_size`, которые пишет только [`Self::render`]; остальное настоящее: экраны расставляются ТЕМ ЖЕ `Self::layout_in_game_screens`, дальше обычный `Self::screen_click`. `true` — клик съеден интерфейсом.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_screen_click(&mut self, x: i32, y: i32, width: i32, height: i32) -> bool {
        self.layout_in_game_screens(width, height);
        // Шов подаёт ОДИНАРНЫЙ клик: двойные пары считает [`InputState::double_click`] на живом вводе (`CMouse` оригинала), а шов — клик без мыши.
        self.screen_click(x, y, width, height, false)
    }

    /// Шов: ОТПУСКАНИЕ левой кнопки в той же точке — вторая половина настоящего нажатия кнопки экрана (`Self::screen_release`, `{ДИЗ}` `sub_4BD3E0`: действие выполняет отпускание, не нажатие).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_screen_release(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.layout_in_game_screens(width, height);
        self.screen_release(x, y);
    }

    /// Шов: какую из трёх картинок кнопка открытого экрана рисует СЕЙЧАС (`Button+0x40` оригинала) — чтобы тест видел анимацию нажатия (на кнопке `Ok` её не было видно).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_screen_button_state(
        &self,
        screen: &str,
        widget: &str,
    ) -> Option<crate::logic::interface::ButtonState> {
        match self
            .ui
            .in_game_screens
            .get(screen)?
            .widget(widget)
            .map(|widget| &widget.body)
        {
            Some(crate::logic::interface::Body::Button(button)) => Some(button.state),
            _ => None,
        }
    }

    /// Шов: кадровая подпитка открытых экранов (тексты виджетов), которую обычно делает отрисовка; без неё безголовый тест видит ключи вместо текстов.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_sync_screens(&mut self) {
        self.sync_in_game_screens();
    }

    /// Шов: имена блоков `interface.seng`, сыгранных виджетами игровых экранов (кнопки: наведение/нажатие/отпускание; статики: нажатие), в порядке запуска, последние 32. Журнал ведётся и без звуковой системы.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_widget_sound_log(&self) -> Vec<String> {
        self.ui.widget_sounds.played_log().to_vec()
    }

    /// Шов: на сколько пикселей сдвинут текст окна реплики (`TextBox+156`: `0` — с начала, дальше `< 0`). `None` — окна нет.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_dialog_scroll_offset(&self) -> Option<i32> {
        match &self
            .ui
            .in_game_screens
            .get("DialogScreen")?
            .widget("content")?
            .body
        {
            crate::logic::interface::Body::TextBox(text_box) => Some(text_box.scroll_offset),
            _ => None,
        }
    }

    /// Шов: страница журнала (0 database, 1 journal, 2 navigation, 3 новости) — какой лист сейчас активен.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_journal_page(&self) -> usize {
        self.ui.screen_page
    }

    /// Шов: поставить страницу журнала без клика (вкладки не перекрашиваются) — чтобы тест начал с известного листа.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_journal_page(&mut self, page: usize) {
        self.ui.screen_page = page;
    }

    /// Шов: состояние статика `journal` HUD (0 — не рисуется, 2 — мигающий значок `sign.bik`); `None` без HUD.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_hud_journal_state(&self) -> Option<usize> {
        match &self.ui.hud.as_ref()?.screen.widget("journal")?.body {
            crate::logic::interface::Body::Static(art) => Some(art.state),
            _ => None,
        }
    }

    /// Шов: какое состояние статики открытого экрана нарисовано СЕЙЧАС — зеркало [`Self::debug_screen_button_state`] для [`crate::logic::screens::set_static_state`] (та же функция, что у кнопок). Вкладки журнала и индикаторы `*_update` — статики, их поведение видно только через выбранную картинку.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_screen_static_state(&self, screen: &str, widget: &str) -> Option<usize> {
        match self
            .ui
            .in_game_screens
            .get(screen)?
            .widget(widget)
            .map(|widget| &widget.body)
        {
            Some(crate::logic::interface::Body::Static(art)) => Some(art.state),
            _ => None,
        }
    }

    /// Шов: устройство-точка центра маркера флага `index` — тот же пересчёт, что в `Self::navigation_flag_under` (картинка карты центрирована в `level_map`): тест кликает по НАРИСОВАННОМУ маркеру.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_navigation_flag_point(&self, index: usize) -> Option<(i32, i32)> {
        let sheet = self.ui.in_game_screens.get("NavigationSheet")?;
        let (sheet_x, sheet_y) = sheet.origin();
        let (journal_x, journal_y) = self.ui.in_game_screens.get("JournalScreen")?.origin();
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
            .navigation
            .map
            .as_ref()
            .and_then(|map| self.ui.resources.picture(map))
        {
            map_left += (rect[2] - rect[0] - map.width as i32) / 2;
            map_top += (rect[3] - rect[1] - map.height as i32) / 2;
        }
        let flag = self.navigation.flags.get(index)?;
        Some((map_left + flag.x, map_top + flag.y))
    }

    /// Шов: поднят ли модальный `FlagDescScreen` — текст его `content`, пока окно открыто.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_flag_desc_content(&self) -> Option<String> {
        let window = self.navigation.flag_desc.as_ref()?;
        match window.screen.widget("content").map(|widget| &widget.body) {
            Some(crate::logic::interface::Body::TextBox(box_)) => Some(box_.style.text.clone()),
            _ => None,
        }
    }

    /// Шов: дневник кампании — записи с флагами, чтобы отличить пользовательскую запись (flag = 0) от сценарной (flag = 1).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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

    /// Шов: текст текстового виджета открытого экрана — зеркало [`set_widget_text`], тем же перебором тел; чтобы прочесть `theme_number` журнала и `name` карты без отдельного шва на каждое поле.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_screen_widget_text(&self, screen: &str, widget: &str) -> Option<String> {
        match self
            .ui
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

    /// Шов: АБСОЛЮТНЫЙ прямоугольник виджета открытого экрана при окне `width × height` — место, куда его рисует кадр. Регион хранится относительно начала листа, поэтому прибавляется угол листа — то же делают [`crate::logic::interface::Screen::hit_test`] и [`crate::level::ui::UiBuilder::screen_at`] со своей стороны.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_screen_widget_rect(
        &mut self,
        screen: &str,
        widget: &str,
        width: i32,
        height: i32,
    ) -> Option<[i32; 4]> {
        self.layout_in_game_screens(width, height);
        let sheet = self.ui.in_game_screens.get(screen)?;
        let (origin_x, origin_y) = sheet.origin();
        let (left, top, right, bottom) = sheet.widget(widget)?.region.bounds();
        Some([
            left + origin_x,
            top + origin_y,
            right + origin_x,
            bottom + origin_y,
        ])
    }

    /// Шов headless-прогона: прямоугольник виджета по имени БЕЗ имени листа — сначала открытый оверлей меню ([`ShellState::options`], он НАД всем, [`Self::interface_overlay`]), затем HUD (его лист в [`Hud::screen`]), затем открытый поверх экран: порядок отвечает на «клик по кнопке с таким именем» (оверлей снизу вверх — меню, HUD, экран). Оверлей опрошен ПЕРВЫМ: окно режима 2 рисуется поверх HUD и любого экрана, и `click ui cancel` сценария должен попасть в его `cancel`, а не в чей-то виджет под ним. `None` — виджета не знает никто.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_interface_widget_rect(
        &mut self,
        widget: &str,
        width: i32,
        height: i32,
    ) -> Option<[i32; 4]> {
        // Окно «Помощника» — над всем и ест весь ввод: его виджеты первыми.
        if self.helper_ui.window.is_some() {
            return self.helper_widget_rect(widget, width, height);
        }
        if let Some(view) = self.shell.options.as_mut() {
            if let Some(rect) = view.visible_button_rect(widget, width, height) {
                return Some(rect);
            }
        }
        if let Some(hud) = self.ui.hud.as_mut() {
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
        let current = self.ui.screens.current_name()?;
        self.debug_screen_widget_rect(current, widget, width, height)
    }

    /// Шов headless-прогона: прямоугольник `index`-го значка врага этого кадра (тот же [`Self::icon_frame`], что рисует отрисовка); индекс — позиция в списке отрисовки, `[x, y, x + ICON_SIZE, y + ICON_SIZE]` в физических пикселях.
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_enemy_icon_rect(&self, index: usize, width: i32, height: i32) -> Option<[i32; 4]> {
        let frame = self.icon_frame(width, height);
        let icon = frame.all().nth(index)?;
        let size = crate::level::enemy_icons::ICON_SIZE;
        Some([icon.x, icon.y, icon.x + size.width, icon.y + size.height])
    }

    /// Шов: курсор в центр предмета раскладки инвентаря, будто он висит там дольше [`crate::logic::slot_view::HIGHLIGHT_HOVER_SECONDS`]. Подсветка — ВРЕМЕННОЕ состояние: снимок делается одним кадром, а созревание наведения занимает две секунды игрового времени. Курсор настоящий (`Self::cursor_screen`), `Self::icon_variants` находит его обычным хит-тестом — подделан только момент начала наведения. `Some((группа, номер))` — что теперь под курсором; `None` — раскладки или предмета нет.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_hover_slot_item(&mut self, group: usize, item: usize) -> Option<(usize, usize)> {
        // Таблицу слотов грузит `Self::interface_overlay` (отрисовка): снимок может навестись раньше первого кадра, тогда раскладки просто нет.
        self.ensure_inventory_slot_table();
        let layout = self.inventory_layout()?;
        let slot_item = layout.groups.get(group)?.items.get(item)?;
        let [left, top, right, bottom] = slot_item.rect;
        self.input.cursor_screen = Some(((left + right) as f32 / 2.0, (top + bottom) as f32 / 2.0));
        let started =
            self.world.clock_seconds - crate::logic::slot_view::HIGHLIGHT_HOVER_SECONDS - 1.0;
        self.inventory
            .icon_interest
            .update(started, Some((group, item)));
        Some((group, item))
    }

    /// Блок F test/capture seam: какой растр выбран каждому предмету инвентаря ПРЯМО СЕЙЧАС —
    /// тот же `Self::icon_variants`, что зовёт отрисовка, чтобы снимок сопровождался числами, а
    /// не только картинкой.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_icon_variants(&mut self) -> Vec<Vec<crate::logic::slot_view::IconVariant>> {
        self.ensure_inventory_slot_table();
        let Some(layout) = self.inventory_layout() else {
            return Vec::new();
        };
        self.icon_variants(&layout)
    }

    /// Шов теста/съёмки: левый клик по ТЕЛУ без камеры и луча пикинга
    /// (`Self::start_use_approach`, как `Self::hack_body`/[`Self::debug_start_move`]). `true` —
    /// клик съеден торговой веткой (подход пошёл, экран открылся или гейт 3 отказал вслух).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_use_body(&mut self, target: usize) -> bool {
        self.start_use_approach(target)
    }

    /// Шов сценария: первая фраза 1.8 имени уже сказана ([`crate::logic::first_phrase`]), как в
    /// сейве, где она прозвучала.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_mark_first_phrase_said(&mut self, sys_name: &str) {
        crate::logic::campaign::with(|campaign| campaign.first_phrase_mut().mark_said(sys_name));
    }

    /// Блок C test seam: с кем сейчас торгуют — `Self::trade_partner`'s own answer.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_trade_partner(&self) -> Option<usize> {
        self.trade_partner()
    }

    /// Блок C test seam: кого показывает `RadiusHeroScroller` —
    /// `Self::trade_heroes_in_radius`'s own answer.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_trade_heroes(&self) -> Vec<usize> {
        self.trade_heroes_in_radius()
    }

    /// Шов теста: нажать `next_hero`/`prev_hero` экрана торговли — публичный шов `Self::scroll_trade_hero`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_scroll_trade_hero(&mut self, forward: bool) {
        self.scroll_trade_hero(forward);
    }

    /// Шов теста/захвата: взломать `target` ровно так, как это делает левый клик в режиме взлома, без камеры и луча выбора.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_hack(&mut self, target: usize) -> bool {
        self.hack_body(Some(target))
    }

    /// W5c test seam: содержимое списка `HackVehicleMgr` (`Sighting::hack_vehicle_roster`) —
    /// порядок взлома. Безголовые проверки панели `VehicleMonitor` читают его, а не
    /// пересебирают кадровый предикат (который с W5c списком больше не является).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_hack_vehicle_roster(&self) -> &[usize] {
        &self.sighting.hack_vehicle_roster
    }

    /// W5c test seam: строки панелей `VehicleMonitor` этого кадра — ровно то, что
    /// `Self::hud_state` отдаёт HUD (членство — списком, значения — живые).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_hud_vehicle_rows(&self) -> Vec<crate::level::hud::VehicleRow> {
        self.hud_state().vehicles
    }

    /// Шов headless-прогона: поставить `actor` ВПЛОТНУЮ к `target` — то же, что делает
    /// тестовый помощник `stand_next_to`: гекс волны подхода ([`Self::blocker_toward`]), из
    /// которого подход стоил бы `cost == 1`. Нужен сценарию взлома: `teleport_near` правит
    /// только позицию (зрение), а гейт близости взлома читает ГЕКСЫ, и ходьба человека в
    /// headless не продвигается (ограничение прогонщика, см. README харнесса).
    #[doc(hidden)]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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

    /// Кто к кому идёт, чтобы взломать, — оба номера [`PendingApproaches::hack`].
    #[must_use]
    #[cfg(test)]
    pub fn debug_pending_hack(&self) -> Option<(usize, usize)> {
        self.approaches
            .hack
            .map(|pending| (pending.actor, pending.target))
    }

    /// Test seam: кто к какой технике идёт садиться — оба номера
    /// [`PendingApproaches::shipment`], по образцу [`Self::debug_pending_hack`]. `None`, пока подход
    /// не идёт.
    #[must_use]
    #[cfg(test)]
    pub fn debug_pending_shipment(&self) -> Option<(usize, usize)> {
        self.approaches
            .shipment
            .map(|pending| (pending.passenger, pending.carrier))
    }

    /// Шесть инвариантов целостности: список нарушений человеческим языком, пустой — всё
    /// согласовано. Читает только DSL харнесса (`expect consistent`/`wait until consistent`);
    /// СТОРОЖ РЕГРЕССА, не перенос узла (адреса не цитируются — завели бы записи без вызывающих).
    /// 1. Панель отряда = живые люди стороны игрока ([`World::squad`],
    ///    [`Self::player_squad_people`]); взломанная техника — в ВЕРХНЕЙ панели
    ///    ([`crate::level::enemy_icons`]). 2. Слово стороны ↔ строка команды для тел НА КАРТЕ
    ///    совпадают; исключения: торговец (слово `8`, пустая строка,
    ///    [`crate::logic::spawn_runtime::team_byte_for`]), уволенный ([`Self::squad_remove`]),
    ///    сидящий в носителе (правит посадка). 3. Мёртвое/ушедшее тело не стоит в значках
    ///    ([`Self::icon_frame`]) и подписях ([`Self::banner_overlays_inner`]). 4. subteam
    ///    согласован с ai.txt: пишет только расстановка ([`PopulationPlacement::subteam`]), стирает
    ///    только [`Self::recruit_into_player_squad`]; сторона `4` пуста ({ДАН}), `2` — значение
    ///    ai.txt, `8` — оно или пусто. 5. Значок ⇒ враждебна ([`Self::is_hostile_to_player`]). 6.
    ///    [`Body::carrier`] ↔ бит `0x20000` ([`registry::PLACE_IN_CARRIER`]); носитель существует,
    ///    жив и техника.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_consistency_violations(&self) -> Vec<String> {
        let mut violations: Vec<String> = Vec::new();
        let (width, height) = (1280_i32, 720_i32);

        self.check_squad_panel(&mut violations);
        self.check_side_words(&mut violations);
        let frame = self.check_corpses_off_panels(&mut violations, width, height);
        self.check_subteams(&mut violations);
        self.check_enemy_icons(&mut violations, &frame);
        self.check_carriers(&mut violations);

        violations
    }

    /// Инвариант 1: панель отряда = живые люди стороны игрока.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn check_squad_panel(&self, violations: &mut Vec<String>) {
        // 1. Панель отряда.
        let mut panel: HashSet<usize> = HashSet::new();
        for member in &self.world.squad.members {
            let Some(number) = member.body else {
                continue;
            };
            let Some(entry) = self.world.entities.entry(number) else {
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
    }

    /// Инвариант 2: слово стороны ↔ строка команды.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn check_side_words(&self, violations: &mut Vec<String>) {
        // 2. Слово стороны ↔ строка команды.
        for (number, entry) in
            self.world
                .entities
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
                // Пустая/`none` строка законна у новорождённого (слово 1) и у уволенного/торговца (слово 8; оба писателя — [`crate::logic::spawn_runtime::team_byte_for`] и [`Self::squad_remove`]).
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
    }

    /// Инвариант 3: трупы вне панелей и подписей; возвращает кадр значков для проверки 5.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn check_corpses_off_panels(
        &self,
        violations: &mut Vec<String>,
        width: i32,
        height: i32,
    ) -> crate::level::enemy_icons::IconFrame {
        // 3. Трупы вне панелей и подписей.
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
        frame
    }

    /// Инвариант 4: subteam ↔ ai.txt.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn check_subteams(&self, violations: &mut Vec<String>) {
        // 4. subteam ↔ ai.txt.
        let mut diagnostics = BTreeSet::new();
        let table = read_table_bytes(&self.level.assets, AI_TABLE_LOGICAL_PATH, &mut diagnostics)
            .and_then(|bytes| ai_table::AiTable::parse(&bytes).ok());
        if let Some(table) = table.as_ref() {
            for (number, entry) in self.world.entities.walk(
                registry::ANY_KIND,
                registry::ANY_TEAM,
                registry::ANY_PLACE,
            ) {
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
    }

    /// Инвариант 5: значок врага ⇒ тело враждебно игроку.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn check_enemy_icons(
        &self,
        violations: &mut Vec<String>,
        frame: &crate::level::enemy_icons::IconFrame,
    ) {
        // 5. Значок ⇒ враждебна.
        for icon in &frame.enemies {
            if !self.is_hostile_to_player(icon.body) {
                violations.push(format!(
                    "значки: над телом #{} значок врага, хотя is_hostile_to_player отрицает",
                    icon.body
                ));
            }
        }
    }

    /// Инвариант 6: носитель ↔ пассажиры.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn check_carriers(&self, violations: &mut Vec<String>) {
        // 6. Носитель ↔ пассажиры.
        for (number, entry) in
            self.world
                .entities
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
                let carrier_ok = self.world.entities.entry(carrier).is_some_and(|entry| {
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
    }
}
