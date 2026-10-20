//! ХОД стороны компьютера: один узел дерева поведения на тело, тикает каждый кадр.
//!
//! [`crate::logic::ai_node`] восстановил лист (автомат состояний); этот модуль — шов между ним и
//! запущенной сценой: КТО задаёт вопросы, чьих тел они касаются и что происходит с миром.
//!
//! # Что делает оригинал и что воспроизводится
//!
//! `sub_557040`: ровно ОДИН тик корня дерева за кадр; возвращаемая доля (частное `sub_557040`) —
//! числитель полосы прогресса, лист весит `1.0`, `SubteamNode` — сумму детей. Корень воспроизведён как
//! **`CompoundNode`** (`sub_596870`; ход стороны — `sub_557040`):
//!
//! * `AiSide::order` — дети (`this+1`): по листу на тело, порядок ВСТАВКИ (первое появление в
//!   `side_bodies`);
//! * `AiSide::cursor` — курсор (`this+2`): ровно ОДИН ребёнок получает кадр, остальных
//!   обслуживает `AiSide::service` (`sub_5969D0`: reep остановленных с фиксапом курсора +
//!   `tick(NULL)` некурсорных, сброс фазы, [`crate::logic::ai_node::LeafNode::tick_null`]);
//! * `AiSide::completed_weight` — `this+12`: завершённый ребёнок приносит вес (`slot4` = 1.0,
//!   `sub_59AE10`); деление на вес корня — знаменатель полосы (`AiSide::fraction_of`);
//! * `sub_5B8750`, пре-проверка листа, — активность КОНКРЕТНОГО узла: [`AiWorld::activity_owner`]
//!   ([`Sensed::previous_action_busy`] = `owner == Some(body)`); ходящий ребёнок держит курсор,
//!   пока играет.
//!
//! # Что собственное у порта
//!
//! * **Подкоманды (`SubteamNode`) не воспроизводимы**: связка «контекст → узел» в корпусе не
//!   собрана; плоский список «лист на тело», order/cursor/completed_weight готовы к рекурсии;
//! * **ТЕЛА состояний не восстановлены**: заметка `0x59CCE0` читает диспетчер и переходы, не тела
//!   (0.6–2.7 КБ). Что узел в [`State::Attack`] делает с миром, — минимум порта: стреляет
//!   [`crate::logic::attack::resolve_shot`] и идёт к цели, когда линии нет;
//! * **одно действие на сторону за кадр и один активный ребёнок**: оригинал показывает ИИ-ход тело
//!   за телом (скрытая камера, полоса прогресса), у порта один движок ([`crate::logic::movement`] без
//!   очереди); кадр получает `order[cursor]`, курсор отпускает тело, лишь когда активность доиграла
//!   ([`AiWorld::activity_owner`]);
//! * **патруль только по ФОРМЕ**: `thinkPatrol` (`sub_5A13D0`) выбирает точку `sub_596A40(list,
//!   self, 0, &out, 22.0f)` (радиус `0x697C30`, `00 00 B0 41`); что хранит список и какой элемент
//!   берётся, не прочитано, выбор — `AiWorld::wander` с радиусом оригинала;
//! * **тело, которое не может ни стрелять, ни ходить, объявляется отыгравшим**: без этого сторона с
//!   недостижимой целью держала бы ход вечно (у оригинала подсистемы всегда что-то отвечают).

use crate::logic::activity::Interrupt;
use crate::logic::ai_bot::{BotAct, BotKind, BotNode, BotState, BotWorld, BotZone};
use crate::logic::ai_bus::{BusAct, BusNode, BusState, BusWorld, RouteCell};
use crate::logic::ai_civil::{AlarmistNode, AlarmistWorld};
use crate::logic::ai_node::{
    AssaultNode, AssaultState, CivilianAct, CivilianAttacker, CivilianNode, CivilianState,
    CivilianWorld, HexComparatorKind, Inputs, LeafNode, PatrolNode, PatrolState, PursuitTrigger,
    State, AI_ALERT_RANGE_ASSAULT, AI_ALERT_RANGE_FIXED, CURE_REACH,
};
use crate::logic::checkpoints::CheckPoint;
use crate::logic::movepoints::Gait;
use crate::logic::panic::{PanicPlayer, PanicState};
use std::collections::{BTreeMap, BTreeSet};

mod act;
mod adapters;
mod side;
mod steps;
#[cfg(test)]
mod tests;
mod tick;
mod types;
mod world;

use self::adapters::*;
pub use self::side::*;
pub use self::types::*;
pub use self::world::*;

/// СОБСТВЕННАЯ граница порта на число кадров, что одна сторона компьютера может держать ход БЕЗ ПРОГРЕССА.
///
/// У оригинала такой границы нет. Счётчик сбрасывается, когда движется ЧТО УГОДНО (тело отыграло или действие выполнено), так что сторона из двадцати патрулирующих тел, каждое на своём отрезке, к ней не приближается, как бы долго ни шёл ход по часам. Пятнадцать секунд, когда сторона не делает вообще ничего, — БАГ,
/// и [`SideTick::exhausted`] говорит это вслух, а не заканчивает ход молча.
///
/// Единица — КАДР, потому что сторона компьютера тикается раз в кадр, как у оригинала (драйвер
/// ходов `sub_557150` в логике кадра `sub_403810`, цикл `sub_4AED40`). Частота кадров порта задана
/// ограничителем оригинала (`skin_ui::frame_limiter`, `{ДИЗ sub_4AF600}`: при средней частоте выше
/// `100` кадров/с сон до периода `0.015` с), то есть держится между ≈66 и 100 кадрами/с, а на
/// мониторе 60 Гц — 60. Отсюда `900` кадров ≈ 9–15 с; перевод на секунды изменил бы поведение.
///
/// Это умолчание параметра порта `ai.max_frames_per_turn` ([`crate::core::tuning`]); ход читает `tuning()`.
pub const MAX_FRAMES_PER_TURN: u32 = crate::core::tuning::Tuning::DEFAULT.ai.max_frames_per_turn;

/// Та же граница для стороны, ждущей активность, которую она ВИДИТ играющей.
///
/// Отдельно от [`MAX_FRAMES_PER_TURN`]: пока ненаблюдаемый ИИ-шаг не перематывается
/// (`GameScene::start_ai_move`), здоровый ход тратит сотни кадров без отчёта (одно тело идёт,
/// остальных держит `previous_action_busy`); это не тот застой, ради которого бюджет в пятнадцать
/// секунд. Но активность, которая не кончается, — зависание, поэтому потолок свой, больший: полторы
/// минуты на 60 кадрах/с, выше самого длинного оплаченного маршрута. Единица — кадр, как у
/// [`MAX_FRAMES_PER_TURN`] (там же про частоту кадров): ≈ 54–90 с.
///
/// Умолчание параметра порта `ai.max_frames_while_action_plays` ([`crate::core::tuning`]).
pub const MAX_FRAMES_WHILE_ACTION_PLAYS: u32 = crate::core::tuning::Tuning::DEFAULT
    .ai
    .max_frames_while_action_plays;

// Разделение осмысленно, пока потолок ожидания больше другого: проверено на этапе компиляции, потому что тест утверждал бы про две константы.
const _: () = assert!(MAX_FRAMES_WHILE_ACTION_PLAYS > MAX_FRAMES_PER_TURN);
