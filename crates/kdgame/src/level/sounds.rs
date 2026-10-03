//! Источники звука уровня в рантайме: чем карта шумит сама по себе. Три места оригинала:
//!
//! * активация уровня — `sub_420A50` (`0x420A50`), `PoLGameLevel` слот 4 (`[ДАН vtables.tsv:207]`): заводит зацикленные голоса и разбрасывает старты случайных;
//! * покадровый тик — `sub_4210E0` (`0x4210E0`), слот 3 (`[ДАН vtables.tsv:206]`): играет случайные, когда подошёл срок;
//! * деактивация — `sub_420D80` (`0x420D80`): гасит зацикленные голоса.
//!
//! Место покадрового вызова прочитано по ТЕЛУ кадрового обновления, `[ПСК 0x403810]` (псевдокод, цепочку дизассемблером не переснимали): `sub_403F60()` даёт мир, его слот 32 — текущий уровень, затем `уровень->vt[12]` (слот 3, `sub_4210E0`) с `dword_70D960`. Тот же блок кадра, где ниже стоит `sub_4A2490` — тик менеджера эффектов, ПОСЛЕ него; тот же порядок в [`crate::level::scene`]. Разбор записи и замеры — `docs/audit/2026-08-22-level-sounds.md`.

use super::document::SoundPlacement;
use crate::logic::rng::{crt_rand, crt_rand_unit};
use crate::logic::sound::{
    plain_variant_path, SoundBridge, GROUP_LODINAMIC, GROUP_LODINAMIC_CYCLED,
};

/// Плоский разовый пресет случайного источника — `[ДАН strings.tsv:127]` `0x6832F8`, только в `sub_4210E0`; в поставке `Scripts/Sound/gamelevel.seng`: `ambient lodinamic2d { repeat 0; distance 15.0 9.0; no3D; }`.
pub const GROUP_LODINAMIC_2D: &str = "lodinamic2d";

/// Плоский зацикленный пресет — `[ДАН strings.tsv:128]` `0x683304`, только в `sub_420A50`; в поставке `ambient lodinamiccycled2d { distance 3.0 9.0; no3D; }`.
pub const GROUP_LODINAMIC_CYCLED_2D: &str = "lodinamiccycled2d";

/// Длина диагностического хвоста [`LevelSounds::log`] (как `voice_log` у `crate::logic::sound::SoundBridge`): без звука иначе не видно, что источник зазвучал.
const LOG_LIMIT: usize = 32;

/// Один источник звука карты — те же 72 байта записи оригинала, полями наружу.
struct Source {
    /// Имена файлов после резки по `##` — поле записи `+0x00`.
    names: Vec<String>,
    /// Сырое значение свойства имени — `+0x0C`; его возвращает `sub_438560`, когда список имён пуст.
    source: String,
    /// Код типа — `+0x1C`, битовая маска [`SoundPlacement::FLAG_FLAT`] и соседей.
    kind: u32,
    /// Период — `+0x20`.
    frequency: f32,
    /// Положение (центр ящика записи) — `+0x28`.
    position: [f32; 3],
    /// Время следующего проигрывания — `+0x24`.
    next_time: f32,
    /// Индекс имени, сыгранного прошлый раз, — `+0x18`; у оригинала просто число, инициализированное нулём (`[ПСК 0x41FED0]` `v61 = 0`), первый бросок сравнивается с нулём.
    last_index: u32,
    /// Живой зацикленный голос — `+0x40`; пусто у случайных и на машине без звука.
    voice: Option<muffle::Emitter>,
}

/// Источники звука уровня целиком — вектор поля уровня `+0x8E0`.
#[derive(Default)]
pub struct LevelSounds {
    sources: Vec<Source>,
    /// Что было запущено по порядку: `(пресет, путь образца)` — шов диагностики и тестов ([`LOG_LIMIT`]).
    log: Vec<(String, String)>,
    /// Сколько раз что-то запускалось с активации; в отличие от [`Self::log`] не обрезается.
    started: usize,
}

impl LevelSounds {
    /// ≙ `sub_420A50` (`0x420A50`), первый из двух проходов: обход вектора `+0x8E0`. На каждую запись ДВЕ вещи, вторая безусловно:
    ///
    /// 1. если взведён бит «зацикленный» (`[ДИЗ 0x420AA3]` `test byte [ebx+0x1c], 4`) — завести постоянный голос и пустить его;
    /// 2. разбросать старт: `[ДИЗ 0x420C74 … 0x420CB5]`
    ///
    /// ```text
    /// 0x420c74  movss xmm0, [0x70d960]   ; часы уровня
    /// 0x420c84  call 0x4fab30            ; r = rand() * (1/32767)
    /// 0x420c97  mulss xmm0, [0x682300]   ; * 2.0
    /// 0x420ca8  mulss xmm0, [ebx-0x28]   ; * период
    /// 0x420cad  addss xmm0, [ebp-0x100]  ; + часы
    /// 0x420cb5  movss [ebx-0x24], xmm0
    /// ```
    ///
    /// Порядок бросков важен (по адресам): зацикленная запись СНАЧАЛА тратит жребий на выбор имени (`[ДИЗ 0x420ADE]` `call 0x438560`), потом на разброс (`[ДИЗ 0x420C84]` `call 0x4fab30`); оба из ОДНОГО состояния `rand()` ([`crate::logic::rng`]), перестановка сдвинула бы всё, что тянет числа следом.
    #[must_use]
    pub fn activate(placements: &[SoundPlacement], now: f32) -> Self {
        let mut level = LevelSounds::default();
        for placement in placements {
            let mut source = Source {
                names: placement.names.clone(),
                source: placement.source.clone(),
                kind: placement.kind,
                frequency: placement.frequency,
                position: placement.position(),
                next_time: 0.0,
                last_index: 0,
                voice: None,
            };
            if placement.is_cycled() {
                level.start_cycled(&mut source);
            }
            // `[ДИЗ 0x420CB5]`: часы + r × 2.0 × период, безусловно и для зацикленных (им поле потом никто не читает, но жребий тратится). Умножения РАЗДЕЛЬНЫЕ, `mul_add` не годится: у оригинала три отдельные инструкции `mulss`/`mulss`/`addss` — три округления, слитая операция даёт другое младшее число.
            source.next_time = crt_rand_unit() * 2.0 * source.frequency + now;
            level.sources.push(source);
        }
        level
    }

    /// ≙ `sub_4210E0` (`0x4210E0`), покадровый шаг. `[ДИЗ 0x421140 … 0x421180]`:
    ///
    /// ```text
    /// 0x421140  test byte [edi+0x1c], 2   ; только случайные
    /// 0x42114a  movss xmm0, [ebp+8]       ; часы кадра
    /// 0x42114f  subss xmm0, [edi+0x24]    ; - время следующего
    /// 0x421163  call 0x4fab30             ; r = rand() * (1/32767)
    /// 0x421170  sqrtps xmm0, xmm0         ; sqrt(r)
    /// 0x421178  mulss xmm0, [ebp-0x18]    ; * период
    /// 0x42117d  comiss xmm1, xmm0
    /// 0x421180  jbe  мимо                 ; играть СТРОГО когда больше
    /// ```
    ///
    /// Жребий `sub_4FAB30` тратится на КАЖДЫЙ случайный источник КАЖДЫЙ кадр, зазвучал он или нет: `rand()` в игре один (`crate::logic::rng`'s `CRT_STATE`), пропуск броска сдвинул бы чужие последовательности.
    ///
    /// ОТСТУПЛЕНИЕ (`crates/kdgame/oracle/KNOWN_DIVERGENCES.md`, раздел «U8»): формула перенесена буквально, но результат ЗАВИСИТ от частоты кадров, а у порта она своя:
    ///
    /// 1. звуки срабатывают чаще или реже, чем у оригинала: порог — не «раз в период», а «первый кадр с достаточно малым `r`»; вдвое больше кадров — карта шумит заметно чаще;
    /// 2. важнее: общий поток случайных чисел крутится с другой скоростью — на `sewer` двадцать лишних бросков `rand()` на кадр, на `redhot` двадцать пять; всё, что тянет числа из того же состояния (реплики отряда, выбор образцов, картинка экрана загрузки), получает иную последовательность.
    ///
    /// Подгонкой формулы это не чинится, только фиксированным шагом логики, которого у порта нет.
    ///
    /// После пуска время следующего сдвигается на ПЕРИОД (`+= frequency`), а не приравнивается часам — `[ПСК 0x4210E0]` `*(float *)(i + 36) += *(float *)(i + 32)`.
    pub fn tick(&mut self, now: f32, bridge: &mut SoundBridge) {
        for index in 0..self.sources.len() {
            if self.sources[index].kind & SoundPlacement::FLAG_RANDOM == 0 {
                continue;
            }
            let elapsed = now - self.sources[index].next_time;
            let frequency = self.sources[index].frequency;
            let roll = crt_rand_unit();
            // Проверка ПОЛОЖИТЕЛЬНАЯ («играть, если больше»), а не «пропустить, если не больше»: `comiss` при несравнимых операндах поднимает `CF` и `ZF`, `jbe` их и проверяет — нечисло у оригинала значит МОЛЧАТЬ. В Rust ложны оба сравнения (`elapsed > NaN` и `elapsed <= NaN`), пропуск через `if elapsed <= порог { continue }` дал бы стрельбу каждый кадр. Отрицательный период у обоих штатно стреляет каждый кадр (`document::parse_sound_placement`).
            if elapsed > roll.sqrt() * frequency {
                let group = if self.sources[index].kind & SoundPlacement::FLAG_FLAT == 0 {
                    GROUP_LODINAMIC
                } else {
                    GROUP_LODINAMIC_2D
                };
                let variant = plain_variant_path(&self.pick_name(index));
                self.sources[index].next_time += frequency;
                let position = self.sources[index].position;
                // `[ПСК 0x4210E0]`: положение задаётся ВСЕГДА, и плоскому источнику тоже (пресет `lodinamic2d` объявлен `no3D`, ничего не меняет).
                bridge.emit_at(group, &variant, position);
                self.note(group, &variant);
            }
        }
    }

    /// ≙ `sub_420D80` (`0x420D80`): у каждой зацикленной записи гасится голос и обнуляется держатель `+0x40`; случайных не касается (выстрелы разовые).
    ///
    /// Зовёт у оригинала деструктор уровня; цепочка по ПСЕВДОКОДУ: `[ДАН vtables.tsv:203]` `PoLGameLevel` слот 0 = `sub_41DA00`; `[ПСК 0x41CD50]` строка 50 — `sub_420D80()`, строкой 220 та же функция освобождает вектор записей шагом `72` (наш вектор). `[ВЫВ]` Гашение — часть разрушения уровня, поэтому у порта его зовёт [`Drop`].
    ///
    /// Не `pub`: единственный вызывающий — [`Drop`], иначе заглушили бы карту, которую никто не разрушал. Явный `voice.stop()` дублирует сброс голоса (`muffle::Emitter` гасит при сбросе) намеренно: у оригинала `Stop` вызывается ЯВНО до освобождения держателя.
    fn stop(&mut self) {
        for source in &mut self.sources {
            if let Some(mut voice) = source.voice.take() {
                voice.stop();
            }
        }
    }

    /// Сколько источников несёт карта.
    #[must_use]
    pub fn len(&self) -> usize {
        self.sources.len()
    }

    /// Есть ли у карты источники звука.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }

    /// Сколько зацикленных голосов реально заведено; без звуковой системы ноль (у оригинала там тоже нет голоса).
    #[must_use]
    pub fn live_cycled(&self) -> usize {
        self.sources
            .iter()
            .filter(|source| source.voice.is_some())
            .count()
    }

    /// Сколько раз что-либо запускалось с активации, включая зацикленные.
    #[must_use]
    pub fn started(&self) -> usize {
        self.started
    }

    /// Последние [`LOG_LIMIT`] запусков: `(пресет, путь образца)`.
    #[must_use]
    pub fn log(&self) -> &[(String, String)] {
        &self.log
    }

    /// ≙ ветка `(*(BYTE*)(v1+28) & 4) != 0` в `sub_420A50`: постоянный голос по пресету.
    ///
    /// Вторая ветка здесь мертва у самого оригинала: пресет по биту 1 (`[ДИЗ 0x420AB2]` `and al, 1`, затем `[ДИЗ 0x420B03]` `mov esi, 0x683304` / `[ДИЗ 0x420B0E]` `cmove esi, edi`), а зацикленным бывает только код `5` с всегда взведённым битом 1: код `4` разбор не выдаёт, потому что третья проверка типа повторно сравнивает `random2d` (`[ДИЗ 0x438B7C]` и `0x438BA1` — один литерал `0x683744`), [`SoundPlacement::CYCLED_3D`]. Ветка написана буквально, а не «убрана как недостижимая»: недостижима она следствием ошибки разбора, и когда разбор починят, поведение должно оказаться здесь.
    fn start_cycled(&mut self, source: &mut Source) {
        let flat = source.kind & SoundPlacement::FLAG_FLAT != 0;
        let group = if flat {
            GROUP_LODINAMIC_CYCLED_2D
        } else {
            GROUP_LODINAMIC_CYCLED
        };
        let variant = plain_variant_path(&pick_name(
            &source.names,
            &source.source,
            &mut source.last_index,
        ));
        let voice = match muffle::Sound::with(|sound| sound.create_emitter_variant(group, &variant))
        {
            Some(Some(mut emitter)) => {
                if !flat {
                    // Мёртвая ветка, `[ДИЗ 0x420C27]` `cmp byte [ebp-0xe1], 0` / `jne`: `lea ecx, [ebx+0x28]` -> `call 0x403a90` -> слот 4 голоса.
                    emitter.set_position(muffle::Vec3::new(
                        source.position[0],
                        source.position[1],
                        source.position[2],
                    ));
                }
                emitter.play();
                Some(emitter)
            }
            // Звуковой системы нет (тест, машина без вывода) или образец не нашёлся: у оригинала тоже остался бы пустой держатель.
            _ => None,
        };
        source.voice = voice;
        self.note(group, &variant);
    }

    fn pick_name(&mut self, index: usize) -> String {
        let source = &mut self.sources[index];
        pick_name(&source.names, &source.source, &mut source.last_index)
    }

    fn note(&mut self, group: &str, variant: &str) {
        self.started += 1;
        if self.log.len() == LOG_LIMIT {
            self.log.remove(0);
        }
        self.log.push((group.to_owned(), variant.to_owned()));
    }
}

/// Проводка деактивации — решение порта, выведенное из цепочки вызовов. У порта нет шага «выключить уровень»: сцена уходит с объектом при переходе на другую карту. У оригинала гашение висит на разрушении уровня: `[ДАН vtables.tsv:203]` `PoLGameLevel` слот 0 = `sub_41DA00`, `[ПСК 0x41DA00]` зовёт `sub_41CD50`, `[ПСК 0x41CD50]` зовёт `sub_420D80` и там же освобождает вектор записей.
///
/// `[ВЫВ]` Место гашения — [`Drop`], а не вызов из кода перехода: его не забудут добавить в новый путь выхода с карты. Вывод по псевдокоду двух функций, цепочка не переснята.
impl Drop for LevelSounds {
    fn drop(&mut self) {
        self.stop();
    }
}

/// ≙ `sub_438560` (`0x438560`): какое из имён источника играть сейчас. `[ПСК]` целиком:
///
/// ```text
/// if (список пуст) return сырая строка;
/// v4 = rand() % n;
/// while (n > 1 && v4 == прошлый) v4 = rand() % n;
/// прошлый = v4; return список[v4];
/// ```
///
/// Перенесено буквально:
/// * пустой список отдаёт сырую строку записи (`+0x0C`), а не «ничего»;
/// * бросок повторяется, пока не выпадет не-прошлый индекс, и даже на первом обращении («прошлый» стартует нулём, `[ПСК 0x41FED0]` `v61 = 0`): на двухэлементном списке первое имя не может оказаться нулевым.
///
/// Жребий — `rand() % n` из ОБЩЕГО состояния библиотеки ([`crate::logic::rng::crt_rand`]), не `Lehmer`: `[ПСК 0x438560]` зовёт импорт `rand`, как и `sub_4FAB30`. `[ДАН]` списки из нескольких имён в поставке есть (девять записей, до 25 имён) — это живой код.
fn pick_name(names: &[String], source: &str, last_index: &mut u32) -> String {
    let count = names.len();
    let Ok(count_u32) = u32::try_from(count) else {
        return source.to_owned();
    };
    if count == 0 {
        return source.to_owned();
    }
    let mut index = crt_rand() % count_u32;
    while count > 1 && index == *last_index {
        index = crt_rand() % count_u32;
    }
    *last_index = index;
    names
        .get(index as usize)
        .cloned()
        .unwrap_or_else(|| source.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::rng::{crt_rand, crt_srand};
    use vis::algebra::Matrix3;

    /// Единичная матрица со строкой переноса — форма всех 233 записей поставки.
    fn placement(kind: u32, frequency: f32, names: &str) -> SoundPlacement {
        SoundPlacement {
            path: "root/general/floors/floor1/sound/sound0".into(),
            source: names.into(),
            names: names
                .split("##")
                .filter(|piece| !piece.is_empty())
                .map(std::borrow::ToOwned::to_owned)
                .collect(),
            kind,
            frequency,
            floor: Some(1),
            world: Matrix3([
                1.0, 0.0, 0.0, 0.0, //
                0.0, 1.0, 0.0, 0.0, //
                0.0, 0.0, 1.0, 0.0, //
                0.0, 0.0, 0.0, 1.0,
            ]),
        }
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    /// Пустой список отдаёт СЫРУЮ строку записи, а не «ничего»: `[ПСК 0x438560]`: `if ((*(this+1) - *this) / 12 == 0) return this + 3;` — поле `+0x0C`. «Упрощение» до `Option<String>`/пропуска молча выключило бы источник, звучащий у оригинала. Жребий при этом НЕ тратится: выход ДО `rand()` (проверяется вторым блоком).
    #[test]
    fn an_empty_name_list_falls_back_to_the_records_raw_string() {
        let mut last = 0;
        assert_eq!(
            pick_name(&[], "levels\\redhot\\car", &mut last),
            "levels\\redhot\\car"
        );
        assert_eq!(last, 0, "прошлый индекс не трогается");

        crt_srand(1);
        let untouched = {
            let mut last = 0;
            let _ = pick_name(&[], "x", &mut last);
            crt_rand()
        };
        crt_srand(1);
        assert_eq!(
            untouched,
            crt_rand(),
            "пустой список не должен тратить жребий: выход стоит выше вызова `rand()`"
        );
    }

    /// На списке из ДВУХ имён первое имя никогда не нулевое: `[ПСК 0x438560]` перебрасывает, пока индекс равен «прошлому», а «прошлый» стартует нулём (`[ПСК 0x41FED0]` `v61 = 0`) — первый выбор обязан дать `1`. Проверяется по многим зёрнам: на одном это совпадение.
    #[test]
    fn on_two_names_the_very_first_pick_can_never_be_the_zeroth() {
        let pair = names(&["first", "second"]);
        for seed in 0..64u32 {
            crt_srand(seed);
            let mut last = 0;
            assert_eq!(
                pick_name(&pair, "raw", &mut last),
                "second",
                "зерно {seed}: «прошлый» стартует нулём, значит нулевой индекс отвергается"
            );
            assert_eq!(last, 1);
        }
    }

    /// Бросок повторяется, пока не выпадет НЕ-прошлый индекс, и повторы тратят жребии. Проверяется расход потока (сколько бросков `rand()` съел выбор), а не «одно имя дважды подряд не звучит»: замена цикла арифметикой (`(index + 1) % n`) сохранит поведение внешне, а поток разойдётся — вместе со всем, что тянет числа следом.
    #[test]
    fn the_repeat_roll_spends_a_draw_for_every_retry() {
        let three = names(&["a", "b", "c"]);
        const LAST: u32 = 1;
        let mut seeds_with_a_retry = 0;

        for seed in 1..256u32 {
            // Сколько бросков должен съесть выбор — вручную по правилу оригинала.
            crt_srand(seed);
            let mut expected = crt_rand() % 3;
            let mut draws = 1u32;
            while expected == LAST {
                expected = crt_rand() % 3;
                draws += 1;
            }
            let stream_after_expected = crt_rand();
            if draws > 1 {
                seeds_with_a_retry += 1;
            }

            crt_srand(seed);
            let mut last = LAST;
            let chosen = pick_name(&three, "raw", &mut last);
            assert_eq!(chosen, three[expected as usize], "зерно {seed}");
            assert_eq!(last, expected, "зерно {seed}");
            assert_ne!(
                expected, LAST,
                "зерно {seed}: прошлый индекс не может выпасть снова"
            );
            // Эта строка ловит подмену: арифметический обход (`(index + 1) % n`) даёт тот же ВИДИМЫЙ результат, но не тратит второй жребий.
            assert_eq!(
                crt_rand(),
                stream_after_expected,
                "зерно {seed}: выбор обязан был съесть {draws} бросок(-ов), а не меньше"
            );
        }

        assert!(
            seeds_with_a_retry > 0,
            "проверка пуста, если ни на одном зерне повторный бросок не сработал"
        );
    }

    /// Разброс старта — `часы + r × 2.0 × период`, ТРЕМЯ раздельными операциями: `[ДИЗ 0x420C97]` `mulss xmm0, [0x682300]` (= `2.0`), `[ДИЗ 0x420CA8]` `mulss xmm0, [ebx-0x28]` (период), `[ДИЗ 0x420CAD]` `addss xmm0, часы` — три округления; `mul_add` округляет один раз и даёт другое младшее число.
    #[test]
    fn the_start_scatter_is_three_separate_operations_not_a_fused_multiply_add() {
        const NOW: f32 = 7.5;
        let mut mismatches = 0;
        for seed in 1..512u32 {
            crt_srand(seed);
            let roll = crt_rand_unit();

            crt_srand(seed);
            let level =
                LevelSounds::activate(&[placement(SoundPlacement::RANDOM_3D, 42.0, "a")], NOW);

            let literal = roll * 2.0 * 42.0 + NOW;
            assert_eq!(
                level.sources[0].next_time.to_bits(),
                literal.to_bits(),
                "зерно {seed}: разброс обязан считаться теми же тремя операциями"
            );
            if roll.mul_add(2.0 * 42.0, NOW).to_bits() != literal.to_bits() {
                mismatches += 1;
            }
        }
        assert!(
            mismatches > 0,
            "проверка пуста, если `mul_add` нигде не расходится с раздельной записью"
        );
    }

    /// Активация тратит РОВНО один жребий на обычный источник и два на зацикленный, выбор имени ПЕРВЫМ: `[ДИЗ 0x420ADE]` `call 0x438560` выше `[ДИЗ 0x420C84]` `call 0x4fab30`; перестановка внешне ничего не меняет и сдвигает весь общий поток `rand()`.
    #[test]
    fn activation_spends_the_name_roll_before_the_scatter_roll() {
        const SEED: u32 = 99;

        // Случайный источник: только разброс.
        crt_srand(SEED);
        let _ = LevelSounds::activate(&[placement(SoundPlacement::RANDOM_2D, 3.0, "a")], 0.0);
        let after_random = crt_rand();
        crt_srand(SEED);
        let _ = crt_rand_unit();
        assert_eq!(
            after_random,
            crt_rand(),
            "обычный источник тратит один жребий"
        );

        // Зацикленный с одним именем: сначала выбор имени, потом разброс.
        crt_srand(SEED);
        let _ = LevelSounds::activate(&[placement(SoundPlacement::CYCLED_2D, 3.0, "a")], 0.0);
        let after_cycled = crt_rand();
        crt_srand(SEED);
        let _ = crt_rand(); // sub_438560: rand() % 1 -- жребий тратится и на одном имени
        let _ = crt_rand_unit(); // sub_4FAB30: разброс
        assert_eq!(
            after_cycled,
            crt_rand(),
            "порядок обязан быть «имя, затем разброс», а не наоборот"
        );
    }

    /// Зацикленный источник заводится на активации и попадает в журнал даже без звуковой
    /// системы; случайный на активации молчит.
    #[test]
    fn activation_starts_the_looping_sources_and_only_them() {
        crt_srand(1);
        let level = LevelSounds::activate(
            &[
                placement(SoundPlacement::CYCLED_2D, 1.0, "ambient/sewers"),
                placement(SoundPlacement::RANDOM_3D, 8.0, "liquid/drop_01"),
            ],
            0.0,
        );
        assert_eq!(level.len(), 2);
        assert_eq!(level.started(), 1);
        assert_eq!(
            level.log(),
            [(
                GROUP_LODINAMIC_CYCLED_2D.to_owned(),
                "sounds/ambient/sewers.wav".to_owned()
            )]
        );
    }
}
