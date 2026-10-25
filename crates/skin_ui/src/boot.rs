//! Метки подъёма окна и видеочасти: сами печатать некому (часы подъёма живут в игре), поэтому игра ставит сюда свою функцию меток, а окно зовёт её по этапам.

use std::sync::OnceLock;

static SINK: OnceLock<fn(&str)> = OnceLock::new();

/// Ставит получателя меток (повторный вызов ничего не меняет). Без него метки молчат.
pub fn set_mark_sink(sink: fn(&str)) {
    let _ = SINK.set(sink);
}

/// Метка этапа подъёма.
pub(crate) fn mark(label: &str) {
    if let Some(sink) = SINK.get() {
        sink(label);
    }
}
