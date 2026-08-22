//! Источники звука уровня в рантайме: чем карта шумит сама по себе.
//!
//! Три места оригинала, и все три здесь:
//!
//! * **активация уровня** — `sub_420A50` (`0x420A50`), `PoLGameLevel` слот 4
//!   (`[ДАН vtables.tsv:207]`): заводит зацикленные голоса и разбрасывает старты случайных;
//! * **покадровый тик** — `sub_4210E0` (`0x4210E0`), `PoLGameLevel` слот 3
//!   (`[ДАН vtables.tsv:206]`): играет случайные, когда подошёл их срок;
//! * **деактивация** — `sub_420D80` (`0x420D80`): гасит зацикленные голоса.
//!
//! Где именно стоит покадровый вызов — прочитано по ТЕЛУ кадрового обновления, `[ПСК 0x403810]`
//! (то есть по псевдокоду, дизассемблером эту цепочку я не переснимал): `sub_403F60()` даёт мир,
//! его слот 32 — текущий уровень, и дальше `уровень->vt[12]` (то есть слот 3, `sub_4210E0`) с
//! аргументом `dword_70D960`. Это ТОТ ЖЕ блок кадра, в котором ниже стоит `sub_4A2490` — тик
//! менеджера эффектов, и стоит он ПОСЛЕ, что порядок в [`crate::level::scene`] и повторяет.
//!
//! Разбор записи и все замеры — `docs/audit/2026-08-22-level-sounds.md`.

use super::document::SoundPlacement;
use crate::logic::rng::{crt_rand, crt_rand_unit};
use crate::logic::sound::{
    plain_variant_path, SoundBridge, GROUP_LODINAMIC, GROUP_LODINAMIC_CYCLED,
};

/// Плоский разовый пресет случайного источника — `[ДАН strings.tsv:127]` `0x6832F8`,
/// используется только в `sub_4210E0`. Описан в поставке: `Scripts/Sound/gamelevel.seng`,
/// `ambient lodinamic2d { repeat 0; distance 15.0 9.0; no3D; }`.
pub const GROUP_LODINAMIC_2D: &str = "lodinamic2d";

/// Плоский зацикленный пресет — `[ДАН strings.tsv:128]` `0x683304`, используется только в
/// `sub_420A50`. В поставке: `ambient lodinamiccycled2d { distance 3.0 9.0; no3D; }`.
pub const GROUP_LODINAMIC_CYCLED_2D: &str = "lodinamiccycled2d";

/// Длина диагностического хвоста [`LevelSounds::log`]. Ровно как у
/// `crate::logic::sound::SoundBridge`'s `voice_log`: на машине без звука иначе нечем увидеть,
/// что источник действительно зазвучал.
const LOG_LIMIT: usize = 32;

/// Один источник звука карты — это те же 72 байта записи оригинала, только полями наружу.
struct Source {
    /// Имена файлов после резки по `##` — поле записи `+0x00`.
    names: Vec<String>,
    /// Сырое значение свойства имени — поле записи `+0x0C`. Его же возвращает `sub_438560`,
    /// когда список имён пуст.
    source: String,
    /// Код типа — поле записи `+0x1C`, битовая маска [`SoundPlacement::FLAG_FLAT`] и соседей.
    kind: u32,
    /// Период — поле записи `+0x20`.
    frequency: f32,
    /// Положение (центр ящика записи) — поле записи `+0x28`.
    position: [f32; 3],
    /// Время следующего проигрывания — поле записи `+0x24`.
    next_time: f32,
    /// Индекс имени, сыгранного прошлый раз, — поле записи `+0x18`. У оригинала это просто
    /// число, инициализированное нулём (`[ПСК 0x41FED0]` `v61 = 0`), и первый бросок сравнивается
    /// именно с нулём.
    last_index: u32,
    /// Живой зацикленный голос — поле записи `+0x40`. Пусто у случайных источников и на машине
    /// без звуковой системы.
    voice: Option<muffle::Emitter>,
}

/// Источники звука уровня целиком — вектор поля уровня `+0x8E0`.
#[derive(Default)]
pub struct LevelSounds {
    sources: Vec<Source>,
    /// Что было запущено, в порядке запуска: `(пресет, путь образца)`. Диагностический и
    /// тестовый шов — см. [`LOG_LIMIT`].
    log: Vec<(String, String)>,
    /// Сколько раз вообще что-то запускалось с момента активации. Не обрезается, в отличие от
    /// [`Self::log`].
    started: usize,
}

impl LevelSounds {
    /// ≙ `sub_420A50` (`0x420A50`), первый из двух его проходов: обход вектора `+0x8E0`.
    ///
    /// На каждую запись делаются ДВЕ вещи, и вторая — безусловно:
    ///
    /// 1. если взведён бит «зацикленный» (`[ДИЗ 0x420AA3]` `test byte [ebx+0x1c], 4`) —
    ///    завести постоянный голос и пустить его;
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
    /// ⛔ **Порядок бросков важен, и он снят по адресам.** Зацикленная запись СНАЧАЛА тратит
    /// жребий на выбор имени (`[ДИЗ 0x420ADE]` `call 0x438560`) и только потом — жребий на
    /// разброс (`[ДИЗ 0x420C84]` `call 0x4fab30`). Оба идут из ОДНОГО состояния `rand()`
    /// библиотеки ([`crate::logic::rng`]), поэтому перестановка сдвинула бы всё, что тянет
    /// числа следом.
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
            // `[ДИЗ 0x420CB5]`: часы + r × 2.0 × период. Безусловно, и для зацикленных тоже —
            // им это поле потом никто не читает, но жребий тратится.
            //
            // ⚠️ Умножения РАЗДЕЛЬНЫЕ, и `mul_add` тут не годится: у оригинала три отдельные
            // инструкции `mulss`/`mulss`/`addss`, то есть три округления, а слитая операция
            // округляет один раз и даёт другое младшее число.
            source.next_time = crt_rand_unit() * 2.0 * source.frequency + now;
            level.sources.push(source);
        }
        level
    }

    /// ≙ `sub_4210E0` (`0x4210E0`), покадровый шаг.
    ///
    /// `[ДИЗ 0x421140 … 0x421180]`:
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
    /// ⚠️ Жребий `sub_4FAB30` тратится на КАЖДЫЙ случайный источник КАЖДЫЙ кадр, независимо от
    /// того, зазвучал он или нет. Это не оптимизируемая мелочь: `rand()` в игре один на всё
    /// (`crate::logic::rng`'s `CRT_STATE`), и пропуск броска сдвинул бы чужие
    /// последовательности.
    ///
    /// ⛔ **РАСХОЖДЕНИЕ ПОРТА, и оно следует прямо из строки выше.** Формула перенесена буквально,
    /// но её результат **зависит от частоты кадров**, а частота кадров у порта своя. Отсюда две
    /// разные вещи:
    ///
    /// 1. **Звуки срабатывают чаще или реже, чем у оригинала.** Порог — это не «раз в период», а
    ///    «первый кадр, на котором выпало достаточно малое `r`»: чем больше кадров в секунду, тем
    ///    больше попыток на ту же секунду и тем раньше в среднем срабатывает источник. На вдвое
    ///    большей частоте кадров карта шумит заметно чаще.
    /// 2. **⚠️ Важнее первого: общий поток случайных чисел крутится с другой скоростью.** На
    ///    `sewer` это двадцать лишних бросков `rand()` на кадр, на `redhot` — двадцать пять. Всё,
    ///    что тянет числа из того же состояния следом — реплики отряда, выбор образцов, картинка
    ///    экрана загрузки, — получит другую последовательность, чем у оригинала на той же карте.
    ///
    /// Ни то ни другое не «чинится» подгонкой формулы: чинится только фиксированным шагом
    /// логики, которого у порта нет. Заведено в `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`,
    /// раздел «U8».
    ///
    /// После пуска время следующего сдвигается на ПЕРИОД (`+= frequency`), а не приравнивается
    /// текущим часам — `[ПСК 0x4210E0]` `*(float *)(i + 36) += *(float *)(i + 32)`.
    pub fn tick(&mut self, now: f32, bridge: &mut SoundBridge) {
        for index in 0..self.sources.len() {
            if self.sources[index].kind & SoundPlacement::FLAG_RANDOM == 0 {
                continue;
            }
            let elapsed = now - self.sources[index].next_time;
            let frequency = self.sources[index].frequency;
            let roll = crt_rand_unit();
            if elapsed <= roll.sqrt() * frequency {
                continue;
            }
            let group = if self.sources[index].kind & SoundPlacement::FLAG_FLAT == 0 {
                GROUP_LODINAMIC
            } else {
                GROUP_LODINAMIC_2D
            };
            let variant = plain_variant_path(&self.pick_name(index));
            self.sources[index].next_time += frequency;
            let position = self.sources[index].position;
            // `[ПСК 0x4210E0]`: положение задаётся ВСЕГДА, и плоскому источнику тоже — пресет
            // `lodinamic2d` объявлен `no3D`, так что для него это ничего не меняет.
            bridge.emit_at(group, &variant, position);
            self.note(group, &variant);
        }
    }

    /// ≙ `sub_420D80` (`0x420D80`): у каждой зацикленной записи гасится голос и обнуляется
    /// держатель `+0x40`. Случайных это не касается — их выстрелы разовые и живут своей жизнью.
    ///
    /// Кто это зовёт у оригинала — **деструктор уровня**, и цепочка прочитана целиком:
    /// `[ДАН vtables.tsv:203]` `PoLGameLevel` слот **0** = `sub_41DA00`, тот зовёт `sub_41CD50`, а
    /// у `sub_41CD50` строка 50 — `sub_420D80()`, и ниже, строкой 220, он же освобождает вектор
    /// записей шагом `72` байта. То есть гашение зацикленных — часть разрушения уровня, а не
    /// отдельная кнопка. Поэтому в порту его зовёт [`Drop`], см. соседнюю реализацию.
    pub fn stop(&mut self) {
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

    /// Есть ли у карты источники звука вообще.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }

    /// Сколько зацикленных голосов реально заведено. На машине без звуковой системы — ноль, и
    /// это правильный ответ: у оригинала там тоже нет голоса.
    #[must_use]
    pub fn live_cycled(&self) -> usize {
        self.sources
            .iter()
            .filter(|source| source.voice.is_some())
            .count()
    }

    /// Сколько раз что-либо запускалось с момента активации — включая зацикленные.
    #[must_use]
    pub fn started(&self) -> usize {
        self.started
    }

    /// Последние [`LOG_LIMIT`] запусков в порядке запуска: `(пресет, путь образца)`.
    #[must_use]
    pub fn log(&self) -> &[(String, String)] {
        &self.log
    }

    /// ≙ ветка `(*(BYTE*)(v1+28) & 4) != 0` в `sub_420A50`: постоянный голос по пресету.
    ///
    /// ⛔ **Вторая ветка здесь мертва у самого оригинала.** Пресет выбирается по биту 1
    /// (`[ДИЗ 0x420AB2]` `and al, 1`, дальше `[ДИЗ 0x420B03]` `mov esi, 0x683304` /
    /// `[ДИЗ 0x420B0E]` `cmove esi, edi`), а зацикленным бывает только код `5`, у
    /// которого бит 1 взведён всегда: код `4` разбор не выдаёт никогда, потому что третья
    /// проверка типа сравнивает `random2d` повторно
    /// (`[ДИЗ 0x438B7C]` и `0x438BA1` — один литерал `0x683744`). См.
    /// [`SoundPlacement::CYCLED_3D`]. Ветка написана буквально, как в оригинале, а не «убрана
    /// как недостижимая»: недостижима она СЛЕДСТВИЕМ ошибки разбора, и если разбор когда-нибудь
    /// починят, поведение должно оказаться здесь, а не потеряться.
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
                    // Та самая мёртвая ветка, `[ДИЗ 0x420C27]` `cmp byte [ebp-0xe1], 0` /
                    // `jne`: `lea ecx, [ebx+0x28]` -> `call 0x403a90` -> слот 4 голоса.
                    emitter.set_position(muffle::Vec3::new(
                        source.position[0],
                        source.position[1],
                        source.position[2],
                    ));
                }
                emitter.play();
                Some(emitter)
            }
            // Звуковой системы нет (тест, машина без вывода) или образец не нашёлся: у оригинала
            // здесь тоже остался бы пустой держатель.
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

/// ⭐ **Проводка деактивации.** У порта нет отдельного шага «выключить уровень»: сцена уходит
/// вместе с объектом, когда игра переходит на другую карту. У оригинала ровно так же —
/// `sub_420D80` зовётся из `sub_41CD50`, а того зовёт деструктор уровня `sub_41DA00`
/// (`PoLGameLevel` слот 0, `[ДАН vtables.tsv:203]`). Значит правильное место для гашения
/// зацикленных голосов — [`Drop`], а не вызов из кода перехода.
impl Drop for LevelSounds {
    fn drop(&mut self) {
        self.stop();
    }
}

/// ≙ `sub_438560` (`0x438560`): какое из имён источника играть сейчас.
///
/// `[ПСК]` целиком:
///
/// ```text
/// if (список пуст) return сырая строка;
/// v4 = rand() % n;
/// while (n > 1 && v4 == прошлый) v4 = rand() % n;
/// прошлый = v4; return список[v4];
/// ```
///
/// Два места, где легко ошибиться, и оба перенесены буквально:
///
/// * **пустой список отдаёт сырую строку** записи (поле `+0x0C`), а не «ничего»;
/// * **бросок повторяется, пока не выпадет не-прошлый индекс**, и повтор работает даже на первом
///   обращении, потому что «прошлый» стартует нулём (`[ПСК 0x41FED0]` `v61 = 0`). То есть на
///   двухэлементном списке первое имя никогда не может оказаться нулевым.
///
/// ⚠️ Жребий — `rand() % n` из ОБЩЕГО состояния библиотеки ([`crate::logic::rng::crt_rand`]), а
/// не `Lehmer`: `[ПСК 0x438560]` зовёт импорт `rand`, тот же, что и `sub_4FAB30`.
/// `[ДАН]` списки из нескольких имён в поставке есть — девять записей, до 25 имён, — так что это
/// живой код, а не запас.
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
