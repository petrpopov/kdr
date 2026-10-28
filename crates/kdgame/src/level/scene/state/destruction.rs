use crate::level::scene::*;

/// Разрушение: обломки, осколки, трассы разрушаемых объектов и виды разбросанных предметов (методы — здесь; сцена в combat/destruction.rs зовёт их, подавая мир).
pub(in crate::level::scene) struct Destruction {
    /// Обломки разрушенных объектов — скины `Animations/skins/items/{wood|metal|stone}_{1..5}.skin` ({ДАН}, все пятнадцать в поставке).
    /// Рисуются как дроп с трупа ([`Destruction::scattered_item_frame`]); полёт — {ДИЗ} ctor `sub_4EE760` + тик `sub_4EF230` (слои `ModelDestructEffect`), двигает [`Destruction::advance_destruction`].
    pub(in crate::level::scene) debris: Vec<Debris>,
    /// ОСКОЛКИ стекла — треугольники меша разрушенного объекта ({ДИЗ} ctor `sub_4D0430` + тик `sub_4D1570`, слой `GlassDestruct` системы `wood_destruct`).
    /// Геометрия — отдельный дроу в [`World::prepared`] (`shard:{obj}:{i}`), матрица пушится каждый кадр ([`Destruction::shard_pushes`] → [`crate::level::gpu::GpuLevel::set_draw_model_override`]); тик — [`Destruction::advance_destruction`].
    pub(in crate::level::scene) shards: Vec<Shard>,
    /// Ленивые трейсы мешей destructible-размещений: `индекс размещения → WorldTrace` мировых треугольников его дроу.
    /// Строится по первому запросу пули ([`Destruction::destructible_mesh_hit`]) из [`crate::level::gpu::draw_raw_triangles`]; геометрия статична, кэш не инвалидируется.
    pub(in crate::level::scene) object_traces: BTreeMap<usize, WorldTrace>,
    /// Ленивые трейсы НЕПОДВИЖНЫХ кусков используемых размещений для луча курсора: дроу размещения без анимируемых деталей (створку в живой позе трассирует [`GameScene::door_mesh_distance`]). Отдельно от [`Self::object_traces`]: там куски ВСЕ.
    pub(in crate::level::scene) cursor_traces: BTreeMap<usize, WorldTrace>,
    /// Случайные угол и масштаб каждой лежащей вещи, по одному броску на предмет
    /// (`{ДИЗ 0x40F5CF..0x40F604}`). Ключ -- номер записи реестра; записи, которых больше нет,
    /// выгляд вместе с моделью (`sub_545B60` -> `sub_401720`), что и делает
    /// [`Destruction::scattered_item_frame`]'s `retain`.
    pub(in crate::level::scene) scattered_looks: BTreeMap<usize, ScatteredLook>,
    /// Разрешённые виды лежащих предметов по ключу скина; `None` — не открылся даже What_is (диагностика один раз на ключ). Кэш на сцене: вид грузится один раз на предмет, как у оригинала.
    pub(in crate::level::scene) scattered_kinds:
        BTreeMap<String, Option<std::sync::Arc<crate::level::gpu::ScatteredItemKind>>>,
    /// Виды летящих моделей-трассеров по пути скина; отдельно от [`Self::scattered_kinds`]: у трассера
    /// нет фолбэка `What_is` (ctor `sub_4DD260` бросает «illegal skin», {ДИЗ 0x4DD6E4}), `None` —
    /// скин не открылся, модель не рисуется (диагностика один раз на путь).
    pub(in crate::level::scene) tracer_kinds:
        BTreeMap<String, Option<std::sync::Arc<crate::level::gpu::ScatteredItemKind>>>,
}

/// Один взрыв-разлёт обломков: что разрушено и откуда летит ([`Destruction::spawn_debris_flight`]).
pub(in crate::level::scene) struct DebrisBurst<'a> {
    pub(in crate::level::scene) crush: objects::CrushType,
    pub(in crate::level::scene) at: [f32; 3],
    pub(in crate::level::scene) aabb: Option<([f32; 3], [f32; 3])>,
    pub(in crate::level::scene) hitpoint: Option<[f32; 3]>,
    pub(in crate::level::scene) name: &'a str,
}

impl Destruction {
    /// Модели лежащих предметов ЭТОГО кадра — список для [`crate::level::gpu::GpuLevel::set_scattered_items`] и источник [`GameScene::debug_scattered_items`]. Зовётся из [`GameScene::render`] каждый кадр до `&mut world.gpu` (порядок как у дверей и событийных эффектов); список пушится целиком КАЖДЫЙ кадр, пересборка уровня его не теряет.
    /// `{ДИЗ 0x53DD60}`: запись реестра дропа и модель рождаются ОДНИМ жестом — `sub_546160` создаёт `ScatteredItem` рядом с записью, `{ДИЗ 0x545B60}`/`sub_401720`: подъём стирает модель вместе с записью; здесь то же «реестр — хозяин»: список строится обходом [`WorldObjects::drops`].
    /// `{ДИЗ 0x40F350..0x40F632}`: ScatteredItem несёт позицию (z = земля + 0.1, `sub_40E580` + `[0x682D40]`), случайный поворот `rand01()*100` (`[0x682AC4]`) и случайный масштаб `1.0 + rand01()` (`[0x68210C]`).
    /// Броски — ОДИН раз на предмет, при первом рисовании записи (`{ВЫВ}` решение порта; у оригинала те же формулы в конструкторе, значения случайны и не совпадают бросок в бросок).
    pub(in crate::level::scene) fn scattered_item_frame(
        &mut self,
        drops: &crate::logic::death::WorldDrops<carried::Carried>,
        tables: &ItemTables,
        assets: &Assets,
        rng: &mut Lehmer,
    ) -> (
        Vec<std::sync::Arc<crate::level::gpu::ScatteredItemKind>>,
        Vec<crate::level::gpu::ScatteredItemDraw>,
    ) {
        // 1. Записей, которых больше нет (подъём, `take_from_ground`), выгляд уносят с собой — как `sub_545B60` → `sub_401720`.
        self.scattered_looks
            .retain(|index, _| drops.get(*index).is_some());
        // 2. Свежим записям — случайные угол и масштаб, по одному броску на предмет.
        let fresh: Vec<usize> = drops
            .iter()
            .map(|(index, _)| index)
            .filter(|index| !self.scattered_looks.contains_key(index))
            .collect();
        for index in fresh {
            let rotation_degrees = rng.next_f32() * SCATTERED_ROTATION_DEGREES;
            let scale = 1.0 + rng.next_f32();
            self.scattered_looks.insert(
                index,
                ScatteredLook {
                    rotation_degrees,
                    scale,
                },
            );
        }
        // 3. Ключ скина каждой записи: `item_model` её табличной строки — `ThingInfo+0x58`, которое оригинал кладёт в имя скина (`sub_537C50`, `{ДИЗ 0x40F350}` + `{ДИЗ 0x537C50}`); у записей без таблицы (деньги, записки) имени нет — сразу fallback `What_is`.
        let primaries: Vec<(usize, String)> = drops
            .iter()
            .map(|(index, ground)| {
                (
                    index,
                    scattered_skin_path(&ground.item, tables)
                        .unwrap_or_else(|| WHAT_IS_SKIN_KEY.to_owned()),
                )
            })
            .collect();
        // 4. Виды, ещё не разрешённые на GPU-вход, грузятся лениво, раз на ключ; промах (файла нет и What_is не открылся) кэшируется — диагностика один раз.
        let mut unique = primaries
            .iter()
            .map(|(_, key)| key.clone())
            .collect::<Vec<_>>();
        unique.sort();
        unique.dedup();
        for key in &unique {
            if self.scattered_kinds.contains_key(key) {
                continue;
            }
            let kind = resolve_scattered_kind(assets, key);
            if kind.is_none() {
                eprintln!(
                    "kdrport scattered item: skin {key:?} не загрузился -- предмет без модели"
                );
            }
            self.scattered_kinds.insert(key.clone(), kind);
        }
        // 5. Сам список: позиция записи (z «пол + 0.1»), угол и масштаб из вида записи.
        let mut kinds: Vec<std::sync::Arc<crate::level::gpu::ScatteredItemKind>> = Vec::new();
        let mut items = Vec::with_capacity(primaries.len());
        for (index, primary) in &primaries {
            let Some(kind) = self.scattered_kinds.get(primary).and_then(Option::as_ref) else {
                continue;
            };
            if !kinds.iter().any(|seen| Arc::ptr_eq(seen, kind)) {
                kinds.push(kind.clone());
            }
            let Some(look) = self.scattered_looks.get(index) else {
                continue;
            };
            let Some(ground) = drops.get(*index) else {
                continue;
            };
            items.push(crate::level::gpu::ScatteredItemDraw {
                kind: kind.key.clone(),
                position: [
                    ground.position[0],
                    ground.position[1],
                    ground.position[2] + SCATTERED_GROUND_LIFT,
                ],
                rotation_degrees: look.rotation_degrees,
                tilt_y_degrees: 0.0,
                tilt_x_degrees: 0.0,
                scale: look.scale,
                basis: None,
            });
        }
        // 6. Обломки разрушенных объектов — тот же конвейер видов, но летящий обломок отдаёт ТЕКУЩУЮ точку и полный поворот Rz·Ry·Rx ([`Debris::angles`], тик [`Self::advance_destruction`] ≙ sub_4EF230); подъёма «пол + 0.1» у него нет — z из полёта.
        for debris in &self.debris {
            if !self.scattered_kinds.contains_key(&debris.skin) {
                let kind = resolve_scattered_kind(assets, &debris.skin);
                if kind.is_none() {
                    eprintln!(
                        "kdrport scattered debris: skin {:?} не загрузился -- обломок без модели",
                        debris.skin
                    );
                }
                self.scattered_kinds.insert(debris.skin.clone(), kind);
            }
            let Some(kind) = self
                .scattered_kinds
                .get(&debris.skin)
                .and_then(Option::as_ref)
            else {
                continue;
            };
            if !kinds.iter().any(|seen| Arc::ptr_eq(seen, kind)) {
                kinds.push(kind.clone());
            }
            items.push(crate::level::gpu::ScatteredItemDraw {
                kind: kind.key.clone(),
                position: debris.position,
                rotation_degrees: debris.angles[0],
                tilt_y_degrees: debris.angles[1],
                tilt_x_degrees: debris.angles[2],
                scale: debris.scale,
                basis: None,
            });
        }
        (kinds, items)
    }

    /// ≙ `sub_4D0430` — осколки СТЕКЛА: мировые треугольники меша части, нарезанные до `MaxSquare` слоя, по осколку на треугольник. Параметры — {ДАН} слой `GlassDestruct` системы `wood_destruct`, читаются ИМЕННО ([`EffectDef::param_named`](crate::level::effect_table::EffectDef::param_named)): MinVelFactor/MaxVelFactor/Accel/VelDisp/MaxAngleVel/FrictionFactor/MaxSquare/LifeTime; нет слоя или параметра — осколков нет («нет класса — нет слоя», как у оригинала без строки таблицы).
    /// Скорость осколка ({ДИЗ} хвост ctor: `v44 = MinVel + rand()·(MaxVel−MinVel)·2⁻¹⁵`, `v56..40 = dir_k + ξ·VelDisp_k` с `ξ = 1 − rand()·6.1035e-5 ∈ (−1,1]` — случайный ЗНАК; `vel = speed·normalize(d)`); спин — `ξ·MaxAngleVel` по каждой оси независимо.
    /// Рендер: НА ОДИН осколок — один дроу в слепке уровня (клон дроу-источника: та же текстура/состояние/этаж, вершины ЛОКАЛЬНЫЕ `vi = Pi − центроид` с исходными UV и нормалями, `indices = [0,1,2]`, матрица `T(центроид)`), имя `shard:{obj}:{i}`; матрицу `T(pos)·Rz·Ry·Rx` каждый кадр даёт [`Self::shard_pushes`] оверрайдом (механизм дверей). Кап [`SHARD_CAP`] на объект. Возврат — сколько создано.
    pub(in crate::level::scene) fn spawn_glass_shards(
        &mut self,
        world: &mut World,
        effect_table: &EffectTable,
        draw_indices: &[usize],
        level_name: &str,
        name: &str,
        hitpoint: Option<[f32; 3]>,
    ) -> usize {
        let Some(layer) = effect_table
            .effects("wood_destruct")
            .iter()
            .find(|def| def.class == "GlassDestruct")
        else {
            return 0;
        };
        let Some(GlassParams {
            min_vel,
            max_vel,
            accel,
            vel_disp,
            max_angle_vel,
            friction,
            max_square,
            lifetime,
        }) = glass_params(layer)
        else {
            eprintln!(
                "kdrport level {}: у слоя GlassDestruct неполные параметры -- стекло без осколков",
                level_name
            );
            return 0;
        };
        // 1. Треугольники дроу размещения в МИРОВЫХ координатах (вершины дроу локальные, матрица размещения — в `PreparedDraw::model`), с UV/нормалями; за каждым его дроу-источник: текстура осколка = материал объекта.
        let collected = world_triangles(world, draw_indices);
        if collected.is_empty() {
            return 0;
        }
        // 2. dir по центру AABB ВСЕХ собранных вершин ({ДИЗ} sub_4D0430: sub_4B1D50).
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        for (triangle, _) in &collected {
            for point in &triangle.position {
                for axis in 0..3 {
                    low[axis] = low[axis].min(point[axis]);
                    high[axis] = high[axis].max(point[axis]);
                }
            }
        }
        let centre = [
            (low[0] + high[0]) * 0.5,
            (low[1] + high[1]) * 0.5,
            (low[2] + high[2]) * 0.5,
        ];
        let dir = normalized_dir(centre, hitpoint);
        // 3. Нарезка до MaxSquare: делить на три по двум длинным рёбрам, t ∈ [0.5, 0.75].
        let pieces = subdivide_into_shards(
            collected,
            max_square,
            crate::core::tuning::tuning().limits.glass_shards_per_object,
            &mut world.rng,
        );
        let max_area = pieces
            .iter()
            .map(|(triangle, _)| triangle.area())
            .fold(0.0f32, f32::max);
        // 4. Дроу-осколки: клон дроу-источника, вершины ЛОКАЛЬНЫЕ вокруг центроида.
        let base_draw = world.prepared.draws.len();
        let mut draws = world.prepared.draws.to_vec();
        draws.reserve(pieces.len());
        let mut shards = Vec::with_capacity(pieces.len());
        for (index, (triangle, source)) in pieces.into_iter().enumerate() {
            let centroid = [
                (triangle.position[0][0] + triangle.position[1][0] + triangle.position[2][0]) / 3.0,
                (triangle.position[0][1] + triangle.position[1][1] + triangle.position[2][1]) / 3.0,
                (triangle.position[0][2] + triangle.position[1][2] + triangle.position[2][2]) / 3.0,
            ];
            let template = &world.prepared.draws[source];
            draws.push(PreparedDraw {
                name: format!("shard:{name}:{index}"),
                vertices: triangle
                    .position
                    .iter()
                    .zip(&triangle.uv)
                    .zip(&triangle.lm_uv)
                    .zip(&triangle.normal)
                    .map(|(((point, uv), lm_uv), normal)| GpuVertex {
                        position: [
                            point[0] - centroid[0],
                            point[1] - centroid[1],
                            point[2] - centroid[2],
                        ],
                        uv: *uv,
                        lm_uv: *lm_uv,
                        normal: *normal,
                    })
                    .collect(),
                indices: vec![0, 1, 2],
                texture: template.texture,
                // Перенос в центроид; кадровые T(pos)·Rz·Ry·Rx даёт оверрайд.
                model: glam::Mat4::from_translation(glam::Vec3::from(centroid)).to_cols_array(),
                uv_scale: template.uv_scale,
                state: template.state,
                centroid,
                floor: template.floor,
                stages: template.stages.clone(),
                folds_lightmap: template.folds_lightmap,
                polarity: template.polarity,
                trace_blocks_override: template.trace_blocks_override,
            });
            // 5. Скорость/спин осколка ({ДИЗ} хвост sub_4D0430).
            let jitter = [0, 1, 2].map(|axis| (1.0 - 2.0 * world.rng.next_f32()) * vel_disp[axis]);
            let d = normalized3([dir[0] + jitter[0], dir[1] + jitter[1], dir[2] + jitter[2]]);
            let speed = min_vel + world.rng.next_f32() * (max_vel - min_vel);
            let spin = [0, 1, 2].map(|_| (1.0 - 2.0 * world.rng.next_f32()) * max_angle_vel);
            shards.push(Shard {
                draw_index: base_draw + index,
                position: centroid,
                vel: [d[0] * speed, d[1] * speed, d[2] * speed],
                spin,
                accel,
                friction,
                birth: world.clock_seconds,
                lifetime,
            });
        }
        let spawned = shards.len();
        world.prepared.draws = Arc::from(draws);
        self.shards.extend(shards);
        eprintln!(
            "kdrport level {}: SHARDS {name}: {spawned} осколков, макс area {max_area:.4} \
             (MaxSquare {max_square})",
            level_name,
        );
        spawned
    }

    /// ≙ `sub_4EE760` (ctor обломков) — слои `ModelDestructEffect` системы `model_destruct`: на КАЖДЫЙ слой своя волна `N = int(Density·(dx·dy·dz)^¼) + 3` скинов `{материал}_{1..5}.skin`, round-robin по индексу обломка (первый цикл ctor), позиции — случайно ВНУТРИ объёма части ({ДИЗ} `sub_4EF4A0`: центр ± половина экстента по каждой оси),
    /// скорость — `normalize(центр − hitpoint)·ExplVelFactor + разброс` ({ДИЗ} цикл скоростей `0x4EEC90..0x4EED8E`: X и Y — величина `min + random(max−min)` и ОТДЕЛЬНЫЙ бросок знака (`0x4FABA0` = `1 − rand/16384 ∈ (−1,1]`, минус — менять знак; `0x4EECB8`/`0x4EED02`), Z — только положительная, знакового броска после `0x4EED33` НЕТ),
    /// спин — `U[0..MaxAngleVel]` по оси без знака (`0x4EEE00..0x4EEE34`, три `sub_4FAB00(param+24)`), старт-углы — `U[0..2π]` ({ДИЗ} `0x4EEE45/4EEE6C/4EEE7B` передают `0x40C90FDB` = 2π, НЕ π), масштаб и срок жизни — по формуле ctor ([`Debris`]).
    /// Масштаб — ФОРМУЛА ctor, а не `1.0 + rand01()`: {ДИЗ} `0x4EEF04..0x4EEF5B` читает `ScaleFactor` (+0x20), бросает `random(ScaleFactor)` и считает в DOUBLE `(draw·0.8 + ScaleFactor·0.2)·r` (`0x68B1F0` = 0.8, `0x682110` = 0.2, `r = (dx·dy·dz)^¼`), затем `cvtpd2ps`; промежуточные double сохранены — не только алгебраическая эквивалентность. Кап на объект суммарно — `limits.debris_per_object` ([`crate::core::tuning`]).
    pub(in crate::level::scene) fn spawn_debris_flight(
        &mut self,
        world: &mut World,
        effect_table: &EffectTable,
        level_name: &str,
        burst: DebrisBurst<'_>,
    ) -> usize {
        let DebrisBurst {
            crush,
            at,
            aabb,
            hitpoint,
            name,
        } = burst;
        let material = match crush {
            objects::CrushType::Wood => Some("wood"),
            objects::CrushType::Metal => Some("metal"),
            objects::CrushType::Stone => Some("stone"),
            _ => None,
        };
        let Some(material) = material else {
            return 0;
        };
        let layers: Vec<&crate::level::effect_table::EffectDef> = effect_table
            .effects("model_destruct")
            .iter()
            .filter(|def| def.class == "ModelDestructEffect")
            .collect();
        if layers.is_empty() {
            return 0;
        }
        // Объём части — по |разностям| габарита размещения ({ДИЗ} sub_4EE760: v75 = (dx·dy·dz)^¼; sub_4EF4A0: позиции = центр ± половина экстента). Без `box_size` объёма нет — {ДАН} корпус таких destructible-записей не знает.
        let Some((low, high)) = aabb else {
            return 0;
        };
        let extents = [
            (high[0] - low[0]).abs(),
            (high[1] - low[1]).abs(),
            (high[2] - low[2]).abs(),
        ];
        let volume_root = (extents[0] * extents[1] * extents[2]).max(0.0).powf(0.25);
        let dir = normalized_dir(at, hitpoint);
        let before = self.debris.len();
        for layer in &layers {
            let single = |key: &str| layer.param_named(key).and_then(|v| v.first().copied());
            let triple = |key: &str| {
                layer
                    .param_named(key)
                    .and_then(|v| <[f32; 3]>::try_from(v).ok())
            };
            let (
                Some(min_vel),
                Some(max_vel),
                Some(expl_vel),
                Some(accel),
                Some(max_angle_vel),
                Some(density),
                Some(scale_factor),
                Some(lifetime),
            ) = (
                single("MinVelFactor"),
                single("MaxVelFactor"),
                single("ExplVelFactor"),
                triple("Accel"),
                single("MaxAngleVel"),
                single("Density"),
                single("ScaleFactor"),
                single("LifeTime"),
            )
            else {
                continue;
            };
            let count = (density * volume_root) as usize + 3;
            for piece in 0..count {
                if self.debris.len()
                    >= before + crate::core::tuning::tuning().limits.debris_per_object
                {
                    break;
                }
                let position = [
                    low[0] + world.rng.next_f32() * (high[0] - low[0]),
                    low[1] + world.rng.next_f32() * (high[1] - low[1]),
                    low[2] + world.rng.next_f32() * (high[2] - low[2]),
                ];
                // {ДИЗ 0x4EEC90..0x4EED5B}: X/Y — величина U[min..max] и ОТДЕЛЬНЫЙ бросок знака (`1 − rand/16384` < 0 — минус; порядок и расход те же 5 на обломок: Xmag, Xsign, Ymag, Ysign, Zmag); Z — только положительная величина.
                let mut scatter = [0.0f32; 3];
                for axis in scatter.iter_mut().take(2) {
                    let magnitude = min_vel + world.rng.next_f32() * (max_vel - min_vel);
                    let sign_draw = 1.0 - 2.0 * world.rng.next_f32();
                    *axis = if sign_draw < 0.0 {
                        -magnitude
                    } else {
                        magnitude
                    };
                }
                scatter[2] = min_vel + world.rng.next_f32() * (max_vel - min_vel);
                let vel = [
                    dir[0] * expl_vel + scatter[0],
                    dir[1] * expl_vel + scatter[1],
                    dir[2] * expl_vel + scatter[2],
                ];
                let angvel = [0, 1, 2]
                    .map(|_| world.rng.next_f32() * max_angle_vel)
                    .map(f32::to_degrees);
                // {ДИЗ 0x4EEE45/4EEE6C/4EEE7B}: 0x40C90FDB = 2π, полный оборот.
                let angles = [0, 1, 2]
                    .map(|_| world.rng.next_f32() * std::f32::consts::TAU)
                    .map(f32::to_degrees);
                // {ДИЗ 0x4EEF04..0x4EEF5B}: double-арифметика ctor — `((draw·0.8) + (SF·0.2))·r`, затем один `cvtpd2ps`.
                let draw = world.rng.next_f32() * scale_factor;
                let scale = ((f64::from(draw) * 0.8 + f64::from(scale_factor) * 0.2)
                    * f64::from(volume_root)) as f32;
                self.debris.push(Debris {
                    skin: format!("animations/skins/items/{}_{}.skin", material, piece % 5 + 1),
                    position,
                    angles,
                    angvel,
                    vel,
                    accel: [accel[0], accel[1], accel[2]],
                    scale,
                    birth: world.clock_seconds,
                    lifetime,
                });
            }
            if self.debris.len() >= before + crate::core::tuning::tuning().limits.debris_per_object
            {
                break;
            }
        }
        let spawned = self.debris.len() - before;
        eprintln!(
            "kdrport level {}: DEBRIS {name}: {} обломков ({} слоёв ModelDestructEffect, объём^¼ \
             {volume_root:.3})",
            level_name,
            spawned,
            layers.len(),
        );
        spawned
    }

    /// Тик ПОЛЁТА осколков и обломков — подшаг кадра, как у оригинала:
    /// * осколок ({ДИЗ} `sub_4D1570`): `vel += Accel·dt; vel −= vel·(FrictionFactor·dt)` (сопротивление ВОЗДУХУ — земли/столкновений НЕТ вовсе); `pos += vel·dt`; ориентация считается в рендере как `Rz·Ry·Rx` от `спин·T`;
    /// * обломок ({ДИЗ} `sub_4EF230`): `vel += Accel·dt; pos += vel·dt + ½·Accel·dt²; углы += спин·dt (fmod 2π)`.
    ///   Смерть обоих — `T = clock − birth > LifeTime` слоя: оригинал УДАЛЯЕТ летящий осколок/обломок (не оседает). Просроченные осколки прячутся нулевой матрицей дроу (без кадровой перезаписи — рендер пересобирает уровень этим же кадром).
    pub(in crate::level::scene) fn advance_destruction(
        &mut self,
        dt: f32,
        world: &mut World,
        level_name: &str,
    ) {
        if self.shards.is_empty() && self.debris.is_empty() {
            return;
        }
        let now = world.clock_seconds;
        for shard in &mut self.shards {
            for axis in 0..3 {
                shard.vel[axis] += shard.accel[axis] * dt;
                shard.vel[axis] -= shard.vel[axis] * (shard.friction * dt);
                shard.position[axis] += shard.vel[axis] * dt;
            }
        }
        for piece in &mut self.debris {
            for axis in 0..3 {
                piece.vel[axis] += piece.accel[axis] * dt;
                piece.position[axis] += piece.vel[axis] * dt + 0.5 * piece.accel[axis] * dt * dt;
                piece.angles[axis] =
                    (piece.angles[axis] + piece.angvel[axis] * dt).rem_euclid(360.0);
            }
        }
        // Смерть по LifeTime (у трёх слоёв обломков сроки разные — 10/7/12 с). {ДИЗ 0x4EF265}: `comiss age, lifetime` + `jb` — обломок жив, пока `age < lifetime`; на равенстве ЗАКАНЧИВАЕТСЯ (`mov byte [edi+0x9C], 1`).
        self.debris
            .retain(|piece| now - piece.birth < piece.lifetime);
        let expired: Vec<usize> = self
            .shards
            .iter()
            .enumerate()
            .filter(|(_, shard)| now - shard.birth > shard.lifetime)
            .map(|(index, _)| index)
            .collect();
        if !expired.is_empty() {
            let mut draws = world.prepared.draws.to_vec();
            for index in &expired {
                draws[self.shards[*index].draw_index].model = [0.0; 16];
            }
            world.prepared.draws = Arc::from(draws);
            world.invalidate_gpu();
            let survivors = expired.len();
            self.shards
                .retain(|shard| now - shard.birth <= shard.lifetime);
            eprintln!(
                "kdrport level {}: осколков истекло {survivors}, живо {}",
                level_name,
                self.shards.len()
            );
        }
    }

    /// Матрицы осколков этого кадра — `(индекс дроу, модель)` для [`crate::level::gpu::GpuLevel::set_draw_model_override`], механизм дверей: `T(pos)·Rz(γ)·Ry(β)·Rx(α)`, углы = `спин·T`, `T = clock − birth` ({ДИЗ} `sub_4D1570`: три осевых поворота домножаются в порядке x, y, z — итог `Rz·Ry·Rx`; углы НЕ интегрируются, fmod 2π).
    /// Кадровый список — [`GameScene::render`] пушит его целиком, пересборка уровня ничего не теряет.
    pub(in crate::level::scene) fn shard_pushes(&self, now: f32) -> Vec<(usize, [f32; 16])> {
        self.shards
            .iter()
            .map(|shard| {
                let t = (now - shard.birth).max(0.0);
                let rotation = glam::Mat4::from_rotation_z(shard.spin[2] * t)
                    * glam::Mat4::from_rotation_y(shard.spin[1] * t)
                    * glam::Mat4::from_rotation_x(shard.spin[0] * t);
                let model =
                    glam::Mat4::from_translation(glam::Vec3::from(shard.position)) * rotation;
                (shard.draw_index, model.to_cols_array())
            })
            .collect()
    }

    /// «Исход 4»: трейс меша destructible-размещения — ЛЕНИВО, по первому запросу пули, из мировых треугольников его дроу (образец пер-объектного трейса — дверной [`GameScene::vision_occluded`]/`door_vision`). Кэш не инвалидируется никогда: геометрия объекта статична, а разрушенные имена в запрос не попадают (гейт [`Self::destructible_mesh_hit`]).
    pub(in crate::level::scene) fn object_mesh_trace(
        &mut self,
        placement: usize,
        object_draws: &BTreeMap<usize, Vec<usize>>,
        prepared: &PreparedLevel,
    ) -> &WorldTrace {
        self.object_traces.entry(placement).or_insert_with(|| {
            draws_trace(
                object_draws.get(&placement).into_iter().flatten().copied(),
                prepared,
            )
        })
    }

    /// Трейс неподвижных кусков размещения для луча курсора: [`Self::object_mesh_trace`] без дроу из `moving` (детали дверей рисуются в живой позе, их трассирует створка). Кэш — [`Self::cursor_traces`].
    pub(in crate::level::scene) fn object_static_mesh_trace(
        &mut self,
        placement: usize,
        object_draws: &BTreeMap<usize, Vec<usize>>,
        moving: &[usize],
        prepared: &PreparedLevel,
    ) -> &WorldTrace {
        self.cursor_traces.entry(placement).or_insert_with(|| {
            draws_trace(
                object_draws
                    .get(&placement)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|draw| !moving.contains(draw)),
                prepared,
            )
        })
    }

    /// «Исход 4» ≙ исход трассы оригинала «4 = именованный объект»: ближайшее пересечение отрезка `from → to` с мешем ЦЕЛОГО destructible-объекта. Отсев — [`segment_touches_aabb`] по габариту размещения; среди зацепивших берётся БЛИЖАЙШИЙ (`t` вдоль отрезка, строго внутри). Возврат — `(имя, точка)` или `None`.
    pub(in crate::level::scene) fn destructible_mesh_hit(
        &mut self,
        objects: &WorldObjects,
        prepared: &PreparedLevel,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Option<(String, [f32; 3])> {
        let candidates: Vec<(usize, String, [f32; 3], [f32; 3])> = objects
            .level
            .iter()
            .enumerate()
            .filter(|(_, object)| {
                object.is_destructible() && !objects.level.is_destroyed(&object.name)
            })
            .filter_map(|(index, object)| {
                let (low, high) = object.box_aabb()?;
                Some((index, object.name.clone(), low, high))
            })
            .collect();
        let direction = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let mut best: Option<(f32, String, [f32; 3])> = None;
        for (index, name, low, high) in candidates {
            if !segment_touches_aabb(from, to, low, high) {
                continue;
            }
            let trace = self.object_mesh_trace(index, &objects.object_draws, prepared);
            // max_distance = 1.0: направление НЕ нормализовано, `Hit::distance` = t ∈ [0,1].
            let Some(hit) = trace.cast(from, direction, 1.0) else {
                continue;
            };
            if hit.distance >= 1.0 {
                continue;
            }
            if best
                .as_ref()
                .is_none_or(|(closest, _, _)| hit.distance < *closest)
            {
                best = Some((hit.distance, name, hit.point));
            }
        }
        best.map(|(_, name, point)| (name, point))
    }
}

/// Параметры слоя `GlassDestruct`, читаемые по именам; нет хотя бы одного — осколков нет.
struct GlassParams {
    min_vel: f32,
    max_vel: f32,
    accel: [f32; 3],
    vel_disp: [f32; 3],
    max_angle_vel: f32,
    friction: f32,
    max_square: f32,
    lifetime: f32,
}

/// Снимает [`GlassParams`] со слоя; `None` — параметры неполные.
fn glass_params(layer: &crate::level::effect_table::EffectDef) -> Option<GlassParams> {
    let single = |key: &str| {
        layer
            .param_named(key)
            .and_then(|values| values.first().copied())
    };
    let triple = |key: &str| {
        layer
            .param_named(key)
            .and_then(|values| <[f32; 3]>::try_from(values).ok())
    };
    let (
        Some(min_vel),
        Some(max_vel),
        Some(accel),
        Some(vel_disp),
        Some(max_angle_vel),
        Some(friction),
        Some(max_square),
        Some(lifetime),
    ) = (
        single("MinVelFactor"),
        single("MaxVelFactor"),
        triple("Accel"),
        triple("VelDisp"),
        single("MaxAngleVel"),
        single("FrictionFactor"),
        single("MaxSquare"),
        single("LifeTime"),
    )
    else {
        return None;
    };
    Some(GlassParams {
        min_vel,
        max_vel,
        accel,
        vel_disp,
        max_angle_vel,
        friction,
        max_square,
        lifetime,
    })
}

/// Треугольники дроу размещения в мировых координатах и индекс дроу-источника каждого.
fn world_triangles(world: &World, draw_indices: &[usize]) -> Vec<(ShardTriangle, usize)> {
    let mut collected: Vec<(ShardTriangle, usize)> = Vec::new();
    for draw_index in draw_indices.iter().copied() {
        let Some(draw) = world.prepared.draws.get(draw_index) else {
            continue;
        };
        let model = glam::Mat4::from_cols_array(&draw.model);
        let vertex = |index: u32| {
            let vertex = &draw.vertices[index as usize];
            (
                model
                    .transform_point3(glam::Vec3::from(vertex.position))
                    .to_array(),
                vertex.uv,
                vertex.lm_uv,
                vertex.normal,
            )
        };
        for corners in draw.indices.chunks_exact(3) {
            let (p0, uv0, lm0, n0) = vertex(corners[0]);
            let (p1, uv1, lm1, n1) = vertex(corners[1]);
            let (p2, uv2, lm2, n2) = vertex(corners[2]);
            collected.push((
                ShardTriangle {
                    position: [p0, p1, p2],
                    uv: [uv0, uv1, uv2],
                    lm_uv: [lm0, lm1, lm2],
                    normal: [n0, n1, n2],
                },
                draw_index,
            ));
        }
    }
    collected
}

/// Мировые треугольники дроу `draws` одной трассой (у каждого дроу своя матрица `model`).
fn draws_trace(draws: impl Iterator<Item = usize>, prepared: &PreparedLevel) -> WorldTrace {
    let mut triangles = Vec::new();
    for draw_index in draws {
        let Some(draw) = prepared.draws.get(draw_index) else {
            continue;
        };
        if draw.indices.is_empty() {
            continue;
        }
        let model = glam::Mat4::from_cols_array(&draw.model);
        let position = |index: u32| {
            model
                .transform_point3(glam::Vec3::from(draw.vertices[index as usize].position))
                .to_array()
        };
        for corners in draw.indices.chunks_exact(3) {
            triangles.push([
                position(corners[0]),
                position(corners[1]),
                position(corners[2]),
            ]);
        }
    }
    WorldTrace::build(triangles)
}
