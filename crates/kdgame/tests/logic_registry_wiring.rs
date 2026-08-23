//! ⭐ **Задача `R3`: общий список сущностей заполняет НАСТОЯЩАЯ игра, а не тест.**
//!
//! `docs/REGLAMENT.md` §6, дефект №1 — «написано, доказано, не вызывается». Ядро реестра доказано
//! исполнением байтов (`tests/oracle_registry.rs`), и ровно поэтому здесь **ни один тест не зовёт
//! ни `add`, ни `erase`**: каждый грузит НАСТОЯЩУЮ карту из файлов игры, крутит НАСТОЯЩИЕ кадры
//! [`GameScene::tick`] — тот же вызов, что делает оконный цикл, — и потом смотрит, что стало с
//! реестром.
//!
//! Карта — `h_house`, и это не произвол: её вступительная сцена (`__sys.act:44` →
//! `first_scene_act`) начинается с пяти `disappear` и пяти `spawnz`, то есть за три секунды
//! игрового времени сама снимает с карты семь тел и ставит двенадцать. Другого места, где порт
//! удаляет и добавляет записи реестра по ходу игры, сегодня нет.
//!
//! Каждый тест молча пропускается, когда файлы игры не подключены, — как и всякий тест этого
//! пакета, читающий поставку.

use kdgame::level::scene::GameScene;
use kdgame::logic::campaign;
use kdgame::logic::pol::runtime;
use kdgame::logic::registry::{
    Registry, ANY_KIND, ANY_PLACE, ANY_TEAM, KIND_PEOPLE, KIND_TRADER, KIND_VEHICLE, TEAM_CREATED,
    TEAM_PLAYER_SQUAD,
};
use kdgame::logic::spawn::Section;
use kdgame::logic::squad::PLAYER_TEAM;
use kdgame::shell::Assets;
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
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
        .join("Data_unpacked/kdr_scripts/Scripts/acts/__sys.act")
        .is_file();
    assert!(
        there || std::env::var_os("KDR_GAME_DIR").is_none(),
        "KDR_GAME_DIR указывает на {base:?}, а там нет Scripts/acts"
    );
    there
}

/// Настоящая `h_house` с чистой кампанией — так же, как её строит `logic_pol_c4_wiring.rs`.
fn h_house() -> Option<GameScene> {
    let base = game_dir();
    if !corpus_available(&base) {
        return None;
    }
    runtime::reset();
    campaign::reset();
    let assets = Rc::new(Assets::new(base));
    GameScene::load(assets, "h_house").ok()
}

/// Настоящие кадры уровня: [`GpuScene::tick`], тот же вызов, что делает оконный цикл.
fn run_frames(scene: &mut GameScene, frames: usize) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    for _ in 0..frames {
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        scene.tick(Duration::from_millis(50), &mut ctx);
    }
}

/// Всё, что лежит в реестре, обходом по всем живым: `(номер слота, слово)`.
///
/// ⭐ `R4a1`: нагрузки у записи больше нет. До этой задачи она несла индекс тела в списке
/// расстановки — второе имя того же тела; теперь номер слота И ЕСТЬ номер тела
/// (`GameScene::body`), и дублировать его было бы вторым источником правды.
fn contents(registry: &Registry<()>) -> Vec<(usize, u32)> {
    registry
        .walk(ANY_KIND, ANY_TEAM, ANY_PLACE)
        .map(|(slot, entry)| (slot, entry.word().raw()))
        .collect()
}

/// Вид, с которым тело секции обязано лежать в реестре.
fn kind_of(section: Section) -> u32 {
    match section {
        Section::People => KIND_PEOPLE,
        Section::Vehicles => KIND_VEHICLE,
        Section::Traders => KIND_TRADER,
    }
}

/// ⭐ Загрузка карты кладёт в реестр КАЖДОЕ поставленное тело, по записи на тело, и номер слота
/// есть номер этого тела.
///
/// Ни один вызов реестра здесь не делается руками: карта просто загружена.
#[test]
fn loading_a_level_registers_every_body_it_seated() {
    let Some(scene) = h_house() else {
        return;
    };
    let bodies = scene.bodies().count();
    assert!(bodies > 0, "h_house обязана поставить тела");
    let entries = contents(scene.entities());
    assert_eq!(
        entries.len(),
        bodies,
        "в реестре не столько записей, сколько тел на карте"
    );

    // Номера слотов — подряд с ЕДИНИЦЫ: слот 0 добавление не занимает никогда.
    let slots: Vec<usize> = entries.iter().map(|(slot, _)| *slot).collect();
    assert_eq!(slots, (1..=bodies).collect::<Vec<_>>());

    // ⭐ `R4a1`: та же единица с другой стороны — по каждому номеру слота стоит тело, и обход
    // сцены выдаёт ровно эти номера. Это и есть «номер тела = номер слота».
    let walked: Vec<usize> = scene.bodies().map(|(number, _)| number).collect();
    assert_eq!(
        walked, slots,
        "обход сцены и обход реестра выдают разные номера"
    );

    // Слово вида: вид по секции тела, «на карте» у всех, а младший байт — по тому, вступило ли
    // тело в отряд.
    //
    // ⭐ `0x04` получает СТАРТОВЫЙ отряд, а не только приехавший: у оригинала байт переписывает
    // приём в отряд (`sub_5C6780` → `sub_5287F0`, разбор с адресами — у самой регистрации в
    // `scene.rs`), а у порта момент приёма на своей карте — `Squad::form`. Умолчание `0x01`
    // здесь было дефектом: снос на заходе `sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)` вынес бы
    // стартовый отряд, и одно и то же тело несло бы разное слово в зависимости от того, как
    // игрок попал на карту.
    let mut squad_bodies = 0;
    for (slot, word) in &entries {
        let placement = scene.body(*slot);
        assert_eq!(
            word & 0x700,
            kind_of(placement.section),
            "слот {slot}: вид записи не отвечает секции тела"
        );
        let joins_squad = placement.section == Section::People && placement.team == PLAYER_TEAM;
        let expected = if joins_squad {
            squad_bodies += 1;
            TEAM_PLAYER_SQUAD
        } else {
            TEAM_CREATED
        };
        assert_eq!(
            (*word & 0xFF) as u8,
            expected,
            "слот {slot}: тело (секция {:?}, команда {:?}) получило не тот младший байт",
            placement.section,
            placement.team
        );
        assert_eq!(word & 0x3B_0000, 0x1_0000, "слот {slot}: «сама на карте»");
    }
    // `logic_squad.rs` держит, что `h_house` формирует отряд ровно из одного бойца: без этой
    // строки проверка выше прошла бы и на карте, где отрядных тел нет вовсе.
    assert_eq!(
        squad_bodies,
        scene.squad().members.len(),
        "записей с младшим байтом 0x04 не столько, сколько бойцов в отряде"
    );
    assert_eq!(
        squad_bodies, 1,
        "logic_squad: h_house формирует отряд из одного бойца"
    );
    // На h_house есть тела всех видов, которые там вообще бывают: проверка выше была бы вакуумной,
    // если бы вид у всех совпадал.
    let kinds: std::collections::BTreeSet<u32> =
        entries.iter().map(|(_, word)| word & 0x700).collect();
    assert!(
        kinds.len() >= 2,
        "на h_house обязаны быть тела хотя бы двух видов, иначе проверка вида ничего не ловит"
    );
}

/// ⭐ Вступительная сцена карты РЕАЛЬНО правит реестр: семь `disappear` уносят записи, двенадцать
/// `spawnz` их добавляют — и номера снесённых ПЕРЕИСПОЛЬЗУЮТСЯ.
///
/// Проверяется цепочка целиком: объявление уровня, условия `context`/`hero`, триггер, очередь
/// актов, `ScriptWorld::disappear` → удаление из реестра, `ScriptWorld::spawn_by_sys_id` →
/// добавление. Ни один глагол здесь не зовётся напрямую.
#[test]
fn the_opening_scene_erases_and_adds_registry_entries_through_real_frames() {
    let Some(mut scene) = h_house() else {
        return;
    };
    let before = contents(scene.entities());
    assert_eq!(before.len(), 17, "recon-script-09 §6.1: сначала 17 тел");

    run_frames(&mut scene, 60);

    let after = contents(scene.entities());
    assert_eq!(
        after.len(),
        22,
        "recon-script-09 §6.2: после сцены на карте 22 тела -- 17 - 7 + 12"
    );
    // ⭐ `R4a1`: обход СЦЕНЫ выдаёт ровно те же номера, что и обход реестра, — то есть тело и
    // запись стали одним адресом. До этой задачи здесь стояло `population_placements().len() ==
    // 29`: список тел рос на каждый `spawnz` и никогда не сжимался, потому что `disappear` в нём
    // только помечал. Считать «сколько тел на карте» его длиной больше нельзя.
    let walked: Vec<usize> = scene.bodies().map(|(number, _)| number).collect();
    let slots: Vec<usize> = after.iter().map(|(slot, _)| *slot).collect();
    assert_eq!(
        walked, slots,
        "обход сцены и обход реестра выдают разные номера"
    );
    // Ни одно из выданных тел не помечено `disappear`: снятая запись обхода не переживает.
    assert!(
        scene.bodies().all(|(_, placement)| !placement.vanished),
        "обход выдал тело, которое сцена унесла"
    );

    // ⭐ Номера ПЕРЕИСПОЛЬЗОВАНЫ: двенадцать новых тел не могли бы уместиться в номера 1..=22,
    // если бы номер выдавал монотонный счётчик -- тот дошёл бы до 29.
    let highest = after.iter().map(|(slot, _)| *slot).max().expect("не пусто");
    assert!(
        highest <= 22,
        "самый большой номер слота {highest}: дырки от снесённых тел не переиспользованы"
    );
    let freed: Vec<usize> = before
        .iter()
        .map(|(slot, _)| *slot)
        .filter(|slot| !after.iter().any(|(alive, _)| alive == slot))
        .collect();
    assert!(
        freed.is_empty(),
        "слоты {freed:?} остались пустыми, хотя новым телам номеров не хватило"
    );
}
