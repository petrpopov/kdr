//! Консоль сверху, как в Half-Life: открывается по тильде (`~`, физическая клавиша над `Tab`), закрывает ту же клавишу и `Esc`.
//!
//! Решение порта: у оригинала консоли нет {ОТСТ решение владельца}. Она заменила клавишу `D` и файл `cheats.txt`: выдача предметов теперь команда `give`.
//! Консоль — часть режима разработчика ([`crate::core::dev_mode`]): без `port.debug.enabled` и без отладочного флага запуска тильда ничего не делает, как и остальные читы порта. Отдельного выключателя «можно ли читерить» нет и не нужно: читы и так за режимом разработчика.
//!
//! Пока консоль открыта, игра её ввод не видит: клавиши и текст идут в строку ввода, нажатия мыши глотаются, колесо листает вывод, камера не двигается ([`GameScene::drive_camera_input`]). Мир при этом идёт; пауза логики — отладочный порт.
//!
//! Реестр команд ([`Registry`]) — таблица «имя, справка, обработчик»; команду добавляет один вызов [`Registry::register`] (так же будет подключаться MCP-сервер).
mod campaign_commands;
mod commands;
mod draw;
mod ids;
mod item_commands;
mod npc_commands;
mod object_commands;

use crate::level::scene::*;
use winit::keyboard::KeyCode;

#[cfg(test)]
pub(in crate::level::scene) use self::campaign_commands::campaign_counter;
pub(in crate::level::scene) use self::commands::Registry;

/// Сколько строк вывода помнит консоль: умолчание параметра порта `console.max_lines`
/// ([`crate::core::tuning`], там же `max_history` и `page_lines`); в игре — `tuning()`.
#[cfg(test)]
const MAX_LINES: usize = crate::core::tuning::Tuning::DEFAULT.console.max_lines;
/// Символы клавиши-тильды: после нажатия платформа присылает их текстом, в строку они не попадают.
const TOGGLE_CHARS: &str = "`~ёЁ";

/// Состояние консоли сцены.
pub(in crate::level::scene) struct Console {
    pub(in crate::level::scene) open: bool,
    /// Набираемая строка.
    pub(in crate::level::scene) input: String,
    /// Введённые строки, старые первыми.
    pub(in crate::level::scene) history: Vec<String>,
    /// Какую строку истории показывает поле (`Up`/`Down`); `None` — набирается своя.
    history_pos: Option<usize>,
    /// Недобранная строка, пока пролистывается история.
    draft: String,
    /// Вывод консоли, старые первыми.
    pub(in crate::level::scene) lines: Vec<String>,
    /// На сколько строк вывод отмотан вверх от конца.
    pub(in crate::level::scene) scroll: usize,
    pub(in crate::level::scene) registry: Registry,
    /// Ссылки, нарисованные последним кадром (прямоугольники в пикселях кадра): по ним щелчок находит адрес.
    pub(in crate::level::scene) links: std::cell::RefCell<Vec<LinkHit>>,
    /// Ссылка, на которой нажали левую кнопку; открывается, если на ней же и отпустили.
    pressed_link: Option<String>,
}

/// Нарисованный кусок ссылки консоли и её полный адрес.
#[derive(Clone, Debug)]
pub(in crate::level::scene) struct LinkHit {
    pub(in crate::level::scene) rect: crate::level::ui::Rect,
    pub(in crate::level::scene) url: String,
}

/// Адрес ссылки под точкой кадра.
fn link_at(links: &[LinkHit], x: i32, y: i32) -> Option<&str> {
    links
        .iter()
        .find(|link| {
            let [left, top, right, bottom] = link.rect;
            x >= left && x < right && y >= top && y < bottom
        })
        .map(|link| link.url.as_str())
}

impl Console {
    pub(in crate::level::scene) fn new() -> Self {
        Self {
            open: false,
            input: String::new(),
            history: Vec::new(),
            history_pos: None,
            draft: String::new(),
            lines: Vec::new(),
            scroll: 0,
            registry: Registry::builtin(),
            links: std::cell::RefCell::new(Vec::new()),
            pressed_link: None,
        }
    }

    /// Дописать строку вывода (длинные строки переносит рисование, а не вывод).
    pub(in crate::level::scene) fn print(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
        let max_lines = crate::core::tuning::tuning().console.max_lines;
        if self.lines.len() > max_lines {
            self.lines.drain(..self.lines.len() - max_lines);
        }
        self.scroll = 0;
    }

    /// Запомнить введённую строку; подряд одинаковые не дублируются.
    fn remember(&mut self, line: &str) {
        if self.history.last().map(String::as_str) != Some(line) {
            self.history.push(line.to_owned());
            let max_history = crate::core::tuning::tuning().console.max_history;
            if self.history.len() > max_history {
                self.history.drain(..self.history.len() - max_history);
            }
        }
        self.history_pos = None;
    }

    /// `Up`: строка истории раньше.
    fn history_back(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next = match self.history_pos {
            None => {
                self.draft = std::mem::take(&mut self.input);
                self.history.len() - 1
            }
            Some(0) => 0,
            Some(pos) => pos - 1,
        };
        self.history_pos = Some(next);
        self.input = self.history[next].clone();
    }

    /// `Down`: строка истории позже, а за последней — недобранная.
    fn history_forward(&mut self) {
        match self.history_pos {
            None => {}
            Some(pos) if pos + 1 < self.history.len() => {
                self.history_pos = Some(pos + 1);
                self.input = self.history[pos + 1].clone();
            }
            Some(_) => {
                self.history_pos = None;
                self.input = std::mem::take(&mut self.draft);
            }
        }
    }

    /// `Tab`: дополнить имя команды в первом слове до единственного совпадения или до общего начала.
    fn complete(&mut self) {
        if self.input.contains(char::is_whitespace) {
            return;
        }
        let names = self.registry.names_with_prefix(&self.input);
        match names.as_slice() {
            [] => {}
            [only] => self.input = format!("{only} "),
            many => {
                let first = many[0];
                let mut common = first.len();
                for name in &many[1..] {
                    common = common.min(
                        first
                            .bytes()
                            .zip(name.bytes())
                            .take_while(|(a, b)| a == b)
                            .count(),
                    );
                }
                self.input = first[..common].to_owned();
                let listing = many.join("  ");
                self.print(listing);
            }
        }
    }

    fn scroll_up(&mut self, lines: usize) {
        self.scroll = (self.scroll + lines).min(self.lines.len().saturating_sub(1));
    }

    fn scroll_down(&mut self, lines: usize) {
        self.scroll = self.scroll.saturating_sub(lines);
    }

    /// Дописать печатный текст в строку ввода; символы клавиши-тильды и управляющие знаки отбрасываются.
    fn type_text(&mut self, text: &str) -> bool {
        let mut typed = false;
        for ch in text.chars() {
            if ch.is_control() || TOGGLE_CHARS.contains(ch) {
                continue;
            }
            self.input.push(ch);
            typed = true;
        }
        if typed {
            self.history_pos = None;
        }
        typed
    }
}

impl GameScene {
    /// Консоль открыта: игровой ввод ей не отдаётся (камера, мышь, клавиши мира).
    pub(in crate::level::scene) fn console_open(&self) -> bool {
        self.debug.console.open
    }

    /// Разобрать и выполнить введённую строку: эхо, история, ответ команды (или ошибка) в вывод и в лог.
    pub(in crate::level::scene) fn console_execute(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        self.debug.console.remember(line);
        self.console_say(format!("> {line}"));
        let words = commands::split_words(line);
        let Some((name, args)) = words.split_first() else {
            return;
        };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let Some(command) = self.debug.console.registry.find(name) else {
            self.console_say(format!("неизвестная команда «{name}»; список команд: help"));
            return;
        };
        // Без режима разработчика (консоль открыта ключом `port.console.enabled`) читерские команды отказывают.
        if commands::needs_developer_mode(command.name) && !crate::core::dev_mode::enabled() {
            self.console_say(format!("ошибка: {}", commands::NEEDS_DEVELOPER_MODE));
            return;
        }
        match (command.run)(self, &args) {
            Ok(lines) => {
                for text in lines {
                    self.console_say(text);
                }
            }
            Err(message) => self.console_say(format!("ошибка: {message}")),
        }
    }

    /// Строка в вывод консоли и в лог запуска.
    pub(in crate::level::scene) fn console_say(&mut self, text: String) {
        eprintln!("kdrport level {}: консоль: {text}", self.level.name);
        for line in text.split('\n') {
            self.debug.console.print(line);
        }
    }

    /// События ввода консоли; `Some` — событие съедено. Зовётся первым в [`Self::pump_modals`]: тильда открывает консоль и поверх меню, и под вопросами.
    pub(in crate::level::scene) fn pump_console(&mut self, event: &UiEvent) -> Option<SceneCmd> {
        if !crate::core::dev_mode::console_allowed() {
            // Доступ к консоли (режим разработчика или port.console.enabled) отняли при открытой консоли — она закрывается сама.
            self.debug.console.open = false;
            return None;
        }
        if !self.debug.console.open {
            return match event {
                UiEvent::Key {
                    code,
                    state: UiElementState::Pressed,
                    repeat: false,
                } if self.input.keymap.is(*code, "console_toggle") => {
                    self.debug.console.open = true;
                    self.debug.console.scroll = 0;
                    self.ensure_font(draw::FONT);
                    Some(SceneCmd::Redraw)
                }
                _ => None,
            };
        }
        match event {
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat,
            } => Some(self.console_key(*code, *repeat)),
            UiEvent::Key { .. } => Some(SceneCmd::Continue),
            UiEvent::Text(text) => Some(if self.debug.console.type_text(text) {
                SceneCmd::Redraw
            } else {
                SceneCmd::Continue
            }),
            UiEvent::Wheel(delta) => {
                let notches = match delta {
                    UiWheelDelta::Lines(_, y) => *y,
                    UiWheelDelta::Pixels(_, y) => {
                        crate::logic::text_scroll::wheel_pixels_to_notches(*y)
                    }
                };
                let lines = (notches.abs().ceil() as usize).max(1) * 3;
                if notches > 0.0 {
                    self.debug.console.scroll_up(lines);
                } else if notches < 0.0 {
                    self.debug.console.scroll_down(lines);
                }
                Some(SceneCmd::Redraw)
            }
            // Нажатие на ссылке вывода запоминает её; само нажатие, как любое, миру не достаётся.
            UiEvent::MouseButton {
                button: UiMouseButton::Left,
                state: UiElementState::Pressed,
            } => {
                self.debug.console.pressed_link = self.console_link_under_cursor();
                Some(SceneCmd::Continue)
            }
            // Отпускание левой кнопки идёт в мир: оно лишь снимает нажатую кнопку, поднятую до консоли. Отпустили на той же ссылке, где нажали, — адрес открывается в браузере.
            UiEvent::MouseButton {
                button,
                state: UiElementState::Released,
            } => {
                if *button == UiMouseButton::Left {
                    let pressed = self.debug.console.pressed_link.take();
                    if let Some(url) =
                        pressed.filter(|url| self.console_link_under_cursor().as_ref() == Some(url))
                    {
                        match crate::core::browser::open_url(&url) {
                            Ok(()) => self.console_say(format!("открыто в браузере: {url}")),
                            Err(error) => self.console_say(format!("ошибка: {error}")),
                        }
                    }
                }
                None
            }
            UiEvent::MouseButton { .. } | UiEvent::MouseDown | UiEvent::MouseUp => {
                Some(SceneCmd::Continue)
            }
            // Окно, фокус, положение курсора и модификаторы идут своим ходом.
            _ => None,
        }
    }

    /// Адрес ссылки консоли под курсором (по прямоугольникам последнего кадра).
    pub(in crate::level::scene) fn console_link_under_cursor(&self) -> Option<String> {
        let (x, y) = self.input.cursor_screen?;
        link_at(&self.debug.console.links.borrow(), x as i32, y as i32).map(str::to_owned)
    }

    /// Клавиша при открытой консоли.
    fn console_key(&mut self, code: KeyCode, repeat: bool) -> SceneCmd {
        let ctrl = self.input.held_keys.ctrl;
        let toggle = self.input.keymap.is(code, "console_toggle");
        let console = &mut self.debug.console;
        match code {
            _ if toggle && !repeat => {
                console.open = false;
                SceneCmd::Redraw
            }
            KeyCode::Escape if !repeat => {
                console.open = false;
                SceneCmd::Redraw
            }
            KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
                let line = std::mem::take(&mut console.input);
                console.draft.clear();
                self.console_execute(&line);
                SceneCmd::Redraw
            }
            KeyCode::Backspace => {
                console.input.pop();
                console.history_pos = None;
                SceneCmd::Redraw
            }
            KeyCode::KeyU if ctrl => {
                console.input.clear();
                SceneCmd::Redraw
            }
            KeyCode::ArrowUp => {
                console.history_back();
                SceneCmd::Redraw
            }
            KeyCode::ArrowDown => {
                console.history_forward();
                SceneCmd::Redraw
            }
            KeyCode::PageUp => {
                console.scroll_up(crate::core::tuning::tuning().console.page_lines);
                SceneCmd::Redraw
            }
            KeyCode::PageDown => {
                console.scroll_down(crate::core::tuning::tuning().console.page_lines);
                SceneCmd::Redraw
            }
            KeyCode::Tab if !repeat => {
                console.complete();
                SceneCmd::Redraw
            }
            // Прочее съедается; печатные символы придут следом отдельным `UiEvent::Text`.
            _ => SceneCmd::Continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_drops_control_chars_and_the_tilde_key_text() {
        let mut console = Console::new();
        assert!(!console.type_text("`"));
        assert!(!console.type_text("\r"));
        assert!(console.type_text("give"));
        assert_eq!(console.input, "give");
    }

    #[test]
    fn history_walks_back_and_forth_and_restores_the_draft() {
        let mut console = Console::new();
        console.remember("one");
        console.remember("two");
        console.remember("two");
        assert_eq!(
            console.history,
            ["one", "two"],
            "подряд одинаковые не дублируются"
        );
        console.type_text("dra");
        console.history_back();
        assert_eq!(console.input, "two");
        console.history_back();
        console.history_back();
        assert_eq!(console.input, "one", "дальше первой не уходит");
        console.history_forward();
        assert_eq!(console.input, "two");
        console.history_forward();
        assert_eq!(
            console.input, "dra",
            "за последней возвращается недобранное"
        );
    }

    #[test]
    fn tab_completes_a_unique_name_and_lists_ambiguous_ones() {
        let mut console = Console::new();
        console.type_text("inspe");
        console.complete();
        assert_eq!(console.input, "inspector ");
        console.input = "g".into();
        console.complete();
        assert_eq!(console.input, "g", "общего начала у get/give/god нет");
        assert!(console.lines.last().is_some_and(|l| l.contains("give")));
    }

    #[test]
    fn scrolling_stays_inside_the_output_and_new_lines_snap_to_the_end() {
        let mut console = Console::new();
        for n in 0..10 {
            console.print(format!("line {n}"));
        }
        console.scroll_up(100);
        assert_eq!(console.scroll, 9);
        console.scroll_down(4);
        assert_eq!(console.scroll, 5);
        console.print("fresh");
        assert_eq!(console.scroll, 0);
    }

    #[test]
    fn output_is_capped() {
        let mut console = Console::new();
        for n in 0..MAX_LINES + 20 {
            console.print(format!("{n}"));
        }
        // Держится потолок строк; уходят самые старые, последняя напечатанная остаётся.
        assert_eq!(console.lines.len(), MAX_LINES);
        let newest = (MAX_LINES + 19).to_string();
        assert_eq!(console.lines.last(), Some(&newest));
        assert_eq!(console.lines.first(), Some(&"20".to_owned()));
    }
}
