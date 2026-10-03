//! Создание системы частиц по определению (`ParticleSystem::from_def`) и таблица классов.

use super::*;

impl ParticleSystem {
    /// Whether [`Self::from_def`] models this effect class at all, without building anything.
    ///
    /// The effect table uses this to tell a particle row apart from the ~60 other classes in
    /// `3DEffects.txt` before it has a placement to build one at. It is deliberately the class test
    /// ALONE: a row of a modelled class whose parameters do not parse still counts as a particle
    /// row, so [`Self::from_def`] returning `None` for it is reported as broken data rather than as
    /// "not implemented".
    #[must_use]
    pub fn implements_class(class: &str) -> bool {
        matches!(
            class,
            "FireEffect"
                | "SmokeEffect"
                | "HeavySmokeEffect"
                | "FlyEffect"
                | "SelectionEffect"
                // Шаг 3: классы боевых эффектов.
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
                // W3.1: хвост пули.
                | "TailEffect"
                // W3.2/W3.3: свет-пятно и динамический свет трассера.
                | "ShineSpotEffect"
                | "LineDLightEffect"
                // W3.4: вращающееся пятно обычных выстрелов.
                | "RotateSpotEffect"
                // W3.8: искры взрывных трассеров.
                | "SpangleEffect"
                // W3.10: блик трассера.
                | "LensFlareEffect"
                // W3.11: вращающееся пятно точечного декора.
                | "RotateSpotEffect2"
                // W3.11: щит-вспышка попадания по щиту.
                | "ShieldEffect"
                // W3.11: шары электрической линии.
                | "LineBallEffect"
                // W3.11: летающий цилиндр щита.
                | "FlyCylinderEffect"
                // W3.11: молния электровинтовки.
                | "LightningEffect"
                // W3.11: плазменный луч.
                | "PlasmaBeamEffect"
                // W3.11: направленный взрыв.
                | "DirectExplosion"
                // W3.7: круговой хвост (колонки ≙ TailEffect).
                | "TailCircleEffect"
                // W3.6: хвост гранаты по дуге (Tail + Gravitation).
                | "TailParabolaEffect"
                // W3.5/W3.6: модельные трассеры (линейный и баллистический).
                | "TracerLineModel"
                | "TracerParabolaModel"
                | "MarkEffect"
        )
    }

    /// Builds the system an effect definition describes, or `None` when the class is not one of
    /// the classes the port draws. An unsupported class stays unresolved and gets counted, rather
    /// than being silently drawn as something it is not.
    ///
    /// `to` — вторая точка для ДВУХТОЧЕЧНЫХ классов: `LineEffect` получает ОБЕ точки,
    /// `DirectSparkles`/`ShootSmokeEffect` — нормализованную разность ([ДИЗ] `sub_49CE60` case 20).
    /// Одноточечные вызовы передают `to == from`, что даёт нулевое направление.
    #[must_use]
    pub fn from_def(
        def: &EffectDef,
        origin: [f32; 3],
        to: [f32; 3],
        density: f32,
        seed: u32,
        now: f32,
    ) -> Option<Self> {
        let mut direction = [0.0f32; 3];
        let mut squared = 0.0f32;
        for ((axis, target), start) in direction.iter_mut().zip(to).zip(origin) {
            *axis = target - start;
            squared += *axis * *axis;
        }
        if squared > 1e-12 {
            let inverse = 1.0 / squared.sqrt();
            for axis in &mut direction {
                *axis *= inverse;
            }
        }
        match def.class.as_str() {
            "FireEffect" => Some(Self::Fire(FireSystem::new(
                FireParams::from_def(def)?,
                origin,
                density,
                seed,
                now,
            ))),
            "SmokeEffect" | "HeavySmokeEffect" => Some(Self::Smoke(SmokeSystem::new(
                SmokeParams::from_def(def)?,
                origin,
                density,
                seed,
                now,
            ))),
            "FlyEffect" => Some(Self::Fly(FlySystem::new(
                FlyParams::from_def(def)?,
                origin,
                density,
                seed,
                now,
            ))),
            // ⛔ Density does NOT scale this one. Every other class multiplies `MaxPartNum` by the
            // effects-quality global; the selection ring names an exact `PartNum` and is an
            // interface marker, not scenery, so a low quality setting must not thin it out.
            "SelectionEffect" => Some(Self::Selection(SelectionSystem::new(
                SelectionParams::from_def(def)?,
                origin,
            ))),
            // ─── KDR-48, шаг 3 ───
            // id 4 (SparkleEffect) и 3 (BombSparkles): точное `PartNum` из колонки 7.
            "SparkleEffect" | "BombSparkles" => Some(Self::Sparkle(SparkleSystem::new(
                SparkleParams::from_def(def, SparkleCount::Fixed(def.param(6).unwrap_or(1.0)))?,
                origin,
                density,
                seed,
                now,
            ))),
            // id 2 (GrenadeEffect): `density*8 + 1` частиц (`sub_4D8240`), z+0.2 делает фабрика.
            "GrenadeEffect" => Some(Self::Sparkle(SparkleSystem::new(
                SparkleParams::from_def(
                    def,
                    SparkleCount::PerDensity {
                        per: 8.0,
                        base: 1.0,
                    },
                )?,
                origin,
                density,
                seed,
                now,
            ))),
            // id 12 (ExplosionSmokeEffect): `density*4 + 1` частиц (`sub_4D7D00`), z+0.8 делает
            // фабрика.
            "ExplosionSmokeEffect" => Some(Self::Sparkle(SparkleSystem::new(
                SparkleParams::from_def(
                    def,
                    SparkleCount::PerDensity {
                        per: 4.0,
                        base: 1.0,
                    },
                )?,
                origin,
                density,
                seed,
                now,
            ))),
            // id 13: `SizeBegin SizeRange LifeTime`, 4 частицы.
            "ExplosionSmokeRing" => Some(Self::SmokeRing(ExplosionSmokeRingSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                origin,
            ))),
            // id 6 и 42: `StartSize SizeVel LifeTime`, один ctor у `WaveSpot2`.
            "WaveSpot" | "WaveSpot2" => Some(Self::WaveSpot(WaveSpotSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                origin,
            ))),
            // id 18 и 19: один ctor `sub_4DF850` на оба пресета.
            "OneUpsizingSpot" | "TwoUpsizingSpot" => {
                let mut frame_rng = Rng::new(seed ^ 0x5EED_0003);
                let uv = atlas_quadrant(&mut frame_rng);
                Some(Self::UpsizingSpot(UpsizingSpotSystem::new(
                    def.param(0)?,
                    def.param(1)?,
                    def.param(2)?,
                    def.param(4)?,
                    def.param(5)?,
                    origin,
                    uv,
                )))
            }
            // id 29 и 32: `SizeBegin SizeEnd SwitchTime LifeTime`, один ctor `sub_4EA0B0`.
            "FlashEffect" | "MultiTexFlashEffect" => Some(Self::Flash(FlashSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                origin,
                def.class == "MultiTexFlashEffect",
            ))),
            // id 20: направление -- нормализованная разность точек, считает менеджер
            // ([ДИЗ] `sub_49CE60` case 20).
            "DirectSparkles" => Some(Self::DirectSparkles(DirectSparklesSystem::new(
                direction,
                def.param(0).unwrap_or(1.0).max(1.0) as u32,
                def.param(1).unwrap_or(1.0).max(0.0) as u32,
                vector_param(def, 2)?,
                origin,
                seed,
                now,
            ))),
            // id 26: фонтан, двухточечный ctor `sub_4EB700`. Индексы -- ЯЧЕЕЧНЫЕ (вектор
            // занимает одну ячейку таблицы): 0 PartNum, 1 StartSize, 2 SlowSizeVel, 3 FastSizeVel,
            // 4 SlowVel, 5 FastVel, 6 Accel, 7 LifeTime.
            "ShootSmokeEffect" => Some(Self::ShootSmoke(ShootSmokeSystem::new(
                def.param(0).unwrap_or(1.0).max(0.0) as u32,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                vector_param(def, 4)?,
                vector_param(def, 5)?,
                vector_param(def, 6)?,
                def.param(7)?,
                origin,
                to,
                seed,
                now,
            ))),
            // id 43: кровавый след. `direction` не читается -- у оригинала источники привязаны
            // к костям тела, у порта один источник в точке спавна (см. тип).
            "MeatEffect" => Some(Self::Meat(MeatSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                origin,
            ))),
            // id 1: трассер между двумя точками -- ctor получает ОБЕ (`sub_49BF30`-семантика).
            // birth = now: у оригинала штрих стартует первым апдейтом после спавна
            // (`sub_4DEB20` пишет время в +84); здесь спавн и есть этот момент.
            "LineEffect" => Some(Self::Line(LineSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                origin,
                to,
                now,
            ))),
            // W3.1 id 9: хвост пули -- двухточечный ctor `sub_4E4A10`. `now` и `density`
            // не читаются: старт -- первый тик (слот 10), счёт затяжек -- `Frequency·полёт`
            // без множителя качества.
            "TailEffect" => Some(Self::Tail(TailSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                origin,
                to,
                seed,
            ))),
            // W3.2 id 7: свет-пятно -- двухточечный ctor `sub_4DF5B0` (базовый SpotEffect,
            // vftable перезаписывает фабрика case 7). Колонки: `Size VelFactor`; `now`,
            // `density` и `seed` не читаются -- класс без частиц и без случайности, кадр
            // пятна детерминирован счётчиком тиков.
            "ShineSpotEffect" => Some(Self::ShineSpot(ShineSpotSystem::new(
                def.param(0)?,
                def.param(1)?,
                origin,
                to,
            ))),
            // W3.3 id 25: динамический свет -- двухточечный ctor `sub_4EA3F0`; парсер
            // case 25 пакует колонки `Radius R G B VelFactor` (цвет с верхним клампом 255).
            "LineDLightEffect" => Some(Self::LineDLight(LineDLightSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                origin,
                to,
            ))),
            // W3.4 id 11: вращающееся пятно -- ctor `sub_4DF240`; парсер case 11:
            // `SizeFirst SizeLast SequenceNumber Radiuses_start&end VelFactor AngVel
            // SequenceSize Delta Disp` (радиусы -- пара из одной ячейки, Disp -- байт;
            // слот 10 жеребит множители кольца семенем системы).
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
                    origin,
                    to,
                    seed,
                )))
            }
            // W3.8 id 8: искры -- ctor `sub_4E33D0`; колонки `Size VelFactor LifeTime`;
            // счёт `(int)(30·density + 5)`.
            "SpangleEffect" => Some(Self::Spangle(SpangleSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                origin,
                to,
                density,
                seed,
            ))),
            // W3.5/W3.6 id 38/39: модель-трассер -- колонки материала несут skel/skin
            // (`item.skel` / `what_is.skin`), параметры -- `VelFactor` (+ `Gravitation`
            // у параболы). Меш -- [ВЫВ] (см. доку класса), семантика полная.
            "TracerLineModel" => Some(Self::ModelTracer(ModelTracerSystem::new(
                &def.material,
                &def.sound,
                def.param(0)?,
                0.0,
                origin,
                to,
            ))),
            "TracerParabolaModel" => Some(Self::ModelTracer(ModelTracerSystem::new(
                &def.material,
                &def.sound,
                def.param(0)?,
                def.param(1).unwrap_or(0.0),
                origin,
                to,
            ))),
            // W3.6 id 10: хвост гранаты -- колонки `SizeBegin SizeEnd VelFactor
            // Gravitation LifeTime Frequency` (парсер case 10: case 9 + Gravitation);
            // баллистическая дуга приходит в to.z к прилёту.
            "TailParabolaEffect" => Some(Self::Tail(TailSystem::new_parabola(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                def.param(5)?,
                origin,
                to,
                seed,
            ))),
            // W3.7 id 28: круговой хвост -- колонки ТЕ ЖЕ пять (парсер case 28 ≙ case 9),
            // ctor `sub_4E4A10` общий; фабрики пишут vtable `0x689BD0` -- драу дисками.
            "TailCircleEffect" => Some(Self::Tail(TailSystem::new_circle(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                origin,
                to,
                seed,
            ))),
            // W3.10 id 17: блик -- ctor `sub_4E7180`; колонки `Size Distance VelFactor`
            // (Distance экранного зеркала в мировую модель не входит -- [ВЫВ]).
            "LensFlareEffect" => Some(Self::LensFlare(LensFlareSystem::new(
                def.param(0)?,
                def.param(2)?,
                origin,
                to,
            ))),
            // W3.11 id 33: пятно декора -- ctor `sub_4DEEA0`; колонки `Size Number
            // Radiuses AngVel Velocity LifeTime` (радиусы -- пара одной ячейки,
            // Velocity -- вектор одной ячейки; полёта нет, точка дрейфует колонкой).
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
                    origin,
                )))
            }
            // W3.11 id 40: щит-вспышка -- ctor `sub_4ED8A0`; колонки `PointsNum
            // CirclesNum DX ParabolaFactor LifeTime`; ось купола -- вторая точка
            // фабрики (GROUND/DESTRUCT передают пару).
            "ShieldEffect" => Some(Self::Shield(ShieldSystem::new(
                def.param(0).unwrap_or(1.0).max(1.0) as usize,
                def.param(1).unwrap_or(1.0).max(1.0) as usize,
                def.param(2)?,
                def.param(3)?,
                def.param(4)?,
                origin,
                to,
            ))),
            // W3.11 id 27: шары линии -- ctor `sub_4E3060`; колонки `Length Width
            // PartLifeTime VelFactor`; счёт `(int)(density·40 + 4)`.
            "LineBallEffect" => Some(Self::LineBall(LineBallSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                origin,
                to,
                density,
                seed,
            ))),
            // W3.11 id 44: летающий цилиндр -- ctor `sub_4D2A50`; колонки
            // `Radius Height MaxPartNum TailPartNum PartSize VelH VelAlpha
            // PartDeltat Color`; счёт `(int)(density·MaxPartNum + 5)`.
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
                origin,
                density,
                seed,
            ))),
            // W3.11 id 37: молния -- ctor `sub_4DC780`; колонки `BranchNum
            // SegmentLength Width LifeTime`; счёт сегментов (int)(dist/SegmentLength).
            "LightningEffect" => Some(Self::Lightning(LightningSystem::new(
                def.param(0).unwrap_or(1.0).max(1.0) as usize,
                def.param(1)?,
                def.param(2)?,
                def.param(3)?,
                origin,
                to,
                seed,
            ))),
            // W3.11 id 36: плазменный луч -- ctor `sub_4DCEE0`; колонки
            // `WidthSource WidthTarget LifeTime`.
            "PlasmaBeamEffect" => Some(Self::PlasmaBeam(PlasmaBeamSystem::new(
                def.param(0)?,
                def.param(1)?,
                def.param(2)?,
                origin,
                to,
            ))),
            // W3.11 id 35: направленный взрыв -- фабрика GROUND case 0x23 передаёт
            // dir = normalize(цель − точка); колонки `PartNum Size SizeRnd VelDisp
            // VelFactor Accel LifeTime` (векторы -- ячейками).
            "DirectExplosion" => Some(Self::DirectExplosion(DirectExplosionSystem::new(
                def.param(0).unwrap_or(1.0).max(0.0) as usize,
                def.param(1)?,
                def.param(2)?,
                vector_param(def, 3)?,
                def.param(4)?,
                vector_param(def, 5)?,
                def.param(6)?,
                origin,
                direction,
                seed,
            ))),
            // id 31: декаль. kind -- СТРОКА-параметр `params[1]`, цвет -- вектор `params[2]`,
            // жизнь -- `params[3]` (опциональна).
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
                Some(Self::Mark(MarkSystem::new(
                    def.param(0)?,
                    kind,
                    color,
                    def.param(3),
                    origin,
                )))
            }
            _ => None,
        }
    }
}
