# NEXT SESSION — execute kdgame M2.1 (lightmaps). No planning needed.

> Historical session notes. The original plan is stored in [archive.tar.xz](../../archive.tar.xz) as `archive/superpowers/plans/2026-07-28-kdgame-m2.1-lightmaps.md`.

**You are on branch `feat/kdgame-m2.1-lightmaps` (cut from `main` @ M2 merge `eef32c7`).** Everything
below is decided. Do NOT re-plan or re-recon — just execute.

## Paste this as the first message next session
> Continue the kdgame port on branch `feat/kdgame-m2.1-lightmaps`. Recon + plan are done (do NOT re-plan
> or re-recon). Execute `docs/superpowers/plans/2026-07-28-kdgame-m2.1-lightmaps.md` with
> `superpowers:executing-plans`, starting at Chunk 1 Task 1 Step 1 (the per-shape TexCoord2 decision
> gate). The game is at $KDR_GAME_DIR.

## What is already true
- **M2 (base-texture static level) is DONE, verified, merged & pushed to `main`** (`93978f9..eef32c7`).
  32-map corpus, shader corpus, offscreen GPU render, byte-exact engine oracles — all green.
- **M2.1 recon is DONE.** Load-bearing facts decompiled and preserved in `crates/kdgame/recon/raw/`:
  `sub_41E040.c` (atlas loader), `sub_4B2E00.c` (VShader compile), `sub_418890.c` (geometry consumer),
  `sub_40EF70.c` (44-byte vertex reader). Summary in memory `kdr-lightmap-format`.

## The three grounded facts you build on
1. **Atlas:** each `.mllev` embeds ONE `1024×1024×24bpp RGB` lightmap at `root/general/lightmap/dat`
   (16-byte header `u32 w,h,bpp,size` + `w·h·3` RGB). M2 records-but-skips it. Gated by
   `system.video.lightmaps` (default 1).
2. **Lightmap UVs are a per-vertex SECOND UV set (UV1)** — NOT generated/planar/tcGen. The engine's
   `general/basis` render vertex is 44 bytes: `pos[12]+normal[12]+color[4]+UV0[8]+UV1[8]`.
3. **Blend = `base × light × 2`** (base stage `ONE ZERO`, lightmap stage `DST_COLOR SRC_COLOR`).

## Execute this, in order
**Plan: `docs/superpowers/plans/2026-07-28-kdgame-m2.1-lightmaps.md` — follow Chunk 1 → 4 (TDD,
checkbox tracking).**

**START HERE — Chunk 1, Task 1, Step 1 (the one decision gate):** with the drive mounted, empirically
count `[Vis.Channel<TexCoord2>]` channels **per `[Vis.Shape]`** across all 32 shipped maps (the recon
only compared totals). Then branch:
- If any shape owns TWO `TexCoord2` → that second set is the lightmap UV → plumb through `vis_mesh`
  (`mesh.rs:~222` currently lets a 2nd same-type channel overwrite — keep both) → `RenderPiece.lightmap_uv`.
- If every shape has exactly ONE `TexCoord2` → the lightmap UV lives only in the 44-byte `general/basis`
  stream the port does not yet read → **STOP and present the two smallest-boundary options to the user**
  (add a `general/basis` reader vs. accept no lightmap UV). Do not code around it.

Then Chunk 2 (decode atlas → RGBA in `document.rs`), Chunk 3 (GPU: 2nd texture + `@location(2) lm_uv` +
WGSL `base.rgb * lm.rgb * 2.0`, base-only fallback when config off / no atlas / no lm_uv — mirror M2's
zero-fill hardening), Chunk 4 (32-map corpus + native visual gate + docs + finish-branch → merge to main).

## Guardrails (unchanged from M2)
Base × lightmap × 2 ONLY. No alpha/blend beyond it, no reflection/multipass/animated UV/rgbGen, no
dynamic lights, no sky, no entity animation, no `.grid` collision. If the lightmap path seems to need
one, stop and ask.

## Verify commands (drive mounted)
```bash
export PATH="$HOME/.cargo/bin:$PATH"
export KDR_GAME_DIR=<папка игры>
export KDR_MAPS=$KDR_GAME_DIR/Data_unpacked/kdr_maps/Maps
cargo test --workspace && cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings
cargo run -p kdr-game --bin kdrport -- -nointro -nofilms -windowed -level h_house   # visual gate
```
Next milestone after M2.1 = **M2.2** (alpha/blend/depth/cull/z-bias/`trans`/`nonsolid`).
