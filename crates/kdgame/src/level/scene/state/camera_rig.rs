use crate::level::scene::*;

/// Камера: сама камера, трасса просвета, текущий кадр съёмки, свободный взгляд и тактический курсор.
pub(in crate::level::scene) struct CameraRig {
    /// Отдельный, более широкий трейс для замера просвета камеры (маска трейсера `4`: пропускает только крышу).
    /// Не делится с [`LevelData::world_trace`] — маски курсора (`103`) и halo (`23`) режут ещё по четыре бита флагов.
    pub(in crate::level::scene) trace: WorldTrace,
    pub(in crate::level::scene) camera: Camera,
    /// Клавиша `T`: тактический курсор (выбор свободным видимым указателем) против режима осмотра (свободная камера мышью).
    /// Стартует `true`: оригинал не умеет крутить камеру мышью, поэтому свободная камера — отладочный шов,
    /// включается флагом `-freelook` ([`crate::core::cli::LaunchOptions::free_look`]); без него `T` ничего не делает.
    pub(in crate::level::scene) tactical_cursor: bool,
    /// `-freelook`: может ли мышь вообще захватывать камеру. По умолчанию нет (в оригинале режима нет).
    pub(in crate::level::scene) free_look_enabled: bool,
    /// Поза свободной камеры на момент входа в режим `eyes`: выход возвращает туда, где игрок был.
    /// Оригинал держит её в уничтожаемом объекте-стратегии (`sub_4942B0`); `None`, пока камера не едет на кости.
    pub(in crate::level::scene) person_return: Option<crate::level::camera::CameraPose>,
    /// Горизонтальный размах уровня `[min_x, min_y, max_x, max_y]` из центров гексов [`World::grid`], для [`crate::level::camera::Camera::clamp_to_level`].
    /// Оригинал берёт целочисленные размеры сетки (`sub_4C5C40`, `dword_70FC4C+4`/`+8`). `None` до первого запроса и без сетки.
    pub(in crate::level::scene) grid_world_extent: Option<[f32; 4]>,
    /// ≙ таймер слота 3 `CameramanImp` из `AIUtilsDetail::EntityTake` (`sub_52AB50`): каждые 0.2 с заново выдаёт `LookAt` камеры, пока идёт наблюдаемая активность
    /// ([`crate::logic::camera_take::EntityTake`], тик [`GameScene::advance_camera_take`]). Объект живёт от постройки активности ([`GameScene::build_camera_take`]) до её конца и 0.2 с после.
    pub(in crate::level::scene) takes: Vec<EntityTake>,
    /// Обёртки `DamageTake` активностей ИИ (бит маски `0x80`): слушают урон и смерть, держат активность на 0.2/0.3 с ([`crate::logic::camera_take::DamageTake`]).
    pub(in crate::level::scene) damage_takes: Vec<DamageTake>,
}

impl CameraRig {
    /// Просвет луча от `target` к `candidate` до остановки уровнем — единственное место замера для
    /// `sub_4939E0` (16 кандидатов; фокус и [`GameScene::debug_focus_clearances`] не расходятся).
    /// Трассируется по [`CameraRig::trace`], НЕ [`LevelData::world_trace`]: оригинал гонит маску `4`
    /// (только крыша), а `103` курсора и `23` ореола роняют ещё прозрачную и `nonsolid`
    /// ([`camera_clearance_geometry`]).
    /// ОТСТУПЛЕНИЕ: оригинал мерит в двух мирах (грани уровня — `PoLGameLevel` слот 13 →
    /// `sub_424530`, и сущности списка — `sub_433960`) и берёт БЛИЖАЙШЕЕ; у порта объекты — дроу в
    /// треугольниках `camera_trace`, один луч, попадания в ПЕРСОНАЖА нет. Обход с шагом `0.01`
    /// вокруг `sub_433960` (`0x493E0F`..`0x493F85`) НЕ воспроизведён: каждый проход мерит от
    /// ФИКСИРОВАННОЙ цели (`0x493E30 subss xmm2, [esi]`, `esi = a2`) и сводит `cmovbe` минимумом,
    /// первое попадание побеждает; `0.75` (`0x493EFB comiss xmm0, [0x689A28]`) лишь решает, когда
    /// перестать искать.
    /// ⚠️ Луч НЕ ограничен [`camera_focus::UNOBSTRUCTED_DISTANCE`]: `150.0` оригинал подставляет,
    /// когда не попало НИЧЕГО, а попадание на `300` побеждает. Предел оригинала `1.0e10`: `{ДИЗ}
    /// sub_424530: if (*a4 == -1.0) a4 = 0x501502F9`, `sub_4939E0` передаёт `-1.0` (`0x493CB0 mov
    /// [ebp-0x38], 0xBF800000`); кэп `150` давал ничьи, которых у уровня нет.
    pub(in crate::level::scene) fn focus_clearance(
        &self,
        target: glam::Vec3,
        candidate: glam::Vec3,
    ) -> Option<f32> {
        self.trace
            .cast(
                target.to_array(),
                candidate.to_array(),
                camera_focus::TRACE_LIMIT,
            )
            .map(|hit| hit.distance)
    }

    /// В какую сторону камере смотреть на `target` — проводка [`crate::logic::camera_focus::choose_focus_direction`], `sub_4939E0` оригинала. Сам поиск чист и живёт в `logic/`, здесь то, чего он знать не может, — замер просвета ([`Self::focus_clearance`]).
    /// Без мирового трейса блокировать нечему, все кандидаты равны, поиск остаётся на стороне, где камера уже стоит — как прежнее «сохранить текущий курс»: тестовый уровень без трейса не раскачивает камеру.
    pub(in crate::level::scene) fn focus_direction_for(&self, target: glam::Vec3) -> glam::Vec3 {
        let eye = self.camera.position();
        camera_focus::choose_focus_direction(eye, target, |candidate| {
            self.focus_clearance(target, candidate)
        })
    }

    /// Горизонтальный размах уровня для [`Camera::clamp_to_level`] — из центров гексов [`World::grid`] (`grid`), при первом использовании, кэш в [`CameraRig::grid_world_extent`]. Центры гексов, а не коробка с запасом: оригинал ограничивает точку в 15 единицах перед глазом ЦЕЛОЧИСЛЕННЫМИ размерами сетки, коробка по центрам — ближайшее, что даёт разобранная сетка; полгекса запаса много меньше пробной дистанции 15.
    pub(in crate::level::scene) fn world_extent(
        &mut self,
        grid: Option<&Grid>,
    ) -> Option<[f32; 4]> {
        if let Some(extent) = self.grid_world_extent {
            return Some(extent);
        }
        let grid = grid?;
        let mut extent = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for hex in &grid.hexes {
            let [x, y, _] = hex.center;
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            extent[0] = extent[0].min(x);
            extent[1] = extent[1].min(y);
            extent[2] = extent[2].max(x);
            extent[3] = extent[3].max(y);
        }
        if extent[0] > extent[2] || extent[1] > extent[3] {
            return None;
        }
        self.grid_world_extent = Some(extent);
        Some(extent)
    }

    /// Как далеко то, НА ЧТО смотрит камера, — замер для [`Camera::aim_orbit_at`], по лучу вида тем же мировым трейсом, что у пикера курсора. `None`, когда вид ни во что не упирается (небо): дистанция орбиты остаётся, центр не выдумывается.
    pub(in crate::level::scene) fn distance_to_view_target(
        &self,
        view_trace: &WorldTrace,
    ) -> Option<f32> {
        view_trace
            .cast(
                self.camera.position().to_array(),
                self.camera.forward().to_array(),
                Camera::MAX_ORBIT_DISTANCE,
            )
            .map(|hit| hit.distance)
    }

    /// Кадр двух вещей, что оригинал делает с камерой после того, как игрок закончил её двигать: перенацелить орбиту на то, куда смотрит вид (`sub_4C56C0`, [`Camera::aim_orbit_at`]) и вернуть вид внутрь уровня (`sub_4C5C40`, [`Camera::clamp_to_level`]).
    /// `true`, если камера оказалась не там, где начала (вызывающий инвалидирует пик курсора). Порядок как у оригинала: зажим — в КОНЦЕ входной функции камеры, после всего, что могло её двинуть.
    pub(in crate::level::scene) fn settle(
        &mut self,
        view_trace: &WorldTrace,
        grid: Option<&Grid>,
    ) -> bool {
        // Ни то, ни другое не принадлежит камере кости: `sub_4C56C0` перенацеливает центр ОРБИТЫ, `sub_4C5C40` возвращает ОРБИТУ в уровень; у режима `2` орбиты нет вовсе — вся поза из `sub_4B84E0`.
        if self.camera.attached_body().is_some() {
            return false;
        }
        // Пролёт по ключам ведёт камеру сам: глаз — ключи файла, не орбита (`sub_4C65B0`).
        if self.camera.is_playing_spline() {
            return false;
        }
        let before = self.camera.pose();
        if let Some(distance) = self.distance_to_view_target(view_trace) {
            self.camera.aim_orbit_at(distance);
        }
        if let Some([min_x, min_y, max_x, max_y]) = self.world_extent(grid) {
            self.camera.clamp_to_level(min_x, min_y, max_x, max_y);
        }
        self.camera.pose() != before
    }

    /// РЕШЕНИЕ ПОРТА, не воспроизведение: игрок взял камеру, и слежение отпускает её до следующей активности. Каждое ручное управление отменяет текущий полёт ([`Camera::cancel_flight`]); без этого [`GameScene::advance_camera_take`] вернул бы камеру через 0.2 с и игрок не мог бы отвести взгляд от идущего тела.
    /// Что делает оригинал с мышью при наблюдаемой активности — не дизассемблировано, только гейт «наблюдать ли вообще» (`sub_5284D0`) (ОТСТУПЛЕНИЕ).
    pub(in crate::level::scene) fn suspend_take(&mut self) {
        for take in &mut self.takes {
            take.suspend();
        }
    }

    /// ≙ `0x40320E–0x4032F5`, ветка режима `2` (`PersonBoneCameraStrategy`) в `sub_402CF0` — ЕДИНСТВЕННОЕ, что мышь делает в виде от бойца. Три булевы проверки подряд ({ДИЗ} `0x403204`, `0x40320E`, `0x403218`): одна кнопка зажата, две отпущены. Затем два независимых `if`: горизонтальная дельта — флаг `0x12` (18) в `sub_4B8460` (поворот), вертикальная — `0x11` (17) в `sub_4B8410` (наклон);
    /// флаги `33`/`34` (орбита) режим `2` не читает, зума нет. Дельта нормализуется РАЗМЕРОМ ОКНА и множится на `game.camera_speed` (`[0x6F1008]`) — ни `dt`, ни `1/30`, ни сглаживания у оригинала нет.
    /// ⚠️ Чувствительность поэтому зависит от разрешения: проход мышью на всю ось даёт ровно `1.0` рад = `57.30°` при любом окне; воспроизводится как есть (постоянная чувствительность была бы осознанным расхождением, а не починкой).
    /// ⚠️ Курсор НЕ захватывается: {ДАН} `ClipCursor` и `ShowCursor` в образе вовсе нет. ⚠️ Знак вертикали — {ВЫВ}, проверять глазами: `dy` подан как есть, мышь ВНИЗ поднимает взгляд; если в живом запуске наоборот, менять знак ЗДЕСЬ, а не в формуле [`Camera::add_person_pitch`].
    pub(in crate::level::scene) fn drive_person_input(
        &mut self,
        mouse: MouseButtons,
        canvas: (u32, u32),
        cursor_delta: (f32, f32),
    ) -> bool {
        let MouseButtons {
            left: left_down,
            right: right_down,
            middle: middle_down,
        } = mouse;
        if !right_down || left_down || middle_down {
            return false;
        }
        // HiDPI: числитель ([`InputState::cursor_delta`]) и знаменатель делятся на один множитель — «проход мышью = 1.0 рад» сохраняется в логическом холсте.
        let (width, height) = canvas;
        let (width, height) = (width as f32, height as f32);
        if width <= 0.0 || height <= 0.0 {
            return false;
        }
        let speed = self.camera.camera_speed();
        let mut moved = false;
        if cursor_delta.0 != 0.0 {
            self.camera.add_person_yaw(speed * cursor_delta.0 / width);
            moved = true;
        }
        if cursor_delta.1 != 0.0 {
            self.camera
                .add_person_pitch(speed * cursor_delta.1 / height);
            moved = true;
        }
        moved
    }

    /// Ставит камеру в точную позу вместо габаритов уровня. Углы в ГРАДУСАХ, как у `-pose` и `KDR_CAPTURE_POSE`.
    pub(in crate::level::scene) fn set_pose(&mut self, bounds: &Obb3, pose: [f32; 5]) {
        // `game.camera_speed` у оригинала в ГЛОБАЛЕ (`flt_6F1008`), а не в объекте камеры: замена камеры не должна молча вернуть настройку к статическому инициализатору — переносим.
        let camera_speed = self.camera.camera_speed();
        // Клип-плоскости — та же история: у оригинала глобальная структура `0x70E784` (`sub_4B12D0`), а не поле камеры; пересоздание не должно возвращать дефолты кода.
        let clip_planes = self.camera.clip_planes();
        self.camera = Camera::from_pose(
            bounds,
            CameraPose {
                position: glam::Vec3::new(pose[0], pose[1], pose[2]),
                yaw_radians: pose[3].to_radians(),
                pitch_radians: pose[4].to_radians(),
            },
        );
        self.camera.set_camera_speed(camera_speed);
        self.camera.set_clip_planes(clip_planes);
    }

    /// Ставит одну мировую точку в середину вида — `Space`, «нажал тот же слот дважды» в `Self::select_squad_slot` и `Cameraman::MoveTo` (`sub_494300`) через [`Camera::focus_on`].
    /// Раньше это был `self.camera = Camera::from_bounds(&obb_from_points(&[Point3(position)]))` — целая камера из ВЫРОЖДЕННОГО OBB с одной точкой: `bounds_radius` ограничен снизу `1.0` и кадрировал точку с `2.2` — ВНУТРИ бойца, с `yaw = 0` и `pitch = -30°` («не могу нормально приблизить камеру и сфокусироваться на хакере»).
    /// [`Camera::focus_on`] паркует глаз на [`Camera::FOCUS_DISTANCE`] (родные `11.0`) вдоль ТЕКУЩЕГО курса. `seconds == 0.0` — прилёт сразу, для съёмочных швов без цикла кадров. ⛔ Наведение на ТЕЛО идёт в [`GameScene::center_camera_on_body`]: точка тела поднимается на метр, точка скрипта нет.
    pub(in crate::level::scene) fn center_on(&mut self, position: [f32; 3], seconds: f32) {
        let target = glam::Vec3::from_array(position);
        let direction = self.focus_direction_for(target);
        self.camera.focus_on(target, direction, seconds);
    }

    /// Камера уходит с кости бойца: возвращается туда, где игрок был до входа в режим `eyes` ([`Self::person_return`]), а без запомненной позы — в текущую.
    pub(in crate::level::scene) fn leave_person(&mut self) {
        let destination = self
            .person_return
            .take()
            .unwrap_or_else(|| self.camera.pose());
        self.camera.detach_from_person(destination);
    }

    /// Камера садится на кость бойца `index`, поза свободной камеры запоминается ([`Self::person_return`]).
    pub(in crate::level::scene) fn enter_person(&mut self, index: usize) {
        self.person_return = Some(self.camera.pose());
        self.camera.attach_to_person(index);
    }

    /// Применяет команды камеры оригинала ([`crate::logic::camera_input::camera_commands`]) в порядке выдачи: каждая видит камеру после предыдущей.
    pub(in crate::level::scene) fn apply_commands(&mut self, commands: Vec<CameraCommand>) {
        for command in commands {
            match command {
                CameraCommand::Pan {
                    right,
                    forward,
                    zoom,
                } => self.camera.pan(right, forward, zoom),
                CameraCommand::Rotate { delta, kind } => match kind {
                    RotationKind::OrbitPitch => self.camera.orbit_pitch(delta),
                    RotationKind::OrbitYaw => self.camera.orbit_yaw(delta),
                    RotationKind::PitchInPlace => self.camera.pitch_in_place(delta),
                    RotationKind::YawInPlace => self.camera.yaw_in_place(delta),
                },
            }
        }
    }
}
