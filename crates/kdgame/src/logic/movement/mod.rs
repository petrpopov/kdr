//! Физическая ходьба тела по уже найденному пути по гексам (выход `PassField::path_to`) — ходок,
//! которого настраивает конструктор `sub_44E1C0`, тикает `sub_4501A0`, сплайн строит `sub_4504F0`.
//! Чистая логика: ни GPU, ни [`Assets`], ни wgpu;
//! вызывает её только `crate::level::scene::GameScene` и передаёт уже разрешённый
//! [`crate::model::pose::Clip`] и путь [`crate::logic::path::PassField::path_to`]; с диска модуль
//! ничего не грузит.
//!
//! [`Assets`]: crate::shell::Assets
//!
//! # Скорость по корневому движению (`sub_44E1C0`)
//!
//! **Константы скорости ходьбы ни в одной таблице данных нет.** Оригинал выводит её из самого клипа
//! ходьбы: как далеко КОРНЕВАЯ кость (`crate::model::pose::Clip::root_offset`, только позиция —
//! вращение корня нигде в образе не читается, док `model::pose`)
//! уходит между первым и последним сэмплом, делённое на длительность в РЕАЛЬНЫХ секундах:
//!
//! ```text
//! speed = |root(clip.endTime) - root(clip.startTime)| / (endTime - startTime)
//! endTime = startTime + clipLength / anispeed
//! ```
//!
//! [`walking_speed`] считает именно так через [`Clip::root_offset`]/[`Clip::duration`]: временная
//! область `Clip::sample` уже совпадает с `duration()` (оба «уже умножены на `anispeed`»), поэтому
//! `root_offset(0.0)` и `root_offset(duration())` — корневые позиции начала и конца без доп.
//! масштаба,
//! а `anispeed` нужен только знаменателю (реальные секунды = `duration() / anispeed`). Корневое
//! движение клипа — прямая линия на его длине (измерено по `*_walk_*`/`*_wk_*` корпуса: каждая
//! сэмплированная дорожка монотонна вдоль одной доминирующей оси, ни одна не петля),
//! так что одного клипа хватает на скорость цикла; усреднения «по всем клипам пула» в крейте нет, и
//! формула оригинала смотрит тоже на ОДИН клип (тот, против которого сконструирован ходок).
//!
//! **Мерится по ПОХОДКЕ, а не раз на тело.** Константы бега тоже нет: бег быстрее только потому,
//! что клип строки `Run` уносит корень дальше за секунду, чем `Walk` (`human.txt`/`Pistol`:
//! `p_st_walk` `2.70 u/s` против `p_st_run` `5.14 u/s` при `anispeed = 1.5`).
//! `crate::level::scene` измеряет ОБЕ строки при загрузке
//! (`PopulationPlacement::walk_speed`/`run_speed`) и отдаёт [`MovingBody::start`] скорость клипа,
//! который тело реально играет ([`action_for`] выбирает по живой походке).
//! Порт, мерящий только `Walk` и применяющий множитель, назвал бы число, которого данные не называют.
//!
//! # Сплайн (`sub_4504F0`) — срезание углов, а не ломаная через центры гексов
//!
//! **`sub_4504F0` — только псевдокод Hex-Rays, не дизассемблирована** (в отличие от `sub_55A720` в
//! [`crate::logic::path`]). Контрольные точки из рекона (здесь не перепроверялись):
//! 1. текущая мировая позиция тела;
//! 2. для гекса `i` пути (`i` с `0`) — СЕРЕДИНА между центрами гексов `i-1` и `i` (для `i == 0` —
//!    между стартовой позицией и центром гекса `0`);
//! 3. ТОЧНЫЙ центр последнего гекса.
//!
//! Поэтому ноги на прямой из гексов не проходят через центр внутреннего гекса: путь «срезает угол»
//! на каждом гексе, кроме последнего, где приземляется точно. Воспроизведено [`Spline::build`];
//! вход — [`crate::logic::hex::hex_to_world`] вместе с настоящим маршрутом
//! [`crate::logic::path::PassField::path_to`].
//! **Чего порт НЕ знает и не выдумывает**: базис кривой между контрольными точками. Рекон
//! устанавливает только точки и что результат «табулируется в сэмплы `(t, x, y, z)`», но не то,
//! Catmull-Rom это, кардинальный сплайн с натяжением или иное.
//! Не гадая базис, который нечем проверить по дизассемблеру, [`Spline`] соединяет точки прямыми
//! отрезками, репараметризованными по длине дуги. Это удовлетворяет всем НАБЛЮДАЕМЫМ свойствам из
//! рекона (точно через каждую контрольную точку, включая стартовую и точный центр последнего гекса;
//! не касается центра внутреннего гекса; длина дуги монотонна), не утверждая гладкий базис.
//!
//! # Тик (`sub_4501A0`) — собственная схема пересечения узлов порта
//!
//! По рекону тик оригинала двигает ПАРАМЕТР сплайна `s` (длину дуги, а не время) на `speed * dt`
//! шагами по `0.1`, отображая каждый сэмпл `(x, y)` обратно в гекс через
//! [`crate::logic::hex::world_to_hex_coords`], чтобы найти пересечённый узел,
//! ставит тело на точный центр гекса и платит его цену. Порт «какой гекс под этим сэмплом» по
//! мировым координатам в тике не восстанавливает: сплайн построен ИЗ того же пути, поэтому где гекс
//! «достигнут», известно ТОЧНО как веха длины дуги при построении
//! ([`Spline::milestones`]): середина-контрольная для каждого гекса, кроме последнего, и точный
//! центр для последнего. [`MovingBody::advance`] двигает `s` на весь `speed * dt` за тик, пересекая
//! столько вех, сколько покрывает дистанция
//! (не усекая до одного гекса на тик — «берётся максимум продвижения»), на миг пересечения ставит
//! позицию на точный центр гекса, а между пересечениями отдаёт интерполированную позицию
//! табулированного сплайна (в целом вне центра).
//! Поведенчески равно шагу `0.1` оригинала для любой скорости, не перепрыгивающей гекс целиком за
//! такой шаг (верно для всех измеренных скоростей и всех `mp_per_hex` данных), но ТОЧНО, а не
//! приблизительно, там, где пересекается узел.
//!
//! # Очки движения: ЖИВОЙ баланс, один гейт и затем списание на каждом входе в гекс
//!
//! Маршрут строится ЦЕЛИКОМ: [`MovingBody::start`] никогда не усекает путь вызывающего по тому, что
//! тело потянет. У оригинала есть один гейт перед ПЕРВЫМ шагом и затем цепочка
//! «списать-потом-спросить» на каждый шаг; обе воспроизведены.
//!
//! ## Гейт первого шага (`sub_5BB8B0` = `MoveActivity::step`, ДИЗАССЕМБЛИРОВАНО)
//!
//! Слот 1 vtable `MoveActivity` (`0x697E8C`) открывается блоком, ограждённым одноразовым флагом
//! `+0x25`, поэтому он выполняется ровно раз на активность до старта ходока:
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
//! `StepLimitDrv::slot2` — `sub_5C03E0`: гонит визитор (`sub_5C0440`) и проверяет `[this+0x14]`,
//! отказывая с причиной `6` при `0`. Конструктор (`sub_5C03A0`) ставит поле в `1`; визитор только
//! СБРАСЫВАЕТ его, и только когда слот 3 стратегии движения —
//! [`crate::logic::movepoints::hex_budget`] (`sub_581A90`) для человека — вернул `0`. Тело с
//! бюджетом `0` (мало MP на один гекс или перегружено) возвращается на свой гекс и **не двигается
//! вовсе**: `MP = 2` при `price = 4` проходит НОЛЬ гексов, а не один «бесплатный».
//! [`MovingBody::start`], вернувший `None`, — ровно этот гейт, и он намеренно НЕ зависит от боевого
//! режима: ни `sub_581A90`, ни `sub_5C03E0` не обращаются к `sub_5C3800` (только СПИСАНИЕ
//! `sub_518DF0`), так что вне боя оригинал отказывает неоплатному ходу так же —
//! просто потом ничего не снимает с баланса.
//!
//! ## Цепочка на каждый шаг (`sub_5BBA40`, только псевдокод Hex-Rays)
//!
//! Когда ходок идёт, цепочка `MovementController` на каждый вошедший гекс работает строго в таком порядке:
//!
//! ```text
//! v3 = head->slot3(activity, mode);   // the step happened: UpdateMPDrv DEDUCTS the price
//! if (v3 == 0) return false;          // the mover stops ON THE HEX IT IS STANDING ON
//! v6 = head->slot2(activity, v3);     // StepLimitDrv: sub_581A90 == 0 (MP / price) -> refuse
//! return v6 != 0;
//! ```
//!
//! [`MovingBody::advance`] повторяет это на каждой пересечённой вехе: списать
//! ([`crate::logic::movepoints::spend_mp`]: зажим на нуле и боевой гейт `sub_518DF0`), ЗАТЕМ
//! спросить ([`crate::logic::movepoints::hex_budget`], `MP / price` `sub_581A90`), потянет ли ещё
//! гекс, и остановиться на только что вошедшем гексе, если нет.
//! Два следствия, которых прежняя усекающая схема не выражала:
//! * **Остаток `MP mod price` не сгорает.** Тело с `14` MP при `4` MP/гекс останавливается после 3
//!   гексов с `2` MP — хватит на поворот ([`movepoints::turn_cost`]) или `use`; именно для этого
//!   оригинал его оставляет.
//! * **Вне боя не списывается ничего** (боевой гейт `sub_518DF0`), поэтому `StepLimitDrv` не
//!   отказывает и проходится ЦЕЛЫЙ маршрут — `mp_accounting_enabled == false`. Это гейт только
//!   СПИСАНИЯ: гейт первого шага выше действует и вне боя (у `sub_581A90` своего боевого гейта
//!   нет).
//!
//! Число реально пройденных гексов = `min(floor(MP / price), длина маршрута)` в бою и весь маршрут
//! вне его («ровно `floor(MP / price)`» верно только для маршрута, недоступного целиком, — обычный
//! случай: короткий маршрут с запасом очков).
//! Цена — СНИМОК: `sub_5AD870` пишет `mp_per_hex` в `UpdateMPDrv+12` один раз при сборке цепочки,
//! поэтому смена позы/походки посреди маршрута его не переоценит; [`MovingBody`] хранит её простым
//! полем по той же причине.
//! Любой БУДУЩИЙ источник MP (поворот, `use`) — один вызов [`crate::logic::movepoints::spend_mp`]
//! по тому же живому балансу, не новая арифметика.
//!
//! # Поворот перед первым шагом (`sub_443A50`/`sub_4492B0`, дизассемблировано)
//!
//! [`MovingBody::start`] считает курс ПЕРВОГО сегмента сплайна (от стартовой позиции к контрольной
//! середине первого гекса) и, если тело не смотрит в пределах [`TURN_SNAP_RADIANS`], начинает в
//! [`Progress::Turning`], а не [`Progress::Walking`]:
//! тело поворачивается на месте со скоростью [`TURN_RATE_RADIANS_PER_SEC`] (измерена по образу PE,
//! `240 deg/s`, не по Hex-Rays), мгновенно доворачивая внутри [`TURN_SNAP_RADIANS`] (`5 deg`), и
//! лишь затем делает шаг. [`step_turn`] — тот же примитив отдельно, чтобы вызывающий/тест гонял его
//! без [`MovingBody`].
//! Курс ВО ВРЕМЯ ходьбы скоростью поворота не ограничен: читается прямо с локальной касательной
//! сплайна (`sub_44F260`: `atan2` между сэмплом на полединицы дуги назад и текущим; при `s == 0`
//! сохраняется уже доведённый курс — полединицы ПОЗАДИ старта вышли бы за область сплайна) — см.
//! [`MovingBody::facing`].
//!
//! # Что значит `facing` в этом модуле
//!
//! Каждый угол модуля — аргумент `facing` [`MovingBody::start`], результат [`MovingBody::facing`],
//! оба угла [`step_turn`] — в единственной хранимой конвенции [`crate::logic::facing`]: `heading +
//! pi/2`, `0` смотрит вдоль `-Y`, `pi/2` вдоль `+X`;
//! это то, что `sub_449660` держит в `Person+0x170` и ждёт `RotZ(facing)` (`skin_pass`/`attachment`
//! порта). Модуль конвертирует только через [`facing::facing_from_heading`]; направление из такого
//! угла даёт [`facing::forward`].
//! (Боевой режим — `sub_5C3800`, инвертирован: `true` = учёт выключен.)

use super::facing;
use super::movepoints::{self, Gait};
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
pub const ORIGINAL_TICK_STEP: f32 = 0.1;

/// Формула скорости по корневому движению `sub_44E1C0`: насколько быстро тело идёт, играя `clip`, в
/// мировых единицах за РЕАЛЬНУЮ секунду при множителе `anispeed`
/// ([`crate::model::pose::DEFAULT_ANISPEED`] = `1.5`).
///
/// `anispeed` входит в результат один раз — в знаменатель, но числитель его не игнорирует. Форма
/// `sub_44E1C0` по дизассемблеру: `sub_455920` сэмплирует корневую дорожку в `(t - startTime) *
/// anispeed` (`0x455933 mulss xmm0, [0x6f1eac]` — умножает), и спрашивают её для `t = endTime`,
/// который `sub_4566E0` уже записал как `startTime + clipLength / anispeed` (`0x456734 divss`): два
/// множителя взаимно сокращаются, сэмпл ложится ровно на `clipLength`, числитель — полное корневое
/// смещение клипа при любом `anispeed`.
/// Знаменатель `endTime - startTime = clipLength / anispeed` — реальные секунды (`0x44e3c3 subss`,
/// `0x44e3ca divss`). Множитель встречается трижды и переживает один раз; «числитель не зависит от
/// `anispeed`» — вывод, не механизм, и принятие его за механизм приводит к «починке» сэмплера.
/// Тик ходока (`sub_4501A0`) `anispeed` не трогает. Измерено: `p_st_walk` (human/Pistol) уносит
/// корень на `2.46045` за клип `1.366667` — `2.70 u/s` при `1.5`, один гекс — чуть больше трети
/// секунды (`tests/logic_movement.rs` фиксирует).
/// `0.0`, когда `anispeed` или [`Clip::duration`] неположительны — защита: в данных таких нет, но
/// деления на ноль на рукописном/модовом клипе быть не должно.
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
    /// в [`Self::start`], и перепрос на шаг в [`Self::advance`]. `true` для каждого приказа порта
    /// до D1 (у игрока `0x8FBB` несёт `StepLimitDrv`,
    /// каждое слово ИИ — `MPLimitDrv`); `false` только для СКРИПТОВОЙ ходьбы, чьё `0x80020` не
    /// несёт ни того ни другого. Это единственное, что решает маска, и бит прочитан с `sub_5AD870`
    /// дизассемблером, а не политика.
    mp_limited: bool,
    hexes_traveled: u32,
}

impl MovingBody {
    /// Начинает ходьбу из `position`/`facing` по ЦЕЛОМУ `path` (маршрут по гексам из
    /// [`crate::logic::path::PassField::path_to`] в порядке движения, без собственного стартового
    /// гекса тела). Маршрут НЕ усекается по тому, что оплатит `mp`:
    /// [`Self::advance`] списывает `mp_per_hex` на входе в каждый гекс и останавливается, когда
    /// баланс больше не купит гекс, как `sub_5BBA40` (док модуля). `hex_center(hex)` разрешает
    /// точный мировой центр записи пути (на практике
    /// [`crate::logic::grid::Grid::hexes`]`[hex].center`).
    /// `mp` — ЖИВОЙ баланс в момент приказа (не снимок начала хода), `mp_per_hex` — снимок цены
    /// маршрута, `overloaded` — несёт ли больше положенного
    /// ([`crate::logic::movepoints::is_overloaded`]), `mp_accounting_enabled` — боевой режим
    /// `sub_5C3800`.
    /// `None` — ходьба не начинается — при пустом `path`, неположительных `speed`/`anispeed`
    /// ([`walking_speed`] дал `0.0` для тела без корневого движения; защита, в данных нет) или
    /// когда бюджет не покупает ни одного гекса
    /// ([`crate::logic::movepoints::hex_budget`]`(mp, mp_per_hex, overloaded) == 0`).
    /// **Последний отказ — ГЕЙТ ПЕРВОГО ШАГА оригинала**: одноразовый блок `sub_5BB8B0` спрашивает
    /// `head->slot2` (`StepLimitDrv::sub_5C03E0` -> `sub_581A90`) ДО списания и при `0` зовёт
    /// `sub_55CD10`, возвращая тело на его гекс (док модуля, дизассемблировано).
    /// Тело, не потянувшее гекс или перегруженное, проходит НОЛЬ гексов, а не один «бесплатный».
    /// **Он намеренно не зависит от `mp_accounting_enabled`**: у `sub_581A90` и `sub_5C03E0`
    /// боевого гейта нет, только у списания, поэтому оригинал отказывает неоплатному ходу и вне
    /// боя.
    /// **Наблюдается на ЧЕТЫРЁХ телах данных, а не одном** (по 735 телам `Section::People` 31
    /// карты, обоим проходам спавна; перечисляет
    /// `the_bodies_the_first_step_gate_refuses_in_both_modes` в `tests/logic_movepoints.rs`):
    ///
    /// ```text
    /// cybercenter/mortimer    turn_start_mp=0   mp_per_hex=12  overloaded=false
    /// police_dept/bik14       turn_start_mp=34  mp_per_hex=7   overloaded=TRUE
    /// prison/speaker          turn_start_mp=0   mp_per_hex=12  overloaded=false
    /// reactor/roby_soul       turn_start_mp=0   mp_per_hex=12  overloaded=false
    /// ```
    ///
    /// **`mp_limited` выключает этот гейт и перепрос на шаг целиком.** Оба — поведение
    /// `StepLimitDrv`/`MPLimitDrv`, оба — ДЕКОРАТОРЫ, которые решает слово флагов приказа
    /// ([`crate::logic::activity::DRV_MOVE_POINT_LIMITERS`], у каждой константы `test bl, N`,
    /// который их гейтит).
    /// Каждый приказ порта до D1 несёт один из двух, так что ходьба игрока и ИИ не изменилась;
    /// СКРИПТОВАЯ (`0x80020`) не несёт ни одного, поэтому не отвергается, не останавливается и —
    /// раз нет и [`crate::logic::activity::DRV_UPDATE_MP`] — не платит: ролик идёт одинаково,
    /// остались у тела очки или нет (того и ждёт кампания).
    /// Прежнее утверждение «снятие гейта ничего не меняет на данных, потому что каждое тело
    /// начинает ход с полного [`crate::logic::movepoints::turn_start_mp`]» неверно: полный ход
    /// может сам быть `0` (`max(0, strength * 1.5 - weight * 1.1)` `sub_5165F0` упирается в ноль у
    /// трёх сюжетных тел), а `0` MP не покупает гекс ни по какой цене.
    /// Эти три раньше проходили весь маршрут вне боя, теперь не двигаются ни в одном режиме — как и
    /// оригинал: `sub_581A90` отвечает `MP / price` без боевого члена. Перегруз — лишь ОДНА из двух
    /// дорог в этот список.
    /// (Боевого члена `sub_5C3800` у этого гейта нет.)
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

        let mut remaining = self.speed * dt;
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
                // ...и только затем StepLimitDrv спрашивают, потянет ли ещё один. Спрашивают в
                // КАЖДОМ режиме, как `sub_5C03E0`/`sub_581A90` (ни одна не смотрит `sub_5C3800`);
                // вне боя ответ не меняется: `spend_mp` ничего не списал, а баланс, прошедший гейт
                // [`Self::start`], на месте.
                // Кроме приказа без ограничителя вовсе — спрашивать некого (`Self::mp_limited`).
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
    pub fn mp_per_hex(&self) -> i32 {
        self.mp_per_hex
    }

    /// Сколько ещё гексов [`Self::path`] ходок реально пройдёт: бюджет `StepLimitDrv`
    /// ([`crate::logic::movepoints::hex_budget`]), ограниченный остатком маршрута, а вне боя —
    /// просто весь остаток (ничего не списывается).
    /// Нужен, чтобы вызывающий, СООБЩАЮЩИЙ «эта ходьба даст N из M гексов», читал ответ у ходока,
    /// который уже решил, а не повторял арифметику рядом и рисковал расхождением.
    /// **Ветка `!mp_accounting_enabled` не лишняя и не противоречит «бюджет спрашивается в КАЖДОМ
    /// режиме» у [`Self::advance`]** — это два разных вопроса. `advance` спрашивает ПО-ГЕКСОВО
    /// («можно ли оплатить ещё один»), и вне боя ответ не меняется (`spend_mp` ничего не списал,
    /// а гейт [`Self::start`] показал, что бюджет не `0`). Этот метод спрашивает ПРО ВЕСЬ МАРШРУТ
    /// («сколько из них пройдут»), и вне боя ответ — все, как бы мал ни был баланс. Без ветки два
    /// ответа не сошлись бы, а метод недосообщал бы ровно на `длина маршрута - MP / price` —
    /// на настоящей карте большую часть маршрута: `agent` на `radar` держит `119` MP при `2`
    /// MP/гекс и `hex_budget` для него `59`, а вне боя он проходит каждый гекс, куда его послали
    /// (`tests/logic_movement.rs`,
    /// `out_of_combat_a_real_body_walks_the_whole_route_without_spending_a_point`;
    /// на уровне юнита — `affordable_hexes_is_the_whole_route_out_of_combat_however_small_the_balance`).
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

    /// Где тело ПОБЫВАЛО в конце: последний гекс [`Self::path`], который оно смогло оплатить, либо
    /// `None`, если не пересекло ни одной вехи.
    /// Не то же, что `path().last()`, раз ходьба может остановиться на полпути:
    /// вызывающий, пишущий собственный гекс тела обратно
    /// (`crate::level::scene::GameScene::advance_active_movement`), обязан брать это, а не
    /// номинальный пункт назначения маршрута.
    #[must_use]
    pub fn reached_hex(&self) -> Option<usize> {
        self.hexes_traveled
            .checked_sub(1)
            .and_then(|last| usize::try_from(last).ok())
            .and_then(|last| self.path.get(last).copied())
    }
}

/// Выбор семейства клипов `sub_443880`, расширенный на движущееся тело (`species::Action`):
/// [`Progress::Turning`] играет `Action::Turn`, [`Progress::Walking`] — `Action::Walk` или
/// `Action::Run` по `gait` (`Action::Run` — флаг ПОХОДКИ, не отдельный приказ, см. `species.rs`),
/// [`Progress::Arrived`] отдаёт `Action::Stay` (то же умолчательное безделье, с которого тело начинает).
/// Движение в приседе здесь намеренно НЕ случай: какой блок `species::Stance` читать для
/// разрешённого [`crate::model::species::Action`] (`SimpleStand`/`GuardStand` против `Sit`) —
/// отдельная ортогональная ось, которую [`crate::model::species::Species::clips`] уже берёт
/// параметром `stance`.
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

/// [`action_for`], продлённый на шаг: фактический ПУЛ ИМЁН клипов, которые должен играть риг
/// движущегося тела, прямо из его `species/*.txt` ([`crate::model::species::Species`]):
/// `progress`/`gait` выбирают СТРОКУ действия ([`action_for`]),
/// `stance` — какой из четырёх БЛОКОВ СТОЕК файла читать для колонки `class` этой строки
/// (позиционный поиск [`crate::model::species::Species::clips`]). ОБА аргумента живые на тело:
/// `gait` — `crate::level::scene::PopulationPlacement::gait`,
/// `stance` — `…::stance` (`GraphHuman+48` оригинала), так что присевшее тело действительно играет
/// блок `Sit` своего вида.
///
/// **Прежняя запись «клетка `Run` блока `Sit` разрешается в ТОТ ЖЕ ползущий клип, что клетка
/// `Walk`, на всех видах» ложна и тестом не подкреплялась.** Перемерено по 34 матрицам стоек
/// `species/*.txt` (оверлей `kdr_scripts` над `datavz`), 8 колонок классов оружия блока `Sit`:
/// * **166 из 272 клеток оставляют `Sit`/`Run` пустыми** — подавляющий случай;
/// * **100 называют клип, ОТЛИЧНЫЙ от `Sit`/`Walk` той же колонки**, почти все — СТОЯЧИЙ бег
///   (`f_st_run`, `p_st_run`, `women_army/w_f_st_run`): присевшее тело, которому велят бежать,
///   видимо встанет и рванёт;
/// * **только 6 называют тот же клип, что `Walk`** (`Sit`/`Rifle` у `dwarf.txt` — один из них, и
///   это не колонка `Freehands` из старого дока).
///
/// Поэтому оригинал и делает приседание+бег НЕДОСТИЖИМЫМ из UI: `Switch2Sit` форсирует ходьбу,
/// `Switch2Run` форсирует стойку (рекон `0x527930`). Порт повторяет это взаимоисключение в
/// `crate::level::scene::GameScene::switch_to_sit`/`switch_to_run`,
/// так что клетка `(Sit, Run)` достижима только через скриптовый `SetRun`, которого у порта нет.
/// Функция всё равно берёт оба настоящими параметрами: поиск по данным верен для комбинации, может
/// ли её породить UI или нет.
/// Возвращает ИМЕНА клипов, не загруженные [`Clip`]: модуль не трогает [`crate::shell::Assets`];
/// разрешение имени в настоящий [`Clip`] — работа `crate::level::scene::resolve_clip_pool`, как уже
/// для пулов `Stay`/`Lazy`, которые читает тот же читатель.
#[must_use]
pub fn walking_clip_pool(
    species: &Species,
    stance: Stance,
    class: WeaponClass,
    progress: Progress,
    gait: Gait,
) -> &[String] {
    species.clips(stance, class, action_for(progress, gait))
}
