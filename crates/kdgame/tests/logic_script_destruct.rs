//! Script-разрушение `destruct(X)` — живой глагол кампании на настоящей карте.
//!
//! ⭐ Сцена спасения Томаса (`__sys.act:131`, `moru_win_act`): `destruct(depot01a)` —
//! единственный способ выпустить Томаса из-за решётки склада. Цель у глагола особая:
//! запись `depot01a` в `freezone.mllev` несёт НИ `crushtype`, НИ `hitpoints` (решётчатая
//! дверь `usekey=picklock`), поэтому предикат прочности [`is_destructible`] её не пускал,
//! глагол молча отказывал («разрушаемой целой записи нет»), путь для Томаса не
//! открывался, и `runz(tomas,moru_leave)` отвечал «unreachable».
//!
//! Контракт после фикса: script-причина снимает запись БЕЗ прочности (радиус-0 ветка
//! `sub_430BD0`, см. [`smash_unconditionally`]), одноразовость `+400` сохраняется;
//! взрыв/пуля ходят прежним строгим путём — их прогоняют существующие тесты разрушений
//! (`tests/parity_trader_damage.rs` и пр.), здесь они не дублируются.
//!
//! ⚠️ Тест СОБЫТИЯМИ: сигнал `on_use` поднимает probe-триггер, кадры качают
//! [`debug_pump_campaign`], наблюдение — телеметрия трассы (`object_smash`), которую
//! пишет тот же код, что прячет меш. Пропуск, если корпус не смонтирован.

use kdgame::level::scene::GameScene;
use kdgame::logic::pol::runtime::{self, PolRuntime};
use kdgame::shell::Assets;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn corpus_available(base: &Path) -> bool {
    let there = base
        .join("Data_unpacked/kdr_maps/Maps/freezone.mllev")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Maps/freezone.mllev"
    );
    there
}

/// freezone с probe-кампанией: единственный триггер разрушает решётку склада тем же
/// глаголом, что и `moru_win_act`.
fn freezone_with_destruct_probe() -> Option<(GameScene, Rc<Assets>)> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    runtime::install(PolRuntime::from_sources(vec![(
        "destruct_probe.act".to_owned(),
        "strigger b_destruct = on_use(b_destruct) : destruct(depot01a)."
            .as_bytes()
            .to_vec(),
    )]));
    let assets = Rc::new(Assets::new(base));
    let scene = GameScene::load(Rc::clone(&assets), "freezone").expect("реальный freezone");
    Some((scene, assets))
}

/// Поднять импульс `on_use(b_destruct)` и докрутить очередь актов до покоя.
fn fire_probe(scene: &mut GameScene, assets: &Assets) {
    runtime::with(assets, |rt| {
        rt.object_used("b_destruct", None);
    });
    for _ in 0..200 {
        scene.debug_pump_campaign(Duration::from_millis(50));
        if runtime::peek(|rt| rt.queue().is_empty()) == Some(true) {
            return;
        }
    }
    panic!("акт-очередь не опустела за 200 кадров");
}

/// События `object_smash` по имени — из телеметрии трассы.
fn smash_events(scene: &mut GameScene, name: &str) -> Vec<String> {
    scene
        .debug_drain_trace()
        .into_iter()
        .filter(|event| {
            event.kind == "object_smash" && event.data.contains(&format!("name={name}"))
        })
        .map(|event| event.data)
        .collect()
}

/// ⭐ **Запись без прочности снимается script-глаголом.** До фикса `destruct(depot01a)`
/// молча отказывал на предикате прочности — решётка стояла, телеметрии не было.
#[test]
fn script_destruct_takes_a_strengthless_record_off_the_map() {
    let Some((mut scene, assets)) = freezone_with_destruct_probe() else {
        return;
    };
    // Осадка загрузки: пусть стартовые триггеры карта отыграет, журнал трассы чист.
    for _ in 0..20 {
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
    scene.debug_drain_trace();

    fire_probe(&mut scene, &assets);

    let events = smash_events(&mut scene, "depot01a");
    assert_eq!(
        events.len(),
        1,
        "destruct(depot01a) обязан снять решётку склада без прочности; трасса пуста"
    );
    assert!(
        events[0].contains("script=no_strength"),
        "событие обязано помечать script-ветку без прочности: {:?}",
        events[0]
    );
}

/// ⭐ **Одноразовость `+400` сохраняется: повторный глагол ничего не ломает заново.**
#[test]
fn the_script_smash_stays_one_shot() {
    let Some((mut scene, assets)) = freezone_with_destruct_probe() else {
        return;
    };
    for _ in 0..20 {
        scene.debug_pump_campaign(Duration::from_millis(50));
    }
    scene.debug_drain_trace();

    fire_probe(&mut scene, &assets);
    assert_eq!(
        smash_events(&mut scene, "depot01a").len(),
        1,
        "первый глагол снимает запись"
    );

    fire_probe(&mut scene, &assets);
    assert!(
        smash_events(&mut scene, "depot01a").is_empty(),
        "повторное разрушение ничего не делает — гейт +400"
    );
}
