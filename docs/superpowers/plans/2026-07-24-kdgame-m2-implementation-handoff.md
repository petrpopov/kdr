# `kdgame.exe` Milestone 2 — Implementation Handoff

**Purpose:** start the next session directly at implementation without repeating roadmap recovery,
Claude transcript analysis, or product-scope questions.

## 1. Objective

Execute:

`docs/superpowers/plans/2026-07-24-kdgame-level-renderer-milestone.md`

The end state is:

- New Game reads the real `Scripts/startlevel.txt`;
- `-level <name>` opens any of the 32 KDR maps;
- the existing native window displays static `.mllev` geometry through wgpu;
- every surface has one base TGA texture plus static `tcMod scale`;
- a free camera can inspect the map;
- all 32 maps pass a headless load/render-data corpus gate;
- M1 boot, films, and menu do not regress.

Do not start by redesigning the milestone. Its user-facing and architectural forks were already
resolved and approved.

## 2. Required read order

1. Repository `AGENTS.md`.
2. `HANDOFF.md`.
3. `docs/current.md`.
4. `docs/00-canonical-module-flow.md`.
5. `docs/superpowers/specs/2026-07-24-kdgame-master-roadmap-design.md`.
6. `docs/superpowers/specs/2026-07-24-kdgame-level-renderer-milestone-design.md`.
7. `docs/superpowers/plans/2026-07-24-kdgame-level-renderer-milestone.md`.
8. This handoff.
9. Engram: `mem_context(project="kdr")`.

The original roadmap discussion is in:

`/Users/petrpopov/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/45b90646-397c-4682-8bf5-14b622a929ef.jsonl`

The supplied session:

`/Users/petrpopov/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/57521f8f-5324-4b12-8ab7-c4d4c4a0bf81.jsonl`

is the M1 execution session. There is no reason to reread either transcript unless a roadmap
provenance dispute arises; their relevant conclusions are now durable in the specs.

## 3. Current repository state to protect

At handoff creation time the primary checkout was:

```text
main...origin/main
 M HANDOFF.md
 M docs/current.md
?? AGENTS.md
```

Rules:

- `HANDOFF.md` and `docs/current.md` contain intentional M1 status/launch-command changes from the
  previous session. Preserve their diff and carry it into the feature branch.
- `AGENTS.md` is user/local context. Do not add, delete, move, or overwrite it.
- Create/switch to branch `codex/kdgame-m2-level-renderer` in the current checkout.
- The user explicitly rejected a worktree for this milestone.
- Do not implement M2 while still on `main`: first switch this same checkout to the feature branch,
  carrying the intentional tracked diff with it.

## 4. Approved decisions — do not reopen

### Application/renderer

- One window, event loop, wgpu surface, device, and queue for menu and game.
- Extend the existing `skin_ui` scene host; do not launch a second 3D host.
- Use modern native wgpu rendering.
- Do not reconstruct the original CPU `VShader/VRegion/VirtualTexture` rasterizer.

### Resolution policy

- 3D fills the physical viewport.
- Vertical FOV remains stable across aspect ratios.
- Legacy Canvas screens stay logical 800×600 and are aspect-preserving/letterboxed.
- Window is resizable; `-fs` uses native borderless fullscreen.
- Future HUD will use anchors; it is not part of M2.

### Level corpus and activation

- Support all 32 KDR `.mllev` maps.
- `h_house` is the main visual gate, not a special-case loader.
- Parse and structurally validate every outer level section.
- Activate/render only static mesh geometry.
- Objects, floors gameplay, effects, lights, and sounds remain inactive.

### Material scope

- One base texture per material.
- Include only static `tcMod scale`.
- Skip `$lightmap` and `tcGen reflection` when selecting the base.
- Render opaque, two-sided, depth-tested, and unlit.
- Missing material/texture uses a diagnostic magenta/black checkerboard instead of aborting the
  whole level.
- Asset roots use first-wins priority:
  `kdr_scripts → kdr_maps → kdr_textures → kdr_pictures → kdr_sounds_new → kdr_sounds → datavz → game root`.

### Camera

- Free developer camera, not the faithful tactical camera.
- Bounds-framed start, WASD, Q/E, mouse-look, wheel speed, R reset, Escape to MainMenu.

## 5. Grounded technical facts

- Original binary:
  `/Volumes/T7/Games/ParadiseCrackedRemaster/kdgame.exe`
- Real game root:
  `/Volumes/T7/Games/ParadiseCrackedRemaster`
- Maps:
  `Data_unpacked/kdr_maps/Maps/*.mllev`
- Per-level shaders:
  `Data_unpacked/kdr_textures/Shaders/<level>.shader`
- Start level:
  `Data_unpacked/kdr_scripts/Scripts/startlevel.txt` → `h_house`
- `sub_41EF70`: original staged level-load orchestrator.
- `sub_421F30`: level shader/environment lookup.
- `sub_4B12D0`: camera configuration.
- Progress stages:
  `ld_loadlevel`, `ld_loadlevelgeom`, `ld_loadlevelpass`, `ld_loadlevelobj`,
  `ld_loadlevellght`, `ld_loadleveleff`, `ld_loadlevelsound`, `ld_loadlevelend`.
- Existing `Storage`/`vis` readers already round-trip typed `MASCEV04` repositories.
- Existing `vis_mesh::RawPiece` retains Position3/Index16 but drops Normal3/TexCoord2.
- Existing `skin_ui::Scene` returns only a CPU `Canvas`; `SceneDriver` already owns the wgpu
  surface used to present it.
- Existing `skin_ui::tga` returns an ARGB Canvas and lacks type-10 RLE decoding; M2 extends it and
  converts ARGB to explicit RGBA bytes before GPU upload.
- `GameScene::load` is CPU-only; wgpu resources are created lazily from the first `GpuFrame`.

The first implementation task is recon of the remaining outer `.mllev` section framing. Do not
replace that task with heuristic tag searching.

## 6. Exact first actions

Use `superpowers:subagent-driven-development` when that workflow is available; otherwise use
`superpowers:executing-plans`. In both cases use `superpowers:test-driven-development` and
`superpowers:verification-before-completion`. Do not use `superpowers:using-git-worktrees` for
this milestone because the user explicitly chose the simpler current-checkout workflow.

In the primary checkout:

```bash
cd /Users/petrpopov/Developer/projects/main/kdr
git status --short --branch
git diff -- HANDOFF.md docs/current.md
git diff -- HANDOFF.md docs/current.md > /tmp/kdr-pre-m2-status-docs.patch
```

Then create the feature branch in the same checkout:

```bash
git switch -c codex/kdgame-m2-level-renderer
```

The tracked dirty documents remain in place. The `/tmp` patch is a recovery copy only.

Baseline:

```bash
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
```

If baseline passes, begin **Task 1** of the plan. If it fails, use
`superpowers:systematic-debugging` and distinguish a pre-existing failure from a branch/setup
error before changing code.

## 7. Execution discipline

- Follow plan task order; the outer document format is upstream of every renderer task.
- Use red → green → regression-test → commit for every code task.
- Make the checkpoint commits named in the plan.
- Keep `vis_mesh` renderer-neutral; no wgpu dependency there.
- Keep the shader AST structurally broad but runtime semantics deliberately narrow.
- Never hide missing assets: deduplicate and print diagnostics.
- A skipped real-data/GPU test must say exactly why it was skipped.
- Do not call the milestone complete without fresh full-workspace verification and a native
  `h_house` run.
- If the active harness exposes the Superpowers subagent workflow, use
  `superpowers:subagent-driven-development` with its per-task reviews. Otherwise execute batches
  through `superpowers:executing-plans`.

## 8. Explicit deferred inventory

The following work is required but outside the current implementation plan:

### M2.1

- `$lightmap`;
- lightmap data and base×light multiplication;
- lighting-oriented comparison with the original.

### M2.2

- transparency and alpha;
- blend/alpha/depth state;
- material culling and z-bias;
- trans/nonsolid surface parameters.

### M2.3

- reflection and `tcGen reflection`;
- multipass materials;
- clampmap and stage ordering.
- environment/sky shader rendering.

### M2.4

- animated UV transforms;
- waves, `rgbGen`, `alphaGen`;
- glow/emissive and the remaining shipped shader language.

### M2.5

- mipmaps/filtering policy;
- batching/culling/resource optimization;
- stable visual/pixel fidelity gate.

### M3–M9

- M3: `.SKIN`/`.SKEL`, SKN2 converter, heroes, entities, animation, level object activation.
- M4: `.act` VM, quests, triggers, actions, entry/exit transitions.
- M5: `.grid`, tactical floors/hex, faithful camera, turns, movement, pathfinding.
- M6: shooting/raycast, weapons, damage, combat, equipment, inventory.
- M7: AI, spawners, mission phases, dynamic world effects/lights.
- M8: save/load and `-load`, HUD, pause/game menu, world audio, remaining screens/cinematics.
- M9: full campaign fidelity, optimization, compatibility, packaging.

If any deferred item appears necessary merely to display base-textured static geometry, stop and
ask the user before widening scope.

## 9. Completion evidence required

```bash
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
KDR_MAPS=/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps \
cargo test -p kdgame --test level_corpus -- --nocapture

KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
cargo test -p kdgame --test shader_corpus -- --nocapture

KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings

KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
cargo run -p kdr-game --bin kdr -- \
  -nointro -nofilms -windowed -level h_house
```

Required recorded result:

- 32 maps parsed and converted to render data;
- zero shader structural parse errors;
- visible real `h_house` geometry and base textures;
- camera and resize controls verified;
- Escape returns to MainMenu;
- M1 regression tests pass;
- original Frida level-stage trace and port trace have the same relative stage order;
- workspace tests/fmt/clippy exit 0;
- `KNOWN_DIVERGENCES.md`, `HANDOFF.md`, and `docs/current.md` updated.

## 10. Copy-paste kickoff prompt

> Прочитай `AGENTS.md`, `HANDOFF.md`, `docs/current.md`,
> `docs/00-canonical-module-flow.md`,
> `docs/superpowers/specs/2026-07-24-kdgame-master-roadmap-design.md`,
> `docs/superpowers/specs/2026-07-24-kdgame-level-renderer-milestone-design.md`,
> `docs/superpowers/plans/2026-07-24-kdgame-level-renderer-milestone.md` и
> `docs/superpowers/plans/2026-07-24-kdgame-m2-implementation-handoff.md`. Восстанови Engram
> context проекта `kdr`. Начни исполнение M2 через `superpowers:subagent-driven-development`
> (если workflow доступен), иначе через `superpowers:executing-plans`, обязательно с TDD. Создай
> ветку `codex/kdgame-m2-level-renderer` в текущем checkout без worktree; сохрани текущие изменения
> `HANDOFF.md`/`docs/current.md`; не
> добавляй незатреканный `AGENTS.md`. Следуй задачам плана и checkpoint-коммитам. Не расширяй scope
> в lightmaps, полный shader DSL, entities, ACT, grid, combat, AI или save/load. На новой
> архитектурной развилке остановись и спроси пользователя. Конечный gate: 32 карты проходят
> headless load/build, `h_house` отображается с базовыми текстурами и свободной камерой, M1 не
> регрессировал, workspace tests/fmt/clippy проходят.
