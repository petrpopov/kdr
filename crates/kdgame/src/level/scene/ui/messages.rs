//! Интерфейс: окно сообщений и подсказки.

use crate::level::scene::*;

impl GameScene {
    /// ≙ `sub_56E350`: добавить строку ИГРОВОГО СОБЫТИЯ в окно сообщений. У оригинала окно — виджет, у порта — [`MessageLog::lines`], его рисует текстовый оверлей. Строка идёт ещё и в лог: его читают headless-тесты и записи живых прогонов, и потерявший шрифт вызывающий не должен терять диагностику.
    /// Сюда — только игровые события: строка `str_res` или строка по шаблону оригинала (`sub_5230E0` + `sub_492000` кормят `sub_56E350`). Техническая диагностика (пути ресурсов, сбои загрузки таблиц, отладочное состояние) живого отправителя в окно оригинала не имеет — она идёт через [`Self::tech_note`] только в stderr.
    /// История ЛЕНТЫ накопительная: `sub_56E350` дописывает в хранилище текстбокса, а скролл возвращает ранние строки, поэтому модель хранит все строки. [`MESSAGE_WINDOW_LINES`] ограничивает только ВИДИМОЕ окно ([`Self::hud_state`]).
    /// ⚠️ Что оригинал делает со вторым аргументом `sub_56E350` (`0` у обычных строк, `1` у `open_fail`) — не установлено (цвет, звук или приоритет); порт различия не несёт, а не выдумывает.
    pub fn post_message(&mut self, line: impl Into<String>) {
        let line = line.into();
        eprintln!("kdr level {}: {line}", self.level.name);
        // ≙ `sub_56E350` + `sub_464590`: перед добавлением строки утопленная лента поднимается на полушаг (отсюда «уменьшенный размер по умолчанию»), а показ текстбокса тем же вызовом (`+220`, код `3`) ПРИЖИМАЕТСЯ к концу — новое сообщение возвращает читателя к свежим строкам, откуда бы он ни листал.
        if self.messages.extent == MessageExtent::Hidden {
            self.messages.extent = MessageExtent::Half;
        }
        self.messages.scroll = 0;
        self.messages.lines.push(line);
    }

    /// Техническая диагностика — ТОЛЬКО в stderr, не в окно. Зеркало [`Self::post_message`] для строк, которых в окно `sub_56E350` оригинала никто не шлёт: сбои загрузки ресурсов и таблиц (`InventorySlots.txt`, `traders.txt`), отладочное состояние, заглушки порта. Лог их хранит (его читают тесты и записи прогонов), лента игрока — нет.
    pub(in crate::level::scene) fn tech_note(&self, line: impl Into<String>) {
        eprintln!("kdr level {}: {}", self.level.name, line.into());
    }

    /// Видимое окно ленты: последние `message_extent.lines()` строк, поднятые на [`MessageLog::scroll`] (≡ построчный скролл текстбокса, `sub_465BD0`). Утопленная лента ничего не показывает.
    pub(in crate::level::scene) fn message_window(&self) -> &[String] {
        let cap = self.messages.extent.lines();
        let end = self.messages.lines.len() - self.messages.scroll.min(self.messages.lines.len());
        let start = end.saturating_sub(cap);
        &self.messages.lines[start..end]
    }

    /// Полёт выдвижения ≙ `sub_467620`: `f23` летит к `f24` со скоростью `this+100 = 144.96 px/s` (шаг `dt · speed`, кламп до остатка). Рисунок берёт её как видимую высоту окна, окно строк — уже финальную ступень.
    pub(in crate::level::scene) fn message_drawer_tick(&mut self, dt: f32) {
        let target = self.messages.extent.pixels() as f32;
        let remainder = target - self.messages.extent_anim;
        let step = MESSAGE_DRAWER_SPEED * dt;
        if remainder.abs() <= step {
            self.messages.extent_anim = target;
        } else {
            self.messages.extent_anim += remainder.signum() * step;
        }
    }

    /// Hover-скролл левых стрелок ленты. `sub_465BD0` крутит текст и на Press (`2`), и на событии `4`; у остальных виджетов код `4` — приход курсора. Повтор — [ДИЗ] допущение порта: пока курсор стоит на стрелке, скролл повторяется каждые [`MESSAGE_ARROW_REPEAT`] (первый — сразу на входе).
    pub(in crate::level::scene) fn message_arrow_tick(&mut self, dt: f32) {
        use crate::level::hud::HudHit;

        let gated = self.ui.screens.current_name().is_some()
            || self.shell.options.is_some()
            || self.shell.movie.is_some()
            || self.questions.menu.is_some()
            || self.questions.exit.is_some()
            || self.questions.recruit.is_some()
            || self.questions.bring.is_some()
            || self.questions.dismiss.is_some();
        let cursor = self.input.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        let over_arrow = if gated {
            None
        } else if let Some((x, y)) = cursor {
            let (width, height) = self.ui_canvas_i32();
            if let Some(hud) = self.ui.hud.as_mut() {
                hud.layout(width.max(1), height.max(1));
            }
            match self.ui.hud.as_ref().and_then(|hud| hud.hit_test(x, y)) {
                Some(HudHit::Widget(name)) if name == "message_scroll_up" => Some(MessageArrow::Up),
                Some(HudHit::Widget(name)) if name == "message_scroll_down" => {
                    Some(MessageArrow::Down)
                }
                _ => None,
            }
        } else {
            None
        };
        match over_arrow {
            Some(arrow) => {
                let entry = self.messages.arrow_hover.get_or_insert((arrow, 0.0));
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
                for _ in 0..steps {
                    let action = match arrow {
                        MessageArrow::Up => crate::level::hud::HudAction::ScrollMessagesUp,
                        MessageArrow::Down => crate::level::hud::HudAction::ScrollMessagesDown,
                    };
                    self.run_hud_action(action);
                }
            }
            None => self.messages.arrow_hover = None,
        }
    }

    /// Строка `str_res.txt` без аргументов — шесть отказов `sub_562040` все голые подписи. ЭКРАН получает ответ [`str_res::StringTable::get`] как есть (неизвестный ключ ничего не печатает — поведение `sub_5230E0`); ЛОГ — диагностическую форму, чтобы пропавший ключ был виден.
    pub(in crate::level::scene) fn post_str_res(&mut self, key: &str) {
        let text = self.level.strings.get(key).to_owned();
        if text.is_empty() {
            eprintln!(
                "kdr level {}: str_res key {key:?} resolves to nothing -- {}",
                self.level.name,
                self.level.strings.resolve(key)
            );
            return;
        }
        self.post_message(text);
    }
}

/// Сколько строк окно ПОКАЗЫВАЕТ целиком — ВИДИМОЕ окно, которое [`Self::hud_state`] отдаёт текстбоксу HUD, а не предел модели: `GameScene::messages` хранит всю историю (`sub_56E350` дописывает, ничего не вытесняется).
/// Замерено: `message_box` в `MessageWindow.txt` — `270,240,595,470`, 230 px, высота строки `smallest.mlf` — 14 px (`u32 @ block+4`, парсер `crate::model::font`): `230 / 14 = 16`.
pub(in crate::level::scene) const MESSAGE_WINDOW_LINES: usize = 16;

/// Полвысоты окна в СТРОКАХ, которые читатель реально видит. Полшага оригинала — половина пикселей области окна, `(480−215)/2 = 132.5`; текст начинается с `y = 240`, остаётся `132.5 − 25 ≈ 107` px = `⌊107/14⌋ = 7` строк: на одну меньше арифметической половины, потому что рамка съедает первые 25 px.
pub(in crate::level::scene) const MESSAGE_WINDOW_HALF_LINES: usize = 7;

/// Видимая высота окна в ПИКСЕЛЯХ по [`MessageExtent`] — отсечка, которой `Hud::draw` режет лист `MessageWindow`. `265 = 480 − 215` — вся область, половина — `(max − min) · 0.5` оригинала с отбрасыванием дроби, как в C.
pub(in crate::level::scene) const MESSAGE_WINDOW_FULL_PX: i32 = 265;

pub(in crate::level::scene) const MESSAGE_WINDOW_HALF_PX: i32 = 132;

/// [ДИЗ] Как часто курсор, ЛЕЖАЩИЙ на стрелке `message_scroll_*`, повторяет прокрутку на строку, секунды. Собственный такт повтора оригинала лежит в цикле событий, который никто не дизассемблировал; число порта.
pub(in crate::level::scene) const MESSAGE_ARROW_REPEAT: f32 = 0.15;

/// Скорость полёта выдвижения — `this+100` у `GameScreen::MessageWindow`, `0x4310F5C3` = `144.96f32` px/с, прямо из шага `dt * speed` в `sub_467620`.
pub(in crate::level::scene) const MESSAGE_DRAWER_SPEED: f32 = 144.96;

/// Насколько выдвинуто окно сообщений — три точки покоя цели `f24` у `GameScreen::MessageWindow`: `sub_463200` оставляет его утопленным, `sub_56E350` поднимает утопленное на полушаг, стрелки и `Num ±` двигают на пол-окна с упором на концах. У оригинала анимация (`sub_467620`) плавная, порт прыгает между точками покоя, как везде, где меняется картинка состояния.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::level::scene) enum MessageExtent {
    /// `f24 == f22`: окно утоплено под край экрана; начальное состояние конструктора.
    #[default]
    Hidden,
    /// Полшага вверх: рабочий размер по умолчанию, его поднимает первая строка.
    Half,
    /// `f24 == f21`: весь лист `230..630 × 215..480` на экране.
    Open,
}

impl MessageExtent {
    /// Сколько строк окно показывает при этом размере.
    pub(in crate::level::scene) fn lines(self) -> usize {
        match self {
            Self::Hidden => 0,
            Self::Half => MESSAGE_WINDOW_HALF_LINES,
            Self::Open => MESSAGE_WINDOW_LINES,
        }
    }

    /// Видимая высота окна в пикселях — отсечка для листа.
    pub(in crate::level::scene) fn pixels(self) -> i32 {
        match self {
            Self::Hidden => 0,
            Self::Half => MESSAGE_WINDOW_HALF_PX,
            Self::Open => MESSAGE_WINDOW_FULL_PX,
        }
    }

    /// Нажатие верхней стрелки / `Num +`: полшага к `Open` (`sub_464BA0`, `pos − (max−min)·0.5`, кламп до `f21`).
    pub(in crate::level::scene) fn expand(self) -> Self {
        match self {
            Self::Hidden => Self::Half,
            Self::Half | Self::Open => Self::Open,
        }
    }

    /// Нажатие нижней стрелки / `Num −`: полшага к `Hidden` (`sub_4647A0`, `pos + (max−min)·0.5`, кламп до `f22`).
    pub(in crate::level::scene) fn collapse(self) -> Self {
        match self {
            Self::Open => Self::Half,
            Self::Half | Self::Hidden => Self::Hidden,
        }
    }
}

/// На какой левой стрелке окна стоит курсор.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum MessageArrow {
    Up,
    Down,
}

/// Шрифт окна сообщений — малый шрифт сообщений игры; его называют 51 из 74 ячеек `text_font` корпуса.
pub(in crate::level::scene) const MESSAGE_FACE: &str = "msg_s";
