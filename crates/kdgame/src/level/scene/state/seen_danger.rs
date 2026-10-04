/// Опасность видимых врагов: замер этого кадра и закрепление флагом -seedanger.
pub(in crate::level::scene) struct SeenDanger {
    /// Сумма `danger_points` замеченных отрядом живых врагов (вход `sub_50E110`; считается проходом `GameScene::observe_squad_sight`).
    /// У оригинала сумму считает сам changer по ключам строки spectator'а.
    pub(in crate::level::scene) live: i32,
    /// Закрепление [`SeenDanger::live`] для тестов и съёмки: флаг `-seedanger N` (`GameScene::pin_seen_danger`).
    pub(in crate::level::scene) pin: Option<i32>,
}

impl SeenDanger {
    /// Действующий вход опасности: закрепление или живой замер этого кадра.
    pub(in crate::level::scene) fn effective(&self) -> i32 {
        self.pin.unwrap_or(self.live)
    }
}
