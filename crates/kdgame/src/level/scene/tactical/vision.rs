//! Тактика: видимость, обзор отряда, туман, зоны и контуры видимости.

use crate::level::scene::*;

impl GameScene {
    /// Трасса ВИДИМОСТИ уровня по настоящим треугольникам ([`Self::vision_world_trace`]): тот же тип [`WorldTrace`], построенный по маске [`vision_trace_geometry`] — верхние этажи, крыши и прозрачные/`nonsolid` грани остаются, потому что маска запроса видимости ([ДИЗ sub_581CA0] = `1`, [ДИЗ sub_425B50]) игнорирует только грани бита 0. Открыта для тех же вызывающих, что [`Self::world_trace`] (корпусные тесты, меряющие ответ боевого пути видимости).
    #[must_use]
    pub fn vision_world_trace(&self) -> &WorldTrace {
        &self.vision_world_trace
    }

    /// ПРОИЗВОДСТВЕННЫЙ запрос «что стоит между двумя точками» — статичная vision-трасса ПЛЮС живые двери. Отвечает вопросу оригинала `sub_521180`: октодерево (`sub_424530`) чисто → объектный проход (`sub_433BC0` → `sub_427D40`); у порта те же два источника, сведённые в один предикат.
    /// Зовётся тремя потребителями видимости ([`Self::walk_eye_sees`], [`Self::walk_eye_trace_sees`], [`Self::visible_targets`]) через [`vision::body_visible_occluders`], который зовёт дверное замыкание на КАЖДУЮ пробу цели; метод — его дверная половина и шов тестов/капчур.
    #[must_use]
    pub fn vision_occluded(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        self.vision_world_trace.occluded(from, to) || self.door_vision_occluded(from, to)
    }

    /// Живая дверная половина [`Self::vision_occluded`]. Для каждой анимируемой детали: forced-дверь пропускается целиком ([ДИЗ sub_427D40 @ 0x427D6A..0x427D7C]: байт `владелец+400 != 0` → объект обходится; пишут флаг только конструктор `sub_436100` нулём и `Entity::ForceOpen sub_4368E0` единицей — путь взрыва); прочая трассируется в фазе [`crate::logic::doors::Door::phase_at`]: мировая матрица = выборка дорожки × локальная матрица куска (как у [`Self::door_part_pushes`], ≙ `+595`), сегмент переводится обратной — ≙ `+611` оригинала. Деталь вне реестра дверей (анимированная вывеска) стоит в позе загрузки: фазы ей никто не двигает.
    /// Публичен как ПОЛОВИНА запроса (для [`vision::body_visible_occluders`] и проверок); полный вопрос — [`Self::vision_occluded`].
    #[must_use]
    pub fn door_vision_occluded(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        for (part, traces) in self.anim_parts.iter().zip(self.door_vision.iter()) {
            let phase = match self.doors.get(&part.name) {
                Some(door) if door.forced => continue,
                Some(door) => door.phase_at(self.clock_seconds),
                None => 0.0,
            };
            let sampled = part.tracks.sample_matrix(phase * part.tracks.duration());
            for (trace, (_, local)) in traces.iter().zip(&part.draws) {
                let world = engine_matrix3_to_glam(mat_mul(&sampled, local));
                let inverse = world.inverse();
                let local_from = inverse.transform_point3(glam::Vec3::from(from));
                let local_to = inverse.transform_point3(glam::Vec3::from(to));
                if trace.occluded(local_from.to_array(), local_to.to_array()) {
                    return true;
                }
            }
        }
        false
    }

    /// Оба списка иконок кадра — видимые ВРАГИ (`EnemyIconMgr`, `GameScreen+148`) и взламываемая ТЕХНИКА (`HackVehicleMgr`, `GameScreen+152`); раскладка — в [`crate::level::enemy_icons`], здесь критерии отбора. [ДИЗ] `sub_56C300` (`0x56C300`) — критерий врага: отношение к сущности `"player"` равно «враг» **и** его видит отряд. [ДИЗ] `sub_570D30` (`0x570D30`) — критерий техники: `vehicle_size == robot` (`0x570D7B` → `0x517302`: `cmp [ecx+0x34], 1` / `sete al`) **и** маска команды РОВНО `player` (`0x570D86` → `sub_516670`, `cmp eax, 4` / `jne` @ `0x570D8B`; `2` = enemy, `8` = civilian). Видимость роли для техники не играет, список не зависит ни от чьего поля зрения.
    /// [ВЫВОД] как критерии читаются в порте:
    /// * «враг» — [`turn::side_of_team`]` == Some(`[`turn::Side::Enemy`]`)`, единственное понятие сторон у порта (то же приближение, что в [`Self::recompute_combat_mode`]: настоящей таблицы отношений фракций там нет);
    /// * «виден отряду» — ОБЪЕДИНЕНИЕ [`Self::visible_bodies_matching`] по телам [`squad::PLAYER_TEAM`], как в [`Self::recompute_combat_mode`] (готового «кого видит отряд» нет);
    /// * «техника в списке» — [`PopulationPlacement::is_vehicle`] и [`PopulationPlacement::is_robot`] (`sub_517300`, `tech.txt::type == robot`) **и** `team == `[`squad::PLAYER_TEAM`]: без команды один взломанный робот зажигал иконки всех роботов карты;
    /// * «жёлтая рамка техники» — `self.selected == Some(index)`, «эта машина и есть ТЕКУЩЕЕ выделенное тело» (`sub_572F80`/`sub_571F50` через `ActiveContext::SetActive` `0x51F950` → событие `11` → `sub_570CE0`); признаком «взломана» быть не может: не-взломанных в списке нет по построению, флаг был бы константой.
    /// ⚠️ Подсветка врага и его наличие в списке — РАЗНЫЕ условия: наличие держится с первого замечания до смерти/смены враждебности ([`Self::enemy_icon_roster`]), жёлтая рамка — только когда врага видит [`Self::selected`] сейчас.
    /// ОТСТУПЛЕНИЕ: мёртвые тела исключены из ОБОИХ списков — решение порта: критерии про смерть молчат, но оригинал ведёт списки по СОБЫТИЯМ (спавн/деспавн), а порт техники пересобирает перебором и иначе оставил бы иконку на трупе. Для ВРАГОВ колонка строится из [`Self::enemy_icon_roster`] — списка-состояния на событиях замечания ([`Self::memorize_sighted`], [`Self::observe_squad_sight`]), он сам вычитает мёртвых и невраждебных; фильтр ниже — страховка кадра (мёртвый в кадр не попал бы: ctor-восстановление `sub_55DD70` идёт по ключам матрицы, а ключи умершего снимают `sub_5553C0`/`sub_555470`).
    /// ОТСТУПЛЕНИЕ: у порта нет событийной модели видимости — [`Self::visible_bodies`] считается заново на каждый вызов, кеша и тумана войны нет. Для врагов это устранено (список держится между кадрами по правилам оригинала, теряется только видимость — значок остаётся); для ТЕХНИКИ расхождение сильнее: оригинал ведёт СПИСОК (см. [`crate::level::enemy_icons`]), порт — предикат. `seen_by_selected` — живая видимость выбранного, тогда как оригинал читает ячейку строки выделенного (тот же ленивый кэш, [ДИЗ sub_56EF20]); пофайловых строк тумана у порта нет.
    /// Ниже — док `memorize_sighted`: дописать замеченных врагов в список значков ([`Self::enemy_icon_roster`]) — порт-эквивалент события «цель появилась» командного спектатора ([ДИЗ sub_570650: код 1 → sub_56C300]) с двумя условиями: «ещё нет в списке» (`sub_465100`) и «враждебна» (`sub_576130`; здесь гарантирована — все точки входа передают только что увиденных врагов). Порядок = порядок замечания, номер на значке — порядковый ([ДИЗ sub_464BE0: `sprintf("%d", len+1)`]). Появившиеся одним кадром дописываются сортировкой номеров тел — единственный детерминированный порядок группового события (у оригинала события приходят по одному, порядок задавала бы шина).
    pub(in crate::level::scene) fn memorize_sighted(
        &mut self,
        sighted: impl IntoIterator<Item = usize>,
    ) {
        for index in sighted {
            if !self.enemy_icon_roster.contains(&index) {
                self.enemy_icon_roster.push(index);
            }
        }
    }

    /// Кадровое наблюдение «что отряд видит»: держит список значков и память «уже видели» ([`Self::ever_seen_hostiles`]) в согласии с видимой картиной БЕЗ ходьбы — враг, вошедший в поле зрения сам (патруль), замечается как замеченный на маршруте: у оригинала оба случая — одно событие «ячейка стала 1» ([ДИЗ sub_5853B0: события 1/2 только при смене значения], ключ цели вставляется при первой встрече, `sub_554FE0`).
    /// Из списка вычитаются только честные гашения оригинала: тело умерло/исчезло (ключи умершего с матрицы снимают `sub_5553C0`/`sub_555470`, [ДИЗ sub_582180], [ДИЗ sub_5C6960]; значок снимает событие 2 → `sub_466260`); тело перестало быть враждебным ([ДИЗ sub_5738A0: `sub_576130(entity) != 1` → `sub_56E6F0`]).
    /// Возврат враждебности значок ВОЗВРАЩАЕТ и БЕЗ повторной видимости: добавление `sub_56C300` спрашивает только «ещё нет в списке» ([ДИЗ `0x56C3CA..0x56C3D1`]) и «враждебна» ([ДИЗ `0x56C3DB..0x56C3E3`]), обработчик отношений добавляет СОБЫТИЕМ вверх ([ДИЗ sub_5738A0: `0x5738FA` → `0x57390C`]), восстановление из ключей матрицы ([ДИЗ sub_55DD70: `0x55DE32..0x55DE53`]) тоже без видимости. Три ветки сходятся в «когда-то виденный ∩ враждебный ∩ живой», поэтому пополнение идёт по [`Self::ever_seen_hostiles`] (≙ ключи матрицы), а не по одному `seen_now`.
    /// Потеря видимости значок НЕ снимает: формула значения ([ДИЗ sub_585720]) не содержит «виден сейчас», событию 2 неоткуда взяться на одной потере ЛОС. Зовётся из [`Self::tick`] раз в кадр; стоимость — один проход видимости отряда, тот же вопрос, который [`Self::icon_frame`] задаёт на отрисовке.
    pub(in crate::level::scene) fn observe_squad_sight(&mut self) {
        let hostile: HashSet<usize> = self
            .bodies()
            .map(|(index, _)| index)
            .filter(|index| self.is_hostile_to_player(*index))
            .collect();
        let mut seen_now: HashSet<usize> = HashSet::new();
        // Тот же проход, но с памятью, КТО именно видит: `VisSndPlayer` (`sub_583BF0`) слушает видимость КАЖДОГО тела, не только отряда как целого. Тела команды игрока: враждебная часть списка уходит в «enemy sighted»/`treatment`; параллельный мелкий запрос — «pretty girl» (стриптизёрши ГРАЖДАНСКИЕ, во враждебный фильтр не попадают, а трассировать ради них всех дорого; предикат отсекает всё, кроме пары схем на карте).
        let mut observers: Vec<(usize, Vec<usize>)> = Vec::new();
        if !hostile.is_empty() {
            for (index, _) in self
                .bodies()
                .filter(|(_, placement)| placement.team == squad::PLAYER_TEAM)
            {
                if let Some(targets) =
                    self.visible_bodies_matching(index, |other| hostile.contains(&other))
                {
                    seen_now.extend(targets.iter().copied());
                    observers.push((index, targets));
                }
            }
        }
        if !seen_now.is_empty() {
            // Первая встреча — одно событие на обоих потребителей: память гейта хода и список значков.
            self.ever_seen_hostiles.extend(seen_now.iter().copied());
        }
        // Реплики наблюдения отряда — по-кадровое событие обнаружения (у оригинала — переход ячейки матрицы видимости в `1`); повторную видимость отсеет карта «уже отреагированных» (`vis_snd_player_notices`).
        for (observer, visible) in observers {
            self.vis_snd_player_notices(observer, &visible, &visible);
            let strippers: Vec<usize> = self
                .visible_bodies_matching(observer, |other| {
                    self.try_body(other).is_some_and(|placement| {
                        sound::PRETTY_GIRL_SCHEMES.contains(&placement.sys_name.as_str())
                    })
                })
                .unwrap_or_default();
            if !strippers.is_empty() {
                self.vis_snd_player_notices(observer, &strippers, &visible);
            }
        }
        // Память наблюдателей умирает вместе с телом (наблюдатель висит на сущности, `sub_57F3B0` строится на неё): записи исчезнувших тел вычищаются.
        let gone: Vec<usize> = self
            .vis_voice_memory
            .keys()
            .copied()
            .filter(|index| self.is_gone(*index))
            .collect();
        for index in gone {
            self.vis_voice_memory.remove(&index);
        }
        let gone: Vec<usize> = self
            .shoot_voice_state
            .keys()
            .copied()
            .filter(|index| self.is_gone(*index))
            .collect();
        for index in gone {
            self.shoot_voice_state.remove(&index);
        }
        // Пополнение из ПАМЯТИ, а не из кадра: возврат враждебности (или глобальное включение {4,0}) возвращает значок и невидимому врагу — у трёх ветвей добавления оригинала слагаемого видимости нет (см. док выше).
        let mut fresh: Vec<usize> = self
            .ever_seen_hostiles
            .iter()
            .copied()
            .filter(|index| hostile.contains(index) && !self.enemy_icon_roster.contains(index))
            .collect();
        fresh.sort_unstable();
        self.enemy_icon_roster.extend(fresh);
        let dimmed: Vec<usize> = self
            .enemy_icon_roster
            .iter()
            .copied()
            .filter(|index| self.is_gone(*index) || !self.is_hostile_to_player(*index))
            .collect();
        self.enemy_icon_roster
            .retain(|index| !dimmed.contains(index));
        // ≙ события сущности 1/6 → `sub_56E8A0` → `sub_4662C0` (снять панель): честные гашения списка взлома — только смерть/уход (`is_gone`). Смена команды НАЗАД гасителем у оригинала не служит (обработчик слушает 1/6/11 и не подписан на 3), порт её не спрашивает; «перевербовать» робота у оригинала нельзя (`sub_5287F0` в сторону 4 необратим, см. hack.rs).
        let hacked_gone: Vec<usize> = self
            .hack_vehicle_roster
            .iter()
            .copied()
            .filter(|index| self.is_gone(*index))
            .collect();
        self.hack_vehicle_roster
            .retain(|index| !hacked_gone.contains(index));
        // Тот же проход кормит музыку. Сумма `danger_points` по ВИДИМЫМ врагам — вход `sub_50E110` (у оригинала changer сам ходит по ключам видимости spectator'а и суммирует веса записей; у порта набор уже собран здесь тем же вопросом, что значки). Смена НАБОРА видимых ≙ оповещение spectator'а (`sub_510340`): взводит пересчёт опасности на следующем опросе плеера.
        let mut seen_sorted: Vec<usize> = seen_now.iter().copied().collect();
        seen_sorted.sort_unstable();
        if seen_sorted != self.squad_seen_hostiles {
            self.squad_seen_hostiles = seen_sorted;
            self.music.notice_danger_change();
        }
        self.squad_seen_danger = seen_now
            .iter()
            .map(|index| self.try_body(*index).map_or(0, |body| body.danger_points))
            .sum();
    }

    /// Туман войны — РЕНДЕР-ГЕЙТ незамеченных врагов («на картах видно всех врагов и NPC, так в ориге не бывает»). Враждебное тело ([`Self::is_hostile_to_player`]), которого отряд ЕЩЁ НИ РАЗУ не видел на этой карте, не рисуется — ни в проходе тел, ни тенью, ни подписью, ни курсорным пиком.
    /// Память — [`Self::ever_seen_hostiles`] («уже видели», ≙ ключи матрицы видимости): не чистится при потере прямой видимости, поэтому «увиденный однажды рисуется и дальше» — «уже известные префилятся» (`sub_554EF0`/`sub_5556A0`, обход строки матрицы) и та же память, что у списка значков («потеря видимости значок НЕ снимает»). Видимость пересчитывает [`Self::observe_squad_sight`] раз в кадр.
    /// Только ВРАЖДЕБНЫЕ: значки оригинал ведёт только по врагам (`EnemyIconMgr`), и корпус не даёт места, где мирного прятали бы от рендера. Труп незамеченного врага тоже скрыт (единое правило по номеру тела); увиденный и убитый остаётся в кадре.
    /// ⚠️ Точный механизм «матрица → отрисовка» у оригинала корпусом не пинуется (рендер-гейт `sub_443EA0` читает `+584`/`+585`, чьи писатели — спавн/смерть/сцена); поведение задано решением владельца: «не рисовать невиданных», без «чёрных клеток» тумана (только гейт сущностей).
    #[must_use]
    pub(in crate::level::scene) fn fog_hidden_characters(&self) -> Vec<usize> {
        // В первой катсцене новой игры штурмовики и техника ИСЧЕЗАЛИ (речь идёт, камера наводится) — гейт гасил «невиданных» и под занавесом. У оригинала катсцена показывает всех: пока скрипт ведёт игру, туман не действует; кинокамера к тому же помечает цель увиденной ([`Self::advance_camera_take`]).
        if self.scene_mode.is_active() {
            return Vec::new();
        }
        self.bodies()
            .filter(|(index, _)| {
                self.is_hostile_to_player(*index) && !self.ever_seen_hostiles.contains(index)
            })
            .filter_map(|(index, _)| self.drawn_body(index))
            .collect()
    }

    /// Тот же вопрос по индексу РАЗМЕЩЕНИЯ (не рисуемого) — для пика и подписей, ходящих номерами сущностей; двойной перевод ([`Self::drawn_body`]) не нужен: тезка без рисуемого тела в кадр не попадёт.
    #[must_use]
    pub(in crate::level::scene) fn fog_hides_body(&self, index: usize) -> bool {
        if self.scene_mode.is_active() {
            return false;
        }
        self.is_hostile_to_player(index) && !self.ever_seen_hostiles.contains(&index)
    }

    /// Строит [`vision::Spectator`] для тела с номером `index` по его загрузочному снимку [`PopulationPlacement::sight`]. `None`, если `index` вне диапазона, снимка `sight` нет ([`Section::Traders`] или неразрешённый `sys_name`) или [`Section`] не зритель (в [`vision::Spectator`] отображаются лишь [`Section::People`]/[`Section::Vehicles`], как в [`vision::spectator_for`]).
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

    /// Номера всех ДРУГИХ сущностей, которых тело `index` видит сейчас ([`crate::logic::vision::body_visible`]) — минимальная проводка «кого видит выбранное тело»; живого тумана/кэша за ней нет (у оригинала тоже, см. `logic::vision`), ответ свежий на каждый вызов. `None`, если [`Self::sealed_grid`] недоступна или [`Self::spectator_of`] даёт `None`. Проходит через [`Self::world_trace`], то есть решает по настоящим треугольникам; обход по рёбрам сетки остаётся запасным ([`vision::body_visible`]), когда [`Self::world_trace`] пуста (уровень без `general/basis`).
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
        Some(self.visible_targets(index, keep)?.collect())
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

    /// Общее тело двух методов выше: каждое другое размещение, которое принимает `keep` и которое тело `index` видит сейчас, ЛЕНИВЫМ итератором — трассируется только то, что вытянули. `keep` идёт ДО трассы — вся суть метода: `vision::body_visible` кончается трассой окклюзии по [`Self::world_trace`], на порядок самой дорогой частью пути, поэтому вызывающий, которому нужна часть тел (`Self::ai_target_for`: только враждебные), обязан сказать это здесь, а не фильтровать ответ потом (так платили полной трассой за каждое дружественное и гражданское тело карты, чтобы выбросить результат).
    #[must_use]
    pub(in crate::level::scene) fn visible_targets<'a>(
        &'a self,
        index: usize,
        keep: impl Fn(usize) -> bool + 'a,
    ) -> Option<impl Iterator<Item = usize> + 'a> {
        let grid = self.sealed_grid.as_ref()?;
        let observer = self.try_body(index)?;
        let spectator = self.spectator_of(index)?;
        let from_hex = observer.hex;
        // ЖИВАЯ стойка наблюдателя (`PopulationPlacement::stance`, пишется через [`Self::set_stance`]): литерал `false` стоил приседающему телу падения глаза `1.8 → 1.2` (`vision::eye_height`, дизассемблировано). Путь выстрела ([`Self::fire_between`]) уже читал настоящую стойку для дула и прицела — иначе рост приседшего тела зависел бы от того, смотрит оно или стреляет.
        let observer_eye = [
            observer.position[0],
            observer.position[1],
            vision::eye_height(observer.position[2], observer.stance.is_crouching()),
        ];
        Some(
            self.bodies()
                .filter(move |&(other_index, _)| other_index != index && keep(other_index))
                .filter(move |&(_, target)| {
                    vision::body_visible_occluders(
                        &spectator,
                        observer_eye,
                        target.position,
                        // ЖИВАЯ стойка ЦЕЛИ: верхняя точка выборки `vision::sample_points` стоит на высоте глаз приседа, приседшее тело труднее увидеть над низкой стеной — для того присед и нужен.
                        target.stance.is_crouching(),
                        grid,
                        from_hex,
                        target.hex,
                        // Собственная трасса запроса видимости: её маска оставляет грани, которые игровая трасса отбрасывает (см. [`Self::vision_world_trace`]).
                        Some(&self.vision_world_trace),
                        // Живые двери, как у `walk_eye_sees`.
                        &mut |from, to| self.door_vision_occluded(from, to),
                    )
                })
                .map(|(other_index, _)| other_index),
        )
    }

    /// ≙ пролог `sub_56A420`: итоговый флаг конусов — ИЛИ липкого бита кнопки 9 ([`Self::visibility_zones_sticky`], `GameForm+40` бит 2) и удержания `L` (`byte_70DC88[DIK 0x26]`, [`PressedKeys::l`]). Оригинал пересчитывает его КАЖДЫЙ кадр и пишет `sub_547CC0(0, …)`; здесь то же — читатели спрашивают заново.
    #[must_use]
    pub fn visibility_zones_on(&self) -> bool {
        self.visibility_zones_sticky || self.pressed.l
    }

    /// ≙ слот 22 сущности, `sub_443FA0` (`0x443FA0`) — контур зоны зрения каждого адресата, тот же вызов, что кормит рендер ([`ContourStroke`] на GPU собирается из [`ConeContour::points`] в `render`). Адресат — КАЖДОЕ нарисованное тело со зрением, не только выделенный: `[ДИЗ]` `sub_401950` обходит весь вектор мира и при поднятых флагах зовёт слот 22 каждой сущности. Гейты `sub_443FA0`:
    /// * «нарисована» (`+585`, `recon-voice-on-weapon-and-highlight.md` §3.6) — есть [`Self::drawn_body`] (торговцы/несобранные скины не рисуются);
    /// * «не труп» (`+344 != 128`, §3.7) — [`PopulationPlacement::is_gone`] ложно;
    /// * «оба радиуса не ноль» ([ВЫВ] из тела `sub_443FA0`) — есть [`PopulationPlacement::sight`], нулевое/неразрешённое зрение контура не даёт;
    /// * «в кадре» (`+584`) НЕ моделируется: фрустумное отсечение — забота GPU-кадра (контуры вне кадра просто не видны).
    /// Геометрия — [`visibility_cone::cone_contour`]: дуга зрения через полный FOV вокруг курса + замыкающая дуга внутреннего радиуса («замочная скважина» — граница зоны предиката `sub_5800B0`). Радиус ДЕЙСТВУЮЩИЙ (`A[14] + A.float[26]`): `sight_radius` плюс бонус канала Sight ([`PopulationPlacement::sight_bonus`], в том числе имплант зрения, писатель `sub_516CD0` через `sub_516F50`), как читает лист персонажа; позиция и курс живые ([`Self::entity_world_position`] и ходок), чтобы конус ехал вместе с телом.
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
