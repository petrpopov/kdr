//! Бой: разрушения — двери, объекты, осколки, обломки.

use crate::level::scene::*;

impl GameScene {
    /// Матрицы анимируемых деталей на этот кадр — `(индекс дроу, модель)`.
    /// ≙ `DynObject::UpdateAnim`/`RebuildMatrix` ([ПСК `sub_427EE0`], [ДИЗ `0x428090`]):
    /// время в дорожке = `фаза × длительность`, матрица детали = выборка
    /// ([`super::keyanim::KeyTracks::sample_matrix`] ≙ `sub_4282E0`) поверх локальной
    /// матрицы куска. Форсированная дверь не анимируется вовсе — `sub_437120` пропускает
    /// её до цикла ([ДИЗ 0x43712D]), поэтому её пушей нет и остаётся загрузочная матрица.
    pub(in crate::level::scene) fn door_part_pushes(&self) -> Vec<(usize, [f32; 16])> {
        let mut pushes = Vec::new();
        for part in &self.anim_parts {
            // Лифт живёт в СВОЁМ реестре фаз — та же выборка дорожки на
            // `фаза × длительность`, что у створок дверей (ElevatorProperty едет тем же
            // `DynObject::UpdateAnim`).
            let phase = if let Some(door) = self.doors.get(&part.name) {
                if door.forced {
                    continue;
                }
                door.phase_at(self.clock_seconds)
            } else if let Some(lift) = self.lifts.get(&part.name) {
                lift.phase_at(self.clock_seconds)
            } else {
                continue;
            };
            let matrix = part.tracks.sample_matrix(phase * part.tracks.duration());
            for (draw_index, local) in &part.draws {
                let world = mat_mul(&matrix, local);
                pushes.push((*draw_index, engine_matrix3_to_glam(world).to_cols_array()));
            }
        }
        pushes
    }

    /// Модели лежащих предметов ЭТОГО кадра — список для
    /// [`super::gpu::GpuLevel::set_scattered_items`] и источник [`Self::debug_scattered_items`].
    ///
    /// # Откуда зовётся
    ///
    /// [`Self::render`], каждый кадр, до `&mut self.gpu` (тот же порядок, что у дверей и
    /// событийных эффектов); список пушится целиком КАЖДЫЙ кадр, так что пересборка уровня
    /// его не теряет.
    ///
    /// # Как устроено
    ///
    /// `[ДИЗ 0x53DD60]`: запись реестра дропа и модель рождаются ОДНИМ жестом —
    /// `sub_546160` создаёт `ScatteredItem` рядом с записью, `[ДИЗ 0x545B60]`/`sub_401720`:
    /// подъём стирает модель вместе с записью. Здесь то же отношение «реестр — хозяин»:
    /// список строится обходом [`Self::world_drops`], выгляд снятых записей больше нет.
    ///
    /// `[ДИЗ 0x40F350..0x40F632]`: ScatteredItem несёт позицию (z = земля + 0.1,
    /// `sub_40E580` + `[0x682D40]`), случайный поворот `rand01()*100` (`[0x682AC4]`) и
    /// случайный масштаб `1.0 + rand01()` (`[0x68210C]`). Броски делаются ОДИН раз на предмет
    /// (при первом рисовании записи — `[ВЫВ]` решение порта: у оригинала те же формулы в
    /// конструкторе; значения случайны и не совпадают бросок в бросок в любом случае).
    pub(in crate::level::scene) fn scattered_item_frame(
        &mut self,
    ) -> (
        Vec<std::sync::Arc<crate::level::gpu::ScatteredItemKind>>,
        Vec<crate::level::gpu::ScatteredItemDraw>,
    ) {
        // 1. Записи, которых больше нет (подъём, `take_from_ground`), выгляд с собой уносят —
        // как `sub_545B60` -> `sub_401720` у оригинала.
        self.scattered_looks
            .retain(|index, _| self.world_drops.get(*index).is_some());
        // 2. Свежим записям — их случайные угол и масштаб, по одному броску на предмет.
        let fresh: Vec<usize> = self
            .world_drops
            .iter()
            .map(|(index, _)| index)
            .filter(|index| !self.scattered_looks.contains_key(index))
            .collect();
        for index in fresh {
            let rotation_degrees = self.rng.next_f32() * SCATTERED_ROTATION_DEGREES;
            let scale = 1.0 + self.rng.next_f32();
            self.scattered_looks.insert(
                index,
                ScatteredLook {
                    rotation_degrees,
                    scale,
                },
            );
        }
        // 3. Ключ скина каждой записи: `item_model` её табличной строки — то самое
        // `ThingInfo+0x58`, которое оригинал кладёт в имя скина (`sub_537C50`,
        // `[ДИЗ 0x40F350]` + `[ДИЗ 0x537C50]`); у записей без таблицы (деньги, записки)
        // имени нет — сразу fallback `What_is`.
        let primaries: Vec<(usize, String)> = self
            .world_drops
            .iter()
            .map(|(index, ground)| {
                (
                    index,
                    scattered_skin_path(&ground.item, &self.item_tables)
                        .unwrap_or_else(|| WHAT_IS_SKIN_KEY.to_owned()),
                )
            })
            .collect();
        // 4. Виды, ещё не разрешённые на GPU-вход: грузятся лениво, один раз на ключ;
        // промах (файла нет и What_is не открылся) кэшируется тоже — диагностика один раз.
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
            let kind = resolve_scattered_kind(&self.assets, key);
            if kind.is_none() {
                eprintln!("kdr scattered item: skin {key:?} не загрузился -- предмет без модели");
            }
            self.scattered_kinds.insert(key.clone(), kind);
        }
        // 5. Сам список: позиция записи (z на «пол + 0.1»), угол и масштаб из вида записи.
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
            let Some(ground) = self.world_drops.get(*index) else {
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
            });
        }
        // 6. обломки разрушенных объектов — тот же конвейер видов, но
        // летящий обломок отдаёт ТЕКУЩУЮ точку и полный поворот Rz·Ry·Rx
        // ([`Debris::angles`], тик [`Self::advance_destruction`] ≙ sub_4EF230); подъёма
        // «пол + 0.1» у летящего обломка нет — z у него свой, из полёта.
        for debris in &self.debris {
            if !self.scattered_kinds.contains_key(&debris.skin) {
                let kind = resolve_scattered_kind(&self.assets, &debris.skin);
                if kind.is_none() {
                    eprintln!(
                        "kdr scattered debris: skin {:?} не загрузился -- обломок без модели",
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
            });
        }
        (kinds, items)
    }

    /// /M11-fix: everything that happens the moment a body dies -- the scene state that has to
    /// let go of it, and `HumanDeathStrategy`'s own slot 3 (`sub_582180`).
    ///
    /// The gates in [`Self::is_dead`]'s own doc refuse a corpse's ACTIONS; this drops the state
    /// that would otherwise keep pointing at it: the selection (a live run had a body die while
    /// selected, and the next click sent the corpse walking), the leftover move points it died
    /// with, and a walk it was in the middle of.
    ///
    /// # The death strategy itself, in the original's own order
    ///
    /// `sub_582180` runs two inventory passes and only then branches on the entity, and the order
    /// is what makes the passes differ ([`crate::logic::death`]'s module doc): group 6 (the
    /// implants) is destroyed outright, then group 8 (slot 1 to the end, which CONTAINS group 6) is
    /// dropped into the world registry. [`crate::logic::death::die_over_hex`] is both passes plus
    /// the four-draw scatter each dropped item costs, and [`Self::world_drops`] is the registry.
    ///
    /// `torn_apart` is the entity's `0x200000` bit, which the damage pipeline sets when one event
    /// takes [`crate::logic::damage::tears_the_body_apart`]'s worth of points. It decides only
    /// [`crate::logic::death::corpse_fate`]: the loot passes have already run either way. That
    /// contradicts one sentence of `death`'s own module doc ("a body that loses 70 or more in one
    /// hit leaves neither a corpse nor anything on the ground") -- the disassembled order at
    /// `0x582180` puts `sub_53DD60` before the branch, so the drops happen first and the branch
    /// only removes the BODY.
    ///
    /// # What this still does not do
    ///
    /// [`crate::logic::death::CorpseFate::RemovedFromScene`] is RECORDED, not rendered: this port
    /// has no per-character hide in `level/skin_pass.rs` at all, so a torn-apart body keeps its
    /// model and its shadow. Every LOGIC consumer already treats it as gone
    /// ([`Self::is_dead`] gates selection, firing, the MP refill, the AI roster and
    /// [`Self::occupancy_by_hex`]), which is why this is a render debt rather than a rules one.
    /// The entity number itself is never removed -- see [`PopulationPlacement::corpse`].
    /// Blows every door the blast reaches open — the ONE runtime door trigger recon found.
    ///
    /// `sub_430BD0` (the explosion's damage function) is the single caller of
    /// `Entity::ForceOpen` (`sub_4368E0`) in the whole binary; there is no other path from
    /// gameplay to `sub_437170`, and in particular no "the player clicked it" path (see
    /// [`crate::logic::doors`]'s module doc and `docs/audit/recon-doors.md` §7). A door this port
    /// opens therefore stays open: nothing shuts it again, exactly as the original's persistent
    /// `+400` flag arranges.
    ///
    /// Reach is measured from a door's own hex centres with the blast's own radius test
    /// ([`explosion::reaches`]) — the original walks a red-black tree of objects in range and this
    /// port has no such tree, but the RADIUS is the grenade's own, off `grenades.txt`.
    pub(in crate::level::scene) fn blow_doors_open(&mut self, blast: &explosion::Blast) {
        let Self {
            sealed_grid: Some(sealed),
            doors,
            level_objects,
            sound,
            grid_overlay_dirty,
            level_name,
            ..
        } = self
        else {
            return;
        };
        let grid = sealed.door_edges_mut();
        let reached: Vec<(String, [f32; 3])> = doors
            .cells()
            .names()
            .filter_map(|name| {
                doors
                    .cells()
                    .cells(name)
                    .iter()
                    .filter_map(|&(x, y)| grid.hex(x, y).map(|hex| hex.center))
                    .find(|centre| {
                        let (dx, dy, dz) = (
                            centre[0] - blast.point[0],
                            centre[1] - blast.point[1],
                            centre[2] - blast.point[2],
                        );
                        explosion::reaches((dx * dx + dy * dy + dz * dz).sqrt(), blast.radius)
                    })
                    .map(|centre| (name.to_owned(), centre))
            })
            .collect();
        for (name, centre) in reached {
            if !doors.force_open(&name, grid) {
                continue;
            }
            *grid_overlay_dirty = true;
            eprintln!("kdr level {level_name}: blast forced door {name:?} open (sub_4368E0)");
            // Slot 2 of the object's `sounds=`: "started moving, and it was shut"
            // (`sub_426BD0`), played one-shot in `lodinamic` (`sub_410060`).
            let slot = sound::object_motion_slot(0.0);
            let Some(group) = sound::object_slot_group(slot) else {
                continue;
            };
            let Some(name) = level_objects
                .by_name(&name)
                .map(|object| object.sounds[slot].as_str())
                .find(|slot| !slot.is_empty())
            else {
                continue;
            };
            sound.emit_at(group, &sound::plain_variant_path(name), centre);
        }
    }

    /// ≙ фаза 2 `sub_430BD0` — разрушить именованный объект уровня.
    /// `cause` — «чем сломан», только для диагностики и трассы (`"blast"`/`"bullet"`/
    /// `"script"`). Возврат — центр AABB разрушенной записи (то, чем оригинал кормит
    /// `sub_4A0790`), `None` — разрушения не случилось: имени нет, оно не разрушаемо
    /// или уже разрушено ([`objects::LevelObjects::smash`] — тот же гейт `+400`, что у
    /// `sub_4368E0`).
    ///
    /// # Что делает — четыре действия фазы 2, по порядку оригинала
    ///
    /// 1. **Пометить разрушенным** ([`objects::LevelObjects::smash`]) — ЕДИНСТВЕННЫЙ писатель
    ///    флага, как `sub_4368E0` у оригинала; фильтр внутри гарантирует одноразовость.
    /// 2. **Скрыть меш.** У оригинала `sub_4368E0` снимает ви-узел объекта. Здесь —
    ///    опустошение индексов дроу всех размещений этого имени в [`Self::prepared`]
    ///    (индексы даёт [`Self::object_draws`]; индекс размещения == индекс записи
    ///    [`Self::level_objects`] ПОРЯДКОВО — обе стороны строятся из одного
    ///    `document.object_placements` в одном порядке) и [`Self::gpu`]`= None`: следующая сборка
    ///    уровня берёт слепок уже без геометрии — тот же механизм, что у скриптового
    ///    спавна. Трассы (камера/видимость) построены на загрузке и геометрию объекта
    ///    не читают; пуля с KDR-146 ходит по [`Self::object_traces`] — лениво, и для
    ///    разрушенного имени не строится вовсе, так что отдельной чистки не нужно.
    /// 3. **Освободить гексы** — [`doors::Doors::force_open`] по имени, если объект в
    ///    реестре [`doors::DoorCells`] (вся разрушаемая мебель там — «дверь» глазами
    ///    движка), и [`Self::grid_overlay_dirty`]. Это тот же вызов, что и у взрыва дверей.
    /// 4. **Звук + визуал** — по материалу (`crushtype` ↔ материал оригинала `obj+88`:
    ///    Glass→1, Metal→2, Wood→3, Stone→4), гейты — [ДИЗ] switch материала в `sub_4A03B0`,
    ///    чей `default` НЕ порождает ни осколков, ни обломков, ни спрайтов, ни звука:
    ///    * **стекло** идёт веткой системы `"wood_destruct"` ([ДАН] строки `glass_destruct`
    ///      в бинаре нет — «разбивание деревянных ящиков» с одним слоем `GlassDestruct`):
    ///      звук — файл её слоя ([ДАН] `crush/glass_crash_04`); осколки — треугольники меша
    ///      ([`Self::spawn_glass_shards`] ≙ `sub_4D0430`), летят и исчезают по `LifeTime`
    ///      ([`Self::advance_destruction`] ≙ тик `sub_4D1570`);
    ///    * **дерево/металл/камень** — система `"model_destruct"`: спрайтовые слои через
    ///      [`effects::EffectManager::play_destruct`] (набор `sub_4A0790`), звук —
    ///      файл первого слоя с непустым `Sound File` ([ДАН] `crush/wood_crash_01`);
    ///      обломки-СКИНЫ `{материал}_{1..5}.skin` вылетают из объёма части и летят до
    ///      `LifeTime` слоя `ModelDestructEffect` ([`Self::spawn_debris_flight`] ≙
    ///      `sub_4EE760`/`sub_4EF230`), рисуются [`Self::scattered_item_frame`];
    ///    * **взрыв (`blast`)** — материал НЕ определяется (switch оригинала default):
    ///      НЕТ ни осколков, ни обломков, ни спрайтов, ни звука таблицы — ТОЛЬКО
    ///      дополнительный эффект `hit_medium_g_explosion` в центре AABB (хвост
    ///      `sub_4A03B0`: `obj+96 == 1` → `sub_49CE60`, маршрут Ground как у детонации
    ///      гранаты).
    ///
    /// Если звукового слоя в таблице нет — молча без звука (как у порта принято); если
    /// у записи нет `box_size`, центр всё равно берётся из переноса размещения —
    /// [ДАН] все destructible-записи корпуса `box_size` несут (h_house 89/89,
    /// china_town 85/85), fallback по гексам [`doors::DoorCells`] не нужен.
    ///
    /// §A6(п.19) аудита 2026-09-28: применить разрушения ПРОШЛЫХ заходов к свежей
    /// сборке — восстановление класса `sub_436BF0` (оригинал читает секции `levels.dat`
    /// своей карты при входе). Читается память карт
    /// ([`crate::logic::destroyed_memory`] — в процессе она живёт переходами, с диска её
    /// ставит [`crate::logic::levels_dat::restore_if_fresh`]).
    ///
    /// На каждое имя — четыре шага живого разрушения, БЕЗ его effect-хвоста: у входа
    /// никто не видел взрыва, эффекты/звук не переигрываются (как не переигрывает их
    /// оригинал, читающий с диска готовый флаг `+400`):
    ///
    /// 1. флаг `+400` + индекс записи — [`objects::LevelObjects::smash_unconditionally`]
    ///    (сборка свежая, флаг не стоит; запись ищется ЛЮБАЯ — script-ветка destruct
    ///    ломает и записи без прочности, `depot01a` в их числе);
    /// 2. меш НЕ ставить — дроу записи опустошаются в слепке, как у живого разрушения;
    /// 3. клетки ОТКРЫТЬ — реестровым именем ([`doors::Doors::force_open`], алиас бага
    ///    #6b: `depot01a` → клетка `griddoor`), а когда реестр молчит — ПО СЛЕДУ
    ///    размещения ([`placement_trace_cells`] → [`doors::write_edges`] с open), как
    ///    скриптовая ветка [`Self::destruct`];
    /// 4. мемо «уже употреблено» ([`crate::logic::door_memory`]) — гейт юза не спросит
    ///    ключ у уже несуществующей двери.
    pub(in crate::level::scene) fn restore_destroyed_objects(&mut self) {
        let names = crate::logic::destroyed_memory::names_for(&self.level_name);
        if names.is_empty() {
            return;
        }
        let level_name = self.level_name.clone();
        let mut restored = 0usize;
        for name in names {
            // (1) флаг + индекс; имени на этой карте нет (память чужой карты) — молча мимо.
            let Some(placement) = self.level_objects.smash_unconditionally(&name) else {
                continue;
            };
            // (2) скрыть дроу записи — та же пара «индексы дроу → опустошить геометрию»,
            // что у живого разрушения.
            let draw_indices: Vec<usize> = self
                .object_draws
                .get(&placement)
                .into_iter()
                .flatten()
                .copied()
                .collect();
            if !draw_indices.is_empty() {
                let draws = std::sync::Arc::make_mut(&mut self.prepared.draws);
                for draw_index in &draw_indices {
                    draws[*draw_index].indices.clear();
                }
            }
            // (3) открыть клетки: сначала реестр (алиас имени размещения стоит в реестре
            // с загрузки), затем — след размещения.
            let object = self.level_objects.get(placement).cloned();
            let registered = !self.doors.cells().cells(&name).is_empty();
            if registered {
                if let Some(grid) = self.sealed_grid.as_mut() {
                    self.doors.force_open(&name, grid.door_edges_mut());
                }
            } else if let Some(object) = object {
                let cells = self
                    .sealed_grid
                    .as_ref()
                    .map(|grid| placement_trace_cells(grid, &object))
                    .unwrap_or_default();
                if !cells.is_empty() {
                    if let Some(grid) = self.sealed_grid.as_mut() {
                        doors::write_edges(grid.door_edges_mut(), &cells, true);
                    }
                }
            }
            // (4) мемо употребления.
            self.doors.mark_used(&name);
            crate::logic::door_memory::record_used(&name);
            restored += 1;
            eprintln!(
                "kdr level {level_name}: restored destroyed object {name:?} from map memory \
                 (flag+mesh+edges+used, sub_436BF0-class)"
            );
        }
        if restored > 0 {
            self.grid_overlay_dirty = true;
        }
    }

    /// `hitpoint` — точка удара, откуда дует разлёт (`dir = normalize(центр − hitpoint)`):
    /// взрыв даёт [`explosion::Blast::point`], пуля — точку прилёта/пересечения с мешем,
    /// скрипт — `None` (тогда разлёт вертикальный, dir = `0,0,1`).
    pub(in crate::level::scene) fn destroy_object(
        &mut self,
        name: &str,
        cause: &str,
        hitpoint: Option<[f32; 3]>,
    ) -> Option<[f32; 3]> {
        // (1) Фильтр фазы 2 + взведение флага. Одноразовость — здесь. Индекс записи
        // нужен ниже: `sub_4368E0` прячет ви-узел именно НАЙДЕННОЙ сущности, а не всех
        // одноимённых — дубликат имени (edoor×2 на h_house) остаётся стоять.
        let placement = self.level_objects.smash(name)?;
        // §A6(п.19): разрушение пишется в память карт — переживает уход/возврат
        // (в процессе) и levels.dat (на диске), как секция `level_objects_data` оригинала.
        crate::logic::destroyed_memory::record_destroyed(&self.level_name, name);
        let object = self.level_objects.get(placement)?;
        let crush = object.crush_type;
        let at = [object.world.0[12], object.world.0[13], object.world.0[14]];
        let aabb = object.box_aabb();
        // (2а) стекло — собрать мировые треугольники ДО скрытия дроу и нарезать
        // осколки (sub_4D0430); их дроу добавляются к слепку уровня.
        let shards_spawned = if crush == objects::CrushType::Glass {
            self.spawn_glass_shards(placement, name, hitpoint)
        } else {
            0
        };
        // (2) Скрыть меш: опустошить геометрию дроу разрушенной записи в слепке.
        let draw_indices: Vec<usize> = self
            .object_draws
            .get(&placement)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        let mut hidden = 0;
        if !draw_indices.is_empty() {
            let draws = Arc::make_mut(&mut self.prepared.draws);
            for draw_index in &draw_indices {
                draws[*draw_index].indices.clear();
                hidden += 1;
            }
        }
        // Пересборка уровня следующим кадром -- тот же механизм, что у скриптового спавна.
        self.gpu = None;
        // (3) Освободить гексы, если объект их держит, -- `sub_4368E0` + `sub_4370A0`.
        if !self.doors.cells().cells(name).is_empty() {
            if let Some(grid) = self.sealed_grid.as_mut() {
                if self.doors.force_open(name, grid.door_edges_mut()) {
                    self.grid_overlay_dirty = true;
                    eprintln!(
                        "kdr level {}: разрушение {name:?} освободило его гексы (sub_4368E0)",
                        self.level_name
                    );
                }
            }
        }
        // (4а) Звук: файл из данных, не хардкод. Стекло — слой GlassDestruct системы
        // wood_destruct, дерево/металл/камень — первый звучащий слой model_destruct,
        // blast — switch оригинала default: звука таблицы НЕТ (sub_4A03B0).
        let sound_file = match crush {
            objects::CrushType::Glass => self
                .effect_table
                .effects("wood_destruct")
                .iter()
                .find(|def| def.class == "GlassDestruct" && !def.sound.is_empty())
                .map(|def| def.sound.clone()),
            objects::CrushType::Wood | objects::CrushType::Metal | objects::CrushType::Stone => {
                self.effect_table
                    .effects("model_destruct")
                    .iter()
                    .find(|def| !def.sound.is_empty())
                    .map(|def| def.sound.clone())
            }
            _ => None,
        };
        if let Some(file) = sound_file {
            let variant = sound::plain_variant_path(&file);
            self.sound.emit_at(sound::GROUP_AMB_ONETIME, &variant, at);
        }
        // (4б) Спрайтовые слои model_destruct -- набор sub_4A0790, точка = центр AABB.
        // ТОЛЬКО дерево/металл/камень. СТЕКЛО у sub_4A03B0 играет ТОЛЬКО
        // wood_destruct (осколки выше), BLAST у switch default -- ни спрайтов, ни обломков.
        if matches!(
            crush,
            objects::CrushType::Wood | objects::CrushType::Metal | objects::CrushType::Stone
        ) {
            self.effects.play_destruct(
                &self.effect_table,
                "model_destruct",
                at,
                self.clock_seconds,
            );
        }
        // (4в) Обломки-скины: слои ModelDestructEffect, вылет из объёма части, полёт до
        // LifeTime слоя (sub_4EE760/sub_4EF230).
        let debris_spawned = self.spawn_debris_flight(crush, at, aabb, hitpoint, name);
        // (4г) blast — ТОЛЬКО доп. эффект `hit_medium_g_explosion` в центре AABB
        // (sub_4A03B0: `obj+96 == 1` → sub_49CE60, «посадка на землю», маршрут Ground).
        if crush == objects::CrushType::Blast {
            self.play_explosion_effect(BLAST_EFFECT_SYSTEM, at);
        }
        eprintln!(
            "kdr level {}: SMASH {name:?}: материал {crush:?}, центр {at:?}, сломал {cause}, \
             скрыто дроу {hidden}, обломков {debris_spawned}, осколков {shards_spawned}",
            self.level_name,
        );
        // Телеметрия headless-прогона: сценарий ждёт `wait until trace has object_smash`.
        self.note_trace(
            "object_smash",
            None,
            None,
            format!("name={name} crush={crush:?}"),
        );
        Some(at)
    }

    /// ≙ фаза 1 `sub_430BD0` (`0x430D95..0x430EA0`) — площадной скан
    /// разрушаемых объектов вокруг взрыва. Обход идут ВСЕ записи уровня (оригинал сканит
    /// все части сцены, не только реестр проходимости), каждая — по своему AABB
    /// ([`objects::LevelObject::box_aabb`]): предикат
    /// [`explosion::Blast::breaks_body`] — дистанция до коробки, порог `dist <= radius`,
    /// обратный куб, «сила ниже доставленного урона» — и разрушение
    /// ([`Self::destroy_object`]).
    ///
    /// ⚠️ **Бит «разрушаемо взрывом» (бит 2 флагов части, `+80`, из флага `0x100` данных
    /// уровня) портом не парсится** — предикат применяется ко всем destructible; у
    /// оригинала он стоит на каждой разрушаемой части, так что расхождение — только для
    /// данных, где автор снял бит, которых в корпусе не найдено. Записи без `box_size`
    /// пропускаются молча: [ДАН] все destructible-записи h_house (89/89) и china_town
    /// (85/85) габарит несут, фолбэк по гексам [`doors::DoorCells`] не нужен.
    pub(in crate::level::scene) fn smash_destructibles(&mut self, blast: &explosion::Blast) {
        let names: Vec<String> = self
            .level_objects
            .iter()
            .filter(|object| {
                object.is_destructible() && !self.level_objects.is_destroyed(&object.name)
            })
            .filter(|object| {
                object.box_aabb().is_some_and(|(low, high)| {
                    blast.breaks_body(low, high, object.hitpoints.unwrap_or(0))
                })
            })
            .map(|object| object.name.clone())
            .collect();
        let mut smashed = 0usize;
        for name in &names {
            // Точка удара для разлёта осколков/обломков — центр самого взрыва
            // ([`explosion::Blast::point`]).
            if self
                .destroy_object(name, "blast", Some(blast.point))
                .is_some()
            {
                // Ревью считаем ФАКТ разрушения, а не имена -- дубликат имени
                // (обе edoor в радиусе) ломается один раз, второй вызов тихо вернёт None.
                smashed += 1;
            }
        }
        if smashed > 0 {
            eprintln!(
                "kdr level {}: blast smashed {smashed} destructible(s): {:?}",
                self.level_name, names,
            );
        }
    }

    /// ≙ `sub_4D0430` — осколки СТЕКЛА: мировые треугольники меша части,
    /// нарезанные до `MaxSquare` слоя, по осколку на треугольник. Параметры — [ДАН] слой
    /// `GlassDestruct` системы `wood_destruct`, читаются ИМЕНОВАННО
    /// ([`EffectDef::param_named`]): MinVelFactor/MaxVelFactor/Accel/VelDisp/MaxAngleVel/
    /// FrictionFactor/MaxSquare/LifeTime. Пропуск слоя или любого параметра — осколков нет
    /// («нет класса — нет слоя», как у оригинала без строки таблицы).
    ///
    /// Скорость осколка ([ДИЗ] хвост ctor: `v44 = MinVel + rand()·(MaxVel−MinVel)·2⁻¹⁵`,
    /// `v56..40 = dir_k + ξ·VelDisp_k` с `ξ = 1 − rand()·6.1035e-5 ∈ (−1,1]` — случайный
    /// ЗНАК; `vel = speed·normalize(d)`); спин — `ξ·MaxAngleVel` по каждой оси независимо.
    ///
    /// Рендер: НА ОДИН осколок — один дроу в слепке уровня (клон дроу-источника: та же
    /// текстура/состояние/этаж, вершины = ЛОКАЛЬНЫЕ `vi = Pi − центроид` с исходными UV и
    /// нормалями, `indices = [0,1,2]`, матрица `T(центроид)`), имя `shard:{obj}:{i}`;
    /// матрицу `T(pos)·Rz·Ry·Rx` каждый кадр даёт [`Self::shard_pushes`] оверрайдом
    /// (механизм дверей KDR-97). Кап [`SHARD_CAP`] на объект. Возврат — сколько создано.
    pub(in crate::level::scene) fn spawn_glass_shards(
        &mut self,
        placement: usize,
        name: &str,
        hitpoint: Option<[f32; 3]>,
    ) -> usize {
        let Some(layer) = self
            .effect_table
            .effects("wood_destruct")
            .iter()
            .find(|def| def.class == "GlassDestruct")
        else {
            return 0;
        };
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
            eprintln!(
                "kdr level {}: у слоя GlassDestruct неполные параметры -- стекло без осколков",
                self.level_name
            );
            return 0;
        };
        // 1. Треугольники дроу размещения в МИРОВЫХ координатах (вершины дроу локальные,
        // матрица размещения — в `PreparedDraw::model`), с UV/нормалями; за каждым — его
        // дроу-источник: текстура осколка = материал объекта (п.7 контракта).
        let mut collected: Vec<(ShardTriangle, usize)> = Vec::new();
        for draw_index in self
            .object_draws
            .get(&placement)
            .into_iter()
            .flatten()
            .copied()
        {
            let Some(draw) = self.prepared.draws.get(draw_index) else {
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
        if collected.is_empty() {
            return 0;
        }
        // 2. dir по центру AABB ВСЕХ собранных вершин ([ДИЗ] sub_4D0430: sub_4B1D50).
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
        let pieces = subdivide_into_shards(collected, max_square, SHARD_CAP, &mut self.rng);
        let max_area = pieces
            .iter()
            .map(|(triangle, _)| triangle.area())
            .fold(0.0f32, f32::max);
        // 4. Дроу-осколки: клон дроу-источника, вершины ЛОКАЛЬНЫЕ вокруг центроида.
        let base_draw = self.prepared.draws.len();
        let mut draws = self.prepared.draws.to_vec();
        draws.reserve(pieces.len());
        let mut shards = Vec::with_capacity(pieces.len());
        for (index, (triangle, source)) in pieces.into_iter().enumerate() {
            let centroid = [
                (triangle.position[0][0] + triangle.position[1][0] + triangle.position[2][0]) / 3.0,
                (triangle.position[0][1] + triangle.position[1][1] + triangle.position[2][1]) / 3.0,
                (triangle.position[0][2] + triangle.position[1][2] + triangle.position[2][2]) / 3.0,
            ];
            let template = &self.prepared.draws[source];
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
                // Перенос в центроид; кадровые T(pos)·Rz·Ry·Rx дает оверрайд.
                model: glam::Mat4::from_translation(glam::Vec3::from(centroid)).to_cols_array(),
                uv_scale: template.uv_scale,
                state: template.state,
                centroid,
                floor: template.floor,
                stages: template.stages.clone(),
                folds_lightmap: template.folds_lightmap,
                polarity: template.polarity,
            });
            // 5. Скорость/спин осколка ([ДИЗ] хвост sub_4D0430).
            let jitter = [0, 1, 2].map(|axis| (1.0 - 2.0 * self.rng.next_f32()) * vel_disp[axis]);
            let d = normalized3([dir[0] + jitter[0], dir[1] + jitter[1], dir[2] + jitter[2]]);
            let speed = min_vel + self.rng.next_f32() * (max_vel - min_vel);
            let spin = [0, 1, 2].map(|_| (1.0 - 2.0 * self.rng.next_f32()) * max_angle_vel);
            shards.push(Shard {
                draw_index: base_draw + index,
                position: centroid,
                vel: [d[0] * speed, d[1] * speed, d[2] * speed],
                spin,
                accel,
                friction,
                birth: self.clock_seconds,
                lifetime,
            });
        }
        let spawned = shards.len();
        self.prepared.draws = Arc::from(draws);
        self.shards.extend(shards);
        eprintln!(
            "kdr level {}: SHARDS {name}: {spawned} осколков, макс area {max_area:.4} \
             (MaxSquare {max_square})",
            self.level_name,
        );
        spawned
    }

    /// ≙ `sub_4EE760` (ctor обломков) — слои `ModelDestructEffect` системы
    /// `model_destruct`: на КАЖДЫЙ слой своя волна
    /// `N = int(Density·(dx·dy·dz)^¼) + 3` скинов `{материал}_{1..5}.skin`, round-robin по
    /// индексу обломка (первый цикл ctor), позиции — случайно ВНУТРИ объёма части
    /// ([ДИЗ] `sub_4EF4A0`: центр ± половина экстента по каждой оси), скорость —
    /// `normalize(центр − hitpoint)·ExplVelFactor + разброс` ([ДИЗ] цикл скоростей
    /// `0x4EEC90..0x4EED8E`: X и Y — величина `min + random(max−min)` и ОТДЕЛЬНЫЙ бросок
    /// знака (`0x4FABA0` = `1 − rand/16384 ∈ (−1,1]`, минус — менять знак;
    /// `0x4EECB8`/`0x4EED02`), Z — только положительная величина, знакового броска
    /// после `0x4EED33` НЕТ), спин — `U[0..MaxAngleVel]` по оси без знака
    /// (`0x4EEE00..0x4EEE34`, три `sub_4FAB00(param+24)`), старт-углы — `U[0..2π]`
    /// ([ДИЗ] `0x4EEE45/4EEE6C/4EEE7B` передают `0x40C90FDB` = 2π, НЕ π), масштаб и
    /// срок жизни — по формуле ctor, см. [`Debris`].
    ///
    /// Масштаб — ФОРМУЛА ctor, а не `1.0 + rand01()`
    /// [ДИЗ] `0x4EEF04..0x4EEF5B` читает `ScaleFactor` (+0x20), бросает
    /// `random(ScaleFactor)` и считает в DOUBLE `(draw·0.8 + ScaleFactor·0.2)·r`
    /// (`0x68B1F0` = 0.8, `0x682110` = 0.2, `r = (dx·dy·dz)^¼`), затем `cvtpd2ps`.
    /// Промежуточные double сохранены — не только алгебраическая эквивалентность.
    /// Кап [`DEBRIS_CAP`] на объект суммарно. Возврат — сколько.
    pub(in crate::level::scene) fn spawn_debris_flight(
        &mut self,
        crush: objects::CrushType,
        at: [f32; 3],
        aabb: Option<([f32; 3], [f32; 3])>,
        hitpoint: Option<[f32; 3]>,
        name: &str,
    ) -> usize {
        let material = match crush {
            objects::CrushType::Wood => Some("wood"),
            objects::CrushType::Metal => Some("metal"),
            objects::CrushType::Stone => Some("stone"),
            _ => None,
        };
        let Some(material) = material else {
            return 0;
        };
        let layers: Vec<&crate::level::effect_table::EffectDef> = self
            .effect_table
            .effects("model_destruct")
            .iter()
            .filter(|def| def.class == "ModelDestructEffect")
            .collect();
        if layers.is_empty() {
            return 0;
        }
        // Объём части — по |разностям| габарита размещения ([ДИЗ] sub_4EE760:
        // v75 = (dx·dy·dz)^¼; sub_4EF4A0: позиции = центр ± половина экстента). Без
        // `box_size` объёма нет — [ДАН] корпус таких destructible-записей не знает.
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
                if self.debris.len() >= before + DEBRIS_CAP {
                    break;
                }
                let position = [
                    low[0] + self.rng.next_f32() * (high[0] - low[0]),
                    low[1] + self.rng.next_f32() * (high[1] - low[1]),
                    low[2] + self.rng.next_f32() * (high[2] - low[2]),
                ];
                // [ДИЗ 0x4EEC90..0x4EED5B]: X/Y — величина U[min..max] и
                // ОТДЕЛЬНЫЙ бросок знака (`1 − rand/16384` < 0 — минус, порядок бросков
                // и расход те же 5 на обломок: Xmag, Xsign, Ymag, Ysign, Zmag); Z —
                // только положительная величина.
                let mut scatter = [0.0f32; 3];
                for axis in 0..2 {
                    let magnitude = min_vel + self.rng.next_f32() * (max_vel - min_vel);
                    let sign_draw = 1.0 - 2.0 * self.rng.next_f32();
                    scatter[axis] = if sign_draw < 0.0 {
                        -magnitude
                    } else {
                        magnitude
                    };
                }
                scatter[2] = min_vel + self.rng.next_f32() * (max_vel - min_vel);
                let vel = [
                    dir[0] * expl_vel + scatter[0],
                    dir[1] * expl_vel + scatter[1],
                    dir[2] * expl_vel + scatter[2],
                ];
                let angvel = [0, 1, 2]
                    .map(|_| self.rng.next_f32() * max_angle_vel)
                    .map(f32::to_degrees);
                // [ДИЗ 0x4EEE45/4EEE6C/4EEE7B]: 0x40C90FDB = 2π, полный оборот.
                let angles = [0, 1, 2]
                    .map(|_| self.rng.next_f32() * std::f32::consts::TAU)
                    .map(f32::to_degrees);
                // [ДИЗ 0x4EEF04..0x4EEF5B]: double-арифметика ctor —
                // `((draw·0.8) + (SF·0.2))·r`, затем один `cvtpd2ps`.
                let draw = self.rng.next_f32() * scale_factor;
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
                    birth: self.clock_seconds,
                    lifetime,
                });
            }
            if self.debris.len() >= before + DEBRIS_CAP {
                break;
            }
        }
        let spawned = self.debris.len() - before;
        eprintln!(
            "kdr level {}: DEBRIS {name}: {} обломков ({} слоёв ModelDestructEffect, объём^¼ \
             {volume_root:.3})",
            self.level_name,
            spawned,
            layers.len(),
        );
        spawned
    }

    /// Тик ПОЛЁТА осколков и обломков — подшаг кадра, ровно как оригинал:
    /// * осколок ([ДИЗ] `sub_4D1570`): `vel += Accel·dt; vel −= vel·(FrictionFactor·dt)`
    ///   (сопротивление ВОЗДУХУ — земли/столкновений НЕТ вовсе); `pos += vel·dt`;
    ///   ориентация считается в рендере как `Rz·Ry·Rx` от `спин·T`;
    /// * обломок ([ДИЗ] `sub_4EF230`): `vel += Accel·dt; pos += vel·dt + ½·Accel·dt²;
    ///   углы += спин·dt (fmod 2π)`.
    ///
    /// Смерть обоих — `T = clock − birth > LifeTime` слоя: оригинал УДАЛЯЕТ летящий
    /// осколок/обломок (не оседает). Просроченные осколки прячутся нулевой матрицей дроу
    /// (без кадровой перезаписи — рендер пересобирает уровень этим же кадром).
    pub(in crate::level::scene) fn advance_destruction(&mut self, dt: f32) {
        if self.shards.is_empty() && self.debris.is_empty() {
            return;
        }
        let now = self.clock_seconds;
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
        // Смерть по LifeTime (у трёх слоёв обломков сроки разные — 10/7/12 сек).
        // [ДИЗ 0x4EF265]: `comiss age, lifetime` + `jb` — обломок жив, пока
        // `age < lifetime`; на равенстве он ЗАКАНЧИВАЕТСЯ (`mov byte [edi+0x9C], 1`).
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
            let mut draws = self.prepared.draws.to_vec();
            for index in &expired {
                draws[self.shards[*index].draw_index].model = [0.0; 16];
            }
            self.prepared.draws = Arc::from(draws);
            self.gpu = None;
            let survivors = expired.len();
            self.shards
                .retain(|shard| now - shard.birth <= shard.lifetime);
            eprintln!(
                "kdr level {}: осколков истекло {survivors}, живо {}",
                self.level_name,
                self.shards.len()
            );
        }
    }

    /// Матрицы осколков этого кадра — `(индекс дроу, модель)` для
    /// [`super::gpu::GpuLevel::set_draw_model_override`], механизм дверей
    /// `T(pos)·Rz(γ)·Ry(β)·Rx(α)`, где углы = `спин·T`, `T = clock − birth`
    /// ([ДИЗ] `sub_4D1570`: три осевых поворота домножаются в порядке x, y, z —
    /// итог `Rz·Ry·Rx`; углы НЕ интегрируются, fmod 2π). Кадровый список —
    /// [`Self::render`] пушит его целиком, пересборка уровня ничего не теряет.
    pub(in crate::level::scene) fn shard_pushes(&self) -> Vec<(usize, [f32; 16])> {
        let now = self.clock_seconds;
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

    /// «исход 4»: трейс меша destructible-размещения — ЛЕНИВО, по первому
    /// запросу пули, из мировых треугольников его дроу (образец пер-объектного трейса —
    /// дверный [`Self::vision_occluded`]/`door_vision`). Кэш не инвалидируется никогда:
    /// геометрия объекта статична, а разрушенные имена в запрос не попадают (гейт
    /// [`Self::destructible_mesh_hit`]).
    pub(in crate::level::scene) fn object_mesh_trace(&mut self, placement: usize) -> &WorldTrace {
        self.object_traces.entry(placement).or_insert_with(|| {
            let mut triangles = Vec::new();
            for draw_index in self
                .object_draws
                .get(&placement)
                .into_iter()
                .flatten()
                .copied()
            {
                let Some(draw) = self.prepared.draws.get(draw_index) else {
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
        })
    }

    /// «исход 4» ≙ исход трассы оригинала «4 = именованный объект»: ближайшее
    /// пересечение отрезка `from → to` с мешом ЦЕЛОГО destructible-объекта. Отсев —
    /// [`segment_touches_aabb`] по габариту размещения; среди зацепивших берется
    /// БЛИЖАЙШИЙ (`t` вдоль отрезка, строго внутри). Возврат — `(имя, точка)` или `None`.
    pub(in crate::level::scene) fn destructible_mesh_hit(
        &mut self,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Option<(String, [f32; 3])> {
        let candidates: Vec<(usize, String, [f32; 3], [f32; 3])> = self
            .level_objects
            .iter()
            .enumerate()
            .filter(|(_, object)| {
                object.is_destructible() && !self.level_objects.is_destroyed(&object.name)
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
            let trace = self.object_mesh_trace(index);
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
