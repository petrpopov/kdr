//! Шесть глаголов, КОГО-ТО ВОДЯЩИХ: `walk`, `run`, `crawl` и формы `z`. Все шесть — ОДИН класс
//! оригинала `PoL::MovePersonAct` (vtable `0x69AB74`, вторая база `EntityObserver` `0x69ABA0`);
//! глагол решает лишь строку походки [`MoveGait`] и то, пара ли координат второй аргумент или имя
//! помеченной клетки. Источники: переключатель декораторов `sub_5AD870`, таблица параметров
//! движения VA `0x70AAD8`.
//!
//! | verb | `{ДАН}` uses | gait row | target |
//! |---|---|---|---|
//! | `walk(who,x,y)` | 35 | 0 | coordinates |
//! | `run(who,x,y)` | 22 | 1 | coordinates |
//! | `crawl(who,x,y)` | 0 | 2 | coordinates |
//! | `walkz(who,zone)` | 0 | 0 | zone name |
//! | `runz(who,zone)` | 11 | 1 | zone name |
//! | `crawlz(who,zone)` | 0 | 2 | zone name |
//!
//! # Длительный глагол: конец решает МИР
//!
//! `wait`/`camfocus` считают секунды, `open`/`close` — длительность от двери, ходьба кончается,
//! когда мир скажет. `{ПСК}` `PoL::MovePersonAct::update` (`0x633AB0`):
//!
//! ```text
//! v3 = this->activity;                       // +64
//! if (v3 != 0) {
//!     if (v3->isRunning(1)) return;          // still walking -- nothing else happens
//!     ...restore +52/+56/+60 onto the mover, unsubscribe, release the activity...
//! }
//! this->done = 1;                            // +49, UNCONDITIONAL
//! ```
//!
//! Акт, чей `start` не создал активность, готов на первом `update`; создавший — на первом `update`
//! после остановки тела. **Таймаута нет**, пути ошибки тоже: все отказы `start` молчаливы.
//!
//! # Скриптовая ходьба ничего не тратит (измерено)
//!
//! `start` строит активность `sub_5AD870(entity, path, 0x80020)`, и в этом слове нет ни одного из
//! трёх классов очков движения: `UpdateMPDrv` (бит `0x1`, единственный в цепочке ТРАТИТ очко),
//! `MPLimitDrv` (`0x4`), `StepLimitDrv` (`0x8`) — гейты и конструкторы дизассемблированы в
//! константах [`crate::logic::activity`] ([`DRV_UPDATE_MP`](crate::logic::activity::DRV_UPDATE_MP),
//! [`DRV_MP_LIMIT`](crate::logic::activity::DRV_MP_LIMIT),
//! [`DRV_STEP_LIMIT`](crate::logic::activity::DRV_STEP_LIMIT)), имена классов — из RTTI образа. В
//! ролике тело ходит без очков по маршруту, который не потянуло бы, и баланс после сцены прежний.

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};
use super::world::{MoveGait, MoveTarget, ScriptMove};

/// Какую строку походки просит глагол и имя ли его цель; `None` для чужого глагола (недостижимо:
/// [`super::act::LeafAct`] строит тайминг движения только для шести).
#[must_use]
fn shape(verb: ActVerbKind) -> Option<(MoveGait, Form)> {
    match verb {
        ActVerbKind::Walk => Some((MoveGait::Walk, Form::Cell)),
        ActVerbKind::Run => Some((MoveGait::Run, Form::Cell)),
        ActVerbKind::Crawl => Some((MoveGait::Crawl, Form::Cell)),
        ActVerbKind::WalkZ => Some((MoveGait::Walk, Form::Zone)),
        ActVerbKind::RunZ => Some((MoveGait::Run, Form::Zone)),
        ActVerbKind::CrawlZ => Some((MoveGait::Crawl, Form::Zone)),
        // Глагол порта `{ВЫВ ПОРТА}`: бег к ТЕЛУ (или месту его смерти) — `game.exe` E3 scene3
        // `sub_5BA200`: `sub_5AF050` (бег) tony к клетке места смерти mortimer, запомненной
        // конструктором сцены `sub_5B9E00` (`sub_4A0FA0` от позиции тела).
        ActVerbKind::KdrRunTo => Some((MoveGait::Run, Form::Body)),
        _ => None,
    }
}

/// Форма цели глагола: пара координат, имя помеченной клетки или имя тела.
#[derive(Clone, Copy)]
enum Form {
    Cell,
    Zone,
    Body,
}

#[must_use]
pub fn is_move_verb(verb: ActVerbKind) -> bool {
    shape(verb).is_some()
}

/// `PoL::MovePersonAct::start` (`0x633810`) — из `super::act::LeafAct::start`, в своём кадре, за
/// кадр до первого `update`. Семь шагов и все отказы — дело
/// [`ScriptWorld::script_move`](super::world::ScriptWorld::script_move); здесь решается только то,
/// что говорит глагол: строка походки и форма цели. Вызов, не разбирающийся ни в одну форму, — тоже
/// молчаливый отказ (конструктор оригинала сохранил бы пустой `sys_id`, который `sub_5C6A50` не
/// найдёт).
pub fn move_start(verb: ActVerbKind, args: &[Arg], ctx: &mut ActCtx<'_>) -> Option<ScriptMove> {
    let (gait, form) = shape(verb)?;
    let who = args
        .first()
        .and_then(Arg::as_ident)
        .filter(|s| !s.is_empty())?;
    let named = || {
        args.get(1)
            .and_then(Arg::as_ident)
            .filter(|s| !s.is_empty())
    };
    let target = if let Form::Zone = form {
        MoveTarget::Zone(named()?)
    } else if let Form::Body = form {
        MoveTarget::Body(named()?)
    } else {
        // Обе координаты в каждом вызове — `INTEGER`; `walk` с дробью в `Arg::Int` не разберётся и
        // отвергается, а не округляется.
        let x = i32::try_from(args.get(1).and_then(Arg::as_int)?).ok()?;
        let y = i32::try_from(args.get(2).and_then(Arg::as_int)?).ok()?;
        MoveTarget::Cell { x, y }
    };
    let started = ctx.world().script_move(who, target, gait);
    match started {
        Some(handle) => eprintln!(
            "kdrport pol: {}({who}, {target:?}) -> body #{} walking",
            super::act::verb_keyword(verb),
            handle.body
        ),
        // Какой из пяти отказов — диагностирует мир (оригинал не печатает ничего).
        None => eprintln!(
            "kdrport pol: {}({who}, {target:?}) -> nobody walks; the act is done",
            super::act::verb_keyword(verb)
        ),
    }
    started
}

/// `PoL::MovePersonAct::update` (`0x633AB0`) — из `super::act::LeafAct::update` каждый кадр жизни акта.
/// `true` — акт закончен. Половина восстановления выполняется ровно один раз,
/// в кадр, когда активность впервые найдена остановленной (тот же кадр, где у оригинала поднимается `+49`).
pub fn move_update(handle: Option<ScriptMove>, ctx: &mut ActCtx<'_>) -> bool {
    let Some(handle) = handle else {
        // `if (activity != 0)` ложно: спрашивать и восстанавливать нечего, `done = 1`.
        return true;
    };
    if ctx.world().script_move_running(handle.body) {
        return false;
    }
    ctx.world().script_move_finish(handle);
    true
}
