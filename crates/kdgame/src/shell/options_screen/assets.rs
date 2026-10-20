//! Картинки экрана настроек: подсказка, экран, TGA, выбор и наложение с обрезкой.

use super::*;

/// {ВЫВОД ПОРТА, не доказано} КАКУЮ из 22 поставочных подсказок показывает панель.
///
/// Селектор — `OptionsScreen::TipOfTheDay` слот 17 (`sub_480E70`, 775 байт), который разведка не читала, так что «первая? случайная? счётчик в реестре?» действительно открыто (то же говорит док модуля `crates/kdgame/src/logic/tips.rs`). Порт берёт ПЕРВУЮ подсказку детерминированно: случайная сделала бы каждый скриншот и каждый тест невоспроизводимым, а счётчику нужен слот постоянства, для которого у конфига нет ключа.
pub(super) const TIP_INDEX: usize = 0;

/// `Scripts/interface/TipOfTheDay.txt` с единственным виджетом `tip`, несущим подсказку.
///
/// Лист — `55,78,417,366`, тот же бокс, что у четырёх страниц настроек, а его единственный виджет — `text` в `65,78,407,366`, гарнитура `mila_s`, цвет `65280`, `hcenter|vcenter`. Всё это — ДАННЫЕ; написана здесь только строка, ровно как сделал бы `sub_480E70`.
pub(super) fn load_tip_panel(assets: &Assets) -> Option<crate::logic::interface::Screen> {
    let bytes = std::fs::read(assets.screen_file("TipOfTheDay")).ok()?;
    let mut screen = crate::logic::interface::Screen::parse("TipOfTheDay.txt", &bytes).ok()?;
    let tips = crate::logic::tips::Tips::load(assets).ok()?;
    // Написанный `text_text` — заглушка `tip of the day`; оставленная, она печатала бы игроку английские леса, поэтому таблица без пригодной подсказки очищает её.
    let text = tips.get(TIP_INDEX).unwrap_or_default().to_owned();
    crate::level::scene::set_widget_text(&mut screen, "tip", text);
    Some(screen)
}
