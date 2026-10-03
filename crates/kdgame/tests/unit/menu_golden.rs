//! Golden parse of the shipped Milestone-1 interface tables. The tests are env-gated so CI
//! without the proprietary game data skips cleanly.
use crate::common::game_dir;
use kdgame::shell::menu::{Region, Screen, WidgetKind};

fn load(name: &str) -> Option<Screen> {
    let path = game_dir()
        .join("Data_unpacked/kdr_scripts/Scripts/interface")
        .join(format!("{name}.txt"));
    // Bytes, not `read_to_string`: the tables are CP1251 and half of them are not valid UTF-8.
    let bytes = std::fs::read(path).ok()?;
    Some(
        Screen::parse_bytes(&format!("{name}.txt"), &bytes)
            .expect("shipped interface table must parse"),
    )
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn main_menu_has_exact_boot_milestone_shape() {
    let Some(screen) = load("MainMenu") else {
        return;
    };
    assert_eq!(
        screen.region,
        Region {
            x0: 0,
            y0: 0,
            x1: 800,
            y1: 600,
        }
    );
    assert_eq!(
        screen.background.as_deref(),
        Some("pictures/interface/MainMenu/interface.tga")
    );
    for name in ["game", "options", "cinematic", "credits", "exit"] {
        assert!(
            matches!(
                screen.widget(name).map(|widget| &widget.kind),
                Some(WidgetKind::Button { .. })
            ),
            "missing button {name}"
        );
    }
    for name in ["bink1", "bink2", "bink3", "logo", "rain"] {
        assert!(
            matches!(
                screen.widget(name).map(|widget| &widget.kind),
                Some(WidgetKind::Video { .. })
            ),
            "missing video decoration {name}"
        );
    }
    assert_eq!(screen.widgets.len(), 10);
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn all_milestone_screens_parse() {
    for name in [
        "MainMenu",
        "OptionsMenu",
        "System",
        "Video",
        "CreditsMenu",
        "SaveLoad",
        "VideoMenu",
    ] {
        let Some(screen) = load(name) else {
            return;
        };
        assert!(
            !screen.widgets.is_empty() || screen.background.is_some(),
            "{name} parsed empty"
        );
    }
}

#[test]
fn sabotage_region_does_not_match_the_real_screen() {
    let screen = Screen::parse("name\ttype\tregion\r\n\t\t9,9,9,9\r\n").unwrap();
    assert_ne!(
        screen.region,
        Region {
            x0: 0,
            y0: 0,
            x1: 800,
            y1: 600,
        }
    );
}
