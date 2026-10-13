//! Golden-corpus oracle: parse the 8 real `.seng` (hermetic fixtures) and assert
//! the structured model. Deep-asserts the 13 blocks of the 4 small files;
//! count/name/category asserts for the rest; sabotage + freshness checks.

use muffle::script::{parse_str, Category, SoundDef};

fn fixture(name: &str) -> String {
    let p = format!("{}/tests/fixtures/seng/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("read {p}: {e}"));
    String::from_utf8_lossy(&bytes).into_owned()
}

fn parse_fixture(name: &str) -> Vec<SoundDef> {
    parse_str(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn sound_seng_deep() {
    let d = parse_fixture("sound.seng");
    assert_eq!(d.len(), 6);
    let bullet = &d[0];
    assert_eq!(bullet.name, "bullet");
    assert_eq!(bullet.category, Category::Effect);
    assert_eq!(bullet.file.as_deref(), Some("sounds/weapons/bullet.wav"));
    assert_eq!(bullet.distance, Some((20.0, 100.0)));
    assert!(bullet.spatial && bullet.repeat.is_none());
    assert_eq!(bullet.volume, 1.0);
    let fiery = &d[1];
    assert_eq!(fiery.name, "fierytrace");
    assert_eq!(fiery.repeat, Some(-1));
    assert!(fiery.loops());
    assert_eq!(fiery.file.as_deref(), Some("sounds/weapons/rockfly.wav"));
    let fin = &d[3];
    assert_eq!(fin.name, "finallevel");
    assert!(!fin.spatial);
    assert_eq!(fin.distance, None);
    assert_eq!(d[4].file.as_deref(), Some("sounds/explosions/expl_01.wav"));
    assert_eq!(d[5].name, "orbitalstation");
}

#[test]
fn debug_seng_deep() {
    let d = parse_fixture("debug.seng");
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].category, Category::Debug);
    assert_eq!(d[0].name, "dbg_fire_looped");
    assert_eq!(d[0].file.as_deref(), Some("sounds/readyeffects/fire.wav"));
    assert_eq!(d[0].distance, Some((24.0, 100.0)));
    assert_eq!(d[0].repeat, Some(-1));
}

#[test]
fn logic_seng_deep() {
    let d = parse_fixture("logic.seng");
    assert_eq!(d.len(), 3);
    // logic_2d has NO file — supplied at call time (the variant string).
    assert_eq!(d[0].name, "logic_2d");
    assert_eq!(d[0].file, None);
    assert!(!d[0].spatial);
    assert_eq!(d[1].file.as_deref(), Some("sounds/Interface/no.wav")); // case preserved
    assert_eq!(
        d[2].file.as_deref(),
        Some("sounds/Interface/leveluplast.wav")
    );
}

#[test]
fn effects_seng_deep() {
    let d = parse_fixture("effects.seng");
    assert_eq!(d.len(), 3);
    let amb = &d[0];
    assert_eq!(amb.category, Category::Ambient);
    assert_eq!(amb.name, "amb_onetime");
    assert_eq!(amb.repeat, Some(0)); // `repeat 0` = play once
    assert!(!amb.loops());
    assert!(amb.spatial); // explicit use3D
    assert_eq!(d[2].name, "looping");
    assert!(d[2].loops());
}

#[test]
fn gamelevel_character_music_interface_shape() {
    let g = parse_fixture("gamelevel.seng");
    assert_eq!(g.len(), 6);
    // 3 file-less 3D templates + 2d ambients; degenerate distance kept as-is
    let l2d = g.iter().find(|d| d.name == "lodinamic2d").unwrap();
    assert_eq!(l2d.category, Category::Ambient);
    assert_eq!(l2d.distance, Some((15.0, 9.0))); // min > max, parsed verbatim
    assert_eq!(l2d.repeat, Some(0));
    assert!(!l2d.spatial);
    assert!(g.iter().all(|d| d.file.is_none()));

    let c = parse_fixture("character.seng");
    assert_eq!(c.len(), 4);
    assert!(c
        .iter()
        .all(|d| d.category == Category::Speech && d.file.is_none()));
    let cc2d = c.iter().find(|d| d.name == "charactercycled2d").unwrap();
    assert_eq!(cc2d.distance, Some((20.0, 49.0)));
    assert!(cc2d.loops() && !cc2d.spatial);

    let m = parse_fixture("music.seng");
    assert_eq!(m.len(), 6);
    assert!(m
        .iter()
        .all(|d| d.category == Category::Theme && d.loops() && !d.spatial));
    let logo = m.iter().find(|d| d.name == "MIST_LOGO").unwrap();
    assert_eq!(logo.file.as_deref(), Some("sounds/mp3/mist.wav")); // themes can be WAV

    let i = parse_fixture("interface.seng");
    assert_eq!(i.len(), 23);
    let themes: Vec<_> = i.iter().filter(|d| d.category == Category::Theme).collect();
    assert_eq!(themes.len(), 2);
    let mm = i.iter().find(|d| d.name == "MAINMENU").unwrap();
    assert_eq!(mm.file.as_deref(), Some("sounds/themes/nightcity.ogg"));
    assert!(mm.spatial); // no no3D in the block — spatial default kept; themes force no3D at PLAY time
    let common = i.iter().find(|d| d.name == "COMMON").unwrap();
    assert_eq!(common.file.as_deref(), Some("bad.wav")); // broken ref shipped in the game
    assert_eq!(
        i.iter().filter(|d| d.category == Category::Effect).count(),
        21
    );
}

#[test]
fn whole_corpus_totals() {
    let files = [
        ("character.seng", 4),
        ("debug.seng", 1),
        ("effects.seng", 3),
        ("gamelevel.seng", 6),
        ("interface.seng", 23),
        ("logic.seng", 3),
        ("music.seng", 6),
        ("sound.seng", 6),
    ];
    let mut total = 0;
    for (f, n) in files {
        let d = parse_fixture(f);
        assert_eq!(d.len(), n, "{f}");
        // names unique within a file
        let mut names: Vec<_> = d.iter().map(|x| x.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), d.len(), "{f}: duplicate block names");
        total += d.len();
    }
    assert_eq!(total, 52);
}

#[test]
fn sabotage_mutated_corpus_must_fail() {
    let good = fixture("sound.seng");
    let no_brace = good.replacen('}', " ", 1);
    assert!(parse_str(&no_brace).is_err(), "dropping `}}` must fail");
    let no_semi = good.replacen(';', " ", 1);
    assert!(parse_str(&no_semi).is_err(), "dropping `;` must fail");
}

/// Env-gated freshness: fixtures must be byte-identical to the real game files.
#[test]
fn fixtures_match_real_data_when_mounted() {
    let Some(root) =
        kdr_test_paths::game_subdir("KDR_SENG_DIR", "Data_unpacked/kdr_scripts/Scripts/Sound")
    else {
        return;
    };
    let root = root.to_string_lossy().into_owned();
    if !std::path::Path::new(&root).is_dir() {
        eprintln!("skip: {root} not mounted");
        return;
    }
    for f in [
        "character.seng",
        "debug.seng",
        "effects.seng",
        "gamelevel.seng",
        "interface.seng",
        "logic.seng",
        "music.seng",
        "sound.seng",
    ] {
        let real = std::fs::read(format!("{root}/{f}")).unwrap();
        let fix = std::fs::read(format!(
            "{}/tests/fixtures/seng/{f}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        assert_eq!(
            real, fix,
            "{f}: fixture is stale — recopy from the game data"
        );
    }
}
