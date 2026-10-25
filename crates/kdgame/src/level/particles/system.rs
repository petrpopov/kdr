//! Перечисление `ParticleSystem` и его общие методы: обновление, спрайты, время жизни.

use super::*;

/// Расставленная система частиц, разрешённая из таблицы эффектов и готовая к работе.
#[derive(Clone, Debug, PartialEq)]
pub enum ParticleSystem {
    Fire(FireSystem),
    Smoke(SmokeSystem),
    Fly(FlySystem),
    /// Кольцо огней под выбранным телом. В отличие от остальных трёх это не декорация: его порождает выбор, а не размещение на карте.
    Selection(SelectionSystem),
    /// Искры/осколки/дымовой шар — один закон для id 4, 3, 2, 12.
    Sparkle(SparkleSystem),
    /// id 13: расширяющееся кольцо дыма взрыва.
    SmokeRing(ExplosionSmokeRingSystem),
    /// id 6 и 42: расширяющееся пятно-волна.
    WaveSpot(WaveSpotSystem),
    /// id 18 и 19: растущее пятно (один ctor `sub_4DF850`).
    UpsizingSpot(UpsizingSpotSystem),
    /// id 29 и 32: вспышка взрыва.
    Flash(FlashSystem),
    /// id 20: искры-конус по направлению.
    DirectSparkles(DirectSparklesSystem),
    /// id 26: фонтан (кровь).
    ShootSmoke(ShootSmokeSystem),
    /// id 43: кровавый след.
    Meat(MeatSystem),
    /// id 1: трассер-линия между двумя точками.
    Line(LineSystem),
    /// id 9 — «хвост пули» (двухточечный, выстрельный маршрут).
    Tail(TailSystem),
    /// id 7 — «свет-пятно» трассера: билборд-квад, летящий с головой пули.
    ShineSpot(ShineSpotSystem),
    /// id 25 — «динамический свет выстрела»: одна движущаяся точка света (материал `dynlight`, радиус/цвет из колонок).
    LineDLight(LineDLightSystem),
    /// id 11 — «вращающееся пятно» обычного выстрела: кольца спрайтов вдоль линии полёта.
    RotateSpot(RotateSpotSystem),
    /// id 8 — «искры» взрывных трассеров, перерождение за головой пули.
    Spangle(SpangleSystem),
    /// id 17 — «блик» трассера (экранный ghost).
    LensFlare(LensFlareSystem),
    /// id 33 — «вращающееся пятно» точечного декора (медикит/камера).
    RotateSpot2(RotateSpot2System),
    /// id 40 — «щит-вспышка» попадания по щиту (параболоид).
    Shield(ShieldSystem),
    /// id 27 — «шары электрической линии» (сегмент за головой пули).
    LineBall(LineBallSystem),
    /// id 44 — «летающий цилиндр» щита (LONG_LIVED).
    FlyCylinder(FlyCylinderSystem),
    /// id 37 — «молния» электровинтовки (ветви-ломаные).
    Lightning(LightningSystem),
    /// id 36 — «плазменный луч» (лента from→to).
    PlasmaBeam(PlasmaBeamSystem),
    /// id 35 — «направленный взрыв» (клуб дыма по направлению).
    DirectExplosion(DirectExplosionSystem),
    /// id 38/39 — модель-трассер (меш — {ВЫВ}, семантика полная).
    ModelTracer(ModelTracerSystem),
    /// id 31: декаль.
    Mark(MarkSystem),
}

impl ParticleSystem {
    pub fn update(&mut self, now: f32) {
        match self {
            Self::Fire(system) => system.update(now),
            Self::Smoke(system) => system.update(now),
            Self::Fly(system) => system.update(now),
            // Кольцо — чистая функция своего центра и часов, шагать нечему.
            Self::Selection(_) => {}
            Self::Sparkle(system) => system.update(now),
            Self::SmokeRing(system) => system.update(now),
            Self::WaveSpot(system) => system.update(now),
            Self::UpsizingSpot(system) => system.update(now),
            Self::Flash(system) => system.update(now),
            Self::DirectSparkles(system) => system.update(now),
            Self::ShootSmoke(system) => system.update(now),
            Self::Meat(system) => system.update(now),
            Self::Line(system) => system.update(now),
            Self::Tail(system) => system.update(now),
            Self::ShineSpot(system) => system.update(now),
            Self::LineDLight(system) => system.update(now),
            Self::RotateSpot(system) => system.update(now),
            Self::Spangle(system) => system.update(now),
            Self::LensFlare(system) => system.update(now),
            Self::RotateSpot2(system) => system.update(now),
            Self::Shield(system) => system.update(now),
            Self::LineBall(system) => system.update(now),
            Self::FlyCylinder(system) => system.update(now),
            Self::Lightning(system) => system.update(now),
            Self::PlasmaBeam(system) => system.update(now),
            Self::DirectExplosion(system) => system.update(now),
            Self::ModelTracer(system) => system.update(now),
            Self::Mark(system) => system.update(now),
        }
    }

    /// Точка для проверки видимости с камеры до первого кадра — только у вспышки ([`FlashSystem::visibility_probe`]).
    #[must_use]
    pub fn visibility_probe(&self) -> Option<[f32; 3]> {
        match self {
            Self::Flash(system) => system.visibility_probe(),
            _ => None,
        }
    }

    /// Проверка видимости прошла ([`Self::visibility_probe`] больше не просит).
    pub fn mark_visibility_probed(&mut self) {
        if let Self::Flash(system) = self {
            system.probed = true;
        }
    }

    #[must_use]
    pub fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        match self {
            Self::Fire(system) => system.sprites(now),
            Self::Smoke(system) => system.sprites(now),
            Self::Fly(system) => system.sprites(),
            Self::Selection(system) => system.sprites(now),
            Self::Sparkle(system) => system.sprites(now),
            Self::SmokeRing(system) => system.sprites(now),
            Self::WaveSpot(system) => system.sprites(now),
            Self::UpsizingSpot(system) => system.sprites(now),
            Self::Flash(system) => system.sprites(now),
            Self::DirectSparkles(system) => system.sprites(now),
            Self::ShootSmoke(system) => system.sprites(now),
            Self::Meat(system) => system.sprites(now),
            Self::Line(system) => system.sprites(now),
            Self::Tail(system) => system.sprites(now),
            Self::ShineSpot(system) => system.sprites(now),
            Self::LineDLight(system) => system.sprites(now),
            Self::RotateSpot(system) => system.sprites(now),
            Self::Spangle(system) => system.sprites(now),
            Self::LensFlare(system) => system.sprites(now),
            Self::RotateSpot2(system) => system.sprites(now),
            Self::Shield(system) => system.sprites(now),
            Self::LineBall(system) => system.sprites(now),
            Self::FlyCylinder(system) => system.sprites(now),
            Self::Lightning(system) => system.sprites(now),
            Self::PlasmaBeam(system) => system.sprites(now),
            Self::DirectExplosion(system) => system.sprites(now),
            Self::ModelTracer(system) => system.sprites(now),
            Self::Mark(system) => system.sprites(now),
        }
    }

    /// [`Self::sprites`], дописанные в `out`: для самых частых систем уровня (огонь, дым, светлячки) без своего вектора на кадр, остальные — через [`Self::sprites`].
    pub fn sprites_into(&self, now: f32, out: &mut Vec<ParticleSprite>) {
        match self {
            Self::Fire(system) => system.sprites_into(now, out),
            Self::Smoke(system) => system.sprites_into(now, out),
            Self::Fly(system) => system.sprites_into(out),
            _ => out.extend(self.sprites(now)),
        }
    }

    /// Летящая модель-трассер на кадр (`TracerLineModel`/`TracerParabolaModel`, слот 2 `sub_4DEE10`/`sub_4E6C60`); прочие классы моделей не рисуют.
    #[must_use]
    pub fn model_draw(&self, now: f32) -> Option<ModelTracerDraw> {
        match self {
            Self::ModelTracer(system) => system.model_draw(now),
            _ => None,
        }
    }

    /// Концы ДВУХТОЧЕЧНОЙ системы, если класс строится по паре, — тестовый шов «куда направлен трассер». Из боевых классов пара есть только у `LineEffect` (id 1); остальные отвечают `None`.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn two_point_ends(&self) -> Option<([f32; 3], [f32; 3])> {
        match self {
            Self::Line(system) => Some((system.from, system.to)),
            _ => None,
        }
    }

    #[must_use]
    pub fn particle_count(&self) -> usize {
        match self {
            Self::Fire(system) => system.particle_count(),
            Self::Smoke(system) => system.particle_count(),
            Self::Fly(system) => system.particle_count(),
            Self::Selection(system) => system.particle_count(),
            Self::Sparkle(system) => system.particle_count(),
            Self::SmokeRing(system) => system.particle_count(),
            Self::WaveSpot(system) => system.particle_count(),
            Self::UpsizingSpot(system) => system.particle_count(),
            Self::Flash(system) => system.particle_count(),
            Self::DirectSparkles(system) => system.particle_count(),
            Self::ShootSmoke(system) => system.particle_count(),
            Self::Meat(system) => system.particle_count(),
            Self::Line(system) => system.particle_count(),
            Self::Tail(system) => system.particle_count(),
            Self::ShineSpot(system) => system.particle_count(),
            Self::LineDLight(system) => system.particle_count(),
            Self::RotateSpot(system) => system.particle_count(),
            Self::Spangle(system) => system.particle_count(),
            Self::LensFlare(system) => system.particle_count(),
            Self::RotateSpot2(system) => system.particle_count(),
            Self::Shield(system) => system.particle_count(),
            Self::LineBall(system) => system.particle_count(),
            Self::FlyCylinder(system) => system.particle_count(),
            Self::Lightning(system) => system.particle_count(),
            Self::PlasmaBeam(system) => system.particle_count(),
            Self::DirectExplosion(system) => system.particle_count(),
            Self::ModelTracer(system) => system.particle_count(),
            Self::Mark(system) => system.particle_count(),
        }
    }

    /// Колонка `LifeTime` РАЗОВОГО эффекта: по её исчерпании [`super::effects::ParticleEffect`](crate::level::effects::ParticleEffect) объявляет эффект законченным. У оригинала это слот 4 (`isFinished`) каждого класса: `FlashEffect` гаснет за `LifeTime` (`sub_4EA0B0`: `this+22`), `MeatEffect` кончается, когда время вышло и капли иссякли (`this+184`). Статические классы (огонь, дым, светлячки, кольцо выделения) — `None`: сами они не кончаются.
    #[must_use]
    pub fn life_time(&self) -> Option<f32> {
        match self {
            Self::Fire(_) | Self::Smoke(_) | Self::Fly(_) | Self::Selection(_) => None,
            Self::Sparkle(system) => Some(system.duration),
            Self::SmokeRing(system) => Some(system.life_time),
            Self::WaveSpot(system) => Some(system.life_time),
            Self::UpsizingSpot(system) => Some(system.life_time),
            Self::Flash(system) => Some(system.life_time),
            Self::DirectSparkles(system) => Some(system.life_time),
            Self::ShootSmoke(system) => Some(system.life_time),
            // Жизнь капли — колонка `LifeTime`, жизнь эффекта — самый длинный путь куска; кончается слотом 4 (`is_exhausted`).
            Self::Meat(_) => None,
            // Жизнь ВИЗУАЛА трассера: (dist + Length)/VelFactor (`sub_4DE5C0`, поле +136).
            Self::Line(system) => Some(system.visual_life()),
            // У хвоста НЕТ своей колонки жизни эффекта: его `LifeTime` — жизнь ОТДЕЛЬНОЙ затяжки; эффект кончается слотом 4 («затяжки кончились И полёт окончен», `is_exhausted`), а не по таймеру менеджера.
            Self::Tail(_) => None,
            // У пятна и света тоже НЕТ колонки жизни: оба кончаются слотом 4 («elapsed ≥ полёт», байты +148/+132), а не таймером менеджера.
            Self::ShineSpot(_) | Self::LineDLight(_) => None,
            // Пятно выстрела кончается слотом 4 («последняя точка прилетела»), колонки жизни нет.
            Self::RotateSpot(_) => None,
            // Искры кончаются слотом 4 («elapsed ≥ полёт»), колонки жизни эффекта нет.
            Self::Spangle(_) => None,
            // Блик кончается слотом 4 («elapsed ≥ полёт»), колонки жизни нет.
            Self::LensFlare(_) => None,
            // Пятно декора живёт LifeTime — слот 4 взводится тем же порогом.
            Self::RotateSpot2(system) => Some(system.life_time),
            // Щит-вспышка гаснет за LifeTime (слот 4 — тот же порог).
            Self::Shield(system) => Some(system.life_time),
            // У линии НЕТ колонки жизни эффекта (`PartLifeTime` — жизнь ОТДЕЛЬНОГО шара), эффект кончается слотом 4 по полёту.
            Self::LineBall(_) => None,
            // Летающий цилиндр — LONG_LIVED, конца нет (слот 4 — ноль).
            Self::FlyCylinder(_) => None,
            // Молния живёт LifeTime (слот 4 — тот же порог).
            Self::Lightning(system) => Some(system.life_time),
            // Луч горит LifeTime (слот 4 — тот же порог).
            Self::PlasmaBeam(system) => Some(system.life_time),
            // Взрыв гаснет за LifeTime (слот 4 — тот же порог).
            Self::DirectExplosion(system) => Some(system.life_time),
            // Модель кончается слотом 4 («elapsed ≥ полёт»), колонки жизни нет.
            Self::ModelTracer(_) => None,
            // Декаль с колонкой `LifeTime` кончается, без неё живёт до вытеснения (`dmark` у `hit_small_sparks` вечен).
            Self::Mark(system) => system.life_time,
        }
    }

    /// Особое правило окончания `MeatEffect` — «время вышло И список капель пуст» (`this+184`). Все остальные классы — `false`.
    #[must_use]
    pub fn is_exhausted(&self, now: f32) -> bool {
        match self {
            Self::Meat(system) => system.is_exhausted(now),
            // Слот 4 хвоста — «список затяжек пуст И полёт окончен» (`sub_4A1FD0`).
            Self::Tail(system) => system.is_exhausted(now),
            // Слот 4 пятна/света — байт «elapsed ≥ полёт» (`sub_4A1FC0`/`sub_4E0B20`): пуля прилетела — эффект снят.
            Self::ShineSpot(system) => system.is_exhausted(now),
            Self::LineDLight(system) => system.is_exhausted(now),
            Self::RotateSpot(system) => system.is_exhausted(now),
            Self::Spangle(system) => system.is_exhausted(now),
            Self::LensFlare(system) => system.is_exhausted(now),
            Self::RotateSpot2(system) => system.is_exhausted(now),
            Self::Shield(system) => system.is_exhausted(now),
            Self::LineBall(system) => system.is_exhausted(now),
            Self::Lightning(system) => system.is_exhausted(now),
            Self::PlasmaBeam(system) => system.is_exhausted(now),
            Self::ModelTracer(system) => system.is_exhausted(now),
            _ => false,
        }
    }

    /// `TurnsNum` строки, поле `this[21]` — счётчик, который убавляет тик хода (`sub_4D71D0`, слот 6) и чьё достижение НУЛЯ взводит затухание эффекта.
    ///
    /// `None` у класса или строки без такой колонки вовсе (`FlyEffect` и каждая поставочная строка `HeavySmokeEffect`): такой эффект не гаснет и сам не кончается. `Some(-1)` — поставочное «горит вечно»: уменьшение срабатывает только при ненулевом счётчике, поэтому `-1` уходит от нуля, а не к нему.
    ///
    /// Всё правило окончания и откуда оно считано — [`super::effects::ParticleEffect`](crate::level::effects::ParticleEffect).
    #[must_use]
    pub fn turns_num(&self) -> Option<i32> {
        match self {
            Self::Fire(system) => system.params.turns_num,
            Self::Smoke(system) => system.params.turns_num,
            // Колонки нет ни у кого: строки `FlyEffect` обрываются раньше неё, а кольцо выделения живёт ровно пока длится выбор — его кончает снятие выбора, а не счётчик ходов. То же у всех боевых классов: их жизнь — секунды `LifeTime` (см. [`Self::life_time`]), а не ходы.
            Self::Fly(_)
            | Self::Selection(_)
            | Self::Sparkle(_)
            | Self::SmokeRing(_)
            | Self::WaveSpot(_)
            | Self::UpsizingSpot(_)
            | Self::Flash(_)
            | Self::DirectSparkles(_)
            | Self::ShootSmoke(_)
            | Self::Meat(_)
            | Self::Line(_)
            | Self::Tail(_)
            | Self::ShineSpot(_)
            | Self::LineDLight(_)
            | Self::RotateSpot(_)
            | Self::Spangle(_)
            | Self::LensFlare(_)
            | Self::RotateSpot2(_)
            | Self::Shield(_)
            | Self::LineBall(_)
            | Self::FlyCylinder(_)
            | Self::Lightning(_)
            | Self::PlasmaBeam(_)
            | Self::DirectExplosion(_)
            | Self::ModelTracer(_)
            | Self::Mark(_) => None,
        }
    }

    /// `ReduceTime` строки, поле `this[24]`: сколько эффект гаснет после того, как счётчик ходов вышел. `None`, когда в строке такой колонки нет.
    #[must_use]
    pub fn reduce_time(&self) -> Option<f32> {
        match self {
            Self::Fire(system) => system.params.reduce_time,
            Self::Smoke(system) => system.params.reduce_time,
            Self::Fly(_)
            | Self::Selection(_)
            | Self::Sparkle(_)
            | Self::SmokeRing(_)
            | Self::WaveSpot(_)
            | Self::UpsizingSpot(_)
            | Self::Flash(_)
            | Self::DirectSparkles(_)
            | Self::ShootSmoke(_)
            | Self::Meat(_)
            | Self::Line(_)
            | Self::Tail(_)
            | Self::ShineSpot(_)
            | Self::LineDLight(_)
            | Self::RotateSpot(_)
            | Self::Spangle(_)
            | Self::LensFlare(_)
            | Self::RotateSpot2(_)
            | Self::Shield(_)
            | Self::LineBall(_)
            | Self::FlyCylinder(_)
            | Self::Lightning(_)
            | Self::PlasmaBeam(_)
            | Self::DirectExplosion(_)
            | Self::ModelTracer(_)
            | Self::Mark(_) => None,
        }
    }
}
