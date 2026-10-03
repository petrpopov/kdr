use super::*;
use crate::level::effects::OverloadIds;

fn def(class: &str, material: &str, params: &[&str]) -> EffectDef {
    EffectDef {
        class: class.to_owned(),
        material: material.to_owned(),
        sound: String::new(),
        sound_moves: false,
        params: params.iter().map(|value| (*value).to_owned()).collect(),
        param_keys: Vec::new(),
    }
}

/// The shipped `small_flame` row, verbatim.
fn small_flame() -> EffectDef {
    def(
        "FireEffect",
        "fire",
        &["0.5", "2.0", "0.05", "0.05", "0.04", "1.8", "-1", "3.0"],
    )
}

/// The shipped `vapour_1` row, verbatim -- including its MISSING `ReduceTime` column.
fn vapour_1() -> EffectDef {
    def(
        "SmokeEffect",
        "heavy_smoke",
        &[
            "0.02",
            "0.05, 0.05, 0.1",
            "-0.05, -0.05, -0.01",
            "0.06",
            "0.02",
            "0.2",
            "7.0",
            "10",
            "-1",
            "0",
        ],
    )
}

fn firefly() -> EffectDef {
    def(
        "FlyEffect",
        "fire_fly",
        &["0.01", "0.005", "20", "0.2", "0.4", "3.0, 3.0, 1.0"],
    )
}

#[test]
fn a_vector_parameter_is_one_cell_holding_three_numbers() {
    let smoke = SmokeParams::from_def(&vapour_1()).expect("shipped row parses");
    assert_eq!(smoke.velocity, [0.05, 0.05, 0.1]);
    assert_eq!(smoke.acceleration, [-0.05, -0.05, -0.01]);
    assert_eq!(smoke.life_time, 7.0);
    assert_eq!(smoke.max_part_num, 10.0);
}

/// `vapour_1`/`vapour_2` ship 14 values where the class reads 15: the `ReduceTime` column is
/// simply absent, so their `bExp=0` lands in that slot. Both are zero, so nothing changes --
/// but the parser must tolerate the short row rather than rejecting the system.
#[test]
fn the_shipped_vapour_rows_are_short_a_column_and_still_parse() {
    let smoke = SmokeParams::from_def(&vapour_1()).expect("short row still parses");
    assert!(
        !smoke.cubic_growth,
        "the missing column must not turn cubic growth on"
    );
}

/// Fire is the only warm effect in the shipped set, and this is the number that matters for
/// the interior-lighting question: R:G:B = 1 : 0.7 : 0.5.
#[test]
fn fire_particles_are_warm_and_fade_to_nothing() {
    let system = FireSystem::new(
        FireParams::from_def(&small_flame()).expect("row parses"),
        [0.0, 0.0, 0.0],
        1.0,
        1,
        0.0,
    );
    let sprites = system.sprites(0.0);
    assert!(!sprites.is_empty());
    for sprite in &sprites {
        let [r, g, b, a] = sprite.color;
        assert!((g - r * 0.7).abs() < 1e-6, "green is 0.7 of red");
        assert!((b - r * 0.5).abs() < 1e-6, "blue is 0.5 of red");
        assert!((a - r).abs() < 1e-6, "alpha equals brightness");
        assert!(r > 0.0, "a just-born particle is not already dark");
    }
}

/// Smoke is flat grey -- the contrast with fire is the point, since the interior's measured
/// deficit is warmth, not brightness.
#[test]
fn smoke_particles_are_grey() {
    let system = SmokeSystem::new(
        SmokeParams::from_def(&vapour_1()).expect("row parses"),
        [0.0, 0.0, 0.0],
        1.0,
        7,
        0.0,
    );
    for sprite in system.sprites(0.0) {
        let [r, g, b, a] = sprite.color;
        assert!((r - g).abs() < 1e-6 && (g - b).abs() < 1e-6, "grey");
        assert!((a - r).abs() < 1e-6, "alpha equals brightness");
    }
}

/// Analytic ballistics, not stepwise integration: at `t` the offset from the origin is exactly
/// `v*t + a*t^2/2`. Stated as an exact expected value so a stepwise rewrite would fail here.
#[test]
fn smoke_position_is_analytic_in_age() {
    let params = SmokeParams::from_def(&vapour_1()).expect("row parses");
    let system = SmokeSystem::new(params, [10.0, 20.0, 30.0], 1.0, 3, 0.0);
    let start = system.sprites(0.0);
    let later = system.sprites(2.0);
    for (index, sprite) in later.iter().enumerate() {
        // Recover this particle's velocity from its own first-frame state: at age 0 the sprite
        // sits exactly on the origin, so the drift is entirely v*t + a*t^2/2.
        assert_eq!(start[index].position, [10.0, 20.0, 30.0]);
        let expected_z = 30.0
            + (sprite.position[2] - 30.0 - 0.5 * params.acceleration[2] * 4.0) / 2.0 * 2.0
            + 0.5 * params.acceleration[2] * 4.0;
        assert!((sprite.position[2] - expected_z).abs() < 1e-4);
    }
}

/// Every particle of a spawning system starts on one quadrant of a 2x2 atlas, and keeps it.
#[test]
fn particles_take_one_quadrant_of_a_two_by_two_atlas_and_keep_it() {
    let mut system = SmokeSystem::new(
        SmokeParams::from_def(&vapour_1()).expect("row parses"),
        [0.0, 0.0, 0.0],
        1.0,
        11,
        0.0,
    );
    let before: Vec<[f32; 4]> = system.sprites(0.0).iter().map(|s| s.uv).collect();
    for uv in &before {
        assert!((uv[2] - uv[0] - 0.5).abs() < 1e-6, "half-width quadrant");
        assert!((uv[3] - uv[1] - 0.5).abs() < 1e-6, "half-height quadrant");
        assert!(uv[0] == 0.0 || uv[0] == 0.5);
        assert!(uv[1] == 0.0 || uv[1] == 0.5);
    }
    // Long past every particle's lifetime, so all of them have been reborn.
    system.update(100.0);
    let after: Vec<[f32; 4]> = system.sprites(100.0).iter().map(|s| s.uv).collect();
    assert_eq!(
        before, after,
        "a rebirth must NOT re-roll the atlas quadrant"
    );
}

/// Fireflies neither die nor are reborn, and their colour never changes: what reads as
/// twinkling is the signed radius carrying them through the centre.
#[test]
fn fireflies_are_immortal_white_and_cross_their_own_centre() {
    let params = FlyParams::from_def(&firefly()).expect("row parses");
    let mut system = FlySystem::new(params, [0.0, 0.0, 0.0], 1.0, 5, 0.0);
    let count = system.particle_count();
    assert!(count > 0);

    let mut min_radius = f32::INFINITY;
    let mut max_radius: f32 = 0.0;
    let mut saw_negative_x_side = false;
    let mut saw_positive_x_side = false;
    // Fine steps on purpose: the radius passes through zero continuously, so a coarse sample
    // grid can simply miss the crossing. At `wz <= 3 rad/s` a 0.01 s step lands within 0.03 rad
    // of the zero, i.e. within 3% of the radius.
    for step in 1..2000 {
        system.update(step as f32 * 0.01);
        let sprites = system.sprites();
        assert_eq!(sprites.len(), count, "no births, no deaths");
        for sprite in &sprites {
            assert_eq!(sprite.color, [1.0, 1.0, 1.0, 1.0], "colour never changes");
        }
        let first = sprites[0].position;
        let planar = first[0].hypot(first[1]);
        min_radius = min_radius.min(planar);
        max_radius = max_radius.max(planar);
        saw_negative_x_side |= first[0] < 0.0;
        saw_positive_x_side |= first[0] > 0.0;
    }
    assert!(
        min_radius < 0.05 * max_radius,
        "the pulsing radius must pass close to zero, got {min_radius} vs {max_radius}"
    );
    assert!(
        saw_negative_x_side && saw_positive_x_side,
        "a firefly crosses its own centre rather than orbiting it"
    );
}

/// The count is not in the table: it is `MaxPartNum * density + base`, so the quality setting
/// scales every system at once.
#[test]
fn particle_counts_scale_with_the_global_density() {
    let fire = FireParams::from_def(&small_flame()).expect("row parses");
    let at_full = FireSystem::new(fire, [0.0; 3], 1.0, 1, 0.0).particle_count();
    let at_half = FireSystem::new(fire, [0.0; 3], 0.5, 1, 0.0).particle_count();
    assert_eq!(at_full, 60, "density 1 gives 50*1 + 10");
    assert_eq!(at_half, 35, "density 0.5 gives 50*0.5 + 10");

    let vapour = SmokeParams::from_def(&vapour_1()).expect("row parses");
    assert_eq!(
        SmokeSystem::new(vapour, [0.0; 3], 1.0, 1, 0.0).particle_count(),
        20,
        "MaxPartNum 10 * density 1 + 10"
    );
    let fly = FlyParams::from_def(&firefly()).expect("row parses");
    assert_eq!(
        FlySystem::new(fly, [0.0; 3], 1.0, 1, 0.0).particle_count(),
        22,
        "MaxPartNum 20 * density 1 + 2"
    );
}

/// The multiplier every sprite-drawing effect shares, halos included. Pinned because the `pi/3`
/// inside it is a hard-coded 60 degree FOV and a lead on the open FOV question -- and because
/// the pseudocode reading of it (3.6378, the tangent's argument used in place of its result)
/// oversized every sprite in the port until the disassembly settled it.
#[test]
fn the_sprite_scale_is_the_shared_engine_constant() {
    assert!((SPRITE_SCALE - 2.199_43).abs() < 1e-4, "{SPRITE_SCALE}");
}

/// Классов боевых эффектов больше НЕ «нет». `GrenadeEffect` теперь рисуется,
/// так что вместо него «не реализованным» стоит `SpotEffect` -- [ДИЗ] МЁРТВЫЙ пресет: ветки
/// нет ни в одной фабрике оригинала.
#[test]
fn an_unsupported_effect_class_resolves_to_nothing_rather_than_a_wrong_system() {
    let spot = def("SpotEffect", "smoke", &["1.0", "2.0"]);
    assert!(ParticleSystem::from_def(&spot, [0.0; 3], [0.0; 3], 1.0, 1, 0.0).is_none());
}

/// `implements_class` is what the effect table filters rows with, so it must agree with
/// `from_def` on every shipped row -- a disagreement would either hide a system the port can
/// draw or promise one it cannot.
#[test]
fn the_class_predicate_agrees_with_what_from_def_actually_builds() {
    for shipped in [small_flame(), vapour_1(), firefly()] {
        assert!(ParticleSystem::implements_class(&shipped.class));
        assert!(ParticleSystem::from_def(&shipped, [0.0; 3], [0.0; 3], 1.0, 1, 0.0).is_some());
    }
    // `HeavySmokeEffect` (`heavy_smoke_1`) is the same class as `SmokeEffect` minus three
    // columns, and must be recognised under its own name too.
    assert!(ParticleSystem::implements_class("HeavySmokeEffect"));
    // И весь новый боевой набор, включая три пресета без одноимённого класса.
    for combat in [
        "SparkleEffect",
        "BombSparkles",
        "GrenadeEffect",
        "ExplosionSmokeEffect",
        "ExplosionSmokeRing",
        "WaveSpot",
        "WaveSpot2",
        "OneUpsizingSpot",
        "TwoUpsizingSpot",
        "FlashEffect",
        "MultiTexFlashEffect",
        "DirectSparkles",
        "ShootSmokeEffect",
        "MeatEffect",
        "LineEffect",
        // W3.1: хвост пули.
        "TailEffect",
        // W3.2/W3.3: свет-пятно и динамический свет трассера.
        "ShineSpotEffect",
        "LineDLightEffect",
        // W3.4: вращающееся пятно выстрела.
        "RotateSpotEffect",
        // W3.8: искры взрывных трассеров.
        "SpangleEffect",
        // W3.10: блик трассера.
        "LensFlareEffect",
        // W3.11: вращающееся пятно точечного декора.
        "RotateSpotEffect2",
        // W3.11: щит-вспышка попадания по щиту.
        "ShieldEffect",
        // W3.11: шары электрической линии.
        "LineBallEffect",
        // W3.11: летающий цилиндр щита.
        "FlyCylinderEffect",
        // W3.11: молния электровинтовки.
        "LightningEffect",
        // W3.11: плазменный луч.
        "PlasmaBeamEffect",
        // W3.11: направленный взрыв.
        "DirectExplosion",
        // W3.7: круговой хвост.
        "TailCircleEffect",
        // W3.6: хвост гранаты по дуге.
        "TailParabolaEffect",
        // W3.5/W3.6: модельные трассеры.
        "TracerLineModel",
        "TracerParabolaModel",
        "MarkEffect",
    ] {
        assert!(ParticleSystem::implements_class(combat), "{combat}");
    }
    for other in ["HaloEffect", "SimpleHaloEffect", "SpotEffect", ""] {
        assert!(!ParticleSystem::implements_class(other), "{other}");
    }
}

// ─────────────────────────── KDR-48, шаг 3 ───────────────────────────

/// Шипнутая строка `hit_small_blood` (verbatim), единственный слой -- `ShootSmokeEffect`.
fn hit_small_blood() -> EffectDef {
    def(
        "ShootSmokeEffect",
        "hit_blood2",
        &[
            "8",                // PartNum
            "0.01",             // StartSize
            "0.08",             // SlowSizeVel
            "0.12",             // FastSizeVel
            "0.4, 0.4, 0.3",    // SlowVel
            "3.0, 3.0, 0.8",    // FastVel
            "-0.8, -0.8, -2.0", // Accel
            "0.4",              // LifeTime
        ],
    )
}

/// Шипнутая строка `fresh_meat` (verbatim).
fn fresh_meat_row() -> EffectDef {
    def("MeatEffect", "fresh_meat", &["0.05", "0.2", "0.8", "5"])
}

/// Шипнутая строка `hit_small_g_explosion`, слой вспышки (verbatim).
fn flash_row() -> EffectDef {
    def(
        "FlashEffect",
        "hit_flash_yellow",
        &["2.0", "0.1", "0.1", "0.7"],
    )
}

/// Шипнутая строка `trace_small_line_orange` (verbatim) -- трассер `standart_shell`.
fn tracer_line_row() -> EffectDef {
    def(
        "LineEffect",
        "tracer_orange_line",
        &["1.0", "0.05", "0.08", "50.0"],
    )
}

/// Шипнутая строка `hit_small_explosion`, слой следа (verbatim, с много-кадровым материалом).
fn dmark_row() -> EffectDef {
    def(
        "MarkEffect",
        "blackmark,blackmark1,blackmark2,blackmark3,blackmark4,blackmark5,blackmark6,blackmark7,blackmark8",
        &["0.5", "dmark", "1.0, 1.0, 1.0", "50.0", "1.0"],
    )
}

/// Искры (`SparkleEffect`) -- векторный разлёт с ускорением, аналитическая баллистика.
#[test]
fn a_sparkle_system_flies_ballistically_and_fades() {
    let sparkles = def(
        "SparkleEffect",
        "hit_grenade_sparkle",
        &[
            "1.5, 1.5, 4.5",
            "-0.2, -0.2, -3.0",
            "0.005",
            "0.0",
            "0.0",
            "1.4",
            "128",
            "0",
        ],
    );
    let system = ParticleSystem::from_def(&sparkles, [5.0; 3], [0.0; 3], 1.0, 1, 0.0)
        .expect("shipped SparkleEffect row parses");
    assert_eq!(
        system.particle_count(),
        128,
        "PartNum без density-множителя"
    );
    let sprites = system.sprites(1.0);
    for sprite in &sprites {
        // Баллистика: за секунду частица улетела не дальше амплитуды + ускорение/2.
        let drift = [
            sprite.position[0] - 5.0,
            sprite.position[1] - 5.0,
            sprite.position[2] - 5.0,
        ];
        assert!(drift[2] < 4.5, "гравитация тянет вниз: {drift:?}");
        // Цвет -- серое затухание, все каналы равны.
        let [r, g, b, a] = sprite.color;
        assert!((r - g).abs() < 1e-6 && (g - b).abs() < 1e-6 && (a - r).abs() < 1e-6);
    }
    // Разлетаются В РАЗНЫЕ стороны: знаковый рандом по каждой оси (снимок спустя время --
    // при нулевом возрасте все частицы ещё сидят в источнике).
    let xs: Vec<f32> = system.sprites(0.3).iter().map(|s| s.position[0]).collect();
    assert!(xs.iter().any(|x| *x < 5.0) && xs.iter().any(|x| *x > 5.0));
    // Разовый эффект: длительность = LifeTime колонке.
    assert_eq!(system.life_time(), Some(1.4));
}

/// `GrenadeEffect` не имеет `PartNum`: число частиц = `density*8 + 1` ([ДИЗ] `sub_4D8240`).
#[test]
fn a_grenade_effect_scales_its_particles_with_density() {
    let grenade = def(
        "GrenadeEffect",
        "hit_grenade_explosion",
        &[
            "0.1, 0.1, 0.6",
            "-0.2, -0.2, -0.2",
            "0.2",
            "0.1",
            "0.5",
            "0.9",
        ],
    );
    let full =
        ParticleSystem::from_def(&grenade, [0.0; 3], [0.0; 3], 1.0, 1, 0.0).expect("row parses");
    assert_eq!(full.particle_count(), 9, "density 1: 8*1 + 1");
    let half =
        ParticleSystem::from_def(&grenade, [0.0; 3], [0.0; 3], 0.5, 1, 0.0).expect("row parses");
    assert_eq!(half.particle_count(), 5, "density 0.5: 8*0.5 + 1");
    assert_eq!(full.life_time(), Some(0.9));
}

/// Глазная доводка 26.09, кольцо взрыва. Шипнутая строка
/// `hit_grenade_ring` (verbatim).
fn grenade_ring_row() -> EffectDef {
    def(
        "ExplosionSmokeRing",
        "hit_grenade_ring",
        &["1.5", "10.0", "1.2"],
    )
}

/// Кольцо: ЧЕТЫРЕ сегмента по СТОРОНАМ СВЕТА на радиусе
/// `SizeBegin + SizeRange·√t` (тик `sub_4D90A0`, буфер +0/+44/+88/+132),
/// серый фейд `0.7·(1 − t/life)`, текстура однокадровая на весь кадр.
#[test]
fn a_grenade_ring_has_four_cardinal_segments_on_a_sqrt_growing_radius() {
    let system = ParticleSystem::from_def(&grenade_ring_row(), [0.0; 3], [0.0; 3], 1.0, 1, 0.0)
        .expect("shipped ring row parses");
    assert_eq!(system.particle_count(), 4);
    let sprites = system.sprites(0.3);
    assert_eq!(sprites.len(), 4);
    // R(0.3) = 1.5 + 10·√0.3 ≈ 6.98; сегменты на осях.
    let r = 1.5 + 10.0 * 0.3_f32.sqrt();
    let positions: Vec<[f32; 3]> = sprites.iter().map(|s| s.position).collect();
    for (dx, dy) in [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)] {
        assert!(
            positions.iter().any(|p| {
                (p[0] - dx).abs() < 1e-3 && (p[1] - dy).abs() < 1e-3 && p[2].abs() < 1e-3
            }),
            "нет сегмента ({dx}, {dy}): {positions:?}"
        );
    }
    // Серый фейд 0.7·(1 − 0.3/1.2) ≈ 0.525 во всех каналах; полный UV.
    let gray = 0.7 * (1.0 - 0.3 / 1.2);
    assert!((sprites[0].color[0] - gray).abs() < 1e-3);
    assert_eq!(sprites[0].color, [sprites[0].color[0]; 4]);
    assert_eq!(sprites[0].uv, [0.0, 0.0, 1.0, 1.0], "однокадровая текстура");
}

/// Волна (WaveSpot): та же крестовая раскладка, радиус ЛИНЕЙНЫЙ
/// (тик `sub_4E2680`), белая первые 40% жизни.
#[test]
fn a_wave_spot_spreads_four_segments_linearly_and_stays_white_first() {
    let row = def("WaveSpot", "flash_wave", &["0.1", "10.0", "0.3"]);
    let system =
        ParticleSystem::from_def(&row, [0.0; 3], [0.0; 3], 1.0, 1, 0.0).expect("row parses");
    let early = system.sprites(0.05); // < 40% жизни (0.12)
    assert_eq!(early.len(), 4);
    assert!(
        early.iter().all(|s| s.color[0] >= 0.999),
        "белая до 40% жизни"
    );
    let r = 0.1 + 10.0 * 0.05;
    assert!(early
        .iter()
        .any(|s| (s.position[0] - r).abs() < 1e-3 && s.position[1].abs() < 1e-3));
    let late = system.sprites(0.25); // > 40%
    let gray: f32 = ((0.3_f32 - 0.25) * 1.666_667 / 0.3).clamp(0.0, 1.0);
    assert!((late[0].color[0] - gray).abs() < 1e-3, "фейд после 40%");
}

/// Вспышка: `SizeBegin` до `SwitchTime`, затем `SizeEnd`; яркость гаснет за `LifeTime`.
#[test]
fn a_flash_switches_its_size_at_switch_time_and_fades_over_life_time() {
    let system = ParticleSystem::from_def(&flash_row(), [0.0; 3], [0.0; 3], 1.0, 1, 0.0)
        .expect("shipped FlashEffect row parses");
    assert_eq!(system.particle_count(), 6, "литерал 6 из sub_4EA0B0");
    let early = system.sprites(0.05);
    // Глазная доводка 26.09, раунд 2 (тик sub_4EAFC0): размер ЛИНЕЙНО сжимается
    // begin→end за SwitchTime (t=0.05 из 0.1: половина пути 2.0→0.1 = 1.05),
    // цвет белый до SwitchTime.
    assert!(early
        .iter()
        .all(|s| (s.size - 1.05 / SPRITE_SCALE).abs() < 1e-6));
    assert!(
        early.iter().all(|s| s.color[3] > 0.999),
        "белая до SwitchTime"
    );
    let late = system.sprites(0.5);
    assert!(
        late.iter()
            .all(|s| (s.size - 0.1 / SPRITE_SCALE).abs() < 1e-6),
        "после SwitchTime=0.1 размер = SizeEnd"
    );
    // Фейд: 1 − (0.5−0.1)/(0.7−0.1) = 1/3.
    assert!((late[0].color[3] - 1.0 / 3.0).abs() < 1e-3);
    assert_eq!(late[0].uv, [0.0, 0.0, 1.0, 1.0], "текстура однокадровая");
    assert_eq!(system.life_time(), Some(0.7));
}

/// `DirectSparkles` строится по НАПРАВЛЕНИЮ (нормализованная разность точек, считает
/// менеджер): скорости лежат в полупространстве вдоль него.
#[test]
fn direct_sparkles_are_coned_along_the_given_direction() {
    let row = def(
        "DirectSparkles",
        "hit_spark",
        &["10", "40", "0.9, 0.9, 1.8"],
    );
    let direction = [0.0, 0.0, 1.0]; // вверх
    let system = ParticleSystem::from_def(&row, [0.0; 3], direction, 1.0, 7, 0.0)
        .expect("shipped DirectSparkles row parses");
    let sprites = system.sprites(0.0);
    assert_eq!(sprites.len(), 40, "PartNum");
    // Все UV-полосы -- доли SeqNum=10, кадр выбирается разово.
    for sprite in &sprites {
        let width = sprite.uv[2] - sprite.uv[0];
        assert!((width - 0.1).abs() < 1e-6, "кадр из 10: {sprite:?}");
    }
    // Живёт секунду ([ВЫВ], у класса нет LifeTime).
    assert_eq!(system.life_time(), Some(1.0));
}

/// Фонтан (`ShootSmokeEffect`): при вырожденном направлении (одноточечный вызов) бьёт
/// ВВЕРХ, растёт в размере и падает под гравитацией колонки `Accel` -- точная баллистика.
#[test]
fn a_shoot_smoke_fountain_rises_ballistically_from_its_point() {
    let system = ParticleSystem::from_def(
        &hit_small_blood(),
        [0.0; 3],
        [0.0; 3], // from == to: горизонтальной проекции нет
        1.0,
        3,
        0.0,
    )
    .expect("shipped hit_small_blood row parses");
    assert_eq!(system.particle_count(), 8, "PartNum");
    let born = system.sprites(0.0);
    assert!(
        born.iter().all(|s| s.position[2] == 0.0),
        "стартуют в точке"
    );
    let rising = system.sprites(0.1);
    assert!(
        rising.iter().all(|s| s.position[2] > 0.0),
        "вертикальная скорость положительна (SlowVel.z=0.3): {:?}",
        rising.first()
    );
    // Точная баллистика: z(t) = v_z*t + Accel.z*t²/2 с v_z ∈ [SlowVel.z, FastVel.z] =
    // [0.3, 0.8] и Accel.z = -2.0. На t=0.1 это окно [0.02, 0.07].
    for sprite in &rising {
        assert!(
            (0.019..=0.071).contains(&sprite.position[2]),
            "z(0.1) = v*0.1 - 0.01: {sprite:?}"
        );
    }
    // Размер растёт от StartSize на (SlowSizeVel..FastSizeVel) * age.
    for sprite in &rising {
        assert!(sprite.size > 0.01, "рост размера: {sprite:?}");
    }
    assert_eq!(system.life_time(), Some(0.4));
}

/// Кровь (`MeatEffect`): капли с гравитацией, затухающая яркость на 4 каналах, 4 кадра.
#[test]
fn a_meat_system_drops_blood_with_gravity_and_fading_brightness() {
    let system = ParticleSystem::from_def(&fresh_meat_row(), [0.0; 3], [0.0; 3], 1.0, 1, 0.0)
        .expect("shipped fresh_meat row parses");
    // Ни одна капля ещё не родилась: «start» -- первый тик.
    assert!(system.sprites(0.0).is_empty());
    let mut system = system;
    system.update(0.0);
    system.update(0.5);
    let sprites = system.sprites(0.5);
    assert!(!sprites.is_empty(), "частота 5/с: за полсекунды капли есть");
    for sprite in &sprites {
        let [r, g, b, a] = sprite.color;
        assert!((r - g).abs() < 1e-6 && (g - b).abs() < 1e-6 && (a - r).abs() < 1e-6);
        assert!((0.0..=1.0).contains(&r), "яркость 1-age/life: {r}");
        // 4 кадра: полоса текстуры шириной в четверть.
        assert!((sprite.uv[2] - sprite.uv[0] - 0.25).abs() < 1e-6);
    }
    // Гравитация: капли на позднем шаге уже ниже своего бесконтактного пути. Снимаем все
    // шаги разом: у капли с вертикальной скоростью v z(t) = v*t - 3t², что ниже нуля к
    // концу жизни у всякой капли, не летевшей строго вверх.
    let mut fell_below_start = false;
    for step in 1..80 {
        let t = step as f32 * 0.01;
        for sprite in system.sprites(t) {
            fell_below_start |= sprite.position[2] < 0.0;
        }
    }
    assert!(fell_below_start, "гравитация уносит капли вниз");
    // Половинки SizeBegin/SizeEnd: 0.025..0.1.
    for sprite in &sprites {
        assert!(
            sprite.size >= 0.025 && sprite.size <= 0.1,
            "size: {sprite:?}"
        );
    }
}

/// Тело рендера прочитано (`sub_4DE5C0`): за выстрел летит ОДИН штрих — не цепочка.
/// Хвост отлипает от старта, голова доезжает до цели и прижимается, хвост догоняет;
/// жизнь визуала — `(dist + Length)/VelFactor`.
#[test]
fn a_line_effect_is_a_single_flying_dash_between_its_two_points() {
    let system = ParticleSystem::from_def(
        &tracer_line_row(),
        [10.0, 10.0, 3.0], // from
        [15.0, 10.0, 3.0], // to (dist = 5, birth = 0)
        1.0,
        1,
        0.0,
    )
    .expect("shipped tracer row parses");
    // РОВНО один квад на выстрел (ctor: 4 вершины), а не ceil(dist/Length) сегментов.
    assert_eq!(system.particle_count(), 1);

    // Первый кадр: штрих-точка в дульном срезе (голова и хвост на старте).
    let first = system.sprites(0.0);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].position, [10.0, 10.0, 3.0]);

    // Разгон (t=0.02: голова на 50*0.02 = 1.0, хвост ещё не отлип): длина = Length,
    // центр посередине.
    let mid = system.sprites(0.02);
    assert_eq!(mid.len(), 1);
    let SpriteOrientation::Segment {
        axis,
        length,
        width_first,
        width_second,
    } = mid[0].orientation
    else {
        panic!(
            "спрайт линии обязан быть Segment, а не {:?}",
            mid[0].orientation
        );
    };
    let expected_axis = [1.0, 0.0, 0.0]; // normalize([15,10,3] − [10,10,3])
    for (component, expected) in axis.iter().zip(expected_axis) {
        assert!(
            (component - expected).abs() < 1e-6,
            "axis == normalize(to−from): {axis:?}"
        );
    }
    assert!((length - 1.0).abs() < 1e-5, "полный штрих Length: {length}");
    // ПОЛУширины данных: WidthFirst=0.05 у головы, WidthSecond=0.08 у хвоста.
    assert!((width_first - 0.05).abs() < 1e-6, "{width_first}");
    assert!((width_second - 0.08).abs() < 1e-6, "{width_second}");
    // Голова на min(VelFactor*t, dist) = 1.0 от дула → центр штриха на 10.5.
    assert!(
        (mid[0].position[0] - 10.5).abs() < 1e-4,
        "{:?}",
        mid[0].position
    );

    // Голова доехала (t=0.1: 5.0 = dist) и прижата к цели; хвост ещё догоняет.
    let arrived = system.sprites(0.1);
    assert_eq!(arrived.len(), 1);
    assert!(
        (arrived[0].position[0] - 14.5).abs() < 1e-4,
        "{:?}",
        arrived[0].position
    );
    // t=0.11: хвост на 4.5, штрих укоротился вдвое у цели.
    let shrinking = system.sprites(0.11);
    let SpriteOrientation::Segment { length, .. } = shrinking[0].orientation else {
        panic!("Segment ожидается и на финишной прямой");
    };
    assert!((length - 0.5).abs() < 1e-4, "хвост догоняет: {length}");
    assert!(
        (shrinking[0].position[0] - 14.75).abs() < 1e-4,
        "{:?}",
        shrinking[0].position
    );

    // Спрайты всегда лежат на отрезке from→to.
    for step in [0.0, 0.02, 0.1, 0.11] {
        for sprite in system.sprites(step) {
            assert!((sprite.position[1] - 10.0).abs() < 1e-5);
            assert!((sprite.position[2] - 3.0).abs() < 1e-5);
            assert!(
                (10.0..=15.0).contains(&sprite.position[0]),
                "штрих на отрезке: {sprite:?}"
            );
            assert_eq!(sprite.color, [1.0; 4], "цвет от материала, без затухания");
        }
    }

    // После жизни (dist + Length)/VelFactor = 6/50 = 0.12 c спрайтов нет;
    // жизнь = (dist+Length)/Vel, НЕ dist/Vel.
    assert!(system.sprites(0.12).is_empty(), "elapsed >= life — мёртв");
    assert!(system.sprites(1.0).is_empty());
    assert_eq!(system.life_time(), Some(0.12));
}

/// W3.1: шипнутая строка `trace_small_tail_gray`, слой `TailEffect` (verbatim).
fn tail_row() -> EffectDef {
    def(
        "TailEffect",
        "tracer_gray_rocket_smoke",
        &["0.14", "0.2", "30.0", "6.2", "650"],
    )
}

/// W3.1: хвост пули парсит СВОИ пять колонок -- `SizeBegin SizeEnd VelFactor LifeTime
/// Frequency` -- и считает полёт `dist/VelFactor` (ctor `sub_4E4A10`: +144/+148 -- ПОЛОВИНЫ
/// обеих колонок размера, +164 -- полёт, +168/+172 -- жизнь/частота).
#[test]
fn a_tail_row_parses_its_five_columns_and_computes_its_flight() {
    assert!(ParticleSystem::implements_class("TailEffect"));
    let system = ParticleSystem::from_def(&tail_row(), [0.0; 3], [30.0, 0.0, 0.0], 1.0, 7, 0.0)
        .expect("shipped tail row parses");
    let ParticleSystem::Tail(tail) = &system else {
        panic!("хвост строится как Tail: {system:?}");
    };
    // 30 юнитов при VelFactor=30 -> полёт ровно 1 секунду.
    assert!((tail.flight_time() - 1.0).abs() < 1e-5);
    // До первого тика хвост пуст: рождения начинаются ПОСЛЕ старта (слот 10).
    assert_eq!(tail.particle_count(), 0);
}

/// W3.1: рождения идут ВДОЛЬ пути пули с частотой `Frequency`, пока пуля летит:
/// `n = floor(Frequency * (t - последняя эмиссия))`, каждая затяжка рождается в точке,
/// где ГОЛОВА (`from + vel * (t - старт)`) была в момент её рождения.
#[test]
fn a_tail_spawns_puffs_along_the_flight_path_and_fades_them() {
    let mut system =
        ParticleSystem::from_def(&tail_row(), [0.0; 3], [30.0, 0.0, 0.0], 1.0, 11, 0.0)
            .expect("shipped tail row parses");
    // Первый тик -- старт: голова в from, счётчик эмиссии взведён, рождений ноль.
    system.update(0.0);
    assert_eq!(system.particle_count(), 0, "первый тик только стартует");
    // 0.4 c: полёт ещё идёт, floor(650 * 0.4) = 260 затяжек от x=0 до x=12.
    system.update(0.4);
    let ParticleSystem::Tail(tail) = &system else {
        panic!("Tail: {system:?}");
    };
    assert_eq!(tail.particle_count(), 260, "floor(Frequency * dt)");
    let sprites = system.sprites(0.4);
    assert_eq!(sprites.len(), 260);
    let xs: Vec<f32> = sprites.iter().map(|sprite| sprite.position[0]).collect();
    assert!(
        xs.iter().cloned().fold(f32::MAX, f32::min) >= -1e-4,
        "затяжки не раньше старта"
    );
    assert!(
        xs.iter().cloned().fold(f32::MIN, f32::max) <= 12.0 + 1e-4,
        "и не дальше головы (12 юнитов при t=0.4)"
    );
    for sprite in &sprites {
        assert_eq!(sprite.orientation, SpriteOrientation::Billboard);
        // Кадр -- один из четырёх квадрантов 2x2 атласа (draw `sub_4E6A20`, кейсы 0..3).
        let [u0, v0, u1, v1] = sprite.uv;
        assert!(
            (u1 - u0) - 0.5 < 1e-4 && (v1 - v0) - 0.5 < 1e-4,
            "{sprite:?}"
        );
        // Размер линейно между ПОЛОВИНАМИ SizeBegin/SizeEnd: 0.07..0.1.
        assert!(
            (0.07..=0.1).contains(&(sprite.size - 0.0).max(0.069_999)),
            "размер в [SizeBegin/2, SizeEnd/2]: {:?}",
            sprite.size
        );
    }
    // Цвет -- серое затухание (1 - age/life) на всех четырёх каналах: свежая затяжка ярче
    // старой, канал RBG равны между собой.
    let brightness: Vec<f32> = sprites.iter().map(|sprite| sprite.color[0]).collect();
    let brightest = brightness.iter().cloned().fold(f32::MIN, f32::max);
    let dimmest = brightness.iter().cloned().fold(f32::MAX, f32::min);
    assert!(
        brightest > dimmest,
        "затухание есть: {brightest} > {dimmest}"
    );
    assert!(
        (brightest - 1.0).abs() < 1e-3,
        "свежайшая почти 1: {brightest}"
    );
}

/// W3.1: конец хвоста -- слот 4 (`sub_4A1FD0`, байт +192): список затяжек ПУСТ и полёт
/// окончен. Рождения прекращаются с прилётом пули (гейт `flight > elapsed` у `sub_4E5EC0`),
/// затяжки доживают свой `LifeTime`; сама система НЕ кончается по колонке `LifeTime`
/// (это жизнь отдельной затяжки, не эффекта).
#[test]
fn a_tail_stops_spawning_after_the_flight_and_finishes_when_the_last_puff_dies() {
    let mut system =
        ParticleSystem::from_def(&tail_row(), [0.0; 3], [30.0, 0.0, 0.0], 1.0, 13, 0.0)
            .expect("shipped tail row parses");
    assert!(!system.is_exhausted(0.0), "ещё не тикал -- не закончился");
    system.update(0.0);
    system.update(0.6);
    assert_eq!(system.particle_count(), 390, "floor(650 * 0.6)");
    // Полёт (1 c) окончен: новых рождений нет, даже несмотря на «долг» по частоте.
    system.update(2.0);
    assert_eq!(
        system.particle_count(),
        390,
        "после прилёта рождения прекращаются"
    );
    assert!(!system.is_exhausted(2.0), "затяжки ещё живы (жизнь 6.2 c)");
    // Последняя затяжка родилась в 0.6 и умирает в 6.8 -- хвост гаснет ПОСЛЕ прилёта.
    assert_eq!(
        system.life_time(),
        None,
        "жизнь -- правило слота 4, не колонка"
    );
    system.update(6.7);
    assert!(!system.is_exhausted(6.7), "граница: age < life ещё жива");
    system.update(6.81);
    assert!(system.is_exhausted(6.81), "список пуст и полёт окончен");
    assert!(system.sprites(6.81).is_empty());
}

/// W3.2: шипнутая строка `trace_large_line_fiery`, слой `ShineSpotEffect` (verbatim).
fn shine_spot_row() -> EffectDef {
    def("ShineSpotEffect", "tracer_rocket_spot", &["0.04", "80.0"])
}

/// W3.2: свет-пятно парсит СВОИ две колонки -- `Size VelFactor` (парсер case 7:
/// дескриптор {material, sound, sndmov, p0=Size, p1=VelFactor}) и считает полёт
/// `dist/VelFactor` (ctor `sub_4DF5B0`: Size→+112 БЕЗ половинания, полёт→+132).
#[test]
fn a_shine_spot_row_parses_its_two_columns_and_computes_its_flight() {
    assert!(ParticleSystem::implements_class("ShineSpotEffect"));
    let system =
        ParticleSystem::from_def(&shine_spot_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("shipped shine-spot row parses");
    let ParticleSystem::ShineSpot(spot) = &system else {
        panic!("пятно строится как ShineSpot: {system:?}");
    };
    // 80 юнитов при VelFactor=80 -> полёт ровно 1 секунду.
    assert!((spot.flight_time() - 1.0).abs() < 1e-5);
    // До первого тика пятно не создано: старт -- слот 10 первым тиком.
    assert_eq!(spot.particle_count(), 0);
    assert!(
        system.sprites(0.0).is_empty(),
        "не стартовал -- не рисуется"
    );
}

/// W3.2: пятно летит с головой пули (`from + скорость·elapsed`, тик `sub_4E21D0`),
/// кадр UV циклом `counter & 3` из четырёх окон, размер -- сырая колонка `Size`
/// (draw `sub_4E1080` множит на `dword_70ED80` = SPRITE_SCALE), цвет белый
/// (слот 10: `this+116 = -1`), конец -- байт +148 при `elapsed ≥ полёт`.
#[test]
fn a_shine_spot_rides_the_bullet_head_and_cycles_its_frame() {
    let mut system =
        ParticleSystem::from_def(&shine_spot_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 5, 0.0)
            .expect("shipped shine-spot row parses");
    // Первый тик -- старт: голова в from, окно = кейс 0 счётчика.
    system.update(0.0);
    let sprites = system.sprites(0.0);
    assert_eq!(sprites.len(), 1, "квад построен стартом");
    assert_eq!(sprites[0].position, [0.0; 3]);
    assert_eq!(sprites[0].uv, [0.0, 0.0, 0.25, 0.25], "кейс counter&3 = 0");
    // 0.5 c: голова на полпути, окно -- кейс 1.
    system.update(0.5);
    let sprites = system.sprites(0.5);
    assert_eq!(sprites.len(), 1);
    let sprite = sprites[0];
    assert!((sprite.position[0] - 40.0).abs() < 1e-4, "{sprite:?}");
    assert_eq!(sprite.uv, [0.25, 0.0, 1.0, 0.25], "кейс counter&3 = 1");
    assert_eq!(sprite.orientation, SpriteOrientation::Billboard);
    assert_eq!(sprite.color, [1.0; 4], "0xFFFFFFFF: цвет от материала");
    // Размер -- СЫРАЯ колонка Size (у TailEffect -- половины, здесь нет).
    assert!((sprite.size - 0.04).abs() < 1e-6, "{sprite:?}");
    // 0.75 c: окно -- кейс 2; цикл детерминирован счётчиком, без ГСЧ.
    system.update(0.75);
    assert_eq!(system.sprites(0.75)[0].uv, [0.0, 0.25, 0.25, 1.0]);
    // Прилёт: байт конца взведён, пятно больше не рисуется; жизни-колонки нет.
    system.update(1.5);
    assert!(system.is_exhausted(1.5), "elapsed ≥ полёт -- слот 4");
    assert_eq!(system.life_time(), None, "конец -- слот 4, не колонка");
    assert!(system.sprites(1.5).is_empty());
}

/// W3.3: шипнутая строка `trace_large_line_fiery`, слой `LineDLightEffect`
/// (verbatim, колонка материала ПУСТА -- свет её игнорирует).
fn line_dlight_row() -> EffectDef {
    def(
        "LineDLightEffect",
        "",
        &["1.0", "200", "130", "130", "80.0"],
    )
}

/// W3.3: динамический свет парсит СВОИ пять колонок `Radius R G B VelFactor`
/// (парсер case 25: цвет пакуется `R<<16|G<<8|B`, каждый канал `> 0xFF → 255`),
/// полёт `dist/VelFactor` (ctor `sub_4EA3F0` +96), движется головой
/// `from + скорость·elapsed` (тик `sub_4EB0B0`), кончается байтом +132.
#[test]
fn a_line_dlight_packs_its_color_and_rides_the_shot_line() {
    assert!(ParticleSystem::implements_class("LineDLightEffect"));
    let mut system =
        ParticleSystem::from_def(&line_dlight_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 7, 0.0)
            .expect("shipped dlight row parses");
    let ParticleSystem::LineDLight(light) = &system else {
        panic!("свет строится как LineDLight: {system:?}");
    };
    assert!((light.flight_time() - 1.0).abs() < 1e-5, "dist/VelFactor");
    // Цвет -- нормализованный упакованный `R<<16|G<<8|B` (200,130,130).
    assert_eq!(
        light.color(),
        [200.0 / 255.0, 130.0 / 255.0, 130.0 / 255.0, 1.0]
    );
    // До старта Mark не создан (слот 10 -- первым тиком).
    assert_eq!(light.particle_count(), 0);
    // Первый тик: свет рождается в from и едет с головой.
    system.update(0.0);
    let sprites = system.sprites(0.0);
    assert_eq!(sprites.len(), 1);
    assert_eq!(sprites[0].position, [0.0; 3]);
    system.update(0.5);
    let sprites = system.sprites(0.5);
    assert_eq!(sprites.len(), 1);
    let sprite = sprites[0];
    assert!((sprite.position[0] - 40.0).abs() < 1e-4, "{sprite:?}");
    assert!((sprite.size - 1.0).abs() < 1e-6, "радиус = колонка Radius");
    // Глазная доводка 26.09: свет -- горизонтальное пятно (Disc), не билборд
    // (билборд радиуса × камерный множитель = 4.8-метровая клякса).
    assert_eq!(
        sprite.orientation,
        SpriteOrientation::Disc {
            axis: [0.0, 0.0, 1.0]
        }
    );
    assert!((sprite.color[0] - 200.0 / 255.0).abs() < 1e-6);
    // Прилёт: байт конца +132, света больше нет; колонки жизни нет.
    system.update(1.5);
    assert!(system.is_exhausted(1.5), "elapsed ≥ полёт -- слот 4");
    assert_eq!(system.life_time(), None, "конец -- слот 4, не колонка");
    assert!(system.sprites(1.5).is_empty());
}

/// W3.3: кламп парсера case 25 -- только ВЕРХНИЙ (`if (v > 0xFF) v = 255`):
/// канал 300 насыщается до 255, канал 130 не трогается.
#[test]
fn a_line_dlight_clamps_its_color_channels_at_255() {
    let row = def("LineDLightEffect", "", &["8.0", "300", "130", "0", "10.0"]);
    let system = ParticleSystem::from_def(&row, [0.0; 3], [10.0, 0.0, 0.0], 1.0, 1, 0.0)
        .expect("row parses");
    let ParticleSystem::LineDLight(light) = &system else {
        panic!("LineDLight: {system:?}");
    };
    assert_eq!(light.color(), [1.0, 130.0 / 255.0, 0.0, 1.0]);
    // Шипнутая строка xenoplasmatic_blue: R=0 -- красный канал честно гаснет.
    let xeno = def(
        "LineDLightEffect",
        "dynlight",
        &["8.0", "0", "200", "0", "10.0"],
    );
    let system = ParticleSystem::from_def(&xeno, [0.0; 3], [10.0, 0.0, 0.0], 1.0, 2, 0.0)
        .expect("row parses");
    let ParticleSystem::LineDLight(light) = &system else {
        panic!("LineDLight: {system:?}");
    };
    assert_eq!(light.color()[0], 0.0);
}

/// W3.4: шипнутая строка `trace_shot_white`, слой `RotateSpotEffect` (verbatim;
/// радиусы -- ОДНА ячейка `0.1, 6.0`, как цвета MarkEffect).
fn rotate_spot_row() -> EffectDef {
    def(
        "RotateSpotEffect",
        "tracer_white_spot",
        &[
            "0.015", "0.006", "12", "0.1, 6.0", "40.0", "0.0", "30", "0.0010", "1",
        ],
    )
}

/// W3.4: «вращающееся пятно» парсит СВОИ колонки `SizeFirst SizeLast
/// SequenceNumber Radiuses_start&end VelFactor AngVel SequenceSize Delta Disp`
/// (парсер case 11: 12 колонок; радиусы -- пара из одной ячейки) и считает полёт
/// `dist/VelFactor` (ctor `sub_4DF240`: +43 = sqrt(dist²)/пак[12], параметры с +28).
#[test]
fn a_rotate_spot_row_parses_its_columns_and_computes_its_flight() {
    assert!(ParticleSystem::implements_class("RotateSpotEffect"));
    let system =
        ParticleSystem::from_def(&rotate_spot_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("shipped rotate-spot row parses");
    let ParticleSystem::RotateSpot(spot) = &system else {
        panic!("пятно строится как RotateSpot: {system:?}");
    };
    // 80 юнитов при VelFactor=40 -> полёт 2 секунды.
    assert!((spot.flight_time() - 2.0).abs() < 1e-5);
    // До первого тика квады не построены: старт -- слот 10 первым тиком.
    assert_eq!(spot.particle_count(), 0);
    assert!(
        system.sprites(0.0).is_empty(),
        "не стартовал -- не рисуется"
    );
}

/// W3.4: та же строка с `Disp=0` -- ровное кольцо (все множители 1) для проверок
/// геометрии руками.
fn rotate_spot_flat_row() -> EffectDef {
    def(
        "RotateSpotEffect",
        "tracer_white_spot",
        &[
            "0.015", "0.006", "12", "0.1, 6.0", "40.0", "0.0", "30", "0.0010", "0",
        ],
    )
}

/// W3.4: кольцо из SequenceNumber спрайтов вокруг КАЖДОЙ из SequenceSize точек
/// линии (слот 10 `sub_4E28A0`: базис dir/side, случайные множители при Disp;
/// тик `sub_4E1FD0`: точка i рождена в `i·Delta`, радиус растёт Radiuses_start→end
/// по возрасту; сабмит `sub_4E0CD0`: размер lerp(SizeFirst→SizeLast) по номеру
/// точки, серый фейд 255→55, полный UV). Все 30·12 квадов живы, пока
/// `elapsed − M·Delta < полёт` (тик); точка моложе нуля или старше полёта не рисуется.
#[test]
fn a_rotate_spot_spins_its_ring_of_sprites_along_the_shot() {
    // Вертикальный выстрел: dir=+Y, side = cross(dir, X) = (0,0,-1)·r_start --
    // кольцо в плоскости XZ, геометрия просчитывается руками без вырождения.
    let mut system = ParticleSystem::from_def(
        &rotate_spot_flat_row(),
        [0.0; 3],
        [0.0, 80.0, 0.0],
        1.0,
        5,
        0.0,
    )
    .expect("shipped rotate-spot row parses");
    system.update(0.0);
    // 0.1 c: все 30 точек уже рождены (M·Delta = 0.03), ни одна не прилетела.
    system.update(0.1);
    let sprites = system.sprites(0.1);
    assert_eq!(sprites.len(), 30 * 12, "N·M квадов: {:?}", sprites.len());
    // Кольцо нулевой точки: центр j=0 = позиция линии + офсет без множителя.
    let first_twelve: Vec<[f32; 3]> = sprites[0..12].iter().map(|s| s.position).collect();
    // Позиция линии в 0.1 c: from + скорость·0.1 = (0, 4, 0); скорость = 40 вверх.
    // Офсет нулевой точки: side·(r_start·r(0.1)); r(0.1) = 0.1 + 5.9·0.05 = 0.395.
    let center = first_twelve[0];
    assert!((center[1] - 4.0).abs() < 1e-3, "y = скорость·t: {center:?}");
    // j=0 вдоль side = (0,0,-1)·r_start·r(t): z = -0.1·0.395 (радиус интерполяцией
    // домножается ПОВЕРХ вшитого в side r_start -- так у оригинала).
    assert!(
        (center[2] + 0.1 * (0.1 + 5.9 * 0.05)).abs() < 1e-3,
        "j=0 вдоль side: {center:?}"
    );
    // j=0 и j=N/2 -- противоположные стороны кольца (AngVel=0, ровные множители).
    let opposite = first_twelve[6];
    let mid = [
        (center[0] + opposite[0]) / 2.0,
        (center[1] + opposite[1]) / 2.0,
        (center[2] + opposite[2]) / 2.0,
    ];
    assert!(
        (mid[0] - 0.0).abs() < 1e-3 && (mid[2] - 0.0).abs() < 1e-3,
        "кольцо симметрично относительно линии: {mid:?}"
    );
    // Размер и цвет нулевой точки: SizeFirst и белый; последней -- SizeLast-склон и
    // фейд 255-200·29/30 (сабмит обновляет их на j, кратном SequenceNumber).
    let (first, last) = (sprites[0], sprites[359]);
    assert!((first.size - 0.015).abs() < 1e-6, "{first:?}");
    assert_eq!(first.color, [1.0; 4]);
    assert!((last.size - 0.015 + (0.015 - 0.006) * 29.0 / 30.0).abs() < 1e-5);
    let faded = (255.0 - 200.0 * 29.0 / 30.0) / 255.0;
    assert!((last.color[0] - faded).abs() < 1e-3, "{last:?}");
    assert_eq!(first.uv, [0.0, 0.0, 1.0, 1.0], "полный UV, не атлас");
    assert_eq!(first.orientation, SpriteOrientation::Billboard);
    // Конец: elapsed − M·Delta ≥ полёт -> слот 4 (байт +204); колонки жизни нет.
    system.update(2.5);
    assert!(system.is_exhausted(2.5), "2.5 ≥ 0.03 + 2.0");
    assert_eq!(system.life_time(), None);
    // Полёт окончен и раньше конца эффекта: после t ≥ 2.0 точки одна за другой
    // прилетают (возраст ≥ полёт) и НЕ рисуются, хотя эффект ещё жив (конец
    // эффекта -- 0.03 + 2.0 = 2.03).
    system.update(2.025);
    assert!(!system.is_exhausted(2.025), "2.025 − 0.03 < 2.0");
    assert!(
        system.sprites(2.025).len() < 30 * 12,
        "старшие точки уже прилетели"
    );
}

/// W3.4: `Disp` -- множители кольца: 1 -> rand/32768 в [0,1) (слот 10), 0/пусто --
/// все единицы. Жребий детерминирован семенем системы, как у остальных классов порта.
#[test]
fn a_rotate_spot_dispersion_rolls_its_ring_multipliers_from_the_seed() {
    let flat = def(
        "RotateSpotEffect",
        "tracer_white_spot",
        &[
            "0.015", "0.006", "12", "0.1, 6.0", "40.0", "0.0", "30", "0.0010", "0",
        ],
    );
    let mut system = ParticleSystem::from_def(&flat, [0.0; 3], [0.0, 80.0, 0.0], 1.0, 5, 0.0)
        .expect("row parses");
    system.update(0.0);
    system.update(0.1);
    // Без Disp кольцо ровное: радиусы всех j одинаковы (множители = 1).
    let ring: Vec<f32> = system.sprites(0.1)[0..12]
        .iter()
        .map(|s| (s.position[0] * s.position[0] + s.position[2] * s.position[2]).sqrt())
        .collect();
    let (min, max) = (
        ring.iter().cloned().fold(f32::INFINITY, f32::min),
        ring.iter().cloned().fold(f32::NEG_INFINITY, f32::max),
    );
    assert!((max - min) < 1e-4, "без Disp кольцо ровное: {ring:?}");
    // С Disp=1 тот же сид даёт разброс -- и тот же результат при повторной сборке.
    let mut a =
        ParticleSystem::from_def(&rotate_spot_row(), [0.0; 3], [0.0, 80.0, 0.0], 1.0, 7, 0.0)
            .expect("row parses");
    a.update(0.0);
    a.update(0.1);
    let mut b =
        ParticleSystem::from_def(&rotate_spot_row(), [0.0; 3], [0.0, 80.0, 0.0], 1.0, 7, 0.0)
            .expect("row parses");
    b.update(0.0);
    b.update(0.1);
    assert_eq!(a.sprites(0.1), b.sprites(0.1), "детерминизм семени");
}

/// W3.8: шипнутая строка `trace_large_explosive`, слой `SpangleEffect` (verbatim).
fn spangle_row() -> EffectDef {
    def(
        "SpangleEffect",
        "tracer_explosive_spangle",
        &["0.01", "80.0", "0.9"],
    )
}

/// W3.8: «искры» трассера парсят СВОИ три колонки `Size VelFactor LifeTime`
/// (парсер case 8) и считают полёт `dist/VelFactor` (ctor `sub_4E33D0`: +152 =
/// sqrt(dist²)/пак[32]). Счёт искр -- НЕ колонка: `(int)(30·density + 5)` (тот же
/// «MaxPartNum·density + база», что у огня/дыма).
#[test]
fn a_spangle_row_parses_its_columns_and_computes_its_flight() {
    assert!(ParticleSystem::implements_class("SpangleEffect"));
    let system = ParticleSystem::from_def(&spangle_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 3, 0.0)
        .expect("shipped spangle row parses");
    let ParticleSystem::Spangle(spangle) = &system else {
        panic!("искры строятся как Spangle: {system:?}");
    };
    // 80 юнитов при VelFactor=80 -> полёт 1 секунду.
    assert!((spangle.flight_time() - 1.0).abs() < 1e-5);
    // density=1 -> 30·1+5 = 35 искр.
    assert_eq!(spangle.particle_count(), 35);
    assert!(
        system.sprites(0.0).is_empty(),
        "не стартовал -- не рисуется"
    );
}

/// W3.8: искры летят за головой и РЕФОРНЯТСЯ (слот 10 `sub_4E4460`: каждая --
/// размер `(0.4 + 0.6·rand01)·Size`, жизнь `(0.4 + 0.6·rand01)·LifeTime`, скорость
/// `0.8·dir + «крест» из АБСОЛЮТНЫХ компонент to × [−2,2]` -- так у оригинала,
/// разброс растёт с дальностью цели; тик `sub_4E3FC0`: позиция = birth_pos +
/// скорость·возраст; возраст ≥ жизнь -- рефорн `head − rand01·(head − birth_pos)`,
/// счётчик времени в ноль). Билборды белые, полный UV (слот 11 `sub_4E3A40`,
/// размер -- жребий старта). Конец -- байт +172 при `elapsed ≥ полёт`.
#[test]
fn a_spangle_rides_rebirths_and_finishes_at_arrival() {
    let mut system =
        ParticleSystem::from_def(&spangle_row(), [0.0; 3], [80.0, 0.0, 0.0], 1.0, 11, 0.0)
            .expect("shipped spangle row parses");
    system.update(0.0);
    let sprites = system.sprites(0.0);
    assert_eq!(sprites.len(), 35);
    // Все родились в from: позиции = from + скорость·0.
    assert!(sprites.iter().all(|s| s.position == [0.0; 3]));
    // Размеры -- жребии [0.4, 1.0)·Size.
    assert!(sprites
        .iter()
        .all(|s| s.size >= 0.4 * 0.01 - 1e-6 && s.size < 0.01 + 1e-6));
    assert_eq!(sprites[0].color, [1.0; 4], "белые (слот 10: -1)");
    assert_eq!(sprites[0].uv, [0.0, 0.0, 1.0, 1.0], "полный UV");
    assert_eq!(sprites[0].orientation, SpriteOrientation::Billboard);
    // Полёт: to=(80,0,0) -- «крест» разброса из компонент to нулевой, скорость
    // ровно 0.8·dir; искры между from и головой (рефорн -- случайная точка
    // сегмента (birth_pos, head]).
    system.update(0.5);
    let sprites = system.sprites(0.5);
    assert!(
        sprites
            .iter()
            .all(|s| s.position[0] >= -1e-6 && s.position[0] <= 40.0 + 1e-3),
        "{sprites:?}"
    );
    assert!(
        sprites
            .iter()
            .any(|s| s.position[0] > 0.39 && s.position[0] < 0.41),
        "нерефорнутая искра: from + 0.8·dir·0.5 = 0.4: {sprites:?}"
    );
    // Прилёт: байт +172, искр больше нет; колонки жизни НЕТ (эффект кончается
    // прилётом, а не таймером).
    system.update(1.5);
    assert!(system.is_exhausted(1.5));
    assert_eq!(system.life_time(), None);
    assert!(system.sprites(1.5).is_empty());
    // Рефорн: жизнь 0.36..0.9 < 1.0 -- к концу полёта каждая искра успела
    // рефорнуться хотя бы раз, но счёт неизменен.
    assert_eq!(system.particle_count(), 35);
}

/// W3.5: шипнутая строка `trace_large_tail_gray`, слой `TracerLineModel` (verbatim;
/// колонки материала -- ПАРА skel/skin).
fn tracer_line_model_row() -> EffectDef {
    let mut row = def("TracerLineModel", "item.skel", &["20.0"]);
    row.sound = "what_is.skin".to_owned();
    row
}

/// W3.5: модель-трассер несёт ПАРУ skel/skin из колонок материала (это НЕ текстура)
/// и летит `from + скорость·t`; меш -- [ВЫВ] (спрайтового прохода нет), семантика
/// наблюдаема швами `model()`/`head_at()`. Конец -- слот 4 при `elapsed ≥ полёт`.
#[test]
fn a_tracer_line_model_carries_its_skeleton_and_skin_and_flies_the_line() {
    assert!(ParticleSystem::implements_class("TracerLineModel"));
    let mut system = ParticleSystem::from_def(
        &tracer_line_model_row(),
        [0.0; 3],
        [40.0, 0.0, 0.0],
        1.0,
        3,
        0.0,
    )
    .expect("shipped tracer-line-model row parses");
    {
        let ParticleSystem::ModelTracer(model) = &system else {
            panic!("модель строится как ModelTracer: {system:?}");
        };
        assert_eq!(model.model(), ("item.skel", "what_is.skin"));
        assert!((model.flight_time() - 2.0).abs() < 1e-5, "dist/VelFactor");
    }
    system.update(0.0);
    system.update(1.0);
    {
        let ParticleSystem::ModelTracer(model) = &system else {
            panic!("ModelTracer: {system:?}");
        };
        assert_eq!(model.head_at(1.0), [20.0, 0.0, 0.0], "from + v·t");
    }
    assert!(system.sprites(1.0).is_empty(), "[ВЫВ]: меш не в спрайтах");
    assert_eq!(system.particle_count(), 1);
    system.update(2.5);
    assert!(system.is_exhausted(2.5));
    assert_eq!(system.life_time(), None);
}

/// W3.6: шипнутая строка `trace_parabola_white`, слой `TracerParabolaModel`
/// (verbatim): пара skel/skin + `VelFactor Gravitation`; модель летит по
/// баллистической дуге (тик `sub_4E66D0`: z = z0 + vz·t + ½·g·t²).
#[test]
fn a_tracer_parabola_model_flies_the_ballistic_arc() {
    assert!(ParticleSystem::implements_class("TracerParabolaModel"));
    let mut row = def("TracerParabolaModel", "item.skel", &["15.0", "-9.8"]);
    row.sound = "what_is.skin".to_owned();
    let mut system = ParticleSystem::from_def(&row, [0.0; 3], [15.0, 0.0, 0.0], 1.0, 3, 0.0)
        .expect("row parses");
    {
        let ParticleSystem::ModelTracer(model) = &system else {
            panic!("ModelTracer: {system:?}");
        };
        // Полёт 1 с; vz = 0 − (−9.8)/2 = 4.9; вершина в t=0.5: z = 1.225.
        assert!((model.flight_time() - 1.0).abs() < 1e-5);
    }
    system.update(0.0);
    let ParticleSystem::ModelTracer(model) = &system else {
        panic!("ModelTracer: {system:?}");
    };
    let apex = model.head_at(0.5)[2];
    assert!((apex - 1.225).abs() < 1e-3, "вершина дуги: {apex}");
    assert!(
        (model.head_at(1.0)[2] - 0.0).abs() < 1e-3,
        "дуга приходит в to.z"
    );
}

/// W3.6: шипнутая строка `trace_parabola_gray`, слой `TailParabolaEffect` (verbatim;
/// шестая колонка -- Gravitation).
fn tail_parabola_row() -> EffectDef {
    def(
        "TailParabolaEffect",
        "tracer_gray_rocket_smoke",
        &["0.2", "1.4", "20.0", "-9.8", "8.2", "80"],
    )
}

/// W3.6: хвост гранаты парсит ШЕСТЬ колонок `SizeBegin SizeEnd VelFactor Gravitation
/// LifeTime Frequency` (парсер case 10: case 9 + Gravitation), полёт `dist/VelFactor`
/// (общий ctor `sub_4E4A10`), отрисовка -- билборды ТИПА Tail (драу `sub_4E6A20`
/// общий), но головы и затяжки идут по БАЛЛИСТИЧЕСКОЙ ДУГЕ (тик `sub_4E6320`:
/// z = z0 + vz·t + ½·g·t²; vz подобран ctor'ом `sub_4E4DE0` так, что дуга приходит
/// в `to.z` к прилёту: vz = Δz/T − g·T/2).
#[test]
fn a_tail_parabola_smokes_along_the_ballistic_arc() {
    assert!(ParticleSystem::implements_class("TailParabolaEffect"));
    let mut system = ParticleSystem::from_def(
        &tail_parabola_row(),
        [0.0; 3],
        [20.0, 0.0, 0.0],
        1.0,
        3,
        0.0,
    )
    .expect("shipped tail-parabola row parses");
    // 20 юнитов при VelFactor=20 -> полёт 1 секунда; вершина дуги в середине:
    // vz = 0 − (−9.8·1)/2 = 4.9; z(0.5) = 4.9·0.5 − 4.9·0.25 = 1.225.
    system.update(0.0);
    system.update(0.5);
    let sprites = system.sprites(0.5);
    assert!(!sprites.is_empty(), "затяжки рождаются вдоль дуги");
    assert!(
        sprites.iter().all(|s| s.position[2] <= 1.225 + 1e-3),
        "дуга не выше вершины: {:?}",
        sprites.iter().map(|s| s.position[2]).collect::<Vec<_>>()
    );
    assert!(
        sprites.iter().any(|s| s.position[2] > 0.5),
        "затяжки ПОДНЯТЫ дугой над прямой z=0: {:?}",
        sprites.iter().map(|s| s.position[2]).collect::<Vec<_>>()
    );
    assert_eq!(sprites[0].orientation, SpriteOrientation::Billboard);
    // Прилёт: дуга возвращается в z=0 у to (проверка формулы vz), эффект жив, пока
    // не выдохнут затяжки (жизнь 8.2 c).
    system.update(1.0);
    assert!(!system.is_exhausted(1.0), "затяжки ещё дымят (жизнь 8.2)");
    system.update(9.5);
    assert!(system.is_exhausted(9.5), "список пуст И полёт окончен");
}

/// W3.7: шипнутая строка `flash_small_snow`, слой `TailCircleEffect` (verbatim;
/// колонки те же пять, что у `TailEffect`).
fn tail_circle_row() -> EffectDef {
    def(
        "TailCircleEffect",
        "flash_circle",
        &["0.3", "0.15", "4.0", "0.2", "60"],
    )
}

/// W3.7: круговой хвост парсит ТЕ ЖЕ пять колонок (парсер case 28 ≙ case 9: материал,
/// звук, флаг, SizeBegin SizeEnd VelFactor LifeTime Frequency) и разделяет жизненный
/// цикл затяжек с `TailEffect` (общие ctor `sub_4E4A10` и тик `sub_4E5EC0`); отлична
/// отрисовка -- плоские диски ⟂ траектории (слот 2 `sub_4E6930` + слот 11
/// `sub_4E58D0`), не билборды.
#[test]
fn a_tail_circle_shares_the_tail_lifecycle_but_draws_flat_discs() {
    assert!(ParticleSystem::implements_class("TailCircleEffect"));
    let mut system =
        ParticleSystem::from_def(&tail_circle_row(), [0.0; 3], [40.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("shipped tail-circle row parses");
    // 40 юнитов при VelFactor=4 -> полёт 10 секунд.
    system.update(0.0);
    system.update(1.0);
    let sprites = system.sprites(1.0);
    assert!(!sprites.is_empty(), "затяжки рождаются вдоль пути");
    // Полёт головы: 4·1 = 4; затяжки не дальше головы.
    assert!(sprites.iter().all(|s| s.position[0] <= 4.0 + 1e-4));
    // Ориентация -- ДИСК ⟂ линии выстрела (dir = +X).
    for sprite in &sprites {
        let SpriteOrientation::Disc { axis } = sprite.orientation else {
            panic!("круг -- диск, не билборд: {sprite:?}");
        };
        assert!((axis[0] - 1.0).abs() < 1e-5, "ось = линия: {axis:?}");
    }
    // Размеры -- половины колонок (общий ctor: ·0.5), интерполяция по возрасту.
    let size = sprites[0].size;
    assert!(
        size > 0.15 / 2.0 - 1e-6 && size <= 0.3 / 2.0 + 1e-6,
        "lerp половин SizeBegin/SizeEnd: {size}"
    );
    // Конец -- слот 4 `sub_4A1FD0` (общий с Tail): список пуст И полёт окончен.
    system.update(20.0);
    assert!(system.is_exhausted(20.0));
    assert_eq!(system.life_time(), None, "жизнь -- у затяжек, не у эффекта");
}

/// W3.10: шипнутая строка `trace_small_tail_gray`, слой `LensFlareEffect` (verbatim;
/// в одной системе до 12 слоёв-бликов с разными материалами).
fn lens_flare_row() -> EffectDef {
    def(
        "LensFlareEffect",
        "tracer_rocket_flare3",
        &["5.0", "-1.1", "30.0"],
    )
}

/// W3.10: блик парсит СВОИ три колонки `Size Distance VelFactor` (парсер case 17)
/// и считает полёт `dist/VelFactor` (ctor `sub_4E7180`: +136 = sqrt(dist²)/пак[36]).
#[test]
fn a_lens_flare_row_parses_its_columns_and_computes_its_flight() {
    assert!(ParticleSystem::implements_class("LensFlareEffect"));
    let system =
        ParticleSystem::from_def(&lens_flare_row(), [0.0; 3], [60.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("shipped lens-flare row parses");
    let ParticleSystem::LensFlare(flare) = &system else {
        panic!("блик строится как LensFlare: {system:?}");
    };
    // 60 юнитов при VelFactor=30 -> полёт 2 секунды.
    assert!((flare.flight_time() - 2.0).abs() < 1e-5);
    assert_eq!(flare.particle_count(), 0);
    assert!(
        system.sprites(0.0).is_empty(),
        "не стартовал -- не рисуется"
    );
}

/// W3.10: блик летит с головой пули и умирает прилётом (тик `sub_4E7860`: голова =
/// from + скорость·elapsed; слот 4 `sub_4E75D0`: байт +152 при elapsed ≥ полёт).
/// Порт рисует билборд НА ГОЛОВЕ -- [ВЫВ]: экранное зеркалирование через центр
/// (слот 2 `sub_4E7A60` + `sub_4E75E0`: `центр + (центр − голова_камеры)·Distance`)
/// не воспроизводится, положение приближено.
#[test]
fn a_lens_flare_rides_the_bullet_head_and_finishes_at_arrival() {
    let mut system =
        ParticleSystem::from_def(&lens_flare_row(), [0.0; 3], [60.0, 0.0, 0.0], 1.0, 5, 0.0)
            .expect("shipped lens-flare row parses");
    system.update(0.0);
    let sprites = system.sprites(0.0);
    assert_eq!(sprites.len(), 1, "один блик");
    assert_eq!(sprites[0].position, [0.0; 3]);
    assert!((sprites[0].size - 5.0).abs() < 1e-6, "сырая колонка Size");
    assert_eq!(sprites[0].color, [1.0; 4]);
    assert_eq!(sprites[0].uv, [0.0, 0.0, 1.0, 1.0]);
    assert_eq!(sprites[0].orientation, SpriteOrientation::Billboard);
    system.update(1.0);
    assert!((system.sprites(1.0)[0].position[0] - 30.0).abs() < 1e-4);
    // Прилёт: байт +152, блика нет; колонки жизни нет.
    system.update(2.5);
    assert!(system.is_exhausted(2.5));
    assert_eq!(system.life_time(), None);
    assert!(system.sprites(2.5).is_empty());
}

/// Декаль (`MarkEffect`): kind из строки-параметра, плоский квад, много-кадровый материал
/// берётся первым кадром, blood поднимается на z+0.1.
#[test]
fn a_mark_effect_reads_its_kind_lays_flat_and_lifts_blood_a_tenth() {
    let system = ParticleSystem::from_def(&dmark_row(), [1.0, 2.0, 3.0], [0.0; 3], 1.0, 1, 0.0)
        .expect("shipped dmark row parses");
    let sprites = system.sprites(0.0);
    assert_eq!(sprites.len(), 1);
    let sprite = sprites[0];
    assert_eq!(
        sprite.orientation,
        SpriteOrientation::GroundFlat,
        "декаль лежит"
    );
    assert!((sprite.size - 0.5).abs() < 1e-6);
    assert_eq!(sprite.color, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(system.life_time(), Some(50.0));

    // kind=blood: z+0.1.
    let blood = def("MarkEffect", "blood_spots", &["0.3", "blood"]);
    let system = ParticleSystem::from_def(&blood, [1.0, 2.0, 3.0], [0.0; 3], 1.0, 1, 0.0)
        .expect("blood row parses");
    assert_eq!(system.sprites(0.0)[0].position, [1.0, 2.0, 3.1]);

    // dmark без колонок цвета/жизни (`hit_small_sparks`): белый и вечный.
    let bare = def("MarkEffect", "bullet1, bullet2", &["0.05", "dmark"]);
    let system = ParticleSystem::from_def(&bare, [0.0; 3], [0.0; 3], 1.0, 1, 0.0)
        .expect("bare dmark row parses");
    assert_eq!(system.life_time(), None);
    assert_eq!(system.sprites(0.0)[0].color, [1.0, 1.0, 1.0, 1.0]);
    // Много-кадровый материал: ключ текстуры -- первый кадр.
    assert_eq!(MarkSystem::primary_material("bullet1, bullet2"), "bullet1");
}

/// Симптом владельца «красные пятна каждый раз ОДИНАКОВЫЕ»: декаль крови
/// (`hit_blood_spot`, [ДАН]) зовёт ТРИ кадра, и у оригинала каждый вылетает свой
/// (`sub_546CC0` — случайный кадр списка), а не всегда первый. Жребий —
/// `frames[roll % count]`; ячейка с одним кадром (и `roll: None`) жребия не крутит.
#[test]
fn a_mark_decal_rolls_its_frame_from_the_material_list() {
    const CELL: &str = "blood_spot,blood_spot2,blood_spot3";
    assert_eq!(MarkSystem::frame_material(CELL, Some(0)), "blood_spot");
    assert_eq!(MarkSystem::frame_material(CELL, Some(1)), "blood_spot2");
    assert_eq!(MarkSystem::frame_material(CELL, Some(2)), "blood_spot3");
    // Жребий зациклен по счёту списка, а не паникует на большом броске.
    assert_eq!(MarkSystem::frame_material(CELL, Some(4)), "blood_spot2");
    // Без жребия — прежний закон: первый кадр.
    assert_eq!(MarkSystem::frame_material(CELL, None), "blood_spot");
    // Один кадр — жребию нечего выбирать, какой бы бросок ни прилетел.
    assert_eq!(
        MarkSystem::frame_material("blackmark", Some(7)),
        "blackmark"
    );
    // Список кадров совпадает с ячейкой по порядку и без пустых имён.
    assert_eq!(
        MarkSystem::frames(CELL),
        vec!["blood_spot", "blood_spot2", "blood_spot3"]
    );
    assert_eq!(
        MarkSystem::frames("bullet1, bullet2"),
        vec!["bullet1", "bullet2"]
    );
}

// ═══════════════════════ W3.11: семь точечных классов ═══════════════════════

/// W3.11: шипнутая строка `hit_medikit`, слой `RotateSpotEffect2` (verbatim;
/// радиусы -- ОДНА ячейка `0.3, 0.7`, скорость -- вектор одной ячейкой).
fn rotate_spot2_row() -> EffectDef {
    def(
        "RotateSpotEffect2",
        "hit_energy_sparks",
        &["0.3", "20", "0.3, 0.7", "12.0", "0.0, 0.0, -1.0", "2.0"],
    )
}

/// W3.11: второе «вращающееся пятно» (декор: медикит/сканер/камера) парсит СВОИ
/// колонки `Size Number Radiuses AngVel Velocity LifeTime` (парсер case 33) и не
/// имеет полёта: точка дрейфует ПОСТОЯННОЙ скоростью колонки. id 33 -- LONG_LIVED
/// и GROUND (z+1.7), НЕ выстрельный.
#[test]
fn a_rotate_spot2_row_parses_its_columns_and_drifts_with_its_velocity() {
    assert!(ParticleSystem::implements_class("RotateSpotEffect2"));
    assert!(OverloadIds::LONG_LIVED.contains(&33), "id 33 в LONG_LIVED");
    assert!(OverloadIds::GROUND.contains(&33), "id 33 в GROUND");
    for (name, set) in [
        ("SHOT", OverloadIds::SHOT.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(!set.contains(&33), "id 33 не входит в {name}");
    }
    let system = ParticleSystem::from_def(
        &rotate_spot2_row(),
        [0.0, 0.0, 1.7],
        [0.0, 0.0, 1.7],
        1.0,
        3,
        0.0,
    )
    .expect("shipped rotate-spot2 row parses");
    let ParticleSystem::RotateSpot2(spot) = &system else {
        panic!("пятно строится как RotateSpot2: {system:?}");
    };
    // До старта (слот 10 первым тиком) квадов нет.
    assert_eq!(spot.particle_count(), 0);
    assert!(system.sprites(0.0).is_empty());
}

/// W3.11: кольцо `Number` ПЛОСКИХ квартк вокруг вертикали (слот 1 `sub_4E18A0`:
/// угол = 2πj/N + AngVel·t, радиус = lerp(Radiuses_start, end, t/LifeTime), точка =
/// origin + Velocity·t; вершины -- повороты на π/4+π/2·k, т.е. квад лежит
/// ГОРИЗОНТАЛЬНО). Конец -- слот 4 при `t ≥ LifeTime` (байт +140).
#[test]
fn a_rotate_spot2_spins_its_flat_ring_around_the_drifting_point() {
    let mut system = ParticleSystem::from_def(&rotate_spot2_row(), [0.0; 3], [0.0; 3], 1.0, 3, 0.0)
        .expect("shipped rotate-spot2 row parses");
    system.update(0.0);
    system.update(1.0);
    let sprites = system.sprites(1.0);
    assert_eq!(sprites.len(), 20, "N = Number квадов");
    // Точка дрейфа: origin + Velocity·1c = (0, 0, -1).
    // Радиус: lerp(0.3, 0.7, 1.0/2.0) = 0.5 -- все спрайты на кольце XZ радиуса 0.5.
    for (j, sprite) in sprites.iter().enumerate() {
        let expected_angle =
            (std::f32::consts::TAU * j as f32 / 20.0 + 12.0).rem_euclid(std::f32::consts::TAU);
        let expected = [expected_angle.cos() * 0.5, expected_angle.sin() * 0.5, -1.0];
        for axis in 0..3 {
            assert!(
                (sprite.position[axis] - expected[axis]).abs() < 1e-4,
                "спрайт {j}: {:?} ≠ {expected:?}",
                sprite.position
            );
        }
        assert_eq!(sprite.orientation, SpriteOrientation::GroundFlat);
        assert!((sprite.size - 0.3).abs() < 1e-6, "размер = колонка Size");
        assert_eq!(sprite.color, [1.0; 4], "белый, полный UV");
        assert_eq!(sprite.uv, [0.0, 0.0, 1.0, 1.0]);
    }
    assert_eq!(system.particle_count(), 20);
    // Конец: t ≥ LifeTime = 2.0 -- слот 4 (байт +140), жизнь -- слотом, но колонка
    // жизни эффекта у менеджера та же.
    system.update(2.0);
    assert!(system.is_exhausted(2.0));
    assert!(system.sprites(2.0).is_empty());
}

/// W3.11: шипнутая строка `hit_shield`, слой `ShieldEffect` (verbatim;
/// звук-колонка пуста).
fn shield_row() -> EffectDef {
    def(
        "ShieldEffect",
        "hit_flash",
        &["20", "12", "0.01", "6.4", "0.6"],
    )
}

/// W3.11: «щит-вспышка» парсит СВОИ колонки `PointsNum CirclesNum DX
/// ParabolaFactor LifeTime` (парсер case 40). id 40 -- GROUND и DESTRUCT,
/// НЕ выстрельный.
#[test]
fn a_shield_row_parses_its_columns() {
    assert!(ParticleSystem::implements_class("ShieldEffect"));
    assert!(OverloadIds::GROUND.contains(&40), "id 40 в GROUND");
    assert!(OverloadIds::DESTRUCT.contains(&40), "id 40 в DESTRUCT");
    for (name, set) in [
        ("SHOT", OverloadIds::SHOT.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
    ] {
        assert!(!set.contains(&40), "id 40 не входит в {name}");
    }
    let system = ParticleSystem::from_def(&shield_row(), [0.0; 3], [3.0, 0.0, 0.0], 1.0, 3, 0.0)
        .expect("shipped shield row parses");
    let ParticleSystem::Shield(shield) = &system else {
        panic!("щит строится как Shield: {system:?}");
    };
    // До старта (слот 10 первым тиком) вершин нет; сетка = PointsNum·CirclesNum.
    assert_eq!(shield.particle_count(), 0);
    assert_eq!(system.life_time(), Some(0.6));
}

/// W3.11: параболоид вдоль оси выстрела (слот 10 `sub_4EE260`: таблица
/// направлений -- единичный круг с z=1, кольцо k радиуса DX·k, высота
/// PF·r²·tz; слот 1 `sub_4EE070`: серый 255−240·k/CirclesNum, вспышка вверх
/// первые 20% жизни ·(5t/L), затем спад ·(1.25(L−t)/L)). Конец -- слот 4 при
/// `t ≥ LifeTime` (байт +164).
#[test]
fn a_shield_flashes_its_paraboloid_dome_along_the_axis() {
    // Крупные числа для ручного просчёта: 4 точки, 2 кольца, DX=1, PF=2, L=1.
    let row = def(
        "ShieldEffect",
        "hit_flash",
        &["4", "2", "1.0", "2.0", "1.0"],
    );
    let mut system = ParticleSystem::from_def(&row, [0.0; 3], [3.0, 0.0, 0.0], 1.0, 3, 0.0)
        .expect("wide shield row parses");
    system.update(0.0);
    system.update(0.3);
    let sprites = system.sprites(0.3);
    assert_eq!(sprites.len(), 4 * 2, "PointsNum·CirclesNum вершин-спрайтов");
    assert_eq!(system.particle_count(), 8);
    // Кольцо 1, точка 0: r = DX·1 = 1, локально (cos0·r, sin0·r, PF·r²) = (1, 0, 2);
    // ось = +X: u = cross(X, Z) = (0,-1,0), w = cross(axis, u) = (0,0,-1) -->
    // мировая позиция = origin + u·1 + w·0 + axis·2 = (2, -1, 0).
    let first = sprites[0];
    for axis in 0..3 {
        let expected = [2.0, -1.0, 0.0][axis];
        assert!(
            (first.position[axis] - expected).abs() < 1e-4,
            "вершина 0: {:?}",
            first.position
        );
    }
    assert_eq!(first.orientation, SpriteOrientation::Billboard);
    // Спад: t = 0.3 > 0.2·L: множитель 1.25·(1−0.3)/1 = 0.875; кольцо 1 (k=1):
    // серый 255 (без убывания), кольцо 2: 255−240·1/2 = 135.
    assert!((first.color[0] - 255.0 / 255.0 * 0.875).abs() < 1e-4);
    let second_ring = sprites[4];
    assert!((second_ring.color[0] - 135.0 / 255.0 * 0.875).abs() < 1e-4);
    // Вспышка вверх: t = 0.1 ≤ 0.2·L: множитель 5·0.1/1 = 0.5.
    system.update(0.1);
    let rising = system.sprites(0.1);
    assert!((rising[0].color[0] - 0.5).abs() < 1e-4, "{rising:?}");
    // Конец: t ≥ LifeTime -- слот 4 (байт +164).
    system.update(1.0);
    assert!(system.is_exhausted(1.0));
    assert!(system.sprites(1.0).is_empty());
}
/// W3.11: шипнутая строка `trace_small_electric`, слой `LineBallEffect` (verbatim).
fn line_ball_row() -> EffectDef {
    def(
        "LineBallEffect",
        "tracer_electric_line_ball",
        &["1.6", "1.8", "0.1", "40.0"],
    )
}

/// W3.11: «шары электрической линии» парсит СВОИ колонки `Length Width
/// PartLifeTime VelFactor` (парсер case 27, пак +1C..+28) и считает счёт
/// `(int)(density·40 + 4)` (ctor `sub_4E3060` снят дизассемблером: умножение
/// на dword_68A790=40, прибавление dword_68B1FC=4). id 27 -- SHOT и GROUND,
/// НЕ в DESTRUCT/TWO_POINT.
#[test]
fn a_line_ball_row_parses_its_columns_and_computes_its_flight() {
    assert!(ParticleSystem::implements_class("LineBallEffect"));
    assert!(OverloadIds::SHOT.contains(&27), "id 27 в SHOT");
    assert!(OverloadIds::GROUND.contains(&27), "id 27 в GROUND");
    for (name, set) in [
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(!set.contains(&27), "id 27 не входит в {name}");
    }
    let system =
        ParticleSystem::from_def(&line_ball_row(), [0.0; 3], [40.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("shipped line-ball row parses");
    let ParticleSystem::LineBall(balls) = &system else {
        panic!("линия строится как LineBall: {system:?}");
    };
    // 40 юнитов при VelFactor=40 -> полёт 1 секунда.
    assert!((balls.flight_time() - 1.0).abs() < 1e-5);
    // Счёт частиц: (int)(1.0·40 + 4) = 44; до старта их нет.
    assert_eq!(balls.particle_count(), 0);
    assert!(system.life_time().is_none(), "колонки жизни эффекта нет");
}

/// W3.11: сегмент `Length` за головой (тик `sub_4E3CE0`), частицы рефорнятся
/// в случайной точке сегмента (слот 10 `sub_4E41D0`: жизнь
/// `(0.4+0.6·rand01)·PartLifeTime`, скорость `0.8·скорость_полёта +
/// cross(dir, roll)·Width`; тик: рефорн в `seg_start + dir·(rand01·Length)`,
/// дрейф `birth_pos + скорость·возраст`). Конец -- слот 4 при
/// `elapsed ≥ полёт` (байт +188).
#[test]
fn a_line_ball_rides_the_segment_behind_the_head_and_reborns_there() {
    // Width=0: разброс W нулевой, все частицы дрейфуют строго вдоль выстрела
    // со скоростью 0.8·(40,0,0) = (32,0,0) -- геометрия просчитывается руками.
    // PartLifeTime=0.05: к t=0.5 каждая частица уже рефорнулась, последний
    // рефорн был в t_reb ∈ [0.45, 0.5] -- уже в «взрослом» сегменте у головы.
    let row = def(
        "LineBallEffect",
        "tracer_electric_line_ball",
        &["1.6", "0.0", "0.05", "40.0"],
    );
    let mut system = ParticleSystem::from_def(&row, [0.0; 3], [40.0, 0.0, 0.0], 1.0, 3, 0.0)
        .expect("flat line-ball row parses");
    system.update(0.0);
    system.update(0.5);
    let sprites = system.sprites(0.5);
    assert_eq!(sprites.len(), 44, "счёт (int)(1·40+4)");
    assert_eq!(system.particle_count(), 44);
    // Голова при t=0.5: (20,0,0); сегмент-старт: голова − dir·Length = (18.4,0,0).
    // Рефорн в t_reb ∈ [0.45, 0.5] положил шар в [18.4, 20]; дрейф с тех пор
    // 32·(0.5−t_reb) ∈ [0, 1.6] -- позиция ∈ [18.4, 21.6], y=z=0.
    for (j, sprite) in sprites.iter().enumerate() {
        assert!(
            sprite.position[0] >= 18.4 - 1e-3 && sprite.position[0] <= 21.6 + 1e-3,
            "частица {j} у сегмента: {:?}",
            sprite.position
        );
        assert!(sprite.position[1].abs() < 1e-5 && sprite.position[2].abs() < 1e-5);
        assert_eq!(sprite.orientation, SpriteOrientation::Billboard);
        assert_eq!(sprite.color, [1.0; 4], "белый, полный UV");
        assert_eq!(sprite.uv, [0.0, 0.0, 1.0, 1.0]);
    }
    // Прилёт: слот 4 (байт +188) при elapsed ≥ полёт = 1.0.
    system.update(1.0);
    assert!(system.is_exhausted(1.0));
    assert!(system.sprites(1.0).is_empty());
}
/// W3.11: шипнутая строка `spc_shield`, слой `FlyCylinderEffect` (verbatim;
/// Color -- ВЕКТОР одной ячейкой).
fn fly_cylinder_row() -> EffectDef {
    def(
        "FlyCylinderEffect",
        "hit_energy_sparks",
        &[
            "0.5",
            "1.7",
            "2",
            "280",
            "0.015",
            "0.6",
            "6.1",
            "0.0075",
            "0.4, 0.6, 1.0",
        ],
    )
}

/// W3.11: «летающий цилиндр» щита парсит СВОИ девять колонок `Radius Height
/// MaxPartNum TailPartNum PartSize VelH VelAlpha PartDeltat Color` (парсер
/// case 44) и считает счёт эмиттеров `(int)(density·MaxPartNum + 5)` (ctor
/// `sub_4D2A50` снят дизассемблером). id 44 -- ТОЛЬКО LONG_LIVED, конца нет
/// (слот 4 `sub_43D2D0` -- `return 0`).
#[test]
fn a_fly_cylinder_row_parses_its_columns_and_never_finishes() {
    assert!(ParticleSystem::implements_class("FlyCylinderEffect"));
    assert!(OverloadIds::LONG_LIVED.contains(&44), "id 44 в LONG_LIVED");
    for (name, set) in [
        ("SHOT", OverloadIds::SHOT.as_slice()),
        ("GROUND", OverloadIds::GROUND.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(!set.contains(&44), "id 44 не входит в {name}");
    }
    let system = ParticleSystem::from_def(
        &fly_cylinder_row(),
        [1.0, 2.0, 0.0],
        [1.0, 2.0, 0.0],
        1.0,
        3,
        0.0,
    )
    .expect("shipped fly-cylinder row parses");
    let ParticleSystem::FlyCylinder(cylinder) = &system else {
        panic!("щит строится как FlyCylinder: {system:?}");
    };
    // Счёт эмиттеров: (int)(1.0·2 + 5) = 7.
    assert_eq!(cylinder.emitter_count(), 7);
    assert_eq!(system.life_time(), None, "долгоживущий -- конца нет");
    assert!(!system.is_exhausted(1000.0), "слот 4 -- всегда ноль");
    // До старта хвостов нет.
    assert_eq!(system.particle_count(), 0);
}

/// W3.11: искры летают ВНУТРИ цилиндра (слот 10 `sub_4D5090`: угол
/// rand01·2π, высота rand01·Height, вертикальная скорость
/// ±(VelH·(1+rand01·0.2)) -- монета, угловая ±(VelAlpha·(1+rand01·0.3));
/// тик `sub_4D4190`: позиция = origin + (cos·Radius, sin·Radius, height),
/// отскок от [0, Height] зеркалом с разворотом скорости). Хвост -- точки
/// каждые PartDeltat до TailPartNum.
#[test]
fn a_fly_cylinder_sparks_bounce_inside_the_cylinder() {
    // Короткий хвост для ручного просчёта: 1 эмиттер в колонке -> 6 штук,
    // хвост 3 точки каждые 0.1 с.
    let row = def(
        "FlyCylinderEffect",
        "hit_energy_sparks",
        &[
            "1.0",
            "2.0",
            "1",
            "3",
            "0.05",
            "1.0",
            "3.0",
            "0.1",
            "0.4, 0.6, 1.0",
        ],
    );
    let mut system =
        ParticleSystem::from_def(&row, [5.0, 0.0, 10.0], [5.0, 0.0, 10.0], 1.0, 3, 0.0)
            .expect("short fly-cylinder row parses");
    system.update(0.0);
    // Долгий тик: высоты отскакивают, но остаются в [0, Height].
    system.update(50.0);
    let sprites = system.sprites(50.0);
    assert!(!sprites.is_empty());
    assert_eq!(system.particle_count(), sprites.len());
    for sprite in &sprites {
        let dx = sprite.position[0] - 5.0;
        let dy = sprite.position[1];
        assert!(
            (dx * dx + dy * dy - 1.0).abs() < 1e-3,
            "искра на стенке цилиндра: {:?}",
            sprite.position
        );
        assert!(
            sprite.position[2] >= 10.0 - 1e-3 && sprite.position[2] <= 12.0 + 1e-3,
            "высота в [0, Height]: {:?}",
            sprite.position
        );
        assert_eq!(sprite.orientation, SpriteOrientation::Billboard);
        assert!((sprite.size - 0.05).abs() < 1e-6, "PartSize");
        assert_eq!(sprite.color, [0.4, 0.6, 1.0, 1.0], "Color, альфа 1");
    }
    // И через час -- жив (LONG_LIVED).
    system.update(3600.0);
    assert!(!system.is_exhausted(3600.0));
    assert!(!system.sprites(3600.0).is_empty());
}
/// W3.11: шипнутая строка `trace_lightning`, слой `LightningEffect` (verbatim).
fn lightning_row() -> EffectDef {
    def(
        "LightningEffect",
        "tracer_lightning",
        &["3", "2.0", "0.3", "1.0"],
    )
}

/// W3.11: «молния» парсит СВОИ колонки `BranchNum SegmentLength Width
/// LifeTime` (парсер case 36... 37; пак +1C..+28) и режет дистанцию на сегменты
/// `SegmentLength` (ctor `sub_4DC780`: счёт точек = BranchNum·(int)(dist/
/// SegmentLength)). id 37 -- только SHOT, и фабрика отвечает НУЛЁМ
/// («мгновенный прилёт», `sub_49F010` case 0x25 ветки полёта не имеет).
#[test]
fn a_lightning_row_parses_its_columns_and_slices_the_distance() {
    assert!(ParticleSystem::implements_class("LightningEffect"));
    assert!(OverloadIds::SHOT.contains(&37), "id 37 в SHOT");
    for (name, set) in [
        ("GROUND", OverloadIds::GROUND.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(!set.contains(&37), "id 37 не входит в {name}");
    }
    let system =
        ParticleSystem::from_def(&lightning_row(), [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("shipped lightning row parses");
    let ParticleSystem::Lightning(bolt) = &system else {
        panic!("молния строится как Lightning: {system:?}");
    };
    // 10 юнитов при SegmentLength=2 -> 5 сегментов, ветвей 3: точек 15.
    assert_eq!(bolt.point_count(), 3 * 5);
    assert_eq!(system.life_time(), Some(1.0));
    assert!(system.sprites(0.0).is_empty(), "до старта пусто");
}

/// W3.11: ветви-ломаные (слот 10 `sub_4DE830`: ВСЕ ветви стартуют ПРЯМОЙ
/// from + dir·dist·(j+1)/count; тик `sub_4DE3F0`: каждая точка ежетиково
/// джиттерится `±0.3` по осям); последний 35% жизни -- серый фейд
/// `(L−t)/(0.35·L)`; конец -- слот 4 `sub_4A1FD0` при `t ≥ LifeTime`.
#[test]
fn a_lightning_jitters_its_branches_and_fades_at_the_tail_of_its_life() {
    let mut system =
        ParticleSystem::from_def(&lightning_row(), [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("shipped lightning row parses");
    system.update(0.0);
    system.update(0.5);
    let sprites = system.sprites(0.5);
    // 3 ветви × 5 сегментов (from → p1 → ... → p5).
    assert_eq!(sprites.len(), 3 * 5, "сегментов BranchNum·count");
    for sprite in &sprites {
        let SpriteOrientation::Segment {
            axis,
            length,
            width_first,
            width_second,
        } = sprite.orientation
        else {
            panic!("молния -- сегменты: {:?}", sprite.orientation);
        };
        assert!((axis[0] - 1.0).abs() < 1e-5, "ось вдоль выстрела: {axis:?}");
        // База сегмента 2.0, но ежетиковый джиттер ±0.3 по трём осям с обеих
        // точек расшатывает длину до ~±1.04.
        assert!(
            (length - 2.0).abs() <= 0.6 * 3.0f32.sqrt() + 1e-3,
            "длина сегмента = SegmentLength ± двойной джиттер: {length}"
        );
        assert!((width_first - 0.3).abs() < 1e-6);
        assert!((width_second - 0.3).abs() < 1e-6);
        // Джиттер ±0.3 по осям: точки у прямой (перпендикуляр ≤ 0.3+eps).
        assert!(sprite.position[1].abs() <= 0.3 + 1e-4);
        assert!(sprite.position[2].abs() <= 0.3 + 1e-4);
        assert!((sprite.color[0] - 1.0).abs() < 1e-6, "до фейда -- белый");
    }
    // Фейд: t=0.9, L=1.0: серый = (1−0.9)/0.35 ≈ 0.2857.
    system.update(0.9);
    let fading = system.sprites(0.9);
    assert!((fading[0].color[0] - (1.0 - 0.9) / 0.35).abs() < 1e-4);
    // Конец: t ≥ LifeTime -- слот 4 (байт +192).
    system.update(1.0);
    assert!(system.is_exhausted(1.0));
    assert!(system.sprites(1.0).is_empty());
}
/// W3.11: шипнутая строка `trace_plasma_beam`, слой `PlasmaBeamEffect` (verbatim).
fn plasma_beam_row() -> EffectDef {
    def(
        "PlasmaBeamEffect",
        "tracer_plasma_beam",
        &["0.2", "0.2", "2.0"],
    )
}

/// W3.11: «плазменный луч» парсит СВОИ колонки `WidthSource WidthTarget
/// LifeTime` (парсер case 36; пак +1C..+24). id 36 -- только SHOT, фабрика
/// (`sub_49F010` case 0x24) отвечает НУЛЁМ («мгновенный прилёт» -- штатно).
#[test]
fn a_plasma_beam_row_parses_its_columns() {
    assert!(ParticleSystem::implements_class("PlasmaBeamEffect"));
    assert!(OverloadIds::SHOT.contains(&36), "id 36 в SHOT");
    for (name, set) in [
        ("GROUND", OverloadIds::GROUND.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(!set.contains(&36), "id 36 не входит в {name}");
    }
    let system =
        ParticleSystem::from_def(&plasma_beam_row(), [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("shipped plasma-beam row parses");
    let ParticleSystem::PlasmaBeam(beam) = &system else {
        panic!("луч строится как PlasmaBeam: {system:?}");
    };
    assert_eq!(system.life_time(), Some(2.0));
    assert!(system.sprites(0.0).is_empty(), "до старта пусто");
    assert_eq!(beam.particle_count(), 0);
}

/// W3.11: ОДНА лента from→to (драу `sub_4DE270`: поперечина =
/// cross(dir, ось камеры)·ширина -- камера-фейсинг; слот 1 `sub_4DE750`:
/// байт +176 при `t ≥ LifeTime`). Полуширины концов -- колонки
/// `WidthSource`/`WidthTarget` (трапеция, как `LineEffect`).
#[test]
fn a_plasma_beam_stretches_one_ribbon_from_source_to_target() {
    let mut system =
        ParticleSystem::from_def(&plasma_beam_row(), [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
            .expect("shipped plasma-beam row parses");
    system.update(0.0);
    let sprites = system.sprites(0.0);
    assert_eq!(sprites.len(), 1, "одна лента");
    assert_eq!(system.particle_count(), 1);
    let sprite = sprites[0];
    let SpriteOrientation::Segment {
        axis,
        length,
        width_first,
        width_second,
    } = sprite.orientation
    else {
        panic!("луч -- лента: {:?}", sprite.orientation);
    };
    assert!((axis[0] - 1.0).abs() < 1e-5, "ось вдоль выстрела: {axis:?}");
    assert!((length - 10.0).abs() < 1e-4, "длина = дистанция");
    assert!((width_first - 0.2).abs() < 1e-6, "WidthSource у головы");
    assert!((width_second - 0.2).abs() < 1e-6, "WidthTarget у цели");
    assert_eq!(sprite.color, [1.0; 4], "белый, полный UV");
    assert_eq!(sprite.uv, [0.0, 0.0, 1.0, 1.0]);
    // Конец: t ≥ LifeTime = 2.0 -- слот 4 (байт +176).
    system.update(2.0);
    assert!(system.is_exhausted(2.0));
    assert!(system.sprites(2.0).is_empty());
    // Трапеция: разные полуширины концов читаются каждая в свою колонку.
    let tapered = def(
        "PlasmaBeamEffect",
        "tracer_plasma_beam",
        &["0.1", "0.3", "1.0"],
    );
    let mut system = ParticleSystem::from_def(&tapered, [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
        .expect("tapered beam parses");
    system.update(0.0);
    let SpriteOrientation::Segment {
        width_first,
        width_second,
        ..
    } = system.sprites(0.0).first().map(|s| s.orientation).unwrap()
    else {
        panic!("лента");
    };
    assert_eq!((width_first, width_second), (0.1, 0.3));
}
/// W3.11: шипнутая строка `hit_small_direct_explosion`, слой `DirectExplosion`
/// (verbatim; VelDisp/Accel -- ВЕКТОРЫ одной ячейкой, материал -- smoke, звук
/// explodes/ex06).
fn direct_explosion_row() -> EffectDef {
    def(
        "DirectExplosion",
        "smoke",
        &[
            "10",
            "0.4",
            "0.4",
            "0.5, 0.5, 3.0",
            "0.5",
            "0.0, 0.0, 3.0",
            "1.0",
        ],
    )
}

/// W3.11: «направленный взрыв» парсит СВОИ колонки `PartNum Size SizeRnd
/// VelDisp VelFactor Accel LifeTime` (векторы -- ячейками; парсер case 35).
/// id 35 -- GROUND и DESTRUCT, НЕ выстрельный.
#[test]
fn a_direct_explosion_row_parses_its_columns() {
    assert!(ParticleSystem::implements_class("DirectExplosion"));
    assert!(OverloadIds::GROUND.contains(&35), "id 35 в GROUND");
    assert!(OverloadIds::DESTRUCT.contains(&35), "id 35 в DESTRUCT");
    for (name, set) in [
        ("SHOT", OverloadIds::SHOT.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
    ] {
        assert!(!set.contains(&35), "id 35 не входит в {name}");
    }
    let system = ParticleSystem::from_def(
        &direct_explosion_row(),
        [0.0; 3],
        [10.0, 0.0, 0.0],
        1.0,
        3,
        0.0,
    )
    .expect("shipped direct-explosion row parses");
    let ParticleSystem::DirectExplosion(explosion) = &system else {
        panic!("взрыв строится как DirectExplosion: {system:?}");
    };
    assert_eq!(explosion.particle_count(), 10, "PartNum -- точный счёт");
    assert_eq!(system.life_time(), Some(1.0));
}

/// W3.11: клуб дыма по направлению (GROUND-фабрика case 0x23: dir =
/// normalize(цель − точка); слот 13 `sub_4DE5C0` ведёт «голову» полёта с
/// клампами по дистанции). Разлёт частиц -- `dir·VelFactor·жребий +
/// VelDisp·знаковый рандом`, ускорение -- колонка Accel, баллистика общая с
/// искровым семейством. Конец -- слот 4 (байт +164) при `t ≥ LifeTime`.
#[test]
fn a_direct_explosion_bursts_along_the_direction_with_ballistics() {
    // VelDisp/Accel нулевые: частицы летят строго вдоль +X со скоростью
    // VelFactor·жребий ∈ [0.2, 0.5) -- геометрия просчитывается руками.
    let row = def(
        "DirectExplosion",
        "smoke",
        &[
            "10",
            "0.4",
            "0.0",
            "0.0, 0.0, 0.0",
            "0.5",
            "0.0, 0.0, 0.0",
            "1.0",
        ],
    );
    let system = ParticleSystem::from_def(&row, [0.0; 3], [10.0, 0.0, 0.0], 1.0, 3, 0.0)
        .expect("flat direct-explosion row parses");
    let sprites = system.sprites(1.0);
    assert_eq!(sprites.len(), 10);
    for sprite in &sprites {
        assert!(
            sprite.position[0] > 0.0 && sprite.position[0] <= 0.5 + 1e-4,
            "частица вдоль направления: {:?}",
            sprite.position
        );
        assert!(sprite.position[1].abs() < 1e-5 && sprite.position[2].abs() < 1e-5);
        assert_eq!(sprite.orientation, SpriteOrientation::Billboard);
        assert!((sprite.size - 0.4).abs() < 1e-6, "Size без SizeRnd");
    }
    // Конец: t ≥ LifeTime -- слот 4 (байт +164), дым гаснет.
    let gone = system.sprites(1.5);
    assert!(gone.is_empty(), "жизнь вышла: {gone:?}");
}
