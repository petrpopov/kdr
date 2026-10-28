//! Corpus gate for the widget engine: parse EVERY shipped `Scripts/interface` table, check the
//! invariants, and compare the measured totals with the snapshot of THESE data
//! ([`crate::common::measured`]; numbers below in comments are the 2.04 measurements).
//!
//! A synthetic test proves the parser reads what the test author wrote down.
//!
//! They do not overlap by name, but they are NOT one homogeneous set: 15 of the `datavz` files use
//! an older `Lagoon Name | Lagoon Class | Left | Top | …` schema that `sub_48B4D0` cannot read at
//! all, and 12 files across both are auxiliary tables with their own shapes (`Tips.txt`,
//! `Flags.txt`, `InventorySlots.txt`, `Cursors.txt`, …). 49 are screens.

use crate::common::game_dir;
use crate::common::measured::{fingerprint, Measured};
use kdgame::data::str_res::StringTable;
use kdgame::level::assets::LevelAssets;
use kdgame::level::ui_overlays::HiddenMovementDraw;
use kdgame::logic::interface::{Body, InterfaceError, Link, Screen, Table, WidgetKind};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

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
            .filter(|path| crate::common::shipped_corpus::is_data_file(path, "txt"))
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

/// Снимок замеров интерфейса для этих данных: отпечаток — все таблицы интерфейса, `str_res.txt`
/// и `interface.seng`.
fn measured() -> Measured {
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    for (name, bytes) in corpus().unwrap_or_default() {
        chunks.push(name.into_bytes());
        chunks.push(bytes);
    }
    let root = game_dir().join("Data_unpacked/kdr_scripts/Scripts");
    for extra in ["Logic/str_res.txt", "Sound/interface.seng"] {
        chunks.push(std::fs::read(root.join(extra)).unwrap_or_default());
    }
    Measured::new("interface", &fingerprint(chunks.iter().map(Vec::as_slice)))
}

/// What every file in the corpus turned out to be.
struct Survey {
    screens: Vec<Screen>,
    auxiliary: Vec<String>,
    legacy: Vec<String>,
}

fn survey() -> Option<Survey> {
    let files = corpus()?;
    assert!(!files.is_empty(), "interface tables are shipped");
    measured().check("files", files.len()); // 2.04: 43 + 33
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
    let measured = measured();
    measured.check("screens", survey.screens.len()); // 2.04: 49
    measured.check("legacy_sheets", &survey.legacy); // 2.04: 15 `Lagoon` sheets

    // Naming the auxiliary tables is the point: each is a table the port has to read some other
    // way, and a file quietly falling out of "screen" into this bucket is a regression. 2.04: 12
    // tables -- CreditsTiles, Flags, HotLine, InventorySlots, Noise, Thunder, Tips, TradeSlots,
    // Cursors, InventoryAreas, NetListbox, ShopAreas.
    measured.check("auxiliary_tables", &survey.auxiliary);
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
    // 2.04: button 67, edit 4, multiedit 1, slider 10, static 132, text 72, textbox 13, widget 64.
    measured().check("widget_classes", &counts);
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
    let statics: usize = survey
        .screens
        .iter()
        .flat_map(|screen| &screen.widgets)
        .filter(|widget| matches!(widget.body, Body::Static(_)))
        .count();
    assert!(
        promised > statics,
        "static_states — счёт картинок, а не маска"
    );
    let measured = measured();
    measured.check("static_pictures_promised", promised); // 2.04: 304
                                                          // 56 of those promises are empty cells -- rows that ask for 11 or 12 states in files whose
                                                          // header stops at `static_image3`. The original hits the same wall: `sub_48BA10` builds the
                                                          // column name with `sprintf("%s%d", ...)`, the lookup fails, and it loads nothing.
    measured.check("static_pictures_blank", blank); // 2.04: 56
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
    let measured = measured();
    measured.check("polygons", polygons); // 2.04: 15
    measured.check("widest_polygon", widest); // 2.04: JournalSheet's own 20-vertex outline
                                              // 2.04: DatabaseSheet, JournalSheet, NewsSheet.
    measured.check("polygon_screens", &polygon_screens);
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
    assert!(sheets.len() > 1, "у экранов разные размеры листа");

    let by_name: BTreeMap<&str, (i32, i32, i32, i32)> = survey
        .screens
        .iter()
        .map(|screen| (screen.name.as_str(), screen.sheet.bounds()))
        .collect();
    let off_origin = survey
        .screens
        .iter()
        .filter(|screen| screen.sheet.bounds().0 != 0 || screen.sheet.bounds().1 != 0)
        .count();
    assert!(
        off_origin > 0,
        "есть экраны, чей лист не с начала координат"
    );
    // 2.04: 25 листов, GameScreen 640x480, MainMenu и InventoryScreen 800x600, JournalScreen
    // 713x574, Audio (55,78,417,366), 18 экранов не с начала координат.
    let measured = measured();
    measured.check("sheet_bounds", &by_name);
    measured.check("sheets_off_origin", off_origin);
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
    // 2.04: center 4, left_bottom 37, left_top 17, right_bottom 10, right_top 3; 71 якорь.
    let measured = measured();
    measured.check("anchor_links", &counts);
    measured.check("anchors", anchored);
    // The anchor is the exception, and an empty `link` is not registered.
    let widgets: usize = survey
        .screens
        .iter()
        .map(|screen| screen.widgets.len())
        .sum();
    assert!(
        anchored < widgets / 2,
        "якорь — исключение: {anchored} из {widgets}"
    );

    // The HUD is what the mechanism exists for: it is authored at 640x480 and pinned by corners.
    let hud = survey
        .screens
        .iter()
        .find(|screen| screen.name == "GameScreen")
        .expect("GameScreen");
    assert!(!hud.anchors.is_empty());
    measured.check("hud_anchors", hud.anchors.len()); // 2.04: 40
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
    let measured = measured();
    measured.check("tip_cells", keys.len()); // 2.04: 71
    measured.check(
        "tip_keys",
        keys.iter()
            .filter(|key| !strings.get(key).is_empty())
            .count(),
    ); // 2.04: 43

    // The other 28 are literal Russian text, and every one of them is on a map screen. Через
    // `sub_5230E0` they resolve to the EMPTY STRING -- the original shows no tip there at all.
    let unresolved_total: usize = unresolved.values().map(BTreeSet::len).sum();
    measured.check("tip_literals", unresolved_total); // 2.04: 28
    assert!(
        unresolved
            .keys()
            .all(|screen| screen.starts_with("MapEpisode")),
        "unresolved tips live only on the map screens: {:?}",
        unresolved.keys().collect::<Vec<_>>()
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
    // 2.04: biggest, courier9, mila_b, mila_s, msg_b, msg_s, oskar, smallest.
    measured().check("fonts", fonts.keys().collect::<Vec<_>>());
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
    // Probe every widget at the top-left corner of its own bounding box.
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
    // 2.04: 359 probed; missed DatabaseSheet/section, GameScreen/metal, JournalScreen/{database,
    // journal, navigation, down, left}, JournalSheet/entry_number, NewsSheet/channel.
    let measured = measured();
    measured.check("hit_probed", probed);
    measured.check("hit_missed", &missed);

    // Every miss is one the original would not route a click to either: a polygon whose
    // bounding-box corner is not part of the shape, or a rectangle hanging outside its screen's
    // polygon SHEET -- `sub_4BAA50` rejects the point at the screen before it looks at a child.
    for name in &missed {
        let (screen_name, widget_name) = name.split_once('/').expect("name");
        let screen = survey
            .screens
            .iter()
            .find(|screen| screen.name == screen_name)
            .expect("screen");
        let widget = screen.widget(widget_name).expect("widget");
        if widget.region.is_polygon() {
            continue;
        }
        assert!(
            screen.sheet.is_polygon(),
            "{name}: a rectangle missed only outside a polygon sheet"
        );
        let (origin_x, origin_y) = screen.origin();
        let (left, top, _, _) = widget.region.bounds();
        assert!(!screen.sheet.contains(left + origin_x, top + origin_y));
    }
}

/// Звуковые колонки виджетов — корпус-проверка проводки `button_sound_*`/`static_sound_click` в
/// хотспоты меню. Числа — по 43 листам `kdr_scripts/Scripts/interface` (половина `datavz` звука не
/// несёт); каждое непустое имя обязано быть `effect`-блоком шипнутого `interface.seng` (кнопка
/// зовёт звук по имени блока, `sub_48AF60` → `sub_4BD680`), иначе опечатка осталась бы неслышной.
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
                Body::Static(art) if art.sound.is_some() => {
                    statics_with_click += 1;
                    names.extend(art.sound.iter().cloned());
                }
                _ => {}
            }
        }
    }
    // 2.04: 31 кнопка хотя бы с одним звуком, 12 со всеми тремя, 36 статиков со щелчком.
    let measured = measured();
    measured.check("buttons_with_a_sound", buttons_with_a_sound);
    measured.check("buttons_with_all_three", buttons_with_all_three);
    measured.check("statics_with_click", statics_with_click);

    // Все 17 имён — блоки interface.seng (данные, не предположение).
    let seng_path = game_dir().join("Data_unpacked/kdr_scripts/Scripts/Sound/interface.seng");
    let Ok(seng) = std::fs::read_to_string(&seng_path) else {
        panic!("interface.seng is not mounted");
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
    measured.check("sound_names", names.len()); // 2.04: 17
}

/// The shipped HUD really becomes a draw list, at a resolution it was not authored for.
#[test]
fn the_shipped_hud_becomes_a_clipped_draw_list_at_any_resolution() {
    shipped_hud_draw_list(false);
}

/// То же на HD-слое: логические размеры (`src == dst`, раскладка) не зависят от плотности текстур.
#[test]
fn the_shipped_hud_becomes_the_same_draw_list_from_hd_textures() {
    shipped_hud_draw_list(true);
}

/// Тело двух проверок выше: `hd` кладёт поверх игры синтетический HD-слой (`kdgame::testkit::hd_overlay`, увеличение в 4 раза) и грузит картинки им.
fn shipped_hud_draw_list(hd: bool) {
    use kdgame::level::ui::{screen_assets, UiBuilder, UiResources};
    use kdgame::logic::screens::{apply_anchors, set_static_state};

    let directory = game_dir().join("Data_unpacked/kdr_scripts/Scripts/interface");
    let Ok(bytes) = std::fs::read(directory.join("GameScreen.txt")) else {
        panic!("no game data");
    };
    let mut screen = Screen::parse("GameScreen.txt", &bytes).expect("GameScreen parses");
    // Числа листа — замер своей версии данных (2.04: 40 виджетов, лист 640x480, 48 картинок, шрифты
    // mila_s и oskar); первый прогон на новых данных пишет снимок по KDR_BLESS_SNAPSHOT=1.
    let measured = Measured::new("hud", &fingerprint([bytes.as_slice()]));
    measured.check("widgets", screen.widgets.len());
    let (_, _, authored_width, authored_height) = screen.sheet.bounds();
    measured.check("sheet", screen.sheet.bounds());
    // Каждый виджет HUD привязан к углу, и только к нижним.
    assert_eq!(
        screen.anchors.len(),
        screen.widgets.len(),
        "весь HUD на якорях"
    );
    assert!(screen
        .anchors
        .iter()
        .all(|(_, link)| matches!(link, Link::LeftBottom | Link::RightBottom)));
    let right: Vec<&str> = screen
        .anchors
        .iter()
        .filter(|(_, link)| *link == Link::RightBottom)
        .map(|(name, _)| name.as_str())
        .collect();
    assert!(
        right.contains(&"metal2"),
        "правая рамка привязана к правому нижнему углу"
    );

    let referenced = screen_assets(&screen);
    // Видео-ячейка (`binks-kdr/sign.bik`) загрузчику текстур не предлагается: только `.tga` листа.
    measured.check("pictures", referenced.pictures.len());
    assert!(referenced
        .pictures
        .iter()
        .all(|path| path.starts_with("pictures/interface/GameScreen/")));
    measured.check("fonts", &referenced.fonts);

    // Through the real overlay index, so this exercises the path the running game uses.
    let plain = kdgame::data::Assets::new(game_dir());
    let overlay = kdgame::testkit::hd_overlay::HdOverlay::new("hud-corpus");
    if hd {
        for logical in &referenced.pictures {
            assert!(
                overlay.add(&plain, logical),
                "{logical}: нечего увеличивать"
            );
        }
    }
    let assets = if hd {
        overlay.assets(&game_dir())
    } else {
        plain
    };
    let mut resources = UiResources::new();
    for logical in &referenced.pictures {
        let image = assets
            .interface_texture_with(logical, hd)
            .unwrap_or_else(|error| panic!("{logical}: {error}"));
        assert_eq!(
            image.scale,
            if hd { kdgame::shell::HD_SCALE } else { 1 },
            "{logical}"
        );
        resources.insert_picture(logical, image);
    }
    assert_eq!(resources.picture_count(), referenced.pictures.len());
    assert_eq!(resources.has_hd_pictures(), hd);

    // Окно вдвое шире и в полтора раза выше авторского листа.
    let (width, height) = (authored_width * 2, authored_height * 3 / 2);
    let metal_before = screen.widget("metal").expect("metal").region.bounds();
    let metal2_before = screen.widget("metal2").expect("metal2").region.bounds();
    apply_anchors(&mut screen, width, height);
    assert_eq!(screen.sheet.bounds(), (0, 0, width, height));
    let metal = screen.widget("metal").expect("metal").region.bounds();
    assert_eq!(
        (metal.0, metal.2, metal.3),
        (
            metal_before.0,
            metal_before.2,
            metal_before.3 + height - authored_height
        ),
        "левая рамка едет только вниз, вместе с нижним краем"
    );
    let metal2 = screen.widget("metal2").expect("metal2").region.bounds();
    assert_eq!(
        (metal2.0, metal2.3),
        (
            metal2_before.0 + width - authored_width,
            metal2_before.3 + height - authored_height
        ),
        "правая рамка едет вместе с правым нижним углом"
    );

    let mut builder = UiBuilder::new(&resources);
    builder.screen(&screen, [0, 0, width, height]);
    assert!(
        builder.missing().is_empty(),
        "every picture resolved, and no FACE was even asked for: the `text` rows ship an empty \
         `text_text`, so the game fills them at runtime ({:?})",
        builder.missing()
    );
    let frame = builder.finish();
    let drawn: Vec<&str> = frame
        .quads
        .iter()
        .map(|quad| frame.textures[quad.texture].key.as_str())
        .collect();
    // Состав и порядок (порядок таблицы: голова списка рисуется первой) — замер версии данных.
    measured.check("constructor_frame", &drawn);
    // Картинка обрезается по региону, а не сжимается: размеры источника и приёмника совпадают — в ЛОГИЧЕСКИХ пикселях и для 1×, и для HD (текселями HD-источник в 4 раза больше, их считает `ui_pass`).
    for quad in &frame.quads {
        assert_eq!(
            (quad.src[2] - quad.src[0], quad.src[3] - quad.src[1]),
            (quad.dst[2] - quad.dst[0], quad.dst[3] - quad.dst[1]),
            "{}: картинка обрезана, не сжата",
            frame.textures[quad.texture].key
        );
    }

    // ...and the moment the game selects a soldier and calls `SetState`, the buttons appear.
    let (before, _) = frame.counts();
    for (name, state) in [("run", 1), ("sit", 1), ("endturn", 1), ("menu", 1)] {
        assert!(
            set_static_state(screen.widget_mut(name).expect(name), state),
            "{name} has a picture for state {state}"
        );
    }
    let mut builder = UiBuilder::new(&resources);
    builder.screen(&screen, [0, 0, width, height]);
    let frame = builder.finish();
    assert_eq!(frame.counts().0, before + 4, "four more pictures on screen");
}

/// Четыре шипнутых листа становятся ЖИВЫМ `GameScreen` (`sub_461C70` и каждый сеттер, что зовёт
/// игра). Доказывает, что картинки ДВИЖУТСЯ: тело с оружием зажигает свои кнопки, заполняет числа и
/// ставит иконку в рамку, без выделения панель снова серая — две половины `sub_571D00` и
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
        panic!("no game data");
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
        monitor_capacity: 0,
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
        group: None,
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

    // ≙ `sub_4682A0` (`0x468323..0x468355`) на ШИПНУТОМ `PersonMonitor.txt`: боя нет — оба поля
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

    // The `over_ui` answer itself, on the SHIPPED geometry at a real window size: dy = 240, so
    // the frame's polygon covers y 253..720 down the left edge.
    hud.sync(&armed);
    hud.layout(1280, 720);
    assert!(matches!(hud.hit_test(200, 700), Some(HudHit::Widget(_))));
    assert_eq!(hud.hit_test(640, 300), None, "the map is not the HUD");
    // The message window rides the bottom-right corner (`230,215,630,480` + (640, 240)).
    assert_eq!(hud.hit_test(1000, 600), Some(HudHit::MessageWindow));
    // ...and the first person monitor is at the top-left, `left_top` throughout.
    assert_eq!(hud.hit_test(30, 25), Some(HudHit::Monitor(0)));

    // The pane's sheet SLIDES — half-drawn shifts it down by `265 − 132 = 133` (`sub_467620`), and
    // its own left-hand arrows ride with it.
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

/// Экран героя на ШИПНУТОМ `InventoryScreen.txt` ≙ блок виджета `move` в `sub_46D580`.
///
/// Вне боя лист персонажа прячет только ТЕКУЩИЕ очки действия (`---/%0.3d` << max), в бою пишет
/// оба (`%0.3d/%0.3d`). ⚠️ С монитором бойца это НЕ совпадает — там вне боя маскируются оба — и
/// расхождение воспроизводится как есть.
#[test]
fn the_shipped_hero_screen_masks_only_the_current_movepoints_out_of_combat() {
    use kdgame::level::scene::set_hero_move;

    let directory = game_dir().join("Data_unpacked/kdr_scripts/Scripts/interface");
    let Ok(bytes) = std::fs::read(directory.join("InventoryScreen.txt")) else {
        panic!("no game data");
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

/// The shipped hidden-movement curtain, end to end on the real table and the real
/// `.tga` files.
#[test]
fn the_shipped_hidden_movement_curtain_is_a_backdrop_set_and_a_clipping_bar() {
    use kdgame::logic::hidden_movement_screen::{HiddenMovementScreen, BACKGROUND, PROGRESS};

    // Лист — тот, что видит игра (VFS): в 2.1 его перекрывает пак `kdr_update_hm_images`.
    let index = kdgame::data::Assets::new(game_dir());
    let Some(bytes) = index.read_bytes("Scripts/interface/HiddenMovementScreen.txt") else {
        panic!("no game data");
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
    // Числа листа — замер своей версии данных (2.04/2.05: лист 640x480, полоса 172,437,625,452;
    // 2.1: 1280x720 и 20,700,1260,704).
    let measured = Measured::new("hidden_movement", &fingerprint([bytes.as_slice()]));
    measured.check("sheet", raw.sheet.bounds());
    assert_eq!(raw.widgets.len(), 2);
    assert_eq!(raw.anchors, vec![(BACKGROUND.to_owned(), Link::Center)]);
    let bar = raw.widget(PROGRESS).expect("bar").region.bounds();
    measured.check("bar", bar);
    let backdrop = raw.widget(BACKGROUND).expect("backdrop").region.bounds();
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
    assert_eq!(names.len(), 12, "static_states = 12");
    // 2.04/2.05: в мирной половине два ВРАЖЕСКИХ фона — ошибка данных, воспроизводится, не
    // правится; 2.1 её исправил (`back_c00..05`, `back_e06..`).
    measured.check("backdrops", &names);

    // The constructor: the bar leaves the child list and its box becomes the clipping wrapper.
    let mut curtain = HiddenMovementScreen::new(raw);
    assert_eq!(curtain.half(), 6);
    assert_eq!(curtain.full_width(), bar.2 - bar.0);
    assert_eq!(curtain.bar_clip(), bar);
    assert!(curtain.screen.widget(PROGRESS).is_none());

    // Both halves, over the real twelve.
    kdgame::logic::rng::crt_srand(3);
    for _ in 0..32 {
        assert!(curtain.pick_backdrop(false).expect("a pick") < 6);
        assert!((6..12).contains(&curtain.pick_backdrop(true).expect("a pick")));
    }

    // Every picture on disk (backdrops without repeats + the bar), all loadable through the real
    // index.
    let assets = curtain.assets();
    measured.check("pictures", assets.pictures.len());
    assert!(
        assets.fonts.is_empty(),
        "the curtain carries no text at all"
    );
    let mut resources = kdgame::level::ui::UiResources::new();
    for logical in &assets.pictures {
        let image = index
            .texture_rgba(logical)
            .unwrap_or_else(|error| panic!("{logical}: {error}"));
        resources.insert_picture(logical, image);
    }
    assert_eq!(resources.picture_count(), assets.pictures.len());

    // The measurement the eye cannot make: at 1280x720 the backdrop is centred and the bar is
    // trunc(full_width * f) wide at the backdrop origin + the bar's own offset, whatever f is.
    let (width, height) = (backdrop.2 - backdrop.0, backdrop.3 - backdrop.1);
    let (ox, oy) = ((1280 - width) / 2, (720 - height) / 2);
    curtain.layout(1280, 720);
    for fraction in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
        curtain.set_progress(fraction);
        let mut builder = kdgame::level::ui::UiBuilder::new(&resources);
        curtain.draw(&mut builder, [0, 0, 1280, 720], false);
        assert!(builder.missing().is_empty(), "{:?}", builder.missing());
        let frame = builder.finish();
        let expected = ((bar.2 - bar.0) as f32 * fraction) as i32;
        assert_eq!(
            frame.quads[0].dst,
            [ox, oy, ox + width, oy + height],
            "the backdrop"
        );
        if expected == 0 {
            assert_eq!(frame.quads.len(), 1, "an empty bar draws nothing");
            continue;
        }
        assert_eq!(
            frame.quads[1].dst,
            [ox + bar.0, oy + bar.1, ox + bar.0 + expected, oy + bar.3],
            "f = {fraction}"
        );
        assert_eq!(
            frame.quads[1].src,
            [0, 0, expected, bar.3 - bar.1],
            "1:1, never scaled"
        );
    }
}

/// `Assets::screen_file` must reach BOTH interface directories, and this is the test that would
/// have caught the reason `PanicScreen` looked missing.
#[test]
fn screen_file_resolves_both_interface_overlays_including_the_datavz_only_ones() {
    let base = game_dir();
    // Разрешение идёт через VFS (паки), а не через `Data_unpacked`; где лежит файл — дело кэша,
    // проверяется только, что это файл и в нём ровно байты записи.
    let assets = kdgame::data::vfs::Assets::with_mod(base, "");

    // Имя из `kdr_scripts.pak` ...
    let game_screen = assets.screen_file("GameScreen");
    assert!(game_screen.is_file(), "{game_screen:?}");
    assert_eq!(
        std::fs::read(&game_screen).expect("readable"),
        assets
            .read_bytes("Scripts/interface/GameScreen.txt")
            .expect("GameScreen.txt is in the VFS")
    );
    // ... и имя, которое есть только в `datavz.pak`, разрешается так же, в любом написании.
    let panic = assets.screen_file("PanicScreen");
    assert!(panic.is_file(), "{panic:?}");
    assert_eq!(
        std::fs::read(&panic).expect("readable"),
        assets
            .read_bytes("Scripts/Interface/PanicScreen.txt")
            .expect("PanicScreen.txt is in the VFS")
    );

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
