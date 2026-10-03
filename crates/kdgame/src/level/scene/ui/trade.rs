//! Интерфейс: торговля.

use crate::level::scene::*;

impl GameScene {
    pub(in crate::level::scene) fn scroll_trade_hero(&mut self, forward: bool) {
        let heroes = self.trade_heroes_in_radius();
        let Some(next) = crate::logic::trade::scroll_hero(&heroes, self.selected, forward) else {
            eprintln!(
                "kdr level {}: RadiusHeroScroller is empty -- nobody within {} of the trader",
                self.level_name,
                crate::logic::trade::HERO_SCROLLER_RADIUS
            );
            return;
        };
        if Some(next) == self.selected {
            return;
        }
        self.select(next);
    }

    /// M8/B3-3: the `buy` button — ≙ `sub_5888C0` (`0x5888C0`) through
    /// [`crate::logic::trade::buy`]: rank gate, then money gate, then the transfer.
    ///
    /// The item lands in the buyer's OWN [`crate::logic::death::Group::Backpack`] — **a port
    /// decision**: the original's "переложить предмет игроку" is not disassembled past the call
    /// (`docs/audit/m8/recon-trade.md` §8, `0x5888C0`'s own row: "⛔ точки вызова в порте НЕТ" —
    /// nothing pins which pocket it lands in), and the backpack is the one group
    /// [`crate::logic::death::Inventory::insert`] can never refuse
    /// ([`crate::logic::death::Group::insert_target`]'s own doc), so a purchase can never be lost
    /// to a full pocket the player never chose to fill.
    pub(in crate::level::scene) fn trade_buy(&mut self) {
        use crate::logic::death::Group;
        let Some(trader_index) = self.trade_partner() else {
            return;
        };
        // **Покупается НАСТОЯЩИЙ экземпляр полки** — с его
        // состоянием (заряд, магазин, патроны). Прежний код пересобирал предмет из имени
        // `StockEntry` (`carried_for_stock`) — заводская вещь вместо той, что лежит на полке.
        // Цена и снятие читают один и тот же товар: строка списка — различный товар
        // ([`Self::trade_tab_stock`]), `item` — первый экземпляр этого `sys_name`.
        let Some(item) = self.trade_selected_item().cloned() else {
            return;
        };
        let Some(trader) = self.trade_partner_info().cloned() else {
            return;
        };
        let Some(buyer_index) = self.selected else {
            return;
        };
        let min_rank = item_min_rank(&item, &self.item_tables);
        // `R9` (`sub_5882C0`, `[ДИЗ 0x5882CB: push 0x3b0000; 0x5882D0: push 4; 0x5882D2: push
        // 0x100]`): ранг покупателя — НЕ у выделенного, а у тела с именем `player`, найденного
        // ОБХОДОМ отряда `(0x100, 4, 0x3B0000)`; имя сравнивается со строкой `"player"`
        // (`[ДИЗ 0x5882F4..0x588317]`, `char_traits::compare`). Никого не нашли — гейт ранга
        // снимается: `[ДИЗ 0x588349: return v9 <= 0xFFFF]`, и у порта это уже форма
        // [`crate::logic::trade::rank_allows`] (`unwrap_or(0xFFFF)`). Ранг читается геттером
        // `sub_5166A0` пула — [`PopulationPlacement::rank`].
        // ⚠️ Предмет по-прежнему кладётся ВЫДЕЛЕННОМУ (`buyer_index` ниже): кто получает покупку,
        // этот узел не решает (`sub_5888C0` — разбор в доке покупки).
        let player_rank = self
            .player_squad_people()
            .find(|(_, placement)| placement.sys_name == squad::PLAYER_TEAM)
            .map(|(_, placement)| placement.rank);
        let outcome = crate::logic::trade::buy(
            &mut self.purse,
            &trader,
            &item,
            &self.item_tables,
            min_rank,
            player_rank,
        );
        match outcome {
            Ok(price) => {
                // ≙ `sub_5888C0`'s «передать вещь»: с полки торговца уходит ОДИН экземпляр
                // выбранного товара и переезжает покупателю. До этой волны полка опустошалась
                // уменьшением счётчика по имени, а покупатель получал пересозданную с нуля
                // вещь.
                //
                // Товарная модель списка (сверка 2026-09-22): строка стоит на своём товаре,
                // пока `quantity > 0`, поэтому [`Self::trade_selected`] здесь НЕ трогается —
                // «активный предмет не перескакивает» при покупке. Снимается ПОСЛЕДНИЙ
                // экземпляр имени (`rposition`): проданное легло в конец полки
                // ([`Self::trade_sell`] — `extend`), и контракт D22 «продал → выкупил → ТОТ ЖЕ
                // экземпляр» выполняется именно на нём; для одинаковых заводских экземпляров
                // выбор неотличим. Полка сжалась — строка уходит на следующий различный товар
                // только когда экземпляров не осталось вовсе
                // ([`Self::trade_selected_index`]'s own clamp).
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
                let Some(buyer) = self.try_body_mut(buyer_index) else {
                    return;
                };
                match buyer.inventory.insert(Group::Backpack, purchased) {
                    Ok(_slot) => {
                        self.tech_note(format!("куплено за {price}"));
                    }
                    Err(_full) => {
                        // The backpack cannot refuse ([`Group::insert_target`]'s own doc) -- this
                        // arm is defensive, not a reachable path.
                        // Защитная недостижимая ветвь — диагностика, только stderr.
                        self.tech_note("не влезло даже в рюкзак");
                    }
                }
            }
            Err(crate::logic::trade::BuyRefusal::Rank) => {
                // W1 ≙ `sub_5888C0`: отказу сопутствует cue 26 (`logic_denied`) — у
                // оригинала оба гейта (ранг/деньги) играют его ПЕРЕД сообщением.
                self.play_logic_cue(crate::logic::logic_sounds::CUE_LOGIC_DENIED);
                self.post_message(self.strings.get("no_rank").to_owned());
            }
            Err(crate::logic::trade::BuyRefusal::Money) => {
                self.play_logic_cue(crate::logic::logic_sounds::CUE_LOGIC_DENIED);
                self.post_message(self.strings.get("no_money").to_owned());
            }
        }
    }

    /// M8/B3-3: `sell` — ≙ `sub_588B00`: [`crate::logic::trade::sell_all`] over
    /// [`Self::trade_counter`]'s own contents, then the counter empties.
    ///
    /// **Продажа ПЕРЕДАЁТ ЭКЗЕМПЛЯРЫ торговцу** — после расчёта
    /// цены оригинал проходит предметы прилавка, забирает каждый из слотов и через
    /// `sub_517210` (`TraderThing`'s own storage) дописывает в хранилище торговца
    /// ([`Body::stock`]). Прежний код оставлял `trade_counter.clear()` без пополнения полки:
    /// обратная покупка проданного была невозможна, состояние магазина после продажи
    /// расходилось — сам дефект D22. Ценовые формулы не тронуты ([`crate::logic::trade`]):
    /// там, как и у оригинала, нет ни харизмы, ни торга.
    pub(in crate::level::scene) fn trade_sell(&mut self) {
        let Some(trader_index) = self.trade_partner() else {
            return;
        };
        let Some(trader) = self.trade_partner_info().cloned() else {
            return;
        };
        if self.trade_counter.is_empty() {
            return;
        }
        let items: Vec<carried::Carried> = self
            .trade_counter
            .iter()
            .map(|lot| lot.item.clone())
            .collect();
        let total =
            crate::logic::trade::sell_all(&mut self.purse, &trader, &items, &self.item_tables);
        // W1 ≙ `sub_588B00`: продажа непустого прилавка играет cue 22
        // (`sell_to_trader` → `interface/sell`). Пустой прилавок вернулся выше — тишина,
        // как у оригинала («if the area was not empty»).
        self.play_logic_cue(crate::logic::logic_sounds::CUE_SELL_TO_TRADER);
        self.tech_note(format!("продано на {total}"));
        // ≙ `sub_517210`: экземпляры уходят с прилавка в хранилище торговца ЦЕЛИКОМ, каждый
        // со своим состоянием.
        let sold: Vec<carried::Carried> = std::mem::take(&mut self.trade_counter)
            .into_iter()
            .map(|lot| lot.item)
            .collect();
        if let Some(stock) = self.body_stock_mut(trader_index) {
            stock.extend(sold);
        }
    }

    /// **(D22/`589060`) — возврат НЕПРОДАННОГО при закрытии торговли.**
    ///
    /// Оба пути закрытия (`587BA0` Esc, `587B70` кнопка) зовут её перед `587CC0(None)`:
    /// пройти все лоты прилавка и вернуть КАЖДЫЙ ИСХОДНЫЙ ЭКЗЕМПЛЯР его исходному
    /// владельцу, затем очистить прилавок и ссылку владельца. Это НЕ продажа — кошелёк не
    /// двигается, полка торговца не пополняется. Владелец — тот, кто был записан в лот
    /// ([`CounterLot::owner`]) при выкладывании, а не «нынешний выделенный боец», как прямо
    /// требует контракт.
    ///
    /// Порт-решение о кармане возврата: [`crate::logic::death::Group::Backpack`] — единственная
    /// группа, которую [`crate::logic::death::Inventory::insert`] не может отказать (та же
    /// причина, что у покупки). Владелец исчез с карты (умер/убыт) — экземпляр не пропадает:
    /// падает на землю у прилавка.
    pub(in crate::level::scene) fn return_unsold_goods(&mut self) {
        use crate::logic::death::Group;
        let lots: Vec<CounterLot> = std::mem::take(&mut self.trade_counter);
        let trader_position = self
            .trade_partner()
            .and_then(|index| self.try_body(index))
            .map(|body| body.position);
        for lot in lots {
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
                self.world_drops.add(lot.item, position);
                // Владельца нет — диагностика, только stderr.
                self.tech_note("владелец лота исчез: непроданное упало на землю");
            }
        }
    }

    /// Блок C ≙ `sub_550E90` (`0x550E90`) — единственный открыватель экрана торговли во всём
    /// образе, и у него ровно ОДИН вызывающий, `sub_572110`.
    ///
    /// Разделено с [`Self::finish_use_approach`] по границе оригинала: там гейты визитора, здесь
    /// открытие сессии экрана. `trade_with` пишется ДО [`Self::open_screen`], потому что тот уже
    /// на первом кадре наполняет `TradeScreen` через [`Self::trade_partner`].
    pub(in crate::level::scene) fn open_trade_with(&mut self, trader: usize) {
        self.trade_with = Some(trader);
        // /баг26: экран открыт -- отложенного открытия больше не ждёт никто.
        self.trade_pending = None;
        // Ассортимент и слоты подтягиваются лениво -- на экране без них были бы пустые полки.
        self.ensure_trader_table();
        self.ensure_trade_slot_table();
        self.trade_selected = 0;
        eprintln!(
            "kdr level {}: TradeScreen opens with trader #{trader} {:?} (sub_550E90)",
            self.level_name,
            self.try_body(trader)
                .map_or("?", |body| body.sys_name.as_str())
        );
        self.open_screen(crate::logic::screens::GameScreenState::Trade);
    }

    /// Блок C: бойцы, которых показывает `RadiusHeroScroller` — те из отряда, кто стоит внутри
    /// [`crate::logic::trade::HERO_SCROLLER_RADIUS`] от торговца, в порядке
    /// [`Self::bodies`].
    ///
    /// [ДАН] `dword_710C18 = 1084227584 = 0x40A00000 = 5.0f`; `sub_572110` заполняет скроллер
    /// позицией торговца и этим радиусом ⇒ на экране торговли листаются **не все**, а только
    /// стоящие рядом.
    ///
    /// Пустой вектор без торговца и без отряда. Мёртвые не считаются — торговать им нечем, и это
    /// та же линия, что [`Self::try_select`] уже проводит для выделения.
    ///
    /// ⚠️ Кто такой «боец» здесь — решение порта: [`crate::logic::squad::can_select`] (то есть
    /// `team == "player"`, а под `-possess-any` кто угодно) **плюс** [`Section::People`]. Секция
    /// добавлена сверх `can_select` намеренно: без неё отладочный флаг втащил бы в список
    /// прилавков соседних торговцев и технику, у которых инвентаря экрана нет вовсе. Что именно
    /// перебирает `RadiusHeroScroller` у оригинала, дизассемблером не прочитано — прочитаны только
    /// его центр и радиус.
    #[must_use]
    pub(in crate::level::scene) fn trade_heroes_in_radius(&self) -> Vec<usize> {
        let Some(trader) = self.trade_partner().and_then(|index| self.try_body(index)) else {
            return Vec::new();
        };
        let centre = trader.position;
        self.bodies()
            .filter(|(index, body)| {
                body.section == Section::People
                    && squad::can_select(&body.team, self.possess_any)
                    && !self.is_gone(*index)
                    && crate::logic::trade::within_hero_radius(centre, body.position)
            })
            .map(|(index, _)| index)
            .collect()
    }
}

/// **/баг28: пул HP торговца секции `traders` — решение порта, у оригинала
/// величины нет.** Разбор правки:
///
/// * Смерть торговца в движке — ШТАТНАЯ: у реестра есть `TraderDeathStrategy`
///   (`sub_5823E0`, выбирается фабрикой `sub_5806C0` по коду вида 1 — торговец умирает
///   «исчезновением», без трупа), и квесты требуют убивать торговцев: `_syndicate.act`
///   `task : dead(motty) dead(dinara)`, `_samlee.act` `samlee___5a_kill = on_kill(toru)`.
/// * ДАННЫХ на пул у торговца нет нигде: `traders.txt` — транспонированная таблица
///   товара (name/description/stock/`rank`, ни одной числовой характеристики), в
///   `people.txt` торговцев нет вовсе, а контекст торговца — `TraderContext`
///   (`sub_511C60`, ровно `0x44` байта: два имени, указатели, список наблюдателей) БЕЗ
///   блока характеристик человека (`HumanContext` несёт его на `+76`). Человеческий
///   дамагер `sub_584D60`, применённый к такому контексту, читал бы `+76` ЗА ГРАНИЦЕЙ
///   аллокации — то есть оригинал определённого значения не имеет.
/// * Порт поэтому даёт торговцу фиксированный пул `30` — середина нижнего ряда
///   «настоящих» людей шипнутого `people.txt` (полоса 15..35, мода 30): торговца можно
///   и ранить, и убить, что квестам и нужно. Смена величины — правка одной константы.
pub const TRADER_HEALTH: i32 = 30;

/// M8/B3-3: `TradeScreen`'s five `guns`/`ammo`/`equip`/`gren`/`armor` widgets --
/// `ShopFormImp::ctor` (`sub_586EA0`), five `UsualSheet`s, each one a filter over
/// [`crate::logic::trade::TradeCategory`] rather than a sheet swap the way
/// [`JOURNAL_TABS`] is. Indexed by [`GameScene::screen_page`] the same field
/// [`JOURNAL_TABS`] itself reuses -- both are "which of a handful of buttons is lit right
/// now", reset to `0` by every [`GameScene::open_screen`] call, and never live at the same time
/// (`TradeScreen` and `JournalScreen` cannot both be the current screen).
///
/// The five masks the task brief quotes (`1`, `2`, `2024`, `4`, `16`) are
/// `slots::kind_of(item).bits()` unions; spelled here as [`crate::logic::trade::TradeCategory`]
/// sets instead, because a [`crate::logic::trade::StockEntry`] already carries its own category
/// and resolving it to a [`carried::Carried`] first, just to re-derive the SAME category through
/// [`crate::logic::slots::kind_of`], would throw away information
/// [`crate::logic::trade::TradeCategory::of_carried`]'s own doc admits that path cannot get back
/// (camera/shield/scanner/medikit/key all collapse to one `Handheld` bit there). The partition is
/// the same one either way: `weapons`→`guns`, `ammunition`→`ammo`, `grenades`→`gren`,
/// `armour`→`armor`, and the other six sections → `equip`.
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

/// [`PassField::compute`]/[`PassField::border`]'s `occupant` closure, over
/// [`GameScene::occupancy_by_hex`]'s own output -- a free function returning a fresh closure
/// rather than a bare closure expression at each of [`GameScene::grid_overlay_layers`]'s two call
/// sites, since `occupant` is required by BOTH `PassField::compute` and `PassField::border`
/// (`PassField::border`'s own doc: "must be the SAME predicate") and a closure borrowing
/// `occupancy` is only trivially `Copy` if the compiler happens to infer a by-reference capture --
/// spelling the borrow out explicitly here removes any doubt.
pub(in crate::level::scene) fn occupant_lookup(
    occupancy: &[Option<u32>],
) -> impl Fn(usize) -> Option<u32> + '_ {
    move |hex: usize| occupancy.get(hex).copied().flatten()
}

/// **Один лот прилавка `S_TRADE`** — настоящий экземпляр предмета
/// ([`carried::Carried`], с его состоянием: заряд аптечки, патроны в магазине) и номер тела,
/// который его туда выложил.
///
/// Двойка нужна потому, что у прилавка нет собственного хранилища за спиной
/// (`MarketSlotDecorator` — декоратор без `Inventory`), а контракт закрытия торговли
/// (`589060`, `docs/audit/2026-09-11-recon-contracts.md` §5.1) возвращает непроданное
/// «исходные экземпляры исходному владельцу через owner-slot interface» и запрещает
/// связывать возврат с текущим выделением. Владелец запоминается при выкладывании
/// ([`Self::click_trade_slot`]) и живёт до закрытия сессии ([`Self::return_unsold_goods`]).
pub(in crate::level::scene) struct CounterLot {
    pub(in crate::level::scene) owner: usize,
    pub(in crate::level::scene) item: carried::Carried,
}

/// Как предмет называет себя в голове — одна форма для пола
/// ([`GameScene::debug_ground_descriptions`]) и для полки окна-хранилища
/// ([`GameScene::debug_storebox_items`]): `money(1000)`, `key(picklock)`,
/// `sys_name` записи таблиц, `info` для записок.
pub(in crate::level::scene) fn carried_description(item: &carried::Carried) -> String {
    match item {
        carried::Carried::Money(Some(amount)) => format!("money({amount})"),
        carried::Carried::Money(None) => "money()".to_owned(),
        carried::Carried::Key(name) => format!("key({name})"),
        other => other.sys_name().unwrap_or("info").to_owned(),
    }
}
