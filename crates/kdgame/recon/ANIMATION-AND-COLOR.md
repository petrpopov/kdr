# kdgame.exe — `rgbGen`/`alphaGen`/`tcMod`/`zbias` recon (M2.6)

Binary: `/Volumes/T7/Games/ParadiseCrackedRemaster/kdgame.exe` copied to `/tmp/kdgame_m26recon.exe`
(idalib venv, `.venv-ida/bin/python tools/ida_dump.py`, plus three small ad-hoc idalib scripts for
raw-disasm/xref work `ida_dump.py`'s env-var interface doesn't expose — those scripts were written
to `/tmp` and are not part of this repo). Builds directly on `SHADER-RENDER-STATE.md` (render-state
wrappers `sub_491C80/CC0/CE0/D30`, the per-stage 4308-byte `VShader` blob, offsets `+40`/`+74`/`+80`/
`+100`/`+108`/`+128`/`+148`/`+156`/`+176`/`+196`) and `MULTIPASS-AND-SKY.md` (the per-stage draw
loop `sub_4B36B0`, `sub_4B4CF0`, `sub_4B4980`, `sub_4B4A90`, tcGen). Every claim cites the function
VA it came from; anything not directly witnessed is marked **UNRESOLVED**.

**Major new find this pass, load-bearing for Q1/Q4/Q5 and for correcting three items the prior two
docs had flagged UNRESOLVED:** `sub_4B2E00` @ `0x4b2e00` — previously described in
`SHADER-RENDER-STATE.md` §0 only as "the `VShader` copy-constructor, `memcpy`s a 4308-byte template" —
is actually **the shader compiler's own back end**: it walks the ANTLR-parsed intermediate struct
(`Src`, 856 bytes/stage, stage array starting at `Src+704`) stage-by-stage and writes the *translated*
D3D-ready values into the runtime blob. This is the "parser → blob" link every one of
`SHADER-RENDER-STATE.md`'s "grammar-action call site not reachable" UNRESOLVED items was looking for —
found this pass simply by re-reading a decompile already sitting in `recon/raw/sub_4B2E00.c` from a
prior session with the actual question in mind, not from a new dump. Its full body is at
`crates/kdgame/recon/raw/sub_4B2E00.c` (327 lines); relevant excerpts are quoted per-question below.

---

## Q1 — `rgbGen wave` — RESOLVED (formula, time source, and device path all confirmed)

**The wave evaluator is `sub_4B4340` @ `0x4b4340`** (`__cdecl double sub_4B4340(int func, float *params, float time)`,
`params[0]=base`, `params[1]=amp`, `params[2]=phase`, `params[3]=freq`). Full body (already minimal):

```c
double __cdecl sub_4B4340(int a1, float *a2, float a3)   // a1=func, a2=&{base,amp,phase,freq}, a3=time
{
  float v3;
  v5 = a2[0]; v6 = a2[1];                 // v5=base, v6=amp
  switch (a1) {
    case 1: v3 = sinf(...);      break;   // args garbled by SSE codegen in Hex-Rays; not needed for Q1 (unused in corpus)
    case 2: v3 = (fabsf(fmodf(a2[3]*a3 + a2[2], 1.0f/a2[3]) - (1.0f/a2[3])*0.5f) / ((1.0f/a2[3])*0.5f)) * 2.0f - 0.5f; break;
    case 3: v3 = 2.0f * (fmodf(a2[3]*a3 + a2[2], 1.0f/a2[3]) <= (1.0f/a2[3])*0.5f) - 1.0f; break;
    case 4: v3 = fmodf(a2[3]*a3 + a2[2], 1.0f/a2[3]) / (1.0f/a2[3]); break;
    case 5: v3 = 1.0f - fmodf(a2[3]*a3 + a2[2], 1.0f/a2[3]) / (1.0f/a2[3]); break;
    default: v3 = 1.0f; break;
  }
  return v3 * v6 + v5;   // result = shapeValue * amp + base
}
```

**Shape identification is by the code's own arithmetic shape, not by guessed correspondence to
Quake3's table order** (the census's shipped functions are `triangle`(136)/`square`(73)/
`invsawtooth`(12); `sin`/`sawtooth` are 0-occurrence in the corpus but the code paths exist):
- **case 3 = `square`**: with `P = 1/freq`, `raw = freq·time + phase`, `m = raw mod P`: outputs
  **exactly `+1` for `m ≤ P/2`, `−1` otherwise** — a clean symmetric step function in `[−1,+1]`.
  Unambiguous by shape.
- **case 2 = `triangle`**: same `m`; outputs **`(|m − P/2| / (P/2)) · 2 − 0.5`**, a linear ramp
  up/down between `+1.5` (at `m=0` and `m=P`) and `−0.5` (at `m=P/2`) — peak-to-peak amplitude `2`,
  centered at `0.5`. **Not symmetric about 0** the way `square` is — this engine's own triangle
  shape carries a `+0.5` DC offset baked into the formula itself, not a Quake3-table convention.
  Reported exactly as decompiled; do not "correct" it toward a zero-centered assumption.
- **case 5 = `invsawtooth`**: outputs **`1 − (m/P)`**, a linear ramp from `1` down to `0` once per
  period. Unambiguous by name/shape (case 4, `1 − case5`, is the un-inverted `sawtooth`, 0 shipped
  uses, included for completeness since it's the same code block).
- **case 1 (`sin`)**: present in the switch (calls a `sinf`-family function) but its exact argument
  expression is unrecovered — Hex-Rays garbled the SSE2 call site (`_libm_sse2_sinf().m128_u32[0]`
  with no visible operand). **Not chased further: `sin` has 0 occurrences in the shipped corpus**, so
  this is out of Q1's scope (only `triangle`/`square`/`invsawtooth` were asked for) — flagged
  **UNRESOLVED, low priority** with a concrete next step (raw disasm of `0x4b4340`'s case-1 block) for
  whoever needs it later.

**Final combine, all five cases**: `result = shapeValue(func, phase, freq, time) * amp + base` — i.e.
`amp`/`base` are applied identically regardless of shape, exactly as the census's parameter-order
assumption (`wave <func> <base> <amp> <phase> <freq>`) already guessed. **No clamp of any kind inside
`sub_4B4340` itself** — clamping to a valid color byte happens one level up, in the caller (next
section), not here.

**Time source: `dword_70D960`, a `float`, in `float SECONDS`, monotonically increasing, pausable.**
Found by dumping every xref to this address and reading the two functions that ever write it
(`sub_4920E0` @ `0x4920e0`, `sub_4921E0` @ `0x4921e0`) against the ~150 read sites scattered across
essentially the whole game-logic segment (weapon timers, AI, `sub_4B3C80`'s tcMod matrix builder —
next section — and this wave evaluator):
```c
// sub_4920E0 @ 0x4920e0 — one-time RDTSC calibration at startup
dword_70D960 = 0;
... SetThreadPriority(HIGHEST); Sleep(1); t0=__rdtsc(); Sleep(100); t1=__rdtsc(); SetThreadPriority(restore);
flt_70D964 = (float)(10 * (t1 - t0));      // ticks measured over 100ms, ×10 = calibrated ticks-per-SECOND
qword_70D968 = __rdtsc();                  // baseline for the per-frame update below

// sub_4921E0 @ 0x4921e0 — called every frame (150+ call sites across the exe read dword_70D960 downstream)
now = __rdtsc();
delta = now - qword_70D968;
qword_70D968 = now;
if (byte_70D970 == 0)                       // pause/freeze gate — 0 = running
    dword_70D960 += (float)delta / flt_70D964;   // += elapsed SECONDS since the previous call
```
This is a real RDTSC-calibrated wall-clock accumulator (not `GetTickCount`/`timeGetTime` — confirmed
absent as imports; the only `QueryPerformanceCounter` caller in the whole binary, `sub_640701`, is
just the CRT's `__security_init_cookie`, unrelated). **Units are seconds**, and animation genuinely
**freezes when `byte_70D970` is set** (a pause flag) — worth carrying into the port's own clock model
if it isn't already.

**Device path — `D3DRENDERSTATE_AMBIENT` (139), NOT vertex-color, NOT `TEXTUREFACTOR`, set fresh per
stage per draw call.** The caller chain: `sub_4B4020`/`sub_4B40D0`/`sub_4B3900` (the three per-stage
draw drivers from `MULTIPASS-AND-SKY.md` Q1) each call `sub_4B41E0` unconditionally, once per stage,
right after `sub_4B36B0`:
```c
// sub_4B4020 @ 0x4b4020 (one of the three drivers; the other two are the same shape)
v9 = sub_4B36B0(a7);                        // apply this stage's render state (MULTIPASS-AND-SKY.md)
v10 = sub_4B41E0(this + 24*a7 + 1436, this + 24*a7 + 1556, dword_70D960);  // rgbGen block, alphaGen block, time
sub_491C80(139, v10);                       // D3DRENDERSTATE_AMBIENT = v10
... DrawIndexed/DrawPrimitiveVB ...
```
`sub_4B41E0` @ `0x4b41e0` (`__cdecl int sub_4B41E0(int *rgbGenBlock, int *alphaGenBlock, float time)`):
```c
v3 = -1;                                              // default: opaque white (0xFFFFFFFF)
if (*rgbGenBlock == 2) {                              // rgbGen MODE == 2  ("wave" — see below)
    val = sub_4B4340(rgbGenBlock[1], rgbGenBlock+2, time);   // funcSelector, &{base,amp,phase,freq}, time
    byte = clamp_round(val * 255.0f, 0, 255);
    v3 = byte | (byte<<8) | (byte<<16);               // packed as a GRAYSCALE RGB (R=G=B=byte)
}
if (*alphaGenBlock != 2) return v3 | 0xFF000000;       // alphaGen not "wave" -> force alpha=0xFF, done
alphaVal = sub_4B4340(alphaGenBlock[1], alphaGenBlock+2, time);
alphaByte = clamp_round(alphaVal * 255.0f, 0, 255);
return (alphaByte>=0 && alphaByte<=255) ? (v3 | (alphaByte<<24)) : v3;   // OR the alpha wave's byte into bits 24-31
```
So **`rgbGen wave`'s three (base/amp/phase/freq) parameters feed `sub_4B4340`, whose `[0,1]`-ish
result is scaled ×255, clamped to a byte, and replicated across R,G,B — a single uniform grayscale
tint for the whole stage, not a per-vertex color** — then written to `D3DRENDERSTATE_AMBIENT`.
Confirmed by an independent constant-argument scan of every `sub_491C80` (`SetRenderState`) call site
in the binary: **the only three call sites that ever set state 139 (AMBIENT) with a literal are the
two device-reset defaults (`sub_402790`: `AMBIENT=-1`) and the two hardcoded particle paths
(`sub_48D910`/`sub_4F4880`, not shown, also `-1`); every other AMBIENT write in the whole exe — three
of them, one per draw driver (`sub_4B3900`/`sub_4B4020`/`sub_4B40D0`) — is this dynamic,
per-stage-per-draw `sub_4B41E0` result.** AMBIENT is not touched anywhere else.

**Why AMBIENT and not vertex color or TEXTUREFACTOR — the missing piece is `D3DRENDERSTATE_LIGHTING`.**
`sub_4B4CF0` @ `0x4b4cf0` (already partly documented by `MULTIPASS-AND-SKY.md`; full body, this pass):
```c
// this + 24*stage byte offset; +1436(=+359 dwords)=rgbGen mode, +1556(=+389 dwords)=alphaGen mode
if (rgbGenMode == 2)      { COLOROP=MODULATE(4);  COLORARG2=DIFFUSE(0); lighting=1; }
else if (rgbGenMode == 4) { COLOROP=MODULATE(4);  COLORARG2=DIFFUSE(0); /* lighting untouched */ }
else                      { COLOROP=SELECTARG1(2); }
if (alphaGenMode == 2)      { ALPHAOP=MODULATE(4); ALPHAARG2=DIFFUSE(0); lighting=1; }
else if (alphaGenMode == 4) { ALPHAOP=MODULATE(4); ALPHAARG2=DIFFUSE(0); }
else                        { ALPHAOP=SELECTARG1(2); }
sub_491C80(137, lighting != 0);   // D3DRENDERSTATE_LIGHTING
```
**Mode `2` = `wave`, mode `4` = `vertex`** (identified purely by behavior, cross-checked against the
census's "only `wave` and `vertex` ever appear" finding — no `identity`/`lightingDiffuse` shipped, so
there was nothing to confuse these two with): when mode is `2` (`wave`), `D3DRENDERSTATE_LIGHTING` is
turned **on** for that stage, so the D3D7 fixed-function T&L pipeline computes the "current diffuse
color" from `AMBIENT × material-ambient-reflectance` (plus any active lights — none are active for a
2D screen-space material stage) rather than from the vertex's own stored diffuse component; that
computed color is what `COLORARG2=D3DTA_DIFFUSE` then reads and multiplies onto the texture. **This is
why `sub_4B41E0` writes `AMBIENT` instead of touching any vertex buffer**: turning on `LIGHTING` with a
fresh `AMBIENT` value each draw is a cheap way to apply one uniform animated tint to a whole stage's
draw call without touching per-vertex data at all. (The material's own ambient-reflectance property —
`SetMaterial`'s `dcvAmbient` — was not located in this pass; assumed full/white by the fact that the
`sub_4B41E0` grayscale-byte value visibly reaches the final rendered tint in this engine's shipped
content, i.e. nothing is scaling it down further downstream that this pass observed. Flagged as an
**assumption**, not independently confirmed via a `SetMaterial` call site.)

**Bottom line for Q1**: `rgbGen wave` ⇒ per-draw `D3DRENDERSTATE_AMBIENT` (a uniform grayscale-plus-
alpha byte, recomputed every draw call from `sub_4B4340`'s waveform value at the current
`dword_70D960` game-clock time) **plus** `D3DRENDERSTATE_LIGHTING=1` for that stage, consumed via
`COLORARG2/ALPHAARG2 = D3DTA_DIFFUSE`. Not vertex color, not `TEXTUREFACTOR`.

---

## Q2 — `rgbGen vertex` / `alphaGen vertex` — RESOLVED (mechanism); `+24` field correspondence STRONG INFERENCE, not fully end-to-end traced

**Mode `4` = `vertex`** (established above by elimination/behavior). For mode `4`, `sub_4B4CF0` sets
`COLOROP=MODULATE`/`COLORARG2=D3DTA_DIFFUSE` **without** turning `D3DRENDERSTATE_LIGHTING` on for that
branch, and — critically — `sub_4B41E0` (Q1) has **no `mode==4` case at all**: its `if (*rgbGenBlock
== 2)` / `if (*alphaGenBlock != 2)` checks both fall through for mode `4`, so `sub_4B41E0` returns
plain **opaque white (`0xFFFFFFFF`)** for `AMBIENT` and never calls the wave evaluator. With
`LIGHTING` off and `AMBIENT` forced to a no-op white, `D3DTA_DIFFUSE` under the D3D7 fixed-function
pipeline resolves to **the vertex's own supplied `D3DCOLOR` diffuse component, verbatim, from the FVF
vertex buffer** — no lighting equation, no per-draw uniform override. **This is exactly what "vertex"
should mean**: the color comes from each vertex's own stored color, not a shader-computed or per-draw
uniform value. Confirmed for both `rgbGen vertex` (RGB channels via `COLORARG2`) and `alphaGen vertex`
(alpha channel via `ALPHAARG2`, same mechanism, same mode value `4`) — this also explains why the
census found `alphaGen` is *only ever* `vertex` in the shipped corpus and never `wave`: the two
directives share one code path and one blob-field pair (`rgbGen` fields at `+359..+364` dwords,
`alphaGen` fields at `+389..+394` dwords per stage, confirmed identical-shape in `sub_4B2E00`'s
compiler, see the introduction above), so nothing about the mechanism would have prevented `alphaGen
wave` from working if content had used it — it just never does.

**Which vertex format, and does the port's `general/basis` `+24` field carry this color — STRONG
INFERENCE, explicitly flagged as not fully traced end-to-end.** For `D3DTA_DIFFUSE` to mean anything
at all, the FVF this engine uses for these draws must include `D3DFVF_DIFFUSE` (a packed 32-bit ARGB
`D3DCOLOR` per vertex) — that is simply what the flag *is* in the real Direct3D7 API, not an
assumption specific to this engine. The on-disk `general/basis` vertex record
(`crates/kdgame/src/level/basis.rs`, corroborated in this repo by `sub_40EF70` @ `0x40ef70`,
`recon/raw/sub_40EF70.c`: three `istream::read` calls of `12+12` bytes then **one 4-byte read**, then
`8+8`) has **exactly one 4-byte, non-float-triple field in the whole 44-byte layout**: the packed `u32`
at byte offset `+24`, sitting immediately after `position`(12)+`normal`(12) and before the two UV
pairs — the only candidate of the right size and the only field the port currently carries
"uninterpreted." **This strongly suggests `+24` is exactly the `D3DCOLOR` diffuse component
`rgbGen vertex`/`alphaGen vertex` read** — right size (4 bytes), right position (a lone scalar between
the geometric attributes and the two UV sets, a very natural FVF member order:
`XYZ, NORMAL, DIFFUSE, TEX1, TEX2`), and right semantic role (nothing else in the format could be a
per-vertex color). **What this pass did *not* do**: trace the actual code that copies `general/basis`
vertices from the loaded in-memory array (`sub_418890`'s `a2+72` array, populated directly by
`sub_40EF70`'s `istream::read` calls — i.e. there may be *no separate build step*; the loaded array
itself, per `basis.rs`'s own doc comment "it is what the original renders the world from," may double
as the D3D vertex buffer memory) into an actual `IDirect3DVertexBuffer7` / `CreateVertexBuffer(FVF=...)`
call with the FVF flags spelled out in the disassembly. That call site was not located in this pass —
**concrete next step**: search `kdgame.exe` for `CreateVertexBuffer`-vtable calls (D3D7 vtable slot 8,
byte offset `0x20`) near wherever `general/basis` geometry gets bound for drawing, and confirm the FVF
literal includes `D3DFVF_DIFFUSE (0x40)`. Per the task's explicit instruction: **flagging this
explicitly as the requested finding, with the confidence level stated honestly** — the
correspondence is structurally about as clean as it can be without that last link, but is not a
byte-traced confirmation from disk field to GPU draw call.

---

## Q3 — `tcMod scroll` / `tcMod rotate` — RESOLVED (formula, time source, device path, composition with `scale`)

> **Поправка 2026-10-13 (`docs/render-tcmod-and-uv-sets.md`).** Вывод ниже о `scale` («запекается
> в UV, в `sub_4B3C80` его нет») неверен: case 2 `sub_4B3C80` (`0x4B3E9A`) и есть `tcMod scale`
> (`sub_4FA280`: токен `T_SCALE` = 84 → тип 2) — масштаб вокруг центра UV, запись той же цепочки,
> что `rotate`/`scroll`, в порядке файла.

**Genuine D3D7 texture-transform matrix (`SetTransform` + `TEXTURETRANSFORMFLAGS`), not CPU UV
mutation — confirmed by raw disassembly, not just the decompile.** `sub_4B4B20` @ `0x4b4b20` is the
per-stage tcMod dispatcher (called from `sub_4B4BC0`, the texture-bind function, itself called once
per stage from `sub_4B36B0`/the lightmap-fold path per `MULTIPASS-AND-SKY.md`):
```c
BOOL __thiscall sub_4B4B20(_DWORD *this, int a2 /*stage*/, int a3 /*device stage 0 or 1*/)
{
  int v3 = this[a2 + 204];                 // per-stage tcMod-entry COUNT (0 = no dynamic tcMod)
  if (v3 != 0) {
    sub_4B3C80(dword_70D960, a2, &unk_70E7B0);      // build the composed matrix (time, stage, &out)
    sub_491CE0(a3, 24, 2);                          // D3DTSS_TEXTURETRANSFORMFLAGS = D3DTTFF_COUNT2
    sub_491D30((a3 != 0) + 16, &unk_70E7B0);        // SetTransform(TEXTURE0 or TEXTURE1, &matrix)
    return v3 != 0;
  } else {
    sub_491D30((a3 != 0) + 16, off_6F32A0);         // no dynamic tcMod: set the IDENTITY matrix instead
    return false;
  }
}
```
Raw disassembly of the call into `sub_4B3C80` (needed because Hex-Rays' own decompiled signature for
`sub_4B3C80` looked like `__thiscall(this, float, int, float*)`, which did not match this call site's
apparent 3-argument shape until checked at the instruction level):
```asm
0x4b4b43: movss   xmm0, dword_70D960     ; load the game clock (seconds) — same global as Q1's wave time
0x4b4b4b: push    offset unk_70E7B0      ; 4th arg (rightmost, pushed first): &outMatrix
0x4b4b50: push    edx                    ; 3rd arg: stage index
0x4b4b51: push    ecx                    ; 2nd arg: material-blob 'this' (sub_4B3C80 is NOT really
                                          ;   thiscall despite Hex-Rays' label — it's a 4-arg call
                                          ;   with the "this-like" blob pointer passed on the stack)
0x4b4b52: movss   [esp], xmm0            ; 1st arg (leftmost, ends up at [esp+0]): TIME, written
                                          ;   directly into the reserved slot instead of a `push`
0x4b4b57: call    sub_4B3C80
```
So **`sub_4B3C80`'s real first argument is the game-clock time in seconds — the same
`dword_70D960` global Q1's wave evaluator uses** — confirming tcMod scroll/rotate and rgbGen wave
share one time source.

**`sub_4B3C80` @ `0x4b3c80`** walks up to `this[stage+204]` chained tcMod entries (6 floats/dwords
each, starting at `this + 30*stage + 212`), switching on each entry's kind (offset `−3` relative to
the entry pointer) and composing (`sub_4B64C0` = 4×4 matrix multiply) onto an accumulator initialized
to identity (`qmemcpy(&dword_70E7F8, off_6F32A0, 0x40)`, `off_6F32A0` = the identity-matrix constant
reused by the "no tcMod" branch above too):

- **`rotate` (case 1)**:
  ```c
  angle = (entry.speed * time) * 3.1415927f * 0.0055555557f;   // 0.0055555557 ≈ 1/180
  ```
  i.e. **`angleRadians = (speedDegPerSec × timeSeconds) × π/180`** — a straightforward
  degrees-per-second rate integrated by the elapsed game-clock time, then converted to radians.
  The rotation is built around the UV center: translate `(−0.5,−0.5)` → rotate by `angle` →
  translate `(+0.5,+0.5)`, each step composed onto the accumulator via `sub_4B64C0`.
- **`scroll` (case 3)**:
  ```c
  u_offset = entry.speedU * time;
  v_offset = entry.speedV * time;
  ```
  written directly into the matrix's translation row (`a4[8]=u_offset, a4[9]=v_offset`), then
  composed onto the accumulator the same way. **`offset = speed × timeSeconds`**, exactly the
  expected linear-scroll formula, no wrapping/clamp applied here (wrapping is left to the texture
  addressing mode, `D3DTSS_ADDRESS`, already documented in `MULTIPASS-AND-SKY.md` Q3).
- Two other case values exist in the same switch (`2`, `4` sawtooth-shaped, `5` reflection-related,
  `6` a plain static-offset case) but **all have 0 occurrences in the shipped corpus** per the census
  (`stretch`/`turb`/`emboss` are 0-occurrence `tcMod` sub-commands) — not analyzed further, out of
  Q3's scope, and consistent with the census's finding that only `scale`/`scroll`/`rotate` are ever
  used.

**Device path**: `D3DTSS_TEXTURETRANSFORMFLAGS = D3DTTFF_COUNT2` (state 24, value 2) +
`SetTransform(D3DTRANSFORMSTATE_TEXTURE0` (device stage 0) `or TEXTURE1` (device stage 1, matching the
lightmap-fold's stage-1 usage from `MULTIPASS-AND-SKY.md`) `, &matrix)` — a real per-draw D3D texture
matrix, confirmed by immediate operands in the raw disassembly (`(a3!=0)+16` selecting
`D3DTRANSFORMSTATE_TEXTURE0=16`/`TEXTURE1=17`, the real, published D3D7 SDK enum values — not a
Quake3-family assumption, a direct Microsoft API constant).

**Composition with the already-implemented static `tcMod scale`, confirmed by the *absence* of any
dynamic path for it**: `sub_4B4B20`'s `else` branch (no dynamic tcMod entries present at all, i.e.
`this[stage+204] == 0`) sets the texture transform to the **fixed identity matrix** (`off_6F32A0`)
outright — it never even calls `sub_4B3C80`. Since `scale` never shows up as one of `sub_4B3C80`'s
switch cases either (cases found are rotate/triangle-ish/scroll/sawtooth-ish/reflection/static-offset
— no case whose shape matches "multiply UV by a constant factor"), **`tcMod scale`'s effect must be
baked into the UV coordinates themselves at content-load/vertex-build time, not applied as a texture
matrix at all** — confirming (from the engine side, not just the port's existing choice) that CPU-side
UV pre-scaling is the *correct* implementation, and that a material combining `scale` with `scroll`/
`rotate` gets the scale baked into the mesh's UVs once, with the dynamic scroll/rotate matrix applied
on top of those already-scaled UVs every frame via the texture-transform pipeline — the two mechanisms
are cleanly orthogonal in the original, not layered inside one matrix.

---

## Q4 — `zbias` — RESOLVED (no compiler-side remap found; the literal argument is passed through unchanged)

**Contrary to the task's framing assumption** ("D3D7 `ZBIAS` takes 0..16, so a literal `-1` cannot be
passed through unchanged — find what the engine actually writes"), **the compiler does *not*
transform the `zbias` argument at all.** `sub_4B2E00` @ `0x4b2e00` (the shader-compile back end
identified in this pass's introduction) sets the per-stage zBias-array field with:
```c
*(this + v5 + 20) = *((_DWORD *)Src + 10);     // this[stage+20] (dword-index) = byte offset 4*stage+80
```
— **the exact same `Src` dword (`*((_DWORD*)Src + 10)`, a single material-level value, not
stage-indexed on the `Src` side) is copied verbatim into every stage's slot of a small per-stage
array** (only stage 0's copy is ever consulted at render time, per `sub_4B36B0`'s
`v6 = (v3!=0) ? 1 : *(this+80)`, already documented in `SHADER-RENDER-STATE.md` §8). There is **no
switch/case, no scale, no offset, no clamp** on this value anywhere in the compiler — it is a raw
`int` copy. Given the census's `zbias -1` (all 38 occurrences, always exactly `-1`), **this means
`this+80` genuinely holds the C value `-1` at render time, and `sub_491C80(47, -1)` —
i.e. `IDirect3DDevice7::SetRenderState(D3DRENDERSTATE_ZBIAS, 0xFFFFFFFF)` — is called with that raw
value, unchanged, every time stage 0 of one of these 38 materials draws.**

**What this does *not* resolve, and cannot be resolved from `kdgame.exe`'s own code**: how the D3D7
runtime/HAL or reference rasterizer actually interprets an out-of-spec (Microsoft's documented range
is `0..16`) negative `ZBIAS` value — silently clamped, silently ignored (leaving the previous stage's
`ZBIAS`, which per `sub_4B36B0` would be `1`, since every stage after the first is forced to `1`, and
`zbias -1` is only read for stage 0), or genuinely honored as "one step toward the camera" by whatever
internal signed-integer bias-scale math the specific driver uses. **This is a driver/runtime question,
not an engine-code question, and is UNRESOLVED here** with a concrete next step: run the original
`PowerOfLawMissions`/`ParadiseCrackedRemaster` binary live (wine/Parallels) with a `zbias -1` material
against a `zbias 1`/no-`zbias` control on coplanar geometry and observe whether the two visibly differ
in z-fighting resolution — the same empirical-settlement pattern `SHADER-RENDER-STATE.md`'s
winding-convention section already used successfully. **Per-stage, not per-material**, confirmed by
the array structure above (though only stage 0 is ever read).

**Whether `zBias` and `polygonoffset` (`T_ZBIAS` vs `T_POLYGONOFFSET`, two separate PCCTS tokens per
`SHADER-RENDER-STATE.md` §1) are synonyms remains UNRESOLVED** — this pass did not locate the grammar
action for either token, only the compiler's *consumer*-side field (which only shows one zBias-shaped
field in the per-stage record, consistent with — but not proof of — the two tokens being aliases for
the same underlying field).

---

## Q5 — default `D3DRENDERSTATE_ZFUNC` — RESOLVED: `D3DCMP_LESSEQUAL` (4), confirmed at compile time

Found for free while reading `sub_4B2E00` for Q4 (same function, same pass). The compiler sets the
per-stage `ZFUNC` field (`this[stage+11]` dword-index = byte offset `4*stage+44`, matching
`SHADER-RENDER-STATE.md`'s already-documented consumer offset `this+4*v3+44` in `sub_4B36B0` exactly)
from a single `Src`-side selector, `v22 = Src[856*stage + 696]`:
```c
if (v22 == 0)        ZFUNC = 4;   // D3DCMP_LESSEQUAL   <-- the default when depthFunc is unspecified
else if (v22 - 1 == 0) ZFUNC = 3; // D3DCMP_EQUAL       (depthFunc equal)
else if (v22 - 1 == 1) ZFUNC = 8; // D3DCMP_ALWAYS      (depthFunc always)
// (v22-1) == 2 has no case at all — not reachable given the grammar only exposes 3 depthFunc args
```
Since the census (`SHADER-CORPUS-CENSUS.md` §9) found `depthfunc` used only **4 times in the entire
3603-material corpus**, the `v22==0` path — **`D3DCMP_LESSEQUAL`** — is overwhelmingly the common case
and is unambiguously the *default-when-unspecified* branch, not just one of three equally-likely
explicit values. **This directly confirms the port's existing (previously "unverified assumption")
choice of `LessEqual` as the default depth-test function.** `depthFunc equal`/`depthFunc always` map to
the stock, unmodified `D3DCMPFUNC` enum values `3`/`8` respectively — consistent with
`SHADER-RENDER-STATE.md`'s independent finding elsewhere in the binary that this engine never remaps
the stock D3D enum numbering for comparison functions.

---

## Bonus — three more prior UNRESOLVED items closed by the same `sub_4B2E00` read (not one of Q1-Q5, recorded here because it came free from evidence already gathered for Q4/Q5)

All three below are read directly out of `sub_4B2E00` @ `0x4b2e00`, the same function Q4/Q5 used;
no additional IDA invocations were spent on these.

1. **`cull front`/`cull back` → CW/CCW — `SHADER-RENDER-STATE.md`'s "most important, not answered"
   item.** Near the top of `sub_4B2E00`, reading a 16-bit flags word directly off `Src`:
   ```c
   if ((*(_WORD*)Src & 1) != 0)        this[10] = 3;                    // dword-index 10 = byte +40 = CULLMODE
   else                                 this[10] = ((*(_WORD*)Src & 2) != 0) + 1;
   ```
   i.e. **flag bit 0 set ⇒ `CULLMODE = 3 = D3DCULL_CCW`; bit 0 clear + bit 1 set ⇒ `CULLMODE = 2 =
   D3DCULL_CW`; neither ⇒ `CULLMODE = 1 = D3DCULL_NONE`** (matches the already-confirmed engine-wide
   default). This confirms the engine uses the stock, unremapped `D3DCULL` numbering for `cull`, same
   as it does for `D3DBLEND`/`D3DCMPFUNC` elsewhere. **Still UNRESOLVED**: which of the two flag bits
   the parser sets for the English keyword `front` vs. `back` (the grammar action itself, same
   structural wall as ever) — but the *numeric* CW/CCW question the prior doc marked most-important
   is now answered from the compiler side independent of the corpus-measurement approach that doc
   used instead.
2. **`blendFunc` argument-name → `D3DBLEND` table**, previously UNRESOLVED except for the one
   hardcoded `blend` shorthand. The compiler's `SRCBLEND`/`DESTBLEND` translation (`this[stage+27]`/
   `this[stage+32]`, matching `SHADER-RENDER-STATE.md`'s `+108`/`+128` dword offsets exactly):
   ```
   Src index -> D3DBLEND         Src index -> D3DBLEND
   0, 2 -> ZERO(1)                4 -> SRCCOLOR(3)
   1    -> ONE(2)                 5 -> SRCALPHA(5)
   3    -> DESTCOLOR(9)           6 -> INVSRCALPHA(6)
                                  7 -> INVSRCCOLOR(4)
                                  8 -> INVDESTCOLOR(10)
   ```
   This **is** a real translation layer (`SHADER-RENDER-STATE.md` had found no evidence of one and
   assumed stock passthrough only by analogy from the one hardcoded call site) — the *numeric enum
   values* it maps to are still the stock `D3DBLEND` constants, but the *token index → enum* step is a
   genuine table, confirmed here. Two Src-side indices (`0` and `2`) both map to `ZERO` — plausibly
   "unspecified" and the explicit `zero` keyword sharing an outcome — not fully disambiguated, but the
   numeric answer for every index is now known regardless of that.
3. **`alphaFunc gt0`/`ge128`/`lt128` exact `(D3DCMPFUNC, ref)` pairs**, previously "assumption by
   strong analogy." The compiler (`this[stage+11]`=`ALPHAFUNC` byte-offset `+176`, `this[stage+39]`=
   `ALPHAREF` byte-offset `+156`, both matching `SHADER-RENDER-STATE.md`'s offsets exactly):
   ```
   Src selector 1 -> ALPHAFUNC=5 (D3DCMP_GREATER),      ALPHAREF=0     -> gt0
   Src selector 2 -> ALPHAFUNC=7 (D3DCMP_GREATEREQUAL), ALPHAREF=128  -> ge128
   Src selector 3 -> ALPHAFUNC=2 (D3DCMP_LESS),          ALPHAREF=128  -> lt128
   ```
   **Exactly the mapping the prior doc guessed by analogy — now directly confirmed from the compiler,
   not assumed.**
4. **(Not from a prior UNRESOLVED list, but adjacent and cheap to record.)** Stage-0 `depthWrite`
   default: `*((_BYTE*)this + stage + 74) = (Src_flags_byte & 8) != 0 || (this[100]==0 && stage==0)`
   — i.e. **`ZWRITEENABLE` defaults ON for stage 0 whenever stage 0 is opaque
   (`ALPHABLENDENABLE==0`)**, and is otherwise only on if the shader explicitly requested it (bit 3 of
   a per-stage flags byte, presumably the parsed `depthWrite` keyword itself). Answers
   `SHADER-RENDER-STATE.md` §5's "what is the default `depthWrite` for stage 0" UNRESOLVED item.

---

## Key addresses (new this pass)

- `sub_4B4340` @ `0x4b4340` — the wave-shape evaluator (`triangle`/`square`/`invsawtooth`/`sawtooth`/
  `sin`), shared by `rgbGen`/`alphaGen wave` (via `sub_4B41E0`) — confirmed *not* shared with `tcMod
  turb` at the call-site level (that's `sub_4B3C80`'s own case-4, a separate inline implementation),
  though structurally similar.
- `sub_4B41E0` @ `0x4b41e0` — rgbGen/alphaGen → packed `D3DCOLOR` (for `D3DRENDERSTATE_AMBIENT`).
- `dword_70D960` @ `0x70d960` — the engine's global game-clock, `float` seconds, RDTSC-calibrated;
  `sub_4920E0` @ `0x4920e0` (one-time calibration), `sub_4921E0` @ `0x4921e0` (per-frame accumulate,
  gated by pause flag `byte_70D970` @ `0x70d970`).
- `sub_4B3C80` @ `0x4b3c80` — tcMod dynamic-entry-chain → composed 4×4 texture matrix.
- `sub_4B4B20` @ `0x4b4b20` — per-stage tcMod dispatcher (calls `sub_4B3C80` or sets identity).
- `sub_4B2E00` @ `0x4b2e00` — **the shader compiler's translation back end** (Src, 856 bytes/stage →
  runtime `VShader` blob, 24 bytes/stage for the "generator" region) — the single most valuable
  address found this pass; re-read the full body (`recon/raw/sub_4B2E00.c`) before starting any future
  "what does token X compile to" question — it very likely already answers it.

## Honest UNRESOLVED list (do not fill from generic Quake3/D3D knowledge)

1. `sin` waveform's exact time-domain argument (garbled SSE2 decompile; 0 shipped uses, low priority).
2. Which English keyword (`front`/`back`) sets which of the two cull flag bits in `Src`'s flags word
   (the numeric CW/CCW *values* are now known; the keyword→bit assignment is not).
3. The real D3D driver/runtime behavior for an out-of-range `ZBIAS=-1` (a driver question, not an
   engine-code question; empirical-only next step given above).
4. Whether `zBias` and `polygonoffset` are the same keyword.
5. The exact byte-level trace from `general/basis`'s `+24` field through to a `CreateVertexBuffer`
   FVF declaration (strong structural inference stands in for this; concrete next step given in Q2).
