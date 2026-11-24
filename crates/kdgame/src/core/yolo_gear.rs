//! YOLO: извлечение имплантов с последствиями.
//!
//! Действует, только когда включены YOLO mode ([`super::yolo::enabled`]) и свой ключ
//! [`YOLO_IMPLANT_EXTRACTION_KEY`]; умолчание «как у оригинала». Режим сканера настройкой не был бы честным — его решает игра ([`super::scanner_mode`]).
//! Отдельный файл, а не [`super::yolo`], чтобы не мешать соседним опциям в общем модуле; шов тестов — те же потоковые подмены.
use super::config::{registry_flag, YOLO_IMPLANT_EXTRACTION_KEY};
use std::cell::Cell;

thread_local! {
    static IMPLANT_OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Вынимать импланты с вопросом и последствиями.
#[must_use]
pub fn implant_extraction() -> bool {
    if !super::yolo::enabled() {
        return false;
    }
    if let Some(forced) = IMPLANT_OVERRIDE.with(Cell::get) {
        return forced;
    }
    registry_flag(YOLO_IMPLANT_EXTRACTION_KEY)
}

/// Шов тестов: закрепить галку извлечения для ТЕКУЩЕГО потока (`None` — снять). YOLO mode при этом спрашивается как обычно.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn set_implant_extraction_override(forced: Option<bool>) {
    IMPLANT_OVERRIDE.with(|cell| cell.set(forced));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_off_without_the_master_switch() {
        super::super::yolo::set_thread_override(Some(false));
        set_implant_extraction_override(Some(true));
        assert!(!implant_extraction());
        super::super::yolo::set_thread_override(Some(true));
        assert!(implant_extraction());
        super::super::yolo::set_thread_override(None);
        set_implant_extraction_override(None);
    }

    #[test]
    fn the_key_is_registered_off() {
        use super::super::config::{registered_default, Setting};
        assert_eq!(
            registered_default(YOLO_IMPLANT_EXTRACTION_KEY),
            Some(Setting::Int(0))
        );
    }
}
