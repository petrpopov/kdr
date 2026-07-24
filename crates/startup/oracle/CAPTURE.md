# startup — the visual-fidelity reference screenshot is DEFERRED (manual wine capture)

The visual-fidelity gate (`crates/startup/tests/visual_gate.rs`, Task 3.1) renders the shipped
`Launcher/profile.lsf` offscreen with our deterministic compositor and diffs it, **inside the polygon
mask only**, against a one-time reference screenshot of the ORIGINAL `StartUp.exe` running under wine.

**The harness is written and green (it skips cleanly with no reference). The reference PNG itself is
deferred** — capturing it needs an interactive, Screen-Recording-permitted GUI session that this
automation environment does not have. This document is the standing recipe so a human (or a future run
with the right permissions) can produce it in one pass.

## Status

- ✅ Gate harness READY (Task 3.1, committed). It **skips** while no reference is present and
  **activates automatically** the moment a valid `crates/startup/tests/fixtures/startup_reference.png`
  is dropped in — no code change needed.
- ⏸️ Reference screenshot DEFERRED (this doc). No `startup_reference.png` is committed. A fabricated or
  misaligned reference is worse than none, so none was committed.

## What was attempted (and what actually happened)

Best-effort capture was attempted here, on an Apple-Silicon (M3 Max) Mac, and got most of the way:

1. **wine is installed** — Wine Stable **11.0** at both `/opt/homebrew/bin/wine` and
   `/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine`.
2. **`StartUp.exe` LAUNCHES under wine and does NOT crash.** A throwaway wow64 prefix was bootstrapped
   (`WINEPREFIX=~/.kdr_wineprefix_tmp`, since wine refuses a `/tmp` prefix it doesn't own), and
   `wine StartUp.exe` (run from the game root) started the 32-bit x86 PE via Rosetta 2 and the process
   stayed alive with a clean log (only MoltenVK/Vulkan init output, no error). So the project's "engine
   crashes under wine" caveat did **not** bite the launcher — it is a plain skinned launcher, not the
   DirectDraw game engine.
3. **Screen capture is the blocker.** `screencapture -x` / `screencapture -x -R0,0,556,487` both fail
   with **`could not create image from display` / `could not create image from rect`**, even though a
   display is online (2560×1440) and the console is owned by the logged-in user. The automation runs
   inside a sandboxed context (cmux) that lacks the **Screen Recording** TCC permission / an interactive
   WindowServer connection. `osascript`/System-Events window enumeration also hangs (accessibility not
   granted). These are permission/session facts of the automation host, not code issues — they cannot be
   granted from within the sandbox; a human must run the capture from a normal Terminal that has been
   granted Screen Recording.

The throwaway prefix and all scratch screenshots were cleaned up afterward.

## The exact capture recipe (for a human, in a normal Terminal with Screen Recording granted)

Grant Screen Recording first: **System Settings → Privacy & Security → Screen Recording → enable your
Terminal** (Terminal.app / iTerm / Ghostty), then fully quit & reopen it.

```bash
# 1. Launch the ORIGINAL launcher under wine (run from the game root so it finds Launcher/profile.lsf).
export WINEPREFIX="$HOME/.kdr_wineprefix"          # any dir you OWN (wine refuses /tmp)
export WINEDEBUG=-all
WINE="/opt/homebrew/bin/wine"                       # or Wine Stable.app/.../bin/wine
cd "/Volumes/T7/Games/ParadiseCrackedRemaster"
"$WINE" wineboot --init                             # once, to bootstrap the prefix
"$WINE" StartUp.exe &                               # the shaped launcher window appears

# 2. Interactive capture (easiest & most reliable): press SPACE to get the camera cursor, then click
#    the launcher window. screencapture writes just that window (no need to hunt the window id).
screencapture -o -i /tmp/su_shot.png               # -o = no window shadow; click the launcher window

#    …or capture a fixed screen region if you can read the window's on-screen origin (x,y):
# screencapture -o -x -R<x>,<y>,556,487 /tmp/su_shot.png
```

### Crop / align to our render (this is the load-bearing part)

Our render is exactly **556 × 487** (`bbox(profile.background.region)` == `images/main.tga`), with the
origin `(0,0)` at the **top-left pixel of the launcher's shaped skin content** and everything outside the
polygon mask left transparent. The gate compares **only pixels our render marks in-mask (alpha≠0)** — so
the reference does not need to be shaped/transparent, but it **must be spatially aligned**: the reference
pixel at `(x,y)` must be the SAME skin pixel our render draws at `(x,y)`.

Therefore crop `su_shot.png` to a **556×487** box whose top-left is the launcher skin's top-left content
pixel (the top-left corner of `main.tga` as drawn on screen — the window is region-shaped via
`SetWindowRgn`, so there is no title bar/border to subtract; the visible skin's corner IS the origin).
On a Retina display `screencapture` yields 2× pixels — downscale to logical 556×487 first.

```bash
# Example with Python/PIL (pip install pillow); replace OX,OY with the skin's top-left in the shot.
python3 - <<'PY'
from PIL import Image
im = Image.open("/tmp/su_shot.png")
# If Retina (im is ~2x), map logical→physical: multiply OX,OY and 556,487 by the scale, then resize.
OX, OY = 0, 0                      # <-- top-left of the launcher skin within the screenshot
crop = im.crop((OX, OY, OX+556, OY+487)).convert("RGB")
crop = crop.resize((556, 487))     # ensure exactly 556x487 logical pixels
crop.save("crates/startup/tests/fixtures/startup_reference.png")
PY
```

(If PIL is absent, `sips -c 487 556 --cropOffset OY OX /tmp/su_shot.png --out .../startup_reference.png`
crops too — note `sips -c` takes height then width.)

## Re-run the gate, then commit (only if it PASSES honestly)

```bash
~/.cargo/bin/cargo test -p startup --test visual_gate     # expect: mean channel diff <= 24.0
```

- **PASS (mean ≤ 24):** commit the PNG byte-verbatim + this recipe, and pin the PNG as binary so
  autocrlf never rewrites it:
  ```bash
  printf 'crates/startup/tests/fixtures/*.png binary\n' >> .gitattributes
  git add crates/startup/tests/fixtures/startup_reference.png crates/startup/oracle/CAPTURE.md .gitattributes
  git commit -m "test(startup): reference screenshot + capture notes; visual gate green"
  ```
- **FAIL structurally** (wrong size / misaligned / clearly wrong image): **do NOT** loosen
  `MAX_MEAN_DIFF` and **do NOT** commit the bad PNG — a structural mismatch is a crop/alignment bug to
  fix, not a tolerance to relax. Only font/anti-aliasing differences (bundled font vs the original's
  Arial — a documented divergence) legitimately consume the tolerance budget.

## Why deferral is safe

Nothing about the port is unverified by this deferral. The launcher's behavior is already pinned by the
**golden parser oracle** (`crates/startup/tests/lsf_golden.rs`: the shipped `profile.lsf` parses to its
exact model — hotspots, rects, actions, animation, tips, registry key) and the `skin_ui` compositor is
unit-tested (raster blits, polygon mask clip, TGA decode, text wrap). The only thing deferred is the
final **pixel** cross-check against a screenshot of the original — which requires a manual, permissioned
GUI capture that this automation host cannot perform. The harness is ready and will light up the instant
a valid reference lands.
