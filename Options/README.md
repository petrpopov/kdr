# Options — reconstruction of Options.exe

`Options.exe` is the small GUI config tool shipped with «Код Доступа: Рай» / Paradise
Cracked Remaster: a tabbed dialog (Video/Game/Input/Mod) that reads/writes `system.cfg`
and launches the game. It was the first real target of this project's reconstruction
effort and is the working example of the RE methodology described in the repo-root
`CLAUDE.md` and `docs/`.

## Layout

- **[`faithful/`](faithful/README.md)** — Track A: the faithful, Windows-only
  reconstruction. Builds and runs today (mingw cross-compile + wine/Parallels). This is
  where active work happens.
- **`portable/`** — Track B: reserved for the eventual cross-platform port, derived from
  `faithful/` as the reference. **Not implemented yet** — see
  [`portable/README.md`](portable/README.md).
- **`recon/`** — raw reverse-engineering artifacts: IDA/idalib decompilation output
  (`decomp/`, `logic/`, `port/`), extracted resources (`resources/` — dialogs, strings,
  icons), and recon summaries (`functions.txt`, `imports.txt`, `strings.txt`). This is
  the evidence trail the `faithful/` reconstruction was built from, kept for reference
  and for any future re-derivation.

## Where to go next

- Building/running/testing the faithful Windows exe: [`faithful/README.md`](faithful/README.md).
- Design rationale for the restructure and the two-track (faithful/portable) model:
  [`../docs/superpowers/specs/2026-07-21-options-faithful-restructure-and-oracle-testing-design.md`](../docs/superpowers/specs/2026-07-21-options-faithful-restructure-and-oracle-testing-design.md).
- General RE/build/debug methodology: [`../docs/01-reconstruction-flow.md`](../docs/01-reconstruction-flow.md),
  [`../docs/02-run-and-debug.md`](../docs/02-run-and-debug.md), [`../docs/03-build.md`](../docs/03-build.md).
