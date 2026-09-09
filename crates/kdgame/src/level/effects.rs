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

use std::collections::BTreeMap;

use super::effect_table::EffectTable;
use super::particles::{MarkSystem, ParticleSprite, ParticleSystem};

/// Имя системы «кровавый след», **захардкоженное в оригинале** (`sub_49E780`).
///
/// Одна из ровно ДВУХ строк, зашитых во всё семейство эффектов; всё остальное приходит из данных.
/// Первый слой этой системы обязан иметь type id `43` (`MeatEffect`), иначе `sub_49E780` выходит.
pub const FRESH_MEAT: &str = "fresh_meat";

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

/// Пятый аргумент наземной перегрузки `play` — [ДИЗ] `sub_546EA0`:
/// `mov dword [esp], 0x3FD9999A` = `1.7f`, сразу после того как `call 0x40E580` (высота земли)
/// заменяет `z` через `fstp [ebp-4]`.
///
/// ⚠️ **Назначение числа НЕ установлено** (масштаб? радиус? громкость?). Порт его не использует:
/// он воспроизводит доказанную часть — посадку на землю, — и не выдумывает смысл остального.
pub const GROUND_PLAY_ARG: f32 = 1.7;

/// ⭐ KDR-48 §5.2: масштаб эффекта смерти техники — [ДИЗ] `sub_5824F0`:
/// `1071225242 = 1.8f` перед вызовом `sub_546EA0`. Назначение числа, как и у
/// [`GROUND_PLAY_ARG`], НЕ установлено; порт его не использует.
pub const VEHICLE_DEATH_PLAY_ARG: f32 = 1.8;

/// Сколько живых эффектов менеджер держит одновременно, прежде чем вытеснять самый старый.
///
/// ⚠️ **Порта, а не оригинала.** В оригинале живой список — RB-дерево без верхней границы. Здесь
/// граница есть, потому что рендер-проход событийных эффектов имеет фиксированную ёмкость
/// вершинного буфера (`level/particle_pass.rs`), а бесконечный рост списка молча упёрся бы в неё и
/// начал терять СЛУЧАЙНЫЕ спрайты вместо самых старых эффектов. Записано как расхождение.
pub const MAX_LIVE_EFFECTS: usize = 48;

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

// ═══════════════════════════════════════════════════════════════════════════════════════════
// ⭐ KDR-48 §1: у оригинала СЕМЬ фабрик-перегрузок `play`, и у каждой СВОЙ набор поддерживаемых
// type id. «Одного switch 1..44 нет»: слой с id, которого НЕТ в наборе вызванной перегрузки,
// молча не порождается (`sub_49BF30` п.1: нет системы — тихий выход).
// ═══════════════════════════════════════════════════════════════════════════════════════════

/// Наборы type id фабрик-перегрузок ([ДИЗ] `docs/audit/2026-09-09-kdr48-effect-classes-and-tech-
/// death.md` §1). Все списки сняты со switch'ей соответствующих функций.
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
        if self.system.is_exhausted(now) {
            self.finished = true;
        }
        self.system.update(now);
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
    /// Сколько эффектов вытеснено переполнением [`MAX_LIVE_EFFECTS`] за жизнь уровня.
    evicted: usize,
    /// Горящая земля: ключ системы и сколько ХОДОВ ей осталось (`sub_52E7A0`, поле `+8`).
    ground_fires: Vec<(EffectHandle, u32)>,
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
            evicted: 0,
            ground_fires: Vec::new(),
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

    /// Сколько эффектов вытеснено пулом (см. [`MAX_LIVE_EFFECTS`]).
    #[must_use]
    pub const fn evicted(&self) -> usize {
        self.evicted
    }

    /// Выгрузка уровня: `clear()` обоих механизмов разом.
    pub fn clear(&mut self) {
        self.live.clear();
        self.ground_fires.clear();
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
    /// [`PlayRoute::TwoPoint`]: единственный живой вызывающий этого метода в порту — трассер
    /// выстрела (`GameScene::play_tracer_effect` ≙ `sub_5BA690`), который в оригинале идёт через
    /// `sub_49F010` с набором SHOT. Настоящая двухточечная перегрузка `sub_49BF30` (эффект ПО
    /// КОСТИ живой цели) в порту вызовов не имеет — расхождение записано в
    /// `oracle/KNOWN_DIVERGENCES.md`.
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

    /// `sub_49CE60` через тханк `sub_546EA0` — **взрыв и попадание**.
    ///
    /// [ДИЗ] `sub_546EA0` (`ret 0xC`): `call 0x40E580` (высота земли) → `fstp [ebp-4]` — **`z`
    /// ЗАМЕНЯЕТСЯ, эффект сажается на землю**; затем `mov dword [esp], 0x3FD9999A` = `1.7f`
    /// ([`GROUND_PLAY_ARG`], смысл не установлен). ⇒ класть взрыв в исходную точку удара —
    /// расхождение с оригиналом.
    ///
    /// ⭐ KDR-48: маршрут [`PlayRoute::Ground`] ([`OverloadIds::GROUND`]) — единственный путь,
    /// который порождает вспышки (29/32), искры (3/4/20) и огонь с дымом (14/15). z-сдвиги слоёв
    /// (+0.2 у `GrenadeEffect`, +0.8 у `ExplosionSmokeEffect`) применяются при спавне.
    pub fn play_ground(
        &mut self,
        table: &EffectTable,
        name: &str,
        at: [f32; 3],
        ground_z: f32,
        now: f32,
    ) -> Option<EffectHandle> {
        self.spawn(
            PlayRoute::Ground,
            table,
            name,
            [at[0], at[1], ground_z],
            [at[0], at[1], ground_z],
            now,
        )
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
    pub fn play_fresh_meat(
        &mut self,
        table: &EffectTable,
        at: [f32; 3],
        now: f32,
    ) -> Option<EffectHandle> {
        let key = EffectHandle(self.next_key);
        self.next_key += 1;
        self.spawn_with_key(PlayRoute::FreshMeat, table, FRESH_MEAT, at, at, now, key)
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

    /// Походовый тик: слот 6 (`0x4D71D0`) каждому эффекту, затем счётчики горящей земли
    /// (`sub_52E7A0`, поле `+8`) — дошедшие до нуля гасятся [`Self::stop`], без затухания.
    ///
    /// Висит на смене хода (`sub_557510`), а НЕ на кадре: жизнь огня и снаряжения измеряется в
    /// ходах.
    pub fn turn_tick(&mut self) {
        for live in &mut self.live {
            live.effect.turn_passed();
        }
        let mut expired = Vec::new();
        self.ground_fires.retain_mut(|(handle, turns)| {
            *turns = turns.saturating_sub(1);
            if *turns == 0 {
                expired.push(*handle);
                false
            } else {
                true
            }
        });
        for handle in expired {
            self.stop(handle);
        }
    }

    /// `FireMan` слот 3 (`sub_52CA00` → `sub_52E7A0` → `sub_52D1A0`) — земля загорается после
    /// взрыва с типом урона `flame`, и горит [`GROUND_FLAME_TURNS`] ходов.
    ///
    /// ⚠️ **Воспроизведена только половина.** Оригинал берёт диск клеток радиусом
    /// `(int)(radius * 0.8 + 1.0)`, идёт по нему шагом 12 байт (ТРОЙКАМИ клеток) и на каждую тройку
    /// заводит свой объект и свой `play_at("ground_flame", центроид)` — центроид с множителем
    /// `0.33333334` ([ДИЗ], сырые байты `ab aa aa 3e` @ `0x682108`), z из `sub_5229B0` (высота
    /// земли). Порт зажигает ОДИН огонь в центре взрыва: разбиение диска на тройки клеток в порядке
    /// обхода не восстановлено, а выдуманное разбиение нарисовало бы неверную картину увереннее,
    /// чем один честный огонь. `radius` здесь не используется по той же причине.
    ///
    /// ⭐ Побочно это оживляет `PassDrv`: поле `cell+0x2C`, которое пишет `sub_52E7A0`, — то самое,
    /// по которому находят горящую клетку; «поле всегда NULL» было следствием отсутствия менеджера,
    /// а не мёртвой ветки. Клеточная часть (а с ней и урон от огня) — вне этого коммита.
    pub fn ignite_ground(
        &mut self,
        table: &EffectTable,
        at: [f32; 3],
        ground_z: f32,
        now: f32,
    ) -> EffectHandle {
        let handle = self.play_at(table, GROUND_FLAME, [at[0], at[1], ground_z], now);
        self.ground_fires.push((handle, GROUND_FLAME_TURNS));
        handle
    }

    /// Сколько очагов горящей земли живо.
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
        for def in table.effects(name) {
            let id = preset_id(&def.class);
            if !route.allows(id) {
                // «Слой с id, которого нет в наборе перегрузки, молча не порождается» (§1).
                continue;
            }
            if !ParticleSystem::implements_class(&def.class) {
                continue;
            }
            // z-сдвиги фабрики `sub_49CE60` (кейс 2 и 12 -- единственные).
            let shifted_origin = match id {
                2 => [from[0], from[1], from[2] + 0.2],
                12 => [from[0], from[1], from[2] + 0.8],
                _ => from,
            };
            self.seed = self
                .seed
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            let Some(system) =
                ParticleSystem::from_def(def, shifted_origin, to, self.density, self.seed, now)
            else {
                continue;
            };
            // Материал слоя; у много-кадровых декалей (`blackmark,blackmark1,...`) рендеру
            // достаётся ПЕРВЫЙ кадр ([ВЫВ], см. `MarkSystem`).
            let material = match &system {
                ParticleSystem::Mark(_) => MarkSystem::primary_material(&def.material).to_owned(),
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

    /// Вставка с вытеснением: список фиксированной длины, старейший уходит первым
    /// (см. [`MAX_LIVE_EFFECTS`] — это решение ПОРТА, у оригинала границы нет).
    fn push(&mut self, live: LiveEffect) {
        if self.live.len() >= MAX_LIVE_EFFECTS {
            let oldest = self.live.remove(0);
            self.ground_fires
                .retain(|(handle, _)| *handle != oldest.handle);
            self.evicted += 1;
        }
        self.live.push(live);
    }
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
fresh_meat\tdesc\t1\n\
\t\t\tMeatEffect\tfresh_meat\t\t0\tSizeBegin=0.05\tSizeEnd=0.2\tLifeTime=0.8\tFrequency=5\n\
trace_small_line_orange\tdesc\t1\n\
\t\t\tLineEffect\ttracer_orange_line\t\t1\tLength=1.0\tWidthFirst=0.05\tWidthSecond=0.08\tVelFactor=50.0\n";

    fn table() -> EffectTable {
        EffectTable::parse(TABLE)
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
                .play_ground(&table, "flash_system", [1.0, 2.0, 3.0], 0.5, 0.0)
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
        // Свой маршрут `sub_49E780` -- порождает, и капли с гравитацией уходят вниз.
        assert!(manager
            .play_fresh_meat(&table, [1.0, 2.0, 3.0], 0.0)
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
            4.0,
            0.0,
        );
        let sprites = manager.sprites_by_material(0.0);
        assert!(!sprites.is_empty());
        for (_, group) in &sprites {
            for sprite in group {
                assert!(
                    (sprite.position[2] - 4.0).abs() < 1e-3,
                    "z взят с земли, а не из точки удара: {:?}",
                    sprite.position
                );
                assert!((sprite.position[0] - 10.0).abs() < 1e-3);
            }
        }
    }

    /// `TurnsNum=0` + `ReduceTime`: эффект гаснет за `ReduceTime` секунд и только ТОГДА объявляет
    /// себя законченным (слот 4), а тик (слот 1) всё это время продолжает работать. Разовые
    /// классы KDR-48 живут по СВОЕЙ `LifeTime`: искры (`LifeTime=0.2`) умирают первыми, декаль
    /// (`LifeTime=200`) переживает всех.
    #[test]
    fn an_event_effect_fades_over_reduce_time_and_then_reports_finished() {
        let table = table();
        let mut manager = EffectManager::new(1.0);
        manager.play_ground(&table, "hit_huge_g_explosion_fire", [0.0; 3], 0.0, 0.0);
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
        manager.ignite_ground(&table, [5.0, 6.0, 12.0], 2.0, 0.0);
        assert_eq!(manager.len(), 1);
        assert_eq!(manager.ground_fire_count(), 1);
        // Кадровые тики его не трогают — жизнь считается в ХОДАХ.
        for step in 0..100 {
            manager.tick(step as f32 * 0.1);
        }
        assert_eq!(manager.len(), 1, "кадровый тик не гасит походовый эффект");
        manager.turn_tick();
        manager.turn_tick();
        assert_eq!(manager.len(), 1, "после двух ходов ещё горит");
        manager.turn_tick();
        assert!(manager.is_empty(), "третий ход гасит");
        assert_eq!(manager.ground_fire_count(), 0);
    }

    /// Пул с вытеснением: старейший уходит первым, и список никогда не длиннее границы.
    #[test]
    fn the_pool_evicts_the_oldest_effect_rather_than_growing_without_bound() {
        let table = table();
        let mut manager = EffectManager::new(1.0);
        for _ in 0..MAX_LIVE_EFFECTS {
            manager.play_at(&table, GROUND_FLAME, [0.0; 3], 0.0);
        }
        assert_eq!(manager.len(), MAX_LIVE_EFFECTS);
        assert_eq!(manager.evicted(), 0);
        manager.play_at(&table, GROUND_FLAME, [1.0; 3], 0.0);
        assert_eq!(manager.len(), MAX_LIVE_EFFECTS);
        assert_eq!(manager.evicted(), 1);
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

    /// **KDR-48 B.1**: `to` больше не игнорируется. Трассер (`LineEffect`, id 1 ∈ SHOT),
    /// сыгранный `play(from, to)`, рисует цепочку спрайтов ВДОЛЬ отрезка между двумя точками.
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
        let sprites: Vec<_> = manager
            .sprites_by_material(0.0)
            .into_iter()
            .flat_map(|(_, group)| group)
            .collect();
        assert!(!sprites.is_empty(), "трассер рисуется");
        for sprite in &sprites {
            assert!((sprite.position[1] - 10.0).abs() < 1e-4);
            assert!(
                (10.0..=13.0).contains(&sprite.position[0]),
                "спрайт между дулом и целью: {sprite:?}"
            );
        }
        // Первый спрайт у дульного среза, последний у цели: цепочка покрывает отрезок
        // (позиции 10, 11, 12 при Length=1.0 и расстоянии 3).
        let xs: Vec<f32> = sprites.iter().map(|s| s.position[0]).collect();
        assert!(xs.iter().any(|x| *x < 10.5) && xs.iter().any(|x| *x > 11.5));
        // ...и линия кончается по длительности полёта (dist/VelFactor = 3/50 = 0.06 c).
        manager.tick(0.0);
        assert_eq!(manager.len(), 1);
        manager.tick(0.05);
        assert_eq!(manager.len(), 1, "0.05 < 0.06 -- ещё летит");
        manager.tick(1.0);
        assert!(manager.is_empty(), "трассер снят после полёта");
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
        manager.ignite_ground(&table, [0.0; 3], 0.0, 0.0);
        manager.play_ground(&table, "hit_huge_g_explosion_fire", [0.0; 3], 0.0, 0.0);
        assert!(!manager.is_empty());
        manager.clear();
        assert!(manager.is_empty());
        assert_eq!(manager.ground_fire_count(), 0);
    }
}
