//! Геометрия трассировки: заслон, игровая трасса, просвет камеры, видимость, непрозрачные треугольники.

use super::*;

/// Твёрдые мировые треугольники, против которых трассируется луч окклюзии ореола. Берётся только НЕПРОЗРАЧНАЯ геометрия уровня в мировом пространстве. Исключены, каждое по своей причине:
/// - прозрачные и аддитивные draw'ы: светящийся квад лампы — ровно то, на чём стоит ореол, он не должен его блокировать (чтение порта нерешённой маски трассировки оригинала; `logic::world_trace`);
/// - `surfaceparam nonsolid` — шипнутый флаг геометрии, не участвующей в коллизии;
/// - skybox: следует за камерой и закрыл бы всё;
/// - каждая грань `general/basis` с индексом этажа `> 1`: индекс `2` значит «собственный потолочный колпак уровня», а не настоящий второй этаж (факт корпуса — [`gameplay_trace_geometry`], то же исключение по той же причине): `sub_41DB40` метит такую грань битом флага 4, и `sub_425B50` пропускает треугольник при `(flags & tracer_mask) != 0` — маска трассера ореола 23 содержит 4. Замер на `h_house`: без этого 18 из 24 ореолов читаются закрытыми для обзорной камеры, каждый — потолком, которого кадр даже не рисует.
pub(super) fn occlusion_geometry(prepared: &PreparedLevel) -> WorldTrace {
    WorldTrace::build(opaque_triangles(prepared, TraceMask::OPAQUE_GROUND, &[]))
}

/// Твёрдая геометрия уровня для настоящей трассировки луча `logic::pick::pick_ray_world` (заменила марш по полю высот, на который выбор откатывался). Проверка линии видимости эту геометрию больше НЕ использует: разведка установила правило граней запроса видимости ({ДИЗ sub_581CA0}/{ДИЗ sub_425B50}, [`vision_trace_geometry`]), и оно НЕ правило этой маски — видимость строит [`vision_trace_geometry`].
///
/// Намеренно СВОЙ, ОТДЕЛЬНЫЙ [`WorldTrace`], а не доля `occlusion_geometry`: [`GpuLevel`] (где живёт `occlusion_geometry`) существует только при наличии устройства рендера, а эта нужна сразу при загрузке [`crate::level::scene::GameScene`], только на CPU, как все прочие поля, строимые при загрузке.
///
/// Исключает индекс этажа `> 1` (`exclude_upper_floors = true`), как правило `occlusion_geometry`: первый вариант функции оставлял крыши в расчёте, что настоящий верхний этаж должен блокировать луч, — для этих данных теория неверна: находка об индексе этажа basis (`recon/…`, память крейта `kdr-basis-face-floor-index`) — индекс `2` значит «собственный потолочный колпак уровня», а не «второй этаж»; каждая шипнутая карта использует `{1, 2}` ровно так, без третьего значения и настоящей многоэтажной стопки. Замер, а не допущение: с крышами внутри прогон `4800` лучей из обзорной камеры порта (`tests/logic_pick.rs`) нашёл `99-100 %` выборов, сменивших гекс против марша по полю высот, на каждом выбранном интерьерном уровне — настоящая трассировка попадала в НАРУЖНУЮ сторону крыши почти на каждом луче (тот же сбой «ореол заблокирован крышей, которой кадр не рисует», что в доке `occlusion_geometry`, только для выбора). Исключение этажа `> 1` снизило до `52.2 %`/`64.9 %`/`94.7 %` (`h_house`/`china_town`/`cybercenter`) — ближе, но ВЫШЕ ИСХОДНОГО замера только по стенам (`50.2 %`/`66.0 %`/`30.4 %`), который `through_a_solid_wall_column` в `tests/logic_pick.rs` воспроизводит точно как проверку стенда. Разрыв `cybercenter` (`94.7 %` против `30.4 %`) настоящий, не баг: настоящая трассировка треугольников разрешает клик и по декоративному хламу/неровной земле, которых поле высот не моделировало, — на `cybercenter` лишь ~3k треугольников уровня, но плотных на земле, чтобы сдвинуть многие выборы меньше чем на гекс, что метрика «сменил гекс вообще» всё равно считает. В остальном как `occlusion_geometry` (непрозрачное, твёрдое, не небо) — трактовка прозрачности и `nonsolid` у КУРСОРА по-прежнему общее с ореолами чтение порта; правило запроса ВИДИМОСТИ здесь больше не угадывается, [`vision_trace_geometry`].
pub fn gameplay_trace_geometry(prepared: &PreparedLevel) -> WorldTrace {
    WorldTrace::build(opaque_triangles(prepared, TraceMask::OPAQUE_GROUND, &[]))
}

/// Статичная часть ТРАССЫ ЛИНИИ ОГНЯ: та же геометрия, что у [`gameplay_trace_geometry`], но БЕЗ створок дверей (`skip_draws` — дроу анимируемых деталей). {ДИЗ sub_521180} линия огня идёт тем же запросом, что и видимость: статичное октодерево (дверей в нём нет, {ДИЗ sub_427D40}) и объектный проход по ЖИВОЙ матрице створки — открытая дверь проходима, закрытая нет. Живую половину добавляет трасса сцены ([`crate::level::scene::GameScene`], `FireTrace`).
#[must_use]
pub fn fire_trace_geometry(prepared: &PreparedLevel, skip_draws: &[usize]) -> WorldTrace {
    WorldTrace::build(opaque_triangles(
        prepared,
        TraceMask::OPAQUE_GROUND,
        skip_draws,
    ))
}

/// Геометрия для ПРОЕКЦИИ ДЕКАЛЕЙ на уровень (следы, кровь, пятна света, простая тень): статичные грани без створок дверей, любой прозрачности и `nonsolid`, без skybox и без потолочных колпаков (индекс этажа > 1). {ДИЗ sub_4259D0/sub_4258E0/sub_425860} декаль собирает многоугольники октодерева уровня БЕЗ проверки флагов граней (в отличие от трассера `sub_425B50`), октодерево дверей не содержит ({ДИЗ sub_427D40}), поэтому след не ложится на створку. {ОТСТ} Колпаки (этаж > 1) исключены: оригинал их не отфильтровывает, но порт их не рисует вместе с остальным потолком, и след на них висел бы в воздухе над комнатой.
#[must_use]
pub fn decal_trace_geometry(prepared: &PreparedLevel, skip_draws: &[usize]) -> WorldTrace {
    WorldTrace::build(opaque_triangles(
        prepared,
        TraceMask::CAMERA_CLEARANCE,
        skip_draws,
    ))
}

/// Геометрия, по которой поиск фокуса камеры меряет просвет
/// ([`crate::logic::camera_focus::choose_focus_direction`] `clearance`, `sub_4939E0`). Её трасса
/// намеренно ШИРЕ [`gameplay_trace_geometry`]: единственная маска трассера в крейте с
/// ВОССТАНОВЛЕННЫМИ битами:
///
/// ```text
/// {ДИЗ} 0x493CCC  push 4                  ; sub_4939E0 asks the level's tracer with mask = 4
/// {ДИЗ} 0x493DF6..0x493E02 push 4 / call 0x433960 ; and the entity walk with the same 4
/// ```
///
/// `sub_425B50` оставляет грань при `flags == 0 || (flags & mask) == 0`, `sub_41DB40` пишет флаг на
/// каждую грань `general/basis` в конце загрузки:
///
/// ```text
/// {ДИЗ} sub_41DB40   material[+1841] != 0     -> |= 1
///                    material[+1848] < 0      -> |= 2
///                    face[+12] > 1            -> |= 4     ; the upper-floor / roof-cap tag
///                    material[+1848] & 0x400  -> |= 8
/// ```
///
/// Маска `4` пропускает потолочный колпак и больше ничего: луч просвета останавливают стекло,
/// `surfaceparam nonsolid` и каждый бит, который отфильтровывают маски курсора `103 = 0x67` и
/// ореола `23 = 0x17`: поэтому трасса одна быть не может. На `h_house` с трассой только по
/// непрозрачному шесть из шестнадцати кандидатов не попадали ни во что в пределах `150`, делили
/// один счёт, и сторону решал хвост ядра сглаживания, а не уровень.
#[must_use]
pub fn camera_clearance_geometry(prepared: &PreparedLevel) -> WorldTrace {
    WorldTrace::build(opaque_triangles(prepared, TraceMask::CAMERA_CLEARANCE, &[]))
}

/// Какие draw'ы оставляет обход [`opaque_triangles`] — заместитель побайтового флага граней оригинального трассера (`sub_41DB40`) и маски вызывающего (`sub_425B50`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TraceMask {
    /// Пропускать `surfaceparam nonsolid` и прозрачные/аддитивные draw'ы: стоит у трасс ореола и игры (чтение порта масок `23`/`103`), СНЯТО у камеры (дизассемблер, решающий её `4`, — [`camera_clearance_geometry`]) и у трассы видимости, чья маска запроса `1` ([`vision_trace_geometry`]).
    pub(super) opaque_only: bool,
    /// Пропускать грани `general/basis` с индексом этажа `> 1` — бит флага `4` оригинала, который содержат маски ореола, игры и камеры, а маска видимости нарочно нет ({ДИЗ sub_581CA0}/{ДИЗ sub_425B50}, [`vision_trace_geometry`]).
    pub(super) exclude_upper_floors: bool,
}

impl TraceMask {
    /// Окклюзия ореолов и трасса курсора/видимости игры.
    pub(super) const OPAQUE_GROUND: Self = Self {
        opaque_only: true,
        exclude_upper_floors: true,
    };
    /// Маска `4` у `sub_4939E0`.
    pub(super) const CAMERA_CLEARANCE: Self = Self {
        opaque_only: false,
        exclude_upper_floors: true,
    };
    /// Собственная маска трассы линии видимости ([`vision_trace_geometry`], там же дизассемблер): маска запроса видимости оригинала `1`, грань БЛОКИРУЕТ, пока у её флагового байта нет бита 0 — поэтому ни пропуск прозрачного/nonsolid, ни пропуск верхних этажей, что применяют маски ореола/курсора, здесь не действует: блокирует всё уровневое.
    pub(super) const VISION: Self = Self {
        opaque_only: false,
        exclude_upper_floors: false,
    };
}

/// Твёрдая геометрия уровня для трассировки луча `logic::vision::body_visible`: СВОЯ трасса,
/// отдельная от [`gameplay_trace_geometry`] (её исключения — этаж `> 1`, прозрачное/nonsolid —
/// правила масок ОРЕОЛА и КУРСОРА, не видимости; через неё «виден» сквозь дом засады `h_house`) и
/// от [`camera_clearance_geometry`].
///
/// ```text
/// {ДИЗ sub_581CA0} запрос видимости: kind = 1 (v9[0] = 1); kind уходит маской в уровень
/// {ДИЗ sub_425B50} грань блокирует, когда флаг==0 || (флаг & маска)==0 -- маска перечисляет
///                  КАТЕГОРИИ, которые луч ИГНОРИРУЕТ
/// {ДИЗ sub_41DB40} флаг грани: бит0 = шейдер[+1841]!=0, бит1 = (char)шейдер[+1848]<0,
///                  бит2 = грань[+12]>1 (этаж), бит3 = слово[шейдер+1848]&0x400
/// ```
///
/// При маске `1` проходят только грани бита 0: колпаки и верхние этажи (бит 2), прозрачные (бит 1)
/// и `nonsolid` (бит 3) блокируют; исключений нет, порт отбрасывает лишь skybox (`Floor::Sky`).
/// ОТСТУПЛЕНИЕ: исключительная ветка бита 0 не моделируется (какая директива шейдера ведёт `+1841`,
/// не решено; писатель `sub_4B2E00`): если значимые грани (кандидат — оконное стекло) окажутся
/// битом 0, оригинал видит сквозь них, трасса блокирует: безопасное направление для «видно сквозь
/// стены».
#[must_use]
pub fn vision_trace_geometry(prepared: &PreparedLevel, skip_draws: &[usize]) -> WorldTrace {
    // KDR-107-двери: анимируемые детали (створки дверей) в статичный трейс не попадают вовсе — {ДИЗ sub_427D40} статичное октодерево оригинала дверей не содержит, их обходит резервный проход по объектам уровня по ЖИВОЙ матрице (sub_427EE0 → sub_4282E0 пишет +595/+611 из фазы). Живую половину строит сцена ([`crate::level::scene::GameScene::vision_occluded`]) поверх сырых граней [`draw_raw_triangles`]. Статичные не-анимированные объекты (ящики, стеллажи) остаются здесь: оригинальный объектный обход даёт им ту же блокировку «закрытый объект блокирует», расхождения в ответе нет.
    WorldTrace::build(opaque_triangles(prepared, TraceMask::VISION, skip_draws))
}

/// Общий обход сбора треугольников, из которого [`occlusion_geometry`], [`gameplay_trace_geometry`], [`vision_trace_geometry`] и [`camera_clearance_geometry`] строят свои [`WorldTrace`]; отличаются `mask` и `skip_draws` (индексы дроу, целиком выброшенные из обхода) — vision-маска с её живыми дверями.
pub(super) fn opaque_triangles(
    prepared: &PreparedLevel,
    mask: TraceMask,
    skip_draws: &[usize],
) -> Vec<[[f32; 3]; 3]> {
    let mut triangles = Vec::new();
    for (draw_index, draw) in prepared.draws.iter().enumerate() {
        if skip_draws.contains(&draw_index) {
            continue;
        }
        // Skybox — собственная конструкция порта, не данные уровня (`Floor::Sky`), поэтому ни в одном списке граней трассера её нет: исключается для каждой маски, а не одной.
        if draw.floor == Floor::Sky {
            continue;
        }
        if mask.opaque_only
            && (draw.state.nonsolid
                || !draw
                    .trace_blocks_override
                    .unwrap_or_else(|| trace_blocks(&draw.state, &draw.stages)))
        {
            continue;
        }
        if mask.exclude_upper_floors && matches!(draw.floor, Floor::Numbered(index) if index > 1) {
            continue;
        }
        let model = Mat4::from_cols_array(&draw.model);
        let position = |index: u32| {
            let vertex = draw.vertices[index as usize].position;
            model.transform_point3(Vec3::from(vertex)).to_array()
        };
        for corners in draw.indices.chunks_exact(3) {
            triangles.push([
                position(corners[0]),
                position(corners[1]),
                position(corners[2]),
            ]);
        }
    }
    triangles
}

/// Грани ОДНОГО дроу в СЫРОМ кадре меша — вершины без всякой матрицы. В этом кадре детали объекта держит оригинал ({ДИЗ sub_4B29D0}: вершины деталей читаются без матриц, объектную матрицу применяет сама трасса, переводя сегмент обратной `+611`) и живая половина дверного трейса сцены: мировая матрица детали = `выборка дорожки × локальная` (тот же состав, что у `GameScene::door_part_pushes`), обратной к ней сегмент переводится на каждом запросе.
#[must_use]
pub fn draw_raw_triangles(prepared: &PreparedLevel, draw_index: usize) -> Vec<[[f32; 3]; 3]> {
    let Some(draw) = prepared.draws.get(draw_index) else {
        return Vec::new();
    };
    let mut triangles = Vec::with_capacity(draw.indices.len() / 3);
    for corners in draw.indices.chunks_exact(3) {
        triangles.push([
            draw.vertices[corners[0] as usize].position,
            draw.vertices[corners[1] as usize].position,
            draw.vertices[corners[2] as usize].position,
        ]);
    }
    triangles
}
