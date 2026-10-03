//! Отладочные доступы: тактика, видимость, ходы, оверлей сетки.

use crate::level::scene::*;

impl GameScene {
    /// Selects [`Self::body`]`(index)` the same way a tactical click would --
    /// a thin wrapper over [`Self::try_select`] (the SAME gate [`Self::handle_tactical_click`]
    /// itself calls, not a re-implementation of it) -- for a test/capture that wants the real
    /// selection path without driving mouse events through [`Self::on_event`]. Returns whether the
    /// selection actually happened (`false` when `index` is out of range, or the gate refuses it).
    pub fn debug_select(&mut self, index: usize) -> bool {
        self.try_select(index)
    }

    /// Положить гранату в АКТИВНУЮ РУКУ тела — тестовый шов `sandbox arm`
    /// харнесса (в игре то же делает перенос из рюкзака в слот Hands). Слот — первый
    /// из группы Hands ([`crate::logic::death::Group::Hands`]), как в приёмочном тесте
    /// броска. `false` — тела нет или слот занят.
    pub fn debug_arm_grenade(&mut self, index: usize, grenade: &str) -> bool {
        let Some(body) = self.try_body_mut(index) else {
            return false;
        };
        let hands = crate::logic::death::Group::Hands
            .range(body.inventory.slot_count())
            .start;
        body.inventory
            .place(
                hands,
                crate::logic::carried::Carried::Grenade(grenade.to_owned()),
            )
            .is_some()
    }

    /// Положить АПТЕЧКУ в АКТИВНУЮ РУКУ тела — зеркало
    /// [`Self::debug_arm_grenade`]. Курсорная развилка `10 Treatment : 7 Attack` читает
    /// `sub_516A10(info, 32)` — предмет класса 32 В РУКЕ ([`carried::holds_treatment_item`]),
    /// поэтому без этой шва Treatment-курсор тестом не достигается. Слот рук ПЕРЕЗАПИСЫВАЕТСЯ
    /// (то же делает перенос из рюкзака). `false` — тела нет.
    pub fn debug_arm_medikit(
        &mut self,
        index: usize,
        equipment: &str,
        charge: Option<i32>,
    ) -> bool {
        let Some(body) = self.try_body_mut(index) else {
            return false;
        };
        let hands = crate::logic::death::Group::Hands
            .range(body.inventory.slot_count())
            .start;
        // `place` ВОЗВРАЩАЕТ вытесненное, поэтому успех здесь — «в слоте теперь аптечка»,
        // а не «шов что-то вернул»: пустой слот отвечал бы None и на успехе.
        body.inventory.place(
            hands,
            crate::logic::carried::Carried::Medikit {
                equipment: equipment.to_owned(),
                charge,
            },
        );
        body.inventory.slot(hands).is_some()
    }

    /// Положить АПТЕЧКУ в первый пустой слот инвентаря тела — «пациент
    /// с аптечкой» для второй строки подсказки курсора; читает её тот же
    /// [`carried::medikit_slot`] (обход [`crate::logic::death::Group::Everything`]), что и
    /// [`Self::use_medikit`]. `false` — тела нет, инвентарь полон.
    pub fn debug_give_medikit(&mut self, index: usize, equipment: &str) -> bool {
        let Some(body) = self.try_body_mut(index) else {
            return false;
        };
        // `insert` ищет первый ПУСТОЙ слот группы (и дорастает рюкзак) — успех проверять
        // ответом `Result`, а не `place`: тот в пустой слот вернёт None.
        body.inventory
            .insert(
                crate::logic::death::Group::Everything,
                crate::logic::carried::Carried::Medikit {
                    equipment: equipment.to_owned(),
                    charge: None,
                },
            )
            .is_ok()
    }

    /// Поставить камеру над гексом (мгновенно) — шов `sandbox camera_to`
    /// харнесса; тот же `camera_move_to`, каким иконка отряда приносит камеру к телу.
    /// `false` — гекса нет в сетке.
    pub fn debug_camera_to(&mut self, hex: usize) -> bool {
        let Some(center) = self
            .debug_grid()
            .and_then(|grid| grid.hexes.get(hex))
            .map(|cell| cell.center)
        else {
            return false;
        };
        self.center_camera_on_over(center, 0.0);
        true
    }

    /// [`Self::debug_select`], but naming a HEX instead of an already-known НОМЕР СУЩНОСТИ —
    /// selects the body with the LOWEST number standing on `hex`, per this module's own "which
    /// body owns a hex" convention ([`Self::squad_anchor_hex`]'s doc). `false` when nothing stands
    /// on `hex`, or the gate refuses the body that does.
    ///
    /// ⚠️ **`R4a1b`: «первое» — по номеру, а не по порядку расстановки**: [`Self::bodies`] обходит
    /// реестр (адреса шага — у [`Self::body_by_sys_name`], повторять их здесь нельзя: этот шов
    /// игра не зовёт, и цитата завела бы в реестре соответствий запись без вызывающего). После
    /// `disappear` + `spawnz` два порядка расходятся; записано в
    pub fn debug_select_by_hex(&mut self, hex: usize) -> bool {
        let Some(number) = self
            .bodies()
            .find(|(_, placement)| placement.hex == hex)
            .map(|(number, _)| number)
        else {
            return false;
        };
        self.debug_select(number)
    }

    /// M8 (camera block) test/capture hook: the `Space` key's own camera focus
    /// ([`Self::center_camera_on_body`] -> [`Camera::focus_on`], the original's `sub_494300`) on
    /// whatever [`Self::selected`] currently is, without driving a key event through
    /// [`Self::on_event`]. `false` when nothing is selected, or the selection has no placement.
    pub fn debug_focus_camera_on_selected(&mut self) -> bool {
        let Some(position) = self
            .selected
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.position)
        else {
            return false;
        };
        // 0 seconds: a capture renders the very next statement, so a 0.2 s flight would photograph
        // the camera where it STARTED. Named in any report that uses it, per this file's own lesson.
        self.center_camera_on_body_over(position, 0.0);
        self.settle_camera();
        true
    }

    /// M8 (camera block) test/capture hook: what the focus search actually MEASURED — the sixteen
    /// `(azimuth°, clearance)` pairs [`Self::focus_direction_for`] scored for `position`, `None`
    /// clearance meaning nothing blocked that candidate.
    ///
    /// This exists because the search is the one part of the camera whose output cannot be read off
    /// a screenshot: a frame with a wall in it proves nothing on its own, since it is equally
    /// consistent with "the search picked a blocked side" and with "every side is blocked". The
    /// numbers separate those two.
    #[must_use]
    pub fn debug_focus_clearances(&self, position: [f32; 3]) -> Vec<(f32, Option<f32>)> {
        let target = glam::Vec3::from_array(position);
        let base = camera_focus::base_azimuth_radians(self.camera.position(), target);
        (0..camera_focus::CANDIDATE_COUNT)
            .map(|k| {
                let candidate = camera_focus::candidate_direction(base, k);
                let clearance = self.focus_clearance(target, candidate);
                (candidate.y.atan2(candidate.x).to_degrees(), clearance)
            })
            .collect()
    }

    /// L7-в test/capture hook: put the camera back in the pose a level ENTRY starts from
    /// ([`Camera::ENGINE_START_POSE`], which carries the disassembly), so a measurement can ask
    /// what the search decided AT ENTRY rather than from wherever the entry focus has since left
    /// the camera.
    ///
    /// Without this every clearance table taken after `load` is a different question: the sixteen
    /// candidates are laid out from `atan2(target − eye)`, and the eye has already moved.
    pub fn debug_place_camera_at_engine_start(&mut self) {
        self.camera.place_at(Camera::ENGINE_START_POSE);
        self.cursor_pick_dirty = true;
    }

    /// Test/capture hook: поставить камеру в ЗАДАННУЮ позу, минуя поиск фокуса —
    /// тот же [`Camera::place_at`], что и у [`Self::debug_place_camera_at_engine_start`], но с
    /// позой от снимающего. Нужно измерениям, которым надо видеть конкретное место мира, а не
    /// то, что выбрал поиск ([`Self::debug_focus_camera_on_selected`]).
    pub fn debug_place_camera_at(&mut self, pose: crate::level::camera::CameraPose) {
        self.camera.place_at(pose);
        self.cursor_pick_dirty = true;
    }

    /// Test/capture hook for the `Home` key's own roof cycle ([`Self::toggle_roofs`],
    /// `sub_570080`) -- a capture taken from inside a building is looking through the roof
    /// otherwise, this port having deliberately not reproduced the original's automatic roof hiding
    pub fn debug_toggle_roofs(&mut self) {
        self.toggle_roofs();
    }

    /// M8 (camera block) test/capture hook: `wheel_units` notches of the mouse wheel's zoom
    /// ([`Camera::zoom_from_wheel`], the original's `sub_4C63D0`), positive zooming IN.
    pub fn debug_zoom_camera(&mut self, wheel_units: f32) {
        self.camera.zoom_from_wheel(wheel_units);
        self.cursor_pick_dirty = true;
    }

    /// M8 (A) test/capture hook: the `eyes` button ([`Self::toggle_person_camera`]), the exact
    /// path the HUD's own widget runs. Named so a report cannot claim it exercised the button when
    /// it only poked the camera.
    pub fn debug_toggle_person_camera(&mut self) {
        self.toggle_person_camera();
    }

    /// M8 (A): which body the camera is riding — the port's `*(*(cam+76) - 4) == 2`.
    #[must_use]
    pub fn debug_person_camera_body(&self) -> Option<usize> {
        self.camera.attached_body()
    }

    /// B test/capture hook: this level's own parsed `.grid` (`Self::grid`), read-only -- for a
    /// corpus test that wants the RAW file contents (hex centres, property blocks, `hexes.len()`).
    /// `None` for a level with no grid (or one that failed to parse) -- same as every other
    /// `.grid`-dependent feature in this scene.
    ///
    /// ⚠️ **Not the table this scene routes on.** Passability comes from
    /// [`Self::debug_sealed_grid`], and re-deriving it with `SealedGrid::seal(debug_grid().clone())`
    /// silently drops the post-load pass and answers a DIFFERENT question -- see that method's doc
    /// for the h_house numbers.
    #[must_use]
    pub fn debug_grid(&self) -> Option<&Grid> {
        self.grid.as_ref()
    }

    /// Реестр разрушаемых объектов для `dump objects` харнесса:
    /// `(имя, материал, прочность, гекс размещения, разрушен?)` — калибровка
    /// сценариев взрыва без угадывания по данным карты.
    pub fn debug_destructibles(&self) -> Vec<(String, String, i32, usize, bool)> {
        self.level_objects
            .iter()
            .filter(|object| object.is_destructible())
            .map(|object| {
                let (gx, gy) =
                    crate::logic::hex::world_to_hex_coords(object.world.0[12], object.world.0[13]);
                let hex = self
                    .grid
                    .as_ref()
                    .and_then(|grid| {
                        grid.index(usize::try_from(gx).ok()?, usize::try_from(gy).ok()?)
                    })
                    .unwrap_or(usize::MAX);
                (
                    object.name.clone(),
                    format!("{:?}", object.crush_type),
                    object.hitpoints.unwrap_or(0),
                    hex,
                    self.level_objects.is_destroyed(&object.name),
                )
            })
            .collect()
    }

    /// The very table this scene's own pathfinding reads (`Self::sealed_grid`), read-only -- what a
    /// corpus test must build its [`crate::logic::path::PassField`] on if it intends to agree with
    /// [`Self::start_move_to_cursor`].
    ///
    /// This exists because `SealedGrid::seal(scene.debug_grid().clone())` is NOT the same grid, and
    /// the difference is enormous. The load path is parse -> [`SealedGrid::seal`] ->
    /// [`crate::logic::doors::Doors::seal_all`] (`sub_436100`'s tail), and only that third step
    /// shuts the level's doors; re-sealing the raw grid reproduces the first two and stops. On
    /// `h_house` a body standing on hex `2567` reaches **2168** hexes without the third step and
    /// **46** with it -- the single doorway hex `door05` owns 2084 of that difference, because the
    /// body is inside a room whose only exit is that door. A test that picks its target from the
    /// re-sealed grid therefore aims through a shut door and the scene, correctly, refuses to move.
    ///
    /// `None` exactly when [`Self::debug_grid`] is.
    #[must_use]
    pub fn debug_sealed_grid(&self) -> Option<&SealedGrid> {
        self.sealed_grid.as_ref()
    }

    /// Pins [`Self::cursor_pick`] to a specific hex directly, bypassing
    /// [`Self::update_cursor_pick`]'s screen-space unproject entirely — for a test/capture that
    /// wants a deterministic `path`/`front` overlay (routed to an exact hex) without a window, a
    /// physical cursor position, or a frame size to unproject against. `None` clears it, matching
    /// hovering nothing.
    ///
    /// Also clears [`Self::cursor_pick_dirty`], which starts `true` on a fresh scene: without that,
    /// the first consumer to go through [`Self::refresh_cursor_pick_if_dirty`] (
    /// [`Self::handle_tactical_click`], [`Self::use_object_at_cursor`]) would immediately throw the
    /// pinned pick away and re-derive `None` from a scene that has no cursor position and no frame
    /// size — i.e. the seam would silently do nothing for exactly the callers that need it most.
    pub fn debug_set_cursor_hex(&mut self, hex: Option<usize>) {
        self.cursor_pick_dirty = false;
        self.cursor_pick = hex.and_then(|hex| {
            let grid = self.grid.as_ref()?;
            let point = grid.hexes.get(hex)?.center;
            Some(Pick::Hex {
                hex,
                point,
                distance: 0.0,
            })
        });
    }

    /// test/capture seam: pins [`Self::cursor_pick`] to a specific BODY, the mirror of
    /// [`Self::debug_set_cursor_hex`] for the `Pick::Body` outcome — a check of the cursor CHAIN
    /// (which manager, which picture) over a known body without a window, a physical cursor
    /// position, or a camera unproject. `None` clears it, matching hovering nothing. Same
    /// contract as the hex seam, including the [`Self::cursor_pick_dirty`] reset: without it the
    /// first dirty-check consumer would throw the pin away and re-derive a pick from a scene with
    /// no cursor at all. Consumed by the same frame chain, [`Self::refresh_cursor_manager`].
    pub fn debug_set_cursor_body(&mut self, index: Option<usize>) {
        self.cursor_pick_dirty = false;
        self.cursor_pick = index.and_then(|index| {
            let placement = self.try_body(index)?;
            Some(Pick::Body {
                id: index as u32,
                point: placement.position,
                distance: 0.0,
            })
        });
    }

    /// **V2** test/capture seam: run the frame's own cursor chain over the CURRENT pick and
    /// answer which manager it settled on, and which picture that manager draws.
    ///
    /// The frame chain, not a second copy of it: this calls [`Self::refresh_cursor_manager`], which
    /// carries the mapping to the original's own per-frame cursor loop, and a test that rebuilt the
    /// decision itself would prove nothing about the game. Pair it with
    /// [`Self::debug_set_cursor_hex`]: pin a hex, ask what the cursor becomes over it.
    ///
    /// ⚠️ Deliberately cites no `sub_` address of its own — the mapping belongs to
    /// [`Self::refresh_cursor_manager`], and repeating it here would register a second port-map
    /// entry for one function of the original, whose only caller is a test.
    ///
    /// `width`/`height` are the frame size the chain needs for its «is the pointer over the HUD»
    /// gate; a test with no window passes the size it pretends to have.
    pub fn debug_cursor_over_pick(
        &mut self,
        width: i32,
        height: i32,
    ) -> (CursorManager, Option<crate::logic::cursors::CursorKind>) {
        let manager = self.refresh_cursor_manager(width, height);
        (manager, manager.accepted_kind())
    }

    /// test/capture seam: все четыре строки подсказки снимка курсора —
    /// тот же [`Self::cursor_hint_lines`], что кадр кладёт в [`Self::interface_overlay`] через
    /// [`Self::cursor_hint_quads`]. Пара к [`Self::debug_cursor_over_pick`]: наведение — швом
    /// [`Self::debug_set_cursor_body`], проверка — этим; тест, пересобирающий строки сам, не
    /// доказал бы ничего про игру.
    #[must_use]
    pub fn debug_cursor_hint_lines(
        &mut self,
    ) -> [Option<(String, u32)>; crate::logic::cursors::HINT_LINES] {
        self.cursor_hint_lines()
    }

    /// **V2** test/capture seam: open a named object through the SAME path the script's
    /// `open(X)` uses — `ScriptWorld::door`, which ends in [`crate::logic::doors::Doors::toggle`],
    /// which is what the click ends in too. Answers whether the object is open afterwards.
    ///
    /// A seam rather than a test-local `Doors::toggle` on a cloned grid: a test that toggled its
    /// own copy would prove nothing about the door the SCENE draws its cursor against.
    pub fn debug_open_object(&mut self, name: &str) -> bool {
        crate::logic::pol::world::ScriptWorld::door(self, name, true);
        self.doors
            .get(&name.to_ascii_lowercase())
            .is_some_and(|door| door.open)
    }

    /// test/capture seam: состояние двери — `(открыта, едет)`. «Едет» — предикат
    /// занятости `UseActivity::Update` оригинала (адрес и разбор —
    /// `docs/audit/recon-door-animation.md`, §3: занят, пока дедлайн строго больше
    /// игрового времени), в самый момент дедлайна уже `false`. Сам `UseActivity`
    /// портом не воспроизведён (M8) — шов занимает только его предикат.
    #[must_use]
    pub fn debug_door_state(&self, name: &str) -> Option<(bool, bool)> {
        let open = self
            .doors
            .get(&name.to_ascii_lowercase())
            .map(|door| door.open)?;
        Some((open, self.doors.moving(name, self.clock_seconds)))
    }

    /// test/capture seam: ВИДИМАЯ половина двери — `(фаза, [x, y, z])`, где
    /// `фаза` — то, чем движется дорожка ([`crate::logic::doors::Doors::phase`]), а тройка —
    /// интерполированная трансляция СТВОРКИ в момент `фаза × длительность`
    /// ([`super::keyanim::KeyTracks::sample_translation`]). Ключи абсолютны — матрица
    /// записи перезаписывается выборкой при сборке (разбор и адреса:
    /// `docs/audit/recon-door-animation.md`, прибавка KDR-97) — так что тройка это
    /// мировая позиция детали, и до toggle она равна позиции размещения.
    ///
    /// ⚠️ Намеренно не цитирует адресов `sub_` — адресация принадлежит
    /// [`super::keyanim`] и аудиту, повторять её здесь значило бы завести вторую
    /// запись в реестре для одной функции оригинала (тот же образец, что у
    /// [`Self::debug_cursor_over_pick`]).
    #[must_use]
    pub fn debug_door_part(&self, name: &str) -> Option<(f32, [f32; 3])> {
        let key = name.to_ascii_lowercase();
        let phase = self.doors.phase(&key, self.clock_seconds)?;
        let part = self.anim_parts.iter().find(|part| part.name == key)?;
        let time = phase * part.tracks.duration();
        Some((phase, part.tracks.sample_translation(time)))
    }

    /// test/capture seam: состояние ЛИФТА — `(верхнее положение, едет)`. Положение
    /// — байт `ElevatorProperty::Toggle` (`open`), «едет» — предикат окна KDR-90.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_lift_state(&self, name: &str) -> Option<(bool, bool)> {
        let lift = self.lifts.get(&name.to_ascii_lowercase())?;
        Some((lift.open, self.clock_seconds < lift.moving_until))
    }

    /// test/capture seam: клетки платформы лифта ([`doors::LiftGroup::platform`]).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_lift_platform_cells(&self, name: &str) -> Vec<(usize, usize)> {
        self.lift_cells
            .group(name)
            .map(|group| group.platform.clone())
            .unwrap_or_default()
    }

    /// test/capture seam: шесть хранимых стоимостей рёбер клетки ЗАПЕЧАТАННОЙ
    /// сетки — то, что [`doors::write_lift_edges`] переписывает.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_sealed_edge_costs(&self, x: usize, y: usize) -> Option<[i32; 6]> {
        let sealed = self.sealed_grid.as_ref()?;
        let index = sealed.index(x, y)?;
        Some(sealed.hexes[index].costs)
    }

    /// test/capture seam: индекс клетки запечатанной сетки по её координатам.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_sealed_hex_index(&self, x: usize, y: usize) -> Option<usize> {
        self.sealed_grid.as_ref()?.index(x, y)
    }

    /// test/capture seam: гекс размещения лифта — тот, откуда подход берёт
    /// соседей ([`Self::object_use_goal`]).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_lift_placement_hex(&self, name: &str) -> Option<usize> {
        self.object_hex(name)
    }

    /// test/capture seam: соседи клетки запечатанной сетки (до шести, `None`
    /// пропущены) — для посадки актёра на клетку подхода.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_sealed_neighbours(&self, hex: usize) -> Vec<usize> {
        let Some(sealed) = self.sealed_grid.as_ref() else {
            return Vec::new();
        };
        let Some((x, y)) = sealed.coords(hex) else {
            return Vec::new();
        };
        (0..6)
            .filter_map(|dir| crate::logic::hex::neighbour(x, y, dir))
            .filter_map(|(nx, ny)| sealed.index(nx, ny))
            .collect()
    }

    /// Test seam: клетки полосы корпуса — [`Self::hull_strip_hexes`].
    #[doc(hidden)]
    #[must_use]
    pub fn debug_hull_strip(&self, walker: usize, from: usize, dir: usize) -> Vec<usize> {
        self.hull_strip_hexes(walker, from, dir)
    }

    /// Сколько ШАГОВ считает [`Self::cursor_route_cost`], то есть `distance` того же поля до той же
    /// клетки под курсором.
    ///
    /// ⚠️ **Отладочный шов ПОРТА.** Заведён потому, что брать это число из длины слоя `path` —
    /// ошибка: слой 0 принадлежит ИДУЩЕМУ телу, а не курсору
    /// ([`Self::grid_overlay_layers`]'s own `path` section), и сразу после ходьбы там лежит
    /// пройденный маршрут, а не маршрут до курсора. На этом ровно и стояла красная проверка
    /// `the_move_range_and_the_cursor_price_both_read_the_live_balance`.
    #[must_use]
    pub fn debug_cursor_route_hexes(&self) -> Option<u32> {
        let anchored = self.anchored_overlay.as_ref()?;
        let target = self
            .cursor_target_hex()
            .filter(|&hex| anchored.field.distance(hex).is_some())?;
        anchored.field.distance(target)
    }

    /// D21/P5 test/capture seam: временные прибавки leveluper'а как они есть — до и после
    /// применения. `None`-состояний у оригинала нет: массив всегда восемь int'ов.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_levelup_temps(&self) -> [i32; crate::logic::levelup::TRAIT_COUNT] {
        self.leveluper_temps
    }

    /// D21/P5 test/capture seam: настоящее начисление опыта телу — `Experience::give`
    /// (`sub_514190`) с порогами сцены и `levelup_rise` самого тела, как его зовёт
    /// [`Self::grant_experience`] из раздачи за убийство. Подъём уровня платит очки —
    /// вход leveluper'а.
    pub fn debug_give_experience(&mut self, number: usize, delta: i32) {
        let thresholds = self.level_thresholds.clone();
        let Some(placement) = self.try_body_mut(number) else {
            panic!("тела {number} нет на карте");
        };
        let rise = placement.levelup_rise;
        let Some(experience) = placement.experience.as_mut() else {
            panic!("у тела {number} нет опыта (не человек)");
        };
        let raised = experience.give(&thresholds, delta, rise);
        self.play_levelup_if_raised(raised);
    }

    /// Test seam: открытая очередь реакции — `(ходок, очередь в порядке
    /// множества)`; `None`, когда реакции нет. Пустой очереди в живом поле не бывает
    /// (она снимается в тот же кадр), поэтому пара здесь и есть «реакция не доиграла».
    #[doc(hidden)]
    #[must_use]
    pub fn debug_walk_reaction(&self) -> Option<(usize, Vec<usize>)> {
        self.walk_reaction
            .as_ref()
            .map(|rx| (rx.walker, rx.queue.iter().copied().collect()))
    }

    /// `R4d` test/capture seam: что запись тела `index` считает играющим движением — пара к
    /// [`Self::debug_drawn_stance_pools`] со стороны ЛОГИКИ.
    #[must_use]
    pub fn debug_body_playing(&self, index: usize) -> Option<PlayingAction> {
        self.entities.payload(index)?.playing
    }

    /// B test/capture hook: starts a walk from [`Self::selected`] to
    /// [`Self::cursor_target_hex`] the same way a real `CursorManager::Move` click would --
    /// [`Self::start_move_to_cursor`]'s own public seam, mirroring [`Self::debug_select`]/
    /// [`Self::debug_select_by_hex`]/[`Self::debug_set_cursor_hex`]'s existing "drive the real
    /// path, not a re-implementation of it" convention.
    pub fn debug_start_move(&mut self) {
        self.start_move_to_cursor();
    }

    /// Test seam: the route of the body that is WALKING right now —
    /// [`Self::moving_route_hexes`]'s own public seam. A test placing a body "on the walker's
    /// way" must read the route the scene actually built (with real occupancy), not re-predict
    /// it.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_active_route(&self) -> Vec<usize> {
        self.moving_route_hexes()
    }

    /// Test seam: the frame of enemy/vehicle icons exactly as the renderer draws it —
    /// [`Self::icon_frame`]'s own public seam, minus the screen/curtain/game-over gates the
    /// render path applies around it. The spotted-enemy marker is this frame's enemy column.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_icon_frame(
        &self,
        width: i32,
        height: i32,
    ) -> crate::level::enemy_icons::IconFrame {
        self.icon_frame(width, height)
    }

    /// Test seam: один проход кадрового наблюдателя списка значков и памяти
    /// «уже видели» ([`Self::observe_squad_sight`]) — без полного [`GpuScene::tick`],
    /// которому нужен wgpu-контекст [`SceneCtx`]. В живой игре тот же проход
    /// зовётся из тика каждый кадр; юнит-тесту KDR-94 нужно именно вычитание/возврат
    /// списка-состояния между мутациями мира.
    pub fn debug_observe_squad_sight(&mut self) {
        self.observe_squad_sight();
    }

    /// п.32 test seam: пометить тело «отряд уже видел» (память тумана
    /// [`Self::ever_seen_hostiles`]) БЕЗ реального прохода зрения — для тестов, мерящих
    /// механику, ортогональную туману (маски курсора, посадку, подписи), на врагах,
    /// стоящих вне зоны видимости отряда. Живая игра пишет ту же память только событием
    /// зрения ([`Self::observe_squad_sight`]); шов не обходит НИКАКОЙ другой гейт.
    pub fn debug_mark_ever_seen(&mut self, number: usize) {
        self.ever_seen_hostiles.insert(number);
    }

    /// B test/capture hook: advances [`Self::active_movement`] by `dt` seconds without going
    /// through the full [`GpuScene::tick`] (which also drives the camera/animation clock) --
    /// [`Self::advance_active_movement`]'s own public seam.
    pub fn debug_advance_movement(&mut self, dt: Duration) {
        self.advance_active_movement(dt.as_secs_f32());
    }

    /// **E3** test/capture seam: один кадр СКРИПТОВОЙ очереди, без полного
    /// [`GpuScene::tick`] — [`Self::pump_campaign`]'s own public seam, парный к
    /// [`Self::debug_advance_movement`].
    ///
    /// Нужен ровно потому, что появился гейт очереди актов: тест, который двигает тело
    /// `debug_advance_movement`'ом и ни разу не крутит кампанию, живёт с вечно непустой очередью
    /// актов — и торговля у него не откроется никогда, хотя в живой игре очередь пустеет за
    /// несколько кадров.
    pub fn debug_pump_campaign(&mut self, dt: Duration) {
        self.pump_campaign(dt.as_secs_f32());
        self.settle_unowned_line();
    }

    /// **E1** test/capture seam: закрыть окно реплики — тот же [`Self::close_say_window`],
    /// который зовут кнопка `back` и четыре клавиши, без события ввода.
    ///
    /// Настоящий путь (клавиша → окно закрылось → акт пошёл дальше) сторожит
    /// `tests/logic_pol_say.rs`; этот шов существует для тестов ДРУГИХ подсистем, которым реплика
    /// просто мешает доиграть сцену.
    pub fn debug_dismiss_line(&mut self) -> bool {
        self.close_say_window()
    }

    /// M11-fix wave 4 test/capture seam for `Self::reload_body` — today the ORIGINAL's own key
    /// `E` reaches it (the input manager reads the DIK 0x12 key, отчёт §1); the seam
    /// stays for tests that drive the action without the keyboard.
    pub fn debug_reload_body(&mut self, index: usize) -> Option<crate::logic::carried::Reload> {
        self.reload_body(index)
    }

    /// Test/capture seam for [`Self::unload_selected_weapon`] — the harness and unit tests
    /// drive the button's action without a live widget hit (the real widget path is the
    /// harness scenario's `click ui unload`).
    #[doc(hidden)]
    pub fn debug_unload_weapon(&mut self, index: usize) -> Option<WeaponUnload> {
        let had_selection = self.selected;
        self.selected = Some(index);
        let out = self.unload_selected_weapon();
        self.selected = had_selection;
        out
    }

    /// M8 блок 3 test/capture seam: `KeyZ` на выбранном бойце ([`Self::pick_up_from_ground`]).
    pub fn debug_pick_up_from_ground(&mut self, index: usize) -> PickUp {
        self.pick_up_from_ground(index)
    }

    /// M11-fix test/capture seam: `KeyH` on the selected body ([`Self::use_medikit`]).
    pub fn debug_use_medikit(
        &mut self,
        index: usize,
    ) -> Option<crate::logic::treatment::Treatment> {
        self.use_medikit(index)
    }

    /// test/capture seam: what [`Self::set_stance`] has queued for the renderer and
    /// [`Self::render`] has not yet handed to
    /// [`GpuLevel::set_character_stance_pools_override`] -- `(entity number, that stance's five
    /// clip pools)`. Exists so a headless test can assert that a body which just crouched was given
    /// its `Sit` block's OWN pools (by measuring the queued `walk` pool's root motion and comparing
    /// it against [`PopulationPlacement::crouch_walk_speed`]) without a GPU in the process.
    #[must_use]
    pub fn debug_pending_stance_pools(&self) -> &[(usize, StancePools)] {
        &self.pending_stance_pools
    }

    /// test/capture seam: overwrite body `index`'s live movement-point balance
    /// ([`PopulationPlacement::current_mp`]) -- the ONE state a test needs to reach the
    /// `sub_527F40` refusal path deterministically, without walking a body most of the way across a
    /// map first to drain it. A no-op for a body this port tracks no MP for at all
    /// (`current_mp == None`, a vehicle/trader), which must not silently GAIN a balance here.
    pub fn debug_set_current_mp(&mut self, index: usize, mp: i32) {
        if let Some(placement) = self.try_body_mut(index) {
            if placement.current_mp.is_some() {
                placement.current_mp = Some(mp);
            }
        }
    }

    /// Шов headless-прогона: мудрость тела (`people.txt::wisdom`, базовая половина
    /// эффективной мудрости) — «sandbox wisdom <имя> <n>». Нужен приёмочному сценарию взлома:
    /// порог роботов `intelligence = 0`, а шанс при преимуществе свыше ста зажимается в 1.0
    /// (разбор формулы — в доке [`crate::logic::hack`]), так что `wisdom = 500` гарантирует
    /// успех броска при закреплённом зерне, не завися от порядка расхода RNG.
    #[doc(hidden)]
    pub fn debug_set_wisdom(&mut self, index: usize, wisdom: i32) -> bool {
        match self.try_body_mut(index) {
            Some(placement) => {
                placement.wisdom = wisdom;
                true
            }
            None => false,
        }
    }

    /// The move-range budget IN HEXES of whoever the overlay is anchored on -- what the
    /// highlighted zone's width actually is ([`Self::overlay_anchor_budget_hexes`]'s public seam),
    /// so a test can watch it widen when a body starts running instead of inferring it from the
    /// border polygon's vertex count.
    #[must_use]
    pub fn debug_move_budget_hexes(&self) -> u32 {
        self.overlay_anchor_budget_hexes()
    }

    /// Test/capture seam: the per-hex price the walk currently under way was BUILT with
    /// ([`crate::logic::movement::MovingBody::mp_per_hex`], `sub_5AD870`'s snapshot into
    /// `UpdateMPDrv+12`), or `None` when nothing is walking. Exists so a test can tell that snapshot
    /// apart from the body's own live [`crate::logic::movepoints::CharacterMovement::mp_per_hex`],
    /// which [`Self::set_gait`] can change mid-route -- without it, "the price is a snapshot" can
    /// only be asserted as `4 == 4` against a field nothing was able to write.
    #[must_use]
    pub fn debug_active_route_price(&self) -> Option<i32> {
        self.active_movements
            .first()
            .map(|active| active.body.mp_per_hex())
    }

    /// `R7` тестовый шов: прогнать пересчёт боевых стоек ещё раз
    /// ([`Self::recompute_alert_stances`]).
    ///
    /// У оригинала пересчёт стоит один раз, на загрузке, поэтому живого второго вызывающего у него
    /// нет и выдумывать его нельзя. Шов нужен проверке направления: она разворачивает тело и
    /// спрашивает, что изменилось.
    pub fn debug_recompute_alert_stances(&mut self) {
        self.recompute_alert_stances();
    }

    /// `R7` тестовый шов: отладочная одержимость (`-possess-any`, клавиша `P`) — чтобы проверка
    /// могла выделить тело не из отряда и убедиться, что маска стороны его всё равно не выдаёт.
    pub fn debug_possess_any(&mut self, on: bool) {
        self.possess_any = on;
    }

    /// `R7` тестовый шов: кто занимает эту клетку сетки ([`Self::occupancy_by_hex`]).
    #[must_use]
    pub fn debug_occupant_of_hex(&self, hex: usize) -> Option<usize> {
        self.occupancy_by_hex()
            .get(hex)
            .copied()
            .flatten()
            .map(|number| number as usize)
    }

    /// `R7` тестовый шов: собранный уровень рендера — для съёмки, которой нужно спросить позу
    /// костей ([`crate::level::gpu::GpuLevel::character_bone_world`]).
    #[must_use]
    pub fn debug_gpu(&self) -> Option<&crate::level::gpu::GpuLevel> {
        self.gpu.as_ref()
    }

    /// `R7` тестовый шов: ПОСТАВИТЬ подрежим руками — для снимка «как было бы без пересчёта».
    ///
    /// Игра так не делает: подрежим считает [`Self::recompute_alert_stances`]. Шов нужен съёмке
    /// кадра, где одно и то же тело показано в обеих стойках.
    pub fn debug_set_alert(&mut self, index: usize, alert: bool) {
        self.set_alert(index, alert);
    }

    /// `R7` тестовый шов: подрежим тела ([`PopulationPlacement::alert`], `GraphHuman+52`).
    #[must_use]
    pub fn debug_alert(&self, index: usize) -> Option<bool> {
        self.try_body(index).map(|placement| placement.alert)
    }

    /// `R7` тестовый шов: кого тело видит СЕЙЧАС ([`Self::visible_bodies`]).
    ///
    /// Нужен проверке направления: пересчёт стойки спрашивает «кого вижу я», и отличить это от
    /// «кто видит меня» можно только собрав обе стороны отношения снаружи. Адреса оригинала здесь
    /// нарочно не цитируются — они стоят у [`Self::recompute_alert_stances`], а повтор завёл бы
    /// вторую запись реестра соответствий без вызывающих (инвариант 4 `HANDOFF.md`).
    #[must_use]
    pub fn debug_visible_bodies(&self, index: usize) -> Vec<usize> {
        self.visible_bodies(index).unwrap_or_default()
    }

    /// `R7` тестовый шов: враждебен ли `subject` к `other` ([`Self::hostile_between`] — там же
    /// адреса и разбор).
    #[must_use]
    pub fn debug_hostile_between(&self, subject: usize, other: usize) -> bool {
        self.hostile_between(subject, other)
    }

    /// test/capture seam: PINS [`Self::combat_mode`] to a chosen value, the same "supply the
    /// input explicitly instead of letting the scene derive it" convention
    /// [`Self::set_clock_seconds`] already establishes for the animation clock. The pin sticks:
    /// [`Self::refresh_combat_mode`] honours it instead of asking the population, so a test can
    /// drive a whole turn cycle in a chosen mode. Pass `None` to hand the decision back.
    pub fn debug_pin_combat_mode(&mut self, in_combat: Option<bool>) {
        self.combat_mode_override = in_combat;
        self.refresh_combat_mode();
    }

    /// Решение плеера музыки СЕЙЧАС + то, чем сцена его кормит — класс
    /// швов KDR-93 («мерь решение, а не ухо»). `None` = музыки нет (выключатель, пустая
    /// таблица или карта без набора тем). На машине без звукового устройства шов работает
    /// так же: директор решает, запрос до muffle не доходит.
    ///
    /// * `file`/`index` — путь и ступень (1..3) текущей темы (≙ `ThemesManager+12/+24`);
    /// * `combat_mode` — боевой режим (`sub_5C3800`/`sub_5C38F0`);
    /// * `danger_sum` — суммарная опасность видимых отряду врагов (вход `sub_50E110`),
    ///   с учётом пина `-seedanger N` ([`Self::pin_seen_danger`]).
    #[must_use]
    pub fn debug_theme(&self) -> Option<DebugTheme> {
        let (index, file) = self.music.debug_theme()?;
        Some(DebugTheme {
            index,
            file: file.to_owned(),
            combat_mode: self.combat_mode,
            danger_sum: self.effective_seen_danger(),
        })
    }

    /// Test/capture seam: writes [`Self::combat_mode`] RAW, with none of the side effects
    /// [`Self::refresh_combat_mode`] carries and without touching [`Self::combat_mode_override`].
    ///
    /// It exists for exactly one reason: the difference between the loud writer and the silent one
    /// ([`Self::resync_combat_mode_silently`]) shows only when the flag actually CHANGES, and every other
    /// public route into the flag either pins an override (which then suppresses the change) or is
    /// the loud writer itself. Without this a test could not put the scene into the one state that
    /// tells the two apart -- see `tests/oracle_combat_mode.rs`.
    pub fn debug_force_combat_flag(&mut self, in_combat: bool) {
        self.combat_mode = in_combat;
    }

    /// test/capture seam: choose which categories' moves are WATCHED this level
    /// ([`GameScene::hidden_movement_checkboxes`]). Takes effect on the next turn change, the way
    /// the original's own configurator does -- it hangs off the turn-start event.
    pub fn debug_set_hidden_movement(&mut self, checkboxes: u32) {
        self.hidden_movement_checkboxes = checkboxes;
    }

    /// Test seam: поставить МАСКУ КАМЕРЫ (`this+4` камермена) немедленно.
    ///
    /// Существует потому, что настоящий писатель маски — конфигуратор скрытых перемещений —
    /// работает только на смене хода: ход компьютера ставит слово чекбоксов (база 255), ход
    /// игрока — 0. Проверке слота 7 нужна маска чужого хода БЕЗ прокрутки хода: иначе первым
    /// выстрелом оказался бы чей-то из настоящего обхода ИИ, и мерить было бы нечего.
    /// Адресов оригинала здесь нарочно нет — они стоят у конфигуратора и у
    /// [`Self::pump_turn_ring`] (и в спеке KDR-84).
    pub fn debug_set_camera_mask(&mut self, mask: hidden_movement::CameraMask) {
        self.camera_mask = mask;
    }

    /// `R4e` test/capture seam: завести настоящий поворот через [`Self::queue_rotation`], тем же
    /// путём, каким его заводит ИИ перед выстрелом, — без подбора цели и без хода стороны.
    ///
    /// Существует по той же причине, что [`Self::debug_fire_between`]: проверке нужна ДЛИННАЯ
    /// деятельность на настоящих кадрах, а весь путь «сдать ход, дождаться, пока сторона ИИ
    /// захочет повернуться именно это тело» к делу не относится и от карты к карте разный.
    ///
    /// ⚠️ Адресов оригинала здесь нарочно нет: они стоят у [`Self::queue_rotation`], и повтор
    /// завёл бы вторую запись реестра соответствий без вызывающих (инвариант 4 `HANDOFF.md`).
    pub fn debug_turn_body(&mut self, body: usize, target_facing: f32) -> bool {
        self.queue_rotation(body, target_facing, activity::MASK_ROTATE_AIM)
    }

    /// `R4e` test seam: КОГО крутит поворот, идущий прямо сейчас.
    #[must_use]
    pub fn debug_turning_body(&self) -> Option<usize> {
        self.active_rotation.as_ref().map(|rotation| rotation.index)
    }

    /// `R4e` test seam: кто к кому идёт прямо сейчас — оба номера [`Self::pending_use`].
    #[must_use]
    pub fn debug_pending_use(&self) -> Option<(usize, usize)> {
        self.pending_use
            .map(|pending| (pending.actor, pending.target))
    }

    /// M8 block 9 test/capture seam: raise the curtain for `side` through the REAL
    /// `FormMgr::enter_hm` (`sub_550550`), the same call [`Self::pump_turn_ring`] makes when a
    /// computer side's turn begins. `2` is the enemy, `8` the civilians.
    pub fn debug_enter_hidden_movement(&mut self, side: i32) {
        self.forms.enter_hm(side, &mut self.screens);
    }

    /// M8 block 9 test/capture seam: `FormMgr::set_progress` (`sub_5511D0`) with a fraction of the
    /// caller's choosing, instead of the one the behaviour tree happens to be at.
    pub fn debug_set_hidden_movement_progress(&mut self, fraction: f32) {
        self.forms.set_progress(fraction);
    }

    /// M8 block 9 test/capture seam ≙ the console command `hm 0` (`sub_46A8C0`, `byte_70D3CA`):
    /// leave the world visible under the bar. This port has no console for the original's own
    /// caller to live in.
    pub fn debug_set_hidden_movement_bar_only(&mut self, bar_only: bool) {
        self.forms.set_bar_only(bar_only);
    }

    /// M8 block 4 test/capture seam: a left click at an absolute device point, offered to the
    /// interface exactly as [`GpuScene::on_event`] offers it. Returns whether it was consumed —
    /// the `over_ui` answer itself.
    pub fn debug_interface_click(&mut self, x: i32, y: i32, width: i32, height: i32) -> bool {
        // Шов подаёт ОДИНАРНЫЙ клик: пары считает [`Self::double_click`] на живом вводе.
        self.screen_click(x, y, width, height, false)
    }

    /// W5c test seam: ДВОЙНОЙ клик по абсолютной точке — та же кнопка `screen_click`, с
    /// флагом пары, который на живом вводе ставит [`Self::double_click`] (`0x70DA78`).
    /// Нужен проверке «двойной клик по строке `VehicleMonitor` ведёт камеру».
    pub fn debug_interface_double_click(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> bool {
        self.screen_click(x, y, width, height, true)
    }

    /// Test/capture seam: uses the object under the cursor exactly the way the `U` key does.
    pub fn debug_use_at_cursor(&mut self) -> bool {
        self.use_object_at_cursor()
    }

    /// test/capture seam: ЛКМ по тактическому миру — тот же
    /// [`Self::handle_tactical_click`], который зовёт настоящий
    /// `UiEvent::MouseButton` (`on_event`). Шов нужен потому, что пиннинг курсора
    /// ([`Self::debug_set_cursor_hex`]) не создаёт позицию мыши, а настоящий ввод
    /// требует окна. Тест, пересобирающий диспетчер клика сам, не доказал бы, что
    /// игра кликает тем же путём, каким поднимает дроп.
    pub fn debug_tactical_click(&mut self) {
        self.handle_tactical_click();
    }

    /// test/capture seam: где ХОДОК находится прямо сейчас —
    /// `(номер тела, позиция сплайна, разворот)`. Это живая позиция узла показа
    /// (`active.body.position()`), а не протухшее placement-поле; без неё проверка
    /// «труп на месте фактической смерти» не смогла бы назвать ожидаемую точку.
    /// `None` — сейчас никто не идёт.
    #[doc(hidden)]
    pub fn debug_active_walk_position(&self) -> Option<(usize, [f32; 3], f32)> {
        let active = self.active_movements.first()?;
        Some((
            active.index,
            active.body.position().to_array(),
            active.body.facing().to_degrees(),
        ))
    }

    /// **порт-онли шов чтения.** Что лежит на курсоре drag&drop — имя и счётчик
    /// предмета в формате шва земли ([`Self::debug_ground_descriptions`]): разрядка обязана
    /// оставить вынутый магазин «под курсором» (спека KDR-88 §88.2).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_held_description(&self) -> Option<String> {
        let held = self.held_item.as_ref()?;
        Some(match &held.item {
            carried::Carried::Ammo { ammo, count } => match count {
                Some(count) => format!("{ammo} x{count}"),
                None => ammo.clone(),
            },
            other => other.sys_name().unwrap_or("info").to_owned(),
        })
    }

    /// **порт-онли шов чтения.** Раскладка инвентаря ВЫБРАННОГО тела —
    /// та же [`Self::inventory_layout`], которую строит каждый кадр; нужен внешним parity-тестам
    /// писателя имплантов (`sub_516F50`), чтобы кликом вести предмет из `S_BACKPACK` в
    /// `S_IMPLANT` НАСТОЯЩИМ путём [`Self::click_inventory_slot`]. В отличие от приватного
    /// чтения сам подгружает `InventorySlots.txt`, если тот ещё не читался
    /// ([`Self::ensure_inventory_slot_table`] — на живом пути его зовёт открытие экрана).
    #[doc(hidden)]
    #[must_use]
    pub fn debug_inventory_layout(&mut self) -> Option<crate::logic::slot_view::SlotLayout> {
        self.ensure_inventory_slot_table();
        self.inventory_layout()
    }

    /// **порт-онли шов ввода.** Клик по сетке инвентаря — тот же
    /// [`Self::click_inventory_slot`], на который маршрут [`Self::screen_click`] уводит клик,
    /// промахнувшийся по виджетам `InventoryScreen` (`None if name == "InventoryScreen"`).
    /// Внешним parity-тестам писателя имплантов: установка обязана идти настоящей операцией
    /// игры, а не подменой состояния.
    #[doc(hidden)]
    pub fn debug_click_inventory_slot(&mut self, x: i32, y: i32) {
        self.click_inventory_slot(x, y);
    }

    /// **порт-онли шов выдачи.** Положить предметы НАБОРА `item_sets.txt`: вещи — в
    /// рюкзак тела игрока (та же «неустановленная полка», что у [`Self::give`]), `money(N)` — в
    /// кошелёк отряда (деньги в оригинале — счётчик, §5 спеки KDR-77).
    ///
    /// ⚠️ Дверь приёмки, а не путь игры: настоящий `give` — тот же разрешитель имён, что и у
    /// bring-скана, с приёмником `StoreBoxAcceptor` (док [`Self::give`] выше) — территория
    /// KDR-75 и долг C4. Пока читы не слиты, сценариям и тестам нужен способ положить
    /// ключ/деньги, которых в пяти таблицах предметов нет.
    #[doc(hidden)]
    /// Test seam: завести новость в пул кампании тем же путём, что акт
    /// `add_news` — лист новостей журнала проверяется без собственного сценария.
    #[doc(hidden)]
    pub fn debug_add_news(&mut self, sys_name: &str) -> bool {
        crate::logic::pol::runtime::with(&self.assets, |campaign| campaign.debug_add_news(sys_name))
    }

    pub fn debug_give_set(&mut self, item: &str) -> bool {
        let to = self
            .player_body()
            .and_then(|index| Some(self.try_body(index)?.sys_name.clone()));
        self.debug_give_set_to(item, to.as_deref())
    }

    /// **порт-онли шов выдачи**: то же, но адресату служит тело с этим `sys_name`
    /// (на картах без отряда носителем в приёмке бывает местный житель).
    #[doc(hidden)]
    pub fn debug_give_set_to(&mut self, item: &str, to: Option<&str>) -> bool {
        let Some(checks) = crate::logic::bring::resolve_set_checks(&self.item_sets, item) else {
            eprintln!(
                "kdr level {}: debug_give_set({item}) -- имени нет в item_sets.txt",
                self.level_name
            );
            return false;
        };
        let target = to.and_then(|name| self.body_by_sys_name(name));
        let mut given_any = false;
        // Полный журнал: sandbox-дверь `give_set` ведёт к ТОМУ ЖЕ реестру знаний, что и
        // скриптовый `give` ([`Self::give`]) — «одна дверь, два входа», как в KDR-75.
        // info-записи набора (`database_*`) инвентарных вещей не создают, но записи в архивы
        // пишут; дубль гасит архив, счётчик двигается только на настоящем добавлении.
        if let Some(set) = self.item_sets.get(item) {
            for spec in &set.script.items {
                if let crate::logic::things::ThingSpec::Info { category, key } = spec {
                    let (side, mask) = crate::logic::handbook::info_slot(*category);
                    if self.handbook.add_info(side, key, mask) {
                        self.handbook_stamp += 1;
                        given_any = true;
                        eprintln!(
                            "kdr level {}: debug_give_set({item}) -- handbook + {key} ({side:?})",
                            self.level_name
                        );
                    }
                }
            }
        }
        for check in checks {
            match check {
                crate::logic::bring::CarryCheck::Money(amount) => {
                    let before = self.purse.amount();
                    self.purse.set(before.saturating_add(amount));
                    eprintln!(
                        "kdr level {}: debug_give_set({item}) -- кошелёк {before} -> {}",
                        self.level_name,
                        self.purse.amount()
                    );
                    given_any = true;
                }
                crate::logic::bring::CarryCheck::Thing(thing) => {
                    let Some(index) = target else {
                        eprintln!(
                            "kdr level {}: debug_give_set({item}) -- тела игрока нет",
                            self.level_name
                        );
                        continue;
                    };
                    let Some(placement) = self.try_body_mut(index) else {
                        continue;
                    };
                    let owner = placement.sys_name.clone();
                    match placement
                        .inventory
                        .insert(crate::logic::death::Group::Backpack, thing)
                    {
                        Ok(slot) => {
                            eprintln!(
                                "kdr level {}: debug_give_set({item}) -> {owner}, рюкзак, слот {slot}",
                                self.level_name
                            );
                            given_any = true;
                        }
                        Err(_) => eprintln!(
                            "kdr level {}: debug_give_set({item}) -> {owner}: рюкзак отказал",
                            self.level_name
                        ),
                    }
                }
            }
        }
        given_any
    }
}
