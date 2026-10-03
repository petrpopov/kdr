//! `PoL::Act` — интерфейс акта из десяти слотов и все акты, которые гоняет планировщик.
//!
//! # Интерфейс
//!
//! Семь значимых слотов vtable = семь методов [`Act`]:
//!
//! | slot | offset | method | original |
//! |---|---|---|---|
//! | 3 | +12 | [`Act::stop`] | `SequentialAct::stop` 0x633C30 calls it on every unfinished child |
//! | 4 | +16 | [`Act::is_started`] | `WaitAct` 0x630B90 = `return this[8]` |
//! | 5 | +20 | [`Act::start`] | `SequentialAct::start` 0x633C60 calls it on the first child |
//! | 6 | +24 | [`Act::update`] | `WaitAct::update` 0x62FEF0, `float` argument |
//! | 7 | +28 | [`Act::is_done`] | checked before `update`, never merged with it |
//! | 8 | +32 | [`Act::is_terminating`] | `return 1` everywhere except `CamFollowAct` |
//! | 9 | +36 | [`Act::is_game_ending`] | `return 1` only in `WinGameAct` / `LooseGameAct` |
//!
//! # Три факта, определяющие весь тайминг кампании
//!
//! 1. **`start()` и первый `update()` — в РАЗНЫХ кадрах.** Гонщик `sub_5C27D0` — `if (!isStarted())
//!    start(); else update(dt);`, не оба.
//!    Тест, зовущий их подряд, меряет то, чего игра не делает ([`super::sched::ActQueue::tick`]).
//! 2. **`|` кончается с ПОСЛЕДНИМ ребёнком и считает только `is_terminating()`.**
//!    `ParallelAct::isDone` (0x62B2D0) = `total != 0 && done == total`,
//!    `total` считается в конструкторе; `camfollow` в него не входит и сцену не держит.
//! 3. **`wait(N)` — N СЕКУНД реального времени**: число — `atof` в поле `f32`, из него вычитается
//!    тот же `dt`, что гонит анимацию.
//!
//! Так `(camfocus(x) | wait(1))` перестаёт быть противоречием: `camfocus` — ровно 0.5 с (константа
//! VA `0x682AB4` = `0.5f`), `wait(1)` — 1 с, группа кончается через 1 с.
//!
//! # Что настоящее, что заглушка
//!
//! Заглушки пишут свой вызов в [`ActLog`] и завершаются, но тайминг настоящий (ошибка длительности
//! проявилась бы багом камеры):
//!
//! | verb | here |
//! |---|---|
//! | `wait(N)` | real, N seconds |
//! | `camfocus` | real, 0.5 s; target lookup and flight ([`super::act_cam`]) |
//! | `camfollow` | real, never finishes and never counts; aims every frame |
//! | `sscene` | real decorator: runs its inner act, one event per mode change |
//! | `open`/`close` | real — the DOOR hands `start` the duration ([`super::act_entity`]) |
//! | `walk`/`run`/`crawl`(`z`) | real — lasts as long as the WALK does ([`super::act_move`]) |
//! | `movie`/… | stub, finishes in its first `update` |
//! | everything instant (`say`, `spawnz`, `exp`, …) | faithful timing |
//!
//! Акту вместе с журналом отдаётся [`world`](super::world::ScriptWorld); эффекты вешают модули, все
//! зовутся из [`LeafAct::update`] в тот же кадр:
//! * [`super::act_world`]: `exp`, `give`, `money`, `alignment`;
//! * [`super::act_entity`]: `spawnz`, `disappear`, `destruct`, `open`, `close`, три `*_hero`;
//!   тайминг решает мир только у `open`/`close`;
//! * [`super::act_campaign`]: `enable_level`, `disable_level`, `phase`, `level`, `movie`,
//!   `wingame`/`loosegame`;
//! * [`super::act_move`]: `walk`, `run`, `crawl`, `walkz`, `runz`, `crawlz` — ДЛИТЕЛЬНЫЕ: `start`
//!   просит мир о ходьбе, `update` спрашивает, кончилась ли;
//! * [`super::act_cam`]: `camfocus`, `camfollow` — работа разнесена по `start` И `update`, поэтому
//!   цепляются от [`Timing`], а не от `perform`.
//!
//! `camfocus` разрешает цель тремя способами, и если все промахнулись — сдвигает старт на 0.5 с
//! назад, так что акт кончается на первом `update`
//! (диассемблер двух хвостов `0x633E20` — в [`super::act_cam`]).
//!
//! # Где пишется журнал
//!
//! Каждый листовой акт пишет ровно один [`ActEvent`] **на первом `update()`** (мгновенные акты
//! оригинала делают работу именно там; их `update` кончается `done = 1`).
//! У `wait`/`camfocus`/`camfollow` работа оригинала в `start()`, их событие на кадр позже — это
//! свойство ЖУРНАЛА, не тайминга; зато один кадр = один акт.
//! `sscene` — единственный составной, что пишет: вход и выход из режима — сами по себе эффект.

use super::act_campaign::{self, CampaignState};
use super::ast::{ActExpr, ActVerb, ActVerbKind, Arg, QuestMsg};
use super::world::ScriptWorld;
use std::collections::HashMap;

mod build;
mod composite;
mod context;
mod leaf;
mod scene_report;
#[cfg(test)]
mod tests;

pub use self::build::*;
pub use self::composite::*;
pub use self::context::*;
pub use self::leaf::*;
pub use self::scene_report::*;

/// Сколько секунд летит `camfocus`.
/// `[ДИЗ]` константа `.rdata` VA `0x682AB4` = `00 00 00 3F` = `0.5f` (как `f64` было бы `32.0`).
pub const CAMFOCUS_SECONDS: f32 = 0.5;

/// Сглаживание `camfollow` в секундах — непосредственное `0x3E4CCCCD` в `PoL::CamFollowAct::update`
/// (0x631EA0), подаётся камере из [`super::act_cam::follow_update`].
pub const CAMFOLLOW_SMOOTHING: f32 = 0.2;

/// Глубина, на какой [`build`] идёт по ссылкам на акты.
/// У оригинала лимита нет (рекурсия до конца стека); цикл — ошибка данных, порт логирует.
pub const MAX_REF_DEPTH: usize = 32;
