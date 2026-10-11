//! Ссылки порта на GitHub и версия программы — одно место для окна настроек, окна запуска,
//! главного меню и консоли игры. Добавка порта: у оригинала таких ссылок нет.

/// Страница проекта.
pub const GITHUB_URL: &str = "https://github.com/petrpopov/kdr";

/// Выпуски (готовые сборки для Windows, Linux и Mac).
pub const RELEASES_URL: &str = "https://github.com/petrpopov/kdr/releases";

/// Версия порта (общая для всех программ рабочего пространства).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Короткая подпись «KDRPort 0.1.0» для окон и меню.
#[must_use]
pub fn version_line() -> String {
    format!("KDRPort {VERSION}")
}

/// Ответ команды консоли `about`: версия и ссылки, по строке на пункт.
#[must_use]
pub fn about_text() -> String {
    format!(
        "{}\nСтраница проекта: {GITHUB_URL}\nВыпуски: {RELEASES_URL}\nСправка по настройкам: {}README.md",
        version_line(),
        crate::wiki::WIKI_BASE_URL
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_point_to_the_project_and_the_version_is_filled() {
        assert!(RELEASES_URL.starts_with(GITHUB_URL));
        assert!(crate::wiki::WIKI_BASE_URL.starts_with(GITHUB_URL));
        assert!(!VERSION.is_empty());
        assert!(version_line().ends_with(VERSION));
        let about = about_text();
        assert!(about.contains(GITHUB_URL) && about.contains(RELEASES_URL));
    }
}
