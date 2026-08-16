//! Headless tests for the in-game screen content helpers: `set_widget_text` and
//! `item_card_columns`. No GPU, no game data — synthetic screens built from table strings.

use kdgame::level::scene::{item_card_columns, set_hero_move, set_widget_text};
use kdgame::logic::interface::{Body, Screen};

/// Builds a minimal screen with one `text` widget (`"lbl"`) and one `textbox` widget (`"box"`).
fn screen_with_text_and_textbox() -> Screen {
    let table = "\
type\tname\tregion\ttext_font\ttext_color\ttext_text\ttext_align\ttextbox_font\ttextbox_color\ttextbox_text\ttextbox_align\r\n\
screen\tTestScreen\t\"0,0,500,600\"\t\t\t\t\t\t\t\t\r\n\
text\tlbl\t\"10,10,100,30\"\toskar\t0x00FF00\toriginal_label\tleft\t\t\t\t\r\n\
textbox\tbox\t\"10,40,400,500\"\t\t\t\t\tsmallest\t0x00FF00\toriginal_box\twide|top\r\n\
";
    // Pure ASCII on purpose: the sheet needs no CP1251 encoder, and making the
    // crate's test-only one public just to build a fixture would widen the crate's API.
    Screen::parse("TestScreen.txt", table.as_bytes()).expect("parse")
}

#[test]
fn set_widget_text_writes_into_a_text_and_into_a_textbox_alike() {
    let mut screen = screen_with_text_and_textbox();

    // Pre-conditions: the widgets hold the authored text.
    match &screen.widget("lbl").unwrap().body {
        Body::Text(s) => assert_eq!(s.text, "original_label"),
        _ => panic!("lbl should be Text"),
    }
    match &screen.widget("box").unwrap().body {
        Body::TextBox(tb) => assert_eq!(tb.style.text, "original_box"),
        _ => panic!("box should be TextBox"),
    }

    // Write into both.
    set_widget_text(&mut screen, "lbl", "hello".to_owned());
    set_widget_text(&mut screen, "box", "world".to_owned());

    match &screen.widget("lbl").unwrap().body {
        Body::Text(s) => assert_eq!(s.text, "hello"),
        _ => panic!("lbl should be Text"),
    }
    match &screen.widget("box").unwrap().body {
        Body::TextBox(tb) => assert_eq!(tb.style.text, "world"),
        _ => panic!("box should be TextBox"),
    }

    // Writing to a non-existent widget does not panic and does not change anything.
    set_widget_text(&mut screen, "no_such_widget", "nope".to_owned());
    match &screen.widget("lbl").unwrap().body {
        Body::Text(s) => assert_eq!(s.text, "hello", "lbl must stay unchanged"),
        _ => panic!("lbl should be Text"),
    }
    match &screen.widget("box").unwrap().body {
        Body::TextBox(tb) => assert_eq!(tb.style.text, "world", "box must stay unchanged"),
        _ => panic!("box should be TextBox"),
    }

    // Writing to the `screen` widget itself (type = screen, not text) — silently ignored.
    set_widget_text(&mut screen, "TestScreen", "ignored".to_owned());
    match &screen.widget("lbl").unwrap().body {
        Body::Text(s) => assert_eq!(s.text, "hello", "lbl must stay unchanged"),
        _ => panic!("lbl should be Text"),
    }
}

/// ⭐ Экран героя вне боя: `move` показывает `---/NNN`, в бою — `NNN/NNN`.
///
/// Идёт тем же путём, что и кадр игры (`GameScene::sync_in_game_screens` → `set_hero_move`), и по
/// НАСТОЯЩЕЙ строке шипнутого `InventoryScreen.txt`: `move | text | 269,483,334,499 | msg_s |
/// 16666600 | 000/000 | hcenter|vcenter`. Авторский текст `000/000` здесь не декорация — он и
/// подтверждает три знакоместа под каждое число.
#[test]
fn out_of_combat_the_hero_screen_shows_only_the_maximum_movepoints() {
    let table = "\
name\ttype\tregion\ttext_font\ttext_color\ttext_text\ttext_align\r\n\
\t\t0,0,640,480\t\t\t\t\r\n\
move\ttext\t269,483,334,499\tmsg_s\t16666600\t000/000\thcenter|vcenter\r\n\
health\ttext\t267,407,290,425\tmsg_s\t16666600\t0\tright|vcenter\r\n\
maxhealth\ttext\t299,407,323,425\tmsg_s\t16666600\t0\tleft|vcenter\r\n\
";
    let mut screen = Screen::parse("InventoryScreen.txt", table.as_bytes()).expect("parse");
    let move_text = |screen: &Screen| match &screen.widget("move").expect("move").body {
        Body::Text(style) => style.text.clone(),
        other => panic!("`move` must be a Text widget, got {other:?}"),
    };

    // Авторский плейсхолдер до первого обновления.
    assert_eq!(move_text(&screen), "000/000");

    // Вне боя маскируются ТОЛЬКО текущие: `---/%0.3d` << max.
    set_hero_move(&mut screen, 17, 50, false);
    assert_eq!(move_text(&screen), "---/050");

    // В бою — `%0.3d/%0.3d` << current << max, три цифры с ведущими нулями.
    set_hero_move(&mut screen, 17, 50, true);
    assert_eq!(move_text(&screen), "017/050");

    // ⛔ И обратно: маска не залипает.
    set_hero_move(&mut screen, 17, 50, false);
    assert_eq!(move_text(&screen), "---/050");

    // ⛔ Здоровье на этом экране развилку по бою не знает и остаётся тем, чем было.
    assert_eq!(
        match &screen.widget("health").expect("health").body {
            Body::Text(style) => style.text.clone(),
            other => panic!("{other:?}"),
        },
        "0"
    );
}

#[test]
fn the_two_columns_of_the_item_card_have_the_same_number_of_lines() {
    let pairs = vec![
        ("Вес".to_owned(), "0.5".to_owned()),
        ("Цена".to_owned(), "450".to_owned()),
        ("Урон".to_owned(), "0-6".to_owned()),
        ("Патрон".to_owned(), "du_shell".to_owned()),
    ];
    let (left, right) = item_card_columns(&pairs);

    assert_eq!(left.lines().count(), 4, "left must have 4 lines");
    assert_eq!(right.lines().count(), 4, "right must have 4 lines");
    assert_eq!(left.lines().count(), right.lines().count());
    assert_eq!(left.lines().next().unwrap(), "Вес", "first label");
    assert_eq!(right.lines().next().unwrap(), "0.5", "first value");
    assert_eq!(left.lines().nth(3).unwrap(), "Патрон", "last label");
    assert_eq!(right.lines().nth(3).unwrap(), "du_shell", "last value");
}
