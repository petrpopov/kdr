//! Интерфейс: оверлей интерфейса и баннеры.

use crate::level::scene::*;
use crate::level::ui_overlays::FormMgrDraw;
use crate::level::ui_overlays::ScriptSceneDraw;

/// Всё, что `interface_overlay` подготовило до того, как построитель занял ресурсы кадра.
struct OverlayFrame {
    cursor_quad: Option<(String, crate::level::ui::Rect)>,
    cursor_hints: Vec<(String, u32, i32, i32)>,
    cursor_font: String,
    banners: Vec<(String, u32, i32, i32)>,
    icons: crate::level::enemy_icons::IconFrame,
    inventory_layout: Option<crate::logic::slot_view::SlotLayout>,
    trade_layout: Option<crate::logic::slot_view::SlotLayout>,
    trade_commodity_icon: Option<(String, crate::level::ui::Rect)>,
    description_picture: Option<(String, crate::level::ui::Rect)>,
    inventory_variants: Vec<Vec<crate::logic::slot_view::IconVariant>>,
    trade_variants: Vec<Vec<crate::logic::slot_view::IconVariant>>,
    cursor_point: Option<(i32, i32)>,
}

impl GameScene {
    /// Весь интерфейсный оверлей кадра: HUD, поверх него панель сообщений. Всё в АБСОЛЮТНЫХ пикселях устройства — другой системы координат у оригинала нет (`crate::logic::screens`: ни одного `/ 800.0`, `/ 600.0`, `/ 640.0`, `/ 480.0` во всех 10041 декомпилированных функциях). HUD нарисован под 640x480 и доезжает до окна только через якорь `link` ([`crate::logic::screens::apply_anchors`] ниже, из `&mut self`: применитель ИНКРЕМЕНТАЛЕН и хранит последний размер).
    /// Якорение здесь, а не в обработчике ресайза: первая инструкция применителя — «дельта нулевая → вернуться», вызов каждый кадр бесплатен и не пропустится забытым ресайзом.
    #[must_use]
    pub(in crate::level::scene) fn interface_overlay(
        &mut self,
        width: u32,
        height: u32,
    ) -> crate::level::ui::UiFrame {
        let (frame, missing) = self.interface_overlay_once(width, height);
        // Тяжёлые HD-картинки экранов грузятся по требованию ([`UiResources::defer_picture`]): кадр, которому не хватило отложенной, догружает её и собирается заново — один раз, при первом показе экрана.
        let wanted = self.ui.resources.deferred_among(&missing);
        if wanted.is_empty() {
            return frame;
        }
        for logical in &wanted {
            self.load_deferred_picture(logical);
        }
        self.interface_overlay_once(width, height).0
    }

    /// Один проход сборки кадра интерфейса и то, чего построителю не хватило ([`crate::level::ui::UiBuilder::missing`]).
    fn interface_overlay_once(
        &mut self,
        width: u32,
        height: u32,
    ) -> (crate::level::ui::UiFrame, Vec<String>) {
        use crate::level::ui;
        if width == 0 || height == 0 {
            return (ui::UiFrame::default(), Vec::new());
        }
        let (width_px, height_px) = (width as i32, height as i32);
        let clip = [0, 0, width_px, height_px];
        let frame = self.prepare_overlay_frame(width_px, height_px);
        self.prepare_stats_overlay();
        self.prepare_map_banner();
        self.prepare_cutscene_fade();
        let mut builder = ui::UiBuilder::new(&self.ui.resources);
        // Занавес забирает весь кадр — ни HUD, ни внутриигрового экрана. `Screens::show(8)` делает `HiddenMovementScreen` активным ребёнком `GameScreen`: оригинал рисует ровно один из них.
        if self.ui.forms.curtain_up(self.ui.screens) {
            self.ui.forms.draw(self.ui.screens, &mut builder, clip);
            // YOLO: чёрный экран промотки катсцены.
            self.draw_cutscene_fade(&mut builder, width_px, height_px, clip);
            // YOLO: кадры и счёт партии видны и на ходу компьютера.
            self.draw_stats_overlay(&mut builder, width_px, height_px, clip);
            // YOLO: надпись «Карта … загружена».
            self.draw_map_banner(&mut builder, width_px, clip);
            // Курсор под занавесом не рисуется: `Screens::show(8)` гасит флаг `+0x300` у `MenuMgr::ic_MouseCursor` (`sub_47B860(0)`), а `sub_47AB80` рисует картинку и подсказки только при нём ({ДИЗ 0x47AD91..0x47AD9B}).
            let missing = builder.missing();
            return (builder.finish(), missing);
        }
        // Подписи над головами ≙ слот 21 из `sub_401950`, а он крутится внутри `game.render` (`sub_4034F0`), то есть ДО интерфейса: HUD и любой открытый экран ложатся поверх; здесь — первым делом после занавеса. Под занавесом скрытого движения их нет и у оригинала: занавес гасит `byte_70BC94`, а с ним весь мировой проход вместе с `IWorld::слот5`.
        for (text, colour, x, y) in &frame.banners {
            builder.line(
                crate::level::banners::FONT,
                text,
                *x,
                *y,
                ui::text_color(*colour),
                clip,
            );
        }
        self.draw_screens(&mut builder, &frame, clip);
        self.draw_modals(&mut builder, clip);
        // YOLO: чёрный экран промотки катсцены — поверх катсцены и реплики.
        self.draw_cutscene_fade(&mut builder, width_px, height_px, clip);
        // Инспектор гекса (режим разработчика): поверх экранов, под курсором.
        self.draw_hex_inspector(&mut builder, width_px, height_px, clip);
        // YOLO: надпись «Карта … загружена» — над интерфейсом, под консолью.
        self.draw_map_banner(&mut builder, width_px, clip);
        // Консоль (режим разработчика): над всем интерфейсом, под курсором.
        self.draw_console(&mut builder, width_px, height_px, clip);
        // YOLO: кадры и счёт партии справа — над интерфейсом, под курсором; мышь не ловят.
        self.draw_stats_overlay(&mut builder, width_px, height_px, clip);
        // САМЫМ ПОСЛЕДНИМ квадом кадра: курсор у оригинала рисует не экран и не HUD, а `MenuMgr::ic_MouseCursor` поверх всего нарисованного (`sub_47AB80`). На ходу компьютера (занавес поднят ИЛИ опущен) флаг рисования снят — курсора нет, пока ход не вернётся к игроку.
        if self.game_mouse_cursor_drawn() {
            draw_cursor(
                &mut builder,
                frame.cursor_quad.as_ref(),
                &frame.cursor_hints,
                &frame.cursor_font,
                clip,
            );
        }
        let missing = builder.missing();
        (builder.finish(), missing)
    }

    /// Рисует ли игра свой курсор: флаг `+0x300` у `MenuMgr::ic_MouseCursor` (`sub_47B230`), который пишет только `sub_47B860`. Ноль ставят `Screens::show(8)` (занавес хода компьютера) и `show(9)` (паника) — на ВЕСЬ ход, и при поднятом, и при опущенном занавесе, потому что опускание гасит только экран-ребёнок (`sub_54F490`), флаг не трогая; единица — `show(0)` в конце хода (`sub_550490`) ({ДИЗ 0x4817DE, 0x4817F0, 0x47AD91..0x47AD9B}).
    /// Катсцена гасит тот же флаг: конструктор `ScriptSceneScreen` — `push 0; call sub_47B860` ({ДИЗ 0x47499D}), деструктор возвращает — `push 1; call sub_47B860` ({ДИЗ 0x474B9F}); экран живёт ровно столько, сколько режим `sscene` (`sub_465E40`/`sub_464790`).
    fn game_mouse_cursor_drawn(&self) -> bool {
        use crate::logic::screens::GameScreenState;
        // Порт: пока ОС показывает свою стрелку (указатель вне окна, окно без фокуса), второй курсор не рисуется ([`InputState::os_pointer_shown`]).
        !self.input.os_pointer_shown
            && !matches!(
                self.ui.screens.current(),
                GameScreenState::HiddenMovement | GameScreenState::Panic
            )
            && (self.ui.scene_mode.screen().is_none() || self.modal_window_open())
    }

    /// {ОТСТ владелец} Окно реплики и вопрос да/нет, поднятые внутри катсцены, ловят мышь, поэтому курсор над ними виден, хотя сам экран катсцены его гасит (`sub_4748A0`: `sub_47B860(0)`).
    fn modal_window_open(&self) -> bool {
        self.say.window.is_some() || self.questions.any_open()
    }

    /// Подготовка кадра оверлея: курсор, подписи, живые данные HUD, раскладки слотов и догрузка картинок (всё, что требует `&mut self`, до того как построитель займёт ресурсы).
    fn prepare_overlay_frame(&mut self, width_px: i32, height_px: i32) -> OverlayFrame {
        // ≙ `sub_570DA0`: менеджер курсора этого КАДРА считается здесь, а не на клике ([`CursorState::manager`]): от него зависит рисуемая картинка, а клик — потребитель уже посчитанного.
        self.refresh_cursor_manager(width_px, height_px);
        let cursor_quad = self.cursor_quad(width_px, height_px);
        // Строки подсказки того же кадра: имя цели под курсором и её цвет ([`Self::cursor_hint_lines`]). Шрифт общий на весь `Cursors.txt` (`MenuMgr+796`) и догружается лениво, как картинка: перепись гарнитур на загрузке ходит по листам интерфейса, а `Cursors.txt` листом не является.
        let cursor_font = self.cursor.table.font().to_owned();
        self.ensure_font(&cursor_font);
        let cursor_hints = self.cursor_hint_quads();
        // Подписи над головами (`Tab`): шрифт `tip` тоже не назван ни одним листом интерфейса.
        self.ensure_font(crate::level::banners::FONT);
        let mut banners = self.banner_overlays(width_px, height_px);
        // YOLO: под Tab подписаны и объекты карты ([`Self::object_label_overlays`]).
        self.prepare_object_labels();
        banners.extend(self.object_label_overlays(width_px, height_px));
        // Курсорные картинки не названы ни одним виджетом `Scripts/interface/*.txt`, поэтому предзагрузка по `ui::screen_assets` их не видит — догружаем лениво, как иконку ствола в руке (`Self::load_hud_icons`).
        if let Some((logical, _)) = &cursor_quad {
            let logical = logical.clone();
            self.ensure_picture(&logical);
        }
        // Живые данные каждый кадр: `sub_571B50` + `sub_571D00` + `sub_466B30` + `sub_4668F0` + `sub_4669B0` собирает [`Self::hud_state`], применяет `Hud::sync`; иначе HUD был бы картинками (все кнопки в состоянии 0, числа пустые).
        let state = self.hud_state();
        self.load_hud_icons(&state);
        let menu_open = self.shell.options.is_some();
        // Диалоги оверлея центруются в окне, как `Hud::layout` ставит панели HUD ([`Self::layout_overlays`]).
        if let Some(view) = self.shell.options.as_mut() {
            view.layout(width_px, height_px);
        }
        self.questions.layout_all(width_px, height_px);
        self.layout_helper_window(width_px, height_px);
        // Вопрос удаления дневника — та же форма `sub_550A90`: после ресайза перецентрируется вместе с остальными.
        if let Some((question, _)) = self.journal.question.as_mut() {
            question.layout(width_px, height_px);
        }
        if let Some(hud) = self.ui.hud.as_mut() {
            hud.layout(width_px, height_px);
            hud.sync(&state);
            // ≙ `sub_466610(gameScreen, 8, 1)`. Повторяется ПОСЛЕ `sync`: путь снятия выделения `sub_56BEC0` гасит переключатель 8 каждый кадр без выделенного, и свет под открытым меню погас бы.
            hud.set_toggle(crate::level::hud::MENU_BUTTON, menu_open);
        }
        // YOLO «группа отряда»: половинные картинки кнопок стоек собираются до построителя кадра.
        self.ensure_half_pictures();
        // ≙ тик игровой формы `sub_569F30`: `sub_4667B0(sub_58D9F0() ? 2 : 0)` — значок журнала мигает, пока хоть один раздел непрочитан. Новости (`sub_43D2D0` = всегда «нет») в предикат не входят.
        let journal_unread = self.journal_unread_sections().contains(&true);
        if let Some(hud) = self.ui.hud.as_mut() {
            hud.set_journal_sign(journal_unread);
        }
        if journal_unread {
            self.ensure_journal_sign();
        }
        // Оба ряда иконок — врагов и взламываемой техники — считаются ЗДЕСЬ, после `hud.layout`/`hud.sync`: раскладка обоих упирается в стопку мониторов (`Hud::free_panel_top`, `Hud::monitor_panel_right`), размер и число живых панелей которой известны только после этих вызовов. Кадр пуст, когда открыт любой внутриигровой экран (иконки — дети `GameScreen`, `sub_466FC0` гасит весь HUD), во время катсцены (оба менеджера создаёт `GameScreen::ctor`, их гасит вход `sub_634BD0`) и под концом игры (`LooseGameAct` гасит виджет главного экрана целиком — `off_6F20F4`/`off_6F27E4`, `{ПСК 0x6332F0}`).
        let icons = if self.ui.screens.current_name().is_none()
            && !self.ui.scene_mode.is_active()
            && self.shell.game_ended.is_none()
        {
            self.icon_frame(width_px, height_px)
        } else {
            crate::level::enemy_icons::IconFrame::default()
        };
        if !icons.is_empty() {
            // Ни одну из четырёх картинок не называет виджет `Scripts/interface/*.txt`, перепись по `ui::screen_assets` их не видит — догружаем лениво, как иконку ствола в руке (`Self::load_hud_icons`).
            for picture in crate::level::enemy_icons::pictures() {
                self.ensure_picture(picture);
            }
        }
        // Строится ДО того, как `builder` ниже займёт `self.ui.resources` (см. `Self::inventory_layout`: загрузка и построение разделены). Грузится лениво, когда экран реально поднят — тогда же `InventoryFormImp3::ctor` оригинала впервые тронул бы `dword_7111F0`.
        // Идёт ДО `sync_in_game_screens` ниже: тот читает [`TradeUi::trader_table`]/[`Self::trade_partner_info`] для виджетов `TradeScreen`, и более поздняя загрузка оставила бы первый кадр экрана пустым.
        if self.ui.screens.current_name() == Some("InventoryScreen") {
            self.ensure_inventory_slot_table();
        }
        if self.ui.screens.current_name() == Some("TradeScreen") {
            self.ensure_trade_slot_table();
            self.ensure_trader_table();
        }
        self.sync_in_game_screens();
        self.layout_in_game_screens(width_px, height_px);
        // Состояние кнопок открытого экрана КАДРОВОЕ, как у оригинала: `sub_4BD3E0` (`0x4BD3E0`) — кадровый обработчик виджета под курсором, а не подписка на «вошёл/вышел». Считается ПОСЛЕ раскладки: до неё лист стоит не там, куда целится игрок ([`Self::refresh_screen_button_states`]).
        if let Some((x, y)) = self.input.cursor_screen {
            self.refresh_screen_button_states(x as i32, y as i32);
        }
        self.ui.forms.layout(width_px, height_px);
        // Две полосы катсцены меряются по УСТРОЙСТВУ (`sub_493130`/`sub_493140` внутри `sub_4748A0`), здесь они узнают размер ([`UiRoot::scene_mode_size`]).
        self.ui.scene_mode_size = (width_px, height_px);
        self.ui.scene_mode.layout(width_px, height_px);
        let inventory_layout = self.inventory_layout();
        let trade_layout = self.trade_layout();
        let trade_commodity_icon = self.trade_commodity_icon();
        if let Some((icon, _)) = &trade_commodity_icon {
            let icon = icon.clone();
            self.ensure_picture(&icon);
        }
        // Картинка окна описания: ни один виджет `DescriptionScreen.txt` её не называет (`image_place` — пустой `widget`), грузится лениво, как иконка товара.
        let description_picture = self.description_picture();
        if let Some((picture, _)) = &description_picture {
            let picture = picture.clone();
            self.ensure_picture(&picture);
        }
        // Иконки предметов не упомянуты НИ ОДНИМ виджетом `InventoryScreen.txt`: предзагрузка по `ui::screen_assets` их не видит, и `UiBuilder::picture` молча рисовал бы пустоту. Догружаем лениво, как `Self::load_hud_icons` иконку ствола в руке: один раз на путь, промах закрывается прозрачной заглушкой 1×1. Иконки `trade_layout` — то же и по той же причине (виджеты `TradeScreen.txt` иконок тоже не называют); собираются вместе, оба цикла делают одно и то же с разными `SlotLayout`.
        for layout in [&inventory_layout, &trade_layout].into_iter().flatten() {
            let pictures: Vec<String> = layout
                .groups
                .iter()
                .flat_map(|group| {
                    group
                        .items
                        .iter()
                        .map(|item| item.icon.clone())
                        // Подсветка группы приходит из той же таблицы слотов и предзагрузкой не видна.
                        .chain(std::iter::once(group.def.selected_image.clone()))
                })
                .collect();
            for picture in pictures {
                self.ensure_picture(&picture);
            }
        }
        // Предмет на курсоре рисуется поверх сетки ([`draw_inventory_slots`]) и требует той же ленивой загрузки: ни один виджет `InventoryScreen.txt` его не называет.
        if let Some(held) = &self.inventory.held {
            let icon = held.icon.clone();
            self.ensure_picture(&icon);
        }
        // Выбор растра на каждый предмет (`sub_486360`) и синтез недостающих. ПОСЛЕ загрузки базовых картинок: синтез красит их копию.
        let inventory_variants = inventory_layout
            .as_ref()
            .map(|layout| self.icon_variants(layout))
            .unwrap_or_default();
        let trade_variants = trade_layout
            .as_ref()
            .map(|layout| self.icon_variants(layout))
            .unwrap_or_default();
        let cursor_point = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        OverlayFrame {
            cursor_quad,
            cursor_hints,
            cursor_font,
            banners,
            icons,
            inventory_layout,
            trade_layout,
            trade_commodity_icon,
            description_picture,
            inventory_variants,
            trade_variants,
            cursor_point,
        }
    }

    /// HUD либо открытый внутриигровой экран (мир под ним рисуется отдельно).
    fn draw_screens(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        frame: &OverlayFrame,
        clip: crate::level::ui::Rect,
    ) {
        // ≙ `Screens::show(8)` без занавеса на кадре (ход компьютера, камера показывает действие, мир виден): активный ребёнок `GameScreen` — `HiddenMovementScreen`, а оригинал рисует РОВНО ОДНОГО ребёнка; сам он при опущенном занавесе невидим (`sub_54F490`), так что НЕ рисуется ничего: ни аватарки, ни панели, ни иконки врагов, ни лента сообщений. {ДИЗ-вывод по `sub_4816D0`; подтверждено владельцем наблюдением оригинала} Раньше экрана занавеса в списке `in_game_screens` нет, ветка «поднят только HUD» рисовала HUD поверх показанного хода.
        if self.ui.screens.current() == crate::logic::screens::GameScreenState::HiddenMovement {
            return;
        }
        // ≙ вход `sub_4BA970` (окно «Помощника», КДР 1.8): каждый ребёнок `GameScreen`, кроме `HelperScreen`, спрятан на время окна — ни HUD, ни открытого экрана, ни иконок; под окном только мир.
        if self.helper_ui.window.is_some() {
            return;
        }
        match self.ui.screens.current_name().and_then(|name| {
            self.ui
                .in_game_screens
                .get(name)
                .map(|screen| (name, screen))
        }) {
            Some((name, screen)) => self.draw_open_screen(builder, frame, name, screen, clip),
            None => {
                // ≙ цикл входа `sub_634BD0`: пока идёт катсцена, каждый ребёнок `GameScreen`, кроме `DialogScreen`, выключен. Проход по именам ([`crate::logic::script_scene::ScriptSceneMode`]) гасит видимость строк HUD; панели, которые порт держит ВНЕ этого списка (шесть мониторов, окно сообщений, оба менеджера иконок), у оригинала дети `GameScreen` и закрыты тем же сторожем. Под концом игры HUD спрятан тем же ходом: `LooseGameAct` гасит виджет главного экрана (`off_6F27E4`) до окна режима 2; 3D-мир вокруг рамки остаётся виден.
                if let (false, Some(hud)) = (
                    self.ui.scene_mode.is_active() || self.shell.game_ended.is_some(),
                    self.ui.hud.as_ref(),
                ) {
                    hud.draw(builder, clip);
                    // Значок `journal` в состоянии 2 — ролик `sign.bik`: виджет сам рисует только `.tga`-картинки (см. `PICTURE_EXTENSIONS`), кадр ролика кладётся сюда, поверх строки.
                    if let (Some([left, top, _, _]), Some(frame_key)) =
                        (hud.journal_sign_region(), self.journal_sign_frame())
                    {
                        builder.picture(frame_key, left, top, clip);
                    }
                }
                // ПОВЕРХ HUD и ДО курсора: оба менеджера иконок создаёт `GameScreen::ctor` (`sub_461C70`) после строк таблицы — они позже в списке детей и рисуются сверху; курсор всё равно последний (`sub_47AB80` живёт в `MenuMgr`).
                if self.shell.game_ended.is_none() {
                    draw_icons(builder, &frame.icons, clip);
                }
            }
        }
    }

    /// Открытый внутриигровой экран и всё, что кладётся поверх его фона.
    fn draw_open_screen(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        frame: &OverlayFrame,
        name: &str,
        screen: &crate::logic::interface::Screen,
        clip: crate::level::ui::Rect,
    ) {
        // Окно стоит по центру устройства, а всё в ЕГО координатах (портрет, сетки ячеек, вложенные листы журнала) сдвигается на тот же угол. Регионам виджетов сдвиг не нужен: `Screen::from_table` хранит их ОТНОСИТЕЛЬНО начала листа, `UiBuilder::screen_at`/`Screen::hit_test` прибавляют его сами.
        let (origin_x, origin_y) = screen.origin();
        builder.screen(screen, clip);
        self.draw_screen_portraits(builder, name, screen, (origin_x, origin_y), clip);
        self.draw_journal_sheet(builder, name, (origin_x, origin_y), clip);
        self.draw_slot_layers(builder, frame, name, (origin_x, origin_y), clip);
        // ≙ вторая половина `sub_45C370`: картинка предмета по центру `image_place`, поверх фона окна.
        if name == "DescriptionScreen" {
            if let Some((picture, region)) = &frame.description_picture {
                builder.picture_centered(picture, *region, clip);
            }
        }
    }

    /// Портреты поверх фона окон реплики, инвентаря, биографии и торговли.
    fn draw_screen_portraits(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        name: &str,
        screen: &crate::logic::interface::Screen,
        origin: (i32, i32),
        clip: crate::level::ui::Rect,
    ) {
        let (origin_x, origin_y) = origin;
        // ≙ вторая половина `sub_45EBF0`: `portrait->vt[76](sub_460010(путь))`. Виджет `portrait` объявлен типом `widget` без картинки в таблице, `builder.screen` его не рисует — портрет кладётся сюда ПОВЕРХ фона окна и по центру авторской рамки, как `WidgetImage` оригинала.
        if name == "DialogScreen" {
            if let (Some(window), Some(widget)) = (
                self.say.window.as_ref(),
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
        // ≙ вторая половина `sub_46E0B0`: `hero_portrait` — тип `widget` без картинки, как `portrait` окна реплики выше, рисуется тем же приёмом (без этого портрета не было ни у кого).
        if name == "InventoryScreen" {
            if let (Some(sys_name), Some(widget)) = (
                self.world
                    .selected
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
        // Окна `portrait` (HeroInfoScreen) и `trader` (TradeScreen) объявлены `widget` 110×129 — ВЕРТИКАЛЬНЫЕ, и код оригинала кормит их разговорным портретом `<sys>_talk.tga` (ровно 110×129), как `hero_portrait` инвентаря и окно реплики. Порт не рисовал их вовсе (Static-ветка в `sync_in_game_screens` не срабатывает) — аватарки выходили квадратными. Мониторы отряда НЕ трогать: их файлы 2019 года совпадают с оригиналом байт-в-байт.
        if name == "HeroInfoScreen" {
            if let (Some(sys_name), Some(widget)) = (
                self.world
                    .selected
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
                self.trade
                    .with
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
    }

    /// Лист журнала внутри `JournalScreen`: баннер базы, картинка новости, карты навигации.
    fn draw_journal_sheet(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        name: &str,
        origin: (i32, i32),
        clip: crate::level::ui::Rect,
    ) {
        let (origin_x, origin_y) = origin;
        // `JournalScreen` показывает один из трёх листов внутри себя. Лист журнала — ребёнок журнала, а не `GameScreen` (`sub_46ECB0` кладёт все четыре через `sub_45CDC0`), поэтому едет вместе с ним, а не центрируется сам.
        if name == "JournalScreen" {
            // Страница новостей — четвёртый лист без вкладки.
            let active_sheet = journal_active_sheet(self.ui.screen_page);
            if let Some(sheet) = active_sheet.and_then(|sheet| self.ui.in_game_screens.get(sheet)) {
                builder.screen_at(sheet, origin_x, origin_y, clip);
                // Баннер карточки database (`sub_472150` грузит `<каталог><sys_name>.tga` и центрирует в `image_place`). Виджет — тип `widget` без картинок, рисуется поверх листа, как портрет окна реплики; абсолютный прямоугольник = регион виджета + начало листа + начало окна (как в `screen_at`).
                if let (Some(banner), Some(widget)) =
                    (&self.database.banner, sheet.widget("image_place"))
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
                // ≙ `sub_472560` (показ новости): картинка текущей новости `pictures/interface/JournalScreen/News/<image>.tga` (строка `0x6F2684`) кладётся КОДОМ в `image_place` (в `NewsSheet.txt` картинок нет): загрузка `sub_460010`, SetPicture слот 76, затем ЦЕНТРИРОВАНИЕ по фактическому размеру (GetSize слот 80 + `sub_4BA8C0`) — это делает `picture_centered`. Пустой `image` — рисовать нечего.
                if sheet.name == "NewsSheet" {
                    let news_picture: Option<String> =
                        crate::logic::pol::runtime::peek(|runtime| {
                            let items = runtime.news().items();
                            items
                                .get(self.journal.news_cursor.min(items.len().saturating_sub(1)))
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
                self.draw_navigation_maps(builder, sheet, (origin_x, origin_y), clip);
            }
        }
    }

    /// Локальная карта или карта эпизода на листе навигации.
    fn draw_navigation_maps(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        sheet: &crate::logic::interface::Screen,
        origin: (i32, i32),
        clip: crate::level::ui::Rect,
    ) {
        let (origin_x, origin_y) = origin;
        // Локальная карта вкладки navigation (`sub_472980`, ветка localmap): картинка `Levels/<уровень>.tga` центрируется в `level_map` (`widget` без картинок), точки Flags.txt — маркеры `Flags/<цвет>_n.tga` в координатах картинки {ДАН}. Ветка citymap — карта эпизода `MapEpisode<N>`: фон `map.tga` в `level_map`, ниже метки ИЗВЕСТНЫХ уровней (`sub_4728C0`), текущий подсвечен картинкой `_s` (второе состояние статики). После клика по активной кнопке режима (`usize::MAX`) карта не рисуется.
        if self.ui.screen_page == 2 && self.navigation.mode == 0 {
            let map = self.navigation.map.clone();
            let flags = self.navigation.flags.clone();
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
        if self.ui.screen_page == 2 && self.navigation.mode == 1 {
            let (map_left, map_top) = sheet.origin();
            if let Some(episode_map) = &self.navigation.episode {
                // Фон встаёт по СОБСТВЕННОМУ региону таблицы (`background` = 2,117,447,427 — он и есть область карты), а не по `level_map`: у runtime-диалога эпизода своей геометрии нет.
                let (bl, bt, br, bb) = episode_map.background_region.bounds();
                let bg_rect = [bl + map_left, bt + map_top, br + map_left, bb + map_top];
                builder.picture_centered(&episode_map.background, bg_rect, clip);
                for (level, region, normal, highlighted) in &episode_map.markers {
                    // Известные уровни — `visited_levels` (наполняет на входе `sub_52C870`); незнакомые не рисуются.
                    if !self
                        .navigation
                        .visited_levels
                        .iter()
                        .any(|visited| visited == level)
                    {
                        continue;
                    }
                    // Текущий уровень — `_s`-картинка (`sub_4728C0`: подсветка текущей метки).
                    let picture = if *level == self.level.name && !highlighted.is_empty() {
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

    /// Живые предметы поверх подложек инвентаря и торговли.
    fn draw_slot_layers(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        frame: &OverlayFrame,
        name: &str,
        origin: (i32, i32),
        clip: crate::level::ui::Rect,
    ) {
        let (origin_x, origin_y) = origin;
        // У сетки слотов в `InventoryScreen.txt` своих виджетов нет (фон нарисован УЖЕ с сеткой) — этот слой кладёт живые предметы поверх подложки.
        if name == "InventoryScreen" {
            if let Some(layout) = &frame.inventory_layout {
                draw_inventory_slots(
                    builder,
                    layout,
                    &frame.inventory_variants,
                    self.inventory.held.as_ref(),
                    frame.cursor_point,
                    (origin_x, origin_y),
                    clip,
                );
            }
        }
        // Та же причина: подложка `trade.tga` нарисована со счётчиком и сетками карманов; [`draw_inventory_slots`] не специфична для инвентаря (берёт [`crate::logic::slot_view::SlotLayout`]), ею рисуется и объединённая раскладка этого экрана.
        if name == "TradeScreen" {
            // КАРТИНКА текущего товара. Виджета под неё в `TradeScreen.txt` нет и быть не может: `TradeScreen::ctor` (`sub_488BD0`) создаёт её КОДОМ — `new(0x68)` → `sub_488AD0` с именем `"commodity_item"`, указатель в `TradeScreen+0x5C`. Прямоугольник — РЕГИОН текстового виджета `commodity` (`0x489A2C` ищет его по имени, строка `0x6891D8`); картинка кладётся натуральным размером и ЦЕНТРИРУЕТСЯ: `x0 = l + (r - w - l) / 2`, `y0 = t + (b - h - t) / 2` (`sub_48A130`). Зелёное имя печатается в том же боксе с `right|bottom` — ПОВЕРХ картинки в правом нижнем углу, оттого у короткого имени такой большой регион.
            // ⚠️ Hex-Rays здесь соврал: потерял `this` в `ecx` у `sub_48A130` и показал пять аргументов у шестипараметрической функции (`0x489A79: mov ecx,[edi+0x5c]`).
            if let Some((icon, region)) = &frame.trade_commodity_icon {
                builder.picture_centered(icon, *region, clip);
            }
            if let Some(layout) = &frame.trade_layout {
                draw_inventory_slots(
                    builder,
                    layout,
                    &frame.trade_variants,
                    self.inventory.held.as_ref(),
                    frame.cursor_point,
                    (origin_x, origin_y),
                    clip,
                );
            }
        }
    }

    /// Слои поверх экрана: катсцена, меню, вопросы, окно описания флага.
    fn draw_modals(
        &self,
        builder: &mut crate::level::ui::UiBuilder<'_>,
        clip: crate::level::ui::Rect,
    ) {
        // ≙ `sub_465E40`: `ScriptSceneScreen` добавлен в `GameScreen` на слой 5, поверх всего в списке детей. Его две полосы `Curtain` — единственное, что катсцена кладёт на кадр; мир под ними рисуется (вход вызывает `sub_522560(1)`, а не гасит его, в отличие от занавеса скрытого движения выше).
        self.ui.scene_mode.draw(builder, clip);
        // Внутриигровое меню поверх HUD и любого открытого экрана: это PENDING-форма, рисуется поверх того, что оставила игровая форма, мир остаётся виден вокруг рамки 471×420 (`OptionsScreen` не переопределяет слотов рендера, в отличие от `HiddenMovementScreen`, который чистит в чёрное). Его подтверждение — ещё выше.
        if let Some(options) = self.shell.options.as_ref() {
            options.render_ui(builder, clip);
        }
        if let Some(menu) = self.questions.menu.as_ref() {
            menu.question.render_ui(builder, clip);
        }
        // Вопрос удаления дневника — над журналом (меню закрыто).
        if let Some((question, _)) = self.journal.question.as_ref() {
            question.render_ui(builder, clip);
        }
        // Модальное описание флага: `sub_45DCF0` ставит его НАД журналом (`journal + (238, 124)`); картинка места центрируется в `image_place` (`sub_45EE50` ≙ [`UiBuilder::picture_centered`]).
        if let Some(window) = self.navigation.flag_desc.as_ref() {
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
        // «Выйти на уровень?» — тот же слой, что вопрос меню; вместе они висеть не могут (меню съедает конец хода), порядок между ними значения не имеет.
        if let Some(pending) = self.questions.exit.as_ref() {
            pending.question.render_ui(builder, clip);
        }
        // «Взять %s в команду?» — тот же слой. С «выйти на уровень?» вместе не висит: вопрос вербовки задаётся из акта, а акт не крутится, пока идёт конец хода.
        if let Some(pending) = self.questions.recruit.as_ref() {
            pending.question.render_ui(builder, clip);
        }
        // «Вы желаете отдать предметы?» — тот же слой, рисуется ПОСЛЕДНИМ из вопросов: он может сосуществовать с открытым окном реплики или прилавком (вопрос поднимает кадровая выдача [`Self::pump_bring_deliveries`], пока `SayAct` держит очередь), и игроку нужно мочь ответить. У оригинала форма видима так же: `sub_550A90(qqs_want_give_item)` внутри `sub_629330`.
        if let Some(pending) = self.questions.bring.as_ref() {
            pending.question.render_ui(builder, clip);
        }
        // «Уволить %s?» — тот же слой вопросов.
        if let Some(pending) = self.questions.dismiss.as_ref() {
            pending.question.render_ui(builder, clip);
        }
        // YOLO «извлечение имплантов»: «удалить имплант?» — тот же слой вопросов.
        if let Some(pending) = self.questions.implant.as_ref() {
            pending.question.render_ui(builder, clip);
        }
        // «Помощник» — вложенный модальный цикл над всем остальным.
        self.draw_helper_window(builder, clip);
    }

    /// Подписи над головами при `Tab` ≙ `sub_401950` + слот 21 (`sub_443F20`); арифметика —
    /// [`crate::level::banners`], здесь отбор тел и порядок:
    ///
    /// ```text
    /// for (e in векторе сущностей)                       // порядок расстановки, как у оригинала
    ///     if ( флаг Tab && e+8 && e+585 && e+584 && e+344 != 128 )
    ///         очередь += ( позиция + (0,0,1), подпись(e) )
    /// ```
    ///
    /// ЗРЕНИЯ В ЭТОМ ГЕЙТЕ НЕТ (замер владельца: «за трамваем стоит Эмили, и она тоже подсвечена»):
    /// `e+585` — «тело есть на карте и его рисуют»; единственный сеттер `sub_548450` (`0x548450`),
    /// все одиннадцать вызывающих — появление/исчезновение: ctor `GraphEntity` (`sub_545650`)
    /// ставит `1`, деспавн (`sub_597C10`/`sub_597C80`) — `0`, стратегии смерти (`sub_582180`
    /// человек, `sub_5823E0` торговец, `sub_5824F0` техника) — снова `1` (труп рисуется), маркеры
    /// отложенной расстановки — `0`; из видимости записей нет. `e+584` — «в кадре»
    /// (`sub_4AF970(e+532) != 1`): [`crate::level::banners::project`] отказывает по тем же
    /// границам, что `sub_4979C0`. `e+344 != 128` — не восьмая строка матрицы
    /// ([`crate::model::species::Action::Death`]): над трупом подписи нет. `e+8` — `Banner` создан
    /// (ctor `GraphEntity` взводит `*(this+7) = 127`): у порта строится на месте, остаётся «пустое
    /// имя не рисуется». У порта первые два гейта — [`PopulationPlacement::is_gone`](crate::logic::placement::PopulationPlacement::is_gone), третий —
    /// проекция. ⚠️ Предел очереди оригинала — [`crate::level::banners::QUEUE_LIMIT`], на 129-й
    /// исключение; порт перестаёт добавлять.
    #[must_use]
    pub(in crate::level::scene) fn banner_overlays(
        &self,
        width: i32,
        height: i32,
    ) -> Vec<(String, u32, i32, i32)> {
        self.banner_overlays_inner(width, height, self.input.pressed.tab)
            .into_iter()
            .map(|(_, name, colour, x, y)| (name, colour, x, y))
            .collect()
    }

    /// То же, что [`Self::banner_overlays`], но с номером тела у каждой записи и гейтом `Tab` в аргументе — для [`Self::debug_consistency_violations`], которому нужно проверить СОСТОЯНИЕ (труп без подписи) независимо от зажатой клавиши. Отрисовке не видно.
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
        let Some(face) = self.ui.resources.font(banners::FONT) else {
            return Vec::new();
        };
        let view_projection = self
            .rig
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
            // Подпись подписывает ТО, ЧТО НАРИСОВАНО: незамеченного врага в кадре нет, имени над пустым местом быть не может.
            if self.fog_hides_body(index) {
                continue;
            }
            // Подпись едет с ТЕЛОМ: идущее живёт на ходоке, а `placement.position` дописывается лишь по прибытии ({ВЫВ} оригинал вешает баннер на сущность, у неё одно место).
            let position = self
                .entity_world_position(index)
                .unwrap_or(placement.position);
            let point = Vec3::new(
                position[0],
                position[1],
                position[2] + banners::HEIGHT_METRES,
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
