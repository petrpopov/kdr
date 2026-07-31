# `SKEL` `.SKEL` on-disk format — PINNED (idalib + byte-validated)

_Pinned from the decompiled reader in **`kdgame.exe`** (image base `0x400000`) and **validated
byte-for-byte**: a Python follower that mirrors the reader consumes **2461 / 2461** shipped
`.SKEL` files to the **exact EOF** (0 trailing bytes, every declared count consistent with the
bytes that follow it). Every field/offset below is quoted from the decompile and confirmed
against real bytes. Nothing here is guessed._

Sibling document: `crates/vis_mesh/recon/SKN2-FORMAT.md` (`.SKIN`, same loader family, same
5-byte-NUL-terminated-magic / length-prefixed-string convention). Read that first if you haven't
— this format reuses its whole vocabulary.

## What this file actually is

`.SKEL` ships **only** under `Animations/anims/**` (`datavz/Animations/Anims` — the untouched
Power-of-Law-Missions stock assets — and `kdr_animations/Animations/anims` — KDR's own). It is
**not** a bind-pose skeleton with a parent hierarchy: it is an **animation clip** — a named track
per bone (plus one unnamed "root" track) of independently-timestamped rotation and position
keyframes. There is no parent/child bone relationship, no bind pose, and no skin weights in this
file; those live in the companion `.SKIN` (`SKN2-FORMAT.md`). The two are tied together only by
sharing the same bone *names* — a `.SKEL`'s bone-name list is a subset (or superset) of a
`.SKIN`'s `bone_names`, resolved by string, not by index.

## Where it is (kdgame.exe)

The `SKEL` magic is a **4-byte dword constant** in `.rdata`, loaded and `strcmp`'d exactly like
`SKN2`/`SKIN` (see `SKN2-FORMAT.md`'s note on how that one is found — binary-search
`53 4B 45 4C`, not an IDA string hit).

Reader call tree (all `sub_*` are kdgame VAs, image base `0x400000`; this build's addresses are
~0x150 lower than the `SKN2` dispatcher's, both live in the same resource-cache source file):

```
sub_43BB80         dispatcher/cache: opens the file, strcmp(magic, "SKEL")
  ├─ magic == "SKEL"  (100% of the shipped corpus — no legacy exception, unlike SKN2/SKIN):
  │     sub_43AF50      plain ctor: stores the filename string, zero-inits fields, sets up an
  │                      empty intrusive list sentinel. Does NOT touch the file's bytes.
  │     sub_455D50       ★ THE binary parser (this document's subject). Reads the whole payload.
  └─ magic != "SKEL"  (0 shipped files take this branch): treated as an older/text-ish format,
        sub_43B160 / sub_458460 / sub_458C10 / sub_453D00  parse it, referencing literal bone
        names `"Bip01 L Foot"` / `"Bip01 R Foot"` in the decompile — then the object is
        RE-SERIALIZED to disk with the `SKEL` magic (`sub_4563C0` writer) so the next load takes
        the fast binary path. Structurally identical in spirit to `SKN2`'s legacy `"SKIN"`
        transcode-on-load, but **unexercised by the shipped corpus** (0/2461 files), so it is
        UNRESOLVED here — not needed to read anything that ships.
```

`sub_455D50(this, cursor)` is the real reader (the `SKEL` analogue of `SKN2`'s `sub_455D00`):

```
sub_455D50          ★ reads version, boneCount, the root track, then boneCount named bone tracks
  ├─ sub_43CD60        pre-sizes a Vec<40-byte bone slot> to boneCount elements — ALLOCATION ONLY,
  │                     reads nothing from the stream (no cursor argument at all)
  ├─ sub_454A40        pre-sizes a SEPARATE Vec<92-byte slot> to boneCount elements, filling each
  │                     with an identity-quaternion/scale=1.0 default — ALLOCATION ONLY, no cursor
  │                     argument. This is a runtime resolved-transform cache that this format does
  │                     not populate; UNRESOLVED what fills it (not needed to parse the file).
  └─ sub_440200        ★ THE track reader: 2 × u32 count, then count₁ × 20-byte rotation keys,
                        then count₂ × 16-byte position keys — called once for the unnamed "root"
                        track, then once per named bone (after that bone's name string).
                        Also does an in-place index swap on every rotation key it just read (see
                        "Quaternion component order" below) — that swap is pure pointer-index
                        arithmetic (no float re-decode), the lowest-risk kind of Hex-Rays output.
```

## Byte layout (little-endian throughout)

Strings are **`u32 length` + `length` bytes, no NUL** — the SKN2-family convention.

```
offset  size            field
------  --------------  ------------------------------------------------------------------
0x00    5               magic = "SKEL\0"   (NUL-terminated, 5 bytes written/compared)
0x05    4  u32           payloadSize = fileSize - 9   (validated: 0 mismatches / 2461 files)
0x09    4  u32           version     = 0x8001 (=32769). sub_455D50 gates ALL parsing on this;
                          anything else returns failure (0/2461 shipped files disagree).
0x0D    4  u32           boneCount   (named-bone track count, N)

--- ROOT TRACK (sub_440200, once, unnamed) --------------------------------------------------
        4  u32          rotCount   (r)
        4  u32          posCount   (p)
        r × ROTKEY (20 bytes each, see below)
        p × POSKEY (16 bytes each, see below)

--- boneCount × BONE ---------------------------------------------------------------------
        4  u32          nameLen
        nameLen bytes   name          (bone identifier, e.g. "Bip01 L Forearm"; no NUL)
        4  u32          rotCount   (r)
        4  u32          posCount   (p)
        r × ROTKEY
        p × POSKEY
--- EOF (cursor == fileSize exactly) --------------------------------------------------------
```

### `ROTKEY` (20 bytes, all `f32`)

```
0   f32   time      -- seconds; e.g. 0.0, 0.1, 0.2, 0.3, 0.4333… (10 fps-ish sampling; strictly
                        non-decreasing within a track on every one of 4361 sampled tracks)
4   f32   x
8   f32   y
12  f32   z
16  f32   w          -- (x, y, z, w)² sums to ~1.0 on every one of 225 897 sampled keys (a real
                        quaternion), so this reader treats slots 1..4 as an opaque 4-tuple rather
                        than asserting which of x/y/z/w is which axis.
```

The FIRST field being a `u32` was the initial hypothesis (byte-identical to a frame index); the
corpus disproves it — reinterpreting those same 4 bytes as `f32` produces a clean, strictly
increasing timeline (`0.0, 0.1, 0.2, 0.3, 0.4333…`) shared verbatim between a track's rotation and
position keys, so `time` is a `f32` in seconds, not a `u32` frame counter.

**Component order on disk vs. in memory (documented, NOT applied by this reader).**
`sub_440200`, immediately after loading a rotation-key array, walks it with a fixed 5-`u32`
stride and performs (hand-traced from the decompile, pure pointer/index moves — see the recon
notes below the table) a cyclic rotation of slots 1..4: `[x, y, z, w] -> [w, x, y, z]`. That is:
**on disk the quaternion is stored `(x, y, z, w)`; `kdgame.exe` unconditionally reorders it to
`(w, x, y, z)` in memory immediately after reading it**, matching this project's separately-pinned
fact that the engine's own quaternion convention is `(w, x, y, z)` (`kdr-vis-quaternion-order`
memory note, a different subsystem). **This reader stores the on-disk order `(x, y, z, w)`
verbatim and does NOT perform that reorder** — the swap is confirmed but reproducing it here would
silently bake an interpretation (which array is "position 1" vs "the w component") into a type
that a consumer might reasonably expect to be raw disk bytes. A future consumer that wants the
engine's in-memory order should apply the same rotation kdgame does.

### `POSKEY` (16 bytes, all `f32`)

```
0   f32   time      -- same convention/timeline as ROTKEY.time, sampled at the SAME instants as
                        the sibling rotation track on every file checked.
4   f32   x
8   f32   y
12  f32   z          -- position offset (root-motion / bone translation); no reorder is performed
                        on this array by sub_440200 (only the 20-byte rotation array gets the
                        swap loop), consistent with it already being (x, y, z) with no 4th
                        component to rotate in.
```

## Corpus facts measured while pinning this (not required for parsing, kept for context)

* Bone count: 1..123 across the corpus. Root-track / per-bone rotCount and posCount: 1..749 (never
  0 for either half of any track, 0 empty tracks across 4361 track-pairs sampled).
* Root track's `rotCount == posCount` on every one of 2461 files. A per-bone track's rotCount and
  posCount disagree on 3821 / 78702 (4.9%) — real, not a reader bug: nothing here assumes they
  match, both counts are always read and used independently.
* Bone names: ASCII only, 0 empty, max 26 bytes, across the whole corpus (0 decode failures).
* File sizes: 115..863654 bytes.

## Where the corpus lives, and the split that explains "2461"

`Data_unpacked` holds **two** independent `.SKEL` populations that only sum to the shipped total
when both are counted:

```
datavz/Animations/Anims/…            1167 files   -- stock Power-of-Law-Missions assets
kdr_animations/Animations/anims/…    1294 files   -- KDR's own (mod) animations
                                      ----
                                      2461 files total
```

(A case-sensitive glob for `*.SKEL` undercounts by 51 — a handful of shipped files carry a
differently-cased extension, e.g. `*.Skel`; `find -iname` or an equivalent case-insensitive walk
is required to see all 2461.)

## Validation (proof the format is pinned, not guessed)

**2461 / 2461** shipped `.SKEL` files (both `datavz/Animations/Anims` and
`kdr_animations/Animations/anims`, found case-insensitively) parse to the **exact EOF** — cursor
== file length, 0 trailing bytes, every declared `rotCount`/`posCount`/`boneCount`/`nameLen`
consistent with the bytes that actually follow it. `payloadSize == fileSize - 9` holds on all
2461 as well (checked independently of the parse itself). 0 files hit the non-`SKEL`-magic
("legacy") branch of `sub_43BB80` — unlike `SKN2`, this format has no exception in the shipped
corpus.

_Method: `python3 tools/recon_query.py --target kdgame func sub_43BB80` (and `sub_43AF50`,
`sub_455D50`, `sub_440200`, `sub_43CD60`, `sub_454A40`) decompiled the reader via the pre-built
kdgame recon corpus (idalib/Hex-Rays 9.4, not re-run live). A Python byte-follower mirroring those
reads (`/tmp/skel_follow.py`, scratch, not committed — this document + `src/model/skel.rs` +
`tests/model_skel.rs` are the durable artifacts) confirmed the layout against
`find /Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked -iname '*.SKEL'`. The quaternion
component-order claim was additionally hand-traced instruction-by-instruction from `sub_440200`'s
decompile (integer index swaps only — the specific class of Hex-Rays output this project's other
recon has NOT caught lying, as opposed to float immediates / SSE loops, which have)._

## UNRESOLVED

* **Non-`SKEL`-magic ("legacy") input format** (`sub_43BB80`'s other branch, `sub_43B160` /
  `sub_458460` / `sub_458C10` / `sub_453D00`): not read past a skim, because **0 of the 2461
  shipped `.SKEL` files use it** — every shipped file already carries the `SKEL` magic this
  document pins. Not needed to read anything that ships; flagged here rather than guessed at.
* **The 92-byte-per-bone resolved-transform cache** (`sub_454A40`'s allocation): default-inited to
  identity here and apparently filled by something else at a later stage (not by `sub_455D50`/
  `sub_440200`, which never write to it after the two allocation calls). Out of scope for a file
  reader — noted so a future "what does a loaded `.SKEL` look like in memory" investigation
  doesn't have to rediscover that this function allocates it but does not populate it from disk.
* **Semantic meaning of the four post-`time` floats beyond "a near-unit quaternion"**: which axis
  is which, and whether the on-disk `(x, y, z, w)` labels are the right axis names at all (as
  opposed to e.g. an engine-internal basis swap) is not confirmed by this file alone — see the
  "Component order" note above for exactly what is and isn't pinned.
