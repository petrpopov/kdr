//! Математика ореолов, перенесённая с декомпилята `HaloEffect`/`SimpleHaloEffect`. Чистая работа на CPU без GPU и разбора: каждую формулу можно проверить отдельно, поэтому порт считает ореолы на CPU и отдаёт GPU готовые числа.
//!
//! Три места выглядят ошибкой и ей не являются:
//! - ближняя ветка [`HaloResponse::evaluate`] НЕ применяет `near_color_factor`, цвет остаётся как есть (`sub_4E89C0`). Все поставочные системы ставят фактор `1.0`, так что на данных чтения совпадают, но код повторяет оригинал;
//! - [`SIZE_SCALE`] — голая 2.199 без видимого смысла: это `1600 / (tan(pi/3) * 420)`, считается один раз на старте в `sub_67B2C0`;
//! - появление идёт в пять раз дольше угасания (0.5 с против 0.1 с) — асимметрия в собственной инициализации оригинала (`sub_4E8CF0`).

/// Множитель полуразмера ореола при построении квада (`dword_70EDA0` у `sub_4E8650`, считается в `sub_67B2C0` как `1600 / (tan(pi/3) * 420)`).
///
/// Читать с ДИЗАССЕМБЛЕРА, не с псевдокода: Hex-Rays рисует `sub_67B2C0` как `1600.0 / (1.047197461128235 * 420.0)` — теряет вызов `__libm_sse2_tan` и подставляет АРГУМЕНТ тангенса вместо РЕЗУЛЬТАТА. В машинном коде в знаменателе `tan(pi/3) = 1.7320504`, настоящая константа **2.19943**, а не 3.63783: движок рисовал бы каждый спрайт в 1.654 раза крупнее по оси (в 2.7 раза по площади), а порт этому верил. Шесть инструкций — в тесте ниже.
///
/// `pi/3` — поле зрения 60°, `1600/420` — отношение экрана к дальней плоскости (420 — умолчание `far-clip-plane` в `sub_4B12D0`); константа остаётся зацепкой для открытого вопроса о FOV оригинала.
pub const SIZE_SCALE: f32 = 1600.0 / (TAN_FRAC_PI_3 * 420.0);

/// `tan(1.0471974611282349)`, суженный до `f32` — то, что оставляет `cvtsd2ss` в `xmm1`: оригинал считает тангенс в double, остальное в single, порт округляет в той же точке. Не вызов `tan()`, потому что `f32::tan` не `const`.
const TAN_FRAC_PI_3: f32 = 1.732_050_4;

/// Текстурные координаты шести вершин, записываются один раз при инициализации эффекта (`sub_4E8CF0`) и больше не трогаются. Два треугольника без общих вершин — оригинал этот квад не индексирует.
pub const QUAD_UVS: [[f32; 2]; 6] = [
    [0.0, 1.0],
    [1.0, 1.0],
    [1.0, 0.0],
    [0.0, 1.0],
    [1.0, 0.0],
    [0.0, 0.0],
];

/// Как система ореолов реагирует на расстояние до камеры.
///
/// Два варианта — два класса, которые реально расставлены в корпусе: `HaloEffect` (541 размещение с `redlamp`, это `halo_middle` под другим именем) и `SimpleHaloEffect` (9, все `halo_new`). `BlinkingHaloEffect` есть в бинаре и в `3DEffects.txt`, но ни на одной из 32 карт не расставлен, поэтому не моделируется.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HaloResponse {
    /// `HaloEffect` (`sub_4E89C0`): размер и цвет интерполируются между ближним и дальним значением.
    Distance {
        small_size: f32,
        large_size: f32,
        near_dist: f32,
        far_dist: f32,
        near_color_factor: f32,
        far_color_factor: f32,
    },
    /// `SimpleHaloEffect` (`sub_4E81D0`/`sub_4E8B90`): один постоянный размер, цвет не трогается; обновление делает только проверку окклюзии.
    Fixed { size: f32 },
}

/// Как ореол выглядит в этом кадре, до учёта окклюзии.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HaloSample {
    /// Размер в мире так, как оригинал хранит его в `+108`, то есть ДО [`SIZE_SCALE`].
    pub size: f32,
    /// Множитель к базовому цвету размещения.
    pub color_factor: f32,
}

impl HaloResponse {
    /// Считает размер и фактор цвета на расстоянии до камеры в точности как `sub_4E89C0`.
    ///
    /// `distance` — обычное евклидово расстояние от камеры до мировой позиции ореола. Отрицательное или нечисловое расстояние идёт по ближней ветке: сравнение `NearDist <= d` оригинала на NaN ложно и тоже падает в ближнюю.
    #[must_use]
    pub fn evaluate(&self, distance: f32) -> HaloSample {
        match *self {
            Self::Fixed { size } => HaloSample {
                size,
                color_factor: 1.0,
            },
            Self::Distance {
                small_size,
                large_size,
                near_dist,
                far_dist,
                near_color_factor,
                far_color_factor,
            } => {
                // `distance < near_dist || is_nan` вместо `!(near_dist <= distance)` — чтобы случай NaN был виден: сравнение оригинала на NaN ложно и уходит в эту же ветку.
                if distance < near_dist || distance.is_nan() {
                    // Ближняя ветка цвет не трогает: НЕ умножает на `near_color_factor` (перенесено как есть, см. док модуля).
                    HaloSample {
                        size: small_size,
                        color_factor: 1.0,
                    }
                } else if distance <= far_dist {
                    // Оригинал считает три размаха в конструкторе (`+192`/`+196`/`+200`) и умножает на обратные.
                    let span = far_dist - near_dist;
                    let t = (distance - near_dist) / span;
                    HaloSample {
                        size: small_size + (large_size - small_size) * t,
                        color_factor: near_color_factor
                            + (far_color_factor - near_color_factor) * t,
                    }
                } else {
                    HaloSample {
                        size: large_size,
                        color_factor: far_color_factor,
                    }
                }
            }
        }
    }
}

/// Шесть мировых углов квада, повёрнутого к камере (`sub_4E8650`).
///
/// `right` и `up` — базис самой камеры; `size` — [`HaloSample::size`], здесь масштабируется [`SIZE_SCALE`], как оригинал делает при построении. Порядок вершин и повторные углы совпадают с оригиналом, чтобы [`QUAD_UVS`] ложились индекс в индекс.
#[must_use]
pub fn quad_corners(center: [f32; 3], right: [f32; 3], up: [f32; 3], size: f32) -> [[f32; 3]; 6] {
    let extent = size * SIZE_SCALE;
    let r = [right[0] * extent, right[1] * extent, right[2] * extent];
    let u = [up[0] * extent, up[1] * extent, up[2] * extent];
    let corner = |sr: f32, su: f32| {
        [
            center[0] + r[0] * sr + u[0] * su,
            center[1] + r[1] * sr + u[1] * su,
            center[2] + r[2] * sr + u[2] * su,
        ]
    };
    [
        corner(-1.0, 1.0),
        corner(1.0, 1.0),
        corner(1.0, -1.0),
        corner(-1.0, 1.0),
        corner(1.0, -1.0),
        corner(-1.0, -1.0),
    ]
}

/// Секунд до полной яркости после появления (`+96` у `sub_4E8CF0`).
pub const FADE_IN_SECONDS: f32 = 0.5;
/// Секунд до полного угасания после перекрытия (`+100` у `sub_4E8CF0`).
pub const FADE_OUT_SECONDS: f32 = 0.1;
/// Минимальный интервал между двумя трассами окклюзии для одного ореола (`sub_4E8E60`).
pub const TRACE_INTERVAL_SECONDS: f32 = 0.2;

/// Автомат окклюзии `sub_4E8E60`, по одному на расставленный ореол.
///
/// Нумерация оригинальная (`+84`): `0` скрыт, `1` виден, `2` гаснет, `3` разгорается. Здесь это enum, но переходы и две длительности перенесены.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FadeState {
    Hidden,
    Visible,
    FadingOut { started: f32 },
    FadingIn { started: f32 },
}

/// Видимость одного ореола во времени: состояние затухания и когда он трассировался в последний раз.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HaloVisibility {
    state: FadeState,
    last_trace: Option<f32>,
}

impl Default for HaloVisibility {
    fn default() -> Self {
        Self::new()
    }
}

impl HaloVisibility {
    /// Ореол, ещё не трассированный, стартует скрытым.
    ///
    /// Скрытый старт (не видимый) заставляет уровень разжигать ореолы за первые полсекунды, а не включать сразу на полную яркость; оригинал приходит туда же — его записи строятся с нулевым цветом.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: FadeState::Hidden,
            last_trace: None,
        }
    }

    #[must_use]
    pub const fn state(&self) -> FadeState {
        self.state
    }

    /// Пора ли этому ореолу на очередную трассу окклюзии в момент `now`.
    ///
    /// Оригинал ограничивает частоту до одной трассы на [`TRACE_INTERVAL_SECONDS`] на ореол; вызывающий, трассирующий каждый кадр, получит ту же картинку в разы дороже.
    #[must_use]
    pub fn wants_trace(&self, now: f32) -> bool {
        match self.last_trace {
            None => true,
            Some(last) => now - last > TRACE_INTERVAL_SECONDS,
        }
    }

    /// Принимает свежий результат трассы. `reachable` истинно, когда луч от камеры до ореола ничего не задел, то есть ореол не закрыт.
    pub fn observe(&mut self, now: f32, reachable: bool) {
        self.last_trace = Some(now);
        self.state = match (self.state, reachable) {
            (FadeState::Hidden, true) => FadeState::FadingIn { started: now },
            (FadeState::FadingOut { .. }, true) => FadeState::FadingIn { started: now },
            (FadeState::Visible, false) => FadeState::FadingOut { started: now },
            (FadeState::FadingIn { .. }, false) => FadeState::FadingOut { started: now },
            (unchanged, _) => unchanged,
        };
    }

    /// Двигает затухание и возвращает множитель яркости цвета ореола в `0.0..=1.0`.
    ///
    /// Завершённое затухание переключает состояние, как концовки веток оригинала: законченное появление становится `Visible` на полном цвете, законченное угасание — `Hidden` в нуле.
    pub fn brightness(&mut self, now: f32) -> f32 {
        match self.state {
            FadeState::Hidden => 0.0,
            FadeState::Visible => 1.0,
            FadeState::FadingIn { started } => {
                let elapsed = now - started;
                if elapsed > FADE_IN_SECONDS {
                    self.state = FadeState::Visible;
                    1.0
                } else {
                    (elapsed / FADE_IN_SECONDS).clamp(0.0, 1.0)
                }
            }
            FadeState::FadingOut { started } => {
                let elapsed = now - started;
                if elapsed > FADE_OUT_SECONDS {
                    self.state = FadeState::Hidden;
                    0.0
                } else {
                    (1.0 - elapsed / FADE_OUT_SECONDS).clamp(0.0, 1.0)
                }
            }
        }
    }
}

/// Один расставленный ореол: где он, каким цветом красит спрайт и как реагирует на расстояние. Строится один раз при загрузке уровня; позже меняется только [`HaloVisibility`].
#[derive(Clone, Debug, PartialEq)]
pub struct HaloInstance {
    /// Центр редакторского бокса размещения в расчёте `sub_4385F0` (см. [`super::document::EffectPlacement::position`]), а не строка переноса матрицы.
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub response: HaloResponse,
}

/// Ореолы одного уровня и то, что разрешить не удалось.
#[derive(Clone, Debug, Default)]
pub struct HaloCollection {
    pub instances: Vec<HaloInstance>,
    /// Системы эффектов, расставленные на уровне и не рисуемые портом, со счётчиком размещений: частицы, оружейные эффекты и инертные остатки редактора `light(...)` (`0x41E660`: оригинал тоже ничего из них не строит).
    ///
    /// Они учитываются, а не отбрасываются: эффект, который оригинал рисует, а порт нет, — видимая дыра; в корпусе таких размещений сейчас 449.
    pub unresolved: std::collections::BTreeMap<String, usize>,
}

impl HaloCollection {
    /// Разрешает все размещения эффектов уровня по таблице эффектов.
    #[must_use]
    pub fn collect(
        placements: &[super::document::EffectPlacement],
        table: &super::effect_table::EffectTable,
    ) -> Self {
        let mut collection = Self::default();
        for placement in placements {
            match table.halo_system(&placement.system) {
                Some(system) => collection.instances.push(HaloInstance {
                    position: placement.position(),
                    color: placement.color_or_default(),
                    response: system.response,
                }),
                None => {
                    *collection
                        .unresolved
                        .entry(placement.system.clone())
                        .or_default() += 1;
                }
            }
        }
        collection
    }

    /// Сколько размещений пропущено по всем неразрешённым системам.
    #[must_use]
    pub fn unresolved_count(&self) -> usize {
        self.unresolved.values().sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `halo_middle` — система 480 из 584 размещений ореолов корпуса (и, байт в байт, `redlamp`).
    const HALO_MIDDLE: HaloResponse = HaloResponse::Distance {
        small_size: 0.13,
        large_size: 0.7,
        near_dist: 4.0,
        far_dist: 10.0,
        near_color_factor: 1.0,
        far_color_factor: 0.5,
    };

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn the_size_scale_matches_the_originals_startup_computation() {
        // `sub_67B2C0`, считано с ДИЗАССЕМБЛЕРА, а не с псевдокода (см. [`SIZE_SCALE`]):
        //
        //   movsd    xmm0, qword_6822F8      ; 1.0471974611282349 (pi/3)
        //   call     __libm_sse2_tan
        //   cvtsd2ss xmm1, xmm0              ; xmm1 = tan(pi/3)
        //   movss    xmm0, dword_682314      ; 1600.0
        //   mulss    xmm1, dword_682310      ; * 420.0
        //   divss    xmm0, xmm1
        //   movss    dword_70EDA0, xmm0
        //
        // Пересчёт в f64 со слабым сравнением: тест падает, если выражение подменят неверным литералом — именно так появилась регрессия 3.6378.
        let expected = 1600.0_f64 / (1.047_197_461_128_235_f64.tan() * 420.0);
        assert!(
            (f64::from(SIZE_SCALE) - expected).abs() < 1e-5,
            "{SIZE_SCALE}"
        );
        // Само значение, чтобы не считать выражение в уме и чтобы чтение Hex-Rays (3.6378, АРГУМЕНТ тангенса вместо РЕЗУЛЬТАТА) не прошло.
        assert!((SIZE_SCALE - 2.199_43).abs() < 1e-4, "{SIZE_SCALE}");
    }

    /// Две копии спрайтовой константы движка не должны разойтись: они зеркалят один глобал (`dword_70EDA0`), заводимый в одном месте.
    #[test]
    fn the_particle_path_uses_the_same_sprite_scale() {
        assert!(
            (SIZE_SCALE - crate::level::particles::SPRITE_SCALE).abs() < 1e-6,
            "{SIZE_SCALE} vs {}",
            crate::level::particles::SPRITE_SCALE
        );
    }

    #[test]
    fn nearer_than_near_dist_gives_the_small_size_and_an_untouched_colour() {
        for distance in [0.0, 1.0, 3.999] {
            let sample = HALO_MIDDLE.evaluate(distance);
            assert!(close(sample.size, 0.13), "{distance} -> {sample:?}");
            assert!(close(sample.color_factor, 1.0), "{distance} -> {sample:?}");
        }
    }

    #[test]
    fn beyond_far_dist_gives_the_large_size_and_the_far_colour_factor() {
        for distance in [10.001, 50.0, 600.0] {
            let sample = HALO_MIDDLE.evaluate(distance);
            assert!(close(sample.size, 0.7), "{distance} -> {sample:?}");
            assert!(close(sample.color_factor, 0.5), "{distance} -> {sample:?}");
        }
    }

    #[test]
    fn between_the_two_distances_both_size_and_colour_interpolate_linearly() {
        // Середина 4..10 — 7, обе величины ровно посередине.
        let sample = HALO_MIDDLE.evaluate(7.0);
        assert!(close(sample.size, 0.13 + (0.7 - 0.13) * 0.5), "{sample:?}");
        assert!(close(sample.color_factor, 0.75), "{sample:?}");

        // Четверть пути — чтобы поймать формулу, которая случайно верна лишь в середине.
        let sample = HALO_MIDDLE.evaluate(5.5);
        assert!(close(sample.size, 0.13 + (0.7 - 0.13) * 0.25), "{sample:?}");
        assert!(close(sample.color_factor, 0.875), "{sample:?}");
    }

    #[test]
    fn the_two_boundaries_agree_with_the_branches_on_either_side() {
        let near = HALO_MIDDLE.evaluate(4.0);
        assert!(
            close(near.size, 0.13) && close(near.color_factor, 1.0),
            "{near:?}"
        );
        let far = HALO_MIDDLE.evaluate(10.0);
        assert!(
            close(far.size, 0.7) && close(far.color_factor, 0.5),
            "{far:?}"
        );
    }

    #[test]
    fn a_fixed_response_ignores_distance_entirely() {
        let simple = HaloResponse::Fixed { size: 0.2 };
        for distance in [0.0, 7.0, 1000.0] {
            let sample = simple.evaluate(distance);
            assert!(close(sample.size, 0.2) && close(sample.color_factor, 1.0));
        }
    }

    #[test]
    fn a_nan_distance_falls_into_the_near_branch_like_the_originals_comparison_does() {
        let sample = HALO_MIDDLE.evaluate(f32::NAN);
        assert!(close(sample.size, 0.13), "{sample:?}");
    }

    #[test]
    fn the_quad_is_centred_camera_facing_and_scaled_by_the_size_constant() {
        let center = [10.0, 20.0, 30.0];
        let right = [1.0, 0.0, 0.0];
        let up = [0.0, 0.0, 1.0];
        let corners = quad_corners(center, right, up, 0.5);
        let extent = 0.5 * SIZE_SCALE;

        // Угол 0 — левый верх, 1 — правый верх, 2 — правый низ, 5 — левый низ; 3 и 4 повторяют 0 и 2, замыкая второй треугольник.
        assert_eq!(corners[0], [10.0 - extent, 20.0, 30.0 + extent]);
        assert_eq!(corners[1], [10.0 + extent, 20.0, 30.0 + extent]);
        assert_eq!(corners[2], [10.0 + extent, 20.0, 30.0 - extent]);
        assert_eq!(corners[3], corners[0]);
        assert_eq!(corners[4], corners[2]);
        assert_eq!(corners[5], [10.0 - extent, 20.0, 30.0 - extent]);

        // Среднее шести углов — центр: квад ни в какую сторону не смещён.
        let mean = corners.iter().fold([0.0f32; 3], |acc, corner| {
            [
                acc[0] + corner[0] / 6.0,
                acc[1] + corner[1] / 6.0,
                acc[2] + corner[2] / 6.0,
            ]
        });
        assert!(close(mean[0], 10.0) && close(mean[1], 20.0) && close(mean[2], 30.0));
    }

    #[test]
    fn a_halo_starts_hidden_and_wants_a_trace_immediately() {
        let visibility = HaloVisibility::new();
        assert_eq!(visibility.state(), FadeState::Hidden);
        assert!(visibility.wants_trace(0.0));
    }

    #[test]
    fn tracing_is_throttled_to_one_per_interval() {
        let mut visibility = HaloVisibility::new();
        visibility.observe(1.0, true);
        assert!(!visibility.wants_trace(1.0));
        // Намеренно не ровно `1.0 + TRACE_INTERVAL_SECONDS`: в f32 эта сумма на 0.20000005 после наблюдения, граница — шум плавающей точки. Важно, что более короткое ожидание отклоняется, а более долгое проходит.
        assert!(!visibility.wants_trace(1.19));
        assert!(visibility.wants_trace(1.21));
    }

    #[test]
    fn becoming_visible_ramps_up_over_half_a_second() {
        let mut visibility = HaloVisibility::new();
        visibility.observe(0.0, true);
        assert!(close(visibility.brightness(0.0), 0.0));
        assert!(close(visibility.brightness(0.25), 0.5));
        assert!(close(visibility.brightness(0.5), 1.0));
        // После конца затухание защёлкивается на полной видимости.
        assert!(close(visibility.brightness(0.6), 1.0));
        assert_eq!(visibility.state(), FadeState::Visible);
        assert!(close(visibility.brightness(100.0), 1.0));
    }

    #[test]
    fn becoming_occluded_ramps_down_five_times_faster_than_it_ramps_up() {
        let mut visibility = HaloVisibility::new();
        visibility.observe(0.0, true);
        let _ = visibility.brightness(1.0);
        assert_eq!(visibility.state(), FadeState::Visible);

        visibility.observe(1.0, false);
        assert!(close(visibility.brightness(1.0), 1.0));
        assert!(close(visibility.brightness(1.05), 0.5));
        assert!(close(visibility.brightness(1.1), 0.0));
        assert_eq!(visibility.state(), FadeState::Hidden);
        assert!(close(visibility.brightness(100.0), 0.0));
    }

    #[test]
    fn a_halo_re_occluded_mid_fade_in_turns_around_without_reaching_full_brightness() {
        let mut visibility = HaloVisibility::new();
        visibility.observe(0.0, true);
        assert!(close(visibility.brightness(0.2), 0.4));
        visibility.observe(0.3, false);
        assert!(matches!(visibility.state(), FadeState::FadingOut { .. }));
        // Угасание стартует с полного, а не с прерванных 0.6, как у оригинала: в автомате нет члена частичного прогресса.
        assert!(close(visibility.brightness(0.35), 0.5));
    }

    #[test]
    fn repeating_the_same_observation_does_not_restart_a_fade() {
        let mut visibility = HaloVisibility::new();
        visibility.observe(0.0, true);
        visibility.observe(0.3, true);
        // Всё ещё затухание, начатое в 0.0: через четверть секунды — половина; перезапусти его второе наблюдение, вышло бы 0.0.
        assert!(close(visibility.brightness(0.25), 0.5));
    }
}
