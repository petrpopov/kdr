//! Тактика: клик по карте, приказ на движение, поворот.

use crate::level::scene::*;

impl GameScene {
    /// `over_ui` больше не литерал `false`: HUD есть, и ответ [`Self::cursor_over_ui`] питает цепочку — клик над интерфейсом разрешается в [`CursorManager::Menu`], который ничего не делает, вместо хода тела на гекс за панелью.
    /// Метод больше НЕ выбирает менеджер: `mgr->onClick` (слот 1) у оригинала вызывается из `sub_570DA0` уже над выбранным менеджером — выбор кадровый, он в [`Self::refresh_cursor_manager`]. Здесь остался диспетчер по [`CursorState::manager`], иначе картинка курсора и действие клика считались бы по двум копиям цепочки и разошлись бы.
    pub(in crate::level::scene) fn handle_tactical_click(&mut self) {
        // YOLO «приказы нескольким бойцам»: выбор бойца проходит поверх идущих ходьб; что дальше — решает менеджер ниже ([`Self::selection_input_locked`]; выключено — то же, что [`Self::player_input_locked`]).
        if self.selection_input_locked() {
            // Диагностика «молчаливых выходов» (баг lift): клик не дошёл до менеджеров.
            eprintln!(
                "kdrport level {}: tactical click REFUSED: player_input_locked \
                 (activity_in_flight={}, player_side_has_the_turn={}){}",
                self.level.name,
                self.activity_in_flight(),
                self.player_side_has_the_turn(),
                // Свой ход, а ввод заперт активностью — что именно держит (консоль `unstick` снимет).
                if self.activity_in_flight() && self.player_side_has_the_turn() {
                    format!(" | {}", self.stall_snapshot())
                } else {
                    String::new()
                }
            );
            return;
        }
        // YOLO «подвинуть» (E5): пока зажата клавиша режима, щелчок -- только сдвиг (ходьбу и прочие менеджеры не запускает). Выключено -- `push_mode_on` ложно, ветки нет.
        if self.input.push_held {
            self.refresh_cursor_pick_if_dirty();
            if self.push_mode_on() {
                self.push_ally_at_cursor();
                return;
            }
        }
        // Страховка того же вида, что у `Self::refresh_cursor_pick_if_dirty` для пика: мышь могла сдвинуться после последнего кадра, и менеджер кадра посчитан для прежней точки. Пересчёт идёт ТЕМ ЖЕ методом, а не второй копией цепочки.
        if self.cursor.pick_dirty {
            let (width, height) = self.ui_canvas_i32();
            self.refresh_cursor_manager(width, height);
        }
        // Диагностика «молчаливых выходов» (баг lift): что кадровая цепочка выбрала на клик.
        eprintln!(
            "kdrport level {}: tactical click: manager={:?} pick={:?} selected={:?}",
            self.level.name, self.cursor.manager, self.cursor.pick, self.world.selected
        );
        // YOLO «приказы нескольким бойцам»: поверх идущих ходьб доступны только выбор, ходьба и выстрел; прочие менеджеры ждут, как у оригинала. Выключено — проверка уже пройдена выше, ветка не срабатывает.
        let order_locked = match self.cursor.manager {
            CursorManager::Menu | CursorManager::Null | CursorManager::Select => false,
            CursorManager::Move | CursorManager::Attack => self.move_or_shot_order_locked(),
            _ => self.player_input_locked(),
        };
        if order_locked {
            eprintln!(
                "kdrport level {}: tactical click REFUSED for manager {:?}: an order is still in flight \
                 (YOLO concurrent_orders)",
                self.level.name, self.cursor.manager
            );
            return;
        }
        match self.cursor.manager {
            CursorManager::Menu | CursorManager::Null => {}
            CursorManager::Hack => {
                self.hack_at_cursor();
            }
            CursorManager::Select => {
                // `sub_5692D0` → `sub_56B0E0(target, 1)`. Нет тела под курсором (голый гекс, пустота): `Select` покрывает и «ещё ничего не выбрано, курсор над пустотой», где кликать не по чему.
                if let Some(Pick::Body { id, .. }) = self.cursor.pick {
                    // YOLO «группа отряда»: Shift+щелчок по своему бойцу — в группу или из неё.
                    if !self.shift_click_squad_body(id as usize) {
                        self.try_select_by_player(id as usize);
                    }
                }
            }
            CursorManager::Use => {
                // `sub_569380` наполняет ОДИН `EntityUseManager` (`sub_56AE20`) и для двери, и для торговца; разводит их уже `Accept` конкретной сущности. Поэтому сначала пробуется ТЕЛО ([`Self::start_use_approach`], `Entity::Accept` → `sub_5723F0` для NPC либо `sub_572110` для торговца), и только если его под курсором нет — объектная ветка (`sub_567E20` → `UseActivity` → `Entity::Toggle`).
                // Порядок именно такой: клетка торговца может нести и `use`-объект, а `sub_5AFC70` (слот 2 `TraderEntity`) отвечает за ТЕЛО, до которого объектный менеджер не доходит.
                // Трупа здесь нет: запись сущности стёрта смертью (`sub_51F590`), луч курсора `sub_55D980` его не ловит, а `device->entity()` (`0x569740`) отдал бы нуль — клик Use-менеджера (`sub_569380`) по трупу ничего не открывает {ДИЗ}. Добыча берётся из полки земли `S_GROUND` вокруг стоящего бойца.
                if !self.start_use_approach_at_cursor() {
                    self.use_object_at_cursor();
                }
            }
            CursorManager::Attack => {
                // `test` (`sub_561730` → `sub_571250`) отказал по предмету в руке: `sub_570DA0` обнуляет менеджер, `sub_568EB0` не зовётся — ни приказа (код `0x2A`, реплика), ни выстрела.
                if let Some(refusal) = self.attack_item_refusal() {
                    eprintln!(
                        "kdrport level {}: attack click REFUSED by the cursor test: {refusal:?}",
                        self.level.name
                    );
                    return;
                }
                // `sub_568EB0`. Сам выстрел уже подключён к клавише `X`; Ctrl-клик — собственный триггер оригинала для той же активности.
                self.announce_attack_order();
                self.fire_at_cursor();
            }
            CursorManager::Treatment => {
                // `sub_569350`. Оригинал лечит тело ПОД КУРСОРОМ, `Self::use_medikit` порта — тело по индексу, поэтому аргумент — тело курсора: так Ctrl-клик по союзнику отличается от `K` «лечить себя».
                if let Some(Pick::Body { id, .. }) = self.cursor.pick {
                    let patient = id as usize;
                    // Лекарь — выделенное тело (заряд/МП его), пациент — под курсором (ОЗ его). Без выделения — самолечение пациента.
                    let healer = self.world.selected.unwrap_or(patient);
                    // Подход к пациенту, гейты и лечение — [`Self::treat_order`] (`TreatmentManager`, `sub_56AE20`).
                    self.treat_order(healer, patient);
                }
            }
            CursorManager::Move => {
                // YOLO «группа отряда»: щелчок по полу при группе — групповой приказ.
                if !self.world.group.is_empty() && self.squad_group_on() {
                    if let Some(target) = self.cursor_target_hex() {
                        self.order_group_to_hex(target);
                    }
                    return;
                }
                // Приказ идти наполняет `EntityMoveManager` (`sub_56BB00`), и ТАМ же живёт «нет водителя»: машина без водителя ОБНУЛЯЕТ сущность менеджера (`{ДИЗ 0x56BBC5: mov [esi+4], 0}`), и слот 1 исполнения (`sub_568480`: `this+20 == 0` → return 0) хода не делает.
                if self.warn_if_the_move_order_has_no_driver() {
                    return;
                }
                self.start_move_to_cursor();
                // Хвост `sub_56BB00` `{ДИЗ 0x56BD28..0x56BD36: sub_518BA0([this+0x14], 0x28, 0)}` — код `40` «принял приказ идти» сущности менеджера, ПОСЛЕ наполнения (даже если путь не построился); при отказе «нет водителя» поле уже ноль, кода нет.
                if let Some(selected) = self.world.selected {
                    self.dispatch_entity_event(selected, EntityEvent::from_raw(40), EventArg::None);
                }
            }
            // Остальные пять менеджеров разрешаются верно, но им пока нечего исполнять; каждый пробел назван, а не молчалив, и называет, чего ждёт.
            CursorManager::Rotate => {
                // ≙ `sub_5691D0`: Shift+клик наполняет `EntityRotateManager` (выделенная сущность + мировая точка курсора), машина состояний `sub_56AE20` → `sub_568800` исполняет `sub_5ADFC0(сущность, угол, цена, 0x8187)` — разворот на месте к точке курсора со списанием МП.
                self.rotate_to_cursor();
            }
            CursorManager::Swap => {
                // `sub_569320`: два тела меняются гексами; нужен ход двух тел, который единственный `ActiveMovement` порта выразить не может. «Ещё не подключён» — состояние сборки, а не игровое событие: только stderr ([`Self::tech_note`]).
                self.tech_note("обмен местами ещё не подключён");
            }
            CursorManager::Landing => {
                // ≙ `sub_569020`: сидящий в машине выделенный боец кликает «выйти здесь» (`sub_56AE20` → активность `sub_5AD740`). Селектор отдаёт `Landing` только сидящему (`visit_human`, `in_vehicle`), поэтому без носителя — тихий выход.
                self.alight_at_cursor();
            }
            CursorManager::Shipment => {
                // ≙ `sub_5692F0`: клик при `Shipment`-курсоре — пойти к машине, повернуться и сесть (`HumanShipmentManager` → `ShipmentActivity` → `UsualCrewStrategy::board`).
                self.board_at_cursor();
            }
            CursorManager::Debug => {
                // Менеджер `sub_561A90`. `sub_56ED30` этот индекс не отдаёт никогда (см. док модуля), так что попадание сюда — дефект цепочки, не клика.
                eprintln!(
                    "kdrport level {}: DebugCursorMgr resolved -- the selector cannot produce it",
                    self.level.name
                );
            }
        }
    }

    /// Shift+клик по земле — разворот выделенного на месте к точке курсора. Цепочка оригинала: клик `sub_5691D0` копирует в статический `EntityRotateManager` дельту «курсор − тело» (её пишет тест `sub_563D70`: `device->hex` даёт мировую точку) и выделенную сущность, `sub_56AE20` пускает машину «подойти → повернуться → сделать»: у поворота слот 4 отвечает «подход не нужен», слот 5 «нужен поворот» = (сущность есть), слот 3 `sub_568800` исполняет `sub_5ADFC0(сущность, atan2(dx, -dy), sub_527760(...), 0x8187)` — `RotateActivity` с битом 0 = списание МП ({ДИЗ 0x568800..0x568852}; цена = ceil(|дельта курса| / порог), та же формула, что [`crate::logic::movepoints::turn_cost`]).
    /// Гейты теста `sub_563D70` на клике: нет выделенного или мировой точки под курсором (`device->hex`) — тихий отказ; цена больше МП при включённом учёте (`!sub_5C3800()`) — сообщение `gf_no_mps`, разворота нет. «Сидит в технике» (`gf_in_crew`) у порта недостижим: селектор отдаёт `Rotate` только стоящему человеку ([`Self::cursor_selection`]).
    pub(in crate::level::scene) fn rotate_to_cursor(&mut self) {
        let Some(index) = self.world.selected else {
            return;
        };
        // `device->hex` оригинала: мировая точка существует только под курсором на земле ([`Pick::Hex`]); над телом трасса гекс не отдаёт — как у оригинала.
        let Some(Pick::Hex { point, .. }) = self.cursor.pick else {
            return;
        };
        let Some(placement) = self.try_body(index) else {
            return;
        };
        let delta = glam::Vec2::new(
            point[0] - placement.position[0],
            point[1] - placement.position[1],
        );
        // Дельта короче эпсилона: угол не отвечаем — конвенция [`crate::logic::facing`] на нулевую дельту отвечает бессмысленным `pi`, прежний курс сохраняем.
        if delta.length_squared() < 1e-6 {
            return;
        }
        let wanted = crate::logic::facing::facing_from_heading(delta);
        let Some(unit_inv) = self.level.unit_inv else {
            return;
        };
        // Нет `unit_inv.txt` — нет порога и цены: разворот молча бесплатен, как в [`Self::queue_rotation`].
        let mp_reserve =
            movepoints::turn_cost(placement.facing_degrees.to_radians(), wanted, &unit_inv);
        // Гейт МП из `sub_563D70`: `цена > МП && !sub_5C3800()` — вне боя разворот бесплатен.
        if self.world.combat.current {
            let affordable = placement
                .current_mp
                .is_none_or(|mp| i64::from(mp) >= i64::from(mp_reserve));
            if !affordable {
                let message = self.level.strings.get("gf_no_mps").to_owned();
                self.post_message(&message);
                return;
            }
        }
        self.queue_rotation(index, wanted, crate::logic::activity::MASK_ROTATE_CLICK);
    }

    /// Начинает ходьбу [`World::selected`] по маршруту, который слой `path` в [`Self::grid_overlay_layers`] уже превьюит, к [`Self::cursor_target_hex`] — построение ходока `sub_44E1C0`, воспроизведённое [`crate::logic::movement::MovingBody::start`]. [`PassField`] считается заново (не берётся из [`GridOverlay::anchored`]): клик может прийти до первого `render`, а оверлей может быть выключен.
    /// Тихий (диагностируемый, не паникующий) no-op, когда идти нечему: нет выбора, сетки или гекса курсора; тело уже на целевом гексе; цель недостижима; у тела нет снимка [`PopulationPlacement::movement`](crate::logic::placement::PopulationPlacement::movement)/[`PopulationPlacement::walk_speed`](crate::logic::placement::PopulationPlacement::walk_speed) (машина/торговец, нет `unit_inv.txt` или вид без измеримого клипа `Walk`); доступный бюджет ([`crate::logic::movepoints::hex_budget`]) — ноль гексов (не хватает MP на один гекс или тело перегружено — то и другое отказывает на гейте первого шага `sub_5BB8B0` и в бою, и вне его, [`crate::logic::movement::MovingBody::start`]).
    /// Ходьбы пер-тельные; заказ НЕ трогает чужие ходьбы. ПОВТОРНЫЙ заказ телу с живой ходьбой заменяет её, заказ поверх СКРИПТОВОЙ ходьбы того же тела — отказ (лэтч `RealEntity+596`, [`Self::start_move_along`]).
    pub(in crate::level::scene) fn start_move_to_cursor(&mut self) {
        // Второй клик посреди ходьбы: `sub_569F30` не пускает его ни к какому менеджеру ([`Self::player_input_locked`]); без этой строки порт перестраивал маршрут от гекса, где началась ПРЕРВАННАЯ ходьба, и брал плату повторно. YOLO «приказы нескольким бойцам» ослабляет проверку для ДРУГОГО, свободного бойца ([`Self::move_or_shot_order_locked`]).
        if self.move_or_shot_order_locked() {
            // Диагностика «молчаливых выходов» (баг lift: приказ движения умирает без лога): метод зовётся ТОЛЬКО на клик, строка не спамит.
            eprintln!(
                "kdrport level {}: move order REFUSED: player_input_locked (activity_in_flight={}, \
                 player_side_has_the_turn={})",
                self.level.name,
                self.activity_in_flight(),
                self.player_side_has_the_turn()
            );
            return;
        }
        let Some(index) = self.world.selected else {
            eprintln!(
                "kdrport level {}: move order REFUSED: nothing is selected",
                self.level.name
            );
            return;
        };
        if self.world.sealed_grid.is_none() {
            eprintln!(
                "kdrport level {}: move order REFUSED for body #{index}: no sealed grid",
                self.level.name
            );
            return;
        }
        let Some(target_hex) = self.cursor_target_hex().or_else(|| {
            // «Зайти на платформу лифта»: клик по Named-объекту с `walkable = true` приходит БЕЗ гекса (у [`Pick::Named`] его нет по устройству пика). Гекс берётся от ТОЧКИ попадания луча — клетка, на которую игрок кликнул глазами (та же проекция, что у [`Self::object_hex`]); без добора заход на платформу отказывался бы «cursor pick is not a hex».
            let point = self
                .cursor
                .pick
                .as_ref()
                .map(crate::logic::pick::Pick::point)?;
            let (gx, gy) = crate::logic::hex::world_to_hex_coords(point[0], point[1]);
            self.world
                .grid
                .as_ref()?
                .index(usize::try_from(gx).ok()?, usize::try_from(gy).ok()?)
        }) else {
            // Главный подозреваемый бага lift: пик под курсором не даёт гекс — например, конвейер курсора после перехода уровня отдаёт Pick::Body или ничего.
            eprintln!(
                "kdrport level {}: move order REFUSED for body #{index}: cursor pick is not a hex \
                 ({:?})",
                self.level.name, self.cursor.pick
            );
            return;
        };
        self.order_player_move(index, target_hex);
    }

    /// Остаток клика-ходьбы после того, как цель известна: путь, занятость, запуск. Тот же заказ ставит и довод недошедшего ([`Self::bring_walker`]): `sub_568070` наполняет ТОТ ЖЕ `EntityMoveManager` (`sub_56BB00`) с целью из таблицы, и слот 1 `sub_568480` строит путь заново от того места, где тело стоит сейчас. `true` -- ходьба пошла.
    /// {ДИЗ `sub_568480`}: если слово менеджера несёт бит 1 (клик и довод) и построенный путь ДЛИННЕЕ запаса тела (`sub_581A90`, слот 3 стратегии движения), в слово добавляется бит 4, и по концу действия слот 4 (`sub_56DAC0`) запишет тело в таблицу недошедших ([`Self::finish_walker_order`]). Запас спрашивается ДО запуска, длина берётся до обрезки полосой корпуса: у оригинала полосу режет активность, а не вычислитель пути.
    pub(in crate::level::scene) fn order_player_move(
        &mut self,
        index: usize,
        target_hex: usize,
    ) -> bool {
        // YOLO «группа отряда»: одиночный приказ выводит тело из ходоков группового приказа (двойной щелчок и остановка группы его больше не касаются); в составе приказа оно остаётся — его клетку и путь ходоки группы по-прежнему обходят при остановке ([`Self::group_cell_taken`]).
        self.movement
            .group_walkers
            .retain(|&walker| walker != index);
        self.order_player_move_ignoring(index, target_hex, &[])
    }

    /// Путь, которым [`Self::order_player_move_ignoring`] поведёт тело `index` к `target_hex`: ходоковая занятость, резерв чужих идущих путей, тела `ignore` не занимают. `None` — недостижимо (или тела/сетки нет); путь — порядком движения, без клетки старта.
    #[must_use]
    pub(in crate::level::scene) fn player_route_ignoring(
        &self,
        index: usize,
        target_hex: usize,
        ignore: &[usize],
    ) -> Option<Vec<usize>> {
        self.player_route_avoiding(index, target_hex, ignore, &[])
    }

    /// [`Self::player_route_ignoring`], у которого клетки `avoid` заняты (YOLO «группа отряда»: клетки товарищей, которые путь обходит, если обход недлинный, — [`Self::plan_group_orders_to`]). Клетка старта и `target_hex` не блокируются никогда.
    #[must_use]
    pub(in crate::level::scene) fn player_route_avoiding(
        &self,
        index: usize,
        target_hex: usize,
        ignore: &[usize],
        avoid: &[usize],
    ) -> Option<Vec<usize>> {
        let sealed = self.world.sealed_grid.as_ref()?;
        let placement = self.try_body(index)?;
        let mut occupancy = self.walker_occupancy(index, placement);
        // YOLO «приказы нескольким бойцам»: чужие идущие пути заняты (выключено — ничего).
        self.reserve_concurrent_routes(index, ignore, &mut occupancy);
        // YOLO «группа отряда»: свои стоя не занимают.
        for slot in occupancy.iter_mut() {
            if slot.is_some_and(|owner| ignore.contains(&(owner as usize))) {
                *slot = None;
            }
        }
        // {ВЫВ решение порта}: обходимые клетки — «заняты» безымянным телом (волне важно лишь «занято»).
        for &hex in avoid {
            if hex != placement.hex && hex != target_hex {
                if let Some(slot) = occupancy.get_mut(hex) {
                    *slot = Some(u32::MAX);
                }
            }
        }
        let field = self.walker_pass_field(index, sealed, placement.hex, &occupancy);
        field.path_to(sealed, target_hex)
    }

    /// [`Self::order_player_move`], у которого тела `ignore` (члены группы) не занимают клеток ни стоя, ни путями ([`Self::reserve_concurrent_routes`]): группа проходит сквозь своих, различаются только конечные клетки (YOLO «группа отряда», {ВЫВ решение порта}).
    pub(in crate::level::scene) fn order_player_move_ignoring(
        &mut self,
        index: usize,
        target_hex: usize,
        ignore: &[usize],
    ) -> bool {
        if self.world.sealed_grid.is_none() {
            eprintln!(
                "kdrport level {}: move order REFUSED for body #{index}: no sealed grid",
                self.level.name
            );
            return false;
        }
        let Some(placement) = self.try_body(index) else {
            eprintln!(
                "kdrport level {}: move order REFUSED: selected body #{index} is not on the map",
                self.level.name
            );
            return false;
        };
        let start_hex = placement.hex;
        if start_hex == target_hex {
            eprintln!(
                "kdrport level {}: move order REFUSED for body #{index}: cursor is on its own hex \
                 {start_hex}",
                self.level.name
            );
            return false;
        }
        // Снимок движения и скорость клипа проверяются (и диагностируются) в `Self::start_move_along`, который и строит ходока. Занятость — ходоковая ([`Self::walker_occupancy`]): СОБСТВЕННЫЙ габарит ходока себя не блокирует (волна должна выйти из центра footprint), ЧУЖИЕ тела для техники блокируют ЦЕЛЫМ sweep'ом габарита (`sub_55AD30` → `sub_55C3F0`, 1/3/5 клеток): поле проходимости оригинала строит отдельный визитор, которому передаётся сама сущность (`sub_55D4C0` → `sub_55A3D0`); детали не разобраны. Пешеход (`rings == 0`) получает ПОЛНУЮ одинарную занятость — пеший поток блокирует и враждебные клетки (правило «давить врагов» корпусное, [`Self::walker_occupancy`]).
        let Some(path) = self.player_route_ignoring(index, target_hex, ignore) else {
            eprintln!(
                "kdrport level {}: body #{index}: hex {target_hex} is unreachable from hex {start_hex}",
                self.level.name
            );
            return false;
        };
        self.order_player_move_on_route(index, target_hex, &path)
    }

    /// Хвост [`Self::order_player_move_ignoring`] по уже построенному пути `path` (порядком движения, без клетки старта, последняя — `target_hex`): снимок отмены, запуск ходьбы, запись недошедшего. Групповой приказ зовёт его прямо с путём, выбранным при раздаче ([`Self::plan_group_orders_to`]).
    pub(in crate::level::scene) fn order_player_move_on_route(
        &mut self,
        index: usize,
        target_hex: usize,
        path: &[usize],
    ) -> bool {
        let Some(start_hex) = self.try_body(index).map(|placement| placement.hex) else {
            return false;
        };
        if path.is_empty() {
            eprintln!(
                "kdrport level {}: move order REFUSED for body #{index}: the wave returned an empty \
                 route to hex {target_hex}",
                self.level.name
            );
            return false;
        }
        let route_hexes = path.len();
        let budget = self.walk_budget_hexes(index);
        eprintln!(
            "kdrport level {}: move order ACCEPTED for body #{index}: {} hexes, {} -> {target_hex}",
            self.level.name,
            path.len(),
            start_hex
        );
        // `sub_568480` = `EntityMoveManager` слот 1, обработчик ЭТОГО клика: `sub_5AD870(entity, path, 0x8FBB)` @ `0x568426`/`0x5685EA` {ДИЗ}. Слово несёт `0x10`, поэтому собственный приказ игрока — тот, что зажигает маршрут.
        // YOLO «отмена хода» (E4): снимок ДО запуска (запуск стирает запись недошедшего и пишет живой баланс). Выключено -- `None`, ничего не запоминается.
        let undo = self.snapshot_for_undo(index);
        let started = self.start_move_along(index, path, activity::MASK_MOVE_PLAYER);
        if let Some(undo) = undo.filter(|_| started) {
            self.push_move_undo(undo);
        }
        self.note_player_walk_order(
            index,
            target_hex,
            started && walkers::route_outruns_budget(route_hexes, budget),
        );
        started
    }

    /// ТЕЛО под курсором, если оно есть: половина `sub_569380`, отвечающая на «а это вообще сущность?». Проверки «торговец ли» здесь нет, и это не упрощение: у оригинала клик наполняет ОДИН `EntityUseManager` (`sub_56AE20`) чем угодно, а торговца от прочих отличает `Accept` по прибытии: `TraderEntity` уходит в слот 2 визитора (`sub_572110`), остальные — в слоты 1/3 (`sub_5723F0`). Фильтр по [`Body::stock`] проваливал клик по обычному NPC в объектную ветку, и `on_talk(X)` не поднимался ни разу.
    /// `None`, когда под курсором не тело, тело уже вне игры или тот самый боец, которым играют (гейт 2; до сюда он не доходит — [`crate::logic::cursor_manager::visit_human`] отдаёт на себе `Null`, а не `Use`, — но проверка стоит там же, где у оригинала).
    #[must_use]
    pub(in crate::level::scene) fn body_at_cursor(&self) -> Option<usize> {
        let Some(Pick::Body { id, .. }) = self.cursor.pick else {
            return None;
        };
        let index = id as usize;
        if self.world.selected == Some(index) || self.is_gone(index) {
            return None;
        }
        // «Номер в пределах списка» стало «за номером есть тело».
        self.try_body(index).is_some().then_some(index)
    }

    /// Левый клик по ТЕЛУ: вход во весь тракт «использовать»:
    ///
    /// ```text
    /// ЛКМ → UseCursorMgr::onClick (sub_569380) → EntityUseManager (sub_56AE20)
    ///   → путь до цели, ПЕРЕМЕЩЕНИЕ бойца (sub_5683A0 → sub_5AD870)
    ///   → по завершении подхода: слот 6 sub_56FD70 → Entity::Accept
    ///        обычный NPC   → визитор слот 1/3 = sub_5723F0 → событие 7 и ВСЁ
    ///        TraderEntity  → визитор слот 2   = sub_572110 → событие 7, затем гейты, затем экран
    /// ```
    ///
    /// Экран/разговор начинается не в момент клика, а когда боец сам дойдёт; здесь запускается
    /// только подход, остальное — [`Self::finish_use_approach`]. Раньше сюда попадали только
    /// торговцы: обычный NPC уходил в объектную ветку, `on_talk(X)` не поднимался ни разу, а на нём
    /// весь сюжет ({ДАН} 125 `on_talk` против 536 `say`). Оба конца — один `EntityUseManager`,
    /// разводит `Accept` сущности по прибытии. Гейты по порядку: 1) выбран боец
    /// ([`crate::logic::cursor_manager::select_manager`]: без выделения курсор `Select`); 2) цель ≠
    /// боец ([`Self::body_at_cursor`]); 3) достижимость (`AccessibilityCalcer`, `sub_52CBC0`; здесь
    /// [`crate::logic::path::PassField`], отказ `gf_out_of_rng`); 4) подход завершён
    /// ([`Self::advance_active_movement`] → [`Self::finish_use_approach`]); 5) `sub_5C2060()` —
    /// очередь актов не пуста: торговля не открывается; 6) отношения `sub_5767A0`
    /// ([`Self::finish_use_approach`], отказ `gf_cant_trade`).
    /// ⚠️ Гейт 3 — достижимость и путь, не радиус: до собеседника на другом конце карты дойти
    /// можно. Радиус `5.0` ([`crate::logic::trade::HERO_SCROLLER_RADIUS`]) — другая величина, уже
    /// НА экране торговли. ОТСТУПЛЕНИЕ: подсказка гейта 3 красная (`0xFF0000`), у порта общая лента
    /// без цвета ([`Self::post_message`]). `true` — клик СЪЕДЕН веткой (включая отказ гейта 3).
    pub(in crate::level::scene) fn start_use_approach_at_cursor(&mut self) -> bool {
        self.refresh_cursor_pick_if_dirty();
        let Some(target) = self.body_at_cursor() else {
            return false;
        };
        self.start_use_approach(target)
    }

    /// Клик курсором атаки: код `0x2A` выделенному ({ДИЗ 0x56BDF0} хвост `sub_56BD50`). `sub_568EB0` зовёт его ТОЛЬКО когда активного метательного предмета нет (`sub_516A10(inv, 772) == 0`; с гранатой в руке строится бросок, и реплики приказа нет), и шлёт безусловно по исходу выстрела — отказ фабрики (`sub_5AE2E0`) приходит позже.
    pub(in crate::level::scene) fn announce_attack_order(&mut self) {
        let Some(selected) = self.world.selected else {
            return;
        };
        let throws = self
            .try_body(selected)
            .and_then(Self::throw_item_slot_of)
            .is_some();
        if !throws {
            self.dispatch_entity_event(selected, EntityEvent::ATTACK_ORDERED, EventArg::None);
        }
    }

    /// «Нет водителя» внутри `sub_56BB00` — наполнения `EntityMoveManager`, НЕ обработчик щелчка по
    /// машине: оба вызывающих кладут в `ecx` менеджер хода (`[ДИЗ 0x569139: mov dword ptr
    /// [0x710d8c], 0x693ca0]`, `{ДИЗ 0x569166: mov ecx, 0x710d8c; 0x56916B: call 0x56bb00}`),
    /// первый аргумент — ВЫДЕЛЕННАЯ сущность (`[ДИЗ 0x569120: mov edi, [eax + 0x30]]`,
    /// `GameForm+0x30`); поэтому ветка на менеджере хода — том же, что у порта ведёт в
    /// [`Self::start_move_to_cursor`].
    ///
    /// ```text
    /// 0x56bb6d  call [eax+0x1c]                ; слот 7 -- привести к МАШИНЕ; ноль -> ветки нет
    /// 0x56bb83  call 0x517300 / jne 0x56bd21   ; РОБОТ -- эта ветка не его
    /// 0x56bbd5  call 0x517340 / je  0x56bd21   ; ...только «это техника»
    /// 0x56bbeb  call 0x516360 / jne 0x56bd21   ; ...и только когда за рулём НИКОГО
    /// 0x56bbf8  push 0x3b0000 / push 4 / push 0x100   ; обход отряда, любое положение
    /// 0x56bc44  call 0x515ee0 / test eax,eax / je     ; чей носитель...
    /// 0x56bc4f  call 0x59c750  (дважды) / cmp esi,eax ; ...по НОМЕРУ равен этой машине
    /// 0x56bc72  push 0x33 / call 0x518ba0             ; ему -- оповещение 0x33
    /// 0x56bc79  ... push 0x693cbc ...                 ; и сообщение по ключу gf_no_driver
    /// ```
    ///
    /// `sub_516360` — слот 8 «кто за рулём»: копия `sub_515EF0` со сдвигом на слот (`[ДИЗ 0x516362:
    /// mov ecx, [edx+0x48]]` стратегия экипажа, `[ДИЗ 0x51636E: call dword ptr [eax + 0x20]]` →
    /// `UsualCrewStrategy` `sub_5816E0`, водитель); у порта [`Body::driver`]. Сообщение
    /// показывается В ОБОИХ случаях (нашёлся сидящий или обход пуст): после `call 0x518ba0`
    /// управление падает на `0x56BC79`, куда прыгает и `je` исчерпанного обхода. `%s` строки —
    /// имя МАШИНЫ (`{ДИЗ 0x56BCB4..0x56BCD6}`: `sub_52B5B0(sub_5B23E0(машина))` → `sub_492000`).
    /// Ход ОТМЕНЯЕТСЯ: до сообщения менеджер обнуляет свою сущность (`{ДИЗ 0x56BBB8..0x56BBC5}`),
    /// исполнение (`sub_568480`) без неё ничего не делает, код `0x28` хвоста тоже не уходит.
    /// `true` — приказ снят. Не-техника не-робот снимается молча (`{ДИЗ 0x56BBA0: je 0x56BBB8}`, затем `0x56BBDC: je 0x56BD21`).
    pub(in crate::level::scene) fn warn_if_the_move_order_has_no_driver(&mut self) -> bool {
        // `{ДИЗ 0x569120}` — ВЫДЕЛЕННАЯ сущность, а не цель курсора.
        let Some(selected) = self.world.selected else {
            return false;
        };
        // `[ДИЗ 0x56BB6D: call dword ptr [eax + 0x1c]]` — слот 7 «привести к машине»: у человека и торговца отвечает нулём, ветка отпадает.
        let is_vehicle = self
            .world
            .entities
            .entry(selected)
            .is_some_and(|entry| entry.word().kind() == registry::KIND_VEHICLE);
        if !is_vehicle {
            return false;
        }
        let Some(placement) = self.try_body(selected) else {
            return false;
        };
        // `sub_517300` робот — не сюда; `sub_517340` — только «это техника». ⚠️ Оба предиката читают ОДНО поле `прототип+0x34` (`== 1` и `== 0`) и исключают друг друга по построению, первый у оригинала избыточен; перенесён буквально, мутацией не проверяется: снять его так, чтобы поведение изменилось, нельзя.
        if placement.is_robot {
            return false;
        }
        if !placement.is_tech {
            return true;
        }
        let vehicle_name = if placement.display_name.trim().is_empty() {
            placement.sys_name.clone()
        } else {
            placement.display_name.clone()
        };
        // `sub_516360` = слот 8: за рулём кто-то есть — молчим.
        if self.driver_of(selected).is_some() {
            return false;
        }
        // `{ДИЗ 0x56BBF8}` — обход отряда ЛЮБОГО положения: сидящий в машине боец лежит под третьей маской `0x20000`, стоящий рядом — под `0x10000`, оба сюда попадают.
        let aboard = self
            .world
            .entities
            .walk(
                registry::KIND_PEOPLE,
                u32::from(registry::TEAM_PLAYER_SQUAD),
                registry::ANY_PLACE,
            )
            .find(|(_, entry)| entry.payload().carrier() == Some(selected))
            .map(|(number, _)| number);
        if let Some(passenger) = aboard {
            self.dispatch_entity_event(passenger, EntityEvent::ENTRY_FAILED, EventArg::None);
        }
        let line = crate::data::str_res::format1(
            self.level.strings.get(carrier::NO_DRIVER_KEY),
            &vehicle_name,
        );
        self.post_message(line);
        true
    }
}
