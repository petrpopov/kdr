//! Единственный законный пропуск теста — когда нет ДАННЫХ, которые слой не обязан иметь.
//!
//! Законно пропускать: нет необязательной игры (`KDR_STOCK_DIR`, `KDR_PC18_DIR`), нет файла,
//! который бывает не в каждой установке, нет адаптера wgpu у теста вне слоя `gpu`, нет каталога
//! игры у теста быстрого слоя. Незагрузившийся уровень, ошибка разбора, «сценарий не сложился» —
//! НЕ пропуск, а падение (`expect`/`panic!`): иначе тест зеленеет, ничего не проверив.
//!
//! Строка пропуска одна на весь крейт: `ПРОПУСК <имя теста>: нет данных — <что>` — её видно в
//! `cargo test -- --nocapture` и легко найти поиском.

use std::fmt::Display;

/// Имя текущего теста (поток `libtest` назван по тесту), иначе `?`.
fn test_name() -> String {
    std::thread::current().name().unwrap_or("?").to_owned()
}

/// Печатает строку пропуска: тесту не хватает данных `what`. Вызывающий сразу выходит из теста.
pub fn no_data(what: impl Display) {
    eprintln!("ПРОПУСК {}: нет данных — {what}", test_name());
}

/// `value`, если данные есть; иначе печатает строку пропуска ([`no_data`]) и отдаёт `None`.
///
/// ```ignore
/// let Some(stock) = skip::unless(stock_dir(), "KDR_STOCK_DIR не задан") else { return };
/// ```
pub fn unless<T>(value: Option<T>, what: impl Display) -> Option<T> {
    if value.is_none() {
        no_data(what);
    }
    value
}

/// Есть ли распакованная установка игры (`KDR_GAME_DIR`/`KDR_REMASTER_DIR`) — для тестов
/// БЫСТРОГО слоя, которые идут и без игры. Нет — строка пропуска и `None`. Тестам слоёв
/// `scene`/`corpus`/`gpu` это не нужно: им [`super::paths::game_dir`] (падает без данных).
pub fn game_dir() -> Option<std::path::PathBuf> {
    unless(
        super::paths::try_game_dir(),
        "нет установки игры (KDR_GAME_DIR/KDR_REMASTER_DIR)",
    )
}
