//! Открыть адрес в браузере системы: ссылки порта на страницу проекта (главное меню, консоль `about`). Добавка порта, у оригинала ссылок нет.
//!
//! В модульных тестах браузер не запускается: адрес только записывается в журнал потока ([`take_opened`]).

#[cfg(test)]
thread_local! {
    static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Открывает `url` в браузере системы, не дожидаясь его. Ошибка (нет браузера) — текстом для журнала или консоли.
///
/// # Errors
/// Система не смогла открыть адрес.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        OPENED.with(|opened| opened.borrow_mut().push(url.to_owned()));
        Ok(())
    }
    #[cfg(not(test))]
    {
        open::that_detached(url).map_err(|error| format!("не открылся браузер для {url}: {error}"))
    }
}

/// Адреса, «открытые» этим потоком с прошлого вызова (только для тестов).
#[cfg(test)]
pub fn take_opened() -> Vec<String> {
    OPENED.with(|opened| std::mem::take(&mut *opened.borrow_mut()))
}
