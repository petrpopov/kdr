//! Диагностика порта «ввод не дошёл»: нажатие, которое проверки уровня съели молча.
//!
//! Жалоба владельца «после перехода хода нет реакции на пробел, цифры и клик, пока не покрутишь камеру» не оставляла в логе ни строки: проверки «скрипт ведёт игру», «занавес», «открыт экран», модальные окна возвращаются без записи. Каждое такое нажатие пишет одну строку с причиной и снимком всех проверок ввода. У оригинала аналога нет.

use crate::level::scene::*;

impl GameScene {
    /// Что за нажатие — для строки лога; `None`, если оно игре не команда (отпускание, автоповтор, клавиша без назначения, не левая кнопка).
    pub(in crate::level::scene) fn world_command_press(&self, event: &UiEvent) -> Option<String> {
        match event {
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat: false,
            } if !self.input.keymap.ids_for(*code).is_empty()
                || self.input.keymap.hero_slot(*code).is_some() =>
            {
                Some(format!("клавиша {code:?}"))
            }
            UiEvent::MouseButton {
                state: UiElementState::Pressed,
                button: UiMouseButton::Left,
            } => Some("ЛКМ".to_owned()),
            _ => None,
        }
    }

    /// [`Self::note_swallowed_input`] для клавиши: только нажатие, у которого есть назначение.
    pub(in crate::level::scene) fn note_swallowed_key(
        &self,
        code: KeyCode,
        state: UiElementState,
        repeat: bool,
        gate: &str,
    ) {
        if let Some(what) = self.world_command_press(&UiEvent::Key {
            code,
            state,
            repeat,
        }) {
            self.note_swallowed_input(&what, gate);
        }
    }

    /// Строка лога: `what` не дошло до игры, потому что `gate`.
    pub(in crate::level::scene) fn note_swallowed_input(&self, what: &str, gate: &str) {
        eprintln!(
            "kdrport level {}: ВВОД НЕ ДОШЁЛ: {what} -- {gate} | {}",
            self.level.name,
            self.input_gate_report()
        );
    }

    /// Снимок всех проверок ввода разом: очередь актов, занавес, экран, модальные окна, действие, чей ход.
    fn input_gate_report(&self) -> String {
        let queue = crate::logic::pol::runtime::peek(|campaign| campaign.queue().describe())
            .unwrap_or_else(|| "no campaign".to_owned());
        let mut modals: Vec<&str> = Vec::new();
        for (open, name) in [
            (self.shell.options.is_some(), "меню"),
            (self.shell.game_ended.is_some(), "конец игры"),
            (self.helper_ui.window.is_some(), "помощник"),
            (self.say.window.is_some(), "реплика"),
            (self.questions.any_open(), "вопрос"),
            (self.navigation.flag_desc.is_some(), "описание флага"),
            (self.journal.question.is_some(), "вопрос журнала"),
            (self.journal.editor.is_some(), "редактор журнала"),
            (self.console_open(), "консоль"),
        ] {
            if open {
                modals.push(name);
            }
        }
        format!(
            "скрипт: {queue} | занавес: {} | экран={:?} | окна: [{}] | действие={} (тело {:?}) \
             ход_игрока={} talk_hold={} door_use={}",
            self.ui
                .forms
                .describe(self.world.clock_seconds, self.ui.screens),
            self.ui.screens.current(),
            modals.join(", "),
            self.activity_in_flight(),
            self.activity_owner(),
            self.player_side_has_the_turn(),
            self.world.talk_hold,
            self.door_use_in_flight(),
        )
    }
}
