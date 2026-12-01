//! Интерфейс: состояние HUD.

use crate::level::scene::*;

impl GameScene {
    /// `a2 != nullptr` в `0x569F5D`: то ли место игрока, которому кольцо ходов (`sub_557150`) сейчас отдаёт свой out-параметр `done`? Вынесено из `Self::player_input_locked`, чтобы тест мог назвать две половины раздельно, а вопрос «могу ли я действовать вообще» имел один ответ на всю сцену.
    #[must_use]
    pub fn player_side_has_the_turn(&self) -> bool {
        self.turn.ring.current_side_code() == Some(turn_ring::PLAYER_SIDE_CODE)
    }

    /// Клик тактического курсора (`MouseButton` в `Self::on_event`): разрешает `crate::logic::cursor_manager::choose_cursor_manager` над [`Self::cursor_target`] и [`World::selected`] — той же цепочкой, что у `sub_56ED30` оригинала, — и диспетчеризует. [`CursorManager::Select`]/[`CursorManager::Use`] выбирают тело под курсором ([`Self::try_select`]); [`CursorManager::Move`] начинает ходьбу ([`Self::start_move_to_cursor`]); [`CursorManager::Attack`] — явный `TODO` (бой — более поздняя веха).
    /// Сначала обновляется [`CursorState::pick`] ([`Self::refresh_cursor_pick_if_dirty`]): клик действует там, где курсор СЕЙЧАС, а не где был на последнем `render`. ВЕСЬ метод — `sub_570DA0` оригинала, а `sub_570DA0` достижим только из `UsualInputManager::slot1`, поэтому идущая активность его пропускает целиком, выделяющий клик включая ([`Self::player_input_locked`]).
    /// Три вопроса, которые `sub_573360` задаёт о ВЫДЕЛЕННОМ юните до взгляда на курсор: `sub_538050`/`sub_515EE0` для места и `sub_516A10(info, 32)` для предмета в руке. `None` — это `GameForm+0x30 == nullptr` (`0x56ED60`): без выделенного оригинал не может задать ни один и отвечает [`CursorManager::Select`] сразу.
    #[must_use]
    pub(in crate::level::scene) fn cursor_selection(&self) -> Option<cursor_manager::Selection> {
        let index = self.world.selected?;
        let placement = self.try_body(index)?;
        Some(cursor_manager::Selection {
            // Вид сущности берётся из СЛОВА записи (`sub_516AC0`, группа `0x700`), а не из «у порта все тела люди»: выделить технику порт умеет ([`Self::try_select`]), и визитор машины (`sub_573620`) достижим только пока машина может быть ВЫДЕЛЕННЫМ юнитом (ветка посадки; иначе `sub_573620` недостижим).
            is_human: self
                .world
                .entities
                .entry(index)
                .is_none_or(|entry| entry.word().kind() == registry::KIND_PEOPLE),
            // ≙ `sub_515EE0`: сидит ли выделенный в носителе. Раньше стоял литеральный `false`, и ветка `Landing`/`Shipment` была недостижима.
            in_vehicle: self.carrier_of(index).is_some(),
            // `sub_516A10(info, 32)` спрашивает про АКТИВНЫЙ предмет (руки или выбор быстрого доступа), а не про инвентарь целиком: прежнее `medikit_slot(&placement.inventory)` («аптечка ГДЕ-НИБУДЬ») давало `Treatment` по `Ctrl`+клику, даже когда в руке пистолет (боец `player` носит `standart_medikit` на левом колене). Развилка `10 Treatment : 7 Attack` (`0x5733ED`, безветочный `neg/sbb/and 3/add 7`) читает ровно `info` предмета в руке, уже выбранный цепочкой `0x5733DE`. ⚠️ Отображение «класс 32 == аптечка» — ДОПУЩЕНИЕ порта (бит 32 в четвёрке недоказанных, см. `logic::slots`); правка чинит ОБЛАСТЬ поиска, а не признак.
            holds_treatment_item: Self::active_item_slot_of(placement, carried::class::MEDIKIT)
                .is_some(),
        })
    }

    /// Липкая половина предикатов adviser'а — `GameForm+0x28`, битовое поле, которое переключают кнопки режимов HUD. Сегодня у порта может быть поднят только бит 2 (`STICKY_HACK`): его взводит кнопка HUD ([`Self::toggle_hack_mode`], `sub_56DEE0` команда `2`), а не клавиша: `H` — удерживаемая половина (`HeldKeys::hack`). `selected_can_act` — `GameForm+0x30 != nullptr && sel->vtable[5]()` оригинала.
    #[must_use]
    pub(in crate::level::scene) fn sticky_modes(&self) -> cursor_manager::StickyModes {
        cursor_manager::StickyModes {
            bits: if self.world.hack_mode {
                cursor_manager::STICKY_HACK
            } else {
                0
            },
            selected_can_act: self.selected_person().is_some(),
        }
    }

    /// Один кадр живого состояния игры в форме, которую читает [`crate::level::hud::Hud::sync`]: входы `sub_571B50`, `sub_571D00`, `sub_466B30`, `sub_4668F0` и `sub_4669B0` в одном месте. Без этого `GameScreen.txt` рисовался картинками на авторском состоянии, и ничто в живой игре не касалось ни одного виджета.
    /// ⚠️ Маска статусов всегда нулевая: `sub_516DF0(person, {2,4,6})` читает три таймера эффектов с типами урона `shock`, `electric` и `flame`, а порт ведёт для них очки хода и канал точности ([`crate::logic::damage::DamageOutcome::Shock`]), но не таймеры эффектов. Лампы `electric`/`shock`/`flame` остаются тёмными: подключены к верному вопросу, ответа у порта пока нет.
    #[must_use]
    pub(in crate::level::scene) fn hud_state(&self) -> crate::level::hud::HudState {
        use crate::level::hud::{HudState, MonitorRow, SelectedBody, MONITORS};

        // YOLO «группа отряда»: подсвечен каждый член группы (у оригинала флаг выделения на каждом теле, `ctx+0x30`).
        let highlighted =
            |index: usize| self.world.selected == Some(index) || self.world.group.contains(&index);
        let monitors: Vec<MonitorRow> = self
            .squad_panel_order()
            .into_iter()
            .filter_map(|index| self.try_body(index).map(|row| (index, row)))
            // {ДИЗ} `HumanIcons::sub_570C70` — близнец `RobotIcons::sub_570D30` и ЕДИНСТВЕННЫЙ обработчик, заводящий `PersonIconMgr::Icon`. Порядок проверок: `0x570C9E call dword ptr [eax + 0x14]` (слот 5 = AsHuman()), `0x570CA5 je 0x570CCD` (NULL → выход, строки НЕ будет), `0x570CA9 call 0x516670` (team), `0x570CAE cmp eax, 4 ; jne` (ровно player). Тела слотов — по три байта: `0x4ED350 = xor eax,eax; ret` (NULL) и `0x514BB0 = mov eax,ecx; ret` (this); у `VehicleEntity` слот 5 отдаёт NULL, а `this` отдаёт слот 7 (`AsVehicle`) — его спрашивает менеджер ВЕРХНИХ панелей. Тело машины отсеивается ДО проверки команды, и взломанный робот не занимает строку в отряде ни при каких условиях; его место — своя панель `VehicleMonitor`. Прятать портрет у техники, оставляя ей строку, — неверная имитация (владелец видел пустую аватарку у взломанного дрона): строки нет вовсе.
            // Порядок берётся ЕДИНСТВЕННЫМ источником — [`Self::squad_panel_order`], тем же, что индексирует цифровой ряд: два порядка разошлись бы так, как разошлись раньше (панель показывала хакера первым, а `1` звала Джоба).
            .map(|(index, placement)| MonitorRow {
                body: index,
                // `sub_4666F0` пишет `itoa` живого пула; `maxhealth` — его `max`.
                health: placement.health.map_or(0, |health| health.current),
                max_health: placement.health.map_or(0, |health| health.max),
                // `sub_466820` — то же для баланса MP, из которого порт уже тратит.
                movepoints: placement.current_mp.unwrap_or(0),
                max_movepoints: placement
                    .movement
                    .as_ref()
                    .map_or(0, |movement| movement.turn_start_mp),
                selected: highlighted(index),
                // Сидящий в носителе — поле `carrier` записи (`HumanContext+0x118`), не строка расстановки.
                in_vehicle: self
                    .world
                    .entities
                    .payload(index)
                    .is_some_and(|body| body.carrier().is_some()),
                // ≙ бит 2 слова статуса: нераспределённые очки уровня — источник `sub_514190` (фиксация нового уровня даёт `free_points += levelup_rise`, событие 0x32; лампа горит, пока очки не розданы).
                levelup: placement
                    .experience
                    .as_ref()
                    .is_some_and(|exp| exp.free_points > 0),
                // ≙ бит 3: тело в панике — `PanicPlayer` держит его ровно на время назначенного состояния (Normal поведением не обладает и не назначается).
                in_panic: self.turn.panic_player.assigned() == Some(index),
                // ≙ бит 1: тело сейчас идёт — своя активность движения сцены.
                in_movement: self
                    .movement
                    .active
                    .iter()
                    .any(|movement| movement.index == index),
                // Портрет — `c_str(proto + 4)` (`sub_52BD00(sub_5B23E0(entity))`), то есть имя прототипа тела. Ветки «спрятать картинку у техники» нет и быть не должно: техника досюда не доходит (фильтр выше); раньше ветка была и маскировала настоящий дефект пустой аватаркой.
                sys_name: placement.sys_name.clone(),
                // ≙ `PersonMonitor::refresh` (`sub_4682A0`): состояние портрета — ОДНО поле `dword [icon+0x10]` на три значения, и живое тело различает по нему ровно выделенность. {ДИЗ} `0x4683FB` — развилка, склеивающая путь `"pictures/interface/portraits/" + sys_name + suffix + ".tga"`, суффикс из `off_6F2100` (`_gray`, состояние `0`) и `off_6F2104` (`_dead`, состояние `2`); у состояния `1` суффикса нет. Обесцвечивания на лету в движке нет: грузится другой файл, и {ДАН} тройка `X.tga`/`X_gray.tga`/`X_dead.tga` (34×34, 24 bpp) шипнута на каждого из 13 героев, причём в `_gray` `r == g == b` на всех пикселях.
                // Писатель состояния — `Icon::setPortrait` (`0x4668C0`), его зовёт `HumanIcons::onEntityEvent` (`0x570A30`, case 11); событие `0x0B` шлёт `ActiveContext::SetActive` (`0x51F950`) только при СМЕНЕ флага, а флаг двигают `Selector` (`sub_572F80`) и `Deselector` (`sub_571F50`). Это НЕ механизм иконок техники: у отряда свой класс со своими vtable `0x693814`/`0x693820`, совпадает только номер события.
                // Порт выбирал состояние по одному здоровью, `Gray` рантаймом не производился НИ РАЗУ (только тестами), и снятие выделения не меняло на экране ничего.
                portrait: match placement.health {
                    Some(health) if health.current > 0 => {
                        // Никто не выделен ⇒ серые ВСЕ: `Deselector` пишет `0` бывшему выделенному, а состоянию `1` больше неоткуда взяться.
                        if highlighted(index) {
                            crate::level::hud::PortraitState::Normal
                        } else {
                            crate::level::hud::PortraitState::Gray
                        }
                    }
                    _ => crate::level::hud::PortraitState::Dead,
                },
            })
            .collect();

        let selected = self.world.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            // ≙ `GameFormDetail::WeaponSelector::visit` (`sub_5736C0`) — ЕДИНСТВЕННОЕ, что зовёт `GameScreen::setWeapon` (`sub_466B30`) с данными тела. Открывается `0x5736CB push 0x7ff` / `0x5736D9 call 0x516A10` — АКТИВНЫЙ предмет любого класса — и ветвится по классу: `1` (оружие) → `sub_56F860`: иконка + строка патронов + три кнопки режима; `32` (аптечка) → `sub_56F750`: иконка, без патронов и кнопок; `4|256|512|1024` → `sub_56F640`: то же; nullptr → `sub_56F0A0`: иконка скрыта, строка пуста. Раньше порт брал все три из `carried::weapon_in_hands`: `B` менял активный предмет, а панель продолжала показывать пистолет.
            let active = Self::active_item_slot_of(placement, carried::class::ANY)
                .and_then(|slot| placement.inventory.slot(slot));
            // Предусловие ветки `1`: оружие, чью строку ещё несут таблицы.
            let armed = active.and_then(|item| {
                let weapon = item.weapon(&self.level.item_tables)?;
                Some((weapon, item.ammo(&self.level.item_tables)))
            });
            let shot_costs = [
                accuracy::FireMode::Aimed,
                accuracy::FireMode::Snapshot,
                accuracy::FireMode::Autoshot,
            ]
            .map(|mode| {
                // Цена отвечает ЛЮБОМУ стволу (`sub_537EF0`); None в слоте — КНОПОЧНЫЙ гейт очереди (`sub_53BBB0`, ≙ `shot::burst_available`): у кнопок Aimshot/Snapshot его нет вовсе.
                armed.and_then(|(weapon, _)| {
                    (mode != accuracy::FireMode::Autoshot || shot::burst_available(weapon))
                        .then(|| shot::mp_cost(weapon, mode, &self.level.unit_inv_extra()))
                })
            });
            // `sub_515D60(person, zone)` — `*(person + 23 + zone)`, коды зон `1 head, 2 body, 3 hands, 4 legs` — ровно слоты 1..4 того же блока из пяти dword, который уже моделирует `StatPenalties` (`pool+23..+27`).
            let slots = placement.stat_penalties.slots();
            // Подпись патронов ВСТРОЕННОГО оружия техники: `tech.<sys_name>.ammo_info` из
            // `locale2.txt` (`TechInfo::ammo_info`, `PeopleTables::localize`). Это ТИП боеприпаса,
            // не остаток: строку остатка ведёт `machine_ammo_of`, и подменять её подписью нельзя.
            // У техники без встроенного оружия (`tech_weapon: None`) подписи нет вовсе — у человека
            // остаётся прежняя ветка активного патрона.
            let tech_ammo_text = (placement.is_vehicle && placement.tech_weapon.is_some())
                .then(|| {
                    self.level
                        .locale2()
                        .field_owned("tech", &placement.sys_name, "ammo_info")
                })
                .unwrap_or_default();
            Some(SelectedBody {
                wounds: [slots[1], slots[2], slots[3], slots[4]],
                effects: 0,
                running: placement.gait == movepoints::Gait::Run,
                crouching: placement.stance.is_crouching(),
                can_run: placement.can_run,
                can_crouch: movepoints::can_crouch(placement.wears_scuba),
                sticky_use: self.sticky_modes().bits & cursor_manager::STICKY_USE != 0,
                sticky_hack: self.sticky_modes().bits & cursor_manager::STICKY_HACK != 0,
                // `sub_516C40`, `+72` хранилища — живое поле, а не зашитое `false`.
                fast_access: placement.fast_access,
                // Иконка берётся с АКТИВНОГО предмета любого класса, потому что все три `sub_56F860`/`sub_56F750`/`sub_56F640` кончаются одним `sub_466B30(hud, name)`. Колонка — `item_shader`, а не `item_model` (корпус: 181/182 разрешаются через `item_shader`, только 45/182 через `item_model`; см. `crate::level::hud::ICON_PREFIX`).
                weapon_icon: active
                    .and_then(|item| item_common(item, &self.level.item_tables))
                    .map(|common| common.item_shader.clone())
                    .filter(|stem| !stem.is_empty()),
                // {ВЫВОД ПОРТА} ветки не-оружия тоже пишут ЗДЕСЬ что-то (`sub_55EE80` для аптечки, `sub_55ED90` для прочего), но что именно они форматируют — не восстановлено. Пустая строка ничего не выдумывает; имя патрона было бы ложью, у него только ветка оружия. Встроенное оружие техники — единственное исключение: подпись `tech.<имя>.ammo_info` описывает ТИП боеприпаса, а не остаток.
                ammo_text: if placement.is_vehicle {
                    tech_ammo_text
                } else {
                    armed
                        .and_then(|(_, ammo)| ammo)
                        .map_or(String::new(), |ammo| ammo.common.name.clone())
                },
                shot_costs,
                // `sub_56F860` — единственная ветка, трогающая три кнопки режима огня вообще.
                active_is_weapon: armed.is_some(),
                fire_mode: placement.fire_mode as usize,
                current_mp: placement.current_mp.unwrap_or(0),
                can_reload: Self::active_item_slot_of(placement, carried::class::WEAPON)
                    .is_some_and(|slot| {
                        carried::can_reload(&placement.inventory, &self.level.item_tables, slot)
                    }),
            })
        });

        // Модель ([`MessageLog::lines`]) хранит ВСЮ историю; [`Self::message_window`] показывает последние `message_extent.lines()` со сдвигом [`MessageLog::scroll`] — ПОСТРОЧНЫМ скроллом, который крутят левые стрелки панели `message_scroll_up`/`message_scroll_down` (`sub_465BD0`); `message_extent_px` несёт полушаговый размер, по которому ходят правый столбик `message_up`/`message_down` и `Num ±` (`sub_464BA0`/`sub_4647A0`).
        HudState {
            monitor_capacity: monitors.len().max(MONITORS),
            selected,
            monitors,
            in_combat: self.world.combat.current,
            roofs_hidden: self.world.floor_visibility == FloorVisibility::GroundOnly,
            visibility_shown: self.sighting.zones_sticky,
            messages: self.message_window().to_vec(),
            message_extent_px: self.messages.extent_anim.round() as i32,
            // Строки `VehicleMonitor` — из СПИСКА-СОСТОЯНИЯ (`HackVehicleMgr`), порядок = порядок взлома; значения живые, как у `monitors`. Пул панелей берёт первые [`crate::level::hud::VEHICLE_MONITORS`] строк.
            vehicles: self
                .sighting
                .hack_vehicle_roster
                .iter()
                .copied()
                .filter(|index| !self.is_gone(*index))
                .map(|index| {
                    let placement = self.body(index);
                    crate::level::hud::VehicleRow {
                        body: index,
                        health: placement.health.map_or(0, |health| health.current),
                        movepoints: placement.current_mp.unwrap_or(0),
                        selected: self.world.selected == Some(index),
                    }
                })
                .take(crate::level::hud::VEHICLE_MONITORS)
                .collect(),
            // Модель `dword_70D960` — топливо мигания `levelup`.
            clock_seconds: self.world.clock_seconds,
            group: self.group_stances(),
        }
    }

    /// {ВЫВ решение порта} YOLO «группа отряда»: вид кнопок «бег» и «сидя» по членам выделенной группы ([`crate::level::hud::GroupStances`]); включена — если стойка доступна хоть одному (щелчок действует, как клавиши `R`/`S`, [`Self::group_stance_key`]). `None` — группы нет или выбран одиночный.
    fn group_stances(&self) -> Option<crate::level::hud::GroupStances> {
        use crate::level::hud::{GroupStances, ToggleLook};
        if self.world.selected.is_some() || self.world.group.is_empty() || !self.squad_group_on() {
            return None;
        }
        let members: Vec<_> = self
            .world
            .group
            .iter()
            .filter_map(|&body| self.try_body(body))
            .collect();
        let count = |have: fn(&crate::logic::placement::PopulationPlacement) -> bool| {
            ToggleLook::of(
                members.iter().filter(|placement| have(placement)).count(),
                members.len(),
            )
        };
        Some(GroupStances {
            running: count(|placement| placement.gait == movepoints::Gait::Run),
            crouching: count(|placement| placement.stance.is_crouching()),
            can_run: members.iter().any(|placement| placement.can_run),
            can_crouch: members
                .iter()
                .any(|placement| movepoints::can_crouch(placement.wears_scuba)),
        })
    }
}
