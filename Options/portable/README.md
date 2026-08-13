# Options — Track B (portable)

The cross-platform version of Options, derived from `../faithful/` as the reference. **Language
decided: Rust** (owner directive, 2026-08-13 — "rewrite Options in Rust so no C++ remains in the
project"). This directory itself stays empty; the Rust code lives in the workspace crate
`crates/options` (a sibling of every other ported engine module), not nested under `Options/`.

## Status

- **Core — DONE.** `crates/options` ports `../faithful/src/core/{config,mod_scan,video_modes}`
  1:1: the 34-key `system.cfg` store ([`Config`]), the CP1251 `Mods/*/info.txt` scanner, and the
  video-mode dedupe/sort. All four native test suites
  (`oracle_replay_test.cpp`/`config_reference_test.cpp`/`config_roundtrip_test.cpp`/`mod_scan_test.cpp`)
  are ported too, replaying the SAME captured goldens at `../faithful/tests/golden/Options/` —
  see `crates/options/tests/`. One deliberate divergence from the C++ reconstruction: `load()`
  now DROPS keys it doesn't recognise (matching the disassembled original) instead of keeping
  them as strings — see `Config::load`'s doc comment and
  `docs/audit/recon-options-exe-keys.md` §5.
- **Dialog UI — not started.** The win32 layer (`../faithful/src/win32/`: main dialog, tabs,
  WinAPI device/mode enumeration) has no Rust port yet. `../faithful/` stays the reference
  implementation and its C++ is **not removed** until the dialog also lands in Rust.

See `../../docs/superpowers/specs/2026-07-21-options-faithful-restructure-and-oracle-testing-design.md`
(sections 2 and 9) for the original two-track model this status supersedes.
