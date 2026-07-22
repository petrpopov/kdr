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

The wildcard character class and the literal-escape set were mapped exhaustively against the
original and match value-for-value (see `capture_mask.sh` corpus): `*`/`?` match the class
`[A-Za-z0-9_`+"`"+`~!@#$%^&.{}() -]` (excludes `/` and `+ = [ ] | \ , ; : ' " < >`), and `. + $ ^
{ } [ ] | \ -` are matched as literals. `mask_regex` matching is case-sensitive (the engine's
case-insensitivity comes from `fs_path` lowercasing both sides beforehand).
