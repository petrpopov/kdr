# mll_fs.dll — Recon Note (Phase 0)

_idalib decompile of a /tmp copy; export table from `objdump -p`. Image base `0x10000000`._
_Raw decompile dumps in `dump/` (gitignored). This note is the durable artifact._

## Summary
`mll_fs.dll` (119 KB, 131 exports, C++ MSVC-mangled, namespace `mll::fs::`) is the engine's
virtual filesystem / `.pak` reader. Self-contained; imports only `stlport.dll`, `boost_regex.dll`,
`zlib.dll`, `MSVCR110.dll`, KERNEL32, USER32. No `mll_core` dependency.

**The `.pak` read path is a standard ZIP reader** (verified in the decompile): the central
directory is walked by 4-byte signatures, entries are **ZipCrypto**-decrypted (traditional PKWARE),
and file data is **method 0 (stored) or 8 (deflate via zlib `inflate`)**. Everything our
`src/core/` must reproduce is a well-understood, deterministic format → verifiable byte-exact
against `Data_unpacked/`.

## Class inventory (from the export table)
- `system` — top-level VFS singleton (`instance()`, `make_fs()`, `destroy_fs()`, `m_instance`).
- `hdd_sub_fs` (+`_iter`) — plain disk sub-filesystem.
- `zip_sub_fs` (+`_iter`) — a mounted `.pak` (this is the read path we reimplement first).
- `ml_encrypted_zip::zip_file` — the ZipCrypto + zip-record layer under `zip_sub_fs`.
- `fs_path` (+`const_iterator`) — a path normalized into `/`-separated components.
- `mask_regex` — DOS-style file-mask → boost regex matcher.
- `file_id`, `entry`, `cache`, `fs_guider` — identity/metadata/caching helpers.

## Read path (verified by decompile)

### `zip_sub_fs::zip_sub_fs(const basic_string& path, const basic_string& password)` @ RVA `0xF3F0`
Stores the pak path (member `basic_string` at `this+2`), builds the encrypted-zip object via
`sub_1000C1D0(path, password)` (reads/parses the central directory), then appends a separator
(`unk_100137DC`) to the stored path. Two `basic_string` args = **(pak path, password)** — confirmed.

### Central-directory walk — `sub_1000CDC0`
Reads 4-byte signatures from the archive stream and dispatches:
- `0x04034B50` **local file header** → `sub_1000F0A0`/`sub_1000F200` (read local record, seek past data).
- `0x02014B50` **central directory file header** → `sub_1000B9E0`/`sub_1000BCB0` (record an entry).
- `0x06054B50` **end of central directory (EOCD)** → stop.
- `0x08074B50` **data descriptor** → skip 12 bytes (`seekg 12, cur`).
- else → throw `zip_damaged_file` ("ml_encrypted_zip: archive file is damaged!").

⇒ Standard ZIP layout. Our `zip_archive` parses the **central directory** (name, method, flags,
crc32, comp/uncomp size, local-header offset) — the canonical, robust approach.

### Per-entry read / decompress — `sub_1000E720` (streambuf underflow)
Dispatches on the entry's compression method (`*(u16)(this+200)`):
- **0 (stored):** `sgetn` raw bytes from the underlying (decrypting) streambuf, copy out.
- **8 (deflate):** fill input from the decrypting streambuf, call **`inflate(...)`** (zlib), on
  error throw `zip_zlib_problem` ("unknown zlib error while inflating").
- else → throw `zip_unknown_method` ("ml_encrypted_zip: unknown compression method!").

⇒ Only methods **0 and 8**. Decompression is zlib raw `inflate`. The ZipCrypto decrypt happens in
a lower streambuf layer (`zip_file` object at `this+188/+248`), i.e. decrypt-then-inflate.

### Metadata / open
- `file_size(fs_path) const` @ `0xFCF0`: `to_str` the path → look up entry → return uncompressed
  size (`*(entry+60)`), or 0 if not found.
- `file_exists`/`is_dir`/`date` @ `0xFC70`/`0xFD80`/`0xFA10`: same lookup shape.
- `r_open_file(fs_path, bool) const` @ `0xFF30`: `to_str` → `sub_1000D220` opens an istream over
  the entry; returns `auto_ptr<basic_istream<char>>`. The `bool` arg triggers a virtual call
  (likely seek-to-end / binary flag).
- `new_iterator(fs_path) const` @ `0xFEB0`: returns `auto_ptr<sub_fs_iter>` for directory listing.

## `fs_path::analyzeRawData()` @ `0x4F10` — **path normalization rules** (behavioral edges)
Applied by every `fs_path` ctor (incl. `fs_path(const char*)` @ `0x49C0`). In order:
1. Fetch the `ctype<char>` **tolower** facet (locale) → path is **lowercased**. _(The facet is
   fetched at the top of the function; the visible char loop only shows the `\`→`/` pass, so the
   lowercasing is either inlined into that pass or applied via the facet. Treat "lowercased" as
   **HIGH confidence, to be pinned by the direct-call oracle**.)_
2. Replace every `\` (92) with `/` (47).
3. If the **first** char is `/` → erase it (**strip one leading slash**).
4. If the **last** char is `/` → erase it (**strip one trailing slash**).
5. Split the remaining string on `/` into **components** (builds a doubly-linked list; each
   `/`-separated segment is one component). Empty middle components (from `//`) become empty
   segments — confirm whether they're collapsed via the oracle.

No `.`/`..` collapsing is visible in the decompile → **do NOT invent it**; treat `.`/`..` as
literal components unless the oracle shows otherwise.

`to_str()` joins the components back with `/`.

## `mask_regex` @ `0x8020` — **DOS-mask → regex translation** (behavioral edges)
The ctor compiles a boost regex from the mask string by regex-**replacing** against
`([\[\]\\+\{\}\|\^\.\-\$])|(\*+)|(\?)`:
- **group 1** — a regex metachar `[ ] \ + { } | ^ . - $` → escaped (`\$0`).
- **group 2** — a run of one-or-more `*` → `[a-zA-Z0-9_\`~!@#$%^&.{}() -]*`
- **group 3** — a single `?` → `[a-zA-Z0-9_\`~!@#$%^&.{}() -]`

⇒ **Crucial:** `*` and `?` do **not** match arbitrary characters — they match only the class
`[a-zA-Z0-9_` backtick `~!@#$%^&.{}() -]` (note: **no `/`**, so `*` never crosses a path
separator). Reproduce this exact class in `src/core/mask.cpp`. Regex compile flags `33031`
(`0x8107`); since `fs_path` already lowercases, matching is effectively **case-insensitive**.
`mask_regex::is_valid(mask)` @ `0x8F30` = "does the mask compile as a regex without error".

## ABI table (for the oracle map — thiscall, image base `0x10000000`)
| Export | RVA | Signature (demangled) |
|---|---|---|
| `zip_sub_fs::zip_sub_fs` | `0xF3F0` | `__thiscall(this, const basic_string* path, const basic_string* pw)` |
| `zip_sub_fs::r_open_file` | `0xFF30` | `__thiscall(this, const fs_path*, bool) -> auto_ptr<istream>` (RVO hidden ptr) |
| `zip_sub_fs::file_exists` | `0xFC70` | `__thiscall(this, const fs_path*) -> bool` |
| `zip_sub_fs::file_size` | `0xFCF0` | `__thiscall(this, const fs_path*) -> unsigned` |
| `zip_sub_fs::is_dir` | `0xFD80` | `__thiscall(this, const fs_path*) -> bool` |
| `zip_sub_fs::new_iterator` | `0xFEB0` | `__thiscall(this, const fs_path*) -> auto_ptr<sub_fs_iter>` |
| `fs_path::fs_path(const char*)` | `0x49C0` | `__thiscall(this, const char*)` — **preferred entry (no STL string build)** |
| `fs_path::analyzeRawData` | `0x4F10` | `private __thiscall(this)` |
| `mask_regex::mask_regex` | `0x8020` | `__thiscall(this, const basic_string*)` |
| `mask_regex::is_valid` | `0x8F30` | `__thiscall(this, const basic_string*) -> bool` |
| `system::instance` | `0xA820` | `static -> system*` |
| `system::make_fs` | `0xA830` | `static -> void` |

STL string layout (STLport 5): from the decompile, `basic_string` is a small object (~12–24 bytes)
with begin/end/capacity pointers; the direct-call harness should prefer the `const char*` `fs_path`
ctor and only build a `basic_string` for the `zip_sub_fs`/`mask_regex` ctors (construct via
stlport.dll's exported ctor, or replicate the layout — decompile a string method to confirm).

## Decisions — what `src/core/` reproduces (platform-free)
- **zipcrypto**: traditional PKWARE stream cipher (keys `0x12345678/0x23456789/0x34567890`,
  crc32 table update, 12-byte encryption header with password check).
- **inflate**: raw DEFLATE (method 8) → vendored miniz (byte-identical decode to zlib).
- **zip_archive**: EOCD + central-directory parse → entry table (methods 0/8 only).
- **pak_reader**: open pak, decrypt+inflate an entry, CRC-32 verify → bytes. Primary oracle =
  byte-compare vs `Data_unpacked/`.
- **fs_path**: normalization rules above (lowercase, `\`→`/`, strip leading/trailing `/`, split).
- **mask**: the exact `*`/`?` char-class translation above.

Host-specific (NOT in core): STLport `basic_string`/`auto_ptr`/streambuf plumbing, boost_regex,
the `system`/`hdd_sub_fs` mount machinery — reimplemented cleanly with the standard library.
The exact STLport-mangled export ABI is a later Track-A-completeness task (see faithful README).

## Open questions for the direct-call oracle — RESOLVED (Plans 4–5, 2026-07-23)
Direct-call goldens (`tests/golden/`, replayed by `tests/direct_call_replay.rs`) answered these
value-for-value against the ORIGINAL `mll_fs.dll` under wine:
1. **Path lowercased?** YES — `fs_path` lowercases (`Scripts\..` → `scripts/..`). Confirmed (14 fs_path goldens).
2. **`//` collapse?** NO — empty components are kept. **`.`/`..`** — kept literal (not collapsed). Confirmed.
3. **Iteration order** — DEFERRED (see below): still recon-grounded (central-directory order) + ground truth, not driven from the original (auto_ptr RVO + sub_fs_iter vtable + file_id ABI).
4. **`file_exists` on a directory name** — returns **true** (dirs are stored with a trailing `/`,
   e.g. `Scripts/`; lookup is exact case-insensitive with the dir-slash, NO prefix guessing; the
   empty/partial path resolves to nothing). Our pak `SubFs` was aligned to match (19 zip goldens).
5. **`mask_regex::is_valid(name)`** = "does `name` match the mask" (NOT "does the mask compile" — the
   earlier note was wrong). Case-sensitive; wildcard class `[A-Za-z0-9_\`~!@#$%^&.{}() -]`; metachars
   escaped; empty/`(`/`)` masks throw in the original (50 mask goldens).
6. **`date()`** — zip: DOS date/time interpreted as **LOCAL** time (host-TZ-dependent) — our port
   keeps deterministic **UTC** (documented divergence). hdd: raw **unix mtime**, exact (no tz). See
   `oracle/KNOWN_DIVERGENCES.md`.

---

## Recon addendum — full class surface (Plans 2–4, decompiled 2026-07-22)

### `hdd_sub_fs` — plain disk filesystem
- **ctor(root: string):** stores `root`, lowercases + `\`→`/`, and appends `/` if not already
  present. So the mount root always ends with `/`.
- **`translate(fs_path) → root + fs_path.to_str()`** (private): maps a virtual path to a real disk
  path. Every op below runs on the translated path.
- **`file_exists`** = `findfirst64i32(translate) != -1` → std::fs::metadata exists.
- **`file_size`/`date`/`is_dir`/`is_readonly`** = query the real file's `_finddata` (size, mtime,
  `_A_SUBDIR`, `_A_RDONLY`). → std::fs::metadata.
- **`r_open_file(path, bool)`** = open `translate` as `ifstream`; **throw `fs_stream_fail`
  ("fs: can't create input file stream")** if not good. → read file bytes / error.
- **`w_open_file(path, bool append)`** = open `translate` as `ofstream` (mode out, or out|app when
  the bool is set); **throw `fs_stream_fail` ("fs: can't create output file stream")** on failure.
- **`make_dir`/`delete_file`** = real mkdir / remove on `translate`.
- **`new_iterator(dir)`** = `hdd_sub_fs_iter`: `findfirst(translate(dir)/*)`, **skips `.` and `..`**,
  `operator++` = `findnext` (also skipping `.`/`..`); `get_id` = `file_id(this, dir + '/' + found)`.
  → `std::fs::read_dir` (OS order).
- **`disk_path`** = the mount root; **`system_readonly`** = false (disk is writable).

### `zip_sub_fs` — mounted `.pak` (READ-ONLY)
- **`w_open_file` / `delete_file` / `make_dir` all THROW `fs_zip_restrictions`** ("fs: can't
  write into archive" / "can't delete file in archive" / etc.). A pak is read-only; there is **no
  pak writer to implement** — reproduce the read-only error.
- **`new_iterator(dir)`** = `zip_sub_fs_iter` over central-directory entries under the `dir` prefix,
  **in central-directory order** (deterministic, = `unzip -l` order). `system_readonly` = true.
- **`is_dir`/`date`/`file_size`/`file_exists`** = central-directory lookup by the normalized path.
  ⚠️ Entry names are stored **mixed-case** but `fs_path` **lowercases** → the zip lookup is
  effectively **case-insensitive** (index by lowercased entry name for `fs_path`-keyed queries;
  keep the exact-name index for the byte-exact read oracle).

### `file_id` — `(sub_fs*, fs_path)` pair; string accessors are pure (operate on `to_str()`)
- **`path`** = full normalized path. **`name`** = substring after the **last** `/`.
- **`fname`** = `name` up to the **FIRST** `.` (so `a.b.c` → `a`). **`ext`** = after the **FIRST**
  `.` (so `a.b.c` → `b.c`; empty string `""` if no dot).
- **`dir`** = substring `[0 .. last '/' inclusive]` (`""` if no `/`).
- **`file_size`/`date`/`is_dir`/`is_readonly`/`disk_path`** = delegate to the held `sub_fs`.
- **`sub_fs`** = the held sub-fs pointer.

### `system` — top-level VFS singleton (mounts a tree of sub-filesystems)
- **`instance`/`make_fs`/`destroy_fs`** = classic singleton (make = `new system`). In Rust: an
  **owned `System`** value, not a global singleton (idiomatic, testable).
- Holds a directory tree of mounted sub-filesystems; resolves a path to the mount that owns it,
  reads/queries/iterates through it. (Internal tree structure = impl detail, no external
  byte-exact ground truth → reimplement the **observable** behavior: mount, resolve, read, iterate.)

### `cache` — file_id cache keyed by path
- **`single_query_stored(path)`** = hash-bucket lookup returning the cached `file_id` for `path`,
  or an empty `file_id` on miss (and clears the bucket list). **`add_single_query(file_id)`** /
  **`drop_file(file_id)`** / **`clear_all()`** manage it. The exact hash/bucket layout is an
  internal detail (no external ground truth) → reimplement as a **`HashMap<path, FileId>`** memo
  (same observable behavior).

### `fs_guider` — directory-tree navigator over `system`'s mount tree
- **ctor(fs_path)** starts at the system root; **`_search`/`next`/`is_done`/`item`** walk the
  mounted directory tree matching the path components (uses `system::instance()` internally +
  `fs_path::const_iterator`). Observable behavior: enumerate the directories/files a path resolves
  to across mounts. Reimplement functionally over the `System` mounts.

### Verification per class (no byte-exact ground truth beyond the read path)
- `hdd_sub_fs` (+iter), `file_id` delegating accessors: **real temp-directory** ground truth.
- `file_id` string accessors, `fs_path`, `mask`: recon-grounded unit tests.
- `zip` iteration: **central-directory order** = `unzip -l` order (ground truth).
- `system`/`cache`/`fs_guider`: behavioral unit tests (internal structures aren't externally
  observable). The **direct-call oracle (Plan 4)** would additionally confirm observable outputs
  vs the original DLL — additive.
