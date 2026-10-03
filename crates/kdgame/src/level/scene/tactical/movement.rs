//! Тактика: ход бойца вдоль маршрута, реакции на врага, остановки.

use crate::level::scene::*;

impl GameScene {
    /// Запускает ходьбу `index` по готовому маршруту — часть [`Self::start_move_to_cursor`], не связанная с курсором. Выделено, чтобы ИИ-тело шло тем же мувером, что строит клик игрока ([`crate::logic::movement::MovingBody::start`], `sub_5BB8B0`: гейт первого шага и всё прочее).
    /// `false`, если ходьба не началась: нет снимка движения, нет замеряемой скорости или гейт отказал первому шагу.
    /// `mask` — третий аргумент `sub_5AD870`, коммутатор декораторов. Порт читает бит [`crate::logic::activity::DRV_PATH_SHOW`] (строит `PathShowDrv`, зажигает слой 0 оверлея, [`ActiveMovement::path_shown`]); остальное слово несут вызывающие, чтобы различие игрок/ИИ не сплющилось.
    ///
    /// # P1-15: эта строка — слот 8 `RealEntity`, `sub_449ED0`; слот 7 — только скриптовый
    ///
    /// Пара муверов `RealEntity` (`sub_448EA0` слот 7 / `sub_449ED0` слот 8) различается ОДНОЙ защёлкой, и достижимая порту половина уже верна. Цепочка, прочитанная по корпусу (только Hex-Rays, инструкции для этой заметки не проходились):
    /// ```text
    /// sub_5BB8B0  MoveActivity::step, one-shot first-step block (the gate MovingBody::start is)
    ///   entity = activity[+56];  observer = sub_5164E0(entity) = entity[+16]   // its Graph* twin
    ///   activity[+76] != 0 ? observer->slot7(path, controller)                 // FORCED
    ///                      : observer->slot8(path, controller)                 // DEFAULT
    /// sub_547550 / sub_5475A0   GraphHuman::slot8 / GraphVehicle::slot8
    ///   -> entity->slot8(flags, path, controller)      // flags 8, or 0x100 when GraphHuman+44 == 1
    /// sub_449ED0  RealEntity::slot8: if (this[+596] == 0) { this[+44] = new mover(sub_44E1C0) }
    /// sub_448EA0  RealEntity::slot7: the same, unconditional, and it SETS this[+596] = 1
    /// ```
    /// `activity[+76]` — последний аргумент конструктора MoveActivity (`sub_5BB5D0`: `*((_BYTE *)this + 76) = a6`), `sub_5AD870` кладёт туда `(mask & 0x80000) != 0` — слово маски, которое уже несёт [`crate::logic::activity`].
    /// Прочитаны ВСЕ 22 места вызова `sub_5AD870`: клик-путь (`sub_5683A0`, `sub_568480`, `sub_568640`) — `0x8FBB`, каждый `think*` ИИ — `0x3A7`/`0x227`/`0x47`/`0x27`/`0x42` (и `0x87`/`0x187`/`0x3` через `sub_5B81B0`), ровно ОДИН ставит `0x80000` —
    /// `sub_633810`, слот 5 скриптового `PoL::MovePersonAct`. У оригинала игрок и ИИ идут ДЕФОЛТНОЙ веткой, принуждает только скрипт.
    /// Поэтому метод = `sub_449ED0` с всегда ложным условием — не приближение: `RealEntity+596` пишется в четырёх местах, ПОДНИМАЕТ только `sub_448EA0`; ctor `sub_442070` обнуляет, `sub_443880` (выбор семейства клипов, [`crate::logic::movement::action_for`]) обнуляет перед слотом 4,
    /// `Person::update` (`sub_44AF50`) обнуляет, когда тик мувера ответил `0` — это [`Self::advance_active_movement`], снимающий [`Self::active_movement`] по прибытии (там же оригинал удаляет мувер и обнуляет `+44`).
    /// Без рантайма скриптовых действий защёлку поднять нечем, проверка добавила бы поле, которое никогда не `true`. Не написано намеренно. ОТСТУПЛЕНИЕ: принуждающий сеттер, защёлка и слот 4 `RealEntity` (`sub_449280`: возвращает скорость без `sub_448B40`, пока защёлка поднята).
    /// Третий аргумент обоих слотов (`sub_44E1C0` `a5`, `+16` мувера) — подобъект `MovementController` активности (`sub_5BB5D0`: `this + 20` = `PoL::MovementController::vftable`): цепочка «списать-спросить» по гексу, которую [`crate::logic::movement::MovingBody::advance`] уже гонит встроенно.
    pub(in crate::level::scene) fn start_move_along(
        &mut self,
        index: usize,
        path: &[usize],
        mask: u32,
    ) -> bool {
        // Пятое место, где труп нужно останавливать (первый проход его пропустил): живой прогон водил МЁРТВОЕ тело по карте на остатке очков. Все пути в мувер идут здесь — это гейт.
        if self.is_gone(index) {
            eprintln!(
                "kdr level {}: body {index} is dead and cannot move",
                self.level_name
            );
            return false;
        }
        // Вес спрашивается ЗДЕСЬ и ПО ЖИВЫМ данным, как читатели оригинала (`sub_581A90` перевеса, `sub_516B20` предела): снимок загрузки мог протухнуть подбором/торговлей/раной, пересчёт тот же, что у построителя.
        self.refresh_movement_of(index);
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return false;
        };
        let Some(placement) = self.try_body(index) else {
            return false;
        };
        let Some(movement_snapshot) = placement.movement.clone() else {
            eprintln!(
                "kdr level {}: body #{index} sys_name={:?}: no movement snapshot (vehicle/trader, \
                 or unit_inv.txt unavailable) -- cannot walk it",
                self.level_name, placement.sys_name
            );
            return false;
        };
        let Some(speed) = placement.move_speed() else {
            eprintln!(
                "kdr level {}: body #{index} sys_name={:?}: no measurable {:?}/{:?} root-motion \
                 speed -- cannot move it",
                self.level_name, placement.sys_name, placement.stance, placement.gait
            );
            return false;
        };
        // ЖИВОЙ баланс, не снимок начала хода: тело, уже ходившее в этот ход, получает ровно остаток (`PopulationPlacement::current_mp`).
        let current_mp = placement.current_mp.unwrap_or(0);
        let start_position = Vec3::from_array(placement.position);
        let start_facing = placement.facing_degrees.to_radians();
        let hex_center = |hex: usize| sealed.hexes[hex].center;
        // Какие декораторы очков хода несёт этот ПРИКАЗ — по его слову флагов. `UpdateMPDrv` (`0x1`) — единственный класс, тратящий очко, и тоже только в бою (гейт `sub_5C3800` в `sub_518DF0`); два ограничителя (`0x4`/`0x8`) отказывают ход и режут маршрут.
        // Всякий приказ порта до этого нёс по одному, так что выражения равны прежним `self.combat_mode` и безусловному гейту для игрока и ИИ; СКРИПТОВАЯ ходьба (`0x80020`) не несёт ни одного из трёх (`crate::logic::activity`).
        let bills_movement_points = mask & activity::DRV_UPDATE_MP != 0 && self.combat_mode;
        let mp_limited = mask & activity::DRV_MOVE_POINT_LIMITERS != 0;
        let Some(body) = movement::MovingBody::start(
            start_position,
            start_facing,
            path,
            hex_center,
            current_mp,
            movement_snapshot.mp_per_hex,
            movement_snapshot.overloaded,
            bills_movement_points,
            mp_limited,
            speed,
            self.anispeed,
        ) else {
            // [ДИЗ sub_572470] Калькулятор цены маршрута при `вес > лимита` печатает в бегущую строку `gf_weight_overload` («Слишком большой вес.», цвет 0xFF00): иначе отказ первого шага выглядит как «сломалась ходьба». Ветка MP сообщения не несёт.
            if movement_snapshot.overloaded {
                let line = self.strings.get("gf_weight_overload").to_owned();
                self.post_message(line);
            }
            eprintln!(
                "kdr level {}: body #{index}: {} on a {}-hex route -- not moving (sub_5BB8B0's \
                 first-step gate)",
                self.level_name,
                if movement_snapshot.overloaded {
                    format!(
                        "carrying {:.1} of a {:.1} limit",
                        movement_snapshot.carried_weight, movement_snapshot.max_weight
                    )
                } else {
                    format!(
                        "{current_mp} MP does not buy a single {}-MP hex",
                        movement_snapshot.mp_per_hex
                    )
                },
                path.len()
            );
            return false;
        };
        // `CameramanImp` слот 3 (`sub_52AB50`) спрашивается при ПОСТРОЕНИИ активности; ответ решает лишь, есть ли объект фокуса (`ActiveMovement::camera_follows`).
        let camera_follows = self.shows_move_of(index);
        // КТО идёт, ОТКУДА и КУДА — в индексах гексов и мировых координатах (иначе живой лог не отвечает «кто куда пошёл»).
        let from_hex = placement.hex;
        let to_hex = path.last().copied().unwrap_or(from_hex);
        let from_xy = placement.position;
        let to_xy = sealed.hexes.get(to_hex).map_or(from_xy, |hex| hex.center);
        eprintln!(
            "kdr level {}: MOVE body #{index} {:?} [{}] hex {from_hex} ({:.1},{:.1}) -> \
             hex {to_hex} ({:.1},{:.1}) | {:?}/{:?} {} of {} hexes \
             (mp_per_hex={} mp={current_mp} combat_mode={} speed={speed:.2}u/s camera={})",
            self.level_name,
            placement.sys_name,
            placement.team,
            from_xy[0],
            from_xy[1],
            to_xy[0],
            to_xy[1],
            placement.stance,
            placement.gait,
            body.affordable_hexes(),
            path.len(),
            movement_snapshot.mp_per_hex,
            self.combat_mode,
            if camera_follows { "follows" } else { "hidden" },
        );
        // `PathShowDrv::ctor` (`0x5C0190`): серый маршрут зажигается ЗДЕСЬ, при построении активности — `sub_5478C0(0, path)` @ `0x5C01F8`, затем `sub_547BB0(0, 1)` @ `0x5C0208`. Содержимое слоя читается живьём с мувера (`Self::moving_route_hexes`);
        // записывается только, был ли бит в приказе.
        let path_shown = mask & activity::DRV_PATH_SHOW != 0;
        // Два драйвера прерывания (бит `0x100` + `0x200`) и бит сообщения (`0x8000`) читаются с ОДНОГО слова, как гейты `sub_5AD870`. Снимок известных враждебных — аналог состояния «уже известно» обоих драйверов при построении:
        // враг в поле зрения СЕЙЧАС ходьбу не прервёт, вошедший ПОЗЖЕ (по гексу) — прервёт.
        // Для ходока отряда «уже известно» несёт и память «уже видели» на уровень ([`Self::ever_seen_hostiles`]) — то же объединение делает ctor `ReactionDrv`, предзаполняя набор из строки ходока матрицы видимости ([ДИЗ `sub_5BFA80`], ключи — когда-либо замеченные враги).
        // Враги в поле зрения СЕЙЧАС записываются В память: вход в видимость вставляет ключ цели в матрицу оригинала, прервана ходьба или нет.
        let interruptible = mask & activity::DRV_SPOT_INTERRUPT != 0;
        let spot_message = mask & activity::DRV_SPOT_MESSAGE != 0;
        // Бит 0x20 = «разрешение урона опасной зоны» (`PassDrv` mode 6, [`activity::DRV_ZONE_DAMAGE`]) — с того же слова.
        let zone_damage = mask & activity::DRV_ZONE_DAMAGE != 0;
        // `DecAccuracyDrv` — декоратор того же слова и те же три условия фабрики (`sub_5AD870`): бит `0x800`, человек, режим бега на построении. Человек ≙ «объект даёт HumanEntity»: у порта всё, что не `tech.txt`-техника ([`PopulationPlacement::is_vehicle`]), торговец тоже.
        // Без таблиц (`unit_inv` нет) множителя штрафа нет — честный ответ не заводить драйвер вовсе.
        let run_accuracy = mask & activity::DRV_ACCURACY_FALL != 0
            && !self.body(index).is_vehicle
            && self.body(index).gait == movepoints::Gait::Run
            && self.unit_inv.is_some();
        let known_hostiles = if interruptible {
            let placement = self.body(index);
            let mut known: std::collections::HashSet<usize> = self
                .hostiles_in_sight_of_walk(
                    index,
                    placement.hex,
                    Vec3::from_array(placement.position),
                    placement.facing_degrees,
                    &std::collections::HashSet::new(),
                )
                .into_iter()
                .collect();
            if placement.team == squad::PLAYER_TEAM {
                self.ever_seen_hostiles.extend(known.iter().copied());
                // То же событие первой встречи держит список значков формы (+148) — [`Self::memorize_sighted`].
                self.memorize_sighted(known.iter().copied());
                known.extend(self.ever_seen_hostiles.iter().copied());
            }
            known
        } else {
            std::collections::HashSet::new()
        };
        // Заказ телу с уже идущей ходьбой — семантика пары слотов `RealEntity` [ДИЗ sub_449ED0 (default) / sub_448EA0 (forced)], прочитанная с инструкций:
        // ```text
        // sub_448EA0 slot 7 (forced, бит 0x80000 слова): безусловно
        //   if (mover != old) delete old; this[+44] = mover; this[+596] = 1;   // лэтч ВВЕРХ
        // sub_449ED0 slot 8 (default): if (this[+596] == 0) { delete old; this[+44] = mover }
        //   // лэтч поднят → НОВЫЙ мувер НЕ создаётся вовсе: заказ молча отброшен
        // Person::update (sub_44AF50): тик мувера ответил 0 → this[+596] = 0   // лэтч вниз
        // ```
        // Защёлка стоит РОВНО на принуждённой ходьбе, а принуждённой у оригинала бывает только скриптовая (`0x80020` — единственный литерал с битом `0x80000` из 22 вызовов `sub_5AD870`, [`Self::start_move_along`]). Поэтому:
        // * скриптовый заказ поверх ЛЮБОЙ ходьбы того же тела — ЗАМЕНА (слот 7), старая гибнет там, где успела дойти;
        // * обычный заказ (игрок/ИИ) поверх обычной ходьбы того же тела — ЗАМЕНА (слот 8 при спущенной защёлке);
        // * обычный заказ поверх СКРИПТОВОЙ ходьбы того же тела — ОТКАЗ (защёлка поднята, слот 8 no-op): катсцену кликом не перебить; игрока туда не пускает и `sub_569F30` ([`Self::player_input_locked`]) — та же истина со стороны слота.
        // Заказ ДРУГОМУ телу никого не трогает: слоты пер-тельные, ходьбы параллельны.
        let forced_order = mask & activity::DRV_FORCED_MOVER != 0;
        if let Some(slot) = self.active_movements.iter().position(|m| m.index == index) {
            let current_is_forced =
                self.active_movements[slot].mask & activity::DRV_FORCED_MOVER != 0;
            if !forced_order && current_is_forced {
                let who = self
                    .try_body(index)
                    .map_or("?", |placement| placement.sys_name.as_str());
                eprintln!(
                    "kdr level {}: move order for #{index} {who:?} REFUSED: the body is walking \
                     a FORCED (scripted) route -- RealEntity+596 latch (sub_449ED0)",
                    self.level_name
                );
                return false;
            }
            // ЗАМЕНА: у оригинала позиция сущности — позиция мувера (пишется каждый тик), тело остаётся там, куда дошло. Порт держит живую позу на [`ActiveMovement::body`]: перед новой ходьбой вписать её в placement, иначе маршрут поедет от СТАРТА старого.
            let replaced = self.active_movements.remove(slot);
            if let Some(placement) = self.try_body_mut(index) {
                placement.position = replaced.body.position().to_array();
                placement.facing_degrees = replaced.body.facing().to_degrees();
                if let Some(hex) = replaced.body.reached_hex() {
                    placement.hex = hex;
                }
            }
            let who = self
                .try_body(index)
                .map_or("?", |placement| placement.sys_name.as_str());
            eprintln!(
                "kdr level {}: move order for #{index} {who:?} REPLACES its own walking route \
                 (per-body mover, sub_449ED0/sub_448EA0)",
                self.level_name
            );
        }
        self.active_movements.push(ActiveMovement {
            index,
            body,
            camera_follows,
            path_shown,
            interruptible,
            spot_message,
            known_hostiles,
            gated_hexes: 0,
            zone_damage,
            fire_billed_hexes: 0,
            run_accuracy,
            mask,
        });
        // Старт НЕ-стрелковой активности: `ActivityStatusSender` кладёт в флаги слово `1` (`sub_583B20`), биты «снова та же цель»/«попал» и счётчик промахов гаснут ([`Self::shoot_voice_other_activity`]).
        self.shoot_voice_other_activity(index);
        // Телеметрия headless-прогона: ходьба НАЧАЛАСЬ.
        self.note_trace(
            "walk_start",
            Some(index),
            None,
            format!(
                "from_hex={from_hex} to_hex={to_hex} path_len={}",
                path.len()
            ),
        );
        // Слой только что сменил содержимое (пуст → весь маршрут): ключ кадра это покрывает, но вызывающий без рендера (съёмка, тест) заслуживает того же сигнала.
        self.grid_overlay_dirty = true;
        if camera_follows {
            // Take, который строит `sub_52AB50` для наблюдаемой активности, плюс первый `LookAt` (не «единственный `LookAt` `sub_5B8B80`»: тот — `ShockBehaviour`, класс с по-настоящему одноразовым фокусом, `Self::look_at_shown_activity`).
            // Здесь, а не рядом с `shows_move_of` выше: там ещё жив заём `sealed_grid`.
            self.look_at_shown_activity(index);
        }
        true
    }

    /// Финал ходьбы НОСИТЕЛЯ перевозит и его пассажиров. У оригинала клетки у сидящего нет — он снят с сетки при посадке (`sub_55D000`), и ни один писатель поля клетки при езде носителя его не трогает (в `sub_5BB5D0`/`5BB8B0`/`5BBA40` нет ни одного `sub_515EE0`):
    /// «где сидящий» решается запросом носителя. У порта слепок `hex`/`position` ЕСТЬ, и устаревший экземпляр дал себя знать: высадка без курсора и диагностики мерилась от ТОЧКИ ПОСАДКИ.
    /// Перенос вслед за носителем — та же инварианта, что у финала высадки `sub_582180` («вышел у машины»).
    pub(in crate::level::scene) fn carry_riders_to(
        &mut self,
        carrier: usize,
        final_hex: Option<usize>,
        final_position: Vec3,
    ) {
        let riders: Vec<usize> = self
            .entities
            .walk(
                registry::KIND_PEOPLE,
                registry::ANY_TEAM,
                registry::PLACE_IN_CARRIER,
            )
            .filter(|(_, entry)| entry.payload().carrier() == Some(carrier))
            .map(|(passenger, _)| passenger)
            .collect();
        for rider in riders {
            if let Some(placement) = self.try_body_mut(rider) {
                placement.position = final_position.to_array();
                if let Some(hex) = final_hex {
                    placement.hex = hex;
                }
            }
        }
    }

    /// Продвигает каждую живую ходьбу в [`Self::active_movements`] на `dt` реальных секунд — зовёт [`Self::tick`] каждый кадр. Насос итерирует КАЖДУЮ пер-тельную ходьбу, как кадр оригинала тикает мувер КАЖДОЙ сущности (`Person::update` `sub_44AF50` → `sub_4507D0` → `sub_4501A0` по всем телам).
    /// По окончании ([`crate::logic::movement::MovingBody::is_arrived`]) [`Self::complete_walk`] обновляет СВОЙ [`PopulationPlacement`] ходока (`hex`/`position`) и снимает ходьбу; `facing_degrees` обновляется конечным курсом мувера (из радиан обратно).
    /// ЖИВОЙ баланс очков ([`crate::logic::movement::MovingBody::mp_remaining`]) пишется в [`PopulationPlacement::current_mp`] на КАЖДОМ тике, не только по прибытии: число оригинал держит живым по ходу (`sub_518DF0` шлёт событие `0x0A` на каждое списание, HUD подписан);
    /// подсвеченная ДАЛЬНОСТЬ — нет, она пересобирается раз, когда очередь активностей опустела ([`Self::grid_overlay_layers`], «when `front` is rebuilt»). Маршрут идёт целиком или режется кончившимся балансом (`crate::logic::movement`); `hex`/`position` — там, где тело РЕАЛЬНО остановилось ([`crate::logic::movement::MovingBody::reached_hex`]).
    pub(in crate::level::scene) fn advance_active_movement(&mut self, dt: f32) {
        // (`ReactionDrv`, тик `sub_5BFE50` ≙ слот 1 `sub_5C0030`): очередь реакции ест кадры ДО всякого продвижения — в том числе ПОСЛЕ закрытия активности гейтом (у оригинала отказ доходит до шага лишь после опустошения очереди; здесь активность закрыта раньше, а очередь доигрывает выстрелы поверх закрытой ходьбы).
        if self.advance_walk_reaction() {
            return;
        }
        let mut slot = 0usize;
        while slot < self.active_movements.len() {
            let Some(active) = self.active_movements.get_mut(slot) else {
                break;
            };
            active.body.advance(dt);
            let index = active.index;
            let walker = index;
            let live_mp = active.body.mp_remaining();
            let arrived = active.body.is_arrived();
            if let Some(placement) = self.try_body_mut(index) {
                if placement.current_mp.is_some() {
                    placement.current_mp = Some(live_mp);
                }
            }
            if !arrived {
                // «Давить врагов» / «доехал и встал»: на каждой ВОШЕДШЕЙ клетке носитель проверяет клетки стопы ([`Self::crush_enemies_under`] ≙ PassDrv): враги гибнут, не-давимое тело (мирный/техника) под стопой останавливает машину — маршрут обрывается тем же финишем, что и обнаружение врага.
                let Some(active) = self.active_movements.get(slot) else {
                    break;
                };
                let crossed = active.body.hexes_traveled();
                if crossed != active.gated_hexes {
                    let walker = active.index;
                    let live_hex = active
                        .body
                        .reached_hex()
                        .unwrap_or_else(|| self.body(walker).hex);
                    let position = active.body.position();
                    let facing = active.body.facing();
                    let zone_damage = active.zone_damage;
                    let fire_asked = active.fire_billed_hexes;
                    if self.crush_enemies_under(walker, live_hex) {
                        eprintln!(
                            "kdr level {}: body #{walker}: a non-crushable body is under the \
                             hull at hex {live_hex} -- halting, \"доехал и встал\" (PassDrv)",
                            self.level_name
                        );
                        self.halt_walk_at_hex(walker, live_hex, position, facing);
                        continue;
                    }
                    // ≙ тик опасной зоны `PassDrv` (слот 3 `sub_5BF2B0`): на каждом ВОШЕДШЕМ шаге тело смотрит клетку под собой (`cell+0x2C`) и горит, если шаг был по огню; счётчик `strategy[+88]`, КАЖДЫЙ 5-й шаг — урон.
                    // Свой счётчик спрошенных гексов: общий с давкой гейт идёт с частотой кадров, а шагам сквозь огонь нужна строгая пошаговость.
                    if crossed != fire_asked {
                        self.scorch_walker_on_fire(walker, live_hex, zone_damage);
                        if let Some(active) = self.active_movements.get_mut(slot) {
                            active.fire_billed_hexes = crossed;
                        }
                    }
                }
                // Ходьба идёт дальше, но вопрос слота 2 цепочки задаётся раз на каждый ВОШЕДШИЙ гекс, где его и задаёт `sub_5BBA40` (сначала списать, потом спросить), а вновь замеченный враг закрывает активность, как отказ шага.
                // Вопрос задаётся ЭТОЙ ходьбе (`walker`), не «единственному слоту».
                if self.interrupt_walk_on_new_enemy(walker) {
                    // Активность закрыта гейтом — слот освободился, не двигаем его.
                    continue;
                }
                slot += 1;
                continue;
            }
            let active = self.active_movements.remove(slot);
            self.complete_walk(active, live_mp);
            // Следующий ходок съехал в этот же слот — не двигаем.
        }
    }

    /// Хвост ПРИБЫТИЯ одной ходьбы (прежнее тело [`Self::advance_active_movement`]): насос итерирует пер-тельные ходьбы, и хвост зовётся на КАЖДОЙ прибывшей (одним кадром могут прибыть несколько).
    /// Порядок: счётчики гейтов, необследуемая ходьба в лог, код 7, финальный огонь, штраф бега, стоп-кадр, трасса, позиция, пассажиры, разворот, слои, боевой режим, отложенные подходы.
    pub(in crate::level::scene) fn complete_walk(&mut self, active: ActiveMovement, live_mp: i32) {
        let index = active.index;
        let final_position = active.body.position();
        let final_facing = active.body.facing();
        let final_hex = active
            .body
            .reached_hex()
            .or_else(|| self.try_body(index).map(|p| p.hex));
        // Финальный шаг маршрута — тоже шаг: гейт огня живёт в `!arrived`-ветке, кадр прибытия туда не доходит, счётчики снимаем ДО сброса активности.
        let fire_crossed = active.body.hexes_traveled();
        let fire_asked = active.fire_billed_hexes;
        let zone_damage = active.zone_damage;
        let run_accuracy = active.run_accuracy;
        // Ходьба, за которой камера НЕ следила, шла гекс за гексом столько же кадров — строка в логе это показывает (раньше такие ходьбы пропускались целиком и лог молчал).
        if !active.camera_follows {
            let name = self
                .try_body(index)
                .map_or("?", |placement| placement.sys_name.as_str());
            eprintln!(
                "kdr level {}: ARRIVED body #{index} {name:?} at hex {:?} ({:.1},{:.1}) -- \
                 unwatched walk, played in full (sub_52AB50)",
                self.level_name, final_hex, final_position.x, final_position.y,
            );
        }
        // Ходьба уже снята с вектора вызывающим — здесь её хвост. Движение доиграло: на ПУСТОМ балансе это код `7` «кончились мувпоинты» (`sub_5AD6D0(this+8, 7)`): завершение хода — событие активности, не вывод узла из `can_act`.
        // Компьютерным телам: у ходока-игрока узла нет, а номер после смерти переиспользуется. Потребление — [`Self::take_move_points_interrupt`] стороной ИИ.
        if live_mp <= 0
            && self
                .try_body(index)
                .and_then(|placement| turn::side_of_team(&placement.team))
                .is_some_and(|side| side != turn::Side::Player)
        {
            self.move_point_interruptions.insert(index);
        }
        // Сразу гейт огня по ФИНАЛЬНОМУ гексу: тело вошло на него в том же кадре, где маршрут объявил себя дошедшим.
        if fire_crossed != fire_asked {
            if let Some(hex) = final_hex {
                self.scorch_walker_on_fire(index, hex, zone_damage);
            }
        }
        // Штатный финиш — тоже завершение активности, слот 1 `DecAccuracyDrv` (`sub_5C0720`, `a3 == 0`). Счётчик слота 2 к этому моменту = все вошедшие гексы (финальный тоже, тот же порядок биллинга, что у гейта огня);
        // после списания драйвер отцепляет тело — вторично довершить активность нельзя.
        if run_accuracy {
            self.apply_run_accuracy_fall(index, fire_crossed);
        }
        // `Instance` этого тела (`crate::level::skin_pass`) (ещё) играет `Action::Walk`: записать, чтобы СЛЕДУЮЩИЙ `Self::render` отправил ровно один запрос `Action::Stay` (`Self::just_stopped_movement`), как для тела, только НАЧАВШЕГО ходьбу (`Self::active_movement_action`).
        self.just_stopped_movements.push(index);
        // Телеметрия headless-прогона: ходьба ЗАКОНЧИЛАСЬ (дошёл или ОД кончились).
        self.note_trace(
            "walk_end",
            Some(index),
            None,
            format!(
                "hex={} ({:.1},{:.1})",
                final_hex.map_or(-1, |hex| hex as i64),
                final_position.x,
                final_position.y
            ),
        );
        if let Some(placement) = self.try_body_mut(index) {
            placement.position = final_position.to_array();
            if let Some(hex) = final_hex {
                placement.hex = hex;
            }
        }
        // Если ходок — НОСИТЕЛЬ, его пассажиры приехали с ним — [`Self::carry_riders_to`].
        self.carry_riders_to(index, final_hex, final_position);
        // ⛔ Через шов и ПОСЛЕ записи позиции: пуш несёт оба, порядок важен. Этот писатель из трёх один уже доходил до GPU — случайно, он на пути ходьбы; здесь все три делят одно правило ([`Self::set_body_facing`]).
        self.set_body_facing(index, final_facing);
        // Завершённая ходьба сдвинула гекс якоря: кэшированные волна/фронт/путь оверлея (`Self::anchored_overlay`) устарели независимо от смены значения `Self::overlay_anchor_hex` (якорь — часто то же выбранное тело).
        // Проверка ключа `Self::grid_overlay_layers` сравнивает только ЗНАЧЕНИЯ гексов; кэш сбрасывается вчистую, чтобы тело, вернувшееся на гекс собственного якоря (сегодня недостижимо: цель маршрута не бывает стартом), не читало устаревшее поле.
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
        // Сдвинувшееся тело меняет, кто кого видит: `sub_5C3A80` подписан у оригинала на ровно это событие ([`Self::recompute_combat_mode`]: насколько грубо «в конце ходьбы» это замещает).
        self.refresh_combat_mode();
        // Гейт 4: подход завершён. У оригинала это слот 6 `EntityUseManager` (`sub_56FD70`), висящий на завершении `MoveActivity`. Отложенная торговля снимается, чем бы ни кончился подход (одна цель — один клик),
        // но только если дошёл ИМЕННО тот боец: пер-тельный слот (`Self::active_movements`), чужие ходьбы хвост не трогает.
        if self
            .pending_use
            .is_some_and(|pending| pending.actor == index)
        {
            let pending = self.pending_use.take().expect("checked above");
            self.finish_use_approach(pending);
        }
        // То же для взлома: `sub_56AE20` состояние `2` → `sub_570460`. Снимается всегда, дошёл боец или нет: один клик — одна попытка.
        if self
            .pending_hack
            .is_some_and(|pending| pending.actor == index)
        {
            let pending = self.pending_hack.take().expect("checked above");
            self.finish_hack_approach(pending);
        }
        // То же для посадки: `sub_56AE20` состояние `2` → слот 3 (поворот) и слот 2 (`ShipmentActivity`). Снимается всегда.
        if self
            .pending_shipment
            .is_some_and(|pending| pending.passenger == index)
        {
            let pending = self.pending_shipment.take().expect("checked above");
            self.finish_shipment_approach(pending);
        }
        // То же для вскрытия объекта: `sub_56AE20` состояние `2` → слот 2 `sub_567E20` (`Self::finish_object_use`). Снимается всегда: один клик — одна попытка.
        if self
            .pending_object_use
            .as_ref()
            .is_some_and(|pending| pending.actor == index)
        {
            let pending = self.pending_object_use.take().expect("checked above");
            let (landed, storebox_opened) = self.finish_object_use(pending.clone());
            if storebox_opened {
                self.open_storebox_window(&pending.name);
            }
            if !landed {
                eprintln!(
                    "kdr level {}: the object use at hex {} did not land -- the actor never \
                     reached the goal, slot 2 (sub_567E20) never ran, nothing opens",
                    self.level_name, pending.goal_hex
                );
            }
        }
        // То же для полки трупа: `sub_56AE20` состояние `2` → слот 6 (`sub_56FD70`) → `Accept` → визитор `sub_572110`. Дошёл до клетки трупа — окно открыто; подход прервали — тихая отмена, один клик — одна попытка.
        if self
            .pending_corpse_use
            .as_ref()
            .is_some_and(|pending| pending.actor == index)
        {
            let pending = self.pending_corpse_use.take().expect("checked above");
            if self.try_body(pending.actor).map(|body| body.hex) == Some(pending.goal_hex) {
                self.open_corpse_shelf(pending.center);
            } else {
                eprintln!(
                    "kdr level {}: body #{} stopped short of corpse hex {} -- the approach \
                     was interrupted, Accept never runs, nothing opens (sub_570460)",
                    self.level_name, pending.actor, pending.goal_hex
                );
            }
        }
    }

    /// Покле-гексовый гейт идущей ходьбы — ответ `OpponentViewDrv`/`ReactionDrv` на вопрос слота 2 цепочки, ОДИН РАЗ НА ВОШЕДШИЙ ГЕКС (порядок `sub_5BBA40`: списать, затем спросить; `sub_5BB8B0` спрашивает тот же слот перед первым шагом —
    /// в этот момент [`Self::start_move_along`] снимает снимок известных враждебных). Ходьба без бита обоих драйверов (скриптовая `0x80020`) не спрашивается — катсцены оригинала не прерываются.
    /// Вопрос: видит ли ходок ВРАГА, которого не было в поле зрения при старте ([`ActiveMovement::known_hostiles`])? Для ходока команды 4 оригинал спрашивает карту видимости КОМАНДЫ (ctor `OpponentViewDrv` подписан на `sub_52BB60` — что видит ЛЮБОЙ боец отряда),
    /// для остальных — собственную; тест враждебности — `sub_5767A0(walker, body)` ([`Self::hostile_between`], односторонний). Первый новый враг (меньший номер тела — `begin()` `std::set`, порядок обхода `sub_5C0F20`) закрывает активность:
    /// тело встаёт на гексе, где стоит, маршрут снимается, а по биту игрока `0x8000` лента сообщений несёт строку `enemy_spotted` (ветка mode-2 `sub_5C0FF0`).
    /// Вторая половина этого момента оригинала — выстрел реакции `ReactionDrv` (`sub_5BFE50` → `sub_5AE2E0(enemy, …, 0x17087, "shoot at the walker")`) — воспроизведена на том же гейте: каждый вновь замеченный враг проходит вопрос готовности [`Self::may_react_at`] (`sub_528110`),
    /// прошедшие открывают очередь ([`Self::walk_reaction`]), насос ходьбы разряжает по выстрелу за кадр. Сам стоп — дело `OpponentViewDrv`.
    /// Гейт спрашивается у КОНКРЕТНОГО ходока (`walker`), как слот 2 цепочки — у конкретной активности. Возврат — закрыл ли гейт ходьбу (насос тогда слот не двигает); `false` — «идёт дальше».
    pub(in crate::level::scene) fn interrupt_walk_on_new_enemy(&mut self, walker: usize) -> bool {
        let Some(active) = self
            .active_movements
            .iter()
            .find(|active| active.index == walker)
        else {
            return false;
        };
        if !active.interruptible {
            return false;
        }
        let crossed = active.body.hexes_traveled();
        if crossed == active.gated_hexes {
            return false;
        }
        let live_hex = active
            .body
            .reached_hex()
            .unwrap_or_else(|| self.body(walker).hex);
        let live_position = active.body.position();
        let live_facing = active.body.facing().to_degrees();
        let known = active.known_hostiles.clone();
        // Весь набор, не только первое тело: каждый вновь замеченный враг — событие маркера (подача `sub_5C0100`), и у каждого свой вопрос готовности.
        let spotted =
            self.hostiles_in_sight_of_walk(walker, live_hex, live_position, live_facing, &known);
        let Some(enemy) = spotted.first().copied() else {
            if let Some(active) = self
                .active_movements
                .iter_mut()
                .find(|active| active.index == walker)
            {
                active.gated_hexes = crossed;
            }
            return false;
        };
        // То же событие первой встречи слышит `VisSndPlayer` ХОДОКА (`sub_583BF0`; у оригинала — переход ячейки его СОБСТВЕННОЙ строки матрицы). Любая сторона: вражеский ходок, увидев бойца отряда, говорит «enemy sighted» своей схемой.
        // Полный видимый-враждебный список — тем же вопросом, что `spotted`, но с пустой памятью (эскалации `treatment` нужна сумма опасности по ВСЕМ видимым, `sub_57FF60`).
        let visible_hostiles = self.hostiles_in_sight_of_walk(
            walker,
            live_hex,
            live_position,
            live_facing,
            &std::collections::HashSet::new(),
        );
        self.vis_snd_player_notices(walker, &spotted, &visible_hostiles);
        // Заметивший врага взгляд пишет и память: замеченный враг входит в «уже видели» ([`Self::ever_seen_hostiles`]; матрица оригинала получает ключ цели в тот же момент), и СЛЕДУЮЩИЙ маршрут мимо него уже не прерывается (n.log:554/593). Только глаза отряда.
        if self
            .try_body(walker)
            .is_some_and(|p| p.team == squad::PLAYER_TEAM)
        {
            self.ever_seen_hostiles.insert(enemy);
            // Значок замеченного врага ставится ЭТИМ ЖЕ событием ([ДИЗ sub_570650: код 1 → sub_56C300]), а не пересборкой кадра.
            self.memorize_sighted([enemy]);
        }
        // Подача `MarkerObserver` (`sub_5C0100`) на том же гейте: каждый вновь замеченный враг проходит вопрос готовности (`sub_528110`, [`Self::may_react_at`]); прошедшие открывают очередь реакции, насос ходьбы разряжает по выстрелу за кадр ([`Self::advance_walk_reaction`]).
        // Очередь ОДНА на сцену (не пер-тельная): реакция — очередь выстрелов, а у порта одна стрелковая активность.
        if self.walk_reaction.is_none() {
            let ready: Vec<usize> = spotted
                .iter()
                .copied()
                .filter(|&marker| self.may_react_at(walker, marker))
                .collect();
            if !ready.is_empty() {
                self.walk_reaction = Some(WalkReaction {
                    walker,
                    queue: ready.into(),
                });
                let names = spotted
                    .iter()
                    .map(|&body| {
                        format!(
                            "#{body}{}",
                            self.try_body(body).map_or("?", |p| p.sys_name.as_str())
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                self.tech_note(format!(
                    "reaction queue open: walker #{walker}, ready [{names}] \
                     (sub_5BFA80/sub_5BFE50, 0x17087)"
                ));
            }
        }
        self.interrupt_walk_at_hex(walker, enemy, live_hex);
        true
    }

    /// Вопрос готовности реактора, `sub_528110(walker, marker)` оригинала. Порядок вопросов — порядок тела:
    /// 1. враждебность (`sub_5767A0(walker, marker)`) уже отвечена гейтом [`Self::hostiles_in_sight_of_walk`];
    /// 2. оружие в руках (`sub_516A10(person, 1)` — ПРЕДМЕТ, не патроны; [`Self::body_weapon`]; у техники своя пушка `tech_weapon`, как у ветки слота 28);
    /// 3. поле перечитано дизассемблером: в БОЮ готовность спрашивает ОЗ, ВНЕ боя нет. [ДИЗ 0x5281C9..0x5281D8] `cmp eax(текущие_ОЗ), esi(цена режима sub_537EF0); jge готов; call sub_5C3800; test al,al; jnz готов` —
    ///    НЕ ГОТОВ ровно когда `ОЗ < цены && sub_5C3800()==0`, а `sub_5C3800()!=0` — «врагов нет», ВНЕ боя ([ДИЗ 0x5C3800..0x5C380E]: `setz` от байта `+16`, куда `sub_5C3D60` кладёт `sub_5C38F0` «есть враги»).
    ///    Тот же предикат у гейта выстрела `sub_528330` (код 3 = `gf_no_mps`) и панельного `sub_568A90` (`aui_no_movepnts`). Чтение «вне боя спрашивать, в бою нет» ([СЕГ]) было перевёрнуто и противоречило [`Self::combat_mode`], где все ОЗ-гейты кусаются именно в бою;
    /// 4. ролл реакции: `(реакция_маркера − реакция_ходока) / [`REACT_PRB_FACTOR`] > rand(0..1)` (`AIUtilsDetail::EntityReactionCalcer` ≙ [`PopulationPlacement::reaction`] + [`PopulationPlacement::reaction_bonus`]; один бросок общего генератора на маркер).
    /// Проигравший вопрос уходит в «уже известные» (set `+32` оригинала) и больше не прыгнет в очередь — бесплатно: замечание уже в `known_hostiles`/`ever_seen_hostiles` гейта.
    pub(in crate::level::scene) fn may_react_at(&mut self, walker: usize, reactor: usize) -> bool {
        let Some(placement) = self.try_body(reactor) else {
            return false;
        };
        // `sub_516A10(person, 1)` — оружие в руках; техника отвечает своей пушкой.
        let Some((weapon, _ammo)) = Self::body_weapon(placement, &self.item_tables) else {
            return false;
        };
        if self.combat_mode {
            let cost = shot::mp_cost(weapon, placement.fire_mode);
            if placement.current_mp.unwrap_or(0) < cost {
                return false;
            }
        }
        let reactor_reaction = placement.reaction.unwrap_or(0) + placement.reaction_bonus;
        let walker_reaction = self.try_body(walker).map_or(0, |walker| {
            walker.reaction.unwrap_or(0) + walker.reaction_bonus
        });
        #[expect(
            clippy::cast_precision_loss,
            reason = "the engine's own int reaction stats entering a float comparison"
        )]
        let (reactor_reaction, walker_reaction) = (reactor_reaction as f32, walker_reaction as f32);
        (reactor_reaction - walker_reaction) / REACT_PRB_FACTOR > self.rng.next_f32()
    }

    /// Один кадр очереди реакции, `sub_5BFE50` (тик `ReactionDrv`); `true` — кадр СЪЕДЕН реакцией, ходьба не продвигается. Порядок тела — оригинала:
    /// * активность выстрела (`sub_5BFE50`: `+44` ≙ [`Self::active_shot`]) играет → кадр съеден (`return 1`); доигравшую гасит [`Self::advance_active_shot`];
    /// * очередь пуста → `false`: декоратор больше кадры не ест;
    /// * иначе pop НАЧАЛА множества (меньший номер); развалившееся тело (`sub_515C40` ≙ [`Self::is_gone`]) пропускается БЕЗ съедания кадра;
    /// * у пропущенного-в-руках оружия нет → кадр съеден, выстрела нет (`return 1` мимо создания активности);
    /// * иначе выстрел В ХОДОКА существующим путём ([`Self::fire_between`] ≙ `sub_5AE2E0(реактор, время, 0x17087, цель)`: патроны, очки, трассер, урон — стандартная фабрика) и кадр съеден.
    /// Смерть ходока уничтожает очередь целиком: драйвер живёт В цепочке декораторов активности движения.
    pub(in crate::level::scene) fn advance_walk_reaction(&mut self) -> bool {
        let Some(rx) = self.walk_reaction.as_ref() else {
            return false;
        };
        let walker = rx.walker;
        if self.active_shot.is_some() {
            // `sub_5BFE50`: `*(this + 11)` играет → кадр съеден.
            return true;
        }
        if self.is_gone(walker) {
            // Тело ходока развалилось — активность движения (и её цепочка) уничтожена.
            self.walk_reaction = None;
            return false;
        }
        let mut rx = self.walk_reaction.take().expect("checked above");
        while let Some(shooter) = rx.queue.pop_front() {
            if self.is_gone(shooter) {
                // `sub_515C40` == 0 → следующий, кадр НЕ съеден.
                continue;
            }
            let armed = self
                .try_body(shooter)
                .is_some_and(|body| Self::body_weapon(body, &self.item_tables).is_some());
            if armed {
                self.fire_between(shooter, walker);
            }
            if rx.queue.is_empty() {
                self.walk_reaction = None;
            } else {
                self.walk_reaction = Some(rx);
            }
            return true;
        }
        // Очередь опустела — `sub_5BFE50` → 0, декоратор разоружается.
        false
    }

    /// Какие враждебные в поле зрения ЭТОЙ ходьбы, считая глаз ходока на его ЖИВОМ месте. Вызывающие передают набор уже известных для вычитания (пустой для снимка, собственный набор ходьбы для гейта по гексу); ответ отсортирован по номеру тела, как порядок `std::set` в обходе `sub_5C0F20`.
    /// Сводка по отряду для ходока команды 4 — тот же вопрос, что задаёт вражеский столбец [`Self::icon_frame`] («враждебный И виден кому-то из отряда»); разница — глаз ходока на ЖИВОМ гексе, а не placement ([`Self::visible_targets`] читает placement, которого идущее тело не достигло;
    /// оригинал вообще отцепляет идущее тело от сетки гексов, `sub_55D000`/`sub_55CD10`, и его vismap работает по живой мировой позиции).
    pub(in crate::level::scene) fn hostiles_in_sight_of_walk(
        &self,
        walker: usize,
        live_hex: usize,
        live_position: Vec3,
        live_facing_degrees: f32,
        known: &std::collections::HashSet<usize>,
    ) -> Vec<usize> {
        let Some(grid) = self.sealed_grid.as_ref() else {
            return Vec::new();
        };
        let Some(walker_placement) = self.try_body(walker) else {
            return Vec::new();
        };
        let squad_watch = walker_placement.team == squad::PLAYER_TEAM;
        let mut spotted: Vec<usize> = Vec::new();
        for (other, target) in self.bodies() {
            if other == walker || target.is_gone() || known.contains(&other) {
                continue;
            }
            // `sub_5767A0(ходок, тело)` — ходок считает его врагом; для команды 4 тот же вопрос, что [`Self::icon_frame`] задаёт колонкой врагов.
            let hostile = if squad_watch {
                self.is_hostile_to_player(other)
            } else {
                self.hostile_between(walker, other)
            };
            if !hostile {
                continue;
            }
            let sees = if squad_watch {
                self.bodies()
                    .filter(|&(member, placement)| {
                        member != walker
                            && placement.team == squad::PLAYER_TEAM
                            && !placement.is_gone()
                    })
                    .any(|(member, _)| self.walk_eye_sees(member, (other, target), grid))
                    || self
                        .live_spectator(walker, live_position, live_facing_degrees)
                        .is_some_and(|spectator| {
                            self.walk_eye_trace_sees(
                                &spectator,
                                walker,
                                live_hex,
                                live_position,
                                (other, target),
                                grid,
                            )
                        })
            } else {
                self.live_spectator(walker, live_position, live_facing_degrees)
                    .is_some_and(|spectator| {
                        self.walk_eye_trace_sees(
                            &spectator,
                            walker,
                            live_hex,
                            live_position,
                            (other, target),
                            grid,
                        )
                    })
            };
            if sees {
                spotted.push(other);
            }
        }
        spotted.sort_unstable();
        spotted
    }

    /// Помощник [`Self::hostiles_in_sight_of_walk`] для одного глаза СТОЯЧЕГО бойца отряда: spectator, гекс и глаз из placement — вопрос [`Self::visible_targets`] по одной цели.
    pub(in crate::level::scene) fn walk_eye_sees(
        &self,
        observer: usize,
        target: (usize, &PopulationPlacement),
        grid: &SealedGrid,
    ) -> bool {
        let Some(spectator) = self.spectator_of(observer) else {
            return false;
        };
        let observer_placement = self.body(observer);
        let observer_eye = [
            observer_placement.position[0],
            observer_placement.position[1],
            vision::eye_height(
                observer_placement.position[2],
                observer_placement.stance.is_crouching(),
            ),
        ];
        vision::body_visible_occluders(
            &spectator,
            observer_eye,
            target.1.position,
            target.1.stance.is_crouching(),
            grid,
            observer_placement.hex,
            target.1.hex,
            // Линия видимости спрашивает СОБСТВЕННЫЙ трейс запроса видимости (его маска сохраняет верхние этажи, крышки и прозрачные грани, которые геймплейный трейс отбрасывает).
            Some(&self.vision_world_trace),
            // Живые двери — вторая стадия того же запроса оригинала ([ДИЗ sub_427D40]): открытая створка луч пропускает.
            &mut |from, to| self.door_vision_occluded(from, to),
        )
    }

    /// То же для ИДУЩЕГО наблюдателя: [`vision::Spectator`] из снимка зрения при загрузке, но с ЖИВОЙ позицией и курсом; трейс — от живого глаза.
    pub(in crate::level::scene) fn walk_eye_trace_sees(
        &self,
        spectator: &vision::Spectator,
        walker: usize,
        live_hex: usize,
        live_position: Vec3,
        target: (usize, &PopulationPlacement),
        grid: &SealedGrid,
    ) -> bool {
        let walker_placement = self.body(walker);
        let observer_eye = [
            live_position[0],
            live_position[1],
            vision::eye_height(live_position[2], walker_placement.stance.is_crouching()),
        ];
        vision::body_visible_occluders(
            spectator,
            observer_eye,
            target.1.position,
            target.1.stance.is_crouching(),
            grid,
            live_hex,
            target.1.hex,
            // Собственный трейс запроса видимости, как у `walk_eye_sees`.
            Some(&self.vision_world_trace),
            // Живые двери, как у `walk_eye_sees`.
            &mut |from, to| self.door_vision_occluded(from, to),
        )
    }

    /// [`Self::spectator_of`] с переданными глазом и курсом — форма, нужная живому месту ходока ([`Self::spectator_of`] читает placement, который посреди ходьбы стоит на первом гексе маршрута).
    pub(in crate::level::scene) fn live_spectator(
        &self,
        index: usize,
        live_position: Vec3,
        live_facing_degrees: f32,
    ) -> Option<vision::Spectator> {
        let placement = self.try_body(index)?;
        let (sight_radius, sight_angle) = placement.sight?;
        let eye_xy = [live_position[0], live_position[1]];
        match placement.section {
            Section::People => Some(vision::Spectator::for_person(
                eye_xy,
                live_facing_degrees.to_radians(),
                sight_radius,
                sight_angle,
            )),
            Section::Vehicles => Some(vision::Spectator::for_tech(
                eye_xy,
                live_facing_degrees.to_radians(),
                sight_radius,
                sight_angle,
            )),
            Section::Traders => None,
        }
    }

    /// Само прерывание — что `sub_5BB8B0`/`sub_5BBA40` делают на отказе слота 2 цепочки: тело ПЕРЕПРИВЯЗЫВАЕТСЯ к гексу, на котором стоит (`sub_55CD10`; здесь — живое место, точный центр гекса: гейт срабатывает в момент пересечения),
    /// активность закрывается, маршрут гибнет с ней. Уже потраченные ОД остаются потраченными (баланс не возвращается, заметка `sub_5BBA40`); остаток маршрута не биллится. Значок врага зажигается в том же кадре: placement припаркованного тела несёт гекс обнаружения, [`Self::icon_frame`] отвечает по живым данным.
    pub(in crate::level::scene) fn interrupt_walk_at_hex(
        &mut self,
        walker: usize,
        enemy: usize,
        hex: usize,
    ) {
        // Снимается ходьба ИМЕННО ЭТОГО ходока — пер-тельный слот.
        let Some(slot) = self
            .active_movements
            .iter()
            .position(|active| active.index == walker)
        else {
            return;
        };
        let active = self.active_movements.remove(slot);
        // Обрыв замеченным врагом — тоже завершение активности (`sub_5BB8B0`/`sub_5BBA40` закрывают её на отказе, слот 1 срабатывает с `a3 == 0`): штраф по вошедшим НА МОМЕНТ ОБРЫВА гексам, ровно один раз.
        if active.run_accuracy {
            let entered = active.body.hexes_traveled();
            self.apply_run_accuracy_fall(walker, entered);
        }
        let final_position = active.body.position();
        let final_facing = active.body.facing();
        let enemy_name = self
            .try_body(enemy)
            .map(|placement| placement.sys_name.clone())
            .unwrap_or_else(|| "?".to_owned());
        let name = self
            .try_body(walker)
            .map(|placement| placement.display_name.clone())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| {
                self.try_body(walker)
                    .map(|placement| placement.sys_name.clone())
                    .unwrap_or_else(|| "?".to_owned())
            });
        // [ДАН str_res.txt `enemy_spotted` = "%s: обнаружен враг!!!"], [ДИЗ sub_5C0FF0: ветка режима 2 → `sub_56E350`] — только у слова игрока (бит `0x8000`).
        if active.spot_message {
            let line = str_res::format1(self.strings.get("enemy_spotted"), &name);
            self.post_message(line);
        }
        eprintln!(
            "kdr level {}: walk interrupted at hex {hex}: new enemy spotted \
             (body #{walker} {:?} -> #{enemy} {enemy_name:?}, route dropped)",
            self.level_name,
            self.try_body(walker).map_or("?", |p| p.sys_name.as_str()),
        );
        self.note_trace(
            "enemy_spotted",
            Some(walker),
            Some(enemy),
            format!("hex={hex} name={enemy_name:?}"),
        );
        // `[ДИЗ sub_5C0F20` → `sub_5AEB10(5, &enemy)]` — замечание ДОХОДИТ до узла ходока (код 5, «увидел нового врага»), и его thinkAttack переснимает ход (фаза 1: цель → огневая позиция → разворот → выстрел, в том же ходе).
        // Здесь пишется только пара (ходок, враг); доставляет её стороне шов [`AiWorld::take_walk_interrupt`]. Вторая половина оригинального момента — реакционный выстрел (код 4 у узла ходока + ShootActivity `0x17087` у реактора, `sub_5C0030` → `sub_5BFE50`) —
        // перенесена: очередь открывается в [`Self::interrupt_walk_on_new_enemy`], доигрывает [`Self::advance_walk_reaction`]. ДОЛГ: доставка КОДА 4 узлу ходока (писателей кода 4 в порту нет, `Interrupt`).
        // Только НЕ игровая команда: у тела игрока узла нет (`PanicPlayerImp` им не управляет, `sub_5C0F20` пишет в узел, которого у ходока-игрока нет), а номер после смерти переиспользуется — устаревшее замечание досталось бы чужому компьютерному телу.
        if self
            .try_body(walker)
            .and_then(|placement| turn::side_of_team(&placement.team))
            .is_some_and(|side| side != turn::Side::Player)
        {
            self.walk_sighting_interrupts.insert(walker, enemy);
        }
        // Хвост тот же, что у прибытия: трасса, стоп-кадр, позиция/разворот, слои, боевой режим, отложенные подходы («снимается всегда, дошёл боец или нет»).
        self.halt_walk_at_hex(walker, hex, final_position, final_facing);
    }

    /// Слот 1 `DecAccuracyDrv` (`sub_5C0720`), на завершении активности движения (`a3 == 0`), контракт §2.1:
    /// ```text
    /// d = min(trunc((счётчик-1) * accuracy_fall_factor), эффективная_точность)
    /// sub_518C80(A, -d)      -- канал точности: боевые ограничения + событие 0xF
    /// sub_514120(H, d)       -- если d > 0: долг H[68] += d (сумма для восстановления)
    /// отцепить ссылку на тело -- повторное завершение не штрафует второй раз
    /// ```
    /// Счётчик — ВЫЗОВЫ слота 2 (`sub_5C0700`), по одному на ВОШЕДШИЙ гекс: не метры, не секунды и не «просто включённый бег» ([`Self::set_gait`] ничего не списывает).
    /// Канал `A[10]` порта — сумма [`PopulationPlacement::effective_accuracy`], долг — её слагаемое [`PopulationPlacement::run_accuracy_debt`]: одно вычитание опускает канал, который читают выстрел и лист.
    /// Отцепление ссылки — `run_accuracy` снимается с активности ОДИН раз перед сбросом (штатный финиш и обрыв).
    pub(in crate::level::scene) fn apply_run_accuracy_fall(
        &mut self,
        walker: usize,
        entered_hexes: u32,
    ) {
        let Some(factor) = self.unit_inv.map(|inv| inv.accuracy_fall_factor) else {
            return;
        };
        let Some(placement) = self.try_body_mut(walker) else {
            return;
        };
        // `(счётчик - 1)`: первый вход гекса бесплатен; `trunc` — тот же `cvttss2si`.
        let raw = (entered_hexes.max(1) - 1) as f32 * factor;
        let effective = placement.effective_accuracy() as i32;
        let fall = (raw.trunc() as i32).min(effective).max(0);
        placement.run_accuracy_debt += fall;
        let debt = placement.run_accuracy_debt;
        self.note_trace(
            "run_accuracy_fall",
            Some(walker),
            None,
            format!("hexes={entered_hexes} fell={fall} debt={debt}"),
        );
    }

    /// «Доехал и встал» перед не-давимым телом: общий хвост обрыва ходьбы, тот же финиш, что у [`Self::interrupt_walk_at_hex`], без чужих сообщений. `PassDrv` (`sub_5BF570`) отвечает «нельзя» — активность кончается штатно, тело остаётся там, где его застал отказ.
    pub(in crate::level::scene) fn halt_walk_at_hex(
        &mut self,
        walker: usize,
        hex: usize,
        position: Vec3,
        facing: f32,
    ) {
        let final_position = position.to_array();
        self.note_trace(
            "walk_end",
            Some(walker),
            None,
            format!(
                "hex={hex} ({:.1},{:.1})",
                final_position[0], final_position[1]
            ),
        );
        self.just_stopped_movements.push(walker);
        if let Some(placement) = self.try_body_mut(walker) {
            placement.position = final_position;
            placement.hex = hex;
        }
        // Принудительная остановка — тоже финиш активности; на пустом балансе тот же код `7` (прибытие в advance_active_movement).
        if self
            .try_body(walker)
            .is_some_and(|placement| placement.current_mp.unwrap_or(0) <= 0)
            && self
                .try_body(walker)
                .and_then(|placement| turn::side_of_team(&placement.team))
                .is_some_and(|side| side != turn::Side::Player)
        {
            self.move_point_interruptions.insert(walker);
        }
        // Прерванная ходьба носителя — пассажиры остаются там, где он встал.
        self.carry_riders_to(walker, Some(hex), position);
        self.set_body_facing(walker, facing);
        self.anchored_overlay = None;
        self.grid_overlay_dirty = true;
        self.refresh_combat_mode();
        if self
            .pending_use
            .is_some_and(|pending| pending.actor == walker)
        {
            let pending = self.pending_use.take().expect("checked above");
            self.finish_use_approach(pending);
        }
        if self
            .pending_hack
            .is_some_and(|pending| pending.actor == walker)
        {
            let pending = self.pending_hack.take().expect("checked above");
            self.finish_hack_approach(pending);
        }
        // То же для посадки — снимается всегда, дошёл пассажир или нет.
        if self
            .pending_shipment
            .is_some_and(|pending| pending.passenger == walker)
        {
            let pending = self.pending_shipment.take().expect("checked above");
            self.finish_shipment_approach(pending);
        }
        // То же для вскрытия объекта: `sub_56AE20` состояние `2` → слот 2 `sub_567E20` (`Self::finish_object_use`). Снимается всегда: один клик — одна попытка.
        if self
            .pending_object_use
            .as_ref()
            .is_some_and(|pending| pending.actor == walker)
        {
            let pending = self.pending_object_use.take().expect("checked above");
            let (landed, storebox_opened) = self.finish_object_use(pending.clone());
            if storebox_opened {
                self.open_storebox_window(&pending.name);
            }
            if !landed {
                eprintln!(
                    "kdr level {}: the object use at hex {} did not land -- the actor never \
                     reached the goal, slot 2 (sub_567E20) never ran, nothing opens",
                    self.level_name, pending.goal_hex
                );
            }
        }
        // То же для полки трупа: снятие всегда, тихая отмена при недоходе.
        if self
            .pending_corpse_use
            .as_ref()
            .is_some_and(|pending| pending.actor == walker)
        {
            let pending = self.pending_corpse_use.take().expect("checked above");
            if self.try_body(pending.actor).map(|body| body.hex) != Some(pending.goal_hex) {
                eprintln!(
                    "kdr level {}: walk to the corpse shelf at hex {} interrupted -- the shelf \
                     never opens (one click, one attempt)",
                    self.level_name, pending.goal_hex
                );
            }
        }
    }
}

/// Нагрузка [`GameScene::active_movements`]: какое размещение идёт и его живое [`crate::logic::movement::MovingBody`].
/// Слоты пер-тельные: скриптовые ходьбы двух тел идут параллельно, как у оригинала (`MultiMoveActivity`/`|`-композиция); повторный заказ ТОМУ ЖЕ телу заменяет живую ходьбу — семантика `sub_449ED0`/`sub_448EA0` ([`GameScene::start_move_along`]).
pub(in crate::level::scene) struct ActiveMovement {
    /// Индекс в [`GameScene::bodies`] — тот же идентификатор, что в замыкании `occupant` [`GameScene::occupancy_by_hex`].
    pub(in crate::level::scene) index: usize,
    pub(in crate::level::scene) body: movement::MovingBody,
    /// Построен ли фокус камеры для этой ходьбы — слот 3 `CameramanImp` (`sub_52AB50`) вернул объект, а не `nullptr`. На саму ходьбу НЕ влияет: маска оригинала решает, наводится ли камера на ход, а не играется ли он.
    /// Объект слота 3 — [`EntityTake`]; порт строит его ([`GameScene::look_at_shown_activity`]) и едет с идущим телом ([`GameScene::advance_camera_take`]).
    pub(in crate::level::scene) camera_follows: bool,
    /// Несёт ли ходьба `PathShowDrv` — было ли в слове приказа [`crate::logic::activity::DRV_PATH_SHOW`] ([ДИЗ] `test bl,0x10` @ `0x5AD99C`).
    /// `true` только у приказов ИГРОКА ([`crate::logic::activity::MASK_MOVE_PLAYER`]): во всех словах ИИ, что читала разведка, бита нет, враг на карте серый маршрут не зажигает. Факт ходьбы, не настройка сцены: у оригинала это аргумент вызова фабрики.
    pub(in crate::level::scene) path_shown: bool,
    /// Может ли ходьбу прервать вновь замеченный враг: слово приказа несло `crate::logic::activity::DRV_SPOT_INTERRUPT` (`OpponentViewDrv` `0x100` + `ReactionDrv` `0x200`). Оба драйвера — в КАЖДОМ слове ходьбы, кроме скриптового `0x80020`: катсцена доигрывается.
    pub(in crate::level::scene) interruptible: bool,
    /// Постится ли сообщение о замеченном враге при прерывании: слово несло `crate::logic::activity::DRV_SPOT_MESSAGE` (`0x8000`, только слово игрока). [ДИЗ `sub_5C0FF0`: режим 2 → сообщение `enemy_spotted`].
    pub(in crate::level::scene) spot_message: bool,
    /// Враждебные в поле зрения при СТАРТЕ ходьбы — аналог «уже известного» набора обоих драйверов (ctor `ReactionDrv` предзаполняет его из реестра маркеров `sub_554EF0`; набор `OpponentViewDrv` стартует пустым, а ходьба не переживает собственный первый отказ, знания в ней не растут).
    /// Враг из набора гейт по гексу не триггерит, вне набора — триггерит. Для ходока отряда — sight-now ∪ [`GameScene::ever_seen_hostiles`]: предзаполнение оригинала читает строку ходока той же матрицы, ключи которой — когда-либо замеченные враги ([ДИЗ `sub_5BFA80`]); «новый» = «ни разу не виден на уровне».
    pub(in crate::level::scene) known_hostiles: std::collections::HashSet<usize>,
    /// На скольких гексах гейт уже спрашивали: оригинал спрашивает слот 2 цепочки раз на ВОШЕДШИЙ гекс (порядок `sub_5BBA40`: списать, затем спросить), не каждый кадр.
    pub(in crate::level::scene) gated_hexes: u32,
    /// Несёт ли ходьба «разрешение урона опасной зоны»: слово приказа имело [`crate::logic::activity::DRV_ZONE_DAMAGE`] ([ДИЗ] `test bl, 0x20` @ `0x5AD95D` → `PassDrv` mode 6 → бит 4 флаг-слова, при котором тик `sub_5BF2B0` наносит урон). Бит несёт каждое слово ходьбы; поле нужно, чтобы поведение следовало слову, а не константе.
    pub(in crate::level::scene) zone_damage: bool,
    /// Сколько гексов уже оплатил гейт ОГНЯ: урон пламенем — раз на ВОШЕДШИЙ гекс (`sub_5BF2B0`, «на каждом шаге»), счётчик прерывающего гейта выше не годится: скриптовая ходьба ([`activity::MASK_MOVE_SCRIPT`]) не прерывается, её [`Self::gated_hexes`] не двигается,
    /// а покадровая проверка давки превратила бы шаги сквозь огонь в КАДРЫ сквозь огонь.
    pub(in crate::level::scene) fire_billed_hexes: u32,
    /// Создаётся ли для ходьбы `DecAccuracyDrv` — три условия фабрики `sub_5AD870` разом: бит [`activity::DRV_ACCURACY_FALL`] (только игрок), ЧЕЛОВЕК и режим бега (`GraphHuman+44 == 1` — [`crate::logic::movepoints::Gait::Run`] на построении).
    /// Счётчик слота 2 (`sub_5C0700`) отдельно не хранится: тикает раз за вошедший гекс и читается раз слотом 1 на завершении — его значение и есть [`crate::logic::movement::MovingBody::hexes_traveled`].
    pub(in crate::level::scene) run_accuracy: bool,
    /// Слово заказа ЦЕЛИКОМ: пер-тельному слоту нужно различать принуждённую (скриптовую) ходьбу от обычной при ЗАМЕНЕ — защёлка `RealEntity+596` ([ДИЗ `sub_449ED0`/`sub_448EA0`]) держится ровно битом [`crate::logic::activity::DRV_FORCED_MOVER`] ([`Self::start_move_along`]).
    pub(in crate::level::scene) mask: u32,
}

/// Открытая очередь реакционного выстрела `ReactionDrv` (`sub_5BFA80`/`sub_5BFE50`), пережившая саму ходьбу. У оригинала драйвер В ЦЕПОЧКЕ декораторов активности движения (бит `0x200` слова заказа, [ДИЗ `sub_5AD870`]: `operator new(0x34)` + `call 0x5BFA80`);
/// у порта гейт закрывает активность в том же кадре, где открывает очередь, поэтому очередь здесь и доигрывается насосом ходьбы ([`Self::advance_walk_reaction`]). Последовательность та же: кадры съедаются выстрелами по одному, после опустошения декоратор их не ест (`sub_5BFE50` → 0).
pub(in crate::level::scene) struct WalkReaction {
    /// Кого стреляют — владелец цепочки `sub_5BFA80` (поле `+48`).
    pub(in crate::level::scene) walker: usize,
    /// Номера тел, готовых стрелять, в ПОРЯДКЕ МНОЖЕСТВА (`std::set` — по возрастанию; pop начала = `erase(begin())` в `sub_5BFE50`). Кормит `MarkerObserver sub_5C0100` через вопрос готовности `sub_528110` ([`Self::may_react_at`]).
    pub(in crate::level::scene) queue: std::collections::VecDeque<usize>,
}

/// `dword_703F18` `react_prb_factor = 25.0` — знаменатель ролла реакции `sub_528110`: `(реакция_реактора − реакция_ходока) / 25.0 > rand(0..1)`. Значение из парсера `sub_531020` ([ДАН], золотая таблица в заметке `sub_5275C0`: соседи `pick_up_mps_per_kg = 1.0`, `snapshot_mps_factor = 2.5` подтверждены дизассемблером).
pub(in crate::level::scene) const REACT_PRB_FACTOR: f32 = 25.0;
