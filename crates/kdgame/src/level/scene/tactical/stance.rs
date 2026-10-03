//! Тактика: походка, стойка, поза и режим огня.

use crate::level::scene::*;

impl GameScene {
    /// `sub_56B3F0`/`sub_56B530`/`sub_56B440`: три кнопки режима огня ЗАДАЮТ режим (у порта собственная клавиша только листала).
    /// Гейт только у кнопки очереди: перед постановкой режима `sub_573180` спрашивает `sub_53BBB0` (`qty_in_auto_shot > 1`, ≙ [`crate::logic::shot::burst_available`]); у Aimshot/Snapshot проверки нет. Без гейта однозарядный ствол попадал в очередь и выстрел целиком отвергался (`ModeUnavailable`). Режим не меняется, причина идёт в диагностику.
    pub(in crate::level::scene) fn set_selected_fire_mode(&mut self, mode: accuracy::FireMode) {
        let Some(index) = self.selected else {
            return;
        };
        if mode == accuracy::FireMode::Autoshot {
            let burst = self.try_body(index).is_some_and(|placement| {
                Self::body_weapon(placement, &self.item_tables)
                    .is_some_and(|(weapon, _ammo)| shot::burst_available(weapon))
            });
            if !burst {
                self.tech_note(
                    "очередь недоступна: у ствола qty_in_auto_shot <= 1 (sub_53BBB0) -- \
                     режим не изменён",
                );
                return;
            }
        }
        let Some(placement) = self.try_body_mut(index) else {
            return;
        };
        placement.fire_mode = mode;
    }

    /// Ведёт ли игру скрипт прямо сейчас — ≙ `sub_5C2060()`, гейт 5 тракта «использовать»; виден снаружи, потому что от него зависит, откроется ли прилавок.
    #[must_use]
    pub fn script_leads_the_game(&self) -> bool {
        crate::logic::pol::runtime::peek(
            crate::logic::pol::runtime::PolRuntime::script_holds_the_game,
        )
        .unwrap_or(false)
    }

    /// Идёт ли тело сейчас ([`Self::active_movement`]).
    #[must_use]
    pub fn is_moving(&self) -> bool {
        !self.active_movements.is_empty()
    }

    /// `sub_545F70` для ОДНОГО тела: запросить походку, получить, чем она стала ([`movepoints::GaitChange`]), с вето `sub_514A70` ([`PopulationPlacement::can_run`]).
    /// Настоящая смена, помимо записи поля, делает три вещи (замена событий, что рассылает оригинал):
    /// 1. пересчитывает цену гекса (`sub_583730`, формула — [`movepoints::mp_per_hex`]): [`crate::logic::movepoints::CharacterMovement::mp_per_hex`] по ловкости тела и [`Self::unit_inv`] уровня; от походки больше ничего в снимке не зависит;
    /// 2. сбрасывает кэш оверлея дальности ([`Self::anchored_overlay`]): подсветка шириной `MP / mp_per_hex` гексов, а число изменилось (оверлей оригинала подписан на событие `0x15`, которое шлёт `sub_583730`);
    /// 3. не трогает идущий маршрут: `sub_5AD870` снимает цену в `UpdateMPDrv+12` при создании ходока, поэтому оригинал тоже не пересчитывает идущий маршрут; смена действует со СЛЕДУЮЩЕГО.
    /// Смена походки ничего не стоит: `sub_545F70` не трогает MP, в отличие от соседнего сеттера стойки `sub_545FC0` (`mps_for_pose_change` = 7); [`movepoints::spend_mp`] здесь не зовётся.
    /// `None` при `index` вне диапазона. Тело без снимка [`PopulationPlacement::movement`] (машина, торговец) поле получает и вердикт выдаёт, пересчитывать нечего.
    pub fn set_gait(
        &mut self,
        index: usize,
        requested: movepoints::Gait,
    ) -> Option<movepoints::GaitChange> {
        let unit_inv = self.unit_inv;
        let placement = self.try_body_mut(index)?;
        let change = movepoints::set_gait(placement.gait, requested, placement.can_run);
        placement.gait = change.gait;
        if !change.changed {
            // `if (v4 && v3 != result)` в `sub_545F70`: события нет — ничего ниже не сбрасывается. Ради этого раннего выхода и возвращается `changed`.
            return Some(change);
        }
        // `sub_583730`: стойка читается из поля, а не литерал `SimpleStand`.
        let stance = placement.stance;
        if let (Some(unit_inv), Some(movement)) = (unit_inv, placement.movement.as_mut()) {
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, change.gait, &unit_inv);
        }
        self.invalidate_move_range();
        Some(change)
    }

    /// `sub_545FC0` (с предпроверкой `sub_527F40`) для ОДНОГО тела: запросить стойку, получить, чем она стала ([`movepoints::StanceChange`]), с вето водолаза `sub_514AF0` ([`PopulationPlacement::can_crouch`]).
    /// Настоящая смена, помимо записи поля, делает пять вещей:
    /// 1. списывает [`movepoints::StanceChange::cost`] (`7` на шипнутых данных за настоящий переход стоя<->сидя, `0` для `Simple <-> Guard`) через единый шов [`movepoints::spend_mp`] — с тем же боевым гейтом и зажимом в ноль, что у гекса. `sub_545FC0` зовёт `sub_518DF0` с `-mps_for_pose_change`, больше ничего;
    /// 2. пересчитывает цену гекса (`sub_583730`, как [`Self::set_gait`]): сидя умножает `mp_per_hex` на `hex_cost_crouch_factor` (`2.0`) ПЕРВЫМ, до деления на бег (порядок — в доке [`movepoints::mp_per_hex`]);
    /// 3. пересчитывает [`PopulationPlacement::can_run`]: слагаемое числа клипов читает ячейку `Run` ТЕКУЩЕЙ стойки ([`PopulationPlacement::run_clips_by_stance`]). Тело, вставшее в стойку с пустой ячейкой `Run`, идёт шагом по тому же вето, что `sub_520290` после смены снаряжения, — поэтому походка прогоняется через [`movepoints::set_gait`];
    /// 4. сбрасывает кэш оверлея дальности: изменились ОБА числа `MP / mp_per_hex` (оверлей подписан на `0x15` от `sub_583730`);
    /// 5. отдаёт рендереру пулы клипов другой стойки (`Body::stance_pools` → [`Self::pending_stance_pools`]) — `sub_449800`, вся анимационная сторона смены: перехода-клипа нет, только перекрёстное смешивание `0.5 с` (`crate::level::skin_pass::STANCE_BLEND_SECONDS`).
    /// Идущий маршрут не пересчитывается, как у [`Self::set_gait`] (`sub_5AD870` снимает цену в `UpdateMPDrv+12`). ОТСТУПЛЕНИЕ: порт не меняет СКОРОСТЬ идущего тела посреди маршрута, а оригинал менял бы (скорость из проигрываемого клипа, `sub_44E1C0`).
    /// Это ОДНА ОСЬ стойки, а не кнопка: оригинал не меняет стойку без записи походки — все три кнопки идут через [`Self::switch_posture`], где `sub_527F40` стоит ПЕРЕД обеими записями. [`Self::switch_posture`] — единственный вызывающий в крейте; шов публичен ради теста `sub_545FC0` и несёт свою копию гейта (через [`movepoints::set_stance`]), чтобы прямой вызов не списал недоступное.
    /// `None` при `index` вне диапазона или без `unit_inv.txt` у уровня: без [`crate::logic::unit_inv::UnitInv::mps_for_pose_change`] нечего сверять и нет гейта `sub_527F40` — честнее отказ, чем списание выдуманного `0`.
    pub fn set_stance(
        &mut self,
        index: usize,
        requested: movepoints::Stance,
    ) -> Option<movepoints::StanceChange> {
        let unit_inv = self.unit_inv?;
        let combat_mode = self.combat_mode;
        let placement = self.try_body_mut(index)?;
        let change = movepoints::set_stance(
            placement.stance,
            requested,
            // `None`, не `0`: тело без баланса в порте (машина, торговец) нечем сверять с `sub_527F40`, гейт для него пропускается (см. `movepoints::set_stance`: чтение отсутствующего баланса как нуля делало бы это несимметричным с [`Self::set_gait`]).
            placement.current_mp,
            placement.can_crouch(),
            &unit_inv,
        );
        if !change.changed {
            // `if (*(this+12) != v9)` в `sub_545FC0`: события `0x18` нет — ничего не сбрасывается, не списывается, рендереру не сообщается.
            return Some(change);
        }
        placement.stance = change.stance;
        if let Some(current_mp) = placement.current_mp.as_mut() {
            *current_mp = movepoints::spend_mp(*current_mp, change.cost, combat_mode);
        }
        // `sub_514A70` заново для новой стойки (п. 3), затем `sub_545F70`: тело без `Run`-клипа в новой стойке идёт шагом, а не бежит по пустой ячейке.
        placement.can_run = placement.can_run_in(change.stance);
        let gait = movepoints::set_gait(placement.gait, placement.gait, placement.can_run).gait;
        placement.gait = gait;
        let stance = change.stance;
        if let Some(movement) = placement.movement.as_mut() {
            // `sub_583730`, та же формула, что у [`Self::set_gait`]: сидя множит первым.
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, gait, &unit_inv);
        }
        if let Some(pools) = self.body_pools(index) {
            let pools = pools.for_stance(stance).clone();
            self.pending_stance_pools.push((index, pools));
        }
        self.invalidate_move_range();
        // `StanceChangeDrv` наследует `SpectatorObserver` (`classes/StanceChangeDrv.c`): смена стойки — событие видимости, и порт обязан его повторить, раз стойка теперь двигает глаз ([`Self::visible_targets`]).
        // Кэша видимости по телам нет — [`Self::visible_targets`] отвечает заново (у оригинала тоже). Видимостью кэшируется только [`Self::combat_mode`] (флаг `sub_5C3800`, «видит ли тело игрока враждебное»): присел за стену — бой может кончиться, встал — начаться.
        self.refresh_combat_mode();
        Some(change)
    }

    /// Две строки, которыми кончается любой сеттер позы: кэш заливки дальности ([`Self::anchored_overlay`]) считан при старой цене гекса, поэтому сбрасывается и оверлей помечается к пересборке. Оригинал шлёт `0x15` (`sub_583730`), его оверлей подписан.
    pub(in crate::level::scene) fn invalidate_move_range(&mut self) {
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
    }

    /// Шаг 6 `PoL::MovePersonAct::start` (`0x633810`): подменить три параметра движения ходока строкой `3 * gait` из `dword_70AAD8/70AADC/70AAE0`, запомнив прежние, чтобы `update` (`0x633AB0`) их вернул.
    /// Строка и её байты — в [`MoveGait::parameters`](crate::logic::pol::world::MoveGait::parameters); третья колонка постоянна (значение конструктора), поэтому параметров два, не три.
    /// ⚠️ Это НЕ [`Self::set_stance`]: то — кнопка позы игрока, `sub_5731D0`/`sub_573240` гейтят её `sub_561630` (7 очков хода) и списывают. Скрипт зовёт сеттеры `sub_545F70`/`sub_545FC0` НАПРЯМУЮ, без гейта и списания — то же, что говорит об отсутствии `UpdateMPDrv` у самой ходьбы ([`activity::MASK_MOVE_SCRIPT`]).
    /// `None` только для несуществующего индекса тела.
    pub(in crate::level::scene) fn script_apply_gait(
        &mut self,
        body: usize,
        gait: crate::logic::pol::world::MoveGait,
    ) -> Option<crate::logic::pol::world::ScriptMove> {
        let placement = self.try_body(body)?;
        // Номерок прогулки ≙ указатель `act+68` `[ДИЗ 0x633A11]`, см. [`Self::script_move_tickets`].
        let ticket = self.next_script_move_ticket;
        let saved = crate::logic::pol::world::ScriptMove {
            body,
            ticket,
            saved_gait: placement.gait,
            saved_stance: placement.stance,
        };
        self.next_script_move_ticket += 1;
        self.script_move_tickets.insert(body, ticket);
        let (want_gait, want_stance) = gait.parameters();
        self.write_movement_parameters(body, want_gait, want_stance);
        Some(saved)
    }

    /// Зеркало [`Self::script_apply_gait`], зовётся из `update` акта в кадр остановки ходьбы.
    /// ⛔ Выбывший из игры ходок походку больше не получает: `[ДИЗ 0x6336A0..0x6336DE]` слот 1 наблюдателя акта обнуляет `act+68` при коде 6, а `[ПСК 0x633AB0]` `update` восстанавливает параметры только при `*(this+68) != 0`. Номерок ([`Self::script_move_tickets`]) — то же условие через то, что есть у порта вместо указателя: номер слота освобождается и достаётся новому телу `[ДИЗ 0x516EB7..0x516ECC]`, и без проверки походка погибшего легла бы на нового жильца.
    pub(in crate::level::scene) fn script_restore_gait(
        &mut self,
        saved: crate::logic::pol::world::ScriptMove,
    ) {
        if self.script_move_tickets.get(&saved.body) != Some(&saved.ticket) {
            return;
        }
        self.script_move_tickets.remove(&saved.body);
        self.write_movement_parameters(saved.body, saved.saved_gait, saved.saved_stance);
    }

    /// Два сырых сеттера — `sub_545F70` (походка, `GraphHuman+44`) и `sub_545FC0` (тактическая стойка, `+48`) — плюс учёт, который порт вешает на события `0x18`/`0x15`, что те рассылают.
    /// Вето бега `sub_545F70` применяется (`if (!canRun) result = 2`): `run(...)` на теле, которому бег нельзя, идёт шагом — вето подменяет, а не пропускает запись. Пересчёт [`crate::logic::movepoints::mp_per_hex`], пул клипов сидя и сброс заливки дальности — те же три следствия, что у [`Self::set_stance`]: они идут от смены поля, а не от того, кто его сменил.
    pub(in crate::level::scene) fn write_movement_parameters(
        &mut self,
        body: usize,
        gait: movepoints::Gait,
        stance: movepoints::Stance,
    ) {
        let unit_inv = self.unit_inv;
        let Some(placement) = self.try_body_mut(body) else {
            return;
        };
        let stance_changed = placement.stance != stance;
        placement.stance = stance;
        placement.can_run = placement.can_run_in(stance);
        placement.gait = movepoints::set_gait(placement.gait, gait, placement.can_run).gait;
        let gait = placement.gait;
        if let (Some(unit_inv), Some(movement)) = (unit_inv, placement.movement.as_mut()) {
            movement.mp_per_hex =
                movepoints::mp_per_hex(movement.dexterity, stance, gait, &unit_inv);
        }
        if !stance_changed {
            return;
        }
        if let Some(pools) = self.body_pools(body) {
            let pools = pools.for_stance(stance).clone();
            self.pending_stance_pools.push((body, pools));
        }
        self.invalidate_move_range();
        // Смена позы — событие видимости (`StanceChangeDrv : … SpectatorObserver`), и видимостью кэшируется только боевой режим — см. [`Self::set_stance`].
        self.refresh_combat_mode();
    }

    /// Тело, общее для трёх КНОПОК позы (`Switch2Sit` `sub_573240`, `Switch2Run` `sub_5731D0`, `Switch2Stand` `sub_5732F0`): по 112 байт, различаются двумя immediate и смыслом головной ветки. Снято дизассемблером (Hex-Rays исказил форму — разведка `0x573240`):
    ///
    /// ```text
    /// sub_573240 (Sit)                     sub_5731D0 (Run) / sub_5732F0 (Stand)
    ///   call sub_5164E0                      call sub_5164E0
    ///   cmp  [eax+0x30], 1                   cmp  [eax+0x30], 1
    ///   je   ret          ; already sitting  jne  skip_gate    ; already standing -> no gate
    ///   call sub_561630   ; the MP gate      call sub_561630
    ///   test al, al                          test al, al
    ///   je   ret          ; < 7 MP: NOTHING  je   ret          ; < 7 MP: NOTHING
    ///   call sub_56CBF0   ; the crew gate  skip_gate:
    ///   jne  ret                             call sub_56CBF0 / jne ret
    ///   call sub_545F70(gait)                call sub_545F70(gait)
    ///   call sub_545FC0(stance)              call sub_545FC0(stance)
    /// ```
    ///
    /// `je ret` после гейта MP перепрыгивает ОБЕ записи: тело, которому не хватает `mps_for_pose_change`, не получает полклика — сохраняет и стойку, и походку (бегущему отказано в приседании — продолжает бежать). Код `3` — сообщение, а не серая кнопка (`movepoints::StanceRefusal::NotEnoughMovePoints`); раньше порт звал `set_stance` и `set_gait` безусловно, считая, что `sub_5731D0` пишет оба поля всегда, а `sub_527F40` лишь серит кнопку, — оба утверждения ложны (гейт внутри обработчика), и тело с 3 MP шло по отказанному приседанию.
    /// Гейт пропускается, если кнопка не перевернула бы тактическое поле (`cmp [+0x30], 1`): платить не за что, поэтому `Switch2Run` на стоящем теле задаёт походку даже при `0` MP. У `Switch2Sit` головной тест — ранний `ret`: «сесть» на уже сидящем не пишет НИЧЕГО, даже походку; остальные две идут к записям.
    /// ОТСТУПЛЕНИЕ: половина стойки идёт ПЕРВОЙ (у оригинала сначала походка), чтобы вето `can_run` проверялось против стойки, в которой тело окажется (стоя `Run` есть, сидя может не быть, [`PopulationPlacement::run_clips_by_stance`]); исход, решённый гейтом MP выше, это не меняет.
    /// Третий гейт `sub_56CBF0` не моделируется: он отказывает телу в экипаже машины (`aiu_in_crew`, причина `6`), а экипажей в порте нет.
    /// `(None, None)` только при `index` вне диапазона или без `unit_inv.txt` ([`Self::set_stance`]); отказ по гейту даёт обе половины без изменений, у стойки — [`movepoints::StanceRefusal::NotEnoughMovePoints`].
    pub(in crate::level::scene) fn switch_posture(
        &mut self,
        index: usize,
        requested_stance: movepoints::Stance,
        requested_gait: movepoints::Gait,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        let Some(unit_inv) = self.unit_inv else {
            return (None, None);
        };
        let Some(placement) = self.try_body(index) else {
            return (None, None);
        };
        let stance = placement.stance;
        let gait = placement.gait;
        let unchanged = |refused| {
            (
                Some(movepoints::StanceChange {
                    stance,
                    changed: false,
                    cost: 0,
                    refused,
                }),
                Some(movepoints::GaitChange {
                    gait,
                    changed: false,
                    vetoed: false,
                }),
            )
        };
        if stance.is_crouching() == requested_stance.is_crouching() {
            // `cmp [+0x30], 1` не пошёл в ветку к гейту. Для `Switch2Sit` (запрошена сидя) это `je ret`: весь обработчик возвращается.
            if requested_stance.is_crouching() {
                return unchanged(None);
            }
            // Для `Switch2Run`/`Switch2Stand` это `jne skip_gate`: переворота нет, платить не за что, сразу к записям.
        } else {
            // `call sub_561630 / test al, al / je ret`: `sub_527F40` сверяет СЫРОЙ баланс с `mps_for_pose_change`, а не с ценой этого переворота; провал возвращает до `sub_545F70` и `sub_545FC0`.
            let price = unit_inv.mps_for_pose_change;
            if placement.current_mp.is_some_and(|mp| mp < price) {
                return unchanged(Some(movepoints::StanceRefusal::NotEnoughMovePoints));
            }
        }
        let stance = self.set_stance(index, requested_stance);
        let gait = self.set_gait(index, requested_gait);
        (stance, gait)
    }

    /// `Switch2Run` (`sub_5731D0`): походка `1` И стойка `2` — две записи этой кнопки за общим гейтом MP ([`Self::switch_posture`]). Возвращает вердикты обеих половин.
    pub fn switch_to_run(
        &mut self,
        index: usize,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        self.switch_posture(
            index,
            movepoints::Stance::SimpleStand,
            movepoints::Gait::Run,
        )
    }

    /// `Switch2Sit` (`sub_573240`): походка `2` И стойка `1`. Сесть значит перейти на шаг, поэтому сочетание «сидя + бег» недостижимо из интерфейса оригинала (разведка `0x527930`) и здесь. Гейт MP накрывает обе записи ([`Self::switch_posture`]).
    pub fn switch_to_sit(
        &mut self,
        index: usize,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        self.switch_posture(index, movepoints::Stance::Crouch, movepoints::Gait::Walk)
    }

    /// `Switch2Stand` (`sub_5732F0`): походка `2` И стойка `2` — состояние «ни одна из двух взаимоисключающих кнопок не нажата», за тем же гейтом MP ([`Self::switch_posture`]).
    pub fn switch_to_stand(
        &mut self,
        index: usize,
    ) -> (
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    ) {
        self.switch_posture(
            index,
            movepoints::Stance::SimpleStand,
            movepoints::Gait::Walk,
        )
    }

    /// Переключатель `game.button.sit` у ВЫБРАННОГО тела — то, что делает клавиша `KeyC` ([`GpuScene::on_event`]): стоящий садится ([`Self::switch_to_sit`]), сидящий встаёт ([`Self::switch_to_stand`]), как двухсостоянная кнопка оригинала. `None`, если никто не выбран.
    pub fn toggle_selected_stance(
        &mut self,
    ) -> Option<(
        Option<movepoints::StanceChange>,
        Option<movepoints::GaitChange>,
    )> {
        // `Switch2Sit`/`Switch2Stand` читаются внутри `sub_56A420`, который активность в полёте пропускает целиком — [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        let crouching = self.try_body(index)?.stance.is_crouching();
        Some(if crouching {
            self.switch_to_stand(index)
        } else {
            self.switch_to_sit(index)
        })
    }

    /// `W` (DIK `0x11`, `byte_70DB99`): встать БЕЗУСЛОВНО. `sub_56A420` читает её отдельной клавишей рядом с двумя переключателями: `S` переключает присед, `R` бег, а `W` только зовёт `Switch2Stand`.
    pub fn stand_selected_up(&mut self) -> Option<()> {
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        self.switch_to_stand(index);
        Some(())
    }

    /// Переключатель `game.button.run` у ВЫБРАННОГО тела — то, что делает `KeyB` ([`GpuScene::on_event`]): идущий переходит в [`Self::switch_to_run`] (походка `1`, стойка `2`), бегущий — в [`Self::switch_to_stand`] (`2`, `2`), как нажато/отпущено у двухсостоянной кнопки оригинала. Пишутся обе половины: бег из приседа не оставляет тело сидеть (так `sub_5731D0` не делает никогда), и оба переключателя (`KeyB` и `KeyC` → [`Self::toggle_selected_stance`]) взаимоисключающи, как две кнопки.
    /// ОТСТУПЛЕНИЕ: у оригинала горячих клавиш для них нет (разведка `0x545F70`: `Scripts/Interface/*.txt` ничего не привязывает, это кнопки нижней панели); клавиши — добавка порта.
    /// Возвращает вердикт половины ПОХОДКИ (его печатает диагностика `KeyB`); стойка доступна через [`Self::switch_to_run`]/[`Self::switch_to_stand`]. `None`, если никто не выбран.
    pub fn toggle_selected_gait(&mut self) -> Option<movepoints::GaitChange> {
        // `Switch2Run`/`Switch2Stand` живут в том же пропускаемом блоке `sub_56A420` — [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        let running = self.try_body(index)?.gait == movepoints::Gait::Run;
        let (_, gait) = if running {
            self.switch_to_stand(index)
        } else {
            self.switch_to_run(index)
        };
        gait
    }

    /// Режим огня ВЫБРАННОГО тела на шаг вперёд — то, что делает `KeyM` ([`GpuScene::on_event`]).
    /// Оригинал переключает режимы тремя кнопками `GameFormDetail::WeaponSelector` (`Switch2Aimshot`/`Switch2Snapshot`/`Switch2Autoshot`) и хранит выбранный на стреляющей сущности (`sub_516640` читает его для ветки `mode == 2` в `sub_537FF0`). ОТСТУПЛЕНИЕ: интерфейса у порта нет, клавиша — добавка наравне с `KeyB` (походка) и `KeyC` (стойка), см. [`Self::toggle_selected_gait`]; цикл на одной клавише, потому что кнопки оригинала взаимоисключающи и достигать режим за одно нажатие не нужно.
    /// Оружие без очереди пропускается, а не предлагается и отвергается: [`crate::logic::shot::burst_available`] даёт `false` для [`accuracy::FireMode::Autoshot`] при `qty_in_auto_shot <= 1` (21 из 49 шипнутых стволов) — это гейт кнопки (`sub_53BBB0`); режим, в который тело нельзя поставить, оставил бы его без выстрела.
    /// Возвращает режим, на котором оказалось тело; `None`, если никто не выбран. Тело без оружия тоже листает: режим — состояние ТЕЛА и в оригинале, но достижимы только два режима, общие для всех стволов.
    pub fn toggle_selected_fire_mode(&mut self) -> Option<(usize, accuracy::FireMode)> {
        // `GameFormDetail::WeaponSelector` опрашивается из пропускаемого блока `sub_56A420` — [`Self::player_input_locked`].
        if self.player_input_locked() {
            return None;
        }
        let index = self.selected?;
        let placement = self.try_body(index)?;
        let burst_available = Self::body_weapon(placement, &self.item_tables)
            .is_some_and(|(weapon, _ammo)| shot::burst_available(weapon));
        let next = match placement.fire_mode {
            accuracy::FireMode::Aimed => accuracy::FireMode::Snapshot,
            accuracy::FireMode::Snapshot if burst_available => accuracy::FireMode::Autoshot,
            accuracy::FireMode::Snapshot | accuracy::FireMode::Autoshot => {
                accuracy::FireMode::Aimed
            }
        };
        self.try_body_mut(index)?.fire_mode = next;
        Some((index, next))
    }
}
