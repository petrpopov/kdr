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
use super::particles::{ParticleSprite, ParticleSystem};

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
}

impl ParticleEffect {
    /// Строит эффект из уже собранной системы. `turns`/`reduce_time` берутся из той же строки
    /// таблицы ([`ParticleSystem::turns_num`]/[`ParticleSystem::reduce_time`]).
    #[must_use]
    pub fn new(system: ParticleSystem, material: String) -> Self {
        let turns = system.turns_num();
        let reduce_time = system.reduce_time().unwrap_or(0.0);
        Self {
            system,
            material,
            turns,
            reduce_time,
            fade_started: None,
            finished: false,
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
    /// ⚠️ Какую из двух точек ctor кладёт в позицию системы — **не установлено**; порт берёт
    /// `from`. Ни один из четырёх реализованных классов в шипнутых данных этой перегрузкой не
    /// достигается (двухточечные системы — трассеры, они `LineEffect`/`TailEffect`), так что
    /// выбор сегодня ни на что не влияет.
    pub fn play(
        &mut self,
        table: &EffectTable,
        name: &str,
        from: [f32; 3],
        _to: [f32; 3],
        now: f32,
    ) -> Option<EffectHandle> {
        self.spawn(table, name, from, now)
    }

    /// `sub_49CE60` через тханк `sub_546EA0` — **взрыв и попадание**.
    ///
    /// [ДИЗ] `sub_546EA0` (`ret 0xC`): `call 0x40E580` (высота земли) → `fstp [ebp-4]` — **`z`
    /// ЗАМЕНЯЕТСЯ, эффект сажается на землю**; затем `mov dword [esp], 0x3FD9999A` = `1.7f`
    /// ([`GROUND_PLAY_ARG`], смысл не установлен). ⇒ класть взрыв в исходную точку удара —
    /// расхождение с оригиналом.
    pub fn play_ground(
        &mut self,
        table: &EffectTable,
        name: &str,
        at: [f32; 3],
        ground_z: f32,
        now: f32,
    ) -> Option<EffectHandle> {
        self.spawn(table, name, [at[0], at[1], ground_z], now)
    }

    /// `sub_49EA10` через тханк `sub_546DA0` — долгоживущий эффект **с выключателем**.
    ///
    /// Возвращает ключ вставки ВСЕГДА, даже если ни одного слоя не породилось: в оригинале ключ —
    /// это `++mgr[16]`, счётчик, а не адрес объекта, и `stop` на пустой ключ просто ничего не
    /// находит (`equal_range` вернёт пустой диапазон).
    pub fn play_at(
        &mut self,
        table: &EffectTable,
        name: &str,
        at: [f32; 3],
        now: f32,
    ) -> EffectHandle {
        let key = EffectHandle(self.next_key);
        self.next_key += 1;
        self.spawn_with_key(table, name, at, now, key);
        key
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
        table: &EffectTable,
        name: &str,
        at: [f32; 3],
        now: f32,
    ) -> Option<EffectHandle> {
        let key = EffectHandle(self.next_key);
        self.next_key += 1;
        self.spawn_with_key(table, name, at, now, key)
            .then_some(key)
    }

    /// `sub_49BF30` шаг 2–4: по каждому слою системы — `switch` по type id, `operator new`,
    /// ctor(from, to, params), регистрация в живом списке под ОДНИМ ключом.
    ///
    /// `true`, если хоть один слой породился. Слой класса, которого порт не рисует, пропускается
    /// молча — оригинал в этом месте тоже молчит.
    fn spawn_with_key(
        &mut self,
        table: &EffectTable,
        name: &str,
        at: [f32; 3],
        now: f32,
        key: EffectHandle,
    ) -> bool {
        if !playable(name) {
            return false;
        }
        let mut spawned = false;
        for def in table.effects(name) {
            if !ParticleSystem::implements_class(&def.class) {
                continue;
            }
            self.seed = self
                .seed
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            let Some(system) = ParticleSystem::from_def(def, at, self.density, self.seed, now)
            else {
                continue;
            };
            self.push(LiveEffect {
                handle: key,
                system: name.to_owned(),
                effect: Box::new(ParticleEffect::new(system, def.material.clone())),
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
\t\t\tMeatEffect\tfresh_meat\t\t0\tSizeBegin=0.05\tSizeEnd=0.2\tLifeTime=0.8\tFrequency=5\n";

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

    /// Система, все слои которой порт не рисует, ключа не даёт — но и не падает. Это ровно тот
    /// случай, когда «бой нем» остаётся правдой для обычного патрона (`hit_small_sparks` целиком
    /// из `DirectSparkles`/`MarkEffect`, ни одного реализованного класса).
    #[test]
    fn a_system_of_unimplemented_classes_spawns_nothing() {
        let mut manager = EffectManager::new(1.0);
        assert!(manager
            .play_ground(&table(), "hit_small_sparks", [1.0, 2.0, 3.0], 0.0, 0.0)
            .is_none());
        assert!(manager.is_empty());
        // `fresh_meat` — то же самое: система в таблице ЕСТЬ, класс `MeatEffect` (id 43) не
        // реализован, поэтому кровавого следа не видно.
        assert_eq!(preset_id(&table().effects(FRESH_MEAT)[0].class), 43);
        manager.play_at(&table(), FRESH_MEAT, [0.0; 3], 0.0);
        assert!(manager.is_empty());
    }

    /// Многослойная система порождает СВОИ реализованные слои и пропускает остальные — здесь
    /// `hit_huge_g_explosion_fire` даёт дым и огонь, а искры и след не даёт.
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
            .expect("система есть в таблице и два её слоя реализованы");
        assert_eq!(manager.len(), 2, "SmokeEffect + FireEffect");
        assert_eq!(
            manager.live_systems(),
            vec!["hit_huge_g_explosion_fire"; 2],
            "оба слоя принадлежат одной системе"
        );
        let materials: Vec<String> = manager
            .sprites_by_material(0.0)
            .into_iter()
            .map(|(material, _)| material)
            .collect();
        assert_eq!(materials, vec!["smoke".to_owned(), "fire".to_owned()]);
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
    /// себя законченным (слот 4), а тик (слот 1) всё это время продолжает работать.
    #[test]
    fn an_event_effect_fades_over_reduce_time_and_then_reports_finished() {
        let table = table();
        let mut manager = EffectManager::new(1.0);
        manager.play_ground(&table, "hit_huge_g_explosion_fire", [0.0; 3], 0.0, 0.0);
        assert_eq!(manager.len(), 2);
        // Дым: ReduceTime=2.0, огонь: 3.0 -- на 2.5 с дым уже снят, огонь ещё жив.
        manager.tick(0.0);
        assert_eq!(manager.len(), 2, "гашение взводится, но не убивает сразу");
        let bright = total_alpha(&manager, 0.0);
        manager.tick(1.0);
        let dimmed = total_alpha(&manager, 1.0);
        assert!(dimmed < bright, "{dimmed} должно быть меньше {bright}");
        manager.tick(2.5);
        assert_eq!(
            manager.len(),
            1,
            "дым (ReduceTime=2.0) снят, огонь (3.0) нет"
        );
        manager.tick(3.5);
        assert!(manager.is_empty(), "и огонь тоже");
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
