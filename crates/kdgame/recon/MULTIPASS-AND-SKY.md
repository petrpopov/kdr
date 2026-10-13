# kdgame.exe — multipass stage loop, `tcGen reflection`, `clampmap`, sky/background (recon)

Binary: `/Volumes/T7/Games/ParadiseCrackedRemaster/kdgame.exe` copied to
`/tmp/kdgame_m25recon.exe` (idalib venv, `.venv-ida/bin/python`). Builds on
`crates/kdgame/recon/SHADER-RENDER-STATE.md` (addresses `sub_4B36B0` @ `0x4b36b0`,
`sub_491C80/CC0/CE0/D30` render-state wrappers, the multi-stage depth rule). Answers Q1–Q5
of the M2.5 task, in that order; Q6 (`rgbGen`/wave) and Q7 (`tcMod`) are explicitly out of
scope for this pass (deferred, per instruction).

## Q1 — the multipass stage loop — RESOLVED (separate draw calls, with one hardware-multitexture fold-in for the lightmap pair)

> **Поправка 2026-10-13 (`docs/render-tcmod-and-uv-sets.md`).** `D3DTSS` 12 — это `ADDRESS`, не
> `TEXCOORDINDEX` (тот — 11). `TEXCOORDINDEX` ставит `sub_4B4A90` (`0x4B4AAC`): номер стадии
> устройства, так что сложенный на вторую стадию слой с картой читает второй набор UV (UV
> лайтмапа). Сложение не только для пары база+лайтмап: `sub_4B4980` смотрит лишь на пары
> `blendFunc`, в поставке на вторую стадию уходят 143 слоя с картой (грязь, отсветы).

**The draw-side call graph** (all four levels decompiled directly, addresses below):

```
sub_4B3AB0 @ 0x4b3ab0  (thiscall, "static object" draw path)
  for (i = 0; i < *(this+28) /* stage count */; i += sub_4B4020(...) + 1) ;

sub_4B3B10 @ 0x4b3b10  (thiscall, "instanced/transformed" draw path — takes a matrix array a9)
  for (i = 0; i < *(this+28); i += sub_4B40D0(...) + 1) { if (ret==-1) break; }

sub_496860 @ 0x496860  ->  sub_4B3900 @ 0x4b3900  (a different, "surface list" draw path)
  for (i = 0; i < *(a1+28); i += (something)+1) { ... sub_4B36B0(a1,i); ...; one Draw call; }
```

All three drivers share the identical shape: **iterate `i` over the material's stage array
(`this+28` = stage count, the same field `sub_4B36B0` bounds-checks `v3 >= *(this+28)` against),
call the per-stage "apply state" helper for stage `i`, then issue exactly one D3D draw call**
(`DrawPrimitiveVB`/`DrawIndexedPrimitiveVB`, called through the device vtable at `+124`/`+128` —
confirmed against the D3D7 vtable in `SHADER-RENDER-STATE.md`). `sub_4B4020` and `sub_4B40D0` both
literally call `sub_4B36B0((int)this, a7)` then, a few lines later, one `(*(vtable+124))(...)` or
`(*(vtable+128))(...)` call — nothing else executes between "apply stage state" and "draw" (raw
disassembly of `sub_4B36B0`'s own body confirmed below has no branch that itself issues a draw).

**`sub_4B36B0` @ `0x4b36b0` — the "apply stage `v3`'s state" function — always programs D3D
texture stage 0, never stage `v3`.** Raw disassembly (not just the decompiled C) of the two
`SetTextureStageState` sites inside it:
```asm
0x4b37a2  push  dword ptr [esi+edi*4+2F4h]   ; value  = blob[texcoordindex, stage v3]
0x4b37a9  push  0Ch                           ; type   = 12 = D3DTSS_TEXCOORDINDEX
0x4b37ab  push  0                             ; stage  = literal 0  <-- not edi(=v3)
0x4b37ad  call  sub_491CE0                     ; SetTextureStageState
```
and the call into `sub_4B4CF0` (COLOROP/ALPHAOP setup) is `mov ecx, esi; push 0; push edi; call
sub_4B4CF0` — arg order for this `__thiscall(this, a2, a3)` is `a2 = edi (=v3, used as `this+24*a2`
to index the per-stage sub-blob)`, **`a3 = literal 0`** (verified from the push order: `push 0`
first, `push edi` second, so the *last* push — `edi` — lands in the first stack slot `a2`, and the
*first* push — the literal `0` — lands in the second stack slot `a3`). Inside `sub_4B4CF0` @
`0x4b4cf0`, `a3` (=0) is the value forwarded as the *stage* argument to every one of its own
`SetTextureStageState` calls (`sub_491CE0(a3, 1, ...)` = COLOROP, `sub_491CE0(a3, 3, ...)` =
COLORARG2, `sub_491CE0(a3, 4, ...)` = ALPHAOP, `sub_491CE0(a3, 6, ...)` = ALPHAARG2 — matches
stock `D3DTEXTURESTAGESTATETYPE` numbering exactly, same convention `SHADER-RENDER-STATE.md`
already validated for `D3DTSS_TEXCOORDINDEX=12`).

**Conclusion: each material "stage" (texture layer) is drawn as its own separate draw call**,
always binding its texture/combine state to device texture stage 0 — this is genuine **multipass
compositing via the blend unit** (each pass blends onto the framebuffer per its own `blendFunc`),
**not** D3D7 multitexture stage-folding in the general case. This matches the census: 0-stage
materials (118 defs, presumably `nodraw`/collision-only) through 4-stage materials (48 defs) each
just mean "N sequential passes," bounded by `*(this+28)`, with no cap-related branching visible in
`sub_4B36B0`/`sub_4B3AB0`/`sub_4B3B10`/`sub_4B3900` — no `GetCaps`/`MaxSimultaneousTextures` check
gates this loop (the only `GetCaps`-adjacent strings in the binary are three
`CD3duDeviceNode::GetCapsAtVideoMode - ...` error strings, at `0x69af60`/`0x69afb0`/`0x69b000`,
which are unrelated: display-mode enumeration at device-creation time, not per-material stage
capping).

**Exception — one real 2-stage D3D7 multitexture fold, specifically for the base+lightmap pair.**
Back in `sub_4B36B0`, after applying stage `v3`'s state and drawing, there is a look-ahead at the
*next* stage `v9 = v3+1` (`sub_4B4CA0(v3+1)`), gated by a global flag `byte_6F37F1`:
```c
// sub_4B36B0 @ 0x4b36b0, tail (raw-disasm-verified control flow, decompiled labels renamed for clarity)
v8 = sub_4B4CA0(v3 + 1);              // resolve next stage index
v9 = v8;
if (this[4*v8+236]==3 && this[1836]<0) v10=1;      // "next stage is [some excluded kind]"
else { v10=0; if (sub_4B4980(v8)) v11=1; }          // sub_4B4980 = "can stage v8 be folded as a 2nd multitexture unit?"
if (byte_6F37F1 != 0 && v9 < this[28] && v11 && !v10) {
    sub_4B4BC0(v9, 1);
    sub_491CE0(1, 12, this[4*v9+756]);   // SetTextureStageState(stage=1, TEXCOORDINDEX, ...) for stage v9
    return 1;                             // outer loop does i += 1(this ret) + 1  => skips v9 entirely
}
sub_491CE0(1, 1, 1);   // SetTextureStageState(stage=1, COLOROP=1/DISABLE) -- turn stage 1 off
return 0;
```
i.e. **when eligible, the very next stage is folded into device texture stage 1 of the *same* draw
call, and the outer per-stage loop skips it** (`i += ret+1`, `ret==1` ⇒ `i` jumps by 2). When not
eligible, texture stage 1 is explicitly disabled (`COLOROP=1=D3DTOP_DISABLE`) and the next stage
draws on its own in the next loop iteration, through stage 0 as normal.

`sub_4B4980` @ `0x4b4980` is the eligibility+combine-op chooser for that fold. Concretely (raw
decompile, offsets relative to the *candidate stage*'s 6-dword sub-record `v4 = this+6*a2`):
```c
if (a2 > 4 || this[a2+199] != 0) return 0;                 // reject if flagged / index out of small range
if (this_byte[a2+99] != 0) { ... reject unless a narrow (v3,field26/27) combo matches ... }
if (v4[359] == 2 || v4[359] == 4) return 0;                // reject if candidate has its own rgbGen-lighting mode (see SHADER-RENDER-STATE colorop discussion below)
if (v4[389] == 2 || v4[389] == 4) return 0;                // ditto for alphaop
v7 = this[a2+32];
if (v7==2 && this[a2+27]==2) { v8=7;  goto APPLY; }   // v8=7=D3DTOP_ADD
if (v7==3 && this[a2+27]==9) { v8=5;  goto APPLY; }   // v8=5=D3DTOP_MODULATE2X
if (v7==6 && this[a2+27]==5) { v8=13; goto APPLY; }   // v8=13=D3DTOP_BLENDTEXTUREALPHA
if ((v7==1 && this[a2+27]==9) || (v7==3 && this[a2+27]==1)) { v8=4; goto APPLY; } // v8=4=D3DTOP_MODULATE
APPLY:
  sub_491CE0(1, 1, v8);   // stage 1 COLOROP = v8
  sub_491CE0(1, 4, 4);    // stage 1 ALPHAOP = 4 = MODULATE
  sub_491CE0(1, 3, 1);    // stage 1 COLORARG2 = 1 = D3DTA_CURRENT
  sub_491CE0(1, 2, 2);    // stage 1 COLORARG1 = 2 = D3DTA_TEXTURE
  return 1;
```
**Reading this against the census's dominant pattern** (`(one zero, map) -> (dst_color src_color,
$lightmap)`, i.e. base stage `blendFunc one zero` (opaque) followed by a lightmap stage
`blendFunc dst_color src_color`): `D3DBLEND_DESTCOLOR=9` and `D3DBLEND_SRCCOLOR=3` are exactly the
`this[a2+27]==9`/`v7==3` pair that selects `v8=5=D3DTOP_MODULATE2X` above — i.e. **the fold turns
the two-pass `(opaque base) + (dst_color·src_color blended lightmap)` into a single draw whose
stage-1 combine op is `MODULATE2X`, which is algebraically the same "base × lightmap × 2 overbright"
result** (consistent with the `kdr-lightmap-format` memory's "base×light×2 overbright multiply").
**This directly answers "how the lightmap stage participates":** for the overwhelmingly common
`map` + `map $lightmap` two-stage material, the engine does **not** always draw 2 passes — it draws
1 pass with a genuine D3D7 2-stage multitexture combine (stage 0 = base, stage 1 = lightmap,
`MODULATE2X`) whenever `sub_4B4980`'s narrow eligibility test passes, and falls back to 2 separate
single-texture passes (through stage 0 twice, stage 1 explicitly disabled) otherwise.

**`byte_6F37F1` is a fixed value, not a runtime device-caps check.** Its only two reads in the
whole binary are inside `sub_4B36B0` (`0x4b3809`) and `sub_4B3880` (`0x4b3897`, an unexamined
sibling — not decompiled in this pass, flagged below); **no write to it (by address, any function)
was found anywhere via `XrefsTo`, and its byte value baked into the loaded image is `1`** (i.e.
the fold path is unconditionally enabled as shipped — this binary was not built with it toggled
off). **UNRESOLVED, low priority:** whether some other build of this engine sets it to 0 (e.g. via
a config flag written through a pointer/indirect store `XrefsTo` can't see), and what `sub_4B3880`
@ `0x4b3880` does with the same flag (not decompiled here — quick follow-up: `DUMP_EAS=0x4b3880`).

**UNRESOLVED / not fully nailed down:**
- The exact semantics of `sub_4B4980`'s fields `this[a2+27]` and `this[a2+32]` (byte-sized,
  candidate-stage-relative) — they correlate strongly with the census's confirmed
  `blendFunc dst_color src_color` lightmap pattern (`27==9`⇔`DESTCOLOR`, `32==3`⇔`SRCCOLOR`) but
  these are **different struct offsets** from the confirmed per-stage `SRCBLEND`/`DESTBLEND` dword
  fields `this+4*v3+108`/`+128` established in `SHADER-RENDER-STATE.md` §2 — so this is read as "a
  compact secondary classification of the same blend factors," not verified to be a literal alias.
  Flagging the offset correspondence as inference, not confirmed struct layout.
- `this[a2+199]`/`this_byte[a2+99]` (the two early-reject checks in `sub_4B4980`) — not decoded;
  likely `nolightmap`/`animmap`-frame-count/`nomipmap`-type per-stage flags, not confirmed.
- Whether the fold generalizes beyond the base+lightmap pair (e.g. two ordinary non-lightmap
  stages that happen to share the same four `(v7, field27)` combinations) — the code has no
  lightmap-specific check by name, only by blend-factor-pair shape, so in principle it could
  trigger for any adjacent stage pair with a matching blend signature. Not measured against the
  corpus in this pass.
- `sub_4B3900`'s outer loop increment expression was not fully traced to confirm it also honors
  the same fold-skip (`sub_4B3900` calls `sub_4B36B0` directly inline rather than through
  `sub_4B4020`/`sub_4B40D0`, and its `for` increment is `i += (int)result + 1` where `result` comes
  from `sub_439FB0`, a buffer-allocation helper, not obviously the same `sub_4B36B0` return value —
  this driver may not use the fold-skip at all). **Next step:** re-read `sub_4B3900`'s full
  disassembly around the loop increment to confirm which draw path(s) get the multitexture fold
  and which always draw every stage separately.

Key addresses: `sub_4B36B0` (`0x4b36b0`), `sub_4B4CF0` (`0x4b4cf0`, COLOROP/ALPHAOP per stage-0),
`sub_4B4980` (`0x4b4980`, lightmap-fold eligibility+combine-op), `sub_4B3AB0`/`sub_4B4020`
(`0x4b3ab0`/`0x4b4020`, static-object per-stage draw), `sub_4B3B10`/`sub_4B40D0`
(`0x4b3b10`/`0x4b40d0`, instanced per-stage draw, per-instance `SetTransform` via `sub_491D30`),
`sub_496860`/`sub_4B3900` (`0x496860`/`0x4b3900`, surface-list draw path, not fully reconciled with
the fold-skip, see UNRESOLVED above), `byte_6F37F1` (`0x6f37f1`, fold-enable flag, `=1` as shipped).

## Q2 — `tcGen reflection` — RESOLVED (genuine D3D7 fixed-function `TEXCOORDINDEX`, camera/view space, no matrix, no CPU UVs)

**`sub_4B4A90` @ `0x4b4a90`** is the per-stage tcGen dispatcher, called from `sub_4B4BC0` (the
texture-bind function, itself called once per stage from `sub_4B36B0`/the lightmap-fold path — see
Q1). Full decompile (already minimal, reproduced verbatim modulo variable renames):
```c
BOOL __thiscall sub_4B4A90(_DWORD *this, int a2, int a3)  // a2=stage idx, a3=D3D device stage (0 or 1)
{
  int v3 = this[a2 + 199];              // per-stage tcGen-mode selector
  if ( v3 == 2 ) {
    sub_491CE0(a3, 24, 3);              // SetTextureStageState(a3, D3DTSS_TEXTURETRANSFORMFLAGS=24, D3DTTFF_COUNT3=3)
    sub_491CE0(a3, 11, 0x20000);        // SetTextureStageState(a3, D3DTSS_TEXCOORDINDEX=11, D3DTSS_TCI_CAMERASPACEREFLECTIONVECTOR=0x20000)
  } else if ( v3 == 3 ) {
    sub_491CE0(a3, 24, 2);              // D3DTTFF_COUNT2
    sub_491CE0(a3, 11, 196608);         // 0x30000 = D3DTSS_TCI_CAMERASPACEPOSITION
  } else {
    if ( v3 != 4 ) {
      sub_491CE0(a3, 11, a3);           // plain UV-set passthrough (D3DTSS_TCI_PASSTHRU(0) | stage index)
      return v3 != 0;
    }
    sub_491CE0(a3, 24, 2);              // D3DTTFF_COUNT2
    sub_491CE0(a3, 11, 0x10000);        // D3DTSS_TCI_CAMERASPACENORMAL
  }
  return v3 != 0;
}
```
This is a **direct, unambiguous match against the real `D3DTEXTURESTAGESTATETYPE`/`D3DTSS_TCI_*`/
`D3DTTFF_*` enum values** (`TEXCOORDINDEX=11`, `TEXTURETRANSFORMFLAGS=24`,
`D3DTSS_TCI_CAMERASPACENORMAL=0x10000`, `D3DTSS_TCI_CAMERASPACEREFLECTIONVECTOR=0x20000`,
`D3DTSS_TCI_CAMERASPACEPOSITION=0x30000`, `D3DTTFF_COUNT2=2`, `D3DTTFF_COUNT3=3`) — raw
disassembly of the one call site confirms the operands are literal immediates, not derived:
```asm
0x4b4af8: push 0Bh        ; type = 11 = D3DTSS_TEXCOORDINDEX
0x4b4afd: push 20000h     ; value = D3DTSS_TCI_CAMERASPACEREFLECTIONVECTOR
0x4b4b04: push esi        ; stage
0x4b4b05: call sub_491CE0
```
**Answering Q2 directly: `tcGen reflection` is `D3DTSS_TEXCOORDINDEX` set to
`D3DTSS_TCI_CAMERASPACEREFLECTIONVECTOR` (selector value `2` in the per-stage blob field
`this+a2+199`), paired with `D3DTSS_TEXTURETRANSFORMFLAGS = D3DTTFF_COUNT3`.** It is **not** a
texture-transform matrix and **not** CPU-computed UVs — it is the D3D7 fixed-function device
auto-generating the reflection vector per-vertex from the vertex normal and eye vector, entirely on
the device side. **Space: by the D3D7 API contract of this flag itself** (not something the exe
computes or a Quake3-family assumption) — `D3DTSS_TCI_CAMERASPACEREFLECTIONVECTOR` has the device
transform the vertex normal and eye/view vector into **camera/view space** (via the currently-bound
world/view transforms) before computing the reflection vector, then uses that as the (u,v,w) texture
coordinate; `COUNT3` tells the device to use all 3 generated components untouched (no perspective
divide/projection to 2D), consistent with sampling a 3D/cube environment map. No matrix contents to
recover — there is none; the "matrix" in the Q2 prompt's third option does not apply here.

**Confidence and scope of the inference:** the `reflection ⇒ selector 2` identification itself is
solid (this is the *only* place `D3DTSS_TCI_CAMERASPACEREFLECTIONVECTOR` appears anywhere in the
binary — single-owner evidence, no ambiguity about which D3D feature it is). What is **inferred, not
directly witnessed**, is the mapping of the *other three* `tcGen` keywords
(`enviroment`/`lightspot`/`sphere`) onto selector values `{other,3,4}` — the grammar-action call site
was not located (same structural limitation as `SHADER-RENDER-STATE.md`'s cull/blendFunc/alphaFunc
UNRESOLVED items: the ANTLR/PCCTS parser is only reachable via virtual dispatch). By the PCCTS token
declaration order (`T_ENVIROMENT, T_REFLECTION, T_LIGHTSPOT, T_SPHERE`, `SHADER-RENDER-STATE.md` §1)
assigning consecutive small integers starting at 1, `enviroment=1` (⇒ the pass-through/no-op branch,
`v3!=4` path), `reflection=2`, `lightspot=3` (⇒ `CAMERASPACEPOSITION`, plausible for a projected
spotlight "cookie"), `sphere=4` (⇒ `CAMERASPACENORMAL`, a crude 2-component sphere-map from the
transformed normal) is a clean, self-consistent fit — **flagged explicitly as inference by
declaration-order analogy**, not a decompiled dispatch table. `enviroment` mapping to the passthrough
branch specifically would mean **that keyword is presently a no-op** (same code path as an ordinary
`map`/`clampmap` stage with no `tcGen` at all) — interesting but unconfirmed.

**Per-stage field, not per-material:** the selector lives at `this + 24*stage + 199` (byte offset
`199` within each stage's 24-dword sub-record, matching the stride `sub_4B4CF0`/`sub_4B4980` already
use for other per-stage fields) — confirmed per-stage from the same evidence Q1 used for the
lightmap-fold eligibility check (`sub_4B4980`'s early reject `this[a2+199] != 0` uses the *same*
field to mean "this stage has any tcGen set, so it cannot be folded into the lightmap multitexture
combine" — internally consistent).

## Q3 — `clampmap` vs `map` addressing — RESOLVED (single combined `D3DTSS_ADDRESS`, per-stage; exact WRAP/CLAMP numeric values UNRESOLVED)

**Correction to `SHADER-RENDER-STATE.md`'s summary table**, which listed the field at
`this+4*v3+756` as "`SetTextureStageState(stage0, TEXCOORDINDEX=12, ...)`, offset confirmed,
semantics not deeply explored" — that labeling used the wrong D3D enum name for constant `12`.
Real `D3DTEXTURESTAGESTATETYPE`: `TEXCOORDINDEX=11`, `ADDRESS=12` (`D3DTSS_ADDRESS`, the legacy
*combined* U+V addressing-mode state, superseded by separate `ADDRESSU=13`/`ADDRESSV=14` in later
D3D versions but still valid/used here). Q2 above independently pins down the real `TEXCOORDINDEX`
call sites (type `11`, inside `sub_4B4A90`/`sub_4B4BC0`), which makes the type-`12` call in
`sub_4B36B0` unambiguous by elimination as well as by enum value:
```c
// sub_4B36B0 @ 0x4b36b0
sub_491CE0(0, 12, *(_DWORD *)(this + 4 * v3 + 756));  // SetTextureStageState(stage 0, D3DTSS_ADDRESS, blob[stage v3])
```
raw disassembly (already quoted under Q1) confirms `type=0x0C=12` and `stage=0` (literal) — this
executes **once per stage** (it's inside the per-stage state-apply function, called once per loop
iteration of the stage loop established in Q1), reading a **per-stage** blob field
(`this + 4*stage + 756`).

**Answering Q3: address mode is set via the single combined `D3DTSS_ADDRESS` state (not separate
`ADDRESSU`/`ADDRESSV` calls anywhere found), and it is per-stage, not per-material** — each stage's
own stored addressing value from its 24-dword sub-record. No other `SetTextureStageState` call with
type `12`, `13`, or `14` was found anywhere else in the binary (the full call-site enumeration for
`sub_491CE0` — done for Q1/Q2 above — turned up exactly one `type==12` site, in `sub_4B36B0`, and no
`type==13`/`14` sites at all), so this single call is the entire addressing-mode mechanism.

## Q4 — sky / background, and the "material name with no `.shader` definition" fallback — PARTIALLY RESOLVED

**No dedicated "sky" rendering code exists in `kdgame.exe`.** A full-binary string sweep (`strings`
over `/tmp/kdgame_m25recon.exe`, cross-checked against `idautils.Strings()`) found **zero** hits for
`sky`, `skybox`, `skydome`, or `backdrop` anywhere in the executable, and the PCCTS keyword-token
table recovered in `SHADER-RENDER-STATE.md` §1 (the full `T_*` list) has **no `T_SKY` token at all**
— this shader grammar has no dedicated sky/surfaceparam keyword, unlike Quake3's `surfaceparm sky`.
This is a solid negative result, not a gap in search effort.

**What the shipped data actually does instead: an ordinary six-face skybox drawn through the exact
same per-material draw pipeline as everything else (Q1).** `Data_unpacked/kdr_textures/Shaders.sys/
environment_new/sky_high.shader` (and sibling `sky_med.shader`/`sky_low.shader`) define six ordinary
materials named `env/front`, `env/left`, `env/back`, `env/right`, `env/up`, `env/down`, e.g.:
```
env/front
{  cull back  {    clampmap textures.sys/environment_new/sky_high/front.tga    }
	{ map textures/f_x/sky_right_light_1.tga; rgbGen wave invsawtooth 0 1 0.4 0.3; blendFunc ONE ONE }
	{ map textures/f_x/sky_right_light.tga;   rgbGen wave square     0 1 1.2 0.2; blendFunc ONE ONE }
}
```
i.e. a base `clampmap` face (opaque cube face texture) plus 1–2 **additively-blended** animated
cloud-glow layers (`blendFunc ONE ONE`, `rgbGen wave` — wave evaluator itself is Q6, out of scope
here). Nothing about these materials is special-cased anywhere in the code found in this pass — they
go through the identical `sub_4B36B0`/per-stage draw loop as any other 1–3-stage material. **This
means the sky is real geometry (a skybox mesh, presumably 6 quads) with ordinary materials, not a
shader-level or render-pipeline special case** — so a flat/black background in the port is most
likely a **level-loading/scene-assembly gap on the port side** (the skybox mesh and/or its
`env/front` etc. materials never getting instantiated into the scene), not a missing renderer
feature. **Handoff, not resolved in this pass:** confirming *how* a level references its skybox mesh
(is there a per-level "skybox" field in `.mllev`, or is it just ordinary placed-object/basis geometry
tagged with these material names?) is a level-data-format question, outside `kdgame.exe`'s own code —
see `LEVEL-FORMAT.md`/`ROOFS-AND-FLOORS.md` for that side, or grep the unpacked level data for which
(if any) levels actually reference `env/front`-family materials.

**The `groundfon` question, reframed per the corpus census: this engine does NOT fall back to
"load the texture of that name directly" for an undefined material name — it falls back to a named
placeholder *shader* (`"noshader"`), and if that's missing too, it throws a fatal exception.**
Traced the actual material-name→compiled-shader lookup, `sub_496EC0` @ `0x496ec0`:
```c
// sub_496EC0 @ 0x496ec0 (this = shader registry map, a2 = material name)
lowercase(a2) into a local string;
it = registry.find(lowercased_name);                    // sub_4B8960 = std::map-style find
if (it != registry.end())
    return it->mapped_value + 28;                        // HIT: normal path
// MISS:
log(1, "Graphpipe", &unk_689B1C, name);                   // warning, format string not decoded
it2 = registry.find("noshader");                          // literal fallback key, hardcoded string in the exe
if (it2 == registry.end())
    return 0;                                              // MISS on the fallback too -> null
return it2->mapped_value + 28;                             // else: use the shared "noshader" material
```
(raw evidence: the literal C++ string `"noshader"` is constructed and passed to the same
`sub_4B8960` map-find used for the primary lookup — `_STL::basic_string<...>::basic_string(v15,
"noshader", v10)` then `sub_4B8960(v15)` — i.e. it is looked up **in the very same shader registry**
as ordinary named materials, meaning `"noshader"` would have to exist as a real compiled `.shader`
definition somewhere for this fallback to succeed. A second string, `'noshader'` (with quotes, at
`0x6882cb`), is almost certainly the wording of a further log/error message for when even that
lookup misses.) **`sub_496EC0` returning 0 is fatal, not silent:** its only caller found in this pass,
`sub_496860` @ `0x496860`, treats a null return as unrecoverable — it builds an error string
(`"...>>>'"` + the material name, via `sub_404050`/`sub_404100`) and executes
`CxxThrowException(pExceptionObject, (_ThrowInfo *)&_TI3_AVCasusImprovisus__)` — a C++ exception of
class `CasusImprovisus` ("unforeseen case", Latin — a generic internal-error exception type, matching
the RTTI-derived class-name convention noted throughout this project's other recon docs). **So a
material name that resolves to neither itself nor `"noshader"` is a hard engine failure in the
original too, not a graceful placeholder.**

**Corpus check for `"noshader"`:** searched every `*.shader` file under
`Data_unpacked/kdr_textures/Shaders/` and `Shaders.sys/` (the two directories the working corpus
census already covers) for a `noshader` definition — **none found**. This has two possible readings,
not disambiguated in this pass: (a) the fallback shader is defined somewhere this recon didn't search
(a different pak/subdirectory, or registered directly by C++ code at startup rather than from a
`.shader` text file — not found as a code-registered default either, no evidence of that), or (b) in
the shipped game, every material name actually reachable from real level geometry does resolve on
the primary lookup, and the `"noshader"`/exception path is dead-in-practice safety code that a
correctly-authored corpus never exercises — which would mean a level face genuinely keyed to a
non-existent material name (like the census's `groundfon`) **should be expected to throw in the
original engine if it were ever hit**, and the fact that it apparently doesn't crash the shipped game
suggests the actual per-face material key stored in level data for those "groundfon-looking" surfaces
is *not* literally the string `"groundfon"` fed through this lookup — i.e. the census's `groundfon`
finding may be a texture-path artifact (as seen below) rather than a literal unresolvable shader-name
lookup key. **Concrete next step:** re-examine how the compiled level format (`.mllev` `general/
basis` face material index) actually stores/resolves a material reference for the specific faces the
census flagged in `suburbia_night`/`hall_temp`/`lift_temp` — whether it's a shader-name string fed to
`sub_496EC0` (this function) or a different, more direct texture-path reference that bypasses the
shader registry entirely. This is a level-format question (`LEVEL-FORMAT.md` territory), not further
resolvable from `kdgame.exe` code alone.

**Note — `groundfon.tga` (the texture) is real and heavily used, just never as a material named
`groundfon`.** `Data_unpacked/kdr_textures/Shaders/hall.shader` (and others) define ordinary materials
like `HM_Black2Shad`/`HL_Black2Shad` whose single stage is `map textures/surface/groundfon.tga` with
`tcMod scale 50.000 50.000`, `blendFunc ONE ZERO`, `surfaceParam nolightmap` — an opaque, heavily
tiled ground-shadow-blend texture. This confirms the texture file exists and is normal opaque ground
surface art; it does not by itself explain a material *name* `groundfon` with no shader block.

## Q5 — `blendfunc add`/`filter`/`modulate2x` shorthand expansion — NOT SETTLED (still UNRESOLVED; `blend` reconfirmed)

**Re-confirmed, not new:** `blendfunc blend ⇒ (SRCBLEND=D3DBLEND_SRCALPHA(5), DESTBLEND=
D3DBLEND_INVSRCALPHA(6))`, via the same two hardcoded fixed-function call sites
`SHADER-RENDER-STATE.md` §2 already found (`sub_48D910` @ `0x48d910`, `sub_4F4880` @ `0x4f4880`,
both re-decompiled in this pass, unchanged: `sub_491C80(19,5); sub_491C80(20,6);`).

**`add`/`filter`/`modulate2x` remain unresolved after three independent attempts in this pass, all
negative:**
1. **Raw `.rdata`/`.data` scan for a 4-entry `(SRCBLEND,DESTBLEND)` lookup table** indexed by the
   shorthand's declaration order (`T_ADD, T_FILTER, T_BLEND, T_MODULATE2X`) — searched every
   32-bit-aligned dword pair equal to `(5,6)` (the confirmed `blend` pair) across `.rdata`/`.data`/
   `.text` looking for a table where the neighboring entries would be `add`/`filter`/`modulate2x`.
   Four hits total (2 in `.rdata` at `0x6c7c84`/`0x6c7d04`, 2 in `.data` at `0x709e58`/`0x70bc1c`) —
   all sit inside unrelated string/RTTI/mixed data regions with no coherent 4-entry stride around
   them (verified by eye against the surrounding dwords). **No blend-factor table found.**
2. **The shorthand tokens compile to raw values entirely inside the (unreached) parser**, same
   structural wall as every other `SHADER-RENDER-STATE.md` UNRESOLVED item — the blob already stores
   plain `D3DBLEND` integers by the time `sub_4B36B0` reads them (`this+4*v3+108`/`+128`), so if
   `add`/`filter`/`modulate2x` are sugar resolved at parse time (most likely, given the parser is a
   from-scratch PCCTS grammar, not a runtime dispatch on a stored "shorthand kind" enum — no such
   enum field was found anywhere in the per-stage struct offsets touched by `sub_4B36B0`/`sub_4B4CF0`/
   `sub_4B4980`/`sub_4B4A90`/`sub_4B4B20`/`sub_4B4BC0`, all fully enumerated in Q1–Q3 above), there is
   **no separate runtime consumer to find at all** — the same limitation the existing document already
   flagged for `cull`/`alphaFunc`.
3. **Corpus-side circumstantial check** (not binary evidence, flagged as such): `Shaders.sys/
   effects.shader` line 26 reads `blendfunc add //blend` — a comment showing the author toggled
   between the `add` and `blend` forms for the same `fire_fly` effect stage at some point. This is
   *suggestive* that `add` and `blend` were considered interchangeable-ish visual choices for a
   glow/fire effect by whoever authored the content, but it is weak, non-binary evidence and does
   not by itself distinguish `add ⇒ (ONE,ONE)` from any other additive-ish pair — **not treated as
   confirmation**.

**Status: `add`/`filter`/`modulate2x` numeric expansions remain exactly as flagged in
`SHADER-RENDER-STATE.md` §2/§3 — an assumption by Quake3-family analogy
(`add⇒(ONE,ONE)`, `filter⇒(DESTCOLOR,ZERO)` or `(ZERO,SRCCOLOR)`, `modulate2x⇒(DESTCOLOR,SRCCOLOR)`),
explicitly not verified.** **Concrete next step** (same recommendation as that document, repeated
here because it's the honest answer, not a new idea): either (a) locate the parser's grammar-action
dispatch by resolving the vtable at `0x689a3c` to its owning class and enumerating its virtual
functions (per `SHADER-RENDER-STATE.md` §0's method, which did successfully find `sub_4973C0` this
way), or (b) settle it empirically — author a throwaway test material using `blendfunc add` against
a black-vs-white checkerboard background and compare its rendered result live (wine/Parallels) to an
explicit `blendfunc one one` version of the same material against the original
`PowerOfLawMissions`/`ParadiseCrackedRemaster` binary; repeat for `filter`/`modulate2x` against their
two candidate factor pairs each. This is the same empirical-settlement pattern
`SHADER-RENDER-STATE.md`'s winding-convention section used successfully for `cull back`/`front`.

## Q6 (play-test triage, 2026-07-29) — the "glued flat geometric shapes" sky/backdrop report

Manual play-test on `h_house` (native build, offscreen `level_capture` harness, low outward-looking
`KDR_CAPTURE_POSE`) reported large pale beige/white flat-filled quads over the city backdrop,
independent of zoom or level, "as if the picture were glued together wrong." Bisected by disabling
one suspect at a time and re-capturing (`crates/kdgame/tests/level_capture.rs`-style harness, scratch
test, not committed):

**Confirmed: the skybox (`Floor::Sky` draws).** Filtering every `Floor::Sky` draw out of the prepared
level before rendering removes 100% of the reported shapes at every camera pose that showed them
(`h_house`, poses `(25,30,3, yaw=0..45°, pitch=25°)`) — byte-identical to the flat `CLEAR` color where
the shapes were. Nothing else changes: filtering out every `tcGen reflection` stage OR every
`blendFunc ONE ONE` (additive) stage from the SAME level, at the SAME poses, produced pixel-identical
captures to the untouched baseline — neither mechanism is even present in the resolved skybox
material, confirmed directly against the shipped data: `h_house`/`china_town`'s own `Longshot` row
(`Scripts/levels.txt`) resolves to `shaders.sys/environment_new/down_city`, and
`down_city.shader`'s six `env/*` definitions are each a SINGLE opaque `clampmap` stage — no
`tcGen reflection`, no `$lightmap`, no additive stage at all.

**Root cause is NOT a rendering/geometry bug in this port's skybox — it is the shipped texture
content itself.** Three independent checks, all outside this port's own renderer:
1. The six cube faces are provably gapless and non-overlapping (`skybox.rs`'s own
   `front_and_right_faces_meet_at_a_shared_seam_without_mirroring` /
   `front_and_up_faces_meet_at_a_shared_seam_without_mirroring` tests assert exact shared-corner
   equality; re-confirmed by capturing straight up/down at `pitch=±85°`, which show clean, gapless
   face content, not the clear color a real gap would reveal).
2. The flat pale patches are present, pixel-for-pixel, in `textures.sys/environment_new/down_city/
   {front,up,back,left,right}.tga` when decoded by two tools entirely independent of this port's wgpu
   pipeline (macOS `sips` and ImageMagick `magick`) — visible as soft-edged blown-out
   "sky/backdrop-plane-showing-through-a-gap-in-the-modeled-foreground" patches in the corners of
   several faces, exactly matching the play-test screenshots' description and position. The SAME
   patches, in the SAME positions, are already present in `Front.tga.old`/`Up.tga.old` — a 256×256
   TGA timestamped 14-Jan-2001 bundled alongside the active 1024×1024 file — i.e. years before any
   KDR/Remaster texture upscale. This is original 2001-era establishing-shot art, not something this
   port or the Remaster's upscale introduced.
3. Adjacent faces' content does not form one continuous panorama at their shared edge (cropped
   edge-strip comparisons: `front`'s right edge against `right`'s left edge, mirrored, and against
   `left`'s left edge — none connect; even the ground-to-sky horizon sits at a different image row in
   each face). The SAME non-continuity is present in the untouched, binary-identical stock ВЗ:ПИ 1.64
   engine's own equivalent asset (`Textures.sys/Environment/high_city/*.DDS`, extracted from
   `/Volumes/T7/Games/PowerOfLawMissions/Data/Res.pak`, password `<пароль ВЗ, см. kdr-recon/PASSWORDS.md>` —
   the ORIGINAL password, not KDR's patched one) — so each face was always an independently rendered
   per-direction establishing shot, never a sliced continuous cubemap, in the original game too.
   Recon Q4 above already established there is no dedicated sky-rendering code in `kdgame.exe` — a
   skybox is six ordinary materials through the normal per-material draw path — so the original
   engine would render this exact same non-seamless art the exact same way given an unobstructed
   view of two adjacent faces.

**`tcGen reflection`'s sign convention was independently re-derived (not just assumed) while
investigating suspect 2, and found consistent with the real Direct3D7 definition.** MSDN's
`D3DTSS_TCI_CAMERASPACEREFLECTIONVECTOR` generates `R = 2·(N·E)·N − E` (`E` = unit vector from the
vertex TO the eye). `reflection.wgsl`'s `reflect(incident, normal_view)` with
`incident = normalize(position_view)` (unit vector FROM the eye TO the vertex, i.e. `incident = −E`)
expands to `incident − 2·(normal·incident)·normal = −E − 2·(N·−E)·N = 2·(N·E)·N − E = R` — algebraically
identical. This does not settle "which two of the three generated components a 2D stage samples"
(still unresolved, per Q2 above), but the sign/formula half of the "documented assumption" this
module's own doc comments flag is now cross-checked against the D3D7 spec, not just against
Quake3-family analogy. Measured separately, the practical effect of the one nearby `tcGen reflection`
window material reachable from a play-test-style pose (`h_house`'s `hhb2window_1shad`, blend
`DST_COLOR SRC_COLOR`) is a subtle multiplicative tint (max per-channel delta 12/255 at that pose,
mostly invisible against this level's night lighting) — not a dramatic flat patch — additional
evidence (alongside the byte-identical bisection above) that reflection is not implicated in this
specific report.

**No code change made.** Every angle checked (face gaps/overlap, extent, up/down assignment, seam
math, reflection sign convention) came back correct or not implicated; the reported shapes are a
faithful reproduction of pre-existing skybox art.

**Skybox provenance, checked in the same pass:** every shipped level's `Longshot` row resolves to
`shaders.sys/environment_new/<set>` (never plain `environment`), and every `environment_new/<set>`
`.shader` references the lowercase, unsuffixed texture name (e.g. `front.tga`), which on disk is
always the 1024×1024 upscaled TGA — never the smaller `<Name>_.tga`/`<Name>.tga.old` siblings some
sets also carry. Stock ВЗ:ПИ 1.64 (`/Volumes/T7/Games/PowerOfLawMissions`) ships NO
`environment_new` anywhere in its `.pak`s at all — only `Textures.sys/Environment/*` (capital E, no
`_new`) as 512×512 DXT1 `.DDS` — and its own `Scripts.pak` `levels.txt` (the original ~16-level
Power-of-Law-Missions campaign) references only that plain `environment` set. KDR's merged
`levels.txt` still carries every one of those original rows unchanged at the bottom of the file
(pointing at `environment/*`, some of whose sets — e.g. `environment/low_city`, `environment/
sky_city` — have no `environment_new` counterpart and are not reachable from any of the 32 shipped
KDR maps), and adds new rows for its own 30 real levels, all of which point at the new
`environment_new/*` set instead. `down_city` (the set actually implicated in this report, used by
`h_house`/`china_town`/`cityhall`/etc.) has no stock-1.64 counterpart at all — it is
KDR/Remaster-exclusive. `High_City` exists in both (stock: 512² DXT1; KDR: 1024² TGA) and is the same
composition just resampled and recolored (blue-ish in stock, green-ish in KDR), confirming the
upscale resampled existing captures rather than replacing the art outright.
