//! The boot menu's view of an interface table.
//!
//! The parsing, the geometry and the nine widget classes now live in
//! [`crate::logic::interface`], which is the engine's own `WidgetFactory` (`sub_48B4D0`). This
//! module is the thin projection the Milestone-1 menu shell consumes: rectangles instead of
//! polygons, and a small enum that folds the engine's classes into the four things
//! `shell::scenes::MenuScene` can currently put on screen.
//!
//! Two of the variants below have no counterpart in the original and are marked as such:
//! [`WidgetKind::Video`] and [`WidgetKind::Link`]. KDR's own `MainMenu.txt` hangs `.bik` clips off
//! the plain `image` column of `widget` rows, and the port plays them; the 1.64 engine has no video
//! widget at all.
//!
//! Every screen keeps its full engine model in [`Screen::model`] — the polygons, the anchors, the
//! text styles and the tips are there, whether or not this projection can draw them yet.

use crate::logic::interface::{self, Body, ButtonState, InterfaceError};

/// The bounding box of a widget's region, in the coordinates the table was authored in.
///
/// The engine stores a POINT LIST, not a rectangle ([`interface::Region`]); this is its box, which
/// is all the menu shell blits with. Fourteen shipped regions really are polygons — reach for
/// [`Screen::model`] before assuming a rectangle is the whole truth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Region {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WidgetKind {
    /// Column order — normal, selected, pushed — which is NOT the engine's slot order. See
    /// [`ButtonState`].
    Button {
        images: [String; 3],
        sounds: [String; 3],
    },
    Image {
        image: String,
    },
    /// Port-only: a `widget` row whose `image` is a film. The original has no video widget.
    Video {
        clip: String,
        looping: bool,
    },
    Static {
        states: u32,
        images: Vec<String>,
        sound: Option<String>,
    },
    Slider {
        track: String,
        step: Option<f32>,
    },
    /// Port-only: a decorative `widget` row that carries an anchor. The anchor is a LAYOUT rule in
    /// the original (`Dialog::AddChild`'s second argument), never a navigation target; this variant
    /// exists because the Milestone-1 shell used it as one, and it is kept only so the shell keeps
    /// compiling.
    Link {
        image: String,
        target: String,
    },
    /// Everything this projection has no drawing for yet — text, textbox, edit, multiedit, and an
    /// image-less container.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub name: String,
    pub kind: WidgetKind,
    /// Absolute, i.e. as authored: the engine subtracts the screen's own corner from every child
    /// and adds it back when it computes absolute positions, and this projection short-circuits
    /// that round trip.
    pub region: Region,
    /// The raw `tip` KEY. Resolving it needs `str_res.txt`, which the menu shell does not load.
    pub tip: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Record 1's own region. Every screen has a different one — there is no single interface
    /// resolution, see [`interface::Screen::sheet`].
    pub region: Region,
    pub background: Option<String>,
    pub widgets: Vec<Widget>,
    /// The engine model this was projected from.
    pub model: interface::Screen,
}

/// Kept as the shell's error type; it wraps whatever [`interface::Screen::parse`] refused.
#[derive(Debug, PartialEq)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl std::error::Error for ParseError {}

impl From<InterfaceError> for ParseError {
    fn from(error: InterfaceError) -> ParseError {
        ParseError(error.to_string())
    }
}

fn is_video(path: &str) -> bool {
    let lowered = path.to_ascii_lowercase();
    lowered.ends_with(".bik") || lowered.ends_with(".mp4")
}

impl Screen {
    /// Parse an interface table straight off disk. The files are CP1251, so bytes are the honest
    /// input — `read_to_string` fails outright on every screen that carries Cyrillic.
    ///
    /// # Errors
    /// Whatever [`interface::Screen::parse`] refuses: a table that is not a screen, an unknown
    /// `type`, a repeated widget name.
    pub fn parse_bytes(file: &str, bytes: &[u8]) -> Result<Screen, ParseError> {
        let table = interface::Table::parse(file, bytes)?;
        let model = interface::Screen::from_table(&table)?;
        Ok(Screen::project(model, Some(&table)))
    }

    /// The same for text that is already decoded. Retained for callers holding a `&str`.
    ///
    /// # Errors
    /// See [`Self::parse_bytes`].
    pub fn parse(text: &str) -> Result<Screen, ParseError> {
        Screen::parse_bytes("menu.txt", text.as_bytes())
    }

    /// Fold the engine model into what the Milestone-1 shell draws.
    ///
    /// `table` is only used for one port-side rescue, described at [`button_art_of`]: the shipped
    /// `OptionsMenu.txt` and `VideoMenu.txt` spell their five navigation buttons as `widget` rows
    /// that carry the button columns anyway.
    #[must_use]
    pub fn project(model: interface::Screen, table: Option<&interface::Table>) -> Screen {
        let (origin_x, origin_y) = model.origin();
        let absolute = |region: &interface::Region| {
            let (x0, y0, x1, y1) = region.bounds();
            Region {
                x0: x0 + origin_x,
                y0: y0 + origin_y,
                x1: x1 + origin_x,
                y1: y1 + origin_y,
            }
        };
        let (x0, y0, x1, y1) = model.sheet.bounds();
        let widgets = model
            .widgets
            .iter()
            .map(|widget| Widget {
                name: widget.name.clone(),
                kind: kind_of(
                    widget,
                    table.and_then(|table| button_art_of(table, &widget.name)),
                ),
                region: absolute(&widget.region),
                tip: widget.tip.clone(),
            })
            .collect();
        Screen {
            region: Region { x0, y0, x1, y1 },
            background: model.image.clone(),
            widgets,
            model,
        }
    }

    #[must_use]
    pub fn widget(&self, name: &str) -> Option<&Widget> {
        self.widgets.iter().find(|widget| widget.name == name)
    }
}

/// The button columns of a row the engine built as a plain `widget`.
///
/// **Port-only rescue, and a deliberate divergence.** `sub_48C1E0` never looks at the button
/// columns and creates the widget disabled, so in the original these ten rows
/// (`OptionsMenu.txt` and `VideoMenu.txt`, five each) are dead decoration with no `image` of their
/// own — the menu would have nothing to draw and nothing to click. The port treats them as buttons
/// so those two screens work. Returns `(images, sounds)` in COLUMN order.
fn button_art_of(table: &interface::Table, name: &str) -> Option<([String; 3], [String; 3])> {
    let row = (1..table.len()).find(|row| table.cell(*row, "name") == name)?;
    let normal = table.cell(row, "button_image_normal");
    if normal.is_empty() {
        return None;
    }
    let cell = |column: &str| table.cell(row, column).to_owned();
    Some((
        [
            normal.to_owned(),
            cell("button_image_selected"),
            cell("button_image_pushed"),
        ],
        [
            cell("button_sound_normal"),
            cell("button_sound_selected"),
            cell("button_sound_pushed"),
        ],
    ))
}

fn kind_of(
    widget: &interface::Widget,
    stray_button_art: Option<([String; 3], [String; 3])>,
) -> WidgetKind {
    match &widget.body {
        interface::Body::Button(button) => WidgetKind::Button {
            // Back into column order: the engine keeps normal/pushed/selected.
            images: [
                button.image(ButtonState::Normal).to_owned(),
                button.image(ButtonState::Selected).to_owned(),
                button.image(ButtonState::Pushed).to_owned(),
            ],
            sounds: [
                button.sound(ButtonState::Normal).to_owned(),
                button.sound(ButtonState::Selected).to_owned(),
                button.sound(ButtonState::Pushed).to_owned(),
            ],
        },
        interface::Body::Static(art) => WidgetKind::Static {
            states: art.states,
            images: art
                .images
                .iter()
                .filter(|path| !path.is_empty())
                .cloned()
                .collect(),
            sound: art.sound.clone(),
        },
        interface::Body::Slider(slider) => WidgetKind::Slider {
            track: widget.image.clone().unwrap_or_default(),
            step: slider.step,
        },
        Body::Container => match widget.image.as_deref() {
            _ if stray_button_art.is_some() => {
                let (images, sounds) = stray_button_art.expect("checked");
                WidgetKind::Button { images, sounds }
            }
            Some(image) if is_video(image) => WidgetKind::Video {
                clip: image.to_owned(),
                looping: true,
            },
            Some(image) if widget.link != interface::Link::None => WidgetKind::Link {
                image: image.to_owned(),
                target: format!("{:?}", widget.link),
            },
            Some(image) => WidgetKind::Image {
                image: image.to_owned(),
            },
            None => WidgetKind::Unknown,
        },
        Body::Text(_) | Body::TextBox(_) | Body::Edit(_) | Body::MultiEdit(_) => {
            WidgetKind::Unknown
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A minimal MainMenu-shaped table: header row + screen row + one button + one video widget.
    const TSV: &str = concat!(
        "name\ttype\tregion\timage\ttip\tbutton_image_normal\tbutton_image_selected\t",
        "button_image_pushed\tbutton_sound_normal\tbutton_sound_selected\tbutton_sound_pushed\r\n",
        "\t\t0,0,800,600\tpictures/interface/MainMenu/interface.tga\t\t\t\t\t\t\t\r\n",
        "game\tbutton\t644,229,762,261\t\tmm_tip_game\t",
        "pictures/interface/MainMenu/game.tga\tpictures/interface/MainMenu/game_touch.tga\t",
        "pictures/interface/MainMenu/game_puch.tga\tmainmenu_button_normal\t",
        "mainmenu_button_selected\tmainmenu_button_pushed\r\n",
        "rain\twidget\t172,120,626,553\tbinks-kdr/rain.bik\t\t\t\t\t\t\t\r\n",
    );

    #[test]
    fn parses_background_row() {
        let screen = Screen::parse(TSV).unwrap();
        assert_eq!(
            screen.region,
            Region {
                x0: 0,
                y0: 0,
                x1: 800,
                y1: 600
            }
        );
        assert_eq!(
            screen.background.as_deref(),
            Some("pictures/interface/MainMenu/interface.tga")
        );
    }

    #[test]
    fn parses_button_widget() {
        let screen = Screen::parse(TSV).unwrap();
        let game = screen.widget("game").unwrap();
        assert_eq!(
            game.region,
            Region {
                x0: 644,
                y0: 229,
                x1: 762,
                y1: 261
            }
        );
        assert_eq!(game.tip.as_deref(), Some("mm_tip_game"));
        match &game.kind {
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
        let screen = Screen::parse(TSV).unwrap();
        match &screen.widget("rain").unwrap().kind {
            WidgetKind::Video { clip, looping } => {
                assert_eq!(clip, "binks-kdr/rain.bik");
                assert!(*looping);
            }
            other => panic!("expected Video, got {other:?}"),
        }
    }

    #[test]
    fn missing_columns_tolerated() {
        // A header with only name/type/region still parses; record 1 is the screen either way.
        let table = "name\ttype\tregion\r\n\t\t0,0,10,10\r\nx\tbutton\t1,2,3,4\r\n";
        let screen = Screen::parse(table).unwrap();
        assert_eq!(
            screen.widget("x").unwrap().region,
            Region {
                x0: 1,
                y0: 2,
                x1: 3,
                y1: 4
            }
        );
    }

    #[test]
    fn the_projection_keeps_the_engine_model_underneath() {
        let screen = Screen::parse(TSV).unwrap();
        assert_eq!(screen.model.widgets.len(), 2);
        assert_eq!(
            screen.model.widget("game").expect("game").kind,
            interface::WidgetKind::Button
        );
        // The engine's own slot order, pushed before selected -- the projection above flips it.
        let Body::Button(button) = &screen.model.widget("game").expect("game").body else {
            panic!("expected a button");
        };
        assert_eq!(
            button.images[1],
            "pictures/interface/MainMenu/game_puch.tga"
        );
    }

    #[test]
    fn a_screen_whose_corner_is_not_the_origin_projects_back_to_authored_coordinates() {
        // OptionsScreen and its four pages are authored at 55,78..417,366.
        let table = "name\ttype\tregion\r\n\t\t55,78,417,366\r\nx\tbutton\t60,90,100,110\r\n";
        let screen = Screen::parse(table).unwrap();
        assert_eq!(
            screen.widget("x").unwrap().region,
            Region {
                x0: 60,
                y0: 90,
                x1: 100,
                y1: 110
            }
        );
        // ...while the engine model holds the shifted region the original computes.
        assert_eq!(
            screen.model.widget("x").expect("x").region.bounds(),
            (5, 12, 45, 32)
        );
    }

    #[test]
    fn a_widget_row_carrying_button_art_is_rescued_into_a_button() {
        // OptionsMenu.txt and VideoMenu.txt spell all ten of their navigation buttons this way.
        let table = concat!(
            "name\ttype\tregion\timage\tbutton_image_normal\tbutton_image_selected\t",
            "button_image_pushed\r\n",
            "\t\t0,0,800,600\t\t\t\t\r\n",
            "exit\twidget\t643,541,761,573\t\tback.tga\tback-touch.tga\tback-push.tga\r\n",
        );
        let screen = Screen::parse(table).unwrap();
        match &screen.widget("exit").unwrap().kind {
            WidgetKind::Button { images, .. } => {
                assert_eq!(images, &["back.tga", "back-touch.tga", "back-push.tga"]);
            }
            other => panic!("expected the rescued button, got {other:?}"),
        }
        // The engine model still says what the engine says: a disabled container.
        let model = screen.model.widget("exit").expect("exit");
        assert_eq!(model.kind, interface::WidgetKind::Widget);
        assert!(!model.enabled);
    }

    #[test]
    fn a_table_that_is_not_a_screen_is_refused() {
        let error = Screen::parse("one column of advice\r\nand another\r\n").unwrap_err();
        assert!(error.0.contains("not a screen"), "{error}");
    }
}
