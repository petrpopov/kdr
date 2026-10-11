# M2 non-proprietary reference evidence

This directory intentionally contains **no game binary, map bytes, textures, or screenshots**.
The absolute `/tmp` artifact paths below are local run evidence only and are not repository inputs.

## Original stage capture

`capture_level.js` is ready for Frida and reads all hook RVAs/signatures from
`../map/LevelLoad.json`. The original Wine attempt on 2026-07-25 did not yield a trace:

```text
cd /Volumes/T7/Games/ParadiseCrackedRemaster
/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine \
  kdgame.exe -nointro -nofilms -windowed -level h_house
# exit 5; /tmp/kdr-task11-original-wine.log
# isolated /tmp/kdr-task11-frida312 provides Frida 17.16.4
/tmp/kdr-task11-frida312/bin/python /tmp/kdr-task11-frida-capture.py
# frida.TransportError: timeout was reached at local-device attach
```

Wine reached DirectDraw and then failed with `err:seh:call_seh_handlers invalid frame`. The
Parallels route has since been verified past the instrumentation boundary: a matching x86
`frida-server` 17.16.4 is reachable, remote spawn works, and `capture_level.js` resolves the exact
`kdgame.exe` module plus both mapped hooks. It was tried against the shared `V:\\` game and a
temporary local `C:\\KDR` copy. Both runs emitted **zero** callbacks; the local normal launch reaches
the window title `Power Of Law: Missions Exception` on a black screen before level loading.

Latest remote-host log: `/tmp/kdr-task11-original-parallels-host.log`; local guest screenshot:
`/tmp/kdr-task11-windows-local.png`. These are local evidence only. The blocker is now the original
pre-load exception/crash, not Frida availability. No JSONL trace is committed and
`KDR_ORIGINAL_LEVEL_TRACE` remains optional until an authentic normal level load can emit all eight
stage callbacks.

**2026-07-29 (M2.7 item 4 bounded re-attempt).** Tried again, widened to both engine copies (they
are byte-identical, `CLAUDE.md`'s diff finding) since the earlier attempts above only tried the KDR
copy. Non-interactive Parallels launch (`prlctl exec`, session 0/SYSTEM, no interactive desktop)
of a `\\Mac\Home`-shared copy of each exe:

- `polmis.exe` (stock ВЗ:ПИ 1.64, `/Volumes/T7/Games/PowerOfLawMissions`) and `kdgame.exe` (KDR)
  **crash identically**: Windows Error Reporting logged `Exception code: 0xc0000005`,
  `Fault offset: 0x001231ea`, module time stamp `0x55901c15` (`2015-06-28 16:08:53` UTC -- the same
  build date `CLAUDE.md`'s PE-timestamp diff already established independently) for BOTH binaries,
  byte-for-byte the same signature.
- No `report.html`/`*.log`/`spawnerr.log` anywhere in the exe directory, `%APPDATA%`, or `%TEMP%`.
- Local `idalib` recon (no VM access needed) resolved the fault to `sub_5231E0` (VA `0x5231ea`,
  image base `0x400000` read directly from the PE header): a small STL-container-lookup helper,
  faulting on its very first dereference (`v7 = **v3;`) -- the shape of a null/uninitialized
  container read, not a data-content bug.
- A concrete, plausible, but **unconfirmed** hypothesis (the missing
  `HKLM\SOFTWARE\MiST land\PowerOfLawMissions` install-registry key `crates/startup`'s own recon
  already found the launcher checks) and the one remaining test that would separate "genuine
  stock-1.64 bootstrap bug" from "cannot run outside an interactive session at all" (a real
  session-1 launch) both require actions this session's own permission system declined as outside
  a read-only "check whether it reproduces" bounded attempt -- see `../DEFERRED-PIXEL-GATE.md` for
  the full writeup and what would unblock it. All local scratch copies used for this attempt were
  deleted afterward; nothing proprietary was committed.

## Structural 32-map oracle

Command (the mounted proprietary corpus stays outside the checkout):

```bash
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
KDR_MAPS=/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_maps/Maps \
cargo test -p kdgame --test level_corpus -- --nocapture
```

Observed on 2026-07-25: `maps=32`, `missing_textures=0`; local full log:
`/tmp/kdr-task11-level-corpus.log`. `fallback` is the number of prepared draw packets using the
port's diagnostic checkerboard.

| map | repos | pieces | triangles | materials | textures | fallback |
|---|---:|---:|---:|---:|---:|---:|
| bar | 216 | 289 | 4068 | 289 | 33 | 0 |
| china_town | 218 | 390 | 8313 | 390 | 79 | 0 |
| cityhall | 193 | 352 | 7313 | 352 | 56 | 0 |
| club_out | 110 | 201 | 5722 | 201 | 26 | 0 |
| command | 66 | 151 | 4479 | 151 | 32 | 0 |
| crossroad | 47 | 83 | 3532 | 83 | 17 | 0 |
| cybercenter | 82 | 177 | 2209 | 177 | 24 | 0 |
| dock | 58 | 106 | 8201 | 106 | 9 | 0 |
| energy | 28 | 77 | 1219 | 77 | 16 | 0 |
| factory | 55 | 109 | 1322 | 109 | 16 | 0 |
| final | 265 | 483 | 10939 | 483 | 38 | 0 |
| freezone | 68 | 146 | 4256 | 146 | 34 | 0 |
| gigamarket | 159 | 259 | 8399 | 252 | 42 | 7 |
| h_house | 102 | 175 | 3257 | 175 | 48 | 0 |
| hall | 3 | 4 | 539 | 4 | 3 | 0 |
| hall_temp | 3 | 4 | 539 | 0 | 1 | 4 |
| lift | 40 | 85 | 1272 | 85 | 33 | 0 |
| lift_temp | 40 | 85 | 1272 | 0 | 1 | 85 |
| police_dept | 225 | 473 | 9164 | 473 | 51 | 0 |
| prison | 81 | 166 | 2808 | 166 | 35 | 0 |
| radar | 47 | 90 | 2058 | 90 | 12 | 0 |
| reactor | 58 | 111 | 1742 | 111 | 11 | 0 |
| redhot | 158 | 255 | 3940 | 255 | 65 | 0 |
| science | 111 | 248 | 6576 | 248 | 57 | 0 |
| service | 52 | 100 | 3140 | 100 | 17 | 0 |
| sewer | 52 | 114 | 1394 | 114 | 29 | 0 |
| spaceport | 34 | 60 | 2991 | 60 | 19 | 0 |
| spaceport_temp | 34 | 60 | 2991 | 60 | 19 | 0 |
| spacetrade | 70 | 146 | 2815 | 146 | 27 | 0 |
| stone_park | 159 | 265 | 8622 | 265 | 28 | 0 |
| suburbia | 131 | 239 | 4707 | 239 | 51 | 0 |
| suburbia_night | 133 | 247 | 4975 | 0 | 1 | 247 |

## Native launch evidence (macOS)

All three launches used `KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster cargo run -p
kdr-game --bin kdrport -- -nointro -nofilms -windowed -level <name>` and were bounded background runs,
then terminated cleanly. Their screenshots are outside the repo:

| level | screenshot | log | observation |
|---|---|---|---|
| h_house | `/tmp/kdr-task11-h_house-2.png` | `/tmp/kdr-task11-h_house-2.log` | Real static geometry is visible; the small visible mesh includes real base-texture detail. Log: 102 repos, 175 pieces, 3,257 triangles, 48 textures, 0 fallbacks. |
| bar | `/tmp/kdr-task11-bar.png` | `/tmp/kdr-task11-bar.log` | Contrasting architectural mesh visibly renders with wood/metal/panel base textures. Log: 216 repos, 289 pieces, 4,068 triangles, 33 textures, 0 fallbacks. |
| final | `/tmp/kdr-task11-final.png` | `/tmp/kdr-task11-final.log` | Contrasting industrial geometry and textured panels visibly render. Log: 265 repos, 483 pieces, 10,939 triangles, 38 textures, 0 fallbacks. |

The desktop screenshots are partly occluded by an unrelated macOS ChatGPT privacy prompt; they are
not visual-fidelity references. macOS UI automation could not activate the process:

```text
osascript -e 'tell application "System Events" to tell process "kdr" to set frontmost to true'
# System Events got an error: Can’t set process "kdr" to true. (-10006)
```

Thus resize/camera/Escape were **not manually claimed**. Their headless coverage is retained in
`tests/camera.rs` and `tests/game_route.rs`; a future accessibility-permitted interactive run must
exercise and screenshot those controls.

## M2.1 lightmap visual gate (2026-07-28)

No screenshots are committed. `crates/kdgame/tests/level_capture.rs` renders shipped levels
offscreen through the real `GameScene` → `PreparedLevel` → `GpuLevel` path; setting
`KDR_CAPTURE_DIR` dumps PNGs to a local scratch directory for inspection:

```bash
KDR_CAPTURE_DIR=/tmp/kdr_capture cargo test -p kdgame --test level_capture --release -- --nocapture
```

Observations from the local run (Apple Metal adapter, 640×480, default framing camera):

| level | draws | textures | distinct colors, base-only | distinct colors, lightmapped |
|---|---|---|---|---|
| `h_house` | 233 | 74 | 10659 | 6468 |
| `cityhall` | 420 | 89 | 29583 | 14683 |
| `china_town` | 560 | 108 | 16764 | 12189 |

**Geometry-source switch (base texture only, before any multiply).** `cityhall` and `h_house`
render as one coherent block: buildings, streets, and props share a world. Before the `vis`
quaternion fix the placed objects appeared as a separate cluster mirrored away from the level, which
is what surfaced that bug.

**Lightmap multiply.** Surfaces are shaded rather than full-bright: smooth pools of light on the
ground with falloff, gradients across walls, brighter patches under lamps, and dark corners. Base
textures still tile correctly.

**V-flip direction, decided by evidence.** Rendered both ways. With the same single V flip the base
UV gets, light pools are smooth and follow the geometry. Without it, surfaces pick up misaligned
rectangular patches from unrelated parts of the atlas. The flipped result is the shipped behaviour.

**Gamma vs linear multiply.** A first implementation multiplied the linearized samples and rendered
every level near-black (`cityhall` mean luminance 52.8 vs 55.1 in gamma space, with visibly crushed
mid-tones). The original blends 8-bit gamma-encoded values, so the shader now does too.

**Not covered:** absolute brightness against the original. No permitted capture of the original
level render exists, so the pixel-fidelity comparison stays routed to M2.5.

**Known data gaps visible in captures:** `china_town` shows magenta checkerboard over several ground
surfaces (missing `.tga` files — 5 fallback draws), and `suburbia_night`/`hall_temp`/`lift_temp`
render entirely untextured because their per-level `.shader` is absent or has empty material bodies.
Both predate M2.1.
