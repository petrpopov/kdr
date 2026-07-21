# Known divergences — original `Options.exe` vs our reconstruction

These are differences between the captured original output and our reimplementation that
are **understood, non-bugs, and tolerated by the oracle**. Each entry explains the root
cause and how the replay test (`oracle_replay_test.cpp`) handles it. Nothing here is a
silenced value mismatch — the oracle still fails on any genuine value difference.

## 1. `%f` last-digit rounding on float32 boundary values (platform libc)

**Symptom.** For a few `set_save` cases, a float line's 6th decimal digit differs by 1,
e.g. the original writes `system.input.sensitivity "76995.101563"` where our macOS-native
build writes `"76995.101562"`. Observed on inputs `47037.975`, `76995.1`, `43581.6`
(cases `set_save/fuzz_0020`, `fuzz_0031`, `fuzz_0012`).

**Root cause.** The stored float32 is **bit-identical** on both sides (verified: `std::stof`
and `(float)atof` agree, and non-boundary floats match exactly). The difference is purely
in how each C runtime's `printf("%f", ...)` rounds the value to 6 decimals when the exact
decimal expansion lands **exactly on the rounding boundary** (7th digit `…5` with nothing
after): the original's **MSVCR110 rounds half away-from-zero** (`…563`), while
**glibc / macOS libc round half to-even** (`…562`).

**Why it's not a bug.** The project goal is a *functional* cross-platform port, not a
byte-for-byte match (see `CLAUDE.md`). The persisted numeric value is identical; only the
text rendering by two different platform `printf`s differs by one ULP in the last printed
digit. On a Windows build using the same CRT the rendering would match; this only surfaces
in the macOS-native test build.

**How the oracle handles it.** `oracle_replay_test.cpp::cfgEqual` compares byte-for-byte,
except that two `key "value"` lines which differ are accepted **iff** both values parse as
floats and yield the **same float32**. A genuinely wrong value re-parses to a different
float32 (or isn't float-shaped) and still fails — so this cannot mask a value bug.

**If we later want exact parity** (e.g. for a byte-faithful Windows build): make
`Config::save` format floats with a deterministic round-half-away-from-zero `%f` rather
than delegating to the host libc.
