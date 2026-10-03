//! Событийные визуальные эффекты: менеджер, которого у порта не было (`0x4A2490`, `0x49BF30`).
//!
//! До этого модуля бой в порте был визуально нем: урон считался, тело умирало, граната
//! взрывалась — а на экране не появлялось ничего..
//!
//! # Контракт эффекта — НЕ трейт [`crate::logic::activity::Activity`]
//!
//! **Доказано дизассемблером** (`pe_disasm 0x4A24C0 0x4A2560`): у эффекта тик (слот 1) и признак
//! завершения (слот 4) — РАЗНЫЕ слоты. Тик `MeatEffect` возвращает `1` всегда; сигналом служит
//! поле `this+184`, которое тик выставляет сам, а владелец читает слотом 4 и только тогда зовёт
//! слот 0 (удаление). У активности тик сам отвечает «я ещё играю» — копировать её трейт нельзя,
//! отсюда собственный [`EventEffect`].
//!
//! # Три РАЗНЫХ `play`, а не одна
//!
//! | функция | наше | что играет |
//! |---|---|---|
//! | `0x49BF30` | [`EffectManager::play`] | от точки к точке (трассер, эффект по кости) |
//! | `0x49CE60` | [`EffectManager::play_ground`] | **взрыв и попадание**, z садится на землю |
//! | `0x49EA10` | [`EffectManager::play_at`] | долгоживущий эффект, возвращает [`EffectHandle`] |
//! | `0x4A0270` | [`EffectManager::stop`] | **мгновенное** удаление по ключу, без затухания |
//!
//! Ключ вставки — монотонный счётчик (`mgr+16`), поэтому **порядок тика = порядок порождения**, и
//! все слои одной системы получают ОДИН ключ: [`EffectManager::stop`] снимает их разом.
//!
//! # Два тика, а не один
//!
//! Кадровый ([`EffectManager::tick`], слот 1 каждого эффекта) и **походовый**
//! ([`EffectManager::turn_tick`], слот 6 `0x4D71D0` = «прошёл ход»). Жизнь огня и развёрнутого
//! снаряжения измеряется в ХОДАХ, а не в секундах; кадровый тик их не убьёт.
//!
//! # Что видно на экране, а что нет
//!
//! Порт умеет рисовать 4 класса эффектов из 34 (`FireEffect`, `SmokeEffect`, `HeavySmokeEffect`,
//! `FlyEffect` — [`ParticleSystem::implements_class`]). Слой с нереализованным классом просто не
//! порождается, и это **не заглушка**: оригинал на ненайденный ключ тоже выходит молча (§3.1 п.1
//! отчёта), а системы вроде `hit_huge_g_explosion_fire` состоят из слоёв разных классов — часть их
//! видна уже сейчас. Классы `MarkEffect`/`SparkleEffect`/`FlashEffect`/`GrenadeEffect` — шаг D3.

use super::effect_table::EffectTable;
use super::particles::{MarkSystem, ParticleSprite, ParticleSystem};
use crate::logic::grid::{Grid, EDGES};
use crate::logic::hex;
use crate::logic::rng::Lehmer;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[cfg(test)]
mod tests;

/// Имя системы «кровавый след», **захардкоженное в оригинале** (`sub_49E780`).
///
/// Одна из ровно ДВУХ строк, зашитых во всё семейство эффектов; всё остальное приходит из данных.
/// Первый слой этой системы обязан иметь type id `43` (`MeatEffect`), иначе `sub_49E780` выходит.
pub const FRESH_MEAT: &str = "fresh_meat";

/// Кровь (симптом владельца «фонтанов крови нет вовсе»): имена систем из данных КДР
/// (`3DEffects.txt`), которые бой за тело зовёт по контрактам разведки. Обе — системы
/// `ShootSmokeEffect` (id 26, фонтан): `hit_large_blood` играет хвост `sub_49E780`
/// ([`EffectManager::play_fresh_meat`]'s caller), `hit_small_blood`/`hit_medium_blood` —
/// колонка `hit_effect` патрона, приходящая сюда через [`PlayRoute::TwoPoint`].
pub const HIT_LARGE_BLOOD: &str = "hit_large_blood";

/// Декаль смерти ([ДИЗ] `sub_546CC0` — «большое пятно крови», материал
/// `blood_spot,blood_spot2,blood_spot3`): стратегия гибели играет её в позиции тела,
/// её же гейтит ключ `blood` из `unit_inv.txt` ([`crate::logic::unit_inv::UnitInv::blood`]).
pub const HIT_BLOOD_SPOT: &str = "hit_blood_spot";

/// Имя системы «горящая земля», **захардкоженное в оригинале** — [ДИЗ] VA `0x69135C`,
/// `push` @ `0x52D1D2` в `sub_52D1A0`. Вторая и последняя зашитая строка семейства.
pub const GROUND_FLAME: &str = "ground_flame";

/// Имя системы кольца выделения — [ДАН] строка `small_selection` есть и в `3DEffects.txt`, и в
/// `kdgame.exe`; двух её соседей по таблице (`medium_selection`, `large_selection`) в образе нет
/// вовсе, то есть в 1.64 кольцо ровно одно.
///
/// ⛔ Кто в оригинале просит эту систему — **UNRESOLVED**, разбор в
/// `docs/audit/recon-selection-marker.md`; порт зовёт её от выделения. См.
/// `GameScene::selection_ring_sprites`.
pub const SMALL_SELECTION: &str = "small_selection";

/// Сколько ХОДОВ горит подожжённая взрывом земля — [ДИЗ] `0x52E81C`: `sub_52E7A0` делает
/// `new(0x1C)` и кладёт в поле `+8` **литерал `3`**.
pub const GROUND_FLAME_TURNS: u32 = 3;

/// Высотный гейт диска огня «относительно семени» — [ДИЗ] `0x55C08B` (`sub_55C020` строит
/// 24-байтовый блок параметров предиката `sub_55AB90` на стеке): `mov dword ptr [ecx],
/// 0x40400000` = **3.0f** — поле `this[0]`. Клетка принимается, только пока
/// `z_to − z_seed < 3.0`; ниже семени огонь стелется без ограничения (сравнение
/// знаковое, вниз уходит сколь угодно).
///
/// ⚠️ Разведка читала этот порог
/// как «`z_to ≤ z_seed`, this[0] = 0» — дизассемблер опровергает: байты `0x40400000`.
pub const DISC_HEIGHT_OVER_SEED: f32 = 3.0;

/// Второй высотный гейт диска, «подъём за ОДИН шаг» — [ДИЗ] там же: `mov dword ptr
/// [ecx+4], 0x3FC00000` = **1.5f** — поле `this[1]`; ребро принимается, только пока
/// `z_to − z_from < 1.5`.
pub const DISC_STEP_RISE: f32 = 1.5;

/// Множитель центроида тройки — [ДИЗ] сырые байты `ab aa aa 3e` @ `0x682108` = **0.33333334f**:
/// `sub_52D1A0` считает `(x_A + x_B + x_C) * 0.33333334` (сумма, потом множитель — f32
/// не ассоциативен, порядок сохранён).
pub const CENTROID_THIRD: f32 = 0.333_333_34;

/// Пятый аргумент наземной перегрузки `play` — [ДИЗ] `sub_546EA0`:
/// `mov dword [esp], 0x3FD9999A` = `1.7f` (тот же литерал у `sub_547070` лечения).
///
/// **Назначение установлено** — это z-сдвиг ПОСАДОЧНОЙ точки
/// (`[ebp+0x14]`, аргумент тханка с z от высоты земли) для кейсов **11** `RotateSpotEffect`
/// (`0x49E09C`+`0x49E0BC`), **27** `LineBallEffect` (`0x49D380`/`0x49D42A`) и **33**
/// `RotateSpotEffect2` (`0x49E1C9`+`0x49E1D4`) switch'а `sub_49CE60`: слой живёт на
/// `grounded.z + 1.7`. Применяется в [`EffectManager::spawn_with_key`]; наблюдаемо будет
/// с реализацией этих классов (в шипнутых системах кейсы 11/27/33 разрешены, но классы
/// портом не рисуются — см. `KNOWN_DIVERGENCES.md`).
pub const GROUND_PLAY_ARG: f32 = 1.7;

/// Тот же слот аргумента у смерти техники — [ДИЗ] `sub_5824F0`:
/// `1071225242 = 1.8f` перед вызовом `sub_546EA0`. Смысл по TD-E02 тот же — z-сдвиг
/// посадочной точки кейсов 11/27/33; у смерти техники значение своё (1.8 против 1.7).
pub const VEHICLE_DEATH_PLAY_ARG: f32 = 1.8;

/// z-сдвиг посадочной точки кейса **31** `MarkEffect` — [ДИЗ] `0x49DC63`: декаль живёт на
/// `grounded.z + 0.1` (константа `0x682D40` = 0.1f; аргумент 1.7 кейс 31 НЕ читает).
pub const MARK_GROUND_LIFT: f32 = 0.1;

/// Живой список менеджера НЕ ИМЕЕТ верхней границы —
/// в оригинале это RB-дерево без лимита, и прежний порт-лимит 48 с вытеснением старейшего
/// менял насыщенные сцены (взрыв + огонь + очередь одновременно): выстрел, чей визуал
/// вытеснен, в оригинале ничем не обязан лимиту графики. Единственный проверяемый ресурсный
/// предел — ёмкость спрайт-пула рендера (`level/particle_pass.rs`, `EVENT_SPRITE_RESERVE`
/// спрайтов на материал): при переполнении проход обрезает СПРАЙТЫ нового эффекта в кадре
/// и не роняет ничего, а логическое время попадания/огня не зависит от графики вовсе.

/// `sub_4CA8F0` — имя пресета из колонки 3 `3DEffects.txt` в числовой type id `1..44`.
/// Неизвестное имя → `0`, ровно как 44-я сравнение в оригинале.
///
/// **Имя в колонке 3 — это ПРЕСЕТ, а не имя класса.** 13 из 44 имён (`BombSparkles`,
/// `ExplosionSmokeRing`, `LensFlareEffect`, `OneUpsizingSpot`, `TwoUpsizingSpot`, `DirectSparkles`,
/// `WaveSpot`, `WaveSpot2`, `GlassDestruct`, `MarkEffect`, `DirectExplosion`, `TracerLineModel`,
/// `TracerParabolaModel`) одноимённого класса не имеют — они ложатся на существующие классы с
/// другой параметризацией. Порт сравнивает класс строкой
/// ([`ParticleSystem::implements_class`]); id нужен там, где строка не различает — например
/// `sub_49E780` проверяет именно `id == 43`.
#[must_use]
/// Фиксированный состав слоёв систем с пустой колонкой Effect names.
/// Пока один член — лечение; прочие пустоимённые (`hit_blood_spot`, …) вносятся
/// своей разведкой, не по догадке.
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

/// Играется ли эта колонка вообще — [ДИЗ] `sub_5BA3B0`: если имя пустое **или равно `"-"`**,
/// не играть ничего. Прочерк — штатное значение колонок эффектов в `Scripts/Logic/*.txt`.
#[must_use]
pub fn playable(name: &str) -> bool {
    !name.is_empty() && name != "-"
}

/// P7 ≙ ответ `sub_49F010` без порождения слоёв: **абсолютное время прилёта** по
/// контракту §6.1. Отдельная функция, чтобы [`EffectManager::play_shot`] рисовал ровно то,
/// что измеряет, и чтобы её можно было проверить числами напрямую.
///
/// Скорость полётного слоя читается из ТОЙ ЖЕ ячейки параметров, которой играет класс
/// (`LineEffect`: колонка 3 = `VelFactor`). Формулы РАЗНЫЕ: прилёт урона — `dist/VelFactor`
/// (голова штриха долетает), жизнь ВИЗУАЛА — `(dist + Length)/VelFactor`
/// (`LineSystem::visual_life`, `sub_4DE5C0` поле +136 — хвост ещё догоняет).
/// Полётные классы, не реализованные портом (7/8/9/10/11/17/25/27/28/38/39), вклада не дают —
/// «не реализованный слой → 0», расхождение для них записано (у оригинала каждый из них
/// вернул бы своё `now + dist/velocity`).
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
        // «Нет ключа — тихий выход»: нет системы, нет и полёта.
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
            // `PlasmaBeamEffect`/`LightningEffect`: ветка с нулём — и она ПЕРЕЗАПИСЫВАЕТ
            // накопленный ответ (`trace_lightning` — целиком такой слой).
            answer = 0.0;
            continue;
        }
        if !PlayRoute::Shot.allows(id) {
            // Нет кейса в switch перегрузки: слой ответа не касается вовсе.
            continue;
        }
        let velocity = match id {
            // `LineEffect`: скорость -- колонка 3 (`sub_49F010` case 1, `[v131+1]`).
            1 => def.param(3),
            // W3.1 `TailEffect`: скорость -- колонка 2 (case 9: `sqrt(dist²)/v130 + eps`,
            // eps-глобал `dword_70D960` не переносится -- как и у case 1).
            9 => def.param(2),
            // W3.2 `ShineSpotEffect`: скорость -- колонка 1 (case 7: `sqrt(dist²)/
            // дескриптор+32`, т.е. params[1] = `VelFactor`; тот же eps-глобал).
            7 => def.param(1),
            // W3.3 `LineDLightEffect`: скорость -- колонка 4 (case 0x19: `sqrt(dist²)/
            // карта[25][2]`, т.е. params[4] = `VelFactor` за колонками Radius/R/G/B).
            25 => def.param(4),
            // W3.4 `RotateSpotEffect`: скорость -- колонка 4 (case 0xB: `sqrt(dist²)/
            // пак[12]`, параметры с +28: params[4] = `VelFactor` за парой радиусов из
            // одной ячейки params[3]; тот же eps-глобал).
            11 => def.param(4),
            // W3.8 `SpangleEffect`: скорость -- колонка 1 (case 8: `sqrt(dist²)/пак[32]`,
            // т.е. params[1] = `VelFactor`; тот же eps-глобал).
            8 => def.param(1),
            // W3.10 `LensFlareEffect`: скорость -- колонка 2 (case 0x11: `sqrt(dist²)/пак[36]`,
            // т.е. params[2] = `VelFactor` за колонками Size/Distance; тот же eps-глобал).
            17 => def.param(2),
            // W3.7 `TailCircleEffect`: скорость -- колонка 2 (case 0x1C: общий с case 9
            // ctor `sub_4E4A10`, `sqrt(dist²)/VelFactor + eps`).
            28 => def.param(2),
            // W3.6 `TailParabolaEffect`: скорость -- колонка 2 (case 0xA: общий с
            // case 9/28 ctor `sub_4E4A10`, `sqrt(dist²)/VelFactor + eps`).
            10 => def.param(2),
            // W3.5 `TracerLineModel` и W3.6 `TracerParabolaModel`: скорость --
            // колонка 0 (case 0x26/0x27: первый параметр за парой skel/skin --
            // `VelFactor`; тот же eps-глобал).
            38 | 39 => def.param(0),
            // W3.11 `LineBallEffect`: скорость -- колонка 3 (case 0x1B:
            // `sqrt(dist²)/VelFactor + eps` -- тот же ctor-делитель пак+28 за
            // колонками Length/Width/PartLifeTime; eps-глобал не переносится).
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

// ═══════════════════════════════════════════════════════════════════════════════════════════
// KDR-48 §1: у оригинала СЕМЬ фабрик-перегрузок `play`, и у каждой СВОЙ набор поддерживаемых
// type id. «Одного switch 1..44 нет»: слой с id, которого НЕТ в наборе вызванной перегрузки,
// молча не порождается (`sub_49BF30` п.1: нет системы — тихий выход).
// ═══════════════════════════════════════════════════════════════════════════════════════════

/// Наборы type id фабрик-перегрузок ([ДИЗ] `docs/audit/2026-09-09-kdr48-effect-classes-and-tech-
/// death.md` §1). Все списки сняты со switch'ей соответствующих функций.
///
/// Два из наборов ПРОВЕРЕНЫ по jump-таблицам бинаря
/// побайтово — расхождений нет:
/// * `SHOT` ≙ таблица `0x4A020C`/индексы `0x4A0248` switch'а `sub_49F010` (id 1..40,
///   default-выход — всё прочее);
/// * `GROUND` ≙ таблица `0x49E700`/индексы `0x49E750` switch'а `sub_49CE60`.
///
/// Слои, РАЗРЕШЁННЫЕ набором, но не реализованные как классы порта — долг, записан
/// в `oracle/KNOWN_DIVERGENCES.md` (раздел TD-E01); запрещённый набором слой
/// пропускается молча — штатное поведение оригинала.
pub struct OverloadIds;

impl OverloadIds {
    /// `sub_49F010` — `play → float` (длительность полёта): **попадание** (`sub_5BA3B0` через
    /// `sub_5474F0`/`sub_547520`) и **трассер выстрела** (`sub_5BA690`). В наборе НЕТ ни вспышек
    /// (29/32), ни искр (20), ни огня с дымом (14/15) — эффект попадания по неживому в оригинале
    /// не рисует НИЧЕГО из этого; трассер жив (id 1, 38, 39).
    pub const SHOT: [u32; 14] = [1, 7, 8, 9, 10, 11, 17, 25, 27, 28, 36, 37, 38, 39];

    /// `sub_49CE60` через тханк `sub_546EA0` — **«посадка на землю»**: взрыв гранаты
    /// (`sub_5BE9C0`), смерть техники (`sub_5824F0`). Порождает и вспышки (29/32), и искры
    /// (3/4/20), и огонь с дымом (14/15).
    pub const GROUND: [u32; 19] = [
        2, 3, 4, 6, 11, 12, 13, 14, 15, 20, 26, 27, 28, 29, 31, 32, 33, 35, 40,
    ];

    /// `sub_49BF30` — двухточечная `play(name, from, to)`: эффект ПО КОСТИ живой цели
    /// (`sub_546DD0` ← `sub_5BA440`). У порта такого вызова нет — набор записан для полноты.
    pub const TWO_POINT: [u32; 8] = [6, 18, 19, 20, 26, 28, 31, 42];

    /// `sub_49EA10` через тханк `sub_546DA0` — долгоживущий эффект с handle: куст `0x52`
    /// (огонь/взрывы земли).
    pub const LONG_LIVED: [u32; 5] = [14, 23, 24, 33, 44];

    /// `sub_4A0790` — фабрика разрушения объекта. Набор её switch'а (id 2, 3, 4,
    /// 6, 12, 13, 14, 15, 20, 28, 29, 31, 32, 35, 40 — тот же список, что у «посадки на
    /// землю», минус 11/26/27/33) плюс **30** (`GlassDestruct` — единственный слой системы
    /// `wood_destruct`) и **41** (`ModelDestructEffect` — три слоя `model_destruct`).
    pub const DESTRUCT: [u32; 17] = [
        2, 3, 4, 6, 12, 13, 14, 15, 20, 28, 29, 30, 31, 32, 35, 40, 41,
    ];
}

/// Какой перегрузке `play` оригинала соответствует вызов порта; решает, какие слои порождаются.
///
/// ⚠️ `FreshMeat` — особая: `sub_49E780` (кровавый след) switch'а НЕ имеет — она играет первый
/// слой системы и требует у него ровно id 43, иначе выходит. Фильтр «набор перегрузки» к ней
/// неприменим, поэтому это отдельный вариант.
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

/// Один живой эффект. Три слота из одиннадцати, которые у порта есть чем занять.
///
/// Слоты 5–9 базового `BaseEffect` пусты или константны у всех 34 наследников (кроме слота 6, он
/// же [`Self::turn_passed`]) — переносить их нечего.
pub trait EventEffect {
    /// **Слот 1** (`0x4D71E0` у `FireEffect`) — подвинуть эффект к абсолютному времени уровня.
    /// Возвращаемое значение оригинала (`1` всегда у `MeatEffect`) владельцем не читается.
    fn tick(&mut self, now: f32);

    /// **Слот 4** (`0x4E75D0` у `FireEffect`: `return *(this + 152)`) — закончил ли. Владелец
    /// удаляет эффект ТОЛЬКО по этому ответу, а не по возврату тика.
    fn is_finished(&self) -> bool;

    /// **Слот 6** (`0x4D71D0`) — прошёл игровой ход: `r = this[21]; if (r != 0) this[21] = --r`.
    /// Счётчик `TurnsNum == -1` так до нуля и не доходит: такой эффект гасится только
    /// [`EffectManager::stop`].
    fn turn_passed(&mut self);

    /// Спрайты кадра; пустой вектор — эффекту нечего рисовать сейчас.
    fn sprites(&self, now: f32) -> Vec<ParticleSprite>;

    /// Имя материала из колонки 4 `3DEffects.txt` — по нему рендер выбирает пайплайн.
    fn material(&self) -> &str;

    /// P7: концы двухточечной системы (`from`, `to`) — тестовый шов «куда смотрит
    /// трассер» ([`ParticleSystem::two_point_ends`]). По умолчанию `None`: класс не строится
    /// по паре.
    fn two_point_ends(&self) -> Option<([f32; 3], [f32; 3])> {
        None
    }
}

/// Событийный эффект поверх одной из четырёх партикль-систем порта.
///
/// # Как он заканчивается — восстановлено по телу `sub_4D71E0` (`FireEffect`), тот же код у
/// `sub_4D4AA0` (`SmokeEffect`)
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
/// ⚠️ Это чтение **псевдокода** корпуса, не дизассемблера. Проверяемое следствие в данных:
/// `TurnsNum=-1` у статических `small_flame`/`ground_flame` (горят вечно) против `TurnsNum=0` у
/// `hit_*_explosion_fire` (гаснут за `ReduceTime` секунд) — ровно то поведение, которого ждёшь от
/// взрыва.
///
/// Класс без колонок `TurnsNum`/`ReduceTime` (`HeavySmokeEffect`, `FlyEffect`, и любая короткая
/// строка) получает `turns = None` и **сам не заканчивается никогда** — как и в оригинале, где
/// поля просто не заполняются; такой эффект снимает только [`EffectManager::stop`].
pub struct ParticleEffect {
    system: ParticleSystem,
    material: String,
    /// `this[21]`. `None` — колонки в строке нет.
    turns: Option<i32>,
    /// `this[24]`, секунды.
    reduce_time: f32,
    /// `this[23]` вместе с байтом `this+88`: `Some(момент)` = гашение взведено.
    fade_started: Option<f32>,
    /// `this+152`.
    finished: bool,
    /// Момент рождения (часы менеджера) — точка отсчёта [`Self::life_time`].
    born: f32,
    /// Колонка `LifeTime` разового эффекта ([`ParticleSystem::life_time`]); по её
    /// исчерпании слот 4 объявляет эффект законченным. `None` — эффект не кончается сам.
    life_time: Option<f32>,
}

impl ParticleEffect {
    /// Строит эффект из уже собранной системы. `turns`/`reduce_time`/`life_time` берутся из той же
    /// строки таблицы; `born` — часы менеджера на момент спавна.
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

    /// Множитель яркости гашения: `1 - elapsed/ReduceTime`, пока `ReduceTime > elapsed`, иначе
    /// `1.0` — ровно ветвление оригинала (за пределами `ReduceTime` он множитель НЕ применяет,
    /// потому что к этому моменту эффект уже помечен законченным).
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
        // Разовый эффект кончается по своей `LifeTime` (слот 4 `FlashEffect` и
        // соседей: `this+22` ctor'а `sub_4EA0B0`), а `MeatEffect` -- по своему правилу
        // «время вышло И капли иссякли» (`this+184`).
        if let Some(life) = self.life_time {
            if now - self.born > life {
                self.finished = true;
            }
        }
        // W3.1: порядок слота 1 оригинала -- СНАЧАЛА тело тика (эмиссия и смертный
        // проход по списку), ПОТОМ флаг конца: `MeatEffect`/`TailEffect` оценивают
        // `is_exhausted` по СПИСКУ ПОСЛЕ чистки (`sub_4F0930`/`sub_4E5EC0`: байт +184/+192
        // ставится в конце тела), а не по состоянию с прошлого кадра.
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

    /// P7: концы двухточечной системы (`from`, `to`) — тестовый шов «куда смотрит
    /// трассер» ([`ParticleSystem::two_point_ends`]).
    fn two_point_ends(&self) -> Option<([f32; 3], [f32; 3])> {
        self.system.two_point_ends()
    }
}

/// Ключ вставки в живой список — `mgr+16`, монотонный счётчик. Все слои ОДНОЙ системы получают
/// один и тот же ключ, поэтому [`EffectManager::stop`] снимает систему целиком
/// (`equal_range` по ключу в `sub_4A0270`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectHandle(u64);

/// Один узел живого списка.
struct LiveEffect {
    handle: EffectHandle,
    /// Имя системы (`System Name`) — только для диагностики и тестов; оригинал его не хранит.
    system: String,
    effect: Box<dyn EventEffect>,
}

/// `EffectManager` — владелец живых эффектов (`0x4A2490` и соседи).
///
/// **Менеджера не видит RTTI-скан**: ни `sub_49BF30`, ни `sub_4A2490` не встречаются ни в одной
/// таблице `_vtables/` — это невиртуальный класс, та же ловушка, что проект уже поймал на
/// `ParadiseExpMan`. Живой список — RB-дерево с монотонным ключом; здесь это `Vec` в порядке
/// порождения, что даёт тот же порядок обхода при O(n) удалении вместо O(log n) (списки тут
/// десятки элементов).
#[derive(Default)]
pub struct EffectManager {
    live: Vec<LiveEffect>,
    next_key: u64,
    /// Глобальный множитель качества эффектов (`sub_49B820`, поле `+24`) — тот же, которым уровень
    /// масштабирует статические партикли.
    density: f32,
    /// Источник семян для генераторов частиц. Оригинал зовёт общий `rand()`; воспроизводить его
    /// поток бессмысленно (он зависит от всей предыстории игры), поэтому здесь свой счётчик — так
    /// капчур и тест повторяемы.
    seed: u32,
    /// Отдельный счётчик жребия кадров много-кадровых декалей ([`MarkSystem::frame_material`],
    /// «красные пятна каждый раз ОДИНАКОВЫЕ»). Не общий `seed` нарочно: шаг по нему сдвигал бы
    /// семена всех ПОСЛЕДУЮЩИХ слоёв той же системы (и всей следующей), меняя картинную
    /// случайность взрывов, к кадру декали отношения не имеющую. Тот же LCG, что и у `seed`,
    /// свой поток.
    frame_seed: u32,
    /// Горящая земля: по одному клину на RiskSite (`sub_52E7A0`), с собственным счётчиком ходов,
    /// тройкой клеток и величиной урона — см. [`GroundFire`].
    ground_fires: Vec<GroundFire>,
    /// пер-клеточное поле горящей земли ≙ `cell+0x2C` оригинала (`sub_52E7A0` пишет
    /// туда указатель RiskSite каждой из трёх клеток клина; `sub_526480` при смерти сайта
    /// обнуляет все три). У оригинала поле ЖИВЁТ НА КЛЕТКЕ глобальной таблицы `sub_55C340`;
    /// у порта гекс-таблица (`SealedGrid`) иммутабельна по построению, поэтому карта
    /// «клетка → ключ эффекта сайта» живёт рядом с самими сайтами — в том же менеджере,
    /// что у оригинала владеет сайтами (`FireMan` ≙ `RiskAreaImp`, синглтон `sub_52BBF0`).
    fire_by_cell: BTreeMap<usize, EffectHandle>,
}

/// Один клин горящей земли ≙ `AIUtilsDetail::RiskSiteImp` ([ДИЗ] `sub_52E7A0`:
/// `operator new(0x1C)`, vtable `0x691344`).
pub struct GroundFire {
    /// Ключ эффекта `ground_flame`, играющего в центроиде тройки — RiskSiteImp+0xC
    /// ([ДИЗ] `sub_52D1A0` → `sub_546DA0`). Снимается смертью сайта мгновенно
    /// (`sub_526480` → `sub_546470` → `sub_4A0270`).
    handle: EffectHandle,
    /// Сколько ХОДОВ осталось — RiskSiteImp+8, литерал `3` ([ДИЗ] `0x52E81C`).
    turns: u32,
    /// Три клетки клина `[A, B, центр]` — RiskSiteImp+0x10..+0x18. Каждая держит
    /// `cell+0x2C = сайт`; смерть сайта чистит все три ([ДИЗ] `sub_526480`).
    cells: [usize; 3],
    /// Величина урона за пятый шаг — RiskSiteImp+4 (float). Туда `sub_52E7A0` (`movss
    /// [esi+4], xmm0` из аргумента `[ebp+0xC]`) кладёт СЫРУЮ сумму flame-пары блока
    /// параметров взрыва (`sub_430BD0`, `a3+28+8i+4` — без затухания); читает её слот 1
    /// (`sub_516700`: `fld dword ptr [ecx+4]`), и `sub_584A50` тратит её как урон типа 6.
    amount: f32,
}

impl EffectManager {
    /// `density` — `system.video.effects_quality`, тот же вход, что у статических партиклей.
    #[must_use]
    pub fn new(density: f32) -> Self {
        Self {
            live: Vec::new(),
            next_key: 1,
            density,
            seed: 0x9E37_79B9,
            frame_seed: 0x1234_5678,
            ground_fires: Vec::new(),
            fire_by_cell: BTreeMap::new(),
        }
    }

    /// Сколько эффектов живо прямо сейчас.
    #[must_use]
    pub fn len(&self) -> usize {
        self.live.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// Имена живых систем в порядке порождения — тестовый и диагностический шов: именно этим
    /// проверяется, что после выстрела в менеджере появилась система с ожидаемым именем.
    #[must_use]
    pub fn live_systems(&self) -> Vec<&str> {
        self.live.iter().map(|live| live.system.as_str()).collect()
    }

    /// Выгрузка уровня: `clear()` обоих механизмов разом (вместе с пер-клеточным полем).
    pub fn clear(&mut self) {
        self.live.clear();
        self.ground_fires.clear();
        self.fire_by_cell.clear();
    }

    /// `sub_49BF30` — `play(name, from[3], to[3])`: породить все слои системы между двумя точками.
    /// **Нет ключа — тихий выход, без ошибки и без лога** (это воспроизводится буквально: в
    /// `3DEffects.txt` нет системы `spc_camera`, хотя `equipment.txt` на неё ссылается ⇒ у
    /// развёрнутой камеры визуала нет и в оригинале).
    ///
    /// `to` больше не игнорируется. Двухточечные классы строятся по паре:
    /// `LineEffect` получает ОБЕ точки, `DirectSparkles`/`ShootSmokeEffect` — нормализованную
    /// разность (`sub_49CE60` case 20), остальные — точку `from`.
    ///
    /// ⚠️ Маршрут — [`PlayRoute::Shot`] ([`OverloadIds::SHOT`]), а не «настоящая»
    /// [`PlayRoute::TwoPoint`]: живые вызывающие этого метода в порту — трассер выстрела
    /// ([`Self::play_shot`] ≙ `sub_5BA690`) и [`GameScene::play_hit_effect`], у оригинала оба
    /// идут через `sub_49F010` с набором SHOT. Эффект патрона ПО КОСТИ живой цели с
    /// исправления крови идёт отдельной перегрузкой — см. [`Self::play_two_point`].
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

    /// P7 ≙ `sub_49F010` в месте приёма `sub_5BA230` (`0x5BA33D` слот 3,
    /// `0x5BA33F fstp [edi+0x4C]`): сыграть трассер выстрела и вернуть **абсолютное время
    /// прилёта пули** — то самое, что оригинал кладёт в поле записи `+0x4C`, откуда его читает
    /// насос `sub_5BA6B0`. Контракт — `docs/audit/2026-09-11-recon-contracts.md` §6.1:
    ///
    /// * слой с id из «полётного» набора (`SHOT` без 36/37): `now + distance3d / velocity`;
    /// * id 36/37 (`PlasmaBeamEffect`/`LightningEffect`): вклад **0** — и они ПЕРЕЗАПИСЫВАЮТ
    ///   ответ, накопленный предыдущими слоями;
    /// * нет системы — выход 0. Переменная ответа перезаписывается при проходе слоёв:
    ///   **последний полётный слой выигрывает**, это не максимум;
    /// * класс не реализован портом (или без прочитанной скорости) — вклад 0, «мгновенно»,
    ///   как у оригинала на слое с непрочитанным пресетом.
    ///
    /// Порождение слоёв — тот же [`Self::play`], так что «что нарисовано» и «сколько летит»
    /// не могут разойтись.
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

    /// ≙ `sub_49BF30` — «настоящая» двухточечная `play(name, from, to)`: эффект патрона
    /// ПО КОСТИ живой цели (`sub_546DD0` ← `sub_5BA440`). Доселе у порта вызова не было —
    /// попадание в тело шло выстрельным маршрутом [`PlayRoute::Shot`] (набор `sub_49F010`),
    /// в котором НЕТ ни фонтанов (26), ни декалей (31): кровь при попадании не рисовалась
    /// вовсе, что и было вторым симптомом владельца. Набор `sub_49BF30` —
    /// [`OverloadIds::TWO_POINT`] `{6, 18, 19, 20, 26, 28, 31, 42}`: фонтаны `hit_*_blood`
    /// (26) и декали кадров (31) порождаются, линии трассеров (1) — нет.
    ///
    /// Точки НЕ сажаются на землю (это закон «посадки» `sub_49CE60`, не этой перегрузки):
    /// `from` — точка попадания, `to` — позиция жертвы, обе приходят сырыми от вызывающего.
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

    /// P7, тестовый шов: концы живых ДВУХТОЧЕЧНЫХ систем (`LineEffect`) в порядке
    /// порождения — «куда направлен трассер» каждого выстрела. Прочие классы `None` и в список
    /// не попадают.
    #[must_use]
    pub fn debug_line_ends(&self) -> Vec<([f32; 3], [f32; 3])> {
        self.live
            .iter()
            .filter_map(|live| live.effect.two_point_ends())
            .collect()
    }

    /// `sub_49CE60` через тханк `sub_546EA0` — **взрыв и попадание**.
    ///
    /// [ДИЗ] `sub_546EA0` (`ret 0xC`): `call 0x40E580` (высота земли) → `fstp [ebp-4]` — **`z`
    /// ЗАМЕНЯЕТСЯ, эффект сажается на землю**; затем `mov dword [esp], 0x3FD9999A` = `1.7f`
    /// ([`GROUND_PLAY_ARG`] — смысл установлен, это z-сдвиг ПОСАДОЧНОЙ точки
    /// для кейсов 11/27/33 switch'а `0x49CE60`). ⇒ класть взрыв в исходную точку удара —
    /// расхождение с оригиналом.
    ///
    /// Маршрут [`PlayRoute::Ground`] ([`OverloadIds::GROUND`]) — единственный путь,
    /// который порождает вспышки (29/32), искры (3/4/20) и огонь с дымом (14/15). z-сдвиги слоёв
    /// (+0.2 у `GrenadeEffect`, +0.8 у `ExplosionSmokeEffect` на СЫРОЙ точке; +[`GROUND_PLAY_ARG`]
    /// у 11/27/33 и +0.1 у `MarkEffect` на ПОСАДОЧНОЙ — TD-E02) применяются при спавне.
    ///
    /// Полный аргумент `to` — вторая точка перегрузки `sub_49CE60`
    /// ([ДИЗ] кейс 20 `0x49D533`: направление `DirectSparkles` = `normalize(to − from)`).
    /// `from` — точка удара, сажаемая на землю; у шипнутых вызывающих направление
    /// вырождено (лечение `0x547070` передаёт pos и как `to`, и как `from`; у взрыва
    /// гранаты `0x5BE9C0` `to` = поле +0x10 гранатного менеджера — его семантика
    /// не установлена, хвост разведки KDR-49 §7), поэтому пока вызывающие передают
    /// `at`; шов готов на случай дочитки точки B.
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

    /// `sub_4A0790` — визуал разрушения объекта уровня. От «посадки на землю»
    /// отличается ДВУМЯ вещами, обе доказаны, обе воспроизведены:
    ///
    /// * маршрут [`PlayRoute::Destruct`] ([`OverloadIds::DESTRUCT`], `sub_4A0790`'s switch +
    ///   id 30 `GlassDestruct` + id 41 `ModelDestructEffect`): порождаются спрайтовые слои
    ///   системы `model_destruct` (`SparkleEffect`/`ExplosionSmokeEffect`/`DirectSparkles`/
    ///   `GrenadeEffect`);
    /// * точка НЕ приземляется: фабрика принимает ЦЕНТР AABB разрушаемой части и кладёт
    ///   эффект туда как есть, поэтому z-сдвиги кейсов 2/12 [`Self::spawn_with_key`] на этом
    ///   маршруте не применяются.
    ///
    /// `ModelDestructEffect` (41, сами обломки-модели) портом пока не рисуется — слой
    /// молча не порождается, «нет класса — нет слоя», как у оригинала на нереализованную
    /// перегрузку; обломки волнует `GameScene::destroy_object` (скины `items/*.skin`).
    pub fn play_destruct(
        &mut self,
        table: &EffectTable,
        name: &str,
        at: [f32; 3],
        now: f32,
    ) -> Option<EffectHandle> {
        self.spawn(PlayRoute::Destruct, table, name, at, at, now)
    }

    /// `sub_49EA10` через тханк `sub_546DA0` — долгоживущий эффект **с выключателем**.
    ///
    /// Возвращает ключ вставки ВСЕГДА, даже если ни одного слоя не породилось: в оригинале ключ —
    /// это `++mgr[16]`, счётчик, а не адрес объекта, и `stop` на пустой ключ просто ничего не
    /// находит (`equal_range` вернёт пустой диапазон).
    ///
    /// Маршрут [`PlayRoute::LongLived`] ([`OverloadIds::LONG_LIVED`]) — набор
    /// `sub_49EA10`. Горящая земля (`FireEffect`, id 14) в него входит; `fresh_meat` сюда НЕ
    /// попадает (у `sub_49E780` свой путь, см. [`Self::play_fresh_meat`]).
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

    /// `sub_49E780` — «свежее мясо», кровавый след. Имя системы захардкожено
    /// ([`FRESH_MEAT`]); перегрузки и наборов id у неё НЕТ: берётся ПЕРВЫЙ слой системы, и он
    /// обязан иметь type id 43 (`MeatEffect`), иначе тихий выход.
    ///
    /// Контракт разведки (`sub_584C60` слот 0 → `sub_547130` → `sub_49E780`): вызов
    /// ДВУХТОЧЕЧНЫЙ — `from` = точка попадания, `to` = позиция жертвы с `z = земля + 1.0`
    /// (его строит вызывающий). Прежний одноточечный вызов сажал след в позицию тела; капли
    /// теперь рождаются у точки попадания, по линии к жертве. У `MeatEffect` оба ctor-аргумента
    /// есть и у оригинала (`sub_4EFBC0(ent, from, to, params, 10.0, 6.0)`), хоть порт и держит
    /// один источник (записанное расхождение про кости).
    pub fn play_fresh_meat(
        &mut self,
        table: &EffectTable,
        from: [f32; 3],
        to: [f32; 3],
        now: f32,
    ) -> Option<EffectHandle> {
        let key = EffectHandle(self.next_key);
        self.next_key += 1;
        self.spawn_with_key(PlayRoute::FreshMeat, table, FRESH_MEAT, from, to, now, key)
            .then_some(key)
    }

    /// `sub_4A0270` — **мгновенное** удаление по ключу, без затухания: `equal_range` по ключу →
    /// `vtable[0](1)` = `delete this` → `erase` узла → `deallocate(node, 0x18)`.
    pub fn stop(&mut self, handle: EffectHandle) {
        self.live.retain(|live| live.handle != handle);
    }

    /// `0x4A2490` — кадровый тик. Два прохода, ровно как в дизассемблере:
    ///
    /// ```text
    /// проход 1: слот 1 (tick) каждому живому эффекту, в порядке ключа
    /// проход 2: слот 4 (isFinished) -> true -> слот 0 с флагом 1 (delete this) и erase узла
    /// ```
    ///
    /// Разделять проходы обязательно: эффект, который закончился на этом тике, всё равно получил
    /// свой тик, и порядок тика — порядок порождения.
    pub fn tick(&mut self, now: f32) {
        for live in &mut self.live {
            live.effect.tick(now);
        }
        self.live.retain(|live| !live.effect.is_finished());
    }

    /// Походовый тик: слот 6 (`0x4D71D0`) каждому эффекту, затем счётчики клиньев горящей земли
    /// (RiskSiteImp+8, [ДИЗ] слот 4 `sub_529760` = декремент) — дошедшие до нуля сайты умирают:
    /// эффект гасится [`Self::stop`] без затухания, пер-клеточное поле всех трёх клеток чистится
    /// ([`Self::extinguish`] ≙ слот 0 `sub_526480`).
    ///
    /// Висит на смене хода (`sub_557510`), а НЕ на кадре: жизнь огня и снаряжения измеряется в
    /// ходах.
    pub fn turn_tick(&mut self) {
        for live in &mut self.live {
            live.effect.turn_passed();
        }
        let mut expired = Vec::new();
        for fire in &mut self.ground_fires {
            fire.turns = fire.turns.saturating_sub(1);
            if fire.turns == 0 {
                expired.push(fire.handle);
            }
        }
        for handle in expired {
            self.extinguish(handle);
        }
    }

    /// Величина урона, который ждёт тело на ЭТОЙ клетке, — чтение `cell+0x2C` ≙
    /// [ДИЗ] `sub_5BF2B0` (`v37 = *(cell_table + 56*idx + 0x2C); if (v37) …`). `None` — клетка
    /// не горит; `Some(amount)` — горит, и `amount` (RiskSiteImp+4, [`GroundFire`]) — урон
    /// КАЖДОГО 5-го шага сквозь огонь.
    #[must_use]
    pub fn fire_amount_at(&self, cell: usize) -> Option<f32> {
        let handle = *self.fire_by_cell.get(&cell)?;
        self.ground_fires
            .iter()
            .find(|fire| fire.handle == handle)
            .map(|fire| fire.amount)
    }

    /// Клетки, горящие прямо сейчас, в порядке заведения — диагностический и тестовый шов
    /// (оригинал читает то же самое проходом по таблице клеток).
    #[must_use]
    pub fn burning_cells(&self) -> Vec<usize> {
        self.fire_by_cell.keys().copied().collect()
    }

    /// Смерть RiskSite ≙ слот 0 `sub_526480`: снять эффект группы мгновенно (`sub_546470`
    /// → `sub_4A0270`) и обнулить `cell+0x2C` всех трёх клеток — по тройке из RiskSiteImp
    /// +0x10..+0x18 ([`GroundFire::cells`]), а не проходом по всей карте.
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

    /// `FireMan` слот 3 (`sub_52CA00` → `sub_52E7A0` → `sub_52D1A0`) — земля загорается после
    /// взрыва с типом урона `flame`, и горит [`GROUND_FLAME_TURNS`] ходов.
    ///
    /// Воспроизведён ЦЕЛИКОМ, конвейер оригинала по шагам:
    ///
    /// 1. **семя** — `sub_52CA00`: `sub_40E9F0(*a1, a1[1])` + границы `[dword_70FC4C+4]/[+8]`;
    ///    здесь [`Grid::world_to_hex`]. Мимо сетки — тихий выход, огня нет;
    /// 2. **диск** — [`fire_disc`]: волна BFS с предикатом `sub_55AB90` (границы; ребро
    ///    < 80 [`hex::edge_passable`]; `z_to − z_seed < ` [`DISC_HEIGHT_OVER_SEED`];
    ///    `z_to − z_from < ` [`DISC_STEP_RISE`]; евклидов диск
    ///    `(x−x0)² + (y−y0)² < radius²` по центрам клеток);
    /// 3. **клинья** — [`fire_wedges`]: повторный обход готового поля (`sub_528E70`); для каждой
    ///    свободной клетки — 6 ЦИКЛИЧЕСКИХ ПАР соседей одного кольца `(i, i+1 mod 6)`, годна
    ///    пара, если обе клетки в диске и обе свободны → тройка `{A, B, center}`;
    /// 4. **выборка** — [`sample_wedges`]: `budget = (int)(radius·0.8 + 1.0)` клиньев
    ///    (`sub_529180`), попыток `1.5 × число клиньев`, случайный индекс `sub_510C20`,
    ///    дедуп 12 байт `sub_52A8B0`;
    /// 5. **RiskSite на клин** (`sub_52E7A0`): `play_at("ground_flame")` в ЦЕНТРОИДЕ тройки
    ///    с множителем [`CENTROID_THIRD`], z — высота земли под центроидом (`sub_5229B0`),
    ///    счётчик [`GROUND_FLAME_TURNS`], `cell+0x2C` всех трёх клеток → сайт
    ///    ([`Self::fire_by_cell`]), `amount` (RiskSiteImp+4 — см. [`GroundFire`]).
    ///
    /// Возвращает, сколько клиньев зажглось.
    // Параметры после `now` — вход поджига из ядра взрыва: `radius` = радиус взрыва
    // (`+0x18` блока параметров), `amount` = сырая сумма flame-пары (`sub_430BD0`); сетка и
    // ГСЧ сцены — диск и выборка у оригинала читают глобальную таблицу и общий `rand()`.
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
                turns: GROUND_FLAME_TURNS,
                cells: wedge,
                amount,
            });
        }
        chosen.len()
    }

    /// Сколько клиньев горящей земли живо.
    #[must_use]
    pub fn ground_fire_count(&self) -> usize {
        self.ground_fires.len()
    }

    /// Спрайты кадра, сгруппированные по имени материала — вход рендера
    /// (`GpuLevel::set_event_effect_sprites`). Порядок материалов и порядок эффектов внутри
    /// материала — порядок порождения, как у статического прохода.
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

    /// Шаги 2–4 фабрики: по каждому слою системы — `switch` по type id, `operator new`,
    /// ctor(from, to, params), регистрация в живом списке под ОДНИМ ключом.
    ///
    /// §1: слой порождается, только если (а) type id слоя входит в набор перегрузки
    /// [`PlayRoute::allows`] и (б) класс реализован портом. Оба молчания — как у оригинала.
    ///
    /// `true`, если хоть один слой породился.
    // Параметр `route` + пара точек + ключ: сигнатура повторяет тело фабрики оригинала, дробить
    // её на структуру -- перестройка, а не перенос.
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
        // Системы с ПУСТОЙ колонкой Effect names берут слои из
        // фиксированного состава перегрузки оригинала (у `hit_medikit` число 2, имён
        // нет; состав — RotateSpotEffect2 + MarkEffect — аудит TD-E01). Нереализованный
        // класс молчит: «нет класса — нет слоя», как у оригинала на своей перегрузке.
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
        // [ДИЗ] `sub_49CE60` case 20: направление DirectSparkles -- нормализованная разность
        // `(to - from)`; её же получают LineEffect/ShootSmokeEffect. Вырожденная разность
        // (одноточечный вызов) даёт нулевое направление.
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
                // «Слой с id, которого нет в наборе перегрузки, молча не порождается» (§1).
                continue;
            }
            if !ParticleSystem::implements_class(&def.class) {
                continue;
            }
            // z-сдвиги фабрики `sub_49CE60`. они принадлежат ИМЕННО «посадке на
            // землю» -- разрушение (`sub_4A0790`) получает центр AABB части КАК ЕСТЬ, без
            // сдвигов и без приземления. сдвиги делятся на два семейства по опорной
            // точке ([ДИЗ] таблица switch'а `0x49E700`, случаи):
            // * кейсы 2 (+0.2) и 12 (+0.8) читают СЫРУЮ точку (`[ebp+0x10]` = аргумент тханка);
            // * кейсы 11/27/33 (+[`GROUND_PLAY_ARG`] = 1.7: `0x49E09C`/`0x49D380`/`0x49E1C9`)
            //   и 31 (+0.1, `0x49DC63` + константа `0x682D40`) читают ПОСАДОЧНУЮ точку
            //   (`[ebp+0x14]`) — у порта `from` уже посажен, прибавляем сдвиг к нему.
            // Кейсы 11/27/33 портом пока не реализуются как классы — сдвиг записан, чтобы
            // будущая реализация не могла о нём забыть.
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
            // birth-шов трассера: `now` уходит в `LineSystem` как момент рождения —
            // у оригинала штрих стартует первым апдейтом после спавна (`sub_4DEB20`).
            let Some(system) =
                ParticleSystem::from_def(def, shifted_origin, to, self.density, self.seed, now)
            else {
                continue;
            };
            // Материал слоя. У много-кадровых декалей (`blackmark,blackmark1,...`,
            // `blood_spot,blood_spot2,blood_spot3`) кадр ВЫБИРАЕТСЯ жребием
            // ([`MarkSystem::frame_material`]; у оригинала кадр декали — свой на каждое
            // пятно, «красные пятна каждый раз ОДИНАКОВЫЕ» — дефект прежнего «всегда первый»).
            // Бросок делается ТОЛЬКО когда кадров больше одного: одно-кадровая декаль жребий
            // не крутит, поток не сдвигается. Рендеру достаётся выбранный кадр; все кадры
            // списка заранее разрешены в материалы ([`EffectTable::particle_materials`]).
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
                // W3.3: материал динамического света -- ЗАШИТАЯ строка `"dynlight"` слота 10
                // оригинала (`sub_4EB390`), колонка материала слоя игнорируется (у 27 из 28
                // шипнутых строк она пуста); заранее разрешается в
                // [`EffectTable::particle_materials`].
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

    /// Вставка БЕЗ вытеснения — живой список оригинала
    /// (`0x4A2490`, RB-дерево) верхней границы не имеет, и прежний порт-лимит 48 вытеснял
    /// старейший эффект, меняя насыщенные сцены. Вытеснения больше нет; единственный ресурсный
    /// предел — спрайт-пул рендера, и он обрезает только СПРАЙТЫ кадра, не логическое время.
    fn push(&mut self, live: LiveEffect) {
        self.live.push(live);
    }
}

/// ≙ `sub_55C1F0` → `sub_559D30`: волна BFS от семени с предикатом `sub_55AB90`,
/// пишущая «расстояние от семени» в каждую клетку диска (оригинал пишет `cell+12` прямо в
/// глобальную таблицу; порт держит карту рядом, чужие данные не трогая).
///
/// Предикат (расшифровка [ДИЗ `0x55AB90..0x55AC74`], блок параметров строит `sub_55C020`):
/// границы грида; ребро ИЗ текущей клетки в `dir` < 80 ([`hex::edge_passable`], тот же порог,
/// что у поиска пути); `z_to − z_seed < ` [`DISC_HEIGHT_OVER_SEED`]; `z_to − z_from < `
/// [`DISC_STEP_RISE`]; `(x_to − x0)² + (y_to − y0)² < radius²` — евклидов диск по центрам
/// клеток. Сравнения оригинала «принять, пока `this[k] > разность`» переписаны в «отвергнуть,
/// пока `разность >= порога`» — эквивалент при отсутствии NaN.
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
            // this[0] > z_to − z_seed — опровергнуто разведкой значение порога: 3.0f, не 0.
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

/// ≙ `sub_528E70`: повторный обход ГОТОВОГО поля диска — волна от семени к бОльшим
/// дистанциям, и для каждой клетки — клинья. Слот `dir` кандидата получает сосед с
/// `dist >=` дистанции клетки: РАВНЫЙ (тот же кольца, [ДИЗ] ветка `v21 == v45`) ИЛИ БОЛЬШИЙ
/// (следующее кольцо — слот заполняется [ДО И] пуша волны, ветка `else` в `v21 <= v45`).
/// ⚠️ Кандидаты «только `==`» ломают картину: на плоской земле у клетки того же кольца
/// соседи-кольцовцы сидят в слотах через один, циклическая пара `(i, i+1)` не сходится, и
/// огонь не зажигался бы нигде, кроме изломов волн у стен. Из кандидатов берутся
/// 6 ЦИКЛИЧЕСКИХ ПАР `(i, i+1 mod 6)`; пара годна, если обе клетки в диске и обе свободны
/// (`cell+44 == 0` ≙ `!is_occupied`), как и центр. Тройка = `[A, B, центр]` —
/// 12-байтовая запись оригинала, три указателя клеток.
///
/// ⚠️ Оригинал пушит клетку следующего кольца с КАЖДОГО из нескольких предшественников и
/// обрабатывает её повторно, регенерируя те же клинья (они детерминированы: поле диска и
/// занятость при сборке не меняются); дедуп выборки `sub_52A8B0` повторы съедает. Порт
/// ставит клетку в очередь один раз — множество клиньев то же самое, работа линейна.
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

/// ≙ `sub_529180`: выбрать из пула клиньев `budget = (int)(radius·0.8 + 1.0)`
/// СЛУЧАЙНЫХ без повторов. Попыток ровно `(int)(1.5 × число клиньев)`; попытка тратится на
/// каждом обороте (в том числе на дубликат — `sub_52A8B0` сравнивает 12 байт с уже
/// выбранными), бюджет — только на успех; индекс — uniform `sub_510C20` ≙
/// [`Lehmer::next_below`].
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

/// ≙ `sub_52D1A0`: точка эффекта клина. x/y — центроид тройки
/// `(A + B + C) * [`CENTROID_THIRD`]` (сумма, потом множитель — порядок оригинала), z —
/// высота земли под центроидом (`sub_5229B0`); центроид вне сетки (ребро диска у края карты)
/// берёт запасной z — высоту земли под точкой взрыва.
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
/// Это НЕ эффект: отдельный корень `EffectPlayer` (vtable `0x697DB8`, 5 слотов), объект `0x1C`
/// байт, который `ShootManager::init` (`sub_5BA9C0`) заводит на выстрел и наполняет ДВУМЯ
/// строками предмета: `+4` = `item+140` (**`hit_effect`**), `+16` = `item+152`
/// (**`trace_effect`**). Раскладка доказана дизассемблером парсера `sub_53DE10`
/// (`0x53e20e mov eax,[0x70420c]` → `lea ecx,[esi+0x8c]` = `+140` = `hit_effect`;
/// `0x53e1ec mov eax,[0x704204]` → `lea ecx,[esi+0x98]` = `+152` = `trace_effect`).
///
/// ⚠️ Порядок полей ОБРАТЕН порядку колонок TSV (`col 17 trace → +152`, `col 18 hit → +140`);
/// перепутать — рисовать трассер в точке попадания.
pub struct ShotEffects;

impl ShotEffects {
    /// `sub_5B9D60` — слот 1: код исхода `rec+80` в имя системы.
    ///
    /// `2/3/4` → строка A (эффект попадания, `hit_effect`); `5` → захардкоженное `"hit_shield"`;
    /// `0/1` и default → **пустая строка** (не играть ничего).
    #[must_use]
    pub fn name_for(code: u8, hit_effect: &str) -> &str {
        match code {
            2..=4 => hit_effect,
            5 => "hit_shield",
            _ => "",
        }
    }
}

/// Код исхода «пуля дошла до СУЩНОСТИ».
///
/// ⚠️ У порта поля `rec+80` нет вовсе: [`crate::logic::attack`] отдаёт «попал/не попал», а какой
/// из кодов `2/3/4` трасса выдаёт для живой цели — UNRESOLVED (`sub_5BA6B0` различает `3` = цель
/// ушла из реестра и `4` = объекта нет). Выбор здесь **не может изменить поведение**: все три кода
/// дают одно и то же имя. Промах играет код `0`, то есть ничего.
pub const OUTCOME_HIT_ENTITY: u8 = 3;
