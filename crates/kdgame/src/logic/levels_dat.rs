//! Дисковая половина `saves\levels.dat` — состояние карт между заходами, волна 4 (2026-09-22).
//!
//! # Оригинал
//!
//! `<профиль>\saves\levels.dat`, секция на имя карты, четыре именованных куска; пишется при
//! уходе с карты (событие 0 спавнера), читается при входе (событие 1), пересоздаётся пустым на
//! новой игре и смене эпизода (`sub_5106E0`). Разбор —
//! `docs/audit/recon-revisit-phase-and-one-shot-triggers.md` §2.1–2.3 и
//! [`crate::logic::door_memory`] (там же раскладка куска `level_objects_data`).
//!
//! # Порт — минимум, «как у сейва»
//!
//! Внутри процесса память карт и так живёт в синглтонах [`crate::logic::kills`] и
//! [`crate::logic::door_memory`] (thread-local на весь запуск), и переходы между картами её
//! не трогают — приёмка `a_killed_lor_does_not_resurrect_on_freezone` держит это. Файл
//! добавляет недостающее: след последнего ухода с карты остаётся НА ДИСКЕ, и жизненный цикл
//! повторяет оригинал:
//!
//! * **запись** — [`write_on_leave`] при уходе с карты: оба события ухода порта
//!   ([`GameScene::arrive_through_exit`] — выход через зону, [`GameScene::arrive_at_named_level`]
//!   — скриптовый `level(X)`) снимают синглтоны целиком и пишут один файл;
//! * **чтение** — [`restore_if_fresh`] при входе на уровень, до расстановки: файл применяется
//!   только к НЕТРОНУТЫМ синглтонам свежего процесса ([`crate::logic::kills::is_started`] /
//!   [`crate::logic::door_memory::is_started`] / [`crate::logic::destroyed_memory::is_started`]);
//!   живое состояние не перезаписывается никогда.
//!   Поэтому для игрока чтение сегодня почти всегда холостое (первый уровень новой игры всё
//!   равно стирает стёркой новой игры, а лоад из сейва приносит свои куски мимо файла) — это
//!   честно названо: полная реализация `levels.dat` не ставилась, поставлен минимум;
//! * **стирание** — [`erase`] на новой игре и смене эпизода (`sub_5106E0`), вызывается из
//!   загрузки уровня рядом с [`crate::logic::door_memory::begin_level`].
//!
//! ⭐⭐ §A6 аудита 2026-09-28 (формат v3): третий кусок — `destroyed`, разрушенные объекты
//! ПО КАРТАМ ([`crate::logic::destroyed_memory`]): квестовый `destruct(depot01a)` больше не
//! «залечивается» возвратом на карту — ни внутри процесса (память), ни после перезапуска
//! (файл); применяет вход на карту [`GameScene::restore_destroyed_objects`].
//!
//! # Включение
//!
//! Файловая половина включается ЯВНО — [`enable`] из шелла (`shell::app`, реальный каталог
//! `saves`). По умолчанию она выключена: тесты грузят живые карты из корпуса игры и не имеют
//! права трогать файлы рядом с ним. Формат — порт-сторона отступления R-2 проекта сейвов
//! (`2026-09-20-saves-design.md`): bincode+serde, свой magic `KRLEVELS`, один файл
//! `saves/levels.dat`. Любой отказ (нет файла, чужой magic, чужая версия) — строка в stderr,
//! игра не падает: файл — память, а не несущая.

use crate::logic::door_memory::Memory as DoorMemory;
use crate::logic::kills::Kills;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// Сигнатура файла: `b"KRLEVELS"` — порт-формат, оригинальный `levels.dat` не байт-совместим
/// (у оригинала это секционный контейнер `sub_50EC10`).
pub const LEVELS_DAT_MAGIC: [u8; 8] = *b"KRLEVELS";

/// Версия формата. Состав меняется — поднимай, старый файл читается отказом и выбрасывается.
/// ⭐ 2 (2026-09-24, спека map-state-parity): счётчики убитых потеряли имя уровня в ключе
/// (список глобальный на процесс **[ВЕЩ]**), а память дверей сжалась до множества
/// «уже употреблено» без деления по картам.
/// ⭐ 3 (2026-09-28, §A6 аудита): третий кусок — `destroyed`, разрушенные объекты по
/// картам (≙ секция на имя карты оригинала, восстановление — класс `sub_436BF0`).
pub const LEVELS_DAT_FORMAT_VERSION: u32 = 3;

/// Тело файла: все куски состояния карт одним снимком.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelsDat {
    pub magic: [u8; 8],
    pub format_version: u32,
    /// `level_all_dead_list`/`level_traders_dead_list`/`level_heroes_dead_list` — синглтон
    /// [`Kills`] целиком (ключ счётчиков — `(kind, people, label, zone)`, без имени карты).
    pub kills: Kills,
    /// `level_objects_data` — глобальное множество употреблённых имён
    /// ([`crate::logic::door_memory`]).
    pub doors: DoorMemory,
    /// ⭐⭐ §A6 (формат v3): разрушенные объекты ПО КАРТАМ
    /// ([`crate::logic::destroyed_memory`]) — квестовый `destruct(depot01a)` переживает
    /// уход с карты и перезапуск, как секции `levels.dat` оригинала.
    pub destroyed: crate::logic::destroyed_memory::Memory,
}

thread_local! {
    /// Каталог `saves`, заданный шеллом; `None` — файловая половина выключена (тесты).
    static SAVES_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Включить файловую половину: файл `<каталог>/levels.dat`. Зовёт шелл один раз на запуск
/// с реальным каталогом `saves` (≙ `0x477610`); повторный вызов перезадает каталог.
pub fn enable(saves_dir: PathBuf) {
    SAVES_DIR.with(|cell| *cell.borrow_mut() = Some(saves_dir));
}

/// Выключить файловую половину — шов тестов.
pub fn disable() {
    SAVES_DIR.with(|cell| *cell.borrow_mut() = None);
}

fn saves_dir() -> Option<PathBuf> {
    SAVES_DIR.with(|cell| cell.borrow().clone())
}

/// Путь файла: `<каталог saves>/levels.dat` — имя оригинального файла.
#[must_use]
pub fn levels_dat_path(saves_dir: &Path) -> PathBuf {
    saves_dir.join("levels.dat")
}

/// Снять оба синглтона и записать файл. Вызывается при уходе с карты; при выключенной
/// половине (тесты) — тихий no-op. Ошибка — строка в stderr: файл не несущая, а худшее,
/// что теряется, — память карт после перезапуска.
pub fn write_on_leave() {
    let Some(saves_dir) = saves_dir() else {
        return;
    };
    let data = LevelsDat {
        magic: LEVELS_DAT_MAGIC,
        format_version: LEVELS_DAT_FORMAT_VERSION,
        kills: crate::logic::kills::with(|kills| kills.clone()),
        doors: crate::logic::door_memory::with(|memory| memory.clone()),
        destroyed: crate::logic::destroyed_memory::with(|memory| memory.clone()),
    };
    let bytes = match bincode::serialize(&data) {
        Ok(bytes) => bytes,
        // Живые плоские типы не падают в bincode; ветка — для честности `Result`.
        Err(error) => {
            eprintln!("kdr levels.dat: serialize failed: {error}");
            return;
        }
    };
    let path = levels_dat_path(&saves_dir);
    if let Some(parent) = path.parent() {
        if let Err(error) = std::fs::create_dir_all(parent) {
            eprintln!(
                "kdr levels.dat: cannot create {}: {error}",
                parent.display()
            );
            return;
        }
    }
    match std::fs::write(&path, bytes) {
        Ok(()) => eprintln!(
            "kdr levels.dat: written on level leave ({})",
            path.display()
        ),
        Err(error) => eprintln!("kdr levels.dat: write failed ({}): {error}", path.display()),
    }
}

/// Прочитать файл и применить его к синглтонам, ЕСЛИ они ещё не тронуты этим процессом.
/// Перезапись живого состояния не бывает никогда: файл — снимок прошлого ухода, живые
/// синглтоны всегда свежее. Вызывается при входе на уровень; выключенная половина — no-op.
pub fn restore_if_fresh() {
    let Some(saves_dir) = saves_dir() else {
        return;
    };
    if crate::logic::kills::is_started()
        || crate::logic::door_memory::is_started()
        || crate::logic::destroyed_memory::is_started()
    {
        return;
    }
    let bytes = match std::fs::read(levels_dat_path(&saves_dir)) {
        Ok(bytes) => bytes,
        // Нет файла — штатный случай свежей установки: тишина, не шумим на каждый вход.
        Err(_) => return,
    };
    let data: LevelsDat = match bincode::deserialize(&bytes) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("kdr levels.dat: unreadable, ignored: {error}");
            return;
        }
    };
    if data.magic != LEVELS_DAT_MAGIC || data.format_version != LEVELS_DAT_FORMAT_VERSION {
        eprintln!(
            "kdr levels.dat: wrong magic/version, ignored (found version {})",
            data.format_version
        );
        return;
    }
    let records = data.kills.counters.debug_len();
    let used = data.doors.used.len();
    let smashed: usize = data
        .destroyed
        .destroyed
        .values()
        .map(std::collections::BTreeSet::len)
        .sum();
    let kills = data.kills;
    let doors = data.doors;
    let destroyed = data.destroyed;
    crate::logic::kills::with(|live| *live = kills);
    crate::logic::door_memory::with(|live| *live = doors);
    crate::logic::destroyed_memory::with(|live| *live = destroyed);
    eprintln!(
        "kdr levels.dat: restored on level entry -- {records} kill counter record(s), \
         {used} used object(s), {smashed} destroyed object(s)"
    );
}

/// ≙ `sub_5106E0`: новая игра / смена эпизода пересоздаёт `levels.dat` пустым. У порта
/// «пустой» = файла нет; сами синглтоны чистит та же ветка загрузки
/// ([`crate::logic::kills::Kills::begin_level`] / [`crate::logic::door_memory::begin_level`]).
pub fn erase() {
    let Some(saves_dir) = saves_dir() else {
        return;
    };
    match std::fs::remove_file(levels_dat_path(&saves_dir)) {
        Ok(()) => eprintln!("kdr levels.dat: erased (new game / episode change)"),
        // Нет файла — не ошибка, а цель.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => eprintln!("kdr levels.dat: erase failed: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kdr-levels-dat-{tag}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("saves")).expect("scratch saves dir");
        dir.join("saves")
    }

    /// Запись на уходе, восстановление в «свежем процессе», стирание — полный цикл оригинала.
    #[test]
    fn write_restore_erase_round_trip() {
        crate::logic::kills::reset_for_tests();
        crate::logic::door_memory::reset_for_tests();
        crate::logic::destroyed_memory::reset_for_tests();
        disable();
        let saves_dir = scratch_dir("round-trip");
        enable(saves_dir.clone());

        // Наполняем память и пишем «уход с карты».
        crate::logic::kills::with(|kills| {
            kills.counters.count(256, "lor", "s_a", "lor");
            kills.counters.on_death("lor", "s_a", "lor");
        });
        crate::logic::door_memory::record_used("door05");
        crate::logic::destroyed_memory::record_destroyed("freezone", "depot01a");
        crate::logic::destroyed_memory::record_destroyed("h_house", "cartonbox_02");
        write_on_leave();
        assert!(levels_dat_path(&saves_dir).is_file());

        // Свежий процесс: синглтоны нетронуты — файл восстанавливает все куски.
        crate::logic::kills::reset_for_tests();
        crate::logic::door_memory::reset_for_tests();
        crate::logic::destroyed_memory::reset_for_tests();
        restore_if_fresh();
        let killed =
            crate::logic::kills::with(|kills| kills.counters.count(256, "lor", "s_a", "lor"));
        assert_eq!(killed, 1, "счётчик Лора пережил перезапуск");
        assert!(
            crate::logic::door_memory::was_used("door05"),
            "мемо употребления пережило перезапуск"
        );
        assert!(
            crate::logic::destroyed_memory::was_destroyed("freezone", "depot01a")
                && crate::logic::destroyed_memory::was_destroyed("h_house", "cartonbox_02"),
            "разрушения пережили перезапуск, ПО КАРТАМ (§A6)"
        );
        assert!(
            !crate::logic::destroyed_memory::was_destroyed("china_town", "cartonbox_02"),
            "чужая карта не задета: имя повторяется, карты раздельны"
        );

        // Тронутые синглтоны файл НЕ перезаписывают: живое множество (уже с door_1)
        // остаётся при себе — чтение «свежего процесса» не выполняется вовсе.
        crate::logic::door_memory::record_used("door_1");
        restore_if_fresh();
        assert!(
            crate::logic::door_memory::was_used("door05")
                && crate::logic::door_memory::was_used("door_1"),
            "живая память не перезаписывается файлом: обе записи целы"
        );

        // Стирание: файла нет, повторное стирание молчит.
        erase();
        assert!(!levels_dat_path(&saves_dir).exists(), "файл стёрт");
        erase();

        let _ = std::fs::remove_dir_all(saves_dir.parent().expect("scratch root"));
        disable();
        crate::logic::kills::reset_for_tests();
        crate::logic::door_memory::reset_for_tests();
        crate::logic::destroyed_memory::reset_for_tests();
    }

    /// Чужой файл (мусор вместо структуры) читается отказом и выбрасывается, синглтоны
    /// остаются нетронутыми-но-стартовавшими; отсутствующий файл — тишина.
    #[test]
    fn a_foreign_or_missing_file_is_ignored() {
        crate::logic::kills::reset_for_tests();
        crate::logic::door_memory::reset_for_tests();
        let saves_dir = scratch_dir("foreign");
        enable(saves_dir.clone());
        restore_if_fresh(); // файла нет — ничего не случилось
        std::fs::write(levels_dat_path(&saves_dir), b"garbage bytes").expect("scratch write");
        restore_if_fresh(); // мусор — отказ, не паника, синглтоны не тронуты содержимым файла
        let _ = std::fs::remove_dir_all(saves_dir.parent().expect("scratch root"));
        disable();
        crate::logic::kills::reset_for_tests();
        crate::logic::door_memory::reset_for_tests();
    }
}
