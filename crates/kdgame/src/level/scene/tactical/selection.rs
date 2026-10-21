//! Тактика: выбор бойца, кольца выбора.

use crate::level::scene::*;

impl GameScene {
    /// Выбранное тело — номер сущности: для теста/капчуры, которой нужно проверить или вести выбор мимо [`Self::on_event`]. Установить так же — [`Self::debug_select`]; «выбрать того, кто стоит на этом гексе» для капчур (`examples/shoot.rs`) — [`Self::debug_select_by_hex`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn selected(&self) -> Option<usize> {
        self.world.selected
    }

    /// ≙ кнопка `eyes`, `sub_56DEE0` case 4 → `sub_56FF10`: переключатель «вид из глаз солдата».
    /// Уже режим `2` (`*(*(cam+76) - 4) == 2`) → `sub_4942B0(cam)` возвращает свободную камеру за
    /// [`Camera::PERSON_CAMERA_EXIT_SECONDS`]; иначе обход реестра за ПЕРВЫМ выделенным телом и
    /// `sub_493980(cam, id)` → `sub_4B7FE0` строит стратегию на кости тела. У порта одно выделение:
    /// «первое выделенное» — [`World::selected`]; нет выделенного или `view_bone` — режим не
    /// меняется (гейт `sub_4B7C10`). ОТСТУПЛЕНИЕ: куда свободная камера возвращается — выбор порта
    /// (оригинал держит предрежимную позу в уничтожаемой стратегии): в позу при входе в режим.
    /// Кого показывает вид — ПЕРВОЕ ВЫДЕЛЕННОЕ тело стороны `4` обходом реестра, не поле «что
    /// выделено». `{ДИЗ 0x40344D..0x4034AA}`, хвост кадра камеры `sub_402CF0`:
    ///
    /// ```text
    /// 0x40344d  push 0x3b0000 / push 4 / push 0x700   ; ТОЛЬКО сторона игрока, все три вида
    /// 0x403483  call 0x538050                         ; контекст записи
    /// 0x40348a  call 0x633800                         ; байт контекста +0x30 -- выделение
    /// 0x403491  jne 0x40349d                          ; ненулевой -> взять эту и ОБОРВАТЬ обход
    /// 0x4034a2  call 0x59c750                         ; её номер
    /// 0x4034aa  call 0x493980                         ; и переключить камеру на неё
    /// ```
    ///
    /// Байт `+0x30` контекста — выделение: единственный писатель `sub_51F950`
    /// (`ActiveContext::SetActive`, `{ДИЗ 0x51F956}`), при СМЕНЕ шлёт по шине сущности код `0xB`.
    /// ⚠️ `sub_633800` — четыре байта (`return *(this+48)`), COMDAT-folding слил её с геттерами
    /// чужих классов: смысл взят у писателя, не из вызывающих. У движка выделение — флаг НА КАЖДОМ
    /// теле, обход берёт первое по слоту; у порта одно тело, которое может быть и не из отряда
    /// (`Self::select_body` пускает любое) — оригинал такое не выдаст (маска `4`) и берёт первого
    /// выделенного бойца ОТРЯДА.
    #[must_use]
    pub(in crate::level::scene) fn first_selected_squad_body(&self) -> Option<usize> {
        let selected = self.world.selected?;
        self.world
            .entities
            .walk(
                registry::ANY_KIND,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .map(|(number, _)| number)
            // Обход ОБРЫВАЕТСЯ на первом подходящем — не «собрать всех».
            .find(|&number| number == selected)
    }

    /// ЕДИНСТВЕННЫЙ гейт на всех путях в [`Self::select`]: `Select`/`Use` в [`Self::handle_tactical_click`] и [`Self::debug_select`] зовут его, а не проверяют [`crate::logic::squad::can_select`] каждый по-своему (раньше проверка дублировалась на обоих местах вызова — разрыв «два места согласны по договорённости, а не по построению»). Возвращает, состоялся ли выбор; отказывает (и сообщает причину, с троттлингом — [`DebugFlags::refused_selection_diagnostics`]), когда `index` вне диапазона или гейт отказывает владеющему телу.
    #[track_caller]
    pub(in crate::level::scene) fn try_select(&mut self, index: usize) -> bool {
        // Имя и команда снимаются копией: ниже пишется собственный список пожаловавшихся, живущий в той же сцене, что и тело.
        let Some((sys_name, team)) = self
            .try_body(index)
            .map(|placement| (placement.sys_name.clone(), placement.team.clone()))
        else {
            return false;
        };
        // Труп — не солдат. Пока этого гейта не было, тело с нулевым HP оставалось выбираемым, получало пополнение очков каждый ход и стреляло (живой прогон: МЁРТВЫЙ игрок убил врага на ходу после собственной смерти).
        if self.is_gone(index) {
            if self.debug.refused_selection_diagnostics.insert(index) {
                eprintln!(
                    "kdrport level {}: cannot select body #{index} sys_name={sys_name:?}: it is dead",
                    self.level.name
                );
            }
            return false;
        }
        // Сторона — из СЛОВА записи, не из строки расстановки: носитель принимает сторону пассажира при посадке именно СЛОВОМ (`sub_515A30`/`sub_518F80` правят слово и больше ничего, [`Self::board_carrier`]), и выделение обязано её видеть: машина со строкой `enemy`, в которую сел боец отряда, выделяется кликом как своя. Строка `team` остаётся вторым хозяином для читателей, не переведённых на маску.
        let word_team = self
            .world
            .entities
            .entry(index)
            .map_or(0u8, |entry| entry.word().team());
        if !squad::can_select_byte(word_team, self.debug.possess_any) {
            if self.debug.refused_selection_diagnostics.insert(index) {
                eprintln!(
                    "kdrport level {}: cannot select body #{index} sys_name={sys_name:?} (team \
                     {team:?}); pass -possess-any or press Ctrl+P to enable the debug \
                     possession mode",
                    self.level.name
                );
            }
            return false;
        }
        self.select(index);
        true
    }

    /// Единственный сеттер выделения — эквивалент `sub_56B0E0`, который разведка устанавливает как НЕЗАВИСИМЫЙ ОТ КОМАНДЫ (делает одно и то же для любого тела). Гейт по команде — [`Self::try_select`] ([`crate::logic::squad::can_select`]), по выводу брифа «овладение — это снятие двух проверок на местах вызова, а не новая механика в сеттере»: этот метод `possess_any` не проверяет вовсе и приватен (его зовут [`Self::try_select`] и [`Self::cycle_squad_selection`]/[`Self::select_squad_slot`], называющие уже-командные `player` тела).
    /// Печатает диагностическую строку, которую просил закрывающий чеклист расследования наложения персонажей (`sys_name`, `record`, индекс гекса, позиция в мире, дистанция до ближайшего ДРУГОГО тела) — в stderr, а не оверлеем: у сцены нет текстового композитинга для прямого-`wgpu` [`GpuScene`] (в отличие от Canvas-основы [`DiagnosticScene`] с совсем другим CPU-растровым путём), и строить его ради одной диагностики сочли вне объёма. Под [`DebugFlags::selection_diagnostics`] (по умолчанию `true`), а не безусловно: цикл `Tab`/`Shift+N` по отряду или капчура с выбором многих тел в цикле иначе спамили бы строкой при обычной игре.
    /// К той же строке добавляется снимок [`PopulationPlacement::movement`](crate::logic::placement::PopulationPlacement::movement) этого тела (`mp_per_hex`/`turn_start_mp`/вес/перегруз). Цена маршрута к цели под курсором НЕ включена: выбор лишь двигает [`Self::overlay_anchor_hex`] на этот вызов, а [`GridOverlay::anchored`] обновит только СЛЕДУЮЩИЙ [`Self::grid_overlay_layers`] (обычно следующий `render`), и [`Self::cursor_route_cost`] изнутри `select` почти всегда читал бы ПРОТУХШЕЕ поле прежнего якоря; метод остаётся публичным для вызывающего, который знает, что `grid_overlay_layers` в этом кадре отработал. Также добавляется, КОГО тело видит сейчас ([`Self::visible_bodies`], `crate::logic::vision`) — на ту же единственную диагностическую строку, не на новый HUD.
    #[track_caller]
    pub(in crate::level::scene) fn select(&mut self, index: usize) {
        // Кто выделил: место вызова в строке диагностики (выделения без щелчка по миру в логе иначе неотличимы).
        let caller = std::panic::Location::caller();
        // YOLO «группа отряда»: одиночный выбор снимает группу.
        self.world.group.clear();
        let previous = self.world.selected.replace(index);
        if previous != Some(index) {
            self.rebind_slot_screens();
        }
        if !self.debug.selection_diagnostics {
            return;
        }
        let Some(placement) = self.try_body(index) else {
            return;
        };
        let neighbor = self
            .nearest_neighbor_distance(index)
            .map_or_else(|| "n/a".to_owned(), |distance| format!("{distance:.3}"));
        let movement = placement.movement.as_ref().map_or_else(
            || "n/a".to_owned(),
            |movement| {
                format!(
                    // `mp` — ЖИВОЙ баланс (`PopulationPlacement::current_mp`), печатается ПЕРВЫМ рядом с числом свежего хода, из которого тратится: чтение одного `turn_start_mp` показало бы уже ходившее тело как держащее полный ход. Добавлены живая походка и может ли тело бегать вообще — два поля, которые пишет `KeyB`: тестировщик отличит «клавиша ничего не сделала» от «вето отказало», не читая строку обработчика клавиши; живая стойка и может ли присесть — то же для `KeyC`.
                    "mp={} of turn_start_mp={} mp_per_hex={} weight={:.1}/{:.1} overloaded={} \
                     gait={:?} can_run={} stance={:?} can_crouch={}",
                    placement
                        .current_mp
                        .map_or_else(|| "n/a".to_owned(), |mp| mp.to_string()),
                    movement.turn_start_mp,
                    movement.mp_per_hex,
                    movement.carried_weight,
                    movement.max_weight,
                    movement.overloaded,
                    placement.gait,
                    placement.can_run,
                    placement.stance,
                    placement.can_crouch()
                )
            },
        );
        let sees = self.visible_bodies(index).map_or_else(
            || "n/a".to_owned(),
            |bodies| {
                if bodies.is_empty() {
                    "none".to_owned()
                } else {
                    bodies
                        .iter()
                        .filter_map(|&other| self.try_body(other))
                        .map(|other| format!("{:?}", other.sys_name))
                        .collect::<Vec<_>>()
                        .join(",")
                }
            },
        );
        eprintln!(
            "kdrport level {}: selected body #{index} sys_name={:?} record={} team={:?} hex={} \
             pos=({:.3}, {:.3}, {:.3}) nearest_neighbor={neighbor} movement=[{movement}] sees=[{sees}] \
             by={}:{}",
            self.level.name,
            placement.sys_name,
            placement.record,
            placement.team,
            placement.hex,
            placement.position[0],
            placement.position[1],
            placement.position[2],
            caller.file().rsplit('/').next().unwrap_or_default(),
            caller.line(),
        );
    }

    /// Сменился выбранный при открытом инвентаре или торговле: экран показывает другое тело, и раскладка его карманов строится заново, как при открытии (`SlotStrategy::Fill`, [`Self::open_screen`]). Память ячеек — места предметов ПРЕЖНЕГО тела: с ней предметы нового тела ложились бы в чужие клетки, а не вместившиеся пропадали из виду до первого свободного места.
    fn rebind_slot_screens(&mut self) {
        match self.ui.screens.current() {
            crate::logic::screens::GameScreenState::Inventory => {
                self.inventory.cells.clear();
                self.spill_unfitting_to_ground(false);
            }
            crate::logic::screens::GameScreenState::Trade => {
                self.trade.cells.clear();
                self.spill_unfitting_to_ground(true);
            }
            _ => {}
        }
    }

    pub(in crate::level::scene) fn selection_ring_sprites(
        &self,
    ) -> Vec<(String, Vec<crate::level::particles::ParticleSprite>)> {
        // YOLO «группа отряда»: кольцо под каждым членом группы.
        let owners: Vec<usize> = if self.world.group.is_empty() {
            self.world.selected.into_iter().collect()
        } else {
            self.world.group.clone()
        };
        owners
            .into_iter()
            .flat_map(|owner| self.ring_sprites_of(owner))
            .collect()
    }

    /// Кольцо выделения одного тела (тело прежнего `selection_ring_sprites`).
    fn ring_sprites_of(
        &self,
        selected: usize,
    ) -> Vec<(String, Vec<crate::level::particles::ParticleSprite>)> {
        // Кольцо сидящего рисуется НЕ на его собственной клетке. У оригинала кольцо — реакция ГРАФА на выделение (`byte [ctx+0x30]` → граф vft[1] case 11 → слот 9 графа: GraphHuman `sub_548020` / GraphVehicle `sub_548410` → `sub_547D10(this,3, активен? 1:2)` → слот 24 `sub_449A90` SetEffect), а у скрытой фигуры эффекты сняты циклом `sub_4444A0`: у посаженного своего кольца НЕТ, зато `Selector` (хвост `sub_572F80`) активирует и НОСИТЕЛЬ, и `sub_548410` рисует кольцо вокруг МАШИНЫ. Здесь то же: центр кольца — носитель выделенного сидящего («кружочки остаются рядом с трамваем»).
        let ring_owner = self.carrier_of(selected).unwrap_or(selected);
        // «Где тело ПРЯМО СЕЙЧАС», а не «где стоит его размещение»: идущее тело живёт на [`ActiveMovement::body`], а [`PopulationPlacement::position`] дописывается только по концу ходьбы ([`Self::advance_active_movement`]) — кольцо оставалось на клетке, с которой боец ушёл, и прыгало к нему в конце. У оригинала такого разделения нет: сущность И ЕСТЬ ходок ([`Self::entity_position`]), поэтому спрашивается [`Self::entity_world_position`], как у камеры.
        let Some(origin) = self.entity_world_position(ring_owner) else {
            return Vec::new();
        };
        // `SetEffect` (слот 24, `sub_449A90`) меряет кольцо по САМОЙ сущности — `max(0.5, 0.4·габарит)`, а не по строке таблицы (там `Radius=0.5` — человеческий минимум): кольцо табличного радиуса у `large`/`huge`-корпуса пряталось ВНУТРИ машины («кружочки вокруг машины не появляются»). Габарит порта — диаметр footprint в гексах (`2·rings+1`, гекс = 1.0): пешеход 1 → 0.5 (пол), `small`-техника 3 → 1.2, `large`/`huge` 5 → 2.0.
        let extent = self
            .try_body(ring_owner)
            .map_or(1.0, |placement| (2 * placement.footprint_rings + 1) as f32);
        let ring_radius = (0.4 * extent).max(0.5);
        self.audio
            .effect_table
            .effects(effects::SMALL_SELECTION)
            .iter()
            .filter_map(|def| {
                let mut system = crate::level::particles::ParticleSystem::from_def(
                    def,
                    origin,
                    [0.0; 3],
                    // Плотность нарочно `1.0`: кольцо — маркер интерфейса, ползунок качества эффектов не должен его разрежать (см. ветку `from_def`).
                    1.0,
                    0,
                    self.world.clock_seconds,
                )?;
                if let crate::level::particles::ParticleSystem::Selection(ring) = &mut system {
                    ring.set_radius(ring_radius);
                }
                Some((
                    def.material.clone(),
                    system.sprites(self.world.clock_seconds),
                ))
            })
            .filter(|(_, sprites)| !sprites.is_empty())
            .collect()
    }

    /// Снимает [`World::selected`], если что-то выбрано; единственный вызывающий — `Escape` в `Self::on_event`. НЕ зовётся кликом по самому выбранному: ветка [`CursorManager::Null`] в [`Self::handle_tactical_click`] пуста нарочно, не `self.deselect()` — бриф описывает только «target == selected → idx 0 (Null)», no-op менеджер курсора, без поведения «клик снимает выделение» где-либо в цепочке оригинала.
    #[track_caller]
    pub(in crate::level::scene) fn deselect(&mut self) {
        // YOLO «группа отряда»: снятие выбора снимает и группу.
        self.world.group.clear();
        if self.world.selected.take().is_some() {
            let caller = std::panic::Location::caller();
            eprintln!(
                "kdrport level {}: selection cleared by={}:{}",
                self.level.name,
                caller.file().rsplit('/').next().unwrap_or_default(),
                caller.line()
            );
        }
    }

    /// Выделение РУКОЙ ИГРОКА: `try_select` и тот же код `0x29`, что шлёт `sub_56B0E0` при `notify == 1` (`{ДИЗ 0x56B20B}`) — тело отвечает репликой `selection`. Программные выделения (вход на уровень, посадка, торговля) зовут [`Self::select`]/[`Self::try_select`] молча, как `notify == 0` оригинала.
    #[track_caller]
    pub(in crate::level::scene) fn try_select_by_player(&mut self, index: usize) -> bool {
        let selected = self.try_select(index);
        if selected {
            self.announce_selection(index);
        }
        selected
    }

    /// Код `0x29` выбранному телу ([`EntityEvent::SELECTED`]).
    pub(in crate::level::scene) fn announce_selection(&mut self, index: usize) {
        self.dispatch_entity_event(index, EntityEvent::SELECTED, EventArg::None);
    }

    /// `Shift+1..8`: выбирает слот отряда `slot` (с 1) — что такое «слот», в доке [`Self::squad_member_index`]. Повторное нажатие того же слота подряд центрирует камеру на нём вместо повторного выбора, как у оригинала: «цифры 1..8 — i-й слот отряда, причём повторное нажатие по уже выделенному центрирует камеру».
    pub(in crate::level::scene) fn select_squad_slot(&mut self, slot: usize) {
        let Some(index) = self.squad_member_index(slot) else {
            eprintln!(
                "kdrport level {}: squad slot {slot} is empty",
                self.level.name
            );
            return;
        };
        if self.world.selected == Some(index) {
            if let Some(placement) = self.try_body(index) {
                self.center_camera_on_body(placement.position);
            }
        } else {
            self.select(index);
            // `sub_56A420`: цифра зовёт `sub_56B0E0(тело, 1)`.
            self.announce_selection(index);
        }
    }

    /// Выбранный — человек: ≙ `sel && sel->vtable[5]()` оригинала, слот 5 = `AsHuman()` (`NULL` у `VehicleEntity`, `{ДИЗ}` `sub_4ED350`).
    pub(in crate::level::scene) fn selected_person(&self) -> Option<usize> {
        self.world.selected.filter(|&index| {
            self.try_body(index)
                .is_some_and(|placement| !placement.is_vehicle)
        })
    }

    /// `Tab`: выбирает СЛЕДУЮЩИЙ из шести слотов отряда после [`World::selected`] по кругу («Tab — следующий по шести слотам»). Когда ничего не выбрано или текущий выбор не член отряда (овладенное не-`player` тело в режиме `possess_any`), берёт первый слот сразу: `Tab` всегда садится НА члена отряда, а не отказывает из-за того, что ТЕКУЩИЙ выбор им не является. `forward`: у кнопок `prev_hero`/`next_hero` листа персонажа два направления (`58A330`), у `N` — одно, поэтому направление — параметр.
    pub(in crate::level::scene) fn cycle_squad_selection(&mut self, forward: bool) {
        // `GameFormHeroScroller` (`sub_56DD20`/`sub_56E280`) листает список панели отряда (`GameScreen+0x9C`), а в него техника не попадает: `sub_570C70` спрашивает `AsHuman()` (слот 5, у `VehicleEntity` — `NULL`). Взломанный дрон в переборе не встречается ([`Self::squad_panel_order`]).
        let members = self.squad_panel_order();
        let Some(&first) = members.first() else {
            return;
        };
        let len = members.len();
        let next = self
            .world
            .selected
            .and_then(|current| members.iter().position(|&member| member == current))
            .map_or(first, |position| {
                members[if forward {
                    (position + 1) % len
                } else {
                    (position + len - 1) % len
                }]
            });
        self.select(next);
    }
}
