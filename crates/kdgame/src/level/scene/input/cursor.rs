//! Вход: холст интерфейса, собственный курсор, выбор цели под курсором.

use crate::level::scene::*;

impl GameScene {
    /// Обновляет [`Self::cursor_pick`] через [`Self::update_cursor_pick`], но ТОЛЬКО когда [`Self::cursor_pick_dirty`] говорит, что вход сменился с прошлого обновления (все места установки и почему обновления лишь из `UiEvent::CursorPosition` не хватало — в доке этого поля: пик молча устаревал, когда камера двигалась под неподвижным курсором).
    /// Зовётся раз за [`Self::render`] (до построения [`GridOverlayKey`], чтобы оверлей того же кадра отражал свежий пик) и ещё раз в начале [`Self::handle_tactical_click`]: клик может прийти в одной пачке с событием, что запачкало флаг, раньше `render`; идемпотентно, лишний вызов — одна ветка, не второй трейс.
    pub(in crate::level::scene) fn refresh_cursor_pick_if_dirty(&mut self) {
        if !self.cursor_pick_dirty {
            return;
        }
        if self.tactical_cursor && !self.captured {
            self.update_cursor_pick();
        }
        self.cursor_pick_dirty = false;
    }

    /// Позиция собственного курсора порта, посеянная центром кадра при первом обращении. Посев — [ДИЗ], а не подстановка: `sub_46AE20` ставит границы (`0x46AE56`) и тут же зовёт `sub_4AD640(width >> 1, height >> 1)` (`0x46AE61..0x46AE79`) — курсор оригинала стартует в середине экрана.
    /// ⛔ ПОСЕВ, а не `unwrap_or`: прежний код подставлял центр кадра КАЖДЫЙ раз при неизвестной позиции и активно ГАСИЛ краевой скролл (`sub_402CF0` получал середину экрана, сколько ни веди мышь); значение сеется один раз и живёт дальше, вплоть до упора в границу. `None` только пока кадра нет (`frame_size == (0, 0)`, до первого [`Self::render`]): зажимать не во что.
    /// HiDPI: логический холст интерфейса — «[`Self::frame_size`] ÷ `ui_scale`», чистая функция для юнит-теста: `(2560, 1600)` при масштабе `2` — `(1280, 800)`. Деление целочисленное, минимум `1`: нулевую ось не умеют ни раскладка, ни зажим курсора; «полпикселя» на нечётной физике округляется вниз — пиксель периметра меньше цены дробного холста.
    #[must_use]
    pub(in crate::level::scene) fn ui_canvas(physical: (u32, u32), ui_scale: u32) -> (u32, u32) {
        let k = ui_scale.max(1);
        (physical.0 / k, physical.1 / k)
    }

    /// Логический холст ЭТОГО кадра — [`Self::ui_canvas`], поле [`Self::ui_scale`].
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

    /// HiDPI: записать новый масштаб интерфейса. Зовётся из [`Self::render`] (кадр — источник истины) и из [`UiEvent::ScaleFactorChanged`] (событие может прийти раньше кадра, а раскладка по событию уже идёт). Смена масштаба двигает ФИЗИЧЕСКОЕ место логического курсора (`логика × k`), поэтому пикинг метится грязным.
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

    /// Один шаг собственного курсора ≙ ветки `0x4AD1A1`/`0x4AD267` опроса устройства: позиция += уже домноженная на чувствительность дельта, затем зажим в `[-1, W] × [-1, H]`. `scaled` — то же произведение (`xmm1`, [ДИЗ] `0x4AD1B7`), которое вызывающий кладёт в [`Self::cursor_delta`] для камеры: у оригинала один регистр на оба потребителя.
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
        self.cursor_screen = Some(position);
        self.cursor_pick_dirty = true;
        self.notify_options_of_cursor(position);
    }

    /// Наведение курсора на открытый диалог настроек уровня. ⛔ Держит ЗАЖАТОЕ состояние левой кнопки, а не литеральный `false`: `Hotspot::on_mouse` пересобирает состояние из `(inside, down)`, и движение, объявившее кнопку отпущенной, роняет нажатую в `Hover`, после чего отпускание не срабатывает ничем.
    /// Настоящая мышь дёргается на пиксель между нажатием и отпусканием — так все кнопки диалога стали ненажимаемыми. Молчит, пока поверх висит модальный вопрос: у оригинала он крутит свой цикл (`sub_47A9C0`), и до диалога мышь не доходит.
    pub(in crate::level::scene) fn notify_options_of_cursor(&mut self, position: (f32, f32)) {
        if self.question.is_some() {
            return;
        }
        let down = self.held_mouse_buttons.0;
        let (x, y) = (position.0 as i32, position.1 as i32);
        if let Some(view) = self.options.as_mut() {
            // ⛔ Замок реестра отпускается ВНУТРИ блока, до того как на сцене выполнится что-то ещё, — правило нереентрантности, как у соседних обработчиков мыши.
            let config = crate::core::config::registry()
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            view.on_mouse_move(x, y, down, &config);
        }
    }

    /// Пересчитывает [`Self::cursor_pick`] из [`Self::cursor_screen`], [`Self::camera`], [`Self::frame_size`] и [`Self::bodies`] — ПРОИЗВОДНАЯ от них, а не «обработчик события» (звать через [`Self::refresh_cursor_pick_if_dirty`], вне тестов не напрямую; почему — [`Self::cursor_pick_dirty`]).
    /// No-op (пик → `None`), пока не к чему трассировать: нет [`Self::grid`], позиции курсора или кадра `(0, 0)` ([`Self::frame_size`]).
    /// `max_distance` = [`Self::camera`]`.`[`Camera::far_plane`]: [`pick::MISS_DISTANCE`] (`50.0`, дизассемблированный факт про тактическую камеру ОРИГИНАЛА, `~10..15` над землёй) как предел поиска трассы не годится — дефолтная камера порта (`Camera::from_bounds`) кадрирует уровень с `2.2 * bounds_radius`
    /// (на `h_house` одной 77-рядной сетки, `76 * HEX_STEP_Y ~= 66` мировых единиц, радиус заведомо больше `35`) — камера дальше `50` от ближайшего гекса, КАЖДЫЙ пик давал [`Pick::Miss`] в стартовой позе, а пикинг работал только после облёта `WASD`. [`Camera::far_plane`] — граница дальности рендера порта, трасса достаёт не меньше, чем рисуется.
    /// ФОЛБЭК-точка промаха остаётся `50.0` (роль литерала не менялась, [`pick::MISS_DISTANCE`]).
    ///
    /// # `R6`: тела берутся УЗКОЙ дверью, и одно выбрасывается предикатом маски
    ///
    /// Курсор оригинала — `sub_55D980` → `sub_4993C0(…, 103)`, конструктор трассировщика СРАЗУ трассирует `sub_5208F0`, третья маска обхода `0x10000` ⇒ здесь [`Self::bodies_on_map`], а не [`Self::bodies`]: сидящий в машине под курсор не попадает, наводиться на него сквозь корпус нельзя (адреса — в доке двери).
    /// Предикат ④ ≙ `sub_546BC0`: тело, из глаз которого смотрит камера, из кандидатов выпадает. Функция берёт у наглядного двойника номер объекта сцены, достаёт объект из массива мира и хвостом уходит в `sub_445B70` (`[ДИЗ 0x546BD8: jmp 0x445b70]`):
    /// ```text
    /// 0x445b7c  call dword ptr [edx + 0x1c]   ; слот 7 мира
    /// 0x445b7f  mov  eax, [eax + 0x4c]
    /// 0x445b82  cmp  dword ptr [eax - 4], 2   ; режим камеры РОВНО 2 -- вид из глаз бойца
    /// 0x445b86  jne  0x445b94                 ; ...иначе 0
    /// 0x445b88  cmp  dword ptr [0x70e844], esi ; ...и это ИМЕННО ЭТОТ объект
    /// 0x445b8e  jne  0x445b94
    /// 0x445b90  mov  al, 1
    /// ```
    /// `dword_70E844` пишет `sub_4B7C10` (меш, к кости которого привязана камера) и обнуляют `sub_4B7DD0`/`sub_4B84B0` ⇒ это номер тела, из глаз которого смотрят. У порта оба условия — одно поле [`Camera::attached_body`], то же чтение стоит у [`crate::level::gpu::GpuLevel::set_hidden_character`]: оригинал такое тело не рисует и теперь не трассирует.
    /// ⛔ Спрашивается МАСКА, а не «у камеры кто-то есть»: бит `0x20` взведён у курсора (`103`) и снят у пули (`128`), поэтому [`Self::fire_one_bullet`] предикат НЕ применяет — пуля бьёт и по телу, из глаз которого смотрят; условие литералом пришлось бы копировать во второе место с обратным знаком, а спрошенное у [`shot::TracerMask`] — нет.
    /// ⚠️ Предикат ③ (бит `0x02`, «фигура показана в мире») здесь НЕ применяется — долг: у порта нет читаемого им поля ([`shot::TracerMask::only_visible_bodies`]).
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
        // HiDPI: курсор живёт в ЛОГИЧЕСКИХ пикселях ([`Self::cursor_screen`]), луч анпроецируется против ФИЗИЧЕСКОГО кадра ([`Self::frame_size`], [`Camera::cursor_ray`] нормализует точку в NDC): логическая точка умножается обратно. Отношение «точка ÷ размер» от множителя не зависит — пик одинаков при любом DPI.
        let k = self.ui_scale as f32;
        let direction =
            self.camera
                .cursor_ray(screen_x * k, screen_y * k, width as f32, height as f32);
        let max_distance = self.camera.far_plane();
        // Торговец ЛОВИТСЯ лучом наравне со всеми. Раньше исключался как «не рисуется вовсе»; фигура есть, и замер владельца показал обратную сторону исключения: курсор над Сам-Ли не менялся, будто игра его не видит. Тот же разворот у [`Self::occupancy_by_hex`]: маршрут и наведение обязаны отвечать про одно тело одинаково.
        // `R4a1`: буфер вынимается из сцены на время заполнения — обход тел держит `&self`, писать в поле сцены нельзя; `mem::take` оставляет тот же буфер, выделения памяти на кадр по-прежнему нет (ради чего поле и заведено).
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
                // Незамеченный враг не попадает и под КУРСОР: его нет в кадре, невидимый цилиндр наведения был бы путаницей (то же правило, каким торговец когда-то исключался из пика).
                .filter(|&(number, _)| !self.fog_hides_body(number))
                .map(|(number, placement)| BodyCandidate {
                    id: number as u32,
                    base: placement.position,
                }),
        );
        // Труп — такая же цель луча, как живое тело. У оригинала смерть стирает ЗАПИСЬ сущности (`sub_51F590`), но узел показа остаётся в мире, и трасса курсора (`sub_5208F0`, маска 0x10000) продолжает в него попадать — иначе use-клик по трупу (`sub_572110`, полка земли) был бы недостижим.
        // Порт достраивает кандидатов из дома трупов: ТОЛЬКО осиротевшие (запись стёрта; у не-осиротевших, как у техники, живой кандидат уже стоит выше с тем же номером и позицией), и только пока номер НЕ живёт снова — иначе пик по трупу засчитался бы новому жильцу номера (у оригинала оба узла кликабельны по отдельности; расхождение записано в backlog).
        scratch.extend(
            self.corpses
                .iter()
                .filter(|corpse| corpse.display().orphaned)
                .filter(|corpse| self.try_body(corpse.was_number()).is_none())
                .filter(|corpse| Some(corpse.was_number()) != camera_body)
                // Труп врага, которого отряд ни разу не видел ЖИВЫМ, скрыт из кадра вместе с телом и пиком не находится. Виденный и убитый остаётся кликабельным: память «уже видели» не чистится ни смертью, ни потерей LoS.
                .filter(|corpse| !self.fog_hides_body(corpse.was_number()))
                .map(|corpse| BodyCandidate {
                    id: corpse.was_number() as u32,
                    base: corpse.display().position,
                }),
        );
        self.pick_body_scratch = scratch;
        // kind-4 кандидаты: каждое размещение с `use` и `box_size` ловит луч своим AABB ([`crate::logic::pick::ObjectCandidate`]); у оригинала трасса по мешу, AABB — та же аппроксимация, что у пули. Идентификатор — индекс записи в `level_objects`; [`Self::cursor_target`] и [`Self::use_object_at_cursor`] разворачивают его в имя.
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

    /// [`Self::cursor_pick`], превращённый в [`CursorTarget`], по которому ветвится цепочка [`crate::logic::cursor_manager::choose_cursor_manager`]. Разрешение team → [`TargetSide`] живёт в [`squad::side_of`], не здесь: чтобы научить порт настоящей таблице сторон, меняется ОДНО место, рядом с [`crate::logic::squad::can_select`] — второй половиной того же вопроса про строку команды.
    #[must_use]
    pub(in crate::level::scene) fn cursor_target(&self) -> CursorTarget {
        match self.cursor_pick {
            Some(Pick::Body { id, .. }) => {
                let index = id as usize;
                let is_selected = self.selected == Some(index);
                // `try_body` == None — ТРУП (запись стёрта смертью, `sub_51F590`, а луч по-прежнему в него попадает, [`Self::update_cursor_pick`]). Ответ цепи — `TargetSide::Other`, то есть `side_manager(Other)` = `Use`: наведение на чужую (не свою, не враждебную) сущность даёт ровно `UseCursorMgr` (`0x573570`: `4*(side==4)+1`), труп — та же развилка, отдельной «трупной» ветки не нужно.
                // Сторона цели — из СЛОВА записи (`sub_516670` = `byte [entity+8]`), не из строки расстановки: носитель при посадке принимает сторону пассажира СЛОВОМ (`sub_515A30`/`sub_518F80`), строка остаётся «none»/«enemy», и seated-ветка селектора (`cmp eax,4` → Select) не видела свою машину — любой клик уходил в Landing («даже по самой машине кликнуть — её не получается выделить, просто высаживается»).
                // Тот же второй хозяин стороны, что чинился в [`Self::try_select`] и [`Self::hidden_movement_candidate`]. Труп без записи идёт прежней строкой — слова у него нет.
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
                    // `sub_5767A0(sub_576080(sel, e))` — ОТНОШЕНИЕ пары «выделенный ↔ под курсором», спрос стоит в `sub_573360` РАНЬШЕ сторон (`0x5734BF`): поэтому наведение на врага само даёт `AttackCursorMgr` без Ctrl, а зажатый Alt (модификаторы проверяются ещё раньше) возвращает разговорный `Use`.
                    // Предикат — [`Self::hostile_between`]; подстановка «`side == TargetSide::Enemy`» не срабатывала ни разу: [`crate::logic::squad::side_of`] отвечает `Player`/`Other` и никогда `Enemy`.
                    hostile: self
                        .selected
                        .is_some_and(|selected| self.hostile_between(selected, index)),
                    // `e->vtable[7]` — «во что можно сесть». Раньше литеральный `None` («у порта нет носителей») делал обе ветки посадки недостижимыми; теперь оба предиката сняты с прототипа: `sub_517300` ([`PopulationPlacement::is_robot`]) и `sub_517340` ([`PopulationPlacement::is_tech`], [`hack::is_tech`]).
                    carrier: self.try_body(index).map(|placement| {
                        cursor_manager::CarrierTarget {
                            is_robot: placement.is_robot,
                            is_shipment: placement.is_tech,
                            side,
                            // `sub_516670(v)` сырым числом: маска `test al, 0xD` у `0x573542` применяется к нему, а не к [`TargetSide`].
                            side_code: self
                                .entities
                                .entry(index)
                                .map_or(0, |entry| i32::from(entry.word().team())),
                        }
                    }),
                })
            }
            // kind 2 (геометрия) и kind 4 (ИМЕНОВАННЫЙ ОБЪЕКТ) — отдельные исходы трассы оригинала, а луч порта даёт только первый (`logic/pick.rs`: «Named objects (kind 4) … out of scope»). Пока так, у `CursorTarget::Named` не было производителя, `choose_cursor_manager` не доходил до ветки `Use` от объекта, а дверь открывалась только с `Alt` («двери не открыть, даже курсор не меняется»).
            // Порт отвечает на тот же вопрос с другого конца, как [`crate::logic::doors::Doors::object_on_cell`] для КЛИКА: от гекса к объекту, зарегистрированному на нём (тот же реестр `dword_70FC4C+44`, обратное направление; расхождение записано для клика и теперь покрывает курсор).
            // Конъюнкт `(+32 & 4)` `sub_436BC0` — строка `use` из `.mllev`, [`crate::logic::doors::Doors::is_usable`] — спрашивается здесь; членство в реестре клеток — вторая половина [`Self::usable_object_on_hex`].
            // Конъюнкт `IsClosed()` НЕ спрашивается: он принадлежит только ПОДПИСИ курсора (`sub_436BC0` → `sub_522080` → `sub_567540`), а сам тест менеджера (`sub_5663A0`) принимает любое имя реестра именованных объектов (`sub_578040`) — того же, что у клика (`sub_56FE80` → vt+16 toggle).
            // ОТКРЫТЫЙ зарегистрированный объект остаётся `Use`: второй клик закроет дверь/откроет окно полки контейнера; проходимость проёма держат рёбра сетки (`Entity::Toggle` их переписал), не курсор. (Старое чтение «открытая дверь — просто земля» умерло на живых пробах: над открытым сейфом курсор падал в землю, и клик проходил сквозь него.)
            // ⚠️ `walkable` отдаётся `false`, а не отвечается: оригинал решает через `sub_5239C0(name)` — UNRESOLVED (`recon-cursor-managers.md` §11.3); порт отвечает не этим предикатом, а «клетка несёт закрытый объект, отвечающий на `use`» — спека B2 `recon-doors-open.md` (её потребитель — «UI-подсветка/курсор»). ОТСТУПЛЕНИЕ.
            // Платформа ЛИФТА — ПРОХОДИМЫЙ объект (клетки ходимы, `LiftCells::platform`), `walkable` для лифта `true`: клик без модификатора заходит на платформу (`Move`), юз — Alt+ЛКМ или кнопка HUD, как у оригинала (`sub_5239C0` не разведён); для двери/контейнера `false`: закрытый объект не пускает, его клик и есть юз.
            // Раньше ЛЮБОЙ клик по платформе шёл веткой `Use`: приказ «зайти в лифт» доезжал подходом юза и сам переключал лифт без ведома игрока («лифт уезжает сам»).
            Some(Pick::Hex { hex, .. }) => match self.usable_object_on_hex(hex) {
                Some(name) => CursorTarget::Named {
                    walkable: self.lifts.contains_key(&name.to_ascii_lowercase()),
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
                        walkable: self.lifts.contains_key(&name.to_ascii_lowercase()),
                    },
                    None => CursorTarget::Hex,
                }
            }
            Some(Pick::Miss { .. }) | None => CursorTarget::Nothing,
        }
    }

    /// Имя размещения по индексу кандидата пика ([`Self::pick_object_scratch`] несёт индексы записей [`Self::level_objects`]).
    #[must_use]
    pub(in crate::level::scene) fn object_name_by_index(&self, index: usize) -> Option<String> {
        self.level_objects
            .get(index)
            .map(|object| object.name.clone())
    }

    /// Гейт курсора и клика над объектом, найденным ЛУЧОМ (kind 4): имя размещения несёт `use` (конъюнкт `+32 & 4` `sub_436BC0`), а у зарегистрированного имени состоит в реестре клеток (`Doors::is_usable`).
    /// Конъюнкт `IsClosed` НЕ спрашивается: у оригинала он гейтит только подпись курсора (`sub_436BC0` → `sub_522080` → `sub_567540`), сам `UseCursorMgr` принимает имя из реестра (`sub_578040`/`sub_5663A0`), открыто или закрыто. Прежний гейт прятал ОТКРЫТЫЙ объект и от курсора, и от клика лучом: повторное вскрытие контейнера (окно остатка) и закрытие двери кликом были недостижимы.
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

    /// Имя зарегистрированного `use`-объекта, чьи клетки содержат `hex`, — замена порта kind-4 пика оригинала ([`Self::cursor_target`]: обоснование и конъюнкт `sub_436BC0`). Открытость объекта из руки больше НЕ исключает (комментарий в теле).
    /// Делит [`crate::logic::doors::Doors::object_on_cell`] с [`Self::use_object_at_cursor`], а не держит вторую копию поиска: курсор и клик не должны расходиться в том, что под указателем — дефект цепочки менеджеров из `recon-cursor-managers.md` §6 п.8.
    pub(in crate::level::scene) fn usable_object_on_hex(&self, hex: usize) -> Option<String> {
        let grid = self.sealed_grid.as_ref()?;
        let (x, y) = grid.coords(hex)?;
        // Клетка ПЛАТФОРМЫ лифта отвечает его именем, как гекс размещения («Alt+клик по краю площадки не юзает лифт»): AABB юза у порта статичен (на нижней высоте), луч над краем площадки попадает в пол верхнего этажа раньше AABB, Named-пик молчит и Alt+клик по периметру отказывал «carries no usable object».
        // У оригинала пик идёт по МЕШУ платформы и едет вместе с ней; гексовая рука по клеткам платформы — тот же ответ «под курсором лифт».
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
        // Тот же источник, что у клика ([`Self::use_object_at_cursor`]): реестр проходимости первым, а когда гекс ВООБЩЕ не зарегистрирован — размещение по гексу ([`LevelObjects::usable_on_hex`]). Без добора курсор над незарегистрированным контейнером (`BMachine` в china_town.grid нет) читал plain ground, менеджер выбирался `Move`,
        // и ЛКМ по банкомату шла ходьбой — до «использования» в окне не добраться, хотя клик добор уже имел.
        // ОТКРЫТЫЙ зарегистрированный объект не выпадает в «пол»: курсор над ним остаётся Use. У оригинала `UseCursorMgr` (`sub_5663A0`) принимает любое имя реестра именованных объектов (`sub_578040`), тем же реестром пользуется клик (`sub_56FE80` → vt+16 = toggle), а `sub_436BC0` (`use && IsClosed`) гейтит только ПОДПИСЬ курсора (`sub_522080` → `sub_567540`).
        // Поэтому повторный клик по открытой двери её закрывает, по вскрытому контейнеру — открывает окно остатка полки (тракт `container reopened`). Проходимость открытого проёма это не трогает: она в рёбрах сетки (`Entity::Toggle` их переписал), путь строится по рёбрам. («Открытая дверь = plain ground» умерло на живых зондах: курсор над открытым сейфом умирал, клик шёл ходьбой сквозь него.)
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
