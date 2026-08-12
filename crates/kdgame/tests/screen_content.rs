//! Headless tests for the in-game screen content helpers: `set_widget_text` and
//! `item_card_columns`. No GPU, no game data — synthetic screens built from table strings.

use kdgame::level::scene::{item_card_columns, set_widget_text};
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
