use crate::level::scene::*;

/// Исходящее персонажам: заказанные клипы выстрела, броска и попадания, остановки, развороты и пулы стойки (разбирается take_character_pushes).
pub(in crate::level::scene) struct CharacterOutbox {
    /// `(номер сущности, пулы стойки)` для следующего `render` → [`GpuLevel::set_character_stance_pools_override`];
    /// `Vec`, потому что за кадр стойка может смениться у нескольких тел.
    pub(in crate::level::scene) stance_pools: Vec<(usize, StancePools)>,
    /// Тела, чей курс изменил [`GameScene::set_body_facing`]; [`GameScene::take_facing_changes`] превращает их в пуши трансформов GPU.
    pub(in crate::level::scene) facing: BTreeSet<usize>,
    /// `(номер сущности, действие, клип)`, заказанные активностью стрельбы с прошлого [`GameScene::render`] (сторона порта слота 6 `GraphEntity`).
    /// Разовый пуш, как у [`GameScene::just_stopped_movement`]: `request_action` — событие, а сцена не достаёт рендерер из своего тика.
    /// Тройка: вариант клипа выбран жребием записи ([`GameScene::note_action_played`]) при заказе, им меряется дедлайн активности (`+0x58`);
    /// повторный жребий при пуше разошёлся бы с таймером (`Shoot`/`ShootRecoil` ретриггерятся, `idle::RETRIGGERABLE_MASK`).
    pub(in crate::level::scene) shot: Option<ClipOrder>,
    /// Разовый заказ клипа броска ([`GameScene::take_throw_action`]), тот же шов `GraphEntity` slot 6; тройка — по той же причине, что у выстрела.
    pub(in crate::level::scene) throw: Option<ClipOrder>,
    /// Разовый заказ клипа `Hurt`/`Fall` ЖЕРТВЕ, тот же шов `GraphEntity` slot 6, что у выстрела и броска.
    /// Заказ делает повреждатель `sub_584D60` поверх текущего движения (`[0x584E9E..0x584EB5]`: код 4, или 7 при сумме физ. слотов урона более 40,
    /// [`damage::hit_reaction`]; переводчик `sub_545CF0`, таблица в `shoot_activity::anim_action`: 4 → `Hurt`, 7 → `Fall`).
    /// Не очередь активностей: потребляет [`GameScene::take_character_pushes`], поздний заказ побеждает.
    pub(in crate::level::scene) hit: Option<ClipOrder>,
    /// Номера тел, остановившихся с прошлого [`GameScene::render`] (дошли или кончился бюджет), — чтобы рендер выдал каждому ровно ОДИН `Action::Stay` (`Self::take_stopped_movement_action`). Нужен, потому что [`GameScene::active_movement_transform`]/[`GameScene::active_movement_action`] отвечают `None`, едва [`GameScene::advance_active_movement`] сбросил [`GameScene::active_movement`] при прибытии: без списка рендер не узнал бы, КАКОМУ телу сказать «стой», и его `crate::level::skin_pass::Instance` крутил бы `Action::Walk` вечно (ветка `LOOPING_MASK` в `crate::logic::idle::dispatch` сама из `Walk` не выходит). Вектор, потому что параллельные ходьбы могут кончиться одним кадром.
    pub(in crate::level::scene) stopped: Vec<usize>,
}

/// Разовый заказ клипа: чьё тело, какое действие и выбранный жребием записи вариант клипа (тройка прежних кортежей).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::level::scene) struct ClipOrder {
    pub(in crate::level::scene) body: usize,
    pub(in crate::level::scene) action: Action,
    pub(in crate::level::scene) clip: Option<usize>,
}

impl ClipOrder {
    /// Тройка `(номер, действие, клип)` — вид, в котором заказ уходит в пуши рендера и в публичные швы.
    pub(in crate::level::scene) fn into_tuple(self) -> (usize, Action, Option<usize>) {
        (self.body, self.action, self.clip)
    }
}

impl CharacterOutbox {
    /// Снятие номера с пушей: признак «развернуть» и разовый пуш стрелка. Пуш стрелка ([`Self::shot`]) адресован НОМЕРУ, а номер уйдёт; пуш переживает свою очередь на кадр (потребляет [`GameScene::render`]), и завязывать одно на другое значило бы держать в голове их порядок. Бросок, удар и остановки не чистятся (как и раньше).
    pub(in crate::level::scene) fn forget(&mut self, number: usize) {
        self.facing.remove(&number);
        if self.shot.is_some_and(|order| order.body == number) {
            self.shot = None;
        }
    }
}
