//! Интерфейс: внутриигровые экраны и их синхронизация.

use crate::level::scene::*;

impl GameScene {
    /// Имя, которым сообщение называет носимый предмет: `name` карточки предмета ([`item_common`]), для вариантов без таблицы — `sys_name`.
    #[must_use]
    pub(in crate::level::scene) fn item_label(&self, item: &carried::Carried) -> String {
        item_common(item, &self.level.item_tables)
            .map(|common| common.name.clone())
            .filter(|name| !name.is_empty())
            .or_else(|| item.sys_name().map(str::to_owned))
            .unwrap_or_else(|| format!("{item:?}"))
    }

    /// Живые данные в уже разобранные виджеты внутриигровых экранов, раз в кадр — роль [`crate::level::hud::Hud::sync`] для HUD. У оригинала это экранные контроллеры (`sub_54F7A0` для описания предмета, `HeroInfoScreen::Controller` для биографии).
    pub(in crate::level::scene) fn sync_in_game_screens(&mut self) {
        self.sync_hero_info_screen();
        self.sync_dialog_screen();
        self.sync_description_screen();
        self.sync_inventory_screen();
        self.sync_trade_screen();
        self.sync_journal_screens();
        self.sync_navigation_screen();
        self.sync_database_screen();

        // Подсказка `hot_line` — последний шаг кадрового наполнения журнала (читает курсор и активный лист, [`Self::sync_hot_line`]).
        self.sync_hot_line();
    }

    /// Экран биографии героя: текст и портрет.
    fn sync_hero_info_screen(&mut self) {
        use crate::logic::interface::Body;

        let selected_description = self.world.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            Some(placement.description.clone())
        });
        let selected_sys_name = self.world.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            Some(placement.sys_name.clone())
        });

        // HeroInfoScreen.
        if let Some(screen) = self.ui.in_game_screens.get_mut("HeroInfoScreen") {
            // Биография (textbox).
            let bio = selected_description.clone().unwrap_or_default();
            set_widget_text(screen, "content", bio);

            // Портрет — только если виджет `Static` (поставочная таблица объявляет его `widget`, ветка вряд ли сработает).
            if let Some(sys_name) = &selected_sys_name {
                if let Some(widget) = screen.widget_mut("portrait") {
                    if let Body::Static(art) = &mut widget.body {
                        art.images = vec![crate::level::hud::portrait_path(
                            sys_name,
                            crate::level::hud::PortraitState::Normal,
                        )];
                        art.state = 0;
                    }
                }
            }
        }
    }

    /// Окно реплики: строка и число уже набранных знаков.
    fn sync_dialog_screen(&mut self) {
        // DialogScreen. ≙ `sub_45EBF0` (`0x45EBF0`), первая половина: `content->vt[164](строка)`; вторая (портрет) рисуется в [`Self::interface_overlay`]: виджет `portrait` в `DialogScreen.txt` объявлен типом `widget`, картинки у него НЕТ — ставит код.
        // В текстбокс уходит ВСЯ строка плюс сколько знаков уже набрано: текстбокс `mode=console` (`{ДАН}` `DialogScreen.txt`) = `TextBox::ConsoleStrategy`, набор у неё — ДИАПАЗОН по готовой раскладке (`{ДИЗ}` `sub_4BE3E0`), а не обрезанная строка: иначе раскладка пересчитывается каждый кадр и при `align=wide` текст едет влево ([`crate::logic::say::SayWindow::reveal`]).
        if let Some((line, reveal)) = self
            .say
            .window
            .as_ref()
            .map(|window| (window.line().to_owned(), window.reveal()))
        {
            if let Some(screen) = self.ui.in_game_screens.get_mut("DialogScreen") {
                set_widget_text(screen, crate::logic::say::CONTENT_WIDGET, line);
                if let Some(crate::logic::interface::Body::TextBox(box_)) = screen
                    .widget_mut(crate::logic::say::CONTENT_WIDGET)
                    .map(|widget| &mut widget.body)
                {
                    box_.reveal = Some(reveal);
                }
            }
        }
    }

    /// Карточка предмета для `DescriptionScreen`: `DescDlg` (`sub_54F8F0`) читает название, описание и две колонки «подпись — значение» из ПРЕДМЕТА, который ей передал открыватель ([`Self::open_description_of`]); состав колонок по классам — [`crate::logic::item_card::item_card`].
    fn sync_description_screen(&mut self) {
        // Характеристика и предмет взаимоисключающие: ПКМ по названию ставит только текст
        // `traits_desc.<имя>.desc` ([`Self::open_trait_description`]), карточка предмета — имя,
        // описание и колонки ([`crate::logic::item_card::item_card`]).
        let trait_text = self.ui.description_trait.clone();
        let card = if trait_text.is_some() {
            None
        } else {
            self.ui.description_item.as_ref().and_then(|item| {
                crate::logic::item_card::item_card(
                    item,
                    &self.level.item_tables,
                    &self.level.strings,
                    &self.level.unit_inv_extra(),
                )
            })
        };
        if let Some(screen) = self.ui.in_game_screens.get_mut("DescriptionScreen") {
            if let Some(text) = trait_text {
                // Заголовка и колонок у описания характеристики нет: оригинал показывает ровно
                // текст `traits_desc.<имя>.desc`. Пустые строки — не выдуманная подпись.
                set_widget_text(screen, "name", String::new());
                set_widget_text(screen, "text", text);
                set_widget_text(screen, "left", String::new());
                set_widget_text(screen, "right", String::new());
                return;
            }
            let (name, description, left, right) = match card {
                Some(card) => {
                    let (left, right) = item_card_columns(&card.rows);
                    (card.name, card.description, left, right)
                }
                None => (String::new(), String::new(), String::new(), String::new()),
            };
            set_widget_text(screen, "name", name);
            set_widget_text(screen, "text", description);
            set_widget_text(screen, "left", left);
            set_widget_text(screen, "right", right);
        }
    }

    /// Картинка предмета и квадрат `image_place` окна описания (абсолютные пиксели): `sub_45C370` кладёт картинку `pictures/interface/inventory/<item_shader>.tga` по центру этого квадрата. `None` — окно закрыто или у предмета нет картинки.
    #[must_use]
    pub(in crate::level::scene) fn description_picture(
        &self,
    ) -> Option<(String, crate::level::ui::Rect)> {
        if self.ui.screens.current() != crate::logic::screens::GameScreenState::Description {
            return None;
        }
        // У описания характеристики картинки нет: она приходит только с карточкой предмета.
        if self.ui.description_trait.is_some() {
            return None;
        }
        let item = self.ui.description_item.as_ref()?;
        let card = crate::logic::item_card::item_card(
            item,
            &self.level.item_tables,
            &self.level.strings,
            &self.level.unit_inv_extra(),
        )?;
        let picture = card.picture?;
        let screen = self.ui.in_game_screens.get("DescriptionScreen")?;
        let (left, top, right, bottom) = screen.widget("image_place")?.region.bounds();
        let (origin_x, origin_y) = screen.origin();
        Some((
            picture,
            [
                left + origin_x,
                top + origin_y,
                right + origin_x,
                bottom + origin_y,
            ],
        ))
    }

    /// Лист персонажа: деньги, очки хода, характеристики, сопротивления, вес.
    fn sync_inventory_screen(&mut self) {
        // InventoryScreen. Виджет `money` — деньги ОТРЯДА, один глобальный счётчик (`dword_70FBAC`, геттер `sub_52BCE0`), а не кошелёк бойца: оттого `money`, а не `<имя>_money`. Стартовое значение `dword_703F60` = 100; стартовый текст `0` в таблице — плейсхолдер до первого апдейта, не локализация.
        let money = self.trade.purse.amount();
        // Экран героя (`InventoryScreen.txt` — лист персонажа с `move`, `moral`, `weight` и семью характеристиками) ≙ `sub_46D580`: вне боя ТЕКУЩИЕ очки действия маскируются, максимум остаётся ([`crate::level::hud::hero_move_text`]: разбор и обе строки формата).
        // Оба числа — оттуда же, откуда строка монитора ([`Self::hud_state`]): живой баланс `current_mp` и `turn_start_mp` снаряжения.
        let hero_move = self.world.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            let max_mp = placement
                .movement
                .as_ref()
                .map_or(0, |movement| movement.turn_start_mp);
            Some((placement.current_mp.unwrap_or(0), max_mp))
        });
        let in_combat = self.world.combat.current;
        // Вес листа персонажа — по ЖИВОМУ инвентарю и живым каналам (читатель оригинала ходит по каналу веса, не по снимку): пересчёт до чтения.
        if let Some(index) = self.world.selected {
            if self.ui.screens.current_name() == Some("InventoryScreen") {
                self.refresh_movement_of(index);
            }
        }
        // «Характеристики 0/0, подпись Hero Name» (замер владельца): лист персонажа не наполнялся ничем, кроме денег и очков хода — восемь чисел ЛЕВОЙ колонки, три сопротивления, вес и имя оставались авторскими плейсхолдерами таблицы.
        let hero_sheet = self.world.selected.and_then(|index| self.try_body(index));
        let selected_display_name = hero_sheet.map(|placement| placement.display_name.clone());
        let hero_name = selected_display_name.clone();
        // `hero_rank` ≙ `sub_58AD60`: `*sub_5842D0() + 12 * [блок A + 0]` выделенного (`{ПСК 0x58AD60}` — снимок `+128`, его ставит `sub_46D580`), имя звания из `scripts/ranks.txt` ([`crate::logic::ranks`]).
        let hero_rank = self.world.selected.map(|index| self.rank_name_of(index));
        let hero_traits = hero_sheet.map(hero_trait_values);
        // Правая колонка (`maxstrength`…`maxhealth`), остаток очков и временные прибавки leveluper'а снимаются тем же «read first, write back»: показ ≙ `sub_589D00`/`sub_589BE0` (геттер + временная) и `sub_589CC0` (free − сумма временных).
        let leveluper_temps = self.inventory.leveluper_temps;
        let hero_max_traits = hero_sheet.map(hero_max_trait_values);
        let hero_free_points = hero_sheet
            .and_then(|placement| placement.experience)
            .map(|experience| experience.free_points);
        let hero_resistances = hero_sheet.map(|placement| placement.resistances);
        // `experience`/`level`/`next_level`/`moral` ≙ `sub_46D580` над снимком `sub_58AD60`: опыт `+0x14`, уровень `+0x10` плюс один (`sub_5164E0 + 1`), порог следующего — `levelups[уровень + 1]` через `sub_58A440` (отрицательный — `if_max_next_level`), мораль `%0.3d/%0.3d`. {ДИЗ}
        let hero_progress =
            hero_sheet
                .and_then(|placement| placement.experience)
                .map(|experience| {
                    let next = self
                        .level
                        .level_thresholds
                        .threshold_at(experience.level + 1);
                    let next_text = if next >= 0 {
                        next.to_string()
                    } else {
                        self.level.strings.get("if_max_next_level").to_owned()
                    };
                    (
                        experience.exp.to_string(),
                        (experience.level + 1).to_string(),
                        next_text,
                        crate::level::hud::hero_moral_text(
                            experience.morale,
                            experience.morale_max,
                        ),
                    )
                });
        let hero_weight = hero_sheet
            .and_then(|placement| placement.movement.as_ref())
            .map(|movement| (movement.carried_weight, movement.max_weight));
        let leveluper_buttons = self.leveluper_button_visibility();
        if let Some(screen) = self.ui.in_game_screens.get_mut("InventoryScreen") {
            set_widget_text(screen, "money", money.to_string());
            // Кнопки `<имя>_flash_plus`/`_flash_minus` ≙ `sub_58B1B0` через `sub_46E2A0` (слот 17 виджета — видимость).
            if let Some((plus, minus)) = leveluper_buttons {
                for (index, trait_name) in HERO_TRAIT_WIDGETS.iter().enumerate() {
                    for (suffix, visible) in [("plus", plus[index]), ("minus", minus[index])] {
                        if let Some(widget) =
                            screen.widget_mut(&format!("{trait_name}_flash_{suffix}"))
                        {
                            widget.visible = visible;
                        }
                    }
                }
            }
            if let Some((current_mp, max_mp)) = hero_move {
                set_hero_move(screen, current_mp, max_mp, in_combat);
            }
            // ≙ `sub_46E0B0` (`0x46E0B0`), первая половина: `findWidget("hero_name")->setText` получает `sub_52B5B0(данные персонажа)` — поле `+16`, ОТОБРАЖАЕМОЕ имя, а не `sys_name` (`+4`, он уходит в путь портрета второй половиной той же функции). {ДИЗ}
            if let Some(name) = hero_name {
                set_widget_text(screen, "hero_name", name);
            }
            if let Some(rank) = hero_rank {
                set_widget_text(screen, "hero_rank", rank);
            }
            // ≙ `sub_46D580`, поля `a2[6]`..`a2[12]` и `a2[18]` ([`hero_trait_values`]): каждое число — геттер канала A (`sub_589D00`) ПЛЮС временная прибавка leveluper'а; до применения (`589840`) растёт только показ.
            if let Some(traits) = hero_traits {
                for (index, (widget, value)) in HERO_TRAIT_WIDGETS.iter().zip(traits).enumerate() {
                    if let Some(value) = value {
                        set_widget_text(
                            screen,
                            widget,
                            (value + leveluper_temps[index]).to_string(),
                        );
                    }
                }
            }
            // Правая колонка ≙ слот 4 (`sub_589BE0` = блок B + временная), те же восемь позиций с приставкой `max`; источник — [`hero_max_trait_values`].
            if let Some(max_traits) = hero_max_traits {
                for (index, (widget, value)) in
                    HERO_MAX_TRAIT_WIDGETS.iter().zip(max_traits).enumerate()
                {
                    if let Some(value) = value {
                        set_widget_text(
                            screen,
                            widget,
                            (value + leveluper_temps[index]).to_string(),
                        );
                    }
                }
            }
            if let Some((experience, level, next_level, moral)) = hero_progress {
                set_widget_text(screen, "experience", experience);
                set_widget_text(screen, "level", level);
                set_widget_text(screen, "next_level", next_level);
                set_widget_text(screen, "moral", moral);
            }
            // ≙ `sub_589CC0`: остаток = свободные очки минус сумма временных. Клетка с авторским плейсхолдером `0` и у героя без опыта: `None` не пишет ничего.
            if let Some(free) = hero_free_points {
                set_widget_text(
                    screen,
                    "level_up_points",
                    crate::logic::levelup::free_points(free, &leveluper_temps).to_string(),
                );
            }
            // ≙ `sub_46D580`: три сопротивления форматом `"%0.2d%%"` (`0x46D9xx`, поля `a2[13]`/`a2[14]`/`a2[15]` — удар/огонь/электричество именно в этом порядке).
            if let Some(resistances) = hero_resistances {
                for (widget, value) in [
                    ("shock_res", resistances.shock),
                    ("fire_res", resistances.flame),
                    ("electric_res", resistances.electric),
                ] {
                    set_widget_text(screen, widget, format!("{}%", printf_0_2d(value)));
                }
            }
            // ≙ `sub_46D580`: вес — формат `"%0.2d/%0.2d"` из `a2[22]`/`a2[23]`; числа те же, что у экрана торговли ([`Self::sync_in_game_screens`], блок `TradeScreen`), два экрана не разойдутся.
            if let Some((carried, max)) = hero_weight {
                set_widget_text(
                    screen,
                    "weight",
                    format!(
                        "{}/{}",
                        printf_0_2d(carried.round() as i32),
                        printf_0_2d(max.round() as i32)
                    ),
                );
            }
        }
    }

    /// Экран торговли: цены, количество, вес, портрет торговца.
    fn sync_trade_screen(&mut self) {
        use crate::logic::interface::Body;

        let money = self.trade.purse.amount();
        let selected_display_name = self
            .world
            .selected
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.display_name.clone());
        // `hero_rank` ≙ `sub_48A330(экран, 3, …)` из `sub_587CC0`/`sub_587FB0`: имя звания героя, чьи вещи показаны (`sub_5166A0` его тела), а не игрока.
        let selected_rank = self.world.selected.map(|index| self.rank_name_of(index));
        // TradeScreen. Строка [`TRADE_TABS`]`[`[`UiRoot::screen_page`]`]`, которую подсвечивает вкладка, и что она стоит — читается один раз, как все блоки выше. Выделяется НАСТОЯЩИЙ экземпляр полки торговца ([`Self::trade_selected_item`]): цена считается на том, на котором исполнится покупка.
        let trade_item = self.trade_selected_item().cloned();
        let trader_info = self.trade_partner_info().cloned();
        let trade_partner_sys_name = self
            .trade_partner()
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.sys_name.clone());
        // `cost` — цена ПОКУПКИ ([`crate::logic::trade::buy_price`]) выделенного товара, а не то, что за него дал бы прилавок.
        let cost = match (&trader_info, &trade_item) {
            (Some(trader), Some(item)) => {
                crate::logic::trade::buy_price(trader, item, &self.level.item_tables)
            }
            _ => 0,
        };
        // `sale_cost` — Σ `sell_price` по содержимому `S_TRADE` (`sub_5875E0`), не константа: [`crate::logic::trade::sell_price`] зовётся на каждый предмет, как [`crate::logic::trade::sell_all`] при нажатии [`Self::trade_sell`], так что числа не разойдутся.
        let sale_cost = trader_info.as_ref().map_or(0, |trader| {
            self.trade
                .counter
                .iter()
                .map(|lot| {
                    crate::logic::trade::sell_price(trader, &lot.item, &self.level.item_tables)
                })
                .sum::<i32>()
        });
        let commodity = trade_item
            .as_ref()
            .and_then(|item| item_common(item, &self.level.item_tables))
            .map_or(String::new(), |common| common.name.clone());
        // `buy_rank` ≙ `sub_588CB0` → `sub_489950`: имя звания, которого требует товар (`ranks.txt[min_rank]`, тот же `*sub_5842D0() + 12 * n`, что у `hero_rank`); без товара пусто.
        let buy_rank = trade_item.as_ref().map_or(String::new(), |item| {
            let min_rank = item_min_rank(item, &self.level.item_tables);
            self.rank_table()
                .map(|table| table.name(min_rank).to_owned())
                .unwrap_or_default()
        });
        let item_description = trade_item
            .as_ref()
            .and_then(|item| item_common(item, &self.level.item_tables))
            .map_or(String::new(), |common| common.description.clone());
        // «Сколько в наличии» = число ЭКЗЕМПЛЯРОВ товара на полке торговца: полка не сворачивает одинаковые предметы в счётчик, как не сворачивал их прилавок `sub_53F8A0` оригинала.
        let quantity = trade_item.as_ref().map_or(0, |item| {
            self.trade_partner()
                .and_then(|trader| self.body_stock(trader))
                .map_or(0, |stock| {
                    stock
                        .iter()
                        .filter(|candidate| candidate.sys_name() == item.sys_name())
                        .count()
                })
        });
        // Вес отряда carried/max: пересчитывается по ЖИВОМУ инвентарю перед показом (`refresh_movement_of` — читатель оригинала ходит по каналу веса), покупка не оставляет цифру протухшей.
        if let Some(index) = self.world.selected {
            if self.ui.screens.current_name() == Some("TradeScreen") {
                self.refresh_movement_of(index);
            }
        }
        let weight_text = self.world.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            let movement = placement.movement.as_ref()?;
            Some(format!(
                "{:.0}/{:.0}",
                movement.carried_weight, movement.max_weight
            ))
        });
        if let Some(screen) = self.ui.in_game_screens.get_mut("TradeScreen") {
            set_widget_text(screen, "commodity", commodity);
            set_widget_text(screen, "quantity", quantity.to_string());
            set_widget_text(screen, "cost", cost.to_string());
            set_widget_text(screen, "description", item_description);
            set_widget_text(screen, "buy_rank", buy_rank);
            set_widget_text(screen, "sale_cost", sale_cost.to_string());
            // `hero_money` — кошелёк ОТРЯДА, тот же единственный счётчик, что уже показывает виджет `money` у `InventoryScreen` (комментарий к этому полю выше).
            set_widget_text(screen, "hero_money", money.to_string());
            // `hero_name` ≙ `sub_48A330`, то же `sub_52B5B0` (поле `+16`), что и у листа персонажа: ОТОБРАЖАЕМОЕ имя ([`PopulationPlacement::display_name`]; локализованное имя переживает загрузку).
            set_widget_text(
                screen,
                "hero_name",
                selected_display_name.clone().unwrap_or_default(),
            );
            if let Some(rank) = &selected_rank {
                set_widget_text(screen, "hero_rank", rank.clone());
            }
            if let Some(text) = weight_text {
                set_widget_text(screen, "weight", text);
            }
            // `trader` в `TradeScreen.txt` объявлен `widget`, а не `static`: та же ветка и та же оговорка, что у `portrait` в `HeroInfoScreen` выше, и срабатывать она вряд ли будет по той же причине.
            if let Some(sys_name) = &trade_partner_sys_name {
                if let Some(widget) = screen.widget_mut("trader") {
                    if let Body::Static(art) = &mut widget.body {
                        art.images = vec![crate::level::hud::portrait_path(
                            sys_name,
                            crate::level::hud::PortraitState::Normal,
                        )];
                        art.state = 0;
                    }
                }
            }
        }
    }

    /// Дневник, новости и индикаторы «прочитанности» листов журнала.
    fn sync_journal_screens(&mut self) {
        // JournalScreen: байтовое прочтение `sub_593180`/`sub_591CE0` (выводчик `sub_4724D0(node,
        // text, code)`: 0 → `theme_name`, 1 → `theme_number`, 2 → `entry_number`, 3 → `content`)
        // ставило бы ЗАПИСЬ в `theme_name` и заголовок ТЕМЫ в `content`; живой прогон это ОПРОВЕРГ:
        // тело записи — в широком `content`, заголовок темы — в узкой полосе `theme_name` (293px).
        // ОТСТУПЛЕНИЕ: байтовое прочтение требует переразбора. Раскладка порта: заголовок темы →
        // `theme_name`, «тема/всего тем» → `theme_number`, «запись/записей» → `entry_number`, тело
        // → `content`. Хранилище — [`crate::logic::pol::journal::QuestLog`] в `PolRuntime` (пишут
        // `addrec`/`eraserec`; экран читает через `peek`; позицию держит сцена,
        // [`JournalUi::theme`]/[`JournalUi::entry`]). Виджеты ЛИСТА (`JournalSheet`) рисует
        // [`Self::interface_overlay`], тексты обновляются здесь.
        let journal_line = self.journal.diary_line();
        if let Some(screen) = self.ui.in_game_screens.get_mut("JournalSheet") {
            self.journal.fill_sheet(screen, &journal_line);
        }

        // Лист новостей — заголовок канала и текст текущей записи (`5918D0`/`591C00` строят список каналов и ставят текущую новость). Показ ГАСИТ «непрочитано» — только действительно показанную запись, как у дневника выше.
        {
            let news = self.journal.news_line();
            if let Some((channel, text, cursor, image)) = news {
                if let Some(screen) = self.ui.in_game_screens.get_mut("NewsSheet") {
                    set_widget_text(screen, "channel", channel);
                    set_widget_text(screen, "content", text);
                }
                // Картинка новости догружается лениво тем же приёмом, что карта navigation и баннер database: без прогрева `picture_centered` молча рисовал бы пустоту.
                if !image.is_empty() {
                    let picture = format!("pictures/interface/JournalScreen/News/{image}.tga");
                    self.ensure_picture(&picture);
                }
                if self.ui.screens.current_name() == Some("JournalScreen")
                    && self.ui.screen_page == JOURNAL_NEWS_PAGE
                {
                    crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
                        campaign.news_mark_shown(cursor);
                    });
                }
            }
        }

        // Показ темы/записи ГАСИТ бит 0 «непрочитано» — {ДИЗ} `0x593250` (`sub_591CE0`, показ записи) и `0x591DA3` (`sub_593180`, показ темы): `and dword ptr [..], 0FFFFFFFEh`. Им жив индикатор `journal_update` (`sub_58D960` — «есть запись с flag & 1»).
        // Гасится ровно то, что на экране, и только пока вкладка journal открыта: у оригинала гашение в показывателях листа, а не в общем тике.
        if self.ui.screens.current_name() == Some("JournalScreen") && self.ui.screen_page == 1 {
            if let Some((theme_id, entry_id)) = journal_line.shown {
                crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
                    campaign.journal_mark_shown(theme_id, entry_id);
                });
            }
        }

        // JournalScreen: индикаторы разделов ≙ `sub_58CF40` (тик формы, раз в 0.3с) + `sub_470010`: непрочитанный раздел — state 0 (картинка `_n`, СВЕТЛО-зелёная, строчка кликабельна), прочитанный — state 2 (`_p`, тёмно-зелёная, строчка мертва); перекраска только на смене внутри `set_static_state`.
        let [database_unread, journal_unread, navigation_unread] = self.journal_unread_sections();
        let indicators = [
            ("database_update", database_unread),
            ("journal_update", journal_unread),
            ("navigation_update", navigation_unread),
        ];
        if let Some(screen) = self.ui.in_game_screens.get_mut("JournalScreen") {
            for (name, unread) in indicators {
                if let Some(widget) = screen.widget_mut(name) {
                    crate::logic::screens::set_static_state(widget, if unread { 0 } else { 2 });
                }
            }
        }
    }

    /// «Есть непрочитанное» по разделам журнала `[database, journal, navigation]` — slot1 листов формы: database `sub_58D9B0` (какой-то юнит имеет непрочитанную запись), journal `sub_58D960` (запись дневника с flag & 1), navigation `sub_58D9E0` (байт «появилась новая карта»). Общий предикат индикаторов `*_update` и значка журнала HUD (`sub_58D9F0` — «любой из листов»).
    pub(in crate::level::scene) fn journal_unread_sections(&self) -> [bool; 3] {
        let journal =
            crate::logic::pol::runtime::peek(|runtime| runtime.journal().diary().has_unread())
                .unwrap_or(false);
        let database = crate::logic::handbook::UNITS.iter().any(|unit| {
            self.database
                .handbook
                .archive(unit.side)
                .iter(unit.filter, crate::logic::handbook::UNREAD)
                .next()
                .is_some()
        });
        [database, journal, self.navigation.dirty]
    }

    /// Лист навигации: локальная карта, карта эпизода и точки флагов.
    fn sync_navigation_screen(&mut self) {
        // NavigationSheet: локальная карта уровня + точки Flags.txt ≙ `sub_472980` (ветка localmap: картинка `Levels/<уровень>.tga` в `level_map`, подпись в `name`) + маркеры `Levels/Flags/<цвет>_n.tga` по {ДАН} Flags.txt.
        let navigation_map = self.navigation.refresh_local_map(&self.level);
        let navigation_name = self.navigation.sheet_name(&self.level);
        if let Some(screen) = self.ui.in_game_screens.get_mut("NavigationSheet") {
            set_widget_text(screen, "name", navigation_name);
        }
        // Карта эпизода лениво — runtime-диалог `MapEpisode<N>` (`sub_471FB0` строит по `sprintf "MapEpisode%d"`), N = эпизод + 1.
        if self.navigation.episode.is_none() {
            let episode = crate::logic::pol::runtime::peek(|runtime| runtime.registry().episode());
            if let Some(episode) = episode {
                let loaded = EpisodeMap::load(&self.level.assets, episode);
                let pictures: Vec<String> = loaded
                    .as_ref()
                    .map(|map| {
                        let mut pictures = vec![map.background.clone()];
                        for (.., normal, highlighted) in &map.markers {
                            pictures.push(normal.clone());
                            pictures.push(highlighted.clone());
                        }
                        pictures
                    })
                    .unwrap_or_default();
                self.navigation.episode = loaded;
                for picture in &pictures {
                    if !picture.is_empty() {
                        self.ensure_picture(picture);
                    }
                }
            }
        }
        // Картинки догружаются лениво, как баннер database: без этого `picture_centered` молча рисовал бы пустоту.
        self.ensure_picture(&navigation_map);
        let flag_pictures: Vec<String> = self
            .navigation
            .flags
            .iter()
            .map(|flag| flag.picture.clone())
            .collect();
        for picture in &flag_pictures {
            self.ensure_picture(picture);
        }
    }

    /// Лист базы знаний: карточка текущей записи и вкладки.
    fn sync_database_screen(&mut self) {
        // DatabaseSheet (полный журнал: реестр знаний). Карточка текущей записи активного юнита ≙ слот 8 юнита + `sub_472150`; кнопки под-вкладок ≙ `sub_470E40` (погасить пустую — state 2) + `sub_471260` (зажечь активную — state 1).
        // Виджеты пустого архива: name/text пустые, баннера нет (`sub_472150(sheet, nullptr, ...)` + `sub_472440(sheet, byte_6820FC)`). `section` остаётся пустым: ключ `database.<вкладка>` в поставочных данных НЕ резолвится ни в одной таблице (recon-database-sheet.md §3.5) — повторяем промах str_res (пустая строка), текст не выдумываем.
        self.database.ensure_catalog(&self.level);
        let card = self.database.current_card(&self.level);
        let tab_states = self.database.tab_states();
        let banner = card.as_ref().map(|card| card.banner.clone());
        self.database.banner = banner.clone();
        if let Some(banner) = &banner {
            self.ensure_picture(banner);
        }
        if let Some(screen) = self.ui.in_game_screens.get_mut("DatabaseSheet") {
            Database::fill_sheet(screen, card.as_ref(), tab_states);
        }
    }

    /// ≙ `Screens::show` (`sub_4816D0`, `0x4816D0`) как её зовёт игра: поставить внутриигровой экран поверх HUD или снять его через [`GameScreenState::None`](crate::logic::screens::GameScreenState::None). Отказывает состоянию, лист которого не загрузился: недостающий `.txt` не оставит игрока перед пустым окном без пути назад.
    pub(in crate::level::scene) fn open_screen(
        &mut self,
        state: crate::logic::screens::GameScreenState,
    ) {
        use crate::logic::screens::GameScreenState;
        // Любой другой экран отменяет «вернуться под описание»: слот хранит только то, что лежит под ОТКРЫТЫМ окном.
        if state != GameScreenState::Description {
            self.ui.description_return = None;
        }
        // Уход с листа персонажа ПРИМЕНЯЕТ распределение (`58A060`/`58A030` → `58A140(None)` → `58AA00` → `589840`): и Esc, и `back`, и клавиша инвентаря у оригинала идут через `58A140(None)`, чей слот 1 коммитит и обнуляет временные — выдуманного диалога OK/Cancel нет, очки не списываются до этого момента.
        // Смена героя (`prev_hero`/`next_hero`) коммитит в своём обработчике, до [`Self::select`].
        if self.ui.screens.current() == GameScreenState::Inventory
            && state != GameScreenState::Inventory
        {
            self.leveluper_commit();
        }
        if state != GameScreenState::None
            && !state
                .screen_name()
                .is_some_and(|name| self.ui.in_game_screens.contains_key(name))
        {
            // Отказ загрузчика интерфейсного листа — диагностика, только stderr.
            self.tech_note(format!("экран {state:?} не загружен"));
            return;
        }
        // `open`, не `show`: гейты — половина работы открывателя сессии ([`crate::logic::screens::Screens::open`]), и это то, чем модальность в этом движке ЯВЛЯЕТСЯ.
        self.ui.screens.open(state);
        // Таблицы слотов грузятся при ОТКРЫТИИ экрана, не позже. У оригинала загрузчик `InventorySlots.txt`/`TradeSlots.txt` одноразовый, флаг `dword_71120C` (`{ДИЗ 0x589DE0 -> 0x5B1D80 -> 0x5B1DB0}` в глобал `dword_7111F0`), форму листа открыватель создаёт в момент открытия (`{ДИЗ 0x550850 -> 0x589A80 -> ctor 0x5892F0}`);
        // что загрузка сидит на жизни формы, а не в кадровом цикле рисования — ВЫВ (аннотация `0x589DE0` в `kdgame-kdr98.jsonl`: у слота 6 прямых вызывающих нет). Порт наполнял таблицу только в кадровом сборщике, клик раньше первого кадра находил `inventory_layout` пустым и сетка слотов молча не отвечала; загрузка при открытии — не позже оригинала в любом достижимом состоянии.
        match state {
            GameScreenState::Inventory => self.ensure_inventory_slot_table(),
            GameScreenState::Trade => {
                self.ensure_trade_slot_table();
                self.ensure_trader_table();
            }
            // При ПЕРВОМ на уровне открытии журнала лист database выбирает ПЕРВУЮ НЕПУСТУЮ под-вкладку и показывает её текущую запись (`sub_5913A0`, ветка `a2 == 1`). Форма оригинала живёт сессию, поэтому выбор не повторяется ([`Database::activated`]);
            // дальнейшие открытия — `slot2(0)`, «показать как было»: прежний юнит и курсор на месте, текущая запись показывается и гасит «непрочитано».
            GameScreenState::Journal => {
                // `sub_591A70` на КАЖДОЕ нажатие J — «открыть JournalScreen (код 3), затем `slot1(this+4, 4)` БЕЗУСЛОВНО»: код 4 активному sheet-контроллеру = показать лист новостей (NewsSheet при пустом пуле показывает пустой лист; `recon-journal-full` §1).
                // Гейт входа флагом непрочитанности был выдумкой против байтов: после прочитанного пула J открывает НОВОСТИ, а не последнюю вкладку. Статики-вкладки код 4 не трогает (зажатие прежней вкладки переживает J).
                self.ui.screen_page = JOURNAL_NEWS_PAGE;
                if self.database.activated {
                    self.database.refresh_page(&self.level);
                } else {
                    self.database.activated = true;
                    self.database.activate_first_nonempty(&self.level);
                }
            }
            _ => {}
        }
        // Телеметрия headless-прогона: ЭКРАН открылся/закрылся (`None` = plain HUD).
        self.note_trace(
            "screen",
            None,
            None,
            format!("name={}", state.screen_name().unwrap_or("none")),
        );
        // Журнал не сбрасывает страницу: листы формы живут сессию, J открывает ПОСЛЕДНЮЮ ПРОСМОТРЕННУЮ вкладку (`sub_591A70` листы не трогает; DatabaseSheet от конструктора виден при первом открытии, страница порта = 0 с загрузки); закрытие страницу тоже не трогает.
        // Прочие экраны — как было: у TradeScreen persistence не разведана.
        if !matches!(state, GameScreenState::Journal | GameScreenState::None) {
            self.ui.screen_page = 0;
        }
        // `SlotStrategy::Fill` (`sub_5B2190`, `0x5B2190`): ОТКРЫТИЕ экрана раскладывает предметы заново четырьмя проходами по типам, и выровненное руками теряется — воспроизводится, а не «чинится»: координата живёт в объекте вида, который умирает вместе с экраном.
        // Тело `sub_5B2190` прочитано: не вместившееся в сетку падает на землю ([`Self::spill_unfitting_to_ground`]).
        match state {
            GameScreenState::Inventory => {
                self.inventory.cells.clear();
                // `Fill` полки земли сбрасывает её прокрутку (`sub_5B1FA0` → `sub_4869D0`).
                self.inventory.ground_scroll = Default::default();
                self.ensure_inventory_slot_table();
                self.spill_unfitting_to_ground(false);
            }
            GameScreenState::Trade => {
                self.trade.cells.clear();
                self.trade.ground_scroll = Default::default();
                self.spill_unfitting_to_ground(true);
            }
            _ => {}
        }
        // Полка ящика показывается, пока открыт ЕЁ экран. Уход (Esc, любой другой экран) гасит ФЛАГ: у оригинала открыватель получает `StoreBoxGround2` аргументом, и обычный инвентарь по `I` полку ящика не показывает. Остаток ([`InventoryUi::storebox`]) живёт: содержимое ящика не исчезает от закрытия окна, повторное вскрытие покажет его снова.
        if state != GameScreenState::Inventory {
            // Закрытие окна возвращает остаток в полку контейнера: тело-копия живёт дольше экрана, но уровень может смениться раньше следующего вскрытия.
            if let Some(active) = &self.inventory.storebox {
                crate::logic::container_shelves::put(&active.key, active.items.clone());
            }
            self.inventory.storebox_open = false;
        }
        // Вместе с раскладкой умирает и «интерес»: он адресует предмет ПАРОЙ `(группа, номер)` внутри неё, и та пара после перестройки означала бы другой предмет.
        self.inventory.icon_interest.clear();
        // Партнёр живёт, пока открыт ЕГО экран: у оригинала само собой (торговец — аргумент
        // `sub_550E90`, умирает с формой), у порта поле гасится руками (иначе `Esc` и повторное
        // открытие инвентаря показали бы прилавок ушедшего торговца). Окно реплики (`Dialog`) —
        // исключение: форма торговли создаётся ОДИН РАЗ и живёт в слоте держателя (`[ДИЗ
        // 0x550E9A]`: врата `cmp dword [esi+0xC],0` / `jne`; ctor `sub_586EA0` (ShopFormImp,
        // `new(0x40)`) через геттер `sub_5876A0`; `unk_70FDB4` с `dword_70FDB8 & 1` — общий узел
        // геттеров форм, аргумент в ECX не читается); повторное открытие только ДОПОЛНЯЕТ слотом 4
        // (`call [eax+0x10]`, `{a2,a3,a6,a4,a5}` — среди них торговец) и показывает слотом 1 (`call
        // [eax+4]`). Реплика — другая семья: `sub_550FB0` лениво создаёт `dword_70D7B8` (ctor
        // `sub_481690`) и к `70FDB4`/`70FDB8` не обращается (среди пользователей
        // 550490/550850/550960/550B40/550E90/54F5xx/54FDD0 её нет); она накрывает прилавок, но
        // сессию НЕ убивает: экран вернётся ([`Self::finish_say_window`] через `say_screen_before`)
        // с тем же торговцем и полкой (иначе после сдачи квеста полка была бы пуста). Сессия
        // торговли кончается — НЕПРОДАННОЕ возвращается (`587BA0`/`587B70` → `589060(counter)`
        // через owner-slot interface, затем `587CC0(None)` отцепляет бойца); в общую точку смены
        // формы попадают Esc, кнопка и переход на другой экран.
        if state != GameScreenState::Trade && state != GameScreenState::Dialog {
            self.return_unsold_goods();
            self.trade.with = None;
        }
        // `self.inventory.held` намеренно переживает закрытие `InventoryScreen`: курсор `DragDropManager` оригинала — синглтон уровня, а не свойство экрана, который его рисует. Гейтится на `InventoryScreen` только РИСОВАНИЕ удерживаемого предмета; сам предмет остаётся на курсоре, как указатель мыши игрока при любом другом меню.
        if let Some(name) = state.screen_name() {
            eprintln!("kdrport level {}: screen {name} shown", self.level.name);
        }
    }
}

/// Собственная таблица HUD, `Scripts/interface/GameScreen.txt`.
pub(in crate::level::scene) const HUD_SCREEN: &str = "GameScreen";

/// Монитор персоны: `sub_461C70` создаёт шесть (`this+88 .. this+135`).
pub(in crate::level::scene) const MONITOR_SCREEN: &str = "PersonMonitor";

/// `Scripts/interface/VehicleMonitor.txt` — панель взломанной техники (154×66, `right_top`), из которой `sub_461C70` строит ПУЛ `vm0..vm5` (`new(0x6C)` → `sub_4637F0`, раскладка — литерал `off_6F20FC` {ДИЗ 0x461E06..0x461E4F}). Ширина панели известна раскладке иконок константой [`crate::level::enemy_icons::VEHICLE_MONITOR_WIDTH`].
pub(in crate::level::scene) const VEHICLE_MONITOR_SCREEN: &str = "VehicleMonitor";

/// ≙ `GameScreen::MessageWindow` (`this+84`, `sub_463200`): настоящая панель сообщений — вложенный `Dialog` с `textbox` и двумя стрелками скролла. Окно оригинала — справа-снизу (`230,215,630,480`, `link=right_bottom`); слева-снизу `GameScreen/metal`, поэтому прежняя заглушка в левом верхнем углу заменена.
pub(in crate::level::scene) const MESSAGE_SCREEN: &str = "MessageWindow";

/// ≙ собственная таблица занавеса, `Scripts/interface/HiddenMovementScreen.txt` — лист, который читает `sub_473E10`. НЕ в [`IN_GAME_SCREENS`]: игрок такой рамки не открывает, а его два виджета переподвешиваются конструктором, а не рисуются как авторские.
pub(in crate::level::scene) const HIDDEN_MOVEMENT_SCREEN: &str = "HiddenMovementScreen";

/// Пять внутриигровых экранов-рамок по основе [`GameScreenState::screen_name`](crate::logic::screens::GameScreenState::screen_name). Три вкладки `JournalScreen` — отдельные листы (`JournalSheet.txt`, `DatabaseSheet.txt`, `NavigationSheet.txt`), грузятся рядом: вкладки ТРИ, файлов листов четыре — у `NewsSheet` кнопки вкладки нет (`recon-screens.md` §7.4, опровержение 4).
/// `PanicScreen` здесь потому, что утверждение «его нет» оказалось ложным: в KDR-паках он есть — `Data_unpacked/datavz/Scripts/Interface/PanicScreen.txt` в оверлее [`crate::data::vfs`] `kdr_scripts`; одна строка — единственный `content` textbox, `link=center`, шрифт `biggest`, цвет `16777215`, текст `PANIC`, а `sub_550B40` перезаписывает текст именем паникующего тела перед показом.
/// `DialogScreen` — окно реплики: ребёнок `GameScreen` как остальные (`sub_45D0F0` регистрирует имя `off_6F1F84` из конструктора `GameScreen` `sub_461C70`), `sub_4816D0` знает его под кодом 4; без него `say` нечем было показать.
pub(in crate::level::scene) const IN_GAME_SCREENS: &[&str] = &[
    "DialogScreen",
    "InventoryScreen",
    "HeroInfoScreen",
    "DescriptionScreen",
    "JournalScreen",
    "TradeScreen",
    "JournalSheet",
    "DatabaseSheet",
    "NavigationSheet",
    "NewsSheet",
    "PanicScreen",
];
