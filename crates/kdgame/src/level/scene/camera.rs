//! Камера сцены: позы, фокус, взятие в кадр, вид от лица, ввод и успокоение.

use crate::level::scene::*;

impl GameScene {
    /// Ставит камеру в точную позу вместо габаритов уровня. Углы в ГРАДУСАХ, как у `-pose` и `KDR_CAPTURE_POSE`.
    pub fn set_camera_pose(&mut self, pose: [f32; 5]) {
        self.rig.set_pose(&self.world.prepared.bounds, pose);
    }

    /// Наводит камеру на слот точки перехода `point` (1..=8) для `-entry N` ([`crate::core::cli::LaunchOptions::entry`]) вместо точных координат `-pose`. Гексы слота — из `Models/<level>.grid` (`logic::transitions::CrossingPoints`), читаются из `World::grid` (разобран один раз при загрузке для населения, не перечитывается),
    /// кадрируются как [`Camera::from_bounds`] кадрирует уровень при старте: отсутствующий или вырожденный участок деградирует к тому же консервативному запасному варианту, что у уровня с пустыми габаритами.
    /// При любом сбое (нет `.grid`, не разобрался, нет слота) сообщает причину и оставляет камеру как поставила `load` — отладочное удобство не должно ронять загрузку.
    pub fn aim_camera_at_entry(&mut self, point: u8) -> Result<(), String> {
        let Some(grid) = self.world.grid.as_ref() else {
            let reason = self
                .level
                .grid_diagnostic
                .as_deref()
                .unwrap_or("no grid available");
            return Err(format!("-entry {point}: {reason}"));
        };
        let crossing_points = CrossingPoints::from_grid(grid);
        let hexes = crossing_points.hexes(point);
        if hexes.is_empty() {
            return Err(format!(
                "-entry {point}: level {:?} has no crossing point {point}",
                self.level.name
            ));
        }
        let centers: Vec<Point3> = hexes
            .iter()
            .map(|&index| Point3(grid.hexes[index].center))
            .collect();
        // То же, что в `Self::set_camera_pose`: настройка переживает объект камеры.
        let camera_speed = self.rig.camera.camera_speed();
        // И клип-плоскости (глобальная структура `0x70E784` оригинала).
        let clip_planes = self.rig.camera.clip_planes();
        self.rig.camera = Camera::from_bounds(&obb_from_points(&centers));
        self.rig.camera.set_camera_speed(camera_speed);
        self.rig.camera.set_clip_planes(clip_planes);
        Ok(())
    }

    /// Гекс якоря слоёв `front`/`path` отладочного тактического оверлея — ПЕРВОЕ тело, которое и в команде игрока, и тело ([`Section::People`]), в порядке обхода. Зеркалит комбинированный фильтр [`Squad::is_member`] И [`Squad::form`] (`team == PLAYER_TEAM && section == Section::People`), а не один [`Squad::is_member`]:
    /// тот проверяет только `team`, а строка `team == "player"` может быть машиной или торговцем (`Squad::form`); с одним `Squad::is_member` оверлей мог бы встать на припаркованную машину, а не на человека. `None` — нет сетки или никто из команды не расставлен телом.
    #[must_use]
    pub(in crate::level::scene) fn squad_anchor_hex(&self) -> Option<usize> {
        self.bodies()
            .find(|(_, placement)| {
                placement.team == squad::PLAYER_TEAM && placement.section == Section::People
            })
            .map(|(_, placement)| placement.hex)
    }

    /// На чём фокусируется камера по просьбе игрока: позиция выбранного, а без выбора — якорное тело отряда. Запасной вариант — целый дефект живого прогона: на входе порт никого не выбирал, `Space` целился в `Self::selected == None` и ничего не делал, поэтому первый проход камеры измерил идеальный фокус и выпустил мёртвую клавишу
    /// (харнесс выбирал тело первым, игра — никогда). ⚠️ Входит ли ОРИГИНАЛ на уровень с уже выбранным отрядом — UNRESOLVED, поэтому выбор не выдумывается: `Self::selected` не трогается, отвечаем только на вопрос камеры.
    #[must_use]
    pub(in crate::level::scene) fn focus_subject_position(&self) -> Option<[f32; 3]> {
        // Через [`Self::entity_world_position`], а не размещение: иначе `Пробел` во время ходьбы наводит камеру на клетку, с которой боец УЖЕ ушёл.
        let index = self.world.selected.or_else(|| {
            self.bodies()
                .find(|(_, placement)| {
                    placement.team == squad::PLAYER_TEAM && placement.section == Section::People
                })
                .map(|(number, _)| number)
        })?;
        // Сидящего камера показывает через его НОСИТЕЛЯ («Space сфокусировался на месте, где я посадил хакера в трамвай, а не на трамвае»): «где сидящий» у оригинала решается запросом носителя, и фокус вслед за кольцом выделения ([`Self::selection_ring_sprites`]) едет с машиной.
        let index = self.carrier_of(index).unwrap_or(index);
        self.entity_world_position(index)
    }

    pub(in crate::level::scene) fn toggle_person_camera(&mut self) {
        if self.rig.camera.attached_body().is_some() {
            self.rig.leave_person();
            self.cursor.pick_dirty = true;
            return;
        }
        let Some(index) = self.first_selected_squad_body() else {
            // Отладочное состояние камеры — только stderr ([`Self::tech_note`]).
            self.tech_note("вид из глаз: никто не выделен");
            return;
        };
        let bone = self
            .try_body(index)
            .map(|placement| placement.view_bone.clone())
            .unwrap_or_default();
        if bone.is_empty() {
            self.tech_note("вид из глаз: у этого тела нет кости view_bone");
            return;
        }
        self.rig.enter_person(index);
        self.cursor.pick_dirty = true;
    }

    /// ≙ `sub_4B84E0`, покадровый слот стратегии: вернуть камеру на кость после того, как популяция позирована в этом кадре. `true`, если поза записана (вызывающий инвалидирует то, что инвалидирует смена позы).
    /// ⚠️ Отсутствующая матрица кости — НЕ повод отцепляться: в первом кадре после кнопки популяция ещё не позирована, `SkinPass::character_bone_world` отвечает `None`, и режим сбрасывался, не нарисовав кадра («вид из глаз: кость пропала»). Оригинал проверяет кость ОДИН раз при присоединении (гейт `sub_444E70` в `sub_4B7C10`),
    /// покадровый `sub_4B84E0` берёт то, что есть. У порта покадровый ответ может отсутствовать кадр при переключении клипа: отсутствующая матрица оставляет позу как была, режим — как был. Режим кончается сам только когда тело ушло из популяции: сидеть в голове нечему.
    pub(in crate::level::scene) fn drive_person_camera(&mut self) -> bool {
        let Some(index) = self.rig.camera.attached_body() else {
            return false;
        };
        let Some(bone) = self
            .try_body(index)
            .map(|placement| placement.view_bone.clone())
            .filter(|bone| !bone.is_empty())
        else {
            self.rig.leave_person();
            // Отладочное состояние камеры — только stderr ([`Self::tech_note`]).
            self.tech_note("вид из глаз: тела больше нет, камера свободна");
            return true;
        };
        // ⛔ `character_bone_world` индексирует РИСУЕМЫЕ тела, `attached_body` — тела сцены: перевод обязателен (`Self::drawn_body`), иначе камера садилась бы в чужую голову.
        let Some(drawn) = self.drawn_body(index) else {
            return false;
        };
        let Some(world) = self
            .world
            .gpu
            .as_ref()
            .and_then(|gpu| gpu.character_bone_world(drawn, &bone))
        else {
            return false;
        };
        self.rig.camera.set_person_pose(world);
        true
    }

    /// Цикл этажей под именем кнопки HUD — `sub_570080`, код, который запускают и виджет `roof`, и клавиша `Home`.
    pub(in crate::level::scene) fn toggle_roofs(&mut self) {
        self.world.floor_visibility = match self.world.floor_visibility {
            FloorVisibility::All => FloorVisibility::GroundOnly,
            FloorVisibility::GroundOnly => FloorVisibility::All,
        };
    }

    /// Наведение камеры на ТЕЛО, а не точку — единственное место порта, знающее про метр подъёма ([`EntityTake::focus_point`]). У оригинала два РАЗНЫХ обращения, дающих разную точку:
    /// * на СУЩНОСТЬ — `Cameraman` (`sub_52B850`), слот 2 → визитёр `AIUtilsDetail::EntityFocus` (`sub_530660`), он поднимает точку на метр: `{ДИЗ} 0x530684 movss xmm0, [ebp-4]; 0x530689 addss xmm0, [0x68210C] (= 1.0)`, `[ebp-4]` — ТРЕТЬЯ доля точки (`z`); `{ДИЗ} 0x53067F call 0x546990` кладёт точку тела в `[ebp-0xC]`;
    /// * на ТОЧКУ — устройство камеры (`sub_54F580`), слот 2, без прибавки. Так идёт скриптовый `camfocus` (`PoL::CameraFocusAct`, `sub_633E20` зовёт `sub_546990` и НИЧЕГО не прибавляет), поэтому `Self::camera_move_to` остаётся на «сырой» точке.
    /// Метр меняет не только высоту кадра: поиск стороны (`sub_4939E0`) стреляет шестнадцатью лучами ИЗ ЭТОЙ ЖЕ точки ([`Self::focus_clearance`]), от пола луч упирается совсем не туда, куда от груди.
    /// ⚠️ Прибавка применялась в двух местах из девяти — только в «прицепе» камеры; заход на уровень, `Space`, слот отряда, портрет, реплика и первый кадр наводились от ПОЛА: дефект «написано, зовётся не отовсюду», ради которого `tools/check_wiring.py`.
    pub(in crate::level::scene) fn center_camera_on_body(&mut self, position: [f32; 3]) {
        self.center_camera_on_body_over(position, Camera::LOOK_AT_SECONDS);
    }

    /// [`Self::center_camera_on_body`] с явной длительностью перелёта.
    pub(in crate::level::scene) fn center_camera_on_body_over(
        &mut self,
        position: [f32; 3],
        seconds: f32,
    ) {
        self.center_camera_on_over(EntityTake::focus_point(position), seconds);
    }

    /// Ставит одну мировую точку в середину вида — см. [`CameraRig::center_on`]; смена позы вне сравнения до/после в `Self::tick` — см. список инвалидаций в доке `Self::cursor_pick_dirty`.
    pub(in crate::level::scene) fn center_camera_on_over(
        &mut self,
        position: [f32; 3],
        seconds: f32,
    ) {
        self.rig.center_on(position, seconds);
        self.cursor.pick_dirty = true;
    }

    /// Просвет луча от `target` к `candidate` — см. [`CameraRig::focus_clearance`].
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub(in crate::level::scene) fn focus_clearance(
        &self,
        target: glam::Vec3,
        candidate: glam::Vec3,
    ) -> Option<f32> {
        self.rig.focus_clearance(target, candidate)
    }

    /// ПЕРВЫЙ кадр езды камеры на наблюдаемой активности — `LookAt` в момент построения плюс [`EntityTake`], что его перевыдаёт ([`Self::advance_camera_take`]). ≙ слот 3 `CameramanImp` (`sub_52AB50`): камеру он не двигает, а СТРОИТ `AIUtilsDetail::EntityTake{period 0.2, target = body}` и отдаёт активности;
    /// что камера делает дальше — тик take (`sub_52AA30`, цепочка и дизассемблер в [`crate::logic::camera_take`]). Путь выстрела — слот 7 (`sub_52AD60`) строит ТОТ ЖЕ take (`sub_524C30(new, watched, 0)`) на наблюдаемом теле и отдаёт `ShootActivity` (`sub_5BBA80`, `+16`); различается только РЕШЕНИЕ ([`Self::shot_camera_watched`]), объект и езда общие.
    /// Это заменяет док, который был неверен дважды: (1) описывал `sub_5B8B80` — слот 2 `ShockBehaviour` ({ДАН} `vtables.tsv`: `ShockBehaviour 0x697D78 slot 2`), реакцию тела на удар, где `LookAt` действительно один раз (`{ДИЗ} 0x5B8BBD mov byte [esi+9], 0`), и обобщал этот затвор на всю тактическую камеру — не обобщается: у ходьбы/поворота/выстрела `EntityTake`;
    /// (2) читал `shows_move_of` как `sub_52AB50`: вопрос «можно ли наблюдать» — `sub_5284D0`, маска опций камеры ([`crate::logic::hidden_movement::CameraMask`]), а `sub_52AB50` его ЗАДАЁТ и возвращает take или `nullptr`.
    /// Точка — позиция тела **плюс метр `z`** ([`EntityTake::focus_point`], `sub_530660`), та же, которую take будет держать: в одном месте, чтобы первый кадр не расходился с остальными.
    pub(in crate::level::scene) fn look_at_shown_activity(&mut self, index: usize) {
        let Some(position) = self.try_body(index).map(|placement| placement.position) else {
            return;
        };
        // `sub_52AB50` строит take ДО того, как что-либо наводится; прицел ниже — первый период take, выданный руками: порт взводит таймер на `now + period`, а не на `next_at = 0` оригинала (`camera_take`).
        self.rig.take = Some(EntityTake::new(index, self.world.clock_seconds));
        // ≙ `CameraDeviceImp` слот 3 (`sub_54F3C0`) с ненулевым аргументом: занавес скрытого движения падает сразу, чтобы было на что смотреть при езде take.
        self.ui.forms.set_camera_take(true);
        self.center_camera_on_body(position);
    }

    /// Один кадр `AIUtilsDetail::EntityTake::Update` (`sub_52AA30`) — камера ЕДЕТ за действующим телом, а не оборачивается к нему один раз. Каждые 0.2 с часов уровня, пока идёт активность, построившая take, он перевыдаёт `EntityFocus{0.2}.visit(body)` (`sub_530660`) = `CameraDevice::LookAt(body position + (0,0,1), 0.2)` = `Cameraman::MoveTo` (`sub_494300`).
    /// Период равен длительности твина, полёты перекрываются встык и камера идёт непрерывно: [`Camera::fly_to`] ключует каждый новый полёт на позе камеры СЕЙЧАС, замена не отскакивает (тест в `tests/camera.rs`).
    /// Зовётся из [`GpuScene::tick`] ПОСЛЕ трёх тиков активностей: позиция — этого кадра, а take закончившейся в этом кадре активности снимается, а не стреляет ещё раз по остановившемуся телу.
    /// ⚠️ Следствие порта: живая позиция ходящего тела лежит на [`ActiveMovement::body`] и пишется в [`PopulationPlacement`](crate::logic::placement::PopulationPlacement) лишь по КОНЦУ ходьбы ([`Self::advance_active_movement`]), так что прицел посреди ходьбы берётся с мувера, не с placement (иначе камера стояла бы на стартовом гексе всю ходьбу — дефект, ради устранения которого блок).
    pub(in crate::level::scene) fn advance_camera_take(&mut self) {
        let Some(target) = self.rig.take.map(EntityTake::target) else {
            return;
        };
        let Some(position) = self.followed_body_position(target) else {
            // Активность кончилась: take `CameramanImp` умирает вместе с её владельцем.
            self.rig.take = None;
            // ≙ `sub_54F3C0` с НУЛЕВЫМ аргументом: занавес готов вернуться, но таймер намеренно НЕ перевзводится — мир остаётся виден до конца текущего трёхсекундного периода (хвостовое окно — поведение оригинала).
            self.ui.forms.set_camera_take(false);
            return;
        };
        let now = self.world.clock_seconds;
        if !self.rig.take.is_some_and(|take| take.due(now)) {
            return;
        }
        if let Some(take) = self.rig.take.as_mut() {
            take.arm(now);
        }
        // Живой баг (катсцена без актёров): кинокамера ПОКАЗЫВАЕТ цель, значит отряд её «увидел» (у оригинала в занавесе матрицу видимости кормит и сцена). Цель take помечается увиденной, чтобы враждебные тела не гасились туманом ни под занавесом, ни сразу после.
        if self.is_hostile_to_player(target) {
            self.sighting.ever_seen.insert(target);
        }
        self.sighting.drawn_marks.insert(target);
        self.center_camera_on_body(position);
    }

    /// Где `body` СЕЙЧАС, если ещё идёт наблюдаемая активность его — позиция, на которую целится [`Self::advance_camera_take`]; `None`, когда смотреть не на что. Три активности спрашиваются в порядке тика: ходьба отвечает [`crate::logic::movement::MovingBody::position`] (живой), поворот и выстрел оставляют тело на месте — placement их живая позиция.
    #[must_use]
    pub(in crate::level::scene) fn followed_body_position(&self, body: usize) -> Option<[f32; 3]> {
        let standing = || self.try_body(body).map(|placement| placement.position);
        if let Some(active) = self.movement.active.iter().find(|a| a.index == body) {
            if active.camera_follows {
                return Some(active.body.position().to_array());
            }
        }
        if let Some(rotation) = self.turn.active_rotation.as_ref() {
            if rotation.index == body && rotation.camera_follows {
                return standing();
            }
        }
        if let Some(shot) = self.inflight.shot.as_ref() {
            // Выстрел едет за WATCHED (обычно цель), не за стрелком — слот 7.
            if shot.watched == Some(body) {
                return standing();
            }
        }
        None
    }

    /// Игрок взял камеру: слежение отпускает её — см. [`CameraRig::suspend_take`].
    pub(in crate::level::scene) fn suspend_camera_take(&mut self) {
        self.rig.suspend_take();
    }

    /// Мышь в виде от бойца: поворот и наклон вокруг кости ([`CameraRig::drive_person_input`]); если камера двинулась — слежение отпускается, пик курсора метится грязным.
    pub(in crate::level::scene) fn drive_person_camera_input(&mut self, cursor_delta: (f32, f32)) {
        let canvas = self.ui_canvas_of_frame();
        if self
            .rig
            .drive_person_input(self.input.mouse, canvas, cursor_delta)
        {
            // Как у свободной камеры: игрок держит камеру сам ([`Self::suspend_camera_take`], решение порта).
            self.suspend_camera_take();
            self.cursor.pick_dirty = true;
        }
    }

    /// Один кадр `kdgame.exe:sub_402CF0` — ВСЕГО ввода камеры оригинала: стрелки панорамируют, `PageUp`/`PageDown` наклоняют, `Shift` меняет оба на поворот и зум, курсор у края экрана скроллит, средняя кнопка тянет сцену, правая вращает. Таблица — [`crate::logic::camera_input`], здесь половина, которой нужны камера и размер кадра.
    /// Команды применяются в порядке оригинала, каждая видит камеру после предыдущей — поэтому оригинал не суммирует две зажатые стрелки в один вектор, и порт тоже. ⚠️ `-freelook` оставляет собственный облёт порта ([`Camera::update`]): отладочный режим, аналога которого у оригинала нет, и привязанное к земле панорамирование отняло бы единственный способ осмотреть геометрию под любым углом.
    pub(in crate::level::scene) fn drive_camera_input(&mut self, dt_seconds: f32) {
        let cursor_delta = std::mem::replace(&mut self.input.cursor_delta, (0.0, 0.0));
        // `if (byte_6F1001 != 0 && ...)` в `0x402E5F` — гейт, который открыватели экранов сессии гасят `sub_522510(0)`. Дельта выше потребляется в любом случае, как оригинал потребляет состояние мыши до теста.
        // Гейт стоит ДО развилки по режиму камеры (`0x402E5F` < `0x403222`): открытый экран забирает и мышь режима `2`, а не только свободную камеру (раньше проверка режима шла первой, и режим `2` уходил раньше гейта).
        if !self.ui.screens.gates().camera_input {
            return;
        }
        // ≙ `0x403293`: `mode == 2` — своя развилка без панорамирования, орбиты и зума; только наклон и поворот вокруг кости.
        if self.rig.camera.attached_body().is_some() {
            self.drive_person_camera_input(cursor_delta);
            return;
        }
        if self.rig.free_look_enabled {
            let input = self.input.pressed.input();
            if input != CameraInput::default() {
                // `-freelook` — отладочный облёт порта, но играющий им всё равно держит камеру ([`Self::suspend_camera_take`]).
                self.suspend_camera_take();
            }
            self.rig.camera.update(input, dt_seconds);
            return;
        }
        // HiDPI: краевой скролл ([`Self::own_cursor`]) и деление дельты камеры — в логическом холсте; парное место в [`Self::drive_person_camera_input`].
        let (width, height) = self.ui_canvas_of_frame();
        let (width, height) = (width as f32, height as f32);
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        // ⛔ Здесь стояло `self.input.cursor_screen.unwrap_or((width * 0.5, height * 0.5))` — вторая половина дефекта «краевой скролл не ловится»: пока позиции не было, каждый кадр подставлялась середина экрана и скролл активно ГАСИЛСЯ.
        // Позиция есть всегда: [`Self::own_cursor`] сеет её центром кадра ОДИН раз ({ДИЗ} `sub_4AD640` на `0x46AE79`), дальше двигают счётчики устройства и зажим `[-1, W] × [-1, H]`. `None` недостижим: кадр уже проверен на ненулевой размер строкой выше — единственное условие посева.
        let Some(cursor) = self.own_cursor() else {
            return;
        };
        let mouse = camera_input::CameraMouse {
            dx_fraction: cursor_delta.0 / width,
            dy_fraction: cursor_delta.1 / height,
            cursor,
            middle_down: self.input.mouse.middle,
            orbit_down: self.input.mouse.right,
            zoom_drag_down: self.input.mouse.left,
        };
        let commands = camera_input::camera_commands(
            self.input.pressed.camera_keys(),
            mouse,
            (width, height),
            dt_seconds,
            self.rig.camera.camera_speed(),
        );
        // Игрок ведёт камеру в этом кадре: слежение отпускает ([`Self::suspend_camera_take`], решение порта).
        if !commands.is_empty() {
            self.suspend_camera_take();
        }
        self.rig.apply_commands(commands);
    }

    /// Кадр перенацеливания орбиты и возврата вида в уровень — см. [`CameraRig::settle`].
    pub(in crate::level::scene) fn settle_camera(&mut self) -> bool {
        self.rig
            .settle(&self.level.world_trace, self.world.grid.as_ref())
    }
}
