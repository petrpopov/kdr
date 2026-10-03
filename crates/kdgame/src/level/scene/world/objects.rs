//! Мир: использование объектов, трупы, ящики.

use crate::level::scene::*;

impl GameScene {
    /// The player uses the object under the cursor — the `U` key, and the SECOND runtime door
    /// trigger, the one recon spent four passes finding.
    ///
    /// This is the tail of the original's own click chain, which is disassembled in full in
    /// [`crate::logic::doors`]'s module doc: `ObjectUseManager` slot 2 (`sub_567E20`) takes the
    /// default branch for a plain usable object, `sub_5AE860` starts a `UseActivity` with bit 1,
    /// and that activity's `Update` (`sub_5BB470`, `0x5BB4CA`) calls `sub_5242D0`, "use the object
    /// named X", which resolves the name to an entity (`sub_433890` → `sub_42D340`) and calls
    /// `Entity::Toggle` (`sub_4370F0`) on it. This method is `sub_5242D0` downwards; everything
    /// above it is this port's own input, because the port has no interface (that is M8).
    ///
    /// ⚠️ **The key is this port's own**, on exactly the standing `KeyB` (gait), `KeyC` (stance),
    /// `KeyM` (fire mode), `KeyH` (medikit), `KeyL` (reload), `KeyX` (shot) and `KeyV` (grenade) --
    /// the M8 keyboard block later replaced most of these with the original's own bindings
    /// already have, and is recorded in `oracle/KNOWN_DIVERGENCES.md`. The original uses a LEFT
    /// CLICK routed through `ObjectUseManager`, which this port cannot reproduce yet: its click
    /// already belongs to [`Self::handle_tactical_click`]'s manager chain, and the manager that
    /// would have to win here (`CursorManager::Use` over a non-body pick) is not one of the six
    /// `crate::logic::cursor_manager` models. `U` is unbound and is the initial of the verb.
    ///
    /// # Two divergences, both deliberate
    ///
    /// * **The object is found from the hex, not from a ray against its mesh.** The original picks
    ///   the entity and then looks its cells up by name; this port picks a hex and then asks
    ///   [`crate::logic::doors::Doors::object_on_cell`] which name is registered on it. Same
    ///   registry, opposite direction — the port has no per-object pick geometry.
    /// * ~~`sub_566F50` is skipped~~ — **no longer true.** That 1515-byte gate was read end
    ///   to end and IS the consumer of `usekey`/`usewisdom`; it runs here, as
    ///   [`crate::logic::doors::use_permission`], and a refusal returns `false` without toggling
    ///   anything. What is still missing of it is only what needs subsystems this port has not
    ///   built: prints five `str_res` lines through a HUD that does not exist before M8, and
    ///   plays sound events `0x30`/`0x31` plus the key item's own use sound. Those go to the
    ///   log instead. (The walk to the object, once on this list too, is no longer missing:
    ///   Builds it before the gate — `sub_568640` → `sub_567E20`, see the approach
    ///   block below; the refused mask `0x8083` keeps the whole walk-and-turn preamble and
    ///   drops only the toggle bit.)
    ///
    /// Returns `false` when nothing happened: no grid, the cursor is not over a hex, no
    /// passage-blocking object is registered on that hex, or that object carries no `use` property
    /// (the `+32 & 4` half of `sub_436BC0` — see
    /// [`crate::logic::doors::Doors::is_usable`]).
    pub(in crate::level::scene) fn use_object_at_cursor(&mut self) -> bool {
        // P1-17: `EntityUseManager`/`ObjectUseManager` are reached only through the skipped input
        // branch -- [`Self::player_input_locked`].
        if self.player_input_locked() {
            return false;
        }
        self.refresh_cursor_pick_if_dirty();
        // kind-4 попадание (AABB `use`-размещения) называет объект НАПРЯМУЮ —
        // тем самым «пикингом луча по мешу», которым оригинал находил объекты, не
        // упомянутые реестром. Гейт — [`Self::usable_named_object`] (те же конъюнкты
        // `sub_436BC0`); гекс похода — гекс размещения (у AABB его нет по определению
        // kind 4). Гексовая рука ниже продолжает обслуживать лучи мимо кандидатов.
        let named = self
            .cursor_pick
            .and_then(|pick| pick.named())
            .and_then(|index| self.object_name_by_index(index as usize))
            .and_then(|name| self.usable_named_object(&name));
        let Some(hex) = self
            .cursor_pick
            .and_then(|pick| pick.hex())
            .or_else(|| named.as_ref().and_then(|name| self.object_hex(name)))
        else {
            eprintln!(
                "kdr level {}: the cursor is over nothing to use",
                self.level_name
            );
            return false;
        };
        let Self {
            sealed_grid: Some(sealed),
            doors,
            level_objects,
            level_name,
            entities,
            selected,
            ..
        } = self
        else {
            return false;
        };
        // Локальная копия: дальше по входу зовутся методы всей сцены (&mut self), и заём
        // поля из разбора их не переживёт.
        let level_name = level_name.clone();
        // `sub_566F50` reads the ACTOR (`[this+120]`, the body `ObjectUseManager` was armed
        // with), not the level. No body selected, no actor -- the original's `sub_567E20` bails on
        // exactly the same test (`mov eax,[esi+0x78]; test eax,eax; je`).
        let Some(&actor_number) = selected.as_ref() else {
            eprintln!("kdr level {level_name}: nobody is selected to use anything");
            return false;
        };
        let Some(actor_hex) = Self::body_of(entities, actor_number).map(|body| body.hex) else {
            eprintln!("kdr level {level_name}: nobody is selected to use anything");
            return false;
        };
        let Some((x, y)) = sealed.coords(hex) else {
            return false;
        };
        // Луч, поймавший AABB `use`-размещения, уже назвал объект и прошёл
        // [`Self::usable_named_object`] — имя берётся оттуда. Иначе — прежняя развилка
        // Реестр проходимости гекса первым, добор по гексу размещения вторым
        // (банкомат `BMachine` на china_town в `.grid` не упомянут вовсе).
        let registered = doors.object_on_cell(x, y).is_some();
        let name = match named {
            Some(name) => name,
            None => {
                // Клетка ПЛАТФОРМЫ лифта называет лифт и для КЛИКА — той же
                // рукой, что для курсора ([`Self::usable_object_on_hex`]): AABB юза
                // статичен и остаётся внизу, Hex-пик над краем площадки иначе отказывал
                // «carries no usable object» (живой баг «лифт не спустить»).
                let mut lift_on_hex = None;
                for lift_name in self.lift_cells.names() {
                    if self
                        .lift_cells
                        .group(lift_name)
                        .is_some_and(|group| group.platform.contains(&(x, y)))
                        && self.lifts.contains_key(lift_name)
                    {
                        lift_on_hex = Some(lift_name.to_owned());
                        break;
                    }
                }
                match lift_on_hex.or_else(|| doors.object_on_cell(x, y).map(str::to_owned)) {
                    Some(name) => name,
                    None => {
                        let Some(name) = level_objects.usable_on_hex(x as i32, y as i32) else {
                            eprintln!("kdr level {level_name}: hex {hex} carries no usable object");
                            return false;
                        };
                        name
                    }
                }
            }
        };
        // `sub_436BC0`'s `+32 & 4`: the `use` string in the `.mllev` is what makes an object
        // clickable at all, and its value is the caption key (`uo_wooddoor` → «Деревянная дверь»).
        // A placement's name may repeat, so any placement carrying a `use` is enough -- the
        // original's registry is keyed by name and shares the cells between them.
        let use_label = level_objects
            .by_name(&name)
            .find_map(|object| object.use_label.as_deref())
            .map(str::to_owned);
        // `Doors::is_usable` требует ещё и регистрации в реестре проходимости — для
        // незарегистрированного контейнера (BMachine) «используемость» даёт сам `use`, который
        // [`LevelObjects::usable_on_hex`] уже проверил.
        if registered && !doors.is_usable(&name, use_label.as_deref()) {
            eprintln!(
                "kdr level {level_name}: object {name:?} has no `use` property -- \
                 it is scenery that blocks its hexes, not something to open"
            );
            return false;
        }
        if !registered && use_label.is_none() {
            return false;
        }
        // Подход перед вскрытием -- слот 1 `ObjectUseManager` (`sub_568640`):
        // волна по клеткам объекта, минимум `sub_55C9E0`, путь `sub_55C2E0`, ходьба
        // `sub_5AD870(hero, path, 0x8FBB)` -- та же маска, что у обычного приказа идти и
        // у подхода к собеседнику. Само вскрытие -- слот 2 (`sub_567E20`): гейт мудрости
        // `sub_566F50` тоже живёт там, поэтому срабатывает ПО ПРИБЫТИИ, а не в клике
        // (тем же порядком, каким `Entity::Accept` ждёт конца подхода к телу).
        let Some(goal) = self.object_use_goal(actor_hex, &name) else {
            eprintln!(
                "kdr level {level_name}: object {name:?} is unreachable from hex {actor_hex} -- \
                 the wave reached none of its cells (sub_55C9E0), gf_out_of_rng"
            );
            self.post_str_res("gf_out_of_rng");
            return true;
        };
        let route = self.sealed_grid.as_ref().and_then(|sealed| {
            let occupancy = self.occupancy_by_hex();
            let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
            field.path_to(sealed, goal)
        });
        let Some(route) = route else {
            self.post_str_res("gf_out_of_rng");
            return true;
        };
        if !route.is_empty() {
            if self.start_move_along(actor_number, &route, activity::MASK_MOVE_PLAYER) {
                eprintln!(
                    "kdr level {level_name}: body #{actor_number} walks {} hexes to {name:?} \
                     (goal hex {goal}) -- the opening happens on arrival (sub_568640 -> \
                     sub_567E20)",
                    route.len()
                );
                self.pending_object_use = Some(PendingObjectUse {
                    actor: actor_number,
                    name: name.clone(),
                    goal_hex: goal,
                });
            }
            // Клик съеден в любом случае: под курсором объект, дальше решает прибытие.
            return true;
        }
        // Боец уже стоит в намеченной клетке: ходьбы нет (`sub_568640` вернул бы ноль --
        // `sub_55CB60`/пустой путь), слот 2 `sub_567E20` срабатывает сразу.
        let (landed, storebox_opened) = self.apply_object_use(&name, actor_number, hex);
        if storebox_opened {
            self.open_storebox_window(&name);
        }
        landed
    }

    /// **Третья попытка ветки `Use` — ТРУП.** У оригинала клик по трупу —
    /// тот же use-тракт, что клик по торговцу: `sub_569380` → `sub_56BE00` наполняет
    /// `EntityUseManager` (`sub_56AE20`), слот 4 «нужен подход», слот 1 `sub_5683A0`
    /// (`MakeMoveActivity 0x8FBB` — боец ИДЁТ САМ), по прибытии слот 6 (`sub_56FD70`)
    /// зовёт `Accept`, и визитор `sub_572110` открывает окно `sub_550E90` — полку земли
    /// `UsualGround` вокруг ЦЕЛИ (`sub_587FB0` кладёт её в `ShopFormImp+16`) с
    /// `GroundBin`. Записи сущности у трупа нет (`sub_51F590`), поэтому тела и объекта
    /// первые две попытки не находят — труп разрешается здесь, по дому показа.
    ///
    /// Гейты, в порядке оригинала:
    /// * **бой** → отказ `gf_cant_trade` (у визитора тот же ключ стоит на враждебности
    ///   `sub_5767A0`; разведка владельца — «в бою лут не взять» — садится на ту же
    ///   строку порта);
    /// * клетка трупа недостижима волной → `gf_out_of_rng`, тот же отказ, что у
    ///   объектного подхода (`sub_55CB60`/`sub_5663A0`). Клетка трупа ПРОХОДИМА
    ///   (запись стёрта), поэтому у оригинала подход ведёт прямо НА неё — и порт
    ///   тоже: цель подхода = гекс трупа, а не соседняя клетка, как у занятых объектов
    ///   ([`Self::object_use_goal`]).
    ///
    /// Клик съеден всегда, когда под курсором труп: дальше решает прибытие
    /// ([`Self::pending_corpse_use`]) или открытие на месте (пустой маршрут).
    pub(in crate::level::scene) fn use_corpse_at_cursor(&mut self) -> bool {
        // P1-17: тот же гейт, что у остальных веток клика.
        if self.player_input_locked() {
            return false;
        }
        self.refresh_cursor_pick_if_dirty();
        let Some(id) = self.cursor_pick.and_then(|pick| pick.body()) else {
            return false;
        };
        let Ok(number) = usize::try_from(id) else {
            return false;
        };
        // Живое тело с этим номером уже разобрано первой попыткой; труп — номер БЕЗ
        // записи, но С домом показа. Не-осиротевшие трупы (техника) живы в реестре и
        // сюда не доходят.
        if self.try_body(number).is_some() {
            return false;
        }
        let Some(corpse) = self.corpses.of_number(number).last() else {
            return false;
        };
        if !corpse.display().orphaned {
            return false;
        }
        let center = corpse.display().position;
        // Глазная доводка 10.09 (владелец): «в бою торговля запрещена — НЕТ ТАКОГО, половина
        // игры в бою проходит, всё разрешено». Прежний гейт боя здесь печатал `gf_cant_trade`
        // МГНЕННО, без подхода — «труп разговаривает на расстоянии». Гейт снят: клик по трупу
        // в бою строит подход и открывает полку, как вне боя. Строка `gf_cant_trade` остаётся
        // только на своём месте у визитора ЖИВОГО торговца (гейт 6, `sub_5767A0`).
        let Some(actor) = self.selected else {
            eprintln!(
                "kdr level {}: nobody is selected to use the corpse #{number}",
                self.level_name
            );
            return false;
        };
        let Some(actor_hex) = self.try_body(actor).map(|body| body.hex) else {
            return false;
        };
        let Some(goal) = self.corpse_hex(center) else {
            eprintln!(
                "kdr level {}: corpse #{number} lies off the grid at {center:?} -- nowhere \
                 to approach",
                self.level_name
            );
            return true;
        };
        let route = self.sealed_grid.as_ref().and_then(|sealed| {
            let occupancy = self.occupancy_by_hex();
            let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
            field.path_to(sealed, goal)
        });
        let Some(route) = route else {
            eprintln!(
                "kdr level {}: corpse #{number} at hex {goal} is unreachable from hex \
                 {actor_hex} -- sub_55CB60 refuses, gf_out_of_rng",
                self.level_name
            );
            self.post_str_res("gf_out_of_rng");
            return true;
        };
        if route.is_empty() {
            // Боец уже на клетке трупа: слот 6 срабатывает сразу, полка открывается
            // самим кликом.
            self.open_corpse_shelf(center);
            return true;
        }
        if self.start_move_along(actor, &route, activity::MASK_MOVE_PLAYER) {
            eprintln!(
                "kdr level {}: body #{actor} walks {} hexes to corpse #{number} (hex {goal}) \
                 -- the ground shelf opens on arrival (sub_5683A0 -> sub_572110)",
                self.level_name,
                route.len()
            );
            self.pending_corpse_use = Some(PendingCorpseUse {
                actor,
                goal_hex: goal,
                center,
            });
        }
        // Клик съеден в любом случае: под курсором труп, дальше решает прибытие.
        true
    }

    /// Клетка трупа — тот же перевод позиции узла показа в гекс, каким
    /// оригинал считает гекс выпадения лута (`sub_546900` -> `sub_40E9F0`); порт-эквивалент
    /// пары — [`crate::logic::hex::world_to_hex_coords`] + [`Grid::index`].
    #[must_use]
    pub(in crate::level::scene) fn corpse_hex(&self, center: [f32; 3]) -> Option<usize> {
        let (gx, gy) = crate::logic::hex::world_to_hex_coords(center[0], center[1]);
        let grid = self.grid.as_ref()?;
        grid.index(usize::try_from(gx).ok()?, usize::try_from(gy).ok()?)
    }

    /// Открыть полку трупа — порт-образ `sub_572110` → `sub_550E90`: тот же
    /// открыватель листа персонажа, что у KDR-86 ([`Self::open_storebox_window`]), но
    /// нижняя полка — [`Self::corpse_shelf`] (центр = труп), а не [`Self::storebox`].
    /// Как и у прецедента если экран инвентаря не загружен, `open_screen`
    /// выйдет раньше, а полка всё равно ставится (реальным уровням недоступно).
    pub(in crate::level::scene) fn open_corpse_shelf(&mut self, center: [f32; 3]) {
        self.open_screen(crate::logic::screens::GameScreenState::Inventory);
        // Обе полки кормят ОДНУ нижнюю строку `S_GROUND`: у оригинала активна та,
        // чья форма открыта последней (`StoreBoxGround2`/`UsualGround` передаются
        // открывателю аргументом), так что одновременно показываться они не могут.
        self.storebox_open = false;
        self.corpse_shelf = Some(CorpseShelf { center });
        let items = self
            .corpse_shelf
            .as_ref()
            .map(|shelf| {
                self.world_drops
                    .iter()
                    .filter(|(_, ground)| {
                        Self::within_ground_shelf_radius(shelf.center, ground.position)
                    })
                    .count()
            })
            .unwrap_or(0);
        self.note_trace(
            "corpse_shelf_open",
            None,
            None,
            format!("center={center:?} items={items}"),
        );
    }

    /// Кандидаты-клетки подхода к объекту и минимум волны по ним ≙ `sub_568640`'s вход:
    /// вектор клеток собирает `sub_430560` (через `sub_522050`), минимум дистанции --
    /// `sub_55C9E0` («первый строго меньший», скан в порядке вектора); ни одной
    /// достигнутой клетки -- идти некуда (`sub_55CB60`), `gf_out_of_rng`.
    ///
    /// Кандидаты -- СОСЕДНИЕ клетки ([ДИЗ 0x430560], ветка `sub_429C70(+44)` для
    /// зарегистрированных: 6 направлений `dword_703FB0/703FB4` каждой клетки реестра).
    /// Для НЕЗАРЕГИСТРИРОВАННОГО объекта (`BMachine`) -- те же соседи клетки его
    /// размещения: ⚠️ точный источник клеток вещи в этой ветке оригинала не прочитан
    /// (вторая карта `+68` / список клеток записи `DynObjectOldData`), а замер по
    /// шипнутой карте решает за него: гекс банкомата (2744) заперт СО ВСЕХ шести
    /// рёбер -- «киоск», волна из него не выходит, и подход «на собственную клетку»
    /// невозможен ни у оригинала, ни у порта. Подход к ближайшей достижимой СОСЕДНЕЙ
    /// клетке -- единое правило для обоих случаев.
    #[must_use]
    pub(in crate::level::scene) fn object_use_goal(
        &self,
        actor_hex: usize,
        name: &str,
    ) -> Option<usize> {
        let sealed = self.sealed_grid.as_ref()?;
        let mut candidates: Vec<usize> = Vec::new();
        // 2026-09-23, «управление лифтами»: клетки платформы лифта ПРОХОДИМЫ, поэтому
        // подход юза ведёт НА НИХ — как на клетку трупа ([`Self::use_corpse_at_cursor`]),
        // а не на соседнюю, как у запечатанной двери. Иначе боец, юзнувший лифт, стоял бы
        // РЯДОМ с платформой и уезжала она без него — наверх не попасть. Боец, уже
        // стоящий на платформе, получает пустой маршрут и юзает на месте.
        if let Some(group) = self.lift_cells.group(&name.to_ascii_lowercase()) {
            for &(x, y) in &group.platform {
                if let Some(candidate) = sealed.index(x, y) {
                    candidates.push(candidate);
                }
            }
        } else {
            let registered_cells = self.doors.cells().cells(name);
            let mut cells: Vec<(usize, usize)> = registered_cells.to_vec();
            if cells.is_empty() {
                // Клетка размещения -- та же, на которую шов [`Self::object_hex`] ставит
                // курсор.
                let hex = self.object_hex(name)?;
                cells = sealed.coords(hex).into_iter().collect();
            }
            for &(x, y) in &cells {
                for direction in 0..6 {
                    if let Some((nx, ny)) = hex::neighbour(x, y, direction) {
                        if let Some(candidate) = sealed.index(nx, ny) {
                            candidates.push(candidate);
                        }
                    }
                }
            }
        }
        let occupancy = self.occupancy_by_hex();
        let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
        candidates
            .into_iter()
            .filter_map(|candidate| field.distance(candidate).map(|dist| (dist, candidate)))
            .min_by_key(|(dist, _)| *dist)
            .map(|(_, candidate)| candidate)
    }

    /// Подход кончился -- `sub_56AE20` в состоянии «действие» зовёт слот 2
    /// (`sub_567E20`). Дошёл до намеченной клетки -- гейты и вскрытие заново; не дошёл
    /// (подход прервали) -- действие отменяется, тем же правилом, каким живёт
    /// [`Self::finish_use_approach`]. Ответ -- открылось ли окно-хранилище.
    pub(in crate::level::scene) fn finish_object_use(
        &mut self,
        pending: PendingObjectUse,
    ) -> (bool, bool) {
        let Some(reached) = self.try_body(pending.actor).map(|body| body.hex) else {
            return (false, false);
        };
        if reached != pending.goal_hex {
            eprintln!(
                "kdr level {}: body #{} stopped at hex {reached} short of hex {} -- the \
                 container stays shut (slot 2 sub_567E20 never ran)",
                self.level_name, pending.actor, pending.goal_hex
            );
            return (false, false);
        }
        // Выделение могло уехать за время ходьбы, а слот 2 читает именно его
        // (`this+120` менеджера) -- то же перенавешивание, что у [`Self::finish_hack_approach`].
        if self.selected != Some(pending.actor) {
            return (false, false);
        }
        let object_hex = self.object_hex(&pending.name).unwrap_or(pending.goal_hex);
        self.apply_object_use(&pending.name, pending.actor, object_hex)
    }

    pub(in crate::level::scene) fn apply_object_use(
        &mut self,
        name: &str,
        actor_number: usize,
        hex: usize,
    ) -> (bool, bool) {
        // Лифт — свой тракт, до дверного разбора полей (у него нет ключей,
        // мудрости и прилавка, а рёбра переписывает правило высот).
        if self.lifts.contains_key(&name.to_ascii_lowercase()) {
            return self.use_lift(name, actor_number);
        }
        let Self {
            sealed_grid: Some(sealed),
            doors,
            level_objects,
            sound,
            grid_overlay_dirty,
            level_name,
            entities,
            strings,
            item_sets,
            item_tables,
            level_thresholds,
            ..
        } = self
        else {
            return (false, false);
        };
        // «зарегистрирован» по имени, а не по гексу курсора: на прибытии
        // курсора нет. Реестр ключован именем, так что «есть клетки в реестре» ≙
        // «гекс клика отвечал `object_on_cell`».
        let use_label = level_objects
            .by_name(name)
            .find_map(|object| object.use_label.as_deref())
            .map(str::to_owned);
        let Some(actor) = Self::body_of(entities, actor_number) else {
            return (false, false);
        };
        let actor_wisdom = actor.wisdom;
        let grid = sealed.door_edges_mut();
        let Some((x, y)) = grid.coords(hex) else {
            return (false, false);
        };
        // The gate that four recon passes could not place -- `sub_566F50`, the only thing
        // between the click and `Entity::Toggle`. Its inputs are the `.mllev` record's `usekey`
        // (`+36` of `sub_4315D0`'s view) and `usewisdom` (`+60`), and the actor's keys and wisdom.
        //
        // Same "any placement of this name" rule the `use` caption above uses, and for the same
        // reason: the original's record registry is keyed by name.
        let use_key = level_objects
            .by_name(name)
            .find_map(|object| object.use_key.as_deref())
            .map(str::to_owned);
        // `-1` is `sub_5232B0`'s "no record for this name at all", the `js` arm of the gate.
        // FIRST, not max: `sub_4315D0` -> `sub_42D340` is a `lower_bound` on a name-keyed
        // container, so the original reads the first record filed under the name. On shipped data
        // the duplicates agree (`cybercenter`'s `door_1` twice, both `150`), so this is a
        // tie-break rule rather than a behaviour change -- but it is the original's tie-break.
        let use_wisdom = level_objects
            .by_name(name)
            .map(|object| object.use_wisdom)
            .next()
            .unwrap_or(-1);
        let verdict = doors::use_permission(
            doors.was_used(name),
            use_key.as_deref(),
            use_wisdom,
            actor
                .inventory
                .iter_items()
                .filter_map(|(slot, item)| match item {
                    carried::Carried::Key(key) => Some((slot, key.as_str())),
                    _ => None,
                }),
            actor_wisdom,
        );
        // The gate's own `str_res` lines, now on the SCREEN. `sub_566F50` posts them
        // through `sub_56E350` with the actor's name as the first `%s`; the port posts the same
        // keys with the same argument. Collected here and posted after the borrow of `self` ends.
        let actor_name = actor.sys_name.clone();
        let mut posted: Vec<String> = Vec::new();
        let mut say = |key: &str| {
            posted.push(str_res::format1(strings.get(key), &actor_name));
        };
        if !verdict.opens() {
            match verdict {
                doors::UseVerdict::NeedKey => say("gf_need_key"),
                doors::UseVerdict::NoWisdom => say("gf_no_wisdom"),
                _ => {}
            }
            say("open_fail");
            eprintln!(
                "kdr level {level_name}: {name:?} stays shut (usekey={:?} usewisdom={} \
                 wisdom={actor_wisdom}, sub_566F50)",
                use_key.as_deref().unwrap_or(""),
                use_wisdom,
            );
            for line in posted {
                self.post_message(line);
            }
            return (false, false);
        }
        // `0x567213 call 0x51F650` unlinks the key from the body and `0x567226 call [eax]` runs its
        // deleting destructor: **the key is spent**, lockpick included (25 of the corpus's 46 locks
        // want `picklock`). Nothing puts it back.
        if let doors::UseVerdict::KeyUsed { slot } = verdict {
            if let Some(actor) = Self::body_of_mut(entities, actor_number) {
                actor.inventory.take(slot);
            }
            // `gf_key_used` is `%s: использовали: %s` -- the actor, then the key. The original
            // pushes the item's DISPLAY name (`prototype+40`); a key has no item-table record in
            // this port (`ItemInstance::Key`'s own doc: "the name is everything there is"), so its
            // own name is what there is to show.
            posted.push(str_res::format2(
                strings.get("gf_key_used"),
                &actor_name,
                use_key.as_deref().unwrap_or(""),
            ));
            posted.push(str_res::format1(strings.get("open_success"), &actor_name));
        } else if matches!(verdict, doors::UseVerdict::Hacked) {
            // `0x56725E test esi,esi; je` -- a threshold of 0 opens SILENTLY, only a real one
            // announces itself.
            posted.push(str_res::format1(strings.get("open_success"), &actor_name));
        }
        // (б) + хвост успеха для КОНТЕЙНЕРА ≙ `sub_5729A0` (слот 1 второй
        // vtable `ObjectUseManager`, 0x693B18): событие 7 визитором отдаёт объект
        // `BoxVisitor`, и окно-хранилище строится над `storage items(<набор>)`
        // (`sub_537C60` + GetItemSetStr `sub_570160`, полка `StoreBoxGround2` -- та же
        // оконная семья, что у торговли: `sub_550850` с той же парой
        // `SingleHumanScroller`/`GroundBin`), в хвосте даёт актёру `sub_526650` опыт
        // записи (+64, его же пишет парсер `storage experience(N)`, [ДИЗ 0x42AE34]).
        //
        // Пол содержимое НЕ получает: это и есть закрытое расхождение KDR-76 («всё сразу
        // на пол»). Остаток живёт в [`Self::storebox`]; повторное вскрытие показывает
        // окно с остатком (блок чтения хранилища у `sub_5729A0` стоит за множеством
        // «уже использованных», хвост окна -- вне его), опыт не дублируется
        // (`sub_5C5130` -- [`LevelObjects::take_container`] отдаёт payload один раз).
        let mut new_storebox: Option<StoreBoxState> = None;
        let mut storebox_opened = false;
        let payload = level_objects.take_container(name);
        if let Some((set_name, container_experience)) = payload {
            match item_sets.get(&set_name) {
                Some(set) => {
                    let resolved = inventory::instantiate(&set.script, item_tables);
                    for unresolved in &resolved.unresolved {
                        eprintln!(
                            "kdr level {level_name}: container {name:?} set {set_name:?} has an \
                             unresolved item: {unresolved:?}"
                        );
                    }
                    let count = resolved.items.len();
                    new_storebox = Some(StoreBoxState {
                        name: name.to_owned(),
                        items: resolved
                            .items
                            .iter()
                            .map(carried::Carried::from_instance)
                            .collect(),
                    });
                    storebox_opened = true;
                    eprintln!(
                        "kdr level {level_name}: container {name:?} ({}) opened by {actor_name:?} \
                         -- window with {count} item(s) of set {set_name:?} (sub_5729A0: \
                         StoreBoxGround2)",
                        use_label.as_deref().unwrap_or(""),
                    );
                }
                None => {
                    eprintln!(
                        "kdr level {level_name}: container {name:?} names set {set_name:?}, which \
                         item_sets.txt does not carry -- nothing to show"
                    );
                }
            }
            // Опыт открытия -- тот же узел `sub_526650`/`Experience::give`, что у взлома робота.
            if container_experience != 0 {
                if let Some(placement) = Self::body_of_mut(entities, actor_number) {
                    let thresholds = level_thresholds.clone();
                    let rise = placement.levelup_rise;
                    if let Some(experience) = placement.experience.as_mut() {
                        // W1 ≙ [0x5141EA]: уровень поднялся — cue 25. (Свободная функция:
                        // деструктура выше держит перечисленные поля `self`.)
                        let raised = experience.give(&thresholds, container_experience, rise);
                        if raised.is_some() {
                            crate::logic::logic_sounds::play(
                                sound,
                                &self.logic_sounds,
                                crate::logic::logic_sounds::CUE_LEVELUP,
                            );
                        }
                    }
                }
            }
        } else if doors.was_used(name)
            && self
                .storebox
                .as_ref()
                .is_some_and(|state| state.name == name)
        {
            storebox_opened = true;
            eprintln!(
                "kdr level {level_name}: container {name:?} reopened -- the window shows what is \
                 left of its shelf (sub_5729A0 skips the used-set storage, the window tail runs)"
            );
        }
        // Трак `database=` — терминал раскладывает записи `info(...)` своего
        // набора в РЕЕСТР ЗНАНИЙ и даёт актёру опыт, ОДИН РАЗ (`take_database` потребляет
        // спеку, `mark_used` ниже держит «уже использован»). ≙ оригинал: читатель спеки
        // `sub_42A790` (та же пара, что у `storage` — `sub_42ADC0`), потребление —
        // акцепторы `ThingsGiver`/`HandbookAcceptor` ([`crate::logic::handbook`]):
        // `info(...)` выбирает архив и маску таблицей `0x53D664`, дубль гасит сам архив,
        // счётчик изменений (`sub_57CBF0`, [`Self::handbook_stamp`]) двигается только на
        // настоящем добавлении. Опыт — тот же узел `sub_526650`, что у контейнера выше.
        // До этой волны `DatabaseSpec` парсился и никем не потреблялся: терминалы
        // (EmergencyBox_01/02 freezone, redhot-консоль Stream) открывались «впустую».
        let database_payload = level_objects.take_database(name);
        if let Some((set_name, database_experience)) = database_payload {
            match item_sets.get(&set_name) {
                Some(set) => {
                    let resolved = inventory::instantiate(&set.script, item_tables);
                    let mut filed = 0usize;
                    for instance in &resolved.items {
                        if let inventory::ItemInstance::Info { category, key } = instance {
                            let (side, mask) = crate::logic::handbook::info_slot(*category);
                            if self.handbook.add_info(side, key, mask) {
                                self.handbook_stamp += 1;
                                filed += 1;
                            }
                        }
                    }
                    eprintln!(
                        "kdr level {level_name}: database {name:?} ({}) opened by {actor_name:?} \
                         -- set {set_name:?}: {filed} new of {} handbook record(s)",
                        use_label.as_deref().unwrap_or(""),
                        resolved.items.len(),
                    );
                    for unresolved in &resolved.unresolved {
                        eprintln!(
                            "kdr level {level_name}: database {name:?} set {set_name:?} has an \
                             unresolved item: {unresolved:?}"
                        );
                    }
                }
                None => {
                    eprintln!(
                        "kdr level {level_name}: database {name:?} names set {set_name:?}, which \
                         item_sets.txt does not carry -- no records filed"
                    );
                }
            }
            if database_experience != 0 {
                if let Some(placement) = Self::body_of_mut(entities, actor_number) {
                    let thresholds = level_thresholds.clone();
                    let rise = placement.levelup_rise;
                    if let Some(experience) = placement.experience.as_mut() {
                        // W1 ≙ [0x5141EA]: тот же узел, что у контейнера выше.
                        let raised = experience.give(&thresholds, database_experience, rise);
                        if raised.is_some() {
                            crate::logic::logic_sounds::play(
                                sound,
                                &self.logic_sounds,
                                crate::logic::logic_sounds::CUE_LEVELUP,
                            );
                        }
                    }
                }
            }
        }
        doors.mark_used(name);
        // Употребление пишется в память дверей — ≙ `sub_57A960`, whose ONLY
        // caller is the click path `sub_56FE80` (tree 1 of `levels.dat`'s
        // `level_objects_data`), so a used object stays "already used" after a revisit.
        crate::logic::door_memory::record_used(name);
        let was_open = doors.get(name).is_some_and(|door| door.open);
        // У объекта БЕЗ регистрации в реестре проходимости (BMachine в
        // china_town.grid отсутствует) флипать нечего -- это не отказ: вскрытие уже случилось
        // (у оригинала его Completion и не содержит бита флипа, маска `0xC0803` против
        // `0x28083` у двери, [ПСК]).
        // Часы идут в toggle третьим аргументом — дедлайн движения
        // (`UseActivity` оригинала держит именно его, [ДИЗ 0x5BB4CF]).
        let now = self.clock_seconds;
        let Some(open) = doors.toggle(name, grid, now) else {
            eprintln!(
                "kdr level {level_name}: {name:?} has no passage cells -- nothing to flip, the \
                 opening itself already happened (KDR-76)"
            );
            for line in posted {
                self.post_message(line);
            }
            if let Some(state) = new_storebox {
                self.storebox = Some(state);
            }
            return (true, storebox_opened);
        };
        let move_seconds = doors
            .get(&name.to_ascii_lowercase())
            .map_or(0.0, |door| door.clip_seconds)
            + doors::MOVE_TAIL_SECONDS;
        // Баг владельца #4: открытость между заходами НЕ запоминается.
        // Байт фазы писала бы файловая часть `levels.dat` (`sub_522C10` при уходе), но
        // чтение скользящей секции на перезаходах МИМО [ВЕЩ] — и восстановление фаз
        // (`sub_524280`) не исполняется; порт ранее тащил открытость через сессионную память
        // и ломал этим запирание. Память клика — только мемо «уже употреблено»
        // (`record_used` выше). Взрыв ([`Self::blow_doors_open`]) памяти не пишет вовсе:
        // `sub_56FE80` — единственный писатель дерева 1, и взрыв-`ForceOpen` мимо него.
        let centre = grid.hex(x, y).map(|hex| hex.center);
        *grid_overlay_dirty = true;
        eprintln!(
            "kdr level {level_name}: used {name:?} ({}) -- now {} (sub_4370F0)",
            use_label.as_deref().unwrap_or(""),
            if open { "OPEN" } else { "SHUT" }
        );
        // Slot 1 of the object's `sounds=` when it was open, slot 2 when it was shut --
        // `sub_426BD0`'s "started moving" pair, one-shot in `lodinamic` (`sub_410060`). The same
        // call `blow_doors_open` makes, with the state this port actually has to hand rather than
        // its hardcoded "was shut".
        let slot = sound::object_motion_slot(if was_open { 1.0 } else { 0.0 });
        let cue = level_objects
            .by_name(name)
            .map(|object| object.sounds[slot].as_str())
            .find(|cue| !cue.is_empty());
        if let (Some(group), Some(centre), Some(cue)) =
            (sound::object_slot_group(slot), centre, cue)
        {
            sound.emit_at(group, &sound::plain_variant_path(cue), centre);
        }
        // The move-range overlay was flooded against a world where that door was the other way
        // round -- the same invalidation the throw path does after a blast moves the walls.
        self.anchored_overlay = None;
        // Телеметрия headless-прогона — дверь поехала. Дедлайн окна =
        // `клип + 0.2` ([ДИЗ 0x426740..0x4267E8], константа [ДАН 0x6833C0]); держит его
        // UseActivity ([ДИЗ 0x5BB4CF]) — здесь только записываем. Числа сняты с заёмов
        // заранее: `note_trace` берёт `&mut self` целиком.
        self.note_trace(
            "door",
            Some(actor_number),
            None,
            format!("name={name} open={open} move_seconds={move_seconds:.3}"),
        );
        // A5: `on_use(<object>[, <who>])`. Here rather than at the top of the function, because
        // every early return above is a use that did NOT happen -- no object under the cursor, the
        // object is not usable, the lock refused the key. The original's bus message `kind = 2` is
        // likewise sent by the object once it has actually moved.
        crate::logic::pol::runtime::with(&self.assets, |campaign| {
            campaign.object_used(name, Some(&actor_name));
        });
        // The gate's success lines, posted now that the borrow above has ended.
        for line in posted {
            self.post_message(line);
        }
        if let Some(state) = new_storebox {
            self.storebox = Some(state);
        }
        (true, storebox_opened)
    }

    /// Сам экран окна -- тот же открыватель листа персонажа, что клавиша `I`
    /// (`sub_550850`); полка ящика подставляется активным [`Self::storebox`]
    /// (`StoreBoxGround2` вместо `UsualGround`), модальность -- только `camera_input = 0`.
    pub(in crate::level::scene) fn open_storebox_window(&mut self, name: &str) {
        self.open_screen(crate::logic::screens::GameScreenState::Inventory);
        self.storebox_open = true;
        // Обе полки кормят одну нижнюю строку `S_GROUND` -- одновременно
        // активна одна (см. [`Self::open_corpse_shelf`]).
        self.corpse_shelf = None;
        let items = self.storebox.as_ref().map_or(0, |state| state.items.len());
        self.note_trace(
            "storebox_open",
            None,
            None,
            format!("name={name} items={items}"),
        );
    }

    /// Гекс размещения объекта — тот индекс сетки, на который шов
    /// [`Self::debug_use_object`] ставит курсор. Позиция читается так же, как её читает
    /// `ScriptWorld::object_position`: первая запись имени, элементы 12/13/14.
    pub(in crate::level::scene) fn object_hex(&self, name: &str) -> Option<usize> {
        let object = self.level_objects.by_name(name).next()?;
        let position = [object.world.0[12], object.world.0[13], object.world.0[14]];
        let (gx, gy) = crate::logic::hex::world_to_hex_coords(position[0], position[1]);
        let grid = self.grid.as_ref()?;
        grid.index(usize::try_from(gx).ok()?, usize::try_from(gy).ok()?)
    }
}

/// Отложённое «вскрыть объект» — близнец [`PendingUse`]/[`PendingHack`]:
/// подход (`ObjectUseManager` слот 1, `sub_568640`) идёт, само вскрытие (слот 2,
/// `sub_567E20`) ждёт прибытия. Имя — то, что оригинал держит в `+92` менеджера:
/// на прибытии объект резолвится ПО ИМЕНИ, курсор мог уехать.
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct PendingObjectUse {
    /// Индекс идущего бойца в [`GameScene::bodies`] — тот же, что у
    /// [`ActiveMovement::index`], пока идёт подход.
    pub(in crate::level::scene) actor: usize,
    /// Имя объекта карты (`.mllev`, нижний регистр) — ключ реестра объектов.
    pub(in crate::level::scene) name: String,
    /// Клетка, до которой надо дойти ([`GameScene::object_use_goal`]): соседняя с
    /// зарегистрированными клетками объекта или собственная клетка размещения
    /// (незарегистрированный объект). Подход считается состоявшимся, только если боец
    /// дошёл именно до неё.
    pub(in crate::level::scene) goal_hex: usize,
}

/// Отложённая «полка трупа» — близнец [`PendingObjectUse`]: use-клик по
/// трупу (`EntityUseManager` слот 1, `sub_5683A0`) строит подход, открытие окна
/// (`sub_572110` → `sub_550E90`) ждёт прибытия. Центр полки снимается В МОМЕНТ КЛИКА:
/// труп никуда не уходит, но окно обязано открыться вокруг ТОГО места, по которому
/// кликнули, — переводить позицию трупа в гекс на прибытии второй раз значило бы
/// отвечать на два клика по-разному без причины.
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct PendingCorpseUse {
    /// Индекс идущего бойца в [`GameScene::bodies`] — тот же, что у
    /// [`ActiveMovement::index`], пока идёт подход.
    pub(in crate::level::scene) actor: usize,
    /// Клетка трупа — у оригинала подход ведёт НА неё: запись сущности стёрта
    /// (`sub_51F590`), клетка проходима, и волна доходит до самого трупа.
    pub(in crate::level::scene) goal_hex: usize,
    /// Позиция трупа (узла показа, `sub_546990`) — центр будущей полки.
    pub(in crate::level::scene) center: [f32; 3],
}

/// Активное окно полки трупа — порт-состояние того, что у оригинала живёт
/// в subject'е формы (`ShopFormImp+16`, `sub_587FB0`): полка земли
/// (`UsualGroundItor`, `sub_569660`) окна трупа центрируется на ТРУПЕ, а не на
/// выделенном бойце, радиусом 2.0 (`0x40000000` — та же константа, что у Z-полки,
/// 5.0 из `sub_572110` — радиус `RadiusHeroScroller`, не полки).
pub(in crate::level::scene) struct CorpseShelf {
    /// Позиция трупа (узла показа) — центр круга полки.
    pub(in crate::level::scene) center: [f32; 3],
}

/// Активное окно-хранилище — порт синглтона `StoreBoxGround2`
/// (`dword_710C3C` оригинала): имя контейнера и остаток его полки. Заводится хвостом
/// вскрытия (`sub_5729A0`) и гасится закрытием экрана ([`GameScene::open_screen`]);
/// пока жив, нижняя полка листа персонажа показывает его, а не пол.
pub(in crate::level::scene) struct StoreBoxState {
    /// Имя контейнера — тот же ключ, каким [`GameScene::pending_object_use`] его звал.
    pub(in crate::level::scene) name: String,
    /// Вещи полки в порядке набора: взятое уходит, остаток живёт здесь.
    pub(in crate::level::scene) items: Vec<carried::Carried>,
}
