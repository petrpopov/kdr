//! Интерфейс: внутриигровые экраны и их синхронизация.

use crate::level::scene::*;

/// The HUD's own table, `Scripts/interface/GameScreen.txt`.
pub(in crate::level::scene) const HUD_SCREEN: &str = "GameScreen";

/// M8 block 4: the person monitor `sub_461C70` news six of (`this+88 .. this+135`).
pub(in crate::level::scene) const MONITOR_SCREEN: &str = "PersonMonitor";

/// W5c: `Scripts/interface/VehicleMonitor.txt` — панель взломанной техники (154×66,
/// `right_top`), из которой `sub_461C70` строит ПУЛ `vm0..vm5` (`new(0x6C)` → `sub_4637F0`,
/// раскладка — литерал `off_6F20FC` [ДИЗ 0x461E06..0x461E4F]). До W5c порт этот лист не
/// читал вовсе; ширина панели уже была известна раскладке иконок как константа
/// [`crate::level::enemy_icons::VEHICLE_MONITOR_WIDTH`].
pub(in crate::level::scene) const VEHICLE_MONITOR_SCREEN: &str = "VehicleMonitor";

/// M8 block 4 ≙ `GameScreen::MessageWindow` (`this+84`, `sub_463200`): the real message pane, a
/// nested `Dialog` of its own with a `textbox` and two scroll arrows.
///
/// This REPLACES M8.3's stand-in, which drew the lines as bare text in the TOP-LEFT corner
/// because the bottom-left is `GameScreen/metal`'s. The original's window is bottom-RIGHT
/// (`230,215,630,480`, `link=right_bottom`) and that is where it is now.
pub(in crate::level::scene) const MESSAGE_SCREEN: &str = "MessageWindow";

/// M8 block 9 ≙ the curtain's own table, `Scripts/interface/HiddenMovementScreen.txt` — the sheet
/// `sub_473E10` reads. Deliberately NOT in [`IN_GAME_SCREENS`]: it is not a frame the player opens,
/// and its two widgets are re-parented by the constructor rather than drawn as authored.
pub(in crate::level::scene) const HIDDEN_MOVEMENT_SCREEN: &str = "HiddenMovementScreen";

/// M8 block 4, part B: the five in-game screens this milestone builds as frames, by the stem
/// [`GameScreenState::screen_name`](crate::logic::screens::GameScreenState::screen_name) hands out.
///
/// `JournalScreen`'s three tabs are separate sheets of their own (`JournalSheet.txt`,
/// `DatabaseSheet.txt`, `NavigationSheet.txt`) and are loaded alongside it — the recon report is
/// explicit that there are THREE tabs and four sheet files, `NewsSheet` having no tab button at
/// all (`docs/audit/m8/recon-screens.md` §7.4, refutation 4).
/// `PanicScreen` is here because the claim that it is missing turned out to be false.
/// `HANDOFF.md` had `FormMgr::enter_panic` blocked on "there is no `PanicScreen.txt` in the KDR
/// packs — first find out what KDR replaces it with". There is one:
/// `Data_unpacked/datavz/Scripts/Interface/PanicScreen.txt`, in the overlay
/// [`crate::shell::assets`] already mounts under `kdr_scripts`. It is one line long — a single
/// `content` textbox, `link=center`, font `biggest`, colour `16777215`, text `PANIC` — and
/// `sub_550B40` overwrites that text with the panicking body's own before showing it.
/// **E1 добавила сюда `DialogScreen`** — окно реплики. Оно ребёнок `GameScreen` ровно так же,
/// как остальные (`sub_45D0F0` регистрирует имя `off_6F1F84` из конструктора `GameScreen`
/// `sub_461C70`), и `sub_4816D0` знает его под кодом 4. До E1 порт его не грузил, и `say` было
/// нечем показать.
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

impl GameScene {
    /// The name a message calls one carried item by: the item card's own `name`
    /// ([`item_common`]), falling back to the `sys_name` for the variants no table backs.
    #[must_use]
    pub(in crate::level::scene) fn item_label(&self, item: &carried::Carried) -> String {
        item_common(item, &self.item_tables)
            .map(|common| common.name.clone())
            .filter(|name| !name.is_empty())
            .or_else(|| item.sys_name().map(str::to_owned))
            .unwrap_or_else(|| format!("{item:?}"))
    }

    /// Live data into already-parsed in-game screen widgets, once per frame — the same role
    /// [`crate::level::hud::Hud::sync`] plays for the HUD. In the original this is done by
    /// screen controllers (`sub_54F7A0` for the item description, `HeroInfoScreen::Controller`
    /// for the biography).
    pub(in crate::level::scene) fn sync_in_game_screens(&mut self) {
        use crate::logic::interface::Body;

        // Snapshot data that borrows `&self` so we can later take `&mut self.in_game_screens`.
        let selected_description = self.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            Some(placement.description.clone())
        });
        let selected_sys_name = self.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            Some(placement.sys_name.clone())
        });

        // Weapon card data.
        let weapon_card = self.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            let (weapon, ammo) =
                carried::weapon_in_hands_with_ammo(&placement.inventory, &self.item_tables)?;
            let name = weapon.common.name.clone();
            let description = weapon.common.description.clone();
            let weight = weapon.weight.to_string();
            let basic_cost = weapon.common.basic_cost.to_string();
            // A FIREARM'S DAMAGE IS ON THE CARTRIDGE, not on the gun. Measured on the shipped
            // `weapons.txt`: `amc4`'s own `basic_damage`/`additional_damage` are both `0`, and the
            // numbers that hurt live in the `ammunition.txt` row it is loaded with. This is the
            // same trap that once made the port's whole combat do no damage at all
            // (`HANDOFF.md`'s "gate was green, the oracle agreed, and the weapon dealt nothing"),
            // so the card asks the cartridge FIRST and only falls back to the weapon — which is
            // what a melee weapon, carrying no cartridge, needs.
            //
            // ⚠️ The pair is NOT a min-max range either: `basic_damage` and `additional_damage`
            // each carry their OWN type (`basic_damage_type`/`additional_damage_type`), so they
            // are two components of one hit. `12-18` would state a spread this data does not have.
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

        // --- HeroInfoScreen ---
        if let Some(screen) = self.in_game_screens.get_mut("HeroInfoScreen") {
            // Biography textbox.
            let bio = selected_description.clone().unwrap_or_default();
            set_widget_text(screen, "content", bio);

            // Portrait — only if the widget is a `Static` (the shipped table declares it as
            // `widget`, so this branch is unlikely to fire; documented as such).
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

        // --- DialogScreen (E1) ---
        //
        // ≙ `sub_45EBF0` (`0x45EBF0`), первая половина: `content->vt[164](строка)`. Вторая
        // (портрет) рисуется отдельно, в [`Self::interface_overlay`]: виджет `portrait` объявлен в
        // `DialogScreen.txt` типом `widget`, картинки у него НЕТ — её ставит код.
        // **L8 (переделка 2026-08-19):** в текстбокс уходит ВСЯ строка плюс сколько знаков уже
        // набрано. Текстбокс объявлен `mode=console` (`[ДАН]` `DialogScreen.txt`), а это
        // `TextBox::ConsoleStrategy`, и набор у неё — ДИАПАЗОН по готовой раскладке
        // (`[ДИЗ]` `sub_4BE3E0`), а не обрезанная строка: иначе раскладка пересчитывается каждый
        // кадр и при `align=wide` текст едет влево ([`crate::logic::say::SayWindow::reveal`]).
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

        // --- DescriptionScreen ---
        if let Some(screen) = self.in_game_screens.get_mut("DescriptionScreen") {
            match weapon_card {
                Some((name, description, weight, basic_cost, damage, ammo_name)) => {
                    set_widget_text(screen, "name", name);
                    set_widget_text(screen, "text", description);

                    // TODO(str_res): label strings are hard-coded Russian — the original's
                    // labels come from `str_res`/`locale2` whose keys are not yet decoded.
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

        // --- InventoryScreen ---
        // M8/B3-2: виджет `money` -- деньги ОТРЯДА, один глобальный счётчик на всех
        // (`dword_70FBAC`, геттер `sub_52BCE0`), а не кошелёк бойца: оттого он и назван `money`,
        // а не `<имя>_money`. Стартовое значение `dword_703F60` = 100. Стартовый текст `0` в
        // таблице -- плейсхолдер до первого апдейта, а не локализация.
        let money = self.purse.amount();
        // Экран героя (`InventoryScreen.txt` — тот самый лист персонажа, где `move`, `moral`,
        // `weight` и семь характеристик) ≙ `sub_46D580`: вне боя ТЕКУЩИЕ очки действия
        // маскируются, максимум остаётся. Разбор и обе строки формата —
        // [`crate::level::hud::hero_move_text`].
        //
        // Оба числа берутся ровно оттуда же, откуда их берёт строка монитора
        // ([`Self::hud_state`]): живой баланс `current_mp` и `turn_start_mp` снаряжения.
        let hero_move = self.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            let max_mp = placement
                .movement
                .as_ref()
                .map_or(0, |movement| movement.turn_start_mp);
            Some((placement.current_mp.unwrap_or(0), max_mp))
        });
        let in_combat = self.combat_mode;
        // п.24 аудита: вес листа персонажа — по ЖИВОМУ инвентарю и живым каналам
        // (читатель оригинала ходит по каналу веса, не по снимку): пересчёт до чтения.
        if let Some(index) = self.selected {
            if self.screens.current_name() == Some("InventoryScreen") {
                self.refresh_movement_of(index);
            }
        }
        // 2026-08-20, замер владельца: «характеристики 0/0, подпись Hero Name». Лист персонажа
        // не наполнялся ничем, кроме денег и очков хода — восемь чисел ЛЕВОЙ колонки, три
        // сопротивления, вес и имя оставались авторскими плейсхолдерами таблицы.
        let hero_sheet = self.selected.and_then(|index| self.try_body(index));
        let selected_display_name = hero_sheet.map(|placement| placement.display_name.clone());
        let hero_name = selected_display_name.clone();
        let hero_traits = hero_sheet.map(hero_trait_values);
        // **D21/P5**: правая колонка (`maxstrength`…`maxhealth`), остаток очков и временные
        // прибавки leveluper'а — снимаются тем же «read first, write back» ходом, что и всё
        // вокруг: показ ≙ `sub_589D00`/`sub_589BE0` (геттер + временная) и `sub_589CC0`
        // (free − сумма временных).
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
            // ≙ `sub_46E0B0` (`0x46E0B0`), первая половина: `findWidget("hero_name")->setText`
            // получает `sub_52B5B0(данные персонажа)` — поле `+16`, то есть ОТОБРАЖАЕМОЕ имя, а не
            // `sys_name` (`+4`, оно уходит в путь портрета второй половиной той же функции). [ДИЗ]
            if let Some(name) = hero_name {
                set_widget_text(screen, "hero_name", name);
            }
            // ≙ `sub_46D580`, поля `a2[6]`..`a2[12]` и `a2[18]` — см. [`hero_trait_values`].
            // Каждое число — геттер канала A (`sub_589D00`) ПЛЮС временная прибавка
            // leveluper'а: до применения (`589840`) растёт только показ.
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
            // **D21/P5**: правая колонка ≙ слот 4 (`sub_589BE0` = блок B + временная), те же
            // восемь позиций с приставкой `max`; источник — [`hero_max_trait_values`].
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
            // **D21/P5** ≙ `sub_589CC0`: остаток = свободные очки минус сумма временных.
            // Клетка с авторским плейсхолдером `0` и у героя без опыта: `None` не пишет ничего.
            if let Some(free) = hero_free_points {
                set_widget_text(
                    screen,
                    "level_up_points",
                    crate::logic::levelup::free_points(free, &leveluper_temps).to_string(),
                );
            }
            // ≙ `sub_46D580`: три сопротивления печатаются форматом `"%0.2d%%"` (`0x46D9xx`,
            // поля `a2[13]`/`a2[14]`/`a2[15]` — удар/огонь/электричество именно в этом порядке).
            if let Some(resistances) = hero_resistances {
                for (widget, value) in [
                    ("shock_res", resistances.shock),
                    ("fire_res", resistances.flame),
                    ("electric_res", resistances.electric),
                ] {
                    set_widget_text(screen, widget, format!("{}%", printf_0_2d(value)));
                }
            }
            // ≙ `sub_46D580`: вес — формат `"%0.2d/%0.2d"` из полей `a2[22]`/`a2[23]`. Числа те
            // же, что уже показывает экран торговли ([`Self::sync_in_game_screens`], блок
            // `TradeScreen`), поэтому два экрана не могут разойтись.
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

        // --- TradeScreen ---
        // M8/B3-3: the row [`TRADE_TABS`]`[`[`Self::screen_page`]`]` currently highlights, and
        // what it prices — read here, once, the same "snapshot borrowing `&self`, write back
        // through `&mut self.in_game_screens` after" shape every block above already uses.
        //
        // Выделяется НАСТОЯЩИЙ экземпляр полки торговца
        // ([`Self::trade_selected_item`]) — цена считается на нём же, на котором потом
        // исполнится покупка.
        let trade_item = self.trade_selected_item().cloned();
        let trader_info = self.trade_partner_info().cloned();
        let trade_partner_sys_name = self
            .trade_partner()
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.sys_name.clone());
        // `cost` — the PURCHASE price ([`crate::logic::trade::buy_price`]), per the task brief:
        // "цена ПОКУПКИ выделенного товара", not what the counter would fetch for it.
        let cost = match (&trader_info, &trade_item) {
            (Some(trader), Some(item)) => {
                crate::logic::trade::buy_price(trader, item, &self.item_tables)
            }
            _ => 0,
        };
        // `sale_cost` — Σ `sell_price` over `S_TRADE`'s own contents (`sub_5875E0`), NOT a
        // constant: [`crate::logic::trade::sell_price`] is called once per item, exactly like
        // [`Self::trade_sell`]'s own [`crate::logic::trade::sell_all`] will when the button is
        // pressed, so the two numbers can never disagree.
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
        // «сколько в наличии» = сколько ЭКЗЕМПЛЯРОВ этого товара
        // лежит на полке торговца, — с этой моделью полка не сворачивает одинаковые предметы
        // в счётчик, как не сворачивал их и прилавок `sub_53F8A0` у оригинала.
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
        // M8/B3-3: the squad's own carried/max weight. п.24 аудита: пересчитывается по
        // ЖИВОМУ инвентарю перед показом (`refresh_movement_of` — читатель оригинала ходит
        // по каналу веса; прежняя «load-time snapshot, not recomputed» оговорка снята —
        // покупка больше не оставляет цифру протухшей).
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
            // Раскладка заголовок ТЕМЫ — в полосу `theme_name`, ТЕЛО записи —
            // в широкое окно `content`; счётчики при своих текстах (`theme_number` —
            // тема/всего тем, `entry_number` — запись/записей в теме). Своп J-1
            // снят живым прогоном владельца — см. комментарий выше.
            set_widget_text(screen, "theme_name", journal_line.0);
            set_widget_text(screen, "theme_number", journal_line.1);
            set_widget_text(screen, "entry_number", journal_line.2);
            set_widget_text(screen, "content", journal_line.3);
            // (`sub_470CF0`/`sub_470830`): видимость пар «показ ↔ ввод».
            // Режим показа: `theme_edit`/`content_edit`/`ok`/`cancel` спрятаны конструктором
            // (`sub_46F210`, K-1) — это то, что тест J1 меряет через
            // `debug_screen_widget_visible`. Режим ввода: показывается ОДИН edit (Header →
            // `theme_edit`, Content → `content_edit`), оба показ-виджета спрятаны, `ok`/
            // `cancel` видны; буфер кладётся в тело edit'а, где его читает `sub_471210`.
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
            // Показ-виджеты: в режиме ввода спрятаны целиком (`sub_470CF0`), при
            // закрытии редактора возвращаются (`sub_470830`). Живой баг владельца
            // «текст журнала исчезает после закрытия»: раньше их прятали,
            // но никто не возвращал — спрятанные раз оставались невидимыми навсегда,
            // при любом способе закрытия (ok/Esc/вопрос удаления).
            for widget in ["theme_name", "content"] {
                if let Some(w) = screen.widget_mut(widget) {
                    w.visible = editor.is_none();
                }
            }
        }

        // Лист новостей — заголовок канала и текст текущей записи
        // (`5918D0`/`591C00` строят список каналов и ставят текущую новость). Показ
        // ГАСИТ «непрочитано» — только действительно показанную запись, как у дневника
        // выше (приёмка TD-J02).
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
                // (N-1): картинка новости догружается лениво тем же приёмом,
                // что карта navigation и баннер database выше: без прогрева
                // `picture_centered` молча рисовал бы пустоту.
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

        // Показ темы/записи ГАСИТ бит 0 «непрочитано» — [ДИЗ] `0x593250`
        // (`sub_591CE0`, показ записи) и `0x591DA3` (`sub_593180`, показ темы):
        // `and dword ptr [..], 0FFFFFFFEh`. Ими жив индикатор `journal_update`
        // (`sub_58D960` — «есть запись с flag & 1»). Гасится ровно то, что на экране,
        // и только пока вкладка journal открыта — как у оригинала, где гашение стоит в
        // показывателях листа, а не в общем тике.
        if self.screens.current_name() == Some("JournalScreen") && self.screen_page == 1 {
            if let Some((theme_id, entry_id)) = journal_line.4 {
                crate::logic::pol::runtime::with(&self.assets, |campaign| {
                    campaign.journal_mark_shown(theme_id, entry_id);
                });
            }
        }

        // JournalScreen: индикаторы «прочитанности» разделов ---
        // ≙ `sub_58CF40` (тик формы, раз в 0.3с) + `sub_470010`: ЗЕЛЁНЫЙ (state 2, образ _p)
        // — раздел прочитан целиком, тёмный (state 0, _n) — есть непрочитанное; перекраска
        // только на смене уже внутри `set_static_state`. Предикаты — slot1 листов формы:
        // database `sub_58D9B0` (какой-то юнит имеет непрочитанную запись), journal
        // `sub_58D960` (запись дневника с flag & 1), navigation `sub_58D9E0` (байт
        // «появилась новая карта»).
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

        // NavigationSheet: локальная карта уровня + точки Flags.txt ---
        // ≙ `sub_472980` (ветка localmap: картинка `Levels/<уровень>.tga` в `level_map`,
        // подпись в `name`) + маркеры `Levels/Flags/<цвет>_n.tga` по [ДАН] Flags.txt.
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
        // (`sub_472980`, ветки 0/1): localmap — имя и карта ТЕКУЩЕГО уровня;
        // citymap — заголовок ЭПИЗОДА (`sub_470F80`: ключ `str_res` `js_episode<N>` по
        // эпизоду кампании) и альтернативная карта. После клика по активной кнопке режима
        // (`usize::MAX`) имя гаснет — так и в байтах: ветка «снять зажатие» контроллер
        // не вызывает.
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
        // Карта эпизода лениво — runtime-диалог `MapEpisode<N>` (`sub_471FB0`
        // строит его по `sprintf "MapEpisode%d"`), N = эпизод + 1.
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
        // Картинки догружаются лениво, как баннер database выше: без этого
        // `picture_centered` молча рисовал бы пустоту.
        self.ensure_picture(&navigation_map);
        let flag_pictures: Vec<String> = self
            .navigation_flags
            .iter()
            .map(|flag| flag.picture.clone())
            .collect();
        for picture in &flag_pictures {
            self.ensure_picture(picture);
        }

        // --- DatabaseSheet (полный журнал: реестр знаний) ---
        // Карточка текущей записи активного юнита ≙ слот 8 юнита + `sub_472150`; кнопки
        // под-вкладок ≙ `sub_470E40` (погасить пустую — state 2) + `sub_471260` (зажечь
        // активную — state 1). Виджеты пустого архива: name/text пустые, баннера нет
        // (`sub_472150(sheet, nullptr, ...)` + `sub_472440(sheet, byte_6820FC)`).
        // `section` остаётся пустым: его ключ `database.<вкладка>` в шипнутых данных НЕ
        // резолвится ни в одной таблице (recon-database-sheet.md §3.5) — повторяем промах
        // str_res (пустая строка), не выдумывая текст.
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
            // Двухколоночная карточка: подписи справа-выровнены (left), значения
            // слева-выровнены (right), обе колонки — многострочные; подписи — ключи
            // str_res, промах = пустая строка (sub_5230E0).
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

        // Подсказка `hot_line` — последний шаг кадрового наполнения журнала
        // (читает курсор и активный лист, см. [`Self::sync_hot_line`]).
        self.sync_hot_line();
    }

    /// ≙ `Screens::show` (`sub_4816D0`, `0x4816D0`) as the game calls it: put an in-game screen
    /// over the HUD, or take it down again with [`GameScreenState::None`].
    ///
    /// Refuses a state whose sheet did not load, so a missing `.txt` cannot leave the player facing
    /// a blank window with no way back.
    pub(in crate::level::scene) fn open_screen(
        &mut self,
        state: crate::logic::screens::GameScreenState,
    ) {
        use crate::logic::screens::GameScreenState;
        // **D21/P5 (`58A060`/`58A030` → `58A140(None)` → `58AA00` → `589840`): уход с листа
        // персонажа ПРИМЕНЯЕТ распределение.** И Esc, и кнопка `back`, и клавиша инвентаря у
        // оригинала идут через `58A140(None)`, чей слот 1 коммитит и обнуляет временные, —
        // выдуманного диалога OK/Cancel у окна НЕТ, и очки не списываются до этого момента.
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
        // `open`, not `show`: the gates are the session opener's half of the job
        // ([`crate::logic::screens::Screens::open`]), and they are what modality actually IS in
        // this engine.
        self.screens.open(state);
        // Таблицы слотов грузятся при ОТКРЫТИИ экрана, не позже. У оригинала
        // загрузчик `InventorySlots.txt`/`TradeSlots.txt` -- одноразовый, флаг `dword_71120C`
        // (`[ДИЗ 0x589DE0 -> 0x5B1D80 -> 0x5B1DB0]` в глобал `dword_7111F0`), а форму листа
        // открыватель создаёт в момент открытия (`[ДИЗ 0x550850 -> 0x589A80 -> ctor
        // 0x5892F0]`); что загрузка сидит на жизни формы, а не в кадровом цикле рисования, --
        // ВЫВ (аннотация `0x589DE0` в `kdgame-kdr98.jsonl`: у слота 6 прямых вызывающих нет).
        // Порт наполнял таблицу только в кадровом сборщике интерфейса, и клик раньше первого
        // кадра находил `inventory_layout` пустым -- сетка слотов молча не отвечала; здесь
        // грузим при открытии -- не позже оригинала ни в одном достижимом состоянии.
        match state {
            GameScreenState::Inventory => self.ensure_inventory_slot_table(),
            GameScreenState::Trade => {
                self.ensure_trade_slot_table();
                self.ensure_trader_table();
            }
            // Полный журнал: при ПЕРВОМ на уровне открытии журнала лист database выбирает
            // ПЕРВУЮ НЕПУСТУЮ под-вкладку и показывает её текущую запись (`sub_5913A0`,
            // ветка `a2 == 1`). Форма оригинала живёт сессию, так что выбор не повторяется
            // ([`Self::database_activated`]); дальнейшие открытия — `slot2(0)`, «показать
            // как было»: прежний юнит и курсор на месте, текущая запись показывается и
            // гасит «непрочитано».
            GameScreenState::Journal => {
                // (разведдок docs/audit/2026-09-19-journal-full-recon.md §1,
                // J-1): `sub_591A70` на КАЖДОЕ нажатие J — «открыть JournalScreen (код 3),
                // затем `slot1(this+4, 4)` БЕЗУСЛОВНО»: код 4 активному sheet-контроллеру
                // = показать лист новостей (NewsSheet при пустом пуле показывает пустой
                // лист). Прежний порт гейтил вход флагом непрочитанности — это выдумка
                // против байтов: после прочитанного пула J должен снова открывать НОВОСТИ,
                // а не последнюю вкладку. Статики-вкладки код 4 не трогает (зажатие
                // прежней вкладки переживает J, как в оригинале).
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
        // Журнал не сбрасывает страницу — листы формы живут сессию, и J открывает
        // ПОСЛЕДНЮЮ ПРОСМОТРЕННУЮ вкладку (sub_591A70 листы не трогает; DatabaseSheet от
        // конструктора экрана виден при первом открытии, страница порта = 0 с загрузки).
        // Закрытие страницу тоже не трогает. Прочие экраны — как было: у TradeScreen
        // persistence не разведана, держим прежнее поведение.
        if !matches!(state, GameScreenState::Journal | GameScreenState::None) {
            self.screen_page = 0;
        }
        // Блок A: `SlotStrategy::Fill` (`sub_5B2190`, `0x5B2190`) -- ОТКРЫТИЕ экрана
        // раскладывает предметы заново четырьмя проходами по типам, и всё, что игрок выравнивал
        // руками в прошлый раз, теряется. Это воспроизводится, а не «чинится»: разведка
        // (`docs/superpowers/plans/2026-08-13-handoff-queue-plan.md`, §«Что разведка ИЗМЕНИЛА», п.1)
        // показала, что координата живёт в объекте вида, а тот умирает вместе с экраном.
        // ⚠️ Тело `sub_5B2190` дизассемблером не прочитано -- воспроизводится КОНТРАКТ.
        match state {
            GameScreenState::Inventory => self.inventory_cells.clear(),
            GameScreenState::Trade => self.trade_cells.clear(),
            _ => {}
        }
        // Полка ящика показывается, пока открыт ЕЁ экран. Уход с экрана
        // (Esc, любой другой экран) гасит ФЛАГ -- у оригинала открыватель получает
        // `StoreBoxGround2` аргументом, и обычный инвентарь по `I` полку ящика не
        // показывает. Сам остаток ([`Self::storebox`]) живёт: содержимое ящика не
        // исчезает от закрытия окна, повторное вскрытие его снова покажет.
        if state != GameScreenState::Inventory {
            self.storebox_open = false;
            // Полка трупа гасится вместе с её экраном -- тем же правилом,
            // каким KDR-86 гасит полку ящика (`UsualGround` окна живёт, пока открыта
            // его форма, `sub_550E90`).
            self.corpse_shelf = None;
        }
        // Блок F: вместе с раскладкой умирает и «интерес» — он адресует предмет ПАРОЙ
        // `(группа, номер)` внутри неё, и та пара после перестройки означала бы другой предмет.
        self.icon_interest.clear();
        // Блок C: партнёр живёт ровно столько, сколько открыт ЕГО экран. В оригинале это само
        // собой: торговец — аргумент `sub_550E90`, и вместе с формой умирает; у порта поле надо
        // погасить руками, иначе `Esc` и повторное открытие инвентаря показали бы прилавок
        // торговца, от которого игрок уже ушёл.
        // **Окно реплики (`Dialog`) — исключение.** Форма торговли у оригинала
        // создаётся ОДИН РАЗ и живёт в слоте держателя (`[ДИЗ 0x550E9A]`: врата создания —
        // `cmp dword [esi+0xC],0` / `jne`; ctor `sub_586EA0` (ShopFormImp, `new(0x40)`) через
        // геттер `sub_5876A0`; `unk_70FDB4` с флагом `dword_70FDB8 & 1` — общий служебный узел
        // геттеров форм, сам геттер аргумент в ECX не читает). Повторное открытие создание
        // минует: только ДОПОЛНЯЕТ слотом 4 (`call [eax+0x10]`, аргументы `{a2,a3,a6,a4,a5}` —
        // среди них торговец) и показывает слотом 1 (`call [eax+4]`). Окно реплики — из ДРУГОЙ
        // семьи: `sub_550FB0` лениво создаёт свой объект `dword_70D7B8` (ctor `sub_481690`) и во
        // всех 540 байтах тела к `70FDB4`/`70FDB8` не обращается — среди пользователей
        // `70FDB4`/`70FDB8` в корпусе (550490/550850/550960/550B40/550E90/54F5xx/54FDD0)
        // реплики нет. Реплика накрывает прилавок своим окном, но сессию торговли НЕ убивает:
        // экран вернётся ([`Self::finish_say_window`] через `say_screen_before`) с тем же
        // торговцем и полкой. Гасили же партнёр — и после сдачи квеста (реплика успеха поверх
        // прилавка) полка оказывалась пуста (nnn.log 493-563).
        // **(D22/`589060`): сессия торговли кончается — НЕПРОДАННОЕ
        // возвращается.** Хвост `587BA0`/`587B70`: `589060(counter)` вернуть исходные
        // экземпляры их владельцу через owner-slot interface, и только потом `587CC0(None)`
        // отцепить бойца. Сюда, в общую точку смены формы, попадают оба пути (Esc и кнопка)
        // плюс переход на другой экран; окно реплики (`Dialog`) сессию не убивает
        // — прилавок переживает его, как и вело бы живое окно формы.
        if state != GameScreenState::Trade && state != GameScreenState::Dialog {
            self.return_unsold_goods();
            self.trade_with = None;
        }
        // M8/B3-2: `self.held_item` deliberately survives closing `InventoryScreen` -- the
        // original's `DragDropManager` cursor is a level-wide singleton, not a property of the
        // screen that happens to be drawing it (module doc on the field itself). Only the DRAWING
        // of a held item is gated on `InventoryScreen` being current; the item itself stays on the
        // cursor exactly the way the player's own mouse pointer does across any other menu.
        if let Some(name) = state.screen_name() {
            eprintln!("kdr level {}: screen {name} shown", self.level_name);
        }
    }
}
