//! Сценарные глаголы выстрела и смерти — `shoot(A,B)`, `kill(A,B)`, `die(X)`.
//!
//! ≙ `PoL::ShootDieAct` (ctor `sub_630D40`, start `sub_630F10`, update `sub_631170`, done `sub_630EE0`).
//! Флаги проверены по инструкциям: `die(X)` — kill=1, shoot=0, стрелок не нужен (`621E2D/621E2F push 1/0`);
//! `kill(A,B)` — kill=1, shoot=1 (`6226C4/6226C6 push 1/1`); `shoot(A,B)` — kill=0, shoot=1
//! (`623B04/623B06 push 0/1`).
//!
//! Смерть — не «подмена HP»: kill-режим зовёт мировой шов безусловной гибели с виновником
//! (`sub_518BC0`-эквивалент порта) со всеми последствиями; выстрел — настоящая активность
//! (`ScriptWorld::script_shoot`) со временем полёта, уроном и расходом патронов.

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};

/// Где акт: `start` (`630F10`) создаёт выстрел, `update` (`631170`) ждёт его конца и затем
/// применяет kill-режим.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShootDieState {
    /// Стрельба идёт (или ещё не создана).
    AwaitingShot,
    /// Выстрел окончен: применить смерть, если режим kill.
    PendingKill,
}

/// Разбор глагола в тройку «стреляет?/убивает?/кто-кого».
///
/// `die(X)` без стрелка: его ветвь (`5DF260 → 621E00`) строит акт с пустым первым именем.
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
        // Активность не создана: акт завершается молча (как `MovePersonAct` при «activity == 0 → done = 1»).
        // Ветка оригинала для kill-режима при нулевой активности не дочитана — смерть через неё не
        // выдумываем.
        return ShootDieState::PendingKill;
    }
    ShootDieState::AwaitingShot
}

/// `sub_631170`: ждать окончания активности; затем kill-режим убивает цель с указанием виновника
/// (`518BC0` на цели). `true` — акт закончен.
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
