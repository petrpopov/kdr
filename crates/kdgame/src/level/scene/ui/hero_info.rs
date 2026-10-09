//! Интерфейс: биография героя (`HeroInfoScreen`) — кнопка `info` листа персонажа.
//!
//! `{ДИЗ}` Кнопка `info` (`InventoryScreen.txt`, `is_tip_info`) — команда 3 контроллера `InventoryFormImp3` (`sub_58A560` case 3) → `sub_550760(герой)`: берёт у сущности героя два поля (`+4` — `sys_name`, `+28` — биография) и зовёт `sub_45E4C0(HeroInfoScreen, …)`.
//! Это НЕ `Screens::show`: `sub_45E4C0` прячет братьев (лист персонажа) с запоминанием видимости, показывает себя, кладёт текст в `content` и портрет `<sys_name>_talk.tga` в `portrait` (`sub_45F500`: `content.+220(2)` — в начало, затем `SetText`), крутит свой вложенный цикл `ModalLoop` (`sub_4AEB40`) и по выходу возвращает видимость братьям.
//! Закрывают: кнопка `ok` и четыре клавиши Esc / Enter / Space / NumEnter (`sub_45F9A0`, слот 37: `byte_70DB89`/`0x70DBA4`/`0x70DBC1`/`0x70DC24`). Мышь по тексту окно не закрывает.

use crate::level::scene::*;
use crate::logic::screens::GameScreenState;

/// Имя текстбокса биографии и листа.
const CONTENT_WIDGET: &str = "content";

impl GameScene {
    /// ≙ `sub_550760`: показать биографию выделенного героя поверх открытого листа персонажа. Нет выделенного тела или лист не загружен — ничего.
    pub(in crate::level::scene) fn open_hero_info(&mut self) {
        let below = self.ui.screens.current();
        if below == GameScreenState::HeroInfo
            || self
                .world
                .selected
                .and_then(|index| self.try_body(index))
                .is_none()
            || !self.ui.in_game_screens.contains_key("HeroInfoScreen")
        {
            return;
        }
        // `{ДИЗ}` `sub_45F500`: портрет `<sys_name>_talk.tga` грузится при показе (`sub_460010(путь)` → `portrait->vt[76]`). Кэш порта несёт `_talk` только тех, кто уже говорил в окне реплики, — без догрузки у Хакера фото не было.
        if let Some(sys_name) = self
            .world
            .selected
            .and_then(|index| self.try_body(index))
            .map(|placement| placement.sys_name.clone())
        {
            self.ensure_picture(&crate::logic::say::portrait_path(&sys_name));
        }
        self.ui.hero_info_return = Some(below);
        // Не `open_screen`: лист персонажа не закрывается (у оригинала он спрятан, не снесён) — очки умения не коммитятся, слоты не перекладываются.
        self.ui.screens.open(GameScreenState::HeroInfo);
        // `sub_45F500`: `content.+220(2)` до `SetText` — текст читают с начала.
        if let Some(crate::logic::interface::Body::TextBox(text_box)) = self
            .ui
            .in_game_screens
            .get_mut("HeroInfoScreen")
            .and_then(|screen| screen.widget_mut(CONTENT_WIDGET))
            .map(|widget| &mut widget.body)
        {
            text_box.scroll_offset = 0;
        }
        self.sync_in_game_screens();
        self.note_trace("screen", None, None, "name=HeroInfoScreen".to_owned());
    }

    /// Закрыть биографию и вернуть лист, лежавший под ней. `false` — биография не была открыта.
    pub(in crate::level::scene) fn close_hero_info(&mut self) -> bool {
        if self.ui.screens.current() != GameScreenState::HeroInfo {
            return false;
        }
        match self.ui.hero_info_return.take() {
            Some(below) if below != GameScreenState::None => self.ui.screens.open(below),
            _ => self.open_screen(GameScreenState::None),
        }
        true
    }

    /// Четыре клавиши закрытия (`{ДИЗ}` `sub_45F9A0`): Esc, Enter, Space, NumEnter. `Some` — клавиша съедена.
    pub(in crate::level::scene) fn key_under_hero_info(
        &mut self,
        code: KeyCode,
        pressed: bool,
    ) -> Option<SceneCmd> {
        if self.ui.screens.current() != GameScreenState::HeroInfo {
            return None;
        }
        if pressed && Self::say_closing_key(code).is_some() {
            self.close_hero_info();
            return Some(SceneCmd::Redraw);
        }
        // Остальное под открытой биографией ничего не делает: оригинал крутит ЕЁ цикл, мир не тикается.
        Some(SceneCmd::Continue)
    }
}
