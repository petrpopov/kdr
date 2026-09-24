# `kdgame.exe` Cross-Platform Reimplementation — Master Roadmap

**Status:** reconstructed and approved on 2026-07-24
**Current position:** Milestone 1 complete; Milestone 2 is the next implementation target.

## 1. Provenance

This roadmap was discussed in Claude Code but was never written as a durable project document.
The relevant local transcripts are:

- `~/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/45b90646-397c-4682-8bf5-14b622a929ef.jsonl`
  — kickoff discussion that established the walking-skeleton milestone sequence.
- `~/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/57521f8f-5324-4b12-8ab7-c4d4c4a0bf81.jsonl`
  — execution of Milestone 1, not the source of the master roadmap.

The transcript did not assign stable numbers to every post-M1 step. The numbering below is the
decision-complete consolidation of the ordered capabilities that were agreed there:

> level display → camera/navigation → entities/animation → `.act` VM → tactical movement and
> pathfinding → combat/inventory → AI → save/load and remaining UI → campaign fidelity.

## 2. Delivery model

`kdgame.exe` contains roughly 10,000 functions and the complete game host. It is not implementable
as one monolithic module plan. Work proceeds as a **runnable walking skeleton**:

1. Each milestone has its own just-in-time recon.
2. Each milestone gets a design spec and a `superpowers:writing-plans` implementation plan.
3. Tests are written before production code.
4. Verification compares observable data and behavior, not binary layout.
5. The native `kdr` application remains launchable at every merge.
6. Deferred behavior is recorded with a named destination instead of being silently dropped.

The canonical workflow remains `docs/00-canonical-module-flow.md`. For executable behavior the
live capture transport is Frida; direct calls remain the preferred transport for original DLLs.

## 3. Milestones

### M1 — Boot, films, and MainMenu — COMPLETE

Delivered:

- native `kdr` binary;
- single-instance guard and `system.cfg` read path;
- faithful intro sequence and native launch flags;
- offline-transcoded Bink playback;
- data-driven 800×600 MainMenu and screen stack;
- one winit/wgpu window and a swappable Canvas scene driver.

The runnable boundary ends at New Game/`-level`, where gameplay was intentionally stubbed.

### M2 — Static level loading and rendering — NEXT

Deliver a visible first world frame while keeping the scope below gameplay:

- parse all 32 shipped KDR `.mllev` maps;
- structurally traverse every level section;
- preserve renderer channels currently dropped by `vis_mesh`;
- select and draw one base texture per material;
- support static `tcMod scale`;
- render through a modern native-resolution wgpu pipeline;
- provide a free debug camera for inspecting the full map;
- route New Game and `-level <name>` into the level scene.

M2 deliberately produces a bright, unlit, mostly opaque view. It is a proof that the complete
path `real data → typed geometry → material → texture → GPU → navigable frame` works.

### M2 renderer follow-ups — separate plans after the M2 gate

These are required renderer work, but are **not** part of the base-texture M2 plan:

#### M2.1 — Lightmaps

- `$lightmap` stage;
- level lightmap data;
- multiplication with the base texture;
- brightness/shadow comparison with the original.

#### M2.2 — Material render state

- alpha and transparency;
- `blendFunc`, `alphaFunc`;
- `depthWrite`, `depthFunc`, `zBias`;
- `cull`;
- material flags such as `surfaceParam trans/nonsolid`.

#### M2.3 — Reflection and multipass

- `tcGen reflection`;
- reflection maps;
- multiple texture stages;
- `clampmap`;
- faithful stage order.
- environment/sky material loading and rendering.

#### M2.4 — Animated shader language

- `tcMod scroll/rotate/turb`;
- `rgbGen`, `alphaGen`, waves;
- emissive/glow and animated stages;
- the remainder of the shader constructs actually present in the shipped corpus.

#### M2.5 — Renderer fidelity and performance

- mipmaps and filtering policy;
- material/texture/pipeline caches;
- batching and visibility culling;
- stable offscreen capture;
- pixel-level comparison after the material model is sufficiently complete.

### M3 — Entities, heroes, and animation

- finish recon of the `SKN2` family;
- implement `.SKIN`/`.SKEL` parsing and conversion to the ported `MASCEV04` model;
- activate level object/entity records;
- place heroes, NPCs, items, vehicles, and props;
- connect `MeshState`, skeletons, and animation playback;
- keep entity rendering independent from quest logic.

### M4 — `.act` VM, quests, and level transitions

- grammar and typed AST for all 53 shipped `.act` scripts;
- counters, events, conditions, actions, triggers, and script contexts;
- quest state and spawn/action hooks;
- entry/exit triggers and level transitions;
- differential event/action traces against the original.

### M5 — Tactical loop, camera, and movement

- parse `.grid` and the gameplay floor/hex representation;
- faithful tactical camera and input modes;
- turn lifecycle;
- selection and path preview;
- movement, occupancy, and pathfinding;
- terrain/floor restrictions and transitions.

The M2 free camera remains a developer tool and is not the tactical camera implementation.

### M6 — Combat, equipment, and inventory

- shooting modes and line-of-fire;
- ray/OBB/triangle queries and hit resolution;
- weapons, ammo, damage, health, and death;
- inventory, equipment, items, and interaction;
- combat UI integration.

The historical close-range aiming bug is investigated only if it reproduces on the current data
and blocks behavioral parity.

### M7 — AI and world runtime

- AI strategies and decision loops;
- spawners and encounter composition;
- mission phases and scripted enemy swaps;
- runtime world effects and dynamic lights;
- NPC/vehicle behaviors required by campaign scripts.

### M8 — Persistence, full UI, audio, and media integration

- save/load and `-load`;
- in-game HUD, pause/game menu, console, and remaining screens;
- spatial/world audio and level sound emitters;
- mid-game cinematics;
- options needed by the complete game rather than the M1 shell.

### M9 — Campaign fidelity and release readiness

- complete campaign traversal;
- quest/save compatibility testing;
- performance and memory work;
- controller/accessibility improvements that do not change game rules;
- native Mac, Linux, and Windows packaging;
- documented remaining behavioral divergences.

## 4. Cross-cutting architecture decisions

- **Functional reimplementation, not binary matching.**
- **Modern renderer:** wgpu replaces the original CPU `VShader/VRegion/VirtualTexture` rasterizer.
  Reconstructing that rasterizer is a permanent non-goal unless later evidence makes it necessary
  for an observable behavior.
- **One host:** menu and gameplay share one window, event loop, surface, device, and queue.
- **Modern resolutions:** 3D fills the physical viewport; legacy 800×600 screens are scaled without
  distortion; future HUD uses anchors rather than stretching.
- **Real shipped data is the acceptance fixture.**
- **No speculative full-engine abstractions:** formats and subsystems are implemented just in time
  for the next runnable slice.

## 5. Milestone completion gate

A milestone is complete only when:

- its scoped real-data path runs end to end;
- hermetic tests and real-data corpus tests pass;
- the oracle/known-divergence ledger is current;
- `cargo test --workspace`, `cargo fmt --check`, and
  `cargo clippy --workspace --all-targets -- -D warnings` pass;
- a native runnable smoke test is recorded;
- `HANDOFF.md` and `docs/current.md` name the next milestone and its first command.
