//! Вход: холст интерфейса, собственный курсор, выбор цели под курсором.

use crate::level::scene::*;

impl GameScene {
    /// CRITICAL FIX: refreshes [`Self::cursor_pick`] via [`Self::update_cursor_pick`], but
    /// ONLY when [`Self::cursor_pick_dirty`] says an input actually changed since the last refresh
    /// -- that field's own doc lists every site that sets it, and why an earlier revision
    /// (refreshing only from `UiEvent::CursorPosition`) left the pick silently stale the moment the
    /// camera moved under a stationary cursor. Called once per [`Self::render`] (before
    /// [`GridOverlayKey`] is built, so the SAME frame's overlay reflects the fresh pick) and once
    /// more at the top of [`Self::handle_tactical_click`] (a click can arrive in the same input
    /// batch as the event that dirtied this, before `render` gets a chance to run first this
    /// frame; idempotent here, so paying for it twice in the common case costs one branch, not a
    /// second trace).
    pub(in crate::level::scene) fn refresh_cursor_pick_if_dirty(&mut self) {
        if !self.cursor_pick_dirty {
            return;
        }
        if self.tactical_cursor && !self.captured {
            self.update_cursor_pick();
        }
        self.cursor_pick_dirty = false;
    }

    /// Позиция собственного курсора порта, посеянная центром кадра при первом обращении.
    ///
    /// Посев — [ДИЗ], а не подстановка: `sub_46AE20` ставит границы (`0x46AE56`) и тут же зовёт
    /// `sub_4AD640(width >> 1, height >> 1)` (`0x46AE61..0x46AE79`), то есть курсор оригинала
    /// стартует ровно в середине экрана.
    ///
    /// ⛔ Именно ПОСЕВ, а не `unwrap_or`. Прежний код подставлял центр кадра КАЖДЫЙ раз, когда
    /// позиция была неизвестна, — и тем самым активно ГАСИЛ краевой скролл: сколько бы игрок ни
    /// вёл мышь, `sub_402CF0` получал середину экрана. Здесь значение сеется один раз и дальше
    /// живёт своей жизнью, вплоть до упора в границу.
    ///
    /// `None` только пока кадра нет вовсе (`frame_size == (0, 0)`, до первого [`Self::render`]) —
    /// зажимать тогда не во что.
    /// HiDPI: логический холст интерфейса — «[`Self::frame_size`] ÷ `ui_scale`», чистая
    /// функция для юнит-теста. `(2560, 1600)` при масштабе `2` — это `(1280, 800)`; при `1` —
    /// физика без изменений. Деление целочисленное, минимум `1`: нулевую ось не умеют ни
    /// раскладка, ни зажим курсора, а «полпикселя» на нечётной физике просто округляется вниз —
    /// расхождение в пиксель периметра интерфейса меньше цены дробного холста.
    #[must_use]
    pub(in crate::level::scene) fn ui_canvas(physical: (u32, u32), ui_scale: u32) -> (u32, u32) {
        let k = ui_scale.max(1);
        (physical.0 / k, physical.1 / k)
    }

    /// Логический холст ЭТОГО кадра — см. [`Self::ui_canvas`] и поле [`Self::ui_scale`].
    #[must_use]
    pub(in crate::level::scene) fn ui_canvas_of_frame(&self) -> (u32, u32) {
        Self::ui_canvas(self.frame_size, self.ui_scale)
    }

    /// То же в `i32` — координатный тип всей раскладки интерфейса.
    #[must_use]
    pub(in crate::level::scene) fn ui_canvas_i32(&self) -> (i32, i32) {
        let (w, h) = self.ui_canvas_of_frame();
        (w as i32, h as i32)
    }

    /// HiDPI: записать новый масштаб интерфейса. Вызывается из [`Self::render`] (кадр —
    /// источник истины) и из [`UiEvent::ScaleFactorChanged`] (событие может прийти раньше
    /// следующего кадра, а раскладка по событию уже идёт). Смена масштаба двигает ФИЗИЧЕСКОЕ
    /// место логического курсора (`логика × k`), поэтому пикинг метится грязным.
    pub(in crate::level::scene) fn set_ui_scale(&mut self, scale_factor: f32) {
        let ui_scale = skin_ui::scene::GpuFrame::whole_ui_scale(scale_factor);
        if self.ui_scale != ui_scale {
            self.ui_scale = ui_scale;
            self.cursor_pick_dirty = true;
        }
    }

    pub(in crate::level::scene) fn own_cursor(&mut self) -> Option<(f32, f32)> {
        if self.frame_size.0 == 0 || self.frame_size.1 == 0 {
            return self.cursor_screen;
        }
        let seed = crate::logic::cursor::center(self.ui_canvas_of_frame());
        Some(*self.cursor_screen.get_or_insert(seed))
    }

    /// Один шаг собственного курсора ≙ ветки `0x4AD1A1`/`0x4AD267` опроса устройства: позиция
    /// += уже домноженная на чувствительность дельта, затем зажим в `[-1, W] × [-1, H]`.
    ///
    /// `scaled` — то же самое произведение (`xmm1`, [ДИЗ] `0x4AD1B7`), которое вызывающий кладёт
    /// в [`Self::cursor_delta`] для камеры: в оригинале это буквально один регистр на оба
    /// потребителя.
    ///
    /// Возвращает новую позицию, если кадр уже есть; `None` — если зажимать ещё не во что.
    ///
    /// HiDPI: зажим — в ЛОГИЧЕСКОМ холсте ([`Self::ui_canvas_of_frame`]): курсор живёт в тех
    /// же координатах, в которых раскладывается интерфейс. Пороги краевого скролла (`x < 2.0`,
    /// `x > W - 3`) — авторские пиксели 640×480, и в логическом холсте они сохраняют смысл при
    /// любом DPI.
    pub(in crate::level::scene) fn advance_own_cursor(
        &mut self,
        scaled: (f32, f32),
    ) -> Option<(f32, f32)> {
        let position = self.own_cursor()?;
        let size = self.ui_canvas_of_frame();
        let size = (size.0 as f32, size.1 as f32);
        Some(crate::logic::cursor::advance(position, scaled, size))
    }

    /// Единственное место, куда записывается позиция собственного курсора.
    ///
    /// Зажим стоит и здесь, а не только в [`Self::advance_own_cursor`]: через этот же вход идёт
    /// ОС-позиция (`UiEvent::CursorPosition`) на платформах, где указатель не удалось запереть, и
    /// «свой курсор» обязан жить по своим границам независимо от того, кто его толкнул.
    ///
    /// Помимо записи делает ровно две вещи, которые раньше были размазаны по двум обработчикам:
    /// метит пикинг грязным (без этого клик уходит в старую точку — цена ошибки уже оплачена,
    /// см. `d739170`) и показывает новую позицию открытому диалогу настроек, чтобы ползунок
    /// тянулся за курсором, которого игрок ВИДИТ.
    pub(in crate::level::scene) fn place_own_cursor(&mut self, position: (f32, f32)) {
        // HiDPI: зажим в логическом холсте — см. [`Self::advance_own_cursor`].
        let canvas = self.ui_canvas_of_frame();
        let position = if canvas.0 == 0 || canvas.1 == 0 {
            position
        } else {
            crate::logic::cursor::clamp(position, (canvas.0 as f32, canvas.1 as f32))
        };
        self.cursor_screen = Some(position);
        self.cursor_pick_dirty = true;
        self.notify_options_of_cursor(position);
    }

    /// Наведение курсора на открытый диалог настроек уровня.
    ///
    /// ⛔ Держит ЗАЖАТОЕ состояние левой кнопки, а не литеральный `false`: `Hotspot::on_mouse`
    /// пересобирает состояние из `(inside, down)`, и движение, объявившее кнопку отпущенной,
    /// роняет нажатую кнопку в `Hover`, после чего отпускание не срабатывает ничем. Настоящая
    /// мышь дёргается на пиксель между нажатием и отпусканием — так все кнопки этого диалога
    /// когда-то и стали ненажимаемыми.
    ///
    /// Молчит, пока поверх диалога висит модальный вопрос: у оригинала он крутит собственный цикл
    /// (`sub_47A9C0`), и до диалога мышь тогда не доходит.
    pub(in crate::level::scene) fn notify_options_of_cursor(&mut self, position: (f32, f32)) {
        if self.question.is_some() {
            return;
        }
        let down = self.held_mouse_buttons.0;
        let (x, y) = (position.0 as i32, position.1 as i32);
        if let Some(view) = self.options.as_mut() {
            // ⛔ Замок реестра отпускается ВНУТРИ блока, до того как на сцене выполнится что-то
            // ещё, — то же правило нереентрантности, что у соседних обработчиков мыши.
            let config = crate::core::config::registry()
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            view.on_mouse_move(x, y, down, &config);
        }
    }

    /// CRITICAL FIX: recomputes [`Self::cursor_pick`] from [`Self::cursor_screen`], this
    /// scene's own [`Self::camera`] and [`Self::frame_size`] -- a DERIVATION of those three plus
    /// [`Self::bodies`], not an "event handler" (an earlier revision was called
    /// only from `UiEvent::CursorPosition`, which is exactly what left it stale under camera
    /// movement -- see [`Self::cursor_pick_dirty`]'s own doc). Call through
    /// [`Self::refresh_cursor_pick_if_dirty`], not this directly, outside of tests. A no-op (clears
    /// the pick to `None`) whenever there is nothing to trace against yet: no [`Self::grid`], no
    /// cursor position seen yet, or a `(0, 0)` frame size (`Self::frame_size`'s own doc on why that
    /// happens before the first `render`).
    ///
    /// `max_distance` is [`Self::camera`]`.`[`Camera::far_plane`] -- M5.4 CRITICAL FIX: an earlier
    /// revision reused [`pick::MISS_DISTANCE`] (`50.0`, a disassembled fact about the ORIGINAL's
    /// tactical camera, which sits `~10..15` units off the ground) as the trace's own search
    /// cutoff too. This port's own DEFAULT camera (`Camera::from_bounds`) frames a level from
    /// `2.2 * bounds_radius` away -- on `h_house` alone (a `77`-row grid, `76 * HEX_STEP_Y ~= 66`
    /// world units, so a bounds radius comfortably past `35`) that already puts the camera beyond
    /// `50` units from the nearest hex, so EVERY pick returned [`Pick::Miss`] at the scene's own
    /// starting pose -- picking only ever worked after flying `WASD` close enough to halve the
    /// distance by hand. [`Camera::far_plane`] is this port's own render-distance bound already,
    /// so reusing it here costs nothing new and guarantees the trace reaches at least as far as
    /// anything the level actually draws. See [`pick::MISS_DISTANCE`]'s own doc for why the miss
    /// FALLBACK POINT stays `50.0` regardless -- that literal's role never changed, only the
    /// search cutoff's source did.
    ///
    /// # `R6`: тела берутся УЗКОЙ дверью, и одно из них выбрасывается предикатом маски
    ///
    /// Курсор оригинала — это `sub_55D980` → `sub_4993C0(…, 103)`, а конструктор трассировщика
    /// СРАЗУ трассирует: `sub_5208F0`, третья маска обхода `0x10000`. ⇒ здесь
    /// [`Self::bodies_on_map`], а не [`Self::bodies`]: **сидящий в машине под курсор не
    /// попадает**, и наводиться на него сквозь корпус нельзя (разбор и адреса — док двери).
    ///
    /// **Предикат ④ ≙ `sub_546BC0`: тело, из глаз которого смотрит камера, из кандидатов
    /// выпадает.** Функция берёт у наглядного двойника номер объекта сцены, достаёт объект из
    /// массива мира и хвостом уходит в `sub_445B70` (`[ДИЗ 0x546BD8: jmp 0x445b70]`):
    ///
    /// ```text
    /// 0x445b7c  call dword ptr [edx + 0x1c]   ; слот 7 мира
    /// 0x445b7f  mov  eax, [eax + 0x4c]
    /// 0x445b82  cmp  dword ptr [eax - 4], 2   ; режим камеры РОВНО 2 -- вид из глаз бойца
    /// 0x445b86  jne  0x445b94                 ; ...иначе 0
    /// 0x445b88  cmp  dword ptr [0x70e844], esi ; ...и это ИМЕННО ЭТОТ объект
    /// 0x445b8e  jne  0x445b94
    /// 0x445b90  mov  al, 1
    /// ```
    ///
    /// `dword_70E844` пишет `sub_4B7C10` (меш, к кости которого привязана камера) и обнуляют
    /// `sub_4B7DD0`/`sub_4B84B0` ⇒ это номер тела, из глаз которого смотрят. У порта оба условия
    /// выражены одним полем — [`Camera::attached_body`], и то же самое чтение уже стоит у
    /// [`crate::level::gpu::GpuLevel::set_hidden_character`]: оригинал такое тело не рисует.
    /// Теперь он его ещё и не трассирует.
    ///
    /// ⛔ **Спрашивается МАСКА, а не «у камеры кто-то есть».** Бит `0x20` взведён у курсора
    /// (`103`) и снят у пули (`128`), поэтому [`Self::fire_one_bullet`] этот предикат НЕ применяет
    /// — пуля бьёт и по телу, из глаз которого смотрят. Условие, написанное здесь литералом,
    /// пришлось бы копировать во второе место с обратным знаком; условие, спрошенное у
    /// [`shot::TracerMask`], копировать не надо.
    ///
    /// ⚠️ Предикат ③ (бит `0x02`, «фигура показана в мире») тут НЕ применяется, и это долг, а не
    /// пропуск: у порта нет поля, которое он читает — см. [`shot::TracerMask::only_visible_bodies`].
    pub(in crate::level::scene) fn update_cursor_pick(&mut self) {
        let (Some(grid), Some((screen_x, screen_y))) = (self.grid.as_ref(), self.cursor_screen)
        else {
            self.cursor_pick = None;
            return;
        };
        let (width, height) = self.frame_size;
        if width == 0 || height == 0 {
            self.cursor_pick = None;
            return;
        }
        let origin = self.camera.position();
        // HiDPI: курсор живёт в ЛОГИЧЕСКИХ пикселях ([`Self::cursor_screen`]), а луч
        // анпроецируется против ФИЗИЧЕСКОГО кадра ([`Self::frame_size`], [`Camera::cursor_ray`]
        // нормализует точку в NDC) — поэтому логическая точка умножается обратно. Отношение
        // «точка ÷ размер» от множителя не зависит, то есть пик одинаков при любом DPI.
        let k = self.ui_scale as f32;
        let direction =
            self.camera
                .cursor_ray(screen_x * k, screen_y * k, width as f32, height as f32);
        let max_distance = self.camera.far_plane();
        // Торговец ЛОВИТСЯ лучом наравне со всеми. Прежде он отсюда исключался,
        // потому что «не рисуется вовсе» — а раз фигуры нет, невидимый цилиндр наведения был бы
        // чистой путаницей. Фигура есть, и замер владельца показал обратную сторону исключения:
        // курсор над Сам-Ли не менялся, будто игра его не видит. Тот же разворот сделан у
        // [`Self::occupancy_by_hex`], и по той же причине: маршрут и наведение обязаны отвечать
        // про одно тело одинаково.
        // `R4a1`: буфер вынимается из сцены на время заполнения — обход тел держит `&self`, а
        // писать в поле сцены при этом нельзя. `mem::take` оставляет буфер тем же самым, то есть
        // и выделения памяти на кадр по-прежнему нет (ради чего поле и заведено).
        let mut scratch = std::mem::take(&mut self.pick_body_scratch);
        scratch.clear();
        // `R6`, предикат ④: спрашиваем МАСКУ курсора, а не «привязана ли камера».
        let camera_body = shot::TracerMask(shot::CURSOR_MASK)
            .skips_camera_body()
            .then(|| self.camera.attached_body())
            .flatten();
        scratch.extend(
            self.bodies_on_map()
                .filter(|&(number, _)| Some(number) != camera_body)
                // п.32 (туман войны): незамеченный враг не попадает и под КУРСОР — его нет в
                // кадре, и невидимый цилиндр наведения был бы чистой путаницей (то же правило,
                // каким торговец когда-то исключался из пика: нет фигуры — нет наведения).
                .filter(|&(number, _)| !self.fog_hides_body(number))
                .map(|(number, placement)| BodyCandidate {
                    id: number as u32,
                    base: placement.position,
                }),
        );
        // Труп — такая же цель луча, как живое тело. У оригинала смерть
        // стирает ЗАПИСЬ сущности (`sub_51F590`), но узел показа остаётся в мире, и
        // трасса курсора (`sub_5208F0`, маска 0x10000) продолжает в него попадать —
        // иначе use-клик по трупу (`sub_572110`, полка земли) был бы недостижим.
        // Порт достраивает кандидатов из дома трупов: ТОЛЬКО осиротевшие (запись
        // стёрта — у не-осиротевших, как у техники, живой кандидат уже стоит выше с
        // тем же номером и позицией), и только пока номер НЕ живёт снова — иначе пик
        // по трупу засчитался бы новому жильцу номера (у оригинала оба узла
        // кликабельны по отдельности; расхождение записано в backlog).
        scratch.extend(
            self.corpses
                .iter()
                .filter(|corpse| corpse.display().orphaned)
                .filter(|corpse| self.try_body(corpse.was_number()).is_none())
                .filter(|corpse| Some(corpse.was_number()) != camera_body)
                // п.32 (туман войны): труп врага, которого отряд ни разу не видел ЖИВЫМ, из
                // кадра скрыт вместе с телом — и пиком не находится. Виденный и убитый остаётся
                // кликабельным: память «уже видели» не чистится ни смертью, ни потерей LoS.
                .filter(|corpse| !self.fog_hides_body(corpse.was_number()))
                .map(|corpse| BodyCandidate {
                    id: corpse.was_number() as u32,
                    base: corpse.display().position,
                }),
        );
        self.pick_body_scratch = scratch;
        // kind-4 кандидаты — каждое размещение с `use` и `box_size` ловит луч
        // своим AABB ([`crate::logic::pick::ObjectCandidate`]; у оригинала — трасса по мешу,
        // AABB — та же аппроксимация, что у пули с KDR-145). Идентификатор — индекс записи
        // в `level_objects`; [`Self::cursor_target`] и [`Self::use_object_at_cursor`]
        // разворачивают его назад в имя.
        let mut objects = std::mem::take(&mut self.pick_object_scratch);
        objects.clear();
        objects.extend(
            self.level_objects
                .iter()
                .enumerate()
                .filter(|(index, object)| u32::try_from(*index).is_ok() && object.is_usable())
                .filter_map(|(index, object)| {
                    object
                        .box_aabb()
                        .map(|(low, high)| crate::logic::pick::ObjectCandidate {
                            id: index as u32,
                            low,
                            high,
                        })
                }),
        );
        self.pick_object_scratch = objects;
        self.cursor_pick = Some(pick::pick_ray_world(
            origin,
            direction,
            grid,
            Some(&self.world_trace),
            &self.pick_body_scratch,
            &self.pick_object_scratch,
            max_distance,
        ));
    }

    /// [`Self::cursor_pick`] turned into the [`CursorTarget`]
    /// [`crate::logic::cursor_manager::choose_cursor_manager`]'s chain branches on. Team -> [`TargetSide`] resolution itself now
    /// lives in [`squad::side_of`], not here -- `crate::logic::cursor_manager`'s own module doc
    /// promises "a future session has to change ONE call site" to teach this port a real side
    /// table; that promise is now true by WHERE the code lives (beside
    /// [`crate::logic::squad::can_select`], the other half of the same team-string question), not
    /// just by a docstring saying so.
    #[must_use]
    pub(in crate::level::scene) fn cursor_target(&self) -> CursorTarget {
        match self.cursor_pick {
            Some(Pick::Body { id, .. }) => {
                let index = id as usize;
                let is_selected = self.selected == Some(index);
                // `try_body` == None — это ТРУП (запись сущности стёрта
                // смертью, `sub_51F590`, а луч по-прежнему в него попадает —
                // [`Self::update_cursor_pick`]). Ответ цепи для такой цели —
                // `TargetSide::Other`, то есть `side_manager(Other)` = `Use`: у
                // оригинала наведение на чужую (не свою, не враждебную) сущность даёт
                // ровно `UseCursorMgr` (`0x573570`: `4*(side==4)+1`), и труп — та же
                // развилка. Никакой отдельной «трупной» ветки курсору не нужно.
                // (живой прогон 09.09 вечер-4: «даже по самой машине кликнуть — её не
                // получается выделить, просто высаживается»): сторона цели — из СЛОВА записи
                // (`sub_516670` = `byte [entity+8]`), не из строки расстановки. Носитель при
                // посадке принимает сторону пассажира СЛОВОМ (`sub_515A30`/`sub_518F80`), строка
                // остаётся «none»/«enemy» — и seated-ветка селектора (`cmp eax,4` → Select) не
                // видела свою машину: любой клик по ней уходил в Landing. Тот же второй хозяин
                // стороны, что уже чинился в [`Self::try_select`] и
                // [`Self::hidden_movement_candidate`]. Труп без записи (`entry` нет) идёт
                // прежней строкой — слова у него нет.
                let side = match self.entities.entry(index) {
                    Some(entry) => squad::side_of_word(entry.word().team()),
                    None => self
                        .try_body(index)
                        .map(|placement| squad::side_of(&placement.team))
                        .unwrap_or(TargetSide::Other),
                };
                CursorTarget::Entity(EntityTarget {
                    is_selected,
                    side,
                    // `sub_5767A0(sub_576080(sel, e))` — ОТНОШЕНИЕ пары «выделенный
                    // ↔ под курсором», и спрос о нём стоит в `sub_573360` РАНЬШЕ сторон
                    // (`0x5734BF`). Именно поэтому у оригинала наведение на врага само даёт
                    // `AttackCursorMgr` безо всякого Ctrl, а зажатый Alt (модификаторы
                    // проверяются ещё раньше) возвращает разговорный `Use`. Предикат
                    // воспроизводит [`Self::hostile_between`]; прежняя подстановка
                    // «`side == TargetSide::Enemy`» не срабатывала ни разу —
                    // [`crate::logic::squad::side_of`] отвечает `Player`/`Other` и никогда
                    // `Enemy` (собственная оговорка того модуля).
                    hostile: self
                        .selected
                        .is_some_and(|selected| self.hostile_between(selected, index)),
                    // `N2.6`: `e->vtable[7]` — «во что можно сесть». Раньше здесь стоял
                    // литеральный `None` («у порта нет носителей»), и обе ветки посадки были
                    // недостижимы; теперь оба предиката сняты с прототипа: `sub_517300`
                    // ([`PopulationPlacement::is_robot`]) и `sub_517340`
                    // ([`PopulationPlacement::is_tech`], разбор — [`hack::is_tech`]).
                    carrier: self.try_body(index).map(|placement| {
                        cursor_manager::CarrierTarget {
                            is_robot: placement.is_robot,
                            is_shipment: placement.is_tech,
                            side,
                            // `sub_516670(v)` сырым числом — маска `test al, 0xD` у `0x573542`
                            // применяется к нему, а не к [`TargetSide`].
                            side_code: self
                                .entities
                                .entry(index)
                                .map_or(0, |entry| i32::from(entry.word().team())),
                        }
                    }),
                })
            }
            // V2: kind 2 (geometry) and kind 4 (NAMED OBJECT) are separate outcomes of the
            // original's trace, and this port's ray only ever produces the first — `logic/pick.rs`
            // says so itself: «Named objects (kind 4) … out of scope: this port has no named-object
            // placement registry a ray could hit». While that stood, `CursorTarget::Named` had no
            // producer at all, `choose_cursor_manager` never reached its `Use` arm from an object,
            // and a door could only be opened with `Alt` held. That is the live symptom the owner
            // reported on 2026-08-20: «двери не открыть, даже курсор не меняется».
            //
            // The port answers the same question from the other end, exactly as
            // [`crate::logic::doors::Doors::object_on_cell`] already does for the CLICK: from the
            // hex back to the object registered on it. Same registry (`dword_70FC4C+44`), opposite
            // direction; the divergence is already recorded for the click and now covers the cursor.
            //
            // The `(+32 & 4)` conjunct of `sub_436BC0` — the `.mllev` `use` string, i.e.
            // [`crate::logic::doors::Doors::is_usable`] — is asked here; membership in the
            // cells registry is the other half of [`Self::usable_object_on_hex`].
            //
            // §A1 аудита 2026-09-28 (правка 28.09): the `IsClosed()` conjunct is NOT asked
            // anymore. It belongs to the CURSOR CAPTION only (`sub_436BC0` → `sub_522080` →
            // `sub_567540`), while the manager test itself (`sub_5663A0`) accepts any name the
            // named-object registry (`sub_578040`) carries — the same registry the click
            // (`sub_56FE80` → vt+16 toggle) uses. An OPEN registered object therefore stays
            // `Use`: a second click shuts the door / reopens the container's shelf window.
            // A doorway stays walkable regardless: passability lives in the grid edges
            // (`Entity::Toggle` rewrote them), not in the cursor. (The old reading — "an open
            // door reads as plain ground" — died to the live probes: the cursor over an open
            // safe fell to ground and the click walked through it.)
            //
            // ⚠️ `walkable` is reported `false` rather than answered: the original decides it with
            // `sub_5239C0(name)`, which is UNRESOLVED (`recon-cursor-managers.md` §11.3). What the
            // port answers is not that predicate but «this cell carries a closed object that
            // answers to `use`», which is spec B2 of `recon-doors-open.md` — and that spec names
            // «UI-подсветка/курсор» as its consumer. Recorded in `KNOWN_DIVERGENCES.md`.
            // 2026-09-23, живой баг «лифт уезжает сам»: платформа лифта — ПРОХОДИМЫЙ
            // объект (её клетки ходимы, `LiftCells::platform`), поэтому `walkable` для
            // ЛИФТА отвечает `true` — клик без модификатора заходит на платформу
            // (`Move`), а юз остаётся за Alt+ЛКМ (или кнопкой HUD), как в оригинале
            // (`sub_5239C0` не разведён; для двери/контейнера ответ прежний — `false`:
            // закрытый объект не пускает, его клик и есть юз). До этой правки ЛЮБОЙ
            // клик по платформе шёл веткой `Use`: приказ «зайти в лифт» доезжал
            // подходом юза и переключал лифт сам, без ведома игрока.
            Some(Pick::Hex { hex, .. }) => match self.usable_object_on_hex(hex) {
                Some(name) => CursorTarget::Named {
                    walkable: self.lifts.contains_key(&name.to_ascii_lowercase()),
                },
                None => CursorTarget::Hex,
            },
            // Kind 4 по-настоящему — луч попал в AABB `use`-размещения
            // ([`Self::update_cursor_pick`]). Гейт тот же, что у гексовой руки ниже
            // ([`Self::usable_named_object`]): `use` + членство в реестре; §A1 аудита
            // 2026-09-28 — конъюнкт `is_closed` снят и здесь (у оригинала он гейтит только
            // подпись, не сам курсор/клик). Провал гейта — гекс размещения как plain ground.
            // Лифт и тут `walkable: true` — той же правкой «платформа
            // проходима», что и гексовая рука выше.
            Some(Pick::Named { id, .. }) => {
                match self
                    .object_name_by_index(id as usize)
                    .and_then(|name| self.usable_named_object(&name))
                {
                    Some(name) => CursorTarget::Named {
                        walkable: self.lifts.contains_key(&name.to_ascii_lowercase()),
                    },
                    None => CursorTarget::Hex,
                }
            }
            Some(Pick::Miss { .. }) | None => CursorTarget::Nothing,
        }
    }

    /// Имя размещения по индексу кандидата пика ([`Self::pick_object_scratch`]
    /// несёт индексы записей [`Self::level_objects`]).
    #[must_use]
    pub(in crate::level::scene) fn object_name_by_index(&self, index: usize) -> Option<String> {
        self.level_objects
            .get(index)
            .map(|object| object.name.clone())
    }

    /// Гейт курсора и клика над объектом, найденным ЛУЧОМ (kind 4) — имя
    /// размещения должно нести `use` (конъюнкт `+32 & 4` конъюнкта `sub_436BC0`), а у
    /// зарегистрированного имени — состоять в реестре клеток (`Doors::is_usable`).
    ///
    /// §A1 аудита 2026-09-28: конъюнкт `IsClosed` здесь БОЛЬШЕ НЕ СПРАШИВАЕТСЯ — у
    /// оригинала он гейтит только подпись курсора (`sub_436BC0` → `sub_522080` →
    /// `sub_567540`), сам же тест `UseCursorMgr` принимает имя из реестра
    /// (`sub_578040`/`sub_5663A0`), открыто или закрыто. Прежний гейт прятал ОТКРЫТЫЙ
    /// объект и от курсора, и от клика лучом: повторное вскрытие контейнера (окно остатка)
    /// и закрытие двери кликом были недостижимы.
    #[must_use]
    pub(in crate::level::scene) fn usable_named_object(&self, name: &str) -> Option<String> {
        let use_label = self
            .level_objects
            .by_name(name)
            .find_map(|object| object.use_label.as_deref())
            .map(str::to_owned)?;
        let registered = !self.doors.cells().cells(name).is_empty();
        if registered && !self.doors.is_usable(name, Some(&use_label)) {
            return None;
        }
        Some(name.to_owned())
    }

    /// The name of the registered, `use`-carrying object whose cells contain `hex`, if any —
    /// the port's stand-in for the original's kind-4 pick. See [`Self::cursor_target`] for the
    /// reasoning and for the `sub_436BC0` conjunct this crosses. §A1 аудита 2026-09-28:
    /// открытость объекта больше НЕ исключает его из руки — см. комментарий в теле.
    ///
    /// Deliberately shares [`crate::logic::doors::Doors::object_on_cell`] with
    /// [`Self::use_object_at_cursor`] rather than keeping a second copy of the lookup: the cursor
    /// and the click must never disagree about what is under the pointer, which is the very defect
    /// `recon-cursor-managers.md` §6 п.8 records for the manager chain itself.
    pub(in crate::level::scene) fn usable_object_on_hex(&self, hex: usize) -> Option<String> {
        let grid = self.sealed_grid.as_ref()?;
        let (x, y) = grid.coords(hex)?;
        // 2026-09-23, живой баг «Alt+клик по краю площадки не юзает лифт»: клетка
        // ПЛАТФОРМЫ лифта отвечает его именем — как и гекс размещения. AABB юза у
        // порта статичен (остаётся на нижней высоте), луч над краем площадки попадает
        // в пол верхнего этажа раньше AABB — Named-пик молчит, и Alt+клик по периметру
        // платформы отказывал «carries no usable object». У оригинала пик идёт по МЕШУ
        // платформы и едет вместе с ней; гексовая рука по клеткам платформы — тот же
        // ответ «под курсором лифт», каким оригинал отвечает своим пиком.
        for name in self.lift_cells.names() {
            if self
                .lift_cells
                .group(name)
                .is_some_and(|group| group.platform.contains(&(x, y)))
                && self.lifts.contains_key(name)
            {
                return Some(name.to_owned());
            }
        }
        // Тот же источник, что у клика ([`Self::use_object_at_cursor`]): реестр
        // проходимости первым, а когда гекс ВООБЩЕ не зарегистрирован — размещение по гексу
        // ([`LevelObjects::usable_on_hex`]). Без добора курсор над незарегистрированным
        // контейнером (`BMachine` в china_town.grid отсутствует) читал plain ground, менеджер
        // выбирался `Move`, и ЛКМ по банкомату шёл ходьбой — до «использования» в окне было
        // не добраться, хотя сам клик KDR-76 добор уже имел.
        //
        // §A1 аудита 2026-09-28 (правка 28.09): ОТКРЫТЫЙ зарегистрированный объект больше
        // НЕ выпадает в «пол» — курсор над ним остаётся Use. У оригинала тест `UseCursorMgr`
        // (`sub_5663A0`) принимает любое имя, найденное в реестре именованных объектов
        // (`sub_578040`) — тем же реестром пользуется и клик (`sub_56FE80` → vt+16 = toggle),
        // — а `sub_436BC0` (`use && IsClosed`) гейтит только ПОДПИСЬ курсора
        // (`sub_522080` → `sub_567540`). Поэтому повторный клик по открытой двери её закрывает,
        // по вскрытому контейнеру — открывает окно остатка полки (тракт `container reopened`).
        // Проходимость открытого проёма это НЕ трогает: она живёт в рёбрах сетки
        // (`Entity::Toggle` уже переписал их), а путь строится по рёбрам, не по курсору.
        // (Прежнее чтение — «открытая дверь = plain ground» — опровергнуто живыми зондами:
        // курсор над открытым сейфом умирал, клик шёл ходьбой сквозь него.)
        if let Some(name) = self.doors.object_on_cell(x, y) {
            let use_label = self
                .level_objects
                .by_name(name)
                .find_map(|object| object.use_label.as_deref())
                .map(str::to_owned);
            return self
                .doors
                .is_usable(name, use_label.as_deref())
                .then(|| name.to_owned());
        }
        self.level_objects.usable_on_hex(x as i32, y as i32)
    }
}
