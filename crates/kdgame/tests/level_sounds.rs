//! ⭐ **U8, проверка ПРОВОДКИ**: источники звука карты действительно доезжают до рантайма.
//!
//! `docs/06-spec-driven-porting.md` существует потому, что пять модулей порта были написаны,
//! доказаны голденами и ни разу не вызваны. Проверка разбора этого не видит: она зовёт разбор.
//! Поэтому здесь всё идёт СОБЫТИЯМИ — загрузить уровень настоящим путём игры и протикать
//! `GpuScene::tick`, то есть ровно тем кадровым вызовом, который делает работающая игра.
//!
//! Ни одного обращения к внутренностям модуля: только `GameScene::load_debug`, `tick` и
//! диагностические швы.

use kdgame::core::config::SystemConfig;
use kdgame::level::document::SoundPlacement;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::shell::Assets;
use skin_ui::audio::SoundPlayer;
use skin_ui::scene::{GpuScene, SceneCtx};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

/// `[ДАН]` у `sewer` 21 источник: один `cycled2d` (`ambient/sewers`) и двадцать случайных —
/// капли, вода, металл. Это одна из самых «шумных» карт поставки, и обе ветки (зацикленная и
/// случайная) на ней живые.
const LEVEL: &str = "sewer";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

struct SilentPlayer;

impl SoundPlayer for SilentPlayer {
    fn play_oneshot(&self, _path: &std::path::Path) {}
}

fn scene() -> Option<GameScene> {
    if !game_dir()
        .join("Data_unpacked/kdr_maps/Maps")
        .join(format!("{LEVEL}.mllev"))
        .exists()
    {
        eprintln!(
            "skip: KDR level corpus unavailable ({})",
            game_dir().display()
        );
        return None;
    }
    let assets = Rc::new(Assets::new(game_dir()));
    Some(
        GameScene::load_debug(
            assets,
            LEVEL,
            &DebugOptions::default(),
            &SystemConfig::default(),
        )
        .expect("sewer must load"),
    )
}

fn frame(scene: &mut GameScene) {
    let sound = SilentPlayer;
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    let mut ctx = SceneCtx {
        sound: &sound,
        text: &text,
        present: None,
    };
    scene.tick(Duration::from_millis(16), &mut ctx);
}

/// Загрузка настоящим путём игры донесла записи узла `sound` до сцены, и активация уровня
/// (`sub_420A50`) их приняла.
#[test]
fn loading_a_level_brings_its_own_sound_sources_into_the_scene() {
    let Some(scene) = scene() else {
        return;
    };
    let placements = scene.sound_placements();
    assert_eq!(placements.len(), 21, "`[ДАН]` у sewer 21 источник");
    assert_eq!(
        scene.level_sounds().len(),
        21,
        "активация уровня обязана принять все записи"
    );

    let cycled: Vec<&SoundPlacement> = placements.iter().filter(|p| p.is_cycled()).collect();
    assert_eq!(cycled.len(), 1, "`[ДАН]` ровно один cycled2d");
    assert_eq!(cycled[0].kind, SoundPlacement::CYCLED_2D);
    assert_eq!(cycled[0].names, vec!["ambient/sewers".to_string()]);
    assert_eq!(
        placements.iter().filter(|p| p.is_random()).count(),
        20,
        "остальные двадцать — случайные"
    );
    // Ни одна запись поставки не должна давать «зацикленный 3D»: этот код разбор не выдаёт.
    assert!(placements
        .iter()
        .all(|p| p.kind != SoundPlacement::CYCLED_3D));

    // ⭐ Проводка зацикленного: `sub_420A50` заводит его СРАЗУ, на активации, ещё до первого
    // кадра. На машине без звуковой системы голоса не будет, но пуск состоялся и записан.
    let log = scene.level_sounds().log();
    assert_eq!(
        log.len(),
        1,
        "на активации звучит ровно зацикленный: {log:?}"
    );
    assert_eq!(log[0].0, "lodinamiccycled2d", "плоский зацикленный пресет");
    assert_eq!(log[0].1, "sounds/ambient/sewers.wav");
}

/// Покадровый тик (`sub_4210E0`) действительно играет случайные источники — и только когда
/// подошёл их срок.
#[test]
fn the_frame_tick_plays_the_maps_random_sources_once_their_time_comes() {
    let Some(mut scene) = scene() else {
        return;
    };
    let after_activation = scene.level_sounds().started();
    assert_eq!(after_activation, 1, "пока звучит только зацикленный");

    // ⭐ Срок первого проигрывания разбросан по `часы + r × 2 × период`, а часы на входе нулевые.
    // Значит на первых кадрах не должно зазвучать НИЧЕГО: сравнение в `sub_4210E0` строгое
    // (`comiss` + `jbe`), а прошедшее время тут отрицательное.
    for _ in 0..8 {
        frame(&mut scene);
    }
    assert_eq!(
        scene.level_sounds().started(),
        after_activation,
        "срок ещё не подошёл ни у одного источника"
    );

    // ...а теперь часы уводятся вперёд: у `sewer` самый длинный период 82 с, так что через
    // четверть часа игрового времени срок подошёл у всех двадцати.
    //
    // ⚠️ Что при этом происходит и чего проверка НЕ замечает: срок после пуска сдвигается на
    // ОДИН период (`+= frequency`), а не подтягивается к текущим часам. Значит после скачка
    // часов на 900 с источник с периодом 3 с будет стрелять КАЖДЫЙ кадр, пока не догонит — три
    // сотни пусков. Это буквальное поведение оригинала (`[ПСК 0x4210E0]`
    // `*(float *)(i + 36) += *(float *)(i + 32)`), а не артефакт теста: у оригинала часы так
    // прыгнуть не могут, у порта — могут через `set_clock_seconds`.
    scene.set_clock_seconds(900.0);
    frame(&mut scene);
    let started = scene.level_sounds().started();
    assert!(
        started > after_activation,
        "покадровый тик обязан был что-то запустить, а запусков всего {started}"
    );

    let log = scene.level_sounds().log();
    let played: Vec<&(String, String)> = log
        .iter()
        .filter(|(group, _)| group != "lodinamiccycled2d")
        .collect();
    assert!(
        !played.is_empty(),
        "в журнале нет ни одного случайного: {log:?}"
    );
    for (group, variant) in played {
        assert!(
            group == "lodinamic" || group == "lodinamic2d",
            "случайный источник играет разовым пресетом, а не {group}"
        );
        assert!(
            variant.starts_with("sounds/") && variant.ends_with(".wav"),
            "путь образца строится как `sounds/<имя>.wav`, а не {variant}"
        );
    }
}
