//! Интерфейс: оверлей интерфейса и баннеры.

use crate::level::scene::*;

impl GameScene {
    /// The whole interface overlay for one frame — the HUD, then the message pane on top.
    ///
    /// Everything is in ABSOLUTE device pixels, because that is the only coordinate system the
    /// original has (`crate::logic::screens`' module doc: zero occurrences of `/ 800.0`,
    /// `/ 600.0`, `/ 640.0` or `/ 480.0` across all 10041 decompiled functions). The HUD is
    /// authored for 640x480 and reaches the real window through the `link` anchor and nothing
    /// else, which is what [`crate::logic::screens::apply_anchors`] applies just below — from
    /// `&mut self`, because the applier is INCREMENTAL and stores the size it last saw.
    ///
    /// Anchoring here rather than in a resize handler is deliberate: the applier's own first
    /// instruction is "if the delta is zero, return", so calling it every frame is free and can
    /// never be missed by a resize path that forgot to fire.
    #[must_use]
    pub(in crate::level::scene) fn interface_overlay(
        &mut self,
        width: u32,
        height: u32,
    ) -> crate::level::ui::UiFrame {
        use crate::level::ui;
        if width == 0 || height == 0 {
            return ui::UiFrame::default();
        }
        let (width_px, height_px) = (width as i32, height as i32);
        let clip = [0, 0, width_px, height_px];
        // Блок B ≙ `sub_570DA0`: менеджер курсора этого КАДРА. Считается здесь, а не на клике
        // ([`Self::cursor_manager`]'s own doc), потому что от него зависит картинка, которую
        // рисуют ниже, а клик -- потребитель уже посчитанного.
        self.refresh_cursor_manager(width_px, height_px);
        let cursor_quad = self.cursor_quad(width_px, height_px);
        // Строки подсказки того же кадра: имя цели под курсором и её цвет
        // ([`Self::cursor_hint_lines`]). Шрифт — общий на весь `Cursors.txt` (`MenuMgr+796`), и
        // догружается так же лениво, как сама картинка: перепись гарнитур на загрузке ходит по
        // листам интерфейса, а `Cursors.txt` листом не является.
        let cursor_font = self.cursor_table.font().to_owned();
        self.ensure_font(&cursor_font);
        let cursor_hints = self.cursor_hint_quads();
        // Подписи над головами (`Tab`): шрифт `tip` тоже не назван ни одним листом интерфейса.
        self.ensure_font(crate::level::banners::FONT);
        let banners = self.banner_overlays(width_px, height_px);
        // Курсорные картинки не названы ни одним виджетом `Scripts/interface/*.txt`, поэтому
        // предзагрузка по `ui::screen_assets` их не видит -- догружаем ровно так же лениво, как
        // иконку ствола в руке (`Self::load_hud_icons`).
        if let Some((logical, _)) = &cursor_quad {
            let logical = logical.clone();
            self.ensure_picture(&logical);
        }
        // The live data, every frame: `sub_571B50` + `sub_571D00` + `sub_466B30` + `sub_4668F0`
        // + `sub_4669B0`, gathered by `Self::hud_state` and applied by `Hud::sync`. Before this the
        // HUD was pictures only -- every button on its authored state 0, every number blank.
        let state = self.hud_state();
        self.load_hud_icons(&state);
        let menu_open = self.options.is_some();
        // B3: the overlay dialogs are centred in the window, the same way `Hud::layout` places
        // the HUD's own panels -- see [`Self::layout_overlays`].
        if let Some(view) = self.options.as_mut() {
            view.layout(width_px, height_px);
        }
        if let Some(question) = self.question.as_mut() {
            question.layout(width_px, height_px);
        }
        if let Some(pending) = self.exit_question.as_mut() {
            pending.question.layout(width_px, height_px);
        }
        if let Some(pending) = self.recruit_question.as_mut() {
            pending.question.layout(width_px, height_px);
        }
        // Вопрос выдачи «отдать предметы?» — ТА ЖЕ модальная форма `sub_550A90`, что
        // у «выйти на уровень?» и вербовки (`sub_629330` показывает её внутри обхода подписчиков,
        // `docs/audit/recon-bring-tract.md` §3), поэтому и раскладка у неё та же. Без этого он
        // кормился вводом ([`Self::pump_bring_question`]) и оставался невидимым.
        if let Some(pending) = self.bring_question.as_mut() {
            pending.question.layout(width_px, height_px);
        }
        // п.30 аудита (§D): вопрос увольнения — та же форма `sub_550A90`, перецентрируется
        // вместе с остальными вопросами.
        if let Some(pending) = self.dismiss_question.as_mut() {
            pending.question.layout(width_px, height_px);
        }
        // Вопрос удаления дневника — ТА ЖЕ форма `sub_550A90`: после ресайза
        // окна перецентрируется вместе с остальными (без этого вставал не по центру).
        if let Some((question, _)) = self.journal_question.as_mut() {
            question.layout(width_px, height_px);
        }
        if let Some(hud) = self.hud.as_mut() {
            hud.layout(width_px, height_px);
            hud.sync(&state);
            // ≙ `sub_466610(gameScreen, 8, 1)`. Re-asserted AFTER `sync` because `sub_56BEC0`'s
            // own deselect path drives toggle 8 down every frame nobody is selected, and it would
            // otherwise put the light out under the open menu.
            hud.set_toggle(crate::level::hud::MENU_BUTTON, menu_open);
        }
        // Блок G: оба ряда иконок -- врагов и взламываемой техники. Считаются ЗДЕСЬ, после
        // `hud.layout`/`hud.sync`, потому что раскладка обоих менеджеров упирается в стопку
        // мониторов (`Hud::free_panel_top`, `Hud::monitor_panel_right`), а она знает свой размер и
        // число живых панелей только после этих двух вызовов. Пустой кадр, когда открыт любой
        // внутриигровой экран: иконки -- дети `GameScreen`, а `sub_466FC0` гасит весь HUD целиком.
        // D3: и во время катсцены тоже пусто -- оба менеджера иконок создаёт `GameScreen::ctor`,
        // то есть они такие же дети `GameScreen`, как и всё, что гасит вход `sub_634BD0`.
        // И под концом игры -- `LooseGameAct` гасит виджет главного экрана целиком
        // (`off_6F20F4`/`off_6F27E4`, `[ПСК 0x6332F0]`), а менеджеры иконок -- его дети.
        let icons = if self.screens.current_name().is_none()
            && !self.scene_mode.is_active()
            && self.game_ended.is_none()
        {
            self.icon_frame(width_px, height_px)
        } else {
            crate::level::enemy_icons::IconFrame::default()
        };
        if !icons.is_empty() {
            // Ни одну из четырёх картинок не называет ни один виджет `Scripts/interface/*.txt`,
            // поэтому перепись по `ui::screen_assets` их не видит -- догружаем так же лениво, как
            // иконку ствола в руке (`Self::load_hud_icons`).
            for picture in crate::level::enemy_icons::pictures() {
                self.ensure_picture(picture);
            }
        }
        // M8/B3-1: built BEFORE `builder` below takes its borrow of `self.ui_resources` -- see
        // `Self::inventory_layout`'s own doc for why the load and the build are split like this.
        // Loaded lazily, only once the screen is actually the one up, which is when the original's
        // own `InventoryFormImp3::ctor` would first touch `dword_7111F0` too.
        //
        // M8/B3-3: run BEFORE `sync_in_game_screens` below, not after — that method reads
        // [`Self::trader_table`]/[`Self::trade_partner_info`] to fill `TradeScreen`'s widgets, and
        // a load that happened later would leave the FIRST frame the screen is up showing blanks
        // it did not need to.
        if self.screens.current_name() == Some("InventoryScreen") {
            self.ensure_inventory_slot_table();
        }
        if self.screens.current_name() == Some("TradeScreen") {
            self.ensure_trade_slot_table();
            self.ensure_trader_table();
        }
        self.sync_in_game_screens();
        self.layout_in_game_screens(width_px, height_px);
        // Состояние кнопок открытого экрана — КАДРОВОЕ, как у оригинала: `sub_4BD3E0`
        // (`0x4BD3E0`) и есть кадровый обработчик виджета под курсором, а не подписка на
        // «вошёл/вышел». Считается ПОСЛЕ раскладки: до неё лист стоит не там, где по нему целится
        // игрок ([`Self::refresh_screen_button_states`]).
        if let Some((x, y)) = self.cursor_screen {
            self.refresh_screen_button_states(x as i32, y as i32);
        }
        self.forms.layout(width_px, height_px);
        // D3: the cutscene's two bars are measured against the DEVICE (`sub_493130`/`sub_493140`
        // inside `sub_4748A0`), so this is where they learn their size -- see
        // [`Self::scene_mode_size`].
        self.scene_mode_size = (width_px, height_px);
        self.scene_mode.layout(width_px, height_px);
        let inventory_layout = self.inventory_layout();
        let trade_layout = self.trade_layout();
        let trade_commodity_icon = self.trade_commodity_icon();
        if let Some((icon, _)) = &trade_commodity_icon {
            let icon = icon.clone();
            self.ensure_picture(&icon);
        }
        // M8/B3-1: иконки предметов не упомянуты НИ ОДНИМ виджетом `InventoryScreen.txt`, поэтому
        // предзагрузка по `ui::screen_assets` их не видит, и `UiBuilder::picture` молча рисовал бы
        // пустоту. Догружаем ровно так же лениво, как `Self::load_hud_icons` догружает иконку
        // ствола в руке -- один раз на путь, промах закрывается прозрачной заглушкой 1×1.
        //
        // M8/B3-3: `trade_layout`'s icons need the exact same treatment, and for the same reason
        // (`TradeScreen.txt`'s own widgets never name an item icon either) -- gathered alongside
        // `inventory_layout`'s own rather than duplicated, since both loops do the same thing to a
        // different `SlotLayout`.
        for layout in [&inventory_layout, &trade_layout].into_iter().flatten() {
            let pictures: Vec<String> = layout
                .groups
                .iter()
                .flat_map(|group| {
                    group
                        .items
                        .iter()
                        .map(|item| item.icon.clone())
                        // Подсветка группы приходит из той же таблицы слотов и той же
                        // предзагрузкой не видна.
                        .chain(std::iter::once(group.def.selected_image.clone()))
                })
                .collect();
            for picture in pictures {
                self.ensure_picture(&picture);
            }
        }
        // M8/B3-2: the item riding the cursor is drawn on top of the grid ([`draw_inventory_slots`]
        // own doc) and needs the very same lazy-load treatment -- no widget of `InventoryScreen.txt`
        // names it either.
        if let Some(held) = &self.held_item {
            let icon = held.icon.clone();
            self.ensure_picture(&icon);
        }
        // Блок F: выбор растра на каждый предмет (`sub_486360`) и синтез тех растров, которых
        // ещё нет. Обязательно ПОСЛЕ загрузки базовых картинок выше: синтез красит их копию.
        let inventory_variants = inventory_layout
            .as_ref()
            .map(|layout| self.icon_variants(layout))
            .unwrap_or_default();
        let trade_variants = trade_layout
            .as_ref()
            .map(|layout| self.icon_variants(layout))
            .unwrap_or_default();
        let cursor_point = self.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        let mut builder = ui::UiBuilder::new(&self.ui_resources);
        // M8 block 9: the curtain takes the whole frame — no HUD, no in-game screen. This is
        // `Screens::show(8)` having made `HiddenMovementScreen` the active child of `GameScreen`:
        // the original draws exactly one of them.
        if self.forms.curtain_up(self.screens) {
            self.forms.draw(self.screens, &mut builder, clip);
            // Курсор рисуется ПОСЛЕДНИМ и здесь тоже: занавес скрытого движения забирает кадр у
            // мира и у HUD, но не у мыши -- `sub_47AB80` живёт в `MenuMgr`, а не в экране.
            draw_cursor(
                &mut builder,
                cursor_quad.as_ref(),
                &cursor_hints,
                &cursor_font,
                clip,
            );
            return builder.finish();
        }
        // **Подписи над головами** ≙ слот 21 из `sub_401950`, а тот крутится внутри
        // `game.render` (`sub_4034F0`), то есть ДО интерфейса: HUD и любой открытый экран
        // ложатся поверх. Здесь — первым делом после занавеса, по той же причине.
        //
        // Под занавесом скрытого движения их нет и у оригинала: занавес гасит `byte_70BC94`, а с
        // ним весь мировой проход вместе с `IWorld::слот5`.
        for (text, colour, x, y) in &banners {
            builder.line(
                crate::level::banners::FONT,
                text,
                *x,
                *y,
                ui::text_color(*colour),
                clip,
            );
        }
        // ≙ `sub_4816D0`: the HUD is what shows while no in-game screen is up, and an open screen
        // takes the frame over completely -- `sub_466FC0` clears the input byte of every sibling
        // of the new screen, the HUD included. The WORLD under it keeps drawing: the only thing
        // that stops the 3-D frame is `byte_70BC94`, and only the hidden-movement curtain clears
        // it (`crate::logic::screens::Gates`).
        match self
            .screens
            .current_name()
            .and_then(|name| self.in_game_screens.get(name).map(|screen| (name, screen)))
        {
            Some((name, screen)) => {
                // **L1:** окно стоит по центру устройства, а всё, что рисуется в ЕГО координатах
                // — портрет, сетки ячеек, вложенные листы журнала, — сдвигается на этот же угол.
                // Регионы виджетов сдвига не требуют: `Screen::from_table` хранит их ОТНОСИТЕЛЬНО
                // начала листа, и `UiBuilder::screen_at`/`Screen::hit_test` прибавляют его сами.
                let (origin_x, origin_y) = screen.origin();
                builder.screen(screen, clip);
                // E1 ≙ вторая половина `sub_45EBF0`: `portrait->vt[76](sub_460010(путь))`.
                // Виджет `portrait` объявлен типом `widget` и картинки в таблице не несёт, поэтому
                // `builder.screen` его не рисует вовсе — портрет кладётся сюда, ПОВЕРХ фона окна и
                // по центру авторской рамки, как это делает `WidgetImage` оригинала.
                if name == "DialogScreen" {
                    if let (Some(window), Some(widget)) = (
                        self.say_window.as_ref(),
                        screen.widget(crate::logic::say::PORTRAIT_WIDGET),
                    ) {
                        let (left, top, right, bottom) = widget.region.bounds();
                        builder.picture_centered(
                            &window.record.portrait_path(),
                            [
                                left + origin_x,
                                top + origin_y,
                                right + origin_x,
                                bottom + origin_y,
                            ],
                            clip,
                        );
                    }
                }
                // 2026-08-20 ≙ `sub_46E0B0`, вторая половина: `hero_portrait` объявлен типом
                // `widget` и картинки в таблице не несёт — ровно как `portrait` окна реплики выше,
                // поэтому и рисуется тем же приёмом. Замер владельца: портрета не было ни у кого,
                // потому что этот кусок отсутствовал целиком.
                if name == "InventoryScreen" {
                    if let (Some(sys_name), Some(widget)) = (
                        self.selected
                            .and_then(|index| self.try_body(index))
                            .map(|placement| placement.sys_name.clone()),
                        screen.widget(HERO_PORTRAIT_WIDGET),
                    ) {
                        let (left, top, right, bottom) = widget.region.bounds();
                        builder.picture_centered(
                            &crate::level::hud::hero_portrait_path(&sys_name),
                            [
                                left + origin_x,
                                top + origin_y,
                                right + origin_x,
                                bottom + origin_y,
                            ],
                            clip,
                        );
                    }
                }
                // Живой баг владельца 22.09 («аватарки квадратные, а в оригинале
                // вытянутые»): окна `portrait` (HeroInfoScreen) и `trader` (TradeScreen)
                // объявлены `widget` 110×129 — ВЕРТИКАЛЬНЫЕ, и код оригинала кормит их
                // разговорным портретом `<sys>_talk.tga` (ровно 110×129), тем же приёмом,
                // что `hero_portrait` инвентаря и окно реплики. Порт же не рисовал их
                // вовсе (Static-ветка в `sync_in_game_screens` не срабатывает) — отсюда
                // «квадратные». Мониторы отряда НЕ трогать: их файлы 2019 года
                // совпадают с оригиналом байт-в-байт.
                if name == "HeroInfoScreen" {
                    if let (Some(sys_name), Some(widget)) = (
                        self.selected
                            .and_then(|index| self.try_body(index))
                            .map(|placement| placement.sys_name.clone()),
                        screen.widget("portrait"),
                    ) {
                        let (left, top, right, bottom) = widget.region.bounds();
                        builder.picture_centered(
                            &crate::logic::say::portrait_path(&sys_name),
                            [
                                left + origin_x,
                                top + origin_y,
                                right + origin_x,
                                bottom + origin_y,
                            ],
                            clip,
                        );
                    }
                }
                if name == "TradeScreen" {
                    if let (Some(sys_name), Some(widget)) = (
                        self.trade_with
                            .and_then(|index| self.try_body(index))
                            .map(|placement| placement.sys_name.clone()),
                        screen.widget("trader"),
                    ) {
                        let (left, top, right, bottom) = widget.region.bounds();
                        builder.picture_centered(
                            &crate::logic::say::portrait_path(&sys_name),
                            [
                                left + origin_x,
                                top + origin_y,
                                right + origin_x,
                                bottom + origin_y,
                            ],
                            clip,
                        );
                    }
                }
                // `JournalScreen` shows one of its three sheets inside itself. **L1:** лист
                // журнала — ребёнок журнала, а не `GameScreen` (`sub_46ECB0` кладёт все четыре
                // через `sub_45CDC0`), поэтому он едет вместе с ним, а не центрируется сам.
                if name == "JournalScreen" {
                    // Страница новостей — четвёртый лист без вкладки.
                    let active_sheet = journal_active_sheet(self.screen_page);
                    if let Some(sheet) =
                        active_sheet.and_then(|sheet| self.in_game_screens.get(sheet))
                    {
                        builder.screen_at(sheet, origin_x, origin_y, clip);
                        // Полный журнал: баннер карточки database (`sub_472150` грузит
                        // `<каталог><sys_name>.tga` и центрирует его в `image_place`).
                        // Виджет объявлен типом `widget` и картинок в таблице не несёт, поэтому
                        // рисуется поверх листа тем же приёмом, что портрет окна реплики выше;
                        // абсолютный прямоугольник = регион виджета + начало листа + начало
                        // окна (тот же расклад, что в `screen_at`).
                        if let (Some(banner), Some(widget)) =
                            (&self.database_banner, sheet.widget("image_place"))
                        {
                            let (sheet_x, sheet_y) = sheet.origin();
                            let (left, top, right, bottom) = widget.region.bounds();
                            builder.picture_centered(
                                banner,
                                [
                                    left + sheet_x + origin_x,
                                    top + sheet_y + origin_y,
                                    right + sheet_x + origin_x,
                                    bottom + sheet_y + origin_y,
                                ],
                                clip,
                            );
                        }
                        // ≙ `sub_472560` (JournalScreen, показ новости): картинка
                        // текущей новости `pictures/interface/JournalScreen/News/<image>.tga`
                        // (строка `0x6F2684`) кладётся КОДОМ в `image_place` (в
                        // `NewsSheet.txt` он без картинок), загрузка `sub_460010`, SetPicture
                        // слот 76, затем ЦЕНТРИРОВАНИЕ по фактическому размеру (GetSize слот
                        // 80 + `sub_4BA8C0`) — `picture_centered` делает ровно это. Незаполненный
                        // `image` — пустой путь, рисовать нечего.
                        if sheet.name == "NewsSheet" {
                            let news_picture: Option<String> =
                                crate::logic::pol::runtime::peek(|runtime| {
                                    let items = runtime.news().items();
                                    items
                                        .get(self.news_cursor.min(items.len().saturating_sub(1)))
                                        .filter(|item| !item.image.is_empty())
                                        .map(|item| {
                                            format!(
                                                "pictures/interface/JournalScreen/News/{}.tga",
                                                item.image
                                            )
                                        })
                                })
                                .flatten();
                            if let (Some(picture), Some(widget)) =
                                (news_picture, sheet.widget("image_place"))
                            {
                                let (sheet_x, sheet_y) = sheet.origin();
                                let (left, top, right, bottom) = widget.region.bounds();
                                builder.picture_centered(
                                    &picture,
                                    [
                                        left + sheet_x + origin_x,
                                        top + sheet_y + origin_y,
                                        right + sheet_x + origin_x,
                                        bottom + sheet_y + origin_y,
                                    ],
                                    clip,
                                );
                            }
                        }
                        // Локальная карта вкладки navigation (`sub_472980`, ветка
                        // localmap) — картинка `Levels/<уровень>.tga` центрируется в
                        // `level_map` (тоже `widget` без картинок), точки Flags.txt —
                        // маркеры `Flags/<цвет>_n.tga` в координатах картинки [ДАН].
                        // Ветка citymap — карта эпизода `MapEpisode<N>`: фон
                        // `map.tga` в `level_map`, ниже — метки ИЗВЕСТНЫХ уровней
                        // (`sub_4728C0` показывает знакомые), текущий подсвечен картинкой
                        // `_s` (второе состояние статики). После клика по активной кнопке
                        // режима (`usize::MAX`) карта не рисуется вовсе.
                        if self.screen_page == 2 && self.navigation_mode == 0 {
                            let map = self.navigation_map.clone();
                            let flags = self.navigation_flags.clone();
                            if let (Some(map), Some(widget)) = (map, sheet.widget("level_map")) {
                                let (sheet_x, sheet_y) = sheet.origin();
                                let (left, top, right, bottom) = widget.region.bounds();
                                let rect = [
                                    left + sheet_x + origin_x,
                                    top + sheet_y + origin_y,
                                    right + sheet_x + origin_x,
                                    bottom + sheet_y + origin_y,
                                ];
                                builder.picture_centered(&map, rect, clip);
                                for flag in &flags {
                                    let center_x = rect[0] + flag.x;
                                    let center_y = rect[1] + flag.y;
                                    builder.picture_centered(
                                        &flag.picture,
                                        [center_x, center_y, center_x, center_y],
                                        clip,
                                    );
                                }
                            }
                        }
                        if self.screen_page == 2 && self.navigation_mode == 1 {
                            let (map_left, map_top) = sheet.origin();
                            if let Some(episode_map) = &self.navigation_episode {
                                // Фон встаёт по СОБСТВЕННОМУ региону таблицы
                                // (`background` = 2,117,447,427 — он и есть область карты),
                                // а не по `level_map`: у runtime-диалога эпизода своей
                                // геометрии больше нет.
                                let (bl, bt, br, bb) = episode_map.background_region.bounds();
                                let bg_rect =
                                    [bl + map_left, bt + map_top, br + map_left, bb + map_top];
                                builder.picture_centered(&episode_map.background, bg_rect, clip);
                                for (level, region, normal, highlighted) in &episode_map.markers {
                                    // Известные уровни — `visited_levels` (`sub_52C870`
                                    // наполняет на входе); незнакомые не рисуются.
                                    if !self.visited_levels.iter().any(|visited| visited == level) {
                                        continue;
                                    }
                                    // Текущий уровень — `_s`-картинка (`sub_4728C0`:
                                    // подсветка текущей метки).
                                    let picture =
                                        if *level == self.level_name && !highlighted.is_empty() {
                                            highlighted
                                        } else {
                                            normal
                                        };
                                    if picture.is_empty() {
                                        continue;
                                    }
                                    let (ml, mt, mr, mb) = region.bounds();
                                    builder.picture_centered(
                                        picture,
                                        [ml + map_left, mt + map_top, mr + map_left, mb + map_top],
                                        clip,
                                    );
                                }
                            }
                        }
                    }
                }
                // M8/B3-1: the slot grid has no widgets of its own in `InventoryScreen.txt` (its
                // background picture is authored WITH the grid drawn on it already) -- this is the
                // layer that puts live items on top of that backdrop.
                if name == "InventoryScreen" {
                    if let Some(layout) = &inventory_layout {
                        draw_inventory_slots(
                            &mut builder,
                            layout,
                            &inventory_variants,
                            self.held_item.as_ref(),
                            cursor_point,
                            (origin_x, origin_y),
                            clip,
                        );
                    }
                }
                // M8/B3-3: same reason -- `TradeScreen.txt`'s backdrop (`trade.tga`) is authored
                // WITH the counter and the pocket grids drawn on it already; [`draw_inventory_slots`]
                // is not actually inventory-specific (it takes a bare [`crate::logic::slot_view::
                // SlotLayout`]), so the SAME function draws this screen's own merged layout too.
                if name == "TradeScreen" {
                    // ⛔ M8/B3-4: КАРТИНКА текущего товара. Виджета под неё в `TradeScreen.txt`
                    // нет и быть не может: `TradeScreen::ctor` (`sub_488BD0`) создаёт её КОДОМ --
                    // `new(0x68)` -> `sub_488AD0` с именем `"commodity_item"`, указатель в
                    // `TradeScreen+0x5C`. Прямоугольник -- РЕГИОН ТЕКСТОВОГО виджета `commodity`
                    // (`0x489A2C` ищет его по имени, строка `0x6891D8`), картинка кладётся туда
                    // натуральным размером и ЦЕНТРИРУЕТСЯ: `x0 = l + (r - w - l) / 2`,
                    // `y0 = t + (b - h - t) / 2` (`sub_48A130`). Зелёное имя печатается в том же
                    // боксе с `right|bottom`, то есть ПОВЕРХ картинки в правом нижнем углу --
                    // оттого у короткого имени такой большой регион. Разбор --
                    //
                    // ⚠️ Hex-Rays соврал здесь в пятый раз: потерял `this` в `ecx` у `sub_48A130`
                    // и напечатал пять аргументов у шестипараметрической функции
                    // (`0x489A79: mov ecx,[edi+0x5c]`).
                    if let Some((icon, region)) = &trade_commodity_icon {
                        builder.picture_centered(icon, *region, clip);
                    }
                    if let Some(layout) = &trade_layout {
                        draw_inventory_slots(
                            &mut builder,
                            layout,
                            &trade_variants,
                            self.held_item.as_ref(),
                            cursor_point,
                            (origin_x, origin_y),
                            clip,
                        );
                    }
                }
            }
            None => {
                // D3 ≙ the enter loop of `sub_634BD0`: while a cutscene runs, every child of
                // `GameScreen` bar `DialogScreen` is switched off. The by-name pass in
                // [`crate::logic::script_scene::ScriptSceneMode`] already clears the visibility of
                // the HUD's own rows; the panels this port keeps OUTSIDE that widget list (the six
                // person monitors, the message window, both icon managers) are children of
                // `GameScreen` in the original and are covered by the same guard here.
                // Под концом игры HUD спрятан тем же ходом -- `LooseGameAct` гасит
                // виджет главного экрана (`off_6F27E4`) до поднятия окна режима 2; 3D-мир
                // остаётся виден вокруг рамки окна.
                if let (false, Some(hud)) = (
                    self.scene_mode.is_active() || self.game_ended.is_some(),
                    self.hud.as_ref(),
                ) {
                    hud.draw(&mut builder, clip);
                }
                // Блок G: ПОВЕРХ HUD и ДО курсора. Оба менеджера иконок создаются
                // `GameScreen::ctor` (`sub_461C70`) после строк таблицы, то есть лежат в списке
                // детей позже и рисуются сверху; курсор при этом всё равно последний
                // (`sub_47AB80` живёт в `MenuMgr`).
                if self.game_ended.is_none() {
                    draw_icons(&mut builder, &icons, clip);
                }
            }
        }
        // D3 ≙ `sub_465E40`: `ScriptSceneScreen` is added to `GameScreen` at layer 5, i.e. over
        // everything the child list already held. Its two `Curtain` children are the only thing a
        // cutscene puts on the frame; the world under them keeps drawing, because the enter asserts
        // `sub_522560(1)` rather than clearing it (unlike the hidden-movement curtain above).
        self.scene_mode.draw(&mut builder, clip);
        // B3: the in-game menu on top of the HUD and of any open screen -- it is the PENDING
        // form, drawn over whatever the game form left on the frame, and the world keeps showing
        // around its 471×420 frame (`OptionsScreen` overrides no render slot, unlike
        // `HiddenMovementScreen`, which clears to black). Its confirmation goes above it again.
        if let Some(options) = self.options.as_ref() {
            options.render_ui(&mut builder, clip);
        }
        if let Some(question) = self.question.as_ref() {
            question.render_ui(&mut builder, clip);
        }
        // Вопрос удаления дневника — над журналом (меню при этом закрыто).
        if let Some((question, _)) = self.journal_question.as_ref() {
            question.render_ui(&mut builder, clip);
        }
        // Модальное описание флага — `sub_45DCF0` ставит его НАД журналом
        // (`journal + (238, 124)`); картинка места центрируется в `image_place`
        // (`sub_45EE50` ≙ [`UiBuilder::picture_centered`]).
        if let Some(window) = self.flag_desc.as_ref() {
            builder.screen_at(&window.screen, window.offset.0, window.offset.1, clip);
            if let Some(image) = &window.image {
                if let Some(widget) = window.screen.widget("image_place") {
                    let (sheet_x, sheet_y) = window.screen.origin();
                    let (left, top, right, bottom) = widget.region.bounds();
                    builder.picture_centered(
                        image,
                        [
                            left + sheet_x + window.offset.0,
                            top + sheet_y + window.offset.1,
                            right + sheet_x + window.offset.0,
                            bottom + sheet_y + window.offset.1,
                        ],
                        clip,
                    );
                }
            }
        }
        // «выйти на уровень?» — тот же слой, что и вопрос меню; одновременно они висеть не могут
        // (меню съедает конец хода целиком), так что порядок между ними ни на что не влияет.
        if let Some(pending) = self.exit_question.as_ref() {
            pending.question.render_ui(&mut builder, clip);
        }
        // V1b: «Взять %s в команду?» — тот же слой. Одновременно с «выйти на уровень?» висеть не
        // может: вопрос вербовки задаётся из акта, а акт не крутится, пока идёт конец хода.
        if let Some(pending) = self.recruit_question.as_ref() {
            pending.question.render_ui(&mut builder, clip);
        }
        // «Вы желаете отдать предметы?» — тот же слой, и рисуется ПОСЛЕДНИМ из
        // вопросов: он может сосуществовать с открытым окном реплики или прилавком (вопрос
        // поднимает кадровая выдача ([`Self::pump_bring_deliveries`]), пока `SayAct` держит
        // очередь), и у игрока должна быть возможность на него ответить. У оригинала форма
        // видима ровно так же: `sub_550A90(qqs_want_give_item)` внутри `sub_629330`.
        if let Some(pending) = self.bring_question.as_ref() {
            pending.question.render_ui(&mut builder, clip);
        }
        // п.30 аудита (§D): «уволить %s?» — тот же слой вопросов.
        if let Some(pending) = self.dismiss_question.as_ref() {
            pending.question.render_ui(&mut builder, clip);
        }
        // Блок B: САМЫМ ПОСЛЕДНИМ квадом кадра -- курсор в оригинале рисует не экран и не HUD,
        // а `MenuMgr::ic_MouseCursor` поверх всего уже нарисованного (`sub_47AB80`).
        draw_cursor(
            &mut builder,
            cursor_quad.as_ref(),
            &cursor_hints,
            &cursor_font,
            clip,
        );
        builder.finish()
    }

    /// **Подписи над головами, пока держат `Tab`** ≙ `sub_401950` + слот 21 (`sub_443F20`).
    ///
    /// Разведка целиком — `docs/audit/recon-voice-on-weapon-and-highlight.md` §3, арифметика —
    /// [`crate::level::banners`]. Здесь только отбор тел и порядок:
    ///
    /// ```text
    /// for (e in векторе сущностей)                       // порядок расстановки, как у оригинала
    ///     if ( флаг Tab && e+8 && e+585 && e+584 && e+344 != 128 )
    ///         очередь += ( позиция + (0,0,1), подпись(e) )
    /// ```
    ///
    /// ⛔ **ЗРЕНИЯ В ЭТОМ ГЕЙТЕ НЕТ** — исправлено 2026-08-21 после замера владельца («в оригинале
    /// за трамваем стоит Эмили, и она тоже подсвечена»). Первая редакция читала `e+585` как «тело
    /// видимо игроку» и собирала объединение полей зрения отряда; это был домысел, и он
    /// расходился с оригиналом.
    ///
    /// Как гейты читаются НА САМОМ ДЕЛЕ (`recon-voice-on-weapon-and-highlight.md` §3.6):
    ///
    /// * `e+585` — «тело есть на карте и его надо рисовать», а не «его кто-то видит». Пишет его
    ///   один-единственный сеттер `sub_548450` (`0x548450`), и все его одиннадцать вызывающих —
    ///   появление и исчезновение, а не зрение: конструктор `GraphEntity` (`sub_545650`) ставит
    ///   `1` КАЖДОЙ сущности, деспавн (`sub_597C10`/`sub_597C80`, «снять с сетки») ставит `0`,
    ///   три стратегии смерти (`sub_582180` человек, `sub_5823E0` торговец, `sub_5824F0`
    ///   техника) — снова `1` (труп продолжает рисоваться), маркеры отложенной расстановки —
    ///   `0`. Ни одной записи из системы видимости во всём образе нет.
    /// * `e+584` — «попало в кадр» (`sub_4AF970(e+532) != 1`, отсечение по пирамиде видимости).
    ///   Отдельного шага не нужно: [`crate::level::banners::project`] отказывает ровно по тем же
    ///   границам кадра и глубины, что и `sub_4979C0`.
    /// * `e+344 != 128` — маска строки матрицы клипов не равна ровно `128`. Бит `7` — это восьмая
    ///   строка матрицы, [`crate::model::species::Action::Death`], то есть **над трупом подписи
    ///   нет**, хотя `e+585` у него взведён.
    /// * `e+8` — `Banner` уже создан. Конструктор `GraphEntity` взводит всю маску грязных полей
    ///   (`*(this+7) = 127`, бит `8` в неё входит), так что подпись получают ВСЕ сущности на
    ///   первой же синхронизации; у порта она строится на месте, и от гейта остаётся только
    ///   «пустое имя не рисуется».
    ///
    /// ⇒ У порта оба первых гейта — это [`PopulationPlacement::is_gone`] (ушёл с карты ИЛИ мёртв),
    /// а третий — сама проекция. Ничего больше: подписывается **всё, что нарисовано в кадре**.
    ///
    /// ⚠️ Предел очереди оригинала — [`crate::level::banners::QUEUE_LIMIT`] записей, и на 129-й
    /// он бросает исключение. Порт просто перестаёт добавлять.
    #[must_use]
    pub(in crate::level::scene) fn banner_overlays(
        &self,
        width: i32,
        height: i32,
    ) -> Vec<(String, u32, i32, i32)> {
        self.banner_overlays_inner(width, height, self.pressed.tab)
            .into_iter()
            .map(|(_, name, colour, x, y)| (name, colour, x, y))
            .collect()
    }

    /// То же, что [`Self::banner_overlays`], но с номером тела у каждой записи и с гейтом `Tab`
    /// в аргументе — для [`Self::debug_consistency_violations`], которому надо проверить СОСТОЯНИЕ
    /// (труп без подписи) независимо от того, зажата ли клавиша. Отрисовке не видно: поведение
    /// [`Self::banner_overlays`] не изменилось ни на бит.
    #[must_use]
    pub(in crate::level::scene) fn banner_overlays_inner(
        &self,
        width: i32,
        height: i32,
        tab: bool,
    ) -> Vec<(usize, String, u32, i32, i32)> {
        use crate::level::banners;

        if !tab || width <= 0 || height <= 0 {
            return Vec::new();
        }
        let Some(face) = self.ui_resources.font(banners::FONT) else {
            return Vec::new();
        };
        let view_projection = self
            .camera
            .view_projection_matrix(width as f32 / height as f32);
        let mut out = Vec::new();
        for (index, placement) in self.bodies() {
            if out.len() == banners::QUEUE_LIMIT {
                break;
            }
            if placement.is_gone() || placement.display_name.is_empty() {
                continue;
            }
            // п.32 (туман войны): подпись подписывает ТО, ЧТО НАРИСОВАНО — незамеченный враг
            // в кадре отсутствует, и имени над пустым местом быть не может.
            if self.fog_hides_body(index) {
                continue;
            }
            let point = Vec3::new(
                placement.position[0],
                placement.position[1],
                placement.position[2] + banners::HEIGHT_METRES,
            );
            let Some((x, y)) = banners::project(&view_projection, point, width, height) else {
                continue;
            };
            let colour = banners::colour(
                turn::side_of_team(&placement.team) == Some(turn::Side::Player),
                self.is_hostile_to_player(index),
            );
            let (x, y) = banners::place(x, y, face.font.measure(&placement.display_name));
            out.push((index, placement.display_name.clone(), colour, x, y));
        }
        out
    }
}
