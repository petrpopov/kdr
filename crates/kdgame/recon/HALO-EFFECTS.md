# Halo effects — recon

What the original does with `general/floors/*/effect` records whose `Effect` names a halo
system. Every claim below is either read out of the decompiled body named next to it or
counted over the shipped corpus; nothing here is inferred from the parameter names.

Sibling docs: `LIGHTING-AND-GAMMA.md` (the `"light"` records in the same container, which
feed blob shadows, not halos), `MULTIPASS-AND-SKY.md` (the render-state vocabulary).

## The classes

RTTI gives four: `BaseHalo` (vftable `0x68B7C4`), and the three concrete leaves
`HaloEffect` (`0x68B82C`), `SimpleHaloEffect` (`0x68B7F8`), `BlinkingHaloEffect`
(`0x68B860`). All four share a 12-slot vftable; only slots 0 (destructor), 1 (update) and
10 (init) differ between leaves.

| slot | `BaseHalo` | `HaloEffect` | `SimpleHaloEffect` | `BlinkingHaloEffect` |
|---|---|---|---|---|
| 1 (update) | `_purecall` | `sub_4E89C0` | `sub_4E8B90` | `sub_4E88A0` |
| 10 (init) | `_purecall` | `sub_4E8CF0` | `sub_4E8CF0` | `sub_4E8BD0` |
| 11 (build quad) | `sub_4E8650` | same | same | same |

## Parameters are positional; the names in the file are comments

`sub_4E7F90` (the `HaloEffect` constructor) reads its parameter block at fixed offsets:

| offset | meaning | `3DEffects.txt` column |
|---|---|---|
| `a5+28` | small size | `SmallSize=` |
| `a5+32` | large size | `LargeSize=` |
| `a5+36` | near distance | `NearDist=` |
| `a5+40` | far distance | `FarDist=` |
| `a5+44` | near colour factor | `NearColorFactor=` |
| `a5+48` | far colour factor | `FarColorFactor=` |

**No parameter-name string exists in the binary.** Searching the string table for
`SmallSize`, `FarDist`, `NearColorFactor`, `LifeTime`, `SizeBegin` returns nothing; the
only table-related string is the path `scripts/effects/3deffects.txt` @ `0x68AD34`, read by
`sub_4C7CB0`. So the loader takes whatever follows `=` and assigns it by column order — the
`Name=` prefixes are documentation for whoever authored the table.

The constructor also precomputes the three spans it will divide by: `+192 = FarDist −
NearDist`, `+196 = LargeSize − SmallSize`, `+200 = FarColorFactor − NearColorFactor`.

`SimpleHaloEffect` (`sub_4E81D0`) reads only `a5+28` as a constant size. Its update
(`sub_4E8B90`) does the occlusion check and nothing else — no distance response at all.

## `HaloEffect` update — size and colour from camera distance (`sub_4E89C0`)

`d = |camera − position|`, camera position at `cam+84/88/92`:

```
d < NearDist            size = SmallSize                       factor = 1 (colour untouched)
NearDist <= d <= FarDist t = (d − NearDist) / (FarDist − NearDist)
                        size = SmallSize + (LargeSize − SmallSize) * t
                        factor = NearColorFactor + (FarColorFactor − NearColorFactor) * t
d > FarDist             size = LargeSize                       factor = FarColorFactor
```

The result lands in `+108` (size) and `+116` (colour, packed `0x00RRGGBB`: byte 118 = R,
117 = G, 116 = B, alpha zero). The base colour lives at `+204/208/212` as floats.

Note the near branch: it does **not** multiply by `NearColorFactor`, it leaves the colour
alone. Every shipped halo system has `NearColorFactor=1.0`, so the two readings coincide on
real data — but the code is what it is, and the port reproduces the code.

## The quad (`sub_4E8650`)

Six vertices, two triangles, 44-byte stride — the same vertex layout `general/basis` uses.

```
k     = 1600 / (tan(pi/3) * 420) = 2.19943...   (dword_70EDA0, set once in sub_67B2C0)
r     = camera_right * size * k
u     = camera_up    * size * k
V0 = c − r + u   V1 = c + r + u   V2 = c + r − u
V3 = c − r + u   V4 = c + r − u   V5 = c − r − u
```

`camera_right` is `cam[27..29]`, `camera_up` is `cam[30..32]`. UVs are written once at init
(`sub_4E8CF0`): `(0,1) (1,1) (1,0) (0,1) (1,0) (0,0)`. The packed colour is written into
every vertex at offset `+24` — **that is what `rgbGen vertex` reads** in the `halo` material.

### ⚠️ `k` must be read off the DISASSEMBLY — Hex-Rays gets it wrong (corrected 2026-07-31)

Pseudocode renders `sub_67B2C0` as `1600.0 / (1.047197461128235 * 420.0)` = **3.63783**, which is
what the port shipped first and what made every sprite in the game 1.654× too wide (2.7× the area):
lamp halos washed over whole wall panels and read, in play-test, as a buggy dynamic light. The
machine code is six instructions and says otherwise:

```
0x0067b2c0  movsd    xmm0, qword_6822F8   ; 1.0471974611282349  = pi/3
0x0067b2c8  call     __libm_sse2_tan
0x0067b2cd  xorps    xmm1, xmm1
0x0067b2d0  cvtsd2ss xmm1, xmm0           ; xmm1 = (float)tan(pi/3) = 1.7320504
0x0067b2d4  movss    xmm0, dword_682314   ; 1600.0
0x0067b2dc  mulss    xmm1, dword_682310   ; * 420.0
0x0067b2e4  divss    xmm0, xmm1
0x0067b2e8  movss    dword_70EDA0, xmm0   ; = 2.1994301
```

Hex-Rays dropped the `__libm_sse2_tan` call and substituted the tangent's **argument** for its
**result** — the SSE/float failure mode `docs/04-recon-corpus.md` warns about. The three constants
were also read straight out of the PE image (`.rdata`, image base `0x400000`) rather than trusted
from the pseudocode: `qword_6822F8 = 1.0471974611282349`, `dword_682310 = 420.0`,
`dword_682314 = 1600.0`.

`k` is worth remembering outside this feature: `pi/3` is a 60° field of view and `420` is the
`far-clip-plane` default the camera reader `sub_4B12D0` writes, so `1600/(tan(fov)·far)` is a
screen-over-frustum ratio and a lead for the still-open FOV question.

## Occlusion: a ray, throttled to 5 Hz, with asymmetric fades (`sub_4E8E60`)

Called at the end of every update. State machine in `+84`, read off the branch targets:
`0` hidden, `1` visible, `2` fading out, `3` fading in. (The `3` branch ends with
`*(this+84) = 1` and the full colour; the `2` branch ends with `*(this+84) = 0` after
scaling the colour to zero. `0` is the only state the function skips entirely, which is
correct for "hidden": the colour is already zero.)

* `sub_4B0030(cam+348, this+120)` — frustum reject first.
* At most once per 0.2 s (`time − *(this+92) > 0.2`), `sub_4993C0(buf, 0, camera_pos,
  direction, length, 23)` traces camera→halo with mask 23. Its `[16]` output word equals `1`
  when the halo is **reachable**: the `0`/`1` states start a fade-**in** on `1`, and the
  fade-in state starts a fade-**out** when it is not `1`.
* Fade in takes `*(this+96)` = **0.5 s**, fade out `*(this+100)` = **0.1 s**; both scale the
  packed colour linearly. While hidden the colour is zero, which under `blendfunc add`
  contributes nothing.

So a halo does not pop: it dims over a tenth of a second when something moves in front of
it and takes half a second to come back.

## Where the placement comes from

`root/general/floors/<floor>/effect/<name>`, same record shape as the `object/*` placements
the port already reads: `u32` property count, that many NUL-terminated key/value pairs, then
a 64-byte row-vector matrix whose last row is the world position.

`sub_4385F0` turns the properties into the 88-byte record: `Effect` (the system name),
and `color` at `[7..9]` parsed from `vector3(r,g,b)` in 0..255 with **default 255,255,255**
(the constant `1132396544` = `255.0f`). `sub_420A50` divides by 255 and hands
`(position, name, colour)` to the effect factory `sub_49B820`, whose `case 0x15` builds
`HaloEffect` and `case 0x16` builds `SimpleHaloEffect`.

## Corpus census (all 32 shipped maps)

1033 `effect` records total. 883 carry exactly `Effect/floor/name/object`; 150 add `color`.

| system | class | placements |
|---|---|---|
| `halo_middle` | `HaloEffect` | 480 |
| `halo_top` | `HaloEffect` | 61 |
| `redlamp` | `HaloEffect` | 19 |
| `halo_bottom` | `HaloEffect` | 15 |
| `halo_new` | `SimpleHaloEffect` | 9 |
| everything else (`light(...)`, `firefly`, `vapour_*`, `small_flame`, `heavy_smoke_1`) | — | 449 |

584 halo placements across 22 maps. `BlinkingHaloEffect` is never placed.

`redlamp` is **byte-for-byte identical to `halo_middle`** in `3DEffects.txt` — same class,
same `halo` shader, same six parameters. The name is authoring intent, not behaviour: it
does not render red unless its placement carries a `color` property, and none do.

Colours actually shipped, all on `halo_middle`/`halo_top`: `235,228,119` (×40),
`220,20,20` (×32), `20,255,255` (×28), `252,68,27` (×26), `255,255,172` (×12),
`188,203,45` (×8), `170,254,144` (×4) — on `spaceport`, `spaceport_temp`, `science`,
`gigamarket`, `prison`, `stone_park` only.

**`h_house` has no coloured halo at all**: all 22 of its placements default to white. The
handoff's expectation that halos would explain that map's warm top percentile (original R/B
1.41 against the port's 1.27) is therefore **not supported** — white additive light pulls a
ratio toward 1.0, not away from it. Halos will raise brightness there; the warmth has
another source, and the one `small_flame` in the same container is the obvious candidate.

## Material

`Shaders.sys/effects.shader`, material `halo`: one stage, `blendfunc add`,
`clampmap textures.sys/fire/halo1.tga`, `rgbgen vertex`. `halo1.tga` is 64×64, 24bpp and
**neutral grey** (max 174,173,174) — a radial gradient, no colour of its own. `halo_text`
uses `halo1` (the material), which samples `halo2.tga`; no shipped placement uses it.
