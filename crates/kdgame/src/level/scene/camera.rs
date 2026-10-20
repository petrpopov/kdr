//! Камера сцены: позы, фокус, взятие в кадр, вид от лица, ввод и успокоение.

use crate::level::scene::*;

/// Полуширина ящика тела для «в кадре» ([`GameScene::body_in_frame`]), метры; ящик оригинала — габарит меша, порту недоступный {ВЫВ}.
const BODY_BOX_HALF_WIDTH: f32 = 0.6;
/// Высота того же ящика от ног, метры.
const BODY_BOX_HEIGHT: f32 = 2.2;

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

    /// На чём фокусируется камера по просьбе игрока (`Space`, начало хода игрока): позиция ВЫБРАННОГО; без выбора — `None`, камера стоит. ≙ `sub_56A420`: ветка `Space` (`byte_70DBC1`) зовёт `Cameraman::MoveTo` только при `GameForm+48 != 0`.
    /// ⚠️ Прежний запасной вариант «без выбора — к первому телу отряда» был выдумкой порта: `Space` без выбора наводил камеру на Хакера.
    #[must_use]
    pub(in crate::level::scene) fn focus_subject_position(&self) -> Option<[f32; 3]> {
        self.focus_position_of(self.world.selected?)
    }

    /// Начальный ход камеры при входе на уровень (`World::squad_introduced`): выбранный, а без выбора — якорное тело отряда. Запасной вариант живёт только здесь: на входе порт мог никого не выбрать, и первый кадр смотрел бы в (0,0,0).
    /// ⚠️ Входит ли ОРИГИНАЛ на уровень с уже выбранным отрядом — UNRESOLVED, поэтому выбор не выдумывается: `Self::selected` не трогается, отвечаем только на вопрос камеры.
    #[must_use]
    pub(in crate::level::scene) fn entry_focus_position(&self) -> Option<[f32; 3]> {
        let index = self.world.selected.or_else(|| {
            self.bodies()
                .find(|(_, placement)| {
                    placement.team == squad::PLAYER_TEAM && placement.section == Section::People
                })
                .map(|(number, _)| number)
        })?;
        self.focus_position_of(index)
    }

    /// Точка фокуса тела. Через [`Self::entity_world_position`], а не размещение: иначе `Пробел` во время ходьбы наводит камеру на клетку, с которой боец УЖЕ ушёл.
    /// Сидящего камера показывает через его НОСИТЕЛЯ («Space сфокусировался на месте, где я посадил хакера в трамвай, а не на трамвае»): «где сидящий» у оригинала решается запросом носителя, и фокус вслед за кольцом выделения ([`Self::selection_ring_sprites`]) едет с машиной.
    fn focus_position_of(&self, index: usize) -> Option<[f32; 3]> {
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

    /// Цикл этажей под именем кнопки HUD — `sub_570080` {ДИЗ}, код, который запускают и виджет `roof`, и клавиша `Home`. Состояние берётся С КНОПКИ: `скрыть = getToggle(5) != 1` (`sub_4649D0`), затем `sub_466610(5, скрыть)` и `sub_522570(!скрыть)` — флаг этажей уровня. Без HUD (сцена без интерфейса) кнопки нет, состояние читается с флага этажей.
    pub(in crate::level::scene) fn toggle_roofs(&mut self) {
        use crate::level::hud::ROOF_BUTTON;
        let hidden_now = match self.ui.hud.as_ref() {
            Some(hud) => hud.toggle(ROOF_BUTTON) == 1,
            None => self.world.floor_visibility == FloorVisibility::GroundOnly,
        };
        let hide = !hidden_now;
        if let Some(hud) = self.ui.hud.as_mut() {
            hud.set_toggle(ROOF_BUTTON, hide);
        }
        self.world.floor_visibility = if hide {
            FloorVisibility::GroundOnly
        } else {
            FloorVisibility::All
        };
    }

    /// Наведение камеры на ТЕЛО, а не точку — единственное место порта, знающее про метр подъёма ([`EntityTake::focus_point`]). У оригинала два РАЗНЫХ обращения, дающих разную точку:
    /// * на СУЩНОСТЬ — `Cameraman` (`sub_52B850`), слот 2 → визитёр `AIUtilsDetail::EntityFocus` (`sub_530660`), он поднимает точку на метр: `{ДИЗ} 0x530684 movss xmm0, [ebp-4]; 0x530689 addss xmm0, [0x68210C] (= 1.0)`, `[ebp-4]` — ТРЕТЬЯ доля точки (`z`); `{ДИЗ} 0x53067F call 0x546990` кладёт точку тела в `[ebp-0xC]`;
    /// * на ТОЧКУ — устройство камеры (`sub_54F580`), слот 2, без прибавки. Так идёт скриптовый `camfocus` (`PoL::CameraFocusAct`, `sub_633E20` зовёт `sub_546990` и НИЧЕГО не прибавляет), поэтому `Self::camera_move_to` остаётся на «сырой» точке.
    ///   Метр меняет не только высоту кадра: поиск стороны (`sub_4939E0`) стреляет шестнадцатью лучами ИЗ ЭТОЙ ЖЕ точки ([`Self::focus_clearance`]), от пола луч упирается совсем не туда, куда от груди.
    ///   ⚠️ Прибавка применялась в двух местах из девяти — только в «прицепе» камеры; заход на уровень, `Space`, слот отряда, портрет, реплика и первый кадр наводились от ПОЛА: дефект «написано, зовётся не отовсюду», ради которого `tools/check_wiring.py`.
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

    /// Строит объект слежения `EntityTake` для наблюдаемой активности `owner` — слоты 3/4/7/8 `CameramanImp` (`sub_52AB50`, `sub_52AC50`, `sub_52AD60`, `sub_52AEC0`): камеру он НЕ двигает и занавес НЕ трогает, это делает только кадр слежения ([`Self::advance_camera_take`]).
    /// `{ДИЗ 0x524C86}` конструктор кладёт `next_at = 0`: первое наведение случится на первом тике активности (в том же кадре, если активность построена ходом ИИ), и только если `target` нарисован ([`Self::fog_hides_body`] ложно). Прежний ручной `LookAt` и `set_camera_take(true)` при постройке отменены: они гнали камеру к невидимым ходокам.
    /// У оригинала объект принадлежит своей активности, у порта — список `CameraRig::takes`; тот же владелец и та же цель продолжают прежний объект: два держали бы один и тот же `LookAt` дважды.
    pub(in crate::level::scene) fn build_camera_take(&mut self, target: usize, owner: usize) {
        if self
            .rig
            .takes
            .iter()
            .any(|take| take.owner() == owner && take.target() == target)
        {
            return;
        }
        self.rig.takes.push(EntityTake::new(target, owner));
        // YOLO «приказы нескольким бойцам»: камера смотрит на последний приказ (выключено — ничего).
        self.hand_camera_to_latest_order(owner);
    }

    /// Обёртка `DamageTake` активности `owner` — слоты 3, 4, 8 `CameramanImp` при бите маски `0x80` (`{ДИЗ 0x52ABE6}`, `{ДИЗ 0x52ACE6}`, `{ДИЗ 0x52AFF1}`): на ходу ИИ маска несёт бит всегда, на ходу игрока (маска 0) обёртки нет. Выстрел (слот 7) её не строит.
    pub(in crate::level::scene) fn build_damage_take(&mut self, owner: usize) {
        if self.turn.camera_mask.0 & 0x80 == 0
            || self
                .rig
                .damage_takes
                .iter()
                .any(|take| take.owner() == owner)
        {
            return;
        }
        self.rig.damage_takes.push(DamageTake::new(owner));
    }

    /// Точка `тело + 1 м` и «нарисовано» ли оно: общий вопрос обработчика `DamageTake` ({ДИЗ 0x52FE4B..0x52FE88}: `graph+8`, затем `sub_546990` и `+1.0` по `z`).
    fn drawn_focus_point(&self, body: usize) -> Option<[f32; 3]> {
        if self.fog_hides_body(body) {
            return None;
        }
        self.entity_world_position(body)
            .map(EntityTake::focus_point)
    }

    /// Соотношение сторон кадра; `None`, пока кадра не было (до первого `render`, без окна).
    fn frame_aspect(&self) -> Option<f32> {
        let (width, height) = self.input.frame_size;
        (width > 0 && height > 0).then(|| width as f32 / height as f32)
    }

    /// «В кадре камеры» — байт `+0x248` тела: `sub_44AF50` пишет `sub_4AF970(ящик тела) != 1`, то есть тело НЕ целиком вне пирамиды камеры {ДИЗ 0x44B017..0x44B02F}. Читают поворот (`sub_4492B0`), фазы действий (`sub_448B40`), рисование (`sub_443EA0`), анимацию, тень, дроссель `sub_44AF50`; мувер (`sub_4507D0`, `sub_450130`, `sub_4504F0`) НЕ читает {ДИЗ}.
    /// ОТСТУПЛЕНИЯ {ВЫВ}: ящик тела оригинала — габарит меша (`+372`), перенесённый матрицей тела, порту он не доступен: берётся ящик `BODY_BOX_*` вокруг живой позы (ноги в нуле); без кадра (`frame_size == (0, 0)`: тесты без окна) ящик «в кадре», как у конструктора оригинала (`+0x248 = 1`, `0x44219B`).
    #[must_use]
    pub(in crate::level::scene) fn body_in_frame(&self, body: usize) -> bool {
        let Some(aspect) = self.frame_aspect() else {
            return true;
        };
        let Some(pose) = self.live_pose(body) else {
            return true;
        };
        let [x, y, z] = pose.position;
        let low = glam::Vec3::new(x - BODY_BOX_HALF_WIDTH, y - BODY_BOX_HALF_WIDTH, z);
        let high = glam::Vec3::new(
            x + BODY_BOX_HALF_WIDTH,
            y + BODY_BOX_HALF_WIDTH,
            z + BODY_BOX_HEIGHT,
        );
        !self.rig.camera.box_outside_view(aspect, low, high)
    }

    /// Лежит ли точка в пирамиде камеры (`CameraDevice` слот 1 → `sub_523AB0` → `sub_4B0030`, отсечение по плоскостям). Точка за камерой или вне экрана — нет; кадр без размера берётся как 4:3.
    fn point_in_camera_view(&self, point: [f32; 3]) -> bool {
        let aspect = self
            .frame_aspect()
            .unwrap_or(crate::level::camera::Camera::ORIGINAL_ASPECT_RATIO);
        let clip = self.rig.camera.view_projection_matrix(aspect)
            * glam::Vec4::new(point[0], point[1], point[2], 1.0);
        clip.w > 0.0
            && clip.x.abs() <= clip.w
            && clip.y.abs() <= clip.w
            && clip.z >= 0.0
            && clip.z <= clip.w
    }

    /// Событие `5` шины игры («урон», `{жертва, источник}`) глазами обёрток `DamageTake` (`sub_52FE20`): жертва нарисована И точка в пирамиде камеры — запомнить, держать 0.2 с.
    pub(in crate::level::scene) fn note_damage_for_camera(&mut self, victim: usize) {
        if self.rig.damage_takes.is_empty() {
            return;
        }
        let point = self
            .drawn_focus_point(victim)
            .filter(|point| self.point_in_camera_view(*point));
        let now = self.world.clock_seconds;
        for take in &mut self.rig.damage_takes {
            take.damage(now, point);
        }
    }

    /// Смерть тела — событие `3` шины игры (обёртки `DamageTake`: нарисованная жертва, 0.3 с, кадр не проверяется) и наблюдатель смерти каждого `EntityTake`, следившего за этим телом (`sub_52FF50`): видимая смерть держит активность 3 с с камерой на месте смерти.
    pub(in crate::level::scene) fn note_body_death_for_camera(&mut self, victim: usize) {
        if self.rig.damage_takes.is_empty() && self.rig.takes.is_empty() {
            return;
        }
        let drawn_point = self.drawn_focus_point(victim);
        let now = self.world.clock_seconds;
        for take in &mut self.rig.damage_takes {
            take.death(now, drawn_point);
        }
        let mut takes = std::mem::take(&mut self.rig.takes);
        for take in takes.iter_mut().filter(|take| take.target() == victim) {
            let update = take.on_target_death(now, drawn_point.is_some());
            if let Some(point) = drawn_point {
                if update.focus {
                    self.center_camera_on_over(point, Camera::LOOK_AT_SECONDS);
                    self.note_trace(
                        "camera_focus",
                        Some(victim),
                        Some(take.owner()),
                        "death".to_owned(),
                    );
                }
            }
            if let Some(taking) = update.curtain {
                self.ui.forms.set_camera_take(taking);
                self.note_trace(
                    "camera_curtain",
                    Some(victim),
                    Some(take.owner()),
                    format!("taking={taking} death"),
                );
            }
        }
        self.rig.takes = takes;
    }

    /// Кадр `AIUtilsDetail::EntityTake::Update` (`sub_52AA30`) каждого объекта слежения — слот 1 `Cameraman`, зовётся в конце тика активности. Всё решает [`EntityTake::update`]: нарисованное тело — наведение `LookAt(body + z 1.0, 0.2)` раз в 0.2 с и «занавес вниз» (`CameraDevice` слот 3, [`FormMgr::set_camera_take`]);
    /// ненарисованное — ничего; после конца активности — удержание 0.2 с и отпускание занавеса. Нарисовано = `!fog_hides_body` (флаг `graph+8`, `{ДИЗ 0x52AA72}`). Камера флаг тумана НЕ пишет: прежняя вставка цели в `drawn_marks` вызывала мерцание.
    /// Зовётся из [`GpuScene::tick`] между решениями ИИ (кольцо) и тиком активностей: первое наведение приходит в кадре постройки, а позицию берёт живую ([`Self::entity_world_position`]).
    /// ⚠️ Живая позиция ходящего тела лежит на [`ActiveMovement::body`] и пишется в [`PopulationPlacement`](crate::logic::placement::PopulationPlacement) лишь по КОНЦУ ходьбы, так что прицел посреди ходьбы берётся с мувера.
    pub(in crate::level::scene) fn advance_camera_take(&mut self) {
        self.update_camera_takes(false);
    }

    /// Только КОНЕЦ активностей: `Update` у объектов, чья активность уже не идёт (хвост 0.2 с, отпускание занавеса, смерть объекта). Зовётся до кольца, чтобы узел увидел «готово» в том же кадре, а не на следующем; идущие активности и первые наведения оставлены кадру слежения после кольца ([`Self::advance_camera_take`]).
    pub(in crate::level::scene) fn settle_camera_takes(&mut self) {
        self.update_camera_takes(true);
    }

    /// `DamageTake::Update` (`sub_52A970`) каждой обёртки: единственное наведение, удержание, отпускание занавеса.
    fn update_damage_takes(&mut self, ended_only: bool) {
        if self.rig.damage_takes.is_empty() {
            return;
        }
        let takes = std::mem::take(&mut self.rig.damage_takes);
        let mut kept = Vec::with_capacity(takes.len());
        for mut take in takes {
            let running = self.activity_running_of_body(take.owner());
            if ended_only && running {
                kept.push(take);
                continue;
            }
            let update = take.update(self.world.clock_seconds, running);
            if let Some(point) = update.focus {
                self.center_camera_on_over(point, Camera::LOOK_AT_SECONDS);
                self.note_trace(
                    "camera_focus",
                    None,
                    Some(take.owner()),
                    "damage".to_owned(),
                );
            }
            if update.request_world {
                self.ui.forms.set_camera_take(true);
                self.note_trace(
                    "camera_curtain",
                    None,
                    Some(take.owner()),
                    "taking=true damage".to_owned(),
                );
            }
            if update.release_world {
                self.ui.forms.set_camera_take(false);
                self.note_trace(
                    "camera_curtain",
                    None,
                    Some(take.owner()),
                    "taking=false damage".to_owned(),
                );
            }
            if update.alive {
                kept.push(take);
            }
        }
        self.rig.damage_takes = kept;
    }

    fn update_camera_takes(&mut self, ended_only: bool) {
        self.update_damage_takes(ended_only);
        if self.rig.takes.is_empty() {
            return;
        }
        let takes = std::mem::take(&mut self.rig.takes);
        let mut kept = Vec::with_capacity(takes.len());
        for mut take in takes {
            let target = take.target();
            let running = self.activity_running_of_body(take.owner());
            if ended_only && running {
                kept.push(take);
                continue;
            }
            let body = self.try_body(target).map(|_| !self.fog_hides_body(target));
            let update = take.update(self.world.clock_seconds, running, body);
            if update.focus {
                if let Some(position) = self.entity_world_position(target) {
                    self.center_camera_on_body(position);
                    // Телеметрия headless-прогона: камера НАВЕДЕНА на тело.
                    self.note_trace(
                        "camera_focus",
                        Some(target),
                        Some(take.owner()),
                        String::new(),
                    );
                }
            }
            if let Some(taking) = update.curtain {
                // ≙ `CameraDevice` слот 3 (`sub_54F3C0`): `true` — форме «занавес вниз» (следующим насосом), `false` — занавес вернётся на границе трёхсекундного периода.
                self.ui.forms.set_camera_take(taking);
                // Телеметрия headless-прогона: просьба камеры к занавесу.
                self.note_trace(
                    "camera_curtain",
                    Some(target),
                    Some(take.owner()),
                    format!("taking={taking}"),
                );
            }
            if update.alive {
                kept.push(take);
            }
        }
        // Объекты, построенные внутри этого же вызова, не бывают: наведение только двигает камеру.
        self.rig.takes = kept;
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
        // Консоль открыта: буквы в строке ввода не двигают камеру (WASDQE), краевой скролл молчит.
        if self.console_open() {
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
    /// Шов тестов: маршруты автобусов карты доремастера (`LVLSPL`, карта `+2180` уровня `game.exe`),
    /// имя пути → куски в клетках `(x, y)`.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_bus_routes(&self) -> &BTreeMap<String, Vec<Vec<(i32, i32)>>> {
        &self.level.bus_routes
    }

    /// Шов прогонщика: идёт ли пролёт камеры по ключам `.cameras` ([`Camera::play_spline`]).
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_camera_spline_playing(&self) -> bool {
        self.rig.camera.is_playing_spline()
    }

    /// Пролёты камеры этого уровня (`models/<уровень>.cameras`, [`crate::data::level::cameras`]):
    /// лениво, один раз на сцену. Нет файла (ремастер, ВЗ) — пусто; битый файл — пусто и строка в
    /// журнал (у оригинала поток просто встал бы).
    pub(in crate::level::scene) fn level_cameras(
        &self,
    ) -> &crate::data::level::cameras::LevelCameras {
        self.level.cameras.get_or_init(|| {
            let path = crate::data::level::cameras::logical_path(&self.level.name);
            let Some(bytes) = self.level.assets.read_bytes(&path) else {
                return crate::data::level::cameras::LevelCameras::default();
            };
            match crate::data::level::cameras::parse(&bytes) {
                Ok(cameras) => {
                    eprintln!(
                        "kdrport level {}: {path} -- {} camera track(s)",
                        self.level.name,
                        cameras.by_name.len()
                    );
                    cameras
                }
                Err(error) => {
                    eprintln!("kdrport level {}: {path} -- {error}", self.level.name);
                    crate::data::level::cameras::LevelCameras::default()
                }
            }
        })
    }

    pub(in crate::level::scene) fn settle_camera(&mut self) -> bool {
        self.rig
            .settle(&self.level.world_trace, self.world.grid.as_ref())
    }
}
