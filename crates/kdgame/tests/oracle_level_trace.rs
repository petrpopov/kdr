//! Stage-order oracle for the M2 static-level loader.
//!
//! The optional original reference is produced by `oracle/capture_level.js`; it contains no
//! game bytes or images, only the progress callback's logical event stream.

use kdgame::core::config::SystemConfig;
use kdgame::level::scene::{DebugOptions, GameScene};
use kdgame::level::trace::{LevelTrace, LevelTraceError, LEVEL_LOAD_STAGES};
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

fn stage_names(trace: &LevelTrace) -> Vec<&str> {
    trace.stage_names().collect()
}

/// Порядок, в котором ВОСЕМЬ фаз проходит загрузчик порта.
///
/// ⚠️ Он НЕ равен [`LEVEL_LOAD_STAGES`] (порядку оригинала) и не обязан:
/// `pass` у порта читается после эффектов (`load_grid` стоит в самом низу тела загрузчика), а
/// `end` — сразу за лайтмапом (`assemble_static_level`, шаг «кэширование»). Фазы посажены на
/// шаги ПО СМЫСЛУ, загрузчик ради красивого порядка не переставлен: перестановка настоящей
/// загрузки ради отчёта была бы правкой поведения. Расхождение записано в
/// `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
///
/// ⭐ До 2026-08-15 этот список СОВПАДАЛ с оригинальным — и это ничего не значило: шесть из
/// восьми стадий выстреливали пустым циклом в конце загрузчика, уже после того, как всё было
/// загружено. Совпадающий порядок был свойством цикла, а не работы.
const PORT_LOAD_STAGE_ORDER: [&str; 8] = [
    "ld_loadlevel",
    "ld_loadlevelgeom",
    "ld_loadlevelobj",
    "ld_loadlevellght",
    "ld_loadlevelend",
    "ld_loadleveleff",
    "ld_loadlevelpass",
    "ld_loadlevelsound",
];

fn sorted(stages: &[&str]) -> Vec<String> {
    let mut sorted: Vec<String> = stages.iter().map(|stage| (*stage).to_owned()).collect();
    sorted.sort();
    sorted
}

#[test]
fn capture_map_and_agent_use_the_mapped_stl_thiscall_abi() {
    let map = include_str!("../oracle/map/LevelLoad.json");
    assert!(map.contains("\"name\": \"stlStringCStr\""));
    assert!(map.contains("\"args\": [\n        \"basic_string *this\"\n      ]"));

    let agent = include_str!("../oracle/capture_level.js");
    assert!(agent.contains("['pointer'], abi(cstr.cc)"));
    assert!(agent.contains("throw new Error(`mapped binary is not loaded: ${map.binary}`)"));
    assert!(!agent.contains("return Process.enumerateModules()[0].base"));
    assert!(agent.contains("base.add(parseInt(value.rva, 16)).readPointer()"));
    assert!(!agent.contains("Memory.readPointer"));
}

fn canonical_assets() -> Option<(Rc<Assets>, Vec<u8>)> {
    let base = std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"));
    let level = base.join("Data_unpacked/kdr_maps/Maps/h_house.mllev");
    if !base.is_dir() || !level.is_file() {
        return None;
    }
    Some((Rc::new(Assets::new(base)), std::fs::read(level).ok()?))
}

fn load_port_trace() -> Option<LevelTrace> {
    let (assets, bytes) = canonical_assets()?;
    let mut trace = LevelTrace::default();
    GameScene::load_from_bytes_with_trace(assets, "h_house", &bytes, &mut trace)
        .expect("canonical h_house loader succeeds");
    Some(trace)
}

#[test]
fn loader_records_stages_and_only_leaves_ok_after_success() {
    let empty = Rc::new(Assets::new(std::env::temp_dir()));
    let mut failed = LevelTrace::default();
    assert!(GameScene::load_from_bytes_with_trace(empty, "broken", &[], &mut failed).is_err());
    assert_eq!(failed.level_name(), Some("broken"));
    assert_eq!(stage_names(&failed), ["ld_loadlevel"]);
    assert_eq!(
        failed.leave_ok(),
        None,
        "parse failure must not claim success"
    );

    let Some(trace) = load_port_trace() else {
        eprintln!("skip successful loader trace: canonical KDR data unavailable");
        return;
    };
    assert_eq!(trace.level_name(), Some("h_house"));
    assert_eq!(stage_names(&trace), PORT_LOAD_STAGE_ORDER);
    // Все восемь на месте — расходится только ПОРЯДОК, см. `PORT_LOAD_STAGE_ORDER`.
    assert_eq!(
        sorted(&stage_names(&trace)),
        sorted(&LEVEL_LOAD_STAGES),
        "порт обязан пройти ровно те же восемь фаз, что и оригинал"
    );
    assert_eq!(trace.leave_ok(), Some(true));
}

/// ⛔ Фаза освещения УСЛОВНАЯ: при `system.video.lightmaps 0` её нет вовсе.
///
/// Спека §1.3: весь блок лайтмапов у оригинала стоит под `if (sub_48F550(...))`, и с выключенными
/// лайтмапами полоса прыгает с `0.27` сразу на `0.4`. Пустой цикл, стоявший здесь до 2026-08-15,
/// эмитил `ld_loadlevellght` ВСЕГДА — этот тест и есть разница между «шов есть» и «шов работает».
#[test]
fn the_lightmap_phase_is_gated_by_the_same_key_the_atlas_is() {
    let Some((assets, _)) = canonical_assets() else {
        eprintln!("skip lightmap-gate trace: canonical KDR data unavailable");
        return;
    };
    let mut off = SystemConfig::default();
    off.set_int("system.video.lightmaps", 0);
    let scene = GameScene::load_debug(assets, "h_house", &DebugOptions::default(), &off)
        .expect("canonical h_house loads with lightmaps off");
    let stages = stage_names(scene.load_trace());
    assert!(
        !stages.contains(&"ld_loadlevellght"),
        "с system.video.lightmaps 0 фаза освещения не эмитится вовсе, а получено {stages:?}"
    );
    assert_eq!(stages.len(), 7, "остальные семь фаз никуда не деваются");
}

/// Захват с оригинала и порт проходят один и тот же НАБОР фаз.
///
/// ⚠️ Раньше здесь стояла проверка на ПОДПОСЛЕДОВАТЕЛЬНОСТЬ, то есть на совпадение порядка. Она
/// была зелёной ровно потому, что шесть фаз порт эмитил пустым циклом в правильном порядке уже
/// после загрузки. Как только фазы сели на настоящие шаги, порядок разошёлся (см.
/// `PORT_LOAD_STAGE_ORDER`), и требовать его назад значило бы требовать перестановки самой
/// загрузки. Сверяется то, что осмысленно: ни одна фаза не потеряна и ни одна не выдумана.
#[test]
fn the_captured_original_and_the_port_walk_the_same_eight_stages() {
    let Some(path) = std::env::var_os("KDR_ORIGINAL_LEVEL_TRACE") else {
        eprintln!("skip: set KDR_ORIGINAL_LEVEL_TRACE to an original JSONL stage capture");
        return;
    };

    let original = LevelTrace::read_json_lines(path).expect("valid original level-stage JSONL");
    assert_eq!(original.level_name(), Some("h_house"));
    assert_eq!(original.leave_ok(), Some(true));
    let original_stages = stage_names(&original);
    assert_eq!(
        original_stages, LEVEL_LOAD_STAGES,
        "capture must contain all eight known stages"
    );

    let trace =
        load_port_trace().expect("canonical h_house required when comparing original trace");
    let port = stage_names(&trace);
    assert_eq!(
        sorted(&port),
        sorted(&original_stages),
        "порт обязан пройти ровно те же восемь фаз; расходится только их порядок"
    );
    assert_eq!(port, PORT_LOAD_STAGE_ORDER);
}

#[test]
fn trace_rejects_malformed_duplicate_and_out_of_context_events() {
    let malformed = "{not JSON}\n";
    assert!(matches!(
        LevelTrace::parse_json_lines(malformed),
        Err(LevelTraceError::MalformedJson { .. })
    ));

    let duplicate = concat!(
        "{\"event\":\"level_enter\",\"level\":\"h_house\"}\n",
        "{\"event\":\"stage\",\"name\":\"ld_loadlevel\"}\n",
        "{\"event\":\"stage\",\"name\":\"ld_loadlevel\"}\n",
    );
    assert!(matches!(
        LevelTrace::parse_json_lines(duplicate),
        Err(LevelTraceError::DuplicateStage { stage }) if stage == "ld_loadlevel"
    ));

    let no_context = "{\"event\":\"stage\",\"name\":\"ld_loadlevel\"}\n";
    assert!(matches!(
        LevelTrace::parse_json_lines(no_context),
        Err(LevelTraceError::StageOutsideLevel { stage }) if stage == "ld_loadlevel"
    ));
}
