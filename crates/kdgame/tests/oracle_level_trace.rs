//! Stage-order oracle for the M2 static-level loader.
//!
//! The optional original reference is produced by `oracle/capture_level.js`; it contains no
//! game bytes or images, only the progress callback's logical event stream.

use kdgame::level::scene::GameScene;
use kdgame::level::trace::{LevelTrace, LevelTraceError, LEVEL_LOAD_STAGES};
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::rc::Rc;

fn stage_names(trace: &LevelTrace) -> Vec<&str> {
    trace.stage_names().collect()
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
    assert_eq!(stage_names(&trace), LEVEL_LOAD_STAGES);
    assert_eq!(trace.leave_ok(), Some(true));
}

#[test]
fn captured_original_stages_are_a_relative_subsequence_of_the_port_trace() {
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

    let mut next_port = 0usize;
    let port = stage_names(&trace);
    for original_stage in original_stages {
        while next_port < port.len() && port[next_port] != original_stage {
            next_port += 1;
        }
        assert!(
            next_port < port.len(),
            "original stage {original_stage:?} is absent or reordered in port trace {port:?}"
        );
        next_port += 1;
    }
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
