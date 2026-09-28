//! §A6 (п.19) аудита 2026-09-28: разрушения переживают уход с карты и возврат.
//!
//! Живой кейс — квест Мору: скрипт зовёт `destruct(depot01a)` (решётчатая дверь каморки
//! Томаса на `freezone`), объект разрушается и гексы освобождаются. У оригинала
//! разрушенное хранит `levels.dat` (+ память между переходами), восстановление при входе
//! — класс `sub_436BF0`; у порта до этого шага сцена строилась заново — дверь снова
//! стояла и требовала отмычку.
//!
//! «Возврат на карту» тест гоняет НАСТОЯЩИМ путём — пересборкой с `Incoming`
//! (`GameScene::load_saved_debug_with_progress`, тот же строитель, что у перехода через
//! выход): plain `GameScene::load` без `Incoming` — это НОВАЯ ИГРА (стёрка синглтонов
//! памяти), она память обязана чистить. Рёбра — из `debug_sealed_grid` (реестр
//! `Doors::from_grid` называет клетку решётки `griddoor`; алиас размещения `depot01a`
//! на неё ставит сцена, баг #6b).

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::logic::doors::{Doors, OPEN_COST, SHUT_COST};
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::logic::pol::world::ScriptWorld;
use kdgame::logic::saves::SaveData;
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn assets() -> Option<Rc<Assets>> {
    let base = game_dir();
    if !base.join("Data_unpacked").is_dir() && !base.join("Data").is_dir() {
        return None;
    }
    Some(Rc::new(Assets::new(base)))
}

/// Кампания-проба без скриптов: сейву нужны episode/phase, триггеры не требуются.
fn probe_runtime() -> PolRuntime {
    PolRuntime::from_sources(Vec::new())
}

/// Клетка решётки `depot01a` и МИНИМАЛЬНАЯ цена её ребра в соседа, существующего на сетке.
fn griddoor_edge(scene: &GameScene) -> Option<(usize, i32)> {
    let sealed = scene.debug_sealed_grid()?.clone();
    let registry = Doors::from_grid(&sealed);
    let cells = registry.cells().cells("griddoor");
    let &(x, y) = cells.first()?;
    let hex = sealed.index(x, y)?;
    let cost = (0..6)
        .filter_map(|dir| {
            kdgame::logic::hex::neighbour(x, y, dir)
                .and_then(|(nx, ny)| sealed.index(nx, ny))
                .map(|_| sealed.hexes[hex].costs[dir])
        })
        .min()?;
    Some((hex, cost))
}

/// Пересборка карты «возвратом»: тот же строитель, что у перехода между картами
/// (`Incoming`), затем перезапись сце́нских кусков из сейва — как `F9`/«загрузить».
fn return_to_freezone(assets: &Rc<Assets>, save: &SaveData) -> GameScene {
    GameScene::load_saved_debug_with_progress(
        Rc::clone(assets),
        save,
        &DebugOptions::default(),
        &SystemConfig::default(),
        &mut |_tick| {},
    )
    .expect("пересборка freezone с Incoming")
}

/// ⭐⭐ Разрушение в ПАМЯТИ процесса: destruct → уйти с карты (снести сцену) → вернуться
/// (пересборка с `Incoming`) — объект разрушен, клетки свободны, отмычка не нужна.
#[test]
fn a_destructed_object_stays_destroyed_across_a_map_return() {
    let Some(assets) = assets() else {
        return;
    };
    kdgame::logic::destroyed_memory::reset_for_tests();
    kdgame::logic::door_memory::reset_for_tests();
    kdgame::logic::levels_dat::disable();
    runtime::install(probe_runtime());

    let mut scene = GameScene::load(Rc::clone(&assets), "freezone").expect("freezone грузится");
    // Предусловие: решётка заперта (рёбра 100) — каморка Томаса закрыта.
    let (_, shut) = griddoor_edge(&scene).expect("клетка решётки на сетке");
    assert_eq!(shut, SHUT_COST, "до разрушения решётка заперта");

    // Квестовый тракт: скриптовое destruct(depot01a) — запись без прочности ломается
    // безусловной веткой (smash_unconditionally).
    ScriptWorld::destruct(&mut scene, "depot01a");
    assert!(
        kdgame::logic::destroyed_memory::was_destroyed("freezone", "depot01a"),
        "разрушение записано в память карт"
    );
    let (_, open) = griddoor_edge(&scene).expect("клетка решётки на сетке");
    assert_eq!(open, OPEN_COST, "после destruct проход свободен");

    // Сейв ДО ухода — им и вернёмся; «уйти» — снести сцену.
    let save = scene.snapshot().expect("снимок для возврата");
    drop(scene);
    let mut returned = return_to_freezone(&assets, &save);
    let (_, restored) = griddoor_edge(&returned).expect("клетка решётки на сетке");
    assert_eq!(
        restored, OPEN_COST,
        "разрушение пережило возврат на карту: проход свободен, отмычка не нужна"
    );
    assert!(
        kdgame::logic::door_memory::was_used("depot01a"),
        "восстановление ставит и мемо «уже употреблено» — гейт юза не спросит ключ"
    );
    // Повторный destruct на разрушенном — холостой (одноразовость +400).
    ScriptWorld::destruct(&mut returned, "depot01a");
    assert_eq!(
        griddoor_edge(&returned).expect("клетка решётки на сетке").1,
        OPEN_COST,
        "повторное destruct ничего не меняет"
    );

    kdgame::logic::destroyed_memory::reset_for_tests();
    kdgame::logic::door_memory::reset_for_tests();
}

/// ⭐⭐ Дисковая половина: та же пара «уход/возврат», но через `levels.dat` — память
/// процесса сброшена (перезапуск), файл её восстанавливает при входе.
#[test]
fn a_destructed_object_survives_a_process_restart_through_levels_dat() {
    let Some(assets) = assets() else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("kdr-destruction-persist-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("saves dir");
    kdgame::logic::destroyed_memory::reset_for_tests();
    kdgame::logic::door_memory::reset_for_tests();
    kdgame::logic::levels_dat::disable();
    kdgame::logic::levels_dat::enable(dir.clone());
    runtime::install(probe_runtime());

    let mut scene = GameScene::load(Rc::clone(&assets), "freezone").expect("freezone грузится");
    ScriptWorld::destruct(&mut scene, "depot01a");
    let save = scene.snapshot().expect("снимок для возврата");
    // Уход с карты: событие 0 спавнера — файл пишет ВСЕ куски памяти, разрушения в их числе.
    kdgame::logic::levels_dat::write_on_leave();
    assert!(dir.join("levels.dat").is_file(), "файл памяти карт записан");

    // «Перезапуск процесса»: память сброшена (все три синглтона — иначе гейт «свежего
    // процесса» у levels.dat не пустит чтение); возврат читает файл ДО постройки карты.
    kdgame::logic::destroyed_memory::reset_for_tests();
    kdgame::logic::door_memory::reset_for_tests();
    kdgame::logic::kills::reset_for_tests();
    kdgame::logic::levels_dat::restore_if_fresh();
    assert!(
        kdgame::logic::destroyed_memory::was_destroyed("freezone", "depot01a"),
        "кусок разрушений восстановлен из levels.dat"
    );
    let returned = return_to_freezone(&assets, &save);
    assert_eq!(
        griddoor_edge(&returned).expect("клетка решётки на сетке").1,
        OPEN_COST,
        "разрушение пережило перезапуск процесса: проход свободен"
    );

    let _ = std::fs::remove_dir_all(&dir);
    kdgame::logic::levels_dat::disable();
    kdgame::logic::destroyed_memory::reset_for_tests();
    kdgame::logic::door_memory::reset_for_tests();
}
