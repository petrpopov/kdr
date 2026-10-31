//! Снимок сцены для отладки: клавиша `F11` (или `\`) пишет в журнал блок `kdr DUMP` со всем, что рисуется рядом с курсором, и кладёт PNG кадра под тем же номером; смерть тела и техники пишет по строке `kdr death`/`kdr vehicle`.
//!
//! Зачем: «тело в полу», «остаток танка» нельзя воспроизвести по описанию, нужен один скриншот и строки журнала, из которых видно причину: пол под телом по трассе и по гексу, ящик позы, играющий клип, чей это инстанс и не остался ли инстанс без хозяина.

use crate::level::scene::*;
use std::fmt::Write as _;

/// Радиус снимка по умолчанию, метры; `KDR_DUMP_RADIUS` переопределяет, `0` — весь уровень.
const DEFAULT_RADIUS: f32 = 12.0;
/// Глубже этого тело считается врезанным в пол: меньше — шум трассы и ступни.
const BURIED_THRESHOLD: f32 = 0.15;
/// Вершина глубже этого под поверхностью пола считается врезанной.
const BURIED_VERTEX: f32 = 0.08;
/// Строк статических объектов в блоке, кроме скрытых и разрушенных (те печатаются всегда).
const STATIC_LINES: usize = 15;
/// Высота над точкой, с которой луч пола идёт вниз, метры.
const FLOOR_PROBE_LIFT: f32 = 1.5;
/// Длина луча пола вниз, метры.
const FLOOR_PROBE_REACH: f32 = 8.0;
/// Сколько вершин позы проверять не больше чем примерно: шаг выборки `len / 400`.
const BURIED_SAMPLE_TARGET: usize = 400;
/// Высота над вершиной, с которой идёт луч вниз, и его длина, метры.
const BURIED_PROBE_LIFT: f32 = 0.6;
/// Дальность луча взгляда камеры при поиске центра снимка без курсора, метры.
const VIEW_RAY_REACH: f32 = 200.0;
/// Радиус по горизонтали, в котором строка смерти перечисляет инстансы тел, метры.
const DEATH_NEAR_INSTANCES: f32 = 6.0;
/// Радиус по горизонтали и допуск по высоте, в которых строка смерти перечисляет рисуемые части.
const DEATH_NEAR_DRAW_XY: f32 = 3.0;
const DEATH_NEAR_DRAW_Z: f32 = 4.0;
/// Расхождение нарисованного и логического места тела, после которого оно печатается, метры.
const DRIFT_TOLERANCE: f32 = 0.05;
/// «Врезано в пол»: не меньше 1/33 выборки (≈3 %, `count * 33 >= of`) и не меньше трёх вершин.
const BURIED_SHARE_FACTOR: usize = 33;
const BURIED_MIN_COUNT: usize = 3;
/// Сколько имён ничейных рисуемых частей печатать.
const LOOSE_NAMES: usize = 10;

/// Высота пола под точкой тремя способами.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::level::scene) struct FloorProbe {
    /// `z` центра гекса под точкой (то, на что порт сажает тело).
    pub(in crate::level::scene) hex_z: Option<f32>,
    /// Первая поверхность геометрии уровня ниже точки (трасса вниз от `z + 1.5`).
    pub(in crate::level::scene) trace_z: Option<f32>,
}

/// Куда писать PNG снимков: `KDR_SNAPSHOT_DIR`, иначе `<корень игры>/logs`, иначе рабочий каталог.
fn snapshot_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("KDR_SNAPSHOT_DIR") {
        return dir.into();
    }
    if let Some(root) = std::env::var_os("KDR_GAME_DIR") {
        return std::path::PathBuf::from(root).join("kdrport_logs");
    }
    std::path::PathBuf::from(".")
}

/// Следующий номер снимка на весь запуск: первый берётся после наибольшего `kdr_snapshot_NNN*` в каталоге, дальше счёт сквозной (смена карты и загрузка сейва его не сбрасывают).
pub(in crate::level::scene) fn next_serial(
    state: &std::sync::Mutex<Option<u32>>,
    dir: &std::path::Path,
) -> u32 {
    let mut last = state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let base = last.unwrap_or_else(|| {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                name.strip_prefix("kdr_snapshot_")?
                    .get(..3)?
                    .parse::<u32>()
                    .ok()
            })
            .max()
            .unwrap_or(0)
    });
    *last = Some(base + 1);
    base + 1
}

/// Счётчик снимков процесса.
static SNAPSHOT_SERIAL: std::sync::Mutex<Option<u32>> = std::sync::Mutex::new(None);

/// Имя карты для имени файла: только буквы, цифры и `_-`.
fn file_safe(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn fmt3(v: [f32; 3]) -> String {
    format!("({:.2},{:.2},{:.2})", v[0], v[1], v[2])
}

fn fmt_opt(v: Option<f32>) -> String {
    v.map_or_else(|| "-".to_owned(), |v| format!("{v:.2}"))
}

fn distance_xy(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl GameScene {
    /// Просит следующий кадр сделать снимок сцены ([`Self::run_scene_dump`]); `whole_level` — без радиуса.
    pub(in crate::level::scene) fn request_scene_dump(&mut self, whole_level: bool) {
        self.debug.scene_dump_requested = Some(whole_level);
    }

    /// Шов тестов и клавиши: поставить запрос снимка.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn debug_request_scene_dump(&mut self, whole_level: bool) {
        self.request_scene_dump(whole_level);
    }

    /// Пол под точкой: гекс и трасса.
    pub(in crate::level::scene) fn floor_probe(&self, at: [f32; 3]) -> FloorProbe {
        let hex_z = self.world.sealed_grid.as_ref().and_then(|grid| {
            grid.world_to_hex(at[0], at[1])
                .map(|hex| grid.hexes[hex].center[2])
        });
        let trace_z = self
            .level
            .world_trace
            .cast(
                [at[0], at[1], at[2] + FLOOR_PROBE_LIFT],
                [0.0, 0.0, -1.0],
                FLOOR_PROBE_REACH,
            )
            .map(|hit| hit.point[2]);
        FloorProbe { hex_z, trace_z }
    }

    /// Сколько вершин позы лежит ПОД поверхностью пола и насколько глубоко: от каждой выборочной вершины луч вниз с высоты `+0,6 м`; поверхность выше вершины — вершина врезана. Возврат `(врезано, проверено, максимальная глубина)`.
    pub(in crate::level::scene) fn buried_vertices(&self, points: &[Vec3]) -> (usize, usize, f32) {
        let stride = (points.len() / BURIED_SAMPLE_TARGET).max(1);
        let mut buried = 0usize;
        let mut checked = 0usize;
        let mut deepest = 0.0f32;
        for point in points.iter().step_by(stride) {
            checked += 1;
            let hit = self.level.world_trace.cast(
                [point.x, point.y, point.z + BURIED_PROBE_LIFT],
                [0.0, 0.0, -1.0],
                BURIED_PROBE_LIFT,
            );
            if let Some(hit) = hit {
                let depth = hit.point[2] - point.z;
                if depth > BURIED_VERTEX {
                    buried += 1;
                    deepest = deepest.max(depth);
                }
            }
        }
        (buried, checked, deepest)
    }

    /// Центр снимка: мировая точка под курсором; без неё — куда упирается взгляд камеры в геометрию уровня, иначе точка вращения камеры.
    fn dump_center(&self) -> [f32; 3] {
        if let Some(pick) = self.cursor.pick.as_ref() {
            return pick.point();
        }
        let eye = self.rig.camera.pose().position;
        let forward = self.rig.camera.forward();
        self.level
            .world_trace
            .cast(eye.to_array(), forward.to_array(), VIEW_RAY_REACH)
            .map_or_else(|| self.rig.camera.pivot().to_array(), |hit| hit.point)
    }

    /// Строка смерти человека: итоговое место трупа, пол по трассе и по гексу, разница.
    pub(in crate::level::scene) fn log_death_floor(&self, index: usize, position: [f32; 3]) {
        let name = self
            .try_body(index)
            .map_or("?", |placement| placement.sys_name.as_str());
        let probe = self.floor_probe(position);
        let diff_trace = probe.trace_z.map(|z| position[2] - z);
        let diff_hex = probe.hex_z.map(|z| position[2] - z);
        eprintln!(
            "kdrport death: body#{index} {name} труп в {} гекс_z={} трасса_z={} (тело-трасса={}, тело-гекс={}){}",
            fmt3(position),
            fmt_opt(probe.hex_z),
            fmt_opt(probe.trace_z),
            fmt_opt(diff_trace),
            fmt_opt(diff_hex),
            if diff_trace.is_some_and(|d| d < -BURIED_THRESHOLD) {
                "  <<< корень ПОД полом по трассе"
            } else {
                ""
            }
        );
    }

    /// Строка гибели техники: что снято и что осталось рядом. `before` — число инстансов до снятия, `drawn` — слот погибшей, `position` — её место.
    pub(in crate::level::scene) fn log_vehicle_removed(
        &self,
        index: usize,
        name: &str,
        drawn: Option<usize>,
        before: usize,
        position: [f32; 3],
    ) {
        let after = self.world.prepared.characters.len();
        let mut near = Vec::new();
        for (slot, instance) in self.world.prepared.characters.iter().enumerate() {
            let at = self
                .instance_logic_position(slot)
                .unwrap_or(instance.position);
            if distance_xy(at, position) < DEATH_NEAR_INSTANCES {
                near.push(format!("inst#{slot}@{}", fmt3(at)));
            }
        }
        let mut draws = Vec::new();
        for draw in self.world.prepared.draws.iter() {
            if draw.indices.is_empty() {
                continue;
            }
            let c = draw.centroid;
            let m = draw.model;
            let world = [
                m[0] * c[0] + m[4] * c[1] + m[8] * c[2] + m[12],
                m[1] * c[0] + m[5] * c[1] + m[9] * c[2] + m[13],
                m[2] * c[0] + m[6] * c[1] + m[10] * c[2] + m[14],
            ];
            if distance_xy(world, position) < DEATH_NEAR_DRAW_XY
                && (world[2] - position[2]).abs() < DEATH_NEAR_DRAW_Z
            {
                draws.push(format!("{}@{}", draw.name, fmt3(world)));
            }
        }
        eprintln!(
            "kdrport vehicle: body#{index} {name} уничтожена в {}; слот показа {drawn:?}, инстансов {before}->{after}; \
             инстансы рядом (<6 м) после снятия: [{}]; статические draw рядом (<3 м): [{}]",
            fmt3(position),
            near.join(", "),
            draws.join(", ")
        );
    }

    /// Где логика держит тело, нарисованное инстансом `slot`: живое тело или труп.
    fn instance_logic_position(&self, slot: usize) -> Option<[f32; 3]> {
        for number in self.body_numbers() {
            if self.drawn_body(number) == Some(slot) {
                return self.try_body(number).map(|placement| placement.position);
            }
        }
        self.objects
            .corpses
            .iter()
            .map(crate::logic::death::Corpse::display)
            .find(|display| display.drawn == Some(slot))
            .map(|display| display.position)
    }

    /// Блок `kdr DUMP`: всё нарисованное и «живое, но невидимое» вокруг `center` в радиусе `radius` (`None` — весь уровень). `png` — путь снимка кадра для шапки.
    pub fn scene_dump(
        &self,
        serial: u32,
        center: [f32; 3],
        radius: Option<f32>,
        png: Option<&std::path::Path>,
    ) -> String {
        let clock = self.world.clock_seconds;
        let near = |at: [f32; 3]| radius.is_none_or(|r| distance_xy(at, center) <= r);
        let mut out = String::new();
        let camera = self.rig.camera.pivot();
        let _ = writeln!(
            out,
            "kdrport DUMP #{serial} begin level={} clock={clock:.2} центр={} радиус={} камера_pivot={} png={}",
            self.level.name,
            fmt3(center),
            radius.map_or_else(|| "весь уровень".to_owned(), |r| format!("{r:.1}")),
            fmt3(camera.to_array()),
            png.map_or_else(|| "-".to_owned(), |p| p.display().to_string()),
        );
        let fog: HashSet<usize> = self.fog_hidden_characters().into_iter().collect();
        let eyes = self.debug_hidden_character();

        // Владелец каждого инстанса.
        let mut owners: BTreeMap<usize, String> = BTreeMap::new();
        let mut undrawn = Vec::new();
        for (number, placement) in self.bodies() {
            match self.drawn_body(number) {
                Some(slot) => {
                    let dead = if self.is_dead(number) {
                        " МЁРТВ"
                    } else {
                        ""
                    };
                    owners.insert(
                        slot,
                        format!(
                            "body#{number} {} team={}{dead}",
                            placement.sys_name, placement.team
                        ),
                    );
                }
                None if near(placement.position) => undrawn.push(format!(
                    "body#{number} {} в {} hex={} НЕ рисуется (слота показа нет{})",
                    placement.sys_name,
                    fmt3(placement.position),
                    placement.hex,
                    if self
                        .world
                        .entities
                        .payload(number)
                        .is_some_and(|body| body.drawn_parked.is_some())
                    {
                        ", припаркована в носителе"
                    } else {
                        ""
                    }
                )),
                None => {}
            }
        }
        let mut corpse_slots: BTreeMap<usize, (usize, bool)> = BTreeMap::new();
        for corpse in self.objects.corpses.iter() {
            let display = corpse.display();
            if let Some(slot) = display.drawn {
                owners.insert(
                    slot,
                    format!(
                        "ТРУП (был body#{}{})",
                        corpse.was_number(),
                        if display.orphaned {
                            ", записи нет"
                        } else {
                            ""
                        }
                    ),
                );
                corpse_slots.insert(slot, (corpse.was_number(), display.orphaned));
            }
        }

        // Инстансы тел и трупов.
        let _ = writeln!(
            out,
            "kdrport DUMP #{serial} -- тела и трупы (skin_pass, список characters)"
        );
        if let Some(gpu) = self.world.gpu.as_ref() {
            for slot in 0..gpu.character_instance_count() {
                let Some(shot) = gpu.character_snapshot(slot, clock) else {
                    continue;
                };
                let logic = self.instance_logic_position(slot);
                let drawn_at = shot.position.to_array();
                let probe_at = shot.aabb.map_or(drawn_at, |(low, high)| {
                    let mid = (low + high) * 0.5;
                    [mid.x, mid.y, drawn_at[2]]
                });
                if !near(drawn_at) && !logic.is_some_and(near) && !near(probe_at) {
                    continue;
                }
                let owner = owners.get(&slot).cloned().unwrap_or_else(|| {
                    "БЕЗ ХОЗЯИНА (ни тела, ни трупа не ссылаются на слот)".to_owned()
                });
                let probe = self.floor_probe(drawn_at);
                let aabb_text = match shot.aabb {
                    Some((low, high)) => format!(
                        "ящик={}..{} размер=({:.2},{:.2},{:.2})",
                        fmt3(low.to_array()),
                        fmt3(high.to_array()),
                        high.x - low.x,
                        high.y - low.y,
                        high.z - low.z,
                    ),
                    None => "ящик=- (поза не считалась)".to_owned(),
                };
                let (buried_count, buried_of, buried_depth) =
                    self.world.gpu.as_ref().map_or((0, 0, 0.0), |gpu| {
                        self.buried_vertices(&gpu.character_world_points(slot))
                    });
                let mut flags = Vec::new();
                if corpse_slots.contains_key(&slot) {
                    flags.push("труп");
                }
                if fog.contains(&slot) {
                    flags.push("скрыт туманом");
                }
                if eyes == Some(slot) {
                    flags.push("камера из глаз: не рисуется");
                }
                if shot.held_visible {
                    flags.push("предмет в руке");
                }
                let drift = logic.filter(|at| {
                    distance_xy(*at, drawn_at) > DRIFT_TOLERANCE
                        || (at[2] - drawn_at[2]).abs() > DRIFT_TOLERANCE
                });
                let _ = writeln!(
                    out,
                    "kdrport DUMP   inst#{slot} {owner} облик={} поз={} логика={} поворот={:.1} клип={:?}#{} t={:.2}/{} гекс_z={} трасса_z={} (инст-гекс={}, инст-трасса={}) {aabb_text}{}{}{}",
                    shot.kind,
                    fmt3(drawn_at),
                    logic.map_or_else(|| "-".to_owned(), fmt3),
                    shot.facing_degrees,
                    shot.action,
                    shot.clip,
                    shot.clip_time,
                    shot.clip_duration
                        .map_or_else(|| "-".to_owned(), |d| format!("{d:.2}")),
                    fmt_opt(probe.hex_z),
                    fmt_opt(probe.trace_z),
                    fmt_opt(probe.hex_z.map(|z| drawn_at[2] - z)),
                    fmt_opt(probe.trace_z.map(|z| drawn_at[2] - z)),
                    if flags.is_empty() {
                        String::new()
                    } else {
                        format!(" флаги=[{}]", flags.join(","))
                    },
                    if buried_count * BURIED_SHARE_FACTOR >= buried_of.max(1) && buried_count >= BURIED_MIN_COUNT {
                        format!("  <<< ВРЕЗАНО В ПОЛ: {buried_count} из {buried_of} вершин, глубже всего {buried_depth:.2} м")
                    } else {
                        String::new()
                    },
                    drift.map_or_else(String::new, |at| format!("  <<< инстанс не там, где логика {}", fmt3(at))),
                );
            }
        } else {
            let _ = writeln!(out, "kdrport DUMP   (GPU-уровень не собран: инстансов нет)");
        }
        for line in &undrawn {
            let _ = writeln!(out, "kdrport DUMP   {line}");
        }

        // Статические размещения.
        let _ = writeln!(
            out,
            "kdrport DUMP #{serial} -- размещения уровня (.mllev), скрытые и разрушенные первыми"
        );
        let mut hidden_lines = Vec::new();
        let mut plain: Vec<(f32, String)> = Vec::new();
        for (placement, object) in self.objects.level.iter().enumerate() {
            let at = [object.world.0[12], object.world.0[13], object.world.0[14]];
            if !near(at) {
                continue;
            }
            let draws = self.objects.object_draws.get(&placement);
            let total = draws.map_or(0, Vec::len);
            let empty = draws.map_or(0, |draws| {
                draws
                    .iter()
                    .filter(|&&index| {
                        self.world
                            .prepared
                            .draws
                            .get(index)
                            .is_some_and(|draw| draw.indices.is_empty())
                    })
                    .count()
            });
            let destroyed = self.objects.level.is_destroyed(&object.name);
            let line = format!(
                "obj#{placement} имя={} меш={} в {} draw={total} пустых={empty}{}{}",
                object.name,
                object.mesh_name,
                fmt3(at),
                if destroyed { " РАЗРУШЕН" } else { "" },
                match object.box_aabb() {
                    Some((low, high)) => format!(" ящик={}..{}", fmt3(low), fmt3(high)),
                    None => String::new(),
                },
            );
            if destroyed || (total > 0 && empty > 0) {
                let live = total - empty;
                hidden_lines.push(format!(
                    "{line}{}",
                    if destroyed && live > 0 {
                        "  <<< разрушен, но draw ещё рисуются"
                    } else if !destroyed {
                        "  <<< скрыт, но не разрушен"
                    } else {
                        ""
                    }
                ));
            } else {
                plain.push((distance_xy(at, center), line));
            }
        }
        for line in &hidden_lines {
            let _ = writeln!(out, "kdrport DUMP   {line}");
        }
        plain.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, line) in plain.iter().take(STATIC_LINES) {
            let _ = writeln!(out, "kdrport DUMP   {line}");
        }
        if plain.len() > STATIC_LINES {
            let _ = writeln!(
                out,
                "kdrport DUMP   ... ещё {} размещений дальше",
                plain.len() - STATIC_LINES
            );
        }

        // Пустые draw, не принадлежащие размещениям (осколки, снятое).
        let owned: HashSet<usize> = self
            .objects
            .object_draws
            .values()
            .flat_map(|draws| draws.iter().copied())
            .collect();
        let mut loose = 0usize;
        let mut loose_names = Vec::new();
        for (index, draw) in self.world.prepared.draws.iter().enumerate() {
            if draw.indices.is_empty() && !owned.contains(&index) {
                loose += 1;
                if loose_names.len() < LOOSE_NAMES {
                    loose_names.push(draw.name.clone());
                }
            }
        }
        let _ = writeln!(
            out,
            "kdrport DUMP   пустых draw без размещения: {loose} {loose_names:?}"
        );

        // Обломки, осколки, дроп.
        let _ = writeln!(
            out,
            "kdrport DUMP #{serial} -- обломки={} осколки={} (список по всему уровню)",
            self.destruction.debris.len(),
            self.destruction.shards.len()
        );
        for (number, ground) in self.objects.drops.iter() {
            if near(ground.position) {
                let _ = writeln!(
                    out,
                    "kdrport DUMP   дроп#{number} в {}",
                    fmt3(ground.position)
                );
            }
        }

        // Эффекты.
        let _ = writeln!(
            out,
            "kdrport DUMP #{serial} -- события-спрайты (живые эффекты)"
        );
        for (material, sprites) in self.audio.effects.sprites_by_material(clock) {
            let inside: Vec<_> = sprites
                .iter()
                .filter(|sprite| near(sprite.position))
                .collect();
            if inside.is_empty() {
                continue;
            }
            let nearest = inside
                .iter()
                .map(|sprite| distance_xy(sprite.position, center))
                .fold(f32::INFINITY, f32::min);
            let _ = writeln!(
                out,
                "kdrport DUMP   эффект материал={material} спрайтов={} ближайший={nearest:.1} м",
                inside.len()
            );
        }
        let _ = writeln!(out, "kdrport DUMP #{serial} end");
        out
    }

    /// Исполняет запрос снимка внутри кадра: PNG через внеэкранную цель, затем блок в журнал. Зовётся из [`GpuScene::render`] после того, как уровень собран.
    pub(in crate::level::scene) fn run_scene_dump(
        &mut self,
        ctx: &mut SceneCtx,
        frame: &mut GpuFrame<'_>,
        ui_size: (u32, u32),
    ) {
        let Some(whole_level) = self.debug.scene_dump_requested.take() else {
            return;
        };
        let serial = next_serial(&SNAPSHOT_SERIAL, &snapshot_dir());
        let radius = if whole_level {
            None
        } else {
            let value = std::env::var("KDR_DUMP_RADIUS")
                .ok()
                .and_then(|text| text.parse::<f32>().ok())
                .unwrap_or(DEFAULT_RADIUS);
            (value > 0.0).then_some(value)
        };
        let path = snapshot_dir().join(format!(
            "kdr_snapshot_{serial:03}_{}.png",
            file_safe(&self.level.name)
        ));
        // Кадр до блока: позы инстансов должны быть посчитаны тем же кадром, что на картинке.
        let capture = crate::level::frame_capture::FrameCapture::new(frame);
        let view = capture.view();
        let mut encoder = frame
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let inputs = self.prepare_frame(ctx, ui_size.0, ui_size.1);
            let mut offscreen = GpuFrame {
                device: frame.device,
                queue: frame.queue,
                encoder: &mut encoder,
                color: &view,
                format: frame.format,
                width: frame.width,
                height: frame.height,
                scale_factor: frame.scale_factor,
            };
            // Снимок — в полном разрешении кадра при любом масштабе 3D; обычный кадр сразу за ним выставит масштаб обратно.
            if let Some(gpu) = self.world.gpu.as_mut() {
                gpu.set_render_scale(100);
                gpu.set_world_resolution(None);
            }
            self.encode_passes(&mut offscreen, inputs, true);
        }
        let png_note = match capture.finish(frame.device, frame.queue, encoder, &path) {
            Ok(()) => Some(path.clone()),
            Err(error) => {
                eprintln!("kdrport DUMP #{serial}: PNG не записан: {error}");
                None
            }
        };
        let center = self.dump_center();
        let text = self.scene_dump(serial, center, radius, png_note.as_deref());
        eprint!("{text}");
    }
}
