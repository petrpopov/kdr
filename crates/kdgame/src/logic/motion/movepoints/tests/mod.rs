use super::*;

/// Значения `Scripts/pol/unit_inv.txt` из данных: все арифметические тесты берут их, чтобы смена
/// умолчаний модуля не разводила тесты с `tests/logic_movepoints.rs`.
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
        // Поля боевой математики `unit_inv.rs`, которых `mp_per_hex`/`turn_start_mp` не читают, —
        // значения из данных, чтобы фикстура собиралась.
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

#[test]
fn dexterity_zero_costs_twelve_mp_walking_upright() {
    assert_eq!(
        mp_per_hex(0, Stance::SimpleStand, Gait::Walk, &shipped()),
        12
    );
}

#[test]
fn hacker_dexterity_seventy_five_costs_four_mp_walking_upright() {
    assert_eq!(
        mp_per_hex(75, Stance::SimpleStand, Gait::Walk, &shipped()),
        4
    );
}

#[test]
fn running_at_dexterity_seventy_five_costs_three_mp() {
    assert_eq!(
        mp_per_hex(75, Stance::SimpleStand, Gait::Run, &shipped()),
        3
    );
}

#[test]
fn crouching_at_dexterity_seventy_five_costs_nine_mp() {
    assert_eq!(mp_per_hex(75, Stance::Crouch, Gait::Walk, &shipped()), 9);
}

#[test]
fn crouching_and_running_at_dexterity_seventy_five_costs_six_mp() {
    assert_eq!(mp_per_hex(75, Stance::Crouch, Gait::Run, &shipped()), 6);
}

#[test]
fn truncation_not_rounding_dexterity_seventy_one_costs_four_not_five() {
    // (1.2 - 71/100) * 10 = 4.9: округление дало бы 5, оригинал усекает до 4 (`cvttss2si`); тест,
    // который обязана провалить мутация `trunc -> round`.
    assert_eq!(
        mp_per_hex(71, Stance::SimpleStand, Gait::Walk, &shipped()),
        4
    );
}

#[test]
fn the_minimum_cost_floor_is_exactly_one_mp_never_zero() {
    // Очень высокая ловкость иначе увела бы сырую формулу в минус.
    assert_eq!(
        mp_per_hex(1000, Stance::SimpleStand, Gait::Walk, &shipped()),
        1
    );
}

/// При `hex_cost_crouch_factor = 2.0` порядок присед/бег по результату `mp_per_hex` ненаблюдаем
/// (умножение на степень двойки без потерь коммутирует с делением); порядок в исходнике проверяет
/// следующий тест.
#[test]
fn on_the_shipped_crouch_factor_the_order_never_changes_the_truncated_result() {
    let inv = shipped();
    for dexterity in 0..300 {
        let crouch_then_run = {
            let mut cost = (inv.hex_cost_factor2 - dexterity as f32 / inv.hex_cost_factor3)
                * inv.hex_cost_factor1;
            cost *= inv.hex_cost_crouch_factor;
            cost /= inv.hex_cost_run_factor;
            if cost < 1.0 {
                cost = 1.0;
            }
            cost as i32
        };
        let run_then_crouch = {
            let mut cost = (inv.hex_cost_factor2 - dexterity as f32 / inv.hex_cost_factor3)
                * inv.hex_cost_factor1;
            cost /= inv.hex_cost_run_factor;
            cost *= inv.hex_cost_crouch_factor;
            if cost < 1.0 {
                cost = 1.0;
            }
            cost as i32
        };
        assert_eq!(
            crouch_then_run, run_then_crouch,
            "dexterity {dexterity}: shipped crouch_factor=2.0 must make order unobservable"
        );
        assert_eq!(
            mp_per_hex(dexterity, Stance::Crouch, Gait::Run, &inv),
            crouch_then_run
        );
    }
}

/// СИНТЕТИЧЕСКИЙ (не из данных) `UnitInv`, подобранный так, что «присед, потом бег» и «бег, потом
/// присед» падают по разные стороны целой границы в `f32` (на `2.0` данных невозможно);
/// единственный тест, который падает при перестановке двух операторов в исходнике. Поиск таких
/// троек — `derive_a_crouch_run_order_divergence`.
#[test]
fn hex_cost_order_is_literally_crouch_then_run_for_factors_where_it_is_observable() {
    let inv = UnitInv {
        hex_cost_factor1: 1.0,
        hex_cost_factor2: f32::from_bits(0x4168_69e8), // 14.525856...
        hex_cost_factor3: 100.0,
        hex_cost_run_factor: f32::from_bits(0x4078_9502), // 3.884094...
        hex_cost_crouch_factor: f32::from_bits(0x402b_2178), // 2.673917...
        turn_angle_for_1mp: 90.0,
        mps_for_pose_change: 7,
        max_weight_factor: 2.5,
        mps_for_turn_strength_factor: 1.5,
        mps_for_turn_weight_factor: 1.1,
        movepoints_for_use: 3,
        movepoints_for_shipment: 0,
        movepoints_for_landing: 0,
        // Поля боевой математики `unit_inv.rs`, которых `mp_per_hex` не читает, — значения из данных.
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
    };
    // Присед затем бег (порядок спецификации и функции): trunc(10.0) = 10.
    assert_eq!(mp_per_hex(0, Stance::Crouch, Gait::Run, &inv), 10);
    // Обратный порядок, посчитанный вручную, усекается до 9 — настоящее расхождение, которое внесла
    // бы перестановка в исходнике.
    let run_then_crouch = {
        let mut cost = inv.hex_cost_factor2;
        cost /= inv.hex_cost_run_factor;
        cost *= inv.hex_cost_crouch_factor;
        cost as i32
    };
    assert_eq!(run_then_crouch, 9);
}

/// Воспроизводит поиск, нашедший зашитые выше битовые шаблоны: для случайных пар `(crouch, run)`
/// подбирает `base` у целого кратного, сдвигает на несколько ULP `f32` и ищет разные округления
/// двух порядков.
/// `#[ignore]`: медленный локальный поиск; запуск `cargo test -p kdgame --lib
/// derive_a_crouch_run_order_divergence -- --ignored --nocapture`.
#[test]
#[ignore = "slow illustrative derivation, not a regression gate -- see its own doc"]
fn derive_a_crouch_run_order_divergence() {
    use crate::logic::rng::Lehmer;
    let mut rng = Lehmer::new(1);
    let mut found: Option<(f32, f32, f32, i32, i32)> = None;
    'search: for _ in 0..20_000 {
        let crouch = 1.01 + rng.next_f32() * 4.0;
        let run = 1.01 + rng.next_f32() * 4.0;
        for n in 1i64..50 {
            #[allow(clippy::cast_precision_loss)] // `n` is always < 50, exact in `f64`.
            let n_f64 = n as f64;
            let base_center = (n_f64 * f64::from(run) / f64::from(crouch)) as f32;
            let bits = i64::from(base_center.to_bits());
            for delta in -4..=4i64 {
                let candidate_bits = u32::try_from(bits + delta).unwrap_or(0);
                let candidate = f32::from_bits(candidate_bits);
                let crouch_then_run = {
                    let mut cost = candidate * crouch;
                    cost /= run;
                    cost as i32
                };
                let run_then_crouch = {
                    let mut cost = candidate / run;
                    cost *= crouch;
                    cost as i32
                };
                if crouch_then_run != run_then_crouch {
                    found = Some((candidate, crouch, run, crouch_then_run, run_then_crouch));
                    break 'search;
                }
            }
        }
    }
    let (base, crouch, run, a, b) =
        found.expect("a divergent triple must exist somewhere in this search space");
    eprintln!(
        "derived divergence: base={base} (bits {:#010x}) crouch={crouch} (bits {:#010x}) \
             run={run} (bits {:#010x}) crouch-then-run={a} run-then-crouch={b}",
        base.to_bits(),
        crouch.to_bits(),
        run.to_bits(),
    );
    assert_ne!(a, b);
}

#[test]
fn player_hacker_strength_forty_no_weight_starts_at_sixty_mp() {
    assert_eq!(turn_start_mp(40, 0, 0.0, &shipped()), 60);
}

#[test]
fn carried_weight_reduces_turn_start_mp() {
    // 40 * 1.5 - 10 * 1.1 = 60 - 11 = 49
    assert_eq!(turn_start_mp(40, 0, 10.0, &shipped()), 49);
}

#[test]
fn a_strength_bonus_is_added_before_the_multiply() {
    // (40 + 20) * 1.5 = 90
    assert_eq!(turn_start_mp(40, 20, 0.0, &shipped()), 90);
}

#[test]
fn turn_start_mp_never_goes_negative() {
    assert_eq!(turn_start_mp(1, 0, 1000.0, &shipped()), 0);
}

// Техника: `sub_57F2C0` / `sub_581B00`.

/// `4 - dexterity / 25`, ЦЕЛОЕ деление, зажим на ЕДИНИЦЕ; ловкости техники из данных (`40`, `60`,
/// `70`) зафиксированы вручную, обе стороны зажима проверены.
#[test]
fn a_vehicle_pays_four_minus_dexterity_over_twenty_five_per_hex() {
    assert_eq!(vehicle_mp_per_hex(0), 4);
    // Целое деление усекает: `24 / 25 == 0`, целая полоса ловкостей платит `4`.
    assert_eq!(vehicle_mp_per_hex(24), 4);
    assert_eq!(vehicle_mp_per_hex(25), 3);
    assert_eq!(vehicle_mp_per_hex(40), 3);
    assert_eq!(vehicle_mp_per_hex(60), 2);
    assert_eq!(vehicle_mp_per_hex(70), 2);
    // Зажим на ЕДИНИЦЕ, а не нуле: иначе при ловкости 100 `hex_budget` делил бы на ноль (или выдал
    // бесконечную дальность).
    assert_eq!(vehicle_mp_per_hex(100), 1);
    assert_eq!(vehicle_mp_per_hex(1000), 1);
    assert_ne!(vehicle_mp_per_hex(100), 0);
}

/// MP техники — из таблицы, члены человека не применяются.
#[test]
fn a_vehicle_takes_its_move_points_from_the_table_and_is_never_overloaded() {
    use crate::logic::people::TechInfo;

    let mut people = PeopleTables::default();
    people.tech.insert(
        "patrol_drone".to_owned(),
        TechInfo {
            sys_name: "patrol_drone".to_owned(),
            movepoints: 40,
            dexterity: 60,
            ..TechInfo::default()
        },
    );

    let movement = vehicle_movement("patrol_drone", &people).expect("a tech row");
    assert_eq!(movement.turn_start_mp, 40, "straight out of `movepoints`");
    assert_eq!(movement.mp_per_hex, 2);
    assert!(!movement.overloaded, "a vehicle carries nothing");
    assert_eq!(movement.carried_weight, 0.0);
    // 40 MP по 2 за гекс — двадцать гексов, как считает `sub_581B00`.
    assert_eq!(
        hex_budget(movement.turn_start_mp, movement.mp_per_hex, false),
        20
    );

    // Имя из `people.txt` здесь разрешаться НЕ должно, иначе два пути дрались бы за тело.
    assert!(vehicle_movement("player", &people).is_none());
}

/// Оружие техники — строка `tech.txt`; три формы из данных, каждая ломает свой одностолбцовый тест.
#[test]
fn a_vehicle_is_armed_by_its_table_row_not_by_an_inventory() {
    use crate::logic::items::DamageType;
    use crate::logic::people::{TechDamage, TechInfo};

    let row = |basic: i32, additional: i32, range: f32| TechInfo {
        basic_damage: TechDamage {
            amount: basic,
            damage_type: DamageType::Strike,
        },
        additional_damage: TechDamage {
            amount: additional,
            damage_type: DamageType::Shock,
        },
        range,
        ..TechInfo::default()
    };

    // `patrol_drone`: НЕТ базового урона, 41 шока в ДОПОЛНИТЕЛЬНОЙ колонке, дальность 5.5; тест,
    // читающий только `basic_damage`, счёл бы дрон безоружным.
    assert!(row(0, 41, 5.5).is_armed());
    // `cyber_spider`: 12 удара, дальность 26.
    assert!(row(12, 0, 26.0).is_armed());
    // `armored_vechicle`: нули везде — безоружен, а его строка `ai.txt` говорит `fixedtech`, так
    // что стоять на месте — замысел движка, не сбой порта.
    assert!(!row(0, 0, 0.0).is_armed());
    // Дальность без пушки и пушка без дальности — оба безоружны: ни одна колонка не решает сама.
    assert!(!row(0, 0, 26.0).is_armed());
    assert!(!row(12, 0, 0.0).is_armed());
}

#[test]
fn max_weight_divides_strength_by_the_factor() {
    assert_eq!(max_weight(40, 0, &shipped()), 16.0);
}

/// `sub_516B20` суммирует `[+0x54] + [+0x2C]` до деления, как `sub_5165F0` для MP хода.
/// Порт суммировал одно, пока не поймал эмуляторный оракул: имплант силы ничего не прибавлял, и
/// тело считалось перегруженным на посильном весе.
/// `assert_ne!` фиксирует отвергнутое чтение — выброс бонуса.
#[test]
fn the_strength_bonus_raises_the_carry_limit_exactly_like_it_raises_turn_mp() {
    let inv = shipped();
    assert_eq!(max_weight(40, 10, &inv), 20.0);
    assert_ne!(
        max_weight(40, 10, &inv),
        max_weight(40, 0, &inv),
        "the bonus term must reach the limit, not be dropped"
    );
    // И следствие, которое реально измерил оракул: нет ложной перегрузки.
    assert!(!is_overloaded(18.0, 40, 10, &inv));
    assert!(
        is_overloaded(18.0, 40, 0, &inv),
        "without the bonus the same weight WOULD read as overloaded"
    );
}

#[test]
fn overload_is_a_strict_greater_than_not_greater_or_equal() {
    let inv = shipped();
    assert!(
        !is_overloaded(16.0, 40, 0, &inv),
        "exactly at the limit is not overloaded"
    );
    assert!(is_overloaded(16.01, 40, 0, &inv));
}

#[test]
fn hex_budget_floors_rather_than_rounds() {
    assert_eq!(hex_budget(59, 12, false), 4); // 59/12 = 4.91...
}

#[test]
fn hex_budget_is_zero_at_zero_mp() {
    assert_eq!(hex_budget(0, 12, false), 0);
}

#[test]
fn hex_budget_is_zero_when_mp_per_hex_is_non_positive() {
    // Защита: настоящий `mp_per_hex` всегда >= 1, но деления на ноль/паники быть не должно.
    assert_eq!(hex_budget(50, 0, false), 0);
}

/// `sub_581A90` сверяет носимый вес с `max_weight` ДО деления и при проигрыше возвращает `0`:
/// бюджет перегруженного нулевой при любых MP — он вообще не ходит (гейт первого шага `sub_5BB8B0`,
/// `crate::logic::movement::MovingBody::start`).
#[test]
fn hex_budget_is_zero_for_an_overloaded_body_however_much_mp_it_has() {
    assert_eq!(
        hex_budget(999, 1, false),
        999,
        "the same body, not overloaded, has a huge budget"
    );
    assert_eq!(hex_budget(999, 1, true), 0);
}

// `spend_mp` = `sub_518DF0`.

#[test]
fn spend_mp_subtracts_the_price_from_the_live_balance() {
    assert_eq!(spend_mp(14, 4, true), 10);
}

#[test]
fn spend_mp_clamps_at_zero_rather_than_going_negative() {
    // `sub_518DF0`: `v5 = 0; if (delta + *(this+3) > 0) v5 = delta + *(this+3);`
    assert_eq!(spend_mp(2, 4, true), 0);
}

#[test]
fn spend_mp_is_a_no_op_out_of_combat() {
    // `sub_518DF0`: `if (sub_5C3800() != 0) return;` — вне боя НИЧЕГО не списывается, баланс
    // возвращается нетронутым.
    assert_eq!(spend_mp(14, 4, false), 14);
    assert_eq!(spend_mp(2, 4, false), 2);
}

#[test]
fn spend_mp_takes_any_cost_not_just_a_per_hex_one() {
    // Единственный шов списания: поворот на 45° (`turn_cost`) и `use` идут через ОДИН вызов.
    let after_turn = spend_mp(
        14,
        turn_cost(0.0, std::f32::consts::FRAC_PI_4, &shipped()) as i32,
        true,
    );
    assert_eq!(after_turn, 13, "one 45-degree turn costs exactly 1 MP");
    assert_eq!(spend_mp(after_turn, 3, true), 10, "a `use` costs 3 MP");
}

#[test]
fn route_cost_is_hexes_times_mp_per_hex_when_affordable() {
    assert_eq!(route_cost(3, 4, 100, true, false), 12);
}

#[test]
fn route_cost_reports_a_negative_shortfall_not_a_clamped_zero() {
    // 5 гексов * 4 mp = 20, доступно 12 → нехватка -8, не 0.
    let cost = route_cost(5, 4, 12, true, false);
    assert_eq!(cost, -8, "must report the exact shortfall, not clamp to 0");
    assert!(cost < 0);
}

#[test]
fn route_cost_ignores_the_shortfall_rule_when_accounting_is_disabled() {
    // Те же числа, но учёт выключен → показывается полная цена.
    assert_eq!(route_cost(5, 4, 12, false, false), 20);
}

#[test]
fn route_cost_is_zero_when_overloaded_regardless_of_hexes_or_mp() {
    assert_eq!(route_cost(5, 4, 1000, true, true), 0);
}

#[test]
fn route_cost_at_exactly_the_available_mp_is_not_a_shortfall() {
    // cost == current_mp — не `cost > current_mp`, значит обычная цена.
    assert_eq!(route_cost(3, 4, 12, true, false), 12);
}

// `turn_cost` выведен из формулы, а не скопирован из непроверенных примеров (расхождение чисел в
// примерах исходного рекона).

fn deg(degrees: f32) -> f32 {
    degrees.to_radians()
}

#[test]
fn forty_five_degrees_costs_exactly_one_mp() {
    assert_eq!(turn_cost(0.0, deg(45.0), &shipped()), 1);
}

#[test]
fn ninety_degrees_costs_two_mp_not_one() {
    // ceil(90 / 45) = 2: пример «90 -> 1» рекона не сходится с его же формулой при пороге pi/4;
    // здесь выведенное верное значение.
    assert_eq!(turn_cost(0.0, deg(90.0), &shipped()), 2);
}

#[test]
fn ninety_one_degrees_costs_three_mp() {
    assert_eq!(turn_cost(0.0, deg(91.0), &shipped()), 3);
}

#[test]
fn one_hundred_eighty_degrees_costs_four_mp_the_documented_maximum() {
    assert_eq!(turn_cost(0.0, deg(180.0), &shipped()), 4);
}

#[test]
fn a_full_circle_costs_eight_mp_across_two_half_turns() {
    let inv = shipped();
    let first = turn_cost(0.0, deg(180.0), &inv);
    let second = turn_cost(deg(180.0), deg(360.0), &inv);
    assert_eq!(first + second, 8);
}

#[test]
fn a_single_call_spanning_a_full_circle_reduces_to_zero_not_eight() {
    // Разворот «на полный круг» смотрит туда же, что и без поворота: один вызов даёт `delta` 0, не
    // 8; «полный круг 8 MP» — про ДВА цепных вызова, не один.
    assert_eq!(turn_cost(0.0, deg(360.0), &shipped()), 0);
}

#[test]
fn turning_zero_degrees_costs_nothing() {
    assert_eq!(turn_cost(deg(10.0), deg(10.0), &shipped()), 0);
}

#[test]
fn turn_cost_wraps_the_short_way_around_zero() {
    // От 350° к 10° — поворот на 20° короткой стороной, не 340.
    assert_eq!(turn_cost(deg(350.0), deg(10.0), &shipped()), 1);
}

#[test]
fn turn_cost_threshold_is_pi_over_four_not_pi_over_two() {
    // Ловимая мутация: путаница константы `pi/360` из unit_inv с `pi/180` вдвое сократила бы шаги
    // MP на градус (цена 90-градусного поворота 2 → 1).
    let mut mutated = shipped();
    // Прямая имитация ошибки `pi/180`: порог pi/2 (90°) вместо pi/4.
    mutated.turn_angle_for_1mp = 180.0; // 180 * (pi/360) = pi/2 -- the buggy pi/180 threshold
    assert_eq!(turn_cost(0.0, deg(90.0), &shipped()), 2);
    assert_eq!(
        turn_cost(0.0, deg(90.0), &mutated),
        1,
        "sanity: this alternate threshold really does give a different answer"
    );
}

#[test]
fn simple_stand_to_guard_stand_is_free() {
    assert_eq!(
        stance_change_cost(Stance::SimpleStand, Stance::GuardStand, &shipped()),
        0
    );
    assert_eq!(
        stance_change_cost(Stance::GuardStand, Stance::SimpleStand, &shipped()),
        0
    );
}

#[test]
fn standing_to_crouching_costs_seven_mp_either_direction() {
    assert_eq!(
        stance_change_cost(Stance::SimpleStand, Stance::Crouch, &shipped()),
        7
    );
    assert_eq!(
        stance_change_cost(Stance::Crouch, Stance::GuardStand, &shipped()),
        7
    );
}

#[test]
fn the_same_stance_costs_nothing() {
    assert_eq!(
        stance_change_cost(Stance::Crouch, Stance::Crouch, &shipped()),
        0
    );
}

// `set_stance`/`can_crouch`: `sub_545FC0` с предпроверкой `sub_527F40`.

#[test]
fn crouching_from_standing_bills_exactly_mps_for_pose_change() {
    let change = set_stance(
        Stance::SimpleStand,
        Stance::Crouch,
        Some(100),
        true,
        &shipped(),
    );
    assert_eq!(
        change,
        StanceChange {
            stance: Stance::Crouch,
            changed: true,
            cost: 7,
            refused: None,
        }
    );
}

#[test]
fn standing_up_from_a_crouch_bills_the_same_seven_mp() {
    let change = set_stance(
        Stance::Crouch,
        Stance::SimpleStand,
        Some(100),
        true,
        &shipped(),
    );
    assert_eq!(change.stance, Stance::SimpleStand);
    assert!(change.changed);
    assert_eq!(change.cost, 7);
}

#[test]
fn asking_for_the_stance_a_body_is_already_in_is_free_and_is_not_a_change() {
    let change = set_stance(Stance::Crouch, Stance::Crouch, Some(100), true, &shipped());
    assert_eq!(
        change,
        StanceChange {
            stance: Stance::Crouch,
            changed: false,
            cost: 0,
            // НЕ отказ: тело уже присело, как и просили.
            refused: None,
        }
    );
}

#[test]
fn crossing_between_the_two_standing_sub_modes_changes_the_field_but_costs_nothing() {
    let change = set_stance(
        Stance::SimpleStand,
        Stance::GuardStand,
        // Намеренно НИЖЕ `mps_for_pose_change`: бесплатная смена не должна встречаться с гейтом `sub_527F40`.
        Some(0),
        true,
        &shipped(),
    );
    assert_eq!(change.stance, Stance::GuardStand);
    assert!(change.changed);
    assert_eq!(change.cost, 0);
    assert_eq!(change.refused, None);
}

#[test]
fn a_body_that_cannot_afford_seven_mp_does_not_change_stance_at_all() {
    for mp in 0..7 {
        let change = set_stance(
            Stance::SimpleStand,
            Stance::Crouch,
            Some(mp),
            true,
            &shipped(),
        );
        assert_eq!(
            change,
            StanceChange {
                // Поза ОСТАЁТСЯ: `sub_545FC0` не вызывается — в отличие от отказа подменой у `set_gait`.
                stance: Stance::SimpleStand,
                changed: false,
                cost: 0,
                refused: Some(StanceRefusal::NotEnoughMovePoints),
            },
            "{mp} MP must not buy a 7-MP pose change"
        );
    }
    // Ровно `mps_for_pose_change` достаточно: `sub_527F40` проверяет `mp >= 7`, не `mp > 7`.
    let change = set_stance(
        Stance::SimpleStand,
        Stance::Crouch,
        Some(7),
        true,
        &shipped(),
    );
    assert!(change.changed);
    assert_eq!(change.cost, 7);
}

/// ≙ sub_527f40.
#[test]
fn the_refusal_carries_the_originals_own_reason_code_three() {
    assert_eq!(
        StanceRefusal::NotEnoughMovePoints.reason_code(),
        Some(StanceRefusal::REASON_NOT_ENOUGH_MP)
    );
    assert_eq!(StanceRefusal::REASON_NOT_ENOUGH_MP, 3);
    // Вето скафандра в оригинале — состояние `enabled` кнопки, а не код отказа.
    assert_eq!(StanceRefusal::SuitForbidsCrouching.reason_code(), None);
}

#[test]
fn a_scuba_suit_forbids_crouching_but_never_standing_up() {
    assert!(!can_crouch(true));
    assert!(can_crouch(false));
    let refused = set_stance(
        Stance::SimpleStand,
        Stance::Crouch,
        Some(100),
        false,
        &shipped(),
    );
    assert_eq!(
        refused,
        StanceChange {
            stance: Stance::SimpleStand,
            changed: false,
            cost: 0,
            refused: Some(StanceRefusal::SuitForbidsCrouching),
        }
    );
    // `canCrouch` гейтит только направление ПРИСЕДА: костюмное тело, оказавшееся присевшим (скрипт,
    // сейв), обязано встать.
    let allowed = set_stance(
        Stance::Crouch,
        Stance::SimpleStand,
        Some(100),
        false,
        &shipped(),
    );
    assert!(allowed.changed);
    assert_eq!(allowed.cost, 7);
}

#[test]
fn the_mp_gate_is_checked_before_the_scuba_veto() {
    // Отказали бы оба; ПОРЯДОК определяет, какую причину сообщит вызывающий: `sub_527F40` идёт в
    // обработчике кнопки до `sub_545FC0`, а `sub_514AF0` сидит в ветке приседа `sub_545FC0` —
    // костюмное и бедное тело получает код 3 (`aiu_no_mps`).
    let change = set_stance(
        Stance::SimpleStand,
        Stance::Crouch,
        Some(0),
        false,
        &shipped(),
    );
    assert_eq!(change.refused, Some(StanceRefusal::NotEnoughMovePoints));
    // Когда баланс прошёл, отказывает скафандр.
    let change = set_stance(
        Stance::SimpleStand,
        Stance::Crouch,
        Some(7),
        false,
        &shipped(),
    );
    assert_eq!(change.refused, Some(StanceRefusal::SuitForbidsCrouching));
}

#[test]
fn a_body_this_port_keeps_no_balance_for_is_not_gated() {
    // `None` — «баланса для сравнения нет» (техника, торговец), а не «баланс ноль»: чтение как ноль
    // отказывало всем таким телам, пока `set_gait` писал поле.
    let change = set_stance(Stance::SimpleStand, Stance::Crouch, None, true, &shipped());
    assert!(change.changed);
    assert_eq!(change.stance, Stance::Crouch);
    // Цена всё равно СООБЩАЕТСЯ; списывать вызывающему не с чего.
    assert_eq!(change.cost, 7);
    assert_eq!(change.refused, None);
}

fn person(sys_name: &str, strength: i32, dexterity: i32) -> crate::logic::people::PersonInfo {
    use crate::logic::people::PersonRole;
    crate::logic::people::PersonInfo {
        sys_name: sys_name.to_owned(),
        name: sys_name.to_owned(),
        role: PersonRole::Hero,
        health: 100,
        strength,
        dexterity,
        reaction: 0,
        accuracy: 0,
        morale: 0,
        wisdom: 0,
        mechanics: 0,
        sight_radius: 0,
        sight_angle: 0,
        experience: 0,
        flame_res: 0,
        electric_res: 0,
        shock_res: 0,
        base_levelup: 0,
        levelup_rise: 0,
        fibre: 0.0,
        force: "player".to_owned(),
        description: None,
        animations: String::new(),
        skin: String::new(),
        suits: [String::new(), String::new(), String::new(), String::new()],
        scuba: None,
        danger_points: 0,
        shot_bones: Vec::new(),
        view_bone: String::new(),
        rank: 0,
        cannot_dismiss: false,
        can_swap: false,
        can_use_scuba: false,
        ai_min_damage: 0.5,
        ai_min_accuracy: 70,
    }
}

fn placed(person: &str, items: Vec<(&'static str, Vec<String>)>) -> PlacedCharacter {
    PlacedCharacter {
        person: person.to_owned(),
        section: crate::logic::spawn::Section::People,
        hex: 0,
        position: [0.0; 3],
        facing_degrees: 0.0,
        team: "player".to_owned(),
        label: String::new(),
        zone: String::new(),
        record: 1,
        items,
    }
}

fn common(sys_name: &str) -> crate::logic::items::ItemCommon {
    crate::logic::items::ItemCommon {
        sys_name: sys_name.to_owned(),
        name: sys_name.to_owned(),
        basic_cost: 0,
        item_model: String::new(),
        item_shader: String::new(),
        item_width: 0,
        item_height: 0,
        description: String::new(),
    }
}

/// Стандартные таблицы предметов: оружие (`du`, вес `0.4`), броня (`light_armor`, вес `2.5`) и
/// патроны (`du_shell`, без колонки `weight`, как в настоящем `ammunition.txt`).
fn fixture_items() -> ItemTables {
    use crate::logic::items::{AmmoInfo, ArmorInfo, DamageType, WeaponInfo};
    let mut items = ItemTables::default();
    items.weapons.insert(
        "du".to_owned(),
        WeaponInfo {
            common: common("du"),
            weight: 0.4,
            min_rank: 0,
            hold_type: String::new(),
            strength: 0,
            wisdom: 0,
            caliber: 0.0,
            qty_in_aim_shot: 0,
            qty_in_auto_shot: 0,
            mp_to_shot: 0,
            mp_to_reload: 0,
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: DamageType::None,
            additional_damage_type: DamageType::None,
            range: 0,
            basic_quality: 0,
            basic_accuracy_percent: 0,
            shot_sound: String::new(),
            autoshot_sound: String::new(),
            ammo_load_sound: String::new(),
            hold_model: String::new(),
            flash_effect_name: String::new(),
            barrel: None,
            shell: None,
            max_scatter: 0,
        },
    );
    items.armors.insert(
        "light_armor".to_owned(),
        ArmorInfo {
            common: common("light_armor"),
            weight: 2.5,
            min_rank: 0,
            armor_type: String::new(),
            strength: 0,
            slots: 0,
            body: 1.0,
            legs: 1.0,
            hands: 1.0,
            head: 1.0,
            rear_amplify: 1.0,
            mp_to_activate: 0,
            suit: String::new(),
        },
    );
    items.ammunition.insert(
        "du_shell".to_owned(),
        AmmoInfo {
            common: common("du_shell"),
            caliber: 0.0,
            shells_effect: String::new(),
            basic_damage: 0,
            additional_damage: 0,
            basic_damage_type: DamageType::None,
            additional_damage_type: DamageType::None,
            range: 0,
            falloff_level: 0,
            damage_falloff: 0,
            basic_quality: 0,
            damage_radius: 0.0,
            trace_effect: String::new(),
            hit_effect: String::new(),
        },
    );
    items
}

/// [`ItemSets`] из строк `item_sets.txt` — форма, которую называет ячейка снаряжения
/// `Scripts/Spawn/`: `du_set` — оружие с патронами, `armor_set` — броня, `mixed_set` — только
/// патроны/ключи/деньги (невзвешиваемо),
/// `broken_set` — строка, которую не разбирает и оригинал (`set_body`/`set_knee_left`, `logic::item_sets`).
fn fixture_sets() -> ItemSets {
    let table = crate::data::table::Table::parse(
        "item_sets.txt",
        "sys_name\tcontent\tcaliber\tdescription\r\n\
             du_set\tweapon(du, du_shell, 10)\t\t\r\n\
             armor_set\tarmor(light_armor)\t\t\r\n\
             mixed_set\tammo(du_shell, 20) key(old_key) money(500)\t\t\r\n\
             broken_set\tequip(medic_toolkit)\t\t\r\n"
            .as_bytes(),
    )
    .expect("parse");
    ItemSets::from_table(&table)
}

#[test]
fn character_movement_expands_equipment_cells_through_item_sets_not_bare_sys_names() {
    let mut people = PeopleTables::default();
    people
        .people
        .insert("hacker".to_owned(), person("hacker", 40, 75));
    let items = fixture_items();
    let sets = fixture_sets();

    // Каждая ячейка — КЛЮЧ `item_sets.txt` (`du_set`, `armor_set`, `mixed_set`), как в
    // `Scripts/Spawn/*.txt`, а не сырые `sys_name` (`du`, `light_armor`), как до исправления.
    let body = placed(
        "hacker",
        vec![
            ("hands", vec!["du_set".to_owned()]),
            ("body", vec!["armor_set".to_owned()]),
            ("implants", vec!["mixed_set".to_owned()]),
        ],
    );

    let movement = character_movement(
        &body,
        &people,
        &items,
        &sets,
        &shipped(),
        Stance::SimpleStand,
        Gait::Walk,
        0,
    )
    .expect("hacker resolves against people.txt");

    // `du_set` раскрывается в ОРУЖИЕ `du` (вес 0.4) и его патроны (без веса); `armor_set` — в
    // `light_armor` (2.5); `mixed_set` полностью невзвешиваем.
    assert_eq!(movement.carried_weight, 0.4 + 2.5);
    assert_eq!(
        movement.unweighed_items,
        ["ammo(du_shell)", "key(old_key)", "money(500)"]
    );
    assert_eq!(movement.mp_per_hex, 4); // dexterity 75, walking upright
    assert_eq!(movement.dexterity, 75);
    assert_eq!(movement.strength, 40);
}

#[test]
fn character_movement_falls_back_to_a_bare_sys_name_when_the_cell_is_not_a_set_key() {
    // Рукописная/модовая ячейка с сырым `sys_name` из `weapons.txt` (в данных 0 таких): запасной
    // путь обязан взвесить, а не молча потерять.
    let mut people = PeopleTables::default();
    people
        .people
        .insert("hacker".to_owned(), person("hacker", 40, 75));
    let items = fixture_items();
    let sets = fixture_sets(); // does not carry a "du" row -- only "du_set" does.

    let body = placed("hacker", vec![("hands", vec!["du".to_owned()])]);
    let movement = character_movement(
        &body,
        &people,
        &items,
        &sets,
        &shipped(),
        Stance::SimpleStand,
        Gait::Walk,
        0,
    )
    .expect("hacker resolves against people.txt");

    assert_eq!(movement.carried_weight, 0.4);
    assert!(movement.unweighed_items.is_empty());
}

#[test]
fn character_movement_diagnoses_an_unparsed_set_and_an_unknown_one() {
    let mut people = PeopleTables::default();
    people
        .people
        .insert("hacker".to_owned(), person("hacker", 40, 75));
    let items = fixture_items();
    let sets = fixture_sets();

    let body = placed(
        "hacker",
        vec![(
            "implants",
            vec!["broken_set".to_owned(), "does_not_exist".to_owned()],
        )],
    );
    let movement = character_movement(
        &body,
        &people,
        &items,
        &sets,
        &shipped(),
        Stance::SimpleStand,
        Gait::Walk,
        0,
    )
    .expect("hacker resolves against people.txt");

    assert_eq!(movement.carried_weight, 0.0);
    assert_eq!(
        movement.unweighed_items,
        ["unparsed_set(broken_set)", "unknown_set(does_not_exist)"]
    );
}

// `can_run`/`set_gait`/`wears_scuba`: `sub_514A70` и `sub_545F70`.

#[test]
fn a_body_with_a_run_clip_and_no_scuba_may_run() {
    assert!(can_run(false, WeaponClass::Pistol, 1));
}

#[test]
fn an_empty_run_cell_vetoes_running() {
    // 10 видов без строки `Run` вовсе и каждая `-`-клетка в тех, где она есть.
    assert!(!can_run(false, WeaponClass::Pistol, 0));
}

#[test]
fn scuba_vetoes_running_even_with_a_run_clip_available() {
    // ПЕРВЫЙ тест `sub_514A70`, единственный общий с `canCrouch` (`sub_514AF0`).
    assert!(!can_run(true, WeaponClass::Pistol, 3));
}

#[test]
fn autocannon_and_rocket_veto_running_even_where_the_clip_exists() {
    // `Simple Stand`/`Autocannon`/`Run` у `big_rat.txt` ЗАПОЛНЕНА: только член класса держит порт
    // согласным с `sub_514A70`; мутация без него проходит все остальные тесты модуля.
    assert!(!can_run(false, WeaponClass::Autocannon, 3));
    assert!(!can_run(false, WeaponClass::Rocket, 3));
    // `Cannon` в этом списке НЕТ: `sub_514A70` проверяет только 4 и 5.
    assert!(can_run(false, WeaponClass::Cannon, 3));
}

#[test]
fn requesting_run_when_it_is_vetoed_yields_a_walk_not_a_refusal() {
    // `sub_545F70`: `result = 2`, поле ПИШЕТСЯ — вызывающий получает идущее тело, не ошибку.
    let change = set_gait(Gait::Walk, Gait::Run, false);
    assert_eq!(change.gait, Gait::Walk);
    assert!(!change.changed, "walking body asked to run stays walking");
    assert!(change.vetoed);
}

#[test]
fn a_veto_walks_a_body_that_was_already_running() {
    // Путь перепроверки (`sub_520290` гонит её после смены снаряжения): что бы ни держало поле,
    // `!canRun` форсирует `2`, и ЭТО настоящая смена.
    let change = set_gait(Gait::Run, Gait::Run, false);
    assert_eq!(change.gait, Gait::Walk);
    assert!(change.changed);
    assert!(change.vetoed);
}

#[test]
fn switching_to_run_is_a_change_switching_to_it_twice_is_not() {
    // `sub_545F70`: `if (v4 && v3 != result)` — событие `0x17` только за НАСТОЯЩУЮ смену.
    let first = set_gait(Gait::Walk, Gait::Run, true);
    assert_eq!(first.gait, Gait::Run);
    assert!(first.changed);
    assert!(!first.vetoed);

    let second = set_gait(first.gait, Gait::Run, true);
    assert_eq!(second.gait, Gait::Run);
    assert!(
        !second.changed,
        "asking for the gait a body is already in is not a change"
    );
    assert!(!second.vetoed);
}

#[test]
fn switching_back_to_walk_is_a_change_and_is_never_vetoed() {
    let change = set_gait(Gait::Run, Gait::Walk, false);
    assert_eq!(change.gait, Gait::Walk);
    assert!(change.changed);
    assert!(
        !change.vetoed,
        "a veto is about REFUSING a run, and nothing refuses a walk"
    );
}

#[test]
fn walk_is_the_default_gait() {
    assert_eq!(Gait::default(), Gait::Walk);
}

/// Слот `body` называет строку `item_sets.txt`, чья броня имеет `suit` = `scuba` — форма `armor_5`
/// = `armor (mars_dril_m2)`.
#[test]
fn wears_scuba_reads_the_suit_column_through_the_item_set_expansion() {
    let mut items = fixture_items();
    let scuba = {
        let mut armor = items.armors["light_armor"].clone();
        armor.common = common("space_armor");
        armor.suit = SCUBA_SUIT.to_owned();
        armor
    };
    items.armors.insert("space_armor".to_owned(), scuba);
    let sets = crate::data::table::Table::parse(
        "item_sets.txt",
        "sys_name\tcontent\tcaliber\tdescription\r\n\
             armor_set\tarmor(light_armor)\t\t\r\n\
             scuba_set\tarmor(space_armor)\t\t\r\n"
            .as_bytes(),
    )
    .map(|table| ItemSets::from_table(&table))
    .expect("parse");

    let plain = placed("hacker", vec![("body", vec!["armor_set".to_owned()])]);
    assert!(!wears_scuba(&plain, &items, &sets));

    let diver = placed("hacker", vec![("body", vec!["scuba_set".to_owned()])]);
    assert!(wears_scuba(&diver, &items, &sets));

    // СЛОТ важен: `sub_514A70` читает `slot[+8]` (надетая броня), а не рюкзак.
    let carrying = placed("hacker", vec![("backpack", vec!["scuba_set".to_owned()])]);
    assert!(
        !wears_scuba(&carrying, &items, &sets),
        "a scuba suit in the backpack is not being worn"
    );
}

#[test]
fn wears_scuba_also_reads_a_bare_armors_txt_sys_name() {
    let mut items = fixture_items();
    let scuba = {
        let mut armor = items.armors["light_armor"].clone();
        armor.common = common("space_armor");
        armor.suit = SCUBA_SUIT.to_owned();
        armor
    };
    items.armors.insert("space_armor".to_owned(), scuba);
    let sets = ItemSets::default();
    let diver = placed("hacker", vec![("body", vec!["space_armor".to_owned()])]);
    assert!(wears_scuba(&diver, &items, &sets));
}

#[test]
fn running_reprices_a_hex_exactly_as_mp_per_hex_says_it_should() {
    // Единственное число, через которое видна смена походки: ловкость 75 ходит по 4 MP/гекс и бежит
    // по 3 (`hex_cost_run_factor = 1.31`).
    let inv = shipped();
    let walking = mp_per_hex(75, Stance::SimpleStand, Gait::Walk, &inv);
    let running = mp_per_hex(75, Stance::SimpleStand, Gait::Run, &inv);
    assert_eq!((walking, running), (4, 3));
    assert!(running < walking);
}

#[test]
fn character_movement_is_none_for_a_person_name_absent_from_people_txt() {
    let people = PeopleTables::default();
    let items = ItemTables::default();
    let sets = ItemSets::default();
    let body = placed("nobody", Vec::new());
    assert_eq!(
        character_movement(
            &body,
            &people,
            &items,
            &sets,
            &shipped(),
            Stance::SimpleStand,
            Gait::Walk,
            0
        ),
        None
    );
}
