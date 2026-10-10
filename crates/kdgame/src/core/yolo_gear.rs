//! YOLO: две затеи про снаряжение — извлечение имплантов с последствиями и режим сканера.
//!
//! Обе действуют, только когда включены YOLO mode ([`super::yolo::enabled`]) и их собственный ключ.
//! Ключи — [`YOLO_IMPLANT_EXTRACTION_KEY`], [`YOLO_SCANNER_MODE_KEY`]; умолчание «как у оригинала».
//! Отдельный файл, а не [`super::yolo`], чтобы не мешать соседним затеям в общем модуле; шов тестов — те же потоковые подмены.
use super::config::{
    registry_flag, registry_int, YOLO_IMPLANT_EXTRACTION_KEY, YOLO_SCANNER_MODE_KEY,
};
use std::cell::Cell;

thread_local! {
    static IMPLANT_OVERRIDE: Cell<Option<bool>> = const { Cell::new(None) };
    static SCANNER_OVERRIDE: Cell<Option<ScannerMode>> = const { Cell::new(None) };
}

/// Как работает сканер.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScannerMode {
    /// 1.64: ЛКМ по иконке — импульс за очки действия (`sub_56B5D0` → `sub_5303D0`).
    Pulse164,
    /// Доремастер: пока сканер активный предмет, тела видны сквозь стены в обычном конусе (`sub_58F7D0`/`sub_58F930`).
    PreRemaster,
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

/// Режим сканера; без YOLO mode всегда импульс 1.64.
#[must_use]
pub fn scanner_mode() -> ScannerMode {
    if !super::yolo::enabled() {
        return ScannerMode::Pulse164;
    }
    if let Some(forced) = SCANNER_OVERRIDE.with(Cell::get) {
        return forced;
    }
    if registry_int(YOLO_SCANNER_MODE_KEY) == 1 {
        ScannerMode::PreRemaster
    } else {
        ScannerMode::Pulse164
    }
}

/// Шов тестов: закрепить галку извлечения для ТЕКУЩЕГО потока (`None` — снять). YOLO mode при этом спрашивается как обычно.
pub fn set_implant_extraction_override(forced: Option<bool>) {
    IMPLANT_OVERRIDE.with(|cell| cell.set(forced));
}

/// Шов тестов: закрепить режим сканера для ТЕКУЩЕГО потока (`None` — снять).
pub fn set_scanner_mode_override(forced: Option<ScannerMode>) {
    SCANNER_OVERRIDE.with(|cell| cell.set(forced));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_are_off_without_the_master_switch() {
        super::super::yolo::set_thread_override(Some(false));
        set_implant_extraction_override(Some(true));
        set_scanner_mode_override(Some(ScannerMode::PreRemaster));
        assert!(!implant_extraction());
        assert_eq!(scanner_mode(), ScannerMode::Pulse164);
        super::super::yolo::set_thread_override(Some(true));
        assert!(implant_extraction());
        assert_eq!(scanner_mode(), ScannerMode::PreRemaster);
        super::super::yolo::set_thread_override(None);
        set_implant_extraction_override(None);
        set_scanner_mode_override(None);
    }

    #[test]
    fn the_keys_are_registered_off() {
        use super::super::config::{registered_default, Setting};
        assert_eq!(
            registered_default(YOLO_IMPLANT_EXTRACTION_KEY),
            Some(Setting::Int(0))
        );
        assert_eq!(
            registered_default(YOLO_SCANNER_MODE_KEY),
            Some(Setting::Int(0))
        );
    }
}
