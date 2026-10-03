# KDR — cross-platform Rust port of the «Код Доступа: Рай» (ВЗ:ПИ 1.64) engine

A complete, modern, **cross-platform reimplementation** of the stock engine (à la
DevilutionX) — verified against the original by a differential oracle, **not** an
ABI-compatible drop-in. Architecture spec:
`docs/archive/superpowers/specs/2026-07-22-full-port-rust-architecture-and-mll_fs.md`.

## Umbrella project = one cargo workspace (like a Maven parent pom)

This repo is a single **cargo workspace**. The root `Cargo.toml` (`[workspace]`) is the
"parent pom": it lists members, shares metadata (`[workspace.package]`) and dependency
versions (`[workspace.dependencies]`). Each engine module is a **child crate** under
`crates/<module>/` with its own `Cargo.toml` (child pom), sources, tests, and oracle.

```
Cargo.toml            # workspace / parent pom
crates/
  mll_fs/             # engine module: VFS / .pak reader   (child pom)
  mll_core/  storage/  mutual/  muffle/  vis/  vis_mesh/   # (added as ported)
  game/               # final binary: links every module crate into one exe (`kdr`)
docs/  tools/         # 00-canonical-module-flow.md (playbook+правила); остальное в docs/archive/
```

### Build & test — everything at once, or one submodule
```bash
cargo build                 # build ALL crates (whole project, from this dir)
cargo test                  # test ALL crates
cargo run -p kdr-game       # run the final aggregated binary (stub for now)

cargo build -p mll_fs       # build just one submodule
cargo test  -p mll_fs       # test just one submodule
cargo fmt && cargo clippy -- -D warnings
```
Requires the Rust toolchain (`rustup`). Pure-Rust dependencies; the logic crates are
pure **safe** Rust and build/test natively on macOS/Linux/Windows — no VM, no C toolchain.

## Status
- **`mll_fs`** — engine VFS / `.pak` reader. Read path + `fs_path` + `mask` ported and
  oracle-green (byte-exact vs `Data_unpacked/`). Full-class coverage in progress. See
  `crates/mll_fs/README.md` and its `oracle/portmap.json` (the port ledger / completeness
  checklist).
- Other engine modules + the `game` binary: forthcoming (bottom-up order).

## Method
Per module: idalib recon → reimplement faithfully in Rust → verify by oracle (byte-exact
where ground truth exists; direct-call to the original DLL for behavioral edges). The
**port ledger** in each crate maps every original mangled export → our Rust symbol →
oracle → status, which doubles as the Rosetta Stone for porting `kdgame.exe` later.
