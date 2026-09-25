//! Событийные визуальные эффекты: менеджер, которого у порта не было (`0x4A2490`, `0x49BF30`).
//!
//! До этого модуля бой в порте был визуально нем: урон считался, тело умирало, граната
//! взрывалась — а на экране не появлялось ничего. Разведка — `docs/audit/recon-combat-effects.md`.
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

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::effect_table::EffectTable;
use super::particles::{MarkSystem, ParticleSprite, ParticleSystem};
use crate::logic::grid::{Grid, EDGES};
use crate::logic::hex;
use crate::logic::rng::Lehmer;

/// Имя системы «кровавый след», **захардкоженное в оригинале** (`sub_49E780`).
///
/// Одна из ровно ДВУХ строк, зашитых во всё семейство эффектов; всё остальное приходит из данных.
/// Первый слой этой системы обязан иметь type id `43` (`MeatEffect`), иначе `sub_49E780` выходит.
pub const FRESH_MEAT: &str = "fresh_meat";

/// ⭐ Кровь (симптом владельца «фонтанов крови нет вовсе»): имена систем из данных КДР
/// (`3DEffects.txt`), которые бой за тело зовёт по контрактам разведки. Обе — системы
/// `ShootSmokeEffect` (id 26, фонтан): `hit_large_blood` играет хвост `sub_49E780`
/// ([`EffectManager::play_fresh_meat`]'s caller), `hit_small_blood`/`hit_medium_blood` —
/// колонка `hit_effect` патрона, приходящая сюда через [`PlayRoute::TwoPoint`].
pub const HIT_LARGE_BLOOD: &str = "hit_large_blood";

/// ⭐ Декаль смерти ([ДИЗ] `sub_546CC0` — «большое пятно крови», материал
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
/// ⚠️ Разведка (`docs/audit/2026-09-09-kdr50-fire-disc-and-damage.md` §1) читала этот порог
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
/// ⭐ TD-E02 (KDR-147 волна 6): **назначение установлено** — это z-сдвиг ПОСАДОЧНОЙ точки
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

/// ⭐ TD-E03 (KDR-147 волна 6): живой список менеджера НЕ ИМЕЕТ верхней границы —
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
/// ⭐ TD-E01: фиксированный состав слоёв систем с пустой колонкой Effect names.
/// Пока один член — лечение; прочие пустоимённые (`hit_blood_spot`, …) вносятся
/// своей разведкой (волна 6), не по догадке.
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

/// ⭐ P7 (KDR-147) ≙ ответ `sub_49F010` без порождения слоёв: **абсолютное время прилёта** по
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
            // ⭐ W3.1 `TailEffect`: скорость -- колонка 2 (case 9: `sqrt(dist²)/v130 + eps`,
            // eps-глобал `dword_70D960` не переносится -- как и у case 1).
            9 => def.param(2),
            // ⭐ W3.2 `ShineSpotEffect`: скорость -- колонка 1 (case 7: `sqrt(dist²)/
            // дескриптор+32`, т.е. params[1] = `VelFactor`; тот же eps-глобал).
            7 => def.param(1),
            // ⭐ W3.3 `LineDLightEffect`: скорость -- колонка 4 (case 0x19: `sqrt(dist²)/
            // карта[25][2]`, т.е. params[4] = `VelFactor` за колонками Radius/R/G/B).
            25 => def.param(4),
            // ⭐ W3.4 `RotateSpotEffect`: скорость -- колонка 4 (case 0xB: `sqrt(dist²)/
            // пак[12]`, параметры с +28: params[4] = `VelFactor` за парой радиусов из
            // одной ячейки params[3]; тот же eps-глобал).
            11 => def.param(4),
            // ⭐ W3.8 `SpangleEffect`: скорость -- колонка 1 (case 8: `sqrt(dist²)/пак[32]`,
            // т.е. params[1] = `VelFactor`; тот же eps-глобал).
            8 => def.param(1),
            // ⭐ W3.10 `LensFlareEffect`: скорость -- колонка 2 (case 0x11: `sqrt(dist²)/пак[36]`,
            // т.е. params[2] = `VelFactor` за колонками Size/Distance; тот же eps-глобал).
            17 => def.param(2),
            // ⭐ W3.7 `TailCircleEffect`: скорость -- колонка 2 (case 0x1C: общий с case 9
            // ctor `sub_4E4A10`, `sqrt(dist²)/VelFactor + eps`).
            28 => def.param(2),
            // ⭐ W3.6 `TailParabolaEffect`: скорость -- колонка 2 (case 0xA: общий с
            // case 9/28 ctor `sub_4E4A10`, `sqrt(dist²)/VelFactor + eps`).
            10 => def.param(2),
            // ⭐ W3.5 `TracerLineModel` и ⭐ W3.6 `TracerParabolaModel`: скорость --
            // колонка 0 (case 0x26/0x27: первый параметр за парой skel/skin --
            // `VelFactor`; тот же eps-глобал).
            38 | 39 => def.param(0),
            // ⭐ W3.11 `LineBallEffect`: скорость -- колонка 3 (case 0x1B:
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
// ⭐ KDR-48 §1: у оригинала СЕМЬ фабрик-перегрузок `play`, и у каждой СВОЙ набор поддерживаемых
// type id. «Одного switch 1..44 нет»: слой с id, которого НЕТ в наборе вызванной перегрузки,
// молча не порождается (`sub_49BF30` п.1: нет системы — тихий выход).
// ═══════════════════════════════════════════════════════════════════════════════════════════

/// Наборы type id фабрик-перегрузок ([ДИЗ] `docs/audit/2026-09-09-kdr48-effect-classes-and-tech-
/// death.md` §1). Все списки сняты со switch'ей соответствующих функций.
///
/// ⭐ TD-E01 (KDR-147 волна 6): два из наборов ПРОВЕРЕНЫ по jump-таблицам бинаря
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

    /// ⭐ KDR-145: `sub_4A0790` — фабрика разрушения объекта. Набор её switch'а (id 2, 3, 4,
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
    /// ⭐ KDR-145: `sub_4A0790` — разрушение объекта уровня ([`OverloadIds::DESTRUCT`]).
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

    /// ⭐ P7 (KDR-147): концы двухточечной системы (`from`, `to`) — тестовый шов «куда смотрит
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
    /// ⭐ KDR-48: момент рождения (часы менеджера) — точка отсчёта [`Self::life_time`].
    born: f32,
    /// ⭐ KDR-48: колонка `LifeTime` разового эффекта ([`ParticleSystem::life_time`]); по её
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
        // ⭐ KDR-48: разовый эффект кончается по своей `LifeTime` (слот 4 `FlashEffect` и
        // соседей: `this+22` ctor'а `sub_4EA0B0`), а `MeatEffect` -- по своему правилу
        // «время вышло И капли иссякли» (`this+184`).
        if let Some(life) = self.life_time {
            if now - self.born > life {
                self.finished = true;
            }
        }
        // ⭐ W3.1: порядок слота 1 оригинала -- СНАЧАЛА тело тика (эмиссия и смертный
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

    /// ⭐ P7 (KDR-147): концы двухточечной системы (`from`, `to`) — тестовый шов «куда смотрит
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
    /// ⭐ Отдельный счётчик жребия кадров много-кадровых декалей ([`MarkSystem::frame_material`],
    /// «красные пятна каждый раз ОДИНАКОВЫЕ»). Не общий `seed` нарочно: шаг по нему сдвигал бы
    /// семена всех ПОСЛЕДУЮЩИХ слоёв той же системы (и всей следующей), меняя картинную
    /// случайность взрывов, к кадру декали отношения не имеющую. Тот же LCG, что и у `seed`,
    /// свой поток.
    frame_seed: u32,
    /// Горящая земля: по одному клину на RiskSite (`sub_52E7A0`), с собственным счётчиком ходов,
    /// тройкой клеток и величиной урона — см. [`GroundFire`].
    ground_fires: Vec<GroundFire>,
    /// ⭐ KDR-50: пер-клеточное поле горящей земли ≙ `cell+0x2C` оригинала (`sub_52E7A0` пишет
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
    /// ⭐ KDR-48: `to` больше не игнорируется. Двухточечные классы строятся по паре:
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

    /// ⭐ P7 (KDR-147) ≙ `sub_49F010` в месте приёма `sub_5BA230` (`0x5BA33D` слот 3,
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

    /// ⭐ ≙ `sub_49BF30` — «настоящая» двухточечная `play(name, from, to)`: эффект патрона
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

    /// ⭐ P7 (KDR-147), тестовый шов: концы живых ДВУХТОЧЕЧНЫХ систем (`LineEffect`) в порядке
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
    /// ([`GROUND_PLAY_ARG`] — ⭐ TD-E02: смысл установлен, это z-сдвиг ПОСАДОЧНОЙ точки
    /// для кейсов 11/27/33 switch'а `0x49CE60`). ⇒ класть взрыв в исходную точку удара —
    /// расхождение с оригиналом.
    ///
    /// ⭐ KDR-48: маршрут [`PlayRoute::Ground`] ([`OverloadIds::GROUND`]) — единственный путь,
    /// который порождает вспышки (29/32), искры (3/4/20) и огонь с дымом (14/15). z-сдвиги слоёв
    /// (+0.2 у `GrenadeEffect`, +0.8 у `ExplosionSmokeEffect` на СЫРОЙ точке; +[`GROUND_PLAY_ARG`]
    /// у 11/27/33 и +0.1 у `MarkEffect` на ПОСАДОЧНОЙ — TD-E02) применяются при спавне.
    ///
    /// ⭐ TD-E02: полный аргумент `to` — вторая точка перегрузки `sub_49CE60`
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

    /// ⭐ KDR-145: `sub_4A0790` — визуал разрушения объекта уровня. От «посадки на землю»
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
    /// ⭐ KDR-48: маршрут [`PlayRoute::LongLived`] ([`OverloadIds::LONG_LIVED`]) — набор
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
    /// ⭐ Контракт разведки (`sub_584C60` слот 0 → `sub_547130` → `sub_49E780`): вызов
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

    /// ⭐ KDR-50: величина урона, который ждёт тело на ЭТОЙ клетке, — чтение `cell+0x2C` ≙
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
    /// ⭐ KDR-50: воспроизведён ЦЕЛИКОМ, конвейер оригинала по шагам:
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
    /// ⭐ KDR-48 §1: слой порождается, только если (а) type id слоя входит в набор перегрузки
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
        // ⭐ TD-E01/D20: системы с ПУСТОЙ колонкой Effect names берут слои из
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
            // z-сдвиги фабрики `sub_49CE60`. ⭐ KDR-145: они принадлежат ИМЕННО «посадке на
            // землю» -- разрушение (`sub_4A0790`) получает центр AABB части КАК ЕСТЬ, без
            // сдвигов и без приземления. ⭐ TD-E02: сдвиги делятся на два семейства по опорной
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
            // ⭐ birth-шов трассера: `now` уходит в `LineSystem` как момент рождения —
            // у оригинала штрих стартует первым апдейтом после спавна (`sub_4DEB20`).
            let Some(system) =
                ParticleSystem::from_def(def, shifted_origin, to, self.density, self.seed, now)
            else {
                continue;
            };
            // Материал слоя. ⭐ У много-кадровых декалей (`blackmark,blackmark1,...`,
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
                // ⭐ W3.3: материал динамического света -- ЗАШИТАЯ строка `"dynlight"` слота 10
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

    /// Вставка БЕЗ вытеснения — ⭐ TD-E03 (KDR-147 волна 6): живой список оригинала
    /// (`0x4A2490`, RB-дерево) верхней границы не имеет, и прежний порт-лимит 48 вытеснял
    /// старейший эффект, меняя насыщенные сцены. Вытеснения больше нет; единственный ресурсный
    /// предел — спрайт-пул рендера, и он обрезает только СПРАЙТЫ кадра, не логическое время.
    fn push(&mut self, live: LiveEffect) {
        self.live.push(live);
    }
}

/// ⭐ KDR-50 ≙ `sub_55C1F0` → `sub_559D30`: волна BFS от семени с предикатом `sub_55AB90`,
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

/// ⭐ KDR-50 ≙ `sub_528E70`: повторный обход ГОТОВОГО поля диска — волна от семени к бОльшим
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

/// ⭐ KDR-50 ≙ `sub_529180`: выбрать из пула клиньев `budget = (int)(radius·0.8 + 1.0)`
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

/// ⭐ KDR-50 ≙ `sub_52D1A0`: точка эффекта клина. x/y — центроид тройки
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Шипнутые строки `3DEffects.txt`, скопированные дословно (описания заменены заглушкой —
    /// колонка CP1251 портом не читается).
    const TABLE: &str = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
ground_flame\tdesc\t1\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=0.05\tVelZ=0.2\tSizeBegin=0.04\tSizeRnd=0.03\tSizeRange=0.008\tLifeTime=3.8\tTurnsNum=-1\tReduceTime=4.0\n\
hit_huge_g_explosion_fire\tdesc\t11\n\
\t\t\tSmokeEffect\tsmoke\t\t0\tBirthRange=0.06\tVel=0.07, 0.07, 7.0\tAccel=-0.05, -0.05, -0.08\tSizeBegin=0.2\tSizeRnd=0.2\tSizeRange=0.4\tLifeTime=3.0\tMaxPartNum=50\tTurnsNum=0\tReduceTime=2.0\tbExp=0\n\
\t\t\tSparkleEffect\thit_grenade_grit\t\t\tVel=60.0, 60.0, 60.0\tAccel=-8.0, -8.0, -10.0\tSizeBegin=0.08\tSizeRnd=0.08\tSizeRange=0.03\tLifeTime=0.2\tPartNum=10\tbFull=0\n\
\t\t\tMarkEffect\tblackmark\t\t\tRadius=4.0\tdmark\tColor=1.0, 1.0, 1.0\tLifeTime=200.0\tSwitchTime=1.0\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=2.8\tVelZ=3.8\tSizeBegin=0.4\tSizeRnd=0.4\tSizeRange=0.3\tLifeTime=3.0\tTurnsNum=0\tReduceTime=3.0\n\
hit_small_sparks\tdesc\t3\n\
\t\t\tDirectSparkles\thit_spark\tstuff/ricoshot_00\t0\tSeqNum=10\tPartNum=1\tVelDisp=0.9, 0.9, 1.8\n\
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

    /// ⭐ P7 (KDR-147): синтетика для порядка слоёв — `LineEffect` (реализованный полётный)
    /// и `LightningEffect` (id 37, ветка нуля), в обоих порядках, плюс голая молния.
    /// Строки-слии шипнутой `trace_lightning`/`trace_long_line_*` скопированы по составу.
    const P7_ORDER_TABLE: &str = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
trace_line_then_lightning\tdesc\t2\n\
\t\t\tLineEffect\ttracer_red_line\t\t1\tLength=1.0\tWidthFirst=0.05\tWidthSecond=0.08\tVelFactor=50.0\n\
\t\t\tLightningEffect\ttracer_lightning\t\t0\tBranchNum=3\tSegmentLength=2.0\tWidth=0.3\tLifeTime=1.0\n\
trace_lightning_then_line\tdesc\t2\n\
\t\t\tLightningEffect\ttracer_lightning\t\t0\tBranchNum=3\tSegmentLength=2.0\tWidth=0.3\tLifeTime=1.0\n\
\t\t\tLineEffect\ttracer_red_line\t\t1\tLength=1.0\tWidthFirst=0.05\tWidthSecond=0.08\tVelFactor=50.0\n\
trace_lightning\tdesc\t1\n\
\t\t\tLightningEffect\ttracer_lightning\t\t0\tBranchNum=3\tSegmentLength=2.0\tWidth=0.3\tLifeTime=1.0\n";

    /// ⭐ P7 (KDR-147), контракт §6.1: реализованный трассер отвечает `now + dist/VelFactor`,
    /// и это АБСОЛЮТНОЕ время — приёмник (`sub_5BA230`, поле `+0x4C`) второй раз `now`
    /// не прибавляет.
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
        // Трассер при этом и РИСУЕТСЯ: «что нарисовано» и «сколько летит» не расходятся.
        assert_eq!(manager.live_systems(), vec!["trace_small_line_orange"]);
        // И его концы читаются швом: from → to ровно те, что подали.
        assert_eq!(manager.debug_line_ends(), vec![(from, to)]);
    }

    /// ⭐ W3.1: `TailEffect` (id 9) входит ТОЛЬКО в набор выстрельной перегрузки `sub_49F010`
    /// ([`OverloadIds::SHOT`]; в GROUND/TWO_POINT/LONG_LIVED/DESTRUCT его нет) и отвечает свой
    /// полёт `dist/VelFactor` из колонки 2 (case 9 фабрики: `sqrt(dist²)/v130 + eps`).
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
        // Выстрел: слой порождён, прилёт = now + dist/30 (eps `dword_70D960` не переносится,
        // как и у LineEffect).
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
            sprites.iter().any(
                |(material, group)| material == "tracer_gray_rocket_smoke" && !group.is_empty()
            ),
            "хвост дымит: {sprites:?}"
        );
        manager.tick(10.0);
        assert!(
            manager.is_empty(),
            "после полёта и жизни затяжек эффект снят слотом 4"
        );

        // «Посадка на землю» (GROUND) и двухточечный (TWO_POINT) маршруты id 9 не порождают:
        let mut ground = EffectManager::new(1.0);
        assert!(ground
            .play_ground(&table(), "trace_small_tail_gray", from, to, 0.0, 0.0)
            .is_none());
        assert!(ground.is_empty());
    }

    /// ⭐ W3.2: `ShineSpotEffect` (id 7) входит ТОЛЬКО в выстрельную перегрузку `sub_49F010`
    /// ([`OverloadIds::SHOT`]) и отвечает полёт `dist/VelFactor` из колонки 1 (case 7
    /// фабрики: `sqrt(dist²)/дескриптор+32 + eps`).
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
        // Прилёт = now + dist/80 (eps `dword_70D960` не переносится, как и у case 1).
        let arrival = manager.play_shot(&table(), "trace_large_line_fiery", from, to, 2.0);
        assert!(
            (arrival - (2.0 + 80.0 / 80.0)).abs() < 1e-4,
            "now + dist/VelFactor: {arrival}"
        );
        // Оба слоя системы живы — по записи на слой (пятно + свет), как у оригинала:
        // каждый слой = свой объект-эффект в живом списке (`sub_49BF30`).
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

    /// ⭐ W3.3: `LineDLightEffect` (id 25) -- тоже выстрельный (SHOT), полёт `dist/VelFactor`
    /// из колонки 4 (case 0x19: `sqrt(dist²)/карта[25][2] + eps` — за колонками Radius/R/G/B),
    /// а материал слоя -- ЗАШИТАЯ строка `"dynlight"` слота 10 (`sub_4EB390`): пустая колонка
    /// материала 27 из 28 шипнутых строк не мешает свету рисоваться.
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
        // Оба слоя системы с VelFactor=80: прилёт одинаковый; ПОСЛЕДНИЙ полётный слой
        // (LineDLight) выигрывает перезапись ответа.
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
        // Группы с ПУСТЫМ именем материала нет и быть не должно.
        assert!(
            sprites.iter().all(|(material, _)| !material.is_empty()),
            "пустой материал не рисуется: {sprites:?}"
        );
    }

    /// ⭐ W3.4: `RotateSpotEffect` (id 11) -- выстрельный И наземный (SHOT + GROUND с
    /// z+1.7), полёт `dist/VelFactor` из колонки 4 (case 0xB фабрики: за парой радиусов),
    /// рисуется материалом слоя кольцами билбордов.
    #[test]
    fn a_rotate_spot_tracer_answers_its_flight_and_draws_both_routes() {
        assert!(OverloadIds::SHOT.contains(&11), "id 11 входит в SHOT");
        assert!(OverloadIds::GROUND.contains(&11), "id 11 входит в GROUND");

        let mut manager = EffectManager::new(1.0);
        let from = [0.0, 0.0, 1.0];
        let to = [80.0, 0.0, 1.0];
        // Прилёт = now + dist/40 (eps `dword_70D960` не переносится, как и у case 1).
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

        // GROUND-маршрут тоже порождает пятно (посадка с z+1.7 -- spawn_with_key).
        let mut ground = EffectManager::new(1.0);
        assert!(ground
            .play_ground(&table(), "trace_shot_white", from, to, 0.0, 0.0)
            .is_some());
        assert!(!ground.is_empty());
    }

    /// ⭐ W3.8: `SpangleEffect` (id 8) -- только выстрельный (SHOT), полёт `dist/VelFactor`
    /// из колонки 1 (case 8 фабрики: `sqrt(dist²)/пак[32] + eps`), искры рисуются
    /// материалом слоя.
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
            sprites.iter().any(
                |(material, group)| material == "tracer_explosive_spangle" && !group.is_empty()
            ),
            "искры летят: {sprites:?}"
        );
        // После прилёта эффект снят слотом 4.
        manager.tick(3.5);
        assert!(manager.is_empty());
    }

    /// ⭐ W3.10: `LensFlareEffect` (id 17) -- только выстрельный (SHOT), полёт
    /// `dist/VelFactor` из колонки 2 (за Size/Distance), блик рисуется материалом слоя.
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

    /// ⭐ W3.7: `TailCircleEffect` (id 28) -- ЕДИНСТВЕННЫЙ класс всех четырёх наборов
    /// (SHOT+GROUND+TWO_POINT+DESTRUCT); полёт `dist/VelFactor` из колонки 2. Двухточечный
    /// маршрут оригинала (`sub_49BF30` case 0x1C) порождает ДВА метровых объекта
    /// туда-обратно -- у порта вызова нет (набор TWO_POINT записан для полноты).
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

    /// ⭐ W3.6: `TailParabolaEffect` (id 10) -- выстрельный (SHOT), полёт `dist/VelFactor`
    /// из колонки 2; затяжки дымят по баллистической дуге.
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
            sprites.iter().any(
                |(material, group)| material == "tracer_gray_rocket_smoke" && !group.is_empty()
            ),
            "дым по дуге: {sprites:?}"
        );
    }

    /// ⭐ W3.5/W3.6: модельные трассеры (id 38/39) -- выстрельные (SHOT), полёт
    /// `dist/VelFactor` из колонки 0 за парой skel/skin. Меш -- [ВЫВ] (не в спрайтовом
    /// проходе), полёт/конец наблюдаемы менеджером.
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
            "[ВЫВ]: меш не в спрайтах"
        );
        manager.tick(4.5);
        assert!(manager.is_empty(), "прилёт -- эффект снят слотом 4");
    }

    /// ⭐ W3.11: `LineBallEffect` (id 27) -- выстрельный слой «шаров электрической
    /// линии»: прилёт `now + dist/VelFactor` из колонки 3 (за Length/Width/PartLifeTime),
    /// шары рефорнятся в сегменте за головой и снимаются прилётом.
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
                .any(|(material, group)| material == "tracer_electric_line_ball"
                    && !group.is_empty()),
            "шары летят: {sprites:?}"
        );
        manager.tick(3.0);
        assert!(manager.is_empty(), "прилёт -- эффект снят");
    }

    /// ⭐ P7 (KDR-147), контракт §6.1: переменная ответа ПЕРЕЗАПИСЫВАЕТСЯ при проходе слоёв —
    /// последний полётный слой выигрывает, это НЕ максимум; id 36/37 перезаписывают нулём;
    /// нет системы — ноль.
    #[test]
    fn play_shot_overwrites_the_answer_per_layer_and_answers_zero_without_a_system() {
        let mut manager = EffectManager::new(1.0);
        let from = [1.0, 1.0, 1.0];
        let to = [11.0, 1.0, 1.0]; // 10 юнитов, у Line VelFactor=50 → полёт 0.2 c
                                   // Молния ПОСЛЕДНЯЯ: её ноль перезаписывает полёт линии — никакой «максимум».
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

    /// Пресеты — это НЕ имена классов: 13 из 44 одноимённого класса не имеют, а неизвестное имя
    /// даёт `0`. Три опорные точки таблицы `sub_4CA8F0` плюс граница.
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

    /// `sub_5BA3B0`: пустое имя и **прочерк** одинаково значат «не играть». Прочерк — штатное
    /// значение колонок эффектов, и без этой проверки он стал бы искомым ключом.
    #[test]
    fn a_dash_is_as_silent_as_an_empty_column() {
        assert!(!playable(""));
        assert!(!playable("-"));
        assert!(playable("hit_small_sparks"));
    }

    /// Ненайденный ключ — тихий выход, ровно как у `spc_camera` в шипнутых данных.
    #[test]
    fn an_unknown_system_plays_nothing_and_says_nothing() {
        let mut manager = EffectManager::new(1.0);
        assert!(manager
            .play(&table(), "spc_camera", [0.0; 3], [1.0; 3], 0.0)
            .is_none());
        assert!(manager.is_empty());
        // ...и то же самое для прочерка и пустого имени.
        assert!(manager
            .play(&table(), "-", [0.0; 3], [1.0; 3], 0.0)
            .is_none());
        assert!(manager
            .play(&table(), "", [0.0; 3], [1.0; 3], 0.0)
            .is_none());
    }

    /// **KDR-48 §1**: система, чьи id не входят в набор вызванной перегрузки, молчит. Ровно
    /// `hit_small_sparks` из пути ПОПАДАНИЯ ([`PlayRoute::Shot`]): `DirectSparkles` (20) и
    /// `MarkEffect` (31) в наборе `sub_49F010` отсутствуют, хотя оба класса портом реализованы.
    #[test]
    fn a_system_whose_ids_are_outside_the_shot_overload_spawns_nothing() {
        let mut manager = EffectManager::new(1.0);
        // Путь попадания: искры и след НЕ порождаются, хотя классы живы.
        assert!(manager
            .play(&table(), "hit_small_sparks", [0.0; 3], [1.0; 3], 0.0)
            .is_none());
        assert!(manager.is_empty());
        // ...а через TwoPoint (`sub_49BF30`, набор содержит 20 и 31) -- порождаются.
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

    /// **KDR-48 §1, второе правило**: `FlashEffect` (29) НЕ порождается из выстрельного пути
    /// (`sub_49F010`), но порождается из «посадки на землю» (`sub_49CE60`) -- взрыв виден,
    /// попадание вспышки не даёт.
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

    /// `sub_49E780` -- свежее мясо: без набора id, но первый слой обязан быть id 43. Теперь
    /// класс `MeatEffect` реализован, и кровь РИСУЕТСЯ (шаг D3 закрыт).
    #[test]
    fn fresh_meat_plays_through_its_own_route_and_draws_meat_drops() {
        let table = table();
        let mut manager = EffectManager::new(1.0);
        // Через LongLived-перегрузку (`play_at`) -- 43 не в наборе `sub_49EA10`: молчит.
        manager.play_at(&table, FRESH_MEAT, [0.0; 3], 0.0);
        assert!(manager.is_empty());
        // Свой маршрут `sub_49E780` -- порождает, и капли с гравитацией уходят вниз. Вызов
        // двухточечный: from = точка попадания, to = позиция жертвы (z = земля + 1.0, строят
        // его вызывающие `sub_584C60`/`sub_547130`).
        assert!(manager
            .play_fresh_meat(&table, [1.0, 2.0, 3.0], [2.0, 2.5, 4.0], 0.0)
            .is_some());
        assert_eq!(manager.live_systems(), vec![FRESH_MEAT]);
        // Капли рождаются в тике (слот 1, «одноразовый start» §5 п.1): первый тик фиксирует
        // старт, дальше частота 5/с даёт капли.
        manager.tick(0.0);
        manager.tick(0.3);
        let sprites = manager.sprites_by_material(0.3);
        let total: usize = sprites.iter().map(|(_, group)| group.len()).sum();
        assert!(total > 0, "кровь рисуется: {sprites:?}");
        // Эффект кончается, когда время вышло и капли иссякли (`this+184`).
        for step in 1..60 {
            manager.tick(step as f32 * 0.1);
        }
        assert!(manager.is_empty(), "MeatEffect заканчивается сам");
    }

    /// ⭐ Симптом владельца «фонтанов крови нет вовсе»: эффект патрона при попадании в ЖИВОЕ
    /// тело идёт ДВУХТОЧЕЧНЫМ маршрутом `sub_49BF30` ([`PlayRoute::TwoPoint`]), и его набор —
    /// единственный, где живут фонтаны крови (26). Прежний вызов через [`PlayRoute::Shot`]
    /// (`sub_49F010`) 26 не содержит — система `hit_small_blood` молчала целиком. Через
    /// «посадку на землю» ([`PlayRoute::Ground`], набор `sub_49CE60`) фонтан `hit_large_blood`
    /// тоже порождается — это хвост `sub_49E780`.
    #[test]
    fn a_blood_fountain_spawns_through_the_two_point_route() {
        let table = table();
        let mut manager = EffectManager::new(1.0);
        // `hit_small_blood` — колонка `hit_effect` кровавого патрона: слой ShootSmokeEffect
        // (26) в наборе `sub_49BF30` есть, фонтан порождается.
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
        // Хвост `sub_49E780`: `hit_large_blood` через «посадку на землю» — тоже жив.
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

    /// ⭐ «Красные пятна каждый раз ОДИНАКОВЫЕ»: каждый спавн много-кадровой декали берёт
    /// СВОЙ кадр списка (`sub_546CC0`), тогда как прежний порт брал всегда первый.
    #[test]
    fn multi_frame_decals_roll_their_frame_per_spawn() {
        let table = table();
        let mut manager = EffectManager::new(1.0);
        let mut materials = std::collections::BTreeSet::new();
        // 30 спавнов (а не 12): бросок случайный, и хвост «какое-то значение так и не
        // выпало» должен быть пренебрежимо редким — 3*(2/3)^30 ~ 7e-6.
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

    /// Многослойная система порождает СВОИ реализованные слои и пропускает остальные — здесь
    /// `hit_huge_g_explosion_fire` даёт дым, искры, след и огонь (все четыре класса KDR-48
    /// реализованы и входят в Ground-набор).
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

    /// **Взрыв садится на землю.** Класть его в исходную точку удара — расхождение с оригиналом
    /// (`sub_546EA0`: высота земли ЗАМЕЩАЕТ z).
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
                // ⭐ TD-E02: декаль кейса 31 живёт на посадочной z + 0.1 ([ДИЗ] `0x49DC63`
                // + `0x682D40`), остальные кейсы — на посадочной z.
                let expected_z = if material == "blackmark" { 4.1 } else { 4.0 };
                assert!(
                    (sprite.position[2] - expected_z).abs() < 1e-3,
                    "z взят с земли ({expected_z}), а не из точки удара: {:?}",
                    sprite.position
                );
            }
        }
    }

    /// ⭐ TD-E02 (KDR-147 волна 6): полный аргумент `to` наземной перегрузки — направление
    /// для кейса 20 ([ДИЗ] `0x49D533`: `normalize(to − from)`); шов `play_ground(to)` его
    /// принимает, кейс 31 получает свой +0.1 над посадочной z, кейс 20 — посадочную z.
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
        // Кейс 20: спавн в посадочной точке БЕЗ сдвига (сдвиги кейсов 2/12/11/27/33/31
        // его не касаются).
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

    /// ⭐ KDR-145: маршрут разрушения — набор `sub_4A0790` (`+30`/`+41`), точка — центр
    /// AABB БЕЗ приземления и БЕЗ z-сдвигов кейсов 2/12. `ModelDestructEffect` (41) в
    /// наборе есть, но класс портом не рисуется — слой молча не порождается.
    #[test]
    fn a_destruct_play_sits_at_the_given_point_and_spawns_the_implemented_layers() {
        // Строки model_destruct -- ДОСЛОВНО из шипнутого `3DEffects.txt` (включая
        // `Accel=--0.1`): параметры позиционные, усечённый ряд систему не соберёт.
        let destruct = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
model_destruct\tразрушение объектов через модели\t9\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\n\
\t\t\tModelDestructEffect\t\t\t\tMinVelFactor=0.5\tMaxVelFactor=1\tExplVelFactor=1.0\tAccel=0, 0, -3\tMaxAngleVel=1.0\tDensity=50.0\tScaleFactor=6\tLifeTime=10\t\t\t\n\
\t\t\tSparkleEffect\thit_smoke_sparks\t\t\tVel=1.5, 1.5, 1.5\tAccel=-0.2, -0.2, -3.0\tSizeBegin=0.005\tSizeRnd=0.0\tSizeRange=0.0\tLifeTime=1.4\tPartNum=128\tbFull=0\t\t\t\n\
\t\t\tExplosionSmokeEffect\tsmoke\t\t\tVel=0.2, 0.2, 1.0\tAccel=-0.1, -0.1, -0.3\tSizeBegin=0.0\tSizeRnd=0.01\tSizeRange=0.2\tLifeTime=3.5\t\t\t\t\t\n\
\t\t\tDirectSparkles\thit_smoke_sparks\t\t\tSeqNum=8\tPartNum=2\tVelDisp=0.1, 0.1, 0.2\tVelFactor=-0.1\tAccel=--0.1, -0.1, 0.5\tSizeBegin=0.01\tSizeRnd=0\tLifeTime=1.3\t\t\t\n\
\t\t\tGrenadeEffect\tsmoke\tcrush/wood_crash_01\t0\tVel=0.1, 0.1, 0.6\tAccel=-0.2, -0.2, -0.2\tSizeBegin=0.2\tSizeRnd=0.1\tSizeRange=0.5\tLifeTime=0.9\t\t\t\t\t\n";
        let table = EffectTable::parse(destruct);
        let mut manager = EffectManager::new(1.0);
        // Центр AABB: z = 7 -- никакой посадки на землю и никаких +0.2/+0.8.
        assert!(manager
            .play_destruct(&table, "model_destruct", [3.0, 4.0, 7.0], 0.0)
            .is_some());
        assert_eq!(
            manager.len(),
            4,
            "SparkleEffect + ExplosionSmokeEffect + DirectSparkles + GrenadeEffect; \
             ModelDestructEffect (41) не рисуется -- «нет класса, нет слоя»"
        );
        // До первого тика все спрайты сидят в точке вызова: z = 7 — ни приземления,
        // ни сдвигов кейсов 2/12 «посадки на землю».
        for (_, group) in manager.sprites_by_material(0.0) {
            for sprite in group {
                assert!(
                    (sprite.position[2] - 7.0).abs() < 1e-3,
                    "z остался центром AABB, без приземления и сдвигов: {:?}",
                    sprite.position
                );
            }
        }
        // GlassDestruct (30) в наборе есть, но класс портом не рисуется: единственный слой
        // wood_destruct молча не порождается — стекло в волне 1 немо и видно только
        // исчезновением меша и звуком (GameScene::destroy_object).
        let glass = "System Name\tName\tNumber\tEffect names\tShader\tSound File\tSndMov\tParams\n\
wood_destruct\tdesc\t1\n\
\t\t\tGlassDestruct\t\tcrush/glass_crash_04\t0\tMinVelFactor=0.1\tMaxVelFactor=2\n";
        let mut manager = EffectManager::new(1.0);
        assert!(manager
            .play_destruct(&EffectTable::parse(glass), "wood_destruct", [0.0; 3], 0.0)
            .is_none());
        assert!(manager.is_empty());
    }

    /// `TurnsNum=0` + `ReduceTime`: эффект гаснет за `ReduceTime` секунд и только ТОГДА объявляет
    /// себя законченным (слот 4), а тик (слот 1) всё это время продолжает работать. Разовые
    /// классы KDR-48 живут по СВОЕЙ `LifeTime`: искры (`LifeTime=0.2`) умирают первыми, декаль
    /// (`LifeTime=200`) переживает всех.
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
        // Искры: LifeTime=0.2 -- мертвы к 0.3; дым: ReduceTime=2.0; огонь: 3.0; след: 200.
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

    /// `TurnsNum=-1` не гаснет НИКОГДА сам: кадровый тик его не убивает, походовый счётчик до нуля
    /// не доходит. Гасит только `stop`, и это единственный способ.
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

    /// Горящая земля живёт ровно [`GROUND_FLAME_TURNS`] ходов — литерал `3` из `sub_52E7A0`.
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
        // Кадровые тики его не трогают — жизнь считается в ХОДАХ.
        for step in 0..100 {
            manager.tick(step as f32 * 0.1);
        }
        assert_eq!(manager.len(), lit, "кадровый тик не гасит походовый эффект");
        manager.turn_tick();
        manager.turn_tick();
        assert_eq!(manager.len(), lit, "после двух ходов ещё горит");
        manager.turn_tick();
        assert!(manager.is_empty(), "третий ход гасит");
        assert_eq!(manager.ground_fire_count(), 0);
        assert!(
            manager.burning_cells().is_empty(),
            "погасший огонь не оставляет горящих клеток"
        );
    }

    /// ⭐ KDR-50: огонь — ДИСК клиньев, а не один очаг. Радиус 3 плоской сетки даёт ровно
    /// `budget = (int)(3·0.8 + 1) = 3` клиньев, у каждого ровно три клетки, и все выбранные
    /// клетки лежат внутри радиуса от семени (евклидов предикат `sub_55AB90`).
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

    /// ⭐ KDR-50: смерть сайта чистит пер-клеточное поле ВСЕХ ТРЁХ клеток (`sub_526480`
    /// обнуляет `cell+0x2C` по RiskSiteImp+0x10/0x14/0x18), эффект снимается мгновенно.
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
        for _ in 0..2 {
            manager.turn_tick();
            assert!(burning
                .iter()
                .all(|&cell| manager.fire_amount_at(cell).is_some()));
        }
        manager.turn_tick();
        assert!(
            manager
                .burning_cells()
                .iter()
                .all(|cell| !burning.contains(cell)),
            "третий ход чистит поле: {burning:?}"
        );
    }

    /// ⭐ KDR-50: высотные гейты предиката диска — [ДИЗ] `0x55C08B`: клетка выше семени на
    /// 3.0 и больше не принимается, подъём за один шаг от 1.5 не принимается. Вниз огонь
    /// стелется без ограничения. (Гейт ребра < 80 — это [`hex::edge_passable`], свой тест у
    /// `logic_hex.rs`.)
    #[test]
    fn the_disc_predicate_carries_both_height_gates() {
        // Гейт «подъём за шаг» в изоляции: единственная неровность — (5,4) в 1.6 над всеми
        // соседями; любой подход даёт шаг 1.6 >= 1.5, «лесенки» из ступеней по < 1.5 нет.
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
        // Евклидов гейт: плоская сетка, радиус 2.0 — клетка ровно НА радиусе
        // (dx = 2.0, dx² = 4.0 не < 4.0) отброшена.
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

    /// ⭐ KDR-50: бюджет выборки — [ДИЗ] `sub_529180`: `(int)(radius*0.8 + 1.0)` клиньев,
    /// попыток `(int)(1.5 × число клиньев)`, повторов в выдаче нет.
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

    /// ⭐ KDR-50: точка эффекта клина — центроид тройки с множителем 0.33333334
    /// (`sub_52D1A0`), z — высота земли под центроидом.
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

    /// ⭐ TD-E03: живой список НЕ вытесняет — 60 эффектов (> прежнего порт-лимита 48)
    /// живут одновременно и соседствуют с горящей землёй; походовый тик гасит клинья
    /// по СВОИМ ходам, а не по переполнению пула.
    #[test]
    fn the_live_list_grows_without_bound_rather_than_evicting_the_oldest() {
        let table = table();
        let mut manager = EffectManager::new(1.0);
        // 60 вечных `ground_flame` (TurnsNum=-1): прошлого порт-лимита 48 хватило бы
        // на вытеснение 12.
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
        manager.turn_tick();
        manager.turn_tick();
        manager.turn_tick();
        assert_eq!(manager.ground_fire_count(), 0, "клинья потухли по ходам");
        assert_eq!(manager.len(), 60, "разовые эффекты всё ещё живы");
    }

    /// Порядок тика = порядок порождения (ключ дерева — монотонный счётчик), и ключи растут.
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

    /// **KDR-48 B.1 + дочитанное тело рендера**: `to` работает. Трассер (`LineEffect`,
    /// id 1 ∈ SHOT), сыгранный `play(from, to)` — ОДИН летящий штрих: стартует от дульного
    /// среза, голова доезжает до цели, после жизни `(dist + Length)/VelFactor` спрайтов нет.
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
        // Середина разгона (t=0.03: голова на min(50*0.03, 3) = 1.5, хвост на 0.5):
        // центр между дулом и целью.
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
        // ...и линия кончается по жизни ВИЗУАЛА (dist + Length)/VelFactor = 4/50 = 0.08 c,
        // НЕ по времени прилёта урона 3/50.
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

    /// Плоская тестовая сетка: свободные рёбра, высота 0, центры из
    /// [`hex::hex_to_world`] — тот же отображатель, что у настоящих `.grid`.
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
}
