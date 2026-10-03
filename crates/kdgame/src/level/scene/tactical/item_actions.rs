//! Тактика: лечение, перезарядка, разрядка, подбор с земли.

use crate::level::scene::*;

impl GameScene {
    /// Единая проверка лечения: те же шаги в том же порядке, что у [`Self::use_medikit`] (⟲ `sub_569350` → `sub_52E540`): АКТИВНАЯ аптечка ([`carried::active_medikit_slot`] ≙ `sub_516A10(info, 32)`: активный предмет — слот рук, аптечка в рюкзаке лечению не подлежит; прежний [`carried::medikit_slot`] сканировал весь инвентарь, это опровергнуто), её строка в `equipment.txt`, эффект, заряд (свой экземпляра поверх строкового), цена МП активации — и гейт «в бою МП меньше цены» с отказом `aiu_no_mps_for_treat` ДО списания заряда ([`TreatmentVerdict::OutOfMovePoints`]). Клик и вторая строка подсказки курсора ([`Self::cursor_hint_lines`]) читают ОДИН этот вердикт — вторых копий гейтов нет.
    #[must_use]
    pub(in crate::level::scene) fn treatment_verdict(&self, index: usize) -> TreatmentVerdict {
        let no_medikit = TreatmentVerdict::NoMedikit;
        let Some(placement) = self.try_body(index) else {
            return no_medikit;
        };
        let Some((slot, carried_charge)) = carried::active_medikit_slot(&placement.inventory)
        else {
            return no_medikit;
        };
        let Some(record) = placement
            .inventory
            .slot(slot)
            .and_then(|item| item.equipment(&self.item_tables))
        else {
            return no_medikit;
        };
        let Some(effect) = record.basic_effect else {
            return no_medikit;
        };
        // Заряд экземпляра, когда он задан спеллингом спавна, иначе строковый; не задан ни тот ни другой — лечить нечем (то же `?`, что в `use_medikit`).
        let Some(charge) = carried_charge.or(record.charge) else {
            return no_medikit;
        };
        let price = record.mp_to_activate.unwrap_or(0);
        if self.combat_mode() && placement.current_mp.is_some_and(|live| live < price) {
            return TreatmentVerdict::OutOfMovePoints;
        }
        TreatmentVerdict::Dose {
            slot,
            effect,
            charge,
            price,
        }
    }

    /// Применить первую аптечку тела `index` к нему самому — `sub_52E540` через [`crate::logic::treatment::treat`]. Лечение `min(equipment.basic_effect, charge)`, заряд списывается ровно на это, кламп [`crate::logic::health::Health::apply_delta`] режет по `max` — всё это `treatment`; шов добавляет три поиска оригинала вокруг: какой предмет ([`crate::logic::carried::medikit_slot`]), что говорит его строка, и запись остатка заряда назад в предмет.
    /// Что НЕ смоделировано (ничего не выдумано):
    /// * МП не списываются: колонка `mp_to_activate` в `equipment.txt` есть, но кода, который её списывает при использовании снаряжения, разведка не нашла; выстрел платит МП, потому что цену доказывает `sub_53AFE0`, лечение бесплатно, пока списание не найдено;
    /// * нет проверки радиуса и лечения других: `sub_52E540` принимает пациента аргументом, значит оригинал лечит и других, но какой селектор выбирает пациента и нужна ли смежность — не прочитано; самолечение — единственный случай без неразведанного правила;
    /// * аптечка, опустошённая до нуля, УНИЧТОЖАЕТСЯ: слот 6 `TreatmentManager` (`sub_56FED0`) удаляет и уничтожает опустевшую аптечку после операции, она не остаётся предметом с зарядом `0` (его [`crate::logic::treatment::treat`] всё равно бы отказал);
    /// * вечные импланты (`metabolism_accelerator` +6, `auto_medikit` +9) не тикают: [`crate::logic::treatment`] называет тик единственным неразрешённым звеном до рабочей регенерации, и шов его не выдумывает.
    /// `None`, когда у тела нет аптечки, её строки нет или нет `basic_effect`, заряд потрачен или тело уже целое.
    pub(in crate::level::scene) fn use_medikit(
        &mut self,
        index: usize,
    ) -> Option<crate::logic::treatment::Treatment> {
        // Самолечение: лекарь и пациент — одно тело.
        self.treat(index, index)
    }

    /// `sub_52E540`: заряд и МП — ЛЕЧАЩЕГО, ОЗ — ПАЦИЕНТУ. У лечения другого (TreatmentCursorMgr) это две разные стороны, у самолечения/K — одно тело. Гейт — [`Self::treatment_verdict`] лекаря: клик и подсказка курсора читают одну проверку.
    pub(in crate::level::scene) fn treat(
        &mut self,
        healer: usize,
        patient: usize,
    ) -> Option<crate::logic::treatment::Treatment> {
        // Вход только игрока (`TreatmentManager` у оригинала, достаётся через `runManager`), поэтому гейт здесь, а не на месте клавиши — [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let (slot, effect, charge, price) = match self.treatment_verdict(healer) {
            TreatmentVerdict::Dose {
                slot,
                effect,
                charge,
                price,
            } => (slot, effect, charge, price),
            TreatmentVerdict::NoMedikit => return None,
            TreatmentVerdict::OutOfMovePoints => {
                self.post_message(self.strings.get("aiu_no_mps_for_treat").to_owned());
                return None;
            }
        };
        // Пациент: ОЗ (и только ОЗ) — его.
        let placement = self.try_body(patient)?;
        let mut health = placement.health?;
        let at = placement.position;
        let placement = self.try_body_mut(patient)?;
        let done = crate::logic::treatment::treat(
            &mut health,
            &mut placement.stat_penalties,
            effect,
            charge,
        )?;
        placement.health = Some(health);
        // Лекарь: МП и заряд аптечки — его (`sub_518DF0` — расход MP лечащего).
        let healer_placement = self.try_body_mut(healer)?;
        if price > 0 {
            if let Some(live) = healer_placement.current_mp {
                healer_placement.current_mp = Some(live - price.min(live));
            }
        }
        carried::set_medikit_charge(&mut healer_placement.inventory, slot, done.remaining_charge);
        if done.remaining_charge == 0 {
            // ≙ слот 6 `TreatmentManager` (`sub_56FED0`): ПОСЛЕ завершённой операции опустевшая аптечка удаляется и УНИЧТОЖАЕТСЯ, а не остаётся предметом с зарядом 0 (`docs/audit/2026-09-11-recon-contracts.md` §4). Изъятие — [`crate::logic::death::Inventory::take`] (`sub_51F670`), как прочие изъятия, чтобы инвентарь и иконки не рассинхронизировались.
            self.try_body_mut(healer)?.inventory.take(slot);
        }
        // ≙ шаги 4–5: сообщение «aiu_got_health» и эффект `hit_medikit` на пациенте (`sub_529C10` → `sub_547070`); пересчёт живых каналов (`sub_526BE0`, +Δ лечения) — той же парой, что `sub_526B50` внутри `treat`.
        if done.restored > 0 {
            self.announce_healing(at);
        }
        self.wound_channels_after_health_change(patient, done.restored, health);
        Some(done)
    }

    /// ≙ `sub_529C10` — «пациенту стало лучше»: сообщение `aiu_got_health` и эффект `hit_medikit` в точке пациента (слои 31/33 живут в наборе GROUND, точка сажается на землю под ним — `sub_547070`). Общий хвост лечения: им пользуются аптечка ([`Self::use_medikit`]) и регенерация импланта в начале хода тела (конец `sub_530710`) — у оригинала ОДНА функция.
    pub(in crate::level::scene) fn announce_healing(&mut self, at: [f32; 3]) {
        self.post_message(self.strings.get("aiu_got_health").to_owned());
        // Хит-тханк (`sub_546EA0`): слои 31/33 живут в наборе GROUND, точка сажается на землю под пациентом. `sub_547070` передаёт позицию пациента и как `to`, и как `from` ([ДИЗ] `0x5470EB..0x5470ED` — три push одного адреса): направление вырождено, декаль MarkEffect живёт на посадочной z + 0.1 ([`effects::MARK_GROUND_LIFT`]).
        let ground = self.ground_z_at(at);
        let clock = self.clock_seconds;
        self.effects
            .play_ground(&self.effect_table, "hit_medikit", at, at, ground, clock);
    }

    /// Перезарядить оружие тела `index` — `sub_568A90` за собственным предикатом `sub_566AD0`, через [`crate::logic::carried::can_reload`] и [`crate::logic::carried::reload`]. Без этого магазин мог только убывать: порт умел тратить патроны и не умел возвращать, оружие опустошалось раз и навсегда — хуже, чем не учитывать боеприпасы вовсе. Три шага оригинала в его порядке:
    /// 1. предикат `sub_566AD0`: оба места вызова действия зовут его первым, он же серит кнопку интерфейса; отказанное тело ничего не перезаряжает и ничего не платит;
    /// 2. цена: колонка `mp2reload` в `weapons.txt` (`WeaponInfo+0xF4`, `sub_537F50`) через [`crate::logic::carried::reload_affordable`]: вне боя баланс не спрашивается, в бою телу без цены отказывают `aui_no_movepnts` («Не хватает ходов!»). Списание БЕЗУСЛОВНО, и на пути вне боя тоже — поэтому здесь просто вычитание, а не внутри гейта;
    /// 3. патроны: [`crate::logic::carried::reload`] заполняет до ёмкости магазина из стольких совместимых стопок, сколько нужно.
    /// ОТСТУПЛЕНИЕ: КЛАВИША — добавка порта: оригинал перезаряжает кнопкой нижней панели (`GameFormDetail::ReloadButtonSelector`, `sub_572E10`), интерфейса у порта нет — как у `KeyB`/`KeyC`/`KeyM`/`KeyH`/`KeyV`/`KeyX`. Возвращает, что сдвинулось, или `None` (с причиной в логе).
    pub(in crate::level::scene) fn reload_body(
        &mut self,
        index: usize,
    ) -> Option<crate::logic::carried::Reload> {
        let placement = self.try_body(index)?;
        // Шаг 1 `sub_566AD0` — `sub_516A10(storage, 1)`: АКТИВНЫЙ предмет, отфильтрованный классом оружия, а не скан рук. При поднятом флаге быстрого доступа тело перезаряжает ствол, на котором курсор, и вообще ничего, пока курсор на гранате.
        let weapon_slot = Self::active_item_slot_of(placement, carried::class::WEAPON);
        // Причина отказа названа, а не спрятана в общий текст: «трофейный ствол с ЧУЖИМ пустым журналом — E молчит, игрок не знает, что сначала нужна разрядка» сидел в безымянном `false` (`sub_566AD0` кода отказа не даёт, вопрос лишь гасит кнопку; [`carried::ReloadBlocker`] — порт-словарь его вопросов).
        let blocker = weapon_slot.and_then(|slot| {
            carried::reload_blocker(&placement.inventory, &self.item_tables, slot)
        });
        if let Some(blocker) = blocker {
            let hint = match &blocker {
                carried::ReloadBlocker::ForeignMagazine { loaded } => {
                    format!(" -- the magazine holds {loaded}, unload it first (the unload button)")
                }
                _ => String::new(),
            };
            eprintln!(
                "kdr level {}: body #{index} cannot reload: {blocker:?}{hint} -- sub_566AD0",
                self.level_name
            );
            return None;
        }
        let weapon_slot = weapon_slot?;
        // Предикат уже установил, что слот держит оружие, строку которого несёт таблица, поэтому поиск не провалится: он здесь за ценой, не за проверкой.
        let (weapon, _ammo) = Self::body_weapon(placement, &self.item_tables)?;
        let cost = weapon.mp_to_reload;
        let balance = placement.current_mp.unwrap_or(0);
        if !carried::reload_affordable(balance, cost, self.combat_mode) {
            eprintln!(
                "kdr level {}: body #{index} cannot afford a reload (needs {cost} MP, has \
                 {balance}) -- aui_no_movepnts",
                self.level_name
            );
            return None;
        }
        // Заимствование по частям: телу правится инвентарь, таблицы предметов читаются рядом.
        let Self {
            entities,
            item_tables,
            ..
        } = self;
        let placement = Self::body_of_mut(entities, index)?;
        // Безусловно, как `sub_518DF0(unit, -mp2reload)`: вне боя гейт выше не кусает, а это всё равно идёт.
        placement.current_mp = placement.current_mp.map(|mp| mp - cost);
        let done = carried::reload(&mut placement.inventory, item_tables, weapon_slot)?;
        eprintln!(
            "kdr level {}: body #{index} reloaded {} {} -> {} (capacity), {cost} MP, drawn from \
             {:?}, emptied {:?}",
            self.level_name, done.ammo, done.before, done.after, done.drawn_from, done.emptied
        );
        // Телеметрия headless-прогона: сценарий закрепляет перезарядку настоящим путём ввода (`press E` → `HudAction::Reload` → сюда).
        self.note_trace(
            "reload",
            Some(index),
            None,
            format!(
                "ammo={} before={} after={} cost={cost}",
                done.ammo, done.before, done.after
            ),
        );
        Some(done)
    }

    /// Разрядить оружие выделенного тела — кнопка `unload` экрана инвентаря («Разрядить», `InventoryScreen.txt`; `is_tip_unload`), ≙ `sub_5B2CF0` (`InventoryFormImp3`, диспетчер команд `sub_58A560` case 1; та же операция у `ShopFormImp` case 0, `docs/audit/recon-reload-and-visibility-keys.md` §2). В порядке оригинала:
    /// 1. курсор должен быть свободен: `sub_4FB390(*(держатель_курсора + 24)) == 0` (тип «пусто»); с занятым курсором разрядка молча не выполняется;
    /// 2. оружие — из группы рук (`sub_520630(инвентарь, …, 3, 1)`, первый предмет): у не-ствола журнала нет, ветка сама не пойдёт; порт берёт первый [`carried::Carried::Weapon`] группы с журналом (`ammo: Some`);
    /// 3. магазин вынимается ЦЕЛИКОМ — `sub_53BCF0(оружие, 0)`, и предмет встаёт НА КУРСОР («разрядить … и под курсором будут патроны»); вынимается и пустой: оригинал проверяет существование журнала, а не счётчик (`sub_5BA990` магазины не уничтожает);
    /// 4. очки хода НЕ списываются: среди `callees` `sub_5B2CF0` нет ни `sub_518DF0`, ни `sub_5B23E0`.
    /// Журнал с непрочитанным счётчиком (`ammo: Some`, `rounds: None`) — отказ, как у [`carried::can_reload`] (порт ничего не выдумывает): предмет «магазин неизвестной ёмкости» курсор получить не может. Возвращает, что ушло на курсор; `None`, когда разрядить нечего (причина в отладочном выводе).
    pub(in crate::level::scene) fn unload_selected_weapon(&mut self) -> Option<WeaponUnload> {
        use crate::logic::death::Group;
        // Шаг 1: курсор свободен.
        if self.held_item.is_some() {
            eprintln!(
                "kdr level {}: unload refused -- the drag cursor is not empty (sub_5B2CF0's \
                 kind==0 gate)",
                self.level_name
            );
            return None;
        }
        let index = self.selected?;
        // Чтение (найти ствол с журналом) отдельно от записи (вынуть журнал): между ними тело не меняется, а таблицы предметов читаются рядом без борьбы за заимствование (приём [`Self::body_of_mut`], см. `reload_body`).
        let magazine = {
            let placement = self.try_body(index)?;
            placement
                .inventory
                .iter_group(Group::Hands)
                .find_map(|(slot, item)| match item {
                    carried::Carried::Weapon {
                        weapon,
                        ammo: Some(ammo),
                        rounds,
                    } => Some((slot, weapon.clone(), ammo.clone(), *rounds)),
                    _ => None,
                })?
        };
        let (slot, _weapon, ammo, rounds) = magazine;
        // Шов честности порта: журнал без счётчика курсору не выдаётся.
        let Some(rounds) = rounds else {
            eprintln!(
                "kdr level {}: unload refused -- body #{index}'s weapon carries a magazine with \
                 no tracked count (can_reload's port-decision paragraph)",
                self.level_name
            );
            return None;
        };
        // Предмет-стопка на курсоре: оригинал переносит сам ОБЪЕКТ журнала (`sub_53BCF0` вернул старый, слот 7 drag-менеджера взял его на курсор), счётчик не режется — `sub_5B2CF0` не зовёт `sub_544DC0`.
        let carried_item = carried::Carried::Ammo {
            ammo: ammo.clone(),
            count: Some(rounds),
        };
        let footprint =
            crate::logic::slots::footprint(&carried_item, &self.item_tables).unwrap_or((1, 1));
        let icon = crate::logic::slot_view::icon_path(&carried_item, &self.item_tables)
            .unwrap_or_else(|| crate::logic::slot_view::WRONG_IMAGE.to_owned());
        // `ammo: None, rounds: None` — пустой слот журнала; оригинал хранит журнал ПРЕДМЕТОМ в слоте оружия (`sub_53BCF0(оружие, 0)`), порт — парой на стволе.
        let placement = self.try_body_mut(index)?;
        if let Some(carried::Carried::Weapon { ammo, rounds, .. }) =
            placement.inventory.slot_mut(slot)
        {
            *ammo = None;
            *rounds = None;
        } else {
            return None;
        }
        self.held_item = Some(crate::logic::slot_drag::Held {
            item: carried_item,
            // Источник сброса: значение имеет только отличие от земли (`slot_id == 6`, `slot_drag::source_of`); руки — не земля при любом индексе раскладки.
            from_group: 0,
            from_slot: slot,
            footprint,
            icon,
            grab: (0, 0),
        });
        eprintln!(
            "kdr level {}: body #{index} unloaded {rounds} x {ammo} onto the cursor \
             (sub_5B2CF0: magazine -> cursor, no MP cost)",
            self.level_name
        );
        Some(WeaponUnload {
            ammo,
            rounds,
            weapon_slot: slot,
        })
    }

    /// Подобрать предмет с земли — `sub_527F80` (предикат приёма) и `sub_5275C0` (цена в очках хода) через [`crate::logic::slots::can_take`] и [`crate::logic::slots::mp_cost`]. [`Self::world_drops`] раньше был односторонним: `sub_582180` клал в него всё, что нёс убитый, а достать оттуда не мог никто — предметы уходили из игры навсегда. Три шага оригинала в его порядке:
    /// 1. что под ногами: оригинал показывает слот `S_GROUND` инвентаря, он заполняется из реестра `sub_53DD60` радиусом 2.0 от центра гекса (`sub_569660`/`sub_53BC50`/`sub_546BE0`); здесь это первый предмет полки — та же [`Self::ground_entries_under`], что рисует `S_GROUND` (радиус, а не «свой гекс»);
    /// 2. предикат: [`crate::logic::slots::can_take`] с [`slots::Source::Ground`] и группой [`Group::Backpack`] — ветка `sub_527F80`, которую drag&drop проходит при перетаскивании с земли в рюкзак, `extra = 0` (и `sub_5B0720`, и `sub_5B06C0` передают литеральный ноль). Отказ печатается СВОИМ кодом и ключом `str_res` ([`crate::logic::slots::refusal_message`]), как показал бы `sub_5B27D0`;
    /// 3. цена и перенос: [`crate::logic::slots::mp_cost`] на той же паре (источник, группа); списание БЕЗУСЛОВНОЕ (вне боя гейт шага 2 не срабатывает, а списание идёт — как в [`Self::reload_body`]), затем `sub_516F50` ([`crate::logic::death::Inventory::insert`]) и освобождение записи реестра.
    /// ОТСТУПЛЕНИЕ: клавиша `Z` — добавка порта, как `KeyK`/`KeyV`: у оригинала подъём — перетаскиванием в экране инвентаря.
    /// `sub_514BA0` (`people.txt::can_use_scuba`) здесь недоступен: он не снят на [`PopulationPlacement`], а поле ради ветки, до которой путь не доходит, нечестно. Отказ [`crate::logic::slots::Refusal::Scuba`] читает его ТОЛЬКО при `group == 2` (надеть броню), а предметы кладутся в группу 7; поэтому передаётся `false`, и значение не участвует ни в одном исходе. Снимется вместе с настоящим перетаскиванием в слот брони.
    pub(in crate::level::scene) fn pick_up_from_ground(&mut self, index: usize) -> PickUp {
        // Игрок не действует посреди чужой активности: тот же гейт, что у аптечки.
        if self.player_input_locked() {
            return PickUp::Nothing;
        }
        let Some(placement) = self.try_body(index) else {
            return PickUp::Nothing;
        };
        // Тот же предикат полки (`UsualGround`), а не своя копия «своего гекса»: поднимается ПЕРВАЯ запись в радиусе 2.0 от центра гекса бойца, в порядке реестра.
        let Some((entry, item)) = self.ground_entries_under(placement).into_iter().next() else {
            return PickUp::Nothing;
        };
        let Some(facts) = crate::logic::slots::facts_for(&item, &self.item_tables) else {
            eprintln!(
                "kdr level {}: body #{index} cannot weigh {item:?} -- no item-table record",
                self.level_name
            );
            return PickUp::Nothing;
        };
        let taker = crate::logic::slots::Taker {
            move_points: placement.current_mp.unwrap_or(0),
            wisdom: placement.wisdom + placement.wisdom_bonus,
            strength: placement.strength.unwrap_or(0),
            // Группа 7 этого поля не читает (см. док).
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
            return PickUp::Refused { refusal, key };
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
            return PickUp::Nothing;
        };
        // Безусловно, как `sub_518DF0(unit, -cost)`: вне боя гейт выше не кусается, а списание всё равно происходит.
        placement.current_mp = placement.current_mp.map(|mp| mp - cost);
        let slot = match placement.inventory.insert(group, item.clone()) {
            Ok(slot) => slot,
            Err(full) => {
                eprintln!(
                    "kdr level {}: body #{index} has nowhere to put {item:?}: {full}",
                    self.level_name
                );
                return PickUp::Nothing;
            }
        };
        self.world_drops.take(entry);
        eprintln!(
            "kdr level {}: body #{index} picked up {item:?} into slot {slot} for {cost} MP \
             (weight {:.2} kg) -- sub_5275C0",
            self.level_name, facts.weight
        );
        PickUp::Taken { slot, cost }
    }
}

/// Чем кончилась попытка подобрать предмет с земли ([`GameScene::pick_up_from_ground`]). [`PickUp::Refused`] несёт КОД оригинала и ключ `str_res` — то, что `sub_5B27D0` показал бы игроку строкой; без этого «не подобралось» неотличимо от «нечего подбирать».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickUp {
    /// Под ногами ничего нет, ход не тот или предмет некуда положить.
    Nothing,
    /// `sub_527F80` отказал.
    Refused {
        refusal: crate::logic::slots::Refusal,
        key: &'static str,
    },
    /// Предмет перешёл в рюкзак за `cost` очков хода.
    Taken { slot: usize, cost: i32 },
}

/// Чем кончилась разрядка ([`GameScene::unload_selected_weapon`]) — журнал, ушедший на курсор drag&drop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeaponUnload {
    /// Слот инвентаря, где лежал ствол (группа рук).
    pub weapon_slot: usize,
    /// Патрон вынутого журнала (`sys_name` из `ammunition.txt`).
    pub ammo: String,
    /// Сколько патронов было в журнале.
    pub rounds: i32,
}

/// Вердикт ЕДИНОЙ проверки лечения — того же предиката, что гейтит клик ([`GameScene::use_medikit`] ≙ `sub_569350` через `sub_52E540`) и пишет вторую строку подсказки курсора ([`GameScene::cursor_hint_lines`], слот подсказки `sub_5658F0`): один вопрос — один ответ.
pub(in crate::level::scene) enum TreatmentVerdict {
    /// Лечить можно: слот аптечки, её эффект, заряд и цена МП активации.
    Dose {
        slot: usize,
        effect: i32,
        charge: i32,
        price: i32,
    },
    /// Аптечки нет вовсе или её строку/эффект/заряд достать не удалось: клик и подсказка молчат (своей строки отказа у этого случая в образе не прочитано).
    NoMedikit,
    /// В бою МП меньше цены активации — отказ `aiu_no_mps_for_treat` ДО списания заряда (`sub_537F40`).
    OutOfMovePoints,
}
