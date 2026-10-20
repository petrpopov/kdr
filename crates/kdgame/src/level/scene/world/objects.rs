//! Мир: использование объектов, трупы, ящики.

use crate::level::scene::*;
use crate::logic::container_shelves;
use crate::logic::placement::PopulationPlacement;

impl GameScene {
    /// Игрок использует объект под курсором — клавиша `U`, ВТОРОЙ рантайм-триггер дверей: хвост
    /// клик-цепочки оригинала ([`crate::logic::doors`]): слот 2 `ObjectUseManager` (`sub_567E20`) →
    /// default-ветка, `sub_5AE860` запускает `UseActivity` с битом 1, её `Update` (`sub_5BB470`,
    /// `0x5BB4CA`) зовёт `sub_5242D0` «использовать объект по имени» (имя → сущность `sub_433890` →
    /// `sub_42D340`) и `Entity::Toggle` (`sub_4370F0`); метод — это `sub_5242D0` и ниже.
    /// ОТСТУПЛЕНИЕ: клавиша — добавка порта (как `KeyB`, `KeyC`, `KeyM`, `KeyH`, `KeyL`, `KeyX`,
    /// `KeyV`); оригинал — ЛЕВЫЙ КЛИК через `ObjectUseManager`, клик порта занят
    /// [`Self::handle_tactical_click`], а нужный менеджер (`CursorManager::Use` над не-телом) не
    /// входит в шесть моделей `crate::logic::cursor_manager`. ОТСТУПЛЕНИЕ: объект — по гексу, не
    /// лучом по мешу: порт спрашивает [`crate::logic::doors::Doors::object_on_cell`] (обратное
    /// направление того же реестра; геометрии выбора на объект нет). Гейт `sub_566F50` (1515 байт,
    /// `usekey`/`usewisdom`) — [`crate::logic::doors::use_permission`]; отказ — `false` без
    /// переключения; нет подсистем порта: пять строк `str_res` через HUD и звуки `0x30`/`0x31` (в
    /// лог). Подход строится ДО гейта (`sub_568640` → `sub_567E20`); отказная маска `0x8083`
    /// сохраняет подход с поворотом и снимает бит переключения. `false` — ничего не произошло: нет
    /// сетки, курсор не над гексом, нет объекта в реестре проходимости или свойства `use` (`+32 &
    /// 4` в `sub_436BC0`, [`crate::logic::doors::Doors::is_usable`]).
    pub(in crate::level::scene) fn use_object_at_cursor(&mut self) -> bool {
        // `EntityUseManager`/`ObjectUseManager` достигаются только через пропускаемую ветку ввода — [`Self::player_input_locked`].
        if self.player_input_locked() {
            return false;
        }
        self.refresh_cursor_pick_if_dirty();
        // Попадание вида 4 (AABB `use`-размещения) называет объект НАПРЯМУЮ — это и есть «луч по мешу», которым оригинал находил объекты вне реестра. Гейт — [`Self::usable_named_object`] (те же конъюнкты `sub_436BC0`); гекс похода — гекс размещения (у AABB его нет). Гексовая рука ниже обслуживает лучи мимо кандидатов.
        let named = self
            .cursor
            .pick
            .and_then(|pick| pick.named())
            .and_then(|index| self.object_name_by_index(index as usize))
            .and_then(|name| self.usable_named_object(&name));
        let Some(hex) = self
            .cursor
            .pick
            .and_then(|pick| pick.hex())
            .or_else(|| named.as_ref().and_then(|name| self.object_hex(name)))
        else {
            eprintln!(
                "kdrport level {}: the cursor is over nothing to use",
                self.level.name
            );
            return false;
        };
        let Self {
            objects:
                WorldObjects {
                    doors,
                    level: level_objects,
                    ..
                },
            level: LevelData {
                name: level_name, ..
            },
            world:
                World {
                    sealed_grid: Some(sealed),
                    entities,
                    selected,
                    ..
                },
            ..
        } = self
        else {
            return false;
        };
        // Локальная копия: ниже зовутся методы всей сцены (&mut self), заём поля из разбора их не переживёт.
        let level_name = level_name.clone();
        // `sub_566F50` читает АКТЁРА (`[this+120]`, тело, с которым вооружён `ObjectUseManager`), не уровень. Нет выбранного — нет актёра: `sub_567E20` выходит тем же тестом (`mov eax,[esi+0x78]; test eax,eax; je`).
        let Some(&actor_number) = selected.as_ref() else {
            eprintln!("kdrport level {level_name}: nobody is selected to use anything");
            return false;
        };
        let Some(actor_hex) = Self::body_of(entities, actor_number).map(|body| body.hex) else {
            eprintln!("kdrport level {level_name}: nobody is selected to use anything");
            return false;
        };
        let Some((x, y)) = sealed.coords(hex) else {
            return false;
        };
        // Луч, поймавший AABB `use`-размещения, уже назвал объект и прошёл [`Self::usable_named_object`]. Иначе — реестр проходимости гекса первым, добор по гексу размещения вторым (банкомат `BMachine` на china_town в `.grid` не упомянут вовсе).
        let registered = doors.object_on_cell(x, y).is_some();
        let named_by_ray = named.is_some();
        let name = match named {
            Some(name) => name,
            None => {
                // Клетка ПЛАТФОРМЫ лифта называет лифт и для клика (как для курсора, [`Self::usable_object_on_hex`]): AABB юза статичен и остаётся внизу, а гекс над краем площадки иначе отказывал «carries no usable object».
                let mut lift_on_hex = None;
                for lift_name in self.objects.lift_cells.names() {
                    if self
                        .objects
                        .lift_cells
                        .group(lift_name)
                        .is_some_and(|group| group.platform.contains(&(x, y)))
                        && self.objects.lifts.contains_key(lift_name)
                    {
                        lift_on_hex = Some(lift_name.to_owned());
                        break;
                    }
                }
                match lift_on_hex.or_else(|| doors.object_on_cell(x, y).map(str::to_owned)) {
                    Some(name) => name,
                    None => {
                        let Some(name) = level_objects.usable_on_hex(x as i32, y as i32) else {
                            eprintln!(
                                "kdrport level {level_name}: hex {hex} carries no usable object"
                            );
                            return false;
                        };
                        name
                    }
                }
            }
        };
        // Луч, попавший в створку, называет дверь прямо — её можно закрыть; гекс проёма открытой двери — ходьба.
        if !named_by_ray
            && doors.is_passed_through(&name)
            && !level_objects.opens_as_furniture(&name)
            && !self.objects.lifts.contains_key(&name.to_ascii_lowercase())
        {
            eprintln!(
                "kdrport level {level_name}: {name:?} is already open or broken -- nothing to use"
            );
            return false;
        }
        // `+32 & 4` в `sub_436BC0`: строка `use` в `.mllev` и делает объект кликабельным, её значение — ключ подписи (`uo_wooddoor` → «Деревянная дверь»). Имя размещения может повторяться, достаточно любого с `use`: реестр оригинала ключован именем и делит клетки между ними.
        let use_label = level_objects
            .by_name(&name)
            .find_map(|object| object.use_label.as_deref())
            .map(str::to_owned);
        // `Doors::is_usable` требует ещё регистрации в реестре проходимости; у незарегистрированного контейнера (BMachine) используемость даёт сам `use`, который уже проверил [`LevelObjects::usable_on_hex`].
        if registered && !doors.is_usable(&name, use_label.as_deref()) {
            eprintln!(
                "kdrport level {level_name}: object {name:?} has no `use` property -- \
                 it is scenery that blocks its hexes, not something to open"
            );
            return false;
        }
        if !registered && use_label.is_none() {
            return false;
        }
        // Подход перед вскрытием — слот 1 `ObjectUseManager` (`sub_568640`): волна по клеткам объекта, минимум `sub_55C9E0`, путь `sub_55C2E0`, ходьба `sub_5AD870(hero, path, 0x8FBB)` — та же маска, что у приказа идти и подхода к собеседнику. Вскрытие — слот 2 (`sub_567E20`), гейт мудрости `sub_566F50` тоже там, поэтому срабатывает ПО ПРИБЫТИИ, а не в клике (как `Entity::Accept` ждёт конца подхода к телу).
        let Some(goal) = self.object_use_goal(actor_hex, &name) else {
            eprintln!(
                "kdrport level {level_name}: object {name:?} is unreachable from hex {actor_hex} -- \
                 the wave reached none of its cells (sub_55C9E0), gf_out_of_rng"
            );
            self.post_str_res("gf_out_of_rng");
            return true;
        };
        let route = self.world.sealed_grid.as_ref().and_then(|sealed| {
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
                    "kdrport level {level_name}: body #{actor_number} walks {} hexes to {name:?} \
                     (goal hex {goal}) -- the opening happens on arrival (sub_568640 -> \
                     sub_567E20)",
                    route.len()
                );
                self.approaches.object = Some(PendingObjectUse {
                    actor: actor_number,
                    name: name.clone(),
                    goal_hex: goal,
                });
            }
            // Клик съеден всегда: под курсором объект, дальше решает прибытие.
            return true;
        }
        // Боец уже в намеченной клетке: ходьбы нет (`sub_568640` вернул бы ноль — `sub_55CB60`/пустой путь), слот 2 `sub_567E20` срабатывает сразу.
        let (landed, storebox_opened) = self.apply_object_use(&name, actor_number, hex);
        if storebox_opened {
            self.open_storebox_window(&name);
        }
        landed
    }

    /// Третья попытка ветки `Use` — ТРУП. Клик по трупу у оригинала — тот же use-тракт, что по торговцу: `sub_569380` → `sub_56BE00` наполняет `EntityUseManager` (`sub_56AE20`), слот 4 «нужен подход», слот 1 `sub_5683A0` (`MakeMoveActivity 0x8FBB` — боец идёт САМ), по прибытии слот 6 (`sub_56FD70`) зовёт `Accept`, визитор `sub_572110` открывает окно `sub_550E90` — полку земли `UsualGround` вокруг ЦЕЛИ (`sub_587FB0` кладёт её в `ShopFormImp+16`) с `GroundBin`. Записи сущности у трупа нет (`sub_51F590`), первые две попытки его не находят — труп разрешается здесь, по дому показа.
    /// Гейты по порядку оригинала:
    /// * бой → отказ `gf_cant_trade` (у визитора тот же ключ стоит на враждебности `sub_5767A0`);
    /// * клетка трупа недостижима волной → `gf_out_of_rng`, как у объектного подхода (`sub_55CB60`/`sub_5663A0`). Клетка трупа ПРОХОДИМА (запись стёрта), поэтому подход ведёт прямо НА неё: цель = гекс трупа, а не соседняя клетка ([`Self::object_use_goal`]).
    ///   Клик съеден всегда, когда под курсором труп: дальше решает прибытие ([`PendingApproaches::corpse`]) или открытие на месте (пустой маршрут).
    pub(in crate::level::scene) fn use_corpse_at_cursor(&mut self) -> bool {
        // Тот же гейт, что у остальных веток клика.
        if self.player_input_locked() {
            return false;
        }
        self.refresh_cursor_pick_if_dirty();
        let Some(id) = self.cursor.pick.and_then(|pick| pick.body()) else {
            return false;
        };
        let Ok(number) = usize::try_from(id) else {
            return false;
        };
        // Живое тело с этим номером разобрано первой попыткой; труп — номер БЕЗ записи, но С домом показа. Неосиротевшие трупы (техника) живы в реестре и сюда не доходят.
        if self.try_body(number).is_some() {
            return false;
        }
        let Some(corpse) = self.objects.corpses.of_number(number).last() else {
            return false;
        };
        if !corpse.display().orphaned {
            return false;
        }
        let center = corpse.display().position;
        // ОТСТУПЛЕНИЕ: гейт боя `gf_cant_trade` снят по замечанию владельца («в бою торговля запрещена — половина игры в бою проходит, всё разрешено»): он печатался МГНОВЕННО, без подхода — «труп разговаривает на расстоянии». Клик по трупу в бою строит подход и открывает полку, как вне боя; `gf_cant_trade` остаётся только у визитора ЖИВОГО торговца (гейт 6, `sub_5767A0`).
        let Some(actor) = self.world.selected else {
            eprintln!(
                "kdrport level {}: nobody is selected to use the corpse #{number}",
                self.level.name
            );
            return false;
        };
        let Some(actor_hex) = self.try_body(actor).map(|body| body.hex) else {
            return false;
        };
        let Some(goal) = self.corpse_hex(center) else {
            eprintln!(
                "kdrport level {}: corpse #{number} lies off the grid at {center:?} -- nowhere \
                 to approach",
                self.level.name
            );
            return true;
        };
        let route = self.world.sealed_grid.as_ref().and_then(|sealed| {
            let occupancy = self.occupancy_by_hex();
            let field = PassField::compute(sealed, actor_hex, occupant_lookup(&occupancy));
            field.path_to(sealed, goal)
        });
        let Some(route) = route else {
            eprintln!(
                "kdrport level {}: corpse #{number} at hex {goal} is unreachable from hex \
                 {actor_hex} -- sub_55CB60 refuses, gf_out_of_rng",
                self.level.name
            );
            self.post_str_res("gf_out_of_rng");
            return true;
        };
        if route.is_empty() {
            // Боец уже на клетке трупа: слот 6 срабатывает сразу, полка открывается самим кликом.
            self.open_corpse_shelf(center);
            return true;
        }
        if self.start_move_along(actor, &route, activity::MASK_MOVE_PLAYER) {
            eprintln!(
                "kdrport level {}: body #{actor} walks {} hexes to corpse #{number} (hex {goal}) \
                 -- the ground shelf opens on arrival (sub_5683A0 -> sub_572110)",
                self.level.name,
                route.len()
            );
            self.approaches.corpse = Some(PendingCorpseUse {
                actor,
                goal_hex: goal,
                center,
            });
        }
        // Клик съеден всегда: под курсором труп, дальше решает прибытие.
        true
    }

    /// Клетка трупа — перевод позиции узла показа в гекс, каким оригинал считает гекс выпадения лута (`sub_546900` -> `sub_40E9F0`); порт-эквивалент — [`crate::logic::hex::world_to_hex_coords`] + [`Grid::index`].
    #[must_use]
    pub(in crate::level::scene) fn corpse_hex(&self, center: [f32; 3]) -> Option<usize> {
        let (gx, gy) = crate::logic::hex::world_to_hex_coords(center[0], center[1]);
        let grid = self.world.grid.as_ref()?;
        grid.index(usize::try_from(gx).ok()?, usize::try_from(gy).ok()?)
    }

    /// Открыть полку трупа — образ `sub_572110` → `sub_550E90`: тот же открыватель листа персонажа, что у [`Self::open_storebox_window`], но нижняя полка — [`InventoryUi::corpse_shelf`] (центр = труп), а не [`InventoryUi::storebox`]. Как у прецедента, при незагруженном экране инвентаря `open_screen` выйдет раньше, а полка всё равно ставится.
    pub(in crate::level::scene) fn open_corpse_shelf(&mut self, center: [f32; 3]) {
        self.open_screen(crate::logic::screens::GameScreenState::Inventory);
        // Обе полки кормят ОДНУ нижнюю строку `S_GROUND`: у оригинала активна та, чья форма открыта последней (`StoreBoxGround2`/`UsualGround` передаются открывателю аргументом), одновременно они не показываются.
        self.inventory.storebox_open = false;
        self.inventory.corpse_shelf = Some(CorpseShelf { center });
        let items = self
            .inventory
            .corpse_shelf
            .as_ref()
            .map(|shelf| {
                self.objects
                    .drops
                    .iter()
                    .filter(|(_, ground)| {
                        InventoryUi::within_ground_shelf_radius(shelf.center, ground.position)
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

    /// Клетки-кандидаты подхода к объекту и минимум волны по ним ≙ вход `sub_568640`: вектор клеток собирает `sub_430560` (через `sub_522050`), минимум дистанции — `sub_55C9E0` («первый строго меньший», скан в порядке вектора); ни одной достигнутой клетки — идти некуда (`sub_55CB60`), `gf_out_of_rng`.
    /// Кандидаты — СОСЕДНИЕ клетки ({ДИЗ 0x430560}, ветка `sub_429C70(+44)` для зарегистрированных: 6 направлений `dword_703FB0/703FB4` каждой клетки реестра). Для НЕЗАРЕГИСТРИРОВАННОГО объекта (`BMachine`) — соседи клетки его размещения: ⚠️ точный источник клеток вещи в этой ветке оригинала не прочитан (вторая карта `+68` / список клеток `DynObjectOldData`); замер по шипнутой карте решает: гекс банкомата (2744) заперт со всех шести рёбер («киоск»), волна из него не выходит, подход «на собственную клетку» невозможен и у оригинала. Подход к ближайшей достижимой соседней клетке — единое правило.
    #[must_use]
    pub(in crate::level::scene) fn object_use_goal(
        &self,
        actor_hex: usize,
        name: &str,
    ) -> Option<usize> {
        let sealed = self.world.sealed_grid.as_ref()?;
        let mut candidates: Vec<usize> = Vec::new();
        // Клетки платформы лифта ПРОХОДИМЫ, поэтому подход юза ведёт НА них — как на клетку трупа ([`Self::use_corpse_at_cursor`]), а не на соседнюю, как у запечатанной двери. Иначе боец стоял бы РЯДОМ, платформа уезжала без него. Боец на платформе получает пустой маршрут и юзает на месте.
        if let Some(group) = self.objects.lift_cells.group(&name.to_ascii_lowercase()) {
            for &(x, y) in &group.platform {
                if let Some(candidate) = sealed.index(x, y) {
                    candidates.push(candidate);
                }
            }
        } else {
            let registered_cells = self.objects.doors.cells().cells(name);
            let mut cells: Vec<(usize, usize)> = registered_cells.to_vec();
            if cells.is_empty() {
                // Клетка размещения — та же, на которую шов [`Self::object_hex`] ставит курсор.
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

    /// Подход кончился: `sub_56AE20` в состоянии «действие» зовёт слот 2 (`sub_567E20`). Дошёл до намеченной клетки — гейты и вскрытие заново; не дошёл (подход прервали) — действие отменяется, как в [`Self::finish_use_approach`]. Ответ — открылось ли окно-хранилище.
    pub(in crate::level::scene) fn finish_object_use(
        &mut self,
        pending: PendingObjectUse,
    ) -> (bool, bool) {
        let Some(reached) = self.try_body(pending.actor).map(|body| body.hex) else {
            return (false, false);
        };
        if reached != pending.goal_hex {
            eprintln!(
                "kdrport level {}: body #{} stopped at hex {reached} short of hex {} -- the \
                 container stays shut (slot 2 sub_567E20 never ran)",
                self.level.name, pending.actor, pending.goal_hex
            );
            return (false, false);
        }
        // Выделение могло уехать за время ходьбы, а слот 2 читает именно его (`this+120` менеджера) — то же перенавешивание, что у [`Self::finish_hack_approach`].
        if self.world.selected != Some(pending.actor) {
            return (false, false);
        }
        let object_hex = self.object_hex(&pending.name).unwrap_or(pending.goal_hex);
        self.apply_object_use(&pending.name, pending.actor, object_hex)
    }

    /// Слот 2 `ObjectUseManager` (`sub_567E20`) целиком: проверка (`sub_566F50`), ветка контейнера (`sub_56CD00` -> событие 7 -> окно `sub_5729A0`), дверь (`Entity::Toggle`), опыт, звук, `on_use`. Объект резолвится ПО ИМЕНИ: за время подхода курсор мог уехать, а менеджер оригинала держит имя в `+92`. Ответ: (клик состоялся, открылось ли окно-хранилище); отказ проверки даёт `false`, всё прочее `true`. Экран ставит вызывающий, которому нужен весь `&mut self`.
    pub(in crate::level::scene) fn apply_object_use(
        &mut self,
        name: &str,
        actor_number: usize,
        hex: usize,
    ) -> (bool, bool) {
        // Реплики действующего (`0x30`/`0x31` гейта `sub_566F50`, `0x32` узла опыта) уходят по шине ПОСЛЕ разбора: тело ниже держит заёмы полей `self`, а шина — `&mut self`.
        let voices = UseVoices::default();
        let landed = self.apply_object_use_gated(name, actor_number, hex, &voices);
        if let Some(code) = voices.open.get() {
            self.dispatch_entity_event(actor_number, code, EventArg::None);
        }
        if voices.levelled_up.get() {
            self.dispatch_entity_event(actor_number, EntityEvent::LEVELED_UP, EventArg::None);
        }
        landed
    }

    /// `sub_56CD00`: объект текущего уровня есть в `scripts/pol/sscene_obj.txt`?
    fn scripted_use(&self, name: &str) -> bool {
        self.level
            .assets
            .read_bytes(crate::logic::objects::SSCENE_OBJ_PATH)
            .and_then(|bytes| {
                crate::logic::objects::ScriptUseObjects::parse(
                    crate::logic::objects::SSCENE_OBJ_PATH,
                    &bytes,
                )
                .ok()
            })
            .is_some_and(|list| list.is_scripted_use(&self.level.name, name))
    }

    /// Тело [`Self::apply_object_use`]; исходы реплик пишет в `voices`.
    fn apply_object_use_gated(
        &mut self,
        name: &str,
        actor_number: usize,
        hex: usize,
        voices: &UseVoices,
    ) -> (bool, bool) {
        // Лифт — свой тракт, до дверного разбора полей (у него нет ключей, мудрости и прилавка, рёбра переписывает правило высот).
        if self.objects.lifts.contains_key(&name.to_ascii_lowercase()) {
            return self.use_lift(name, actor_number);
        }
        // `sub_567E20`: `sub_56CD00` (список `sscene_obj.txt`) уводит use мимо гейта `sub_566F50` и мимо створки — код `0xC083`, дальше только `on_use`-сцена (она сама открывает дверь). Без этого запертая `beyker_door` (`usewisdom=10000`) на `pd_5floor` не запускала сцену Бейкера.
        if self.scripted_use(name) {
            let Some(actor_name) = Self::body_of(&self.world.entities, actor_number)
                .map(|actor| actor.sys_name.clone())
            else {
                return (false, false);
            };
            eprintln!(
                "kdrport level {}: {name:?} is a scripted-use object (sscene_obj.txt) -- on_use runs, the gate and the leaf are skipped (sub_56CD00)",
                self.level.name
            );
            crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
                campaign.object_used(name, Some(&actor_name));
            });
            return (true, false);
        }
        // Створка едет или выбита: `UseActivity` двери ещё держит форму (`sub_5BB470`), а выбитая дверь — не дверь (меш снят, `sub_4368E0`); ни гейта, ни расхода ключа, ни переключения.
        if !self.objects.level.opens_as_furniture(name) {
            let now = self.world.clock_seconds;
            if let Some(door) = self.objects.doors.get(name) {
                if door.forced || self.objects.doors.moving(name, now) {
                    eprintln!(
                        "kdrport level {}: {name:?} is {} -- the use does nothing (UseActivity)",
                        self.level.name,
                        if door.forced {
                            "broken"
                        } else {
                            "still moving"
                        }
                    );
                    return (false, false);
                }
            }
        }
        let Self {
            overlay:
                GridOverlay {
                    dirty: grid_overlay_dirty,
                    ..
                },
            objects:
                WorldObjects {
                    doors,
                    level: level_objects,
                    ..
                },
            audio: AudioOut { sound, .. },
            level:
                LevelData {
                    name: level_name,
                    strings,
                    item_sets,
                    item_tables,
                    level_thresholds,
                    ..
                },
            world:
                World {
                    sealed_grid: Some(sealed),
                    entities,
                    clock_seconds,
                    ..
                },
            ..
        } = self
        else {
            return (false, false);
        };
        // «Зарегистрирован» по имени, а не по гексу курсора (на прибытии курсора нет): реестр ключован именем, «есть клетки в реестре» ≙ «гекс клика отвечал `object_on_cell`».
        let use_label = level_objects
            .by_name(name)
            .find_map(|object| object.use_label.as_deref())
            .map(str::to_owned);
        let Some(actor) = Self::body_of(entities, actor_number) else {
            return (false, false);
        };
        // `sub_566F50` сравнивает `usewisdom` с `sub_516C50(sub_516680(person))` = база + бонус снаряжения (`wisdom_eff`, тот же узел, что у взлома), а не с одной базой из `people.txt`.
        let actor_wisdom = crate::logic::hack::wisdom_eff(actor.wisdom, actor.wisdom_bonus);
        let grid = sealed.door_edges_mut();
        let Some((x, y)) = grid.coords(hex) else {
            return (false, false);
        };
        // Строки `str_res` гейта теперь на ЭКРАНЕ: `sub_566F50` постит их через `sub_56E350` с именем актёра первым `%s`; порт постит те же ключи с тем же аргументом, после конца заёма `self`.
        let actor_name = actor.sys_name.clone();
        // {ПСК sub_566F50} первым `%s` идёт ОТОБРАЖАЕМОЕ имя бойца (`sub_52B5B0`), а не `sys_name`: лента не должна называть героя кодом (`player`). Кампании ниже по-прежнему отдаётся код.
        let actor_shown = if actor.display_name.trim().is_empty() {
            actor_name.clone()
        } else {
            actor.display_name.clone()
        };
        let ctx = ObjectUseCtx {
            name,
            actor_number,
            actor_name: &actor_shown,
            level_name,
            use_label: use_label.as_deref(),
            strings,
            item_sets,
            item_tables,
            thresholds: level_thresholds,
            now: *clock_seconds,
            voices,
        };
        let permit =
            match Self::check_use_permission(&ctx, doors, level_objects, actor, actor_wisdom) {
                Ok(permit) => permit,
                Err(posted) => {
                    // `{ДИЗ 0x567323: push 0x30}`: любой отказ гейта, раньше строк.
                    voices.open.set(Some(EntityEvent::OPEN_FAILED));
                    for line in posted {
                        self.post_message(line);
                    }
                    return (false, false);
                }
            };
        // `{ДИЗ 0x567086}`/`{ДИЗ 0x56726D}`: подошёл ключ или мудрость выше ненулевого порога; порог `0` и «уже открыто» молчат.
        if matches!(
            permit.verdict,
            doors::UseVerdict::KeyUsed { .. } | doors::UseVerdict::Hacked
        ) {
            voices.open.set(Some(EntityEvent::OPEN_SUCCEED));
        }
        let mut posted = permit.posted;
        Self::announce_key_use(
            &ctx,
            entities,
            permit.verdict,
            permit.use_key.as_deref(),
            &mut posted,
        );
        let (new_storebox, storebox_opened) = Self::open_container(
            &ctx,
            level_objects,
            entities,
            sound,
            &self.voices.logic_sounds,
            self.inventory.storebox.as_ref(),
        );
        Self::open_database(
            &ctx,
            level_objects,
            entities,
            sound,
            &self.voices.logic_sounds,
            &mut self.database,
            doors.was_used(name),
            &mut posted,
        );
        // Контейнер и мебель с `use` открываются ОКНОМ, створка не двигается: память «употреблено» пишется, проходимость не трогается (клетки следа остаются запечатанными, OPEN/SHUT нет).
        let toggled = if level_objects.opens_as_furniture(name) {
            Self::note_furniture_used(&ctx, doors);
            None
        } else {
            let Some(toggled) = Self::toggle_door_with_sound(
                &ctx,
                doors,
                grid,
                level_objects,
                sound,
                grid_overlay_dirty,
                (x, y),
            ) else {
                for line in posted {
                    self.post_message(line);
                }
                if let Some(state) = new_storebox {
                    self.inventory.storebox = Some(state);
                }
                return (true, storebox_opened);
            };
            Some(toggled)
        };
        if toggled.is_some() {
            // Створка сменилась: ячейки видимости обновит только шаг ходьбы.
            self.sighting.cells_stale = true;
        }
        if let Some(toggled) = toggled {
            // Оверлей дальности залит в мире, где дверь стояла наоборот — та же инвалидация, что на пути броска после взрыва, сдвинувшего стены.
            self.overlay.anchored = None;
            // `UseActivity` держит ввод до дедлайна двери ([`Self::door_use_in_flight`]).
            if let Some(door) = self.objects.doors.get(name) {
                self.world.use_busy_until = self.world.use_busy_until.max(door.moving_until);
            }
            // Телеметрия headless-прогона — дверь поехала. Дедлайн окна = `клип + 0.2` ({ДИЗ 0x426740..0x4267E8}, константа {ДАН 0x6833C0}); держит его UseActivity ({ДИЗ 0x5BB4CF}), здесь только запись. Числа сняты с заёмов заранее: `note_trace` берёт `&mut self` целиком.
            self.note_trace(
                "door",
                Some(actor_number),
                None,
                format!(
                    "name={name} open={} move_seconds={:.3}",
                    toggled.open, toggled.move_seconds
                ),
            );
        }
        // `on_use(<object>[, <who>])` — здесь, а не в начале функции: каждый ранний возврат выше — использование, которого НЕ было (нет объекта, не используем, замок отказал ключу). Сообщение шины `kind = 2` оригинал шлёт тоже уже после движения.
        crate::logic::pol::runtime::with(&self.level.assets, |campaign| {
            campaign.object_used(name, Some(&actor_name));
        });
        // Строки успеха гейта постятся после конца заёма.
        for line in posted {
            self.post_message(line);
        }
        if let Some(state) = new_storebox {
            self.inventory.storebox = Some(state);
        }
        (true, storebox_opened)
    }

    /// Гейт использования — единственное между кликом и `Entity::Toggle`. Отказ отдаёт строки для экрана (`Err`), успех — вердикт и накопленный выход.
    fn check_use_permission(
        ctx: &ObjectUseCtx<'_>,
        doors: &doors::Doors,
        level_objects: &objects::LevelObjects,
        actor: &PopulationPlacement,
        actor_wisdom: i32,
    ) -> Result<UsePermit, Vec<String>> {
        let ObjectUseCtx {
            name,
            actor_name,
            level_name,
            strings,
            ..
        } = *ctx;
        // Гейт `sub_566F50` — единственное между кликом и `Entity::Toggle`. Входы: `usekey` из записи `.mllev` (`+36` вида `sub_4315D0`), `usewisdom` (`+60`), ключи и мудрость актёра. Правило «любое размещение этого имени» то же, что у подписи `use` выше, по той же причине: реестр записей оригинала ключован именем.
        let use_key = level_objects
            .by_name(name)
            .find_map(|object| object.use_key.as_deref())
            .map(str::to_owned);
        // `-1` — «записи с этим именем нет вовсе» у `sub_5232B0`, ветка `js` гейта. ПЕРВЫЙ, не максимум: `sub_4315D0` → `sub_42D340` — `lower_bound` по контейнеру с ключом-именем, оригинал читает первую запись под именем. На шипнутых данных дубликаты согласны (`door_1` у `cybercenter` дважды, оба `150`), так что это правило tie-break, не смена поведения.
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
        let mut posted: Vec<String> = Vec::new();
        let mut say = |key: &str| {
            posted.push(str_res::format1(strings.get(key), actor_name));
        };
        if !verdict.opens() {
            match verdict {
                doors::UseVerdict::NeedKey => say("gf_need_key"),
                doors::UseVerdict::NoWisdom => say("gf_no_wisdom"),
                _ => {}
            }
            say("open_fail");
            eprintln!(
                "kdrport level {level_name}: {name:?} stays shut (usekey={:?} usewisdom={} \
                 wisdom={actor_wisdom}, sub_566F50)",
                use_key.as_deref().unwrap_or(""),
                use_wisdom,
            );
            return Err(posted);
        }
        Ok(UsePermit {
            posted,
            verdict,
            use_key,
        })
    }

    /// Ключ расходуется, успех объявляется строками: дописывает их в `posted`.
    fn announce_key_use(
        ctx: &ObjectUseCtx<'_>,
        entities: &mut registry::Registry<Body>,
        verdict: doors::UseVerdict,
        use_key: Option<&str>,
        posted: &mut Vec<String>,
    ) {
        let ObjectUseCtx {
            actor_number,
            actor_name,
            strings,
            item_tables,
            ..
        } = *ctx;
        // `0x567213 call 0x51F650` отвязывает ключ от тела, `0x567226 call [eax]` зовёт деструктор: ключ РАСХОДУЕТСЯ, отмычка тоже (25 из 46 замков корпуса хотят `picklock`). Назад не возвращается.
        if let doors::UseVerdict::KeyUsed { slot } = verdict {
            if let Some(actor) = Self::body_of_mut(entities, actor_number) {
                actor.inventory.take(slot);
            }
            // `gf_key_used` = `%s: использовали: %s` — актёр, затем ключ. Оригинал кладёт ОТОБРАЖАЕМОЕ имя предмета (`prototype+40`); имя берётся из таблиц предметов (локализованное), а ключ без записи показывается своим системным именем.
            let key = use_key.unwrap_or("");
            let shown = item_tables.display_name(key);
            posted.push(str_res::format2(
                strings.get("gf_key_used"),
                actor_name,
                shown,
            ));
            posted.push(str_res::format1(strings.get("open_success"), actor_name));
        } else if matches!(verdict, doors::UseVerdict::Hacked) {
            // `0x56725E test esi,esi; je`: порог 0 открывает МОЛЧА, объявляется только настоящий.
            posted.push(str_res::format1(strings.get("open_success"), actor_name));
        }
    }

    /// Опыт за открытие контейнера или терминала через `Experience::give`; уровень поднялся — cue 25.
    fn give_open_experience(
        ctx: &ObjectUseCtx<'_>,
        entities: &mut registry::Registry<Body>,
        sound: &mut sound::SoundBridge,
        logic_sounds: &crate::logic::logic_sounds::LogicSounds,
        amount: i32,
    ) {
        if let Some(placement) = Self::body_of_mut(entities, ctx.actor_number) {
            let thresholds = ctx.thresholds.clone();
            let rise = placement.levelup_rise;
            if let Some(experience) = placement.experience.as_mut() {
                // ≙ [0x5141EA]: уровень поднялся — cue 25. Свободная функция: деструктура выше держит перечисленные поля `self`.
                let raised = experience.give(&thresholds, amount, rise);
                if raised.is_some() {
                    ctx.voices.levelled_up.set(true);
                    crate::logic::logic_sounds::play(
                        sound,
                        logic_sounds,
                        crate::logic::logic_sounds::CUE_LEVELUP,
                    );
                }
            }
        }
    }

    /// Контейнер: окно-хранилище над полкой этого контейнера, опыт записи. Возвращает новое активное окно и «окно открывается».
    fn open_container(
        ctx: &ObjectUseCtx<'_>,
        level_objects: &mut objects::LevelObjects,
        entities: &mut registry::Registry<Body>,
        sound: &mut sound::SoundBridge,
        logic_sounds: &crate::logic::logic_sounds::LogicSounds,
        current_storebox: Option<&StoreBoxState>,
    ) -> (Option<StoreBoxState>, bool) {
        let ObjectUseCtx {
            name,
            actor_name,
            level_name,
            use_label,
            item_sets,
            item_tables,
            ..
        } = *ctx;
        // (б) + хвост успеха для КОНТЕЙНЕРА ≙ `sub_5729A0` (слот 1 второй vtable `ObjectUseManager`, 0x693B18): событие 7 визитором отдаёт объект `BoxVisitor`, окно-хранилище строится над `storage items(<набор>)` (`sub_537C60` + GetItemSetStr `sub_570160`, полка `StoreBoxGround2` — та же оконная семья, что у торговли: `sub_550850` с парой `SingleHumanScroller`/`GroundBin`), в хвосте `sub_526650` даёт актёру опыт записи (+64, его же пишет парсер `storage experience(N)`, {ДИЗ 0x42AE34}).
        // Полка у каждого контейнера СВОЯ и живёт в менеджере по ключу `<карта>:<имя>` {ДИЗ 0x5C5280}: окно `StoreBoxGround2` лишь показывает её, поэтому А, затем Б, затем снова А даёт окно А с остатком А. Пол содержимое НЕ получает. Опыт — только когда полки ещё нет (`sub_5C5130` «ключ есть?» стоит перед `sub_526650`).
        let key = container_shelves::key(level_name, name);
        // Активное окно — копия полки: остаток, взятый из него, уходит в менеджер до любого разбора ключа.
        if let Some(active) = current_storebox {
            container_shelves::put(&active.key, active.items.clone());
        }
        let Some((set_name, container_experience)) = level_objects.container_payload(name) else {
            return (None, false);
        };
        if let Some(items) = container_shelves::get(&key) {
            eprintln!(
                "kdrport level {level_name}: container {name:?} reopened -- the window shows what is \
                 left of its own shelf {key:?} ({} item(s), sub_5C4A50 finds the key)",
                items.len()
            );
            return (
                Some(StoreBoxState {
                    key,
                    name: name.to_owned(),
                    items,
                }),
                true,
            );
        }
        let mut new_storebox: Option<StoreBoxState> = None;
        let mut storebox_opened = false;
        let mut shelf: Vec<carried::Carried> = Vec::new();
        // `storage items()` без набора — пустая полка, окно всё равно открывается (`sub_5C4A50` отдаёт пустой вектор, `sub_5729A0` строит окно безусловно): мусорные баки и шкафы без добычи.
        let set = (!set_name.is_empty()).then(|| item_sets.get(&set_name));
        match set {
            Some(Some(set)) => {
                let resolved = inventory::instantiate(&set.script, item_tables);
                for unresolved in &resolved.unresolved {
                    eprintln!(
                        "kdrport level {level_name}: container {name:?} set {set_name:?} has an \
                         unresolved item: {unresolved:?}"
                    );
                }
                shelf = resolved
                    .items
                    .iter()
                    .map(carried::Carried::from_instance)
                    .collect();
            }
            Some(None) => {
                eprintln!(
                    "kdrport level {level_name}: container {name:?} names set {set_name:?}, which \
                     item_sets.txt does not carry -- nothing to show"
                );
            }
            None => {}
        }
        if set.is_none() || matches!(set, Some(Some(_))) {
            new_storebox = Some(StoreBoxState {
                key: key.clone(),
                name: name.to_owned(),
                items: shelf.clone(),
            });
            storebox_opened = true;
            eprintln!(
                "kdrport level {level_name}: container {name:?} ({}) opened by {actor_name:?} \
                 -- window with {} item(s) of set {set_name:?} (sub_5729A0: StoreBoxGround2)",
                use_label.unwrap_or(""),
                shelf.len(),
            );
        }
        // Полка заводится и при пустом наборе: ключ в менеджере и есть «опыт уже выдан».
        container_shelves::put(&key, shelf);
        // Опыт открытия — тот же узел `sub_526650`/`Experience::give`, что у взлома робота.
        if container_experience != 0 {
            Self::give_open_experience(ctx, entities, sound, logic_sounds, container_experience);
        }
        (new_storebox, storebox_opened)
    }

    /// Терминал с базой знаний: записи `info(...)` набора уходят в реестр знаний, опыт — один раз; повторное использование отвечает строкой `no_data`.
    #[expect(
        clippy::too_many_arguments,
        reason = "тот же шов, что у `open_container`, плюс память и лента"
    )]
    fn open_database(
        ctx: &ObjectUseCtx<'_>,
        level_objects: &mut objects::LevelObjects,
        entities: &mut registry::Registry<Body>,
        sound: &mut sound::SoundBridge,
        logic_sounds: &crate::logic::logic_sounds::LogicSounds,
        database: &mut Database,
        already_used: bool,
        posted: &mut Vec<String>,
    ) {
        let ObjectUseCtx {
            name,
            actor_name,
            level_name,
            use_label,
            item_sets,
            item_tables,
            strings,
            ..
        } = *ctx;
        // Ветка `database=`: терминал раскладывает записи `info(...)` своего набора в РЕЕСТР ЗНАНИЙ и даёт актёру опыт ОДИН РАЗ (`mark_used` держит «уже использован»: повтор получает `no_data`, а не записи). Читатель спеки `sub_42A790` (пара к `storage` — `sub_42ADC0`), потребляют акцепторы `ThingsGiver`/`HandbookAcceptor` ([`crate::logic::handbook`]): `info(...)` выбирает архив и маску таблицей `0x53D664`, дубль гасит сам архив, счётчик изменений (`sub_57CBF0`, [`Database::stamp`]) двигается только на настоящем добавлении. Опыт — тот же узел `sub_526650`, что у контейнера.
        let Some((set_name, database_experience)) = level_objects.database_payload(name) else {
            return;
        };
        // `sub_572780`: имя уже в множестве использованных (`sub_57A7F0`) — только `no_data` с именем актёра, ни записей, ни опыта.
        if already_used {
            eprintln!(
                "kdrport level {level_name}: database {name:?} already read -- no_data (sub_572780)"
            );
            posted.push(str_res::format1(strings.get("no_data"), actor_name));
            return;
        }
        match item_sets.get(&set_name) {
            Some(set) => {
                let resolved = inventory::instantiate(&set.script, item_tables);
                let mut filed = 0usize;
                for instance in &resolved.items {
                    if let inventory::ItemInstance::Info { category, key } = instance {
                        let (side, mask) = crate::logic::handbook::info_slot(*category);
                        if database.handbook.add_info(side, key, mask) {
                            database.stamp += 1;
                            filed += 1;
                        }
                    }
                }
                eprintln!(
                    "kdrport level {level_name}: database {name:?} ({}) opened by {actor_name:?} \
                         -- set {set_name:?}: {filed} new of {} handbook record(s)",
                    use_label.unwrap_or(""),
                    resolved.items.len(),
                );
                for unresolved in &resolved.unresolved {
                    eprintln!(
                        "kdrport level {level_name}: database {name:?} set {set_name:?} has an \
                             unresolved item: {unresolved:?}"
                    );
                }
            }
            None => {
                eprintln!(
                    "kdrport level {level_name}: database {name:?} names set {set_name:?}, which \
                         item_sets.txt does not carry -- no records filed"
                );
            }
        }
        if database_experience != 0 {
            // ≙ [0x5141EA]: тот же узел, что у контейнера.
            Self::give_open_experience(ctx, entities, sound, logic_sounds, database_experience);
        }
    }

    /// Употребление контейнера или мебели: только память «уже употреблено» — ≙ `sub_57A960` из того же клик-тракта, что у двери, без переключения створки.
    fn note_furniture_used(ctx: &ObjectUseCtx<'_>, doors: &mut doors::Doors) {
        let ObjectUseCtx {
            name, level_name, ..
        } = *ctx;
        doors.mark_used(name);
        crate::logic::door_memory::record_used(name);
        eprintln!(
            "kdrport level {level_name}: used {name:?} -- a container/furniture, opens as a window, \
             its cells are not flipped"
        );
    }

    /// Дверная часть употребления: память «уже употреблено», переключение створки, звук движения. `None` — у объекта нет клеток проходимости.
    fn toggle_door_with_sound(
        ctx: &ObjectUseCtx<'_>,
        doors: &mut doors::Doors,
        grid: &mut Grid,
        level_objects: &objects::LevelObjects,
        sound: &mut sound::SoundBridge,
        grid_overlay_dirty: &mut bool,
        (x, y): (usize, usize),
    ) -> Option<DoorToggled> {
        let ObjectUseCtx {
            name,
            level_name,
            use_label,
            now,
            ..
        } = *ctx;
        doors.mark_used(name);
        // Употребление пишется в память дверей — ≙ `sub_57A960`, чей ЕДИНСТВЕННЫЙ вызывающий — клик-тракт `sub_56FE80` (дерево 1 `level_objects_data` в `levels.dat`): использованный объект остаётся «уже использованным» после возврата на уровень.
        crate::logic::door_memory::record_used(name);
        let was_open = doors.get(name).is_some_and(|door| door.open);
        // У объекта БЕЗ регистрации в реестре проходимости (BMachine в china_town.grid нет) флипать нечего — не отказ: вскрытие уже случилось (в его Completion нет бита флипа: маска `0xC0803` против `0x28083` у двери, {ПСК}). Часы идут в toggle третьим аргументом — дедлайн движения, который держит `UseActivity` ({ДИЗ 0x5BB4CF}).
        let Some(open) = doors.toggle(name, grid, now) else {
            eprintln!(
                "kdrport level {level_name}: {name:?} has no passage cells -- nothing to flip, the \
                 opening itself already happened"
            );
            return None;
        };
        // Окно хода, которое только что завёл `toggle` (с YOLO-скоростью дверей), а не голый клип.
        let move_seconds = doors
            .get(&name.to_ascii_lowercase())
            .map_or(doors::MOVE_TAIL_SECONDS, |door| door.moving_until - now);
        // Открытость между заходами НЕ запоминается: байт фазы писала бы файловая часть `levels.dat` (`sub_522C10` при уходе), но чтение скользящей секции на перезаходах мимо {ВЕЩ}, и восстановление фаз (`sub_524280`) не исполняется; сессионная память ломала запирание. Память клика — только мемо «уже употреблено» (`record_used` выше). Взрыв ([`Self::blow_doors_open`]) память не пишет: `sub_56FE80` — единственный писатель дерева 1, а взрыв-`ForceOpen` идёт мимо него.
        let centre = grid.hex(x, y).map(|hex| hex.center);
        *grid_overlay_dirty = true;
        eprintln!(
            "kdrport level {level_name}: used {name:?} ({}) -- now {} (sub_4370F0)",
            use_label.unwrap_or(""),
            if open { "OPEN" } else { "SHUT" }
        );
        // Слот 1 `sounds=` объекта, если был открыт, слот 2, если закрыт: пара «начал двигаться» `sub_426BD0`, one-shot в `lodinamic` (`sub_410060`). Тот же вызов, что в `blow_doors_open`, но с реальным состоянием вместо зашитого «был закрыт».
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
        Some(DoorToggled { open, move_seconds })
    }

    /// Кусок `logic_depot` сейва: все полки менеджера, с остатком активного окна поверх (его копия новее записи менеджера).
    pub(in crate::level::scene) fn saved_depot(&self) -> crate::logic::saves::SaveDepot {
        let mut shelves = container_shelves::all();
        let (name, key, items) = match &self.inventory.storebox {
            Some(active) => {
                shelves.insert(active.key.clone(), active.items.clone());
                (
                    active.name.clone(),
                    active.key.clone(),
                    active.items.clone(),
                )
            }
            None => (String::new(), String::new(), Vec::new()),
        };
        crate::logic::saves::SaveDepot {
            name,
            items,
            key,
            shelves,
        }
    }

    /// Экран окна — тот же открыватель листа персонажа, что клавиша `I` (`sub_550850`); полка ящика — активный [`InventoryUi::storebox`] (`StoreBoxGround2` вместо `UsualGround`), модальность — только `camera_input = 0`.
    pub(in crate::level::scene) fn open_storebox_window(&mut self, name: &str) {
        self.open_screen(crate::logic::screens::GameScreenState::Inventory);
        self.inventory.storebox_open = true;
        // Обе полки кормят одну нижнюю строку `S_GROUND`, активна одна (см. [`Self::open_corpse_shelf`]).
        self.inventory.corpse_shelf = None;
        let items = self
            .inventory
            .storebox
            .as_ref()
            .map_or(0, |state| state.items.len());
        self.note_trace(
            "storebox_open",
            None,
            None,
            format!("name={name} items={items}"),
        );
    }

    /// Гекс размещения объекта — индекс сетки, на который шов [`Self::debug_use_object`] ставит курсор. Позиция читается как в `ScriptWorld::object_position`: первая запись имени, элементы 12/13/14.
    pub(in crate::level::scene) fn object_hex(&self, name: &str) -> Option<usize> {
        let object = self.objects.level.by_name(name).next()?;
        let position = [object.world.0[12], object.world.0[13], object.world.0[14]];
        let (gx, gy) = crate::logic::hex::world_to_hex_coords(position[0], position[1]);
        let grid = self.world.grid.as_ref()?;
        grid.index(usize::try_from(gx).ok()?, usize::try_from(gy).ok()?)
    }
}

/// Отложенное «вскрыть объект» — близнец [`PendingUse`]/[`PendingHack`]: подход (`ObjectUseManager` слот 1, `sub_568640`) идёт, вскрытие (слот 2, `sub_567E20`) ждёт прибытия. Имя — то, что оригинал держит в `+92` менеджера: на прибытии объект резолвится ПО ИМЕНИ, курсор мог уехать.
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct PendingObjectUse {
    /// Индекс идущего бойца в [`GameScene::bodies`] (как [`ActiveMovement::index`]).
    pub(in crate::level::scene) actor: usize,
    /// Имя объекта карты (`.mllev`, нижний регистр) — ключ реестра объектов.
    pub(in crate::level::scene) name: String,
    /// Клетка, до которой надо дойти ([`GameScene::object_use_goal`]): соседняя с клетками зарегистрированного объекта или клетка размещения (незарегистрированный). Подход состоялся, только если боец дошёл именно до неё.
    pub(in crate::level::scene) goal_hex: usize,
}

/// Отложенная «полка трупа» — близнец [`PendingObjectUse`]: use-клик по трупу (`EntityUseManager` слот 1, `sub_5683A0`) строит подход, открытие окна (`sub_572110` → `sub_550E90`) ждёт прибытия. Центр полки снимается В МОМЕНТ КЛИКА: окно должно открыться вокруг ТОГО места, по которому кликнули, а повторный перевод позиции трупа в гекс на прибытии отвечал бы на два клика по-разному.
#[derive(Debug, Clone)]
pub(in crate::level::scene) struct PendingCorpseUse {
    /// Индекс идущего бойца в [`GameScene::bodies`] (как [`ActiveMovement::index`]).
    pub(in crate::level::scene) actor: usize,
    /// Клетка трупа — подход ведёт НА неё: запись сущности стёрта (`sub_51F590`), клетка проходима, волна доходит до самого трупа.
    pub(in crate::level::scene) goal_hex: usize,
    /// Позиция трупа (узла показа, `sub_546990`) — центр будущей полки.
    pub(in crate::level::scene) center: [f32; 3],
}

/// Окно полки трупа — порт-состояние того, что у оригинала живёт в subject'е формы (`ShopFormImp+16`, `sub_587FB0`): полка земли (`UsualGroundItor`, `sub_569660`) центрируется на ТРУПЕ, а не на выделенном бойце, радиусом 2.0 (`0x40000000` — та же константа, что у Z-полки; 5.0 из `sub_572110` — радиус `RadiusHeroScroller`, не полки).
pub(in crate::level::scene) struct CorpseShelf {
    /// Позиция трупа (узла показа) — центр круга полки.
    pub(in crate::level::scene) center: [f32; 3],
}

/// Окно-хранилище — порт синглтона `StoreBoxGround2` (`dword_710C3C`): рабочая копия полки одного контейнера. Заводится хвостом вскрытия (`sub_5729A0`); остаток возвращается в [`crate::logic::container_shelves`] при следующем вскрытии, закрытии экрана и сохранении; пока жив, нижняя полка листа персонажа показывает его, а не пол.
pub(in crate::level::scene) struct StoreBoxState {
    /// Ключ полки в менеджере ([`crate::logic::container_shelves::key`]): карта и имя.
    pub(in crate::level::scene) key: String,
    /// Имя контейнера — ключ, которым его звал [`PendingApproaches::object`].
    pub(in crate::level::scene) name: String,
    /// Вещи полки в порядке набора: взятое уходит, остаток здесь.
    pub(in crate::level::scene) items: Vec<carried::Carried>,
}

/// Общие входы шагов [`GameScene::apply_object_use`]: имя, актёр и заёмы таблиц уровня, неизменные за вызов.
struct ObjectUseCtx<'a> {
    name: &'a str,
    actor_number: usize,
    actor_name: &'a str,
    level_name: &'a str,
    use_label: Option<&'a str>,
    strings: &'a crate::data::str_res::StringTable,
    item_sets: &'a ItemSets,
    item_tables: &'a ItemTables,
    thresholds: &'a crate::logic::experience::LevelThresholds,
    now: f32,
    voices: &'a UseVoices,
}

/// Реплики действующего за одно использование; пишут шаги, шлёт [`GameScene::apply_object_use`].
#[derive(Default)]
struct UseVoices {
    /// Код гейта `sub_566F50`: `0x30` отказ, `0x31` открыл.
    open: std::cell::Cell<Option<EntityEvent>>,
    /// Узел опыта поднял уровень.
    levelled_up: std::cell::Cell<bool>,
}

/// Исход гейта использования для успешного использования.
struct UsePermit {
    posted: Vec<String>,
    verdict: doors::UseVerdict,
    use_key: Option<String>,
}

/// Итог переключения створки: новое состояние и окно движения.
struct DoorToggled {
    open: bool,
    move_seconds: f32,
}
