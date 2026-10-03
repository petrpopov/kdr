//! Бросок гранаты: как далеко тело может бросить, насколько бросок разбрасывает и с какой вероятностью граната ляжет туда, куда целились.
//!
//! Три функции оригинала, каждая — строка арифметики над константами `Scripts/pol/unit_inv.txt`, которые уже несёт [`UnitInv`]:
//!
//! | оригинал     | этот модуль                | что отвечает                       |
//! |--------------|----------------------------|------------------------------------|
//! | `sub_5273C0` | [`scatter_radius`]         | на сколько мимо точки прицела ляжет |
//! | `sub_527310` | [`throw_accuracy_percent`] | шанс попасть, `0..=100`            |
//! | `sub_527CC0` | [`max_throw_distance`]     | самый дальний бросок этого тела    |
//!
//! # Радиус разброса: единственный честный комментарий в файле
//!
//! ```text
//! r = (GTF1 - (dexterity - GTF3) * GTF2) * distance / GTF4
//! r = clamp(r, 0, 1e10)
//! ```
//!
//! Это формула из комментария данных, член в член (`r = (GTF1 − GTF2·(ловкость − GTF3))·дист/GTF4`), и здесь комментарий ПРАВ: дизассемблировано в `0x5273C0..0x527432`, `GTF1..4` — глобалы `0x703F28`, `0x703F2C`, `0x703F30`, `0x703F34`, которые пишет загрузчик `unit_inv.txt`. Значения: `7 / 0.07 / 10 / 10`.
//! При них ловкость выше `110` делает скобку отрицательной (нижнее плечо зажима), а такого тела нет, так что зажим мёртв на практике и смоделирован только потому, что есть в оригинале.
//!
//! # Комментарий про точность НЕ честен
//!
//! Комментарий данных говорит `точность броска гранаты равна GAF / dist`. `sub_527310` делит `GAF` на **радиус разброса**, а не на дистанцию:
//!
//! ```text
//! accuracy = clamp(trunc(ceil(GAF / r)), 0, 100)      // r is scatter_radius, not distance
//! ```
//!
//! Обе величины пропорциональны `1/дист`, поэтому комментарий верен по ФОРМЕ, оттого ему и легко верить, но он теряет ловкость и масштаб `GTF4`. На данных точность равна `GAF * GTF4 / ((GTF1 - (dex - GTF3) * GTF2) * dist)`, то есть `900 / ((7 - 0.07*(dex - 10)) * dist)`:
//! ловкий бросающий точнее на той же дистанции, чего формула комментария выразить не может. [`the_accuracy_comment_disagrees_with_the_code`] считает обе и падает, если они совпадут. Та же ловушка в `super::accuracy` для стрельбы: остальные комментарии `unit_inv.txt` считать наводкой, а не фактом.
//!
//! ## Округление и деление на ноль, в которое оригинал идёт сам
//!
//! `ceil` настоящий (вызов CRT через IAT `0x6812B8` на `double`), точность округляется ВВЕРХ; затем `int` — `cvttss2si`, усечение к нулю. Зажим: `test eax,eax / jns` снизу, `cmp eax,100 / cmovg` сверху.
//!
//! Радиус ровно ноль (его даёт нижнее плечо зажима при неположительной скобке и `distance == 0`) делает `GAF / r` бесконечностью. `cvttss2si` от бесконечности — «целая неопределённость» `0x80000000`, ОТРИЦАТЕЛЬНАЯ, нижний зажим её ловит, и ответ **`0`, а не `100`**:
//! идеально положенный бросок даёт ноль. Это арифметика оригинала, а не дыра порта ([`a_zero_radius_scores_zero`]); достижимо в игре, если целиться в гекс, на котором стоишь.
//!
//! # Максимальный бросок
//!
//! ```text
//! max_distance = strength / GDF          // GDF = grenade_distance_factor = 3.3
//! ```
//!
//! Без зажима, совпадает с комментарием. Сила здесь — `sub_516760`, то есть `pool[+11] + pool[+21]` (база плюс модификатор), а ловкость, которую читает разброс (`sub_581860`), — голое `pool[+13]` без модификатора. Модуль принимает оба как простые числа, как [`super::accuracy`] статы стрелка:
//! какое слово пула их питает — забота вызывающего.
//!
//! # Где граната ЛЯЖЕТ: это не бросок на попадание
//!
//! Раньше порт считал направление посадки невосстановленным и моделировал бросок как «попал/не попал» против [`throw_accuracy_percent`]. Оба утверждения неверны, и корпус говорит это в двух независимых местах:
//!
//! * `sub_5BC750` (автомат `ThrowActivity`, слот `0xD`, кадр, когда раскрывается рука) читает живую позицию бросающего, меряет до точки прицела, зовёт `sub_5273C0` ([`scatter_radius`]), затем `sub_5BC640(landing, aim, r * (1.0f - p))`, где `p` — `+0x24` активности.
//!   Дизассемблировано в `0x5BC872`: `movss xmm0, [0x68210c]` (то же `1.0f`, что читает `explosion`) / `subss xmm0, [edi+0x24]` / `mulss xmm1, xmm0`.
//! * `p` ставится при построении активности: `sub_5B6E20` (команда атаки ИИ) и `sub_567EE0` (игрока) считают `sub_527310(thrower, distance) * 0.01f` (`0x5B7114`, `mulss xmm0, [0x6822EC]`, та же константа, что у [`super::attack::hit_probability`]) и отдают в `sub_5AE600`, который кладёт её в `ThrowActivity + 0x24` (`sub_5BC4A0`).
//!
//! ⇒ **броска на попадание нет вовсе.** Точность не решает пройдено/нет, а СЖИМАЕТ круг разброса: 100% бросок ложится ровно в точку прицела (радиус умножен на ноль), 0% получает полный [`scatter_radius`].
//!
//! [`scatter_landing`] — это `sub_5BC640`, дизассемблировано в `0x5BC640..0x5BC747`:
//!
//! ```text
//! offset = SCATTER_BASE * radius        ; [0x708B88] = (1, 0, 0)
//! offset *= rand()                      ; sub_510BE0, draw 1 -- how far out inside the circle
//! angle   = rand() * 6.2831855f         ; sub_510BE0, draw 2, constant [0x684A04]
//! q       = (cos angle, SCATTER_AXIS * sin angle)   ; sub_4B0950, axis [0x708B94] = (0, 0, 1)
//! landing = aim + rotate(q, offset)     ; sub_4B07C0, the ordinary quaternion rotation matrix
//! ```
//!
//! **ДВА розыгрыша на бросок, сначала величина**: это не угадать, и это держит генератор в шаге. Два следствия арифметики — собственные у оригинала и воспроизведены намеренно: распределение равномерно по РАДИУСУ, то есть плотнее у точки прицела, чем равномерное по площади
//! ([`the_scatter_is_uniform_in_radius_not_in_area`]); и поскольку `sub_4B0950` получает угол как ПОЛУугол, фактический поворот `2 * angle`, круг заметается дважды. Безвредно, розыгрыш равномерен в любом случае; оставлено, потому что порт воспроизводит арифметику, а не замысел.
//! Точка посадки сохраняет `z` точки прицела: ось `+Z`, базовый вектор лежит в плоскости XY, вертикальной составляющей у смещения нет.
//!
//! # Чего модуль НЕ делает
//!
//! Нет траектории: `grenade_max_bounce` ([`UnitInv::grenade_max_bounce`], `1`) потребляет `sub_40DA40`, построитель параболы с отскоками за `TracerParabolaModel`, то есть геометрию видимого пути, а не исход. Здесь только ТОЧКА ПОСАДКИ.
//! Нет урона: `grenades.txt` несёт `basic_dmg`/`additional_dmg` и их типы (имена сокращены, не `basic_damage`), они идут через обычный конвейер [`super::damage`]. Радиус взрыва — колонка `range`, доказательство в [`super::explosion::Blast::from_grenade`].

use super::unit_inv::UnitInv;
use crate::shell::Assets;

/// Физика полёта брошенной гранаты: `sub_40DA40` (TracerParabolaModel).
///
/// Интеграция ВПЕРЁД по сегментам постоянной длины: скорость перенормируется к [`Self::segment_length`], гравитация поворачивает вектор на каждом шаге, шаг проверяется рейкастом по геометрии уровня, попадание отражает вектор с затуханием. Оригинал считает всю траекторию ОДНИМ прогоном при броске (вызов [`flight`] из `sub_520FE0`),
/// не тикается и сущностей не задевает: шаг-рейкаст `sub_40DF10` ходит только по геометрии.
///
/// # Откуда константы
///
/// Поля живут по адресам `dword_70BE04..0x70BE14` и заполняются ЛЕНИВЫМ инициализатором при первом полёте (`sub_40DA40`: `if ((dword_70BE18 & 1) == 0) { dword_70BE18 |= 1; sub_40D840(&dword_70BE04); }`).
/// `sub_40D840` сперва зашивает дефолты ([`DEFAULTS`]: `0.25 / 0.6 / 2.1 / 0.125 / 0.01`, слова `0x3E800000 / 0x3F19999A / 0x40066666 / 0x3E000000 / 0x3C23D70A`), затем ПЕРЕЗАПИСЫВАЕТ все пять из **`scripts/grenade.txt`** (пять пар «токен-ключ `>>` float» по порядку, [`parse_physics`];
/// в данных `Data_unpacked/kdr_scripts/Scripts/grenade.txt`). Сами адреса в образе — BSS (raw `.data` кончается на RVA `0x30BE00`), прочитать из образа нельзя, источник именно файл. Боевой читатель — [`load_physics`].
///
/// ```text
/// segment-length 0.25     ; dword_70BE04 -- длина шага интегрирования (== «скорость»)
/// damping-factor 0.6      ; dword_70BE08 -- затухание отскока
/// minimal-velocity 2.0    ; dword_70BE0C -- порог остановки |v|
/// flytime-factor 0.125    ; dword_70BE10 -- t = dist * 0.125 (начальная скорость |v| = 1/0.125 = 8)
/// reflect-distance 0.01   ; dword_70BE14 -- выталкивание точки вдоль нормали после отскока
/// ```
///
/// Роли подтверждены использованием в `sub_40DA40` ([`flight`]). Дефолт `minimal-velocity` в коде `2.1`, файл грузит `2.0`; [`SHIPPED`] несёт файловые значения.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrenadePhysics {
    /// `dword_70BE04` (`segment-length`): длина шага интегрирования; |v| каждый шаг перенормируется к ней.
    pub segment_length: f32,
    /// `dword_70BE08` (`damping-factor`): во сколько раз садится отражённый вектор после отскока.
    pub damping_factor: f32,
    /// `dword_70BE0C` (`minimal-velocity`): полёт кончается, когда |v| падает до него.
    pub minimal_velocity: f32,
    /// `dword_70BE10` (`flytime-factor`): время полёта до цели `t = dist * flytime_factor`.
    pub flytime_factor: f32,
    /// `dword_70BE14` (`reflect-distance`): выталкивание точки удара вдоль нормали.
    pub reflect_distance: f32,
}

/// Значения поставляемого `scripts/grenade.txt` ([`GrenadePhysics`]). Боевой путь читает файл ([`load_physics`]); константа нужна юнит-тестам [`flight`], которым диск не нужен.
pub const SHIPPED: GrenadePhysics = GrenadePhysics {
    segment_length: 0.25,
    damping_factor: 0.6,
    minimal_velocity: 2.0,
    flytime_factor: 0.125,
    reflect_distance: 0.01,
};

/// Дефолты `sub_40D840`: то, что остаётся в `dword_70BE04..0x70BE14`, если файл не открыт, пуст или кончился раньше пятой пары. Зашитые слова (декомпиляция `sub_40D840`: `*this = 1048576000; *(this+1) = 1058642330; *(this+2) = 1074161254; *(this+3) = 1040187392; *(this+4) = 1008981770`) дают `0.25 / 0.6 / 2.1 / 0.125 / 0.01`.
///
/// Слово `minimal-velocity` — `0x40066666` = **2.1**; поставляемый файл грузит `2.0` и перекрывает его, и это единственное место, где код и файл расходятся (слово `0x4003D70A`, которое когда-то называл комментарий, не 2.1).
pub const DEFAULTS: GrenadePhysics = GrenadePhysics {
    segment_length: 0.25,
    damping_factor: 0.6,
    minimal_velocity: 2.1,
    flytime_factor: 0.125,
    reflect_distance: 0.01,
};

/// Логический путь файла, литерал `"scripts/grenade.txt"` в `sub_40D840`; оверлейный разбор тот же, что у [`super::unit_inv::UNIT_INV_LOGICAL_PATH`].
pub const GRENADE_TXT_LOGICAL_PATH: &str = "Scripts/grenade.txt";

/// Хвост `sub_40D840` после дефолтов: перечитать пять полей из текста файла.
///
/// Оригинал строит `istringstream` из ВСЕГО файла и пять раз делает пару `sub_40D6D0(stream, str)` + `istream::operator>>(float&)`, где `sub_40D6D0` — `>> std::string`, чтение ОДНОГО whitespace-токена (ключа) с выбрасыванием. Порт обязан воспроизводить:
///
/// * имена ключей для парсера комментарий: важно ПОРЯДКОВОЕ чередование токен/число, а не имена (файл из голых чисел читается со сдвигом: первый токен уходит в «ключ»);
/// * нечисло там, где ждётся `float`, ставит failbit: STLport (до C++11) НЕ пишет в value при неудаче, и все ПОСЛЕДУЮЩИЕ чтения тоже падают, сколько пар прочитано, столько перекрыто, остаток дефолты;
/// * `inf`/`nan` Rust бы распарсил, а `num_get` C++03 нет: конечность часть контракта.
#[must_use]
pub fn parse_physics(text: &str) -> GrenadePhysics {
    let mut physics = DEFAULTS;
    let mut tokens = text.split_whitespace();
    let mut slots: [&mut f32; 5] = [
        &mut physics.segment_length,
        &mut physics.damping_factor,
        &mut physics.minimal_velocity,
        &mut physics.flytime_factor,
        &mut physics.reflect_distance,
    ];
    for slot in &mut slots {
        // `>> string` (sub_40D6D0): токен-ключ читается и выбрасывается; EOF — failbit.
        if tokens.next().is_none() {
            break;
        }
        // `>> float`: нечисло/неконечность — failbit, значение не трогается, дальнейшие чтения падают тоже.
        let Some(value) = tokens
            .next()
            .and_then(|word| word.parse::<f32>().ok())
            .filter(|value| value.is_finite())
        else {
            break;
        };
        **slot = value;
    }
    physics
}

/// `sub_40D840` целиком: проверка «файл существует И размер != 0» (`if (v29 != 0 && *(v29 + 28) != 0)`, иначе дефолты вообще без парсинга) + [`parse_physics`]. Читает через оверлеи [`crate::shell::Assets`], как [`super::unit_inv::load`].
///
/// Ленивость вызова — дело вызывающего: оригинал читает файл при ПЕРВОМ полёте (флаг `dword_70BE18` в `sub_40DA40`), не при старте; в сцене порта это делает `GameScene::grenade_physics`.
#[must_use]
pub fn load_physics(assets: &Assets) -> GrenadePhysics {
    let path = assets.asset(GRENADE_TXT_LOGICAL_PATH);
    let Ok(bytes) = std::fs::read(&path) else {
        return DEFAULTS;
    };
    if bytes.is_empty() {
        return DEFAULTS;
    }
    parse_physics(&String::from_utf8_lossy(&bytes))
}

/// Гравитация параболы: константа `-9.8100004` прямо в коде `sub_40DA40` (и в начальной скорости, и в шаге). Вертикаль движка — третий компонент (Z вверх).
pub const GRAVITY: f32 = 9.81;

/// Жёсткий потолок времени полёта: `sub_40DA40` получает его ПЯТЫМ аргументом: `sub_520FE0` кладёт слово `this+140`, ctor трейсера `sub_4ECE50` — литерал `10.0f` (`v14 = *(float *)(this + 140)` в декомпиле `sub_520FE0`, дальше в `sub_40DA40`).
pub const MAX_FLIGHT_TIME: f32 = 10.0;

/// Результат одного полёта: полилиния `sub_40DA40` (узел `sub_4412A0(время, позиция)` на каждый шаг, начиная с `(0.0, from)`), конечная точка и длительность.
///
/// Конечная точка — последняя ЗАПИСАННАЯ позиция: `sub_520FE0` сэмплирует её из полилинии (`sub_440100`) по последнему времени, а не читает поле, поэтому выход по порогу (`|v| <= minimal_velocity` / `bounces > max_bounce`) оставляет точку предыдущего шага.
#[derive(Debug, Clone, PartialEq)]
pub struct Flight {
    /// `(время, позиция)` каждого узла. `nodes[0]` — всегда `(0.0, from)`.
    pub nodes: Vec<(f32, [f32; 3])>,
    /// Последняя позиция полилинии: сюда встаёт модель и здесь (после переноса) рвётся граната.
    pub landing: [f32; 3],
    /// Время последнего узла, секунды. И длительность эффекта полёта, и порог отложенной детонации (`GrenadeThrowManager+52`).
    pub duration: f32,
    /// Сколько было отскоков (логи и тесты).
    pub bounces: u32,
}

/// Шаг-рейкаст параболы замыканием, чтобы [`flight`] остался чистой логикой, а сцена подала [`crate::logic::world_trace::WorldTrace::cast`]. Контракт `sub_40DF10`: отрезок `origin .. origin + direction * max_distance`, ответ — точка, единичная нормаль и расстояние в `direction`-юнитах.
pub type StepTrace<'a> =
    &'a mut dyn FnMut([f32; 3], [f32; 3], f32) -> Option<([f32; 3], [f32; 3], f32)>;

/// `sub_40DA40`: парабола с отскоками от геометрии уровня, один прогон при броске. Реконструкция по `0x40DA40..0x40DF10`:
///
/// 1. `t = |aim - from| * flytime_factor`; `v = (aim - from) / t`, затем `v.z += GRAVITY * t * 0.5` (в коде `v.z - (t * -9.81) * 0.5`, вычитание ОТРИЦАТЕЛЬНОЙ гравитации; Хекс-Рейс показывает `v9 * 0.0` в двух компонентах, нулевые слагаемые X/Y). Обычная поправка `dir - g*t/2` при Z вверх.
/// 2. Пока `elapsed < MAX_FLIGHT_TIME`: `|v| <= minimal_velocity` или `bounces > max_bounce` — стоп (`v17 <= dword_70BE0C || i > dword_70FC40`, граница НЕВКЛЮЧИТЕЛЬНАЯ: `grenade_max_bounce = 1` даёт ДВА отскока, после второго цикл делает ещё сегмент и только тогда рвётся; переносим буквально).
/// 3. `scale = segment_length / |v|`; `v.z -= GRAVITY * scale`; сегмент шага = `v * scale`.
/// 4. Шаг-рейкаст ([`StepTrace`]): попали — идём только до точки удара (`travel = hit.distance`), иначе на весь сегмент; `elapsed += travel`.
/// 5. Попадание: нормаль инвертируется, если смотрит ПО течению (`n·v > 0`); `v = (v - 2*(v·n̂)n̂) * damping_factor`; позиция выталкивается на `reflect_distance` вдоль `n̂`; `bounces += 1`.
/// 6. Узел `(elapsed, позиция)` пишется в конце КАЖДОЙ итерации, включая закончившуюся отскоком; выход по порогу без узла.
///
/// `dist == 0` у оригинала делил бы на ноль (`1.0 / v9`), но `sub_5BE6C0` нулевую длину не пускает; порт отвечает полётом из одного узла с нулевой длительностью: детонация ближайшим тиком, как у оригинала с невыигранным эффектом (`this+52 = clock`).
#[must_use]
pub fn flight(
    from: [f32; 3],
    aim: [f32; 3],
    max_bounce: i32,
    physics: &GrenadePhysics,
    trace: StepTrace<'_>,
) -> Flight {
    let mut nodes: Vec<(f32, [f32; 3])> = Vec::new();
    let delta = [aim[0] - from[0], aim[1] - from[1], aim[2] - from[2]];
    let dist = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
    let t = dist * physics.flytime_factor;
    if t <= 0.0 || !t.is_finite() {
        // Нулевая дистанция у оригинала недостижима (`sub_5BE6C0` не пускает нулевую длину в трассер), но порт обязан ответить и на неё: тест встаёт НА клетку цели и целится под ноги. Граната роняется с точки вылета на пол: один вниз-луч, посадка на первое пересечение, длительность = время свободного падения с высоты `h`.
        // Без этого взрыв зависал бы на высоте глаз и доставал не тот набор дверей.
        if let Some((point, _, _)) = trace(from, [0.0, 0.0, -1.0], 100.0) {
            let height = (from[2] - point[2]).max(0.0);
            let duration = (2.0 * height / GRAVITY).sqrt();
            nodes.push((0.0, from));
            nodes.push((duration, point));
            return Flight {
                nodes,
                landing: point,
                duration,
                bounces: 1,
            };
        }
        nodes.push((0.0, from));
        return Flight {
            nodes,
            landing: from,
            duration: 0.0,
            bounces: 0,
        };
    }
    let inv_t = 1.0 / t;
    let mut v = [
        delta[0] * inv_t,
        delta[1] * inv_t,
        delta[2] * inv_t + (t * -GRAVITY) * -0.5,
    ];
    let mut position = from;
    let mut elapsed = 0.0_f32;
    let mut bounces: u32 = 0;
    nodes.push((0.0, from));
    while MAX_FLIGHT_TIME > elapsed {
        let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if speed <= physics.minimal_velocity || bounces as i32 > max_bounce {
            break;
        }
        let scale = physics.segment_length / speed;
        // Гравитация шага: только вертикаль, умноженная на масштаб шага (`v59 = scale * -9.81 + v59`; X/Y получают `scale * 0.0`).
        v[2] += scale * -GRAVITY;
        let hit = trace(position, v, scale);
        let travel = hit.as_ref().map_or(scale, |(_, _, distance)| *distance);
        for axis in 0..3 {
            position[axis] += v[axis] * travel;
        }
        elapsed += travel;
        if let Some((_, normal, _)) = hit {
            let mut n = normal;
            if n[0] * v[0] + n[1] * v[1] + n[2] * v[2] > 0.0 {
                n = [-n[0], -n[1], -n[2]];
            }
            bounces += 1;
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let n_hat = [n[0] / length, n[1] / length, n[2] / length];
            let d = 2.0 * (n_hat[0] * v[0] + n_hat[1] * v[1] + n_hat[2] * v[2]);
            for axis in 0..3 {
                v[axis] = (v[axis] - n_hat[axis] * d) * physics.damping_factor;
                position[axis] += n_hat[axis] * physics.reflect_distance;
            }
        }
        nodes.push((elapsed, position));
    }
    let (duration, landing) = nodes
        .last()
        .copied()
        .map_or((0.0, from), |(time, point)| (time, point));
    Flight {
        nodes,
        landing,
        duration,
        bounces,
    }
}

/// Верхнее плечо зажима радиуса разброса в `sub_5273C0` и `sub_527310`: `1e10`, из VA `0x683360`, а также непосредственное `0x501502F9`, которое возвращает ранний выход.
pub const RADIUS_CEILING: f32 = 1.0e10;

/// Верхнее плечо зажима точности: `cmp eax, 100 / cmovg`.
pub const ACCURACY_MAX: i32 = 100;

/// `sub_5273C0`: на сколько мимо точки прицела может лечь брошенная граната.
///
/// `dexterity` — целое (оригинал переводит его `cvtdq2ps` до арифметики, так что входит в формулу точно); `distance` — до точки прицела, в мировых единицах. Зажим в `0..=`[`RADIUS_CEILING`]; нижнее плечо при данных недостижимо (модуль).
#[must_use]
pub fn scatter_radius(inv: &UnitInv, dexterity: i32, distance: f32) -> f32 {
    let radius = (inv.grenade_throw_factor1
        - (dexterity as f32 - inv.grenade_throw_factor3) * inv.grenade_throw_factor2)
        * distance
        / inv.grenade_throw_factor4;
    if radius < 0.0 {
        return 0.0;
    }
    if radius > RADIUS_CEILING {
        return RADIUS_CEILING;
    }
    radius
}

/// `sub_527310`: шанс, что бросок ляжет куда целились, целые проценты `0..=`[`ACCURACY_MAX`].
///
/// `GAF` делится на РАДИУС РАЗБРОСА, а не на дистанцию (комментарий данных неправ, модуль). Округление ВВЕРХ, затем зажим. Нулевой радиус даёт `0`: арифметика оригинала, воспроизведена намеренно.
#[must_use]
pub fn throw_accuracy_percent(inv: &UnitInv, dexterity: i32, distance: f32) -> i32 {
    let radius = scatter_radius(inv, dexterity, distance);
    let raw = (inv.grenade_accuracy_factor / radius).ceil();
    // `cvttss2si` от не-конечного даёт `0x80000000` = `i32::MIN`, отрицательное, и нижний зажим делает ноль. `as` в Rust насыщает: дал бы `i32::MAX` и зажим в 100, обратный исход. Явная ветка не-конечного держит нас на стороне оригинала.
    let truncated = if raw.is_finite() {
        raw as i32
    } else {
        i32::MIN
    };
    truncated.clamp(0, ACCURACY_MAX)
}

/// `sub_527CC0`: самый дальний бросок этого тела, `strength / GDF`. Без зажима.
#[must_use]
pub fn max_throw_distance(inv: &UnitInv, strength: i32) -> f32 {
    strength as f32 / inv.grenade_distance_factor
}

/// Направление смещения, которое `sub_5BC640` масштабирует радиусом перед поворотом: VA `0x708B88..0x708B93`, три слова `1.0, 0.0, 0.0`. Это единичный `+X`, смещение начинается вдоль `+X` длиной радиуса, а направление выбирает поворот.
pub const SCATTER_BASE: [f32; 3] = [1.0, 0.0, 0.0];

/// Ось, вокруг которой `sub_5BC640` вращает смещение: VA `0x708B94..0x708B9F`, `0.0, 0.0, 1.0`. Вертикаль, так что разбросанная граната ложится на высоте точки прицела.
pub const SCATTER_AXIS: [f32; 3] = [0.0, 0.0, 1.0];

/// `[0x684A04]` = `0x40C90FDB`, одинарной точности `2*pi`, на которую `sub_5BC640` умножает второй розыгрыш (`tools/pe_disasm.py` в `0x5BC6D6`: `mulss xmm0, dword ptr [0x684a04]`).
pub const SCATTER_FULL_TURN: f32 = 6.283_185_5;

/// `sub_5BC750` в `0x5BC872`: на что реально умножается радиус разброса до розыгрыша точки: сырой [`scatter_radius`], сжатый точностью броска.
///
/// `accuracy_probability` — [`throw_accuracy_percent`] на `0.01f` ([`super::attack::hit_probability`] делает тот же `mulss` на `[0x6822EC]`), то есть `0..=1`, а результат `0..=`[`scatter_radius`]. Верный бросок не разбрасывается вовсе.
///
/// `1.0f` — `[0x68210c]`, то же слово, что называет [`super::explosion::FALLOFF_UNIT`]: оригинал читает одну константу для обеих ролей.
#[must_use]
pub fn effective_scatter_radius(
    inv: &UnitInv,
    dexterity: i32,
    distance: f32,
    accuracy_probability: f32,
) -> f32 {
    scatter_radius(inv, dexterity, distance) * (1.0 - accuracy_probability)
}

/// `sub_4B0950` + `sub_4B07C0`: поворот `v` кватернионом `(w, x, y, z)`.
///
/// Расписан в порядке членов оригинала (`sub_4B07C0`, `0x4B07C0..0x4B0948`), а не через glam: результат питает точку посадки, которую будущая золотая таблица сверит бит в бит, а сложение f32 не ассоциативно. `q = [w, x, y, z]` — раскладка `sub_4B0950`: `this[0] = cos(angle)`, `this[1..3] = axis * sin(angle)`.
fn rotate_by_quaternion(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let (w, x, y, z) = (q[0], q[1], q[2], q[3]);
    let x2 = x * 2.0;
    let y2 = y * 2.0;
    let z2 = z * 2.0;
    let xx = x * x2;
    let yy = y * y2;
    let zz = z * z2;
    let xy = x * y2;
    let xz = x * z2;
    let yz = y * z2;
    let wx = w * x2;
    let wy = w * y2;
    let wz = w * z2;
    [
        (v[1] * (xy - wz) + v[0] * (1.0 - (zz + yy))) + v[2] * (xz + wy),
        (v[1] * (1.0 - (zz + xx)) + v[0] * (xy + wz)) + v[2] * (yz - wx),
        (v[0] * (xz - wy) + v[1] * (yz + wx)) + v[2] * (1.0 - (yy + xx)),
    ]
}

/// `sub_5BC640`: куда граната реально ляжет при данной точке прицела и эффективном радиусе.
///
/// **ДВА розыгрыша**, сначала величина, потом угол (дизассемблирование и причина `2 * angle` в модуле). `radius == 0.0` (верный бросок) всё равно тратит оба: короткого замыкания у оригинала здесь нет, в отличие от [`super::attack::hits`],
/// и пропуск поставил бы генератор на два шага впереди оригинала навсегда.
#[must_use]
pub fn scatter_landing(aim: [f32; 3], radius: f32, rng: &mut super::rng::Lehmer) -> [f32; 3] {
    let scaled = [
        SCATTER_BASE[0] * radius,
        SCATTER_BASE[1] * radius,
        SCATTER_BASE[2] * radius,
    ];
    // Розыгрыш 1: как далеко от центра внутри круга. Равномерно по РАДИУСУ, не по площади.
    let magnitude = rng.next_f32();
    let offset = [
        scaled[0] * magnitude,
        scaled[1] * magnitude,
        scaled[2] * magnitude,
    ];
    // Розыгрыш 2: направление.
    let angle = rng.next_f32() * SCATTER_FULL_TURN;
    let (sin, cos) = (angle.sin(), angle.cos());
    let quaternion = [
        cos,
        SCATTER_AXIS[0] * sin,
        SCATTER_AXIS[1] * sin,
        SCATTER_AXIS[2] * sin,
    ];
    let rotated = rotate_by_quaternion(quaternion, offset);
    [
        aim[0] + rotated[0],
        aim[1] + rotated[1],
        aim[2] + rotated[2],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Поставляемые константы, расписанные как в тестах [`super::super::accuracy`]: сам файл проверяет тест на реальных данных в `tests/logic_movepoints.rs`, поэтому юнит-тесты не зависят от каталога игры.
    fn shipped() -> UnitInv {
        UnitInv {
            hex_cost_factor1: 10.0,
            hex_cost_factor2: 1.2,
            hex_cost_factor3: 100.0,
            hex_cost_run_factor: 1.31,
            hex_cost_crouch_factor: 2.0,
            turn_angle_for_1mp: 90.0,
            mps_for_pose_change: 7,
            max_weight_factor: 2.5,
            mps_for_turn_strength_factor: 1.5,
            mps_for_turn_weight_factor: 1.1,
            movepoints_for_use: 3,
            movepoints_for_shipment: 0,
            movepoints_for_landing: 0,
            accuracy_common_factor: 1.0,
            accuracy_unit_factor: 1.2,
            accuracy_ammo_factor: 1.0,
            accuracy_distance_factor: 1.0,
            accuracy_distance_power: 1.1,
            accuracy_weapon_value: 1.01,
            accuracy_weapon_factor: 100.0,
            accuracy_sit_factor: 0.25,
            snapshot_accuracy_factor: 2.0,
            autoshot_accuracy_factor: 2.5,
            accuracy_fall_factor: 1.0,
            accuracy_min_scatter: 0.3,
            accuracy_max_scatter: 0.6,
            grenade_max_bounce: 1,
            grenade_throw_factor1: 7.0,
            grenade_throw_factor2: 0.07,
            grenade_throw_factor3: 10.0,
            grenade_throw_factor4: 10.0,
            grenade_accuracy_factor: 90.0,
            grenade_distance_factor: 3.3,
            explosion_damage_base: 70.0,
            damage_fall_off_factor: 10.0,
            blood: 1.0,
        }
    }

    /// Радиус от руки по поставляемым константам при ловкости в середине человеческого диапазона: `(7 - (30 - 10) * 0.07) * 6 / 10 = 3.36`.
    #[test]
    fn the_scatter_radius_matches_the_hand_computed_value() {
        let inv = shipped();
        let radius = scatter_radius(&inv, 30, 6.0);
        assert!((radius - 3.36).abs() < 1e-5, "expected 3.36, got {radius}");
    }

    /// Радиус растёт пропорционально дистанции и убывает с ловкостью; оба члена закреплены отдельно, чтобы мутант, роняющий любой, упал.
    #[test]
    fn the_radius_grows_with_distance_and_falls_with_dexterity() {
        let inv = shipped();
        let near = scatter_radius(&inv, 30, 3.0);
        let far = scatter_radius(&inv, 30, 6.0);
        assert!((far - near * 2.0).abs() < 1e-5, "{far} vs {near}");

        let clumsy = scatter_radius(&inv, 10, 6.0);
        let deft = scatter_radius(&inv, 60, 6.0);
        assert!(deft < clumsy, "{deft} should beat {clumsy}");
    }

    /// Нижний зажим: отрицательная скобка даёт ноль, а не отрицательный радиус. При данных недостижим (ловкость выше 110), поэтому проверяется на нарочно испорченной копии.
    #[test]
    fn a_negative_bracket_clamps_to_zero() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 200, 6.0), 0.0);
        // ...и остаётся нулём, а не становится снова положительным дальше.
        assert_eq!(scatter_radius(&inv, 200, 100.0), 0.0);
    }

    /// Верхний зажим на дистанции, к которой ни один уровень не приближается.
    #[test]
    fn an_enormous_distance_clamps_to_the_ceiling() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 30, 1e12), RADIUS_CEILING);
    }

    /// Нулевая дистанция — нулевой радиус: точка прицела там, где стоишь.
    #[test]
    fn zero_distance_is_zero_radius() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 30, 0.0), 0.0);
    }

    /// Точность по радиусу, посчитанному руками: `ceil(90 / 3.36) = ceil(26.79) = 27`.
    #[test]
    fn accuracy_is_the_factor_over_the_radius_rounded_up() {
        let inv = shipped();
        assert_eq!(throw_accuracy_percent(&inv, 30, 6.0), 27);
    }

    /// Округление ВВЕРХ, не к ближайшему и не усечением: когда радиус делит `90` в значение чуть выше целого, ответ следующее целое.
    #[test]
    fn accuracy_rounds_up_rather_than_truncating() {
        let inv = shipped();
        // (7 - (30-10)*0.07) * 5 / 10 = 2.8; 90 / 2.8 = 32.142..., усечение даёт 32.
        let radius = scatter_radius(&inv, 30, 5.0);
        assert!((radius - 2.8).abs() < 1e-5, "{radius}");
        assert_eq!(throw_accuracy_percent(&inv, 30, 5.0), 33);
    }

    /// Верхний зажим: близкий бросок набрал бы далеко за 100 и режется до 100.
    #[test]
    fn a_close_throw_clamps_at_a_hundred() {
        let inv = shipped();
        assert_eq!(throw_accuracy_percent(&inv, 30, 0.5), ACCURACY_MAX);
    }

    /// Нулевой радиус делит на ноль, `cvttss2si` оригинала делает бесконечность ОТРИЦАТЕЛЬНОЙ, и нижний зажим даёт ноль. Воспроизведено намеренно (модуль).
    #[test]
    fn a_zero_radius_scores_zero() {
        let inv = shipped();
        assert_eq!(scatter_radius(&inv, 30, 0.0), 0.0);
        assert_eq!(throw_accuracy_percent(&inv, 30, 0.0), 0);
        // Та же дыра с другой стороны: скобка, зажатая в ноль.
        assert_eq!(throw_accuracy_percent(&inv, 200, 6.0), 0);
    }

    /// Точность падает с дистанцией и растёт с ловкостью.
    #[test]
    fn accuracy_falls_with_range_and_rises_with_dexterity() {
        let inv = shipped();
        assert!(throw_accuracy_percent(&inv, 30, 8.0) < throw_accuracy_percent(&inv, 30, 4.0));
        assert!(throw_accuracy_percent(&inv, 60, 8.0) > throw_accuracy_percent(&inv, 10, 8.0));
    }

    /// Формула комментария данных (`GAF / distance`) и формула кода (`GAF / radius`) НЕ должны совпасть: если правка когда-нибудь их совпадёт, центральное утверждение модуля неверно, и этот тест говорит это. Тот же сторож у [`super::accuracy`] для стрельбы.
    #[test]
    fn the_accuracy_comment_disagrees_with_the_code() {
        let inv = shipped();
        for dexterity in [10, 30, 60] {
            for distance in [2.0f32, 4.0, 6.0, 8.0] {
                let from_the_comment = (inv.grenade_accuracy_factor / distance).ceil() as i32;
                let from_the_code = throw_accuracy_percent(&inv, dexterity, distance);
                assert_ne!(
                    from_the_comment.clamp(0, ACCURACY_MAX),
                    from_the_code,
                    "dexterity {dexterity}, distance {distance}"
                );
            }
        }
    }

    /// Максимальный бросок руками: `30 / 3.3 = 9.09...`.
    #[test]
    fn the_max_throw_is_strength_over_the_distance_factor() {
        let inv = shipped();
        let reach = max_throw_distance(&inv, 30);
        assert!((reach - 30.0 / 3.3).abs() < 1e-5, "{reach}");
        assert!(max_throw_distance(&inv, 60) > reach);
        assert_eq!(max_throw_distance(&inv, 0), 0.0);
    }

    /// Колонка `range` каждой поставляемой гранаты лежит внутри того, что бросит обычное тело: числа согласованы. Проверка чтения `GDF`, а не утверждение о смысле `range`.
    #[test]
    fn a_typical_body_can_out_throw_every_shipped_grenade_range() {
        let inv = shipped();
        let reach = max_throw_distance(&inv, 30);
        for range in [4.0f32, 5.0, 6.0, 7.0] {
            assert!(range <= reach, "range {range} beyond reach {reach}");
        }
    }

    /// Три слова данных, читаемые `sub_5BC640`, расписаны битовыми образцами из PE. Правка, «причёсывающая» базовый вектор в ось (или наоборот), сделала бы разброс вертикальным, и больше ничто в порте этого не заметит.
    #[test]
    fn the_scatter_constants_are_the_words_the_binary_carries() {
        assert_eq!(SCATTER_BASE, [1.0, 0.0, 0.0]);
        assert_eq!(SCATTER_AXIS, [0.0, 0.0, 1.0]);
        assert_eq!(SCATTER_FULL_TURN.to_bits(), 0x40c9_0fdb);
        // ...и векторы НЕ равны: в этом смысл поворота смещения, вращение вектора вокруг самого себя тождественно.
        assert_ne!(SCATTER_BASE, SCATTER_AXIS);
    }

    /// `1 - p` на обоих концах и посередине. `p` идёт из `throw_accuracy_percent * 0.01f`, так что `0..=1` — весь диапазон.
    #[test]
    fn the_effective_radius_is_the_raw_one_shrunk_by_the_accuracy() {
        let inv = shipped();
        let raw = scatter_radius(&inv, 30, 6.0);
        assert!((raw - 3.36).abs() < 1e-5, "{raw}");
        assert_eq!(effective_scatter_radius(&inv, 30, 6.0, 0.0), raw);
        assert_eq!(effective_scatter_radius(&inv, 30, 6.0, 1.0), 0.0);
        let half = effective_scatter_radius(&inv, 30, 6.0, 0.5);
        assert!((half - raw * 0.5).abs() < 1e-6, "{half} vs {raw}");
        // Точность СЖИМАЕТ, а не растит: лучший бросок не разбрасывается дальше.
        assert!(effective_scatter_radius(&inv, 30, 6.0, 0.9) < half);
    }

    /// Точка посадки по НЕЗАВИСИМОМУ источнику: два розыгрыша с отдельного генератора и замкнутая форма поворота (`2 * angle` вокруг `+Z`, модуль), а не кватернион, который реально крутит модуль.
    #[test]
    fn the_landing_matches_the_closed_form_of_the_rotation() {
        let aim = [10.0_f32, -4.0, 2.5];
        let radius = 3.0_f32;

        // `with_states`, а не `new`: вещественным потоком зерно не управляет, `new` всегда ставит 1 (`crate::logic::rng`). Здесь нужен известный ВЕЩЕСТВЕННЫЙ поток: обе величины разброса тянутся из него.
        let mut sampler = super::super::rng::Lehmer::with_states(1, 1234);
        let magnitude = sampler.next_f32();
        let angle = sampler.next_f32() * SCATTER_FULL_TURN;
        // `sub_4B0950` получает `angle` там, где нужен полуугол, так что поворот вдвое больше.
        let turn = 2.0 * angle;
        let expected = [
            aim[0] + radius * magnitude * turn.cos(),
            aim[1] + radius * magnitude * turn.sin(),
            aim[2],
        ];

        let mut rng = super::super::rng::Lehmer::with_states(1, 1234);
        let landing = scatter_landing(aim, radius, &mut rng);
        for axis in 0..3 {
            assert!(
                (landing[axis] - expected[axis]).abs() < 1e-4,
                "axis {axis}: expected {}, got {}",
                expected[axis],
                landing[axis]
            );
        }

        // Отвергнутая гипотеза: поворот `angle`, не `2 * angle`. На этом зерне они различаются больше допуска, так что реализация с половиной упала бы здесь.
        let single = [
            aim[0] + radius * magnitude * angle.cos(),
            aim[1] + radius * magnitude * angle.sin(),
        ];
        assert!(
            (landing[0] - single[0]).abs() > 1e-3 || (landing[1] - single[1]).abs() > 1e-3,
            "a single-angle turn must not reproduce the landing"
        );
    }

    /// ПОРЯДОК розыгрышей: сначала величина, потом угол. Обмен всё равно даёт точку в круге, и поймает его только этот тест, а он сдвинул бы каждый последующий бросок игры на другое значение.
    #[test]
    fn the_first_draw_is_the_magnitude_and_the_second_is_the_angle() {
        let aim = [0.0_f32, 0.0, 0.0];
        let radius = 4.0_f32;

        let mut sampler = super::super::rng::Lehmer::new(777);
        let first = sampler.next_f32();
        let second = sampler.next_f32();
        // Два розыгрыша должны различаться, иначе тест не отличит порядки.
        assert!((first - second).abs() > 1e-3, "{first} vs {second}");

        let mut rng = super::super::rng::Lehmer::new(777);
        let landing = scatter_landing(aim, radius, &mut rng);
        let miss = (landing[0] * landing[0] + landing[1] * landing[1]).sqrt();

        assert!(
            (miss - radius * first).abs() < 1e-4,
            "the magnitude must come from the FIRST draw: expected {}, got {miss}",
            radius * first
        );
        assert!(
            (miss - radius * second).abs() > 1e-3,
            "the magnitude must NOT come from the second draw"
        );
    }

    /// Нулевой радиус ложится ровно в точку прицела и всё равно тратит оба розыгрыша: у `sub_5BC640` нет короткого замыкания. Порт, пропустивший их, шёл бы на два шага впереди генератора оригинала с первого верного броска.
    #[test]
    fn a_zero_radius_lands_on_aim_and_still_spends_both_draws() {
        let aim = [1.5_f32, -2.5, 3.5];
        let mut rng = super::super::rng::Lehmer::new(42);
        assert_eq!(scatter_landing(aim, 0.0, &mut rng), aim);

        let mut reference = super::super::rng::Lehmer::new(42);
        let _ = reference.next_f32();
        let _ = reference.next_f32();
        assert_eq!(rng.next_f32().to_bits(), reference.next_f32().to_bits());
    }

    /// Распределение равномерно по РАДИУСУ (это даёт `offset * rand()`), так что средний промах `r/2`. Равномерное по ПЛОЩАДИ (то, что даёт `sqrt(rand())` и куда тянется доброжелательная переделка) даёт `2r/3`, и на нём это падает.
    #[test]
    fn the_scatter_is_uniform_in_radius_not_in_area() {
        let aim = [0.0_f32, 0.0, 0.0];
        let radius = 10.0_f32;
        let mut rng = super::super::rng::Lehmer::new(2024);
        let samples = 20_000;
        let mut total = 0.0_f64;
        for _ in 0..samples {
            let landing = scatter_landing(aim, radius, &mut rng);
            total += f64::from((landing[0] * landing[0] + landing[1] * landing[1]).sqrt());
        }
        let mean = total / f64::from(samples);
        assert!(
            (mean - 5.0).abs() < 0.15,
            "uniform-in-radius mean should be ~5.0, got {mean}"
        );
        assert!(
            (mean - 20.0 / 3.0).abs() > 1.0,
            "must NOT be the uniform-in-area mean 6.667, got {mean}"
        );
    }

    // Физика полёта, `sub_40DA40`.

    /// Честный бесконечный пол на z=0 в форме шаг-рейкаста [`flight`]: параметрическое расстояние до плоскости в `direction`-юнитах, нормаль строго вверх, `None` для луча вверх или мимо шага.
    fn floor_trace() -> impl FnMut([f32; 3], [f32; 3], f32) -> Option<([f32; 3], [f32; 3], f32)> {
        |origin, direction, max| {
            if direction[2] >= 0.0 {
                return None;
            }
            let d = -origin[2] / direction[2];
            if d > 0.0 && d <= max {
                Some((
                    [
                        origin[0] + direction[0] * d,
                        origin[1] + direction[1] * d,
                        0.0,
                    ],
                    [0.0, 0.0, 1.0],
                    d,
                ))
            } else {
                None
            }
        }
    }

    /// Честная бесконечная стена x=5, нормаль -x: бьётся летящий в +x.
    fn wall_trace() -> impl FnMut([f32; 3], [f32; 3], f32) -> Option<([f32; 3], [f32; 3], f32)> {
        |origin, direction, max| {
            if direction[0] <= 0.0 {
                return None;
            }
            let d = (5.0 - origin[0]) / direction[0];
            if d > 0.0 && d <= max {
                Some((
                    [
                        5.0,
                        origin[1] + direction[1] * d,
                        origin[2] + direction[2] * d,
                    ],
                    [-1.0, 0.0, 0.0],
                    d,
                ))
            } else {
                None
            }
        }
    }

    /// Прямой бросок над ровным полом: дуга КАСАЕТСЯ земли примерно на длине броска (дальше отскоки, у оригинала до двух при `grenade_max_bounce = 1`).
    #[test]
    fn the_arc_lands_near_the_throw_distance_on_open_ground() {
        let mut trace = floor_trace();
        let from = [0.0, 0.0, 1.5];
        let aim = [8.0, 0.0, 0.0];
        let flight = flight(from, aim, 1, &SHIPPED, &mut trace);
        assert!(flight.bounces >= 1, "ground bounces: {}", flight.bounces);
        // Первый контакт о пол.
        let touch = flight
            .nodes
            .iter()
            .find(|(_, point)| point[2] <= 0.05)
            .map_or(f32::MAX, |(_, point)| {
                (point[0] * point[0] + point[1] * point[1]).sqrt()
            });
        assert!(
            (touch - 8.0).abs() < 1.5,
            "first touch must land near the aimed 8.0, touched at {touch} ({flight:?})"
        );
        assert!(flight.duration > 0.0);
        assert_eq!(flight.nodes.first().copied(), Some((0.0, from)));
        // Пол честный: ни один узел не ушёл под землю.
        for (_, point) in &flight.nodes {
            assert!(point[2] >= -0.1, "below the floor: {point:?}");
        }
    }

    /// Бросок в вертикальную стену: отскок выталкивает точку из стены и возвращает гранату назад, вся полилиния остаётся слева.
    #[test]
    fn a_throw_at_a_wall_bounces_and_stops() {
        let mut trace = wall_trace();
        let flight = flight([0.0, 0.0, 1.0], [9.0, 0.0, 1.0], 1, &SHIPPED, &mut trace);
        assert_eq!(
            flight.bounces, 1,
            "one wall, one bounce: {}",
            flight.bounces
        );
        // После отскока граната НЕ улетела за стену: отражение повело её в -x.
        let crossed = flight.nodes.iter().any(|(_, point)| point[0] < 4.9);
        assert!(crossed, "the bounce must carry the body back: {flight:?}");
        for (_, point) in &flight.nodes {
            assert!(point[0] <= 5.0 + 0.5, "past the wall: {point:?}");
        }
    }

    /// Граница счётчика невключительная (`i > grenade_max_bounce`): при `max_bounce = 0` РОВНО один отскок, после него цикл делает ещё сегмент и рвётся.
    #[test]
    fn the_bounce_count_boundary_is_exclusive() {
        let mut trace = floor_trace();
        let bounded = flight([0.0, 0.0, 1.0], [6.0, 0.0, 0.0], 0, &SHIPPED, &mut trace);
        assert_eq!(bounded.bounces, 1, "{bounded:?}");
        // С потолком в 1 — два (второй отскок разрешён, рвёт следующий прогон).
        let mut trace = floor_trace();
        let two = flight([0.0, 0.0, 1.0], [6.0, 0.0, 0.0], 1, &SHIPPED, &mut trace);
        assert_eq!(two.bounces, 2, "{two:?}");
    }

    /// Вершина дуги выше обеих точек: парабола, а не прямая. Пол на высоте 0, бросок с высоты 1 на высоту 1: средние узлы поднимаются выше 1.0, путь длиннее хорды.
    #[test]
    fn the_arc_apex_rises_above_both_endpoints() {
        let mut trace = floor_trace();
        let from = [0.0, 0.0, 1.0];
        let aim = [6.0, 0.0, 1.0];
        let flight = flight(from, aim, 0, &SHIPPED, &mut trace);
        let apex = flight
            .nodes
            .iter()
            .map(|(_, p)| p[2])
            .fold(f32::MIN, f32::max);
        assert!(apex > 1.0 + 0.1, "apex {apex} must clear the 1.0 endpoints");
        let path: f32 = flight
            .nodes
            .windows(2)
            .map(|w| {
                let d = [
                    w[1].1[0] - w[0].1[0],
                    w[1].1[1] - w[0].1[1],
                    w[1].1[2] - w[0].1[2],
                ];
                (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
            })
            .sum();
        assert!(path > 6.0, "arc path {path} must exceed the chord");
    }

    /// Длительность растёт с дистанцией: `t = dist * 0.125` задаёт начальную скорость, и дальний бросок дольше остаётся в воздухе до остановки.
    #[test]
    fn the_duration_grows_with_distance() {
        let mut near_trace = floor_trace();
        let near = flight(
            [0.0, 0.0, 1.0],
            [3.0, 0.0, 0.0],
            0,
            &SHIPPED,
            &mut near_trace,
        );
        let mut far_trace = floor_trace();
        let distant = flight(
            [0.0, 0.0, 1.0],
            [12.0, 0.0, 0.0],
            0,
            &SHIPPED,
            &mut far_trace,
        );
        assert!(
            distant.duration > near.duration,
            "{:?} vs {:?}",
            near,
            distant
        );
    }

    /// Затухание отскока: отразившийся от стены узел лежит ПО нормали от поверхности (выталкивание `reflect_distance`), полилиния не пробивает стену.
    #[test]
    fn a_bounce_damps_the_velocity_and_pushes_off_the_surface() {
        let mut trace = wall_trace();
        let flight = flight([4.0, 0.0, 2.0], [6.0, 0.0, 2.0], 3, &SHIPPED, &mut trace);
        assert!(flight.bounces >= 1, "{flight:?}");
        // Точка отскока выталкивается влево от стены (нормаль -x, 0.01): узел строго левее 5.
        let bounced = flight.nodes.iter().filter(|(_, p)| p[0] < 5.0).count();
        assert!(bounced >= 1, "no node on the thrown-back side: {flight:?}");
        assert!(flight.landing[0] < 5.0, "landing past the wall: {flight:?}");
    }

    /// Потолок времени: пола в этом трейсере НЕТ, скорость только растёт, цикл рвёт `MAX_FLIGHT_TIME` (`a5 > v56`; последний узел может выйти за 10.0, как у оригинала: проверка в начале итерации).
    #[test]
    fn the_flight_cuts_off_at_the_ten_second_ceiling() {
        let mut miss = |_: [f32; 3], _: [f32; 3], _: f32| None;
        let flight = flight([0.0, 0.0, 5.0], [2.0, 0.0, 5.0], 99, &SHIPPED, &mut miss);
        assert_eq!(flight.bounces, 0);
        assert!(
            (MAX_FLIGHT_TIME - 0.1..MAX_FLIGHT_TIME + 0.5).contains(&flight.duration),
            "duration {} must reach the ceiling",
            flight.duration
        );
    }

    /// Нулевая дистанция: оригинал не пускает её до деления, порт отвечает одним узлом без длительности, детонация ближайшим тиком.
    #[test]
    fn a_zero_distance_flight_is_a_single_zero_duration_node() {
        let mut miss = |_: [f32; 3], _: [f32; 3], _: f32| None;
        let flight = flight([2.0, 2.0, 2.0], [2.0, 2.0, 2.0], 1, &SHIPPED, &mut miss);
        assert_eq!(flight.nodes, vec![(0.0, [2.0, 2.0, 2.0])]);
        assert_eq!(flight.landing, [2.0, 2.0, 2.0]);
        assert_eq!(flight.duration, 0.0);
        assert_eq!(flight.bounces, 0);
    }

    /// Константы `scripts/grenade.txt`: в образе BSS, значения грузит `sub_40D840` из файла; поставляемые слова проверены по данным игры.
    #[test]
    fn the_physics_constants_are_the_grenade_txt_words() {
        assert_eq!(SHIPPED.segment_length.to_bits(), 0x3E80_0000); // 0.25
        assert_eq!(SHIPPED.damping_factor.to_bits(), 0x3F19_999A); // 0.6
        assert_eq!(SHIPPED.minimal_velocity.to_bits(), 0x4000_0000); // 2.0
        assert_eq!(SHIPPED.flytime_factor.to_bits(), 0x3E00_0000); // 0.125
        assert_eq!(SHIPPED.reflect_distance.to_bits(), 0x3C23_D70A); // 0.01
        assert_eq!(MAX_FLIGHT_TIME, 10.0);
    }

    // Чтение `scripts/grenade.txt` ≙ `sub_40D840`; текст снят с данных игры (`Data_unpacked/kdr_scripts/Scripts/grenade.txt`).

    /// Текст поставляемого файла — корень тестов загрузчика: парсер обязан дать ровно [`SHIPPED`].
    const SHIPPED_FILE_TEXT: &str = "segment-length 0.25\ndamping-factor 0.6\nminimal-velocity 2.0\nflytime-factor 0.125\nreflect-distance 0.01\n";

    /// Дефолты — ЗАШИТЫЕ В КОДЕ слова `sub_40D840` (`1048576000 / 1058642330 / 1074161254 / 1040187392 / 1008981770`). `minimal-velocity` = `0x40066666` = **2.1**: единственное расхождение кода с файлом, файл перекрывает.
    #[test]
    fn the_grenade_defaults_are_the_code_words() {
        assert_eq!(DEFAULTS.segment_length.to_bits(), 0x3E80_0000); // 0.25
        assert_eq!(DEFAULTS.damping_factor.to_bits(), 0x3F19_999A); // 0.6
        assert_eq!(DEFAULTS.minimal_velocity.to_bits(), 0x4006_6666); // 2.1, НЕ файловые 2.0
        assert_eq!(DEFAULTS.flytime_factor.to_bits(), 0x3E00_0000); // 0.125
        assert_eq!(DEFAULTS.reflect_distance.to_bits(), 0x3C23_D70A); // 0.01
    }

    /// Поставляемый файл парсится в [`SHIPPED`], включая перекрытие `2.1 → 2.0`.
    #[test]
    fn the_shipped_file_parses_to_the_shipped_physics() {
        assert_eq!(parse_physics(SHIPPED_FILE_TEXT), SHIPPED);
        assert_eq!(DEFAULTS.minimal_velocity, 2.1);
        assert_eq!(parse_physics(SHIPPED_FILE_TEXT).minimal_velocity, 2.0);
    }

    /// Короткий файл: сколько пар прочитано, столько перекрыто, остаток — дефолты `sub_40D840` (чтения после исчерпания падают и значения не трогают).
    #[test]
    fn a_short_file_overrides_only_what_it_read() {
        let parsed = parse_physics("segment-length 0.5\ndamping-factor 0.9\n");
        assert_eq!(parsed.segment_length, 0.5);
        assert_eq!(parsed.damping_factor, 0.9);
        assert_eq!(parsed.minimal_velocity, DEFAULTS.minimal_velocity); // 2.1
        assert_eq!(parsed.flytime_factor, DEFAULTS.flytime_factor);
        assert_eq!(parsed.reflect_distance, DEFAULTS.reflect_distance);
    }

    /// Нечисло там, где `>> float` ждёт значение, ставит failbit: само поле И ВСЕ ПОСЛЕДУЮЩИЕ остаются дефолтными (STLport до C++11 не пишет в value при неудаче).
    #[test]
    fn a_nonnumeric_value_fails_the_stream_and_stops_the_override() {
        let parsed =
            parse_physics("segment-length 0.25\ndamping-factor abc\nminimal-velocity 9.0\n");
        assert_eq!(parsed.segment_length, 0.25); // прочитано ДО сбоя
        assert_eq!(parsed.damping_factor, DEFAULTS.damping_factor);
        assert_eq!(parsed.minimal_velocity, DEFAULTS.minimal_velocity);
        assert_eq!(parsed.flytime_factor, DEFAULTS.flytime_factor);
    }

    /// `sub_40D6D0` — `>> std::string`: ключ читается токеном и ВЫБРАСЫВАЕТСЯ. Файл из голых чисел читается со сдвигом на токен, имена ключей парсер не проверяет: пары (0.4→ключ, 0.8→segment), (1.9→ключ, 0.3→damping), (0.02→ключ, 9.9→minimal)…
    #[test]
    fn the_key_token_is_skipped_so_bare_numbers_read_shifted() {
        let parsed = parse_physics("0.4 0.8 1.9 0.3 0.02 9.9 7.7 8.8 6.6 5.5");
        assert_eq!(parsed.segment_length, 0.8);
        assert_eq!(parsed.damping_factor, 0.3);
        assert_eq!(parsed.minimal_velocity, 9.9);
        assert_eq!(parsed.flytime_factor, 8.8);
        assert_eq!(parsed.reflect_distance, 5.5);
    }

    /// `inf`/`nan` Rust распарсил бы, а `num_get` C++03 нет: конечность часть контракта.
    #[test]
    fn nonfinite_words_fail_like_a_failed_extraction() {
        let parsed = parse_physics("segment-length inf\ndamping-factor 0.9\n");
        assert_eq!(parsed, DEFAULTS);
    }

    /// Нестандартный файл обязан менять ТРАЕКТОРИЮ. Четыре пары кладут `flytime-factor` = 0.5 (вчетверо больше поставляемого 0.125): начальная скорость вчетверо ниже, полёт дольше в воздухе.
    #[test]
    fn a_doctored_file_changes_the_trajectory() {
        let mut shipped_trace = floor_trace();
        let shipped_flight = flight(
            [0.0, 0.0, 1.5],
            [8.0, 0.0, 0.0],
            1,
            &parse_physics(SHIPPED_FILE_TEXT),
            &mut shipped_trace,
        );
        let mut slow_trace = floor_trace();
        let slow_flight = flight(
            [0.0, 0.0, 1.5],
            [8.0, 0.0, 0.0],
            1,
            &parse_physics("a 0.25\nb 0.6\nc 2.0\nd 0.5\n"),
            &mut slow_trace,
        );
        // Файл без имён ложится в те же поля ПО ПОРЯДКУ пар: сначала убедимся в этом.
        let doctored = parse_physics("a 0.25\nb 0.6\nc 2.0\nd 0.5\n");
        assert_eq!(doctored.flytime_factor, 0.5);
        // Длительность растёт (вчетверо меньшая начальная скорость, дольше до порога `minimal-velocity`), но не вчетверо: полёт рвёт порог скорости, не время подлёта.
        assert!(
            slow_flight.duration > shipped_flight.duration * 1.1,
            "shipped {:?} vs doctored {:?}",
            shipped_flight.duration,
            slow_flight.duration
        );
        assert_ne!(slow_flight.landing, shipped_flight.landing);
    }
}
