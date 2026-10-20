//! Бой: осколки и обломки — типы, лимиты, геометрия.

use crate::level::assets::LevelAssets;
use crate::level::scene::*;

/// Случайный поворот лежащего предмета, градусы — `[0x682AC4] = 100.0` (`{ДИЗ 0x40F5DC}` `mulss xmm0, [0x682ac4]` между `call sub_4FAB30` и записью `+0x14`).
pub(in crate::level::scene) const SCATTERED_ROTATION_DEGREES: f32 = 100.0;

/// На сколько предмет посажен над землёй — `[0x682D40] = 0.1` (`{ДИЗ 0x40F5C2}` `addss xmm0, [0x682d40]` между `call sub_40E580` и записью `+0x10`).
pub(in crate::level::scene) const SCATTERED_GROUND_LIFT: f32 = 0.1;

/// Кап осколков стекла на ОДИН объект — защита от мегамешей; при переполнении остаются ПЕРВЫЕ [`SHARD_CAP`]. ОТСТУПЛЕНИЕ: у оригинала капа нет.
/// Умолчание параметра порта `limits.glass_shards_per_object` ([`crate::core::tuning`]); в игре — `tuning()`.
#[cfg_attr(not(test), expect(dead_code, reason = "для тестов: в игре tuning()"))]
pub(in crate::level::scene) const SHARD_CAP: usize = crate::core::tuning::Tuning::DEFAULT
    .limits
    .glass_shards_per_object;

/// Система доп. эффекта РАЗРУШЕНИЯ blast-объекта — хвост `sub_4A03B0` (`obj+96 == 1` → `sub_49CE60`, игра «взрыв» в центре AABB). {ДАН} система есть в шипнутой `3DEffects.txt` (9 слоёв).
pub(in crate::level::scene) const BLAST_EFFECT_SYSTEM: &str = "hit_medium_g_explosion";

/// Случайный облик одной лежащей вещи — поворот и масштаб из её `ScatteredItem` (`+0x14`/`+0x18`, `{ДИЗ 0x40F350..0x40F632}`). Бросаются один раз на запись реестра и живут, пока запись жива.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::level::scene) struct ScatteredLook {
    pub(in crate::level::scene) rotation_degrees: f32,
    pub(in crate::level::scene) scale: f32,
}

/// Fallback-скин лежащего предмета — `What_is.skin`: второй вызов `sub_43BF40` в `ScatteredItem::ctor` при промахе первого (`{ДИЗ 0x40F4CE..0x40F4F9}`, префикс `unk_70BE38 = "Animations/skins/items/"` — `{ДИЗ 0x6793F0}`); файл есть в обоих деревьях поставки (`Animations/Skins/items/What_is.SKIN`, {ДАН}).
pub(in crate::level::scene) const WHAT_IS_SKIN_KEY: &str = "animations/skins/items/what_is.skin";

/// ОБЛОМОК разрушенного объекта — `ScatteredItem` оригинала (`{ДИЗ 0x40F350..0x40F632}`: случайные
/// поворот и масштаб), скин по материалу объекта (`obj+88`: 2=metal, 3=wood, 4=stone):
/// `Animations/skins/items/{wood|metal|stone}_{1..5}.skin` ({ДАН} пять на материал), round-robin `i
/// % число скинов` ({ДИЗ `sub_4EE760`, первый цикл}). Обломок ЛЕТИТ — слой `ModelDestructEffect`
/// (id 41) системы `model_destruct`, {ДИЗ} ctor `sub_4EE760` + тик `sub_4EF230`:
/// * позиция — случайно ВНУТРИ объёма части (`sub_4EF4A0`); скорость — `normalize(центр AABB −
///   hitpoint)·ExplVelFactor ± U[MinVelFactor..MaxVelFactor]` (знак z не читан, применён ко всем
///   осям, {ВЫВ}); X/Y — величина и ОТДЕЛЬНЫЙ бросок знака (`0x4FABA0` ∈ (−1,1]), Z — только
///   положительная;
/// * спин `U[0..MaxAngleVel]` без знака (три вызова `sub_4FAB00(param+24)`), старт-углы `U[0..2π]`
///   ({ДИЗ} `0x4EEE45/4EEE6C/4EEE7B` = `0x40C90FDB`; чтение как π опровергнуто); тик `vel +=
///   Accel·dt; pos += vel·dt + ½·Accel·dt²; углы += спин·dt`;
/// * смерть — `age >= LifeTime` СЛОЯ ({ДИЗ} `0x4EF265`; 10/7/12 с): исчезает в полёте, земли нет.
///   Масштаб — формула ctor `sub_4EE760` (`0x4EEF04..0x4EEF5B`) в DOUBLE:
///   `(random(ScaleFactor)·0.8 + ScaleFactor·0.2)·(dx·dy·dz)^¼`, `cvtpd2ps` (`0x68B1F0` = 0.8, `0x682110` = 0.2).
#[derive(Debug, Clone, PartialEq)]
pub(in crate::level::scene) struct Debris {
    /// Разрешаемый логический путь скина (ключ [`Destruction::scattered_kinds`]).
    pub(in crate::level::scene) skin: String,
    /// Где обломок НАХОДИТСЯ: при спавне — случайно внутри объёма части, дальше двигается тиком (`Self::advance_destruction`).
    pub(in crate::level::scene) position: [f32; 3],
    /// Углы, градусы: `[рысканье Z, тангаж Y, крен X]` — полный поворот `Rz·Ry·Rx` рендерит `super::skin_pass`.
    pub(in crate::level::scene) angles: [f32; 3],
    /// Угловая скорость по тем же осям, градусов/сек.
    pub(in crate::level::scene) angvel: [f32; 3],
    /// Линейная скорость, мировая.
    pub(in crate::level::scene) vel: [f32; 3],
    /// Ускорение слоя (гравитационный дрейф оригинала — `Accel=0,0,-N`).
    pub(in crate::level::scene) accel: [f32; 3],
    pub(in crate::level::scene) scale: f32,
    /// Часы сцены ([`World::clock_seconds`]) в момент спавна — начало отсчёта `LifeTime`.
    pub(in crate::level::scene) birth: f32,
    /// Срок жизни слоя `ModelDestructEffect`, сек.
    pub(in crate::level::scene) lifetime: f32,
}

/// ОСКОЛОК стекла — треугольник меша разрушенного объекта, нарезанный до `MaxSquare` ({ДИЗ} ctor
/// `sub_4D0430` + тик `sub_4D1570`, система `wood_destruct`, слой `GlassDestruct` id 30). Вершины
/// ЛОКАЛЬНЫЕ (`vi = Pi − центроид`); скорость `speed·normalize(dir + ξ·VelDisp)`, `speed = MinVel +
/// u·(MaxVel−MinVel)`, `ξ = 1 − 2·rand01` (случайный ЗНАК), `dir = normalize(центр AABB −
/// hitpoint)`; спин `ξ·MaxAngleVel` по осям. Тик: `vel += Accel·dt; vel −=
/// vel·(FrictionFactor·dt)`, `pos += vel·dt`, ориентация `Rz·Ry·Rx` от `спин·T` (не интегрируется).
/// `T > LifeTime` — удаляется в полёте; земли и столкновений нет.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::level::scene) struct Shard {
    /// Индекс дроу-осколка в [`World::prepared`]`::draws` — добавлен при разрушении (`shard:{объект}:{i}`), рисуется с оверрайдом матрицы каждый кадр (`Self::shard_pushes` → [`super::gpu::GpuLevel::set_draw_model_override`](crate::level::gpu::GpuLevel::set_draw_model_override)).
    pub(in crate::level::scene) draw_index: usize,
    /// Позиция осколка в мире — центроид треугольника при рождении, дальше двигает тик.
    pub(in crate::level::scene) position: [f32; 3],
    pub(in crate::level::scene) vel: [f32; 3],
    /// Угловая скорость по осям `x, y, z`, рад/сек.
    pub(in crate::level::scene) spin: [f32; 3],
    pub(in crate::level::scene) accel: [f32; 3],
    pub(in crate::level::scene) friction: f32,
    /// Часы сцены в момент разрушения — `T = clock − birth`.
    pub(in crate::level::scene) birth: f32,
    pub(in crate::level::scene) lifetime: f32,
}

/// Треугольник меша с атрибутами для нарезки: мировые позиции, UV, lightmap-UV и нормали вершин — все интерполируются при дроблении теми же `t`, что позиции ({ДАН} контракт `sub_4D0430`: осколок несёт текстуру исходного меша). lm_uv — полнота порта: слепок уровня светит осколок атласом, и брать его с нулевой точки атласа значило бы засветить осколок чужим углом.
#[derive(Debug, Clone, Copy)]
pub(in crate::level::scene) struct ShardTriangle {
    pub(in crate::level::scene) position: [[f32; 3]; 3],
    pub(in crate::level::scene) uv: [[f32; 2]; 3],
    pub(in crate::level::scene) lm_uv: [[f32; 2]; 3],
    pub(in crate::level::scene) normal: [[f32; 3]; 3],
}

impl ShardTriangle {
    /// `|(P1−P0)×(P2−P0)|/2` — площадь мирового треугольника.
    pub(in crate::level::scene) fn area(&self) -> f32 {
        let a = [
            self.position[1][0] - self.position[0][0],
            self.position[1][1] - self.position[0][1],
            self.position[1][2] - self.position[0][2],
        ];
        let b = [
            self.position[2][0] - self.position[0][0],
            self.position[2][1] - self.position[0][1],
            self.position[2][2] - self.position[0][2],
        ];
        let cross = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        0.5 * (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt()
    }

    /// Деление НА ТРИ: две новые точки на ДВУХ ДЛИННЕЙШИХ рёбрах (те всегда сходятся в вершине, противолежащей короткому ребру), `t = 0.5 + rand01·0.25 ∈ [0.5, 0.75]`; UV/нормали интерполируются теми же `t`. Порядок детей сохраняет обход: исходный порядок треугольников + depth-first внутри каждого ({ВЫВ} порядок оригиналу не важен — осколки случайны).
    pub(in crate::level::scene) fn split_into_three(&self, t: f32) -> [Self; 3] {
        let edge = |a: usize, b: usize| {
            let length = (0..3)
                .map(|axis| {
                    let d = self.position[b][axis] - self.position[a][axis];
                    d * d
                })
                .sum::<f32>()
                .sqrt();
            (length, a, b)
        };
        let edges = [edge(0, 1), edge(1, 2), edge(2, 0)];
        // Короткое ребро: две длинных делят его противолежащую вершину C.
        let shortest = edges
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(index, _)| index)
            .expect("ровно три ребра");
        let a = match shortest {
            0 => 2, // короткое AB -> длинные BC, CA, общая вершина C = 2
            1 => 0, // короткое BC -> длинные CA, AB, общая A = 0
            _ => 1, // короткое CA -> длинные AB, BC, общая B = 1
        };
        let b = (a + 1) % 3;
        let c = (a + 2) % 3;
        // Точки на длинных рёбрах BC и CA; UV/lm_uv/нормали — теми же t.
        let lerp = |i: usize, j: usize| {
            (
                [
                    self.position[i][0] + (self.position[j][0] - self.position[i][0]) * t,
                    self.position[i][1] + (self.position[j][1] - self.position[i][1]) * t,
                    self.position[i][2] + (self.position[j][2] - self.position[i][2]) * t,
                ],
                [
                    self.uv[i][0] + (self.uv[j][0] - self.uv[i][0]) * t,
                    self.uv[i][1] + (self.uv[j][1] - self.uv[i][1]) * t,
                ],
                [
                    self.lm_uv[i][0] + (self.lm_uv[j][0] - self.lm_uv[i][0]) * t,
                    self.lm_uv[i][1] + (self.lm_uv[j][1] - self.lm_uv[i][1]) * t,
                ],
                [
                    self.normal[i][0] + (self.normal[j][0] - self.normal[i][0]) * t,
                    self.normal[i][1] + (self.normal[j][1] - self.normal[i][1]) * t,
                    self.normal[i][2] + (self.normal[j][2] - self.normal[i][2]) * t,
                ],
            )
        };
        let (p, p_uv, p_lm, p_n) = lerp(b, c);
        let (q, q_uv, q_lm, q_n) = lerp(c, a);
        // Триангуляция: (A,B,P) + (A,P,Q) + (P,Q,C) — диагональ A–P разбивает остаток.
        [
            Self {
                position: [self.position[a], self.position[b], p],
                uv: [self.uv[a], self.uv[b], p_uv],
                lm_uv: [self.lm_uv[a], self.lm_uv[b], p_lm],
                normal: [self.normal[a], self.normal[b], p_n],
            },
            Self {
                position: [self.position[a], p, q],
                uv: [self.uv[a], p_uv, q_uv],
                lm_uv: [self.lm_uv[a], p_lm, q_lm],
                normal: [self.normal[a], p_n, q_n],
            },
            Self {
                position: [p, q, self.position[c]],
                uv: [p_uv, q_uv, self.uv[c]],
                lm_uv: [p_lm, q_lm, self.lm_uv[c]],
                normal: [p_n, q_n, self.normal[c]],
            },
        ]
    }
}

/// Нарезка собранных треугольников до `max_square` (контракт `sub_4D0430`, п.2: пока `area > MaxSquare` — делить на три; мелкие НЕ склеиваются). `T` — груз, едущий с треугольником сквозь деления (у порта — индекс дроу-источника с текстурой осколка). `cap` — защита от мегамешей: при переполнении остаются ПЕРВЫЕ `cap` нарезанных (отступление от оригинала без капа).
pub(in crate::level::scene) fn subdivide_into_shards<T: Copy>(
    input: Vec<(ShardTriangle, T)>,
    max_square: f32,
    cap: usize,
    rng: &mut crate::logic::rng::Lehmer,
) -> Vec<(ShardTriangle, T)> {
    let mut out: Vec<(ShardTriangle, T)> = Vec::new();
    let mut work = input;
    while let Some((triangle, payload)) = work.pop() {
        // NaN-площадь трактуется как «мелкий»: осколок не даёт вечного цикла деления.
        let area = triangle.area();
        if !area.is_finite() || area <= max_square {
            out.push((triangle, payload));
            if out.len() >= cap {
                break;
            }
            continue;
        }
        // t = 0.5 + rand01·0.25 ∈ [0.5, 0.75] — точка на каждом из двух длинных рёбер.
        let t = 0.5 + rng.next_f32() * 0.25;
        work.extend(triangle.split_into_three(t).map(|child| (child, payload)));
    }
    out.truncate(cap);
    out
}

/// `normalize(центр − hitpoint)` — направление разлёта оригинала (`sub_4D0430`: `центр AABB − a3`; `sub_4EE760`: `центр − a6`). `hitpoint: None` (скриптовый destruct без точки удара) даёт вертикальный разлёт `0,0,1`.
pub(in crate::level::scene) fn normalized_dir(
    centre: [f32; 3],
    hitpoint: Option<[f32; 3]>,
) -> [f32; 3] {
    let from = hitpoint.unwrap_or([centre[0], centre[1], centre[2] - 1.0]);
    let d = [
        centre[0] - from[0],
        centre[1] - from[1],
        centre[2] - from[2],
    ];
    let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if length > f32::EPSILON {
        [d[0] / length, d[1] / length, d[2] / length]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// Единичная копия произвольного вектора; нулевой остаётся нулевым (`sub_4D0430` нормализует `dir + ξ·VelDisp` — вырождение возможно только на вырожденных данных).
pub(in crate::level::scene) fn normalized3(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > f32::EPSILON {
        [v[0] / length, v[1] / length, v[2] / length]
    } else {
        v
    }
}

/// Дешёвый отсев «сегмент касается AABB» — slab-тест (`t`-окно пересечения `[0,1]`,
/// вырожденная по оси — попадание проверяется диапазоном начала). Образец —
/// `logic::world_trace::Aabb::intersects_segment`; отдельная копия, потому что там
/// тест приватен, а отсев нужен ДО построения ленивого трейса объекта.
pub(in crate::level::scene) fn segment_touches_aabb(
    from: [f32; 3],
    to: [f32; 3],
    low: [f32; 3],
    high: [f32; 3],
) -> bool {
    let mut enter = 0.0f32;
    let mut exit = 1.0f32;
    for axis in 0..3 {
        let delta = to[axis] - from[axis];
        if delta.abs() < 1e-12 {
            // Сегмент параллелен плоскости: ось ограничивает только если начало вне слоя.
            if from[axis] < low[axis] || from[axis] > high[axis] {
                return false;
            }
            continue;
        }
        let inverse = 1.0 / delta;
        let near = (low[axis] - from[axis]) * inverse;
        let far = (high[axis] - from[axis]) * inverse;
        let (near, far) = if near <= far {
            (near, far)
        } else {
            (far, near)
        };
        enter = enter.max(near);
        exit = exit.min(far);
        if enter > exit {
            return false;
        }
    }
    true
}

/// Скин ЛЕЖАЩЕГО предмета: `item_model` (`ThingInfo+0x58`, геттер `sub_537C50`) подставляется в
/// `Animations/skins/items/<item_model>.skin` (`{ДИЗ 0x40F350..0x40F4F9}`; колонка во всех пяти
/// таблицах, `{ДАН}`). `None` — записи нет (деньги, записки): решает fallback `What_is`. У предмета
/// В РУКЕ колонка другая — `hold_model` (`sub_449850`, `unk_70C3AC`).
pub(in crate::level::scene) fn scattered_skin_path(
    item: &carried::Carried,
    tables: &ItemTables,
) -> Option<String> {
    let item_model = match item {
        carried::Carried::Weapon { weapon, .. } => {
            tables.weapons.get(weapon).map(|w| &w.common.item_model)
        }
        carried::Carried::Ammo { ammo, .. } => {
            tables.ammunition.get(ammo).map(|a| &a.common.item_model)
        }
        carried::Carried::Grenade(name) => tables.grenades.get(name).map(|g| &g.common.item_model),
        carried::Carried::Armor(name) => tables.armors.get(name).map(|a| &a.common.item_model),
        carried::Carried::Key(name)
        | carried::Carried::Implant(name)
        | carried::Carried::Camera(name)
        | carried::Carried::Shield(name)
        | carried::Carried::Scanner(name)
        | carried::Carried::Medikit {
            equipment: name, ..
        } => tables.equipment.get(name).map(|e| &e.common.item_model),
        // У денег ЕСТЬ табличная запись (`equipment.txt` строка `money`, `item_model =
        // equipment/money` {ДАН}); без неё каждый труп с деньгами рисовал бы фолбэк `What_is.skin`.
        // Записок в таблицах нет — для них фолбэк честен.
        carried::Carried::Money(_) => tables.equipment.get("money").map(|e| &e.common.item_model),
        carried::Carried::Info { .. } => None,
    }?;
    let item_model = item_model.trim();
    if item_model.is_empty() || item_model == "-" {
        return None;
    }
    Some(format!("animations/skins/items/{item_model}.skin").to_lowercase())
}

/// Вид скина предмета под ключом `key` из логического пути `skin_logical` — общий построитель
/// лежащих предметов ([`resolve_scattered_kind`]) и летящих моделей-трассеров
/// ([`GameScene::scattered_item_frame`]); `None` — скин не открылся.
pub(in crate::level::scene) fn build_item_kind(
    assets: &Assets,
    skin_logical: &str,
    key: &str,
) -> Option<crate::level::gpu::ScatteredItemKind> {
    let units_shader =
        ShaderFile::parse_bytes(&assets.environment_shader_bytes(UNITS_SHADER_PATH).ok()?).ok()?;
    let skin_bytes = assets.asset_bytes(skin_logical).ok()?;
    let skin = Skin::parse(skin_logical, &skin_bytes).ok()?;
    let mesh = SkinMesh::build(&skin).ok()?;
    let mut materials = Vec::with_capacity(mesh.pieces().len());
    for piece in mesh.pieces() {
        let definition = units_shader.definition(&piece.material);
        let material_state =
            definition.map_or_else(MaterialState::default, ShaderDef::material_state);
        let base = definition.and_then(ShaderDef::base_material);
        let (name, texture) = match base {
            Some(base) => match assets.texture_rgba(&base.texture) {
                Ok(texture) => (base.texture.clone(), Arc::new(texture)),
                Err(_) => (
                    "__kdr_checkerboard__".to_owned(),
                    Arc::new(DecodedTexture::checkerboard()),
                ),
            },
            None => (
                "__kdr_checkerboard__".to_owned(),
                Arc::new(DecodedTexture::checkerboard()),
            ),
        };
        materials.push(crate::level::gpu::ScatteredItemMaterial {
            name,
            texture,
            blend: material_state.blend,
            alpha_test: material_state.alpha_test,
        });
    }
    Some(crate::level::gpu::ScatteredItemKind {
        key: key.to_owned(),
        mesh: Arc::new(mesh),
        materials,
    })
}

/// GPU-вход одного вида лежащего предмета: конвейер как у скинов тел (`resolve_character_kind`), но
/// текстура едет `Arc`'ом (вид заводится лениво мимо неизменяемого слепка [`PreparedLevel`]);
/// промах `item_model`-скина падает на `What_is` — как `ScatteredItem::ctor` ([`ДИЗ
/// 0x40F4CE..0x40F4F9`]). `None` — не открылся и `What_is`: предмет не рисуется. [`Skin::parse`]
/// читает и староформатные `SKIN\0`-скины.
pub(in crate::level::scene) fn resolve_scattered_kind(
    assets: &Assets,
    primary: &str,
) -> Option<std::sync::Arc<crate::level::gpu::ScatteredItemKind>> {
    // Промах `item_model`-скина -- НЕ «предмета нет», а «скин What_is» (см. доку).
    // Ключ вида -- путь, КОТОРЫЙ ЗАГРУЗИЛСЯ, чтобы все промахи делили один What_is.
    let loaded = build_item_kind(assets, primary, primary)
        .or_else(|| build_item_kind(assets, WHAT_IS_SKIN_KEY, WHAT_IS_SKIN_KEY))?;
    Some(Arc::new(loaded))
}
