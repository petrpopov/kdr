# KDRPort — для разработчика

> Описание порта для игроков — в [README](../README.md); справка по настройкам — [docs/wiki](wiki/README.md). Пути ниже — от корня репозитория.

## KDR — cross-platform Rust port of the «Код Доступа: Рай» (ВЗ:ПИ 1.64) engine

A complete, modern, **cross-platform reimplementation** of the stock engine (à la
DevilutionX) — verified against the original by a differential oracle, **not** an
ABI-compatible drop-in. Architecture spec:
`docs/archive/superpowers/specs/2026-07-22-full-port-rust-architecture-and-mll_fs.md`
(in `docs/archive.tar.xz`). Module playbook and rules: [`docs/00-canonical-module-flow.md`](00-canonical-module-flow.md);
work queue: [`notebook-todo.md`](../notebook-todo.md); test layers: [`crates/kdgame/tests/README.md`](../crates/kdgame/tests/README.md).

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
  game/               # final binary: links every module crate into one exe (`kdrport`)
docs/  tools/         # 00-canonical-module-flow.md (playbook+правила); остальное в docs/archive/ и docs/archive.tar.xz
```

### Build & test — everything at once, or one submodule
```bash
cargo build                 # build ALL crates (whole project, from this dir)
cargo test                  # test ALL crates
cargo run -p kdr-game --bin kdrport --release   # the game (KDR_GAME_DIR=<game folder>)

cargo build -p mll_fs       # build just one submodule
cargo test  -p mll_fs       # test just one submodule
cargo fmt && cargo clippy -- -D warnings
```
Requires the Rust toolchain (`rustup`). Pure-Rust dependencies; the logic crates are
pure **safe** Rust and build/test natively on macOS/Linux/Windows — no VM, no C toolchain.

## KDRPort: game folder and release packages

The port is called **KDRPort** (binaries `kdrport` and `kdrport-options`, folders `kdrport_config/`, `kdrport_update/`, `kdrport_logs/`, `.kdrport_cache/` in the game folder; saves stay in the shared `saves/`). The game data is not shipped: the port looks for an installed game (`kdgame.exe` + `Data/`) in this order — the path remembered in `game_dir.txt` (macOS `~/Library/Application Support/KDRPort/`, Windows `%APPDATA%\KDRPort\`, Linux `~/.config/kdrport/`), `KDR_GAME_DIR`, the program folder (on macOS also the folder holding the `.app`), the current folder — and otherwise shows a folder-picker window. Logic: `crates/options/src/game_dir.rs`, window: `crates/gamepick`. Old folder names (`kdr_config`, `kdr_update`, `logs`) are renamed at start.

Release packages (`ci/package.sh windows|linux|macos <tag> <bin dir>`): `KDRPort-<tag>-windows-x86_64.zip`, `KDRPort-<tag>-linux-x86_64.tar.gz`, `KDRPort-<tag>-macos.dmg` (`KDRPort.app` + `KDRPort Options.app`, `tools/make_macos_app.sh`).

## Logs (beta testing)

Every run of `kdrport` writes its own log: `<game dir>/kdrport_logs/kdr_YYYY-MM-DD_HH-MM-SS.log` (local time; the last 20 are kept). The header names the port version, OS, game/config paths and arguments; the GPU adapter line follows at window start; a crash shows up as a final `process finished: killed by signal …` line. **If something breaks, send the whole `kdrport_logs/` folder.** Turn it off with the `-nolog` flag or with *Diagnostics → Write a launch log* in `kdrport-options` (`port.log.enabled "0"` in `kdrport_config/system.cfg`). Mechanism: `kdrport` starts itself as a child process and copies its stdout/stderr into the file and the console (`crates/kdgame/src/core/logging.rs`).

## Status
All engine DLL modules (`mll_fs`, `mll_core`, `storage`, `muffle`, `vis`, `vis_mesh`) and the
executables (`kdgame` → `kdrport`, `Options` → `kdrport-options`, `StartUp` → `startup`) are ported
and wired. What is open and what waits for a live check: [`notebook-todo.md`](../notebook-todo.md).

## Method
Per module: idalib recon → reimplement faithfully in Rust → verify by oracle (byte-exact
where ground truth exists; direct-call to the original DLL for behavioral edges). The
**port ledger** in each crate maps every original mangled export → our Rust symbol →
oracle → status, which doubles as the Rosetta Stone for porting `kdgame.exe` later.

## Снимки экрана для README и проверки вида

Картинки в `docs/images/` сняты с порта, без правки руками:

- **Живое окно игры** — переменная `KDR_FRAME_SHOTS=<папка>`: каждые `KDR_FRAME_SHOTS_EVERY` секунд (по умолчанию 5) кадр, уходящий на экран, пишется в `<папка>/frame_NNN.png` (меню, загрузка, уровень с интерфейсом — как видит игрок). Работает и при заблокированном экране, когда системный снимок окна недоступен. Код: `crates/skin_ui/src/frame_shots.rs`.
  ```bash
  KDR_FRAME_SHOTS=/tmp/shots KDR_FRAME_SHOTS_EVERY=3 KDR_GAME_DIR=... \
      cargo run -p kdr-game --bin kdrport --release -- -nointro -nofilms -windowed
  ```
- **Сценарии без окна** — команда `screenshot <файл.png>` прогонщика `kdr-harness` (кадр 1280×720), см. `crates/harness/README.md`. Так сняты уровень, торговля и сцена на `h_house`.
- **Окно настроек** — `kdrport-options --tab <вкладка> --screenshot <файл.png>`.

Перед запуском на настоящей папке игры сохраните `kdr_config/` и `kdrport_config/`: запуск переносит старые папки на новые имена и может записать размер окна. Удобнее собрать «теневую» папку из символических ссылок на содержимое игры со своей `kdrport_config/system.cfg`.

