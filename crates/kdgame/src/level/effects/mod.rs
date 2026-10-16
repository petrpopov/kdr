//! Событийные визуальные эффекты: менеджер эффектов (`0x4A2490`, `0x49BF30`).
//!
//! # Контракт эффекта — НЕ трейт [`crate::logic::activity::Activity`]
//!
//! `pe_disasm 0x4A24C0 0x4A2560`: тик (слот 1) и признак завершения (слот 4) — РАЗНЫЕ слоты. Тик
//! `MeatEffect` возвращает `1` всегда; сигнал — поле `this+184`, которое владелец читает слотом 4 и
//! только тогда зовёт слот 0 (удаление). Трейт активности («тик сам отвечает, играю ли») копировать
//! нельзя: [`EventEffect`].
//!
//! # Четыре входа оригинала
//!
//! | функция | наше | что играет |
//! |---|---|---|
//! | `0x49BF30` | [`EffectManager::play`] | от точки к точке (трассер, эффект по кости) |
//! | `0x49CE60` | [`EffectManager::play_ground`] | **взрыв и попадание**, z садится на землю |
//! | `0x49EA10` | [`EffectManager::play_at`] | долгоживущий эффект, возвращает [`EffectHandle`] |
//! | `0x4A0270` | [`EffectManager::stop`] | **мгновенное** удаление по ключу, без затухания |
//!
//! Ключ вставки — монотонный счётчик (`mgr+16`): порядок тика = порядок порождения; все слои одной
//! системы получают ОДИН ключ, [`EffectManager::stop`] снимает их разом. Тики: кадровый
//! ([`EffectManager::tick`], слот 1) и походовый ([`EffectManager::turn_tick`], слот 6 `0x4D71D0` =
//! «прошёл ход»); огонь и развёрнутое снаряжение живут в ХОДАХ.
//!
//! # Что рисуется
//!
//! 4 класса из 34 (`FireEffect`, `SmokeEffect`, `HeavySmokeEffect`, `FlyEffect`,
//! [`ParticleSystem::implements_class`]); слой нереализованного класса не порождается (оригинал на
//! ненайденный ключ тоже молчит), системы вроде `hit_huge_g_explosion_fire` из слоёв разных классов
//! видны частично.

use super::effect_table::EffectTable;
use super::particles::{MarkSystem, MeatTrack, ParticleSprite, ParticleSystem};
use crate::logic::grid::{Grid, EDGES};
use crate::logic::hex;
use crate::logic::rng::Lehmer;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[cfg(test)]
mod tests;

/// Имя системы «кровавый след», зашитое в оригинале (`sub_49E780`); одна из двух зашитых строк
/// семейства. Первый слой обязан иметь type id `43` (`MeatEffect`), иначе `sub_49E780` выходит.
pub const FRESH_MEAT: &str = "fresh_meat";

/// Системы `ShootSmokeEffect` (id 26, фонтан) из `3DEffects.txt`: `hit_small_blood`/`hit_medium_blood`/`hit_large_blood` —
/// колонка `hit_effect` патрона через [`PlayRoute::TwoPoint`]; драйвер живой цели играет отдельный [`HIT_BLOOD`].
pub const HIT_LARGE_BLOOD: &str = "hit_large_blood";

/// Фонтан драйвера живой цели: имя зашито в `sub_546F10` (два вызова `sub_49CE60`).
pub const HIT_BLOOD: &str = "hit_blood";

/// Декаль смерти ({ДИЗ} `sub_546CC0`, «большое пятно крови»): стратегия гибели играет её на теле;
/// гейт — ключ `blood` из `unit_inv.txt` ([`crate::logic::unit_inv::UnitInv::blood`]).
pub const HIT_BLOOD_SPOT: &str = "hit_blood_spot";

/// Имя системы «горящая земля», зашитое в оригинале: {ДИЗ} VA `0x69135C`, `push` @ `0x52D1D2` в
/// `sub_52D1A0`; вторая зашитая строка семейства.
pub const GROUND_FLAME: &str = "ground_flame";

/// Система кольца выделения {ДАН}: `small_selection` есть и в `3DEffects.txt`, и в `kdgame.exe`;
/// `medium_selection`/`large_selection` в образе нет — кольцо одно. Кто её в оригинале просит —
/// UNRESOLVED; порт зовёт от выделения (`GameScene::selection_ring_sprites`).
pub const SMALL_SELECTION: &str = "small_selection";

/// Сколько ХОДОВ горит земля после взрыва — {ДИЗ} `0x52E81C`: `sub_52E7A0` кладёт в `+8` литерал `3`.
pub const GROUND_FLAME_TURNS: u32 = 3;

/// Высотный гейт диска огня «относительно семени» — {ДИЗ} `0x55C08B` (`sub_55C020` строит блок
/// параметров предиката `sub_55AB90`): `mov dword ptr [ecx], 0x40400000` = 3.0f (байты `0x40400000`). Клетка принимается,
/// пока `z_to − z_seed < 3.0`; ниже семени огонь стелется без ограничения (сравнение знаковое).
pub const DISC_HEIGHT_OVER_SEED: f32 = 3.0;

/// Гейт «подъём за ОДИН шаг» — {ДИЗ} там же: `mov dword ptr [ecx+4], 0x3FC00000` = 1.5f; ребро
/// принимается, пока `z_to − z_from < 1.5`.
pub const DISC_STEP_RISE: f32 = 1.5;

/// Множитель центроида тройки — {ДИЗ} байты `ab aa aa 3e` @ `0x682108` = 0.33333334f: `sub_52D1A0`
/// считает `(x_A + x_B + x_C) * 0.33333334` (сумма, потом множитель — порядок важен для f32).
pub const CENTROID_THIRD: f32 = 0.333_333_34;

/// Пятый аргумент наземной перегрузки `play` — {ДИЗ} `sub_546EA0`: `mov dword [esp], 0x3FD9999A` =
/// 1.7f (тот же литерал у `sub_547070` лечения). Это z-сдвиг посадочной точки (`[ebp+0x14]`) для
/// кейсов 11 `RotateSpotEffect` (`0x49E09C`+`0x49E0BC`), 27 `LineBallEffect` (`0x49D380`/`0x49D42A`) и
/// 33 `RotateSpotEffect2` (`0x49E1C9`+`0x49E1D4`) switch'а `sub_49CE60`: слой живёт на `grounded.z + 1.7`
/// (`EffectManager::spawn_with_key`). Наблюдаемо станет с реализацией этих классов.
pub const GROUND_PLAY_ARG: f32 = 1.7;

/// Тот же аргумент у смерти техники — {ДИЗ} `sub_5824F0`: `1071225242 = 1.8f` перед `sub_546EA0`;
/// смысл тот же (z-сдвиг кейсов 11/27/33), значение своё.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const VEHICLE_DEATH_PLAY_ARG: f32 = 1.8;

/// z-сдвиг посадочной точки кейса 31 `MarkEffect` — {ДИЗ} `0x49DC63`: декаль на `grounded.z + 0.1`
/// (константа `0x682D40` = 0.1f; аргумент 1.7 кейс 31 не читает).
pub const MARK_GROUND_LIFT: f32 = 0.1;

// Живой список менеджера не ограничен (RB-дерево без лимита; порт-лимит с вытеснением менял
// насыщенные сцены). Предел — ёмкость спрайт-пула (`level/particle_pass.rs`, `EVENT_SPRITE_RESERVE`
// на материал): обрезает СПРАЙТЫ нового эффекта, логическое время попадания/огня от графики не
// зависит.

/// `sub_4CA8F0` — имя пресета из колонки 3 `3DEffects.txt` в type id `1..44`; неизвестное → `0`.
///
/// Колонка 3 — ПРЕСЕТ, не класс: 13 из 44 имён (`BombSparkles`, `ExplosionSmokeRing`,
/// `LensFlareEffect`, `OneUpsizingSpot`, `TwoUpsizingSpot`, `DirectSparkles`, `WaveSpot`,
/// `WaveSpot2`, `GlassDestruct`, `MarkEffect`, `DirectExplosion`, `TracerLineModel`,
/// `TracerParabolaModel`) одноимённого класса не имеют. Порт сравнивает класс строкой; id — где
/// строка не различает (`sub_49E780`: `id == 43`).
#[must_use]
/// Фиксированный состав слоёв систем с пустой колонкой Effect names; пока одно лечение.
fn fixed_layers(system: &str) -> Option<&'static [&'static str]> {
    match system {
        "hit_medikit" => Some(&["RotateSpotEffect2", "MarkEffect"]),
        _ => None,
    }
}

pub fn preset_id(name: &str) -> u32 {
    match name {
        "LineEffect" => 1,
        "GrenadeEffect" => 2,
        "BombSparkles" => 3,
        "SparkleEffect" => 4,
        "SpotEffect" => 5,
        "WaveSpot" => 6,
        "ShineSpotEffect" => 7,
        "SpangleEffect" => 8,
        "TailEffect" => 9,
        "TailParabolaEffect" => 10,
        "RotateSpotEffect" => 11,
        "ExplosionSmokeEffect" => 12,
        "ExplosionSmokeRing" => 13,
        "FireEffect" => 14,
        "SmokeEffect" => 15,
        "HeavySmokeEffect" => 16,
        "LensFlareEffect" => 17,
        "OneUpsizingSpot" => 18,
        "TwoUpsizingSpot" => 19,
        "DirectSparkles" => 20,
        "HaloEffect" => 21,
        "SimpleHaloEffect" => 22,
        "BlinkingHaloEffect" => 23,
        "SelectionEffect" => 24,
        "LineDLightEffect" => 25,
        "ShootSmokeEffect" => 26,
        "LineBallEffect" => 27,
        "TailCircleEffect" => 28,
        "FlashEffect" => 29,
        "GlassDestruct" => 30,
        "MarkEffect" => 31,
        "MultiTexFlashEffect" => 32,
        "RotateSpotEffect2" => 33,
        "FlyEffect" => 34,
        "DirectExplosion" => 35,
        "PlasmaBeamEffect" => 36,
        "LightningEffect" => 37,
        "TracerLineModel" => 38,
        "TracerParabolaModel" => 39,
        "ShieldEffect" => 40,
        "ModelDestructEffect" => 41,
        "WaveSpot2" => 42,
        "MeatEffect" => 43,
        "FlyCylinderEffect" => 44,
        _ => 0,
    }
}

/// Играется ли колонка — {ДИЗ} `sub_5BA3B0`: пустое имя или `"-"` — не играть. Прочерк штатен в `Scripts/Logic/*.txt`.
#[must_use]
pub fn playable(name: &str) -> bool {
    !name.is_empty() && name != "-"
}

/// ≙ ответ `sub_49F010` без порождения слоёв: абсолютное время прилёта; скорость полётного слоя —
/// из ячейки параметров класса (`LineEffect`: колонка 3 = `VelFactor`). Прилёт урона —
/// `dist/VelFactor` (голова штриха), жизнь ВИЗУАЛА — `(dist + Length)/VelFactor`
/// (`LineSystem::visual_life`, `sub_4DE5C0` поле +136). Нереализованные полётные классы
/// (7/8/9/10/11/17/25/27/28/38/39) вклада не дают.
fn shot_flight_time(
    table: &EffectTable,
    name: &str,
    from: [f32; 3],
    to: [f32; 3],
    now: f32,
) -> f32 {
    if !playable(name) {
        return 0.0;
    }
    let defs = table.effects(name);
    if defs.is_empty() {
        // Нет ключа — тихий выход: нет системы, нет и полёта.
        return 0.0;
    }
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    let dz = to[2] - from[2];
    let distance = (dx * dx + dy * dy + dz * dz).sqrt();
    let mut answer = 0.0;
    for def in defs {
        let id = preset_id(&def.class);
        if id == 36 || id == 37 {
            // `PlasmaBeamEffect`/`LightningEffect`: ветка с нулём ПЕРЕЗАПИСЫВАЕТ накопленный ответ.
            answer = 0.0;
            continue;
        }
        if !PlayRoute::Shot.allows(id) {
            // Нет кейса в switch перегрузки: слой ответа не касается.
            continue;
        }
        let velocity = match id {
            // `LineEffect`: скорость — колонка 3 (`sub_49F010` case 1, `[v131+1]`).
            1 => def.param(3),
            // `TailEffect`: колонка 2 (case 9: `sqrt(dist²)/v130 + eps`; eps-глобал `dword_70D960` не переносится, как и у case 1).
            9 => def.param(2),
            // `ShineSpotEffect`: колонка 1 (case 7: `sqrt(dist²)/дескриптор+32`).
            7 => def.param(1),
            // `LineDLightEffect`: колонка 4 (case 0x19: `sqrt(dist²)/карта[25][2]`, `VelFactor` за Radius/R/G/B).
            25 => def.param(4),
            // `RotateSpotEffect`: колонка 4 (case 0xB: `sqrt(dist²)/пак[12]`, параметры с +28).
            11 => def.param(4),
            // `SpangleEffect`: колонка 1 (case 8: `sqrt(dist²)/пак[32]`).
            8 => def.param(1),
            // `LensFlareEffect`: колонка 2 (case 0x11: `sqrt(dist²)/пак[36]`, за Size/Distance).
            17 => def.param(2),
            // `TailCircleEffect`: колонка 2 (case 0x1C: общий с case 9 ctor `sub_4E4A10`).
            28 => def.param(2),
            // `TailParabolaEffect`: колонка 2 (case 0xA: общий с case 9/28 ctor `sub_4E4A10`).
            10 => def.param(2),
            // `TracerLineModel`/`TracerParabolaModel`: колонка 0 (case 0x26/0x27, первый параметр за парой skel/skin).
            38 | 39 => def.param(0),
            // `LineBallEffect`: колонка 3 (case 0x1B: `sqrt(dist²)/VelFactor + eps`, ctor-делитель пак+28).
            27 => def.param(3),
            _ => None,
        };
        answer = match velocity.filter(|velocity| *velocity > 0.0) {
            Some(velocity) => now + distance / velocity,
            None => 0.0,
        };
    }
    answer
}

// У оригинала СЕМЬ фабрик-перегрузок `play`, у каждой свой набор type id: слой с id вне набора
// вызванной перегрузки молча не порождается (`sub_49BF30` п.1).

/// Наборы type id фабрик-перегрузок со switch'ей {ДИЗ}; `SHOT` и `GROUND` по jump-таблицам
/// побайтово:
///
/// * `SHOT` ≙ таблица `0x4A020C`/индексы `0x4A0248` switch'а `sub_49F010` (id 1..40, default —
///   выход);
/// * `GROUND` ≙ таблица `0x49E700`/индексы `0x49E750` switch'а `sub_49CE60`.
///
/// Слой из набора, но не реализованный классом порта — долг; запрещённый набором пропускается
/// молча, как у оригинала.
pub struct OverloadIds;

impl OverloadIds {
    /// `sub_49F010` — `play → float` (длительность полёта): попадание (`sub_5BA3B0` через
    /// `sub_5474F0`/`sub_547520`) и трассер (`sub_5BA690`). В наборе нет вспышек (29/32), искр (20),
    /// огня с дымом (14/15): попадание по неживому их не рисует; трассер жив (id 1, 38, 39).
    pub const SHOT: [u32; 14] = [1, 7, 8, 9, 10, 11, 17, 25, 27, 28, 36, 37, 38, 39];

    /// `sub_49CE60` через тханк `sub_546EA0` — «посадка на землю»: взрыв гранаты (`sub_5BE9C0`), смерть
    /// техники (`sub_5824F0`). Порождает вспышки (29/32), искры (3/4/20), огонь с дымом (14/15).
    pub const GROUND: [u32; 19] = [
        2, 3, 4, 6, 11, 12, 13, 14, 15, 20, 26, 27, 28, 29, 31, 32, 33, 35, 40,
    ];

    /// `sub_49BF30` — двухточечная `play(name, from, to)`: эффект ПО КОСТИ живой цели (`sub_546DD0` ←
    /// `sub_5BA440`). У порта вызова нет, набор для полноты.
    pub const TWO_POINT: [u32; 8] = [6, 18, 19, 20, 26, 28, 31, 42];

    /// `sub_49EA10` через тханк `sub_546DA0` — долгоживущий эффект с handle: куст `0x52` (огонь/взрывы земли).
    pub const LONG_LIVED: [u32; 5] = [14, 23, 24, 33, 44];

    /// `sub_4A0790` — фабрика разрушения объекта. Набор: тот же, что у «посадки на землю», минус
    /// 11/26/27/33, плюс 30 (`GlassDestruct`, единственный слой `wood_destruct`) и 41
    /// (`ModelDestructEffect`, три слоя `model_destruct`).
    pub const DESTRUCT: [u32; 17] = [
        2, 3, 4, 6, 12, 13, 14, 15, 20, 28, 29, 30, 31, 32, 35, 40, 41,
    ];
}

/// Какой перегрузке `play` оригинала соответствует вызов порта; решает, какие слои порождаются.
/// `FreshMeat` особая: у `sub_49E780` switch'а нет, она играет первый слой и требует id 43, поэтому
/// фильтр набора к ней неприменим.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayRoute {
    /// `sub_49F010` — попадание и трассер ([`OverloadIds::SHOT`]).
    Shot,
    /// `sub_49CE60` — «посадка на землю»: взрыв и смерть техники ([`OverloadIds::GROUND`]).
    Ground,
    /// `sub_4A0790` — разрушение объекта уровня ([`OverloadIds::DESTRUCT`]).
    Destruct,
    /// `sub_49BF30` — эффект по кости ([`OverloadIds::TWO_POINT`]).
    TwoPoint,
    /// `sub_49EA10` — долгоживущий ([`OverloadIds::LONG_LIVED`]).
    LongLived,
    /// `sub_49E780` — свежее мясо: первый слой системы обязан быть `MeatEffect` (43).
    FreshMeat,
}

impl PlayRoute {
    /// Порождается ли слой с этим type id из этой перегрузки. «Молча нет» — как у оригинала.
    #[must_use]
    pub fn allows(self, id: u32) -> bool {
        match self {
            Self::Shot => OverloadIds::SHOT.contains(&id),
            Self::Ground => OverloadIds::GROUND.contains(&id),
            Self::Destruct => OverloadIds::DESTRUCT.contains(&id),
            Self::TwoPoint => OverloadIds::TWO_POINT.contains(&id),
            Self::LongLived => OverloadIds::LONG_LIVED.contains(&id),
            // sub_49E780: `if (preset_id(первый слой) != 43) return;` -- один id, без набора.
            Self::FreshMeat => id == 43,
        }
    }
}

/// Один живой эффект: три слота из одиннадцати, которые у порта есть чем занять (слоты 5–9 базового
/// `BaseEffect` пусты или константны, кроме слота 6 = [`Self::turn_passed`]).
pub trait EventEffect {
    /// Слот 1 (`0x4D71E0` у `FireEffect`) — подвинуть эффект к абсолютному времени уровня; возврат
    /// оригинала (`1` у `MeatEffect`) владелец не читает.
    fn tick(&mut self, now: f32);

    /// Слот 4 (`0x4E75D0` у `FireEffect`: `return *(this + 152)`) — закончил ли; владелец удаляет эффект
    /// ТОЛЬКО по этому ответу.
    fn is_finished(&self) -> bool;

    /// Слот 6 (`0x4D71D0`) — прошёл ход: `r = this[21]; if (r != 0) this[21] = --r`. `TurnsNum == -1`
    /// до нуля не доходит: такой эффект гасит только [`EffectManager::stop`].
    fn turn_passed(&mut self);

    fn sprites(&self, now: f32) -> Vec<ParticleSprite>;

    /// Имя материала из колонки 4 `3DEffects.txt`; по нему рендер выбирает пайплайн.
    fn material(&self) -> &str;

    /// Летящая 3D-модель эффекта на кадр (модель-трассер, слот 2 `sub_4DEE10`); по умолчанию `None`.
    fn model_draw(&self, _now: f32) -> Option<crate::level::particles::ModelTracerDraw> {
        None
    }

    /// Слой — модель-трассер (рисует модель, а не спрайты); тестовый шов эталонных кадров.
    #[cfg(any(test, feature = "internals"))]
    fn is_model(&self) -> bool {
        false
    }

    /// Концы двухточечной системы (`from`, `to`) — тестовый шов «куда смотрит трассер»; по умолчанию `None`.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    fn two_point_ends(&self) -> Option<([f32; 3], [f32; 3])> {
        None
    }
}

/// Событийный эффект поверх одной из четырёх партикль-систем порта.
///
/// Конец жизни — по `sub_4D71E0` (`FireEffect`), так же `sub_4D4AA0` (`SmokeEffect`):
///
/// ```text
/// if (this[21] == 0)                          // TurnsNum исчерпан
///     if (!this+88) { this+88 = 1; this[23] = time; }   // взвести гашение, запомнить момент
/// if (this+88 && time - this[23] > this[24])   // ReduceTime вышел
///     this+152 = 1;                            // <- слот 4 вернёт true
/// ...
/// if (this+88 && this[24] > elapsed)           // пока гаснет —
///     цвет *= 1 - elapsed / this[24];          // множитель на ВСЕ четыре канала
/// ```
///
/// Гипотеза (чтение псевдокода). Данные: `TurnsNum=-1` у `small_flame`/`ground_flame` (вечно),
/// `TurnsNum=0` у `hit_*_explosion_fire` (гаснут за `ReduceTime`). Класс без
/// `TurnsNum`/`ReduceTime` (`HeavySmokeEffect`, `FlyEffect`, короткая строка) получает `turns =
/// None` и сам не кончается; снимает его только [`EffectManager::stop`].
pub struct ParticleEffect {
    system: ParticleSystem,
    material: String,
    /// `this[21]`; `None` — колонки в строке нет.
    turns: Option<i32>,
    reduce_time: f32,
    /// `this[23]` с байтом `this+88`: `Some(момент)` = гашение взведено.
    fade_started: Option<f32>,
    finished: bool,
    born: f32,
    /// Колонка `LifeTime` разового эффекта ([`ParticleSystem::life_time`]); по её исчерпании слот 4
    /// объявляет конец. `None` — не кончается сам.
    life_time: Option<f32>,
}

impl ParticleEffect {
    /// Строит эффект из собранной системы; `turns`/`reduce_time`/`life_time` — из той же строки таблицы,
    /// `born` — часы менеджера на момент спавна.
    #[must_use]
    pub fn new(system: ParticleSystem, material: String, born: f32) -> Self {
        let turns = system.turns_num();
        let reduce_time = system.reduce_time().unwrap_or(0.0);
        let life_time = system.life_time();
        Self {
            system,
            material,
            turns,
            reduce_time,
            fade_started: None,
            finished: false,
            born,
            life_time,
        }
    }

    /// Множитель яркости гашения: `1 - elapsed/ReduceTime`, пока `ReduceTime > elapsed`, иначе `1.0` —
    /// ветвление оригинала (за пределами `ReduceTime` эффект уже помечен законченным).
    fn fade_factor(&self, now: f32) -> f32 {
        let Some(start) = self.fade_started else {
            return 1.0;
        };
        let elapsed = now - start;
        if self.reduce_time > elapsed {
            1.0 - elapsed / self.reduce_time
        } else {
            1.0
        }
    }
}

impl EventEffect for ParticleEffect {
    fn tick(&mut self, now: f32) {
        if self.turns == Some(0) && self.fade_started.is_none() {
            self.fade_started = Some(now);
        }
        if let Some(start) = self.fade_started {
            if now - start > self.reduce_time {
                self.finished = true;
            }
        }
        // Разовый эффект кончается по своей `LifeTime` (слот 4 `FlashEffect` и соседей: `this+22` ctor'а
        // `sub_4EA0B0`), `MeatEffect` — «время вышло И капли иссякли» (`this+184`).
        if let Some(life) = self.life_time {
            if now - self.born > life {
                self.finished = true;
            }
        }
        // Порядок слота 1 оригинала: СНАЧАЛА тело тика (эмиссия и смертный проход), ПОТОМ флаг конца:
        // `MeatEffect`/`TailEffect` оценивают `is_exhausted` по списку ПОСЛЕ чистки (`sub_4F0930`/`sub_4E5EC0`:
        // байт +184/+192 ставится в конце тела).
        self.system.update(now);
        if self.system.is_exhausted(now) {
            self.finished = true;
        }
    }

    fn is_finished(&self) -> bool {
        self.finished
    }

    fn turn_passed(&mut self) {
        if let Some(turns) = self.turns.as_mut() {
            if *turns != 0 {
                *turns -= 1;
            }
        }
    }

    fn sprites(&self, now: f32) -> Vec<ParticleSprite> {
        let factor = self.fade_factor(now);
        let mut sprites = self.system.sprites(now);
        if factor < 1.0 {
            for sprite in &mut sprites {
                for channel in &mut sprite.color {
                    *channel *= factor;
                }
            }
        }
        sprites
    }

    fn material(&self) -> &str {
        &self.material
    }

    fn model_draw(&self, now: f32) -> Option<crate::level::particles::ModelTracerDraw> {
        self.system.model_draw(now)
    }

    #[cfg(any(test, feature = "internals"))]
    fn is_model(&self) -> bool {
        matches!(self.system, ParticleSystem::ModelTracer(_))
    }

    fn two_point_ends(&self) -> Option<([f32; 3], [f32; 3])> {
        self.system.two_point_ends()
    }
}

/// Ключ вставки в живой список — `mgr+16`, монотонный счётчик. Все слои ОДНОЙ системы получают один
/// ключ, поэтому [`EffectManager::stop`] снимает систему целиком (`equal_range` в `sub_4A0270`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectHandle(u64);

impl EffectHandle {
    /// Числовой ключ эффекта: им же называется его зацикленный звук.
    #[must_use]
    pub fn key(self) -> u64 {
        self.0
    }
}

struct LiveEffect {
    handle: EffectHandle,
    /// Имя системы (`System Name`) — для диагностики и тестов; оригинал его не хранит.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    system: String,
    effect: Box<dyn EventEffect>,
}

/// Владелец живых эффектов (`0x4A2490` и соседи). RTTI-скан менеджера не видит: ни `sub_49BF30`, ни
/// `sub_4A2490` нет ни в одной таблице `_vtables/` — невиртуальный класс (как `ParadiseExpMan`).
/// Живой список оригинала — RB-дерево с монотонным ключом; здесь `Vec` в порядке порождения (тот же
/// порядок обхода, списки — десятки элементов).
#[derive(Default)]
pub struct EffectManager {
    live: Vec<LiveEffect>,
    next_key: u64,
    /// Множитель качества эффектов (`sub_49B820`, `+24`), тот же, что у статических партиклей уровня.
    density: f32,
    /// Источник семян генераторов частиц. Оригинал зовёт общий `rand()`, чей поток зависит от всей
    /// истории игры; здесь свой счётчик — капчуры и тесты повторяемы.
    seed: u32,
    /// Отдельный счётчик жребия кадров много-кадровых декалей ([`MarkSystem::frame_material`]). Не общий
    /// `seed` нарочно: шаг по нему сдвигал бы семена всех последующих слоёв, меняя случайность взрывов.
    frame_seed: u32,
    /// Пути кусков для ближайшего `MeatEffect` ([`Self::play_fresh_meat`] кладёт, фабрика слоя забирает).
    pending_meat_tracks: Vec<MeatTrack>,
    /// Горящая земля: по клину на RiskSite (`sub_52E7A0`), см. [`GroundFire`].
    ground_fires: Vec<GroundFire>,
    /// Поле горящей земли ≙ `cell+0x2C` оригинала (`sub_52E7A0` пишет туда указатель RiskSite трёх клеток
    /// клина; `sub_526480` при смерти сайта обнуляет все три). У оригинала поле на клетке глобальной
    /// таблицы `sub_55C340`; гекс-таблица порта (`SealedGrid`) иммутабельна, поэтому карта «клетка → ключ
    /// эффекта» живёт рядом с сайтами (`FireMan` ≙ `RiskAreaImp`, синглтон `sub_52BBF0`).
    fire_by_cell: BTreeMap<usize, EffectHandle>,
    /// Геометрия уровня, на которую ложатся декали `MarkEffect` ({ДИЗ sub_424360}); `None` — декаль остаётся плоским квадом на земле.
    decal_geometry: Option<std::sync::Arc<crate::logic::world_trace::WorldTrace>>,
}

/// Клин горящей земли ≙ `AIUtilsDetail::RiskSiteImp` ({ДИЗ} `sub_52E7A0`: `operator new(0x1C)`, vtable `0x691344`).
pub struct GroundFire {
    /// Ключ эффекта `ground_flame` в центроиде тройки — RiskSiteImp+0xC ({ДИЗ} `sub_52D1A0` →
    /// `sub_546DA0`); смерть сайта снимает мгновенно (`sub_526480` → `sub_546470` → `sub_4A0270`).
    handle: EffectHandle,
    /// Центроид клина, где играет эффект: нужен записи в сейв (на загрузке эффект заводится заново).
    at: [f32; 3],
    /// Сколько ХОДОВ осталось — RiskSiteImp+8, литерал `3` ({ДИЗ} `0x52E81C`).
    turns: u32,
    /// Клетки клина `[A, B, центр]` — RiskSiteImp+0x10..+0x18; каждая держит `cell+0x2C = сайт`,
    /// смерть сайта чистит все три ({ДИЗ} `sub_526480`).
    cells: [usize; 3],
    /// Урон за пятый шаг — RiskSiteImp+4 (float). `sub_52E7A0` (`movss [esi+4], xmm0` из `[ebp+0xC]`)
    /// кладёт СЫРУЮ сумму flame-пары блока параметров взрыва (`sub_430BD0`, `a3+28+8i+4`, без
    /// затухания); читает слот 1 (`sub_516700`: `fld dword ptr [ecx+4]`), `sub_584A50` тратит как урон типа 6.
    amount: f32,
}

impl EffectManager {
    /// `system.video.effects_quality`, тот же вход, что у статических партиклей.
    #[must_use]
    pub fn new(density: f32) -> Self {
        Self {
            live: Vec::new(),
            next_key: 1,
            density,
            seed: 0x9E37_79B9,
            frame_seed: 0x1234_5678,
            pending_meat_tracks: Vec::new(),
            ground_fires: Vec::new(),
            fire_by_cell: BTreeMap::new(),
            decal_geometry: None,
        }
    }

    /// Снимает геометрию проекции: новые декали снова рисуются плоским квадом на земле (сравнение «до/после» в капчурах).
    pub fn clear_decal_geometry(&mut self) {
        self.decal_geometry = None;
    }

    /// Та же геометрия для других проекторов (тени персонажей); `None`, если её сняли ([`Self::clear_decal_geometry`]).
    #[must_use]
    pub fn decal_geometry(&self) -> Option<std::sync::Arc<crate::logic::world_trace::WorldTrace>> {
        self.decal_geometry.clone()
    }

    /// Геометрия, на которую проецируются декали событийных эффектов (ставит загрузка уровня).
    pub fn set_decal_geometry(
        &mut self,
        geometry: std::sync::Arc<crate::logic::world_trace::WorldTrace>,
    ) {
        self.decal_geometry = Some(geometry);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.live.len()
    }

    #[must_use]
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// Имена живых систем в порядке порождения — шов для тестов и диагностики.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn live_systems(&self) -> Vec<&str> {
        self.live.iter().map(|live| live.system.as_str()).collect()
    }

    /// Выгрузка уровня: очищает оба механизма вместе с пер-клеточным полем.
    #[cfg(any(test, feature = "internals"))]
    pub fn clear(&mut self) {
        self.live.clear();
        self.ground_fires.clear();
        self.fire_by_cell.clear();
    }

    /// Тестовый шов: оставить только слои моделей-трассеров ([`EventEffect::is_model`]), прочие эффекты погасить.
    #[cfg(any(test, feature = "internals"))]
    pub fn retain_models(&mut self) {
        self.live.retain(|live| live.effect.is_model());
        self.ground_fires.clear();
        self.fire_by_cell.clear();
    }

    /// `sub_49BF30` — `play(name, from[3], to[3])`: породить все слои системы между двумя точками.
    /// Нет ключа — тихий выход (в `3DEffects.txt` нет `spc_camera`, хотя на неё ссылается
    /// `equipment.txt`: у развёрнутой камеры визуала нет и у оригинала).
    ///
    /// Двухточечные классы строятся по паре: `LineEffect` — обе точки,
    /// `DirectSparkles`/`ShootSmokeEffect` — нормализованная разность (`sub_49CE60` case 20),
    /// остальные — `from`. Маршрут — [`PlayRoute::Shot`] ([`OverloadIds::SHOT`]), не
    /// [`PlayRoute::TwoPoint`]: вызывающие — трассер ([`Self::play_shot`] ≙ `sub_5BA690`) и
    /// `GameScene::play_hit_effect`, у оригинала через `sub_49F010` с набором SHOT. Эффект
    /// патрона по кости — [`Self::play_two_point`].
    pub fn play(
        &mut self,
        table: &EffectTable,
        name: &str,
        from: [f32; 3],
        to: [f32; 3],
        now: f32,
    ) -> Option<EffectHandle> {
        self.spawn(PlayRoute::Shot, table, name, from, to, now)
    }

    /// ≙ `sub_49F010` в месте приёма `sub_5BA230` (`0x5BA33D` слот 3, `0x5BA33F fstp [edi+0x4C]`):
    /// сыграть трассер и вернуть абсолютное время прилёта пули (оригинал кладёт в `+0x4C`, читает
    /// насос `sub_5BA6B0`).
    ///
    /// * слой из «полётного» набора (`SHOT` без 36/37): `now + distance3d / velocity`;
    /// * id 36/37 (`PlasmaBeamEffect`/`LightningEffect`): вклад 0 И перезапись накопленного ответа;
    /// * нет системы — 0; побеждает ПОСЛЕДНИЙ полётный слой, не максимум;
    /// * класс не реализован (или скорость не прочитана) — вклад 0, «мгновенно».
    ///
    /// Слои порождает [`Self::play`]: «что нарисовано» и «сколько летит» не расходятся.
    pub fn play_shot(
        &mut self,
        table: &EffectTable,
        name: &str,
        from: [f32; 3],
        to: [f32; 3],
        now: f32,
    ) -> f32 {
        let arrival = shot_flight_time(table, name, from, to, now);
        self.play(table, name, from, to, now);
        arrival
    }

    /// ≙ `sub_49BF30` — двухточечная `play(name, from, to)`: эффект патрона ПО КОСТИ живой цели
    /// (`sub_546DD0` ← `sub_5BA440`). Через выстрельный [`PlayRoute::Shot`] (набор `sub_49F010`)
    /// фонтанов (26) и декалей (31) нет: кровь не рисовалась. Набор `sub_49BF30` —
    /// [`OverloadIds::TWO_POINT`] `{6, 18, 19, 20, 26, 28, 31, 42}`: `hit_*_blood` (26) и декали
    /// (31) порождаются, трассеры (1) нет. Точки не сажаются на землю (закон `sub_49CE60`): `from`
    /// — точка попадания, `to` — позиция жертвы.
    pub fn play_two_point(
        &mut self,
        table: &EffectTable,
        name: &str,
        from: [f32; 3],
        to: [f32; 3],
        now: f32,
    ) -> Option<EffectHandle> {
        self.spawn(PlayRoute::TwoPoint, table, name, from, to, now)
    }

    /// Тестовый шов: концы живых двухточечных систем (`LineEffect`) в порядке порождения; прочие классы не попадают.
    #[must_use]
    #[cfg(test)]
    pub fn debug_line_ends(&self) -> Vec<([f32; 3], [f32; 3])> {
        self.live
            .iter()
            .filter_map(|live| live.effect.two_point_ends())
            .collect()
    }

    /// `sub_49CE60` (перегрузка `play` с посадкой на землю) через тханк `sub_546EA0` — взрыв и
    /// попадание.
    ///
    /// {ДИЗ} `sub_546EA0` (`ret 0xC`): `call 0x40E580` (высота земли) → `fstp [ebp-4]`: `z`
    /// ЗАМЕНЯЕТСЯ, эффект садится на землю; затем `mov dword [esp], 0x3FD9999A` = `1.7f`
    /// ([`GROUND_PLAY_ARG`], z-сдвиг посадочной точки кейсов 11/27/33 `0x49CE60`). Взрыв в исходной
    /// точке удара — расхождение. Маршрут [`PlayRoute::Ground`] ([`OverloadIds::GROUND`])
    /// единственный порождает вспышки (29/32), искры (3/4/20) и огонь с дымом (14/15); z-сдвиги
    /// слоёв (+0.2 у `GrenadeEffect`, +0.8 у `ExplosionSmokeEffect` на сырой точке;
    /// +[`GROUND_PLAY_ARG`] у 11/27/33 и +0.1 у `MarkEffect` на посадочной) — при спавне.
    ///
    /// `to` — вторая точка `sub_49CE60` ({ДИЗ} кейс 20 `0x49D533`: направление `DirectSparkles` =
    /// `normalize(to − from)`); у поставляемых вызывающих вырождено (лечение `0x547070` передаёт
    /// pos как `to` и `from`; у гранаты `0x5BE9C0` `to` — поле +0x10 гранатного менеджера, смысл не
    /// установлен), поэтому передают `at`.
    pub fn play_ground(
        &mut self,
        table: &EffectTable,
        name: &str,
        at: [f32; 3],
        to: [f32; 3],
        ground_z: f32,
        now: f32,
    ) -> Option<EffectHandle> {
        let grounded = [at[0], at[1], ground_z];
        self.spawn(PlayRoute::Ground, table, name, grounded, to, now)
    }

    /// `sub_4A0790` — визуал разрушения объекта. От «посадки на землю» отличается:
    ///
    /// * маршрут [`PlayRoute::Destruct`] ([`OverloadIds::DESTRUCT`]: switch `sub_4A0790` + id 30
    ///   `GlassDestruct` + id 41 `ModelDestructEffect`): спрайтовые слои `model_destruct`
    ///   (`SparkleEffect`/`ExplosionSmokeEffect`/`DirectSparkles`/ `GrenadeEffect`);
    /// * точка НЕ приземляется: ЦЕНТР AABB разрушаемой части, z-сдвиги кейсов 2/12
    ///   (`Self::spawn_with_key`) не применяются.
    ///
    /// `ModelDestructEffect` (41, обломки-модели) не рисуется (слой не порождается, как у оригинала
    /// на нереализованную перегрузку); обломки — `GameScene::destroy_object` (`items/*.skin`).
    pub fn play_destruct(
        &mut self,
        table: &EffectTable,
        name: &str,
        at: [f32; 3],
        now: f32,
    ) -> Option<EffectHandle> {
        self.spawn(PlayRoute::Destruct, table, name, at, at, now)
    }

    /// `sub_49EA10` через тханк `sub_546DA0` — долгоживущий эффект с выключателем (набор `sub_49EA10`). Ключ возвращается
    /// ВСЕГДА, даже без слоёв: в оригинале это счётчик `++mgr[16]`, а `stop` на пустой ключ ничего не находит.
    /// Маршрут [`PlayRoute::LongLived`] ([`OverloadIds::LONG_LIVED`]); горящая земля (`FireEffect`, id 14) входит,
    /// `fresh_meat` нет (свой путь `sub_49E780`, [`Self::play_fresh_meat`]).
    pub fn play_at(
        &mut self,
        table: &EffectTable,
        name: &str,
        at: [f32; 3],
        now: f32,
    ) -> EffectHandle {
        let key = EffectHandle(self.next_key);
        self.next_key += 1;
        self.spawn_with_key(PlayRoute::LongLived, table, name, at, at, now, key);
        key
    }

    /// Точки прицела пятнадцати кусков `MeatEffect`: от жертвы `to` вдоль `(to - from)`, каждая ось умножена на `rand01`, вектор перенормирован, длина `(rand01 + 0.5) * 6.0` {ДИЗ 0x4EFBC0: `sub_4FAB30` ×3 на направление, ещё один на длину; `a7 = 6.0f`}. Нулевая разность (у оригинала деление на ноль) даёт луч вверх.
    pub fn meat_aims(&mut self, from: [f32; 3], to: [f32; 3]) -> Vec<[f32; 3]> {
        const PIECES: usize = 15;
        const REACH: f32 = 6.0;
        let mut delta = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let length = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
        if length > 1e-6 {
            for axis in &mut delta {
                *axis /= length;
            }
        } else {
            delta = [0.0, 0.0, 1.0];
        }
        let mut rand01 = || {
            self.seed = self
                .seed
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            (self.seed >> 17) as f32 * 0.000_030_517_578
        };
        (0..PIECES)
            .map(|_| {
                let mut dir = [
                    delta[0] * rand01(),
                    delta[1] * rand01(),
                    delta[2] * rand01(),
                ];
                let norm = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
                if norm > 1e-9 {
                    for axis in &mut dir {
                        *axis /= norm;
                    }
                } else {
                    dir = [0.0, 0.0, 1.0];
                }
                let reach = (rand01() + 0.5) * REACH;
                [
                    dir[0].mul_add(reach, to[0]),
                    dir[1].mul_add(reach, to[1]),
                    dir[2].mul_add(reach, to[2]),
                ]
            })
            .collect()
    }

    /// `sub_49E780` — летящие куски с кровавым следом. Имя зашито ([`FRESH_MEAT`]); перегрузок и наборов id нет:
    /// берётся ПЕРВЫЙ слой системы, он обязан иметь type id 43 (`MeatEffect`), иначе тихий выход.
    /// Вызов двухточечный (`sub_584C60` слот 0 → `sub_547130` → `sub_49E780`): `from` — начало луча выстрела (`driver+20`), `to` — жертва с `z = земля + 1.0` (строит вызывающий).
    /// `tracks` — пути кусков, посчитанные сценой от точек [`Self::meat_aims`].
    pub fn play_fresh_meat(
        &mut self,
        table: &EffectTable,
        from: [f32; 3],
        to: [f32; 3],
        tracks: Vec<MeatTrack>,
        now: f32,
    ) -> Option<EffectHandle> {
        let key = EffectHandle(self.next_key);
        self.next_key += 1;
        self.pending_meat_tracks = tracks;
        let played =
            self.spawn_with_key(PlayRoute::FreshMeat, table, FRESH_MEAT, from, to, now, key);
        self.pending_meat_tracks.clear();
        played.then_some(key)
    }

    /// `sub_4A0270` — мгновенное удаление по ключу без затухания: `equal_range` → `vtable[0](1)` =
    /// `delete this` → `erase` → `deallocate(node, 0x18)`.
    pub fn stop(&mut self, handle: EffectHandle) {
        self.live.retain(|live| live.handle != handle);
    }

    /// `0x4A2490` — кадровый тик, два прохода как в дизассемблере:
    ///
    /// ```text
    /// проход 1: слот 1 (tick) каждому живому эффекту, в порядке ключа
    /// проход 2: слот 4 (isFinished) -> true -> слот 0 с флагом 1 (delete this) и erase узла
    /// ```
    ///
    /// Проходы разделять обязательно: закончившийся на этом тике эффект всё равно получает свой
    /// тик.
    pub fn tick(&mut self, now: f32) {
        for live in &mut self.live {
            live.effect.tick(now);
        }
        self.live.retain(|live| !live.effect.is_finished());
    }

    /// Походовый тик живых эффектов: слот 6 (`0x4D71D0`) каждому. Висит на конце хода стороны. Горящую землю НЕ трогает: её счётчик снимает [`Self::risk_site_tick`] на другом событии.
    pub fn turn_tick(&mut self) {
        for live in &mut self.live {
            live.effect.turn_passed();
        }
    }

    /// Тик клиньев горящей земли ≙ слот 4 `RiskSiteImp` (`sub_529760`: `--count < 0`, {ДИЗ 0x529760}) в обходе `RiskAreaImp` `sub_5302E0`, который берёт ТОЛЬКО событие `{4, 0}` — начало хода игрока ({ДИЗ 0x5302E0}: `*a4 == 4 && a4[1] == 0`; тот же формат `{сторона, фаза}`, что у `sub_557510`).
    /// Счётчик стартует с `3` и умирает на четвёртом тике (-1); умершие сайты гаснут [`Self::stop`] без затухания, поле трёх клеток чистится (`Self::extinguish` ≙ слот 0 `sub_526480`).
    pub fn risk_site_tick(&mut self) {
        let mut expired = Vec::new();
        for fire in &mut self.ground_fires {
            if fire.turns == 0 {
                expired.push(fire.handle);
            } else {
                fire.turns -= 1;
            }
        }
        for handle in expired {
            self.extinguish(handle);
        }
    }

    /// Урон, который ждёт тело на этой клетке, — чтение `cell+0x2C` ≙ {ДИЗ} `sub_5BF2B0`
    /// (`v37 = *(cell_table + 56*idx + 0x2C); if (v37) …`). `None` — не горит; `Some(amount)` — урон
    /// каждого 5-го шага сквозь огонь ([`GroundFire`]).
    #[must_use]
    pub fn fire_amount_at(&self, cell: usize) -> Option<f32> {
        let handle = *self.fire_by_cell.get(&cell)?;
        self.ground_fires
            .iter()
            .find(|fire| fire.handle == handle)
            .map(|fire| fire.amount)
    }

    /// Клетки, горящие сейчас, в порядке заведения (шов для тестов и диагностики).
    #[must_use]
    #[cfg(test)]
    pub fn burning_cells(&self) -> Vec<usize> {
        self.fire_by_cell.keys().copied().collect()
    }

    /// Смерть RiskSite ≙ слот 0 `sub_526480`: снять эффект группы мгновенно (`sub_546470` → `sub_4A0270`)
    /// и обнулить `cell+0x2C` трёх клеток по RiskSiteImp+0x10..+0x18 ([`GroundFire::cells`]).
    fn extinguish(&mut self, handle: EffectHandle) {
        if let Some(fire) = self.ground_fires.iter().find(|f| f.handle == handle) {
            for cell in &fire.cells {
                if self.fire_by_cell.get(cell) == Some(&handle) {
                    self.fire_by_cell.remove(cell);
                }
            }
        }
        self.ground_fires.retain(|fire| fire.handle != handle);
        self.stop(handle);
    }

    /// `FireMan` слот 3 (`sub_52CA00` → `sub_52E7A0` → `sub_52D1A0`): земля загорается после взрыва
    /// с типом урона `flame` и горит [`GROUND_FLAME_TURNS`] ходов. Конвейер:
    ///
    /// 1. семя — `sub_52CA00`: `sub_40E9F0(*a1, a1[1])` + границы `[dword_70FC4C+4]/[+8]`
    ///    ([`Grid::world_to_hex`]); мимо сетки — тихий выход;
    /// 2. диск — `fire_disc`: BFS с предикатом `sub_55AB90` (границы; ребро < 80
    ///    [`hex::edge_passable`]; `z_to − z_seed < ` [`DISC_HEIGHT_OVER_SEED`]; `z_to − z_from < `
    ///    [`DISC_STEP_RISE`]; диск `(x−x0)² + (y−y0)² < radius²`);
    /// 3. клинья — `fire_wedges`: обход готового поля (`sub_528E70`); для свободной клетки 6
    ///    ЦИКЛИЧЕСКИХ пар соседей `(i, i+1 mod 6)`, годна пара из двух свободных клеток диска → `{A,
    ///   B, center}`;
    /// 4. выборка — `sample_wedges`: `budget = (int)(radius·0.8 + 1.0)` (`sub_529180`), попыток
    ///    `1.5 × число клиньев`, индекс `sub_510C20`, дедуп 12 байт `sub_52A8B0`;
    /// 5. RiskSite на клин (`sub_52E7A0`): `play_at("ground_flame")` в центроиде с
    ///    [`CENTROID_THIRD`], z — высота земли (`sub_5229B0`), счётчик [`GROUND_FLAME_TURNS`],
    ///    `cell+0x2C` трёх клеток → сайт (`Self::fire_by_cell`), `amount` ([`GroundFire`]).
    ///
    /// Возвращает число клиньев. `radius` — радиус взрыва (`+0x18`), `amount` — сырая сумма
    /// flame-пары (`sub_430BD0`); сетка и ГСЧ сцены (оригинал — глобальная таблица и общий
    /// `rand()`).
    #[allow(clippy::too_many_arguments)]
    pub fn ignite_ground(
        &mut self,
        table: &EffectTable,
        grid: &Grid,
        at: [f32; 3],
        ground_z: f32,
        now: f32,
        radius: f32,
        amount: f32,
        rng: &mut Lehmer,
    ) -> usize {
        let Some(seed) = grid.world_to_hex(at[0], at[1]) else {
            return 0;
        };
        let disc = fire_disc(grid, seed, radius);
        let wedges = fire_wedges(grid, &disc, seed, |cell| {
            self.fire_by_cell.contains_key(&cell)
        });
        let chosen = sample_wedges(&wedges, radius, rng);
        for &wedge in &chosen {
            let [x, y, z] = wedge_centroid(grid, wedge, ground_z);
            let handle = self.play_at(table, GROUND_FLAME, [x, y, z], now);
            for &cell in &wedge {
                self.fire_by_cell.insert(cell, handle);
            }
            self.ground_fires.push(GroundFire {
                handle,
                at: [x, y, z],
                turns: GROUND_FLAME_TURNS,
                cells: wedge,
                amount,
            });
        }
        chosen.len()
    }

    /// Горящая земля для сейва (`logic_risk_area`, `sub_52DDE0`): по записи на клин, в порядке заведения.
    #[must_use]
    pub fn saved_ground_fires(&self) -> Vec<crate::logic::saves::SaveGroundFire> {
        self.ground_fires
            .iter()
            .map(|fire| crate::logic::saves::SaveGroundFire {
                position: fire.at,
                turns: fire.turns,
                amount: fire.amount,
                cells: fire.cells,
            })
            .collect()
    }

    /// Загрузка куска `logic_risk_area`: прежняя горящая земля гаснет, записанная зажигается заново (`sub_52DF70` → `sub_52D1A0`: эффект `ground_flame` и поле `cell+0x2C` трёх клеток).
    pub fn restore_ground_fires(
        &mut self,
        table: &EffectTable,
        saved: &[crate::logic::saves::SaveGroundFire],
        now: f32,
    ) {
        let old: Vec<EffectHandle> = self.ground_fires.iter().map(|fire| fire.handle).collect();
        for handle in old {
            self.extinguish(handle);
        }
        for fire in saved {
            let handle = self.play_at(table, GROUND_FLAME, fire.position, now);
            for &cell in &fire.cells {
                self.fire_by_cell.insert(cell, handle);
            }
            self.ground_fires.push(GroundFire {
                handle,
                at: fire.position,
                turns: fire.turns,
                cells: fire.cells,
                amount: fire.amount,
            });
        }
    }

    #[must_use]
    #[cfg(test)]
    pub fn ground_fire_count(&self) -> usize {
        self.ground_fires.len()
    }

    /// Спрайты кадра по имени материала — вход рендера (`GpuLevel::set_event_effect_sprites`), в порядке порождения.
    #[must_use]
    pub fn sprites_by_material(&self, now: f32) -> Vec<(String, Vec<ParticleSprite>)> {
        let mut order: Vec<&str> = Vec::new();
        let mut groups: BTreeMap<&str, Vec<ParticleSprite>> = BTreeMap::new();
        for live in &self.live {
            let material = live.effect.material();
            let sprites = live.effect.sprites(now);
            if sprites.is_empty() {
                continue;
            }
            if !groups.contains_key(material) {
                order.push(material);
            }
            groups.entry(material).or_default().extend(sprites);
        }
        order
            .into_iter()
            .filter_map(|material| {
                groups
                    .remove(material)
                    .map(|sprites| (material.to_owned(), sprites))
            })
            .collect()
    }

    /// Летящие модели-трассеры живых эффектов на кадр в порядке порождения (слот 2 `sub_4DEE10`
    /// сабмитит каждую в список рендера сцены, `sub_4969D0`); рисует их проход скинов.
    #[must_use]
    pub fn model_tracer_draws(&self, now: f32) -> Vec<crate::level::particles::ModelTracerDraw> {
        self.live
            .iter()
            .filter_map(|live| live.effect.model_draw(now))
            .collect()
    }

    /// Общее тело всех перегрузок `play`: новый ключ, затем слои.
    fn spawn(
        &mut self,
        route: PlayRoute,
        table: &EffectTable,
        name: &str,
        from: [f32; 3],
        to: [f32; 3],
        now: f32,
    ) -> Option<EffectHandle> {
        let key = EffectHandle(self.next_key);
        self.next_key += 1;
        self.spawn_with_key(route, table, name, from, to, now, key)
            .then_some(key)
    }

    /// Шаги 2–4 фабрики: по каждому слою — `switch` по type id, `operator new`, ctor(from, to, params), регистрация
    /// в живом списке под ОДНИМ ключом. Слой порождается, если его type id входит в набор перегрузки
    /// ([`PlayRoute::allows`]) и класс реализован портом (оба молчания — как у оригинала). `true`, если породился хоть один.
    // Сигнатура повторяет тело фабрики оригинала; дробить её — перестройка, а не перенос.
    #[allow(clippy::too_many_arguments)]
    fn spawn_with_key(
        &mut self,
        route: PlayRoute,
        table: &EffectTable,
        name: &str,
        from: [f32; 3],
        to: [f32; 3],
        now: f32,
        key: EffectHandle,
    ) -> bool {
        if !playable(name) {
            return false;
        }
        // Системы с ПУСТОЙ колонкой Effect names берут слои из фиксированного состава перегрузки (у `hit_medikit`
        // число 2, имён нет; RotateSpotEffect2 + MarkEffect). Нереализованный класс молчит: нет класса — нет слоя.
        let synthesized: Vec<super::effect_table::EffectDef>;
        let defs: &[super::effect_table::EffectDef] = match fixed_layers(name) {
            Some(classes) if table.effects(name).is_empty() && table.has_system(name) => {
                synthesized = classes
                    .iter()
                    .map(|class| super::effect_table::EffectDef {
                        class: (*class).to_owned(),
                        material: String::new(),
                        sound: String::new(),
                        sound_moves: false,
                        params: Vec::new(),
                        param_keys: Vec::new(),
                    })
                    .collect();
                &synthesized
            }
            _ => table.effects(name),
        };
        // {ДИЗ} `sub_49CE60` case 20: направление DirectSparkles — нормализованная `(to - from)` (то же получают
        // LineEffect/ShootSmokeEffect); вырожденная разность (одноточечный вызов) даёт нулевое направление.
        let mut direction = [0.0f32; 3];
        let mut length = 0.0f32;
        for ((axis, target), start) in direction.iter_mut().zip(to).zip(from) {
            *axis = target - start;
            length += *axis * *axis;
        }
        if length > 1e-12 {
            let inverse = 1.0 / length.sqrt();
            for axis in &mut direction {
                *axis *= inverse;
            }
        }
        let mut spawned = false;
        for def in defs {
            let id = preset_id(&def.class);
            if !route.allows(id) {
                // Слой с id вне набора перегрузки молча не порождается.
                continue;
            }
            if !ParticleSystem::implements_class(&def.class) {
                continue;
            }
            // z-сдвиги фабрики `sub_49CE60` — «посадке на землю»; разрушение (`sub_4A0790`) берёт
            // центр AABB как есть. По опорной точке ({ДИЗ} switch `0x49E700`): кейсы 2 (+0.2) и 12
            // (+0.8) читают СЫРУЮ (`[ebp+0x10]` = аргумент тханка); 11/27/33 (+[`GROUND_PLAY_ARG`]
            // = 1.7: `0x49E09C`/`0x49D380`/`0x49E1C9`) и 31 (+0.1, `0x49DC63` + константа
            // `0x682D40`) — ПОСАДОЧНУЮ (`[ebp+0x14]`; у порта `from` уже посажен). Кейсы 11/27/33
            // классами не реализованы; сдвиг записан, чтобы его не забыли.
            let shifted_origin = match (route, id) {
                (PlayRoute::Ground, 2) => [from[0], from[1], from[2] + 0.2],
                (PlayRoute::Ground, 12) => [from[0], from[1], from[2] + 0.8],
                (PlayRoute::Ground, 11 | 27 | 33) => [from[0], from[1], from[2] + GROUND_PLAY_ARG],
                (PlayRoute::Ground, 31) => [from[0], from[1], from[2] + MARK_GROUND_LIFT],
                _ => from,
            };
            self.seed = self
                .seed
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            // birth-шов трассера: `now` — момент рождения в `LineSystem`; штрих оригинала стартует первым апдейтом после спавна (`sub_4DEB20`).
            let Some(mut system) =
                ParticleSystem::from_def(def, shifted_origin, to, self.density, self.seed, now)
            else {
                continue;
            };
            if let ParticleSystem::Meat(meat) = &mut system {
                meat.set_tracks(std::mem::take(&mut self.pending_meat_tracks));
            }
            // Декаль ложится на геометрию уровня ({ДИЗ sub_41DA60 → sub_424360}); без геометрии остаётся плоский квад.
            if let (ParticleSystem::Mark(mark), Some(geometry)) =
                (&mut system, &self.decal_geometry)
            {
                mark.project_onto(geometry);
            }
            // Материал слоя: у много-кадровых декалей (`blackmark,blackmark1,...`,
            // `blood_spot,...`) кадр выбирается жребием ([`MarkSystem::frame_material`]; у
            // оригинала свой на пятно), бросок только когда кадров больше одного (иначе поток не
            // сдвигается); кадры заранее в материалы ([`EffectTable::particle_materials`]).
            let material = match &system {
                ParticleSystem::Mark(_) => {
                    let roll = (MarkSystem::frames(&def.material).len() > 1).then(|| {
                        self.frame_seed = self
                            .frame_seed
                            .wrapping_mul(1_664_525)
                            .wrapping_add(1_013_904_223);
                        self.frame_seed >> 16
                    });
                    MarkSystem::frame_material(&def.material, roll).to_owned()
                }
                // Материал динамического света — зашитая строка `"dynlight"` слота 10 (`sub_4EB390`), колонка
                // материала слоя игнорируется (у 27 из 28 строк пуста).
                ParticleSystem::LineDLight(_) => "dynlight".to_owned(),
                _ => def.material.clone(),
            };
            self.push(LiveEffect {
                handle: key,
                system: name.to_owned(),
                effect: Box::new(ParticleEffect::new(system, material, now)),
            });
            spawned = true;
        }
        spawned
    }

    /// Вставка без вытеснения: живой список оригинала (`0x4A2490`, RB-дерево) верхней границы не имеет;
    /// единственный предел — спрайт-пул рендера, он обрезает только спрайты кадра.
    fn push(&mut self, live: LiveEffect) {
        self.live.push(live);
    }
}

/// ≙ `sub_55C1F0` → `sub_559D30`: BFS от семени с предикатом `sub_55AB90`, пишущая расстояние от
/// семени в клетки диска (оригинал — `cell+12` в глобальную таблицу; порт — карта рядом). Предикат
/// {ДИЗ `0x55AB90..0x55AC74`}, параметры `sub_55C020`: границы; ребро ИЗ клетки в `dir` < 80
/// ([`hex::edge_passable`]); `z_to − z_seed < ` [`DISC_HEIGHT_OVER_SEED`]; `z_to − z_from < `
/// [`DISC_STEP_RISE`]; `(x_to − x0)² + (y_to − y0)² < radius²`. «Принять, пока `this[k] >
/// разность`» переписано в «отвергнуть, пока `разность >= порога`» (то же без NaN).
fn fire_disc(grid: &Grid, seed: usize, radius: f32) -> BTreeMap<usize, i32> {
    let Some((sx, sy)) = grid.coords(seed) else {
        return BTreeMap::new();
    };
    let [x0, y0, z0] = grid.hexes[seed].center;
    let radius_sq = radius * radius;
    let mut dist: BTreeMap<usize, i32> = BTreeMap::new();
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    dist.insert(seed, 0);
    queue.push_back((sx, sy));
    while let Some((x, y)) = queue.pop_front() {
        let Some(from) = grid.index(x, y) else {
            continue;
        };
        // `v49 = cell[from].dist + 1` — кандидат следующей волны.
        let next = dist.get(&from).copied().unwrap_or(0) + 1;
        for dir in 0..EDGES {
            let Some(to) = grid.neighbour(x, y, dir) else {
                continue;
            };
            if !hex::edge_passable(&grid.hexes[from], dir) {
                continue;
            }
            let cell = &grid.hexes[to];
            let z_to = cell.center[2];
            // this[0] > z_to − z_seed; порог 3.0f, не 0.
            if z_to - z0 >= DISC_HEIGHT_OVER_SEED {
                continue;
            }
            // this[1] > z_to − z_from.
            if z_to - grid.hexes[from].center[2] >= DISC_STEP_RISE {
                continue;
            }
            let dx = cell.center[0] - x0;
            let dy = cell.center[1] - y0;
            // this[5] > (x−x0)² + (y−y0)².
            if dx * dx + dy * dy >= radius_sq {
                continue;
            }
            // `v34 == -1 || v34 > v49` — первая метка волны и есть минимальная.
            let improved = match dist.get(&to) {
                Some(&old) => old > next,
                None => true,
            };
            if improved {
                dist.insert(to, next);
                if let Some((nx, ny)) = grid.coords(to) {
                    queue.push_back((nx, ny));
                }
            }
        }
    }
    dist
}

/// ≙ `sub_528E70`: обход ГОТОВОГО поля диска, для каждой клетки — клинья. Слот `dir` кандидата
/// получает соседа с `dist >=` дистанции клетки: РАВНЫЙ ({ДИЗ} `v21 == v45`) ИЛИ БОЛЬШИЙ (следующее
/// кольцо, слот заполняется ДО пуша волны, ветка `else` в `v21 <= v45`). «Только `==`» ломает
/// картину: на плоской земле соседи того же кольца сидят через слот, пара `(i, i+1)` не сходится,
/// огонь зажигался бы только у изломов волн. 6 ЦИКЛИЧЕСКИХ ПАР `(i, i+1 mod 6)`; годна, если обе
/// клетки в диске и свободны (`cell+44 == 0` ≙ `!is_occupied`), как и центр; тройка `[A, B, центр]`
/// — 12-байтовая запись. Оригинал пушит клетку следующего кольца с каждого предшественника и
/// обрабатывает повторно (клинья детерминированы); дедуп `sub_52A8B0` повторы съедает; порт ставит
/// в очередь один раз — множество то же.
fn fire_wedges(
    grid: &Grid,
    disc: &BTreeMap<usize, i32>,
    seed: usize,
    is_occupied: impl Fn(usize) -> bool,
) -> Vec<[usize; 3]> {
    let Some((sx, sy)) = grid.coords(seed) else {
        return Vec::new();
    };
    let mut wedges = Vec::new();
    let mut queued: BTreeSet<usize> = BTreeSet::new();
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    queued.insert(seed);
    queue.push_back((sx, sy));
    while let Some((x, y)) = queue.pop_front() {
        let Some(here) = grid.index(x, y) else {
            continue;
        };
        let dist_here = disc.get(&here).copied().unwrap_or(-1);
        let mut candidates = [None; EDGES];
        for (dir, slot) in candidates.iter_mut().enumerate() {
            let Some(neighbour) = grid.neighbour(x, y, dir) else {
                continue;
            };
            let dist_nb = disc.get(&neighbour).copied().unwrap_or(-1);
            if dist_nb < dist_here {
                continue;
            }
            *slot = Some(neighbour);
            if dist_nb > dist_here && queued.insert(neighbour) {
                if let Some((nx, ny)) = grid.coords(neighbour) {
                    queue.push_back((nx, ny));
                }
            }
        }
        // `v23 = *(cell+44) == 0` — клинья собирает только СВОБОДНЫЙ центр.
        if is_occupied(here) {
            continue;
        }
        for i in 0..EDGES {
            let (Some(a), Some(b)) = (candidates[i], candidates[(i + 1) % EDGES]) else {
                continue;
            };
            if is_occupied(a) || is_occupied(b) {
                continue;
            }
            wedges.push([a, b, here]);
        }
    }
    wedges
}

/// ≙ `sub_529180`: выбрать из пула `budget = (int)(radius·0.8 + 1.0)` случайных клиньев без повторов.
/// Попыток `(int)(1.5 × число клиньев)`; попытка тратится на каждом обороте (и на дубликат —
/// `sub_52A8B0` сравнивает 12 байт), бюджет — только на успех; индекс — `sub_510C20` ≙ [`Lehmer::next_below`].
fn sample_wedges(wedges: &[[usize; 3]], radius: f32, rng: &mut Lehmer) -> Vec<[usize; 3]> {
    if wedges.is_empty() {
        return Vec::new();
    }
    let budget = (radius * 0.8 + 1.0) as i32;
    if budget <= 0 {
        return Vec::new();
    }
    let mut attempts = (wedges.len() as f32 * 1.5) as i32;
    let mut chosen: Vec<[usize; 3]> = Vec::new();
    while (chosen.len() as i32) < budget && attempts > 0 {
        attempts -= 1;
        let index = rng.next_below(wedges.len() as u32) as usize;
        let wedge = wedges[index];
        if chosen.contains(&wedge) {
            continue;
        }
        chosen.push(wedge);
    }
    chosen
}

/// ≙ `sub_52D1A0`: точка эффекта клина. x/y — центроид `(A + B + C) * `[`CENTROID_THIRD`] (сумма,
/// потом множитель), z — высота земли под ним (`sub_5229B0`); центроид вне сетки берёт запасной z —
/// высоту под точкой взрыва.
fn wedge_centroid(grid: &Grid, cells: [usize; 3], fallback_z: f32) -> [f32; 3] {
    let mut sum = [0.0f32; 3];
    for &cell in &cells {
        for (axis, value) in sum.iter_mut().zip(grid.hexes[cell].center) {
            *axis += value;
        }
    }
    let x = sum[0] * CENTROID_THIRD;
    let y = sum[1] * CENTROID_THIRD;
    let z = grid
        .world_to_hex(x, y)
        .map_or(fallback_z, |hex| grid.hexes[hex].center[2]);
    [x, y, z]
}

/// `ShootManagerDetails::UsualEffectPlayer` — политика «какой эффект играть» у `ShootManager`.
///
/// Не эффект: корень `EffectPlayer` (vtable `0x697DB8`, 5 слотов), объект `0x1C` байт, который
/// `ShootManager::init` (`sub_5BA9C0`) заводит на выстрел и наполняет строками предмета: `+4` =
/// `item+140` (`hit_effect`), `+16` = `item+152` (`trace_effect`). Парсер `sub_53DE10`: `0x53e20e
/// mov eax,[0x70420c]` → `lea ecx,[esi+0x8c]` = `+140`; `0x53e1ec mov eax,[0x704204]` → `lea
/// ecx,[esi+0x98]` = `+152`. Порядок полей ОБРАТЕН колонкам TSV (`col 17 trace → +152`, `col 18 hit
/// → +140`): перепутать — трассер в точке попадания.
pub struct ShotEffects;

impl ShotEffects {
    /// `sub_5B9D60` — слот 1: код исхода `rec+80` в имя системы. `2/3/4` → эффект попадания
    /// (`hit_effect`); `5` → зашитое `"hit_shield"`; `0/1` и default → пустая строка (ничего не играть).
    #[must_use]
    pub fn name_for(code: u8, hit_effect: &str) -> &str {
        match code {
            2..=4 => hit_effect,
            5 => "hit_shield",
            _ => "",
        }
    }
}

/// Код исхода «пуля дошла до СУЩНОСТИ». У порта поля `rec+80` нет ([`crate::logic::attack`] отдаёт
/// «попал/не попал»); какой из `2/3/4` трасса выдаёт для живой цели — UNRESOLVED (`sub_5BA6B0`: `3` =
/// цель ушла из реестра, `4` = объекта нет). Поведение не меняется: все три дают одно имя.
pub const OUTCOME_HIT_ENTITY: u8 = 3;

/// Код исхода «пуля упёрлась в силовой экран»: `sub_5208F0` пишет `5` в `rec+80`, `sub_5B9D60` отвечает зашитым `"hit_shield"`.
pub const OUTCOME_HIT_SHIELD: u8 = 5;
