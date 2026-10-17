//! Физическая ходьба тела по готовому пути по гексам (`PassField::path_to`): ходока настраивает
//! конструктор `sub_44E1C0`, тикает `sub_4501A0`, сплайн строит `sub_4504F0`. Чистая логика без
//! GPU; вызывает её `crate::level::scene::GameScene`, передавая разрешённый
//! [`crate::model::pose::Clip`].
//!
//! # Скорость по корневому движению (`sub_44E1C0`)
//!
//! **Констант скорости ходьбы в данных нет.** Оригинал берёт её из самого клипа: смещение КОРНЕВОЙ
//! кости (`Clip::root_offset`, только позиция) между первым и последним сэмплом, делённое на
//! длительность в РЕАЛЬНЫХ секундах:
//!
//! ```text
//! speed = |root(clip.endTime) - root(clip.startTime)| / (endTime - startTime)
//! endTime = startTime + clipLength / anispeed
//! ```
//!
//! [`walking_speed`] считает так же: `root_offset(0.0)` и `root_offset(duration())` — позиции
//! начала и конца без доп. масштаба, `anispeed` нужен только знаменателю. Корень клипа идёт по
//! прямой (измерено по `*_walk_*`/`*_wk_*`), поэтому одного клипа хватает; усреднения по пулу нет.
//!
//! **Мерится по ПОХОДКЕ, а не раз на тело.** Константы бега тоже нет: клип `Run` просто уносит
//! корень дальше за секунду (`human.txt`/`Pistol`: `p_st_walk` `2.70 u/s`, `p_st_run` `5.14 u/s`,
//! `anispeed = 1.5`). `crate::level::scene` мерит обе строки при загрузке и отдаёт
//! [`MovingBody::start`] скорость клипа, который тело реально играет ([`action_for`]). Одна `Walk`
//! с множителем дала бы число, которого в данных нет.
//!
//! # Сплайн (`sub_4504F0`) — срезание углов
//!
//! **Только псевдокод Hex-Rays, не дизассемблирована** (в отличие от `sub_55A720` в
//! [`crate::logic::path`]). Контрольные точки из рекона:
//! 1. текущая позиция тела;
//! 2. для гекса `i` пути — СЕРЕДИНА между центрами гексов `i-1` и `i` (для `0` — между стартом и
//!    центром гекса `0`);
//! 3. ТОЧНЫЙ центр последнего гекса.
//!
//! Путь срезает угол на каждом гексе, кроме последнего ([`Spline::build`]). **Базис кривой между
//! точками рекон не устанавливает** (Catmull-Rom, кардинальный или иной), и порт его не выдумывает:
//! [`Spline`] соединяет точки отрезками, репараметризованными по длине дуги. Это держит все
//! наблюдаемые свойства: точно через каждую контрольную точку, мимо центров внутренних гексов,
//! длина дуги монотонна.
//!
//! # Тик (`sub_4501A0`) — собственная схема пересечения узлов порта
//!
//! Оригинал двигает параметр сплайна `s` (длину дуги) на `speed * dt` шагами по `0.1` и каждый
//! сэмпл отображает обратно в гекс через `world_to_hex_coords`. Порт гекс по координатам не
//! восстанавливает: сплайн построен из того же пути, поэтому момент «гекс достигнут» известен точно
//! — веха длины дуги ([`Spline::milestones`]). [`MovingBody::advance`] двигает `s` на весь `speed *
//! dt`, пересекает все покрытые вехи (не усекая до одного гекса на тик), на пересечении ставит
//! точный центр гекса, между ними отдаёт интерполированную позицию. Совпадает с шагом `0.1` для
//! любой скорости, не перепрыгивающей гекс за шаг (верно для всех данных), но точно там, где
//! пересекается узел.
//!
//! # Очки движения: живой баланс, один гейт и списание на каждом входе в гекс
//!
//! Маршрут строится ЦЕЛИКОМ: [`MovingBody::start`] не усекает путь по тому, что тело потянет. У
//! оригинала один гейт перед ПЕРВЫМ шагом и затем цепочка «списать, потом спросить» на каждый шаг.
//!
//! ## Гейт первого шага (`sub_5BB8B0` = `MoveActivity::step`, ДИЗАССЕМБЛИРОВАНО)
//!
//! Слот 1 vtable `MoveActivity` (`0x697E8C`) открывается блоком под одноразовым флагом `+0x25`:
//!
//! ```text
//! 005bb8b6  cmp byte [edi+0x25], 0    ; "first step" flag -- already stepped? skip the block
//! 005bb8c3  mov byte [edi+0x25], 0    ; so this runs EXACTLY ONCE
//! 005bb8c7  call 0x55d000             ; detach the body from the hex it stands on
//! 005bb8cc  mov ecx, [edi+0x0C]       ; head of the Drv chain
//! 005bb8db  call [eax+8]              ; head->slot2(activity, 1) -- an "am I ALLOWED to" QUERY,
//!                                     ;   slot 2, NOT slot 3: nothing is deducted here
//! 005bb8e0  jne 0x5bb90c              ; allowed -> start the mover
//! 005bb8ea  call 0x55cd10             ; REFUSED: re-attach the body to the hex it is standing on
//! ```
//!
//! `StepLimitDrv::slot2` (`sub_5C03E0`) гонит визитор `sub_5C0440` и при `[this+0x14] == 0`
//! отказывает с причиной `6`. Конструктор `sub_5C03A0` ставит поле в `1`; визитор сбрасывает его,
//! только когда слот 3 стратегии движения ([`crate::logic::movepoints::hex_budget`], `sub_581A90`)
//! вернул `0`. Тело с бюджетом `0` возвращается на свой гекс и **не двигается**: `MP = 2` при
//! `price = 4` даёт НОЛЬ гексов, а не один «бесплатный». [`MovingBody::start`] == `None` — ровно
//! этот гейт. Он НЕ зависит от боевого режима (ни `sub_581A90`, ни `sub_5C03E0` не смотрят
//! `sub_5C3800`; только СПИСАНИЕ `sub_518DF0`), так что вне боя отказ тот же — просто потом ничего
//! не списывается.
//!
//! ## Цепочка на каждый шаг (`sub_5BBA40`, только псевдокод Hex-Rays)
//!
//! ```text
//! v3 = head->slot3(activity, mode);   // the step happened: UpdateMPDrv DEDUCTS the price
//! if (v3 == 0) return false;          // the mover stops ON THE HEX IT IS STANDING ON
//! v6 = head->slot2(activity, v3);     // StepLimitDrv: sub_581A90 == 0 (MP / price) -> refuse
//! return v6 != 0;
//! ```
//!
//! [`MovingBody::advance`] на каждой вехе списывает ([`crate::logic::movepoints::spend_mp`]), затем
//! спрашивает `hex_budget`, и если следующий гекс не по карману — останавливается на только что
//! вошедшем. Следствия:
//! * **Остаток `MP mod price` не сгорает**: `14` MP при `4` MP/гекс — 3 гекса и `2` MP, хватит на
//!   поворот ([`movepoints::turn_cost`]) или `use`.
//! * **Вне боя не списывается ничего** (`sub_518DF0`), идёт ЦЕЛЫЙ маршрут (`mp_accounting_enabled
//!   == false`). Это гейт только списания; гейт первого шага действует и вне боя.
//!
//! Пройдено `min(floor(MP / price), длина маршрута)` в бою и весь маршрут вне его. Цена — СНИМОК:
//! `sub_5AD870` пишет `mp_per_hex` в `UpdateMPDrv+12` один раз при сборке цепочки, смена
//! позы/походки её не переоценит. Будущий источник MP (поворот, `use`) — один вызов `spend_mp`.
//!
//! # Поворот перед первым шагом (`sub_443A50`/`sub_4492B0`, дизассемблировано)
//!
//! Если курс первого сегмента сплайна отличается от `facing` больше [`TURN_SNAP_RADIANS`] (`5
//! deg`), [`MovingBody::start`] начинает в [`Progress::Turning`]: поворот на месте со скоростью
//! [`TURN_RATE_RADIANS_PER_SEC`] (`240 deg/s`, по образу PE, не по Hex-Rays), затем шаг
//! ([`step_turn`] — тот же примитив отдельно). Курс ВО ВРЕМЯ ходьбы не ограничен: берётся с
//! локальной касательной сплайна (`sub_44F260`: `atan2` между сэмплом на полединицы дуги назад и
//! текущим; при `s == 0` остаётся уже доведённый курс) — [`MovingBody::facing`].
//!
//! # Конвенция `facing`
//!
//! Все углы модуля — в единственной хранимой конвенции [`crate::logic::facing`]: `heading + pi/2`,
//! `0` смотрит вдоль `-Y`, `pi/2` вдоль `+X` (то, что `sub_449660` держит в `Person+0x170` и ждёт
//! как `RotZ(facing)`). Конвертировать только через [`facing::facing_from_heading`]; направление
//! даёт [`facing::forward`]. Боевой режим `sub_5C3800` инвертирован: `true` = учёт выключен.

use crate::logic::facing;
use crate::logic::movepoints::{self, Gait};
use crate::model::pose::Clip;
use crate::model::species::{Action, Species, Stance, WeaponClass};
use glam::Vec3;

#[cfg(test)]
mod tests;

/// Скорость поворота на месте `sub_443A50`, `240 deg/s` в радианах — прямо из образа PE (док
/// модуля), не из Hex-Rays.
pub const TURN_RATE_RADIANS_PER_SEC: f32 = 4.188_79;

/// Порог мгновенного доворота `sub_443A50`, `5 deg` в радианах: ниже него поворот завершается
/// сразу, а не ещё одним исчезающе малым шагом.
pub const TURN_SNAP_RADIANS: f32 = 0.087_266_5;

/// Гранулярность тика `sub_4501A0` — только документированный факт оригинала;
/// [`MovingBody::advance`] фиксированными шагами такого размера не ходит (точное пересечение вех
/// длины дуги — см. док модуля).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const ORIGINAL_TICK_STEP: f32 = 0.1;

/// Скорость по корневому движению `sub_44E1C0`: мировых единиц за РЕАЛЬНУЮ секунду при игре `clip`
/// с множителем `anispeed` ([`crate::model::pose::DEFAULT_ANISPEED`] = `1.5`).
///
/// `anispeed` входит один раз — в знаменатель, числитель его сокращает: `sub_455920` сэмплирует
/// корень в `(t - startTime) * anispeed` (`0x455933 mulss [0x6f1eac]`), а `endTime` уже записан
/// `sub_4566E0` как `startTime + clipLength / anispeed` (`0x456734 divss`), так что сэмпл ложится
/// ровно на `clipLength`. Знаменатель `endTime - startTime` — реальные секунды (`0x44e3c3 subss`,
/// `0x44e3ca divss`). «Числитель не зависит от `anispeed`» — вывод, не механизм: принятие его за
/// механизм ведёт к «починке» сэмплера. Тик ходока (`sub_4501A0`) `anispeed` не трогает. Замер:
/// `p_st_walk` (human/Pistol) — `2.46045` за клип `1.366667`, `2.70 u/s` при `1.5`
/// (`tests/logic_movement.rs`). `0.0`, если `anispeed` или [`Clip::duration`] неположительны
/// (защита от модовых клипов).
#[must_use]
pub fn walking_speed(clip: &Clip, anispeed: f32) -> f32 {
    if anispeed <= 0.0 || clip.duration() <= 0.0 {
        return 0.0;
    }
    let start = clip.root_offset(0.0);
    let end = clip.root_offset(clip.duration());
    let real_seconds = clip.duration() / anispeed;
    (end - start).length() / real_seconds
}

/// Кривая срезания углов — парная половина [`walking_speed`]: кусочно-линейная через
/// документированные контрольные точки с репараметризацией по длине дуги (но НЕ конкретный гладкий
/// сплайн, которого порт проверить не может) — док модуля, «сплайн».
#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    /// Контрольные точки по порядку пути: `[start, середина hex[0], середина hex[1], …, середина
    /// hex[N-1], ТОЧНЫЙ центр hex[N-1]]` — `N + 2` записей на путь из `N` гексов.
    points: Vec<Vec3>,
    /// Накопленная длина дуги в каждой из `points`: `lengths[0] == 0.0`, строго возрастает.
    /// Контрольная точка, ровно совпавшая с предыдущей (на данных не встречается, но невозможной не
    /// считается), даёт отрезок нулевой длины, а не строгий рост — это ловит защита нулевого
    /// пролёта [`Self::sample`].
    lengths: Vec<f32>,
    /// По записи на гекс пути: длина дуги, на которой гекс считается «достигнутым» — `lengths[i +
    /// 1]` для всех, кроме последнего, и `*lengths.last()` для последнего (то же, что [`Self::length`]: последняя контрольная точка и есть точный центр этого гекса).
    milestones: Vec<f32>,
}

impl Spline {
    /// Строит сплайн для тела в `start`, идущего по пути `hex_centers` (построение точек — док модуля).
    ///
    /// # Panics
    /// Если `hex_centers` пуст: строить сплайн не из чего; [`MovingBody::start`] — единственное
    /// место, которое его строит, и до этого вызова пустой путь отсекает («нет движения вовсе»).
    #[must_use]
    pub fn build(start: Vec3, hex_centers: &[Vec3]) -> Self {
        assert!(
            !hex_centers.is_empty(),
            "Spline::build needs at least one hex to build a path from"
        );
        let mut points = Vec::with_capacity(hex_centers.len() + 2);
        points.push(start);
        let mut previous = start;
        for &center in hex_centers {
            points.push(midpoint(previous, center));
            previous = center;
        }
        points.push(*hex_centers.last().expect("checked non-empty above"));

        let mut lengths = Vec::with_capacity(points.len());
        lengths.push(0.0);
        for pair in points.windows(2) {
            let step = pair[0].distance(pair[1]);
            lengths.push(lengths.last().copied().unwrap_or(0.0) + step);
        }

        let total = *lengths
            .last()
            .expect("at least 3 points, so at least 3 lengths");
        let hex_count = hex_centers.len();
        let milestones = (0..hex_count)
            .map(|index| {
                if index + 1 == hex_count {
                    total
                } else {
                    lengths[index + 1]
                }
            })
            .collect();

        Spline {
            points,
            lengths,
            milestones,
        }
    }

    /// Контрольные точки сплайна — для тестов и будущих вызывающих, смотрящих точную геометрию, а не сэмплы.
    #[must_use]
    pub fn control_points(&self) -> &[Vec3] {
        &self.points
    }

    /// Полная длина дуги; `sample(length())` — последняя контрольная точка (точный центр последнего гекса).
    #[must_use]
    pub fn length(&self) -> f32 {
        *self.lengths.last().unwrap_or(&0.0)
    }

    /// По записи на гекс по возрастанию: `milestones()[i]` — длина дуги, на которой гекс `i`
    /// считается достигнутым.
    #[must_use]
    pub fn milestones(&self) -> &[f32] {
        &self.milestones
    }

    /// Позиция сплайна на длине дуги `s`, зажатая в `[0, length()]`: линейная интерполяция между
    /// двумя контрольными точками, охватывающими `s`.
    #[must_use]
    pub fn sample(&self, s: f32) -> Vec3 {
        let s = s.clamp(0.0, self.length());
        // `partition_point`: первый индекс с длиной `> s`; отрезок, охватывающий `s`, начинается на
        // единицу раньше (как `straddle` в `crate::model::pose`, продублирован: тот приватен в
        // другом модуле и у него семантика времён ключей, а здесь она не нужна).
        let next = self.lengths.partition_point(|&length| length <= s).max(1);
        let next = next.min(self.points.len() - 1);
        let prev = next - 1;
        let span = self.lengths[next] - self.lengths[prev];
        let t = if span > 0.0 {
            (s - self.lengths[prev]) / span
        } else {
            0.0
        };
        self.points[prev].lerp(self.points[next], t)
    }
}

fn midpoint(a: Vec3, b: Vec3) -> Vec3 {
    (a + b) * 0.5
}

fn normalize_angle(angle: f32) -> f32 {
    let two_pi = std::f32::consts::TAU;
    let mut a = angle % two_pi;
    if a < 0.0 {
        a += two_pi;
    }
    a
}

/// Знаковое кратчайшее угловое расстояние от `from` до `to` в `(-pi, pi]`: плюс — «угол растёт»
/// (против часовой вокруг `+Z`, как `atan2`). [`step_turn`] по нему выбирает короткую дугу.
fn signed_delta(from: f32, to: f32) -> f32 {
    let two_pi = std::f32::consts::TAU;
    let mut delta = (to - from) % two_pi;
    if delta > std::f32::consts::PI {
        delta -= two_pi;
    }
    if delta < -std::f32::consts::PI {
        delta += two_pi;
    }
    delta
}

/// `sub_443A50`: один тик поворота на месте от `current` к `target` (радианы) со скоростью
/// [`TURN_RATE_RADIANS_PER_SEC`], умноженной на `anispeed`.
/// Возвращает `(новый_курс, дошёл)`; `дошёл` истинно ровно когда короткая дуга уже в пределах
/// [`TURN_SNAP_RADIANS`]
/// и `новый_курс` — сам `target` (мгновенный доворот), а не очередной малый шаг.
#[must_use]
pub fn step_turn(current: f32, target: f32, dt: f32, anispeed: f32) -> (f32, bool) {
    let delta = signed_delta(current, target);
    if delta.abs() <= TURN_SNAP_RADIANS {
        return (normalize_angle(target), true);
    }
    let max_step = TURN_RATE_RADIANS_PER_SEC * dt.max(0.0) * anispeed.max(0.0);
    let step = delta.clamp(-max_step, max_step);
    (normalize_angle(current + step), false)
}

/// Хранимый курс ([`crate::logic::facing`]) тела, идущего по `delta`, или `fallback`, когда у
/// `delta` нет XY-направления (чисто вертикальный или нулевой шаг): `atan2` дал бы произвольный
/// угол оси вместо «без изменений», а тело, не сдвинувшееся по горизонтали, обязано курс сохранить.
/// Конвертация не расписана тут: это `facing::facing_from_heading`, единственное место,
/// определяющее смысл скаляра курса (`atan2(dx, -dy)` `sub_44F260`).
fn heading_towards(delta: Vec3, fallback: f32) -> f32 {
    if delta.x.abs() < 1.0e-6 && delta.y.abs() < 1.0e-6 {
        fallback
    } else {
        facing::facing_from_heading(delta.truncate())
    }
}

/// Что делает [`MovingBody::advance`] сейчас; он же ключ выбора `species::Action`, который должно
/// играть тело, через [`action_for`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Поворот на месте перед первым шагом (док модуля).
    Turning,
    /// Ходьба (или бег — деление по `Gait` в [`action_for`]) по сплайну.
    Walking,
    /// Движение закончено: цель достигнута или кончился доступный бюджет.
    Arrived,
}

/// Живая ходьба одного тела по уже заданному и посплайненному пути — ходок `sub_44E1C0`, тик
/// `sub_4501A0` воспроизведён [`Self::advance`].
/// Что реализует и что упрощает относительно (частично Hex-Rays-only) оригинала — док модуля.
#[derive(Debug, Clone, PartialEq)]
pub struct MovingBody {
    spline: Spline,
    /// ЦЕЛЫЙ маршрут тела по порядку движения, по записи на каждую [`Spline::milestones`] — никогда
    /// не усекается по тому, что тело потянет (оригинал тоже не усекает). Тело, у которого
    /// кончились MP, останавливается на полпути, и [`Self::hexes_traveled`] меньше `path.len()`.
    path: Vec<usize>,
    /// Точный мировой центр каждого гекса `path`, параллельно ему — на него «приземляется» пересечённый узел.
    hex_centers: Vec<Vec3>,
    /// Индекс в `path`/`hex_centers`/[`Spline::milestones`] СЛЕДУЮЩЕГО ещё не пересечённого узла.
    cursor: usize,
    /// Текущая длина дуги вдоль `spline`.
    s: f32,
    /// Текущая мировая позиция тела — НЕ всегда `spline.sample(s)`: позиция только что
    /// пересечённого узла на миг — точный центр гекса, обычно отличный от внутренней контрольной
    /// точки сплайна.
    position: Vec3,
    /// Текущий курс, радианы, в ЕДИНСТВЕННОЙ конвенции порта ([`crate::logic::facing`],
    /// `Person+0x170` `sub_449660`): курс, повёрнутый на `+pi/2`, `0` смотрит вдоль `-Y`, `pi/2`
    /// вдоль `+X`. Направление — [`facing::forward`], а не `cos`/`sin` напрямую.
    facing: f32,
    /// Курс, к которому идёт фаза [`Progress::Turning`] [`Self::advance`] — направление первого
    /// сегмента сплайна.
    turn_target: f32,
    /// Мировые единицы за реальную секунду — выход [`walking_speed`], уже масштабированный
    /// `anispeed` по построению (делит на реальные секунды).
    speed: f32,
    anispeed: f32,
    turning: bool,
    arrived: bool,
    /// Цена гекса маршрута — СНИМОК (`sub_5AD870` пишет её в `UpdateMPDrv+12` один раз при сборке
    /// цепочки), посреди ходьбы не перечитывается.
    mp_per_hex: i32,
    /// ЖИВОЙ баланс MP тела, убывающий на каждом входе в гекс
    /// ([`crate::logic::movepoints::spend_mp`]) — рабочая копия того, что вызывающий держит на тело
    /// (`crate::level::scene::PopulationPlacement::current_mp`), читается через
    /// [`Self::mp_remaining`], чтобы вызывающий записывал его домой по ходу.
    mp: i32,
    /// Боевой режим `sub_5C3800` (наоборот, см. [`crate::logic::movepoints::spend_mp`]): `false` —
    /// списания нет вовсе и [`Self::advance`] не отказывает следующему гексу.
    mp_accounting_enabled: bool,
    /// Несёт ли тело больше [`crate::logic::movepoints::max_weight`] — первый тест `sub_581A90`,
    /// обнуляющий весь бюджет при любых MP ([`crate::logic::movepoints::hex_budget`]). Хранится
    /// здесь, а не свёрнут в `mp` на месте вызова, чтобы и гейт первого шага,
    /// и перепрос на каждый шаг его видели — оригинал перезапускает один и тот же метод стратегии для обоих.
    overloaded: bool,
    /// Несёт ли приказ ОГРАНИЧИТЕЛЬ очков движения
    /// ([`crate::logic::activity::DRV_MOVE_POINT_LIMITERS`]): `false` выключает и гейт первого шага
    /// в [`Self::start`], и перепрос на шаг в [`Self::advance`]. `false` только для СКРИПТОВОЙ
    /// ходьбы (`0x80020`): она не несёт ни `StepLimitDrv`, ни `MPLimitDrv` (у игрока `0x8FBB` —
    /// `StepLimitDrv`, у ИИ — `MPLimitDrv`). Бит прочитан с `sub_5AD870` дизассемблером.
    mp_limited: bool,
    hexes_traveled: u32,
}

impl MovingBody {
    /// Начинает ходьбу из `position`/`facing` по ЦЕЛОМУ `path` (гексы в порядке движения, без
    /// стартового гекса тела). Маршрут не усекается по `mp`: [`Self::advance`] списывает
    /// `mp_per_hex` на входе в каждый гекс, как `sub_5BBA40`. `hex_center(hex)` даёт мировой центр
    /// записи пути. `mp` — ЖИВОЙ баланс в момент приказа, `mp_per_hex` — снимок цены, `overloaded`
    /// — [`crate::logic::movepoints::is_overloaded`], `mp_accounting_enabled` — боевой режим
    /// `sub_5C3800`.
    ///
    /// `None` — при пустом `path`, неположительных `speed`/`anispeed` (защита) или когда
    /// `hex_budget(mp, mp_per_hex, overloaded) == 0`. **Последнее — ГЕЙТ ПЕРВОГО ШАГА оригинала**
    /// (`sub_5BB8B0` спрашивает `head->slot2` до списания; при `0` зовёт `sub_55CD10`): тело, не
    /// потянувшее гекс, проходит НОЛЬ гексов. Он намеренно не зависит от `mp_accounting_enabled`:
    /// боевого гейта нет у `sub_581A90` и `sub_5C03E0`, только у списания.
    ///
    /// Наблюдается на ЧЕТЫРЁХ телах данных (735 тел `Section::People` 31 карты, оба прохода спавна;
    /// `the_bodies_the_first_step_gate_refuses_in_both_modes` в `tests/logic_movepoints.rs`):
    ///
    /// ```text
    /// cybercenter/mortimer    turn_start_mp=0   mp_per_hex=12  overloaded=false
    /// police_dept/bik14       turn_start_mp=34  mp_per_hex=7   overloaded=TRUE
    /// prison/speaker          turn_start_mp=0   mp_per_hex=12  overloaded=false
    /// reactor/roby_soul       turn_start_mp=0   mp_per_hex=12  overloaded=false
    /// ```
    ///
    /// Полный ход сам может быть `0` (`max(0, strength * 1.5 - weight * 1.1)`, `sub_5165F0`, у трёх
    /// сюжетных тел), а `0` MP не покупает гекс ни по какой цене; перегруз — лишь вторая дорога в
    /// список. **`mp_limited` выключает гейт и перепрос на шаг целиком**: оба — декораторы, их
    /// решает слово флагов приказа (`DRV_MOVE_POINT_LIMITERS`). Скриптовая ходьба (`0x80020`) их не
    /// несёт и, раз нет и [`crate::logic::activity::DRV_UPDATE_MP`], не платит: ролик идёт
    /// одинаково при любых очках.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        position: Vec3,
        facing: f32,
        path: &[usize],
        hex_center: impl Fn(usize) -> [f32; 3],
        mp: i32,
        mp_per_hex: i32,
        overloaded: bool,
        mp_accounting_enabled: bool,
        mp_limited: bool,
        speed: f32,
        anispeed: f32,
    ) -> Option<Self> {
        if path.is_empty() || speed <= 0.0 || anispeed <= 0.0 {
            return None;
        }
        if mp_limited && movepoints::hex_budget(mp, mp_per_hex, overloaded) == 0 {
            return None;
        }
        let hex_centers: Vec<Vec3> = path
            .iter()
            .map(|&hex| Vec3::from_array(hex_center(hex)))
            .collect();
        let spline = Spline::build(position, &hex_centers);
        let turn_target = heading_towards(spline.control_points()[1] - position, facing);
        let already_facing = signed_delta(facing, turn_target).abs() <= TURN_SNAP_RADIANS;

        Some(MovingBody {
            spline,
            path: path.to_vec(),
            hex_centers,
            cursor: 0,
            s: 0.0,
            position,
            facing: if already_facing { turn_target } else { facing },
            turn_target,
            speed,
            anispeed,
            turning: !already_facing,
            arrived: false,
            mp_per_hex,
            mp,
            mp_accounting_enabled,
            overloaded,
            mp_limited,
            hexes_traveled: 0,
        })
    }

    /// Двигает ходьбу на `dt` реальных секунд — вызов на тик игры.
    /// No-op с возвратом текущего [`Self::progress`] при неположительном `dt` или уже
    /// [`Progress::Arrived`].
    pub fn advance(&mut self, dt: f32) -> Progress {
        if dt <= 0.0 || self.arrived {
            return self.progress();
        }
        if self.turning {
            let (heading, reached) = step_turn(self.facing, self.turn_target, dt, self.anispeed);
            self.facing = heading;
            if reached {
                self.turning = false;
            }
            return self.progress();
        }

        self.advance_arc(self.speed * dt)
    }

    /// Мгновенный режим мувера ({ДИЗ sub_450130}): доходит до СЛЕДУЮЩЕГО гекса пути, не играя ни доворот, ни путь между гексами. Один гекс за вызов — вызывающий между гексами задаёт те же вопросы цепочки, что и при обычной ходьбе.
    pub fn finish_next_hex(&mut self) -> Progress {
        if self.arrived {
            return self.progress();
        }
        if self.turning {
            self.facing = self.turn_target;
            self.turning = false;
        }
        let Some(&milestone) = self.spline.milestones().get(self.cursor) else {
            self.arrived = true;
            return self.progress();
        };
        // Нулевая длина оставила бы `while remaining > 0.0` без оборота: гекс не засчитался бы.
        self.advance_arc((milestone - self.s).max(1e-3))
    }

    /// [`Self::advance`], но не дальше центра гекса, к которому тело идёт ([`Self::heading_hex`]): тело входит в него (списание, счётчик — как обычно) и встаёт ровно в центре, даже если `dt` хватило бы на большее. {ВЫВ решение порта} YOLO «группа отряда»: ходок, у которого следующий гекс держит товарищ, ждёт в центре своего гекса, а не между гексами.
    pub fn advance_to_heading_centre(&mut self, dt: f32) -> Progress {
        if dt <= 0.0 || self.arrived {
            return self.progress();
        }
        if self.turning {
            return self.advance(dt);
        }
        let Some(&milestone) = self.spline.milestones().get(self.cursor) else {
            return self.advance(dt);
        };
        // Нулевой остаток не засчитал бы гекс (как в `finish_next_hex`).
        let to_centre = (milestone - self.s).max(1e-3);
        self.advance_arc((self.speed * dt).min(to_centre))
    }

    /// Гекс пути, к центру которого тело сейчас идёт (следующий ещё не пересечённый); `None` — пришло.
    #[must_use]
    pub fn heading_hex(&self) -> Option<usize> {
        if self.arrived {
            return None;
        }
        self.path.get(self.cursor).copied()
    }

    /// Гекс пути после [`Self::heading_hex`]; `None` — его нет (идёт к последнему) или тело пришло.
    #[must_use]
    pub fn hex_after_heading(&self) -> Option<usize> {
        if self.arrived {
            return None;
        }
        self.path.get(self.cursor + 1).copied()
    }

    /// Общая часть шагов: проехать `remaining` длины дуги вдоль сплайна (гексы, оплата, финиш).
    fn advance_arc(&mut self, mut remaining: f32) -> Progress {
        let mut snapped_center: Option<Vec3> = None;
        while remaining > 0.0 {
            let Some(&milestone) = self.spline.milestones().get(self.cursor) else {
                break;
            };
            let to_milestone = (milestone - self.s).max(0.0);
            if to_milestone <= remaining {
                self.s = milestone;
                remaining -= to_milestone;
                snapped_center = Some(self.hex_centers[self.cursor]);
                self.hexes_traveled += 1;
                self.cursor += 1;
                // Порядок `sub_5BBA40` (док модуля): гекс вошли, поэтому UpdateMPDrv выставляет
                // счёт ПЕРВЫМ...
                self.mp =
                    movepoints::spend_mp(self.mp, self.mp_per_hex, self.mp_accounting_enabled);
                if self.cursor == self.path.len() {
                    self.arrived = true;
                    break;
                }
                // ...и только затем StepLimitDrv спрашивают, потянет ли ещё гекс — в КАЖДОМ режиме,
                // как `sub_5C03E0`/`sub_581A90` (ни одна не смотрит `sub_5C3800`); вне боя ответ
                // тот же, раз `spend_mp` ничего не списал. Приказ без ограничителя не спрашивают
                // (`Self::mp_limited`).
                if self.mp_limited
                    && movepoints::hex_budget(self.mp, self.mp_per_hex, self.overloaded) == 0
                {
                    self.arrived = true;
                    break;
                }
            } else {
                self.s += remaining;
                remaining = 0.0;
                snapped_center = None;
            }
        }
        self.position = snapped_center.unwrap_or_else(|| self.spline.sample(self.s));
        self.facing = self.facing_from_spline();
        self.progress()
    }

    /// Курс при ходьбе: `atan2` между сэмплом сплайна на полединицы дуги назад и текущим; при `s <=
    /// 0.0` (первый тик после доворота) сохраняется уже доведённый курс — полединицы ПОЗАДИ самого
    /// начала сплайна касательной не дают.
    fn facing_from_spline(&self) -> f32 {
        if self.s <= 0.0 {
            return self.facing;
        }
        let behind = self.spline.sample((self.s - 0.5).max(0.0));
        let here = self.spline.sample(self.s);
        heading_towards(here - behind, self.facing)
    }

    #[must_use]
    pub fn progress(&self) -> Progress {
        if self.arrived {
            Progress::Arrived
        } else if self.turning {
            Progress::Turning
        } else {
            Progress::Walking
        }
    }

    #[must_use]
    pub fn position(&self) -> Vec3 {
        self.position
    }

    #[must_use]
    pub fn facing(&self) -> f32 {
        self.facing
    }

    #[must_use]
    pub fn is_arrived(&self) -> bool {
        self.arrived
    }

    /// Сколько гексов `path` реально пересечено: `0` до первой вехи, `path().len()` при [`Self::is_arrived`].
    #[must_use]
    pub fn hexes_traveled(&self) -> u32 {
        self.hexes_traveled
    }

    /// По какой цене стоят [`Self::hexes_traveled`] гексов, `hexes_traveled * mp_per_hex` — текущий
    /// счёт, пересчитываемый по живому счётчику, а не копимый отдельно. В бою — ровно на сколько
    /// упал [`Self::mp_remaining`] от баланса, данного [`Self::start`]
    /// (если на последнем гексе баланс не упёрся в зажим `sub_518DF0` на нуле — тогда счёт больше
    /// оставшегося); ВНЕ боя не списано ничего, и это лишь то, во сколько обошлась бы ходьба.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn mp_spent(&self) -> i32 {
        i32::try_from(self.hexes_traveled).unwrap_or(i32::MAX) * self.mp_per_hex
    }

    /// ЖИВОЙ баланс MP ходока — остаток после каждого вошедшего гекса, число, которое вызывающий
    /// пишет домой в своё поле на тело (`crate::level::scene::PopulationPlacement::current_mp`). Не
    /// бывает отрицательным (зажим `sub_518DF0`),
    /// и после ходьбы, упёршейся в MP, держит остаток `MP mod price`, который оригинал оставляет на
    /// поворот или `use`.
    #[must_use]
    pub fn mp_remaining(&self) -> i32 {
        self.mp
    }

    /// Снимок цены гекса маршрута (`sub_5AD870`) — фиксирован на эту ходьбу, смена позы/походки
    /// посреди пути его не переоценит.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn mp_per_hex(&self) -> i32 {
        self.mp_per_hex
    }

    /// Сколько ещё гексов [`Self::path`] ходок реально пройдёт: бюджет `StepLimitDrv`
    /// ([`crate::logic::movepoints::hex_budget`]), ограниченный остатком маршрута; вне боя — весь
    /// остаток. Вызывающий, сообщающий «N из M гексов», читает ответ у ходока, а не считает рядом.
    /// **Ветка `!mp_accounting_enabled` нужна**: `advance` спрашивает ПО-ГЕКСОВО («можно ли ещё
    /// один»), а здесь вопрос про ВЕСЬ МАРШРУТ; вне боя ответ — все гексы, иначе метод недосообщал
    /// бы на `длина - MP / price` (`agent` на `radar`: `119` MP при `2` MP/гекс, `hex_budget` `59`,
    /// а проходит все; `tests/logic_movement.rs`).
    #[must_use]
    pub fn affordable_hexes(&self) -> u32 {
        let remaining =
            u32::try_from(self.path.len().saturating_sub(self.cursor)).unwrap_or(u32::MAX);
        if !self.mp_accounting_enabled {
            return remaining;
        }
        movepoints::hex_budget(self.mp, self.mp_per_hex, self.overloaded).min(remaining)
    }

    /// ЦЕЛЫЙ маршрут тела (оригинал его не усекает): тело, у которого кончились MP, останавливается
    /// с [`Self::hexes_traveled`] меньше этой длины, поэтому ПОСЛЕДНЯЯ запись не обязательно то
    /// место, где оно закончило.
    #[must_use]
    pub fn path(&self) -> &[usize] {
        &self.path
    }

    /// Где тело ПОБЫВАЛО в конце: последний оплаченный гекс [`Self::path`] либо `None`, если ни
    /// одна веха не пересечена. Не то же, что `path().last()` (ходьба может остановиться на
    /// полпути): записывать гекс тела обратно (`GameScene::advance_active_movement`) надо отсюда.
    #[must_use]
    pub fn reached_hex(&self) -> Option<usize> {
        self.hexes_traveled
            .checked_sub(1)
            .and_then(|last| usize::try_from(last).ok())
            .and_then(|last| self.path.get(last).copied())
    }
}

/// Выбор семейства клипов `sub_443880` для движущегося тела (`species::Action`):
/// [`Progress::Turning`] — `Turn`, [`Progress::Walking`] — `Walk`/`Run` по `gait` (`Run` — флаг
/// ПОХОДКИ, не приказ), [`Progress::Arrived`] — `Stay`. Присед здесь не случай: блок `Stance`
/// выбирается ортогонально параметром `stance` в [`crate::model::species::Species::clips`].
#[must_use]
pub fn action_for(progress: Progress, gait: Gait) -> Action {
    match progress {
        Progress::Turning => Action::Turn,
        Progress::Walking => match gait {
            Gait::Walk => Action::Walk,
            Gait::Run => Action::Run,
        },
        Progress::Arrived => Action::Stay,
    }
}

/// [`action_for`], продлённый на шаг: ПУЛ ИМЁН клипов движущегося тела из его `species/*.txt`.
/// `progress`/`gait` выбирают строку действия, `stance` — один из четырёх блоков стоек для колонки
/// `class` (`Species::clips`). Оба живые на тело (`PopulationPlacement::gait`/`stance`,
/// `GraphHuman+48`), присевшее тело играет блок `Sit` своего вида.
///
/// **Клетка `Run` блока `Sit` НЕ равна `Walk`.** Замер по 34 матрицам стоек (8 колонок оружия): 166
/// из 272 клеток пусты; 100 называют клип, отличный от `Sit`/`Walk` (почти все — СТОЯЧИЙ бег
/// `f_st_run`, `p_st_run`: присевший, которому велят бежать, встанет); лишь 6 совпадают с `Walk`.
/// Поэтому в UI приседание+бег недостижимы: `Switch2Sit` форсирует ходьбу, `Switch2Run` — стойку
/// (рекон `0x527930`; `GameScene::switch_to_sit`/`switch_to_run`). Клетка `(Sit, Run)` достижима
/// лишь скриптовым `SetRun`, но функция берёт оба параметра настоящими. Возвращает ИМЕНА клипов;
/// разрешение в [`Clip`] — `crate::level::scene::resolve_clip_pool`.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn walking_clip_pool(
    species: &Species,
    stance: Stance,
    class: WeaponClass,
    progress: Progress,
    gait: Gait,
) -> &[String] {
    species.clips(stance, class, action_for(progress, gait))
}
