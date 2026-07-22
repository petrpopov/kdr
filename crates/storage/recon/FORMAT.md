# `.mllev` grammar — Storage repository framing (Task 1, byte-verified)

_All findings below were re-derived directly from real files — `bar.mllev`, `china_town.mllev`,
`factory.mllev`, `final.mllev` (deep dive), plus a lighter first-repository check across all 32
`Data_unpacked/kdr_maps/Maps/*.mllev` — using a throwaway `/tmp` byte-walker script (not
committed). No file offsets here are guessed; every one is either read directly with `struct` or
cross-checked by an independent arithmetic identity (e.g. a claimed block-size field is verified
against the actually-measured distance between two tag occurrences)._

## 0. Two nested grammars — mind the boundary

`.mllev` is **two grammars stacked**, and they use *opposite field order*, which is the clearest
signal of where one ends and the other begins:

| | order | owner |
|---|---|---|
| outer "document tree" | `version` **before** `name` | kdgame / vis / vis_mesh — **NOT Storage** |
| `Storage::Repository::store` | `tag` (=name) **before** `version` | **Storage** |

This matches the decompile in `RECON.md` exactly (`Repository::store` step 1 writes the tag
string, step 2 writes the version) and is corroborated below by the byte-exact location where a
`version`-first node hands off to a `tag`-first one.

## 1. Outer node-tree grammar (NOT Storage)

Generic node shape, confirmed for 4 nesting levels in every one of the 4 deep-dive files
(byte-identical across all 4 — this part of the format does not vary per level):

```
node := u32 version_major, u32 version_minor, u32 count, cstr name
```

`cstr` = raw bytes + trailing `NUL`, no length prefix (same primitive as Storage's strings).
`count` is the number of child nodes that follow at that nesting level (per the task's assumed
`version, count, name, children…` grammar — confirmed for the one path traced below; the sibling
children of `general` (2nd of 2) and of `shared` (2nd–6th of 6) were **not** enumerated in this
pass — out of scope for Task 1, flag for later work if the outer tree ever needs a Rust reader).

Concrete walk (identical bytes/offsets in `bar.mllev`, `china_town.mllev`, `factory.mllev`,
`final.mllev` for this part of the header):

| offset | bytes (hex) | decoded |
|---|---|---|
| `0x0000` | `01 00 00 00 00 00 00 00 01 00 00 00 "root\0"` | `root`: version={1,0}, count=1 |
| `0x0011` | `01 00 00 00 00 00 00 00 02 00 00 00 "general\0"` | `general`: version={1,0}, count=2 |
| `0x0025` | `01 00 00 00 00 00 00 00 06 00 00 00 "shared\0"` | `shared`: version={1,0}, count=6 |
| `0x0038` | `01 00 00 00 00 00 00 00 01 00 00 00 "mesh\0"` | `mesh`: version={1,0}, count=1 |

⚠️ **Pitfall found and worth recording**: a naive "NUL-terminated printable run ⇒ string" heuristic
misreads small `u32` values whose low byte happens to be a printable ASCII code and whose upper 3
bytes are zero (e.g. `u32=48` = bytes `30 00 00 00` gets misread as the 1-char string `"0"`). Two
of the raw numeric fields documented in this file were originally mis-transcribed that way in the
scratch notes that seeded this task; both are corrected below with the real 4-byte `u32` values.

## 2. `mesh`'s single child is an *array* of independent Storage repositories, not one repository

This is the single most important structural finding beyond what `RECON.md` anticipated: `mesh`'s
one declared child (`count=1` above) is **not** a lone `Storage::Repository`. It is a **counted,
back-to-back array of N separately-`Repository::store`d objects**, all sharing the same tag
`"MASCEV04"` and the same 7-class type table, where **N differs per map** (this is presumably "one
Repository per individual mesh/prop instance placed in the level").

Verified by fully parsing every element (tag → version → classes → objects → next tag) until no
further `"MASCEV04\0"` tag is found within 64 bytes, for all 4 deep-dive maps:

| map | element-0 header field `total_count` @ `0x0051` | **actual parsed repo count** | match |
|---|---|---|---|
| `bar.mllev` | 216 | 216 | ✅ |
| `china_town.mllev` | 218 | 218 | ✅ |
| `factory.mllev` | 55 | 55 | ✅ |
| `final.mllev` | 265 | 265 | ✅ |

After the last array element in **every** one of the 4 files, the very next bytes are byte-for-byte
identical: `00 00 00 00 "floors\0" 01 00 00 00 00 00 00 00 02 00 00 00 "floor1\0" 01 00 00 00 00 00
00 00 03 00 00 00 "object\0" …` — a differently-shaped, readable-name section (scene-graph object
naming, presumably `vis`/`vis_mesh` territory, not further decoded here). This is strong
confirmation that the array boundary above is exactly right, not an artifact of the parser.

### Element framing (vis_mesh territory, NOT Storage — documented only so the reader can skip past it)

**Element 0** (immediately follows `mesh`'s `count=1` node header at `0x0049`, 22 bytes before the
`"MASCEV04"` tag):

```
u32 version_major (=1)      @ 0x0049
u32 version_minor (=0)      @ 0x004d
u32 total_count             @ 0x0051   (= N, the array length; 216/218/55/265 in the 4 maps)
u32 kind_marker (=48, 0x30 — constant across all 4 maps; meaning not resolved)
u16 reserved (=0)
u32 block_size              (= exact byte length of the Storage repository block that follows,
                               i.e. from the "MASCEV04" tag byte through the last object's
                               last blob byte — arithmetically verified, see §4)
"MASCEV04\0" <repository bytes, block_size long>
```

**Element i, i = 1 .. N-1** (shorter, variable-length header — decimal index as ASCII, 0-based):

```
u32 reserved (=0)
cstr index_string           (ASCII decimal of i, e.g. "1", "214")
u32 reserved (=0)
u32 block_size
"MASCEV04\0" <repository bytes, block_size long>
```

Both header shapes were confirmed by an exact arithmetic identity: `block_size` always equals
`(next tag's absolute offset) − (this element's tag offset) − (that next element's own header
length)`, verified for every element in `bar.mllev` (216/216 elements matched) and spot-checked in
the other 3 maps.

## 3. Storage `Repository` block — the part this crate actually owns

Starting at each `"MASCEV04"` tag byte, the grammar matches `RECON.md`'s decompile of
`Repository::store`/`restore` **exactly**, field for field:

```
cstr    tag              = "MASCEV04"           (constant in all 32 maps — looks like a fixed
                                                  repository name chosen by vis_mesh's mesh-object
                                                  database code, unrelated to the level's own name)
u32     version_major     = 0                    (constant in all 32 maps)
u32     version_minor      = 2                    (constant in all 32 maps — NB: different from the
                                                  outer tree's version {1,0}; these are independent
                                                  version numbers for independent formats)
u32     num_classes        = 7                    (constant in all 32 maps)
cstr[7] class_names        = "[Vis.Channel<Index16>]", "[Vis.Channel<Normal3>]",
                              "[Vis.Channel<Position3>]", "[Vis.Channel<TexCoord2>]",
                              "[Vis.Material]", "[Vis.Node]", "[Vis.Shape]"
                              (identical set AND identical order in all 32 maps)
u32     num_objects         (varies per array element: 7, 13, 19, 25, … — always ≡ 1 (mod 6),
                              see §5)
<class-index table>         RLE-encoded, see §5
object[num_objects]:
    u32 blob_len
    u8  blob[blob_len]       (opaque to Storage — vis_mesh's PersistentBase::store() payload)
```

## 4. Worked example — `bar.mllev`, first array element (element 0)

| offset | field | value |
|---|---|---|
| `0x0000` | outer doc version | `{1, 0}` |
| `0x0008..0x0049` | outer tree: root(1)→general(2)→shared(6)→mesh(1) | see §1 table |
| `0x0049` | element-0 header start | version={1,0}, total_count=216, kind_marker=48, reserved=0, block_size=**4282** |
| `0x005f` | Storage tag | `"MASCEV04"` |
| `0x0068` | Storage repo version | `{major=0, minor=2}` |
| `0x0070` | `num_classes` | `7` |
| `0x0074..0x00fa` | 7 class names | Index16, Normal3, Position3, TexCoord2, Material, Node, Shape |
| `0x00fa` | `num_objects` | `13` |
| `0x00fe` | class-index table (RLE) | `(0,2) (3,2) (2,2) (1,2) (4,2) (5,1) (6,2)` — sums to 13 ✅ |
| `0x0136` | table end / object 0 `blob_len` | `208` |
| `0x0138`…`0x1119` | 13× `[blob_len][blob]` records | see per-object table below |
| `0x1119` | end of repo block (`0x005f`→`0x1119` = 4282 bytes) | matches `block_size` from element-0 header exactly ✅ |
| `0x1119` | element-1 header start (short form) | reserved=0, index_string="1", reserved=0, block_size=5208 |
| `0x1127` | 2nd `"MASCEV04"` tag | start of array element 1 |

Per-object table for element 0 (13 objects, RLE-expanded class assignment):

| obj# | class | `blob_len` @ offset | blob bytes |
|---|---|---|---|
| 0 | `[Vis.Channel<Index16>]` | 208 @ `0x136` | `0x13a`–`0x20a` |
| 1 | `[Vis.Channel<Index16>]` | 88 @ `0x20a` | `0x20e`–`0x266` |
| 2 | `[Vis.Channel<TexCoord2>]` | 555 @ `0x266` | `0x26a`–`0x495` |
| 3 | `[Vis.Channel<TexCoord2>]` | 251 @ `0x495` | `0x499`–`0x594` |
| 4 | `[Vis.Channel<Position3>]` | 828 @ `0x594` | `0x598`–`0x8d4` |
| 5 | `[Vis.Channel<Position3>]` | 372 @ `0x8d4` | `0x8d8`–`0xa4c` |
| 6 | `[Vis.Channel<Normal3>]` | 831 @ `0xa4c` | `0xa50`–`0xd8f` |
| 7 | `[Vis.Channel<Normal3>]` | 375 @ `0xd8f` | `0xd93`–`0xf0a` |
| 8 | `[Vis.Material]` | 22 @ `0xf0a` | `0xf0e`–`0xf24` |
| 9 | `[Vis.Material]` | 20 @ `0xf24` | `0xf28`–`0xf3c` |
| 10 | `[Vis.Node]` | 235 @ `0xf3c` | `0xf40`–`0x102b` |
| 11 | `[Vis.Shape]` | 115 @ `0x102b` | `0x102f`–`0x10a2` |
| 12 | `[Vis.Shape]` | 115 @ `0x10a2` | `0x10a6`–`0x1119` |

Sanity check on object 0's blob content (opaque to Storage, but confirms the framing is right):
bytes at `0x13a` decode as `cstr "indices\0"` then `u32 count=11` then `u32 byte_size=96` then 48×
`u16` index values (`0,1,2,1,0,3,4,5,6,7,8,9,10,11,12,12,13,10,…`) — a plausible 16-bit index/
triangle-strip buffer for a `[Vis.Channel<Index16>]` object. This is `vis_mesh`'s field schema, out
of Storage's scope, but its presence exactly where the framing predicts is good end-to-end
evidence the byte accounting above is correct.

## 5. Class-index table encoding — **RLE, not flat** (the key deliverable)

**Verdict: every repository block in every one of the 32 `.mllev` files uses the RLE encoding**
`(u32 class_index, u32 run_count)*` — never the flat `u32 class_index` × `num_objects` legacy
encoding mentioned in `RECON.md` as the `version<=1` fallback path.

### Evidence

**(a) Sum-to-`num_objects` identity, all 32 maps, first array element:**

| `num_objects` | RLE pairs `(class_index, run)` | sum |
|---|---|---|
| 7 | `(0,1)(3,1)(2,1)(1,1)(4,1)(5,1)(6,1)` | 7 ✅ |
| 13 | `(0,2)(3,2)(2,2)(1,2)(4,2)(5,1)(6,2)` | 13 ✅ |
| 19 | `(0,3)(3,3)(2,3)(1,3)(4,3)(5,1)(6,3)` | 19 ✅ |
| 25 | `(0,4)(3,4)(2,4)(1,4)(4,4)(5,1)(6,4)` | 25 ✅ |

All 32 maps' first array element falls into one of these 4 shapes (verified with a script run
across all 32 files — `nclasses=7` and `rle_ok=True` for every single one). The pattern is always
`num_objects = 6k + 1` for some `k`, with `[Vis.Node]` (class 5) always run-length exactly 1 (one
scene-root node per repository) and the other 6 classes each run-length `k`. The **class-index
order is always `0, 3, 2, 1, 4, 5, 6`** — not ascending, not alphabetical — consistent with
`RECON.md`'s description of objects being grouped by insertion order into a `class_info`-keyed
RB-tree (a fixed, deterministic-per-binary ordering, not something a flat/round-robin encoder would
produce).

**(b) Flat hypothesis explicitly falsified** — `final.mllev`, `num_objects=25`: reading the 25
values after `num_objects` as "one class index per object" (the flat encoding) immediately hits
values like `1768189545` at the 15th slot — far larger than `num_classes=7` — so a flat table of
25 valid indices in a row is impossible here. Only the RLE reading (7 pairs, `sum=25`) is
self-consistent.

**(c) Blob-boundary reconstruction — the strongest evidence.** Walking `num_objects` records of
`[u32 blob_len][blob_len bytes]` starting exactly where the RLE table (per the RLE reading) ends
lands **exactly** on the start of the next array element's header, byte for byte, for:
- all 13 objects × 216 array elements in `bar.mllev` (full walk, not sampled),
- all elements in `china_town.mllev` (218), `factory.mllev` (55), `final.mllev` (265) — first
  element verified end-to-end, `block_size` field cross-checked for consistency across all
  elements.

Under the flat hypothesis this alignment breaks immediately (tested for `bar.mllev`: the flat
reading's implied `blob_len` for object 0 is `2`, which produces a 2-byte "blob" and desyncs the
stream within one object).

## 6. Correction to `RECON.md` — `[B.MB1PCN]` not confirmed in `Maps/*.mllev`

`RECON.md` lists `[B.MB1PCN]` as an 8th distinct `class_info::name()` seen "across all maps". A
literal byte search for `[B.MB1PCN]` across all 32 `Maps/*.mllev` files found **exactly one hit**
(`bar.mllev`, offset `0x2d3d5a`), and it is **not** a real Storage class-table entry: the byte
immediately after the closing `]` is `'F'` (0x46), not `NUL`, and the surrounding bytes are a long
low-entropy repeating run consistent with texture/vertex-color binary data, not a string table.
This looks like a coincidental byte match inside binary blob data (the same phenomenon documented
in §1's pitfall note, just at string-length 10 instead of length 1). **Only 7 classes were ever
observed as genuine, NUL-terminated, `num_classes`-counted type-table entries** in the `Maps/`
`.mllev` files scanned for this task. `[B.MB1PCN]` may be real but sourced from elsewhere (a
different asset type/pak, not the level `.mllev` files) — flagging as unverified, needs re-check
against whatever produced that line in `RECON.md` before a class registry depends on it.

## 7. Summary for the ground-truth test (Task 9)

A Rust reader that wants to validate against real `.mllev` files should:
1. Skip the outer tree (§1) — walk `version(u32,u32), count(u32), name(cstr)` 4 levels deep
   (`root`→`general`→`shared`→`mesh`) to reach the mesh array. (Byte-identical across all 32 maps
   examined; `general`'s 2nd child and `shared`'s other 5 children are unexplored — not needed for
   Storage itself, only if the outer tree ever gets its own reader.)
2. Read the element-0 header (§2) to get `total_count` = N repository instances.
3. For `i` in `0..N`: parse one `Storage::Repository` block (§3) — `tag, version, num_classes,
   names, num_objects, RLE class-index table, N× [blob_len, blob]` — then skip the small
   inter-element header (§2, element `i+1`'s form) to reach the next tag.
4. The class-index table **must be read as RLE** `(class_index:u32, run_count:u32)*` continuing
   until the accumulated run sum equals `num_objects`. Do not implement the flat/legacy fallback
   as the primary path — it was never observed in real data (32/32 maps use RLE); keep it only as
   a defensive fallback exactly as `RECON.md`'s decompile describes (`version<=1` legacy path).
5. `num_classes=7` and the exact 7 class names/order are constant across all 32 `Maps/*.mllev`
   files sampled — a good fixture/oracle constant, but don't hardcode assuming it's universal
   across every future `.mllev`-adjacent format (only `Maps/` was scanned here).
