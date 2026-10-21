use super::*;

/// Шипнутые строки `3DEffects.txt` дословно (описания заменены заглушкой — колонка CP1251 портом не читается).
const TABLE: &str = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
ground_flame\tdesc\t1\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=0.05\tVelZ=0.2\tSizeBegin=0.04\tSizeRnd=0.03\tSizeRange=0.008\tLifeTime=3.8\tTurnsNum=-1\tReduceTime=4.0\n\
hit_huge_g_explosion_fire\tdesc\t11\n\
\t\t\tSmokeEffect\tsmoke\t\t0\tBirthRange=0.06\tVel=0.07, 0.07, 7.0\tAccel=-0.05, -0.05, -0.08\tSizeBegin=0.2\tSizeRnd=0.2\tSizeRange=0.4\tLifeTime=3.0\tMaxPartNum=50\tTurnsNum=0\tReduceTime=2.0\tbExp=0\n\
\t\t\tSparkleEffect\thit_grenade_grit\t\t\tVel=60.0, 60.0, 60.0\tAccel=-8.0, -8.0, -10.0\tSizeBegin=0.08\tSizeRnd=0.08\tSizeRange=0.03\tLifeTime=0.2\tPartNum=10\tbFull=0\n\
\t\t\tMarkEffect\tblackmark\t\t\tRadius=4.0\tdmark\tColor=1.0, 1.0, 1.0\tLifeTime=200.0\tSwitchTime=1.0\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=2.8\tVelZ=3.8\tSizeBegin=0.4\tSizeRnd=0.4\tSizeRange=0.3\tLifeTime=3.0\tTurnsNum=0\tReduceTime=3.0\n\
hit_small_sparks\tdesc\t3\n\
\t\t\tDirectSparkles\thit_spark\tstuff/ricoshot_00\t0\tSeqNum=10\tPartNum=1\tVelDisp=0.9, 0.9, 1.8\tVelFactor=2.0\tAccel=-0.1, -0.1, -6.0\tSizeBegin=0.02\tSizeRnd=0\tLifeTime=0.3\n\
\t\t\tMarkEffect\tbullet1, bullet2\t\t\tRadius=0.05\tdmark\n\
hit_small_blood\tdesc\t1\n\
\t\t\tShootSmokeEffect\thit_blood2\t\t\tPartNum=8\tStartSize=0.01\tSlowSizeVel=0.08\tFastSizeVel=0.12\tSlowVel=0.4, 0.4, 0.3\tFastVel=3.0, 3.0, 0.8\tAccel=-0.8, -0.8, -2.0\tLifeTime=0.4\n\
hit_large_blood\tdesc\t1\n\
\t\t\tShootSmokeEffect\thit_blood2\t\t\tPartNum=2\tStartSize=0.04\tSlowSizeVel=0.2\tFastSizeVel=0.3\tSlowVel=0.4, 0.4, 0.3\tFastVel=4.0, 4.0, 0.8\tAccel=-0.8, -0.8, -2.0\tLifeTime=0.6\n\
hit_blood_spot\tdesc\t1\n\
\t\t\tMarkEffect\tblood_spot,blood_spot2,blood_spot3\t\t\tRadius=1.4\tblood\tColor=1.0, 1.0, 1.0\tLifeTime=100.0\tSwitchTime=3.0\n\
fresh_meat\tdesc\t1\n\
\t\t\tMeatEffect\tfresh_meat\t\t0\tSizeBegin=0.05\tSizeEnd=0.2\tLifeTime=0.8\tFrequency=5\n\
trace_small_line_orange\tdesc\t1\n\
\t\t\tLineEffect\ttracer_orange_line\t\t1\tLength=1.0\tWidthFirst=0.05\tWidthSecond=0.08\tVelFactor=50.0\n\
trace_small_tail_gray\tdesc\t1\n\
\t\t\tTailEffect\ttracer_gray_rocket_smoke\t\t0\tSizeBegin=0.14\tSizeEnd=0.2\tVelFactor=30.0\tLifeTime=6.2\tFrequency=650\n\
trace_large_line_fiery\tdesc\t2\n\
\t\t\tShineSpotEffect\ttracer_rocket_spot\t\t0\tSize=0.04\tVelFactor=80.0\n\
\t\t\tLineDLightEffect\t\t\t0\tRadius=1.0\tR=200\tG=130\tB=130\tVelFactor=80.0\n\
trace_shot_white\tdesc\t1\n\
\t\t\tRotateSpotEffect\ttracer_white_spot\t\t1\tSizeFirst=0.015\tSizeLast=0.006\tSequenceNumber=12\tRadiuses_start&end=0.1, 6.0\tVelFactor=40.0\tAngVel=0.0\tSequenceSize=30\tDelta=0.0010\tDisp=1\n\
trace_large_explosive\tdesc\t3\n\
\t\t\tSpangleEffect\ttracer_explosive_spangle\t\t\tSize=0.01\tVelFactor=80.0\tLifeTime=0.9\n\
trace_small_tail_gray2\tdesc\t2\n\
\t\t\tLensFlareEffect\ttracer_rocket_flare3\t\t\tSize=5.0\tDistance=-1.1\tVelFactor=30.0\n\
flash_small_snow\tdesc\t1\n\
\t\t\tTailCircleEffect\tflash_circle\t\t\tSizeBegin=0.3\tSizeEnd=0.15\tVelFactor=4.0\tLifeTime=0.2\tFrequency=60\n\
trace_parabola_gray\tdesc\t2\n\
\t\t\tTailParabolaEffect\ttracer_gray_rocket_smoke\t\t\tSizeBegin=0.2\tSizeEnd=1.4\tVelFactor=20.0\tGravitation=-9.8\tLifeTime=8.2\tFrequency=80\n\
trace_large_tail_gray2\tdesc\t1\n\
\t\t\tTracerLineModel\titem.skel\twhat_is.skin\t0\tVelFactor=20.0\n\
trace_electric_ball2\tdesc\t1\n\
\t\t\tLineBallEffect\ttracer_electric_line_ball\t\t\tLength=1.6\tWidth=1.8\tPartLifeTime=0.1\tVelFactor=40.0\n";

fn table() -> EffectTable {
    EffectTable::parse(TABLE)
}

/// Синтетика для порядка слоёв: `LineEffect` (реализованный полётный) и `LightningEffect` (id 37, ветка нуля) в обоих порядках, плюс голая молния; строки по составу шипнутых `trace_lightning`/`trace_long_line_*`.
const P7_ORDER_TABLE: &str = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
trace_line_then_lightning\tdesc\t2\n\
\t\t\tLineEffect\ttracer_red_line\t\t1\tLength=1.0\tWidthFirst=0.05\tWidthSecond=0.08\tVelFactor=50.0\n\
\t\t\tLightningEffect\ttracer_lightning\t\t0\tBranchNum=3\tSegmentLength=2.0\tWidth=0.3\tLifeTime=1.0\n\
trace_lightning_then_line\tdesc\t2\n\
\t\t\tLightningEffect\ttracer_lightning\t\t0\tBranchNum=3\tSegmentLength=2.0\tWidth=0.3\tLifeTime=1.0\n\
\t\t\tLineEffect\ttracer_red_line\t\t1\tLength=1.0\tWidthFirst=0.05\tWidthSecond=0.08\tVelFactor=50.0\n\
trace_lightning\tdesc\t1\n\
\t\t\tLightningEffect\ttracer_lightning\t\t0\tBranchNum=3\tSegmentLength=2.0\tWidth=0.3\tLifeTime=1.0\n";

/// Контракт §6.1: реализованный трассер отвечает `now + dist/VelFactor` — АБСОЛЮТНОЕ время; приёмник (`sub_5BA230`, поле `+0x4C`) `now` второй раз не прибавляет.
#[test]
fn play_shot_returns_now_plus_flight_for_an_implemented_tracer() {
    let mut manager = EffectManager::new(1.0);
    let from = [0.0; 3];
    let to = [10.0, 0.0, 0.0];
    let arrival = manager.play_shot(&table(), "trace_small_line_orange", from, to, 5.0);
    let expected = 5.0 + 10.0 / 50.0;
    assert!(
        (arrival - expected).abs() < 1e-4,
        "now + distance3d/VelFactor: ждали {expected}, получили {arrival}"
    );
    // Трассер и РИСУЕТСЯ: «что нарисовано» и «сколько летит» не расходятся.
    assert_eq!(manager.live_systems(), vec!["trace_small_line_orange"]);
    // Концы читаются швом: from → to ровно те, что поданы.
    assert_eq!(manager.debug_line_ends(), vec![(from, to)]);
}

/// `TailEffect` (id 9) входит ТОЛЬКО в набор выстрельной перегрузки `sub_49F010` ([`OverloadIds::SHOT`]; в GROUND/TWO_POINT/LONG_LIVED/DESTRUCT его нет) и отвечает полётом `dist/VelFactor` из колонки 2 (case 9 фабрики: `sqrt(dist²)/v130 + eps`).
#[test]
fn a_tail_tracer_spawns_only_through_the_shot_route_and_reports_its_flight() {
    let routes: [(&str, &[u32]); 4] = [
        ("GROUND", &OverloadIds::GROUND),
        ("TWO_POINT", &OverloadIds::TWO_POINT),
        ("LONG_LIVED", &OverloadIds::LONG_LIVED),
        ("DESTRUCT", &OverloadIds::DESTRUCT),
    ];
    for (name, set) in routes {
        assert!(!set.contains(&9), "id 9 не входит в {name}");
    }
    assert!(OverloadIds::SHOT.contains(&9), "id 9 входит в SHOT");

    let mut manager = EffectManager::new(1.0);
    let from = [0.0, 0.0, 1.0];
    let to = [30.0, 0.0, 1.0];
    // Прилёт = now + dist/30 (eps `dword_70D960` не переносится, как у LineEffect).
    let arrival = manager.play_shot(&table(), "trace_small_tail_gray", from, to, 2.0);
    assert!(
        (arrival - (2.0 + 30.0 / 30.0)).abs() < 1e-4,
        "now + dist/VelFactor: {arrival}"
    );
    assert_eq!(manager.live_systems(), vec!["trace_small_tail_gray"]);
    // Хвост РИСУЕТСЯ: после пары тиков у системы есть спрайты материала слоя.
    manager.tick(2.0);
    manager.tick(2.5);
    let sprites = manager.sprites_by_material(2.5);
    assert!(
        sprites
            .iter()
            .any(|(material, group)| material == "tracer_gray_rocket_smoke" && !group.is_empty()),
        "хвост дымит: {sprites:?}"
    );
    manager.tick(10.0);
    assert!(
        manager.is_empty(),
        "после полёта и жизни затяжек эффект снят слотом 4"
    );

    // Маршруты «посадка на землю» (GROUND) и двухточечный (TWO_POINT) id 9 не порождают.
    let mut ground = EffectManager::new(1.0);
    assert!(ground
        .play_ground(&table(), "trace_small_tail_gray", from, to, 0.0, 0.0)
        .is_none());
    assert!(ground.is_empty());
}

/// `ShineSpotEffect` (id 7) входит ТОЛЬКО в выстрельную перегрузку `sub_49F010` ([`OverloadIds::SHOT`]) и отвечает полётом `dist/VelFactor` из колонки 1 (case 7 фабрики: `sqrt(dist²)/дескриптор+32 + eps`).
#[test]
fn a_shine_spot_tracer_spawns_only_through_the_shot_route_and_reports_its_flight() {
    for (name, set) in [
        ("GROUND", OverloadIds::GROUND.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(!set.contains(&7), "id 7 не входит в {name}");
    }
    assert!(OverloadIds::SHOT.contains(&7), "id 7 входит в SHOT");

    let mut manager = EffectManager::new(1.0);
    let from = [0.0, 0.0, 1.0];
    let to = [80.0, 0.0, 1.0];
    // Прилёт = now + dist/80 (eps `dword_70D960` не переносится, как у case 1).
    let arrival = manager.play_shot(&table(), "trace_large_line_fiery", from, to, 2.0);
    assert!(
        (arrival - (2.0 + 80.0 / 80.0)).abs() < 1e-4,
        "now + dist/VelFactor: {arrival}"
    );
    // Оба слоя системы живы — по записи на слой (пятно + свет), как у оригинала: каждый слой — свой объект-эффект в живом списке (`sub_49BF30`).
    assert_eq!(
        manager.live_systems(),
        vec!["trace_large_line_fiery", "trace_large_line_fiery"]
    );
    // Пятно РИСУЕТСЯ материалом слоя (tracer_rocket_spot).
    manager.tick(2.0);
    manager.tick(2.5);
    let sprites = manager.sprites_by_material(2.5);
    assert!(
        sprites
            .iter()
            .any(|(material, group)| material == "tracer_rocket_spot" && !group.is_empty()),
        "пятно летит: {sprites:?}"
    );
    // После прилёта (t ≥ 3.0) оба слоя сняты слотом 4.
    manager.tick(3.5);
    assert!(manager.is_empty(), "пуля прилетела -- эффект снят");

    // GROUND-маршрут id 7 не порождает.
    let mut ground = EffectManager::new(1.0);
    assert!(ground
        .play_ground(&table(), "trace_large_line_fiery", from, to, 0.0, 0.0)
        .is_none());
    assert!(ground.is_empty());
}

/// `LineDLightEffect` (id 25) — выстрельный (SHOT), полёт `dist/VelFactor` из колонки 4 (case 0x19: `sqrt(dist²)/карта[25][2] + eps`, за колонками Radius/R/G/B); материал слоя — ЗАШИТАЯ строка `"dynlight"` слота 10 (`sub_4EB390`): пустая колонка материала у 27 из 28 шипнутых строк не мешает свету рисоваться.
#[test]
fn a_line_dlight_tracer_draws_through_the_hardcoded_dynlight_material() {
    for (name, set) in [
        ("GROUND", OverloadIds::GROUND.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(!set.contains(&25), "id 25 не входит в {name}");
    }
    assert!(OverloadIds::SHOT.contains(&25), "id 25 входит в SHOT");

    let mut manager = EffectManager::new(1.0);
    let from = [0.0, 0.0, 1.0];
    let to = [80.0, 0.0, 1.0];
    // Оба слоя с VelFactor=80: прилёт одинаков; ПОСЛЕДНИЙ полётный слой (LineDLight) выигрывает перезапись ответа.
    let arrival = manager.play_shot(&table(), "trace_large_line_fiery", from, to, 2.0);
    assert!(
        (arrival - 3.0).abs() < 1e-4,
        "now + dist/VelFactor: {arrival}"
    );
    manager.tick(2.0);
    manager.tick(2.5);
    let sprites = manager.sprites_by_material(2.5);
    // Свет рисуется материалом «dynlight», НЕ пустой колонкой слоя.
    let light = sprites
        .iter()
        .find(|(material, _)| material == "dynlight")
        .unwrap_or_else(|| panic!("нет группы dynlight: {sprites:?}"));
    assert_eq!(light.1.len(), 1, "одна движущаяся точка света, не серия");
    let sprite = light.1[0];
    assert!((sprite.position[0] - 40.0).abs() < 1e-4, "{sprite:?}");
    assert_eq!(
        sprite.color,
        [200.0 / 255.0, 130.0 / 255.0, 130.0 / 255.0, 1.0]
    );
    // Группы с ПУСТЫМ именем материала быть не должно.
    assert!(
        sprites.iter().all(|(material, _)| !material.is_empty()),
        "пустой материал не рисуется: {sprites:?}"
    );
}

/// `RotateSpotEffect` (id 11) — выстрельный И наземный (SHOT + GROUND с z+1.7), полёт `dist/VelFactor` из колонки 4 (case 0xB фабрики: за парой радиусов), рисуется материалом слоя кольцами билбордов.
#[test]
fn a_rotate_spot_tracer_answers_its_flight_and_draws_both_routes() {
    assert!(OverloadIds::SHOT.contains(&11), "id 11 входит в SHOT");
    assert!(OverloadIds::GROUND.contains(&11), "id 11 входит в GROUND");

    let mut manager = EffectManager::new(1.0);
    let from = [0.0, 0.0, 1.0];
    let to = [80.0, 0.0, 1.0];
    // Прилёт = now + dist/40 (eps `dword_70D960` не переносится, как у case 1).
    let arrival = manager.play_shot(&table(), "trace_shot_white", from, to, 2.0);
    assert!(
        (arrival - (2.0 + 80.0 / 40.0)).abs() < 1e-4,
        "now + dist/VelFactor: {arrival}"
    );
    assert_eq!(manager.live_systems(), vec!["trace_shot_white"]);
    // Кольца рисуются материалом слоя (tracer_white_spot).
    manager.tick(2.0);
    manager.tick(2.5);
    let sprites = manager.sprites_by_material(2.5);
    assert!(
        sprites
            .iter()
            .any(|(material, group)| material == "tracer_white_spot" && !group.is_empty()),
        "кольца летят: {sprites:?}"
    );
    // После прилёта последней точки (t ≥ 2.0 + 0.03 + 2.0) эффект снят слотом 4.
    manager.tick(4.5);
    assert!(
        manager.is_empty(),
        "последняя точка прилетела -- эффект снят"
    );

    // GROUND-маршрут тоже порождает пятно (посадка с z+1.7 — spawn_with_key).
    let mut ground = EffectManager::new(1.0);
    assert!(ground
        .play_ground(&table(), "trace_shot_white", from, to, 0.0, 0.0)
        .is_some());
    assert!(!ground.is_empty());
}

/// `SpangleEffect` (id 8) — только выстрельный (SHOT), полёт `dist/VelFactor` из колонки 1 (case 8 фабрики: `sqrt(dist²)/пак[32] + eps`), искры рисуются материалом слоя.
#[test]
fn a_spangle_tracer_answers_its_flight_and_sparks_fly() {
    for (name, set) in [
        ("GROUND", OverloadIds::GROUND.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(!set.contains(&8), "id 8 не входит в {name}");
    }
    assert!(OverloadIds::SHOT.contains(&8), "id 8 входит в SHOT");

    let mut manager = EffectManager::new(1.0);
    let from = [0.0, 0.0, 1.0];
    let to = [80.0, 0.0, 1.0];
    let arrival = manager.play_shot(&table(), "trace_large_explosive", from, to, 2.0);
    assert!(
        (arrival - (2.0 + 80.0 / 80.0)).abs() < 1e-4,
        "now + dist/VelFactor: {arrival}"
    );
    manager.tick(2.0);
    manager.tick(2.5);
    let sprites = manager.sprites_by_material(2.5);
    assert!(
        sprites
            .iter()
            .any(|(material, group)| material == "tracer_explosive_spangle" && !group.is_empty()),
        "искры летят: {sprites:?}"
    );
    // После прилёта эффект снят слотом 4.
    manager.tick(3.5);
    assert!(manager.is_empty());
}

/// `LensFlareEffect` (id 17) — только выстрельный (SHOT), полёт `dist/VelFactor` из колонки 2 (за Size/Distance), блик рисуется материалом слоя.
#[test]
fn a_lens_flare_tracer_answers_its_flight_and_flares() {
    assert!(OverloadIds::SHOT.contains(&17), "id 17 входит в SHOT");
    for (name, set) in [
        ("GROUND", OverloadIds::GROUND.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(!set.contains(&17), "id 17 не входит в {name}");
    }

    let mut manager = EffectManager::new(1.0);
    let from = [0.0, 0.0, 1.0];
    let to = [60.0, 0.0, 1.0];
    let arrival = manager.play_shot(&table(), "trace_small_tail_gray2", from, to, 2.0);
    assert!(
        (arrival - (2.0 + 60.0 / 30.0)).abs() < 1e-4,
        "now + dist/VelFactor: {arrival}"
    );
    manager.tick(2.0);
    manager.tick(2.5);
    let sprites = manager.sprites_by_material(2.5);
    assert!(
        sprites
            .iter()
            .any(|(material, group)| material == "tracer_rocket_flare3" && !group.is_empty()),
        "блик летит: {sprites:?}"
    );
    manager.tick(5.0);
    assert!(manager.is_empty(), "прилёт -- эффект снят");
}

/// `TailCircleEffect` (id 28) — ЕДИНСТВЕННЫЙ класс всех четырёх наборов (SHOT+GROUND+TWO_POINT+DESTRUCT); полёт `dist/VelFactor` из колонки 2. Двухточечный маршрут оригинала (`sub_49BF30` case 0x1C) порождает ДВА метровых объекта туда-обратно — у порта вызова нет (набор TWO_POINT записан для полноты).
#[test]
fn a_tail_circle_tracer_answers_its_flight_on_every_route() {
    for (name, set) in [
        ("SHOT", OverloadIds::SHOT.as_slice()),
        ("GROUND", OverloadIds::GROUND.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(set.contains(&28), "id 28 входит в {name}");
    }

    let mut manager = EffectManager::new(1.0);
    let from = [0.0, 0.0, 1.0];
    let to = [40.0, 0.0, 1.0];
    let arrival = manager.play_shot(&table(), "flash_small_snow", from, to, 2.0);
    assert!(
        (arrival - (2.0 + 40.0 / 4.0)).abs() < 1e-4,
        "now + dist/VelFactor: {arrival}"
    );
    manager.tick(2.0);
    manager.tick(2.5);
    let sprites = manager.sprites_by_material(2.5);
    assert!(
        sprites
            .iter()
            .any(|(material, group)| material == "flash_circle" && !group.is_empty()),
        "диски летят: {sprites:?}"
    );
}

/// `TailParabolaEffect` (id 10) — выстрельный (SHOT), полёт `dist/VelFactor` из колонки 2; затяжки дымят по баллистической дуге.
#[test]
fn a_tail_parabola_tracer_answers_its_flight() {
    assert!(OverloadIds::SHOT.contains(&10), "id 10 входит в SHOT");
    for (name, set) in [
        ("GROUND", OverloadIds::GROUND.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(!set.contains(&10), "id 10 не входит в {name}");
    }

    let mut manager = EffectManager::new(1.0);
    let from = [0.0, 0.0, 1.0];
    let to = [20.0, 0.0, 1.0];
    let arrival = manager.play_shot(&table(), "trace_parabola_gray", from, to, 2.0);
    assert!(
        (arrival - (2.0 + 20.0 / 20.0)).abs() < 1e-4,
        "now + dist/VelFactor: {arrival}"
    );
    manager.tick(2.0);
    manager.tick(2.5);
    let sprites = manager.sprites_by_material(2.5);
    assert!(
        sprites
            .iter()
            .any(|(material, group)| material == "tracer_gray_rocket_smoke" && !group.is_empty()),
        "дым по дуге: {sprites:?}"
    );
}

/// Модельные трассеры (id 38/39) — выстрельные (SHOT), полёт `dist/VelFactor` из колонки 0 за парой skel/skin; меш — {ВЫВ} (не в спрайтовом проходе), полёт/конец наблюдаемы менеджером.
#[test]
fn a_model_tracer_answers_its_flight_and_finishes() {
    assert!(OverloadIds::SHOT.contains(&38) && OverloadIds::SHOT.contains(&39));
    for (name, set) in [
        ("GROUND", OverloadIds::GROUND.as_slice()),
        ("TWO_POINT", OverloadIds::TWO_POINT.as_slice()),
        ("LONG_LIVED", OverloadIds::LONG_LIVED.as_slice()),
        ("DESTRUCT", OverloadIds::DESTRUCT.as_slice()),
    ] {
        assert!(
            !set.contains(&38) && !set.contains(&39),
            "38/39 не входят в {name}"
        );
    }

    let mut manager = EffectManager::new(1.0);
    let from = [0.0, 0.0, 1.0];
    let to = [40.0, 0.0, 1.0];
    let arrival = manager.play_shot(&table(), "trace_large_tail_gray2", from, to, 2.0);
    assert!(
        (arrival - (2.0 + 40.0 / 20.0)).abs() < 1e-4,
        "now + dist/VelFactor: {arrival}"
    );
    assert_eq!(manager.live_systems(), vec!["trace_large_tail_gray2"]);
    manager.tick(2.0);
    manager.tick(2.5);
    assert!(
        manager.sprites_by_material(2.5).is_empty(),
        "меш не в спрайтах: модель уходит в проход скинов"
    );
    // Слот 2 `sub_4DEE10` сабмитит модель КАЖДЫЙ кадр полёта: голова `from + d·VelFactor·t`.
    let draws = manager.model_tracer_draws(2.5);
    assert_eq!(draws.len(), 1, "одна летящая модель: {draws:?}");
    assert_eq!(draws[0].skin, "what_is.skin");
    let head = glam::Mat4::from_cols_array(&draws[0].matrix).transform_point3(glam::Vec3::ZERO);
    assert!(
        (head - glam::Vec3::new(10.0, 0.0, 1.0)).length() < 1e-4,
        "голова через 0.5 с при VelFactor 20: {head:?}"
    );
    manager.tick(4.5);
    assert!(manager.is_empty(), "прилёт -- эффект снят слотом 4");
    assert!(
        manager.model_tracer_draws(4.5).is_empty(),
        "после прилёта модели нет"
    );
    assert!(
        !table().particle_materials().contains(&"item.skel"),
        "скелет модели — не материал шейдера эффектов"
    );
}

/// `LineBallEffect` (id 27) — выстрельный слой «шаров электрической линии»: прилёт `now + dist/VelFactor` из колонки 3 (за Length/Width/PartLifeTime), шары рефорнятся в сегменте за головой и снимаются прилётом.
#[test]
fn a_line_ball_tracer_answers_its_flight_and_arrives() {
    assert!(OverloadIds::SHOT.contains(&27), "id 27 входит в SHOT");
    let mut manager = EffectManager::new(1.0);
    let from = [0.0, 0.0, 1.0];
    let to = [40.0, 0.0, 1.0];
    let arrival = manager.play_shot(&table(), "trace_electric_ball2", from, to, 2.0);
    assert!(
        (arrival - (2.0 + 40.0 / 40.0)).abs() < 1e-4,
        "now + dist/VelFactor: {arrival}"
    );
    manager.tick(2.0);
    manager.tick(2.5);
    let sprites = manager.sprites_by_material(2.5);
    assert!(
        sprites
            .iter()
            .any(|(material, group)| material == "tracer_electric_line_ball" && !group.is_empty()),
        "шары летят: {sprites:?}"
    );
    manager.tick(3.0);
    assert!(manager.is_empty(), "прилёт -- эффект снят");
}

/// Контракт §6.1: переменная ответа ПЕРЕЗАПИСЫВАЕТСЯ при проходе слоёв — последний полётный слой выигрывает, это НЕ максимум; id 36/37 перезаписывают нулём; нет системы — ноль.
#[test]
fn play_shot_overwrites_the_answer_per_layer_and_answers_zero_without_a_system() {
    let mut manager = EffectManager::new(1.0);
    let from = [1.0, 1.0, 1.0];
    let to = [11.0, 1.0, 1.0]; // 10 юнитов, у Line VelFactor=50 → полёт 0.2 c
                               // Молния ПОСЛЕДНЯЯ: её ноль перезаписывает полёт линии — никакого «максимума».
    assert_eq!(
        manager.play_shot(
            &EffectTable::parse(P7_ORDER_TABLE),
            "trace_line_then_lightning",
            from,
            to,
            7.0
        ),
        0.0
    );
    // Линия ПОСЛЕДНЯЯ: её абсолютное время побеждает ноль молнии.
    let arrival = manager.play_shot(
        &EffectTable::parse(P7_ORDER_TABLE),
        "trace_lightning_then_line",
        from,
        to,
        7.0,
    );
    assert!((arrival - (7.0 + 0.2)).abs() < 1e-4, "получили {arrival}");
    // Голая молния (`trace_lightning` шипнутых данных) — ноль; нет системы — ноль; прочерк — ноль.
    let table = EffectTable::parse(P7_ORDER_TABLE);
    assert_eq!(
        manager.play_shot(&table, "trace_lightning", from, to, 7.0),
        0.0
    );
    assert_eq!(
        manager.play_shot(&table, "no_such_system", from, to, 7.0),
        0.0
    );
    assert_eq!(manager.play_shot(&table, "-", from, to, 7.0), 0.0);
}

/// Пресеты — НЕ имена классов: у 13 из 44 одноимённого класса нет, неизвестное имя даёт `0`. Три опорные точки таблицы `sub_4CA8F0` плюс граница.
#[test]
fn preset_names_map_to_the_originals_own_numbering() {
    assert_eq!(preset_id("LineEffect"), 1);
    assert_eq!(preset_id("FireEffect"), 14);
    assert_eq!(preset_id("MarkEffect"), 31);
    assert_eq!(
        preset_id("MeatEffect"),
        43,
        "sub_49E780 проверяет именно 43"
    );
    assert_eq!(preset_id("FlyCylinderEffect"), 44);
    assert_eq!(
        preset_id("BombSparkles"),
        3,
        "пресет без одноимённого класса"
    );
    assert_eq!(preset_id("no such preset"), 0);
    assert_eq!(preset_id(""), 0);
}

/// `sub_5BA3B0`: пустое имя и ПРОЧЕРК одинаково значат «не играть»; прочерк — штатное значение колонок эффектов, без проверки он стал бы искомым ключом.
#[test]
fn a_dash_is_as_silent_as_an_empty_column() {
    assert!(!playable(""));
    assert!(!playable("-"));
    assert!(playable("hit_small_sparks"));
}

/// Ненайденный ключ — тихий выход, как `spc_camera` в шипнутых данных.
#[test]
fn an_unknown_system_plays_nothing_and_says_nothing() {
    let mut manager = EffectManager::new(1.0);
    assert!(manager
        .play(&table(), "spc_camera", [0.0; 3], [1.0; 3], 0.0)
        .is_none());
    assert!(manager.is_empty());
    // ...то же для прочерка и пустого имени.
    assert!(manager
        .play(&table(), "-", [0.0; 3], [1.0; 3], 0.0)
        .is_none());
    assert!(manager
        .play(&table(), "", [0.0; 3], [1.0; 3], 0.0)
        .is_none());
}

/// §1: система, чьи id не входят в набор вызванной перегрузки, молчит. Ровно `hit_small_sparks` из пути ПОПАДАНИЯ ([`PlayRoute::Shot`]): `DirectSparkles` (20) и `MarkEffect` (31) в наборе `sub_49F010` отсутствуют, хотя оба класса реализованы.
#[test]
fn a_system_whose_ids_are_outside_the_shot_overload_spawns_nothing() {
    let mut manager = EffectManager::new(1.0);
    // Путь попадания: искры и след НЕ порождаются, хотя классы живы.
    assert!(manager
        .play(&table(), "hit_small_sparks", [0.0; 3], [1.0; 3], 0.0)
        .is_none());
    assert!(manager.is_empty());
    // ...а через TwoPoint (`sub_49BF30`, набор содержит 20 и 31) порождаются.
    let key = EffectHandle(manager.next_key);
    assert!(manager.spawn_with_key(
        PlayRoute::TwoPoint,
        &table(),
        "hit_small_sparks",
        [0.0; 3],
        [1.0; 3],
        0.0,
        key,
    ));
    assert_eq!(manager.len(), 2, "DirectSparkles + MarkEffect");
}

/// §1, второе правило: `FlashEffect` (29) НЕ порождается из выстрельного пути (`sub_49F010`), но порождается из «посадки на землю» (`sub_49CE60`): взрыв виден, попадание вспышки не даёт.
#[test]
fn a_flash_effect_is_silent_from_the_shot_route_and_alive_from_the_ground_route() {
    let flash = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
flash_system\tdesc\t1\n\
\t\t\tFlashEffect\thit_flash_yellow\t\t\tSizeBegin=2.0\tSizeEnd=0.1\tSwitchTime=0.1\tLifeTime=0.7\n";
    let table = EffectTable::parse(flash);
    let mut shot = EffectManager::new(1.0);
    assert!(
        shot.play(&table, "flash_system", [0.0; 3], [1.0; 3], 0.0)
            .is_none(),
        "выстрел не играет вспышку: 29 ∉ SHOT"
    );
    assert!(shot.is_empty());
    let mut ground = EffectManager::new(1.0);
    assert!(
        ground
            .play_ground(
                &table,
                "flash_system",
                [1.0, 2.0, 3.0],
                [1.0, 2.0, 3.0],
                0.5,
                0.0
            )
            .is_some(),
        "взрыв играет вспышку: 29 ∈ GROUND"
    );
    assert_eq!(ground.len(), 1);
}

/// `sub_49E780` — свежее мясо: без набора id, но первый слой обязан быть id 43. Класс `MeatEffect` реализован, кровь РИСУЕТСЯ.
#[test]
fn fresh_meat_plays_through_its_own_route_and_draws_meat_drops() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    // Через LongLived-перегрузку (`play_at`): 43 не в наборе `sub_49EA10` — молчит.
    manager.play_at(&table, FRESH_MEAT, [0.0; 3], 0.0);
    assert!(manager.is_empty());
    // Свой маршрут `sub_49E780` порождает, капли с гравитацией уходят вниз. Вызов двухточечный: from = точка попадания, to = позиция жертвы (z = земля + 1.0, строят вызывающие `sub_584C60`/`sub_547130`).
    // Пути кусков приходят из сцены; здесь два прямых отрезка по секунде.
    let tracks = (0..2)
        .map(|k| MeatTrack {
            nodes: vec![(0.0, [2.0, 2.5, 4.0]), (1.0, [2.0 + k as f32, 2.5, 3.0])],
        })
        .collect();
    assert!(manager
        .play_fresh_meat(&table, [1.0, 2.0, 3.0], [2.0, 2.5, 4.0], tracks, 0.0)
        .is_some());
    assert_eq!(manager.live_systems(), vec![FRESH_MEAT]);
    // Капли рождаются в тике (слот 1, «одноразовый start» §5 п.1): первый тик фиксирует старт, дальше частота 5/с даёт капли.
    manager.tick(0.0);
    manager.tick(0.3);
    let sprites = manager.sprites_by_material(0.3);
    let total: usize = sprites.iter().map(|(_, group)| group.len()).sum();
    assert!(total > 0, "кровь рисуется: {sprites:?}");
    // 15 путей по `meat_aims`, на путь по `floor(dt * 5)` капель за тик.
    assert_eq!(manager.meat_aims([0.0; 3], [1.0, 0.0, 0.0]).len(), 15);
    // Эффект кончается, когда время вышло и капли иссякли (`this+184`).
    for step in 1..60 {
        manager.tick(step as f32 * 0.1);
    }
    assert!(manager.is_empty(), "MeatEffect заканчивается сам");
}

/// «Фонтанов крови нет вовсе»: эффект патрона при попадании в ЖИВОЕ тело идёт ДВУХТОЧЕЧНЫМ маршрутом `sub_49BF30` ([`PlayRoute::TwoPoint`]), набор которого — единственный с фонтанами крови (26). Прежний вызов через [`PlayRoute::Shot`] (`sub_49F010`) 26 не содержит — `hit_small_blood` молчала целиком. Через «посадку на землю» ([`PlayRoute::Ground`], набор `sub_49CE60`) фонтан `hit_large_blood` тоже порождается — хвост `sub_49E780`.
#[test]
fn a_blood_fountain_spawns_through_the_two_point_route() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    // `hit_small_blood` — колонка `hit_effect` кровавого патрона: слой ShootSmokeEffect (26) в наборе `sub_49BF30` есть, фонтан порождается.
    assert!(manager
        .play_two_point(
            &table,
            "hit_small_blood",
            [1.0, 1.0, 1.8],
            [2.0, 1.0, 0.0],
            0.0
        )
        .is_some());
    assert_eq!(manager.live_systems(), vec!["hit_small_blood"]);
    let sprites = manager.sprites_by_material(0.0);
    assert!(
        sprites
            .iter()
            .any(|(material, group)| material == "hit_blood2" && !group.is_empty()),
        "фонтан крови рисуется: {sprites:?}"
    );
    // Хвост `sub_49E780`: `hit_large_blood` через «посадку на землю» тоже жив.
    let mut tail = EffectManager::new(1.0);
    assert!(tail
        .play_ground(
            &table,
            HIT_LARGE_BLOOD,
            [1.0, 1.0, 1.8],
            [2.0, 1.0, 0.0],
            0.0,
            0.0
        )
        .is_some());
    assert_eq!(tail.live_systems(), vec![HIT_LARGE_BLOOD]);
}

/// «Красные пятна каждый раз ОДИНАКОВЫЕ»: каждый спавн много-кадровой декали берёт СВОЙ кадр списка (`sub_546CC0`), а не всегда первый.
#[test]
fn multi_frame_decals_roll_their_frame_per_spawn() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    let mut materials = std::collections::BTreeSet::new();
    // 30 спавнов (а не 12): бросок случайный, хвост «значение так и не выпало» пренебрежимо редок — 3*(2/3)^30 ~ 7e-6.
    for _ in 0..30 {
        let handle = manager
            .play_ground(
                &table,
                HIT_BLOOD_SPOT,
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                0.0,
                0.0,
            )
            .expect("hit_blood_spot порождается из наземного набора");
        let mut groups = manager.sprites_by_material(0.0);
        assert_eq!(groups.len(), 1, "жива ровно эта декаль");
        materials.insert(groups.remove(0).0);
        manager.stop(handle);
    }
    assert_eq!(
        materials,
        std::collections::BTreeSet::from([
            "blood_spot".to_owned(),
            "blood_spot2".to_owned(),
            "blood_spot3".to_owned(),
        ]),
        "за 30 спавнов все три кадра списка выпадают"
    );
}

/// Многослойная система порождает СВОИ реализованные слои и пропускает остальные: `hit_huge_g_explosion_fire` даёт дым, искры, след и огонь (все четыре боевых класса реализованы и входят в Ground-набор).
#[test]
fn a_multi_layer_system_spawns_exactly_the_layers_the_port_draws() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    let handle = manager
        .play_ground(
            &table,
            "hit_huge_g_explosion_fire",
            [10.0, 20.0, 9.0],
            [10.0, 20.0, 9.0],
            3.0,
            0.0,
        )
        .expect("система есть в таблице и четыре её слоя реализованы");
    assert_eq!(
        manager.len(),
        4,
        "SmokeEffect + SparkleEffect + MarkEffect + FireEffect"
    );
    let materials: Vec<String> = manager
        .sprites_by_material(0.0)
        .into_iter()
        .map(|(material, _)| material)
        .collect();
    assert_eq!(
        materials,
        vec![
            "smoke".to_owned(),
            "hit_grenade_grit".to_owned(),
            // Много-кадровый материал декали: рендеру достаётся ПЕРВЫЙ кадр.
            "blackmark".to_owned(),
            "fire".to_owned(),
        ]
    );
    // Один ключ на всю систему: stop снимает её целиком.
    manager.stop(handle);
    assert!(manager.is_empty());
}

/// Взрыв садится на землю: класть его в исходную точку удара — расхождение с оригиналом (`sub_546EA0`: высота земли ЗАМЕЩАЕТ z).
#[test]
fn a_ground_played_effect_sits_on_the_ground_not_at_the_impact_point() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    manager.play_ground(
        &table,
        "hit_huge_g_explosion_fire",
        [10.0, 20.0, 30.0],
        [10.0, 20.0, 30.0],
        4.0,
        0.0,
    );
    let sprites = manager.sprites_by_material(0.0);
    assert!(!sprites.is_empty());
    for (material, group) in &sprites {
        for sprite in group {
            assert!((sprite.position[0] - 10.0).abs() < 1e-3);
            // Декаль кейса 31 живёт на посадочной z + 0.1 ({ДИЗ} `0x49DC63` + `0x682D40`), остальные кейсы — на посадочной z.
            let expected_z = if material == "blackmark" { 4.1 } else { 4.0 };
            assert!(
                (sprite.position[2] - expected_z).abs() < 1e-3,
                "z взят с земли ({expected_z}), а не из точки удара: {:?}",
                sprite.position
            );
        }
    }
}

/// Полный аргумент `to` наземной перегрузки — направление для кейса 20 ({ДИЗ} `0x49D533`: `normalize(to − from)`); шов `play_ground(to)` его принимает, кейс 31 получает свой +0.1 над посадочной z, кейс 20 — посадочную z.
#[test]
fn ground_route_takes_a_direction_and_applies_the_mark_lift() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    manager.play_ground(
        &table,
        "hit_small_sparks",
        [10.0, 10.0, 30.0],
        [13.0, 10.0, 30.0],
        2.0,
        0.0,
    );
    assert_eq!(
        manager.len(),
        2,
        "DirectSparkles (20) + MarkEffect (31) — оба в GROUND-наборе"
    );
    let sprites = manager.sprites_by_material(0.0);
    assert_eq!(sprites.len(), 2, "искры и декаль — разные материалы");
    // Кейс 20: спавн в посадочной точке БЕЗ сдвига (сдвиги кейсов 2/12/11/27/33/31 его не касаются).
    let spark_z = sprites[0]
        .1
        .iter()
        .map(|sprite| sprite.position[2])
        .fold(f32::MAX, f32::min);
    assert!(
        (spark_z - 2.0).abs() < 1e-3,
        "кейс 20 сидит на посадочной z: {spark_z}"
    );
    // Кейс 31: декаль поднята на 0.1 над землёй.
    let mark_z = sprites
        .iter()
        .flat_map(|(_, group)| group)
        .map(|sprite| sprite.position[2])
        .fold(f32::MIN, f32::max);
    assert!(
        (mark_z - 2.1).abs() < 1e-3,
        "кейс 31 (декаль) поднят на 0.1 над землёй: {mark_z}"
    );
}

/// Маршрут разрушения — набор `sub_4A0790` (`+30`/`+41`), точка — центр AABB БЕЗ приземления и БЕЗ z-сдвигов кейсов 2/12. `ModelDestructEffect` (41) в наборе есть, но класс не рисуется — слой молча не порождается.
#[test]
fn a_destruct_play_sits_at_the_given_point_and_spawns_the_implemented_layers() {
    // Строки model_destruct — ДОСЛОВНО из шипнутого `3DEffects.txt` (включая `Accel=--0.1`): параметры позиционные, усечённый ряд систему не соберёт.
    let destruct = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
model_destruct\tразрушение объектов через модели\t9\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\n\
\t\t\tModelDestructEffect\t\t\t\tMinVelFactor=0.5\tMaxVelFactor=1\tExplVelFactor=1.0\tAccel=0, 0, -3\tMaxAngleVel=1.0\tDensity=50.0\tScaleFactor=6\tLifeTime=10\t\t\t\n\
\t\t\tSparkleEffect\thit_smoke_sparks\t\t\tVel=1.5, 1.5, 1.5\tAccel=-0.2, -0.2, -3.0\tSizeBegin=0.005\tSizeRnd=0.0\tSizeRange=0.0\tLifeTime=1.4\tPartNum=128\tbFull=0\t\t\t\n\
\t\t\tExplosionSmokeEffect\tsmoke\t\t\tVel=0.2, 0.2, 1.0\tAccel=-0.1, -0.1, -0.3\tSizeBegin=0.0\tSizeRnd=0.01\tSizeRange=0.2\tLifeTime=3.5\t\t\t\t\t\n\
\t\t\tDirectSparkles\thit_smoke_sparks\t\t\tSeqNum=8\tPartNum=2\tVelDisp=0.1, 0.1, 0.2\tVelFactor=-0.1\tAccel=--0.1, -0.1, 0.5\tSizeBegin=0.01\tSizeRnd=0\tLifeTime=1.3\t\t\t\n\
\t\t\tGrenadeEffect\tsmoke\tcrush/wood_crash_01\t0\tVel=0.1, 0.1, 0.6\tAccel=-0.2, -0.2, -0.2\tSizeBegin=0.2\tSizeRnd=0.1\tSizeRange=0.5\tLifeTime=0.9\t\t\t\t\t\n";
    let table = EffectTable::parse(destruct);
    let mut manager = EffectManager::new(1.0);
    // Центр AABB: z = 7 — никакой посадки на землю и никаких +0.2/+0.8.
    assert!(manager
        .play_destruct(&table, "model_destruct", [3.0, 4.0, 7.0], 0.0)
        .is_some());
    assert_eq!(
        manager.len(),
        4,
        "SparkleEffect + ExplosionSmokeEffect + DirectSparkles + GrenadeEffect; \
             ModelDestructEffect (41) не рисуется -- «нет класса, нет слоя»"
    );
    // До первого тика все спрайты сидят в точке вызова: z = 7 — ни приземления, ни сдвигов кейсов 2/12.
    for (_, group) in manager.sprites_by_material(0.0) {
        for sprite in group {
            assert!(
                (sprite.position[2] - 7.0).abs() < 1e-3,
                "z остался центром AABB, без приземления и сдвигов: {:?}",
                sprite.position
            );
        }
    }
    // GlassDestruct (30) в наборе есть, но класс не рисуется: единственный слой wood_destruct молча не порождается — стекло немо и видно только исчезновением меша и звуком (GameScene::destroy_object).
    let glass = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
wood_destruct\tdesc\t1\n\
\t\t\tGlassDestruct\t\tcrush/glass_crash_04\t0\tMinVelFactor=0.1\tMaxVelFactor=2\n";
    let mut manager = EffectManager::new(1.0);
    assert!(manager
        .play_destruct(&EffectTable::parse(glass), "wood_destruct", [0.0; 3], 0.0)
        .is_none());
    assert!(manager.is_empty());
}

/// `TurnsNum=0` + `ReduceTime`: эффект гаснет за `ReduceTime` секунд и только ТОГДА объявляет себя законченным (слот 4), а тик (слот 1) всё это время работает. Разовые боевые классы живут по СВОЕЙ `LifeTime`: искры (`LifeTime=0.2`) умирают первыми, декаль (`LifeTime=200`) переживает всех.
#[test]
fn an_event_effect_fades_over_reduce_time_and_then_reports_finished() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    manager.play_ground(
        &table,
        "hit_huge_g_explosion_fire",
        [0.0; 3],
        [0.0; 3],
        0.0,
        0.0,
    );
    assert_eq!(manager.len(), 4);
    // Искры: LifeTime=0.2 — мертвы к 0.3; дым: ReduceTime=2.0; огонь: 3.0; след: 200.
    manager.tick(0.0);
    assert_eq!(manager.len(), 4, "гашение взводится, но не убивает сразу");
    manager.tick(0.3);
    assert_eq!(manager.len(), 3, "разовые искры (LifeTime=0.2) сняты");
    let bright = total_alpha(&manager, 0.3);
    manager.tick(1.0);
    let dimmed = total_alpha(&manager, 1.0);
    assert!(dimmed < bright, "{dimmed} должно быть меньше {bright}");
    manager.tick(2.5);
    assert_eq!(
        manager.len(),
        2,
        "дым (ReduceTime=2.0) снят, огонь и след живы"
    );
    manager.tick(3.5);
    assert_eq!(manager.len(), 1, "осталась вечная декаль (LifeTime=200)");
}

fn total_alpha(manager: &EffectManager, now: f32) -> f32 {
    manager
        .sprites_by_material(now)
        .iter()
        .flat_map(|(_, sprites)| sprites.iter())
        .map(|sprite| sprite.color[3])
        .sum()
}

/// `TurnsNum=-1` не гаснет НИКОГДА сам: кадровый тик не убивает, походовый счётчик до нуля не доходит. Гасит только `stop` — единственный способ.
#[test]
fn a_turns_minus_one_effect_outlives_every_frame_and_every_turn() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    let handle = manager.play_at(&table, GROUND_FLAME, [0.0; 3], 0.0);
    for step in 0..200 {
        manager.tick(step as f32 * 0.5);
        manager.turn_tick();
    }
    assert_eq!(manager.len(), 1, "TurnsNum=-1 не доходит до нуля");
    manager.stop(handle);
    assert!(manager.is_empty());
}

/// Горящая земля переживает ровно [`GROUND_FLAME_TURNS`] тиков хода игрока и гаснет на следующем: счётчик `3` из `sub_52E7A0`, слот 4 `sub_529760` = `--count < 0` (3 -> 2 -> 1 -> 0 живы, -1 умирает). {ДИЗ 0x529760}
#[test]
fn ground_fire_burns_for_exactly_three_turns() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    let mut rng = Lehmer::new(7);
    let lit = manager.ignite_ground(
        &table,
        &flat_grid(16, 16),
        hex::hex_to_world(8, 8, 0.0),
        0.0,
        0.0,
        2.0,
        10.0,
        &mut rng,
    );
    assert!(lit > 0, "плоская сетка радиуса 2 обязана дать клинья");
    assert_eq!(manager.ground_fire_count(), lit);
    assert_eq!(manager.len(), lit, "по одному эффекту ground_flame на клин");
    // Кадровые тики не трогают: жизнь считается в ХОДАХ.
    for step in 0..100 {
        manager.tick(step as f32 * 0.1);
    }
    assert_eq!(manager.len(), lit, "кадровый тик не гасит походовый эффект");
    for _ in 0..GROUND_FLAME_TURNS {
        manager.risk_site_tick();
        assert_eq!(
            manager.len(),
            lit,
            "счётчик дошёл до нуля, но не ниже: горит"
        );
    }
    manager.risk_site_tick();
    assert!(manager.is_empty(), "четвёртый тик (-1 < 0) гасит");
    assert_eq!(manager.ground_fire_count(), 0);
    assert!(
        manager.burning_cells().is_empty(),
        "погасший огонь не оставляет горящих клеток"
    );
}

/// Конец хода любой стороны ([`EffectManager::turn_tick`], слот 6 живых эффектов) горящую землю НЕ сжигает: счётчик клина снимает только событие `{4, 0}` (начало хода игрока, `sub_5302E0` -> слот 4). {ДИЗ 0x5302E0: cmp [a4],4 / a4[1]==0}
#[test]
fn a_side_turn_end_does_not_burn_the_ground_fire_down() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    let lit = manager.ignite_ground(
        &table,
        &flat_grid(16, 16),
        hex::hex_to_world(8, 8, 0.0),
        0.0,
        0.0,
        2.0,
        10.0,
        &mut Lehmer::new(7),
    );
    assert!(lit > 0);
    for _ in 0..30 {
        manager.turn_tick();
    }
    assert_eq!(manager.ground_fire_count(), lit);
    assert!(manager
        .saved_ground_fires()
        .iter()
        .all(|fire| fire.turns == GROUND_FLAME_TURNS));
}

/// Огонь — ДИСК клиньев, а не один очаг: радиус 3 плоской сетки даёт `budget = (int)(3·0.8 + 1) = 3` клиньев, у каждого три клетки, и все выбранные клетки внутри радиуса от семени (евклидов предикат `sub_55AB90`).
#[test]
fn a_fiery_blast_lights_a_disc_of_wedges_not_one_hearth() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    let mut rng = Lehmer::new(11);
    let seed = hex::hex_to_world(8, 8, 0.0);
    let lit = manager.ignite_ground(
        &table,
        &flat_grid(24, 24),
        seed,
        0.0,
        0.0,
        3.0,
        10.0,
        &mut rng,
    );
    assert_eq!(
        lit, 3,
        "budget = (int)(radius*0.8+1.0) = (int)3.4 == 3 клина"
    );
    let cells = manager.burning_cells();
    assert!(
        cells.len() <= 3 * 3,
        "клетки выбираются из троек клиньев: {cells:?}"
    );
    for &cell in &cells {
        let (x, y) = flat_grid(24, 24).coords(cell).expect("клетка сетки");
        let [cx, cy, _] = hex::hex_to_world(x, y, 0.0);
        let (dx, dy) = (cx - seed[0], cy - seed[1]);
        assert!(
            dx * dx + dy * dy < 3.0 * 3.0,
            "клетка ({x},{y}) вне радиуса диска: {dx},{dy}"
        );
        assert_eq!(
            manager.fire_amount_at(cell),
            Some(10.0),
            "amount читается с любой горящей клетки"
        );
    }
    assert_eq!(
        manager.fire_amount_at(0),
        None,
        "холодная клетка не отвечает"
    );
}

/// Смерть сайта чистит пер-клеточное поле ВСЕХ ТРЁХ клеток (`sub_526480` обнуляет `cell+0x2C` по RiskSiteImp+0x10/0x14/0x18), эффект снимается мгновенно.
#[test]
fn a_dead_site_clears_the_fire_field_of_all_its_three_cells() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    let mut rng = Lehmer::new(3);
    manager.ignite_ground(
        &table,
        &flat_grid(16, 16),
        hex::hex_to_world(8, 8, 0.0),
        0.0,
        0.0,
        2.0,
        10.0,
        &mut rng,
    );
    let burning = manager.burning_cells();
    assert!(!burning.is_empty());
    assert!(burning
        .iter()
        .all(|&cell| manager.fire_amount_at(cell).is_some()));
    for _ in 0..GROUND_FLAME_TURNS {
        manager.risk_site_tick();
        assert!(burning
            .iter()
            .all(|&cell| manager.fire_amount_at(cell).is_some()));
    }
    manager.risk_site_tick();
    assert!(
        manager
            .burning_cells()
            .iter()
            .all(|cell| !burning.contains(cell)),
        "четвёртый тик чистит поле: {burning:?}"
    );
}

/// Высотные гейты предиката диска — {ДИЗ} `0x55C08B`: клетка выше семени на 3.0 и больше не принимается, подъём за один шаг от 1.5 не принимается; вниз огонь стелется без ограничения. (Гейт ребра < 80 — [`hex::edge_passable`], свой тест в `logic_hex.rs`.)
#[test]
fn the_disc_predicate_carries_both_height_gates() {
    // Гейт «подъём за шаг» в изоляции: единственная неровность — (5,4) в 1.6 над всеми соседями; любой подход даёт шаг 1.6 >= 1.5, «лесенки» ступенями по < 1.5 нет.
    let mut grid = flat_grid(12, 12);
    let step_rise = grid.index(5, 4).expect("клетка");
    let seed = grid.index(4, 4).expect("клетка");
    grid.hexes[step_rise].center[2] = 1.6;
    let disc = fire_disc(&grid, seed, 8.0);
    assert!(
        !disc.contains_key(&step_rise),
        "1.6 >= 1.5 — шаг не принят ни с какого подхода"
    );
    // Остальные гейты: плато 1.4 рядом с семенем.
    let mut grid = flat_grid(12, 12);
    let step_ok = grid.index(4, 5).expect("клетка");
    let over_seed = grid.index(6, 4).expect("клетка");
    let below_seed = grid.index(5, 6).expect("клетка");
    let step_rise = grid.index(5, 4).expect("клетка");
    let seed = grid.index(4, 4).expect("клетка");
    // (4,5): подъём за шаг 1.4 — проходит.
    grid.hexes[step_ok].center[2] = 1.4;
    // (5,4): подъём за шаг 1.6 напрямую, но с плато (4,5) это 0.2 — «лесенка» проходит.
    grid.hexes[step_rise].center[2] = 1.6;
    // (6,4): ровно порог над семенем (3.0 — не < 3.0) — отброшен.
    grid.hexes[over_seed].center[2] = 3.0;
    // (5,6): ниже семени на 5 — вниз стелется свободно, принимается.
    grid.hexes[below_seed].center[2] = -5.0;
    let disc = fire_disc(&grid, seed, 8.0);
    assert!(
        disc.contains_key(&step_ok),
        "1.4 < 1.5 — подъём за шаг проходит"
    );
    assert!(
        disc.contains_key(&step_rise),
        "1.6 добирается лесенкой через 1.4 — гейт именно ЗА ШАГ"
    );
    assert!(
        !disc.contains_key(&over_seed),
        "3.0 не < 3.0 — над семенем не подняться"
    );
    assert!(
        disc.contains_key(&below_seed),
        "вниз огонь стелется без ограничения"
    );
    // Евклидов гейт: плоская сетка, радиус 2.0 — клетка ровно НА радиусе (dx = 2.0, dx² = 4.0 не < 4.0) отброшена.
    let grid = flat_grid(12, 12);
    let seed = grid.index(4, 4).expect("клетка");
    let on_radius = grid.index(6, 4).expect("клетка");
    let inside = grid.index(5, 4).expect("клетка");
    let disc = fire_disc(&grid, seed, 2.0);
    assert!(
        !disc.contains_key(&on_radius),
        "клетка на радиусе не < radius² — не в диске"
    );
    assert!(disc.contains_key(&inside));
}

/// Бюджет выборки — {ДИЗ} `sub_529180`: `(int)(radius*0.8 + 1.0)` клиньев, попыток `(int)(1.5 × число клиньев)`, повторов в выдаче нет.
#[test]
fn the_sample_budget_is_int_of_radius_times_point_eight_plus_one() {
    let mut rng = Lehmer::new(5);
    let pool: Vec<[usize; 3]> = (0..64).map(|i| [i, i + 1, i + 2]).collect();
    for (radius, expected) in [(0.0f32, 1), (1.25, 2), (3.0, 3), (4.0, 4), (10.0, 9)] {
        let chosen = sample_wedges(&pool, radius, &mut rng);
        assert_eq!(
            chosen.len(),
            expected as usize,
            "radius {radius}: (int)({radius}*0.8+1) == {expected}"
        );
        let unique: std::collections::BTreeSet<_> = chosen.iter().collect();
        assert_eq!(unique.len(), chosen.len(), "дедуп 12 байт sub_52A8B0");
    }
    // Попыток меньше, чем нужно для бюджета, — выборка честно короче.
    let small: Vec<[usize; 3]> = vec![[0, 1, 2], [3, 4, 5]];
    let chosen = sample_wedges(&small, 100.0, &mut rng);
    assert_eq!(chosen.len(), 2, "два клина в пуле — больше двух не выбрать");
}

/// Точка эффекта клина — центроид тройки с множителем 0.33333334 (`sub_52D1A0`), z — высота земли под центроидом.
#[test]
fn the_wedge_effect_sits_at_the_triplet_centroid() {
    let grid = flat_grid(16, 16);
    let cell = |x: usize, y: usize| grid.index(x, y).expect("клетка");
    let wedge = [cell(8, 8), cell(9, 8), cell(8, 9)];
    let [x, y, z] = wedge_centroid(&grid, wedge, 99.0);
    let a = grid.hexes[wedge[0]].center;
    let b = grid.hexes[wedge[1]].center;
    let c = grid.hexes[wedge[2]].center;
    let expected_x = (a[0] + b[0] + c[0]) * CENTROID_THIRD;
    let expected_y = (a[1] + b[1] + c[1]) * CENTROID_THIRD;
    assert_eq!(x, expected_x);
    assert_eq!(y, expected_y);
    assert_eq!(z, 0.0, "плоская сетка: высота земли под центроидом");
    // Центроид вне сетки — запасной z (высота земли под взрывом).
    let edge = [cell(0, 0), cell(1, 0), cell(0, 1)];
    let [_, _, z] = wedge_centroid(&grid, edge, 99.0);
    assert_eq!(z, 0.0);
}

/// Живой список НЕ вытесняет: 60 эффектов (> прежнего порт-лимита 48) живут одновременно и соседствуют с горящей землёй; походовый тик гасит клинья по СВОИМ ходам, а не по переполнению пула.
#[test]
fn the_live_list_grows_without_bound_rather_than_evicting_the_oldest() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    // 60 вечных `ground_flame` (TurnsNum=-1): прежнего лимита 48 хватило бы на вытеснение 12.
    for index in 0..60 {
        manager.play_at(&table, GROUND_FLAME, [index as f32; 3], 0.0);
    }
    assert_eq!(manager.len(), 60, "ничего не вытеснено за границей 48");
    // Горящая земля и очередь сосуществуют в одном списке.
    let lit = manager.ignite_ground(
        &table,
        &flat_grid(12, 12),
        hex::hex_to_world(6, 6, 0.0),
        0.0,
        0.0,
        2.0,
        10.0,
        &mut Lehmer::new(5),
    );
    assert!(lit > 0, "клинья зажглись");
    assert!(manager.len() > 60, "клинья добавились к 60 живым эффектам");
    // Походовый тик: клинья гаснут по своим трём ходам, остальные живы.
    for _ in 0..=GROUND_FLAME_TURNS {
        manager.risk_site_tick();
    }
    assert_eq!(manager.ground_fire_count(), 0, "клинья потухли по ходам");
    assert_eq!(manager.len(), 60, "разовые эффекты всё ещё живы");
}

/// Порядок тика = порядок порождения (ключ дерева — монотонный счётчик), ключи растут.
#[test]
fn handles_are_monotonic_and_one_per_play_call() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    let first = manager.play_at(&table, GROUND_FLAME, [0.0; 3], 0.0);
    let second = manager.play_at(&table, GROUND_FLAME, [0.0; 3], 0.0);
    assert!(second > first);
    assert_eq!(manager.len(), 2);
    manager.stop(first);
    assert_eq!(manager.len(), 1, "stop снимает ровно свой ключ");
}

/// Дочитанное тело рендера: `to` работает. Трассер (`LineEffect`, id 1 ∈ SHOT), сыгранный `play(from, to)` — ОДИН летящий штрих: стартует от дульного среза, голова доезжает до цели, после жизни `(dist + Length)/VelFactor` спрайтов нет.
#[test]
fn a_tracer_played_between_two_points_spans_them() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    let from = [10.0, 10.0, 3.0];
    let to = [13.0, 10.0, 3.0];
    assert!(
        manager
            .play(&table, "trace_small_line_orange", from, to, 0.0)
            .is_some(),
        "LineEffect (id 1) входит в SHOT-набор"
    );
    let all_sprites = |now: f32| -> Vec<ParticleSprite> {
        manager
            .sprites_by_material(now)
            .into_iter()
            .flat_map(|(_, group)| group)
            .collect()
    };
    // РОВНО один квад на выстрел (ctor: 4 вершины), не цепочка сегментов.
    let first = all_sprites(0.0);
    assert_eq!(first.len(), 1, "один квад на выстрел");
    assert!(
        (first[0].position[0] - 10.0).abs() < 1e-4,
        "штрих стартует от дула: {:?}",
        first[0].position
    );
    // Середина разгона (t=0.03: голова на min(50*0.03, 3) = 1.5, хвост на 0.5): центр между дулом и целью.
    let mid = all_sprites(0.03);
    assert_eq!(mid.len(), 1);
    assert!(
        (10.0..=13.0).contains(&mid[0].position[0]),
        "штрих между дулом и целью: {:?}",
        mid[0].position
    );
    let crate::level::particles::SpriteOrientation::Segment {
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
    assert!((axis[0] - 1.0).abs() < 1e-6, "axis == normalize(to−from)");
    assert!((length - 1.0).abs() < 1e-4, "полный штрих Length: {length}");
    assert!((width_first - 0.05).abs() < 1e-6, "{width_first}");
    assert!((width_second - 0.08).abs() < 1e-6, "{width_second}");
    // Линия кончается по жизни ВИЗУАЛА (dist + Length)/VelFactor = 4/50 = 0.08 с, НЕ по времени прилёта урона 3/50.
    manager.tick(0.0);
    assert_eq!(manager.len(), 1);
    manager.tick(0.07);
    assert_eq!(manager.len(), 1, "0.07 < 0.08 -- ещё летит");
    manager.tick(0.1);
    assert!(
        manager.is_empty(),
        "трассер снят после (dist+Length)/VelFactor"
    );
}

/// `sub_5B9D60` целиком: 2/3/4 → имя попадания, 5 → зашитый щит, всё остальное → пусто.
#[test]
fn the_outcome_code_chooses_between_the_hit_effect_the_shield_and_silence() {
    assert_eq!(
        ShotEffects::name_for(2, "hit_small_sparks"),
        "hit_small_sparks"
    );
    assert_eq!(
        ShotEffects::name_for(3, "hit_small_sparks"),
        "hit_small_sparks"
    );
    assert_eq!(
        ShotEffects::name_for(4, "hit_small_sparks"),
        "hit_small_sparks"
    );
    assert_eq!(ShotEffects::name_for(5, "hit_small_sparks"), "hit_shield");
    assert_eq!(ShotEffects::name_for(0, "hit_small_sparks"), "");
    assert_eq!(ShotEffects::name_for(1, "hit_small_sparks"), "");
    assert_eq!(ShotEffects::name_for(9, "hit_small_sparks"), "");
    assert_eq!(
        ShotEffects::name_for(OUTCOME_HIT_ENTITY, "hit_huge_g_explosion_fire"),
        "hit_huge_g_explosion_fire"
    );
}

/// Выгрузка уровня снимает оба механизма разом.
#[test]
fn clear_empties_both_the_live_list_and_the_ground_fires() {
    let table = table();
    let mut manager = EffectManager::new(1.0);
    let mut rng = Lehmer::new(9);
    manager.ignite_ground(
        &table,
        &flat_grid(12, 12),
        hex::hex_to_world(6, 6, 0.0),
        0.0,
        0.0,
        2.0,
        10.0,
        &mut rng,
    );
    manager.play_ground(
        &table,
        "hit_huge_g_explosion_fire",
        [0.0; 3],
        [0.0; 3],
        0.0,
        0.0,
    );
    assert!(!manager.is_empty());
    assert!(!manager.burning_cells().is_empty());
    manager.clear();
    assert!(manager.is_empty());
    assert_eq!(manager.ground_fire_count(), 0);
    assert!(manager.burning_cells().is_empty());
}

/// Плоская тестовая сетка: свободные рёбра, высота 0, центры из [`hex::hex_to_world`] — тот же отображатель, что у настоящих `.grid`.
fn flat_grid(width: usize, height: usize) -> Grid {
    let mut hexes = Vec::with_capacity(width * height);
    for x in 0..width {
        for y in 0..height {
            hexes.push(crate::logic::grid::Hex {
                center: hex::hex_to_world(x, y, 0.0),
                costs: [0; EDGES],
                property: None,
            });
        }
    }
    Grid {
        level: "fire_test".to_owned(),
        width,
        height,
        hex_size: 1.0,
        hexes,
        properties: Vec::new(),
    }
}

/// Разовые классы считают возраст от РОЖДЕНИЯ эффекта, а не от нуля часов уровня (`FlashEffect`, `ExplosionSmokeRing`, `WaveSpot`, `UpsizingSpot`; у оригинала `t = time − this[21]`, момент пишет слот 10 на первом тике, напр. `sub_4EB150`/`sub_4E2C10`). Раньше взрыв на 100-й секунде уровня рисовался уже погасшим (цвет 0, конечный размер) — в живой игре вспышки и кольца не было видно вовсе; капчуры этого не ловили, потому что часы тестовой сцены стартуют с нуля.
#[test]
fn burst_layers_age_from_their_own_birth_not_from_the_level_clock() {
    let text = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
boom\td\t4\n\
\t\t\tFlashEffect\thit_flash_yellow\t\t\tSizeBegin=2.0\tSizeEnd=0.1\tSwitchTime=0.1\tLifeTime=0.7\n\
\t\t\tExplosionSmokeRing\thit_grenade_ring\t\t\tSizeBegin=1.5\tSizeRange=10.0\tLifeTime=1.2\n\
\t\t\tWaveSpot\tflash_wave\t\t\tStartSize=0.1\tSizeVel=10.0\tLifeTime=0.3\n\
\t\t\tOneUpsizingSpot\tflash_flame\t\t\tStartVel=12\tAccel=-15.0\tWidthFirst=0.07\tWidthSecond=0.09\tWidthVel=0.55\tLifeTime=0.22\n";
    let table = EffectTable::parse(text);
    let frame = |born: f32| {
        let mut manager = EffectManager::new(1.0);
        manager.play_two_point(&table, "boom", [0.0; 3], [5.0, 0.0, 0.0], born);
        manager.play_ground(&table, "boom", [0.0; 3], [0.0; 3], 0.0, born);
        manager.tick(born + 0.05);
        manager.sprites_by_material(born + 0.05)
    };
    let early = frame(0.0);
    let late = frame(100.0);
    assert!(!early.is_empty());
    assert_eq!(early.len(), late.len(), "{early:?} vs {late:?}");
    for ((material, a), (_, b)) in early.iter().zip(&late) {
        assert_eq!(a.len(), b.len(), "{material}");
        for (x, y) in a.iter().zip(b) {
            assert!(
                (x.size - y.size).abs() < 1e-3,
                "{material}: размер {} vs {}",
                x.size,
                y.size
            );
            assert!(
                (x.color[0] - y.color[0]).abs() < 1e-3,
                "{material}: цвет {:?} vs {:?}",
                x.color,
                y.color
            );
        }
    }
}
