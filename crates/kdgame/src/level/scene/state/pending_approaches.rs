use crate::level::scene::*;

/// Ожидающие подходы: использование, взлом, доставка, объект, труп (не взаимоисключающие).
pub(in crate::level::scene) struct PendingApproaches {
    /// Цель, к которой боец ИДЁТ — «подход» между кликом и разговором (для торговца — и открытием экрана).
    /// У оригинала цель держит `EntityUseManager` (`sub_56AE20`) и по завершении `MoveActivity` зовёт `TraderEntity::Accept` слотом 6 (`sub_56FD70`);
    /// у порта менеджеров-объектов нет, «что сделать по прибытии» хранится рядом с единственной активностью [`GameScene::active_movement`].
    pub(in crate::level::scene) use_: Option<PendingUse>,
    /// То же для ВЗЛОМА: `EntityHackManager` слот 1 строит подход, слот 6 ждёт прибытия ([`GameScene::start_hack_approach`]).
    pub(in crate::level::scene) hack: Option<PendingHack>,
    /// То же для ПОСАДКИ: `HumanShipmentManager` слот 1 (`sub_5683A0`) строит подход, слот 2 (`sub_567DF0` → `ShipmentActivity`) ждёт прибытия ([`GameScene::board_at_cursor`]).
    pub(in crate::level::scene) shipment: Option<PendingShipment>,
    /// То же для ОБЪЕКТА карты: `ObjectUseManager` слот 1 (`sub_568640`) строит подход, слот 2 (`sub_567E20`) ждёт прибытия ([`GameScene::finish_object_use`]).
    pub(in crate::level::scene) object: Option<PendingObjectUse>,
    /// То же для ТРУПА: «использовать» по трупу строит подход к его клетке, полка земли (`UsualGround`) открывается по прибытии ([`GameScene::use_corpse_at_cursor`]).
    pub(in crate::level::scene) corpse: Option<PendingCorpseUse>,
}

impl PendingApproaches {
    /// Снятие номера с подходов: использование, взлом и посадка держат ДВА номера, и наследование любого открыло бы прилавок/взлом/посадку чужого тела. Подходы к объекту и трупу НЕ чистятся.
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        if self
            .use_
            .is_some_and(|pending| pending.actor == number || pending.target == number)
        {
            self.use_ = None;
        }
        if self
            .hack
            .is_some_and(|pending| pending.actor == number || pending.target == number)
        {
            self.hack = None;
        }
        if self
            .shipment
            .is_some_and(|pending| pending.passenger == number || pending.carrier == number)
        {
            self.shipment = None;
        }
    }
}
