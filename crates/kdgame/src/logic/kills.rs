//! «Кто уже убит на этой карте» — [`RespawnerDeadList`] (`dword_710E74`) и два поимённых списка
//! рядом с ним. Это состояние уровня, которое переживает уход с карты: без него убитый уличный
//! торговец воскресает при повторном заходе (дефект KDR-44).
//!
//! # RespawnerDeadList — счётчики рядовых (`sub_578FA0` / `sub_57A1A0`)
//!
//! Синглтон процесса `dword_710E74` (создаёт `sub_5792A0` при первом обращении, `[ДИЗ 0x5792B6]`
//! пишет vtable `0x694318`). Одна структура с четырьмя базами (adjustor-thunks `0x578CE0`/`0x578CE8`
//! — `sub ecx, 4/8`), из которых здесь живут две:
//!
//! * база 1 (`0x694318`): **слот 2 = OnDeath** (`sub_5796D0`, тело `sub_57A1A0`), **слот 4 =
//!   Count** (`sub_578FA0`);
//! * база 2 (`0x694330`): слот 1 = `sub_579DF0` — обёртка OnDeath с гейтом suppress;
//! * база 3 (`0x69433c`): слот 1 = `sub_579DA0` — обработчик события 4 шины сущности
//!   («уничтожить весь список и перечитать поколение», ниже).
//!
//! Список — вектор записей по 48 байт (`[ДИЗ 0x579119: add dword ptr [ebp+8], 0x30]`), начало и
//! конец — `+0x0c`/`+0x10` синглтона. Раскладка записи (индексы сняты с разбора `sub_578FA0`):
//!
//! | смещение | что |
//! |---|---|
//! | `+0x00` | kind записи: **256 — люди**, 512 — техника (`[ДИЗ 0x50E6F6]`, правило техники), **1024 — торговцы** ([`crate::logic::trade::DeadTraders::TRADERS_SPAWN_KIND`]) |
//! | `+0x04` | `people` — `sys_id` строки расстановки |
//! | `+0x10` | `zone` |
//! | `+0x1c` | `label` |
//! | `+0x28` | счётчик убитых |
//! | `+0x2c` | поколение — фаза кампании на момент создания записи |
//!
//! **Count** (`sub_578FA0`, слот 4) — find-or-create: линейный поиск записи с полным совпадением
//! `(kind, people, label, zone)` И поколением — `[ДИЗ 0x579100: cmp eax, [edx+ecx]]` (kind),
//! `[ДИЗ 0x57910F: cmp eax, [ecx+0x18]]` (`+0x2c` записи против поля поколения синглтона `+0x18`).
//! Промах ДОПИСЫВАЕТ запись: `[ДИЗ 0x579199: mov dword ptr [ebp-0x24], 0]` (счётчик = 0) и
//! `[ДИЗ 0x5791A6: mov eax, [eax+0x18]]` (поколение = текущее). Запись списка рождается ЗАПРОСОМ
//! расстановки, не смертью. Формула сложности читает счётчик именно отсюда:
//! `[ДИЗ 0x50DA6E: call dword ptr [eax+0x10]]` — слот 4 внутри `sub_50D980`.
//!
//! **OnDeath** (`sub_57A1A0`, слот 2) — поиск БЕЗ kind (сравниваются только `people`
//! `[ДИЗ 0x57A223]`, `label` `[ДИЗ 0x57A27B]`, `zone` `[ДИЗ 0x57A2D2]` и поколение
//! `[ДИЗ 0x57A324]`) и при совпадении — `[ДИЗ 0x57A35C: inc dword ptr [edx+ebx+0x28]]`. Записи при
//! отсутствии OnDeath НЕ создаёт — цикл просто исчерпывается (`0x57A360`). Отсюда два следствия,
//! оба перенесены буквально:
//!
//! * **одинаковые `(people, label, zone)` в двух строках таблицы ДЕЛЯТ один счётчик** — поиск
//!   без kind, и вычитание идёт из обеих строк;
//! * свои (отряд) не попадают в счётчики сами по себе: у приехавшего отряда записи в списке нет
//!   ([`crate::logic::squad::land`] не сажает строк таблицы), и совпадение не находится. Гейт
//!   «строка из таблицы» ниже стоит рядом для наглядности и повторяет задачу, не меняя байтов.
//!
//! **Suppress** — `sub_579DF0`: третий dword груза оповещения 3 шины менеджера
//! (`[ДИЗ 0x579DF6: cmp dword ptr [edx+8], 0]`); ноль — вызвать OnDeath, не ноль — пропустить.
//! Единственный рассыльщик оповещения 3 в корпусе (`sub_518BC0`, `[ДИЗ 0x518BF9: push 0]`) шлёт
//! ноль, поэтому порт гейт не переносит: у него любая смерть — «suppress == 0».
//!
//! **Поколение.** Оба поиска сверяют поколение записи с текущей фазой кампании — поэтому смена
//! фазы обесценивает записи без их удаления, а возврат фазы снова включает их счётчики. Текущее
//! поколение пишет `sub_579DA0` (база 3, событие 4): `[ДИЗ 0x579DCF: mov dword ptr [edi+8], esi]`
//! (конец вектора = начало — список очищен) и `[ДИЗ 0x579DDD: call dword ptr [eax+8]]` — слот 2
//! спавнера `dword_70FD74`, то есть `sub_549F30 = return dword_70FD68` — фаза кампании —
//! `[ДИЗ 0x579DE0: mov dword ptr [edi+0x10], eax]`. Разведка привязывала это событие к «входу в
//! уровень»; все семь рассыльщиков кода 4 шины сущности в корпусе — места УДАЛЕНИЯ сущностей
//! (`0x51429E`, `0x514F5E`, `0x515751`, `0x5158BF`, `0x516CFB`, `0x51F7CC`, `0x5C698D`), а
//! подписку установить не удалось. Чистка при каждом удалении сделала бы механизм
//! неработоспособным — а он работает (сам предмет KDR-44), — поэтому порт ставит эту чистку на
//! смену эпизода («новая игра/смена эпизода — пересоздание пустым», разведка), где она согласована
//! со всеми тремя фактами сразу. **[ВЫВ]**, назван вслух.
//!
//! # Два поимённых списка — `DeadListImp1`
//!
//! Отдельные синглтоны (`dword_710E94` — торговцы, `sub_579300`), хранящие `std::set<std::string>`
//! имён:
//!
//! * **торговцы** — при смерти `sub_579670`: фильтр «слот 6 сущности ≠ 0» (`[ДИЗ 0x579681:
//!   call [eax+0x18]; test eax,eax]` — торговые данные) → имя вставляется (`0x435B70`);
//!   правило расстановки `sub_50E6C0`: kind записи == 1024 и имя в множестве → ноль тел;
//! * **герои** — при смерти `sub_5795E0`: фильтр «слот 5 сущности ≠ 0» (`[ДИЗ 0x5795F2]` —
//!   человеческая структура) и сторона `[identity+0x1a8]` (424 байта) ∈ {1, 4, 5} — ТРИ сравнения
//!   ОДНОГО поля (`[ДИЗ 0x579602/0x579612/0x579622]`). ⚠️ Это исправляет отчёт разведки, где 1/4
//!   читались как `identity+424`, а 5 — как отдельное «identity[106]»: по байтам все три литерала
//!   стоят на `+0x1a8`. `1` — сторона без имени ([`TEAM_CREATED`]), `4` — игрок; `5` ни одной
//!   стороной реестра не является (`sub_561A90` печатает имена только у 1/2/4/8) и на шипнутых
//!   данных недостижимо — литерал назван и сохранён в доке, ветки у порта нет.
//!
//! Поимённые списки чистит ТОЛЬКО новая игра: `sub_579D50` отвечает на своё оповещение чисткой
//! множества при пустом списке аргумента (`[ДИЗ 0x579D59: cmp eax, [edx+8]]` — entryBegin ==
//! entryEnd). Смена эпизода их НЕ чистит.
//!
//! # Файловая часть — вне объёма
//!
//! У оригинала всё это состояние пишется в `saves\levels.dat` (per-level секции
//! `level_all_dead_list` / `level_traders_dead_list`); порт файла состояния ещё не имеет, поэтому
//! в ключ счётчика добавлено ИМЯ УРОВНЯ — оно держит записи разных карт от смешивания ровно так,
//! как секции `levels.dat` у оригинала. **Решение порта**, названо вслух; когда появится файл
//! состояния, добавка уйдёт вместе с ним.
//!
//! Разведка: `docs/audit/recon-respawn-difficulty.md`, `docs/backlog.md` §R4c; сверка байтов —
//! сессия KDR-44 (2026-09-02, `tools/pe_disasm.py` по `~/.cache/kdr-recon/kdgame/bin/kdgame.exe`).

use serde::{Deserialize, Serialize};

use super::trade::DeadTraders;
use std::cell::RefCell;
use std::collections::BTreeSet;

/// kind записи расстановки «люди» — `[ДИЗ 0x50C4C0:127]` (`sub_50BC40(rule, 256, 4)`), маска
/// `DoNotSpawnTeammateRule` и kind-столбец счётчиков.
pub const PEOPLE_SPAWN_KIND: i32 = 256;
/// kind записи расстановки «техника» — `[ДИЗ 0x50E6F6: cmp dword ptr [edx], 0x200]`, маска
/// `DoNotSpawnKilledVehiclesRule`. Счётчики такой записью НЕ ведутся (OnDeath их не пишет), и
/// killed техники в формуле всегда ноль.
pub const VEHICLES_SPAWN_KIND: i32 = 512;
/// kind записи расстановки «торговцы» — `sub_54D270` (`v57 = 1024`).
pub const TRADERS_SPAWN_KIND: i32 = crate::logic::trade::DeadTraders::TRADERS_SPAWN_KIND;

/// kind записи расстановки секции `section` — то, что `sub_54C000`/`sub_54E3B0`/`sub_54D270`
/// кладут в `+0` записи и что сравнивает `Count` (`[ДИЗ 0x579100]`).
#[must_use]
pub fn spawn_kind_of(section: crate::logic::spawn::Section) -> i32 {
    use crate::logic::spawn::Section;
    match section {
        Section::People => PEOPLE_SPAWN_KIND,
        Section::Vehicles => VEHICLES_SPAWN_KIND,
        Section::Traders => TRADERS_SPAWN_KIND,
    }
}

/// Одна запись списка — 48 байт оригинала (см. раскладку в доке модуля) плюс имя уровня, добавка
/// порта вместо per-level секций `saves\levels.dat`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CounterRecord {
    kind: i32,
    people: String,
    label: String,
    zone: String,
    level: String,
    counter: u32,
    generation: i32,
}

/// Вектор записей счётчиков ≙ `+0x0c..+0x10` синглтона `dword_710E74`. Линейный поиск — как у
/// оригинала: записей по числу строк таблицы текущего поколения, а не по всему корпусу.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KillCounters {
    records: Vec<CounterRecord>,
}

impl KillCounters {
    /// ≙ `sub_578FA0`, слот 4 Count: find-or-create. Возвращает счётчик записи, совпавшей по
    /// `(kind, people, label, zone)` И поколению; при промахе дописывает запись со счётчиком 0 —
    /// `[ДИЗ 0x579199]`. Зовёт формула сложности на КАЖДОЙ строке уровневой загрузки.
    pub fn count(
        &mut self,
        level: &str,
        kind: i32,
        people: &str,
        label: &str,
        zone: &str,
        generation: i32,
    ) -> u32 {
        let found = self.records.iter_mut().find(|record| {
            record.kind == kind
                && record.people == people
                && record.label == label
                && record.zone == zone
                && record.level == level
                && record.generation == generation
        });
        if let Some(record) = found {
            return record.counter;
        }
        self.records.push(CounterRecord {
            kind,
            people: people.to_owned(),
            label: label.to_owned(),
            zone: zone.to_owned(),
            level: level.to_owned(),
            counter: 0,
            generation,
        });
        0
    }

    /// ≙ `sub_57A1A0`, слот 2 OnDeath: инкремент при совпадении `(people, label, zone)`,
    /// уровня и поколения. Kind НЕ сравнивается (`[ДИЗ 0x57A223..0x57A327]` — все три строки),
    /// поэтому две строки с одинаковым ключом делят один счётчик. Записи при отсутствии НЕ
    /// создаёт — у оригинала цикл просто исчерпывается. Возвращает, нашлась ли запись: `false`
    /// значит «смерть не посчитана» — у живого прогона это первый признак разорванного звена
    /// (запись рождается только запросом расстановки, см. [`Self::count`]).
    pub fn on_death(
        &mut self,
        level: &str,
        people: &str,
        label: &str,
        zone: &str,
        generation: i32,
    ) -> bool {
        let found = self.records.iter_mut().find(|record| {
            record.people == people
                && record.label == label
                && record.zone == zone
                && record.level == level
                && record.generation == generation
        });
        match found {
            Some(record) => {
                record.counter += 1;
                true
            }
            None => false,
        }
    }

    /// Сколько записей сейчас в списке — тестовый шов.
    #[doc(hidden)]
    #[must_use]
    pub fn debug_len(&self) -> usize {
        self.records.len()
    }
}

/// Имена героев, убитых в этой партии, — `DeadListImp1<IsHero>` (`sub_5795E0`). У оригинала это
/// второй `std::set<std::string>`; своего синглтона-адреса разведка не назвала, поведению это не
/// мешает — читается список только правилом расстановки с маской 256.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadHeroes {
    names: BTreeSet<String>,
}

impl DeadHeroes {
    /// ≙ `sub_5795E0`: сторона жертвы ∈ {1, 4, 5} (`[ДИЗ 0x579602..0x579629]`) — имя в множество.
    /// Литерал `5` стороны реестра не имеет и на шипнутых данных недостижим; 1 =
    /// [`crate::logic::registry::TEAM_CREATED`] («none» колонки `team`), 4 = игрок.
    pub fn record_death(&mut self, name: &str) {
        self.names.insert(name.to_owned());
    }

    /// ≙ слот 4 списка, `Contains`: так ли это имя.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    /// Сторона тела — геройская? Предикат из доки [`DeadHeroes`], применяемый к КОЛОНКЕ `team`
    /// тела ([`crate::logic::spawn_runtime::team_byte_for`]). Литерал `5` — назван в доке,
    /// ветки не имеет.
    #[must_use]
    pub fn is_hero_side(section: crate::logic::spawn::Section, team: &str) -> bool {
        use crate::logic::spawn_runtime::team_byte_for;
        section == crate::logic::spawn::Section::People
            && matches!(team_byte_for(section, team), 1 | 4)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.names.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// Весь синглтон разом: счётчики рядовых и оба поимённых списка. Так его держит процесс —
/// [`KILLS`], thread-local по тем же причинам, что и у [`crate::logic::campaign`]: логика игры
/// идёт на одном потоке, а каждому тесту достаётся своё чистое состояние.
/// ⭐ KDR-147 P9 волна 2: serde — синглтон целиком ЕСТЬ кусок сейва (`logic_bureau` +
/// `level_*_dead_list`, проект `2026-09-20-saves-design.md` §1.1/§2.2): тип уже плоский,
/// отдельное зеркальное `Save*` породило бы только дрейф.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kills {
    /// ≙ `RespawnerDeadList` (`dword_710E74`): счётчики рядовых.
    pub counters: KillCounters,
    /// ≙ `DeadListImp1<IsTrader>` (`dword_710E94`, `sub_579670`): имена убитых торговцев.
    /// Хранилище — [`crate::logic::trade::DeadTraders`], у порта оно уже было типом.
    pub dead_traders: DeadTraders,
    /// ≙ `DeadListImp1<IsHero>` (`sub_5795E0`): имена убитых героев.
    pub dead_heroes: DeadHeroes,
}

impl Kills {
    /// Пустое состояние новой игры — никто не убит, счётчиков нет.
    #[must_use]
    pub fn new() -> Kills {
        Kills::default()
    }

    /// ≙ `sub_579DA0` (событие 4): перечитать поколение из фазы кампании; при смене эпизода —
    /// «пересоздание пустым» (разведка; см. док модуля о триггере). Поимённые списки эта чистка
    /// НЕ трогает — `sub_579D50` отвечает только за новую игру.
    pub fn begin_level(&mut self, _phase: i32, episode_changed: bool) {
        if episode_changed {
            self.counters = KillCounters::default();
        }
    }

    /// ≙ `sub_579D50` на новой игре: счётчики и ОБА поимённых списка пусты
    /// (`[ДИЗ 0x579D59: cmp eax, [edx+8]]` — чистка при пустом списке аргумента).
    pub fn reset_for_new_game(&mut self) {
        self.counters = KillCounters::default();
        self.dead_traders = DeadTraders::new();
        self.dead_heroes = DeadHeroes::default();
    }
}

thread_local! {
    static KILLS: RefCell<Option<Kills>> = const { RefCell::new(None) };
}

/// Do something with the kills singleton, starting an empty one first if nobody has.
///
/// # Panics
/// If called re-entrantly (a closure that calls `with` again). Nothing does.
pub fn with<R>(body: impl FnOnce(&mut Kills) -> R) -> R {
    KILLS.with(|cell| {
        let mut slot = cell.borrow_mut();
        body(slot.get_or_insert_with(Kills::new))
    })
}

/// Запущен ли синглтон в этом процессе/потоке — шов дисковой памяти
/// [`crate::logic::levels_dat`]: файл применяется, только пока состояние не тронуто.
#[doc(hidden)]
#[must_use]
pub fn is_started() -> bool {
    KILLS.with(|cell| cell.borrow().is_some())
}

/// Полный сброс — новая игра и шов тестов.
pub fn reset_for_tests() {
    KILLS.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: &str = "china_town";

    /// Count при промахе ДОПИСЫВАЕТ запись со счётчиком 0: `[ДИЗ 0x579199]`.
    #[test]
    fn count_creates_a_zero_entry_on_a_miss() {
        let mut counters = KillCounters::default();
        assert_eq!(
            counters.count(LEVEL, PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader", 0),
            0
        );
        assert_eq!(counters.debug_len(), 1, "the miss appended a record");
        // Повторный запрос находит ту же запись, а не плодит новую.
        assert_eq!(
            counters.count(LEVEL, PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader", 0),
            0
        );
        assert_eq!(counters.debug_len(), 1);
    }

    /// OnDeath при отсутствии записи НЕ создаёт её: `[ДИЗ 0x57A360]` — цикл исчерпан, выхода нет.
    #[test]
    fn on_death_creates_nothing_on_a_miss() {
        let mut counters = KillCounters::default();
        counters.on_death(LEVEL, "soldier", "c4", "citytrader", 0);
        assert_eq!(counters.debug_len(), 0, "OnDeath must not create records");
        // ...а созданная позже Count-ом запись начинается с нуля, не с инкремента.
        assert_eq!(
            counters.count(LEVEL, PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader", 0),
            0
        );
    }

    /// Убит один из двух `street_trader` — счётчик стал 1 и вычитается формулой.
    #[test]
    fn a_death_is_counted_against_the_record() {
        let mut counters = KillCounters::default();
        assert_eq!(
            counters.count(
                LEVEL,
                PEOPLE_SPAWN_KIND,
                "street_trader",
                "c4",
                "citytrader",
                0
            ),
            0
        );
        counters.on_death(LEVEL, "street_trader", "c4", "citytrader", 0);
        assert_eq!(
            counters.count(
                LEVEL,
                PEOPLE_SPAWN_KIND,
                "street_trader",
                "c4",
                "citytrader",
                0
            ),
            1
        );
    }

    /// Две строки с одинаковыми `(people, label, zone)` ДЕЛЯТ один счётчик: OnDeath ищет БЕЗ kind
    /// (`[ДИЗ 0x57A223..0x57A327]` — только три строки и поколение).
    #[test]
    fn two_rows_with_one_key_share_one_counter() {
        let mut counters = KillCounters::default();
        // soldier живёт в двух строках (разные фазы — здесь обе с фазой 0).
        assert_eq!(
            counters.count(LEVEL, PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader", 0),
            0
        );
        counters.on_death(LEVEL, "soldier", "c4", "citytrader", 0);
        // Записи одна (первый count её создал), счётчик общий и виден обоим запросам.
        assert_eq!(counters.debug_len(), 1);
        assert_eq!(
            counters.count(LEVEL, PEOPLE_SPAWN_KIND, "soldier", "c4", "citytrader", 0),
            1
        );
    }

    /// Другая строка с другим ключом — ДРУГОЙ счётчик.
    #[test]
    fn another_key_keeps_its_own_counter() {
        let mut counters = KillCounters::default();
        counters.count(
            LEVEL,
            PEOPLE_SPAWN_KIND,
            "street_trader",
            "c4",
            "citytrader",
            0,
        );
        counters.on_death(LEVEL, "prostitute", "c4", "postitute", 0);
        assert_eq!(
            counters.count(
                LEVEL,
                PEOPLE_SPAWN_KIND,
                "street_trader",
                "c4",
                "citytrader",
                0
            ),
            0
        );
    }

    /// Смена фазы обесценивает записи СРАВНЕНИЕМ поколений, без удаления; возврат фазы снова
    /// включает счётчик — «вернуть фазу назад — счётчики снова считаются».
    #[test]
    fn a_phase_change_devalues_records_and_a_return_restores_them() {
        let mut counters = KillCounters::default();
        counters.count(
            LEVEL,
            PEOPLE_SPAWN_KIND,
            "street_trader",
            "c4",
            "citytrader",
            0,
        );
        counters.on_death(LEVEL, "street_trader", "c4", "citytrader", 0);
        // Фаза ушла вперёд: запись с поколением 0 больше не совпадает — счётчик 0, и запись
        // ДОПИСЫВАЕТСЯ новая (поколение 1), как в find-or-create.
        assert_eq!(
            counters.count(
                LEVEL,
                PEOPLE_SPAWN_KIND,
                "street_trader",
                "c4",
                "citytrader",
                1
            ),
            0
        );
        assert_eq!(
            counters.debug_len(),
            2,
            "the new generation got its own record"
        );
        // Фаза вернулась: старая запись снова совпадает.
        assert_eq!(
            counters.count(
                LEVEL,
                PEOPLE_SPAWN_KIND,
                "street_trader",
                "c4",
                "citytrader",
                0
            ),
            1
        );
    }

    /// Смена эпизода — «пересоздание пустым» ([`Kills::begin_level`]).
    #[test]
    fn an_episode_change_empties_the_counters() {
        let mut kills = Kills::new();
        kills.counters.count(
            LEVEL,
            PEOPLE_SPAWN_KIND,
            "street_trader",
            "c4",
            "citytrader",
            0,
        );
        kills
            .counters
            .on_death(LEVEL, "street_trader", "c4", "citytrader", 0);
        kills.begin_level(0, true);
        assert_eq!(
            kills.counters.count(
                LEVEL,
                PEOPLE_SPAWN_KIND,
                "street_trader",
                "c4",
                "citytrader",
                0
            ),
            0
        );
    }

    /// Вход в уровень без смены эпизода счётчики НЕ трогает.
    #[test]
    fn a_level_entry_inside_one_episode_keeps_the_counters() {
        let mut kills = Kills::new();
        kills.counters.count(
            LEVEL,
            PEOPLE_SPAWN_KIND,
            "street_trader",
            "c4",
            "citytrader",
            0,
        );
        kills
            .counters
            .on_death(LEVEL, "street_trader", "c4", "citytrader", 0);
        kills.begin_level(0, false);
        assert_eq!(
            kills.counters.count(
                LEVEL,
                PEOPLE_SPAWN_KIND,
                "street_trader",
                "c4",
                "citytrader",
                0
            ),
            1
        );
    }

    /// Поимённый торговец: записался — вето на своей секции, чужих не трогает. Предикат правила —
    /// [`crate::logic::trade::DeadTraders::blocks`] (kind == 1024).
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

    /// Поимённый герой: предикат стороны {1, 4} (`[ДИЗ 0x579602..0x579629]`), только секция людей.
    #[test]
    fn hero_side_matches_one_and_four_and_nothing_else() {
        use crate::logic::spawn::Section;
        assert!(DeadHeroes::is_hero_side(Section::People, "none"));
        assert!(DeadHeroes::is_hero_side(Section::People, "player"));
        assert!(!DeadHeroes::is_hero_side(Section::People, "enemy"));
        assert!(!DeadHeroes::is_hero_side(Section::People, "civilian"));
        // Торговец рождается гражданским (`[ДИЗ 0x54DAE1: push 8]`) — не герой,
        // и у техники человеческой структуры нет вовсе (слот 5 отвечает 0).
        assert!(!DeadHeroes::is_hero_side(Section::Traders, ""));
        assert!(!DeadHeroes::is_hero_side(Section::Vehicles, "none"));
    }

    /// Смена эпизода НЕ чистит поимённые списки — разведка `DeadListImp1`: их чистит только
    /// `sub_579D50` новой игры.
    #[test]
    fn an_episode_change_keeps_the_named_lists() {
        let mut kills = Kills::new();
        kills.dead_traders.record_death("samlee");
        kills.dead_heroes.record_death("job");
        kills.begin_level(0, true);
        assert!(kills.dead_traders.contains("samlee"));
        assert!(kills.dead_heroes.contains("job"));
    }

    /// Новая игра чистит ВСЁ ([`Kills::reset_for_new_game`], `sub_579D50`).
    #[test]
    fn a_new_game_empties_everything() {
        let mut kills = Kills::new();
        kills.counters.count(
            LEVEL,
            PEOPLE_SPAWN_KIND,
            "street_trader",
            "c4",
            "citytrader",
            0,
        );
        kills
            .counters
            .on_death(LEVEL, "street_trader", "c4", "citytrader", 0);
        kills.dead_traders.record_death("samlee");
        kills.dead_heroes.record_death("job");

        kills.reset_for_new_game();
        assert_eq!(kills.counters.debug_len(), 0);
        assert!(kills.dead_traders.is_empty());
        assert!(kills.dead_heroes.is_empty());
    }
}
