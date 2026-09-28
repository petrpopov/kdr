# StartUp — known divergences vs the original (documented, intentional)

Functional-reimpl policy (à la DevilutionX): the launcher's OBSERVABLE BEHAVIOR is reproduced
(parse the shipped `profile.lsf` to its exact model, show the shaped skin, run the hotspots, launch
the game / URLs, single-instance guard); platform artifacts (Win32 window regions, the ADVAPI32
registry surface, `ShellExecuteA`, the Windows font) are re-expressed cross-platform. Each entry
says what differs, why, and why it does **not** mask a real bug. Recon backing: `recon/RECON.md`
(Phase 0 direct decompile of `StartUp.exe`); target-function map: `oracle/map/StartUp.json`.

1. **No registry writes → opt-in `.reg` export.** The original's ADVAPI32 surface is
   `RegOpenKeyA`/`RegQueryValueExA`/`RegQueryInfoKeyA`/`RegCloseKey` (**read**) plus a compiled-in but
   **dead** `RegSetValueExA` write wrapper (`sub_41AA70`, **zero callers** — RECON §5). So the ORIGINAL
   never writes the registry either: it only READS `HKLM\SOFTWARE\MiST land\PowerOfLawMissions`
   (existence of the key ⇒ "installed"; absence ⇒ `launcher_broken_installation`). Our port therefore
   has nothing faithful to write. The read-side install-check is `gate::InstallProbe`
   (`AssumeInstalled` = we ARE the install, unless an explicit "not installed" marker file is present;
   a Windows build can swap in a registry-reading impl behind the trait). For users who still want the
   HKLM key present, `startup --export-reg [dir]` emits an importable `install.reg`
   (`reg_export` / `main::export_reg`) under
   `[HKEY_LOCAL_MACHINE\SOFTWARE\MiST land\PowerOfLawMissions]` with `"install"="<game dir>"`. Registry
   stays **clean by default** (nothing is written unless the flag is passed). Not a bug: we reproduce
   the original's actual behavior (read-only) and add a strictly-optional convenience.

2. **Font: bundled DejaVu Sans (fontdue) vs the original's Windows Arial.** `tips_of_the_day` names
   `"Arial"` (RECON §4); we render the tips text with the bundled, permissively-licensed **DejaVu Sans**
   via `fontdue` (`skin_ui::text::BUNDLED_FONT`) so the build is self-contained and cross-platform (no
   dependence on a system Arial). Consequence: the tips glyphs are **not pixel-identical**. The visual
   fidelity gate compares only pixels our render marks in-mask and carries a documented mean-abs-diff
   tolerance (`MAX_MEAN_DIFF = 24.0`, `tests/visual_gate.rs`) that absorbs font/anti-aliasing
   differences. The tolerance must **never** hide a STRUCTURAL mismatch: a wrong size, a misaligned
   crop, or a wrong image is a bug to fix, not a tolerance to relax (CAPTURE.md spells this out). Only
   glyph-shape/AA deltas legitimately consume the budget.

3. **Shaped window: transparent borderless + polygon mask vs OS `SetWindowRgn`.** The original reads the
   `background.region` POINT array → `CreatePolygonRgn` → `SetWindowRgn` (`sub_41CEF0`), an OS-level
   non-rectangular window. We open a **borderless transparent** winit window (softbuffer surface) and
   composite the frame with pixels outside the polygon `Mask` left fully transparent
   (`skin_ui::app::SkinnedWindow::render`). Visually equivalent (the same skin silhouette shows);
   **hit-testing uses the same polygon** so drag/click behavior matches. Not a bug: the mechanism
   differs, the on-screen result and input semantics do not.

4. **`no_run_if_present` → cross-platform single-instance lock (self-recurrence only).** The original's
   guard has two parts: (a) a named mutex `CheckRecurrentStartForUniversalLauncher_0276772387008634`
   preventing a second launcher instance (`sub_41DA60`), and (b) `no_run_if_present` = an
   **EnumWindows/GetWindowTextA** title-match that suppresses the launcher if a running game/installer
   window is found (RECON §2/§4 — value names `application`/`installator` read via `strres`). We port
   (a) faithfully as a cross-platform **exclusive lock file** (`gate::SingleInstance`, `fs2` advisory
   lock — works on macOS/Linux/Windows, no `unsafe`). The lock file sits in the **system TEMP dir**
   (per-user name), never in `Launcher/`: the original's mutex is a kernel object that leaves no
   artifact anywhere, and the file is not unlinked on exit — the `flock` is the guard (unlinking
   would race: a second launcher could lock the dead inode while a third locks a fresh file; and a
   stale file after a crash blocks nothing). We deliberately do **not** port (b): the
   window-title enumeration is Windows-only, tied to the original in-process game/installer window
   titles, and meaningless before the game port exists. Documented, not silently dropped: the lock
   covers the self-recurrence case that matters cross-platform; the window-title suppression can be
   revisited when `kdgame` lands with a known window identity. Not a masked bug — it is a
   platform-specific feature intentionally deferred.

5. **Launch: `ShellExecuteA` → `open` crate (URLs) + `std::process::Command` (exes) + an alias map.**
   The original resolves every hotspot through `ShellExecuteA(NULL,"open", …)` (`sub_41A670`), which
   dispatches both URLs and exes via the Windows shell. We split it in `launch::resolve`/`perform`:
   `http(s)://…` → the `open` crate (opens the OS default browser cross-platform); a file → a detached
   `std::process::Command`. Both the target and the empty profile workdir resolve from the **game
   ROOT** (the parent of `Launcher/` — where StartUp.exe itself sits), matching the original's
   `ShellExecuteA` resolution [ДИЗ StartUp.json 0x1A670]; `launch::game_root` computes it. An
   **alias map** (`app::default_aliases`) maps original exe names to our binaries — notably
   `kdgame.exe` → our `kdr` game binary — so the launcher drives the port, not the original PE
   (a missing alias target is a deployment gap surfaced as a launch error, never substituted).
   The `close`/`close|execute` bitflag (RECON §4, hotspots 5–6) is honored
   (`launch::should_close` → `Flow::Close`). Launch FAILURES are not silent: the original pops
   `MessageBoxA("Error", MB_ICONERROR)` on `ShellExecuteA <= 32` [ДИЗ 0x1A670]; the port reports
   stderr + a session-failure flag that exits non-zero after the window closes (`app::on_action`,
   exit code 3 in `main`) — a port decision for cross-platform (no Win32 message box here). Not a
   bug: same effect (open the target, close if flagged, failure visible), portable mechanism.

6. **Tips: MVP renders the FIRST tip word-wrapped; the original cycles tips over time.** The original
   sets a slideshow `SetTimer(1000ms)` (`sub_41D230`) and rotates `tips_of_the_day` over time. Our
   `app::build` currently word-wraps and renders the **first** tip into the `TextPanel` (the panel rect,
   font size and color come straight from the profile). The **animation slideshow** (`picture_01..07`)
   IS implemented end-to-end (`skin_ui::widget::SlideShow` + the `render()` compositor draws
   `SlideShow::current()`); only the tips-text ROTATION is the simplification. This is a known
   simplification, **not a bug**: the launcher is fully usable, and cycling the tip string is a small
   follow-up on the already-present `SlideShow`/timer machinery (swap the single wrapped tip for a
   timer-advanced index over all parsed tips).

7. **Visual reference screenshot DEFERRED (harness ready).** The fidelity gate
   (`tests/visual_gate.rs`) is written and green — it **skips cleanly** with no reference and
   **activates automatically** the instant a valid `tests/fixtures/startup_reference.png` is committed.
   The reference itself is deferred: capturing it needs an interactive, Screen-Recording-permitted GUI
   session that this automation host lacks (wine **does** run `StartUp.exe` without crashing — it is a
   plain skinned launcher, not the DirectDraw engine — but `screencapture` is blocked by the missing TCC
   permission). The standing one-pass recipe is `oracle/CAPTURE.md`. A fabricated or misaligned
   reference is worse than none, so none was committed. This mirrors the `vis_mesh` deferred-oracle
   convention (`crates/vis_mesh/oracle/DEFERRED-ORACLE.md`): honest deferral, never a fabricated golden.
   Behavior is already pinned by the **golden parser oracle** (`tests/lsf_golden.rs`: the shipped
   `profile.lsf` parses to its exact model) + the **headless wiring gate** (`tests/build_smoke.rs`:
   real model → `skin_ui` wiring + real TGA decode against the shipped Launcher dir) + the `skin_ui`
   unit tests (raster blits, polygon-mask clip, TGA decode, text wrap). Only the final PIXEL cross-check
   awaits the manual capture.
