//! Отладочные доступы: бой, броски, разрушения, взлом.

use crate::level::scene::*;

impl GameScene {
    /// Шов: модели лежащих предметов, нарисованные ЭТИМ кадром. Строит ТОТ ЖЕ список, что уходит в рендер (`Self::scattered_item_frame`), приёмом «шов строит кадр», как [`Self::debug_interface_picture_keys`]: проверка мерит нарисованный слой, а не реестр.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_scattered_items(&mut self) -> Vec<crate::level::gpu::ScatteredItemDraw> {
        self.scattered_item_frame().1
    }

    /// Тот же кадр целиком — виды вместе со списком, как их принимает [`super::gpu::GpuLevel::set_scattered_items`](crate::level::gpu::GpuLevel::set_scattered_items). Оффскрин-прогон проверяет им всю цепочку до нарисованного кадра ([`super::gpu::GpuLevel::scattered_item_stats`](crate::level::gpu::GpuLevel::scattered_item_stats)).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_scattered_frame(
        &mut self,
    ) -> (
        Vec<std::sync::Arc<crate::level::gpu::ScatteredItemKind>>,
        Vec<crate::level::gpu::ScatteredItemDraw>,
    ) {
        self.scattered_item_frame()
    }

    /// Шов: номера тел в том порядке, в каком панель рисует свои строки. Отдаёт тот же `Self::squad_panel_order`, что индексирует цифровой ряд: тест обязан уметь спросить «кто ПЕРВАЯ строка» и сравнить с тем, кого выделила клавиша `1`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_hud_monitor_bodies(&self) -> Vec<usize> {
        self.squad_panel_order()
    }

    /// Шов: кого сейчас спрашивают окном «Взять %s в команду?», если оно поднято; `None` — окна нет.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_recruit_question(&self) -> Option<&str> {
        self.questions
            .recruit
            .as_ref()
            .map(|pending| pending.sys_id.as_str())
    }

    /// Шов: кого сейчас спрашивают окном «уволить %s?» (`Questions::dismiss`), если оно поднято; `None` — окна нет.
    /// Шов: висит ли окно «удалить имплант?» (YOLO), и чьё тело спрашивают.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_implant_question(&self) -> Option<usize> {
        self.questions.implant.as_ref().map(|pending| pending.body)
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_dismiss_question(&self) -> Option<&str> {
        self.questions
            .dismiss
            .as_ref()
            .map(|pending| pending.sys_id.as_str())
    }

    /// Шов: картинки интерфейса по убыванию занимаемых байт ([`crate::level::ui::UiResources::picture_weights`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_interface_picture_weights(&self) -> Vec<(String, usize)> {
        self.ui.resources.picture_weights()
    }

    /// Шов: сколько памяти занимает интерфейс уровня ([`crate::level::ui::UiResources::footprint`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_interface_footprint(&self) -> crate::level::ui::UiFootprint {
        self.ui.resources.footprint()
    }

    /// Шов: размер в ЛОГИЧЕСКИХ пикселях раскладки (у HD-текстуры — размер оригинала) загруженной картинки интерфейса, или `None`, если в ресурсах под этим логическим именем её нет. Размер, а не голый `bool`: `Self::ensure_picture` вставляет прозрачную заглушку `1×1` на путь, который НЕ удалось загрузить, поэтому «есть запись» и «картинка действительно открылась» — разные вопросы, и проверка первого прошла бы на отсутствующем файле.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_picture_size(&self, logical: &str) -> Option<(u32, u32)> {
        self.ui
            .resources
            .picture(logical)
            .map(|image| (image.logical_width(), image.logical_height()))
    }

    /// Шов: реплики очереди отряда в порядке запуска ([`crate::logic::sound::SoundBridge::voice_log`]). Проверять их иначе нечем: на безголовой машине звука нет, а слухом порядок ловит только владелец.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_voice_log(&self) -> &[String] {
        self.audio.sound.voice_log()
    }

    /// Шов полигона: последние позиционные звуки (`группа/вариант`) в порядке запуска ([`crate::logic::sound::SoundBridge::emit_log`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_emit_log(&self) -> &[String] {
        self.audio.sound.emit_log()
    }

    /// Шов полигона: сколько позиционных звуков запрошено с начала жизни сцены — разность двух чтений говорит, сколько хвостовых строк [`Self::debug_emit_log`] принёс выстрел (журнал ограничен по длине).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_emit_requests(&self) -> u32 {
        self.audio.sound.emit_requests()
    }

    /// Шов: UI-cue (`logic_sounds.txt`) в порядке эмитирования ([`crate::logic::sound::SoundBridge::ui_log`]) — перетаскивание, отказ покупки, продажа, levelup, журнал. Тот же договор, что у [`Self::debug_voice_log`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_ui_cue_log(&self) -> &[String] {
        self.audio.sound.ui_log()
    }

    /// Шов: довести `CombatInFlight::shot` до конца прямо сейчас, перепрыгивая часами уровня к каждому дедлайну анимации вместо ожидания настоящих кадров. У безголового теста нет цикла кадров, а выстрел больше не кончается внутри `Self::fire_between`. Цикл ограничен, а не `while`: машина, которая не может кончить, роняет тест, а не вешает его. Возвращает КАЖДЫЙ запрос клипа, сделанный выстрелом, по порядку — те же пары `(index, action)`, что [`Self::take_shot_action`] отдаёт рендеру покадрово: безоконному тесту иначе не увидеть то, ради чего всё это.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_finish_shot(&mut self) -> Vec<(usize, Action)> {
        let dt = 1.0 / 30.0;
        let mut played = Vec::new();
        for _ in 0..4096 {
            let Some(shot) = self.inflight.shot.as_ref() else {
                break;
            };
            let deadline = shot.activity.deadline();
            self.world.clock_seconds = self.world.clock_seconds.max(deadline) + dt;
            self.advance_active_shot(dt);
            // Возврат — прежняя пара `(index, action)`: вариант клипа остаётся внутри заказа, тестам важен КОД анимации.
            if let Some((index, action, _clip)) = self.take_shot_action() {
                played.push((index, action));
            }
        }
        played
    }

    /// Шов: один кадр выстрела — часы на `dt` вперёд, шаг активности и тик эффектов. Нужен съёмке ПОЛЁТА снаряда: [`Self::debug_finish_shot`] перепрыгивает полёт целиком. Часы идут и после конца выстрела: хвост и взрыв живут дольше него. `true` — выстрел ещё идёт.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_step_shot(&mut self, dt: f32) -> bool {
        self.world.clock_seconds += dt;
        if self.inflight.shot.is_some() {
            self.advance_active_shot(dt);
            self.take_shot_action();
        }
        self.audio.effects.tick(self.world.clock_seconds);
        self.inflight.shot.is_some()
    }

    /// Шов: погасить все живые событийные эффекты — эталонный кадр «то же без эффектов» для съёмки.
    #[cfg(any(test, feature = "internals"))]
    pub fn debug_clear_effects(&mut self) {
        self.audio.effects.clear();
    }

    /// Шов: погасить живые событийные эффекты, кроме летящих моделей-трассеров — эталонный кадр «тот же полёт без спрайтов»: снаряд гранатомёта летит моделью, и сравнение цвета ДЫМА не должно мерить её.
    #[cfg(any(test, feature = "internals"))]
    pub fn debug_clear_effects_keep_models(&mut self) {
        self.audio.effects.retain_models();
    }

    /// Шов: довести каждый `ActiveThrow` до ДЕТОНАЦИИ, перепрыгивая часами уровня через каждый дедлайн анимации и каждую длительность полёта, как настоящий цикл кадров (близнец [`Self::debug_finish_shot`]). Возвращает каждый запрос клипа, сделанный бросками — пары `(index, action)`, которые [`Self::take_throw_action`] отдаёт рендеру. Цикл ограничен: бросок, который не может кончить, роняет тест.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_finish_throw(&mut self) -> Vec<(usize, Action)> {
        let dt = 1.0 / 30.0;
        let mut played = Vec::new();
        for _ in 0..4096 {
            if self.inflight.throws.is_empty() {
                break;
            }
            let next = self
                .inflight
                .throws
                .iter()
                .map(|throw| {
                    throw
                        .detonate_at
                        .unwrap_or_else(|| throw.activity.deadline())
                })
                .fold(self.world.clock_seconds, f32::max);
            self.world.clock_seconds = next + dt;
            self.advance_active_throw(dt);
            // Тот же срез, что у [`Self::debug_finish_shot`]: наружу пара, вариант внутри заказа.
            if let Some((index, action, _clip)) = self.take_throw_action() {
                played.push((index, action));
            }
        }
        played
    }

    /// Шов: летит ли граната сейчас и где её детонация.
    #[must_use]
    #[cfg(test)]
    pub fn debug_active_throw(&self) -> Option<(usize, f32)> {
        self.inflight
            .throws
            .first()
            .map(|throw| (throw.thrower, throw.detonate_at.unwrap_or(f32::MAX)))
    }

    /// Шов: где рвалась последняя граната (см. `CombatInFlight::last_blast`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_last_blast_point(&self) -> Option<[f32; 3]> {
        self.inflight.last_blast
    }

    /// Шов: дистанция, по которой посчитан разброс последнего броска гранаты.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_last_throw_distance(&self) -> Option<f32> {
        self.inflight.last_throw_distance
    }

    /// Шов: сколько раз подбор отклонения промаха (`sub_5BDF90`) крутил жребий направления: очередь из N промахов насчитывает N подборов.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_scatter_picks(&self) -> usize {
        self.inflight.scatter_picks
    }

    /// Полилиния полёта последней гранаты.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_last_flight(&self) -> Option<&crate::logic::grenade::Flight> {
        self.inflight.last_flight.as_ref()
    }

    /// Шов: сколько клипов разрешила ячейка `(стойка, класс, действие)` тела `body`. Нужен, чтобы тест отличал «порт ни разу не спросил анимацию выстрела» от «в шипнутых данных нет анимации выстрела для этого тела» — единственное различие, которое велено не угадывать.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_action_clip_count(&self, body: usize, action: Action) -> usize {
        let Some(pools) = self.body_pools(body) else {
            return self.machine_cell(body, action).len();
        };
        let stance = self
            .try_body(body)
            .map_or(movepoints::Stance::SimpleStand, |placement| {
                placement.stance
            });
        let block = pools.for_stance(stance);
        match action {
            Action::Shoot => block.shoot.len(),
            Action::ShootRecoil => block.shoot_recoil.len(),
            Action::Walk => block.walk.len(),
            Action::Run => block.run.len(),
            Action::Turn => block.turn.len(),
            Action::Lazy => block.lazy.len(),
            _ => block.stay.len(),
        }
    }

    /// Шов: играет ли выстрел прямо сейчас.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_shot_playing(&self) -> bool {
        self.inflight.shot.is_some()
    }

    /// Шов: точка вылета пули тела с оружием в руках ([`Self::bullet_muzzle`]); `None` — тела или оружия нет.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_bullet_muzzle(&self, shooter: usize) -> Option<[f32; 3]> {
        let (weapon, _) = Self::body_weapon(self.try_body(shooter)?, &self.level.item_tables)?;
        Some(self.bullet_muzzle(shooter, weapon.barrel).to_array())
    }

    /// Шов: точка вспышки выстрела тела ([`Self::flash_muzzle`]) и мировая точка нужной кости `bone` этого тела ([`Self::shot_bone_world`], начало кости). Тест сверяет вспышку машины со второй костью её строки `vehicle.txt`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    /// Флаг костей дула не меняется: пуля и вспышка разыгрываются на копии сцены-состояния флага.
    pub fn debug_flash_muzzle(&self, shooter: usize) -> [f32; 3] {
        let saved = self.inflight.muzzle_cycles.borrow().clone();
        let bullet = self.fire_bullet_muzzle(shooter, None);
        let flash = self.flash_muzzle(shooter, bullet).to_array();
        *self.inflight.muzzle_cycles.borrow_mut() = saved;
        flash
    }

    /// Шов: флаг костей дула машины (`Vehicle+0x3E0`): `true` — следующей ответит `Bone two`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_muzzle_flag(&self, shooter: usize) -> bool {
        self.muzzle_cycle(shooter).0
    }

    /// Шов: разрушить объект по имени тем же путём, что пуля и взрыв ([`Self::destroy_object`]); `false` — имени нет или оно уже разрушено.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_destroy_object(&mut self, name: &str) -> bool {
        self.destroy_object(name, "script", None).is_some()
    }

    /// Шов: поставить флаг костей дула машины (`Vehicle+0x3E0`) — состояние, которое у живой машины копится всей историей её вызовов слота 5 (нечётное число вызовов за скрытый залп оставляет `Bone two`).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_set_muzzle_flag(&mut self, shooter: usize, bone_two: bool) {
        self.inflight
            .muzzle_cycles
            .borrow_mut()
            .insert(shooter, crate::logic::vehicle_muzzle::MuzzleCycle(bone_two));
    }

    /// Шов: начало кости `bone` в мире у нарисованного тела `body` (`None` — тела не нарисовано или кости нет).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_bone_origin(&self, body: usize, bone: &str) -> Option<[f32; 3]> {
        self.shot_bone_world(body, bone)
            .map(|world| world.transform_point3(glam::Vec3::ZERO).to_array())
    }

    /// Шов: точки прицеливания тела-цели по порядку костей `shot_bone` ([`Self::aim_candidates`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_aim_candidates(&self, target: usize) -> Vec<[f32; 3]> {
        self.aim_candidates(target)
            .into_iter()
            .map(|point| point.to_array())
            .collect()
    }

    /// Шов: стреляет ровно так, как клавиша.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_fire_at_cursor(&mut self) -> bool {
        self.fire_at_cursor()
    }

    /// Шов: начать НАСТОЯЩИЙ выстрел одного тела по другому (`Self::fire_between`) — та же дверь, в которую заходят и клавиша, и ИИ, без выделения, курсора и подбора цели. По той же причине, что [`Self::debug_kill_body`]: проверке, которой нужен ДЛИННЫЙ клип на настоящих кадрах (`Shoot`/`ShootRecoil` — единственные такие у порта), иначе пришлось бы воспроизводить весь путь наведения, а он к делу не относится.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_fire_between(&mut self, shooter: usize, target: usize) -> bool {
        self.fire_between(shooter, target)
    }

    /// Шов: выстрел В ТОЧКУ (`Self::shoot_at_point` ≙ `sub_5B71F0`): «исход 4» (пуля ловится мешом объекта) проверяется именно на нём — точка за стеклом, тело не нужно.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_shoot_at_point(&mut self, shooter: usize, aim: [f32; 3]) -> bool {
        self.shoot_at_point(shooter, aim)
    }

    /// Шов: подвинуть часы сцены на `dt` и сделать ОДИН шаг полёта осколков/обломков (`Self::advance_destruction` ≙ `sub_4D1570`/`sub_4EF230`) — то, что [`Self::tick`] делает каждый кадр, для тестов без окна.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_advance_destruction(&mut self, dt: f32) {
        self.world.clock_seconds += dt;
        self.advance_destruction(dt);
    }

    /// Шов: волна обломков ctor `sub_4EE760` по СВОИМ aabb/hitpoint, без разрушения объекта — точечные проверки формул масштаба/скоростей/углов и расхода RNG за обломок.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_spawn_debris_flight(
        &mut self,
        crush: objects::CrushType,
        at: [f32; 3],
        aabb: ([f32; 3], [f32; 3]),
        hitpoint: Option<[f32; 3]>,
    ) -> usize {
        self.spawn_debris_flight(crush, at, Some(aabb), hitpoint, "debris_test")
    }

    /// Шов: сколько осколков стекла живо и их кадровые матрицы — движение меряется по трансляции матрицы (сама геометрия — в дроу слепка).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_shard_pushes(&self) -> Vec<(usize, [f32; 16])> {
        self.shard_pushes()
    }

    /// Шов: на что нацелен идущий сейчас выстрел. «Выстрел был» и «выстрел В ТОЧКУ был» — разные утверждения, и только второе добавляет `sub_5B71F0`; турновый тест иначе снаружи их не различит.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_shot_target(&self) -> Option<ShootTarget> {
        self.inflight.shot.as_ref().map(|shot| shot.activity.target)
    }

    /// Шов: КТО стреляет прямо сейчас. Отдельно от [`Self::debug_shot_playing`]: проверка про переиспользованный номер спрашивает «чей это выстрел», а не «идёт ли выстрел» — пока стрелок держался номером, остаток очереди на освободившемся слоте уезжал новому жильцу, и «выстрел идёт» был бы зелёным и до правки (см. `Self::forget_body_number`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_shot_shooter(&self) -> Option<usize> {
        self.inflight
            .shot
            .as_ref()
            .map(|shot| shot.activity.shooter)
    }

    /// Шов: поджечь землю в точке — тот же вызов, что делает [`Self::detonate_grenade`] для огненного слота взрыва. Возвращает, сколько клиньев зажглось (0 — точка мимо сетки или диск без клиньев).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_ignite_ground(&mut self, at: [f32; 3], radius: f32, amount: f32) -> usize {
        let ground = self.ground_z_at(at);
        let clock = self.world.clock_seconds;
        let Self {
            audio:
                AudioOut {
                    effects,
                    effect_table,
                    ..
                },
            world: World {
                sealed_grid, rng, ..
            },
            ..
        } = self;
        let Some(grid) = sealed_grid.as_deref() else {
            return 0;
        };
        effects.ignite_ground(effect_table, grid, at, ground, clock, radius, amount, rng)
    }

    /// Шов: взрыв в точке без броска — тот же `detonate_blast`, что у гранаты и снаряда; три записи `(вид, очки)` задаёт тест.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_detonate_blast(
        &mut self,
        thrower: usize,
        point: [f32; 3],
        radius: f32,
        damage: [(i32, f32); 3],
    ) {
        let blast = crate::logic::explosion::Blast {
            point,
            radius,
            damage,
        };
        self.detonate_blast(thrower, &blast, "", "test", None);
    }

    /// Шов: поставить щит без броска — запись пула и эффект, как после прилёта ([`Self::place_shield`]).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_place_shield(&mut self, at: [f32; 3], turns: i32, radius: f32, effect: &str) {
        self.place_shield(
            at,
            &ShieldCharge {
                turns,
                radius,
                effect: effect.to_owned(),
            },
        );
    }

    /// Шов: положить камеру без броска ([`Self::place_camera`]).
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_place_camera(
        &mut self,
        at: [f32; 3],
        turns: i32,
        range: f32,
        effect: &str,
        team: &str,
    ) {
        self.place_camera(
            at,
            &ShieldCharge {
                turns,
                radius: range,
                effect: effect.to_owned(),
            },
            team,
        );
    }

    /// Шов: клетки, горящие прямо сейчас — [`EffectManager::burning_cells`] (поле `cell+0x2C` оригинала).
    #[must_use]
    #[cfg(test)]
    pub fn debug_burning_cells(&self) -> Vec<usize> {
        self.audio.effects.burning_cells()
    }

    /// Шов: величина огня на клетке — [`EffectManager::fire_amount_at`] (`cell+0x2C` → RiskSiteImp+4).
    #[must_use]
    #[cfg(test)]
    pub fn debug_fire_amount_at(&self, hex: usize) -> Option<f32> {
        self.audio.effects.fire_amount_at(hex)
    }

    /// Шов: сколько клиньев огня живо — [`EffectManager::ground_fire_count`] (число RiskSite'ов).
    #[must_use]
    #[cfg(test)]
    pub fn debug_ground_fire_count(&self) -> usize {
        self.audio.effects.ground_fire_count()
    }

    /// Шов: счётчик шагов тела сквозь огонь — `strategy[+88]` ([`PopulationPlacement::fire_steps`]).
    #[must_use]
    #[cfg(test)]
    pub fn debug_fire_steps(&self, index: usize) -> u32 {
        self.try_body(index)
            .map_or(0, |placement| placement.fire_steps)
    }

    /// Шов: имена ЖИВЫХ систем событийных эффектов в порядке порождения — тем проверяется «выстрел перестал быть немым» (гейт на логике менеджера зелен и тогда, когда `apply_bullet_arrival` его не зовёт).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_effect_systems(&self) -> Vec<&str> {
        self.audio.effects.live_systems()
    }

    /// Сыграть систему по имени в точке — тем же путём, которым идёт ВЗРЫВ (`Self::play_explosion_effect`, с посадкой на землю и Ground-набором id). Нужен капчуру: у него нет ни клика, ни очереди активностей, а показать эффект глазами надо.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_play_effect(&mut self, system: &str, at: [f32; 3]) {
        self.play_explosion_effect(system, at);
    }

    /// Шов капчура: декали новых эффектов без проекции на геометрию — прежний плоский квад на земле.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_disable_decal_projection(&mut self) {
        self.audio.effects.clear_decal_geometry();
    }

    /// Сыграть эффект ПО КОСТИ живой цели (кровь) — тем же путём, что попадание пули ([`Self::play_body_hit_effect`]): двухточечная перегрузка без посадки на землю. Нужен капчуру эффекта ранения.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_play_body_hit_effect(&mut self, system: &str, from: [f32; 3], to: [f32; 3]) {
        self.play_body_hit_effect(system, from, to);
    }

    /// Шов: весь набор эффектов прилёта пули в живое тело (эффект патрона и кровь повреждателя) — [`Self::bullet_impact_effects`] без урона и анимации. `blood`: `0` — крови нет, `1` — два фонтана, `2` — куски.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_bullet_impact_effects(
        &mut self,
        target: usize,
        hit_point: [f32; 3],
        effect: &str,
        blood: u8,
    ) {
        let bleeding = match blood {
            0 => crate::level::scene::combat::hits::Bleeding::None,
            1 => crate::level::scene::combat::hits::Bleeding::Fountains,
            _ => crate::level::scene::combat::hits::Bleeding::Gibs,
        };
        // Стрелок — любое другое тело: у самого себя глаза оказались бы над жертвой, и луч выстрела встал бы вертикально.
        let shooter = self
            .body_numbers()
            .find(|&number| number != target)
            .unwrap_or(target);
        if let Some(impact) = self.try_body(target).map(|placement| placement.position) {
            self.bullet_impact_effects(shooter, target, hit_point, effect, impact, bleeding);
        }
    }

    /// Сыграть трассер выстрела между двумя точками — тем же путём, что пуля ([`Self::play_tracer_effect`], `sub_5BA690`); возвращает абсолютное время прилёта. Нужен капчуру ширины трассера.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_play_tracer_effect(&mut self, system: &str, from: [f32; 3], to: [f32; 3]) -> f32 {
        self.play_tracer_effect(system, from, to)
    }

    /// Снимок спрайтов живых эффектов на момент `now` — вход [`GpuLevel::set_event_effect_sprites`] для капчура, рисующего мимо [`GpuScene::render`].
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_effect_sprites(
        &self,
        now: f32,
    ) -> Vec<(String, Vec<crate::level::particles::ParticleSprite>)> {
        self.audio.effects.sprites_by_material(now)
    }

    /// Шов: габарит треугольников, которыми тело ловит пулю (`Self::bullet_posed_box`); `None` — поза ещё не нарисована (тогда цилиндр).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_bullet_posed_box(&self, index: usize) -> Option<([f32; 3], [f32; 3])> {
        self.bullet_posed_box(index)
    }

    /// Шов: где тело ПРЯМО СЕЙЧАС — публичный шов `Self::entity_world_position`. Во время ходьбы это точка на маршруте, а не клетка, с которой боец ушёл.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_body_world_position(&self, index: usize) -> Option<[f32; 3]> {
        self.entity_world_position(index)
    }

    /// Шов: спрайты кольца выделения ПРЯМО СЕЙЧАС — публичный шов `Self::selection_ring_sprites`. Нужен, чтобы тест мерил то, что видит игрок: где кольцо нарисовано, пока боец идёт.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_selection_ring_sprites(
        &self,
    ) -> Vec<(String, Vec<crate::level::particles::ParticleSprite>)> {
        self.selection_ring_sprites()
    }

    /// Кадровый тик менеджера на заданных часах — для капчура, который двигает время сам, а не через [`GpuScene::tick`].
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_tick_effects(&mut self, now: f32) {
        self.audio.effects.tick(now);
    }

    /// Шов: `throw_between` без курсора, чтобы безголовый тест мог целиться в выбранную точку.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_throw_between(&mut self, thrower_index: usize, aim: [f32; 3]) -> bool {
        self.throw_between(thrower_index, aim)
    }

    /// Шов: что последнему решённому выстрелу сказали о спине цели (см. [`CombatInFlight::last_shot_from_rear`], почему это вообще наблюдаемо).
    #[must_use]
    #[cfg(test)]
    pub fn debug_last_shot_from_rear(&self) -> Option<bool> {
        self.inflight.last_shot_from_rear
    }

    /// Шов: взведён ли липкий режим взлома — для живого HUD/лога и тестов.
    #[must_use]
    #[cfg(test)]
    pub fn debug_hack_mode(&self) -> bool {
        self.world.hack_mode
    }

    /// Шов чтения только для порта: шесть входов гейта взлома ([`Self::hack_attempt`]) наружу — parity-тест писателя имплантов сравнивает `wisdom_eff` гейта с тем, что показывает лист персонажа, НАСТОЯЩИМ чтением потребителя (`0x562040`), а не пересчётом формулы в тесте.
    #[doc(hidden)]
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn debug_hack_attempt(
        &self,
        actor: Option<usize>,
        target: Option<usize>,
    ) -> hack::HackAttempt {
        self.hack_attempt(actor, target)
    }
}
