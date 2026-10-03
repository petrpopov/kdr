//! Интерфейс: окно сообщений и подсказки.

use crate::level::scene::*;

/// How many message lines the pane SHOWS fully drawn — the
/// VISIBLE window [`Self::hud_state`] feeds the HUD textbox. NOT the model's limit:
/// `GameScene::messages` keeps the whole accumulated history (the original's textbox stores every
/// line and scrolls; `sub_56E350` appends and nothing drains).
///
/// Measured, not guessed. `MessageWindow.txt`'s own `message_box` is
/// `270,240,595,470` — 230 px tall — and the shipped `smallest.mlf` puts its line height at 14 px
/// (`u32 @ block+4`, see `crate::model::font`'s parser): `230 / 14 = 16` lines. The old `8` was
/// half of that, counted before the font had been read.
pub(in crate::level::scene) const MESSAGE_WINDOW_LINES: usize = 16;

/// The pane's half-open height, in LINES the reader actually sees. The
/// original's half-step is half the PANE region's pixels (`(480−215)/2 = 132.5`); with the text
/// starting at `y = 240` that leaves `132.5 − 25 ≈ 107` px of visible text = `⌊107/14⌋ = 7`
/// lines — one shy of the arithmetic half, because the pane's own frame eats the first 25 px.
pub(in crate::level::scene) const MESSAGE_WINDOW_HALF_LINES: usize = 7;

/// The pane's visible height in PIXELS, per [`MessageExtent`] — the clip
/// `Hud::draw` cuts the `MessageWindow` sheet with. `265 = 480 − 215` is the full region; the
/// half is the original's own `(max − min) · 0.5`, truncated like C does.
pub(in crate::level::scene) const MESSAGE_WINDOW_FULL_PX: i32 = 265;

pub(in crate::level::scene) const MESSAGE_WINDOW_HALF_PX: i32 = 132;

/// [ДИЗ] how often a cursor RESTING on a `message_scroll_*` arrow repeats
/// its one-line scroll, in milliseconds. The original's own repeat cadence lives in the event
/// pump nobody has disassembled; this is the port's number.
pub(in crate::level::scene) const MESSAGE_ARROW_REPEAT: f32 = 0.15;

/// The drawer's flight speed — `GameScreen::MessageWindow`'s own
/// `this+100`, `0x4310F5C3` = `144.96f32` pixels per second, read straight out of
/// `sub_467620`'s `dt * speed` step.
pub(in crate::level::scene) const MESSAGE_DRAWER_SPEED: f32 = 144.96;

/// How far the message pane is drawn out — the three rest points of
/// `GameScreen::MessageWindow`'s own `f24` target (`sub_463200` leaves it sunk, `sub_56E350`
/// raises a sunk pane one half-step, the arrows/`Num ±` walk it half a window at a time with
/// clamps at both ends). The original's animation (`sub_467620`) is continuous; the port snaps
/// between the rest points, as it does everywhere else a state picture changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::level::scene) enum MessageExtent {
    /// `f24 == f22`: the pane is sunk below the screen edge. The constructor's own start.
    #[default]
    Hidden,
    /// One half-step up: the pane's default working size, raised by the first posted line.
    Half,
    /// `f24 == f21`: the whole `230..630 × 215..480` sheet is on screen.
    Open,
}

impl MessageExtent {
    /// The lines the pane shows at this extent.
    pub(in crate::level::scene) fn lines(self) -> usize {
        match self {
            Self::Hidden => 0,
            Self::Half => MESSAGE_WINDOW_HALF_LINES,
            Self::Open => MESSAGE_WINDOW_LINES,
        }
    }

    /// The pane's visible height in pixels — the clip the sheet is drawn under.
    pub(in crate::level::scene) fn pixels(self) -> i32 {
        match self {
            Self::Hidden => 0,
            Self::Half => MESSAGE_WINDOW_HALF_PX,
            Self::Open => MESSAGE_WINDOW_FULL_PX,
        }
    }

    /// One press of the upper arrow / `Num +`: a half-step towards `Open`
    /// (`sub_464BA0`, `pos − (max−min)·0.5`, clamped to `f21`).
    pub(in crate::level::scene) fn expand(self) -> Self {
        match self {
            Self::Hidden => Self::Half,
            Self::Half | Self::Open => Self::Open,
        }
    }

    /// One press of the lower arrow / `Num −`: a half-step towards `Hidden`
    /// (`sub_4647A0`, `pos + (max−min)·0.5`, clamped to `f22`).
    pub(in crate::level::scene) fn collapse(self) -> Self {
        match self {
            Self::Open => Self::Half,
            Self::Half | Self::Hidden => Self::Hidden,
        }
    }
}

/// Which of the pane's own left-hand arrows the cursor is resting on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::level::scene) enum MessageArrow {
    Up,
    Down,
}

/// The face the message pane draws in — the shipped set's small message font, and the one 51 of
/// the corpus's 74 `text_font` cells name.
pub(in crate::level::scene) const MESSAGE_FACE: &str = "msg_s";

impl GameScene {
    /// ≙ `sub_56E350`: post a GAME-EVENT line to the message pane.
    ///
    /// The original's pane is a widget; this port's is [`Self::messages`] drawn by the text
    /// overlay. Every line still goes to the log as well, because the log is what the headless
    /// tests and the live-run transcripts read, and because a caller that loses its font must not
    /// lose its diagnostics with it.
    ///
    /// Only game events belong here — a `str_res` string or a line
    /// assembled over an original template (`sub_5230E0` + `sub_492000` feed `sub_56E350`).
    /// Technical diagnostics (resource paths, table load failures, debug camera/item state) have
    /// no live sender into the original's pane; they go through [`Self::tech_note`] and stay on
    /// stderr only.
    ///
    /// The pane's history is ACCUMULATIVE — `sub_56E350` appends to
    /// the original textbox's own storage and its scroll brings early lines back, so this model
    /// keeps every line and nothing is drained. [`MESSAGE_WINDOW_LINES`] now bounds only the
    /// VISIBLE window ([`Self::hud_state`]), not the model; the old `drain` past 8 lines was a
    /// port invention the audit struck down.
    ///
    /// ⚠️ What the original does with the second argument of `sub_56E350` (`0` for the ordinary
    /// lines, `1` for `open_fail`) is UNRESOLVED -- a colour, a chime or a priority. The port
    /// carries no distinction rather than inventing one.
    pub fn post_message(&mut self, line: impl Into<String>) {
        let line = line.into();
        eprintln!("kdr level {}: {line}", self.level_name);
        // ≙ `sub_56E350` + `sub_464590`: перед добавлением строки утопленная лента поднимается
        // на один полушаг (отсюда «уменьшенный размер по умолчанию» — его поднял первый пост
        // уровня), а показ текстбокса тем же вызовом (`+220`, код `3`) ПРИЖИМАЕТСЯ к концу —
        // новое сообщение возвращает читателя к свежим строкам, откуда бы он ни листал.
        if self.message_extent == MessageExtent::Hidden {
            self.message_extent = MessageExtent::Half;
        }
        self.message_scroll = 0;
        self.messages.push(line);
    }

    /// Technical diagnostics — stderr ONLY, never the pane.
    ///
    /// The mirror of [`Self::post_message`] for the lines no live sender feeds into the
    /// original's message pane (`sub_56E350`): resource/table load failures
    /// (`InventorySlots.txt`, `traders.txt`), debug state (`вид из глаз: …`,
    /// `активный предмет: …`, cursor item paths), port stubs. The log keeps them — headless
    /// tests and live-run transcripts read it — the player's feed does not.
    pub(in crate::level::scene) fn tech_note(&self, line: impl Into<String>) {
        eprintln!("kdr level {}: {}", self.level_name, line.into());
    }

    /// Видимое окно ленты: последние `message_extent.lines()` строк, поднятые на
    /// [`Self::message_scroll`] (≡ построчный скролл текстбокса, `sub_465BD0`). Утопленная
    /// лента не показывает ничего.
    pub(in crate::level::scene) fn message_window(&self) -> &[String] {
        let cap = self.message_extent.lines();
        let end = self.messages.len() - self.message_scroll.min(self.messages.len());
        let start = end.saturating_sub(cap);
        &self.messages[start..end]
    }

    /// Полёт выдвижения ≙ `sub_467620` — `f23` летит к `f24` со
    /// скоростью `this+100 = 144.96 px/s` (шаг `dt · speed`, кламп до остатка). Рисунок берёт
    /// эту величину как видимую высоту окна, окно строк — уже финальную ступень.
    pub(in crate::level::scene) fn message_drawer_tick(&mut self, dt: f32) {
        let target = self.message_extent.pixels() as f32;
        let remainder = target - self.message_extent_anim;
        let step = MESSAGE_DRAWER_SPEED * dt;
        if remainder.abs() <= step {
            self.message_extent_anim = target;
        } else {
            self.message_extent_anim += remainder.signum() * step;
        }
    }

    /// hover-скролл левых стрелок ленты. `sub_465BD0` крутит текст и на
    /// Press (`2`), и на событии `4`; у остальных виджетов код `4` — приход курсора. Повтор «с
    /// определённой скоростью» — [ДИЗ] допущение порта: пока курсор стоит на стрелке, скролл
    /// повторяется каждые [`MESSAGE_ARROW_REPEAT`] (первая прокрутка — сразу на входе).
    pub(in crate::level::scene) fn message_arrow_tick(&mut self, dt: f32) {
        use crate::level::hud::HudHit;

        let gated = self.screens.current_name().is_some()
            || self.options.is_some()
            || self.movie.is_some()
            || self.question.is_some()
            || self.exit_question.is_some()
            || self.recruit_question.is_some()
            || self.bring_question.is_some()
            || self.dismiss_question.is_some();
        let cursor = self.cursor_screen.map(|(x, y)| (x as i32, y as i32));
        let over_arrow = if gated {
            None
        } else if let Some((x, y)) = cursor {
            let (width, height) = self.ui_canvas_i32();
            if let Some(hud) = self.hud.as_mut() {
                hud.layout(width.max(1), height.max(1));
            }
            match self.hud.as_ref().and_then(|hud| hud.hit_test(x, y)) {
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
                let entry = self.message_arrow_hover.get_or_insert((arrow, 0.0));
                if entry.0 != arrow {
                    // Приход курсора на стрелку — событие `4` — скроллит немедленно.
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
            None => self.message_arrow_hover = None,
        }
    }

    /// Post one `str_res.txt` line that takes no arguments -- the six refusals of
    /// `sub_562040` are all bare captions.
    ///
    /// The SCREEN gets [`str_res::StringTable::get`]'s own answer (an unknown key prints nothing,
    /// which is `sub_5230E0`'s own behaviour); the LOG gets the diagnostic form, so a key that
    /// went missing is visible instead of silent.
    pub(in crate::level::scene) fn post_str_res(&mut self, key: &str) {
        let text = self.strings.get(key).to_owned();
        if text.is_empty() {
            eprintln!(
                "kdr level {}: str_res key {key:?} resolves to nothing -- {}",
                self.level_name,
                self.strings.resolve(key)
            );
            return;
        }
        self.post_message(text);
    }
}
