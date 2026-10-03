//! Тактика: клик по карте, приказ на движение, поворот.

use crate::level::scene::*;

impl GameScene {
    /// M8 block 4 CLOSED THE LITERAL. `over_ui` used to be a hardcoded `false` with a note
    /// saying "the moment a HUD exists, whatever tells `on_event` a click landed on it must feed
    /// this argument instead of the literal". The HUD exists, and
    /// [`Self::cursor_over_ui`]'s answer is what feeds the chain — a click over the interface
    /// resolves [`CursorManager::Menu`], which does nothing, instead of walking the body to a hex
    /// hidden behind the panel.
    ///
    /// **Блок B: этот метод больше НЕ выбирает менеджер.** `mgr->onClick` (слот 1) в оригинале
    /// вызывается из `sub_570DA0` уже над выбранным менеджером — выбор кадровый и живёт в
    /// [`Self::refresh_cursor_manager`]. Здесь остался ровно диспетчер по
    /// [`Self::cursor_manager`], иначе картинка курсора и действие клика считались бы по двум
    /// разным копиям цепочки и разошлись бы.
    pub(in crate::level::scene) fn handle_tactical_click(&mut self) {
        if self.player_input_locked() {
            // Диагностика «молчаливых выходов» (баг lift): клик не дошёл до менеджеров.
            eprintln!(
                "kdr level {}: tactical click REFUSED: player_input_locked \
                 (activity_in_flight={}, player_side_has_the_turn={})",
                self.level_name,
                self.activity_in_flight(),
                self.player_side_has_the_turn()
            );
            return;
        }
        // Сеть безопасности того же вида, что `Self::refresh_cursor_pick_if_dirty` уже была для
        // пика: мышь могла сдвинуться после последнего кадра, и тогда менеджер кадра посчитан для
        // прежней точки. Пересчёт идёт ТЕМ ЖЕ методом, а не второй копией цепочки.
        if self.cursor_pick_dirty {
            let (width, height) = self.ui_canvas_i32();
            self.refresh_cursor_manager(width, height);
        }
        // Диагностика «молчаливых выходов» (баг lift): что кадровая цепочка выбрала на клик.
        eprintln!(
            "kdr level {}: tactical click: manager={:?} pick={:?} selected={:?}",
            self.level_name, self.cursor_manager, self.cursor_pick, self.selected
        );
        match self.cursor_manager {
            CursorManager::Menu | CursorManager::Null => {}
            CursorManager::Hack => {
                self.hack_at_cursor();
            }
            CursorManager::Select => {
                // `sub_5692D0` -> `sub_56B0E0(target, 1)`. No body under the cursor at all (a bare
                // hex, empty space, or nothing): `Select` also covers "nothing selected yet,
                // cursor over nothing" (module doc), which has nothing for a click to act on.
                if let Some(Pick::Body { id, .. }) = self.cursor_pick {
                    self.try_select(id as usize);
                }
            }
            CursorManager::Use => {
                // Блок C: `sub_569380` наполняет ОДИН И ТОТ ЖЕ `EntityUseManager` (`sub_56AE20`)
                // и для двери, и для торговца -- разводит их уже `Accept` конкретной сущности.
                // Поэтому здесь сначала пробуется ТЕЛО ([`Self::start_use_approach`], ветка
                // `Entity::Accept` -> `sub_5723F0` для NPC либо `sub_572110` для торговца), и
                // только если под курсором его нет -- объектная ветка (`sub_567E20` ->
                // `UseActivity` -> `Entity::Toggle`).
                //
                // Порядок именно такой, а не наоборот: клетка торговца может нести и `use`-объект,
                // а `sub_5AFC70` (слот 2 у `TraderEntity`) отвечает за ТЕЛО, до которого объектный
                // менеджер вообще не доходит.
                //
                // Третьей попыткой идёт ТРУП: записи в реестре у него нет
                // (`sub_51F590`), поэтому первые две попытки его не видят, а у оригинала
                // клик по нему ведёт в тот же `EntityUseManager` (`sub_56BE00` +
                // `sub_56AE20`) — визитор `sub_572110` открывает полку земли.
                if !self.start_use_approach_at_cursor() && !self.use_object_at_cursor() {
                    self.use_corpse_at_cursor();
                }
            }
            CursorManager::Attack => {
                // `sub_568EB0`. The shot itself is M6's and already wired to the `X` key --
                // Ctrl-click is the original's own trigger for the same activity.
                self.fire_at_cursor();
            }
            CursorManager::Treatment => {
                // `sub_569350`. The original treats the body UNDER THE CURSOR; this port's
                // `Self::use_medikit` treats the body BY INDEX, so the cursor's body is the
                // argument -- which is also what makes Ctrl-click on an ally different from the
                // `K` key's "treat myself".
                if let Some(Pick::Body { id, .. }) = self.cursor_pick {
                    let patient = id as usize;
                    // Аудит §4: лекарь — выделенное тело (заряд/МП его), пациент —
                    // под курсором (ОЗ его). Без выделения — самолечение пациента.
                    let healer = self.selected.unwrap_or(patient);
                    match self.treat(healer, patient) {
                        // Итог лечения в ленту несёт САМ `use_medikit` — оригинальный
                        // `aiu_got_health` (`sub_529C10`, [`Self::announce_healing`]); эта строка —
                        // порт-дубликат без ключа str_res, диагностика, только stderr.
                        Some(treatment) => {
                            self.tech_note(format!("лечение: +{} ОЗ", treatment.restored))
                        }
                        None => self.tech_note("лечить нечем"),
                    }
                }
            }
            CursorManager::Move => {
                // `N2.6`: приказ идти наполняет `EntityMoveManager` (`sub_56BB00`), и ТАМ же
                // живёт «нет водителя» — до самого хода и не отменяя его.
                self.warn_if_the_move_order_has_no_driver();
                self.start_move_to_cursor();
                // Хвост `sub_56BB00` `[ДИЗ 0x56BC96:
                // sub_518BA0(this+5, 0x28, 0)]` — код `40` «принял приказ идти» ВЫДЕЛЕННОЙ
                // сущности, безусловно и ПОСЛЕ наполнения менеджера (даже если путь
                // не построился — оригинал шлёт его в самом хвосте, без оглядки).
                if let Some(selected) = self.selected {
                    self.dispatch_entity_event(selected, EntityEvent::from_raw(40), EventArg::None);
                }
            }
            // The remaining five resolve correctly and have nothing to run yet. Each is a named
            // gap rather than a silent one, and each names what it waits for:
            CursorManager::Rotate => {
                // ≙ `sub_5691D0`: Shift+клик наполняет `EntityRotateManager`
                // (выделенная сущность + мировая точка курсора), и машина состояний
                // `sub_56AE20` -> `sub_568800` исполняет `sub_5ADFC0(сущность, угол,
                // цена, 0x8187)` — разворот на месте к точке курсора со списанием МП.
                self.rotate_to_cursor();
            }
            CursorManager::Swap => {
                // `sub_569320`. Two bodies exchange hexes. Needs a two-body move this port's
                // single `ActiveMovement` cannot express.
                // «ещё не подключён» — состояние сборки порта, а не игровое событие;
                // только stderr ([`Self::tech_note`]).
                self.tech_note("обмен местами ещё не подключён");
            }
            CursorManager::Landing => {
                // ≙ `sub_569020`: сидящий в машине выделенный боец кликает «выйти
                // здесь» (`sub_56AE20` -> активность `sub_5AD740`). Селектор отдаёт `Landing`
                // только сидящему (`visit_human`'s `in_vehicle`), поэтому без носителя тихий
                // выход.
                self.alight_at_cursor();
            }
            CursorManager::Shipment => {
                // ≙ `sub_5692F0`: клик при `Shipment`-курсоре — пойти к машине,
                // повернуться и сесть (`HumanShipmentManager` -> `ShipmentActivity` ->
                // `UsualCrewStrategy::board`).
                self.board_at_cursor();
            }
            CursorManager::Debug => {
                // `sub_561A90`'s manager. `sub_56ED30` never returns this index at all (module
                // doc), so reaching it would be a defect in the chain, not in the click.
                eprintln!(
                    "kdr level {}: DebugCursorMgr resolved -- the selector cannot produce it",
                    self.level_name
                );
            }
        }
    }

    /// Shift+клик по земле — разворот выделенного на месте к точке курсора.
    ///
    /// Оригинал, цепочка целиком: клик `sub_5691D0` копирует в статический
    /// `EntityRotateManager` дельту «курсор − тело» (её туда пишет test `sub_563D70`:
    /// `device->hex` даёт мировую точку) и выделенную сущность, затем `sub_56AE20`
    /// пускает машину «подойти → повернуться → сделать» — у поворота слот 4 отвечает
    /// «подход не нужен», слот 5 «нужен поворот» = (сущность есть), и слот 3 `sub_568800`
    /// исполняет `sub_5ADFC0(сущность, atan2(dx, -dy), sub_527760(...), 0x8187)`:
    /// `RotateActivity` с битом 0 = списание МП ([ДИЗ 0x568800..0x568852], сюда же —
    /// `docs/audit/recon-rotate-billing.md`: цена = ceil(|дельта курса| / порог),
    /// та же формула, что [`crate::logic::movepoints::turn_cost`]).
    ///
    /// Гейты теста `sub_563D70`, воспроизведённые здесь на клике: нет выделенного или
    /// нет мировой точки под курсором (`device->hex`) — тихий отказ; цена больше МП
    /// при включённом учёте (`!sub_5C3800()`) — сообщение `gf_no_mps`, разворота нет.
    /// «Сидит в технике» (`gf_in_crew`) в порте недостижим — селектор отдаёт `Rotate`
    /// только стоящему человеку ([`Self::cursor_selection`]), гейт задокументирован
    /// там же.
    pub(in crate::level::scene) fn rotate_to_cursor(&mut self) {
        let Some(index) = self.selected else {
            return;
        };
        // `device->hex` оригинала: мировая точка существует только под курсором на земле
        // ([`Pick::Hex`]; над телом трасса гекс не отдаёт — как в оригинале).
        let Some(Pick::Hex { point, .. }) = self.cursor_pick else {
            return;
        };
        let Some(placement) = self.try_body(index) else {
            return;
        };
        let delta = glam::Vec2::new(
            point[0] - placement.position[0],
            point[1] - placement.position[1],
        );
        // Дельта короче эпсилона — угол не ответим: конвенция [`crate::logic::facing`]
        // отвечает на нулевую дельту бессмысленным `pi`, прежний курс сохраняем.
        if delta.length_squared() < 1e-6 {
            return;
        }
        let wanted = crate::logic::facing::facing_from_heading(delta);
        let Some(unit_inv) = self.unit_inv else {
            return;
        };
        // Нет `unit_inv.txt` — нет порога, значит и цены: разворот молча бесплатен,
        // ровно как в [`Self::queue_rotation`].
        let mp_reserve =
            movepoints::turn_cost(placement.facing_degrees.to_radians(), wanted, &unit_inv);
        // Гейт МП из `sub_563D70`: `цена > МП && !sub_5C3800()` — вне боя разворот бесплатен.
        if self.combat_mode {
            let affordable = placement
                .current_mp
                .is_none_or(|mp| i64::from(mp) >= i64::from(mp_reserve));
            if !affordable {
                let message = self.strings.get("gf_no_mps").to_owned();
                self.post_message(&message);
                return;
            }
        }
        self.queue_rotation(index, wanted, crate::logic::activity::MASK_ROTATE_CLICK);
    }

    /// b: begins walking [`Self::selected`] along the route
    /// [`Self::grid_overlay_layers`]'s `path` layer already previews, toward
    /// [`Self::cursor_target_hex`] -- `sub_44E1C0`'s mover construction, reproduced by
    /// [`crate::logic::movement::MovingBody::start`]. A fresh [`PassField`] is computed here
    /// (rather than reused from [`Self::anchored_overlay`]) so this does not depend on
    /// [`Self::grid_overlay_layers`] having already run this frame -- a click can arrive before a
    /// single `render` ever has, and the overlay might be toggled off entirely.
    ///
    /// A silent (diagnosed, not panicking) no-op when there is nothing to walk: no selection, no
    /// grid, no cursor hex, the selected body is already standing on the target hex, the target is
    /// unreachable from it, the selected body carries no [`PopulationPlacement::movement`]/
    /// [`PopulationPlacement::walk_speed`] snapshot (a vehicle/trader, `unit_inv.txt` unavailable,
    /// or a species with no measurable `Walk` clip), or the affordable budget
    /// ([`crate::logic::movepoints::hex_budget`]) is zero hexes -- too few MP for one hex, or an
    /// overloaded body, both of which `sub_5BB8B0`'s first-step gate refuses outright, in or out of
    /// combat ([`crate::logic::movement::MovingBody::start`]'s own doc).
    ///
    /// п.2-бис: ходьбы пер-тельные; заказ НЕ трогает чужие ходьбы. ПОВТОРНЫЙ заказ телу
    /// с живой ходьбой заменяет её, а заказ поверх СКРИПТОВОЙ ходьбы того же тела отказом
    /// (лэтч `RealEntity+596`, разбор в [`Self::start_move_along`]).
    pub(in crate::level::scene) fn start_move_to_cursor(&mut self) {
        // P1-17: the second click mid-walk. `sub_569F30` never lets it reach a manager
        // ([`Self::player_input_locked`]); before this line the port rebuilt the route from the
        // hex the INTERRUPTED walk had started on and charged for it again.
        if self.player_input_locked() {
            // Диагностика «молчаливых выходов» (баг lift: приказ движения умирает без лога):
            // метод зовётся ТОЛЬКО на клик, так что строка здесь не спамит.
            eprintln!(
                "kdr level {}: move order REFUSED: player_input_locked (activity_in_flight={}, \
                 player_side_has_the_turn={})",
                self.level_name,
                self.activity_in_flight(),
                self.player_side_has_the_turn()
            );
            return;
        }
        let Some(index) = self.selected else {
            eprintln!(
                "kdr level {}: move order REFUSED: nothing is selected",
                self.level_name
            );
            return;
        };
        let Some(sealed) = self.sealed_grid.as_ref() else {
            eprintln!(
                "kdr level {}: move order REFUSED for body #{index}: no sealed grid",
                self.level_name
            );
            return;
        };
        let Some(target_hex) = self.cursor_target_hex().or_else(|| {
            // 2026-09-23, «зайти на платформу лифта»: клик по Named-объекту с
            // `walkable = true` (платформа лифта) приходит БЕЗ гекса — у [`Pick::Named`]
            // его нет по устройству пика. Гекс берётся от ТОЧКИ попадания луча: это та
            // клетка, на которую игрок кликнул глазами (та же проекция, что у
            // [`Self::object_hex`] для размещения). Без добора заход на платформу
            // отказывался бы «cursor pick is not a hex».
            let point = self
                .cursor_pick
                .as_ref()
                .map(crate::logic::pick::Pick::point)?;
            let (gx, gy) = crate::logic::hex::world_to_hex_coords(point[0], point[1]);
            self.grid
                .as_ref()?
                .index(usize::try_from(gx).ok()?, usize::try_from(gy).ok()?)
        }) else {
            // Главный подозреваемый бага lift: пик под курсором не даёт гекс — например,
            // конвейер курсора после перехода уровня отдаёт Pick::Body или вовсе ничего.
            eprintln!(
                "kdr level {}: move order REFUSED for body #{index}: cursor pick is not a hex \
                 ({:?})",
                self.level_name, self.cursor_pick
            );
            return;
        };
        let Some(placement) = self.try_body(index) else {
            eprintln!(
                "kdr level {}: move order REFUSED: selected body #{index} is not on the map",
                self.level_name
            );
            return;
        };
        let start_hex = placement.hex;
        if start_hex == target_hex {
            eprintln!(
                "kdr level {}: move order REFUSED for body #{index}: cursor is on its own hex \
                 {start_hex}",
                self.level_name
            );
            return;
        }
        // The movement snapshot and the clip speed are checked (and diagnosed) inside
        // `Self::start_move_along`, which is what actually builds the mover.
        // Занятость — walkерная ([`Self::walker_occupancy`]): СОБСТВЕННЫЙ габарит
        // ходока себя не блокирует (волна обязана выйти из центра footprint), а ЧУЖИЕ тела для
        // техники блокируют ЦЕЛЫМ sweep'ом габарита (`sub_55AD30` → `sub_55C3F0`, 1/3/5 клеток) —
        // поле проходимости оригинала строится отдельным визитором, которому передаётся сама
        // сущность (`sub_55D4C0` -> `sub_55A3D0`,
        // `docs/audit/2026-09-09-kdr-vehicle-driving-and-mp.md` §3); детали не разобраны,
        // расхождение записано. Пешеход (`rings == 0`) получает ПОЛНУЮ одинарную занятость —
        // пеший поток блокирует и враждебные клетки (правило «давить врагов» корпусное,
        // см. [`Self::walker_occupancy`]).
        let occupancy = self.walker_occupancy(index, placement);
        let field = PassField::compute(sealed, start_hex, occupant_lookup(&occupancy));
        let Some(path) = field.path_to(sealed, target_hex) else {
            eprintln!(
                "kdr level {}: body #{index}: hex {target_hex} is unreachable from hex {start_hex}",
                self.level_name
            );
            return;
        };
        if path.is_empty() {
            eprintln!(
                "kdr level {}: move order REFUSED for body #{index}: the wave returned an empty \
                 route to hex {target_hex}",
                self.level_name
            );
            return;
        }
        // «доехал и встал»: полоса корпуса — ПОСТФИЛЬТР пути (см.
        // [`Self::walker_occupancy`]): обрезка на первом переходе, чья полоса занята не-врагом.
        let path = self.cut_path_at_swept_blockade(index, path);
        eprintln!(
            "kdr level {}: move order ACCEPTED for body #{index}: {} hexes, {} -> {target_hex}",
            self.level_name,
            path.len(),
            start_hex
        );
        // `sub_568480` = `EntityMoveManager` slot 1, the handler of THIS click: `sub_5AD870(entity,
        // path, 0x8FBB)` @ `0x568426`/`0x5685EA` [ДИЗ]. The word carries `0x10`, so the player's own
        // order is the one that lights the route.
        self.start_move_along(index, &path, activity::MASK_MOVE_PLAYER);
    }

    /// **E2** (была: `trader_at_cursor`, только прилавок) — ТЕЛО под курсором, если оно там
    /// есть: половина `sub_569380`, отвечающая на вопрос «а это вообще сущность?».
    ///
    /// **Проверки «торговец ли это» здесь больше нет, и это не упрощение.** У оригинала клик
    /// наполняет ОДИН `EntityUseManager` (`sub_56AE20`) чем угодно, а торговца от прочих отличает
    /// уже `Accept` по прибытии: `TraderEntity` уходит в слот 2 визитора (`sub_572110`), все
    /// остальные — в слоты 1/3 (`sub_5723F0`). Пока тут стоял фильтр по
    /// [`Body::stock`], клик по обычному NPC проваливался в объектную ветку и `on_talk(X)`
    /// не поднимался ни разу.
    ///
    /// `None`, когда под курсором не тело, тело уже вне игры, или тот самый боец, которым играют
    /// (гейт 2; до сюда он не доходит — [`crate::logic::cursor_manager::visit_human`] отдаёт на
    /// себе `Null`, а не `Use`, — но проверка стоит там же, где стоит у оригинала).
    #[must_use]
    pub(in crate::level::scene) fn body_at_cursor(&self) -> Option<usize> {
        let Some(Pick::Body { id, .. }) = self.cursor_pick else {
            return None;
        };
        let index = id as usize;
        if self.selected == Some(index) || self.is_gone(index) {
            return None;
        }
        // `R4a1`: «номер в пределах списка» стало «за номером есть тело».
        self.try_body(index).is_some().then_some(index)
    }

    /// **E2** (была: блок C, только торговля) — левый клик по ТЕЛУ: вход во весь тракт
    /// «использовать».
    ///
    /// ```text
    /// ЛКМ → UseCursorMgr::onClick (sub_569380) → EntityUseManager (sub_56AE20)
    ///   → путь до цели, ПЕРЕМЕЩЕНИЕ бойца (sub_5683A0 → sub_5AD870)
    ///   → по завершении подхода: слот 6 sub_56FD70 → Entity::Accept
    ///        обычный NPC   → визитор слот 1/3 = sub_5723F0 → событие 7 и ВСЁ
    ///        TraderEntity  → визитор слот 2   = sub_572110 → событие 7, затем гейты, затем экран
    /// ```
    ///
    /// ⇒ **экран (и разговор) начинается не в момент клика, а после того, как боец сам дойдёт** —
    /// подводит движок, игроку вести бойца вплотную не нужно. Здесь запускается только подход;
    /// остальное делает [`Self::finish_use_approach`].
    ///
    /// **До E2 сюда попадали только торговцы, и это была половина механики.** Обычный NPC
    /// уходил в объектную ветку, то есть клик по нему не делал ничего, и `on_talk(X)` не
    /// поднимался ни разу — а на нём висит весь сюжет (`[ДАН]` 125 вхождений `on_talk` в живой
    /// кампании против 536 `say`). Оба конца — один и тот же `EntityUseManager`, поэтому и здесь
    /// один метод, а не два: разводит их `Accept` конкретной сущности, по прибытии.
    ///
    /// Гейты в порядке срабатывания:
    ///
    /// | # | гейт | где он в порту |
    /// |---|---|---|
    /// | 1 | выбран боец | [`crate::logic::cursor_manager::select_manager`]: без выделения курсор `Select`, не `Use` |
    /// | 2 | цель ≠ сам боец | [`Self::body_at_cursor`] |
    /// | 3 | достижимость (`AccessibilityCalcer`, `sub_52CBC0`) | здесь: [`crate::logic::path::PassField`], отказ — `gf_out_of_rng` |
    /// | 4 | подход завершён | [`Self::advance_active_movement`] → [`Self::finish_use_approach`] |
    /// | 5 | `sub_5C2060()` — очередь актов не пуста | **E3**: [`Self::finish_use_approach`], торговля не открывается |
    /// | 6 | отношения (`sub_5767A0`) | [`Self::finish_use_approach`], отказ — `gf_cant_trade` |
    ///
    /// ⚠️ Гейт 3 — про **достижимость и путь**, а не про радиус: до собеседника на другом конце
    /// карты дойти можно, и клик проходит. Радиус `5.0`
    /// ([`crate::logic::trade::HERO_SCROLLER_RADIUS`]) — совсем другая величина и работает уже НА
    /// экране торговли.
    ///
    /// ⚠️ Подсказка гейта 3 в оригинале **красная** (`0xFF0000`); у порта одна общая лента
    /// сообщений без цвета ([`Self::post_message`]), так что цвет теряется. Записано в
    ///
    /// Возвращает `true`, если клик СЪЕДЕН этой веткой (включая отказ гейта 3: у оригинала он тоже
    /// съеден — «клик не проходит», а не «падает дальше в объектный менеджер»).
    pub(in crate::level::scene) fn start_use_approach_at_cursor(&mut self) -> bool {
        self.refresh_cursor_pick_if_dirty();
        let Some(target) = self.body_at_cursor() else {
            return false;
        };
        self.start_use_approach(target)
    }

    /// **`N2.6` ≙ «нет водителя» внутри `sub_56BB00`** — наполнения `EntityMoveManager`.
    ///
    /// ⛔ **Это НЕ обработчик щелчка по машине, и первое чтение было неверным.** Оба вызывающих
    /// кладут в `ecx` именно менеджер хода: `[ДИЗ 0x569139: mov dword ptr [0x710d8c], 0x693ca0]`
    /// (таблица методов `EntityMoveManager`), `[ДИЗ 0x569166: mov ecx, 0x710d8c;
    /// 0x56916B: call 0x56bb00]`. А первый аргумент — **ВЫДЕЛЕННАЯ** сущность, а не та, что под
    /// курсором: `[ДИЗ 0x569120: mov edi, [eax + 0x30]]`, то есть `GameForm+0x30`. Оттого ветка и
    /// висит на менеджере хода — на том же, что у порта ведёт в [`Self::start_move_to_cursor`].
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
    /// **`sub_516360` — это слот 8 «кто за рулём», а не нерасшифрованный гейт**, и прежняя
    /// запись «что она читает, не установлено» была ложной. Точная копия `sub_515EF0` со сдвигом
    /// на слот: `[ДИЗ 0x516362: mov ecx, [edx+0x48]]` (стратегия экипажа), `[ДИЗ 0x51636E:
    /// call dword ptr [eax + 0x20]]` — а `+0x20` это слот 8, у `UsualCrewStrategy` `sub_5816E0`
    /// (`mov eax, [ecx+4]`, водитель). ⇒ сообщение показывают ИМЕННО когда водителя нет, и это и
    /// есть смысл всей ветки. Порт спрашивает то же самое — [`Body::driver`].
    ///
    /// ⛔ **Сообщение показывается В ОБОИХ случаях** — и когда сидящий нашёлся, и когда обход
    /// пуст. Ветка «нашёл» не выходит из функции: после `call 0x518ba0` управление ПАДАЕТ на
    /// `0x56BC79`, туда же, куда прыгает `je` исчерпанного обхода.
    ///
    /// ⛔ **Ход это НЕ отменяет.** Все ранние отказы и хвост сообщения сходятся на `0x56BD21`, где
    /// функция продолжает работу (слот 5, затем оповещение `0x28` «принял приказ идти»), а сам
    /// маршрут строится дальше в вызывающем. Поэтому здесь ничего не возвращается: приказ идти
    /// уходит в любом случае.
    pub(in crate::level::scene) fn warn_if_the_move_order_has_no_driver(&mut self) {
        // `[ДИЗ 0x569120]` — ВЫДЕЛЕННАЯ сущность, а не цель курсора.
        let Some(selected) = self.selected else {
            return;
        };
        // `[ДИЗ 0x56BB6D: call dword ptr [eax + 0x1c]]` — слот 7 «привести к машине»: у человека и
        // у торговца он отвечает нулём, и вся ветка отпадает.
        let is_vehicle = self
            .entities
            .entry(selected)
            .is_some_and(|entry| entry.word().kind() == registry::KIND_VEHICLE);
        if !is_vehicle {
            return;
        }
        let Some(placement) = self.try_body(selected) else {
            return;
        };
        // `sub_517300` робот -> не сюда; `sub_517340` только «это техника».
        // ⚠️ Оба предиката читают ОДНО поле `прототип+0x34` (`== 1` и `== 0`), то есть исключают
        // друг друга по построению, и первый у оригинала избыточен. Перенесён буквально, но
        // мутацией не проверяем: снять его нельзя так, чтобы поведение изменилось.
        if placement.is_robot || !placement.is_tech {
            return;
        }
        // `sub_516360` = слот 8: за рулём кто-то есть -> молчим.
        if self.driver_of(selected).is_some() {
            return;
        }
        // `[ДИЗ 0x56BBF8]` — обход отряда ЛЮБОГО положения: сидящий в машине боец лежит под
        // третьей маской `0x20000`, а стоящий рядом — под `0x10000`, и оба сюда попадают.
        let aboard = self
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
        let line = self.strings.get(carrier::NO_DRIVER_KEY).to_owned();
        self.post_message(line);
    }
}
