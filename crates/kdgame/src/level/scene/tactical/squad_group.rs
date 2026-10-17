//! Тактика: YOLO «группа отряда» (`port.yolo.squad_group`): выделение нескольких бойцов, групповой приказ идти, групповые стойки.
//!
//! {ВЫВ решение порта} У оригинала игрок выделяет одно тело (`GameForm+0x30`); групповая ходьба `PoL::MultiMoveActivity` (`sub_5ADBC0`) есть только у скриптов. Функция живёт за галкой и общим YOLO; выключено — ни одна клавиша сюда не ведёт.

use crate::level::scene::*;

impl GameScene {
    /// Включена ли функция (общий YOLO и своя галка).
    #[must_use]
    #[expect(dead_code, reason = "подключается в задаче 4")]
    pub(in crate::level::scene) fn squad_group_on(&self) -> bool {
        yolo_on(crate::core::config::YOLO_SQUAD_GROUP_KEY)
    }
}

#[cfg(test)]
mod tests {
    use crate::core::config::{registered_default, Setting, YOLO_SQUAD_GROUP_KEY};

    /// Ключ зарегистрирован выключенным.
    #[test]
    fn the_key_is_registered_off() {
        assert_eq!(
            registered_default(YOLO_SQUAD_GROUP_KEY),
            Some(Setting::Int(0))
        );
    }
}
