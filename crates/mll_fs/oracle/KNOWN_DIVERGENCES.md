# Known divergences — `mll_fs` vs the original DLL

Documented, deliberate differences between our Rust port and the original `mll_fs.dll`,
established by the direct-call oracle (`oracle/harness/direct_call/`). Each is a degenerate /
never-occurring input; on **all well-defined inputs the behavior is confirmed identical** by the
committed goldens (`tests/golden/`, replayed by `tests/direct_call_replay.rs`). Nothing here is
fabricated — every claim below was observed by driving the original binary under wine.

## `mask_regex` — degenerate masks that the original throws on

The original `mask_regex` ctor compiles the DOS mask into a **boost regex** without escaping `(`
or `)`, and does not special-case the empty mask. Such masks produce an invalid boost pattern, so
the original **throws a C++ exception** (observed as `0xE06D7363` propagating out of `is_valid`;
under wine it would pop a crash dialog — the harness installs an unhandled-exception filter and
reports `{"error":"exception"}` instead).

| Mask | Original | Ours (`Mask`) |
|---|---|---|
| `""` (empty) | throws | valid matcher (matches only `""`) |
| contains unescaped `(` or `)` (e.g. `a(b`) | throws | invalid pattern → `matches()` returns `false` |

- **Why it doesn't matter:** engine masks come from scripts (`*.txt`, `weapon_*.txt`, `?.act`, …)
  and never contain `(`/`)` or are empty. These inputs cannot arise in normal operation.
- **Our behavior is strictly safer** (no crash). We deliberately do **not** reproduce the throw.
- These cases are **excluded from `tests/golden/mask/match.jsonl`** (which holds only well-defined
  pairs); they are recorded here rather than as a fabricated `match` value.

## `zip_sub_fs::date()` — original returns LOCAL time; our port returns UTC (deterministic)

The original `zip_sub_fs::date()` returns a **unix timestamp computed by interpreting the entry's
DOS date/time as _local time_** (`mktime` semantics). Proven by the direct-call oracle: the value
**changes with the host's timezone** and, on a `+0300` (Moscow) host, equals exactly
`timegm(DOS_datetime) − 10800` for every entry —

| entry | DOS (UTC fields) | `timegm` (UTC) | original `date()` | diff |
|---|---|---|---|---|
| `Scripts/camera.txt` | 2004-06-15 16:56:58 | 1087318618 | 1087307818 | −10800 |
| `Scripts/credits.txt` | 2023-01-14 02:02:06 | 1673661726 | 1673650926 | −10800 |

So the original's file dates **shift with the user's timezone** — a latent bug. Our port uses a
**deterministic UTC interpretation** (`pak::dos_to_unix` = `timegm(DOS)`), independent of host TZ,
which is the correct cross-platform choice.

- **Verification:** `tests/direct_call_replay.rs::zip_metadata_matches_original_dll` confirms the
  exact relationship — for every existing entry, `our_date − original_date` is a single valid whole
  timezone offset (multiple of 900 s, `|·| ≤ 14 h`) — rather than a host-dependent raw equality.
- **`exists` / `size` / `is_dir` match value-for-value** (19 goldens): the original resolves a path
  by exact case-insensitive lookup (directories are stored with a trailing `/`, e.g. `Scripts/`);
  `file_exists` returns **true for directories** too; partial prefixes (`Scr`) and the empty path
  are neither. Our `pak` `SubFs` reproduces this exactly.

## `hdd_sub_fs` — non-existent path returns garbage in the original

For a path that does not exist, the original `hdd_sub_fs::file_exists` correctly returns `false`,
but `file_size` and `date` return **uninitialized garbage** (the `_finddata` struct is never
populated by the failed `_findfirst`; the values differ run-to-run). Our port returns clean `0`.
The harness records only the well-defined `exists==false` for such paths; the replay asserts only
that. Same treatment for the empty/root path, which the original also reports as non-existent (our
`HddSubFs` special-cases the empty path to `false`/`None`/`0` to match).

`hdd_sub_fs::date()`, unlike zip, is the file's **raw unix mtime with no timezone conversion**
(confirmed exact against fixed mtimes) — no divergence; the replay compares file dates exactly.
`exists`/`size`/`is_dir` match value-for-value (9 goldens), including case-insensitive lookup.

### `mask_regex` — confirmed identical (for the record, not a divergence)

The wildcard character class and the literal-escape set were mapped exhaustively against the
original and match value-for-value (see `capture_mask.sh` corpus): `*`/`?` match the class
`[A-Za-z0-9_`+"`"+`~!@#$%^&.{}() -]` (excludes `/` and `+ = [ ] | \ , ; : ' " < >`), and `. + $ ^
{ } [ ] | \ -` are matched as literals. `mask_regex` matching is case-sensitive (the engine's
case-insensitivity comes from `fs_path` lowercasing both sides beforehand).
