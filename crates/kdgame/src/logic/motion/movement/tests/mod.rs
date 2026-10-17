use super::*;
use crate::model::skel::{Bone, PositionKey, RotationKey, Skel, Track};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

fn root_motion_clip(duration: f32, displacement: Vec3) -> Clip {
    let skel = Skel {
        version: 0x8001,
        root: Track {
            rotation: vec![],
            position: vec![
                PositionKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                PositionKey {
                    time: duration,
                    x: displacement.x,
                    y: displacement.y,
                    z: displacement.z,
                },
            ],
        },
        bones: vec![Bone {
            name: "Bip01".to_owned(),
            track: Track {
                rotation: vec![RotationKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    w: 1.0,
                }],
                position: vec![PositionKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                }],
            },
        }],
    };
    Clip::from_skel(skel)
}

#[test]
fn walking_speed_matches_the_root_displacement_over_real_elapsed_time() {
    // duration=4.0 (временная область самого клипа), displacement=(0,10,0), anispeed=2.0 → реальные
    // секунды = 4.0 / 2.0 = 2.0, скорость = 10.0 / 2.0 = 5.0.
    let clip = root_motion_clip(4.0, Vec3::new(0.0, 10.0, 0.0));
    let speed = walking_speed(&clip, 2.0);
    assert!((speed - 5.0).abs() < 1.0e-5, "speed={speed}");
}

#[test]
fn walking_speed_scales_linearly_with_anispeed() {
    let clip = root_motion_clip(4.0, Vec3::new(0.0, 10.0, 0.0));
    let slow = walking_speed(&clip, 1.0);
    let fast = walking_speed(&clip, 4.0);
    assert!((fast - slow * 4.0).abs() < 1.0e-4, "{slow} vs {fast}");
}

#[test]
fn walking_speed_is_zero_for_a_non_positive_anispeed_or_duration() {
    let clip = root_motion_clip(4.0, Vec3::new(0.0, 10.0, 0.0));
    assert_eq!(walking_speed(&clip, 0.0), 0.0);
    assert_eq!(walking_speed(&clip, -1.0), 0.0);
    let zero_duration = root_motion_clip(0.0, Vec3::new(0.0, 10.0, 0.0));
    assert_eq!(walking_speed(&zero_duration, 2.0), 0.0);
}

#[test]
fn control_points_are_midpoints_for_every_hex_but_the_last_which_is_exact() {
    let start = Vec3::new(-1.0, 0.0, 0.0);
    let centers = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(2.0, 0.0, 0.0),
    ];
    let spline = Spline::build(start, &centers);
    let points = spline.control_points();
    // start, mid(start,c0), mid(c0,c1), mid(c1,c2), точный c2 — 5 записей для 3 гексов.
    assert_eq!(points.len(), 5);
    assert_eq!(points[0], start);
    assert_eq!(points[1], midpoint(start, centers[0]));
    assert_eq!(points[2], midpoint(centers[0], centers[1]));
    assert_eq!(points[3], midpoint(centers[1], centers[2]));
    assert_eq!(
        points[4], centers[2],
        "the last control point is EXACT, not a midpoint"
    );
    // Мутация «точный центр у каждого гекса, а не только у последнего» дала бы
    // `points[1]`/`[2]`/`[3]` равными `centers[0]`/`[1]`/`[2]`.
    assert_ne!(points[1], centers[0]);
    assert_ne!(points[2], centers[1]);
    assert_ne!(points[3], centers[2]);
}

#[test]
fn a_single_hex_path_has_exactly_three_control_points() {
    let start = Vec3::new(0.0, -1.0, 0.0);
    let centers = [Vec3::new(0.0, 0.0, 0.0)];
    let spline = Spline::build(start, &centers);
    assert_eq!(spline.control_points().len(), 3);
    assert_eq!(spline.control_points()[0], start);
    assert_eq!(spline.control_points()[2], centers[0]);
}

/// Тест, который проваливает наивная «ломаная через центры гексов»: на L-образном пути точный центр
/// внутреннего гекса ни разу не оказывается рядом ни с одним сэмплом сплайна (у ломаной на нём
/// острый угол, и сэмпл лёг бы точно на центр).
#[test]
fn the_spline_never_passes_through_an_interior_hexs_own_centre() {
    let start = Vec3::new(-1.0, 0.0, 0.0);
    let corner = Vec3::new(0.0, 0.0, 0.0);
    let centers = [corner, Vec3::new(0.0, 1.0, 0.0)];
    let spline = Spline::build(start, &centers);
    let mut closest = f32::MAX;
    let mut s = 0.0;
    while s <= spline.length() {
        closest = closest.min(spline.sample(s).distance(corner));
        s += 0.01;
    }
    assert!(
        closest > 0.1,
        "the spline came within {closest} of the interior hex's own centre -- expected a \
             corner-cut margin, not a polyline vertex sitting on top of it"
    );
}

#[test]
fn arc_length_is_monotonic_and_sample_reaches_both_ends_exactly() {
    let start = Vec3::new(-1.0, 0.0, 0.0);
    let centers = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(3.0, 1.0, 0.0),
    ];
    let spline = Spline::build(start, &centers);
    assert_eq!(spline.sample(0.0), start);
    assert_eq!(spline.sample(spline.length()), *centers.last().unwrap());

    let mut previous_distance_from_start = -1.0f32;
    let mut s = 0.0;
    while s <= spline.length() {
        let distance = spline.sample(s).distance(start);
        // Не строго возрастает от точки к точке (кривая может ненадолго сложиться на остром углу);
        // фиксируется более слабый, но содержательный факт — поздние сэмплы не ближе к самому
        // старту, чем предыдущий, на этой фикстуре (уход наружу без возврата к началу).
        assert!(distance >= previous_distance_from_start - 1.0e-4);
        previous_distance_from_start = distance;
        s += 0.05;
    }
}

#[test]
fn sample_clamps_outside_the_zero_to_length_range() {
    let spline = Spline::build(Vec3::ZERO, &[Vec3::new(1.0, 0.0, 0.0)]);
    assert_eq!(spline.sample(-5.0), spline.sample(0.0));
    assert_eq!(
        spline.sample(spline.length() + 5.0),
        spline.sample(spline.length())
    );
}

/// Сравнение с ЛИТЕРАЛОМ (`24 deg` в радианах), а не с `TURN_RATE_RADIANS_PER_SEC * 0.1`: ожидание
/// из самой проверяемой константы тавтологично (мутация константы сдвинула бы обе стороны вместе) —
/// ловушка, которую уже обходят тесты `logic::idle`. `240 deg/s * 0.1s = 24 deg`.
#[test]
fn step_turn_moves_at_exactly_the_measured_rate() {
    let (heading, reached) = step_turn(0.0, PI, 0.1, 1.0);
    assert!(!reached);
    let expected_24_degrees = 24.0_f32.to_radians();
    assert!((heading - expected_24_degrees).abs() < 1.0e-4, "{heading}");
}

/// Та же дисциплина «литерал, не константа»: `240 deg/s * 0.1s * anispeed 2.0 = 48 deg`.
#[test]
fn step_turn_scales_with_anispeed() {
    let (heading, _) = step_turn(0.0, PI, 0.1, 2.0);
    let expected_48_degrees = 48.0_f32.to_radians();
    assert!((heading - expected_48_degrees).abs() < 1.0e-4, "{heading}");
}

#[test]
fn step_turn_snaps_instantly_under_five_degrees() {
    let target = 0.04; // ~2.3 deg, well under the 5 deg snap threshold
    let (heading, reached) = step_turn(0.0, target, 0.001, 1.0);
    assert!(reached);
    assert_eq!(heading, normalize_angle(target));
}

#[test]
fn step_turn_does_not_snap_at_exactly_six_degrees() {
    let target = 6.0_f32.to_radians();
    let (_, reached) = step_turn(0.0, target, 0.001, 1.0);
    assert!(!reached, "6 degrees is outside the 5 degree snap threshold");
}

#[test]
fn step_turn_picks_the_shorter_arc_both_directions() {
    // Цель впереди (положительное направление): курс растёт.
    let (ahead, _) = step_turn(0.0, FRAC_PI_2, 0.01, 1.0);
    assert!(ahead > 0.0 && ahead < FRAC_PI_2);
    // Цель позади (отрицательное, короткий путь): курс убывает (оборачиваясь к TAU, чуть меньше
    // полного оборота), а не растёт к +pi/2 длинным путём.
    let (behind, _) = step_turn(0.0, -FRAC_PI_2, 0.01, 1.0);
    let expected_short_step = -TURN_RATE_RADIANS_PER_SEC * 0.01;
    assert!(
        (behind - normalize_angle(expected_short_step)).abs() < 1.0e-4,
        "expected the short way (negative direction), got {behind}"
    );
}

#[test]
fn step_turn_wraps_the_short_way_across_the_zero_boundary() {
    // Текущий курс около 2*pi, цель около 0 — короткий путь ВПЕРЁД (возрастание с оборотом через
    // TAU к нулю), а не назад по всему кругу.
    let current = TAU - 0.05;
    let target = 0.05;
    let (heading, _) = step_turn(current, target, 0.001, 1.0);
    // Шаг идёт к цели КОРОТКИМ путём: новый курс как знаковая дельта от `current` положителен и мал
    // (не большой отрицательный скачок).
    let delta = signed_delta(current, heading);
    assert!(
        delta > 0.0,
        "expected a forward (short-way) step, got delta {delta}"
    );
    assert!(delta < 0.01, "step too large for one 0.001s tick: {delta}");
}

#[test]
fn step_turn_reached_reports_target_exactly_not_a_clamped_approach() {
    let (heading, reached) = step_turn(0.0, 0.03, 10.0, 1.0);
    assert!(reached);
    assert_eq!(heading, normalize_angle(0.03));
}

/// Прямая из 5 гексов с шагом в единицу, старт за единицу до гекса 0: каждая средняя контрольная
/// точка — на чистом полуцелом, а предвыравнивание `facing` по курсу первого сегмента пропускает
/// фазу поворота, так что тесты рассуждают о ходьбе в изоляции.
fn straight_line_centers() -> (Vec3, [Vec3; 5]) {
    let start = Vec3::new(-1.0, 0.0, 0.0);
    let centers = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(2.0, 0.0, 0.0),
        Vec3::new(3.0, 0.0, 0.0),
        Vec3::new(4.0, 0.0, 0.0),
    ];
    (start, centers)
}

fn start_pre_aligned(
    start: Vec3,
    centers: &[Vec3],
    mp: i32,
    mp_per_hex: i32,
    speed: f32,
) -> MovingBody {
    start_pre_aligned_with_accounting(start, centers, mp, mp_per_hex, speed, true)
}

fn start_pre_aligned_with_accounting(
    start: Vec3,
    centers: &[Vec3],
    mp: i32,
    mp_per_hex: i32,
    speed: f32,
    mp_accounting_enabled: bool,
) -> MovingBody {
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    // Все центры лежат по +X от `start`, курс первого сегмента — `+X`, т.е. ХРАНИМЫЙ курс `pi/2`, а
    // не `0` (инвариант `crate::logic::facing`: хранимый = курс плюс четверть оборота). Тело
    // стартует уже так повёрнутым и в поворот не входит.
    MovingBody::start(
        start,
        FRAC_PI_2,
        &path,
        center_of,
        mp,
        mp_per_hex,
        false, // not overloaded -- `overloaded_starts_no_walk_at_all` covers the other case
        mp_accounting_enabled,
        true, // the order carries a limiter -- `a_scripted_walk_*` covers the other case
        speed,
        1.0,
    )
    .expect("valid inputs")
}

/// Прогоняет тело до остановки (прибытие или кончился живой баланс) под огромным `dt`.
fn walk_to_a_stop(body: &mut MovingBody) {
    for _ in 0..100 {
        if body.is_arrived() {
            return;
        }
        body.advance(0.5);
    }
    panic!("the walk never finished");
}

#[test]
fn a_pre_aligned_body_starts_walking_immediately_not_turning() {
    let (start, centers) = straight_line_centers();
    let body = start_pre_aligned(start, &centers, 100, 4, 2.0);
    assert_eq!(body.progress(), Progress::Walking);
}

#[test]
fn advancing_by_dt_moves_speed_times_dt_of_arc_length_before_the_first_milestone() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 100, 4, 2.0);
    // Первая веха (контрольная середина гекса 0) в 1.0 единицы дуги впереди (start=-1,
    // midpoint(start,c0)=-0.5, внутри 0.5) — далеко за 0.1*2.0=0.2, этот тик её не пересекает.
    body.advance(0.1);
    let moved = body.position().distance(start);
    assert!((moved - 0.2).abs() < 1.0e-4, "moved={moved}");
    assert_eq!(body.hexes_traveled(), 0);
}

#[test]
fn nodes_are_crossed_in_order_and_snapped_to_the_exact_hex_centre() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 100, 4, 4.0);
    // Скорость 4.0, dt 1.0 → 4.0 единицы дуги за тик, с запасом покрывает первые вехи (док модуля:
    // «берётся максимум продвижения»).
    body.advance(1.0);
    assert!(body.hexes_traveled() >= 1);
    // Какой бы гекс ни пересекли последним за тик, позиция на первом пересечении (задолго до конца
    // 4.0-единичного тика) была точным центром этого гекса — проверяется повтором с тиком,
    // садящимся ровно на первую веху.
    let mut precise = start_pre_aligned(start, &centers, 100, 4, 4.0);
    // Веха гекса 0 — контрольная точка индекса 1, mid(start, c0) = -0.5, длина дуги от start (-1.0)
    // до -0.5 — 0.5 (mid(c0, c1) — веха уже гекса 1).
    let first_milestone = 0.5;
    precise.advance(first_milestone / 4.0);
    assert_eq!(precise.hexes_traveled(), 1);
    assert_eq!(
        precise.position(),
        centers[0],
        "must snap to the EXACT centre, not the midpoint"
    );
}

#[test]
fn the_live_balance_runs_out_mid_route_and_the_body_stops_there_with_the_remainder_intact() {
    // mp=14, mp_per_hex=4: тело входит в гекс 1 (mp 10), 2 (mp 6), 3 (mp 2) и затем отвергается
    // StepLimitDrv (`2 / 4 == 0`) — 3 из 5 гексов, `14 mod 4 == 2` MP ОСТАЁТСЯ (следствие
    // `sub_5BBA40`: остаток не сгорает, остаётся на поворот или `use`).
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 14, 4, 100.0);
    assert_eq!(
        body.path().len(),
        5,
        "the route is built WHOLE -- the original never truncates it up front (sub_5BBA40)"
    );

    walk_to_a_stop(&mut body);
    assert_eq!(body.hexes_traveled(), 3);
    assert_eq!(
        body.position(),
        centers[2],
        "must stop on the 3rd hex, not the 5th"
    );
    assert_eq!(body.mp_spent(), 12);
    assert_eq!(
        body.mp_remaining(),
        2,
        "`MP mod price` must survive the walk, not be zeroed out by it"
    );
}

/// Порядок `sub_5BBA40`: списать за только что вошедший гекс, ЗАТЕМ спросить `StepLimitDrv`, потянет ли ещё.
/// При балансе, кратном цене, реализация, спросившая на шаг раньше или позже, даст 2 или 4 гекса;
/// ровно `mp / price` даёт только порядок оригинала.
#[test]
fn a_balance_that_is_an_exact_multiple_of_the_price_buys_exactly_that_many_hexes() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 12, 4, 100.0);
    walk_to_a_stop(&mut body);
    assert_eq!(body.hexes_traveled(), 3, "12 / 4 == 3, not 2 and not 4");
    assert_eq!(body.position(), centers[2]);
    assert_eq!(body.mp_remaining(), 0);
}

/// Боевой гейт `sub_518DF0` через ходока: вне боя НИЧЕГО не списывается, `MP / price` у
/// `StepLimitDrv` никогда не падает до нуля, проходится ВЕСЬ маршрут.
#[test]
fn out_of_combat_the_whole_route_is_walked_and_not_one_point_is_spent() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned_with_accounting(start, &centers, 14, 4, 100.0, false);
    walk_to_a_stop(&mut body);
    assert_eq!(
        body.hexes_traveled(),
        5,
        "out of combat the affordability question is never asked at all"
    );
    assert_eq!(body.position(), centers[4]);
    assert_eq!(body.mp_remaining(), 14, "the balance must be untouched");
}

/// Ветка [`MovingBody::affordable_hexes`] вне боя, которую ревью принял за недостижимую по значению.
/// Достижима: вне боя ходок проходит весь маршрут при любом балансе, значит число, которое
/// вызывающий СООБЩАЕТ, должно быть всем остатком — одного `hex_budget` недостаточно (недосообщит).
/// `14` MP при `4` MP/гекс делится на `3`, а тело проходит все `5`.
#[test]
fn affordable_hexes_is_the_whole_route_out_of_combat_however_small_the_balance() {
    let (start, centers) = straight_line_centers();
    let mut out_of_combat = start_pre_aligned_with_accounting(start, &centers, 14, 4, 100.0, false);
    assert_eq!(
        movepoints::hex_budget(14, 4, false),
        3,
        "the arithmetic this branch deliberately does NOT report out of combat"
    );
    assert_eq!(out_of_combat.affordable_hexes(), 5);
    // ...и предсказанная ходьба — та, что происходит на самом деле.
    walk_to_a_stop(&mut out_of_combat);
    assert_eq!(out_of_combat.hexes_traveled(), 5);
    assert_eq!(
        out_of_combat.affordable_hexes(),
        0,
        "nothing left of the route"
    );

    // То же тело В бою — случай `hex_budget`, и два ответа здесь обязаны различаться, иначе тест
    // прошёл бы на ходоке, вообще игнорирующем режим.
    let in_combat = start_pre_aligned(start, &centers, 14, 4, 100.0);
    assert_eq!(in_combat.affordable_hexes(), 3);
}

/// Каждый гекс маршрута оценивается по ОДНОЙ цене, с которой собран ходок (`sub_5AD870` пишет
/// `mp_per_hex` в `UpdateMPDrv+12` один раз). Половину про СНИМОК этот тест доказать не может (на
/// уровне никто не переписывает цену); её проверяет `tests/logic_movement.rs`
/// (`a_gait_change_halfway_through_a_walk_does_not_reprice_the_route_under_way`).
#[test]
fn every_hex_of_a_route_is_billed_at_the_price_the_mover_was_built_with() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 100, 4, 100.0);
    assert_eq!(body.mp_per_hex(), 4);
    walk_to_a_stop(&mut body);
    assert_eq!(body.hexes_traveled(), 5);
    assert_eq!(
        body.mp_remaining(),
        100 - 5 * 4,
        "every one of the 5 hexes was billed at the SAME price"
    );
}

#[test]
fn mp_spent_is_proportional_to_hexes_traveled_not_a_flat_one_time_charge() {
    // Мутация «MP списан один раз вместо каждого гекса»: если бы `mp_spent` выродился в плоскую
    // `mp_per_hex` независимо от `hexes_traveled`, после 2 гексов было бы 4, а не 8.
    let (start, centers) = straight_line_centers();
    // Малая скорость и малый dt, чтобы каждый тик пересекал не больше одной вехи с шагом ~1: иначе
    // один большой тик перескочил бы больше двух гексов.
    let mut body = start_pre_aligned(start, &centers, 100, 4, 4.0);
    for _ in 0..1000 {
        if body.hexes_traveled() >= 2 {
            break;
        }
        body.advance(0.01);
    }
    assert_eq!(body.hexes_traveled(), 2);
    assert_eq!(body.mp_spent(), 8);
}

/// Гейт первого шага `sub_5BB8B0`: `head->slot2` спрашивается ДО списания, ответ `0` возвращает
/// тело на его гекс — не потянувший гекс проходит НОЛЬ, а не один «бесплатный». Своего боевого
/// члена у гейта нет (`sub_581A90`/`sub_5C03E0` не зовут `sub_5C3800`), он действует в обоих
/// режимах.
#[test]
fn a_balance_that_cannot_pay_for_a_single_hex_starts_no_walk_at_all() {
    let (start, centers) = straight_line_centers();
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 0, 4, false, true, true, 2.0, 1.0)
            .is_none(),
        "no MP at all"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 2, 4, false, true, true, 2.0, 1.0)
            .is_none(),
        "2 MP does not buy a 4 MP hex"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 2, 4, false, false, true, 2.0, 1.0)
            .is_none(),
        "and the gate has no combat term: sub_581A90 refuses out of combat just the same"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 4, 4, false, true, true, 2.0, 1.0)
            .is_some(),
        "exactly one hex's worth is enough to set off"
    );
}

/// Другая половина `sub_581A90`: `carried_weight > max_weight` обнуляет бюджет ещё до деления MP,
/// поэтому тот же гейт первого шага отвергает перегруженное тело, даже когда баланса хватило бы на
/// весь маршрут много раз.
#[test]
fn an_overloaded_body_starts_no_walk_at_all_however_much_mp_it_holds() {
    let (start, centers) = straight_line_centers();
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 1000, 4, true, true, true, 2.0, 1.0)
            .is_none(),
        "1000 MP at 4 MP/hex, but overloaded"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 1000, 4, true, false, true, 2.0, 1.0)
            .is_none(),
        "and out of combat too -- sub_581A90 has no combat gate"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 1000, 4, false, true, true, 2.0, 1.0)
            .is_some(),
        "the SAME body, not overloaded, walks"
    );
}

/// Приказ без ограничителя очков никто не отвергает: `PoL::MovePersonAct::start` (`0x633810`)
/// отдаёт `sub_5AD870` слово `0x80020` без `StepLimitDrv` (`0x8`), `MPLimitDrv` (`0x4`) и
/// `UpdateMPDrv` (`0x1`; [`crate::logic::activity::DRV_MOVE_POINT_LIMITERS`]). Оба отказа двух
/// тестов выше перепрогнаны с выключенным ограничителем.
#[test]
fn a_scripted_walk_carries_no_limiter_and_is_refused_by_nothing() {
    let (start, centers) = straight_line_centers();
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 0, 4, false, false, false, 2.0, 1.0)
            .is_some(),
        "0 MP: the first-step gate is StepLimitDrv, and the script's word has none"
    );
    assert!(
        MovingBody::start(start, 0.0, &path, center_of, 1000, 4, true, false, false, 2.0, 1.0)
            .is_some(),
        "overloaded: the same gate, the same absent decorator"
    );

    // ...и проходится ВЕСЬ маршрут с нетронутым балансом на маршруте, недоступном телу: 4 MP при 4
    // MP/гекс покупают ровно один гекс по слову игрока.
    let mut body = MovingBody::start(
        start, 0.0, &path, center_of, 4, 4, false, false, false, 2.0, 1.0,
    )
    .expect("a scripted walk starts");
    for _ in 0..2000 {
        if body.is_arrived() {
            break;
        }
        body.advance(0.05);
    }
    assert!(body.is_arrived(), "the scripted walk must reach its end");
    assert_eq!(
        body.hexes_traveled() as usize,
        path.len(),
        "no limiter means no stopping short"
    );
    assert_eq!(
        body.mp_remaining(),
        4,
        "and no UpdateMPDrv means nothing was ever taken off"
    );
}

#[test]
fn an_empty_path_starts_no_walk_at_all() {
    let center_of = |_hex: usize| [0.0; 3];
    assert!(MovingBody::start(
        Vec3::ZERO,
        0.0,
        &[],
        center_of,
        50,
        4,
        false,
        true,
        true,
        2.0,
        1.0
    )
    .is_none());
}

#[test]
fn a_body_not_already_facing_the_first_step_turns_before_walking() {
    let (start, centers) = straight_line_centers();
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    // Хранимый курс `0` смотрит вдоль `-Y` (`crate::logic::facing`), на 90 deg от `+X`, куда идёт
    // путь, — тело обязано повернуться, прежде чем идти.
    let mut body = MovingBody::start(
        start, 0.0, &path, center_of, 100, 4, false, true, true, 2.0, 1.0,
    )
    .expect("valid inputs");
    assert_eq!(body.progress(), Progress::Turning);
    assert_eq!(
        body.position(),
        start,
        "must not move at all while still turning"
    );
    // Достаточно тиков, чтобы закончить поворот, и убедиться, что оно перешло к ходьбе и двинулось.
    for _ in 0..1000 {
        if body.progress() == Progress::Walking {
            break;
        }
        body.advance(0.01);
    }
    assert_eq!(body.progress(), Progress::Walking);
    body.advance(0.1);
    assert!(body.position().distance(start) > 0.0);
}

/// Тело, идущее по `+X`, хранит `pi/2`, а [`facing::forward`] от хранимого смотрит обратно вдоль
/// `+X`: угол, который модуль отдаёт `skin_pass`/`vision`, — `atan2(dx, -dy)` `sub_44F260`, а не
/// голый `atan2(dy, dx)`.
/// **Регрессионный тест дефекта «ходит боком»**: до исправления хранился `0`, тело рисовалось с
/// `RotZ(0)` — на четверть оборота от направления ног.
#[test]
fn a_walking_body_stores_its_heading_plus_a_quarter_turn() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 100, 4, 2.0);
    // Дальше `s == 0`, чтобы курс действительно шёл из касательной сплайна (`facing_from_spline`),
    // а не возвращал предвыровненное стартовое значение.
    body.advance(0.3);
    assert_eq!(
        body.progress(),
        Progress::Walking,
        "sanity: actually moving"
    );
    assert!(
        signed_delta(body.facing(), FRAC_PI_2).abs() < 1.0e-4,
        "walking +X must store pi/2, got {}",
        body.facing()
    );
    let forward = facing::forward(body.facing());
    assert!(
        (forward - glam::Vec2::new(1.0, 0.0)).length() < 1.0e-4,
        "the stored facing must look back along the direction of travel, got {forward:?}"
    );
}

/// Та же конвенция на ДРУГОЙ стороне модуля: цель поворота перед ходьбой в [`MovingBody::start`]
/// тоже в хранимых единицах, так что тело, смотрящее `-Y` (хранимый `0`) и посланное по `+X`,
/// поворачивается ровно на четверть оборота, а не на пол-оборота и не нуль.
#[test]
fn the_turn_target_is_in_stored_units_too() {
    let (start, centers) = straight_line_centers();
    let path: Vec<usize> = (0..centers.len()).collect();
    let center_of = |hex: usize| centers[hex].to_array();
    let mut body = MovingBody::start(
        start, 0.0, &path, center_of, 100, 4, false, true, true, 2.0, 1.0,
    )
    .expect("valid inputs");
    assert_eq!(body.progress(), Progress::Turning);
    for _ in 0..1000 {
        if body.progress() != Progress::Turning {
            break;
        }
        body.advance(0.01);
    }
    assert!(
        signed_delta(body.facing(), FRAC_PI_2).abs() < 1.0e-4,
        "after turning toward a +X route the stored facing must be pi/2, got {}",
        body.facing()
    );
}

#[test]
fn action_for_matches_the_measured_table() {
    assert_eq!(action_for(Progress::Turning, Gait::Walk), Action::Turn);
    assert_eq!(action_for(Progress::Turning, Gait::Run), Action::Turn);
    assert_eq!(action_for(Progress::Walking, Gait::Walk), Action::Walk);
    assert_eq!(action_for(Progress::Walking, Gait::Run), Action::Run);
    assert_eq!(action_for(Progress::Arrived, Gait::Walk), Action::Stay);
    assert_eq!(action_for(Progress::Arrived, Gait::Run), Action::Stay);
}

// `walking_clip_pool` берёт настоящие `species/*.txt` (с пропуском, если корпус не смонтирован), а
// не рукописную фикстуру: поиск и так тестирует `Species::clips`.

fn load_dwarf_species() -> Option<Species> {
    let base = crate::test_support::paths::game_dir();
    let bytes = crate::data::Assets::new(base).read_bytes("scripts/species/dwarf.txt")?;
    Some(Species::parse("dwarf", &bytes).expect("dwarf.txt must parse"))
}

/// `walking_clip_pool` — только [`action_for`] плюс [`Species::clips`]; тест фиксирует композицию
/// на настоящих строках `Simple Stand:` у `dwarf.txt` (измерено: `Walk` = `dwarf_f_st_walk`, `Turn`
/// = `dwarf_f_st_turn`, `Stay` = пул `dwarf_f_st_stay_*`) — три состояния [`Progress`], через
/// которые идёт риг.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn walking_clip_pool_reads_walk_turn_and_stay_off_the_real_simple_stand_block() {
    let Some(species) = load_dwarf_species() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    let class = WeaponClass::Freehands;
    let stance = Stance::SimpleStand;

    let walking = walking_clip_pool(&species, stance, class, Progress::Walking, Gait::Walk);
    assert_eq!(
        walking,
        species.clips(stance, class, Action::Walk),
        "Progress::Walking + Gait::Walk must read the Walk row"
    );
    assert_eq!(walking, ["dwarf_f_st_walk"]);

    let turning = walking_clip_pool(&species, stance, class, Progress::Turning, Gait::Walk);
    assert_eq!(
        turning,
        species.clips(stance, class, Action::Turn),
        "Progress::Turning must read the Turn row regardless of gait"
    );
    assert_eq!(turning, ["dwarf_f_st_turn"]);

    let arrived = walking_clip_pool(&species, stance, class, Progress::Arrived, Gait::Walk);
    assert_eq!(
        arrived,
        species.clips(stance, class, Action::Stay),
        "Progress::Arrived must read the Stay row"
    );
    assert!(!arrived.is_empty());
}

/// У `dwarf.txt` блок `Sit:` ползёт всегда: `Run` и `Walk` при [`Stance::Sit`] разрешаются в ОДИН
/// список клипов (отдельного «бега в приседе» в данных нет, играется `dwarf_f_sit_walk`; у других
/// видов это не так, см. док [`action_for`]-пула). Заодно защита от мутации
/// «читать `Stance::SimpleStand`, что бы ни передали»: пул `Sit` обязан отличаться от пула `SimpleStand`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn walking_clip_pool_crouched_run_equals_crouched_walk_on_real_data() {
    let Some(species) = load_dwarf_species() else {
        eprintln!("skip: KDR game dir unavailable");
        return;
    };
    let class = WeaponClass::Freehands;

    let sit_walk = walking_clip_pool(&species, Stance::Sit, class, Progress::Walking, Gait::Walk);
    let sit_run = walking_clip_pool(&species, Stance::Sit, class, Progress::Walking, Gait::Run);
    assert_eq!(
        sit_walk, sit_run,
        "Sit's own Run cell must equal its Walk cell on the shipped data"
    );
    assert_eq!(sit_walk, ["dwarf_f_sit_walk"]);

    let stand_walk = walking_clip_pool(
        &species,
        Stance::SimpleStand,
        class,
        Progress::Walking,
        Gait::Walk,
    );
    assert_ne!(
        sit_walk, stand_walk,
        "a mutation that ignored `stance` and always read Simple Stand would make this pass \
             by accident"
    );
}

/// YOLO «группа отряда»: шаг «не дальше центра следующего гекса» входит в гекс ровно в его центре и
/// дальше не идёт при любом `dt`; следующий такой шаг доходит до центра следующего.
#[test]
fn advancing_to_the_heading_centre_stops_exactly_on_it() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers, 100, 4, 2.0);
    assert_eq!(body.heading_hex(), Some(0));
    body.advance_to_heading_centre(10.0);
    assert_eq!(body.hexes_traveled(), 1, "вошёл в гекс 0");
    assert!(
        body.position().distance(centers[0]) < 1.0e-4,
        "в его центре"
    );
    assert_eq!(body.heading_hex(), Some(1));
    assert_eq!(body.mp_remaining(), 96, "списан ровно один гекс");
    // Маленький шаг до центра не доходит.
    body.advance_to_heading_centre(0.1);
    assert_eq!(body.hexes_traveled(), 1);
    body.advance_to_heading_centre(10.0);
    assert_eq!(body.hexes_traveled(), 2);
    assert!(body.position().distance(centers[1]) < 1.0e-4);
}

/// На последнем гексе пути шаг до центра — прибытие; заголовка дальше нет.
#[test]
fn advancing_to_the_last_centre_arrives() {
    let (start, centers) = straight_line_centers();
    let mut body = start_pre_aligned(start, &centers[..1], 100, 4, 2.0);
    body.advance_to_heading_centre(10.0);
    assert!(body.is_arrived());
    assert_eq!(body.heading_hex(), None);
}
