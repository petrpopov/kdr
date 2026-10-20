//! Вероятность попадания выстрела: `sub_527930` (`0x527930`), расчёт точности оригинала; константы
//! из `Scripts/pol/unit_inv.txt` ([`UnitInv`]). `sub_527930` считает ВСЮ точность, чтение стойки —
//! одна его ветвь.
//!
//! # Комментарий в данных и код РАСХОДЯТСЯ: порт следует коду
//!
//! Третья колонка `unit_inv.txt` неверна в одной скобке:
//!
//! ```text
//! comment:  ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP) * (AWV - weapon_accuracy/AWF)
//! code:     ACF * (AUF*unit_accuracy - AAF*fall_off*(dist*ADF)^ADP  *  (AWV - weapon_accuracy/AWF))
//! ```
//!
//! `0x527BB4`..`0x527BD1`: `xmm0 *= (AWV - weapon_accuracy/AWF)`, лишь затем вычитается
//! `AUF*unit_accuracy` (`0x527B89`), затем единственное `* ACF`: точное оружие **гасит штраф
//! дальности**, вклад стрелка не меняет. Hex-Rays здесь врёт (`powf(a2, v32[0])` в `sub_527930`:
//! показатель на самом деле из глобала `accuracy_distance_power`): ошибка без краха.
//!
//! # Конусный гейт
//!
//! `accuracy_min_scatter`/`accuracy_max_scatter` сравниваются с **радиусом конуса**, не с
//! процентами:
//!
//! ```text
//! cone_radius = distance_2d * tan(angle * pi / 180)
//! ```
//!
//! Угол из `[info+0x98]` (`0x527985`..`0x52799D`: `1/180` по `0x68A240`, `pi` по `0x684A00`,
//! `__libm_sse2_tanf` из IAT); [`cone_radius`], хвост [`shot_accuracy`]; сверено оракулом
//! (`oracle/gold/shot_cone_gate.tsv`): `< min_scatter` — `100` без формулы (`0x5279F7`); `<
//! max_scatter` — формула на [`aim_range_after_cone`], смесь к `100`: `clamped + (100 - clamped) *
//! (1 - (cone_radius - min) / (max - min))`; иначе формула на настоящей дальности.
//!
//! # Пороги — из файла, не из `.data`
//!
//! `.data`: `0x703F40 = 0.2`, `0x703F44 = 0.45` {ДИЗ}; `sub_531020` перезаписывает их из
//! `unit_inv.txt` (`accuracy_min_scatter` → `0x703F40`, `accuracy_max_scatter` → `0x703F44`, {ПСК
//! sub_531020, ветки разобраны}); обе поставки несут `0.3`/`0.6` {ДАН}. Остальное: `0x703EE4` =
//! `0.25` (сидя), `0x703EE8` = `2.0` (snapshot), `0x703EEC` = `2.5` (autoshot), тоже из ключей.
//! Зажим `0..=100` — **до** усечения (`0x527C94`..`0x527CAC`); [`percent_as_int`] не зажимает
//! (`cvttss2si`: `-3.9` → `-3`).

use serde::{Deserialize, Serialize};

use crate::logic::unit_inv::UnitInv;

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

/// Пары порогов `sub_5B6CA0` по классам стрелка (константы самих вызовов):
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

/// `sub_5B6CA0(entity, a2, a3)`: один бросок `sub_510BE0` выбирает режим огня и пишет его в тело
/// (`sub_489F90`: `GraphHuman+84`); выстрел `sub_5B71A0` строится в этом режиме.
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
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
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
    // НЕ «ЧИНИТЬ» скобки: исполняется (`sub_527930`) вариант с членом оружия ВНУТРИ вычитания
    // (формула из `unit_inv.txt` неверна). `tools/pe_disasm.py <kdgame.exe> 0x527B76 0x527C08`:
    // `0x527B7C` AUF `[0x703ED0]`, `0x527B84` `*unit_accuracy`, `0x527B89` парковка в `[ebp+0x10]`,
    // `0x527B93` powf через `0x6402EA`, `0x527B9D` `/AWF` `[0x703EE0]`, `0x527BA5` AAF
    // `[0x703ED4]`, `0x527BAD` `*fall_off`, `0x527BB4` penalty, `0x527BB8` AWV `[0x703EDC]`,
    // `0x527BC0` `AWV - w/AWF`, `0x527BC4` `penalty *= weapon term`, `0x527BC8` только теперь
    // AUF*unit_accuracy, `0x527BCD` вычитание, `0x527BD1` `* ACF` `[0x703ECC]` (после `0x527BD1`
    // ветка стойки). Тест
    // `tests::the_weapon_term_damps_the_range_penalty_and_does_not_scale_the_shooter` считает ОБА
    // чтения.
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

/// Финальный шаг оригинала: усечение К НУЛЮ (`cvttss2si`), не округление. НЕ зажимает: зажим в хвосте рядом с конусным гейтом (`resolve_with_cone`, нужная для настоящей стрельбы).
#[must_use]
pub fn percent_as_int(percent: f32) -> i32 {
    percent.trunc() as i32
}

/// Наибольший процент, который сообщает оригинал: `100.0f` по VA `0x682AC4`.
pub const ACCURACY_MAX: f32 = 100.0;

/// Предел восстановления точности за ход: PE-глобал `0x703EF4` = `20` (int), сосед `accuracy_fall_factor` (`0x703EF0`). Шаг 2 `sub_530710`: точность получает `H[65] + min(config_recovery, H[68])`. В отличие от [`UnitInv::accuracy_fall_factor`],
/// ключа в `unit_inv.txt` НЕТ: это голая константа образа (читателя ключа в поставке не найдено, авторские значения конфига не затираем).
pub const ACCURACY_RECOVERY_LIMIT: i32 = 20;

/// Наибольшее значение ползунка YOLO `port.yolo.run_accuracy_penalty`, в процентах.
pub const RUN_PENALTY_MAX_PERCENT: i64 = 300;

/// Штраф точности за бег — слот 1 `DecAccuracyDrv` (`{ДИЗ sub_5C0720}`, `0x5C0753`..`0x5C0784`):
/// `d = min(trunc((счётчик - 1) * accuracy_fall_factor), действующая_точность)`, с нулём снизу.
/// `percent` — множитель YOLO `{ОТСТ решение владельца}`: `100` даёт ровно формулу оригинала
/// (умножение на `1.0` точно), `0` — штрафа нет, `200` — вдвое больше. Восстановление
/// ([`ACCURACY_RECOVERY_LIMIT`] за ход) не трогается: больший долг просто снимается дольше.
#[must_use]
pub fn run_accuracy_fall(
    entered_hexes: u32,
    fall_factor: f32,
    percent: i64,
    effective: i32,
) -> i32 {
    // `(счётчик - 1)`: первый вход гекса бесплатен; `trunc` — тот же `cvttss2si`.
    let mut raw = (entered_hexes.max(1) - 1) as f32 * fall_factor;
    if percent != 100 {
        raw *= percent.clamp(0, RUN_PENALTY_MAX_PERCENT) as f32 / 100.0;
    }
    (raw.trunc() as i32).min(effective).max(0)
}

thread_local! {
    /// Подмена для тестов одного потока: перекрывает и выключатель YOLO, и реестр. В бою `None`.
    static RUN_PENALTY_OVERRIDE: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}

/// Шов тестов: закрепить ответ [`run_penalty_percent`] для ТЕКУЩЕГО потока (`None` — снять). Реестр процесса общий для потоков, поэтому тесты сцен задают множитель так.
pub fn set_thread_run_penalty(forced: Option<i64>) {
    RUN_PENALTY_OVERRIDE.with(|cell| cell.set(forced));
}

/// Действующий множитель штрафа за бег в процентах: `100` (как у оригинала), пока YOLO mode
/// выключен; иначе ключ [`crate::core::config::RUN_ACCURACY_PENALTY_KEY`], зажатый в
/// `0..=`[`RUN_PENALTY_MAX_PERCENT`]. Читается из реестра при каждом списании — правка в окне
/// настроек доходит сразу.
#[must_use]
pub fn run_penalty_percent() -> i64 {
    if let Some(forced) = RUN_PENALTY_OVERRIDE.with(std::cell::Cell::get) {
        return forced.clamp(0, RUN_PENALTY_MAX_PERCENT);
    }
    if !crate::core::yolo::enabled() {
        return 100;
    }
    crate::core::config::registry_int(crate::core::config::RUN_ACCURACY_PENALTY_KEY)
        .clamp(0, RUN_PENALTY_MAX_PERCENT)
}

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
            dexterity_max: 100,
            strength_dexterity_max: 190,
            strength_wisdom_max: 220,
            strength_accuracy_max: 190,
            accuracy_drive_max: 250,
            extra: crate::logic::unit_inv::UnitInvExtra::IMAGE,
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

    /// Ползунок штрафа за бег: 100 % — формула `sub_5C0720` без изменений, 0 % — штрафа нет, 200 % — вдвое; потолок — действующая точность.
    #[test]
    fn the_run_penalty_slider_scales_the_fall() {
        // 9 вошедших гексов при `accuracy_fall_factor = 1`: оригинал списывает 8.
        assert_eq!(run_accuracy_fall(9, 1.0, 100, 60), 8);
        assert_eq!(run_accuracy_fall(9, 1.0, 0, 60), 0);
        assert_eq!(run_accuracy_fall(9, 1.0, 200, 60), 16);
        assert_eq!(run_accuracy_fall(9, 1.0, 300, 60), 24);
        // Сверх 300 % и ниже нуля — зажим.
        assert_eq!(run_accuracy_fall(9, 1.0, 1000, 60), 24);
        assert_eq!(run_accuracy_fall(9, 1.0, -50, 60), 0);
        // Первый гекс бесплатен при любом множителе; потолок — действующая точность.
        assert_eq!(run_accuracy_fall(1, 1.0, 300, 60), 0);
        assert_eq!(run_accuracy_fall(30, 1.0, 200, 40), 40);
        // Усечение к нулю, как `cvttss2si`: 3 * 1.5 = 4.5 -> 4.
        assert_eq!(run_accuracy_fall(4, 1.5, 100, 60), 4);
        assert_eq!(run_accuracy_fall(4, 1.5, 50, 60), 2);
    }

    #[test]
    fn the_run_penalty_is_original_while_yolo_is_off() {
        crate::core::yolo::set_thread_override(Some(false));
        assert_eq!(run_penalty_percent(), 100);
        crate::core::yolo::set_thread_override(None);
        set_thread_run_penalty(Some(500));
        assert_eq!(run_penalty_percent(), RUN_PENALTY_MAX_PERCENT);
        set_thread_run_penalty(None);
        assert_eq!(
            crate::core::config::registered_default(crate::core::config::RUN_ACCURACY_PENALTY_KEY),
            Some(crate::core::config::Setting::Int(100))
        );
    }
}
