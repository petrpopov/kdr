//! M7.2: `Scripts/Spawn/ai.txt` -- which behaviour a spawned body gets, and which subteam it
//! fights in.
//!
//! The join is already established (recon, 2026-08-06): the spawn table's own `label` column is the
//! key into this table. Measured on the shipped corpus: of the 52 distinct `label` values across all
//! `Scripts/Spawn/*.txt`, **51 are present here**; the single miss is the literal string `label`, a
//! header line re-pasted inside a data file.
//!
//! # Two node factories, two different string rules
//!
//! `sub_552FF0` and `sub_5526E0` turn the `type` string into an `AINode`. For enemies the comparison
//! is EXACT. For civilians the string is **tokenized**, so `randomNPC(4)` and `bus(train01)` are a
//! name plus an argument. An unknown string creates no node **silently** -- nothing reaches
//! `spawnerr.log`. The engine also knows a seventh type, `seeker_<name>`, that no shipped KDR row
//! uses.
//!
//! This module only READS the table and classifies the strings; it builds no nodes and decides no
//! behaviour. The behaviour tree itself is the next task.
