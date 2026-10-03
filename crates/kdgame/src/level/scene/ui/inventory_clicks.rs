//! Интерфейс: клики по слотам инвентаря и торговли, взятие с земли и из ящиков.

use crate::level::scene::*;

impl GameScene {
    /// M8/B3-2: клик ЛКМ по слоту инвентаря — «клик взял, клик положил»
    /// (`docs/audit/m8/recon-drag-begin.md`, доказано дизассемблером; отпускания кнопки в
    /// оригинале нет вовсе). Пусто на курсоре -> [`crate::logic::slot_drag::take`]; непусто ->
    /// [`crate::logic::slot_drag::drop_into`]. Земля (`S_GROUND`) — особый случай ОБЕИХ веток:
    /// у неё нет собственного [`crate::logic::death::Inventory`] за собой, только
    /// [`Self::world_drops`], пересобираемый в [`Self::ground_under`] заново каждый кадр —
    /// [`crate::logic::slot_drag`] структурно не может этим владеть, и правильно, что не пытается
    /// (см. `slot_drag`'s own module doc про [`crate::logic::slot_drag::DropOutcome::NoStorage`]).
    ///
    /// ⚠️ **`can_use_scuba` здесь недоступен** — тот же пробел, что уже задокументирован у
    /// [`Self::pick_up_from_ground`]: `people.txt::can_use_scuba` не снят ни на одном поле
    /// [`PopulationPlacement`]. Передаётся `false`, и здесь это РЕАЛЬНАЯ неточность (в отличие от
    /// подъёма с земли, который никогда не бьёт по этой ветке): дропая скафандр в `S_BODY`,
    /// [`crate::logic::slots::Refusal::Scuba`] может отказать бойцу, который на самом деле обучен
    /// его носить. Записано, а не спрятано за похожим значением.
    pub(in crate::level::scene) fn click_inventory_slot(&mut self, x: i32, y: i32) {
        use crate::logic::slot_drag::{self, DropOutcome, TakeOutcome};
        use crate::logic::slot_view::SlotHit;
        use crate::logic::slots::StrategyKind;

        let Some(index) = self.selected else {
            return;
        };
        let Some(layout) = self.inventory_layout() else {
            return;
        };

        match self.held_item.take() {
            None => {
                // Take: `sub_5B0FB0`. Никакого предиката отказа -- оригинал спрашивает
                // `CanAccept` только у `Drop`.
                let Some(hit) = layout.hit(x, y) else {
                    return;
                };
                let SlotHit::Item { group, item } = hit else {
                    return;
                };
                let is_ground = layout
                    .groups
                    .get(group)
                    .is_some_and(|view| view.strategy.group.is_none());
                if is_ground {
                    self.take_from_ground(&layout, index, group, item, (x, y));
                    return;
                }
                // Блок A: слот, из которого предмет вот-вот уйдёт -- его ячейку помнить будет
                // нечему, иначе следующий предмет, попавший в этот слот, унаследовал бы чужое
                // место. Считается ДО взятия, пока раскладка ещё описывает нынешнее состояние.
                let source_slot = layout
                    .groups
                    .get(group)
                    .and_then(|view| view.items.get(item))
                    .map(|slot_item| slot_item.inventory_slot);
                let Some(placement) = self.try_body_mut(index) else {
                    return;
                };
                let outcome = slot_drag::take(&layout, hit, &mut placement.inventory, (x, y));
                // W1 ≙ `UsualSoundDecorator::Take` `sub_5B10B0` (вызов из `SEController::slot2`
                // `sub_5B26D0`, `0x48584C`): звук пары «взять» СТРАТЕГИИ ИСТОЧНИКА, только при
                // успехе внутреннего `Take` (`slot5 == 0` → перепрыгнуть,
                // `[ДИЗ 0x5B10C5..0x5B10CB]`).
                if let Some(def) = layout.groups.get(group).map(|view| view.strategy) {
                    self.play_take_cue(def, &outcome);
                }
                if !matches!(outcome, TakeOutcome::Nothing) {
                    if let Some(slot) = source_slot {
                        self.inventory_cells.forget(group, slot);
                    }
                }
                match outcome {
                    TakeOutcome::Took(held) => {
                        let icon = held.icon.clone();
                        self.held_item = Some(held);
                        // «на курсоре: {icon}» показывает ПУТЬ К РЕСУРСУ — порт-прибавка,
                        // живого отправителя в ленту у оригинала нет. Диагностика, только stderr.
                        self.tech_note(format!("на курсоре: {icon}"));
                    }
                    TakeOutcome::Money(amount) => {
                        // `sub_52C360`: деньги на курсор не уходят, они зачисляются в кошелёк.
                        self.purse.set(self.purse.amount() + amount);
                        self.tech_note(format!("подобрано {amount} монет"));
                    }
                    TakeOutcome::Nothing => {}
                }
            }
            Some(held) => {
                // Drop: `sub_5B1530` + `sub_5B0650`.
                //
                // Сцена разбирается на поля: телу правится инвентарь, а рядом читаются таблицы
                // предметов и боевой режим — см. [`Self::body_of_mut`].
                let Self {
                    entities,
                    item_tables,
                    combat_mode,
                    ..
                } = self;
                let combat_mode = *combat_mode;
                let Some(placement) = Self::body_of_mut(entities, index) else {
                    self.held_item = Some(held);
                    return;
                };
                let taker = crate::logic::slots::Taker {
                    move_points: placement.current_mp.unwrap_or(0),
                    wisdom: placement.wisdom + placement.wisdom_bonus,
                    strength: placement.strength.unwrap_or(0),
                    can_use_scuba: false, // см. doc-комментарий метода
                };
                let position = placement.position;
                let outcome = slot_drag::drop_into(
                    &layout,
                    &held,
                    (x, y),
                    &mut placement.inventory,
                    item_tables,
                    &taker,
                    combat_mode,
                );
                // W1 ≙ `UsualSoundDecorator` слот 7 `sub_5B1840` (вызов из
                // `SEController::slot3` `sub_5B26F0`): звук пары «положить» ПРИЁМНИКА при
                // успехе; отказ — `sub_5B27D0` (cue 18, коды 7/8 — 19); промах — молчание.
                // (Полевой доступ, не метод: `entities` из деструктуры держит `self`.)
                if let Some(variant) =
                    crate::logic::logic_sounds::drop_cue(&self.logic_sounds, &layout, &outcome)
                        .map(str::to_owned)
                {
                    self.sound.play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
                }
                match outcome {
                    // Блок A: ячейка приходит ОТ `drop_into` (`0x484E00`: клик её и посчитал),
                    // а не считается здесь второй раз -- иначе два вычисления одной величины
                    // разъехались бы при первой же правке любого из них.
                    DropOutcome::Placed {
                        slot,
                        group,
                        cell,
                        mp_spent,
                    } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        self.inventory_cells.remember(group, slot, cell);
                        // ≙ `sub_516F50`: размещение в группе 6 предмета
                        // kind 8 применяет его эффект к живым каналам `A` ТЕМ ЖЕ вызовом, что
                        // кладёт предмет (`0x51706B..0x51709E`: проверки группы/типа и
                        // `sub_516CD0` — внутри одной операции размещения).
                        let implant_group = layout
                            .groups
                            .get(group)
                            .is_some_and(|view| view.strategy.kind == StrategyKind::Implant);
                        if implant_group {
                            self.apply_implant_writer(index, &held.item);
                        }
                        self.tech_note(format!("предмет лёг в слот {slot} (-{mp_spent} ОЗ)"));
                    }
                    DropOutcome::Merged {
                        into_slot,
                        group,
                        cell,
                        merge,
                        mp_spent,
                    } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        // Приёмник никуда не переехал -- запись лишь подтверждает его ячейку.
                        self.inventory_cells.remember(group, into_slot, cell);
                        if merge.consumed {
                            self.tech_note("стопка слилась целиком");
                        } else {
                            // `Merge::changed` без `consumed`: оба предмета уже изменены оригиналом
                            // (`sub_5B2F50`'s own trap, `slots`' module doc), остаток остаётся на
                            // курсоре с новым счётчиком.
                            let mut remainder = held.clone();
                            if let carried::Carried::Ammo { count, .. } = &mut remainder.item {
                                *count = Some(merge.source);
                            }
                            self.held_item = Some(remainder);
                            self.tech_note("стопка приняла только часть -- остаток на курсоре");
                        }
                    }
                    DropOutcome::Swapped {
                        evicted,
                        slot,
                        group,
                        cell,
                        mp_spent,
                    } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        let icon = evicted.icon.clone();
                        // Вытесненный уехал на курсор -- его запись гасится ДО записи нового
                        // хозяина ячейки (у свопа обычно тот же слот, и порядок тогда важен).
                        self.inventory_cells
                            .forget(evicted.from_group, evicted.from_slot);
                        self.inventory_cells.remember(group, slot, cell);
                        self.held_item = Some(evicted);
                        // Своп ТОЖЕ размещает — `sub_5B1CF0` доходит до
                        // общего размещения (`sub_516F50` срабатывает и здесь). Обратного
                        // писателя у корпуса нет, поэтому бонус вытесненного импланта не
                        // откатывается (дока [`PopulationPlacement::receive_implant_bonus`]).
                        let implant_group = layout
                            .groups
                            .get(group)
                            .is_some_and(|view| view.strategy.kind == StrategyKind::Implant);
                        if implant_group {
                            self.apply_implant_writer(index, &held.item);
                        }
                        self.tech_note(format!("своп: на курсоре теперь {icon}"));
                    }
                    DropOutcome::Refused(refusal) => {
                        // `sub_5B1530` вернул 0 -- предмет остаётся на курсоре как есть, оригинал
                        // никуда его не убирает и не возвращает на старое место.
                        let key = crate::logic::slots::refusal_message(refusal).unwrap_or("");
                        self.held_item = Some(held);
                        self.tech_note(format!("не влезает: {key}"));
                    }
                    DropOutcome::Missed => {
                        self.held_item = Some(held);
                    }
                    // Патроны с курсора засыпаны в журнал ствола из слота рук
                    // (`HandsSlotStrategy`, `sub_5B1300` -> `sub_5B1890`): списать
                    // `mp2reload` БЕЗУСЛОВНО (гейт ОД внутри `drop_into` уже пройден — вне
                    // боя он молчит, списание остаётся), курсор оставить с остатком или
                    // вынутым старым журналом.
                    DropOutcome::WeaponLoad { mp_spent, cursor } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        self.held_item = cursor.map(|item| crate::logic::slot_drag::Held {
                            footprint: crate::logic::slots::footprint(&item, item_tables)
                                .unwrap_or((1, 1)),
                            icon: crate::logic::slot_view::icon_path(&item, item_tables)
                                .unwrap_or_else(|| crate::logic::slot_view::WRONG_IMAGE.to_owned()),
                            item,
                            // Источник сброса различает только землю (`slot_drag::source_of`);
                            // руки — не земля при любом индексе.
                            from_group: 0,
                            from_slot: 0,
                            grab: (0, 0),
                        });
                        match &self.held_item {
                            Some(held_back) => {
                                let icon = held_back.icon.clone();
                                self.tech_note(format!(
                                    "оружие заряжено (-{mp_spent} ОЗ), на курсоре: {icon}"
                                ));
                            }
                            None => {
                                self.tech_note(format!("оружие заряжено (-{mp_spent} ОЗ)"));
                            }
                        }
                    }
                    // Отказ загрузки (`sub_5B1890` ответил 0 при сложившейся паре
                    // «патрон + ствол»): журнал НЕ тронут, раунды никуда не переехали —
                    // «оружее заряжено» здесь лгало бы. Квирк оригинала сохранён: дебет
                    // `mp2reload` уже сделан (`sub_5B1300` списывает ДО `sub_5B1890` и
                    // его нулевой ответ отбрасывает), пачка остаётся на курсоре. Причина —
                    // в ленту: у оригинала сообщений об загрузке нет вовсе (ключа `str_res`
                    // нет), эта строка — порт-подсказка игроку, а не игровой код.
                    DropOutcome::WeaponLoadRefused { mp_spent, reason } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        self.held_item = Some(held);
                        let why = match reason {
                            crate::logic::slot_drag::LoadRefusal::ForeignMagazine { loaded } => {
                                format!(
                                    "в журнале {loaded} — не тот патрон; сначала разряди \
                                     (кнопка «Разрядить»)"
                                )
                            }
                            crate::logic::slot_drag::LoadRefusal::UntrackedMagazine => {
                                "журнал без счётчика — загрузка невозможна".to_owned()
                            }
                        };
                        self.tech_note(why);
                    }
                    DropOutcome::NoStorage { group } => {
                        let kind = layout.groups.get(group).map(|view| view.strategy.kind);
                        if kind == Some(StrategyKind::Ground) {
                            let icon = held.icon.clone();
                            self.world_drops.add(held.item.clone(), position);
                            // W1: укладка на землю — пара (11, `drop_to_ground` →
                            // `interface/ground`); [ВЫВ] — потребитель пары в образе не
                            // прочитан (см. `logic::logic_sounds`).
                            if let Some(variant) =
                                self.logic_sounds.put_variant_for_id(6).map(str::to_owned)
                            {
                                self.sound.play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
                            }
                            self.tech_note(format!("предмет брошен на землю: {icon}"));
                        } else {
                            // `S_TRADE` не привязан в `INVENTORY_SLOT_BINDINGS` и с этого экрана
                            // недостижим; если это всё же когда-нибудь изменится, предмет остаётся
                            // на курсоре, а не пропадает молча.
                            self.held_item = Some(held);
                        }
                    }
                }
            }
        }
    }

    /// **≙ `sub_516F50(H, group, item)`** — писатель имплантов: предмет
    /// kind 8 (`ImplantThing`, ≙ [`carried::Carried::Implant`]), размещённый в группе 6
    /// (`S_IMPLANT`), читает из info тип и величину и проводит их в живые каналы `A` через
    /// [`PopulationPlacement::receive_implant_bonus`] ≙ `sub_516CD0`. Ничего не делает для
    /// прочих предметов и для импланта без величины (`basic_effect = None` — «-» таблицы,
    /// не ноль) и с незнакомым типом эффекта (у `sub_516CD0` нет ветки умолчания).
    ///
    /// ⚠️ Проверка `status` здесь ОТСУТСТВУЕТ нарочно — её нет и в оригинале (`0x516F50`
    /// читает только тип/величину; «классификация предмета должна произойти выше»). На
    /// шипнутых данных ненаблюдаемо: все 12 строк `equipment.txt` с эффектом на носимом
    /// `amplifier` несут `status = always`.
    pub(in crate::level::scene) fn apply_implant_writer(
        &mut self,
        index: usize,
        item: &carried::Carried,
    ) {
        if !matches!(item, carried::Carried::Implant(_)) {
            return;
        }
        let Some(info) = item.equipment(&self.item_tables) else {
            return;
        };
        let Some(channel) = crate::logic::implants::effect_channel(&info.basic_effect_type) else {
            return;
        };
        let Some(amount) = info.basic_effect else {
            return;
        };
        if let Some(placement) = self.try_body_mut(index) {
            placement.receive_implant_bonus(channel, amount);
        }
    }

    /// M8/B3-3: `TradeScreen`'s own click — the same «клик взял, клик положил» loop
    /// [`Self::click_inventory_slot`] runs, over [`Self::trade_layout`] instead of
    /// [`Self::inventory_layout`]. Kept as its own method rather than folded into that one:
    /// `TradeScreen` has TWO `None`-group rows (`S_TRADE`, `S_GROUND`) where `InventoryScreen` has
    /// one, so every `NoStorage` branch needs a THIRD arm this screen's sibling does not, and
    /// bolting that onto the proven M8/B3-2 method would be exactly the kind of touch this task's
    /// own brief forbids ("logic/slot_drag.rs … Читай оба перед работой" — not "переписывай").
    pub(in crate::level::scene) fn click_trade_slot(&mut self, x: i32, y: i32) {
        use crate::logic::slot_drag::{self, DropOutcome, TakeOutcome};
        use crate::logic::slot_view::SlotHit;
        use crate::logic::slots::StrategyKind;

        let Some(index) = self.selected else {
            return;
        };
        let Some(layout) = self.trade_layout() else {
            return;
        };

        match self.held_item.take() {
            None => {
                let Some(hit) = layout.hit(x, y) else {
                    return;
                };
                let SlotHit::Item { group, item } = hit else {
                    return;
                };
                let kind = layout.groups.get(group).map(|view| view.strategy.kind);
                match kind {
                    Some(StrategyKind::Ground) => {
                        self.take_from_ground(&layout, index, group, item, (x, y));
                        return;
                    }
                    Some(StrategyKind::Market) => {
                        self.take_from_counter(&layout, group, item, (x, y));
                        return;
                    }
                    _ => {}
                }
                // Блок A: см. `Self::click_inventory_slot` -- та же гашение записи об ушедшем
                // слоте, только над `Self::trade_cells`.
                let source_slot = layout
                    .groups
                    .get(group)
                    .and_then(|view| view.items.get(item))
                    .map(|slot_item| slot_item.inventory_slot);
                let Some(placement) = self.try_body_mut(index) else {
                    return;
                };
                let outcome = slot_drag::take(&layout, hit, &mut placement.inventory, (x, y));
                // W1: тот же декоратор Take, что у инвентарного брата выше.
                if let Some(def) = layout.groups.get(group).map(|view| view.strategy) {
                    self.play_take_cue(def, &outcome);
                }
                if !matches!(outcome, TakeOutcome::Nothing) {
                    if let Some(slot) = source_slot {
                        self.trade_cells.forget(group, slot);
                    }
                }
                match outcome {
                    TakeOutcome::Took(held) => {
                        let icon = held.icon.clone();
                        self.held_item = Some(held);
                        // «на курсоре: {icon}» показывает ПУТЬ К РЕСУРСУ — порт-прибавка,
                        // живого отправителя в ленту у оригинала нет. Диагностика, только stderr.
                        self.tech_note(format!("на курсоре: {icon}"));
                    }
                    TakeOutcome::Money(amount) => {
                        self.purse.set(self.purse.amount() + amount);
                        self.tech_note(format!("подобрано {amount} монет"));
                    }
                    TakeOutcome::Nothing => {}
                }
            }
            Some(held) => {
                // Заимствование по частям — как у брата-обработчика выше.
                let Self {
                    entities,
                    item_tables,
                    combat_mode,
                    ..
                } = self;
                let combat_mode = *combat_mode;
                let Some(placement) = Self::body_of_mut(entities, index) else {
                    self.held_item = Some(held);
                    return;
                };
                let taker = crate::logic::slots::Taker {
                    move_points: placement.current_mp.unwrap_or(0),
                    wisdom: placement.wisdom + placement.wisdom_bonus,
                    strength: placement.strength.unwrap_or(0),
                    can_use_scuba: false, // см. doc-комментарий `Self::click_inventory_slot`
                };
                let position = placement.position;
                let outcome = slot_drag::drop_into(
                    &layout,
                    &held,
                    (x, y),
                    &mut placement.inventory,
                    item_tables,
                    &taker,
                    combat_mode,
                );
                // W1: декоратор Put `sub_5B1840` — как у брата выше (у этого экрана своя
                // раскладка с прилавком, звук берётся у группы-приёмника); полевой доступ —
                // из-за деструктуры `entities`.
                if let Some(variant) =
                    crate::logic::logic_sounds::drop_cue(&self.logic_sounds, &layout, &outcome)
                        .map(str::to_owned)
                {
                    self.sound.play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
                }
                match outcome {
                    // Блок A: ячейка -- из `drop_into`, в СКЛЕЕННОЙ нумерации групп
                    // (`Self::trade_layout` перенумеровала карманы, и `drop_into` уже отвечает в
                    // ней же). Обратный перевод делает `CellMemory::rebased` при следующей сборке.
                    DropOutcome::Placed {
                        slot,
                        group,
                        cell,
                        mp_spent,
                    } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        self.trade_cells.remember(group, slot, cell);
                        self.tech_note(format!("предмет лёг в слот {slot} (-{mp_spent} ОЗ)"));
                    }
                    DropOutcome::Merged {
                        into_slot,
                        group,
                        cell,
                        merge,
                        mp_spent,
                    } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        self.trade_cells.remember(group, into_slot, cell);
                        if merge.consumed {
                            self.tech_note("стопка слилась целиком");
                        } else {
                            let mut remainder = held.clone();
                            if let carried::Carried::Ammo { count, .. } = &mut remainder.item {
                                *count = Some(merge.source);
                            }
                            self.held_item = Some(remainder);
                            self.tech_note("стопка приняла только часть -- остаток на курсоре");
                        }
                    }
                    DropOutcome::Swapped {
                        evicted,
                        slot,
                        group,
                        cell,
                        mp_spent,
                    } => {
                        placement.current_mp = placement.current_mp.map(|mp| mp - mp_spent);
                        let icon = evicted.icon.clone();
                        self.trade_cells
                            .forget(evicted.from_group, evicted.from_slot);
                        self.trade_cells.remember(group, slot, cell);
                        self.held_item = Some(evicted);
                        self.tech_note(format!("своп: на курсоре теперь {icon}"));
                    }
                    DropOutcome::Refused(refusal) => {
                        let key = crate::logic::slots::refusal_message(refusal).unwrap_or("");
                        self.held_item = Some(held);
                        self.tech_note(format!("не влезает: {key}"));
                    }
                    DropOutcome::Missed => {
                        self.held_item = Some(held);
                    }
                    // ⛔ Недостижимо на этом экране: загрузка патронов живёт в группе рук
                    // (`StrategyKind::Hands`), а раскладка торговли рук не содержит
                    // (`TRADE_SLOT_BINDINGS`). Предмет остаётся на курсоре — как при любом
                    // отказе, а не исчезает молча.
                    DropOutcome::WeaponLoad { .. } | DropOutcome::WeaponLoadRefused { .. } => {
                        self.held_item = Some(held);
                    }
                    DropOutcome::NoStorage { group } => {
                        let kind = layout.groups.get(group).map(|view| view.strategy.kind);
                        match kind {
                            Some(StrategyKind::Ground) => {
                                let icon = held.icon.clone();
                                self.world_drops.add(held.item.clone(), position);
                                // W1: как у инвентарного брата — `drop_to_ground`.
                                if let Some(variant) =
                                    self.logic_sounds.put_variant_for_id(6).map(str::to_owned)
                                {
                                    self.sound.play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
                                }
                                self.tech_note(format!("предмет брошен на землю: {icon}"));
                            }
                            Some(StrategyKind::Market) => {
                                // `S_TRADE`: `MarketSlotDecorator` slots 5/7 -- drop into the
                                // selling area, `sub_589230`'s own recompute of `sale_cost` is
                                // this port's `Self::sync_in_game_screens` (recomputed every
                                // frame, not pushed from here).
                                // (D22/`589060`): вместе с предметом
                                // запоминается, КТО его выложил (`index` — выделенный на
                                // момент клика) — возврат непроданного идёт ему, а не
                                // «нынешнему выделенному» при закрытии.
                                let icon = held.icon.clone();
                                self.trade_counter.push(CounterLot {
                                    owner: index,
                                    item: held.item.clone(),
                                });
                                // W1: укладка на прилавок удалась — «положить» пары
                                // прилавка (13, `drop_to_market` → `interface/market`).
                                if let Some(variant) =
                                    self.logic_sounds.put_variant_for_id(7).map(str::to_owned)
                                {
                                    self.sound.play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
                                }
                                self.tech_note(format!("на прилавок: {icon}"));
                            }
                            _ => {
                                self.held_item = Some(held);
                            }
                        }
                    }
                }
            }
        }
    }

    /// M8/B3-3: `S_TRADE`'s own `Take` — the counter's mirror of [`Self::take_from_ground`].
    /// `S_TRADE` has no [`crate::logic::death::Inventory`] behind it either (this method's own
    /// doc), only [`Self::trade_counter`], so [`crate::logic::slot_drag::take`] is just as
    /// inapplicable here as it is there — and for the same reason, no refusal predicate: only
    /// `Drop` ever asks `CanAccept`.
    pub(in crate::level::scene) fn take_from_counter(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        group: usize,
        item: usize,
        cursor: (i32, i32),
    ) {
        let Some(slot_item) = layout
            .groups
            .get(group)
            .and_then(|view| view.items.get(item))
        else {
            return;
        };
        let counter_index = slot_item.inventory_slot;
        if counter_index >= self.trade_counter.len() {
            return;
        }
        let held = crate::logic::slot_drag::Held {
            item: self.trade_counter.remove(counter_index).item,
            from_group: group,
            from_slot: counter_index,
            footprint: slot_item.footprint,
            icon: slot_item.icon.clone(),
            grab: (cursor.0 - slot_item.rect[0], cursor.1 - slot_item.rect[1]),
        };
        let icon = held.icon.clone();
        self.held_item = Some(held);
        // W1: приём у прилавка удался — звук пары «взять» стратегии прилавка (12,
        // `drag_from_market` → `interface/pickup`). Точка `Take` прилавка живёт в сцене, а не
        // в `slot_drag`, — и звук играет здесь, как у оригнала играл бы декоратор прилавка.
        if let Some(variant) = self.logic_sounds.take_variant_for_id(7).map(str::to_owned) {
            self.sound.play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
        }
        self.tech_note(format!("снято с прилавка: {icon}"));
    }

    /// M8/B3-2: земля — особый случай `Take`. У `S_GROUND` нет собственного
    /// [`crate::logic::death::Inventory`] (эту группу [`Self::inventory_layout`] заново собирает
    /// из [`Self::world_drops`] каждый кадр — [`Self::ground_under`]), так что
    /// [`crate::logic::slot_drag::take`] тут неприменим буквально: он умеет вынимать только из
    /// живого `Inventory`. Оригинал не проверяет ничего при взятии в любом случае (только `Drop`
    /// зовёт `CanAccept`), так что здесь и не должно быть предиката отказа — только снятие с земли
    /// на курсор.
    pub(in crate::level::scene) fn take_from_ground(
        &mut self,
        layout: &crate::logic::slot_view::SlotLayout,
        body_index: usize,
        group: usize,
        item: usize,
        cursor: (i32, i32),
    ) {
        let Some(placement) = self.try_body(body_index) else {
            return;
        };
        let Some(slot_item) = layout
            .groups
            .get(group)
            .and_then(|view| view.items.get(item))
        else {
            return;
        };
        let ground_index = slot_item.inventory_slot;
        let entries = self.ground_entries_under(placement);
        let Some((entry, ground_item)) = entries.get(ground_index).cloned() else {
            return;
        };
        // W1: взятие с земли (пол/ящик/полка трупа) прошло — все ветки ниже безусловны и
        // успешны, звук пары земли `drag_from_ground` (10, `interface/pickup`) играется
        // один раз здесь. ⚠️ Сам `GroundSoundDecorator` cue-таблицей не играет (его слоты
        // 5/7 зовут чужой объект, `sub_5B0F80`/`sub_5B12C0`); пара зарегистрирована фабрикой
        // §2.6, её потребитель в образе не прочитан (кандидаты `sub_56E200`/`sub_56E240`) —
        // [ВЫВ], подробнее в доке `logic::logic_sounds`.
        if let Some(variant) = self.logic_sounds.take_variant_for_id(6).map(str::to_owned) {
            self.sound.play_ui_oneshot(sound::GROUP_LOGIC_2D, &variant);
        }
        // Активна полка ЯЩИКА -- предмет уходит из [`Self::storebox`], а не из
        // реестра пола. Деньги и тут не ходят на курсоре: они зачисляются в кошелёк отряда
        // (`sub_52C360`, тот же исход `TakeOutcome::Money`, что у денег со слотов).
        if self.storebox_open && self.storebox.is_some() {
            let Some(state) = &mut self.storebox else {
                return;
            };
            if let carried::Carried::Money(Some(amount)) = ground_item {
                state.items.remove(ground_index);
                let before = self.purse.amount();
                self.purse.set(before.saturating_add(amount));
                self.tech_note(format!("подобрано {amount} монет"));
            } else {
                let taken = state.items.remove(ground_index);
                let held = crate::logic::slot_drag::Held {
                    item: taken,
                    from_group: group,
                    from_slot: ground_index,
                    footprint: slot_item.footprint,
                    icon: slot_item.icon.clone(),
                    grab: (cursor.0 - slot_item.rect[0], cursor.1 - slot_item.rect[1]),
                };
                let icon = held.icon.clone();
                self.held_item = Some(held);
                self.tech_note(format!("взято из ящика: {icon}"));
            }
            return;
        }
        // Активна полка ТРУПА (`UsualGround` окна `sub_572110`) -- запись
        // реестра освобождается, деньги уходят в кошелёк отряда (`sub_52C360`), вещь
        // встаёт на курсор. У оригинала `GroundBin` окна — DragDrop-стратегия, и деньги
        // (kind 64) на курсоре не ходят нигде.
        if self.corpse_shelf.is_some() {
            self.take_corpse_shelf_item(entry, ground_item);
            return;
        }
        // Деньги с ПОЛА тоже не ходят на курсор — «kind 64 не ходит на
        // курсоре нигде»: полка ящика и полка трупа платят в кошелёк (`sub_52C360`),
        // ветка пола замыкает тройку. Сценарий владельца (скрин 2026-09-08): деньги
        // на нижней полке листа персонажа кликом не брались.
        if let carried::Carried::Money(Some(amount)) = ground_item {
            self.world_drops.take(entry);
            let before = self.purse.amount();
            self.purse.set(before.saturating_add(amount));
            self.tech_note(format!("подобрано {amount} монет"));
            return;
        }
        let held = crate::logic::slot_drag::Held {
            item: ground_item,
            from_group: group,
            from_slot: ground_index,
            footprint: slot_item.footprint,
            icon: slot_item.icon.clone(),
            grab: (cursor.0 - slot_item.rect[0], cursor.1 - slot_item.rect[1]),
        };
        self.world_drops.take(entry);
        let icon = held.icon.clone();
        self.held_item = Some(held);
        self.tech_note(format!("поднято с земли: {icon}"));
    }

    /// Хвост взятия с полки трупа — общий для клика по слоту `S_GROUND`
    /// ([`Self::take_from_ground`]) и шва харнесса ([`Self::debug_take_from_corpse_shelf`]).
    /// Деньги (kind 64) в кошелёк отряда — `sub_52C360`, тот же исход, что у денег со
    /// слотов и полки ящика; вещь — на курсор (у мирового взятия нет раскладки-источника,
    /// `from_group`/`from_slot` = 0 — прецедент `WeaponLoad` в [`Self::handle_drop`]).
    pub(in crate::level::scene) fn take_corpse_shelf_item(
        &mut self,
        entry: usize,
        ground_item: carried::Carried,
    ) {
        if let carried::Carried::Money(Some(amount)) = ground_item {
            self.world_drops.take(entry);
            let before = self.purse.amount();
            self.purse.set(before.saturating_add(amount));
            self.tech_note(format!("подобрано {amount} монет"));
            return;
        }
        let item_tables = self.item_tables.clone();
        let held = crate::logic::slot_drag::Held {
            footprint: crate::logic::slots::footprint(&ground_item, &item_tables).unwrap_or((1, 1)),
            icon: crate::logic::slot_view::icon_path(&ground_item, &item_tables)
                .unwrap_or_else(|| crate::logic::slot_view::WRONG_IMAGE.to_owned()),
            item: ground_item,
            from_group: 0,
            from_slot: 0,
            grab: (0, 0),
        };
        self.world_drops.take(entry);
        let icon = held.icon.clone();
        self.held_item = Some(held);
        self.tech_note(format!("поднято с земли: {icon}"));
    }

    /// Забрать из активного окна-хранилища ПРЯМО В РЮКЗАК бойца — общая
    /// цепочка [`Self::pick_up_from_ground`] (`facts_for` -> `can_take` -> `mp_cost` ->
    /// `insert`, группа «рюкзак»); деньги — в кошелёк отряда (`sub_52C360`, как у денег
    /// со слотов). Клик по полке в окне ведёт предмет на курсор (тот же тракт, что у
    /// пола — [`Self::take_from_ground`]); этот вход — однобаночный подъём, тот же
    /// смысл, что `KeyZ` у пола.
    pub(in crate::level::scene) fn take_from_box(&mut self, index: usize) -> bool {
        if self.player_input_locked() {
            return false;
        }
        let Some(item) = self
            .storebox
            .as_ref()
            .and_then(|state| state.items.first())
            .cloned()
        else {
            return false;
        };
        if let carried::Carried::Money(Some(amount)) = item {
            let Some(state) = &mut self.storebox else {
                return false;
            };
            state.items.remove(0);
            let before = self.purse.amount();
            self.purse.set(before.saturating_add(amount));
            eprintln!(
                "kdr level {}: taken from the box: money({amount}) -- purse {before} -> {}",
                self.level_name,
                self.purse.amount()
            );
            self.tech_note(format!("подобрано {amount} монет"));
            return true;
        }
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        let Some(facts) = crate::logic::slots::facts_for(&item, &self.item_tables) else {
            eprintln!(
                "kdr level {}: body #{index} cannot weigh {item:?} -- no item-table record",
                self.level_name
            );
            return false;
        };
        let taker = crate::logic::slots::Taker {
            move_points: placement.current_mp.unwrap_or(0),
            wisdom: placement.wisdom + placement.wisdom_bonus,
            strength: placement.strength.unwrap_or(0),
            can_use_scuba: false,
        };
        let group = crate::logic::death::Group::Backpack;
        let refusal = crate::logic::slots::can_take(
            crate::logic::slots::Source::Ground,
            &taker,
            &facts,
            group.code(),
            false,
            self.combat_mode,
        );
        if !refusal.allowed() {
            let key = crate::logic::slots::refusal_message(refusal).unwrap_or("");
            eprintln!(
                "kdr level {}: body #{index} refuses {item:?} -- {refusal:?} ({key}) -- sub_527F80",
                self.level_name
            );
            return false;
        }
        let cost = crate::logic::slots::mp_cost(
            crate::logic::slots::Source::Ground,
            group.code(),
            facts.kind,
            facts.weight,
            facts.equip,
            false,
        );
        let Some(placement) = self.try_body_mut(index) else {
            return false;
        };
        placement.current_mp = placement.current_mp.map(|mp| mp - cost);
        let slot = match placement.inventory.insert(group, item.clone()) {
            Ok(slot) => slot,
            Err(full) => {
                eprintln!(
                    "kdr level {}: body #{index} has nowhere to put {item:?}: {full}",
                    self.level_name
                );
                return false;
            }
        };
        if let Some(state) = &mut self.storebox {
            state.items.remove(0);
        }
        eprintln!(
            "kdr level {}: body #{index} took {item:?} from the box into slot {slot} for {cost} MP \
             (weight {:.2} kg) -- sub_5275C0",
            self.level_name, facts.weight
        );
        true
    }
}
