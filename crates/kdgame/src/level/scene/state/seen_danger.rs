use crate::level::scene::*;

/// Опасность видимых врагов: замер этого кадра и закрепление флагом -seedanger.
pub(in crate::level::scene) struct SeenDanger {
    /// Сумма `danger_points` видимых отрядом врагов (вход `sub_50E110`; считается проходом [`GameScene::observe_squad_sight`]).
    /// У оригинала сумму считает сам changer по ключам видимости spectator'а.
    pub(in crate::level::scene) live: i32,
    /// Закрепление [`GameScene::squad_seen_danger`] для тестов и съёмки: флаг `-seedanger N` ([`GameScene::pin_seen_danger`]).
    pub(in crate::level::scene) pin: Option<i32>,
}

impl SeenDanger {
    /// Действующий вход опасности: закрепление или живой замер этого кадра.
    pub(in crate::level::scene) fn effective(&self) -> i32 {
        self.pin.unwrap_or(self.live)
    }
}
