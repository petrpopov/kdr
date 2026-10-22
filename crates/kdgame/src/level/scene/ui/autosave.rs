//! Интерфейс: YOLO-автосейвы ({ОТСТ решение владельца}) — перед концом хода игрока в `save0` и при смене карты в `save1`, подпись по шаблону из настроек ([`crate::logic::saves::autosave_description`]). У оригинала автосейвов нет. Пишут в быстрые строки панели тем же трактом, что F5 ([`GameScene::write_save_slot`]); F5 и панель эти строки перезаписывают как обычно.

use crate::core::config::{
    registry_text, YOLO_AUTOSAVE_LEVEL_KEY, YOLO_AUTOSAVE_LEVEL_NAME_KEY, YOLO_AUTOSAVE_TURN_KEY,
    YOLO_AUTOSAVE_TURN_NAME_KEY,
};
use crate::level::scene::tactical::yolo_on;
use crate::level::scene::*;
use crate::logic::saves::{
    autosave_description, SaveSlot, AUTOSAVE_LEVEL_SLOT, AUTOSAVE_TURN_SLOT,
};

/// Повод автосейва.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::level::scene) enum Autosave {
    /// Игрок кончает ход ([`GameScene::request_end_turn`]).
    Turn,
    /// Отряд уходит с карты: через зону выхода — перед уходом, по скрипту — на новой карте ([`ShellState::autosave_on_quiet`]).
    Level,
}

impl Autosave {
    fn keys(self) -> (&'static str, &'static str, SaveSlot) {
        match self {
            Autosave::Turn => (
                YOLO_AUTOSAVE_TURN_KEY,
                YOLO_AUTOSAVE_TURN_NAME_KEY,
                AUTOSAVE_TURN_SLOT,
            ),
            Autosave::Level => (
                YOLO_AUTOSAVE_LEVEL_KEY,
                YOLO_AUTOSAVE_LEVEL_NAME_KEY,
                AUTOSAVE_LEVEL_SLOT,
            ),
        }
    }

    /// Включена ли галка (и общий выключатель YOLO).
    pub(in crate::level::scene) fn enabled(self) -> bool {
        yolo_on(self.keys().0)
    }
}

impl GameScene {
    /// Записать автосейв `kind`, если его галка включена; подпись — шаблон из настроек на местное время.
    pub(in crate::level::scene) fn autosave(&mut self, kind: Autosave) {
        if !kind.enabled() {
            return;
        }
        let (_, name_key, slot) = kind.keys();
        let description =
            autosave_description(&registry_text(name_key), crate::core::logging::local_now());
        eprintln!(
            "kdrport level {}: YOLO автосейв {kind:?} -> {} «{description}»",
            self.level.name,
            slot.original_name()
        );
        if self.write_save_slot(slot, description.clone()) {
            self.post_message(format!("Автосохранение: {description}."));
        }
    }

    /// Кадр: отложенный автосейв смены карты ([`ShellState::autosave_on_quiet`]) пишется, когда игрок снова может действовать: его ход, очередь актов пуста, ничего не идёт, не открыты меню, вопрос и ролик.
    pub(in crate::level::scene) fn pump_pending_autosave(&mut self) {
        if !self.shell.autosave_on_quiet {
            return;
        }
        if self.game_form_held_by_script()
            || self.player_input_locked()
            || self.questions.any_open()
            || self.shell.options.is_some()
            || self.shell.movie.is_some()
            || self.shell.pending_level_change.is_some()
        {
            return;
        }
        self.shell.autosave_on_quiet = false;
        self.autosave(Autosave::Level);
    }
}
