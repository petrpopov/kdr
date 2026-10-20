//! Как работает сканер — решает игра запуска, а не настройка.
//!
//! У `kdgame.exe` (ремастер, «Власть Закона») сканер — импульс по ЛКМ на значке (`sub_56B5D0` → `sub_5303D0`). У доремастера 1.8 (`game.exe` `sub_58F7D0`/`sub_58F930`) кнопки нет: пока сканер — активный предмет, тела видны сквозь стены в обычном конусе.
use super::game_dir::GameKind;
use std::cell::Cell;

thread_local! {
    static OVERRIDE: Cell<Option<ScannerMode>> = const { Cell::new(None) };
}

/// Как работает сканер.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScannerMode {
    /// 1.64: ЛКМ по иконке — импульс за очки действия (`sub_56B5D0` → `sub_5303D0`).
    Pulse164,
    /// Доремастер: пока сканер активный предмет, тела видны сквозь стены в обычном конусе (`sub_58F7D0`/`sub_58F930`).
    PreRemaster,
}

/// Режим сканера игры `game` (обычно `Assets::game` сцены).
#[must_use]
pub fn scanner_mode(game: GameKind) -> ScannerMode {
    if let Some(forced) = OVERRIDE.with(Cell::get) {
        return forced;
    }
    if game == GameKind::PreRemaster18 {
        ScannerMode::PreRemaster
    } else {
        ScannerMode::Pulse164
    }
}

/// Шов тестов: закрепить режим для ТЕКУЩЕГО потока (`None` — снять); данные одной игры проверяют оба поведения.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn set_scanner_mode_override(forced: Option<ScannerMode>) {
    OVERRIDE.with(|cell| cell.set(forced));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_decides_the_scanner() {
        assert_eq!(
            scanner_mode(GameKind::PreRemaster18),
            ScannerMode::PreRemaster
        );
        for game in [
            GameKind::KdrRemaster,
            GameKind::PowerOfLaw,
            GameKind::Unknown,
        ] {
            assert_eq!(scanner_mode(game), ScannerMode::Pulse164, "{game:?}");
        }
    }
}
