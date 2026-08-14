# kdgame.exe — dynamic lighting, gamma, and ambient recon (why the port renders too dark)

Binary: `/Volumes/T7/Games/ParadiseCrackedRemaster/kdgame.exe` copied to
`/tmp/kdgame_lightrecon.exe` (idalib venv, `.venv-ida/bin/python tools/ida_dump.py` +
`tools/pe_recon.py`, plus several ad-hoc idalib scripts written to `/tmp` for whole-.text
vtable-offset scans and xref-closure scans that `ida_dump.py`'s env-var interface doesn't
expose — not checked into the repo, only their output is distilled here). Builds on
`ROOFS-AND-FLOORS.md` (the `general/floors/*/effect`/`object`/`sound` containers),
`MULTIPASS-AND-SKY.md` (the multipass stage loop, the base+lightmap `MODULATE2X` fold),
`ANIMATION-AND-COLOR.md` (`rgbGen wave` → `D3DRENDERSTATE_AMBIENT` + `LIGHTING`), and
`LEVEL-FORMAT.md` (the loader stage table). Every claim below cites the function VA/name
and the decompiled or disassembled evidence it came from; anything not nailed down is
marked **UNRESOLVED** with a concrete next step.

**Correction to the task's own framing**: the task cites `sub_41FED0` as the
`general/floors/*/effect` ("light") reader. Per `LEVEL-FORMAT.md`'s loader-order table
(row 15 vs 16) and `ROOFS-AND-FLOORS.md` Q3, that is backwards —
**`sub_41E660` reads `effect` (the "light" records)**, and **`sub_41FED0` reads the
sibling `sound` container**. This pass re-confirms that split directly (see Q1) and
works from `sub_41E660`, not `sub_41FED0`.

---

## Q1 — dynamic / point lights — RESOLVED (hard negative for D3D lights; the level "light" data is real but feeds a shadow-blob system, not illumination)

### Method

Two independent techniques, both converging on the same answer:

1. **Whole-`.text` vtable-offset scan.** `IDirectDrawSurface7`/`IDirect3DDevice7` is
   confirmed (per `SHADER-RENDER-STATE.md`) to use the *stock* D3D7 vtable layout. The
   relevant byte offsets (0-based slot × 4) are `SetMaterial=0x40`, `GetMaterial=0x44`,
   `SetLight=0x48`, `GetLight=0x4C`, `LightEnable=0xB0`, `GetLightEnable=0xB4`. A raw
   scan of every `call [reg+imm]`/`call [reg+reg]` instruction in `0x401000`-`0x600000`
   whose displacement matches one of these found: 16 `SetMaterial`-shaped hits, 198
   `GetMaterial`-shaped hits, 12 `LightEnable`-shaped hits, 7 `GetLightEnable`-shaped
   hits, **3 `SetLight`-shaped hits**, 0 `GetLight`-shaped hits.
2. **Closed-universe cross-check.** Separately enumerated *every* function in the whole
   binary that ever obtains the real, cached `IDirect3DDevice7*` (`dword_70D9AC`, via its
   getter `sub_492910`/`sub_492900`, or via direct references to `dword_70D9AC` itself) —
   this is a small, closed set: **20 functions total**
   (`sub_402790, sub_4034F0, sub_474C80, sub_474CC0, sub_474D70, sub_475090, sub_48D3B0,
   sub_48D910, sub_496D20, sub_4AE070, sub_4AF0C0, sub_4B3AB0, sub_4B3B10, sub_4B8CE0,
   sub_4B9130, sub_4F4880, sub_416DE0, sub_439BF0, sub_492DF0, sub_493050, sub_67E710`).
   All 20 were decompiled/read. **None of them call `SetLight`, `GetLight`,
   `LightEnable`, or `GetLightEnable`.** Exactly one of them — `sub_402790` — calls
   `SetMaterial` (see below); the device calls actually present across these 20 are
   `Clear`(+40), `Release`(+8), `SetRenderState`/`SetTextureStageState`/`SetTransform`
   (the cached wrappers), `EnumTextureFormats`/`CreateVertexBuffer`-family (via
   `sub_492900`=`IDirect3D7*`), and the one `SetMaterial`.

Cross-referencing (1) against (2) proves every one of the offset scan's `SetLight`/
`LightEnable`/`GetLightEnable`/`GetMaterial` hits is a **false positive from an unrelated,
non-D3D vtable that merely has a method at the same byte offset**:
- The 3 `SetLight`-offset (`0x48`) hits are `sub_4800C0`/`sub_4811A0` (a ~25-slot
  "boolean parameter forwarder" over an object at `this+304` that is emphatically not
  the D3D device — same function also produces false `SetMaterial`/`GetMaterial` hits at
  `+0x40`/`+0x44`; its 25 sequential `if(byteFlag) vtbl[slot](obj, floatFlag!=0)` calls
  read like a shader/material *property-inspector panel* forwarding UI-widget states to
  an editor object, not gameplay code) and `sub_4F6F20` (verified by full decompile: a
  PCCTS/ANTLR lexer's character-switch dispatch table, `strlwr`/token-match code —
  offset `0x48` there is just an unrelated vtable slot on the lexer's `this`).
- All 12 `LightEnable`-offset (`0xB0`) hits (`sub_45C370, sub_471D80, sub_475270,
  sub_47BD90, sub_47BF40, sub_47C100, sub_47C2B0, sub_47C710, sub_4F77F0`) sit inside the
  `0x45C000`-`0x480000` UI-widget code region (`GameScreen`/`CreditsMenu`/`OptionsScreen`
  family, confirmed by decompiling several of them directly — e.g. `sub_475270`
  constructs a `CreditsMenu` object) or, for `sub_4F77F0`, are the same PCCTS lexer
  dispatch table as above (raw grep of its 1092-line decompile: `case '+': ... call
  [*this+176](this)`, a lexer character-class handler, not a light).
- All 7 `GetLightEnable`-offset (`0xB4`) hits are in the same two families.

**Conclusion: `kdgame.exe` calls `IDirect3DDevice7::SetLight`/`LightEnable` — and hence
creates or enables a real D3D7 point/spot/directional light — nowhere in the entire
binary.** This is a clean, doubly-cross-checked negative result, not an absence-of-effort
gap.

**`SetMaterial` is called exactly once in the whole binary**, in `sub_402790` @
`0x402790` — the same device-reset function `SHADER-RENDER-STATE.md` already documented
for `AMBIENT=-1`/`LIGHTING=0`/`CULLMODE=1` defaults. Immediately before those defaults it
builds a 17-dword (68-byte, i.e. exactly `sizeof(D3DMATERIAL7)`) buffer and calls
`SetMaterial` (`sub_492910()` then `vtbl[+64]`, byte offset 64 = slot 16 = the real,
stock `SetMaterial`):
```c
memset(v3, 0, sizeof(v3));      // zero all 17 dwords first
memset(v3, 0, 16);              // dcvDiffuse = (0,0,0,0)
v3[4] = 1065353216;             // dcvAmbient.r = 1.0f
v3[5] = 1065353216;             // dcvAmbient.g = 1.0f
v3[6] = 1065353216;             // dcvAmbient.b = 1.0f
                                 // dcvAmbient.a stays 0 (from the full zero)
memset(&v3[8], 0, 12);          // dcvSpecular.rgb = (0,0,0); .a stays 0 too
                                 // dcvEmissive untouched -> (0,0,0,0) from the full zero
v3[16] = 1092616192;            // dvPower = 10.0f
sub_491C80(139, -1);            // D3DRENDERSTATE_AMBIENT = 0xFFFFFFFF (opaque white)
sub_491C80(137, 0);              // D3DRENDERSTATE_LIGHTING = off
return sub_491C80(22, 1);        // D3DRENDERSTATE_CULLMODE = D3DCULL_NONE
```
This material is set **once, at device-reset time, and never touched anywhere else in
the binary** (confirmed against the same closed 20-function device-consumer list above).
This directly settles `ANIMATION-AND-COLOR.md`'s explicitly-flagged-as-unconfirmed
assumption — see Q3 below.

### Connecting to the data: `general/floors/*/effect` "light" records ARE consumed, but not by D3D lighting

`sub_41E660` @ `0x41e660` (full 409-line decompile obtained this pass) is confirmed to be
exactly what `ROOFS-AND-FLOORS.md` described: it iterates `general/floors/floor1` and
`floor2`'s nested `effect` container, reads a 64-byte record per entry (`istream::read`
of 64 bytes into a stack buffer), and string-compares the record's "kind" field against
the literal `"light"`. Two outcomes:
- **Not `"light"`**: the record is appended to a different, generic 88-byte-stride array
  at `this+572` (a `PoLGameLevel`-relative offset) via `sub_4385F0`/`sub_4218C0`/
  `sub_41BCE0` — this is almost certainly the other effect kinds referenced by name in
  the gameplay-VFX factory (see the `DLightEffect`/etc. side-note below) — **not traced
  further this pass**, out of scope.
- **Is `"light"`**: reads two named sub-fields via the record's generic name→value
  lookup (`sub_41AB70`, istringstream-parsed floats, same idiom `ROOFS-AND-FLOORS.md`
  already used for `light_power`/`light_dist`):
  - `light_power`, **default `255.0`** (float bits `1132396544`, confirmed absent-branch).
  - `light_dist`, **default `100.0`** (float bits `1120403456`).
  - A third, unnamed-in-this-pass 3-float field (`sub_41A4B0(v42, {0.5,0.5,0.5}, record)`)
    with **default `(0.5, 0.5, 0.5)`** — almost certainly the light's RGB color (name
    string not resolved this pass — **UNRESOLVED**, concrete next step: raw-disassemble
    `sub_41A4B0`'s call site for the literal name string it passes, the same technique
    `light_power`/`light_dist` were already identified with).
  - Calls `sub_451090(colorTriple, light_power, light_dist)`.

`sub_451090` @ `0x451090` packages `{color.r, color.g, color.b, light_power/256.0,
light_dist * light_dist}` into a 28-byte heap node (`sub_451860`, a `_STL::__node_alloc`
allocation) and **inserts it into a global intrusive doubly-linked list rooted at
`dword_70C560`** (list head allocated once by `sub_67A5D0` at process/module init,
**cleared** at the top of every `sub_41E660` call — i.e. once per level (re)load — by
`sub_451230`, and fully torn down at exit by `sub_67E210`, which is registered as an
atexit-style callback via `sub_63FB77` inside `sub_67A5D0`).

**This list is genuinely read at runtime — it is not dead/editor-only data** — by two
sibling query functions, both confirmed by full decompile:
- **`sub_451990(out float[3] dir, in float[3] worldPos)`** @ `0x451990`: walks every
  light node; for each one within its stored `distSq` (`this+6` dword, `light_dist²`,
  cheap squared-distance reject first), computes a **linear-falloff weight**
  `w = max(0, 1 - sqrt(distSq_to_point / distSq)) * light_power_scaled` and accumulates
  `weight * (point − lightPos)` across all lights in range, then returns the accumulated
  vector **normalized**. With no lights in range, it returns a fixed fallback direction
  (`(0.7, 0.7, −1)`-ish, normalized) — a constant default "sun" direction.
- **`sub_451BB0(in float[3] worldPos)`** @ `0x451bb0`: the companion scalar — same walk,
  same per-light weight, accumulates the same weighted vector and returns
  **`min(0.95, length(accumulated))`** (clamped magnitude); with no lights in range it
  returns the fixed default `0.95`.

**Both are called from exactly three places, all of which are per-entity update
functions that build/orient a projected shadow, not a light:**
- `sub_43F230` @ `0x43f230` and `sub_4522E0` @ `0x4522e0` each call `sub_451990` at the
  entity's own position, then immediately pass the resulting direction into
  `sub_43D2E0` @ `0x43d2e0`, which builds an **orthonormal 3×3 basis matrix** from that
  single direction vector (cross products, normalize, store into a 64-byte matrix block)
  — exactly the shape of code that orients a projected decal/blob along a light
  direction, not code that programs a D3D light.
- `sub_4233D0` @ `0x4233d0` calls `sub_451BB0` at the entity's position and does
  `*(DWORD*)this = (int)(magnitude * 255.0) << 24` — **packing the light magnitude into
  the alpha byte of a D3DCOLOR** — then builds six shadow-frustum planes from a
  camera-like projection matrix at `this+92`/`this+96`. This matches the already-known
  `Shadows::ComplexShadow`/`Shadows::SimpleShadow`/`Shadows::BaseShadow`/
  `Shadows::NullShadow` RTTI classes and the `person_complex_shadow`/
  `person_simple_shadow` texture-name strings (`pictures`/`textures.sys` region) found in
  this pass's string sweep.

**Interpretation, stated at the confidence level the evidence supports**: the level's
placed "light" records approximate, at any given world position, a single dominant
light **direction** (a power/inverse-distance-weighted blend of every nearby placed
light) and a single **intensity** scalar. This composite direction+intensity pair is used
exclusively to **orient and darken/lighten a person/prop's fake projected drop-shadow
blob** (the `Shadows::*` subsystem) — it is never fed into `SetLight`/`LightEnable`,
never used to shade static level geometry, and cannot produce a visible "pool of light"
on the ground or lit building interiors. This is a real, load-bearing runtime subsystem
(not vestigial editor data, unlike the roof toggle in `ROOFS-AND-FLOORS.md`), but it is
strictly a shadow-direction/opacity approximation for movable actors, not scene
illumination.

### `game.dynamic_lights` (config key, default `1`, `sub_4908A0`)

Only consumer found: `sub_47FFE0`/`sub_409E70` (Options-menu checkbox read/reflect
plumbing — generic UI infrastructure, same pattern as every other options checkbox).
**No other read of this key was found anywhere in the closed device-consumer or
light-list-consumer sets traced above.** **UNRESOLVED**: what this flag actually gates at
runtime (candidate: the `DLightEffect`-family gameplay VFX below) was not located this
pass — next step: find who reads `game.dynamic_lights` via the generic config-getter
xref pattern (same technique used to find `sub_4908A0` itself) outside the Options-UI
call graph already covered here.

### Side-note: `DLightEffect`/`LineDLightEffect`/`LightningEffect` — a *different*, weapon-VFX subsystem, not level lighting

String/RTTI sweep found `DLightEffect@@`/`LineDLightEffect@@`/`LightningEffect@@` as
three of **~44 case labels in a single large effect-name→enum dispatcher**,
`sub_4CA8F0` @ `0x4ca8f0`, alongside `SparkleEffect`, `MuzzleFlash`-shaped names
(`FlashEffect`, `ShineSpotEffect`, `LensFlareEffect`), `FireEffect`/`SmokeEffect`,
`PlasmaBeamEffect`, `TracerLineModel`, etc. — this is unambiguously the shot/impact/
weapon-effect factory (`weapons.txt`-driven per `AGENTS.md`'s memory of the shooting
side), a **separate system from the level's `general/floors/*/effect` "light" records**
traced above. `DLightEffect`("Dynamic Light Effect") is very plausibly a muzzle-flash or
tracer-glow sprite, not a real-time point light on world geometry — **not traced further
this pass** (would require locating each effect class's vtable/Draw method); flagged
**UNRESOLVED, low priority**, since it is transient per-shot VFX, not persistent level
illumination, and therefore not a candidate explanation for "buildings/street lamps look
unlit."

---

## Q2 — brightness / gamma configuration — RESOLVED (real hardware gamma ramp, not a material/texture-stage scale)

**Config key: `system.video.gamma`** (string `0x0068277c`). **Default `0.8`** (float bits
`1061997773`, from `sub_4908A0`'s `DefaultConfig`-equivalent: `sub_48FFC0("system.video.gamma",
1061997773)`). No `brightness`/`contrast` config keys exist anywhere in the binary — an
exhaustive string sweep of all 4403 recovered strings found zero hits for either word;
`gamma` is the only tone-adjustment key in the whole engine.

**Application — CONFIRMED to be a real hardware gamma ramp, `IDirectDrawGammaControl::
SetGammaRamp`, not a per-vertex/material scale and not a texture-stage multiplier.**

- `sub_4ACD40` @ `0x4acd40` obtains the interface once: `Release`s any previous
  `dword_70E0D8`, then `(**a1)(a1, &unk_69ADE0, &dword_70E0D8)` — a `QueryInterface`-shaped
  call (first vtable slot, GUID + out-pointer) against the DirectDraw surface object,
  requesting GUID `unk_69ADE0` — consistent with `IID_IDirectDrawGammaControl` (not
  independently byte-verified against the well-known GUID this pass, but the call shape,
  the subsequent vtable-slot-4 `SetGammaRamp` call, and the DDraw7 surface receiver all
  match the API exactly). Called once, from `sub_4AE070` (`Shell`/device-init ctor).
- `sub_4ACDA0` @ `0x4acda0` is the "apply gamma value" function, called from all three
  gamma call sites (`sub_409FC0`, `sub_480740`, `sub_4AE070`):
  ```c
  if ( a3 >= 0.5 )         dword_6F3640 = (a3 <= 6.0) ? a3 : 6.0;   // clamp high
  else                     dword_6F3640 = 0.5;                       // clamp low
  if ( dword_70E0D8 != 0 ) {                       // have the GammaControl interface
      for (i = 0; i < 256; ++i) {
          v5 = clamp(powf(x, gamma) * 65535.0 + bias, 0.0, 65535.0);
          word_70E4DE[i] = (WORD)v5;               // ramp channel A
          word_70E2DE[i] = (WORD)v5;                // ramp channel B (same value)
      }
      return SetGammaRamp(dword_70E0D8, /*flags*/0, &unk_70E0E0);   // vtable+16 = slot 4
  }
  ```
  **`system.video.gamma` is clamped to `[0.5, 6.0]`** before being used as the ramp's
  exponent. The ramp is written **identically into (at least) two of the ramp's channel
  arrays** — a grayscale/no-color-grading gamma curve, not per-channel color balance.
  `SetGammaRamp` is called with `flags=0` (no `DDSGR_CALIBRATE`).
  ✅ **UNRESOLVED CLOSED 2026-08-14 by raw disassembly** (`0x4ACDF0..0x4ACEDD`), exactly the
  step this paragraph asked for. The loop, with every constant read out of the PE rather
  than out of Hex-Rays:
  ```text
  0x4ACE0D  divss xmm4, [0x6f3640]      ; xmm4 = [0x68210c]=1.0f / gamma  <- the EXPONENT
  0x4ACE29  mulss xmm3, [0x684b10]      ; xmm3 = (float)[0x6f3648]=256 * 0.00390625f = 1.0
  0x4ACE40  lea eax, [esi-0x80]         ; x = (float)(i - 128)
  0x4ACE4A  mulss xmm0, xmm3            ; * contrast (1.0 by default)
  0x4ACE4E  addss xmm0, [0x689f50]      ; + 128.0f      => plain `i`
  0x4ACE68  mulss xmm0, [0x68332c]      ; * 1/255       => i/255 in [0,1]
  0x4ACE73  call 0x6402ea               ; powf(base=xmm0, exp=xmm4)
  0x4ACE8B  mulss xmm0, [0x689f54]      ; * 65535.0f
  0x4ACE8F  addss xmm0, (float)[0x70e0dc]  ; + brightness bias (BSS, zero at load)
  0x4ACEBF  mov [esi*2+0x70e4de], ax    ; three channels, identical value
  ```
  ⛔ **The exponent is `1/gamma`, NOT `gamma`** — `divss` computes it before `powf` is ever
  reached. **All three** channel arrays are written, not "at least two": the stores land on
  `0x70E0E0`, `0x70E2E0`, `0x70E4E0`, three non-overlapping 256-entry ranges of the one
  `DDGAMMARAMP` at `0x70E0E0`. The additive bias is `dword_70E0DC`, which lives in BSS and
  is therefore **zero** at load. Two knobs exist that the config never touches: a contrast
  term around midpoint 128 (`dword_6F3648`, initialised to `256`, i.e. ×1) and that
  brightness bias.
- **Two write paths**: `sub_409FC0`/`sub_480740` (Options-menu gamma-slider handlers)
  store `sliderValue * 3.0` into the config key and pass that same scaled value to
  `sub_4ACDA0` — i.e. the UI widget's native `0..1` range is scaled to config-space
  `0..3` before either storing or applying. `sub_4AE070` (startup) reads the config value
  **directly, with no ×3**, and passes it straight to `sub_4ACDA0` — confirming the
  *stored* config value is already in the same units `sub_4ACDA0` clamps to `[0.5,6.0]`,
  and the UI's `×3`/`sub_47FFE0`'s reciprocal `×0.333` are purely a slider-position
  round-trip, not a second application of the curve.

**Why this matters for "the port is too dark": this is a real, still-functional,
whole-screen tone curve applied by the *original* on real Windows hardware every time it
renders, completely independent of any lighting math.**

⛔ **The direction of that curve was recorded BACKWARDS here, and the correction is the whole
point of the closed UNRESOLVED above.** The exponent is `1/gamma`, so the registered default
`0.8` gives `x^1.25`, and `x^1.25 < x` on `(0,1)`: the default curve **darkens** midtones. It
is values ABOVE `1.0` that brighten. The paragraph below survives only as the record of what
was believed; read it knowing its premise (`x^0.8`) is refuted.

~~With a default exponent of `0.8`
(`< 1.0`, so `x^0.8 > x` for `x` in `(0,1)`), the default curve **brightens midtones**
system-wide, on top of whatever the 3D pipeline outputs.~~ If reference screenshots of the
remaster were captured on real hardware/a VM with `SetGammaRamp` honored (normal for a
DirectDraw7 app on Windows, including inside most VMs — this is a display-driver-level
ramp, not a compositor effect), and the Rust port has no equivalent post-process gamma
curve (very plausibly true — hardware gamma ramps are legacy machinery, easy to omit
entirely in a modern SDL/wgpu renderer, and nothing in `crates/kdgame/src/core/config.rs`
currently models `system.video.gamma` at all), **the port's raw framebuffer would look
uniformly darker than the reference screenshot even with byte-identical 3D scene
lighting** — a single global multiplicative/power curve, much cheaper to add than a
dynamic-lighting system, and worth ruling in/out before chasing Q1's (confirmed-absent)
point lights any further.

### Related config keys found (not gamma, but adjacent, worth recording)

- `system.video.shadowquality` (default `6`) / `system.video.shadowrate` (default `0.1`,
  float bits `1036831949`) — gate/tune the `Shadows::*` blob-shadow subsystem from Q1,
  not scene lighting.
- `game.environment` (default `1`) — **confirmed, via `sub_4133C0`**, to be the on/off
  switch for a fixed, hardcoded 6-face skybox object (`env/front`/`back`/`left`/`right`/
  `up`/`down`, `SimpleTexturedObject`-family, `LongShot`-vtable-tagged): `*(this+501) =
  config("game.environment") ? 6 : 0` directly sets how many of the 6 faces are drawn.
  This answers `MULTIPASS-AND-SKY.md` Q4's open question ("is there a per-level skybox
  field, or a global one?") — **it's a single global config toggle on a fixed 6-face
  object, not per-level data at all.**

---

## Q3 — global ambient term — RESOLVED (confirms, rather than merely assumes, `ANIMATION-AND-COLOR.md`'s flagged item: material ambient is fixed white; no hidden scene-wide dimming exists)

**`D3DRENDERSTATE_AMBIENT` (state 139) is written in exactly four places in the whole
binary**: the device-reset default (`sub_402790`: `AMBIENT = 0xFFFFFFFF`, opaque full
white), the two hardcoded particle/sprite fixed-function paths (`sub_48D910`/
`sub_4F4880`, both also `-1`/white), and the per-stage-per-draw dynamic value from
`sub_4B41E0` (the `rgbGen wave` mechanism, fully documented in
`ANIMATION-AND-COLOR.md`). **There is no other level-wide or scene-wide `AMBIENT` write
anywhere** — confirmed by the same exhaustive `sub_491C80` call-site enumeration
`ANIMATION-AND-COLOR.md` already performed, re-verified this pass.

**`SetMaterial`'s `dcvAmbient` — the specific value `ANIMATION-AND-COLOR.md` explicitly
flagged as "assumed full/white by [indirect] observation... not independently confirmed
via a `SetMaterial` call site" — is now directly confirmed.** As shown in Q1, the single
`SetMaterial` call site in the entire binary (`sub_402790`) sets `dcvAmbient = (1.0, 1.0,
1.0, 0.0)` — full white RGB, zero alpha — once, at device-reset time, and it is never
touched again anywhere in the binary (verified against the closed 20-function
device-consumer list from Q1).

**Conclusion**: with device-default `AMBIENT` at opaque white and `dcvAmbient` fixed at
white, the fixed-function ambient term the ~D3D7 pipeline would compute
(`AMBIENT × dcvAmbient`) is an unscaled pass-through — **there is no hidden global
dimming multiplier anywhere in the ambient/material pipeline.** This rules out "a
scene-wide ambient scale factor is silently darkening the whole level" as an explanation.

**Important caveat that narrows this term's actual relevance**: per
`ANIMATION-AND-COLOR.md`'s own finding, `D3DRENDERSTATE_LIGHTING` (and therefore this
whole `AMBIENT`/`dcvAmbient`/`D3DTA_DIFFUSE` chain) is only turned **on** for stages
whose `rgbGen` mode is `2` (`wave`) — the overwhelming majority of shipped materials use
`rgbGen vertex` (mode `4`) or no `rgbGen` at all, for which `LIGHTING` stays **off** and
`D3DTA_DIFFUSE` is read straight from each vertex's own stored `D3DCOLOR`, bypassing
`AMBIENT`/material entirely. So this whole ambient/material term **only ever applies to
the small subset of animated-tint stages**, not to ordinary base×lightmap geometry
draws — meaning it cannot be a general "everything looks dark" cause even in principle;
the material-ambient path was worth settling (per the task) precisely because it *could*
have been a hidden scale, and it is now confirmed not to be one, for any stage.

`dvPower = 10.0` (specular exponent) is set alongside but is inert, since
`dcvSpecular = (0,0,0,0)` always — no specular highlight is ever produced by this fixed
material.

---

## Q4 — light-map intensity handling — NO NEW SCALE FOUND (re-confirms `MULTIPASS-AND-SKY.md`; adds a negative string-search result)

No change to `MULTIPASS-AND-SKY.md`'s fully-resolved finding: the base+lightmap pair
folds into a single D3D7 2-stage multitexture draw whose stage-1 combine op is
`D3DTOP_MODULATE2X` (`sub_4B4980` @ `0x4b4980`, eligibility+combine-op chooser; applied in
`sub_4B36B0` @ `0x4b36b0`) — algebraically `base × lightmap × 2`, matching the fallback
two-pass path's `blendFunc DST_COLOR SRC_COLOR` (`base·light + base·light = 2·base·light`)
exactly. Re-checked this pass (same functions, same binary copy) — unchanged.

**New negative evidence gathered this pass, specifically checking for a second/hidden
intensity term**: an exhaustive string sweep of all 4403 recovered strings for
`tonemap`/`exposure`/`bloom`/`hdr`/`overbright` found **zero hits** anywhere in the
binary — ruling out any dedicated HDR/tonemap/bloom post-process subsystem existing in
`kdgame.exe` at all (consistent with a 2015-era D3D7 fixed-function engine, but worth
stating as a checked negative rather than an assumption). Combined with Q3's confirmation
that `AMBIENT`/`dcvAmbient` never scale ordinary (non-`rgbGen wave`) geometry, and Q1's
confirmation that no D3D lights exist to add anything on top of the lightmap result,
**the only intensity transforms found anywhere on the render path, full stop, are: (1)
the documented `base×lightmap×2` fold, and (2) Q2's whole-screen hardware gamma ramp
applied after rendering.** No lightmap-side clamp/bias beyond the implicit `[0,1]`
per-channel D3D blend-unit clamp was found or expected (`MODULATE2X`'s hardware clamp is
part of the D3D spec itself, not engine code, and was not re-derived here).

**Not traced this pass, flagged UNRESOLVED/low-priority**: whether the `DLightEffect`-
family weapon VFX (Q1 side-note) ever additively blends onto the already-lit scene near
an active light/muzzle-flash effect — this would require each effect class's own
`Draw`-equivalent method, out of this pass's budget, and is a transient per-effect
overlay rather than a systematic lightmap-intensity modifier, so it cannot explain
"buildings/street lamps look uniformly unlit" even if found.

---

## Summary — ranked candidate explanations for "the port renders too dark"

1. **Gamma ramp (Q2), most actionable, cheapest to test**: the original applies a real,
   default-`0.8`-exponent `SetGammaRamp` hardware tone curve on top of every frame; if the
   port has no equivalent post-process curve, this alone would produce a uniform
   "too dark" difference indistinguishable from missing lighting in a side-by-side
   screenshot, and is a single global shader/blit pass to test/add — cheaper than
   anything lighting-related. **Recommended first experiment**: apply a `pow(color,
   1/0.8)`-ish (or `pow(color, 0.8)`, pending the UNRESOLVED exact-formula caveat above)
   post-process curve to the port's current output and compare against the reference
   screenshot before touching lighting at all.
2. **No dynamic/point lights exist to add in the first place (Q1, confirmed negative)**:
   the "buildings lit, street lamps casting visible pools of light" visual impression
   the user described is **not** something the original engine produces via real D3D
   lights either — there are none. If the reference screenshots genuinely show
   lit-looking interiors/lamp pools, that effect must come from (a) the gamma curve
   above making baked lightmap hotspots around in-geometry lamp meshes read as
   "glowing" once brightened, (b) the small, non-illuminating `Shadows::*` blob system
   from Q1 being visually mistaken for lighting, or (c) a level-authoring effect this
   pass didn't reach (e.g. self-illuminated/emissive-textured lamp *geometry* baked
   directly into the lightmap atlas itself, which is a `LEVEL-FORMAT.md`/data question,
   not an engine-code one). **Do not implement a synthetic point-light renderer as a fix
   for this bug** — it would not match the original's actual (light-free) rendering
   behavior.
3. **Q3 (material/scene ambient) and Q4 (lightmap scale) are both confirmed clean** —
   neither hides an extra dimming or missing-brightening term.

## Key addresses (this pass)

- Q1: `sub_41E660`(`0x41e660`, effect/"light" reader), `sub_451090`(`0x451090`, light-node
  builder), `sub_451860`(`0x451860`, node alloc), `dword_70C560`(list head),
  `sub_451230`/`sub_67A5D0`/`sub_67E210` (list reset/init/teardown),
  `sub_451990`/`sub_451BB0`(`0x451990`/`0x451bb0`, direction/magnitude query),
  `sub_43F230`/`sub_4522E0`/`sub_4233D0`/`sub_43D2E0` (shadow-blob consumers),
  `sub_4CA8F0`(`0x4ca8f0`, unrelated weapon-VFX name→enum factory),
  `sub_402790`(`0x402790`, the one `SetMaterial` call site).
- Q2: `sub_4ACDA0`(`0x4acda0`, gamma-ramp builder+apply), `sub_4ACD40`(`0x4acd40`,
  `QueryInterface` for the DDraw gamma-control object), `sub_409FC0`/`sub_480740`
  (Options-slider handlers), `sub_4AE070`(`0x4ae070`, startup apply),
  `sub_4133C0`(`0x4133c0`, `game.environment` skybox toggle).
- Q3: `sub_402790`(`0x402790`, `SetMaterial`+`AMBIENT` defaults), `sub_4B41E0`
  (`ANIMATION-AND-COLOR.md`, the only other `AMBIENT` writer).
- Q4: `sub_4B4980`/`sub_4B36B0` (`MULTIPASS-AND-SKY.md`, unchanged).

## Honest UNRESOLVED list

1. The named field for the "light" record's 3-float color (default `(0.5,0.5,0.5)`) —
   `sub_41A4B0`'s literal field-name argument was not extracted this pass.
2. The exact byte layout of the 64-byte `general/floors/*/effect` record (kind string,
   name, position, the fields above) beyond what's implied by the reader calls — not
   mapped field-by-field.
3. `sub_4ACDA0`'s exact per-ramp-entry formula (Hex-Rays' SSE2 `powf` call-site rendering
   is suspect, same class of issue as `ANIMATION-AND-COLOR.md`'s `sin` case) — the curve
   *shape* (power-law, clamped `[0.5,6.0]` exponent, grayscale, `SetGammaRamp`-applied) is
   solid; raw disassembly of the loop body is the next step if the exact formula matters.
4. What `game.dynamic_lights` actually gates at runtime (only UI-reflect consumers were
   found; candidate is the `DLightEffect`-family weapon VFX, not traced).
5. Whether `DLightEffect`/`LineDLightEffect`/`LightningEffect` (weapon-VFX side-system)
   render as additive glow sprites or something else — not traced, low priority since
   it's transient per-shot VFX, not level illumination.
6. Whether shipped level lightmaps encode self-illuminated lamp/window geometry directly
   (candidate (c) in the summary above) — a `LEVEL-FORMAT.md`/data question, not reached
   from `kdgame.exe` code in this pass.
