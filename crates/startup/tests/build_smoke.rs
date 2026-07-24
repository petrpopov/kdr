//! HEADLESS WIRING GATE: build a SkinnedWindow from the SHIPPED Launcher profile + real TGA
//! assets, WITHOUT running the GUI event loop. Verifies the model → skin_ui wiring and on-disk
//! TGA loading. Env-gated on the game drive; skips cleanly when it is not mounted.
use startup::lsf::parse;
use startup::strres::decode_cp1251;

fn launcher() -> Option<std::path::PathBuf> {
    let p = std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher");
    p.exists().then_some(p)
}

#[test]
fn build_wires_shipped_launcher() {
    let Some(dir) = launcher() else {
        eprintln!("skip: game drive not mounted");
        return;
    };
    let raw = std::fs::read(dir.join("profile.lsf")).unwrap();
    let profile = parse(&decode_cp1251(&raw)).expect("parse shipped profile.lsf");

    // Real wiring + real TGA decode; no event loop, no launch, no sound.
    let (win, _text) = startup::app::build(&profile, &dir).expect("build() returns Ok");

    assert_eq!(win.hotspots.len(), 6, "6 profile hotspots wired");
    assert_eq!(
        (win.background.w, win.background.h),
        (556, 487),
        "background = images/main.tga (556×487)"
    );
}
