//! Камера сцены: позы, фокус, взятие в кадр, вид от лица, ввод и успокоение.

use crate::level::scene::*;

impl GameScene {
    /// Frames the camera at an exact pose instead of the level bounds. Angles in DEGREES, matching
    /// what `-pose` accepts and what `KDR_CAPTURE_POSE` already used.
    pub fn set_camera_pose(&mut self, pose: [f32; 5]) {
        // A3: `game.camera_speed` lives in a GLOBAL in the original (`flt_6F1008`), not in the
        // camera object, so replacing the camera must not silently put the setting back to the
        // static initializer -- carry it across.
        let camera_speed = self.camera.camera_speed();
        // W5b: клип-плоскости — та же история: у оригинала это глобальная структура
        // `0x70E784` (`sub_4B12D0`), а не поле объекта камеры — пересоздание камеры не должно
        // возвращать кодовые дефолты.
        let clip_planes = self.camera.clip_planes();
        self.camera = Camera::from_pose(
            &self.prepared.bounds,
            CameraPose {
                position: glam::Vec3::new(pose[0], pose[1], pose[2]),
                yaw_radians: pose[3].to_radians(),
                pitch_radians: pose[4].to_radians(),
            },
        );
        self.camera.set_camera_speed(camera_speed);
        self.camera.set_clip_planes(clip_planes);
    }

    /// Aims the camera at crossing-point slot `point` (1..=8) for `-entry N`
    /// ([`crate::core::cli::LaunchOptions::entry`]), instead of requiring the exact coordinates
    /// `-pose` does. The slot's hexes come from `Models/<level>.grid`
    /// (`logic::transitions::CrossingPoints`), read from [`Self::grid`] -- parsed once at load
    /// time (M4.6 needs it for population anyway), not re-read/re-parsed here -- and framed the
    /// same way [`Camera::from_bounds`] frames the whole level at startup, so a missing or
    /// degenerate patch degrades to the same conservative fallback that gives a level with empty
    /// bounds.
    ///
    /// On any failure — no grid file, a grid that fails to parse, or a level that simply has no
    /// such slot — this reports why and leaves the camera exactly as `load` set it, rather than
    /// failing the whole level load over a debug convenience.
    pub fn aim_camera_at_entry(&mut self, point: u8) -> Result<(), String> {
        let Some(grid) = self.grid.as_ref() else {
            let reason = self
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
                self.level_name
            ));
        }
        let centers: Vec<Point3> = hexes
            .iter()
            .map(|&index| Point3(grid.hexes[index].center))
            .collect();
        // A3: same reasoning as `Self::set_camera_pose` -- the setting outlives the camera object.
        let camera_speed = self.camera.camera_speed();
        // W5b: и клип-плоскости тоже (глобальная структура `0x70E784` оригинала).
        let clip_planes = self.camera.clip_planes();
        self.camera = Camera::from_bounds(&obb_from_points(&centers));
        self.camera.set_camera_speed(camera_speed);
        self.camera.set_clip_planes(clip_planes);
        Ok(())
    }

    /// The hex the anchor of the debug tactical overlay's `front`/`path` layers currently
    /// stands on -- the FIRST body that is both on the player's
    /// team and a body ([`Section::People`]) at all, in walk order. Deliberately mirrors
    /// [`Squad::is_member`] AND [`Squad::form`]'s OWN combined filter (`team == PLAYER_TEAM &&
    /// section == Section::People`) rather than calling [`Squad::is_member`] alone -- that
    /// function only checks `team`, and a `team == "player"` row can legitimately be a vehicle or
    /// a trader (`Squad::form`'s own doc); an earlier revision of this method used
    /// `Squad::is_member` by itself, which could in principle anchor the overlay on a parked car
    /// rather than a person. `None` when there is no grid, or nobody on the squad's team was
    /// placed as a body at all.
    #[must_use]
    pub(in crate::level::scene) fn squad_anchor_hex(&self) -> Option<usize> {
        self.bodies()
            .find(|(_, placement)| {
                placement.team == squad::PLAYER_TEAM && placement.section == Section::People
            })
            .map(|(_, placement)| placement.hex)
    }

    /// M8 (camera block, A1): what the camera focuses on when the player asks it to — the
    /// selection's position, or the squad's own anchor body when nothing is selected.
    ///
    /// The fallback is the whole of live-run defect A1: on entering a level this port selects
    /// nobody, so `Space` aimed at `Self::selected == None` and did **nothing at all**, which is
    /// how the first M8 camera pass could measure a perfect focus and still ship a dead key — the
    /// capture harness selected a body first and the game never did (`HANDOFF.md`'s own trap).
    ///
    /// ⚠️ Whether the ORIGINAL enters a level with the squad already selected is UNRESOLVED, so this
    /// deliberately does not invent a selection: it leaves `Self::selected` alone and only answers
    /// the camera's question. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    #[must_use]
    pub(in crate::level::scene) fn focus_subject_position(&self) -> Option<[f32; 3]> {
        // **L4:** через [`Self::entity_world_position`], а не через размещение — иначе `Пробел`,
        // нажатый во время ходьбы, наводит камеру на клетку, с которой боец УЖЕ ушёл.
        let index = self.selected.or_else(|| {
            self.bodies()
                .find(|(_, placement)| {
                    placement.team == squad::PLAYER_TEAM && placement.section == Section::People
                })
                .map(|(number, _)| number)
        })?;
        // (живой прогон car2.log: «Space сфокусировался на том месте, где я посадил
        // хакера в трамвай, а не на трамвае»): сидящего камера показывает через его НОСИТЕЛЯ —
        // «где сидящий» у оригинала решается запросом носителя (разведка
        // `docs/audit/2026-09-09-kdr144-crew-of-vanishing-carrier.md` §2), и фокус вслед за
        // кольцом выделения ([`Self::selection_ring_sprites`]) едет с машиной.
        let index = self.carrier_of(index).unwrap_or(index);
        self.entity_world_position(index)
    }

    pub(in crate::level::scene) fn toggle_person_camera(&mut self) {
        if self.camera.attached_body().is_some() {
            let destination = self
                .person_camera_return
                .take()
                .unwrap_or_else(|| self.camera.pose());
            self.camera.detach_from_person(destination);
            self.cursor_pick_dirty = true;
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
        self.person_camera_return = Some(self.camera.pose());
        self.camera.attach_to_person(index);
        self.cursor_pick_dirty = true;
    }

    /// M8 (A) ≙ `sub_4B84E0`, the strategy's own per-frame slot: put the camera back on the bone
    /// after the population has been posed for this frame.
    ///
    /// Returns `true` when it wrote a pose, so the caller can invalidate whatever a pose change
    /// invalidates.
    ///
    /// ⚠️ **A missing bone matrix is NOT a reason to detach**, and an earlier revision that treated
    /// it as one was visibly wrong: on the very first frame after the button, the population has
    /// not been posed yet, `SkinPass::character_bone_world` therefore answers `None`, and the mode
    /// dropped itself before it ever drew a frame ("вид из глаз: кость пропала" in the capture).
    /// The original checks the bone ONCE, at attach (`sub_4B7C10`'s `sub_444E70` gate); its
    /// per-frame slot `sub_4B84E0` simply uses what is there. Here the per-frame answer can also be
    /// absent for a frame at a clip switch, so an absent matrix leaves the pose where it was and
    /// the mode alone. The only thing that DOES end the mode by itself is the body leaving the
    /// population — there is no head left to sit in.
    pub(in crate::level::scene) fn drive_person_camera(&mut self) -> bool {
        let Some(index) = self.camera.attached_body() else {
            return false;
        };
        let Some(bone) = self
            .try_body(index)
            .map(|placement| placement.view_bone.clone())
            .filter(|bone| !bone.is_empty())
        else {
            let destination = self
                .person_camera_return
                .take()
                .unwrap_or_else(|| self.camera.pose());
            self.camera.detach_from_person(destination);
            // Отладочное состояние камеры — только stderr ([`Self::tech_note`]).
            self.tech_note("вид из глаз: тела больше нет, камера свободна");
            return true;
        };
        // ⛔ `character_bone_world` индексирует РИСУЕМЫЕ тела, а `attached_body` — тела сцены.
        // Перевод обязателен (`Self::drawn_body`): без него камера садилась бы в чужую голову.
        let Some(drawn) = self.drawn_body(index) else {
            return false;
        };
        let Some(world) = self
            .gpu
            .as_ref()
            .and_then(|gpu| gpu.character_bone_world(drawn, &bone))
        else {
            return false;
        };
        self.camera.set_person_pose(world);
        true
    }

    /// 's floor cycle under the name the HUD's own button gives it — `sub_570080`, the code
    /// both the `roof` widget and the `Home` key run.
    pub(in crate::level::scene) fn toggle_roofs(&mut self) {
        self.floor_visibility = match self.floor_visibility {
            FloorVisibility::All => FloorVisibility::GroundOnly,
            FloorVisibility::GroundOnly => FloorVisibility::All,
        };
    }

    /// L7-в: наведение камеры **на ТЕЛО**, а не на точку — единственное место порта, знающее
    /// про метр подъёма ([`EntityTake::focus_point`]).
    ///
    /// У оригинала это два РАЗНЫХ обращения, и они дают разную точку:
    ///
    /// * на СУЩНОСТЬ — `Cameraman` (`sub_52B850`), слот 2 → визитёр `AIUtilsDetail::EntityFocus`
    ///   (`sub_530660`), и вот он поднимает точку на метр:
    ///   `[ДИЗ] 0x530684 movss xmm0, [ebp-4]; 0x530689 addss xmm0, [0x68210C] (= 1.0)`, где
    ///   `[ebp-4]` — ТРЕТЬЯ доля точки, то есть `z`;
    ///   `[ДИЗ] 0x53067F call 0x546990` кладёт саму точку тела в `[ebp-0xC]`;
    /// * на ТОЧКУ — устройство камеры (`sub_54F580`), слот 2, без всякой прибавки. Через него идёт
    ///   скриптовый глагол `camfocus` (`PoL::CameraFocusAct`, `sub_633E20` зовёт `sub_546990` и
    ///   НИЧЕГО не прибавляет), поэтому [`Self::camera_move_to`] остаётся на «сырой» точке.
    ///
    /// Метр меняет не только высоту кадра: поиск стороны (`sub_4939E0`) стреляет шестнадцатью
    /// лучами ИЗ ЭТОЙ ЖЕ точки ([`Self::focus_clearance`]), и от пола луч упирается совсем не туда,
    /// куда от груди.
    ///
    /// ⚠️ Прибавку порт знал с блока E и применял её ровно в двух местах из девяти — в самом
    /// «прицепе» камеры. Заход на уровень, `Space`, слот отряда, портрет, реплика и первый кадр
    /// наводились от ПОЛА. Это ровно тот дефект «написано, доказано, зовётся не отовсюду», ради
    /// которого заведён `tools/check_wiring.py`.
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

    /// Puts a single world point in the middle of the view -- `Space` and
    /// `Self::select_squad_slot`'s "press the same slot twice" behaviour, and the original's
    /// `Cameraman::MoveTo` (`sub_494300`) through [`Camera::focus_on`].
    ///
    /// M8 (camera block) FIX. This used to be
    /// `self.camera = Camera::from_bounds(&obb_from_points(&[Point3(position)]))` -- a whole camera
    /// rebuilt from a DEGENERATE one-point OBB, whose `bounds_radius` floors at `1.0` and therefore
    /// framed the point from `2.2` units away, i.e. INSIDE the soldier, with `yaw` reset to `0` and
    /// `pitch` to -30°. That is the "не могу нормально приблизить камеру и сфокусироваться на
    /// хакере" of the 2026-08-11 live run. [`Camera::focus_on`] instead parks the eye
    /// [`Camera::FOCUS_DISTANCE`] (the original's own `11.0`) away along the CURRENT heading.
    ///
    /// `seconds == 0.0` arrives at once, for the capture hooks that have no frame loop to advance a
    /// flight with. ⛔ Наведение на ТЕЛО идёт не сюда, а в [`Self::center_camera_on_body`] — точка
    /// тела поднимается на метр, точка скрипта нет.
    pub(in crate::level::scene) fn center_camera_on_over(
        &mut self,
        position: [f32; 3],
        seconds: f32,
    ) {
        let target = glam::Vec3::from_array(position);
        let direction = self.focus_direction_for(target);
        self.camera.focus_on(target, direction, seconds);
        // CRITICAL FIX: a pose change outside `Self::tick`'s own before/after compare --
        // see `Self::cursor_pick_dirty`'s own doc for the full list of invalidation sites.
        self.cursor_pick_dirty = true;
    }

    /// M8 (camera block, A3): which way the camera should look at `target` — this scene's wiring
    /// of [`crate::logic::camera_focus::choose_focus_direction`], the original's `sub_4939E0`.
    ///
    /// The search itself is pure and lives in `logic/`; what this supplies is the one thing it
    /// cannot know, the clearance measurement ([`Self::focus_clearance`]).
    ///
    /// With no world trace loaded there is nothing to be blocked BY, so every candidate ties and the
    /// search keeps the side the camera is already on — the same answer the old
    /// keep-the-current-heading code gave, and the reason a trace-less test level does not suddenly
    /// swing its camera.
    pub(in crate::level::scene) fn focus_direction_for(&self, target: glam::Vec3) -> glam::Vec3 {
        let eye = self.camera.position();
        camera_focus::choose_focus_direction(eye, target, |candidate| {
            self.focus_clearance(target, candidate)
        })
    }

    /// L7-в: "how far does a ray from `target` toward `candidate` travel before the level stops
    /// it" — the clearance `sub_4939E0` scores each of its sixteen candidates by, and the single
    /// place this scene measures it (the focus search itself and
    /// [`Self::debug_focus_clearances`] must not answer the question two different ways).
    ///
    /// Traced against [`Self::camera_trace`], NOT [`Self::world_trace`]: the original runs this one
    /// with tracer mask `4`, which skips the roof cap and nothing else, while the cursor's `103` and
    /// the halo's `23` also drop transparent and `nonsolid` geometry
    /// ([`camera_clearance_geometry`] carries the disassembly).
    ///
    /// The original measures in TWO worlds, not one: the level's own faces (`PoLGameLevel` vtable
    /// slot 13 -> `sub_424530`) and, separately, every entity in the level's object list
    /// (`sub_433960`), keeping whichever hit is NEARER. This port has no second world to trace --
    /// its placed objects are ordinary [`Floor::Unassigned`] draws and are therefore already in
    /// `camera_trace`'s own triangles — so the min is taken for it by the single cast. What is
    /// genuinely absent is a hit on a CHARACTER, which the original's object list carries and this
    /// trace does not; recorded in `oracle/KNOWN_DIVERGENCES.md`.
    ///
    /// ⚠️ The `0.01`-step walk wrapped around `sub_433960` (`0x493E0F`..`0x493F85`) is deliberately
    /// NOT reproduced, and the reason is that it cannot change the answer: each pass measures its
    /// hit from the FIXED target (`0x493E30 subss xmm2, [esi]`, `esi = a2`) and combines it with
    /// `cmovbe`, i.e. a MINIMUM, while the walk restarts each pass past the previous hit and so can
    /// only report GREATER distances. The first hit therefore wins every time, and the walk's `0.75`
    /// exit (`0x493EFB comiss xmm0, [0x689A28]`) only decides when to stop looking. The earlier
    /// reading of this function — that the walk is what separates candidates the level trace scores
    /// identically — was wrong; `docs/audit/recon-l7-scene-start-camera-side.md` §5в has the whole
    /// correction.
    /// ⚠️ The ray is NOT capped at [`camera_focus::UNOBSTRUCTED_DISTANCE`], which an earlier
    /// revision did on the theory that "anything past 150 already scores as unobstructed". It does
    /// not: `150.0` is what the original substitutes when NOTHING was hit at all, while a hit at
    /// `300` scores `300` and beats it. The original's own limit is `1.0e10` --
    /// `[ДИЗ] sub_424530: if (*a4 == -1.0) a4 = 0x501502F9`, and `sub_4939E0` always passes the
    /// `-1.0` sentinel (`0x493CB0 mov [ebp-0x38], 0xBF800000`). Capping at `150` collapsed every
    /// far hit onto the same score and manufactured ties the level does not have.
    pub(in crate::level::scene) fn focus_clearance(
        &self,
        target: glam::Vec3,
        candidate: glam::Vec3,
    ) -> Option<f32> {
        self.camera_trace
            .cast(
                target.to_array(),
                candidate.to_array(),
                camera_focus::TRACE_LIMIT,
            )
            .map(|hit| hit.distance)
    }

    /// The level's horizontal extent for [`Camera::clamp_to_level`], computed from
    /// [`Self::grid`]'s hex centres on first use and cached in [`Self::grid_world_extent`].
    ///
    /// Hex CENTRES, not a padded box: the original bounds the point 15 units ahead of the eye by the
    /// grid's own integer dimensions, and a centre-derived box is the closest thing this port's
    /// parsed grid offers to those. Half a hex of slack either way is far below the 15-unit probe
    /// distance that dominates the clamp.
    pub(in crate::level::scene) fn level_world_extent(&mut self) -> Option<[f32; 4]> {
        if let Some(extent) = self.grid_world_extent {
            return Some(extent);
        }
        let grid = self.grid.as_ref()?;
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

    /// Блок E: the FIRST frame of the camera riding a watched activity — the `LookAt` issued as
    /// the activity is built, plus the [`EntityTake`] that keeps re-issuing it
    /// ([`Self::advance_camera_take`]).
    ///
    /// ≙ `CameramanImp` slot 3 (`sub_52AB50`), which does not move the camera at all: it BUILDS
    /// `AIUtilsDetail::EntityTake{period 0.2, target = body}` and hands it to the activity. What
    /// the camera then does is the take's own tick (`sub_52AA30`) — see
    /// [`crate::logic::camera_take`] for the whole chain and its disassembly.
    ///
    /// So does the SHOT path — slot 7 (`sub_52AD60`) builds the SAME take
    /// (`sub_524C30(new, watched, 0)`) on the watched body and hands it to the `ShootActivity`
    /// (`sub_5BBA80`, field `+16`). Only the DECISION differs
    /// ([`Self::shot_camera_watched`]); the object and its ride are shared, which is why both
    /// callers come here.
    ///
    /// 🔴 **This replaces a doc comment that was wrong in two ways, both corrected 2026-08-13:**
    ///
    /// 1. It described `sub_5B8B80` — `ShockBehaviour`'s slot 2 ([ДАН] `vtables.tsv`:
    ///    `ShockBehaviour 0x697D78 slot 2`), i.e. a body's reaction to being hit, where the
    ///    `LookAt` really IS latched to fire once ([ДИЗ] `0x5B8BBD mov byte [esi+9], 0`) — and
    ///    generalized that latch to the whole tactical camera. It does not generalize: shock is one
    ///    behaviour, and the walk/turn/shot activities get an `EntityTake` instead.
    /// 2. It read `shows_move_of` as `sub_52AB50`. The "may this be watched" question is
    ///    `sub_5284D0`'s, the camera-options mask ([`crate::logic::hidden_movement::CameraMask`]);
    ///    `sub_52AB50` is what ASKS it and then returns either a take or `nullptr`.
    ///
    /// The aim point is the body's position **plus one metre of `z`** ([`EntityTake::focus_point`],
    /// `sub_530660`) — the same point the take will keep aiming at, computed in one place so the
    /// first frame cannot disagree with the rest.
    pub(in crate::level::scene) fn look_at_shown_activity(&mut self, index: usize) {
        let Some(position) = self.try_body(index).map(|placement| placement.position) else {
            return;
        };
        // `sub_52AB50` builds the take BEFORE anything is aimed anywhere; the aim below is the
        // take's own first period, issued by hand because this port arms the timer at `now +
        // period` rather than at the original's `next_at = 0` (see `camera_take`'s module doc).
        self.camera_take = Some(EntityTake::new(index, self.clock_seconds));
        // `PLAN.md` A5 ≙ `CameraDeviceImp` slot 3 (`sub_54F3C0`) with a non-zero argument: drop the
        // hidden-movement curtain at once, so there is something to see the take ride.
        self.forms.set_camera_take(true);
        self.center_camera_on_body(position);
    }

    /// Блок E: one frame of `AIUtilsDetail::EntityTake::Update` (`sub_52AA30`) — the camera
    /// RIDING the acting body instead of turning to it once.
    ///
    /// Every 0.2 s of level clock, while the activity that built the take is still running, the
    /// take re-issues `EntityFocus{0.2}.visit(body)` (`sub_530660`) = `CameraDevice::LookAt(body
    /// position + (0,0,1), 0.2)` = `Cameraman::MoveTo` (`sub_494300`). Because the period equals
    /// the tween's own duration, the flights overlap end to end and the camera travels continuously
    /// — [`Camera::fly_to`] keys each new flight at the pose the camera has right now, so a
    /// replacement never snaps back (there is a test for exactly this in `tests/camera.rs`).
    ///
    /// Called from [`GpuScene::tick`] AFTER the three activity ticks, so the position it aims at is
    /// this frame's, not last frame's — and so a take whose activity ended this frame is dropped
    /// rather than firing once more at a body that has stopped.
    ///
    /// ⚠️ The port's own consequence, worth stating: a walking body's live position lives on
    /// [`ActiveMovement::body`] and is only written back into its [`PopulationPlacement`] when the
    /// walk ENDS ([`Self::advance_active_movement`]), so the mid-walk aim point has to come from
    /// the mover, not from the placement. Aiming at the placement would leave the camera parked on
    /// the body's starting hex for the whole walk — which is the very defect this block exists to
    /// remove.
    pub(in crate::level::scene) fn advance_camera_take(&mut self) {
        let Some(target) = self.camera_take.map(EntityTake::target) else {
            return;
        };
        let Some(position) = self.followed_body_position(target) else {
            // The activity is over: `CameramanImp`'s take dies with the activity that owns it.
            self.camera_take = None;
            // ≙ `sub_54F3C0` with a ZERO argument: the curtain is armed to come back, but the
            // timer is deliberately NOT re-armed, so the world stays visible for the rest of the
            // current three-second period. That trailing window is the original's behaviour.
            self.forms.set_camera_take(false);
            return;
        };
        let now = self.clock_seconds;
        if !self.camera_take.is_some_and(|take| take.due(now)) {
            return;
        }
        if let Some(take) = self.camera_take.as_mut() {
            take.arm(now);
        }
        // Живой баг 29.09 (катсцена без актёров): кинокамера ПОКАЗЫВАЕТ цель — значит отряд
        // её «увидел» (у оригинала в занавесе матрицу видимости кормит и сцена). Помечаем
        // цель take'а увиденной, чтобы враждебные тела не гасились туманом ни под занавесом,
        // ни сразу после него.
        if self.is_hostile_to_player(target) {
            self.ever_seen_hostiles.insert(target);
        }
        self.center_camera_on_body(position);
    }

    /// Where `body` is RIGHT NOW, if a watched activity of its own is still running — the position
    /// [`Self::advance_camera_take`] aims at, and `None` as soon as there is nothing left to watch.
    ///
    /// The three activities are asked in the order they are ticked. A walk answers from
    /// [`crate::logic::movement::MovingBody::position`] (the live one); a turn and a shot leave the
    /// body where it stands, so the placement is its live position for them.
    #[must_use]
    pub(in crate::level::scene) fn followed_body_position(&self, body: usize) -> Option<[f32; 3]> {
        let standing = || self.try_body(body).map(|placement| placement.position);
        if let Some(active) = self.active_movements.iter().find(|a| a.index == body) {
            if active.camera_follows {
                return Some(active.body.position().to_array());
            }
        }
        if let Some(rotation) = self.active_rotation.as_ref() {
            if rotation.index == body && rotation.camera_follows {
                return standing();
            }
        }
        if let Some(shot) = self.active_shot.as_ref() {
            // Выстрел едет за WATCHED (обычно цель), не за стрелком -- слот 7.
            if shot.watched == Some(body) {
                return standing();
            }
        }
        None
    }

    /// Блок E, and **a port decision rather than a reproduction**: the player took the camera, so
    /// the follow lets go of it until the next activity.
    ///
    /// Every manual camera control cancels the flight in progress ([`Camera::cancel_flight`]).
    /// Without this, [`Self::advance_camera_take`] would hand the camera straight back 0.2 s later
    /// and the player could not look away from a walking body at all. What the ORIGINAL does with
    /// the mouse during a watched activity is not disassembled — only the gate that decides whether
    /// to watch at all is (`sub_5284D0`). Recorded in `oracle/KNOWN_DIVERGENCES.md`.
    pub(in crate::level::scene) fn suspend_camera_take(&mut self) {
        if let Some(take) = self.camera_take.as_mut() {
            take.suspend();
        }
    }

    /// Блок F-c ≙ `0x40320E–0x4032F5`, ветка режима `2` (`PersonBoneCameraStrategy`) внутри
    /// `sub_402CF0` — ЕДИНСТВЕННОЕ, что мышь делает в виде от бойца.
    ///
    /// Три булевы проверки подряд ([ДИЗ] `0x403204`, `0x40320E`, `0x403218`): одна кнопка обязана
    /// быть зажата, две другие — отпущены. Дальше два независимых `if`, каждый со своим флагом
    /// команды: горизонтальная дельта идёт флагом `0x12` (18) в `sub_4B8460` (поворот),
    /// вертикальная — флагом `0x11` (17) в `sub_4B8410` (наклон). Флаги `33`/`34` (орбита) режим
    /// `2` не читает вовсе, зума у него нет.
    ///
    /// Дельта нормализуется РАЗМЕРОМ ОКНА и множится на `game.camera_speed` (`[0x6F1008]`) —
    /// **ни `dt`, ни `1/30`, ни сглаживания в оригинале нет**.
    ///
    /// ⚠️ **Чувствительность поэтому зависит от разрешения**: проход мышью на всю ось даёт ровно
    /// `1.0` рад = `57.30°` при любом размере окна. Воспроизводится как есть; постоянная
    /// чувствительность была бы осознанным расхождением, а не починкой.
    ///
    /// ⚠️ Курсор НЕ захватывается: [ДАН] `ClipCursor` и `ShowCursor` в образе отсутствуют вовсе.
    ///
    /// ⚠️ **Знак вертикали — [ВЫВ], проверять глазами.** Здесь `dy` подан как есть, то есть мышь
    /// ВНИЗ поднимает взгляд; если в живом запуске это окажется наоборот, менять знак надо ЗДЕСЬ,
    /// а не в формуле [`Camera::add_person_pitch`].
    pub(in crate::level::scene) fn drive_person_camera_input(&mut self, cursor_delta: (f32, f32)) {
        let (left_down, right_down, middle_down) = self.held_mouse_buttons;
        if !right_down || left_down || middle_down {
            return;
        }
        // HiDPI: числитель ([`Self::cursor_delta`]) и знаменатель делятся на один и тот же
        // множитель, так что «проход мышью = 1.0 рад» сохраняется в логическом холсте.
        let (width, height) = self.ui_canvas_of_frame();
        let (width, height) = (width as f32, height as f32);
        if width <= 0.0 || height <= 0.0 {
            return;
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
        if moved {
            // Та же оговорка, что у свободной камеры: игрок держит камеру сам -- см.
            // `Self::suspend_camera_take` (решение порта, а не оригинала).
            self.suspend_camera_take();
            self.cursor_pick_dirty = true;
        }
    }

    /// M8 (camera block): one frame of `kdgame.exe:sub_402CF0`, the original's ENTIRE camera
    /// input — arrows pan, `PageUp`/`PageDown` tilt, `Shift` swaps both for rotation and zoom, the
    /// cursor scrolls at the screen edge, the middle button drags the scene and the right button
    /// orbits.
    ///
    /// The table lives in [`crate::logic::camera_input`]; this is the half that needs a camera and
    /// a frame size. Commands are applied in the order the original issues them, each one seeing the
    /// camera the previous one left — that is why the original does not sum two held arrows into a
    /// single vector, and neither does this.
    ///
    /// ⚠️ `-freelook` keeps this port's own fly-around ([`Camera::update`]) instead: it is a debug
    /// mode the original has no equivalent of, and giving it the original's ground-locked panning
    /// would remove the only way to inspect geometry from an arbitrary angle.
    pub(in crate::level::scene) fn drive_camera_input(&mut self, dt_seconds: f32) {
        let cursor_delta = std::mem::replace(&mut self.cursor_delta, (0.0, 0.0));
        // `if (byte_6F1001 != 0 && ...)` at `0x402E5F` — the gate the session's screen openers
        // clear with `sub_522510(0)`. The delta above is consumed either way, exactly as the
        // original consumes the mouse state before the test.
        //
        // Блок F-c: гейт стоит ДО развилки по режиму камеры (`0x402E5F` < `0x403222`), поэтому
        // открытый экран забирает и мышь режима `2`, а не только свободную камеру. До этого блока
        // проверка режима шла первой, и режим `2` уходил из функции раньше гейта.
        if !self.screens.gates().camera_input {
            return;
        }
        // Блок F-c ≙ `0x403293`: `mode == 2` — своя развилка, у которой нет ни панорамирования,
        // ни орбиты, ни зума. Только наклон и поворот вокруг кости.
        if self.camera.attached_body().is_some() {
            self.drive_person_camera_input(cursor_delta);
            return;
        }
        if self.free_look_enabled {
            let input = self.pressed.input();
            if input != CameraInput::default() {
                // Блок E: `-freelook` is this port's own debug fly-around, but a player using it
                // is still a player holding the camera -- see `Self::suspend_camera_take`.
                self.suspend_camera_take();
            }
            self.camera.update(input, dt_seconds);
            return;
        }
        // HiDPI: и краевой скролл ([`Self::own_cursor`]), и деление дельты камеры — в
        // логическом холсте; см. парное место в [`Self::drive_person_camera_input`].
        let (width, height) = self.ui_canvas_of_frame();
        let (width, height) = (width as f32, height as f32);
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        // ⛔ Здесь стоял `self.cursor_screen.unwrap_or((width * 0.5, height * 0.5))` — и это была
        // ВТОРАЯ половина дефекта «краевой скролл не ловится»: пока позиции не было, каждый кадр
        // подставлялась середина экрана, то есть скролл активно ГАСИЛСЯ. Теперь позиция есть
        // всегда: [`Self::own_cursor`] сеет её центром кадра ОДИН раз ([ДИЗ] `sub_4AD640` на
        // `0x46AE79`), а дальше её двигают счётчики устройства и зажим `[-1, W] × [-1, H]`.
        // `None` тут недостижим: кадр уже проверен на ненулевой размер строкой выше, а это и есть
        // единственное условие посева.
        let Some(cursor) = self.own_cursor() else {
            return;
        };
        let mouse = camera_input::CameraMouse {
            dx_fraction: cursor_delta.0 / width,
            dy_fraction: cursor_delta.1 / height,
            cursor,
            middle_down: self.held_mouse_buttons.2,
            orbit_down: self.held_mouse_buttons.1,
            zoom_drag_down: self.held_mouse_buttons.0,
        };
        let commands = camera_input::camera_commands(
            self.pressed.camera_keys(),
            mouse,
            (width, height),
            dt_seconds,
            self.camera.camera_speed(),
        );
        // Блок E: the player is driving the camera this frame, so the follow lets go of it
        // (`Self::suspend_camera_take`, and it is a port decision, not the original's).
        if !commands.is_empty() {
            self.suspend_camera_take();
        }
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

    /// M8 (camera block, A4/A5): one frame of the two things the original does to the camera after
    /// the player is finished moving it — re-aim the orbit at whatever the view is pointing at
    /// (`sub_4C56C0`, through [`Camera::aim_orbit_at`]) and pull the view back inside the level
    /// (`sub_4C5C40`, through [`Camera::clamp_to_level`]).
    ///
    /// `true` when the camera ended up somewhere else than it started, so the caller can invalidate
    /// the cursor pick.
    ///
    /// Order matters and matches the original's: the clamp runs at the END of the camera's own input
    /// function, after everything that could have moved it.
    pub(in crate::level::scene) fn settle_camera(&mut self) -> bool {
        // M8 (A): neither of these two belongs to the bone camera. `sub_4C56C0` re-aims the ORBIT
        // pivot and `sub_4C5C40` pulls the ORBIT back inside the level; mode `2` has no orbit at
        // all -- its whole pose comes from `sub_4B84E0`.
        if self.camera.attached_body().is_some() {
            return false;
        }
        let before = self.camera.pose();
        if let Some(distance) = self.distance_to_view_target() {
            self.camera.aim_orbit_at(distance);
        }
        if let Some([min_x, min_y, max_x, max_y]) = self.level_world_extent() {
            self.camera.clamp_to_level(min_x, min_y, max_x, max_y);
        }
        self.camera.pose() != before
    }

    /// How far ahead the thing the camera is looking AT actually is — the measurement
    /// [`Camera::aim_orbit_at`] wants, traced along the view with the same world trace the cursor
    /// picker uses. `None` when the view hits nothing at all (looking at the sky), which leaves the
    /// orbit distance alone rather than inventing a pivot.
    pub(in crate::level::scene) fn distance_to_view_target(&self) -> Option<f32> {
        self.world_trace
            .cast(
                self.camera.position().to_array(),
                self.camera.forward().to_array(),
                Camera::MAX_ORBIT_DISTANCE,
            )
            .map(|hit| hit.distance)
    }
}
