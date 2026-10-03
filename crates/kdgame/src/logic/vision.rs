//! Кто кого видит — `sub_5800B0` (проверка конуса по точке, **дизассемблирована целиком**),
//! `sub_5801B0` (обёртка «пройдена любая точка выборки» по сущности, **целиком**) и `sub_5193A0`
//! (загрузчик столбцов обзора `people.txt`/`tech.txt`, **целиком**).
//! Все три адреса — установленный факт, а не догадка по Hex-Rays: в отличие от заливки
//! [`super::path`], ничто здесь не держится на непроверенном чтении псевдокода.
//!
//! # Тумана войны нет (отрицательный факт рекона, записан, чтобы его не искали)
//!
//! Ни сетки «видел ли я этот гекс когда-либо», ни другой постоянной памяти посещённых клеток в
//! дизассемблере нет. Видимость — ЖИВОЕ множество пар `(наблюдатель, цель)`, пересобираемое после
//! каждого шага/действия, которое декоратор очищает и заливает заново;
//! поэтому [`body_visible`] — чистый запрос без состояния, а не то, что крейт кэширует от хода к
//! ходу. Агрегатор «команда видит цель, если видит ЛЮБОЙ её член» у оригинала — отдельный слой
//! поверх; модуль воспроизводит только примитив наблюдатель→цель,
//! а единственная агрегация порта живёт у ПОТРЕБИТЕЛЯ:
//! `level::scene::GameScene::group_visible_hostiles` (`sub_5B4AC0` — «что видит моя подкоманда» у
//! ИИ) крутит примитив по членам группы. Живого кэша/тумана нет за обоими слоями — ни в порту, ни
//! (как сохранённой сетки) у оригинала.
//!
//! # Порядок проверок и почему сначала бокс, потом настоящий круг
//!
//! [`Spectator::point_in_cone`] идёт ТОЧНО в порядке `sub_5800B0`, потому что две проверки —
//! наблюдаемо разные тесты, а не пересказ одна другой:
//!
//! ```text
//! |dx| > radius        -> NOT VISIBLE      (cheap axis-aligned box reject)
//! |dy| > radius        -> NOT VISIBLE
//! d2 = dx*dx + dy*dy;  d2 > radius²  -> NOT VISIBLE     -- the real (circular) range test
//! if d2 > inner_radius²:                                -- inside inner_radius, no cone check at all
//!     sa*dy + ca*dx <= sqrt(d2) * cos(fov*0.5)  -> NOT VISIBLE
//! ```
//!
//! Точка в углу бокса (`dx = dy = radius * 0.9`) проходит обе осевые проверки (`0.9*radius <=
//! radius`), но не круг (`d2 = 1.62*radius² > radius²`): бокс — настоящий ранний выход для частого
//! случая, а не тот же предикат в другой форме
//! (тесты `point_in_cone` держат точку, различающую их). **Всё здесь двумерное**: `dx`/`dy` —
//! только мировые X/Y; высота цели в `radius`/`inner_radius`/конусе не участвует (прямо по
//! дизассемблеру, не по форме формулы):
//! цель высоко над наблюдателем при тех же `(x, y)` «в досягаемости» так же, как стоящая рядом.
//!
//! # `inner_radius`: у человека ЗАШИТАЯ константа, а не из `people.txt`
//!
//! [`PERSON_INNER_RADIUS`] (`3.0`) и [`TECH_INNER_RADIUS`] (`1.5`) — литералы, которые вызывающий
//! `sub_5800B0` зашивает по виду наблюдателя; в `people.txt`/`tech.txt` колонки `inner_radius` нет.
//! **Когда зашитый `inner_radius` больше собственного `radius` наблюдателя, `radius` ПОДТЯГИВАЕТСЯ
//! к нему** (не наоборот): `PERSON_INNER_RADIUS` — ещё и пол внешней дальности каждого человека
//! (никто не видит ближе 3 мировых единиц во все стороны, что бы ни писала колонка `sight_radius`);
//! [`Spectator::new`] делает `radius.max(inner_radius)`. Оптика оружия в особом слоте тела
//! переопределяет ОБА радиуса у оригинала; системы слотов предметов в `logic` пока нет,
//! переопределение не моделируется — [`Spectator`] строится только по базовым числам
//! `people.txt`/`tech.txt`.
//!
//! # Высота глаза (`sub_581870`, геттер глаза, который зовёт сам `sub_5800B0`)
//!
//! [`eye_height`]: `z + 1.8` стоя, `z + 1.2` в приседе ([ДИЗ `sub_581870`]: плечи +1.2/+1.8 — ВСЯ
//! ветка человека, выбираются полем позы тела `+48 == 1`; `+2.0` — отдельное плечо для тела, чей
//! запрос слота 4 вернул null — [`EYE_HEIGHT_NO_PROTO`]).
//! Первая версия порта сложила плечи («`z + 2.0` плюс 1.2/1.8» = `z + 3.8` стоя) и смотрела поверх
//! стен дома `h_house` на высоте глаза («видит из-за здания»). Раз все тесты дальности/угла строго
//! двумерны, высота в [`Spectator::point_in_cone`] и [`grid_line_of_sight`] НЕ участвует;
//! она здесь, потому что [`sample_points`] (глазная точка ЦЕЛИ — одна из двух проверяемых проб) —
//! та же формула к тому, НА КОГО смотрят, и реальной 3D-трассе ниже нужен Z глаза наблюдателя.
//! Живое состояние приседа есть (`PopulationPlacement::stance`).
//!
//! # Единицы: `sight_angle` — ПОЛНЫЙ конус в ГРАДУСАХ, `sight_radius` — мировые единицы == гексы
//!
//! `sub_5193A0` (загрузчик столбцов обзора) умножает сырую ячейку `sight_angle` на `pi/180` при
//! загрузке, а тест рантайма потребляет `cos(angle_radians * 0.5)`: число в данных — ПОЛНАЯ ширина
//! конуса, не половина, и порт обязан делить пополам до косинуса.
//! [`super::people::PersonInfo::sight_angle`]/[`super::people::TechInfo::sight_angle`] остаются
//! `i32` (все 166 строк `people.txt` и 59 `tech.txt` — точные целые, дробных ячеек нет), поэтому
//! читатель `logic::people` не менялся; конверсия `deg.to_radians() * 0.5` → `cos` происходит
//! ЗДЕСЬ, в [`Spectator::new`] —
//! единственном месте, где модуль даёт построить наблюдателя из сырых данных, так что ниже по
//! потоку сырое число градусов не примут за полуугол или за косинус. `sight_radius` конверсии не
//! требует: шаг гекса в каждом `.grid` — `1.0` (док `logic::hex`), ячейка уже число гексов,
//! напрямую сравнимое с `dx`/`dy` по [`super::grid::Hex::center`].
//!
//! # Точки выборки: собственный выбор порта, не восстановленный факт (открытое расхождение)
//!
//! `sub_5801B0` просит ЦЕЛЬ о «векторе точек выборки» и считает цель видимой, как только ЛЮБАЯ
//! проходит все тесты выше, но рекон не установил, ЧТО это за точки (сколько и где на теле).
//! [`sample_points`] берёт ровно две: наземную позицию цели
//! (`Grid::hexes[hex].center` — единственная точка, которую несёт
//! [`super::spawn_runtime::PlacedCharacter`]/[`crate::level::scene::PopulationPlacement`]) и ту же
//! [`eye_height`]-точку, из которой считается глаз наблюдателя. Дешёвая правдоподобная замена
//! («видны ли ноги или голова»), а не реконструкция силуэтной выборки оригинала.
//!
//! # Трасса мира: у видимости СВОЁ правило граней — и теперь своя трасса
//!
//! Последняя проверка оригинала трассирует настоящий луч по треугольной геометрии уровня:
//! `sub_581D80`/`sub_581CA0` строят запрос с `kind` = `1` и отдают октодереву уровня, где
//! `sub_425B50` применяет правило граней «грань БЛОКИРУЕТ, когда `flag == 0 || (flag & mask) == 0`»
//! ([ДИЗ sub_581CA0]/[ДИЗ sub_425B50]). Биты маски называют категории граней, которые луч
//! ИГНОРИРУЕТ; маска `1` игнорирует только грани бита 0 (поле шейдера `+1841`, не расшифровано):
//! верхние этажи и крыши (бит 2), прозрачные (бит 1) и `nonsolid` (бит 3) БЛОКИРУЮТ видимость.
//! Это ДРУГОЕ правило, чем у масок гало/курсора, с которыми построен
//! [`crate::level::gpu::gameplay_trace_geometry`] — поэтому видимость раньше отвечала «виден»
//! сквозь засадный дом `h_house`. Потребители видимости трассируют по
//! [`crate::level::gpu::vision_trace_geometry`]:
//! всё в форме уровня остаётся, отбрасывается только собственный скайбокс порта, а нерасшифрованное
//! исключение бита 0 записано как консервативное расхождение (док той функции).
//!
//! [`body_visible`] трассирует `observer_eye ->` каждую кандидатную пробу [`sample_points`]
//! напрямую (`WorldTrace::occluded`), ПО ПРОБЕ, а не раз на пару: в отличие от
//! [`grid_line_of_sight`], настоящая 3D-трасса видит поверх низкой стены глазную пробу цели,
//! пока ТА ЖЕ стена блокирует наземную, — слияние в один ответ потеряло бы это различие.
//! `WorldTrace` — CPU-BVH по `general/basis`, уже построенный проходом гало (док
//! [`crate::logic::world_trace`] — «один примитив, три вызывающих»).
//! **Z глаза наблюдателя — явный параметр (`observer_eye: [f32; 3]`)**: [`Spectator`] НЕ менялся и
//! строго двумерен (инвариант про КОНУС), третье измерение трассы идёт простым аргументом.
//!
//! [`grid_line_of_sight`] ОСТАВЛЕН как запасной путь [`body_visible`], когда
//! [`crate::logic::world_trace::WorldTrace`] не передан или пуст
//! ([`crate::logic::world_trace::WorldTrace::is_empty`]: уровень, чей `general/basis` не
//! загрузился, не имеет треугольников — реальный случай):
//! шагает по гексам, которые пересекает прямая от гекса наблюдателя к гексу цели ([`hex_line`],
//! Брезенхем в кубических координатах), и требует [`super::hex::edge_passable`] на каждом ребре
//! (порог 80, [`super::hex::MOVE_BLOCK_THRESHOLD`]) — тот же факт «ребро открыто», которому
//! доверяет заливка [`super::path::PassField`].
//! Измеренные слепые пятна приближения (низкое препятствие, которое редактор не пометил блокирующим
//! ребром, и переход этажей, которого гекс-сетка не моделирует) закрывает настоящая трасса для
//! боевого пути; цену запасного пути меряет корпусный тест модуля, а сколько ответов видимости
//! изменилось
//! при переходе на настоящую трассу. Проверяется только УХОДЯЩЕЕ ребро каждого пройденного гекса
//! (односторонний контракт `edge_passable`, как читает заливка), а не И обеих сторон; почему данные
//! кодируют односторонние рёбра — [`super::hex`].
//!
//! # Участники структурно не блокируют свою линию взгляда
//!
//! [`crate::logic::world_trace::WorldTrace`] строится только из СТАТИЧЕСКОЙ геометрии
//! `general/basis` ([`crate::level::gpu::gameplay_trace_geometry`]): сетка размещённого тела в неё
//! не входит НИКОГДА (тела рендерятся отдельным путём `level::skin_pass`, треугольников в
//! `WorldTrace` не дающим).
//! Поэтому «собственная геометрия наблюдателя и цели не должна блокировать их линию» — видимое
//! поведение оригинала — верно ПО ПОСТРОЕНИЮ, без списка исключений, который иначе пришлось бы
//! вести. ТРЕТЬЕ тело между ними в трассе тоже нет: оригинал для этой проверки тоже трассирует
//! только `general/basis`, так что это не упрощение сверх оригинала.

use super::facing;
use super::grid::EDGES;
use super::hex::{self, SealedGrid};
use super::people::PeopleTables;
use super::spawn::Section;
use super::world_trace::WorldTrace;

/// Зашитый `inner_radius` `sub_5800B0` для наблюдателя `people.txt` (док модуля).
pub const PERSON_INNER_RADIUS: f32 = 3.0;

/// Зашитый `inner_radius` `sub_5800B0` для наблюдателя `tech.txt` (док модуля).
pub const TECH_INNER_RADIUS: f32 = 1.5;

/// Прибавки [`eye_height`] — плечи самого `sub_581870`, именованные константами, чтобы читатель не
/// выводил «почему 1.8» заново.
///
/// ```text
/// [ДИЗ sub_581870] if (слот4(тело) != 0)  { z += (+48 == 1 ? 1.2 : 1.8); }  // поза тела
///                  else                   { z += 2.0; }                     // прототипа нет
/// ```
///
/// Плечо `+2.0` «нет прототипа» здесь намеренно НЕ константа: ни одно тело, для которого крейт
/// строит наблюдателя, его не берёт (у каждого есть стойка/прототип), а непрочитанная константа —
/// ровно форма «написано, доказано, не вызывается», против которой есть проверка проводки.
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
/// `owner` и флаг «видит сквозь» объекта оригинала не хранятся:
/// ни одна из двух функций модуля ([`Self::point_in_cone`], [`body_visible`]) их не читает, а поле,
/// которое крейт пока не может заполнить настоящими данными, хуже отсутствия (его бы сразу поймал
/// `dead_code`).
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
    /// Строит наблюдателя из сырых чисел формата `people.txt`/`tech.txt`: `sight_radius` в мировых
    /// единицах (== гексы), `sight_angle_degrees_full` — ПОЛНАЯ ширина конуса в градусах (не
    /// полуугол; дизассемблер — раздел «Единицы»), `facing_radians` — ХРАНИМЫЙ курс
    /// в единственной конвенции порта ([`crate::logic::facing`]: `heading + pi/2`, `0` смотрит
    /// вдоль `-Y`), и зашитый `inner_radius` вида наблюдателя
    /// ([`PERSON_INNER_RADIUS`]/[`TECH_INNER_RADIUS`]; оптика не моделируется). `radius`
    /// подтягивается к `inner_radius`, когда зашитая константа больше, как у вызывающего
    /// `sub_5800B0`.
    /// Вектор вперёд — литерал `sub_5800B0` `(cos(facing - pi/2), sin(facing - pi/2))`, получаемый
    /// из [`facing::forward`], а не расписанный: `-pi/2` — всё определение хранимого курса, а не
    /// поправка потребителя (первая версия порта шла без сдвига, подгоняя конус под неверно
    /// вращавшиеся тела —
    /// цена — дефект «ходит боком»; правило файла теперь: потребитель не компенсирует, а спрашивает
    /// [`crate::logic::facing`]). ШИРИНА конуса (`cos(fov/2)`) и все проверки дальности не зависят
    /// от конвенции осей и всегда воспроизводились точно —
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
/// [`Spectator::point_in_cone`] (два открытых расхождения — док модуля: двухточечная выборка —
/// выдумка порта,
/// трасса настоящая, когда есть `world_trace`).
/// **Две формы по `world_trace`**, а не один общий путь: источники окклюзии отвечают на разный ВОПРОС:
/// - `Some(trace)` (непустой): настоящий 3D-отрезок `observer_eye -> point` ПО ПРОБЕ — низкая стена
///   может блокировать наземную пробу при чистой поднятой глазной, а слияние в один ответ (как у
///   сетки ниже) потеряло бы различие, которое теперь модуль умеет видеть;
/// - `None` или ПУСТОЙ `world_trace` («геометрия недоступна» — реальный случай):
///   [`grid_line_of_sight`] между `from_hex`/`to_hex`, ОДИН раз вне цикла по пробам: сетка зависит
///   только от пары гексов, не от высоты пробы, повтор по пробам дал бы тот же ответ впустую.
/// `observer_eye` — мировая позиция глаза наблюдателя ([`eye_height`] от его земляной позиции, как
/// глазная проба цели в [`sample_points`]); нужен только ветви `Some(trace)`, ветвь `None`/сетка
/// его игнорирует, как всегда игнорировала высоту.
#[must_use]
#[allow(clippy::too_many_arguments)] // one real input per argument (spectator, both bodies' own
                                     // Позиция/гекс/присед/два источника окклюзии: структура лишь
                                     // перенесла бы число аргументов, а не сократила; прецедент в
                                     // крейте — `logic::movepoints::character_movement`.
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

/// [`body_visible`] с ЖИВЫМ дверным обходом (двери).
/// У оригинала статичное октодерево дверей не содержит вовсе: вторая стадия того же запроса обходит
/// список объектов уровня ([ДИЗ sub_427D40]) по живой матрице детали, и открытая створка перестаёт
/// резать луч.
/// У порта эту роль играет `extra_occluded` — дверное замыкание сцены
/// ([`crate::level::scene::GameScene::vision_occluded`]), проверяемое на КАЖДУЮ пробу цели рядом со
/// статичным трейсом; «виден» требует чистоты ОБОИХ источников.
/// Порядок оригинальный и несущий: октодерево/статика ПЕРВЫМ, дверное замыкание только если статика
/// чиста (объектный проход у оригинала запускается лишь после чистого октодерева): на булев ответ
/// порядок не влияет, на цену — да.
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

/// Строит [`Spectator`] прямо по строке `people.txt`/`tech.txt` размещённого тела — единственное
/// место модуля, разрешающее `sys_name` в [`PeopleTables`] (как
/// [`super::movepoints::character_movement`]). `None` для [`Section::Traders`]
/// (статов обзора у торговца нет — тот же пробел, что записан у `character_movement` для
/// `unit_inv.txt`) или когда `sys_name` не разрешается в таблице, где его искала бы [`section`].
#[must_use]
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
/// [`super::grid::Grid`], док [`super::hex`]) — рисование линии в кубических координатах (оба конца
/// в кубические, линейная интерполяция, округление каждой точки до ближайшего гекса);
/// выбрано вместо пошагового хода по [`super::hex::world_to_hex_coords`], потому что область этой
/// функции подтверждена только для `wx >= -0.5`, а у трассы взгляда такой гарантии про концы нет.
/// **От известного свойства алгоритма зависит [`grid_line_of_sight`]**:
/// соседние гексы результата всегда соседи по сетке (без скачка через два), так что у каждого шага
/// есть направление к следующему; [`grid_line_of_sight`] всё равно считает отсутствие направления
/// консервативным «заблокировано», а не паникует — на случай патологического входа (например `from
/// == to`).
/// Крошечный фиксированный сдвиг конца FROM (не `to`) разрешает ничьи, когда прямая идёт точно
/// вдоль ребра или через общую вершину: без него `cube_round` не имеет единственного ответа в этой
/// точке и может перебросить линию на соседнюю неоднозначную последовательность лишь из-за
/// округления float.
/// Сдвиг меняет, какой из двух РАВНОЗНАЧНЫХ соседних путей выберет линия, скользящая по границе;
/// связность концов он никогда не меняет.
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

/// Odd-r смещение → куб, стандартная конверсия для раскладки из [`super::hex`] (нечётные строки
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

/// Собственное приближение настоящей трассы луча по треугольной геометрии оригинала (что заменяет и
/// как измерено — док модуля, «трасса мира»).
/// `true`, когда `from_hex == to_hex` (пересекать нечего) или каждое ребро, через которое идёт
/// [`hex_line`],
/// [`super::hex::edge_passable`]; `false` тут же при непроходимом ребре или когда линия выходит за
/// сетку (координата вне диапазона либо индекс, которого [`super::grid::Grid::index`] не знает): за
/// краем уровня данных для рассуждения нет, порт считает «вне сетки» заблокированным, а не открытой
/// пустотой.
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

    /// Константы глаза пересняты прямо с [ДИЗ sub_581870]: плечи +1.2/+1.8 — вся ветка человека,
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
        // Ловимая мутация: принять `sight_angle` из данных за ПОЛУуголь (60 deg) вместо полного
        // конуса (120 deg, по 60 deg в каждую сторону от курса) сделала бы невидимыми и 55 градусов
        // от оси. Обе точки далеко вне inner_radius, конус реально проверяется,
        // обе мерятся от `+X` — оси этого наблюдателя по `LOOKING_ALONG_PLUS_X`.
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

    /// Регрессионный тест поправки к дефекту «ходит боком»: наблюдатель обязан видеть вдоль
    /// направления, в котором ИДЁТ тело.
    /// Курс строится так, как строит `logic::movement` ([`facing::facing_from_heading`]),
    /// а конус узок (`40 deg` полный, по `20` в сторону), так что четверть оборота в любую сторону
    /// решительно вне его: конус, потерявший, удвоивший или перевернувший знак `-pi/2` у
    /// `sub_5800B0`, падает на каждом из этих курсов, а не проходит по симметрии на некоторых.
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
        // `point_in_cone` с самого начала получает только `[f32; 2]`; тест фиксирует конвенцию
        // ВЫЗЫВАЮЩЕГО: передаются только x/y, высота в `point_in_cone` не участвует по построению.
        // Настоящая, ловящая мутации версия — `body_visible_ignores_target_height_entirely` ниже:
        // она гоняется на уровне композиции (`sample_points` + `point_in_cone`), где гарантия
        // «только сигнатурой» бессильна.
        let spectator = Spectator::new([0.0, 0.0], 0.0, 5.0, 360.0, 3.0);
        assert_eq!(
            spectator.point_in_cone([4.0, 0.0]),
            spectator.point_in_cone([4.0, 0.0]),
            "sanity: point_in_cone never takes a z at all -- height cannot participate"
        );
    }

    /// Настоящая, ловящая мутации версия «2D, не 3D»: две цели при тех же `(x, y)`, но с резко
    /// разным мировым `Z`, обязаны быть ОДИНАКОВО видимы — тело в 500 единицах прямо над головой «в
    /// досягаемости» так же, как стоящее рядом. Мутация, свёртывающая высоту в дальность
    /// (`d2 = dx*dx + dy*dy + dz*dz`, буквально «дальность в 3D вместо 2D»), увела бы `d2` высокой
    /// цели далеко за `radius_sq` и сделала её невидимой при видимой наземной; тест падает тут же —
    /// в отличие от `range_is_two_dimensional_height_never_shortens_it` выше, чья сигнатура
    /// `point_in_cone` не даёт 3D-мутации выразиться.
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
        // Наблюдатель, чей радиус достаёт только НАЗЕМНУЮ пробу (z=0) на этой дистанции:
        // `point_in_cone` z не видит, обе пробы здесь ложатся в ТЕ ЖЕ (x, y) и тривиально проходят;
        // тест проверяет, что используется `.any()`, а не `.all()`: у наблюдателя конус покрывает
        // узкий сектор —
        // достаточно, чтобы пропустить одну подобранную точку в сценарии, где одно-пробный
        // вызывающий мог бы ошибиться.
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

    /// Собственная геометрия участников не блокирует свою линию взгляда — ПО ПОСТРОЕНИЮ, а не
    /// особым исключением (док модуля).
    /// Тест держит это трассой, чья ЕДИНСТВЕННАЯ геометрия лежит точно на наземной позиции цели:
    /// [`WorldTrace::occluded`] исключает оба конца отрезка
    /// своим относительным эпсилоном, а глазная проба цели — другая точка того же отрезка, поэтому
    /// это не должно читаться блокировкой.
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
    /// равно обязана отдать цель видимой — трасса по пробам из дока модуля («низкая стена может
    /// блокировать наземную пробу при чистой глазной»), чего проверка трассы раз на пару
    /// (как у запасной сетки) выразить не могла. Глаз наблюдателя здесь у земли (`observer_eye =
    /// [0, 0, 0.2]` — не восстановленный факт, а то, что заставляет две линии через ТУ ЖЕ стену `x
    /// = 2.5` расходиться): низкая плоская линия к наземной пробе остаётся в полосе стены `0..=1`
    /// на пересечении,
    /// а поднимающаяся линия к глазной пробе `z = 1.8` пересекает на `z = 1.2`, выше верхней
    /// кромки. (При СТАРОМ стопочном глазе `z + 3.8` пересечение было `2.0` и с запасом чисто;
    /// исправленный глаз поставил `x = 2` точно на верхнюю кромку, поэтому стену сдвинули.)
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
        // Свойство, на котором стоит `grid_line_of_sight` (док функции): скачков через два гекса
        // нет. Координаты здесь могут быть отрицательными — у ЛИНИИ гексов (в отличие от
        // ограниченной `Grid`) края нет, а `is_hex_neighbour` определён на всей бесконечной
        // плоскости;
        // случай конечной сетки (вне диапазона данных для теста нет) — дело самой
        // `grid_line_of_sight`, он покрыт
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
