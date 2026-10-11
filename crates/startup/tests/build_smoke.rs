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

    // Real wiring + real TGA decode; no event loop, no launch, no sound. Install probe:
    // we ARE the install (default) — the shipped profile has no live `disable`, so all
    // hotspots stay Normal.
    let probe = startup::gate::AssumeInstalled { marker: None };
    let (win, _text) = startup::app::build(&profile, &dir, &probe).expect("build() returns Ok");

    assert_eq!(
        win.hotspots.len(),
        7,
        "6 profile hotspots wired + the port's GitHub link (app::port_link)"
    );
    assert_eq!(win.labels.len(), 1, "port link line");
    assert_eq!(
        (win.background.w, win.background.h),
        (556, 487),
        "background = images/main.tga (556×487)"
    );
}

/// Hotspot exes must resolve against the SHIPPED layout: `options.exe`/`kdgame.exe` are game
/// ROOT files, `Launcher/` only holds the skin {ДАН}. (The alias target `kdr` is a deployment
/// concern — its absence is reported as a launch error, not substituted here.)
#[test]
fn shipped_layout_resolves_targets_from_game_root() {
    let Some(dir) = launcher() else {
        eprintln!("skip: game drive not mounted");
        return;
    };
    let root = startup::launch::game_root(&dir);
    assert_eq!(
        root,
        dir.parent().unwrap(),
        "game root = parent of Launcher/"
    );
    assert!(
        root.join("Options.exe").exists(),
        "Options.exe at game root"
    );
    assert!(root.join("kdgame.exe").exists(), "kdgame.exe at game root");

    let raw = std::fs::read(dir.join("profile.lsf")).unwrap();
    let profile = parse(&decode_cp1251(&raw)).unwrap();
    let aliases = startup::app::default_aliases();
    let exe_hotspots = profile
        .hotspots
        .iter()
        .filter_map(|h| h.exec.as_ref())
        .filter(|e| !e.path.starts_with("http"));
    for e in exe_hotspots {
        let aliased = aliases.contains_key(&e.path);
        let r = startup::launch::resolve(e, &root, &aliases);
        match r {
            startup::launch::Resolved::Spawn { program, .. } => {
                if aliased {
                    // kdgame.exe → our `kdr` binary: a DEPLOYMENT gap when absent — the
                    // launcher must then fail loudly (launch error), never substitute.
                    eprintln!(
                        "aliased {} → {} (exists: {})",
                        e.path,
                        program.display(),
                        program.exists()
                    );
                } else {
                    assert!(
                        program.exists(),
                        "{} resolves to existing {} — else the launcher button dies silently",
                        e.path,
                        program.display()
                    );
                }
            }
            other => panic!("exe hotspot resolved to {other:?}"),
        }
    }
}
