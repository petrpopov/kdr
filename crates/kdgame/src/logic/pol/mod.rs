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
//! | [`sched`] | the queue of top-level acts; only its head runs | `sub_5C27D0`, singleton `dword_7112C0` |
//!
//! Everything else the milestone needs — the registry and deferred name resolution, the
//! subscription graph, the quest state machine, the act scheduler and the wiring into `Shell` —
//! is a separate task and will arrive as separate submodules here.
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
//! per level or on "new game". That loading is not this module's job yet — it is task A5 of the
//! plan, and it is deliberately a task of its own, because three green merges once produced a
//! silent loading screen for exactly the reason that the wiring lay BETWEEN the tasks.

pub mod act;
pub mod ast;
pub mod cond;
pub mod counter;
pub mod lex;
pub mod parse;
pub mod registry;
pub mod sched;
pub mod signal;

pub use ast::{Decl, DeclKind, Script};
pub use parse::{parse, parse_str};
