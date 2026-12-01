//! Тактика: лечение, перезарядка, разрядка, подбор с земли.

use crate::level::scene::*;

impl GameScene {
    /// Единая проверка лечения: те же шаги в том же порядке, что у [`Self::use_medikit`] (⟲ `sub_569350` → `sub_52E540`): АКТИВНАЯ аптечка ([`Self::active_item_slot_of`] с маской 32 ≙ `sub_516A10(info, 32)`: руки или выбор быстрого доступа; аптечка, которая просто лежит в кармане, лечению не подлежит; прежний [`carried::medikit_slot`] сканировал весь инвентарь, это опровергнуто), её строка в `equipment.txt`, эффект, заряд (свой экземпляра поверх строкового), цена МП активации — и гейт «в бою МП меньше цены» с отказом `aiu_no_mps_for_treat` ДО списания заряда ([`TreatmentVerdict::OutOfMovePoints`]). Клик и вторая строка подсказки курсора ([`Self::cursor_hint_lines`]) читают ОДИН этот вердикт — вторых копий гейтов нет.
    #[must_use]
    pub(in crate::level::scene) fn treatment_verdict(&self, index: usize) -> TreatmentVerdict {
        let no_medikit = TreatmentVerdict::NoMedikit;
        let Some(placement) = self.try_body(index) else {
            return no_medikit;
        };
        // `sub_516A10(info, 32)`: активный предмет — руки или выбор быстрого доступа, ТОТ ЖЕ ответ, что у иконки HUD и описания.
        let Some(slot) = Self::active_item_slot_of(placement, carried::class::MEDIKIT) else {
            return no_medikit;
        };
        let carried_charge = match placement.inventory.slot(slot) {
            Some(carried::Carried::Medikit { charge, .. }) => *charge,
            _ => return no_medikit,
        };
        let Some(record) = placement
            .inventory
            .slot(slot)
            .and_then(|item| item.equipment(&self.level.item_tables))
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

    /// Применить первую аптечку тела `index` к нему самому — `sub_52E540` через
    /// [`crate::logic::treatment::treat`] (лечение `min(equipment.basic_effect, charge)`, заряд
    /// списывается на это, кламп [`crate::logic::health::Health::apply_delta`]); шов добавляет три
    /// поиска оригинала: предмет ([`crate::logic::carried::medikit_slot`]), его строку и запись
    /// остатка заряда. НЕ смоделировано: МП не списываются (`mp_to_activate` в `equipment.txt`
    /// есть, кода списания не найдено; выстрел платит — цену доказывает `sub_53AFE0`); нет проверки
    /// радиуса и лечения других (`sub_52E540` принимает пациента аргументом; селектор и смежность
    /// не прочитаны); опустошённая аптечка УНИЧТОЖАЕТСЯ (слот 6 `TreatmentManager` `sub_56FED0`);
    /// вечные импланты (`metabolism_accelerator` +6, `auto_medikit` +9) не тикают
    /// ([`crate::logic::treatment`] — единственное неразрешённое звено). `None`: нет аптечки,
    /// строки или `basic_effect`, заряд потрачен или тело целое.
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
        // YOLO «отмена хода»: лечение тратит заряд и очки -- после него ход не откатить.
        self.seal_move_undo();
        self.apply_treatment(healer, patient)
    }

    /// Слот 2 `TreatmentManager` (`sub_568050` → `sub_52E540`) без гейта ввода: по прибытии подхода активность ходьбы ещё не снята, а слот 2 у оригинала гейтов не спрашивает.
    pub(in crate::level::scene) fn apply_treatment(
        &mut self,
        healer: usize,
        patient: usize,
    ) -> Option<crate::logic::treatment::Treatment> {
        let (slot, effect, charge, price) = match self.treatment_verdict(healer) {
            TreatmentVerdict::Dose {
                slot,
                effect,
                charge,
                price,
            } => (slot, effect, charge, price),
            TreatmentVerdict::NoMedikit => return None,
            TreatmentVerdict::OutOfMovePoints => {
                self.post_message(self.level.strings.get("aiu_no_mps_for_treat").to_owned());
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
            // ≙ слот 6 `TreatmentManager` (`sub_56FED0`): ПОСЛЕ завершённой операции опустевшая аптечка удаляется и УНИЧТОЖАЕТСЯ, а не остаётся предметом с зарядом 0. Изъятие — [`crate::logic::death::Inventory::take`] (`sub_51F670`), как прочие изъятия, чтобы инвентарь и иконки не рассинхронизировались.
            self.try_body_mut(healer)?.inventory.take(slot);
        }
        // ≙ шаги 4–5: сообщение «aiu_got_health» и эффект `hit_medikit` на пациенте (`sub_529C10` → `sub_547070`); пересчёт живых каналов (`sub_526BE0`, +Δ лечения) — той же парой, что `sub_526B50` внутри `treat`.
        if done.restored > 0 {
            self.announce_healing(patient, at, done.restored);
        }
        self.wound_channels_after_health_change(patient, done.restored, health);
        Some(done)
    }

    /// ≙ `sub_529C10` — «пациенту стало лучше»: сообщение `aiu_got_health` и эффект `hit_medikit` в точке пациента (слои 31/33 живут в наборе GROUND, точка сажается на землю под ним — `sub_547070`). Общий хвост лечения: им пользуются аптечка ([`Self::use_medikit`]) и регенерация импланта в начале хода тела (конец `sub_530710`) — у оригинала ОДНА функция.
    pub(in crate::level::scene) fn announce_healing(
        &mut self,
        patient: usize,
        at: [f32; 3],
        restored: i32,
    ) {
        // `aiu_got_health` = «%s: здоровье увеличено на %i.» — имя пациента и прибавка {ДАН}.
        let shown = self
            .try_body(patient)
            .map(|placement| {
                if placement.display_name.trim().is_empty() {
                    placement.sys_name.clone()
                } else {
                    placement.display_name.clone()
                }
            })
            .unwrap_or_default();
        let line = crate::data::str_res::format2(
            self.level.strings.get("aiu_got_health"),
            &shown,
            &restored.to_string(),
        );
        self.post_message(line);
        // Хит-тханк (`sub_546EA0`): слои 31/33 живут в наборе GROUND, точка сажается на землю под пациентом. `sub_547070` передаёт позицию пациента и как `to`, и как `from` ({ДИЗ} `0x5470EB..0x5470ED` — три push одного адреса): направление вырождено, декаль MarkEffect живёт на посадочной z + 0.1 ([`effects::MARK_GROUND_LIFT`]).
        let ground = self.ground_z_at(at);
        let clock = self.world.clock_seconds;
        self.audio.effects.play_ground(
            &self.audio.effect_table,
            "hit_medikit",
            at,
            at,
            ground,
            clock,
        );
    }

    /// Перезарядить оружие тела `index` — `sub_568A90` за собственным предикатом `sub_566AD0`, через [`crate::logic::carried::can_reload`] и [`crate::logic::carried::reload`]. Без этого магазин мог только убывать: порт умел тратить патроны и не умел возвращать, оружие опустошалось раз и навсегда — хуже, чем не учитывать боеприпасы вовсе. Три шага оригинала в его порядке:
    /// 1. предикат `sub_566AD0`: оба места вызова действия зовут его первым, он же серит кнопку интерфейса; отказанное тело ничего не перезаряжает и ничего не платит;
    /// 2. цена: колонка `mp2reload` в `weapons.txt` (`WeaponInfo+0xF4`, `sub_537F50`) через [`crate::logic::carried::reload_affordable`]: вне боя баланс не спрашивается, в бою телу без цены отказывают `aui_no_movepnts` («Не хватает ходов!»). Списание БЕЗУСЛОВНО, и на пути вне боя тоже — поэтому здесь просто вычитание, а не внутри гейта;
    /// 3. патроны: [`crate::logic::carried::reload`] заполняет до ёмкости магазина из стольких совместимых стопок, сколько нужно.
    ///    ОТСТУПЛЕНИЕ: КЛАВИША — добавка порта: оригинал перезаряжает кнопкой нижней панели (`GameFormDetail::ReloadButtonSelector`, `sub_572E10`), интерфейса у порта нет — как у `KeyB`/`KeyC`/`KeyM`/`KeyH`. Возвращает, что сдвинулось, или `None` (с причиной в логе).
    pub(in crate::level::scene) fn reload_body(
        &mut self,
        index: usize,
    ) -> Option<crate::logic::carried::Reload> {
        let placement = self.try_body(index)?;
        // Шаг 1 `sub_566AD0` — `sub_516A10(storage, 1)`: АКТИВНЫЙ предмет, отфильтрованный классом оружия, а не скан рук. При поднятом флаге быстрого доступа тело перезаряжает ствол, на котором курсор, и вообще ничего, пока курсор на гранате.
        let weapon_slot = Self::active_item_slot_of(placement, carried::class::WEAPON);
        // Причина отказа названа, а не спрятана в общий текст: «трофейный ствол с ЧУЖИМ пустым журналом — E молчит, игрок не знает, что сначала нужна разрядка» сидел в безымянном `false` (`sub_566AD0` кода отказа не даёт, вопрос лишь гасит кнопку; [`carried::ReloadBlocker`] — порт-словарь его вопросов).
        let blocker = weapon_slot.and_then(|slot| {
            carried::reload_blocker(&placement.inventory, &self.level.item_tables, slot)
        });
        if let Some(blocker) = blocker {
            let hint = match &blocker {
                carried::ReloadBlocker::ForeignMagazine { loaded } => {
                    format!(" -- the magazine holds {loaded}, unload it first (the unload button)")
                }
                _ => String::new(),
            };
            eprintln!(
                "kdrport level {}: body #{index} cannot reload: {blocker:?}{hint} -- sub_566AD0",
                self.level.name
            );
            return None;
        }
        let weapon_slot = weapon_slot?;
        // Предикат уже установил, что слот держит оружие, строку которого несёт таблица, поэтому поиск не провалится: он здесь за ценой, не за проверкой.
        let (weapon, _ammo) = Self::body_weapon(placement, &self.level.item_tables)?;
        let cost = weapon.mp_to_reload;
        // Звук успешной перезарядки — колонка `weapons.txt:ammo_load_sound` (`_r`-записи паков).
        // {ВЫВ} поле семантически и есть звук перезарядки; сайта проигрывания в разобранном
        // корпусе нет (`sub_568A90` и AI `sub_5B6A90` зовут только перенос патронов), поэтому
        // размещение — решение порта: один раз после состоявшегося переноса, в точке тела
        // (позиционная группа `onetime`, как выстрел), у игрока и у AI, идущего тем же путём.
        // Пустое поле — тишина; отказ/нулевой перенос до этой строки не доходят.
        let reload_sound = weapon.ammo_load_sound.clone();
        let at = placement.position;
        let balance = placement.current_mp.unwrap_or(0);
        if !carried::reload_affordable(balance, cost, self.world.combat.current) {
            eprintln!(
                "kdrport level {}: body #{index} cannot afford a reload (needs {cost} MP, has \
                 {balance}) -- aui_no_movepnts",
                self.level.name
            );
            return None;
        }
        // Заимствование по частям: телу правится инвентарь, таблицы предметов читаются рядом.
        let Self {
            level: LevelData { item_tables, .. },
            world: World { entities, .. },
            ..
        } = self;
        let placement = Self::body_of_mut(entities, index)?;
        // Безусловно, как `sub_518DF0(unit, -mp2reload)`: вне боя гейт выше не кусает, а это всё равно идёт.
        placement.current_mp = placement.current_mp.map(|mp| mp - cost);
        let done = carried::reload(&mut placement.inventory, item_tables, weapon_slot)?;
        eprintln!(
            "kdrport level {}: body #{index} reloaded {} {} -> {} (capacity), {cost} MP, drawn from \
             {:?}, emptied {:?}",
            self.level.name, done.ammo, done.before, done.after, done.drawn_from, done.emptied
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
        if !reload_sound.is_empty() {
            self.audio.sound.emit_at(
                crate::logic::sound::GROUP_ONETIME,
                &crate::logic::sound::variant_path(&reload_sound),
                at,
            );
        }
        Some(done)
    }

    /// Разрядить оружие выделенного тела — кнопка `unload` экрана инвентаря (`is_tip_unload`), ≙
    /// `sub_5B2CF0` (`InventoryFormImp3`, диспетчер `sub_58A560` case 1; та же операция у
    /// `ShopFormImp` case 0). Порядок: 1) курсор свободен: `sub_4FB390(*(держатель_курсора + 24))
    /// == 0`, иначе молча ничего; 2) оружие — первый предмет группы рук (`sub_520630(инвентарь, …,
    /// 3, 1)`; порт — первый [`carried::Carried::Weapon`] с журналом `ammo: Some`); 3) магазин
    /// вынимается ЦЕЛИКОМ (`sub_53BCF0(оружие, 0)`) НА КУРСОР, и пустой — проверяется существование
    /// журнала, не счётчик (`sub_5BA990` магазины не уничтожает); 4) очки хода НЕ списываются
    /// (среди `callees` `sub_5B2CF0` нет `sub_518DF0` и `sub_5B23E0`). Журнал с непрочитанным
    /// счётчиком (`ammo: Some`, `rounds: None`) — отказ, как [`carried::can_reload`]. Возвращает
    /// ушедшее на курсор; `None` — разрядить нечего.
    pub(in crate::level::scene) fn unload_selected_weapon(&mut self) -> Option<WeaponUnload> {
        use crate::logic::death::Group;
        // Шаг 1: курсор свободен.
        if self.inventory.held.is_some() {
            eprintln!(
                "kdrport level {}: unload refused -- the drag cursor is not empty (sub_5B2CF0's \
                 kind==0 gate)",
                self.level.name
            );
            return None;
        }
        let index = self.world.selected?;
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
        // Журнал без патронов не существует: оригинал уничтожает его на последнем патроне ({ПСК sub_5BA920}), а стопки из нуля в игре нет; нулевой журнал, доживший до сюда (спавн с нулём), просто убирается.
        if rounds == Some(0) {
            let placement = self.try_body_mut(index)?;
            if let Some(carried::Carried::Weapon { ammo, .. }) = placement.inventory.slot_mut(slot)
            {
                *ammo = None;
            }
            eprintln!(
                "kdrport level {}: body #{index}'s magazine is empty -- nothing to unload",
                self.level.name
            );
            return None;
        }
        // Шов честности порта: журнал без счётчика курсору не выдаётся.
        let Some(rounds) = rounds else {
            eprintln!(
                "kdrport level {}: unload refused -- body #{index}'s weapon carries a magazine with \
                 no tracked count (can_reload's port-decision paragraph)",
                self.level.name
            );
            return None;
        };
        // Предмет-стопка на курсоре: оригинал переносит сам ОБЪЕКТ журнала (`sub_53BCF0` вернул старый, слот 7 drag-менеджера взял его на курсор), счётчик не режется — `sub_5B2CF0` не зовёт `sub_544DC0`.
        let carried_item = carried::Carried::Ammo {
            ammo: ammo.clone(),
            count: Some(rounds),
        };
        let footprint = crate::logic::slots::footprint(&carried_item, &self.level.item_tables)
            .unwrap_or((1, 1));
        let icon = crate::logic::slot_view::icon_path(&carried_item, &self.level.item_tables)
            .unwrap_or_else(|| crate::logic::slot_view::WRONG_IMAGE.to_owned());
        // `ammo: None, rounds: None` — пустой слот журнала; оригинал хранит журнал ПРЕДМЕТОМ в слоте оружия (`sub_53BCF0(оружие, 0)`), порт — парой на стволе.
        let placement = self.try_body_mut(index)?;
        if let Some(carried::Carried::Weapon { ammo, rounds, .. }) =
            placement.inventory.slot_mut(slot)
        {
            *ammo = None;
            // `Some(0)`: журнала нет, ствол пуст (`None` значило бы «счёт не ведётся» и стреляло бы без патронов).
            *rounds = Some(0);
        } else {
            return None;
        }
        self.inventory.held = Some(crate::logic::slot_drag::Held {
            item: carried_item,
            // Источник сброса: значение имеет только отличие от земли (`slot_id == 6`, `slot_drag::source_of`); руки — не земля при любом индексе раскладки.
            from_group: 0,
            from_slot: slot,
            footprint,
            icon,
            grab: (0, 0),
        });
        eprintln!(
            "kdrport level {}: body #{index} unloaded {rounds} x {ammo} onto the cursor \
             (sub_5B2CF0: magazine -> cursor, no MP cost)",
            self.level.name
        );
        Some(WeaponUnload {
            ammo,
            rounds,
            weapon_slot: slot,
        })
    }

    /// Подобрать предмет с земли — предикат приёма `sub_527F80` и цена `sub_5275C0` через
    /// [`crate::logic::slots::can_take`] и [`crate::logic::slots::mp_cost`] ([`WorldObjects::drops`]
    /// раньше был односторонним: `sub_582180` клал, достать не мог никто). Шаги оригинала: 1) под
    /// ногами: слот `S_GROUND` заполняется из реестра `sub_53DD60` радиусом 2.0 от центра гекса
    /// (`sub_569660`/`sub_53BC50`/`sub_546BE0`); здесь первый предмет полки —
    /// [`Self::ground_entries_under`], как рисует `S_GROUND` (радиус, не «свой гекс»); 2)
    /// [`crate::logic::slots::can_take`] с [`slots::Source::Ground`](crate::logic::slots::Source::Ground) и [`Group::Backpack`](crate::logic::death::Group::Backpack) (ветка
    /// `sub_527F80` drag&drop с земли в рюкзак, `extra = 0` — литеральный ноль в `sub_5B0720` и
    /// `sub_5B06C0`); отказ — СВОИМ кодом и ключом `str_res`
    /// ([`crate::logic::slots::refusal_message`], как `sub_5B27D0`); 3)
    /// [`crate::logic::slots::mp_cost`] на той же паре; списание БЕЗУСЛОВНОЕ (вне боя гейт шага 2
    /// не срабатывает, а списание идёт — как [`Self::reload_body`]), затем `sub_516F50`
    /// ([`crate::logic::death::Inventory::insert`]) и освобождение записи реестра. ОТСТУПЛЕНИЕ:
    /// клавиша `Z` — добавка порта (как `KeyK`/`KeyV`); у оригинала — перетаскиванием. `sub_514BA0`
    /// — [`Self::can_use_scuba_of`].
    pub(in crate::level::scene) fn pick_up_from_ground(&mut self, index: usize) -> PickUp {
        // Игрок не действует посреди чужой активности: тот же гейт, что у аптечки.
        if self.player_input_locked() {
            return PickUp::Nothing;
        }
        // YOLO «отмена хода»: попытка подбора запечатывает отмену (консервативно: и неудачная).
        self.seal_move_undo();
        let Some(placement) = self.try_body(index) else {
            return PickUp::Nothing;
        };
        // Тот же предикат полки (`UsualGround`), а не своя копия «своего гекса»: поднимается ПЕРВАЯ запись в радиусе 2.0 от центра гекса бойца, в порядке реестра.
        let Some((entry, item)) = self.ground_entries_under(placement).into_iter().next() else {
            return PickUp::Nothing;
        };
        let Some(facts) = crate::logic::slots::facts_for(&item, &self.level.item_tables) else {
            eprintln!(
                "kdrport level {}: body #{index} cannot weigh {item:?} -- no item-table record",
                self.level.name
            );
            return PickUp::Nothing;
        };
        let taker = crate::logic::slots::Taker {
            move_points: placement.current_mp.unwrap_or(0),
            wisdom: placement.wisdom + placement.wisdom_bonus,
            strength: placement.effective_strength(),
            can_use_scuba: self.can_use_scuba_of(index),
            pick_up_mps_per_kg: self.level.unit_inv_extra().pick_up_mps_per_kg,
        };
        let group = crate::logic::death::Group::Backpack;
        let refusal = crate::logic::slots::can_take(
            crate::logic::slots::Source::Ground,
            &taker,
            &facts,
            group.code(),
            false,
            self.world.combat.current,
        );
        if !refusal.allowed() {
            let key = crate::logic::slots::refusal_message(refusal).unwrap_or("");
            eprintln!(
                "kdrport level {}: body #{index} refuses {item:?} -- {refusal:?} ({key}) -- sub_527F80",
                self.level.name
            );
            self.post_refusal(refusal);
            return PickUp::Refused { refusal, key };
        }
        let cost = crate::logic::slots::mp_cost(
            crate::logic::slots::Source::Ground,
            group.code(),
            facts.kind,
            facts.weight,
            facts.equip,
            false,
            taker.pick_up_mps_per_kg,
        );
        let slot = match self.put_picked_up_item(index, &item) {
            Ok(slot) => slot,
            Err(refusal) => {
                let key = crate::logic::slots::refusal_message(refusal).unwrap_or("");
                eprintln!(
                    "kdrport level {}: body #{index} has no room for {item:?} -- {key}",
                    self.level.name
                );
                self.post_refusal(refusal);
                return PickUp::Refused { refusal, key };
            }
        };
        let Some(placement) = self.try_body_mut(index) else {
            return PickUp::Nothing;
        };
        // Безусловно, как `sub_518DF0(unit, -cost)`: вне боя гейт выше не кусается, а списание всё равно происходит.
        placement.current_mp = placement.current_mp.map(|mp| mp - cost);
        self.objects.drops.take(entry);
        eprintln!(
            "kdrport level {}: body #{index} picked up {item:?} into slot {slot} for {cost} MP \
             (weight {:.2} kg) -- sub_5275C0",
            self.level.name, facts.weight
        );
        PickUp::Taken { slot, cost }
    }
}

impl GameScene {
    /// Положить поднятое клавишей в рюкзак тела `index` и ответить слотом. Рюкзак проверяется по МЕСТУ: раскладка экрана обязана вместить все предметы, иначе при открытии инвентаря лишнее упало бы на землю, а до того висело бы невидимым под другими вещами (`SlotStrategy::Fill`, [`Self::spill_unfitting_to_ground`]). С YOLO «автосортировка» место ищется перекладкой всего рюкзака. Нет места — [`crate::logic::slots::Refusal::PackIsFull`], рюкзак не тронут.
    fn put_picked_up_item(
        &mut self,
        index: usize,
        item: &carried::Carried,
    ) -> Result<usize, crate::logic::slots::Refusal> {
        use crate::logic::death::Group;
        use crate::logic::slots::Refusal;
        if Self::auto_sort_on() && self.repack_backpack(index, Some(item.clone())).is_ok() {
            let slot = self
                .try_body(index)
                .and_then(|placement| {
                    placement
                        .inventory
                        .iter_group(Group::Backpack)
                        .find(|(_, carried)| *carried == item)
                        .map(|(slot, _)| slot)
                })
                .unwrap_or(0);
            return Ok(slot);
        }
        let placement = self.try_body_mut(index).ok_or(Refusal::PackIsFull)?;
        let slot = placement
            .inventory
            .insert(Group::Backpack, item.clone())
            .map_err(|_| Refusal::PackIsFull)?;
        if !self.backpack_lays_out(index) {
            if let Some(placement) = self.try_body_mut(index) {
                placement.inventory.take(slot);
            }
            return Err(Refusal::PackIsFull);
        }
        Ok(slot)
    }
}

/// Чем кончилась попытка подобрать предмет с земли (`GameScene::pick_up_from_ground`). [`PickUp::Refused`] несёт КОД оригинала и ключ `str_res` — то, что `sub_5B27D0` показал бы игроку строкой; без этого «не подобралось» неотличимо от «нечего подбирать».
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

/// Чем кончилась разрядка (`GameScene::unload_selected_weapon`) — журнал, ушедший на курсор drag&drop.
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
