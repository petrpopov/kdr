//! «Кто уже убит в этой партии»: `RespawnerDeadList` (`dword_710E74`) и два поимённых списка
//! рядом. Состояние ПРОЦЕССА, переживающее уход с карты, смену фазы и эпизода: иначе убитый уличный
//! торговец воскресал бы при повторном заходе, а убитый именной после смены фазы.
//!
//! # RespawnerDeadList: счётчики рядовых (`sub_578FA0` / `sub_57A1A0`)
//!
//! Синглтон процесса `dword_710E74` (`sub_5792A0` при первом обращении, `{ДИЗ 0x5792B6}` пишет
//! vtable `0x694318`), одна структура с четырьмя базами (adjustor-thunks `0x578CE0`/`0x578CE8`:
//! `sub ecx, 4/8`), здесь две:
//!
//! * база 1 (`0x694318`): **слот 2 = OnDeath** (`sub_5796D0`, тело `sub_57A1A0`), **слот 4 =
//!   Count** (`sub_578FA0`);
//! * база 2 (`0x694330`): слот 1 = `sub_579DF0`: обёртка OnDeath с гейтом suppress;
//! * база 3 (`0x69433c`): слот 1 = `sub_579DA0`: событие 4 шины сущности («уничтожить список и
//!   перечитать поколение»); **спит** («Поколение»).
//!
//! Вектор записей (раскладка по разбору `sub_578FA0`) по 48 байт (`[ДИЗ 0x579119: add dword ptr
//! [ebp+8], 0x30]`), начало/конец `+0x0c`/`+0x10` синглтона:
//!
//! | смещение | что |
//! |---|---|
//! | `+0x00` | kind записи: **256 — люди**, 512 — техника (`{ДИЗ 0x50E6F6}`, правило техники), **1024 — торговцы** ([`crate::logic::trade::DeadTraders::TRADERS_SPAWN_KIND`]) |
//! | `+0x04` | `people` — `sys_id` строки расстановки |
//! | `+0x10` | `zone` |
//! | `+0x1c` | `label` |
//! | `+0x28` | счётчик убитых |
//! | `+0x2c` | поколение записи |
//!
//! **Ключ — `(kind, people, label, zone)` БЕЗ имени карты**: список один на процесс; в выгрузке
//! `levels.dat` живого теста записи `h_house`/`freezone`/`china_town` лежат вперемешку в ОДНОЙ
//! секции {ВЕЩ}; имя уровня в ключе смешало бы карты.
//!
//! **Count** (`sub_578FA0`, слот 4): find-or-create: полное совпадение `(kind, people, label,
//! zone)` И поколения: `[ДИЗ 0x579100: cmp eax, [edx+ecx]]` (kind), `{ДИЗ 0x57910F: cmp eax,
//! [ecx+0x18]}` (`+0x2c` записи против `+0x18` синглтона). Промах ДОПИСЫВАЕТ запись: `{ДИЗ
//! 0x579199: mov dword ptr [ebp-0x24], 0}` (счётчик 0) и `[ДИЗ 0x5791A6: mov eax, [eax+0x18]]`
//! (поколение текущее): запись рождается ЗАПРОСОМ расстановки, не смертью. Формула сложности читает
//! счётчик: `[ДИЗ 0x50DA6E: call dword ptr [eax+0x10]]`, слот 4 в `sub_50D980`.
//!
//! **OnDeath** (`sub_57A1A0`, слот 2): поиск БЕЗ kind (`people` `{ДИЗ 0x57A223}`, `label` `[ДИЗ
//! 0x57A27B]`, `zone` `{ДИЗ 0x57A2D2}`, поколение `{ДИЗ 0x57A324}`), при совпадении `{ДИЗ 0x57A35C:
//! inc dword ptr [edx+ebx+0x28]}`; записи не создаёт (цикл исчерпывается, `0x57A360`). Следствия
//! перенесены буквально: одинаковые `(people, label, zone)` в двух строках ДЕЛЯТ счётчик; свои
//! (отряд) в счётчики не попадают (записи нет, [`crate::logic::squad::land`] строк не сажает; гейт
//! «строка из таблицы» повторяет это).
//!
//! **Suppress**: `sub_579DF0`: третий dword груза оповещения 3 (`[ДИЗ 0x579DF6: cmp dword ptr
//! [edx+8], 0]`); ноль — OnDeath. Единственный рассыльщик (`sub_518BC0`, `{ДИЗ 0x518BF9: push 0}`)
//! шлёт ноль: порт гейт не переносит.
//!
//! **Поколение — константа: событие 4 СПИТ {ВЕЩ}.** Поколение (`+0x18`, `0x710E8C`) пишет ТОЛЬКО
//! `sub_579DA0` (событие 4), он же чистит вектор. Вещдок (сброшенный `levels.dat`): за прогон не
//! сработал ни разу (записи ТРЁХ карт вперемешку, `generation = 0`, `lor` со счётчиком 1 жив ПОСЛЕ
//! `phase(1)`). Почему подписка (`sub_50E4C0` → `sub_5794A0` → `sub_549830(наблюдатель, 4)`) не
//! отрабатывает — открытый вопрос. Порт: `KillCounters::generation` сериализуется, НИКЕМ не
//! пишется, сравнение `[0x57910F]` остаётся и всегда совпадает. Оживит событие только новая улика.
//! Смена эпизода чистит ФАЙЛ `levels.dat` (`sub_5106E0`), не память.
//!
//! # Два поимённых списка: `DeadListImp1`
//!
//! Синглтоны (`dword_710E94` торговцы, `sub_579300`) с `std::set<std::string>`:
//!
//! * **торговцы** (`sub_579670`): слот 6 сущности ≠ 0 (`[ДИЗ 0x579681: call [eax+0x18]; test
//!   eax,eax]`) → имя в множество (`0x435B70`); `sub_50E6C0`: kind == 1024 и имя в множестве → ноль
//!   тел;
//! * **герои** (`sub_5795E0`): слот 5 ≠ 0 (`{ДИЗ 0x5795F2}`) и сторона `[identity+0x1a8]` ∈ {1, 4,
//!   5}: ТРИ сравнения ОДНОГО поля (`{ДИЗ 0x579602/0x579612/0x579622}`; разведка читала 1/4 как
//!   `identity+424`, 5 как «identity\[106\]»). `1` — сторона без имени (`TEAM_CREATED`), `4` игрок;
//!   `5` — не сторона реестра (`sub_561A90` печатает имена у 1/2/4/8), недостижимо: литерал
//!   сохранён, ветки нет.
//!
//! Чистит ТОЛЬКО новая игра: `sub_579D50` чистит множество при пустом списке аргумента (`[ДИЗ
//! 0x579D59: cmp eax, [edx+8]]`, entryBegin == entryEnd); смена эпизода — нет.
//!
//! # Файловая часть
//!
//! [`crate::logic::levels_dat`]. ОТСТУПЛЕНИЕ: скользящая модель оригинала (одна секция на последнюю
//! покинутую карту, чтение при совпадении имени) упрощена. Разведка
//! `docs/audit/recon-respawn-difficulty.md`; байты `tools/pe_disasm.py` по
//! `$KDR_RECON_DIR/kdgame/bin/kdgame.exe`.

use serde::{Deserialize, Serialize};

use crate::logic::trade::DeadTraders;
use std::cell::RefCell;
use std::collections::BTreeSet;

/// kind записи расстановки «люди»: `{ДИЗ 0x50C4C0:127}` (`sub_50BC40(rule, 256, 4)`), маска `DoNotSpawnTeammateRule` и kind-столбец счётчиков.
pub const PEOPLE_SPAWN_KIND: i32 = crate::logic::registry::KIND_PEOPLE as i32;
/// kind записи расстановки «техника»: `[ДИЗ 0x50E6F6: cmp dword ptr [edx], 0x200]`, маска `DoNotSpawnKilledVehiclesRule`. Счётчики такой записью НЕ ведутся (OnDeath их не пишет), и killed техники в формуле всегда ноль.
pub const VEHICLES_SPAWN_KIND: i32 = crate::logic::registry::KIND_VEHICLE as i32;
/// kind записи расстановки «торговцы»: `sub_54D270` (`v57 = 1024`).
pub const TRADERS_SPAWN_KIND: i32 = crate::logic::trade::DeadTraders::TRADERS_SPAWN_KIND;

/// kind записи расстановки секции `section`: то, что `sub_54C000`/`sub_54E3B0`/`sub_54D270` кладут в `+0` записи и что сравнивает `Count` (`{ДИЗ 0x579100}`).
#[must_use]
pub fn spawn_kind_of(section: crate::logic::spawn::Section) -> i32 {
    use crate::logic::spawn::Section;
    match section {
        Section::People => PEOPLE_SPAWN_KIND,
        Section::Vehicles => VEHICLES_SPAWN_KIND,
        Section::Traders => TRADERS_SPAWN_KIND,
    }
}

/// Одна запись списка: 48 байт оригинала (раскладка в доке модуля). Имени карты в ключе НЕТ: список глобальный на процесс {ВЕЩ} (записи трёх карт вперемешку в одной секции `levels.dat` живого теста владельца).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CounterRecord {
    kind: i32,
    people: String,
    label: String,
    zone: String,
    counter: u32,
    generation: i32,
}

/// Вектор записей счётчиков ≙ `+0x0c..+0x10` синглтона `dword_710E74`, а `Self::generation` — его поле `+0x18` (`0x710E8C`). Линейный поиск, как у оригинала: записей по числу строк таблицы, а не по всему корпусу.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KillCounters {
    records: Vec<CounterRecord>,
    /// Поколение синглтона: КОНСТАНТА: пишет его только событие 4 (`sub_579DA0`), а оно СПИТ {ВЕЩ} (у всех записей прогона `generation = 0`, `lor` со счётчиком жив после `phase(1)`). Сериализуется (документирует раскладку оригинала), никем не пишется; сравнение в `count`/`on_death` всегда совпадает.
    generation: i32,
}

impl KillCounters {
    /// ≙ `sub_578FA0`, слот 4 Count: find-or-create: возвращает счётчик записи, совпавшей по `(kind, people, label, zone)` И поколению (перенос `{ДИЗ 0x57910F}`: запись `+0x2c` против поля синглтона). При промахе дописывает запись со счётчиком 0 (`{ДИЗ 0x579199}`) и поколением синглтона (`{ДИЗ 0x5791A6}`). Формула сложности зовёт на КАЖДОЙ строке уровневой загрузки.
    pub fn count(&mut self, kind: i32, people: &str, label: &str, zone: &str) -> u32 {
        let found = self.records.iter_mut().find(|record| {
            record.kind == kind
                && record.people == people
                && record.label == label
                && record.zone == zone
                // `[0x57910F]`: поколение записи против поля синглтона (вечно 0: событие 4 спит, [`Self::generation`]).
                && record.generation == self.generation
        });
        if let Some(record) = found {
            return record.counter;
        }
        self.records.push(CounterRecord {
            kind,
            people: people.to_owned(),
            label: label.to_owned(),
            zone: zone.to_owned(),
            counter: 0,
            generation: self.generation,
        });
        0
    }

    /// ≙ `sub_57A1A0`, слот 2 OnDeath: инкремент при совпадении `(people, label, zone)` и поколения (`{ДИЗ 0x57A324}`, тот же перенос `[0x57910F]`). Kind НЕ сравнивается (`{ДИЗ 0x57A223..0x57A327}`, все три строки), поэтому две строки с одинаковым ключом делят один счётчик. Записи при отсутствии НЕ создаёт.
    /// Возвращает, нашлась ли запись: `false` значит «смерть не посчитана», у живого прогона первый признак разорванного звена (запись рождается только запросом расстановки, [`Self::count`]).
    pub fn on_death(&mut self, people: &str, label: &str, zone: &str) -> bool {
        let found = self.records.iter_mut().find(|record| {
            record.people == people
                && record.label == label
                && record.zone == zone
                && record.generation == self.generation
        });
        match found {
            Some(record) => {
                record.counter += 1;
                true
            }
            None => false,
        }
    }

    /// Перенос записи из сейва оригинала (`level_all_dead_list`, `sub_579AB0`): запись кладётся как есть, без поиска. Поколение синглтона у оригинала в файл не пишется; порт принимает поколение записей ([`Self::adopt_generation`]).
    pub fn push_imported(
        &mut self,
        kind: i32,
        people: &str,
        label: &str,
        zone: &str,
        counter: u32,
        generation: i32,
    ) {
        self.records.push(CounterRecord {
            kind,
            people: people.to_owned(),
            label: label.to_owned(),
            zone: zone.to_owned(),
            counter,
            generation,
        });
    }

    /// Метка и регион записи списка по имени тела (запись с ненулевым счётчиком предпочтительнее): труп из сейва оригинала хранит только имя, а метку и регион узнаёт отсюда.
    #[must_use]
    pub fn imported_key_for(&self, people: &str) -> Option<(String, String)> {
        let mut matching = self.records.iter().filter(|record| record.people == people);
        let first = matching.next()?;
        let best = std::iter::once(first)
            .chain(matching)
            .find(|record| record.counter > 0)
            .unwrap_or(first);
        Some((best.label.clone(), best.zone.clone()))
    }

    /// Поколение синглтона берётся у записей, перенесённых из `.sav`: оригинал после загрузки видит его нулём (поле не сериализуется), и записи позднего поколения перестают совпадать с запросами — счётчики убитых сбросились бы. Порт сохраняет счёт игрока.
    pub fn adopt_generation(&mut self) {
        let mut generations = self.records.iter().map(|record| record.generation);
        if let Some(first) = generations.next() {
            if generations.all(|generation| generation == first) {
                self.generation = first;
            }
        }
    }

    /// Сколько записей сейчас в списке: тестовый шов.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_len(&self) -> usize {
        self.records.len()
    }
}

/// Имена героев, убитых в этой партии: `DeadListImp1<IsHero>` (`sub_5795E0`). У оригинала второй `std::set<std::string>`; своего адреса синглтона разведка не назвала, поведению это не мешает: читает список только правило расстановки с маской 256.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadHeroes {
    names: BTreeSet<String>,
}

impl DeadHeroes {
    /// ≙ `sub_5795E0`: сторона жертвы ∈ {1, 4, 5} (`{ДИЗ 0x579602..0x579629}`): имя в множество. Литерал `5` стороны реестра не имеет и на данных недостижим; 1 = [`crate::logic::registry::TEAM_CREATED`] («none» колонки `team`), 4 игрок.
    pub fn record_death(&mut self, name: &str) {
        self.names.insert(name.to_owned());
    }

    /// ≙ слот 4 списка, `Contains`: так ли это имя.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    /// Сторона тела геройская? Предикат из доки [`DeadHeroes`], применённый к КОЛОНКЕ `team` тела ([`crate::logic::spawn_runtime::team_byte_for`]). Литерал `5` назван в доке, ветки не имеет.
    #[must_use]
    pub fn is_hero_side(section: crate::logic::spawn::Section, team: &str) -> bool {
        use crate::logic::spawn_runtime::team_byte_for;
        section == crate::logic::spawn::Section::People
            && matches!(team_byte_for(section, team), 1 | 4)
    }

    #[must_use]
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// Весь синглтон разом: счётчики рядовых и оба поимённых списка, как его держит процесс: `KILLS`, thread-local по тем же причинам, что у [`crate::logic::campaign`]: логика идёт на одном потоке, а каждому тесту достаётся чистое состояние.
/// Serde: синглтон целиком и ЕСТЬ кусок сейва (`logic_bureau` + `level_*_dead_list`): тип уже плоский, отдельное зеркальное `Save*` породило бы только дрейф.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kills {
    /// ≙ `RespawnerDeadList` (`dword_710E74`): счётчики рядовых.
    pub counters: KillCounters,
    /// ≙ `DeadListImp1<IsTrader>` (`dword_710E94`, `sub_579670`): имена убитых торговцев. Хранилище — [`crate::logic::trade::DeadTraders`].
    pub dead_traders: DeadTraders,
    /// ≙ `DeadListImp1<IsHero>` (`sub_5795E0`): имена убитых героев.
    pub dead_heroes: DeadHeroes,
}

impl Kills {
    /// Пустое состояние новой игры: никто не убит, счётчиков нет.
    #[must_use]
    pub fn new() -> Kills {
        Kills::default()
    }

    /// Вход в уровень: для счётчиков НЕ ДЕЛАЕТ НИЧЕГО. Единственный писатель поколений/чисток, событие 4 (`sub_579DA0`), СПИТ {ВЕЩ}, а смена эпизода у оригинала пересоздаёт пустым только ФАЙЛ `levels.dat` (`sub_5106E0`), не память: в вещдоке записи трёх карт одной партии вперемешку.
    /// Сигнатура хранит аргументы места, где событие стояло бы (документирует шину; коду они не нужны).
    pub fn begin_level(&mut self, _phase: i32, _episode_changed: bool) {
        // Намеренно пусто: счётчики вечны в пределах партии.
    }

    /// ≙ `sub_579D50` на новой игре: счётчики и ОБА поимённых списка пусты (`[ДИЗ 0x579D59: cmp eax, [edx+8]]`: чистка при пустом списке аргумента).
    pub fn reset_for_new_game(&mut self) {
        self.counters = KillCounters::default();
        self.dead_traders = DeadTraders::new();
        self.dead_heroes = DeadHeroes::default();
    }
}

thread_local! {
    static KILLS: RefCell<Option<Kills>> = const { RefCell::new(None) };
}

/// Сделать что-то с синглтоном убитых, начав пустой, если никто не начал. # Panics: при повторном входе (замыкание, снова зовущее `with`); такого нет.
pub fn with<R>(body: impl FnOnce(&mut Kills) -> R) -> R {
    KILLS.with(|cell| {
        let mut slot = cell.borrow_mut();
        body(slot.get_or_insert_with(Kills::new))
    })
}

/// Запущен ли синглтон в этом процессе/потоке: шов дисковой памяти [`crate::logic::levels_dat`]: файл применяется, только пока состояние не тронуто.
#[doc(hidden)]
#[must_use]
pub fn is_started() -> bool {
    KILLS.with(|cell| cell.borrow().is_some())
}

/// Полный сброс: новая игра и шов тестов.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn reset_for_tests() {
    KILLS.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Count при промахе ДОПИСЫВАЕТ запись со счётчиком 0: `{ДИЗ 0x579199}`.
    #[test]
    fn count_creates_a_zero_entry_on_a_miss() {
        let mut counters = KillCounters::default();
        assert_eq!(
            counters.count(PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader"),
            0
        );
        assert_eq!(counters.debug_len(), 1, "the miss appended a record");
        // Повторный запрос находит ту же запись, а не плодит новую.
        assert_eq!(
            counters.count(PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader"),
            0
        );
        assert_eq!(counters.debug_len(), 1);
    }

    /// OnDeath при отсутствии записи НЕ создаёт её: `{ДИЗ 0x57A360}`: цикл исчерпан, выхода нет.
    #[test]
    fn on_death_creates_nothing_on_a_miss() {
        let mut counters = KillCounters::default();
        counters.on_death("soldier", "c4", "citytrader");
        assert_eq!(counters.debug_len(), 0, "OnDeath must not create records");
        // ...а созданная позже Count-ом запись начинается с нуля, не с инкремента.
        assert_eq!(
            counters.count(PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader"),
            0
        );
    }

    /// Убит один из двух `street_trader`: счётчик стал 1 и вычитается формулой.
    #[test]
    fn a_death_is_counted_against_the_record() {
        let mut counters = KillCounters::default();
        assert_eq!(
            counters.count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader"),
            0
        );
        counters.on_death("street_trader", "c4", "citytrader");
        assert_eq!(
            counters.count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader"),
            1
        );
    }

    /// Две строки с одинаковыми `(people, label, zone)` ДЕЛЯТ один счётчик: OnDeath ищет БЕЗ kind (`{ДИЗ 0x57A223..0x57A327}`: только три строки и поколение).
    #[test]
    fn two_rows_with_one_key_share_one_counter() {
        let mut counters = KillCounters::default();
        // soldier живёт в двух строках таблицы.
        assert_eq!(
            counters.count(PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader"),
            0
        );
        counters.on_death("soldier", "c4", "citytrader");
        // Запись одна (первый count её создал), счётчик общий и виден обоим запросам.
        assert_eq!(counters.debug_len(), 1);
        assert_eq!(
            counters.count(PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader"),
            1
        );
    }

    /// Другая строка с другим ключом: ДРУГОЙ счётчик.
    #[test]
    fn another_key_keeps_its_own_counter() {
        let mut counters = KillCounters::default();
        counters.count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader");
        counters.on_death("prostitute", "c4", "postitute");
        assert_eq!(
            counters.count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader"),
            0
        );
    }

    /// Счётчик ПЕРЕЖИВАЕТ смену фазы. Поколения обесценивали бы записи СРАВНЕНИЕМ (`sub_57A1A0`/`sub_578FA0` сверяют `+0x2c` с полем синглтона), но писать это поле умеет только событие 4, а оно СПИТ {ВЕЩ} (`lor` со счётчиком 1 жив после `phase(1)`): поле константа, сравнение `[0x57910F]` всегда совпадает, «нового поколения» не наступает.
    #[test]
    fn a_phase_change_keeps_the_records_valued() {
        let mut kills = Kills::new();
        assert_eq!(
            kills
                .counters
                .count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader"),
            0
        );
        kills.counters.on_death("street_trader", "c4", "citytrader");
        // «Фаза ушла вперёд» тем же входом, которым событие 4 стояло бы в живом оригинале.
        kills.begin_level(1, false);
        assert_eq!(kills.counters.generation, 0, "поле поколения не пишется");
        assert_eq!(
            kills
                .counters
                .count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader"),
            1,
            "счётчик не обесценен: поколение синглтона не сменилось, запись совпадает"
        );
        assert_eq!(
            kills.counters.debug_len(),
            1,
            "никакой второй записи find-or-create не дописал"
        );
    }

    /// Смена эпизода счётчики НЕ чистит: оригинал пересоздаёт пустым только ФАЙЛ `levels.dat` (`sub_5106E0`), не память (вещдок: записи трёх карт вперемешку). Память чистит только новая игра (`sub_579D10`).
    #[test]
    fn an_episode_change_keeps_the_counters() {
        let mut kills = Kills::new();
        assert_eq!(
            kills
                .counters
                .count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader"),
            0
        );
        kills.counters.on_death("street_trader", "c4", "citytrader");
        kills.begin_level(0, true);
        assert_eq!(
            kills
                .counters
                .count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader"),
            1,
            "смена эпизода не опустошает вектор: доигрывать партию — со своими убитыми"
        );
    }

    /// Ключ БЕЗ имени карты: запись, рождённая запросом расстановки на одном уровне, видна смерти и запросу на ЛЮБОМ другом: список глобальный на процесс, как вектор `0x710E80..0x710E84` оригинала {ВЕЩ} (записи `h_house`/`freezone`/`china_town` вперемешку в одной секции `levels.dat` живого прогона).
    #[test]
    fn kill_counters_are_global_across_levels() {
        let mut counters = KillCounters::default();
        // Расстановка на china_town рождает запись ...
        assert_eq!(
            counters.count(PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader"),
            0
        );
        // ... смерть того же кортежа на freezone её находит и инкрементирует ...
        assert!(counters.on_death("soldier", "c4", "citytrader"));
        // ... и запрос расстановки на h_house читает уже единицу.
        assert_eq!(
            counters.count(PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader"),
            1,
            "у ключа нет имени карты -- запись видна с любого уровня"
        );
        assert_eq!(counters.debug_len(), 1, "один кортеж -- одна запись");
    }

    /// Вход в уровень без смены эпизода счётчики НЕ трогает.
    #[test]
    fn a_level_entry_inside_one_episode_keeps_the_counters() {
        let mut kills = Kills::new();
        assert_eq!(
            kills
                .counters
                .count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader"),
            0
        );
        kills.counters.on_death("street_trader", "c4", "citytrader");
        kills.begin_level(0, false);
        assert_eq!(
            kills
                .counters
                .count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader"),
            1
        );
    }

    /// Поимённый торговец: записался: вето на своей секции, чужих не трогает. Предикат правила — [`crate::logic::trade::DeadTraders::blocks`] (kind == 1024).
    #[test]
    fn a_dead_named_trader_is_remembered_by_name() {
        let mut kills = Kills::new();
        kills.dead_traders.record_death("samlee");
        assert!(kills.dead_traders.contains("samlee"));
        assert!(
            !kills.dead_traders.contains("toru"),
            "живой торговец в списке не числится"
        );
    }

    /// Поимённый герой: предикат стороны {1, 4} (`{ДИЗ 0x579602..0x579629}`), только секция людей.
    #[test]
    fn hero_side_matches_one_and_four_and_nothing_else() {
        use crate::logic::spawn::Section;
        assert!(DeadHeroes::is_hero_side(Section::People, "none"));
        assert!(DeadHeroes::is_hero_side(Section::People, "player"));
        assert!(!DeadHeroes::is_hero_side(Section::People, "enemy"));
        assert!(!DeadHeroes::is_hero_side(Section::People, "civilian"));
        // Торговец рождается гражданским (`{ДИЗ 0x54DAE1: push 8}`): не герой; и у техники человеческой структуры нет вовсе (слот 5 отвечает 0).
        assert!(!DeadHeroes::is_hero_side(Section::Traders, ""));
        assert!(!DeadHeroes::is_hero_side(Section::Vehicles, "none"));
    }

    /// Смена эпизода НЕ чистит поимённые списки (разведка `DeadListImp1`): их чистит только `sub_579D50` новой игры.
    #[test]
    fn an_episode_change_keeps_the_named_lists() {
        let mut kills = Kills::new();
        kills.dead_traders.record_death("samlee");
        kills.dead_heroes.record_death("job");
        kills.begin_level(0, true);
        assert!(kills.dead_traders.contains("samlee"));
        assert!(kills.dead_heroes.contains("job"));
    }

    /// Новая игра чистит ВСЁ ([`Kills::reset_for_new_game`], `sub_579D10`/`sub_579D50`).
    #[test]
    fn a_new_game_empties_everything() {
        let mut kills = Kills::new();
        assert_eq!(
            kills
                .counters
                .count(PEOPLE_SPAWN_KIND, "street_trader", "c4", "citytrader"),
            0
        );
        kills.counters.on_death("street_trader", "c4", "citytrader");
        kills.dead_traders.record_death("samlee");
        kills.dead_heroes.record_death("job");

        kills.reset_for_new_game();
        assert_eq!(kills.counters.debug_len(), 0);
        assert!(kills.dead_traders.is_empty());
        assert!(kills.dead_heroes.is_empty());
    }
}
