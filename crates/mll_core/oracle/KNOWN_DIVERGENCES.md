# mll_core — Known Divergences (documented, sabotage-checked where a comparator exists)

- **`time`/`timer` — no raw RDTSC ticks.** The original stores a 64-bit TSC tick count and
  `seconds()` = ticks × measured-inverse-frequency. We store a `std::time::Duration` and expose
  `seconds()` (elapsed wall-clock seconds). Observable contract (elapsed seconds) is preserved;
  raw tick values are machine-meaningless and NOT reproduced. (Same class as `mll_fs::date()`.)
- **`printf` `%f`/`%e`/`%g` float formatting.** Two documented, float-only divergences from the
  original (captured value-for-value from `mll_core.dll` under wine — see
  `oracle/harness/direct_call/` + `tests/direct_call_replay.rs`):
  1. **Tie rounding.** MSVCR110 rounds ties half-away-from-even; Rust rounds half-to-even. On
     exact-half boundaries the last digit can differ by one.
  2. **Exponent width (`%e`/`%E`).** Windows/MSVCR110 prints a **minimum-3-digit** exponent
     (`1.234568e+004`), while Rust/C99 print 2 digits (`1.234568e+04`). This is a fixed MSVC quirk,
     not a rounding effect. Confirmed by the 3 `%e/%E` goldens in the corpus.
  The replay comparator asserts byte-exact equality for every `d i u x X o s c` case and tolerates
  a mismatch ONLY when the format contains `f/e/E/g/G`. All 61 goldens are real DLL output; the
  non-float subset (58 cases) matches byte-for-byte.
- **`debug` (log/report/crash) — not byte-faithful.** We reimplement the *service* (log channels,
  report sections, on-panic dump) idiomatically (Rust panic hook + a plain text/HTML report), NOT
  the original `report.html` layout or the `SetUnhandledExceptionFilter`/`__debugbreak` mechanism.
  No oracle (no determinate external contract; report format is cosmetic).
