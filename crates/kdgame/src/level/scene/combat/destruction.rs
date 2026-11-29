//! Бой: разрушения — двери, объекты, осколки, обломки.

use crate::level::scene::*;

/// Заводская «неразрушаемая» прочность части ({ДАН} `hitpoints = 10000`): бит разрушаемости у такой части не взводится.
const UNBREAKABLE_HITPOINTS: i32 = 10_000;

impl GameScene {
    /// Матрицы анимируемых деталей на этот кадр — `(индекс дроу, модель)`. ≙ `DynObject::UpdateAnim`/`RebuildMatrix` ({ПСК `sub_427EE0`}, {ДИЗ `0x428090`}): время в дорожке = `фаза × длительность`, матрица детали = выборка ([`crate::data::level::keyanim::KeyTracks::sample_matrix`] ≙ `sub_4282E0`) поверх локальной матрицы куска.
    /// Форсированная дверь не анимируется вовсе: `sub_437120` пропускает её до цикла ({ДИЗ 0x43712D}), пушей нет, остаётся загрузочная матрица.
    pub(in crate::level::scene) fn door_part_pushes(&self) -> Vec<(usize, [f32; 16])> {
        let mut pushes = Vec::new();
        for part in &self.objects.anim_parts {
            // Лифт живёт в СВОЁМ реестре фаз — та же выборка дорожки на `фаза × длительность`, что у створок (ElevatorProperty едет тем же `DynObject::UpdateAnim`).
            let phase = if let Some(door) = self.objects.doors.get(&part.name) {
                if door.forced {
                    continue;
                }
                door.phase_at(self.world.clock_seconds)
            } else if let Some(lift) = self.objects.lifts.get(&part.name) {
                lift.phase_at(self.world.clock_seconds)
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

    /// Модели лежащих предметов и обломков ЭТОГО кадра — см. [`Destruction::scattered_item_frame`]; сцена отдаёт реестр дропа, таблицы, ассеты и генератор.
    pub(in crate::level::scene) fn scattered_item_frame(
        &mut self,
    ) -> (
        Vec<std::sync::Arc<crate::level::gpu::ScatteredItemKind>>,
        Vec<crate::level::gpu::ScatteredItemDraw>,
    ) {
        let (mut kinds, mut items) = self.destruction.scattered_item_frame(
            &self.objects.drops,
            &self.level.item_tables,
            &self.level.assets,
            &mut self.world.rng,
        );
        // Летящие модели-трассеры (ракета, плазменный шар, граната подствольника) — тем же проходом скинов: слот 2 `sub_4DEE10`/`sub_4E6C60` сабмитит модель в список рендера сцены каждый кадр полёта.
        let draws = self
            .audio
            .effects
            .model_tracer_draws(self.world.clock_seconds);
        for draw in draws {
            let path = format!("animations/skins/items/{}", draw.skin).to_lowercase();
            let kind = self
                .destruction
                .tracer_kinds
                .entry(path.clone())
                .or_insert_with(|| {
                    let kind = build_item_kind(&self.level.assets, &path, &format!("tracer:{path}"))
                        .map(std::sync::Arc::new);
                    if kind.is_none() {
                        eprintln!("kdrport effects: tracer model skin {path:?} не загрузился -- модель не рисуется");
                    }
                    kind
                });
            let Some(kind) = kind.as_ref() else {
                continue;
            };
            if !kinds.iter().any(|seen| std::sync::Arc::ptr_eq(seen, kind)) {
                kinds.push(kind.clone());
            }
            let matrix = glam::Mat4::from_cols_array(&draw.matrix);
            items.push(crate::level::gpu::ScatteredItemDraw {
                kind: kind.key.clone(),
                position: matrix.w_axis.truncate().to_array(),
                rotation_degrees: 0.0,
                tilt_y_degrees: 0.0,
                tilt_x_degrees: 0.0,
                scale: 1.0,
                basis: Some([
                    matrix.x_axis.truncate().to_array(),
                    matrix.y_axis.truncate().to_array(),
                    matrix.z_axis.truncate().to_array(),
                ]),
            });
        }
        (kinds, items)
    }

    /// Распахивает каждую дверь, которой достаёт взрыв — ЕДИНСТВЕННЫЙ рантайм-триггер дверей:
    /// `sub_430BD0` (урон взрыва) — единственный вызывающий `Entity::ForceOpen` (`sub_4368E0`),
    /// пути «игрок кликнул» к `sub_437170` в бинаре нет ([`crate::logic::doors`]). Открытая
    /// остаётся открытой (постоянный флаг `+400`). Открываются только пробитые: [`Self::blast_door_names`] (радиус до коробки, затухание, прочность `hitpoints`).
    pub(in crate::level::scene) fn blow_doors_open(&mut self, blast: &explosion::Blast) {
        // {ПСК sub_430BD0} Дверь открывает ТОТ ЖЕ отбор, что ломает мебель: бит разрушаемости, дистанция до коробки, затухание `1/d³` и прочность ниже доставленного урона. Дверь, которую взрыв «достаёт» радиусом, но не пробивает, стоит (`ForceOpen` зовётся только для имён из этого отбора).
        let breakable = self.blast_door_names(blast);
        // {ДИЗ game.exe 1.8} У доремастера взрыв двери — то же разрушение, что у мебели:
        // `sub_4A80A0` собирает пробитые имена и отдаёт каждое слушателю `DamagerImp::DSBridge`
        // (слот 2 `sub_518CC0` → `sub_5015A0`: множество разрушенных `dword_6CDD90`), кусок
        // `level_objects_data` секции карты в `levels.dat` уносит его, вход снимает объект снова
        // (`sub_501400` → `sub_4AA0D0`). У kdgame каталог `levels.dat` не читается — взорванная
        // дверь ремастера запирается каждый заход, в память она не идёт.
        let remember_blown = self.keeps_doors_open();
        let Self {
            overlay:
                GridOverlay {
                    dirty: grid_overlay_dirty,
                    ..
                },
            objects:
                WorldObjects {
                    doors,
                    level: level_objects,
                    ..
                },
            audio: AudioOut { sound, .. },
            level: LevelData {
                name: level_name, ..
            },
            world:
                World {
                    sealed_grid: Some(sealed),
                    ..
                },
            ..
        } = self
        else {
            return;
        };
        let grid = sealed.door_edges_mut();
        let reached: Vec<(String, [f32; 3])> = doors
            .cells()
            .names()
            .filter(|name| breakable.iter().any(|broken| broken == name))
            .filter_map(|name| {
                // Центр первой клетки — только место звука; отбор по дальности и прочности сделан выше.
                doors
                    .cells()
                    .cells(name)
                    .iter()
                    .find_map(|&(x, y)| grid.hex(x, y).map(|hex| hex.center))
                    .map(|centre| (name.to_owned(), centre))
            })
            .collect();
        let mut blown: Vec<String> = Vec::new();
        for (name, centre) in reached {
            if !doors.force_open(&name, grid) {
                continue;
            }
            blown.push(name.clone());
            *grid_overlay_dirty = true;
            eprintln!("kdrport level {level_name}: blast forced door {name:?} open (sub_4368E0)");
            if remember_blown {
                crate::logic::destroyed_memory::record_destroyed(level_name, &name);
                eprintln!(
                    "kdrport level {level_name}: blown door {name:?} stays destroyed for the next \
                     visit (levels.dat level_objects_data, sub_518CC0)"
                );
            }
            // Слот 2 `sounds=` объекта: «начал двигаться, и был закрыт» (`sub_426BD0`), играется одноразово в `lodinamic` (`sub_410060`).
            let slot = sound::object_motion_slot(0.0);
            sound.stop_loop(sound::object_loop_key(&name));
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
        if !blown.is_empty() {
            // Зелёная зона залита в мире с закрытой дверью; выбитая створка снимается с экрана, а не остаётся нарисованной закрытой.
            self.overlay.anchored = None;
            self.hide_blown_door_meshes(&blown);
        }
    }

    /// Выбитый взрывом объект исчезает с экрана целиком: сущность оригинала — владелец ВСЕХ деталей с этим `Name` (конструктор `sub_436100` обходит диапазон деталей и пишет себя в каждую, `+2216`), `Entity::ForceOpen` открывает клетки владельца, а нарисованные детали снимает визуал разрушения {ДИЗ 0x430BD0 → 0x4A03B0}. Без этого створка/стекло/мебель оставались нарисованными поверх открытых клеток. Лифт вне игры: его клетки ездят, меш остаётся.
    fn hide_blown_door_meshes(&mut self, names: &[String]) {
        let mut hid = false;
        for name in names {
            if self.objects.lifts.contains_key(name) {
                continue;
            }
            hid |= self.hide_placements_named(name) > 0;
        }
        if hid {
            // Пересборка уровня следующим кадром — тот же механизм, что у разрушения.
            self.world.invalidate_gpu();
        }
    }

    /// Опустошает геометрию ВСЕХ размещений имени `name` в слепке уровня; возвращает, сколько дроу очищено. Детали одного имени — один объект ([`Self::hide_blown_door_meshes`]), поэтому прятать только первое размещение нельзя: остальные детали (башня машины, вторая створка, соседняя панель) оставались стоять.
    pub(in crate::level::scene) fn hide_placements_named(&mut self, name: &str) -> usize {
        let placements: Vec<usize> = self
            .objects
            .level
            .iter()
            .enumerate()
            .filter(|(_, object)| object.name.eq_ignore_ascii_case(name))
            .map(|(index, _)| index)
            .collect();
        let mut cleared = 0;
        for placement in placements {
            let Some(draw_indices) = self.objects.object_draws.get(&placement) else {
                continue;
            };
            let draws = Arc::make_mut(&mut self.world.prepared.draws);
            for draw_index in draw_indices {
                if !draws[*draw_index].indices.is_empty() {
                    draws[*draw_index].indices.clear();
                    cleared += 1;
                }
            }
        }
        cleared
    }

    /// Разрушения ПРОШЛЫХ заходов на свежую
    /// сборку — класс `sub_436BF0` (оригинал читает секции `levels.dat` при входе; память —
    /// [`crate::logic::destroyed_memory`], с диска [`crate::logic::levels_dat::restore_if_fresh`]).
    /// На имя — шаги 1–4 БЕЗ эффектов (никто не видел взрыва): флаг `+400`
    /// ([`objects::LevelObjects::smash_unconditionally`], ищется ЛЮБАЯ запись, `depot01a` в их
    /// числе); меш не ставить; клетки ОТКРЫТЬ ([`doors::Doors::force_open`], алиас `depot01a` →
    /// `griddoor`; при молчании реестра — по следу размещения [`placement_trace_cells`] →
    /// [`doors::write_edges`]); мемо [`crate::logic::door_memory`] — юз не спросит ключ у
    /// несуществующей двери.
    pub(in crate::level::scene) fn restore_destroyed_objects(&mut self) {
        let names = crate::logic::destroyed_memory::names_for(&self.level.name);
        if names.is_empty() {
            return;
        }
        let level_name = self.level.name.clone();
        let mut restored = 0usize;
        for name in names {
            // (1) флаг + индекс; имени на этой карте нет (память чужой карты) — молча мимо.
            let Some(placement) = self.objects.level.smash_unconditionally(&name) else {
                continue;
            };
            // (2) скрыть дроу всех размещений имени — тот же вызов, что у живого разрушения.
            self.hide_placements_named(&name);
            // (3) открыть клетки: сначала реестр (алиас имени размещения стоит в реестре с загрузки), затем след размещения.
            let object = self.objects.level.get(placement).cloned();
            let registered = !self.objects.doors.cells().cells(&name).is_empty();
            if registered {
                if let Some(grid) = self.world.sealed_grid.as_mut() {
                    self.objects.doors.force_open(&name, grid.door_edges_mut());
                }
            } else if let Some(object) = object {
                let cells = self
                    .world
                    .sealed_grid
                    .as_ref()
                    .map(|grid| placement_trace_cells(grid, &object))
                    .unwrap_or_default();
                if !cells.is_empty() {
                    if let Some(grid) = self.world.sealed_grid.as_mut() {
                        doors::write_edges(grid.door_edges_mut(), &cells, true);
                    }
                }
            }
            // (4) мемо употребления.
            self.objects.doors.mark_used(&name);
            crate::logic::door_memory::record_used(&name);
            restored += 1;
            eprintln!(
                "kdrport level {level_name}: restored destroyed object {name:?} from map memory \
                 (flag+mesh+edges+used, sub_436BF0-class)"
            );
        }
        if restored > 0 {
            self.overlay.invalidate();
        }
    }

    /// Шаг (4) [`Self::destroy_object`] — звук и визуал разрушения по материалу (`sub_4A03B0`, зовётся хвостом фазы 2 `sub_430BD0` после `sub_4368E0` для ЛЮБОЙ причины, скриптовой тоже). Осколки стекла сюда не входят: их режут из меша ДО скрытия. Возврат — число обломков-скинов.
    pub(in crate::level::scene) fn play_destruction_effects(
        &mut self,
        crush: objects::CrushType,
        at: [f32; 3],
        aabb: Option<([f32; 3], [f32; 3])>,
        hitpoint: Option<[f32; 3]>,
        name: &str,
    ) -> usize {
        // (4а) Звук: файл из данных, не хардкод. Стекло — слой GlassDestruct системы wood_destruct, дерево/металл/камень — первый звучащий слой model_destruct, blast — switch оригинала default: звука таблицы НЕТ (sub_4A03B0).
        let sound_file = match crush {
            objects::CrushType::Glass => self
                .audio
                .effect_table
                .effects("wood_destruct")
                .iter()
                .find(|def| def.class == "GlassDestruct" && !def.sound.is_empty())
                .map(|def| def.sound.clone()),
            objects::CrushType::Wood | objects::CrushType::Metal | objects::CrushType::Stone => {
                self.audio
                    .effect_table
                    .effects("model_destruct")
                    .iter()
                    .find(|def| !def.sound.is_empty())
                    .map(|def| def.sound.clone())
            }
            _ => None,
        };
        if let Some(file) = sound_file {
            let variant = sound::plain_variant_path(&file);
            self.audio
                .sound
                .emit_at(sound::GROUP_AMB_ONETIME, &variant, at);
        }
        // (4б) Спрайтовые слои model_destruct — набор sub_4A0790, точка = центр AABB. ТОЛЬКО дерево/металл/камень: стекло у sub_4A03B0 играет только wood_destruct (осколки выше), blast (switch default) — ни спрайтов, ни обломков.
        if matches!(
            crush,
            objects::CrushType::Wood | objects::CrushType::Metal | objects::CrushType::Stone
        ) {
            self.audio.effects.play_destruct(
                &self.audio.effect_table,
                "model_destruct",
                at,
                self.world.clock_seconds,
            );
        }
        // (4г) blast — ТОЛЬКО доп. эффект `hit_medium_g_explosion` в центре AABB (sub_4A03B0: `obj+96 == 1` → sub_49CE60, «посадка на землю», маршрут Ground).
        if crush == objects::CrushType::Blast {
            self.play_explosion_effect(BLAST_EFFECT_SYSTEM, at);
        }
        // (4в) Обломки-скины: слои ModelDestructEffect, вылет из объёма части, полёт до LifeTime слоя (sub_4EE760/sub_4EF230).
        self.spawn_debris_flight(crush, at, aabb, hitpoint, name)
    }

    /// ≙ фаза 2 `sub_430BD0` — разрушить именованный объект. `cause` (`blast`/`bullet`/`script`) —
    /// для трассы. Возврат — центр AABB разрушенной записи (кормит `sub_4A0790`); `None` — имени
    /// нет, не разрушаемо или уже разрушено (гейт `+400`, как у `sub_4368E0`,
    /// [`objects::LevelObjects::smash`]). Порядок оригинала:
    /// 1. Пометить ([`objects::LevelObjects::smash`]) — единственный писатель флага, как
    ///    `sub_4368E0`. 2. Скрыть меш (у оригинала `sub_4368E0` снимает ви-узел): опустошить
    ///    индексы дроу размещений имени в [`World::prepared`] ([`WorldObjects::object_draws`]; индекс
    ///    размещения == индекс [`WorldObjects::level`], оба из одного `document.object_placements`)
    ///    и [`World::gpu`]`= None` — как скриптовый спавн; трассы построены на загрузке, пуля ходит
    ///    по [`Destruction::object_traces`] (для разрушенного имени не строится). 3. Освободить гексы —
    ///    [`doors::Doors::force_open`], если объект в [`doors::DoorCells`] (разрушаемая мебель там
    ///    — «дверь» движка), и [`GridOverlay::dirty`].
    /// 4. Звук + визуал по материалу (`crushtype` ↔ `obj+88`: Glass→1, Metal→2, Wood→3, Stone→4;
    ///    {ДИЗ} switch в `sub_4A03B0`, `default` не даёт ничего): стекло — система
    ///    `"wood_destruct"` ({ДАН} `glass_destruct` в бинаре нет), звук слоя ({ДАН}
    ///    `crush/glass_crash_04`), осколки [`Self::spawn_glass_shards`] ≙ `sub_4D0430`, тик
    ///    [`Self::advance_destruction`] ≙ `sub_4D1570`; дерево/металл/камень — `"model_destruct"`:
    ///    спрайты [`effects::EffectManager::play_destruct`] (`sub_4A0790`), звук первого слоя с
    ///    `Sound File` ({ДАН} `crush/wood_crash_01`), обломки-СКИНЫ [`Self::spawn_debris_flight`] ≙
    ///    `sub_4EE760`/`sub_4EF230`, рисуются [`Self::scattered_item_frame`]; взрыв (`blast`) —
    ///    материал не определяется, только `hit_medium_g_explosion` в центре AABB (хвост
    ///    `sub_4A03B0`: `obj+96 == 1` → `sub_49CE60`, маршрут Ground). Нет звукового слоя — без
    ///    звука; `box_size` несут все destructible-записи ({ДАН} h_house 89/89, china_town 85/85).
    ///    `hitpoint` — точка удара, откуда дует разлёт (`dir = normalize(центр − hitpoint)`): взрыв даёт [`explosion::Blast::point`], пуля — точку прилёта/пересечения с мешем, скрипт — `None` (разлёт вертикальный, dir = `0,0,1`).
    pub(in crate::level::scene) fn destroy_object(
        &mut self,
        name: &str,
        cause: &str,
        hitpoint: Option<[f32; 3]>,
    ) -> Option<[f32; 3]> {
        // (1) Фильтр фазы 2 + взведение флага; одноразовость здесь. Индекс записи нужен ниже: `sub_4368E0` прячет ви-узел именно НАЙДЕННОЙ сущности, а не всех одноимённых — дубликат имени (edoor×2 на h_house) остаётся стоять.
        let placement = self.objects.level.smash(name)?;
        // Разрушение пишется в память карт — переживает уход/возврат (в процессе) и levels.dat (на диске), как секция `level_objects_data` оригинала.
        crate::logic::destroyed_memory::record_destroyed(&self.level.name, name);
        let object = self.objects.level.get(placement)?;
        let crush = object.crush_type;
        let at = [object.world.0[12], object.world.0[13], object.world.0[14]];
        let aabb = object.box_aabb();
        // (2а) Стекло: собрать мировые треугольники ДО скрытия дроу и нарезать осколки (sub_4D0430); их дроу добавляются к слепку уровня.
        let brawl_hidden = self.inflight.brawl_presentation_hidden;
        let shards_spawned = if !brawl_hidden && crush == objects::CrushType::Glass {
            self.spawn_glass_shards(placement, name, hitpoint)
        } else {
            0
        };
        // (2) Скрыть меш: опустошить геометрию дроу ВСЕХ размещений имени (детали одной сущности), а не только найденной первой — иначе остальные части (башня танка, вторая створка) остаются нарисованными.
        let hidden = self.hide_placements_named(name);
        // Пересборка уровня следующим кадром — механизм скриптового спавна.
        self.world.invalidate_gpu();
        // (3) Освободить гексы, если объект их держит, — `sub_4368E0` + `sub_4370A0`.
        if !self.objects.doors.cells().cells(name).is_empty() {
            if let Some(grid) = self.world.sealed_grid.as_mut() {
                if self.objects.doors.force_open(name, grid.door_edges_mut()) {
                    self.overlay.invalidate();
                    eprintln!(
                        "kdrport level {}: разрушение {name:?} освободило его гексы (sub_4368E0)",
                        self.level.name
                    );
                }
            }
        }
        let debris_spawned = if brawl_hidden {
            0
        } else {
            self.play_destruction_effects(crush, at, aabb, hitpoint, name)
        };
        eprintln!(
            "kdrport level {}: SMASH {name:?}: материал {crush:?}, центр {at:?}, сломал {cause}, \
             скрыто дроу {hidden}, обломков {debris_spawned}, осколков {shards_spawned}",
            self.level.name,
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

    /// Имена объектов, которые взрыв ПРОБИВАЕТ: разрушаемая запись ещё цела, взрыв достаёт её коробку, а прочность ниже доставленного (с затуханием) урона ([`explosion::Blast::breaks_body`]). Один отбор на разрушение и на открытие дверей.
    fn blast_breakable_names(&self, blast: &explosion::Blast) -> Vec<String> {
        self.objects
            .level
            .iter()
            .filter(|object| {
                object.is_destructible() && !self.objects.level.is_destroyed(&object.name)
            })
            .filter(|object| {
                object.box_aabb().is_some_and(|(low, high)| {
                    blast.breaks_body(low, high, object.hitpoints.unwrap_or(0))
                })
            })
            .map(|object| object.name.clone())
            .collect()
    }

    /// Имена, которые взрыв открывает как двери: бит разрушаемости части стоит, когда `hitpoints` заданы и не равны заводским `10000` ([`objects::LevelObject::is_destructible`]: бит `0x100` данных), материал разрушения при этом не нужен — стекло `police_dept` держит `800` и без него.
    /// Дальше тот же отбор, что у разрушения: коробка, затухание, прочность ниже доставленного ([`explosion::Blast::breaks_body`]).
    fn blast_door_names(&self, blast: &explosion::Blast) -> Vec<String> {
        self.objects
            .level
            .iter()
            .filter(|object| {
                object
                    .hitpoints
                    .is_some_and(|points| points > 0 && points != UNBREAKABLE_HITPOINTS)
            })
            .filter(|object| {
                object.box_aabb().is_some_and(|(low, high)| {
                    blast.breaks_body(low, high, object.hitpoints.unwrap_or(0))
                })
            })
            .map(|object| object.name.clone())
            .collect()
    }

    /// ≙ фаза 1 `sub_430BD0` (`0x430D95..0x430EA0`) — площадной скан разрушаемых объектов вокруг взрыва. Обход идут ВСЕ записи уровня (оригинал сканит все части сцены, не только реестр проходимости), каждая по своему AABB ([`objects::LevelObject::box_aabb`]): предикат [`explosion::Blast::breaks_body`] — дистанция до коробки, порог `dist <= radius`, обратный куб, «сила ниже доставленного урона» — и разрушение ([`Self::destroy_object`]).
    /// ⚠️ Бит «разрушаемо взрывом» (бит 2 флагов части, `+80`, из флага `0x100` данных уровня) порт не парсит — предикат применяется ко всем destructible; у оригинала бит стоит на каждой разрушаемой части, расхождение — только для данных, где автор его снял (в корпусе не найдено).
    /// Записи без `box_size` пропускаются молча: {ДАН} все destructible-записи h_house (89/89) и china_town (85/85) габарит несут, фолбэк по гексам [`doors::DoorCells`] не нужен.
    /// Возвращает строку для журнала взрыва ([`Self::blast_objects_report`]), снятую ДО разрушения.
    pub(in crate::level::scene) fn smash_destructibles(
        &mut self,
        blast: &explosion::Blast,
    ) -> String {
        let report = self.blast_objects_report(blast);
        let names = self.blast_breakable_names(blast);
        let mut smashed = 0usize;
        for name in &names {
            // Точка удара для разлёта осколков/обломков — центр самого взрыва ([`explosion::Blast::point`]).
            if self
                .destroy_object(name, "blast", Some(blast.point))
                .is_some()
            {
                // Считаем ФАКТ разрушения, а не имена: дубликат имени (обе edoor в радиусе) ломается один раз, второй вызов тихо вернёт None.
                smashed += 1;
            }
        }
        if smashed > 0 {
            eprintln!(
                "kdrport level {}: blast smashed {smashed} destructible(s): {:?}",
                self.level.name, names,
            );
        }
        report
    }

    /// Диагностика порта к строке `BOOM`: сколько целых разрушаемых объектов в радиусе и ближайший из них с итогом предиката фазы 1 (дистанция до коробки, доставленный с затуханием урон, прочность `hitpoints`). Без этого «стекло не разбилось» в логе не отличить от «стекло не попало в радиус».
    fn blast_objects_report(&self, blast: &explosion::Blast) -> String {
        let mut in_reach = 0usize;
        let mut nearest: Option<(f32, f32, i32, &str, bool)> = None;
        for object in self.objects.level.iter() {
            if !object.is_destructible() || self.objects.level.is_destroyed(&object.name) {
                continue;
            }
            let Some((low, high)) = object.box_aabb() else {
                continue;
            };
            let Some((distance, delivered)) = blast.delivered_to_box(low, high) else {
                continue;
            };
            in_reach += 1;
            if nearest.is_none_or(|(best, ..)| distance < best) {
                let strength = object.hitpoints.unwrap_or(0);
                let breaks = blast.breaks_body(low, high, strength);
                nearest = Some((distance, delivered, strength, &object.name, breaks));
            }
        }
        match nearest {
            None => "objects in reach 0".to_owned(),
            Some((distance, delivered, strength, name, breaks)) => format!(
                "objects in reach {in_reach}, nearest {name:?} at {distance:.2}: delivered \
                 {delivered:.1} vs hitpoints {strength} -> {}",
                if breaks { "breaks" } else { "holds" }
            ),
        }
    }

    /// Осколки стекла разрушенного размещения — см. [`Destruction::spawn_glass_shards`]. Возврат — сколько создано.
    pub(in crate::level::scene) fn spawn_glass_shards(
        &mut self,
        placement: usize,
        name: &str,
        hitpoint: Option<[f32; 3]>,
    ) -> usize {
        let draw_indices = self
            .objects
            .object_draws
            .get(&placement)
            .map_or(&[][..], Vec::as_slice);
        self.destruction.spawn_glass_shards(
            &mut self.world,
            &self.audio.effect_table,
            draw_indices,
            &self.level.name,
            name,
            hitpoint,
        )
    }

    /// Обломки разрушенного объекта — см. [`Destruction::spawn_debris_flight`]. Возврат — сколько создано.
    pub(in crate::level::scene) fn spawn_debris_flight(
        &mut self,
        crush: objects::CrushType,
        at: [f32; 3],
        aabb: Option<([f32; 3], [f32; 3])>,
        hitpoint: Option<[f32; 3]>,
        name: &str,
    ) -> usize {
        self.destruction.spawn_debris_flight(
            &mut self.world,
            &self.audio.effect_table,
            &self.level.name,
            DebrisBurst {
                crush,
                at,
                aabb,
                hitpoint,
                name,
            },
        )
    }

    /// Тик полёта осколков и обломков — см. [`Destruction::advance_destruction`].
    pub(in crate::level::scene) fn advance_destruction(&mut self, dt: f32) {
        self.destruction
            .advance_destruction(dt, &mut self.world, &self.level.name);
    }

    /// Матрицы осколков этого кадра — см. [`Destruction::shard_pushes`]; пушит [`Self::render`].
    pub(in crate::level::scene) fn shard_pushes(&self) -> Vec<(usize, [f32; 16])> {
        self.destruction.shard_pushes(self.world.clock_seconds)
    }

    /// «Исход 4» — ближайшее пересечение отрезка с мешем целого destructible-объекта, см. [`Destruction::destructible_mesh_hit`].
    pub(in crate::level::scene) fn destructible_mesh_hit(
        &mut self,
        from: [f32; 3],
        to: [f32; 3],
    ) -> Option<(String, [f32; 3])> {
        self.destruction
            .destructible_mesh_hit(&self.objects, &self.world.prepared, from, to)
    }
}
