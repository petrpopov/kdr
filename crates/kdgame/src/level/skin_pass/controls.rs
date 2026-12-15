//! Управление `SkinPass`: переопределения действий, стоек, предметов в руках и чтения поз.

use super::*;

impl SkinPass {
    #[cfg(feature = "gpu")]
    pub(crate) fn animation_rng(&self, index: usize) -> Option<(u32, u32)> {
        self.instances
            .get(index)
            .map(|instance| instance.rng.states())
    }

    /// Размер населения и суммарные число вершин и индексов по всем кускам каждого тела ([`crate::level::gpu::GpuLevel::character_stats`]). Сумма индексов ловит индексный буфер, молча усечённый до меньшего числа треугольников, чем у куска исходного `.SKIN`: по одним `vertices` это не видно — длина [`crate::model::skin_mesh::MeshPiece::uvs`] (то, что отдаёт `vertex_count`) при обрезке только СПИСКА индексов не меняется.
    #[must_use]
    pub fn stats(&self) -> (usize, usize, usize) {
        let mut vertices = 0usize;
        let mut indices = 0usize;
        for instance in &self.instances {
            for piece in &self.kinds[instance.kind].pieces {
                vertices += piece.vertex_count;
                indices += piece.index_count as usize;
            }
        }
        (self.instances.len(), vertices, indices)
    }

    /// Где тело `index` стоит ПРЯМО СЕЙЧАС — что последним положил [`Self::set_transform`] (или конструктор, если тело ещё не двигалось). Нужен `level/shadow_pass.rs`: тень проецируется на землю ПОД телом, и землю надо брать здесь, а не из слепка расстановки. `{ДИЗ}` Оригинальный `sub_43F230` (пересборка тени) каждый раз спрашивает высоту у ландшафта под текущей точкой владельца (`sub_40E580(ландшафт, точка)`), слепка времени расстановки у тени нет.
    #[must_use]
    pub fn character_position(&self, index: usize) -> Option<Vec3> {
        self.instances.get(index).map(|instance| instance.position)
    }

    /// Переопределяет жёсткое положение/курс тела `index` — те же два входа, что `Instance::create` берёт из [`SkinInstanceSetup::position`]/`facing_degrees` один раз при создании, теперь задаваемые снова для тела, которое вызывающий (механизм ходящего тела `crate::level::scene`) двигает вживую. Индекс вне диапазона — молчаливый no-op: гонка с удалением тела населением крейта не порождается (тела после загрузки не удаляются), но паниковать не должно. Меняется только ЖЁСТКОЕ размещение — состояние клипа/позы `Instance::update` (какое действие играет) нетронуто, как сказано в `crate::level::gpu::GpuLevel::set_character_transform_override`.
    pub fn set_transform(&mut self, index: usize, position: Vec3, facing_degrees: f32) {
        if let Some(instance) = self.instances.get_mut(index) {
            instance.position = position;
            instance.rotation = Quat::from_rotation_z(facing_degrees.to_radians());
            instance.object_world = attachment::object_world(position, facing_degrees);
        }
    }

    /// Просит тело `index` переключиться на `action` СЕЙЧАС (`Instance::request_action`: внешнее переключение `sub_448B40`, а не диспетчеризация [`Self::update`] по окончании клипа). Настоящий вызывающий — единственный ходок `crate::level::scene::GameScene`: ставит тело в `Action::Walk`/`Action::Run`/`Action::Turn` пока движется и возвращает в `Action::Stay` в момент остановки. Индекс вне диапазона — молчаливый no-op, как у [`Self::set_transform`]. Вариант клипа — собственный выбор тела (`rand() % count`, `sub_44A000`); с закреплённым вариантом — [`Self::set_character_action_clip`].
    pub fn set_character_action(&mut self, index: usize, action: Action, clock_seconds: f32) {
        if let Some(instance) = self.instances.get_mut(index) {
            let kind = &self.kinds[instance.kind];
            instance.request_action(kind, action, clock_seconds, self.anispeed, None);
        }
    }

    /// То же, что [`Self::set_character_action`], но вариант клипа приносит ВЫЗЫВАЮЩИЙ — `+0x160` сущности оригинала (`{ДИЗ 0x44A107..0x44A10E}`, выбранный клип строки), которую порт держит на стороне логики. Смерть — единственный живой вызывающий: вариант клипа смерти выбирается ОДИН РАЗ при гибели и обязан переживать пересборки, иначе труп меняет позу. Индекс за границей пула инстанс игнорирует и бросает свой жребий (`Instance::request_action`); индекс за границей списка тел — молчаливое не-действие.
    pub fn set_character_action_clip(
        &mut self,
        index: usize,
        action: Action,
        clock_seconds: f32,
        clip: Option<usize>,
    ) {
        if let Some(instance) = self.instances.get_mut(index) {
            let kind = &self.kinds[instance.kind];
            instance.request_action(kind, action, clock_seconds, self.anispeed, clip);
        }
    }

    /// `R4d`: восстановить телу `index` движение, которое оно уже играло, начатое `since_clock` (`Instance::restore_action`, там же три отличия от заказа смены). Зовут ровно из ветки СБОРКИ уровня, из записей реестра. Индекс за границей — молчаливое не-действие, как у [`Self::set_transform`]. `fixed_clip` — вариант клипа со стороны логики; у живых тел `None` (инстанс перебирает сам, записанный долг), у трупа — индекс клипа смерти из его дома показа.
    pub fn restore_character_action(
        &mut self,
        index: usize,
        action: Action,
        since_clock: f32,
        fixed_clip: Option<usize>,
    ) {
        if let Some(instance) = self.instances.get_mut(index) {
            let kind = &self.kinds[instance.kind];
            instance.restore_action(kind, action, since_clock, fixed_clip);
        }
    }

    /// `R4d` диагностический шов: какую строку матрицы клипов тело `index` играет сейчас и с какого показания часов — видно применённое, а не поставленное в очередь (как [`Self::character_stance_pools`]).
    #[must_use]
    pub fn character_action(&self, index: usize) -> Option<(Action, f32)> {
        self.instances
            .get(index)
            .map(|instance| (instance.current_action, instance.clip_start_clock))
    }

    /// Диагностический шов: какой НАБОР (строка, клип внутри строки) тело `index` играет сейчас — `+0x160` оригинала `{ДИЗ 0x44A107..0x44A10E}`, снятый с рендера после применения. Без него «труп играет клип смерти» и «труп не меняет позу при пересборке» нечем проверить. `None` — тела нет.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn character_clip(&self, index: usize) -> Option<(Action, usize)> {
        self.instances
            .get(index)
            .map(|instance| (instance.current_action, instance.current_clip))
    }

    /// Живая смена ПРОПА в правой руке тела `index`. ≙ слот 9 `GraphHuman` (`sub_548020`): каждый раз читает АКТИВНЫЙ предмет тела (`0x548098 push 0x305` / `0x54809F call 0x516A10`) и отдаёт имя модели `Person::sub_449850` (`0x548105`) {ДИЗ}. Слот `3` (руки) там не читается вовсе — «что нарисовано в руке» и «что активно» у оригинала по построению одно понятие. Раньше порт запекал проп при загрузке, и оружие оставалось нарисованным, куда бы ни указывал курсор быстрого доступа.
    ///
    /// Меняется только ИСТОЧНИК пропа: `sub_548020` ещё выбирает КЛАСС ХВАТА по типу прототипа (`0x40` против `1`, `ThingInfo+0x14`) — recon оставил это как `UNRESOLVED-4`, ничего из этого не воспроизводится, колонка анимации тела остаётся загрузочной ([`crate::level::scene::PopulationPlacement::weapon_class`](crate::logic::placement::PopulationPlacement::weapon_class)).
    ///
    /// `kind` индексирует тот же список видов, что [`SkinInstanceSetup::kind`]. `None` — «пустая рука»: проп перестаёт рисоваться (ветка `sub_548020` без активного предмета). Вид без геометрии кусков и индекс вне диапазона — молчаливые no-op (как [`Self::set_transform`]). Аллоцирует только когда проп действительно МЕНЯЕТСЯ: покусковые staging-буферы размерены мешем нового вида и между видами не переиспользуются, но вызов с уже удерживаемым видом GPU не трогает — важно, потому что сцена зовёт это из покадрового сравнения.
    pub fn set_held_kind(&mut self, device: &wgpu::Device, index: usize, kind: Option<usize>) {
        let Some(instance) = self.instances.get(index) else {
            return;
        };
        let current = instance.held.as_ref().map(|held| held.kind);
        if current == kind {
            return;
        }
        let Some(kind) = kind else {
            // Ветка пустой руки: сбросить проп и его буферы.
            if let Some(instance) = self.instances.get_mut(index) {
                instance.held = None;
            }
            return;
        };
        let Some(prop) = self.kinds.get_mut(kind) else {
            return;
        };
        // `create_with_idle_pools` строит `rest` только для видов, которые КТО-ТО держал при загрузке; проп, до которого дошли первый раз во время игры, строит свой здесь один раз, и каждое следующее тело, держащее его, переиспользует ту же геометрию.
        if prop.rest.is_none() {
            prop.rest = Some(rest_vertices(&prop.mesh));
        }
        let pieces = staging_pieces(device, &mut self.arena, &prop.mesh);
        if let Some(instance) = self.instances.get_mut(index) {
            instance.held = Some(HeldProp {
                kind,
                pieces,
                // Решит следующий `update`: `false`, пока поза с `Bip01 R Hand` его не поставит — как `Instance::create` оставляет свежепостроенный проп.
                visible: false,
                world: Mat4::IDENTITY,
                gpu_rows: Vec::new(),
                gpu_base: None,
            });
        }
        self.reserve_frame(device);
    }

    /// Живая смена ОБЛИКА тела `index` на вид `kind` (индекс тех же `kinds`, что у [`SkinInstanceSetup::kind`]): тело остаётся тем же, меняются меш и текстуры. ≙ `sub_449430` {ПСК}: `this+93` (модель) подменяется, графический узел пересобирается; скелет у видов одного человека общий, поэтому клип, поза и кросс-фейд идут дальше, а привязка костей пересчитывается заново под новый меш. Тот же вид, индекс тела или вида вне диапазона — молчаливый no-op (как [`Self::set_held_kind`]); GPU трогает только настоящая смена.
    pub fn set_character_kind(&mut self, device: &wgpu::Device, index: usize, kind: usize) {
        let Some(new_kind) = self.kinds.get(kind) else {
            return;
        };
        if let Some(instance) = self.instances.get_mut(index) {
            if instance.kind != kind {
                instance.replace_kind(device, &mut self.arena, new_kind, kind);
            }
        }
        self.reserve_frame(device);
    }

    /// Какой вид тела тело `index` рисует сейчас; шов проверки [`Self::set_character_kind`] без кадрового буфера.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn character_kind(&self, index: usize) -> Option<usize> {
        self.instances.get(index).map(|instance| instance.kind)
    }

    /// Какой вид тело `index` сейчас держит как проп или `None` для пустой руки; шов, чтобы тест видел [`Self::set_held_kind`] без кадрового буфера.
    #[must_use]
    #[cfg(test)]
    pub fn held_kind(&self, index: usize) -> Option<usize> {
        self.instances
            .get(index)?
            .held
            .as_ref()
            .map(|held| held.kind)
    }

    /// Отдаёт телу `index` пулы клипов другого блока стойки ([`StancePools`]) и перевыбирает играемое из новой строки, кросс-фейдя за [`STANCE_BLEND_SECONDS`] — `sub_449800`, ВСЯ анимационная сторона смены стойки оригинала (`sub_545FC0` больше ничего не зовёт). Индекс вне диапазона — молчаливый no-op, как у [`Self::set_transform`]/[`Self::set_character_action`].
    pub fn set_character_stance_pools(
        &mut self,
        index: usize,
        pools: StancePools,
        clock_seconds: f32,
    ) {
        if let Some(instance) = self.instances.get_mut(index) {
            let kind = &self.kinds[instance.kind];
            instance.set_stance_pools(kind, pools, clock_seconds, self.anispeed);
        }
    }

    /// Из какой строки матрицы клипов тело `index` играет СЕЙЧАС — ровно те семь пулов, которые ему когда-то отдал [`Self::set_character_stance_pools`] (или конструктор инстанса, если не отдавал никто). Пара к `Self::held_kind` и по той же причине: без этого шва «фигура играет приседные клипы» нечем проверить, а именно это и разъехалось у владельца — HUD показывал присед, фигура стояла. `None` — такого тела нет.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn character_stance_pools(&self, index: usize) -> Option<StancePools> {
        let instance = self.instances.get(index)?;
        Some(StancePools {
            stay: Arc::clone(&instance.stay_pool),
            lazy: Arc::clone(&instance.lazy_pool),
            walk: Arc::clone(&instance.walk_pool),
            run: Arc::clone(&instance.run_pool),
            turn: Arc::clone(&instance.turn_pool),
            shoot: Arc::clone(&instance.shoot_pool),
            shoot_recoil: Arc::clone(&instance.shoot_recoil_pool),
            death: Arc::clone(&instance.death_pool),
            hurt: Arc::clone(&instance.hurt_pool),
            fall: Arc::clone(&instance.fall_pool),
        })
    }

    /// Мировые позиции вершин ТЕКУЩЕЙ позы тела `index` по всем кускам в порядке добавления
    /// `Instance::update`. Нужно `level/shadow_pass.rs` (габарит силуэта, `sub_451F10`): те же
    /// покадровые деформированные позиции, что уже посчитал [`Self::update`]
    /// ([`SkinVertex::position`] в мировом пространстве); меш второй раз не деформируется.
    ///
    /// Где в мире именованная кость тела `index` в ЭТОМ кадре: матрица для камеры «из глаз бойца»
    /// (`PersonBoneCameraStrategy`): `objectWorld ∘ boneMatrix` из той же смешанной позы
    /// ([`Self::update`]; расклад `sub_444CB0` для пропа в руке,
    /// [`crate::model::attachment::bone_attachment`]). `None`: `index` не тело; тело не
    /// обновлялось; у клипа нет трека для `bone` (гейт оригинала: `sub_4B7C10` отказывает, пока
    /// `sub_444E70(mesh, name)` не находит кость, камера свободная).
    ///
    /// # Panics
    /// При `index >= self.character_count()` (защита от ошибки программиста; вызывающие ходят по
    /// `0..character_count()`).
    #[must_use]
    pub fn character_bone_world(&self, index: usize, bone: &str) -> Option<Mat4> {
        let instance = self.instances.get(index)?;
        let pose = instance.last_pose.as_ref()?;
        attachment::bone_attachment(instance.object_world, pose, bone)
    }

    /// Сводка одного тела для снимка сцены (`GameScene::scene_dump`): что играет, на каком времени клипа и где лежит в мире ПОСЛЕ последнего [`Self::update`]. Чистое чтение; `None` — тела `index` нет.
    #[must_use]
    pub fn character_snapshot(
        &self,
        index: usize,
        clock_seconds: f32,
    ) -> Option<CharacterSnapshot> {
        let instance = self.instances.get(index)?;
        let clip = instance
            .pool_for(instance.current_action)
            .get(instance.current_clip);
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        let mut any = false;
        for piece in instance.world_pieces(&self.kinds[instance.kind]) {
            for vertex in piece {
                let point = Vec3::from(vertex.position);
                low = low.min(point);
                high = high.max(point);
                any = true;
            }
        }
        Some(CharacterSnapshot {
            kind: instance.kind,
            action: instance.current_action,
            clip: instance.current_clip,
            clip_time: (clock_seconds - instance.clip_start_clock) * self.anispeed,
            clip_duration: clip.map(|clip| clip.duration()),
            position: instance.position,
            facing_degrees: instance
                .rotation
                .to_euler(glam::EulerRot::ZYX)
                .0
                .to_degrees(),
            aabb: any.then_some((low, high)),
            held_visible: instance.held.as_ref().is_some_and(|held| held.visible),
        })
    }

    pub fn character_world_vertices(&self, index: usize) -> impl Iterator<Item = Vec3> + '_ {
        let instance = &self.instances[index];
        instance
            .world_pieces(&self.kinds[instance.kind])
            .into_iter()
            .flat_map(|piece| piece.iter().map(|vertex| Vec3::from(vertex.position)))
    }

    /// Мировые ТРЕУГОЛЬНИКИ текущей позы тела `index`: те же позиции, что
    /// [`Self::character_world_vertices`], по индексному списку каждого куска. Нужно растеризатору
    /// силуэта `ComplexShadow` (`level/shadow_pass.rs`, `sub_43EA80`): ему нужна ТОПОЛОГИЯ (дельта
    /// намотки по каждому ребру, внутренние гасятся только если делящие их треугольники известны).
    /// Для тела без [`Self::update`] (staging пуст) ничего не выдаёт и молча пропускает индексы за
    /// staging: порядок запуска, не ошибка данных; на покадровом пути паниковать нельзя.
    ///
    /// # Panics
    /// При `index >= self.character_count()`, как [`Self::character_world_vertices`].
    pub fn character_world_triangles(&self, index: usize) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        let instance = &self.instances[index];
        let mesh = &self.kinds[instance.kind].mesh;
        // `Kind::pieces` (а значит `Instance::pieces`) строится сшиванием `mesh.pieces()` со списком материалов вида, то есть это ПРЕФИКС `mesh.pieces()`; повторное сшивание здесь восстанавливает то же сопоставление без допущения равных длин.
        instance
            .world_pieces(&self.kinds[instance.kind])
            .into_iter()
            .zip(mesh.pieces())
            .flat_map(|(vertices, mesh_piece)| {
                mesh_piece
                    .indices
                    .chunks_exact(3)
                    .filter_map(move |triangle| {
                        let vertex = |slot: usize| {
                            vertices
                                .get(triangle[slot] as usize)
                                .map(|vertex| Vec3::from(vertex.position))
                        };
                        Some([vertex(0)?, vertex(1)?, vertex(2)?])
                    })
            })
    }

    /// Куски текущей позы тела `index` для растеризатора силуэта: мировые вершины и индексный список куска (тройки — треугольники). Те же данные, что [`Self::character_world_vertices`] и [`Self::character_world_triangles`], но без итераторов на каждую вершину: тень проецирует вершину куска один раз, а не по разу на каждый её треугольник. Для тела без [`Self::update`] куски пусты.
    ///
    /// # Panics
    /// При `index >= self.character_count()`.
    #[must_use]
    pub fn character_world_pieces(&self, index: usize) -> Vec<(&[SkinVertex], &[u16])> {
        let instance = &self.instances[index];
        let mesh = &self.kinds[instance.kind].mesh;
        instance
            .world_pieces(&self.kinds[instance.kind])
            .into_iter()
            .zip(mesh.pieces())
            .map(|(vertices, mesh_piece)| (vertices, mesh_piece.indices.as_slice()))
            .collect()
    }

    /// Поза тела `index` для трассы: мировые треугольники и ящик по их углам, собранные один раз на кадр и общие для всех вопросов этого кадра (пуля, курсор, взрыв). `None` — нет тела или треугольников (тело ещё не позировано).
    #[must_use]
    pub fn character_world_posed(&self, index: usize) -> Option<&PosedWorld> {
        let instance = self.instances.get(index)?;
        instance.posed(&self.kinds[instance.kind])
    }

    /// Грубый ящик тела `index` для отсева лучей: ящик всех вершин позы (точный, ПОКАДРОВЫЙ кэш); у тела, которого кадр не рисовал (не деформировано), — куб вокруг места с радиусом [`Instance::world_radius`], заведомо содержащий позу, так что отсев по нему никого не теряет и не заставляет считать вершины. Отсеянное по грубому ящику не может быть задето; не отсеянное проверяют точно.
    #[must_use]
    pub fn character_loose_aabb(&self, index: usize) -> Option<([f32; 3], [f32; 3])> {
        let instance = self.instances.get(index)?;
        let kind = &self.kinds[instance.kind];
        if instance.lazy.is_none() {
            return instance.vertex_bounds(kind);
        }
        let held_kind = instance.held.as_ref().map(|held| &self.kinds[held.kind]);
        let radius = Vec3::splat(instance.world_radius(kind, held_kind));
        Some((
            (instance.position - radius).to_array(),
            (instance.position + radius).to_array(),
        ))
    }

    /// Сколько тел несут проп в руке и суммарное число вершин по всем кускам этих пропов («Held item» в модуле). Считается АЛЛОКАЦИЯ, а не видимость этого кадра: тело, чей текущий клип без `Bip01 R Hand`, всё равно владеет staging-буферами пропа и стоит столько, сколько отчёт показывает. Сумма вершин — по ТЕЛУ, а не по виду: это размер покадрового staging, который стоит этой возможности и стоит отчёта, потому что меши, текстуры и индексные буферы пропов делятся по виду и по телу ничего не стоят.
    #[must_use]
    #[cfg(test)]
    pub fn held_prop_stats(&self) -> (usize, usize) {
        let mut bodies = 0usize;
        let mut vertices = 0usize;
        for instance in &self.instances {
            let Some(held) = instance.held.as_ref() else {
                continue;
            };
            bodies += 1;
            vertices += self.kinds[held.kind]
                .mesh
                .pieces()
                .iter()
                .map(|piece| piece.uvs.len())
                .sum::<usize>();
        }
        (bodies, vertices)
    }

    /// Мировые позиции вершин ПРОПА тела `index` в том же порядке по кускам, что [`Self::character_world_vertices`] для тела. Пусто для тела с пустой рукой и для тела, чей текущий клип без `Bip01 R Hand` (модуль). Нужно тесту, чтобы проверить, куда проп лёг относительно руки владельца, без кадрового буфера.
    ///
    /// # Panics
    /// При `index >= self.character_count()`, как [`Self::character_world_vertices`].
    #[cfg(test)]
    pub fn held_prop_world_vertices(&self, index: usize) -> impl Iterator<Item = Vec3> + '_ {
        self.instances[index]
            .held
            .as_ref()
            .filter(|held| held.visible)
            .into_iter()
            .flat_map(|held| {
                // Вершины предмета считаются из его вида и мировой матрицы руки: так же, как их кладёт `pose_held` на процессоре, и одинаково в обоих режимах скиннинга.
                let rest = self.kinds[held.kind].rest.as_deref().unwrap_or_default();
                rest.iter()
                    .flatten()
                    .map(|vertex| held.world.transform_point3(Vec3::from(vertex.position)))
            })
    }
}

impl Instance {
    /// Подмена меша тела: буферы вершин, деформированная сетка и привязка костей строятся под новый вид; всё остальное состояние (клип, часы, поза, место, предмет в руке) остаётся.
    pub(super) fn replace_kind(
        &mut self,
        device: &wgpu::Device,
        arena: &mut VertexArena,
        kind: &Kind,
        index: usize,
    ) {
        // `time_seconds = 0.0`: привязке важны лишь имена костей, как в `Instance::create`.
        let pose = self.pool_for(self.current_action)[self.current_clip].sample(0.0);
        self.binding = Arc::new(kind.mesh.bind_to(&pose));
        self.deformed = DeformedMesh::for_mesh(&kind.mesh);
        // Кэши позы и ленивый пересчёт относились к прежнему мешу.
        self.lazy = None;
        self.lazy_cache = std::sync::OnceLock::new();
        self.posed_cache = std::sync::OnceLock::new();
        self.bounds_cache = std::sync::OnceLock::new();
        // Старые диапазоны освобождаются ДО выдачи новых: смена облика на меш того же размера берёт то же место.
        self.pieces.clear();
        self.pieces = staging_pieces(device, arena, &kind.mesh);
        self.kind = index;
    }
}
