//! Создание системы частиц по определению (`ParticleSystem::from_def`) и таблица классов.

use super::*;

/// Порог квадрата длины направления двухточечного эффекта, ниже которого направление не
/// нормируется (остаётся нулевым). Порт: защита от деления на ноль.
const DIRECTION_SQUARED_EPSILON: f32 = 1e-12;

/// Число частиц `GrenadeEffect` на единицу `density`: `density*8 + 1` (`sub_4D8240`).
const GRENADE_PARTS_PER_DENSITY: f32 = 8.0;

/// Число частиц `ExplosionSmokeEffect` на единицу `density`: `density*4 + 1` (`sub_4D7D00`).
const EXPLOSION_SMOKE_PARTS_PER_DENSITY: f32 = 4.0;

impl ParticleSystem {
    /// Моделирует ли [`Self::from_def`] этот класс эффекта вообще, ничего не строя.
    ///
    /// Таблица эффектов по нему отличает строку частиц от ~60 других классов `3DEffects.txt` ещё до того, как есть размещение, где её строить. Это именно проверка ТОЛЬКО класса: строка моделируемого класса с непарсящимися параметрами всё равно считается строкой частиц, поэтому `None` от [`Self::from_def`] по ней сообщается как битые данные, а не «не реализовано».
    #[must_use]
    pub fn implements_class(class: &str) -> bool {
        matches!(
            class,
            "FireEffect"
                | "SmokeEffect"
                | "HeavySmokeEffect"
                | "FlyEffect"
                | "SelectionEffect"
                // Классы боевых эффектов.
                | "SparkleEffect"
                | "BombSparkles"
                | "GrenadeEffect"
                | "ExplosionSmokeEffect"
                | "ExplosionSmokeRing"
                | "WaveSpot"
                | "WaveSpot2"
                | "OneUpsizingSpot"
                | "TwoUpsizingSpot"
                | "FlashEffect"
                | "MultiTexFlashEffect"
                | "DirectSparkles"
                | "ShootSmokeEffect"
                | "MeatEffect"
                | "LineEffect"
                // Хвост пули.
                | "TailEffect"
                // Свет-пятно и динамический свет трассера.
                | "ShineSpotEffect"
                | "LineDLightEffect"
                // Вращающееся пятно обычных выстрелов.
                | "RotateSpotEffect"
                // Искры взрывных трассеров.
                | "SpangleEffect"
                // Блик трассера.
                | "LensFlareEffect"
                // Вращающееся пятно точечного декора.
                | "RotateSpotEffect2"
                // Щит-вспышка попадания по щиту.
                | "ShieldEffect"
                // Шары электрической линии.
                | "LineBallEffect"
                // Летающий цилиндр щита.
                | "FlyCylinderEffect"
                // Молния электровинтовки.
                | "LightningEffect"
                // Плазменный луч.
                | "PlasmaBeamEffect"
                // Направленный взрыв.
                | "DirectExplosion"
                // Круговой хвост (колонки ≙ TailEffect).
                | "TailCircleEffect"
                // Хвост гранаты по дуге (Tail + Gravitation).
                | "TailParabolaEffect"
                // Модельные трассеры (линейный и баллистический).
                | "TracerLineModel"
                | "TracerParabolaModel"
                | "MarkEffect"
        )
    }

    /// Строит систему, которую описывает определение эффекта, или `None`, когда класс не из тех, что рисует порт. Неподдерживаемый класс остаётся неразрешённым и считается, а не рисуется молча как нечто иное.
    ///
    /// `to` — вторая точка для ДВУХТОЧЕЧНЫХ классов: `LineEffect` получает ОБЕ точки, `DirectSparkles`/`ShootSmokeEffect` — нормализованную разность ({ДИЗ} `sub_49CE60` case 20). Одноточечные вызовы передают `to == from`, что даёт нулевое направление.
    ///
    /// `now` — момент спавна: старт `LineEffect` ([`LineSystem::new`]) и парабол
    /// `TracerParabolaModel`/`TailParabolaEffect`, у которых прилёт урона отсчитан от того же `now`
    /// (`effects::shot_flight_time`).
    #[must_use]
    pub fn from_def(
        def: &EffectDef,
        origin: [f32; 3],
        to: [f32; 3],
        density: f32,
        seed: u32,
        now: f32,
    ) -> Option<Self> {
        Self::from_def_with(
            def,
            origin,
            to,
            density,
            seed,
            now,
            crate::core::config::registry_flag("game.marks_on_walls"),
        )
    }

    /// [`Self::from_def`] с явным `game.marks_on_walls` (шов тестов: реестр процесса общий). Выключенный флаг убирает декали [`MarkEffect`] целиком ({ВЫВ} `sub_41DA60`: без флага `+2269` уровня метка не проецируется на геометрию, а значит нечего рисовать; в реестре порта метка не живёт отдельно).
    #[must_use]
    pub fn from_def_with(
        def: &EffectDef,
        origin: [f32; 3],
        to: [f32; 3],
        density: f32,
        seed: u32,
        now: f32,
        marks_on_walls: bool,
    ) -> Option<Self> {
        let mut direction = [0.0f32; 3];
        let mut squared = 0.0f32;
        for ((axis, target), start) in direction.iter_mut().zip(to).zip(origin) {
            *axis = target - start;
            squared += *axis * *axis;
        }
        if squared > DIRECTION_SQUARED_EPSILON {
            let inverse = 1.0 / squared.sqrt();
            for axis in &mut direction {
                *axis *= inverse;
            }
        }
        let ctx = SpawnCtx {
            origin,
            to,
            density,
            seed,
            now,
            direction,
            marks_on_walls,
        };
        Self::from_def_emitters(def, ctx)
            .or_else(|| Self::from_def_spots(def, ctx))
            .or_else(|| Self::from_def_tracers(def, ctx))
            .or_else(|| Self::from_def_lights(def, ctx))
            .or_else(|| Self::from_def_tails_and_decor(def, ctx))
            .or_else(|| Self::from_def_volumes(def, ctx))
    }

    /// Эмиттеры частиц: огонь, дым, мухи, кольцо выбора, искры.
    fn from_def_emitters(def: &EffectDef, ctx: SpawnCtx) -> Option<Self> {
        match def.class.as_str() {
            "FireEffect" => Some(Self::Fire(FireSystem::new(
                FireParams::from_def(def)?,
                ctx.origin,
                ctx.density,
                ctx.seed,
                ctx.now,
            ))),
            "SmokeEffect" | "HeavySmokeEffect" => Some(Self::Smoke(SmokeSystem::new(
                SmokeParams::from_def(def)?,
                ctx.origin,
                ctx.density,
                ctx.seed,
                ctx.now,
            ))),
            "FlyEffect" => Some(Self::Fly(FlySystem::new(
                FlyParams::from_def(def)?,
                ctx.origin,
                ctx.density,
                ctx.seed,
                ctx.now,
            ))),
            // Плотность это НЕ масштабирует. Все остальные классы умножают `MaxPartNum` на глобал качества эффектов; кольцо выбора называет точное `PartNum` и является маркером интерфейса, а не декорацией, поэтому низкое качество не должно его прореживать.
            "SelectionEffect" => Some(Self::Selection(SelectionSystem::new(
                SelectionParams::from_def(def)?,
                ctx.origin,
            ))),
            // id 4 (SparkleEffect) и 3 (BombSparkles): точное `PartNum` из колонки 7.
            "SparkleEffect" | "BombSparkles" => Some(Self::Sparkle(SparkleSystem::new(
                SparkleParams::from_def(
                    def,
                    SparkleCount::Fixed(def.param(6).unwrap_or(1.0)),
                    SparkleKind::Sparkle,
                )?,
                ctx.origin,
                ctx.density,
                ctx.seed,
                ctx.now,
            ))),
            // id 2 (GrenadeEffect): `density*8 + 1` частиц (`sub_4D8240`), z+0.2 делает фабрика.
            "GrenadeEffect" => Some(Self::Sparkle(SparkleSystem::new(
                SparkleParams::from_def(
                    def,
                    SparkleCount::PerDensity {
                        per: GRENADE_PARTS_PER_DENSITY,
                        base: 1.0,
                    },
                    SparkleKind::Grenade,
                )?,
                ctx.origin,
                ctx.density,
                ctx.seed,
                ctx.now,
            ))),
            // id 12 (ExplosionSmokeEffect): `density*4 + 1` частиц (`sub_4D7D00`), z+0.8 делает фабрика.
            "ExplosionSmokeEffect" => Some(Self::Sparkle(SparkleSystem::new(
                SparkleParams::from_def(
                    def,
                    SparkleCount::PerDensity {
                        per: EXPLOSION_SMOKE_PARTS_PER_DENSITY,
                        base: 1.0,
                    },
                    SparkleKind::ExplosionSmoke,
                )?,
                ctx.origin,
                ctx.density,
                ctx.seed,
                ctx.now,
            ))),
            _ => None,
        }
    }

    /// Кольцо дыма, пятна и вспышка.
    fn from_def_spots(def: &EffectDef, ctx: SpawnCtx) -> Option<Self> {
        match def.class.as_str() {
            // id 13: `SizeBegin SizeRange LifeTime`, 4 частицы.
            "ExplosionSmokeRing" => Some(Self::SmokeRing(ExplosionSmokeRingSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                ctx.origin,
                ctx.now,
            ))),
            // id 6 и 42: `StartSize SizeVel LifeTime`, один ctor у `WaveSpot2`.
            "WaveSpot" | "WaveSpot2" => Some(Self::WaveSpot(WaveSpotSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                ctx.origin,
                ctx.now,
            ))),
            // id 18 и 19: один ctor `sub_4DF850` на оба пресета.
            "OneUpsizingSpot" | "TwoUpsizingSpot" => {
                Some(Self::UpsizingSpot(UpsizingSpotSystem::new(
                    UpsizingSpotParams {
                        start_vel: def.param(0)?,
                        accel: def.param(1)?,
                        width_first: def.param(2)?,
                        width_second: def.param(3)?,
                        width_vel: def.param(4)?,
                        life_time: def.param(5)?,
                    },
                    ctx.origin,
                    ctx.direction,
                    def.class == "TwoUpsizingSpot",
                    ctx.now,
                )))
            }
            // id 29 и 32: `SizeBegin SizeEnd SwitchTime LifeTime`, один ctor `sub_4EA0B0`.
            "FlashEffect" | "MultiTexFlashEffect" => Some(Self::Flash(FlashSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                ctx.origin,
                def.class == "MultiTexFlashEffect",
                ctx.now,
            ))),
            _ => None,
        }
    }

    /// Направленные искры, фонтан, кровавый след, линия, хвост пули.
    fn from_def_tracers(def: &EffectDef, ctx: SpawnCtx) -> Option<Self> {
        match def.class.as_str() {
            // id 20: направление — нормализованная разность точек, считает менеджер ({ДИЗ} `sub_49CE60` case 20).
            "DirectSparkles" => Some(Self::DirectSparkles(DirectSparklesSystem::new(
                ctx.direction,
                DirectSparklesParams {
                    sparks: def.param(0).unwrap_or(1.0).max(1.0) as u32,
                    trail: def.param(1).unwrap_or(1.0).max(1.0) as u32,
                    vel_disp: vector_param(def, 2)?,
                    vel_factor: def.param(3)?,
                    // У шипнутых строк `Accel=--0.1, ...`: `atof("--0.1")` даёт 0, вектор целиком не разбирается — ноль, а не потеря системы.
                    acceleration: vector_param(def, 4).unwrap_or([0.0; 3]),
                    size_begin: def.param(5)?,
                    size_rnd: def.param(6)?,
                    life_time: def.param(7)?,
                },
                ctx.origin,
                ctx.seed,
                ctx.now,
            ))),
            // id 26: фонтан, двухточечный ctor `sub_4EB700`. Индексы — ЯЧЕЕЧНЫЕ (вектор занимает одну ячейку таблицы): 0 PartNum, 1 StartSize, 2 SlowSizeVel, 3 FastSizeVel, 4 SlowVel, 5 FastVel, 6 Accel, 7 LifeTime.
            "ShootSmokeEffect" => Some(Self::ShootSmoke(ShootSmokeSystem::new(
                def.param(0).unwrap_or(1.0).max(0.0) as u32,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                vector_param(def, 4)?,
                vector_param(def, 5)?,
                vector_param(def, 6)?,
                def.param(7)?,
                ctx.origin,
                ctx.to,
                ctx.seed,
                ctx.now,
            ))),
            // id 43: летящие куски с кровавым следом. Пути кусков кладёт сцена ([`MeatSystem::set_tracks`]): им нужна геометрия уровня.
            "MeatEffect" => Some(Self::Meat(MeatSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
            ))),
            // id 1: трассер между двумя точками — ctor получает ОБЕ (семантика `sub_49BF30`). birth = now: у оригинала штрих стартует первым апдейтом после спавна (`sub_4DEB20` пишет время в +84); здесь спавн и есть этот момент.
            "LineEffect" => Some(Self::Line(LineSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                ctx.origin,
                ctx.to,
                ctx.now,
            ))),
            // id 9: хвост пули — двухточечный ctor `sub_4E4A10`. `now` и `density` не читаются: старт — первый тик (слот 10), счёт затяжек — `Frequency·полёт` без множителя качества.
            "TailEffect" => Some(Self::Tail(TailSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                ctx.origin,
                ctx.to,
                ctx.seed,
            ))),
            _ => None,
        }
    }

    /// Свет-пятна, динамический свет, вращающееся пятно, искры, модельные трассеры.
    fn from_def_lights(def: &EffectDef, ctx: SpawnCtx) -> Option<Self> {
        match def.class.as_str() {
            // id 7: свет-пятно — двухточечный ctor `sub_4DF5B0` (базовый SpotEffect, vftable перезаписывает фабрика case 7). Колонки: `Size VelFactor`; `now`, `density` и `seed` не читаются — класс без частиц и без случайности, кадр пятна детерминирован счётчиком тиков.
            "ShineSpotEffect" => Some(Self::ShineSpot(ShineSpotSystem::new(
                def.param(0)?,
                def.param(1)?,
                ctx.origin,
                ctx.to,
            ))),
            // id 25: динамический свет — двухточечный ctor `sub_4EA3F0`; парсер case 25 пакует колонки `Radius R G B VelFactor` (цвет с верхним клампом 255).
            "LineDLightEffect" => Some(Self::LineDLight(LineDLightSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                ctx.origin,
                ctx.to,
            ))),
            // id 11: вращающееся пятно — ctor `sub_4DF240`; парсер case 11: `SizeFirst SizeLast SequenceNumber Radiuses_start&end VelFactor AngVel SequenceSize Delta Disp` (радиусы — пара из одной ячейки, Disp — байт; слот 10 жеребит множители кольца семенем системы).
            "RotateSpotEffect" => {
                let radius_cell = def.params.get(3)?;
                let mut values = radius_cell.split(',').map(|p| p.trim().parse::<f32>());
                let radius_start = values.next()?.ok()?;
                let radius_end = values.next()?.ok()?;
                (radius_start.is_finite() && radius_end.is_finite()).then_some(())?;
                Some(Self::RotateSpot(RotateSpotSystem::new(
                    def.param(0)?,
                    def.param(1)?,
                    def.param(2)? as usize,
                    radius_start,
                    radius_end,
                    def.param(4)?,
                    def.param(5)?,
                    def.param(6)? as usize,
                    def.param(7)?,
                    def.param(8).map(|v| v != 0.0).unwrap_or(false),
                    ctx.origin,
                    ctx.to,
                    ctx.seed,
                )))
            }
            // id 8: искры — ctor `sub_4E33D0`; колонки `Size VelFactor LifeTime`; счёт `(int)(30·density + 5)`.
            "SpangleEffect" => Some(Self::Spangle(SpangleSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                ctx.origin,
                ctx.to,
                ctx.density,
                ctx.seed,
            ))),
            // id 38/39: модель-трассер — колонки материала несут skel/skin (`item.skel` / `what_is.skin`), параметры — `VelFactor` (+ `Gravitation` у параболы). Базис 38 — из направления полёта, 39 — тождество (см. доку класса).
            "TracerLineModel" => Some(Self::ModelTracer(ModelTracerSystem::new_line(
                &def.material,
                &def.sound,
                def.param(0)?,
                ctx.origin,
                ctx.to,
            ))),
            // id 39: старт — момент спавна `now`: дуга приходит в `to` ровно к прилёту урона, отсчитанному от того же `now` (`effects::shot_flight_time`). Прямой 38 (выше) стартует первым тиком, как у оригинала.
            "TracerParabolaModel" => Some(Self::ModelTracer(ModelTracerSystem::new(
                &def.material,
                &def.sound,
                def.param(0)?,
                def.param(1).unwrap_or(0.0),
                ctx.origin,
                ctx.to,
                Some(ctx.now),
            ))),
            _ => None,
        }
    }

    /// Хвосты гранаты, блик, пятно декора.
    fn from_def_tails_and_decor(def: &EffectDef, ctx: SpawnCtx) -> Option<Self> {
        match def.class.as_str() {
            // id 10: хвост гранаты — колонки `SizeBegin SizeEnd VelFactor Gravitation LifeTime Frequency` (парсер case 10: case 9 + Gravitation); баллистическая дуга приходит в to.z к прилёту. Старт — момент спавна `now`, как у параболы 39; прямой хвост 9 стартует первым тиком.
            "TailParabolaEffect" => Some(Self::Tail(TailSystem::new_parabola(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                def.param(5)?,
                ctx.origin,
                ctx.to,
                ctx.seed,
                ctx.now,
            ))),
            // id 28: круговой хвост — колонки ТЕ ЖЕ пять (парсер case 28 ≙ case 9), ctor `sub_4E4A10` общий; фабрики пишут vtable `0x689BD0` — рисуется дисками.
            "TailCircleEffect" => Some(Self::Tail(TailSystem::new_circle(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                ctx.origin,
                ctx.to,
                ctx.seed,
            ))),
            // id 17: блик — ctor `sub_4E7180`; колонки `Size Distance VelFactor` (`Distance` — множитель экранного зеркала, `sub_4E75E0`).
            "LensFlareEffect" => Some(Self::LensFlare(LensFlareSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                ctx.origin,
                ctx.to,
            ))),
            // id 33: пятно декора — ctor `sub_4DEEA0`; колонки `Size Number Radiuses AngVel Velocity LifeTime` (радиусы — пара одной ячейки, Velocity — вектор одной ячейки; полёта нет, точка дрейфует колонкой).
            "RotateSpotEffect2" => {
                let radius_cell = def.params.get(2)?;
                let mut values = radius_cell.split(',').map(|p| p.trim().parse::<f32>());
                let radius_start = values.next()?.ok()?;
                let radius_end = values.next()?.ok()?;
                (radius_start.is_finite() && radius_end.is_finite()).then_some(())?;
                Some(Self::RotateSpot2(RotateSpot2System::new(
                    def.param(0)?,
                    def.param(1).unwrap_or(1.0).max(1.0) as usize,
                    radius_start,
                    radius_end,
                    def.param(3)?,
                    vector_param(def, 4)?,
                    def.param(5)?,
                    ctx.origin,
                )))
            }
            _ => None,
        }
    }

    /// Щит, шары линии, цилиндр, молния, луч, направленный взрыв, декаль.
    fn from_def_volumes(def: &EffectDef, ctx: SpawnCtx) -> Option<Self> {
        match def.class.as_str() {
            // id 40: щит-вспышка — ctor `sub_4ED8A0`; колонки `PointsNum CirclesNum DX ParabolaFactor LifeTime`; ось купола — вторая точка фабрики (GROUND/DESTRUCT передают пару).
            "ShieldEffect" => Some(Self::Shield(ShieldSystem::new(
                def.param(0).unwrap_or(1.0).max(1.0) as usize,
                def.param(1).unwrap_or(1.0).max(1.0) as usize,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                ctx.origin,
                ctx.to,
            ))),
            // id 27: шары линии — ctor `sub_4E3060`; колонки `Length Width PartLifeTime VelFactor`; счёт `(int)(density·40 + 4)`.
            "LineBallEffect" => Some(Self::LineBall(LineBallSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                ctx.origin,
                ctx.to,
                ctx.density,
                ctx.seed,
            ))),
            // id 44: летающий цилиндр — ctor `sub_4D2A50`; колонки `Radius Height MaxPartNum TailPartNum PartSize VelH VelAlpha PartDeltat Color`; счёт `(int)(density·MaxPartNum + 5)`.
            "FlyCylinderEffect" => Some(Self::FlyCylinder(FlyCylinderSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3).unwrap_or(0.0).max(0.0) as usize,
                def.param(4)?,
                def.param(5)?,
                def.param(6)?,
                def.param(7)?,
                vector_param(def, 8)?,
                ctx.origin,
                ctx.density,
                ctx.seed,
            ))),
            // id 37: молния — ctor `sub_4DC780`; колонки `BranchNum SegmentLength Width LifeTime`; счёт сегментов (int)(dist/SegmentLength).
            "LightningEffect" => Some(Self::Lightning(LightningSystem::new(
                def.param(0).unwrap_or(1.0).max(1.0) as usize,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                ctx.origin,
                ctx.to,
                ctx.seed,
            ))),
            // id 36: плазменный луч — ctor `sub_4DCEE0`; колонки `WidthSource WidthTarget LifeTime`.
            "PlasmaBeamEffect" => Some(Self::PlasmaBeam(PlasmaBeamSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                ctx.origin,
                ctx.to,
            ))),
            // id 35: направленный взрыв — фабрика GROUND case 0x23 передаёт dir = normalize(цель − точка); колонки `PartNum Size SizeRnd VelDisp VelFactor Accel LifeTime` (векторы — ячейками).
            "DirectExplosion" => Some(Self::DirectExplosion(DirectExplosionSystem::new(
                def.param(0).unwrap_or(1.0).max(0.0) as usize,
                def.param(1)?,
                def.param(2)?,
                vector_param(def, 3)?,
                def.param(4)?,
                vector_param(def, 5)?,
                def.param(6)?,
                ctx.origin,
                ctx.direction,
                ctx.seed,
            ))),
            // id 31: декаль. kind — СТРОКА-параметр `params[1]`, цвет — вектор `params[2]`, жизнь — `params[3]` (опциональна).
            "MarkEffect" if !ctx.marks_on_walls => None,
            "MarkEffect" => {
                let kind_cell = def.params.get(1)?;
                let kind = MarkKind::parse(kind_cell)?;
                let color = def
                    .params
                    .get(2)
                    .and_then(|cell| {
                        let mut values = cell.split(',').map(|part| part.trim().parse::<f32>());
                        let r = values.next()?.ok()?;
                        let g = values.next()?.ok()?;
                        let b = values.next()?.ok()?;
                        (r.is_finite() && g.is_finite() && b.is_finite()).then_some([r, g, b])
                    })
                    .unwrap_or([1.0, 1.0, 1.0]);
                Some(Self::Mark(
                    MarkSystem::new(def.param(0)?, kind, color, def.param(3), ctx.origin)
                        .with_fade(
                            def.param(4),
                            crate::core::config::registry_flag("game.dynamic_lights"),
                        ),
                ))
            }
            _ => None,
        }
    }
}

/// Общие входы построения системы по определению.
#[derive(Clone, Copy)]
struct SpawnCtx {
    origin: [f32; 3],
    to: [f32; 3],
    density: f32,
    seed: u32,
    now: f32,
    direction: [f32; 3],
    marks_on_walls: bool,
}
