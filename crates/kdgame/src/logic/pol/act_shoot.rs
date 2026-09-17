//! TD-Q06: сценарные глаголы выстрела и смерти — `shoot(A,B)`, `kill(A,B)`, `die(X)`.
//!
//! ≙ `PoL::ShootDieAct` (ctor `sub_630D40`, start `sub_630F10`, update `sub_631170`,
//! done `sub_630EE0`). Связывание флагов проверено инструкциями: die(X) — kill=1,
//! shoot=0 и НЕ требует стрелка (`621E2D/621E2F push 1/0`); kill(A,B) — kill=1,
//! shoot=1 (`6226C4/6226C6 push 1/1`); shoot(A,B) — kill=0, shoot=1
//! (`623B04/623B06 push 0/1`). До этого исполнителя не было вовсе: 12 живых
//! `kill(...)`-сцен (jerom/tony/job) и `die(gem)` в `__sys.act` стояли на пустом
//! тике — аудит docs/audit/2026-09-12-top-down-parity.md §8 TD-Q06.
//!
//! Смерть — не «подмена HP»: kill-режим зовёт мировой шов безусловной гибели с
//! виновником (`sub_518BC0`-эквивалент порта), со всеми настоящими последствиями
//! (лента, on_kill/on_dead, вещи, анимация). Выстрел — настоящая активность
//! (`ScriptWorld::script_shoot`): со временем полёта, уроном и расходом патронов.

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};

/// Где акт. `start` (`630F10`) создаёт выстрел; `update` (`631170`) ждёт окончания
/// активности и THEN применяет kill-режим.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShootDieState {
    /// Стрельба идёт (или ещё не создана — тогда первый же `update` это увидит).
    AwaitingShot,
    /// Выстрел окончен (или его не было): применить смерть, если режим kill.
    PendingKill,
}

/// Разбор глагола в тройку «стреляет?/убивает?/кто-кого».
///
/// `die(X)` — единственный без стрелка: его ветвь (`5DF260 → 621E00`) строит акт
/// с пустым первым именем, и смерть цели — единственное, что он делает.
fn roles(verb: ActVerbKind, args: &[Arg]) -> (bool, bool, Option<String>, String) {
    let ident = |index: usize| {
        args.get(index).and_then(|arg| match arg {
            Arg::Ident(name) => Some(name.clone()),
            _ => None,
        })
    };
    match verb {
        ActVerbKind::Shoot => (true, false, ident(0), ident(1).unwrap_or_default()),
        ActVerbKind::Kill => (true, true, ident(0), ident(1).unwrap_or_default()),
        ActVerbKind::Die => (false, true, None, ident(0).unwrap_or_default()),
        _ => (false, false, None, String::new()),
    }
}

/// `sub_630F10`: создать активность выстрела, если режим того требует.
pub fn start(verb: ActVerbKind, args: &[Arg], ctx: &mut ActCtx<'_>) -> ShootDieState {
    let (shoots, _, shooter, _) = roles(verb, args);
    if !shoots {
        return ShootDieState::PendingKill;
    }
    let Some(shooter) = shooter else {
        return ShootDieState::PendingKill;
    };
    let (_, _, _, target) = roles(verb, args);
    let fired = ctx.world().script_shoot(&shooter, &target);
    if !fired {
        // Стрелок/цель/оружие не нашлись и активность не создана. Акт НЕ зависает и
        // НЕ убивает мимо выстрела: завершается молча, как `MovePersonAct`'s
        // «activity == 0 → done = 1». Ветка оригинала при нулевой активности в
        // kill-режиме не дочитана — смерти через неё не выдумываем.
        return ShootDieState::PendingKill;
    }
    ShootDieState::AwaitingShot
}

/// `sub_631170`: ждать окончания активности; по завершении kill-режим убивает цель
/// с указанием виновника (`518BC0` на цели). Возвращает `true`, когда акт закончен.
pub fn update(
    verb: ActVerbKind,
    args: &[Arg],
    state: &mut ShootDieState,
    ctx: &mut ActCtx<'_>,
) -> bool {
    let (shoots, kills, shooter, target) = roles(verb, args);
    match state {
        ShootDieState::AwaitingShot if shoots => {
            let running = shooter
                .as_deref()
                .is_some_and(|name| ctx.world().script_shot_running(name));
            if running {
                return false;
            }
            *state = ShootDieState::PendingKill;
        }
        ShootDieState::AwaitingShot => *state = ShootDieState::PendingKill,
        ShootDieState::PendingKill => {}
    }
    if kills && !target.is_empty() {
        ctx.world().script_kill_by(&target, shooter.as_deref());
    }
    true
}
