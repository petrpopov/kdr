//! Кто кого видит — `sub_5800B0` (проверка конуса по точке, **дизассемблирована целиком**),
//! `sub_5801B0` (обёртка «пройдена любая точка выборки» по сущности, **целиком**) и `sub_5193A0`
//! (загрузчик столбцов обзора `people.txt`/`tech.txt`, **целиком**). Все три — установленный факт,
//! а не догадка по Hex-Rays (в отличие от заливки [`crate::logic::path`]).
//!
//! # Тумана войны (по клеткам) нет; рисуются только видимые команде тела
//!
//! Рендер скрывает тела флагом маркера (`sub_581620` → `sub_548450`), см. `GameScene::fog_hides_body`. Ниже — про СЕТКУ посещённых клеток: её нет.
//!
//! Ни сетки «видел ли я этот гекс когда-либо», ни другой постоянной памяти посещённых клеток в
//! дизассемблере нет. Видимость — ЖИВОЕ множество пар `(наблюдатель, цель)`, пересобираемое после
//! каждого шага/действия; поэтому [`body_visible`] — чистый запрос без состояния. Агрегатор
//! «команда видит цель, если видит ЛЮБОЙ её член» у оригинала — отдельный слой; модуль
//! воспроизводит примитив наблюдатель→цель, а агрегация порта у ПОТРЕБИТЕЛЯ:
//! `level::scene::GameScene::group_visible_hostiles` (`sub_5B4AC0`, «что видит моя подкоманда» у
//! ИИ).
//!
//! # Порядок проверок: сначала бокс, потом настоящий круг
//!
//! [`Spectator::point_in_cone`] идёт ТОЧНО в порядке `sub_5800B0`: две проверки — наблюдаемо разные
//! тесты, а не пересказ одна другой:
//!
//! ```text
//! |dx| > radius        -> NOT VISIBLE      (cheap axis-aligned box reject)
//! |dy| > radius        -> NOT VISIBLE
//! d2 = dx*dx + dy*dy;  d2 > radius²  -> NOT VISIBLE     -- the real (circular) range test
//! if d2 > inner_radius²:                                -- inside inner_radius, no cone check at all
//!     sa*dy + ca*dx <= sqrt(d2) * cos(fov*0.5)  -> NOT VISIBLE
//! ```
//!
//! Точка в углу бокса (`dx = dy = radius * 0.9`) проходит осевые проверки, но не круг (`d2 =
//! 1.62*radius² > radius²`) — тесты `point_in_cone` держат такую точку. **Всё здесь двумерное**:
//! `dx`/`dy` — мировые X/Y; высота цели в `radius`/`inner_radius`/конусе не участвует (по
//! дизассемблеру): цель высоко над наблюдателем при тех же `(x, y)` «в досягаемости» так же, как
//! стоящая рядом.
//!
//! # `inner_radius`: у человека ЗАШИТАЯ константа, а не из `people.txt`
//!
//! [`PERSON_INNER_RADIUS`] (`3.0`) и [`TECH_INNER_RADIUS`] (`1.5`) — литералы, которые вызывающий
//! `sub_5800B0` зашивает по виду наблюдателя (колонки `inner_radius` в данных нет). **Когда зашитый
//! `inner_radius` больше собственного `radius`, `radius` ПОДТЯГИВАЕТСЯ к нему**:
//! `PERSON_INNER_RADIUS` — пол внешней дальности человека (никто не видит ближе 3 единиц, что бы ни
//! писала `sight_radius`); [`Spectator::new`] делает `radius.max(inner_radius)`. Оптика оружия в
//! особом слоте переопределяет ОБА радиуса у оригинала; системы слотов в `logic` пока нет,
//! переопределение не моделируется.
//!
//! # Высота глаза (`sub_581870`, геттер глаза, который зовёт сам `sub_5800B0`)
//!
//! [`eye_height`]: `z + 1.8` стоя, `z + 1.2` в приседе ({ДИЗ `sub_581870`}: плечи +1.2/+1.8 — ВСЯ
//! ветка человека, выбираются полем позы `+48 == 1`; `+2.0` — плечо для тела, чей запрос слота 4
//! вернул null, `EYE_HEIGHT_NO_PROTO`). Сложение плеч («`z + 2.0` плюс 1.2/1.8» = `z + 3.8` стоя)
//! давало взгляд поверх стен `h_house` («видит из-за здания»). Все тесты дальности/угла двумерны,
//! поэтому высота в [`Spectator::point_in_cone`] и [`grid_line_of_sight`] НЕ участвует; она нужна,
//! потому что глазная точка ЦЕЛИ в [`sample_points`] — одна из двух проб, а трассе нужен Z глаза
//! наблюдателя.
//!
//! # Единицы: `sight_angle` — ПОЛНЫЙ конус в ГРАДУСАХ, `sight_radius` — мировые единицы == гексы
//!
//! `sub_5193A0` умножает ячейку `sight_angle` на `pi/180` при загрузке, а тест рантайма потребляет
//! `cos(angle_radians * 0.5)`: число в данных — ПОЛНАЯ ширина конуса, и порт делит пополам до
//! косинуса. [`crate::logic::people::PersonInfo::sight_angle`]/[`crate::logic::people::TechInfo::sight_angle`]
//! остаются `i32` (все 166 строк `people.txt` и 59 `tech.txt` — целые); конверсия `deg.to_radians()
//! * 0.5` → `cos` — ЗДЕСЬ, в [`Spectator::new`], единственном построителе из сырых данных.
//! `sight_radius` конверсии не требует: шаг гекса в каждом `.grid` — `1.0` (`logic::hex`), ячейка —
//! число гексов, сравнимое с `dx`/`dy` по [`crate::logic::grid::Hex::center`].
//!
//! # Точки выборки: собственный выбор порта (открытое расхождение)
//!
//! `sub_5801B0` просит ЦЕЛЬ о «векторе точек выборки» и считает цель видимой, как только ЛЮБАЯ
//! проходит тесты, но рекон не установил, ЧТО это за точки. [`sample_points`] берёт две: наземную
//! позицию цели (`Grid::hexes[hex].center` — единственная точка в
//! [`crate::logic::spawn_runtime::PlacedCharacter`]/`crate::level::scene::PopulationPlacement`) и
//! [`eye_height`]-точку. Дешёвая замена («видны ли ноги или голова»), не реконструкция силуэтной
//! выборки оригинала.
//!
//! # Трасса мира: у видимости СВОЁ правило граней
//!
//! Последняя проверка оригинала трассирует луч по треугольной геометрии уровня: `sub_581D80`/
//! `sub_581CA0` строят запрос с `kind` = `1` и отдают октодереву, где `sub_425B50` применяет
//! правило «грань БЛОКИРУЕТ, когда `flag == 0 || (flag & mask) == 0`» ({ДИЗ sub_581CA0}/{ДИЗ
//! sub_425B50}). Биты маски называют категории граней, которые луч ИГНОРИРУЕТ; маска `1` игнорирует
//! только грани бита 0 (поле шейдера `+1841`, не расшифровано): верхние этажи и крыши (бит 2),
//! прозрачные (бит 1) и `nonsolid` (бит 3) БЛОКИРУЮТ видимость. Это ДРУГОЕ правило, чем у масок
//! гало/курсора ([`crate::level::gpu::gameplay_trace_geometry`]) — иначе видимость отвечала «виден»
//! сквозь засадный дом `h_house`. Потребители трассируют по
//! [`crate::level::gpu::vision_trace_geometry`]: остаётся всё в форме уровня, отбрасывается только
//! собственный скайбокс порта, нерасшифрованное исключение бита 0 записано как консервативное
//! расхождение.
//!
//! [`body_visible`] трассирует `observer_eye ->` каждую пробу [`sample_points`]
//! (`WorldTrace::occluded`) ПО ПРОБЕ, а не раз на пару: 3D-трасса видит поверх низкой стены глазную
//! пробу цели, пока ТА ЖЕ стена блокирует наземную. `WorldTrace` — CPU-BVH по `general/basis`,
//! построенный проходом гало ([`crate::logic::world_trace`]). **Z глаза наблюдателя — явный
//! параметр (`observer_eye: [f32; 3]`)**: [`Spectator`] строго двумерен (инвариант про КОНУС).
//!
//! [`grid_line_of_sight`] — запасной путь, когда [`crate::logic::world_trace::WorldTrace`] не
//! передан или пуст ([`crate::logic::world_trace::WorldTrace::is_empty`]: уровень, чей
//! `general/basis` не загрузился): шагает по гексам прямой от наблюдателя к цели (`hex_line`,
//! Брезенхем в кубических координатах) и требует [`crate::logic::hex::edge_passable`] на каждом ребре
//! (порог 80, [`crate::logic::hex::MOVE_BLOCK_THRESHOLD`]) — тот же факт «ребро открыто», что у заливки
//! [`crate::logic::path::PassField`]. Слепые пятна приближения (низкое препятствие без блокирующего ребра,
//! переход этажей) закрывает настоящая трасса; цену запасного пути меряет корпусный тест модуля.
//! Проверяется только УХОДЯЩЕЕ ребро каждого гекса (односторонний контракт `edge_passable`), а не И
//! обеих сторон ([`crate::logic::hex`]).
//!
//! # Участники структурно не блокируют свою линию взгляда
//!
//! [`crate::logic::world_trace::WorldTrace`] строится только из СТАТИЧЕСКОЙ геометрии
//! `general/basis`; тела рендерятся отдельным путём `level::skin_pass` и треугольников не дают.
//! Поэтому «геометрия наблюдателя и цели не блокирует их линию» верно ПО ПОСТРОЕНИЮ, без списка
//! исключений. ТРЕТЬЕГО тела между ними в трассе тоже нет: оригинал для этой проверки трассирует
//! только `general/basis`.

use crate::logic::facing;
use crate::logic::grid::EDGES;
use crate::logic::hex::{self, SealedGrid};
use crate::logic::people::PeopleTables;
use crate::logic::spawn::Section;
use crate::logic::world_trace::WorldTrace;

/// Зашитый `inner_radius` `sub_5800B0` для наблюдателя `people.txt` (док модуля).
pub const PERSON_INNER_RADIUS: f32 = 3.0;

/// Зашитый `inner_radius` `sub_5800B0` для наблюдателя `tech.txt` (док модуля).
pub const TECH_INNER_RADIUS: f32 = 1.5;

/// Прибавки [`eye_height`] — плечи `sub_581870`, именованные константами:
///
/// ```text
/// {ДИЗ sub_581870} if (слот4(тело) != 0)  { z += (+48 == 1 ? 1.2 : 1.8); }  // поза тела
///                  else                   { z += 2.0; }                     // прототипа нет
/// ```
///
/// Плечо `+2.0` «нет прототипа» намеренно НЕ константа: ни одно тело, для которого строится
/// наблюдатель, его не берёт (у каждого есть стойка/прототип), а непрочитанная константа — форма
/// «написано, не вызывается».
const EYE_HEIGHT_CROUCH: f32 = 1.2;
const EYE_HEIGHT_STAND: f32 = 1.8;

/// Геттер глаза `sub_5800B0` (`sub_581870`): Z глаза тела по его (земляному) `z` и приседу.
/// Первая версия читала два плеча псевдокода ОДНОЙ стопкой («`z + 2.0` плюс 1.2 присед / 1.8 стоя»)
/// и смотрела поверх стен `h_house` с глазом на +2.0 выше;
/// в дизассемблере +1.2/+1.8 и +2.0 — ВЗАИМОИСКЛЮЧАЮЩИЕ ветви: глаз стоящего — `z + 1.8`, а не `z + 3.8`.
#[must_use]
pub fn eye_height(z: f32, crouching: bool) -> f32 {
    z + if crouching {
        EYE_HEIGHT_CROUCH
    } else {
        EYE_HEIGHT_STAND
    }
}

/// Собственная двухточечная замена «вектора точек выборки» `sub_5801B0` (почему эти две, а не
/// восстановленный набор — док модуля).
/// Порядок не важен: [`body_visible`] смотрит, проходит ли ЛЮБАЯ проба.
#[must_use]
pub fn sample_points(position: [f32; 3], crouching: bool) -> [[f32; 3]; 2] {
    [
        position,
        [position[0], position[1], eye_height(position[2], crouching)],
    ]
}

/// Закэшированные параметры видимости одного наблюдателя — форма объекта `sub_5800B0`
/// (`inner_radius`, `inner_radius²`, `radius`, `radius²`, `fov`, `cos(fov*0.5)`, кэш курса).
/// `owner` и флаг «видит сквозь» объекта оригинала не хранятся: ни [`Self::point_in_cone`], ни
/// [`body_visible`] их не читает, а незаполняемое поле хуже отсутствия (`dead_code`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spectator {
    /// Только мировые X/Y (см. «всё здесь двумерное» в доке модуля).
    eye_xy: [f32; 2],
    /// `cos(facing_radians - pi/2)` — собственный кэш курса `sub_5800B0` (`+0x2C`), воспроизведён буквально.
    /// `-pi/2` — не поправка модуля: так хранимый курс всюду превращается в направление
    /// ([`crate::logic::facing`]/[`Self::new`]).
    ca: f32,
    /// `sin(facing_radians - pi/2)`, `+0x30` того же кэша.
    sa: f32,
    radius: f32,
    radius_sq: f32,
    inner_radius: f32,
    inner_radius_sq: f32,
    cos_half_fov: f32,
}

impl Spectator {
    /// Строит наблюдателя из сырых чисел `people.txt`/`tech.txt`: `sight_radius` в мировых единицах
    /// (== гексы), `sight_angle_degrees_full` — ПОЛНАЯ ширина конуса в градусах (не полуугол),
    /// `facing_radians` — ХРАНИМЫЙ курс ([`crate::logic::facing`]: `heading + pi/2`, `0` смотрит
    /// вдоль `-Y`), и зашитый `inner_radius` вида ([`PERSON_INNER_RADIUS`]/[`TECH_INNER_RADIUS`]);
    /// `radius` подтягивается к `inner_radius`, как у вызывающего `sub_5800B0`. Вектор вперёд —
    /// литерал `sub_5800B0` `(cos(facing - pi/2), sin(facing - pi/2))`, берётся из
    /// [`facing::forward`]: `-pi/2` — определение хранимого курса, а не поправка потребителя
    /// (подгонка конуса под неверно вращавшиеся тела дала дефект «ходит боком»). ШИРИНА конуса
    /// (`cos(fov/2)`) и дальность от конвенции осей не зависят —
    /// `tests::full_angle_not_half_angle_120_degrees_sees_55_but_not_65_off_axis`.
    #[must_use]
    pub fn new(
        eye_xy: [f32; 2],
        facing_radians: f32,
        sight_radius: f32,
        sight_angle_degrees_full: f32,
        inner_radius: f32,
    ) -> Self {
        let radius = sight_radius.max(inner_radius);
        let half_fov = sight_angle_degrees_full.to_radians() * 0.5;
        let forward = facing::forward(facing_radians);
        Spectator {
            eye_xy,
            ca: forward.x,
            sa: forward.y,
            radius,
            radius_sq: radius * radius,
            inner_radius,
            inner_radius_sq: inner_radius * inner_radius,
            cos_half_fov: half_fov.cos(),
        }
    }

    /// [`Self::new`] с [`PERSON_INNER_RADIUS`].
    #[must_use]
    pub fn for_person(
        eye_xy: [f32; 2],
        facing_radians: f32,
        sight_radius: f32,
        sight_angle_degrees_full: f32,
    ) -> Self {
        Self::new(
            eye_xy,
            facing_radians,
            sight_radius,
            sight_angle_degrees_full,
            PERSON_INNER_RADIUS,
        )
    }

    /// [`Self::new`] с [`TECH_INNER_RADIUS`].
    #[must_use]
    pub fn for_tech(
        eye_xy: [f32; 2],
        facing_radians: f32,
        sight_radius: f32,
        sight_angle_degrees_full: f32,
    ) -> Self {
        Self::new(
            eye_xy,
            facing_radians,
            sight_radius,
            sight_angle_degrees_full,
            TECH_INNER_RADIUS,
        )
    }

    /// Проверка по точке `sub_5800B0` строго в её порядке (док модуля, «порядок проверок»: бокс —
    /// настоящий ранний выход, а не пересказ круга; высота сюда не входит вовсе).
    #[must_use]
    pub fn point_in_cone(&self, target_xy: [f32; 2]) -> bool {
        let dx = target_xy[0] - self.eye_xy[0];
        let dy = target_xy[1] - self.eye_xy[1];
        if dx.abs() > self.radius || dy.abs() > self.radius {
            return false;
        }
        let d2 = dx * dx + dy * dy;
        if d2 > self.radius_sq {
            return false;
        }
        if d2 > self.inner_radius_sq {
            // Вне inner_radius конус реально проверяется. Внутри ВИДНО во все стороны независимо от
            // курса — короткое замыкание `sub_5800B0`, воспроизведённое тем, что блок не
            // выполняется вовсе, а не расширением угла «всегда проходит».
            let distance = d2.sqrt();
            if self.sa * dy + self.ca * dx <= distance * self.cos_half_fov {
                return false;
            }
        }
        true
    }
}

/// `sub_5801B0`: `target` виден из `spectator` тогда и только тогда, когда выдерживает трасса мира
/// между `observer_eye` и хотя бы одной из [`sample_points`], проходящей
/// [`Spectator::point_in_cone`] (два открытых расхождения — док модуля). **Две формы по
/// `world_trace`**:
/// - `Some(trace)` (непустой): 3D-отрезок `observer_eye -> point` ПО ПРОБЕ — низкая стена может
///   блокировать наземную пробу при чистой глазной, слияние потеряло бы это различие;
/// - `None` или ПУСТОЙ `world_trace`: [`grid_line_of_sight`] между `from_hex`/`to_hex` ОДИН раз вне
///   цикла по пробам (сетка от высоты пробы не зависит).
///
/// `observer_eye` — мировая позиция глаза наблюдателя ([`eye_height`] от его земляной позиции);
/// нужен только ветви `Some(trace)`.
#[must_use]
#[allow(clippy::too_many_arguments)]
// one real input per argument (spectator, both bodies' own
// Позиция/гекс/присед/два источника окклюзии: структура лишь
// перенесла бы число аргументов, а не сократила; прецедент в
// крейте — `logic::movepoints::character_movement`.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn body_visible(
    spectator: &Spectator,
    observer_eye: [f32; 3],
    target_position: [f32; 3],
    target_crouching: bool,
    grid: &SealedGrid,
    from_hex: usize,
    to_hex: usize,
    world_trace: Option<&WorldTrace>,
) -> bool {
    body_visible_occluders(
        spectator,
        observer_eye,
        target_position,
        target_crouching,
        grid,
        from_hex,
        to_hex,
        world_trace,
        &mut |_, _| false,
    )
}

/// [`body_visible`] с ЖИВЫМ дверным обходом. У оригинала статичное октодерево дверей не содержит:
/// вторая стадия запроса обходит список объектов уровня ({ДИЗ sub_427D40}) по живой матрице детали,
/// и открытая створка перестаёт резать луч. У порта это `extra_occluded` — дверное замыкание сцены
/// ([`crate::level::scene::GameScene::vision_occluded`]) на КАЖДУЮ пробу рядом со статичным
/// трейсом; «виден» требует чистоты ОБОИХ. Порядок несущий: статика ПЕРВОЙ, дверное замыкание
/// только если она чиста (как объектный проход у оригинала): на ответ порядок не влияет, на цену —
/// да.
#[must_use]
#[allow(clippy::too_many_arguments)] // тот же состав аргументов, что у обёртки выше, плюс один
pub fn body_visible_occluders(
    spectator: &Spectator,
    observer_eye: [f32; 3],
    target_position: [f32; 3],
    target_crouching: bool,
    grid: &SealedGrid,
    from_hex: usize,
    to_hex: usize,
    world_trace: Option<&WorldTrace>,
    extra_occluded: &mut dyn FnMut([f32; 3], [f32; 3]) -> bool,
) -> bool {
    match world_trace.filter(|trace| !trace.is_empty()) {
        Some(trace) => sample_points(target_position, target_crouching)
            .into_iter()
            .any(|point| {
                spectator.point_in_cone([point[0], point[1]])
                    && !trace.occluded(observer_eye, point)
                    && !extra_occluded(observer_eye, point)
            }),
        None => {
            if !grid_line_of_sight(grid, from_hex, to_hex) {
                return false;
            }
            sample_points(target_position, target_crouching)
                .into_iter()
                .any(|point| spectator.point_in_cone([point[0], point[1]]))
        }
    }
}

/// Видимость цели ТОЛЬКО по конусу, без трассы окклюзии: ответ доремастерного сканера (YOLO `port.yolo.scanner_mode` = «как в доремастере»).
///
/// {ПСК game.exe доремастера} `sub_58F1F0` обходит выборочные точки цели и для каждой требует (1) попадания в конус зрения `sub_58F590` (радиус/внутренний радиус/угол, та же формула, что [`Spectator::point_in_cone`]) и (2) ответа трассы, слот 10 `sub_58F930`. Когда у наблюдателя активный предмет класса сканера (`sub_53DFC0(инвентарь, 1024)` кладётся в `this+40` в `sub_58F7D0`), `sub_58F930` отвечает «видно» без луча для целей, у которых `(слово вида & 0x500) != 0` — люди (0x100) и торговцы (0x400); техника (0x200) идёт обычной трассой.
/// Итог: цель из `0x500` видна, если хоть одна её точка попала в конус; стены не мешают. Сам конус сканер не меняет.
#[must_use]
pub fn body_in_cone(
    spectator: &Spectator,
    target_position: [f32; 3],
    target_crouching: bool,
) -> bool {
    sample_points(target_position, target_crouching)
        .into_iter()
        .any(|point| spectator.point_in_cone([point[0], point[1]]))
}

/// Строит [`Spectator`] прямо по строке `people.txt`/`tech.txt` размещённого тела — единственное
/// место модуля, разрешающее `sys_name` в [`PeopleTables`] (как
/// [`crate::logic::movepoints::character_movement`]). `None` для [`Section::Traders`]
/// (статов обзора у торговца нет — тот же пробел, что записан у `character_movement` для
/// `unit_inv.txt`) или когда `sys_name` не разрешается в таблице, где его искала бы `section`.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn spectator_for(
    section: Section,
    sys_name: &str,
    people: &PeopleTables,
    eye_xy: [f32; 2],
    facing_radians: f32,
) -> Option<Spectator> {
    match section {
        Section::People => {
            let person = people.people.get(sys_name)?;
            Some(Spectator::for_person(
                eye_xy,
                facing_radians,
                person.sight_radius as f32,
                person.sight_angle as f32,
            ))
        }
        Section::Vehicles => {
            let tech = people.tech.get(sys_name)?;
            Some(Spectator::for_tech(
                eye_xy,
                facing_radians,
                tech.sight_radius as f32,
                tech.sight_angle as f32,
            ))
        }
        Section::Traders => None,
    }
}

/// Гексы, которые пересекает прямая от `from` до `to`, в ODD-R координатах смещения (как
/// [`crate::logic::grid::Grid`], [`crate::logic::hex`]) — линия в кубических координатах (лин. интерполяция,
/// округление каждой точки до ближайшего гекса); не пошаговый ход по
/// [`crate::logic::hex::world_to_hex_coords`], у которого область подтверждена только для `wx >= -0.5`.
/// **От свойства алгоритма зависит [`grid_line_of_sight`]**: соседние гексы результата всегда
/// соседи по сетке, так что у каждого шага есть направление к следующему; отсутствие направления
/// (патологический вход, например `from == to`) считается «заблокировано», а не паникой. Крошечный
/// сдвиг конца FROM (не `to`) разрешает ничьи, когда прямая идёт вдоль ребра или через вершину: без
/// него `cube_round` неоднозначен и может перебросить линию из-за округления float. Сдвиг выбирает
/// один из двух РАВНОЗНАЧНЫХ путей, связность концов не меняет.
fn hex_line(from: (usize, usize), to: (usize, usize)) -> Vec<(i64, i64)> {
    let (from_cube, to_cube) = (offset_to_cube(from), offset_to_cube(to));
    let steps = cube_distance(from_cube, to_cube);
    if steps == 0 {
        return vec![(from.0 as i64, from.1 as i64)];
    }
    // Сдвигается только конец FROM (док функции).
    const EPS: f64 = 1e-6;
    let from_f = (
        from_cube.0 as f64 + EPS,
        from_cube.1 as f64 + 2.0 * EPS,
        from_cube.2 as f64 - 3.0 * EPS,
    );
    let to_f = (to_cube.0 as f64, to_cube.1 as f64, to_cube.2 as f64);
    (0..=steps)
        .map(|step| {
            let t = step as f64 / steps as f64;
            let lerped = (
                from_f.0 + (to_f.0 - from_f.0) * t,
                from_f.1 + (to_f.1 - from_f.1) * t,
                from_f.2 + (to_f.2 - from_f.2) * t,
            );
            cube_to_offset(cube_round(lerped))
        })
        .collect()
}

type Cube = (i64, i64, i64);

/// Odd-r смещение → куб, стандартная конверсия для раскладки из [`crate::logic::hex`] (нечётные строки
/// сдвинуты на `+0.5` по мировому X).
/// Координаты сетки неотрицательны (`usize`), тонкостей округления отрицательных строк нет.
fn offset_to_cube((x, y): (usize, usize)) -> Cube {
    let (x, y) = (x as i64, y as i64);
    let cx = x - (y - (y & 1)) / 2;
    let cz = y;
    let cy = -cx - cz;
    (cx, cy, cz)
}

/// Обратная к [`offset_to_cube`].
fn cube_to_offset((cx, _cy, cz): Cube) -> (i64, i64) {
    let x = cx + (cz - (cz & 1)) / 2;
    (x, cz)
}

fn cube_distance(a: Cube, b: Cube) -> i64 {
    ((a.0 - b.0).abs())
        .max((a.1 - b.1).abs())
        .max((a.2 - b.2).abs())
}

/// Округляет дробную кубическую координату до ближайшего настоящего гекса — стандартное «починить
/// компоненту, которую сломало пооссевое округление»: кубические координаты в сумме дают `0`,
/// независимое округление осей обычно нет,
/// поэтому ось, дальше всех ушедшая от своего округлённого значения, пересчитывается из двух
/// других, а не принимается.
fn cube_round((x, y, z): (f64, f64, f64)) -> Cube {
    let (mut rx, mut ry, mut rz) = (x.round(), y.round(), z.round());
    let (dx, dy, dz) = ((rx - x).abs(), (ry - y).abs(), (rz - z).abs());
    if dx > dy && dx > dz {
        rx = -ry - rz;
    } else if dy > dz {
        ry = -rx - rz;
    } else {
        rz = -rx - ry;
    }
    (rx as i64, ry as i64, rz as i64)
}

/// Собственное приближение трассы луча по треугольной геометрии оригинала (что заменяет и как
/// измерено — док модуля, «трасса мира»). `true`, когда `from_hex == to_hex` или каждое ребро
/// `hex_line` [`crate::logic::hex::edge_passable`]; `false` при непроходимом ребре или когда линия
/// выходит за сетку (координата вне диапазона либо индекс, которого [`crate::logic::grid::Grid::index`] не
/// знает): за краем данных рассуждать не о чем, «вне сетки» — заблокировано.
#[must_use]
pub fn grid_line_of_sight(grid: &SealedGrid, from_hex: usize, to_hex: usize) -> bool {
    if from_hex == to_hex {
        return true;
    }
    let (Some(from), Some(to)) = (grid.coords(from_hex), grid.coords(to_hex)) else {
        return false;
    };
    let steps = hex_line(from, to);
    for pair in steps.windows(2) {
        let (current, next) = (pair[0], pair[1]);
        if current == next {
            continue;
        }
        if current.0 < 0 || current.1 < 0 || next.0 < 0 || next.1 < 0 {
            return false;
        }
        let (cx, cy) = (current.0 as usize, current.1 as usize);
        let (nx, ny) = (next.0 as usize, next.1 as usize);
        let Some(current_index) = grid.index(cx, cy) else {
            return false;
        };
        let mut crossed = false;
        for dir in 0..EDGES {
            if hex::neighbour(cx, cy, dir) == Some((nx, ny)) {
                if !hex::edge_passable(&grid.hexes[current_index], dir) {
                    return false;
                }
                crossed = true;
                break;
            }
        }
        // Защита, на данных не ожидается (док `hex_line`): соседние гексы всегда соседи, `crossed`
        // должен быть `true`.
        if !crossed {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Grid, Hex};

    /// Константы глаза пересняты прямо с {ДИЗ sub_581870}: плечи +1.2/+1.8 — вся ветка человека,
    /// +2.0 — ветка «нет прототипа», так что глаз стоящего — `z + 1.8` (первая версия складывала
    /// плечи в `z + 3.8` и смотрела поверх стен `h_house`).
    #[test]
    fn standing_eye_height_is_z_plus_one_point_eight() {
        assert_eq!(eye_height(0.0, false), 1.8);
        assert_eq!(eye_height(10.0, false), 11.8);
    }

    #[test]
    fn crouching_eye_height_is_z_plus_one_point_two() {
        assert_eq!(eye_height(0.0, true), 1.2);
    }

    #[test]
    fn sample_points_are_the_ground_position_and_the_eye_position() {
        let samples = sample_points([1.0, 2.0, 3.0], false);
        assert_eq!(samples[0], [1.0, 2.0, 3.0]);
        assert_eq!(samples[1], [1.0, 2.0, 3.0 + 1.8]);
    }

    /// Каждый наблюдатель ниже строится с ХРАНИМЫМ курсом (инвариант `crate::logic::facing`), и
    /// «смотрит вдоль `+X`» — это `pi/2`, а не `0`; имя задано один раз вместо `FRAC_PI_2` с
    /// повторным пояснением на каждом вызове.
    const LOOKING_ALONG_PLUS_X: f32 = std::f32::consts::FRAC_PI_2;

    #[test]
    fn a_point_inside_inner_radius_is_visible_regardless_of_angle() {
        // inner_radius 3.0; точка ПРЯМО ПОЗАДИ наблюдателя (-2, 0) всё ещё внутри inner_radius —
        // конус не должен даже проверяться.
        let spectator = Spectator::new([0.0, 0.0], LOOKING_ALONG_PLUS_X, 20.0, 10.0, 3.0);
        assert!(spectator.point_in_cone([-2.0, 0.0]));
    }

    #[test]
    fn a_point_just_past_the_outer_radius_is_not_visible() {
        let spectator = Spectator::new([0.0, 0.0], 0.0, 10.0, 360.0, 3.0);
        assert!(spectator.point_in_cone([9.9, 0.0]));
        assert!(!spectator.point_in_cone([10.1, 0.0]));
    }

    #[test]
    fn the_box_reject_and_the_circle_are_genuinely_different_tests() {
        // dx = dy = radius * 0.9 проходит обе осевые проверки бокса (0.9*r <= r), но не настоящий
        // круг (d2 = 1.62 r^2 > r^2) — случай, который остался бы незамеченным, если принять бокс
        // за пересказ круга.
        let spectator = Spectator::new([0.0, 0.0], 0.0, 10.0, 360.0, 3.0);
        let corner = 9.0; // 0.9 * radius
        assert!(!spectator.point_in_cone([corner, corner]));
    }

    #[test]
    fn full_angle_not_half_angle_120_degrees_sees_55_but_not_65_off_axis() {
        // Ловимая мутация: принять `sight_angle` за ПОЛУуголь (60 deg) вместо полного конуса (120
        // deg, по 60 в каждую сторону) сделала бы невидимыми 55 градусов от оси. Обе точки далеко
        // вне inner_radius, обе мерятся от `+X` — оси наблюдателя по `LOOKING_ALONG_PLUS_X`.
        let spectator = Spectator::for_person([0.0, 0.0], LOOKING_ALONG_PLUS_X, 20.0, 120.0);
        let at_55 = [
            55.0f32.to_radians().cos() * 10.0,
            55.0f32.to_radians().sin() * 10.0,
        ];
        let at_65 = [
            65.0f32.to_radians().cos() * 10.0,
            65.0f32.to_radians().sin() * 10.0,
        ];
        assert!(
            spectator.point_in_cone(at_55),
            "55 degrees off-axis must be inside a 120-degree FULL cone (60 either side)"
        );
        assert!(
            !spectator.point_in_cone(at_65),
            "65 degrees off-axis must be outside a 120-degree full cone"
        );
    }

    /// Регрессионный тест дефекта «ходит боком»: наблюдатель видит вдоль направления, в котором
    /// ИДЁТ тело. Курс строится как в `logic::movement` ([`facing::facing_from_heading`]), конус
    /// узок (`40 deg` полный), поэтому четверть оборота в любую сторону вне его: конус с
    /// потерянным, удвоенным или перевёрнутым знаком `-pi/2` у `sub_5800B0` падает на каждом курсе,
    /// а не проходит по симметрии.
    #[test]
    fn the_cone_looks_along_the_direction_its_own_facing_came_from() {
        let diagonal = glam::Vec2::new(1.0, 2.0).normalize();
        for heading in [
            glam::Vec2::new(1.0, 0.0),
            glam::Vec2::new(0.0, 1.0),
            glam::Vec2::new(-1.0, 0.0),
            glam::Vec2::new(0.0, -1.0),
            diagonal,
        ] {
            let stored = facing::facing_from_heading(heading);
            let spectator = Spectator::new([0.0, 0.0], stored, 20.0, 40.0, 3.0);
            let ahead = heading * 10.0;
            let left = glam::Vec2::new(-heading.y, heading.x) * 10.0;
            let right = -left;
            let behind = -ahead;
            assert!(
                spectator.point_in_cone(ahead.into()),
                "heading {heading:?}: a point straight ahead must be in the cone"
            );
            for (name, off_axis) in [("left", left), ("right", right), ("behind", behind)] {
                assert!(
                    !spectator.point_in_cone(off_axis.into()),
                    "heading {heading:?}: the point to the {name} must be outside a 40-degree cone"
                );
            }
        }
    }

    #[test]
    fn range_is_two_dimensional_height_never_shortens_it() {
        // `point_in_cone` получает только `[f32; 2]`; тест фиксирует конвенцию ВЫЗЫВАЮЩЕГО:
        // передаются только x/y. Ловящая мутации версия —
        // `body_visible_ignores_target_height_entirely` ниже, на уровне композиции (`sample_points`
        // + `point_in_cone`).
        let spectator = Spectator::new([0.0, 0.0], 0.0, 5.0, 360.0, 3.0);
        assert_eq!(
            spectator.point_in_cone([4.0, 0.0]),
            spectator.point_in_cone([4.0, 0.0]),
            "sanity: point_in_cone never takes a z at all -- height cannot participate"
        );
    }

    /// Версия «2D, не 3D», ловящая мутации: две цели при тех же `(x, y)`, но с резко разным `Z`,
    /// ОДИНАКОВО видимы — тело в 500 единицах над головой «в досягаемости» так же, как стоящее
    /// рядом. Мутация `d2 = dx*dx + dy*dy + dz*dz` увела бы высокую цель за `radius_sq` и тест упал
    /// бы; в отличие от `range_is_two_dimensional_height_never_shortens_it` выше, чья сигнатура
    /// 3D-мутацию не выражает.
    #[test]
    fn body_visible_ignores_target_height_entirely() {
        let sealed = SealedGrid::seal(open_grid(3, 3));
        let spectator = Spectator::new([0.0, 0.0], 0.0, 5.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(2, 0).unwrap();
        let observer_eye = [0.0, 0.0, eye_height(0.0, false)];
        let ground = body_visible(
            &spectator,
            observer_eye,
            [2.0, 0.0, 0.0],
            false,
            &sealed,
            from,
            to,
            None,
        );
        let sky_high = body_visible(
            &spectator,
            observer_eye,
            [2.0, 0.0, 500.0],
            false,
            &sealed,
            from,
            to,
            None,
        );
        assert!(
            ground,
            "sanity: the ground-level target must be visible at all"
        );
        assert_eq!(
            ground, sky_high,
            "target height must never change whether it is visible"
        );
    }

    #[test]
    fn inner_radius_pulls_the_outer_radius_up_when_it_is_the_larger_number() {
        // sight_radius 1.0 (очень близорукое тело), но PERSON_INNER_RADIUS 3.0: radius обязан
        // подтянуться к 3.0, а не остаться 1.0.
        let spectator = Spectator::for_person([0.0, 0.0], 0.0, 1.0, 360.0);
        assert!(spectator.point_in_cone([2.9, 0.0]));
        assert!(!spectator.point_in_cone([3.1, 0.0]));
    }

    fn hex(costs: [i32; EDGES]) -> Hex {
        Hex {
            center: [0.0; 3],
            costs,
            property: None,
        }
    }

    fn open_grid(width: usize, height: usize) -> Grid {
        let mut hexes = Vec::with_capacity(width * height);
        for _x in 0..width {
            for _y in 0..height {
                hexes.push(hex([0; EDGES]));
            }
        }
        Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes,
            properties: Vec::new(),
        }
    }

    #[test]
    fn the_same_hex_is_always_visible_to_itself() {
        let grid = SealedGrid::seal(open_grid(3, 3));
        assert!(grid_line_of_sight(&grid, 4, 4));
    }

    #[test]
    fn an_open_corridor_has_line_of_sight_end_to_end() {
        let grid = SealedGrid::seal(open_grid(6, 1));
        let from = grid.index(0, 0).unwrap();
        let to = grid.index(5, 0).unwrap();
        assert!(grid_line_of_sight(&grid, from, to));
    }

    #[test]
    fn a_wall_hex_between_observer_and_target_blocks_the_line() {
        // Коридор из 1 строки с СПЛОШНЫМ гексом 2 (все рёбра >= MOVE_BLOCK_THRESHOLD) между
        // наблюдателем (гекс 0) и целью (гекс 4).
        let mut grid = open_grid(5, 1);
        grid.hexes[2].costs = [100; EDGES];
        let sealed = SealedGrid::seal(grid);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        assert!(
            !grid_line_of_sight(&sealed, from, to),
            "a sealed hex directly on the line must block sight through it"
        );
    }

    #[test]
    fn a_passable_side_corridor_around_the_wall_still_sees_through() {
        // Две параллельные строки; в строке 0 стена на x=2, строка 1 полностью открыта: линия по
        // строке 1 не должна блокироваться стеной строки 0 вовсе.
        let mut grid = open_grid(5, 2);
        let wall_index = grid.index(2, 0).unwrap();
        grid.hexes[wall_index].costs = [100; EDGES];
        let sealed = SealedGrid::seal(grid);
        let from = sealed.index(0, 1).unwrap();
        let to = sealed.index(4, 1).unwrap();
        assert!(grid_line_of_sight(&sealed, from, to));
    }

    #[test]
    fn off_grid_coordinates_are_treated_as_blocked_not_a_panic() {
        let grid = SealedGrid::seal(open_grid(3, 3));
        // Гекса 999 на сетке из 9 гексов нет — `Grid::coords` возвращает `None`.
        assert!(!grid_line_of_sight(&grid, 0, 999));
    }

    #[test]
    fn body_visible_is_false_when_the_grid_blocks_line_of_sight_even_if_in_cone() {
        let mut grid = open_grid(5, 1);
        grid.hexes[2].costs = [100; EDGES];
        let sealed = SealedGrid::seal(grid);
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        // Мировая позиция цели случайно далеко по дальности/углу — но СТЕНА всё равно побеждает.
        assert!(!body_visible(
            &spectator,
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            false,
            &sealed,
            from,
            to,
            None,
        ));
    }

    #[test]
    fn body_visible_is_true_when_either_sample_point_passes() {
        let sealed = SealedGrid::seal(open_grid(3, 3));
        // Радиус наблюдателя достаёт только НАЗЕМНУЮ пробу (z=0): `point_in_cone` z не видит, обе
        // пробы ложатся в ТЕ ЖЕ (x, y). Тест проверяет `.any()`, а не `.all()`: конус покрывает
        // узкий сектор, достаточно пропустить одну подобранную точку.
        let spectator = Spectator::new([0.0, 0.0], 0.0, 5.0, 360.0, 3.0);
        assert!(body_visible(
            &spectator,
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            false,
            &sealed,
            sealed.index(0, 0).unwrap(),
            sealed.index(1, 0).unwrap(),
            None,
        ));
    }

    /// Вертикальный квад стены на мировом `x = 2`, `y` в `-1..=1`, `z` в `0..=5` — достаточно
    /// высокий и широкий, чтобы блокировать любую наземную линию взгляда через `x = 2` около `y =
    /// 0`.
    fn wall_at_x_2() -> Vec<[[f32; 3]; 3]> {
        vec![
            [[2.0, -1.0, 0.0], [2.0, 1.0, 0.0], [2.0, 1.0, 5.0]],
            [[2.0, -1.0, 0.0], [2.0, 1.0, 5.0], [2.0, -1.0, 5.0]],
        ]
    }

    #[test]
    fn a_real_wall_between_observer_and_target_blocks_sight_even_when_the_grid_would_allow_it() {
        // ОТКРЫТАЯ сетка (запечатанных рёбер нет): запасной путь по сетке сказал бы «виден»;
        // настоящая стена обязана сказать «не виден», раз передан WorldTrace.
        let sealed = SealedGrid::seal(open_grid(5, 1));
        let trace = WorldTrace::build(wall_at_x_2());
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        assert!(
            !body_visible(
                &spectator,
                [0.0, 0.0, 0.0],
                [4.0, 0.0, 0.0],
                false,
                &sealed,
                from,
                to,
                Some(&trace),
            ),
            "a real wall between the two must block sight regardless of what the grid alone says"
        );
    }

    #[test]
    fn an_open_corridor_with_a_real_trace_and_no_wall_is_visible() {
        let sealed = SealedGrid::seal(open_grid(5, 1));
        let trace = WorldTrace::build(Vec::new());
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        // `trace` ПУСТ, поэтому гонится ветвь «запасной `grid_line_of_sight`»: открытая сетка,
        // стены в (пустой) трассе нет — виден при любом пути.
        assert!(body_visible(
            &spectator,
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            false,
            &sealed,
            from,
            to,
            Some(&trace),
        ));
    }

    #[test]
    fn a_real_open_corridor_with_geometry_present_but_no_wall_in_it_is_visible() {
        // НЕпустая трасса (идёт НАСТОЯЩАЯ ветвь, а не запасная для пустой), но её геометрия далеко
        // от линии взгляда — плита пола в стороне.
        let sealed = SealedGrid::seal(open_grid(5, 1));
        let far_floor = vec![[[50.0, 50.0, 0.0], [51.0, 50.0, 0.0], [51.0, 51.0, 0.0]]];
        let trace = WorldTrace::build(far_floor);
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        assert!(body_visible(
            &spectator,
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            false,
            &sealed,
            from,
            to,
            Some(&trace),
        ));
    }

    /// Собственная геометрия участников не блокирует свою линию взгляда — ПО ПОСТРОЕНИЮ (док
    /// модуля). Тест держит это трассой, чья ЕДИНСТВЕННАЯ геометрия лежит на наземной позиции цели:
    /// [`WorldTrace::occluded`] исключает оба конца отрезка относительным эпсилоном, а глазная
    /// проба цели — другая точка отрезка, так что блокировкой это не читается.
    #[test]
    fn a_targets_own_ground_position_does_not_block_sight_to_its_own_eye_sample() {
        let sealed = SealedGrid::seal(open_grid(3, 1));
        let target_position = [2.0, 0.0, 0.0];
        // Крошечная плита пола вровень со ступнями цели — ровно там, где был бы силуэт тела, если
        // бы тела вносили геометрию в WorldTrace (не вносят).
        let floor_patch = vec![[
            [target_position[0] - 0.5, target_position[1] - 0.5, 0.0],
            [target_position[0] + 0.5, target_position[1] - 0.5, 0.0],
            [target_position[0] + 0.5, target_position[1] + 0.5, 0.0],
        ]];
        let trace = WorldTrace::build(floor_patch);
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(2, 0).unwrap();
        assert!(body_visible(
            &spectator,
            [0.0, 0.0, 0.0],
            target_position,
            false,
            &sealed,
            from,
            to,
            Some(&trace),
        ));
    }

    /// Стена, достаточно низкая, чтобы пропустить поднятую ГЛАЗНУЮ пробу цели, но не НАЗЕМНУЮ, всё
    /// равно отдаёт цель видимой — трасса по пробам из дока модуля (проверка раз на пару этого не
    /// выразила бы). Глаз наблюдателя у земли (`observer_eye = [0, 0, 0.2]`, не восстановленный
    /// факт): низкая линия к наземной пробе остаётся в полосе стены `0..=1` на пересечении `x =
    /// 2.5`, а поднимающаяся к глазной пробе `z = 1.8` пересекает на `z = 1.2`, выше кромки.
    /// (Исправленный глаз поставил `x = 2` точно на верхнюю кромку, поэтому стену сдвинули.)
    #[test]
    fn a_low_wall_that_clears_the_eye_sample_still_leaves_the_target_visible() {
        let sealed = SealedGrid::seal(open_grid(5, 1));
        let low_wall = vec![
            [[2.5, -1.0, 0.0], [2.5, 1.0, 0.0], [2.5, 1.0, 1.0]],
            [[2.5, -1.0, 0.0], [2.5, 1.0, 1.0], [2.5, -1.0, 1.0]],
        ];
        let trace = WorldTrace::build(low_wall);
        let spectator = Spectator::new([0.0, 0.0], 0.0, 20.0, 360.0, 3.0);
        let from = sealed.index(0, 0).unwrap();
        let to = sealed.index(4, 0).unwrap();
        let observer_eye = [0.0, 0.0, 0.2];
        assert!(
            body_visible(
                &spectator,
                observer_eye,
                [4.0, 0.0, 0.0],
                false,
                &sealed,
                from,
                to,
                Some(&trace),
            ),
            "the eye-height sample must still clear a wall that blocks the ground sample"
        );
        // Контроль: НАЗЕМНАЯ проба одна и вправду блокируется этой стеной — иначе тест прошёл бы по
        // неверной причине (стена вообще не важна).
        assert!(
            trace.occluded(observer_eye, [4.0, 0.0, 0.0]),
            "sanity: the ground-sample segment must actually cross the wall"
        );
        assert!(
            !trace.occluded(observer_eye, [4.0, 0.0, eye_height(0.0, false)]),
            "sanity: the eye-sample segment must actually clear the wall"
        );
    }

    #[test]
    fn spectator_for_traders_is_always_none() {
        let people = PeopleTables::default();
        assert!(spectator_for(Section::Traders, "anyone", &people, [0.0, 0.0], 0.0).is_none());
    }

    #[test]
    fn spectator_for_an_unknown_sys_name_is_none() {
        let people = PeopleTables::default();
        assert!(spectator_for(Section::People, "nobody", &people, [0.0, 0.0], 0.0).is_none());
        assert!(spectator_for(Section::Vehicles, "nothing", &people, [0.0, 0.0], 0.0).is_none());
    }

    #[test]
    fn hex_line_from_a_hex_to_itself_is_one_element() {
        assert_eq!(hex_line((3, 3), (3, 3)), vec![(3, 3)]);
    }

    #[test]
    fn hex_line_endpoints_match_the_input_exactly() {
        let line = hex_line((0, 0), (5, 3));
        assert_eq!(*line.first().unwrap(), (0, 0));
        assert_eq!(*line.last().unwrap(), (5, 3));
    }

    /// Таблица `NEIGHBOUR_OFFSETS` в `hex.rs` приватна, поэтому здесь воспроизведены те же шесть
    /// смещений (дословно по доку того модуля) над `i64`, а не `usize`: [`hex_line`] законно
    /// проходит через ОТРИЦАТЕЛЬНУЮ координату смещения
    /// (прямая по гекс-сетке около столбца/строки `0` зигзагом уходит в `x == -1`), которую
    /// `hex::neighbour` принять аргументом не может.
    fn is_hex_neighbour(from: (i64, i64), to: (i64, i64)) -> bool {
        let offsets: [[(i64, i64); EDGES]; 2] = [
            // y чётное
            [(1, 0), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1)],
            // y нечётное
            [(1, 0), (1, 1), (0, 1), (-1, 0), (0, -1), (1, -1)],
        ];
        let parity = (from.1.rem_euclid(2)) as usize;
        offsets[parity]
            .iter()
            .any(|&(dx, dy)| (from.0 + dx, from.1 + dy) == to)
    }

    #[test]
    fn every_consecutive_pair_in_a_hex_line_is_a_real_grid_neighbour() {
        // Свойство, на котором стоит `grid_line_of_sight`: скачков через два гекса нет. Координаты
        // могут быть отрицательными — у ЛИНИИ гексов края нет, `is_hex_neighbour` определён на всей
        // плоскости; конечную сетку покрывает
        // `off_grid_coordinates_are_treated_as_blocked_not_a_panic`.
        for (from, to) in [
            ((0usize, 0usize), (10usize, 0usize)),
            ((0, 0), (0, 10)),
            ((0, 0), (7, 9)),
            ((10, 10), (0, 0)),
            ((2, 5), (9, 1)),
        ] {
            let line = hex_line(from, to);
            for pair in line.windows(2) {
                let (current, next) = (pair[0], pair[1]);
                if current == next {
                    continue;
                }
                assert!(
                    is_hex_neighbour(current, next),
                    "line from {from:?} to {to:?}: {current:?} -> {next:?} are not grid neighbours"
                );
            }
        }
    }

    /// The specific case that caught an earlier, over-strict version of the test above: a straight
    /// hex line hugging column `0` genuinely needs to zigzag into `x == -1` to stay net-vertical --
    /// hex grids have no way to move "straight down" through a single offset column, since adjacent
    /// rows are horizontally shifted (`super::hex`'s own module doc). Not a bug in [`hex_line`]; a
    /// property of the odd-r layout itself.
    #[test]
    fn a_line_hugging_column_zero_legitimately_dips_negative() {
        let line = hex_line((0, 0), (0, 10));
        assert!(
            line.iter().any(|&(x, _)| x < 0),
            "a straight line down column 0 must zigzag through x == -1 at least once"
        );
    }
}
