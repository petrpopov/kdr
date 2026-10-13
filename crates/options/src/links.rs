//! Ссылки порта на GitHub и версия программы — одно место для окна настроек, окна запуска,
//! главного меню и консоли игры. Добавка порта: у оригинала таких ссылок нет.

/// Страница проекта.
pub const GITHUB_URL: &str = "https://github.com/petrpopov/kdr";

/// Выпуски (готовые сборки для Windows, Linux и Mac).
pub const RELEASES_URL: &str = "https://github.com/petrpopov/kdr/releases";

/// Номер версии порта из `Cargo.toml` (общий для всех программ рабочего пространства).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Строка версии сборки, поставленная программой на старте ([`set_build`]).
static BUILD: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Строка версии по номеру из `Cargo.toml`, коммиту и метке выпуска:
/// * сборка с метки `v*` — номер из метки без `v`: `0.1.0`;
/// * иначе, коммит известен — `0.1.0-dev+abc1234` (ночная, из master, локальная);
/// * ничего не известно (архив исходников без git) — просто `0.1.0`.
#[must_use]
pub fn format_version(base: &str, commit: Option<&str>, release_tag: Option<&str>) -> String {
    fn nonempty(value: Option<&str>) -> Option<&str> {
        value.map(str::trim).filter(|value| !value.is_empty())
    }
    if let Some(tag) = nonempty(release_tag) {
        return tag.trim_start_matches('v').to_owned();
    }
    match nonempty(commit) {
        Some(commit) => format!("{base}-dev+{commit}"),
        None => base.to_owned(),
    }
}

/// Запомнить коммит и метку сборки (зовёт программа на старте через [`crate::init_build_version`]); повторный вызов ничего не меняет.
pub fn set_build(commit: Option<&str>, release_tag: Option<&str>) {
    let _ = BUILD.set(format_version(VERSION, commit, release_tag));
}

/// Версия этой программы: с коммитом, если программа его поставила ([`set_build`]), иначе номер из `Cargo.toml`.
#[must_use]
pub fn version() -> &'static str {
    BUILD.get().map_or(VERSION, String::as_str)
}

/// Короткая подпись «KDRPort 0.1.0-dev+abc1234» для окон, меню и консоли.
#[must_use]
pub fn version_line() -> String {
    format!("KDRPort {}", version())
}

/// Поставить версию сборки из переменных, которые сборочный скрипт программы получил от `build_version::emit()`.
/// Зовётся первой строкой `main` каждой программы порта; макрос, потому что `option_env!` должен читаться при сборке ПРОГРАММЫ, а не `options`.
#[macro_export]
macro_rules! init_build_version {
    () => {
        $crate::links::set_build(
            option_env!("KDRPORT_COMMIT_SHORT"),
            option_env!("KDRPORT_RELEASE_TAG"),
        )
    };
}

/// Байтовые границы каждой ссылки `http://…`/`https://…` в строке: до пробела или кавычки-ёлочки, без хвостовой
/// пунктуации (`.`, `,`, `;`, `:`, `!`, `?`, закрывающие скобки и кавычки).
#[must_use]
pub fn find_urls(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = next_scheme(&text[from..]).map(|offset| from + offset) {
        let scheme_len = if text[start..].starts_with("https://") {
            8
        } else {
            7
        };
        let end = text[start..]
            .find(|ch: char| ch.is_whitespace() || matches!(ch, '<' | '>' | '"' | '«' | '»'))
            .map_or(text.len(), |offset| start + offset);
        let trimmed = text[start..end]
            .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}', '\'', '"'])
            .len();
        if trimmed > scheme_len {
            found.push(start..start + trimmed);
        }
        from = end.max(start + scheme_len);
    }
    found
}

/// Смещение ближайшего `http://` или `https://`.
fn next_scheme(text: &str) -> Option<usize> {
    match (text.find("http://"), text.find("https://")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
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

    #[test]
    fn version_names_the_release_or_the_commit() {
        assert_eq!(
            format_version("0.1.0", Some("abc1234"), Some("v0.1.0")),
            "0.1.0"
        );
        assert_eq!(format_version("0.1.0", None, Some("v0.2.0")), "0.2.0");
        assert_eq!(
            format_version("0.1.0", Some("abc1234"), None),
            "0.1.0-dev+abc1234"
        );
        assert_eq!(
            format_version("0.1.0", Some("abc1234"), Some("")),
            "0.1.0-dev+abc1234",
            "пустая метка = сборка не с метки"
        );
        assert_eq!(format_version("0.1.0", None, None), "0.1.0");
        assert_eq!(format_version("0.1.0", Some(" "), Some("")), "0.1.0");
        assert!(version().starts_with(VERSION));
    }

    #[test]
    fn urls_are_found_anywhere_in_a_line_without_trailing_punctuation() {
        let urls = |text: &str| {
            find_urls(text)
                .into_iter()
                .map(|range| text[range].to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            urls("Страница проекта: https://github.com/petrpopov/kdr"),
            ["https://github.com/petrpopov/kdr"]
        );
        assert_eq!(
            urls("см. http://a.b/c, и (https://x.y/z?q=1#k)."),
            ["http://a.b/c", "https://x.y/z?q=1#k"]
        );
        assert_eq!(
            urls("«https://ru.wikipedia.org/wiki/Рай»"),
            ["https://ru.wikipedia.org/wiki/Рай"]
        );
        assert!(urls("нет ссылок, только https:// и http").is_empty());
        assert!(urls("").is_empty());
        let about = about_text();
        let found = urls(&about);
        assert!(found.iter().any(|url| url == GITHUB_URL));
        assert!(found.iter().any(|url| url == RELEASES_URL));
    }
}
