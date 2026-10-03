//! ЕДИНСТВЕННОЕ место, где порт определяет, что значит скаляр тела `facing`. Любой модуль, превращающий facing в направление (или обратно), идёт через три функции ниже: никто не пишет `atan2`/`cos`/`sin` по facing руками и не «компенсирует» несовпадение у себя.
//!
//! # Инвариант (дизассемблер, не вывод)
//!
//! `Person+0x170` (float, радианы) НЕ хранит направление взгляда тела: оно повёрнуто на `+pi/2` (против часовой):
//!
//! ```text
//! stored  = atan2(dy, dx) + pi/2   ==  atan2(dx, -dy)
//! forward = (cos(stored - pi/2), sin(stored - pi/2))
//! world matrix = RotZ(stored)
//! ```
//!
//! То есть локальная ось модели `-Y` смотрит вперёд, локальная `+X` — влево от тела, и `stored` — мировой угол этой локальной `+X`. Что доказывает каждую половину:
//!
//! * **`sub_449660`**: единственная процедура оригинала, которая ВЫЧИСЛЯЕТ значение для `Person+0x170`. Две другие трогают поле и конвенцию внести не могут: сброс `sub_436830` пишет литерал `0` в `+368` рядом с другими очистками, копирующий конструктор `sub_442200` копирует `*(a2 + 368)` как есть.
//!   Только `sub_449660` превращает угол в то, что держит поле: сохраняет `fmod(angle, 2pi)` и отдаёт тот же скаляр `sub_4B6840`, строящей `m11=cos(a) m12=sin(a) m21=-sin(a) m22=cos(a)`, ЧИСТЫЙ `RotZ(stored)` без `+-pi/2`, смены осей и лишнего минуса;
//!   матрица идёт прямо в `SetTransform(D3DTRANSFORMSTATE_WORLD)` (`sub_443EA0` -> `sub_491D30`). Рендерер потребляет `stored` как есть, как уже делают [`crate::model::attachment::object_world`] и [`crate::level::skin_pass`];
//! * **`sub_44F260`**: что ПИШЕТСЯ при ходьбе по сплайну: берёт сплайн в `s-0.5` и `s`, считает `dx`/`dy`, затем **отрицает `dy`** (`xorps xmm4, [0x682330]`, четыре `-0.0`) и зовёт `atan2(y = dx, x = -dy)`, то есть `atan2(dy, dx) + pi/2`. Снято с инструкций `0x44F433..0x44F44C`;
//!   порядок аргументов `__libm_sse2_atan2` подтверждён независимо на `powf`. Та же форма `atan2(dx, -dy)` в `sub_443C20` (руление при ходьбе), `sub_4506D0` и `sub_527760` («угол между facing и вектором»);
//! * **`sub_5800B0`**: конус видимости строит вектор вперёд как `(cos(stored - pi/2), sin(stored - pi/2))`, то есть СНИМАЕТ `+pi/2` перед сравнением с мировой дельтой; [`forward`] — ровно это;
//! * **`sub_54A140`**: токенизатор `direction` таблицы спавна, [`facing_degrees_from_clock_hour`].
//!
//! # «Направления в данных нет» — это сохранённый facing `0.0`, и это настоящее направление
//!
//! `sub_54B1D0`, бросок дуги, которым кормит `sub_54A140`, на ячейку `direction`, не давшую ни одной дуги, отвечает литералом `if (*this == v6) return 0.0;`, и к этому моменту преобразование ПО ТОКЕНУ уже произошло выше. `sub_436830` пишет тот же `0` при сбросе тела.
//! «Нет данных о направлении» — это сохранённые `0.0` радиан, тело, **смотрящее вдоль `-Y`**, а не метка «не задано», которую что-то ниже может переистолковать. Поэтому перевод часов в градусы принадлежит ВРЕМЕНИ РАЗБОРА, а не после броска: сырой час `0` встретил бы
//! охрану `hour == 0 -> 12` в [`facing_degrees_from_clock_hour`], вышел бы двенадцатью часами и повернул тело вдоль `+Y`, ровно на 180 градусов не туда, у каждого перенесённого бойца отряда на каждом переходе уровня ([`crate::logic::spawn_runtime::resolve_direction`], [`crate::logic::squad::land`]).
//! Поворот на месте (привязка `sub_4492B0` при менее 5 градусах, интерполяция `sub_443A50` `4.18879 rad/s`) целиком в ТОЙ ЖЕ конвенции и пишет через `sub_449660`: второй конвенции в оригинале нет, и здесь быть не должно.
//!
//! # Зачем модуль
//!
//! Раньше конвенция была заявлена в трёх местах и противоречила себе: путь спавна хранил `hour * 30` градусов, путь движения голый `atan2(dy, dx)`, а `logic::vision` нарочно отбрасывал `-pi/2` `sub_5800B0`, подгоняя конус к телу, само повёрнутое неверно: тело ходило боком
//! (`docs/bugs/2026-08-04-walking-sideways.md`). Покомпонентная компенсация и позволила этому дожить до плейтеста: **преобразование живёт здесь и только здесь.**

use glam::{Vec2, Vec3};
use std::f32::consts::FRAC_PI_2;

/// Градусов на час циферблата `sub_54A140` ([`facing_degrees_from_clock_hour`]).
const CLOCK_HOUR_DEGREES: f32 = 30.0;

/// Собственное смещение циферблата, в часах: `sub_54A140` переводит час `h` как `-(h + 6) * 30` градусов, то есть шесть часов (180 градусов) после сырого часа, с отрицанием.
const CLOCK_HOUR_OFFSET: f32 = 6.0;

/// Сохранённый facing (док модуля) тела, идущего по `delta`: `atan2(dx, -dy)`, то есть `atan2(dy, dx) + pi/2`, ровно то, что `sub_44F260` считает по двум точкам сплайна. `delta` — мировой шаг XY: важно только направление, длина игнорируется.
///
/// **Нулевая `delta` не отвечаема, и функция не делает вид.** `Vec2::ZERO` даёт `atan2(0.0, -0.0)` = `pi` (измерено): тело, смотрящее вдоль `+X`, бессмысленное, а не просто произвольное, а `Vec2::new(0.0, -0.0)` дал бы `0.0`. Контракт: **вызывающий, способный
/// дать вырожденную дельту, проверяет её ДО вызова и сохраняет прежний facing.** Модуль этого не навязать, поэтому единственный вызывающий, который может попасть в этот случай, так и делает: `heading_towards` у [`crate::logic::movement::MovingBody`] возвращает текущий facing, когда шаг короче его эпсилон.
#[must_use]
pub fn facing_from_heading(delta: Vec2) -> f32 {
    delta.x.atan2(-delta.y)
}

/// Мировое направление, куда смотрит тело с этим сохранённым `facing`: собственные `(cos(facing - pi/2), sin(facing - pi/2))` из `sub_5800B0`, точная обратная к [`facing_from_heading`].
#[must_use]
pub fn forward(facing: f32) -> Vec2 {
    let heading = heading_of(facing);
    Vec2::new(heading.cos(), heading.sin())
}

/// Обычный `atan2`-курс (`0` = `+X`, растёт к `+Y`), которому соответствует сохранённый `facing`: `facing - pi/2`. Не нормализуется в диапазон: каждый потребитель отдаёт его `cos`/`sin`, которым это безразлично.
#[must_use]
pub fn heading_of(facing: f32) -> f32 {
    facing - FRAC_PI_2
}

/// Выстрел сзади? Флаг `from_rear`, на который [`super::damage::armour_multiplier`] умножает `rear_amplify`.
///
/// **Доказано дизассемблером.** Флаг не считается в месте урона: `sub_584D60` (`EntityDamagerImpDetails::EntityDamagerImp`) спрашивает его у своего ДРАЙВЕРА урона через слот vtable (`v10 = (*(*(this+52) + 8))(driver, target)`), передаёт байт в `sub_584750`,
/// та отдаёт `sub_537790` как аргумент, который та читает как `LOBYTE(a4) != 0`. Слот — vtable `0x694B30` `EntityDamagerImpDetails::UsualHumanDriver` слот 2 = `sub_584B90`, чьи 117 байт дизассемблируются (`tools/pe_disasm.py <kdgame.exe> 0x584B90 0x584C05`) в:
///
/// ```text
/// call 0x5164e0 / call 0x5466c0   ; f = the TARGET's own stored facing
/// fstp  [ebp+8]
/// addss xmm0, [0x689a2c]          ; f += 1.5707963  (pi/2, bytes da 0f c9 3f)
/// call 0x63fcda -> [ebp-4]        ; cosf(f + pi/2)   (callgraph.tsv: __libm_sse2_cosf)
/// call 0x63fce0 -> xmm0           ; sinf(f + pi/2)   (callgraph.tsv: __libm_sse2_sinf)
/// mulss xmm1, [esi+0x0C] * sinf
/// mulss xmm0, [esi+0x08] * cosf
/// addss xmm1, xmm0
/// movss xmm0, [esi+0x10] / mulss xmm0, xmm0   ; + v.z * v.z   -- squared, not scaled
/// addss xmm1, xmm0
/// xorps xmm0, xmm0 / comiss xmm0, xmm1 / seta al              ; return 0.0 > sum
/// ```
///
/// `cos(f + pi/2)`/`sin(f + pi/2)` ровно `-`[`forward`]`(f)` (инвариант: [`forward`] — `cos/sin` от `f - pi/2`), поэтому сумма `-dot(v.xy, forward(f)) + v.z^2`, и предикат
///
/// ```text
/// from_rear  <=>  dot(v.xy, forward(f)) > v.z * v.z
/// ```
///
/// Член `v.z^2` — оригинала, воспроизведён, а не выброшен: крутой выстрел должен прийти из-за дальше, чем горизонтальный, и «чистый» тест полуплоскости 90 градусов это молча потерял бы; при горизонтальном выстреле (`v.z == 0`) он вырождается в `dot > 0`, потому и невидим на ровной земле.
///
/// НЕ доказано, что такое `v`: три float по `driver+8`, конструктор драйвера не восстановлен (`recon_query grep 694B30` писателя не находит; vtable пишет thunk или данные). Два чтения — собственные порта:
/// * Направление, не позиция: `v` указывает СТРЕЛОК -> ЦЕЛЬ: предикат срабатывает, когда `v` согласуется с тем, куда цель СМОТРИТ, а выстрел, летящий туда же, куда смотрит цель, попадает ей в спину. Обратное чтение применяло бы `rear_amplify` к выстрелам в лицо;
/// * Единичная длина: член `v.z^2` осмыслен только против нормализованного `v`; на ненормализованной мировой дельте (десятки единиц) он утопил бы скалярное произведение, и ни один выстрел не был бы задним. Вызывающие подают нормализованное направление. Найдётся писатель `driver+8` с чем-то иным, чинить придётся ЭТО допущение; сам предикат на уровне инструкций стоит.
///
/// Нулевой `shot_direction` отвечает `false` (`0.0 > 0.0` ложно): тот же контракт «вырожденная дельта не направление», что у [`facing_from_heading`].
#[must_use]
pub fn is_from_rear(target_facing: f32, shot_direction: Vec3) -> bool {
    let forward = forward(target_facing);
    shot_direction.truncate().dot(forward) > shot_direction.z * shot_direction.z
}

/// Час циферблата `direction` таблицы спавна, превращённый в сохранённый facing в ГРАДУСАХ: `sub_54A140`, которая переводит число при ТОКЕНИЗАЦИИ:
///
/// ```c
/// v4 = C; if (C > 12) v4 = C % 12; if (v4 == 0) v4 = 12;
/// *out = -((30 * (v4 + 6)) * 3.1415927 * 0.0055555557);   // 0.0055555557 == 1/180
/// ```
///
/// то есть `facing_degrees = -(h + 6) * 30`, отдаётся СЫРЫМ, без сворачивания: час 1 даёт `-210`, 3 даёт `-270`, 12 даёт `-540`. Сворачивать в `0..360` незачем: потребители отдают угол `cos`/`sin` (или `RotZ`), оригинал здесь тоже не заворачивает (`fmod` в `sub_449660` позже, на сеттере),
/// а неразвёрнутое значение позволяет тесту закрепить литеральную арифметику. По модулю оборота это обычный циферблат в МИРОВОМ пространстве: `-540 == 180` смотрит вдоль `+Y` (12 часов), `-270 == 90` вдоль `+X` (3 часа), час 6 вдоль `-Y`, час 9 вдоль `-X`; двенадцать — `+Y`, стрелка идёт по часовой.
/// Оригинал считает здесь в РАДИАНАХ (умножает на `pi / 180` на месте), функция возвращает ГРАДУСЫ, единицу всех полей `facing_degrees` ниже по течению. **Это не `h * 30`**, чем порт был до `docs/bugs/2026-08-04-walking-sideways.md`: они различаются на `60h + 180`, зеркалом, совпадающим с оригиналом только при `h == 3` и `h == 9`.
///
/// # Откуда зовут, важно не меньше, чем что считает
///
/// Оригинал переводит каждое число, пока `sub_54A140` его ТОКЕНИЗИРУЕТ, до того как `sub_54B1D0` собирает дуги и бросает внутри одной, так что к моменту любой ветки «направления в данных нет» значение уже сохранённый угол (сентинел из дока модуля).
/// Порт так же: [`crate::logic::spawn_runtime::parse_direction_arcs`] зовёт функцию на каждом считанном конце, и бросок дуги, сентинел пустой ячейки и [`crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`] с этого момента в сохранённых градусах. **Нельзя звать функцию на значении, которое уже через неё прошло.**
/// Раньше делали наоборот (сырые часы донизу, перевод на трёх местах спавна `level::scene` после броска): охрана `hour == 0 -> 12` оказалась НИЖЕ сентинела пустой ячейки (тот сам `0`) и читала «нет данных» как двенадцать часов, на 180 градусов не туда у каждого перенесённого бойца.
/// Перевод по концам ничего не стоит: отображение аффинно по `h`, бросок внутри переведённой дуги даёт тот же угол на том же потоке ГПСЧ (закреплено `converting_before_the_roll_matches_converting_after_it` в `spawn_runtime`).
///
/// Охраны `> 12` / `== 0` ниже — оригинала, в его порядке, по концам, как он их применяет. Таблицам данных они не нужны: все 1377 концов `direction` в 31 `Scripts/Spawn/*.txt` внутри `1..=12`, и ни одна из 725 строк не оставляет ячейку пустой (измерено, гейт `tests/logic_spawn.rs`
/// `every_shipped_direction_cell_is_a_nonempty_clock_face_inside_one_to_twelve`); они нужны, чтобы модифицированная таблица не ушла в неотображённый угол.
#[must_use]
pub fn facing_degrees_from_clock_hour(hour: f32) -> f32 {
    let mut hour = hour;
    if hour > 12.0 {
        hour %= 12.0;
    }
    if hour == 0.0 {
        hour = 12.0;
    }
    -(hour + CLOCK_HOUR_OFFSET) * CLOCK_HOUR_DEGREES
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{PI, TAU};

    /// `a` и `b` называют одно направление на окружности.
    fn same_angle(a: f32, b: f32) -> bool {
        let mut delta = (a - b) % TAU;
        if delta > PI {
            delta -= TAU;
        }
        if delta < -PI {
            delta += TAU;
        }
        delta.abs() < 1.0e-4
    }

    fn assert_forward(facing_degrees: f32, expected: Vec2, what: &str) {
        let got = forward(facing_degrees.to_radians());
        assert!(
            (got - expected).length() < 1.0e-5,
            "{what}: stored facing {facing_degrees} deg must look along {expected:?}, got {got:?}"
        );
    }

    /// Сам циферблат с `sub_54A140` через инвариант из дока модуля: 12 часов — `+Y`, стрелка идёт ПО ЧАСОВОЙ. Мутация формулы в прежнее `hour * 30` ломает 12 и 6 (совпадает лишь при 3 и 9, поэтому дефект жил долго): закреплены все четыре четверти.
    #[test]
    fn the_clock_dial_puts_twelve_at_plus_y_and_sweeps_clockwise() {
        assert_forward(
            facing_degrees_from_clock_hour(12.0),
            Vec2::new(0.0, 1.0),
            "12 o'clock",
        );
        assert_forward(
            facing_degrees_from_clock_hour(3.0),
            Vec2::new(1.0, 0.0),
            "3 o'clock",
        );
        assert_forward(
            facing_degrees_from_clock_hour(6.0),
            Vec2::new(0.0, -1.0),
            "6 o'clock",
        );
        assert_forward(
            facing_degrees_from_clock_hour(9.0),
            Vec2::new(-1.0, 0.0),
            "9 o'clock",
        );
    }

    /// Литеральная арифметика `sub_54A140`, независимо от геометрического чтения: мутация знака или потеря `+6` будет поймана, даже если кто-то «починит» [`forward`] под неё.
    #[test]
    fn clock_hour_is_minus_hour_plus_six_times_thirty_degrees() {
        assert!((facing_degrees_from_clock_hour(1.0) - -210.0).abs() < 1.0e-4);
        assert!((facing_degrees_from_clock_hour(12.0) - -540.0).abs() < 1.0e-4);
        assert!(
            (facing_degrees_from_clock_hour(3.0) - -270.0).abs() < 1.0e-4,
            "3 o'clock is -270 deg == +90 deg, the one place the old `hour * 30` agreed"
        );
    }

    /// Две охраны `sub_54A140` в её порядке. Данными не задействованы (все 1377 концов `1..=12`, пустых ячеек нет, `tests/logic_spawn.rs`); закрепляется путь модифицированной таблицы. Час `0` НЕ способ сказать «нет направления»: оно — сохранённый facing `0.0` и до этой функции не доходит (сентинел в доке модуля).
    #[test]
    fn hours_above_twelve_wrap_and_zero_reads_as_twelve() {
        assert!(
            (facing_degrees_from_clock_hour(0.0) - facing_degrees_from_clock_hour(12.0)).abs()
                < 1.0e-4
        );
        assert!(
            (facing_degrees_from_clock_hour(15.0) - facing_degrees_from_clock_hour(3.0)).abs()
                < 1.0e-4
        );
        assert!(
            (facing_degrees_from_clock_hour(24.0) - facing_degrees_from_clock_hour(12.0)).abs()
                < 1.0e-4,
            "24 wraps to 0, which then reads as 12"
        );
    }

    /// Сам инвариант: сохранённое = курс + 90 градусов, тело, идущее вдоль `+X`, хранит `pi/2`. Ловит прежнее `delta.y.atan2(delta.x)` (хранило `0`).
    #[test]
    fn a_step_along_plus_x_stores_ninety_degrees() {
        let stored = facing_from_heading(Vec2::new(1.0, 0.0));
        assert!(
            same_angle(stored, FRAC_PI_2),
            "walking +X must store pi/2, got {stored}"
        );
        assert_forward(stored.to_degrees(), Vec2::new(1.0, 0.0), "walking +X");
    }

    /// Остальные три четверти, чтобы мутация ЗНАКА сдвига (`-pi/2` вместо `+pi/2`, не совпадающая ни в одной) не прошла на одном образце.
    #[test]
    fn every_axis_step_stores_its_heading_plus_ninety_degrees() {
        for (delta, heading_degrees) in [
            (Vec2::new(1.0, 0.0), 0.0f32),
            (Vec2::new(0.0, 1.0), 90.0),
            (Vec2::new(-1.0, 0.0), 180.0),
            (Vec2::new(0.0, -1.0), 270.0),
        ] {
            let stored = facing_from_heading(delta);
            assert!(
                same_angle(stored, (heading_degrees + 90.0).to_radians()),
                "step {delta:?} (heading {heading_degrees} deg) must store {} deg, got {} deg",
                heading_degrees + 90.0,
                stored.to_degrees()
            );
        }
    }

    /// [`forward`] и [`facing_from_heading`] точные обратные: потребитель может брать любую, не думая, в какую сторону `pi/2`.
    #[test]
    fn forward_and_facing_from_heading_round_trip() {
        let mut degrees = -720.0f32;
        while degrees <= 720.0 {
            let facing = degrees.to_radians();
            let round_tripped = facing_from_heading(forward(facing));
            assert!(
                same_angle(facing, round_tripped),
                "{degrees} deg round-tripped to {} deg",
                round_tripped.to_degrees()
            );
            degrees += 7.5;
        }
    }

    /// `heading_of` — скалярная половина [`forward`], закреплена против ЛИТЕРАЛЬНЫХ курсов, а не против [`forward`]: проверка `same_angle(heading_of(f), forward(f).y.atan2(forward(f).x))` — тавтология ([`forward`] ОПРЕДЕЛЕНА как `(cos, sin)` от `heading_of`), и мутация `heading_of` в `facing + FRAC_PI_2` оставляла её зелёной.
    /// Литералы же нет: сохранённый facing `0` смотрит вдоль `-Y`, курс `-90`, и смена знака даёт `+90`.
    #[test]
    fn heading_of_is_a_quarter_turn_behind_the_stored_facing() {
        for (facing_degrees, heading_degrees) in [
            (0.0f32, -90.0f32),
            (90.0, 0.0),
            (180.0, 90.0),
            (270.0, 180.0),
            (-540.0, 90.0),
            (-210.0, -300.0),
        ] {
            let facing = facing_degrees.to_radians();
            assert!(
                same_angle(heading_of(facing), heading_degrees.to_radians()),
                "stored {facing_degrees} deg must have heading {heading_degrees} deg, got {} deg",
                heading_of(facing).to_degrees()
            );
            // ...и `forward` действительно `(cos, sin)` этого литерального курса: две половины конвенции не разойдутся, не сработав один из двух asserts.
            let expected = Vec2::new(
                heading_degrees.to_radians().cos(),
                heading_degrees.to_radians().sin(),
            );
            assert!(
                (forward(facing) - expected).length() < 1.0e-5,
                "stored {facing_degrees} deg must look along {expected:?}, got {:?}",
                forward(facing)
            );
        }
    }

    /// Сентинел «направления в данных нет» на уровне контракта модуля: сохранённый facing `0.0` смотрит вдоль `-Y` и есть настоящее направление, а не метка «не задано». На это значение опираются `crate::logic::spawn_runtime` и `crate::logic::squad`.
    #[test]
    fn the_stored_zero_facing_looks_along_minus_y() {
        assert_forward(0.0, Vec2::new(0.0, -1.0), "the no-data sentinel");
        assert!(
            (facing_degrees_from_clock_hour(0.0) - 0.0).abs() > 1.0,
            "a raw clock hour of 0 is NOT the sentinel -- it reads as twelve o'clock ({}), which \
             is exactly the 180-degree confusion this module exists to prevent",
            facing_degrees_from_clock_hour(0.0)
        );
    }

    /// [`is_from_rear`] на сентинеле, чей forward — `-Y` (закреплено тестом выше независимо). Выстрел вдоль `-Y` настигает тело сзади, тот же вдоль `+Y` идёт в лицо. Проверены оба знака: мутация, отбросившая `- pi/2` (или добавившая дважды), переворачивает ровно один, а тест «где-то rear истинно» пропустил бы предикат, называющий задним ЛЮБОЕ направление.
    #[test]
    fn a_shot_travelling_the_way_the_target_looks_is_from_behind_it() {
        assert!(
            is_from_rear(0.0, Vec3::new(0.0, -1.0, 0.0)),
            "the sentinel body looks along -Y, so a shot flying along -Y hits its back"
        );
        assert!(
            !is_from_rear(0.0, Vec3::new(0.0, 1.0, 0.0)),
            "the same body shot from in front, flying along +Y"
        );
        // Двенадцать часов смотрят вдоль +Y (отдельно закреплено), вся пара меняется: ловит предикат, игнорирующий `target_facing`.
        let noon = facing_degrees_from_clock_hour(12.0).to_radians();
        assert!(is_from_rear(noon, Vec3::new(0.0, 1.0, 0.0)));
        assert!(!is_from_rear(noon, Vec3::new(0.0, -1.0, 0.0)));
    }

    /// Граница `sub_584B90`: сравнение `dot > z*z` СТРОГОЕ, выстрел ровно на линии НЕ сзади. Значения точные в двоичной плавающей запятой, ничья настоящая, а не ошибка округления.
    #[test]
    fn the_rear_test_is_strict_and_a_perpendicular_shot_is_not_rear() {
        // Перпендикулярно -Y сентинела: dot == 0, z == 0, `0 > 0` ложно.
        assert!(!is_from_rear(0.0, Vec3::new(1.0, 0.0, 0.0)));
        // dot == 0.25 точно, z*z == 0.25 точно: ничья.
        assert!(!is_from_rear(0.0, Vec3::new(0.0, -0.25, 0.5)));
        // Шаг за неё при том же z.
        assert!(is_from_rear(0.0, Vec3::new(0.0, -0.26, 0.5)));
    }

    /// Член `+ v.z * v.z` `sub_584B90` отдельно: два ЕДИНИЧНЫХ направления, оба горизонтально позади цели и различающихся лишь крутизной. Пологое сзади, крутое нет: порт без члена (полуплоскость `dot > 0`) назвал бы задними оба и упал на втором assert.
    #[test]
    fn a_steep_enough_shot_stops_counting_as_rear_even_from_directly_behind() {
        let shallow = Vec3::new(0.0, -0.8, 0.6); // dot 0.8 > z*z 0.36
        let steep = Vec3::new(0.0, -0.6, 0.8); // dot 0.6 < z*z 0.64
        assert!(
            (shallow.length() - 1.0).abs() < 1.0e-6,
            "must be a unit direction"
        );
        assert!(
            (steep.length() - 1.0).abs() < 1.0e-6,
            "must be a unit direction"
        );
        assert!(is_from_rear(0.0, shallow));
        assert!(
            !is_from_rear(0.0, steep),
            "the z^2 term outweighs the dot product here -- this is the original's own quirk, not \
             a rounding artefact"
        );
    }
}
