//! Вероятность попадания выстрела: `sub_527930`, расчёт точности оригинала.
//!
//! `sub_527930` числилась «одним из семи читателей поля стойки», но на деле это ВЕСЬ расчёт точности; чтение стойки — одна из его ветвей-модификаторов (разведка `0x527930`). Каждая его константа идёт из `Scripts/pol/unit_inv.txt` и типизирована на [`UnitInv`].
//!
//! # Комментарий в данных и код РАСХОДЯТСЯ: порт следует коду
//!
//! Третья колонка `unit_inv.txt` документирует формулу, и она неверна в одной скобке:
//!
//! ```text
//! comment:  ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP) * (AWV - weapon_accuracy/AWF)
//! code:     ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP  *  (AWV - weapon_accuracy/AWF))
//! ```
//!
//! Регистры (`0x527BB4`..`0x527BD1`): `xmm0` становится `AAF*fall_off*(dist*ADF)^ADP`, затем `xmm0 *= (AWV - weapon_accuracy/AWF)`, и только ПОТОМ `xmm1` перезагружается из `[ebp+0x10]` (там `AUF*unit_accuracy`, сохранено по `0x527B89`) и произведение вычитается из него,
//! до единственного умножения на `ACF`. Скобка второй раз ничего не умножает. Различие не косметика: при `basic_accuracy` `70` член оружия `1.01 - 0.70 = 0.31`, и чтение комментария ужало бы СОБСТВЕННУЮ точность стрелка до трети. Код означает, что более точное оружие
//! **гасит штраф дальности**, на вклад самого стрелка не влияя.
//!
//! # Hex-Rays соврал и здесь (пятый раз на этом бинаре)
//!
//! Декомпилятор печатает вызов степени как `powf(a2, v32[0])` в `sub_527930`, приписывая показатель переиспользованному слоту стека; дизассемблер грузит его прямо из глобала `accuracy_distance_power` за инструкцию до вызова. Порт по псевдокоду возводил бы дистанцию в мусор из слота,
//! и ошибка была бы невидима: неверная точность на любой дальности без краха.
//!
//! # Конусный гейт: ИЗМЕРЕН
//!
//! `accuracy_min_scatter`/`accuracy_max_scatter` НЕ проценты: они сравниваются с **радиусом конуса**, углом разброса самого оружия в градусах по `[info+0x98]`, превращённым в радиус на дальности цели:
//!
//! ```text
//! cone_radius = distance_2d * tan(angle * pi / 180)
//! ```
//!
//! (`0x527985`..`0x52799D`: угол умножается на `1/180` по VA `0x68A240` и на `pi` по VA `0x684A00`, затем `__libm_sse2_tanf`, импорт через IAT, не функция бинаря.) [`cone_radius`] — это.
//! Что делают два порога, ИСПОЛНЕНО эмуляторным оракулом по байтам оригинала на сетке углов и дальностей (`crates/kdgame/oracle/EMULATOR-ORACLE.md`, `oracle/gold/shot_cone_gate.tsv`); весь хвост — [`shot_accuracy`]:
//!
//! * `cone_radius < min_scatter`: цель глубоко внутри конуса, **`100` сразу**; формулу оригинал даже не считает (возврат по `0x5279F7`);
//! * `cone_radius < max_scatter`: формула считается НЕ на настоящей дальности, а на [`aim_range_after_cone`], результат смешивается к `100`: `clamped + (100 - clamped) * (1 - (cone_radius - min) / (max - min))`; на внутреннем пороге `100`, на внешнем ровно формула;
//! * иначе формула на настоящей дальности, зажатая.
//!
//! # Откуда пороги гаранта (и почему НЕ 0.2/0.45)
//!
//! «Расхождение 0.2/0.45 против 0.3/0.6» разрешается в пользу ФАЙЛА:
//!
//! * `.data`-инициализаторы образа: `0x703F40 = 0.2` (`cd cc 4c 3e`), `0x703F44 = 0.45` (`66 66 e6 3e`), прочитано из PE [ДИЗ]; это ДО-ЗАГРУЗОЧНЫЕ значения;
//! * загрузчик конфига `sub_531020` ПЕРЕЗАПИСЫВАЕТ оба глобала из `unit_inv.txt` (`accuracy_min_scatter` → `0x703F40`, `accuracy_max_scatter` → `0x703F44`, [ПСК sub_531020, ветки разобраны]), и обе поставки несут `0.3`/`0.6`: сток «Власть Закона: Перехват»
//!   (`Scripts/pol/unit_inv.txt`) и КДР-ремастер (`Data_unpacked/kdr_scripts/Scripts/pol/unit_inv.txt`) [ДАН]. Живой оригинал всегда считает по `0.3/0.6`; `0.2/0.45` мертвы, а смена порогов на `.data`-дефолты была бы РАСХОЖДЕНИЕМ;
//! * эмуляторный голден `oracle/gold/shot_cone_gate.tsv` проходит с файловыми `0.3/0.6`.
//!
//! Остальные константы формулы в образе: `0x703EE4` = `0.25` (сидя), `0x703EE8` = `2.0` (snapshot-делитель), `0x703EEC` = `2.5` (autoshot-делитель); все три тоже перезаписываются загрузчиком из одноимённых ключей.
//!
//! Зажим настоящий: хвост кладёт процент в `0..=100` **до** усечения (`0x527C94`..`0x527CAC`). [`percent_as_int`] один НЕ зажимает: голый `cvttss2si`, на `-3.9` отвечает `-3`, чего оригинал не даёт; вызывающему нужен [`shot_accuracy`].
//! Обе половины хвоста найдены оракулом, РАСХОДИВШИМСЯ с первой попыткой, а не чтением: зажим проявился 1541 строкой с нулевым значением, на которые порт отвечал отрицательным, толчок точки прицела двухпунктным зазором при одном угле.

use serde::{Deserialize, Serialize};

use super::unit_inv::UnitInv;

/// В каком из трёх режимов огня сделан выстрел: `sub_516640` возвращает ровно `0`/`1`/`2`, `sub_527930` ветвится по нему (разведка `0x527930`). Имена оригинала: `Switch2Aimshot`/`Switch2Snapshot`/`Switch2Autoshot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FireMode {
    /// `0`: прицельный огонь; единственный режим вовсе без делителя точности.
    Aimed,
    /// `1`: делится на `snapshot_accuracy_factor`.
    Snapshot,
    /// `2`: делится на `autoshot_accuracy_factor`.
    Autoshot,
}

/// Пары порогов `sub_5B6CA0` по классам стрелка: константы САМИХ ВЫЗОВОВ (сверены по прочитанному корпусу, байты float распакованы):
///
/// | класс | вызов | пара |
/// |---|---|---|
/// | `FixedEnemyNode` (`sub_59CEB0`) | `sub_5B6CA0(me, 80.0f, 15.0f)` | `(80.0, 15.0)` |
/// | `PatrolEnemyNode` (`sub_5A00D0`) | `sub_5B6CA0(me, 5.0f, 10.0f)` | `(5.0, 10.0)` |
/// | `AssaultEnemyNode` (`sub_5A5B10`) | `sub_5B6CA0(me, 30.0f, 15.0f)` | `(30.0, 15.0)` |
///
/// Техника (`*Tech`) режим не перекатывает: в её `thinkAttack` вызова `sub_5B6CA0` нет.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiFireBand {
    /// Граница «Aimed»: `roll * 100 < a2` -> `FireMode::Aimed`.
    pub aimed_below: f32,
    /// Ширина полосы «Snapshot»: `a2 <= roll*100 < a2 + a3` -> `FireMode::Snapshot`, иначе `FireMode::Autoshot`.
    pub snapshot_width: f32,
}

/// Пороги «стационарного стража»: 80% Aimed, 15% Snapshot, 5% Autoshot.
pub const AI_FIRE_BAND_FIXED: AiFireBand = AiFireBand {
    aimed_below: 80.0,
    snapshot_width: 15.0,
};
/// Пороги патрульного: 5% Aimed, 10% Snapshot, 85% Autoshot (почти весь огонь очередями).
pub const AI_FIRE_BAND_PATROL: AiFireBand = AiFireBand {
    aimed_below: 5.0,
    snapshot_width: 10.0,
};
/// Пороги штурмовика: 30% Aimed, 15% Snapshot, 55% Autoshot.
pub const AI_FIRE_BAND_ASSAULT: AiFireBand = AiFireBand {
    aimed_below: 30.0,
    snapshot_width: 15.0,
};

/// `sub_5B6CA0(entity, a2, a3)`: ОДИН бросок `sub_510BE0` (общий генератор) выбирает режим огня и ПИШЕТ его в тело (`sub_489F90`: `GraphHuman+84 = режим`), после чего выстрел `sub_5B71A0` строится в этом режиме (не «всем одинаковое Aimed»).
///
/// ```c
/// v8 = sub_510BE0();                        // [0, 1)
/// if (a2 <= v8 * 100.0)
///     return sub_489F90(H, (a2 + a3 <= v8 * 100.0) ? 2 : 1);
/// return sub_489F90(H, 0);
/// ```
#[must_use]
pub fn rolled_fire_mode(roll: f32, band: AiFireBand) -> FireMode {
    let draw = roll * 100.0;
    if draw < band.aimed_below {
        FireMode::Aimed
    } else if draw < band.aimed_below + band.snapshot_width {
        FireMode::Snapshot
    } else {
        FireMode::Autoshot
    }
}

impl FireMode {
    /// Код, который `sub_516640` возвращает для режима.
    #[must_use]
    pub const fn code(self) -> i32 {
        match self {
            FireMode::Aimed => 0,
            FireMode::Snapshot => 1,
            FireMode::Autoshot => 2,
        }
    }
}

/// Всё, что читает `sub_527930` помимо констант `unit_inv.txt`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShotInputs {
    /// Собственная характеристика `accuracy` стрелка прямо из строки `people.txt`.
    pub unit_accuracy: f32,
    /// `basic_accuracy` оружия в единицах таблицы: `70%` это `70.0`, НЕ `0.7`; деление на 100 — собственный член `AWF` формулы, ровно один раз, внутри [`shot_accuracy_percent`].
    pub weapon_accuracy: f32,
    /// Член `fall_off` формулы, `[ebp-0xC]` оригинала. Источник — колонка `falloff_level` `ammunition.txt`: `sub_527930` читает через `sub_537B50(sub_5164E0(sub_538050(weapon)))` (запись заряженного магазина на `+0x7C`), загрузчик `sub_53DE10` заполняет смещение из `falloff_level`
    /// (`0x53E195 lea eax,[esi+0x7c]`). Обычно берут [`crate::logic::attack::accuracy_falloff`]; поле остаётся параметром, чтобы формула проверялась изолированно.
    pub falloff: f32,
    /// Расстояние от стрелка до точки прицела в мировых единицах.
    pub distance: f32,
    /// Сидит ли стрелок: оригинал проверяет поле стойки `+0x30` на `1` (`sub_5164E0`), то же поле, что моделирует стойка порта.
    pub sitting: bool,
    pub mode: FireMode,
}

/// Точность `sub_527930` в процентах ДО конусного гейта (док модуля). Возвращает сырой `f32`: оригинал усекает к нулю в `int` в самом конце ([`percent_as_int`]); раздельно, чтобы не гонять через усечение, которое оригинал применяет один раз.
/// Без зажима: оригинал не зажимает на этом пути, формула, уходящая в минус на большой дальности, — его поведение.
#[must_use]
pub fn shot_accuracy_percent(inv: &UnitInv, inputs: ShotInputs) -> f32 {
    //  ПРОЧТИ ЭТО, ПРЕЖДЕ ЧЕМ «ЧИНИТЬ» СКОБКИ НИЖЕ.
    //
    //  Формулы две, и они РАЗНЫЕ: одна написана разработчиками в третьей колонке `Scripts/pol/unit_inv.txt`, другая — то, что исполняет `sub_527930`:
    //
    //      НЕВЕРНО (комментарий данных):
    //          accuracy = ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP)
    //                         * (AWV - weapon_accuracy/AWF)
    //
    //      ВЕРНО (что исполняет код):
    //          accuracy = ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP
    //                                                 * (AWV - weapon_accuracy/AWF))
    //
    //  Член оружия стоит ВНУТРИ вычитания. Доказательство, из `python3 tools/pe_disasm.py <kdgame.exe> 0x527B76 0x527C08`:
    //
    //      0x527B7C  movss xmm0, [0x703ED0]     ; AUF
    //      0x527B84  mulss xmm0, [ebp-0x18]     ; AUF * unit_accuracy
    //      0x527B89  movss [ebp+0x10], xmm0     ; ...parked on the stack, untouched for now
    //      0x527B93  call  0x6402EA             ; xmm0 = powf(dist*ADF, ADP)
    //      0x527B9D  divss xmm2, [0x703EE0]     ; xmm2 = weapon_accuracy / AWF
    //      0x527BA5  movss xmm1, [0x703ED4]     ; AAF
    //      0x527BAD  mulss xmm1, [ebp-0x0C]     ; AAF * fall_off
    //      0x527BB4  mulss xmm0, xmm1           ; penalty = AAF*fall_off*(dist*ADF)^ADP
    //      0x527BB8  movss xmm1, [0x703EDC]     ; AWV
    //      0x527BC0  subss xmm1, xmm2           ; AWV - weapon_accuracy/AWF
    //      0x527BC4  mulss xmm0, xmm1           ; penalty *= weapon term   <-- INSIDE
    //      0x527BC8  movss xmm1, [ebp+0x10]     ; only NOW reload AUF*unit_accuracy
    //      0x527BCD  subss xmm1, xmm0           ; AUF*unit_accuracy - penalty
    //      0x527BD1  mulss xmm1, [0x703ECC]     ; * ACF  <-- the ONLY remaining multiply
    //
    //  После `0x527BD1` функция идёт сразу к ветке стойки. Оружие не масштабирует стрелка, а ГАСИТ ШТРАФ ДАЛЬНОСТИ: у гипотетического оружия `basic_accuracy = 101` (`AWV*AWF`) член нулевой и дистанция бесплатна.
    //  `tests::the_weapon_term_damps_the_range_penalty_and_does_not_scale_the_shooter` считает ОБА чтения и падает, если они совпадут.
    let ranged = (inputs.distance * inv.accuracy_distance_factor).powf(inv.accuracy_distance_power);
    let weapon_term =
        inv.accuracy_weapon_value - inputs.weapon_accuracy / inv.accuracy_weapon_factor;
    let penalty = inv.accuracy_ammo_factor * inputs.falloff * ranged * weapon_term;

    let base =
        inv.accuracy_common_factor * (inv.accuracy_unit_factor * inputs.unit_accuracy - penalty);

    let seated = if inputs.sitting {
        // `accuracy *= (ASF + 1.0)`: `0x527BE9`..`0x527BF9`; при `0.25` это x1.25.
        base * (inv.accuracy_sit_factor + 1.0)
    } else {
        base
    };

    match inputs.mode {
        FireMode::Aimed => seated,
        FireMode::Snapshot => seated / inv.snapshot_accuracy_factor,
        FireMode::Autoshot => seated / inv.autoshot_accuracy_factor,
    }
}

/// Финальный шаг оригинала: усечение К НУЛЮ (`cvttss2si`), не округление. НЕ зажимает: зажим в хвосте рядом с конусным гейтом ([`resolve_with_cone`], нужная для настоящей стрельбы).
#[must_use]
pub fn percent_as_int(percent: f32) -> i32 {
    percent.trunc() as i32
}

/// Наибольший процент, который сообщает оригинал: `100.0f` по VA `0x682AC4`.
pub const ACCURACY_MAX: f32 = 100.0;

/// Предел восстановления точности за ход: PE-глобал `0x703EF4` = `20` (int), сосед `accuracy_fall_factor` (`0x703EF0`). Шаг 2 `sub_530710`: точность получает `H[65] + min(config_recovery, H[68])`. В отличие от [`UnitInv::accuracy_fall_factor`],
/// ключа в `unit_inv.txt` НЕТ: это голая константа образа (читателя ключа в поставке не найдено, авторские значения конфига не затираем).
pub const ACCURACY_RECOVERY_LIMIT: i32 = 20;

/// Радиус конуса на дальности цели: `distance * tan(angle)`, угол в ГРАДУСАХ. `angle_degrees` — `+0x98` оружия; `distance` — 2D (x, y) дальность от стрелка до точки прицела (высоту оригинал здесь игнорирует, в отличие от расстояния самой формулы).
#[must_use]
pub fn cone_radius(distance: f32, angle_degrees: f32) -> f32 {
    distance * (angle_degrees * std::f32::consts::PI / 180.0).tan()
}

/// Дальность, на которой считается формула, когда конус сказал своё (`0x527A10`..`0x527A98`). Между порогами оригинал берёт не настоящую дальность: толкает точку прицела ОТ стрелка с коэффициентом `max_scatter / cone_radius` и только потом меряет.
/// Алгебра сворачивается: при `cone_radius = distance * tan(angle)` толкнутая дальность `max_scatter / tan(angle)`, то есть **дальность, на которой конус был бы шириной ровно `max_scatter`**, какой бы ни была дальность цели. Вне полосы точка не тронута.
/// (Оригинал считает коэффициент как 3D-расстояние к 2D и снова умножает на 3D, так что они сокращаются; толчок двигает только x и y, а формула читает только их.)
#[must_use]
pub fn aim_range_after_cone(inv: &UnitInv, distance: f32, cone_radius: f32) -> f32 {
    if cone_radius >= inv.accuracy_min_scatter && cone_radius < inv.accuracy_max_scatter {
        distance * inv.accuracy_max_scatter / cone_radius
    } else {
        distance
    }
}

/// Целиком `sub_527930`: конусный гейт, формула на дальности, которую он оставляет, зажим и усечение, в порядке оригинала. `cone_angle_degrees` — `+0x98` оружия. Нужное для настоящей стрельбы; [`shot_accuracy_percent`] — средний шаг и конуса не знает.
#[must_use]
pub fn shot_accuracy(inv: &UnitInv, inputs: ShotInputs, cone_angle_degrees: f32) -> i32 {
    let radius = cone_radius(inputs.distance, cone_angle_degrees);
    // Внутри внутреннего порога оригинал возвращает до любых вычислений.
    if radius < inv.accuracy_min_scatter {
        return percent_as_int(ACCURACY_MAX);
    }
    let ranged = ShotInputs {
        distance: aim_range_after_cone(inv, inputs.distance, radius),
        ..inputs
    };
    let clamped = shot_accuracy_percent(inv, ranged).clamp(0.0, ACCURACY_MAX);
    if radius < inv.accuracy_max_scatter {
        let span = inv.accuracy_max_scatter - inv.accuracy_min_scatter;
        let blend = 1.0 - (radius - inv.accuracy_min_scatter) / span;
        return percent_as_int(clamped + (ACCURACY_MAX - clamped) * blend);
    }
    percent_as_int(clamped)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Поставляемые константы, чтобы тест читался как настоящее; поля движения безразличны, получают поставляемые значения тоже.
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

    fn inputs() -> ShotInputs {
        ShotInputs {
            unit_accuracy: 50.0,
            weapon_accuracy: 70.0,
            falloff: 1.0,
            distance: 10.0,
            sitting: false,
            mode: FireMode::Aimed,
        }
    }

    /// Регрессия, ради которой модуль: член оружия умножает ТОЛЬКО штраф дальности, а не вклад самого стрелка. Явное сравнение с чтением комментария данных, потому что к нему потянется будущий читатель `unit_inv.txt`.
    #[test]
    fn the_weapon_term_damps_the_range_penalty_and_does_not_scale_the_shooter() {
        let inv = shipped();
        let got = shot_accuracy_percent(&inv, inputs());

        let ranged = 10.0_f32.powf(1.1);
        let weapon_term = 1.01 - 0.70;
        let as_code = 1.0 * (1.2 * 50.0 - 1.0 * 1.0 * ranged * weapon_term);
        let as_comment = 1.0 * (1.2 * 50.0 - 1.0 * 1.0 * ranged) * weapon_term;

        assert!(
            (got - as_code).abs() < 1e-3,
            "expected the code's reading {as_code}, got {got}"
        );
        assert!(
            (got - as_comment).abs() > 1.0,
            "the two readings must differ, or this test proves nothing (comment: {as_comment})"
        );
    }

    /// Дистанции касается только показатель степени, и точность падает с её ростом.
    #[test]
    fn accuracy_falls_as_distance_grows() {
        let inv = shipped();
        let near = shot_accuracy_percent(
            &inv,
            ShotInputs {
                distance: 5.0,
                ..inputs()
            },
        );
        let far = shot_accuracy_percent(
            &inv,
            ShotInputs {
                distance: 25.0,
                ..inputs()
            },
        );
        assert!(near > far, "near {near} must beat far {far}");
    }

    /// Более точное оружие теряет МЕНЬШЕ на дистанции (прямое следствие скобки из дока модуля); при идеальном оружии (`weapon_accuracy = 101`) член нулевой, и дистанция вовсе не важна.
    #[test]
    fn a_more_accurate_weapon_loses_less_to_distance() {
        let inv = shipped();
        let poor = shot_accuracy_percent(
            &inv,
            ShotInputs {
                weapon_accuracy: 20.0,
                ..inputs()
            },
        );
        let good = shot_accuracy_percent(
            &inv,
            ShotInputs {
                weapon_accuracy: 90.0,
                ..inputs()
            },
        );
        assert!(good > poor, "the better weapon {good} must beat {poor}");

        let perfect = shot_accuracy_percent(
            &inv,
            ShotInputs {
                weapon_accuracy: 101.0,
                distance: 100.0,
                ..inputs()
            },
        );
        assert!(
            (perfect - 1.2 * 50.0).abs() < 1e-3,
            "a weapon term of zero must erase the range penalty entirely, got {perfect}"
        );
    }

    /// Сидя: `x(1 + ASF)` = `x1.25` на поставляемой константе.
    #[test]
    fn sitting_multiplies_by_one_and_a_quarter() {
        let inv = shipped();
        let standing = shot_accuracy_percent(&inv, inputs());
        let seated = shot_accuracy_percent(
            &inv,
            ShotInputs {
                sitting: true,
                ..inputs()
            },
        );
        assert!(
            (seated - standing * 1.25).abs() < 1e-3,
            "seated {seated} must be standing {standing} times 1.25"
        );
    }

    /// Прицельный огонь без делителя; остальные два режима делятся каждый своим, ПОСЛЕ бонуса стойки.
    #[test]
    fn only_aimed_fire_escapes_a_divisor() {
        let inv = shipped();
        let aimed = shot_accuracy_percent(&inv, inputs());
        let snap = shot_accuracy_percent(
            &inv,
            ShotInputs {
                mode: FireMode::Snapshot,
                ..inputs()
            },
        );
        let auto = shot_accuracy_percent(
            &inv,
            ShotInputs {
                mode: FireMode::Autoshot,
                ..inputs()
            },
        );

        assert!((snap - aimed / 2.0).abs() < 1e-3, "snapshot {snap}");
        assert!((auto - aimed / 2.5).abs() < 1e-3, "autoshot {auto}");
        assert!(auto < snap, "autoshot must be the worst of the three");
    }

    /// Бонус стойки идёт ДО делителя режима (порядок оригинала); умножение и деление числово коммутируют, так что порядок закреплён лишь закреплением итогового значения.
    #[test]
    fn the_stance_bonus_and_the_mode_divisor_compose() {
        let inv = shipped();
        let plain = shot_accuracy_percent(&inv, inputs());
        let both = shot_accuracy_percent(
            &inv,
            ShotInputs {
                sitting: true,
                mode: FireMode::Autoshot,
                ..inputs()
            },
        );
        assert!((both - plain * 1.25 / 2.5).abs() < 1e-3, "got {both}");
    }

    /// Полосы всех трёх классов, включая границы ровно на пороге (СТРОГОЕ `a2 <= draw`: roll*100 == 80 у стража уже НЕ Aimed).
    #[test]
    fn rolled_fire_mode_bands_match_the_call_site_constants() {
        use super::{
            rolled_fire_mode, AI_FIRE_BAND_ASSAULT, AI_FIRE_BAND_FIXED, AI_FIRE_BAND_PATROL,
        };
        // Fixed (80, 15): Aimed [0,80), Snapshot [80,95), Autoshot [95,100].
        assert_eq!(rolled_fire_mode(0.0, AI_FIRE_BAND_FIXED), FireMode::Aimed);
        assert_eq!(
            rolled_fire_mode(0.7999, AI_FIRE_BAND_FIXED),
            FireMode::Aimed
        );
        assert_eq!(
            rolled_fire_mode(0.80, AI_FIRE_BAND_FIXED),
            FireMode::Snapshot
        );
        assert_eq!(
            rolled_fire_mode(0.9499, AI_FIRE_BAND_FIXED),
            FireMode::Snapshot
        );
        assert_eq!(
            rolled_fire_mode(0.95, AI_FIRE_BAND_FIXED),
            FireMode::Autoshot
        );
        assert_eq!(
            rolled_fire_mode(0.9999, AI_FIRE_BAND_FIXED),
            FireMode::Autoshot
        );
        // Patrol (5, 10): почти всё очереди.
        assert_eq!(rolled_fire_mode(0.0, AI_FIRE_BAND_PATROL), FireMode::Aimed);
        assert_eq!(
            rolled_fire_mode(0.05, AI_FIRE_BAND_PATROL),
            FireMode::Snapshot
        );
        assert_eq!(
            rolled_fire_mode(0.1499, AI_FIRE_BAND_PATROL),
            FireMode::Snapshot
        );
        assert_eq!(
            rolled_fire_mode(0.15, AI_FIRE_BAND_PATROL),
            FireMode::Autoshot
        );
        // Assault (30, 15).
        assert_eq!(
            rolled_fire_mode(0.2999, AI_FIRE_BAND_ASSAULT),
            FireMode::Aimed
        );
        assert_eq!(
            rolled_fire_mode(0.30, AI_FIRE_BAND_ASSAULT),
            FireMode::Snapshot
        );
        assert_eq!(
            rolled_fire_mode(0.45, AI_FIRE_BAND_ASSAULT),
            FireMode::Autoshot
        );
    }

    /// ≙ sub_516640. Коды режимов огня — собственные `0`/`1`/`2` оригинала.
    #[test]
    fn fire_mode_codes_match_the_original() {
        assert_eq!(FireMode::Aimed.code(), 0);
        assert_eq!(FireMode::Snapshot.code(), 1);
        assert_eq!(FireMode::Autoshot.code(), 2);
    }

    /// `cvttss2si` усекает к нулю: это НЕ округление и НЕ пол для отрицательных, а формула МОЖЕТ уйти в минус на большой дальности, различие достижимо.
    #[test]
    fn the_final_step_truncates_toward_zero_rather_than_rounding() {
        assert_eq!(percent_as_int(87.9), 87);
        assert_eq!(percent_as_int(-3.9), -3);
        assert_eq!(percent_as_int(0.5), 0);
    }

    /// Большая дальность действительно гонит это в минус без зажима: закреплено, чтобы будущая правка «наверняка надо зажать в 0» спорила с тестом.
    #[test]
    fn the_formula_is_left_unclamped_and_goes_negative_at_long_range() {
        let inv = shipped();
        let very_far = shot_accuracy_percent(
            &inv,
            ShotInputs {
                distance: 400.0,
                ..inputs()
            },
        );
        assert!(
            very_far < 0.0,
            "expected a negative percentage, got {very_far}"
        );
    }
}
