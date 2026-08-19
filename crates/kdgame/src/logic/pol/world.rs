//! The seam between an act and the level it acts on — task C0.
//!
//! Contract: `docs/superpowers/specs/2026-08-19-script-engine-session-c-seam.md`, decisions 1 and 2.
//! The trait is declared WHOLE here, once, in the first task of session C, so that the four tasks
//! that fill it in (C1 rewards, C2 entities, C3 campaign, C4 the wiring into `GameScene`) never have
//! to reshape it and never collide in this file.
//!
//! # Why the acts reach the world directly, and not through the act log
//!
//! Until now every verb was a stub that wrote its call into [`super::act::ActLog`], and
//! [`super::runtime::PolRuntime`] read that log back to move counters and the journal. That works
//! for INSTANT verbs and for nothing else: `open`/`close` are acts with a DURATION, and the duration
//! is handed to them by the door in the frame they start. `[ПСК]` `PoL::DoorAct::start` `0x62FFA0`
//! takes `t = sub_4367F0(obj, …)` and stores `remaining = t − now`; a door that is not there yields
//! `0.0` and the act finishes on its first `update` (`docs/audit/recon-script-04-acts.md` §Q6).
//! A post-hoc walk over the log physically cannot put that number back inside the act. The original
//! calls the world from the act body, so the port hands the act body a world.
//!
//! ⛔ What did NOT move here: the counter verbs (`inc`/`dec`/`add`/`reset`/`pulse`), the journal
//! verbs (`addrec`/`eraserec`/`add_news`) and `qsend`. Their addressee is the registry and the quest
//! log, not the level, and `PolRuntime::apply_new_effects` keeps them (contract §1).
//!
//! ⚠️ **There is no `die` here.** `docs/audit/recon-script-04-acts.md` §Q6 records the class behind
//! the verb as "probably `PoL::ShootDieAct` — **not taken apart**", and the shipped campaign uses it
//! zero times. Declaring a method for it would be inventing a shape (`docs/REGLAMENT.md`,
//! prohibition 2); the verb stays a stub and the debt is a line in `PLAN.md`.

use crate::logic::alignment::Relation;

/// Everything an act can touch in the world. ≙ the globals through which the original's acts reach
/// the level: the entity registry (`sub_5C6A50`), the spawner (`dword_70FD74`), the faction manager
/// (`sub_576080`), the roster (`sub_5CA090`) and the screen manager (`dword_70D3F4`).
///
/// Every method is a stub in task C0 — nothing calls the trait yet except the acts that C1–C3 will
/// rewrite. [`NoWorld`] is what the game passes until C4 makes `GameScene` implement this.
pub trait ScriptWorld {
    // --- C2: entities -------------------------------------------------------

    /// ≙ spawner slot 12 `sub_54B490` plus the `SpawnOnlyWithSysId` rule.
    /// Returns how many bodies were put on the level.
    fn spawn_by_sys_id(&mut self, sys_id: &str) -> usize;

    /// ≙ `PoL::DisappearAct` `0x633460`: take EVERY body with this `sys_id` off the level.
    fn disappear(&mut self, sys_id: &str) -> usize;

    /// ≙ `PoL::DestructAct` `0x630D10`: 10000.0 damage to the object with this name.
    fn destruct(&mut self, name: &str);

    /// ≙ `PoL::DoorAct::start` `0x62FFA0`. Returns how many seconds the door will take to move;
    /// no such door ⇒ `0.0`, and the act finishes on its first `update`.
    fn door(&mut self, name: &str, open: bool) -> f32;

    // --- C1: rewards and relations ------------------------------------------

    /// How many fighters are in the squad — the divisor of `exp(N)` (≙ counting entities of
    /// kind 256 / filter 4).
    fn squad_size(&self) -> usize;

    /// Hand out one increment per fighter, in squad order. ≙ `sub_526A20` + `sub_514190`.
    fn grant_experience(&mut self, per_member: &[i32]);

    /// ≙ `PoL::GiveItemsAct` `0x6331D0`. `to = None` ⇒ the player.
    fn give(&mut self, item: &str, to: Option<&str>);

    /// ≙ `PoL::GiveMoneyAct` `0x631A90` (0 calls in the shipped data, but the verb exists).
    fn give_money(&mut self, amount: i32);

    /// ≙ `sub_577D30`, called TWICE — the relation is set symmetrically.
    fn set_alignment(&mut self, a: &str, b: &str, relation: Relation);

    // --- C2: the squad ------------------------------------------------------

    /// ≙ `sub_5C9640`/`sub_5CA730` on the roster `sub_5CA090()`. `force_` and only `force_`.
    fn roster_set(&mut self, sys_id: &str, allowed: bool);

    /// ≙ `sub_5C62E0` — joining the squad THROUGH the roster check.
    fn squad_add(&mut self, sys_id: &str) -> bool;

    /// ≙ `sub_5C71A0` — leaving the squad.
    fn squad_remove(&mut self, sys_id: &str) -> bool;

    // --- C3: the campaign ---------------------------------------------------

    /// The second half of `enable_level`/`disable_level`: recompute the bit mask of the CURRENT
    /// map's active exit zones. ≙ `sub_534040(dword_70FC4C, …)` inside `sub_549CF0`.
    fn refresh_exit_mask(&mut self);

    /// ≙ `sub_523B10` — ask the screen manager for a level change. Does not load the level itself.
    fn request_level(&mut self, destination: &str);

    /// ≙ `sub_46AF10` — the movie's name, with no path and no extension.
    fn play_movie(&mut self, name: &str);

    /// ≙ `WinGameAct` / `LooseGameAct`: raise the "the game is over" flag.
    fn end_game(&mut self, win: bool);

    // --- D3: the cutscene mode ----------------------------------------------

    /// ≙ the gate `sub_6341B0` (`0x6341B0`): may a scene start on this frame?
    ///
    /// The original asks the widget manager for a child named `"LoadingScreen"` (`off_6F27E0`,
    /// read from the image at `0x687384`) and answers yes when there is none or it is invisible —
    /// so a scene declared on `on start` WAITS OUT the level load instead of playing under it.
    /// See [`crate::logic::script_scene::ScriptSceneMode::gate_open`].
    fn scene_gate_open(&self) -> bool;

    /// ≙ `SceneLock::SceneLock` (`sub_634B80`, `0x634B80`): `dword_711688++`, and the mode is
    /// entered only on the `0 -> 1` transition ([`crate::logic::script_scene::ScriptSceneMode`]).
    fn enter_scene_mode(&mut self);

    /// ≙ `SceneLock::~SceneLock` (`sub_634BB0`, `0x634BB0`): `--dword_711688`, and the mode is left
    /// only on the `1 -> 0` transition.
    fn leave_scene_mode(&mut self);
}

/// The world that is not there: the campaign ticks outside a level too, and in every unit test.
///
/// Every method does nothing; `spawn_by_sys_id`/`disappear` answer `0`, `door` answers `0.0` — the
/// same answer the original gives for a door it cannot find, so an act handed this world finishes
/// exactly as it does today.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoWorld;

impl ScriptWorld for NoWorld {
    fn spawn_by_sys_id(&mut self, _sys_id: &str) -> usize {
        0
    }

    fn disappear(&mut self, _sys_id: &str) -> usize {
        0
    }

    fn destruct(&mut self, _name: &str) {}

    fn door(&mut self, _name: &str, _open: bool) -> f32 {
        0.0
    }

    fn squad_size(&self) -> usize {
        0
    }

    fn grant_experience(&mut self, _per_member: &[i32]) {}

    fn give(&mut self, _item: &str, _to: Option<&str>) {}

    fn give_money(&mut self, _amount: i32) {}

    fn set_alignment(&mut self, _a: &str, _b: &str, _relation: Relation) {}

    fn roster_set(&mut self, _sys_id: &str, _allowed: bool) {}

    fn squad_add(&mut self, _sys_id: &str) -> bool {
        false
    }

    fn squad_remove(&mut self, _sys_id: &str) -> bool {
        false
    }

    fn refresh_exit_mask(&mut self) {}

    fn request_level(&mut self, _destination: &str) {}

    fn play_movie(&mut self, _name: &str) {}

    fn end_game(&mut self, _win: bool) {}

    /// Open, because a world that is not there has no `LoadingScreen` in it — the same answer the
    /// original gives when the lookup misses.
    fn scene_gate_open(&self) -> bool {
        true
    }

    fn enter_scene_mode(&mut self) {}

    fn leave_scene_mode(&mut self) {}
}
