//! Интерфейс: внутриигровые экраны и их синхронизация.

use crate::level::scene::*;

impl GameScene {
    /// Имя, которым сообщение называет носимый предмет: `name` карточки предмета ([`item_common`]), для вариантов без таблицы — `sys_name`.
    #[must_use]
    pub(in crate::level::scene) fn item_label(&self, item: &carried::Carried) -> String {
        item_common(item, &self.item_tables)
            .map(|common| common.name.clone())
            .filter(|name| !name.is_empty())
            .or_else(|| item.sys_name().map(str::to_owned))
            .unwrap_or_else(|| format!("{item:?}"))
    }

    /// Живые данные в уже разобранные виджеты внутриигровых экранов, раз в кадр — роль [`crate::level::hud::Hud::sync`] для HUD. У оригинала это экранные контроллеры (`sub_54F7A0` для описания предмета, `HeroInfoScreen::Controller` для биографии).
    pub(in crate::level::scene) fn sync_in_game_screens(&mut self) {
        use crate::logic::interface::Body;

        // Данные, заимствующие `&self`, снимаются заранее, чтобы потом взять `&mut self.in_game_screens`.
        let selected_description = self.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            Some(placement.description.clone())
        });
        let selected_sys_name = self.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            Some(placement.sys_name.clone())
        });

        // Данные карточки оружия.
        let weapon_card = self.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            let (weapon, ammo) =
                carried::weapon_in_hands_with_ammo(&placement.inventory, &self.item_tables)?;
            let name = weapon.common.name.clone();
            let description = weapon.common.description.clone();
            let weight = weapon.weight.to_string();
            let basic_cost = weapon.common.basic_cost.to_string();
            // УРОН ОГНЕСТРЕЛА НА ПАТРОНЕ, а не на стволе: по поставочному `weapons.txt` `basic_damage`/`additional_damage` у `amc4` оба `0`, ранящие числа — в строке `ammunition.txt`, с которой он заряжен. Та же ловушка однажды лишила урона весь бой порта («гейт зелёный, оракл согласен, оружие не наносило ничего»):
            // карточка спрашивает патрон ПЕРВЫМ и откатывается на оружие — это нужно холодному оружию без патрона.
            // ⚠️ Пара — НЕ диапазон min-max: `basic_damage` и `additional_damage` несут СВОЙ тип (`basic_damage_type`/`additional_damage_type`), это две составляющие одного удара; `12-18` заявил бы разброс, которого в данных нет.
            let (basic, additional) = ammo
                .filter(|ammo| ammo.basic_damage != 0 || ammo.additional_damage != 0)
                .map_or((weapon.basic_damage, weapon.additional_damage), |ammo| {
                    (ammo.basic_damage, ammo.additional_damage)
                });
            let damage = if additional == 0 {
                basic.to_string()
            } else {
                format!("{basic}+{additional}")
            };
            let ammo_name = ammo.map_or_else(|| "-".to_owned(), |a| a.common.name.clone());
            Some((name, description, weight, basic_cost, damage, ammo_name))
        });

        // HeroInfoScreen.
        if let Some(screen) = self.in_game_screens.get_mut("HeroInfoScreen") {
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

        // DialogScreen. ≙ `sub_45EBF0` (`0x45EBF0`), первая половина: `content->vt[164](строка)`; вторая (портрет) рисуется в [`Self::interface_overlay`]: виджет `portrait` в `DialogScreen.txt` объявлен типом `widget`, картинки у него НЕТ — ставит код.
        // В текстбокс уходит ВСЯ строка плюс сколько знаков уже набрано: текстбокс `mode=console` (`[ДАН]` `DialogScreen.txt`) = `TextBox::ConsoleStrategy`, набор у неё — ДИАПАЗОН по готовой раскладке (`[ДИЗ]` `sub_4BE3E0`), а не обрезанная строка: иначе раскладка пересчитывается каждый кадр и при `align=wide` текст едет влево ([`crate::logic::say::SayWindow::reveal`]).
        if let Some((line, reveal)) = self
            .say_window
            .as_ref()
            .map(|window| (window.line().to_owned(), window.reveal()))
        {
            if let Some(screen) = self.in_game_screens.get_mut("DialogScreen") {
                set_widget_text(screen, crate::logic::say::CONTENT_WIDGET, line);
                if let Some(crate::logic::interface::Body::TextBox(box_)) = screen
                    .widget_mut(crate::logic::say::CONTENT_WIDGET)
                    .map(|widget| &mut widget.body)
                {
                    box_.reveal = Some(reveal);
                }
            }
        }

        // DescriptionScreen.
        if let Some(screen) = self.in_game_screens.get_mut("DescriptionScreen") {
            match weapon_card {
                Some((name, description, weight, basic_cost, damage, ammo_name)) => {
                    set_widget_text(screen, "name", name);
                    set_widget_text(screen, "text", description);

                    // TODO(str_res): подписи зашиты по-русски — ключи `str_res`/`locale2`, откуда их берёт оригинал, ещё не расшифрованы.
                    let pairs = vec![
                        ("Вес".to_owned(), weight),
                        ("Цена".to_owned(), basic_cost),
                        ("Урон".to_owned(), damage),
                        ("Патрон".to_owned(), ammo_name),
                    ];
                    let (left, right) = item_card_columns(&pairs);
                    set_widget_text(screen, "left", left);
                    set_widget_text(screen, "right", right);
                }
                None => {
                    set_widget_text(screen, "name", String::new());
                    set_widget_text(screen, "text", String::new());
                    set_widget_text(screen, "left", String::new());
                    set_widget_text(screen, "right", String::new());
                }
            }
        }

        // InventoryScreen. Виджет `money` — деньги ОТРЯДА, один глобальный счётчик (`dword_70FBAC`, геттер `sub_52BCE0`), а не кошелёк бойца: оттого `money`, а не `<имя>_money`. Стартовое значение `dword_703F60` = 100; стартовый текст `0` в таблице — плейсхолдер до первого апдейта, не локализация.
        let money = self.purse.amount();
        // Экран героя (`InventoryScreen.txt` — лист персонажа с `move`, `moral`, `weight` и семью характеристиками) ≙ `sub_46D580`: вне боя ТЕКУЩИЕ очки действия маскируются, максимум остаётся ([`crate::level::hud::hero_move_text`]: разбор и обе строки формата).
        // Оба числа — оттуда же, откуда строка монитора ([`Self::hud_state`]): живой баланс `current_mp` и `turn_start_mp` снаряжения.
        let hero_move = self.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            let max_mp = placement
                .movement
                .as_ref()
                .map_or(0, |movement| movement.turn_start_mp);
            Some((placement.current_mp.unwrap_or(0), max_mp))
        });
        let in_combat = self.combat_mode;
        // Вес листа персонажа — по ЖИВОМУ инвентарю и живым каналам (читатель оригинала ходит по каналу веса, не по снимку): пересчёт до чтения.
        if let Some(index) = self.selected {
            if self.screens.current_name() == Some("InventoryScreen") {
                self.refresh_movement_of(index);
            }
        }
        // «Характеристики 0/0, подпись Hero Name» (замер владельца): лист персонажа не наполнялся ничем, кроме денег и очков хода — восемь чисел ЛЕВОЙ колонки, три сопротивления, вес и имя оставались авторскими плейсхолдерами таблицы.
        let hero_sheet = self.selected.and_then(|index| self.try_body(index));
        let selected_display_name = hero_sheet.map(|placement| placement.display_name.clone());
        let hero_name = selected_display_name.clone();
        let hero_traits = hero_sheet.map(hero_trait_values);
        // Правая колонка (`maxstrength`…`maxhealth`), остаток очков и временные прибавки leveluper'а снимаются тем же «read first, write back»: показ ≙ `sub_589D00`/`sub_589BE0` (геттер + временная) и `sub_589CC0` (free − сумма временных).
        let leveluper_temps = self.leveluper_temps;
        let hero_max_traits = hero_sheet.map(hero_max_trait_values);
        let hero_free_points = hero_sheet
            .and_then(|placement| placement.experience)
            .map(|experience| experience.free_points);
        let hero_resistances = hero_sheet.map(|placement| placement.resistances);
        let hero_weight = hero_sheet
            .and_then(|placement| placement.movement.as_ref())
            .map(|movement| (movement.carried_weight, movement.max_weight));
        if let Some(screen) = self.in_game_screens.get_mut("InventoryScreen") {
            set_widget_text(screen, "money", money.to_string());
            if let Some((current_mp, max_mp)) = hero_move {
                set_hero_move(screen, current_mp, max_mp, in_combat);
            }
            // ≙ `sub_46E0B0` (`0x46E0B0`), первая половина: `findWidget("hero_name")->setText` получает `sub_52B5B0(данные персонажа)` — поле `+16`, ОТОБРАЖАЕМОЕ имя, а не `sys_name` (`+4`, он уходит в путь портрета второй половиной той же функции). [ДИЗ]
            if let Some(name) = hero_name {
                set_widget_text(screen, "hero_name", name);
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

        // TradeScreen. Строка [`TRADE_TABS`]`[`[`Self::screen_page`]`]`, которую подсвечивает вкладка, и что она стоит — читается один раз, как все блоки выше. Выделяется НАСТОЯЩИЙ экземпляр полки торговца ([`Self::trade_selected_item`]): цена считается на том, на котором исполнится покупка.
        let trade_item = self.trade_selected_item().cloned();
        let trader_info = self.trade_partner_info().cloned();
        let trade_partner_sys_name = self
            .trade_partner()
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.sys_name.clone());
        // `cost` — цена ПОКУПКИ ([`crate::logic::trade::buy_price`]) выделенного товара, а не то, что за него дал бы прилавок.
        let cost = match (&trader_info, &trade_item) {
            (Some(trader), Some(item)) => {
                crate::logic::trade::buy_price(trader, item, &self.item_tables)
            }
            _ => 0,
        };
        // `sale_cost` — Σ `sell_price` по содержимому `S_TRADE` (`sub_5875E0`), не константа: [`crate::logic::trade::sell_price`] зовётся на каждый предмет, как [`crate::logic::trade::sell_all`] при нажатии [`Self::trade_sell`], так что числа не разойдутся.
        let sale_cost = trader_info.as_ref().map_or(0, |trader| {
            self.trade_counter
                .iter()
                .map(|lot| crate::logic::trade::sell_price(trader, &lot.item, &self.item_tables))
                .sum::<i32>()
        });
        let commodity = trade_item
            .as_ref()
            .and_then(|item| item_common(item, &self.item_tables))
            .map_or(String::new(), |common| common.name.clone());
        let item_description = trade_item
            .as_ref()
            .and_then(|item| item_common(item, &self.item_tables))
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
        if let Some(index) = self.selected {
            if self.screens.current_name() == Some("TradeScreen") {
                self.refresh_movement_of(index);
            }
        }
        let weight_text = self.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            let movement = placement.movement.as_ref()?;
            Some(format!(
                "{:.0}/{:.0}",
                movement.carried_weight, movement.max_weight
            ))
        });
        if let Some(screen) = self.in_game_screens.get_mut("TradeScreen") {
            set_widget_text(screen, "commodity", commodity);
            set_widget_text(screen, "quantity", quantity.to_string());
            set_widget_text(screen, "cost", cost.to_string());
            set_widget_text(screen, "description", item_description);
            set_widget_text(screen, "sale_cost", sale_cost.to_string());
            // `hero_money` — the SQUAD's purse, same single counter `InventoryScreen`'s own
            // `money` widget already shows (this method's own comment on that field, just above).
            set_widget_text(screen, "hero_money", money.to_string());
            // `hero_name` ≙ `sub_48A330`, и это то же `sub_52B5B0` (поле `+16`), что и у листа
            // персонажа: ОТОБРАЖАЕМОЕ имя. 2026-08-20: раньше здесь стоял `sys_name` с оговоркой
            // «локализованного имени порт не переживает загрузку» — с вехи E переживает,
            // [`PopulationPlacement::display_name`].
            set_widget_text(
                screen,
                "hero_name",
                selected_display_name.clone().unwrap_or_default(),
            );
            if let Some(text) = weight_text {
                set_widget_text(screen, "weight", text);
            }
            // `trader` — declared `widget`, not `static`, in `TradeScreen.txt`: same branch,
            // same caveat as `HeroInfoScreen`'s `portrait` above, and unlikely to fire for the
            // same reason.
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

        // JournalScreen ---
        // KDR-82, восстановлено 2026-09-21 (живой прогон владельца). Волна J1
        // (разведдок docs/audit/2026-09-19-journal-full-recon.md §5, J-2) поменяла тексты
        // местами по байтовому прочтению `sub_593180`/`sub_591CE0` (выводчик
        // `sub_4724D0(node, text, code)`: 0 → `theme_name`, 1 → `theme_number`,
        // 2 → `entry_number`, 3 → `content`): текст ЗАПИСИ → `theme_name`, заголовок
        // ТЕМЫ → `content`. Живой прогон это чтение ОПРОГВЕРГ: игрок видит ТЕЛО записи
        // в широком окне `content`, а в узкой полосе `theme_name` (293px) — короткий
        // заголовок темы (симптом вернулся бы зеркально: «текст квеста пропал, одни
        // заголовки»). Байтовое прочтение 593180/591CE0 требует переразбора — см.
        // KNOWN_DIVERGENCES.md, раздел KDR-147-хвост.
        // Раскладка порта: заголовок темы → `theme_name`, счётчик «тема/всего
        // тем» → `theme_number`, счётчик «запись/записей в теме» → `entry_number`, тело
        // записи → `content`.
        //
        // Хранилище — [`crate::logic::pol::journal::QuestLog`] в `PolRuntime`, пишут его
        // только скриптовые `addrec`/`eraserec`; экран читает через `peek` — чтение без
        // мутаций, позицию просмотра держит сцена ([`Self::journal_theme`]/[`Self::journal_entry`]).
        // Виджеты ЛИСТА (`JournalSheet`), а не самого экрана: лист рисуется
        // [`Self::interface_overlay`] поверх журнала, но его тексты обновляются здесь,
        // как у каждого другого экрана этого метода.
        let journal_line = crate::logic::pol::runtime::peek(|runtime| {
            let diary = runtime.journal().diary();
            let themes: Vec<_> = diary.themes().collect();
            if themes.is_empty() {
                return (
                    String::new(),
                    "00/00".to_owned(),
                    "00/00".to_owned(),
                    String::new(),
                    None,
                );
            }
            let theme_index = self.journal_theme.min(themes.len() - 1);
            let theme = themes[theme_index];
            let entries: Vec<_> = diary.entries_of(theme.id).collect();
            let entry_text = entries
                .get(self.journal_entry.min(entries.len().saturating_sub(1)))
                .map_or(String::new(), |entry| entry.text.clone());
            let entry_counter = if entries.is_empty() {
                "00/00".to_owned()
            } else {
                format!(
                    "{:02}/{:02}",
                    self.journal_entry.min(entries.len() - 1) + 1,
                    entries.len()
                )
            };
            // Пара на экране — для гашения «непрочитано» (ид `None`, когда записей нет).
            let shown = entries
                .get(self.journal_entry.min(entries.len().saturating_sub(1)))
                .map(|entry| (theme.id, entry.id));
            (
                theme.text.clone(),
                format!("{:02}/{:02}", theme_index + 1, themes.len()),
                entry_counter,
                entry_text,
                shown,
            )
        })
        .unwrap_or_else(|| {
            (
                String::new(),
                "00/00".to_owned(),
                "00/00".to_owned(),
                String::new(),
                None,
            )
        });
        if let Some(screen) = self.in_game_screens.get_mut("JournalSheet") {
            // Заголовок ТЕМЫ — в полосу `theme_name`, ТЕЛО записи — в широкое окно `content`; счётчики при своих текстах (`theme_number` — тема/всего тем, `entry_number` — запись/записей в теме).
            set_widget_text(screen, "theme_name", journal_line.0);
            set_widget_text(screen, "theme_number", journal_line.1);
            set_widget_text(screen, "entry_number", journal_line.2);
            set_widget_text(screen, "content", journal_line.3);
            // (`sub_470CF0`/`sub_470830`) видимость пар «показ ↔ ввод». Режим показа: `theme_edit`/`content_edit`/`ok`/`cancel` спрятаны конструктором (`sub_46F210`) — это меряет `debug_screen_widget_visible`.
            // Режим ввода: показывается ОДИН edit (Header → `theme_edit`, Content → `content_edit`), оба показ-виджета спрятаны, `ok`/`cancel` видны; буфер кладётся в тело edit'а, где его читает `sub_471210`.
            let editor = self.journal_editor;
            let buffer = self.journal_editor_text.clone();
            for widget in ["theme_edit", "content_edit", "ok", "cancel"] {
                let visible = match (editor, widget) {
                    (Some(JournalEditorKind::Header), "theme_edit")
                    | (Some(JournalEditorKind::Content), "content_edit")
                    | (Some(_), "ok" | "cancel") => true,
                    _ => false,
                };
                if let Some(w) = screen.widget_mut(widget) {
                    w.visible = visible;
                }
            }
            if let Some(kind) = editor {
                let edit_widget = match kind {
                    JournalEditorKind::Header => "theme_edit",
                    JournalEditorKind::Content => "content_edit",
                };
                set_widget_text(screen, edit_widget, buffer);
            }
            // Показ-виджеты в режиме ввода спрятаны целиком (`sub_470CF0`), при закрытии редактора возвращаются (`sub_470830`): раньше их прятали, но никто не возвращал — «текст журнала исчезает после закрытия» при любом способе закрытия (ok/Esc/вопрос удаления).
            for widget in ["theme_name", "content"] {
                if let Some(w) = screen.widget_mut(widget) {
                    w.visible = editor.is_none();
                }
            }
        }

        // Лист новостей — заголовок канала и текст текущей записи (`5918D0`/`591C00` строят список каналов и ставят текущую новость). Показ ГАСИТ «непрочитано» — только действительно показанную запись, как у дневника выше.
        {
            let news: Option<(String, String, usize, String)> =
                crate::logic::pol::runtime::peek(|runtime| {
                    let items = runtime.news().items();
                    let cursor = self.news_cursor.min(items.len().saturating_sub(1));
                    items.get(cursor).map(|item| {
                        (
                            item.channel.clone(),
                            item.text.clone(),
                            cursor,
                            item.image.clone(),
                        )
                    })
                })
                .flatten();
            if let Some((channel, text, cursor, image)) = news {
                if let Some(screen) = self.in_game_screens.get_mut("NewsSheet") {
                    set_widget_text(screen, "channel", channel);
                    set_widget_text(screen, "content", text);
                }
                // Картинка новости догружается лениво тем же приёмом, что карта navigation и баннер database: без прогрева `picture_centered` молча рисовал бы пустоту.
                if !image.is_empty() {
                    let picture = format!("pictures/interface/JournalScreen/News/{image}.tga");
                    self.ensure_picture(&picture);
                }
                if self.screens.current_name() == Some("JournalScreen")
                    && self.screen_page == JOURNAL_NEWS_PAGE
                {
                    crate::logic::pol::runtime::with(&self.assets, |campaign| {
                        campaign.news_mark_shown(cursor);
                    });
                }
            }
        }

        // Показ темы/записи ГАСИТ бит 0 «непрочитано» — [ДИЗ] `0x593250` (`sub_591CE0`, показ записи) и `0x591DA3` (`sub_593180`, показ темы): `and dword ptr [..], 0FFFFFFFEh`. Им жив индикатор `journal_update` (`sub_58D960` — «есть запись с flag & 1»).
        // Гасится ровно то, что на экране, и только пока вкладка journal открыта: у оригинала гашение в показывателях листа, а не в общем тике.
        if self.screens.current_name() == Some("JournalScreen") && self.screen_page == 1 {
            if let Some((theme_id, entry_id)) = journal_line.4 {
                crate::logic::pol::runtime::with(&self.assets, |campaign| {
                    campaign.journal_mark_shown(theme_id, entry_id);
                });
            }
        }

        // JournalScreen: индикаторы «прочитанности» разделов ≙ `sub_58CF40` (тик формы, раз в 0.3с) + `sub_470010`: ЗЕЛЁНЫЙ (state 2, образ _p) — раздел прочитан целиком, тёмный (state 0, _n) — есть непрочитанное; перекраска только на смене внутри `set_static_state`.
        // Предикаты — slot1 листов формы: database `sub_58D9B0` (какой-то юнит имеет непрочитанную запись), journal `sub_58D960` (запись дневника с flag & 1), navigation `sub_58D9E0` (байт «появилась новая карта»).
        let journal_unread =
            crate::logic::pol::runtime::peek(|runtime| runtime.journal().diary().has_unread())
                .unwrap_or(false);
        let database_unread = crate::logic::handbook::UNITS.iter().any(|unit| {
            self.handbook
                .archive(unit.side)
                .iter(unit.filter, crate::logic::handbook::UNREAD)
                .next()
                .is_some()
        });
        let indicators = [
            ("database_update", !database_unread),
            ("journal_update", !journal_unread),
            ("navigation_update", !self.navigation_dirty),
        ];
        if let Some(screen) = self.in_game_screens.get_mut("JournalScreen") {
            for (name, lit) in indicators {
                if let Some(widget) = screen.widget_mut(name) {
                    crate::logic::screens::set_static_state(widget, if lit { 2 } else { 0 });
                }
            }
        }

        // NavigationSheet: локальная карта уровня + точки Flags.txt ≙ `sub_472980` (ветка localmap: картинка `Levels/<уровень>.tga` в `level_map`, подпись в `name`) + маркеры `Levels/Flags/<цвет>_n.tga` по [ДАН] Flags.txt.
        self.ensure_navigation_flags();
        let navigation_map = format!(
            "pictures/interface/JournalScreen/Levels/{}.tga",
            self.level_name
        );
        self.navigation_map = Some(navigation_map.clone());
        self.navigation_flags = self
            .navigation_flag_rows
            .as_ref()
            .map(|rows| {
                rows.iter()
                    .filter(|row| row.level == self.level_name)
                    .map(|row| NavigationFlag {
                        picture: format!(
                            "pictures/interface/JournalScreen/Levels/Flags/{}_n.tga",
                            row.color
                        ),
                        x: row.x,
                        y: row.y,
                        description: row.description.clone(),
                        image: row.image.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        // `sub_472980`, ветки 0/1: localmap — имя и карта ТЕКУЩЕГО уровня; citymap — заголовок ЭПИЗОДА (`sub_470F80`: ключ `str_res` `js_episode<N>` по эпизоду кампании) и альтернативная карта. После клика по активной кнопке режима (`usize::MAX`) имя гаснет — в байтах ветку «снять зажатие» контроллер не вызывает.
        let navigation_name: String = match self.navigation_mode {
            0 => self.level_name.clone(),
            1 => crate::logic::pol::runtime::peek(|runtime| {
                let episode = runtime.registry().episode();
                Some(self.strings.get(&format!("js_episode{episode}")).to_owned())
            })
            .flatten()
            .unwrap_or_default(),
            _ => String::new(),
        };
        if let Some(screen) = self.in_game_screens.get_mut("NavigationSheet") {
            set_widget_text(screen, "name", navigation_name);
        }
        // Карта эпизода лениво — runtime-диалог `MapEpisode<N>` (`sub_471FB0` строит по `sprintf "MapEpisode%d"`), N = эпизод + 1.
        if self.navigation_episode.is_none() {
            let episode = crate::logic::pol::runtime::peek(|runtime| runtime.registry().episode());
            if let Some(episode) = episode {
                let loaded = EpisodeMap::load(&self.assets, episode);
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
                self.navigation_episode = loaded;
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
            .navigation_flags
            .iter()
            .map(|flag| flag.picture.clone())
            .collect();
        for picture in &flag_pictures {
            self.ensure_picture(picture);
        }

        // DatabaseSheet (полный журнал: реестр знаний). Карточка текущей записи активного юнита ≙ слот 8 юнита + `sub_472150`; кнопки под-вкладок ≙ `sub_470E40` (погасить пустую — state 2) + `sub_471260` (зажечь активную — state 1).
        // Виджеты пустого архива: name/text пустые, баннера нет (`sub_472150(sheet, nullptr, ...)` + `sub_472440(sheet, byte_6820FC)`). `section` остаётся пустым: ключ `database.<вкладка>` в поставочных данных НЕ резолвится ни в одной таблице (recon-database-sheet.md §3.5) — повторяем промах str_res (пустая строка), текст не выдумываем.
        self.ensure_handbook_catalog();
        let card = self.database_card();
        let tab_states = self.database_tab_states();
        let banner = card.as_ref().map(|card| card.banner.clone());
        self.database_banner = banner.clone();
        if let Some(banner) = &banner {
            self.ensure_picture(banner);
        }
        if let Some(screen) = self.in_game_screens.get_mut("DatabaseSheet") {
            for (index, unit) in crate::logic::handbook::UNITS.iter().enumerate() {
                if let Some(button) = screen.widget_mut(unit.widget) {
                    button.enabled = tab_states[index] != 2;
                    crate::logic::screens::set_static_state(button, tab_states[index]);
                }
            }
            let empty = DatabaseCard {
                name: String::new(),
                description: String::new(),
                stats: Vec::new(),
                banner: String::new(),
            };
            let card = card.as_ref().unwrap_or(&empty);
            set_widget_text(screen, "name", card.name.clone());
            set_widget_text(screen, "text", card.description.clone());
            // Двухколоночная карточка: подписи выровнены вправо (left), значения влево (right), обе колонки многострочные; подписи — ключи str_res, промах = пустая строка (sub_5230E0).
            let labels: Vec<&str> = card
                .stats
                .iter()
                .map(|(key, _)| self.strings.get(key))
                .collect();
            let values: Vec<&str> = card.stats.iter().map(|(_, value)| value.as_str()).collect();
            set_widget_text(screen, "left", labels.join("\n"));
            set_widget_text(screen, "right", values.join("\n"));
            set_widget_text(screen, "section", String::new());
        }

        // Подсказка `hot_line` — последний шаг кадрового наполнения журнала (читает курсор и активный лист, [`Self::sync_hot_line`]).
        self.sync_hot_line();
    }

    /// ≙ `Screens::show` (`sub_4816D0`, `0x4816D0`) как её зовёт игра: поставить внутриигровой экран поверх HUD или снять его через [`GameScreenState::None`]. Отказывает состоянию, лист которого не загрузился: недостающий `.txt` не оставит игрока перед пустым окном без пути назад.
    pub(in crate::level::scene) fn open_screen(
        &mut self,
        state: crate::logic::screens::GameScreenState,
    ) {
        use crate::logic::screens::GameScreenState;
        // Уход с листа персонажа ПРИМЕНЯЕТ распределение (`58A060`/`58A030` → `58A140(None)` → `58AA00` → `589840`): и Esc, и `back`, и клавиша инвентаря у оригинала идут через `58A140(None)`, чей слот 1 коммитит и обнуляет временные — выдуманного диалога OK/Cancel нет, очки не списываются до этого момента.
        // Смена героя (`prev_hero`/`next_hero`) коммитит в своём обработчике, до [`Self::select`].
        if self.screens.current() == GameScreenState::Inventory
            && state != GameScreenState::Inventory
        {
            self.leveluper_commit();
        }
        if state != GameScreenState::None
            && !state
                .screen_name()
                .is_some_and(|name| self.in_game_screens.contains_key(name))
        {
            // Отказ загрузчика интерфейсного листа — диагностика, только stderr.
            self.tech_note(format!("экран {state:?} не загружен"));
            return;
        }
        // `open`, не `show`: гейты — половина работы открывателя сессии ([`crate::logic::screens::Screens::open`]), и это то, чем модальность в этом движке ЯВЛЯЕТСЯ.
        self.screens.open(state);
        // Таблицы слотов грузятся при ОТКРЫТИИ экрана, не позже. У оригинала загрузчик `InventorySlots.txt`/`TradeSlots.txt` одноразовый, флаг `dword_71120C` (`[ДИЗ 0x589DE0 -> 0x5B1D80 -> 0x5B1DB0]` в глобал `dword_7111F0`), форму листа открыватель создаёт в момент открытия (`[ДИЗ 0x550850 -> 0x589A80 -> ctor 0x5892F0]`);
        // что загрузка сидит на жизни формы, а не в кадровом цикле рисования — ВЫВ (аннотация `0x589DE0` в `kdgame-kdr98.jsonl`: у слота 6 прямых вызывающих нет). Порт наполнял таблицу только в кадровом сборщике, клик раньше первого кадра находил `inventory_layout` пустым и сетка слотов молча не отвечала; загрузка при открытии — не позже оригинала в любом достижимом состоянии.
        match state {
            GameScreenState::Inventory => self.ensure_inventory_slot_table(),
            GameScreenState::Trade => {
                self.ensure_trade_slot_table();
                self.ensure_trader_table();
            }
            // При ПЕРВОМ на уровне открытии журнала лист database выбирает ПЕРВУЮ НЕПУСТУЮ под-вкладку и показывает её текущую запись (`sub_5913A0`, ветка `a2 == 1`). Форма оригинала живёт сессию, поэтому выбор не повторяется ([`Self::database_activated`]);
            // дальнейшие открытия — `slot2(0)`, «показать как было»: прежний юнит и курсор на месте, текущая запись показывается и гасит «непрочитано».
            GameScreenState::Journal => {
                // `sub_591A70` на КАЖДОЕ нажатие J — «открыть JournalScreen (код 3), затем `slot1(this+4, 4)` БЕЗУСЛОВНО»: код 4 активному sheet-контроллеру = показать лист новостей (NewsSheet при пустом пуле показывает пустой лист; `recon-journal-full` §1).
                // Гейт входа флагом непрочитанности был выдумкой против байтов: после прочитанного пула J открывает НОВОСТИ, а не последнюю вкладку. Статики-вкладки код 4 не трогает (зажатие прежней вкладки переживает J).
                self.screen_page = JOURNAL_NEWS_PAGE;
                if self.database_activated {
                    self.database_refresh();
                } else {
                    self.database_activated = true;
                    self.database_activate();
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
            self.screen_page = 0;
        }
        // `SlotStrategy::Fill` (`sub_5B2190`, `0x5B2190`): ОТКРЫТИЕ экрана раскладывает предметы заново четырьмя проходами по типам, и выровненное руками теряется — воспроизводится, а не «чинится»: координата живёт в объекте вида, который умирает вместе с экраном (разведка `plans/2026-08-13-handoff-queue-plan.md` §«Что разведка ИЗМЕНИЛА», п.1).
        // ⚠️ Тело `sub_5B2190` дизассемблером не прочитано — воспроизводится КОНТРАКТ.
        match state {
            GameScreenState::Inventory => self.inventory_cells.clear(),
            GameScreenState::Trade => self.trade_cells.clear(),
            _ => {}
        }
        // Полка ящика показывается, пока открыт ЕЁ экран. Уход (Esc, любой другой экран) гасит ФЛАГ: у оригинала открыватель получает `StoreBoxGround2` аргументом, и обычный инвентарь по `I` полку ящика не показывает. Остаток ([`Self::storebox`]) живёт: содержимое ящика не исчезает от закрытия окна, повторное вскрытие покажет его снова.
        if state != GameScreenState::Inventory {
            self.storebox_open = false;
            // Полка трупа гасится вместе с её экраном — как полка ящика (`UsualGround` окна живёт, пока открыта его форма, `sub_550E90`).
            self.corpse_shelf = None;
        }
        // Вместе с раскладкой умирает и «интерес»: он адресует предмет ПАРОЙ `(группа, номер)` внутри неё, и та пара после перестройки означала бы другой предмет.
        self.icon_interest.clear();
        // Партнёр живёт ровно столько, сколько открыт ЕГО экран. У оригинала это само собой (торговец — аргумент `sub_550E90`, умирает с формой); у порта поле гасится руками, иначе `Esc` и повторное открытие инвентаря показали бы прилавок торговца, от которого игрок ушёл.
        // Окно реплики (`Dialog`) — исключение: форма торговли у оригинала создаётся ОДИН РАЗ и живёт в слоте держателя (`[ДИЗ 0x550E9A]`: врата создания `cmp dword [esi+0xC],0` / `jne`; ctor `sub_586EA0` (ShopFormImp, `new(0x40)`) через геттер `sub_5876A0`;
        // `unk_70FDB4` с флагом `dword_70FDB8 & 1` — общий служебный узел геттеров форм, сам геттер аргумент в ECX не читает). Повторное открытие создание минует: только ДОПОЛНЯЕТ слотом 4 (`call [eax+0x10]`, аргументы `{a2,a3,a6,a4,a5}` — среди них торговец) и показывает слотом 1 (`call [eax+4]`).
        // Окно реплики — из ДРУГОЙ семьи: `sub_550FB0` лениво создаёт свой объект `dword_70D7B8` (ctor `sub_481690`) и во всех 540 байтах тела к `70FDB4`/`70FDB8` не обращается — среди пользователей `70FDB4`/`70FDB8` (550490/550850/550960/550B40/550E90/54F5xx/54FDD0) реплики нет.
        // Реплика накрывает прилавок своим окном, но сессию торговли НЕ убивает: экран вернётся ([`Self::finish_say_window`] через `say_screen_before`) с тем же торговцем и полкой; иначе после сдачи квеста (реплика успеха поверх прилавка) полка оказывалась пуста.
        // (D22/`589060`) Сессия торговли кончается — НЕПРОДАННОЕ возвращается: хвост `587BA0`/`587B70` — `589060(counter)` возвращает исходные экземпляры владельцу через owner-slot interface, затем `587CC0(None)` отцепляет бойца. В общую точку смены формы попадают оба пути (Esc и кнопка) и переход на другой экран; окно реплики сессию не убивает.
        if state != GameScreenState::Trade && state != GameScreenState::Dialog {
            self.return_unsold_goods();
            self.trade_with = None;
        }
        // `self.held_item` намеренно переживает закрытие `InventoryScreen`: курсор `DragDropManager` оригинала — синглтон уровня, а не свойство экрана, который его рисует. Гейтится на `InventoryScreen` только РИСОВАНИЕ удерживаемого предмета; сам предмет остаётся на курсоре, как указатель мыши игрока при любом другом меню.
        if let Some(name) = state.screen_name() {
            eprintln!("kdr level {}: screen {name} shown", self.level_name);
        }
    }
}

/// Собственная таблица HUD, `Scripts/interface/GameScreen.txt`.
pub(in crate::level::scene) const HUD_SCREEN: &str = "GameScreen";

/// Монитор персоны: `sub_461C70` создаёт шесть (`this+88 .. this+135`).
pub(in crate::level::scene) const MONITOR_SCREEN: &str = "PersonMonitor";

/// `Scripts/interface/VehicleMonitor.txt` — панель взломанной техники (154×66, `right_top`), из которой `sub_461C70` строит ПУЛ `vm0..vm5` (`new(0x6C)` → `sub_4637F0`, раскладка — литерал `off_6F20FC` [ДИЗ 0x461E06..0x461E4F]). Ширина панели известна раскладке иконок константой [`crate::level::enemy_icons::VEHICLE_MONITOR_WIDTH`].
pub(in crate::level::scene) const VEHICLE_MONITOR_SCREEN: &str = "VehicleMonitor";

/// ≙ `GameScreen::MessageWindow` (`this+84`, `sub_463200`): настоящая панель сообщений — вложенный `Dialog` с `textbox` и двумя стрелками скролла. Окно оригинала — справа-снизу (`230,215,630,480`, `link=right_bottom`); слева-снизу `GameScreen/metal`, поэтому прежняя заглушка в левом верхнем углу заменена.
pub(in crate::level::scene) const MESSAGE_SCREEN: &str = "MessageWindow";

/// ≙ собственная таблица занавеса, `Scripts/interface/HiddenMovementScreen.txt` — лист, который читает `sub_473E10`. НЕ в [`IN_GAME_SCREENS`]: игрок такой рамки не открывает, а его два виджета переподвешиваются конструктором, а не рисуются как авторские.
pub(in crate::level::scene) const HIDDEN_MOVEMENT_SCREEN: &str = "HiddenMovementScreen";

/// Пять внутриигровых экранов-рамок по основе [`GameScreenState::screen_name`](crate::logic::screens::GameScreenState::screen_name). Три вкладки `JournalScreen` — отдельные листы (`JournalSheet.txt`, `DatabaseSheet.txt`, `NavigationSheet.txt`), грузятся рядом: вкладки ТРИ, файлов листов четыре — у `NewsSheet` кнопки вкладки нет (`recon-screens.md` §7.4, опровержение 4).
/// `PanicScreen` здесь потому, что утверждение «его нет» оказалось ложным: в KDR-паках он есть — `Data_unpacked/datavz/Scripts/Interface/PanicScreen.txt` в оверлее [`crate::shell::assets`] `kdr_scripts`; одна строка — единственный `content` textbox, `link=center`, шрифт `biggest`, цвет `16777215`, текст `PANIC`, а `sub_550B40` перезаписывает текст именем паникующего тела перед показом.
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
