//! `PoL::` — the campaign scripting engine embedded in `kdgame.exe`: quests, triggers, acts.
//!
//! Spec: `docs/superpowers/specs/2026-08-16-script-engine.md`. Plan:
//! `docs/superpowers/plans/2026-08-16-script-engine-plan.md`. Recon, six reports:
//! `docs/audit/recon-script-01-grammar.md` … `-06-campaign.md`.
//!
//! The original reads `Scripts/acts/*.act` — 53 shipped files, of which 18 hold live code — and
//! runs the whole campaign out of them: who hands out which quest, what a conversation triggers,
//! which cutscene plays, what a reward is, which levels stay locked. `PoL` is `Power of Law`, the
//! stock game this engine came from, and it is the largest single logical group in the image
//! (~110 classes).
//!
//! # Submodules
//!
//! | module | what it is | original |
//! |---|---|---|
//! | [`lex`] | tokenizer: 103 keywords, CP1251, `/* */` and `//` | `ActScriptLexer`, `sub_5F9330` |
//! | [`ast`] | the syntax tree, numbered like the original's imaginary tokens 4..=125 | `off_7097F8` |
//! | [`parse`] | recursive descent over the EBNF of recon §2.2 | `ActScriptParser`, `sub_6105E0` |
//! | [`act`] | the ten-slot act interface, `&`/`\|`, `sscene`, and a stub per verb | `PoL::*Act`, ~40 classes |
//! | [`act_world`] | what `exp`/`give`/`money`/`alignment` do TO the level | `PoL::GiveExpAct` &co. |
//! | [`act_entity`] | what `spawnz`/`disappear`/`destruct`/`open`/`close`/`*_hero` do to the level | `PoL::{Spawn,Disappear,Destruct,Door,Hero}Act` |
//! | [`act_move`] | ⭐ the six walking verbs — the first LASTING verb whose end the world decides | `PoL::MovePersonAct`, `0x633810`/`0x633AB0` |
//! | [`act_say`] | ⭐ `say` — the one act that WAITS for the player, and freezes the whole queue while it does | `PoL::SayAct`, `0x62FCD0` |
//! | [`act_campaign`] | the six campaign verbs: `enable_level`/`disable_level`, `phase`, `level`, `movie`, `wingame`/`loosegame` | wrappers over the spawner's slots 3/7/8/10 |
//! | [`sched`] | the queue of top-level acts; only its head runs | `sub_5C27D0`, singleton `dword_7112C0` |
//! | [`registry`] | one namespace for the campaign, name resolution as a phase | `dword_711328` |
//! | [`cond`], [`counter`], [`signal`] | the subscription graph and its leaves | `PoL::Condition` &co. |
//! | [`act_cam`] | what `camfocus`/`camfollow` do to the CAMERA | `PoL::{CameraFocus,CamFollow}Act` |
//! | [`death_place`] | ⭐ where each named body died — what `camfocus`'s second resolution step reads | `PoL::TaskDatabase + 0x3C` |
//! | [`journal`] | the quest log `addrec`/`eraserec` write | `DiaryManagerImp`, `sub_5CB7C0` |
//! | [`quest`] | the ten-state machine, its five handler edges and `qsend` | `PoL::Quest`, `sub_625E10` |
//! | [`task`] | the completion criteria a quest is built out of | `PoL::Task` + 5 subclasses |
//! | [`runtime`] | ⭐ **the seam into the running game** — load, tick, signals | `sub_5C8420` |
//! | [`world`] | ⭐ **the seam into the LEVEL** — what an act may touch, handed down to the act body | the globals `sub_5C6A50`, `dword_70FD74`, `sub_576080`, `sub_5CA090`, `dword_70D3F4` |
//!
//! Everything else the milestone needs — the journal, the real acts — is a separate session and
//! will arrive as separate submodules here.
//!
//! # Two facts about this language that a reader will otherwise get backwards
//!
//! * **`&` means SEQUENTIALLY and `|` means IN PARALLEL** (tokens 154 and 153). Intuition says the
//!   opposite. `&` also binds TIGHTER, and both are right-associative.
//! * **`&` and `|` mean different things on the two sides of `:`**: boolean logic in a condition,
//!   temporal composition in an action. [`ast::CondExpr`] and [`ast::ActExpr`] are separate types
//!   so that the two can never be confused for one another by accident.
//!
//! # Loading, when it exists
//!
//! The original parses the whole directory ONCE, in the `Shell` constructor (`sub_5C8420`, reached
//! from `sub_4AE070`), sorts the file list with `std::sort`, parses every file into ONE shared
//! namespace, and resolves cross-file references in a separate pass afterwards. Nothing is re-read
//! per level or on "new game". That is [`runtime`], task A5 — deliberately a task of its own,
//! because three green merges once produced a silent loading screen for exactly the reason that the
//! wiring lay BETWEEN the tasks. ⭐ Read [`runtime`]'s own doc before touching the load order: a
//! condition that is already true when the graph is built never fires, so the scripts have to be
//! parsed BEFORE the game announces a level, and no automatic check can see it if they are not.

pub mod act;
pub mod act_cam;
pub mod act_campaign;
pub mod act_entity;
pub mod act_move;
pub mod act_say;
pub mod act_shoot;
pub mod act_world;
pub mod ast;
pub mod cond;
pub mod counter;
pub mod death_place;
pub mod journal;
pub mod lex;
pub mod parse;
pub mod quest;
pub mod registry;
pub mod report;
pub mod runtime;
pub mod saves;
pub mod sched;
pub mod signal;
pub mod task;
pub mod world;

pub use ast::{Decl, DeclKind, Script};
pub use parse::{parse, parse_str};
