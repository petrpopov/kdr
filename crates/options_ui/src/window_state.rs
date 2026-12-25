//! Размер, положение и «развёрнуто» окна настроек между запусками.
//!
//! Хранит сам eframe (`NativeOptions::persist_window` + `persistence_path`): он снимает с окна размер в
//! логических точках, положение в пикселях, «развёрнуто»/«во весь экран», при следующем запуске ужимает
//! размер до самого большого подключённого монитора, а на Windows ещё и возвращает окно на монитор (там
//! окно на отключённом мониторе становится невидимым; macOS двигает его на экран сама). Свой формат с
//! положением этого не умел бы: до создания окна список мониторов знает только eframe.
//!
//! Файл — [`FILE_NAME`] в папке пользователя KDRPort (`options::game_dir::user_dir`, рядом с `port.cfg`;
//! `KDR_USER_DIR` подменяет её). Отдельный файл, а не ключ в `port.cfg`: формат RON пишет eframe, `port.cfg`
//! читает и игра, и окно настроек показывает его ключи — служебным размерам окна там не место.
//!
//! Сверх eframe на первом кадре [`fit_inner_size`] ужимает окно до ТЕКУЩЕГО монитора (eframe меряет
//! самый большой) и поднимает до минимального размера (файл могли поправить руками).

use eframe::egui::{vec2, Vec2};
use std::path::{Path, PathBuf};

/// Ключ `port.cfg`: запоминать ли окно настроек. Окна игры не касается: его размер задают только ширина и высота.
pub const REMEMBER_KEY: &str = "port.window.remember_size";

/// Имя файла состояния окна в папке пользователя.
pub const FILE_NAME: &str = "options_window.ron";

/// Наименьший размер окна (логические точки): уже вёрстка вкладок не помещается.
pub const MIN_INNER_SIZE: Vec2 = vec2(640.0, 420.0);

/// Размер окна по умолчанию (первый запуск, нет сохранённого).
pub const DEFAULT_INNER_SIZE: Vec2 = vec2(1160.0, 760.0);

/// Запас под заголовок окна и панели системы: окно на весь монитор без него вылезает за край.
const MONITOR_MARGIN: Vec2 = vec2(0.0, 48.0);

/// Где хранить состояние окна. `None` — не хранить: размер задан флагом (`--size`, снимки должны быть
/// одинаковыми) или папки пользователя нет.
pub fn store_path(explicit_size: bool, user_dir: Option<&Path>) -> Option<PathBuf> {
    if explicit_size {
        return None;
    }
    user_dir.map(|dir| dir.join(FILE_NAME))
}

/// Путь, куда eframe ничего не запишет и откуда ничего не прочтёт, когда хранить не нужно: без
/// `persistence_path` eframe взял бы свою папку по имени программы. Имя с номером процесса, файла там
/// нет, а окно с `persist_window = false` и без памяти egui ничего не помечает к записи.
pub fn unused_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "kdrport-options-nostore-{}.ron",
        std::process::id()
    ))
}

/// Размер, до которого надо поправить окно на первом кадре, или `None`, если он уже годится.
/// `inner` — текущий внутренний размер, `monitor` — размер текущего монитора (точки), если известен.
/// Экран ограничивает и начальный размер, и минимум для необычно маленьких рабочих областей.
pub fn fit_inner_size(inner: Vec2, monitor: Option<Vec2>, min: Vec2) -> Option<Vec2> {
    let mut fit = inner.max(min);
    if let Some(monitor) = monitor.filter(|m| m.x > 0.0 && m.y > 0.0) {
        fit = fit.min((monitor - MONITOR_MARGIN).max(Vec2::splat(1.0)));
    }
    ((fit - inner).length() > 0.5).then_some(fit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_path_in_user_dir_unless_size_is_given() {
        let dir = Path::new("/tmp/kdr-user");
        assert_eq!(store_path(false, Some(dir)), Some(dir.join(FILE_NAME)));
        assert_eq!(
            store_path(true, Some(dir)),
            None,
            "--size перебивает сохранённое"
        );
        assert_eq!(store_path(false, None), None);
    }

    #[test]
    fn fitting_size_is_left_alone() {
        assert_eq!(
            fit_inner_size(
                vec2(1200.0, 800.0),
                Some(vec2(1920.0, 1080.0)),
                MIN_INNER_SIZE
            ),
            None
        );
        assert_eq!(
            fit_inner_size(vec2(1200.0, 800.0), None, MIN_INNER_SIZE),
            None
        );
    }

    #[test]
    fn size_from_a_bigger_monitor_shrinks_to_the_current_one() {
        // Сохранили на 2560×1440, запустили на ноутбуке 1440×900.
        let fit = fit_inner_size(
            vec2(2400.0, 1350.0),
            Some(vec2(1440.0, 900.0)),
            MIN_INNER_SIZE,
        );
        assert_eq!(fit, Some(vec2(1440.0, 900.0) - MONITOR_MARGIN));
        // Ужимается только то, что не помещается.
        let fit = fit_inner_size(
            vec2(1000.0, 1350.0),
            Some(vec2(1440.0, 900.0)),
            MIN_INNER_SIZE,
        );
        assert_eq!(fit, Some(vec2(1000.0, 900.0 - MONITOR_MARGIN.y)));
    }

    #[test]
    fn minimum_size_is_limited_by_the_display() {
        let fit = fit_inner_size(
            vec2(300.0, 200.0),
            Some(vec2(1920.0, 1080.0)),
            MIN_INNER_SIZE,
        );
        assert_eq!(fit, Some(MIN_INNER_SIZE));
        // Размер не должен вылезать за маленький монитор.
        let fit = fit_inner_size(
            vec2(1000.0, 700.0),
            Some(vec2(640.0, 480.0)),
            MIN_INNER_SIZE,
        );
        assert_eq!(fit, Some(vec2(640.0, 432.0)));
    }

    #[test]
    fn fresh_window_is_wide_but_stays_on_small_screens() {
        assert_eq!(DEFAULT_INNER_SIZE, vec2(1160.0, 760.0));
        let fit =
            fit_inner_size(DEFAULT_INNER_SIZE, Some(vec2(640.0, 480.0)), MIN_INNER_SIZE).unwrap();
        assert!(fit.x <= 640.0 && fit.y <= 440.0);
    }
}
