# mll_core.dll — Recon Note (Phase 0)

_idalib decompile of a /tmp copy; export table from `objdump -p`. Image base `0x10000000`._
_This note is the durable artifact; raw decompiles were in `/tmp/mllcore_recon`._

## Summary
`mll_core.dll` (114 KB, **110 exports**, C++ MSVC-mangled, namespaces `mll::utils` / `mll::io` /
`mll::debug`) is the engine's **foundation layer**: high-res timing, a named-variable config format
(text + binary), C-`printf`-into-string, stream (de)serialization primitives, and the **crash/report/
log/profiler** subsystem. **Leaf** — imports only `stlport`, `MSVCR110`, `KERNEL32`, `USER32` (no
engine deps). Consumers: **`muffle`** and **`kdgame.exe`**.

Three subsystems, of **very different port value**:

| Subsystem | What | Port decision |
|---|---|---|
| `mll::utils::time`/`timer`/`_time_init` | high-res RDTSC timing → seconds | **PORT idiomatic** (Rust `Instant`/`Duration`) |
| `mll::utils::named_vars` | string→string var map, **text + binary** ser | **PORT faithful** (determinate format; oracle-able) |
| `mll::io::printf`/`vprintf` | C-`printf` → `basic_string` | **PORT** (format semantics; `%f` divergence class) |
| `mll::io` manipulators | exact/quoted-string load/save, text-token verify | **PORT** (the ser primitives behind `named_vars`) |
| `mll::debug` log/reporter/crash_info/exc-initor | crash handler + report.html + logging | **REPLACE idiomatic** (Rust panic hook + logging; no faithful report.html) |
| `mll::debug::profiler`/`query` | timing/profiling | **defer / thin** |
| `mll::debug::renderer` | debug geometry draw (obb3/ray3/frustum) | **DEFER** (needs geometry; debug-only; kdgame doesn't import it) |

## `mll::utils::time` / `timer` / `_time_init` — high-res timing
- **`time`** = a 64-bit value = **raw RDTSC tick count** (two DWORDs). ctor()=0; `operator +/-/+=/-=`
  = 64-bit int arithmetic; `==`/`!=` = 64-bit compare.
- **`timer`** = stores `__rdtsc()` at construction; **`get()`** returns `time` = `rdtsc_now - start`
  (a tick delta).
- **`_time_init`** (`time::m_initter`, a static) — at startup calibrates **TSC-ticks-per-second**:
  raise thread/process priority, spin 100 000 `QueryPerformanceCounter` calls, measure RDTSC vs QPC
  elapsed, store `invFreq = 1.0f / ticks_per_second`. `getInvFreq()` returns it.
- **`seconds()`** = `(float)ticks * invFreq` → elapsed **seconds**.
- **Port:** observable contract = *elapsed seconds since timer start* → Rust `Instant`/`Duration`
  (`elapsed().as_secs_f32()`). Raw RDTSC ticks are machine-meaningless → **not replicated**
  (documented divergence, like `mll_fs::date()`). Determinate + testable at the `seconds()` level.

## `mll::utils::named_vars` — string→string variable map (config format)
A list of `(name, value)` string pairs (node `{next, prev, name@+2, value@+5}`). **Four serializers:**
- **text `operator<<`**: `{` `\n`?, then per entry `"<name>" "<value>"\n` (quoted via
  `_const_exact_string_manipulator::save` = `"` + str + `"`), then `}`. (`unk_1001233C`/`10012340`
  are the open/close literals — confirm exact bytes when porting.)
- **text `operator>>`**: read `{`, an optional header token (`io::operator>>` `_i_verifier`), then
  loop `"<name>" "<value>"` (via `_exact_string_manipulator::load`) until `}`; a non-`"` token where a
  string is expected → **throws `_STL::runtime_error`**. Trailing `ignore()` past `}`.
- **binary `operator<<` (obinstream)**: write `u32 count`, then per entry write the name's
  `c_str` **including the NUL** (`length+1` bytes) then the value's `c_str` (length+1).
- **binary `operator>>` (ibinstream)**: read `u32 count`, loop reading name/value strings.
- **Port:** an ordered `Vec<(String,String)>` (insertion/registration order — used by `<<`). Reproduce
  both formats exactly; **oracle-able against real data IF** any game file uses this format (check
  `Scripts/**` + serialized blobs — analogous to the mll_fs pak ground-truth question).

## `mll::io::printf` / `vprintf` — C-printf into a string
- `printf(fmt, ...)` → `vprintf`. `vprintf` = `vsnprintf` into an `operator new[]` buffer starting at
  64 bytes, **doubling until it fits** (`< 0` retry), then build a `basic_string` from it.
- **Port:** C-`printf` formatting → a `String`. Reproduce the **format specifiers actually used** in
  the codebase (`%d/%u/%x/%f/%s/%c/%%` + width/precision). The MSVCR110 `%f` half-away-from-even
  rounding vs Rust/libc = the known platform-artifact divergence (see Options' `KNOWN_DIVERGENCES`).
  Testable.

## `mll::io` manipulators — (de)serialization primitives
- **`_const_exact_string_manipulator::save(ostream)`** = write `"` + string + `"`.
- **`_exact_string_manipulator::load(istream)`** = read a string (`sub_10006C70`) → assign to target.
- **`_text_manipulator::do_it(istream)`** = verify an expected literal token in the stream: skip
  whitespace (ctype `is(8,...)`), char-by-char compare; mismatch → **throws
  `exception_template<_verify_not_same_error_tag>`**. Used to assert fixed tokens in the text format.
- These are the read/write atoms `named_vars` (and other text-serialized types) build on.

## `mll::debug` — crash / report / log subsystem  (**live: kdgame drives it**)
kdgame imports: `_exception_handler_initor` (`__MiST_land_Exception_Initor` global + `dummy_func`),
`reporter` (`do_add_report`, `set_parameters`), `crash_info` (`get_section`, `remove_section`),
`log`/`log_holder` (`instance`, `operator[]`, `get_stream`, `flush`, `valid`), plus `named_vars`
text-read and `timer`.
- **`_exception_handler_initor::_exception_handler_initor`** = `SetUnhandledExceptionFilter(
  TopLevelExceptionFilter)` at static init — **THE crash handler** (CLAUDE.md's "crashes без логов"
  actually writes `report.html` + `*.log`). The global `__MiST_land_Exception_Initor` forces the
  install order.
- **`make_crash_log()`** = set a flag + `__debugbreak()` → the filter runs and dumps the report.
- **`set_error_caption` / `set_exception_message`** = set global strings shown in the crash report.
- **`reporter`** writes `report.html`; **`crash_info`** manages its named sections; **`log`/
  `log_holder`** = a singleton logger (`operator[](key)` selects a named log, `get_stream`/`flush`).
- **Port:** these exist to surface crashes; our **reimplementation removes the crash by construction**
  and provides the *service* natively — Rust `std::panic::set_hook` + a logging layer + an optional
  on-crash report writer. The Windows `SetUnhandledExceptionFilter`/`__debugbreak`/exact `report.html`
  layout are **platform mechanism, not a faithful contract** → reimplement idiomatically; our rewritten
  `kdgame` calls our clean Rust logging/report API (no oracle — no determinate external ground truth;
  report.html is cosmetic). Design the Rust API to what our kdgame will need (log channels + report
  sections + set-caption/message).

## `mll::debug::profiler` / `query` — timing/profiling  (defer / thin)
`profiler` accumulates `map<string, pair<float,int>>` (`m_times`) of section timings, `flush` prints
them; `query` = a scoped timing token (`add_time`, `get_tick`). Not imported by kdgame; low value →
thin/deferred.

## `mll::debug::renderer` — debug geometry overlay  (**DEFER**)
Draws `base_aabb3`/`base_obb3`/`base_ray3`/`base_frustum`/`base_point2/3`/text/color via a
`render_strategy`. **Depends on the geometry layer** (not built) and is a **dev-only overlay**;
**kdgame does not import it** (likely `vis`/`vis_mesh` behind a debug flag). Defer until geometry +
vis exist.

## Recommended crate scope (this pass)
**Port now (determinate, foundational, testable, oracle-able):**
`utils::time`/`timer` (→ Instant/Duration), `utils::named_vars` (text+binary), `io::printf`/`vprintf`,
`io` manipulators. This is the cohesive "core" that unblocks `muffle` and later Storage/vis.
**Reimplement idiomatically (subsumed, no faithful oracle):** the `debug` log + crash/reporter service
(Rust panic hook + logging + report writer), API shaped for our rewritten kdgame.
**Defer:** `debug::renderer` (needs geometry), `debug::profiler`/`query` (thin/low-value).

## Open questions
1. Does any real game data use the `named_vars` text (`{ "k" "v" }`) or binary format? → check
   `Scripts/**` and serialized blobs for ground truth (decides whether named_vars gets a real oracle).
2. Exact `named_vars` text literals (`unk_1001233C` open / `10012340` close / the header verifier
   token) — pin the bytes when implementing (decompile `sub_10007C10`/`sub_10007240`).
3. Which `printf` format specifiers are actually used engine-wide (scopes the formatter).
