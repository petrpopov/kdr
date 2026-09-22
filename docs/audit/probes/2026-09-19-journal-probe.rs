//! Проба 2026-09-19 (разведка журнала): что отвечает hit_test листа JournalSheet
//! в точке `content`, и какие виджеты оригинал прячет в конструкторе (`sub_46F210`,
//! вызовы слота 17 по `this+96`/`this+104`/`ok`/`cancel`).
//!
//! Запуск: cp в crates/kdgame/tests/ и
//! `cargo test -p kdgame --test journal_probe -- --test-threads=1 --nocapture`
//! (файл одноразовый, из tests/ удалить после замера).

use kdgame::logic::interface::{Screen, Table};

const JOURNAL_SHEET: &str = include_str!(
    "/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/interface/JournalSheet.txt"
);

#[test]
fn journal_probe_who_owns_the_content_click() {
    let table = Table::parse("JournalSheet.txt", JOURNAL_SHEET.as_bytes()).unwrap();
    let screen = Screen::from_table(&table).expect("JournalSheet loads");

    // Лист в авторских координатах: origin = (81,39)? нет — у JournalSheet запись 1
    // полигональная, начинающаяся с 92,39. Берём виджеты напрямую.
    for name in ["theme_name", "theme_edit", "content", "content_edit", "ok", "cancel"] {
        let widget = screen.widget(name).expect("widget exists");
        println!(
            "{name:>12}: visible={:>5} body={:?}",
            widget.visible,
            match &widget.body {
                kdgame::logic::interface::Body::Text(_) => "text",
                kdgame::logic::interface::Body::TextBox(_) => "textbox",
                kdgame::logic::interface::Body::Edit(_) => "edit",
                kdgame::logic::interface::Body::MultiEdit(_) => "multiedit",
                kdgame::logic::interface::Body::Static(_) => "static",
                _ => "other",
            }
        );
    }

    // Точка в центре `content` (113,134,599,422): (356, 278) в координатах записи 1
    // минус origin записи 1. Origin записи 1 = левый-верхний угол её региона:
    // полигон начинается с (92,39) => локальная точка = (356-92, 278-39) = (264, 239).
    let (left, top, _, _) = screen.sheet.bounds();
    let (x, y) = (356 - left, 278 - top);
    let hit = screen.hit_test(x, y).map(|w| w.name.to_owned());
    println!("click at content centre ({x},{y}) -> hit_test = {hit:?}");
    // Оригинал: content_edit скрыт (sub_46F210), клик берёт `content`.
    // Порт (до правки): content_edit видим и стоит позже по таблице =>
    // hit_test с хвоста возвращает "content_edit".
}
