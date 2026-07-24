//! Parser + model for the engine's tab-separated menu/screen tables
//! (`Data_unpacked/kdr_scripts/Scripts/interface/*.txt`): a header row of column names, then one
//! row per widget keyed by `name`. Column access is by header name so unknown/reordered columns are
//! tolerated. This is platform-free DATA; the shell (Phase 7) maps it onto skin_ui widgets.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Region {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}
impl Region {
    fn parse(s: &str) -> Option<Region> {
        let n: Vec<i32> = s.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        if n.len() == 4 {
            Some(Region {
                x0: n[0],
                y0: n[1],
                x1: n[2],
                y1: n[3],
            })
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum WidgetKind {
    Button {
        images: [String; 3],
        sounds: [String; 3],
    }, // normal/selected/pushed
    Image {
        image: String,
    },
    Video {
        clip: String,
        looping: bool,
    },
    Static {
        states: u32,
        images: Vec<String>,
        sound: Option<String>,
    }, // checkbox
    Slider {
        track: String,
        step: Option<f32>,
    },
    Link {
        image: String,
        target: String,
    },
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub name: String,
    pub kind: WidgetKind,
    pub region: Region,
    pub tip: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub region: Region,
    pub background: Option<String>,
    pub widgets: Vec<Widget>,
}

#[derive(Debug, PartialEq)]
pub struct ParseError(pub String);

fn is_video(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.ends_with(".bik") || p.ends_with(".mp4")
}

impl Screen {
    pub fn parse(text: &str) -> Result<Screen, ParseError> {
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let header = lines
            .next()
            .ok_or_else(|| ParseError("empty table".into()))?;
        let cols: Vec<&str> = header.split('\t').map(|c| c.trim()).collect();
        let idx = |name: &str| cols.iter().position(|c| *c == name);
        let col = |row: &[&str], name: &str| -> Option<String> {
            idx(name)
                .and_then(|i| row.get(i))
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(String::from)
        };

        let mut screen = Screen {
            region: Region::default(),
            background: None,
            widgets: Vec::new(),
        };
        for line in lines {
            let row: Vec<&str> = line.split('\t').collect();
            let name = col(&row, "name");
            let ty = col(&row, "type");
            let region = col(&row, "region")
                .and_then(|r| Region::parse(&r))
                .unwrap_or_default();
            let image = col(&row, "image");

            // The header/background row has no name and no type.
            if name.is_none() && ty.is_none() {
                screen.region = region;
                screen.background = image;
                continue;
            }
            let name = name.unwrap_or_default();
            let tip = col(&row, "tip");
            let kind = match ty.as_deref() {
                Some("button") => WidgetKind::Button {
                    images: [
                        col(&row, "button_image_normal").unwrap_or_default(),
                        col(&row, "button_image_selected").unwrap_or_default(),
                        col(&row, "button_image_pushed").unwrap_or_default(),
                    ],
                    sounds: [
                        col(&row, "button_sound_normal").unwrap_or_default(),
                        col(&row, "button_sound_selected").unwrap_or_default(),
                        col(&row, "button_sound_pushed").unwrap_or_default(),
                    ],
                },
                Some("widget") if col(&row, "button_image_normal").is_some() => {
                    WidgetKind::Button {
                        images: [
                            col(&row, "button_image_normal").unwrap_or_default(),
                            col(&row, "button_image_selected").unwrap_or_default(),
                            col(&row, "button_image_pushed").unwrap_or_default(),
                        ],
                        sounds: [
                            col(&row, "button_sound_normal").unwrap_or_default(),
                            col(&row, "button_sound_selected").unwrap_or_default(),
                            col(&row, "button_sound_pushed").unwrap_or_default(),
                        ],
                    }
                }
                Some("widget") => match image {
                    Some(img) if is_video(&img) => WidgetKind::Video {
                        clip: img,
                        looping: true,
                    },
                    Some(img) => match col(&row, "link") {
                        Some(target) => WidgetKind::Link { image: img, target },
                        None => WidgetKind::Image { image: img },
                    },
                    None => WidgetKind::Unknown,
                },
                Some("static") => WidgetKind::Static {
                    states: col(&row, "static_states")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(2),
                    images: ["static_image0", "static_image1"]
                        .iter()
                        .filter_map(|c| col(&row, c))
                        .collect(),
                    sound: col(&row, "static_sound_click"),
                },
                Some("slider") => WidgetKind::Slider {
                    track: image.unwrap_or_default(),
                    step: col(&row, "slide_step").and_then(|s| s.parse().ok()),
                },
                _ => WidgetKind::Unknown,
            };
            screen.widgets.push(Widget {
                name,
                kind,
                region,
                tip,
            });
        }
        Ok(screen)
    }

    pub fn widget(&self, name: &str) -> Option<&Widget> {
        self.widgets.iter().find(|w| w.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // A minimal MainMenu-shaped table: header row + background row + one button + one video widget.
    const TSV: &str = "\
name\ttype\tregion\timage\ttip\tbutton_image_normal\tbutton_image_selected\tbutton_image_pushed\tbutton_sound_normal\tbutton_sound_selected\tbutton_sound_pushed
\t\t0,0,800,600\tpictures/interface/MainMenu/interface.tga\t\t\t\t\t\t\t
game\tbutton\t644,229,762,261\t\tmm_tip_game\tpictures/interface/MainMenu/game.tga\tpictures/interface/MainMenu/game_touch.tga\tpictures/interface/MainMenu/game_puch.tga\tmainmenu_button_normal\tmainmenu_button_selected\tmainmenu_button_pushed
rain\twidget\t172,120,626,553\tbinks-kdr/rain.bik\t\t\t\t\t\t\t
";
    #[test]
    fn parses_background_row() {
        let s = Screen::parse(TSV).unwrap();
        assert_eq!(
            s.region,
            Region {
                x0: 0,
                y0: 0,
                x1: 800,
                y1: 600
            }
        );
        assert_eq!(
            s.background.as_deref(),
            Some("pictures/interface/MainMenu/interface.tga")
        );
    }
    #[test]
    fn parses_button_widget() {
        let s = Screen::parse(TSV).unwrap();
        let g = s.widget("game").unwrap();
        assert_eq!(
            g.region,
            Region {
                x0: 644,
                y0: 229,
                x1: 762,
                y1: 261
            }
        );
        assert_eq!(g.tip.as_deref(), Some("mm_tip_game"));
        match &g.kind {
            WidgetKind::Button { images, sounds } => {
                assert_eq!(images[0], "pictures/interface/MainMenu/game.tga");
                assert_eq!(images[1], "pictures/interface/MainMenu/game_touch.tga");
                assert_eq!(images[2], "pictures/interface/MainMenu/game_puch.tga");
                assert_eq!(sounds[0], "mainmenu_button_normal");
            }
            other => panic!("expected Button, got {other:?}"),
        }
    }
    #[test]
    fn video_widget_detected_by_bik_or_mp4_image() {
        let s = Screen::parse(TSV).unwrap();
        match &s.widget("rain").unwrap().kind {
            WidgetKind::Video { clip, looping } => {
                assert_eq!(clip, "binks-kdr/rain.bik");
                assert!(*looping);
            }
            other => panic!("expected Video, got {other:?}"),
        }
    }
    #[test]
    fn missing_columns_tolerated() {
        // A header with only name/type/region still parses (image etc. absent).
        let t = "name\ttype\tregion\nx\tbutton\t1,2,3,4\n";
        let s = Screen::parse(t).unwrap();
        assert_eq!(
            s.widget("x").unwrap().region,
            Region {
                x0: 1,
                y0: 2,
                x1: 3,
                y1: 4
            }
        );
    }

    #[test]
    fn legacy_widget_rows_with_button_art_are_buttons() {
        let t = "name\ttype\tregion\timage\tbutton_image_normal\tbutton_image_selected\tbutton_image_pushed\n\
exit\twidget\t643,541,761,573\told-exit.tga\tback.tga\tback-touch.tga\tback-push.tga\n";
        let screen = Screen::parse(t).unwrap();
        match &screen.widget("exit").unwrap().kind {
            WidgetKind::Button { images, .. } => {
                assert_eq!(images, &["back.tga", "back-touch.tga", "back-push.tga"]);
            }
            other => panic!("expected legacy widget button, got {other:?}"),
        }
    }
}
