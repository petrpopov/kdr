//! ORACLE: parse the SHIPPED Launcher/profile.lsf and assert its exact model.
//! Ground truth = the file itself (constants hand-verified from spec §2). Skips if drive absent.
use startup::lsf::{parse, ActionFlags};
use startup::strres::decode_cp1251;

fn launcher() -> Option<std::path::PathBuf> {
    let p = std::path::PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster/Launcher");
    p.exists().then_some(p)
}

#[test]
fn shipped_profile_parses_exactly() {
    let Some(dir) = launcher() else {
        eprintln!("skip: game drive not mounted");
        return;
    };
    let raw = std::fs::read(dir.join("profile.lsf")).unwrap();
    let p = parse(&decode_cp1251(&raw)).expect("parse shipped profile.lsf");

    // options
    assert_eq!(
        p.options.registry.install,
        "SOFTWARE\\MiST land\\PowerOfLawMissions"
    );
    assert_eq!(p.options.no_run_if_present.len(), 2);

    // background: region bbox == main.tga (556×487)
    let maxx = p.background.region.iter().map(|r| r.0).max().unwrap();
    let maxy = p.background.region.iter().map(|r| r.1).max().unwrap();
    assert_eq!((maxx + 1, maxy + 1), (556, 487));
    assert_eq!(p.background.image, "images/main.tga");
    assert_eq!(p.background.sound, "sounds/autorun.wav");

    // 6 hotspots, exact rects/paths/actions
    assert_eq!(p.hotspots.len(), 6);
    let by_rect = |r: (i32, i32, i32, i32)| p.hotspots.iter().find(|h| h.rect == r).unwrap();
    assert_eq!(
        by_rect((44, 334, 188, 363)).exec.as_ref().unwrap().path,
        "options.exe"
    );
    assert_eq!(
        by_rect((44, 266, 188, 308)).exec.as_ref().unwrap().path,
        "http://www.reality413.ru"
    );
    assert_eq!(
        by_rect((522, 74, 547, 102)).exec.as_ref().unwrap().path,
        "http://www.catswhoplay.com"
    );
    assert_eq!(
        by_rect((44, 365, 188, 395)).exec.as_ref().unwrap().path,
        "http://paradisecracked.ru"
    );
    let game = by_rect((76, 119, 204, 176));
    assert_eq!(game.exec.as_ref().unwrap().path, "kdgame.exe");
    assert_eq!(
        game.action,
        ActionFlags {
            execute: true,
            close: true
        }
    );
    assert_eq!(
        by_rect((311, 441, 459, 487)).action,
        ActionFlags {
            execute: false,
            close: true
        }
    );

    // animation + tips
    let a = p.animation.as_ref().unwrap();
    assert_eq!((a.delay, a.origin, a.images.len()), (60, (253, 52), 7));
    let t = p.tips.as_ref().unwrap();
    assert_eq!(t.rect, (287, 263, 477, 434));
    assert_eq!(t.font.rgb, 0x0c9e4);
}

#[test]
fn sabotage_check_fails_on_wrong_constant() {
    // Guards the oracle: a wrong expected value MUST fail. We assert the real value is NOT the wrong one.
    let Some(dir) = launcher() else {
        return;
    };
    let raw = std::fs::read(dir.join("profile.lsf")).unwrap();
    let p = parse(&decode_cp1251(&raw)).unwrap();
    assert_ne!(p.hotspots.len(), 5); // there are exactly 6; 5 would be a silent parse loss
}
