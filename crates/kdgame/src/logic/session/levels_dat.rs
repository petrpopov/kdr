//! Дисковая половина `saves\levels.dat`: состояние карт между заходами.
//!
//! # Оригинал
//!
//! `<профиль>\saves\levels.dat`: секция на имя карты, четыре именованных куска; пишется при уходе
//! (событие 0 спавнера), читается при входе (событие 1), пересоздаётся пустым на новой игре и смене
//! эпизода (`sub_5106E0`). Разбор: `docs/audit/recon-revisit-phase-and-one-shot-triggers.md`
//! §2.1–2.3 и [`crate::logic::door_memory`] (куск `level_objects_data`).
//!
//! # Порт: минимум, «как у сейва»
//!
//! В процессе память карт живёт в [`crate::logic::kills`] и [`crate::logic::door_memory`]
//! (thread-local на запуск), переходы её не трогают
//! (`a_killed_lor_does_not_resurrect_on_freezone`). Файл добавляет след последнего ухода НА ДИСКЕ:
//!
//! * **запись**: [`write_on_leave`] при уходе (`GameScene::arrive_through_exit` — выход через
//!   зону, `GameScene::arrive_at_named_level` — `level(X)`): синглтоны целиком в один файл;
//! * **чтение**: [`restore_if_fresh`] при входе, до расстановки, только в НЕТРОНУТЫЕ синглтоны
//!   свежего процесса ([`crate::logic::kills::is_started`] /
//!   [`crate::logic::door_memory::is_started`] / [`crate::logic::destroyed_memory::is_started`]);
//!   живое не перезаписывается. Поэтому чтение почти всегда холостое (новая игра стирает, лоад из
//!   сейва приносит свои куски); полная реализация не ставилась;
//! * **стирание**: [`erase`] на новой игре и смене эпизода (`sub_5106E0`), из загрузки уровня рядом
//!   с [`crate::logic::door_memory::begin_level`].
//!
//! Формат v3: третий кусок `destroyed` (по КАРТАМ, [`crate::logic::destroyed_memory`]): квестовый
//! `destruct(depot01a)` не «залечивается» возвратом ни в процессе, ни после перезапуска; применяет
//! `GameScene::restore_destroyed_objects`.
//!
//! # Включение
//!
//! ЯВНО: [`enable`] из шелла (`shell::app`, каталог `saves`); по умолчанию выключено (тесты грузят
//! карты корпуса и не вправе трогать файлы рядом). Формат — порт-сторона R-2 проекта сейвов
//! (`2026-09-20-saves-design.md`): JSON, как у слотов сейва (`format = "kdr-levels"` + версия), один файл.
//! Любой отказ (нет файла, чужой формат/версия, прежний двоичный файл версий 1–4) — строка в stderr: файл — память, не несущая.

use crate::logic::door_memory::Memory as DoorMemory;
use crate::logic::kills::Kills;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// Метка формата в поле `format`: порт-формат, оригинальный `levels.dat` не байт-совместим (у оригинала секционный контейнер `sub_50EC10`).
pub const LEVELS_DAT_FORMAT: &str = "kdr-levels";

/// Версия формата. Состав меняется — поднимай: старый файл читается отказом и выбрасывается.
/// 2 (2026-09-24, спека map-state-parity): счётчики убитых потеряли имя уровня в ключе (список глобальный на процесс **{ВЕЩ}**), а память дверей сжалась до множества «уже употреблено» без деления по картам.
/// 3 (2026-09-28, §A6 аудита): третий кусок `destroyed`, разрушенные объекты по картам (≙ секция на имя карты оригинала, восстановление — класс `sub_436BF0`).
/// 4 (2026-10-13): память дверей несёт поля доремастера 1.8 (`scripted`, `kept_open`).
/// 5 (2026-10-26): JSON вместо bincode, метка `format` вместо magic; состав тот же.
pub const LEVELS_DAT_FORMAT_VERSION: u32 = 5;

/// Тело файла: все куски состояния карт одним снимком.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelsDat {
    pub format: String,
    pub format_version: u32,
    /// `level_all_dead_list`/`level_traders_dead_list`/`level_heroes_dead_list`: синглтон [`Kills`] целиком (ключ счётчиков `(kind, people, label, zone)`, без имени карты).
    pub kills: Kills,
    /// `level_objects_data`: глобальное множество употреблённых имён ([`crate::logic::door_memory`]).
    pub doors: DoorMemory,
    /// §A6 (формат v3): разрушенные объекты ПО КАРТАМ ([`crate::logic::destroyed_memory`]): квестовый `destruct(depot01a)` переживает уход с карты и перезапуск, как секции `levels.dat` оригинала.
    pub destroyed: crate::logic::destroyed_memory::Memory,
}

thread_local! {
    /// Каталог `saves`, заданный шеллом; `None` — файловая половина выключена (тесты).
    static SAVES_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Включить файловую половину: файл `<каталог>/levels.dat`. Шелл зовёт раз на запуск с реальным каталогом `saves` (≙ `0x477610`); повторный вызов перезадаёт каталог.
pub fn enable(saves_dir: PathBuf) {
    SAVES_DIR.with(|cell| *cell.borrow_mut() = Some(saves_dir));
}

/// Выключить файловую половину: шов тестов.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn disable() {
    SAVES_DIR.with(|cell| *cell.borrow_mut() = None);
}

fn saves_dir() -> Option<PathBuf> {
    SAVES_DIR.with(|cell| cell.borrow().clone())
}

/// Путь файла `<каталог saves>/levels.dat`: имя оригинального файла.
#[must_use]
pub fn levels_dat_path(saves_dir: &Path) -> PathBuf {
    saves_dir.join("levels.dat")
}

/// Снять оба синглтона и записать файл. Вызывается при уходе с карты; при выключенной половине (тесты) тихий no-op. Ошибка — строка в stderr: файл не несущая, а худшее, что теряется, — память карт после перезапуска.
pub fn write_on_leave() {
    let Some(saves_dir) = saves_dir() else {
        return;
    };
    let data = LevelsDat {
        format: LEVELS_DAT_FORMAT.to_owned(),
        format_version: LEVELS_DAT_FORMAT_VERSION,
        kills: crate::logic::kills::with(|kills| kills.clone()),
        doors: crate::logic::door_memory::with(|memory| memory.clone()),
        destroyed: crate::logic::destroyed_memory::with(|memory| memory.clone()),
    };
    let bytes = match serde_json::to_vec_pretty(&data) {
        Ok(bytes) => bytes,
        // Те же типы едут в JSON-сейве слота; ветка для честности `Result`.
        Err(error) => {
            eprintln!("kdrport levels.dat: serialize failed: {error}");
            return;
        }
    };
    let path = levels_dat_path(&saves_dir);
    if let Some(parent) = path.parent() {
        if let Err(error) = std::fs::create_dir_all(parent) {
            eprintln!(
                "kdrport levels.dat: cannot create {}: {error}",
                parent.display()
            );
            return;
        }
    }
    match std::fs::write(&path, bytes) {
        Ok(()) => eprintln!(
            "kdrport levels.dat: written on level leave ({})",
            path.display()
        ),
        Err(error) => eprintln!(
            "kdrport levels.dat: write failed ({}): {error}",
            path.display()
        ),
    }
}

/// Прочитать файл и применить к синглтонам, ЕСЛИ они ещё не тронуты этим процессом. Перезапись живого состояния не бывает никогда: файл — снимок прошлого ухода, живые синглтоны всегда свежее. Вызывается при входе на уровень; выключенная половина — no-op.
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
        // Нет файла: штатный случай свежей установки, тишина, не шумим на каждый вход.
        Err(_) => return,
    };
    let data: LevelsDat = match serde_json::from_slice(&bytes) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("kdrport levels.dat: unreadable, ignored: {error}");
            return;
        }
    };
    if data.format != LEVELS_DAT_FORMAT || data.format_version != LEVELS_DAT_FORMAT_VERSION {
        eprintln!(
            "kdrport levels.dat: wrong format/version, ignored (found version {})",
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
        "kdrport levels.dat: restored on level entry -- {records} kill counter record(s), \
         {used} used object(s), {smashed} destroyed object(s)"
    );
}

/// ≙ `sub_5106E0`: новая игра / смена эпизода пересоздаёт `levels.dat` пустым. У порта «пустой» = файла нет; сами синглтоны чистит та же ветка загрузки ([`crate::logic::kills::Kills::begin_level`] / [`crate::logic::door_memory::begin_level`]).
pub fn erase() {
    let Some(saves_dir) = saves_dir() else {
        return;
    };
    match std::fs::remove_file(levels_dat_path(&saves_dir)) {
        Ok(()) => eprintln!("kdrport levels.dat: erased (new game / episode change)"),
        // Нет файла: не ошибка, а цель.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => eprintln!("kdrport levels.dat: erase failed: {error}"),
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

    /// Запись на уходе, восстановление в «свежем процессе», стирание: полный цикл оригинала.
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

        // Свежий процесс: синглтоны нетронуты, файл восстанавливает все куски.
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

        // Тронутые синглтоны файл НЕ перезаписывает: живое множество (уже с door_1) остаётся при себе, чтение «свежего процесса» не выполняется вовсе.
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

    /// Чужой файл (мусор вместо структуры) читается отказом: синглтоны остаются нетронутыми, а
    /// прежнее содержимое из файла не всплывает; отсутствующий файл — тишина.
    #[test]
    fn a_foreign_or_missing_file_is_ignored() {
        crate::logic::kills::reset_for_tests();
        crate::logic::door_memory::reset_for_tests();
        crate::logic::destroyed_memory::reset_for_tests();
        let saves_dir = scratch_dir("foreign");
        enable(saves_dir.clone());

        // Файла нет — ничего не случилось.
        restore_if_fresh();
        assert!(!crate::logic::kills::is_started());
        assert!(!crate::logic::door_memory::is_started());

        // Настоящий файл с памятью двери, затем поверх него мусор.
        crate::logic::door_memory::record_used("door05");
        write_on_leave();
        std::fs::write(levels_dat_path(&saves_dir), b"garbage bytes").expect("scratch write");
        crate::logic::kills::reset_for_tests();
        crate::logic::door_memory::reset_for_tests();
        crate::logic::destroyed_memory::reset_for_tests();

        restore_if_fresh();
        assert!(
            !crate::logic::kills::is_started()
                && !crate::logic::door_memory::is_started()
                && !crate::logic::destroyed_memory::is_started(),
            "мусор не применён ни к одному синглтону"
        );
        assert!(
            !crate::logic::door_memory::was_used("door05"),
            "отвергнутый файл ничего не восстановил"
        );

        let _ = std::fs::remove_dir_all(saves_dir.parent().expect("scratch root"));
        disable();
        crate::logic::kills::reset_for_tests();
        crate::logic::door_memory::reset_for_tests();
        crate::logic::destroyed_memory::reset_for_tests();
    }
}
