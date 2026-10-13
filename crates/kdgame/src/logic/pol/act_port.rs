//! Глаголы ПОРТА `{ВЫВ ПОРТА}` для постановочных сцен КДР 1.8: у языка актов kdgame/ремастера
//! (103 ключевых слова `initLiterals`) нет поворота, размещения на клетку и групповой ходьбы к
//! телу, а сцены `game.exe` 1.8 делали это кодом (`docs/preremaster-convert-spec.md`, раздел 7).
//! Каждый глагол повторяет ровно то, что делает код сцены `game.exe`; ремастер их не пишет.
//! Тела `who` — поставленные последним `spawnz(who)` (сцена `game.exe` ведёт тела, которые создала
//! сама, `sub_5AE1C0(name, 1)`), без такого `spawnz` — все тела с этим `sys_id`.
//!
//! | глагол | сцена `game.exe` | что делает |
//! |---|---|---|
//! | `kdr_face(who, target)` | E2 scene2 `sub_5B83A0` → `sub_5AF800` | тела `who` к `target` |
//! | `kdr_place(who, x, y)` | E3 scene2 `sub_5B92F0` → `sub_5AEC30` | на клетки столбцов по пять |
//! | `kdr_surround(who, target)` | E2 scene2 `sub_5B83A0` → `sub_5AECF0` | шагом к шести клеткам у цели |
//! | `kdr_runto(who, target)` | E3 scene3 `sub_5BA200` → `sub_5AF050` | бег к свободному соседу живого тела / к месту смерти ([`super::act_move`]); E1 scene6 — chill к troy (`sub_5AF450`) |
//! | `kdr_vanish(who, heroes\|traders)` | E1 scene7 `sub_5B03E0`, E2 scene2 `sub_5B0B80` | `disappear` + запись в список убитых героев/торговцев |

use super::act::ActCtx;
use super::ast::{ActVerbKind, Arg};
use super::world::ScriptMove;

/// Сколько тел ведёт `kdr_surround`: клеток вокруг цели у `game.exe` шесть.
pub const SURROUND_BODIES: usize = 6;

fn ident(args: &[Arg], at: usize) -> Option<&str> {
    args.get(at)
        .and_then(Arg::as_ident)
        .filter(|s| !s.is_empty())
}

/// Мгновенные глаголы порта — в кадр первого `update`, как `act_world::perform`.
pub fn perform(verb: ActVerbKind, args: &[Arg], ctx: &mut ActCtx<'_>) {
    match verb {
        ActVerbKind::KdrFace => {
            if let (Some(who), Some(target)) = (ident(args, 0), ident(args, 1)) {
                ctx.world().script_face(who, target);
            }
        }
        ActVerbKind::KdrPlace => {
            let x = args
                .get(1)
                .and_then(Arg::as_int)
                .and_then(|v| i32::try_from(v).ok());
            let y = args
                .get(2)
                .and_then(Arg::as_int)
                .and_then(|v| i32::try_from(v).ok());
            if let (Some(who), Some(x), Some(y)) = (ident(args, 0), x, y) {
                ctx.world().script_place(who, x, y);
            }
        }
        ActVerbKind::KdrVanish => {
            if let (Some(who), Some(list)) = (ident(args, 0), ident(args, 1)) {
                ctx.world()
                    .script_vanish(who, list.eq_ignore_ascii_case("traders"));
            }
        }
        _ => {}
    }
}

/// `kdr_surround` `start`: прогулки, которые начались.
pub fn surround_start(args: &[Arg], ctx: &mut ActCtx<'_>) -> [Option<ScriptMove>; SURROUND_BODIES] {
    let mut out = [None; SURROUND_BODIES];
    if let (Some(who), Some(target)) = (ident(args, 0), ident(args, 1)) {
        for (slot, handle) in out.iter_mut().zip(ctx.world().script_surround(who, target)) {
            *slot = Some(handle);
        }
    }
    out
}

/// `kdr_surround` `update`: закончить каждую вставшую прогулку (как `MovePersonAct::update`);
/// `true` — встали все (у `game.exe` — `sub_5B8850`: все шесть «human» отчитались).
pub fn surround_update(
    moves: &mut [Option<ScriptMove>; SURROUND_BODIES],
    ctx: &mut ActCtx<'_>,
) -> bool {
    for slot in moves.iter_mut() {
        if let Some(handle) = *slot {
            if !ctx.world().script_move_running(handle.body) {
                ctx.world().script_move_finish(handle);
                *slot = None;
            }
        }
    }
    moves.iter().all(Option::is_none)
}
