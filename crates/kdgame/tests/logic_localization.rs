//! Headless real-data gate for the five text sources of the game.
//!
//! Every number below was counted straight off the shipped bytes with an independent script, not
//! read back out of this port. Two of these files (`Scripts/pol/locale.txt`,
//! `Scripts/pol/locale2.txt`) are the only shipped tables that exercise the engine's "a bare LF is
//! DATA" rule, and they are the reason `logic::table` was fixed on 2026-08-10 — synthetic
//! fixtures did not and could not catch it, because `Scripts/Logic/` has no such record at all.

use kdgame::logic::credits::Credits;
use kdgame::logic::flags::Flags;
use kdgame::logic::hotline::HotLine;
use kdgame::logic::items::ItemTables;
use kdgame::logic::levels::LevelTable;
use kdgame::logic::locale::Locale;
use kdgame::logic::locale2::Locale2;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::str_res::{self, StringTable};
use kdgame::logic::table::split_records;
use kdgame::logic::tables::load_logic_table;
use kdgame::logic::tips::Tips;
use kdgame::shell::Assets;
use std::collections::BTreeMap;
use std::path::PathBuf;

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn assets() -> Option<Assets> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(Assets::new(base))
}

fn bytes(assets: &Assets, logical: &str) -> Vec<u8> {
    let path = assets.asset(logical);
    std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

// ---------------------------------------------------------------------------
// the record grammar, on the two files that actually exercise it
// ---------------------------------------------------------------------------

/// The whole point of the 2026-08-10 parser fix, measured on shipped bytes.
///
/// Before it, `split_records` ended a record at a bare LF as well as at CRLF, and these two files
/// came out as 1031 and 1225 records. Both numbers are wrong in the same way: 5 records of
/// `locale.txt` and 1 of `locale2.txt` carry a bare LF OUTSIDE quotes (65 and 5 of them), and each
/// extra LF invented one phantom record.
#[test]
fn the_two_pol_files_split_into_exactly_the_records_the_engine_grammar_gives() {
    let Some(assets) = assets() else { return };
    for (logical, expected) in [
        ("Scripts/pol/locale.txt", 966),
        ("Scripts/pol/locale2.txt", 1220),
        // The control: `Scripts/Logic/` has no bare LF at all, which is why the defect hid for
        // eight milestones.
        ("Scripts/Logic/str_res.txt", 340),
    ] {
        let records = split_records(logical, &bytes(&assets, logical)).expect("split");
        assert_eq!(records.len(), expected, "{logical} record count");
    }
}

/// The six records the old reader shredded, by name, with the text and `.wav` it used to lose.
#[test]
fn the_six_multi_line_unquoted_records_survive_whole() {
    let Some(assets) = assets() else { return };
    let locale =
        Locale::parse("locale.txt", &bytes(&assets, "Scripts/pol/locale.txt")).expect("parse");

    // `bartolomiu_talk` used to become five records; the first said "Э-э-э, " and had no sound.
    for key in ["bartolomiu_talk", "bartolomiu_5_remind"] {
        let phrase = locale.say(key);
        assert_eq!(
            phrase.text.matches('\n').count(),
            4,
            "{key} is one record of five lines"
        );
        assert!(
            phrase.text.starts_with("Э-э-э, \n"),
            "{key} keeps its first line"
        );
        assert_eq!(
            phrase.sound, "sounds/quests2/bartolomiu/rm_04.wav",
            "{key} keeps its .wav"
        );
    }
    for key in ["bartolomiu_3_start", "bartolomiu_4_start"] {
        assert!(
            locale.get(key).is_some(),
            "{key} must exist as one record, not as fragments"
        );
    }
    // The longest of them: 54 embedded line breaks in one unquoted cell.
    let manual = locale.say("one_manual_entry");
    assert_eq!(manual.text.matches('\n').count(), 54);

    let overlay =
        Locale2::parse("locale2.txt", &bytes(&assets, "Scripts/pol/locale2.txt")).expect("parse");
    assert_eq!(
        overlay
            .field("equipment", "cyberegg", "description")
            .matches('\n')
            .count(),
        5,
        "the one unquoted multi-line record of locale2.txt"
    );
}

// ---------------------------------------------------------------------------
// locale2 -- the overlay
// ---------------------------------------------------------------------------

#[test]
fn locale2_has_its_shipped_shape() {
    let Some(assets) = assets() else { return };
    let overlay = Locale2::load(&assets).expect("locale2.txt must load");
    assert_eq!(overlay.len(), 1201, "shipped key count");

    let expected: BTreeMap<&str, usize> = [
        ("alignment", 14),
        ("ammunition", 183),
        ("armors", 39),
        ("equipment", 150),
        ("forces", 24),
        ("grenades", 27),
        ("levels", 31),
        ("news", 64),
        ("people", 317),
        ("tech", 167),
        ("traders", 30),
        ("traits_desc", 8),
        ("weapons", 147),
    ]
    .into_iter()
    .collect();
    let mut total = 0;
    for (prefix, count) in &expected {
        let keys = overlay.keys_with_prefix(prefix);
        assert_eq!(keys.len(), *count, "locale2 prefix {prefix}");
        total += keys.len();
        for key in keys {
            assert_eq!(
                key.matches('.').count(),
                2,
                "{key} must be table.row.column"
            );
        }
    }
    assert_eq!(total, overlay.len(), "13 prefixes account for every key");
}

/// The `LevelName` / `.levelname` case mismatch is what proves the loader lower-cases its keys.
#[test]
fn locale2_resolves_the_one_key_whose_case_disagrees_with_the_image() {
    let Some(assets) = assets() else { return };
    let overlay = Locale2::load(&assets).expect("load");
    assert_eq!(
        overlay.field("levels", "h_house", "levelname"),
        "Жилая зона"
    );
    assert_eq!(
        overlay.field("levels", "h_house", "LevelName"),
        "Жилая зона"
    );
}

#[test]
fn a_locale2_miss_is_the_empty_string_and_never_the_table_column() {
    let Some(assets) = assets() else { return };
    let overlay = Locale2::load(&assets).expect("load");
    // `people.speaker.name` is one of the four shipped rows with no overlay key at all, while
    // `people.txt` spells it `Оралка----------`. The original shows the blank.
    assert_eq!(overlay.field("people", "speaker", "name"), "");
    assert_eq!(overlay.get("no.such.key"), "");
    // ...and the record that ships with a key but no text cell.
    assert_eq!(
        overlay.field("people", "traveller_armchair", "description"),
        ""
    );
}

/// The measurement behind "the table's own column is dead": the two sources really disagree.
#[test]
fn the_overlay_and_the_table_column_disagree_on_five_of_the_eight_traits() {
    let Some(assets) = assets() else { return };
    let overlay = Locale2::load(&assets).expect("load");
    let table = load_logic_table(&assets, "traits_desc").expect("traits_desc.txt");
    let mut differing = Vec::new();
    for row in table.rows() {
        let sys_name = row.get("sys_name").unwrap_or_default();
        if overlay.field("traits_desc", sys_name, "desc") != row.get("desc").unwrap_or_default() {
            differing.push(sys_name.to_owned());
        }
    }
    differing.sort();
    assert_eq!(
        differing,
        [
            "accuracy",
            "dexterity",
            "intelligence",
            "mechanics",
            "strength"
        ],
        "a port showing traits_desc.txt would show the wrong text for these five"
    );
    assert_eq!(
        overlay
            .field("traits_desc", "accuracy", "desc")
            .chars()
            .count(),
        464,
        "the overlay's `accuracy` text is the longer one (the file has 413)"
    );
}

/// The wiring, checked through the loaders the game itself calls.
#[test]
fn the_loaders_hand_their_display_columns_through_the_overlay() {
    let Some(assets) = assets() else { return };
    let overlay = Locale2::load(&assets).expect("load");

    let items = ItemTables::load(&assets).expect("item tables");
    let du = items.weapons.get("du").expect("weapons.du");
    assert_eq!(du.common.name, overlay.field("weapons", "du", "name"));
    assert_eq!(du.common.name, "Дамский угодник");
    assert_eq!(
        du.common.description,
        overlay.field("weapons", "du", "description")
    );

    let people = PeopleTables::load(&assets).expect("people tables");
    let loris = people.people.get("loris").expect("people.loris");
    assert_eq!(loris.name, overlay.field("people", "loris", "name"));
    assert_eq!(loris.name, "Лорис");
    // The four rows the overlay has no key for really do come out blank -- no fallback.
    assert_eq!(people.people.get("speaker").expect("speaker").name, "");

    let levels = LevelTable::load(&assets).expect("levels.txt");
    let h_house = levels.get("h_house").expect("h_house row");
    assert_eq!(h_house.display_name, "Жилая зона");
}

// ---------------------------------------------------------------------------
// locale -- the phrases
// ---------------------------------------------------------------------------

#[test]
fn locale_has_its_shipped_shape_and_its_sound_paths_are_rewritten() {
    let Some(assets) = assets() else { return };
    let locale = Locale::load(&assets).expect("locale.txt must load");
    assert_eq!(locale.len(), 821, "shipped phrase count");

    // `sub_5C5A70` lower-cases the path and forces the `sounds/` prefix. Not one of the 582
    // shipped paths already carries it, so the rewrite happens every time.
    let husky = locale.say("husky_talk");
    assert_eq!(husky.sound, "sounds/units/husky/cm_04.wav");
    assert!(husky.has_sound());
    assert_eq!(
        locale.say("player_talk").sound,
        "sounds/script_scenes/hacker/hacker_script_04.wav"
    );

    // A key referenced from `acts/_bartolomiu.act` -- the proof the `.act` side resolves here.
    assert!(locale.get("bartolomiu_1_start").is_some());
    assert!(locale.get("bartolomiu_1_header").is_some());
    assert!(locale.get("bartolomiu_1_entry").is_some());
}

/// The one dictionary of the three that shows the player its own misses.
#[test]
fn a_missing_phrase_is_printed_where_str_res_and_locale2_stay_silent() {
    let Some(assets) = assets() else { return };
    let locale = Locale::load(&assets).expect("load");
    let overlay = Locale2::load(&assets).expect("load");
    let strings = StringTable::from_table(&load_logic_table(&assets, "str_res").expect("str_res"));

    assert_eq!(
        locale.say("no_such_phrase_at_all").text,
        "No such phrase: no_such_phrase_at_all"
    );
    assert_eq!(overlay.get("no_such_phrase_at_all"), "");
    assert_eq!(strings.get("no_such_phrase_at_all"), "");
}

// ---------------------------------------------------------------------------
// str_res -- the `%i` fix
// ---------------------------------------------------------------------------

/// Five shipped lines carry `%i`; before 2026-08-10 the port printed the token itself.
#[test]
fn every_shipped_placeholder_is_filled() {
    let Some(assets) = assets() else { return };
    let table = load_logic_table(&assets, "str_res").expect("str_res.txt");
    let strings = StringTable::from_table(&table);

    let with_i = [
        "aiu_got_exp",
        "aiu_got_health",
        "team_got_exp",
        "gqs_got_money",
        "gqs_got_experience",
    ];
    for key in with_i {
        let template = strings.get(key);
        assert!(
            template.contains("%i"),
            "{key} must still carry %i in the data"
        );
        let filled = str_res::format2(template, "Лорис", "120");
        assert!(!filled.contains("%i"), "{key} still prints %i: {filled:?}");
        assert!(!filled.contains("%s"), "{key} still prints %s: {filled:?}");
    }
    assert_eq!(
        str_res::format2(strings.get("aiu_got_exp"), "Лорис", "120"),
        "Лорис получил(а) 120 опыта "
    );

    // And the whole table: two arguments must exhaust every shipped template.
    let mut leftovers = Vec::new();
    for row in table.rows() {
        let text = row.get("contents").unwrap_or_default();
        let filled = str_res::format2(text, "a", "b");
        if filled.contains("%s") || filled.contains("%i") {
            leftovers.push(row.get("sys_name").unwrap_or_default().to_owned());
        }
    }
    assert!(
        leftovers.is_empty(),
        "no shipped line has more than two slots: {leftovers:?}"
    );
}

// ---------------------------------------------------------------------------
// the four smaller files
// ---------------------------------------------------------------------------

#[test]
fn tips_is_headerless_and_holds_every_shipped_hint() {
    let Some(assets) = assets() else { return };
    let tips = Tips::load(&assets).expect("Tips.txt must load");
    assert_eq!(tips.len(), 22, "shipped tip count");
    // The FIRST record is a tip, not a header. Treating it as one would drop this line.
    assert!(tips
        .get(0)
        .expect("first tip")
        .starts_with("Если ваш персонаж попадает под обстрел"));
    assert!(tips.all().iter().all(|tip| !tip.contains('\t')));
    assert_eq!(
        tips.all()
            .iter()
            .map(|tip| tip.chars().count())
            .sum::<usize>(),
        3117,
        "total characters across all tips"
    );
}

#[test]
fn credits_is_one_quoted_cell_with_its_own_line_breaks() {
    let Some(assets) = assets() else { return };
    let credits = Credits::load(&assets).expect("credits.txt must load");
    assert_eq!(credits.text().matches('\n').count(), 259);
    assert!(credits.text().starts_with("Код доступа: РАЙ Ремастер."));
    assert_eq!(credits.lines().len(), 260);
    // The quoting really was stripped -- a reader that missed it would keep the outer quotes.
    assert!(!credits.text().starts_with('"'));
}

#[test]
fn flags_has_its_shipped_shape_and_its_texts_are_literal() {
    let Some(assets) = assets() else { return };
    let flags = Flags::load(&assets).expect("Flags.txt must load");
    assert_eq!(flags.len(), 95, "shipped marker count");

    let mut colors: BTreeMap<&str, usize> = BTreeMap::new();
    for flag in flags.all() {
        *colors.entry(flag.color.as_str()).or_default() += 1;
        // Neither text is a key: both are Cyrillic prose on every single row.
        assert!(!flag.hint.trim().is_empty(), "{} hint", flag.image);
        assert!(
            !flag.description.trim().is_empty(),
            "{} description",
            flag.image
        );
    }
    assert_eq!(
        colors,
        [
            ("black", 7),
            ("green", 2),
            ("red", 60),
            ("white", 17),
            ("yellow", 9)
        ]
        .into_iter()
        .collect()
    );

    let h_house = flags.for_level("h_house");
    assert_eq!(h_house.len(), 7);
    assert_eq!((h_house[0].x, h_house[0].y), (378, 254));
    assert_eq!(h_house[0].image, "hh_00");
    // The one row whose hint is quoted because it contains doubled quotes.
    assert_eq!(h_house[1].hint, "Выход в Квартал \"красных фонарей\".");
}

#[test]
fn hotline_is_a_control_by_context_matrix() {
    let Some(assets) = assets() else { return };
    let hotline = HotLine::load(&assets).expect("HotLine.txt must load");
    assert_eq!(hotline.len(), 41, "shipped control count");
    assert_eq!(hotline.contexts().len(), 15, "16 columns minus `name`");
    assert_eq!(hotline.contexts()[0], "default");
    assert_eq!(hotline.caption("power", "default"), "Закрыть журнал");
    // Blank cells fall back to `default`, which is the only column every row fills: only 67 of the
    // 41 × 15 cells are authored at all.
    assert_eq!(
        hotline.caption("power", "journal.newentry"),
        "Закрыть журнал"
    );
    assert_eq!(hotline.exact("power", "journal.newentry"), None);
    // The `database` control says something different while the database page is the one showing.
    assert_eq!(
        hotline.caption("database", "default"),
        "Отобразить Базу Данных"
    );
    assert_eq!(
        hotline.caption("database", "database"),
        "Отобразить Новости"
    );
    assert_eq!(
        hotline
            .controls()
            .iter()
            .flat_map(|control| hotline.contexts().iter().map(move |c| (control, c)))
            .filter(|(control, context)| hotline.exact(control, context).is_some())
            .count(),
        67,
        "authored cells"
    );
}

/// `Scripts/interface/*.txt`'s `tip` column is a `str_res` key in 46 of its 74 shipped values and
/// literal Cyrillic in the other 28 (all in `MapEpisode1..4`). Nothing is unresolved — pinned here
/// because the widget engine will have to choose between the two readings.
///
/// ⚠️ Read through [`split_records`] rather than [`Table`] on purpose: **`MapEpisode2.txt` has
/// records LONGER than its header** (14 columns named, up to 27 fields written), and
/// [`Table::parse`] rejects that as a hard error. The original does not care — `sub_5CC950` finds a
/// column by name and the reader simply indexes the record, so trailing fields are ignored. That
/// rule of this port was measured over `Scripts/Logic/` only, where it holds; the block that
/// starts reading `Scripts/interface/` will have to decide what to do about it. Nothing reads
/// `MapEpisode2.txt` today, so this test only records the fact instead of changing the parser.
#[test]
fn the_tip_column_of_the_screen_files_is_either_a_str_res_key_or_literal_text() {
    let Some(assets) = assets() else { return };
    let strings = StringTable::from_table(&load_logic_table(&assets, "str_res").expect("str_res"));
    let dir = game_dir().join("Data_unpacked/kdr_scripts/Scripts/interface");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!("skip: {} unavailable", dir.display());
        return;
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    files.sort();

    let (mut keys, mut literals) = (0, 0);
    let mut over_wide = Vec::new();
    for path in files {
        if path.extension().and_then(|ext| ext.to_str()) != Some("txt") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        // `Tips.txt` has no header at all and is not a screen file.
        if name.eq_ignore_ascii_case("Tips.txt") {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let records = split_records(&name, &bytes).expect("every screen file splits");
        let Some(header) = records.first() else {
            continue;
        };
        let Some(at) = header.iter().position(|column| column == "tip") else {
            continue;
        };
        if records.iter().any(|record| record.len() > header.len()) {
            over_wide.push(name.clone());
        }
        for record in &records[1..] {
            let tip = record
                .get(at)
                .map(String::as_str)
                .unwrap_or_default()
                .trim();
            if tip.is_empty() {
                continue;
            }
            if strings.get(tip).is_empty() {
                assert!(
                    tip.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
                    "{name}: `tip` {tip:?} is neither a str_res key nor literal text"
                );
                literals += 1;
            } else {
                keys += 1;
            }
        }
    }
    assert_eq!(
        (keys, literals),
        (46, 28),
        "(str_res keys, literal captions)"
    );
    assert_eq!(
        over_wide,
        ["MapEpisode2.txt"],
        "the one shipped screen file `Table::parse` would reject"
    );
}
