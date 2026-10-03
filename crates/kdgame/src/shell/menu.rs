//! Взгляд меню запуска на интерфейсную таблицу.
//!
//! Разбор, геометрия и девять классов виджетов живут в [`crate::logic::interface`] — собственной `WidgetFactory` движка (`sub_48B4D0`). Этот модуль — тонкая проекция, которую потребляет оболочка меню: прямоугольники вместо многоугольников и малое перечисление, сворачивающее классы движка в четыре вещи, которые `shell::scenes::MenuScene` сейчас умеет выводить на экран.
//!
//! У двух вариантов ниже нет аналога в оригинале, и они помечены так: [`WidgetKind::Video`] и [`WidgetKind::Link`]. Собственный `MainMenu.txt` КДР вешает клипы `.bik` на обычную колонку `image` строк `widget`, и порт их играет; у движка 1.64 видеовиджета нет вовсе.
//!
//! Каждый экран хранит полную модель движка в [`Screen::model`]: многоугольники, якоря, стили текста и подсказки там есть, умеет ли проекция их уже рисовать или нет.

use crate::logic::interface::{self, Body, ButtonState, InterfaceError};

/// Ограничивающий прямоугольник области виджета, в координатах, в которых писалась таблица.
///
/// Движок хранит СПИСОК ТОЧЕК, а не прямоугольник ([`interface::Region`]); это его габарит, всё, чем блитит оболочка меню. Четырнадцать поставочных областей действительно многоугольники — прежде чем считать прямоугольник всей правдой, смотри [`Screen::model`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Region {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WidgetKind {
    /// Порядок колонок — normal, selected, pushed — НЕ совпадает с порядком слотов движка. См. [`ButtonState`].
    Button {
        images: [String; 3],
        sounds: [String; 3],
    },
    Image {
        image: String,
    },
    /// Только порт: строка `widget`, чей `image` — фильм. У оригинала видеовиджета нет.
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
    /// Только порт: декоративная строка `widget` с якорем. У оригинала якорь — правило РАСКЛАДКИ (второй аргумент `Dialog::AddChild`), а не цель навигации; вариант существует, потому что оболочка так его использовала, и сохранён только затем, чтобы оболочка продолжала компилироваться.
    Link {
        image: String,
        target: String,
    },
    /// Всё, для чего у этой проекции пока нет рисования: текст, текстбокс, поле правки, мультиполе и контейнер без картинки.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub name: String,
    pub kind: WidgetKind,
    /// Абсолютная, то есть как написана: движок вычитает собственный угол экрана у каждого ребёнка и прибавляет обратно при расчёте абсолютных позиций, а проекция этот круг туда и обратно замыкает накоротко.
    pub region: Region,
    /// Сырой КЛЮЧ `tip`. Его разрешение требует `str_res.txt`, которого оболочка меню не грузит.
    pub tip: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Собственная область записи 1. У каждого экрана она своя — единого разрешения интерфейса нет, см. [`interface::Screen::sheet`].
    pub region: Region,
    pub background: Option<String>,
    pub widgets: Vec<Widget>,
    /// Модель движка, из которой это спроецировано.
    pub model: interface::Screen,
}

/// Сохранён как тип ошибки оболочки; оборачивает всё, от чего отказался [`interface::Screen::parse`].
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
    /// Разбирает интерфейсную таблицу прямо с диска. Файлы в CP1251, поэтому честный вход — байты: `read_to_string` падает целиком на каждом экране с кириллицей.
    ///
    /// # Errors
    /// Всё, от чего отказывается [`interface::Screen::parse`]: таблица, не являющаяся экраном, неизвестный `type`, повторное имя виджета.
    pub fn parse_bytes(file: &str, bytes: &[u8]) -> Result<Screen, ParseError> {
        let table = interface::Table::parse(file, bytes)?;
        let model = interface::Screen::from_table(&table)?;
        Ok(Screen::project(model, Some(&table)))
    }

    /// То же для уже декодированного текста. Оставлено для вызывающих с `&str`.
    ///
    /// # Errors
    /// См. [`Self::parse_bytes`].
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn parse(text: &str) -> Result<Screen, ParseError> {
        Screen::parse_bytes("menu.txt", text.as_bytes())
    }

    /// Сворачивает модель движка в то, что рисует оболочка.
    ///
    /// `table` нужна лишь для одного спасения на стороне порта, описанного у [`button_art_of`]: поставочные `OptionsMenu.txt` и `VideoMenu.txt` пишут свои пять кнопок навигации как строки `widget`, которые всё равно несут колонки кнопок.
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

/// Колонки кнопки строки, которую движок построил как обычный `widget`.
///
/// Спасение только порта и осознанное расхождение: `sub_48C1E0` колонки кнопок не смотрит и создаёт виджет отключённым, так что у оригинала эти десять строк (`OptionsMenu.txt` и `VideoMenu.txt`, по пять) — мёртвая декорация без собственного `image`, и меню нечего было бы рисовать и нечего кликать. Порт считает их кнопками, чтобы эти два экрана работали. Возвращает `(images, sounds)` в порядке КОЛОНОК.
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
            // Обратно в порядок колонок: движок хранит normal/pushed/selected.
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

    // Минимальная таблица вида MainMenu: строка заголовка + строка экрана + одна кнопка + один видеовиджет.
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
        // Заголовок только из name/type/region всё равно разбирается; запись 1 — экран в любом случае.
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
        // Собственный порядок слотов движка, pushed перед selected — проекция выше его меняет.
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
        // OptionsScreen и его четыре страницы написаны в 55,78..417,366.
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
        // ...а модель движка держит сдвинутую область, которую считает оригинал.
        assert_eq!(
            screen.model.widget("x").expect("x").region.bounds(),
            (5, 12, 45, 32)
        );
    }

    #[test]
    fn a_widget_row_carrying_button_art_is_rescued_into_a_button() {
        // OptionsMenu.txt и VideoMenu.txt пишут так все десять кнопок навигации.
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
        // Модель движка всё ещё говорит то, что говорит движок: отключённый контейнер.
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
