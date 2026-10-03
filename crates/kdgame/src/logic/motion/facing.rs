//! ЕДИНСТВЕННОЕ место, где порт определяет, что значит скаляр тела `facing`: любой модуль,
//! превращающий facing в направление (или обратно), идёт через три функции ниже, никто не пишет
//! `atan2`/`cos`/`sin` по facing руками и не «компенсирует» у себя.
//!
//! # Инвариант (дизассемблер)
//!
//! `Person+0x170` (float, радианы) хранит не направление взгляда, а повёрнутое на `+pi/2`:
//!
//! ```text
//! stored  = atan2(dy, dx) + pi/2   ==  atan2(dx, -dy)
//! forward = (cos(stored - pi/2), sin(stored - pi/2))
//! world matrix = RotZ(stored)
//! ```
//!
//! Локальная ось модели `-Y` смотрит вперёд, `+X` — влево, `stored` — мировой угол локальной `+X`.
//! Доказательства:
//!
//! * **`sub_449660`**: единственная процедура, ВЫЧИСЛЯЮЩАЯ значение `Person+0x170` (сброс
//!   `sub_436830` пишет `0` в `+368`, копирующий ctor `sub_442200` копирует `*(a2 + 368)` как
//!   есть). Сохраняет `fmod(angle, 2pi)` и отдаёт тот же скаляр `sub_4B6840` (`m11=cos(a)
//!   m12=sin(a) m21=-sin(a) m22=cos(a)`): ЧИСТЫЙ `RotZ(stored)` в
//!   `SetTransform(D3DTRANSFORMSTATE_WORLD)` (`sub_443EA0` -> `sub_491D30`); рендерер берёт
//!   `stored` как есть ([`crate::model::attachment::object_world`], [`crate::level::skin_pass`]);
//! * **`sub_44F260`** (ходьба по сплайну): `0x44F433..0x44F44C`, `dy` отрицается (`xorps xmm4,
//!   [0x682330]`), затем `atan2(y = dx, x = -dy)` = `atan2(dy, dx) + pi/2`; порядок аргументов
//!   `__libm_sse2_atan2` подтверждён на `powf`. Та же форма в `sub_443C20` (руление), `sub_4506D0`,
//!   `sub_527760`;
//! * **`sub_5800B0`**: конус видимости строит вперёд как `(cos(stored - pi/2), sin(stored -
//!   pi/2))`: [`forward`];
//! * **`sub_54A140`**: токенизатор `direction` таблицы спавна, [`facing_degrees_from_clock_hour`].
//!
//! # «Направления в данных нет» — сохранённый facing `0.0`, настоящее направление
//!
//! `sub_54B1D0` (бросок дуги, кормится `sub_54A140`) на ячейке без дуг отвечает `if (*this == v6)
//! return 0.0;`; преобразование ПО ТОКЕНУ уже было; `sub_436830` пишет тот же `0` при сбросе. «Нет
//! данных» — это `0.0` радиан, тело **вдоль `-Y`**, а не метка. Поэтому часы переводятся при
//! РАЗБОРЕ, не после броска: сырой `0` попал бы под `hour == 0 -> 12` в
//! [`facing_degrees_from_clock_hour`], стал двенадцатью часами и повернул бы тело на 180° у каждого
//! перенесённого бойца на каждом переходе уровня
//! ([`crate::logic::spawn_runtime::resolve_direction`], [`crate::logic::squad::land`]). Поворот на
//! месте (привязка `sub_4492B0` менее 5°, интерполяция `sub_443A50` `4.18879 rad/s`) в той же
//! конвенции и пишет через `sub_449660` (единственный писатель): второй конвенции нет, `sub_449660`
//! — её источник.
//!
//! Раньше конвенция была в трёх местах и противоречила себе (спавн `hour * 30`, движение голый
//! `atan2(dy, dx)`, `logic::vision` отбрасывал `-pi/2` `sub_5800B0`): тело ходило боком
//! (`docs/bugs/2026-08-04-walking-sideways.md`). **Преобразование живёт здесь и только здесь.**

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

/// Выстрел сзади? Флаг `from_rear`, на который [`crate::logic::damage::armour_multiplier`] умножает
/// `rear_amplify`.
///
/// Флаг считается не в месте урона: `sub_584D60` (`EntityDamagerImpDetails::EntityDamagerImp`)
/// спрашивает его у ДРАЙВЕРА через слот vtable (`v10 = (*(*(this+52) + 8))(driver, target)`) и
/// передаёт байт в `sub_584750` -> `sub_537790` (`LOBYTE(a4) != 0`). Слот — vtable `0x694B30`
/// `UsualHumanDriver` слот 2 = `sub_584B90` (117 байт, `tools/pe_disasm.py <kdgame.exe> 0x584B90
/// 0x584C05`):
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
/// `cos(f + pi/2)`/`sin(f + pi/2)` = `-`[`forward`]`(f)`, поэтому
///
/// ```text
/// from_rear  <=>  dot(v.xy, forward(f)) > v.z * v.z
/// ```
///
/// Член `v.z^2` оригинала воспроизведён: крутой выстрел должен прийти из-за дальше, чем
/// горизонтальный (при `v.z == 0` вырождается в `dot > 0`). НЕ доказано, что такое `v`: три float
/// по `driver+8`, ctor драйвера не восстановлен (`recon_query grep 694B30` писателя не находит).
/// Допущения порта: `v` — СТРЕЛОК -> ЦЕЛЬ (выстрел туда, куда цель смотрит, попадает в спину;
/// обратное чтение умножало бы выстрелы в лицо) и единичной длины (иначе `v.z^2` утопит скалярное
/// произведение): вызывающие подают нормализованное направление; найдётся иной писатель `driver+8`
/// — чинить ЭТО допущение. Нулевой `shot_direction` даёт `false` (как [`facing_from_heading`]).
#[must_use]
pub fn is_from_rear(target_facing: f32, shot_direction: Vec3) -> bool {
    let forward = forward(target_facing);
    shot_direction.truncate().dot(forward) > shot_direction.z * shot_direction.z
}

/// Час циферблата `direction` таблицы спавна → сохранённый facing в ГРАДУСАХ: `sub_54A140` (при
/// ТОКЕНИЗАЦИИ):
///
/// ```c
/// v4 = C; if (C > 12) v4 = C % 12; if (v4 == 0) v4 = 12;
/// *out = -((30 * (v4 + 6)) * 3.1415927 * 0.0055555557);   // 0.0055555557 == 1/180
/// ```
///
/// `facing_degrees = -(h + 6) * 30`, СЫРЫМ (без свёртки: час 1 → `-210`, 3 → `-270`, 12 → `-540`;
/// потребители отдают угол в `cos`/`sin`/`RotZ`, `fmod` в `sub_449660` позже). По модулю оборота
/// это циферблат в МИРОВОМ пространстве: 12 — `+Y`, 3 — `+X`, 6 — `-Y`, 9 — `-X`, по часовой.
/// Оригинал считает в РАДИАНАХ, функция — в ГРАДУСАХ (единица `facing_degrees` ниже). **Не `h *
/// 30`** (так было до `docs/bugs/2026-08-04-walking-sideways.md`: зеркало, верное только при `h ==
/// 3` и `9`).
///
/// # Откуда зовут
///
/// Оригинал переводит число при токенизации `sub_54A140`, до того как `sub_54B1D0` собирает дуги: к
/// моменту «направления нет» значение уже сохранённый угол. Порт так же:
/// [`crate::logic::spawn_runtime::parse_direction_arcs`] зовёт функцию на каждом конце; бросок
/// дуги, сентинел пустой ячейки и [`crate::logic::spawn_runtime::PlacedCharacter::facing_degrees`]
/// — в сохранённых градусах. **Нельзя звать функцию на значении, которое уже прошло через неё**
/// (раньше перевод стоял после броска, охрана `hour == 0 -> 12` читала сентинел `0` как двенадцать
/// часов). Перевод по концам ничего не стоит: отображение аффинно, бросок даёт тот же угол на том
/// же потоке ГПСЧ (`converting_before_the_roll_matches_converting_after_it` в `spawn_runtime`).
/// Охраны `> 12` / `== 0` — оригинала, нужны модифицированной таблице: во всех 1377 концах
/// `direction` 31 `Scripts/Spawn/*.txt` значение в `1..=12`, пустых ячеек нет
/// (`tests/logic_spawn.rs`
/// `every_shipped_direction_cell_is_a_nonempty_clock_face_inside_one_to_twelve`).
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
