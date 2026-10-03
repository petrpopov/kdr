//! Куда смотрит камера при фокусе на что-то: `kdgame.exe:sub_4939E0`.
//!
//! `Cameraman::MoveTo` (`sub_494300`) НЕ сохраняет текущий курс камеры и НЕ берёт фиксированный: курс выбирается ПОИСКОМ: шестнадцать кандидатов позиции камеры на конусе в 45° над целью, по одному на 22.5° азимута, каждый оценивается тем, как далеко идёт луч от цели к этой позиции, пока геометрия его не остановит,
//! с весом по тому, насколько кандидат согласуется с нынешним положением камеры. Оценки сглаживаются по соседним азимутам, побеждает лучшая. Этот поиск — весь ответ на жалобу живого прогона «это какой-то тупой зум, он угол не изменил»: оригинал меняет угол, потому что ищет такой, с которого цель действительно ВИДНА,
//! поэтому на скриншоте оригинала у владельца вид наклонён вниз в здание, а не прямой зум.
//!
//! # Как доказано
//!
//! Каждая константа снята с образа, а не с Hex-Rays (`docs/RECON-CHEATSHEET.md` ловушка 4: проект четырежды обманывали float-константами):
//!
//! ```text
//! 0x493A30  8b7510    mov esi, dword ptr [ebp + 0x10]   ; base azimuth is taken from a3 = delta
//! 0x493ADF  call 0x418c40                               ; 55 bytes, THREE negations: -vec3
//! 0x689A30  00 00 00 40 fb 21 e9 3f = 0.7853981256484985 = f32 0x3F490FDA = 45.0° (1 ULP < pi/4)
//! ```
//!
//! Константа 45° грузится ОДИН раз и отдаётся и `sinf` (`0x63FDCE`), и `cosf` (`0x63FFF0`): поэтому это возвышение, а не два несвязанных числа.
//!
//! # Что НЕ воспроизведено
//!
//! Оригинал меряет просвет в ДВУХ мирах столкновений и берёт БЛИЖАЙШЕЕ попадание: собственные грани уровня (`PoLGameLevel` слот 13 vtable -> `sub_424530`, маска трассёра `4`) и каждая сущность из списка объектов уровня (`sub_433960`, та же маска). Порт меряет в единственном мире, который у него есть
//! ([`crate::logic::world_trace::WorldTrace`]), и передаёт результат через колбэк `clearance` [`choose_focus_direction`] (это же держит модуль свободным от рендерера); размещённые объекты — обычные отрисовки и уже в тех треугольниках, так что на деле не хватает попадания в ПЕРСОНАЖА. ОТСТУПЛЕНИЕ записано в `oracle/KNOWN_DIVERGENCES.md`.
//!
//! Прежняя запись говорила, что второй мир — «ходок шагом `0.01`, пока не пройдёт отрезок `0.75`», и что этот ходок различает кандидатов, которых трассёр уровня оценивает одинаково: обе половины неверны (`docs/audit/recon-l7-scene-start-camera-side.md` §5в). `sub_433960` — обычный цикл ближайшего попадания по вектору объектов; ход `0.01` — цикл вокруг него внутри самой `sub_4939E0`
//! (`0x493E0F`..`0x493F85`), и он НЕ может изменить оценку: каждый проход меряет попадание от ФИКСИРОВАННОЙ цели (`0x493E30 subss xmm2, [esi]`, `esi = a2`) и сливает через `cmovbe`, то есть МИНИМУМ, а каждый проход перезапускает луч за предыдущим попаданием и может сообщить лишь БОЛЬШИЕ расстояния. Первое попадание побеждает всегда; тест `0.75` (`0x493EFB`) решает только, когда перестать искать.

use glam::Vec3;

/// Сколько азимутов пробует оригинал: собственная граница цикла `sub_4939E0` (`do { … } while (v14 < 16)`).
pub const CANDIDATE_COUNT: usize = 16;

/// Азимут между соседними кандидатами, радианы: собственный литерал образа `0.39269909` (`0x3EC90FDB` = π/8 = 22.5°), шестнадцать замыкают круг точно. Записан битами, как каждая константа модуля, потому что десятичное, которое печатает Hex-Rays, длиннее, чем держит `f32`, а ручное округление проект уже кусало.
pub const AZIMUTH_STEP_RADIANS: f32 = f32::from_bits(0x3EC9_0FDB);

/// Насколько высоко над горизонтом цели сидит каждый кандидат, радианы: **45°**. Доказано PE: восемь байт по `0x689A30` `00 00 00 40 fb 21 e9 3f` = `0.7853981256484985`, и ТОТ ЖЕ адрес питает и `sinf` (`0x63FDCE`), и `cosf` (`0x63FFF0`), поэтому это возвышение, а не два несвязанных числа.
/// Этот double — `f32` `0x3F490FDA`, повышенный: **на один ULP НИЖЕ** `(float)(π/4)` (`0x3F490FDB`), тот же π на ULP ниже, что уже показал `0x3FC90FDA` (π/2) движка. Хранится битами образа, а не `FRAC_PI_4`, чтобы ничто молча его не «поправило». Этого числа порту не хватало: [`crate::level::camera::Camera::focus_on`] держал прежний наклон камеры.
pub const ELEVATION_RADIANS: f32 = f32::from_bits(0x3F49_0FDA);

/// Просвет, в который засчитывается кандидат, когда ничто не блокирует (`v33 = 150.0`, когда измеренное расстояние вернулось собственным сентинелом `-1.0`). Не потолок луча: кандидат, ЧТО-ТО задевший на `300`, засчитывается `300` и обгоняет свободного ([`TRACE_LIMIT`]).
pub const UNOBSTRUCTED_DISTANCE: f32 = 150.0;

/// Как далеко реально достаёт луч просвета: собственные `1.0e10` оригинала (`[ДИЗ] sub_424530`: `if (*a4 == -1.0) a4 = 0x501502F9`, а `sub_4939E0` передаёт ей сентинел `-1.0` по `0x493CB0`), то есть на любой карте данных предела нет.
pub const TRACE_LIMIT: f32 = f32::from_bits(0x5015_02F9);

/// Пол под весом согласованности: `v31 = &v90 (0.5f); if (dot >= 0.5) v31 = &dot`, то есть `max(dot, 0.5)`. Кандидат, смотрящий прочь от нынешнего вида, всё равно получает половину зачёта, так что один просвет может победить.
pub const MIN_ALIGNMENT_WEIGHT: f32 = 0.5;

/// Выше этой согласованности вес умножается на [`ALIGNMENT_BONUS`]: собственные `0.89999998` образа (`0x3F666666`, ближайший `f32` к `0.9`).
pub const ALIGNMENT_BONUS_THRESHOLD: f32 = f32::from_bits(0x3F66_6666);

/// Сам бонус (`v32 = v32 * 1.5`). Эффект — непрерывность: кандидат, сохраняющий камеру на той стороне, где она уже есть, оценивается выше всех, и оригинал качает вид, только когда нынешняя сторона действительно блокирована.
pub const ALIGNMENT_BONUS: f32 = 1.5;

/// Круговое ядро сглаживания шестнадцати оценок, центр предпоследний: `score[k-2]*0.15 + score[k-1]*0.33 + score[k] + score[k+1]*0.33 + score[k+2]*0.15`, с собственными литералами образа `0.15000001` и `0.33000001`.
pub const SMOOTHING_KERNEL: [f32; 5] = [
    f32::from_bits(0x3E19_999A),
    f32::from_bits(0x3EA8_F5C3),
    1.0,
    f32::from_bits(0x3EA8_F5C3),
    f32::from_bits(0x3E19_999A),
];

/// На что умножается сглаженная сумма: `0.51020408` образа (`0x3F029CBC`) = `1 / (1 + 0.33 + 0.33 + 0.15 + 0.15)` = `1/1.96`, нормировка ядра.
pub const SMOOTHING_NORMALIZER: f32 = f32::from_bits(0x3F02_9CBC);

/// `k`-е направление камеры-кандидата: единичный вектор на [`ELEVATION_RADIANS`] над горизонтом при азимуте `base_azimuth_radians + k * `[`AZIMUTH_STEP_RADIANS`]. Указывает ОТ цели К месту, где камера бы сидела: вдоль него оригинал пускает луч (`v62 = {target, cand}`); итоговое направление взгляда — его отрицание (возврат [`choose_focus_direction`]).
#[must_use]
pub fn candidate_direction(base_azimuth_radians: f32, k: usize) -> Vec3 {
    let theta = base_azimuth_radians + (k as f32) * AZIMUTH_STEP_RADIANS;
    let (sin_theta, cos_theta) = theta.sin_cos();
    let (sin_elevation, cos_elevation) = ELEVATION_RADIANS.sin_cos();
    Vec3::new(
        cos_elevation * cos_theta,
        cos_elevation * sin_theta,
        sin_elevation,
    )
}

/// Азимут, от которого раскладываются шестнадцать кандидатов: `atan2(delta.y, delta.x)` для `delta = target − eye`. Берётся от DELTA, не от её отрицания: доказано дизассемблером, `0x493A30 mov esi, dword ptr [ebp + 0x10]`, а `[ebp+0x10]` — третий аргумент `sub_4939E0`.
/// Важно только как фаза: кандидат `k = 8` тогда указывает обратно на нынешнюю камеру, куда и ложится [`ALIGNMENT_BONUS`].
#[must_use]
pub fn base_azimuth_radians(eye: Vec3, target: Vec3) -> f32 {
    let delta = target - eye;
    if delta.x == 0.0 && delta.y == 0.0 {
        // ОТСТУПЛЕНИЕ: оригинал здесь откатывается к СЛУЧАЙНОМУ направлению (цикл `|dir| < 1e-4` в `sub_494300`, зовущий `sub_4FAB30`); случайная камера не то, что порт хочет воспроизводить ради детерминизма, на который опирается везде в остальном, поэтому камера точно над целью держит азимут ноль.
        return 0.0;
    }
    delta.y.atan2(delta.x)
}

/// Оценка одного кандидата до сглаживания: `max(dot, 0.5)`, с бонусом [`ALIGNMENT_BONUS`] по достижении [`ALIGNMENT_BONUS_THRESHOLD`], на просвет (или [`UNOBSTRUCTED_DISTANCE`], когда ничего не задето).
#[must_use]
pub fn candidate_score(alignment: f32, clearance: Option<f32>) -> f32 {
    let mut weight = alignment.max(MIN_ALIGNMENT_WEIGHT);
    if weight >= ALIGNMENT_BONUS_THRESHOLD {
        weight *= ALIGNMENT_BONUS;
    }
    weight * clearance.unwrap_or(UNOBSTRUCTED_DISTANCE)
}

/// [`SMOOTHING_KERNEL`], применённое по кругу к `scores` вместо собственного второго цикла оригинала.
#[must_use]
pub fn smooth_scores(scores: &[f32; CANDIDATE_COUNT]) -> [f32; CANDIDATE_COUNT] {
    let mut smoothed = [0.0_f32; CANDIDATE_COUNT];
    for (k, slot) in smoothed.iter_mut().enumerate() {
        // ПОРЯДОК суммирования следует дереву выражения оригинала, а не индексному порядку ядра: `(k-1 + k) + (k+1)`, затем `+ (k-2)`, затем `+ (k+2)`. Сложение float не ассоциативно, золотая таблица снята с байтов оригинала, и перестановка пяти членов стоила бы битовой точности зря.
        let at = |offset: isize| {
            let index = (k as isize + offset).rem_euclid(CANDIDATE_COUNT as isize) as usize;
            scores[index]
        };
        let sum = at(-1) * SMOOTHING_KERNEL[1]
            + at(0) * SMOOTHING_KERNEL[2]
            + at(1) * SMOOTHING_KERNEL[3];
        let sum = sum + at(-2) * SMOOTHING_KERNEL[0];
        *slot = (sum + at(2) * SMOOTHING_KERNEL[4]) * SMOOTHING_NORMALIZER;
    }
    smoothed
}

/// Индекс кандидата, на котором оригинал останавливается: ПЕРВЫЙ строгий максимум сглаженных оценок. «Первый» не деталь: argmax оригинала — развёрнутый цикл, начинающий с элемента `0` держателем и заменяющий только по `>` (`if (*v44 > *incumbent)`), так что ничья оставляет меньший индекс,
/// а ничьи обычны: шестнадцать свободных кандидатов все оценены `0.5 * 150.0`.
#[must_use]
pub fn best_candidate(smoothed: &[f32; CANDIDATE_COUNT]) -> usize {
    let mut best = 0_usize;
    for (k, &score) in smoothed.iter().enumerate() {
        if score > smoothed[best] {
            best = k;
        }
    }
    best
}

/// Направление ВЗГЛЯДА (глаз → цель, нормализованное), на котором оригинал останавливает фокус. `clearance(candidate)` должен отвечать «как далеко идёт луч от цели вдоль `candidate`, пока геометрия его не остановит», `None` — ничего не задето; измерение за вызывающим, потому что модуль намеренно ничего не знает о мире рендерера
/// (проводка: `crate::level::scene::GameScene::focus_direction_for`). Возврат — ОТРИЦАНИЕ побеждающего кандидата: туда идёт хвостовой скаляр `-1.0` (`0xBF800000`) `sub_4939E0`, и из-за этого `eye = target − direction * 11` в `sub_494300` ставит камеру НАД целью, а не под неё. Возвышение поэтому всегда ровно −[`ELEVATION_RADIANS`]: **45° вниз**.
#[must_use]
pub fn choose_focus_direction(
    eye: Vec3,
    target: Vec3,
    mut clearance: impl FnMut(Vec3) -> Option<f32>,
) -> Vec3 {
    let base = base_azimuth_radians(eye, target);
    let away_from_target = (eye - target).normalize_or_zero();
    let mut scores = [0.0_f32; CANDIDATE_COUNT];
    for (k, slot) in scores.iter_mut().enumerate() {
        let candidate = candidate_direction(base, k);
        *slot = candidate_score(away_from_target.dot(candidate), clearance(candidate));
    }
    let best = best_candidate(&smooth_scores(&scores));
    -candidate_direction(base, best)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Возвышение — единственное число, ради которого модуль, и его стоит закреплять следствием, а не собственным значением: направление фокуса всегда спускается на 45°.
    #[test]
    fn every_candidate_sits_exactly_45_degrees_above_the_target() {
        for k in 0..CANDIDATE_COUNT {
            let candidate = candidate_direction(0.7, k);
            let elevation = candidate.z.asin();
            assert!(
                (elevation - core::f32::consts::FRAC_PI_4).abs() < 1.0e-6,
                "candidate {k} rose {elevation} rad, not pi/4"
            );
            assert!(
                (candidate.length() - 1.0).abs() < 1.0e-6,
                "candidate {k} is not a unit vector"
            );
        }
    }

    #[test]
    fn sixteen_steps_of_the_azimuth_close_the_circle() {
        let full = AZIMUTH_STEP_RADIANS * CANDIDATE_COUNT as f32;
        assert!(
            (full - core::f32::consts::TAU).abs() < 1.0e-5,
            "sixteen 22.5-degree steps came to {full}, not a full turn"
        );
    }

    #[test]
    fn the_kernel_normalizer_is_the_reciprocal_of_the_kernel_sum() {
        let sum: f32 = SMOOTHING_KERNEL.iter().sum();
        assert!(
            (SMOOTHING_NORMALIZER - 1.0 / sum).abs() < 1.0e-6,
            "kernel sums to {sum}, whose reciprocal is not {SMOOTHING_NORMALIZER}"
        );
    }

    /// Правило непрерывности, из-за которого камера не мотается при каждом фокусе: когда ничто не блокирует ни одного кандидата, побеждает тот, что оставляет камеру где она есть.
    #[test]
    fn an_unobstructed_focus_keeps_the_side_the_camera_is_already_on() {
        let target = Vec3::new(10.0, 20.0, 0.0);
        // Где предыдущий фокус оставил бы глаз: 45° вверх, азимут 0.
        let eye = target + candidate_direction(0.0, 0) * 11.0;
        let direction = choose_focus_direction(eye, target, |_| None);
        let kept = -candidate_direction(0.0, 0);
        assert!(
            direction.distance(kept) < 1.0e-5,
            "an unobstructed focus turned the camera from {kept} to {direction}"
        );
    }

    /// Другая половина того же правила: блокируем сторону камеры, оставляем одну сторону свободной, и фокус уходит туда.
    #[test]
    fn a_blocked_side_loses_to_the_clear_one() {
        let target = Vec3::new(0.0, 0.0, 0.0);
        let eye = target + candidate_direction(0.0, 0) * 11.0;
        let clear = candidate_direction(0.0, 6);
        let direction = choose_focus_direction(eye, target, |candidate| {
            // Всё стена в 0.5, кроме шестого кандидата, широко открытого. 0.5 внутри собственной нижней границы коридора зума оригинала `[7, 40]`: места под камеру действительно нет.
            if candidate.distance(clear) < 1.0e-4 {
                None
            } else {
                Some(0.5)
            }
        });
        assert!(
            direction.dot(-clear) > 0.9,
            "with only candidate 6 clear the focus chose {direction}, not {}",
            -clear
        );
    }

    /// Ничья должна сохранять МЕНЬШИЙ индекс, потому что argmax оригинала заменяет держателя только по строгому `>`. Шестнадцать свободных кандидатов с равной согласованностью — ровно такая ничья.
    #[test]
    fn a_tie_keeps_the_lower_candidate_index() {
        let smoothed = [7.0_f32; CANDIDATE_COUNT];
        assert_eq!(best_candidate(&smoothed), 0);
        let mut two_winners = [1.0_f32; CANDIDATE_COUNT];
        two_winners[5] = 9.0;
        two_winners[11] = 9.0;
        assert_eq!(best_candidate(&two_winners), 5);
    }

    #[test]
    fn the_alignment_bonus_applies_only_above_its_threshold() {
        let below = candidate_score(ALIGNMENT_BONUS_THRESHOLD - 0.01, Some(10.0));
        let above = candidate_score(ALIGNMENT_BONUS_THRESHOLD, Some(10.0));
        assert!((below - (ALIGNMENT_BONUS_THRESHOLD - 0.01) * 10.0).abs() < 1.0e-5);
        assert!((above - ALIGNMENT_BONUS_THRESHOLD * ALIGNMENT_BONUS * 10.0).abs() < 1.0e-5);
    }

    #[test]
    fn a_poorly_aligned_candidate_still_gets_half_credit() {
        let score = candidate_score(-1.0, Some(4.0));
        assert!(
            (score - MIN_ALIGNMENT_WEIGHT * 4.0).abs() < 1.0e-6,
            "got {score}"
        );
    }

    /// Камере точно над целью брать азимут нечего; оригинал там бросает кости, порт берёт ноль, и смысл теста в том, что рендереру не уходит NaN-курс.
    #[test]
    fn a_camera_directly_above_its_target_still_yields_a_finite_direction() {
        let target = Vec3::new(3.0, 4.0, 0.0);
        let direction = choose_focus_direction(target + Vec3::Z * 11.0, target, |_| None);
        assert!(direction.is_finite(), "got {direction}");
        assert!((direction.length() - 1.0).abs() < 1.0e-5);
    }

    #[test]
    fn smoothing_leaves_a_flat_score_field_untouched() {
        let flat = [3.0_f32; CANDIDATE_COUNT];
        for value in smooth_scores(&flat) {
            assert!(
                (value - 3.0).abs() < 1.0e-4,
                "flat field smoothed to {value}"
            );
        }
    }

    /// Сглаживание — то, из-за чего одинокий свободный азимут проигрывает свободной ДУГЕ, и почему оригинал не паркует камеру в щели в один луч между двумя стенами.
    #[test]
    fn smoothing_prefers_a_wide_clear_arc_over_a_single_clear_ray() {
        let mut scores = [1.0_f32; CANDIDATE_COUNT];
        scores[2] = 40.0; // a lone gap
        for score in scores.iter_mut().take(11).skip(8) {
            *score = 30.0; // a wider, slightly shallower opening
        }
        assert_eq!(best_candidate(&smooth_scores(&scores)), 9);
        assert_eq!(best_candidate(&scores), 2, "unsmoothed, the lone gap wins");
    }
}
