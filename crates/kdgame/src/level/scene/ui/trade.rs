//! Интерфейс: торговля.

use crate::level::scene::*;

impl GameScene {
    pub(in crate::level::scene) fn scroll_trade_hero(&mut self, forward: bool) {
        let heroes = self.trade_heroes_in_radius();
        let Some(next) = crate::logic::trade::scroll_hero(&heroes, self.world.selected, forward)
        else {
            eprintln!(
                "kdrport level {}: RadiusHeroScroller is empty -- nobody within {} of the trader",
                self.level.name,
                crate::logic::trade::HERO_SCROLLER_RADIUS
            );
            return;
        };
        if Some(next) == self.world.selected {
            return;
        }
        self.select(next);
    }

    /// Кнопка `buy` ≙ `sub_5888C0` (`0x5888C0`) через [`crate::logic::trade::buy`]: гейт ранга, затем денег, затем перенос. Купленное ложится в зону `S_TRADE` ([`TradeUi::counter`]), как у оригинала (`sub_587A20` → `sub_587500`, {ДИЗ}), а не в карман героя.
    pub(in crate::level::scene) fn trade_buy(&mut self) {
        let Some(trader_index) = self.trade_partner() else {
            return;
        };
        // Покупается НАСТОЯЩИЙ экземпляр полки — с его состоянием (заряд, магазин, патроны); прежний код пересобирал предмет из имени `StockEntry` (`carried_for_stock`) — заводскую вещь вместо лежащей на полке. Цена и снятие читают один и тот же товар: строка списка — различный товар ([`Self::trade_tab_stock`]), `item` — первый экземпляр этого `sys_name`.
        let Some(item) = self.trade_selected_item().cloned() else {
            return;
        };
        let Some(trader) = self.trade_partner_info().cloned() else {
            return;
        };
        let Some(buyer_index) = self.world.selected else {
            return;
        };
        let min_rank = item_min_rank(&item, &self.level.item_tables);
        // `sub_5882C0` (`{ДИЗ 0x5882CB: push 0x3b0000; 0x5882D0: push 4; 0x5882D2: push 0x100}`): ранг покупателя — НЕ у выделенного, а у тела с именем `player`, найденного ОБХОДОМ отряда `(0x100, 4, 0x3B0000)`; имя сравнивается со строкой `"player"` (`{ДИЗ 0x5882F4..0x588317}`, `char_traits::compare`). Никого не нашли — гейт ранга снимается: `{ДИЗ 0x588349: return v9 <= 0xFFFF}`, у порта это форма [`crate::logic::trade::rank_allows`] (`unwrap_or(0xFFFF)`). Ранг читает геттер пула `sub_5166A0` — [`PopulationPlacement::rank`]. ⚠️ Предмет по-прежнему кладётся ВЫДЕЛЕННОМУ (`buyer_index` ниже): кто получает покупку, этот узел не решает (`sub_5888C0`, см. док покупки).
        let player_rank = self
            .player_squad_people()
            .find(|(_, placement)| placement.sys_name == squad::PLAYER_TEAM)
            .map(|(_, placement)| placement.rank);
        let outcome = crate::logic::trade::buy(
            &mut self.trade.purse,
            &trader,
            &item,
            &self.level.item_tables,
            min_rank,
            player_rank,
        );
        match outcome {
            Ok(price) => {
                // ≙ «передать вещь» из `sub_5888C0`: с полки торговца уходит ОДИН экземпляр выбранного товара и переезжает покупателю (раньше полка опустошалась уменьшением счётчика по имени, а покупатель получал пересозданную с нуля вещь). Строка стоит на своём товаре, пока `quantity > 0`, поэтому [`TradeUi::selected`] здесь НЕ трогается — «активный предмет не перескакивает». Снимается ПОСЛЕДНИЙ экземпляр имени (`rposition`): проданное легло в конец полки ([`Self::trade_sell`] — `extend`), и контракт «продал → выкупил → ТОТ ЖЕ экземпляр» выполняется именно на нём; для одинаковых заводских экземпляров выбор неотличим. Полка сжалась — строка уходит на следующий различный товар, только когда экземпляров не осталось вовсе (кламп [`Self::trade_selected_index`]).
                let purchased = {
                    let Some(stock) = self.body_stock_mut(trader_index) else {
                        return;
                    };
                    let Some(position) = stock
                        .iter()
                        .rposition(|candidate| candidate.sys_name() == item.sys_name())
                    else {
                        return;
                    };
                    stock.remove(position)
                };
                // {ДИЗ 0x587A20..0x587A61}: после `sub_5888C0` кнопка `buy` зовёт `sub_587500` на `[esi+0x24]` — декораторе `S_TRADE` (`MarketSlotDecorator`, `sub_586EA0`: `0x58714D mov [edi+24h], esi`), а не на кармане героя: купленное ложится в зону `S_TRADE` (сетка растёт вниз, `unlimited=1`, вместиться обязано), цена пересчитывается (`sub_589230`). Оттуда игрок переносит вещь сам; оставшееся при закрытии уходит владельцу (`sub_589060`). {ВЫВ} владелец лота — выделенный в момент покупки: у оригинала он один на зону (`+0x10`, взводится при раскладке), порт хранит его на лоте.
                // YOLO «покупка сразу в рюкзак»: вещь минует прилавок, если рюкзак покупателя её примет; иначе — прилавок, как у оригинала.
                match self.buy_into_backpack(buyer_index, purchased) {
                    Ok(()) => {
                        self.play_logic_cue(
                            crate::logic::logic_sounds::CUE_BUY_FROM_TRADER_SUCCEED,
                        );
                        self.tech_note(format!("куплено за {price}, сразу в рюкзак"));
                    }
                    Err(purchased) => {
                        self.trade.counter.push(CounterLot {
                            owner: buyer_index,
                            item: purchased,
                        });
                        self.play_logic_cue(
                            crate::logic::logic_sounds::CUE_BUY_FROM_TRADER_SUCCEED,
                        );
                        self.tech_note(format!("куплено за {price}"));
                    }
                }
            }
            Err(crate::logic::trade::BuyRefusal::Rank) => {
                // ≙ `sub_5888C0`: отказу сопутствует cue 26 (`logic_denied`): у оригинала оба гейта (ранг/деньги) играют его ПЕРЕД сообщением.
                self.play_logic_cue(crate::logic::logic_sounds::CUE_LOGIC_DENIED);
                self.post_message(self.level.strings.get("no_rank").to_owned());
            }
            Err(crate::logic::trade::BuyRefusal::Money) => {
                self.play_logic_cue(crate::logic::logic_sounds::CUE_LOGIC_DENIED);
                self.post_message(self.level.strings.get("no_money").to_owned());
            }
        }
    }

    /// `sell` ≙ `sub_588B00`: [`crate::logic::trade::sell_all`] над содержимым [`TradeUi::counter`], затем прилавок пустеет. Продажа ПЕРЕДАЁТ ЭКЗЕМПЛЯРЫ торговцу: после расчёта цены оригинал проходит предметы прилавка, забирает каждый из слотов и через `sub_517210` (хранилище `TraderThing`) дописывает в хранилище торговца ([`Body::stock`]). Раньше было `trade_counter.clear()` без пополнения полки: обратная покупка проданного невозможна, состояние магазина после продажи расходилось. Ценовые формулы не тронуты ([`crate::logic::trade`]): там, как у оригинала, нет ни харизмы, ни торга.
    pub(in crate::level::scene) fn trade_sell(&mut self) {
        let Some(trader_index) = self.trade_partner() else {
            return;
        };
        let Some(trader) = self.trade_partner_info().cloned() else {
            return;
        };
        if self.trade.counter.is_empty() {
            return;
        }
        let items: Vec<carried::Carried> = self
            .trade
            .counter
            .iter()
            .map(|lot| lot.item.clone())
            .collect();
        let total = crate::logic::trade::sell_all(
            &mut self.trade.purse,
            &trader,
            &items,
            &self.level.item_tables,
        );
        // ≙ `sub_588B00`: продажа непустого прилавка играет cue 22 (`sell_to_trader` → `interface/sell`); пустой прилавок вернулся выше — тишина («if the area was not empty»).
        self.play_logic_cue(crate::logic::logic_sounds::CUE_SELL_TO_TRADER);
        self.tech_note(format!("продано на {total}"));
        // ≙ `sub_517210`: экземпляры уходят с прилавка в хранилище торговца ЦЕЛИКОМ, каждый со своим состоянием.
        let sold: Vec<carried::Carried> = std::mem::take(&mut self.trade.counter)
            .into_iter()
            .map(|lot| lot.item)
            .collect();
        if let Some(stock) = self.body_stock_mut(trader_index) {
            stock.extend(sold);
        }
    }

    /// Возврат НЕПРОДАННОГО при закрытии торговли (`589060`). Оба пути закрытия (`587BA0` Esc, `587B70` кнопка) зовут её перед `587CC0(None)`: пройти все лоты прилавка и вернуть КАЖДЫЙ ИСХОДНЫЙ ЭКЗЕМПЛЯР его исходному владельцу, затем очистить прилавок и ссылку владельца. Это НЕ продажа: кошелёк не двигается, полка торговца не пополняется. Владелец — тот, кто записан в лот ([`CounterLot::owner`]) при выкладывании, а не «нынешний выделенный боец», как прямо требует контракт. ОТСТУПЛЕНИЕ (решение порта): карман возврата — [`crate::logic::death::Group::Backpack`] (единственная группа, которую [`crate::logic::death::Inventory::insert`] не может отказать — как у покупки). Владелец исчез с карты (умер/убыт) — экземпляр не пропадает: падает на землю у прилавка.
    pub(in crate::level::scene) fn return_unsold_goods(&mut self) {
        use crate::logic::death::Group;
        let lots: Vec<CounterLot> = std::mem::take(&mut self.trade.counter);
        let trader_position = self
            .trade_partner()
            .and_then(|index| self.try_body(index))
            .map(|body| body.position);
        for lot in lots {
            // YOLO «автосортировка»: вещь от торговца укладывает рюкзак владельца плотно; не уложить — прежний путь.
            if Self::auto_sort_on()
                && !self.is_gone(lot.owner)
                && self
                    .repack_backpack(lot.owner, Some(lot.item.clone()))
                    .is_ok()
            {
                continue;
            }
            let landed = self
                .try_body_mut(lot.owner)
                .map(|placement| {
                    placement
                        .inventory
                        .insert(Group::Backpack, lot.item.clone())
                        .is_ok()
                })
                .unwrap_or(false);
            if !landed {
                let position = self
                    .try_body(lot.owner)
                    .map(|body| body.position)
                    .or(trader_position)
                    .unwrap_or([0.0, 0.0, 0.0]);
                self.objects.drops.add(lot.item, position);
                // Владельца нет — диагностика, только stderr.
                self.tech_note("владелец лота исчез: непроданное упало на землю");
            }
        }
    }

    /// ≙ `sub_550E90` (`0x550E90`) — единственный открыватель экрана торговли во всём образе, у него ровно ОДИН вызывающий — `sub_572110`. Разделено с [`Self::finish_use_approach`] по границе оригинала: там гейты визитора, здесь открытие сессии экрана. `trade_with` пишется ДО [`Self::open_screen`], потому что тот уже на первом кадре наполняет `TradeScreen` через [`Self::trade_partner`].
    pub(in crate::level::scene) fn open_trade_with(&mut self, trader: usize) {
        self.trade.with = Some(trader);
        // Экран открыт: отложенного открытия больше не ждёт никто.
        self.trade.pending = None;
        // Ассортимент и слоты подтягиваются лениво: на экране без них были бы пустые полки.
        self.ensure_trader_table();
        self.ensure_trade_slot_table();
        self.trade.selected = 0;
        // `{ДИЗ}` `ShopFormImp` слот 4 (`sub_587FB0`) → `sub_48A390`: портрет `<sys_name>_talk.tga` окно грузит само (`sub_460010(путь)` → `trader->vt[76]`). Кэш порта несёт `_talk` только тех, с кем уже говорили в окне реплики, — без догрузки у торговца фото не было.
        if let Some(sys_name) = self.try_body(trader).map(|body| body.sys_name.clone()) {
            self.ensure_picture(&crate::logic::say::portrait_path(&sys_name));
        }
        eprintln!(
            "kdrport level {}: TradeScreen opens with trader #{trader} {:?} (sub_550E90)",
            self.level.name,
            self.try_body(trader)
                .map_or("?", |body| body.sys_name.as_str())
        );
        self.open_screen(crate::logic::screens::GameScreenState::Trade);
    }

    /// Бойцы, которых показывает `RadiusHeroScroller` — те из отряда, кто стоит внутри [`crate::logic::trade::HERO_SCROLLER_RADIUS`] от торговца, в порядке [`Self::bodies`]. {ДАН} `dword_710C18 = 1084227584 = 0x40A00000 = 5.0f`; `sub_572110` заполняет скроллер позицией торговца и этим радиусом ⇒ на экране торговли листаются не все, а только стоящие рядом. Пустой вектор без торговца и без отряда. Мёртвые не считаются: торговать им нечем, та же линия, что [`Self::try_select`] проводит для выделения.
    /// ⚠️ Кто такой «боец» — решение порта: [`crate::logic::squad::can_select`] (`team == "player"`, под `-possess-any` кто угодно) ПЛЮС [`Section::People`]. Секция добавлена сверх `can_select` намеренно: иначе отладочный флаг втащил бы в список прилавков соседних торговцев и технику, у которых инвентаря экрана нет. Что именно перебирает `RadiusHeroScroller` у оригинала, дизассемблером не прочитано — прочитаны только центр и радиус.
    #[must_use]
    pub(in crate::level::scene) fn trade_heroes_in_radius(&self) -> Vec<usize> {
        let Some(trader) = self.trade_partner().and_then(|index| self.try_body(index)) else {
            return Vec::new();
        };
        let centre = trader.position;
        self.bodies()
            .filter(|(index, body)| {
                body.section == Section::People
                    && squad::can_select(&body.team, self.debug.possess_any)
                    && !self.is_gone(*index)
                    && crate::logic::trade::within_hero_radius(centre, body.position)
            })
            .map(|(index, _)| index)
            .collect()
    }
}

/// Пул HP торговца секции `traders` — РЕШЕНИЕ ПОРТА, у оригинала величины нет. Смерть торговца в движке ШТАТНАЯ: у реестра есть `TraderDeathStrategy` (`sub_5823E0`, выбирается фабрикой `sub_5806C0` по коду вида 1 — торговец умирает «исчезновением», без трупа), и квесты требуют убивать торговцев (`_syndicate.act` `task : dead(motty) dead(dinara)`, `_samlee.act` `samlee___5a_kill = on_kill(toru)`). ДАННЫХ на пул нет нигде: `traders.txt` — транспонированная таблица товара (name/description/stock/`rank`, ни одной числовой характеристики), в `people.txt` торговцев нет вовсе, а контекст торговца — `TraderContext` (`sub_511C60`, ровно `0x44` байта: два имени, указатели, список наблюдателей) БЕЗ блока характеристик человека (`HumanContext` несёт его на `+76`); человеческий дамагер `sub_584D60` на таком контексте читал бы `+76` ЗА границей аллокации — определённого значения у оригинала нет. Порт даёт торговцу фиксированный пул `30` — середина нижнего ряда «настоящих» людей шипнутого `people.txt` (полоса 15..35, мода 30): торговца можно и ранить, и убить, что квестам и нужно. Смена величины — правка одной константы.
pub const TRADER_HEALTH: i32 = 30;

/// Пять виджетов `TradeScreen` `guns`/`ammo`/`equip`/`gren`/`armor` — `ShopFormImp::ctor` (`sub_586EA0`), пять `UsualSheet`, каждый — фильтр по [`crate::logic::trade::TradeCategory`], а не смена листа, как у [`JOURNAL_TABS`]. Индексируются [`UiRoot::screen_page`] — тем же полем, которое переиспользует [`JOURNAL_TABS`]: оба — «какая из нескольких кнопок горит», сбрасываются в `0` каждым [`GameScene::open_screen`] и не живут одновременно.
/// Пять масок брифа (`1`, `2`, `2024`, `4`, `16`) — объединения `slots::kind_of(item).bits()`; здесь записаны наборами [`crate::logic::trade::TradeCategory`]: [`crate::logic::trade::StockEntry`] уже несёт свою категорию, и разрешение в [`carried::Carried`] с повторным выводом той же категории через [`crate::logic::slots::kind_of`] выбросило бы информацию, которую путь, по доке [`crate::logic::trade::TradeCategory::of_carried`], не вернёт (камера/щит/сканер/аптечка/ключ схлопываются в один бит `Handheld`). Разбиение то же: `weapons`→`guns`, `ammunition`→`ammo`, `grenades`→`gren`, `armour`→`armor`, остальные шесть секций → `equip`.
pub(in crate::level::scene) const TRADE_TABS: [(&str, &[crate::logic::trade::TradeCategory]); 5] = [
    ("guns", &[crate::logic::trade::TradeCategory::Weapons]),
    ("ammo", &[crate::logic::trade::TradeCategory::Ammunition]),
    (
        "equip",
        &[
            crate::logic::trade::TradeCategory::Implant,
            crate::logic::trade::TradeCategory::Medikit,
            crate::logic::trade::TradeCategory::Keys,
            crate::logic::trade::TradeCategory::Camera,
            crate::logic::trade::TradeCategory::Shield,
            crate::logic::trade::TradeCategory::Scanner,
        ],
    ),
    ("gren", &[crate::logic::trade::TradeCategory::Grenades]),
    ("armor", &[crate::logic::trade::TradeCategory::Armour]),
];

/// Замыкание `occupant` для [`PassField::compute`]/[`PassField::border`] над выдачей [`GameScene::occupancy_by_hex`]. Свободная функция, возвращающая свежее замыкание, а не голое выражение в каждом из двух мест вызова [`GameScene::grid_overlay_layers`]: `occupant` нужен ОБОИМ ([`PassField::border`]: «должен быть тот же предикат»), а замыкание, заимствующее `occupancy`, тривиально `Copy` лишь если компилятор выведет захват по ссылке — явное заимствование здесь снимает сомнения.
pub(in crate::level::scene) fn occupant_lookup(
    occupancy: &[Option<u32>],
) -> impl Fn(usize) -> Option<u32> + '_ {
    move |hex: usize| occupancy.get(hex).copied().flatten()
}

/// Один лот прилавка `S_TRADE` — настоящий экземпляр предмета ([`carried::Carried`], с состоянием: заряд аптечки, патроны в магазине) и номер тела, выложившего его. Двойка нужна, потому что у прилавка нет хранилища за спиной (`MarketSlotDecorator` — декоратор без `Inventory`), а контракт закрытия торговли (`589060`) возвращает непроданное «исходные экземпляры исходному владельцу через owner-slot interface» и запрещает связывать возврат с текущим выделением. Владелец запоминается при выкладывании (`Self::click_trade_slot`) и живёт до закрытия сессии ([`Self::return_unsold_goods`](crate::level::scene::ui::trade::GameScene::return_unsold_goods)).
pub(in crate::level::scene) struct CounterLot {
    pub(in crate::level::scene) owner: usize,
    pub(in crate::level::scene) item: carried::Carried,
}

/// Как предмет называет себя в голове — одна форма для пола
/// ([`GameScene::debug_ground_descriptions`]) и для полки окна-хранилища
/// ([`GameScene::debug_storebox_items`]): `money(1000)`, `key(picklock)`,
/// `sys_name` записи таблиц, `info` для записок.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub(in crate::level::scene) fn carried_description(item: &carried::Carried) -> String {
    match item {
        carried::Carried::Money(Some(amount)) => format!("money({amount})"),
        carried::Carried::Money(None) => "money()".to_owned(),
        carried::Carried::Key(name) => format!("key({name})"),
        other => other.sys_name().unwrap_or("info").to_owned(),
    }
}
