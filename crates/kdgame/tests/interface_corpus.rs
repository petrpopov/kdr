//! Corpus gate for the widget engine: parse EVERY shipped `Scripts/interface` table and assert
//! measured totals.
//!
//! A synthetic test proves the parser reads what the test author wrote down. This one proves it
//! reads what the game ships — and the numbers below are measurements, not expectations: if a
//! future change loses a widget class, drops a polygon or stops resolving a tip, the count moves
//! and this fails.
//!
//! The corpus is in TWO directories, and the project's own notes have been wrong about that:
//!
//! * `Data_unpacked/kdr_scripts/Scripts/interface` — 43 files, KDR's own;
//! * `Data_unpacked/datavz/Scripts/Interface` — 33 more, from the stock game underneath.
//!
//! They do not overlap by name, but they are NOT one homogeneous set: 15 of the `datavz` files use
//! an older `Lagoon Name | Lagoon Class | Left | Top | …` schema that `sub_48B4D0` cannot read at
//! all, and 12 files across both are auxiliary tables with their own shapes (`Tips.txt`,
//! `Flags.txt`, `InventorySlots.txt`, `Cursors.txt`, …). 49 are screens.
//!
//! Env-gated: without the proprietary data the whole file skips.

use kdgame::logic::interface::{Body, InterfaceError, Link, Screen, Table, WidgetKind};
use kdgame::logic::str_res::StringTable;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

fn directories() -> Vec<PathBuf> {
    let root = game_dir().join("Data_unpacked");
    vec![
        root.join("kdr_scripts/Scripts/interface"),
        root.join("datavz/Scripts/Interface"),
    ]
}

/// Every `.txt` in both interface directories, sorted, or `None` when the data is not mounted.
fn corpus() -> Option<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    for directory in directories() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&directory)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "txt"))
            .collect();
        entries.sort();
        for path in entries {
            let name = path
                .file_name()
                .expect("a file")
                .to_string_lossy()
                .into_owned();
            files.push((name, std::fs::read(&path).expect("readable")));
        }
    }
    Some(files)
}

/// What every file in the corpus turned out to be.
struct Survey {
    screens: Vec<Screen>,
    auxiliary: Vec<String>,
    legacy: Vec<String>,
}

fn survey() -> Option<Survey> {
    let files = corpus()?;
    assert_eq!(files.len(), 76, "the two directories hold 43 + 33 files");
    let mut survey = Survey {
        screens: Vec::new(),
        auxiliary: Vec::new(),
        legacy: Vec::new(),
    };
    for (name, bytes) in files {
        let table = Table::parse(&name, &bytes).expect("every shipped table splits into records");
        let legacy = table
            .columns()
            .first()
            .is_some_and(|first| first.starts_with("Lagoon"));
        match Screen::from_table(&table) {
            Ok(screen) => survey.screens.push(screen),
            Err(InterfaceError::NotAScreen { .. }) if legacy => survey.legacy.push(name),
            Err(InterfaceError::NotAScreen { .. }) => survey.auxiliary.push(name),
            Err(error) => panic!("{name}: {error}"),
        }
    }
    Some(survey)
}

#[test]
fn every_shipped_interface_file_is_a_screen_an_auxiliary_table_or_a_legacy_sheet() {
    let Some(survey) = survey() else {
        return;
    };
    assert_eq!(survey.screens.len(), 49, "screens");
    assert_eq!(survey.auxiliary.len(), 12, "auxiliary tables");
    assert_eq!(survey.legacy.len(), 15, "legacy `Lagoon` sheets");

    // Naming the auxiliary tables is the point: each is a table the port has to read some other
    // way, and a file quietly falling out of "screen" into this bucket is a regression.
    assert_eq!(
        survey.auxiliary,
        [
            "CreditsTiles.txt",
            "Flags.txt",
            "HotLine.txt",
            "InventorySlots.txt",
            "Noise.txt",
            "Thunder.txt",
            "Tips.txt",
            "TradeSlots.txt",
            "Cursors.txt",
            "InventoryAreas.txt",
            "NetListbox.txt",
            "ShopAreas.txt",
        ]
    );
    // `cursors.txt` exists after all -- it lives in `datavz`, which is why the first recon pass
    // reported it missing from the 43-file half.
    assert!(survey.auxiliary.contains(&"Cursors.txt".to_owned()));
}

#[test]
fn the_nine_widget_classes_come_out_at_their_shipped_counts() {
    let Some(survey) = survey() else {
        return;
    };
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for screen in &survey.screens {
        for widget in &screen.widgets {
            *counts.entry(widget.kind.name()).or_default() += 1;
        }
    }
    assert_eq!(
        counts,
        BTreeMap::from([
            ("button", 67),
            ("edit", 4),
            ("multiedit", 1),
            ("slider", 10),
            ("static", 132),
            ("text", 72),
            ("textbox", 13),
            ("widget", 64),
        ])
    );
    assert_eq!(counts.values().sum::<usize>(), 363, "widgets in total");
    // `dialog` is the ninth class and occurs nowhere -- the loader would skip it silently.
    assert!(!counts.contains_key("dialog"));
}

#[test]
fn every_widget_body_matches_its_class() {
    let Some(survey) = survey() else {
        return;
    };
    for screen in &survey.screens {
        for widget in &screen.widgets {
            let matches = matches!(
                (widget.kind, &widget.body),
                (WidgetKind::Widget, Body::Container)
                    | (WidgetKind::Button, Body::Button(_))
                    | (WidgetKind::Static, Body::Static(_))
                    | (WidgetKind::Text, Body::Text(_))
                    | (WidgetKind::TextBox, Body::TextBox(_))
                    | (WidgetKind::Edit, Body::Edit(_))
                    | (WidgetKind::Slider, Body::Slider(_))
                    | (WidgetKind::MultiEdit, Body::MultiEdit(_))
            );
            assert!(
                matches,
                "{}/{}: {:?} carries the wrong body",
                screen.name, widget.name, widget.kind
            );
        }
    }
}

#[test]
fn a_static_row_supplies_exactly_as_many_pictures_as_static_states_promises() {
    let Some(survey) = survey() else {
        return;
    };
    let mut promised = 0usize;
    let mut blank = 0usize;
    for screen in &survey.screens {
        for widget in &screen.widgets {
            if let Body::Static(art) = &widget.body {
                assert_eq!(
                    art.images.len(),
                    art.states as usize,
                    "{}/{}",
                    screen.name,
                    widget.name
                );
                promised += art.states as usize;
                blank += art.images.iter().filter(|path| path.is_empty()).count();
            }
        }
    }
    // The measurement that proves `static_states` is a COUNT and not a mask: 132 `static` rows
    // promise 304 pictures between them, which no reading of a bit mask produces.
    assert_eq!(promised, 304, "pictures promised by static_states");
    // 56 of those promises are empty cells -- rows that ask for 11 or 12 states in files whose
    // header stops at `static_image3`. The original hits the same wall: `sub_48BA10` builds the
    // column name with `sprintf("%s%d", ...)`, the lookup fails, and it loads nothing. Pinned so
    // a future "fix" that invents pictures here shows up as a diff.
    assert_eq!(
        blank, 56,
        "promised static_image<k> columns that are not there"
    );
}

#[test]
fn fourteen_shipped_regions_are_polygons_and_three_of_them_are_whole_screens() {
    let Some(survey) = survey() else {
        return;
    };
    let mut polygons = 0usize;
    let mut widest = 0usize;
    let mut polygon_screens = Vec::new();
    for screen in &survey.screens {
        if screen.sheet.is_polygon() {
            polygons += 1;
            widest = widest.max(screen.sheet.points().len());
            polygon_screens.push(screen.name.clone());
        }
        for widget in &screen.widgets {
            if widget.region.is_polygon() {
                polygons += 1;
                widest = widest.max(widget.region.points().len());
            }
        }
    }
    // 15, not the 14 the first recon pass reported: it measured only the 43-file half, and
    // `MonitorWindow/movepoints` in `datavz` is a four-vertex polygon wound bottom-up, which is
    // not the same thing as the rectangle over its box.
    assert_eq!(polygons, 15);
    assert_eq!(
        widest, 20,
        "the widest is JournalSheet's own 20-vertex outline"
    );
    assert_eq!(
        polygon_screens,
        ["DatabaseSheet", "JournalSheet", "NewsSheet"],
        "three screens are authored as polygons themselves"
    );
}

#[test]
fn there_is_no_single_interface_resolution() {
    let Some(survey) = survey() else {
        return;
    };
    let sheets: BTreeSet<(i32, i32, i32, i32)> = survey
        .screens
        .iter()
        .map(|screen| screen.sheet.bounds())
        .collect();
    assert_eq!(sheets.len(), 25, "distinct screen sheets");

    let by_name: BTreeMap<&str, (i32, i32, i32, i32)> = survey
        .screens
        .iter()
        .map(|screen| (screen.name.as_str(), screen.sheet.bounds()))
        .collect();
    assert_eq!(by_name["GameScreen"], (0, 0, 640, 480));
    assert_eq!(by_name["MainMenu"], (0, 0, 800, 600));
    assert_eq!(by_name["InventoryScreen"], (0, 0, 800, 600));
    assert_eq!(by_name["JournalScreen"], (0, 0, 713, 574));
    assert_eq!(by_name["PersonMonitor"], (0, 0, 108, 56));
    // Five screens do not even start at the origin.
    assert_eq!(by_name["Audio"], (55, 78, 417, 366));
    assert_eq!(by_name["VehicleMonitor"], (485, 0, 639, 66));
    assert_eq!(
        survey
            .screens
            .iter()
            .filter(|screen| screen.sheet.bounds().0 != 0 || screen.sheet.bounds().1 != 0)
            .count(),
        18,
        "screens whose sheet does not even start at the origin"
    );
}

#[test]
fn anchors_are_recorded_only_where_the_data_asks_for_them() {
    let Some(survey) = survey() else {
        return;
    };
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut anchored = 0usize;
    for screen in &survey.screens {
        anchored += screen.anchors.len();
        for widget in &screen.widgets {
            let name = match widget.link {
                Link::None => continue,
                Link::LeftTop => "left_top",
                Link::LeftBottom => "left_bottom",
                Link::RightTop => "right_top",
                Link::RightBottom => "right_bottom",
                Link::Center => "center",
            };
            *counts.entry(name).or_default() += 1;
        }
    }
    assert_eq!(
        counts,
        BTreeMap::from([
            ("center", 4),
            ("left_bottom", 37),
            ("left_top", 17),
            ("right_bottom", 10),
            ("right_top", 3),
        ])
    );
    assert_eq!(anchored, 71, "registered anchors");
    // ...against 363 widgets: the anchor is the exception, and an empty `link` is not registered.
    assert_eq!(
        survey
            .screens
            .iter()
            .map(|screen| screen.widgets.len())
            .sum::<usize>()
            - anchored,
        292
    );

    // The HUD is what the mechanism exists for: it is authored at 640x480 and pinned by corners.
    let hud = survey
        .screens
        .iter()
        .find(|screen| screen.name == "GameScreen")
        .expect("GameScreen");
    assert_eq!(hud.anchors.len(), 40);
    assert!(hud
        .anchors
        .iter()
        .all(|(_, link)| matches!(link, Link::LeftBottom | Link::RightBottom)));
    // ...while the inventory, authored at 800x600, has none at all.
    let inventory = survey
        .screens
        .iter()
        .find(|screen| screen.name == "InventoryScreen")
        .expect("InventoryScreen");
    assert!(inventory.anchors.is_empty());

    // Nothing has been moved: the applied size is still the constructor's seed.
    for screen in &survey.screens {
        assert_eq!(screen.applied_size, (640, 480), "{}", screen.name);
    }
}

#[test]
fn every_tip_that_is_a_key_resolves_and_the_ones_that_do_not_are_all_in_the_map_screens() {
    let Some(mut survey) = survey() else {
        return;
    };
    let path = game_dir().join("Data_unpacked/kdr_scripts/Scripts/Logic/str_res.txt");
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let strings = StringTable::parse("str_res.txt", &bytes).expect("str_res.txt parses");

    let mut keys = BTreeSet::new();
    let mut unresolved: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for screen in &survey.screens {
        for widget in &screen.widgets {
            let Some(tip) = &widget.tip else { continue };
            keys.insert(tip.clone());
            if strings.get(tip).is_empty() {
                unresolved
                    .entry(screen.name.clone())
                    .or_default()
                    .insert(tip.clone());
            }
        }
    }
    assert_eq!(keys.len(), 71, "distinct tip cells");
    assert_eq!(
        keys.iter()
            .filter(|key| !strings.get(key).is_empty())
            .count(),
        43,
        "tips that really are str_res keys"
    );

    // The other 28 are literal Russian text, and every one of them is on a map screen. Через
    // `sub_5230E0` they resolve to the EMPTY STRING -- the original shows no tip there at all.
    let unresolved_total: usize = unresolved.values().map(BTreeSet::len).sum();
    assert_eq!(unresolved_total, 28);
    assert_eq!(
        unresolved.keys().cloned().collect::<Vec<_>>(),
        ["MapEpisode1", "MapEpisode2", "MapEpisode3", "MapEpisode4"]
    );
    assert!(
        unresolved
            .values()
            .flatten()
            .all(|tip| !tip.is_ascii() && tip.contains(' ') || !tip.is_ascii()),
        "every unresolved tip is literal text, not a mistyped key"
    );

    // And resolving really does blank them, which is the behaviour of `sub_5230E0`.
    for screen in &mut survey.screens {
        screen.resolve_tips(&strings);
    }
    let map = survey
        .screens
        .iter()
        .find(|screen| screen.name == "MapEpisode1")
        .expect("MapEpisode1");
    assert!(map
        .widgets
        .iter()
        .filter(|widget| widget.tip.is_some())
        .all(|widget| widget.tip.as_deref() == Some("")));
}

#[test]
fn every_text_bearing_widget_names_a_font_the_game_ships() {
    let Some(survey) = survey() else {
        return;
    };
    let mut fonts: BTreeMap<String, usize> = BTreeMap::new();
    for screen in &survey.screens {
        for widget in &screen.widgets {
            let style = match &widget.body {
                Body::Text(style)
                | Body::TextBox(kdgame::logic::interface::TextBox { style, .. }) => style,
                Body::Edit(edit) | Body::MultiEdit(edit) => &edit.style,
                _ => continue,
            };
            if !style.font.is_empty() {
                *fonts.entry(style.font.clone()).or_default() += 1;
            }
        }
    }
    assert_eq!(
        fonts.keys().cloned().collect::<Vec<_>>(),
        ["biggest", "courier9", "mila_b", "mila_s", "msg_b", "msg_s", "oskar", "smallest",]
    );
    let fonts_dir = game_dir().join("Data_unpacked/kdr_scripts/Fonts");
    if fonts_dir.is_dir() {
        for name in fonts.keys() {
            assert!(
                fonts_dir.join(format!("{name}.mlf")).is_file(),
                "{name}.mlf is named by a widget but not shipped"
            );
        }
    }
}

#[test]
fn hit_testing_a_shipped_screen_finds_its_widgets() {
    let Some(survey) = survey() else {
        return;
    };
    // Probe every widget at the top-left corner of its own bounding box. A rectangle answers; a
    // polygon need not, and neither need a widget that sticks out of a polygon SHEET -- and both
    // exceptions are named below rather than waved away.
    let mut probed = 0usize;
    let mut missed = Vec::new();
    for screen in &survey.screens {
        let (origin_x, origin_y) = screen.origin();
        for widget in &screen.widgets {
            let (left, top, right, bottom) = widget.region.bounds();
            if right <= left || bottom <= top {
                continue; // a genuinely empty region; there are a few
            }
            probed += 1;
            if screen.hit_test(left + origin_x, top + origin_y).is_none() {
                missed.push(format!("{}/{}", screen.name, widget.name));
            }
        }
    }
    assert_eq!(probed, 359, "widgets with a usable region");
    assert_eq!(
        missed,
        [
            // Its own corner is outside the sheet's 16/20/10-vertex outline -- see below.
            "DatabaseSheet/section",
            // Six polygons whose bounding-box corner is simply not part of the shape.
            "GameScreen/metal",
            "JournalScreen/database",
            "JournalScreen/journal",
            "JournalScreen/navigation",
            "JournalScreen/down",
            "JournalScreen/left",
            "JournalSheet/entry_number",
            "NewsSheet/channel",
        ],
        "the corners the original would not route a click to either"
    );

    // The three misses that are NOT polygons are the interesting ones: on the three screens whose
    // SHEET is a polygon, some rectangular widgets hang outside that outline, and `sub_4BAA50`
    // rejects the point at the screen before it ever looks at a child. Not a parser bug -- the
    // shipped data really is shaped like that.
    for name in [
        "DatabaseSheet/section",
        "JournalSheet/entry_number",
        "NewsSheet/channel",
    ] {
        let (screen_name, widget_name) = name.split_once('/').expect("name");
        let screen = survey
            .screens
            .iter()
            .find(|screen| screen.name == screen_name)
            .expect("screen");
        let widget = screen.widget(widget_name).expect("widget");
        assert!(!widget.region.is_polygon(), "{name} is a plain rectangle");
        assert!(
            screen.sheet.is_polygon(),
            "{screen_name}'s sheet is a polygon"
        );
        let (origin_x, origin_y) = screen.origin();
        let (left, top, _, _) = widget.region.bounds();
        assert!(!screen.sheet.contains(left + origin_x, top + origin_y));
    }
}

/// ⭐ W2 спеки script-coverage: звуковые колонки виджетов — корпус-гейт проводки
/// `button_sound_*`/`static_sound_click` в хотспоты меню.
///
/// Все числа — измерения по 43 листам `kdr_scripts/Scripts/interface` (половина `datavz`
/// звуковых колонок не несёт). Каждое непустое имя обязано быть `effect`-блоком шипнутого
/// `interface.seng` — так кнопка зовёт звук по имени блока (`sub_48AF60` → `sub_4BD680`),
/// и опечатка в листе осталась бы навсегда неслышной, если бы этот тест её не ловил.
#[test]
fn widget_sound_columns_come_out_at_their_shipped_counts() {
    let Some(survey) = survey() else {
        return;
    };
    // Только 43 листа KDR: `survey()` смешивает оба оверлея, а звуками несёт лишь kdr-половина.
    let mut buttons_with_a_sound = 0usize;
    let mut buttons_with_all_three = 0usize;
    let mut statics_with_click = 0usize;
    let mut names = BTreeSet::new();
    for screen in &survey.screens {
        let in_kdr_half = directories()[0]
            .join(format!("{}.txt", screen.name))
            .is_file();
        if !in_kdr_half {
            continue;
        }
        for widget in &screen.widgets {
            match &widget.body {
                Body::Button(button) => {
                    let filled = button
                        .sounds
                        .iter()
                        .filter(|sound| !sound.is_empty())
                        .count();
                    if filled > 0 {
                        buttons_with_a_sound += 1;
                    }
                    if filled == 3 {
                        buttons_with_all_three += 1;
                    }
                    names.extend(
                        button
                            .sounds
                            .iter()
                            .filter(|sound| !sound.is_empty())
                            .cloned(),
                    );
                }
                Body::Static(art) => {
                    if art.sound.is_some() {
                        statics_with_click += 1;
                        names.extend(art.sound.iter().cloned());
                    }
                }
                _ => {}
            }
        }
    }
    assert_eq!(
        buttons_with_a_sound, 31,
        "кнопок хотя бы с одним button_sound_*"
    );
    assert_eq!(buttons_with_all_three, 12, "кнопок со всеми тремя слотами");
    assert_eq!(statics_with_click, 36, "статиков с static_sound_click");

    // Все 17 имён — блоки interface.seng (данные, не предположение).
    let seng_path = game_dir().join("Data_unpacked/kdr_scripts/Scripts/Sound/interface.seng");
    let Ok(seng) = std::fs::read_to_string(&seng_path) else {
        eprintln!("skipping: interface.seng is not mounted");
        return;
    };
    let blocks: BTreeSet<&str> = seng
        .lines()
        .filter_map(|line| line.trim().strip_prefix("effect "))
        .map(|rest| rest.trim_end())
        .collect();
    for name in &names {
        assert!(
            blocks.contains(name.as_str()),
            "{name} назван листом, но такого effect-блока в interface.seng нет"
        );
    }
    assert_eq!(names.len(), 17, "различных звуковых имён в корпусе");
}

/// ⭐ M8.4: the shipped HUD really becomes a draw list, at a resolution it was not authored for.
///
/// This is the corpus gate for the DRAWING half. Everything it asserts is a measurement over
/// `Scripts/interface/GameScreen.txt` and the real `pictures/interface/GameScreen/*.tga`:
///
/// * the anchor moves the two frames onto the two corners of a 1280x720 window and nowhere else;
/// * every picture the table names decodes, and the count is exact;
/// * the shipped HUD at its constructed state draws exactly its two frames — 20 of its 35
///   `static` rows leave `static_image0` blank, so state 0 is genuinely nothing;
/// * `Static::SetState` to a state whose column IS filled makes that picture appear.
#[test]
fn the_shipped_hud_becomes_a_clipped_draw_list_at_any_resolution() {
    use kdgame::level::ui::{screen_assets, UiBuilder, UiResources};
    use kdgame::logic::screens::{apply_anchors, set_static_state};

    let directory = game_dir().join("Data_unpacked/kdr_scripts/Scripts/interface");
    let Ok(bytes) = std::fs::read(directory.join("GameScreen.txt")) else {
        eprintln!("skipping: no game data");
        return;
    };
    let mut screen = Screen::parse("GameScreen.txt", &bytes).expect("GameScreen parses");
    // FORTY widgets, not the 41 `docs/audit/m8/recon-screens.md` §4.2 counted.
    assert_eq!(screen.widgets.len(), 40);
    assert_eq!(screen.sheet.bounds(), (0, 0, 640, 480));
    // 35 `left_bottom` + 5 `right_bottom` -- EVERY widget of the HUD is anchored, and not one to
    // any other corner.
    assert_eq!(screen.anchors.len(), 40);
    let right: Vec<&str> = screen
        .anchors
        .iter()
        .filter(|(_, link)| *link == Link::RightBottom)
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        right,
        [
            "metal2",
            "message_control",
            "message_down",
            "message_up",
            "journal"
        ]
    );

    let referenced = screen_assets(&screen);
    // 48 distinct `.tga` files; the 49th picture cell in the table is `binks-kdr/sign.bik`, which
    // is a video, is the only one of the 49 that is not on disk at all, and is deliberately not
    // offered to the texture loader.
    assert_eq!(referenced.pictures.len(), 48);
    assert!(referenced
        .pictures
        .iter()
        .all(|path| path.starts_with("pictures/interface/GameScreen/")));
    // Two faces, both named by `text` rows: the shot-cost numbers and the ammo caption.
    assert_eq!(
        referenced
            .fonts
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["mila_s", "oskar"]
    );

    // Through the real overlay index, so this exercises the path the running game uses.
    let assets = kdgame::shell::Assets::new(game_dir());
    let mut resources = UiResources::new();
    for logical in &referenced.pictures {
        let image = assets
            .texture_rgba(logical)
            .unwrap_or_else(|error| panic!("{logical}: {error}"));
        resources.insert_picture(logical, image);
    }
    assert_eq!(resources.picture_count(), 48);

    // A window twice the authored height and double the width: dx = 640, dy = 240.
    apply_anchors(&mut screen, 1280, 720);
    assert_eq!(screen.sheet.bounds(), (0, 0, 1280, 720));
    assert_eq!(
        screen.widget("metal").expect("metal").region.bounds(),
        (0, 253, 355, 720),
        "the frame rides the BOTTOM edge, and only the bottom"
    );
    assert_eq!(
        screen.widget("metal2").expect("metal2").region.bounds(),
        (1232, 598, 1280, 720),
        "and the right-hand frame rides the bottom-RIGHT corner"
    );

    let mut builder = UiBuilder::new(&resources);
    builder.screen(&screen, [0, 0, 1280, 720]);
    assert!(
        builder.missing().is_empty(),
        "every picture resolved, and no FACE was even asked for: all five `text` rows ship an \
         empty `text_text`, so the game fills them at runtime ({:?})",
        builder.missing()
    );
    let frame = builder.finish();
    // The HUD as its constructor leaves it: the two frames plus the three widgets that DO name a
    // state-0 picture (`reload`, `up_arrow`, `down_arrow`). Every other row is a `static` whose
    // `static_image0` column is empty -- the game fills those by calling `SetState` once a soldier
    // is selected -- or a `text` with an empty `text_text`.
    assert_eq!(frame.counts(), (5, 0));
    assert_eq!(frame.textures.len(), 5);
    let drawn: Vec<&str> = frame
        .quads
        .iter()
        .map(|quad| frame.textures[quad.texture].key.as_str())
        .collect();
    assert_eq!(
        drawn,
        [
            "pictures/interface/GameScreen/metal.tga",
            "pictures/interface/GameScreen/metal2.tga",
            "pictures/interface/GameScreen/reload_s.tga",
            "pictures/interface/GameScreen/inv_up_s.tga",
            "pictures/interface/GameScreen/inv_down_s.tga",
        ],
        "and in TABLE ORDER: the child list draws head first, so the tail lies on top"
    );
    assert_eq!(frame.quads[0].dst, [0, 253, 355, 720]);
    assert_eq!(
        frame.quads[0].src,
        [0, 0, 355, 467],
        "metal.tga is 360 wide and its polygon's box is 355: CLIPPED, never squeezed"
    );
    assert_eq!(frame.quads[1].dst, [1232, 598, 1280, 720]);
    assert_eq!(
        frame.quads[1].src,
        [0, 0, 48, 122],
        "metal2.tga fits exactly"
    );

    // ...and the moment the game selects a soldier and calls `SetState`, the buttons appear.
    for (name, state) in [("run", 1), ("sit", 1), ("endturn", 1), ("menu", 1)] {
        assert!(
            set_static_state(screen.widget_mut(name).expect(name), state),
            "{name} has a picture for state {state}"
        );
    }
    let mut builder = UiBuilder::new(&resources);
    builder.screen(&screen, [0, 0, 1280, 720]);
    let frame = builder.finish();
    assert_eq!(frame.counts(), (9, 0), "four more pictures on screen");
}

/// ⭐ M8 block 4: the four shipped sheets become a LIVING `GameScreen` — `sub_461C70` and every
/// setter the running game calls on what it built.
///
/// The previous test proves the HUD becomes pictures. This one proves the pictures MOVE: a body
/// with a weapon lights its own buttons, fills its own numbers and puts an icon in the frame, and
/// with nothing selected the whole panel greys out again — the two halves of `sub_571D00` and
/// `sub_56BEC0`.
#[test]
fn the_shipped_hud_shows_a_selected_body_and_greys_out_without_one() {
    use kdgame::level::hud::{Hud, HudHit, HudState, MonitorRow, PortraitState, SelectedBody};

    let directory = game_dir().join("Data_unpacked/kdr_scripts/Scripts/interface");
    let sheet = |stem: &str| -> Option<Screen> {
        let bytes = std::fs::read(directory.join(format!("{stem}.txt"))).ok()?;
        Some(Screen::parse(&format!("{stem}.txt"), &bytes).expect("parses"))
    };
    let (Some(screen), Some(monitor), Some(message)) = (
        sheet("GameScreen"),
        sheet("PersonMonitor"),
        sheet("MessageWindow"),
    ) else {
        eprintln!("skipping: no game data");
        return;
    };
    let vehicle = sheet("VehicleMonitor");
    let mut hud = Hud::new(screen, &monitor, message, vehicle.as_ref());

    let state_of = |hud: &Hud, name: &str| match hud.screen.widget(name).map(|widget| &widget.body)
    {
        Some(Body::Static(art)) => art.state,
        _ => usize::MAX,
    };
    let text_of = |screen: &Screen, name: &str| match screen.widget(name).map(|w| &w.body) {
        Some(Body::Text(style)) => style.text.clone(),
        Some(Body::TextBox(box_)) => box_.style.text.clone(),
        _ => String::new(),
    };

    let armed = HudState {
        selected: Some(SelectedBody {
            // `sub_515D60` per zone: an untouched body reads 0 everywhere, which is threshold 1.
            wounds: [0, 0, 7, 20],
            effects: 0b110,
            running: true,
            crouching: false,
            can_run: true,
            can_crouch: true,
            sticky_use: false,
            sticky_hack: false,
            fast_access: false,
            weapon_icon: Some("weapons/maca".to_owned()),
            ammo_text: "Стандартный патрон".to_owned(),
            shot_costs: [Some(12), Some(4), None],
            active_is_weapon: true,
            fire_mode: 0,
            current_mp: 59,
            can_reload: false,
        }),
        monitors: vec![MonitorRow {
            body: 14,
            health: 20,
            max_health: 20,
            movepoints: 59,
            max_movepoints: 59,
            selected: true,
            sys_name: String::new(),
            portrait: PortraitState::Normal,
            in_vehicle: false,
            levelup: false,
            in_panic: false,
            in_movement: false,
        }],
        in_combat: true,
        roofs_hidden: false,
        visibility_shown: false,
        messages: vec!["дверь: нужен ключ".to_owned()],
        message_extent_px: 265,
        vehicles: Vec::new(),
        clock_seconds: 0.0,
    };
    hud.sync(&armed);

    // The four silhouettes, on the four shipped `static_states = 4` rows: 0 and 0 wounds are
    // threshold 1, 7 is 3, and 20 is the counter's own state 4 -- which does not exist, so
    // `Static::SetState` refuses it and the widget keeps the 1 the previous `sync` left.
    assert_eq!(state_of(&hud, "head"), 1);
    assert_eq!(state_of(&hud, "body"), 1);
    assert_eq!(state_of(&hud, "hands"), 3);
    assert_eq!(
        state_of(&hud, "legs"),
        0,
        "state 4 is out of range and refused"
    );
    // The mask, bit by bit: 0b110 is shock and flame, not electric.
    assert_eq!(state_of(&hud, "electric"), 0);
    assert_eq!(state_of(&hud, "shock"), 1);
    assert_eq!(state_of(&hud, "flame"), 1);

    assert_eq!(state_of(&hud, "run"), 1, "running");
    assert_eq!(state_of(&hud, "aimshot"), 1, "the selected fire mode");
    assert_eq!(
        state_of(&hud, "autoshot"),
        2,
        "a pistol has no burst -- grey"
    );
    assert_eq!(text_of(&hud.screen, "aimshot_mp"), "12");
    assert_eq!(text_of(&hud.screen, "snapshot_mp"), "4");
    assert_eq!(text_of(&hud.screen, "autoshot_mp"), "");
    assert_eq!(text_of(&hud.screen, "ammo_desc"), "Стандартный патрон");
    assert_eq!(
        hud.screen
            .widget("weapon_icon")
            .expect("weapon_icon")
            .image
            .as_deref(),
        Some("pictures/interface/inventory/weapons/maca.tga")
    );
    assert_eq!(text_of(&hud.monitors[0], "movepoints"), "59");
    assert_eq!(text_of(&hud.monitors[0], "maxmovepoints"), "59");
    assert_eq!(text_of(&hud.monitors[0], "maxhealth"), "20");

    // ⭐ ≙ `sub_4682A0` (`0x468323..0x468355`) на ШИПНУТОМ `PersonMonitor.txt`: боя нет — оба поля
    // очков действия показывают литерал `"--"` (`0x686014` = `2d 2d 00`), а здоровье, чьи ветки
    // режим не проверяют вовсе, остаётся числом.
    let peace = HudState {
        in_combat: false,
        ..armed.clone()
    };
    hud.sync(&peace);
    assert_eq!(text_of(&hud.monitors[0], "movepoints"), "--");
    assert_eq!(text_of(&hud.monitors[0], "maxmovepoints"), "--");
    assert_eq!(
        text_of(&hud.monitors[0], "health"),
        "20",
        "HP не маскируется"
    );
    assert_eq!(text_of(&hud.monitors[0], "maxhealth"), "20");
    hud.sync(&armed);
    assert_eq!(text_of(&hud.monitors[0], "movepoints"), "59", "и обратно");
    assert_eq!(
        text_of(&hud.message_text, "message_box"),
        "дверь: нужен ключ"
    );

    // A price the body cannot pay turns red -- `sub_55E4B0`'s two literals.
    let poor = HudState {
        selected: armed.selected.clone().map(|mut body| {
            body.current_mp = 3;
            body
        }),
        ..armed.clone()
    };
    hud.sync(&poor);
    let colour = match hud.screen.widget("aimshot_mp").map(|w| &w.body) {
        Some(Body::Text(style)) => style.color,
        _ => 0,
    };
    assert_eq!(colour, kdgame::level::hud::COST_TOO_DEAR);

    // ...and `sub_56BEC0` + `sub_567990` put everything back.
    hud.sync(&HudState::default());
    assert_eq!(state_of(&hud, "run"), 2, "grey again");
    assert_eq!(state_of(&hud, "head"), 0, "hidden");
    assert_eq!(text_of(&hud.screen, "ammo_desc"), "");
    assert!(!hud.screen.widget("weapon_icon").expect("icon").visible);

    // ⭐ The `over_ui` answer itself, on the SHIPPED geometry at a real window size: dy = 240, so
    // the frame's polygon covers y 253..720 down the left edge.
    hud.sync(&armed);
    hud.layout(1280, 720);
    assert!(matches!(hud.hit_test(200, 700), Some(HudHit::Widget(_))));
    assert_eq!(hud.hit_test(640, 300), None, "the map is not the HUD");
    // The message window rides the bottom-right corner (`230,215,630,480` + (640, 240)).
    assert_eq!(hud.hit_test(1000, 600), Some(HudHit::MessageWindow));
    // ...and the first person monitor is at the top-left, `left_top` throughout.
    assert_eq!(hud.hit_test(30, 25), Some(HudHit::Monitor(0)));

    // ⭐ TD-L04: the pane's sheet SLIDES — half-drawn shifts it down by `265 − 132 = 133`
    // (`sub_467620`), and its own left-hand arrows ride with it. On the shipped sheet,
    // `message_scroll_down` is `246..261 × 293..315`: shifted that is screen `886..901 ×
    // 666..688` at this window size, and nothing of `GameScreen`'s own covers the spot.
    hud.sync(&HudState {
        messages: vec!["строка".to_owned()],
        message_extent_px: 132,
        ..HudState::default()
    });
    assert_eq!(
        hud.hit_test(890, 676),
        Some(HudHit::Widget("message_scroll_down".to_owned())),
        "пол-ленты: стрелка едет с листом"
    );
    assert_eq!(hud.hit_test(890, 544), None, "на несдвинутом месте её нет");
    // Fully drawn, the arrow is home — and still ahead of the frame's own rows.
    hud.sync(&HudState {
        messages: vec!["строка".to_owned()],
        message_extent_px: 265,
        ..HudState::default()
    });
    assert_eq!(
        hud.hit_test(890, 544),
        Some(HudHit::Widget("message_scroll_down".to_owned())),
        "развёрнутая: стрелка дома"
    );
    // The textbox never rides the sheet — the original re-regions it (`sub_467620`); the
    // sheet's own `message_box` is hidden and the bottom-pinned overlay carries the text.
    assert!(
        !hud.message_window
            .widget("message_box")
            .expect("message_box")
            .visible
    );
}

/// ⭐ Экран героя на ШИПНУТОМ `InventoryScreen.txt` ≙ блок виджета `move` в `sub_46D580`.
///
/// Вне боя лист персонажа прячет только ТЕКУЩИЕ очки действия (`---/%0.3d` << max), в бою пишет
/// оба (`%0.3d/%0.3d`). ⚠️ С монитором бойца это НЕ совпадает — там вне боя маскируются оба — и
/// расхождение воспроизводится как есть.
#[test]
fn the_shipped_hero_screen_masks_only_the_current_movepoints_out_of_combat() {
    use kdgame::level::scene::set_hero_move;

    let directory = game_dir().join("Data_unpacked/kdr_scripts/Scripts/interface");
    let Ok(bytes) = std::fs::read(directory.join("InventoryScreen.txt")) else {
        eprintln!("skipping: no game data");
        return;
    };
    let mut screen = Screen::parse("InventoryScreen.txt", &bytes).expect("parses");
    let move_text = |screen: &Screen| match &screen.widget("move").expect("move").body {
        Body::Text(style) => style.text.clone(),
        other => panic!("`move` must be a Text widget, got {other:?}"),
    };

    // Авторский плейсхолдер, и он же — свидетель трёх знакомест под каждое число.
    assert_eq!(move_text(&screen), "000/000");

    set_hero_move(&mut screen, 17, 50, false);
    assert_eq!(
        move_text(&screen),
        "---/050",
        "вне боя виден только максимум"
    );
    set_hero_move(&mut screen, 17, 50, true);
    assert_eq!(move_text(&screen), "017/050", "%0.3d, а не %d");
    set_hero_move(&mut screen, 17, 50, false);
    assert_eq!(move_text(&screen), "---/050", "маска не залипает");

    // ⛔ Здоровье этого экрана развилки по бою не знает: `sub_46D580` пишет его безусловно.
    assert_eq!(
        match &screen.widget("health").expect("health").body {
            Body::Text(style) => style.text.clone(),
            other => panic!("{other:?}"),
        },
        "0",
        "нетронутый авторский текст"
    );
}

/// ⭐ M8 block 9: the shipped hidden-movement curtain, end to end on the real table and the real
/// `.tga` files.
///
/// Every number here is a measurement of `Scripts/interface/HiddenMovementScreen.txt` and the
/// eight backdrops beside it, and each guards a specific way the port could drift:
///
/// * the sheet is `0,0,640,480` and the bar `172,437,625,452` — 453 pixels of full width, which is
///   the denominator of every progress reading;
/// * `static_states = 12` under THIRTEEN filled `static_image` columns, so the thirteenth entry is
///   never loaded (recon report §5, UNRESOLVED-6) and `half` is 6 either way;
/// * the lower half is NOT all-civilian: `back_e`/`back_e0` sit inside it. That is the shipped
///   data's own defect and the port must reproduce it rather than tidy it.
#[test]
fn the_shipped_hidden_movement_curtain_is_a_backdrop_set_and_a_clipping_bar() {
    use kdgame::logic::hidden_movement_screen::{HiddenMovementScreen, BACKGROUND, PROGRESS};

    let directory = game_dir().join("Data_unpacked/kdr_scripts/Scripts/interface");
    let Ok(bytes) = std::fs::read(directory.join("HiddenMovementScreen.txt")) else {
        eprintln!("skipping: no game data");
        return;
    };
    let table = Table::parse("HiddenMovementScreen.txt", &bytes).expect("splits");
    assert_eq!(table.columns().len(), 27, "the widest header in the corpus");
    assert_eq!(
        (0..13)
            .filter(|index| !table.cell(1, &format!("static_image{index}")).is_empty())
            .count(),
        13,
        "thirteen picture columns are filled"
    );
    assert_eq!(table.cell(1, "static_states"), "12");

    let raw = Screen::parse("HiddenMovementScreen.txt", &bytes).expect("parses");
    assert_eq!(raw.sheet.bounds(), (0, 0, 640, 480));
    assert_eq!(raw.widgets.len(), 2);
    assert_eq!(raw.anchors, vec![(BACKGROUND.to_owned(), Link::Center)]);
    assert_eq!(
        raw.widget(PROGRESS).expect("bar").region.bounds(),
        (172, 437, 625, 452)
    );
    // Twelve loaded, and the split as the shipped padding leaves it.
    let Body::Static(art) = &raw.widget(BACKGROUND).expect("backdrop").body else {
        panic!("the backdrop is a `static`");
    };
    let names: Vec<&str> = art
        .images
        .iter()
        .map(|path| {
            path.rsplit('/')
                .next()
                .and_then(|file| file.strip_suffix(".tga"))
                .expect("a .tga")
        })
        .collect();
    assert_eq!(
        names,
        [
            "back_c", "back_c0", "back_c1", "back_c2", "back_e", "back_e0", "back_e1", "back_e2",
            "back_e", "back_e0", "back_e1", "back_e2"
        ]
    );
    assert_eq!(
        names[..6]
            .iter()
            .filter(|name| name.starts_with("back_e"))
            .count(),
        2,
        "the civilian half holds two ENEMY backdrops -- the shipped defect, reproduced not fixed"
    );

    // The constructor: the bar leaves the child list and its box becomes the clipping wrapper.
    let mut curtain = HiddenMovementScreen::new(raw);
    assert_eq!(curtain.half(), 6);
    assert_eq!(curtain.full_width(), 453);
    assert_eq!(curtain.bar_clip(), (172, 437, 625, 452));
    assert!(curtain.screen.widget(PROGRESS).is_none());

    // Both halves, over the real twelve.
    kdgame::logic::rng::crt_srand(3);
    for _ in 0..32 {
        assert!(curtain.pick_backdrop(false).expect("a pick") < 6);
        assert!((6..12).contains(&curtain.pick_backdrop(true).expect("a pick")));
    }

    // Nine pictures on disk (eight backdrops + the bar), all loadable through the real index.
    let assets = curtain.assets();
    assert_eq!(
        assets.pictures.len(),
        9,
        "five of the thirteen columns are repeats: {:?}",
        assets.pictures
    );
    assert!(
        assets.fonts.is_empty(),
        "the curtain carries no text at all"
    );
    let index = kdgame::shell::Assets::new(game_dir());
    let mut resources = kdgame::level::ui::UiResources::new();
    for logical in &assets.pictures {
        let image = index
            .texture_rgba(logical)
            .unwrap_or_else(|error| panic!("{logical}: {error}"));
        resources.insert_picture(logical, image);
    }
    assert_eq!(resources.picture_count(), 9);

    // ⭐ The measurement the eye cannot make: at 1280x720 the backdrop centres at (320, 120) and
    // the bar is trunc(453 * f) wide, at (320 + 172, 120 + 437), whatever f is.
    curtain.layout(1280, 720);
    for fraction in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
        curtain.set_progress(fraction);
        let mut builder = kdgame::level::ui::UiBuilder::new(&resources);
        curtain.draw(&mut builder, [0, 0, 1280, 720], false);
        assert!(builder.missing().is_empty(), "{:?}", builder.missing());
        let frame = builder.finish();
        let expected = (453.0f32 * fraction) as i32;
        assert_eq!(frame.quads[0].dst, [320, 120, 960, 600], "the backdrop");
        if expected == 0 {
            assert_eq!(frame.quads.len(), 1, "an empty bar draws nothing");
            continue;
        }
        assert_eq!(
            frame.quads[1].dst,
            [492, 557, 492 + expected, 572],
            "f = {fraction}"
        );
        assert_eq!(
            frame.quads[1].src,
            [0, 0, expected, 15],
            "1:1, never scaled"
        );
    }
}

/// ⭐ `Assets::screen_file` must reach BOTH interface directories, and this is the test that would
/// have caught the reason `PanicScreen` looked missing.
///
/// The loader used to join `Data_unpacked/kdr_scripts/Scripts` unconditionally, so the 33 sheets
/// that only exist in the `datavz` overlay were unreachable through it — including
/// `PanicScreen.txt`, on which `HANDOFF.md` had `FormMgr::enter_panic` blocked with "there is no
/// `PanicScreen.txt` in the KDR packs; first find out what KDR replaces it with". Nothing replaces
/// it: `datavz/Scripts/Interface/PanicScreen.txt` is right there, under a capital `I`.
#[test]
fn screen_file_resolves_both_interface_overlays_including_the_datavz_only_ones() {
    let base = game_dir();
    if !base.join("Data_unpacked").is_dir() {
        eprintln!("interface_corpus: no game data, skipping");
        return;
    }
    let assets = kdgame::shell::assets::Assets::new(base.clone());

    // A `kdr_scripts` name still comes from `kdr_scripts` -- the primary overlay keeps winning.
    assert_eq!(
        assets.screen_file("GameScreen"),
        base.join("Data_unpacked/kdr_scripts/Scripts/interface/GameScreen.txt")
    );
    // ...and a `datavz`-only name resolves, case-folded across the directory's own spelling.
    let panic = assets.screen_file("PanicScreen");
    assert_eq!(
        panic,
        base.join("Data_unpacked/datavz/Scripts/Interface/PanicScreen.txt")
    );
    assert!(panic.is_file(), "{panic:?}");

    // It really is a screen the widget engine can read, with the one text widget the engine's own
    // `sub_550B40` overwrites before showing it.
    let screen = Screen::parse("PanicScreen.txt", &std::fs::read(&panic).expect("readable"))
        .expect("parses");
    let content = screen.widget("content").expect("the `content` widget");
    assert_eq!(content.kind, WidgetKind::Text);
    assert_eq!(screen.sheet.bounds(), (0, 0, 640, 480));
    // One widget, and it is that one -- so a panic screen is a bare message and nothing else.
    assert_eq!(screen.widgets.len(), 1);
}
