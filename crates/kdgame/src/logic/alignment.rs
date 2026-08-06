//! M7.5: factions -- `Scripts/Logic/alignment.txt` and the "is this one my enemy?" question.
//!
//! # Two files that look alike and are not
//!
//! `alignment.txt` (14 rows: `subteam`, `enemies`, `friends`, `name`, `description`) is the COMBAT
//! graph. Its `subteam` keys are the same ones `Scripts/Spawn/ai.txt` puts in its own `subteam`
//! column, which is how a spawned body joins a faction ([`super::ai_table`]).
//!
//! `forces.txt` (13 rows: `sys_name`, `name`, `type`, `description`) is NOT this table under
//! another name -- it is the in-game journal's own faction handbook (`JournalDetail::ForceInfo`,
//! read by `sub_518FB0`). Measured: only `syndicate`, `army`, `trade_coalition`, `player` and
//! `new_order` spell the same in both; `police`/`htpd`, `s_service`/`securityservice`,
//! `crusader`/`crusaders`, `mercenaries`/`freehunters` are different strings. Nothing here reads
//! it.
//!
//! # What the engine builds, and what it asks
//!
//! `sub_576C80` (RTTI type `EnemyDetector`) reads `alignment.<subteam>.name/.enemies/.friends`,
//! splits the two list columns on spaces, treats the literal `none` as an empty list, and keeps
//! enemies and friends in two separate containers.
//!
//! `sub_5767A0` is the question: it resolves both entities to their subteam nodes and answers true
//! only when the second appears in the FIRST's own enemies list. So **a differing `human_type`
//! (`player`/`enemy`/`civilian`) is necessary but not sufficient** -- hostility is decided by this
//! graph, not by the side code.
//!
//! ⚠️ The `friends` column is parsed by the original and then read by nothing recon could find. It
//! is carried here for the same reason: so the data is not silently dropped.
//!
//! # The relation codes
//!
//! `GameLogicDetail::PrintForceRelationChange` (`sub_510CB0`) names them, and it is the only place
//! in the binary that does: `0` neutral, `1` enemy, `2` friend. That function only logs -- what
//! changes a relation at runtime is unresolved (`PoL::AlignmentAct` is a lead, not a fact).
