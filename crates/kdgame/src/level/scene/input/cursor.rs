//! Вход: холст интерфейса, собственный курсор, выбор цели под курсором.

use crate::level::scene::*;

impl GameScene {
    /// Обновляет [`CursorState::pick`] через [`Self::update_cursor_pick`], но ТОЛЬКО когда [`CursorState::pick_dirty`] говорит, что вход сменился с прошлого обновления (все места установки и почему обновления лишь из `UiEvent::CursorPosition` не хватало — в доке этого поля: пик молча устаревал, когда камера двигалась под неподвижным курсором).
    /// Зовётся раз за [`Self::render`] (до построения [`GridOverlayKey`], чтобы оверлей того же кадра отражал свежий пик) и ещё раз в начале [`Self::handle_tactical_click`]: клик может прийти в одной пачке с событием, что запачкало флаг, раньше `render`; идемпотентно, лишний вызов — одна ветка, не второй трейс.
    pub(in crate::level::scene) fn refresh_cursor_pick_if_dirty(&mut self) {
        // Под внутриигровым меню и любым модальным окном уровня курсор карту не видит: пик пуст, а флаг остаётся грязным, чтобы первый кадр после закрытия меню пересчитал пик без движения мыши ([`Self::game_form_under_modal`]).
        if self.game_form_under_modal() {
            self.cursor.pick = None;
            self.cursor.pick_dirty = true;
            return;
        }
        if !self.cursor.pick_dirty {
            return;
        }
        if self.rig.tactical_cursor && !self.input.captured {
            self.update_cursor_pick();
        }
        self.cursor.pick_dirty = false;
    }

    /// Позиция собственного курсора порта, посеянная центром кадра при первом обращении. Посев — {ДИЗ}, а не подстановка: `sub_46AE20` ставит границы (`0x46AE56`) и тут же зовёт `sub_4AD640(width >> 1, height >> 1)` (`0x46AE61..0x46AE79`) — курсор оригинала стартует в середине экрана.
    /// ⛔ ПОСЕВ, а не `unwrap_or`: прежний код подставлял центр кадра КАЖДЫЙ раз при неизвестной позиции и активно ГАСИЛ краевой скролл (`sub_402CF0` получал середину экрана, сколько ни веди мышь); значение сеется один раз и живёт дальше, вплоть до упора в границу. `None` только пока кадра нет (`frame_size == (0, 0)`, до первого [`Self::render`]): зажимать не во что.
    /// HiDPI: логический холст интерфейса — «[`InputState::frame_size`] ÷ `ui_scale`», чистая функция для юнит-теста: `(2560, 1600)` при масштабе `2` — `(1280, 800)`. Деление целочисленное, минимум `1`: нулевую ось не умеют ни раскладка, ни зажим курсора; «полпикселя» на нечётной физике округляется вниз — пиксель периметра меньше цены дробного холста.
    #[must_use]
    pub(in crate::level::scene) fn ui_canvas(physical: (u32, u32), ui_scale: f32) -> (u32, u32) {
        let k = if ui_scale.is_finite() {
            ui_scale.max(1.0)
        } else {
            1.0
        };
        // Запас `1e-3` против ошибки деления: множитель кратен 1/16 и представим точно, но частное — нет.
        let whole = |pixels: u32| (pixels as f32 / k + 1e-3).floor() as u32;
        (whole(physical.0), whole(physical.1))
    }

    /// Логический холст ЭТОГО кадра — [`Self::ui_canvas`], поле [`InputState::ui_scale`].
    #[must_use]
    pub(in crate::level::scene) fn ui_canvas_of_frame(&self) -> (u32, u32) {
        Self::ui_canvas(self.input.frame_size, self.input.ui_scale)
    }

    /// То же в `i32` — координатный тип всей раскладки интерфейса.
    #[must_use]
    pub(in crate::level::scene) fn ui_canvas_i32(&self) -> (i32, i32) {
        let (w, h) = self.ui_canvas_of_frame();
        (w as i32, h as i32)
    }

    /// HiDPI: записать новый масштаб интерфейса. Зовётся из [`Self::render`] (кадр — источник истины) и из [`UiEvent::ScaleFactorChanged`] (событие может прийти раньше кадра, а раскладка по событию уже идёт). Смена масштаба двигает ФИЗИЧЕСКОЕ место логического курсора (`логика × k`), поэтому пикинг метится грязным.
    ///
    /// Множитель — не голый масштаб ОС, а [`crate::logic::ui_scale::effective_ui_scale`] по режиму ключа порта [`crate::core::config::UI_SCALE_KEY`] (авто / ×1..×4 / как в ОС) и ТЕКУЩЕМУ физическому размеру кадра ([`InputState::frame_size`], его кэш обновляется раньше): рисование, раскладка и курсор берут ОДНО число.
    pub(in crate::level::scene) fn set_ui_scale(&mut self, scale_factor: f32) {
        // Дробный множитель — только когда у уровня есть HD-картинки: пиксель-арт 1× дробью плывёт, HD-арт сглаживается трилинейно.
        let ui_scale = crate::logic::ui_scale::effective_ui_scale_f32(
            crate::logic::ui_scale::configured_mode(),
            scale_factor,
            self.input.frame_size,
            self.ui.resources.has_hd_pictures(),
        );
        if self.input.ui_scale != ui_scale {
            self.input.ui_scale = ui_scale;
            self.cursor.pick_dirty = true;
        }
    }

    pub(in crate::level::scene) fn own_cursor(&mut self) -> Option<(f32, f32)> {
        if self.input.frame_size.0 == 0 || self.input.frame_size.1 == 0 {
            return self.input.cursor_screen;
        }
        let seed = crate::logic::cursor::center(self.ui_canvas_of_frame());
        Some(*self.input.cursor_screen.get_or_insert(seed))
    }

    /// Один шаг собственного курсора ≙ ветки `0x4AD1A1`/`0x4AD267` опроса устройства: позиция += уже домноженная на чувствительность дельта, затем зажим в `[-1, W] × [-1, H]`. `scaled` — то же произведение (`xmm1`, {ДИЗ} `0x4AD1B7`), которое вызывающий кладёт в [`InputState::cursor_delta`] для камеры: у оригинала один регистр на оба потребителя.
    /// Возвращает новую позицию, если кадр уже есть; `None` — зажимать не во что. HiDPI: зажим в ЛОГИЧЕСКОМ холсте ([`Self::ui_canvas_of_frame`]): курсор живёт в тех же координатах, что раскладка интерфейса; пороги краевого скролла (`x < 2.0`, `x > W - 3`) — авторские пиксели 640×480 и в логическом холсте сохраняют смысл при любом DPI.
    pub(in crate::level::scene) fn advance_own_cursor(
        &mut self,
        scaled: (f32, f32),
    ) -> Option<(f32, f32)> {
        let position = self.own_cursor()?;
        let size = self.ui_canvas_of_frame();
        let size = (size.0 as f32, size.1 as f32);
        Some(crate::logic::cursor::advance(position, scaled, size))
    }

    /// Единственное место, куда пишется позиция собственного курсора. Зажим и здесь, а не только в [`Self::advance_own_cursor`]: через этот вход идёт ОС-позиция (`UiEvent::CursorPosition`) на платформах, где указатель не удалось запереть, и «свой курсор» обязан жить по своим границам, кто бы его ни толкнул.
    /// Заодно метит пикинг грязным (без этого клик уходил в старую точку) и показывает позицию открытому диалогу настроек, чтобы ползунок тянулся за курсором, который игрок ВИДИТ.
    pub(in crate::level::scene) fn place_own_cursor(&mut self, position: (f32, f32)) {
        // HiDPI: зажим в логическом холсте — [`Self::advance_own_cursor`].
        let canvas = self.ui_canvas_of_frame();
        let position = if canvas.0 == 0 || canvas.1 == 0 {
            position
        } else {
            crate::logic::cursor::clamp(position, (canvas.0 as f32, canvas.1 as f32))
        };
        self.input.cursor_screen = Some(position);
        self.cursor.pick_dirty = true;
        self.notify_options_of_cursor(position);
    }

    /// Наведение курсора на открытый диалог настроек уровня. ⛔ Держит ЗАЖАТОЕ состояние левой кнопки, а не литеральный `false`: `Hotspot::on_mouse` пересобирает состояние из `(inside, down)`, и движение, объявившее кнопку отпущенной, роняет нажатую в `Hover`, после чего отпускание не срабатывает ничем.
    /// Настоящая мышь дёргается на пиксель между нажатием и отпусканием — так все кнопки диалога стали ненажимаемыми. Молчит, пока поверх висит модальный вопрос: у оригинала он крутит свой цикл (`sub_47A9C0`), и до диалога мышь не доходит.
    pub(in crate::level::scene) fn notify_options_of_cursor(&mut self, position: (f32, f32)) {
        if self.questions.menu.is_some() {
            return;
        }
        let down = self.input.mouse.left;
        let (x, y) = (position.0 as i32, position.1 as i32);
        if let Some(view) = self.shell.options.as_mut() {
            // ⛔ Замок реестра отпускается ВНУТРИ блока, до того как на сцене выполнится что-то ещё, — правило нереентрантности, как у соседних обработчиков мыши.
            let config = crate::core::config::registry()
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            view.on_mouse_move(x, y, down, &config);
        }
    }

    /// Пересчитывает [`CursorState::pick`] из [`InputState::cursor_screen`], [`CameraRig::camera`],
    /// [`InputState::frame_size`], [`Self::bodies`] — ПРОИЗВОДНАЯ, не «обработчик события» (звать через
    /// [`Self::refresh_cursor_pick_if_dirty`]; почему — [`CursorState::pick_dirty`]). No-op (пик →
    /// `None`), пока нет [`World::grid`], позиции курсора или кадра `(0, 0)`. `max_distance` =
    /// [`Camera::far_plane`]: [`pick::MISS_DISTANCE`] (`50.0`, тактическая камера ОРИГИНАЛА,
    /// `~10..15` над землёй) не годится — дефолтная камера порта кадрирует уровень с `2.2 *
    /// bounds_radius` (на `h_house` дальше `50` от ближайшего гекса), и каждый пик давал
    /// [`Pick::Miss`]; ФОЛБЭК-точка промаха остаётся `50.0`.
    /// Тела — УЗКОЙ дверью: курсор оригинала — `sub_55D980` → `sub_4993C0(…, 103)`, конструктор
    /// сразу трассирует `sub_5208F0`, третья маска `0x10000` ⇒ [`Self::bodies_on_map`], не
    /// [`Self::bodies`] (сидящий в машине не ловится; адреса — в доке двери). Предикат ④ ≙
    /// `sub_546BC0`: тело, из глаз которого смотрит камера, выпадает; функция берёт номер объекта у
    /// наглядного двойника, достаёт объект и хвостом уходит в `sub_445B70` (`[ДИЗ 0x546BD8: jmp
    /// 0x445b70]`):
    /// ```text
    /// 0x445b7c  call dword ptr [edx + 0x1c]   ; слот 7 мира
    /// 0x445b7f  mov  eax, [eax + 0x4c]
    /// 0x445b82  cmp  dword ptr [eax - 4], 2   ; режим камеры РОВНО 2 -- вид из глаз бойца
    /// 0x445b86  jne  0x445b94                 ; ...иначе 0
    /// 0x445b88  cmp  dword ptr [0x70e844], esi ; ...и это ИМЕННО ЭТОТ объект
    /// 0x445b8e  jne  0x445b94
    /// 0x445b90  mov  al, 1
    /// ```
    /// `dword_70E844` пишет `sub_4B7C10` (меш, к кости которого привязана камера), обнуляют
    /// `sub_4B7DD0`/`sub_4B84B0` ⇒ номер тела, из глаз которого смотрят; у порта оба условия —
    /// [`Camera::attached_body`], то же чтение у
    /// [`crate::level::gpu::GpuLevel::set_hidden_character`]. ⛔ Спрашивается МАСКА, не «у камеры
    /// кто-то есть»: бит `0x20` взведён у курсора (`103`) и снят у пули (`128`), поэтому
    /// [`Self::fire_one_bullet`] предикат НЕ применяет. ⚠️ Предикат ③ (бит `0x02`) не применяется —
    /// долг: нет читаемого поля (`shot::TracerMask::only_visible_bodies`).
    pub(in crate::level::scene) fn update_cursor_pick(&mut self) {
        let (Some(grid), Some((screen_x, screen_y))) =
            (self.world.grid.as_ref(), self.input.cursor_screen)
        else {
            self.cursor.pick = None;
            return;
        };
        let (width, height) = self.input.frame_size;
        if width == 0 || height == 0 {
            self.cursor.pick = None;
            return;
        }
        let origin = self.rig.camera.position();
        // HiDPI: курсор живёт в ЛОГИЧЕСКИХ пикселях ([`InputState::cursor_screen`]), луч анпроецируется против ФИЗИЧЕСКОГО кадра ([`InputState::frame_size`], [`Camera::cursor_ray`] нормализует точку в NDC): логическая точка умножается обратно. Отношение «точка ÷ размер» от множителя не зависит — пик одинаков при любом DPI.
        let k = self.input.ui_scale;
        let direction =
            self.rig
                .camera
                .cursor_ray(screen_x * k, screen_y * k, width as f32, height as f32);
        let max_distance = self.rig.camera.far_plane();
        let far = [
            origin[0] + direction[0] * max_distance,
            origin[1] + direction[1] * max_distance,
            origin[2] + direction[2] * max_distance,
        ];
        // Торговец ЛОВИТСЯ лучом наравне со всеми. Раньше исключался как «не рисуется вовсе»; фигура есть, и замер владельца показал обратную сторону исключения: курсор над Сам-Ли не менялся, будто игра его не видит. Тот же разворот у [`Self::occupancy_by_hex`]: маршрут и наведение обязаны отвечать про одно тело одинаково.
        // Буфер вынимается из сцены на время заполнения — обход тел держит `&self`, писать в поле сцены нельзя; `mem::take` оставляет тот же буфер, выделения памяти на кадр по-прежнему нет (ради чего поле и заведено).
        let mut scratch = std::mem::take(&mut self.cursor.body_scratch);
        scratch.clear();
        // Предикат ④: спрашиваем МАСКУ курсора, а не «привязана ли камера».
        let camera_body = shot::TracerMask(shot::CURSOR_MASK)
            .skips_camera_body()
            .then(|| self.rig.camera.attached_body())
            .flatten();
        scratch.extend(
            self.bodies_on_map()
                .filter(|&(number, _)| Some(number) != camera_body)
                // Незамеченный враг не попадает и под КУРСОР: его нет в кадре, невидимый цилиндр наведения был бы путаницей (то же правило, каким торговец когда-то исключался из пика).
                .filter(|&(number, _)| !self.fog_hides_body(number))
                .filter_map(|(number, placement)| {
                    self.cursor_body(number, placement.position, origin, direction)
                }),
        );
        // Труп (запись сущности стёрта смертью, `sub_51F590`) луч курсора НЕ ловит: трасса курсора `sub_55D980` (`ShotTracer` маской 103) обходит РЕЕСТР сущностей, а стёртой записи в нём нет. Даже если бы попадание было, `device->entity()` (`0x569740`: `[this+0x64]`, слот реестра `sub_515C40`) отдал бы нуль, и посетитель `sub_573360` вернул бы `Null`, а клик Use-менеджера (`sub_569380`: `this+5 == 0`, имени нет) ничего не открыл бы. Раньше порт достраивал «осиротевшие» трупы кандидатами луча {ВЫВ: «иначе use-клик по трупу недостижим»} — над трупом и лежащей рядом добычей курсор становился активным `Use`, а клик открывал полку; у оригинала так нет. Добыча трупа берётся из слота земли `S_GROUND` (радиус 2.0 вокруг ног стоящего бойца), а не кликом по трупу.
        self.cursor.body_scratch = scratch;
        // kind-4 кандидаты: каждое размещение с `use` и `box_size` ([`crate::logic::pick::ObjectCandidate`]). {ДИЗ sub_570DA0} У оригинала трасса по мешу: объект с нарисованной сеткой ловит луч своими треугольниками — неподвижные куски ([`Destruction::object_static_mesh_trace`]) и створка в ТЕКУЩЕЙ позе ([`Self::door_mesh_distance`]); промах по сетке — не кандидат. {ДАН} Ящик `box_size` бывает ошибкой данных: у `Box127` карты `pd_5floor_ua` он 33×26 м и стоит не там, где шкафы, — по ящику курсор над всем залом показывал «использовать», а клик уводил бойца к шкафу. Ящик остаётся только у объекта без сетки. Идентификатор — индекс записи в `level_objects`; [`Self::cursor_target`] и [`Self::use_object_at_cursor`] разворачивают его в имя.
        let mut objects = std::mem::take(&mut self.cursor.object_scratch);
        objects.clear();
        let usable: Vec<(usize, String, [f32; 3], [f32; 3])> = self
            .objects
            .level
            .iter()
            .enumerate()
            .filter(|(index, object)| u32::try_from(*index).is_ok() && object.is_usable())
            // Открытая дверь ловит луч только своей створкой в ТЕКУЩЕЙ позе, выбитая — никак: оригинал выбирает по мешу, а статичная рамка (закрытая поза) перехватывала бы клики сквозь проём ([`Self::door_is_passed_through`]).
            .filter(|(_, object)| {
                !self.door_is_passed_through(&object.name)
                    || (!self
                        .objects
                        .doors
                        .get(&object.name)
                        .is_some_and(|door| door.forced)
                        && self.door_mesh_crossed(&object.name, origin.to_array(), far))
            })
            .filter_map(|(index, object)| {
                let (low, high) = object.box_aabb()?;
                Some((index, object.name.clone(), low, high))
            })
            .collect();
        for (index, name, low, high) in usable {
            let has_mesh = self
                .objects
                .object_draws
                .get(&index)
                .is_some_and(|draws| !draws.is_empty());
            let mesh_distance = if has_mesh {
                let moving: Vec<usize> = self
                    .objects
                    .anim_parts
                    .iter()
                    .filter(|part| part.name.eq_ignore_ascii_case(&name))
                    .flat_map(|part| part.draws.iter().map(|(draw, _)| *draw))
                    .collect();
                let fixed = self
                    .destruction
                    .object_static_mesh_trace(
                        index,
                        &self.objects.object_draws,
                        &moving,
                        &self.world.prepared,
                    )
                    .cast(origin.to_array(), direction.to_array(), max_distance)
                    .map(|hit| hit.distance);
                let live = self.door_mesh_distance(
                    &name,
                    origin.to_array(),
                    direction.to_array(),
                    max_distance,
                );
                match fixed.into_iter().chain(live).min_by(f32::total_cmp) {
                    Some(distance) => Some(distance),
                    None => continue,
                }
            } else {
                None
            };
            objects.push(crate::logic::pick::ObjectCandidate {
                id: index as u32,
                low,
                high,
                mesh_distance,
            });
        }
        self.cursor.object_scratch = objects;
        self.cursor.pick = Some(pick::pick_ray_world(
            origin,
            direction,
            grid,
            Some(&FireTrace::new(
                &self.level,
                &self.objects,
                self.world.clock_seconds,
            )),
            &self.cursor.body_scratch,
            &self.cursor.object_scratch,
            max_distance,
        ));
    }

    /// Кандидат-тело луча курсора: треугольники ТЕКУЩЕЙ позы, как у пули ([`Self::bullet_body`]). {ДИЗ 0x55DBB8} курсор строит трассер маской `0x67`; бит `8` маски ({ДИЗ 0x4994D6..0x4994DB} → байт `+0x63`) у неё снят, и {ДИЗ 0x520DA8..0x520DBC} `sub_5208F0` передаёт этот нулевой байт в `sub_547DA0` → `RealEntity::trace`, где {ДИЗ 0x44AAA4} он уводит на перебор треугольников деформированного скина (`sub_4B29D0`, `0x44ABB0`), а не на ящик. Луч мимо фигуры (между ног, под рукой) тело не выбирает — побеждает то, что за ним ({ПСК sub_5208F0}: тело берётся, только если оно ближе уже найденной геометрии и объекта).
    /// Тело, чей ящик позы ({ДИЗ 0x44AA27} мировой ящик сущности — первый отсев `RealEntity::trace`) луч не пересекает, отсеивается ДО копирования треугольников: курсор пересчитывается на каждое движение мыши, а копировать позы всех тел карты ради одного-двух под лучом незачем. `None` — тело не может попасть под луч. Без позы (безоконный прогон, тело не нарисовано) — запасной цилиндр, как у пули.
    fn cursor_body(
        &self,
        number: usize,
        base: [f32; 3],
        origin: Vec3,
        direction: Vec3,
    ) -> Option<BodyCandidate> {
        // Грубый ящик содержит точный ящик вершин (у тела, которого кадр не рисовал, это куб вокруг места: вершины ради отсева не считаются); пропущенное им тело проверяет точный ящик и треугольники в `body_ray_distance`, так что исход выбора тот же.
        if let Some((low, high)) = self.bullet_loose_box(number) {
            if !self.inflight.posed_mesh_seam.contains_key(&number) {
                pick::ray_vs_aabb(origin, direction, low, high)?;
            }
        }
        Some(self.bullet_body(number, base))
    }

    /// [`CursorState::pick`], превращённый в [`CursorTarget`], по которому ветвится цепочка `crate::logic::cursor_manager::choose_cursor_manager`. Разрешение team → [`TargetSide`] живёт в [`squad::side_of`], не здесь: чтобы научить порт настоящей таблице сторон, меняется ОДНО место, рядом с [`crate::logic::squad::can_select`] — второй половиной того же вопроса про строку команды.
    #[must_use]
    pub(in crate::level::scene) fn cursor_target(&self) -> CursorTarget {
        match self.cursor.pick {
            Some(Pick::Body { id, .. }) => {
                let index = id as usize;
                let is_selected = self.world.selected == Some(index);
                // `try_body` == None — номер без записи. Трупы луч курсора не ловит ([`Self::update_cursor_pick`], `sub_55D980` обходит реестр), так что сюда доходит лишь устаревший пик; ответ — `TargetSide::Other`.
                // Сторона цели — из СЛОВА записи (`sub_516670` = `byte [entity+8]`), не из строки расстановки: носитель при посадке принимает сторону пассажира СЛОВОМ (`sub_515A30`/`sub_518F80`), строка остаётся «none»/«enemy», и seated-ветка селектора (`cmp eax,4` → Select) не видела свою машину — любой клик уходил в Landing («даже по самой машине кликнуть — её не получается выделить, просто высаживается»).
                // Тот же второй хозяин стороны, что чинился в [`Self::try_select`] и [`Self::hidden_movement_candidate`]. Труп без записи идёт прежней строкой — слова у него нет.
                let side = match self.world.entities.entry(index) {
                    Some(entry) => squad::side_of_word(entry.word().team()),
                    None => self
                        .try_body(index)
                        .map(|placement| squad::side_of(&placement.team))
                        .unwrap_or(TargetSide::Other),
                };
                CursorTarget::Entity(EntityTarget {
                    is_selected,
                    side,
                    // `sub_5767A0(sub_576080(sel, e))` — ОТНОШЕНИЕ пары «выделенный ↔ под курсором», спрос стоит в `sub_573360` РАНЬШЕ сторон (`0x5734BF`): поэтому наведение на врага само даёт `AttackCursorMgr` без Ctrl, а зажатый Alt (модификаторы проверяются ещё раньше) возвращает разговорный `Use`.
                    // Предикат — [`Self::hostile_between`]; подстановка «`side == TargetSide::Enemy`» не срабатывала ни разу: [`crate::logic::squad::side_of`] отвечает `Player`/`Other` и никогда `Enemy`.
                    hostile: self
                        .world
                        .selected
                        .is_some_and(|selected| self.hostile_between(selected, index)),
                    // `e->vtable[7]` — «во что можно сесть». Раньше литеральный `None` («у порта нет носителей») делал обе ветки посадки недостижимыми; теперь оба предиката сняты с прототипа: `sub_517300` ([`PopulationPlacement::is_robot`]) и `sub_517340` ([`PopulationPlacement::is_tech`], [`hack::is_tech`]).
                    carrier: self.try_body(index).map(|placement| {
                        cursor_manager::CarrierTarget {
                            is_robot: placement.is_robot,
                            is_shipment: placement.is_tech,
                            side,
                            // `sub_516670(v)` сырым числом: маска `test al, 0xD` у `0x573542` применяется к нему, а не к [`TargetSide`].
                            // Трамвай, в который пускают ([`Self::boards_as_unowned`]), отвечает как ничейный.
                            side_code: i32::from(self.boarding_team_of(index)),
                        }
                    }),
                })
            }
            // kind 2 (геометрия) и kind 4 (ИМЕНОВАННЫЙ ОБЪЕКТ) — отдельные исходы трассы оригинала,
            // луч порта даёт только первый (`logic/pick.rs`), поэтому `CursorTarget::Named` не имел
            // производителя и дверь открывалась только с `Alt`. Порт отвечает с другого конца, как
            // [`crate::logic::doors::Doors::object_on_cell`] для КЛИКА: от гекса к объекту реестра
            // (`dword_70FC4C+44`); конъюнкт `(+32 & 4)` `sub_436BC0` — строка `use` из `.mllev`
            // ([`crate::logic::doors::Doors::is_usable`]) — спрашивается здесь, членство в реестре
            // — [`Self::usable_object_on_hex`].
            // `IsClosed()` НЕ спрашивается: он только у ПОДПИСИ курсора (`sub_436BC0` →
            // `sub_522080` → `sub_567540`), тест менеджера (`sub_5663A0`) принимает любое имя
            // реестра (`sub_578040`), как клик (`sub_56FE80` → vt+16 toggle): ОТКРЫТЫЙ
            // зарегистрированный объект остаётся `Use` (второй клик закрывает дверь/открывает
            // полку; проходимость держат рёбра сетки, `Entity::Toggle` их переписал; «открытая
            // дверь — земля» сломалась на живых пробах: клик шёл сквозь сейф).
            // ОТСТУПЛЕНИЕ: `walkable` = `false`, а не ответ: оригинал решает `sub_5239C0(name)` —
            // UNRESOLVED; порт — «клетка несёт закрытый объект, отвечающий на `use`». Платформа
            // ЛИФТА проходима (`LiftCells::platform`, `walkable` `true`): клик заходит на платформу
            // (`Move`), юз — Alt+ЛКМ или кнопка HUD (`sub_5239C0` не разведён); иначе приказ «зайти
            // в лифт» сам переключал лифт.
            Some(Pick::Hex { hex, .. }) => match self.usable_object_on_hex(hex) {
                Some(name) => CursorTarget::Named {
                    walkable: self.objects.lifts.contains_key(&name.to_ascii_lowercase()),
                },
                None => CursorTarget::Hex,
            },
            // Kind 4: луч попал в AABB `use`-размещения ([`Self::update_cursor_pick`]). Гейт тот же, что у гексовой руки ниже ([`Self::usable_named_object`]): `use` + членство в реестре; конъюнкт `is_closed` снят и здесь (у оригинала он гейтит только подпись, не курсор/клик). Провал гейта — гекс размещения как plain ground.
            // Лифт и тут `walkable: true` — той же правкой «платформа проходима», что гексовая рука выше.
            Some(Pick::Named { id, .. }) => {
                match self
                    .object_name_by_index(id as usize)
                    .and_then(|name| self.usable_named_object(&name))
                {
                    Some(name) => CursorTarget::Named {
                        walkable: self.objects.lifts.contains_key(&name.to_ascii_lowercase()),
                    },
                    None => CursorTarget::Hex,
                }
            }
            Some(Pick::Miss { .. }) | None => CursorTarget::Nothing,
        }
    }

    /// Створка двери пройдена насквозь (открыта или выбита): курсор над ней не `use`, клик идёт ходьбой. Мебель/контейнер с `use` и лифт сюда не относятся — они открываются окном/платформой, а не створкой.
    /// {ДИЗ `sub_567540`/`sub_522080`: подпись курсора у двери только при `IsClosed()` (`sub_436BC0`)}; закрыть открытую дверь рукой оригинал не предлагает: Use-проверка `sub_5663A0` над ней отказывает ([`Self::open_door_refuses_use`]).
    #[must_use]
    pub(in crate::level::scene) fn door_is_passed_through(&self, name: &str) -> bool {
        self.objects.doors.is_passed_through(name)
            && !self.objects.level.opens_as_furniture(name)
            && !self.objects.lifts.contains_key(&name.to_ascii_lowercase())
    }

    /// Use-проверка оригинала отказывает над створкой ОТКРЫТОЙ (или выбитой) двери: {ДИЗ `sub_5663A0`: ветка имени зовёт `sub_567540` и принимает только при его `1`; `sub_567540` → `sub_522080` → `sub_436BC0` = `use && IsClosed()` ложно у открытой двери, а в бюро (`sub_578040`) двери нет — `return 0`, вида курсора в снимок не пишет}. Итог у оригинала: над открытой створкой стрелка [`crate::logic::cursors::CursorKind::Normal`] (умолчание снимка, `0x55F5C3`), подписи нет, щелчок ничего не делает (менеджер не принят, `sub_569380` не зовётся).
    /// YOLO «закрывать открытые двери щелчком» ([`crate::core::config::YOLO_CLOSE_OPEN_DOORS_KEY`]) снимает отказ: курсор «использовать», щелчок закрывает дверь с подходом и ценой ОД.
    /// Гекс проёма открытой двери от галки не зависит — там ходьба ([`Self::usable_object_on_hex`]).
    #[must_use]
    pub(in crate::level::scene) fn open_door_refuses_use(&self, name: &str) -> bool {
        self.door_is_passed_through(name)
            && !yolo_on(crate::core::config::YOLO_CLOSE_OPEN_DOORS_KEY)
    }

    /// Створка ОТКРЫТОЙ двери под курсором (луч попал в неё), а Use-проверка оригинала по ней отказывает ([`Self::open_door_refuses_use`]).
    #[must_use]
    pub(in crate::level::scene) fn cursor_over_refused_open_door(&self) -> bool {
        self.cursor
            .pick
            .and_then(|pick| pick.named())
            .and_then(|index| self.object_name_by_index(index as usize))
            .is_some_and(|name| self.open_door_refuses_use(&name))
    }

    /// Имя размещения по индексу кандидата пика ([`CursorState::object_scratch`] несёт индексы записей [`WorldObjects::level`]).
    #[must_use]
    pub(in crate::level::scene) fn object_name_by_index(&self, index: usize) -> Option<String> {
        self.objects
            .level
            .get(index)
            .map(|object| object.name.clone())
    }

    /// Гейт курсора и клика над объектом, найденным ЛУЧОМ (kind 4): имя размещения несёт `use` (конъюнкт `+32 & 4` `sub_436BC0`), а у зарегистрированного имени состоит в реестре клеток (`Doors::is_usable`).
    /// Конъюнкт `IsClosed` НЕ спрашивается: у оригинала он гейтит только подпись курсора (`sub_436BC0` → `sub_522080` → `sub_567540`), сам `UseCursorMgr` принимает имя из реестра (`sub_578040`/`sub_5663A0`), открыто или закрыто. Прежний гейт прятал ОТКРЫТЫЙ объект и от курсора, и от клика лучом: повторное вскрытие контейнера (окно остатка) и закрытие двери кликом были недостижимы.
    #[must_use]
    pub(in crate::level::scene) fn usable_named_object(&self, name: &str) -> Option<String> {
        let use_label = self
            .objects
            .level
            .by_name(name)
            .find_map(|object| object.use_label.as_deref())
            .map(str::to_owned)?;
        let registered = !self.objects.doors.cells().cells(name).is_empty();
        if registered && !self.objects.doors.is_usable(name, Some(&use_label)) {
            return None;
        }
        Some(name.to_owned())
    }

    /// Имя зарегистрированного `use`-объекта, чьи клетки содержат `hex`, — замена порта kind-4 пика оригинала ([`Self::cursor_target`]: обоснование и конъюнкт `sub_436BC0`). Открытость объекта из руки больше НЕ исключает (комментарий в теле).
    /// Делит [`crate::logic::doors::Doors::object_on_cell`] с [`Self::use_object_at_cursor`], а не держит вторую копию поиска: курсор и клик не должны расходиться в том, что под указателем — дефект цепочки менеджеров из `recon-cursor-managers.md` §6 п.8.
    pub(in crate::level::scene) fn usable_object_on_hex(&self, hex: usize) -> Option<String> {
        let grid = self.world.sealed_grid.as_ref()?;
        let (x, y) = grid.coords(hex)?;
        // Клетка ПЛАТФОРМЫ лифта отвечает его именем, как гекс размещения («Alt+клик по краю площадки не юзает лифт»): AABB юза у порта статичен (на нижней высоте), луч над краем площадки попадает в пол верхнего этажа раньше AABB, Named-пик молчит и Alt+клик по периметру отказывал «carries no usable object».
        // У оригинала пик идёт по МЕШУ платформы и едет вместе с ней; гексовая рука по клеткам платформы — тот же ответ «под курсором лифт».
        for name in self.objects.lift_cells.names() {
            if self
                .objects
                .lift_cells
                .group(name)
                .is_some_and(|group| group.platform.contains(&(x, y)))
                && self.objects.lifts.contains_key(name)
            {
                return Some(name.to_owned());
            }
        }
        // Тот же источник, что у клика ([`Self::use_object_at_cursor`]): реестр проходимости, а
        // когда гекс не зарегистрирован — размещение по гексу ([`LevelObjects::usable_on_hex`]);
        // иначе курсор над незарегистрированным контейнером (`BMachine`, нет в china_town.grid)
        // читал бы землю и ЛКМ по банкомату шла ходьбой. ОТКРЫТЫЙ зарегистрированный объект
        // остаётся Use: `UseCursorMgr` (`sub_5663A0`) принимает любое имя реестра (`sub_578040`),
        // как клик (`sub_56FE80` → vt+16 = toggle), а `sub_436BC0` (`use && IsClosed`) гейтит лишь
        // ПОДПИСЬ (`sub_522080` → `sub_567540`): повторный клик закрывает дверь / открывает остаток
        // полки (`container reopened`), проходимость — в рёбрах сетки (`Entity::Toggle`).
        if let Some(name) = self.objects.doors.object_on_cell(x, y) {
            // Открытая/выбитая дверь — проём: курсор «идти», клик не закрывает створку ([`Self::door_is_passed_through`]).
            if self.door_is_passed_through(name) {
                return None;
            }
            let use_label = self
                .objects
                .level
                .by_name(name)
                .find_map(|object| object.use_label.as_deref())
                .map(str::to_owned);
            return self
                .objects
                .doors
                .is_usable(name, use_label.as_deref())
                .then(|| name.to_owned());
        }
        self.objects.level.usable_on_hex(x as i32, y as i32)
    }
}
