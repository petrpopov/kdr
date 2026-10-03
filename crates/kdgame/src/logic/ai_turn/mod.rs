//! A computer side's TURN -- one behaviour-tree node per body, ticked every frame.
//!
//! [`super::ai_node`] recovered the leaf: a state machine that answers "what state am I in" from a
//! set of world questions. It answers nothing about WHO asks them, whose bodies they concern, or
//! what happens to the world afterwards. This module is that half, and it is the seam between the
//! recovered arithmetic and a running scene.
//!
//! # What the original does, and what this reproduces
//!
//! `sub_557040`: a computer side's turn is exactly ONE tick of its tree root per frame, and the
//! fraction that tick returns is the numerator of the progress bar (`sub_557040`'s own quotient,
//! recon note; a leaf weighs `1.0`, a `SubteamNode` the sum of its children).
//!
//! Корень воспроизведён как **`CompoundNode`** (`sub_596870`, тело целиком):
//!
//! * [`AiSide::order`] — список детей (`this+1`): по листу на тело стороны, порядок
//!   ВСТАВКИ (первое появление тела в `side_bodies`, ≙ спавн);
//! * [`AiSide::cursor`] — курсор (`this+2`): ровно ОДИН ребёнок получает полный кадр,
//!   остальные обслуживаются [`AiSide::service`] (`sub_5969D0`: reep остановленных с
//!   фиксапом курсора + `tick(NULL)` некурсорных — сброс фазы диспетчера,
//!   [`super::ai_node::LeafNode::tick_null`]);
//! * [`AiSide::completed_weight`] — накопитель `this+12`: завершённый ребёнок приносит
//!   свой вес (`slot4` = 1.0, `sub_59AE10`); `sub_557040` делит на вес корня — это
//!   ЗНАМЕНАТЕЛЬ полосы прогресса ([`AiSide::fraction_of`]);
//! * `sub_5B8750`, пре-гейт листа, — активность КОНКРЕТНОГО узла: у настоящего мира это
//!   [`AiWorld::activity_owner`] ([`Sensed::previous_action_busy`] отвечает
//!   `owner == Some(body)`); ходящий ребёнок держит курсор на себе, пока играет.
//!
//! # What is this port's own, and is NOT recovered
//!
//! ⚠️ **Подкоманды (`SubteamNode`) не воспроизводимы.** Вставка листьев data-driven из
//! `ai.txt` (`subteam`), и точная связка «контекст → узел дерева» в корпусе не собрана:
//! у порта плоский список «лист на тело», архитектура order/cursor/completed_weight готова
//! к рекурсивному обобщению, когда связка будет дочитана. Записано в
//!
//! ⚠️ **The state BODIES are not recovered at all** -- recon note `0x59CCE0` reads the dispatcher
//! and the transitions, and every handler's body (0.6-2.7 KB each) is unread. So what a node in
//! [`State::Attack`] actually DOES to the world is this port's own minimum: fire the weapon the
//! same [`super::attack::resolve_shot`] the player's own key fires, and walk toward the target when
//! there is no line to it. Nothing here claims to be the original's behaviour beyond the state it
//! is done in.
//!
//! ⚠️ **One action per side per frame — и ровно один активный ребёнок.** Оригинал показывает
//! ИИ-ход тело за телом — для того существуют скрытая камера и полоса прогресса; у порта тоже
//! один движок ([`super::movement`] не имеет очереди). Курсор даёт это из контракта движка:
//! кадр получает только `order[cursor]`; его «нога» (патруль/возврат/подход) отмечает тело
//! сыгравшим в тот же кадр, но курсор отпускает тело, лишь когда его активность доиграла
//! ([`AiWorld::activity_owner`]) — так, как у движка держал бы ходящий ребёнок.
//!
//! ⚠️ **Patrolling is recovered only as far as its SHAPE.** `thinkPatrol` (`sub_5A13D0`, state `0`
//! of `PatrolEnemyNode`) picks a point through `sub_596A40(list, self, 0, &out, 22.0f)` -- a walk
//! over a list of objects computing distances -- and then sets the node walking. The radius `22.0`
//! is disassembler-grade (VA `0x697C30`, bytes `00 00 B0 41`). What the LIST holds and which
//! element it picks were not read, so [`AiWorld::wander`]'s own implementation chooses; the radius
//! is the original's.
//!
//! ⚠️ **A body that can neither shoot nor walk is declared played out**, which the original has no
//! equivalent for: its handlers reach subsystems that always have SOMETHING to answer. Without it a
//! side whose bodies see a target they cannot reach would hold the turn forever.

use super::activity::Interrupt;
use super::ai_bot::{BotAct, BotKind, BotNode, BotState, BotWorld, BotZone};
use super::ai_bus::{BusAct, BusNode, BusState, BusWorld, RouteCell};
use super::ai_civil::{AlarmistNode, AlarmistWorld};
use super::ai_node::{
    AssaultNode, AssaultState, CivilianAct, CivilianAttacker, CivilianNode, CivilianState,
    CivilianWorld, HexComparatorKind, Inputs, LeafNode, PatrolNode, PatrolState, PursuitTrigger,
    State, AI_ALERT_RANGE_ASSAULT, AI_ALERT_RANGE_FIXED, CURE_REACH,
};
use super::checkpoints::CheckPoint;
use super::movepoints::Gait;
use super::panic::{PanicPlayer, PanicState};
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

/// The port's own bound on how many frames one computer side may hold the turn WITHOUT PROGRESS.
///
/// The original has no such bound. The counter resets whenever ANYTHING moves -- a body playing
/// out, or an action being performed -- so a side of twenty patrolling bodies, each walking its
/// own leg, never approaches it however long the turn takes in wall-clock terms. Fifteen seconds
/// of a side doing nothing at all is a BUG, and [`SideTick::exhausted`] says so out loud rather
/// than ending the turn quietly.
pub const MAX_FRAMES_PER_TURN: u32 = 900;

/// The same bound for a side that is waiting on an activity it can SEE playing.
///
/// Split this out of [`MAX_FRAMES_PER_TURN`]. Once an unwatched AI walk stopped being
/// fast-forwarded (`GameScene::start_ai_move`), a perfectly healthy turn started spending hundreds
/// of consecutive frames with nothing to report: one body is walking, the rest are held off by
/// `previous_action_busy`, so no body plays out and no action is performed. Those frames are not
/// the stall the fifteen-second budget exists to catch.
///
/// They are not free either -- an activity that never finishes is a genuine hang -- so the wait has
/// its own, far larger ceiling: a minute and a half at sixty frames a second, well past the longest
/// route any body's move points can pay for, and still finite.
pub const MAX_FRAMES_WHILE_ACTION_PLAYS: u32 = 5400;

// The split only means anything while the waiting ceiling is the larger of the two -- checked at
// compile time, because a test asserting it would be asserting on two constants.
const _: () = assert!(MAX_FRAMES_WHILE_ACTION_PLAYS > MAX_FRAMES_PER_TURN);
