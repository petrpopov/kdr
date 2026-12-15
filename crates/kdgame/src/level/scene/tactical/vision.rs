//! Тактика: видимость, обзор отряда, туман, зоны и контуры видимости.

use crate::level::scene::*;

#[cfg(test)]
thread_local! {
    pub(in crate::level::scene) static LIVE_POSE_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl GameScene {
    /// Трасса ВИДИМОСТИ уровня по настоящим треугольникам (`LevelData::vision_world_trace`): тот же тип [`WorldTrace`], построенный по маске [`vision_trace_geometry`] — верхние этажи, крыши и прозрачные/`nonsolid` грани остаются, потому что маска запроса видимости ({ДИЗ sub_581CA0} = `1`, {ДИЗ sub_425B50}) игнорирует только грани бита 0. Открыта для тех же вызывающих, что `LevelData::world_trace` (корпусные тесты, меряющие ответ боевого пути видимости).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn vision_world_trace(&self) -> &WorldTrace {
        &self.level.vision_world_trace
    }

    /// ПРОИЗВОДСТВЕННЫЙ запрос «что стоит между двумя точками» — статичная vision-трасса ПЛЮС живые двери. Отвечает вопросу оригинала `sub_521180`: октодерево (`sub_424530`) чисто → объектный проход (`sub_433BC0` → `sub_427D40`); у порта те же два источника, сведённые в один предикат.
    /// Зовётся тремя потребителями видимости (`Self::walk_eye_sees`, `Self::walk_eye_trace_sees`, `Self::visible_targets`) через [`vision::body_visible_occluders`], который зовёт дверное замыкание на КАЖДУЮ пробу цели; метод — его дверная половина и шов тестов/капчур.
    #[must_use]
    pub fn vision_occluded(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        self.level.vision_world_trace.occluded(from, to) || self.door_vision_occluded(from, to)
    }

    /// Живая дверная половина [`Self::vision_occluded`]. Для каждой анимируемой детали: forced-дверь пропускается целиком ({ДИЗ sub_427D40 @ 0x427D6A..0x427D7C}: байт `владелец+400 != 0` → объект обходится; пишут флаг только конструктор `sub_436100` нулём и `Entity::ForceOpen sub_4368E0` единицей — путь взрыва); прочая трассируется в фазе [`crate::logic::doors::Door::phase_at`]: мировая матрица = выборка дорожки × локальная матрица куска (как у `Self::door_part_pushes`, ≙ `+595`), сегмент переводится обратной — ≙ `+611` оригинала. Деталь вне реестра дверей (анимированная вывеска) стоит в позе загрузки: фазы ей никто не двигает.
    /// Публичен как ПОЛОВИНА запроса (для [`vision::body_visible_occluders`] и проверок); полный вопрос — [`Self::vision_occluded`].
    #[must_use]
    pub fn door_vision_occluded(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        self.door_parts_cross(None, from, to)
    }

    /// Пересекает ли отрезок `from → to` створку двери `name` В ЕЁ ТЕКУЩЕЙ ПОЗЕ (открытая створка уехала из проёма): мышиный выбор оригинала идёт по мешу, а не по статичной рамке. Выбитая дверь (меш снят) не пересекается.
    #[must_use]
    pub(in crate::level::scene) fn door_mesh_crossed(
        &self,
        name: &str,
        from: [f32; 3],
        to: [f32; 3],
    ) -> bool {
        self.door_parts_cross(Some(name), from, to)
    }

    /// Параметр луча `origin + direction·t` до створки двери `name` в её ТЕКУЩЕЙ позе — то же преобразование, что у [`Self::door_mesh_crossed`], но с расстоянием: курсор выбирает ближайшее. `None` — луч мимо, выбитая дверь или у имени нет анимируемых деталей.
    #[must_use]
    pub(in crate::level::scene) fn door_mesh_distance(
        &self,
        name: &str,
        origin: [f32; 3],
        direction: [f32; 3],
        max_distance: f32,
    ) -> Option<f32> {
        let mut best: Option<f32> = None;
        for (index, (part, traces)) in self
            .objects
            .anim_parts
            .iter()
            .zip(self.level.door_vision.iter())
            .enumerate()
        {
            if !part.name.eq_ignore_ascii_case(name) {
                continue;
            }
            let Some(poses) = part_poses(
                &self.objects.doors,
                &self.objects.anim_parts,
                index,
                self.world.clock_seconds,
            ) else {
                continue;
            };
            for (trace, &(_, inverse)) in traces.iter().zip(poses.iter()) {
                let local_origin = inverse.transform_point3(glam::Vec3::from(origin));
                let local_direction = inverse.transform_vector3(glam::Vec3::from(direction));
                // Параметр луча сохраняется при аффинной матрице: направление переводится как вектор, не нормируется.
                if let Some(hit) = trace.cast(
                    local_origin.to_array(),
                    local_direction.to_array(),
                    max_distance,
                ) {
                    best = Some(best.map_or(hit.distance, |known: f32| known.min(hit.distance)));
                }
            }
        }
        best
    }

    /// Общее тело [`Self::door_vision_occluded`] и [`Self::door_mesh_crossed`]: детали (все или одного имени) в живой фазе, отрезок переводится обратной матрицей.
    fn door_parts_cross(&self, only: Option<&str>, from: [f32; 3], to: [f32; 3]) -> bool {
        for (index, (part, traces)) in self
            .objects
            .anim_parts
            .iter()
            .zip(self.level.door_vision.iter())
            .enumerate()
        {
            if only.is_some_and(|name| !part.name.eq_ignore_ascii_case(name)) {
                continue;
            }
            let Some(poses) = part_poses(
                &self.objects.doors,
                &self.objects.anim_parts,
                index,
                self.world.clock_seconds,
            ) else {
                continue;
            };
            for (trace, &(_, inverse)) in traces.iter().zip(poses.iter()) {
                let local_from = inverse.transform_point3(glam::Vec3::from(from));
                let local_to = inverse.transform_point3(glam::Vec3::from(to));
                if trace.occluded(local_from.to_array(), local_to.to_array()) {
                    return true;
                }
            }
        }
        false
    }

    /// Где тело ПО-НАСТОЯЩЕМУ: идущее тело живёт на [`ActiveMovement::body`], а [`PopulationPlacement`](crate::logic::placement::PopulationPlacement) дописывается лишь по концу ходьбы ([`Self::entity_world_position`]). Оригинал считает видимость по живой позиции (маркер идущего тела сидит на нём, `UpdateVisMapDrv` пересчитывает на каждом гексе).
    /// Возвращает позицию, гекс и курс в градусах; `None`, если тела нет.
    pub(in crate::level::scene) fn live_pose(&self, index: usize) -> Option<LivePose> {
        #[cfg(test)]
        LIVE_POSE_CALLS.set(LIVE_POSE_CALLS.get() + 1);
        let placement = self.try_body(index)?;
        if let Some(active) = self.movement.active.iter().find(|a| a.index == index) {
            return Some(LivePose {
                position: active.body.position().to_array(),
                hex: active.body.reached_hex().unwrap_or(placement.hex),
                facing_degrees: active.body.facing().to_degrees(),
            });
        }
        Some(LivePose {
            position: placement.position,
            hex: placement.hex,
            facing_degrees: placement.facing_degrees,
        })
    }

    /// Видит ли хоть один боец отряда тело `target` СЕЙЧАС (по живым позам) — вопрос ячейки матрицы видимости `sub_5853B0`, ленивый: трассируется только эта цель.
    pub(in crate::level::scene) fn squad_sees_body(&self, target: usize) -> bool {
        self.bodies()
            .filter(|(index, placement)| {
                placement.team == squad::PLAYER_TEAM && !self.is_gone(*index) && *index != target
            })
            .any(|(member, _)| self.sees_any_matching(member, |other| other == target))
            // Брошенные камеры команды видят наравне с бойцами: `CameraSpectator` слот 6 (`sub_527D20`) отвечает в той же матрице видимости, что `EntitySpectator` бойца.
            || (!self.inflight.cameras.is_empty()
                && self
                    .camera_seen_bodies(squad::PLAYER_TEAM)
                    .contains(&target))
    }

    /// ≙ `UpdateVisMapDrv` (бит `2` слова ходьбы, `sub_5C0C30`/`sub_5C0C80` → `sub_555740`/`sub_5557C0`): на КАЖДОМ гексе пересчитать, видит ли отряд ходока — флаг «нарисован» (`graph+8`, `sub_548450`) ставится на том гексе, где ходок вошёл в обзор, даже посреди мгновенного прохода.
    /// На чужом ходу флаг следует за текущей видимостью (`PlayerTeamSpectator` слот 6 `sub_585720`: пересчёт `sub_5ACED0`), на ходу игрока увиденное остаётся ([`Self::observe_squad_sight`]). Первая встреча враждебного — то же событие «ячейка стала 1» (значок, память «уже видели»); остальное кадровое наблюдение доделает в конце кадра.
    /// Дешёвый вариант полного наблюдения: одно тело, одна трасса на бойца отряда (цена O(отряд) на гекс).
    pub(in crate::level::scene) fn refresh_walker_sight(&mut self, walker: usize) {
        if self
            .try_body(walker)
            .is_none_or(|placement| placement.team == squad::PLAYER_TEAM)
        {
            return;
        }
        if self.squad_sees_body(walker) {
            self.sighting.drawn_marks.insert(walker);
            if self.is_hostile_to_player(walker) && self.sighting.ever_seen.insert(walker) {
                self.memorize_sighted([walker]);
            }
        } else if !self.player_side_has_the_turn() {
            self.sighting.drawn_marks.remove(&walker);
        }
    }

    /// Замеченных врагов в [`Sighting::enemy_icon_roster`] — порт события «цель
    /// появилась» спектатора ({ДИЗ sub_570650: код 1 → sub_56C300}): «ещё нет в списке»
    /// (`sub_465100`) и «враждебна» (`sub_576130`; гарантирована входом); порядок = порядок
    /// замечания, номер на значке порядковый ({ДИЗ sub_464BE0: `sprintf("%d", len+1)`});
    /// появившиеся одним кадром — сортировкой номеров тел (у оригинала по одному, порядок задаёт
    /// шина).
    pub(in crate::level::scene) fn memorize_sighted(
        &mut self,
        sighted: impl IntoIterator<Item = usize>,
    ) {
        // Замечание бойцом — `sub_5ACC60` (счётчик стороны 4 ++, байт маркера := 1): тело нарисовано с этого момента, не с конца кадра.
        let sighted: Vec<usize> = sighted.into_iter().collect();
        self.sighting.drawn_marks.extend(sighted.iter().copied());
        // Флаг хода игрока (`PlayerTeamSpectator+0x14`): на чужом ходу ячейка 0, значка нет.
        if !self.squad_turn_flag() {
            return;
        }
        for index in sighted {
            if !self.sighting.enemy_icon_roster.contains(&index) {
                self.sighting.enemy_icon_roster.push(index);
            }
        }
    }

    /// Кадровое наблюдение «что отряд видит»: держит список значков и память «уже видели» ([`Sighting::ever_seen`]) в согласии с видимой картиной БЕЗ ходьбы — враг, вошедший в поле зрения сам (патруль), замечается как замеченный на маршруте: у оригинала оба случая — одно событие «ячейка стала 1» ({ДИЗ sub_5853B0: события 1/2 только при смене значения}, ключ цели вставляется при первой встрече, `sub_554FE0`).
    /// Список значков ведётся по ячейке строки `PlayerTeamSpectator` ([`Self::squad_icon_cell`]): событие 1 (0→1) добавляет в хвост, событие 2 (1→0) снимает ({ДИЗ sub_570650}: код 1 → `sub_56C300`, код 2 → `sub_56E6F0` → `sub_466260`). На ходу игрока ячейка = «нарисован»: обрыв обзора её не роняет (байт маркера снимает только пересчёт `sub_5ACED0`), значок и тело остаются до конца хода. Конец хода игрока (`{4,1}`, {ДИЗ sub_585A10}) обнуляет флаг `+0x14` и пересчитывает всю строку — гаснут ВСЕ значки; начало (`{4,0}`) зажигает заново нарисованных, с новыми номерами. Отношения ({ДИЗ sub_5738A0}) читают ту же ячейку (`sub_554F60`) и действуют только при ячейке 1; восстановление `sub_55DD70` — по `sub_5ACCD0(4)`. Значка у врага, которого отряд сейчас не рисует, у оригинала не бывает.
    /// Зовётся из [`Self::tick`] раз в кадр; стоимость — один проход видимости отряда, тот же вопрос, который [`Self::icon_frame`] задаёт на отрисовке.
    pub(in crate::level::scene) fn observe_squad_sight(&mut self) {
        let hostile: HashSet<usize> = self
            .bodies()
            .map(|(index, _)| index)
            .filter(|index| self.is_hostile_to_player(*index))
            .collect();
        let mut seen_now: HashSet<usize> = HashSet::new();
        // Все чужие тела, которые видит команда: рендер прячет и мирных ({ДИЗ sub_548450} через маркер), поэтому вопрос шире враждебных.
        let mut seen_all: HashSet<usize> = HashSet::new();
        // Тот же проход, но с памятью, КТО именно видит: `VisSndPlayer` (`sub_583BF0`) слушает видимость КАЖДОГО тела, не только отряда как целого. Тела команды игрока: враждебная часть списка уходит в «enemy sighted»/`treatment`; параллельный мелкий запрос — «pretty girl» (стриптизёрши ГРАЖДАНСКИЕ, во враждебный фильтр не попадают, а трассировать ради них всех дорого; предикат отсекает всё, кроме пары схем на карте).
        let mut observers: Vec<(usize, Vec<usize>)> = Vec::new();
        let player_bodies: Vec<usize> = self
            .bodies()
            .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
            .map(|(index, _)| index)
            .collect();
        // Лучи всех бойцов — одним пакетом (параллельно, когда их много); результат применяется ниже по порядку бойцов.
        let seen_by_member = self.visible_bodies_batch(
            &player_bodies,
            |_, other| {
                self.try_body(other)
                    .is_some_and(|placement| placement.team != squad::PLAYER_TEAM)
            },
            SightMode::Auto,
        );
        for (index, seen) in player_bodies.into_iter().zip(seen_by_member) {
            if let Some(all) = seen {
                seen_all.extend(all.iter().copied());
                let targets: Vec<usize> = all
                    .into_iter()
                    .filter(|other| hostile.contains(other))
                    .collect();
                if !hostile.is_empty() {
                    seen_now.extend(targets.iter().copied());
                    observers.push((index, targets));
                }
            }
        }
        // Брошенные камеры команды: каждое чужое тело в их обзоре видно команде так же, как увиденное бойцом ({ПСК sub_527D20}, слот 6 `CameraSpectator`). Голосов наблюдателя у камеры нет (`observers` не пополняется).
        for index in self.camera_seen_bodies(squad::PLAYER_TEAM) {
            seen_all.insert(index);
            if hostile.contains(&index) {
                seen_now.insert(index);
            }
        }
        // Флаг маркера: на ходу игрока увиденное остаётся, на чужом — пересчёт по живому зрению.
        if self.player_side_has_the_turn() {
            self.sighting.drawn_marks.extend(seen_all.iter().copied());
        } else {
            self.sighting.drawn_marks = seen_all;
        }
        if !seen_now.is_empty() {
            // Первая встреча — одно событие на обоих потребителей: память гейта хода и список значков.
            if self.sighting.cells_stale {
                let fresh: Vec<usize> = seen_now
                    .iter()
                    .copied()
                    .filter(|index| !self.sighting.ever_seen.contains(index))
                    .collect();
                self.sighting.fresh_sightings.extend(fresh);
            }
            self.sighting.ever_seen.extend(seen_now.iter().copied());
        }
        // Реплики наблюдения отряда — по-кадровое событие обнаружения (у оригинала — переход ячейки матрицы видимости в `1`); повторную видимость отсеет карта «уже отреагированных» (`vis_snd_player_notices`).
        for (observer, visible) in observers {
            self.vis_snd_player_notices(observer, &visible, &visible);
            let strippers: Vec<usize> = self
                .visible_bodies_matching(observer, |other| {
                    self.try_body(other)
                        .is_some_and(|placement| sound::is_pretty_girl_scheme(&placement.sys_name))
                })
                .unwrap_or_default();
            if !strippers.is_empty() {
                self.vis_snd_player_notices(observer, &strippers, &visible);
            }
        }
        // Память наблюдателей умирает вместе с телом (наблюдатель висит на сущности, `sub_57F3B0` строится на неё): записи исчезнувших тел вычищаются.
        let gone: Vec<usize> = self
            .voices
            .vis_memory
            .keys()
            .copied()
            .filter(|index| self.is_gone(*index))
            .collect();
        for index in gone {
            self.voices.vis_memory.remove(&index);
        }
        let gone: Vec<usize> = self
            .voices
            .shoot_state
            .keys()
            .copied()
            .filter(|index| self.is_gone(*index))
            .collect();
        for index in gone {
            self.voices.shoot_state.remove(&index);
        }
        // Список = враги, чья ячейка строки `PlayerTeamSpectator` равна 1 ([`Self::squad_icon_cell`]): снятие — событие 2 (ячейка 1→0, `sub_570650` → `sub_56E6F0`), добавление — событие 1, порядок — порядок добавления.
        let dimmed: Vec<usize> = self
            .sighting
            .enemy_icon_roster
            .iter()
            .copied()
            .filter(|index| !hostile.contains(index) || !self.squad_icon_cell(*index))
            .collect();
        self.sighting
            .enemy_icon_roster
            .retain(|index| !dimmed.contains(index));
        // Столбцы матрицы пересчитываются по порядку сущностей (`sub_5557C0` на `{4,0}`): одновременно вспыхнувшие — по номеру тела.
        let mut fresh: Vec<usize> = hostile
            .iter()
            .copied()
            .filter(|index| {
                self.squad_icon_cell(*index) && !self.sighting.enemy_icon_roster.contains(index)
            })
            .collect();
        fresh.sort_unstable();
        self.sighting.enemy_icon_roster.extend(fresh);
        // ≙ события сущности 1/6 → `sub_56E8A0` → `sub_4662C0` (снять панель): честные гашения списка взлома — только смерть/уход (`is_gone`). Смена команды НАЗАД гасителем у оригинала не служит (обработчик слушает 1/6/11 и не подписан на 3), порт её не спрашивает; «перевербовать» робота у оригинала нельзя (`sub_5287F0` в сторону 4 необратим, см. hack.rs).
        let hacked_gone: Vec<usize> = self
            .sighting
            .hack_vehicle_roster
            .iter()
            .copied()
            .filter(|index| self.is_gone(*index))
            .collect();
        self.sighting
            .hack_vehicle_roster
            .retain(|index| !hacked_gone.contains(index));
        // Тот же проход кормит музыку. Вход `sub_50E110` — ключи строки командного spectator'а матрицы с ячейкой `1` ({ДИЗ `0x50E15B..0x50E180`: фильтр `byte_707180`}) и отношением «враг» ({ДИЗ `0x50E1C1`: `sub_576130 == 1`}). Ячейка ({ДИЗ `sub_585720`}) — «нарисован И ход игрока» ([`Self::squad_icon_cell`]), набор — её единицы среди враждебных. Смена набора ≙ события 1/2 ячейки → оповещение spectator'а (`sub_510340`): взводит пересчёт опасности на следующем опросе плеера.
        let mut danger_set: Vec<usize> = self
            .sighting
            .drawn_marks
            .iter()
            .copied()
            .filter(|index| hostile.contains(index) && self.squad_icon_cell(*index))
            .collect();
        danger_set.sort_unstable();
        if danger_set != self.sighting.squad_hostiles {
            self.sighting.squad_hostiles = danger_set;
            self.audio.music.notice_danger_change();
        }
        self.sighting.seen_danger.live = self
            .sighting
            .squad_hostiles
            .iter()
            .map(|index| self.try_body(*index).map_or(0, |body| body.danger_points))
            .sum();
    }

    /// Туман войны — РЕНДЕР-ГЕЙТ чужих тел: не рисуется (ни в проходе тел, ни тенью, ни подписью, ни курсорным пиком) любое тело не из команды игрока, у которого нет флага маркера [`Sighting::drawn_marks`] — ни враждебное, ни мирное, ни NPC. {ДИЗ} слот 6 маркера `sub_581620` → `sub_548450` ставит видимость узла по флагу «виден команде 4»; бит 2 `dword_7049F8` (катсцена) показывает всё.
    /// Флаг ставит замечание любым бойцом команды и держит его до конца хода игрока; на чужом ходу пересчёт по счётчикам (`sub_5ACED0`) оставляет только видимое сейчас — см. [`Self::observe_squad_sight`]. Труп — то же тело по номеру.
    /// ⚠️ Не установлено: привязка событий `{4,0}`/`{4,1}` к началу/концу хода игрока выведена из `sub_557150`/`sub_585A10` (отправитель — кольцо ходов), без живого замера оригинала {ВЫВ}.
    #[must_use]
    pub(in crate::level::scene) fn fog_hidden_characters(&self) -> Vec<usize> {
        // В первой катсцене новой игры штурмовики и техника ИСЧЕЗАЛИ (речь идёт, камера наводится) — гейт гасил «невиданных» и под занавесом. У оригинала катсцена показывает всех: пока скрипт ведёт игру, туман не действует; кинокамера к тому же помечает цель увиденной ([`Self::advance_camera_take`]).
        if self.ui.scene_mode.is_active() {
            return Vec::new();
        }
        self.bodies()
            .filter(|(index, _)| self.fog_hides_body(*index))
            .filter_map(|(index, _)| self.drawn_body(index))
            .collect()
    }

    /// Рисуемые тела, у которых дроссель анимации `Person::update` не действует: `+0x249` («нарисовано», не спрятано туманом) И `+0x248` («в кадре», [`Self::body_in_frame`]) {ДИЗ 0x44B02F..0x44B040}. Остальные проверяют конец клипа раз в `0.333` с.
    #[must_use]
    pub(in crate::level::scene) fn unthrottled_characters(&self) -> Vec<usize> {
        self.bodies()
            .filter(|(index, _)| !self.fog_hides_body(*index) && self.body_in_frame(*index))
            .filter_map(|(index, _)| self.drawn_body(index))
            .collect()
    }

    /// Флаг `PlayerTeamSpectator+0x14` ({ДИЗ sub_5854A0}: ctor пишет `1`; {ДИЗ sub_585A10}: событие кольца `{4,0}` (ход игрока начался) → `1`, `{4,1}` (кончился) → `0`, оба раза с пересчётом всей строки `sub_5557C0(spectator, 2)`). До первого хода — `1`, как после конструктора.
    #[must_use]
    pub(in crate::level::scene) fn squad_turn_flag(&self) -> bool {
        self.turn
            .ring
            .current_side_code()
            .is_none_or(|code| code == turn_ring::PLAYER_SIDE_CODE)
    }

    /// Ячейка строки `PlayerTeamSpectator` для тела — {ДИЗ sub_585720} (слот 6, его зовёт значение отношения `sub_585900` для всех кодов, кроме 4):
    /// ```text
    /// сторона цели == 4                       → 0
    /// !sub_5ACCD0(4)  (байт стороны 4 маркера && счётчик скрытия +0x24 == 0) → 0
    /// [this+0x14] (ход игрока)                → 1   (byte_707180 == 1)
    /// иначе sub_5ACED0(4) (байт := счётчик>0)  → 0
    /// ```
    /// Байт стороны 4 — флаг «нарисован» [`Sighting::drawn_marks`]: ставит его первое замечание бойцом (`sub_5ACC60`), снимает пересчёт по счётчику (`sub_5ACED0`). Ячейка = «нарисован И ход игрока»: значок врага горит, ровно пока тело нарисовано на ходу игрока, а конец хода игрока гасит все значки (событие 2 на каждую ячейку).
    #[must_use]
    pub(in crate::level::scene) fn squad_icon_cell(&self, index: usize) -> bool {
        self.squad_turn_flag()
            && !self.is_gone(index)
            && self.sighting.drawn_marks.contains(&index)
            && self
                .try_body(index)
                .is_some_and(|placement| placement.team != squad::PLAYER_TEAM)
    }

    /// Тот же вопрос по индексу РАЗМЕЩЕНИЯ (не рисуемого) — для пика и подписей, ходящих номерами сущностей; двойной перевод ([`Self::drawn_body`]) не нужен: тезка без рисуемого тела в кадр не попадёт.
    #[must_use]
    pub(in crate::level::scene) fn fog_hides_body(&self, index: usize) -> bool {
        if self.ui.scene_mode.is_active() {
            return false;
        }
        self.try_body(index)
            .is_some_and(|placement| placement.team != squad::PLAYER_TEAM)
            && !self.sighting.drawn_marks.contains(&index)
    }

    /// Строит [`vision::Spectator`] для тела с номером `index` по его загрузочному снимку [`PopulationPlacement::sight`](crate::logic::placement::PopulationPlacement::sight). `None`, если `index` вне диапазона, снимка `sight` нет ([`Section::Traders`] или неразрешённый `sys_name`) или [`Section`] не зритель (в [`vision::Spectator`] отображаются лишь [`Section::People`]/[`Section::Vehicles`], как в [`vision::spectator_for`]).
    #[must_use]
    pub(in crate::level::scene) fn spectator_of(&self, index: usize) -> Option<vision::Spectator> {
        let placement = self.try_body(index)?;
        let (sight_radius, sight_angle) = placement.sight?;
        let eye_xy = [placement.position[0], placement.position[1]];
        let facing = placement.facing_degrees.to_radians();
        match placement.section {
            Section::People => Some(vision::Spectator::for_person(
                eye_xy,
                facing,
                sight_radius,
                sight_angle,
            )),
            Section::Vehicles => Some(vision::Spectator::for_tech(
                eye_xy,
                facing,
                sight_radius,
                sight_angle,
            )),
            Section::Traders => None,
        }
    }

    /// Номера всех ДРУГИХ сущностей, которых тело `index` видит сейчас ([`crate::logic::vision::body_visible`]) — минимальная проводка «кого видит выбранное тело»; живого тумана/кэша за ней нет (у оригинала тоже, см. `logic::vision`), ответ свежий на каждый вызов. `None`, если [`World::sealed_grid`] недоступна или [`Self::spectator_of`] даёт `None`. Проходит через [`LevelData::world_trace`], то есть решает по настоящим треугольникам; обход по рёбрам сетки остаётся запасным ([`vision::body_visible`]), когда [`LevelData::world_trace`] пуста (уровень без `general/basis`).
    #[must_use]
    pub(in crate::level::scene) fn visible_bodies(&self, index: usize) -> Option<Vec<usize>> {
        self.visible_bodies_matching(index, |_| true)
    }

    /// [`Self::visible_bodies`], суженный до целей, которые принимает `keep`, по номеру сущности: собранный итератор [`Self::visible_targets`].
    #[must_use]
    pub(in crate::level::scene) fn visible_bodies_matching(
        &self,
        index: usize,
        keep: impl Fn(usize) -> bool,
    ) -> Option<Vec<usize>> {
        // Тот же ответ, что у ленивого [`Self::visible_targets`], но трассы пары считаются пакетом (параллельно, когда их много).
        self.visible_bodies_batch(&[index], |_, other| keep(other), SightMode::Auto)
            .pop()
            .flatten()
    }

    /// Вопрос [`Self::visible_bodies_matching`] до «да/нет», вычисляемый ЛЕНИВО: останавливается на первой подошедшей цели, не трассируя остальные (сбор всего списка ради `!is_empty()` платил полной трассой по каждому телу после первого видимого). Больше не обслуживает [`Self::recompute_combat_mode`]: боевой предикат оригинала слагаемого видимости не содержит. `false` (не `None`), когда нет сетки или [`Self::spectator_of`] для `index`: тело, которое не может смотреть, никого не видит.
    #[must_use]
    pub(in crate::level::scene) fn sees_any_matching(
        &self,
        index: usize,
        keep: impl Fn(usize) -> bool,
    ) -> bool {
        self.visible_targets(index, keep)
            .is_some_and(|mut targets| targets.next().is_some())
    }

    /// Всё, что запрос видимости берёт у наблюдателя `index` ОДИН раз: сетка, живая поза, конус, глаз по живой стойке, режим сканера доремастера. `None` — нет сетки/тела/позы/зрения. Общее начало ленивого [`Self::visible_targets`] и пакетного [`Self::visible_bodies_batch`].
    pub(in crate::level::scene) fn sight_observer(
        &self,
        index: usize,
    ) -> Option<SightObserver<'_>> {
        let grid = self.world.sealed_grid.as_ref()?;
        let observer = self.try_body(index)?;
        // ЖИВАЯ поза наблюдателя: идущий боец смотрит из своего текущего места, а не из точки старта маршрута ([`Self::live_pose`]).
        let pose = self.live_pose(index)?;
        let spectator =
            self.live_spectator(index, Vec3::from_array(pose.position), pose.facing_degrees)?;
        let from_hex = pose.hex;
        // ЖИВАЯ стойка наблюдателя (`PopulationPlacement::stance`, пишется через [`Self::set_stance`]): литерал `false` стоил приседающему телу падения глаза `1.8 → 1.2` (`vision::eye_height`, дизассемблировано). Путь выстрела ([`Self::fire_between`]) уже читал настоящую стойку для дула и прицела — иначе рост приседшего тела зависел бы от того, смотрит оно или стреляет.
        let observer_eye = [
            pose.position[0],
            pose.position[1],
            vision::eye_height(pose.position[2], observer.stance.is_crouching()),
        ];
        // Сканер доремастера (`game.exe` `sub_58F7D0`/`sub_58F930`): активный предмет-сканер у наблюдателя снимает стены для людей и торговцев в его обычном конусе ([`vision::body_in_cone`]). Режим — по игре сцены; спрашивается один раз на вызов.
        let scanner_xray = crate::core::scanner_mode::scanner_mode(self.level.assets.game())
            == crate::core::scanner_mode::ScannerMode::PreRemaster
            && Self::active_item_slot_of(observer, carried::class::SCANNER).is_some();
        Some(SightObserver {
            grid,
            spectator,
            observer_eye,
            from_hex,
            scanner_xray,
        })
    }

    /// Общее тело двух методов выше: каждое другое размещение, которое принимает `keep` и которое тело `index` видит сейчас, ЛЕНИВЫМ итератором — трассируется только то, что вытянули. `keep` идёт ДО трассы — вся суть метода: `vision::body_visible` кончается трассой окклюзии по [`LevelData::world_trace`], на порядок самой дорогой частью пути, поэтому вызывающий, которому нужна часть тел (`Self::ai_target_for`: только враждебные), обязан сказать это здесь, а не фильтровать ответ потом (так платили полной трассой за каждое дружественное и гражданское тело карты, чтобы выбросить результат).
    #[must_use]
    pub(in crate::level::scene) fn visible_targets<'a>(
        &'a self,
        index: usize,
        keep: impl Fn(usize) -> bool + 'a,
    ) -> Option<impl Iterator<Item = usize> + 'a> {
        let SightObserver {
            grid,
            spectator,
            observer_eye,
            from_hex,
            scanner_xray,
        } = self.sight_observer(index)?;
        let mut doors = None;
        Some(
            self.bodies()
                .filter(move |&(other_index, _)| other_index != index && keep(other_index))
                .filter(move |&(other_index, target)| {
                    // ЖИВАЯ поза цели: идущая цель видна там, где она сейчас.
                    let target_pose = self.live_pose(other_index).unwrap_or(LivePose {
                        position: target.position,
                        hex: target.hex,
                        facing_degrees: target.facing_degrees,
                    });
                    if scanner_xray && target.section != Section::Vehicles {
                        return vision::body_in_cone(
                            &spectator,
                            target_pose.position,
                            target.stance.is_crouching(),
                        );
                    }
                    vision::body_visible_occluders(
                        &spectator,
                        observer_eye,
                        target_pose.position,
                        // ЖИВАЯ стойка ЦЕЛИ: верхняя точка выборки `vision::sample_points` стоит на высоте глаз приседа, приседшее тело труднее увидеть над низкой стеной — для того присед и нужен.
                        target.stance.is_crouching(),
                        grid,
                        from_hex,
                        target_pose.hex,
                        // Собственная трасса запроса видимости: её маска оставляет грани, которые игровая трасса отбрасывает (см. [`LevelData::vision_world_trace`]).
                        Some(&self.level.vision_world_trace),
                        // Живые двери, как у `walk_eye_sees`.
                        &mut |from, to| {
                            doors
                                .get_or_insert_with(|| self.sight_doors())
                                .occluded(from, to)
                        },
                    )
                })
                .map(|(other_index, _)| other_index),
        )
    }

    /// ≙ пролог `sub_56A420`: итоговый флаг конусов — ИЛИ липкого бита кнопки 9 (`Sighting::zones_sticky`, `GameForm+40` бит 2) и удержания `L` (`byte_70DC88[DIK 0x26]`, `PressedKeys::l`). Оригинал пересчитывает его КАЖДЫЙ кадр и пишет `sub_547CC0(0, …)`; здесь то же — читатели спрашивают заново.
    #[must_use]
    pub fn visibility_zones_on(&self) -> bool {
        self.sighting.zones_sticky || self.input.pressed.l
    }

    /// ≙ слот 22 сущности `sub_443FA0` (`0x443FA0`) — контур зоны зрения адресата, тот же вызов,
    /// что кормит рендер ([`ContourStroke`] из [`ConeContour::points`](crate::level::visibility_cone::ConeContour::points)). Адресат — КАЖДОЕ
    /// нарисованное тело со зрением, не только выделенное: `{ДИЗ}` `sub_401950` обходит вектор мира
    /// и при поднятых флагах зовёт слот 22 каждой. Гейты `sub_443FA0`: «нарисована» (`+585`) — есть
    /// [`Self::drawn_body`]; «не труп» (`+344 != 128`) — [`PopulationPlacement::is_gone`](crate::logic::placement::PopulationPlacement::is_gone) ложно;
    /// «оба радиуса не ноль» ({ВЫВ} из тела `sub_443FA0`) — есть [`PopulationPlacement::sight`](crate::logic::placement::PopulationPlacement::sight); «в
    /// кадре» (`+584`) НЕ моделируется (фрустум — забота GPU). Геометрия —
    /// [`visibility_cone::cone_contour`]: дуга через полный FOV вокруг курса + замыкающая дуга
    /// внутреннего радиуса («замочная скважина», зона предиката `sub_5800B0`); радиус ДЕЙСТВУЮЩИЙ
    /// (`A[14] + A.float[26]`): `sight_radius` плюс бонус Sight
    /// ([`PopulationPlacement::sight_bonus`](crate::logic::placement::PopulationPlacement::sight_bonus), имплант зрения — писатель `sub_516CD0` через
    /// `sub_516F50`), как лист персонажа; позиция и курс живые (`Self::entity_world_position`).
    #[must_use]
    pub fn visibility_cone_contours(&self) -> Vec<visibility_cone::ConeContour> {
        if !self.visibility_zones_on() {
            return Vec::new();
        }
        // Идущих тел несколько: конус каждого едет по ЕГО живой позе.
        let walkers: std::collections::BTreeMap<usize, ([f32; 3], f32)> = self
            .active_movement_transforms()
            .into_iter()
            .map(|(index, position, facing)| (index, (position, facing)))
            .collect();
        self.body_numbers()
            .filter_map(|index| {
                // Гейт «нарисована»: перевод «размещение → рисуемое» знает только сцена.
                self.drawn_body(index)?;
                let placement = self.try_body(index)?;
                if placement.is_gone() {
                    return None; // гейт «не труп»
                }
                let (sight_radius, sight_angle) = placement.sight?;
                let (position, facing_degrees) = match walkers.get(&index) {
                    Some((position, facing)) => (*position, *facing),
                    None => (placement.position, placement.facing_degrees),
                };
                let inner_radius = match placement.section {
                    Section::People => vision::PERSON_INNER_RADIUS,
                    Section::Vehicles => vision::TECH_INNER_RADIUS,
                    // Гейт «оба радиуса не ноль» для торговца всегда ложен: зрения у него нет вовсе.
                    Section::Traders => return None,
                };
                Some(visibility_cone::cone_contour(
                    index,
                    position,
                    facing_degrees.to_radians(),
                    // ДЕЙСТВУЮЩИЙ радиус: база + бонус канала (имплант и levelup-писатель `receive_implant_bonus` пишут туда же).
                    sight_radius + placement.sight_bonus,
                    inner_radius,
                    sight_angle.to_radians(),
                ))
            })
            .collect()
    }
}

/// Живая поза тела ([`GameScene::live_pose`]): позиция, гекс и курс в градусах.
#[derive(Debug, Clone, Copy)]
pub(in crate::level::scene) struct LivePose {
    pub(in crate::level::scene) position: [f32; 3],
    pub(in crate::level::scene) hex: usize,
    pub(in crate::level::scene) facing_degrees: f32,
}

/// Живые матрицы кусков детали `index` из `parts`: мировая (выборка дорожки в фазе двери × локальная матрица куска, ≙ `+595`) и обратная (≙ `+611`). `None` — дверь выбита ({ДИЗ sub_427D40 @ 0x427D6A}), деталь обходится. Деталь вне реестра дверей стоит в фазе 0. Общая для лучей видимости, огня и курсора: матрицы кешируются по фазе ([`doors::Doors::cached_poses`]), на луч остаются только два преобразования точек.
pub(in crate::level::scene) fn part_poses(
    doors: &doors::Doors,
    parts: &[AnimatedPart],
    index: usize,
    clock_seconds: f32,
) -> Option<std::rc::Rc<[doors::PartPose]>> {
    let part = parts.get(index)?;
    let phase = match doors.get(&part.name) {
        Some(door) if door.forced => return None,
        Some(door) => door.phase_at(clock_seconds),
        None => 0.0,
    };
    Some(doors.cached_poses(index, parts.len(), phase, || {
        let sampled = part.tracks.sample_matrix(phase * part.tracks.duration());
        part.draws
            .iter()
            .map(|(_, local)| {
                let world = engine_matrix3_to_glam(mat_mul(&sampled, local));
                (world, world.inverse())
            })
            .collect()
    }))
}
