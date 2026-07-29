# kdgame — the pixel-fidelity visual gate is DEFERRED

The canonical module flow (`docs/00-canonical-module-flow.md`) ends every module with a
**differential oracle**: run the ORIGINAL binary and this port on the same input and diff the
OUTPUTS, never a fabricated golden. For M2's level renderer that oracle is **a single reference
frame from the original, at a known camera pose, compared against the port's own render of the
same pose** — the only thing that can verify absolute brightness, the 2x overbright neutral point,
the gamma-space blend, and the reflection convention (all currently pinned by internal reasoning
only, see `KNOWN_DIVERGENCES.md`). This document is the standing plan for it and the record of the
one bounded attempt made under M2.7.

## Why it is deferred

**The original cannot currently be driven to render a level frame in this project's available
environment**, on either copy of the engine. The project rule is absolute: **never fabricate a
reference** — a self-generated or synthetic baseline would launder an assumption into an apparent
verification, which is worse than no baseline at all.

## The bounded attempt (2026-07-29)

Per the M2.7 plan, one bounded attempt was made before deferring, widened to cover both engine
copies since the DLLs are byte-identical (`CLAUDE.md`'s diff finding):

1. **Both the KDR remaster (`kdgame.exe`) and the stock ВЗ:ПИ 1.64 install
   (`/Volumes/T7/Games/PowerOfLawMissions`'s `polmis.exe`) were tried**, not just the
   previously-blocked KDR copy — since the engine is proven byte-identical, a frame from either is
   a valid engine reference.
2. **The previously-known blocker (`oracle/reference/README.md`, `HANDOFF.md`) still
   reproduces, and now with a concrete signature.** Launched non-interactively
   (`prlctl exec`, Parallels "Windows 11" ARM64 guest, session 0/SYSTEM — no interactive desktop)
   from a `\\Mac\Home` UNC copy: both binaries crash within about a second, with **Windows Error
   Reporting recording the identical fault** for each:
   - `polmis.exe`: `Exception code: 0xc0000005` (access violation), `Fault offset: 0x001231ea`,
     module time stamp `0x55901c15`.
   - `kdgame.exe`: **the same** `0xc0000005` at **the same** `0x001231ea`, **the same**
     `0x55901c15` time stamp (`2015-06-28 16:08:53` UTC — matches `CLAUDE.md`'s PE-timestamp
     finding independently).
   - This is strong evidence the crash is **shared stock-engine behavior, not something KDR's
     64-byte password patch introduced** — the two binaries fault at the byte-identical
     instruction.
   - **No `report.html`/`*.log`/`spawnerr.log` were produced** (checked in the exe's own
     directory, `%APPDATA%`, and `%TEMP%`) — `mll_core`'s `SetUnhandledExceptionFilter` handler
     (`CLAUDE.md`) never got a chance to run; Windows' own WER caught the raw access violation
     first, consistent with a fault very early in process startup.
3. **The crash site was identified** (no VM permission needed — local `idalib` headless recon on
   the already-mounted binary, `tools/ida_dump.py`): image base `0x400000` (confirmed by reading
   the PE header directly) plus the WER offset resolves to VA `0x5231ea`, ten bytes into
   `sub_5231E0` (a small `__thiscall` STL-container-lookup helper — the decompile shows a
   `lower_bound`-style scan over a 12-byte-element buffer, resolved into a `std::string` via
   `operator=`). The faulting instruction is the **very first dereference in the function**
   (`v7 = **v3;`, a double pointer read on the container argument) — the shape of a **null or
   not-yet-constructed container being read**, not a data-content bug.
4. **A plausible, but UNCONFIRMED, hypothesis:** `crates/startup`'s own recon
   (`crates/startup/recon/RECON.md`) already established that the *launcher* probes
   `HKLM\SOFTWARE\MiST land\PowerOfLawMissions` (existence = "installed"); that key was confirmed
   absent in this VM (`reg query` returned "unable to find the specified registry key"). Whether
   `kdgame.exe`/`polmis.exe` themselves read that key (or something initialized only by a real
   installer run) this early is a real, checkable next step — **but confirming it requires writing
   an HKLM key or performing a real install, and testing an interactive (session 1, real desktop)
   launch requires a scheduled task impersonating the logged-in user.** Both of those specific
   actions were declined by this session's own permission system as out of scope for "check
   whether the crash reproduces" (a system-level modification / an unrequested persistence
   mechanism, respectively) — correctly: they are irreversible-ish changes to a shared VM that go
   beyond observing an existing failure. This is recorded honestly as **unconfirmed**, not
   silently worked around.
5. **Session-0 execution is itself a confound this attempt could not fully rule out.**
   `docs/02-run-and-debug.md` already documents that "display-dependent bugs are not caught in
   session 0" — this exe creates a DirectDraw7 device, which fundamentally may not succeed
   without an attached interactive desktop. The identical fault address on both binaries argues
   *against* pure session-0 flakiness (a race or uninitialized-heap crash would be far less likely
   to land on the exact same instruction twice), but does not rule it out. **An interactive
   (session 1) launch is the one remaining test that would distinguish "genuine stock-1.64
   bootstrap bug, independent of environment" from "this exe cannot run headless at all" — and it
   needs either the user's explicit permission for the scheduled-task technique
   (`docs/02-run-and-debug.md` section B, "Запустить GUI в ИНТЕРАКТИВНОЙ session 1"), or the user
   running it themselves.**

No JSONL trace, no reference frame, and no crash-report file were produced or committed. All local
scratch copies used for this attempt (`~/kdr_m27_bounded/*`, `/tmp/kdgame_crash_probe.exe`) were
deleted after the attempt; nothing proprietary was left on disk or committed.

## What would unblock it

Any ONE of:
- The user grants the scheduled-task permission (or runs it themselves) for an interactive
  session-1 launch of either binary, to see whether the identical crash still reproduces with a
  real attached desktop/DirectDraw device.
- The user performs (or permits) a real install of either game (or a registry import via
  `crates/startup --export-reg`) in the guest, to test the install-registry-key hypothesis above.
- Any other environment (a different VM, a real Windows machine, Wine with a working DirectDraw
  path) that gets either binary past its own bootstrap to a rendered frame.

Once any of those produces one real rendered frame at a known, reproducible camera pose (position
+ yaw + pitch — `level_capture.rs`'s existing `KDR_CAPTURE_POSE` mechanism already accepts exactly
that), the harness this item would have built is:

1. Capture that one original frame (screen region only, no window chrome) at the known pose.
2. Render the same level at the same pose through this port's own `level_capture.rs` path
   (`KDR_CAPTURE_POSE` already exists for this).
3. A tolerant image compare (not byte-exact — see below for what tolerance the sources of
   difference justify), with a **sabotage check**: a deliberately wrong brightness/gamma/reflection
   convention MUST fail the compare, proving it is a real gate and not a rubber stamp (mirrors
   `vis_mesh`'s own deferred-oracle convention, `crates/vis_mesh/oracle/DEFERRED-ORACLE.md`).

**What the tolerance should be justified from, once real pixels exist** (not tuned until green):
video capture/encoding of the reference frame (lossy screenshot paths, color management on the
capture device), the free-fly camera's pose not being able to reproduce the original's exact FOV/
aspect assumptions bit-for-bit, and any Bink/JPEG-era color-space quirks in how DirectDraw
presented versus how this port's wgpu surface presents. None of these are measured yet because
there is no reference frame to measure them against.

## Why deferral is safe (current coverage)

Every M2/M2.5/M2.6/M2.7 decision this gate would check is already **either pinned by a corpus
measurement or explicitly documented as an assumption, not a recovered fact** — see
`KNOWN_DIVERGENCES.md`'s per-milestone sections. Nothing here is silently assumed to be correct
without a visible flag: the 2x overbright neutral point, the gamma-space blend, and the reflection
component convention are each called out there as decisions pinned by internal reasoning/self-
consistency checks, not by comparison to the original's actual output. This document is that gap's
single, honest, non-fabricated placeholder.
