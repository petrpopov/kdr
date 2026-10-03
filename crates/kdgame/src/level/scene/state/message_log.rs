use crate::level::scene::*;

/// Лента сообщений: строки, прокрутка, высота ленты и подсветка стрелок.
pub(in crate::level::scene) struct MessageLog {
    /// ≙ панель сообщений: строки, которые постит `sub_56E350`, свежие последними. Накопительна, как хранилище текстбокса оригинала (его скролл возвращает ранние строки):
    /// [`MESSAGE_WINDOW_LINES`] ограничивает только показ [`GameScene::hud_state`]. Таймера затухания у порта нет — выдуманное число было бы выдуманным.
    pub(in crate::level::scene) lines: Vec<String>,
    /// На сколько строк лента прокручена ВВЕРХ от низа (`0` — прижата к свежим) ≙ скролл `textbox` ленты.
    /// Стрелки `message_scroll_up`/`message_scroll_down` (`MessageWindow.txt`) крутят построчно (`sub_465BD0`, `textbox`-слот 55 `+220`, шаг `1`);
    /// `sub_464590` (пост строки) тем же слотом с кодом `3` прижимает показ к концу.
    pub(in crate::level::scene) scroll: usize,
    /// Насколько лента ВЫДВИНУТА — три ступени `GameScreen::MessageWindow` (`this+96`, цель `f24`, диапазон `this+84..this+88`).
    /// Правый столбик (`message_up`/`message_down`) или `Num +`/`Num −` двигает цель на половину высоты окна (`sub_464BA0`/`sub_4647A0`: `pos ± (max−min)·0.5`);
    /// анимация `sub_467620` везёт позицию (`this+92`) со скоростью `144.96 px/s` (`this+100`), сжимая регион текстбокса.
    /// Конструктор `sub_463200` оставляет окно утопленным (`f24 = f22`), а `sub_56E350` перед постом поднимает его на шаг: поэтому по умолчанию лента уменьшена.
    pub(in crate::level::scene) extent: MessageExtent,
    /// Текущая ВИДИМАЯ высота ленты, px: летит к `message_extent.pixels()` со скоростью `sub_467620` (`144.96 px/s`).
    /// Лист рисунка сдвинут вниз на разницу, окно строк финальное: текстбокс оригинала прижат к концу, верхние строки обрезаются клипом.
    pub(in crate::level::scene) extent_anim: f32,
    /// Левый столбик ленты ПОД курсором и накопленный повтор — hover-скролл (`sub_465BD0` крутит и на Press, и на событие `4`).
    /// Код `4` у прочих виджетов — приход курсора, однократный; повтор каждые [`MESSAGE_ARROW_REPEAT`] мс — [ДИЗ] допущение порта.
    pub(in crate::level::scene) arrow_hover: Option<(MessageArrow, f32)>,
}

impl MessageLog {
    /// Состояние ленты при посте строки ([`GameScene::post_message`]): утопленная лента поднимается на полушаг, показ прижимается к концу, строка дописывается. Сам пост (stderr с именем уровня) остаётся у [`GameScene::post_message`].
    pub(in crate::level::scene) fn push_line(&mut self, line: String) {
        if self.extent == MessageExtent::Hidden {
            self.extent = MessageExtent::Half;
        }
        self.scroll = 0;
        self.lines.push(line);
    }

    /// Видимое окно ленты: последние `extent.lines()` строк, поднятые на [`MessageLog::scroll`] (≡ построчный скролл текстбокса, `sub_465BD0`). Утопленная лента ничего не показывает.
    pub(in crate::level::scene) fn window(&self) -> &[String] {
        let cap = self.extent.lines();
        let end = self.lines.len() - self.scroll.min(self.lines.len());
        let start = end.saturating_sub(cap);
        &self.lines[start..end]
    }

    /// Полёт выдвижения ≙ `sub_467620`: `f23` летит к `f24` со скоростью `this+100 = 144.96 px/s` (шаг `dt · speed`, кламп до остатка). Рисунок берёт её как видимую высоту окна, окно строк — уже финальную ступень.
    pub(in crate::level::scene) fn drawer_tick(&mut self, dt: f32) {
        let target = self.extent.pixels() as f32;
        let remainder = target - self.extent_anim;
        let step = MESSAGE_DRAWER_SPEED * dt;
        if remainder.abs() <= step {
            self.extent_anim = target;
        } else {
            self.extent_anim += remainder.signum() * step;
        }
    }

    /// Потолок прокрутки: сколько строк не влезает в окно текущей ступени.
    fn scroll_ceiling(&self) -> usize {
        self.lines.len().saturating_sub(self.extent.lines())
    }

    /// Строка вверх (`message_scroll_up`): не выше потолка.
    pub(in crate::level::scene) fn scroll_up(&mut self) {
        let ceiling = self.scroll_ceiling();
        self.scroll = (self.scroll + 1).min(ceiling);
    }

    /// Строка вниз (`message_scroll_down`): не ниже свежих строк.
    pub(in crate::level::scene) fn scroll_down(&mut self) {
        self.scroll = self.scroll.saturating_sub(1);
    }

    /// Развернуть на полшага и подрезать прокрутку по новому потолку.
    pub(in crate::level::scene) fn expand(&mut self) {
        self.extent = self.extent.expand();
        let ceiling = self.scroll_ceiling();
        self.scroll = self.scroll.min(ceiling);
    }

    /// Свернуть на полшага и подрезать прокрутку по новому потолку.
    pub(in crate::level::scene) fn collapse(&mut self) {
        self.extent = self.extent.collapse();
        let ceiling = self.scroll_ceiling();
        self.scroll = self.scroll.min(ceiling);
    }

    /// Hover-повтор левых стрелок: `over` — стрелка под курсором (или `None`), `dt` — кадр. Возвращает стрелку и число шагов скролла, которые кадр обязан выполнить (приход на стрелку скроллит немедленно, дальше — каждые [`MESSAGE_ARROW_REPEAT`]).
    pub(in crate::level::scene) fn arrow_hover_steps(
        &mut self,
        over: Option<MessageArrow>,
        dt: f32,
    ) -> Option<(MessageArrow, usize)> {
        match over {
            Some(arrow) => {
                let entry = self.arrow_hover.get_or_insert((arrow, 0.0));
                if entry.0 != arrow {
                    // Приход курсора на стрелку (событие `4`) скроллит немедленно.
                    *entry = (arrow, MESSAGE_ARROW_REPEAT);
                }
                entry.1 += dt;
                let mut steps = 0;
                while entry.1 >= MESSAGE_ARROW_REPEAT {
                    entry.1 -= MESSAGE_ARROW_REPEAT;
                    steps += 1;
                }
                Some((arrow, steps))
            }
            None => {
                self.arrow_hover = None;
                None
            }
        }
    }
}
