# kdgame.exe — `.shader` text → Direct3D7 render state (recon)

Binary: `/Volumes/T7/Games/ParadiseCrackedRemaster/kdgame.exe` copied to
`/tmp/kdgame_shaderrecon.exe` (do not edit in place — IDA writes `.id0/.id1/.id2/.nam/.til`
sidecar files next to the copy). Recon done with the headless idalib venv
(`tools/ida_dump.py`, `tools/pe_recon.py`) plus ad-hoc idalib scripts (raw byte scans,
targeted `ida_hexrays.decompile()`, xref walks) — the scripts are not checked in, only
their output is distilled here. Every claim below cites the address(es) it came from;
anything not nailed down is marked **UNRESOLVED**.

**Important correction to `recon/RECON.md` §1**: that note calls the renderer "a software
rasterizer inside the exe" based on `DDRAW`-only imports. This recon found kdgame.exe
`QueryInterface`s the DirectDraw7 object for GUID `f5049e77-4861-11d2-a407-00a0c90629a8`
= **`IID_IDirect3D7`** (verified byte-for-byte against the well-known Microsoft GUID, at
`unk_69ADD0`, used in `sub_492B30`/`sub_492940`), then calls `IDirect3D7::CreateDevice` and
drives a real **`IDirect3DDevice7`** (HAL or reference-rasterizer — which one depends on the
device GUID passed in, not resolved here) through `SetRenderState`/`SetTextureStageState`/
`SetTransform`. So the material/shader pipeline documented here is genuine Direct3D7 fixed-
function state, not hand-rolled rasterization — `DDRAW`-only imports just reflects that D3D7
is obtained via COM `QueryInterface` off the DirectDraw7 object rather than a separate D3D
DLL import (normal for this API generation).

## 0. Infrastructure found along the way

- **The `.shader` grammar is ANTLR/PCCTS-based**, same family as the `.act`/`.seng` script
  parser (`antlr.dll`import, `CharScanner`/`LLkParser`/`TreeParser` per `RECON.md`). Evidence:
  RTTI type descriptors for `class TokenErr` and `class PCCTS_Err` at `0x6c1ef4`/`0x6c1ef8`
  (`__CT??_R0?AVTokenErr@@@8`, `__CT??_R0?AVPCCTS_Err@@@8`), and a PCCTS-style symbolic
  **token-name table** in `.rdata` (`0x0068bd88`–`0x0068c238`, ~90 entries, all named
  `T_<KEYWORD>` — full list in §1). This is a separate, in-exe grammar from the `.act` one
  (its own token space), not shared.
- **The runtime class is `VShader`** (RTTI name string `.?AVVShader@@` at `0x6f3324`; a sibling
  `.?AVShaderOutput@@` at `0x6f3308`). Constructor/copy-ctor `sub_4B2E00` @ `0x4b2e00` sets
  `*this = &VShader::\`vftable'` then `memcpy(this+461*4, Src, 0x10D4)` — i.e. a **4308-byte
  flat blob is memcpy'd wholesale** from a cached template (`Src`) into every `VShader`
  instance. This strongly implies: the ANTLR text parser compiles a `.shader` file **once**
  into this flat 4308-byte binary layout (cull mode, per-stage blend/alpha/depth fields, …),
  cached by shader name, and every material instance is just a copy of that blob — so the
  "keyword handler → struct field" mapping in §1 is a mapping into *this* blob.
- **Error/duplicate-keyword reporting**: `sub_4973C0` @ `0x4973c0` builds a formatted
  Russian error string ("second description of X" / "too many stages" / etc., see full table
  below) and logs it to category `"Graphpipe"` (`sub_4956F0(1, "Graphpipe", ...)`), confirming
  this subsystem is the live shipped graphics/material pipeline, not dead code (its category
  name literally is "Graph pipe[line]"). It has **zero direct-call xrefs anywhere in the
  binary** (verified with a raw `E8`/`E9` opcode scan of all of `.text`, and with
  `idc.get_first_cref_to`) — it is only reachable through a 6-entry function-pointer table at
  `0x689a3c`–`0x689a68` (`{0x69fed0, 0x63fa90, 0x63fa90, 0x63fa90, 0x4967d0, 0x69ff18, 0x496800,
  0x69ff60, 0x497330, 0x4974e0, 0x4973c0, 0x4967a0}` — mixed data/vtable-looking region,
  `0x4973c0` sits at slot 5 of the 6 function pointers), i.e. it is called as a **virtual
  method** (most likely on the `TokenErr`/`PCCTS_Err` exception object), which static
  call-graph analysis can't trace back to the exact grammar-action call site. This is why
  §1's per-keyword struct offsets come from the *consumer* side (the state-apply function)
  rather than the *parser* side (the grammar action) — the parser entry point could not be
  located in the time budget (see UNRESOLVED at the end).
- **Duplicate-keyword error strings found (`.rdata`, `0x68a834`–`0x68aa74`, cp1251/Russian)**,
  in file order (this order strongly tracks the grammar's keyword declaration order):
  `повторение названия шейдера` (dup shader name), `второе описание cull`, `второе описание
  zBias`, `второе определение alphaFunc`, `второе описание FillMode`, `второе описание rgbGen`,
  `второе описание alphaGen`, `слишком много stages в шейдере` (too many stages),
  `в stage'е отсутствует описание map | clampmap | animmap` (stage missing a map desc.),
  `два описания map(animmap)`, `слишком много фреймов в animmap` (too many animmap frames),
  `второе описание blendfunc`, `второе описание tcGen`, `слишком много описаний tcMod`,
  `второе описание nomipmap`, `второе описание nopicmip`, `второе описание steps`,
  `второе описание impact`, `второе описание marks`, `второе описание depthFunc`,
  `неизвестная ошибка` (unknown error).

## 1. Keyword dispatch table

Recovered from the PCCTS token-name array (`.rdata 0x0068bd88`–`0x0068c238`), the duplicate-
keyword error list above, and the two Russian help strings `' map | clampmap | animmap'`
(`0x68a92e`) / `' stages '` (`0x68a8fd`). Grouping into MATERIAL-level vs STAGE-level is
**inferred from grammar structure** (Quake3-shader-family convention: `stages { ... }` is a
block containing repeated per-texture-layer sub-records; keywords appearing only in the
"too many stages"/"stage missing" error strings, or consumed once-per-material in §3's
`sub_4B36B0`, are material-level) — flag this inference as such, it is not a decompiled
struct layout.

**MATERIAL-level keywords** (apply once per shader, confirmed for `cull`/`FillMode`/`zBias`
by the render-state consumer in §3):
`cull` (args `front`/`back`/`none` — tokens `T_FRONT`/`T_BACK`/`T_NONE`), `zBias` (arg: decimal
int, `T_DECIMALINT`), `FillMode` (args `point`/`wire`/`solid`), `rgbGen` (top-level, in
addition to a per-stage form — the token appears once at material scope per the error string
list before `stages`), `alphaGen`, `surfaceparam` (`T_SURFPARAM`, with sub-args `silent`,
`metal`, `ground`, `water`, `asphalt`, `plastic`, `impact`, `blood`, `dust`, `sparkles`,
`marks`, `black`, `white`, `hot`, `armour`, `alphashadow`, `flesh`, `fog`, `nodlight`,
`nodraw`, `nolightmap`, `nonsolid`, `origin`, `playerclip`, `trans`, `flammable`),
`deformverts`, `autosprite`/`autosprite2`, `polygonoffset` (alias for `zBias`? both
`T_POLYGONOFFSET` and `T_ZBIAS` exist as separate tokens — **UNRESOLVED** whether they're
synonyms or distinct keywords), `steps`.

**STAGE-level keywords** (inside a `stages { ... }` block; confirmed for `blendFunc`/
`alphaFunc`/`depthFunc`/`depthWrite` by §3, since those fields are read per-stage-index
`v3` in `sub_4B36B0`): `map` / `clampmap` / `animmap` (with `lightmap` as a special map
source — `T_LIGHTMAP`), `blendFunc` (shorthands `add`/`filter`/`blend`/`modulate2x`, or
two explicit factor names — full factor list in §2), `alphaFunc` (`gt0`/`ge128`/`lt128`),
`rgbGen` (args `identity`/`wave`/`vertex`/`lightingDiffuse`), `alphaGen`, `tcGen`
(`enviroment` [sic — misspelled in the engine itself, `T_ENVIROMENT`] / `reflection` /
`lightspot` / `sphere`), `tcMod` (`rotate`/`scale`/`scroll`/`stretch`/`turb`, `turb`'s wave
shape from `sin`/`square`/`triangle`/`sawtooth`/`invsawtooth`), `depthFunc` (`equal`/
`lequal`/`always`), `depthWrite`, `nomipmap`, `nopicmip`.

Full PCCTS token list (for completeness / grammar reconstruction), `.rdata 0x68bd88`-`0x68c238`:
`T_EOF, T_LCURLYBRACE, T_RCURLYBRACE, T_LPAREN, T_RPAREN, T_STEPS, T_SILENT, T_METAL,
T_GROUND, T_WATER, T_ASPHALT, T_PLASTIC, T_IMPACT, T_BLOOD, T_DUST, T_SPARKLES, T_MARKS,
T_BLACK, T_WHITE, T_HOT, T_ARMOUR, T_CULL, T_FRONT, T_BACK, T_NONE, T_SURFPARAM,
T_ALPHASHADOW, T_FLESH, T_FOG, T_NODLIGHT, T_NODRAW, T_NOLIGHTMAP, T_NONSOLID, T_ORIGIN,
T_PLAYERCLIP, T_TRANS, T_FLAMMABLE, T_DEFORMVERTS, T_AUTOSPRITE, T_AUTOSPRITE2,
T_POLYGONOFFSET, T_ZBIAS, T_NOMIPMAP, T_NOPICMIP, T_MAP, T_LIGHTMAP, T_ANIMMAP, T_CLAMPMAP,
T_FILLMODE, T_POINT, T_WIRE, T_SOLID, T_ALPHAFUNC, T_GT0, T_GE128, T_LT128, T_BLENDFUNC,
T_ADD, T_FILTER, T_BLEND, T_MODULATE2X, T_ONE, T_ZERO, T_DST_COLOR, T_SRC_COLOR,
T_SRC_ALPHA, T_INV_SRC_ALPHA, T_INV_SRC_COLOR, T_INV_DST_COLOR, T_TCGEN, T_ENVIROMENT,
T_REFLECTION, T_LIGHTSPOT, T_SPHERE, T_ALPHAGEN, T_RGBGEN, T_IDENTITY, T_WAVE, T_VERTEX,
T_LIGHTINGDIFFUSE, T_TCMOD, T_EMBOSS, T_ROTATE, T_SCALE, T_SCROLL, T_STRETCH, T_TURB,
T_INVSAWTOOTH, T_SAWTOOTH, T_SIN, T_SQUARE, T_TRIANGLE, T_DEPTHFUNC, T_EQUAL, T_LEQUAL,
T_ALWAYS, T_DEPTHWRITE, T_DECIMALINT, T_FLOATONE, T_FLOATTWO, T_ID_ONE, T_NEWLINE,
T_ERR_TOKEN, T_ID_TWO`.

Notably **absent**: `T_DST_ALPHA` / `T_INV_DST_ALPHA` — this shader dialect's `blendFunc`
does not support `dst_alpha`/`inv_dst_alpha` as explicit factor names (only the 6 factors
listed under `T_ONE`..`T_INV_DST_COLOR`, plus the four shorthand keywords `add`/`filter`/
`blend`/`modulate2x`).

**UNRESOLVED**: exact numeric token IDs (the PCCTS integer each `T_*` maps to) and the
grammar-action switch/case that reads a stage's tokens and writes them into the 4308-byte
blob — the parser entry point is only reachable via virtual dispatch (see §0) and could not
be traced to a concrete function address in this pass. Field offsets below are all read from
the **consumer** side.

## 2. `blendFunc` factor names → D3DBLEND, and render-state numbering (validated)

Render-state application goes through **cached wrapper functions** around the real
`IDirect3DDevice7` vtable (confirmed against the D3D7 vtable layout: `SetRenderState` is
vtable slot 20 → byte offset `0x50`=80, `SetTextureStageState` slot 37 → `0x94`=148,
`SetTransform` slot 11 → `0x2C`=44 — all match what's called below, which independently
confirms the interface is genuinely `IDirect3DDevice7`, not something else):

- `sub_491C80(DWORD renderState, DWORD value)` @ `0x491c80` — `SetRenderState`, with a
  per-state dirty-cache (`dword_70D92C[8*state]`) that skips the call if value is unchanged.
- `sub_491CC0(DWORD stage, LPDIRECTDRAWSURFACE7)` @ `0x491cc0` — `SetTexture` (vtable+140,
  uncached).
- `sub_491CE0(DWORD stage, D3DTEXTURESTAGESTATETYPE type, DWORD value)` @ `0x491ce0` —
  `SetTextureStageState` (vtable+148), cached per `(stage,type)`.
- `sub_491D30(D3DTRANSFORMSTATETYPE type, D3DMATRIX*)` @ `0x491d30` — `SetTransform`
  (vtable+44), cached per `type`.

**`blendFunc` numeric mapping — directly observed, not guessed.** Two independent hardcoded
call sites (`sub_48D910` @ `0x48d910` and `sub_4F4880` @ `0x4f4880`, both apparently a
fixed-function "particle/sprite" material path that bypasses the general per-shader blob)
issue the literal sequence:
```
sub_491C80(19, 5);   // D3DRENDERSTATE_SRCBLEND  = D3DBLEND_SRCALPHA    (5)
sub_491C80(20, 6);   // D3DRENDERSTATE_DESTBLEND = D3DBLEND_INVSRCALPHA (6)
```
This is standard alpha blending, and **confirms two things at once**: (1) the engine uses
the *stock, unmodified* `D3DBLEND` enum numbering (`ZERO=1, ONE=2, SRCCOLOR=3, INVSRCCOLOR=4,
SRCALPHA=5, INVSRCALPHA=6, DESTALPHA=7, INVDESTALPHA=8, DESTCOLOR=9, INVDESTCOLOR=10`) rather
than a remapped/custom table — no evidence anywhere of a translation layer between token and
D3D constant; and (2) this is exactly what `blendfunc blend` should expand to, i.e.
**`blendfunc blend` ⇒ `SRCBLEND=D3DBLEND_SRCALPHA(5)`, `DESTBLEND=D3DBLEND_INVSRCALPHA(6)`**
(same in both same-named devices, matching Q3-family convention 1:1).

Per-material (non-hardcoded) blend factors are read from the blob at `this+4*v3+108`
(SRCBLEND) and `this+4*v3+128` (DESTBLEND) inside `sub_4B36B0` @ `0x4b36b0` (§3) — i.e. the
blob stores **raw `D3DBLEND` integers already**, consistent with (1) above.

**UNRESOLVED**: the parser-side table mapping each `blendFunc` argument token
(`T_ONE/T_ZERO/T_SRC_COLOR/T_DST_COLOR/T_SRC_ALPHA/T_INV_SRC_ALPHA/T_INV_SRC_COLOR/
T_INV_DST_COLOR`) to its `D3DBLEND` integer, and what `blendfunc add`,
`blendfunc filter`, `blendfunc modulate2x` expand to (only `blend` was recovered, via the
hardcoded fixed-function path, not the general parser). Given (1) above (stock D3DBLEND
numbering, no remap layer observed anywhere), the very likely values by Quake3-family
convention would be `add` ⇒ `(ONE, ONE)`, `filter` ⇒ `(DESTCOLOR, ZERO)` or `(ZERO,
SRCCOLOR)`, `modulate2x` ⇒ `(DESTCOLOR, SRCCOLOR)` — **flagging explicitly as an assumption
by analogy, not verified in this binary.**

## 3. `cull` — MOST IMPORTANT question — PARTIALLY RESOLVED

**Confirmed facts:**
- `cull` is applied **once per material**, not per stage: in `sub_4B36B0` @ `0x4b36b0`
  (the per-stage "apply blob state N to device" function, called once per texture stage
  with the stage index as `a2`):
  ```c
  if ( a2 == 0 )
      sub_491C80(22, *(_DWORD *)(this + 40));   // D3DRENDERSTATE_CULLMODE, only on first call
  ```
  i.e. `CULLMODE` is written to the D3D device exactly once (guarded by `a2==0`), reading a
  single blob field at `this+40`, confirming **cull is material-level, not stage-level**.
- The **engine-wide default** cull mode, set once at device-reset time in `sub_402790` @
  `0x402790` (a block that also resets `COLORKEYENABLE=0`, `COLORKEYBLENDENABLE=0`,
  `CLIPPING=0`, `LIGHTING=0`, default two-stage texture-combine state, `AMBIENT=-1` i.e.
  full-white, then `LIGHTING=0` again), ends with:
  ```c
  sub_491C80(139, -1);   // D3DRENDERSTATE_AMBIENT = 0xFFFFFFFF
  sub_491C80(137, 0);    // D3DRENDERSTATE_LIGHTING = off
  return sub_491C80(22, 1);  // D3DRENDERSTATE_CULLMODE = 1 = D3DCULL_NONE
  ```
  i.e. **the baseline/default cull mode for the device is `D3DCULL_NONE` (1)** — no culling
  unless a material explicitly turns it on. The two hardcoded fixed-function material paths
  (`sub_48D910`, `sub_4F4880`, §2) also both use `sub_491C80(22, 1)` = `D3DCULL_NONE`.

**UNRESOLVED — the actual `front`/`back` → `D3DCULL_CW(2)`/`D3DCULL_CCW(3)` mapping, and
therefore the winding convention.** All three concrete numeric CULLMODE writes found in this
pass are the literal constant `1` (`NONE`) — none of them come from a decompiled `cull back`
or `cull front` parse action. The blob field `this+40` (read in `sub_4B36B0`) must be written
somewhere by the `.shader` compiler for materials that *do* specify `cull back`/`cull front`,
but that call site was not located (same problem as §0/§1: the parser is only reachable via
virtual dispatch, and grep-by-struct-offset across the surrounding ~150 functions in
`0x4b0000`–`0x4b9500` produced only false positives — offset 40 collides with an unrelated
vector-math struct in a different function, `sub_4B7ED0`'s caller, which is NOT this blob).
**Do not guess CW vs CCW from generic D3D/Quake3 knowledge** — that would be exactly the kind
of assumption this task asked to avoid. Recommended next step for whoever picks this up:
find the actual grammar-action function for `T_CULL`/`T_FRONT`/`T_BACK`/`T_NONE` (likely
inside the same orphaned ~470 KB code region `0x454290`–`0x4c7a80` that also contains
`sub_4973C0`'s error reporter and `sub_4974e0`), probably by locating the vtable at
`0x689a3c` more precisely (dump the class it belongs to via its `RTTI Complete Object
Locator`, if any, one word before the vtable) and enumerating its virtual functions with
`add_func`-per-slot the same way this pass found `sub_4973c0`. Alternatively: a live/wine
run of the shipped `PowerOfLawMissions` (stock 1.64) with a single asymmetric test mesh and
`cull back` vs `cull front` in its `.shader`, observed visually, would settle the winding
question empirically without further static RE.
- Also **UNRESOLVED**: whether cull is ever flipped for mirrored/negative-determinant
  transforms (no such code found; not specifically searched for beyond noting its absence
  from everything decompiled in this pass).

## 4. `alphaFunc` — PARTIALLY RESOLVED

`sub_4B36B0` @ `0x4b36b0`, per stage:
```c
sub_491C80(15, this[v3+148] != 0);              // D3DRENDERSTATE_ALPHATESTENABLE
if ( this[v3+148] != 0 ) {
    sub_491C80(24, this[4*v3+156]);             // D3DRENDERSTATE_ALPHAREF
    sub_491C80(25, this[4*v3+176]);             // D3DRENDERSTATE_ALPHAFUNC
}
```
Confirms: `ALPHATESTENABLE` is driven by a per-stage boolean (presumably "was `alphaFunc`
specified for this stage"), and when true, `ALPHAREF`/`ALPHAFUNC` come from per-stage blob
fields — i.e. the blob stores the resolved D3D constant and reference value directly, no
translation at apply-time (same pattern as blendFunc, §2).

**UNRESOLVED**: the literal token→value mapping for `gt0`/`ge128`/`lt128` (i.e. confirming
`gt0 ⇒ (D3DCMP_GREATER=5, ref=0)`, `ge128 ⇒ (D3DCMP_GREATEREQUAL=7, ref=128)`, and
`lt128 ⇒ (D3DCMP_LESS=2, ref=128)` presumably). Not directly observed — the parser side was
not reached (same limitation as §1/§3). Do have independent confirmation the engine uses
**stock unmodified `D3DCMPFUNC` numbering** (`NEVER=1, LESS=2, EQUAL=3, LESSEQUAL=4,
GREATER=5, NOTEQUAL=6, GREATEREQUAL=7, ALWAYS=8`), from `sub_48D910`/`sub_4F4880`'s hardcoded
`sub_491C80(23, 8)` = `D3DRENDERSTATE_ZFUNC = D3DCMP_ALWAYS(8)` — so `gt0`/`ge128`/`lt128`
almost certainly map onto that same stock enum by name, but this was not directly witnessed
for `ALPHAFUNC`/`ALPHAREF` specifically. Flag the `gt0/ge128/lt128` numeric assignment above
as an **assumption by strong analogy**, not verified.

## 5. `depthWrite` / `depthFunc` defaults — RESOLVED (the multi-stage rule)

`sub_4B36B0` @ `0x4b36b0`, per stage (`v3` = resolved stage index):
```c
v7 = (v3 != 0) ? 0 : this[74];
sub_491C80(14, v7);                          // D3DRENDERSTATE_ZWRITEENABLE
...
sub_491C80(23, this[4*v3 + 44]);             // D3DRENDERSTATE_ZFUNC, per stage, no override
```
**Confirmed: the classic Quake3-family rule is implemented exactly as expected** — for stage
0 (the first/base stage), `ZWRITEENABLE` comes from the material's own `depthWrite` field
(`this+74`); for **every stage after the first, `ZWRITEENABLE` is unconditionally forced to
0** regardless of what `depthWrite` says for that stage. `depthFunc` (`ZFUNC`) has **no such
override** — every stage, including later ones, uses its own stored `ZFUNC` value read from
`this+4*v3+44`.

**UNRESOLVED**: the *default* value baked into `this+74` (stage 0's depthWrite field) when a
material's first stage does not specify `depthWrite` at all — i.e. is Z-write on-by-default
for stage 0 absent the keyword, or off-by-default? This is set at parse/template-creation
time (the same 4308-byte blob discussed in §0), not observed being written anywhere in this
pass. Likewise the *default* `ZFUNC` (`this+4*v3+44`) absent an explicit `depthFunc` was not
directly observed, though the device-wide default `ZFUNC` (before any material overrides,
`sub_402790`) was **not** part of the reset sequence in `sub_402790` — that function does not
touch `ZFUNC`/`ZENABLE` at all, so the D3D-builtin default (`D3DCMP_LESSEQUAL`) may carry
through unless overridden elsewhere (not confirmed).

## 6. `surfaceparam` bits (`trans` / `nonsolid` / `nolightmap`) — UNRESOLVED

Only the **token names** were recovered (`T_TRANS`, `T_NONSOLID`, `T_NOLIGHTMAP`,
`T_SURFPARAM`, plus siblings `T_ALPHASHADOW`, `T_FLESH`, `T_FOG`, `T_NODLIGHT`, `T_NODRAW`,
`T_ORIGIN`, `T_PLAYERCLIP`, `T_FLAMMABLE` — see §1). No consumer code (render-sort logic,
collision/trace code, or lightmap-skip logic) was located or searched for in this pass beyond
a string-based sweep (`surfaceparam`/`nonsolid`/`nolightmap` do not appear as bare runtime
strings anywhere outside the PCCTS token-name table and the combined Russian help/error
strings already quoted in §0 — meaning, like the rest of the grammar, these are parsed as
PCCTS lexical tokens with no runtime string comparison, so a string-based search cannot find
their consumers). **Whether `trans` is a render-sort flag vs. a collision/trace flag, and the
same for `nonsolid`, is not established** — this would require locating the material-flags
field(s) in the same 4308-byte blob and then finding what reads them from the collision/ray
(`vis_mesh.dll`'s `traceRay`/`getObb`, per `kdr-aim-bug-location` memory) vs. draw-order code,
neither of which was reached in this pass.

## 7. Transparent back-to-front sorting — UNRESOLVED (honestly not found)

No sorting code (draw-order comparator, translucent-surface list, depth-sort key) was located
in this pass. The only render-state evidence bearing on draw order is: (a) the stage-N `ZBIAS`
override in §8 below (a static per-stage nudge, not a runtime sort), and (b) `sub_4B3900` @
`0x4b3900` and `sub_4B4020`/`sub_4B40D0` (§3's siblings) iterate a material's surfaces/stages
in a fixed loop with no visible distance computation or comparator call. Could not confirm or
rule out back-to-front sorting of translucent materials; flagging as genuinely unknown rather
than assuming Quake3-style sorting exists.

## 8. Depth bias / Z-bias — RESOLVED (exists, and stage-dependent)

`D3DRENDERSTATE_ZBIAS = 47` **is used**, driven by the `zBias` shader keyword (`T_ZBIAS`,
confirmed present in the token table and in the "second description of zBias" duplicate-error
string, §0). In `sub_4B36B0` @ `0x4b36b0`:
```c
v6 = (v3 != 0) ? 1 : this[80];
sub_491C80(47, v6);   // D3DRENDERSTATE_ZBIAS
```
**For stage 0, `ZBIAS` comes from the material's own stored `zBias` value** (`this+80`,
presumably the shader's `zBias <int>` keyword argument, `T_DECIMALINT`). **For every stage
after the first, `ZBIAS` is unconditionally forced to `1`**, overriding whatever the shader
specified — i.e. the engine automatically nudges all secondary (typically blended) stages by
one Z-bias unit to reduce z-fighting against the base layer, on top of/instead of whatever
`zBias`/`polygonoffset` says for those stages. The hardcoded fixed-function paths
(`sub_48D910`/`sub_4F4880`, §2/§3) both use `ZBIAS=0`.

**UNRESOLVED**: whether `zBias` and `polygonoffset` (`T_POLYGONOFFSET`, a separate token from
`T_ZBIAS`) are the same keyword/field or two independent ones — not disambiguated.

## Summary table (offsets are relative to the per-material 4308-byte state blob start,
`this` as seen inside `sub_4B36B0` @ `0x4b36b0`; `v3` = resolved stage index)

| Field | Offset | D3D render state | Scope | Status |
|---|---|---|---|---|
| cull mode | `+40` | `CULLMODE=22` | material (once, `a2==0` guard) | value stored confirmed; token→value map UNRESOLVED |
| fill mode | `+4*v3+196` | `FILLMODE=8` | per-stage (but device default forces WIREFRAME(2) if global debug flag `byte_70E798` set) | offset confirmed |
| alpha-blend enable | `+v3+100` | `ALPHABLENDENABLE=27` | per-stage | confirmed |
| src blend | `+4*v3+108` | `SRCBLEND=19` | per-stage | stock D3DBLEND numbering confirmed via analogous hardcoded call |
| dst blend | `+4*v3+128` | `DESTBLEND=20` | per-stage | ditto |
| alpha test enable | `+v3+148` | `ALPHATESTENABLE=15` | per-stage | confirmed |
| alpha ref | `+4*v3+156` | `ALPHAREF=24` | per-stage (if alpha test enabled) | confirmed |
| alpha func | `+4*v3+176` | `ALPHAFUNC=25` | per-stage (if alpha test enabled) | stock D3DCMPFUNC numbering assumed by analogy |
| z-bias | `+80` (stage0) / forced `1` (stage>0) | `ZBIAS=47` | material for stage0, forced for later stages | confirmed |
| z-func (depthFunc) | `+4*v3+44` | `ZFUNC=23` | per-stage, no override | confirmed |
| z-write (depthWrite) | `+74` (stage0) / forced `0` (stage>0) | `ZWRITEENABLE=14` | material for stage0, forced off for later stages | confirmed — this IS the Q3 multi-stage rule |
| texcoord index | `+4*v3+756` | `SetTextureStageState(stage0, TEXCOORDINDEX=12, ...)` | per-stage | offset confirmed, semantics (tcGen?) not deeply explored |

## Key addresses for follow-up work

- `sub_4B36B0` @ `0x4b36b0` — apply one material's stage `a2` to the D3D device (the function
  everything in §3–§8 comes from).
- `sub_4B3900` @ `0x4b3900`, `sub_4B4020` @ `0x4b4020`, `sub_4B40D0` @ `0x4b40d0` — drawing
  loops that call `sub_4B36B0` per surface/stage, then issue `DrawIndexedPrimitiveVB`-family
  calls (device vtable +124/+128).
- `sub_4B4CF0` @ `0x4b4cf0` — per-stage texture-combine (COLOROP/ALPHAOP) setup, likely the
  `rgbGen`/`alphaGen` consumer (not deeply analyzed here).
- `sub_491C80`/`sub_491CC0`/`sub_491CE0`/`sub_491D30` @ `0x491c80/c0/e0/491d30` — the cached
  `SetRenderState`/`SetTexture`/`SetTextureStageState`/`SetTransform` wrappers; `dword_70D928`
  is the cached device pointer they all use, refreshed by `sub_496D20` @ `0x496d20`.
- `sub_492910` @ `0x492910` — trivial getter for the raw `IDirect3DDevice7*` global
  (`dword_70D9AC`), set up in `sub_492940`/`sub_492B30` (two DDraw/D3D init paths, windowed vs
  fullscreen) via `IDirect3D7::CreateDevice` (vtable+16).
- `sub_4973C0` @ `0x4973c0` — shader-compile error-message builder (Graphpipe log channel);
  `sub_4974E0` @ `0x4974e0` and `sub_4B2E00` @ `0x4b2e00` (`VShader` ctor) sit right next to it
  in the same orphaned code region (`0x454290`–`0x4c7a80`) that most likely also contains the
  actual `.shader` text→blob compiler — recommended starting point for whoever resumes this
  (in particular: resolve the vtable at `0x689a3c` to its owning class to find the parser's
  virtual entry point, since static call-graph analysis cannot reach it).

## Honest UNRESOLVED list (do not fill from generic Quake3 knowledge)

1. `cull back`/`cull front` → `D3DCULL_CW(2)`/`D3DCULL_CCW(3)` numeric assignment (**the
   winding-convention question — most important, not answered**).
2. Whether cull is ever flipped for mirrored/negative-determinant transforms.
3. `blendFunc` argument-name → `D3DBLEND` table for all entries except `blend` (which was
   confirmed via a hardcoded fixed-function path, §2); `add`/`filter`/`modulate2x` shorthand
   expansions are an unverified analogy-based guess, explicitly flagged as such in §2.
4. `alphaFunc gt0`/`ge128`/`lt128` exact `(D3DCMPFUNC, ref)` pairs (stock enum numbering is
   confirmed generally, but not witnessed specifically for these three tokens).
5. Default `depthWrite`/`depthFunc` when the keyword is absent from stage 0.
6. `surfaceparam` bit-to-consumer wiring (`trans`/`nonsolid`/`nolightmap`/others) — render vs.
   collision/trace, not located.
7. Transparent back-to-front sort — not found; may not exist in this engine at all.
8. Whether `zBias` and `polygonoffset` are the same keyword or two independent ones.
9. Exact PCCTS integer token IDs and the grammar-action dispatch itself (blocks 1, 3, 4, 6).

## Winding convention — settled by corpus measurement (M2.2 A1)

Item 1 above (`cull back`/`front` → CW/CCW) could not be settled from the binary (§3: the parser's
grammar-action call site was never located). It is settled here instead by measuring the port's own
data and its own camera/projection code — not by generic D3D/Quake3 lore. Three throwaway
`crates/kdgame/examples/*.rs` probes were run against the real corpus and deleted immediately after
(numbers below are everything that survives).

**Fact 1 — world-space winding vs. stored normals**, over all 32 shipped `.mllev` maps'
`general/basis` triangles: `n = cross(v1-v0, v2-v0)` dotted against the unnormalized mean of the
three stored per-vertex normals (`degenerate_epsilon = 1e-6` on `|n|`; a triangle's three vertex
normals, once independently normalized, "disagree strongly" if any pair's dot product is `< 0`,
i.e. more than 90° apart):

| bucket | count | share |
|---|---|---|
| triangles | 331150 | 100% |
| negative dot (`n` anti-parallel to the stored normal) | 326059 | 98.46% |
| positive dot | 2619 | 0.79% |
| degenerate (`\|n\| < 1e-6`) | 2472 | 0.75% |
| vertex normals disagree strongly | 769 | 0.23% |

Per-map breakdown for the three maps the plan calls out by name (`triangles`/`positive`/
`negative`/`degenerate`/`disagreeing`):

| map | triangles | positive | negative | degenerate | disagreeing |
|---|---|---|---|---|---|
| h_house | 14530 | 0 | 14482 | 48 | 17 |
| china_town | 23036 | 12 | 22793 | 231 | 8 |
| cityhall | 11531 | 3 | 11436 | 92 | 1 |

98.46% one-sided (negative), decisively past the plan's 90/10 gate. Reading the sign: for a
triangle, `cross(v1-v0, v2-v0)` points toward a viewer for whom `v0→v1→v2` looks
counter-clockwise (standard right-hand-rule fact). A negative dot means `n` points *away* from the
side the stored normal points to (the "outward"/front side, by ordinary mesh-authoring
convention) — so **viewed from in front of a triangle (from its own outward-normal side), the
stored vertex order `v0,v1,v2` is clockwise** for the large majority of this corpus's geometry.

**Fact 2 — sign of the world→clip transform's determinant.** `crates/kdgame/src/level/camera.rs`
builds `view_matrix()` via `glam::Mat4::look_to_rh` and `projection_matrix()` via
`glam::Mat4::perspective_rh` (labeled in its own doc comment: "Right-handed, zero-to-one-depth
perspective projection for wgpu"); `view_projection_matrix()` is `projection * view`. Measured
directly (not read off glam's source) with the real `Camera` API, at the initial pose and after
several yaw/pitch/aspect combinations:

- `det(view) = +1.000000` in every sampled pose — a proper, orientation-preserving rotation (no
  mirror at all comes from the view transform).
- `det(projection)` is negative in every case (`-0.168778` at 16:9, `-0.300050` at 1:1,
  `-0.225037` at 4:3 — pose-independent, only aspect-dependent) — the generic, universal sign of
  *any* right-handed perspective matrix of this algebraic form (the `w = -z` row that every
  OpenGL/Vulkan/wgpu-style RH perspective projection uses), not something specific to this
  camera or level.
- `det(view_projection)` is therefore negative in every sampled pose/aspect combination too.

**Combined, empirical check (the actual evidence used, not just the two facts above stacked
symbolically).** Rather than reason abstractly about whether the projection's negative
determinant flips 2D screen-space winding relative to the world-space winding in Fact 1, the two
were combined directly: for every basis triangle whose world-space winding matches the Fact-1
majority (negative dot; excluding degenerate/disagreeing triangles and ones too close to the
camera's yaw/pitch Z-pole to frame), a `Camera` was placed on the triangle's own outward-normal
side looking back at it (`Camera::from_pose`, the same public API and matrix chain the renderer
uses — `view_projection_matrix`, `base_texture.wgsl`/`lightmap.wgsl` apply no further flip on top
of it), the three vertices were carried through to NDC via perspective divide exactly as the
vertex shader does, and the 2D shoelace sign of the stored `v0,v1,v2` order was measured in that
NDC (x right, y up — the convention `perspective_rh` is documented to produce for wgpu, with no
manual y-flip anywhere in the two `.wgsl` files):

| bucket | count |
|---|---|
| evaluated | 253253 |
| clockwise (`shoelace < 0`) | 253248 (99.998%) |
| counter-clockwise (`shoelace > 0`) | 1 |
| zero-area in NDC | 4 |
| skipped (near yaw/pitch pole, or camera aim didn't converge) | 72176 |

**Conclusion.** A triangle viewed from its own front (outward-normal) side is clockwise on screen,
in this port's actual camera/projection pipeline, 99.998% of the time. `wgpu::FrontFace::Cw` is
therefore the front-facing winding for this renderer: pair it with `cull_mode: Some(Face::Back)`
for an explicit `cull back` material, matching the intent of "cull the far/away side, keep the
visible outward side." (GPU-side wiring is M2.2 part B, not this task; recorded here for whoever
implements it.)

**Scope correction (post-M2.2 review): the measurement above covers only `general/basis`
triangles.** M2.2's GPU wiring (`gpu.rs`) shipped citing this section as settling the winding
question for every culled draw. It does not — `general/basis` is exactly the geometry
`project_basis_geometry` tags [`Floor::Numbered`]; placed static objects and shared-mesh instances
(`project_placed_objects`, tagged [`Floor::Unassigned`]) are a separate stream this section never
measured, and across all 32 maps they are the majority of culled draws (583 `Numbered` vs. 1844
`Unassigned` draws whose material says `cull back`).

**Object geometry, same method, LOCAL space** (`cross(v1-v0, v2-v0)` dotted against the
unnormalized mean of the three stored vertex normals, `degenerate_epsilon = 1e-6`, over every
placed-object triangle in all 32 maps):

| bucket | count | share |
|---|---|---|
| triangles | 134774 | 100% |
| negative dot | 108335 | 80.4% |
| positive dot | 26157 | 19.4% |
| degenerate | 282 | 0.2% |

80.4% one-sided — short of the plan's 90/10 gate the basis measurement cleared at 98.46%. Roughly
1 in 5 object triangles (crates, furniture, foliage cards) would be culled from the wrong side under
a single global `front_face: Cw` if `cull back`/`cull front` were honored on this geometry too.

**Hypothesis tested: mirrored placements (negative-determinant model matrix) explain the gap.**
Some placements could carry a mirroring transform (e.g. a negative scale used to flip a prop), which
legitimately reverses screen-space winding for just that instance — in which case the fix would be a
per-draw front face derived from the sign of `det(placement.world * piece.world)`, the same model
matrix `prepare_draw` stores per draw. Tested directly (throwaway
`crates/kdgame/examples/object_winding_by_determinant.rs`, run over all 32 maps and deleted after):
every placed-object triangle, grouped by the sign of its own draw's model-matrix determinant, same
LOCAL-space winding measurement within each group:

| group | triangles | negative | positive | degenerate |
|---|---|---|---|---|
| `det(model) > 0` (unmirrored) | 126220 | 103285 (81.83%) | 22759 (18.03%) | 176 |
| `det(model) < 0` (mirrored) | 16 | 16 (100.00%) | 0 (0.00%) | 0 |

(This re-run's total, 126236, differs from the 134774 above — both are honest counts, just not from
the same code path: this probe rebuilds `RenderPiece`s directly from `LevelDocument`/`Mesh::
render_mesh`/`mat_mul`, the earlier number came from the assembled scene. Neither changes the
conclusion below — the ratio matches, 81.83%/18.03% vs. 80.4%/19.4%.)

**Hypothesis rejected.** Mirrored placements are a negligible sliver (16 of ~126k triangles) — nowhere
near enough to be *causing* the 19% figure — and the unmirrored group alone still reproduces almost
the exact same skewed split (81.83%/18.03%) as the aggregate. So this is not "one bad sign flips a
minority of triangles the wrong way"; the disagreement is spread through the ordinary, unmirrored
object corpus itself (most likely: authoring inconsistency in the shared-mesh library across ~2956
placements/5786 pieces, not a transform bug this port could correct by flipping a front face).

**Decision:** do not apply `cull back`/`cull front` to placed-object ([`Floor::Unassigned`])
geometry at all, mirrored or not — there is no single winding, or per-mirror winding, this port can
honestly derive for it yet. `gpu.rs`'s `effective_cull` forces `CullMode::None` for every
`Floor::Unassigned` draw regardless of what its material specifies, while `Floor::Numbered`
(`general/basis`) draws keep honoring the material's `cull` as before. Revisit only after a future
milestone re-measures winding per shared-mesh asset (not per whole corpus) — the aggregate number
here says nothing about whether any *individual* mesh is one-sided; it is only known to be
inconsistent in bulk.

## Object-mesh winding — second measurement round

Follow-up to the section above, testing the leading hypothesis that the 80.4%/19.4% object split is
a **measurement artefact of smoothed/averaged vertex normals** (unreliable "front" reference for
curved/hard-edged props), rather than a genuine data property. Method: do not trust the stored
normals at all for the primary tests; use pure mesh topology instead. Measured with a throwaway
`crates/kdgame/examples/object_mesh_winding_v2.rs` (built, run over all 32 maps, then deleted per
the task rules — nothing here survives except this section's numbers).

**Corpus and unit of measurement.** Iterated `document.shared_meshes` directly (the per-map object
asset *library* `object_placements` instances from — see `crates/kdgame/src/level/scene.rs`'s
`project_placed_objects`), not `object_placements` — i.e. every distinct object asset counted once,
regardless of how many times it's placed. Across all 32 maps: 3098 shared meshes, 5750 raw pieces,
134774 triangles. This total is not a new number: it exactly reproduces §"Object geometry, same
method, LOCAL space" above (134774 triangles, 108335 negative / 26157-vs-26159 positive / ~280
degenerate, off by ≤2 from rounding in normal-normalization edge cases) — confirming this round's
instrumentation is measuring the same corpus the same way before adding the three new tests. (The
126236-triangle number in the mirrored-placement hypothesis test above is a *different*, placement-
weighted count — 2956 placements × their shared mesh's pieces — not a discrepancy.)

Triangles are grouped into **connected components** per raw piece (union-find over the piece's own
`Vec<Point3>`/`Vec<u16>` triangle list — a piece can bundle several disjoint islands, e.g. a stack of
separate crate meshes sharing one vertex/index buffer), giving 39415 components total. All three
tests below work in the piece's own **local space** (no placement or rest-pose world transform
applied) — appropriate here since none of them compare across different assets' coordinate systems,
only within one asset's own local geometry.

**Test 1 — signed volume per connected component (closed-mesh only).** `volume = Σ dot(v0, cross(v1,
v2)) / 6` over each component's triangles; only meaningful for a topologically closed component
(every edge shared by exactly 2 triangles, no boundary edges, no edge shared by more than 2 —
checked directly, not assumed):

| bucket | count | share of components |
|---|---|---|
| closed | 65 | 0.16% |
| open (has a boundary edge) | 39268 | 99.62% |
| non-manifold (an edge shared by >2 triangles) | 82 | 0.21% |

| of the 65 closed components | count | share of closed |
|---|---|---|
| positive volume | 8 | 12.31% |
| negative volume | 45 | 69.23% |
| degenerate (\|volume\| < 1e-9) | 12 | 18.46% |

**This test is inconclusive by sample size, not by result** — object-mesh pieces in this corpus are
overwhelmingly *open* surfaces (single- or double-sided panels, cards, open-backed props), so a
closed-solid volume test simply doesn't apply to 99.6% of the data. What little closed data exists
leans the same "negative" direction as the aggregate (69%/12%, ignoring the 18% near-zero-volume
degenerates, which are themselves suspicious — likely thin/coincidentally-closed shells, not real
solids) — consistent with, but far too small a sample to independently confirm, the other tests.

**Test 2 — per-component internal winding self-consistency.** For every undirected edge shared by
exactly 2 triangles within a component, do the two triangles traverse it in *opposite* directions
(the standard manifold-orientation agreement) or the *same* direction (an internal conflict)?

| bucket | count | share |
|---|---|---|
| components | 39415 | 100% |
| fully self-consistent (0 conflicting shared edges) | 39346 | 99.82% |
| some internal conflicts | 69 | 0.18% |
| — | | |
| shared edges (aggregate) | 87693 | 100% |
| conflicting edges (aggregate) | 174 | 0.1984% |

**A mesh's own triangles overwhelmingly agree with each other** — internal winding-conflict data is
essentially noise-level (0.18% of components, 0.20% of shared edges). Whatever is causing the
80.4%/19.4% split in §"Object geometry" above, it is *not* random per-triangle authoring noise inside
individual assets — each asset has a single, well-defined winding orientation almost everywhere.

**Test 2b — per-component polarity of the triangle-normal-dot verdict** (not part of the original
plan, added because Test 2 implied the aggregate 80/20 split should be structured, not scattered —
this checks that directly): for each component, what fraction of its own (non-degenerate) triangles
land on the "negative" vs "positive" side of the §"Object geometry" per-triangle test?

| bucket | count | share |
|---|---|---|
| components with a normal-dot verdict | 39360 | 100% |
| majority negative (≥90% of the component's own triangles) | 31424 | 79.84% |
| majority positive (≥90%) | 5534 | 14.06% |
| mixed (neither ≥90%) | 2402 | 6.10% |

**The 80.4%/19.4% aggregate triangle split is bimodal at the asset level, not scattered at the
triangle level**: combined with Test 2's 99.82% internal self-consistency, this says each asset
overwhelmingly picks one side or the other and stays there — ~80% of distinct object assets
consistently agree with their own stored normals, ~14% consistently *disagree* with their own stored
normals (self-consistently, as a whole asset), and only ~6% are genuinely ambiguous (plausibly
double-sided glass/foliage/decal cards where "front" is not a meaningful concept). This is the
signature of an asset-level winding-vs-normal mismatch (roughly 1 in 6-7 distinct assets), not of
noisy or unreliable per-triangle data.

**Test 3 — flat-normal test, bucketed by a smoothing proxy.** Per triangle, compute the minimum
pairwise dot product among its three (independently normalized) stored vertex normals — a
low value means the three vertex normals disagree strongly with each other, i.e. this triangle sits
in a heavily-smoothed/curved region; a value near 1.0 means near-flat/hard-edge-consistent normals,
the case the smoothing-artefact hypothesis predicts should look like the 98.46%-one-sided basis-
geometry result:

| smoothing-proxy bucket (min pairwise dot) | triangles | negative | positive | degenerate |
|---|---|---|---|---|
| ≥0.999 (flat / hard-edge-consistent) | 57815 | 81.91% | 17.80% | 0.29% |
| [0.99, 0.999) | 4466 | 86.70% | 12.76% | 0.54% |
| [0.9, 0.99) | 22993 | 81.72% | 18.28% | 0.00% |
| [0.5, 0.9) | 32969 | 78.84% | 21.12% | 0.04% |
| <0.5 (strong smoothing) | 16531 | 74.56% | 24.99% | 0.45% |

**Hypothesis rejected.** If the 19.4% figure were a smoothing artefact, the flattest bucket
(min pairwise dot ≥0.999 — vertex normals that agree with each other almost perfectly, i.e.
effectively unsmoothed) should read close to the 98.46% one-sided basis-geometry result. It doesn't:
81.91%/17.80%, statistically indistinguishable from the aggregate 80.4%/19.4% and from every other
bucket including the most heavily smoothed one (74.56%/24.99%). There is a mild *monotonic* trend
(agreement drops slightly as smoothing increases), but it's far too small (81.91% → 74.56% across the
whole smoothing range) to explain a result that would need to go from ~98% to ~50% for the artefact
hypothesis to hold. **The smoothed-normals hypothesis from this task's brief is rejected outright** —
the object corpus's disagreement with its own stored normals is a genuine, structured data property,
not a measurement artefact of curvature/averaging.

**Combined conclusion.** All three independent methods agree with each other and reject the leading
hypothesis:
- Signed volume: too few closed meshes to independently confirm, but what little there is leans the
  same direction as everything else (not contradictory).
- Self-consistency: each asset's own winding is internally coherent (99.82%) — this is *not* noisy or
  randomly-wound data.
- Polarity: the aggregate 80/20 triangle split is actually a ~80/14/6 split *of assets* — most assets
  agree with their own normals, a real minority (~14%, plus the 6% ambiguous) consistently don't.
- Smoothing bucket: the disagreement rate is flat across smoothing amount, ruling out curvature as
  the cause.

So the earlier round's "authoring inconsistency in the shared-mesh library" framing was correct in
spirit but imprecise: it is not per-triangle inconsistency, it is a **per-asset** split — roughly 1 in
6-7 distinct placed-object assets is wound (or normaled — this measurement cannot yet distinguish
which of the two is "wrong") oppositely from the rest of the library, self-consistently so within
that asset.

**Recommendation.**

- **Do not enable a single global `cull back`/`FrontFace` for all `Floor::Unassigned` draws.** A
  uniform choice of `FrontFace::Cw` (matching basis geometry) would be right for the ~80% majority
  but would cull away the *entire visible side* of the ~14% minority (self-consistently wound/normaled
  the other way) — not a partial-fidelity gap but objects going invisible or inside-out, a worse
  regression than today's uncontrolled `CullMode::None`. The reverse choice (`FrontFace::Ccw`) simply
  inverts which group breaks. **Keep `effective_cull` forcing `CullMode::None` for `Floor::Unassigned`
  draws — the current, safe M2.2 behavior stands.**
- **This is no longer "genuinely unknown," though — it is now a well-characterized, addressable
  problem with a concrete next step.** Because Test 2 shows each asset's winding is internally
  coherent (99.82%) and Test 2b shows the disagreement is a clean per-asset bimodal split (not
  triangle-level noise), a **per-asset (per shared-mesh, or per connected-component/piece) front-face
  decision is measurable and would be safe**, unlike a single global one: compute this same
  majority-vote polarity once per unique `document.shared_meshes` entry (cached, not per-frame), use
  it to pick `FrontFace::Cw` or `FrontFace::Ccw` for that asset's `cull back`/`cull front` draws, and
  leave `CullMode::None` only for the ~6% "mixed" components (plausibly intentionally double-sided
  geometry — glass, foliage cards, decals — where "front" isn't a meaningful concept and forcing a
  side would be wrong regardless of which one). That would let roughly 94% of object triangles honor
  their material's `cull` directive faithfully, versus 0% today. This requires a per-draw (or
  per-piece) `FrontFace` override plumbed through `gpu.rs`'s draw preparation, which does not exist
  yet — an implementation task for whoever picks this up next, not something this measurement-only
  pass should build.
- Whether the ~14% minority's own *winding* or its own *normals* is the "wrong" one still cannot be
  determined from data alone (both explanations are indistinguishable from inside this corpus without
  an external ground truth); it does not need to be resolved to implement the per-asset fix above,
  since the fix only needs the *winding-vs-screen relationship*, which Fact 2 in §"Winding convention"
  already established for the CW/CCW mapping in this port's camera pipeline — a per-asset polarity
  flag is enough to choose which of `Cw`/`Ccw` a given asset's `cull back` should mean, without caring
  which of position-order or normal-direction was the original authoring mistake.
