//! Интерфейс: состояние HUD.

use crate::level::scene::*;

impl GameScene {
    /// `a2 != nullptr` at `0x569F5D` -- is the player's seat the one the turn ring
    /// (`sub_557150`) is currently handing its `done` out-parameter to?
    ///
    /// Split out of [`Self::player_input_locked`] so a test can name the two halves apart, and so
    /// the "may I act at all" question has one answer for the whole scene.
    #[must_use]
    pub fn player_side_has_the_turn(&self) -> bool {
        self.turn_ring.current_side_code() == Some(turn_ring::PLAYER_SIDE_CODE)
    }

    /// The tactical cursor's own click (`Self::on_event`'s `MouseButton` handler) --
    /// resolves [`crate::logic::cursor_manager::choose_cursor_manager`] over [`Self::cursor_target`] and [`Self::selected`], the
    /// same chain the original's `sub_56ED30` uses to pick a manager, then dispatches on it.
    /// [`CursorManager::Select`]/[`CursorManager::Use`] select the hovered body through
    /// [`Self::try_select`]; [`CursorManager::Move`] starts a walk (M5.5b,
    /// [`Self::start_move_to_cursor`]); [`CursorManager::Attack`] is still an explicit `TODO`,
    /// since combat is a later milestone this port has not reached yet.
    ///
    /// CRITICAL FIX: refreshes [`Self::cursor_pick`] first
    /// ([`Self::refresh_cursor_pick_if_dirty`]'s own doc) -- a click must act on where the cursor
    /// IS right now, not wherever it was as of the last `render`.
    ///
    /// P1-17: the WHOLE method is the original's `sub_570DA0`, and `sub_570DA0` is reached only
    /// from `UsualInputManager::slot1` -- so an activity in flight skips it entirely, selection
    /// click and all ([`Self::player_input_locked`]).
    /// M8 block 5: the three questions `sub_573360` asks about the SELECTED unit before it looks
    /// at the cursor -- `sub_538050`/`sub_515EE0` for the seat and `sub_516A10(info, 32)` for the
    /// item in hand.
    ///
    /// `None` IS `GameForm+0x30 == nullptr` (`0x56ED60`): with nobody selected the original cannot
    /// ask any of the three, and answers [`CursorManager::Select`] outright.
    #[must_use]
    pub(in crate::level::scene) fn cursor_selection(&self) -> Option<cursor_manager::Selection> {
        let index = self.selected?;
        let placement = self.try_body(index)?;
        Some(cursor_manager::Selection {
            // Every placement this port puts on a map is a person; the vehicle visitor
            // (`sub_573620`) is reachable only once a vehicle can be the SELECTED unit, which
            // needs the boarding branch this port has not ported.
            // `N2.6`: вид сущности берётся из СЛОВА записи (`sub_516AC0`, группа `0x700`), а не
            // из «у порта все тела люди». Выделить технику порт уже умеет
            // ([`Self::try_select`]), и визитор машины (`sub_573620`) стал достижим.
            is_human: self
                .entities
                .entry(index)
                .is_none_or(|entry| entry.word().kind() == registry::KIND_PEOPLE),
            // `N2.6` ≙ `sub_515EE0`: сидит ли выделенный в носителе. До `N2` здесь стоял
            // литеральный `false` и ветка `Landing`/`Shipment` была недостижима.
            in_vehicle: self.carrier_of(index).is_some(),
            // ⛔ `sub_516A10(info, 32)` спрашивает про предмет В РУКЕ, а не про инвентарь целиком.
            // До 2026-08-13 здесь стоял `medikit_slot(&placement.inventory)`, то есть «есть ли
            // аптечка ГДЕ-НИБУДЬ», и живой тест это поймал: боец `player` носит
            // `standart_medikit` на левом колене, поэтому `Ctrl`+клик давал `Treatment` даже
            // когда в руке пистолет. Развилка `10 Treatment : 7 Attack` (`0x5733ED`,
            // безветочный `neg/sbb/and 3/add 7`) читает ровно `info` предмета в руке, который в
            // цепочке `0x5733DE` уже выбран.
            //
            // ⚠️ Отображение «класс 32 == аптечка» -- ДОПУЩЕНИЕ порта (бит 32 входит в четвёрку
            // недоказанных, см. модульный докомментарий `logic::slots`), и правка его не трогает:
            // она чинит ОБЛАСТЬ поиска, а не признак.
            holds_treatment_item: carried::holds_treatment_item(&placement.inventory),
        })
    }

    /// M8 block 5: the sticky half of the adviser predicates -- `GameForm+0x28`, the bit field the
    /// HUD's own mode buttons toggle.
    ///
    /// Only bit 2 (`STICKY_HACK`) can be up in this port today: the `H` key is wired
    /// ([`Self::toggle_hack_mode`]) and the other two buttons live on a HUD that does not exist
    /// yet. `selected_can_act` is the original's `GameForm+0x30 != nullptr && sel->vtable[5]()`.
    #[must_use]
    pub(in crate::level::scene) fn sticky_modes(&self) -> cursor_manager::StickyModes {
        cursor_manager::StickyModes {
            bits: if self.hack_mode {
                cursor_manager::STICKY_HACK
            } else {
                0
            },
            selected_can_act: self.selected.is_some(),
        }
    }

    /// M8 block 4: one frame of live game state in the shape
    /// [`crate::level::hud::Hud::sync`] reads — the inputs of `sub_571B50`, `sub_571D00`,
    /// `sub_466B30`, `sub_4668F0` and `sub_4669B0` gathered in one place.
    ///
    /// This is the wiring the milestone is about: before it, `GameScreen.txt` was drawn as
    /// pictures on their authored state and nothing in the running game touched a single widget.
    ///
    /// ⚠️ **The status mask is always zero.** `sub_516DF0(person, {2,4,6})` reads three effect
    /// timers whose damage types are `shock`, `electric` and `flame`, and this port routes exactly
    /// those two of the three into [`crate::logic::damage::DamageOutcome::UnmodelledPool`] — it
    /// keeps no such pool at all. So `electric`/`shock`/`flame` stay dark, which is honest: the
    /// lamps are wired to the right question and this port has no answer yet.
    #[must_use]
    pub(in crate::level::scene) fn hud_state(&self) -> crate::level::hud::HudState {
        use crate::level::hud::{HudState, MonitorRow, SelectedBody, MONITORS};

        let monitors: Vec<MonitorRow> = self
            .squad_panel_order()
            .into_iter()
            .filter_map(|index| self.try_body(index).map(|row| (index, row)))
            // [ДИЗ] `HumanIcons::sub_570C70` — близнец `RobotIcons::sub_570D30`, и это
            // ЕДИНСТВЕННЫЙ обработчик, заводящий `PersonIconMgr::Icon`. Порядок его проверок:
            //
            //   0x570C9E  call dword ptr [eax + 0x14]   ; слот 5 = AsHuman()
            //   0x570CA5  je   0x570CCD                 ; NULL -> выход, строки НЕ будет
            //   0x570CA9  call 0x516670                 ; team
            //   0x570CAE  cmp  eax, 4 ; jne             ; ровно player
            //
            // Тела слотов — по три байта: `0x4ED350 = xor eax,eax; ret` (NULL) и
            // `0x514BB0 = mov eax,ecx; ret` (this). У `VehicleEntity` слот 5 отдаёт NULL, а `this`
            // отдаёт слот 7 (`AsVehicle`) — его и спрашивает менеджер ВЕРХНИХ панелей. ⇒ **тело
            // машины отсеивается ДО проверки команды**, и взломанный робот не занимает строку в
            // отряде ни при каких условиях. Его место — своя панель `VehicleMonitor`.
            //
            // ⛔ Прятать портрет у техники, оставляя ей строку, — неверная имитация: строки нет
            // вовсе. Так делал этот порт до 2026-08-13, и владелец увидел пустую аватарку у
            // взломанного дрона..
            // V1c: порядок берётся ЕДИНСТВЕННЫМ источником -- [`Self::squad_panel_order`], тем
            // же, что индексирует цифровой ряд. Два порядка разошлись бы ровно так, как разошлись
            // Панель показывала хакера первым, а `1` звала Джоба.
            .take(MONITORS)
            .map(|(index, placement)| MonitorRow {
                body: index,
                // `sub_4666F0` writes `itoa` of the live pool; `maxhealth` is its `max`.
                health: placement.health.map_or(0, |health| health.current),
                max_health: placement.health.map_or(0, |health| health.max),
                // `sub_466820`, the same for the MP balance the whole port already spends from.
                movepoints: placement.current_mp.unwrap_or(0),
                max_movepoints: placement
                    .movement
                    .as_ref()
                    .map_or(0, |movement| movement.turn_start_mp),
                selected: self.selected == Some(index),
                // Сидящий в носителе — поле `carrier` записи (`HumanContext+0x118`),
                // не строка расстановки.
                in_vehicle: self
                    .entities
                    .payload(index)
                    .is_some_and(|body| body.carrier().is_some()),
                // п.15 (§A9) ≙ бит 2 слова статуса: нерозданные очки уровня — источник
                // `sub_514190` (фиксация нового уровня даёт `free_points += levelup_rise`,
                // событие 0x32; лампа горит, пока очки не розданы).
                levelup: placement
                    .experience
                    .as_ref()
                    .is_some_and(|exp| exp.free_points > 0),
                // ≙ бит 3: тело в панике — `PanicPlayer` держит его ровно на время
                // назначенного состояния (Normal поведением не обладает и не назначается).
                in_panic: self.panic_player.assigned() == Some(index),
                // ≙ бит 1: тело сейчас идёт — своя активность движения сцены.
                in_movement: self
                    .active_movements
                    .iter()
                    .any(|movement| movement.index == index),
                // Портрет — `c_str(proto + 4)` (`sub_52BD00(sub_5B23E0(entity))`), то есть имя
                // прототипа тела. Ветки «спрятать картинку у техники» здесь больше нет и быть не
                // должно: техника до этого места не доходит (см. фильтр выше). Раньше ветка была,
                // и она маскировала настоящий дефект пустой аватаркой.
                sys_name: placement.sys_name.clone(),
                // ≙ `PersonMonitor::refresh` (`sub_4682A0`): состояние портрета — ОДНО
                // поле `dword [icon+0x10]` на три значения, и живое тело различает по нему ровно
                // выделенность. [ДИЗ] `0x4683FB` — развилка, склеивающая путь картинки из
                // `"pictures/interface/portraits/" + sys_name + suffix + ".tga"`, где суффикс берётся
                // из `off_6F2100` (`_gray`, состояние `0`) и `off_6F2104` (`_dead`, состояние `2`);
                // у состояния `1` суффикса нет. Обесцвечивания на лету в движке НЕТ вовсе — грузится
                // другой файл, и [ДАН] тройка `X.tga`/`X_gray.tga`/`X_dead.tga` (34×34, 24 bpp)
                // шипнута на каждого из 13 героев, причём в `_gray` `r == g == b` на всех пикселях.
                //
                // Писателем состояния служит `Icon::setPortrait` (`0x4668C0`), которого зовёт
                // `HumanIcons::onEntityEvent` (`0x570A30`, case 11) — событие `0x0B` шлёт
                // `ActiveContext::SetActive` (`0x51F950`) и только при СМЕНЕ флага, а флаг двигают
                // `Selector` (`sub_572F80`) и `Deselector` (`sub_571F50`).
                //
                // ⛔ Это НЕ механизм иконок техники: у отряда
                // свой класс со своими vtable `0x693814`/`0x693820`. Совпадение только в номере
                // события..
                //
                // ⛔ До раунда 9 порт выбирал состояние по одному здоровью, `Gray` не производился
                // рантаймом НИ РАЗУ (только тестами), и снятие выделения не меняло на экране ничего.
                portrait: match placement.health {
                    Some(health) if health.current > 0 => {
                        // Никто не выделен ⇒ серые ВСЕ: `Deselector` пишет `0` бывшему выделенному,
                        // а больше состояние `1` взяться неоткуда.
                        if self.selected == Some(index) {
                            crate::level::hud::PortraitState::Normal
                        } else {
                            crate::level::hud::PortraitState::Gray
                        }
                    }
                    _ => crate::level::hud::PortraitState::Dead,
                },
            })
            .collect();

        let selected = self.selected.and_then(|index| {
            let placement = self.try_body(index)?;
            // 2026-08-14 ≙ `GameFormDetail::WeaponSelector::visit` (`sub_5736C0`), which is the
            // ONLY thing that calls `GameScreen::setWeapon` (`sub_466B30`) with a body's data
            // It opens with
            // `0x5736CB push 0x7ff` / `0x5736D9 call 0x516A10` -- the ACTIVE item, any class -- and
            // then branches on that item's class:
            //
            // * `1` (weapon)                -> `sub_56F860`: icon + cartridge line + the three
            //                                  fire-mode buttons;
            // * `32` (medikit)              -> `sub_56F750`: icon, no cartridge, no buttons;
            // * `4|256|512|1024`            -> `sub_56F640`: the same;
            // * nullptr                     -> `sub_56F0A0`: icon hidden, line blanked.
            //
            // ⛔ Until 2026-08-14 this port filled all three from `carried::weapon_in_hands`, so
            // `B` changed the active item and the panel went on showing the pistol -- the owner's
            // second defect report.
            let active = Self::active_item_slot_of(placement, carried::class::ANY)
                .and_then(|slot| placement.inventory.slot(slot));
            // The `1` arm's own precondition: a weapon whose row the tables still carry.
            let armed = active.and_then(|item| {
                let weapon = item.weapon(&self.item_tables)?;
                Some((weapon, item.ammo(&self.item_tables)))
            });
            let shot_costs = [
                accuracy::FireMode::Aimed,
                accuracy::FireMode::Snapshot,
                accuracy::FireMode::Autoshot,
            ]
            .map(|mode| {
                // Цена отвечает ЛЮБОМУ стволу (`sub_537EF0`); None в слоте — это
                // КНОПОЧНЫЙ гейт очереди (`sub_53BBB0`, ≙ `shot::burst_available`): у
                // кнопок Aimshot/Snapshot его нет вовсе.
                armed.and_then(|(weapon, _)| {
                    (mode != accuracy::FireMode::Autoshot || shot::burst_available(weapon))
                        .then(|| shot::mp_cost(weapon, mode))
                })
            });
            // `sub_515D60(person, zone)` is `*(person + 23 + zone)` and the zone codes run
            // `1 head, 2 body, 3 hands, 4 legs` -- exactly slots 1..4 of the same five-dword block
            // `StatPenalties` already models (`pool+23..+27`).
            let slots = placement.stat_penalties.slots();
            Some(SelectedBody {
                wounds: [slots[1], slots[2], slots[3], slots[4]],
                effects: 0,
                running: placement.gait == movepoints::Gait::Run,
                crouching: placement.stance.is_crouching(),
                can_run: placement.can_run,
                can_crouch: movepoints::can_crouch(placement.wears_scuba),
                sticky_use: self.sticky_modes().bits & cursor_manager::STICKY_USE != 0,
                sticky_hack: self.sticky_modes().bits & cursor_manager::STICKY_HACK != 0,
                // F5: `sub_516C40`, the storage's `+72` -- the live field now, not the `false`
                // this port hard-coded while nothing could set it.
                fast_access: placement.fast_access,
                // M8/B3-1: was `item_model` -- see `crate::level::hud::ICON_PREFIX`'s corrected
                // doc, the whole-corpus measurement is the other way (181/182 resolve via
                // `item_shader`, only 45/182 via `item_model`).
                //
                // Taken off the ACTIVE item whatever its class, because all three of
                // `sub_56F860`/`sub_56F750`/`sub_56F640` end in the same `sub_466B30(hud, name)`.
                weapon_icon: active
                    .and_then(|item| item_common(item, &self.item_tables))
                    .map(|common| common.item_shader.clone())
                    .filter(|stem| !stem.is_empty()),
                // ⚠️ [ВЫВОД ПОРТА] the non-weapon arms write SOMETHING here too (`sub_55EE80` for a
                // medikit, `sub_55ED90` for the rest), and what they format is not recovered. An
                // empty line invents nothing; a cartridge name would be a lie, since only the
                // weapon arm has one.
                ammo_text: armed
                    .and_then(|(_, ammo)| ammo)
                    .map_or(String::new(), |ammo| ammo.common.name.clone()),
                shot_costs,
                // `sub_56F860` is the only arm that touches the three fire-mode buttons at all.
                active_is_weapon: armed.is_some(),
                fire_mode: placement.fire_mode as usize,
                current_mp: placement.current_mp.unwrap_or(0),
                can_reload: Self::active_item_slot_of(placement, carried::class::WEAPON)
                    .is_some_and(|slot| {
                        carried::can_reload(&placement.inventory, &self.item_tables, slot)
                    }),
            })
        });

        // The model ([`Self::messages`]) keeps the WHOLE history;
        // [`Self::message_window`] shows the last `message_extent.lines()` of it, shifted up by
        // [`Self::message_scroll`] — the ONE-LINE scroll the pane's own left-hand
        // `message_scroll_up`/`message_scroll_down` arrows drive (`sub_465BD0`), while
        // `message_extent_px` carries the half-step extent the right-hand `message_up`/
        // `message_down` column and `Num ±` walk (`sub_464BA0`/`sub_4647A0`).
        HudState {
            selected,
            monitors,
            in_combat: self.combat_mode,
            roofs_hidden: self.floor_visibility == FloorVisibility::GroundOnly,
            visibility_shown: self.visibility_zones_sticky,
            messages: self.message_window().to_vec(),
            message_extent_px: self.message_extent_anim.round() as i32,
            // W5c: строки `VehicleMonitor` — из СПИСКА-СОСТОЯНИЯ (`HackVehicleMgr`),
            // порядок = порядок взлома; значения — живые, как у `monitors`. Пул панелей
            // берёт первые [`crate::level::hud::VEHICLE_MONITORS`] строк.
            vehicles: self
                .hack_vehicle_roster
                .iter()
                .copied()
                .filter(|index| !self.is_gone(*index))
                .filter_map(|index| {
                    let placement = self.body(index);
                    Some(crate::level::hud::VehicleRow {
                        body: index,
                        health: placement.health.map_or(0, |health| health.current),
                        movepoints: placement.current_mp.unwrap_or(0),
                        selected: self.selected == Some(index),
                    })
                })
                .take(crate::level::hud::VEHICLE_MONITORS)
                .collect(),
            // п.15: модель `dword_70D960` — топливо мигания `levelup`.
            clock_seconds: self.clock_seconds,
        }
    }
}
